//! What the user chose in Settings, kept between runs.

use crate::schedule::ScanEvery;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// `None` means the default, so a default that changes in a new version
/// reaches users who never touched it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Where to look for projects.
    pub roots: Option<Vec<PathBuf>>,
    /// Folders the project scan leaves out.
    pub excludes: Option<Vec<PathBuf>>,
    /// Folders nothing is ever cleaned in.
    pub protected: Vec<PathBuf>,
    pub min_age_days: Option<u64>,
    pub include_projects: Option<bool>,
    pub include_caches: Option<bool>,
    pub include_system: Option<bool>,
    pub include_installers: Option<bool>,
    pub check_git: Option<bool>,
    /// Stay in the menu bar or the notification area when the window closes.
    pub keep_running: Option<bool>,
    /// Only counts together with `keep_running`.
    pub scan_every: Option<ScanEvery>,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("cannot read the settings file {file}: {problem}")]
    Read { file: String, problem: String },
    #[error("cannot save the settings file {file}: {problem}")]
    Write { file: String, problem: String },
}

/// NKCleaner's own folder, `~/.config/nkcleaner` on every OS.
pub fn config_dir(home: &Path) -> PathBuf {
    home.join(".config").join("nkcleaner")
}

pub fn settings_file(home: &Path) -> PathBuf {
    config_dir(home).join("settings.json")
}

/// Folder of the user's own rule files.
pub fn rules_dir(home: &Path) -> PathBuf {
    config_dir(home).join("rules")
}

impl Settings {
    /// The saved settings, or the defaults if none were saved yet. A file that
    /// exists but cannot be used is an error: it may list protected folders,
    /// so nothing should be cleaned without it.
    pub fn load(file: &Path) -> Result<Self, SettingsError> {
        let err = |problem: String| SettingsError::Read {
            file: file.display().to_string(),
            problem,
        };
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| err(e.to_string())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(err(e.to_string())),
        }
    }

    /// Written to a new file that then takes the old one's place, so a crash
    /// never leaves half a file behind.
    pub fn save(&self, file: &Path) -> Result<(), SettingsError> {
        self.try_save(file).map_err(|e| SettingsError::Write {
            file: file.display().to_string(),
            problem: e.to_string(),
        })
    }

    fn try_save(&self, file: &Path) -> std::io::Result<()> {
        // Keep a settings file that is a link, as dotfile managers make them.
        let file = crate::paths::canonical_or_same(file);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension(format!("json.{}.tmp", std::process::id()));
        let text = serde_json::to_string_pretty(self)?;
        std::fs::write(&tmp, text + "\n")
            .and_then(|()| std::fs::rename(&tmp, &file))
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&tmp);
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_reload() {
        let tmp = tempfile::tempdir().unwrap();
        let file = settings_file(tmp.path());
        assert_eq!(Settings::load(&file).unwrap(), Settings::default());
        let s = Settings {
            roots: Some(vec!["/a/b".into()]),
            protected: vec!["/a/b/keep".into()],
            min_age_days: Some(30),
            check_git: Some(true),
            keep_running: Some(true),
            scan_every: Some(ScanEvery::Week),
            ..Default::default()
        };
        s.save(&file).unwrap();
        s.save(&file).unwrap();
        assert_eq!(Settings::load(&file).unwrap(), s);
        let left = std::fs::read_dir(file.parent().unwrap()).unwrap().count();
        assert_eq!(left, 1, "no temporary file is left");
    }

    #[test]
    fn a_broken_file_is_an_error_and_a_newer_one_is_not() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        for bad in ["", "{", r#"{"protected": "/a"}"#] {
            std::fs::write(&file, bad).unwrap();
            assert!(Settings::load(&file).is_err(), "{bad:?}");
        }
        std::fs::write(&file, r#"{"protected": ["/a"], "theme": "x"}"#).unwrap();
        assert_eq!(
            Settings::load(&file).unwrap().protected,
            [PathBuf::from("/a")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn keeps_a_linked_settings_file_linked() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("dotfiles.json");
        let link = tmp.path().join("settings.json");
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let s = Settings {
            min_age_days: Some(3),
            ..Default::default()
        };
        s.save(&link).unwrap();
        assert!(link.is_symlink());
        assert_eq!(Settings::load(&real).unwrap(), s);
    }
}
