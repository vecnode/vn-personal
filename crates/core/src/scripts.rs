//! Every script `vn run` may execute, as a fixed allow-list.
//!
//! A name is never a path: it resolves to one relative path below `scripts/` or
//! `dotfiles/`, chosen for the host. That is what keeps `vn run` from becoming an
//! arbitrary-command entry point.

use crate::apps::AppId;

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
    spec("ubuntu22", "scripts/ubuntu22/main.sh", "", Hosts::Unix, false),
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
        "ubuntu22-run-cli-container",
        "scripts/ubuntu22/run_cli_container.sh",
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
    spec("win11", "", "scripts/win11/main.bat", Hosts::Windows, false),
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
        "win11-run-cli-container",
        "",
        "scripts/win11/run_cli_container.bat",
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
        "run-cli-container",
        "scripts/ubuntu22/run_cli_container.sh",
        "scripts/win11/run_cli_container.bat",
        Hosts::Any,
        false,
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
    /// Start Docker Desktop.
    DockerOpen,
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
            Self::DockerOpen => "Na janela, sem script: abre o Docker Desktop.",
        }
    }
}

/// An operation the old script names route to natively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeOp {
    /// Open an app.
    Open(AppId),
    /// Stop an app.
    Stop(AppId),
    /// Check the docker daemon.
    DockerCheck,
    /// Stop every container.
    DockerStopAll,
    /// Remove every container.
    DockerRemoveContainers,
    /// Remove every image.
    DockerRemoveImages,
}

/// The native operation an old `open-*` / `stop-*` script name now means.
#[must_use]
pub fn native_alias(name: &str) -> Option<NativeOp> {
    let key = name.to_ascii_lowercase();
    let stripped = key
        .strip_prefix("win11-")
        .or_else(|| key.strip_prefix("ubuntu22-"))
        .unwrap_or(&key);
    match stripped {
        "open-docs" => Some(NativeOp::Open(AppId::Docs)),
        "open-bentopdf" => Some(NativeOp::Open(AppId::BentoPdf)),
        "stop-bentopdf" => Some(NativeOp::Stop(AppId::BentoPdf)),
        "open-library" => Some(NativeOp::Open(AppId::Library)),
        "stop-library" => Some(NativeOp::Stop(AppId::Library)),
        "open-media-downloader" => Some(NativeOp::Open(AppId::MediaDownloader)),
        "stop-media-downloader" => Some(NativeOp::Stop(AppId::MediaDownloader)),
        "open-doc-processor" => Some(NativeOp::Open(AppId::DocProcessor)),
        "open-translator" => Some(NativeOp::Open(AppId::Translator)),
        "stop-translator" => Some(NativeOp::Stop(AppId::Translator)),
        "check-docker" => Some(NativeOp::DockerCheck),
        "stop-all-containers" => Some(NativeOp::DockerStopAll),
        "remove-containers" | "remove-all-containers" => Some(NativeOp::DockerRemoveContainers),
        "remove-images" | "remove-all-images" => Some(NativeOp::DockerRemoveImages),
        _ => None,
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
    native_task(
        "open-docker",
        "Abrir o Docker",
        "Docker",
        Hosts::Any,
        NativeTask::DockerOpen,
    ),
    task(
        "run-cli-container",
        "Correr o contentor de ferramentas",
        "Docker",
        Hosts::Any,
        false,
    ),
    task(
        "setup-dotfiles",
        "Configurar os dotfiles",
        "Dotfiles",
        Hosts::Any,
        true,
    ),
    task(
        "ubuntu22",
        "Correr a configuração Ubuntu",
        "Sistema",
        Hosts::Unix,
        false,
    ),
    task(
        "win11",
        "Correr a configuração Windows",
        "Sistema",
        Hosts::Windows,
        false,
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
        let spec = resolve("run-cli-container").unwrap();
        assert_eq!(
            spec.path_for(true).unwrap(),
            "scripts/win11/run_cli_container.bat"
        );
        assert_eq!(
            spec.path_for(false).unwrap(),
            "scripts/ubuntu22/run_cli_container.sh"
        );
    }

    #[test]
    fn the_internet_check_is_not_a_script_any_more() {
        assert!(resolve("check-internet").is_none());
        assert!(TASKS.iter().all(|task| task.script != "check-internet"));
    }

    #[test]
    fn a_windows_only_name_has_no_unix_path() {
        let spec = resolve("win11").unwrap();
        assert!(spec.path_for(false).is_none());
        assert!(spec.runs_on(true));
        assert!(!spec.runs_on(false));
    }

    #[test]
    fn old_app_names_route_natively() {
        assert_eq!(native_alias("win11-open-docs"), Some(NativeOp::Open(AppId::Docs)));
        assert_eq!(native_alias("stop-all-containers"), Some(NativeOp::DockerStopAll));
        assert_eq!(native_alias("nonsense"), None);
    }

    #[test]
    fn the_allow_list_has_no_duplicate_names() {
        let mut names = std::collections::BTreeSet::new();
        for spec in SCRIPTS {
            assert!(names.insert(spec.name), "duplicate {}", spec.name);
        }
    }
}
