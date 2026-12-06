//! The local network port scan, in process.
//!
//! A TCP connect is the whole probe. A subnet sweep keeps to the common ports so 254 dead
//! hosts do not turn into 65,535 timeouts; a single host gets every port. The threads are
//! bounded, the timeout is short, and a cancel stops the next connect.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, bail};
use vn_core::output::LogEntry;
use vnp_core::state::JobOutcome;

/// The ports the scan actually probes for a subnet.
const SUBNET_PORTS: &str = vnp_core::net::COMMON_PORTS;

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
    let (hosts, ports, is_subnet) = plan(target)?;
    report(LogEntry::Info("[NET] Digitalização de portos em Rust".to_owned()));
    report(LogEntry::Info(format!(
        "[NET] Alvo: {} host(s) · {} porta(s)",
        hosts.len(),
        ports.len()
    )));
    if is_subnet {
        report(LogEntry::Info(
            "[NET] Âmbito: os portos comuns, para uma varredura rápida da rede.".to_owned(),
        ));
    } else {
        report(LogEntry::Info(
            "[NET] Âmbito: as 65535 portas deste host.".to_owned(),
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(JobOutcome::Cancelled);
    }

    let timeout = if is_subnet {
        Duration::from_millis(300)
    } else {
        Duration::from_millis(400)
    };
    let (sender, receiver) = mpsc::channel();
    let port_list = &ports;
    std::thread::scope(|scope| {
        if is_subnet {
            for address in &hosts {
                let sender = sender.clone();
                scope.spawn(move || {
                    let open = probe(*address, port_list, timeout, cancel);
                    if !open.is_empty() {
                        let _ = sender.send((*address, open));
                    }
                });
            }
        } else {
            let address = hosts[0];
            let chunks = port_list.len().div_ceil(256).max(1);
            for chunk in port_list.chunks(chunks) {
                let sender = sender.clone();
                scope.spawn(move || {
                    let open = probe(address, chunk, timeout, cancel);
                    if !open.is_empty() {
                        let _ = sender.send((address, open));
                    }
                });
            }
        }
    });
    drop(sender);

    let mut found: BTreeMap<IpAddr, Vec<u16>> = BTreeMap::new();
    for (address, ports) in receiver {
        found.entry(address).or_default().extend(ports);
    }
    for (address, mut ports) in found {
        ports.sort_unstable();
        ports.dedup();
        let list = ports.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
        report(LogEntry::Info(format!("{address} -> [{list}]")));
    }
    if cancel.load(Ordering::Relaxed) {
        Ok(JobOutcome::Cancelled)
    } else {
        Ok(JobOutcome::Ok)
    }
}

/// Resolve the target into hosts and the ports to probe.
fn plan(target: Option<String>) -> anyhow::Result<(Vec<IpAddr>, Vec<u16>, bool)> {
    match target {
        None => {
            let local = local_ipv4()?;
            let mut hosts = Vec::with_capacity(254);
            for last in 1..=254 {
                hosts.push(IpAddr::V4(Ipv4Addr::new(local[0], local[1], local[2], last)));
            }
            Ok((hosts, parse_ports(SUBNET_PORTS), true))
        }
        Some(target) if target.ends_with("/24") => {
            let base = target.trim_end_matches("/24");
            let address: Ipv4Addr = base
                .parse()
                .with_context(|| format!("not an IPv4 /24: {target}"))?;
            let octets = address.octets();
            let mut hosts = Vec::with_capacity(254);
            for last in 1..=254 {
                hosts.push(IpAddr::V4(Ipv4Addr::new(octets[0], octets[1], octets[2], last)));
            }
            Ok((hosts, parse_ports(SUBNET_PORTS), true))
        }
        Some(target) => {
            let mut addresses: Vec<IpAddr> = (target.as_str(), 0)
                .to_socket_addrs()
                .with_context(|| format!("could not resolve {target}"))?
                .map(|address| address.ip())
                .collect();
            addresses.sort_unstable();
            addresses.dedup();
            let Some(address) = addresses.into_iter().next() else {
                bail!("{target} did not resolve to an address");
            };
            Ok((vec![address], (1..=65535).collect(), false))
        }
    }
}

fn parse_ports(list: &str) -> Vec<u16> {
    list.split(',')
        .filter_map(|port| port.trim().parse().ok())
        .collect()
}

fn probe(address: IpAddr, ports: &[u16], timeout: Duration, cancel: &AtomicBool) -> Vec<u16> {
    let mut open = Vec::new();
    for port in ports {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if TcpStream::connect_timeout(&SocketAddr::new(address, *port), timeout).is_ok() {
            open.push(*port);
        }
    }
    open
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
        IpAddr::V4(address) => Ok(address.octets()),
        IpAddr::V6(_) => bail!("the local address is IPv6; pass an explicit target"),
    }
}
