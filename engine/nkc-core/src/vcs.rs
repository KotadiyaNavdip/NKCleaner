//! Git checks: never clean folders that hold tracked files.

use crate::paths::background_command;
use crate::programs::output_within;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

/// Longer than git needs even for a huge repository on a slow disk.
const TIME_LIMIT: Duration = Duration::from_secs(60);

/// Nearest ancestor (including `p`) that contains `.git`.
pub fn repo_root(p: &Path) -> Option<PathBuf> {
    p.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// The git program. On Windows it may be installed without being on PATH.
static GIT: LazyLock<PathBuf> = LazyLock::new(|| {
    #[cfg(windows)]
    {
        let on_path = std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("git.exe").is_file()));
        if !on_path {
            let found = [
                ("ProgramFiles", "Git"),
                ("ProgramFiles(x86)", "Git"),
                ("LOCALAPPDATA", "Programs\\Git"),
            ]
            .into_iter()
            .filter_map(|(var, sub)| Some(PathBuf::from(std::env::var_os(var)?).join(sub)))
            .map(|d| d.join("cmd").join("git.exe"))
            .find(|p| p.is_file());
            if let Some(p) = found {
                return p;
            }
        }
    }
    PathBuf::from("git")
});

fn git(dir: &Path) -> Command {
    let mut c = background_command(&*GIT);
    // Variables such as GIT_DIR, set for example in a git hook, would make it
    // answer for another repository.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
            c.env_remove(name);
        }
    }
    c.env("GIT_OPTIONAL_LOCKS", "0")
        .arg("-C")
        .arg(dir)
        // A repository can name a program to run here.
        .args(["-c", "core.fsmonitor=false"]);
    c
}

/// Which of `targets` (paths relative to `project`) contain tracked files.
///
/// Returns `None` if git could not answer (not installed, not a repo, broken
/// repo). Callers must then treat every target as possibly tracked.
///
/// Letter case is ignored: on Windows and on a default macOS disk the target
/// `build` also names a committed `Build` folder. On a case-sensitive disk this
/// can only keep a folder that could have been cleaned, never the reverse.
pub fn tracked_targets(project: &Path, targets: &[String]) -> Option<HashSet<String>> {
    if targets.is_empty() {
        return Some(HashSet::new());
    }
    let mut ask = git(project);
    ask.args(["--icase-pathspecs", "ls-files", "-z", "--"])
        .args(targets);
    let out = output_within(&mut ask, TIME_LIMIT).ok()?;
    if !out.status.success() {
        return None;
    }
    let mut hit = HashSet::new();
    for file in out.stdout.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let file = String::from_utf8_lossy(file).to_lowercase();
        for t in targets {
            let want = t.to_lowercase();
            if file == want || file.starts_with(&format!("{want}/")) {
                hit.insert(t.clone());
            }
        }
    }
    Some(hit)
}

/// Does the project directory have uncommitted changes?
pub fn is_dirty(project: &Path) -> bool {
    let mut ask = git(project);
    ask.args(["status", "--porcelain", "--", "."]);
    output_within(&mut ask, TIME_LIMIT)
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false)
}
