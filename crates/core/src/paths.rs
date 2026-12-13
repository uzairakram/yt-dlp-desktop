//! OS-standard locations. All application state lives in per-user directories
//! (NFR-28).

use std::ffi::OsString;
use std::path::PathBuf;

const APP_DIR: &str = "Fetchly";

/// Well-known locations for command-line tools that a desktop launcher does
/// not add to `PATH` (notably macOS Finder, which only exports the system
/// directories).
fn tool_search_dirs() -> Vec<PathBuf> {
    let mut directories = Vec::new();

    #[cfg(target_os = "macos")]
    {
        directories.extend([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/opt/homebrew/sbin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/local/sbin"),
            PathBuf::from("/opt/local/bin"),
            PathBuf::from("/opt/local/sbin"),
        ]);
    }

    #[cfg(target_os = "linux")]
    {
        directories.extend([
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
            PathBuf::from("/usr/local/sbin"),
            PathBuf::from("/usr/sbin"),
            PathBuf::from("/sbin"),
            PathBuf::from("/snap/bin"),
            PathBuf::from("/var/lib/flatpak/exports/bin"),
            PathBuf::from("/home/linuxbrew/.linuxbrew/bin"),
        ]);
    }

    if let Some(home) = dirs::home_dir() {
        directories.push(home.join(".local").join("bin"));
        directories.push(home.join(".cargo").join("bin"));
        directories.push(home.join(".deno").join("bin"));
    }

    #[cfg(windows)]
    if let Some(local) = dirs::data_local_dir() {
        directories.push(local.join("Programs"));
    }

    directories
}

/// `PATH` extended with [`tool_search_dirs`], without mutating the process
/// environment. Both tool discovery and child processes use it.
pub fn augmented_path() -> Option<OsString> {
    let mut entries: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).collect())
        .unwrap_or_default();
    for directory in tool_search_dirs() {
        if directory.is_dir() && !entries.contains(&directory) {
            entries.push(directory);
        }
    }
    std::env::join_paths(entries).ok()
}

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
