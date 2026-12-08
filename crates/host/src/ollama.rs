//! Ollama, as this application configures and shows it.
//!
//! The client is the suite's: [`vn_net::ollama`] owns the endpoints, the streaming pull and
//! the model list, and its transport carries the same RustCrypto provider as the rest of
//! this tree. What lives here is what is *this* application's — the host policy (loopback
//! unless `ollama.allow_remote` says otherwise, plain `http` only), starting the desktop
//! app, and the two shapes the pages draw: [`AiStatus`] and [`ModelInfo`].

use std::path::PathBuf;

use vnp_core::state::{AiStatus, ModelInfo};

use crate::paths::Paths;
use crate::runner;

/// Start the local Ollama.
///
/// The tray app (`ollama app.exe`) is what a person normally runs: it starts the server
/// and stays in the notification area. The CLI is only the fallback, because `ollama`
/// with no arguments prints its usage and exits.
///
/// # Errors
///
/// Ollama is not installed, or it could not be started.
pub fn launch() -> anyhow::Result<String> {
    for candidate in app_candidates() {
        if candidate.exists() {
            runner::spawn_detached(&candidate.display().to_string(), &[])?;
            return Ok(
                "O Ollama está a iniciar. A primeira resposta pode demorar alguns segundos.".to_owned(),
            );
        }
    }
    if runner::available("ollama") {
        runner::spawn_detached("ollama", &["serve".to_owned()])?;
        return Ok("O servidor do Ollama está a iniciar.".to_owned());
    }
    anyhow::bail!("Não encontrei o Ollama. Instala-o a partir de https://ollama.com/download.")
}

/// The folders the Ollama app installs into.
fn app_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for variable in ["LOCALAPPDATA", "ProgramFiles"] {
            if let Ok(root) = std::env::var(variable) {
                candidates.push(
                    PathBuf::from(&root)
                        .join("Programs")
                        .join("Ollama")
                        .join("ollama app.exe"),
                );
                candidates.push(PathBuf::from(&root).join("Ollama").join("ollama app.exe"));
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Ollama.app/Contents/MacOS/Ollama"));
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = std::env::var("HOME") {
            candidates.push(PathBuf::from(home).join(".local").join("bin").join("ollama app"));
        }
    }
    candidates
}

/// A configured session with Ollama.
#[derive(Debug, Clone)]
pub struct Client {
    /// The host, without scheme or port.
    pub host: String,
    /// The port.
    pub port: u16,
    /// The suite's client for the endpoint those two name.
    inner: vn_net::ollama::Client,
}

impl Client {
    /// Build a client from the configured URL, refusing what this application refuses.
    ///
    /// # Errors
    ///
    /// The URL is malformed, uses TLS, or points at a non-loopback host without the
    /// explicit opt-in.
    pub fn from_url(url: &str, allow_remote: bool) -> anyhow::Result<Self> {
        let url = url.trim().trim_end_matches('/');
        let rest = if let Some(rest) = url.strip_prefix("http://") {
            rest
        } else if url.starts_with("https://") {
            anyhow::bail!(
                "Ollama is configured as https://, and this application speaks plain HTTP only; use http://"
            );
        } else {
            url
        };
        let (host, port) = match rest.rsplit_once(':') {
            Some((host, port)) if port.chars().all(|character| character.is_ascii_digit()) => {
                (host.to_owned(), port.parse().unwrap_or(11434))
            }
            _ => (rest.to_owned(), 11434),
        };
        if host.is_empty() {
            anyhow::bail!("the Ollama URL has no host");
        }
        let loopback = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1");
        if !loopback && !allow_remote {
            anyhow::bail!(
                "Ollama is configured at {host}, which is not this machine. Set ollama.allow_remote = true to allow it."
            );
        }
        let base = format!("http://{host}:{port}");
        Ok(Self {
            host,
            port,
            inner: vn_net::ollama::Client::new(base),
        })
    }

    /// The base URL.
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    /// Whether the server answers, and with which models.
    ///
    /// # Errors
    ///
    /// The connection fails or the answer is not the shape Ollama documents.
    pub fn status(&self) -> anyhow::Result<AiStatus> {
        let models = self.models()?;
        Ok(AiStatus::Ready {
            host: self.url(),
            models,
        })
    }

    /// The installed models, with the tools capability where it is cheap to ask.
    ///
    /// `/api/tags` does not say whether a model can call tools; `/api/show` does, and it is
    /// asked once per model here rather than once per chat turn.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer or its JSON is not the shape Ollama documents.
    pub fn models(&self) -> anyhow::Result<Vec<ModelInfo>> {
        let models = self.inner.models().map_err(anyhow_from)?;
        let mut models: Vec<ModelInfo> = models
            .into_iter()
            .map(|model| ModelInfo {
                tools: self.inner.supports_tools(&model.name).unwrap_or(false),
                name: model.name,
            })
            .collect();
        models.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(models)
    }

    /// Download a model, reporting progress as it arrives.
    ///
    /// One message per whole percent or phase change: the suite hands over every line, and
    /// the de-duplication is the page's business.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer, or the download reports an error.
    pub fn pull(&self, name: &str, report: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
        let mut last = String::new();
        self.inner
            .pull(name, &mut |progress| {
                let message = match progress.percent() {
                    Some(percent) => format!("{} - {percent}%", progress.status),
                    None => progress.status.clone(),
                };
                if message != last {
                    report(&message);
                    last = message;
                }
            })
            .map_err(anyhow_from)
    }

    /// One chat turn.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer, or the response carries no message.
    pub fn chat(
        &self,
        model: &str,
        system: Option<&str>,
        history: &[(String, String)],
        message: &str,
    ) -> anyhow::Result<String> {
        use vn_net::ollama::{Message, Role};
        let mut messages = Vec::new();
        if let Some(system) = system.filter(|text| !text.trim().is_empty()) {
            messages.push(Message::system(system));
        }
        for (role, content) in history {
            let role = match role.as_str() {
                "assistant" => Role::Assistant,
                "system" => Role::System,
                _ => Role::User,
            };
            messages.push(Message {
                role,
                content: content.clone(),
            });
        }
        messages.push(Message::user(message));
        let reply = self.inner.chat(model, &messages).map_err(anyhow_from)?;
        Ok(reply.content)
    }

    /// The status a page draws, with the configuration path when it is down.
    pub fn status_for_paths(paths: &Paths, host: &str, allow_remote: bool) -> AiStatus {
        match Self::from_url(host, allow_remote).and_then(|client| client.status()) {
            Ok(status) => status,
            Err(error) => AiStatus::Off {
                reason: format!("{error} (config: {})", paths.config_file.display()),
            },
        }
    }
}

/// A suite error as the chain a job reports.
fn anyhow_from(error: vn_net::ollama::OllamaError) -> anyhow::Error {
    anyhow::anyhow!("{error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_loopback_url_keeps_its_host_and_port() {
        let client = Client::from_url("http://127.0.0.1:11500/", false).expect("a client");
        assert_eq!(client.host, "127.0.0.1");
        assert_eq!(client.port, 11500);
        assert_eq!(client.url(), "http://127.0.0.1:11500");
    }

    #[test]
    fn https_is_refused_with_the_sentence_that_says_why() {
        let error = Client::from_url("https://127.0.0.1:11434", false).expect_err("a refusal");
        assert!(error.to_string().contains("plain HTTP only"), "{error}");
    }

    #[test]
    fn a_remote_host_needs_the_explicit_opt_in() {
        assert!(Client::from_url("http://192.168.1.5:11434", false).is_err());
        let client = Client::from_url("http://192.168.1.5:11434", true).expect("the opt-in allows it");
        assert_eq!(client.url(), "http://192.168.1.5:11434");
    }

    #[test]
    fn a_url_without_a_port_takes_the_ollama_default() {
        let client = Client::from_url("http://localhost", false).expect("a client");
        assert_eq!(client.port, 11434);
    }

    #[test]
    fn an_empty_host_is_refused() {
        assert!(Client::from_url("http://", false).is_err());
    }
}
