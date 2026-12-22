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
    pub cache: PathBuf,
    pub local: PathBuf,
}

impl BaseDirs {
    pub fn from_system() -> Option<Self> {
        let home = dirs::home_dir()?;
        let cache = dirs::cache_dir().unwrap_or_else(|| home.join(".cache"));
        let local = dirs::data_local_dir().unwrap_or_else(|| home.join(".local/share"));
        Some(Self { home, cache, local })
    }

    /// For tests: everything rooted under one directory, laid out like macOS.
    pub fn rooted_at(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            cache: home.join("Library/Caches"),
            local: home.join("Library/Application Support"),
        }
    }

    /// Expand `~`, `{cache}` and `{local}` at the start of a template.
    pub fn expand(&self, template: &str) -> PathBuf {
        let (base, rest) = if let Some(r) = template.strip_prefix("~") {
            (&self.home, r)
        } else if let Some(r) = template.strip_prefix("{cache}") {
            (&self.cache, r)
        } else if let Some(r) = template.strip_prefix("{local}") {
            (&self.local, r)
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

/// True for an existing directory that is not itself a symlink.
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
