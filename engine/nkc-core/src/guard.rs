//! The last line of defence before anything is removed.
//!
//! The guard is independent of the rules: even if a rule (built-in or user
//! supplied) matched something it should not have, a path is only ever
//! removed if it passes every check here. The UI cannot override it.

use crate::paths::{canonical, canonical_or_same, is_within, name_matches, same_path};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GuardError {
    #[error("path is not absolute")]
    NotAbsolute,
    #[error("path does not exist")]
    NotFound,
    #[error("path is a symbolic link")]
    Symlink,
    #[error("path is not a directory")]
    NotDirectory,
    #[error("path is not a file")]
    NotFile,
    #[error("path is a mount point or volume root")]
    MountPoint,
    #[error("another file system is mounted inside it, at {0}")]
    ContainsMount(String),
    #[error("cannot tell if another file system is mounted inside it")]
    MountsUnknown,
    #[error("path is too close to the file-system root")]
    TooShallow,
    #[error("path is a protected folder: {0}")]
    Protected(String),
    #[error("path is inside a protected location: {0}")]
    ProtectedArea(String),
    #[error("path is not on a local drive")]
    NotLocal,
    #[error("you protected {0} in Settings")]
    ProtectedByUser(String),
    #[error("this is not an app that can be removed")]
    NotRemovableApp,
    #[error("path is outside the allowed location {0}")]
    OutsideRoot(String),
}

/// Folders the user never wants cleaned.
#[derive(Debug, Clone, Default)]
pub struct ProtectedFolders(Vec<PathBuf>);

impl ProtectedFolders {
    pub fn new(folders: &[PathBuf]) -> Self {
        Self(folders.iter().map(|p| canonical_or_same(p)).collect())
    }

    /// The protected folder that `path` is, is inside of, or contains.
    /// Removing a folder that contains one would remove it too.
    pub fn conflict(&self, path: &Path) -> Option<&Path> {
        let p = canonical_or_same(path);
        self.0
            .iter()
            .find(|x| is_within(&p, x) || is_within(x, &p))
            .map(PathBuf::as_path)
    }
}

/// Protected locations, resolved against a home directory.
#[derive(Debug, Clone)]
pub struct Guard {
    home: PathBuf,
    /// Never removable themselves (their contents may be).
    exact: Vec<PathBuf>,
    /// Neither they nor anything below them is removable.
    areas: Vec<PathBuf>,
    /// The same for browser and mail profiles: passwords, history, open tabs.
    /// Only removing the browser itself may take its profile along.
    profiles: Vec<PathBuf>,
    /// Chosen by the user.
    protected: ProtectedFolders,
}

/// Folder names that are never removable wherever they appear in a path.
const PROTECTED_COMPONENTS: &[&str] = &[
    ".git",
    ".ssh",
    ".gnupg",
    "$RECYCLE.BIN",
    "System Volume Information",
];
const PROTECTED_SUFFIXES: &[&str] = &[".photoslibrary", ".musiclibrary", ".tvlibrary"];

/// Where browsers and Thunderbird keep profiles, in the folder for app data of
/// each OS. All are used on every OS: one that does not exist does no harm.
const PROFILES: &[&str] = &[
    // In `~/Library/Application Support`
    "Google/Chrome",
    "Google/Chrome Beta",
    "Google/Chrome Dev",
    "Google/Chrome Canary",
    "Google/Chrome SxS",
    "Chromium",
    "BraveSoftware",
    "Microsoft Edge",
    "Microsoft Edge Beta",
    "Microsoft Edge Dev",
    "Microsoft Edge Canary",
    "Vivaldi",
    "Arc",
    "Dia",
    "Firefox",
    "zen",
    "com.operasoftware.Opera",
    "com.operasoftware.OperaGX",
    "Thunderbird",
    // In `AppData`
    "Mozilla",
    "Opera Software",
    // In `~/.config`
    "google-chrome",
    "google-chrome-beta",
    "google-chrome-unstable",
    "chromium",
    "microsoft-edge",
    "microsoft-edge-beta",
    "microsoft-edge-dev",
    "vivaldi",
    "opera",
    "mozilla",
];

/// What a browser made from Chromium caches in a profile.
const CHROMIUM_CACHES: &[&str] = &["Cache", "Code Cache", "GPUCache"];

/// Folders below the home folder, and which folders in them are caches. No
/// names means all of the folder. A `*` stands for any part of one name.
const CACHES_IN_AREAS: &[(&str, &[&str])] = &[
    ("AppData/Local/Microsoft/TypeScript", &[]),
    ("AppData/Local/Microsoft/vscode-cpptools", &[]),
    ("AppData/Local/Mozilla/sccache", &[]),
    // Windows browsers keep the cache in the profile.
    ("AppData/Local/Google/Chrome*/User Data/*", CHROMIUM_CACHES),
    ("AppData/Local/Chromium/User Data/*", CHROMIUM_CACHES),
    (
        "AppData/Local/BraveSoftware/Brave-Browser*/User Data/*",
        CHROMIUM_CACHES,
    ),
    ("AppData/Local/Microsoft/Edge*/User Data/*", CHROMIUM_CACHES),
    ("AppData/Local/Vivaldi/User Data/*", CHROMIUM_CACHES),
    ("AppData/Local/Mozilla/Firefox/Profiles/*", &["cache2"]),
    ("AppData/Local/Thunderbird/Profiles/*", &["cache2"]),
    // Error reports.
    (
        "AppData/Local/Microsoft/Windows/WER",
        &["ReportArchive", "ReportQueue"],
    ),
    // The cache folders that Snap and Flatpak give an app.
    ("snap/*/common/.cache", &["*"]),
    (".var/app/*/cache", &["*"]),
];

/// Does the name in a path match `pattern`, which can have one `*`?
fn same_name(pattern: &str, name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    match cfg!(windows) {
        true => name_matches(&pattern.to_lowercase(), &name.to_lowercase()),
        false => name_matches(pattern, &name),
    }
}

impl Guard {
    pub fn for_system() -> Option<Self> {
        Some(Self::new(&dirs::home_dir()?))
    }

    pub fn new(home: &Path) -> Self {
        let home = canonical_or_same(home);
        let h = |p: &str| home.join(p);

        let mut exact = vec![home.clone()];
        for p in [
            "Desktop",
            "Documents",
            "Downloads",
            "Pictures",
            "Movies",
            "Music",
            "Public",
            "Applications",
            "Developer",
            "Library",
            "Library/Developer",
            "Library/Developer/Xcode",
            "Library/Caches",
            "Library/Logs",
            "Library/Application Support",
            "Library/Preferences",
            ".config",
            ".local",
            ".local/share",
            ".cache",
            ".cargo",
            ".gradle",
            ".npm",
            ".pub-cache",
            ".rustup",
            "AppData",
            "AppData/Local",
            "AppData/LocalLow",
            "AppData/Roaming",
            // Windows tool folders that also hold installed programs or
            // settings: only folders inside them may be cleaned.
            "AppData/Local/Composer",
            "AppData/Local/Google",
            "AppData/Local/JetBrains",
            "AppData/Local/NuGet",
            "AppData/Local/Pub",
            "AppData/Local/Pub/Cache",
            "AppData/Local/Temp",
            "AppData/Local/Yarn",
            "AppData/Local/npm-cache",
            "AppData/Local/copilot",
            "AppData/Local/deno",
            "AppData/Local/electron",
            "AppData/Local/electron-builder",
            "AppData/Local/node",
            "AppData/Local/node-gyp",
            "AppData/Local/pypoetry",
            "AppData/Local/uv",
            "AppData/Roaming/Code - Insiders",
            "AppData/Roaming/VSCodium",
            "AppData/Local/pip",
            "AppData/Local/pnpm",
            "AppData/Local/vcpkg",
            "AppData/Roaming/Code",
            ".nuget",
            "scoop",
            // The same on Linux.
            ".config/Code",
            ".local/share/NuGet",
            ".local/share/pnpm",
            ".cache/Google",
            ".cache/composer",
            ".cache/vcpkg",
            ".cache/bazel",
            ".cache/copilot",
            ".cache/deno",
            ".cache/node",
            ".cache/pypoetry",
            ".config/Code - Insiders",
            ".config/VSCodium",
            ".bun",
            "go",
            "go/pkg",
            ".local/share/claude",
            ".local/share/claude/versions",
            ".local/share/cursor-agent",
            ".local/share/cursor-agent/versions",
            "Library/Application Support/Code",
            "Library/Application Support/Code - Insiders",
            "Library/Application Support/VSCodium",
            "Library/Caches/copilot",
            // AI tool folders: their contents may be cleaned, never the folder.
            ".claude",
            ".codex",
            ".gemini",
            ".antigravity",
            ".cursor",
            ".codeium",
            ".windsurf",
            ".copilot",
            ".ollama",
            ".lmstudio",
            ".cache/huggingface",
            "Library/Application Support/Claude",
            "Library/Application Support/Antigravity",
            "Library/Application Support/Antigravity IDE",
            "Library/Application Support/Cursor",
            "Library/Application Support/Windsurf",
            "AppData/Roaming/Claude",
            "AppData/Roaming/Antigravity",
            "AppData/Roaming/Antigravity IDE",
            "AppData/Roaming/Cursor",
            "AppData/Roaming/Windsurf",
            ".config/Claude",
            ".config/Antigravity",
            ".config/Antigravity IDE",
            ".config/Cursor",
            ".config/Windsurf",
        ] {
            exact.push(h(p));
        }
        // The user's folders as the OS reports them: on Windows they are often
        // moved to another drive or into OneDrive.
        exact.extend(
            [
                dirs::desktop_dir(),
                dirs::document_dir(),
                dirs::download_dir(),
                dirs::picture_dir(),
                dirs::video_dir(),
                dirs::audio_dir(),
                dirs::public_dir(),
                dirs::data_dir(),
                dirs::data_local_dir(),
                dirs::config_dir(),
                dirs::cache_dir(),
            ]
            .into_iter()
            .flatten(),
        );

        let mut areas: Vec<PathBuf> = vec![
            h(".ssh"),
            h(".gnupg"),
            h(".aws"),
            h(".kube"),
            h(".docker"),
            h("Library/Mobile Documents"),
            h("Library/CloudStorage"),
            h("Library/Mail"),
            h("Library/Messages"),
            h("Library/Keychains"),
            h("Library/Containers"),
            h("Library/Group Containers"),
            h("Library/Photos"),
            h("Library/Safari"),
            // Windows: Store app data, per-user installed programs, and
            // Windows' own per-user data (credentials, Start menu and so on).
            h("AppData/Local/Packages"),
            h("AppData/Local/Programs"),
            h("AppData/Local/Microsoft"),
            h("AppData/Roaming/Microsoft"),
            h("AppData/Local/JetBrains/Toolbox"),
            h("AppData/Local/Yarn/Data"),
            // The disks of Docker and of Linux on Windows.
            h("AppData/Local/Docker"),
            h("AppData/Local/wsl"),
            // Linux: Snap and Flatpak app data, installed programs, passwords
            // and the Trash.
            h("snap"),
            h(".var/app"),
            h(".local/bin"),
            h(".local/share/Trash"),
            h(".local/share/applications"),
            h(".local/share/flatpak"),
            h(".local/share/keyrings"),
            h(".local/share/JetBrains/Toolbox"),
        ];
        let mut profiles: Vec<PathBuf> = [".mozilla", ".thunderbird", ".zen"].map(h).to_vec();
        for data in [
            "Library/Application Support",
            "AppData/Local",
            "AppData/Roaming",
            ".config",
        ] {
            profiles.extend(PROFILES.iter().map(|p| h(data).join(p)));
        }
        // On Linux variables such as XDG_DATA_HOME can move these.
        if cfg!(target_os = "linux") {
            for data in [dirs::data_dir(), dirs::data_local_dir()]
                .into_iter()
                .flatten()
            {
                areas.extend(
                    [
                        "Trash",
                        "applications",
                        "flatpak",
                        "keyrings",
                        "JetBrains/Toolbox",
                    ]
                    .map(|p| data.join(p)),
                );
            }
            if let Some(config) = dirs::config_dir() {
                exact.push(config.join("Code"));
                profiles.extend(PROFILES.iter().map(|p| config.join(p)));
            }
        }
        areas.extend(system_locations(&home));
        areas.extend(cloud_folders(&home));
        // The real folders behind any of these that are symlinks or junctions.
        for list in [&mut exact, &mut areas, &mut profiles] {
            let real: Vec<PathBuf> = list.iter().filter_map(|p| canonical(p).ok()).collect();
            list.extend(real);
        }
        Self {
            home,
            exact,
            areas,
            profiles,
            protected: ProtectedFolders::default(),
        }
    }

    /// Also refuse everything in, and every folder around, the user's own
    /// protected folders.
    pub fn with_protected(mut self, folders: &[PathBuf]) -> Self {
        self.protected = ProtectedFolders::new(folders);
        self
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    /// One of the standard folders, such as Documents, that is never removable
    /// itself.
    pub(crate) fn is_standard_folder(&self, dir: &Path) -> bool {
        self.exact.iter().any(|e| same_path(e, dir))
    }

    /// Check that `path` may be removed. `root`, if given, is the folder the
    /// path must stay inside (the project root or the cache rule's folder).
    /// Returns the canonical path on success.
    pub fn check(&self, path: &Path, root: Option<&Path>) -> Result<PathBuf, GuardError> {
        if !path.is_absolute() {
            return Err(GuardError::NotAbsolute);
        }
        if !real_metadata(path)?.is_dir() {
            return Err(GuardError::NotDirectory);
        }
        self.check_location(path, root)
    }

    /// Like [`Guard::check`], for a single file.
    pub fn check_file(&self, path: &Path) -> Result<PathBuf, GuardError> {
        if !path.is_absolute() {
            return Err(GuardError::NotAbsolute);
        }
        if !real_metadata(path)?.is_file() {
            return Err(GuardError::NotFile);
        }
        self.check_location(path, None)
    }

    /// For a file or folder the user picked, which no rule vouches for. Also
    /// refuses a folder that holds a protected one.
    pub fn check_any(&self, path: &Path) -> Result<PathBuf, GuardError> {
        let canon = match real_metadata(path)?.is_dir() {
            true => self.check(path, None)?,
            false => self.check_file(path)?,
        };
        match self
            .exact
            .iter()
            .chain(&self.areas)
            .chain(&self.profiles)
            .find(|p| is_within(p, &canon) && p.exists())
        {
            Some(p) => Err(GuardError::Protected(p.display().to_string())),
            None => Ok(canon),
        }
    }

    /// For removing one installed app: exactly the app with this bundle ID, in
    /// an app folder or directly in a folder inside one. The other checks refuse
    /// everything in `/Applications`.
    #[cfg(target_os = "macos")]
    pub fn check_app(&self, path: &Path, bundle_id: &str) -> Result<PathBuf, GuardError> {
        use crate::apps;
        if !path.is_absolute() {
            return Err(GuardError::NotAbsolute);
        }
        if !real_metadata(path)?.is_dir() {
            return Err(GuardError::NotDirectory);
        }
        let canon = canonical(path).map_err(|_| GuardError::NotFound)?;
        if is_mount_point(&canon) {
            return Err(GuardError::MountPoint);
        }
        let is_app = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app"));
        let folders = apps::app_folders(&self.home);
        let in_place = canon.parent().is_some_and(|p| {
            folders.iter().any(|f| f == p)
                || (!is_app(p) && p.parent().is_some_and(|g| folders.iter().any(|f| f == g)))
        });
        if !in_place
            || !is_app(&canon)
            || apps::is_apple(bundle_id)
            || apps::bundle_id(&canon).as_deref() != Some(bundle_id)
        {
            return Err(GuardError::NotRemovableApp);
        }
        match self.protected.conflict(&canon) {
            Some(p) => Err(GuardError::ProtectedByUser(p.display().to_string())),
            None => Ok(canon),
        }
    }

    /// For the data of that app, in the user's Library. Also allows the app's
    /// own container, which the other checks refuse.
    #[cfg(target_os = "macos")]
    pub fn check_app_data(&self, path: &Path, bundle_id: &str) -> Result<PathBuf, GuardError> {
        let library = self.home.join("Library");
        let is_dir = real_metadata(path)?.is_dir();
        let canon = canonical(path).map_err(|_| GuardError::NotFound)?;
        if is_dir
            && crate::apps::is_valid_id(bundle_id)
            && !crate::apps::is_apple(bundle_id)
            && canon == library.join("Containers").join(bundle_id)
        {
            return self.check_exception(canon);
        }
        if !is_within(&canon, &library) {
            return Err(GuardError::OutsideRoot(library.display().to_string()));
        }
        // If the app is a browser, its profile is the data to remove.
        let with_profiles = Self {
            profiles: Vec::new(),
            ..self.clone()
        };
        with_profiles.check_any(path)
    }

    /// For the data of an app that was removed: a folder directly in one of the
    /// folders for app data, or in its maker's folder there on Windows. With
    /// the app's ID it also allows the data of exactly that Flatpak, which the
    /// other checks refuse, and always its entry in the menu.
    #[cfg(not(target_os = "macos"))]
    pub fn check_app_data(&self, path: &Path, id: Option<&str>) -> Result<PathBuf, GuardError> {
        if !path.is_absolute() {
            return Err(GuardError::NotAbsolute);
        }
        let is_dir = real_metadata(path)?.is_dir();
        let canon = canonical(path).map_err(|_| GuardError::NotFound)?;
        let parent = canon.parent().unwrap_or(&canon);
        #[cfg(target_os = "linux")]
        {
            let flatpaks = canonical_or_same(&self.home.join(".var/app"));
            if is_dir
                && id.is_some_and(crate::apps::is_app_id)
                && id.is_some_and(|i| canon == flatpaks.join(i))
            {
                return self.check_exception(canon);
            }
            let menus = [Some(self.home.join(".local/share")), dirs::data_dir()];
            let is_menu = |d: &PathBuf| canonical_or_same(&d.join("applications")) == parent;
            if !is_dir
                && canon.extension().is_some_and(|e| e == "desktop")
                && menus.iter().flatten().any(is_menu)
            {
                return self.check_exception(canon);
            }
        }
        let _ = (id, is_dir);
        let in_home = [
            ".config",
            ".config/autostart",
            ".local/share",
            ".cache",
            "AppData/Local",
            "AppData/LocalLow",
            "AppData/Roaming",
        ]
        .map(|d| Some(self.home.join(d)));
        let moved = [
            dirs::config_dir(),
            dirs::config_dir().map(|c| c.join("autostart")),
            dirs::data_dir(),
            dirs::data_local_dir(),
            dirs::cache_dir(),
        ];
        let is_place = |p: &Path| {
            in_home
                .iter()
                .chain(&moved)
                .flatten()
                .any(|d| same_path(&canonical_or_same(d), p))
        };
        let in_place = is_place(parent) || cfg!(windows) && parent.parent().is_some_and(is_place);
        if !in_place {
            return Err(GuardError::OutsideRoot("the folders for app data".into()));
        }
        self.check_any(path)
    }

    /// The checks that hold even for what the others are told to allow.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn check_exception(&self, canon: PathBuf) -> Result<PathBuf, GuardError> {
        if is_mount_point(&canon) {
            return Err(GuardError::MountPoint);
        }
        match self.protected.conflict(&canon) {
            Some(p) => Err(GuardError::ProtectedByUser(p.display().to_string())),
            None => Ok(canon),
        }
    }

    /// Caches inside an area or a profile. Fixed here, so that no rule can add
    /// to them.
    fn is_cache_in_area(&self, canon: &Path) -> bool {
        let Ok(below_home) = canon.strip_prefix(&self.home) else {
            return false;
        };
        CACHES_IN_AREAS.iter().any(|(folder, names)| {
            let mut path = below_home.iter();
            folder
                .split('/')
                .all(|f| path.next().is_some_and(|p| same_name(f, p)))
                && (names.is_empty()
                    || path
                        .next()
                        .is_some_and(|p| names.iter().any(|n| same_name(n, p))))
        })
    }

    fn check_location(&self, path: &Path, root: Option<&Path>) -> Result<PathBuf, GuardError> {
        // Resolve symlinked parents so every comparison below is against the
        // real location.
        let canon = canonical(path).map_err(|_| GuardError::NotFound)?;

        if !is_on_local_drive(&canon) {
            return Err(GuardError::NotLocal);
        }
        if is_mount_point(&canon) {
            return Err(GuardError::MountPoint);
        }
        if let Some(m) = mount_inside(&canon)? {
            return Err(GuardError::ContainsMount(m.display().to_string()));
        }
        let depth = canon
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        // `C:\Users\me\x` is as deep as `/Users/me/x`, but `D:\app\build` is an
        // ordinary place for a project on Windows. Allow that only for project
        // artifacts, whose project folder the cleaner has already verified.
        let min_depth = if cfg!(windows) && root.is_some() {
            2
        } else {
            3
        };
        if depth < min_depth {
            return Err(GuardError::TooShallow);
        }
        if let Some(e) = self.exact.iter().find(|e| same_path(e, &canon)) {
            return Err(GuardError::Protected(e.display().to_string()));
        }
        if let Some(a) = self
            .areas
            .iter()
            .chain(&self.profiles)
            .find(|a| is_within(&canon, a))
            .filter(|_| !self.is_cache_in_area(&canon))
        {
            return Err(GuardError::ProtectedArea(a.display().to_string()));
        }
        if let Some(p) = self.protected.conflict(&canon) {
            return Err(GuardError::ProtectedByUser(p.display().to_string()));
        }
        for c in canon.components() {
            if let Component::Normal(n) = c {
                let n = n.to_string_lossy();
                let lower = n.to_ascii_lowercase();
                if PROTECTED_COMPONENTS
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(&n))
                    || PROTECTED_SUFFIXES.iter().any(|s| lower.ends_with(s))
                {
                    return Err(GuardError::ProtectedArea(n.into_owned()));
                }
            }
        }
        if let Some(root) = root {
            let root_c = canonical_or_same(root);
            if same_path(&canon, &root_c) || !is_within(&canon, &root_c) {
                return Err(GuardError::OutsideRoot(root_c.display().to_string()));
            }
        }
        Ok(canon)
    }
}

fn real_metadata(path: &Path) -> Result<std::fs::Metadata, GuardError> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| GuardError::NotFound)?;
    if meta.file_type().is_symlink() {
        return Err(GuardError::Symlink);
    }
    Ok(meta)
}

/// Folders that belong to the operating system or to installed programs.
#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
pub fn system_locations(home: &Path) -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        // Windows may be installed on a drive other than C:. The usual paths
        // stay in the list in case a variable is missing.
        let mut out: Vec<PathBuf> = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .into_iter()
        .filter_map(env_folder)
        .collect();
        out.extend(
            [
                "C:\\Windows",
                "C:\\Program Files",
                "C:\\Program Files (x86)",
                "C:\\ProgramData",
            ]
            .map(PathBuf::from),
        );
        out
    }
    #[cfg(target_os = "linux")]
    {
        let mut out: Vec<PathBuf> = [
            "/usr",
            "/bin",
            "/sbin",
            "/etc",
            "/opt",
            "/boot",
            "/lib",
            "/lib32",
            "/lib64",
            "/libx32",
            "/proc",
            "/sys",
            "/dev",
            "/run",
            "/srv",
            "/snap",
            "/nix",
            "/var/cache",
            "/var/lib",
            "/var/log",
            "/var/snap",
            "/var/spool",
        ]
        .map(PathBuf::from)
        .to_vec();
        // The home folder of an administrator, unless that is who is running.
        if home != Path::new("/root") {
            out.push(PathBuf::from("/root"));
        }
        out
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    [
        "/System",
        "/Library",
        "/Applications",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/opt",
        "/private/etc",
        "/private/var/db",
        "/dev",
        "/var/lib",
        "/var/log",
    ]
    .map(PathBuf::from)
    .to_vec()
}

/// Folders in the home folder that OneDrive, Dropbox and similar keep in the
/// cloud. Deleting a file there also deletes it from the cloud. (Newer versions
/// on macOS use `~/Library/CloudStorage`, which is protected anyway.)
pub fn cloud_folders(home: &Path) -> Vec<PathBuf> {
    #[cfg(windows)]
    let mut out: Vec<PathBuf> = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(env_folder)
        .collect();
    #[cfg(not(windows))]
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(home) {
        out.extend(
            rd.flatten()
                .filter(|e| is_cloud_name(&e.file_name().to_string_lossy()))
                .map(|e| e.path()),
        );
    }
    out.sort();
    out.dedup();
    out
}

fn is_cloud_name(name: &str) -> bool {
    let name = name.to_lowercase();
    [
        "onedrive",
        "dropbox",
        "google drive",
        "googledrive",
        "nextcloud",
        "owncloud",
        "pclouddrive",
        "box sync",
    ]
    .iter()
    .any(|cloud| {
        // Also "OneDrive - Company" and "Dropbox (Personal)", but not a
        // project called `dropbox-client`.
        name.strip_prefix(cloud).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(" - ") || rest.starts_with(" (")
        })
    })
}

/// The folder an environment variable names. Ignores empty and relative values
/// and bare drive roots, which would match far too much.
#[cfg(windows)]
fn env_folder(var: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(var)?);
    (p.is_absolute() && p.parent().is_some()).then_some(p)
}

/// Network shares and mapped network drives have no Recycle Bin.
#[cfg(windows)]
fn is_on_local_drive(canon: &Path) -> bool {
    use std::path::Prefix;
    matches!(
        canon.components().next(),
        Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    )
}

#[cfg(not(windows))]
fn is_on_local_drive(_canon: &Path) -> bool {
    true
}

/// A directory on a different device than its parent is a mount point.
#[cfg(unix)]
pub fn is_mount_point(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = p.parent() else {
        return true;
    };
    match (
        std::fs::symlink_metadata(p),
        std::fs::symlink_metadata(parent),
    ) {
        (Ok(a), Ok(b)) => a.dev() != b.dev(),
        _ => true,
    }
}

/// The first mount point at or below `canon`, if any. Comparing device numbers
/// does not find bind mounts, which can show a folder of the same disk; what is
/// behind one must never be deleted along with the folder it is mounted in.
#[cfg(target_os = "linux")]
fn mount_inside(canon: &Path) -> Result<Option<PathBuf>, GuardError> {
    let mounts = mount_points().map_err(|_| GuardError::MountsUnknown)?;
    Ok(first_within(mounts, canon))
}

#[cfg(not(target_os = "linux"))]
fn mount_inside(_canon: &Path) -> Result<Option<PathBuf>, GuardError> {
    Ok(None)
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn first_within(mounts: Vec<PathBuf>, dir: &Path) -> Option<PathBuf> {
    mounts.into_iter().find(|m| m.starts_with(dir))
}

/// Every mount point, also those that show a folder of the same disk.
#[cfg(target_os = "linux")]
pub(crate) fn mount_points() -> std::io::Result<Vec<PathBuf>> {
    let mounts = parse_mounts(&std::fs::read("/proc/self/mountinfo")?);
    // There is always one, at least for `/`.
    match mounts.is_empty() {
        true => Err(std::io::ErrorKind::InvalidData.into()),
        false => Ok(mounts),
    }
}

/// Read the text of `/proc/self/mountinfo`, whose fifth field is the mount
/// point, with spaces and other special characters written as `\040`.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn parse_mounts(mountinfo: &[u8]) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    mountinfo
        .split(|b| *b == b'\n')
        .filter_map(|line| line.split(|b| *b == b' ').nth(4))
        .map(|field| PathBuf::from(std::ffi::OsString::from_vec(unescape_octal(field))))
        .collect()
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn unescape_octal(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut i = 0;
    while i < field.len() {
        let code = field.get(i + 1..i + 4).filter(|_| field[i] == b'\\');
        match code.and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 8).ok()) {
            Some(byte) => {
                out.push(byte);
                i += 4;
            }
            None => {
                out.push(field[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(not(unix))]
pub fn is_mount_point(p: &Path) -> bool {
    // A drive root has no parent. Volumes mounted in a folder are reparse
    // points, which std reports as symlinks, so they never get this far.
    p.parent().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, Guard, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let g = Guard::new(&home);
        let home = canonical(&home).unwrap();
        (t, g, home)
    }

    #[test]
    fn allows_build_dir_inside_project() {
        let (_t, g, home) = setup();
        let b = home.join("code/app/build");
        fs::create_dir_all(&b).unwrap();
        assert!(g.check(&b, Some(&home.join("code/app"))).is_ok());
    }

    #[test]
    fn rejects_home_and_protected_folders() {
        let (_t, g, home) = setup();
        for p in ["", "Documents", "Library", "Library/Caches", ".gradle"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
    }

    #[test]
    fn protects_ai_tool_folders_but_not_their_caches() {
        let (_t, g, home) = setup();
        for p in [".claude", ".gemini", "Library/Application Support/Claude"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
        for p in [".claude/debug", "Library/Application Support/Claude/Cache"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(g.check(&d, None).is_ok(), "{p:?} must be allowed");
        }
    }

    #[test]
    fn refuses_anything_in_or_around_a_folder_the_user_protected() {
        let (_t, g, home) = setup();
        for p in ["code/app/build/keep", "code/app/dist", "code/other/build"] {
            fs::create_dir_all(home.join(p)).unwrap();
        }
        let g = g.with_protected(&[home.join("code/app/build/keep"), home.join("code/gone")]);
        for p in ["code/app/build", "code/app/build/keep"] {
            let e = g.check(&home.join(p), None);
            assert!(
                matches!(e, Err(GuardError::ProtectedByUser(_))),
                "{p}: {e:?}"
            );
        }
        for p in ["code/app/dist", "code/other/build"] {
            assert!(g.check(&home.join(p), None).is_ok(), "{p}");
        }
    }

    #[test]
    fn checks_single_files_like_folders() {
        let (_t, g, home) = setup();
        for p in ["Downloads", "Library/Mail", "keep"] {
            fs::create_dir_all(home.join(p)).unwrap();
            fs::write(home.join(p).join("a.dmg"), "x").unwrap();
        }
        let g = g.with_protected(&[home.join("keep")]);
        assert!(g.check_file(&home.join("Downloads/a.dmg")).is_ok());
        assert_eq!(
            g.check_file(&home.join("Downloads")),
            Err(GuardError::NotFile)
        );
        for p in ["Library/Mail/a.dmg", "keep/a.dmg", "Downloads/none.dmg"] {
            assert!(g.check_file(&home.join(p)).is_err(), "{p}");
        }
    }

    #[test]
    fn protects_browser_profiles_on_every_os() {
        let (_t, g, home) = setup();
        for p in [
            "Library/Application Support/Google/Chrome/Default",
            "Library/Application Support/Firefox/Profiles",
            "AppData/Local/Google/Chrome/User Data",
            "AppData/Local/BraveSoftware/Brave-Browser",
            "AppData/Roaming/Mozilla/Firefox",
            ".config/BraveSoftware/Brave-Browser",
            ".config/microsoft-edge/Default",
            ".mozilla/firefox",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("Cookies"), "x").unwrap();
            for e in [g.check(&d, None), g.check_any(&d.join("Cookies"))] {
                assert!(matches!(e, Err(GuardError::ProtectedArea(_))), "{p}: {e:?}");
            }
        }
        // The folder around a profile, but not what lies next to it.
        let google = home.join("Library/Application Support/Google");
        assert!(g.check_any(&google).is_err());
        let other = google.join("DriveFS");
        fs::create_dir_all(&other).unwrap();
        assert!(g.check_any(&other).is_ok());
    }

    #[test]
    fn allows_only_listed_caches_in_protected_areas() {
        let (_t, g, home) = setup();
        let local = home.join("AppData/Local");
        for (p, ok) in [
            ("Microsoft/TypeScript", true),
            ("Mozilla/sccache", true),
            ("Microsoft/Credentials", false),
            ("Mozilla/Firefox", false),
            ("Mozilla", false),
            ("Google/Chrome/User Data/Default/Cache", true),
            ("Google/Chrome Beta/User Data/Profile 1/Code Cache/js", true),
            ("Google/Chrome/User Data/Default", false),
            ("Google/Chrome/User Data/Default/Network", false),
            ("Google/Chrome/User Data/Default/Extensions/x/Cache", false),
            ("Microsoft/Edge/User Data/Default/GPUCache", true),
            ("Mozilla/Firefox/Profiles/a.default/cache2", true),
            ("Mozilla/Firefox/Profiles/a.default", false),
            ("Microsoft/Windows/WER/ReportArchive/x", true),
            ("Microsoft/Windows/WER/ERC", false),
            ("Microsoft/Windows/WebCache", false),
        ] {
            fs::create_dir_all(local.join(p)).unwrap();
            assert_eq!(g.check(&local.join(p), None).is_ok(), ok, "{p}");
        }
        for (p, ok) in [
            ("snap/firefox/common/.cache/mozilla", true),
            ("snap/firefox/common/.cache", false),
            ("snap/firefox/common/.mozilla", false),
            (".var/app/org.mozilla.firefox/cache/mozilla", true),
            (".var/app/org.mozilla.firefox/cache", false),
            (".var/app/org.mozilla.firefox/data/x", false),
        ] {
            fs::create_dir_all(home.join(p)).unwrap();
            assert_eq!(g.check(&home.join(p), None).is_ok(), ok, "{p}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_browser_can_be_removed_with_its_profile() {
        let (_t, g, home) = setup();
        let d = home.join("Library/Application Support/Firefox");
        fs::create_dir_all(&d).unwrap();
        assert!(g.check_any(&d).is_err());
        assert!(g.check_app_data(&d, "org.mozilla.firefox").is_ok());
    }

    #[test]
    fn protects_cloud_folders_but_not_projects_named_after_them() {
        let t = tempfile::tempdir().unwrap();
        let home = canonical(t.path()).unwrap().join("home");
        for p in ["Dropbox (Personal)/app/build", "dropbox-client/app/build"] {
            fs::create_dir_all(home.join(p)).unwrap();
        }
        let g = Guard::new(&home);
        assert!(g
            .check(&home.join("Dropbox (Personal)/app/build"), None)
            .is_err());
        assert!(g
            .check(&home.join("dropbox-client/app/build"), None)
            .is_ok());
        assert!(is_cloud_name("OneDrive - Company") && is_cloud_name("Google Drive"));
    }

    #[test]
    fn allows_contents_of_cache_folders() {
        let (_t, g, home) = setup();
        let d = home.join("Library/Caches/Homebrew");
        fs::create_dir_all(&d).unwrap();
        assert!(
            g.check(&d, Some(&d)).is_err(),
            "root itself is not inside root"
        );
        assert!(g.check(&d, None).is_ok());
    }

    #[test]
    fn rejects_protected_areas_and_components() {
        let (_t, g, home) = setup();
        for p in [
            ".ssh/keys",
            "Library/Mobile Documents/x",
            "code/app/.git/objects",
            "Pictures/P.photoslibrary/x",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::ProtectedArea(_))),
                "{p:?} must be rejected"
            );
        }
    }

    #[test]
    fn rejects_symlink_and_escape() {
        let (t, g, home) = setup();
        let outside = t.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        let proj = home.join("code/app");
        fs::create_dir_all(&proj).unwrap();
        #[cfg(unix)]
        {
            let link = proj.join("build");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert_eq!(g.check(&link, Some(&proj)), Err(GuardError::Symlink));
        }
        assert!(matches!(
            g.check(&outside, Some(&proj)),
            Err(GuardError::OutsideRoot(_))
        ));
    }

    #[test]
    fn rejects_relative_missing_files_and_shallow() {
        let (_t, g, home) = setup();
        assert_eq!(
            g.check(Path::new("build"), None),
            Err(GuardError::NotAbsolute)
        );
        assert_eq!(g.check(&home.join("nope"), None), Err(GuardError::NotFound));
        let f = home.join("file.txt");
        fs::write(&f, "x").unwrap();
        assert_eq!(g.check(&f, None), Err(GuardError::NotDirectory));
        #[cfg(unix)]
        assert!(g.check(Path::new("/usr"), None).is_err());
    }

    #[test]
    fn protects_windows_app_folders_but_not_their_caches() {
        let (_t, g, home) = setup();
        for p in [
            "AppData/Local",
            "AppData/Local/Yarn",
            "AppData/Local/JetBrains",
            "AppData/Roaming/Code",
            "AppData/Roaming/Claude",
            "scoop",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
        for p in [
            "AppData/Local/Packages/Claude_x/LocalCache",
            "AppData/Local/Programs/App",
            "AppData/Local/JetBrains/Toolbox/apps",
            "AppData/Local/Yarn/Data/global",
            "AppData/Roaming/Microsoft/Credentials",
            "code/$Recycle.Bin/x",
            "code/app/.GIT/objects",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::ProtectedArea(_))),
                "{p:?} must be rejected"
            );
        }
        for p in ["AppData/Local/Yarn/Cache", "AppData/Roaming/Code/Cache"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(g.check(&d, None).is_ok(), "{p:?} must be allowed");
        }
    }

    #[cfg(windows)]
    #[test]
    fn rejects_windows_system_folders_in_any_letter_case() {
        let (_t, g, _home) = setup();
        let root = std::env::var("SystemRoot").unwrap();
        let programs = std::env::var("ProgramFiles").unwrap();
        for p in [
            format!("{root}\\System32\\drivers"),
            format!("{root}\\System32\\drivers").to_uppercase(),
            format!("{root}\\System32\\drivers").to_lowercase(),
            format!(r"\\?\{root}\System32\drivers"),
            format!("{programs}\\Common Files\\System"),
            format!("{programs}\\Common Files\\System").to_uppercase(),
        ] {
            let e = g.check(Path::new(&p), None);
            assert!(matches!(e, Err(GuardError::ProtectedArea(_))), "{p}: {e:?}");
        }
        assert!(g.check(Path::new("C:\\"), None).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn rejects_junctions() {
        let (t, g, home) = setup();
        let outside = t.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::create_dir_all(home.join("code/app")).unwrap();
        let link = home.join("code").join("app").join("build");
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .unwrap()
            .success();
        assert!(ok, "mklink /J");
        assert_eq!(
            g.check(&link, Some(&home.join("code/app"))),
            Err(GuardError::Symlink)
        );
        assert!(!crate::paths::is_real_dir(&link));
    }

    #[test]
    fn protects_linux_app_folders_but_not_their_caches() {
        let (_t, g, home) = setup();
        for p in [".config/Code", ".config/Claude", ".local/share/pnpm"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::Protected(_))),
                "{p:?} must be protected"
            );
        }
        for p in [
            "snap/firefox/common",
            ".var/app/org.gimp.GIMP/cache",
            ".local/share/Trash/files/build",
            ".local/share/keyrings/x",
            ".local/share/JetBrains/Toolbox/apps",
            ".mozilla/firefox",
            ".config/google-chrome/Default",
        ] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(
                matches!(g.check(&d, None), Err(GuardError::ProtectedArea(_))),
                "{p:?} must be rejected"
            );
        }
        for p in [".config/Code/Cache", ".local/share/pnpm/store"] {
            let d = home.join(p);
            fs::create_dir_all(&d).unwrap();
            assert!(g.check(&d, None).is_ok(), "{p:?} must be allowed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn finds_mounts_at_or_below_a_folder() {
        let info = b"22 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n\
            40 22 8:2 /srv/data /home/a/app/build/data rw - ext4 /dev/sda2 rw\n\
            41 22 0:50 / /home/a/my\\040app/node_modules rw - tmpfs tmpfs rw\n\
            garbage\n";
        let find = |p: &str| first_within(parse_mounts(info), Path::new(p));
        // A bind mount of the same disk, below the folder.
        assert_eq!(
            find("/home/a/app/build"),
            Some(PathBuf::from("/home/a/app/build/data"))
        );
        // The folder itself, with a space in its path.
        assert_eq!(
            find("/home/a/my app/node_modules"),
            Some(PathBuf::from("/home/a/my app/node_modules"))
        );
        assert_eq!(find("/home/a/app/build/data/x"), None);
        assert_eq!(find("/home/a/app/buil"), None);
        assert_eq!(unescape_octal(br"a\134b\0"), br"a\b\0");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rejects_linux_system_folders() {
        let (_t, g, _home) = setup();
        for p in ["/usr/share/doc", "/var/lib/dpkg", "/etc/apt/sources.list.d"] {
            if Path::new(p).is_dir() {
                let e = g.check(Path::new(p), None);
                assert!(matches!(e, Err(GuardError::ProtectedArea(_))), "{p}: {e:?}");
            }
        }
        // Always a mount point, whatever the file system.
        assert!(g.check(Path::new("/proc"), None).is_err());
        assert!(mount_inside(Path::new("/")).unwrap().is_some());
    }
}
