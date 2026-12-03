//! Reading `library/` and its sidecar, without touching either.

use std::path::Path;

use vnp_core::library::{Portal, derive_title, norm_tags};
use vnp_core::state::{LibraryDoc, LibraryState};

use crate::paths::Paths;

/// Scan the library.
#[must_use]
pub fn scan(paths: &Paths) -> LibraryState {
    let Some(folder) = paths.library_dir.as_ref() else {
        return LibraryState {
            docs: Vec::new(),
            folder: None,
            problem: Some("No repository was found, so there is no library/ folder to read.".to_owned()),
        };
    };
    if !folder.is_dir() {
        return LibraryState {
            docs: Vec::new(),
            folder: Some(folder.display().to_string()),
            problem: Some(
                "The library folder does not exist yet. Open the Library app to create it.".to_owned(),
            ),
        };
    }
    let portal = read_portal(folder);
    let mut docs = Vec::new();
    walk(folder, folder, &portal, &mut docs, 0);
    docs.sort_by(|left, right| {
        right
            .year
            .cmp(&left.year)
            .then_with(|| left.title.to_lowercase().cmp(&right.title.to_lowercase()))
    });
    LibraryState {
        docs,
        folder: Some(folder.display().to_string()),
        problem: None,
    }
}

fn read_portal(folder: &Path) -> Portal {
    let path = folder.join(".portal").join("portal.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Portal::default();
    };
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text).unwrap_or_default()
}

fn walk(root: &Path, folder: &Path, portal: &Portal, docs: &mut Vec<LibraryDoc>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, portal, docs, depth + 1);
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".pdf") {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        let stem = name.trim_end_matches(".pdf").trim_end_matches(".PDF");
        let (year, author, title) = derive_title(stem);
        let override_entry = portal.get(&relative);
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        let folder_name = relative
            .rsplit_once('/')
            .map_or_else(String::new, |(folder, _)| folder.to_owned());
        docs.push(LibraryDoc {
            rel: relative.clone(),
            title: override_entry
                .and_then(|entry| entry.title.clone())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(title),
            author: override_entry
                .and_then(|entry| entry.author.clone())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(author),
            year: override_entry
                .and_then(|entry| entry.year.clone())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(year),
            size,
            tags: override_entry
                .map(|entry| norm_tags(entry.tags.iter().map(String::as_str)))
                .unwrap_or_default(),
            folder: folder_name,
        });
    }
}
