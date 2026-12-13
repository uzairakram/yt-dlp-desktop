//! OS-standard locations. All application state lives in per-user directories
//! (NFR-28).

use std::path::PathBuf;

const APP_DIR: &str = "Fetchly";

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR)
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(data_dir).join(APP_DIR)
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(data_dir).join(APP_DIR)
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn bin_dir() -> PathBuf {
    data_dir().join("bin")
}

pub fn backups_dir() -> PathBuf {
    data_dir().join("backups")
}

pub fn db_path() -> PathBuf {
    data_dir().join("fetchly.sqlite3")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn presets_dir() -> PathBuf {
    config_dir().join("presets")
}

pub fn plugins_dir() -> PathBuf {
    data_dir().join("plugins")
}

pub fn runtime_temp_dir() -> PathBuf {
    cache_dir().join("tmp")
}

pub fn default_download_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Fetchly")
}

/// Create a directory, restricting permissions to the current user on Unix.
pub fn ensure_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn ensure_app_dirs() -> std::io::Result<()> {
    for dir in [
        data_dir(),
        config_dir(),
        cache_dir(),
        logs_dir(),
        bin_dir(),
        backups_dir(),
        presets_dir(),
        plugins_dir(),
        runtime_temp_dir(),
    ] {
        ensure_private_dir(&dir)?;
    }
    Ok(())
}
