//! Windows: programs in the registry's list of what is installed, and apps
//! from the Microsoft Store. A program is removed by its own uninstaller, which
//! asks what it wants to ask, and Windows asks for an administrator if needed.

use super::registry::{self, Entry, StoreApp, Uninstaller};
use super::{add_named, remove_leftovers, App, Found, Plan, Source, RULE_ID};
use crate::clean::{AuditLog, CleanItem, CleanMode, Outcome};
use crate::guard::Guard;
use crate::paths::{background_command, canonical_or_same, is_within};
use crate::programs::output_within;
use crate::running::RunningApps;
use crate::size::measure;
use rayon::prelude::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows_registry::{Key, CURRENT_USER, LOCAL_MACHINE};

const POWERSHELL_LIMIT: Duration = Duration::from_secs(60);
const STORE_REMOVE_LIMIT: Duration = Duration::from_secs(10 * 60);
/// How long an app may stay in the list after its uninstaller has ended.
const GRACE: Duration = Duration::from_secs(5);
/// How long to wait for the rest of the uninstaller once the app is gone.
const CLEANUP: Duration = Duration::from_secs(15);

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

/// The lists: for all users, the same for 32-bit programs, and for this user.
const LISTS: &[(&str, &Key, &str)] = &[
    ("machine", LOCAL_MACHINE, UNINSTALL),
    ("machine32", LOCAL_MACHINE, UNINSTALL_32),
    ("user", CURRENT_USER, UNINSTALL),
];

/// The folders where apps keep data, and whether that is only a cache.
#[derive(Debug, Clone)]
pub struct Places {
    data: Vec<(PathBuf, bool)>,
}

impl Places {
    pub fn for_home(home: &Path) -> Self {
        let or = |known: Option<PathBuf>, below: &str| {
            known
                .filter(|k| is_within(k, home))
                .unwrap_or_else(|| home.join(below))
        };
        Self {
            data: vec![
                (or(dirs::config_dir(), r"AppData\Roaming"), false),
                (or(dirs::data_local_dir(), r"AppData\Local"), false),
                (home.join(r"AppData\LocalLow"), false),
            ],
        }
    }
}

pub(super) fn installed(_: &Places, _: &Guard) -> Vec<App> {
    all().into_iter().map(|f| f.app).collect()
}

fn all() -> Vec<Found> {
    let running = RunningApps::now().ok();
    let running = running.as_ref().map(RunningApps::paths);
    let (mut out, store) = rayon::join(|| programs(running), || store(running));
    out.extend(store);
    out
}

fn is_file(p: &str) -> bool {
    Path::new(p).is_file()
}

fn read(list: &Key, key: &str) -> Option<Entry> {
    let k = list.open(key).ok()?;
    let text = |name: &str| {
        let value = k.get_string(name).unwrap_or_default();
        registry::expand(&value, &|v| std::env::var(v).ok())
    };
    let number = |name: &str| k.get_u32(name).unwrap_or(0);
    Some(Entry {
        key: key.into(),
        name: text("DisplayName"),
        version: text("DisplayVersion"),
        publisher: text("Publisher"),
        uninstall: text("UninstallString"),
        location: text("InstallLocation"),
        parent: text("ParentKeyName"),
        release_type: text("ReleaseType"),
        kib: number("EstimatedSize").into(),
        system_component: number("SystemComponent") == 1,
        no_remove: number("NoRemove") == 1,
        windows_installer: number("WindowsInstaller") == 1,
    })
}

fn entries() -> Vec<(String, Entry)> {
    let mut out: Vec<(String, Entry)> = Vec::new();
    for (list, root, path) in LISTS {
        let Ok(folder) = root.open(path) else {
            continue;
        };
        let Ok(keys) = folder.keys() else { continue };
        for key in keys {
            let Some(e) = read(&folder, &key).filter(Entry::is_app) else {
                continue;
            };
            // Some installers write the same into two lists.
            let twice = out.iter().any(|(_, o)| {
                (&o.name, &o.version, &o.uninstall) == (&e.name, &e.version, &e.uninstall)
            });
            if !twice {
                out.push((format!("program:{list}:{key}"), e));
            }
        }
    }
    out
}

/// The entry with this ID, if the app is still in the list.
fn entry(id: &str) -> Option<Entry> {
    let (list, key) = id.strip_prefix("program:")?.split_once(':')?;
    let (_, root, path) = LISTS.iter().find(|(l, ..)| *l == list)?;
    read(&root.open(path).ok()?, key).filter(Entry::is_app)
}

fn blocked_by_use(folder: Option<&Path>, running: Option<&[PathBuf]>) -> Option<String> {
    let Some(running) = running else {
        return Some("cannot tell if it is running; try again".into());
    };
    let folder = canonical_or_same(folder?);
    running
        .iter()
        .any(|p| is_within(&canonical_or_same(p), &folder))
        .then(|| "it is running; close it first".into())
}

fn programs(running: Option<&[PathBuf]>) -> Vec<Found> {
    entries()
        .into_par_iter()
        .map(|(id, e)| {
            let path = e.folder(&is_file).map(PathBuf::from).filter(|p| p.is_dir());
            let block = e
                .block(&is_file)
                .or_else(|| blocked_by_use(path.as_deref(), running));
            let bytes = match (&path, e.kib) {
                (Some(p), 0) => measure(p, &AtomicBool::new(false)).physical,
                (_, kib) => kib * 1024,
            };
            Found {
                ids: vec![],
                names: e.data_names(),
                app: App {
                    id,
                    name: e.name.trim().into(),
                    version: Some(e.version).filter(|v| !v.is_empty()),
                    source: Source::Program,
                    path,
                    bytes,
                    block,
                },
            }
        })
        .collect()
}

fn powershell(script: &str, limit: Duration) -> Result<String, String> {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let program = Path::new(&windows).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let mut c = background_command(program);
    c.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    let out = output_within(&mut c, limit).map_err(|e| format!("PowerShell: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let line = said.lines().map(str::trim).find(|l| !l.is_empty());
    Err(line
        .unwrap_or("PowerShell failed")
        .chars()
        .take(300)
        .collect())
}

fn store_apps() -> Result<Vec<StoreApp>, String> {
    registry::store_apps(&powershell(registry::STORE_APPS, POWERSHELL_LIMIT)?)
}

fn store(running: Option<&[PathBuf]>) -> Vec<Found> {
    store_apps()
        .unwrap_or_default()
        .into_par_iter()
        .map(|a| {
            let path = a
                .folder
                .as_deref()
                .map(PathBuf::from)
                .filter(|p| p.is_dir());
            Found {
                ids: vec![],
                // Windows removes its data, but a program of the same name must
                // not claim it.
                names: vec![a.name.clone()],
                app: App {
                    id: format!("store:{}", a.id),
                    block: a
                        .block()
                        .or_else(|| blocked_by_use(path.as_deref(), running)),
                    bytes: path
                        .as_deref()
                        .map_or(0, |p| measure(p, &AtomicBool::new(false)).physical),
                    name: a.name,
                    version: Some(a.version),
                    source: Source::MicrosoftStore,
                    path,
                },
            }
        })
        .collect()
}

/// The app with this ID, and all others.
fn find(app: &str) -> Result<(Found, Vec<Found>), String> {
    let mut found = all();
    let at = found.iter().position(|f| f.app.id == app);
    let this = found.swap_remove(at.ok_or("it is not installed any more")?);
    match this.app.block {
        Some(why) => Err(why),
        None => Ok((this, found)),
    }
}

pub(super) fn plan(app: &str, places: &Places, guard: &Guard) -> Result<Plan, String> {
    let (this, others) = find(app)?;
    if this.app.source == Source::MicrosoftStore {
        return Ok(Plan {
            note: Some(
                "Windows removes its data and settings too. This can't be undone, but you can \
                 install the app again from the Store."
                    .into(),
            ),
            ..Plan::default()
        });
    }
    let mut plan = Plan {
        note: Some(
            "This opens the app's own uninstaller. Follow its steps; Windows may ask for an \
             administrator. This can't be undone, but you can install the app again."
                .into(),
        ),
        ..Plan::default()
    };
    let publisher = entry(app).map(|e| e.publisher).unwrap_or_default();
    let mut data = places.data.clone();
    for (dir, is_cache) in &places.data {
        // Such as `Contoso` for `Contoso, Inc.`
        let short = publisher.split(',').next().unwrap_or_default().trim();
        if super::can_name_data(short) {
            data.push((dir.join(short), *is_cache));
        }
    }
    add_named(&mut plan, &data, &this, &others, |p| {
        guard.check_app_data(p, None).map_err(|e| e.to_string())
    });
    Ok(plan)
}

pub(super) fn uninstall(
    app: &str,
    leftovers: &[PathBuf],
    plan: &Plan,
    _: &Places,
    guard: &Guard,
    cancel: &AtomicBool,
    log: &mut AuditLog,
) -> Result<Vec<CleanItem>, String> {
    let (this, _) = find(app)?;
    let done = match app.strip_prefix("store:") {
        Some(id) => remove_store_app(id),
        None => run_uninstaller(app, cancel),
    };
    let is_gone = done.is_ok();
    let item = CleanItem {
        path: this.app.path.unwrap_or_else(|| this.app.name.into()),
        rule_id: RULE_ID.into(),
        bytes: this.app.bytes,
        outcome: done.map_or_else(Outcome::Failed, |()| Outcome::CommandRan),
    };
    log.record(CleanMode::Delete, &item);
    let mut out = vec![item];
    out.extend(remove_leftovers(leftovers, plan, is_gone, log, |p| {
        guard.check_app_data(p, None).map_err(|e| e.to_string())
    }));
    Ok(out)
}

fn remove_store_app(id: &str) -> Result<(), String> {
    let done = powershell(&registry::remove_store_app(id)?, STORE_REMOVE_LIMIT);
    // The list decides, not the answer.
    match store_apps()?.iter().any(|a| a.id == id) {
        false => Ok(()),
        true => Err(done.err().unwrap_or("it is still installed".into())),
    }
}

/// Start the uninstaller and wait until the app is no longer in the list. How
/// the program ends says little: many copy themselves elsewhere, start that
/// copy and end at once.
fn run_uninstaller(app: &str, cancel: &AtomicBool) -> Result<(), String> {
    let uninstaller = entry(app)
        .ok_or("it is not installed any more")?
        .uninstaller(&is_file)?;
    let is_msi = matches!(uninstaller, Uninstaller::Msi(_));
    let mut started = launch::Started::new(&uninstaller)?;
    let mut ended: Option<Instant> = None;
    loop {
        if entry(app).is_none() {
            // It may still be removing the rest of its files.
            let gone = Instant::now();
            while started.is_running() && gone.elapsed() < CLEANUP && !cancel.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
            }
            return Ok(());
        }
        if cancel.load(Relaxed) {
            return Err("you stopped waiting for its uninstaller".into());
        }
        if started.is_running() {
            ended = None;
        } else if ended.get_or_insert_with(Instant::now).elapsed() > GRACE {
            return Err(match started.exit_code() {
                Some(1602) if is_msi => "you cancelled it".into(),
                Some(1618) if is_msi => {
                    "Windows is installing or removing something else; try again later".into()
                }
                Some(1641 | 3010) if is_msi => "Windows finishes this after a restart".into(),
                _ => "its uninstaller ended, but the app is still installed".to_string(),
            });
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Starts a program the way Explorer does, so that Windows can ask for an
/// administrator, and follows it and what it starts.
mod launch {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_CANCELLED, HANDLE, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessId, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    pub struct Started {
        process: Option<OwnedProcess>,
        /// The program, and everything it started.
        family: HashSet<Pid>,
        system: Option<System>,
    }

    struct OwnedProcess(HANDLE);

    // SAFETY: a process handle can be used from any thread.
    unsafe impl Send for OwnedProcess {}

    impl Drop for OwnedProcess {
        fn drop(&mut self) {
            // SAFETY: the handle is open, and closed only here.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    impl Started {
        pub fn new(what: &Uninstaller) -> Result<Self, String> {
            let (program, args) = match what {
                Uninstaller::Program(p, a) => (PathBuf::from(p), a.clone()),
                Uninstaller::Msi(id) => {
                    let windows =
                        std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
                    let program = Path::new(&windows).join(r"System32\msiexec.exe");
                    (program, format!("/x {id}"))
                }
            };
            // The shell needs COM set up in a way this thread may not have.
            let process = std::thread::spawn(move || start(&program, &args))
                .join()
                .map_err(|_| "could not start its uninstaller")??;
            // SAFETY: the handle is open.
            let pid = process.as_ref().map(|p| unsafe { GetProcessId(p.0) });
            Ok(Self {
                process,
                family: pid
                    .filter(|p| *p != 0)
                    .map(Pid::from_u32)
                    .into_iter()
                    .collect(),
                system: System::new().ok(),
            })
        }

        /// Is the program, or something it started, still running?
        pub fn is_running(&mut self) -> bool {
            // SAFETY: the handle is open.
            let first = self
                .process
                .as_ref()
                .is_some_and(|p| unsafe { WaitForSingleObject(p.0, 0) } == WAIT_TIMEOUT);
            let Some(system) = &mut self.system else {
                return first;
            };
            system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing(),
            );
            loop {
                let more: Vec<Pid> = system
                    .processes()
                    .iter()
                    .filter(|(pid, p)| {
                        !self.family.contains(pid)
                            && p.parent().is_some_and(|p| self.family.contains(&p))
                    })
                    .map(|(pid, _)| *pid)
                    .collect();
                if more.is_empty() {
                    break;
                }
                self.family.extend(more);
            }
            first || self.family.iter().any(|p| system.process(*p).is_some())
        }

        pub fn exit_code(&self) -> Option<u32> {
            let mut code = 0;
            // SAFETY: the handle is open and `code` outlives the call.
            let ok = unsafe { GetExitCodeProcess(self.process.as_ref()?.0, &mut code) };
            (ok != 0).then_some(code)
        }
    }

    fn start(program: &Path, args: &str) -> Result<Option<OwnedProcess>, String> {
        let file = wide(program.as_os_str());
        let args = wide(args.as_ref());
        let folder = wide(program.parent().unwrap_or(Path::new("")).as_os_str());
        // SAFETY: zero is valid for every field of this plain struct.
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        info.lpDirectory = folder.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        // SAFETY: this thread is new and ends right after. All strings end with
        // a zero and outlive the call.
        let (ok, error) = unsafe {
            let com = CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let ok = ShellExecuteExW(&mut info);
            let error = GetLastError();
            if com >= 0 {
                CoUninitialize();
            }
            (ok, error)
        };
        if ok == 0 {
            return Err(match error {
                ERROR_CANCELLED => "you did not allow it".into(),
                e => format!("could not start its uninstaller (error {e})"),
            });
        }
        Ok((!info.hProcess.is_null()).then_some(OwnedProcess(info.hProcess)))
    }
}
