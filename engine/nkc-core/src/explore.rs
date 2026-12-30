//! See what takes up space in any folder, and move things from it to the Trash.
//!
//! One walk builds a tree in memory, so opening a folder afterwards is instant.
//! Unlike everything else the engine removes, these are the user's own files
//! and no rule vouches for them. So only the Trash is possible, only for paths
//! the walk found, and only where the [`Guard`] allows it.

use crate::clean::{move_to_trash, AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::Guard;
use crate::paths::{canonical, unix_secs};
use crate::size::{device, device_of, dir_bytes, file_usage, InodeKey};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BinaryHeap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// `rule_id` of these items in the cleanup log.
pub const RULE_ID: &str = "disk";

/// Smaller files and folders are only counted, not listed.
const LISTED_FROM: u64 = 1_000_000;

/// Folders that the system shows as one item.
const PACKAGES: &[&str] = &[
    "app",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "xcarchive",
];

/// macOS asks the user about each of these unless the app has Full Disk
/// Access. In the home folder.
const ASKS_FIRST: &[&str] = &[
    "Library/Containers",
    "Library/Group Containers",
    "Library/Daemon Containers",
    "Library/Mobile Documents",
    "Library/CloudStorage",
    "Library/Calendars",
    "Library/Reminders",
    "Library/Application Support/AddressBook",
];
const ASKS_FIRST_PACKAGES: &[&str] = &["photoslibrary", "musiclibrary", "tvlibrary"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Folder,
    /// A folder that acts as one item, such as an app.
    Package,
    File,
}

#[derive(Debug, Clone)]
pub struct ExploreOptions {
    /// Leave out folders that would each bring up a permission question. They
    /// are reported as not measured.
    pub skip_private: bool,
    pub home: PathBuf,
    /// Smallest file or folder to list.
    pub listed_from: u64,
}

impl ExploreOptions {
    pub fn new(home: &Path) -> Self {
        Self {
            skip_private: !crate::paths::has_full_disk_access(),
            home: canonical(home).unwrap_or_else(|_| home.to_path_buf()),
            listed_from: LISTED_FROM,
        }
    }

    fn is_private(&self, p: &Path) -> bool {
        self.skip_private
            && (ASKS_FIRST.iter().any(|a| p.starts_with(self.home.join(a)))
                || has_extension(p, ASKS_FIRST_PACKAGES))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ExploreProgress {
    pub files: u64,
    pub bytes: u64,
}

/// A file or folder as shown to the user.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: EntryKind,
    /// Space used on disk. A file with several names (hard links) counts once.
    pub bytes: u64,
    pub files: u64,
    /// For files, when it was last changed.
    pub modified: Option<i64>,
    /// False if it could not be opened. Its size is then unknown, not zero.
    pub measured: bool,
    /// Something inside could not be measured, so it is larger than `bytes`.
    pub partial: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
    pub partial: bool,
    /// Largest first.
    pub entries: Vec<Entry>,
    /// Files and folders too small to list.
    pub small_count: u64,
    pub small_bytes: u64,
}

#[derive(Debug)]
struct Node {
    name: OsString,
    kind: EntryKind,
    bytes: u64,
    files: u64,
    /// Length of a file. With `modified`, tells if it is still the same.
    len: u64,
    modified: Option<i64>,
    measured: bool,
    partial: bool,
    children: Vec<Node>,
    small_count: u64,
    small_bytes: u64,
}

impl Node {
    fn folder(name: OsString, kind: EntryKind) -> Self {
        Self {
            name,
            kind,
            bytes: 0,
            files: 0,
            len: 0,
            modified: None,
            measured: true,
            partial: false,
            children: Vec::new(),
            small_count: 0,
            small_bytes: 0,
        }
    }

    fn add(&mut self, child: Node, listed_from: u64) {
        self.bytes += child.bytes;
        self.files += child.files;
        self.partial |= child.partial || !child.measured;
        if child.bytes >= listed_from || child.partial || !child.measured {
            self.children.push(child);
        } else {
            self.small_count += 1;
            self.small_bytes += child.bytes;
        }
    }

    fn entry(&self, path: PathBuf) -> Entry {
        Entry {
            path,
            kind: self.kind,
            bytes: self.bytes,
            files: self.files,
            modified: self.modified,
            measured: self.measured,
            partial: self.partial,
        }
    }
}

struct Walk<'a> {
    opts: &'a ExploreOptions,
    /// File systems to stay on.
    devices: Vec<u64>,
    /// Reached another way, or not files at all.
    skip: Vec<PathBuf>,
    /// Where other disks are mounted. They are not entered, but pointed out:
    /// on Linux the home folder is often one.
    other_disks: Vec<PathBuf>,
    cancel: &'a AtomicBool,
    emit: &'a (dyn Fn(ExploreProgress) + Sync),
    files: AtomicU64,
    bytes: AtomicU64,
    folders: AtomicU64,
    /// Files with more than one name that are already counted.
    linked: Mutex<HashSet<InodeKey>>,
}

impl Walk<'_> {
    fn folder(&self, dir: &Path, mut node: Node) -> Node {
        if self.cancel.load(Relaxed) {
            return node;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            node.measured = false;
            return node;
        };
        let mut folders = Vec::new();
        for e in rd.flatten() {
            // Neither follows symbolic links.
            let (Ok(ft), Ok(md)) = (e.file_type(), e.metadata()) else {
                continue;
            };
            let path = e.path();
            if ft.is_dir() {
                let elsewhere = device_of(&md).is_some_and(|d| !self.devices.contains(&d));
                if self.other_disks.contains(&path) {
                    let mut disk = Node::folder(e.file_name(), EntryKind::Folder);
                    disk.measured = false;
                    node.add(disk, self.opts.listed_from);
                    continue;
                }
                if elsewhere || self.skip.contains(&path) {
                    continue;
                }
                let kind = if has_extension(&path, PACKAGES) {
                    EntryKind::Package
                } else {
                    EntryKind::Folder
                };
                folders.push((path, Node::folder(e.file_name(), kind), md));
                continue;
            }
            let usage = file_usage(&e, &md);
            let counted_already = matches!(usage.link, Some((key, links))
                if links > 1 && !self.linked.lock().unwrap().insert(key));
            let bytes = if counted_already { 0 } else { usage.physical };
            self.files.fetch_add(1, Relaxed);
            self.bytes.fetch_add(bytes, Relaxed);
            node.add(
                Node {
                    bytes,
                    files: 1,
                    len: md.len(),
                    modified: md.modified().ok().and_then(unix_secs),
                    ..Node::folder(e.file_name(), EntryKind::File)
                },
                self.opts.listed_from,
            );
        }
        if self.folders.fetch_add(1, Relaxed).is_multiple_of(512) {
            (self.emit)(self.progress());
        }
        let done: Vec<Node> = folders
            .into_par_iter()
            .map(|(path, mut child, md)| {
                if self.opts.is_private(&path) {
                    child.measured = false;
                } else if !is_only_in_cloud(&md) {
                    child = self.folder(&path, child);
                }
                child.bytes += dir_bytes(&md);
                if child.kind == EntryKind::Package {
                    child.children = Vec::new();
                }
                child
            })
            .collect();
        for child in done {
            node.add(child, self.opts.listed_from);
        }
        node.children
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        node
    }

    fn progress(&self) -> ExploreProgress {
        ExploreProgress {
            files: self.files.load(Relaxed),
            bytes: self.bytes.load(Relaxed),
        }
    }
}

/// A listed file, and how it looked when it was measured.
#[derive(Debug, Clone)]
pub(crate) struct SeenFile {
    pub path: PathBuf,
    pub bytes: u64,
    pub len: u64,
    pub modified: Option<i64>,
}

impl SeenFile {
    /// Is it still a file of the same length and date?
    pub fn is_same(&self, md: &std::fs::Metadata) -> bool {
        md.is_file()
            && md.len() == self.len
            && md.modified().ok().and_then(unix_secs) == self.modified
    }
}

/// Everything in one folder, by size.
#[derive(Debug)]
pub struct Tree {
    root: PathBuf,
    top: Node,
}

impl Tree {
    /// Measure `root`. `Ok(None)` if cancelled. Does not follow symbolic links
    /// or enter other file systems.
    pub fn scan(
        root: &Path,
        opts: &ExploreOptions,
        cancel: &AtomicBool,
        emit: &(dyn Fn(ExploreProgress) + Sync),
    ) -> Result<Option<Tree>, String> {
        let root = canonical(root).map_err(|e| format!("cannot open {}: {e}", root.display()))?;
        if !root.is_dir() {
            return Err(format!("{} is not a folder", root.display()));
        }
        let mut devices: Vec<u64> = device(&root).into_iter().collect();
        let mut skip = Vec::new();
        if cfg!(target_os = "macos") && root == Path::new("/") {
            // The user's files are on a second volume that macOS shows as part
            // of `/`. Count it there, not again where it is mounted.
            devices.extend(device(Path::new("/System/Volumes/Data")));
            skip.push(PathBuf::from("/System/Volumes"));
        }
        let other_disks = if cfg!(target_os = "linux") {
            crate::volumes_mounted_in(&root)
        } else {
            Vec::new()
        };
        let walk = Walk {
            opts,
            devices,
            skip,
            other_disks,
            cancel,
            emit,
            files: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            folders: AtomicU64::new(0),
            linked: Mutex::default(),
        };
        let top = walk.folder(
            &root,
            Node::folder(root.clone().into_os_string(), EntryKind::Folder),
        );
        if cancel.load(Relaxed) {
            return Ok(None);
        }
        if !top.measured {
            return Err(format!("not allowed to open {}", root.display()));
        }
        emit(walk.progress());
        Ok(Some(Tree { root, top }))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bytes(&self) -> u64 {
        self.top.bytes
    }

    pub fn files(&self) -> u64 {
        self.top.files
    }

    /// Names from the root down to `path`. `None` if it is not inside.
    fn names<'p>(&self, path: &'p Path) -> Option<Vec<&'p std::ffi::OsStr>> {
        path.strip_prefix(&self.root)
            .ok()?
            .components()
            .map(|c| match c {
                Component::Normal(n) => Some(n),
                _ => None,
            })
            .collect()
    }

    fn find(&self, path: &Path) -> Option<&Node> {
        let mut node = &self.top;
        for name in self.names(path)? {
            node = node.children.iter().find(|c| c.name == name)?;
        }
        Some(node)
    }

    /// What is in one folder of the tree.
    pub fn folder(&self, path: &Path) -> Option<Folder> {
        let node = self.find(path)?;
        (node.kind == EntryKind::Folder && node.measured).then(|| Folder {
            path: path.to_path_buf(),
            bytes: node.bytes,
            files: node.files,
            partial: node.partial,
            entries: node
                .children
                .iter()
                .map(|c| c.entry(path.join(&c.name)))
                .collect(),
            small_count: node.small_count,
            small_bytes: node.small_bytes,
        })
    }

    /// Calls `f` for every listed file and package in the tree.
    fn each_item(&self, f: &mut dyn FnMut(&Node, PathBuf)) {
        fn visit(node: &Node, path: &Path, f: &mut dyn FnMut(&Node, PathBuf)) {
            for c in &node.children {
                let p = path.join(&c.name);
                match c.kind {
                    EntryKind::Folder => visit(c, &p, f),
                    _ => f(c, p),
                }
            }
        }
        visit(&self.top, &self.root, f);
    }

    /// Every listed file. Not those inside packages.
    pub(crate) fn files_seen(&self) -> Vec<SeenFile> {
        let mut out = Vec::new();
        self.each_item(&mut |n, path| {
            if n.kind == EntryKind::File {
                out.push(SeenFile {
                    path,
                    bytes: n.bytes,
                    len: n.len,
                    modified: n.modified,
                });
            }
        });
        out
    }

    pub(crate) fn contains(&self, path: &Path) -> bool {
        self.find(path).is_some()
    }

    /// The largest files and packages anywhere in the tree, largest first.
    /// With `changed_before`, only files last changed before that time; the
    /// date of a package is not known.
    pub fn largest(&self, limit: usize, changed_before: Option<i64>) -> Vec<Entry> {
        let mut heap = BinaryHeap::new();
        self.each_item(&mut |n, path| {
            let old = changed_before.is_none_or(|t| n.modified.is_some_and(|m| m < t));
            if n.measured && old {
                heap.push(std::cmp::Reverse((n.bytes, path)));
                if heap.len() > limit {
                    heap.pop();
                }
            }
        });
        heap.into_sorted_vec()
            .into_iter()
            .filter_map(|r| Some(self.find(&r.0 .1)?.entry(r.0 .1)))
            .collect()
    }

    /// Why this can't be moved to the Trash, if so.
    pub fn check(&self, path: &Path, guard: &Guard) -> Result<(), String> {
        let node = self.find(path).ok_or("not in the measured folder")?;
        if path == self.root {
            return Err("this is the folder you measured".into());
        }
        if !node.measured {
            return Err("it could not be measured".into());
        }
        guard.check_any(path).map_err(|e| e.to_string())?;
        let md = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        let same = match node.kind {
            EntryKind::File => {
                md.is_file()
                    && md.len() == node.len
                    && md.modified().ok().and_then(unix_secs) == node.modified
            }
            _ => md.is_dir(),
        };
        if !same {
            return Err("it changed since it was measured; measure again".into());
        }
        Ok(())
    }

    /// Move one item to the Trash and take it out of the tree.
    pub fn trash(&mut self, path: &Path, guard: &Guard, log: &mut AuditLog) -> CleanItem {
        let bytes = self.find(path).map_or(0, |n| n.bytes);
        let outcome = match self.check(path, guard) {
            Err(why) => Outcome::Skipped(why),
            Ok(()) => match move_to_trash(path) {
                Ok(()) => Outcome::Trashed,
                Err(e) => Outcome::Failed(e),
            },
        };
        if outcome == Outcome::Trashed {
            self.forget(path);
        }
        let item = CleanItem {
            path: path.to_path_buf(),
            rule_id: RULE_ID.into(),
            bytes,
            outcome,
        };
        log.record(CleanMode::Trash, &item);
        item
    }

    fn forget(&mut self, path: &Path) {
        fn remove(node: &mut Node, names: &[&std::ffi::OsStr]) -> Option<(u64, u64)> {
            let (first, rest) = names.split_first()?;
            let i = node.children.iter().position(|c| c.name == *first)?;
            let (bytes, files) = if rest.is_empty() {
                let gone = node.children.remove(i);
                (gone.bytes, gone.files)
            } else {
                remove(&mut node.children[i], rest)?
            };
            node.bytes -= bytes;
            node.files -= files;
            node.children.sort_by_key(|c| std::cmp::Reverse(c.bytes));
            Some((bytes, files))
        }
        if let Some(names) = self.names(path) {
            remove(&mut self.top, &names);
        }
    }
}

fn has_extension(p: &Path, list: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Listing an iCloud folder that is not on this Mac would download the list.
#[cfg(target_os = "macos")]
pub(crate) fn is_only_in_cloud(md: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    md.st_flags() & SF_DATALESS != 0
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn is_only_in_cloud(_md: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, kb: usize) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, vec![1u8; kb * 1000]).unwrap();
    }

    fn scan(root: &Path, home: &Path, skip_private: bool) -> Tree {
        let opts = ExploreOptions {
            skip_private,
            home: canonical(home).unwrap(),
            listed_from: 50_000,
        };
        Tree::scan(root, &opts, &AtomicBool::new(false), &|_| {})
            .unwrap()
            .unwrap()
    }

    fn names(f: &Folder) -> Vec<String> {
        f.entries
            .iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn totals_match_measure_and_links_count_once() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap();
        write(&d.join("a/big"), 400);
        write(&d.join("a/deep/er/two"), 200);
        write(&d.join("b/three"), 100);
        write(&d.join("b/tiny"), 1);
        fs::hard_link(d.join("a/big"), d.join("b/same")).unwrap();
        let tree = scan(&d, &d, false);
        let m = crate::size::measure(&d, &AtomicBool::new(false));
        assert_eq!((tree.bytes(), tree.files()), (m.physical, m.files));

        let top = tree.folder(&d).unwrap();
        assert_eq!(top.entries.len(), 2);
        let sum: u64 = top.entries.iter().map(|e| e.bytes).sum();
        assert_eq!(sum + top.small_bytes, top.bytes);
        assert!(!top.partial);
        // Both names of the linked file, whichever was counted, plus `tiny`.
        let b = tree.folder(&d.join("b")).unwrap();
        assert!(names(&b).contains(&"three".to_string()));
        assert!(b.small_count >= 1);

        let largest = tree.largest(2, None);
        assert_eq!(largest.len(), 2);
        assert!(largest[0].bytes >= 400_000 && largest[1].bytes < 400_000);
        assert!(largest[1].path.ends_with("a/deep/er/two"));
    }

    #[test]
    fn largest_can_leave_out_what_changed_lately() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap();
        write(&d.join("new"), 300);
        write(&d.join("a/old"), 200);
        write(&d.join("Some.app/Contents/old"), 400);
        let year_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(366 * 86_400);
        for f in ["a/old", "Some.app/Contents/old"] {
            let f = fs::File::options().write(true).open(d.join(f)).unwrap();
            f.set_modified(year_ago).unwrap();
        }
        let tree = scan(&d, &d, false);
        assert_eq!(tree.largest(5, None).len(), 3);
        let old = tree.largest(5, Some(crate::paths::days_ago(365)));
        assert_eq!(old.len(), 1);
        assert!(old[0].path.ends_with("a/old"));
    }

    #[test]
    fn packages_are_one_item() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap();
        write(&d.join("Some.app/Contents/MacOS/Some"), 300);
        let tree = scan(&d, &d, false);
        let app = &tree.folder(&d).unwrap().entries[0];
        assert_eq!(app.kind, EntryKind::Package);
        assert!(app.bytes >= 300_000);
        assert!(tree.folder(&d.join("Some.app")).is_none());
        assert_eq!(tree.largest(5, None).len(), 1);
    }

    #[test]
    fn private_folders_are_not_measured_rather_than_empty() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap();
        write(&d.join("Library/Containers/x/data"), 300);
        write(&d.join("Pictures/P.photoslibrary/data"), 300);
        let tree = scan(&d, &d, true);
        assert!(tree.folder(&d).unwrap().partial);
        let library = tree.folder(&d.join("Library")).unwrap();
        assert!(!library.entries[0].measured);
        assert!(tree.folder(&d.join("Library/Containers")).is_none());
        assert!(!tree.folder(&d.join("Pictures")).unwrap().entries[0].measured);
        assert!(!scan(&d, &d, false).folder(&d).unwrap().partial);
    }

    #[test]
    fn refuses_what_it_did_not_measure_or_must_keep() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap().join("home");
        write(&d.join("work/data"), 300);
        write(&d.join("work/log"), 300);
        write(&d.join("Documents/mine"), 300);
        write(&d.join(".var/app/x/data"), 300);
        write(&d.join(".ssh/id"), 300);
        write(&t.path().join("outside"), 300);
        let guard = Guard::new(&d).with_protected(&[d.join("work/data")]);
        let tree = scan(&d, &d, false);
        for bad in [
            d.clone(),
            canonical(t.path()).unwrap().join("outside"),
            d.join("work/../../outside"),
            d.join("work/missing"),
            d.join("work/data"),
            d.join("work"),      // holds the folder above
            d.join("Documents"), // the user's own folder
            d.join(".ssh/id"),
            d.join(".var"), // holds app data
        ] {
            assert!(tree.check(&bad, &guard).is_err(), "{}", bad.display());
        }
        tree.check(&d.join("work/log"), &guard).unwrap();
        tree.check(&d.join("Documents/mine"), &guard).unwrap();
        write(&d.join("work/log"), 400);
        assert!(tree.check(&d.join("work/log"), &guard).is_err());
    }

    #[test]
    fn a_removed_item_leaves_the_totals() {
        let t = tempfile::tempdir().unwrap();
        let d = canonical(t.path()).unwrap();
        write(&d.join("a/x/one"), 300);
        write(&d.join("a/two"), 100);
        write(&d.join("b"), 200);
        let mut tree = scan(&d, &d, false);
        assert_eq!(names(&tree.folder(&d).unwrap()), ["a", "b"]);
        fs::remove_dir_all(d.join("a/x")).unwrap();
        tree.forget(&d.join("a/x"));
        assert_eq!(names(&tree.folder(&d).unwrap()), ["b", "a"]);
        assert_eq!((tree.bytes(), tree.files()), {
            let again = scan(&d, &d, false);
            (again.bytes(), again.files())
        });
    }
}
