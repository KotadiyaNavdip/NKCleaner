//! The last line of defence before anything is removed.
//!
//! The guard is independent of the rules: even if a rule (built-in or user
//! supplied) matched something it should not have, a path is only ever
//! removed if it passes every check here. The UI cannot override it.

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
const PROTECTED_COMPONENTS: &[&str] = &[".git", ".ssh", ".gnupg"];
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
            "AppData/Roaming",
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
        ] {
            exact.push(h(p));
        }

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
        ];
        if cfg!(windows) {
            for p in [
                "C:\\Windows",
                "C:\\Program Files",
                "C:\\Program Files (x86)",
                "C:\\ProgramData",
            ] {
                areas.push(PathBuf::from(p));
            }
        } else {
            for p in [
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
            ] {
                areas.push(PathBuf::from(p));
            }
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
        let canon = std::fs::canonicalize(path).map_err(|_| GuardError::NotFound)?;

        if is_mount_point(&canon) {
            return Err(GuardError::MountPoint);
        }
        let depth = canon
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        if depth < 3 {
            return Err(GuardError::TooShallow);
        }
        if let Some(e) = self.exact.iter().find(|e| **e == canon) {
            return Err(GuardError::Protected(e.display().to_string()));
        }
        if let Some(a) = self.areas.iter().find(|a| canon.starts_with(a)) {
            return Err(GuardError::ProtectedArea(a.display().to_string()));
        }
        for c in canon.components() {
            if let Component::Normal(n) = c {
                let n = n.to_string_lossy();
                if PROTECTED_COMPONENTS.contains(&n.as_ref())
                    || PROTECTED_SUFFIXES.iter().any(|s| n.ends_with(s))
                {
                    return Err(GuardError::ProtectedArea(n.into_owned()));
                }
            }
        }
        if let Some(root) = root {
            let root_c = canonical_or_same(root);
            if canon == root_c || !canon.starts_with(&root_c) {
                return Err(GuardError::OutsideRoot(root_c.display().to_string()));
            }
        }
        Ok(canon)
    }
}

fn canonical_or_same(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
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
    // A drive root has no parent.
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
        let home = fs::canonicalize(&home).unwrap();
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
        let link = proj.join("build");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        #[cfg(unix)]
        assert_eq!(g.check(&link, Some(&proj)), Err(GuardError::Symlink));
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
}
