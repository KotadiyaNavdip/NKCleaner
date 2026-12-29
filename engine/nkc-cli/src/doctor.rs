//! `nkc doctor`: what NKCleaner finds on this computer. Changes nothing.

use crate::human;
use nkc_core::apps;
use nkc_core::clean::can_trash;
use nkc_core::guard::Guard;
use nkc_core::paths::{current_os, has_full_disk_access, wrong_user, BaseDirs};
use nkc_core::programs;
use nkc_core::rules::RuleSet;
use nkc_core::running::RunningApps;
use nkc_core::settings::{rules_dir, settings_file, Settings};
use nkc_core::trash_can;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::Path;

/// The report, with the home folder shown as `~` so that it can be shared.
pub fn report(base: &BaseDirs) -> String {
    hide_home(&full_report(base), &base.home)
}

fn hide_home(text: &str, home: &Path) -> String {
    match home.to_str() {
        Some(h) if h.len() > 1 => text.replace(h, "~"),
        _ => text.to_string(),
    }
}

fn full_report(base: &BaseDirs) -> String {
    let mut o = String::new();
    let mut line = |s: String| writeln!(o, "{s}").expect("writing to a string");

    line(format!(
        "nkc {} on {} ({})",
        env!("CARGO_PKG_VERSION"),
        current_os(),
        std::env::consts::ARCH
    ));
    line(format!("User: {}", wrong_user().unwrap_or("ok")));
    if !has_full_disk_access() {
        line("Full Disk Access: no, so some folders cannot be measured".into());
    }

    line("\nFOLDERS".into());
    for (name, p) in [
        ("home", &base.home),
        ("cache", &base.cache),
        ("local", &base.local),
        ("config", &base.config),
        ("downloads", &base.downloads),
        ("desktop", &base.desktop),
        ("documents", &base.documents),
    ] {
        let missing = if p.is_dir() { "" } else { "  (not there)" };
        line(format!("  {name:<10} {}{missing}", p.display()));
    }

    line("\nSETTINGS".into());
    let settings = Settings::load(&settings_file(&base.home));
    let protected = match &settings {
        Ok(s) => {
            line(format!("  settings   ok, {} protected", s.protected.len()));
            s.protected.clone()
        }
        Err(e) => {
            line(format!("  settings   ERROR: {e}"));
            Vec::new()
        }
    };
    let rules = match RuleSet::with_user_rules(&rules_dir(&base.home)) {
        Ok(r) => {
            line("  rules      ok".into());
            r
        }
        Err(e) => {
            line(format!("  rules      ERROR: {e}"));
            RuleSet::builtin()
        }
    };

    line("\nCACHES FOUND".into());
    let guard = Guard::new(&base.home).with_protected(&protected);
    let here = || rules.caches.iter().filter(|c| c.applies_here());
    for rule in here() {
        for p in rule.resolve(base) {
            let check = match p.is_dir() {
                true => guard.check(&p, None),
                false => guard.check_file(&p),
            };
            let verdict = match check {
                _ if rule.report_only => "shown only".to_string(),
                _ if rule.older_than_days.is_some() => "only what is old in it".to_string(),
                Ok(_) => "ok".to_string(),
                Err(e) => format!("KEPT: {e}"),
            };
            line(format!("  {:<30} {}  {verdict}", rule.id, p.display()));
        }
    }

    line("\nPROGRAMS".into());
    let commands = here().filter_map(|r| r.command.as_ref()?.first());
    let names: BTreeSet<&str> = commands.map(String::as_str).chain(["git"]).collect();
    for name in names {
        let found = programs::find(name);
        let found = found.map_or("not found".into(), |p| p.display().to_string());
        line(format!("  {name:<10} {found}"));
    }

    line("\nOPEN APPS THAT RULES WAIT FOR".into());
    match RunningApps::now() {
        Err(e) => line(format!("  ERROR: {e}")),
        Ok(running) => {
            let open: BTreeSet<&str> = here()
                .flat_map(|r| &r.quit_first)
                .filter(|q| running.first_of(std::slice::from_ref(q)).is_some())
                .map(|q| q.app.as_str())
                .collect();
            match open.is_empty() {
                true => line("  none".into()),
                false => open.iter().for_each(|a| line(format!("  {a}"))),
            }
        }
    }

    // Only counts: which apps somebody has is their own business.
    line("\nINSTALLED APPS".into());
    let mut counts = BTreeMap::<&str, (usize, usize)>::new();
    for a in apps::installed(&apps::Places::for_home(&base.home), &guard) {
        let n = counts.entry(a.source.label().unwrap_or("app")).or_default();
        n.0 += 1;
        n.1 += usize::from(a.block.is_none());
    }
    for (source, (all, removable)) in counts {
        line(format!(
            "  {source:<16} {all}, of which {removable} can be removed now"
        ));
    }

    line("\nDISKS".into());
    for v in nkc_core::volumes() {
        line(format!(
            "  {:<24} {:>9} free of {:>9}  {}",
            v.mount_point.display(),
            human(v.available_bytes),
            human(v.total_bytes),
            v.file_system
        ));
    }
    line(match can_trash(&base.home) {
        Ok(()) => "\nTrash for the home folder: ok".into(),
        Err(e) => format!("\nTrash for the home folder: {e}"),
    });
    line(match trash_can::info() {
        Ok(t) => format!("In the Trash: {} items, {}", t.items, human(t.bytes)),
        Err(e) => format!("In the Trash: {e}"),
    });
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_does_not_name_the_user() {
        let base = BaseDirs::from_system().unwrap();
        let text = report(&base);
        assert!(text.contains("CACHES FOUND") && text.contains("DISKS"));
        assert!(!text.contains(base.home.to_str().unwrap()));
        assert_eq!(hide_home("/home/a/x", Path::new("/home/a")), "~/x");
    }
}
