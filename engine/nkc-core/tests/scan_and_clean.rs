//! End-to-end: build a fake home folder, scan it, then clean it.

use nkc_core::clean::{CleanMode, CleanOptions, Cleaner, Outcome};
use nkc_core::guard::Guard;
use nkc_core::paths::{canonical, BaseDirs};
use nkc_core::rules::RuleSet;
use nkc_core::scan::{scan, ScanConfig, ScanReport};
use nkc_core::{BlockReason, Candidate, CandidateKind, Risk};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

struct Fixture {
    _tmp: tempfile::TempDir,
    home: PathBuf,
}

fn write(p: &Path, bytes: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![b'x'; bytes]).unwrap();
}

#[cfg(not(windows))]
fn open_for_times(p: &Path) -> fs::File {
    fs::File::open(p).unwrap()
}

/// Windows only opens a folder with FILE_FLAG_BACKUP_SEMANTICS, and only lets
/// a handle change times if it asked for FILE_WRITE_ATTRIBUTES.
#[cfg(windows)]
fn open_for_times(p: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .access_mode(0x0100)
        .custom_flags(0x0200_0000)
        .open(p)
        .unwrap()
}

/// Set the mtime of everything in `dir` to `days` ago.
fn age(dir: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    for e in fs::read_dir(dir).unwrap().flatten() {
        let kind = e.file_type().unwrap();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            age(&e.path(), days);
        }
        open_for_times(&e.path()).set_modified(t).unwrap();
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.email=test@example.com",
            "-c",
            "user.name=test",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git is installed")
        .status
        .success();
    assert!(ok, "git {args:?}");
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let home = canonical(tmp.path()).unwrap().join("home");
    let code = home.join("code");

    // Flutter project with build output, tool cache and pods.
    let f = code.join("flutter_app");
    write(&f.join("pubspec.yaml"), 10);
    write(&f.join("lib/main.dart"), 10);
    write(&f.join("build/app.dill"), 40_000);
    write(&f.join(".dart_tool/package_config.json"), 5_000);
    write(&f.join("ios/Pods/Manifest.lock"), 3_000);
    write(&f.join("ios/Runner/AppDelegate.swift"), 10);
    age(&f, 30);

    // Node project; one dependency file is a hard link into a shared store.
    let n = code.join("node_app");
    write(&n.join("package.json"), 10);
    write(&n.join("node_modules/dep/index.js"), 20_000);
    write(&home.join("store/blob"), 50_000);
    fs::hard_link(home.join("store/blob"), n.join("node_modules/dep/blob")).unwrap();
    age(&n, 30);

    // Rust project.
    let r = code.join("rust_app");
    write(&r.join("Cargo.toml"), 10);
    write(&r.join("target/debug/app"), 30_000);
    age(&r, 30);

    // Recently edited project: only cleaned if the user picks it.
    let recent = code.join("recent_app");
    write(&recent.join("pubspec.yaml"), 10);
    write(&recent.join("build/out"), 1_000);

    // Project whose build/ folder is committed to git: blocked.
    let tracked = code.join("tracked_app");
    write(&tracked.join("pubspec.yaml"), 10);
    write(&tracked.join("build/keep.txt"), 100);
    git(&tracked, &["init", "-q"]);
    git(&tracked, &["add", "."]);
    git(&tracked, &["commit", "-q", "-m", "init"]);
    age(&tracked, 30);

    // build/ is a symlink pointing outside: never a candidate.
    let linked = code.join("link_app");
    write(&linked.join("pubspec.yaml"), 10);
    write(&home.join("secret/important.txt"), 100);
    #[cfg(unix)]
    std::os::unix::fs::symlink(home.join("secret"), linked.join("build")).unwrap();
    age(&linked, 30);

    // A build/ folder with no project marker: never a candidate.
    write(&home.join("Documents/stuff/build/report.pdf"), 100);

    // An SDK checkout: skipped entirely.
    let sdk = home.join("sdk/flutter");
    write(&sdk.join("bin/flutter"), 10);
    write(&sdk.join("packages/flutter/pubspec.yaml"), 10);
    write(&sdk.join("packages/flutter/.dart_tool/x"), 100);

    // Package sources in a hidden tool folder in home: skipped by the project walk.
    write(&home.join(".pub-cache/hosted/pub.dev/pkg/pubspec.yaml"), 10);
    write(&home.join(".pub-cache/hosted/pub.dev/pkg/build/x"), 100);

    // Global caches.
    write(&home.join(".cargo/registry/cache/index/files"), 7_000);
    write(
        &home.join("Library/Developer/Xcode/DerivedData/Runner-abc/Build/x"),
        9_000,
    );

    Fixture { _tmp: tmp, home }
}

fn run_scan(fx: &Fixture) -> ScanReport {
    let cfg = ScanConfig::for_home(&fx.home);
    let base = BaseDirs::rooted_at(&fx.home);
    scan(
        &RuleSet::builtin(),
        &cfg,
        &base,
        &AtomicBool::new(false),
        &|_| {},
    )
}

fn find<'a>(r: &'a ScanReport, p: &Path) -> Option<&'a Candidate> {
    r.candidates.iter().find(|c| c.path == p)
}

#[test]
fn scan_finds_exactly_the_expected_candidates() {
    let fx = fixture();
    let r = run_scan(&fx);
    let h = &fx.home;
    let code = h.join("code");

    let mut paths: Vec<String> = r
        .candidates
        .iter()
        .filter(|c| c.kind == CandidateKind::ProjectArtifact)
        .map(|c| {
            let rel = c.path.strip_prefix(h).unwrap().display().to_string();
            rel.replace('\\', "/")
        })
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "code/flutter_app/.dart_tool",
            "code/flutter_app/build",
            "code/flutter_app/ios/Pods",
            "code/node_app/node_modules",
            "code/recent_app/build",
            "code/rust_app/target",
            "code/tracked_app/build",
        ]
    );

    let fb = find(&r, &code.join("flutter_app/build")).unwrap();
    assert_eq!(fb.rule_id, "flutter:build");
    assert_eq!(fb.risk, Risk::Safe);
    assert!(fb.is_cleanable());
    assert!(fb.size.reclaimable >= 40_000);
    assert_eq!(
        find(&r, &code.join("flutter_app/ios/Pods")).unwrap().risk,
        Risk::Caution
    );

    let recent = find(&r, &code.join("recent_app/build")).unwrap();
    assert!(recent.recent && recent.is_cleanable() && !recent.is_suggested());
    assert!(!fb.recent);
    assert_eq!(
        find(&r, &code.join("tracked_app/build")).unwrap().block,
        Some(BlockReason::TrackedByGit)
    );
    assert!(r
        .projects
        .iter()
        .any(|p| p.root == code.join("tracked_app") && p.in_git));

    // The hard-linked blob is counted on disk but not as reclaimable.
    let nm = find(&r, &code.join("node_app/node_modules")).unwrap();
    assert!(nm.size.physical >= 70_000);
    assert!(nm.size.reclaimable < nm.size.physical - 40_000);

    // Global caches resolve under the fixture home.
    assert!(find(&r, &h.join(".cargo/registry/cache")).is_some());
    #[cfg(target_os = "macos")]
    assert!(find(&r, &h.join("Library/Developer/Xcode/DerivedData")).is_some());

    // Never reported: marker-less build/, symlinked build/, SDK, hidden tool folder.
    for c in &r.candidates {
        let p = c.path.as_path();
        assert!(!p.starts_with(h.join("Documents")), "{p:?}");
        assert!(!p.starts_with(h.join("sdk")), "{p:?}");
        assert!(!p.starts_with(h.join("secret")), "{p:?}");
        assert!(!p.starts_with(code.join("link_app")), "{p:?}");
        assert!(
            !p.starts_with(h.join(".pub-cache/hosted/pub.dev/pkg/build")),
            "{p:?}"
        );
    }

    // Sorted largest-first.
    assert!(r
        .candidates
        .windows(2)
        .all(|w| w[0].size.reclaimable >= w[1].size.reclaimable));
}

#[test]
fn clean_removes_selected_artifacts_and_keeps_sources() {
    let fx = fixture();
    let r = run_scan(&fx);
    let h = &fx.home;
    let code = h.join("code");
    let rules = RuleSet::builtin();
    let base = BaseDirs::rooted_at(h);
    let guard = Guard::new(h);
    let cleaner = Cleaner {
        rules: &rules,
        base: &base,
        guard: &guard,
    };
    let log = h.join("audit.jsonl");

    // Everything the scan reported, blocked ones included: the cleaner must skip those itself.
    let selected: Vec<Candidate> = r
        .candidates
        .iter()
        .filter(|c| c.risk <= Risk::Caution && !c.recent)
        // These depend on what is open on this computer.
        .filter(|c| {
            rules
                .cache(&c.rule_id)
                .is_none_or(|r| r.quit_first.is_empty())
        })
        .cloned()
        .collect();

    // Dry run removes nothing.
    let opts = CleanOptions {
        mode: CleanMode::DryRun,
        audit_log: Some(log.clone()),
        allow_commands: false,
        min_age_days: 7,
    };
    let dry = cleaner.execute(&selected, &opts, &AtomicBool::new(false), &|_| {});
    assert!(dry.freed_bytes > 0);
    assert!(code.join("flutter_app/build").exists());
    assert!(!log.exists(), "dry runs are not logged");

    let opts = CleanOptions {
        mode: CleanMode::Delete,
        ..opts
    };
    let rep = cleaner.execute(&selected, &opts, &AtomicBool::new(false), &|_| {});
    assert_eq!(rep.failed, 0, "{:#?}", rep.items);

    for gone in [
        "flutter_app/build",
        "flutter_app/.dart_tool",
        "flutter_app/ios/Pods",
        "node_app/node_modules",
        "rust_app/target",
    ] {
        assert!(!code.join(gone).exists(), "{gone} should be removed");
    }
    assert!(!h.join(".cargo/registry/cache").exists());
    for kept in [
        "flutter_app/pubspec.yaml",
        "flutter_app/lib/main.dart",
        "flutter_app/ios/Runner/AppDelegate.swift",
        "rust_app/Cargo.toml",
    ] {
        assert!(code.join(kept).exists(), "{kept} must be kept");
    }
    assert!(
        h.join("store/blob").exists(),
        "hard-link target outside the tree survives"
    );
    assert!(code.join("recent_app/build").exists());
    assert!(code.join("tracked_app/build/keep.txt").exists());

    let skipped: Vec<_> = rep
        .items
        .iter()
        .filter(|i| matches!(i.outcome, Outcome::Skipped(_)))
        .collect();
    assert_eq!(skipped.len(), 1, "tracked is skipped: {skipped:#?}");

    let lines = fs::read_to_string(&log).unwrap().lines().count();
    assert_eq!(lines, rep.items.len());
}

#[test]
fn cleaner_rejects_tampered_candidates() {
    let fx = fixture();
    let r = run_scan(&fx);
    let h = &fx.home;
    let rules = RuleSet::builtin();
    let base = BaseDirs::rooted_at(h);
    let guard = Guard::new(h);
    let cleaner = Cleaner {
        rules: &rules,
        base: &base,
        guard: &guard,
    };

    let good = find(&r, &h.join("code/flutter_app/build")).unwrap().clone();
    let cache = find(&r, &h.join(".cargo/registry/cache")).unwrap().clone();

    let mut tampered = Vec::new();
    // Point an artifact at a marker-less folder.
    let mut c = good.clone();
    c.project_root = Some(h.join("Documents/stuff"));
    c.path = h.join("Documents/stuff/build");
    tampered.push(c);
    // Point an artifact at its own project root.
    let mut c = good.clone();
    c.path = h.join("code/flutter_app");
    tampered.push(c);
    // Point an artifact at a different folder inside the project.
    let mut c = good.clone();
    c.path = h.join("code/flutter_app/lib");
    tampered.push(c);
    // Unknown rule.
    let mut c = good.clone();
    c.rule_id = "flutter:lib".into();
    c.path = h.join("code/flutter_app/lib");
    tampered.push(c);
    // Point a cache rule at the home folder and at Documents.
    for p in [h.clone(), h.join("Documents")] {
        let mut c = cache.clone();
        c.path = p;
        tampered.push(c);
    }
    // Attach a command to a cache rule that has none.
    let mut c = cache.clone();
    c.command = Some(vec!["rm".into(), "-rf".into(), "/".into()]);
    tampered.push(c);
    // Clear the block flag on a git-tracked build folder: re-checked anyway.
    let mut c = find(&r, &h.join("code/tracked_app/build")).unwrap().clone();
    c.block = None;
    tampered.push(c);

    let opts = CleanOptions {
        mode: CleanMode::Delete,
        audit_log: None,
        allow_commands: true,
        min_age_days: 7,
    };
    let rep = cleaner.execute(&tampered, &opts, &AtomicBool::new(false), &|_| {});
    for item in &rep.items {
        assert!(matches!(item.outcome, Outcome::Skipped(_)), "{item:#?}");
    }
    assert!(h.join("Documents/stuff/build/report.pdf").exists());
    assert!(h.join("code/flutter_app/lib/main.dart").exists());
    assert!(h.join("code/flutter_app/pubspec.yaml").exists());
    assert!(h.join("code/tracked_app/build/keep.txt").exists());
}

fn delete(fx: &Fixture, guard: &Guard, rules: &RuleSet, c: &Candidate) -> Outcome {
    let base = BaseDirs::rooted_at(&fx.home);
    let cleaner = Cleaner {
        rules,
        base: &base,
        guard,
    };
    let opts = CleanOptions {
        mode: CleanMode::Delete,
        audit_log: None,
        allow_commands: false,
        min_age_days: 7,
    };
    let rep = cleaner.execute(
        std::slice::from_ref(c),
        &opts,
        &AtomicBool::new(false),
        &|_| {},
    );
    rep.items[0].outcome.clone()
}

#[test]
fn an_edit_after_the_scan_keeps_the_project() {
    let fx = fixture();
    let app = fx.home.join("code/flutter_app");
    let r = run_scan(&fx);
    let build = find(&r, &app.join("build")).unwrap();
    assert!(build.is_cleanable());

    // Same length and an existing file, so no folder changes.
    write(&app.join("lib/main.dart"), 10);
    let guard = Guard::new(&fx.home);
    let out = delete(&fx, &guard, &RuleSet::builtin(), build);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
    assert!(app.join("build").exists());

    // Now it is known to be recent, and can be cleaned if picked.
    let r = run_scan(&fx);
    let build = find(&r, &app.join("build")).unwrap();
    assert!(build.recent && build.is_cleanable());
    let out = delete(&fx, &guard, &RuleSet::builtin(), build);
    assert_eq!(out, Outcome::Deleted);
}

/// Checked when scanning and again when cleaning.
#[test]
fn what_is_in_use_or_cannot_be_rebuilt_is_kept() {
    let fx = fixture();
    let rust = fx.home.join("code/rust_app");
    let flutter = fx.home.join("code/flutter_app");
    let guard = Guard::new(&fx.home);
    let rules = RuleSet::builtin();
    let before = run_scan(&fx);
    let target = find(&before, &rust.join("target")).unwrap();
    let build = find(&before, &flutter.join("build")).unwrap();
    assert!(target.is_cleanable() && build.is_cleanable());

    write(&rust.join("target/deploy/app-keypair.json"), 64);
    // Any program that waits and is there on every system.
    let mut program = Command::new(if cfg!(windows) { "cmd" } else { "cat" })
        .current_dir(flutter.join("build"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let after = run_scan(&fx);
    let outcomes = [target, build].map(|c| delete(&fx, &guard, &rules, c));
    let _ = program.kill();
    let _ = program.wait();
    let block = |p: &Path| find(&after, p).unwrap().block;
    assert_eq!(block(&rust.join("target")), Some(BlockReason::HoldsKeys));
    assert_eq!(block(&flutter.join("build")), Some(BlockReason::InUse));
    for o in outcomes {
        assert!(matches!(o, Outcome::Skipped(_)), "{o:?}");
    }
    assert_eq!(delete(&fx, &guard, &rules, build), Outcome::Deleted);
}

#[test]
fn worktrees_are_shown_and_only_their_build_output_can_be_cleaned() {
    let fx = fixture();
    let app = fx.home.join("code/rust_app");
    let trees = app.join(".claude/worktrees");
    write(&trees.join("fix/Cargo.toml"), 10);
    write(&trees.join("fix/target/debug/app"), 20_000);
    age(&app, 30);
    let r = run_scan(&fx);
    let shown = find(&r, &trees).unwrap();
    assert_eq!(shown.block, Some(BlockReason::ReportOnly));
    assert!(find(&r, &trees.join("fix/target")).unwrap().is_cleanable());

    let mut forced = shown.clone();
    forced.block = None;
    let guard = Guard::new(&fx.home);
    let out = delete(&fx, &guard, &RuleSet::builtin(), &forced);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
    assert!(trees.exists());
}

#[test]
fn an_old_version_that_is_one_file_is_removed() {
    let fx = fixture();
    let v = fx.home.join(".local/share/claude/versions");
    write(&v.join("2.1.8"), 30_000);
    write(&v.join("2.1.9"), 30_000);
    age(&v, 20);
    write(&v.join("2.1.10"), 30_000);
    let r = run_scan(&fx);
    assert!(find(&r, &v.join("2.1.10")).is_none());
    let old = find(&r, &v.join("2.1.8")).unwrap();
    assert!(old.is_cleanable() && old.size.reclaimable >= 30_000);
    let guard = Guard::new(&fx.home);
    let out = delete(&fx, &guard, &RuleSet::builtin(), old);
    assert_eq!(out, Outcome::Deleted);
    assert!(!v.join("2.1.8").exists() && v.join("2.1.9").exists());

    // The newest, though the rule was asked for it.
    let mut newest = old.clone();
    newest.path = v.join("2.1.10");
    let out = delete(&fx, &guard, &RuleSet::builtin(), &newest);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
}

/// Its path is only a name. Nothing at such a path may ever be removed.
#[test]
fn an_item_without_a_folder_only_runs_its_command() {
    let fx = fixture();
    let rules = RuleSet::builtin();
    let guard = Guard::new(&fx.home);
    let mut c = run_scan(&fx).candidates[0].clone();
    c.kind = CandidateKind::GlobalCache;
    c.rule_id = "docker.build_cache".into();
    c.path = "Docker build cache".into();
    c.block = None;
    c.command = None;
    let out = delete(&fx, &guard, &rules, &c);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
    c.command = rules.cache(&c.rule_id).unwrap().command.clone();
    c.path = fx.home.join("code");
    let out = delete(&fx, &guard, &rules, &c);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
}

#[test]
fn protected_folders_keep_projects_and_caches() {
    let fx = fixture();
    let h = &fx.home;
    let before = run_scan(&fx);
    let protected = vec![
        h.join("code/rust_app"),
        h.join("code/node_app/node_modules/dep"),
        h.join(".cargo/registry/cache/index"),
    ];
    let mut cfg = ScanConfig::for_home(h);
    cfg.protected = protected.clone();
    let rules = RuleSet::builtin();
    let base = BaseDirs::rooted_at(h);
    let r = scan(&rules, &cfg, &base, &AtomicBool::new(false), &|_| {});

    assert!(find(&r, &h.join("code/rust_app/target")).is_none());
    for p in ["code/node_app/node_modules", ".cargo/registry/cache"] {
        let c = find(&r, &h.join(p)).unwrap();
        assert_eq!(c.block, Some(BlockReason::ProtectedByUser), "{p}");
    }
    assert!(find(&r, &h.join("code/flutter_app/build"))
        .unwrap()
        .is_cleanable());

    // The guard refuses them too, even with a scan from before.
    let guard = Guard::new(h).with_protected(&protected);
    for p in [
        "code/rust_app/target",
        "code/node_app/node_modules",
        ".cargo/registry/cache",
    ] {
        let out = delete(&fx, &guard, &rules, find(&before, &h.join(p)).unwrap());
        assert!(matches!(out, Outcome::Skipped(_)), "{p}: {out:?}");
        assert!(h.join(p).exists());
    }
}

#[test]
fn a_cache_is_skipped_while_its_app_runs() {
    let fx = fixture();
    let cache = fx.home.join("Library/Caches/demo");
    write(&cache.join("x"), 10);
    let me = std::env::current_exe().unwrap();
    let me = me.file_name().unwrap().to_string_lossy();
    let rules = |process: &str| {
        let toml = format!(
            "[[cache]]\nid='demo'\nname='Demo'\npaths=['{{cache}}/demo']\nrisk='safe'\n\
             quit_first=[{{ app='Demo', process='{process}' }}]\n"
        );
        RuleSet::parse(&toml, "t").unwrap()
    };
    let running = rules(me.trim_end_matches(".exe"));
    let cfg = ScanConfig::for_home(&fx.home);
    let base = BaseDirs::rooted_at(&fx.home);
    let r = scan(&running, &cfg, &base, &AtomicBool::new(false), &|_| {});
    let c = find(&r, &cache).unwrap();
    let guard = Guard::new(&fx.home);

    let out = delete(&fx, &guard, &running, c);
    assert_eq!(
        out,
        Outcome::Skipped("Demo is running; quit Demo and try again".into())
    );
    let out = delete(&fx, &guard, &rules("no-such-program"), c);
    assert_eq!(out, Outcome::Deleted);
}

/// A tool that cleans its own store, and one that is not installed.
#[cfg(unix)]
#[test]
fn a_command_reports_what_it_really_freed() {
    let fx = fixture();
    let store = fx.home.join("Library/Caches/store");
    write(&store.join("used"), 50_000);
    write(&store.join("unused"), 200_000);
    let rules = |program: &str| {
        let unused = store.join("unused");
        let toml = format!(
            "[[cache]]\nid='store'\nname='Store'\npaths=['{{cache}}/store']\nrisk='caution'\n\
             command=['{program}', '{}']\n",
            unused.display()
        );
        RuleSet::parse(&toml, "t").unwrap()
    };
    let cfg = ScanConfig::for_home(&fx.home);
    let base = BaseDirs::rooted_at(&fx.home);
    let guard = Guard::new(&fx.home);
    let scan_with = |r: &RuleSet| scan(r, &cfg, &base, &AtomicBool::new(false), &|_| {});

    let missing = scan_with(&rules("no-such-program-anywhere"));
    assert_eq!(
        find(&missing, &store).unwrap().block,
        Some(BlockReason::ProgramMissing)
    );

    let rules = rules("rm");
    let r = scan_with(&rules);
    let c = find(&r, &store).unwrap();
    assert!(c.is_cleanable() && c.size.reclaimable >= 250_000);
    let clean = |allow_commands| {
        let cleaner = Cleaner {
            rules: &rules,
            base: &base,
            guard: &guard,
        };
        let opts = CleanOptions {
            mode: CleanMode::Trash,
            audit_log: None,
            allow_commands,
            min_age_days: 7,
        };
        let selected = std::slice::from_ref(c);
        cleaner.execute(selected, &opts, &AtomicBool::new(false), &|_| {})
    };
    assert!(matches!(clean(false).items[0].outcome, Outcome::Skipped(_)));
    let rep = clean(true);
    assert_eq!(rep.items[0].outcome, Outcome::CommandRan);
    assert!((200_000..240_000).contains(&rep.freed_bytes), "{rep:?}");
    assert!(store.join("used").exists());

    // Taking the command away must not turn it into a removal.
    let mut plain = c.clone();
    plain.command = None;
    let out = delete(&fx, &guard, &rules, &plain);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
}

/// Git hooks set `GIT_DIR`. Git would then answer for that repository, where
/// nothing of this project is tracked. In a process of its own, because it
/// changes the environment.
#[test]
fn git_is_asked_about_this_project_whatever_the_environment_says() {
    const INNER: &str = "NKC_TEST_GIT_ENVIRONMENT";
    if std::env::var_os(INNER).is_some() {
        let fx = fixture();
        std::env::set_var("GIT_DIR", std::env::var_os("NKC_OTHER_REPO").unwrap());
        let r = run_scan(&fx);
        let blocks: Vec<_> = r
            .candidates
            .iter()
            .filter(|c| c.path.ends_with("tracked_app/build"))
            .map(|c| c.block)
            .collect();
        assert_eq!(blocks, [Some(BlockReason::TrackedByGit)]);
        return;
    }
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init", "-q"]);
    let inner = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "git_is_asked_about_this_project_whatever_the_environment_says",
        ])
        .env(INNER, "1")
        .env("NKC_OTHER_REPO", other.path().join(".git"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&inner.stdout);
    assert!(inner.status.success(), "{text}");
}

#[test]
fn installers_are_listed_and_checked_again_before_removal() {
    let fx = fixture();
    let h = &fx.home;
    let downloads = h.join("Downloads");
    for p in [
        "Downloads/Editor.dmg",
        "Downloads/changed.pkg",
        "Downloads/sub/Tool-Setup.exe",
        "Desktop/os.iso",
        "Downloads/portable.exe",
        "Downloads/photos.zip",
        "Downloads/sub/deeper/far.dmg",
        "Downloads/Some.app/inner.pkg",
        "Documents/saved.dmg",
        "Pictures/elsewhere.dmg",
        "in-home.pkg",
        "Downloads/film.mp4.crdownload",
        "Downloads/now.mp4.crdownload",
    ] {
        write(&h.join(p), 5_000);
    }
    open_for_times(&downloads.join("film.mp4.crdownload"))
        .set_modified(SystemTime::now() - Duration::from_secs(10 * 86_400))
        .unwrap();
    let r = run_scan(&fx);
    let mut names: Vec<&str> = r
        .candidates
        .iter()
        .filter(|c| c.kind == CandidateKind::Installer)
        .map(|c| c.label.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "Editor.dmg",
            "Tool-Setup.exe",
            "changed.pkg",
            "film.mp4.crdownload",
            "in-home.pkg",
            "os.iso",
            "saved.dmg"
        ]
    );
    let editor = find(&r, &downloads.join("Editor.dmg")).unwrap();
    assert_eq!(editor.risk, Risk::Review);
    assert!(editor.size.reclaimable >= 5_000);

    let guard = Guard::new(h);
    let rules = RuleSet::builtin();
    // A different file under the same name.
    let changed = find(&r, &downloads.join("changed.pkg")).unwrap();
    write(&changed.path, 6_000);
    let out = delete(&fx, &guard, &rules, changed);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
    // Pointed at files that are no installers, or elsewhere.
    for p in [
        "Downloads/photos.zip",
        "Downloads/now.mp4.crdownload",
        "Pictures/elsewhere.dmg",
    ] {
        let mut c = editor.clone();
        c.path = h.join(p);
        c.modified = None;
        let out = delete(&fx, &guard, &rules, &c);
        assert!(matches!(out, Outcome::Skipped(_)), "{p}: {out:?}");
        assert!(c.path.exists());
    }

    assert_eq!(delete(&fx, &guard, &rules, editor), Outcome::Deleted);
    assert!(!editor.path.exists());
    assert!(downloads.join("photos.zip").exists());
}

#[cfg(unix)]
#[test]
fn says_when_downloads_cannot_be_opened() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture();
    let downloads = fx.home.join("Downloads");
    write(&downloads.join("a.dmg"), 5_000);
    let mode = |m| fs::set_permissions(&downloads, fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    let r = run_scan(&fx);
    let readable = fs::read_dir(&downloads).is_ok(); // when run as root
    mode(0o755);
    if !readable {
        assert_eq!(r.unreadable_downloads, [downloads]);
    }
    // A folder that does not exist (Desktop here) is not a problem.
    assert!(run_scan(&fx).unreadable_downloads.is_empty());
}

/// Opens a real disk image, made for this test.
#[cfg(target_os = "macos")]
#[test]
fn an_open_disk_image_is_kept() {
    let fx = fixture();
    let image = fx.home.join("Downloads/open.dmg");
    fs::create_dir_all(image.parent().unwrap()).unwrap();
    let hdiutil = |args: &[&str]| {
        let out = Command::new("/usr/bin/hdiutil")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let path = image.to_str().unwrap();
    hdiutil(&["create", "-size", "1m", "-layout", "NONE", path]);
    let device = hdiutil(&["attach", "-nomount", path]);

    let open = run_scan(&fx);
    let mut c = find(&open, &image).unwrap().clone();
    let block = c.block.take();
    let while_open = delete(&fx, &Guard::new(&fx.home), &RuleSet::builtin(), &c);
    hdiutil(&["detach", device.trim()]);

    assert_eq!(block, Some(BlockReason::Mounted));
    assert!(matches!(while_open, Outcome::Skipped(_)), "{while_open:?}");
    let out = delete(&fx, &Guard::new(&fx.home), &RuleSet::builtin(), &c);
    assert_eq!(out, Outcome::Deleted);
}

#[test]
fn ai_tools_report_usage_and_clean_only_their_caches() {
    let tmp = tempfile::tempdir().unwrap();
    let h = canonical(tmp.path()).unwrap().join("home");
    write(&h.join(".claude/debug/log.txt"), 4_000);
    write(&h.join(".claude/projects/app/session.jsonl"), 20_000);
    write(&h.join(".claude/settings.json"), 100);
    write(&h.join("Library/Caches/claude-cli-nodejs/mcp.log"), 6_000);

    let mut cfg = ScanConfig::for_home(&h);
    cfg.include_projects = false;
    let base = BaseDirs::rooted_at(&h);
    let rules = RuleSet::builtin();
    let r = scan(&rules, &cfg, &base, &AtomicBool::new(false), &|_| {});

    // Only tools with folders on disk are reported.
    assert_eq!(r.tools.len(), 1, "{:#?}", r.tools);
    let t = &r.tools[0];
    assert_eq!(t.id, "claude_code");
    assert_eq!(t.paths.len(), 2);
    assert_eq!(t.size.files, 4);
    assert!(t.size.apparent >= 30_100);

    let debug = find(&r, &h.join(".claude/debug")).unwrap().clone();
    assert_eq!(debug.risk, Risk::Safe);
    assert_eq!(debug.tool.as_deref(), Some("claude_code"));
    let sessions = find(&r, &h.join(".claude/projects")).unwrap().clone();
    assert_eq!(sessions.risk, Risk::Review);
    assert!(find(&r, &h.join("Library/Caches/claude-cli-nodejs")).is_some());
    // Plain developer caches carry no tool.
    assert!(r
        .candidates
        .iter()
        .filter(|c| c.tool.is_none())
        .all(|c| c.kind == CandidateKind::GlobalCache && !c.path.starts_with(h.join(".claude"))));

    // The tool folder itself can never be removed, even through a tampered candidate.
    let mut whole = debug.clone();
    whole.path = h.join(".claude");
    let guard = Guard::new(&h);
    let cleaner = Cleaner {
        rules: &rules,
        base: &base,
        guard: &guard,
    };
    let opts = CleanOptions {
        mode: CleanMode::Delete,
        audit_log: None,
        allow_commands: false,
        min_age_days: 7,
    };
    let rep = cleaner.execute(&[debug, whole], &opts, &AtomicBool::new(false), &|_| {});
    assert!(matches!(rep.items[0].outcome, Outcome::Deleted), "{rep:#?}");
    assert!(
        matches!(rep.items[1].outcome, Outcome::Skipped(_)),
        "{rep:#?}"
    );
    assert!(!h.join(".claude/debug").exists());
    assert!(h.join(".claude/projects/app/session.jsonl").exists());
    assert!(h.join(".claude/settings.json").exists());
}

/// On a disk that ignores letter case, the target `build` is also the
/// committed folder `Build`.
#[test]
fn tracked_folder_with_other_letter_case_is_blocked() {
    let tmp = tempfile::tempdir().unwrap();
    let h = canonical(tmp.path()).unwrap().join("home");
    let app = h.join("code").join("app");
    write(&app.join("pubspec.yaml"), 10);
    write(&app.join("Build/keep.txt"), 100);
    git(&app, &["init", "-q"]);
    git(&app, &["add", "."]);
    git(&app, &["commit", "-q", "-m", "init"]);
    age(&app, 30);
    if !app.join("build").exists() {
        return; // case-sensitive disk: `Build` is not a target at all
    }

    let mut cfg = ScanConfig::for_home(&h);
    cfg.include_caches = false;
    let base = BaseDirs::rooted_at(&h);
    let rules = RuleSet::builtin();
    let r = scan(&rules, &cfg, &base, &AtomicBool::new(false), &|_| {});
    assert_eq!(r.candidates.len(), 1, "{:#?}", r.candidates);
    let mut c = r.candidates[0].clone();
    assert_eq!(c.block, Some(BlockReason::TrackedByGit));

    // The cleaner checks again by itself.
    c.block = None;
    let guard = Guard::new(&h);
    let cleaner = Cleaner {
        rules: &rules,
        base: &base,
        guard: &guard,
    };
    let opts = CleanOptions {
        mode: CleanMode::DryRun,
        audit_log: None,
        allow_commands: false,
        min_age_days: 7,
    };
    assert_eq!(
        cleaner.validate(&c, &opts),
        Err(BlockReason::TrackedByGit.describe().into())
    );
}

/// `obj` (.NET) and `Obj` (Unity) are one folder where letter case is ignored.
#[test]
fn one_folder_claimed_by_two_rules_is_listed_once() {
    let tmp = tempfile::tempdir().unwrap();
    let h = canonical(tmp.path()).unwrap().join("home");
    let game = h.join("code").join("game");
    write(&game.join("game.sln"), 10);
    write(&game.join("ProjectSettings/ProjectVersion.txt"), 10);
    write(&game.join("Obj/x"), 5_000);
    age(&game, 30);
    let mut cfg = ScanConfig::for_home(&h);
    cfg.include_caches = false;
    let base = BaseDirs::rooted_at(&h);
    let r = scan(
        &RuleSet::builtin(),
        &cfg,
        &base,
        &AtomicBool::new(false),
        &|_| {},
    );
    assert_eq!(r.candidates.len(), 1, "{:#?}", r.candidates);
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn old_project(h: &Path) -> PathBuf {
        let app = h.join("code").join("app");
        write(&app.join("pubspec.yaml"), 10);
        write(&app.join("build").join("out.bin"), 5_000);
        age(&app, 30);
        app
    }

    fn clean(h: &Path, mode: CleanMode) -> Outcome {
        let mut cfg = ScanConfig::for_home(h);
        cfg.include_caches = false;
        let base = BaseDirs::rooted_at_windows(h);
        let rules = RuleSet::builtin();
        let r = scan(&rules, &cfg, &base, &AtomicBool::new(false), &|_| {});
        assert_eq!(r.candidates.len(), 1, "{:#?}", r.candidates);
        let guard = Guard::new(h);
        let cleaner = Cleaner {
            rules: &rules,
            base: &base,
            guard: &guard,
        };
        let opts = CleanOptions {
            mode,
            audit_log: None,
            allow_commands: false,
            min_age_days: 7,
        };
        let rep = cleaner.execute(&r.candidates, &opts, &AtomicBool::new(false), &|_| {});
        rep.items[0].outcome.clone()
    }

    #[test]
    fn deletes_read_only_files() {
        let tmp = tempfile::tempdir().unwrap();
        let h = canonical(tmp.path()).unwrap().join("home");
        let app = old_project(&h);
        let f = app.join("build").join("out.bin");
        let mut perm = fs::metadata(&f).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&f, perm).unwrap();
        assert_eq!(clean(&h, CleanMode::Delete), Outcome::Deleted);
        assert!(!app.join("build").exists());
    }

    #[test]
    fn a_file_in_use_is_reported_and_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let h = canonical(tmp.path()).unwrap().join("home");
        let f = old_project(&h).join("build").join("out.bin");
        // No sharing: nobody else may open or delete the file.
        let _open = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&f)
            .unwrap();
        for mode in [CleanMode::Delete, CleanMode::Trash] {
            match clean(&h, mode) {
                Outcome::Failed(why) => assert!(why.contains("in use"), "{mode:?}: {why}"),
                o => panic!("{mode:?}: expected a failure, got {o:?}"),
            }
            assert!(f.exists());
        }
    }
}

#[test]
fn system_junk_leaves_profiles_and_can_be_left_out() {
    let fx = fixture();
    let h = &fx.home;
    // The same layout on every OS: a rule of its own for this test.
    let rules = RuleSet::parse(
        "[[cache]]\nid='browser.x'\nname='X cache'\ngroup='system'\npaths=['{config}/X']\n\
         inside=['Cache']\nrisk='safe'\n",
        "test",
    )
    .unwrap();
    rules.validate().unwrap();
    let base = BaseDirs::rooted_at(h);
    let profile = base.config.join("X");
    write(&profile.join("Cache/data"), 9_000);
    write(&profile.join("Cookies"), 100);

    let mut cfg = ScanConfig::for_home(h);
    cfg.include_projects = false;
    cfg.include_caches = false;
    let look = |cfg: &ScanConfig| scan(&rules, cfg, &base, &AtomicBool::new(false), &|_| {});
    let r = look(&cfg);
    let c = find(&r, &profile.join("Cache")).unwrap();
    assert_eq!(c.kind, CandidateKind::SystemJunk);
    let out = delete(&fx, &Guard::new(h), &rules, c);
    assert_eq!(out, Outcome::Deleted);
    assert!(profile.join("Cookies").exists());

    write(&profile.join("Cache/data"), 9_000);
    cfg.include_system = false;
    assert!(find(&look(&cfg), &profile.join("Cache")).is_none());
}

#[test]
fn only_what_is_old_is_removed_and_the_folder_stays() {
    let fx = fixture();
    let h = &fx.home;
    let mut rules = RuleSet::parse(
        "[[cache]]\nid='system.x'\nname='Old'\ngroup='system'\n\
         paths=['~/tmp','~/tmp/reports']\nolder_than_days=7\nrisk='caution'\n",
        "test",
    )
    .unwrap();
    rules.validate().unwrap();
    let tmp = h.join("tmp");
    for p in ["app/a/b", "single", "new/a", "reports/r1"] {
        write(&tmp.join(p), 5_000);
    }
    let base = BaseDirs::rooted_at(h);
    let mut cfg = ScanConfig::for_home(h);
    cfg.include_projects = false;
    let look = |rules: &RuleSet| scan(rules, &cfg, &base, &AtomicBool::new(false), &|_| {});
    // Everything was written just now, whatever date it is given.
    age(&tmp, 60);
    assert!(find(&look(&rules), &tmp).is_none());

    // No program can make a file look as if it was put here long ago, so let
    // the limit be now, and one file newer than that.
    rules.caches[0].older_than_days = Some(0);
    open_for_times_to_write(&tmp.join("new/a"))
        .set_modified(SystemTime::now() + Duration::from_secs(86_400))
        .unwrap();
    let r = look(&rules);
    let c = find(&r, &tmp).unwrap();
    assert!(c.size.reclaimable >= 10_000 && c.size.files == 2, "{c:?}");

    let guard = Guard::new(h);
    let protected = Guard::new(h).with_protected(&[tmp.join("app")]);
    delete(&fx, &protected, &rules, c);
    assert!(tmp.join("app/a/b").exists() && !tmp.join("single").exists());

    assert_eq!(delete(&fx, &guard, &rules, c), Outcome::Deleted);
    assert!(!tmp.join("app").exists());
    assert!(tmp.join("new/a").exists());
    assert!(tmp.join("reports/r1").exists(), "has an entry of its own");
    let out = delete(&fx, &guard, &rules, c);
    assert!(matches!(out, Outcome::Skipped(_)), "{out:?}");
    assert!(tmp.is_dir());
}

fn open_for_times_to_write(p: &Path) -> fs::File {
    fs::OpenOptions::new().write(true).open(p).unwrap()
}
