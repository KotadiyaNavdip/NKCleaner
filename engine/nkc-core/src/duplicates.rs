//! Find files with the same contents in a measured folder, and move the copies
//! the user picks to the Trash.
//!
//! Only the user's own files count. Projects, hidden folders and app data hold
//! copies for a reason, and a copy there can go away with the next cleanup, so
//! it must never be the one that is left.
//!
//! One copy of each file always stays. That is checked again right before
//! anything is moved.

use crate::clean::{AuditLog, CleanItem, CleanMode, Outcome};
use crate::explore::{SeenFile, Tree, RULE_ID};
use crate::guard::Guard;
use crate::rules::RuleSet;
use crate::size::{file_key, is_in_cloud, private_bytes, InodeKey};
use rayon::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

/// Groups that could free less are left out.
const MIN_GAIN: u64 = 1_000_000;
/// Read from both ends of a file, to rule out most files without reading them.
const SAMPLE: u64 = 64 * 1024;
const BLOCK: usize = 1024 * 1024;
/// Progress is told about once in this many bytes.
const STEP: u64 = 64 * 1024 * 1024;

/// Folders in the home folder that belong to apps and tools.
const APP_DATA: &[&str] = &[
    "Library",
    "AppData",
    "Applications",
    "snap",
    "scoop",
    "go/pkg",
];

/// Folders that one app treats as a single document or library.
const ONE_ITEM: &[&str] = &[
    "aplibrary",
    "band",
    "bundle",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "key",
    "logicx",
    "lrdata",
    "numbers",
    "pages",
    "pvm",
    "rtfd",
    "sparsebundle",
    "utm",
    "vmwarevm",
];

/// Of game stores and backups.
const MANAGED: &[&str] = &["steamapps", "Backups.backupdb"];

/// These mark a folder as a project, besides what the rules look for.
const PROJECT_MARKS: &[&str] = &[".git", ".hg", ".svn", "pyvenv.cfg", "conda-meta"];

type Hash = [u8; 32];

#[derive(Debug, Clone, Serialize)]
pub struct Copy {
    pub path: PathBuf,
    pub modified: Option<i64>,
    /// Space that comes back without it.
    pub frees: u64,
    /// Why it can't be moved to the Trash, if so.
    pub locked: Option<String>,
}

/// Files with the same contents.
#[derive(Debug, Clone, Serialize)]
pub struct Group {
    /// Length of each file.
    pub len: u64,
    /// The most that can be freed while one copy stays.
    pub gain: u64,
    pub copies: Vec<Copy>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    /// Bytes compared so far, out of `total`. That is 0 until it is known.
    pub done: u64,
    pub total: u64,
}

/// The files of a measured folder that may have a copy.
#[derive(Debug)]
pub struct Suspects(Vec<Vec<SeenFile>>);

/// What was found. Only these files can be removed through [`Found::trash`].
#[derive(Debug, Default)]
pub struct Found(Vec<Vec<SeenFile>>);

impl Suspects {
    /// Files of the same length. Reads no files, so it is quick.
    pub fn of(tree: &Tree) -> Self {
        let mut by_len: HashMap<u64, Vec<SeenFile>> = HashMap::new();
        for f in tree.files_seen() {
            by_len.entry(f.len).or_default().push(f);
        }
        by_len.retain(|_, files| files.len() > 1);
        Self(by_len.into_values().collect())
    }

    /// Compare them. `None` if cancelled.
    pub fn compare(
        self,
        rules: &RuleSet,
        guard: &Guard,
        cancel: &AtomicBool,
        emit: &(dyn Fn(Progress) + Sync),
    ) -> Option<Found> {
        emit(Progress::default());
        let mut places = Places {
            rules,
            guard,
            known: HashMap::new(),
        };
        let mut groups = Vec::new();
        for mut files in self.0 {
            if cancel.load(Relaxed) {
                return None;
            }
            files.retain(|f| places.is_own_file(&f.path));
            if is_worth_it(&files, guard) {
                groups.push(files);
            }
        }
        let groups = split(groups, cancel, &|f| sample(f));
        let groups: Vec<_> = groups
            .into_iter()
            .filter(|g| is_worth_it(g, guard))
            .collect();
        let total = groups.iter().flatten().map(|f| f.len).sum();
        let done = AtomicU64::new(0);
        let read = |n: u64| {
            let before = done.fetch_add(n, Relaxed);
            let done = before + n;
            if done / STEP != before / STEP || done == total {
                emit(Progress { done, total });
            }
        };
        let groups = split(groups, cancel, &|f| whole(f, cancel, &read));
        if cancel.load(Relaxed) {
            return None;
        }
        Some(Found(groups))
    }
}

impl Found {
    /// The groups that still have something to remove, most to gain first.
    pub fn groups(&self, tree: &Tree, guard: &Guard) -> Vec<Group> {
        let mut out: Vec<Group> = self
            .0
            .iter()
            .filter_map(|files| group(files, tree, guard))
            .collect();
        out.sort_by(|a, b| {
            let first = |g: &Group| g.copies[0].path.clone();
            b.gain.cmp(&a.gain).then_with(|| first(a).cmp(&first(b)))
        });
        out
    }

    /// Move copies to the Trash. Each needs another copy that is not in `paths`
    /// and did not change since it was compared.
    pub fn trash(
        &self,
        paths: &[PathBuf],
        tree: &mut Tree,
        guard: &Guard,
        log: &mut AuditLog,
    ) -> Vec<CleanItem> {
        let mut out = Vec::new();
        for path in paths {
            match self.check(path, paths) {
                Ok(()) => out.push(tree.trash(path, guard, log)),
                Err(why) => {
                    let item = CleanItem {
                        path: path.clone(),
                        rule_id: RULE_ID.into(),
                        bytes: 0,
                        outcome: Outcome::Skipped(why.into()),
                    };
                    log.record(CleanMode::Trash, &item);
                    out.push(item);
                }
            }
        }
        out
    }

    /// Is another copy left without this one?
    fn check(&self, path: &Path, leaving: &[PathBuf]) -> Result<(), &'static str> {
        let group = self
            .0
            .iter()
            .find(|g| g.iter().any(|f| f.path == path))
            .ok_or("it was not found as a copy")?;
        let this = group.iter().find(|f| f.path == path);
        let Some((_, this)) = this.and_then(open_unchanged) else {
            return Err("it changed since it was compared; look for duplicates again");
        };
        let stays = |f: &&SeenFile| {
            !leaving.contains(&f.path) && open_unchanged(f).is_some_and(|(_, key)| key != this)
        };
        match group.iter().find(stays) {
            Some(_) => Ok(()),
            None => Err("no other copy of it would be left"),
        }
    }
}

fn group(files: &[SeenFile], tree: &Tree, guard: &Guard) -> Option<Group> {
    let mut copies: Vec<Copy> = files
        .iter()
        .filter(|f| tree.contains(&f.path) && f.path.exists())
        .map(|f| Copy {
            path: f.path.clone(),
            modified: f.modified,
            frees: private_bytes(&f.path).map_or(f.bytes, |p| p.min(f.bytes)),
            locked: tree.check(&f.path, guard).err(),
        })
        .collect();
    copies.sort_by(|a, b| a.path.cmp(&b.path));
    let gain = gain(&copies);
    (copies.len() > 1 && gain >= MIN_GAIN).then(|| Group {
        len: files[0].len,
        gain,
        copies,
    })
}

/// The most that can go while one copy stays.
fn gain(copies: &[Copy]) -> u64 {
    let free = || {
        copies
            .iter()
            .filter(|c| c.locked.is_none())
            .map(|c| c.frees)
    };
    // A copy that can't be removed stays anyway.
    let stays = match copies.iter().any(|c| c.locked.is_some()) {
        true => 0,
        false => free().min().unwrap_or(0),
    };
    free().sum::<u64>() - stays
}

fn is_worth_it(files: &[SeenFile], guard: &Guard) -> bool {
    files.len() > 1 && files.iter().any(|f| guard.check_any(&f.path).is_ok())
}

/// Tells the user's own files from those of projects and apps.
struct Places<'a> {
    rules: &'a RuleSet,
    guard: &'a Guard,
    /// Folders already looked at.
    known: HashMap<PathBuf, bool>,
}

impl Places<'_> {
    fn is_own_file(&mut self, file: &Path) -> bool {
        if file.file_name().is_some_and(is_hidden) {
            return false;
        }
        // Outside the home folder, what can't be removed belongs to the system.
        (file.starts_with(self.guard.home()) || self.guard.check_any(file).is_ok())
            && file.parent().is_some_and(|dir| self.is_own_folder(dir))
    }

    fn is_own_folder(&mut self, dir: &Path) -> bool {
        if dir == self.guard.home() {
            return true;
        }
        if let Some(known) = self.known.get(dir) {
            return *known;
        }
        let own = dir.parent().is_none_or(|p| self.is_own_folder(p)) && !self.is_managed(dir);
        self.known.insert(dir.to_path_buf(), own);
        own
    }

    /// Hidden, a project, or part of an app.
    fn is_managed(&self, dir: &Path) -> bool {
        let Some(name) = dir.file_name() else {
            return false;
        };
        let is =
            |list: &[&str], s: &std::ffi::OsStr| list.iter().any(|x| s.eq_ignore_ascii_case(x));
        if is_hidden(name)
            || is(MANAGED, name)
            || dir.extension().is_some_and(|e| is(ONE_ITEM, e))
            || APP_DATA.iter().any(|a| dir == self.guard.home().join(a))
        {
            return true;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return true;
        };
        let names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        // One stray `package.json` does not make Downloads a project.
        let by_rule = || self.rules.projects.iter().any(|p| p.matches(dir, &names));
        PROJECT_MARKS.iter().any(|m| names.iter().any(|n| n == m))
            || (!self.guard.is_standard_folder(dir) && by_rule())
    }
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().first() == Some(&b'.')
}

/// Split each group into groups with the same hash. Files that could not be
/// read, or have no equal, are dropped.
fn split(
    groups: Vec<Vec<SeenFile>>,
    cancel: &AtomicBool,
    hash: &(dyn Fn(&SeenFile) -> Option<(Hash, InodeKey)> + Sync),
) -> Vec<Vec<SeenFile>> {
    groups
        .into_par_iter()
        .flat_map(|files| {
            let hashes: Vec<_> = files
                .par_iter()
                .map(|f| match cancel.load(Relaxed) {
                    true => None,
                    false => hash(f),
                })
                .collect();
            let mut by_hash: HashMap<Hash, Vec<SeenFile>> = HashMap::new();
            // One file reached in two ways, such as a folder mounted twice, is
            // not two copies.
            let mut seen = HashSet::new();
            for (f, h) in files.into_iter().zip(hashes) {
                if let Some((h, key)) = h {
                    if seen.insert(key) {
                        by_hash.entry(h).or_default().push(f);
                    }
                }
            }
            by_hash.retain(|_, files| files.len() > 1);
            by_hash.into_values().collect::<Vec<_>>()
        })
        .collect()
}

/// Open a file that still looks as it did when it was measured, unless that
/// would download it.
fn open_unchanged(f: &SeenFile) -> Option<(File, InodeKey)> {
    let md = std::fs::symlink_metadata(&f.path).ok()?;
    if !f.is_same(&md) || is_in_cloud(&md) {
        return None;
    }
    let file = File::open(&f.path).ok()?;
    let key = file_key(&file)?;
    f.is_same(&file.metadata().ok()?).then_some((file, key))
}

/// A hash of both ends of a file.
fn sample(f: &SeenFile) -> Option<(Hash, InodeKey)> {
    let (mut file, key) = open_unchanged(f)?;
    let mut hash = Sha256::new();
    let mut buf = Vec::new();
    for start in [0, f.len.saturating_sub(SAMPLE)] {
        buf.clear();
        file.seek(SeekFrom::Start(start)).ok()?;
        (&mut file).take(SAMPLE).read_to_end(&mut buf).ok()?;
        hash.update(&buf);
    }
    Some((hash.finalize().into(), key))
}

/// A hash of a whole file. Calls `read` with the bytes of each step.
fn whole(f: &SeenFile, cancel: &AtomicBool, read: &dyn Fn(u64)) -> Option<(Hash, InodeKey)> {
    let (mut file, key) = open_unchanged(f)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; BLOCK];
    let mut len = 0;
    loop {
        if cancel.load(Relaxed) {
            return None;
        }
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        hash.update(&buf[..n]);
        len += n as u64;
        read(n as u64);
    }
    // Something may have written to it meanwhile.
    (len == f.len && f.is_same(&file.metadata().ok()?)).then(|| (hash.finalize().into(), key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explore::ExploreOptions;
    use crate::paths::canonical;
    use std::fs;

    /// 2 MB that differ in their middle by `middle`.
    fn write(p: &Path, middle: u8) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut data = vec![7u8; 2_000_000];
        data[1_000_000] = middle;
        fs::write(p, data).unwrap();
    }

    fn home() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap().join("home");
        fs::create_dir(&d).unwrap();
        (t, d)
    }

    fn measure(d: &Path) -> Tree {
        let opts = ExploreOptions {
            skip_private: false,
            ..ExploreOptions::new(d)
        };
        Tree::scan(d, &opts, &AtomicBool::new(false), &|_| {})
            .unwrap()
            .unwrap()
    }

    fn find(tree: &Tree, guard: &Guard) -> Found {
        Suspects::of(tree)
            .compare(&RuleSet::builtin(), guard, &AtomicBool::new(false), &|_| {})
            .unwrap()
    }

    fn paths(g: &Group, d: &Path) -> Vec<String> {
        g.copies
            .iter()
            .map(|c| {
                let p = c.path.strip_prefix(d).unwrap();
                p.to_string_lossy().replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn finds_equal_files_only() {
        let (_t, d) = home();
        write(&d.join("Documents/a.bin"), 1);
        write(&d.join("Downloads/a (1).bin"), 1);
        write(&d.join("Pictures/other.bin"), 2); // same length and ends
        fs::write(d.join("short"), vec![7u8; 1_500_000]).unwrap();
        fs::hard_link(d.join("short"), d.join("short too")).unwrap();
        let tree = measure(&d);
        let guard = Guard::new(&d);
        let groups = find(&tree, &guard).groups(&tree, &guard);
        assert_eq!(groups.len(), 1);
        assert_eq!(
            paths(&groups[0], &d),
            ["Documents/a.bin", "Downloads/a (1).bin"]
        );
        assert_eq!(groups[0].len, 2_000_000);
        assert!((2_000_000..3_000_000).contains(&groups[0].gain));
    }

    #[test]
    fn leaves_out_projects_and_app_data() {
        let (_t, d) = home();
        write(&d.join("Downloads/a"), 1);
        for p in [
            ".cache/x/a",
            ".hidden",
            "Library/Foo/a",
            "AppData/Local/a",
            "code/app/assets/a",
            "code/repo/a",
            "Movies/Film.fcpbundle/a",
        ] {
            write(&d.join(p), 1);
        }
        fs::write(d.join("code/app/package.json"), "{}").unwrap();
        fs::create_dir(d.join("code/repo/.git")).unwrap();
        let guard = Guard::new(&d);
        let tree = measure(&d);
        assert!(find(&tree, &guard).groups(&tree, &guard).is_empty());

        // A stray file does not make Downloads a project.
        fs::write(d.join("Downloads/package.json"), "{}").unwrap();
        write(&d.join("Documents/a"), 1);
        let tree = measure(&d);
        let groups = find(&tree, &guard).groups(&tree, &guard);
        assert_eq!(groups.len(), 1);
        assert_eq!(paths(&groups[0], &d), ["Documents/a", "Downloads/a"]);
    }

    #[test]
    fn a_protected_copy_can_only_stay() {
        let (_t, d) = home();
        write(&d.join("keep/a"), 1);
        write(&d.join("Downloads/a"), 1);
        let tree = measure(&d);
        let guard = Guard::new(&d).with_protected(&[d.join("keep")]);
        let groups = find(&tree, &guard).groups(&tree, &guard);
        let locked: Vec<bool> = groups[0]
            .copies
            .iter()
            .map(|c| c.locked.is_some())
            .collect();
        assert_eq!(locked, [false, true]);
        assert!(groups[0].gain >= 2_000_000);

        let all = guard.with_protected(&[d.join("keep"), d.join("Downloads")]);
        assert!(find(&tree, &all).groups(&tree, &all).is_empty());
    }

    #[test]
    fn one_unchanged_copy_must_stay() {
        let (_t, d) = home();
        let [a, b, c] = ["x/a", "x/b", "x/c"].map(|p| d.join(p));
        for p in [&a, &b, &c] {
            write(p, 1);
        }
        write(&d.join("x/other"), 2);
        let tree = measure(&d);
        let found = find(&tree, &Guard::new(&d));
        let all = [a.clone(), b.clone(), c.clone()];
        found.check(&a, &all[..1]).unwrap();
        found.check(&a, &all[..2]).unwrap();
        assert!(found.check(&a, &all).is_err());
        assert!(found.check(&d.join("x/other"), &[]).is_err());

        // The one that would stay changed, or is gone.
        fs::write(&c, "changed").unwrap();
        assert!(found.check(&a, &all[..2]).is_err());
        found.check(&a, &all[..1]).unwrap();
        fs::remove_file(&b).unwrap();
        assert!(found.check(&a, &all[..1]).is_err());
        // It became another name of the same file.
        fs::hard_link(&a, &b).unwrap();
        assert!(found.check(&a, &all[..1]).is_err());
    }

    #[test]
    fn refused_copies_are_not_moved() {
        let (_t, d) = home();
        let all = ["x/a", "x/b"].map(|p| d.join(p));
        for p in &all {
            write(p, 1);
        }
        let mut tree = measure(&d);
        let guard = Guard::new(&d);
        let found = find(&tree, &guard);
        let items = found.trash(&all, &mut tree, &guard, &mut AuditLog::open(None));
        assert!(items
            .iter()
            .all(|i| matches!(i.outcome, Outcome::Skipped(_))));
        assert!(all.iter().all(|p| p.exists()));
        assert_eq!(found.groups(&tree, &guard).len(), 1);
    }

    #[test]
    fn stops_when_cancelled() {
        let (_t, d) = home();
        write(&d.join("x/a"), 1);
        write(&d.join("x/b"), 1);
        let found = Suspects::of(&measure(&d)).compare(
            &RuleSet::builtin(),
            &Guard::new(&d),
            &AtomicBool::new(true),
            &|_| {},
        );
        assert!(found.is_none());
    }

    #[test]
    fn counts_what_comes_back() {
        let copy = |frees, locked: bool| Copy {
            path: PathBuf::new(),
            modified: None,
            frees,
            locked: locked.then(String::new),
        };
        assert_eq!(gain(&[copy(5, false), copy(5, false)]), 5);
        assert_eq!(gain(&[copy(5, false), copy(5, true)]), 5);
        // Two that share their space, and a full copy.
        let shared = [copy(0, false), copy(0, false), copy(5, false)];
        assert_eq!(gain(&shared), 5);
        assert_eq!(gain(&shared[..2]), 0);
    }

    /// Finder makes copies this way, and so does `fs::copy`.
    #[test]
    #[cfg(target_os = "macos")]
    fn leaves_out_copies_that_share_their_space() {
        let (_t, d) = home();
        write(&d.join("x/a"), 1);
        assert!(private_bytes(&d.join("x/a")).unwrap() >= 2_000_000);
        fs::copy(d.join("x/a"), d.join("x/b")).unwrap();
        assert_eq!(private_bytes(&d.join("x/b")), Some(0));
        let tree = measure(&d);
        let guard = Guard::new(&d);
        let found = find(&tree, &guard);
        assert_eq!(found.0.len(), 1);
        assert!(found.groups(&tree, &guard).is_empty());
    }
}
