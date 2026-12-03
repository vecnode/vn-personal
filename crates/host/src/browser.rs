//! Opening a URL or a folder in whatever the machine already uses.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use vnp_core::settings::BrowserPreference;

/// Open a URL.
///
/// Chrome is preferred when the person asked for it and it is installed; the OS default
/// is the fallback. A missing browser is a sentence, not a panic.
///
/// # Errors
///
/// No browser could be started.
pub fn open_url(url: &str, preference: BrowserPreference) -> anyhow::Result<()> {
    if preference == BrowserPreference::Chrome
        && let Some(chrome) = chrome_path()
    {
        spawn(&chrome, &[url])?;
        return Ok(());
    }
    open_default(url)
}

/// Open a file or a folder with the OS handler.
///
/// # Errors
///
/// No handler could be started.
pub fn open_path(path: &Path) -> anyhow::Result<()> {
    open_default(&path.display().to_string())
}

/// Reveal a file in the OS file manager.
///
/// # Errors
///
/// No file manager could be started.
pub fn reveal(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        spawn("explorer", &[&format!("/select,{}", path.display())])
    }
    #[cfg(not(target_os = "windows"))]
    {
        let folder = path.parent().unwrap_or(path);
        open_path(folder)
    }
}

/// The Chrome executable, when it is installed.
#[must_use]
pub fn chrome_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let candidates = [
            std::env::var("ProgramFiles").ok().map(|root| {
                PathBuf::from(root)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe")
            }),
            std::env::var("ProgramFiles(x86)").ok().map(|root| {
                PathBuf::from(root)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe")
            }),
            std::env::var("LOCALAPPDATA").ok().map(|root| {
                PathBuf::from(root)
                    .join("Google")
                    .join("Chrome")
                    .join("Application")
                    .join("chrome.exe")
            }),
        ];
        candidates.into_iter().flatten().find(|path| path.exists())
    }
    #[cfg(target_os = "linux")]
    {
        for candidate in [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
        ] {
            if which(candidate) {
                return Some(PathBuf::from(candidate));
            }
        }
        None
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// The OS default opener.
fn open_default(target: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        spawn("cmd", &["/C", "start", "", target])
    }
    #[cfg(target_os = "linux")]
    {
        if spawn("xdg-open", &[target]).is_ok() {
            return Ok(());
        }
        Err(anyhow::anyhow!("no browser or xdg-open was found"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = target;
        Err(anyhow::anyhow!(
            "opening a browser is not supported on this platform"
        ))
    }
}

fn spawn(program: impl AsRef<Path>, args: &[&str]) -> anyhow::Result<()> {
    let program = program.as_ref();
    let program_text = program.display().to_string();
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("could not start {program_text}: {error}"))
}

#[cfg(target_os = "linux")]
fn which(program: &str) -> bool {
    Command::new("which")
        .arg(program)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
