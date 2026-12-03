//! The port scan's fixed vocabulary.

/// The ports a subnet sweep covers.
///
/// RustScan has no host discovery, so sweeping all 65,535 ports across a /24 spends
/// minutes timing out on dead hosts. These are the services that usually matter,
/// including Ollama's 11434.
pub const COMMON_PORTS: &str = "21,22,23,25,53,80,110,111,135,139,143,443,445,587,\
993,995,1433,1723,3000,3306,3389,5000,5432,5900,6379,8000,8080,8443,8888,9000,\
9090,11434,27017";

/// The local `/24` for an IPv4 address, as CIDR.
#[must_use]
pub fn subnet_24(address: [u8; 4]) -> String {
    format!("{}.{}.{}.0/24", address[0], address[1], address[2])
}

/// One host RustScan reported, with the ports that answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenHost {
    /// The address or name exactly as RustScan printed it.
    pub host: String,
    /// The open ports, in the order RustScan reported them.
    pub ports: Vec<u16>,
}

impl OpenHost {
    /// The ports as one line: `22, 80, 443`.
    #[must_use]
    pub fn port_list(&self) -> String {
        self.ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Parse RustScan's greppable output: one `host -> [port, port]` line per host.
///
/// Everything else — the application's own `[NET]` lines, the banner, an error — is not
/// a result and is skipped, so the page can show a table instead of a log.
#[must_use]
pub fn parse_greppable(lines: &[String]) -> Vec<OpenHost> {
    let mut hosts = Vec::new();
    for line in lines {
        let Some((host, ports)) = line.split_once(" -> ") else {
            continue;
        };
        let ports = ports.trim().trim_start_matches('[').trim_end_matches(']');
        let ports: Vec<u16> = ports
            .split(',')
            .filter_map(|port| port.trim().parse().ok())
            .collect();
        let host = host.trim();
        if host.is_empty() || ports.is_empty() {
            continue;
        }
        hosts.push(OpenHost {
            host: host.to_owned(),
            ports,
        });
    }
    hosts
}

/// The RustScan argv for a target.
#[must_use]
pub fn rustscan_args(target: &str, is_subnet: bool) -> Vec<String> {
    let mut args = vec![
        "-a".to_owned(),
        target.to_owned(),
        "--greppable".to_owned(),
        "--no-banner".to_owned(),
        "--scripts".to_owned(),
        "none".to_owned(),
        "--tries".to_owned(),
        "1".to_owned(),
    ];
    if is_subnet {
        args.push("--timeout".to_owned());
        args.push("800".to_owned());
        args.push("-p".to_owned());
        args.push(COMMON_PORTS.to_owned());
    } else {
        args.push("--timeout".to_owned());
        args.push("1500".to_owned());
    }
    args
}

/// One network interface, as the connectivity check reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    /// The name the system gives the interface.
    pub name: String,
    /// The first non-loopback address it holds, when it has one.
    pub address: Option<String>,
}

/// A name the connectivity check resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsAnswer {
    /// The name that was asked for.
    pub host: String,
    /// The addresses that came back, as text, sorted and without repeats.
    pub addresses: Vec<String>,
    /// How long the lookup took, in milliseconds.
    pub milliseconds: u64,
}

/// One TCP probe to a public endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The endpoint, as `1.1.1.1:443`.
    pub target: String,
    /// Whether the connection was made before the timeout.
    pub ok: bool,
    /// How long it took, in milliseconds — the timeout when it did not answer.
    pub milliseconds: u64,
}

/// What the connectivity check concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Verdict {
    /// Nothing answered and no name resolved.
    #[default]
    Offline,
    /// Names resolve, but no endpoint answered: a firewall or a route problem.
    DnsOnly,
    /// An endpoint answered, but names do not resolve: a DNS problem.
    ReachOnly,
    /// Both signals are healthy.
    Online,
}

impl Verdict {
    /// The sentence a person reads.
    #[must_use]
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Online => "Ligado à internet.",
            Self::DnsOnly => "Os nomes resolvem, mas nada responde: firewall ou encaminhamento.",
            Self::ReachOnly => "A rede responde, mas os nomes não resolvem: DNS.",
            Self::Offline => "Sem ligação à internet.",
        }
    }

    /// Whether the connection is fully usable.
    #[must_use]
    pub fn is_online(self) -> bool {
        matches!(self, Self::Online)
    }
}

/// The whole answer the internet check reports.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Connectivity {
    /// Every interface worth naming.
    pub adapters: Vec<Adapter>,
    /// The name lookup, when one succeeded.
    pub dns: Option<DnsAnswer>,
    /// The probes, whether they answered or not.
    pub probes: Vec<Probe>,
    /// Bytes received on every interface since the system started.
    pub received: u64,
    /// Bytes transmitted on every interface since the system started.
    pub transmitted: u64,
}

impl Connectivity {
    /// Whether any probe answered.
    #[must_use]
    pub fn reachable(&self) -> bool {
        self.probes.iter().any(|probe| probe.ok)
    }

    /// The interfaces that hold an address.
    #[must_use]
    pub fn connected_adapters(&self) -> usize {
        self.adapters
            .iter()
            .filter(|adapter| adapter.address.is_some())
            .count()
    }

    /// Whether a person could use this connection.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        classify(self.dns.is_some(), self.reachable())
    }
}

/// The verdict from the two signals: a name resolved, an endpoint answered.
#[must_use]
pub fn classify(dns_ok: bool, reach_ok: bool) -> Verdict {
    match (dns_ok, reach_ok) {
        (true, true) => Verdict::Online,
        (true, false) => Verdict::DnsOnly,
        (false, true) => Verdict::ReachOnly,
        (false, false) => Verdict::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subnet_sweep_is_bounded_to_the_common_ports() {
        let args = rustscan_args("192.168.1.0/24", true);
        assert!(args.iter().any(|argument| argument == COMMON_PORTS));
        assert!(args.iter().any(|argument| argument == "--greppable"));
    }

    #[test]
    fn a_single_host_gets_the_full_scan() {
        let args = rustscan_args("10.0.0.5", false);
        assert!(!args.iter().any(|argument| argument == "-p"));
    }

    #[test]
    fn the_subnet_keeps_three_octets() {
        assert_eq!(subnet_24([10, 1, 2, 77]), "10.1.2.0/24");
    }

    #[test]
    fn greppable_output_becomes_one_row_per_host() {
        let lines = vec![
            "[NET] Open port scan".to_owned(),
            "192.168.1.10 -> [22,80,443]".to_owned(),
            "192.168.1.20 -> []".to_owned(),
            "192.168.1.30 -> [8080]".to_owned(),
        ];
        let hosts = parse_greppable(&lines);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[0].host, "192.168.1.10");
        assert_eq!(hosts[0].ports, vec![22, 80, 443]);
        assert_eq!(hosts[0].port_list(), "22, 80, 443");
        assert_eq!(hosts[1].port_list(), "8080");
    }

    #[test]
    fn a_line_that_is_not_a_result_is_skipped() {
        let lines = vec![
            "the scan was interrupted".to_owned(),
            "-> [80]".to_owned(),
            "host -> [not-a-port]".to_owned(),
        ];
        assert!(parse_greppable(&lines).is_empty());
    }

    #[test]
    fn the_two_signals_name_the_four_verdicts() {
        assert_eq!(classify(true, true), Verdict::Online);
        assert_eq!(classify(true, false), Verdict::DnsOnly);
        assert_eq!(classify(false, true), Verdict::ReachOnly);
        assert_eq!(classify(false, false), Verdict::Offline);
        assert!(Verdict::Online.is_online());
        assert!(!Verdict::DnsOnly.is_online());
    }

    #[test]
    fn a_report_reaches_its_verdict_from_what_it_holds() {
        let probe = Probe {
            target: "1.1.1.1:443".to_owned(),
            ok: true,
            milliseconds: 12,
        };
        let answer = DnsAnswer {
            host: "www.microsoft.com".to_owned(),
            addresses: vec!["20.76.201.171".to_owned()],
            milliseconds: 6,
        };
        let mut report = Connectivity {
            probes: vec![probe],
            dns: Some(answer),
            ..Connectivity::default()
        };
        assert!(report.reachable());
        assert_eq!(report.verdict(), Verdict::Online);

        report.dns = None;
        assert_eq!(report.verdict(), Verdict::ReachOnly);

        report.probes[0].ok = false;
        assert_eq!(report.verdict(), Verdict::Offline);
    }
}
