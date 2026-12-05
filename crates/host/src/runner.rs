//! One way to start a process: `vn_platform::runner`, in this application's error shape.
//!
//! Every child owns its own process group (a job object on Windows), so cancelling a job
//! or closing the window kills everything it spawned — a `docker build`, a `yt-dlp`, a
//! shell script — rather than leaving it orphaned. That policy, and the three entry points
//! that carry it, belong to the suite and are re-exported here.
//!
//! What stays in this file is the error type the rest of vnp-host already speaks. The
//! foundation returns `std::io::Error` (a program could not start) or [`RunError`] (a
//! program ran and failed); this crate's call sites are written against `anyhow`, with a
//! `.with_context(...)` on the interesting one. Mapping in one place keeps the platform
//! crate free of `anyhow` and keeps the call sites unchanged.

use std::time::Duration;

pub use vn_platform::runner::{
    CaptureError, Captured, RunError, available, capture_with as platform_capture_with, hide_console, kill,
    run_streaming,
};

/// Start a program without waiting for it and without a console window.
///
/// # Errors
///
/// The program could not be started.
pub fn spawn_detached(program: &str, args: &[String]) -> anyhow::Result<()> {
    vn_platform::runner::spawn_detached(program, args).map_err(anyhow::Error::from)
}

/// Run a program and return its standard output.
///
/// # Errors
///
/// The program cannot be started, or it exits unsuccessfully; the message carries its
/// standard error.
pub fn capture(program: &str, args: &[String]) -> anyhow::Result<String> {
    vn_platform::runner::capture(program, args).map_err(anyhow::Error::from)
}

/// Run a program with a deadline and a cap on each stream.
///
/// # Errors
///
/// The program cannot be started or waited for, or it outlives the deadline.
pub fn capture_with(
    program: &str,
    args: &[String],
    timeout: Duration,
    max_bytes: usize,
) -> anyhow::Result<Captured> {
    platform_capture_with(program, args, timeout, max_bytes).map_err(anyhow::Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_command_streams_and_succeeds() {
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut lines = Vec::new();
        let outcome = if cfg!(windows) {
            run_streaming(
                "cmd",
                &["/C".to_owned(), "echo hello".to_owned()],
                None,
                &[],
                &cancel,
                &mut |entry| lines.push(entry),
            )
        } else {
            run_streaming(
                "printf",
                &["hello\\n".to_owned()],
                None,
                &[],
                &cancel,
                &mut |entry| lines.push(entry),
            )
        };
        assert_eq!(outcome, vnp_core::state::JobOutcome::Ok);
        assert!(lines.iter().any(|entry| entry.text().contains("hello")));
    }

    #[test]
    fn a_failed_capture_is_an_anyhow_error_with_the_program_and_its_stderr() {
        // The adapter's whole job: the platform's typed error arrives as the `anyhow`
        // error the call sites already handle, with the sentence a person can read.
        let error = capture("vn-personal-definitely-not-a-program", &[]).expect_err("a missing program");
        assert!(error.to_string().contains("vn-personal-definitely-not-a-program"));
    }
}
