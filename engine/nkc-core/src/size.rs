//! Parallel directory sizing with hard-link awareness.

use crate::model::SizeInfo;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// (device, inode)
type InodeKey = (u64, u64);
/// (link count, links seen inside the tree, physical bytes)
type LinkState = (u64, u64, u64);

#[derive(Default)]
struct Acc {
    physical: AtomicU64,
    apparent: AtomicU64,
    reclaimable: AtomicU64,
    files: AtomicU64,
    /// (dev, inode) -> (link count, links seen, physical bytes) for files with
    /// more than one link.
    linked: Mutex<HashMap<InodeKey, LinkState>>,
}

/// Measure a directory tree. Does not follow symlinks or cross mount points.
pub fn measure(root: &Path, cancel: &AtomicBool) -> SizeInfo {
    let acc = Acc::default();
    let dev = device(root);
    walk(root, dev, &acc, cancel);
    let mut reclaim = acc.reclaimable.load(Relaxed);
    for (nlink, seen, bytes) in acc.linked.into_inner().unwrap().into_values() {
        if seen >= nlink {
            reclaim += bytes;
        }
    }
    SizeInfo {
        physical: acc.physical.load(Relaxed),
        apparent: acc.apparent.load(Relaxed),
        reclaimable: reclaim,
        files: acc.files.load(Relaxed),
    }
}

fn walk(dir: &Path, dev: Option<u64>, acc: &Acc, cancel: &AtomicBool) {
    if cancel.load(Relaxed) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        // DirEntry::metadata does not follow symlinks.
        let Ok(md) = entry.metadata() else { continue };
        if ft.is_dir() {
            if dev.is_some() && device_of(&md) != dev {
                continue; // another file system mounted inside
            }
            let b = physical_bytes(&md);
            acc.physical.fetch_add(b, Relaxed);
            acc.reclaimable.fetch_add(b, Relaxed);
            subdirs.push(entry.path());
            continue;
        }
        acc.files.fetch_add(1, Relaxed);
        let phys = physical_bytes(&md);
        acc.apparent.fetch_add(md.len(), Relaxed);
        match link_key(&md) {
            Some((key, nlink)) if nlink > 1 => {
                let mut map = acc.linked.lock().unwrap();
                let e = map.entry(key).or_insert((nlink, 0, phys));
                if e.1 == 0 {
                    acc.physical.fetch_add(phys, Relaxed);
                }
                e.1 += 1;
            }
            _ => {
                acc.physical.fetch_add(phys, Relaxed);
                acc.reclaimable.fetch_add(phys, Relaxed);
            }
        }
    }
    subdirs.par_iter().for_each(|d| walk(d, dev, acc, cancel));
}

#[cfg(unix)]
fn physical_bytes(md: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.blocks() * 512
}
#[cfg(not(unix))]
fn physical_bytes(md: &std::fs::Metadata) -> u64 {
    md.len()
}

#[cfg(unix)]
fn link_key(md: &std::fs::Metadata) -> Option<(InodeKey, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some(((md.dev(), md.ino()), md.nlink()))
}
#[cfg(not(unix))]
fn link_key(_md: &std::fs::Metadata) -> Option<(InodeKey, u64)> {
    None
}

#[cfg(unix)]
fn device_of(md: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(md.dev())
}
#[cfg(not(unix))]
fn device_of(_md: &std::fs::Metadata) -> Option<u64> {
    None
}

pub(crate) fn device(p: &Path) -> Option<u64> {
    std::fs::symlink_metadata(p)
        .ok()
        .and_then(|m| device_of(&m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn counts_files_and_hardlinks() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("tree");
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("a/one"), vec![1u8; 10_000]).unwrap();
        fs::write(d.join("a/b/two"), vec![2u8; 20_000]).unwrap();
        let none = AtomicBool::new(false);
        let s = measure(&d, &none);
        assert_eq!(s.files, 2);
        assert_eq!(s.apparent, 30_000);
        assert!(s.physical >= 30_000);
        assert_eq!(s.reclaimable, s.physical);

        #[cfg(unix)]
        {
            // A hard link to a file outside the tree: counted, but not reclaimable.
            let outside = t.path().join("store");
            fs::write(&outside, vec![3u8; 50_000]).unwrap();
            fs::hard_link(&outside, d.join("a/linked")).unwrap();
            // Two links inside the tree to one inode: counted once, reclaimable.
            fs::write(d.join("x"), vec![4u8; 8_000]).unwrap();
            fs::hard_link(d.join("x"), d.join("a/x2")).unwrap();
            let s2 = measure(&d, &none);
            assert_eq!(s2.files, 5);
            let linked_phys = s2.physical - s.physical;
            assert!(linked_phys >= 58_000, "store and x counted once each");
            assert!(
                s2.reclaimable < s2.physical,
                "outside-linked file is not reclaimable"
            );
            assert!(s2.reclaimable >= s.reclaimable + 8_000);
        }
    }
}
