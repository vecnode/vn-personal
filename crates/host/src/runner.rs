//! One way to start a process.
//!
//! Every child owns its own process group (a job object on Windows), so cancelling a job
//! or closing the window kills everything it spawned — a `docker build`, a `yt-dlp`, a
//! shell script — rather than leaving it orphaned.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use command_group::{CommandGroup, GroupChild};
use vnp_core::output::{LogEntry, Stream, classify, strip_ansi};
use vnp_core::state::JobOutcome;

/// Run a program and stream each line through `report`.
///
/// The call blocks until the process ends or `cancel` is set; the window runs it on a
/// worker thread. A cancel kills the whole group and returns [`JobOutcome::Cancelled`].
pub fn run_streaming(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    env: &[(String, String)],
    cancel: &AtomicBool,
    report: &mut dyn FnMut(LogEntry),
) -> JobOutcome {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(directory) = cwd {
        command.current_dir(directory);
    }
    for (key, value) in env {
        command.env(key, value);
    }

    let mut child = match command.group_spawn() {
        Ok(child) => child,
        Err(error) => {
            let message = format!("could not start {program}: {error}");
            report(LogEntry::Error(message.clone()));
            return JobOutcome::Failed(message);
        }
    };

    let (sender, receiver) = mpsc::channel::<(Stream, String)>();
    if let Some(stdout) = child.inner().stdout.take() {
        let sender = sender.clone();
        std::thread::spawn(move || read_lines(stdout, Stream::Stdout, sender));
    }
    if let Some(stderr) = child.inner().stderr.take() {
        let sender = sender.clone();
        std::thread::spawn(move || read_lines(stderr, Stream::Stderr, sender));
    }
    drop(sender);

    let mut cancelled = false;
    loop {
        match receiver.recv_timeout(Duration::from_millis(120)) {
            Ok((stream, line)) => report(classify(stream, &strip_ansi(&line))),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) && !cancelled {
                    cancelled = true;
                    let _ = child.kill();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    if cancel.load(Ordering::Relaxed) {
        cancelled = true;
        let _ = child.kill();
    }
    let status = child.wait();
    if cancelled {
        return JobOutcome::Cancelled;
    }
    match status {
        Ok(status) if status.success() => JobOutcome::Ok,
        Ok(status) => {
            let message = format!("{program} exited with status {status}");
            report(LogEntry::Error(message.clone()));
            JobOutcome::Failed(message)
        }
        Err(error) => {
            let message = format!("could not wait for {program}: {error}");
            report(LogEntry::Error(message.clone()));
            JobOutcome::Failed(message)
        }
    }
}

fn read_lines(
    stream: impl std::io::Read + Send + 'static,
    kind: Stream,
    sender: mpsc::Sender<(Stream, String)>,
) {
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let Ok(line) = line else {
            break;
        };
        if sender.send((kind, line)).is_err() {
            break;
        }
    }
}

/// Run a program and return its standard output.
///
/// # Errors
///
/// The program cannot be started, or it exits unsuccessfully; the message carries its
/// standard error.
pub fn capture(program: &str, args: &[String]) -> anyhow::Result<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| anyhow::anyhow!("could not run {program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(anyhow::anyhow!(
            "{program} {} failed: {}",
            args.join(" "),
            stderr.trim()
        ))
    }
}

/// Whether a program answers `--version`.
#[must_use]
pub fn available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// Kill a group child, ignoring the error of a process that already ended.
pub fn kill(child: &mut GroupChild) {
    let _ = child.kill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_command_streams_and_succeeds() {
        let cancel = AtomicBool::new(false);
        let mut lines = Vec::new();
        let outcome = run_streaming(
            if cfg!(windows) { "cmd" } else { "printf" },
            &if cfg!(windows) {
                vec!["/C".to_owned(), "echo hello".to_owned()]
            } else {
                vec!["hello\\n".to_owned()]
            },
            None,
            &[],
            &cancel,
            &mut |entry| lines.push(entry),
        );
        assert_eq!(outcome, JobOutcome::Ok);
        assert!(lines.iter().any(|entry| entry.text().contains("hello")));
    }
}
