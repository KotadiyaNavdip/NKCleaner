//! Discover projects and caches, then size every candidate.
//!
//! Phase 1 walks the configured roots in parallel. A directory becomes a
//! project only if it contains one of a rule's marker files; only that rule's
//! targets directly under it become candidates, and the walk never descends
//! into a claimed target. Phase 2 applies the git and activity checks and
//! sizes each candidate. Phase 3 resolves global cache rules and measures
//! how much disk each AI tool uses. Phase 4 lists installer files.

use crate::activity::{is_recent, last_activity};
use crate::commands;
use crate::contents::reason_to_keep;
use crate::guard::{cloud_folders, system_locations, ProtectedFolders};
use crate::installers;
use crate::model::*;
use crate::paths::{canonical, canonical_or_same, is_real_dir, now_unix, BaseDirs};
use crate::programs;
use crate::rules::{CacheRule, Group, ProjectRule, RuleSet};
use crate::running::UsedPaths;
use crate::size::{device, measure, measure_file_or_dir};
use crate::vcs;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanConfig {
    /// Where to look for projects.
    pub roots: Vec<PathBuf>,
    /// Folders (and everything below them) the project walk skips.
    pub excludes: Vec<PathBuf>,
    /// Folders the user protected: not searched for projects, and caches in or
    /// around them are blocked.
    #[serde(default)]
    pub protected: Vec<PathBuf>,
    pub include_projects: bool,
    pub include_caches: bool,
    /// Caches and leftovers of browsers, other apps and the system.
    #[serde(default = "yes")]
    pub include_system: bool,
    pub include_installers: bool,
    /// Artifacts of projects modified within this many days are marked recent.
    pub min_age_days: u64,
    /// Block targets that contain git-tracked files.
    pub check_git: bool,
    pub max_depth: usize,
    /// Skip dot-folders directly inside the home folder (tool caches and
    /// config such as ~/.pub-cache, which contain package sources).
    pub skip_hidden_in_home: bool,
    /// Do not cross into other mounted file systems.
    pub one_file_system: bool,
}

fn yes() -> bool {
    true
}

impl ScanConfig {
    /// Defaults for scanning a home folder.
    pub fn for_home(home: &Path) -> Self {
        let excludes = if cfg!(windows) {
            // Scoop keeps installed programs in the home folder.
            vec![home.join("AppData"), home.join("scoop")]
        } else if cfg!(target_os = "linux") {
            // Data of installed Snap apps.
            vec![home.join("snap")]
        } else {
            vec![
                home.join("Library"),
                home.join(".Trash"),
                home.join("Applications"),
            ]
        };
        Self {
            roots: vec![home.to_path_buf()],
            excludes,
            protected: Vec::new(),
            include_projects: true,
            include_caches: true,
            include_system: true,
            include_installers: true,
            min_age_days: 7,
            check_git: true,
            max_depth: 14,
            skip_hidden_in_home: true,
            one_file_system: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScanEvent {
    Progress { dirs_scanned: u64, current: PathBuf },
    ProjectFound(ProjectInfo),
    Candidate(Candidate),
    ToolUsage(ToolUsage),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanReport {
    /// Sorted by reclaimable size, largest first.
    pub candidates: Vec<Candidate>,
    pub projects: Vec<ProjectInfo>,
    /// Disk used by each AI tool found, largest first.
    #[serde(default)]
    pub tools: Vec<ToolUsage>,
    pub dirs_scanned: u64,
    pub unreadable_dirs: u64,
    /// Folders that could not be searched for installers.
    #[serde(default)]
    pub unreadable_downloads: Vec<PathBuf>,
    pub duration_ms: u64,
    pub cancelled: bool,
}

impl ScanReport {
    /// Bytes freed by cleaning every candidate up to `max_risk` that is neither
    /// blocked nor part of a project in use.
    pub fn recoverable(&self, max_risk: Risk) -> u64 {
        self.candidates
            .iter()
            .filter(|c| c.is_suggested() && c.risk <= max_risk)
            .map(|c| c.size.reclaimable)
            .sum()
    }
}

struct FoundTarget {
    path: PathBuf,
    rel: String,
    rule_id: String,
    ecosystem: String,
    label: String,
    risk: Risk,
    regen: Option<String>,
    report_only: bool,
}

struct FoundProject {
    root: PathBuf,
    ecosystems: Vec<String>,
    targets: Vec<FoundTarget>,
}

struct Walker<'a> {
    rules: &'a RuleSet,
    cfg: &'a ScanConfig,
    home: Option<PathBuf>,
    excludes: Vec<PathBuf>,
    cancel: &'a AtomicBool,
    emit: &'a (dyn Fn(ScanEvent) + Sync),
    dirs: AtomicU64,
    unreadable: AtomicU64,
    found: Mutex<Vec<FoundProject>>,
}

/// Run a full scan. `emit` receives streaming events from worker threads.
pub fn scan(
    rules: &RuleSet,
    cfg: &ScanConfig,
    base: &BaseDirs,
    cancel: &AtomicBool,
    emit: &(dyn Fn(ScanEvent) + Sync),
) -> ScanReport {
    let start = Instant::now();
    let protected = ProtectedFolders::new(&cfg.protected);
    let mut excludes = cfg.excludes.clone();
    excludes.extend(cfg.protected.iter().cloned());
    if cfg!(not(target_os = "macos")) {
        // The guard refuses everything in these, so do not walk them even
        // when a whole drive is scanned.
        excludes.extend(system_locations(&base.home));
    }
    excludes.extend(cloud_folders(&base.home));
    let w = Walker {
        rules,
        cfg,
        home: canonical(&base.home).ok(),
        excludes: excludes.iter().map(|x| canonical_or_same(x)).collect(),
        cancel,
        emit,
        dirs: AtomicU64::new(0),
        unreadable: AtomicU64::new(0),
        found: Mutex::new(Vec::new()),
    };

    if cfg.include_projects {
        let roots: Vec<PathBuf> = cfg
            .roots
            .iter()
            .filter_map(|r| canonical(r).ok())
            .filter(|r| is_real_dir(r))
            .collect();
        roots.par_iter().for_each(|r| w.visit(r, 0, device(r), &[]));
    }

    let mut projects_found = std::mem::take(&mut *w.found.lock().unwrap());
    projects_found.sort_by(|a, b| a.root.cmp(&b.root));
    let now = now_unix();

    // If the system does not say, the cleaner asks again and keeps everything.
    let used = UsedPaths::now().ok();
    let in_use = |p: &Path| used.as_ref().is_some_and(|u| u.within(p));

    // Phase 2: git/activity checks and sizing, per project in parallel.
    let mut results: Vec<(ProjectInfo, Vec<Candidate>)> = projects_found
        .into_par_iter()
        .map(|p| {
            let repo = if cfg.check_git {
                vcs::repo_root(&p.root)
            } else {
                None
            };
            let cleanable = p.targets.iter().filter(|t| !t.report_only);
            let rels: Vec<String> = cleanable.map(|t| t.rel.clone()).collect();
            let tracked = repo.as_ref().map(|_| vcs::tracked_targets(&p.root, &rels));
            let dirty = repo.is_some() && vcs::is_dirty(&p.root);
            let modified = (!p.targets.is_empty() && !cancel.load(Relaxed))
                .then(|| last_activity(rules, &p.root))
                .flatten();
            let recent = is_recent(modified, now, cfg.min_age_days);
            let info = ProjectInfo {
                root: p.root.clone(),
                ecosystems: p.ecosystems.clone(),
                modified,
                in_git: repo.is_some(),
                dirty,
            };
            (w.emit)(ScanEvent::ProjectFound(info.clone()));
            let cands: Vec<Candidate> = p
                .targets
                .into_par_iter()
                .map(|t| {
                    let block = match &tracked {
                        _ if t.report_only => Some(BlockReason::ReportOnly),
                        _ if protected.conflict(&t.path).is_some() => {
                            Some(BlockReason::ProtectedByUser)
                        }
                        Some(None) => Some(BlockReason::GitUnavailable),
                        Some(Some(set)) if set.contains(&t.rel) => Some(BlockReason::TrackedByGit),
                        _ if in_use(&t.path) => Some(BlockReason::InUse),
                        _ => reason_to_keep(&t.path),
                    };
                    let c = Candidate {
                        size: measure(&t.path, cancel),
                        path: t.path,
                        kind: CandidateKind::ProjectArtifact,
                        rule_id: t.rule_id,
                        ecosystem: t.ecosystem,
                        label: t.label,
                        risk: t.risk,
                        project_root: Some(p.root.clone()),
                        project_modified: modified,
                        project_dirty: dirty,
                        recent,
                        regen: t.regen,
                        command: None,
                        block,
                        tool: None,
                        modified: None,
                    };
                    (w.emit)(ScanEvent::Candidate(c.clone()));
                    c
                })
                .collect();
            (info, cands)
        })
        .collect();

    // Phase 3: global caches.
    let mut cache_cands: Vec<Candidate> = Vec::new();
    if !cancel.load(Relaxed) {
        let items: Vec<(&CacheRule, Option<PathBuf>)> = rules
            .caches
            .iter()
            .filter(|c| c.applies_here())
            .filter(|c| match c.group {
                Group::Dev => cfg.include_caches,
                Group::System => cfg.include_system,
            })
            .flat_map(|c| match c.paths.is_empty() {
                true => vec![(c, None)],
                false => c.resolve(base).into_iter().map(|p| (c, Some(p))).collect(),
            })
            .collect();
        cache_cands = items
            .into_par_iter()
            .filter_map(|(rule, path)| {
                let size = match (&rule.command, &path) {
                    (None, Some(p)) if rule.older_than_days.is_some() => rule
                        .old_entries(base, p, used.as_ref(), cancel)
                        .iter()
                        .fold(SizeInfo::default(), |sum, o| sum.plus(o.size)),
                    (Some(cmd), _) => commands::size(cmd, path.as_deref(), cancel)?,
                    (None, Some(p)) => measure_file_or_dir(p, cancel),
                    (None, None) => return None,
                };
                if rule.command.is_some() && size.files == 0 {
                    return None; // nothing for the command to do
                }
                // Nothing old, or a folder this program may not look into.
                let empty = size.files == 0 && size.physical == 0;
                if empty && (rule.older_than_days.is_some() || rule.report_only) {
                    return None;
                }
                let place = path.as_deref();
                let block = if rule.report_only {
                    Some(BlockReason::ReportOnly)
                } else if place.is_some_and(|p| protected.conflict(p).is_some()) {
                    Some(BlockReason::ProtectedByUser)
                } else if rule.keep_newest.is_some() && place.is_some_and(in_use) {
                    Some(BlockReason::InUse)
                } else {
                    rule.command.as_ref().and_then(|cmd| {
                        if programs::find(&cmd[0]).is_none() {
                            return Some(BlockReason::ProgramMissing);
                        }
                        let elsewhere = place.is_some_and(|p| !commands::cleans(cmd, p));
                        elsewhere.then_some(BlockReason::OtherFolder)
                    })
                };
                let c = Candidate {
                    size,
                    path: path.unwrap_or_else(|| rule.name.clone().into()),
                    kind: match rule.group {
                        Group::Dev => CandidateKind::GlobalCache,
                        Group::System => CandidateKind::SystemJunk,
                    },
                    rule_id: rule.id.clone(),
                    ecosystem: rule.id.split('.').next().unwrap_or(&rule.id).to_string(),
                    label: rule.name.clone(),
                    risk: rule.risk,
                    project_root: None,
                    project_modified: None,
                    project_dirty: false,
                    recent: false,
                    regen: rule.regen.clone(),
                    command: rule.command.clone(),
                    block,
                    tool: rule.tool.clone(),
                    modified: None,
                };
                (w.emit)(ScanEvent::Candidate(c.clone()));
                Some(c)
            })
            .collect();
    }

    // Phase 3b: disk used by each AI tool.
    let mut tools: Vec<ToolUsage> = Vec::new();
    if cfg.include_caches && !cancel.load(Relaxed) {
        tools = rules
            .tools
            .par_iter()
            .filter(|t| t.applies_here())
            .filter_map(|t| {
                let paths = t.resolve(base);
                if paths.is_empty() {
                    return None;
                }
                let size = paths
                    .par_iter()
                    .map(|p| measure(p, cancel))
                    .reduce(SizeInfo::default, SizeInfo::plus);
                let u = ToolUsage {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    paths,
                    size,
                };
                (w.emit)(ScanEvent::ToolUsage(u.clone()));
                Some(u)
            })
            .collect();
        tools.sort_by(|a, b| b.size.physical.cmp(&a.size.physical).then(a.id.cmp(&b.id)));
    }

    // Phase 4: installer files.
    let mut unreadable_downloads = Vec::new();
    if cfg.include_installers && !cancel.load(Relaxed) {
        let installers::Found {
            installers: found,
            unreadable,
        } = installers::find(rules, base);
        unreadable_downloads = unreadable;
        let mounted = if found.iter().any(|i| installers::can_be_mounted(&i.path)) {
            installers::mounted_images().unwrap_or_default()
        } else {
            Vec::new()
        };
        for i in found {
            let block = if protected.conflict(&i.path).is_some() {
                Some(BlockReason::ProtectedByUser)
            } else if installers::is_mounted(&i.path, &mounted) {
                Some(BlockReason::Mounted)
            } else {
                None
            };
            let c = Candidate {
                label: i
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: i.path,
                kind: CandidateKind::Installer,
                rule_id: i.kind.rule_id().into(),
                ecosystem: i.kind.rule_id().into(),
                risk: Risk::Review,
                size: i.size,
                project_root: None,
                project_modified: None,
                project_dirty: false,
                recent: false,
                regen: i.kind.note().map(str::to_string),
                command: None,
                block,
                tool: None,
                modified: i.modified,
            };
            (w.emit)(ScanEvent::Candidate(c.clone()));
            cache_cands.push(c);
        }
    }

    let mut report = ScanReport {
        tools,
        dirs_scanned: w.dirs.load(Relaxed),
        unreadable_dirs: w.unreadable.load(Relaxed),
        unreadable_downloads,
        cancelled: cancel.load(Relaxed),
        ..Default::default()
    };
    for (info, cands) in results.drain(..) {
        report.projects.push(info);
        report.candidates.extend(cands);
    }
    report.candidates.extend(cache_cands);
    report.candidates.sort_by(|a, b| {
        b.size
            .reclaimable
            .cmp(&a.size.reclaimable)
            .then(a.path.cmp(&b.path))
    });
    report.duration_ms = start.elapsed().as_millis() as u64;
    report
}

impl Walker<'_> {
    fn visit(&self, dir: &Path, depth: usize, root_dev: Option<u64>, inherited: &[PathBuf]) {
        if self.cancel.load(Relaxed) || depth > self.cfg.max_depth {
            return;
        }
        let n = self.dirs.fetch_add(1, Relaxed) + 1;
        if n.is_multiple_of(512) {
            (self.emit)(ScanEvent::Progress {
                dirs_scanned: n,
                current: dir.to_path_buf(),
            });
        }
        let entries: Vec<std::fs::DirEntry> = match std::fs::read_dir(dir) {
            Ok(rd) => rd.flatten().collect(),
            Err(_) => {
                self.unreadable.fetch_add(1, Relaxed);
                return;
            }
        };
        let names: Vec<String> = entries
            .iter()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();

        // Project detection.
        let matched: Vec<&ProjectRule> = self
            .rules
            .projects
            .iter()
            .filter(|r| r.matches(dir, &names))
            .collect();
        let mut claimed: Vec<PathBuf> = inherited.to_vec();
        if !matched.is_empty() {
            let mut targets = Vec::new();
            for rule in &matched {
                let found = rule
                    .artifacts
                    .iter()
                    .flat_map(|a| a.find(dir).into_iter().map(move |(p, rel)| (a, p, rel)));
                for (a, p, rel) in found {
                    if claimed.contains(&p) || !is_real_dir(&p) {
                        continue;
                    }
                    // Where letter case is ignored, `obj` and `Obj` are one
                    // folder: claim it once, also under its on-disk name.
                    let real = canonical_or_same(&p);
                    if claimed.contains(&real) {
                        continue;
                    }
                    // What is only shown can have projects in it.
                    if !a.report_only {
                        if real != p {
                            claimed.push(real);
                        }
                        claimed.push(p.clone());
                    }
                    targets.push(FoundTarget {
                        path: p,
                        rel,
                        rule_id: rule.artifact_rule_id(a),
                        ecosystem: rule.id.clone(),
                        label: format!("{} – {}", rule.name, a.label),
                        risk: a.risk,
                        regen: a.regen.clone(),
                        report_only: a.report_only,
                    });
                }
            }
            self.found.lock().unwrap().push(FoundProject {
                root: dir.to_path_buf(),
                ecosystems: matched.iter().map(|r| r.id.clone()).collect(),
                targets,
            });
        }

        // Recurse into sub-folders that are not claimed or skipped.
        let is_home = self.home.as_deref() == Some(dir);
        let subdirs: Vec<PathBuf> = entries
            .iter()
            .zip(&names)
            .filter(|(e, name)| {
                if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    return false; // files and symlinks
                }
                let p = e.path();
                if claimed.contains(&p) || self.excludes.iter().any(|x| p.starts_with(x)) {
                    return false;
                }
                if is_home && self.cfg.skip_hidden_in_home && name.starts_with('.') {
                    return false;
                }
                if self.rules.should_skip(&p, name) {
                    return false;
                }
                if self.cfg.one_file_system && root_dev.is_some() && device(&p) != root_dev {
                    return false;
                }
                true
            })
            .map(|(e, _)| e.path())
            .collect();

        subdirs.par_iter().for_each(|sub| {
            let below: Vec<PathBuf> = claimed
                .iter()
                .filter(|c| c.starts_with(sub))
                .cloned()
                .collect();
            self.visit(sub, depth + 1, root_dev, &below);
        });
    }
}
