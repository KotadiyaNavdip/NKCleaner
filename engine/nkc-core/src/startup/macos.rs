//! macOS: launch agents and daemons, except Apple's. launchd keeps its own list
//! of what is switched off, so their files stay as they are. Other login items
//! are known only to System Settings.

use super::{formats, Item, When, FOR_ALL};
use crate::paths::background_command;
use crate::programs::output_within;
use plist::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(10);

/// Where the switches of the signed-in user are kept.
fn domain() -> String {
    // SAFETY: only returns a number.
    format!("gui/{}", unsafe { libc::getuid() })
}

fn launchctl(args: &[&str]) -> Result<String, String> {
    let mut cmd = background_command("/bin/launchctl");
    let out = output_within(cmd.args(args), LIMIT).map_err(|e| format!("launchctl: {e}"))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => {
            let said = String::from_utf8_lossy(&out.stderr);
            Err(format!("launchctl: {}", said.trim()))
        }
    }
}

fn switches(domain: &str) -> Result<HashMap<String, bool>, String> {
    let text = launchctl(&["print-disabled", domain])?;
    Ok(formats::switched_off(&text).into_iter().collect())
}

pub(super) fn items(home: &Path) -> Result<Vec<Item>, String> {
    let user = switches(&domain())?;
    // Without this, a daemon counts as switched the way its file says.
    let system = switches("system").unwrap_or_default();
    let mut out = read_folder(&home.join("Library/LaunchAgents"), &user, None);
    for (folder, switches) in [
        ("/Library/LaunchAgents", &user),
        ("/Library/LaunchDaemons", &system),
    ] {
        out.extend(read_folder(Path::new(folder), switches, Some(FOR_ALL)));
    }
    Ok(out)
}

fn read_folder(folder: &Path, switches: &HashMap<String, bool>, locked: Option<&str>) -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "plist"))
        .filter_map(|p| read(&p, switches, locked))
        .collect()
}

fn read(file: &Path, switches: &HashMap<String, bool>, locked: Option<&str>) -> Option<Item> {
    let job = Value::from_file(file).ok()?.into_dictionary()?;
    let label = job.get("Label")?.as_string()?;
    let is = |key: &str| job.get(key).and_then(Value::as_boolean) == Some(true);
    let arguments = job.get("ProgramArguments").and_then(Value::as_array);
    let program = job
        .get("Program")
        .or_else(|| arguments?.first())
        .and_then(Value::as_string)
        .map(PathBuf::from);
    let stays_on = match job.get("KeepAlive") {
        Some(Value::Boolean(b)) => *b,
        Some(_) => true,
        None => false,
    };
    let when = if is("RunAtLoad") || stays_on {
        When::SignIn
    } else if job.contains_key("StartInterval") || job.contains_key("StartCalendarInterval") {
        When::Schedule
    } else {
        When::Needed
    };
    let off = switches.get(label).copied();
    // The label becomes part of the name that launchctl gets.
    let odd = label.is_empty() || label.contains('/');
    Some(Item {
        id: file.to_str()?.to_string(),
        name: name(label, program.as_deref()),
        missing: program
            .as_ref()
            .is_some_and(|p| p.is_absolute() && !p.exists()),
        program,
        when,
        on: !off.unwrap_or_else(|| is("Disabled")),
        locked: locked
            .or(odd.then_some("its name cannot be used with launchctl"))
            .map(Into::into),
    })
}

/// The app the program is part of, with the label because an app can have
/// several.
fn name(label: &str, program: Option<&Path>) -> String {
    let app = program.and_then(|p| {
        p.ancestors()
            .filter(|a| a.extension().is_some_and(|e| e == "app"))
            .last()?
            .file_stem()?
            .to_str()
    });
    match app {
        Some(app) => format!("{app} ({label})"),
        None => label.into(),
    }
}

pub(super) fn switch(_: &Path, id: &str, on: bool) -> Result<(), String> {
    let job = Value::from_file(id).map_err(|e| e.to_string())?;
    let label = job.as_dictionary().and_then(|d| d.get("Label"));
    let label = label.and_then(Value::as_string).ok_or("it has no name")?;
    let action = if on { "enable" } else { "disable" };
    launchctl(&[action, &format!("{}/{label}", domain())]).map(drop)
}

/// launchd remembers switches by label, so tests use one of their own.
const OWN: &str = if cfg!(test) {
    "com.nkcleaner.test.login"
} else {
    "com.nkcleaner.app.login"
};

fn own_file(home: &Path) -> PathBuf {
    home.join(format!("Library/LaunchAgents/{OWN}.plist"))
}

pub(super) fn own_id(home: &Path) -> String {
    own_file(home).to_string_lossy().into_owned()
}

/// launchd reads the file at the next sign-in, so nothing starts now.
pub(super) fn add_own(home: &Path, exe: &Path) -> Result<(), String> {
    let exe = exe.to_str().ok_or("the path of NKCleaner is not text")?;
    let arguments = [exe, super::IN_BACKGROUND].map(Value::from).to_vec();
    let job = plist::Dictionary::from_iter([
        ("Label", Value::from(OWN)),
        ("ProgramArguments", Value::Array(arguments)),
        ("RunAtLoad", Value::Boolean(true)),
        // Otherwise macOS slows down everything the app does.
        ("ProcessType", Value::from("Interactive")),
    ]);
    let file = own_file(home);
    let err = |e: &dyn std::fmt::Display| format!("cannot write {}: {e}", file.display());
    std::fs::create_dir_all(file.parent().expect("it is in a folder")).map_err(|e| err(&e))?;
    Value::Dictionary(job)
        .to_file_xml(&file)
        .map_err(|e| err(&e))
}

pub(super) fn remove_own(home: &Path) -> Result<(), String> {
    std::fs::remove_file(own_file(home)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(dir: &Path, name: &str, body: &str) {
        let text = format!(
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>\
             <key>Label</key><string>{name}</string>{body}</dict></plist>"
        );
        std::fs::write(dir.join(format!("{name}.plist")), text).unwrap();
    }

    #[test]
    fn reads_launch_agents() {
        let t = tempfile::tempdir().unwrap();
        let program = |p: &str| {
            format!("<key>ProgramArguments</key><array><string>{p}</string><string>--token=x</string></array>")
        };
        let login = "<key>RunAtLoad</key><true/>";
        agent(t.path(), "a.login", &(program("/bin/ls") + login));
        agent(
            t.path(),
            "b.timer",
            &(program("/Gone.app/Contents/x.app/y")
                + "<key>StartInterval</key><integer>9</integer>"),
        );
        agent(t.path(), "c.off", "<key>Disabled</key><true/>");
        agent(t.path(), "d.switched", login);
        std::fs::write(t.path().join("empty.plist"), "").unwrap();
        std::fs::write(t.path().join("notes.txt"), "x").unwrap();

        let switches = HashMap::from([("d.switched".to_string(), true)]);
        let mut all = read_folder(t.path(), &switches, None);
        all.sort_by(|a, b| a.id.cmp(&b.id));
        let short: Vec<_> = all
            .iter()
            .map(|i| (i.name.as_str(), i.when, i.on, i.missing))
            .collect();
        assert_eq!(
            short,
            [
                ("a.login", When::SignIn, true, false),
                ("Gone (b.timer)", When::Schedule, true, true),
                ("c.off", When::Needed, false, false),
                ("d.switched", When::SignIn, false, false),
            ]
        );
        assert_eq!(all[0].program.as_deref(), Some(Path::new("/bin/ls")));
        assert!(all.iter().all(|i| i.locked.is_none()));
        let shown = read_folder(t.path(), &switches, Some(FOR_ALL));
        assert!(shown.iter().all(|i| i.locked.is_some()));
    }

    #[test]
    fn reads_this_mac() {
        super::super::items(&dirs::home_dir().unwrap()).unwrap();
    }
}
