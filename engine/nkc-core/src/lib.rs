//! NKCleaner engine.
//!
//! Pipeline: [`scan::scan`] finds projects and caches and sizes them; the
//! caller picks [`Candidate`]s; [`clean::Cleaner::execute`] re-validates each
//! one against the rules and the [`guard::Guard`] and then removes it.

pub mod activity;
pub mod apps;
pub mod clean;
pub mod commands;
pub mod contents;
pub mod duplicates;
pub mod explore;
pub mod guard;
pub mod health;
pub mod installers;
pub mod model;
mod old;
pub mod paths;
pub mod programs;
pub mod rules;
pub mod running;
pub mod scan;
pub mod schedule;
pub mod settings;
pub mod size;
pub mod startup;
pub mod status;
pub mod trash_can;
pub mod vcs;

pub use model::*;

/// Total and free space per mounted volume (physical disks only).
pub fn volumes() -> Vec<VolumeInfo> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    volumes_of(&disks)
}

/// Where disks are mounted below `dir`, also those that share their space.
fn volumes_mounted_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    disks
        .iter()
        .filter(|d| d.total_space() > 0 && !is_system_volume(d.mount_point()))
        .map(|d| d.mount_point().to_path_buf())
        .filter(|p| p != dir && p.starts_with(dir))
        .collect()
}

fn volumes_of(disks: &sysinfo::Disks) -> Vec<VolumeInfo> {
    let mut out: Vec<(String, VolumeInfo)> = disks
        .iter()
        .filter(|d| d.total_space() > 0 && !is_system_volume(d.mount_point()))
        .map(|d| {
            let volume = VolumeInfo {
                name: d.name().to_string_lossy().into_owned(),
                mount_point: d.mount_point().to_path_buf(),
                file_system: d.file_system().to_string_lossy().into_owned(),
                total_bytes: d.total_space(),
                available_bytes: d.available_space(),
                removable: d.is_removable(),
            };
            (space_id(d), volume)
        })
        .collect();
    // Volumes that share their space, such as the system and data volumes of
    // macOS, are listed once. The system's own comes first.
    let system = system_mount_point();
    out.sort_by_key(|(_, v)| (v.mount_point != system, v.mount_point.clone()));
    let mut seen = std::collections::HashSet::new();
    out.retain(|(id, _)| seen.insert(id.clone()));
    out.into_iter().map(|(_, v)| v).collect()
}

/// The same for volumes that share one pool of free space: those of an APFS
/// container on macOS, and the subvolumes of a btrfs file system on Linux.
/// Two disks that only look alike differ.
fn space_id(d: &sysinfo::Disk) -> String {
    #[cfg(target_os = "macos")]
    if let Some(device) = device_name(d.mount_point()) {
        return container(&device).to_string();
    }
    if cfg!(target_os = "linux") {
        return d.name().to_string_lossy().into_owned();
    }
    d.mount_point().to_string_lossy().into_owned()
}

/// The device a volume is on, such as `/dev/disk3s1s1`.
#[cfg(target_os = "macos")]
fn device_name(mount_point: &std::path::Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(mount_point.as_os_str().as_bytes()).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: `path` is NUL-terminated and `info` is a valid out-pointer.
    if unsafe { libc::statfs(path.as_ptr(), info.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: zeroed is a valid `statfs`, and the call above filled it in.
    let info = unsafe { info.assume_init() };
    // SAFETY: the system ends this array with a NUL.
    let name = unsafe { std::ffi::CStr::from_ptr(info.f_mntfromname.as_ptr()) };
    Some(name.to_string_lossy().into_owned())
}

/// `/dev/disk3` for `/dev/disk3s1s1`.
#[cfg(any(target_os = "macos", test))]
fn container(device: &str) -> &str {
    match device.strip_prefix("/dev/disk") {
        Some(rest) => {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            &device[..device.len() - rest.len() + digits]
        }
        None => device,
    }
}

/// Volumes that hold the boot loader or an installed Snap, not user files.
fn is_system_volume(mount_point: &std::path::Path) -> bool {
    cfg!(target_os = "linux")
        && ["/boot", "/efi", "/snap", "/var/snap"]
            .iter()
            .any(|p| mount_point.starts_with(p))
}

fn system_mount_point() -> std::path::PathBuf {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        std::path::PathBuf::from(format!("{drive}\\"))
    } else {
        std::path::PathBuf::from("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_of_one_container_share_an_id_and_other_disks_do_not() {
        assert_eq!(container("/dev/disk3s1s1"), "/dev/disk3");
        assert_eq!(container("/dev/disk3s5"), "/dev/disk3");
        assert_eq!(container("/dev/disk31"), "/dev/disk31");
        assert_eq!(container("//me@server/share"), "//me@server/share");
    }

    #[test]
    fn lists_the_system_volume_first_and_once() {
        let v = volumes();
        let system = system_mount_point();
        assert_eq!(v[0].mount_point, system);
        assert_eq!(v.iter().filter(|v| v.mount_point == system).count(), 1);
    }
}
