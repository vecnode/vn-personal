//! The GitHub backup: list a public account or organisation, then clone or update it all.
//!
//! The listing is the one place the window reads an HTTP API, and it does it through the
//! system `curl`: a TLS stack in the dependency tree is what this project forbids, and
//! the answer is parsed here with `serde_json` rather than by a shell. The cloning and
//! the updating are `git`'s own command line, streamed through the runner like every
//! other child of the window.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use vn_core::output::LogEntry;
use vnp_core::state::JobOutcome;

use crate::runner;

/// Whether a name is an account or an organisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerKind {
    /// A person's account.
    User,
    /// An organisation.
    Organisation,
}

impl OwnerKind {
    /// The REST endpoint that lists this kind's public repositories.
    fn endpoint(self, owner: &str) -> String {
        match self {
            Self::User => {
                format!("https://api.github.com/users/{owner}/repos?per_page=100&type=owner")
            }
            Self::Organisation => {
                format!("https://api.github.com/orgs/{owner}/repos?per_page=100&type=public")
            }
        }
    }

    /// The word a log line uses.
    fn label(self) -> &'static str {
        match self {
            Self::User => "conta",
            Self::Organisation => "organização",
        }
    }
}

/// One repository of an owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    /// The repository name, without the owner.
    pub name: String,
    /// The URL `git clone` takes.
    pub clone_url: String,
}

/// What one sync did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Repositories cloned for the first time.
    pub cloned: usize,
    /// Repositories that already existed and were updated.
    pub pulled: usize,
    /// Repositories that could not be brought in.
    pub failed: usize,
}

/// Clone or update every public repository of every owner into `target`.
///
/// # Errors
///
/// No owner was named, an owner does not resolve, the listing failed, or `target` cannot
/// be created.
pub fn sync(
    owners: &[String],
    target: &Path,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<Summary> {
    if owners.is_empty() {
        anyhow::bail!("nenhuma conta ou organização foi indicada");
    }
    std::fs::create_dir_all(target)
        .map_err(|error| anyhow::anyhow!("não consegui criar {}: {error}", target.display()))?;
    let mut summary = Summary::default();
    for owner in owners {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let kind = resolve(owner, cancel)?;
        let repositories = list(owner, kind, cancel)?;
        report(LogEntry::Info(format!(
            "[GIT] {owner} · {} · {} repositório(s) público(s)",
            kind.label(),
            repositories.len()
        )));
        for repository in repositories {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            match sync_one(&repository, target, cancel, report) {
                Ok(true) => summary.cloned += 1,
                Ok(false) => summary.pulled += 1,
                Err(error) => {
                    summary.failed += 1;
                    report(LogEntry::Error(format!("[GIT] {} · {error}", repository.name)));
                }
            }
        }
    }
    Ok(summary)
}

/// The public repositories of one owner, without cloning anything.
///
/// # Errors
///
/// The name does not exist, or the listing failed.
pub fn repositories(owner: &str) -> anyhow::Result<Vec<Repository>> {
    let cancel = AtomicBool::new(false);
    let kind = resolve(owner, &cancel)?;
    list(owner, kind, &cancel)
}

/// Whether a name is an account or an organisation.
///
/// # Errors
///
/// The name does not exist, or GitHub could not be read.
pub fn resolve(owner: &str, cancel: &AtomicBool) -> anyhow::Result<OwnerKind> {
    let text = fetch(&format!("https://api.github.com/users/{owner}"), cancel)?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| anyhow::anyhow!("GitHub respondeu com algo que não é JSON: {error}"))?;
    match value["type"].as_str() {
        Some("Organization") => Ok(OwnerKind::Organisation),
        Some(_) => Ok(OwnerKind::User),
        None => anyhow::bail!("não encontrei a conta '{owner}' no GitHub"),
    }
}

/// Every public repository of one owner, one page at a time.
fn list(owner: &str, kind: OwnerKind, cancel: &AtomicBool) -> anyhow::Result<Vec<Repository>> {
    let mut repositories = Vec::new();
    let mut seen = BTreeSet::new();
    for page in 1..=50 {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let text = fetch(&format!("{}&page={page}", kind.endpoint(owner)), cancel)?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| anyhow::anyhow!("GitHub respondeu com algo que não é JSON: {error}"))?;
        let array = value
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("GitHub respondeu com uma lista que não é lista"))?;
        if array.is_empty() {
            break;
        }
        for item in array {
            let (Some(name), Some(clone_url)) = (item["name"].as_str(), item["clone_url"].as_str()) else {
                continue;
            };
            if seen.insert(name.to_owned()) {
                repositories.push(Repository {
                    name: name.to_owned(),
                    clone_url: clone_url.to_owned(),
                });
            }
        }
        if array.len() < 100 {
            break;
        }
    }
    repositories.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(repositories)
}

/// Clone one repository, or pull it when the folder already is one.
///
/// Returns whether it was cloned (true) or pulled (false).
fn sync_one(
    repository: &Repository,
    target: &Path,
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> anyhow::Result<bool> {
    let folder = target.join(&repository.name);
    if folder.join(".git").is_dir() {
        let outcome = runner::run_streaming(
            "git",
            &[
                "-C".to_owned(),
                folder.display().to_string(),
                "pull".to_owned(),
                "--ff-only".to_owned(),
                "--quiet".to_owned(),
            ],
            None,
            &[],
            cancel,
            report,
        );
        if outcome != JobOutcome::Ok {
            anyhow::bail!("o pull não terminou ({outcome:?})");
        }
        return Ok(false);
    }
    if folder.exists() {
        anyhow::bail!("{} existe e não é um repositório git", folder.display());
    }
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| anyhow::anyhow!("não consegui criar {}: {error}", parent.display()))?;
    }
    let outcome = runner::run_streaming(
        "git",
        &[
            "clone".to_owned(),
            "--quiet".to_owned(),
            "--".to_owned(),
            repository.clone_url.clone(),
            folder.display().to_string(),
        ],
        None,
        &[],
        cancel,
        report,
    );
    if outcome != JobOutcome::Ok {
        anyhow::bail!("o clone não terminou ({outcome:?})");
    }
    Ok(true)
}

/// Read one GitHub URL through the window's own pure-Rust HTTP client.
///
/// A `GITHUB_TOKEN` in the environment is used when it is there — it lifts the anonymous
/// rate limit — and is never written to the log, the window or an error message.
fn fetch(url: &str, cancel: &AtomicBool) -> anyhow::Result<String> {
    let token = std::env::var("GITHUB_TOKEN")
        .ok()
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty());
    let authorization = token.map(|token| format!("Bearer {token}"));
    let mut headers = vec![("Accept", "application/vnd.github+json")];
    if let Some(value) = &authorization {
        headers.push(("Authorization", value.as_str()));
    }
    crate::media::get_text(url, &headers, cancel)
        .map_err(|error| anyhow::anyhow!("não consegui falar com o GitHub: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_and_an_organisation_ask_different_endpoints() {
        assert!(OwnerKind::User.endpoint("ana").contains("/users/ana/repos"));
        assert!(
            OwnerKind::Organisation
                .endpoint("vecnode")
                .contains("/orgs/vecnode/repos")
        );
    }
}
