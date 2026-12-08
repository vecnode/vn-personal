//! The local network port scan, in process.
//!
//! The plan, the workers, the timeout and the cancellation are [`vn_net::scan`]'s: a `/24`
//! keeps to the common ports so 254 dead hosts do not become 65,535 timeouts each, and one
//! named host gets every port. What lives here is the application's part — the lines the
//! activity log shows, and the outcome the worker reports.

use std::sync::atomic::AtomicBool;

use vn_core::output::LogEntry;
use vn_net::scan::{self, Found};
use vnp_core::state::JobOutcome;

/// How many connects run at once.
///
/// Enough to sweep a `/24` in a few rounds, and low enough that a scan does not exhaust the
/// ephemeral port range on a small machine.
const WORKERS: usize = 128;

/// Scan the local `/24`, a `/24` the caller named, or one host.
///
/// # Errors
///
/// The local address cannot be determined, the target cannot be resolved, or it is not a
/// `/24` or a single address.
pub fn scan(
    target: Option<String>,
    report: &mut dyn FnMut(LogEntry),
    cancel: &AtomicBool,
) -> anyhow::Result<JobOutcome> {
    let plan = scan::plan(target.as_deref()).map_err(|error| anyhow::anyhow!("{error}"))?;
    report(LogEntry::Info("[NET] Digitalização de portos em Rust".to_owned()));
    report(LogEntry::Info(format!(
        "[NET] Alvo: {} host(s) · {} porta(s)",
        plan.hosts().len(),
        plan.ports().len()
    )));
    if plan.is_subnet() {
        report(LogEntry::Info(
            "[NET] Âmbito: os portos comuns, para uma varredura rápida da rede.".to_owned(),
        ));
    } else {
        report(LogEntry::Info(
            "[NET] Âmbito: as 65535 portas deste host.".to_owned(),
        ));
    }
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(JobOutcome::Cancelled);
    }

    let found = scan::scan(&plan, WORKERS, plan.timeout(), cancel);
    for entry in &found {
        report_line(entry, report);
    }
    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
        Ok(JobOutcome::Cancelled)
    } else {
        Ok(JobOutcome::Ok)
    }
}

/// One result line per host, with its ports in one bracketed list.
fn report_line(entry: &Found, report: &mut dyn FnMut(LogEntry)) {
    let list = entry
        .ports
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");
    report(LogEntry::Info(format!("{} -> [{list}]", entry.host)));
}
