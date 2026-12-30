//! Remove an installed app, and the data it leaves behind.
//!
//! Finding "everything that belongs to an app" by similar names is how
//! uninstallers delete the wrong thing. So data is matched only by the app's
//! exact ID, or by its exact name, which the user must pick themselves. It goes
//! to the Trash, and only once the app itself is gone.
//!
//! On macOS an app is a folder, which goes to the Trash too. Windows and Linux
//! remove apps themselves: this starts the app's own uninstaller or the package
//! manager, and then looks whether the app is really gone.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
// Tests of these run on every system, which leaves parts unused there.
#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod packages;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod registry;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

#[cfg(target_os = "macos")]
pub(crate) use macos::{app_folders, bundle_id, is_apple, is_valid_id};
#[cfg(target_os = "linux")]
pub(crate) use packages::{first_program, is_app_id};
#[cfg(windows)]
pub(crate) use registry::expand;
pub use system::Places;

use crate::clean::{move_to_trash, AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::Guard;
use crate::model::SizeInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The program that a command line starts, if it is there.
#[cfg(windows)]
pub(crate) fn program_in(line: &str) -> Option<String> {
    let exists = |p: &str| Path::new(p).is_file();
    registry::split_program(line.trim(), &exists).map(|(program, _)| program)
}

/// `rule_id` of these items in the cleanup log.
pub const RULE_ID: &str = "app";

/// What installed an app, and so removes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// A macOS `.app`.
    Bundle,
    /// A Windows program with an uninstaller of its own.
    Program,
    MicrosoftStore,
    Deb,
    Snap,
    Flatpak,
    AppImage,
}

impl Source {
    /// Its name, where there is more than one.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Source::Bundle | Source::Program => None,
            Source::MicrosoftStore => Some("Microsoft Store"),
            Source::Deb => Some("deb"),
            Source::Snap => Some("Snap"),
            Source::Flatpak => Some("Flatpak"),
            Source::AppImage => Some("AppImage"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct App {
    /// Tells it from every other app. Only for [`plan`] and [`uninstall`].
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub source: Source,
    /// Its folder or file, if it has one of its own.
    pub path: Option<PathBuf>,
    /// 0 if the system does not say.
    pub bytes: u64,
    /// Why it can't be removed here, if so.
    pub block: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Leftover {
    pub path: PathBuf,
    /// Unknown if macOS would ask the user before letting us look.
    pub size: Option<SizeInfo>,
    /// Named by the app's ID, so it is certainly this app's.
    pub by_id: bool,
    /// Can hold settings or documents, not just a cache.
    pub data: bool,
    /// Why it is kept, if so.
    pub block: Option<String>,
}

/// What removing one app would involve.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// The app itself goes to the Trash. Otherwise it cannot be restored.
    pub to_trash: bool,
    /// How it is removed, for the user, if not that way.
    pub note: Option<String>,
    /// Other packages that go along, because they need this one.
    pub also_removed: Vec<String>,
    pub leftovers: Vec<Leftover>,
    /// Belongs to the app, but needs an administrator.
    pub left_in_place: Vec<PathBuf>,
    /// Another copy of the app uses the same data, so none of it is offered.
    pub other_copy: Option<PathBuf>,
    /// Homebrew installed it: this clears its record afterwards.
    pub brew_command: Option<String>,
}

/// The installed apps, largest first. Leaves out what belongs to the system,
/// and NKCleaner.
pub fn installed(places: &Places, guard: &Guard) -> Vec<App> {
    let mut out = system::installed(places, guard);
    out.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// Look up what removing the app with this [`App::id`] would involve. Changes
/// nothing.
pub fn plan(app: &str, places: &Places, guard: &Guard) -> Result<Plan, String> {
    system::plan(app, places, guard)
}

/// Remove the app, then move the chosen leftovers to the Trash. The app comes
/// first in the result; if it could not be removed, nothing else was.
///
/// Everything is looked up again first. `leftovers` only selects from that, and
/// `also_removed` must still be the same as in the plan the user saw.
pub fn uninstall(
    app: &str,
    leftovers: &[PathBuf],
    also_removed: &[String],
    places: &Places,
    guard: &Guard,
    cancel: &AtomicBool,
    log: &mut AuditLog,
) -> Result<Vec<CleanItem>, String> {
    if let Some(why) = crate::paths::wrong_user() {
        return Err(why.into());
    }
    let plan = plan(app, places, guard)?;
    if plan.also_removed != also_removed {
        return Err("what goes along with it has changed; look again".into());
    }
    system::uninstall(app, leftovers, &plan, places, guard, cancel, log)
}

/// Move the leftovers the user chose to the Trash, if the app is gone.
fn remove_leftovers(
    chosen: &[PathBuf],
    plan: &Plan,
    app_is_gone: bool,
    log: &mut AuditLog,
    check: impl Fn(&Path) -> Result<PathBuf, String>,
) -> Vec<CleanItem> {
    let mut out = Vec::new();
    for wanted in chosen {
        let known = plan.leftovers.iter().find(|l| &l.path == wanted);
        let outcome = match known {
            None => Outcome::Skipped("not data of this app".into()),
            Some(_) if !app_is_gone => Outcome::Skipped("the app itself was not removed".into()),
            // Its own uninstaller was faster.
            Some(_) if std::fs::symlink_metadata(wanted).is_err() => continue,
            Some(_) => match check(wanted) {
                Err(e) => Outcome::Skipped(e),
                Ok(_) => match move_to_trash(wanted) {
                    Ok(()) => Outcome::Trashed,
                    Err(e) => Outcome::Failed(e),
                },
            },
        };
        let item = CleanItem {
            path: wanted.clone(),
            rule_id: RULE_ID.into(),
            bytes: known.and_then(|l| l.size).map_or(0, |s| s.physical),
            outcome,
        };
        log.record(CleanMode::Trash, &item);
        out.push(item);
    }
    out
}

/// Folders for app data that many programs use, or that belong to the system.
/// An app with such a name does not own the folder.
#[cfg(any(windows, target_os = "linux", test))]
const SHARED_NAMES: &[&str] = &[
    "applications",
    "apps",
    "autostart",
    "backgrounds",
    "cache",
    "common",
    "comms",
    "config",
    "connecteddevicesplatform",
    "containers",
    "crashdumps",
    "d3dscache",
    "data",
    "dbus-1",
    "dconf",
    "desktop",
    "docker",
    "electron",
    "flatpak",
    "fontconfig",
    "fonts",
    "git",
    "google",
    "gtk-2.0",
    "gtk-3.0",
    "gtk-4.0",
    "gvfs",
    "icons",
    "intel",
    "java",
    "jetbrains",
    "keyrings",
    "kde",
    "local",
    "logs",
    "mail",
    "menus",
    "microsoft",
    "mime",
    "mozilla",
    "node",
    "npm",
    "nvidia",
    "packages",
    "pip",
    "programs",
    "publishers",
    "pulse",
    "python",
    "settings",
    "sounds",
    "systemd",
    "temp",
    "themes",
    "thumbnails",
    "tmp",
    "trash",
    "update",
    "user",
    "windows",
];

/// Can a folder with this name be one app's data?
#[cfg(any(windows, target_os = "linux", test))]
fn can_name_data(name: &str) -> bool {
    name.len() >= 2
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !SHARED_NAMES.contains(&name.to_lowercase().as_str())
}

/// An installed app, and what its data can be called.
#[cfg(any(windows, target_os = "linux"))]
struct Found {
    app: App,
    /// Names nobody else uses, such as `org.example.App`.
    ids: Vec<String>,
    /// Other names. Another program can have the same.
    names: Vec<String>,
}

/// Add the folders directly in `places` that have a name of this app. `others`
/// are the other installed apps, whose names it cannot claim. The flag of a
/// place tells whether it is only for caches.
#[cfg(any(windows, target_os = "linux"))]
fn add_named(
    plan: &mut Plan,
    places: &[(PathBuf, bool)],
    this: &Found,
    others: &[Found],
    check: impl Fn(&Path) -> Result<PathBuf, String>,
) {
    let same = |a: &str, b: &str| match cfg!(windows) {
        true => a.to_lowercase() == b.to_lowercase(),
        false => a == b,
    };
    let taken = |n: &str| {
        let mut all = others.iter().flat_map(|o| o.names.iter().chain(&o.ids));
        all.any(|o| same(o, n))
    };
    for (dir, is_cache) in places {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let by_id = this.ids.iter().any(|i| same(i, name));
            let by_name = can_name_data(name) && this.names.iter().any(|n| same(n, name));
            let known = plan.leftovers.iter().any(|l| l.path == path);
            // What the app itself is in goes with the app.
            let is_app = this.app.path.as_deref().is_some_and(|p| {
                crate::paths::is_within(p, &path) || crate::paths::is_within(&path, p)
            });
            if !(by_id || by_name) || taken(name) || known || is_app {
                continue;
            }
            plan.leftovers.push(Leftover {
                size: Some(crate::size::measure_path(&path)),
                by_id,
                data: !is_cache,
                block: check(&path).err(),
                path,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_folders_are_no_apps_data() {
        for good in ["Slack", "code", "org.gnome.Calculator", "7-Zip"] {
            assert!(can_name_data(good), "{good}");
        }
        for bad in [
            "",
            "x",
            "..",
            ".ssh",
            "a/b",
            r"a\b",
            "Fonts",
            "Microsoft",
            "x ",
        ] {
            assert!(!can_name_data(bad), "{bad}");
        }
    }
}
