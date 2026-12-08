//! The conversion corpus, converted headless: every `docs/*.md` plus the stress document.
//!
//! This is the harness the engine's visual diff is built on, not a gate, so the test is
//! `#[ignore]`d and writes PDFs into `target/tmp/corpus`. Run it by hand around a change to
//! the engine:
//!
//! ```text
//! cargo test -p vnp-host --test corpus -- --ignored
//! ```
//!
//! `VNP_CORPUS_OUT` names the folder, relative to the workspace root. The baseline of the
//! old HTML path was written with `VNP_CORPUS_OUT=target/tmp/baseline` before the cutover;
//! the engine's output goes to `target/tmp/new`, and `cargo xtask-pdf pdf-diff` compares
//! them one file at a time.

#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used, clippy::panic))]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use vn_core::output::LogEntry;
use vnp_core::docproc::{ConvertOptions, Template};
use vnp_host::docproc;
use vnp_host::paths::Paths;

/// The workspace root, from the crate this test belongs to.
fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// Where the PDFs go: `VNP_CORPUS_OUT`, relative to the workspace, or `target/tmp/corpus`.
fn output_root() -> PathBuf {
    let workspace = workspace();
    match std::env::var_os("VNP_CORPUS_OUT") {
        Some(value) => workspace.join(value),
        None => workspace.join("target/tmp/corpus"),
    }
}

/// Convert one file and keep its PDF under `name`, so the two runs compare file for file.
fn convert_one(source: &Path, options: &ConvertOptions, root: &Path, name: &str) {
    let runs = root.join("runs");
    std::fs::create_dir_all(&runs).expect("the corpus folder");
    let cancel = AtomicBool::new(false);
    let mut quiet = |_entry: LogEntry| {};
    let report = docproc::convert(
        &Paths::resolve(None, None),
        &[source.display().to_string()],
        &runs,
        options,
        &cancel,
        &mut quiet,
    )
    .unwrap_or_else(|error| panic!("{}: {error:#}", source.display()));
    let produced = report
        .files
        .first()
        .unwrap_or_else(|| panic!("{} produced no file", source.display()));
    let bytes = std::fs::read(&produced.output)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", produced.output));
    assert!(bytes.starts_with(b"%PDF"), "{} is not a PDF", source.display());
    std::fs::create_dir_all(root).expect("the corpus folder");
    std::fs::write(root.join(name), &bytes).expect("the corpus PDF");
    println!("{name}: {} page(s), {} bytes", report.files[0].pages, bytes.len());
}

#[test]
#[ignore = "the corpus harness writes PDFs on purpose; run it by hand"]
fn the_corpus_converts() {
    let workspace = workspace();
    let root = output_root();
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("the corpus folder");

    let mut sources = Vec::new();
    let docs = workspace.join("docs");
    for entry in std::fs::read_dir(&docs).expect("docs/").flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "md") {
            sources.push(path);
        }
    }
    sources.sort();
    assert!(!sources.is_empty(), "docs/ has no Markdown");

    let reading = ConvertOptions::default();
    for source in &sources {
        let stem = source.file_stem().and_then(|stem| stem.to_str()).expect("a name");
        convert_one(source, &reading, &root, &format!("{stem}.pdf"));
    }

    // The stress document is the corpus's edge cases, and it is also the one file that
    // exercises the cover, the contents page and the numbered sections.
    let stress = workspace.join("crates/host/tests/fixtures/stress.md");
    convert_one(&stress, &reading, &root, "stress.pdf");
    convert_one(
        &stress,
        &ConvertOptions::for_template(Template::Report),
        &root,
        "stress-report.pdf",
    );

    let _ = std::fs::remove_dir_all(root.join("runs"));
    println!("the corpus is in {}", root.display());
}
