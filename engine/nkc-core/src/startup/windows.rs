//! Windows: the Run keys and the Startup folders. Task Manager and Settings
//! note in `StartupApproved` what is switched off, and so does this; the entry
//! itself stays. Startup tasks of Store apps and scheduled tasks are not listed.

use super::{formats, Item, When, FOR_ALL};
use crate::apps::{expand, program_in};
use crate::paths::now_unix;
use std::path::{Path, PathBuf};
use windows_registry::{Key, Type, CURRENT_USER, LOCAL_MACHINE};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const FOLDER: &str = r"Microsoft\Windows\Start Menu\Programs\Startup";

/// Name in an ID, where the entries are, and where their switches are.
const LISTS: &[(&str, &Key, &str, &str)] = &[
    ("user", CURRENT_USER, RUN, "Run"),
    ("machine", LOCAL_MACHINE, RUN, "Run"),
    ("machine32", LOCAL_MACHINE, RUN_32, "Run32"),
];
const USER_FOLDER: &str = "folder";
const SHARED_FOLDER: &str = "sharedfolder";
const FOLDER_SWITCHES: &str = "StartupFolder";

fn is_on(root: &Key, switches: &str, name: &str) -> bool {
    let value = root
        .open(format!(r"{APPROVED}\{switches}"))
        .and_then(|k| k.get_bytes(name));
    formats::approved(value.ok().as_deref())
}

pub(super) fn items(home: &Path) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for (list, root, path, switches) in LISTS {
        let Ok(key) = root.open(path) else { continue };
        let Ok(values) = key.values() else { continue };
        for (name, _) in values {
            // Not text, or empty: nothing that starts.
            let Ok(line) = key.get_string(&name) else {
                continue;
            };
            let line = expand(&line, &|v| std::env::var(v).ok());
            if line.trim().is_empty() || name.is_empty() {
                continue;
            }
            let program = program_in(&line).map(PathBuf::from);
            out.push(Item {
                id: format!("{list}:{name}"),
                on: is_on(root, switches, &name),
                name,
                // Many forms of a command cannot be told apart from a missing
                // program, so this says so only for a plain path in quotes.
                missing: program.is_none() && names_a_missing_file(&line),
                program,
                when: When::SignIn,
                locked: (*list != "user").then(|| FOR_ALL.into()),
            });
        }
    }
    let roaming = dirs::config_dir().unwrap_or_else(|| home.join(r"AppData\Roaming"));
    out.extend(folder(&roaming.join(FOLDER), USER_FOLDER, CURRENT_USER));
    if let Some(shared) = std::env::var_os("ProgramData") {
        let shared = Path::new(&shared).join(FOLDER);
        out.extend(folder(&shared, SHARED_FOLDER, LOCAL_MACHINE));
    }
    Ok(out)
}

fn names_a_missing_file(line: &str) -> bool {
    line.strip_prefix('"')
        .and_then(|l| l.split_once('"'))
        .is_some_and(|(p, _)| Path::new(p).is_absolute() && !Path::new(p).exists())
}

fn folder(dir: &Path, list: &str, root: &Key) -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?.to_string();
            if name.eq_ignore_ascii_case("desktop.ini") || !path.is_file() {
                return None;
            }
            Some(Item {
                id: format!("{list}:{name}"),
                on: is_on(root, FOLDER_SWITCHES, &name),
                name: path.file_stem()?.to_str()?.to_string(),
                missing: false,
                program: Some(path),
                when: When::SignIn,
                locked: (list != USER_FOLDER).then(|| FOR_ALL.into()),
            })
        })
        .collect()
}

pub(super) fn switch(_: &Path, id: &str, on: bool) -> Result<(), String> {
    let (list, name) = id.split_once(':').ok_or("unknown item")?;
    let switches = match list {
        "user" => "Run",
        USER_FOLDER => FOLDER_SWITCHES,
        _ => return Err(FOR_ALL.into()),
    };
    CURRENT_USER
        .create(format!(r"{APPROVED}\{switches}"))
        .and_then(|k| k.set_bytes(name, Type::Bytes, &formats::approval(on, now_unix())))
        .map_err(|e| format!("cannot change the registry: {e}"))
}

/// The installer removes it by this name, see `packaging/windows/nkcleaner.iss`.
const OWN: &str = if cfg!(test) {
    "NKCleaner-test"
} else {
    "NKCleaner"
};

pub(super) fn own_id(_: &Path) -> String {
    format!("user:{OWN}")
}

pub(super) fn add_own(_: &Path, exe: &Path) -> Result<(), String> {
    let exe = exe.to_str().ok_or("the path of NKCleaner is not text")?;
    CURRENT_USER
        .create(RUN)
        .and_then(|k| k.set_string(OWN, format!("\"{exe}\" {}", super::IN_BACKGROUND)))
        .map_err(|e| format!("cannot change the registry: {e}"))
}

pub(super) fn remove_own(_: &Path) -> Result<(), String> {
    if let Ok(k) = CURRENT_USER.create(format!(r"{APPROVED}\Run")) {
        // Not there unless it was switched before.
        let _ = k.remove_value(OWN);
    }
    CURRENT_USER
        .create(RUN)
        .and_then(|k| k.remove_value(OWN))
        .map_err(|e| format!("cannot change the registry: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_computer() {
        items(&dirs::home_dir().unwrap()).unwrap();
    }

    #[test]
    fn switches_a_file_in_the_startup_folder() {
        // A name that nothing uses. Only its switch is written, and removed.
        let id = format!("{USER_FOLDER}:nkc-test-{}.lnk", std::process::id());
        let name = id.split_once(':').unwrap().1;
        for on in [false, true] {
            switch(Path::new(""), &id, on).unwrap();
            assert_eq!(is_on(CURRENT_USER, FOLDER_SWITCHES, name), on);
        }
        let key = CURRENT_USER
            .create(format!(r"{APPROVED}\{FOLDER_SWITCHES}"))
            .unwrap();
        key.remove_value(name).unwrap();
        assert!(switch(Path::new(""), "machine:x", false).is_err());
    }

    #[test]
    fn adds_and_removes_only_itself() {
        use super::super::{own, start_itself, starts_itself};
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("My App.exe");
        std::fs::write(&exe, "").unwrap();
        start_itself(t.path(), &exe, true).unwrap();
        let item = own(t.path()).unwrap().unwrap();
        start_itself(t.path(), &exe, false).unwrap();
        assert!(!starts_itself(t.path()).unwrap());
        assert!(item.on && !item.missing && item.locked.is_none());
        assert!(item.program.unwrap().ends_with("My App.exe"));
    }

    #[test]
    fn says_missing_only_when_sure() {
        assert!(names_a_missing_file(r#""C:\nowhere\x.exe" --hide"#));
        assert!(!names_a_missing_file(r"C:\nowhere\x.exe"));
        assert!(!names_a_missing_file("rundll32 x.dll,Run"));
    }
}
