//! Opening and stopping the Dockerized applications.
//!
//! The plan comes from `vnp-core`; this module only carries it out, in the order a person
//! can follow: check the daemon, build if needed, start or reuse, wait for the port, open
//! the browser.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, bail};
use vnp_core::apps::{self, AppId, AppPlan, Lifecycle, Roots};
use vnp_core::output::LogEntry;
use vnp_core::settings::BrowserPreference;

use crate::paths::Paths;
use crate::{browser, docker, runner};

/// A reporter of progress lines.
pub type Report<'a> = &'a mut dyn FnMut(LogEntry);

fn info(report: Report<'_>, text: &str) {
    report(LogEntry::Info(text.to_owned()));
}

fn docker_line(report: Report<'_>, text: &str) {
    report(LogEntry::Info(format!("[DOCKER] {text}")));
}

/// The roots a plan is built from.
fn roots(paths: &Paths) -> anyhow::Result<Roots> {
    Ok(Roots::new(paths.require_repo()?, paths.home.clone()))
}

/// Open one application.
///
/// # Errors
///
/// Docker is missing or down, a build fails, the container exits during startup, or the
/// application does not become ready in time.
pub fn open(
    id: AppId,
    paths: &Paths,
    no_open: bool,
    browser_preference: BrowserPreference,
    cancel: &AtomicBool,
    report: Report<'_>,
) -> anyhow::Result<()> {
    let roots = roots(paths)?;
    let plan = apps::plan(id, &roots);

    docker::daemon_up().inspect_err(|error| {
        report(LogEntry::Error(error.to_string()));
    })?;
    docker_line(report, "Docker daemon is running.");

    for (host_path, _) in &plan.mounts {
        fs::create_dir_all(host_path).with_context(|| format!("could not create {}", host_path.display()))?;
    }

    if let Some(args) = apps::build_args(&plan) {
        docker_line(report, &format!("Building image '{}'...", plan.image));
        let outcome = runner::run_streaming("docker", &args, None, &[], cancel, report);
        if outcome != vnp_core::state::JobOutcome::Ok {
            bail!("the image build did not finish");
        }
        docker_line(report, "Image built.");
    }

    match plan.lifecycle {
        Lifecycle::Recreate { .. } => {
            let _ = docker::remove_container(&plan.container);
            run_container(&plan, report)?;
            docker_line(report, &format!("Container started: {}", plan.container));
        }
        Lifecycle::Reuse => {
            let rows = docker::ps_all()?;
            let state = rows.iter().find(|row| row.name == plan.container);
            match state {
                Some(row) if row.is_running() => {
                    docker_line(
                        report,
                        &format!("Container '{}' is already running.", plan.container),
                    );
                }
                Some(row) if docker::exit_code(&plan.container).unwrap_or(1) == 0 => {
                    let _ = row;
                    docker_line(
                        report,
                        &format!("Starting existing container '{}'...", plan.container),
                    );
                    docker::start(&plan.container)?;
                }
                Some(_) => {
                    docker_line(
                        report,
                        &format!(
                            "Container '{}' previously exited badly; recreating it...",
                            plan.container
                        ),
                    );
                    let _ = docker::remove_container(&plan.container);
                    run_container(&plan, report)?;
                }
                None => {
                    docker_line(
                        report,
                        &format!("Running image '{}'; the first run may pull it.", plan.image),
                    );
                    run_container(&plan, report)?;
                }
            }
        }
    }

    docker_line(report, &format!("Waiting for {} ...", plan.open_url));
    if wait_ready(&plan, cancel, report)? {
        docker_line(report, &format!("{} is ready.", id.title()));
    } else {
        docker_line(
            report,
            &format!("{} did not answer yet; the browser opens anyway.", id.title()),
        );
    }

    if no_open {
        docker_line(report, "--no-open set; not launching a browser.");
    } else {
        browser::open_url(&plan.open_url, browser_preference).map_err(|error| {
            report(LogEntry::Error(format!("could not open a browser: {error}")));
            error
        })?;
    }

    report(LogEntry::Info(String::new()));
    docker_line(report, &format!("Open:  {}", plan.open_url));
    docker_line(report, plan.info);
    docker_line(
        report,
        &format!(
            "Stop:  vn app stop {}   (or: docker stop {})",
            id.slug(),
            plan.container
        ),
    );
    docker_line(report, &format!("Logs:  docker logs -f {}", plan.container));
    Ok(())
}

/// Stop one application's container, if it exists.
///
/// # Errors
///
/// Docker refuses, or the daemon is not answering.
pub fn stop(id: AppId, report: Report<'_>) -> anyhow::Result<()> {
    docker::daemon_up()?;
    let rows = docker::ps_all()?;
    if !docker::app_exists(id, &rows) {
        docker_line(
            report,
            &format!("No '{}' container exists. Nothing to stop.", id.container_name()),
        );
        return Ok(());
    }
    docker_line(report, &format!("Stopping '{}'...", id.container_name()));
    docker::stop(id.container_name())?;
    docker_line(report, &format!("Stopped '{}'.", id.container_name()));
    Ok(())
}

/// Restart one application: stop it, then open it again.
///
/// # Errors
///
/// The stop or the open fails.
pub fn restart(
    id: AppId,
    paths: &Paths,
    no_open: bool,
    browser_preference: BrowserPreference,
    cancel: &AtomicBool,
    report: Report<'_>,
) -> anyhow::Result<()> {
    stop(id, report)?;
    open(id, paths, no_open, browser_preference, cancel, report)
}

/// Build the cards the Applications page draws from a container list.
#[must_use]
pub fn cards(rows: Option<&[vnp_core::docker::ContainerRow]>) -> Vec<vnp_core::state::AppCard> {
    AppId::ALL
        .into_iter()
        .map(|id| {
            let state = match rows {
                None => vnp_core::state::AppRunState::Unknown,
                Some(rows) => {
                    if docker::app_running(id, rows) {
                        vnp_core::state::AppRunState::Running
                    } else if docker::app_exists(id, rows) {
                        vnp_core::state::AppRunState::Stopped
                    } else {
                        vnp_core::state::AppRunState::Absent
                    }
                }
            };
            vnp_core::state::AppCard {
                id,
                state,
                detail: None,
            }
        })
        .collect()
}

fn run_container(plan: &AppPlan, report: Report<'_>) -> anyhow::Result<()> {
    let linux_user = linux_user(plan);
    let args = apps::run_args(plan, linux_user);
    info(report, &format!("[DOCKER] {}", args.join(" ")));
    runner::capture("docker", &args).with_context(|| format!("docker run failed for {}", plan.container))?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn linux_user(plan: &AppPlan) -> Option<(u32, u32)> {
    plan.linux_user.then(|| {
        let read = |field: &str| {
            fs::read_to_string("/proc/self/status")
                .ok()
                .and_then(|text| {
                    text.lines()
                        .find(|line| line.starts_with(field))
                        .and_then(|line| line.split_whitespace().nth(1))
                        .and_then(|value| value.parse().ok())
                })
                .unwrap_or(1000)
        };
        (read("Uid:"), read("Gid:"))
    })
}

#[cfg(not(target_os = "linux"))]
fn linux_user(_plan: &AppPlan) -> Option<(u32, u32)> {
    None
}

fn wait_ready(plan: &AppPlan, cancel: &AtomicBool, report: Report<'_>) -> anyhow::Result<bool> {
    for _ in 0..plan.wait_tries {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled while waiting for the application");
        }
        let rows = docker::ps_all()?;
        let running = rows
            .iter()
            .any(|row| row.name == plan.container && row.is_running());
        if !running {
            let logs = docker::logs_tail(&plan.container, 15).unwrap_or_default();
            bail!(
                "container '{}' exited during startup. Last log lines:\n{}",
                plan.container,
                logs.trim()
            );
        }
        if http_probe(plan.wait_port) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    let _ = report;
    Ok(false)
}

/// A minimal HTTP GET: ready only when the server answers with an HTTP status line.
#[must_use]
pub fn http_probe(port: u16) -> bool {
    let address = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(2)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if stream
        .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buffer = [0u8; 5];
    matches!(stream.read_exact(&mut buffer), Ok(())) && &buffer == b"HTTP/"
}

/// Start Docker Desktop where this platform has one, or say the command.
///
/// Both install shapes are tried: the machine-wide one under `Program Files`, and the
/// per-user one Docker Desktop offers under `%LOCALAPPDATA%`, which is not where the
/// machine-wide path points.
///
/// # Errors
///
/// No Docker installation was found, or it could not be started.
pub fn start_docker() -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        for candidate in docker_desktop_candidates() {
            if candidate.exists() {
                runner::spawn_detached(&candidate.display().to_string(), &[])?;
                return Ok(
                    "O Docker Desktop está a iniciar. O motor pode levar um minuto a responder.".to_owned(),
                );
            }
        }
        bail!(
            "Não encontrei o Docker Desktop nas pastas habituais. Instala-o a partir de \
             https://www.docker.com/products/docker-desktop/ ou inicia-o pelo menu Iniciar."
        )
    }
    #[cfg(target_os = "linux")]
    {
        match runner::capture(
            "systemctl",
            &["--user".to_owned(), "start".to_owned(), "docker".to_owned()],
        ) {
            Ok(_) => Ok("O Docker está a iniciar.".to_owned()),
            Err(_) => Ok("Inicia o daemon com: sudo systemctl start docker".to_owned()),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        bail!("starting Docker is not supported on this platform; start it yourself")
    }
}

/// The folders Docker Desktop installs itself into on Windows.
#[cfg(target_os = "windows")]
fn docker_desktop_candidates() -> Vec<std::path::PathBuf> {
    let executable = "Docker Desktop.exe";
    let mut candidates = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(root) = std::env::var(variable) {
            candidates.push(
                std::path::PathBuf::from(root)
                    .join("Docker")
                    .join("Docker")
                    .join(executable),
            );
        }
    }
    if let Ok(root) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            std::path::PathBuf::from(&root)
                .join("Programs")
                .join("Docker")
                .join("Docker")
                .join(executable),
        );
        candidates.push(std::path::PathBuf::from(root).join("Docker").join(executable));
    }
    candidates
}
