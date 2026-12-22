//! Flutter-facing API. Thin wrapper over `nkc-core` with Dart-friendly types.
//!
//! The last scan report is kept here; `clean` takes only paths and looks the
//! candidates up in that report, so the UI never supplies rule data itself.
//! The core cleaner then re-validates every candidate against rules and guard.

use flutter_rust_bridge::frb;
use nkc_core::clean::{default_audit_log, CleanEvent, CleanMode, CleanOptions, Cleaner, Outcome};
use nkc_core::guard::Guard;
use nkc_core::paths::BaseDirs;
use nkc_core::rules::RuleSet;
use nkc_core::scan::{scan, ScanConfig, ScanEvent, ScanReport};
use nkc_core::{Candidate, CandidateKind, ProjectInfo, Risk, ToolUsage};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use crate::frb_generated::StreamSink;

struct State {
    last: Option<ScanReport>,
    scan_cancel: Arc<AtomicBool>,
    clean_cancel: Arc<AtomicBool>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        last: None,
        scan_cancel: Arc::new(AtomicBool::new(false)),
        clean_cancel: Arc::new(AtomicBool::new(false)),
    })
});

fn base() -> anyhow::Result<BaseDirs> {
    BaseDirs::from_system().ok_or_else(|| anyhow::anyhow!("cannot determine the home folder"))
}

fn rules() -> RuleSet {
    let dir = dirs::home_dir().map(|h| h.join(".config/nkcleaner/rules"));
    dir.and_then(|d| RuleSet::with_user_rules(&d).ok()).unwrap_or_else(RuleSet::builtin)
}

// ---------- DTOs ----------

pub enum RiskLevel {
    Safe,
    Caution,
    Review,
}

impl From<Risk> for RiskLevel {
    fn from(r: Risk) -> Self {
        match r {
            Risk::Safe => RiskLevel::Safe,
            Risk::Caution => RiskLevel::Caution,
            Risk::Review => RiskLevel::Review,
        }
    }
}

pub enum ItemKind {
    ProjectArtifact,
    GlobalCache,
}

pub struct ScanOptions {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    pub min_age_days: u32,
    pub include_projects: bool,
    pub include_caches: bool,
    pub check_git: bool,
}

pub struct CandidateItem {
    pub path: String,
    pub kind: ItemKind,
    pub rule_id: String,
    pub ecosystem: String,
    pub label: String,
    pub risk: RiskLevel,
    pub physical_bytes: i64,
    pub reclaimable_bytes: i64,
    pub files: i64,
    pub project_root: Option<String>,
    pub project_modified: Option<i64>,
    pub project_dirty: bool,
    pub regen: Option<String>,
    /// Tool command run instead of trashing; size is then an upper bound.
    pub command: Option<String>,
    /// Why it cannot be cleaned, if blocked.
    pub blocked: Option<String>,
    /// The AI tool this cache belongs to, if any (a tool id).
    pub tool: Option<String>,
}

/// Disk space used by one AI tool.
pub struct ToolUsageItem {
    pub id: String,
    pub name: String,
    pub paths: Vec<String>,
    pub physical_bytes: i64,
    pub files: i64,
}

pub struct ProjectItem {
    pub root: String,
    pub name: String,
    pub ecosystems: Vec<String>,
    pub modified: Option<i64>,
    pub in_git: bool,
    pub dirty: bool,
}

pub struct ScanSummary {
    pub projects: i64,
    pub candidates: i64,
    pub dirs_scanned: i64,
    pub unreadable_dirs: i64,
    pub duration_ms: i64,
    pub cancelled: bool,
    pub recoverable_safe: i64,
    pub recoverable_caution: i64,
}

pub enum ScanUpdate {
    Progress { dirs_scanned: i64, current: String },
    Project(ProjectItem),
    Candidate(CandidateItem),
    Tool(ToolUsageItem),
    Done(ScanSummary),
}

pub enum CleanMethod {
    Trash,
    Delete,
    DryRun,
}

pub enum CleanStatus {
    WouldRemove,
    Trashed,
    Deleted,
    CommandRan,
    Skipped,
    Failed,
}

pub struct CleanResultItem {
    pub path: String,
    pub bytes: i64,
    pub status: CleanStatus,
    pub detail: Option<String>,
}

pub enum CleanUpdate {
    Started { total: i64 },
    Item { index: i64, item: CleanResultItem },
    Done { freed_bytes: i64, failed: i64, skipped: i64, cancelled: bool },
}

pub struct Volume {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: i64,
    pub available_bytes: i64,
    pub removable: bool,
}

pub struct HistoryEntry {
    pub timestamp: i64,
    pub path: String,
    pub rule_id: String,
    pub bytes: i64,
    pub mode: String,
    pub status: String,
    pub detail: Option<String>,
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn candidate_item(c: &Candidate) -> CandidateItem {
    CandidateItem {
        path: s(&c.path),
        kind: match c.kind {
            CandidateKind::ProjectArtifact => ItemKind::ProjectArtifact,
            CandidateKind::GlobalCache => ItemKind::GlobalCache,
        },
        rule_id: c.rule_id.clone(),
        ecosystem: c.ecosystem.clone(),
        label: c.label.clone(),
        risk: c.risk.into(),
        physical_bytes: c.size.physical as i64,
        reclaimable_bytes: c.size.reclaimable as i64,
        files: c.size.files as i64,
        project_root: c.project_root.as_deref().map(s),
        project_modified: c.project_modified,
        project_dirty: c.project_dirty,
        regen: c.regen.clone(),
        command: c.command.as_ref().map(|v| v.join(" ")),
        blocked: c.block.map(|b| b.describe().to_string()),
        tool: c.tool.clone(),
    }
}

fn tool_item(t: &ToolUsage) -> ToolUsageItem {
    ToolUsageItem {
        id: t.id.clone(),
        name: t.name.clone(),
        paths: t.paths.iter().map(|p| s(p)).collect(),
        physical_bytes: t.size.physical as i64,
        files: t.size.files as i64,
    }
}

fn project_item(p: &ProjectInfo) -> ProjectItem {
    ProjectItem {
        root: s(&p.root),
        name: p.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        ecosystems: p.ecosystems.clone(),
        modified: p.modified,
        in_git: p.in_git,
        dirty: p.dirty,
    }
}

// ---------- API ----------

#[frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

/// Defaults for scanning the home folder.
#[frb(sync)]
pub fn default_scan_options() -> ScanOptions {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    let cfg = ScanConfig::for_home(&home);
    ScanOptions {
        roots: cfg.roots.iter().map(|p| s(p)).collect(),
        excludes: cfg.excludes.iter().map(|p| s(p)).collect(),
        min_age_days: cfg.min_age_days as u32,
        include_projects: cfg.include_projects,
        include_caches: cfg.include_caches,
        check_git: cfg.check_git,
    }
}

#[frb(sync)]
pub fn home_dir() -> String {
    dirs::home_dir().map(|p| s(&p)).unwrap_or_default()
}

/// Run a scan, streaming updates. Ends with `ScanUpdate::Done`.
pub fn start_scan(options: ScanOptions, sink: StreamSink<ScanUpdate>) -> anyhow::Result<()> {
    let base = base()?;
    let rules = rules();
    let cancel = {
        let mut st = STATE.lock().unwrap();
        st.scan_cancel = Arc::new(AtomicBool::new(false));
        st.scan_cancel.clone()
    };
    let mut cfg = ScanConfig::for_home(&base.home);
    cfg.roots = options.roots.iter().map(PathBuf::from).collect();
    cfg.excludes = options.excludes.iter().map(PathBuf::from).collect();
    cfg.min_age_days = options.min_age_days as u64;
    cfg.include_projects = options.include_projects;
    cfg.include_caches = options.include_caches;
    cfg.check_git = options.check_git;

    let sink = Mutex::new(sink);
    let report = scan(&rules, &cfg, &base, &cancel, &|ev| {
        let update = match ev {
            ScanEvent::Progress { dirs_scanned, current } => {
                ScanUpdate::Progress { dirs_scanned: dirs_scanned as i64, current: s(&current) }
            }
            ScanEvent::ProjectFound(p) => ScanUpdate::Project(project_item(&p)),
            ScanEvent::Candidate(c) => ScanUpdate::Candidate(candidate_item(&c)),
            ScanEvent::ToolUsage(t) => ScanUpdate::Tool(tool_item(&t)),
        };
        let _ = sink.lock().unwrap().add(update);
    });
    let summary = ScanSummary {
        projects: report.projects.len() as i64,
        candidates: report.candidates.len() as i64,
        dirs_scanned: report.dirs_scanned as i64,
        unreadable_dirs: report.unreadable_dirs as i64,
        duration_ms: report.duration_ms as i64,
        cancelled: report.cancelled,
        recoverable_safe: report.recoverable(Risk::Safe) as i64,
        recoverable_caution: report.recoverable(Risk::Caution) as i64,
    };
    STATE.lock().unwrap().last = Some(report);
    let _ = sink.lock().unwrap().add(ScanUpdate::Done(summary));
    Ok(())
}

#[frb(sync)]
pub fn cancel_scan() {
    STATE.lock().unwrap().scan_cancel.store(true, Ordering::Relaxed);
}

/// Clean the given paths from the last scan. Paths not in it are ignored.
pub fn clean(
    paths: Vec<String>,
    method: CleanMethod,
    allow_commands: bool,
    sink: StreamSink<CleanUpdate>,
) -> anyhow::Result<()> {
    let base = base()?;
    let rules = rules();
    let guard = Guard::new(&base.home);
    let (selected, cancel) = {
        let mut st = STATE.lock().unwrap();
        st.clean_cancel = Arc::new(AtomicBool::new(false));
        let last = st.last.as_ref().ok_or_else(|| anyhow::anyhow!("run a scan first"))?;
        let selected: Vec<Candidate> = paths
            .iter()
            .filter_map(|p| last.candidates.iter().find(|c| c.path == Path::new(p)).cloned())
            .collect();
        (selected, st.clean_cancel.clone())
    };
    let opts = CleanOptions {
        mode: match method {
            CleanMethod::Trash => CleanMode::Trash,
            CleanMethod::Delete => CleanMode::Delete,
            CleanMethod::DryRun => CleanMode::DryRun,
        },
        audit_log: default_audit_log(),
        allow_commands,
    };
    let cleaner = Cleaner { rules: &rules, base: &base, guard: &guard };
    let report = cleaner.execute(&selected, &opts, &cancel, &|ev| {
        let update = match ev {
            CleanEvent::Started { total } => CleanUpdate::Started { total: total as i64 },
            CleanEvent::Item { index, item } => {
                let (status, detail) = match item.outcome {
                    Outcome::WouldRemove => (CleanStatus::WouldRemove, None),
                    Outcome::Trashed => (CleanStatus::Trashed, None),
                    Outcome::Deleted => (CleanStatus::Deleted, None),
                    Outcome::CommandRan => (CleanStatus::CommandRan, None),
                    Outcome::Skipped(w) => (CleanStatus::Skipped, Some(w)),
                    Outcome::Failed(w) => (CleanStatus::Failed, Some(w)),
                };
                CleanUpdate::Item {
                    index: index as i64,
                    item: CleanResultItem { path: s(&item.path), bytes: item.bytes as i64, status, detail },
                }
            }
        };
        let _ = sink.add(update);
    });

    // Drop removed items from the stored report so a second clean is a no-op.
    if opts.mode != CleanMode::DryRun {
        let removed: Vec<&PathBuf> =
            report.items.iter().filter(|i| i.outcome.freed_space()).map(|i| &i.path).collect();
        if let Some(last) = STATE.lock().unwrap().last.as_mut() {
            last.candidates.retain(|c| !removed.contains(&&c.path));
        }
    }
    let _ = sink.add(CleanUpdate::Done {
        freed_bytes: report.freed_bytes as i64,
        failed: report.failed as i64,
        skipped: report.skipped as i64,
        cancelled: report.cancelled,
    });
    Ok(())
}

#[frb(sync)]
pub fn cancel_clean() {
    STATE.lock().unwrap().clean_cancel.store(true, Ordering::Relaxed);
}

pub fn volumes() -> Vec<Volume> {
    nkc_core::volumes()
        .into_iter()
        .map(|v| Volume {
            name: v.name,
            mount_point: s(&v.mount_point),
            file_system: v.file_system,
            total_bytes: v.total_bytes as i64,
            available_bytes: v.available_bytes as i64,
            removable: v.removable,
        })
        .collect()
}

/// Most recent cleanup actions, newest first.
pub fn history(limit: u32) -> Vec<HistoryEntry> {
    let Some(path) = default_audit_log() else { return vec![] };
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .take(limit as usize)
        .map(|v| HistoryEntry {
            timestamp: v["ts"].as_i64().unwrap_or(0),
            path: v["path"].as_str().unwrap_or("").to_string(),
            rule_id: v["rule_id"].as_str().unwrap_or("").to_string(),
            bytes: v["bytes"].as_i64().unwrap_or(0),
            mode: v["mode"].as_str().unwrap_or("").to_string(),
            status: v["outcome"]["status"].as_str().unwrap_or("").to_string(),
            detail: v["outcome"]["detail"].as_str().map(str::to_string),
        })
        .collect()
}

/// macOS: whether the app has Full Disk Access (TCC database is readable).
/// Always true on other platforms.
#[frb(sync)]
pub fn has_full_disk_access() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let Some(home) = dirs::home_dir() else { return false };
    std::fs::File::open(home.join("Library/Application Support/com.apple.TCC/TCC.db")).is_ok()
}

/// Open the OS settings page where Full Disk Access is granted (macOS).
pub fn open_full_disk_access_settings() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .status();
}

/// Show a path in Finder / Explorer / the file manager.
pub fn reveal_path(path: String) {
    let p = PathBuf::from(&path);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(&p).status();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // Explorer parses its own command line and wants quotes around the
        // path only, not around the whole argument as `arg` would add.
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .status();
    }
    #[cfg(target_os = "linux")]
    if !show_in_file_manager(&p) {
        // No file manager answered: open the folder that holds the item.
        // xdg-open can keep running as long as the window is open, so do not
        // hold up the caller until it ends.
        if let Ok(mut child) =
            std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(&p)).spawn()
        {
            std::thread::spawn(move || child.wait());
        }
    }
}

/// Ask the desktop's file manager (Files, Dolphin, Nemo and others) to open the
/// folder with `p` highlighted.
#[cfg(target_os = "linux")]
fn show_in_file_manager(p: &Path) -> bool {
    std::process::Command::new("dbus-send")
        .args(["--session", "--print-reply", "--reply-timeout=5000"])
        .args(["--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1"])
        .arg("org.freedesktop.FileManager1.ShowItems")
        .arg(format!("array:string:{}", file_uri(p)))
        .arg("string:")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `file://` URI of a path. Escapes everything but plain characters, including
/// the comma, which dbus-send would take as the end of an array element.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn file_uri(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for b in p.as_os_str().as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(*b as char)
            }
            _ => uri.push_str(&format!("%{b:02X}")),
        }
    }
    uri
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn file_uri_escapes_special_characters() {
        assert_eq!(file_uri(Path::new("/home/a/my app,1/é")), "file:///home/a/my%20app%2C1/%C3%A9");
    }
}
