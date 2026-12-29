//! Programs that start by themselves when the user signs in.
//!
//! An item is switched off the way the system does it, so that the system shows
//! the same and it can be switched on again. No file or entry of a program is
//! removed. Only the user's own items can be changed: those for all users
//! belong to the administrator and are only shown.

mod formats;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

use serde::Serialize;
use std::path::{Path, PathBuf};

const FOR_ALL: &str = "it is for all users of this computer";

/// When the system starts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    SignIn,
    Schedule,
    /// When something asks for it.
    Needed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Finds it again. Not meant for people.
    pub id: String,
    pub name: String,
    /// What it starts. Without arguments, which can hold passwords.
    pub program: Option<PathBuf>,
    pub when: When,
    pub on: bool,
    /// The program is not there any more, so nothing starts.
    pub missing: bool,
    /// Why it can't be switched here, if so.
    pub locked: Option<String>,
}

/// Everything found, by name.
pub fn items(home: &Path) -> Result<Vec<Item>, String> {
    let mut all = system::items(home)?;
    all.sort_by_key(|i| (i.locked.is_some(), i.name.to_lowercase(), i.id.clone()));
    Ok(all)
}

/// Switch one of the user's items on or off, from the next time they sign in.
/// What is running now keeps running.
pub fn switch(home: &Path, id: &str, on: bool) -> Result<(), String> {
    let find = || -> Result<Item, String> {
        let all = system::items(home)?;
        let item = all.into_iter().find(|i| i.id == id);
        item.ok_or_else(|| "it is not in the list any more".into())
    };
    let item = find()?;
    if let Some(why) = item.locked {
        return Err(why);
    }
    if item.on == on {
        return Ok(());
    }
    system::switch(home, id, on)?;
    match find()?.on == on {
        true => Ok(()),
        false => Err("the system did not accept the change".into()),
    }
}

/// Tells NKCleaner to start without showing its window.
pub const IN_BACKGROUND: &str = "--background";

fn own(home: &Path) -> Result<Option<Item>, String> {
    let id = system::own_id(home);
    Ok(system::items(home)?.into_iter().find(|i| i.id == id))
}

/// Whether NKCleaner itself starts when the user signs in.
pub fn starts_itself(home: &Path) -> Result<bool, String> {
    Ok(own(home)?.is_some_and(|i| i.on))
}

/// Make NKCleaner, the program at `exe`, start when the user signs in, or not
/// any more. This is the only item that is ever added or removed.
pub fn start_itself(home: &Path, exe: &Path, on: bool) -> Result<(), String> {
    if on {
        may_start(exe)?;
        system::add_own(home, exe)?;
        // The user may have switched it off in the system's settings.
        switch(home, &system::own_id(home), true)?;
    } else if own(home)?.is_some() {
        system::remove_own(home)?;
    }
    match starts_itself(home)? == on {
        true => Ok(()),
        false => Err("the system did not accept the change".into()),
    }
}

/// Correct the entry of NKCleaner after the app was moved. Leaves it switched
/// off if it is.
pub fn refresh_itself(home: &Path, exe: &Path) -> Result<(), String> {
    match own(home)? {
        Some(i) if i.program.as_deref() != Some(exe) && may_start(exe).is_ok() => {
            system::add_own(home, exe)
        }
        _ => Ok(()),
    }
}

/// macOS runs an app that was not moved out of its download from a place that
/// is gone after a restart, and a disk image is not there later either.
fn may_start(exe: &Path) -> Result<(), String> {
    let temporary = cfg!(target_os = "macos")
        && (exe.starts_with("/Volumes") || exe.iter().any(|p| p == "AppTranslocation"));
    match temporary {
        true => Err("move NKCleaner to the Applications folder first".into()),
        false => Ok(()),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes_only_itself() {
        let t = tempfile::tempdir().unwrap();
        // Links in the path of the temporary folder would hide the item.
        let home = &t.path().canonicalize().unwrap();
        let exe = home.join("My App/nkcleaner");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        assert!(!starts_itself(home).unwrap());
        start_itself(home, &exe, false).unwrap();

        start_itself(home, &exe, true).unwrap();
        start_itself(home, &exe, true).unwrap();
        let item = own(home).unwrap().unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(item.name, "NKCleaner");
        assert_eq!(item.program.as_deref(), Some(exe.as_path()));
        assert_eq!((item.on, item.missing, &item.locked), (true, false, &None));
        assert_eq!(item.when, When::SignIn);

        let moved = home.join("nkcleaner");
        std::fs::rename(&exe, &moved).unwrap();
        refresh_itself(home, &moved).unwrap();
        assert_eq!(own(home).unwrap().unwrap().program, Some(moved.clone()));

        start_itself(home, &moved, false).unwrap();
        assert!(own(home).unwrap().is_none());
        refresh_itself(home, &moved).unwrap();
        assert!(own(home).unwrap().is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn does_not_start_from_a_disk_image() {
        let t = tempfile::tempdir().unwrap();
        for exe in [
            "/Volumes/NKCleaner/a",
            "/private/var/x/AppTranslocation/y/a",
        ] {
            assert!(start_itself(t.path(), Path::new(exe), true).is_err());
        }
        assert_eq!(std::fs::read_dir(t.path()).unwrap().count(), 0);
    }
}
