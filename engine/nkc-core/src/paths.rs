//! Path helpers: template expansion and OS identification.

use std::path::{Path, PathBuf};

/// The OS name used by rule `os` filters.
pub fn current_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// Directories used to expand rule path templates. Injectable for tests.
#[derive(Debug, Clone)]
pub struct BaseDirs {
    pub home: PathBuf,
    /// Per-user cache folder (Windows: `%LOCALAPPDATA%`).
    pub cache: PathBuf,
    /// Per-user local data folder (Windows: `%LOCALAPPDATA%`).
    pub local: PathBuf,
    /// Per-user app config folder, where Electron apps keep their data
    /// (Windows: `%APPDATA%`, macOS: `~/Library/Application Support`).
    pub config: PathBuf,
    pub downloads: PathBuf,
    pub desktop: PathBuf,
}

impl BaseDirs {
    pub fn from_system() -> Option<Self> {
        let home = dirs::home_dir()?;
        let cache = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));
        let local = dirs::data_local_dir().unwrap_or_else(|| home.join(".local/share"));
        let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let downloads = dirs::download_dir().unwrap_or_else(|| home.join("Downloads"));
        let desktop = dirs::desktop_dir().unwrap_or_else(|| home.join("Desktop"));
        Some(Self {
            home,
            cache,
            local,
            config,
            downloads,
            desktop,
        })
    }

    /// For tests: everything rooted under one directory, laid out like macOS.
    pub fn rooted_at(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            cache: home.join("Library/Caches"),
            local: home.join("Library/Application Support"),
            config: home.join("Library/Application Support"),
            downloads: home.join("Downloads"),
            desktop: home.join("Desktop"),
        }
    }

    /// For tests: everything rooted under one directory, laid out like Windows.
    pub fn rooted_at_windows(home: &Path) -> Self {
        let local = home.join("AppData").join("Local");
        Self {
            home: home.to_path_buf(),
            cache: local.clone(),
            local,
            config: home.join("AppData").join("Roaming"),
            downloads: home.join("Downloads"),
            desktop: home.join("Desktop"),
        }
    }

    /// For tests: everything rooted under one directory, laid out like Linux.
    pub fn rooted_at_linux(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            cache: home.join(".cache"),
            local: home.join(".local/share"),
            config: home.join(".config"),
            downloads: home.join("Downloads"),
            desktop: home.join("Desktop"),
        }
    }

    /// Expand `~`, `{cache}`, `{local}` and `{config}` at the start of a template.
    pub fn expand(&self, template: &str) -> PathBuf {
        let (base, rest) = if let Some(r) = template.strip_prefix("~") {
            (&self.home, r)
        } else if let Some(r) = template.strip_prefix("{cache}") {
            (&self.cache, r)
        } else if let Some(r) = template.strip_prefix("{local}") {
            (&self.local, r)
        } else if let Some(r) = template.strip_prefix("{config}") {
            (&self.config, r)
        } else {
            return PathBuf::from(template);
        };
        let rest = rest.trim_start_matches(['/', '\\']);
        let mut p = base.clone();
        for part in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p
    }

    /// Expand a template and resolve a `*` wildcard in its final component to
    /// the existing directories it matches. Returns only existing, non-symlink
    /// directories.
    pub fn resolve(&self, template: &str) -> Vec<PathBuf> {
        let p = self.expand(template);
        let name = match p.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => return vec![],
        };
        if !name.contains('*') {
            return if is_real_dir(&p) { vec![p] } else { vec![] };
        }
        let Some(parent) = p.parent() else {
            return vec![];
        };
        let (prefix, suffix) = name.split_once('*').unwrap();
        let Ok(rd) = std::fs::read_dir(parent) else {
            return vec![];
        };
        let mut out: Vec<PathBuf> = rd
            .filter_map(Result::ok)
            .filter(|e| {
                let n = e.file_name();
                let n = n.to_string_lossy();
                n.len() >= prefix.len() + suffix.len()
                    && n.starts_with(prefix)
                    && n.ends_with(suffix)
            })
            .map(|e| e.path())
            .filter(|p| is_real_dir(p))
            .collect();
        out.sort();
        out
    }
}

/// The real location of `p`, with symlinks resolved and the on-disk letter
/// case. On Windows this is a plain `C:\...` path where possible, not the
/// `\\?\C:\...` form of `std::fs::canonicalize`, which compares unequal to
/// ordinary paths and which git and Explorer do not accept.
///
/// Every path comparison in the engine must go through this.
pub fn canonical(p: &Path) -> std::io::Result<PathBuf> {
    dunce::canonicalize(p)
}

/// [`canonical`], or `p` itself if it does not exist.
pub(crate) fn canonical_or_same(p: &Path) -> PathBuf {
    canonical(p).unwrap_or_else(|_| p.to_path_buf())
}

/// `p` in the form used for comparisons: lower-case on Windows, whose file
/// systems ignore case, and unchanged elsewhere.
fn compare_key(p: &Path) -> PathBuf {
    if cfg!(windows) {
        // Drop the verbatim prefix `canonical` keeps for very long paths, so
        // those still match the plain form of their parents.
        let s = p.to_string_lossy().to_lowercase();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s))
    } else {
        p.to_path_buf()
    }
}

/// Do two canonical paths name the same location?
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    compare_key(a) == compare_key(b)
}

/// Is canonical path `p` equal to or below `base`?
pub(crate) fn is_within(p: &Path, base: &Path) -> bool {
    compare_key(p).starts_with(compare_key(base))
}

/// Can this program read every file of the user? Always true outside macOS.
pub fn has_full_disk_access() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    // Only readable with Full Disk Access, and trying does not ask the user.
    dirs::home_dir().is_some_and(|h| {
        std::fs::File::open(h.join("Library/Application Support/com.apple.TCC/TCC.db")).is_ok()
    })
}

/// Why NKCleaner must not remove anything as this user, if so. Run with `sudo`,
/// it would clean the wrong home folder, or fill the Trash with files that
/// their owner cannot restore. Signing in as root, as in a container, is fine.
pub fn wrong_user() -> Option<&'static str> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: `geteuid` has no preconditions.
        let root = unsafe { libc::geteuid() } == 0;
        let raised = ["SUDO_UID", "PKEXEC_UID", "DOAS_USER"]
            .iter()
            .any(|v| std::env::var_os(v).is_some());
        let home_owner = dirs::home_dir()
            .and_then(|h| std::fs::metadata(h).ok())
            .map(|m| m.uid());
        if runs_as_someone_else(root, raised, home_owner) {
            return Some("NKCleaner is running as an administrator (sudo). Start it as yourself.");
        }
    }
    None
}

#[cfg(unix)]
fn runs_as_someone_else(root: bool, raised: bool, home_owner: Option<u32>) -> bool {
    root && (raised || home_owner.is_some_and(|uid| uid != 0))
}

/// Start a program without flashing a console window on Windows.
pub(crate) fn background_command(prog: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(prog);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// True for an existing directory that is not itself a symlink. (On Windows,
/// junctions and folders used as mount points count as symlinks.)
pub fn is_real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_dir())
        .unwrap_or(false)
}

pub(crate) fn unix_secs(t: std::time::SystemTime) -> Option<i64> {
    t.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

pub(crate) fn now_unix() -> i64 {
    unix_secs(std::time::SystemTime::now()).unwrap_or(0)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn sudo_is_the_wrong_user_but_signing_in_as_root_is_not() {
        assert!(!runs_as_someone_else(false, false, Some(501)));
        assert!(runs_as_someone_else(true, true, Some(0)));
        assert!(runs_as_someone_else(true, false, Some(501)));
        assert!(!runs_as_someone_else(true, false, Some(0)));
    }
}
