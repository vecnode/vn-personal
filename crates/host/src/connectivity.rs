//! The internet check, in this process rather than in a shell script.
//!
//! Three signals, none of them a payload:
//!
//! - the interfaces the machine holds, with their addresses and the traffic counters the
//!   system keeps for them;
//! - whether a name resolves, through the system resolver, for two well-known names;
//! - whether a public endpoint accepts a TCP connection, for three of them, with a
//!   timeout, so a black-holed route ends the check instead of hanging it.
//!
//! There is no ping here on purpose: ICMP needs a raw socket or a platform echo API, and
//! the app may not use either. A TCP handshake answers the same question — "does a packet
//! get there and back?" — without a privilege, a payload, or a dependency.

use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use sysinfo::Networks;
use vnp_core::net::{Adapter, Connectivity, DnsAnswer, Probe};

/// The public endpoints a probe tries, in order. One is enough to be reachable; all
/// three failing is the signal.
const PROBES: [&str; 3] = ["1.1.1.1:443", "8.8.8.8:53", "1.1.1.1:53"];

/// The names the lookup asks for, in order: the second only when the first is refused.
const NAMES: [&str; 2] = ["www.microsoft.com", "one.one.one.one"];

/// How long one probe may take before the route is called black.
const PROBE_TIMEOUT: Duration = Duration::from_millis(1_500);

/// Run the whole check.
#[must_use]
pub fn check() -> Connectivity {
    let mut report = Connectivity::default();
    let networks = Networks::new_with_refreshed_list();
    for (name, data) in &networks {
        report.received = report.received.saturating_add(data.total_received());
        report.transmitted = report.transmitted.saturating_add(data.total_transmitted());
        let address = usable_address(data);
        // An interface with no address and no traffic is not part of the answer.
        if address.is_none() && data.total_received() == 0 {
            continue;
        }
        report.adapters.push(Adapter {
            name: name.clone(),
            address: address.map(|address| address.to_string()),
        });
    }
    report.adapters.sort_by(|left, right| left.name.cmp(&right.name));
    report.dns = resolve_any();
    report.probes = probe_all();
    report
}

/// The address a person would recognise for an interface.
///
/// Windows lists a link-local IPv6 address for every interface, and a Wi-Fi card can hold
/// four addresses at once; the first one is rarely the LAN address. The IPv4 address is
/// the one to name, and a link-local IPv6 is a last resort.
fn usable_address(data: &sysinfo::NetworkData) -> Option<IpAddr> {
    let addresses: Vec<IpAddr> = data.ip_networks().iter().map(|network| network.addr).collect();
    let ipv4 = addresses.iter().copied().find(
        |address| matches!(address, IpAddr::V4(address) if !address.is_loopback() && !address.is_link_local()),
    );
    ipv4.or_else(|| {
        addresses.into_iter().find(|address| match address {
            IpAddr::V6(address) => !address.is_loopback() && (address.segments()[0] & 0xffc0) != 0xfe80,
            IpAddr::V4(_) => false,
        })
    })
}

/// Resolve the first name that answers, timing the lookup.
fn resolve_any() -> Option<DnsAnswer> {
    for host in NAMES {
        let started = Instant::now();
        let Ok(addresses) = (host, 443u16).to_socket_addrs() else {
            continue;
        };
        let mut list: Vec<String> = addresses.map(|address| address.ip().to_string()).collect();
        list.sort();
        list.dedup();
        if list.is_empty() {
            continue;
        }
        return Some(DnsAnswer {
            host: host.to_owned(),
            addresses: list,
            milliseconds: elapsed_ms(started),
        });
    }
    None
}

/// Connect to every probe endpoint, keeping the time each one took.
fn probe_all() -> Vec<Probe> {
    PROBES
        .iter()
        .map(|target| {
            let started = Instant::now();
            let ok = target
                .parse::<SocketAddr>()
                .is_ok_and(|address| TcpStream::connect_timeout(&address, PROBE_TIMEOUT).is_ok());
            Probe {
                target: (*target).to_owned(),
                ok,
                milliseconds: elapsed_ms(started),
            }
        })
        .collect()
}

/// Milliseconds since an instant, saturating rather than wrapping.
fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}
