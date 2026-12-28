//! Which apps are running. Clearing the cache of an open app can break it, so
//! rules can name apps that must be closed first.

use crate::rules::QuitApp;
use std::path::{Component, Path, PathBuf};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The programs running when this was created.
pub struct RunningApps(Vec<PathBuf>);

impl RunningApps {
    pub fn now() -> Self {
        let Ok(mut sys) = System::new() else {
            return Self(Vec::new());
        };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        Self(
            sys.processes()
                .values()
                // Without permission to see the path, the name has to do.
                .map(|p| p.exe().map_or_else(|| p.name().into(), Path::to_path_buf))
                .collect(),
        )
    }

    /// The program files.
    #[cfg(target_os = "macos")]
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.0
    }

    /// The first of `apps` that is running.
    pub fn first_of<'a>(&self, apps: &'a [QuitApp]) -> Option<&'a QuitApp> {
        apps.iter()
            .find(|a| self.0.iter().any(|exe| belongs_to(exe, &a.process)))
    }
}

/// Is `exe` the program `process`, or on macOS part of the app `process.app`?
fn belongs_to(exe: &Path, process: &str) -> bool {
    if is_command_line_claude(exe) {
        return false;
    }
    let bundle = format!("{process}.app");
    if exe
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n == bundle.as_str()))
    {
        return true;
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

/// Claude Code's program is `claude`, the same as the Claude app's on Windows
/// and Linux. Its installer puts it in `.local`, where the app never is.
fn is_command_line_claude(exe: &Path) -> bool {
    let parts: Vec<String> = exe
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    parts
        .windows(2)
        .any(|w| w[0] == ".local" && w[1] == "bin" || w[0] == "share" && w[1] == "claude")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // Claude Code is not the Claude app.
        no("/home/a/.local/bin/claude", "Claude");
        no("/home/a/.local/share/claude/versions/2.1.0", "Claude");
        #[cfg(not(target_os = "macos"))]
        yes("/opt/cursor/cursor", "Cursor");
        #[cfg(target_os = "macos")]
        no("/opt/homebrew/bin/claude", "Claude");
    }

    #[test]
    fn sees_this_test_running() {
        let exe = std::env::current_exe().unwrap();
        let app = |process: &str| QuitApp {
            app: "Test".into(),
            process: process.trim_end_matches(".exe").into(),
        };
        let me = [app(&exe.file_name().unwrap().to_string_lossy())];
        let running = RunningApps::now();
        assert_eq!(running.first_of(&me), Some(&me[0]));
        assert_eq!(running.first_of(&[app("no-such-program-anywhere")]), None);
    }
}
