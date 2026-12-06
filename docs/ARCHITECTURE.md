# Architecture

How vn-personal is put together, and which decisions are load-bearing.

## The shape

Four layers and two binaries, and dependencies point one way:

| Layer | Depends on | Owns |
|---|---|---|
| `apps/vn-personal` | all three | the clock, the window, the worker, the tray, the instance lock |
| `apps/vn` | `core`, `host` | the clap grammar, direct command execution, the terminal interface |
| `crates/ui` | `core` | the theme, the widgets, the fourteen pages, `World` → `Action` |
| `crates/host` | `core` | processes, the PDF reader and renderer, the Markdown converter, the downloader, Ollama, git, RustScan, files, Zotero |
| `crates/core` | nothing of ours | the domain: document requests, scripts, settings, state types, BibTeX |

`core` has no filesystem, process, socket or thread. `ui` has the same restriction and no
command line. `host` is the only crate that touches the machine. `cargo xtask ci` enforces
the first two by scanning the sources; the third is kept by review.

## The rule that shapes everything

**The interface names an operation, never a command line.**

A page that reads a PDF sends `Action::OpenDocument`; a page that converts Markdown sends
the input and its options; a page that downloads sends the URL. The worker resolves the
path, runs the module and returns an outcome. A page never builds a path, a flag or a
command line, and it is the same rule vn-finance applies to tax rates.

Three mechanisms keep it true:

1. **The request is data.** `ConvertOptions`, `ReaderDocument` and the download's URL are
   plain values in `vnp-core`; the parsing and the file policy are pure code with tests.
2. **The runner is the only spawner.** `vnp-host::runner` owns the process group, the
   streams, the cancellation flag and the outcome. Nothing else calls `Command`.
3. **A page returns an `Action`.** `apps/vn-personal/src/worker.rs` is the single place
   that matches on an action and the single place that sends an event back.

## The job protocol

```
page ──Action──▶ window ──Action──▶ worker ──JobSpec──▶ runner ──▶ process group
  ▲                                                         │
  └──────────── Event ◀── world reduction ◀── channel ◀─────┘
```

- Every job has a `JobId`, a label, a start time and an outcome.
- Cancel sets an `AtomicBool`; the runner kills the **group**, so a `docker build` and its
  children die together.
- Closing the window drops the worker; every job is cancelled with it.
- Output is classified in `core::output` (`Command`, `Info`, `Error`, `Stdout`, `Stderr`,
  `Mcp`), stripped of ANSI, and appended to the in-memory log and to
  `<data>/logs/vn-personal.log`.
- A bounded channel keeps a chatty build from growing without limit; the output store
  keeps the last 5,000 entries and says how many it dropped.

## The two clocks

`core` never reads the clock. The window asks `host::store::now_iso()` once per frame and
passes the date into the world; the worker timestamps sessions, jobs and notices. The
calendar arithmetic (`core::time`) is Hinnant's civil-date algorithm with tests at the
epoch, a leap day and a known date.

## Configuration and data

```
<config_dir>/vn/config.toml        AppConfig: ollama, sessions, prompts, zotero, ui, mcp
<data_local_dir>/vn/sessions/      one JSON file per chat session
<data_local_dir>/vn/logs/          vn-personal.log (append-only)
<data_local_dir>/vn/window.lock    the single-instance lock
<repo>/library/                    the PDFs, with .portal/portal.json
<repo>/zotero/references.bib       the bibliography
```

`config.toml` predates this port. Every new table is `#[serde(default)]`; `load_or_init`
never rewrites an existing file. A save is atomic: a temporary file in the same directory,
`sync_all`, rename, directory sync.

## The window

egui/eframe 0.37. The shell draws panels from the root `Ui`:

- a 58-point top bar with the mark, the name, Ollama state and the theme switch;
- a 264-point rail with four groups and the fourteen pages;
- a central panel that scrolls vertically only, capped at 1440 points;
- a corner message that goes away;
- a dialog for a script that changes the machine.

`Window::show` returns `Vec<Action>`; it never writes. `cargo xtask ci` checks that
`crates/ui` contains no `std::fs`, `std::process`, `std::net` or `std::thread`.

## The machine

| Domain | Module | Notes |
|---|---|---|
| Processes | `host::runner` | `command-group`; lines, cancellation, outcomes |
| Reader | `host::reader` | `vn-pdf` for text and budgets, `hayro` for one page at a time |
| Converter | `host::docproc` | `pulldown-cmark` to HTML, `printpdf` to pages, a rename |
| Downloader | `host::media` | `rustls` with a pure-Rust provider; resolve, validate, stream |
| Ollama | `host::ollama` | plain HTTP/1.1 over `TcpStream`; no TLS, no proxy, no redirect |
| git | `host::git` | `~/dev` by default; `pull --ff-only` |
| Network | `host::net` | RustScan only; common ports for a subnet |
| Scripts | `host::scripts` | static allow-list; `.bat` via `cmd`, `.sh` via `bash`/`wsl bash` |
| Library | `host::library` | read-only; the portal owns the writes |
| Downloads | `host::downloads` | read-only; the downloader writes the Desktop |
| Bibliography | `host::bib` | status only in 0.1.4; the writer is the next engine release |
| Instance | `host::instance` | advisory lock; a second launch wakes the first |

## What is tested

- `vnp-core`: the script map, settings round trip, BibTeX helpers, civil dates, output
  classification, the reader state, the conversion options.
- `vnp-ui`: the palette (every text pair, both modes), the type scale, the mark geometry
  and the icon, the widget tones.
- `vnp-host`: the runner against a real short command.
- `cargo xtask ci`: fmt, clippy `-D warnings`, the tests, the unsafe audit, the layer
  audit, the dependency audit and the logo manifest.

## What 0.1.5 does not do yet

The Zotero writer (the pure-Rust SQLite reader). The page says so instead of pretending;
`docs/PORT-PLAN.md` has the order it arrives in.

The downloader is deliberately narrow: a direct media file, an HTML5 `<video>`/`<audio>`
page, or an unencrypted HLS playlist. A site that needs JavaScript, a signature or DRM is
reported as unsupported rather than imitated.
