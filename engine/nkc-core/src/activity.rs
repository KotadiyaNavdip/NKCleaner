//! When a project was last worked on.

use crate::paths::{canonical_or_same, now_unix, unix_secs};
use crate::rules::RuleSet;
use crate::size::{device, device_of};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

/// Is `modified` less than `min_age_days` days before `now`?
pub fn is_recent(modified: Option<i64>, now: i64, min_age_days: u64) -> bool {
    modified.is_some_and(|m| now - m < (min_age_days as i64) * 86_400)
}

/// Newest change anywhere in the project's own files: not in build output, of
/// this project or one nested in it, and not in folders the scan skips. A
/// commit or checkout counts as well.
pub fn last_activity(rules: &RuleSet, project: &Path) -> Option<i64> {
    newest(rules, project, device(project), &[])
}

/// When something was last changed. Times in the future are left out: some
/// programs use them to store when a file expires.
fn changed(md: &std::fs::Metadata) -> Option<i64> {
    let t = md.modified().ok().and_then(unix_secs)?;
    (t <= now_unix() + 86_400).then_some(t)
}

/// `outer` is the build output of projects further up that is below `dir`.
fn newest(rules: &RuleSet, dir: &Path, dev: Option<u64>, outer: &[PathBuf]) -> Option<i64> {
    let entries: Vec<(std::fs::DirEntry, String)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (e, name)
        })
        .collect();
    let names: Vec<String> = entries.iter().map(|(_, n)| n.clone()).collect();

    let mut output = outer.to_vec();
    for rule in rules.projects.iter().filter(|r| r.matches(dir, &names)) {
        let made = rule.artifacts.iter().filter(|a| !a.report_only);
        for (p, _) in made.flat_map(|a| a.find(dir)) {
            // The name on disk can have other letter case.
            let real = canonical_or_same(&p);
            if real != p {
                output.push(real);
            }
            output.push(p);
        }
    }

    entries
        .par_iter()
        .filter_map(|(e, name)| {
            let path = e.path();
            if output.contains(&path) {
                return None;
            }
            // Finder writes this file when a folder is only looked at.
            if name == ".DS_Store" {
                return None;
            }
            let md = e.metadata().ok()?; // does not follow symlinks
            let own = changed(&md);
            if !md.is_dir() {
                return own;
            }
            if name == ".git" {
                // Changes with each commit, checkout and pull, but not when a
                // tool only asks git for the status.
                return changed(&std::fs::metadata(path.join("logs/HEAD")).ok()?);
            }
            if rules.should_skip(&path, name) || (dev.is_some() && device_of(&md) != dev) {
                return None;
            }
            let below: Vec<PathBuf> = output
                .iter()
                .filter(|o| o.starts_with(&path))
                .cloned()
                .collect();
            // A folder's own time shows files that were added or removed. It
            // also changes when build output in it is made or cleaned, so it
            // says nothing about a folder that can hold some.
            let own = own.filter(|_| below.is_empty() && !is_project(rules, &path));
            own.max(newest(rules, &path, dev, &below))
        })
        .max()
}

fn is_project(rules: &RuleSet, dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let names: Vec<String> = rd
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    rules.projects.iter().any(|r| r.matches(dir, &names))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_limit() {
        assert!(is_recent(Some(1_000_000), 1_000_000 + 6 * 86_400, 7));
        assert!(!is_recent(Some(1_000_000), 1_000_000 + 7 * 86_400, 7));
        assert!(!is_recent(Some(1_000_000), 1_000_000, 0));
        assert!(!is_recent(None, 0, 7));
    }
}

// Unix only: these set the times of folders, which takes more on Windows.
#[cfg(all(test, unix))]
mod time_tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime};

    const DAY: u64 = 86_400;

    fn write(p: &Path, days_ago: u64) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
        let t = SystemTime::now() - Duration::from_secs(days_ago * DAY);
        let f = fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_modified(t).unwrap();
    }

    fn days_ago(app: &Path) -> i64 {
        let m = last_activity(&RuleSet::builtin(), app).unwrap();
        (crate::paths::now_unix() - m) / DAY as i64
    }

    /// Folder times are those of the test run, so make them old too.
    fn age_folders(dir: &Path, days: u64) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                age_folders(&e.path(), days);
            }
        }
        let t = SystemTime::now() - Duration::from_secs(days * DAY);
        fs::File::open(dir).unwrap().set_modified(t).unwrap();
    }

    #[test]
    fn sees_edits_deep_in_the_source_but_not_in_build_output() {
        let tmp = tempfile::tempdir().unwrap();
        let app = tmp.path().join("app");
        write(&app.join("pubspec.yaml"), 60);
        write(&app.join("lib/src/widgets/button.dart"), 60);
        write(&app.join("packages/ui/pubspec.yaml"), 60);
        age_folders(&app, 60);
        assert_eq!(days_ago(&app), 60);

        // New build output, here and in a nested project, is not an edit.
        write(&app.join("build/app.dill"), 0);
        write(&app.join("ios/Pods/Manifest.lock"), 0);
        write(&app.join("packages/ui/build/x"), 0);
        write(&app.join("lib/.DS_Store"), 0);
        age_folders(&app.join("lib"), 60);
        age_folders(&app.join("packages"), 60);
        fs::File::open(app.join("packages/ui"))
            .unwrap()
            .set_modified(SystemTime::now())
            .unwrap();
        assert_eq!(days_ago(&app), 60);

        // An expiry date stored as a file time.
        let expires = app.join("lib/cache.bin");
        write(&expires, 60);
        fs::File::open(&expires)
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_secs(300 * DAY))
            .unwrap();
        age_folders(&app.join("lib"), 60);
        assert_eq!(days_ago(&app), 60);

        write(&app.join("lib/src/widgets/button.dart"), 2);
        assert_eq!(days_ago(&app), 2);
    }
}
