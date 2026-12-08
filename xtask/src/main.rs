//! The repository's build harness.
//!
//! `cargo xtask ci` is exactly what CI runs, so a contributor and the runner cannot
//! disagree about what "checked" means. Beyond formatting, lints and tests it enforces
//! the promises a compiler cannot: no `unsafe` in our sources, no I/O in the two layers
//! that must not have it, no C dependency in the default build, and a mark whose files
//! still match their manifest.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sha2::{Digest, Sha256};

mod pdf;

/// Crates that would put a C library or a non-Rust TLS stack in the binary. `rustls` itself
/// is allowed: the downloader uses it with the pure-Rust `rustls-rustcrypto` provider, so
/// no C compiler enters the build. `ring` and `aws-lc-rs` are still refused, because they
/// would put C back in.
const BANNED_CRATES: [&str; 7] = [
    "rusqlite",
    "libsqlite3-sys",
    "ring",
    "aws-lc-sys",
    "openssl-sys",
    "reqwest",
    "curl-sys",
];

/// The prefixes a C library arrives under.
const C_PREFIXES: [&str; 8] = [
    "libsqlite3-sys",
    "aws-lc-sys",
    "openssl-sys",
    "curl-sys",
    "zlib-sys",
    "libz-sys",
    "onig_sys",
    "ring",
];

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let task = arguments.next().unwrap_or_else(|| "ci".to_owned());
    let rest: Vec<String> = arguments.collect();
    let outcome = match task.as_str() {
        "ci" => ci(),
        "fmt-fix" => run("cargo", &["fmt", "--all"]),
        "lint" => run("cargo", &clippy_arguments()),
        "test" => run("cargo", &test_arguments()),
        "audit" => audits(),
        // The engine's own tools. They live here because they are harness work, not the
        // application; the rasteriser behind `pdf-render` and `pdf-diff` is a feature so the
        // gate never compiles it.
        "pdf-spike" => pdf::spike::run(&rest).map_err(|error| format!("{error:#}")),
        "pdf-render" => pdf::harness::render(&rest).map_err(|error| format!("{error:#}")),
        "pdf-diff" => pdf::harness::diff(&rest).map_err(|error| format!("{error:#}")),
        other => Err(format!(
            "unknown task `{other}`; try ci, fmt-fix, lint, test, audit, pdf-spike, pdf-render or pdf-diff"
        )),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("xtask: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn ci() -> Result<(), String> {
    run("cargo", &["fmt", "--all", "--check"])?;
    // The audits read files and the resolved graph: a second of work, and they fail on the
    // kind of mistake (an `unsafe`, a std::fs in `core`, a banned crate) that has nothing
    // to do with the compiler. Run them before the build so a policy slip costs a second
    // instead of a full dependency compile.
    audits()?;
    run("cargo", &clippy_arguments())?;
    run("cargo", &test_arguments())?;
    println!("xtask: ci passed");
    Ok(())
}

/// The profile arguments every compiling task passes.
///
/// On a runner the dependency graph is built with `--profile ci`: no optimisation, no
/// dependency debuginfo, because neither is read by a check or a test and together they are
/// most of a cold run's wall clock. A contributor keeps the dev profile, so `cargo xtask ci`
/// still writes `target/debug` and keeps the state their editor and their `cargo run` use.
fn profile_arguments() -> &'static [&'static str] {
    if std::env::var_os("CI").is_some() {
        &["--profile", "ci"]
    } else {
        &[]
    }
}

/// `clippy` with warnings denied, over every target of every member.
///
/// `--locked` is part of the gate: a manifest edited without the lock file re-resolving is
/// a failure here, not a silent new resolution that no one reviewed.
fn clippy_arguments() -> Vec<&'static str> {
    let mut arguments = vec!["clippy", "--workspace", "--all-targets", "--locked"];
    arguments.extend(profile_arguments());
    arguments.extend(["--", "-D", "warnings"]);
    arguments
}

/// Unit tests and integration tests.
///
/// `--tests` already selects every target whose manifest leaves `test` on, the two binaries
/// included, so a separate `--bins` only names the same set twice. Doc examples are absent:
/// this workspace has none, and rustdoc needs a temporary directory the local sandbox does
/// not always allow.
fn test_arguments() -> Vec<&'static str> {
    let mut arguments = vec!["test", "--workspace", "--lib", "--tests", "--locked"];
    arguments.extend(profile_arguments());
    arguments
}

fn audits() -> Result<(), String> {
    audit_unsafe()?;
    audit_layers()?;
    audit_dependencies()?;
    audit_logo()?;
    println!("xtask: audits passed");
    Ok(())
}

fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    println!("$ {program} {}", arguments.join(" "));
    // Give the compiler and the linker a temporary directory inside the repository. A
    // sandboxed shell on Windows can refuse the system temp folder to a grandchild
    // process, and a release gate that only works outside the sandbox is not a gate. The
    // path must be absolute: a relative TEMP is resolved by each child against its own
    // working directory, which is how a linker once tried to write inside a registry crate.
    let temp = std::env::current_dir().map_or_else(
        |_| PathBuf::from("target").join("tmp"),
        |cwd| cwd.join("target").join("tmp"),
    );
    let _ = std::fs::create_dir_all(&temp);
    let status = Command::new(program)
        .args(arguments)
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .status()
        .map_err(|error| format!("could not run {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {} failed ({status})", arguments.join(" ")))
    }
}

fn audit_unsafe() -> Result<(), String> {
    let mut problems = Vec::new();
    let files: Vec<PathBuf> = rust_files()
        .into_iter()
        .filter(|file| !file.starts_with("xtask"))
        .collect();
    for file in &files {
        let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
        for (line_number, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || code.starts_with("//!") {
                continue;
            }
            for needle in ["unsafe {", "unsafe fn", "unsafe impl", "unsafe extern"] {
                if code.contains(needle) {
                    problems.push(format!("{}:{}: {needle}", file.display(), line_number + 1));
                }
            }
        }
    }
    if problems.is_empty() {
        println!("xtask: unsafe audit passed ({} files)", files.len());
        Ok(())
    } else {
        Err(format!(
            "unsafe code is forbidden in this workspace:\n{}",
            problems.join("\n")
        ))
    }
}

fn audit_layers() -> Result<(), String> {
    let forbidden = ["std::fs", "std::process", "std::net", "std::thread"];
    let mut problems = Vec::new();
    for file in rust_files()
        .into_iter()
        .filter(|file| file.starts_with("crates/core") || file.starts_with("crates/ui"))
    {
        let text = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
        for needle in forbidden {
            if text.contains(needle) {
                problems.push(format!("{}: {needle}", file.display()));
            }
        }
    }
    if problems.is_empty() {
        println!("xtask: layer audit passed");
        Ok(())
    } else {
        Err(format!(
            "core and ui must not touch the world:\n{}",
            problems.join("\n")
        ))
    }
}

fn audit_dependencies() -> Result<(), String> {
    // The lock file lists optional dependencies that are never compiled (rustls names ring
    // as an optional provider, for example). What matters is the graph cargo actually
    // builds, on every target this workspace supports.
    //
    // `--target all` resolves every platform, and a crate only another platform uses (an
    // accessibility backend, say) may never have been fetched by a Windows build. Cargo
    // reaches the network only for a manifest it does not have, so a machine with a warm
    // cache makes no request; a fresh CI runner fetches the one it is missing instead of
    // failing the audit. The audit is about banned crates, not about being offline.
    let output = Command::new("cargo")
        .args([
            "tree",
            "--workspace",
            "--locked",
            "--edges",
            "normal,build",
            "--target",
            "all",
            "--prefix",
            "none",
        ])
        .output()
        .map_err(|error| format!("could not run cargo tree: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let tree = String::from_utf8_lossy(&output.stdout);
    let mut names = BTreeSet::new();
    for line in tree.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('[') || line.starts_with("warning:") {
            continue;
        }
        if let Some(name) = line.split_whitespace().next() {
            names.insert(name.to_owned());
        }
    }
    let banned: Vec<&String> = names
        .iter()
        .filter(|name| BANNED_CRATES.contains(&name.as_str()))
        .collect();
    if !banned.is_empty() {
        return Err(format!(
            "banned dependencies in the build graph: {}",
            banned
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let c_sys: Vec<&String> = names
        .iter()
        .filter(|name| C_PREFIXES.iter().any(|prefix| name.starts_with(prefix)))
        .collect();
    if c_sys.is_empty() {
        println!(
            "xtask: dependency audit passed ({} crates in the build graph, no C bindings)",
            names.len()
        );
        Ok(())
    } else {
        Err(format!(
            "C bindings in the build graph: {}",
            c_sys
                .iter()
                .map(|name| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

fn audit_logo() -> Result<(), String> {
    let manifest = std::fs::read_to_string("assets/logo/MANIFEST.toml")
        .map_err(|error| format!("could not read the logo manifest: {error}"))?;
    let value: toml::Value =
        toml::from_str(&manifest).map_err(|error| format!("the logo manifest is not TOML: {error}"))?;
    let files = value
        .get("files")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| "the logo manifest has no [files] table".to_owned())?;
    for (name, expected) in files {
        let Some(expected) = expected.as_str() else {
            return Err(format!("{name}: digest is not a string"));
        };
        let path = Path::new("assets/logo").join(name);
        let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let digest = Sha256::digest(&bytes);
        let actual = digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if actual != expected {
            return Err(format!(
                "{}: digest {actual} does not match the manifest's {expected}",
                path.display()
            ));
        }
    }
    println!("xtask: logo manifest passed ({} files)", files.len());
    Ok(())
}

fn rust_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in ["crates", "apps", "xtask"] {
        walk(Path::new(root), &mut files);
    }
    files
}

fn walk(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}
