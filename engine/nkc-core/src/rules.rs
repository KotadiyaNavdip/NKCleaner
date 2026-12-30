//! Cleanup rules. Rules are data (TOML): built-in packs are embedded in the
//! binary, and users can add their own files to extend or override them.

use crate::model::Risk;
use crate::old::{holds_one_of, old_entries, OldEntry};
use crate::paths::{
    canonical, canonical_or_same, current_os, is_absolute, is_real_dir, is_within, matching,
    now_unix, BaseDirs,
};
use crate::running::UsedPaths;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const BUILTIN_PROJECTS: &str = include_str!("../rules/projects.toml");
const BUILTIN_CACHES: &str = include_str!("../rules/caches.toml");
const BUILTIN_AI_TOOLS: &str = include_str!("../rules/ai_tools.toml");
const BUILTIN_SYSTEM: &str = include_str!("../rules/system.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Artifact {
    /// Path relative to the project root. May contain `/` (e.g. `ios/Pods`),
    /// and one `*` in the last name (e.g. `cmake-build-*`).
    pub target: String,
    pub label: String,
    pub risk: Risk,
    #[serde(default)]
    pub regen: Option<String>,
    /// Show how much space it takes, and never clean it.
    #[serde(default)]
    pub report_only: bool,
}

impl Artifact {
    /// Where the target is in `project`, and its path relative to it. Without
    /// a `*` this does not check that it exists.
    pub fn find(&self, project: &Path) -> Vec<(PathBuf, String)> {
        let (folder, name) = match self.target.rsplit_once('/') {
            Some((folder, name)) => (Some(folder), name),
            None => (None, self.target.as_str()),
        };
        let mut dir = project.to_path_buf();
        dir.extend(folder.into_iter().flat_map(|f| f.split('/')));
        if !name.contains('*') {
            return vec![(dir.join(name), self.target.clone())];
        }
        matching(&dir, name)
            .into_iter()
            .filter_map(|p| {
                let name = p.file_name()?.to_str()?;
                // Git would read these as a pattern, and miss tracked files.
                if name.contains(['*', '?', '[', ']', '\\']) {
                    return None;
                }
                let rel = folder.map_or(name.to_string(), |f| format!("{f}/{name}"));
                Some((p, rel))
            })
            .collect()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectRule {
    pub id: String,
    pub name: String,
    /// Any one of these identifies the project: exact name, `*.ext`, or a
    /// relative path containing `/`.
    pub markers: Vec<String>,
    #[serde(default, rename = "artifact")]
    pub artifacts: Vec<Artifact>,
}

impl ProjectRule {
    pub fn artifact_rule_id(&self, a: &Artifact) -> String {
        format!("{}:{}", self.id, a.target)
    }

    /// Does `dir` (whose entry names are `names`) contain one of the markers?
    pub fn matches(&self, dir: &Path, names: &[String]) -> bool {
        self.markers.iter().any(|m| marker_matches(m, dir, names))
    }
}

pub fn marker_matches(marker: &str, dir: &Path, names: &[String]) -> bool {
    if marker.contains('/') {
        dir.join(marker).exists()
    } else if let Some(ext) = marker.strip_prefix('*') {
        names
            .iter()
            .any(|n| n.len() > ext.len() && n.ends_with(ext))
    } else {
        names.iter().any(|n| n == marker)
    }
}

/// An app that must not be running while its cache is cleaned. In TOML either a
/// name, `"Cursor"`, or `{ app = "VS Code", process = "Code" }` when the
/// program is called something else than the app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "QuitAppToml")]
pub struct QuitApp {
    /// Name shown to the user.
    pub app: String,
    /// The program's file name without `.exe`, or on macOS the name of its
    /// `.app` bundle.
    pub process: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum QuitAppToml {
    Name(String),
    Full { app: String, process: String },
}

impl From<QuitAppToml> for QuitApp {
    fn from(t: QuitAppToml) -> Self {
        match t {
            QuitAppToml::Name(n) => QuitApp {
                app: n.clone(),
                process: n,
            },
            QuitAppToml::Full { app, process } => QuitApp { app, process },
        }
    }
}

/// Where a cache is listed. Those of AI tools name their `tool` instead.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    #[default]
    Dev,
    System,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CacheRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: Group,
    #[serde(default)]
    pub os: Vec<String>,
    /// Empty only for a `command` that cleans something without a folder of
    /// its own, such as Docker's build cache.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Clean only these folders inside each path, when what lies next to them
    /// must stay.
    #[serde(default)]
    pub inside: Vec<String>,
    /// Of the folders a `*` at the end finds in one place, keep this many, the
    /// ones changed last. Those that a link points to are kept as well.
    #[serde(default)]
    pub keep_newest: Option<usize>,
    /// Clean only what lies in the folder and did not change for this many
    /// days. The folder itself stays.
    #[serde(default)]
    pub older_than_days: Option<u64>,
    /// The paths can also be single files.
    #[serde(default)]
    pub files: bool,
    /// Show how much space it takes, and never clean it.
    #[serde(default)]
    pub report_only: bool,
    pub risk: Risk,
    #[serde(default)]
    pub regen: Option<String>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
    /// The `[[tool]]` this cache belongs to, for AI tool caches.
    #[serde(default)]
    pub tool: Option<String>,
    /// Apps that must be closed first. While one runs, the item is skipped.
    #[serde(default)]
    pub quit_first: Vec<QuitApp>,
}

impl CacheRule {
    pub fn applies_here(&self) -> bool {
        self.os.is_empty() || self.os.iter().any(|o| o == current_os())
    }

    /// Existing directories this rule covers on this machine, each once: where
    /// letter case is ignored, `Yarn` and `yarn` are the same folder.
    pub fn resolve(&self, base: &BaseDirs) -> Vec<PathBuf> {
        let mut seen = HashSet::new();
        self.paths
            .iter()
            .flat_map(|t| {
                let found = base.find(t, self.files);
                match self.keep_newest {
                    Some(keep) => old_versions(found, keep, &base.home),
                    None => found,
                }
            })
            .flat_map(|p| match self.inside.is_empty() {
                true => vec![p],
                false => self
                    .inside
                    .iter()
                    .map(|name| p.join(name))
                    .filter(|p| is_real_dir(p))
                    .collect(),
            })
            .filter(|p| seen.insert(canonical_or_same(p)))
            .collect()
    }

    /// For a rule with `older_than_days`: what can go in `dir`, one of its
    /// folders. Leaves out what is in use, and its other folders.
    pub(crate) fn old_entries(
        &self,
        base: &BaseDirs,
        dir: &Path,
        used: Option<&UsedPaths>,
        cancel: &AtomicBool,
    ) -> Vec<OldEntry> {
        let Some(days) = self.older_than_days else {
            return vec![];
        };
        let others: Vec<PathBuf> = self
            .resolve(base)
            .iter()
            .map(|p| canonical_or_same(p))
            .collect();
        let keep = |p: &Path| {
            used.is_some_and(|u| u.within(p)) || holds_one_of(&canonical_or_same(p), &others)
        };
        let before = now_unix() - (days as i64).saturating_mul(86_400);
        old_entries(dir, before, &keep, cancel)
    }
}

/// `found` without the `keep` changed last in each folder, and without those a
/// link points to. One whose time cannot be read counts as new.
fn old_versions(found: Vec<PathBuf>, keep: usize, home: &Path) -> Vec<PathBuf> {
    let changed = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut places: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for p in found {
        let place = p.parent().unwrap_or(Path::new("")).to_path_buf();
        places.entry(place).or_default().push(p);
    }
    let mut out = Vec::new();
    for (place, mut versions) in places {
        // A tool is started through `~/.local/bin/tool`, or marks the version
        // in use with a link such as `current` next to them.
        let linked: Vec<PathBuf> = [Some(place.as_path()), place.parent()]
            .into_iter()
            .flatten()
            .map(Path::to_path_buf)
            .chain([home.join(".local/bin")])
            .flat_map(|dir| links_in(&dir))
            .collect();
        versions.sort_by_cached_key(|p| {
            let t = changed(p);
            (t.is_none(), t, p.clone())
        });
        versions.truncate(versions.len().saturating_sub(keep));
        versions.retain(|v| {
            let v = canonical_or_same(v);
            !linked.iter().any(|l| is_within(l, &v))
        });
        out.extend(versions);
    }
    out
}

/// Where the links in `dir` lead.
fn links_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    rd.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_symlink()))
        .filter_map(|e| canonical(&e.path()).ok())
        .collect()
}

/// An AI tool. Its `data` folders are measured to show how much disk the tool
/// uses; they are never cleaned because of this rule. Cleanable folders are
/// `[[cache]]` rules that name the tool.
#[derive(Debug, Clone, Deserialize)]
pub struct ToolRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub os: Vec<String>,
    pub data: Vec<String>,
}

impl ToolRule {
    pub fn applies_here(&self) -> bool {
        self.os.is_empty() || self.os.iter().any(|o| o == current_os())
    }

    /// Existing data folders on this machine, without folders nested inside
    /// another listed folder (so nothing is counted twice).
    pub fn resolve(&self, base: &BaseDirs) -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = self.data.iter().flat_map(|t| base.resolve(t)).collect();
        all.sort();
        all.dedup();
        let outer = all.clone();
        all.retain(|p| !outer.iter().any(|o| o != p && p.starts_with(o)));
        all
    }
}

/// A directory the project scan never descends into.
#[derive(Debug, Clone, Deserialize)]
pub struct SkipRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
    #[serde(default)]
    pub contains: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuleSet {
    #[serde(default, rename = "project")]
    pub projects: Vec<ProjectRule>,
    #[serde(default, rename = "cache")]
    pub caches: Vec<CacheRule>,
    #[serde(default, rename = "skip")]
    pub skips: Vec<SkipRule>,
    #[serde(default, rename = "tool")]
    pub tools: Vec<ToolRule>,
}

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("invalid rule file {file}: {source}")]
    Parse {
        file: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("cannot read rule file {file}: {source}")]
    Io {
        file: String,
        #[source]
        source: std::io::Error,
    },
    #[error("rule {id}: {problem}")]
    Invalid { id: String, problem: String },
}

impl RuleSet {
    /// The rules shipped with NKCleaner.
    pub fn builtin() -> Self {
        let mut set =
            Self::parse(BUILTIN_PROJECTS, "projects.toml").expect("built-in projects.toml");
        set.merge(Self::parse(BUILTIN_CACHES, "caches.toml").expect("built-in caches.toml"));
        set.merge(Self::parse(BUILTIN_AI_TOOLS, "ai_tools.toml").expect("built-in ai_tools.toml"));
        set.merge(Self::parse(BUILTIN_SYSTEM, "system.toml").expect("built-in system.toml"));
        set.validate().expect("built-in rules are valid");
        set
    }

    /// Built-in rules plus every `*.toml` in `user_dir` (if it exists).
    /// A user rule with the same id as a built-in one replaces it.
    pub fn with_user_rules(user_dir: &Path) -> Result<Self, RuleError> {
        let mut set = Self::builtin();
        let Ok(rd) = std::fs::read_dir(user_dir) else {
            return Ok(set);
        };
        let mut files: Vec<PathBuf> = rd
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .collect();
        files.sort();
        for f in files {
            let name = f.display().to_string();
            let text = std::fs::read_to_string(&f).map_err(|source| RuleError::Io {
                file: name.clone(),
                source,
            })?;
            set.merge(Self::parse(&text, &name)?);
        }
        set.validate()?;
        Ok(set)
    }

    pub fn parse(text: &str, file: &str) -> Result<Self, RuleError> {
        toml::from_str(text).map_err(|source| RuleError::Parse {
            file: file.to_string(),
            source,
        })
    }

    fn merge(&mut self, other: RuleSet) {
        for p in other.projects {
            match self.projects.iter_mut().find(|x| x.id == p.id) {
                Some(slot) => *slot = p,
                None => self.projects.push(p),
            }
        }
        for c in other.caches {
            match self.caches.iter_mut().find(|x| x.id == c.id) {
                Some(slot) => *slot = c,
                None => self.caches.push(c),
            }
        }
        for t in other.tools {
            match self.tools.iter_mut().find(|x| x.id == t.id) {
                Some(slot) => *slot = t,
                None => self.tools.push(t),
            }
        }
        self.skips.extend(other.skips);
    }

    /// Reject rules that could point outside a project or at a whole folder
    /// like the home directory.
    pub fn validate(&self) -> Result<(), RuleError> {
        let bad = |id: &str, problem: &str| RuleError::Invalid {
            id: id.to_string(),
            problem: problem.to_string(),
        };
        for p in &self.projects {
            if p.markers.is_empty() {
                return Err(bad(&p.id, "needs at least one marker"));
            }
            for a in &p.artifacts {
                let t = a.target.trim();
                if t.is_empty()
                    || t == "."
                    || t.starts_with('/')
                    || t.starts_with('\\')
                    || t.contains(':')
                {
                    return Err(bad(
                        &p.id,
                        &format!("target {:?} must be a relative path", a.target),
                    ));
                }
                if t.split(['/', '\\'])
                    .any(|c| c == ".." || c == "." || c.is_empty())
                {
                    return Err(bad(
                        &p.id,
                        &format!("target {:?} must not contain . or .. components", a.target),
                    ));
                }
                // Enough of the name must be given that it cannot be anything.
                let (folder, name) = t.rsplit_once('/').unwrap_or(("", t));
                let vague = name.find('*').is_some_and(|at| at < 3);
                if folder.contains('*') || name.matches('*').count() > 1 || vague {
                    return Err(bad(
                        &p.id,
                        &format!("target {:?}: only one * after at least 3 letters of the last name is allowed", a.target),
                    ));
                }
            }
        }
        for c in &self.caches {
            if c.paths.is_empty() && c.command.is_none() {
                return Err(bad(&c.id, "needs a path"));
            }
            if c.report_only && c.command.is_some() {
                return Err(bad(&c.id, "report_only cannot have a command"));
            }
            if c.group == Group::System && c.tool.is_some() {
                return Err(bad(&c.id, "a cache of a tool cannot be in a group"));
            }
            if c.older_than_days.is_some_and(|d| d == 0 || d > 3650)
                || c.older_than_days.is_some()
                    && (c.command.is_some() || c.keep_newest.is_some() || c.files || c.report_only)
            {
                return Err(bad(
                    &c.id,
                    "older_than_days must be 1 to 3650, without command, keep_newest, files or report_only",
                ));
            }
            for t in &c.paths {
                // What is only measured can be anywhere.
                match c.report_only && is_absolute(t) {
                    true => check_names(&c.id, t)?,
                    false => check_template(&c.id, t)?,
                }
                let ends_open = t
                    .rsplit(['/', '\\'])
                    .next()
                    .is_some_and(|n| n.contains('*'));
                if c.keep_newest.is_some() && !ends_open {
                    return Err(bad(&c.id, "keep_newest needs a * at the end of every path"));
                }
            }
            if c.inside.iter().any(|n| {
                n.trim().is_empty() || n == "." || n == ".." || n.contains(['/', '\\', ':', '*'])
            }) {
                return Err(bad(&c.id, "inside must list plain folder names"));
            }
            if c.command.as_ref().is_some_and(Vec::is_empty) {
                return Err(bad(&c.id, "command is empty"));
            }
            if c.quit_first
                .iter()
                .any(|q| q.app.trim().is_empty() || q.process.trim().is_empty())
            {
                return Err(bad(&c.id, "quit_first has an empty name"));
            }
            if let Some(tool) = &c.tool {
                if !self.tools.iter().any(|t| &t.id == tool) {
                    return Err(bad(&c.id, &format!("tool {tool:?} has no [[tool]] rule")));
                }
            }
        }
        for t in &self.tools {
            if t.data.is_empty() {
                return Err(bad(&t.id, "needs at least one data folder"));
            }
            for p in &t.data {
                check_template(&t.id, p)?;
            }
        }
        Ok(())
    }

    pub fn project(&self, id: &str) -> Option<&ProjectRule> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn cache(&self, id: &str) -> Option<&CacheRule> {
        self.caches.iter().find(|c| c.id == id)
    }

    pub fn tool(&self, id: &str) -> Option<&ToolRule> {
        self.tools.iter().find(|t| t.id == id)
    }

    /// Find the project rule and artifact for an artifact rule id.
    pub fn artifact(&self, rule_id: &str) -> Option<(&ProjectRule, &Artifact)> {
        let (pid, target) = rule_id.split_once(':')?;
        let p = self.project(pid)?;
        let a = p.artifacts.iter().find(|a| a.target == target)?;
        Some((p, a))
    }

    /// Should the scan skip descending into `dir` (named `name`)?
    pub fn should_skip(&self, dir: &Path, name: &str) -> bool {
        self.skips.iter().any(|s| {
            s.name.as_deref().is_some_and(|n| n == name)
                || s.prefix.as_deref().is_some_and(|x| name.starts_with(x))
                || s.suffix.as_deref().is_some_and(|x| name.ends_with(x))
                || s.contains.as_deref().is_some_and(|c| dir.join(c).exists())
        })
    }
}

/// A cache or tool path must sit below `~`, `{cache}`, `{local}` or
/// `{config}` and name a folder below that base. Each name can have one `*`,
/// but not the first of several.
fn check_template(id: &str, t: &str) -> Result<(), RuleError> {
    let bad = |problem: String| RuleError::Invalid {
        id: id.to_string(),
        problem,
    };
    let anchored = ["~/", "{cache}/", "{local}/", "{config}/"]
        .iter()
        .any(|base| t.starts_with(base));
    if !anchored {
        return Err(bad(format!(
            "path {t:?} must start with ~/, {{cache}}/, {{local}}/ or {{config}}/"
        )));
    }
    check_names(id, t)
}

/// The part of a path template after the folder it starts in.
fn check_names(id: &str, t: &str) -> Result<(), RuleError> {
    let bad = |problem: String| RuleError::Invalid {
        id: id.to_string(),
        problem,
    };
    let rest = t.split_once('/').map(|x| x.1).unwrap_or("");
    if rest.split(['/', '\\']).any(|s| s == ".." || s == ".") || rest.trim_matches('/').is_empty() {
        return Err(bad(format!("path {t:?} must name a folder below its base")));
    }
    let mut names = rest.split(['/', '\\']);
    let first = names.next().unwrap_or("");
    // `~/*/build` would look in every folder of the user.
    if first.contains('*') && names.any(|n| !n.is_empty())
        || rest.split(['/', '\\']).any(|s| s.matches('*').count() > 1)
    {
        return Err(bad(format!(
            "path {t:?}: a name can have one *, but not the first of several"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_rules_parse_and_validate() {
        let r = RuleSet::builtin();
        assert!(r.project("flutter").is_some());
        assert!(r.cache("xcode.derived_data").is_some());
        assert!(r.artifact("flutter:build").is_some());
        assert!(r.artifact("flutter:ios/Pods").is_some());
    }

    #[test]
    fn rejects_escaping_targets() {
        for t in [
            "../x", "/abs", "a/../b", ".", "", "*", "a*", "src*/x", "out-*-*",
        ] {
            let toml = format!(
                "[[project]]\nid='x'\nname='x'\nmarkers=['m']\n[[project.artifact]]\ntarget={t:?}\nlabel='l'\nrisk='safe'\n"
            );
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert!(set.validate().is_err(), "target {t:?} should be rejected");
        }
    }

    #[test]
    fn rejects_unanchored_or_root_cache_paths() {
        for p in [
            "/Library/Caches",
            "~",
            "~/",
            "~/../x",
            "~/*/build",
            "{cache}/a/*x*/b",
        ] {
            let toml = format!("[[cache]]\nid='c'\nname='c'\npaths=[{p:?}]\nrisk='safe'\n");
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert!(set.validate().is_err(), "path {p:?} should be rejected");
        }
    }

    #[test]
    fn builtin_ai_tools_parse_and_link() {
        let r = RuleSet::builtin();
        for id in [
            "claude_code",
            "claude_desktop",
            "antigravity",
            "chatgpt",
            "codex",
        ] {
            assert!(r.tool(id).is_some(), "missing tool {id}");
        }
        assert_eq!(
            r.cache("claude_code.sessions").map(|c| c.risk),
            Some(Risk::Review)
        );
        for c in r.caches.iter().filter_map(|c| c.tool.as_ref()) {
            assert!(r.tool(c).is_some());
        }
    }

    #[test]
    fn rules_that_say_to_quit_an_app_name_it() {
        for c in &RuleSet::builtin().caches {
            let text = c.regen.as_deref().unwrap_or("");
            let says_so = text.contains("; quit ") || text.contains("; close ");
            assert_eq!(says_so, !c.quit_first.is_empty(), "{}", c.id);
        }
    }

    #[test]
    fn quit_first_takes_a_name_or_an_app_with_its_program() {
        let toml = "[[cache]]\nid='c'\nname='c'\npaths=['~/x']\nrisk='safe'\n\
            quit_first=['Cursor', { app='VS Code', process='Code' }]\n";
        let set = RuleSet::parse(toml, "t").unwrap();
        let q = &set.caches[0].quit_first;
        assert_eq!(
            (q[0].app.as_str(), q[0].process.as_str()),
            ("Cursor", "Cursor")
        );
        assert_eq!(
            (q[1].app.as_str(), q[1].process.as_str()),
            ("VS Code", "Code")
        );
    }

    #[test]
    fn keeps_the_folders_changed_last() {
        let tmp = tempfile::tempdir().unwrap();
        let base = BaseDirs::rooted_at(tmp.path());
        let rule = "[[cache]]\nid='c'\nname='c'\npaths=['~/v/*']\nrisk='safe'\nkeep_newest=2\n";
        let rules = RuleSet::parse(rule, "t").unwrap();
        let found = || rules.caches[0].resolve(&base);
        assert!(found().is_empty());
        let now = std::time::SystemTime::now();
        // Named so that sorting by name gives another answer.
        for (name, days) in [("9", 40), ("10", 30), ("1", 1)] {
            let d = tmp.path().join("v").join(name);
            std::fs::create_dir_all(&d).unwrap();
            let time = now - std::time::Duration::from_secs(days * 86_400);
            #[cfg(unix)]
            std::fs::File::open(&d).unwrap().set_modified(time).unwrap();
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // See `open_for_times` in tests/scan_and_clean.rs.
                std::fs::OpenOptions::new()
                    .access_mode(0x0100)
                    .custom_flags(0x0200_0000)
                    .open(&d)
                    .unwrap()
                    .set_modified(time)
                    .unwrap();
            }
        }
        assert_eq!(found(), [tmp.path().join("v/9")]);
    }

    #[test]
    fn old_versions_leave_out_the_newest_and_the_linked() {
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::paths::canonical(tmp.path()).unwrap();
        let base = BaseDirs::rooted_at(&home);
        let now = std::time::SystemTime::now();
        let write = |p: &Path, days: u64| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
            let time = now - std::time::Duration::from_secs(days * 86_400);
            let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
            f.set_modified(time).unwrap();
        };
        let v = home.join(".local/share/claude/versions");
        for (name, days) in [("2.1.9", 40), ("2.1.10", 30), ("2.1.11", 20), ("2.1.12", 1)] {
            write(&v.join(name), days);
        }
        write(&v.join(".DS_Store"), 0);
        let rules = RuleSet::builtin();
        let rule = rules.cache("claude_code.versions").unwrap();
        let at = |names: &[&str]| -> Vec<PathBuf> { names.iter().map(|n| v.join(n)).collect() };
        assert_eq!(rule.resolve(&base), at(&["2.1.9", "2.1.10", "2.1.11"]));
        #[cfg(unix)]
        {
            let bin = home.join(".local/bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::os::unix::fs::symlink(v.join("2.1.10"), bin.join("claude")).unwrap();
            assert_eq!(rule.resolve(&base), at(&["2.1.9", "2.1.11"]));
        }
        // Each place keeps its own newest.
        for p in ["arm64/1", "arm64/2", "x64/1"] {
            let d = home.join("Library/Caches/copilot/pkg").join(p);
            std::fs::create_dir_all(&d).unwrap();
        }
        let found = rules.cache("copilot.versions").unwrap().resolve(&base);
        assert_eq!(found.len(), 1);
        assert!(found[0].parent().unwrap().ends_with("arm64"));
    }

    #[test]
    fn a_target_can_name_several_folders() {
        let t = tempfile::tempdir().unwrap();
        for d in ["cmake-build-debug", "cmake-build-[x]", "cmake-old"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        let rules = RuleSet::builtin();
        let (_, a) = rules.artifact("cmake:cmake-build-*").unwrap();
        let name = "cmake-build-debug";
        assert_eq!(a.find(t.path()), [(t.path().join(name), name.to_string())]);
    }

    #[test]
    fn cleans_only_the_named_folders_inside() {
        let tmp = tempfile::tempdir().unwrap();
        let base = BaseDirs::rooted_at(tmp.path());
        let ide = tmp.path().join("Library/Caches/JetBrains/GoLand2026.1");
        for d in ["caches", "LocalHistory", "index"] {
            std::fs::create_dir_all(ide.join(d)).unwrap();
        }
        let rule = "[[cache]]\nid='c'\nname='c'\npaths=['{cache}/JetBrains/*']\n\
            inside=['caches','index','tmp']\nrisk='safe'\n";
        let found = RuleSet::parse(rule, "t").unwrap().caches[0].resolve(&base);
        assert_eq!(found, [ide.join("caches"), ide.join("index")]);
    }

    #[test]
    fn rejects_bad_inside_and_keep_newest() {
        for extra in [
            "inside=['../x']",
            "inside=['a/b']",
            "inside=['']",
            "keep_newest=1",
            "command=[]",
            "older_than_days=0",
            "older_than_days=9\nfiles=true",
            "older_than_days=9\ncommand=['x']",
            "report_only=true\ncommand=['x']",
        ] {
            let toml =
                format!("[[cache]]\nid='c'\nname='c'\npaths=['~/x']\nrisk='safe'\n{extra}\n");
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert!(set.validate().is_err(), "{extra} should be rejected");
        }
    }

    /// What was once marked as safe to lose, and is not.
    #[test]
    fn history_is_never_selected() {
        let r = RuleSet::builtin();
        for c in r.caches.iter() {
            if c.regen
                .as_deref()
                .unwrap_or("")
                .starts_with("Not regenerable")
            {
                assert_eq!(c.risk, Risk::Review, "{}", c.id);
            }
        }
        assert_eq!(r.cache("gemini.tmp").unwrap().risk, Risk::Review);
    }

    #[test]
    fn rejects_unknown_tool_and_bad_tool_paths() {
        let unknown = "[[cache]]\nid='c'\nname='c'\ntool='nope'\npaths=['~/x']\nrisk='safe'\n";
        assert!(RuleSet::parse(unknown, "t").unwrap().validate().is_err());
        for p in ["/abs", "~", "~/../x", "{local}/*/b"] {
            let toml = format!("[[tool]]\nid='t'\nname='t'\ndata=[{p:?}]\n");
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert!(
                set.validate().is_err(),
                "data path {p:?} should be rejected"
            );
        }
        let empty = "[[tool]]\nid='t'\nname='t'\ndata=[]\n";
        assert!(RuleSet::parse(empty, "t").unwrap().validate().is_err());
    }

    #[test]
    fn tool_resolve_drops_nested_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let base = BaseDirs::rooted_at(tmp.path());
        std::fs::create_dir_all(tmp.path().join(".t/sub")).unwrap();
        std::fs::create_dir_all(tmp.path().join("Library/Caches/t")).unwrap();
        let t = ToolRule {
            id: "t".into(),
            name: "t".into(),
            os: vec![],
            data: vec![
                "~/.t/sub".into(),
                "~/.t".into(),
                "{cache}/t".into(),
                "~/.none".into(),
            ],
        };
        let got = t.resolve(&base);
        assert_eq!(got.len(), 2);
        assert!(got.contains(&tmp.path().join(".t")));
        assert!(got.contains(&tmp.path().join("Library/Caches/t")));
    }

    #[test]
    fn marker_kinds() {
        let names = vec!["pubspec.yaml".to_string(), "Runner.xcodeproj".to_string()];
        let d = Path::new("/nonexistent");
        assert!(marker_matches("pubspec.yaml", d, &names));
        assert!(marker_matches("*.xcodeproj", d, &names));
        assert!(!marker_matches("*.csproj", d, &names));
        assert!(!marker_matches(".xcodeproj", d, &names));
    }

    /// Every folder a rule can clean on `os`, in a made-up home folder, must
    /// pass the guard and hold none of the `installed` folders. Runs on every
    /// OS, so a dangerous rule fails before it reaches the one it is for.
    fn check_rules_spare(os: &str, base: &BaseDirs, installed: &[PathBuf]) {
        for d in installed {
            std::fs::create_dir_all(d).unwrap();
        }
        let rules = RuleSet::builtin();
        let on_os: Vec<&CacheRule> = rules
            .caches
            .iter()
            .filter(|c| c.os.is_empty() || c.os.iter().any(|o| o == os))
            .collect();
        assert!(on_os.len() > 20);
        for c in &on_os {
            for t in c.paths.iter().filter(|t| !is_absolute(t)) {
                for version in ["2026.1", "2026.2", "2026.3"] {
                    // Versions are the last `*`.
                    let t = match t.rsplit_once('*') {
                        Some((a, b)) => format!("{}{version}{b}", a.replace('*', "one")),
                        None => t.clone(),
                    };
                    let d = base.expand(&t);
                    std::fs::create_dir_all(&d).unwrap();
                    for name in &c.inside {
                        std::fs::create_dir_all(d.join(name)).unwrap();
                    }
                }
            }
        }
        let guard = crate::guard::Guard::new(&base.home);
        for c in &on_os {
            let found = c.resolve(base);
            let no_folder = c.paths.iter().all(|t| is_absolute(t));
            if !no_folder || c.paths.is_empty() {
                assert_eq!(found.is_empty(), no_folder, "{} finds {found:?}", c.id);
            }
            if c.report_only {
                continue;
            }
            for p in found {
                if c.older_than_days.is_some() {
                    // The folder stays. What is in it can go.
                    let old = p.join("something");
                    std::fs::create_dir_all(&old).unwrap();
                    assert_eq!(guard.check(&old, Some(&p)).err(), None, "{}: {p:?}", c.id);
                    continue;
                }
                assert_eq!(guard.check(&p, None).err(), None, "{}: {p:?}", c.id);
                for keep in installed {
                    assert!(!keep.starts_with(&p), "{} would remove {keep:?}", c.id);
                }
            }
        }
    }

    #[test]
    fn windows_cache_rules_pass_the_guard_and_spare_installed_programs() {
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::paths::canonical(tmp.path()).unwrap().join("home");
        let local = home.join("AppData/Local");
        check_rules_spare(
            "windows",
            &BaseDirs::rooted_at_windows(&home),
            &[
                local.join("Yarn/Data/global/node_modules"),
                local.join("JetBrains/Toolbox/apps/IDEA"),
                local.join("JetBrains/IntelliJIdea2026.1/LocalHistory"),
                local.join("Google/AndroidStudio2026.1/LocalHistory"),
                local.join("Yarn/Berry/cache"),
                local.join("Programs/Antigravity"),
                local.join("Antigravity IDE/bin"),
                local.join("pnpm/global"),
                home.join("scoop/apps/git"),
                home.join("AppData/Roaming/Code/User"),
                home.join("AppData/Roaming/Claude/config"),
                local.join("Packages/Claude_x/LocalCache"),
                local.join("Microsoft/Credentials"),
                local.join("Mozilla/Firefox/Profiles"),
                local.join("Google/Chrome/User Data/Default/Network"),
                local.join("Google/Chrome/User Data/Default/Service Worker"),
                local.join("Microsoft/Edge/User Data/Default/Local Storage"),
                home.join("AppData/Roaming/discord/Local Storage"),
                local.join("pypoetry/Cache/virtualenvs"),
                local.join("deno/location_data"),
                home.join("AppData/Roaming/VSCodium/User"),
                home.join("go/bin"),
            ],
        );
    }

    #[test]
    fn linux_cache_rules_pass_the_guard_and_spare_installed_programs() {
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::paths::canonical(tmp.path()).unwrap().join("home");
        check_rules_spare(
            "linux",
            &BaseDirs::rooted_at_linux(&home),
            &[
                home.join(".local/share/JetBrains/Toolbox/apps/idea"),
                home.join(".local/share/pnpm/global"),
                home.join(".cache/JetBrains/IntelliJIdea2026.1/LocalHistory"),
                home.join(".cache/Homebrew/api"),
                home.join(".cache/pypoetry/virtualenvs"),
                home.join(".cache/deno/location_data"),
                home.join(".local/share/opencode/repos"),
                home.join(".rustup/toolchains"),
                home.join("go/bin"),
                home.join(".local/bin"),
                home.join(".config/Code/User"),
                home.join(".config/Cursor/User"),
                home.join(".config/Claude/config"),
                home.join(".config/JetBrains/IntelliJIdea2026.1"),
                home.join(".cargo/bin"),
                home.join(".npm/_logs"),
                home.join("snap/code/current"),
                home.join("snap/firefox/common/.mozilla/firefox"),
                home.join(".mozilla/firefox"),
                home.join(".config/google-chrome/Default"),
                home.join(".var/app/com.google.Chrome/config"),
            ],
        );
    }

    #[test]
    fn macos_cache_rules_pass_the_guard_and_spare_what_must_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::paths::canonical(tmp.path()).unwrap().join("home");
        let caches = home.join("Library/Caches");
        check_rules_spare(
            "macos",
            &BaseDirs::rooted_at(&home),
            &[
                caches.join("JetBrains/IntelliJIdea2026.1/LocalHistory"),
                caches.join("Google/AndroidStudio2026.1/LocalHistory"),
                home.join("Library/Application Support/Google/Chrome/Default"),
                home.join("Library/Application Support/Slack/Local Storage"),
                home.join("Library/Application Support/Linear/IndexedDB"),
                caches.join("Homebrew/api"),
                home.join("Library/pnpm/global"),
                caches.join("pypoetry/virtualenvs"),
                caches.join("deno/location_data"),
                home.join(".bun/bin"),
                home.join("Library/Application Support/Kiro/User"),
                home.join("Library/Application Support/Code/User"),
                home.join("Library/Application Support/Claude/config"),
            ],
        );
    }

    #[test]
    fn only_a_rule_that_just_measures_can_name_any_path() {
        let set = |path: &str, extra: &str| {
            let toml =
                format!("[[cache]]\nid='c'\nname='c'\npaths=['{path}']\nrisk='review'\n{extra}\n");
            RuleSet::parse(&toml, "t").unwrap().validate()
        };
        for path in ["/var/log/journal", "C:/Windows.old"] {
            assert!(set(path, "report_only=true").is_ok(), "{path}");
            assert!(set(path, "").is_err(), "{path}");
        }
        for path in ["/", "C:/", "/var/../etc", "var/log", "/*/x"] {
            assert!(set(path, "report_only=true").is_err(), "{path}");
        }
        let t = tempfile::tempdir().unwrap();
        let dir = crate::paths::canonical(t.path()).unwrap();
        let template = dir.to_str().unwrap().replace('\\', "/");
        let mut base = BaseDirs::rooted_at(&dir);
        assert!(base.resolve(&template).is_empty(), "not in tests");
        base.whole_disk = true;
        assert_eq!(base.resolve(&template), [dir]);
    }

    #[test]
    fn skips_by_prefix() {
        let r = RuleSet::builtin();
        let skipped = |name: &str| r.should_skip(&Path::new("/nonexistent").join(name), name);
        assert!(skipped(".Trash-1000"));
        assert!(!skipped("Trash-can-app"));
    }

    #[test]
    fn cache_resolve_lists_a_folder_once() {
        let tmp = tempfile::tempdir().unwrap();
        let base = BaseDirs::rooted_at(tmp.path());
        std::fs::create_dir_all(tmp.path().join("Library/Caches/Yarn")).unwrap();
        let rule = RuleSet::parse(
            "[[cache]]\nid='y'\nname='y'\npaths=['{cache}/Yarn','{cache}/yarn','{cache}/Yarn']\nrisk='safe'\n",
            "t",
        )
        .unwrap();
        assert_eq!(rule.caches[0].resolve(&base).len(), 1);
    }

    #[test]
    fn config_token_is_accepted_but_not_on_its_own() {
        for (p, ok) in [
            ("{config}/Code/Cache", true),
            ("{config}/", false),
            ("{config}", false),
            ("{config}/a\\\\..\\\\..\\\\b", false),
        ] {
            let toml = format!("[[cache]]\nid='c'\nname='c'\npaths=[\"{p}\"]\nrisk='safe'\n");
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert_eq!(set.validate().is_ok(), ok, "{p}");
        }
    }
}
