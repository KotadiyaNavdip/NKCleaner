//! Cleanup rules. Rules are data (TOML): built-in packs are embedded in the
//! binary, and users can add their own files to extend or override them.

use crate::model::Risk;
use crate::paths::{canonical_or_same, current_os, BaseDirs};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const BUILTIN_PROJECTS: &str = include_str!("../rules/projects.toml");
const BUILTIN_CACHES: &str = include_str!("../rules/caches.toml");
const BUILTIN_AI_TOOLS: &str = include_str!("../rules/ai_tools.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Artifact {
    /// Path relative to the project root. May contain `/` (e.g. `ios/Pods`).
    pub target: String,
    pub label: String,
    pub risk: Risk,
    #[serde(default)]
    pub regen: Option<String>,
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

#[derive(Debug, Clone, Deserialize)]
pub struct CacheRule {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub os: Vec<String>,
    pub paths: Vec<String>,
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
            .flat_map(|t| base.resolve(t))
            .filter(|p| seen.insert(canonical_or_same(p)))
            .collect()
    }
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
            }
        }
        for c in &self.caches {
            for t in &c.paths {
                check_template(&c.id, t)?;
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
/// `{config}`, name a folder below that base, and use at most one `*`, in its last component.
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
    let rest = t.split_once('/').map(|x| x.1).unwrap_or("");
    if rest.split(['/', '\\']).any(|s| s == ".." || s == ".") || rest.trim_matches('/').is_empty() {
        return Err(bad(format!("path {t:?} must name a folder below its base")));
    }
    if rest.matches('*').count() > 1 || rest.rsplit('/').skip(1).any(|s| s.contains('*')) {
        return Err(bad(format!(
            "path {t:?}: only one * in the last component is allowed"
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
        for t in ["../x", "/abs", "a/../b", ".", ""] {
            let toml = format!(
                "[[project]]\nid='x'\nname='x'\nmarkers=['m']\n[[project.artifact]]\ntarget={t:?}\nlabel='l'\nrisk='safe'\n"
            );
            let set = RuleSet::parse(&toml, "t").unwrap();
            assert!(set.validate().is_err(), "target {t:?} should be rejected");
        }
    }

    #[test]
    fn rejects_unanchored_or_root_cache_paths() {
        for p in ["/Library/Caches", "~", "~/", "~/../x", "{cache}/a/*/b"] {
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
    fn rejects_unknown_tool_and_bad_tool_paths() {
        let unknown = "[[cache]]\nid='c'\nname='c'\ntool='nope'\npaths=['~/x']\nrisk='safe'\n";
        assert!(RuleSet::parse(unknown, "t").unwrap().validate().is_err());
        for p in ["/abs", "~", "~/../x", "{local}/a/*/b"] {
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
            for t in &c.paths {
                std::fs::create_dir_all(base.expand(&t.replace('*', "2026.1"))).unwrap();
            }
        }
        let guard = crate::guard::Guard::new(&base.home);
        for c in &on_os {
            let found = c.resolve(base);
            assert!(!found.is_empty(), "{} resolves to nothing", c.id);
            for p in found {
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
                local.join("Programs/Antigravity"),
                local.join("Antigravity IDE/bin"),
                local.join("pnpm/global"),
                home.join("scoop/apps/git"),
                home.join("AppData/Roaming/Code/User"),
                home.join("AppData/Roaming/Claude/config"),
                local.join("Packages/Claude_x/LocalCache"),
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
                home.join(".local/bin"),
                home.join(".config/Code/User"),
                home.join(".config/Cursor/User"),
                home.join(".config/Claude/config"),
                home.join(".config/JetBrains/IntelliJIdea2026.1"),
                home.join(".cargo/bin"),
                home.join(".npm/_logs"),
                home.join("snap/code/current"),
            ],
        );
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
