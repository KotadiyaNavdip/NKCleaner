//! What the computer is doing right now. Only reads; changes nothing.

use crate::model::VolumeInfo;
use std::collections::HashSet;
use std::time::Instant;
use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

/// Processes listed by each measure.
const TOP: usize = 8;

/// A first reading needs this long to see how busy the processor is.
pub const FIRST_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessUse {
    pub pid: u32,
    pub name: String,
    /// Percent of one processor core, so it can be more than 100.
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Debug, Clone)]
pub struct Status {
    /// Percent of all cores together.
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    /// Bytes per second since the last reading.
    pub received: u64,
    pub sent: u64,
    pub disk_read: u64,
    pub disk_written: u64,
    pub volumes: Vec<VolumeInfo>,
    pub uptime_secs: u64,
    pub process_count: usize,
    pub top_cpu: Vec<ProcessUse>,
    pub top_memory: Vec<ProcessUse>,
}

/// Keeps the last reading, which rates are measured against.
pub struct Monitor {
    sys: System,
    networks: Networks,
    disks: Disks,
    last: Instant,
}

impl Monitor {
    pub fn new() -> Result<Self, String> {
        let err = |e: sysinfo::Error| format!("cannot read the system status: {e}");
        let mut m = Self {
            sys: System::new().map_err(err)?,
            networks: Networks::new_with_refreshed_list().map_err(err)?,
            disks: Disks::new_with_refreshed_list().map_err(err)?,
            last: Instant::now(),
        };
        m.refresh_system();
        Ok(m)
    }

    fn refresh_system(&mut self) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks(),
        );
    }

    /// Rates cover the time since the last call. Wait at least [`FIRST_WAIT`]
    /// between calls.
    pub fn read(&mut self) -> Status {
        self.refresh_system();
        self.networks.refresh(true);
        self.disks.refresh(true);
        let secs = self.last.elapsed().as_secs_f64().max(0.001);
        self.last = Instant::now();
        let rate = |bytes: u64| (bytes as f64 / secs) as u64;

        let (mut received, mut sent) = (0, 0);
        for (name, n) in self.networks.iter() {
            if carries_own_traffic(&name.to_string_lossy()) {
                received += n.received();
                sent += n.transmitted();
            }
        }
        let (mut read, mut written) = (0, 0);
        let mut seen = HashSet::new();
        for d in self.disks.iter() {
            // On macOS each volume reports its whole disk, and volumes of one
            // disk have the same total size.
            if !cfg!(target_os = "macos") || seen.insert(d.total_space()) {
                let u = d.usage();
                read += u.read_bytes;
                written += u.written_bytes;
            }
        }

        let all: Vec<ProcessUse> = self
            .sys
            .processes()
            .values()
            .map(|p| ProcessUse {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: p.cpu_usage(),
                memory: p.memory(),
            })
            .collect();
        Status {
            cpu: self.sys.global_cpu_usage(),
            cores: self.sys.cpus().iter().map(|c| c.usage()).collect(),
            memory_used: self.sys.used_memory(),
            memory_total: self.sys.total_memory(),
            swap_used: self.sys.used_swap(),
            swap_total: self.sys.total_swap(),
            received: rate(received),
            sent: rate(sent),
            disk_read: rate(read),
            disk_written: rate(written),
            volumes: crate::volumes_of(&self.disks),
            uptime_secs: System::uptime().unwrap_or(0),
            process_count: all.len(),
            top_cpu: top(&all, |a, b| b.cpu.total_cmp(&a.cpu)),
            top_memory: top(&all, |a, b| b.memory.cmp(&a.memory)),
        }
    }
}

fn top(
    all: &[ProcessUse],
    order: impl Fn(&ProcessUse, &ProcessUse) -> std::cmp::Ordering,
) -> Vec<ProcessUse> {
    let mut v: Vec<&ProcessUse> = all.iter().collect();
    v.sort_by(|a, b| order(a, b).then(a.pid.cmp(&b.pid)));
    v.into_iter().take(TOP).cloned().collect()
}

/// False for the loopback and for tunnels, bridges and virtual machines: what
/// they carry also passes through a real network port, or never leaves the
/// computer.
fn carries_own_traffic(interface: &str) -> bool {
    let name = interface.to_lowercase();
    // `lo` alone would also match a Windows "Local Area Connection".
    let loopback = name == "lo" || name == "lo0" || name.contains("loopback");
    !loopback
        && ![
            "utun",
            "tun",
            "tap",
            "ipsec",
            "ppp",
            "wg",
            "tailscale",
            "bridge",
            "br-",
            "docker",
            "veth",
            "virbr",
            "vmnet",
            "vmenet",
            "vethernet",
            "gif",
            "stf",
            "ap1",
        ]
        .iter()
        .any(|p| name.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_traffic_once() {
        for real in ["en0", "eth0", "wlp2s0", "Wi-Fi", "Local Area Connection"] {
            assert!(carries_own_traffic(real), "{real}");
        }
        for other in [
            "lo",
            "lo0",
            "utun4",
            "docker0",
            "br-12ab",
            "Loopback Pseudo-Interface 1",
        ] {
            assert!(!carries_own_traffic(other), "{other}");
        }
    }

    #[test]
    fn reads_this_computer() {
        let mut m = Monitor::new().unwrap();
        std::thread::sleep(FIRST_WAIT);
        let s = m.read();
        assert!((0.0..=100.0).contains(&s.cpu), "{}", s.cpu);
        assert!(!s.cores.is_empty());
        assert!(s.memory_used > 0 && s.memory_used <= s.memory_total);
        assert!(!s.volumes.is_empty());
        assert!(s.process_count > 1);
        assert!(s.top_cpu.len() <= TOP && s.top_memory.len() <= TOP);
        assert!(s.top_memory.windows(2).all(|w| w[0].memory >= w[1].memory));
        assert!(s.top_cpu.windows(2).all(|w| w[0].cpu >= w[1].cpu));
    }
}
