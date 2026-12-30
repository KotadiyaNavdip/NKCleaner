//! How each system writes down what is switched off. Only text and bytes, so
//! that all of it is tested on every system.
#![cfg_attr(not(test), allow(dead_code))]

/// The labels that `launchctl print-disabled` lists, and whether each is off:
/// `"com.example.agent" => disabled`, or `=> true` on older systems.
pub fn switched_off(text: &str) -> Vec<(String, bool)> {
    text.lines()
        .filter_map(|l| {
            let (label, state) = l.trim().strip_prefix('"')?.split_once("\" => ")?;
            let off = match state.trim() {
                "disabled" | "true" => true,
                "enabled" | "false" => false,
                _ => return None,
            };
            Some((label.to_string(), off))
        })
        .collect()
}

/// Windows notes in 12 bytes whether an item may start: an even first byte
/// means yes. When it was switched off follows, as a FILETIME. Task Manager and
/// Settings use the same, but Microsoft does not describe it.
pub fn approved(value: Option<&[u8]>) -> bool {
    value
        .and_then(|v| v.first())
        .is_none_or(|b| b.is_multiple_of(2))
}

pub fn approval(on: bool, unix_secs: i64) -> [u8; 12] {
    let mut out = [0; 12];
    out[0] = if on { 2 } else { 3 };
    if !on {
        // Counted from 1601 in steps of 100 ns.
        let since_1601 = (unix_secs + 11_644_473_600).max(0) as u64 * 10_000_000;
        out[4..].copy_from_slice(&since_1601.to_le_bytes());
    }
    out
}

const HEADER: &str = "[Desktop Entry]";
const HIDDEN: &str = "Hidden";
/// GNOME's own switch, which other desktops do not know.
const GNOME: &str = "X-GNOME-Autostart-enabled";

/// The value of a key in the main part of a desktop file.
pub fn desktop_key<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .map(str::trim)
        .skip_while(|l| *l != HEADER)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim())
}

pub fn desktop_is_on(text: &str) -> bool {
    desktop_key(text, HIDDEN) != Some("true") && desktop_key(text, GNOME) != Some("false")
}

/// Does it start on this desktop? `current` is `XDG_CURRENT_DESKTOP`.
pub fn starts_on(text: &str, current: &str) -> bool {
    let names_it = |list: &str| {
        list.split(';')
            .any(|d| !d.is_empty() && current.split(':').any(|c| c == d))
    };
    match (
        desktop_key(text, "OnlyShowIn"),
        desktop_key(text, "NotShowIn"),
    ) {
        (Some(only), _) => names_it(only),
        (None, Some(not)) => !names_it(not),
        (None, None) => true,
    }
}

/// The same file switched on or off. All other lines stay as they are.
pub fn desktop_switched(text: &str, on: bool) -> Option<String> {
    let mut set = vec![(HIDDEN, if on { "false" } else { "true" })];
    if on && desktop_key(text, GNOME) == Some("false") {
        set.push((GNOME, "true"));
    }
    let mut out = String::new();
    let (mut found, mut inside) = (false, false);
    for line in text.split_inclusive('\n') {
        let l = line.trim();
        if l.starts_with('[') {
            inside = l == HEADER && !found;
            out.push_str(line);
            if inside {
                found = true;
                if !line.ends_with('\n') {
                    out.push('\n');
                }
                for (key, value) in &set {
                    if desktop_key(text, key).is_none() {
                        out.push_str(&format!("{key}={value}\n"));
                    }
                }
            }
            continue;
        }
        let key = l.split_once('=').map(|(k, _)| k.trim());
        match set.iter().find(|(k, _)| inside && Some(*k) == key) {
            Some((key, value)) => out.push_str(&format!("{key}={value}\n")),
            None => out.push_str(line),
        }
    }
    found.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_launchd_has_switched_off() {
        let text = "\n\tdisabled services = {\n\t\t\"com.a.helper\" => disabled\n\
                    \t\t\"com.b\" => enabled\n\t\t\"com.c\" => true\n\t}\n";
        let want = [("com.a.helper", true), ("com.b", false), ("com.c", true)];
        let want: Vec<_> = want.map(|(l, off)| (l.to_string(), off)).into();
        assert_eq!(switched_off(text), want);
        assert!(switched_off("Could not print").is_empty());
    }

    #[test]
    fn reads_and_writes_approvals() {
        for on in [None, Some(&[][..]), Some(&[2; 12]), Some(&[6]), Some(&[0])] {
            assert!(approved(on), "{on:?}");
        }
        for off in [3, 7, 1] {
            assert!(!approved(Some(&[off, 0, 0])));
        }
        assert_eq!(approval(true, 5), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let off = approval(false, 0);
        assert_eq!(off[..4], [3, 0, 0, 0]);
        // The start of 1970 as a FILETIME.
        let time = u64::from_le_bytes(off[4..].try_into().unwrap());
        assert_eq!(time, 116_444_736_000_000_000);
        assert!(!approved(Some(&off)));
    }

    const FILE: &str = "# mine\n[Desktop Entry]\nName=Notes\nExec=notes --hide\n\n\
                        [Desktop Action new]\nName=New\nHidden=x\n";

    #[test]
    fn switches_a_desktop_file_and_keeps_the_rest() {
        assert!(desktop_is_on(FILE));
        let off = desktop_switched(FILE, false).unwrap();
        assert!(!desktop_is_on(&off));
        assert_eq!(off, FILE.replacen("Entry]\n", "Entry]\nHidden=true\n", 1));
        let on = desktop_switched(&off, true).unwrap();
        assert!(desktop_is_on(&on));
        assert_eq!(on, off.replace("Hidden=true", "Hidden=false"));
        assert_eq!(desktop_switched(&on, false).unwrap(), off);
        assert_eq!(desktop_switched("Name=x\n", false), None);
        let bare = desktop_switched("[Desktop Entry]", false).unwrap();
        assert_eq!(bare, "[Desktop Entry]\nHidden=true\n");
    }

    #[test]
    fn undoes_the_switch_of_gnome_as_well() {
        let off = "[Desktop Entry]\nName=a\nX-GNOME-Autostart-enabled=false\n";
        assert!(!desktop_is_on(off));
        let on = desktop_switched(off, true).unwrap();
        assert!(desktop_is_on(&on), "{on}");
        assert!(on.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn some_files_are_for_other_desktops() {
        let only = "[Desktop Entry]\nOnlyShowIn=KDE;LXQt;\n";
        assert!(!starts_on(only, "ubuntu:GNOME"));
        assert!(starts_on(only, "KDE"));
        let not = "[Desktop Entry]\nNotShowIn=GNOME;\n";
        assert!(!starts_on(not, "ubuntu:GNOME"));
        assert!(starts_on(not, "KDE"));
        assert!(starts_on(FILE, ""));
    }
}
