//! For folders such as `Temp`, where only what nobody touched for a while can
//! go. Each thing directly in the folder goes or stays as a whole.

use crate::model::SizeInfo;
use crate::paths::{is_within, unix_secs};
use crate::size::{measure, measure_file};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(crate) struct OldEntry {
    pub path: PathBuf,
    pub size: SizeInfo,
}

/// What lies directly in `dir` and holds nothing that changed after `before`
/// (unix seconds). Leaves out links, whatever `keep` says, and everything that
/// cannot be read completely.
pub(crate) fn old_entries(
    dir: &Path,
    before: i64,
    keep: &(dyn Fn(&Path) -> bool + Sync),
    cancel: &AtomicBool,
) -> Vec<OldEntry> {
    use rayon::prelude::*;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let entries: Vec<_> = rd.flatten().collect();
    entries
        .into_par_iter()
        .filter_map(|e| {
            let path = e.path();
            let md = e.metadata().ok()?; // does not follow links
            if cancel.load(Relaxed) || !is_old(&path, &md, before) || keep(&path) {
                return None;
            }
            let size = match md.is_dir() {
                true => measure(&path, cancel),
                false => measure_file(&e, &md),
            };
            Some(OldEntry { path, size })
        })
        .collect()
}

fn is_old(path: &Path, md: &Metadata, before: i64) -> bool {
    if !last_change(md).is_some_and(|t| t <= before) {
        return false;
    }
    if !md.is_dir() {
        return md.is_file();
    }
    let Ok(rd) = std::fs::read_dir(path) else {
        return false;
    };
    rd.into_iter().all(|e| {
        let Ok(e) = e else { return false };
        // A link deeper down goes along with its folder; its target stays.
        e.metadata().is_ok_and(|md| match md.is_dir() {
            true => is_old(&e.path(), &md, before),
            false => last_change(&md).is_some_and(|t| t <= before),
        })
    })
}

/// When the file was written or put here, whichever came last: a program that
/// unpacks files often gives them the date they had in the archive.
fn last_change(md: &Metadata) -> Option<i64> {
    let written = md.modified().ok().and_then(unix_secs)?;
    #[cfg(unix)]
    let put_here = {
        use std::os::unix::fs::MetadataExt;
        md.ctime()
    };
    #[cfg(not(unix))]
    let put_here = md.created().ok().and_then(unix_secs)?;
    Some(written.max(put_here))
}

/// Is one of `folders` the same as `path` or inside it?
pub(crate) fn holds_one_of(path: &Path, folders: &[PathBuf]) -> bool {
    folders.iter().any(|f| is_within(f, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::now_unix;
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn names(dir: &Path, before: i64) -> Vec<String> {
        let keep = |p: &Path| p.ends_with("kept");
        let mut out: Vec<String> = old_entries(dir, before, &keep, &AtomicBool::new(false))
            .into_iter()
            .map(|o| o.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn takes_whole_entries_that_nothing_changed_in() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        fs::create_dir_all(d.join("app/deep")).unwrap();
        fs::create_dir_all(d.join("kept")).unwrap();
        fs::write(d.join("app/deep/x"), "x").unwrap();
        fs::write(d.join("file"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", d.join("link")).unwrap();

        let later = now_unix() + 100;
        assert_eq!(names(d, later), ["app", "file"]);

        // One file deep inside that is newer keeps all of its folder.
        let newer = SystemTime::now() + Duration::from_secs(1000);
        let f = fs::File::options()
            .write(true)
            .open(d.join("app/deep/x"))
            .unwrap();
        f.set_modified(newer).unwrap();
        assert_eq!(names(d, later), ["file"]);
    }

    #[test]
    fn an_old_date_from_an_archive_does_not_make_a_file_old() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("unpacked");
        fs::write(&p, "x").unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(90 * 86_400))
            .unwrap();
        assert!(names(t.path(), now_unix() - 7 * 86_400).is_empty());
    }
}
