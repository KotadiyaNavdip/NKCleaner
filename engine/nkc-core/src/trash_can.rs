//! The Trash or Recycle Bin itself: how much is in it, and emptying it.
//!
//! This is the only place that removes what the user put away. It is never
//! part of a scan or a cleanup, only of a question of its own.

use crate::clean::{AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::ProtectedFolders;
use crate::paths::wrong_user;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrashInfo {
    pub items: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Emptied {
    pub bytes: u64,
    /// Items that are still there, and why the first of them is.
    pub left: u64,
    pub problem: Option<String>,
}

/// The rule id of an emptied Trash in the history.
pub const RULE_ID: &str = "trash";

/// What is in the Trash of this user. On macOS and Linux that is the one in
/// the home folder, on Windows the Recycle Bin of every drive.
pub fn info() -> Result<TrashInfo, String> {
    system::info()
}

/// Remove everything in it for good, and note that in `audit_log`.
pub fn empty(
    protected: &[PathBuf],
    cancel: &AtomicBool,
    audit_log: Option<PathBuf>,
) -> Result<Emptied, String> {
    if let Some(why) = wrong_user() {
        return Err(why.into());
    }
    if let Some(folder) = folder() {
        if let Some(p) = ProtectedFolders::new(protected).conflict(&folder) {
            return Err(format!("you protected {} in Settings", p.display()));
        }
    }
    let done = system::empty(cancel)?;
    let outcome = match &done.problem {
        Some(why) if done.bytes == 0 => Outcome::Failed(why.clone()),
        _ => Outcome::Deleted,
    };
    AuditLog::open(audit_log.as_deref()).record(
        CleanMode::Delete,
        &CleanItem {
            path: folder().unwrap_or_else(|| "Recycle Bin".into()),
            rule_id: RULE_ID.into(),
            bytes: done.bytes,
            outcome,
        },
    );
    Ok(done)
}

/// Where it is, if it is one folder.
pub fn folder() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return Some(dirs::home_dir()?.join(".Trash"));
    #[cfg(target_os = "linux")]
    return Some(dirs::data_dir()?.join("Trash"));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    None
}

#[cfg(unix)]
mod system {
    use super::*;
    use crate::guard::is_mount_point;
    use crate::size::measure_file_or_dir;
    use std::io::ErrorKind;
    use std::path::Path;
    use std::sync::atomic::Ordering::Relaxed;

    /// On Linux the files are in a folder of their own.
    const FILES: &str = if cfg!(target_os = "linux") {
        "files"
    } else {
        ""
    };

    pub fn info() -> Result<TrashInfo, String> {
        info_of(&folder().ok_or("cannot find the Trash")?.join(FILES))
    }

    pub fn empty(cancel: &AtomicBool) -> Result<Emptied, String> {
        let trash = folder().ok_or("cannot find the Trash")?;
        let done = empty_folder(&trash.join(FILES), cancel)?;
        if cfg!(target_os = "linux") {
            forget_removed(&trash);
        }
        Ok(done)
    }

    /// What is in the Trash, without the notes Finder keeps there.
    fn contents(files: &Path) -> Result<Vec<PathBuf>, String> {
        let md = match std::fs::symlink_metadata(files) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            other => other.map_err(|e| e.to_string())?,
        };
        if !md.is_dir() || is_mount_point(files) {
            return Err("the Trash is a link or a disk of its own".into());
        }
        let rd = std::fs::read_dir(files).map_err(|e| match e.kind() {
            ErrorKind::PermissionDenied if cfg!(target_os = "macos") => {
                "macOS only lets NKCleaner see the Trash with Full Disk Access".to_string()
            }
            _ => e.to_string(),
        })?;
        Ok(rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n != ".DS_Store"))
            .collect())
    }

    pub(super) fn info_of(files: &Path) -> Result<TrashInfo, String> {
        let all = contents(files)?;
        let never = AtomicBool::new(false);
        Ok(TrashInfo {
            items: all.len() as u64,
            bytes: all
                .iter()
                .map(|p| measure_file_or_dir(p, &never).reclaimable)
                .sum(),
        })
    }

    pub(super) fn empty_folder(files: &Path, cancel: &AtomicBool) -> Result<Emptied, String> {
        let mut done = Emptied::default();
        for p in contents(files)? {
            if cancel.load(Relaxed) {
                break;
            }
            let bytes = measure_file_or_dir(&p, &AtomicBool::new(false)).reclaimable;
            match remove(&p) {
                Ok(()) => done.bytes += bytes,
                Err(e) => {
                    done.left += 1;
                    done.problem.get_or_insert(e.to_string());
                }
            }
        }
        Ok(done)
    }

    fn remove(p: &Path) -> std::io::Result<()> {
        if !crate::paths::is_real_dir(p) {
            return std::fs::remove_file(p); // for a link, only the link
        }
        std::fs::remove_dir_all(p).or_else(|_| {
            // Some tools make their folders read-only, and nothing can be
            // removed from those.
            make_writable(p);
            std::fs::remove_dir_all(p)
        })
    }

    fn make_writable(dir: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                make_writable(&e.path());
            }
        }
    }

    /// Linux keeps a note of where each item came from.
    pub(super) fn forget_removed(trash: &Path) {
        for e in std::fs::read_dir(trash.join("info"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name();
            let Some(item) = name.to_str().and_then(|n| n.strip_suffix(".trashinfo")) else {
                continue;
            };
            if std::fs::symlink_metadata(trash.join("files").join(item)).is_err() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        // The sizes of folders in it; file managers make this list again.
        let _ = std::fs::remove_file(trash.join("directorysizes"));
    }
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
        SHERB_NOSOUND, SHQUERYRBINFO,
    };

    pub fn info() -> Result<TrashInfo, String> {
        let mut q = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            i64Size: 0,
            i64NumItems: 0,
        };
        // SAFETY: a null path means every drive; `q` has its size set and
        // outlives the call.
        let code = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut q) };
        if code != 0 {
            return Err(format!(
                "Windows did not say what is in the Recycle Bin ({code:#x})"
            ));
        }
        let (items, bytes) = (q.i64NumItems, q.i64Size);
        Ok(TrashInfo {
            items: items.max(0) as u64,
            bytes: bytes.max(0) as u64,
        })
    }

    pub fn empty(_cancel: &AtomicBool) -> Result<Emptied, String> {
        let before = info()?;
        if before.items == 0 {
            return Ok(Emptied::default());
        }
        // SAFETY: no window, and a null path means every drive. NKCleaner has
        // asked the user already.
        let code = unsafe {
            SHEmptyRecycleBinW(
                std::ptr::null_mut(),
                std::ptr::null(),
                SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
            )
        };
        let after = info()?;
        Ok(Emptied {
            bytes: before.bytes.saturating_sub(after.bytes),
            left: after.items,
            problem: (after.items > 0)
                .then(|| format!("Windows could not remove everything ({code:#x})")),
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::system::{empty_folder, forget_removed, info_of};
    use super::*;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn empties_only_the_trash() {
        let t = tempfile::tempdir().unwrap();
        let (trash, outside) = (t.path().join("Trash"), t.path().join("outside"));
        let files = trash.join("files");
        fs::create_dir_all(files.join("project/locked")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("mine"), "x").unwrap();
        fs::write(files.join("project/locked/a"), vec![1; 9000]).unwrap();
        fs::write(files.join(".DS_Store"), "x").unwrap();
        fs::write(trash.join("info/project.trashinfo"), "x").unwrap();
        symlink(&outside, files.join("link")).unwrap();
        let read_only = fs::Permissions::from_mode(0o500);
        fs::set_permissions(files.join("project/locked"), read_only).unwrap();

        let found = info_of(&files).unwrap();
        assert_eq!(found.items, 2);
        assert!(found.bytes >= 9000);

        let done = empty_folder(&files, &AtomicBool::new(false)).unwrap();
        forget_removed(&trash);
        assert_eq!((done.left, done.problem), (0, None));
        assert!(done.bytes >= 9000);
        assert_eq!(info_of(&files).unwrap(), TrashInfo::default());
        assert!(!trash.join("info/project.trashinfo").exists());
        assert!(outside.join("mine").exists());
    }

    #[test]
    fn refuses_a_trash_that_is_a_link() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("mine"), "x").unwrap();
        symlink(t.path(), t.path().join("Trash")).unwrap();
        assert!(info_of(&t.path().join("Trash")).is_err());
        assert!(empty_folder(&t.path().join("Trash"), &AtomicBool::new(false)).is_err());
        assert_eq!(info_of(&t.path().join("none")), Ok(TrashInfo::default()));
    }

    #[test]
    fn a_protected_trash_is_not_emptied() {
        let home = dirs::home_dir().unwrap();
        assert!(empty(&[home], &AtomicBool::new(true), None).is_err());
    }
}
