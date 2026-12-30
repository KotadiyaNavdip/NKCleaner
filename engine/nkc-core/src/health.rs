//! Battery, heat, graphics and memory pressure, and what they and the disk say
//! about the computer. Only reads; shows only what the system tells without an
//! administrator.

use crate::status::Status;
use serde::Serialize;
use std::path::Path;
use sysinfo::{Components, Gpus};

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Battery {
    /// How full it is.
    pub percent: f32,
    pub charging: bool,
    /// How much it holds, in percent of what it held when new.
    pub health: Option<f32>,
    pub cycles: Option<u32>,
    /// Until it is empty, while it is in use.
    pub seconds_left: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Graphics {
    pub name: String,
    pub usage: Option<f32>,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
}

/// How hard it is for the system to find free memory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Pressure {
    #[default]
    Normal,
    High,
    Critical,
}

/// What [`Sensors`] found. Anything not known is left out.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Machine {
    pub batteries: Vec<Battery>,
    /// The hottest part of the processor, in °C.
    pub processor_temp: Option<f32>,
    pub graphics: Vec<Graphics>,
    pub memory: Pressure,
    /// The system slows the processor down because of heat.
    pub slowed_by_heat: bool,
    /// An update waits for a restart.
    pub restart_needed: bool,
}

/// Something to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub text: String,
    /// Taken off the score.
    pub points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Health {
    /// 100 less the points of each finding.
    pub score: u32,
    /// Most points first.
    pub findings: Vec<Finding>,
}

pub struct Sensors {
    /// `None` if this computer has none that can be read.
    components: Option<Components>,
    graphics: Option<Gpus>,
}

impl Default for Sensors {
    fn default() -> Self {
        Self {
            components: Components::new_with_refreshed_list().ok(),
            graphics: Gpus::new_with_refreshed_list().ok(),
        }
    }
}

impl Sensors {
    /// Graphics use covers the time since the last call.
    pub fn read(&mut self) -> Machine {
        if let Some(c) = &mut self.components {
            c.refresh(true);
        }
        if let Some(g) = &mut self.graphics {
            g.refresh(true);
        }
        let temps = self.components.iter().flat_map(|c| c.iter());
        let graphics = self.graphics.iter().flatten();
        Machine {
            batteries: batteries(),
            processor_temp: hottest(temps.filter_map(|c| Some((c.label(), c.temperature()?)))),
            graphics: graphics
                .map(|g| Graphics {
                    name: g.model().or(g.vendor()).unwrap_or("Graphics").into(),
                    usage: g.usage(),
                    memory_used: g.used_memory(),
                    memory_total: g.total_memory(),
                })
                .collect(),
            memory: memory_pressure(),
            slowed_by_heat: slowed_by_heat(),
            restart_needed: restart_needed(),
        }
    }
}

fn hottest<'a>(temps: impl Iterator<Item = (&'a str, f32)>) -> Option<f32> {
    // A sensor that is not connected often says 0 or something absurd.
    temps
        .filter(|(label, t)| is_processor(label) && (5.0..150.0).contains(t))
        .map(|(_, t)| t)
        .max_by(f32::total_cmp)
}

fn is_processor(sensor: &str) -> bool {
    let s = sensor.to_lowercase();
    [
        "pmu tdie", // Apple silicon
        "cpu",
        "coretemp", // Intel, on Linux
        "k10temp",  // AMD, on Linux
        "zenpower",
        "soc_thermal",
    ]
    .iter()
    .any(|p| s.starts_with(p))
}

/// What there is to look at. `home` tells which disk matters.
pub fn assess(status: &Status, machine: &Machine, home: &Path) -> Health {
    const GB: u64 = 1_000_000_000;
    let mut findings = Vec::new();
    let mut add = |points: u32, text: String| findings.push(Finding { text, points });

    let disk = status
        .volumes
        .iter()
        .filter(|v| home.starts_with(&v.mount_point))
        .max_by_key(|v| v.mount_point.as_os_str().len());
    if let Some(v) = disk.filter(|v| v.total_bytes > 0) {
        let percent = v.available_bytes * 100 / v.total_bytes;
        let points = match v.available_bytes {
            free if percent < 5 || free < 5 * GB => 30,
            free if percent < 10 || free < 15 * GB => 15,
            _ => 0,
        };
        if points > 0 {
            let gb = v.available_bytes as f64 / GB as f64;
            add(points, format!("Only {gb:.1} GB is free on your disk"));
        }
    }
    match machine.memory {
        Pressure::Normal => {}
        Pressure::High => add(10, "Memory is getting tight".into()),
        Pressure::Critical => add(
            25,
            "Memory is almost full; close apps you do not need".into(),
        ),
    }
    if machine.slowed_by_heat {
        add(15, "The processor is slowed down because it is hot".into());
    } else if let Some(t) = machine.processor_temp.filter(|t| *t >= 95.0) {
        add(10, format!("The processor is very hot: {t:.0} °C"));
    }
    for b in &machine.batteries {
        if let Some(h) = b.health.filter(|h| *h < 80.0) {
            add(
                10,
                format!("The battery holds {h:.0}% of what it held when new"),
            );
        }
    }
    let days = status.uptime_secs / 86_400;
    if machine.restart_needed {
        add(10, "Updates are waiting for a restart".into());
    } else if days >= 30 {
        add(5, format!("Not restarted for {days} days"));
    }
    findings.sort_by_key(|f| std::cmp::Reverse(f.points));
    let lost: u32 = findings.iter().map(|f| f.points).sum();
    Health {
        score: 100u32.saturating_sub(lost),
        findings,
    }
}

// ---------- battery ----------

#[cfg(target_os = "macos")]
fn batteries() -> Vec<Battery> {
    let mut ask = crate::paths::background_command("/usr/sbin/ioreg");
    ask.args(["-a", "-r", "-n", "AppleSmartBattery", "-d", "1"]);
    let limit = std::time::Duration::from_secs(5);
    let Ok(out) = crate::programs::output_within(&mut ask, limit) else {
        return Vec::new();
    };
    // Nothing at all without a battery.
    let list = plist::Value::from_reader(std::io::Cursor::new(out.stdout)).ok();
    let list = list.and_then(plist::Value::into_array).unwrap_or_default();
    list.iter()
        .filter_map(|b| mac_battery(b.as_dictionary()?))
        .collect()
}

#[cfg(target_os = "macos")]
fn mac_battery(b: &plist::Dictionary) -> Option<Battery> {
    // Newer versions of macOS have some of these only in `BatteryData`.
    let inner = b.get("BatteryData").and_then(|v| v.as_dictionary());
    let number = |key: &str| {
        let value = b.get(key).or_else(|| inner?.get(key));
        value?.as_unsigned_integer().filter(|n| *n > 0)
    };
    let is = |key: &str| b.get(key).and_then(|v| v.as_boolean()) == Some(true);
    if b.get("BatteryInstalled").and_then(|v| v.as_boolean()) == Some(false) {
        return None;
    }
    let ratio = |part: f32, all: u64| (100.0 * part / all as f32).clamp(0.0, 100.0);
    let left = number("CurrentCapacity").unwrap_or(0);
    let plugged = is("ExternalConnected");
    Some(Battery {
        percent: ratio(left as f32, number("MaxCapacity")?),
        charging: is("IsCharging"),
        health: number("AppleRawMaxCapacity")
            .and_then(|now| Some(ratio(now as f32, number("DesignCapacity")?))),
        cycles: number("CycleCount").map(|n| n as u32),
        // In minutes; 65535 while it is still being worked out.
        seconds_left: number("TimeRemaining")
            .filter(|m| !plugged && *m < 65_535)
            .map(|m| m * 60),
    })
}

#[cfg(not(target_os = "macos"))]
fn batteries() -> Vec<Battery> {
    use starship_battery::units::{energy::watt_hour, ratio::percent, time::second};
    use starship_battery::{Manager, State};
    let Ok(all) = Manager::new().and_then(|m| m.batteries()) else {
        return Vec::new();
    };
    all.flatten()
        .map(|b| Battery {
            percent: b.state_of_charge().get::<percent>().clamp(0.0, 100.0),
            charging: b.state() == State::Charging,
            // Some batteries do not say what they held when new.
            health: (b.energy_full_design().get::<watt_hour>() > 0.0)
                .then(|| b.state_of_health().get::<percent>().clamp(0.0, 100.0)),
            cycles: b.cycle_count().filter(|n| *n > 0),
            seconds_left: b.time_to_empty().map(|t| t.get::<second>() as u64),
        })
        .collect()
}

// ---------- memory ----------

#[cfg(target_os = "macos")]
fn memory_pressure() -> Pressure {
    // Used memory says little here: macOS fills it with what may be useful.
    let mut level: libc::c_int = 0;
    let mut size = size_of::<libc::c_int>();
    // SAFETY: the name ends with a NUL, and `level` has the size passed.
    let failed = unsafe {
        libc::sysctlbyname(
            c"kern.memorystatus_vm_pressure_level".as_ptr(),
            (&raw mut level).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    match (failed, level) {
        (0, 2) => Pressure::High,
        (0, 4) => Pressure::Critical,
        _ => Pressure::Normal,
    }
}

#[cfg(not(target_os = "macos"))]
fn memory_pressure() -> Pressure {
    let Ok(mut sys) = sysinfo::System::new() else {
        return Pressure::Normal;
    };
    sys.refresh_memory();
    pressure_of(sys.available_memory(), sys.total_memory())
}

#[cfg(any(not(target_os = "macos"), test))]
fn pressure_of(available: u64, total: u64) -> Pressure {
    match (available * 100).checked_div(total) {
        Some(..=4) => Pressure::Critical,
        Some(5..=9) => Pressure::High,
        _ => Pressure::Normal,
    }
}

// ---------- heat ----------

#[cfg(target_os = "macos")]
fn slowed_by_heat() -> bool {
    use std::ffi::{c_char, c_int};
    extern "C" {
        fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
        fn notify_get_state(token: c_int, state: *mut u64) -> u32;
        fn notify_cancel(token: c_int) -> u32;
    }
    /// From `OSThermalNotification.h`: nominal, moderate, heavy, ...
    const HEAVY: u64 = 2;
    let (mut token, mut state) = (0, 0);
    // SAFETY: the name ends with a NUL, both out-pointers are valid, and the
    // token is used only if it was given out.
    unsafe {
        let name = c"com.apple.system.thermalpressurelevel".as_ptr();
        if notify_register_check(name, &mut token) != 0 {
            return false;
        }
        let known = notify_get_state(token, &mut state) == 0;
        notify_cancel(token);
        known && state >= HEAVY
    }
}

#[cfg(not(target_os = "macos"))]
fn slowed_by_heat() -> bool {
    false
}

// ---------- restart ----------

#[cfg(windows)]
fn restart_needed() -> bool {
    // Both keys are there only until the next restart.
    [
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
    ]
    .iter()
    .any(|k| windows_registry::LOCAL_MACHINE.open(k).is_ok())
}

#[cfg(target_os = "linux")]
fn restart_needed() -> bool {
    Path::new("/run/reboot-required").exists()
}

/// macOS only tells the user.
#[cfg(not(any(windows, target_os = "linux")))]
fn restart_needed() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VolumeInfo;

    fn status(free_gb: u64, total_gb: u64, days: u64) -> Status {
        let volume = |mount: &str, free: u64, total: u64| VolumeInfo {
            name: String::new(),
            mount_point: mount.into(),
            file_system: String::new(),
            total_bytes: total * 1_000_000_000,
            available_bytes: free * 1_000_000_000,
            removable: false,
        };
        Status {
            volumes: vec![
                volume("/", 1, 1000),
                volume("/home", free_gb, total_gb),
                volume("/home-backup", 1, 1000),
            ],
            uptime_secs: days * 86_400,
            ..Status::default()
        }
    }

    #[test]
    fn a_healthy_computer_has_nothing_to_look_at() {
        let h = assess(
            &status(200, 500, 3),
            &Machine::default(),
            Path::new("/home/a"),
        );
        assert_eq!((h.score, h.findings.len()), (100, 0));
    }

    #[test]
    fn says_why_points_are_missing() {
        let machine = Machine {
            batteries: vec![Battery {
                health: Some(71.6),
                ..Battery::default()
            }],
            memory: Pressure::High,
            processor_temp: Some(97.0),
            restart_needed: true,
            ..Machine::default()
        };
        // Only the disk with the home folder counts, and not the days as well.
        let h = assess(&status(12, 500, 40), &machine, Path::new("/home/a"));
        let texts: Vec<&str> = h.findings.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Only 12.0 GB is free on your disk",
                "Memory is getting tight",
                "The processor is very hot: 97 °C",
                "The battery holds 72% of what it held when new",
                "Updates are waiting for a restart",
            ]
        );
        assert_eq!(h.score, 100 - 30 - 4 * 10);
        let lost: u32 = h.findings.iter().map(|f| f.points).sum();
        assert_eq!(h.score, 100 - lost);
    }

    #[test]
    fn a_long_time_without_a_restart_counts_a_little() {
        let h = assess(
            &status(200, 500, 31),
            &Machine::default(),
            Path::new("/home/a"),
        );
        assert_eq!(h.score, 95);
        assert_eq!(h.findings[0].text, "Not restarted for 31 days");
    }

    #[test]
    fn picks_the_processor_among_the_sensors() {
        let temps = [
            ("NAND CH0 temp", 80.0),
            ("PMU tdie1", 51.0),
            ("PMU tdie2", 53.5),
            ("PMU tdie3", 0.0),
            ("PMU tdie4", 6000.0),
            ("PMU tcal", 90.0),
        ];
        assert_eq!(hottest(temps.into_iter()), Some(53.5));
        let linux = [("nvme Composite", 70.0), ("coretemp Package id 0", 61.0)];
        assert_eq!(hottest(linux.into_iter()), Some(61.0));
        assert_eq!(hottest([("Computer", 40.0)].into_iter()), None);
    }

    #[test]
    fn little_available_memory_is_pressure() {
        assert_eq!(pressure_of(50, 100), Pressure::Normal);
        assert_eq!(pressure_of(9, 100), Pressure::High);
        assert_eq!(pressure_of(4, 100), Pressure::Critical);
        assert_eq!(pressure_of(0, 0), Pressure::Normal);
    }

    #[test]
    fn reads_this_computer() {
        let m = Sensors::default().read();
        for b in &m.batteries {
            assert!((0.0..=100.0).contains(&b.percent), "{b:?}");
        }
        if let Some(t) = m.processor_temp {
            assert!((5.0..150.0).contains(&t), "{t}");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn reads_a_mac_battery_old_and_new() {
        use plist::{Dictionary, Value};
        let dict = |pairs: &[(&str, Value)]| -> Dictionary {
            let pairs = pairs.iter().map(|(k, v)| (k.to_string(), v.clone()));
            pairs.collect()
        };
        let n = |n: u64| Value::Integer(n.into());
        let capacity = [
            ("AppleRawMaxCapacity", n(7494)),
            ("DesignCapacity", n(8579)),
        ];
        let mut now = dict(&[
            ("CurrentCapacity", n(60)),
            ("MaxCapacity", n(100)),
            ("CycleCount", n(470)),
            ("IsCharging", Value::Boolean(false)),
            ("ExternalConnected", Value::Boolean(false)),
            ("TimeRemaining", n(125)),
            ("BatteryData", Value::Dictionary(dict(&capacity))),
        ]);
        let b = mac_battery(&now).unwrap();
        assert_eq!((b.percent, b.charging, b.cycles), (60.0, false, Some(470)));
        assert_eq!(b.health.map(f32::round), Some(87.0));
        assert_eq!(b.seconds_left, Some(7500));

        now.remove("BatteryData");
        now.insert("TimeRemaining".into(), n(65_535));
        let b = mac_battery(&now).unwrap();
        assert_eq!((b.health, b.seconds_left), (None, None));
        now.extend(dict(&capacity));
        assert_eq!(
            mac_battery(&now).unwrap().health.map(f32::round),
            Some(87.0)
        );
        now.insert("BatteryInstalled".into(), Value::Boolean(false));
        assert_eq!(mac_battery(&now), None);
    }
}
