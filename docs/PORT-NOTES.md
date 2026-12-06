# The vn-core 0.3.0 port — notes

> **Historical.** `0.1.5` removes the Docker applications, the MCP contract, the CLI, the
> TUI, `scripts/` and `dotfiles/` this tree still refers to; [`ARCHITECTURE.md`](ARCHITECTURE.md)
> is the current shape.

**Version:** 0.1.4
**Branch:** `port/vn-core-0.3.0`
**Foundation:** `vecnode/vn-core` at tag `v0.3.0`, pinned in the workspace `Cargo.toml`.
**Status:** complete for the steps below; `cargo xtask ci` is green.
**Later:** 0.1.5 moves the same tree to `v0.3.5`; this record of the 0.3.0 port is unchanged.

This file records what the port deleted, what it kept and why, and how the result was
checked. The plan it finishes is [`PORT-PLAN.md`](PORT-PLAN.md); the foundation's own plan
for this application is section 4.2 of `docs/PLAN-0.2.md` in vn-core.

## The deletion table

Line counts are physical lines of the file at the commit before the step and at the commit
after it. Six UI files were byte-for-byte the suite's kit; the rest were local copies of
values the foundation now owns.

| File | Before | After | Why |
|---|---:|---:|---|
| `crates/ui/src/widgets.rs` | 1254 | 0 | `vn_ui::widgets`; re-exported under the old path |
| `crates/ui/src/icons.rs` | 340 | 0 | `vn_ui::icons`; same |
| `crates/ui/src/modal.rs` | 142 | 0 | `vn_ui::modal`; same file |
| `crates/ui/src/fonts.rs` | 48 | 0 | `vn_ui::fonts`; same faces, one cached semibold family |
| `crates/ui/src/theme.rs` | 624 | 0 | `vn_ui::theme`; the palette, scale, spacing and radii |
| `crates/ui/src/brand.rs` | 301 | 0 | `vn_ui::brand`; the same crystal, parameterised by a `Mark` |
| `crates/ui/src/look.rs` | 0 | 36 | **new**: the only local look value, `BRAND` |
| `crates/core/src/output.rs` | 203 | 0 | `vn_core::output` (`Stream`, `LogEntry`, `classify`, `strip_ansi`, `split_chunk`) |
| `crates/core/src/tag.rs` | 0 | 99 | **new**: vn-personal's `[DOCKER]`/`[MCP]`/… markers |
| `crates/core/src/state.rs` | 378 | 335 | job and notice types are `vn_core::{job, notice}`; `Load<T>` stays |
| `crates/ui/src/app.rs` | 658 | 552 | the chrome is `vn_shell::chrome::Chrome` |
| `crates/host/src/runner.rs` | 221 | 84 | an adapter over `vn_platform::runner` |
| `crates/host/src/paths.rs` | 130 | 166 | `vn_platform::paths::Paths::for_app` + the app's policy |
| `crates/host/src/sys.rs` | 28 | 44 | `vn_sys::snapshot` mapped into the page's `SysFacts` |
| `crates/host/src/browser.rs` | 170 | 122 | `vn_platform::open` + the Chrome preference |

`crates/ui/src/lib.rs` keeps the module names every page already imports:

```rust
pub use vn_ui::{brand, fonts, icons, modal, theme, widgets};
```

so `crate::widgets::card` and `crate::theme::palette` still resolve, and no page was
rewritten. `vnp-core`'s `state` module re-exports the job and notice values the same way.

## What stayed, and why

**`Load<T>` (`Unknown` / `Loading` / `Ready` / `Failed`).** It is a *request* state with
one consumer (the worker writes it, five pages read it), and it is not the file-load
outcome in `vn_core::load`, which answers a different question with a different shape.
Deleting it would have rewritten five pages to use a type that does not fit them.

**The tag vocabulary and the `[MCP]` line.** The foundation classifies a line by what it
is — a command, a failure, ordinary output on one stream or the other. It has no `Mcp`
variant, because no other application writes `[MCP]`. This application does, so the
markers live in `vnp_core::tag`: `Tag`, `tag(text)`, `is_tagged(text)`, and a `classify`
wrapper that keeps one entry point. A tagged `[MCP]` line is ordinary output carrying a
marker; the activity page colours it by the marker, including when it arrived on stderr.
Nothing was added to `vn-core`.

**The TLS-free network half.** `host::ollama` is a plain HTTP/1.1 client over
`std::net::TcpStream`; `host::github` lists a public account through the system `curl` and
parses the answer with `serde_json`; `host::connectivity` answers "is this machine on the
internet?" with a name lookup and a TCP handshake. These stay local because they are the
half a no-TLS application has to own, and because moving them into the foundation would
put `curl` and a socket policy in every other application. `vn-net` remains absent from
this workspace: the GitHub listing shells out to the system `curl`, so no HTTP stack is
required, and `Cargo.lock` contains no `ring`, `rustls`, `reqwest` or `openssl`.

**`config.toml` keeps its location.** `vn_platform::paths::Paths` owns the data, cache and
log folders, the `VN_PERSONAL_DATA_DIR` override, the writability probe and the fallback.
The configuration file stays at `<config_dir>/vn/config.toml`, where an existing install
already has it, because moving it would silently open a new profile. `library/` and the
Desktop stay derived from the repository and the home folder, and the repository is still
the folder with `scripts/` and `docker/`.

**The Chrome preference.** `vn_platform::open` owns the platform invocations and the URL
allow-list; the one policy the Settings page offers — Chrome when it is installed, the OS
default otherwise — stays in `host::browser`.

## What a person sees differently

- **A Log page (Registo).** The window now has a fifteenth page: the live log that
  `vn_platform::log::init` writes under the data folder, filtered by level, module and a
  case- and accent-folding search. It is `vn_shell::logs::Logs`, drawn by the window. The
  shell also feeds it the window's own life — the launch line, every notice, every job
  starting and finishing — through `Logs::push`, because the foundation itself logs panics
  and nothing else; without that the page would be a toolbar over an empty table.
- **The suite's chrome.** Top bar, rail, page header, notice and theme switch come from
  `vn_shell::chrome::Chrome`; `Ctrl/Cmd+1..9` selects the first nine pages in rail order.
  The rail foot now carries the suite's privacy line and the version.
- **Some chrome copy is English.** The chrome's own strings are the suite's: the theme
  chip reads "light"/"dark", the rail foot "Data stays on this computer" and "local only,
  no telemetry", and the notice's chip "dismiss". The pages themselves stay Portuguese.
  Replacing those words would mean forking `Chrome` or teaching the foundation a
  translation layer, which is not a port step; the shell owns its copy.
- **The data folder.** It is resolved by `vn_platform::paths` (Roaming on Windows,
  `$XDG_DATA_HOME` on Linux) rather than by `directories`' local-data folder, and can be
  moved with `VN_PERSONAL_DATA_DIR`. The configuration file does not move.

## What is checked, and how

- `cargo xtask ci` — fmt check, clippy with `-D warnings`, the whole test suite, and the
  four audits (unsafe, layers, dependencies, logo manifest).
- **Every page opens.** `crates/ui/src/app.rs` has a headless test that builds a `Window`
  from a literal `World` and draws two frames for every `Page::ALL` entry, including
  `Page::Log`; the Log frame also has a record pushed into it and the test asserts its text
  reached the frame. `crates/ui/src/action.rs` asserts the fifteen slugs are unique and
  that the fourteen pre-port slugs still resolve. The window accepts them with
  `--page <slug>`; the CLI has no `--page` and is not supposed to.
- **The CLI stays headless.** `cargo tree -p vn` contains no `egui`/`eframe`, and
  `Cargo.lock` contains no `ring`, `rustls`, `reqwest` or `openssl`.

## Deliberately not done

- **No merge, tag or push to `main`.** The branch is pushed with one commit per step.
- **No `AddPage` beyond the Log page.** The foundation's `Chrome` has no setter for the
  screen, so `Window::set_page` rebuilds the chrome; that is enough for `--page` and for a
  theme chosen on the Settings page, and it keeps the shell's ownership of navigation.
- **`Chrome`'s dismiss chip reads "dismiss".** It is the shell's copy, not this
  application's; the Portuguese "fechar" moved into the shell with the notice. The same
  is true of the theme chip and the rail foot, listed above. No page's own text changed.
