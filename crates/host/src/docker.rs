//! The Docker daemon, through its own command line.
//!
//! No socket library and no reimplementation: `docker` is the interface Docker ships, and
//! the one the person can reproduce by hand.

use vnp_core::apps::AppId;
use vnp_core::docker::{self, ContainerRow};

use crate::runner;

/// Whether the docker client exists.
#[must_use]
pub fn available() -> bool {
    runner::available("docker")
}

/// Whether an error is Windows refusing the Docker named pipe rather than a dead daemon.
#[must_use]
pub fn access_denied(error: &anyhow::Error) -> bool {
    let text = error.to_string().to_lowercase();
    text.contains("access is denied") || text.contains("permission denied") || text.contains("acesso negado")
}

/// What to tell a person whose process cannot open the Docker pipe.
///
/// The two causes read differently: an account that is not yet in `docker-users`, and an
/// account that is — and whose *process* is restricted by the folder or the session it
/// was launched from. The token the process carries is what the pipe checks, so the
/// second case is not cured by a re-login.
#[must_use]
pub fn permission_hint() -> String {
    if in_docker_users() {
        "O Docker está a correr, e a conta já pertence ao grupo docker-users, mas este \
         processo não consegue abrir o pipe (Access is denied). Isto não é falta de \
         administrador: a pasta de onde a janela foi aberta, ou a sessão, impõe uma \
         política ao processo. Abre a aplicação a partir de outra pasta — uma cópia no \
         Ambiente de Trabalho serve — e o pipe volta a responder."
            .to_owned()
    } else {
        "O Docker está a correr, mas este processo não pode abrir o pipe do Docker \
         (Access is denied). A conta tem de pertencer ao grupo docker-users, e a sessão \
         tem de ser iniciada de novo depois de a adicionar."
            .to_owned()
    }
}

/// Whether this account is in `docker-users`, as the process's own token reports it.
fn in_docker_users() -> bool {
    runner::capture("whoami", &["/groups".to_owned()])
        .map(|groups| groups.to_lowercase().contains("docker-users"))
        .unwrap_or(false)
}

/// Ask the daemon to answer.
///
/// # Errors
///
/// Docker is not installed, or the daemon is not running.
pub fn daemon_up() -> anyhow::Result<()> {
    if !available() {
        anyhow::bail!(
            "O Docker não está instalado, ou o cliente `docker` não está no PATH. \
             Instala-o a partir de https://docs.docker.com/engine/install/"
        );
    }
    match runner::capture("docker", &["info".to_owned()]) {
        Ok(_) => Ok(()),
        // A pipe this process may not open is not a stopped daemon: hand the error over
        // as it is, so the page can say "access denied" and name the right cure.
        Err(error) if access_denied(&error) => Err(error),
        Err(error) => Err(anyhow::anyhow!(
            "O daemon do Docker não está a responder. Usa «Iniciar Docker» e espera que o \
             Docker Desktop arranque o motor. Detalhe: {error}"
        )),
    }
}

/// Every container docker knows.
///
/// # Errors
///
/// The daemon does not answer, or a line of its output is not what docker promises.
pub fn ps_all() -> anyhow::Result<Vec<ContainerRow>> {
    let args: Vec<String> = docker::ps_all_args().into_iter().map(str::to_owned).collect();
    let text = runner::capture("docker", &args)?;
    let mut rows = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        rows.push(docker::parse_ps_line(line).map_err(|error| anyhow::anyhow!("{error}"))?);
    }
    rows.sort_by_key(|left| left.name.to_lowercase());
    Ok(rows)
}

/// The number of images docker holds.
///
/// # Errors
///
/// The daemon does not answer.
pub fn image_count() -> anyhow::Result<usize> {
    Ok(ids(docker::all_image_ids_args())?.len())
}

/// `docker system df`, as docker prints it.
///
/// # Errors
///
/// The daemon does not answer.
pub fn disk_usage() -> anyhow::Result<String> {
    runner::capture(
        "docker",
        &docker::disk_usage_args()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    )
}

/// A container's last lines.
///
/// # Errors
///
/// The daemon does not answer, or the container does not exist.
pub fn logs_tail(name: &str, lines: u32) -> anyhow::Result<String> {
    runner::capture("docker", &docker::logs_args(name, lines))
}

/// Stop one container.
///
/// # Errors
///
/// Docker refuses.
pub fn stop(name: &str) -> anyhow::Result<()> {
    runner::capture("docker", &docker::stop_args(name)).map(|_| ())
}

/// Start one container.
///
/// # Errors
///
/// Docker refuses.
pub fn start(name: &str) -> anyhow::Result<()> {
    runner::capture("docker", &docker::start_args(name)).map(|_| ())
}

/// Remove one container.
///
/// # Errors
///
/// Docker refuses.
pub fn remove_container(name: &str) -> anyhow::Result<()> {
    runner::capture("docker", &docker::remove_container_args(name)).map(|_| ())
}

/// Whether an application's container is running, from a list already fetched.
#[must_use]
pub fn app_running(id: AppId, rows: &[ContainerRow]) -> bool {
    rows.iter()
        .any(|row| row.name == id.container_name() && row.is_running())
}

/// Whether an application's container exists at all, from a list already fetched.
#[must_use]
pub fn app_exists(id: AppId, rows: &[ContainerRow]) -> bool {
    rows.iter().any(|row| row.name == id.container_name())
}

/// Stop every running container, reporting each id.
///
/// # Errors
///
/// The daemon does not answer. Individual stop failures are reported but do not abort the
/// sweep: one stubborn container must not leave the rest running.
pub fn stop_all(report: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    let running = ids(docker::running_ids_args())?;
    if running.is_empty() {
        report("[DOCKER] [INFO] No running containers to stop.");
        return Ok(());
    }
    report("[DOCKER] [INFO] Stopping all running containers...");
    for id in &running {
        let _ = runner::capture("docker", &docker::stop_args(id));
    }
    report("[DOCKER] [OK] All running containers stopped.");
    Ok(())
}

/// Remove every container, after stopping them.
///
/// # Errors
///
/// The daemon does not answer.
pub fn remove_containers(report: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    stop_all(report)?;
    let all = ids(docker::all_container_ids_args())?;
    if all.is_empty() {
        report("[DOCKER] [INFO] No containers to remove.");
        return Ok(());
    }
    report("[DOCKER] [INFO] Removing all containers...");
    for id in &all {
        let _ = runner::capture("docker", &docker::remove_container_args(id));
    }
    report("[DOCKER] [OK] All containers removed.");
    Ok(())
}

/// Remove every image.
///
/// # Errors
///
/// The daemon does not answer.
pub fn remove_images(report: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    let images = ids(docker::all_image_ids_args())?;
    if images.is_empty() {
        report("[DOCKER] [INFO] No images to remove.");
        return Ok(());
    }
    report("[DOCKER] [INFO] Removing all Docker images...");
    for id in &images {
        let _ = runner::capture("docker", &docker::remove_image_args(id));
    }
    report("[DOCKER] [OK] All images removed.");
    Ok(())
}

/// `docker system prune -af`.
///
/// # Errors
///
/// The daemon does not answer.
pub fn prune(report: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    report("[DOCKER] [INFO] Pruning stopped containers, unused images and build cache...");
    let output = runner::capture(
        "docker",
        &docker::prune_args()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    )?;
    for line in output.lines() {
        report(&format!("[DOCKER] {line}"));
    }
    report("[DOCKER] [OK] Prune finished.");
    Ok(())
}

/// The ids a `docker ... -q` command prints.
///
/// # Errors
///
/// The daemon does not answer.
pub fn ids(args: Vec<&'static str>) -> anyhow::Result<Vec<String>> {
    let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    let text = runner::capture("docker", &args)?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect())
}

/// The exit code of a stopped container.
///
/// # Errors
///
/// The daemon does not answer.
pub fn exit_code(name: &str) -> anyhow::Result<i64> {
    let text = runner::capture("docker", &docker::exit_code_args(name))?;
    Ok(text.trim().parse().unwrap_or(0))
}
