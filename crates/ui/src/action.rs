//! What a page may ask for.
//!
//! A page draws and returns [`Action`] values; the shell carries them out. Nothing here
//! names a file path a page built from a command line, and nothing here is a process.

use vn_doc::ConvertOptions;
use vn_ui::icons::Icon;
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
    /// `library/`.
    Documents,
    /// The Desktop downloads.
    Downloads,
    /// Markdown to PDF.
    Process,
    /// Ollama.
    Ai,
    /// Zotero and the `.bib`.
    Bibliography,
    /// The local network.
    Network,
    /// The machine and its git repositories.
    System,
    /// The native checks.
    Tasks,
    /// The application's own log, live.
    Log,
    /// Preferences.
    Settings,
    /// What this application is, and is not.
    About,
}

/// Every page, in rail order.
///
/// One list, named by both [`Page::ALL`] and the [`vn_ui::screen::Screen`] implementation:
/// two copies would be two orders, and the rail and the keyboard would disagree.
const PAGES: &[Page] = &[
    Page::Overview,
    Page::Activity,
    Page::Documents,
    Page::Downloads,
    Page::Process,
    Page::Ai,
    Page::Bibliography,
    Page::Network,
    Page::System,
    Page::Tasks,
    Page::Log,
    Page::Settings,
    Page::About,
];

impl Page {
    /// Every page, in rail order.
    pub const ALL: &'static [Self] = PAGES;

    /// The rail label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Resumo",
            Self::Activity => "Atividade",
            Self::Documents => "Documentos",
            Self::Downloads => "Transferências",
            Self::Process => "Processar",
            Self::Ai => "IA",
            Self::Bibliography => "Bibliografia",
            Self::Network => "Rede",
            Self::System => "Sistema",
            Self::Tasks => "Tarefas",
            Self::Log => "Registo",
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
            Self::Documents => "Os PDFs na tua biblioteca, com os seus metadados.",
            Self::Downloads => "O que o descarregador guardou em downloads/, ao lado do executável.",
            Self::Process => "Ficheiros Markdown transformados em PDF, dentro desta janela.",
            Self::Ai => "O Ollama local, os modelos e a conversa.",
            Self::Bibliography => "O Zotero e o ficheiro de referências do repositório.",
            Self::Network => "A ligação à internet e as portas abertas na rede local, em Rust.",
            Self::System => "A máquina e os repositórios git que lhe pertencem.",
            Self::Tasks => "As verificações nativas, com o que corre e o que encontrou.",
            Self::Log => "O que a aplicação escreveu, ao vivo e filtrado pelo módulo.",
            Self::Settings => "A aparência, o Ollama e os caminhos.",
            Self::About => "O que esta aplicação faz, e o que nunca fará.",
        }
    }

    /// The rail group.
    #[must_use]
    pub fn group(self) -> &'static str {
        match self {
            Self::Overview | Self::Activity => "Geral",
            Self::Documents | Self::Downloads | Self::Process => "Aplicações",
            Self::Ai | Self::Bibliography | Self::Network | Self::System | Self::Tasks => "Ferramentas",
            Self::Log | Self::Settings | Self::About => "Apoio",
        }
    }

    /// The URL-safe name used by `--page` and `last_page`.
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Activity => "activity",
            Self::Documents => "documents",
            Self::Downloads => "downloads",
            Self::Process => "process",
            Self::Ai => "ai",
            Self::Bibliography => "bibliography",
            Self::Network => "network",
            Self::System => "system",
            Self::Tasks => "tasks",
            Self::Log => "log",
            Self::Settings => "settings",
            Self::About => "about",
        }
    }

    /// The mark beside it in the rail.
    #[must_use]
    pub fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Dashboard,
            Self::Activity => Icon::Activity,
            Self::Documents => Icon::Document,
            Self::Downloads => Icon::Download,
            Self::Process => Icon::Document,
            Self::Ai => Icon::Spark,
            Self::Bibliography => Icon::Book,
            Self::Network => Icon::Network,
            Self::System => Icon::Chip,
            Self::Tasks => Icon::Checklist,
            Self::Log => Icon::Rows,
            Self::Settings => Icon::Sliders,
            Self::About => Icon::Info,
        }
    }

    /// Find a page by slug.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|page| page.slug() == slug)
    }
}

/// The rail, as `vn-shell` sees it.
///
/// The shell owns navigation as data: it iterates [`Screen::ALL`], groups by
/// [`Screen::group`], paints [`Screen::icon`] and persists [`Screen::slug`]. The values are
/// the same ones the pages have always used, so a page a person had open still resolves.
impl vn_ui::screen::Screen for Page {
    const ALL: &'static [Self] = PAGES;

    fn slug(self) -> &'static str {
        Page::slug(self)
    }

    fn label(self) -> &'static str {
        Page::label(self)
    }

    fn subtitle(self) -> &'static str {
        Page::subtitle(self)
    }

    fn group(self) -> &'static str {
        Page::group(self)
    }

    fn icon(self) -> Icon {
        Page::icon(self)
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
    /// Open one document in the reader.
    OpenDocument(String),
    /// Show another page of the open document.
    ReaderPage(usize),
    /// Change the reader's zoom, as a percentage between 50 and 300.
    ReaderZoom(u16),
    /// Close the reader and return to the list.
    ReaderClose,
    /// Convert the Markdown files or folders to PDF, in this order.
    ///
    /// One file is one PDF; several files are one PDF, read in the order they appear. A
    /// folder alone keeps its old meaning: every `.md` under it becomes its own PDF.
    ConvertMarkdown {
        /// The files or folders to read, in reading order.
        inputs: Vec<String>,
        /// Page size, type size, margin and link colour.
        options: ConvertOptions,
        /// The folder the PDFs go in; `None` is `output/` beside the executable.
        output: Option<String>,
    },
    /// Close the folder prompt without converting.
    DismissConvertPrompt,
    /// Inspect the media a link points at, without downloading it.
    ProbeMedia(String),
    /// Download the media a link points at.
    DownloadMedia {
        /// The link.
        url: String,
        /// Which HLS variant to take; `None` takes the highest bandwidth.
        variant: Option<usize>,
        /// Open the finished file with the system handler.
        open_after: bool,
    },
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
    /// Choose a model.
    AiSelectModel(String),
    /// Download a model.
    AiPull(String),
    /// Send one chat turn to the model the composer was showing.
    AiChat {
        /// The model the page named, so the runner cannot answer with another one.
        model: String,
        /// What the person wrote.
        message: String,
    },
    /// Stop the turn being written, keeping what arrived.
    AiStop,
    /// Forget the conversation.
    AiReset,
    /// Re-read the bibliography.
    BibStatus,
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
    /// Remember a different folder for the git repositories; empty means `~/dev`.
    SetGitRoot(String),
    /// Run a task that lives in the process.
    RunNative(vnp_core::tasks::NativeTask),
    /// Clone or update every public repository of these GitHub accounts.
    GithubSync(String),
    /// Cancel a job.
    CancelJob(JobId),
    /// Quit.
    Quit,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_a_unique_stable_slug() {
        // The slug is written to `config.toml` and accepted by `--page`; two pages that
        // share one would open the wrong page after a restart.
        for (index, page) in Page::ALL.iter().enumerate() {
            assert!(
                !Page::ALL[..index].iter().any(|other| other.slug() == page.slug()),
                "duplicate slug {}",
                page.slug()
            );
            assert_eq!(Page::from_slug(page.slug()), Some(*page));
        }
    }

    #[test]
    fn the_rail_and_the_keyboard_use_one_order() {
        // `Chrome` iterates `Screen::ALL`; `Page::ALL` is what `--page`, the tests and the
        // badges use. They must be the same list, not two that agree today.
        assert_eq!(Page::ALL, <Page as vn_ui::screen::Screen>::ALL);
    }

    #[test]
    fn the_pages_that_existed_still_resolve() {
        for slug in [
            "overview",
            "activity",
            "documents",
            "downloads",
            "process",
            "ai",
            "bibliography",
            "network",
            "system",
            "tasks",
            "settings",
            "about",
        ] {
            assert!(Page::from_slug(slug).is_some(), "`--page {slug}` must still open");
        }
        assert_eq!(Page::from_slug("log"), Some(Page::Log));
    }
}
