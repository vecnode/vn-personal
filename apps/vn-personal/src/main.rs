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
    // Screenshot mode: the log window is opened for a named container, like `--page`.
    let logs = arg_value("--logs");
    if let Some(slug) = arg_value("--page")
        && page.is_none()
    {
        eprintln!("vn-personal: unknown page `{slug}`");
    }
    if std::env::args_os().any(|argument| argument.to_string_lossy() == "--version") {
        println!("vn-personal {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let mut paths = Paths::resolve(None, None);
    let log_paths = paths.clone();
    startup_log(&log_paths, "launch");
    if std::env::args_os().any(|argument| argument.to_string_lossy() == "--diagnose") {
        diagnose(&paths);
        startup_log(&log_paths, "diagnose finished");
        return Ok(());
    }

    let loaded = store::load_or_init(&paths);
    let (mut config, mut config_error) = match loaded {
        Ok(loaded) => {
            if let Some(note) = &loaded.note {
                startup_log(&log_paths, &format!("configuration: {note}"));
            }
            // Follow the file that was actually read: when the usual folder refuses a
            // write, the settings live where this session can write them, and every
            // later save and every path the window shows must name that file.
            paths.config_file = loaded.path;
            (loaded.config, loaded.note)
        }
        Err(error) => {
            startup_log(&log_paths, &format!("configuration: {error}"));
            (AppConfig::default(), Some(error.to_string()))
        }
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
    let guard = if page.is_some() || logs.is_some() {
        None
    } else {
        match InstanceGuard::acquire(&paths.data_dir) {
            Ok(guard) => Some(guard),
            Err(vnp_host::instance::LockError::Held) => {
                eprintln!("vn-personal: another window is already open");
                startup_log(&log_paths, "another window holds the lock; wake requested");
                let _ = vnp_host::instance::request_wake(&paths.data_dir);
                return Ok(());
            }
            Err(vnp_host::instance::LockError::Io(error)) => {
                // A data folder the process may read but not write must not turn into a
                // window that never appears: fall back to a session folder under the
                // system temp, say so in the window, and keep running.
                let fallback = std::env::temp_dir().join("vn-personal-data");
                match InstanceGuard::acquire(&fallback) {
                    Ok(guard) => {
                        let note = format!(
                            "A pasta de dados habitual não é gravável ({error}). \
                             Esta sessão usa {}; as definições continuam em {}.",
                            fallback.display(),
                            paths.config_file.display()
                        );
                        paths = paths.with_data_dir(fallback);
                        config_error = Some(note);
                        startup_log(&paths, "data folder not writable; using the temp folder");
                        Some(guard)
                    }
                    Err(fallback_error) => {
                        config_error = Some(format!(
                            "A pasta de dados habitual não é gravável ({error}) e a pasta \
                             temporária também não ({fallback_error}). A janela abre sem gravar."
                        ));
                        None
                    }
                }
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
                rgba: vnp_ui::brand::icon_rgba(&vnp_ui::look::BRAND.mark),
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
                logs,
                guard,
                config_error,
            )))
        }),
    )
    .inspect_err(|error| {
        startup_log(&log_paths, &format!("eframe failed: {error}"));
    })
}

/// Leave a line behind for a release build, whose console is not attached.
fn startup_log(paths: &Paths, message: &str) {
    let line = format!(
        "{} vn-personal {}: {message}",
        vn_core::time::format_unix(store::now_unix()),
        env!("CARGO_PKG_VERSION")
    );
    let _ = store::append_log(paths, &line);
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
        Ok(loaded) => {
            println!(
                "loaded:  {} ({} table(s))",
                loaded.path.display(),
                loaded.config.to_toml().map_or(0, |text| text.lines().count())
            );
            if let Some(note) = &loaded.note {
                println!("note:    {note}");
            }
        }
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
