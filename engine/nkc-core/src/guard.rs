//! The last line of defence before anything is removed.
//!
//! The guard is independent of the rules: even if a rule (built-in or user
//! supplied) matched something it should not have, a path is only ever
//! removed if it passes every check here. The UI cannot override it.

use crate::paths::{canonical, canonical_or_same, is_within, same_path};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GuardError {
    #[error("path is not absolute")]
    NotAbsolute,
    #[error("path does not exist")]
    NotFound,
    #[error("path is a symbolic link")]
    Symlink,
    #[error("path is not a directory")]
    NotDirectory,
    #[error("path is a mount point or volume root")]
    MountPoint,
    #[error("path is too close to the file-system root")]
    TooShallow,
    #[error("path is a protected folder: {0}")]
    Protected(String),
    #[error("path is inside a protected location: {0}")]
    ProtectedArea(String),
    #[error("path is not on a local drive")]
    NotLocal,
    #[error("path is outside the allowed location {0}")]
    OutsideRoot(String),
}

/// Protected locations, resolved against a home directory.
#[derive(Debug, Clone)]
pub struct Guard {
    home: PathBuf,
    /// Never removable themselves (their contents may be).
    exact: Vec<PathBuf>,
    /// Neither they nor anything below them is removable.
    areas: Vec<PathBuf>,
}

/// Folder names that are never removable wherever they appear in a path.
const PROTECTED_COMPONENTS: &[&str] = &[
    ".git",
    ".ssh",
    ".gnupg",
    "$RECYCLE.BIN",
    "System Volume Information",
];
const PROTECTED_SUFFIXES: &[&str] = &[".photoslibrary", ".musiclibrary", ".tvlibrary"];

impl Guard {
    pub fn for_system() -> Option<Self> {
        Some(Self::new(&dirs::home_dir()?))
    }

    pub fn new(home: &Path) -> Self {
        let home = canonical_or_same(home);
        let h = |p: &str| home.join(p);

        let mut exact = vec![home.clone()];
        for p in [
            "Desktop",
            "Documents",
            "Downloads",
            "Pictures",
            "Movies",
            "Music",
            "Public",
            "Applications",
            "Developer",
            "Library",
            "Library/Developer",
            "Library/Developer/Xcode",
            "Library/Caches",
            "Library/Application Support",
            "Library/Preferences",
            ".config",
            ".local",
            ".local/share",
            ".cache",
            ".cargo",
            ".gradle",
            ".npm",
            ".pub-cache",
            ".rustup",
            "AppData",
            "AppData/Local",
            "AppData/LocalLow",
            "AppData/Roaming",
            // Windows tool folders that also hold installed programs or
            // settings: only folders inside them may be cleaned.
            "AppData/Local/Composer",
            "AppData/Local/Google",
            "AppData/Local/JetBrains",
            "AppData/Local/NuGet",
            "AppData/Local/Pub",
            "AppData/Local/Pub/Cache",
            "AppData/Local/Temp",
            "AppData/Local/Yarn",
            "AppData/Local/npm-cache",
            "AppData/Local/pip",
            "AppData/Local/pnpm",
            "AppData/Local/vcpkg",
            "AppData/Roaming/Code",
            ".nuget",
            "scoop",
            // AI tool folders: their contents may be cleaned, never the folder.
            ".claude",
            ".codex",
            ".gemini",
            ".antigravity",
            ".cursor",
            ".codeium",
            ".windsurf",
            ".copilot",
            ".ollama",
            ".lmstudio",
            ".cache/huggingface",
            "Library/Application Support/Claude",
            "Library/Application Support/Antigravity",
            "Library/Application Support/Antigravity IDE",
            "Library/Application Support/Cursor",
            "Library/Application Support/Windsurf",
            "AppData/Roaming/Claude",
            "AppData/Roaming/Antigravity",
            "AppData/Roaming/Antigravity IDE",
            "AppData/Roaming/Cursor",
            "AppData/Roaming/Windsurf",
        ] {
            exact.push(h(p));
        }
        // The user's folders as the OS reports them: on Windows they are often
        // moved to another drive or into OneDrive.
        exact.extend(
            [
                dirs::desktop_dir(),
                dirs::document_dir(),
                dirs::download_dir(),
                dirs::picture_dir(),
                dirs::video_dir(),
                dirs::audio_dir(),
                dirs::public_dir(),
                dirs::data_dir(),
                dirs::data_local_dir(),
                dirs::config_dir(),
                dirs::cache_dir(),
            ]
            .into_iter()
            .flatten(),
        );

        let mut areas: Vec<PathBuf> = vec![
            h(".ssh"),
            h(".gnupg"),
            h(".aws"),
            h(".kube"),
            h(".docker"),
            h("Library/Mobile Documents"),
            h("Library/CloudStorage"),
            h("Library/Mail"),
            h("Library/Messages"),
            h("Library/Keychains"),
            h("Library/Containers"),
            h("Library/Group Containers"),
            h("Library/Photos"),
            h("Library/Safari"),
            // Windows: Store app data, per-user installed programs, and
            // Windows' own per-user data (credentials, Start menu and so on).
            h("AppData/Local/Packages"),
            h("AppData/Local/Programs"),
            h("AppData/Local/Microsoft"),
            h("AppData/Roaming/Microsoft"),
            h("AppData/Local/JetBrains/Toolbox"),
            h("AppData/Local/Yarn/Data"),
        ];
        areas.extend(system_locations());
        areas.extend(cloud_folders(&home));
        // The real folders behind any of these that are symlinks or junctions.
        for list in [&mut exact, &mut areas] {
            let real: Vec<PathBuf> = list.iter().filter_map(|p| canonical(p).ok()).collect();
            list.extend(real);
        }
        Self { home, exact, areas }
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// Check that `path` may be removed. `root`, if given, is the folder the
    /// path must stay inside (the project root or the cache rule's folder).
    /// Returns the canonical path on success.
    pub fn check(&self, path: &Path, root: Option<&Path>) -> Result<PathBuf, GuardError> {
        if !path.is_absolute() {
            return Err(GuardError::NotAbsolute);
        }
        let meta = std::fs::symlink_metadata(path).map_err(|_| GuardError::NotFound)?;
        if meta.file_type().is_symlink() {
            return Err(GuardError::Symlink);
        }
        if !meta.is_dir() {
            return Err(GuardError::NotDirectory);
        }
        // Resolve symlinked parents so every comparison below is against the
        // real location.
        let canon = canonical(path).map_err(|_| GuardError::NotFound)?;

        if !is_on_local_drive(&canon) {
            return Err(GuardError::NotLocal);
        }
        if is_mount_point(&canon) {
            return Err(GuardError::MountPoint);
        }
        let depth = canon
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        // `C:\Users\me\x` is as deep as `/Users/me/x`, but `D:\app\build` is an
        // ordinary place for a project on Windows. Allow that only for project
        // artifacts, whose project folder the cleaner has already verified.
        let min_depth = if cfg!(windows) && root.is_some() {
            2
        } else {
            3
        };
        if depth < min_depth {
            return Err(GuardError::TooShallow);
        }
        if let Some(e) = self.exact.iter().find(|e| same_path(e, &canon)) {
            return Err(GuardError::Protected(e.display().to_string()));
        }
        if let Some(a) = self.areas.iter().find(|a| is_within(&canon, a)) {
            return Err(GuardError::ProtectedArea(a.display().to_string()));
        }
        for c in canon.components() {
            if let Component::Normal(n) = c {
                let n = n.to_string_lossy();
                let lower = n.to_ascii_lowercase();
                if PROTECTED_COMPONENTS
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(&n))
                    || PROTECTED_SUFFIXES.iter().any(|s| lower.ends_with(s))
                {
                    return Err(GuardError::ProtectedArea(n.into_owned()));
                }
            }
        }
        if let Some(root) = root {
            let root_c = canonical_or_same(root);
            if same_path(&canon, &root_c) || !is_within(&canon, &root_c) {
                return Err(GuardError::OutsideRoot(root_c.display().to_string()));
            }
        }
        Ok(canon)
    }
}

/// Folders that belong to the operating system or to installed programs.
pub fn system_locations() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        // Windows may be installed on a drive other than C:. The usual paths
        // stay in the list in case a variable is missing.
        let mut out: Vec<PathBuf> = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .into_iter()
        .filter_map(env_folder)
        .collect();
        out.extend(
            [
                "C:\\Windows",
                "C:\\Program Files",
                "C:\\Program Files (x86)",
                "C:\\ProgramData",
            ]
            .map(PathBuf::from),
        );
        out
    }
    #[cfg(not(windows))]
    [
        "/System",
        "/Library",
        "/Applications",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/opt",
        "/private/etc",
        "/private/var/db",
        "/boot",
        "/lib",
        "/lib64",
        "/proc",
        "/sys",
        "/dev",
        "/snap",
        "/var/lib",
        "/var/log",
    ]
    .map(PathBuf::from)
    .to_vec()
}

/// OneDrive folders on Windows. Deleting a file there also deletes it from the
/// cloud. (On macOS these are under `~/Library/CloudStorage`.)
#[cfg(windows)]
pub fn cloud_folders(home: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(env_folder)
        .collect();
    // "OneDrive" and "OneDrive - Company"
    if let Ok(rd) = std::fs::read_dir(home) {
        out.extend(rd.flatten().map(|e| e.path()).filter(|p| {
            p.file_name().is_some_and(|n| {
                n.to_string_lossy()
                    .to_ascii_lowercase()
                    .starts_with("onedrive")
            })
        }));
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(not(windows))]
pub fn cloud_folders(_home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

/// The folder an environment variable names. Ignores empty and relative values
/// and bare drive roots, which would match far too much.
#[cfg(windows)]
fn env_folder(var: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(var)?);
    (p.is_absolute() && p.parent().is_some()).then_some(p)
}

/// Network shares and mapped network drives have no Recycle Bin.
#[cfg(windows)]
fn is_on_local_drive(canon: &Path) -> bool {
    use std::path::Prefix;
    matches!(
        canon.components().next(),
        Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    )
}

#[cfg(not(windows))]
fn is_on_local_drive(_canon: &Path) -> bool {
    true
}

/// A directory on a different device than its parent is a mount point.
#[cfg(unix)]
pub fn is_mount_point(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = p.parent() else {
        return true;
    };
    match (
        std::fs::symlink_metadata(p),
        std::fs::symlink_metadata(parent),
    ) {
        (Ok(a), Ok(b)) => a.dev() != b.dev(),
        _ => true,
    }
}

#[cfg(not(unix))]
pub fn is_mount_point(p: &Path) -> bool {
    // A drive root has no parent. Volumes mounted in a folder are reparse
    // points, which std reports as symlinks, so they never get this far.
    p.parent().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, Guard, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let g = Guard::new(&home);
        let home = canonical(&home).unwrap();
        (t, g, home)
    }

    #[test]
    fn allows_build_dir_inside_project() {
        let (_t, g, home) = setup();
        let b = home.join("code/app/build");
        fs::create_dir_all(&b).unwrap();
        assert!(g.check(&b, Some(&home.join("code/app"))).is_ok());
    }

    #[test]
    fn rejects_home_and_protected_folders() {
        let (_t, g, home) = setup();
        for p in ["", "Documents", "Library", "Library/Caches", ".gradle"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
    }

    #[test]
    fn protects_ai_tool_folders_but_not_their_caches() {
        let (_t, g, home) = setup();
        for p in [".claude", ".gemini", "Library/Application Support/Claude"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
        for p in [".claude/debug", "Library/Application Support/Claude/Cache"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(g.check(&d, None).is_ok(), "{p:?} must be allowed");
        }
    }

    #[test]
    fn allows_contents_of_cache_folders() {
        let (_t, g, home) = setup();
        let d = home.join("Library/Caches/Homebrew");
        fs::create_dir_all(&d).unwrap();
        assert!(
            g.check(&d, Some(&d)).is_err(),
            "root itself is not inside root"
        );
        assert!(g.check(&d, None).is_ok());
    }

    #[test]
    fn rejects_protected_areas_and_components() {
        let (_t, g, home) = setup();
        for p in [
            ".ssh/keys",
            "Library/Mobile Documents/x",
            "code/app/.git/objects",
            "Pictures/P.photoslibrary/x",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::ProtectedArea(_))),
                "{p:?} must be rejected"
            );
        }
    }

    #[test]
    fn rejects_symlink_and_escape() {
        let (t, g, home) = setup();
        let outside = t.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let proj = home.join("code/app");
        fs::create_dir_all(&proj).unwrap();
        #[cfg(unix)]
        {
            let link = proj.join("build");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert_eq!(g.check(&link, Some(&proj)), Err(GuardError::Symlink));
        }
        assert!(matches!(
            g.check(&outside, Some(&proj)),
            Err(GuardError::OutsideRoot(_))
        ));
    }

    #[test]
    fn rejects_relative_missing_files_and_shallow() {
        let (_t, g, home) = setup();
        assert_eq!(
            g.check(Path::new("build"), None),
            Err(GuardError::NotAbsolute)
        );
        assert_eq!(g.check(&home.join("nope"), None), Err(GuardError::NotFound));
        let f = home.join("file.txt");
        fs::write(&f, "x").unwrap();
        assert_eq!(g.check(&f, None), Err(GuardError::NotDirectory));
        #[cfg(unix)]
        assert!(g.check(Path::new("/usr"), None).is_err());
    }

    #[test]
    fn protects_windows_app_folders_but_not_their_caches() {
        let (_t, g, home) = setup();
        for p in [
            "AppData/Local",
            "AppData/Local/Yarn",
            "AppData/Local/JetBrains",
            "AppData/Roaming/Code",
            "AppData/Roaming/Claude",
            "scoop",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
        for p in [
            "AppData/Local/Packages/Claude_x/LocalCache",
            "AppData/Local/Programs/App",
            "AppData/Local/JetBrains/Toolbox/apps",
            "AppData/Local/Yarn/Data/global",
            "AppData/Roaming/Microsoft/Credentials",
            "code/$Recycle.Bin/x",
            "code/app/.GIT/objects",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::ProtectedArea(_))),
                "{p:?} must be rejected"
            );
        }
        for p in ["AppData/Local/Yarn/Cache", "AppData/Roaming/Code/Cache"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(g.check(&d, None).is_ok(), "{p:?} must be allowed");
        }
    }

    #[cfg(windows)]
    #[test]
    fn rejects_windows_system_folders_in_any_letter_case() {
        let (_t, g, _home) = setup();
        let root = std::env::var("SystemRoot").unwrap();
        let programs = std::env::var("ProgramFiles").unwrap();
        for p in [
            format!("{root}\\System32\\drivers"),
            format!("{root}\\System32\\drivers").to_uppercase(),
            format!("{root}\\System32\\drivers").to_lowercase(),
            format!(r"\\?\{root}\System32\drivers"),
            format!("{programs}\\Common Files\\System"),
            format!("{programs}\\Common Files\\System").to_uppercase(),
        ] {
            let e = g.check(Path::new(&p), None);
            assert!(matches!(e, Err(GuardError::ProtectedArea(_))), "{p}: {e:?}");
        }
        assert!(g.check(Path::new("C:\\"), None).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_junctions() {
        let (t, g, home) = setup();
        let outside = t.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(home.join("code/app")).unwrap();
        let link = home.join("code").join("app").join("build");
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .unwrap()
            .success();
        assert!(ok, "mklink /J");
        assert_eq!(
            g.check(&link, Some(&home.join("code/app"))),
            Err(GuardError::Symlink)
        );
        assert!(!crate::paths::is_real_dir(&link));
    }
}
