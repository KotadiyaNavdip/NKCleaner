//! Installer files left behind in Downloads and on the Desktop.
//!
//! Unlike build output these are the user's own downloads, so nothing here is
//! ever selected for the user.

use crate::guard::cloud_folders;
use crate::model::SizeInfo;
use crate::paths::{background_command, canonical_or_same, is_within, unix_secs, BaseDirs};
use crate::rules::RuleSet;
use crate::size::measure_file;
use std::path::{Path, PathBuf};

/// Rule id, and name for `--only`, of installer candidates.
pub const RULE_ID: &str = "installer";

/// Always installers or disk images. Not here: `.zip`, which can hold
/// anything, and `.AppImage`, which is the app itself.
const EXTENSIONS: &[&str] = &[
    "dmg", "pkg", "mpkg", "xip", "iso", "msi", "msix", "deb", "rpm",
];

pub struct Installer {
    pub path: PathBuf,
    pub size: SizeInfo,
    pub modified: Option<i64>,
}

pub fn is_installer_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    let Some((stem, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    // Many programs are a single `.exe`, so there the name has to say it. One
    // that uninstalls something may be the only way to do so.
    let says_so = || stem.contains("setup") || stem.replace("uninstall", "").contains("install");
    !stem.is_empty() && (EXTENSIONS.contains(&ext) || ext == "exe" && says_so())
}

/// The folders searched. One kept in the cloud is left out: removing a file
/// there removes it from the cloud too.
fn folders(base: &BaseDirs) -> Vec<PathBuf> {
    let cloud = cloud_folders(&base.home);
    [&base.downloads, &base.desktop]
        .into_iter()
        .filter(|f| {
            let real = canonical_or_same(f);
            !cloud
                .iter()
                .any(|c| is_within(&real, &canonical_or_same(c)))
        })
        .cloned()
        .collect()
}

#[derive(Default)]
pub struct Found {
    pub installers: Vec<Installer>,
    /// Searched folders that exist but could not be opened, so an empty list
    /// does not look like there is nothing in them.
    pub unreadable: Vec<PathBuf>,
}

/// Installer files directly in the searched folders or one folder down.
pub fn find(rules: &RuleSet, base: &BaseDirs) -> Found {
    let mut found = Found::default();
    let out = &mut found.installers;
    for folder in folders(base) {
        let Ok(top) = std::fs::read_dir(&folder) else {
            if folder.exists() {
                found.unreadable.push(folder);
            }
            continue;
        };
        for e in top.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
            if !is_dir {
                out.extend(installer(&e));
            } else if !name.starts_with('.') && !rules.should_skip(&e.path(), &name) {
                out.extend(entries(&e.path()).iter().filter_map(installer));
            }
        }
    }
    found
}

fn entries(dir: &Path) -> Vec<std::fs::DirEntry> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default()
}

fn installer(e: &std::fs::DirEntry) -> Option<Installer> {
    if !is_installer_name(&e.file_name().to_string_lossy()) {
        return None;
    }
    let md = e.metadata().ok()?; // does not follow symlinks
    let size = measure_file(e, &md);
    // A file that takes no space, such as one that is only in iCloud.
    (md.is_file() && size.reclaimable > 0).then(|| Installer {
        path: e.path(),
        size,
        modified: md.modified().ok().and_then(unix_secs),
    })
}

/// Is `path` still in a place [`find`] looks, and the same file as in the scan?
pub fn check_unchanged(
    base: &BaseDirs,
    path: &Path,
    length: u64,
    modified: Option<i64>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("path has no folder")?;
    let known = folders(base)
        .iter()
        .any(|f| parent == f || parent.parent() == Some(f));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !known || !is_installer_name(&name) {
        return Err("path is not an installer in Downloads or on the Desktop".into());
    }
    let md = std::fs::symlink_metadata(path).map_err(|_| "path does not exist")?;
    if !md.is_file() || md.len() != length || md.modified().ok().and_then(unix_secs) != modified {
        return Err("the file changed since the scan; scan again".into());
    }
    Ok(())
}

/// Disk images that are open right now, or `None` if the system did not say.
/// Always empty on Windows, where an open image cannot be moved.
pub fn mounted_images() -> Option<Vec<PathBuf>> {
    if cfg!(windows) {
        return Some(Vec::new());
    }
    if cfg!(target_os = "linux") {
        return loop_images(Path::new("/sys/block"));
    }
    let out = background_command("/usr/bin/hdiutil")
        .arg("info")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| image_paths(&String::from_utf8_lossy(&out.stdout)))
}

/// Files that Linux shows as disks, listed in `/sys/block/loop*/loop`.
fn loop_images(devices: &Path) -> Option<Vec<PathBuf>> {
    let images = std::fs::read_dir(devices)
        .ok()?
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("loop/backing_file")).ok())
        .map(|file| PathBuf::from(file.trim_end_matches('\n')))
        .collect();
    Some(images)
}

pub fn can_be_mounted(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("dmg") || e.eq_ignore_ascii_case("iso"))
}

pub fn is_mounted(path: &Path, mounted: &[PathBuf]) -> bool {
    let real = canonical_or_same(path);
    mounted.iter().any(|m| canonical_or_same(m) == real)
}

fn image_paths(info: &str) -> Vec<PathBuf> {
    info.lines()
        .filter_map(|l| l.strip_prefix("image-path")?.trim_start().strip_prefix(':'))
        .map(|p| PathBuf::from(p.trim()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_installers_by_name() {
        for yes in [
            "App.dmg",
            "Tool-1.2.PKG",
            "ubuntu.iso",
            "code_1.2_amd64.deb",
            "VSCodeUserSetup-x64.exe",
            "python-installer.exe",
            "Uninstaller-Tool-Setup.exe",
        ] {
            assert!(is_installer_name(yes), "{yes}");
        }
        for no in [
            "rufus-4.5.exe",
            "uninstall.exe",
            "Uninstaller.exe",
            "photos.zip",
            "Krita.AppImage",
            "dmg",
            ".dmg",
            "App.dmg.crdownload",
            "setup.txt",
        ] {
            assert!(!is_installer_name(no), "{no}");
        }
    }

    #[test]
    fn reads_the_open_images() {
        let info = "framework       : 710\n====\n\
            image-path      : /Users/a/Downloads/My App: 2.dmg\n\
            image-alias     : /Users/a/other.dmg\n/dev/disk4\n";
        assert_eq!(
            image_paths(info),
            [PathBuf::from("/Users/a/Downloads/My App: 2.dmg")]
        );
    }

    #[test]
    fn reads_the_images_linux_has_open() {
        let t = tempfile::tempdir().unwrap();
        let open = t.path().join("loop3/loop");
        std::fs::create_dir_all(&open).unwrap();
        std::fs::create_dir_all(t.path().join("sda")).unwrap();
        std::fs::write(open.join("backing_file"), "/home/a/my os.iso\n").unwrap();
        assert_eq!(
            loop_images(t.path()),
            Some(vec![PathBuf::from("/home/a/my os.iso")])
        );
        assert_eq!(loop_images(&t.path().join("none")), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_lists_open_images() {
        assert!(mounted_images().is_some());
    }
}
