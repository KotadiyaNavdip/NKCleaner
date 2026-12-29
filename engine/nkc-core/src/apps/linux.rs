//! Ubuntu and other Linux systems with apt: deb packages, Snaps, Flatpaks and
//! AppImages. Only an AppImage is a file that can go to the Trash. The others
//! are removed by the program that installed them, which asks for the password.

use super::packages::{self, DesktopFile};
use super::{add_named, remove_leftovers, App, Found, Leftover, Plan, Source, RULE_ID};
use crate::clean::{move_to_trash, AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::Guard;
use crate::paths::is_within;
use crate::programs::{self, output_within};
use crate::running::UsedPaths;
use crate::size::measure_path;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

const QUESTION_LIMIT: Duration = Duration::from_secs(60);
/// The user has to type a password first, and Snap may save a lot of data.
const REMOVE_LIMIT: Duration = Duration::from_secs(60 * 60);

const OWN_PACKAGE: &str = "nkcleaner";

/// Remove exactly what was asked for, whatever apt's settings say.
const SIMULATE: &[&str] = &[
    "/usr/bin/apt-get",
    "--simulate",
    "-o",
    "APT::Get::AutomaticRemove=false",
    "-o",
    "APT::Get::Purge=false",
    "remove",
    "--",
];

/// The folders to look in. Injectable for tests.
#[derive(Debug, Clone)]
pub struct Places {
    /// `.desktop` files of deb packages.
    menu: PathBuf,
    /// dpkg's lists of the files in each package.
    package_lists: PathBuf,
    snap_menu: PathBuf,
    snap_files: PathBuf,
    /// Where Flatpak installs apps, for this user and for all.
    flatpaks: [PathBuf; 2],
    /// Where Flatpak apps keep their data.
    flatpak_data: PathBuf,
    /// Folders that people keep AppImages in.
    appimages: Vec<PathBuf>,
    /// The user's own `.desktop` files.
    own_menu: PathBuf,
    autostart: PathBuf,
    /// Where apps keep data, and whether that is only a cache.
    data: Vec<(PathBuf, bool)>,
}

impl Places {
    pub fn for_home(home: &Path) -> Self {
        let base = crate::paths::BaseDirs::from_system()
            .filter(|b| b.home == home)
            .unwrap_or_else(|| crate::paths::BaseDirs::rooted_at_linux(home));
        Self {
            menu: "/usr/share/applications".into(),
            package_lists: "/var/lib/dpkg/info".into(),
            snap_menu: "/var/lib/snapd/desktop/applications".into(),
            snap_files: "/var/lib/snapd/snaps".into(),
            flatpaks: [
                base.local.join("flatpak/app"),
                "/var/lib/flatpak/app".into(),
            ],
            flatpak_data: home.join(".var/app"),
            appimages: vec![
                home.to_path_buf(),
                home.join("Applications"),
                home.join("AppImages"),
                base.downloads.clone(),
                base.desktop.clone(),
            ],
            own_menu: base.local.join("applications"),
            autostart: base.config.join("autostart"),
            data: vec![
                (base.config.clone(), false),
                (base.local.clone(), false),
                (base.cache.clone(), true),
            ],
        }
    }
}

pub(super) fn installed(places: &Places, guard: &Guard) -> Vec<App> {
    let used = UsedPaths::now().ok();
    all(places, guard, used.as_ref())
        .into_iter()
        .map(|f| f.app)
        .collect()
}

fn all(places: &Places, guard: &Guard, used: Option<&UsedPaths>) -> Vec<Found> {
    type List = fn(&Places, &Guard, Option<&UsedPaths>) -> Vec<Found>;
    [debs as List, snaps, flatpaks, appimages]
        .into_par_iter()
        .flat_map(|list| list(places, guard, used))
        .collect()
}

/// Run a program and return what it prints, if it succeeds.
fn ask(cmd: &[&str]) -> Option<String> {
    let out = run(cmd, QUESTION_LIMIT).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run(cmd: &[&str], limit: Duration) -> Result<Output, String> {
    let words: Vec<String> = cmd.iter().map(|c| c.to_string()).collect();
    let mut c = match cmd[0].starts_with('/') {
        true => {
            let mut c = crate::paths::background_command(cmd[0]);
            c.args(&cmd[1..]);
            c
        }
        false => programs::command(&words).ok_or(format!("{} is not installed", cmd[0]))?,
    };
    // The answers are read by this program, so they must not be translated.
    c.env("LC_ALL", "C.UTF-8").env_remove("LANGUAGE");
    output_within(&mut c, limit).map_err(|e| format!("{}: {e}", cmd[0]))
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The `.desktop` files in `dir`, with their names without the ending.
fn menu_entries(dir: &Path) -> Vec<(PathBuf, DesktopFile)> {
    files_in(dir)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "desktop"))
        .filter_map(|p| {
            let text = std::fs::read(&p).ok()?;
            let file = packages::desktop_file(&String::from_utf8_lossy(&text))?;
            Some((p, file))
        })
        .collect()
}

const RUNNING: &str = "it is running; close it first";
const UNKNOWN: &str = "cannot tell if it is running; try again";

fn blocked_by_use(used: Option<&UsedPaths>, is_its: impl Fn(&Path) -> bool) -> Option<String> {
    match used {
        None => Some(UNKNOWN.into()),
        Some(u) => u.any(is_its).then(|| RUNNING.into()),
    }
}

/// Packages the user installed that have an entry in the menu.
fn debs(places: &Places, _: &Guard, used: Option<&UsedPaths>) -> Vec<Found> {
    let Some(manual) = ask(&["/usr/bin/apt-mark", "showmanual"]) else {
        return vec![];
    };
    let manual: HashSet<&str> = manual.lines().filter_map(|l| l.split(':').next()).collect();
    let menu: BTreeMap<PathBuf, DesktopFile> = menu_entries(&places.menu).into_iter().collect();
    let pattern = format!("{}/*.desktop", places.menu.display());
    let owners = ask(&["/usr/bin/dpkg-query", "--search", &pattern]).unwrap_or_default();

    let mut files: BTreeMap<String, Vec<(String, &DesktopFile)>> = BTreeMap::new();
    for (package, file) in packages::owners(&owners) {
        if let Some(entry) = menu.get(Path::new(&file)).filter(|e| e.shown) {
            if manual.contains(package.as_str()) && package != OWN_PACKAGE {
                let entry = (stem(Path::new(&file)), entry);
                files.entry(package).or_default().push(entry);
            }
        }
    }
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    known_packages(&names)
        .into_par_iter()
        .filter_map(|p| {
            let bare = p.name.split(':').next()?;
            let entries = files.get(bare)?;
            // The app itself comes before things such as its settings.
            let (_, first) = entries.iter().min_by_key(|(stem, _)| stem.len())?;
            let block = if p.needed || packages::is_system_package(&p.name) {
                Some("it is part of the system".into())
            } else {
                let own = own_files(places, &p.name);
                blocked_by_use(used, |u| own.contains(u) && u.is_file())
            };
            Some(Found {
                ids: app_ids(entries.iter().map(|(stem, _)| stem.as_str())),
                names: names_of(Some(bare), entries),
                app: App {
                    id: format!("deb:{}", p.name),
                    name: first.name.clone(),
                    version: Some(p.version),
                    source: Source::Deb,
                    path: None,
                    bytes: p.bytes,
                    block,
                },
            })
        })
        .collect()
}

fn known_packages(names: &[&str]) -> Vec<packages::Package> {
    if names.is_empty() {
        return vec![];
    }
    let mut cmd = vec!["/usr/bin/dpkg-query", "--show", "--showformat"];
    cmd.extend([packages::PACKAGE_FORMAT, "--"]);
    cmd.extend(names);
    // It fails if it does not know one of them, but still lists the others.
    let out = run(&cmd, QUESTION_LIMIT).map(|o| o.stdout);
    packages::packages(&String::from_utf8_lossy(&out.unwrap_or_default()))
}

fn app_ids<'a>(stems: impl Iterator<Item = &'a str>) -> Vec<String> {
    stems
        .filter(|s| packages::is_app_id(s))
        .map(str::to_string)
        .collect()
}

fn names_of(package: Option<&str>, entries: &[(String, &DesktopFile)]) -> Vec<String> {
    let mut out: Vec<String> = entries
        .iter()
        .flat_map(|(stem, file)| packages::data_names(package, file, stem))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The files of a package.
fn own_files(places: &Places, package: &str) -> HashSet<PathBuf> {
    let bare = package.split(':').next().unwrap_or(package);
    let list = files_in(&places.package_lists).into_iter().find(|p| {
        p.extension().is_some_and(|e| e == "list") && {
            let name = stem(p);
            name == package || name.split(':').next() == Some(bare)
        }
    });
    let text = list
        .and_then(|l| std::fs::read_to_string(l).ok())
        .unwrap_or_default();
    text.lines()
        .map(|l| {
            // `/bin` is a link to `/usr/bin`, and running programs are known
            // by their real location.
            let moved = ["/bin/", "/sbin/", "/lib/", "/lib64/"]
                .iter()
                .any(|d| l.starts_with(d));
            PathBuf::from(if moved { format!("/usr{l}") } else { l.into() })
        })
        .collect()
}

fn snaps(places: &Places, _: &Guard, used: Option<&UsedPaths>) -> Vec<Found> {
    let Some(list) = ask(&["snap", "list"]) else {
        return vec![];
    };
    let menu = menu_entries(&places.snap_menu);
    let files = files_in(&places.snap_files);
    packages::snaps(&list)
        .into_iter()
        .filter_map(|(name, version, _)| {
            let entries: Vec<(String, &DesktopFile)> = menu
                .iter()
                .filter(|(_, d)| d.shown && d.snap.as_deref() == Some(&name))
                .map(|(p, d)| (stem(p), d))
                .collect();
            // Without an entry in the menu it is a tool or part of others.
            let (_, first) = entries.iter().min_by_key(|(stem, _)| stem.len())?;
            // All the versions Snap keeps go.
            let start = format!("{name}_");
            let bytes = files
                .iter()
                .filter(|p| {
                    p.file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with(&start))
                })
                .filter_map(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .sum();
            let block = match packages::is_system_snap(&name) {
                true => Some("it is part of the system".into()),
                false => {
                    let folder = Path::new("/snap").join(&name);
                    blocked_by_use(used, |u| is_within(u, &folder))
                }
            };
            Some(Found {
                ids: vec![],
                names: names_of(Some(&name), &entries),
                app: App {
                    id: format!("snap:{name}"),
                    name: first.name.clone(),
                    version: Some(version),
                    source: Source::Snap,
                    path: None,
                    bytes,
                    block,
                },
            })
        })
        .collect()
}

fn flatpaks(places: &Places, _: &Guard, _: Option<&UsedPaths>) -> Vec<Found> {
    let list = ["flatpak", "list", "--app", packages::FLATPAK_COLUMNS];
    let Some(list) = ask(&list) else {
        return vec![];
    };
    // Seen from outside, programs in a sandbox do not have their real paths.
    let running = ask(&["flatpak", "ps", "--columns=application"]);
    packages::flatpaks(&list)
        .into_par_iter()
        .map(|f| {
            let kind = if f.user { "user" } else { "system" };
            let path = places.flatpaks[usize::from(!f.user)].join(&f.id);
            Found {
                names: Vec::new(),
                app: App {
                    id: format!("flatpak:{kind}:{}", f.id),
                    name: f.name,
                    version: Some(f.version).filter(|v| !v.is_empty()),
                    source: Source::Flatpak,
                    bytes: measure_path(&path).physical,
                    path: path.is_dir().then_some(path),
                    block: match &running {
                        None => Some(UNKNOWN.into()),
                        Some(r) if r.lines().any(|l| l.trim() == f.id) => Some(RUNNING.into()),
                        Some(_) => None,
                    },
                },
                ids: vec![f.id],
            }
        })
        .collect()
}

fn appimages(places: &Places, guard: &Guard, used: Option<&UsedPaths>) -> Vec<Found> {
    let mut paths: Vec<PathBuf> = places
        .appimages
        .iter()
        .flat_map(|d| files_in(d))
        .filter(|p| is_appimage(p))
        .collect();
    paths.sort();
    paths.dedup();
    let menu = menu_entries(&places.own_menu);
    paths
        .into_iter()
        .map(|path| {
            let entries: Vec<(String, &DesktopFile)> = started_by(&menu, &path)
                .map(|(p, d)| (stem(p), d))
                .collect();
            let name = packages::appimage_name(&stem(&path));
            let mut names = names_of(None, &entries);
            if super::can_name_data(&name) && !names.contains(&name) {
                names.push(name.clone());
            }
            Found {
                ids: app_ids(entries.iter().map(|(stem, _)| stem.as_str())),
                names,
                app: App {
                    id: format!("appimage:{}", path.display()),
                    name: entries.first().map_or(name, |(_, d)| d.name.clone()),
                    version: None,
                    source: Source::AppImage,
                    bytes: measure_path(&path).physical,
                    block: match guard.check_file(&path) {
                        Err(e) => Some(e.to_string()),
                        Ok(real) => blocked_by_use(used, |u| u == real),
                    },
                    path: Some(path),
                },
            }
        })
        .collect()
}

/// The entries in the menu that start this program.
fn started_by<'a>(
    menu: &'a [(PathBuf, DesktopFile)],
    program: &'a Path,
) -> impl Iterator<Item = &'a (PathBuf, DesktopFile)> {
    menu.iter()
        .filter(move |(_, d)| d.program.as_deref().map(Path::new) == Some(program))
}

/// A program with the mark of an AppImage, whatever its name.
fn is_appimage(p: &Path) -> bool {
    use std::io::Read;
    if !std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()) {
        return false;
    }
    // Others are not opened: a file in a synced folder would be downloaded.
    if !p
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
    {
        return false;
    }
    let mut start = [0; 11];
    std::fs::File::open(p).is_ok_and(|mut f| f.read_exact(&mut start).is_ok())
        && start.starts_with(b"\x7fELF")
        && (start[8..] == *b"AI\x01" || start[8..] == *b"AI\x02")
}

pub(super) fn plan(app: &str, places: &Places, guard: &Guard) -> Result<Plan, String> {
    let mut found = all(places, guard, UsedPaths::now().ok().as_ref());
    let at = found.iter().position(|f| f.app.id == app);
    let this = found.swap_remove(at.ok_or("it is not installed any more")?);
    if let Some(why) = this.app.block {
        return Err(why);
    }
    let mut plan = Plan::default();
    match this.app.source {
        Source::Deb => {
            let package = app.trim_start_matches("deb:");
            let mut cmd = SIMULATE.to_vec();
            cmd.push(package);
            let all = packages::simulation(&ask(&cmd).ok_or("apt cannot remove it")?, package)?;
            plan.also_removed = other_packages(all, package)?;
            plan.note = Some(
                "The system asks for your password. This can't be undone, but you can install \
                 the app again."
                    .into(),
            );
        }
        Source::Snap => {
            plan.note = Some(
                "Snap may ask for your password. It removes the app's data too, and usually \
                 keeps a copy of it for a while (see: snap saved)."
                    .into(),
            );
            return Ok(plan);
        }
        Source::Flatpak => {
            plan.note = Some(
                "This can't be undone, but you can install the app again. The system may ask \
                 for your password."
                    .into(),
            );
            let other = found.iter().find(|f| f.ids == this.ids);
            plan.other_copy = other.and_then(|f| f.app.path.clone());
            let data = places.flatpak_data.join(&this.ids[0]);
            if other.is_none() && data.is_dir() {
                add(&mut plan, guard, data, &this.ids, true);
            }
            return Ok(plan);
        }
        _ => {
            plan.to_trash = true;
            for (file, _) in started_by(&menu_entries(&places.own_menu), &this_path(app)) {
                add(&mut plan, guard, file.clone(), &this.ids, false);
            }
        }
    }
    for id in &this.ids {
        let file = places.autostart.join(format!("{id}.desktop"));
        if file.is_file() {
            add(&mut plan, guard, file, &this.ids, false);
        }
    }
    add_named(&mut plan, &places.data, &this, &found, |p| {
        guard.check_app_data(p, None).map_err(|e| e.to_string())
    });
    Ok(plan)
}

/// The file of an AppImage, from its ID.
fn this_path(app: &str) -> PathBuf {
    app.trim_start_matches("appimage:").into()
}

fn add(plan: &mut Plan, guard: &Guard, path: PathBuf, ids: &[String], data: bool) {
    plan.leftovers.push(Leftover {
        size: Some(measure_path(&path)),
        by_id: true,
        data,
        block: check_data(guard, &path, ids).err(),
        path,
    });
}

fn check_data(guard: &Guard, path: &Path, ids: &[String]) -> Result<PathBuf, String> {
    guard
        .check_app_data(path, ids.first().map(String::as_str))
        .map_err(|e| e.to_string())
}

/// All but `package`, unless the system needs one of them.
fn other_packages(all: Vec<String>, package: &str) -> Result<Vec<String>, String> {
    let names: Vec<&str> = all.iter().map(String::as_str).collect();
    let known = known_packages(&names);
    let needed = |n: &str| {
        packages::is_system_package(n)
            || known
                .iter()
                .any(|p| p.needed && p.name.split(':').next() == n.split(':').next())
    };
    if let Some(n) = names.iter().find(|n| needed(n)) {
        return Err(format!(
            "removing it would also remove {n}, which the system needs"
        ));
    }
    let bare = |n: &str| n.split(':').next().unwrap_or(n).to_string();
    Ok(all
        .into_iter()
        .filter(|n| bare(n) != bare(package))
        .collect())
}

pub(super) fn uninstall(
    app: &str,
    leftovers: &[PathBuf],
    plan: &Plan,
    places: &Places,
    guard: &Guard,
    _cancel: &AtomicBool,
    log: &mut AuditLog,
) -> Result<Vec<CleanItem>, String> {
    let found = all(places, guard, UsedPaths::now().ok().as_ref());
    let this = found.into_iter().find(|f| f.app.id == app);
    let this = this.ok_or("it is not installed any more")?;
    if let Some(why) = this.app.block {
        return Err(why);
    }
    let (_, name) = app.split_once(':').ok_or("this is not an app")?;
    let done = match this.app.source {
        Source::AppImage => move_to_trash(Path::new(name)).map(|()| Outcome::Trashed),
        Source::Deb => {
            // dpkg removes exactly these, or nothing: it refuses if another
            // package still needs one of them.
            let mut cmd = vec![
                "/usr/bin/pkexec",
                "--disable-internal-agent",
                "/usr/bin/dpkg",
                "--remove",
                name,
            ];
            cmd.extend(plan.also_removed.iter().map(String::as_str));
            remove(&cmd)
        }
        Source::Snap => remove(&["snap", "remove", name]),
        _ => {
            let (kind, id) = name.split_once(':').ok_or("this is not an app")?;
            let kind = match kind {
                "user" => "--user",
                _ => "--system",
            };
            remove(&[
                "flatpak",
                "uninstall",
                kind,
                "--app",
                "-y",
                "--noninteractive",
                id,
            ])
        }
    };
    // The answer of the program is not enough: look again.
    let is_gone = !all(places, guard, None).iter().any(|f| f.app.id == app);
    let outcome = match done {
        Ok(o) if is_gone => o,
        Ok(_) => Outcome::Failed("it is still installed".into()),
        Err(_) if is_gone => Outcome::CommandRan,
        Err(e) => Outcome::Failed(e),
    };
    let item = CleanItem {
        path: this.app.path.unwrap_or_else(|| name.into()),
        rule_id: RULE_ID.into(),
        bytes: this.app.bytes,
        outcome,
    };
    let mode = match this.app.source {
        Source::AppImage => CleanMode::Trash,
        _ => CleanMode::Delete,
    };
    log.record(mode, &item);
    let mut out = vec![item];
    out.extend(remove_leftovers(leftovers, plan, is_gone, log, |p| {
        check_data(guard, p, &this.ids)
    }));
    Ok(out)
}

fn remove(cmd: &[&str]) -> Result<Outcome, String> {
    let out = run(cmd, REMOVE_LIMIT)?;
    if out.status.success() {
        return Ok(Outcome::CommandRan);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(packages::why_not(out.status.code(), &said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::canonical_or_same;
    use std::fs;

    #[test]
    fn finds_appimages_and_what_starts_them() {
        let t = tempfile::tempdir().unwrap();
        let home = canonical_or_same(t.path()).join("home/me");
        let mut places = Places::for_home(&home);
        places.data.truncate(3);
        let app = home.join("Applications/Foo-1.2-x86_64.AppImage");
        fs::create_dir_all(app.parent().unwrap()).unwrap();
        fs::create_dir_all(&places.own_menu).unwrap();
        fs::write(&app, b"\x7fELF\x02\x01\x01\x00AI\x02rest").unwrap();
        fs::write(home.join("Applications/no.AppImage"), "text").unwrap();
        let entry = |name: &str, exec: &Path| {
            let text = format!(
                "[Desktop Entry]\nName=Foo\nExec=\"{}\" %U\n",
                exec.display()
            );
            let p = places.own_menu.join(name);
            fs::write(&p, text).unwrap();
            p
        };
        let its = entry("foo.desktop", &app);
        entry("other.desktop", &home.join("Applications/Other.AppImage"));
        for d in [
            ".config/Foo",
            ".cache/Foo",
            ".config/Foo 2",
            ".config/foo-bar",
        ] {
            fs::create_dir_all(home.join(d)).unwrap();
        }

        let guard = Guard::new(&home);
        let found = appimages(&places, &guard, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].app.name, "Foo");
        assert_eq!(found[0].names, ["Foo", "foo"]);

        let mut plan = Plan::default();
        add_named(&mut plan, &places.data, &found[0], &[], |p| {
            guard.check_app_data(p, None).map_err(|e| e.to_string())
        });
        let paths: Vec<_> = plan.leftovers.iter().map(|l| l.path.clone()).collect();
        assert_eq!(paths, [home.join(".config/Foo"), home.join(".cache/Foo")]);
        assert!(plan.leftovers.iter().all(|l| !l.by_id && l.block.is_none()));
        assert!(plan.leftovers[0].data && !plan.leftovers[1].data);

        // The guard lets the app's menu entry go, but nothing else there.
        guard.check_app_data(&its, None).unwrap();
        assert!(guard.check_app_data(&places.own_menu, None).is_err());
    }
}
