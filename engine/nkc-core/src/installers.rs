//! Installer files and unfinished downloads left behind in Downloads, on the
//! Desktop, in Documents and directly in the home folder.
//!
//! Unlike build output these are the user's own downloads, so nothing here is
//! ever selected for the user.

use crate::guard::cloud_folders;
use crate::model::SizeInfo;
use crate::paths::{
    background_command, canonical_or_same, is_within, now_unix, unix_secs, BaseDirs,
};
use crate::rules::RuleSet;
use crate::size::measure_file;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Installer,
    /// A `.zip` with nothing but an app or an installer in it.
    Archive,
    /// What a browser wrote until a download stopped.
    Unfinished,
}

impl Kind {
    /// Rule id, and name for `--only`, of these candidates.
    pub fn rule_id(self) -> &'static str {
        match self {
            Kind::Installer | Kind::Archive => "installer",
            Kind::Unfinished => "unfinished_download",
        }
    }

    /// What the name of the file does not say.
    pub fn note(self) -> Option<&'static str> {
        match self {
            Kind::Installer => None,
            Kind::Archive => Some("Not regenerable: a .zip with only an app or installer in it"),
            Kind::Unfinished => Some("Not regenerable: a download that was never finished"),
        }
    }
}

/// Always installers or disk images. Not here: `.AppImage`, which is the app
/// itself.
const EXTENSIONS: &[&str] = &[
    "dmg", "pkg", "mpkg", "xip", "iso", "msi", "msix", "deb", "rpm",
];

/// What Chromium, Firefox, Opera and old versions of Edge call a download that
/// is not finished.
const UNFINISHED: &[&str] = &["crdownload", "part", "opdownload", "partial"];

/// A download that nothing was added to for this long is not running anymore.
const UNFINISHED_AFTER: i64 = 7 * 86_400;

pub struct Installer {
    pub kind: Kind,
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

fn kind_of_name(name: &str) -> Option<Kind> {
    if is_installer_name(name) {
        return Some(Kind::Installer);
    }
    let (_, ext) = name.rsplit_once('.').filter(|n| !n.0.is_empty())?;
    let ext = ext.to_lowercase();
    match ext.as_str() {
        "zip" => Some(Kind::Archive),
        e if UNFINISHED.contains(&e) => Some(Kind::Unfinished),
        _ => None,
    }
}

/// Does this `.zip` hold an app or an installer, and next to it at most a few
/// texts? Reads only the list of what is in it.
fn holds_only_an_installer(zip: &Path) -> bool {
    std::fs::File::open(zip)
        .ok()
        .and_then(|f| names_in_zip(f).ok()?)
        .is_some_and(|names| only_an_installer(&names))
}

/// The names in a `.zip`, from the list at its end. `None` if it is not one, or
/// so large that it uses the newer form of that list.
fn names_in_zip(mut f: impl Read + Seek) -> std::io::Result<Option<Vec<String>>> {
    const END: usize = 22;
    const MAX_LIST: u64 = 64 << 20;
    let number = |b: &[u8], at: usize, len: usize| {
        let bytes = b.get(at..at + len)?;
        Some(bytes.iter().rev().fold(0, |n, b| n << 8 | u64::from(*b)))
    };
    // The last record, which only a comment of up to 64 KB can follow.
    let length = f.seek(SeekFrom::End(0))?;
    let from = length.saturating_sub((END + 0xffff) as u64);
    f.seek(SeekFrom::Start(from))?;
    let mut tail = Vec::new();
    f.by_ref().take(length - from).read_to_end(&mut tail)?;
    let Some(end) = tail.windows(4).rposition(|w| w == b"PK\x05\x06") else {
        return Ok(None);
    };
    let (Some(size), Some(start)) = (number(&tail, end + 12, 4), number(&tail, end + 16, 4)) else {
        return Ok(None);
    };
    if size > MAX_LIST || start + size > length {
        return Ok(None);
    }
    f.seek(SeekFrom::Start(start))?;
    let mut list = Vec::new();
    f.take(size).read_to_end(&mut list)?;

    let mut names = Vec::new();
    let mut at = 0;
    while at < list.len() {
        let lengths = [28, 30, 32].map(|field| number(&list, at + field, 2));
        let [Some(name), Some(extra), Some(comment)] = lengths else {
            return Ok(None);
        };
        let start = at + 46;
        let text = list.get(start..start + name as usize);
        let Some(text) = text.filter(|_| list[at..].starts_with(b"PK\x01\x02")) else {
            return Ok(None);
        };
        names.push(String::from_utf8_lossy(text).into_owned());
        at = start + (name + extra + comment) as usize;
    }
    Ok(Some(names))
}

fn only_an_installer(names: &[String]) -> bool {
    let mut found = false;
    for name in names.iter().filter(|n| !n.ends_with('/')) {
        let parts: Vec<&str> = name.split(['/', '\\']).collect();
        let (file, folders) = parts.split_last().unwrap_or((&"", &[]));
        let lower = file.to_lowercase();
        // An app deeper down is part of something else.
        let in_app = folders
            .iter()
            .take(2)
            .any(|f| f.len() > 4 && f.to_lowercase().ends_with(".app"));
        if in_app || folders.len() <= 1 && is_installer_name(file) {
            found = true;
        } else if folders.first() != Some(&"__MACOSX")
            && lower != ".ds_store"
            && ![
                ".txt", ".md", ".rtf", ".pdf", ".html", ".url", "license", "readme",
            ]
            .iter()
            .any(|end| lower.ends_with(end))
        {
            return false;
        }
    }
    found
}

/// The folders searched. One kept in the cloud is left out: removing a file
/// there removes it from the cloud too.
fn folders(base: &BaseDirs) -> Vec<PathBuf> {
    let cloud = cloud_folders(&base.home);
    [&base.downloads, &base.desktop, &base.documents]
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
    // Some programs save there; the folders in it are searched above or not
    // for downloads.
    out.extend(entries(&base.home).iter().filter_map(installer));
    // One of the folders can be the home folder itself, or be in another.
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    found
}

fn entries(dir: &Path) -> Vec<std::fs::DirEntry> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default()
}

fn installer(e: &std::fs::DirEntry) -> Option<Installer> {
    let kind = kind_of_name(&e.file_name().to_string_lossy())?;
    let md = e.metadata().ok()?; // does not follow symlinks
    let size = measure_file(e, &md);
    let modified = md.modified().ok().and_then(unix_secs);
    // A file that takes no space, such as one that is only in iCloud. Looking
    // into a `.zip` there would download it.
    if !md.is_file() || size.reclaimable == 0 || !counts(kind, &e.path(), modified) {
        return None;
    }
    Some(Installer {
        kind,
        path: e.path(),
        size,
        modified,
    })
}

fn counts(kind: Kind, path: &Path, modified: Option<i64>) -> bool {
    match kind {
        Kind::Installer => true,
        Kind::Archive => holds_only_an_installer(path),
        Kind::Unfinished => modified.is_some_and(|t| now_unix() - t > UNFINISHED_AFTER),
    }
}

/// Is `path` still in a place [`find`] looks, and the same file as in the scan?
pub fn check_unchanged(
    base: &BaseDirs,
    path: &Path,
    length: u64,
    modified: Option<i64>,
) -> Result<(), String> {
    let parent = path.parent().ok_or("path has no folder")?;
    let known = parent == base.home
        || folders(base)
            .iter()
            .any(|f| parent == f || parent.parent() == Some(f));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let kind = kind_of_name(&name).filter(|_| known);
    let kind = kind.ok_or("path is not an installer in a folder for downloads")?;
    let md = std::fs::symlink_metadata(path).map_err(|_| "path does not exist")?;
    if !md.is_file() || md.len() != length || md.modified().ok().and_then(unix_secs) != modified {
        return Err("the file changed since the scan; scan again".into());
    }
    if !counts(kind, path, modified) {
        return Err("path is not an installer or an old unfinished download".into());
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

    /// A `.zip` with empty files, as far as this module reads it.
    fn zip(names: &[&str]) -> Vec<u8> {
        let mut out = b"data".to_vec();
        let start = out.len() as u32;
        for n in names {
            let mut header = [0; 46];
            header[..4].copy_from_slice(b"PK\x01\x02");
            header[28..30].copy_from_slice(&(n.len() as u16).to_le_bytes());
            header[32] = 2;
            out.extend(header);
            out.extend(n.as_bytes());
            out.extend(b"hi");
        }
        let size = out.len() as u32 - start;
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[12..16].copy_from_slice(&size.to_le_bytes());
        end[16..20].copy_from_slice(&start.to_le_bytes());
        out.extend(end);
        out.extend(b"a comment");
        out
    }

    #[test]
    fn reads_the_names_in_a_zip() {
        let read = |b: &[u8]| names_in_zip(std::io::Cursor::new(b.to_vec())).unwrap();
        let names = ["A.app/Contents/Info.plist", "README.md"];
        let good = zip(&names);
        assert_eq!(read(&good), Some(names.map(String::from).to_vec()));
        assert_eq!(read(b""), None);
        assert_eq!(read(b"not a zip"), None);
        // Whatever is cut off or changed must not end in a panic.
        for i in 0..good.len() {
            read(&good[..i]);
            let mut bad = good.clone();
            bad[i] = 0xff;
            read(&bad);
        }
    }

    #[test]
    fn knows_a_zip_that_only_holds_an_installer() {
        let only = |names: &[&str]| {
            only_an_installer(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
        };
        assert!(only(&["My.app/Contents/MacOS/My", "__MACOSX/My.app/._x"]));
        assert!(only(&["Tool-1.2/Tool.dmg", "Tool-1.2/LICENSE"]));
        assert!(only(&["setup.exe", "readme.txt"]));
        assert!(!only(&["photos/1.jpg", "photos/2.jpg"]));
        assert!(!only(&["project/build/out/My.app/Info.plist"]));
        assert!(!only(&["setup.exe", "my-thesis.docx"]));
        assert!(!only(&["readme.txt"]));
        assert!(!only(&[]));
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
