<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/vn-personal-white-512.png">
  <img src="assets/logo/vn-personal-512.png" alt="vn-personal" width="112">
</picture>

# vn-personal

**vn-personal: OSS document management app in pure Rust**

[![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-3fb950.svg)](LICENSE)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-dea584.svg?logo=rust&logoColor=white)](#build)
[![Edition 2024](https://img.shields.io/badge/edition-2024-dea584.svg)](#build)
[![egui 0.37](https://img.shields.io/badge/UI-egui%200.37-8b5cf6.svg)](https://github.com/emilk/egui)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-4c8dff.svg)](#install)
[![Telemetry: none](https://img.shields.io/badge/telemetry-none-f26a21.svg)](#security--license)

</div>

vn-personal is a document management and processor for computer use that launches and
controls Docker containers. It keeps the things a working machine accumulates — the PDFs
in your library, the files a downloader leaves on the Desktop, the containers that serve
them — and it says plainly what it is doing. It is the fourth application in the vecnode/vn
suite: one window, one folder of data, no account.

It is also what the old `vn` CLI became. The command line is still here, with the same
grammar, and it is built from the same engine as the window:

```bash
vn app open library      # build, start, wait and open in the browser
vn docker ps             # every container docker knows
vn sys info              # the machine
vn ai chat "what is running?"
```

There is no telemetry, no account and no cloud. The only sockets are the Ollama endpoint
on this machine and the loopback MCP server.

## Install

**Windows 10/11, 64 bits.** Download `vn-personal-<version>-windows-x86_64.zip` from the
[releases](https://github.com/vecnode/vn-personal/releases), check it against the
`SHA256SUMS.txt` beside it, and run `vn-personal.exe`. There is no installer and no
administrator consent: the data folder is created on the first launch. If Windows marks a
downloaded archive, open its **Properties**, tick **Unblock**, and extract it first.

**Any platform, from source.** Download `vn-personal-<version>-source.zip`, unpack it, and
run `./scripts/run.sh` (or `scripts\run.bat` on Windows). It builds the release binaries
with cargo, so Rust 1.95 or newer is the only prerequisite, and nothing is installed
system-wide.

The configuration lives at `~/.config/vn/config.toml` (`%APPDATA%\vn\config.toml` on
Windows); sessions and logs live under `~/.local/share/vn` (`%LOCALAPPDATA%\vn`). The
library, the Desktop and the Zotero folder stay where they are.

## Build

The workspace uses one set of commands:

```bash
cargo run --release                  # build and open the window
cargo build --release                # build the window only -> target/release/vn-personal

cargo build --release -p vn          # build the CLI          -> target/release/vn
cargo run --release -p vn -- app list

cargo xtask ci                       # formatting, lints, tests and the audits
cargo xtask fmt-fix                  # apply the formatting
cargo xtask lint                     # clippy over the workspace, warnings denied
cargo xtask test                     # the test suite
```

The window is the default member of the workspace, so `cargo run` opens it. The CLI is
named explicitly with `-p vn`. For a double-click, `scripts\run.bat` builds and opens the
window and `scripts\run_cli.bat` does the same for the CLI; `scripts\distribute_cli.bat`
packages a folder that runs without a Rust toolchain. The build gate is `cargo xtask ci`,
which is exactly what
CI runs: `cargo fmt --check`, `clippy -D warnings`, the tests, a source audit for `unsafe`
and for I/O outside the two layers that may have it, and the dependency audit.

## Documentation

| Document | What it answers |
|---|---|
| [docs/PORT-PLAN.md](docs/PORT-PLAN.md) | Where the application came from, the target structure and the order of the port |
| [docs/PORT-NOTES.md](docs/PORT-NOTES.md) | The vn-core 0.3.0 port: what was deleted, what stayed and why |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The layers, the invariants and the job protocol |
| [docs/UI.md](docs/UI.md) | The palette, type, rail, pages and the four states |
| [docs/MCP-FUNCTIONS.md](docs/MCP-FUNCTIONS.md) | Every MCP tool and its approval |
| [SECURITY.md](SECURITY.md) | What it protects, what it cannot, and how to report a flaw |
| [assets/logo/BRAND.md](assets/logo/BRAND.md) | The crystal, the verdigris and every file in the mark |
| [AGENTS.md](AGENTS.md) | The rules a change to this repository has to keep |

## Status

`0.1.5` moves the foundation to `vn-core` `v0.3.5`. The graph document and the canvas are
additive; the only source change is the modal close chip, which now goes through `show_with`
with this window's own `fechar`.
`0.1.4` puts the application on the suite's foundation at `vn-core` `v0.3.0`: the chrome,
the widgets, the icons, the fonts, the theme, the modal surface, the processes, the
folders, the opener and the machine snapshot are the suite's, and this repository keeps its
domain, its pages, its brand and the TLS-free network half. The window gains a live Log
page. [`docs/PORT-NOTES.md`](docs/PORT-NOTES.md) records what left and what stayed.
`0.1.3` takes the checks off the shell: the internet check, the dependency and peripheral
checks, the Ollama and Docker launches and the GitHub backup are Rust modules now, every
modal goes through one surface, and the Tarefas page draws what each native check found.
`0.1.2` was the interface release: the window, the six Docker apps, the library and
Downloads views, Ollama chat, the system and task pages, the CLI and the package. The
Zotero writer (the pure-Rust SQLite reader) and the embedded MCP server are the next
engine work; the Bibliografia and MCP pages state that plainly rather than pretending.

## Security & license

- **AGPL-3.0-only**, Copyright (C) 2026 vecnode — see [LICENSE](LICENSE) and
  [NOTICE](NOTICE). The application is copyleft: you may run, study, change and share it,
  and a version you distribute or serve over a network must carry its source under the
  same license.
- **No `unsafe`** in anything this repository writes: `unsafe_code = "forbid"` is in the
  workspace lint table and `cargo xtask ci` checks the sources. OS access goes through safe
  crates.
- **No C build dependency** in the default build. The window, the CLI and the engine are
  Rust; the only processes are the ones Docker, git and the machine's own scripts provide.
- **Loopback only.** Every published port is on `127.0.0.1`; the Docker apps run with
  `--cap-drop ALL`, `--security-opt no-new-privileges` and a pid limit where they are built
  here; nothing elevates the window.
- [`SECURITY.md`](SECURITY.md) is the promise; [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md)
  is the crate tree and the typefaces.

The mark is the suite's girdled crystal in **verdigris**, the patina of a kept archive.
The geometry is shared with vn-launcher, vn-finance and vn-ranger; only the inlay changes.
