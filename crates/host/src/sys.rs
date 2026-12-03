//! One snapshot of the machine, through `sysinfo`.

use sysinfo::{Disks, System};
use vnp_core::state::SysFacts;

/// Read the host's facts.
#[must_use]
pub fn facts() -> SysFacts {
    let mut system = System::new_all();
    system.refresh_all();
    let disks = Disks::new_with_refreshed_list();
    let disk_total = disks.iter().map(|disk| disk.total_space()).sum();
    let disk_available = disks.iter().map(|disk| disk.available_space()).sum();
    SysFacts {
        host: System::host_name().unwrap_or_else(|| "unknown".to_owned()),
        os: format!(
            "{} {}",
            System::name().unwrap_or_else(|| "unknown".to_owned()),
            System::os_version().unwrap_or_default()
        )
        .trim()
        .to_owned(),
        kernel: System::kernel_version().unwrap_or_else(|| "unknown".to_owned()),
        cpu_cores: system.cpus().len(),
        ram_total: system.total_memory(),
        ram_used: system.used_memory(),
        disk_total,
        disk_available,
    }
}
