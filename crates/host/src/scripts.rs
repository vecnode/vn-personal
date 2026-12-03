//! Running one of the allow-listed scripts.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use anyhow::{Context, bail};
use vnp_core::output::LogEntry;
use vnp_core::scripts::{self, ScriptSpec};
use vnp_core::state::JobOutcome;

use crate::paths::Paths;
use crate::runner;

/// Run a script by name.
///
/// # Errors
///
/// The name is not in the allow-list, the script does not exist on this host, or the
/// process cannot be started.
pub fn run(
    name: &str,
    paths: &Paths,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<JobOutcome> {
    let spec = scripts::resolve(name)
        .ok_or_else(|| anyhow::anyhow!("unknown script '{name}'; see the Tasks page"))?;
    let repo = paths.require_repo()?;
    run_spec(spec, &repo, cancel, report)
}

fn run_spec(
    spec: &ScriptSpec,
    repo: &Path,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<JobOutcome> {
    let windows = cfg!(windows);
    let relative = spec
        .path_for(windows)
        .ok_or_else(|| anyhow::anyhow!("'{}' does not run on this host", spec.name))?;
    let script = repo.join(relative);
    if !script.exists() {
        bail!("script not found: {}", script.display());
    }
    let (program, args) = command_for(&script)?;
    report(LogEntry::Command(format!("{} {}", program, args.join(" "))));
    Ok(runner::run_streaming(&program, &args, None, &[], cancel, report))
}

fn command_for(script: &Path) -> anyhow::Result<(String, Vec<String>)> {
    let extension = script
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let path = script.display().to_string();
    match extension.as_str() {
        "bat" if cfg!(windows) => Ok(("cmd".to_owned(), vec!["/C".to_owned(), path])),
        "bat" => bail!("cannot run a .bat script on this host"),
        "sh" if cfg!(windows) => Ok((
            "wsl".to_owned(),
            vec!["bash".to_owned(), windows_path_to_wsl(script)?],
        )),
        "sh" => Ok(("bash".to_owned(), vec![path])),
        other => bail!("unsupported script extension '{other}'"),
    }
}

fn windows_path_to_wsl(path: &Path) -> anyhow::Result<String> {
    let raw = path
        .canonicalize()
        .with_context(|| format!("could not resolve {}", path.display()))?;
    let raw = raw.to_string_lossy();
    let normalized = raw
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| raw.to_string());
    if normalized.starts_with(r"\\") {
        bail!("UNC paths are not supported for WSL script execution");
    }
    let mut characters = normalized.chars();
    let drive = characters
        .next()
        .ok_or_else(|| anyhow::anyhow!("invalid script path"))?
        .to_ascii_lowercase();
    let colon = characters
        .next()
        .ok_or_else(|| anyhow::anyhow!("invalid script path"))?;
    if !drive.is_ascii_alphabetic() || colon != ':' {
        bail!("unsupported Windows path: {normalized}");
    }
    let rest = characters.as_str().replace('\\', "/");
    Ok(format!("/mnt/{drive}/{}", rest.trim_start_matches('/')))
}

/// The path a task would run, for the page's tooltip.
#[must_use]
pub fn script_path(name: &str, repo: &Path) -> Option<PathBuf> {
    let spec = scripts::resolve(name)?;
    let relative = spec.path_for(cfg!(windows))?;
    Some(repo.join(relative))
}
