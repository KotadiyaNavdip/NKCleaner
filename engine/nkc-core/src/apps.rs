//! Remove a macOS app together with the data it left in the user's Library.
//!
//! Finding "everything that belongs to an app" by similar names is how
//! uninstallers delete the wrong thing. So data is matched only by the app's
//! exact bundle ID, or by its exact name, which the user must pick themselves.
//! Everything goes to the Trash, the app first: if that fails, its data stays.

use crate::clean::{move_to_trash, AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::Guard;
use crate::model::SizeInfo;
use crate::paths::{background_command, canonical, canonical_or_same, has_full_disk_access};
use crate::size::{measure, measure_path};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// `rule_id` of these items in the cleanup log.
pub const RULE_ID: &str = "app";

const OWN_ID: &str = "com.nkcleaner.app";

/// Where an app keeps data under its bundle ID, in `~/Library`. `*` is the ID.
const BY_ID: &[&str] = &[
    "Application Support/*",
    "Caches/*",
    "Containers/*",
    "HTTPStorages/*",
    "HTTPStorages/*.binarycookies",
    "LaunchAgents/*.plist",
    "Logs/*",
    "Preferences/*.plist",
    "Saved Application State/*.savedState",
    "WebKit/*",
];

/// The same under the app's name. Another program can use the same name.
const BY_NAME: &[&str] = &["Application Support/*", "Caches/*", "Logs/*"];

/// In `/Library`, for every user of the Mac. Never removed, only pointed out.
const FOR_ALL_USERS: &[&str] = &[
    "Application Support/*",
    "Caches/*",
    "LaunchAgents/*.plist",
    "LaunchDaemons/*.plist",
    "Preferences/*.plist",
    "PrivilegedHelperTools/*",
];

/// The folders to look in. Injectable for tests.
#[derive(Debug, Clone)]
pub struct Places {
    /// Folders that hold apps.
    pub apps: Vec<PathBuf>,
    /// The user's own `Library`.
    pub library: PathBuf,
    /// The `Library` for all users.
    pub shared_library: PathBuf,
    /// Homebrew's records of the apps it installed.
    pub caskrooms: Vec<PathBuf>,
    /// Ask Spotlight for copies of an app in other places.
    pub spotlight: bool,
}

impl Places {
    pub fn for_home(home: &Path) -> Self {
        Self {
            apps: app_folders(home),
            library: canonical_or_same(home).join("Library"),
            shared_library: "/Library".into(),
            caskrooms: vec![
                "/opt/homebrew/Caskroom".into(),
                "/usr/local/Caskroom".into(),
            ],
            spotlight: true,
        }
    }
}

/// The folders apps are installed in.
pub(crate) fn app_folders(home: &Path) -> Vec<PathBuf> {
    vec![
        "/Applications".into(),
        canonical_or_same(home).join("Applications"),
    ]
}

#[derive(Debug, Clone)]
pub struct App {
    pub path: PathBuf,
    pub name: String,
    pub bundle_id: Option<String>,
    pub version: Option<String>,
    pub size: SizeInfo,
    /// Why it can't be removed here, if so.
    pub block: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Leftover {
    pub path: PathBuf,
    /// Unknown if macOS would ask the user before letting us look.
    pub size: Option<SizeInfo>,
    /// Named by the bundle ID, so it is certainly this app's.
    pub by_id: bool,
    /// Why it is kept, if so.
    pub block: Option<String>,
}

/// What removing one app would involve.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub leftovers: Vec<Leftover>,
    /// Belongs to the app, but needs an administrator.
    pub left_in_place: Vec<PathBuf>,
    /// Another copy of the app uses the same data, so none of it is offered.
    pub other_copy: Option<PathBuf>,
    /// Homebrew installed it: this clears its record afterwards.
    pub brew_command: Option<String>,
}

/// Name, ID and version from an app's `Info.plist`.
struct Info {
    id: Option<String>,
    version: Option<String>,
}

fn read_info(app: &Path) -> Option<Info> {
    let v = plist::Value::from_file(app.join("Contents/Info.plist")).ok()?;
    let d = v.as_dictionary()?;
    let text = |key: &str| d.get(key).and_then(|v| v.as_string()).map(str::to_string);
    Some(Info {
        id: text("CFBundleIdentifier").filter(|id| is_valid_id(id)),
        version: text("CFBundleShortVersionString"),
    })
}

/// The ID of the app at `path`, if it is a proper one.
pub(crate) fn bundle_id(path: &Path) -> Option<String> {
    read_info(path)?.id
}

/// `com.company.app`: letters, digits, `-` and `_` in at least two parts. File
/// names are made from it, so nothing else may get through.
pub(crate) fn is_valid_id(id: &str) -> bool {
    let mut parts = 0;
    id.split('.').all(|p| {
        parts += 1;
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }) && parts >= 2
}

pub(crate) fn is_apple(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id == "com.apple" || id.starts_with("com.apple.")
}

/// Every app in the app folders and the folders directly inside them. Leaves
/// out Apple's own apps and NKCleaner.
pub fn installed(places: &Places, guard: &Guard) -> Vec<App> {
    let running = running_programs();
    let mut out: Vec<App> = bundles(places)
        .into_par_iter()
        .filter_map(|path| {
            let info = read_info(&path);
            let id = info.as_ref().and_then(|i| i.id.clone());
            if id.as_deref().is_some_and(|i| is_apple(i) || i == OWN_ID) {
                return None;
            }
            Some(App {
                name: name_of(&path),
                block: block(&path, id.as_deref(), guard, running.as_deref()),
                size: measure(&path, &AtomicBool::new(false)),
                version: info.and_then(|i| i.version),
                bundle_id: id,
                path,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b.size
            .physical
            .cmp(&a.size.physical)
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

fn name_of(app: &Path) -> String {
    app.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn bundles(places: &Places) -> Vec<PathBuf> {
    // Neither follows symbolic links.
    let folders_in = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .collect()
    };
    let mut out = Vec::new();
    for dir in &places.apps {
        for p in folders_in(dir) {
            if is_bundle(&p) {
                out.push(p);
            } else if p.extension().is_none() {
                out.extend(folders_in(&p).into_iter().filter(|p| is_bundle(p)));
            }
        }
    }
    out
}

fn is_bundle(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"))
}

/// `None` if macOS does not say.
fn running_programs() -> Option<Vec<PathBuf>> {
    Some(crate::running::RunningApps::now().ok()?.paths().to_vec())
}

fn block(
    app: &Path,
    id: Option<&str>,
    guard: &Guard,
    running: Option<&[PathBuf]>,
) -> Option<String> {
    let Some(id) = id else {
        return Some("it does not say which app it is; remove it in Finder".into());
    };
    if let Err(e) = guard.check_app(app, id) {
        return Some(e.to_string());
    }
    let real = canonical_or_same(app);
    let Some(running) = running else {
        return Some("cannot tell if it is running; try again".into());
    };
    if running
        .iter()
        .any(|p| p.starts_with(app) || p.starts_with(&real))
    {
        return Some("it is running; quit it first".into());
    }
    if !can_move(app) {
        return Some("it needs an administrator; remove it in Finder".into());
    }
    None
}

/// Moving a folder needs write access to it and to the folder around it.
fn can_move(p: &Path) -> bool {
    writable(p) && p.parent().is_some_and(writable)
}

fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the pointer is to a NUL-terminated string that outlives the call.
    if unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0 {
        return true;
    }
    // "Operation not permitted" comes from macOS protecting apps from other
    // programs (App Management), whoever owns the app. The user can allow that,
    // so only the owner counts here.
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        && std::fs::symlink_metadata(p)
            // SAFETY: `geteuid` has no preconditions.
            .is_ok_and(|m| m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o200 != 0)
}

/// Look up what the app at `path` would leave behind. Changes nothing.
pub fn plan(path: &Path, places: &Places, guard: &Guard) -> Result<Plan, String> {
    let id = bundle_id(path).ok_or("cannot read which app this is")?;
    guard.check_app(path, &id).map_err(|e| e.to_string())?;
    let name = name_of(path);

    let mut plan = Plan {
        brew_command: brew_command(path, places),
        ..Plan::default()
    };
    for template in FOR_ALL_USERS {
        for n in [&id, &name] {
            if let Some(p) = existing(&places.shared_library, template, n) {
                if !plan.left_in_place.contains(&p) {
                    plan.left_in_place.push(p);
                }
            }
        }
    }
    plan.other_copy = other_copy(path, &id, places);
    if plan.other_copy.is_some() {
        return Ok(plan);
    }
    let same_name = bundles(places)
        .iter()
        .any(|p| p != path && name_of(p).eq_ignore_ascii_case(&name));
    let names: &[&str] = if same_name { &[] } else { BY_NAME };
    let found = BY_ID
        .iter()
        .map(|t| (t, &id, true))
        .chain(names.iter().map(|t| (t, &name, false)));
    let full_access = has_full_disk_access();
    for (template, n, by_id) in found {
        let Some(p) = existing(&places.library, template, n) else {
            continue;
        };
        if plan.leftovers.iter().any(|l| l.path == p) {
            continue;
        }
        let asks_first = template.starts_with("Containers/") && !full_access;
        plan.leftovers.push(Leftover {
            size: (!asks_first).then(|| measure_path(&p)),
            block: guard.check_app_data(&p, &id).err().map(|e| e.to_string()),
            by_id,
            path: p,
        });
    }
    Ok(plan)
}

/// The file or folder `template` names, if it is there, spelled exactly so.
fn existing(library: &Path, template: &str, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.starts_with('.') || name.contains(['/', ':', '\\']) {
        return None;
    }
    let p = library.join(template.replace('*', name));
    let md = std::fs::symlink_metadata(&p).ok()?;
    if md.file_type().is_symlink() {
        return None;
    }
    // The disk usually ignores letter case; `Notes` is not the app `notes`.
    (canonical(&p).ok()?.file_name() == p.file_name()).then_some(p)
}

/// Another app with the same bundle ID, anywhere on the disk.
fn other_copy(app: &Path, id: &str, places: &Places) -> Option<PathBuf> {
    let this = canonical_or_same(app);
    let mut others = bundles(places);
    if places.spotlight {
        // `id` has no quotes or wildcards: see `is_valid_id`.
        let query = format!("kMDItemCFBundleIdentifier == '{id}'c");
        if let Ok(o) = background_command("/usr/bin/mdfind").arg(query).output() {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            others.extend(text.lines().map(PathBuf::from));
        }
    }
    others.into_iter().find(|p| {
        is_bundle(p)
            && canonical_or_same(p) != this
            && bundle_id(p).is_some_and(|i| i.eq_ignore_ascii_case(id))
    })
}

/// Homebrew links `Caskroom/<name>/<version>/<App>.app` to the installed app.
fn brew_command(app: &Path, places: &Places) -> Option<String> {
    let entries = |dir: &Path| {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };
    let file = app.file_name()?;
    let cask = places
        .caskrooms
        .iter()
        .flat_map(|c| entries(c))
        .find(|cask| {
            entries(cask)
                .iter()
                .any(|version| std::fs::read_link(version.join(file)).is_ok_and(|to| to == app))
        })?;
    let name = cask.file_name()?.to_str()?.to_string();
    Some(format!("brew uninstall --cask --force {name}"))
}

/// Move the app to the Trash, then the chosen leftovers. Everything is looked
/// up again first; `leftovers` only selects from that.
pub fn uninstall(
    path: &Path,
    leftovers: &[PathBuf],
    places: &Places,
    guard: &Guard,
    log: &mut AuditLog,
) -> Result<Vec<CleanItem>, String> {
    let plan = plan(path, places, guard)?;
    let id = bundle_id(path).ok_or("cannot read which app this is")?;
    if let Some(why) = block(path, Some(&id), guard, running_programs().as_deref()) {
        return Err(why);
    }
    let mut out = Vec::new();
    let mut done = |path: &Path, bytes: u64, outcome: Outcome| {
        let item = CleanItem {
            path: path.to_path_buf(),
            rule_id: RULE_ID.into(),
            bytes,
            outcome,
        };
        log.record(CleanMode::Trash, &item);
        out.push(item);
    };

    let bytes = measure(path, &AtomicBool::new(false)).physical;
    let app = match move_to_trash(path) {
        Ok(()) => Outcome::Trashed,
        Err(e) => Outcome::Failed(format!(
            "{e}. If macOS blocked it, allow NKCleaner in System Settings > Privacy & Security > \
             App Management, or remove the app in Finder"
        )),
    };
    let removed = app == Outcome::Trashed;
    done(path, bytes, app);

    for wanted in leftovers {
        let Some(l) = plan.leftovers.iter().find(|l| &l.path == wanted) else {
            done(wanted, 0, Outcome::Skipped("not data of this app".into()));
            continue;
        };
        let outcome = if !removed {
            Outcome::Skipped("the app itself was not removed".into())
        } else if let Err(e) = guard.check_app_data(wanted, &id) {
            Outcome::Skipped(e.to_string())
        } else {
            match move_to_trash(wanted) {
                Ok(()) => Outcome::Trashed,
                Err(e) => Outcome::Failed(e),
            }
        };
        done(wanted, l.size.map_or(0, |s| s.physical), outcome);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Mac {
        _dir: tempfile::TempDir,
        home: PathBuf,
        places: Places,
        guard: Guard,
    }

    impl Mac {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = canonical(dir.path()).unwrap();
            let home = root.join("home");
            fs::create_dir_all(home.join("Applications")).unwrap();
            let places = Places {
                apps: vec![home.join("Applications")],
                library: home.join("Library"),
                shared_library: root.join("Library"),
                caskrooms: vec![root.join("Caskroom")],
                spotlight: false,
            };
            let guard = Guard::new(&home);
            Self {
                _dir: dir,
                home,
                places,
                guard,
            }
        }

        fn app(&self, place: &str, id: &str) -> PathBuf {
            let app = self.home.join("Applications").join(place);
            fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
            fs::write(app.join("Contents/MacOS/run"), vec![1; 9000]).unwrap();
            fs::write(
                app.join("Contents/Info.plist"),
                format!(
                    "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>\
                     <key>CFBundleIdentifier</key><string>{id}</string>\
                     <key>CFBundleShortVersionString</key><string>1.2</string>\
                     </dict></plist>"
                ),
            )
            .unwrap();
            app
        }

        fn data(&self, path: &str) -> PathBuf {
            let p = self.home.join("Library").join(path);
            if p.extension().is_some_and(|e| e == "plist") {
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(&p, "x").unwrap();
            } else {
                fs::create_dir_all(&p).unwrap();
                fs::write(p.join("data"), "x").unwrap();
            }
            p
        }

        fn plan(&self, app: &Path) -> Plan {
            plan(app, &self.places, &self.guard).unwrap()
        }
    }

    #[test]
    fn ids_that_could_name_something_else_are_refused() {
        for good in ["com.foo.app", "org.x-y.App_2", "foo.bar"] {
            assert!(is_valid_id(good), "{good}");
        }
        for bad in [
            "",
            "app",
            "..",
            "com..app",
            "com.foo.",
            "com.foo/../x",
            "com.*",
            "a.b'c",
        ] {
            assert!(!is_valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn lists_apps_but_not_apples_or_itself() {
        let m = Mac::new();
        m.app("Foo.app", "com.foo.app");
        m.app("Tools/Bar.app", "com.bar.app");
        m.app("Tools/Deep/Er.app", "com.er.app");
        m.app("Pages.app", "com.apple.Pages");
        m.app("NKCleaner.app", OWN_ID);
        m.app("Odd.app", "../../x");
        std::os::unix::fs::symlink(
            m.home.join("Applications/Foo.app"),
            m.home.join("Applications/Link.app"),
        )
        .unwrap();
        let mut apps = installed(&m.places, &m.guard);
        apps.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Bar", "Foo", "Odd"]);
        assert_eq!(apps[1].version.as_deref(), Some("1.2"));
        assert!(apps[1].size.physical >= 9000);
        assert!(apps[0].block.is_none() && apps[1].block.is_none());
        assert!(apps[2].block.is_some());
    }

    #[test]
    fn only_exact_matches_are_offered() {
        let m = Mac::new();
        let app = m.app("Foo.app", "com.foo.app");
        m.app("Foo 2.app", "com.foo.app2");
        let mine = [
            m.data("Application Support/com.foo.app"),
            m.data("Caches/com.foo.app"),
            m.data("Containers/com.foo.app"),
            m.data("Preferences/com.foo.app.plist"),
        ];
        let named = m.data("Application Support/Foo");
        for other in [
            "Application Support/com.foo.app2",
            "Application Support/com.foo",
            "Application Support/Foo 2",
            "Caches/com.foo.app.helper",
            "Caches/foo",
            "Preferences/com.foo.app2.plist",
            "Group Containers/group.com.foo.app",
            "Group Containers/com.foo.app",
        ] {
            m.data(other);
        }
        let p = m.plan(&app);
        let by_id: Vec<_> = p
            .leftovers
            .iter()
            .filter(|l| l.by_id)
            .map(|l| &l.path)
            .collect();
        assert_eq!(by_id, mine.iter().collect::<Vec<_>>());
        let by_name: Vec<_> = p.leftovers.iter().filter(|l| !l.by_id).collect();
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].path, named);
        assert!(p.leftovers.iter().all(|l| l.block.is_none()), "{p:?}");
    }

    #[test]
    fn another_copy_keeps_the_data() {
        let m = Mac::new();
        let app = m.app("Foo.app", "com.foo.app");
        let copy = m.app("Old/Foo copy.app", "com.Foo.app");
        m.data("Caches/com.foo.app");
        let p = m.plan(&app);
        assert_eq!(p.other_copy, Some(copy));
        assert!(p.leftovers.is_empty());
    }

    #[test]
    fn points_out_shared_files_and_homebrew() {
        let m = Mac::new();
        let app = m.app("Foo.app", "com.foo.app");
        let daemon = m.places.shared_library.join("LaunchDaemons");
        fs::create_dir_all(&daemon).unwrap();
        fs::write(daemon.join("com.foo.app.plist"), "x").unwrap();
        fs::write(daemon.join("com.foo.app2.plist"), "x").unwrap();
        let version = m.places.caskrooms[0].join("foo/1.2");
        fs::create_dir_all(&version).unwrap();
        std::os::unix::fs::symlink(&app, version.join("Foo.app")).unwrap();
        let p = m.plan(&app);
        assert_eq!(p.left_in_place, [daemon.join("com.foo.app.plist")]);
        assert_eq!(
            p.brew_command.as_deref(),
            Some("brew uninstall --cask --force foo")
        );
    }

    #[test]
    fn the_guard_allows_only_this_app_and_its_own_data() {
        let m = Mac::new();
        let app = m.app("Foo.app", "com.foo.app");
        let other = m.app("Bar.app", "com.bar.app");
        let apple = m.app("Pages.app", "com.apple.Pages");
        let nested = m.app("Foo.app/Contents/Helper.app", "com.foo.app");
        let g = &m.guard;
        g.check_app(&app, "com.foo.app").unwrap();
        assert!(g.check_app(&other, "com.foo.app").is_err());
        assert!(g.check_app(&apple, "com.apple.Pages").is_err());
        assert!(g.check_app(&nested, "com.foo.app").is_err());
        assert!(g
            .check_app(&m.home.join("Applications"), "com.foo.app")
            .is_err());
        assert!(Guard::new(&m.home)
            .with_protected(std::slice::from_ref(&app))
            .check_app(&app, "com.foo.app")
            .is_err());

        let own = m.data("Containers/com.foo.app");
        let others = m.data("Containers/com.bar.app");
        g.check_app_data(&own, "com.foo.app").unwrap();
        assert!(
            g.check(&own, None).is_err(),
            "the usual check still refuses"
        );
        for bad in [
            others,
            own.join("data"),
            m.home.join("Library/Containers"),
            m.data("Group Containers/com.foo.app"),
            m.home.join("Library"),
            app,
        ] {
            assert!(g.check_app_data(&bad, "com.foo.app").is_err(), "{bad:?}");
        }
    }
}
