//! Decides what an entry in the Windows list of installed programs means. Only
//! values in and answers out, so that it can be tested on every system.

/// NKCleaner's own installer. See `packaging/windows`.
const OWN_KEY: &str = "{B531D894-2C47-40F9-A699-5423F1942F37}";

/// What other programs need to run, by how the name starts.
const NEEDED: &[&str] = &[
    "microsoft .net",
    "microsoft asp.net",
    "microsoft edge",
    "microsoft update health",
    "microsoft visual c++",
    "microsoft windows desktop runtime",
    "microsoft gameinput",
    "microsoft xna framework",
    "windows sdk",
    "windows subsystem for linux",
    "vulkan run time",
];

/// Or by a word anywhere in it.
const NEEDED_WORDS: &[&str] = &[
    "chipset",
    "driver",
    "drivers",
    "firmware",
    "redistributable",
    "runtime",
];

/// One key below `Uninstall`.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub key: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub uninstall: String,
    pub location: String,
    pub parent: String,
    pub release_type: String,
    pub kib: u64,
    pub system_component: bool,
    pub no_remove: bool,
    pub windows_installer: bool,
}

/// How to start an uninstaller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uninstaller {
    /// Windows Installer, with the product's ID.
    Msi(String),
    /// A program, and what follows it on the command line.
    Program(String, String),
}

impl Entry {
    /// Is it an app that Windows Settings would list too?
    pub fn is_app(&self) -> bool {
        !self.name.trim().is_empty()
            && !self.system_component
            && self.parent.is_empty()
            && !(self.uninstall.trim().is_empty() && !self.windows_installer)
            && !["update", "hotfix", "service pack"]
                .iter()
                .any(|t| self.release_type.to_lowercase().contains(t))
            && !self.key.to_uppercase().starts_with(OWN_KEY)
    }

    /// Why it can't be removed here, if so. `exists` tells whether there is
    /// such a file.
    pub fn block(&self, exists: &dyn Fn(&str) -> bool) -> Option<String> {
        if self.no_remove {
            return Some("its maker does not allow it".into());
        }
        let name = self.name.to_lowercase();
        let mut words = name.split(|c: char| !c.is_alphanumeric());
        if NEEDED.iter().any(|n| name.starts_with(n)) || words.any(|w| NEEDED_WORDS.contains(&w)) {
            return Some("other programs may need it; remove it in Windows Settings".into());
        }
        self.uninstaller(exists).err()
    }

    pub fn uninstaller(&self, exists: &dyn Fn(&str) -> bool) -> Result<Uninstaller, String> {
        let line = self.uninstall.trim();
        if self.windows_installer && is_product_id(&self.key) {
            return Ok(Uninstaller::Msi(self.key.clone()));
        }
        let (program, args) =
            split_program(line, exists).ok_or("its uninstaller is gone; use Windows Settings")?;
        match file_name(&program).to_lowercase().as_str() {
            // `/I` would repair or change it, so only the ID is used.
            "msiexec" | "msiexec.exe" => product_id_in(&args)
                .map(Uninstaller::Msi)
                .ok_or_else(|| "its uninstaller is unusual; use Windows Settings".into()),
            // These run whatever follows them.
            "cmd.exe" | "cmd" | "powershell.exe" | "powershell" | "pwsh.exe" | "rundll32.exe"
            | "rundll32" | "wscript.exe" | "cscript.exe" | "mshta.exe" | "regsvr32.exe" => {
                Err("its uninstaller is unusual; use Windows Settings".into())
            }
            _ => Ok(Uninstaller::Program(program, args)),
        }
    }

    /// The folder the app is in, if that is one of its own.
    pub fn folder(&self, exists: &dyn Fn(&str) -> bool) -> Option<String> {
        let location = self
            .location
            .trim()
            .trim_matches('"')
            .trim_end_matches('\\');
        if is_own_folder(location) {
            return Some(location.into());
        }
        let Ok(Uninstaller::Program(program, _)) = self.uninstaller(exists) else {
            return None;
        };
        let folder = &program[..program.len() - file_name(&program).len()];
        let folder = folder.trim_end_matches('\\');
        is_own_folder(folder).then(|| folder.to_string())
    }

    /// The names under which it can keep data: its name, without the version
    /// and notes such as `(64-bit)`.
    pub fn data_names(&self) -> Vec<String> {
        let mut out = vec![
            self.name.trim().to_string(),
            short_name(&self.name, &self.version),
        ];
        out.retain(|n| super::can_name_data(n));
        out.dedup();
        out
    }
}

/// `D:\Apps\Foo` or `C:\Program Files\Foo`, but not a folder with other apps or
/// parts of Windows in it.
fn is_own_folder(p: &str) -> bool {
    let parts: Vec<String> = p.split('\\').map(str::to_lowercase).collect();
    let shared = [
        "program files",
        "program files (x86)",
        "programdata",
        "users",
        "common files",
        "programs",
        "local",
        "roaming",
        "package cache",
    ];
    parts.len() >= 3
        && parts[0].len() == 2
        && parts[0].ends_with(':')
        && parts.iter().all(|p| !p.is_empty() && p != "..")
        && parts[1] != "windows"
        && !parts
            .iter()
            .any(|p| p == "package cache" || p == "installshield installation information")
        && !shared.contains(&parts[parts.len() - 1].as_str())
        && !(parts[1] == "users" && parts.len() < 5)
}

fn file_name(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

/// Split a command line into the program and the rest. Many are written
/// without the quotes that a path with spaces needs.
pub fn split_program(line: &str, exists: &dyn Fn(&str) -> bool) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix('"') {
        let (program, args) = rest.split_once('"')?;
        return known(program, exists).then(|| (program.into(), args.trim().into()));
    }
    let ends = line.match_indices(' ').map(|(i, _)| i).chain([line.len()]);
    for end in ends {
        let program = &line[..end];
        if known(program, exists) {
            return Some((program.into(), line[end..].trim().into()));
        }
    }
    None
}

/// A program with its full path that is there, or Windows Installer.
fn known(program: &str, exists: &dyn Fn(&str) -> bool) -> bool {
    let lower = program.to_lowercase();
    if ["msiexec", "msiexec.exe"].contains(&lower.as_str()) {
        return true;
    }
    let drive = program.as_bytes();
    drive.len() > 3
        && drive[0].is_ascii_alphabetic()
        && &drive[1..3] == b":\\"
        && lower.ends_with(".exe")
        && exists(program)
}

/// `{8 digits-4-4-4-12}`
fn is_product_id(id: &str) -> bool {
    let Some(inner) = id.strip_prefix('{').and_then(|i| i.strip_suffix('}')) else {
        return false;
    };
    let lengths: Vec<usize> = inner.split('-').map(str::len).collect();
    lengths == [8, 4, 4, 4, 12] && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn product_id_in(args: &str) -> Option<String> {
    let start = args.find('{')?;
    let id = args.get(start..start + 38)?;
    is_product_id(id).then(|| id.to_string())
}

/// `7-Zip` for `7-Zip 24.08 (x64)`.
fn short_name(name: &str, version: &str) -> String {
    let mut n = name.trim();
    loop {
        let before = n;
        if n.ends_with(')') {
            if let Some((start, _)) = n.rsplit_once('(') {
                n = start.trim_end();
            }
        }
        if let Some((start, last)) = n.rsplit_once(' ') {
            let number = last.trim_start_matches(['v', 'V']);
            let is_version = number.starts_with(|c: char| c.is_ascii_digit())
                && number.contains('.')
                && number
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.');
            if is_version
                || last.eq_ignore_ascii_case("version")
                || !version.is_empty() && last == version
            {
                n = start.trim_end();
            }
        }
        if n == before || n.is_empty() {
            break;
        }
    }
    if n.is_empty() { name.trim() } else { n }.to_string()
}

/// Fill in variables such as `%ProgramFiles%`.
pub fn expand(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after
            .split_once('%')
            .and_then(|(n, r)| Some((value(n)?, r)))
        {
            Some((v, r)) => {
                out.push_str(&v);
                rest = r;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// An app from the Microsoft Store, or installed the same way.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct StoreApp {
    pub name: String,
    /// The package, with its version and architecture.
    pub id: String,
    /// The same without its publisher.
    pub package: String,
    pub version: String,
    /// Who signed it: Store, Developer, Enterprise, System or None.
    pub kind: String,
    /// Windows does not let it be removed.
    pub fixed: bool,
    pub folder: Option<String>,
}

/// Lists them as JSON. Uses no double quotes, which PowerShell and the way
/// Windows passes arguments both treat specially.
pub const STORE_APPS: &str = "$ErrorActionPreference='Stop';\
$ProgressPreference='SilentlyContinue';\
[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
$names=@{};\
Get-StartApps | Where-Object { $_.AppID -like '*!*' } | ForEach-Object {\
 $f=($_.AppID -split '!')[0]; if (-not $names[$f]) { $names[$f]=$_.Name } };\
$apps=@(Get-AppxPackage | Where-Object {\
 -not $_.IsFramework -and -not $_.IsResourcePackage -and $names[$_.PackageFamilyName] } |\
 ForEach-Object { [pscustomobject]@{\
 name=[string]$names[$_.PackageFamilyName]; id=[string]$_.PackageFullName;\
 package=[string]$_.Name; version=[string]$_.Version; kind=[string]$_.SignatureKind;\
 fixed=[bool]$_.NonRemovable; folder=[string]$_.InstallLocation } });\
ConvertTo-Json -Compress -InputObject $apps";

/// Parts of Windows that come from the Store.
const WINDOWS_APPS: &[&str] = &[
    "microsoft.desktopappinstaller",
    "microsoft.microsoftedge",
    "microsoft.sechealthui",
    "microsoft.storepurchaseapp",
    "microsoft.windowsstore",
    "microsoftwindows.",
    "microsoftcorporationii.windowssubsystemforlinux",
    "windows.",
];

pub fn store_apps(json: &str) -> Result<Vec<StoreApp>, String> {
    let all: Vec<StoreApp> = serde_json::from_str(json.trim_start_matches('\u{feff}').trim())
        .map_err(|e| format!("cannot read the list of Store apps: {e}"))?;
    Ok(all
        .into_iter()
        .filter(|a| ["Store", "Developer", "Enterprise"].contains(&a.kind.as_str()))
        .filter(|a| is_package_id(&a.id) && !a.name.is_empty())
        .collect())
}

impl StoreApp {
    pub fn block(&self) -> Option<String> {
        let package = self.package.to_lowercase();
        (self.fixed || WINDOWS_APPS.iter().any(|w| package.starts_with(w)))
            .then(|| "it is part of Windows".into())
    }
}

/// Such as `Contoso.App_1.2.0.0_x64__8wekyb3d8bbwe`. A command is made with it.
fn is_package_id(id: &str) -> bool {
    id.contains('_')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-~".contains(c))
}

/// Removes the app with this package ID, for this user.
pub fn remove_store_app(id: &str) -> Result<String, String> {
    if !is_package_id(id) {
        return Err("this is not a Store app".into());
    }
    Ok(format!(
        "$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue';\
         [Console]::OutputEncoding=[Text.Encoding]::UTF8;\
         try {{ Remove-AppxPackage -Package '{id}' }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "{23170F69-40C1-2702-2408-000001000000}";

    fn entry(name: &str, uninstall: &str) -> Entry {
        Entry {
            key: "Foo".into(),
            name: name.into(),
            uninstall: uninstall.into(),
            ..Entry::default()
        }
    }

    fn there(p: &str) -> bool {
        [
            r"C:\Program Files\Foo Bar\unins000.exe",
            r"C:\Users\me\AppData\Local\Discord\Update.exe",
            r"C:\Windows\System32\rundll32.exe",
        ]
        .contains(&p)
    }

    #[test]
    fn finds_the_uninstaller() {
        let of = |line: &str| entry("Foo", line).uninstaller(&there);
        let exe = r"C:\Program Files\Foo Bar\unins000.exe".to_string();
        let program = |args: &str| Ok(Uninstaller::Program(exe.clone(), args.into()));
        assert_eq!(of(&format!("\"{exe}\"")), program(""));
        assert_eq!(
            of(&format!("\"{exe}\" /S  /x=\"a b\"")),
            program("/S  /x=\"a b\"")
        );
        // Without quotes.
        assert_eq!(of(&exe), program(""));
        assert_eq!(of(&format!("{exe} /S")), program("/S"));
        assert_eq!(
            of(r"C:\Users\me\AppData\Local\Discord\Update.exe --uninstall"),
            Ok(Uninstaller::Program(
                r"C:\Users\me\AppData\Local\Discord\Update.exe".into(),
                "--uninstall".into()
            ))
        );
        // Never `/I`, which would repair it.
        let msi = Ok(Uninstaller::Msi(ID.into()));
        assert_eq!(of(&format!("MsiExec.exe /I{ID}")), msi);
        assert_eq!(of(&format!("MsiExec.exe /X{ID}")), msi);
        let by_key = Entry {
            key: ID.into(),
            windows_installer: true,
            ..entry("Foo", "")
        };
        assert_eq!(by_key.uninstaller(&there), msi);

        for bad in [
            "",
            r"C:\Program Files\Gone\uninstall.exe",
            "\"C:\\Program Files\\Foo Bar\\unins000.exe",
            "unins000.exe",
            r"..\unins000.exe",
            "MsiExec.exe /X{not-an-id}",
            r"C:\Windows\System32\rundll32.exe foo.dll,Uninstall",
        ] {
            assert!(of(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn lists_what_windows_settings_lists() {
        let ok = entry("Foo", "x");
        assert!(ok.is_app());
        assert!(!entry(" ", "x").is_app());
        assert!(!entry("Foo", "").is_app());
        for hidden in [
            Entry {
                system_component: true,
                ..ok.clone()
            },
            Entry {
                parent: "Office".into(),
                ..ok.clone()
            },
            Entry {
                release_type: "Security Update".into(),
                ..ok.clone()
            },
            Entry {
                key: format!("{OWN_KEY}_is1"),
                ..ok
            },
        ] {
            assert!(!hidden.is_app(), "{hidden:?}");
        }
    }

    #[test]
    fn keeps_what_other_programs_need() {
        let exe = r"C:\Program Files\Foo Bar\unins000.exe";
        for name in [
            "Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.40.33810",
            "Microsoft Edge WebView2 Runtime",
            "Microsoft .NET Runtime - 8.0.6 (x64)",
            "NVIDIA Graphics Driver 555.85",
            "Realtek Audio Driver",
        ] {
            assert!(entry(name, exe).block(&there).is_some(), "{name}");
        }
        for name in ["Foo", "Driver4VR", "Microsoft Visual Studio Code (User)"] {
            assert_eq!(entry(name, exe).block(&there), None, "{name}");
        }
        let fixed = Entry {
            no_remove: true,
            ..entry("Foo", exe)
        };
        assert!(fixed.block(&there).is_some());
    }

    #[test]
    fn a_folder_counts_only_if_it_is_the_apps_own() {
        for good in [
            r"C:\Program Files\Foo",
            r"D:\Games\Foo",
            r"C:\Users\me\AppData\Local\Discord",
            r"C:\Users\me\AppData\Local\Programs\Foo",
        ] {
            assert!(is_own_folder(good), "{good}");
        }
        for bad in [
            "",
            "C:",
            r"C:\Program Files",
            r"C:\Windows\System32",
            r"C:\Users\me",
            r"C:\Users\me\Documents",
            r"C:\Users\me\AppData\Local",
            r"C:\Users\me\AppData\Local\Programs",
            r"C:\Program Files\Common Files",
            r"C:\ProgramData\Package Cache\{1}",
            r"C:\a\..\b",
            r"\\server\share\Foo",
        ] {
            assert!(!is_own_folder(bad), "{bad}");
        }
        let e = entry("Foo", "\"C:\\Program Files\\Foo Bar\\unins000.exe\"");
        assert_eq!(
            e.folder(&there).as_deref(),
            Some(r"C:\Program Files\Foo Bar")
        );
    }

    #[test]
    fn leaves_the_version_out_of_a_name() {
        for (name, version, short) in [
            ("7-Zip 24.08 (x64)", "24.08", "7-Zip"),
            (
                "Microsoft Visual Studio Code (User)",
                "1.99",
                "Microsoft Visual Studio Code",
            ),
            ("Foo version 1.2.3", "1.2.3", "Foo"),
            ("Foo v2.0", "", "Foo"),
            ("Studio 3T", "", "Studio 3T"),
            ("Office 2021", "16.0", "Office 2021"),
            ("1.2.3", "1.2.3", "1.2.3"),
        ] {
            assert_eq!(short_name(name, version), short);
        }
    }

    #[test]
    fn fills_in_variables() {
        let value = |n: &str| (n == "A").then(|| "x".to_string());
        assert_eq!(expand(r"%A%\b", &value), r"x\b");
        assert_eq!(expand("100% %B% %A%", &value), "100% %B% x");
    }

    #[test]
    fn reads_store_apps() {
        let json =
            "\u{feff}[{\"name\":\"Foo\",\"id\":\"A.Foo_1.0.0.0_x64__abc\",\"package\":\"A.Foo\",\
            \"version\":\"1.0.0.0\",\"kind\":\"Store\",\"fixed\":false,\"folder\":\"C:\\\\x\"},\
            {\"name\":\"Store\",\"id\":\"Microsoft.WindowsStore_1_x64__abc\",\
            \"package\":\"Microsoft.WindowsStore\",\"version\":\"1\",\"kind\":\"Store\",\
            \"fixed\":false,\"folder\":null},\
            {\"name\":\"Settings\",\"id\":\"b_1\",\"package\":\"b\",\"version\":\"1\",\
            \"kind\":\"System\",\"fixed\":true,\"folder\":\"\"}]\r\n";
        let got = store_apps(json).unwrap();
        assert_eq!(got.len(), 2);
        assert!(got[0].block().is_none() && got[1].block().is_some());
        assert!(store_apps("[]").unwrap().is_empty());
        assert!(store_apps("oops").is_err());
        assert!(!STORE_APPS.contains('"'));

        assert!(remove_store_app(&got[0].id)
            .unwrap()
            .contains("'A.Foo_1.0.0.0_x64__abc'"));
        assert!(remove_store_app("a_b'; Remove-Item C:\\ '").is_err());
    }
}
