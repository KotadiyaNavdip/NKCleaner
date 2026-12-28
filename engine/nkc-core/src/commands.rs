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
const QUESTION_LIMIT: Duration = Duration::from_secs(20);

/// What `cmd` would free. For most commands only the tool knows, so this is all
/// of `path`, an upper bound. `None` if there is nothing to ask, such as when
/// Docker is not running.
pub fn size(cmd: &[String], path: Option<&Path>, cancel: &AtomicBool) -> Option<SizeInfo> {
    let Some(path) = path else {
        return docker_size(cmd);
    };
    let Some(folders) = folders_removed(cmd) else {
        return Some(measure(path, cancel));
    };
    let path = canonical_or_same(path);
    let size = folders
        .iter()
        .map(|f| canonical_or_same(f))
        .filter(|f| f != &path && is_within(f, &path))
        .map(|f| measure(&f, cancel))
        .fold(SizeInfo::default(), SizeInfo::plus);
    Some(size)
}

/// Does `cmd` clean `path`, and not another folder that was set up for it? Only
/// some tools can tell; for the others this is taken for granted.
pub fn cleans(cmd: &[String], path: &Path) -> bool {
    let words: Vec<&str> = cmd.iter().map(String::as_str).collect();
    let ask: &[&str] = match words[..] {
        ["uv", "cache", ..] => &["uv", "cache", "dir"],
        ["go", "clean", "-modcache"] => &["go", "env", "GOMODCACHE"],
        ["pnpm", "store", ..] => &["pnpm", "store", "path"],
        _ => return true,
    };
    answer(ask).is_some_and(|dir| {
        is_within(
            &canonical_or_same(Path::new(&dir)),
            &canonical_or_same(path),
        )
    })
}

/// The first line a program prints, if it succeeds.
fn answer(ask: &[&str]) -> Option<String> {
    let ask: Vec<String> = ask.iter().map(|s| s.to_string()).collect();
    let out = programs::output_within(&mut programs::command(&ask)?, QUESTION_LIMIT).ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let line = text.lines().next()?.trim();
    (out.status.success() && !line.is_empty()).then(|| line.to_string())
}

/// Docker's own idea of what a `prune` can free. `None` unless Docker runs on
/// this computer: its command can also be set up for a server.
fn docker_size(cmd: &[String]) -> Option<SizeInfo> {
    let words: Vec<&str> = cmd.iter().map(String::as_str).collect();
    let ask: &[&str] = match words[..] {
        ["docker", "builder", "prune", ..] => &["system", "df"],
        ["docker", "image", "prune", ..] => &["image", "ls", "--filter", "dangling=true"],
        _ => return None,
    };
    if !docker_is_local() {
        return None;
    }
    let ask: Vec<String> = ["docker"]
        .iter()
        .chain(ask)
        .chain(&["--format", "{{json .}}"])
        .map(|s| s.to_string())
        .collect();
    let out = programs::output_within(&mut programs::command(&ask)?, QUESTION_LIMIT).ok()?;
    if !out.status.success() {
        return None;
    }
    let bytes = docker_bytes(&String::from_utf8_lossy(&out.stdout), words[1] == "builder");
    Some(SizeInfo {
        physical: bytes,
        apparent: bytes,
        reclaimable: bytes,
        files: (bytes > 0).into(),
    })
}

fn docker_is_local() -> bool {
    let host = [
        "context",
        "inspect",
        "--format",
        "{{.Endpoints.docker.Host}}",
    ];
    let ask: Vec<&str> = ["docker"].into_iter().chain(host).collect();
    answer(&ask).is_some_and(|h| h.starts_with("unix://") || h.starts_with("npipe://"))
}

/// Adds up lines of JSON: what is reclaimable of the build cache, or the sizes
/// of images.
fn docker_bytes(lines: &str, build_cache: bool) -> u64 {
    lines
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| !build_cache || v["Type"] == "Build Cache")
        .filter_map(|v| {
            let field = if build_cache { "Reclaimable" } else { "Size" };
            parse_size(v[field].as_str()?)
        })
        .sum()
}

/// Read `1.5GB`, or `1.5GB (30%)`.
fn parse_size(text: &str) -> Option<u64> {
    let text = text.split_whitespace().next()?;
    let at = text.find(|c: char| c.is_ascii_alphabetic())?;
    let unit = match &text[at..] {
        "B" => 1.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((text[..at].parse::<f64>().ok()? * unit) as u64)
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
    if name == "docker" && !docker_is_local() {
        return Err("Docker is not running on this computer".into());
    }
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
    fn reads_sizes_from_docker() {
        let df = r#"{"Active":"1","Reclaimable":"2.5GB (80%)","Size":"3GB","TotalCount":"9","Type":"Images"}
{"Active":"0","Reclaimable":"1.25GB","Size":"1.25GB","TotalCount":"40","Type":"Build Cache"}"#;
        assert_eq!(docker_bytes(df, true), 1_250_000_000);
        let ls = "{\"ID\":\"a\",\"Size\":\"120MB\"}\n{\"ID\":\"b\",\"Size\":\"900kB\"}\n";
        assert_eq!(docker_bytes(ls, false), 120_900_000);
        assert_eq!(docker_bytes("error", true), 0);
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("N/A"), None);
        // Never for a command it does not know.
        assert!(docker_size(&["docker".into(), "volume".into(), "prune".into()]).is_none());
    }

    #[test]
    fn a_command_nobody_can_ask_counts_the_whole_folder() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("x"), vec![1u8; 50_000]).unwrap();
        let s = size(&["tool".into()], Some(t.path()), &AtomicBool::new(false)).unwrap();
        assert!(cleans(&["tool".into()], t.path()));
        assert!(s.reclaimable >= 50_000);
        assert!(run(&["no-such-program-anywhere".into()])
            .unwrap_err()
            .contains("not found"));
    }
}
