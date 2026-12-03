//! What a page may ask for.
//!
//! A page draws and returns [`Action`] values; the shell carries them out. Nothing here
//! names a file path a page built from a command line, and nothing here is a process.

use vnp_core::apps::AppId;
use vnp_core::settings::{AppConfig, Theme};
use vnp_core::state::JobId;

/// One page of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Page {
    /// The dashboard.
    #[default]
    Overview,
    /// The activity log.
    Activity,
    /// The Dockerized applications.
    Apps,
    /// Docker itself.
    Docker,
    /// `library/`.
    Documents,
    /// The Desktop downloads.
    Downloads,
    /// Ollama.
    Ai,
    /// Zotero and the `.bib`.
    Bibliography,
    /// RustScan.
    Network,
    /// The machine and its git repositories.
    System,
    /// The OS scripts.
    Tasks,
    /// The MCP server.
    Mcp,
    /// Preferences.
    Settings,
    /// What this application is, and is not.
    About,
}

impl Page {
    /// Every page, in rail order.
    pub const ALL: [Self; 14] = [
        Self::Overview,
        Self::Activity,
        Self::Apps,
        Self::Docker,
        Self::Documents,
        Self::Downloads,
        Self::Ai,
        Self::Bibliography,
        Self::Network,
        Self::System,
        Self::Tasks,
        Self::Mcp,
        Self::Settings,
        Self::About,
    ];

    /// The rail label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Resumo",
            Self::Activity => "Atividade",
            Self::Apps => "Aplicações",
            Self::Docker => "Docker",
            Self::Documents => "Documentos",
            Self::Downloads => "Transferências",
            Self::Ai => "IA",
            Self::Bibliography => "Bibliografia",
            Self::Network => "Rede",
            Self::System => "Sistema",
            Self::Tasks => "Tarefas",
            Self::Mcp => "MCP",
            Self::Settings => "Definições",
            Self::About => "Sobre",
        }
    }

    /// The sentence under the page's heading.
    #[must_use]
    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "O que está a correr, o que abriu e o que precisa de atenção.",
            Self::Activity => "Tudo o que a aplicação fez, linha a linha.",
            Self::Apps => "As aplicações locais que vivem em Docker.",
            Self::Docker => "Contentores, imagens e o espaço que ocupam.",
            Self::Documents => "Os PDFs na tua biblioteca, com os seus metadados.",
            Self::Downloads => "O que o descarregador deixou no Ambiente de Trabalho.",
            Self::Ai => "O Ollama local, os modelos e a conversa.",
            Self::Bibliography => "O Zotero e o ficheiro de referências do repositório.",
            Self::Network => "Portas abertas na rede local, com RustScan.",
            Self::System => "A máquina e os repositórios git que lhe pertencem.",
            Self::Tasks => "As verificações nativas e os scripts do sistema, com o que corre e onde.",
            Self::Mcp => "As ferramentas que esta aplicação expõe a um agente.",
            Self::Settings => "A aparência, o Ollama e os caminhos.",
            Self::About => "O que esta aplicação faz, e o que nunca fará.",
        }
    }

    /// The rail group.
    #[must_use]
    pub fn group(self) -> &'static str {
        match self {
            Self::Overview | Self::Activity => "Geral",
            Self::Apps | Self::Docker | Self::Documents | Self::Downloads => "Aplicações",
            Self::Ai | Self::Bibliography | Self::Network | Self::System | Self::Tasks => "Ferramentas",
            Self::Mcp | Self::Settings | Self::About => "Apoio",
        }
    }

    /// The URL-safe name used by `--page` and `last_page`.
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Activity => "activity",
            Self::Apps => "apps",
            Self::Docker => "docker",
            Self::Documents => "documents",
            Self::Downloads => "downloads",
            Self::Ai => "ai",
            Self::Bibliography => "bibliography",
            Self::Network => "network",
            Self::System => "system",
            Self::Tasks => "tasks",
            Self::Mcp => "mcp",
            Self::Settings => "settings",
            Self::About => "about",
        }
    }

    /// Find a page by slug.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.slug() == slug)
    }
}

/// What a page asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Show another page.
    SetPage(Page),
    /// Change the palette and remember it.
    SetTheme(Theme),
    /// Replace the configuration file with this value.
    SaveSettings(Box<AppConfig>),
    /// Dismiss the corner message.
    DismissNotice,
    /// Re-read everything that is cheap to re-read.
    RefreshAll,
    /// Forget the activity log in memory.
    ClearOutput,
    /// Re-read Docker.
    RefreshDocker,
    /// Start Docker Desktop or the daemon.
    StartDocker,
    /// Open an application.
    OpenApp(AppId),
    /// Stop an application.
    StopApp(AppId),
    /// Stop and open an application again.
    RestartApp(AppId),
    /// Open one container's logs.
    DockerLogs(String),
    /// Start one container.
    DockerStart(String),
    /// Stop one container.
    DockerStop(String),
    /// `docker system prune -af`.
    DockerPrune,
    /// Stop every container.
    DockerStopAll,
    /// Remove every container.
    DockerRemoveContainers,
    /// Remove every image.
    DockerRemoveImages,
    /// Open the library portal.
    OpenLibraryPortal,
    /// Open the media downloader.
    OpenDownloader,
    /// Open a path with the OS handler.
    OpenPath(String),
    /// Reveal a path in the file manager.
    RevealPath(String),
    /// Open a URL in the browser.
    OpenUrl(String),
    /// Copy text to the clipboard.
    CopyText(String),
    /// Ask Ollama again.
    AiRefresh,
    /// Start the local Ollama app or server.
    StartOllama,
    /// Choose a model.
    AiSelectModel(String),
    /// Download a model.
    AiPull(String),
    /// Send one chat turn.
    AiChat(String),
    /// Forget the conversation.
    AiReset,
    /// Re-read the bibliography.
    BibStatus,
    /// Write the bibliography.
    BibSync,
    /// Scan the network.
    NetScan(String),
    /// Check whether this machine is on the internet.
    NetCheck,
    /// Stop the scan.
    NetCancel,
    /// Pull every repository under the default root.
    GitSync,
    /// Re-read the repository status.
    GitStatus,
    /// Run one of the allow-listed scripts.
    RunTask(String),
    /// Run a task that lives in the process rather than in a script.
    RunNative(vnp_core::scripts::NativeTask),
    /// Clone or update every public repository of these GitHub accounts.
    GithubSync(String),
    /// Cancel a job.
    CancelJob(JobId),
    /// Quit.
    Quit,
}
