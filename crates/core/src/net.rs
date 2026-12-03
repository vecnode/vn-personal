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

/// The RustScan argv for a target.
#[must_use]
pub fn rustscan_args(target: &str, is_subnet: bool) -> Vec<String> {
    let mut args = vec![
        "-a".to_owned(),
        target.to_owned(),
        "--greppable".to_owned(),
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
}
