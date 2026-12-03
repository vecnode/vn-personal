//! One window per data folder, and never one CLI.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use fs4::fs_std::FileExt;

/// The lock a running window holds.
#[derive(Debug)]
pub struct InstanceGuard {
    file: File,
    path: PathBuf,
}

/// Why a window could not take the lock.
#[derive(Debug)]
pub enum LockError {
    /// Another window holds it.
    Held,
    /// The data folder could not be created or opened.
    Io(std::io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Held => write!(
                f,
                "another vn-personal window is already open for this data folder"
            ),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for LockError {}

impl InstanceGuard {
    /// Take the lock, or explain who holds it.
    ///
    /// # Errors
    ///
    /// [`LockError::Held`] when another window holds it, [`LockError::Io`] when the folder
    /// cannot be created or the lock file cannot be opened.
    pub fn acquire(data_dir: &Path) -> Result<Self, LockError> {
        fs::create_dir_all(data_dir).map_err(LockError::Io)?;
        let path = data_dir.join("window.lock");
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(LockError::Io)?;
        if file.try_lock_exclusive().is_err() {
            return Err(LockError::Held);
        }
        let mut file = file;
        let _ = file.set_len(0);
        let _ = writeln!(file, "{}", std::process::id());
        Ok(Self { file, path })
    }

    /// The lock file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Ask the running window to come forward.
///
/// # Errors
///
/// The data folder cannot be written.
pub fn request_wake(data_dir: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(data_dir)?;
    fs::write(data_dir.join("window.wake"), b"1")?;
    Ok(())
}

/// Whether a wake was requested, clearing the request.
#[must_use]
pub fn take_wake(data_dir: &Path) -> bool {
    let path = data_dir.join("window.wake");
    if path.exists() {
        let _ = fs::remove_file(&path);
        true
    } else {
        false
    }
}

/// Read the running window's pid, when the lock file carries one.
#[must_use]
pub fn running_pid(data_dir: &Path) -> Option<u32> {
    let mut text = String::new();
    File::open(data_dir.join("window.lock"))
        .ok()?
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse().ok()
}
