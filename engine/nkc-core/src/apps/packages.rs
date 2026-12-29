//! Reads what apt, dpkg, Snap, Flatpak and `.desktop` files say. Only text in
//! and answers out, so that it can be tested on every system.

use std::path::Path;

/// Parts of the desktop. Removing one of them can leave a computer that no
/// longer starts, shows nothing or cannot install anything. A `*` stands for
/// any ending.
const SYSTEM_PACKAGES: &[&str] = &[
    "apt",
    "base-files",
    "bash",
    "cinnamon",
    "cinnamon-session",
    "coreutils",
    "cryptsetup*",
    "dbus*",
    "dpkg",
    "gdm3",
    "gnome-control-center",
    "gnome-session*",
    "gnome-shell",
    "grub*",
    "init",
    "initramfs-tools*",
    "kde-plasma-desktop",
    "kubuntu-desktop*",
    "libc6",
    "libpam*",
    "lightdm*",
    "linux-generic*",
    "linux-headers*",
    "linux-image*",
    "linux-modules*",
    "lubuntu-desktop*",
    "lvm2",
    "mate-desktop-environment*",
    "mutter*",
    "nautilus",
    "network-manager",
    "nvidia-driver*",
    "openssh-server",
    "pipewire*",
    "pkexec",
    "plasma-desktop",
    "plasma-workspace",
    "policykit*",
    "polkitd",
    "pop-desktop*",
    "python3",
    "sddm*",
    "shim-signed",
    "snapd",
    "sudo",
    "systemd*",
    "ubuntu-advantage*",
    "ubuntu-budgie-desktop*",
    "ubuntu-cinnamon-desktop*",
    "ubuntu-desktop*",
    "ubuntu-drivers-common",
    "ubuntu-mate-desktop*",
    "ubuntu-minimal",
    "ubuntu-pro*",
    "ubuntu-release-upgrader*",
    "ubuntu-server*",
    "ubuntu-session*",
    "ubuntu-standard",
    "ubuntu-unity-desktop*",
    "ubuntu-wayland",
    "ubuntustudio-desktop*",
    "update-manager*",
    "xfce4",
    "xfce4-session",
    "xorg*",
    "xserver-xorg*",
    "xubuntu-desktop*",
];

/// The same for snaps. Bases and shared parts are not apps in the first place.
const SYSTEM_SNAPS: &[&str] = &[
    "snapd*",
    "snap-store",
    "firmware-updater",
    "desktop-security-center",
    "prompting-client",
    "ubuntu-desktop*",
];

fn matches_one(name: &str, list: &[&str]) -> bool {
    list.iter().any(|p| match p.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => name == *p,
    })
}

/// `name` can have the architecture at its end, such as `libc6:i386`.
pub fn is_system_package(name: &str) -> bool {
    matches_one(name.split(':').next().unwrap_or(name), SYSTEM_PACKAGES)
}

pub fn is_system_snap(name: &str) -> bool {
    matches_one(name, SYSTEM_SNAPS)
}

/// What may be given to dpkg, snap and flatpak as a name: never an option.
pub fn is_plain_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-._:".contains(c))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DesktopFile {
    pub name: String,
    /// Not hidden from the menu.
    pub shown: bool,
    /// The program it starts, with its path if it has one.
    pub program: Option<String>,
    pub window_class: Option<String>,
    pub snap: Option<String>,
}

/// `None` if it does not describe an app.
pub fn desktop_file(text: &str) -> Option<DesktopFile> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|l| *l == "[Desktop Entry]")?;
    let mut out = DesktopFile {
        shown: true,
        ..DesktopFile::default()
    };
    // The actions after it have names and programs of their own.
    for (key, value) in lines
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('='))
    {
        let value = value.trim();
        match key.trim() {
            "Type" if value != "Application" => return None,
            "Name" => out.name = value.into(),
            "NoDisplay" | "Hidden" if value == "true" => out.shown = false,
            "Exec" => out.program = first_program(value),
            "StartupWMClass" => out.window_class = Some(value.into()),
            "X-SnapInstanceName" => out.snap = Some(value.into()),
            _ => {}
        }
    }
    (!out.name.is_empty()).then_some(out)
}

/// The program in an `Exec` line such as `env A=b "/opt/My App/run" --x %U`.
pub fn first_program(exec: &str) -> Option<String> {
    words(exec)
        .into_iter()
        .find(|w| w != "env" && !w.ends_with("/env") && !w.contains('='))
}

fn words(line: &str) -> Vec<String> {
    let (mut out, mut word) = (Vec::new(), None::<String>);
    let (mut quoted, mut chars) = (false, line.chars());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            '\\' => word.get_or_insert_default().extend(chars.next()),
            c if c.is_whitespace() && !quoted => out.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    out
}

/// `(package, file)` from `dpkg-query --search`.
pub fn owners(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.starts_with("diversion by "))
        .filter_map(|l| l.split_once(": "))
        .flat_map(|(packages, file)| {
            packages.split(", ").map(move |p| {
                let name = p.split(':').next().unwrap_or(p);
                (name.to_string(), file.to_string())
            })
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
    /// With the architecture where dpkg needs it.
    pub name: String,
    pub version: String,
    pub bytes: u64,
    /// dpkg or the distribution says that the system needs it.
    pub needed: bool,
}

/// The format to ask `dpkg-query --show` for, one line for each package.
pub const PACKAGE_FORMAT: &str = "${binary:Package}\\t${Version}\\t${Installed-Size}\\t\
     ${Essential}\\t${Protected}\\t${Priority}\\t${db:Status-Abbrev}\\n";

pub fn packages(text: &str) -> Vec<Package> {
    text.lines()
        .filter_map(|l| {
            let [name, version, kib, essential, protected, priority, status] =
                l.split('\t').collect::<Vec<_>>()[..]
            else {
                return None;
            };
            // `ii`: wanted and installed.
            status.starts_with("ii").then(|| Package {
                name: name.into(),
                version: version.into(),
                bytes: kib.parse::<u64>().unwrap_or(0) * 1024,
                needed: essential == "yes"
                    || protected == "yes"
                    || ["required", "important"].contains(&priority),
            })
        })
        .collect()
}

/// The packages that `apt-get --simulate remove` would remove, sorted. An error
/// if it would do anything else as well, or not remove `package`.
pub fn simulation(text: &str, package: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for l in text.lines() {
        let mut words = l.split_whitespace();
        match words.next() {
            Some("Remv") => out.extend(words.next().map(str::to_string)),
            Some("Inst" | "Conf" | "Purg") => {
                return Err("apt would change other packages for this; use apt yourself".into())
            }
            _ => {}
        }
    }
    let bare = |n: &str| n.split(':').next().unwrap_or(n).to_string();
    if !out.iter().any(|n| bare(n) == bare(package)) {
        return Err("apt would not remove it".into());
    }
    if !out.iter().all(|n| is_plain_name(n)) {
        return Err("cannot read what apt would remove".into());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `(name, version, revision)` of the snaps that are apps, from `snap list`.
pub fn snaps(text: &str) -> Vec<(String, String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let words: Vec<&str> = l.split_whitespace().collect();
            let ([name, version, revision, ..], notes) = (&words[..], words.last()?) else {
                return None;
            };
            let other = [
                "base", "core", "disabled", "gadget", "kernel", "os", "snapd",
            ];
            (is_plain_name(name) && !notes.split(',').any(|n| other.contains(&n)))
                .then(|| (name.to_string(), version.to_string(), revision.to_string()))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flatpak {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Installed for this user only, not for all.
    pub user: bool,
}

/// The columns to ask `flatpak list` for.
pub const FLATPAK_COLUMNS: &str = "--columns=application,name,version,installation";

pub fn flatpaks(text: &str) -> Vec<Flatpak> {
    text.lines()
        .filter_map(|l| {
            let [id, name, version, installation] = l.split('\t').collect::<Vec<_>>()[..] else {
                return None;
            };
            // There can be others, in places only their administrator knows.
            let user = match installation.trim() {
                "user" => true,
                "system" => false,
                _ => return None,
            };
            is_app_id(id).then(|| Flatpak {
                id: id.into(),
                name: if name.is_empty() { id } else { name }.into(),
                version: version.into(),
                user,
            })
        })
        .collect()
}

/// `org.example.App`: the form that Flatpak requires, and that other apps use
/// for a name nobody else has.
pub fn is_app_id(id: &str) -> bool {
    is_plain_name(id)
        && !id.contains([':', '+'])
        && id.split('.').count() >= 3
        && id.split('.').all(|p| !p.is_empty())
}

/// The names under which an app from a package can keep data, other than IDs.
pub fn data_names(package: Option<&str>, file: &DesktopFile, stem: &str) -> Vec<String> {
    let program = file
        .program
        .as_deref()
        .and_then(|p| Path::new(p).file_name()?.to_str());
    let mut out: Vec<String> = [
        package,
        Some(file.name.as_str()),
        file.window_class.as_deref(),
        program,
        Some(stem),
    ]
    .into_iter()
    .flatten()
    .filter(|n| !is_app_id(n) && super::can_name_data(n))
    .map(str::to_string)
    .collect();
    out.sort();
    out.dedup();
    out
}

/// `Foo` for `Foo-1.2.3-x86_64` or `foo_1.2`: what an AppImage is called.
pub fn appimage_name(stem: &str) -> String {
    let end = stem
        .match_indices(['-', '_', ' '])
        .map(|(i, _)| i)
        .find(|i| {
            let rest = stem[i + 1..].trim_start_matches(['v', 'V']);
            rest.starts_with(|c: char| c.is_ascii_digit())
                || ["x86", "amd64", "arm", "aarch64", "linux"]
                    .iter()
                    .any(|a| rest.to_lowercase().starts_with(a))
        });
    stem[..end.filter(|e| *e > 0).unwrap_or(stem.len())].to_string()
}

/// Why pkexec, snap or flatpak did not remove an app, in words for the user.
pub fn why_not(code: Option<i32>, said: &str) -> String {
    let lower = said.to_lowercase();
    // pkexec, snap and flatpak, in this order.
    let cannot_ask = [
        "no authentication agent",
        "access denied",
        "not allowed for user",
    ];
    if cannot_ask.iter().any(|w| lower.contains(w)) {
        return "the system could not ask for your password; remove it in the software app or \
                in a terminal"
            .into();
    }
    // pkexec: the user closed the question.
    if code == Some(126) || lower.contains("not authorized") || lower.contains("dismissed") {
        return "you did not allow it".into();
    }
    // The first message says what is wrong, the later ones what follows.
    let line = said
        .lines()
        .map(str::trim)
        .find(|l| l.to_lowercase().contains("error"))
        .or_else(|| said.lines().map(str::trim).find(|l| !l.is_empty()));
    match line {
        Some(l) => l.chars().take(300).collect(),
        None => "it could not be removed".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Printed by Ubuntu 24.04.
    const SIMULATED: &str = "NOTE: This is only a simulation!
      apt-get needs root privileges for real execution.
Reading package lists...
The following packages will be REMOVED:
  libmousepad0 mousepad
0 upgraded, 0 newly installed, 2 to remove and 157 not upgraded.
Remv mousepad [0.6.1-1build2]
Remv libmousepad0 [0.6.1-1build2]
";

    #[test]
    fn reads_what_apt_would_remove() {
        let ok = ["libmousepad0", "mousepad"].map(String::from).to_vec();
        assert_eq!(simulation(SIMULATED, "mousepad"), Ok(ok.clone()));
        assert_eq!(simulation(SIMULATED, "libmousepad0:arm64"), Ok(ok));
        assert!(simulation(SIMULATED, "gedit").is_err());
        assert!(simulation("", "gedit").is_err());
        let more = format!("{SIMULATED}Inst other (1.0 Ubuntu:24.04 [arm64])\n");
        assert!(simulation(&more, "mousepad").is_err());
        assert!(simulation("Remv mousepad [1]\nRemv --force-all [1]", "mousepad").is_err());
    }

    #[test]
    fn knows_what_the_system_needs() {
        for p in [
            "ubuntu-desktop",
            "ubuntu-desktop-minimal",
            "gnome-shell",
            "libc6:i386",
            "linux-image-6.8.0-31-generic",
            "snapd",
        ] {
            assert!(is_system_package(p), "{p}");
        }
        for p in ["gnome-calculator", "code", "aptitude", "python3-tk"] {
            assert!(!is_system_package(p), "{p}");
        }
        assert!(is_system_snap("snap-store") && !is_system_snap("firefox"));
    }

    #[test]
    fn reads_owners_and_packages() {
        let text = "diversion by a from: /usr/share/applications/x.desktop
mousepad: /usr/share/applications/org.xfce.mousepad.desktop
foo:amd64, bar: /usr/share/applications/both.desktop
";
        let got = owners(text);
        let names: Vec<_> = got.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, ["mousepad", "foo", "bar"]);
        assert_eq!(got[2].1, "/usr/share/applications/both.desktop");

        let text = "mousepad\t0.6.1-1build2\t2000\tno\tno\toptional\tii \n\
                    sudo\t1.9\t10\tno\tyes\toptional\tii \n\
                    gone\t1\t10\tno\tno\toptional\trc \n";
        let got = packages(text);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].bytes, got[0].needed), (2000 * 1024, false));
        assert!(got[1].needed);
    }

    #[test]
    fn reads_snaps_and_flatpaks() {
        let text = "Name          Version   Rev    Tracking       Publisher      Notes
core24        20261106  2323   latest/stable  canonical**    base
snapd         2.78      28331  latest/stable  canonical**    snapd
old           1         2      latest/stable  someone        disabled,classic
sublime-text  4215      271    latest/stable  snapcrafters*  classic
";
        assert_eq!(
            snaps(text),
            [("sublime-text".into(), "4215".into(), "271".into())]
        );

        let text = "org.nkctest.Hello\tHello\t\tsystem\norg.nkctest.Hello\tHello\t1.2\tuser\n\
                    org.a.B\tB\t1\tother\n--all\tx\t1\tuser\n";
        let got = flatpaks(text);
        assert_eq!(got.len(), 2);
        assert!(!got[0].user && got[1].user);
        assert_eq!(got[1].version, "1.2");
    }

    #[test]
    fn reads_desktop_files() {
        let text = "# comment\n[Desktop Entry]\nType=Application\nName=My App\nName[de]=Meine\n\
                    Exec=env A=b \"/opt/My App/run\" --x %U\nStartupWMClass=my-app\n\
                    X-SnapInstanceName=my\n[Desktop Action new]\nName=New\nExec=/bin/other\n";
        let got = desktop_file(text).unwrap();
        assert_eq!(got.name, "My App");
        assert_eq!(got.program.as_deref(), Some("/opt/My App/run"));
        assert_eq!(got.snap.as_deref(), Some("my"));
        assert!(got.shown);
        assert_eq!(
            data_names(Some("my-pkg"), &got, "org.my.App"),
            ["My App", "my-app", "my-pkg", "run"]
        );
        let hidden = desktop_file("[Desktop Entry]\nName=A\nNoDisplay=true\n").unwrap();
        assert!(!hidden.shown);
        assert_eq!(desktop_file("[Desktop Entry]\nType=Link\nName=A\n"), None);
        assert_eq!(desktop_file("Name=A"), None);
    }

    #[test]
    fn names_an_appimage() {
        for (file, name) in [
            ("Obsidian-1.5.3", "Obsidian"),
            ("LM-Studio-0.3.5-x64", "LM-Studio"),
            ("nvim-linux-x86_64", "nvim"),
            ("My App v2", "My App"),
            ("Foo", "Foo"),
            ("-1", "-1"),
        ] {
            assert_eq!(appimage_name(file), name);
        }
    }

    #[test]
    fn says_why_an_app_was_not_removed() {
        let no_agent = "Error executing command as another user: No authentication agent found.";
        assert!(why_not(Some(127), no_agent).contains("password"));
        assert_eq!(why_not(Some(126), ""), "you did not allow it");
        let dpkg =
            "dpkg: dependency problems prevent removal\n\ndpkg: error processing package x\n";
        assert_eq!(why_not(Some(1), dpkg), "dpkg: error processing package x");
        assert_eq!(why_not(None, ""), "it could not be removed");
    }

    #[test]
    fn app_ids_have_three_parts() {
        for good in ["org.gnome.Calculator", "com.a-b.C_d.E"] {
            assert!(is_app_id(good), "{good}");
        }
        for bad in ["code", "a.b", "org..x", "-o.a.b", "org.a/../b.c", "a.b.c:d"] {
            assert!(!is_app_id(bad), "{bad}");
        }
    }
}
