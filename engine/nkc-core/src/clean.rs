//! Execute a cleanup plan.
//!
//! Every candidate is re-validated right before removal: its rule must still
//! exist and still produce exactly this path (marker present for artifacts,
//! path among the rule's folders for caches), and it must pass the [`Guard`].
//! An installer must still be the file the scan saw.
//! Candidates are never trusted just because the scan reported them; the UI
//! may hand back stale or edited data.

use crate::activity::{is_recent, last_activity};
use crate::guard::Guard;
use crate::installers;
use crate::model::{BlockReason, Candidate, CandidateKind};
use crate::paths::{background_command, now_unix, BaseDirs};
use crate::rules::RuleSet;
use crate::running::RunningApps;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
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
            let outcome = match self.validate(c, opts) {
                Err(why) => Outcome::Skipped(why),
                Ok(()) => self.remove(c, opts),
            };
            match &outcome {
                Outcome::WouldRemove => report.freed_bytes += c.size.reclaimable,
                o if o.freed_space() => report.freed_bytes += c.size.reclaimable,
                Outcome::Failed(_) => report.failed += 1,
                Outcome::Skipped(_) => report.skipped += 1,
                _ => {}
            }
            let item = CleanItem {
                path: c.path.clone(),
                rule_id: c.rule_id.clone(),
                bytes: c.size.reclaimable,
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
                let mut expected = project.clone();
                expected.extend(artifact.target.split('/'));
                if expected != c.path {
                    return Err("path does not match the rule's target".into());
                }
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
                    match crate::vcs::tracked_targets(
                        project,
                        std::slice::from_ref(&artifact.target),
                    ) {
                        None => return Err(BlockReason::GitUnavailable.describe().into()),
                        Some(t) if !t.is_empty() => {
                            return Err(BlockReason::TrackedByGit.describe().into())
                        }
                        Some(_) => {}
                    }
                }
                let edited = last_activity(self.rules, project);
                if is_recent(edited, now_unix(), opts.min_age_days) {
                    return Err(BlockReason::RecentlyActive.describe().into());
                }
                Some(project.clone())
            }
            CandidateKind::GlobalCache => {
                let rule = self
                    .rules
                    .cache(&c.rule_id)
                    .ok_or_else(|| format!("unknown rule {}", c.rule_id))?;
                if !rule.applies_here() || !rule.resolve(self.base).contains(&c.path) {
                    return Err("path is not one of the rule's folders".into());
                }
                if c.command.is_some() && c.command != rule.command {
                    return Err("command does not match the rule".into());
                }
                if !rule.quit_first.is_empty() {
                    if let Some(q) = RunningApps::now().first_of(&rule.quit_first) {
                        return Err(format!("{0} is running; quit {0} and try again", q.app));
                    }
                }
                None
            }
        };
        self.guard
            .check(&c.path, root.as_deref())
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn remove(&self, c: &Candidate, opts: &CleanOptions) -> Outcome {
        if let Some(cmd) = &c.command {
            if !opts.allow_commands {
                return Outcome::Skipped("runs a command; commands are disabled".into());
            }
            if opts.mode == CleanMode::DryRun {
                return Outcome::WouldRemove;
            }
            return run_command(cmd);
        }
        match opts.mode {
            CleanMode::DryRun => Outcome::WouldRemove,
            CleanMode::Trash => match move_to_trash(&c.path) {
                Ok(()) => Outcome::Trashed,
                Err(e) => Outcome::Failed(e),
            },
            CleanMode::Delete => match delete(c) {
                Ok(()) => Outcome::Deleted,
                Err(e) => Outcome::Failed(delete_error(&e)),
            },
        }
    }
}

fn delete(c: &Candidate) -> std::io::Result<()> {
    match c.kind {
        CandidateKind::Installer => std::fs::remove_file(&c.path),
        _ => std::fs::remove_dir_all(&c.path),
    }
}

fn run_command(cmd: &[String]) -> Outcome {
    let Some((prog, args)) = cmd.split_first() else {
        return Outcome::Failed("empty command".into());
    };
    match background_command(prog)
        .args(args)
        .stdin(Stdio::null())
        .output()
    {
        Ok(o) if o.status.success() => Outcome::CommandRan,
        Ok(o) => Outcome::Failed(format!(
            "{prog} exited with {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Outcome::Failed(format!("cannot run {prog}: {e}")),
    }
}

pub(crate) fn move_to_trash(p: &Path) -> Result<(), String> {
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

    #[test]
    fn explains_recycle_bin_failures() {
        let why = |code: u32| recycle_bin_reason(code as i32);
        assert_eq!(why(0x8027_0027), Some(IN_USE));
        assert!(why(0x8027_0037).unwrap().contains("too large"));
        assert!(why(0x8027_0038).unwrap().contains("too long"));
        assert_eq!(why(0x8007_0005), None);
    }
}
