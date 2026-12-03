//! The loopback Ollama client.
//!
//! Plain HTTP/1.1 over `std::net::TcpStream`, with no TLS, no proxy, no redirect and no
//! cookie jar. Ollama is a local service; a remote one has to be asked for explicitly.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::Value;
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

/// A configured Open session with Ollama.
#[derive(Debug, Clone)]
pub struct Client {
    /// The host, without scheme or port.
    pub host: String,
    /// The port.
    pub port: u16,
}

impl Client {
    /// Build a client from the configured URL.
    ///
    /// # Errors
    ///
    /// The URL is malformed, uses TLS, or points at a non-loopback host without the
    /// explicit opt-in.
    pub fn from_url(url: &str, allow_remote: bool) -> Result<Self> {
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
        Ok(Self { host, port })
    }

    /// The base URL.
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    /// Whether the server answers.
    ///
    /// # Errors
    ///
    /// The connection fails or the answer is not JSON.
    pub fn status(&self) -> Result<AiStatus> {
        let models = self.models()?;
        Ok(AiStatus::Ready {
            host: self.url(),
            models,
        })
    }

    /// The installed models, with the tools capability where it is cheap to ask.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer or its JSON is not the shape Ollama documents.
    pub fn models(&self) -> Result<Vec<ModelInfo>> {
        let value = self.get("/api/tags")?;
        let mut models = Vec::new();
        for model in value
            .get("models")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let Some(name) = model.get("name").and_then(Value::as_str) else {
                continue;
            };
            let tools = self.supports_tools(name).unwrap_or(false);
            models.push(ModelInfo {
                name: name.to_owned(),
                tools,
            });
        }
        models.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(models)
    }

    /// Whether one model reports the tools capability.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer.
    pub fn supports_tools(&self, name: &str) -> Result<bool> {
        let value = self.post("/api/show", &serde_json::json!({ "model": name }))?;
        Ok(value
            .get("capabilities")
            .and_then(Value::as_array)
            .is_some_and(|capabilities| {
                capabilities
                    .iter()
                    .any(|capability| capability.as_str() == Some("tools"))
            }))
    }

    /// Download a model, reporting progress as it arrives.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer, or the download reports an error.
    pub fn pull(&self, name: &str, report: &mut dyn FnMut(&str)) -> Result<()> {
        let body = serde_json::json!({ "model": name, "stream": true });
        let text = self.exchange("POST", "/api/pull", Some(&body.to_string()))?;
        let mut last = String::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(error) = value.get("error").and_then(Value::as_str) {
                anyhow::bail!("{error}");
            }
            let status = value
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("downloading");
            let percent = match (
                value.get("completed").and_then(Value::as_u64),
                value.get("total").and_then(Value::as_u64),
            ) {
                (Some(done), Some(total)) if total > 0 => Some((done.saturating_mul(100) / total) as u32),
                _ => None,
            };
            let message = match percent {
                Some(percent) => format!("{status} - {percent}%"),
                None => status.to_owned(),
            };
            if message != last {
                report(&message);
                last = message;
            }
        }
        Ok(())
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
    ) -> Result<String> {
        let mut messages = Vec::new();
        if let Some(system) = system.filter(|text| !text.trim().is_empty()) {
            messages.push(serde_json::json!({ "role": "system", "content": system }));
        }
        for (role, content) in history {
            messages.push(serde_json::json!({ "role": role, "content": content }));
        }
        messages.push(serde_json::json!({ "role": "user", "content": message }));
        let body = serde_json::json!({
            "model": model,
            "stream": false,
            "messages": messages,
        });
        let value = self.post("/api/chat", &body)?;
        value
            .get("message")
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| anyhow::anyhow!("Ollama answered without a message"))
    }

    /// The model names, for the picker.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer.
    pub fn status_for_paths(paths: &Paths, host: &str, allow_remote: bool) -> AiStatus {
        match Self::from_url(host, allow_remote).and_then(|client| client.status()) {
            Ok(status) => status,
            Err(error) => AiStatus::Off {
                reason: format!("{error} (config: {})", paths.config_file.display()),
            },
        }
    }

    fn get(&self, path: &str) -> Result<Value> {
        let text = self.exchange("GET", path, None)?;
        serde_json::from_str(&text).context("Ollama answered with something that is not JSON")
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value> {
        let text = self.exchange("POST", path, Some(&body.to_string()))?;
        serde_json::from_str(&text).context("Ollama answered with something that is not JSON")
    }

    fn exchange(&self, method: &str, path: &str, body: Option<&str>) -> Result<String> {
        let address = format!("{}:{}", self.host, self.port);
        let mut stream = TcpStream::connect_timeout(
            &address
                .to_socket_addrs()
                .with_context(|| format!("could not resolve {address}"))?
                .next()
                .ok_or_else(|| anyhow::anyhow!("{address} resolved to nothing"))?,
            Duration::from_secs(5),
        )
        .with_context(|| format!("could not connect to {address}"))?;
        stream.set_read_timeout(Some(Duration::from_secs(300)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;

        let body = body.unwrap_or("");
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.host,
            body.len()
        );
        stream.write_all(request.as_bytes())?;
        let mut response = Vec::new();
        stream.read_to_end(&mut response)?;

        let split = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or_else(|| anyhow::anyhow!("Ollama closed the connection without a response"))?;
        let headers = String::from_utf8_lossy(&response[..split]).to_ascii_lowercase();
        let payload = &response[split + 4..];
        let status = headers
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .unwrap_or(0);
        let body = if headers.contains("transfer-encoding: chunked") {
            decode_chunked(payload)?
        } else {
            payload.to_vec()
        };
        let text = String::from_utf8_lossy(&body).into_owned();
        if !(200..300).contains(&status) {
            anyhow::bail!(
                "Ollama answered {status}: {}",
                text.lines().next().unwrap_or_default()
            );
        }
        Ok(text)
    }
}

fn decode_chunked(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let line_end = bytes[index..]
            .windows(2)
            .position(|window| window == b"\r\n")
            .map(|offset| index + offset)
            .ok_or_else(|| anyhow::anyhow!("truncated chunk header"))?;
        let header = String::from_utf8_lossy(&bytes[index..line_end]);
        let size_text = header.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| anyhow::anyhow!("bad chunk size '{size_text}'"))?;
        index = line_end + 2;
        if size == 0 {
            break;
        }
        if index + size > bytes.len() {
            anyhow::bail!("truncated chunk body");
        }
        out.extend_from_slice(&bytes[index..index + size]);
        index += size + 2;
    }
    Ok(out)
}
