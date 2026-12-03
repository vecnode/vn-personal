//! `git pull` and `git status` across the repositories in one folder.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use vnp_core::output::LogEntry;
use vnp_core::state::{GitRepo, GitReport};

use crate::runner;

/// Read the status of every repository under `root`, or under `~/dev`.
///
/// # Errors
///
/// The folder cannot be read.
pub fn status(root: Option<PathBuf>, home: &Path) -> Result<GitReport> {
    let root = root.unwrap_or_else(|| home.join("dev"));
    validate(&root)?;
    let mut repos = Vec::new();
    for repo in discover(&root)? {
        repos.push(repo_status(&repo));
    }
    Ok(GitReport {
        root: root.display().to_string(),
        repos,
    })
}

/// Pull every repository under `root`, reporting one line each.
///
/// # Errors
///
/// The folder cannot be read. A single repository's failure is reported, not fatal.
pub fn sync(root: Option<PathBuf>, home: &Path, report: &mut dyn FnMut(LogEntry)) -> Result<()> {
    let root = root.unwrap_or_else(|| home.join("dev"));
    validate(&root)?;
    let repos = discover(&root)?;
    if repos.is_empty() {
        report(LogEntry::Info("No git repositories found.".to_owned()));
        return Ok(());
    }
    for repo in repos {
        report(LogEntry::Info(format!("[GIT] {}", repo.display())));
        match runner::capture(
            "git",
            &[
                "-C".to_owned(),
                repo.display().to_string(),
                "pull".to_owned(),
                "--ff-only".to_owned(),
            ],
        ) {
            Ok(text) => {
                for line in text.lines().filter(|line| !line.trim().is_empty()) {
                    report(LogEntry::Stdout(line.to_owned()));
                }
                report(LogEntry::Info(format!("[GIT] [OK] {}", repo.display())));
            }
            Err(error) => report(LogEntry::Error(format!("[GIT] [FAIL] {error}"))),
        }
    }
    Ok(())
}

fn repo_status(path: &Path) -> GitRepo {
    match runner::capture(
        "git",
        &[
            "-C".to_owned(),
            path.display().to_string(),
            "status".to_owned(),
            "--short".to_owned(),
            "--branch".to_owned(),
        ],
    ) {
        Ok(text) => {
            let mut lines = text.lines();
            let first = lines.next().unwrap_or_default();
            let branch = first
                .trim_start_matches("## ")
                .split("...")
                .next()
                .unwrap_or(first)
                .split(' ')
                .next()
                .unwrap_or("")
                .to_owned();
            let changes = lines.filter(|line| !line.trim().is_empty()).count();
            GitRepo {
                path: path.display().to_string(),
                branch,
                changes,
                problem: None,
            }
        }
        Err(error) => GitRepo {
            path: path.display().to_string(),
            branch: String::new(),
            changes: 0,
            problem: Some(error.to_string()),
        },
    }
}

fn discover(root: &Path) -> Result<Vec<PathBuf>> {
    let mut repos = Vec::new();
    if is_repo(root) {
        repos.push(root.to_path_buf());
        return Ok(repos);
    }
    if !root.exists() {
        return Ok(repos);
    }
    for entry in root
        .read_dir()
        .with_context(|| format!("could not read {}", root.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() && is_repo(&path) {
            repos.push(path);
        }
    }
    repos.sort();
    Ok(repos)
}

fn is_repo(path: &Path) -> bool {
    path.join(".git").exists()
}

fn validate(path: &Path) -> Result<()> {
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        anyhow::bail!("a git root may not contain '..': {}", path.display());
    }
    Ok(())
}
