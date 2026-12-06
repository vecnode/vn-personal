//! Every script `vn run` may execute, as a fixed allow-list.
//!
//! A name is never a path: it resolves to one relative path below `scripts/` or
//! `dotfiles/`, chosen for the host. That is what keeps `vn run` from becoming an
//! arbitrary-command entry point.

/// Which hosts a script exists on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hosts {
    /// Both Windows and Unix.
    Any,
    /// Windows only.
    Windows,
    /// Linux and macOS only.
    Unix,
}

/// One script the program knows how to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptSpec {
    /// The name `vn run` takes.
    pub name: &'static str,
    /// The path on Unix, or empty when it does not exist there.
    pub path_unix: &'static str,
    /// The path on Windows, or empty when it does not exist there.
    pub path_windows: &'static str,
    /// Which hosts it exists on.
    pub hosts: Hosts,
    /// Whether the interface asks for a typed confirmation first.
    pub confirm: bool,
}

impl ScriptSpec {
    /// The relative path for a host.
    #[must_use]
    pub fn path_for(&self, windows: bool) -> Option<&'static str> {
        let path = if windows {
            self.path_windows
        } else {
            self.path_unix
        };
        (!path.is_empty()).then_some(path)
    }

    /// Whether the script exists on the given host.
    #[must_use]
    pub fn runs_on(&self, windows: bool) -> bool {
        match self.hosts {
            Hosts::Any => self.path_for(windows).is_some(),
            Hosts::Windows => windows,
            Hosts::Unix => !windows,
        }
    }
}

const fn spec(
    name: &'static str,
    path_unix: &'static str,
    path_windows: &'static str,
    hosts: Hosts,
    confirm: bool,
) -> ScriptSpec {
    ScriptSpec {
        name,
        path_unix,
        path_windows,
        hosts,
        confirm,
    }
}

/// The allow-list. Generic names pick the host's path; the OS-prefixed names keep the
/// old muscle memory and are what the Tasks page lists.
pub const SCRIPTS: &[ScriptSpec] = &[
    spec(
        "ubuntu22-download-all-repos",
        "scripts/ubuntu22/download_all_repos.sh",
        "",
        Hosts::Unix,
        false,
    ),
    spec(
        "ubuntu22-download-all-orgs",
        "scripts/ubuntu22/download_all_orgs.sh",
        "",
        Hosts::Unix,
        false,
    ),
    spec(
        "ubuntu22-setup-dotfiles",
        "dotfiles/ubuntu/setup_dotfiles.sh",
        "",
        Hosts::Unix,
        true,
    ),
    spec(
        "ubuntu-setup-dotfiles",
        "dotfiles/ubuntu/setup_dotfiles.sh",
        "",
        Hosts::Unix,
        true,
    ),
    spec(
        "win11-download-all-repos",
        "",
        "scripts/win11/download_all_repos.bat",
        Hosts::Windows,
        false,
    ),
    spec(
        "win11-download-all-orgs",
        "",
        "scripts/win11/download_all_orgs.bat",
        Hosts::Windows,
        false,
    ),
    spec(
        "win11-setup-dotfiles",
        "",
        "dotfiles/win11/setup_dotfiles.bat",
        Hosts::Windows,
        true,
    ),
    spec(
        "download-all-repos",
        "scripts/ubuntu22/download_all_repos.sh",
        "scripts/win11/download_all_repos.bat",
        Hosts::Any,
        false,
    ),
    spec(
        "download-all-orgs",
        "scripts/ubuntu22/download_all_orgs.sh",
        "scripts/win11/download_all_orgs.bat",
        Hosts::Any,
        false,
    ),
    spec(
        "setup-dotfiles",
        "dotfiles/ubuntu/setup_dotfiles.sh",
        "dotfiles/win11/setup_dotfiles.bat",
        Hosts::Any,
        true,
    ),
    spec(
        "tools-alpine",
        "scripts/tools-cli/alpine/main.sh",
        "",
        Hosts::Unix,
        false,
    ),
];

/// Find a script by name.
#[must_use]
pub fn resolve(name: &str) -> Option<&'static ScriptSpec> {
    SCRIPTS.iter().find(|spec| spec.name.eq_ignore_ascii_case(name))
}

/// A task that lives in the process rather than in a script.
///
/// These are the checks and launches that used to be `.bat`/`.sh` files: a shell is a
/// poor door for a question the window can answer with its own modules, and on a machine
/// that refuses `cmd` it answers "Access is denied" instead of the truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeTask {
    /// Probe every program the window runs.
    Dependencies,
    /// List the connected peripherals.
    Peripherals,
    /// Ask the local Ollama whether it is answering.
    OllamaCheck,
    /// Start the local Ollama.
    OllamaOpen,
}

impl NativeTask {
    /// The line the page prints instead of a script path.
    #[must_use]
    pub fn description(self) -> &'static str {
        match self {
            Self::Dependencies => "Na janela, sem script: consulta os programas que a aplicação usa.",
            Self::Peripherals => "Na janela, sem script: lê os dispositivos ligados.",
            Self::OllamaCheck => "Na janela, sem script: pergunta ao Ollama local.",
            Self::OllamaOpen => "Na janela, sem script: abre a aplicação do Ollama.",
        }
    }
}

/// A task the Tasks page lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Task {
    /// The script name to run, or the id the native task is known by.
    pub script: &'static str,
    /// The label the page shows.
    pub label: &'static str,
    /// The group heading.
    pub group: &'static str,
    /// Which hosts it runs on.
    pub hosts: Hosts,
    /// Whether it asks for a typed confirmation.
    pub confirm: bool,
    /// The native operation, when this task does not run a script.
    pub native: Option<NativeTask>,
}

const fn task(
    script: &'static str,
    label: &'static str,
    group: &'static str,
    hosts: Hosts,
    confirm: bool,
) -> Task {
    Task {
        script,
        label,
        group,
        hosts,
        confirm,
        native: None,
    }
}

const fn native_task(
    id: &'static str,
    label: &'static str,
    group: &'static str,
    hosts: Hosts,
    native: NativeTask,
) -> Task {
    Task {
        script: id,
        label,
        group,
        hosts,
        confirm: false,
        native: Some(native),
    }
}

/// The Tasks page's catalogue, in drawing order.
///
/// The internet check is not here: it is a native module now (`vnp_host::connectivity`,
/// the Rede page and `vn net check`), because a connectivity answer should not depend on
/// a `.bat` the process may not be allowed to run.
pub const TASKS: &[Task] = &[
    native_task(
        "check-peripherals",
        "Verificar os periféricos",
        "Rede",
        Hosts::Any,
        NativeTask::Peripherals,
    ),
    native_task(
        "check-dependencies",
        "Verificar as dependências",
        "Dependências",
        Hosts::Any,
        NativeTask::Dependencies,
    ),
    native_task(
        "check-ollama",
        "Verificar o Ollama",
        "Ollama",
        Hosts::Any,
        NativeTask::OllamaCheck,
    ),
    native_task(
        "open-ollama",
        "Abrir o Ollama",
        "Ollama",
        Hosts::Any,
        NativeTask::OllamaOpen,
    ),
    task(
        "setup-dotfiles",
        "Configurar os dotfiles",
        "Dotfiles",
        Hosts::Any,
        true,
    ),
    task(
        "tools-alpine",
        "Ferramentas CLI (Alpine)",
        "Sistema",
        Hosts::Unix,
        false,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_task_names_a_script_or_a_native_operation() {
        for task in TASKS {
            match task.native {
                Some(native) => {
                    assert!(
                        resolve(task.script).is_none(),
                        "{} still names a script",
                        task.script
                    );
                    assert!(!native.description().is_empty());
                }
                None => assert!(resolve(task.script).is_some(), "missing {}", task.script),
            }
        }
    }

    #[test]
    fn a_generic_name_picks_the_host_path() {
        let spec = resolve("download-all-repos").unwrap();
        assert_eq!(
            spec.path_for(true).unwrap(),
            "scripts/win11/download_all_repos.bat"
        );
        assert_eq!(
            spec.path_for(false).unwrap(),
            "scripts/ubuntu22/download_all_repos.sh"
        );
    }

    #[test]
    fn the_internet_check_is_not_a_script_any_more() {
        assert!(resolve("check-internet").is_none());
        assert!(TASKS.iter().all(|task| task.script != "check-internet"));
    }

    #[test]
    fn a_windows_only_name_has_no_unix_path() {
        let spec = resolve("win11-download-all-repos").unwrap();
        assert!(spec.path_for(false).is_none());
        assert!(spec.runs_on(true));
        assert!(!spec.runs_on(false));
    }

    #[test]
    fn the_allow_list_has_no_duplicate_names() {
        let mut names = std::collections::BTreeSet::new();
        for spec in SCRIPTS {
            assert!(names.insert(spec.name), "duplicate {}", spec.name);
        }
    }
}
