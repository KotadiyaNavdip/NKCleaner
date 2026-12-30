//! Moving a folder to the Trash on Linux, and restoring it.
//!
//! In a file of its own, with a single test, because it points the whole
//! process at a temporary Trash through `XDG_DATA_HOME`.
#![cfg(target_os = "linux")]

use nkc_core::clean::{CleanMode, CleanOptions, Cleaner, Outcome};
use nkc_core::guard::Guard;
use nkc_core::paths::{canonical, BaseDirs};
use nkc_core::rules::RuleSet;
use nkc_core::scan::{scan, ScanConfig};
use std::fs;
use std::sync::atomic::AtomicBool;

#[test]
fn build_folder_goes_to_the_trash_and_can_be_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let home = canonical(tmp.path()).unwrap().join("home");
    let app = home.join("code/app");
    let file = app.join("build/out.bin");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(app.join("pubspec.yaml"), "name: app").unwrap();
    fs::write(&file, "output").unwrap();
    std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));

    let mut cfg = ScanConfig::for_home(&home);
    cfg.include_caches = false;
    cfg.min_age_days = 0;
    let base = BaseDirs::rooted_at_linux(&home);
    let rules = RuleSet::builtin();
    let guard = Guard::new(&home);
    let cleaner = Cleaner {
        rules: &rules,
        base: &base,
        guard: &guard,
    };
    let never = AtomicBool::new(false);
    let found = scan(&rules, &cfg, &base, &never, &|_| {}).candidates;
    assert_eq!(found.len(), 1, "{found:#?}");
    let opts = CleanOptions {
        mode: CleanMode::Trash,
        audit_log: None,
        allow_commands: false,
        min_age_days: 0,
    };
    let report = cleaner.execute(&found, &opts, &never, &|_| {});
    assert_eq!(report.items[0].outcome, Outcome::Trashed);
    assert!(!app.join("build").exists());
    assert!(home.join(".local/share/Trash/files/build/out.bin").exists());

    let items = trash::os_limited::list().unwrap();
    let ours: Vec<_> = items
        .into_iter()
        .filter(|i| i.original_path() == app.join("build"))
        .collect();
    assert_eq!(ours.len(), 1);
    trash::os_limited::restore_all(ours).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "output");
}
