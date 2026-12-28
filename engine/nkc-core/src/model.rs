use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How safe it is to remove a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Regenerated automatically by the next build. Pre-selected in the UI.
    Safe,
    /// Regenerable, but needs a re-download or reinstall step. Off by default.
    Caution,
    /// Listed for information; never pre-selected.
    Review,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::Caution => "caution",
            Risk::Review => "review",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    /// A build artifact inside a detected project (e.g. a Flutter `build/`).
    ProjectArtifact,
    /// A per-user developer cache (e.g. Xcode DerivedData).
    GlobalCache,
    /// What browsers, other apps and the system leave behind.
    SystemJunk,
    /// An installer or an unfinished download, in Downloads or a similar place.
    Installer,
}

/// Why a candidate is reported but cannot be cleaned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    /// The project was modified more recently than the configured age threshold.
    RecentlyActive,
    /// Files under the target are tracked by git, so it is not a generated folder.
    TrackedByGit,
    /// The project is in a git repository but git could not be queried, so
    /// tracked files cannot be ruled out.
    GitUnavailable,
    /// The user protected this folder, one above it or one inside it.
    ProtectedByUser,
    /// The disk image is open.
    Mounted,
    /// The rule cleans it with a program that is not installed.
    ProgramMissing,
    /// That program now keeps its files in another folder.
    OtherFolder,
    /// A running program was started from it, works in it or was given a file
    /// in it.
    InUse,
    /// It is a git repository of its own, such as a worktree in `dist`.
    OwnRepository,
    /// It holds keys that nothing can make again.
    HoldsKeys,
    /// The rule only shows how much space it takes.
    ReportOnly,
}

impl BlockReason {
    pub fn describe(self) -> &'static str {
        match self {
            BlockReason::RecentlyActive => "project was modified recently",
            BlockReason::TrackedByGit => "contains files tracked by git",
            BlockReason::GitUnavailable => "git could not be queried for this repository",
            BlockReason::ProtectedByUser => "you protected this folder in Settings",
            BlockReason::ProgramMissing => "the program that cleans it was not found",
            BlockReason::OtherFolder => "its program keeps these files somewhere else now",
            BlockReason::InUse => "a running program uses it; close that program first",
            BlockReason::OwnRepository => "it is a git repository of its own",
            BlockReason::HoldsKeys => "it holds key files that cannot be made again",
            BlockReason::ReportOnly => "shown for information only",
            BlockReason::Mounted => "this disk image is open; eject it first",
        }
    }
}

/// Size of a directory tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SizeInfo {
    /// Bytes allocated on disk (counts each hard-linked inode once).
    pub physical: u64,
    /// Sum of file lengths.
    pub apparent: u64,
    /// Bytes actually freed by deleting the tree: excludes hard-linked files
    /// that still have links outside it (e.g. pnpm's content store).
    pub reclaimable: u64,
    pub files: u64,
}

impl SizeInfo {
    pub fn plus(self, b: Self) -> Self {
        Self {
            physical: self.physical + b.physical,
            apparent: self.apparent + b.apparent,
            reclaimable: self.reclaimable + b.reclaimable,
            files: self.files + b.files,
        }
    }
}

/// Something that can be cleaned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    pub path: PathBuf,
    pub kind: CandidateKind,
    /// `<project-rule-id>:<target>` for artifacts, the cache rule id for caches.
    pub rule_id: String,
    /// Ecosystem id (e.g. `flutter`) for artifacts, cache rule id for caches.
    pub ecosystem: String,
    /// Human label, e.g. "Build output" or "Xcode DerivedData".
    pub label: String,
    pub risk: Risk,
    pub size: SizeInfo,
    /// Project root, for artifacts.
    pub project_root: Option<PathBuf>,
    /// Last activity in the project (unix seconds), for artifacts.
    pub project_modified: Option<i64>,
    /// Project has uncommitted git changes.
    pub project_dirty: bool,
    /// The project was changed within the age limit of the scan. It can be
    /// cleaned, but only if the user picks it.
    #[serde(default)]
    pub recent: bool,
    /// How the content comes back after cleaning.
    pub regen: Option<String>,
    /// Command run instead of moving the path to the Trash.
    pub command: Option<Vec<String>>,
    pub block: Option<BlockReason>,
    /// The AI tool this cache belongs to (a `[[tool]]` id), if any.
    #[serde(default)]
    pub tool: Option<String>,
    /// When the file was last changed (unix seconds), for installers.
    #[serde(default)]
    pub modified: Option<i64>,
}

impl Candidate {
    pub fn is_cleanable(&self) -> bool {
        self.block.is_none()
    }

    /// May it be cleaned without the user having picked this very item?
    pub fn is_suggested(&self) -> bool {
        self.is_cleanable() && !self.recent
    }
}

/// Disk space an AI tool uses: the total size of its data folders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolUsage {
    /// The `[[tool]]` rule id.
    pub id: String,
    pub name: String,
    /// Data folders found on this machine.
    pub paths: Vec<PathBuf>,
    pub size: SizeInfo,
}

/// A detected development project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub root: PathBuf,
    /// Ecosystem ids detected in this directory, e.g. `["flutter"]`.
    pub ecosystems: Vec<String>,
    pub modified: Option<i64>,
    pub in_git: bool,
    pub dirty: bool,
}

/// Total / available space of a mounted volume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub name: String,
    pub mount_point: PathBuf,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub removable: bool,
}
