//! Where this application keeps its files, and which folder is "the repository".
//!
//! The folders themselves come from [`vn_platform::paths::Paths::for_app`], which owns the
//! per-platform rules, the `VN_PERSONAL_DATA_DIR` override, the writability probe and the
//! fallback to a folder this session can write. What stays here is the application's own
//! policy: the configuration file keeps the location existing installs know, the
//! repository is found by the two folders a distribution ships, and the files a person
//! asked for go to *their* folders — the converted PDFs to `Documents/vn-personal` and the
//! downloads to `Downloads/vn-personal`.
//!
//! The one thing that policy must never do is write beside the executable. That folder is
//! the person's own when they unzipped a release and a read-only one when the application
//! came from an installer, and a program that guesses wrong is a program that silently
//! fails to save.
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
    /// Where the converted PDFs go: `Documents/vn-personal`.
    pub output_dir: PathBuf,
    /// Where the downloader writes: `Downloads/vn-personal`.
    pub downloads_dir: PathBuf,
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
        // The Desktop is the operating system's Known Folder, not `$HOME/Desktop`: a
        // OneDrive-redirected profile keeps the real folder somewhere else, and writing
        // into a path that only looks like the Desktop is a failure the person cannot see
        // the reason for. The same holds for the two folders the application writes to.
        let user = directories::UserDirs::new();
        let desktop = user
            .as_ref()
            .and_then(|dirs| dirs.desktop_dir().map(Path::to_path_buf))
            .unwrap_or_else(|| platform.home.join("Desktop"));
        let output_dir = known_folder(
            user.as_ref()
                .and_then(|dirs| dirs.document_dir().map(Path::to_path_buf)),
            &platform.home,
            "Documents",
        );
        let downloads_dir = known_folder(
            user.as_ref()
                .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf)),
            &platform.home,
            "Downloads",
        );
        Self {
            sessions_dir: platform.data_dir.join("sessions"),
            desktop,
            output_dir,
            downloads_dir,
            config_file,
            library_dir,
            repo_root,
            platform,
        }
    }

    /// The same paths with the data folder moved, keeping the configuration, repository,
    /// home, Desktop and output folder. Used when the configured data folder is not
    /// writable: the window still opens, with a notice, instead of exiting behind a hidden
    /// console.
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
}

/// The person's known folder with the application's name inside it.
///
/// `known` is the operating system's own answer; `fallback` is the folder name under the
/// home folder when it does not answer. Either way the application gets a folder of its
/// own, so a Downloads folder full of other things stays readable.
fn known_folder(known: Option<PathBuf>, home: &Path, fallback: &str) -> PathBuf {
    known.unwrap_or_else(|| home.join(fallback)).join("vn-personal")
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

/// Whether a folder looks like the repository or a distribution of it.
#[must_use]
pub fn looks_like_repo(path: &Path) -> bool {
    path.join("library").is_dir() || path.join("Cargo.toml").is_file()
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
        // The two folders a person asks for are theirs, inside the known folder the
        // operating system names, and never the folder the executable happens to sit in.
        assert!(
            paths.output_dir.ends_with(Path::new("vn-personal")),
            "the PDFs go to Documents/vn-personal"
        );
        assert!(
            paths.downloads_dir.ends_with(Path::new("vn-personal")),
            "the downloads go to Downloads/vn-personal"
        );
        assert_ne!(paths.output_dir, paths.downloads_dir);
        let beside_the_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf));
        assert!(
            beside_the_exe.as_deref() != paths.output_dir.parent(),
            "nothing is written beside the executable"
        );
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
        std::fs::create_dir_all(directory.path().join("library")).expect("library");
        assert!(looks_like_repo(directory.path()));
    }
}
