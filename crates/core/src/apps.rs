//! The six Dockerized applications, described once as data.
//!
//! Adding an app is adding one arm to [`plan`] and one row to [`AppId::ALL`]. The security
//! posture is applied by [`run_args`], so no caller can forget it.

use std::path::PathBuf;

/// The applications the Open page knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppId {
    /// The mdBook documentation portal.
    Docs,
    /// The self-hosted PDF toolkit.
    BentoPdf,
    /// The PDF library portal.
    Library,
    /// The yt-dlp downloader.
    MediaDownloader,
    /// The PDF processing suite.
    DocProcessor,
    /// The LibreTranslate server.
    Translator,
}

impl AppId {
    /// Every application, in the order the page draws them.
    pub const ALL: [Self; 6] = [
        Self::Library,
        Self::MediaDownloader,
        Self::DocProcessor,
        Self::BentoPdf,
        Self::Translator,
        Self::Docs,
    ];

    /// The name used on the command line.
    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::BentoPdf => "bentopdf",
            Self::Library => "library",
            Self::MediaDownloader => "media-downloader",
            Self::DocProcessor => "doc-processor",
            Self::Translator => "translator",
        }
    }

    /// The name the page shows.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Docs => "Docs",
            Self::BentoPdf => "BentoPDF",
            Self::Library => "Library",
            Self::MediaDownloader => "Media downloader",
            Self::DocProcessor => "Doc processor",
            Self::Translator => "Translator",
        }
    }

    /// One sentence on what it is for.
    #[must_use]
    pub fn summary(self) -> &'static str {
        match self {
            Self::Docs => "The repository's mdBook, served locally.",
            Self::BentoPdf => "A self-hosted PDF toolkit: merge, split, sign, redact.",
            Self::Library => "Browse, tag and open the PDFs in library/.",
            Self::MediaDownloader => "Paste a link; the file lands on the Desktop as MP3, WAV or MP4.",
            Self::DocProcessor => "OCR and PDF processing with a small local API.",
            Self::Translator => "LibreTranslate, offline after its first model download.",
        }
    }

    /// Find an application by its command-line name.
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|app| app.slug() == slug)
    }

    /// The container name, without building a whole plan.
    #[must_use]
    pub fn container_name(self) -> &'static str {
        match self {
            Self::Docs => "vn-personal-docs",
            Self::BentoPdf => "bentopdf",
            Self::Library => "library",
            Self::MediaDownloader => "media-downloader",
            Self::DocProcessor => "vn-personal-doc-processor",
            Self::Translator => "translator",
        }
    }

    /// The host port the browser opens.
    #[must_use]
    pub fn port(self) -> u16 {
        match self {
            Self::Docs => 3000,
            Self::BentoPdf => 8080,
            Self::Library => 8090,
            Self::MediaDownloader => 8095,
            Self::DocProcessor => 8085,
            Self::Translator => 5000,
        }
    }

    /// The URL the browser opens.
    #[must_use]
    pub fn url(self) -> String {
        format!("http://localhost:{}", self.port())
    }

    /// Whether the image is built here rather than pulled.
    #[must_use]
    pub fn builds_locally(self) -> bool {
        matches!(
            self,
            Self::Docs | Self::Library | Self::MediaDownloader | Self::DocProcessor
        )
    }

    /// Whether a second open rebuilds the container.
    #[must_use]
    pub fn recreates(self) -> bool {
        matches!(
            self,
            Self::Docs | Self::Library | Self::MediaDownloader | Self::DocProcessor
        )
    }
}

/// The folders a plan is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// The repository or distribution folder.
    pub repo: PathBuf,
    /// The user's home folder.
    pub home: PathBuf,
}

impl Roots {
    /// Build the roots, deriving the Desktop from the home folder.
    #[must_use]
    pub fn new(repo: PathBuf, home: PathBuf) -> Self {
        Self { repo, home }
    }

    /// The Desktop folder.
    #[must_use]
    pub fn desktop(&self) -> PathBuf {
        self.home.join("Desktop")
    }
}

/// How an app's container is treated when it is opened again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    /// Rebuild (or re-pull) and replace the container every time.
    Recreate {
        /// Pass `--rm` so a stopped container removes itself.
        rm_on_exit: bool,
    },
    /// Reuse a running container, start a clean stopped one, run otherwise.
    Reuse,
}

/// A locally built image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    /// The build context.
    pub context: PathBuf,
    /// An explicit Dockerfile, when it is not `<context>/Dockerfile`.
    pub dockerfile: Option<PathBuf>,
}

/// Everything needed to start one application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPlan {
    /// Which application.
    pub id: AppId,
    /// The container name.
    pub container: String,
    /// The image reference.
    pub image: String,
    /// A local build, or `None` to pull.
    pub build: Option<Build>,
    /// How a second open behaves.
    pub lifecycle: Lifecycle,
    /// Apply the capability drop, no-new-privileges and a pid limit.
    pub harden: bool,
    /// The pid limit, when hardened.
    pub pids_limit: Option<u32>,
    /// Run as the invoking user on Linux, so bind mounts stay user-owned.
    pub linux_user: bool,
    /// Host and container ports; every host port is published on loopback.
    pub ports: Vec<(u16, u16)>,
    /// Environment variables.
    pub env: Vec<(String, String)>,
    /// Host folder and container path.
    pub mounts: Vec<(PathBuf, String)>,
    /// The port readiness is probed on.
    pub wait_port: u16,
    /// How many 1.5-second attempts readiness gets.
    pub wait_tries: u32,
    /// The URL the browser opens.
    pub open_url: String,
    /// A note the page shows.
    pub info: &'static str,
}

impl AppPlan {
    /// The first published host port.
    #[must_use]
    pub fn host_port(&self) -> u16 {
        self.ports.first().map_or(self.wait_port, |(host, _)| *host)
    }
}

/// Build the plan for one application.
#[must_use]
pub fn plan(id: AppId, roots: &Roots) -> AppPlan {
    let desktop = roots.desktop();
    match id {
        AppId::Docs => AppPlan {
            id,
            container: "vn-personal-docs".to_owned(),
            image: "vn-personal-docs:latest".to_owned(),
            build: Some(Build {
                context: roots.repo.join("docs"),
                dockerfile: Some(roots.repo.join("docs").join("Dockerfile")),
            }),
            lifecycle: Lifecycle::Recreate { rm_on_exit: false },
            harden: true,
            pids_limit: Some(512),
            linux_user: false,
            ports: vec![(3000, 3000)],
            env: Vec::new(),
            mounts: Vec::new(),
            wait_port: 3000,
            wait_tries: 20,
            open_url: "http://localhost:3000".to_owned(),
            info: "Built from docs/ on every open, so edits to the book are picked up.",
        },
        AppId::BentoPdf => AppPlan {
            id,
            container: "bentopdf".to_owned(),
            image: "ghcr.io/alam00000/bentopdf-simple:latest".to_owned(),
            build: None,
            lifecycle: Lifecycle::Reuse,
            harden: false,
            pids_limit: None,
            linux_user: false,
            ports: vec![(8080, 8080)],
            env: Vec::new(),
            mounts: Vec::new(),
            wait_port: 8080,
            wait_tries: 40,
            open_url: "http://localhost:8080".to_owned(),
            info: "The self-hosted AGPL-3.0 build, not the commercial one.",
        },
        AppId::Library => AppPlan {
            id,
            container: "library".to_owned(),
            image: "vn-personal-library:latest".to_owned(),
            build: Some(Build {
                context: roots.repo.join("docker").join("library-portal"),
                dockerfile: None,
            }),
            lifecycle: Lifecycle::Recreate { rm_on_exit: false },
            harden: true,
            pids_limit: Some(512),
            linux_user: true,
            ports: vec![(8090, 8090)],
            env: Vec::new(),
            mounts: vec![(roots.repo.join("library"), "/library".to_owned())],
            wait_port: 8090,
            wait_tries: 20,
            open_url: "http://localhost:8090".to_owned(),
            info: "No PDFs enter the image; state lives in library/.portal/.",
        },
        AppId::MediaDownloader => AppPlan {
            id,
            container: "media-downloader".to_owned(),
            image: "vn-personal-media-downloader:latest".to_owned(),
            build: Some(Build {
                context: roots.repo.join("docker").join("media-downloader"),
                dockerfile: None,
            }),
            lifecycle: Lifecycle::Recreate { rm_on_exit: false },
            harden: true,
            pids_limit: Some(512),
            linux_user: true,
            ports: vec![(8095, 8095)],
            env: vec![("OUTPUT_LABEL".to_owned(), "Desktop".to_owned())],
            mounts: vec![(desktop, "/output".to_owned())],
            wait_port: 8095,
            wait_tries: 20,
            open_url: "http://localhost:8095".to_owned(),
            info: "Downloads are saved to your Desktop.",
        },
        AppId::DocProcessor => AppPlan {
            id,
            container: "vn-personal-doc-processor".to_owned(),
            image: "vn-personal-doc-processor:latest".to_owned(),
            build: Some(Build {
                context: roots.repo.clone(),
                dockerfile: Some(
                    roots
                        .repo
                        .join("docker")
                        .join("media-processor")
                        .join("Dockerfile"),
                ),
            }),
            lifecycle: Lifecycle::Recreate { rm_on_exit: true },
            harden: true,
            pids_limit: Some(512),
            linux_user: true,
            ports: vec![(8085, 8085), (8086, 8086)],
            env: vec![("HOST_DESKTOP_DIR".to_owned(), "/host/Desktop".to_owned())],
            mounts: vec![(desktop, "/host/Desktop".to_owned())],
            wait_port: 8086,
            wait_tries: 20,
            open_url: "http://localhost:8085".to_owned(),
            info: "API on 8086; PDF output goes to your Desktop.",
        },
        AppId::Translator => AppPlan {
            id,
            container: "translator".to_owned(),
            image: "libretranslate/libretranslate:latest".to_owned(),
            build: None,
            lifecycle: Lifecycle::Reuse,
            harden: false,
            pids_limit: None,
            linux_user: false,
            ports: vec![(5000, 5000)],
            env: Vec::new(),
            mounts: Vec::new(),
            wait_port: 5000,
            wait_tries: 400,
            open_url: "http://localhost:5000".to_owned(),
            info: "First run downloads every language's model (~9-10 GB, 5-10 minutes); the container is reused after that.",
        },
    }
}

/// The `docker build` argv for a locally built app, if it has one.
#[must_use]
pub fn build_args(plan: &AppPlan) -> Option<Vec<String>> {
    let build = plan.build.as_ref()?;
    let mut args = vec!["build".to_owned(), "-t".to_owned(), plan.image.clone()];
    if let Some(dockerfile) = &build.dockerfile {
        args.push("-f".to_owned());
        args.push(dockerfile.display().to_string());
    }
    args.push(build.context.display().to_string());
    Some(args)
}

/// The `docker run` argv for a plan.
///
/// `linux_user` is the `(uid, gid)` a Linux host passes for plans that ask for it; on
/// Windows it is `None`, and the flag is not written.
#[must_use]
pub fn run_args(plan: &AppPlan, linux_user: Option<(u32, u32)>) -> Vec<String> {
    let mut args = vec!["run".to_owned(), "-d".to_owned()];
    if let Lifecycle::Recreate { rm_on_exit } = plan.lifecycle
        && rm_on_exit
    {
        args.push("--rm".to_owned());
    }
    args.push("--name".to_owned());
    args.push(plan.container.clone());

    if plan.harden {
        args.push("--cap-drop".to_owned());
        args.push("ALL".to_owned());
        args.push("--security-opt".to_owned());
        args.push("no-new-privileges".to_owned());
        if let Some(limit) = plan.pids_limit {
            args.push("--pids-limit".to_owned());
            args.push(limit.to_string());
        }
    }
    if plan.linux_user
        && let Some((uid, gid)) = linux_user
    {
        args.push("--user".to_owned());
        args.push(format!("{uid}:{gid}"));
    }
    for (host, container) in &plan.ports {
        args.push("-p".to_owned());
        args.push(format!("127.0.0.1:{host}:{container}"));
    }
    for (key, value) in &plan.env {
        args.push("-e".to_owned());
        args.push(format!("{key}={value}"));
    }
    for (host, container) in &plan.mounts {
        args.push("-v".to_owned());
        args.push(format!("{}:{container}", host.display()));
    }
    args.push(plan.image.clone());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Roots {
        Roots::new(PathBuf::from("C:\\repo"), PathBuf::from("C:\\Users\\me"))
    }

    #[test]
    fn the_library_is_hardened_and_loopback_only() {
        let plan = plan(AppId::Library, &roots());
        let args = run_args(&plan, Some((1000, 1000)));
        for wanted in [
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--pids-limit",
            "127.0.0.1:8090:8090",
            "C:\\repo\\library:/library",
            "--user",
            "1000:1000",
        ] {
            assert!(args.iter().any(|argument| argument == wanted), "missing {wanted}");
        }
    }

    #[test]
    fn a_pulled_vendor_image_is_not_hardened() {
        let plan = plan(AppId::BentoPdf, &roots());
        let args = run_args(&plan, None);
        assert!(!args.iter().any(|argument| argument == "--cap-drop"));
    }

    #[test]
    fn the_doc_processor_build_uses_its_own_dockerfile() {
        let plan = plan(AppId::DocProcessor, &roots());
        let args = build_args(&plan).unwrap();
        assert!(args.iter().any(|argument| argument == "-f"));
        assert!(args.iter().any(|argument| argument.ends_with("Dockerfile")));
    }

    #[test]
    fn every_app_has_a_unique_container_and_slug() {
        let mut containers = std::collections::BTreeSet::new();
        let mut slugs = std::collections::BTreeSet::new();
        for id in AppId::ALL {
            let plan = plan(id, &roots());
            assert!(containers.insert(plan.container.clone()));
            assert!(slugs.insert(id.slug()));
        }
    }
}
