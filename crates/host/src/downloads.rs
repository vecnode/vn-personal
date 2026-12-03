//! The files the media downloader leaves on the Desktop.

use std::path::Path;

use vnp_core::downloads::{extension_of, is_media};
use vnp_core::state::{DownloadFile, DownloadsState};
use vnp_core::time::format_unix;

use crate::paths::Paths;

/// Scan the Desktop for the downloader's outputs.
#[must_use]
pub fn scan(paths: &Paths) -> DownloadsState {
    let folder = &paths.desktop;
    if !folder.is_dir() {
        return DownloadsState {
            files: Vec::new(),
            folder: Some(folder.display().to_string()),
            problem: Some("The Desktop folder does not exist.".to_owned()),
        };
    }
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !is_media(&name) {
                continue;
            }
            let metadata = entry.metadata().ok();
            let size = metadata.as_ref().map_or(0, std::fs::Metadata::len);
            let modified = metadata
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or_else(String::new, |elapsed| format_unix(elapsed.as_secs() as i64));
            files.push(DownloadFile {
                name: name.clone(),
                size,
                modified,
                extension: extension_of(&name),
            });
        }
    }
    files.sort_by(|left, right| right.modified.cmp(&left.modified));
    files.truncate(100);
    DownloadsState {
        files,
        folder: Some(folder.display().to_string()),
        problem: None,
    }
}

/// The path of one downloaded file.
#[must_use]
pub fn path_of(paths: &Paths, name: &str) -> Option<std::path::PathBuf> {
    if name.contains(['/', '\\']) {
        return None;
    }
    let path = paths.desktop.join(name);
    path.is_file().then_some(path)
}

/// The library folder's path, when there is one.
#[must_use]
pub fn library_folder(paths: &Paths) -> Option<&Path> {
    paths.library_dir.as_deref()
}
