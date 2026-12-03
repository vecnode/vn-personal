//! The facts the interface draws, and the few states a job can be in.
//!
//! These are plain data: `vnp-host` produces them, `vnp-ui` lays them out, and neither
//! has to know how the other works.

use crate::apps::AppId;
use crate::docker::ContainerRow;

/// A value that may not have been fetched yet.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Load<T> {
    /// Nothing has been asked yet.
    #[default]
    Unknown,
    /// A request is in flight.
    Loading,
    /// The answer.
    Ready(T),
    /// The request failed, with a sentence a person can act on.
    Failed(String),
}

impl<T> Load<T> {
    /// The value, when there is one.
    #[must_use]
    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    /// The failure, when there is one.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        match self {
            Self::Failed(reason) => Some(reason),
            _ => None,
        }
    }
}

/// How an application's container currently stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRunState {
    /// Docker has not been asked yet.
    Unknown,
    /// No container with that name.
    Absent,
    /// The container exists but is not running.
    Stopped,
    /// The container is running.
    Running,
    /// The container is running and its port answered.
    Ready,
    /// A build or a start is in progress.
    Building,
}

impl AppRunState {
    /// The word the page shows.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Absent => "not created",
            Self::Stopped => "stopped",
            Self::Running => "running",
            Self::Ready => "ready",
            Self::Building => "working",
        }
    }

    /// Whether Open should be offered.
    #[must_use]
    pub fn can_open(self) -> bool {
        !matches!(self, Self::Building)
    }
}

/// One application card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppCard {
    /// Which application.
    pub id: AppId,
    /// Its state.
    pub state: AppRunState,
    /// A sentence that explains the state, when it needs one.
    pub detail: Option<String>,
}

/// Docker, as the page needs it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DockerState {
    /// Not asked yet.
    #[default]
    Unknown,
    /// The daemon is not answering.
    Down {
        /// Why, and what to do.
        reason: String,
    },
    /// Docker is running, but this process may not open its named pipe.
    Denied {
        /// Why, and what to do.
        reason: String,
    },
    /// The daemon answered.
    Up {
        /// Every container docker knows.
        containers: Vec<ContainerRow>,
        /// The image count.
        images: usize,
        /// `docker system df`, as docker prints it.
        disk: Option<String>,
    },
}

impl DockerState {
    /// Whether the daemon is answering.
    #[must_use]
    pub fn is_up(&self) -> bool {
        matches!(self, Self::Up { .. })
    }

    /// The running containers.
    #[must_use]
    pub fn running(&self) -> usize {
        match self {
            Self::Up { containers, .. } => containers.iter().filter(|row| row.is_running()).count(),
            _ => 0,
        }
    }
}

/// The machine's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysFacts {
    /// The host name.
    pub host: String,
    /// The operating system and its version.
    pub os: String,
    /// The kernel version.
    pub kernel: String,
    /// Logical CPU cores.
    pub cpu_cores: usize,
    /// Total memory, in bytes.
    pub ram_total: u64,
    /// Used memory, in bytes.
    pub ram_used: u64,
    /// Total disk space, in bytes.
    pub disk_total: u64,
    /// Available disk space, in bytes.
    pub disk_available: u64,
}

/// A git repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRepo {
    /// The folder.
    pub path: String,
    /// The branch, when git reported one.
    pub branch: String,
    /// The number of changed paths.
    pub changes: usize,
    /// A failure for this repository alone.
    pub problem: Option<String>,
}

/// The repositories found under one root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GitReport {
    /// The folder that was searched.
    pub root: String,
    /// The repositories.
    pub repos: Vec<GitRepo>,
}

/// An installed Ollama model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    /// The tag.
    pub name: String,
    /// Whether it reports the tools capability.
    pub tools: bool,
}

/// The Ollama endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AiStatus {
    /// Not asked.
    #[default]
    Unknown,
    /// The host is not answering.
    Off {
        /// Why.
        reason: String,
    },
    /// The host answered.
    Ready {
        /// The url it answered at.
        host: String,
        /// The installed models.
        models: Vec<ModelInfo>,
    },
}

impl AiStatus {
    /// Whether Ollama answered.
    #[must_use]
    pub fn is_up(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }
}

/// Who wrote a chat turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    /// The person.
    User,
    /// The model.
    Assistant,
    /// The system prompt, when shown.
    System,
}

/// One chat turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatTurn {
    /// Who wrote it.
    pub role: ChatRole,
    /// The text.
    pub text: String,
    /// Tool activity that belongs to this turn.
    pub tools: Vec<String>,
    /// When it arrived.
    pub at: String,
}

/// The bibliography's last report.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BibReport {
    /// Items read from Zotero.
    pub items: usize,
    /// Entries in the file.
    pub entries: usize,
    /// Pinned citation keys.
    pub citekeys: usize,
    /// Where the `.bib` is.
    pub path: Option<String>,
    /// What changed in the last sync.
    pub note: String,
}

/// The bibliography's state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BibState {
    /// Not asked.
    #[default]
    Unknown,
    /// No Zotero database was found.
    NoLibrary(String),
    /// A report.
    Ready(BibReport),
}

/// One document in `library/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryDoc {
    /// The path relative to `library/`.
    pub rel: String,
    /// The title, from the sidecar or the filename.
    pub title: String,
    /// The author, when known.
    pub author: String,
    /// The year, when known.
    pub year: String,
    /// The size in bytes.
    pub size: u64,
    /// The tags.
    pub tags: Vec<String>,
    /// The folder relative to `library/`.
    pub folder: String,
}

/// The library's state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryState {
    /// The documents.
    pub docs: Vec<LibraryDoc>,
    /// The folder the library lives in.
    pub folder: Option<String>,
    /// Why the folder could not be read.
    pub problem: Option<String>,
}

/// One downloaded file on the Desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadFile {
    /// The file name.
    pub name: String,
    /// The size in bytes.
    pub size: u64,
    /// The modified time, as an ISO string.
    pub modified: String,
    /// The extension, lowercase.
    pub extension: String,
}

/// The Desktop downloads the downloader writes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DownloadsState {
    /// The files newest first.
    pub files: Vec<DownloadFile>,
    /// The folder.
    pub folder: Option<String>,
    /// Why it could not be read.
    pub problem: Option<String>,
}

/// One MCP tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McpTool {
    /// The wire name.
    pub name: &'static str,
    /// What it does.
    pub description: &'static str,
    /// Whether it needs approval.
    pub approval: bool,
}

/// A pending approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// The id the decision refers to.
    pub id: u64,
    /// The tool.
    pub tool: String,
    /// The arguments, in a sentence.
    pub description: String,
}

/// The MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpState {
    /// Whether the window starts it.
    pub enabled: bool,
    /// Whether it is listening.
    pub running: bool,
    /// The loopback port.
    pub port: u16,
    /// The tools it exposes.
    pub tools: Vec<McpTool>,
    /// The approvals waiting for an answer.
    pub approvals: Vec<Approval>,
}

/// A background job's identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(pub u64);

/// How a job ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobOutcome {
    /// It succeeded.
    Ok,
    /// It failed with a sentence.
    Failed(String),
    /// A person cancelled it.
    Cancelled,
}

/// A job as the page lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRow {
    /// The id.
    pub id: JobId,
    /// What it is doing.
    pub label: String,
    /// When it started.
    pub started: String,
    /// Its outcome, or `None` while it runs.
    pub outcome: Option<JobOutcome>,
}

impl JobRow {
    /// Whether the job is still running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.outcome.is_none()
    }
}

/// A status message that goes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeTone {
    /// It worked.
    Ok,
    /// It did not.
    Danger,
    /// Neither.
    Info,
}

/// A sentence the window shows about the last thing that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// The sentence.
    pub text: String,
    /// How to colour it.
    pub tone: NoticeTone,
}
