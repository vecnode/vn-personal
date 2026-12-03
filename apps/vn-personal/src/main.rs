//! vn-personal — one window for documents, downloads and the machine they live on.

#![warn(missing_docs)]
#![forbid(unsafe_code)]
#![allow(unreachable_pub)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod worker;

use vnp_core::settings::AppConfig;
use vnp_host::instance::InstanceGuard;
use vnp_host::paths::Paths;
use vnp_host::store;
use vnp_ui::Page;

/// The application icon is square and this many pixels on a side.
const ICON_SIDE: u32 = 64;

fn main() -> eframe::Result<()> {
    let page = arg_value("--page").and_then(|slug| Page::from_slug(&slug));
    if let Some(slug) = arg_value("--page")
        && page.is_none()
    {
        eprintln!("vn-personal: unknown page `{slug}`");
    }
    if std::env::args_os().any(|argument| argument.to_string_lossy() == "--version") {
        println!("vn-personal {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let paths = Paths::resolve(None, None);
    if std::env::args_os().any(|argument| argument.to_string_lossy() == "--diagnose") {
        diagnose(&paths);
        return Ok(());
    }

    let loaded = store::load_or_init(&paths);
    let (mut config, config_error) = match loaded {
        Ok(loaded) => (loaded.config, None),
        Err(error) => (AppConfig::default(), Some(error.to_string())),
    };
    if let Some(theme) = arg_value("--theme") {
        config.ui.theme = if theme.eq_ignore_ascii_case("dark") {
            vnp_core::settings::Theme::Dark
        } else {
            vnp_core::settings::Theme::Light
        };
    }

    // One window per data folder. A second launch asks the first to come forward and
    // exits. `--page` is the screenshot mode and deliberately skips the lock, so several
    // pages can be photographed side by side.
    let guard = if page.is_some() {
        None
    } else {
        match InstanceGuard::acquire(&paths.data_dir) {
            Ok(guard) => Some(guard),
            Err(error) => {
                eprintln!("vn-personal: {error}");
                let _ = vnp_host::instance::request_wake(&paths.data_dir);
                return Ok(());
            }
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("vn-personal {}", env!("CARGO_PKG_VERSION")))
            .with_app_id("vn-personal")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([980.0, 760.0])
            .with_icon(egui::IconData {
                rgba: vnp_ui::brand::icon_rgba(),
                width: ICON_SIDE,
                height: ICON_SIDE,
            }),
        ..Default::default()
    };

    eframe::run_native(
        "vn-personal",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                cc,
                paths,
                config,
                page,
                guard,
                config_error,
            )))
        }),
    )
}

fn arg_value(flag: &str) -> Option<String> {
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if argument == flag {
            return arguments.next();
        }
        if let Some(value) = argument.strip_prefix(&format!("{flag}=")) {
            return Some(value.to_owned());
        }
    }
    None
}

fn diagnose(paths: &Paths) {
    println!("vn-personal {}", env!("CARGO_PKG_VERSION"));
    println!("host:    {} {}", std::env::consts::OS, std::env::consts::ARCH);
    println!("config:  {}", paths.config_file.display());
    println!("data:    {}", paths.data_dir.display());
    println!(
        "repo:    {}",
        paths
            .repo_root
            .as_ref()
            .map_or_else(|| "not found".to_owned(), |path| path.display().to_string())
    );
    match store::load_or_init(paths) {
        Ok(loaded) => println!(
            "loaded:  {} table(s)",
            loaded.config.to_toml().map_or(0, |text| text.lines().count())
        ),
        Err(error) => println!("loaded:  {error}"),
    }
    match vnp_host::docker::daemon_up() {
        Ok(()) => println!("docker:  answering"),
        Err(error) => println!("docker:  {error}"),
    }
    println!(
        "whoami:  {}",
        vnp_host::runner::capture("whoami", &["/groups".to_owned()])
            .map(|text| text.lines().take(12).collect::<Vec<_>>().join(" | "))
            .unwrap_or_else(|error| error.to_string())
    );
    println!(
        "cmdinfo: {}",
        vnp_host::runner::capture("cmd", &["/C".to_owned(), "docker info".to_owned()])
            .map(|text| text.lines().take(2).collect::<Vec<_>>().join(" | "))
            .unwrap_or_else(|error| error.to_string())
    );
    match vnp_host::ollama::Client::from_url("http://127.0.0.1:11434", false)
        .and_then(|client| client.status())
    {
        Ok(status) => println!("ollama:  {status:?}"),
        Err(error) => println!("ollama:  {error}"),
    }
    println!("mcp:     127.0.0.1:7332 when the window exposes it");
}
