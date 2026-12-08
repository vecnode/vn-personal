
# vn-personal

**vn-personal: OSS document converter app in pure Rust**

[![License: AGPL-3.0-only](https://img.shields.io/badge/license-AGPL--3.0--only-3fb950.svg)](LICENSE)
[![Rust 1.95+](https://img.shields.io/badge/rust-1.95%2B-dea584.svg?logo=rust&logoColor=white)](#build)
[![Edition 2024](https://img.shields.io/badge/edition-2024-dea584.svg)](#build)
[![egui 0.37](https://img.shields.io/badge/UI-egui%200.37-8b5cf6.svg)](https://github.com/emilk/egui)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-4c8dff.svg)](#install)
[![Telemetry: none](https://img.shields.io/badge/telemetry-none-f26a21.svg)](#security--license)


The window is the interface: there is no CLI, no TUI and no script. The binary takes four
startup flags for the window itself — `--page <slug>`, `--theme light|dark`, `--version`
and `--diagnose` — and nothing else:

```bash
vn-personal --page documents   # opens the window on Documentos
vn-personal --page process     # … on Processar (Markdown → PDF)
vn-personal --page downloads   # … on Transferências
```

There is no telemetry, no account and no cloud. The sockets are the Ollama endpoint on this
machine, the one address you paste into the downloader (and `api.github.com` when you ask
for a GitHub backup), the internet check's resolver lookup and TCP handshakes to `1.1.1.1`
and `8.8.8.8`, and the LAN scan you start yourself. A download refuses private, loopback
and reserved addresses; the window opens no listening port.

## Install

**Windows 10/11, 64 bits.** Download `vn-personal-<version>-windows-x86_64.zip` from the
[releases](https://github.com/vecnode/vn-personal/releases), check it against the
`SHA256SUMS.txt` beside it, and run `vn-personal.exe`. There is no installer and no
administrator consent: the data folder is created on the first launch. If Windows marks a
downloaded archive, open its **Properties**, tick **Unblock**, and extract it first.

**Any platform, from source.** Download `vn-personal-<version>-source.zip`, unpack it, and
run `cargo run --release`. It builds the window with cargo, so Rust 1.95 or newer is the only
prerequisite, and nothing is installed system-wide.

The configuration lives at `~/.config/vn/config.toml` (`%APPDATA%\vn\config.toml` on
Windows); sessions and logs live under `~/.local/share/vn` (`%LOCALAPPDATA%\vn`). The
library, the Desktop and the Zotero folder stay where they are.

The Windows and Ubuntu dotfiles are no longer in this repository: they live at
[vecnode/dotfiles](https://github.com/vecnode/dotfiles), under `vn-personal/`, so the
machine configuration keeps its own history.

## Build

The workspace uses one set of commands:

```bash
cargo run --release                  # build and open the window
cargo build --release                # build it -> target/release/vn-personal

cargo xtask ci                       # formatting, lints, tests and the audits
cargo xtask fmt-fix                  # apply the formatting
cargo xtask lint                     # clippy over the workspace, warnings denied
cargo xtask test                     # the test suite
```

The window is the only member that runs. The build gate is `cargo xtask ci`, which is
exactly what CI runs: `cargo fmt --check`, `clippy -D warnings`, the tests, a source audit
for `unsafe` and for I/O outside the two layers that may have it, and the dependency audit.

## Documentation

| Document | What it answers |
|---|---|
| [docs/PORT-PLAN.md](docs/PORT-PLAN.md) | Where the application came from, the target structure and the order of the port |
| [docs/PORT-NOTES.md](docs/PORT-NOTES.md) | The vn-core 0.3.0 port: what was deleted, what stayed and why |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | The layers, the invariants and the job protocol |
| [docs/UI.md](docs/UI.md) | The palette, type, rail, pages and the four states |
| [SECURITY.md](SECURITY.md) | What it protects, what it cannot, and how to report a flaw |
| [assets/logo/BRAND.md](assets/logo/BRAND.md) | The crystal, the verdigris and every file in the mark |
| [AGENTS.md](AGENTS.md) | The rules a change to this repository has to keep |


## Security & license

- **AGPL-3.0-only**, Copyright (C) 2026 vecnode — see [LICENSE](LICENSE) and
  [NOTICE](NOTICE). The application is copyleft: you may run, study, change and share it,
  and a version you distribute or serve over a network must carry its source under the
  same license.
- **No `unsafe`** in anything this repository writes: `unsafe_code = "forbid"` is in the
  workspace lint table and `cargo xtask ci` checks the sources. OS access goes through safe
  crates.
- **No C build dependency** in the default build. The window and the engine are Rust; the
  only external programs it starts are `git` for a repository clone/pull, the system opener
  (or Chrome) when you open a file or a link, `pnputil` or `lsusb` for the peripheral list,
  and the Ollama app when you ask for it. The dependency check asks `git`, `ollama` and
  `winget` for their version. There are no scripts and no shell. The PDF engine
  (the workspace's own layout in `vnp-core` and writer in `vnp-host`), the PDF rasteriser
  (`hayro`) and the downloader's TLS (`rustls` with the RustCrypto provider) are pure Rust.
- **No container.** There is no Docker, no `yt-dlp`, no ffmpeg and no audio library. The
  reader, the Markdown converter, the port scan and the downloader run inside the window.
- **The downloader refuses private addresses.** The host resolves once, rejects loopback,
  private, link-local, reserved and multicast addresses, connects to the validated address,
  and revalidates every redirect. Nothing elevates the window.
- [`SECURITY.md`](SECURITY.md) is the promise; [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md)
  is the crate tree and the typefaces.

The mark is the suite's girdled crystal in **verdigris**, the patina of a kept archive.
The geometry is shared with vn-launcher, vn-finance and vn-ranger; only the inlay changes.
