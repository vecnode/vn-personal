//! vn-personal's command line.
//!
//! The same grammar the CLI era used, now a thin shell over `vnp-host`: every command
//! parses, calls the engine and prints. The window is the product; this is the interface
//! for a terminal, a script and a person who knows what they want.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]

use std::path::PathBuf;
use std::process::Command;

use anyhow::Result;
use clap::{Parser, Subcommand};
use vnp_core::apps::AppId;
use vnp_core::output::LogEntry;
use vnp_core::state::BibState;
use vnp_core::system::format_bytes;
use vnp_host::{
    apps, bib, connectivity, dependencies, docker, git, github, net, ollama, paths::Paths, peripherals,
    scripts, store, sys,
};

#[derive(Parser, Debug)]
#[command(name = "vn", version, about = "vn-personal's command line")]
struct Cli {
    /// A configuration file other than the default.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// The repository or distribution folder.
    #[arg(long, global = true, hide = true)]
    repo_root: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<CliCommand>,
}

#[derive(Subcommand, Debug)]
enum CliCommand {
    /// Open the window.
    Gui,
    /// The old terminal dashboard: the window is the interface now.
    Tui,
    /// Build, start and stop the Dockerized applications.
    App(AppArgs),
    /// Docker itself.
    Docker(DockerArgs),
    /// The machine.
    Sys(SysArgs),
    /// The repositories under a folder.
    Git(GitArgs),
    /// The local network.
    Net(NetArgs),
    /// Run one of the allow-listed scripts.
    Run(RunArgs),
    /// Ollama.
    Ai(AiArgs),
    /// The bibliography.
    Bib(BibArgs),
    /// The MCP server.
    Mcp(McpArgs),
    /// The Windows tray agent.
    Tray,
    /// The GitHub backup.
    Github(GithubArgs),
}

#[derive(clap::Args, Debug)]
struct AppArgs {
    #[command(subcommand)]
    command: AppCommand,
}

#[derive(Subcommand, Debug)]
enum AppCommand {
    /// Build or pull, start, wait and open in the browser.
    Open {
        /// See `vn app list`.
        name: String,
        /// Do not open a browser.
        #[arg(long)]
        no_open: bool,
    },
    /// Stop one application's container.
    Stop { name: String },
    /// List the applications.
    List,
}

#[derive(clap::Args, Debug)]
struct DockerArgs {
    #[command(subcommand)]
    command: DockerCommand,
}

#[derive(Subcommand, Debug)]
enum DockerCommand {
    /// Every container docker knows.
    Ps,
    /// Start one container.
    Up { service: String },
    /// Stop one container.
    Down { service: String },
    /// `docker system prune -af`.
    Prune,
    /// Check the daemon and report counts.
    Check,
    /// Stop every running container.
    StopAll,
    /// Remove every container.
    RemoveContainers,
    /// Remove every image.
    RemoveImages,
}

#[derive(clap::Args, Debug)]
struct SysArgs {
    #[command(subcommand)]
    command: Option<SysCommand>,
}

#[derive(Subcommand, Debug)]
enum SysCommand {
    /// Host facts.
    Info,
    /// The programs the window runs, and their versions.
    Deps,
    /// The peripherals this machine has connected.
    Peripherals,
}

#[derive(clap::Args, Debug)]
struct GitArgs {
    #[command(subcommand)]
    command: GitCommand,
}

#[derive(Subcommand, Debug)]
enum GitCommand {
    /// `git pull --ff-only` in every repository.
    Sync {
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// `git status --short --branch` in every repository.
    Status {
        #[arg(long)]
        root: Option<PathBuf>,
    },
}

#[derive(clap::Args, Debug)]
struct NetArgs {
    #[command(subcommand)]
    command: Option<NetCommand>,
}

#[derive(Subcommand, Debug)]
enum NetCommand {
    /// RustScan; no target means the local /24.
    Scan { target: Option<String> },
    /// Is this machine on the internet? Interfaces, name lookup, reachability.
    Check,
}

#[derive(clap::Args, Debug)]
struct GithubArgs {
    #[command(subcommand)]
    command: GithubCommand,
}

#[derive(Subcommand, Debug)]
enum GithubCommand {
    /// The public repositories of an account or organisation (nothing is cloned).
    List { owner: String },
    /// Clone or update every public repository of these accounts.
    Sync {
        owners: Vec<String>,
        /// Where to put them; the Desktop by default.
        #[arg(long)]
        target: Option<PathBuf>,
    },
}

#[derive(clap::Args, Debug)]
struct RunArgs {
    name: String,
}

#[derive(clap::Args, Debug)]
struct AiArgs {
    #[command(subcommand)]
    command: AiCommand,
    /// An Ollama host other than the configured one.
    #[arg(long, global = true)]
    host: Option<String>,
}

#[derive(Subcommand, Debug)]
enum AiCommand {
    /// Is Ollama reachable?
    Status,
    /// Installed models, one per line.
    Models {
        /// Only models that report tool support.
        #[arg(long)]
        tools_only: bool,
    },
    /// Download a model.
    Pull { name: String },
    /// One chat turn.
    Chat {
        message: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        system: Option<String>,
    },
}

#[derive(clap::Args, Debug)]
struct BibArgs {
    #[command(subcommand)]
    command: Option<BibCommand>,
}

#[derive(Subcommand, Debug)]
enum BibCommand {
    /// Report the .bib and the Zotero library.
    Status,
}

#[derive(clap::Args, Debug)]
struct McpArgs {
    #[command(subcommand)]
    command: McpCommand,
}

#[derive(Subcommand, Debug)]
enum McpCommand {
    /// Serve over stdio, or loopback HTTP.
    Serve {
        #[arg(long)]
        http: bool,
        #[arg(long, default_value_t = 7332)]
        port: u16,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::resolve(cli.config.clone(), cli.repo_root.clone());
    let loaded = store::load_or_init(&paths)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);

    match cli.command {
        None => {
            println!("vn-personal {}", env!("CARGO_PKG_VERSION"));
            println!();
            println!("The window is the interface: run `vn gui`.");
            println!("Run `vn --help` for the command line.");
            return Ok(());
        }
        Some(CliCommand::Gui) => {
            return open_window();
        }
        Some(CliCommand::Tui) => {
            println!("The dashboard is now the vn-personal window. Run: vn gui");
            return Ok(());
        }
        Some(CliCommand::App(args)) => match args.command {
            AppCommand::List => {
                for id in AppId::ALL {
                    println!("{:<18} {:<28} {}", id.slug(), id.title(), id.url());
                }
            }
            AppCommand::Open { name, no_open } => {
                let id = app_id(&name)?;
                apps::open(
                    id,
                    &paths,
                    no_open,
                    loaded.config.ui.browser,
                    &cancel,
                    &mut reporter(),
                )?;
            }
            AppCommand::Stop { name } => {
                let id = app_id(&name)?;
                apps::stop(id, &mut reporter())?;
            }
        },
        Some(CliCommand::Docker(args)) => match args.command {
            DockerCommand::Ps => {
                docker::daemon_up()?;
                for row in docker::ps_all()? {
                    println!(
                        "{:<12} {:<32} {:<10} {:<10} {}",
                        row.name, row.image, row.state, row.ports, row.status
                    );
                }
            }
            DockerCommand::Up { service } => {
                vnp_core::docker::validate_service_name(&service).map_err(|error| anyhow::anyhow!(error))?;
                docker::start(&service)?;
            }
            DockerCommand::Down { service } => {
                vnp_core::docker::validate_service_name(&service).map_err(|error| anyhow::anyhow!(error))?;
                docker::stop(&service)?;
            }
            DockerCommand::Prune => docker::prune(&mut |line| println!("{line}"))?,
            DockerCommand::Check => {
                docker::daemon_up()?;
                println!("[DOCKER] [OK] daemon is answering");
                println!("Containers: {}", docker::ps_all()?.len());
                println!("Images: {}", docker::image_count()?);
            }
            DockerCommand::StopAll => docker::stop_all(&mut |line| println!("{line}"))?,
            DockerCommand::RemoveContainers => {
                docker::remove_containers(&mut |line| println!("{line}"))?;
            }
            DockerCommand::RemoveImages => {
                docker::remove_images(&mut |line| println!("{line}"))?;
            }
        },
        Some(CliCommand::Sys(args)) => match args.command.unwrap_or(SysCommand::Info) {
            SysCommand::Info => {
                let facts = sys::facts();
                println!("System Information");
                println!("------------------");
                println!("Host: {}", facts.host);
                println!("OS: {}", facts.os);
                println!("Kernel: {}", facts.kernel);
                println!("CPU Cores: {}", facts.cpu_cores);
                println!("RAM Total: {}", format_bytes(facts.ram_total));
                println!("RAM Used: {}", format_bytes(facts.ram_used));
                println!("Disk Total: {}", format_bytes(facts.disk_total));
                println!("Disk Available: {}", format_bytes(facts.disk_available));
            }
            SysCommand::Deps => {
                let mut missing = Vec::new();
                for dependency in dependencies::check() {
                    println!("{}", dependency.line());
                    if dependency.is_problem() {
                        missing.push(dependency.program);
                    }
                }
                if !missing.is_empty() {
                    anyhow::bail!("em falta: {}", missing.join(", "));
                }
            }
            SysCommand::Peripherals => match peripherals::check() {
                Ok(devices) => {
                    for (kind, names) in vnp_core::peripherals::grouped(&devices) {
                        println!("{:<14} {}", format!("{}:", kind.label()), names.join(", "));
                    }
                }
                Err(error) => println!("[ERROR] {error}"),
            },
        },
        Some(CliCommand::Git(args)) => match args.command {
            GitCommand::Status { root } => {
                let report = git::status(root, &paths.home)?;
                println!("{}", report.root);
                for repo in report.repos {
                    println!(
                        "  {:<48} {:<16} {} alteraÃ§Ã£o(Ãµes)",
                        repo.path, repo.branch, repo.changes
                    );
                    if let Some(problem) = repo.problem {
                        println!("    {problem}");
                    }
                }
            }
            GitCommand::Sync { root } => {
                git::sync(root, &paths.home, &mut reporter())?;
            }
        },
        Some(CliCommand::Net(args)) => match args.command.unwrap_or(NetCommand::Scan { target: None }) {
            NetCommand::Scan { target } => {
                net::scan(target, &mut reporter(), &cancel)?;
            }
            NetCommand::Check => {
                print_connectivity(&connectivity::check());
            }
        },
        Some(CliCommand::Run(args)) => {
            scripts::run(&args.name, &paths, &cancel, &mut reporter())?;
        }
        Some(CliCommand::Ai(args)) => {
            let host = args.host.unwrap_or_else(|| loaded.config.ollama.host.clone());
            let client = ollama::Client::from_url(&host, loaded.config.ollama.allow_remote)?;
            match args.command {
                AiCommand::Status => match client.status()? {
                    vnp_core::state::AiStatus::Ready { models, .. } => {
                        println!(
                            "[OK] Ollama is reachable at {host} ({} model(s) installed).",
                            models.len()
                        );
                    }
                    vnp_core::state::AiStatus::Off { reason } => {
                        println!("[ERROR] {reason}");
                    }
                    vnp_core::state::AiStatus::Unknown => {}
                },
                AiCommand::Models { tools_only } => {
                    for model in client.models()? {
                        if tools_only && !model.tools {
                            continue;
                        }
                        println!("{}", model.name);
                    }
                }
                AiCommand::Pull { name } => {
                    client.pull(&name, &mut |line| println!("[INFO] {line}"))?;
                    println!("[OK] Model '{name}' downloaded.");
                }
                AiCommand::Chat {
                    message,
                    model,
                    system,
                } => {
                    let model = model.unwrap_or_else(|| loaded.config.ollama.model.clone());
                    let system = system.or_else(|| loaded.config.prompts.system.clone());
                    let reply = client.chat(&model, system.as_deref(), &[], &message)?;
                    println!("{model}: {reply}");
                }
            }
        }
        Some(CliCommand::Bib(args)) => match args.command.unwrap_or(BibCommand::Status) {
            BibCommand::Status => match bib::status(&loaded.config, &paths) {
                BibState::Ready(report) => {
                    println!("File:       {}", report.path.unwrap_or_default());
                    println!("Entries:    {}", report.entries);
                    println!("Citekeys:   {}", report.citekeys);
                    println!("{}", report.note);
                }
                BibState::NoLibrary(reason) => println!("{reason}"),
                BibState::Unknown => {}
            },
        },
        Some(CliCommand::Mcp(args)) => match args.command {
            McpCommand::Serve { http, port } => {
                if http {
                    println!(
                        "[INFO] The loopback MCP server at 127.0.0.1:{port} arrives with the window's engine release."
                    );
                } else {
                    println!("[INFO] The stdio MCP server arrives with the window's engine release.");
                }
                println!("[INFO] The tool contract is listed in the window's MCP page.");
            }
        },
        Some(CliCommand::Github(args)) => match args.command {
            GithubCommand::List { owner } => {
                for repository in github::repositories(&owner)? {
                    println!("{:<40} {}", repository.name, repository.clone_url);
                }
            }
            GithubCommand::Sync { owners, target } => {
                let target =
                    target.unwrap_or_else(|| paths.desktop.join(format!("git-backup-{}", store::now_unix())));
                let summary = github::sync(&owners, &target, &cancel, &mut reporter())?;
                println!(
                    "[OK] {} clonado(s), {} actualizado(s), {} falha(s) em {}",
                    summary.cloned,
                    summary.pulled,
                    summary.failed,
                    target.display()
                );
            }
        },
        Some(CliCommand::Tray) => {
            println!("[INFO] The tray arrives with the window's distribution build.");
        }
    }
    Ok(())
}

fn app_id(name: &str) -> Result<AppId> {
    AppId::from_slug(name).ok_or_else(|| {
        anyhow::anyhow!(
            "unknown app '{name}'. Available: {}",
            AppId::ALL
                .iter()
                .map(|id| id.slug())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

fn reporter() -> impl FnMut(LogEntry) {
    |entry: LogEntry| println!("{}", entry.text())
}

/// Print the connectivity check in the shape a person reads.
fn print_connectivity(report: &vnp_core::net::Connectivity) {
    use vnp_core::net::Verdict;
    let verdict = report.verdict();
    println!("[Internet Connection Check]");
    println!();
    println!(
        "  ==> {}",
        match verdict {
            Verdict::Online => "YES - you are connected to the internet.",
            Verdict::DnsOnly => {
                "PARTIAL - names resolve, but the internet is not reachable (firewall or route)."
            }
            Verdict::ReachOnly => {
                "PARTIAL - the internet is reachable, but names do not resolve (DNS)."
            }
            Verdict::Offline => "NO - you are not connected to the internet.",
        }
    );
    println!();
    println!("  What was checked:");
    println!("    - Network connection : {}", adapters_sentence(report));
    println!("    - Reach the internet : {}", reach_sentence(report));
    println!("    - Look up websites   : {}", dns_sentence(report));
    println!();
    println!("  Data used since the system started (all adapters combined):");
    println!("    - Downloaded : {}", format_bytes(report.received));
    println!("    - Uploaded   : {}", format_bytes(report.transmitted));
    println!();
}

fn adapters_sentence(report: &vnp_core::net::Connectivity) -> String {
    let up: Vec<String> = report
        .adapters
        .iter()
        .filter_map(|adapter| {
            adapter
                .address
                .as_ref()
                .map(|address| format!("{} ({address})", adapter.name))
        })
        .collect();
    if up.is_empty() {
        "No active network adapter found".to_owned()
    } else {
        format!("Active ({})", up.join(", "))
    }
}

fn reach_sentence(report: &vnp_core::net::Connectivity) -> String {
    match report.probes.iter().find(|probe| probe.ok) {
        Some(probe) => format!("Yes ({} answered in {} ms)", probe.target, probe.milliseconds),
        None => {
            let tried: Vec<&str> = report.probes.iter().map(|probe| probe.target.as_str()).collect();
            format!("No (nothing answered on {})", tried.join(", "))
        }
    }
}

fn dns_sentence(report: &vnp_core::net::Connectivity) -> String {
    match &report.dns {
        Some(answer) => format!(
            "Yes ({} resolved to {} address(es) in {} ms)",
            answer.host,
            answer.addresses.len(),
            answer.milliseconds
        ),
        None => "No (no name resolved)".to_owned(),
    }
}

fn open_window() -> Result<()> {
    let current = std::env::current_exe()?;
    let sibling = current.with_file_name(if cfg!(windows) {
        "vn-personal.exe"
    } else {
        "vn-personal"
    });
    if sibling.exists() {
        Command::new(sibling).spawn()?;
        return Ok(());
    }
    anyhow::bail!("vn-personal was not found beside this binary; build it with `cargo build -p vn-personal`")
}
