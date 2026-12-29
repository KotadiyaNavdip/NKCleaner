//! When NKCleaner scans by itself. It only ever scans: cleaning is up to the
//! user.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanEvery {
    #[default]
    Never,
    Day,
    Week,
}

/// The last scan that ran to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastScan {
    /// Unix time in seconds.
    pub at: i64,
    /// What it found that is safe to clean.
    pub bytes: u64,
}

pub fn default_file() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("NKCleaner").join("last-scan.json"))
}

impl LastScan {
    /// `None` if there was none, or if the note about it is not readable.
    pub fn load(file: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, serde_json::to_vec(self)?)
    }
}

/// Whether it is time for a scan. Never before the user has scanned once:
/// on macOS the first scan can make the system ask about folders, which should
/// not happen out of nowhere.
pub fn is_due(every: ScanEvery, last: Option<LastScan>, now: i64) -> bool {
    let days = match every {
        ScanEvery::Never => return false,
        ScanEvery::Day => 1,
        ScanEvery::Week => 7,
    };
    // A scan in the future means the clock was wrong.
    last.is_some_and(|l| l.at > now || now - l.at >= days * 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_due_after_a_day_or_a_week() {
        let last = |at| Some(LastScan { at, bytes: 0 });
        let now = 100 * 86_400;
        assert!(!is_due(ScanEvery::Never, last(0), now));
        assert!(!is_due(ScanEvery::Day, None, now));
        assert!(!is_due(ScanEvery::Day, last(now - 86_399), now));
        assert!(is_due(ScanEvery::Day, last(now - 86_400), now));
        assert!(!is_due(ScanEvery::Week, last(now - 6 * 86_400), now));
        assert!(is_due(ScanEvery::Week, last(now - 7 * 86_400), now));
        assert!(is_due(ScanEvery::Week, last(now + 1), now));
    }

    #[test]
    fn remembers_the_last_scan() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("a/last.json");
        assert_eq!(LastScan::load(&file), None);
        let scan = LastScan { at: 5, bytes: 7 };
        scan.save(&file).unwrap();
        assert_eq!(LastScan::load(&file), Some(scan));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(LastScan::load(&file), None);
    }
}
