//! Where this application keeps its files, and which folder is "the repository".
//!
//! The folders themselves come from [`vn_platform::paths::Paths::for_app`], which owns the
//! per-platform rules, the `VN_PERSONAL_DATA_DIR` override, the writability probe and the
//! fallback to a folder this session can write. What stays here is the application's own
//! policy: the configuration file keeps the location existing installs know, the
//! repository is found by the two folders a distribution ships, and `library/` and the
//! Desktop are derived from it.
//!
//! [`Paths`] dereferences to the platform's value, so `paths.data_dir`, `paths.home` and
//! `paths.log_dir` are the suite's, not a second copy that could disagree about where the
//! data folder is.

use std::ops::Deref;
use std::path::{Path, PathBuf};

use directories::BaseDirs;

/// Every location the program uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The suite's folders: data, config, cache, log and home.
    platform: vn_platform::paths::Paths,
    /// `config.toml`, where an existing install already keeps it.
    pub config_file: PathBuf,
    /// Where chat sessions live.
    pub sessions_dir: PathBuf,
    /// The user's library, when a repository was found.
    pub library_dir: Option<PathBuf>,
    /// The repository or distribution folder, when one was found.
    pub repo_root: Option<PathBuf>,
    /// The Desktop folder.
    pub desktop: PathBuf,
}

impl Deref for Paths {
    type Target = vn_platform::paths::Paths;

    fn deref(&self) -> &Self::Target {
        &self.platform
    }
}

impl Paths {
    /// Resolve every location.
    ///
    /// The platform resolves the data, cache and log folders and their fallback; a home
    /// folder the operating system does not name degrades to a session folder under the
    /// system temp rather than preventing the window from opening.
    #[must_use]
    pub fn resolve(config_override: Option<PathBuf>, repo_override: Option<PathBuf>) -> Self {
        let platform =
            vn_platform::paths::Paths::for_app("vn-personal", "VN_PERSONAL").unwrap_or_else(|_| {
                vn_platform::paths::Paths::under("vn-personal", std::env::temp_dir().join("vn-personal-data"))
            });
        let config_dir = BaseDirs::new()
            .map(|dirs| dirs.config_dir().to_path_buf())
            .unwrap_or_else(|| platform.home.join(".config"));
        let config_file = config_override.unwrap_or_else(|| config_dir.join("vn").join("config.toml"));
        let repo_root = detect_repo_root(repo_override.as_deref());
        let library_dir = repo_root.as_ref().map(|root| root.join("library"));
        Self {
            sessions_dir: platform.data_dir.join("sessions"),
            desktop: platform.home.join("Desktop"),
            config_file,
            library_dir,
            repo_root,
            platform,
        }
    }

    /// The same paths with the data folder moved, keeping the configuration, repository,
    /// home and Desktop. Used when the configured data folder is not writable: the window
    /// still opens, with a notice, instead of exiting behind a hidden console.
    #[must_use]
    pub fn with_data_dir(&self, data_dir: PathBuf) -> Self {
        let platform = vn_platform::paths::Paths {
            data_dir: data_dir.clone(),
            log_dir: data_dir.join("logs"),
            ..self.platform.clone()
        };
        Self {
            sessions_dir: platform.data_dir.join("sessions"),
            platform,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_file_keeps_the_location_existing_installs_know() {
        // The port moves where the data and the log live; it does not move `config.toml`,
        // because a person who upgrades must open with the settings they already have.
        let paths = Paths::resolve(None, None);
        assert!(paths.config_file.ends_with(Path::new("vn").join("config.toml")));
        assert_eq!(paths.sessions_dir, paths.data_dir.join("sessions"));
    }

    #[test]
    fn a_moved_data_folder_moves_the_sessions_and_the_log_with_it() {
        let paths = Paths::resolve(None, None);
        let moved = paths.with_data_dir(std::env::temp_dir().join("vn-personal-test-data"));
        assert_eq!(moved.data_dir, std::env::temp_dir().join("vn-personal-test-data"));
        assert_eq!(moved.log_dir, moved.data_dir.join("logs"));
        assert_eq!(moved.sessions_dir, moved.data_dir.join("sessions"));
        assert_eq!(moved.config_file, paths.config_file, "the config does not move");
    }

    #[test]
    fn a_folder_with_the_two_distribution_directories_is_a_repository() {
        // The workspace's own `target/tmp`, not the system temp: a sandboxed test process
        // on Windows may be refused the latter, and a test that cannot create a folder
        // says nothing about the rule it is checking.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&root).expect("the workspace's temporary folder");
        let directory = tempfile::Builder::new()
            .prefix("vn-personal-paths-")
            .tempdir_in(&root)
            .expect("a temporary directory");
        assert!(!looks_like_repo(directory.path()));
        std::fs::create_dir_all(directory.path().join("scripts")).expect("scripts");
        std::fs::create_dir_all(directory.path().join("docker")).expect("docker");
        assert!(looks_like_repo(directory.path()));
    }
}
