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

use std::net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use sysinfo::{InterfaceOperationalState, Networks};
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
    let started = Instant::now();
    let mut report = Connectivity::default();
    let networks = Networks::new_with_refreshed_list();
    for (name, data) in &networks {
        report.received = report.received.saturating_add(data.total_received());
        report.transmitted = report.transmitted.saturating_add(data.total_transmitted());
        report.packets_received = report
            .packets_received
            .saturating_add(data.total_packets_received());
        report.packets_transmitted = report
            .packets_transmitted
            .saturating_add(data.total_packets_transmitted());
        report.errors = report
            .errors
            .saturating_add(data.total_errors_on_received())
            .saturating_add(data.total_errors_on_transmitted());
        let addresses = usable_addresses(data);
        // An interface with no address and no traffic is not part of the answer.
        if addresses.is_empty() && data.total_received() == 0 {
            continue;
        }
        report.adapters.push(Adapter {
            name: name.clone(),
            addresses,
            up: matches!(data.operational_state(), InterfaceOperationalState::Up),
            mtu: data.mtu(),
            mac: data.mac_address().to_string(),
            received: data.total_received(),
            transmitted: data.total_transmitted(),
        });
    }
    report.adapters.sort_by(|left, right| left.name.cmp(&right.name));
    report.dns = resolve_any();
    report.probes = probe_all();
    report.elapsed_ms = elapsed_ms(started);
    report
}

/// Every address an interface holds that a person would recognise.
///
/// Windows lists a link-local IPv6 address for every interface, and a Wi-Fi card can hold
/// four addresses at once; the first one is rarely the LAN address. The global IPv4
/// addresses come first, then the global IPv6 ones, and only then the link-local pair —
/// all of them, because "which address is this machine on" has more than one answer.
fn usable_addresses(data: &sysinfo::NetworkData) -> Vec<String> {
    let mut global_v4 = Vec::new();
    let mut global_v6 = Vec::new();
    let mut link_v4 = Vec::new();
    let mut link_v6 = Vec::new();
    for network in data.ip_networks() {
        match network.addr {
            IpAddr::V4(address) if address.is_loopback() => {}
            IpAddr::V4(address) if address.is_link_local() => link_v4.push(address.to_string()),
            IpAddr::V4(address) => global_v4.push(address.to_string()),
            IpAddr::V6(address) if address.is_loopback() => {}
            IpAddr::V6(address) if is_link_local_v6(address) => link_v6.push(address.to_string()),
            IpAddr::V6(address) => global_v6.push(address.to_string()),
        }
    }
    let mut addresses = Vec::new();
    for mut group in [global_v4, global_v6, link_v4, link_v6] {
        group.sort();
        addresses.extend(group);
    }
    addresses.dedup();
    addresses
}

/// Whether an IPv6 address is in `fe80::/10`, which is the link-local range.
fn is_link_local_v6(address: Ipv6Addr) -> bool {
    (address.segments()[0] & 0xffc0) == 0xfe80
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
