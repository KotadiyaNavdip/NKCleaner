//! Execute a cleanup plan.
//!
//! Every candidate is re-validated right before removal: its rule must still
//! exist and still produce exactly this path (marker present for artifacts,
//! path among the rule's folders for caches), and it must pass the [`Guard`].
//! An installer must still be the file the scan saw.
//! Candidates are never trusted just because the scan reported them; the UI
//! may hand back stale or edited data.

use crate::activity::{is_recent, last_activity};
use crate::commands;
use crate::contents::reason_to_keep;
use crate::guard::Guard;
use crate::installers;
use crate::model::{BlockReason, Candidate, CandidateKind};
use crate::paths::{is_real_dir, now_unix, BaseDirs};
use crate::rules::{CacheRule, RuleSet};
use crate::running::{RunningApps, UsedPaths};
use crate::size::measure;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanMode {
    /// Validate everything, remove nothing.
    DryRun,
    /// Move to the OS Trash / Recycle Bin.
    Trash,
    /// Remove permanently.
    Delete,
}

#[derive(Debug, Clone)]
pub struct CleanOptions {
    pub mode: CleanMode,
    /// Append-only JSONL log of every action. `None` disables logging.
    pub audit_log: Option<PathBuf>,
    /// Allow rules with a `command` to run it. When false they are skipped.
    pub allow_commands: bool,
    /// Keep build output of projects edited within this many days. Checked
    /// again here because the scan can be hours old.
    pub min_age_days: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status", content = "detail")]
pub enum Outcome {
    /// Dry run: would be removed.
    WouldRemove,
    Trashed,
    Deleted,
    CommandRan,
    Skipped(String),
    Failed(String),
}

impl Outcome {
    pub fn freed_space(&self) -> bool {
        matches!(
            self,
            Outcome::Trashed | Outcome::Deleted | Outcome::CommandRan
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanItem {
    pub path: PathBuf,
    pub rule_id: String,
    pub bytes: u64,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CleanEvent {
    Started { total: usize },
    Item { index: usize, item: CleanItem },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CleanReport {
    pub items: Vec<CleanItem>,
    /// Reclaimable bytes of items that were removed (or would be, in a dry run).
    pub freed_bytes: u64,
    pub failed: usize,
    pub skipped: usize,
    pub cancelled: bool,
}

pub struct Cleaner<'a> {
    pub rules: &'a RuleSet,
    pub base: &'a BaseDirs,
    pub guard: &'a Guard,
}

impl Cleaner<'_> {
    pub fn execute(
        &self,
        candidates: &[Candidate],
        opts: &CleanOptions,
        cancel: &AtomicBool,
        emit: &dyn Fn(CleanEvent),
    ) -> CleanReport {
        emit(CleanEvent::Started {
            total: candidates.len(),
        });
        let mut report = CleanReport::default();
        let log = match opts.mode {
            CleanMode::DryRun => None,
            _ => opts.audit_log.as_deref(),
        };
        let mut log = AuditLog::open(log);
        for (index, c) in candidates.iter().enumerate() {
            if cancel.load(Relaxed) {
                report.cancelled = true;
                break;
            }
            let mut bytes = c.size.reclaimable;
            let outcome = match self.validate(c, opts) {
                Err(why) => Outcome::Skipped(why),
                Ok(()) => match &c.command {
                    Some(cmd) => {
                        let (outcome, freed) = run_command(cmd, &c.path, opts);
                        bytes = freed.unwrap_or(bytes);
                        outcome
                    }
                    None => match self.rules.cache(&c.rule_id) {
                        Some(rule) if rule.older_than_days.is_some() => {
                            let (outcome, freed) = self.remove_old(rule, c, opts, cancel);
                            bytes = freed;
                            outcome
                        }
                        _ => self.remove(&c.path, opts),
                    },
                },
            };
            match &outcome {
                Outcome::WouldRemove => report.freed_bytes += bytes,
                o if o.freed_space() => report.freed_bytes += bytes,
                Outcome::Failed(_) => report.failed += 1,
                Outcome::Skipped(_) => report.skipped += 1,
                _ => {}
            }
            let item = CleanItem {
                path: c.path.clone(),
                rule_id: c.rule_id.clone(),
                bytes,
                outcome,
            };
            log.record(opts.mode, &item);
            emit(CleanEvent::Item {
                index,
                item: item.clone(),
            });
            report.items.push(item);
        }
        report
    }

    /// Confirm the candidate still matches a rule exactly and passes the guard.
    pub fn validate(&self, c: &Candidate, opts: &CleanOptions) -> Result<(), String> {
        if let Some(b) = c.block {
            return Err(format!("blocked: {}", b.describe()));
        }
        let root: Option<PathBuf> = match c.kind {
            CandidateKind::Installer => {
                installers::check_unchanged(self.base, &c.path, c.size.apparent, c.modified)?;
                self.guard.check_file(&c.path).map_err(|e| e.to_string())?;
                if installers::can_be_mounted(&c.path) {
                    let mounted = installers::mounted_images()
                        .ok_or("cannot tell if this disk image is open")?;
                    if installers::is_mounted(&c.path, &mounted) {
                        return Err(BlockReason::Mounted.describe().into());
                    }
                }
                return Ok(());
            }
            CandidateKind::ProjectArtifact => {
                let (rule, artifact) = self
                    .rules
                    .artifact(&c.rule_id)
                    .ok_or_else(|| format!("unknown rule {}", c.rule_id))?;
                let project = c
                    .project_root
                    .as_ref()
                    .ok_or("artifact has no project root")?;
                if artifact.report_only {
                    return Err(BlockReason::ReportOnly.describe().into());
                }
                let Some((_, rel)) = artifact.find(project).into_iter().find(|f| f.0 == c.path)
                else {
                    return Err("path does not match the rule's target".into());
                };
                let names: Vec<String> = std::fs::read_dir(project)
                    .map_err(|e| format!("cannot read project: {e}"))?
                    .flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                if !rule.matches(project, &names) {
                    return Err(format!("project marker for {} is gone", rule.name));
                }
                // Re-check git here rather than trusting the scan's block flag.
                if crate::vcs::repo_root(project).is_some() {
                    match crate::vcs::tracked_targets(project, std::slice::from_ref(&rel)) {
                        None => return Err(BlockReason::GitUnavailable.describe().into()),
                        Some(t) if !t.is_empty() => {
                            return Err(BlockReason::TrackedByGit.describe().into())
                        }
                        Some(_) => {}
                    }
                }
                let edited = last_activity(self.rules, project);
                // Unless the user saw that when picking it.
                if !c.recent && is_recent(edited, now_unix(), opts.min_age_days) {
                    return Err(BlockReason::RecentlyActive.describe().into());
                }
                if let Some(why) = reason_to_keep(&c.path) {
                    return Err(why.describe().into());
                }
                check_unused(&c.path)?;
                Some(project.clone())
            }
            CandidateKind::GlobalCache | CandidateKind::SystemJunk => {
                let rule = self
                    .rules
                    .cache(&c.rule_id)
                    .ok_or_else(|| format!("unknown rule {}", c.rule_id))?;
                if rule.report_only {
                    return Err(BlockReason::ReportOnly.describe().into());
                }
                if c.command != rule.command {
                    return Err("command does not match the rule".into());
                }
                // Such a rule has a command, so nothing at a path is removed.
                let no_folder = rule.paths.is_empty() && c.command.is_some();
                let known = match no_folder {
                    true => c.path == Path::new(&rule.name),
                    false => rule.resolve(self.base).contains(&c.path),
                };
                if !rule.applies_here() || !known {
                    return Err("path is not one of the rule's folders".into());
                }
                if !rule.quit_first.is_empty() {
                    if let Some(q) = RunningApps::now()?.first_of(&rule.quit_first) {
                        return Err(format!("{0} is running; quit {0} and try again", q.app));
                    }
                }
                if no_folder {
                    return Ok(());
                }
                if rule.older_than_days.is_some() {
                    // The folder stays; what is in it is checked one by one.
                    return match is_real_dir(&c.path) {
                        true => Ok(()),
                        false => Err("path is not a directory".into()),
                    };
                }
                if rule.keep_newest.is_some() {
                    check_unused(&c.path)?;
                }
                if c.command
                    .as_ref()
                    .is_some_and(|cmd| !commands::cleans(cmd, &c.path))
                {
                    return Err(BlockReason::OtherFolder.describe().into());
                }
                if rule.files && !is_real_dir(&c.path) {
                    self.guard.check_file(&c.path).map_err(|e| e.to_string())?;
                    return Ok(());
                }
                None
            }
        };
        self.guard
            .check(&c.path, root.as_deref())
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Remove what is old in the folder, and leave the folder. Also returns the
    /// bytes this freed.
    fn remove_old(
        &self,
        rule: &CacheRule,
        c: &Candidate,
        opts: &CleanOptions,
        cancel: &AtomicBool,
    ) -> (Outcome, u64) {
        let used = match UsedPaths::now() {
            Ok(used) => used,
            Err(e) => return (Outcome::Skipped(e), 0),
        };
        let mut freed = 0;
        let mut removed = 0;
        let mut problem = None;
        for old in rule.old_entries(self.base, &c.path, Some(&used), cancel) {
            if cancel.load(Relaxed) {
                break;
            }
            let checked = match is_real_dir(&old.path) {
                true => self.guard.check(&old.path, Some(&c.path)),
                false => self.guard.check_file(&old.path),
            };
            let outcome = match checked {
                Ok(_) => match nothing_open_in(&old.path, opts) {
                    true => self.remove(&old.path, opts),
                    false => Outcome::Failed(IN_USE.into()),
                },
                Err(e) => Outcome::Failed(e.to_string()),
            };
            match outcome {
                Outcome::Failed(why) => {
                    problem.get_or_insert(why);
                }
                _ => {
                    removed += 1;
                    freed += old.size.reclaimable;
                }
            }
        }
        let outcome = match (removed, problem) {
            (0, Some(why)) => Outcome::Failed(why),
            (0, None) => Outcome::Skipped("nothing old is left in it".into()),
            // What could not be removed is found again by the next scan.
            _ => match opts.mode {
                CleanMode::DryRun => Outcome::WouldRemove,
                CleanMode::Trash => Outcome::Trashed,
                CleanMode::Delete => Outcome::Deleted,
            },
        };
        (outcome, freed)
    }

    fn remove(&self, path: &Path, opts: &CleanOptions) -> Outcome {
        match opts.mode {
            CleanMode::DryRun => Outcome::WouldRemove,
            CleanMode::Trash => match move_to_trash(path) {
                Ok(()) => Outcome::Trashed,
                Err(e) => Outcome::Failed(e),
            },
            CleanMode::Delete => match delete(path) {
                Ok(()) => Outcome::Deleted,
                Err(e) => Outcome::Failed(delete_error(&e)),
            },
        }
    }
}

fn check_unused(p: &Path) -> Result<(), String> {
    match UsedPaths::now()?.within(p) {
        true => Err(BlockReason::InUse.describe().into()),
        false => Ok(()),
    }
}

/// Windows removes a folder file by file until it meets one that is open, and
/// so leaves half of it. It does not rename a folder with an open file in it,
/// which tells beforehand.
fn nothing_open_in(p: &Path, opts: &CleanOptions) -> bool {
    if !cfg!(windows) || opts.mode != CleanMode::Delete || !is_real_dir(p) {
        return true;
    }
    let mut name = p.file_name().unwrap_or_default().to_os_string();
    name.push(".nkcleaner");
    let other = p.with_file_name(name);
    !other.exists() && std::fs::rename(p, &other).is_ok() && std::fs::rename(&other, p).is_ok()
}

fn delete(p: &Path) -> std::io::Result<()> {
    match is_real_dir(p) {
        true => std::fs::remove_dir_all(p),
        false => std::fs::remove_file(p),
    }
}

/// Also returns the bytes it freed, which only measuring again can tell.
fn run_command(cmd: &[String], path: &Path, opts: &CleanOptions) -> (Outcome, Option<u64>) {
    if !opts.allow_commands {
        let why = "runs a command; commands are disabled";
        return (Outcome::Skipped(why.into()), None);
    }
    if opts.mode == CleanMode::DryRun {
        return (Outcome::WouldRemove, None);
    }
    let size = || match path.is_absolute() {
        // All of the folder both times: what a tool says can fail once.
        true => Some(measure(path, &AtomicBool::new(false)).physical),
        false => commands::size(cmd, None, &AtomicBool::new(false)).map(|s| s.physical),
    };
    let before = size();
    match commands::run(cmd) {
        Ok(()) => {
            let freed = before.zip(size()).map(|(b, a)| b.saturating_sub(a));
            (Outcome::CommandRan, freed)
        }
        Err(e) => (Outcome::Failed(e), None),
    }
}

/// Whether there is a Trash that takes `p`. Only Linux can tell beforehand.
pub fn can_trash(p: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if !linux_trash::moves_in_place(p)? {
        return Err("this disk has no Trash you can use; use permanent delete".into());
    }
    let _ = p;
    Ok(())
}

pub(crate) fn move_to_trash(p: &Path) -> Result<(), String> {
    can_trash(p)?;
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        // NSFileManager: no Finder automation permission prompt.
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(p).map_err(trash_error)?;
    }
    #[cfg(not(target_os = "macos"))]
    trash::delete(p).map_err(trash_error)?;
    if std::fs::symlink_metadata(p).is_ok() {
        return Err("still present after moving to Trash".into());
    }
    Ok(())
}

/// Whether the Trash can take something without copying it to another disk.
///
/// The `trash` crate otherwise copies and then deletes: gigabytes of build
/// output fill up the home disk, hard links come apart, and a copy that fails
/// halfway stays behind.
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux_trash {
    use std::path::{Path, PathBuf};

    pub struct Disk<'a> {
        pub mounts: &'a [PathBuf],
        pub device: &'a dyn Fn(&Path) -> Option<u64>,
        pub writable: &'a dyn Fn(&Path) -> bool,
        pub uid: u32,
    }

    impl Disk<'_> {
        /// The innermost mount point `p` is in.
        fn top(&self, p: &Path) -> &Path {
            self.mounts
                .iter()
                .filter(|m| p.starts_with(m))
                .max_by_key(|m| m.components().count())
                .map_or(Path::new("/"), PathBuf::as_path)
        }

        /// `trash` is the Trash in the home folder, which may not exist yet.
        pub fn moves_in_place(&self, p: &Path, trash: &Path) -> bool {
            let Some(from) = (self.device)(p) else {
                return false;
            };
            let top = self.top(p);
            if top == self.top(trash) {
                // A btrfs subvolume is another device without being a mount.
                let there = trash.ancestors().find_map(|d| (self.device)(d));
                return there == Some(from);
            }
            // The Trash of that disk: `.Trash/<user>`, or `.Trash-<user>`,
            // which can be made if it is not there.
            let shared = top.join(".Trash").join(self.uid.to_string());
            let own = top.join(format!(".Trash-{}", self.uid));
            let usable = |d: &Path| (self.device)(d) == Some(from) && (self.writable)(d);
            if (self.device)(&shared).is_some() {
                return usable(&shared);
            }
            match (self.device)(&own) {
                Some(_) => usable(&own),
                None => usable(top),
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub fn moves_in_place(p: &Path) -> Result<bool, String> {
        use std::os::unix::ffi::OsStrExt;
        let mounts = crate::guard::mount_points().map_err(|e| format!("cannot find disks: {e}"))?;
        let data = dirs::data_dir().ok_or("cannot find the Trash")?;
        let real = |p: &Path| crate::paths::canonical_or_same(p);
        // The item itself may be a link, but not the folder it is in.
        let item = match (p.parent(), p.file_name()) {
            (Some(dir), Some(name)) => real(dir).join(name),
            _ => return Ok(false),
        };
        let disk = Disk {
            mounts: &mounts,
            device: &crate::size::device,
            writable: &|d| {
                std::ffi::CString::new(d.as_os_str().as_bytes()).is_ok_and(|c| {
                    // SAFETY: `c` is NUL-terminated and outlives the call.
                    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
                })
            },
            // SAFETY: `getuid` has no preconditions.
            uid: unsafe { libc::getuid() },
        };
        Ok(disk.moves_in_place(&item, &real(&data).join("Trash")))
    }
}

const IN_USE: &str = "in use by another program; close it and try again";
const ACCESS_DENIED: &str = "access denied; it may be in use by another program";

fn delete_error(e: &std::io::Error) -> String {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION. Windows does not remove
    // a file another program has open, so this is common there.
    // ERROR_ACCESS_DENIED also means a program in the folder is running.
    let why = match e.raw_os_error() {
        Some(32 | 33) if cfg!(windows) => IN_USE,
        Some(5) if cfg!(windows) => ACCESS_DENIED,
        _ => return e.to_string(),
    };
    format!("{why} (some of the folder may already be removed)")
}

fn trash_error(e: trash::Error) -> String {
    match e {
        trash::Error::Os { code, description } if cfg!(windows) => {
            recycle_bin_reason(code).map_or(description, str::to_string)
        }
        #[cfg(target_os = "linux")]
        trash::Error::FileSystem { path, source } => {
            format!("cannot move {} to the Trash: {source}", path.display())
        }
        trash::Error::Os { description, .. } | trash::Error::Unknown { description } => description,
        other => other.to_string(),
    }
}

/// A plain explanation for the Recycle Bin failures a user can act on. `code`
/// is an HRESULT from the shell (`COPYENGINE_E_*` in `sherrors.h`).
fn recycle_bin_reason(code: i32) -> Option<&'static str> {
    Some(match code as u32 {
        0x8027_0027 => IN_USE,        // SHARING_VIOLATION_SRC
        0x8027_0021 => ACCESS_DENIED, // ACCESS_DENIED_SRC
        // RECYCLE_FORCE_NUKE, RECYCLE_BIN_NOT_FOUND
        0x8027_0036 | 0x8027_003A => "this drive has no Recycle Bin; use permanent delete",
        // RECYCLE_SIZE_TOO_BIG
        0x8027_0037 => "too large for the Recycle Bin; use permanent delete",
        // PATH_TOO_DEEP_SRC, RECYCLE_PATH_TOO_LONG
        0x8027_001D | 0x8027_0038 => {
            "its paths are too long for the Recycle Bin; use permanent delete"
        }
        _ => return None,
    })
}

/// The append-only list of everything removed. One JSON object per line.
pub struct AuditLog(Option<std::fs::File>);

impl AuditLog {
    /// `None` records nothing.
    pub fn open(file: Option<&Path>) -> Self {
        Self(file.and_then(open_log))
    }

    pub fn record(&mut self, mode: CleanMode, item: &CleanItem) {
        let Some(f) = self.0.as_mut() else { return };
        let line = serde_json::json!({
            "ts": now_unix(),
            "mode": mode,
            "path": item.path,
            "rule_id": item.rule_id,
            "bytes": item.bytes,
            "outcome": item.outcome,
        });
        let _ = writeln!(f, "{line}");
    }
}

fn open_log(p: &Path) -> Option<std::fs::File> {
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).ok()?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .ok()
}

/// Default audit log location (`<data dir>/NKCleaner/audit.jsonl`).
pub fn default_audit_log() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("NKCleaner").join("audit.jsonl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_linux_trash_is_used_only_where_nothing_is_copied() {
        // Home on one disk with a btrfs subvolume in it, and three others.
        let mounts = ["/", "/home", "/data", "/locked", "/shared"].map(PathBuf::from);
        let device = |p: &Path| match p.to_str().unwrap() {
            // Not made yet.
            "/home/a/.local/share/Trash" => None,
            "/data/.Trash-1000" | "/data/.Trash/1000" => None,
            "/locked/.Trash-1000" | "/locked/.Trash/1000" => None,
            "/shared/.Trash-1000" => None,
            s if s.starts_with("/home/a/sub") => Some(3),
            s if s.starts_with("/home") => Some(2),
            s if s.starts_with("/data") => Some(4),
            s if s.starts_with("/locked") => Some(5),
            s if s.starts_with("/shared") => Some(6),
            _ => Some(1),
        };
        let disk = linux_trash::Disk {
            mounts: &mounts,
            device: &device,
            writable: &|p| p == Path::new("/data") || p == Path::new("/shared/.Trash/1000"),
            uid: 1000,
        };
        let ok =
            |p: &str| disk.moves_in_place(Path::new(p), Path::new("/home/a/.local/share/Trash"));
        assert!(ok("/home/a/app/build"));
        assert!(!ok("/home/a/sub/app/build"), "another subvolume");
        assert!(ok("/data/app/build"), "gets a Trash of its own");
        assert!(!ok("/locked/app/build"), "its root is not writable");
        assert!(ok("/shared/app/build"));
        assert!(!ok("/srv/app/build"), "the root of the system disk");
    }

    #[test]
    fn explains_recycle_bin_failures() {
        let why = |code: u32| recycle_bin_reason(code as i32);
        assert_eq!(why(0x8027_0027), Some(IN_USE));
        assert!(why(0x8027_0037).unwrap().contains("too large"));
        assert!(why(0x8027_0038).unwrap().contains("too long"));
        assert_eq!(why(0x8007_0005), None);
    }
}
