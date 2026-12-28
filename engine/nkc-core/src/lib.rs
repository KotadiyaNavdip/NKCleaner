//! NKCleaner engine.
//!
//! Pipeline: [`scan::scan`] finds projects and caches and sizes them; the
//! caller picks [`Candidate`]s; [`clean::Cleaner::execute`] re-validates each
//! one against the rules and the [`guard::Guard`] and then removes it.

pub mod activity;
#[cfg(target_os = "macos")]
pub mod apps;
pub mod clean;
pub mod explore;
pub mod guard;
pub mod installers;
pub mod model;
pub mod paths;
pub mod rules;
pub mod running;
pub mod scan;
pub mod settings;
pub mod size;
pub mod status;
pub mod vcs;

pub use model::*;

/// Total and free space per mounted volume (physical disks only).
pub fn volumes() -> Vec<VolumeInfo> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    volumes_of(&disks)
}

fn volumes_of(disks: &sysinfo::Disks) -> Vec<VolumeInfo> {
    let mut out: Vec<VolumeInfo> = disks
        .iter()
        .filter(|d| d.total_space() > 0 && !is_system_volume(d.mount_point()))
        .map(|d| VolumeInfo {
            name: d.name().to_string_lossy().into_owned(),
            mount_point: d.mount_point().to_path_buf(),
            file_system: d.file_system().to_string_lossy().into_owned(),
            total_bytes: d.total_space(),
            available_bytes: d.available_space(),
            removable: d.is_removable(),
        })
        .collect();
    // On macOS the APFS system and data volumes share one container; keep
    // a single entry per (total, available) pair, preferring "/". On Windows
    // the system drive comes first.
    let system = system_mount_point();
    out.sort_by_key(|v| (v.mount_point != system, v.mount_point.clone()));
    let mut seen = std::collections::HashSet::new();
    out.retain(|v| seen.insert((v.total_bytes, v.available_bytes, v.file_system.clone())));
    out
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
