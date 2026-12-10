# AGENTS.md — vn-personal

Guidance for contributors and AI agents. This is the single source of truth for both
toolchains.

## What this is

vn-personal is the fourth application in the vecnode/vn suite. It is a **pure-Rust,
local-first desktop window** for the things a working machine accumulates: the PDFs in
`library/`, the PDFs it converts from Markdown, the media it downloads to the Desktop, and
the local Ollama.

There is no CLI — no subcommands, no TUI and no script. The window is the interface, and
the binary's only flags are startup flags for the window itself (`--page <slug>`,
`--theme light|dark`, `--version`, `--diagnose`):

```bash
vn-personal --page documents
vn-personal --page process
vn-personal --page downloads
```

There is no account, no telemetry, no cloud and no JavaScript build step.

## Layout

```
Cargo.toml                 workspace; default-members = ["apps/vn-personal"]
crates/
  core/                    vnp-core   pure: no I/O, no clock, no fs, no socket, no thread
  chat/                    vnp-chat   pure: the turns, the stream being written, the cost
  host/                    vnp-host   the only crate that touches the machine
  ui/                      vnp-ui     egui: World in, Action out; no I/O
apps/
  vn-personal/             the window: eframe shell, worker, instance lock
xtask/                     cargo xtask ci | fmt-fix | lint | test | audit
assets/
  logo/                    the crystal in verdigris, BRAND.md, MANIFEST.toml
  fonts/                   Inter and JetBrains Mono (OFL)
  screenshots/             reference captures for the release notes and docs
docs/                      ARCHITECTURE, UI, PORT-PLAN
```

The Windows and Ubuntu dotfiles live in [vecnode/dotfiles](https://github.com/vecnode/dotfiles).
There is no `scripts/` folder and no `dotfiles/` folder in this repository.

**Layering is a rule, not a suggestion.**

- `vnp-core` depends on nothing in the workspace and has no filesystem, process, socket or
  thread. "Now" is a parameter. Every decision is a pure function with a test beside it.
- `vnp-host` may use `vnp-core`. It is the only crate that reads the machine or writes to
  it.
- `vnp-ui` may use `vnp-core`. It must not do I/O, read a config file, spawn a process or
  build a command line. It draws a `World` and returns `Action`s.
- Only `apps/vn-personal` knows about all three.

`cargo xtask ci` enforces the first and the third of these by scanning the sources.

## Build, run, check

```bash
cargo run --release                    # build and open the window
cargo build --release                  # build the window -> target/release/vn-personal

cargo xtask ci                         # exactly what CI runs
cargo xtask fmt-fix                    # apply formatting
cargo xtask lint                       # clippy over the workspace, warnings denied
cargo xtask test                       # unit and integration tests
cargo xtask audit                      # unsafe, layer, dependency and logo audits

cargo xtask-pdf pdf-render a.pdf out/  # rasterise a document with hayro (docs/PDF-ENGINE.md)
cargo xtask-pdf pdf-diff a.pdf b.pdf   # compare two documents, per page
```

The window is the only member that runs, so `cargo run` opens it. `cargo xtask ci` runs
`cargo fmt --check`, the four audits, `clippy -D warnings` and the tests — the audits first,
so a policy slip fails in a second rather than after a dependency compile. `--locked` is
part of every compile, so a manifest edited without the lock file is a failure and not a
silent new resolution:

1. **unsafe** — no `unsafe {`, `unsafe fn` or `unsafe impl` in `crates/` or `apps/`.
2. **layers** — `core` and `ui` contain no `std::fs`, `std::process`, `std::net`,
   `std::thread`.
3. **dependencies** — no C binding in the build graph; `reqwest`, `ring` and `aws-lc-sys`
   are refused, while `rustls` is allowed only with the pure-Rust RustCrypto provider.
4. **logo** — every file in `assets/logo/` matches its digest in `MANIFEST.toml`.

The commands are the same on both sides. On a runner `xtask` adds `--profile ci` — chosen by
the `CI` variable, which every GitHub runner sets — and that profile builds the dependency
graph with no optimisation and no dependency debuginfo. Neither is read by a check or a
test, and together they were most of a cold run's wall clock. A contributor keeps the dev
profile, so `cargo xtask ci` still writes `target/debug` and keeps the state the editor and
`cargo run` use. The `ci` profile is also why a runner's target directory is smaller than a
developer's.

CI runs once per change: on the pull request to `main`, **and again on the push that lands
it**. The second run is not a second opinion — `main` moves to the commit the pull request
already tested — it is what gives the default branch a warm build cache, which a tag run can
restore and a pull request's cache cannot. The `#[cfg]` check of the other two platforms
runs as a separate job on Linux, one job per target. `dev` and other branches run nothing.
See `.github/workflows/ci.yml`.

## Golden rules

### Never crash

A stopped Ollama, a malformed `portal.json`, a PDF that will not parse, a download that
times out, or a full disk must produce an outcome a person can act on — never a panic.

- Non-test code never panics. No `unwrap()`, `expect()`, `panic!`, `unreachable!`,
  `todo!` or `unimplemented!`; the workspace lints deny all of them.
- Test builds stand those lints down at crate level.
- **No `unsafe`.** `unsafe_code = "forbid"` is in the workspace lint table.
- A panic in a worker must not leave a page saying "a perguntar…" for ever; the channel
  closes with an outcome the window can draw.

### Never lie

- A page with no data says so. Zeros that look like figures are a bug.
- "This PDF uses a feature the reader does not implement" is a state with a next action,
  not an empty page.
- The Zotero writer is not in 0.1.8; the page says that rather than offering a button that
  does nothing.
- If a documented promise stops being true, the documentation changes in the same commit.

### Never phone home

- The only HTTP requests are plain `http://` to Ollama on this machine and the downloader's
  `rustls` client, which talks to the address the person pasted and to `api.github.com`
  when a backup was asked for. The internet check adds a resolver lookup and three TCP
  handshakes with no payload; the port scan connects to the ports the person chose. The
  suite's `vn-net` client is compiled for that scan and its HTTP path uses the same
  RustCrypto provider, so no `ring` enters the graph.
- `xtask` fails the build if `reqwest`, `ring`, `aws-lc-sys` or a similar C-backed crate
  enters the build graph.
- No telemetry, no update ping, no account.

### Never elevate

The window runs unelevated. There is no script to prompt for anything and no service,
driver or persistent privileged helper.

## The pages

Thirteen, in four rail groups:

| Group | Pages |
|---|---|
| Geral | Resumo, Atividade |
| Aplicações | Documentos, Transferências, Processar |
| Ferramentas | IA, Bibliografia, Rede, Sistema, Tarefas |
| Apoio | Registo, Definições, Sobre |

Every page returns `Vec<Action>`; `apps/vn-personal/src/worker.rs` executes them. A page
never writes, never spawns and never knows a shell flag.

**A new page:** an arm in `Page` (`crates/ui/src/action.rs`), a branch in `pages::show`,
the page function in one of the four page modules, and a capture in `assets/screenshots/`
when the change should be shown in the release notes. If it needs a fact the world does not
carry, the fact belongs in `World` and in the worker's reduction, not in the page.

**A new document tool:** the pure data and parsing go in `vnp-core` (a request type, a
plan, a parser with tests); the machine work goes in `vnp-host`; the page returns an
`Action` and the worker runs it as a job. There is no container to register.

**A new task:** a `NativeTask` arm in `vnp-core::tasks`, a `native_task` row in `TASKS`, and
a case in the worker. The module that does the work lives in `vnp-core` for the data and the
parsing and in `vnp-host` for the machine. There is no script and no path.

## Document tools posture

There is no container. The reader, the Markdown converter and the downloader are modules
in the suite and in `vnp-host`, run as worker jobs with the same cancellation and log
protocol as any other job.

- **Reader:** `vn-pdf` enforces its budgets while reading; `hayro` draws one page at a
  time. The path is resolved against `library/`; anything that leaves it is refused.
- **Converter:** `pulldown-cmark` to a typed document, the engine's layout to pages, the
  engine's writer to bytes, a sibling temporary file and a rename. The engine is `vn-doc`
  (0.4.0): the model, the layout, the bundled faces, the book and the writer. `vnp-host::docproc`
  is the only part that reads a file, decodes a picture or writes bytes. Two page templates
  are data in `vn-doc` (`Fólio` and `Relatório`): the reading document runs one column with a
  title block, the working one adds a cover, a paginated contents page and numbered sections.
  The bundled fonts are the only fonts it needs. The cover, the title block, the page
  numbers, the bookmarks and the clickable links all come out of the layout, so nothing is
  extracted from a finished page to find out where a heading or a label went. A link a
  reader cannot follow (a relative page) is left plain; a bare email address becomes
  `mailto:`. The template and the person's overrides are stored under `[doc]`, so a launch
  opens on the choices the last conversion used. Several Markdown files are one book: they
  are read in the order the page lists them, with one cover, one contents page and a
  page-number counter that runs across all of them.
- **Downloader:** resolve once, validate every address, connect to the validated one,
  revalidate redirects, cap the body, and write through a temporary file. The format work —
  the HTML player scan, HLS, naming, the caps and the probe — is `vn-media` (0.4.1); the
  socket and the address policy stay in `vnp-host::media`, which implements the media crate's
  `Fetch` seam. Only `http` and `https`; no JavaScript, no DRM, no transcoding.
- **Port scan and devices:** `vn-net::scan` owns the plan, the workers and the cancel;
  `vn-sys::devices` owns the `pnputil`/`lsusb` parsers and the inventory. `vnp-host` keeps the
  log lines and the outcome.

Readiness is not a concept any more: a native module answers when its job ends, and a page
shows the outcome the job returned.

## Conventions

- British spelling in prose and identifiers (`colour`, `behaviour`, `licence`).
- Comments explain *why*, not *what*. A doc comment on every public item;
  `missing_docs` is a warning and CI denies warnings.
- `anyhow::Result` in `host`, `apps` and `xtask`; typed errors in `core` where a caller can
  act on them.
- No `Command::new` outside `vnp-host::runner` and `vnp-host::browser`. No path a page
  assembled.
- Cross-platform: Windows and Linux are both first-class. Windows-only code is behind
  `#[cfg(target_os = "windows")]`; a `#[cfg]` on a *statement* is a bug that CI's
  cross-target clippy exists to catch.
- The data folder is documented and the person can open or delete it.
- A folder the window scans is a preference, never a constant: the git root is `[git] root`
  in the configuration, empty means `~/dev`, and the System page edits it.
- Commit on `dev`; open one pull request to `main` when the change is ready. Do not commit
  `target/`.

## Releases

A tag on `main` publishes: the release workflow calls the gate, builds the Windows zip and
the source zip, attaches `SHA256SUMS.txt`, and publishes only when all of them are uploaded.

**Only the newest tag gets built assets.** Every tag keeps GitHub's own source archive and
its notes; the binaries belong to the release a person is expected to download.
`release.yml` resolves whether the tag is the newest and stops an older tag after the gate
unless `force` is set (marked `--latest=false`, so it cannot take the Latest badge). After a
successful publish, `release-assets.yml` keeps the assets of the newest two releases — the
current download and the rollback — and deletes the assets of everything older. The same
file exists in `vn-core` and every `vn-*` application; `keep` is the only difference.

## Where the tricky parts are

| Concern | File | Why it is subtle |
|---|---|---|
| The reader | `crates/host/src/reader.rs` | The relative name is resolved against `library/`; `hayro` has no budget of its own, so the page size is capped before it allocates. |
| The converter | `crates/host/src/docproc.rs` (engine in `vn-doc`) | The layout's widow and orphan rule moves a whole paragraph rather than leave a line alone, so a page break is decided before the words are drawn; the contents page is built from the body's own layout, and a table's header repeats on every page it crosses. The host only reads and writes. |
| The downloader | `crates/host/src/media.rs` + `vn-media` | The host is resolved once and every address is checked; a redirect is a new host and is checked again. The formats are the suite's; HLS segments are concatenated, not remuxed, and the concatenation has one running cap. |
| The runner | `crates/host/src/runner.rs` | A cancel must kill the group, not the child; the reader threads must end, and the outcome must be `Cancelled`, not `Failed`. |
| Port scan | `crates/host/src/net.rs` + `vn-net::scan` | A subnet sweep keeps to the common ports; a single host gets all 65,535, and the workers are bounded so a cancel stops the next connect. |
| Ollama | `crates/host/src/ollama.rs` + `vn-net::ollama` | The suite owns the endpoints, the streaming pull and the patient transport; this file owns the loopback-only policy, starting the desktop app, and the shape the page draws. |
| The window | `crates/ui/src/app.rs` | Panels are built from the root `Ui`; a `with_layout` inside a scroll area can consume the page's height if it is not constrained. |
| Markdown in the conversation | `crates/chat/src/markdown.rs` + `crates/ui/src/markdown.rs` | An unclosed fence is a code block running to the end of the input, which is what streaming needs; raw HTML is shown as source, never interpreted; inline runs are one `LayoutJob`, or a sentence stops wrapping as a sentence. |
| The mark | `crates/ui/src/brand.rs` | The geometry is shared with three other applications; the icon is rasterised from it, not shipped as a bitmap. |
