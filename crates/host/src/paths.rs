//! Where this application keeps its files, and which folder is "the repository".
//!
//! Resolved once, explicitly before implicitly: an override, then the environment, then a
//! folder that looks like the distribution, then the current directory's ancestors.

use std::path::{Path, PathBuf};

use directories::BaseDirs;

/// Every location the program uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `config.toml`.
    pub config_file: PathBuf,
    /// The application's data folder.
    pub data_dir: PathBuf,
    /// Where chat sessions live.
    pub sessions_dir: PathBuf,
    /// Where the activity log lives.
    pub logs_dir: PathBuf,
    /// The user's library, when a repository was found.
    pub library_dir: Option<PathBuf>,
    /// The repository or distribution folder, when one was found.
    pub repo_root: Option<PathBuf>,
    /// The home folder.
    pub home: PathBuf,
    /// The Desktop folder.
    pub desktop: PathBuf,
}

impl Paths {
    /// Resolve every location.
    #[must_use]
    pub fn resolve(config_override: Option<PathBuf>, repo_override: Option<PathBuf>) -> Self {
        let base = BaseDirs::new();
        let home = base
            .as_ref()
            .map_or_else(|| PathBuf::from("."), |dirs| dirs.home_dir().to_path_buf());
        let config_dir = base
            .as_ref()
            .map_or_else(|| home.join(".config"), |dirs| dirs.config_dir().to_path_buf());
        let data_dir = base
            .as_ref()
            .map_or_else(
                || home.join(".local/share"),
                |dirs| dirs.data_local_dir().to_path_buf(),
            )
            .join("vn");
        let config_file = config_override.unwrap_or_else(|| config_dir.join("vn").join("config.toml"));
        let repo_root = detect_repo_root(repo_override.as_deref());
        let library_dir = repo_root.as_ref().map(|root| root.join("library"));
        Self {
            config_file,
            sessions_dir: data_dir.join("sessions"),
            logs_dir: data_dir.join("logs"),
            data_dir,
            library_dir,
            repo_root,
            desktop: home.join("Desktop"),
            home,
        }
    }

    /// The same paths with the data folder moved, keeping the configuration, repository,
    /// home and Desktop. Used when the configured data folder is not writable: the window
    /// still opens, with a notice, instead of exiting behind a hidden console.
    #[must_use]
    pub fn with_data_dir(&self, data_dir: PathBuf) -> Self {
        Self {
            data_dir: data_dir.clone(),
            sessions_dir: data_dir.join("sessions"),
            logs_dir: data_dir.join("logs"),
            ..self.clone()
        }
    }

    /// The folder `vn run` scripts are resolved from.
    ///
    /// # Errors
    ///
    /// No folder with both `scripts/` and `docker/` was found.
    pub fn require_repo(&self) -> anyhow::Result<PathBuf> {
        self.repo_root.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "could not locate the vn-personal repository (a folder with scripts/ and docker/). \
                 Run inside it, or set VN_PERSONAL_REPO_ROOT"
            )
        })
    }
}

/// Find the repository or distribution folder.
#[must_use]
pub fn detect_repo_root(override_path: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = override_path
        && looks_like_repo(path)
    {
        return Some(path.to_path_buf());
    }
    for variable in ["VN_PERSONAL_REPO_ROOT", "VNCLI_REPO_ROOT"] {
        if let Ok(value) = std::env::var(variable) {
            let path = PathBuf::from(value);
            if looks_like_repo(&path) {
                return Some(path);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(folder) = exe.parent()
        && looks_like_repo(folder)
    {
        return Some(folder.to_path_buf());
    }
    let cwd = std::env::current_dir().ok()?;
    for ancestor in cwd.ancestors() {
        if looks_like_repo(ancestor) {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

/// Whether a folder has the two directories a distribution ships.
#[must_use]
pub fn looks_like_repo(path: &Path) -> bool {
    path.join("scripts").is_dir() && path.join("docker").is_dir()
}

/// Expand a leading `~` in a configured path.
#[must_use]
pub fn expand_tilde(input: &str, home: &Path) -> PathBuf {
    if input == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = input.strip_prefix("~/").or_else(|| input.strip_prefix("~\\")) {
        return home.join(rest);
    }
    PathBuf::from(input)
}
