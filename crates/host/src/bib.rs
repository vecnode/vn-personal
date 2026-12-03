//! The bibliography: what the file holds, and where the Zotero library is.
//!
//! The export itself still lives in the CLI era's SQLite reader; this module reports the
//! state the page shows and will own the writer once the reader is ported.

use std::path::PathBuf;

use vnp_core::settings::AppConfig;
use vnp_core::state::{BibReport, BibState};

use crate::paths::{Paths, expand_tilde};

/// Resolve the Zotero data folder.
#[must_use]
pub fn data_dir(config: &AppConfig, paths: &Paths) -> PathBuf {
    config
        .zotero
        .data_dir
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map_or_else(
            || paths.home.join("Zotero"),
            |value| expand_tilde(value, &paths.home),
        )
}

/// Resolve the `.bib` path.
#[must_use]
pub fn bib_path(config: &AppConfig, paths: &Paths) -> PathBuf {
    if let Some(value) = config
        .zotero
        .bib_path
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        return expand_tilde(value, &paths.home);
    }
    paths
        .repo_root
        .clone()
        .unwrap_or_else(|| paths.data_dir.clone())
        .join("zotero")
        .join("references.bib")
}

/// Report what the library and the file hold.
#[must_use]
pub fn status(config: &AppConfig, paths: &Paths) -> BibState {
    let data = data_dir(config, paths);
    if !data.join("zotero.sqlite").exists() {
        return BibState::NoLibrary(format!(
            "No zotero.sqlite in {}. Set [zotero] data_dir in the configuration, or install Zotero.",
            data.display()
        ));
    }
    let path = bib_path(config, paths);
    let entries = std::fs::read_to_string(&path)
        .map(|text| {
            text.lines()
                .filter(|line| line.trim_start().starts_with('@'))
                .count()
        })
        .unwrap_or(0);
    let citekeys = std::fs::read_to_string(path.with_file_name("citekeys.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.as_object().map(serde_json::Map::len))
        .unwrap_or(0);
    BibState::Ready(BibReport {
        items: 0,
        entries,
        citekeys,
        path: Some(path.display().to_string()),
        note: "A exportação do Zotero ainda não está nesta janela; o .bib existente é lido e \
               mostrado aqui."
            .to_owned(),
    })
}
