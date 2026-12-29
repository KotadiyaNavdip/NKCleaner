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
