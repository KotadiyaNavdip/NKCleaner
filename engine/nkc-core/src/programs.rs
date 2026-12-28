//! Find and run other programs, such as git and the tools that rules name.

use crate::paths::background_command;
use std::ffi::OsString;
use std::io::{Error, ErrorKind, Read, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// Where tools are installed that an app started from the desktop does not
/// have on its PATH. Below the home folder unless absolute.
#[cfg(unix)]
const USUAL_FOLDERS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/bin",
    "/snap/bin",
    ".local/bin",
    "Library/pnpm",
    ".local/share/pnpm",
    ".volta/bin",
    ".asdf/shims",
    ".local/share/mise/shims",
];
#[cfg(not(unix))]
const USUAL_FOLDERS: &[&str] = &[
    "AppData/Local/pnpm",
    "AppData/Roaming/npm",
    "scoop/shims",
    ".volta/bin",
    "C:/Program Files/nodejs",
];

fn folders(home: Option<&Path>) -> Vec<PathBuf> {
    let on_path = std::env::var_os("PATH").unwrap_or_default();
    let mut out: Vec<PathBuf> = std::env::split_paths(&on_path).collect();
    let home = home.unwrap_or(Path::new(""));
    out.extend(USUAL_FOLDERS.iter().map(|f| home.join(f)));
    // nvm has a folder for each version of Node.js. The last is the newest,
    // near enough: all this needs is one that works.
    if let Ok(versions) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut v: Vec<PathBuf> = versions.flatten().map(|e| e.path().join("bin")).collect();
        v.sort();
        out.extend(v.into_iter().rev());
    }
    // A relative entry would find programs in whatever folder this runs in.
    out.retain(|d| d.is_absolute());
    out
}

fn find_in(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    // On Windows npm, pnpm and others are `.cmd` files, which are not found by
    // their bare name.
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    folders
        .iter()
        .flat_map(|d| endings.iter().map(move |e| d.join(format!("{name}{e}"))))
        .find(|p| is_program(p))
}

#[cfg(unix)]
fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn is_program(p: &Path) -> bool {
    p.is_file()
}

/// The program `name`, on the PATH or in one of the usual places.
pub fn find(name: &str) -> Option<PathBuf> {
    find_in(&folders(dirs::home_dir().as_deref()), name)
}

/// A command for a rule's `command`. `None` if the program is not installed.
pub(crate) fn command(cmd: &[String]) -> Option<Command> {
    let (name, args) = cmd.split_first()?;
    let folders = folders(dirs::home_dir().as_deref());
    let program = find_in(&folders, name)?;
    // Scripts such as pnpm look for `node` themselves, often next to them.
    let mut path: Vec<PathBuf> = program
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .collect();
    path.extend(folders);
    let mut c = background_command(&program);
    c.args(args).env(
        "PATH",
        std::env::join_paths(path).unwrap_or_else(|_| OsString::new()),
    );
    if let Some(home) = dirs::home_dir() {
        // Not in a project, whose own settings the tool would follow.
        c.current_dir(home);
    }
    Some(c)
}

/// Run a command and collect its output. Stopped, and an error of kind
/// `TimedOut`, if it takes longer than `limit`.
pub(crate) fn output_within(cmd: &mut Command, limit: Duration) -> Result<Output> {
    let start = Instant::now();
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        let elapsed = start.elapsed();
        if elapsed >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(took_too_long(limit));
        }
        // Checks often at first, as most commands take milliseconds.
        std::thread::sleep(
            (elapsed / 8).clamp(Duration::from_micros(500), Duration::from_millis(25)),
        );
    };
    // A program it left running can hold these open. Half an answer must not
    // look like a whole one.
    let whole = |r: Receiver<Result<Vec<u8>>>| {
        r.recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| Err(took_too_long(limit)))
    };
    Ok(Output {
        status,
        stdout: whole(stdout)?,
        stderr: whole(stderr)?,
    })
}

fn took_too_long(limit: Duration) -> Error {
    let why = format!("no answer after {} seconds", limit.as_secs());
    Error::new(ErrorKind::TimedOut, why)
}

fn read_all(from: Option<impl Read + Send + 'static>) -> Receiver<Result<Vec<u8>>> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let read = from.map_or(Ok(0), |mut f| f.read_to_end(&mut out));
        let _ = send.send(read.map(|_| out));
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs_only_where_they_are_installed() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
        }
        let file = if cfg!(windows) { "tool.cmd" } else { "tool" };
        std::fs::write(b.join(file), "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Cannot be run, so it is not the program.
            std::fs::write(a.join(file), "").unwrap();
            let mode = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(b.join(file), mode).unwrap();
        }
        assert_eq!(find_in(&[a.clone(), b.clone()], "tool"), Some(b.join(file)));
        assert_eq!(find_in(&[a, b], "other"), None);
        assert!(command(&["no-such-program-anywhere".into()]).is_none());
        assert!(folders(None).iter().all(|d| d.is_absolute()));
    }

    #[cfg(unix)]
    #[test]
    fn returns_all_output_and_stops_what_takes_too_long() {
        let sh = |script: &str, limit| {
            output_within(Command::new("/bin/sh").args(["-c", script]), limit)
        };
        // More than a pipe holds, on both.
        let script = "head -c 300000 /dev/zero; head -c 300000 /dev/zero >&2; exit 3";
        let out = sh(script, Duration::from_secs(20)).unwrap();
        assert_eq!((out.stdout.len(), out.stderr.len()), (300_000, 300_000));
        assert_eq!(out.status.code(), Some(3));

        let start = Instant::now();
        let e = sh("exec sleep 30", Duration::from_millis(100)).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(10));
    }
}
