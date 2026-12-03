//! Reading and writing the few files this program owns.
//!
//! A write is a temporary file in the same directory, `sync_all`, then a rename, then a
//! directory sync. That is the only path; nothing writes a user file in place.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use vnp_core::settings::AppConfig;

use crate::paths::Paths;

/// The configuration file and the values that were read from it.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The file.
    pub path: PathBuf,
    /// Its contents.
    pub config: AppConfig,
}

/// Read the configuration, creating a default one when it does not exist.
///
/// An existing file is never rewritten: a new table is added by hand, or by the settings
/// page through [`save`].
///
/// # Errors
///
/// The folder cannot be created, the file cannot be read, or its text is not a
/// configuration this build understands.
pub fn load_or_init(paths: &Paths) -> anyhow::Result<Loaded> {
    let path = paths.config_file.clone();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| anyhow::anyhow!("could not create {}: {error}", parent.display()))?;
        set_dir_permissions(parent)?;
    }
    if path.exists() {
        let text = fs::read_to_string(&path)
            .map_err(|error| anyhow::anyhow!("could not read {}: {error}", path.display()))?;
        let config = AppConfig::from_toml(&text)
            .map_err(|error| anyhow::anyhow!("{} is not a configuration: {error}", path.display()))?;
        return Ok(Loaded { path, config });
    }
    let mut config = AppConfig::default();
    config.sessions.dir = paths.sessions_dir.display().to_string();
    let text = config
        .to_toml()
        .map_err(|error| anyhow::anyhow!("could not write the default configuration: {error}"))?;
    write_atomic(&path, text.as_bytes())?;
    set_file_permissions(&path)?;
    Ok(Loaded { path, config })
}

/// Write the configuration back.
///
/// # Errors
///
/// The text cannot be serialised or the file cannot be replaced.
pub fn save(paths: &Paths, config: &AppConfig) -> anyhow::Result<()> {
    let text = config
        .to_toml()
        .map_err(|error| anyhow::anyhow!("could not serialise the configuration: {error}"))?;
    if let Some(parent) = paths.config_file.parent() {
        fs::create_dir_all(parent)?;
    }
    write_atomic(&paths.config_file, text.as_bytes())?;
    set_file_permissions(&paths.config_file)?;
    Ok(())
}

/// Replace a file atomically.
///
/// # Errors
///
/// The temporary file cannot be written, synced or renamed into place.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent folder", path.display()))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .map_or("vn-personal", |name| name.to_str().unwrap_or("vn-personal")),
        std::process::id()
    ));
    {
        let mut file = File::create(&temp)
            .map_err(|error| anyhow::anyhow!("could not create {}: {error}", temp.display()))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)
        .map_err(|error| anyhow::anyhow!("could not replace {}: {error}", path.display()))?;
    if let Ok(directory) = File::open(parent) {
        let _ = directory.sync_all();
    }
    Ok(())
}

/// The current Unix time in seconds.
#[must_use]
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// The current time as an ISO-8601 string.
#[must_use]
pub fn now_iso() -> String {
    vnp_core::time::format_unix(now_unix())
}

/// Append one line to the activity log, creating the folder and file when needed.
///
/// # Errors
///
/// The folder or the file cannot be opened.
pub fn append_log(paths: &Paths, line: &str) -> anyhow::Result<()> {
    fs::create_dir_all(&paths.logs_dir)?;
    let path = paths.logs_dir.join("vn-personal.log");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| anyhow::anyhow!("could not open {}: {error}", path.display()))?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// The directory chat sessions live in, honouring the configuration's own value.
#[must_use]
pub fn sessions_dir(paths: &Paths, config: &AppConfig) -> PathBuf {
    if config.sessions.dir.trim().is_empty() {
        paths.sessions_dir.clone()
    } else {
        crate::paths::expand_tilde(&config.sessions.dir, &paths.home)
    }
}

#[cfg(unix)]
fn set_file_permissions(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_file_permissions(_path: &Path) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn set_dir_permissions(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_dir_permissions(_path: &Path) -> anyhow::Result<()> {
    Ok(())
}
