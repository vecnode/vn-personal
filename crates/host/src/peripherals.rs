//! The connected peripherals.
//!
//! The platform's own device lister does the enumeration — `pnputil` on Windows, `lsusb`
//! on Linux — and [`vnp_core::peripherals`] turns its text into typed rows. Reading PnP
//! through the SetupAPI would mean FFI, which this workspace forbids.

use vnp_core::peripherals::Device;
#[cfg(target_os = "linux")]
use vnp_core::peripherals::parse_lsusb;
#[cfg(target_os = "windows")]
use vnp_core::peripherals::parse_pnputil;

#[cfg(any(target_os = "windows", target_os = "linux"))]
use crate::runner;

/// Read every connected peripheral this host can enumerate.
///
/// # Errors
///
/// The platform's device tool is missing, or it could not be run.
pub fn check() -> anyhow::Result<Vec<Device>> {
    #[cfg(target_os = "windows")]
    {
        let text = runner::capture("pnputil", &["/enum-devices".to_owned(), "/connected".to_owned()])
            .map_err(|error| anyhow::anyhow!("pnputil não respondeu: {error}"))?;
        Ok(parse_pnputil(&text))
    }
    #[cfg(target_os = "linux")]
    {
        let text = runner::capture("lsusb", &[])
            .map_err(|error| anyhow::anyhow!("lsusb não respondeu (instala usbutils): {error}"))?;
        Ok(parse_lsusb(&text))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        anyhow::bail!("este sistema não tem uma lista de periféricos implementada")
    }
}
