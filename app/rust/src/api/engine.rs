//! Flutter-facing API. Thin wrapper over `nkc-core` with Dart-friendly types.
//!
//! The last scan report is kept here; `clean` takes only paths and looks the
//! candidates up in that report, so the UI never supplies rule data itself.
//! The core cleaner then re-validates every candidate against rules and guard.

use anyhow::Context;
use flutter_rust_bridge::frb;
use nkc_core::apps;
use nkc_core::clean::{
    default_audit_log, AuditLog, CleanEvent, CleanItem, CleanMode, CleanOptions, Cleaner, Outcome};
use nkc_core::duplicates::{Found, Suspects};
use nkc_core::explore::{Entry, EntryKind, ExploreOptions, Tree};
use nkc_core::guard::Guard;
use nkc_core::health::{assess, Machine, Sensors};
use nkc_core::paths::{days_ago, now_unix, wrong_user, BaseDirs};
use nkc_core::rules::RuleSet;
use nkc_core::running::RunningApps;
use nkc_core::scan::{scan, ScanConfig, ScanEvent, ScanReport};
use nkc_core::settings::{rules_dir, settings_file, Settings};
use nkc_core::schedule;
use nkc_core::startup;
use nkc_core::status::{Monitor, ProcessUse, Status, FIRST_WAIT};
use nkc_core::trash_can;
use nkc_core::{BlockReason, Candidate, CandidateKind, ProjectInfo, Risk, ToolUsage};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::frb_generated::StreamSink;

struct State {
    last: Option<ScanReport>,
    /// The "edited in the last … days" limit of the last scan.
    min_age_days: u64,
    /// Where settings are kept, if not in the usual place.
    settings_file: Option<PathBuf>,
    /// Protected folders chosen since the app started. Used as well as the
    /// saved ones, in case saving them failed.
    protected: Vec<PathBuf>,
    scan_cancel: Arc<AtomicBool>,
    clean_cancel: Arc<AtomicBool>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        last: None,
        min_age_days: 0,
        settings_file: None,
        protected: Vec::new(),
        scan_cancel: Arc::new(AtomicBool::new(false)),
        clean_cancel: Arc::new(AtomicBool::new(false)),
    })
});

fn base() -> anyhow::Result<BaseDirs> {
    BaseDirs::from_system().ok_or_else(|| anyhow::anyhow!("cannot determine the home folder"))
}

/// Built-in rules plus the user's own. An error in one of the user's files is
/// not ignored: that file may be there to keep something from being cleaned.
fn rules() -> anyhow::Result<RuleSet> {
    Ok(RuleSet::with_user_rules(&rules_dir(&base()?.home))?)
}

fn settings_path() -> anyhow::Result<PathBuf> {
    match STATE.lock().unwrap().settings_file.clone() {
        Some(f) => Ok(f),
        None => Ok(settings_file(&base()?.home)),
    }
}

/// The guard with every folder the user protected. Fails if the saved list
/// cannot be read, so nothing is cleaned without it.
fn guard(home: &Path) -> anyhow::Result<Guard> {
    if let Some(why) = wrong_user() {
        anyhow::bail!(why);
    }
    let mut protected = Settings::load(&settings_path()?)?.protected;
    protected.extend(STATE.lock().unwrap().protected.iter().cloned());
    Ok(Guard::new(home).with_protected(&protected))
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
    /// What browsers, other apps and the system leave behind.
    SystemJunk,
    /// An installer or an unfinished download.
    Installer,
}

pub struct ScanOptions {
    pub roots: Vec<String>,
    pub excludes: Vec<String>,
    /// Folders nothing is ever cleaned in.
    pub protected_folders: Vec<String>,
    pub min_age_days: u32,
    pub include_projects: bool,
    pub include_caches: bool,
    pub include_system: bool,
    pub include_installers: bool,
    pub check_git: bool,
    /// Stay in the menu bar or the notification area when the window closes.
    pub keep_running: bool,
    /// Only counts together with `keep_running`.
    pub scan_every: ScanEvery,
}

/// How often to scan without being asked. Such a scan never cleans.
#[derive(Clone, Copy, PartialEq)]
pub enum ScanEvery {
    Never,
    Day,
    Week,
}

/// The last scan that ran to its end.
pub struct LastScan {
    /// Unix time in seconds.
    pub at: i64,
    /// What it found that is safe to clean.
    pub bytes: i64,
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
    /// The project was changed lately: only cleaned if the user picks it.
    pub recent: bool,
    pub regen: Option<String>,
    /// Tool command run instead of trashing; size is then an upper bound.
    pub command: Option<String>,
    /// Why it cannot be cleaned, if blocked.
    pub blocked: Option<String>,
    /// Shown for its size only. `regen` says how to make it smaller.
    pub report_only: bool,
    /// The AI tool this cache belongs to, if any (a tool id).
    pub tool: Option<String>,
    /// When the file was last changed, for installers.
    pub modified: Option<i64>,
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
    /// Folders that could not be searched for installers.
    pub unreadable_downloads: Vec<String>,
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
            CandidateKind::SystemJunk => ItemKind::SystemJunk,
            CandidateKind::Installer => ItemKind::Installer,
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
        recent: c.recent,
        regen: c.regen.clone(),
        command: c.command.as_ref().map(|v| v.join(" ")),
        blocked: c.block.map(|b| b.describe().to_string()),
        report_only: c.block == Some(BlockReason::ReportOnly),
        tool: c.tool.clone(),
        modified: c.modified,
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
        roots: strings(&cfg.roots),
        excludes: strings(&cfg.excludes),
        protected_folders: vec![],
        min_age_days: cfg.min_age_days as u32,
        include_projects: cfg.include_projects,
        include_caches: cfg.include_caches,
        include_system: cfg.include_system,
        include_installers: cfg.include_installers,
        check_git: cfg.check_git,
        keep_running: false,
        scan_every: ScanEvery::Never,
    }
}

fn strings(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| s(p)).collect()
}

fn paths(strings: &[String]) -> Vec<PathBuf> {
    strings.iter().map(PathBuf::from).collect()
}

/// The saved settings, or the defaults where nothing was saved. `file` replaces
/// the usual settings file until the app closes; tests use it. If the file is
/// broken these are the defaults and [`config_problem`] says why.
#[frb(sync)]
pub fn load_settings(file: Option<String>) -> ScanOptions {
    {
        let mut st = STATE.lock().unwrap();
        st.settings_file = file.map(PathBuf::from);
        st.protected.clear();
    }
    let saved =
        settings_path().ok().and_then(|f| Settings::load(&f).ok()).unwrap_or_default();
    let mut o = default_scan_options();
    if let Some(v) = saved.roots {
        o.roots = strings(&v);
    }
    if let Some(v) = saved.excludes {
        o.excludes = strings(&v);
    }
    o.protected_folders = strings(&saved.protected);
    o.min_age_days = saved.min_age_days.map_or(o.min_age_days, |d| d.min(3650) as u32);
    o.include_projects = saved.include_projects.unwrap_or(o.include_projects);
    o.include_caches = saved.include_caches.unwrap_or(o.include_caches);
    o.include_system = saved.include_system.unwrap_or(o.include_system);
    o.include_installers = saved.include_installers.unwrap_or(o.include_installers);
    o.check_git = saved.check_git.unwrap_or(o.check_git);
    o.keep_running = saved.keep_running.unwrap_or(o.keep_running);
    o.scan_every = match saved.scan_every.unwrap_or_default() {
        schedule::ScanEvery::Never => ScanEvery::Never,
        schedule::ScanEvery::Day => ScanEvery::Day,
        schedule::ScanEvery::Week => ScanEvery::Week,
    };
    o
}

/// Save the settings. Never writes over a file that cannot be read, which
/// would lose the protected folders listed in it.
#[frb(sync)]
pub fn save_settings(options: ScanOptions) -> anyhow::Result<()> {
    STATE.lock().unwrap().protected = paths(&options.protected_folders);
    let file = settings_path()?;
    Settings::load(&file)?;
    let d = default_scan_options();
    fn changed<T: PartialEq>(v: T, default: T) -> Option<T> {
        (v != default).then_some(v)
    }
    Settings {
        roots: changed(paths(&options.roots), paths(&d.roots)),
        excludes: changed(paths(&options.excludes), paths(&d.excludes)),
        protected: paths(&options.protected_folders),
        min_age_days: changed(options.min_age_days as u64, d.min_age_days as u64),
        include_projects: changed(options.include_projects, d.include_projects),
        include_caches: changed(options.include_caches, d.include_caches),
        include_system: changed(options.include_system, d.include_system),
        include_installers: changed(options.include_installers, d.include_installers),
        check_git: changed(options.check_git, d.check_git),
        keep_running: changed(options.keep_running, d.keep_running),
        scan_every: changed(options.scan_every, d.scan_every).map(engine_every),
    }
    .save(&file)?;
    Ok(())
}

fn engine_every(every: ScanEvery) -> schedule::ScanEvery {
    match every {
        ScanEvery::Never => schedule::ScanEvery::Never,
        ScanEvery::Day => schedule::ScanEvery::Day,
        ScanEvery::Week => schedule::ScanEvery::Week,
    }
}

/// Next to the settings file if that was replaced, so tests leave the user's
/// own note alone.
fn last_scan_file() -> anyhow::Result<PathBuf> {
    match &STATE.lock().unwrap().settings_file {
        Some(f) => Ok(f.with_file_name("last-scan.json")),
        None => schedule::default_file().context("no folder for app data"),
    }
}

#[frb(sync)]
pub fn last_scan() -> Option<LastScan> {
    let l = schedule::LastScan::load(&last_scan_file().ok()?)?;
    Some(LastScan { at: l.at, bytes: l.bytes as i64 })
}

#[frb(sync)]
pub fn save_last_scan(scan: LastScan) -> anyhow::Result<()> {
    let scan = schedule::LastScan { at: scan.at, bytes: scan.bytes.max(0) as u64 };
    Ok(scan.save(&last_scan_file()?)?)
}

/// Whether it is time to scan without being asked.
#[frb(sync)]
pub fn scan_is_due(every: ScanEvery) -> bool {
    let last = last_scan_file().ok().and_then(|f| schedule::LastScan::load(&f));
    schedule::is_due(engine_every(every), last, now_unix())
}

/// Whether NKCleaner itself starts when the user signs in.
pub fn starts_at_sign_in() -> anyhow::Result<bool> {
    startup::starts_itself(&base()?.home).map_err(anyhow::Error::msg)
}

pub fn start_at_sign_in(enabled: bool) -> anyhow::Result<()> {
    if let Some(why) = wrong_user() {
        anyhow::bail!(why);
    }
    let exe = std::env::current_exe()?;
    startup::start_itself(&base()?.home, &exe, enabled).map_err(anyhow::Error::msg)
}

/// Correct the sign-in entry of NKCleaner, if there is one, after the app was
/// moved.
pub fn refresh_sign_in() -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    startup::refresh_itself(&base()?.home, &exe).map_err(anyhow::Error::msg)
}

/// What is wrong with the settings file or the user's own rules, if anything.
/// Scanning works regardless, but nothing is cleaned until it is fixed.
#[frb(sync)]
pub fn config_problem() -> Option<String> {
    let check = || -> anyhow::Result<()> {
        if let Some(why) = wrong_user() {
            anyhow::bail!(why);
        }
        Settings::load(&settings_path()?)?;
        rules()?;
        Ok(())
    };
    check().err().map(|e| e.to_string())
}

/// Running apps that must be closed before `paths` can be cleaned.
pub fn apps_to_quit(paths: Vec<String>) -> Vec<String> {
    let rules = rules().unwrap_or_else(|_| RuleSet::builtin());
    let needed: Vec<_> = {
        let st = STATE.lock().unwrap();
        let Some(last) = st.last.as_ref() else { return vec![] };
        last.candidates
            .iter()
            .filter(|c| paths.iter().any(|p| c.path == Path::new(p)))
            .filter_map(|c| rules.cache(&c.rule_id))
            .map(|r| r.quit_first.clone())
            .filter(|q| !q.is_empty())
            .collect()
    };
    if needed.is_empty() {
        return vec![];
    }
    // If the system does not say, the cleaner skips these items and says why.
    let Ok(running) = RunningApps::now() else { return vec![] };
    let mut apps: Vec<String> =
        needed.iter().filter_map(|q| running.first_of(q)).map(|q| q.app.clone()).collect();
    apps.sort();
    apps.dedup();
    apps
}

#[frb(sync)]
pub fn home_dir() -> String {
    dirs::home_dir().map(|p| s(&p)).unwrap_or_default()
}

/// Run a scan, streaming updates. Ends with `ScanUpdate::Done`.
pub fn start_scan(options: ScanOptions, sink: StreamSink<ScanUpdate>) -> anyhow::Result<()> {
    let base = base()?;
    let rules = rules().unwrap_or_else(|_| RuleSet::builtin());
    let cancel = {
        let mut st = STATE.lock().unwrap();
        st.scan_cancel = Arc::new(AtomicBool::new(false));
        st.scan_cancel.clone()
    };
    let mut cfg = ScanConfig::for_home(&base.home);
    cfg.roots = paths(&options.roots);
    cfg.excludes = paths(&options.excludes);
    cfg.protected = paths(&options.protected_folders);
    cfg.min_age_days = options.min_age_days as u64;
    cfg.include_projects = options.include_projects;
    cfg.include_caches = options.include_caches;
    cfg.include_system = options.include_system;
    cfg.include_installers = options.include_installers;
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
        unreadable_downloads: strings(&report.unreadable_downloads),
        duration_ms: report.duration_ms as i64,
        cancelled: report.cancelled,
        recoverable_safe: report.recoverable(Risk::Safe) as i64,
        recoverable_caution: report.recoverable(Risk::Caution) as i64,
    };
    {
        let mut st = STATE.lock().unwrap();
        st.last = Some(report);
        st.min_age_days = cfg.min_age_days;
    }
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
    let rules = rules()?;
    let guard = guard(&base.home)?;
    let (selected, min_age_days, cancel) = {
        let mut st = STATE.lock().unwrap();
        st.clean_cancel = Arc::new(AtomicBool::new(false));
        let last = st.last.as_ref().ok_or_else(|| anyhow::anyhow!("run a scan first"))?;
        let selected: Vec<Candidate> = paths
            .iter()
            .filter_map(|p| last.candidates.iter().find(|c| c.path == Path::new(p)).cloned())
            .collect();
        (selected, st.min_age_days, st.clean_cancel.clone())
    };
    let opts = CleanOptions {
        mode: match method {
            CleanMethod::Trash => CleanMode::Trash,
            CleanMethod::Delete => CleanMode::Delete,
            CleanMethod::DryRun => CleanMode::DryRun,
        },
        audit_log: default_audit_log(),
        allow_commands,
        min_age_days,
    };
    let cleaner = Cleaner { rules: &rules, base: &base, guard: &guard };
    let report = cleaner.execute(&selected, &opts, &cancel, &|ev| {
        let update = match ev {
            CleanEvent::Started { total } => CleanUpdate::Started { total: total as i64 },
            CleanEvent::Item { index, item } => {
                CleanUpdate::Item { index: index as i64, item: result_item(item) }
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

fn result_item(item: CleanItem) -> CleanResultItem {
    let (status, detail) = match item.outcome {
        Outcome::WouldRemove => (CleanStatus::WouldRemove, None),
        Outcome::Trashed => (CleanStatus::Trashed, None),
        Outcome::Deleted => (CleanStatus::Deleted, None),
        Outcome::CommandRan => (CleanStatus::CommandRan, None),
        Outcome::Skipped(w) => (CleanStatus::Skipped, Some(w)),
        Outcome::Failed(w) => (CleanStatus::Failed, Some(w)),
    };
    CleanResultItem { path: s(&item.path), bytes: item.bytes as i64, status, detail }
}

#[frb(sync)]
pub fn cancel_clean() {
    STATE.lock().unwrap().clean_cancel.store(true, Ordering::Relaxed);
}

/// What is in the Trash or Recycle Bin.
pub struct TrashState {
    pub items: i64,
    pub bytes: i64,
    /// Why it cannot be looked into, if so.
    pub problem: Option<String>,
}

pub fn trash_state() -> TrashState {
    match trash_can::info() {
        Ok(t) => TrashState { items: t.items as i64, bytes: t.bytes as i64, problem: None },
        Err(e) => TrashState { items: 0, bytes: 0, problem: Some(e) },
    }
}

pub struct EmptiedTrash {
    pub bytes: i64,
    /// Items that could not be removed, and why the first of them could not.
    pub left: i64,
    pub problem: Option<String>,
}

/// Remove everything in the Trash for good. The app asks the user first.
pub fn empty_trash() -> anyhow::Result<EmptiedTrash> {
    // The same checks as before a cleanup.
    guard(&base()?.home)?;
    let mut protected = Settings::load(&settings_path()?)?.protected;
    protected.extend(STATE.lock().unwrap().protected.iter().cloned());
    let done = trash_can::empty(&protected, &AtomicBool::new(false), default_audit_log())
        .map_err(anyhow::Error::msg)?;
    Ok(EmptiedTrash {
        bytes: done.bytes as i64,
        left: done.left as i64,
        problem: done.problem,
    })
}

pub fn volumes() -> Vec<Volume> {
    nkc_core::volumes().into_iter().map(volume).collect()
}

fn volume(v: nkc_core::VolumeInfo) -> Volume {
    Volume {
        name: v.name,
        mount_point: s(&v.mount_point),
        file_system: v.file_system,
        total_bytes: v.total_bytes as i64,
        available_bytes: v.available_bytes as i64,
        removable: v.removable,
    }
}

pub enum DiskKind {
    Folder,
    /// A folder that acts as one item, such as an app.
    Package,
    File,
}

/// A file or folder in the measured folder.
pub struct DiskItem {
    pub path: String,
    pub kind: DiskKind,
    pub bytes: i64,
    pub files: i64,
    /// When a file was last changed.
    pub modified: Option<i64>,
    /// False if it could not be opened, so its size is unknown.
    pub measured: bool,
    /// Something inside could not be measured.
    pub partial: bool,
    /// Why it can't be moved to the Trash, if so.
    pub locked: Option<String>,
}

pub struct DiskFolder {
    pub path: String,
    pub bytes: i64,
    pub files: i64,
    pub partial: bool,
    pub items: Vec<DiskItem>,
    /// Files and folders too small to list.
    pub small_count: i64,
    pub small_bytes: i64,
}

pub struct DiskProgress {
    pub files: i64,
    pub bytes: i64,
    /// The measured folder, once it is done.
    pub root: Option<String>,
}

/// The last measured folder. Its paths are the only ones [`trash_disk_items`]
/// accepts.
static TREE: Mutex<Option<Tree>> = Mutex::new(None);
static MEASURE_CANCEL: LazyLock<Mutex<Arc<AtomicBool>>> = LazyLock::new(Mutex::default);

/// Measure everything in a folder. Ends without a `root` if cancelled.
pub fn measure_disk(root: String, sink: StreamSink<DiskProgress>) -> anyhow::Result<()> {
    let home = base()?.home;
    let cancel = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *MEASURE_CANCEL.lock().unwrap(), cancel.clone())
        .store(true, Ordering::Relaxed);
    let tree = Tree::scan(Path::new(&root), &ExploreOptions::new(&home), &cancel, &|p| {
        let _ = sink.add(DiskProgress {
            files: p.files as i64,
            bytes: p.bytes as i64,
            root: None,
        });
    })
    .map_err(anyhow::Error::msg)?;
    if let Some(tree) = tree {
        let done = DiskProgress {
            files: tree.files() as i64,
            bytes: tree.bytes() as i64,
            root: Some(s(tree.root())),
        };
        cancel_duplicates();
        let mut current = TREE.lock().unwrap();
        *FOUND.lock().unwrap() = Found::default();
        *current = Some(tree);
        drop(current);
        let _ = sink.add(done);
    }
    Ok(())
}

#[frb(sync)]
pub fn cancel_measure() {
    MEASURE_CANCEL.lock().unwrap().store(true, Ordering::Relaxed);
}

/// One folder of the last measured tree.
pub fn disk_folder(path: String) -> anyhow::Result<Option<DiskFolder>> {
    let guard = guard(&base()?.home)?;
    let tree = TREE.lock().unwrap();
    let Some(tree) = tree.as_ref() else { return Ok(None) };
    Ok(tree.folder(Path::new(&path)).map(|f| DiskFolder {
        path: s(&f.path),
        bytes: f.bytes as i64,
        files: f.files as i64,
        partial: f.partial,
        items: f.entries.into_iter().map(|e| disk_item(e, tree, &guard)).collect(),
        small_count: f.small_count as i64,
        small_bytes: f.small_bytes as i64,
    }))
}

/// The largest files anywhere in the last measured tree, or only those not
/// changed for some days.
pub fn largest_files(limit: u32, older_than_days: Option<u32>) -> anyhow::Result<Vec<DiskItem>> {
    let guard = guard(&base()?.home)?;
    let tree = TREE.lock().unwrap();
    let Some(tree) = tree.as_ref() else { return Ok(vec![]) };
    Ok(tree
        .largest(limit as usize, older_than_days.map(days_ago))
        .into_iter()
        .map(|e| disk_item(e, tree, &guard))
        .collect())
}

/// Move items of the last measured tree to the Trash. Never deletes for good.
pub fn trash_disk_items(paths: Vec<String>) -> anyhow::Result<Vec<CleanResultItem>> {
    let guard = guard(&base()?.home)?;
    let mut tree = TREE.lock().unwrap();
    let tree = tree.as_mut().ok_or_else(|| anyhow::anyhow!("measure a folder first"))?;
    let mut log = AuditLog::open(default_audit_log().as_deref());
    Ok(paths
        .iter()
        .map(|p| result_item(tree.trash(Path::new(p), &guard, &mut log)))
        .collect())
}

/// Files with the same contents.
pub struct DuplicateGroup {
    /// Size of each file.
    pub size: i64,
    /// The most that can be freed while one copy stays.
    pub gain: i64,
    pub copies: Vec<DuplicateFile>,
}

pub struct DuplicateFile {
    pub path: String,
    pub modified: Option<i64>,
    /// Space that comes back without it.
    pub frees: i64,
    /// Why it can't be moved to the Trash, if so.
    pub locked: Option<String>,
}

pub struct DuplicateProgress {
    /// Bytes compared so far, out of `total`. That is 0 until it is known.
    pub done: i64,
    pub total: i64,
    /// The result is ready.
    pub finished: bool,
}

/// Duplicates in the last measured folder. Locked after [`TREE`] where both are.
static FOUND: LazyLock<Mutex<Found>> = LazyLock::new(Mutex::default);
static DUPLICATES_CANCEL: LazyLock<Mutex<Arc<AtomicBool>>> = LazyLock::new(Mutex::default);

/// Compare the files of the last measured folder. Reads them, but changes
/// nothing. Ends without `finished` if cancelled.
pub fn find_duplicates(sink: StreamSink<DuplicateProgress>) -> anyhow::Result<()> {
    let guard = guard(&base()?.home)?;
    let rules = rules()?;
    let cancel = Arc::new(AtomicBool::new(false));
    std::mem::replace(&mut *DUPLICATES_CANCEL.lock().unwrap(), cancel.clone())
        .store(true, Ordering::Relaxed);
    let suspects = match TREE.lock().unwrap().as_ref() {
        Some(tree) => Suspects::of(tree),
        None => anyhow::bail!("measure a folder first"),
    };
    let progress = |done, total, finished| {
        let _ = sink.add(DuplicateProgress { done: done as i64, total: total as i64, finished });
    };
    let found = suspects.compare(&rules, &guard, &cancel, &|p| progress(p.done, p.total, false));
    let Some(found) = found else { return Ok(()) };
    // Measuring again clears the result under this lock, and cancels first.
    let tree = TREE.lock().unwrap();
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    *FOUND.lock().unwrap() = found;
    drop(tree);
    progress(0, 0, true);
    Ok(())
}

#[frb(sync)]
pub fn cancel_duplicates() {
    DUPLICATES_CANCEL.lock().unwrap().store(true, Ordering::Relaxed);
}

/// What [`find_duplicates`] found and is still there, most to gain first.
pub fn duplicate_groups() -> anyhow::Result<Vec<DuplicateGroup>> {
    let guard = guard(&base()?.home)?;
    let tree = TREE.lock().unwrap();
    let Some(tree) = tree.as_ref() else { return Ok(vec![]) };
    let groups = FOUND.lock().unwrap().groups(tree, &guard);
    Ok(groups
        .into_iter()
        .map(|g| DuplicateGroup {
            size: g.len as i64,
            gain: g.gain as i64,
            copies: g
                .copies
                .into_iter()
                .map(|c| DuplicateFile {
                    path: s(&c.path),
                    modified: c.modified,
                    frees: c.frees as i64,
                    locked: c.locked,
                })
                .collect(),
        })
        .collect())
}

/// Move copies to the Trash. One copy of each file always stays.
pub fn trash_duplicates(paths: Vec<String>) -> anyhow::Result<Vec<CleanResultItem>> {
    let guard = guard(&base()?.home)?;
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let mut tree = TREE.lock().unwrap();
    let tree = tree.as_mut().ok_or_else(|| anyhow::anyhow!("measure a folder first"))?;
    let mut log = AuditLog::open(default_audit_log().as_deref());
    let found = FOUND.lock().unwrap();
    Ok(found.trash(&paths, tree, &guard, &mut log).into_iter().map(result_item).collect())
}

fn disk_item(e: Entry, tree: &Tree, guard: &Guard) -> DiskItem {
    DiskItem {
        locked: tree.check(&e.path, guard).err(),
        path: s(&e.path),
        kind: match e.kind {
            EntryKind::Folder => DiskKind::Folder,
            EntryKind::Package => DiskKind::Package,
            EntryKind::File => DiskKind::File,
        },
        bytes: e.bytes as i64,
        files: e.files as i64,
        modified: e.modified,
        measured: e.measured,
        partial: e.partial,
    }
}

pub struct AppItem {
    /// Tells it from every other app.
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    /// Such as "Snap", where apps can come from more than one place.
    pub source: Option<String>,
    /// Its folder or file, if it has one of its own.
    pub path: Option<String>,
    /// 0 if the system does not say.
    pub bytes: i64,
    /// Why it can't be removed, if so.
    pub locked: Option<String>,
}

pub struct AppLeftover {
    pub path: String,
    /// Unknown if macOS would ask the user before it could be measured.
    pub bytes: Option<i64>,
    /// Named by the app's own ID, so it is certainly this app's.
    pub certain: bool,
    /// Can hold settings or documents, not just a cache.
    pub data: bool,
    /// Why it is kept, if so.
    pub locked: Option<String>,
}

/// What removing one app would involve.
pub struct AppPlan {
    /// The app itself goes to the Trash. Otherwise it cannot be restored.
    pub to_trash: bool,
    /// How it is removed, if not that way.
    pub note: Option<String>,
    /// Other packages that go along, because they need this one.
    pub also_removed: Vec<String>,
    pub leftovers: Vec<AppLeftover>,
    /// Belongs to the app but needs an administrator, so it stays.
    pub left_in_place: Vec<String>,
    /// Another copy of the app, which uses the same data.
    pub other_copy: Option<String>,
    /// Clears Homebrew's record of the app afterwards.
    pub brew_command: Option<String>,
}

fn app_context() -> anyhow::Result<(apps::Places, Guard)> {
    let home = base()?.home;
    Ok((apps::Places::for_home(&home), guard(&home)?))
}

/// Installed apps, without those that belong to the system.
pub fn installed_apps() -> anyhow::Result<Vec<AppItem>> {
    let (places, guard) = app_context()?;
    Ok(apps::installed(&places, &guard)
        .into_iter()
        .map(|a| AppItem {
            id: a.id,
            name: a.name,
            version: a.version,
            source: a.source.label().map(str::to_string),
            path: a.path.as_deref().map(s),
            bytes: a.bytes as i64,
            locked: a.block,
        })
        .collect())
}

/// Look up what removing an app would involve. Changes nothing.
pub fn app_plan(id: String) -> anyhow::Result<AppPlan> {
    let (places, guard) = app_context()?;
    let p = apps::plan(&id, &places, &guard).map_err(anyhow::Error::msg)?;
    Ok(AppPlan {
        to_trash: p.to_trash,
        note: p.note,
        also_removed: p.also_removed,
        leftovers: p
            .leftovers
            .into_iter()
            .map(|l| AppLeftover {
                path: s(&l.path),
                bytes: l.size.map(|z| z.physical as i64),
                certain: l.by_id,
                data: l.data,
                locked: l.block,
            })
            .collect(),
        left_in_place: strings(&p.left_in_place),
        other_copy: p.other_copy.as_deref().map(s),
        brew_command: p.brew_command,
    })
}

static UNINSTALL_CANCEL: AtomicBool = AtomicBool::new(false);

/// Remove an app, then move the chosen leftovers to the Trash. The app comes
/// first in the result; if it could not be removed, nothing else was.
/// `also_removed` is what the user saw in the plan. Can take as long as the
/// user needs for the app's own uninstaller.
pub fn uninstall_app(
    id: String,
    leftovers: Vec<String>,
    also_removed: Vec<String>,
) -> anyhow::Result<Vec<CleanResultItem>> {
    let (places, guard) = app_context()?;
    UNINSTALL_CANCEL.store(false, Ordering::Relaxed);
    let done = apps::uninstall(
        &id,
        &paths(&leftovers),
        &also_removed,
        &places,
        &guard,
        &UNINSTALL_CANCEL,
        &mut AuditLog::open(default_audit_log().as_deref()),
    )
    .map_err(anyhow::Error::msg)?;
    Ok(done.into_iter().map(result_item).collect())
}

/// Stop waiting for the uninstaller of a Windows program. It stays open.
#[frb(sync)]
pub fn stop_waiting_for_uninstaller() {
    UNINSTALL_CANCEL.store(true, Ordering::Relaxed);
}

pub struct ProcessItem {
    pub pid: i64,
    pub name: String,
    /// Percent of one processor core, so it can be more than 100.
    pub cpu: f64,
    pub memory_bytes: i64,
}

/// One reading of the system. Rates are bytes per second.
pub struct SystemStatus {
    pub cpu: f64,
    pub cores: Vec<f64>,
    pub memory_used: i64,
    pub memory_total: i64,
    pub swap_used: i64,
    pub swap_total: i64,
    pub received: i64,
    pub sent: i64,
    pub disk_read: i64,
    pub disk_written: i64,
    pub volumes: Vec<Volume>,
    pub uptime_secs: i64,
    pub process_count: i64,
    pub top_cpu: Vec<ProcessItem>,
    pub top_memory: Vec<ProcessItem>,
    /// 100 less the points of each finding.
    pub health: i64,
    pub findings: Vec<HealthFinding>,
    pub batteries: Vec<BatteryStatus>,
    /// The hottest part of the processor, in °C, if known.
    pub processor_temp: Option<f64>,
    pub graphics: Vec<GraphicsStatus>,
}

/// Something to look at, most points first.
pub struct HealthFinding {
    pub text: String,
    pub points: i64,
}

pub struct BatteryStatus {
    pub percent: f64,
    pub charging: bool,
    /// How much it holds, in percent of what it held when new.
    pub health: Option<f64>,
    pub cycles: Option<i64>,
    /// Until it is empty, while it is in use.
    pub seconds_left: Option<i64>,
}

pub struct GraphicsStatus {
    pub name: String,
    pub usage: Option<f64>,
    pub memory_used: Option<i64>,
    pub memory_total: Option<i64>,
}

/// Counts up whenever watching starts or stops; a watch ends when it is no
/// longer the latest.
static WATCH: AtomicU64 = AtomicU64::new(0);

/// Read the system status every two seconds until [`stop_status`].
pub fn watch_status(sink: StreamSink<SystemStatus>) -> anyhow::Result<()> {
    let me = WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    let home = base()?.home;
    let mut monitor = Monitor::new().map_err(anyhow::Error::msg)?;
    let mut sensors = Sensors::default();
    let mut machine = Machine::default();
    let mut wait = FIRST_WAIT;
    for reading in 0u64.. {
        // Short naps, so that leaving the page ends this soon.
        let until = Instant::now() + wait;
        while Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
            if WATCH.load(Ordering::SeqCst) != me {
                return Ok(());
            }
        }
        wait = Duration::from_secs(2);
        // These change slowly and take longer to read. The second reading is
        // the first that can tell how busy the graphics are.
        if reading < 2 || reading % 5 == 0 {
            machine = sensors.read();
        }
        if sink.add(status_item(monitor.read(), machine.clone(), &home)).is_err() {
            break;
        }
    }
    Ok(())
}

#[frb(sync)]
pub fn stop_status() {
    WATCH.fetch_add(1, Ordering::SeqCst);
}

fn status_item(st: Status, machine: Machine, home: &Path) -> SystemStatus {
    let health = assess(&st, &machine, home);
    let list = |v: Vec<ProcessUse>| {
        v.into_iter()
            .map(|p| ProcessItem {
                pid: p.pid as i64,
                name: p.name,
                cpu: p.cpu as f64,
                memory_bytes: p.memory as i64,
            })
            .collect()
    };
    SystemStatus {
        cpu: st.cpu as f64,
        cores: st.cores.into_iter().map(f64::from).collect(),
        memory_used: st.memory_used as i64,
        memory_total: st.memory_total as i64,
        swap_used: st.swap_used as i64,
        swap_total: st.swap_total as i64,
        received: st.received as i64,
        sent: st.sent as i64,
        disk_read: st.disk_read as i64,
        disk_written: st.disk_written as i64,
        volumes: st.volumes.into_iter().map(volume).collect(),
        uptime_secs: st.uptime_secs as i64,
        process_count: st.process_count as i64,
        top_cpu: list(st.top_cpu),
        top_memory: list(st.top_memory),
        health: health.score as i64,
        findings: health
            .findings
            .into_iter()
            .map(|f| HealthFinding { text: f.text, points: f.points as i64 })
            .collect(),
        batteries: machine
            .batteries
            .into_iter()
            .map(|b| BatteryStatus {
                percent: b.percent as f64,
                charging: b.charging,
                health: b.health.map(f64::from),
                cycles: b.cycles.map(i64::from),
                seconds_left: b.seconds_left.map(|s| s as i64),
            })
            .collect(),
        processor_temp: machine.processor_temp.map(f64::from),
        graphics: machine
            .graphics
            .into_iter()
            .map(|g| GraphicsStatus {
                name: g.name,
                usage: g.usage.map(f64::from),
                memory_used: g.memory_used.map(|b| b as i64),
                memory_total: g.memory_total.map(|b| b as i64),
            })
            .collect(),
    }
}

pub enum StartsWhen {
    SignIn,
    Schedule,
    /// When something asks for it.
    Needed,
}

/// A program that starts by itself.
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub program: Option<String>,
    pub when: StartsWhen,
    pub enabled: bool,
    /// The program is not there any more.
    pub missing: bool,
    /// Why it can't be switched here, if so.
    pub locked: Option<String>,
}

/// What starts by itself: the user's own items first, then those of all users.
pub fn startup_items() -> anyhow::Result<Vec<StartupItem>> {
    let items = startup::items(&base()?.home).map_err(anyhow::Error::msg)?;
    Ok(items
        .into_iter()
        .map(|i| StartupItem {
            id: i.id,
            name: i.name,
            program: i.program.map(|p| s(&p)),
            when: match i.when {
                startup::When::SignIn => StartsWhen::SignIn,
                startup::When::Schedule => StartsWhen::Schedule,
                startup::When::Needed => StartsWhen::Needed,
            },
            enabled: i.on,
            missing: i.missing,
            locked: i.locked,
        })
        .collect())
}

/// Switch one of the user's own items on or off, from the next sign-in.
pub fn switch_startup_item(id: String, enabled: bool) -> anyhow::Result<()> {
    if let Some(why) = wrong_user() {
        anyhow::bail!(why);
    }
    startup::switch(&base()?.home, &id, enabled).map_err(anyhow::Error::msg)
}

/// Open the system's own page for startup items (macOS and Windows).
#[frb(sync)]
pub fn open_startup_settings() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
        .spawn();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg("ms-settings:startupapps").spawn();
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
    nkc_core::paths::has_full_disk_access()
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
