//! One line of process output, classified.
//!
//! The interface draws colour and tags; this module decides what a line *is*. Keeping the
//! decision here means the activity page, the CLI and the log file all agree about what
//! counts as an error — `stderr` is not one, because docker writes progress there.

/// Which stream a line arrived on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// One entry in the activity log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEntry {
    /// The command that produced the lines below it.
    Command(String),
    /// A neutral line the program itself wrote.
    Info(String),
    /// A failure.
    Error(String),
    /// Ordinary process output.
    Stdout(String),
    /// Process output on stderr that is not an error.
    Stderr(String),
    /// A line produced by an MCP tool call.
    Mcp(String),
}

impl LogEntry {
    /// The text, whatever kind of entry this is.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Command(text)
            | Self::Info(text)
            | Self::Error(text)
            | Self::Stdout(text)
            | Self::Stderr(text)
            | Self::Mcp(text) => text,
        }
    }

    /// Whether this entry is worth the alert colour.
    #[must_use]
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

/// The tag a line carries, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    /// `[DOCKER]`
    Docker,
    /// `[MCP]`
    Mcp,
    /// `[AI]` or `[OLLAMA]`
    Ai,
    /// `[SCRIPT]`
    Script,
    /// `[BIB]`
    Bib,
    /// `[NET]`
    Net,
}

/// The tag a line begins with.
#[must_use]
pub fn tag(text: &str) -> Option<Tag> {
    let text = text.trim_start();
    if text.starts_with("[DOCKER]") {
        Some(Tag::Docker)
    } else if text.starts_with("[MCP") {
        Some(Tag::Mcp)
    } else if text.starts_with("[AI]") || text.starts_with("[OLLAMA]") {
        Some(Tag::Ai)
    } else if text.starts_with("[SCRIPT]") {
        Some(Tag::Script)
    } else if text.starts_with("[BIB]") {
        Some(Tag::Bib)
    } else if text.starts_with("[NET]") {
        Some(Tag::Net)
    } else {
        None
    }
}

/// Classify one line from a child process.
#[must_use]
pub fn classify(stream: Stream, line: &str) -> LogEntry {
    let trimmed = line.trim_start();
    if trimmed.starts_with("[ERROR]") || trimmed.starts_with("[FAIL]") {
        return LogEntry::Error(line.to_owned());
    }
    if trimmed.starts_with("[MCP") {
        return LogEntry::Mcp(line.to_owned());
    }
    match stream {
        Stream::Stdout => LogEntry::Stdout(line.to_owned()),
        Stream::Stderr => LogEntry::Stderr(line.to_owned()),
    }
}

/// Whether a stderr line is progress rather than a failure.
///
/// Docker writes build progress and pull percentages to stderr; painting every one of
/// them red would make a healthy build look broken. The word is the signal: a line that
/// announces itself as information, a warning or an OK is not an error.
#[must_use]
pub fn is_non_error_stderr_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        // BuildKit's progress lines are all `#12 0.4 …`.
        return true;
    }
    for prefix in [
        "[INFO]",
        "[WARNING]",
        "[WARN]",
        "[OK]",
        "[DOCKER]",
        "[MCP",
        "[AI]",
        "[OLLAMA]",
        "[SCRIPT]",
        "[BIB]",
        "[NET]",
    ] {
        if trimmed.starts_with(prefix) {
            return true;
        }
    }
    false
}

/// Split a chunk of process output into lines, keeping the last partial line.
#[must_use]
pub fn split_chunk(chunk: &str) -> (Vec<String>, String) {
    let mut parts: Vec<String> = chunk.split('\n').map(str::to_owned).collect();
    let tail = parts.pop().unwrap_or_default();
    let parts = parts
        .into_iter()
        .map(|line| line.strip_suffix('\r').map_or(line.clone(), str::to_owned))
        .collect();
    (parts, tail)
}

/// Remove ANSI escape sequences from one line.
///
/// Docker and some build tools colour their output even when stdout is a pipe. A terminal
/// would interpret the sequences; an egui label would print them.
#[must_use]
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' {
            out.push(character);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                chars.next();
                for next in chars.by_ref() {
                    if next == '\u{7}' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stderr_progress_is_not_an_error() {
        assert!(is_non_error_stderr_line("[INFO] pulling"));
        assert!(is_non_error_stderr_line("#12 0.4 building"));
        assert!(!is_non_error_stderr_line("error: no such image"));
    }

    #[test]
    fn ansi_is_removed() {
        assert_eq!(strip_ansi("\u{1b}[32mok\u{1b}[0m"), "ok");
    }

    #[test]
    fn the_last_partial_line_is_not_lost() {
        let (lines, tail) = split_chunk("one\ntwo\nthr");
        assert_eq!(lines, vec!["one", "two"]);
        assert_eq!(tail, "thr");
    }

    #[test]
    fn a_failure_is_a_failure() {
        assert!(matches!(
            classify(Stream::Stdout, "[ERROR] docker is not running"),
            LogEntry::Error(_)
        ));
    }
}
