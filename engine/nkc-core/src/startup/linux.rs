//! Linux: the autostart folders of the desktop. The user's own file is switched
//! off with `Hidden=true`, which every desktop knows. System services are not
//! listed.

use super::{formats, Item, When, FOR_ALL};
use crate::apps::first_program;
use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn user_folder(home: &Path) -> PathBuf {
    dirs::config_dir()
        .filter(|c| c.starts_with(home))
        .unwrap_or_else(|| home.join(".config"))
        .join("autostart")
}

fn system_folders() -> Vec<PathBuf> {
    let set = std::env::var_os("XDG_CONFIG_DIRS").filter(|v| !v.is_empty());
    std::env::split_paths(&set.unwrap_or_else(|| "/etc/xdg".into()))
        .filter(|d| d.is_absolute())
        .map(|d| d.join("autostart"))
        .collect()
}

pub(super) fn items(home: &Path) -> Result<Vec<Item>, String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    Ok(read(&user_folder(home), &system_folders(), &desktop))
}

fn read(user: &Path, system: &[PathBuf], desktop: &str) -> Vec<Item> {
    let mut out = Vec::new();
    // Of files with the same name, only the first counts: the user's, then
    // those of the system.
    let mut seen = HashSet::new();
    let folders = system.iter().map(|d| (d.as_path(), true));
    for (folder, for_all) in [(user, false)].into_iter().chain(folders) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().is_none_or(|e| e != "desktop") {
                continue;
            }
            let Some(name) = path.file_name().map(|n| n.to_os_string()) else {
                continue;
            };
            if seen.insert(name) {
                out.extend(item(&path, for_all, desktop));
            }
        }
    }
    out
}

fn item(path: &Path, for_all: bool, desktop: &str) -> Option<Item> {
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    let key = |k: &str| formats::desktop_key(&text, k).filter(|v| !v.is_empty());
    // Parts of the desktop itself, or for another one.
    if for_all && key("NoDisplay") == Some("true") || !formats::starts_on(&text, desktop) {
        return None;
    }
    let command = key("Exec");
    let program = command.and_then(first_program);
    let locked = if for_all {
        Some(FOR_ALL)
    } else if !crate::paths::is_real_file(path) {
        Some("it is a link to another file")
    } else if command.is_none() {
        // Such a file only switches off the one of the system.
        Some("it has no command of its own")
    } else {
        None
    };
    let there = |p: &str| match p.contains('/') {
        true => Path::new(p).exists(),
        false => crate::programs::find(p).is_some(),
    };
    let needs = key("TryExec").map(String::from).or(program.clone());
    Some(Item {
        id: path.to_str()?.to_string(),
        name: match key("Name") {
            Some(n) => n.into(),
            None => path.file_stem()?.to_string_lossy().into_owned(),
        },
        missing: needs.is_some_and(|p| !there(&p)),
        program: program.map(PathBuf::from),
        when: When::SignIn,
        on: formats::desktop_is_on(&text),
        locked: locked.map(Into::into),
    })
}

pub(super) fn switch(_: &Path, id: &str, on: bool) -> Result<(), String> {
    let path = Path::new(id);
    let err = |e: std::io::Error| format!("cannot change {}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(err)?;
    let new = formats::desktop_switched(&text, on).ok_or("it is not a desktop file")?;
    let mode = std::fs::metadata(path).map_err(err)?.permissions().mode();
    // Written next to it and then moved in place, so it is never half written.
    let part = path.with_extension("desktop.nkc-new");
    let write = || {
        let mut f = std::fs::File::create_new(&part)?;
        f.write_all(new.as_bytes())?;
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
        std::fs::rename(&part, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&part);
        err(e)
    })
}

fn own_file(home: &Path) -> PathBuf {
    user_folder(home).join("com.nkcleaner.nkcleaner.desktop")
}

pub(super) fn own_id(home: &Path) -> String {
    own_file(home).to_string_lossy().into_owned()
}

pub(super) fn add_own(home: &Path, exe: &Path) -> Result<(), String> {
    // These have a meaning in `Exec`, and no usual path has them.
    let exe = exe
        .to_str()
        .filter(|e| !e.contains(['"', '`', '$', '\\', '%']) && !e.contains(char::is_control))
        .ok_or("the path of NKCleaner has characters that cannot be used here")?;
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=NKCleaner\n\
         Icon=com.nkcleaner.nkcleaner\nExec=\"{exe}\" {}\nTryExec={exe}\n",
        super::IN_BACKGROUND
    );
    let file = own_file(home);
    std::fs::create_dir_all(file.parent().expect("it is in a folder"))
        .and_then(|()| std::fs::write(&file, text))
        .map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub(super) fn remove_own(home: &Path) -> Result<(), String> {
    std::fs::remove_file(own_file(home)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(dir: &Path, name: &str, lines: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, format!("[Desktop Entry]\nType=Application\n{lines}")).unwrap();
        p
    }

    #[test]
    fn lists_what_starts_on_this_desktop() {
        let t = tempfile::tempdir().unwrap();
        let (user, system) = (t.path().join("user"), t.path().join("system"));
        write(&user, "a.desktop", "Name=Mine\nExec=/bin/sh -c x\n");
        write(&user, "b.desktop", "Name=Gone\nExec=/nowhere/b\n");
        write(&user, "both.desktop", "Hidden=true\n");
        write(&user, "kde.desktop", "Name=K\nExec=sh\nOnlyShowIn=KDE;\n");
        std::os::unix::fs::symlink(user.join("a.desktop"), user.join("link.desktop")).unwrap();
        write(&system, "both.desktop", "Name=Both\nExec=sh\n");
        write(&system, "part.desktop", "Name=P\nExec=sh\nNoDisplay=true\n");
        write(&system, "tool.desktop", "Name=Tool\nExec=sh\n");

        let mut all = read(&user, &[system], "ubuntu:GNOME");
        all.sort_by(|a, b| a.id.cmp(&b.id));
        let short: Vec<_> = all
            .iter()
            .map(|i| (i.name.as_str(), i.on, i.missing, i.locked.is_some()))
            .collect();
        assert_eq!(
            short,
            [
                ("Tool", true, false, true),
                ("Mine", true, false, false),
                ("Gone", true, true, false),
                ("both", false, false, true),
                ("Mine", true, false, true),
            ]
        );
        assert_eq!(all[1].program.as_deref(), Some(Path::new("/bin/sh")));
    }

    #[test]
    fn switches_off_and_on_again() {
        let t = tempfile::tempdir().unwrap();
        let p = write(t.path(), "a.desktop", "Name=A\nExec=sh\n");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        let before = fs::read_to_string(&p).unwrap();
        let is_on = || item(&p, false, "").unwrap().on;
        switch(t.path(), p.to_str().unwrap(), false).unwrap();
        assert!(!is_on());
        switch(t.path(), p.to_str().unwrap(), true).unwrap();
        assert!(is_on());
        let after = fs::read_to_string(&p).unwrap();
        assert_eq!(after.replace("Hidden=false\n", ""), before);
        let mode = fs::metadata(&p).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 1);
    }
}
