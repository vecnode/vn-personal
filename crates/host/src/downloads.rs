//! The files the media downloader leaves in `downloads/` beside the executable.

use std::path::Path;

use vn_core::time::format_unix;
use vnp_core::downloads::{extension_of, is_media};
use vnp_core::state::{DownloadFile, DownloadsState};

use crate::paths::Paths;

/// Scan the downloader's folder for its outputs.
///
/// A folder that does not exist is empty, not broken: nothing has been downloaded yet, and
/// the page says that rather than showing a fault. A folder that exists and cannot be read
/// is a problem, and the sentence names it.
#[must_use]
pub fn scan(paths: &Paths) -> DownloadsState {
    let folder = &paths.downloads_dir;
    let mut problem = None;
    let mut files = Vec::new();
    match std::fs::read_dir(folder) {
        Ok(entries) => {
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
        Err(error) => {
            if folder.is_dir() {
                problem = Some(format!("Não consegui ler {}: {error}", folder.display()));
            }
        }
    }
    files.sort_by(|left, right| right.modified.cmp(&left.modified));
    files.truncate(100);
    DownloadsState {
        files,
        folder: Some(folder.display().to_string()),
        problem,
    }
}

/// The path of one downloaded file.
#[must_use]
pub fn path_of(paths: &Paths, name: &str) -> Option<std::path::PathBuf> {
    if name.contains(['/', '\\']) {
        return None;
    }
    let path = paths.downloads_dir.join(name);
    path.is_file().then_some(path)
}

/// The library folder's path, when there is one.
#[must_use]
pub fn library_folder(paths: &Paths) -> Option<&Path> {
    paths.library_dir.as_deref()
}
