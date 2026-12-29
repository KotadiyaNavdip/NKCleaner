//! Parallel directory sizing with hard-link awareness.

use crate::model::SizeInfo;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// (device, inode)
pub(crate) type InodeKey = (u64, u64);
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
            let b = dir_bytes(&md);
            acc.physical.fetch_add(b, Relaxed);
            acc.reclaimable.fetch_add(b, Relaxed);
            subdirs.push(entry.path());
            continue;
        }
        acc.files.fetch_add(1, Relaxed);
        let FileUsage {
            physical: phys,
            link,
        } = file_usage(&entry, &md);
        acc.apparent.fetch_add(md.len(), Relaxed);
        match link {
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

/// Measure a folder, or a single file.
pub(crate) fn measure_file_or_dir(p: &Path, cancel: &AtomicBool) -> SizeInfo {
    if crate::paths::is_real_dir(p) {
        return measure(p, cancel);
    }
    let find = || {
        let mut entries = std::fs::read_dir(p.parent()?).ok()?.flatten();
        let entry = entries.find(|e| Some(e.file_name().as_os_str()) == p.file_name())?;
        let md = entry.metadata().ok()?;
        Some(measure_file(&entry, &md))
    };
    find().unwrap_or_default()
}

/// Measure one file. A file with other hard links frees nothing.
pub(crate) fn measure_file(entry: &std::fs::DirEntry, md: &std::fs::Metadata) -> SizeInfo {
    let u = file_usage(entry, md);
    let shared = u.link.is_some_and(|(_, links)| links > 1);
    SizeInfo {
        physical: u.physical,
        apparent: md.len(),
        reclaimable: if shared { 0 } else { u.physical },
        files: 1,
    }
}

/// Measure a file or a folder, including the folder itself.
pub(crate) fn measure_path(p: &Path) -> SizeInfo {
    let Ok(md) = std::fs::symlink_metadata(p) else {
        return SizeInfo::default();
    };
    let own = dir_bytes(&md);
    if !md.is_dir() {
        return SizeInfo {
            physical: own,
            apparent: md.len(),
            reclaimable: own,
            files: 1,
        };
    }
    let mut s = measure(p, &AtomicBool::new(false));
    s.physical += own;
    s.reclaimable += own;
    s
}

/// Space a file takes on disk, and its identity and link count if known.
pub(crate) struct FileUsage {
    pub physical: u64,
    /// Its link count is the second value.
    pub link: Option<(InodeKey, u64)>,
}

#[cfg(unix)]
pub(crate) fn dir_bytes(md: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    md.blocks() * 512
}
#[cfg(not(unix))]
pub(crate) fn dir_bytes(_md: &std::fs::Metadata) -> u64 {
    0
}

#[cfg(unix)]
pub(crate) fn file_usage(_entry: &std::fs::DirEntry, md: &std::fs::Metadata) -> FileUsage {
    use std::os::unix::fs::MetadataExt;
    FileUsage {
        physical: md.blocks() * 512,
        link: Some(((md.dev(), md.ino()), md.nlink())),
    }
}

/// A Windows directory listing has neither the allocated size nor the link
/// count, so each file is opened, for its attributes only: that needs no read
/// permission, works while another program has the file open, and does not
/// download OneDrive files that exist only in the cloud.
#[cfg(windows)]
pub(crate) fn file_usage(entry: &std::fs::DirEntry, md: &std::fs::Metadata) -> FileUsage {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileStandardInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FILE_STANDARD_INFO,
    };

    let unknown = FileUsage {
        physical: md.len(),
        link: None,
    };
    let Ok(file) = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(entry.path())
    else {
        return unknown;
    };
    let handle = file.as_raw_handle();

    let mut std_info = FILE_STANDARD_INFO::default();
    // SAFETY: `handle` is open for the whole call, and the buffer is a
    // FILE_STANDARD_INFO of the size passed, as FileStandardInfo requires.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            (&raw mut std_info).cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok == 0 {
        return unknown;
    }
    let physical = std_info.AllocationSize.max(0) as u64;
    if std_info.NumberOfLinks <= 1 {
        return FileUsage {
            physical,
            link: None,
        };
    }

    let mut id = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is open and `id` is a valid out-pointer.
    let link = (unsafe { GetFileInformationByHandle(handle, &mut id) } != 0)
        .then(|| (key_of(&id), u64::from(std_info.NumberOfLinks)));
    FileUsage { physical, link }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn file_usage(_entry: &std::fs::DirEntry, md: &std::fs::Metadata) -> FileUsage {
    FileUsage {
        physical: md.len(),
        link: None,
    }
}

/// Which file on which disk this is. The same for two names of one file.
#[cfg(unix)]
pub(crate) fn file_key(file: &std::fs::File) -> Option<InodeKey> {
    use std::os::unix::fs::MetadataExt;
    let md = file.metadata().ok()?;
    Some((md.dev(), md.ino()))
}

#[cfg(windows)]
pub(crate) fn file_key(file: &std::fs::File) -> Option<InodeKey> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut id = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `id` is a valid out-pointer.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut id) };
    (ok != 0).then(|| key_of(&id))
}

#[cfg(windows)]
fn key_of(id: &windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION) -> InodeKey {
    let index = (u64::from(id.nFileIndexHigh) << 32) | u64::from(id.nFileIndexLow);
    (u64::from(id.dwVolumeSerialNumber), index)
}

/// Bytes that go away with this file. On macOS a copy made by Finder shares its
/// space with the original until one of them changes. `None` if not known.
#[cfg(target_os = "macos")]
pub(crate) fn private_bytes(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: all-zero is a valid value for this plain C struct.
    let mut ask: libc::attrlist = unsafe { std::mem::zeroed() };
    ask.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    ask.forkattr = libc::ATTR_CMNEXT_PRIVATESIZE;
    // The answer: its own length (4 bytes), then the size (8 bytes).
    let mut answer = [0u8; 12];
    // SAFETY: `c_path` ends with a NUL, and `answer` has the length passed.
    let failed = unsafe {
        libc::getattrlist(
            c_path.as_ptr(),
            (&raw mut ask).cast(),
            answer.as_mut_ptr().cast(),
            answer.len(),
            libc::FSOPT_NOFOLLOW | libc::FSOPT_ATTR_CMN_EXTENDED,
        )
    };
    let len = u32::from_ne_bytes(answer[..4].try_into().ok()?);
    let size = i64::from_ne_bytes(answer[4..].try_into().ok()?);
    (failed == 0 && len as usize == answer.len()).then(|| size.max(0) as u64)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn private_bytes(_path: &Path) -> Option<u64> {
    None
}

/// Would reading this file fetch it from the cloud first?
pub(crate) fn is_in_cloud(md: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
            FILE_ATTRIBUTE_RECALL_ON_OPEN,
        };
        let remote = FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
            | FILE_ATTRIBUTE_RECALL_ON_OPEN;
        md.file_attributes() & remote != 0
    }
    #[cfg(not(windows))]
    crate::explore::is_only_in_cloud(md)
}

#[cfg(unix)]
pub(crate) fn device_of(md: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(md.dev())
}
#[cfg(not(unix))]
pub(crate) fn device_of(_md: &std::fs::Metadata) -> Option<u64> {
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
