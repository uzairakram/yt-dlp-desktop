//! Small filesystem helpers for crash-safe state writes (NFR-26).

use std::io::Write;
use std::path::Path;

/// Write bytes to `path` atomically: temp file in the same directory, fsync,
/// then rename. On Unix the temporary file is created with `mode`.
pub fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        crate::paths::ensure_private_dir(parent)?;
    }
    let temp = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    let result = (|| {
        let mut file = options.open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

pub fn atomic_write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write(path, bytes, 0o600)
}

pub fn atomic_write_default(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write(path, bytes, 0o644)
}
