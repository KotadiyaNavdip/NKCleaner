mod doctor;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use nkc_core::apps::{self, Places};
use nkc_core::clean::{
    default_audit_log, AuditLog, CleanEvent, CleanMode, CleanOptions, Cleaner, Outcome,
};
use nkc_core::duplicates::{self, Suspects};
use nkc_core::explore::{Entry, ExploreOptions, ExploreProgress, Tree};
use nkc_core::guard::Guard;
use nkc_core::health::{assess, Sensors};
use nkc_core::paths::{days_ago, wrong_user, BaseDirs};
use nkc_core::rules::RuleSet;
use nkc_core::scan::{scan, ScanConfig, ScanEvent, ScanReport};
use nkc_core::settings::{rules_dir, settings_file, Settings};
use nkc_core::startup;
use nkc_core::status::{Monitor, FIRST_WAIT};
use nkc_core::trash_can;
use nkc_core::{BlockReason, Candidate, CandidateKind, Risk};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(
    name = "nkc",
    version,
    about = "NKCleaner: find and clean developer build artifacts and caches"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Scan and report what can be cleaned. Changes nothing.
    Scan {
        #[command(flatten)]
        scan: ScanArgs,
        /// Print the full report as JSON.
        #[arg(long)]
        json: bool,
        /// Hide rows smaller than this many megabytes.
        #[arg(long, default_value_t = 1.0)]
        min_size_mb: f64,
    },
    /// Clean candidates up to a risk level. Dry run unless --yes is given.
    Clean {
        #[command(flatten)]
        scan: ScanArgs,
        /// Highest risk level to clean.
        #[arg(long, value_enum, default_value_t = RiskArg::Safe)]
        max_risk: RiskArg,
        /// Only these ecosystems / cache groups (e.g. flutter,node,xcode).
        /// Installer files need `--only installer --max-risk review`, unfinished
        /// downloads `--only unfinished_download --max-risk review`.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Also clean projects changed within --min-age-days.
        #[arg(long)]
        include_recent: bool,
        /// Actually remove (otherwise a dry run).
        #[arg(long)]
        yes: bool,
        /// Delete permanently instead of moving to the Trash.
        #[arg(long)]
        delete: bool,
        /// Allow rules that run a tool command (e.g. `xcrun simctl delete unavailable`).
        #[arg(long)]
        allow_commands: bool,
    },
    /// Show what takes up space in a folder. Changes nothing.
    Disk {
        /// Folder to measure (default: your home folder).
        path: Option<PathBuf>,
        /// Of the largest files, only those not changed for this many days.
        #[arg(long, value_name = "DAYS")]
        older_than: Option<u32>,
        /// Also look for files with the same contents. Reads them, so it takes
        /// longer. Leaves out projects, hidden folders and app data.
        #[arg(long)]
        duplicates: bool,
        /// Print as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show what is in the Trash or Recycle Bin, or empty it.
    Trash {
        /// Remove everything in it for good. Asks for --yes as well.
        #[arg(long)]
        empty: bool,
        #[arg(long, requires = "empty")]
        yes: bool,
    },
    /// List installed apps, or show what removing one of them would involve.
    Apps {
        /// The ID of an app, from the list.
        id: Option<String>,
        /// Remove it. Asks for --yes as well.
        #[arg(long, requires = "id")]
        remove: bool,
        #[arg(long, requires = "remove")]
        yes: bool,
        /// Also move this file or folder it leaves behind to the Trash
        /// (repeatable). Only what is shown for the app counts.
        #[arg(long, requires = "remove")]
        leftover: Vec<PathBuf>,
    },
    /// List what starts when you sign in, or switch one of your items on or off.
    Startup {
        /// The ID of an item, from the list.
        #[arg(requires = "switch")]
        id: Option<String>,
        /// Do not start it any more, from the next time you sign in.
        #[arg(long, group = "switch", requires = "id")]
        off: bool,
        /// Start it again.
        #[arg(long, group = "switch", requires = "id")]
        on: bool,
    },
    /// Show battery, heat and what there is to look at. Changes nothing.
    Health {
        /// Print as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show disk volumes and free space.
    Volumes,
    /// List the active rules.
    Rules,
    /// Show what NKCleaner finds on this computer, to report a problem.
    /// Changes nothing.
    Doctor,
}

#[derive(Args)]
struct ScanArgs {
    /// Folders to search for projects (default: your home folder).
    roots: Vec<PathBuf>,
    /// Mark projects modified within this many days as recent.
    #[arg(long, default_value_t = 7)]
    min_age_days: u64,
    /// Skip global developer caches.
    #[arg(long)]
    no_caches: bool,
    /// Skip browser and app caches, logs and temporary files.
    #[arg(long)]
    no_system: bool,
    /// Skip installer files and unfinished downloads.
    #[arg(long)]
    no_installers: bool,
    /// Skip project artifacts.
    #[arg(long)]
    no_projects: bool,
    /// Extra folder to exclude (repeatable).
    #[arg(long)]
    exclude: Vec<PathBuf>,
    /// Directory of extra rule files (*.toml).
    #[arg(long)]
    rules_dir: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum RiskArg {
    Safe,
    Caution,
    Review,
}

impl From<RiskArg> for Risk {
    fn from(r: RiskArg) -> Self {
        match r {
            RiskArg::Safe => Risk::Safe,
            RiskArg::Caution => Risk::Caution,
            RiskArg::Review => Risk::Review,
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Scan {
            scan,
            json,
            min_size_mb,
        } => {
            let ctx = Ctx::new(&scan)?;
            let report = ctx.scan(&scan, !json);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_report(&report, &ctx.base, (min_size_mb * 1e6) as u64);
            }
        }
        Cmd::Clean {
            scan,
            max_risk,
            only,
            include_recent,
            yes,
            delete,
            allow_commands,
        } => {
            if let Some(why) = wrong_user() {
                bail!(why);
            }
            let ctx = Ctx::new(&scan)?;
            let report = ctx.scan(&scan, true);
            let max: Risk = max_risk.into();
            let selected: Vec<Candidate> = report
                .candidates
                .into_iter()
                .filter(|c| c.is_cleanable() && c.risk <= max)
                .filter(|c| include_recent || !c.recent)
                // Installers are the user's own files: only when asked for.
                .filter(|c| match only.is_empty() {
                    true => c.kind != CandidateKind::Installer,
                    false => only.iter().any(|o| o == &c.ecosystem),
                })
                .collect();
            if selected.is_empty() {
                println!("Nothing to clean.");
                return Ok(());
            }
            let mode = match (yes, delete) {
                (false, _) => CleanMode::DryRun,
                (true, false) => CleanMode::Trash,
                (true, true) => CleanMode::Delete,
            };
            let guard = Guard::new(&ctx.base.home).with_protected(&ctx.protected);
            let cleaner = Cleaner {
                rules: &ctx.rules,
                base: &ctx.base,
                guard: &guard,
            };
            let opts = CleanOptions {
                mode,
                audit_log: default_audit_log(),
                allow_commands,
                min_age_days: scan.min_age_days,
            };
            let home = ctx.base.home.clone();
            let rep = cleaner.execute(&selected, &opts, &AtomicBool::new(false), &|ev| {
                if let CleanEvent::Item { item, .. } = ev {
                    let (tag, note) = match &item.outcome {
                        Outcome::WouldRemove => ("would remove", String::new()),
                        Outcome::Trashed => ("trashed", String::new()),
                        Outcome::Deleted => ("deleted", String::new()),
                        Outcome::CommandRan => ("ran command", String::new()),
                        Outcome::Skipped(w) => ("skipped", format!("  ({w})")),
                        Outcome::Failed(w) => ("FAILED", format!("  ({w})")),
                    };
                    println!(
                        "{:>12}  {:>9}  {}{}",
                        tag,
                        human(item.bytes),
                        short(&item.path, &home),
                        note
                    );
                }
            });
            println!();
            match mode {
                CleanMode::DryRun => println!(
                    "Dry run: {} would be freed from {} items. Re-run with --yes to move them to the Trash.",
                    human(rep.freed_bytes),
                    rep.items.len() - rep.skipped
                ),
                _ => println!(
                    "Freed {} ({} failed, {} skipped).{}",
                    human(rep.freed_bytes),
                    rep.failed,
                    rep.skipped,
                    if mode == CleanMode::Trash { " Items are in the Trash until you empty it." } else { "" }
                ),
            }
        }
        Cmd::Disk {
            path,
            older_than,
            duplicates,
            json,
        } => disk(path, older_than, duplicates, json)?,
        Cmd::Trash { empty, yes } => trash(empty, yes)?,
        Cmd::Apps { id: None, .. } => list_apps()?,
        Cmd::Apps {
            id: Some(id),
            remove,
            yes,
            leftover,
        } => remove_app(&id, remove && yes, &leftover)?,
        Cmd::Startup { id: None, .. } => list_startup_items()?,
        Cmd::Startup {
            id: Some(id), on, ..
        } => {
            if let Some(why) = wrong_user() {
                bail!(why);
            }
            startup::switch(&dirs_home()?, &id, on).map_err(anyhow::Error::msg)?;
            println!(
                "Switched {}, from the next time you sign in.",
                if on { "on" } else { "off" }
            );
        }
        Cmd::Health { json } => show_health(json)?,
        Cmd::Volumes => {
            for v in nkc_core::volumes() {
                let used = v.total_bytes.saturating_sub(v.available_bytes);
                println!(
                    "{:<24} {:>9} used of {:>9}  ({:>9} free)  {}",
                    v.mount_point.display(),
                    human(used),
                    human(v.total_bytes),
                    human(v.available_bytes),
                    v.file_system
                );
            }
        }
        Cmd::Doctor => {
            let base = BaseDirs::from_system().context("cannot determine the home folder")?;
            print!("{}", doctor::report(&base));
        }
        Cmd::Rules => {
            let rules = RuleSet::builtin();
            println!("Project rules:");
            for p in &rules.projects {
                let targets: Vec<String> = p
                    .artifacts
                    .iter()
                    .map(|a| format!("{} ({})", a.target, a.risk.as_str()))
                    .collect();
                println!(
                    "  {:<10} markers {:?}\n             {}",
                    p.id,
                    p.markers,
                    targets.join(", ")
                );
            }
            println!("\nCache rules (this OS):");
            for c in rules
                .caches
                .iter()
                .filter(|c| c.applies_here() && c.tool.is_none())
            {
                println!(
                    "  {:<30} {:<8} {}",
                    c.id,
                    c.risk.as_str(),
                    c.paths.join(", ")
                );
            }
            println!("\nAI tools (this OS):");
            for t in rules.tools.iter().filter(|t| t.applies_here()) {
                println!("  {:<30} {}", t.name, t.data.join(", "));
                for c in rules
                    .caches
                    .iter()
                    .filter(|c| c.applies_here() && c.tool.as_ref() == Some(&t.id))
                {
                    println!(
                        "    {:<28} {:<8} {}",
                        c.id,
                        c.risk.as_str(),
                        c.paths.join(", ")
                    );
                }
            }
        }
    }
    Ok(())
}

fn list_startup_items() -> Result<()> {
    for i in startup::items(&dirs_home()?).map_err(anyhow::Error::msg)? {
        println!(
            "{:<4} {}{}\n     {}{}",
            if i.on { "on" } else { "off" },
            i.name,
            if i.missing {
                "  (its program is gone)"
            } else {
                ""
            },
            i.id,
            i.locked
                .map(|l| format!("  VIEW ONLY: {l}"))
                .unwrap_or_default()
        );
    }
    Ok(())
}

fn show_health(json: bool) -> Result<()> {
    let mut monitor = Monitor::new().map_err(anyhow::Error::msg)?;
    let mut sensors = Sensors::default();
    std::thread::sleep(FIRST_WAIT);
    let (status, machine) = (monitor.read(), sensors.read());
    let health = assess(&status, &machine, &dirs_home()?);
    if json {
        let out = serde_json::json!({ "health": health, "machine": machine });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    println!("Health: {} of 100", health.score);
    for f in &health.findings {
        println!("  -{:<3} {}", f.points, f.text);
    }
    println!();
    doctor::machine_lines(&machine)
        .iter()
        .for_each(|l| println!("{l}"));
    Ok(())
}

fn app_context() -> Result<(Places, Guard)> {
    let home = dirs_home()?;
    let protected = Settings::load(&settings_file(&home))?.protected;
    let guard = Guard::new(&home).with_protected(&protected);
    Ok((Places::for_home(&home), guard))
}

fn list_apps() -> Result<()> {
    let (places, guard) = app_context()?;
    for a in apps::installed(&places, &guard) {
        println!(
            "{:>9}  {} {}\n           {}{}",
            human(a.bytes),
            a.name,
            a.version.unwrap_or_default(),
            a.id,
            a.block.map(|b| format!("  KEPT: {b}")).unwrap_or_default()
        );
    }
    Ok(())
}

fn remove_app(id: &str, really: bool, leftovers: &[PathBuf]) -> Result<()> {
    let (places, guard) = app_context()?;
    let plan = apps::plan(id, &places, &guard).map_err(anyhow::Error::msg)?;
    if let Some(note) = &plan.note {
        println!("{note}");
    }
    if !plan.also_removed.is_empty() {
        println!("Goes along with it: {}", plan.also_removed.join(", "));
    }
    for l in &plan.leftovers {
        println!(
            "{:>9}  {}{}{}{}",
            l.size.map_or("?".into(), |s| human(s.physical)),
            l.path.display(),
            if l.by_id { "" } else { "  (same name)" },
            if l.data { "  (settings or data)" } else { "" },
            l.block
                .as_ref()
                .map(|b| format!("  KEPT: {b}"))
                .unwrap_or_default()
        );
    }
    if let Some(p) = &plan.other_copy {
        println!("Its data stays, because of {}", p.display());
    }
    if !really {
        println!("Nothing was removed. Add --remove --yes to remove the app.");
        return Ok(());
    }
    let done = apps::uninstall(
        id,
        leftovers,
        &plan.also_removed,
        &places,
        &guard,
        &AtomicBool::new(false),
        &mut AuditLog::open(default_audit_log().as_deref()),
    )
    .map_err(anyhow::Error::msg)?;
    for item in &done {
        println!("{}: {:?}", item.path.display(), item.outcome);
    }
    match done.first().map(|i| &i.outcome) {
        Some(Outcome::Failed(_) | Outcome::Skipped(_)) => bail!("the app was not removed"),
        _ => Ok(()),
    }
}

fn trash(empty: bool, yes: bool) -> Result<()> {
    let info = trash_can::info().map_err(anyhow::Error::msg)?;
    println!("{} items, {}", info.items, human(info.bytes));
    if !empty || info.items == 0 {
        return Ok(());
    }
    if !yes {
        println!("Add --yes to remove them for good. Nobody can restore them after that.");
        return Ok(());
    }
    let protected = Settings::load(&settings_file(&dirs_home()?))?.protected;
    let done = trash_can::empty(&protected, &AtomicBool::new(false), default_audit_log())
        .map_err(anyhow::Error::msg)?;
    println!("Freed {}.", human(done.bytes));
    if let Some(problem) = done.problem {
        bail!("{} items are still there: {problem}", done.left);
    }
    Ok(())
}

fn disk(
    path: Option<PathBuf>,
    older_than: Option<u32>,
    with_duplicates: bool,
    json: bool,
) -> Result<()> {
    let home = dirs_home()?;
    let root = path.unwrap_or_else(|| home.clone());
    let progress = |p: ExploreProgress| {
        if !json {
            eprint!("\rMeasuring… {} files, {}", p.files, human(p.bytes));
            let _ = std::io::stderr().flush();
        }
    };
    let tree = Tree::scan(
        &root,
        &ExploreOptions::new(&home),
        &AtomicBool::new(false),
        &progress,
    )
    .map_err(anyhow::Error::msg)?
    .context("cancelled")?;
    let top = tree.folder(tree.root()).context("cannot open the folder")?;
    let largest = tree.largest(10, older_than.map(days_ago));
    let duplicates = match with_duplicates {
        true => Some(find_duplicates(&tree, &home, !json)?),
        false => None,
    };
    if json {
        let mut out = serde_json::json!({ "folder": top, "largest_files": largest });
        if let Some(d) = &duplicates {
            out["duplicates"] = serde_json::to_value(d)?;
        }
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    eprint!("\r\x1b[2K");
    let size = |e: &Entry| match e.measured {
        true => human(e.bytes),
        false => "?".into(),
    };
    println!("{:>9}  {}", human(top.bytes), short(&top.path, &home));
    println!();
    for e in &top.entries {
        let name = e.path.file_name().unwrap_or_default().to_string_lossy();
        let note = match (e.measured, e.partial) {
            (false, _) => "  (not measured)",
            (true, true) => "  (some folders inside not measured)",
            _ => "",
        };
        println!("{:>9}  {name}{note}", size(e));
    }
    if top.small_count > 0 {
        println!(
            "{:>9}  {} smaller items",
            human(top.small_bytes),
            top.small_count
        );
    }
    if !largest.is_empty() {
        match older_than {
            Some(days) => println!("\nLARGEST FILES not changed for {days} days"),
            None => println!("\nLARGEST FILES"),
        }
        for e in &largest {
            println!("{:>9}  {}", size(e), short(&e.path, &home));
        }
    }
    if let Some(groups) = &duplicates {
        let gain = groups.iter().map(|g| g.gain).sum();
        println!("\nDUPLICATES: {} can be freed", human(gain));
        for g in groups {
            println!("{:>9}  {} copies", human(g.gain), g.copies.len());
            for c in &g.copies {
                println!("{:>9}    {}", "", short(&c.path, &home));
            }
        }
    }
    Ok(())
}

fn find_duplicates(tree: &Tree, home: &Path, progress: bool) -> Result<Vec<duplicates::Group>> {
    let protected = Settings::load(&settings_file(home))?.protected;
    let guard = Guard::new(home).with_protected(&protected);
    let rules = RuleSet::with_user_rules(&rules_dir(home))?;
    let show = |p: duplicates::Progress| {
        if progress && p.total > 0 {
            eprint!(
                "\r\x1b[2KComparing… {} of {}",
                human(p.done),
                human(p.total)
            );
            let _ = std::io::stderr().flush();
        }
    };
    let found = Suspects::of(tree)
        .compare(&rules, &guard, &AtomicBool::new(false), &show)
        .context("cancelled")?;
    Ok(found.groups(tree, &guard))
}

fn dirs_home() -> Result<PathBuf> {
    Ok(BaseDirs::from_system()
        .context("cannot determine the home folder")?
        .home)
}

struct Ctx {
    rules: RuleSet,
    base: BaseDirs,
    /// Folders protected in the app's Settings.
    protected: Vec<PathBuf>,
}

impl Ctx {
    fn new(a: &ScanArgs) -> Result<Self> {
        let base = BaseDirs::from_system().context("cannot determine the home folder")?;
        let rules = match &a.rules_dir {
            Some(d) => RuleSet::with_user_rules(d)?,
            None => RuleSet::with_user_rules(&rules_dir(&base.home))?,
        };
        for r in &a.roots {
            if !r.is_dir() {
                bail!("{} is not a folder", r.display());
            }
        }
        let protected = Settings::load(&settings_file(&base.home))?.protected;
        Ok(Self {
            rules,
            base,
            protected,
        })
    }

    fn scan(&self, a: &ScanArgs, progress: bool) -> ScanReport {
        let mut cfg = ScanConfig::for_home(&self.base.home);
        if !a.roots.is_empty() {
            cfg.roots = a.roots.clone();
        }
        cfg.excludes.extend(a.exclude.iter().cloned());
        cfg.protected = self.protected.clone();
        cfg.min_age_days = a.min_age_days;
        cfg.include_caches = !a.no_caches;
        cfg.include_projects = !a.no_projects;
        cfg.include_system = !a.no_system;
        cfg.include_installers = !a.no_installers;
        let report = scan(
            &self.rules,
            &cfg,
            &self.base,
            &AtomicBool::new(false),
            &|ev| {
                if progress {
                    if let ScanEvent::Progress { dirs_scanned, .. } = ev {
                        eprint!("\rScanning… {dirs_scanned} folders");
                        let _ = std::io::stderr().flush();
                    }
                }
            },
        );
        if progress {
            eprint!("\r\x1b[2K");
        }
        report
    }
}

fn print_report(r: &ScanReport, base: &BaseDirs, min_bytes: u64) {
    let home = &base.home;
    let section = |title: &str, pick: &dyn Fn(&Candidate) -> bool| {
        let all: Vec<&Candidate> = r.candidates.iter().filter(|c| pick(c)).collect();
        let rows: Vec<&Candidate> = all
            .iter()
            .copied()
            .filter(|c| c.size.reclaimable >= min_bytes)
            .collect();
        let hidden = all.len() - rows.len();
        if all.is_empty() {
            return;
        }
        println!("{title}");
        println!("{:>9}  {:<7}  {:<34}  PATH", "SIZE", "RISK", "WHAT");
        for c in rows {
            let status = match (c.block, &c.command) {
                (Some(BlockReason::ReportOnly), _) => {
                    format!("  [shown only: {}]", c.regen.as_deref().unwrap_or_default())
                }
                (Some(b), _) => format!("  [kept: {}]", b.describe()),
                (None, _) if c.recent => "  [recent: the project was changed lately]".into(),
                (None, Some(cmd)) => {
                    format!("  [runs `{}`; size is an upper bound]", cmd.join(" "))
                }
                (None, None) => String::new(),
            };
            println!(
                "{:>9}  {:<7}  {:<34}  {}{}",
                human(c.size.reclaimable),
                c.risk.as_str(),
                truncate(&c.label, 34),
                short(&c.path, home),
                status
            );
        }
        if hidden > 0 {
            println!(
                "{:>9}  ({hidden} smaller items hidden; see --min-size-mb)",
                ""
            );
        }
        println!();
    };
    section("PROJECT ARTIFACTS", &|c| {
        c.kind == CandidateKind::ProjectArtifact
    });
    section("DEVELOPER CACHES", &|c| {
        c.kind == CandidateKind::GlobalCache && c.tool.is_none()
    });
    section("AI TOOL CACHES", &|c| c.tool.is_some());
    section("SYSTEM JUNK", &|c| c.kind == CandidateKind::SystemJunk);
    section("INSTALLERS", &|c| c.kind == CandidateKind::Installer);
    for p in &r.unreadable_downloads {
        println!(
            "Could not open {} to look for installers.\n",
            short(p, home)
        );
    }
    if !r.tools.is_empty() {
        println!("AI TOOLS");
        println!("{:>9}  {:>9}  {:<20}  FOLDERS", "ON DISK", "SAFE", "TOOL");
        for t in &r.tools {
            let safe: u64 = r
                .candidates
                .iter()
                .filter(|c| {
                    c.tool.as_deref() == Some(t.id.as_str())
                        && c.is_cleanable()
                        && c.risk == Risk::Safe
                })
                .map(|c| c.size.reclaimable)
                .sum();
            let paths: Vec<String> = t.paths.iter().map(|p| short(p, home)).collect();
            println!(
                "{:>9}  {:>9}  {:<20}  {}",
                human(t.size.physical),
                human(safe),
                truncate(&t.name, 20),
                paths.join(", ")
            );
        }
        println!();
    }
    println!(
        "{} projects, {} folders scanned in {:.1}s{}",
        r.projects.len(),
        r.dirs_scanned,
        r.duration_ms as f64 / 1000.0,
        if r.unreadable_dirs > 0 {
            format!(" ({} unreadable)", r.unreadable_dirs)
        } else {
            String::new()
        }
    );
    println!(
        "Recoverable: {} safe, {} including caution",
        human(r.recoverable(Risk::Safe)),
        human(r.recoverable(Risk::Caution))
    );
}

fn short(p: &std::path::Path, home: &std::path::Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => p.display().to_string(),
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n - 1).collect();
        format!("{t}…")
    }
}

fn human(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}
