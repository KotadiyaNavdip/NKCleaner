//! Rules that clean with a tool's own command instead of the Trash.

use crate::model::SizeInfo;
use crate::paths::{canonical_or_same, is_within};
use crate::programs;
use crate::size::measure;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Emptying a large store on a slow disk can take minutes.
const TIME_LIMIT: Duration = Duration::from_secs(30 * 60);
const QUESTION_LIMIT: Duration = Duration::from_secs(60);

/// What `cmd` would free in `path`. For most commands only the tool knows, so
/// this is all of `path`, an upper bound.
pub fn size(cmd: &[String], path: &Path, cancel: &AtomicBool) -> SizeInfo {
    let Some(folders) = folders_removed(cmd) else {
        return measure(path, cancel);
    };
    let path = canonical_or_same(path);
    folders
        .iter()
        .map(|f| canonical_or_same(f))
        .filter(|f| f != &path && is_within(f, &path))
        .map(|f| measure(&f, cancel))
        .fold(SizeInfo::default(), SizeInfo::plus)
}

/// The folders `cmd` would remove, if there is a way to ask.
fn folders_removed(cmd: &[String]) -> Option<Vec<PathBuf>> {
    if cmd != ["xcrun", "simctl", "delete", "unavailable"] {
        return None;
    }
    let list = ["xcrun", "simctl", "list", "devices", "unavailable", "-j"].map(String::from);
    let out = programs::output_within(&mut programs::command(&list)?, QUESTION_LIMIT).ok()?;
    unavailable_simulators(&out.stdout)
}

fn unavailable_simulators(json: &[u8]) -> Option<Vec<PathBuf>> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let devices = v.get("devices")?.as_object()?.values();
    let folders = devices
        .filter_map(|runtime| runtime.as_array())
        .flatten()
        .filter(|d| d["isAvailable"] == false)
        // `.../Devices/<id>/data`
        .filter_map(|d| Some(Path::new(d["dataPath"].as_str()?).parent()?.to_path_buf()))
        .collect();
    Some(folders)
}

/// Run a rule's command.
pub fn run(cmd: &[String]) -> Result<(), String> {
    let name = cmd.first().ok_or("empty command")?;
    let mut c = programs::command(cmd).ok_or_else(|| format!("{name} was not found"))?;
    match programs::output_within(&mut c, TIME_LIMIT) {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "{name} exited with {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("cannot run {name}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_which_simulators_are_unavailable() {
        let json = br#"{"devices": {
            "iOS-26": [
                {"isAvailable": false, "dataPath": "/d/Devices/A/data"},
                {"isAvailable": true, "dataPath": "/d/Devices/B/data"}
            ],
            "iOS-27": []
        }}"#;
        assert_eq!(
            unavailable_simulators(json),
            Some(vec![PathBuf::from("/d/Devices/A")])
        );
        assert_eq!(unavailable_simulators(b"xcrun: error"), None);
    }

    #[test]
    fn a_command_nobody_can_ask_counts_the_whole_folder() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("x"), vec![1u8; 50_000]).unwrap();
        let s = size(&["tool".into()], t.path(), &AtomicBool::new(false));
        assert!(s.reclaimable >= 50_000);
        assert!(run(&["no-such-program-anywhere".into()])
            .unwrap_err()
            .contains("not found"));
    }
}
