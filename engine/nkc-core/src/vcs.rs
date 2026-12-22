//! Git checks: never clean folders that hold tracked files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Nearest ancestor (including `p`) that contains `.git`.
pub fn repo_root(p: &Path) -> Option<PathBuf> {
    p.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

fn git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    c
}

/// Which of `targets` (paths relative to `project`) contain tracked files.
///
/// Returns `None` if git could not answer (not installed, not a repo, broken
/// repo). Callers must then treat every target as possibly tracked.
pub fn tracked_targets(project: &Path, targets: &[String]) -> Option<HashSet<String>> {
    if targets.is_empty() {
        return Some(HashSet::new());
    }
    let out = git(project)
        .args(["ls-files", "-z", "--"])
        .args(targets)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut hit = HashSet::new();
    for file in out.stdout.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let file = String::from_utf8_lossy(file);
        for t in targets {
            if file == t.as_str() || file.starts_with(&format!("{t}/")) {
                hit.insert(t.clone());
            }
        }
    }
    Some(hit)
}

/// Does the project directory have uncommitted changes?
pub fn is_dirty(project: &Path) -> bool {
    git(project)
        .args(["status", "--porcelain", "--", "."])
        .output()
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false)
}
