//! One snapshot of the machine: `vn_sys`'s, in the shape this application's page draws.
//!
//! `vn_sys::snapshot` is the suite's single reading of the host — the operating system, the
//! architecture, the name, the processors and the memory, taken once. What is left here is
//! the page's own shape ([`SysFacts`]) and the two facts the foundation does not carry:
//! the kernel version and the disk totals. System facts and a disk list are separate
//! questions, and only this application's page asks the second one.

use sysinfo::{Disks, System};
use vnp_core::state::SysFacts;

/// Read the host's facts.
#[must_use]
pub fn facts() -> SysFacts {
    let facts = vn_sys::snapshot();
    let disks = Disks::new_with_refreshed_list();
    let disk_total = disks.iter().map(|disk| disk.total_space()).sum();
    let disk_available = disks.iter().map(|disk| disk.available_space()).sum();
    let os = match &facts.os_version {
        Some(version) if !version.is_empty() => format!("{} {version}", facts.os),
        _ => facts.os.clone(),
    };
    SysFacts {
        host: facts.hostname.unwrap_or_else(|| "unknown".to_owned()),
        os: os.trim().to_owned(),
        kernel: System::kernel_version().unwrap_or_else(|| "unknown".to_owned()),
        cpu_cores: facts.cpus,
        ram_total: facts.memory_total,
        ram_used: facts.memory_used,
        disk_total,
        disk_available,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_names_the_machine_it_runs_on() {
        let facts = facts();
        assert!(!facts.host.is_empty());
        assert!(!facts.os.is_empty());
        assert!(facts.cpu_cores >= 1);
        assert!(facts.ram_total > 0);
        assert!(facts.disk_total >= facts.disk_available);
    }
}
