//! The local network port scan, through RustScan.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::atomic::AtomicBool;

use anyhow::{Context, bail};
use vnp_core::output::LogEntry;
use vnp_core::state::JobOutcome;

use crate::runner;

/// Scan with RustScan, streaming its output.
///
/// # Errors
///
/// RustScan is not installed, or the local address cannot be determined.
pub fn scan(
    target: Option<String>,
    report: &mut dyn FnMut(LogEntry),
    cancel: &AtomicBool,
) -> anyhow::Result<JobOutcome> {
    let (addresses, is_subnet) = match target {
        Some(target) => (target, false),
        None => (vnp_core::net::subnet_24(local_ipv4()?), true),
    };
    if !runner::available("rustscan") {
        bail!(
            "O RustScan não está instalado. Instala-o com: cargo install rustscan (os \
             lançadores fazem-no por ti)."
        );
    }
    let args = vnp_core::net::rustscan_args(&addresses, is_subnet);
    report(LogEntry::Info("[NET] Digitalização de portos".to_owned()));
    report(LogEntry::Info(format!("[NET] Alvo: {addresses}")));
    if is_subnet {
        report(LogEntry::Info(
            "[NET] Âmbito: os portos comuns, para uma varredura rápida da rede.".to_owned(),
        ));
    } else {
        report(LogEntry::Info(
            "[NET] Âmbito: as 65535 portas deste host.".to_owned(),
        ));
    }
    report(LogEntry::Info(format!("[NET] rustscan {}", args.join(" "))));
    Ok(runner::run_streaming(
        "rustscan",
        &args,
        None,
        &[],
        cancel,
        report,
    ))
}

/// The primary local IPv4 address.
///
/// A UDP socket connected toward a public address sends nothing; it makes the OS choose
/// the outbound interface, whose address is then read back.
///
/// # Errors
///
/// No outbound IPv4 interface could be determined.
pub fn local_ipv4() -> anyhow::Result<[u8; 4]> {
    let socket = UdpSocket::bind("0.0.0.0:0").context("could not bind a UDP socket")?;
    socket
        .connect("1.1.1.1:80")
        .context("could not choose an outbound interface")?;
    match socket.local_addr()?.ip() {
        IpAddr::V4(Ipv4Addr { .. }) => match socket.local_addr()?.ip() {
            IpAddr::V4(address) => Ok(address.octets()),
            IpAddr::V6(_) => bail!("the local address is IPv6; pass an explicit target"),
        },
        IpAddr::V6(_) => bail!("the local address is IPv6; pass an explicit target"),
    }
}
