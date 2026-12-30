//! Which apps are running. Clearing the cache of an open app can break it, so
//! rules can name apps that must be closed first.

use crate::paths::{canonical, canonical_or_same, is_within};
use crate::rules::QuitApp;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The programs running when this was created.
pub struct RunningApps(Vec<PathBuf>);

impl RunningApps {
    /// An error if the system does not say. That must never be taken to mean
    /// that nothing is running.
    pub fn now() -> Result<Self, String> {
        let mut sys =
            System::new().map_err(|e| format!("cannot see which apps are running: {e}"))?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        let programs: Vec<PathBuf> = sys
            .processes()
            .values()
            .map(|p| program(p.exe(), p.name()))
            .collect();
        // This program is always one of them.
        if programs.is_empty() {
            return Err("cannot see which apps are running".into());
        }
        Ok(Self(programs))
    }

    /// The program files.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.0
    }

    /// The first of `apps` that is running.
    pub fn first_of<'a>(&self, apps: &'a [QuitApp]) -> Option<&'a QuitApp> {
        apps.iter()
            .find(|a| self.0.iter().any(|exe| belongs_to(exe, &a.process)))
    }
}

/// The program file. Without permission to see it, the name has to do; Windows
/// then gives an empty path rather than none.
fn program(exe: Option<&Path>, name: &OsStr) -> PathBuf {
    exe.filter(|e| !e.as_os_str().is_empty())
        .map_or_else(|| name.into(), Path::to_path_buf)
}

/// Is `exe` the program `process`, or on macOS part of the app `process.app`?
/// A `process` with a `/` in it is the end of the program's path.
fn belongs_to(exe: &Path, process: &str) -> bool {
    if process == CLAUDE_CODE {
        return is_command_line_claude(exe);
    }
    if is_command_line_claude(exe) {
        return false;
    }
    if process.contains('/') {
        return exe.ends_with(process);
    }
    let bundle = format!("{process}.app");
    let mut parts = exe.components();
    if parts.any(|c| matches!(c, Component::Normal(n) if n == bundle.as_str())) {
        // `git` and the compilers are in here, and run without Xcode.
        return !parts.as_path().starts_with("Contents/Developer");
    }
    let Some(name) = exe.file_name().map(|n| n.to_string_lossy()) else {
        return false;
    };
    if cfg!(target_os = "macos") {
        // Letter case tells the app `Claude` from the command `claude`.
        name == process
    } else {
        let name = name.to_lowercase();
        name.strip_suffix(".exe").unwrap_or(&name) == process.to_lowercase()
    }
}

/// What rules call Claude Code.
const CLAUDE_CODE: &str = "claude-code";

/// Claude Code's program is `claude`, the same as the Claude app's on Windows
/// and Linux. Its installer puts it in `.local`, where the app never is, and
/// the Claude app keeps its own copy in a `claude-code` folder.
fn is_command_line_claude(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    parts.windows(2).any(|w| {
        w[0] == ".local" && w[1] == "bin"
            || w[0] == "share" && w[1] == "claude"
            || (w[0] == "claude" || w[0] == "caskroom") && w[1] == CLAUDE_CODE
    })
}

/// Files and folders that running programs use, as far as the system tells:
/// the program itself, the folder it works in and the paths it was given.
pub struct UsedPaths(Vec<PathBuf>);

impl UsedPaths {
    /// An error if the system does not say.
    pub fn now() -> Result<Self, String> {
        let mut sys =
            System::new().map_err(|e| format!("cannot see which programs are running: {e}"))?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::Always)
                .with_cwd(UpdateKind::Always)
                .with_cmd(UpdateKind::Always),
        );
        if sys.processes().is_empty() {
            return Err("cannot see which programs are running".into());
        }
        let me = sysinfo::get_current_pid().ok();
        let mut used = HashSet::new();
        for (pid, p) in sys.processes() {
            // This program was given the folders it scans.
            if Some(*pid) == me {
                continue;
            }
            used.extend(p.exe().map(Path::to_path_buf));
            used.extend(p.cwd().map(Path::to_path_buf));
            used.extend(p.cmd().iter().filter_map(|a| path_in(a.to_str()?, p.cwd())));
        }
        Ok(Self(used.iter().map(|p| real_location(p)).collect()))
    }

    /// Is one of them what `matches` looks for?
    #[cfg(target_os = "linux")]
    pub(crate) fn any(&self, matches: impl Fn(&Path) -> bool) -> bool {
        self.0.iter().any(|p| matches(p))
    }

    /// Is something in the folder `dir`, or the file `dir`, in use?
    pub fn within(&self, dir: &Path) -> bool {
        let dir = canonical_or_same(dir);
        self.0.iter().any(|p| is_within(p, &dir))
    }
}

/// The real location of a path whose end may not exist (yet).
fn real_location(p: &Path) -> PathBuf {
    // Joining an empty rest would add a `/`, and `file/` is not a file.
    canonical(p).unwrap_or_else(|_| {
        p.ancestors()
            .skip(1)
            .find_map(|a| Some(canonical(a).ok()?.join(p.strip_prefix(a).ok()?)))
            .unwrap_or_else(|| p.to_path_buf())
    })
}

/// The path in an argument such as `/a/b`, `target/x` or `--out-dir=/a/b`.
fn path_in(arg: &str, cwd: Option<&Path>) -> Option<PathBuf> {
    let value = match arg.split_once('=') {
        Some((option, value)) if option.starts_with('-') => value,
        _ => arg,
    };
    if !value.contains(std::path::is_separator) || value.len() > 1024 {
        return None;
    }
    let p = Path::new(value);
    match p.is_absolute() {
        true => Some(p.to_path_buf()),
        false => Some(cwd?.join(p)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_paths_in_arguments() {
        let cwd = std::env::temp_dir();
        let abs = cwd.join("a").join("b");
        let text = abs.to_str().unwrap();
        assert_eq!(path_in(text, None), Some(abs.clone()));
        assert_eq!(path_in(&format!("--out={text}"), None), Some(abs));
        assert_eq!(path_in("build/x", Some(&cwd)), Some(cwd.join("build/x")));
        assert_eq!(path_in("build/x", None), None);
        assert_eq!(path_in("--release", Some(&cwd)), None);
    }

    #[cfg(unix)]
    #[test]
    fn sees_what_a_program_uses() {
        let t = tempfile::tempdir().unwrap();
        for d in ["works_in", "was_given", "idle", "works"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "read line; true"])
            .stdin(std::process::Stdio::piped())
            .arg(t.path().join("was_given/file"))
            .current_dir(t.path().join("works_in"))
            .spawn()
            .unwrap();
        let used = UsedPaths::now();
        let _ = child.kill();
        let _ = child.wait();
        let used = used.unwrap();
        assert!(used.within(&t.path().join("works_in")));
        assert!(used.within(&t.path().join("was_given")));
        assert!(!used.within(&t.path().join("idle")));
        assert!(!used.within(&t.path().join("works")));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sees_the_file_of_a_running_program() {
        let t = tempfile::tempdir().unwrap();
        let program = canonical(t.path()).unwrap().join("nkc-test-program");
        std::fs::copy("/usr/bin/sleep", &program).unwrap();
        let mut child = std::process::Command::new(&program)
            .arg("20")
            .current_dir("/")
            .spawn()
            .unwrap();
        let used = UsedPaths::now().unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert!(used.any(|p| p == program && !p.to_str().unwrap().ends_with('/')));
    }

    #[test]
    fn finds_the_app_a_program_belongs_to() {
        let yes = |exe: &str, app: &str| assert!(belongs_to(Path::new(exe), app), "{exe} {app}");
        let no = |exe: &str, app: &str| assert!(!belongs_to(Path::new(exe), app), "{exe} {app}");
        yes("/Applications/Cursor.app/Contents/MacOS/Cursor", "Cursor");
        yes(
            "/Applications/Cursor.app/Contents/Frameworks/Cursor Helper.app/Contents/MacOS/Cursor Helper",
            "Cursor",
        );
        no("/Applications/Cursor.app/Contents/MacOS/Cursor", "Code");
        no(
            "/Applications/Antigravity IDE.app/Contents/MacOS/Electron",
            "Antigravity",
        );
        yes("/Applications/Xcode.app/Contents/MacOS/Xcode", "Xcode");
        no(
            "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
            "Xcode",
        );
        yes(
            "/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator",
            "Simulator",
        );
        yes(
            "/Applications/Xcode.app/Contents/Developer/usr/bin/xcodebuild",
            "xcodebuild",
        );
        // Claude Code is not the Claude app.
        no("/home/a/.local/bin/claude", "Claude");
        no("/home/a/.local/share/claude/versions/2.1.0", "Claude");
        for cli in [
            "/home/a/.local/share/claude/versions/2.1.0",
            "/Users/a/Library/Application Support/Claude/claude-code/2.1.0/x/claude.app/Contents/MacOS/claude",
        ] {
            yes(cli, "claude-code");
            no(cli, "Claude");
        }
        no(
            "/Applications/Claude.app/Contents/MacOS/Claude",
            "claude-code",
        );
        // The Java that comes with a JetBrains IDE, and any other.
        yes("/opt/idea/jbr/bin/java", "jbr/bin/java");
        no("/usr/lib/jvm/21/bin/java", "jbr/bin/java");
        #[cfg(not(target_os = "macos"))]
        yes("/opt/cursor/cursor", "Cursor");
        #[cfg(target_os = "macos")]
        no("/opt/homebrew/bin/claude", "Claude");
    }

    #[test]
    fn a_program_without_a_path_goes_by_its_name() {
        let name = OsStr::new("Code.exe");
        assert_eq!(program(None, name), Path::new("Code.exe"));
        assert_eq!(program(Some(Path::new("")), name), Path::new("Code.exe"));
        assert_eq!(program(Some(Path::new("/a/b")), name), Path::new("/a/b"));
    }

    #[test]
    fn sees_this_test_running() {
        let exe = std::env::current_exe().unwrap();
        let app = |process: &str| QuitApp {
            app: "Test".into(),
            process: process.trim_end_matches(".exe").into(),
        };
        let me = [app(&exe.file_name().unwrap().to_string_lossy())];
        let running = RunningApps::now().unwrap();
        assert_eq!(running.first_of(&me), Some(&me[0]));
        assert_eq!(running.first_of(&[app("no-such-program-anywhere")]), None);
    }
}
