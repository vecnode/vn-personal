//! Ollama, as this application configures and shows it.
//!
//! The client is the suite's: [`vn_net::ollama`] owns the endpoints, the streaming pull and
//! the model list, and its transport carries the same RustCrypto provider as the rest of
//! this tree. What lives here is what is *this* application's — the host policy (loopback
//! unless `ollama.allow_remote` says otherwise, plain `http` only) and the two shapes the
//! pages draw: [`AiStatus`] and [`ModelInfo`].
//!
//! Starting the desktop app is deliberately not here: the place a release build installs
//! it, the user it runs as and the moment it is ready are three things this process cannot
//! know, and a button that guesses left the page saying "a iniciar" for ever. The window
//! checks whether it answers; opening it is the person's job.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use vnp_core::state::{AiStatus, ModelInfo};

use crate::paths::Paths;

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
        let messages = messages(system, history, message);
        let reply = self.inner.chat(model, &messages).map_err(anyhow_from)?;
        Ok(reply.content)
    }

    /// One chat turn, streamed: every piece of it is handed to `on_delta` as it arrives.
    ///
    /// The request is written over a socket of our own rather than through the suite's
    /// client, because a stream has to be **abandonable**: the client reads a whole
    /// response before it returns, and a person who presses Stop would leave the daemon
    /// generating for a page that no longer shows the answer. Shutting this socket down
    /// ends the request the way a closed connection always does.
    ///
    /// The endpoint is the one [`Client::from_url`] already policed — plain HTTP, loopback
    /// unless the configuration opted out — and the body is Ollama's NDJSON: one JSON
    /// object per line, `message.content` and `message.thinking` carrying the pieces and
    /// `message.tool_calls` the tools the model asked for.
    ///
    /// # Errors
    ///
    /// The endpoint does not answer, the reply is not a stream, a line is not JSON, or
    /// Ollama reports an error mid-answer. A [`Cancelled`] error means Stop was pressed.
    pub fn chat_stream(
        &self,
        model: &str,
        system: Option<&str>,
        history: &[(String, String)],
        message: &str,
        stop: &Stop,
        on_delta: &mut dyn FnMut(ChatDelta),
    ) -> anyhow::Result<ChatStats> {
        let body = serde_json::json!({
            "model": model,
            "messages": messages(system, history, message),
            "stream": true,
        })
        .to_string();
        let mut socket = TcpStream::connect_timeout(
            &format!("{}:{}", self.host, self.port)
                .parse()
                .map_err(|error| anyhow::anyhow!("{error}"))?,
            Duration::from_secs(5),
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
        stop.attach(&socket);
        let request = format!(
            "POST /api/chat HTTP/1.1\r\nHost: {}:{}\r\nUser-Agent: vn-personal/{}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.host,
            self.port,
            env!("CARGO_PKG_VERSION"),
            body.len(),
            body
        );
        socket
            .write_all(request.as_bytes())
            .map_err(|error| anyhow::anyhow!("{error}"))?;

        let mut reader = BufReader::new(socket.try_clone().map_err(|error| anyhow::anyhow!("{error}"))?);
        let outcome = read_stream(&mut reader, stop, on_delta);
        stop.detach();
        outcome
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

/// A handle on the socket a streamed turn is using, so it can be shut down.
///
/// Stop is not a cancellation *token*: a token would stop the window drawing while the
/// daemon kept generating. Closing the connection is what actually ends the turn, and it
/// is the same thing the daemon would see if the window had been closed instead.
#[derive(Debug, Clone, Default)]
pub struct Stop {
    socket: Arc<Mutex<Option<TcpStream>>>,
    stopped: Arc<AtomicBool>,
}

impl Stop {
    /// A handle for a turn that has not started yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Shut the request down. Safe to call before the request exists, and more than once.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Ok(slot) = self.socket.lock()
            && let Some(socket) = slot.as_ref()
        {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }

    /// Whether Stop was pressed.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    fn attach(&self, socket: &TcpStream) {
        if let Ok(mut slot) = self.socket.lock() {
            *slot = socket.try_clone().ok();
        }
    }

    fn detach(&self) {
        if let Ok(mut slot) = self.socket.lock() {
            *slot = None;
        }
    }
}

/// The person stopped the turn.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a resposta foi interrompida")
    }
}

impl std::error::Error for Cancelled {}

/// A suite error as the chain a job reports.
fn anyhow_from(error: vn_net::ollama::OllamaError) -> anyhow::Error {
    anyhow::anyhow!("{error}")
}

/// How much work one turn was, as Ollama counted it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChatStats {
    /// The tokens the prompt and the conversation took.
    pub prompt_tokens: u32,
    /// The tokens the model wrote.
    pub reply_tokens: u32,
}

/// The token counts a streamed line reports, on the line that closes the stream.
#[must_use]
pub fn parse_counts(line: &str) -> Option<(u32, u32)> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let prompt = value.get("prompt_eval_count")?.as_u64()?;
    let reply = value.get("eval_count")?.as_u64()?;
    Some((u32::try_from(prompt).ok()?, u32::try_from(reply).ok()?))
}

/// One step of a streamed chat turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatDelta {
    /// The model's reasoning, when it reports one.
    Thinking(String),
    /// A piece of the answer.
    Content(String),
    /// A tool the model called, written as `name(arguments)`.
    Tool(String),
}

/// The messages `/api/chat` is asked with.
fn messages(
    system: Option<&str>,
    history: &[(String, String)],
    message: &str,
) -> Vec<vn_net::ollama::Message> {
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
    messages
}

/// Read a streamed reply: the status line, the headers, then Ollama's NDJSON.
///
/// A function over a reader rather than a socket loop, so the two shapes a server can send
/// — chunked, and delimited by the close — are tested against a recorded body.
fn read_stream<R: BufRead>(
    reader: &mut R,
    stop: &Stop,
    on_delta: &mut dyn FnMut(ChatDelta),
) -> anyhow::Result<ChatStats> {
    if stop.is_stopped() {
        return Err(Cancelled.into());
    }
    let mut status = String::new();
    read_line(reader, stop, &mut status)?;
    if status.is_empty() {
        anyhow::bail!("o Ollama fechou a ligação sem responder");
    }
    if !status.contains(" 200") {
        anyhow::bail!("o Ollama respondeu: {}", status.trim());
    }
    let mut chunked = false;
    loop {
        let mut header = String::new();
        if read_line(reader, stop, &mut header)? == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let lower = header.to_ascii_lowercase();
        if lower.starts_with("transfer-encoding:") && lower.contains("chunked") {
            chunked = true;
        }
    }

    let mut stats = ChatStats::default();
    let mut pending = String::new();
    if chunked {
        loop {
            if stop.is_stopped() {
                return Err(Cancelled.into());
            }
            let mut size = String::new();
            if read_line(reader, stop, &mut size)? == 0 {
                break;
            }
            let Some(size) = parse_chunk_size(&size) else {
                anyhow::bail!("o Ollama enviou um bloco de tamanho ilegível");
            };
            if size == 0 {
                break;
            }
            let mut chunk = vec![0_u8; size];
            read_exact(reader, stop, &mut chunk)?;
            let mut separator = [0_u8; 2];
            read_exact(reader, stop, &mut separator)?;
            pending.push_str(&String::from_utf8_lossy(&chunk));
            drain(&mut pending, &mut stats, on_delta).map_err(|error| interrupted(stop, error))?;
        }
    } else {
        loop {
            if stop.is_stopped() {
                return Err(Cancelled.into());
            }
            let mut line = String::new();
            if read_line(reader, stop, &mut line)? == 0 {
                break;
            }
            pending.push_str(&line);
            drain(&mut pending, &mut stats, on_delta).map_err(|error| interrupted(stop, error))?;
        }
    }
    if stop.is_stopped() {
        return Err(Cancelled.into());
    }
    // A server may close without a final newline; the line is still a line.
    let trailing = std::mem::take(&mut pending);
    if !trailing.trim().is_empty() {
        consume(trailing.trim(), &mut stats, on_delta).map_err(|error| interrupted(stop, error))?;
    }
    Ok(stats)
}

/// An error that arrived because Stop closed the connection is not the server's fault.
fn interrupted(stop: &Stop, error: anyhow::Error) -> anyhow::Error {
    if stop.is_stopped() {
        Cancelled.into()
    } else {
        error
    }
}

/// `read_line`, with Stop read as the reason a read failed rather than as a broken network.
fn read_line<R: BufRead>(reader: &mut R, stop: &Stop, out: &mut String) -> anyhow::Result<usize> {
    match reader.read_line(out) {
        Ok(read) => Ok(read),
        Err(_) if stop.is_stopped() => Err(Cancelled.into()),
        Err(error) => Err(anyhow::anyhow!("{error}")),
    }
}

fn read_exact<R: Read>(reader: &mut R, stop: &Stop, out: &mut [u8]) -> anyhow::Result<()> {
    match reader.read_exact(out) {
        Ok(()) => Ok(()),
        Err(_) if stop.is_stopped() => Err(Cancelled.into()),
        Err(error) => Err(anyhow::anyhow!("{error}")),
    }
}

/// The size in a chunk header, which may carry extensions after a semicolon.
fn parse_chunk_size(line: &str) -> Option<usize> {
    let size = line.trim().split(';').next()?.trim();
    usize::from_str_radix(size, 16).ok()
}

/// Hand every complete line in `pending` to the parser, leaving the partial one behind.
fn drain(
    pending: &mut String,
    stats: &mut ChatStats,
    on_delta: &mut dyn FnMut(ChatDelta),
) -> anyhow::Result<()> {
    while let Some(index) = pending.find('\n') {
        let line: String = pending.drain(..=index).collect();
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        consume(line, stats, on_delta)?;
    }
    Ok(())
}

/// One NDJSON line: its counts, then the pieces it carries.
fn consume(line: &str, stats: &mut ChatStats, on_delta: &mut dyn FnMut(ChatDelta)) -> anyhow::Result<()> {
    if let Some((prompt, reply)) = parse_counts(line) {
        *stats = ChatStats {
            prompt_tokens: prompt,
            reply_tokens: reply,
        };
    }
    for delta in parse_delta(line).map_err(|error| anyhow::anyhow!("{error}"))? {
        on_delta(delta);
    }
    Ok(())
}

/// What one NDJSON line of a streamed turn carries.
///
/// A function rather than a closure inside the request, because a stream is a wire format:
/// the shapes Ollama sends are worth checking against a recorded line, and a parser tested
/// only through a socket is tested only when the daemon is running.
///
/// # Errors
///
/// The line is not JSON, or it carries the `error` field Ollama uses to fail a stream.
pub fn parse_delta(line: &str) -> Result<Vec<ChatDelta>, String> {
    let line = line.trim();
    if line.is_empty() || line == "[DONE]" {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(line)
        .map_err(|error| format!("Ollama sent a line that is not JSON ({error}): {line}"))?;
    if let Some(error) = value.get("error").and_then(serde_json::Value::as_str) {
        return Err(error.to_owned());
    }
    let Some(message) = value.get("message") else {
        return Ok(Vec::new());
    };
    let mut deltas = Vec::new();
    if let Some(thinking) = message
        .get("thinking")
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
    {
        deltas.push(ChatDelta::Thinking(thinking.to_owned()));
    }
    if let Some(content) = message
        .get("content")
        .and_then(serde_json::Value::as_str)
        .filter(|text| !text.is_empty())
    {
        deltas.push(ChatDelta::Content(content.to_owned()));
    }
    if let Some(calls) = message.get("tool_calls").and_then(serde_json::Value::as_array) {
        for call in calls {
            let name = call
                .pointer("/function/name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("tool");
            // Some models send the arguments as an object, others as a JSON string of one.
            let arguments = match call.pointer("/function/arguments") {
                Some(serde_json::Value::String(text)) => text.clone(),
                Some(value) => value.to_string(),
                None => "{}".to_owned(),
            };
            deltas.push(ChatDelta::Tool(format!("{name}({arguments})")));
        }
    }
    Ok(deltas)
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

    #[test]
    fn a_streamed_line_carries_the_piece_it_holds() {
        let thinking = r#"{"message":{"role":"assistant","content":"","thinking":"Vou verificar o que está a correr."},"done":false}"#;
        assert_eq!(
            parse_delta(thinking).expect("a thinking line"),
            vec![ChatDelta::Thinking(
                "Vou verificar o que está a correr.".to_owned()
            )]
        );
        let content = r#"{"message":{"role":"assistant","content":"São três."},"done":false}"#;
        assert_eq!(
            parse_delta(content).expect("a content line"),
            vec![ChatDelta::Content("São três.".to_owned())]
        );
    }

    #[test]
    fn a_chunked_stream_is_read_line_by_line() {
        let first = "{\"message\":{\"content\":\"Olá\"},\"done\":false}\n";
        let last = "{\"done\":true,\"prompt_eval_count\":12,\"eval_count\":3}\n";
        let body = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            first.len(),
            first,
            last.len(),
            last
        );
        let mut reader = BufReader::new(std::io::Cursor::new(body.into_bytes()));
        let stop = Stop::new();
        let mut seen = Vec::new();
        let stats = read_stream(&mut reader, &stop, &mut |delta| seen.push(delta)).expect("a stream");
        assert_eq!(seen, vec![ChatDelta::Content("Olá".to_owned())]);
        assert_eq!(
            stats,
            ChatStats {
                prompt_tokens: 12,
                reply_tokens: 3
            }
        );
    }

    #[test]
    fn a_line_split_across_two_blocks_is_put_back_together() {
        let whole = "{\"message\":{\"content\":\"Olá\"},\"done\":false}\n";
        let (left, right) = whole.split_at(20);
        let body = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            left.len(),
            left,
            right.len(),
            right
        );
        let mut reader = BufReader::new(std::io::Cursor::new(body.into_bytes()));
        let mut seen = Vec::new();
        read_stream(&mut reader, &Stop::new(), &mut |delta| seen.push(delta)).expect("a stream");
        assert_eq!(seen, vec![ChatDelta::Content("Olá".to_owned())]);
    }

    #[test]
    fn a_stopped_stream_ends_as_interrupted() {
        let body = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n".to_owned();
        let mut reader = BufReader::new(std::io::Cursor::new(body.into_bytes()));
        let stop = Stop::new();
        stop.stop();
        let error = read_stream(&mut reader, &stop, &mut |_| {}).expect_err("a stop");
        assert!(error.downcast_ref::<Cancelled>().is_some(), "{error}");
    }

    #[test]
    fn a_finished_line_reports_what_the_turn_cost() {
        let line = r#"{"done":true,"prompt_eval_count":129,"eval_count":48}"#;
        assert_eq!(parse_counts(line), Some((129, 48)));
        assert_eq!(parse_counts(r#"{"done":false}"#), None);
        assert_eq!(parse_counts("not json"), None);
    }

    #[test]
    fn a_tool_call_names_the_tool_and_its_arguments() {
        // Ollama sends `arguments` as an object for some models and as a JSON string for
        // others; both have to read as one line.
        let object = r#"{"message":{"content":"","tool_calls":[{"function":{"name":"listar","arguments":{"todos":true}}}]}}"#;
        assert_eq!(
            parse_delta(object).expect("a tool line"),
            vec![ChatDelta::Tool("listar({\"todos\":true})".to_owned())]
        );
        let text = r#"{"message":{"content":"","tool_calls":[{"function":{"name":"listar","arguments":"{\"todos\":true}"}}]}}"#;
        assert_eq!(
            parse_delta(text).expect("a tool line"),
            vec![ChatDelta::Tool("listar({\"todos\":true})".to_owned())]
        );
    }

    #[test]
    fn a_finished_or_empty_line_carries_nothing_and_an_error_is_an_error() {
        assert!(parse_delta("").expect("empty").is_empty());
        assert!(parse_delta("[DONE]").expect("[DONE]").is_empty());
        assert!(
            parse_delta(r#"{"message":{"content":""},"done":true}"#)
                .expect("a done line")
                .is_empty()
        );
        let error = parse_delta(r#"{"error":"model 'x' not found"}"#).expect_err("an error");
        assert!(error.contains("not found"), "{error}");
    }
}
