//! Settings persistence: a versioned, human-readable JSON file written
//! atomically in the OS config directory.

use std::path::Path;

use crate::error::{AppError, Result};
use crate::fsutil::atomic_write_private;
use crate::options::AppSettings;

pub const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsFile {
    version: u32,
    #[serde(flatten)]
    settings: AppSettings,
}

pub fn load(path: &Path) -> Result<AppSettings> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let parsed: SettingsFile = serde_json::from_slice(&bytes).map_err(|err| {
                AppError::Other(format!(
                    "Settings file {} could not be parsed: {err}. Defaults were used.",
                    path.display()
                ))
            })?;
            Ok(parsed.settings)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(err) => Err(AppError::Io(err)),
    }
}

pub fn save(path: &Path, settings: &AppSettings) -> Result<()> {
    let file = SettingsFile {
        version: SETTINGS_VERSION,
        settings: settings.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&file)?;
    atomic_write_private(path, &bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let settings = AppSettings {
            concurrency: 4,
            theme: crate::options::Theme::Dark,
            ..Default::default()
        };
        save(&path, &settings).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.concurrency, 4);
        assert_eq!(loaded.theme, crate::options::Theme::Dark);
    }

    #[test]
    fn missing_file_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load(&dir.path().join("nope.json")).unwrap();
        assert_eq!(loaded.concurrency, 2);
    }

    #[test]
    fn invalid_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"not json").unwrap();
        assert!(load(&path).is_err());
    }
}
