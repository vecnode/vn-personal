# vn-personal — the port plan

> **Historical.** This is the plan the 0.1.x port followed. `0.1.5` removes the Docker
> applications, the MCP contract, the CLI, the TUI, the `scripts/` folder and the `dotfiles/`
> folder described here; [`ARCHITECTURE.md`](ARCHITECTURE.md) describes what the application
> is now. The dotfiles moved to [vecnode/dotfiles](https://github.com/vecnode/dotfiles).

**Status:** proposal, written before the port; 0.1.2 implements the window, the CLI and the
engine described here. The Zotero writer remains.
**Goal:** turn this repository from a CLI + TUI (`vncli`, binary `vn`) into a suite
application shaped like `vn-finance` and `vn-ranger`: a windowed, pure-Rust app
(`vn-personal`), a pure domain crate, one world-access crate, a shared UI crate — and the
existing `vn` CLI kept as a first-class binary.

This document is the contract for the port. It records what exists today, what the target
looks like, every decision that shapes it, the order the work happens in, and how each
phase is proved done.

---

## 1. The two references, side by side

Both applications are one product each, built from the same four-layer recipe. The recipe
is what is being copied; the pages, the colours and the domain are not.

| | vn-finance | vn-ranger | **vn-personal (target)** |
|---|---|---|---|
| Window binary | `apps/vnfin` (`vnfin`) | `apps/vn-ranger` | `apps/vn-personal` (`vn-personal`) |
| Second binary | — | same binary, headless flags | `apps/vn` (`vn`) — the CLI |
| Default `cargo run` | the window | the window | the window |
| Pure domain | `crates/core` | `crates/core` | `crates/core` (`vnp-core`) |
| World access | `crates/store` | `crates/native` | `crates/host` (`vnp-host`) |
| Interface | `crates/ui` (owns a `Session`, writes through it) | `crates/ui` (draws a `World`, returns `Action`s) | `crates/ui` (`vnp-ui`) — **ranger's contract** |
| UI toolkit | egui/eframe 0.37 | egui/eframe 0.37 + embedded Inter/JetBrains Mono | egui/eframe 0.37 + embedded Inter/JetBrains Mono |
| Palette | the shared tested palette, cobalt | the shared tested palette, ember | the same palette, **verdigris** (§17) |
| Build gate | `cargo xtask ci` | `cargo xtask ci` | `cargo xtask ci` |
| No `unsafe` | `unsafe_code = "forbid"` | `unsafe_code = "forbid"` | `unsafe_code = "forbid"` |
| Release | Windows zip (source from git) | Windows zip + source zip | Windows zip (app + CLI) + source zip |

The important structural difference: **finance's UI owns the session and writes; ranger's
UI returns actions and the shell does the work.** vn-personal has long-running, streaming,
cancellable operations (docker builds, model pulls, port scans, scripts, chat with tool
calls), so the ranger contract is the only one that fits. A page must never block a frame.

---

## 2. What exists today (verified)

### 2.1 The CLI grammar

`cli/crates/vn/src/main.rs` defines one binary, `vn`, with:

| Command | Behaviour |
|---|---|
| `vn` / `vn tui` | ratatui dashboard (default) |
| `vn ai status` | is Ollama reachable |
| `vn ai models [--tools-only]` | model names, one per line; `--tools-only` filters by `ollama show` capabilities |
| `vn ai pull <name>` | streamed download progress |
| `vn ai chat <msg> [--model] [--session] [--system]` | one turn, persisted per session |
| `vn app open <name> [--no-open]` | build/pull, run, wait for port, open Chrome |
| `vn app stop <name>` | stop one container |
| `vn app list` | the registry |
| `vn bib sync [--data-dir] [--out] [--no-dedupe] [--dry-run]` | Zotero → `zotero/references.bib`, merge-only |
| `vn bib status [--data-dir]` | read-only comparison |
| `vn sys info` | host facts via `sysinfo` |
| `vn sys update` / `vn sys clean` | **stubs** that print guidance |
| `vn docker ps / up / down / prune / check / stop-all / remove-containers / remove-images` | container and image maintenance |
| `vn git sync / status [--root]` | every git repo under `~/dev` (or a root) |
| `vn net scan [target]` | RustScan; no target = local `/24` over a common-port list |
| `vn run <name>` | static allow-list mapping to `scripts/**` and `dotfiles/**` |
| `vn mcp serve [--http] [--port 7332]` | MCP server over stdio or loopback HTTP |
| `vn tray` | Windows tray agent (unsafe `windows-sys` FFI) |

Global: `--config <path>`, hidden `--repo-root <path>`. Repo root resolution:
`--repo-root`, `VNCLI_REPO_ROOT`, the config's grandparent, then walking up for a directory
that has both `scripts/` and `docker/`.

### 2.2 The TUI

One ratatui screen (`tui/app.rs`, ~2,550 lines), seven panels:

- **header** — model, date, running count;
- **dashboard** — a static menu tree, OS-gated (`menu_allowed_on_current_os`);
- **Docker** — `docker ps` polled every 4 s on a worker thread (`port · image · container`);
- **Running** — spawned jobs with elapsed seconds, Enter kills the selected one;
- **MCP Server** — tool count and `127.0.0.1:7332`;
- **CLI Output** — 5,000 entries max, wrapped-row scrolling, follow tail, `e` jumps to the
  last error, `[MCP]` magenta, `[DOCKER]` blue, bold `**markdown**`;
- **Input** — one line, four purposes: model name, chat message, `yes` to confirm a
  destructive action, `yes` to approve an MCP tool call.

Keys: `Tab` cycles Dashboard/Running/Input, `x` kills all jobs, `Esc` goes back,
`q` quits, mouse wheel scrolls output, clicking a row runs it.

The menu tree (every leaf, exactly as it exists):

| Group | Leaves |
|---|---|
| Root | `sys info`, `bib sync`, `bib status`, `run ubuntu22`, `run win11` |
| ubuntu22 | ai, dotfiles, network, dependencies, github, open (apps + docker) |
| ubuntu22 / network | `net scan`, `check-internet`, `check-peripherals` |
| ubuntu22 / dependencies | `check-dependencies` |
| ubuntu22 / github | `download-all-repos`, `download-all-orgs` |
| ubuntu22 / open | `open-docker`, `docker check`, `docker stop-all`, `docker remove-containers`, `docker remove-images`, six `app open` |
| ubuntu22 / ai | `check-ollama`, `open-ollama`, select model, download model, chat |
| win11 | the same six children, with win11 script names |
| win11 / network | `check-peripherals`, `net scan`, `check-internet` |
| win11 / dependencies | `check-dependencies` |
| win11 / github | `download-all-repos` |
| win11 / open | `open-docker`, docker maintenance, six `app open` |
| win11 / ai | `check-ollama`, `open-ollama`, select model, download model, chat |
| win11 / dotfiles | `setup-dotfiles` (plain execute) |
| ubuntu22 / dotfiles | `setup-dotfiles` (**confirm**, it purges packages and masks units) |

Leaves are `CommandItem { label, Action::Execute(args) }`; `Action::ExecuteConfirm` arms the
"type yes" gate. Every execute re-invokes the current `vn` binary as a child in its own
process group and pipes stdout/stderr into CLI Output.

### 2.3 The Docker apps

`commands/apps.rs` is the engine. Six plans, one code path, ports published on
`127.0.0.1` only:

| App | Container | Image | Port(s) | Lifecycle | Hardened | Linux `--user` |
|---|---|---|---|---|---|---|
| docs (mdBook) | `vncli-docs` | built from `docs/` | 3000 | recreate | yes | no |
| bentopdf | `bentopdf` | `ghcr.io/alam00000/bentopdf-simple:latest` | 8080 | reuse | no | no |
| library | `library` | built from `docker/library-portal/` | 8090 | recreate | yes | yes |
| media-downloader | `media-downloader` | built from `docker/media-downloader/` | 8095 | recreate | yes | yes |
| doc-processor | `vncli-doc-processor` | built with `docker/media-processor/Dockerfile` | 8085, 8086 | recreate + `--rm` | yes | yes |
| translator | `translator` | `libretranslate/libretranslate:latest` | 5000 | reuse | no | no |

Mounts: `library/` → `/library`; Desktop → `/output` (media-downloader) and
`/host/Desktop` (doc-processor). Readiness is an HTTP `GET /` probe (not a bare TCP
connect, because Docker Desktop's proxy accepts connections for a dead process), 1.5 s
apart, 20 tries by default, 40 for bentopdf, 400 for translator's first-run model download.
Chrome is preferred and the OS default is the fallback. The engine also provides
`docker_ps_all`, `docker_logs_tail` (with an optional regex search), `docker_check`,
`docker_stop_all`, `docker_remove_containers`, `docker_remove_images`, `docker_disk_usage`.

### 2.4 AI and MCP

- Ollama via `ollama-rs` + `reqwest` (rustls). Default host `http://127.0.0.1:11434`,
  model `llama3.2`, temperature 0.2, 5-minute request timeout, history capped at 12
  messages, `TOOL_USE_REMINDER` on the outgoing user message, `[MCP: NONE]` on a
  tool-free turn, `[OLLAMA]` display markers, session reset on model switch.
- MCP host via `rmcp` 2: **12 tools** — 4 apps (`list_apps`, `open_app`, `stop_app`,
  `restart_app`), 7 docker (`docker_list_containers`, `docker_container_logs`,
  `docker_check`, `docker_stop_all`, `docker_remove_containers`, `docker_remove_images`,
  `docker_disk_usage`), 1 system (`system_list_processes`).
- Approval gate for the five destructive tools; headless auto-denies; the TUI approval is
  the same "type yes" input box.
- The chat worker attaches every tool's JSON schema, dispatches in-process through
  `call_by_name` (no HTTP round trip), streams report-based tools through a `LiveReporter`,
  and stops after 4 tool rounds.

### 2.5 Config, scripts, launchers, brand

- Config: `<config_dir>/vn/config.toml` (`ollama`, `sessions`, `prompts`, optional
  `[zotero]`); Unix mode 0600/0700; `load_or_init` never rewrites an existing file.
- Sessions: `<data_local_dir>/vn/sessions/<name>.json`.
- Scripts: matched `.sh`/`.bat` pairs under `scripts/ubuntu22`, `scripts/win11`,
  `scripts/tools-cli/alpine`, plus `dotfiles/ubuntu` and `dotfiles/win11`. `vn run` maps a
  name to a fixed relative path; `.bat` runs via `cmd /C`, `.sh` runs via `wsl bash` on
  Windows (UNC paths rejected).
- Launchers: `scripts/run_cli.bat` installs RustScan if missing, builds with
  `--target <host-triple>` (a different target directory from a plain `cargo build`), copies
  the binary to `%TEMP%` and starts `vn tray`, then runs the TUI. `scripts/run_cli.sh` is the Linux
  equivalent. `scripts/distribute_cli.*` packages a relocatable folder.
- Brand: there is no application mark yet; `assets/icons/black-square.*` is a placeholder.
  The suite's crystal exists in both reference repositories.

### 2.6 What is genuinely weak today (the port should fix these, not preserve them)

1. It is a terminal program first: there is no window, no icon, no installer story.
2. No test suite; CI is `workflow_dispatch` only, not a gate.
3. `reqwest`/`rustls`/`ring` (a TLS and C/asm stack) and `rusqlite` (bundled SQLite, C) sit
   in the tree, against the suite's "pure Rust" rule.
4. `tray.rs` writes `unsafe` FFI by hand.
5. `bib` writes `references.bib` and `citekeys.json` with `fs::write`, not atomically.
6. `vn sys update` / `vn sys clean` are stubs.
7. `open_docker.sh` only tries Docker Desktop through WSL and otherwise fails.
8. `run_cli.bat` builds a binary into a target directory that `cargo build` does not update;
   two "current" binaries exist and only one runs.
9. Two container names (`vncli-docs`, `vncli-doc-processor`) and four image names
   (`vncli-docs`, `vncli-doc-processor`, `vncli-library`, `vncli-media-downloader`) still say
   `vncli`; the repo says `vn-personal`.
10. The menu tree is code (`Vec<CommandItem>` inside a 2,500-line file), not data.

---

## 3. The target shape

```
vn-personal/
├── Cargo.toml                  workspace; default-members = ["apps/vn-personal"]
├── Cargo.lock
├── rust-toolchain.toml         channel 1.95, rustfmt + clippy
├── rustfmt.toml
├── clippy.toml
├── deny.toml
├── .cargo/config.toml
├── xtask/                      ci · fmt-fix · lint · test · notices · logo · parity
├── crates/
│   ├── core/                   vnp-core   pure: no I/O, no clock, no fs, no socket
│   ├── host/                   vnp-host   the only crate that touches the world
│   └── ui/                     vnp-ui     egui: World in, Action out; no I/O
├── apps/
│   ├── vn-personal/            the window (default member)
│   └── vn/                     the CLI (same grammar as today)
├── assets/
│   ├── logo/                   crystal + verdigris, BRAND.md, MANIFEST.toml, .rgba, pngs
│   └── fonts/                  Inter + JetBrains Mono (OFL), same files as vn-ranger
├── docs/
│   ├── PORT-PLAN.md            this file
│   ├── ARCHITECTURE.md
│   ├── UI.md
│   └── MCP-FUNCTIONS.md
├── scripts/                    unchanged task scripts, plus run.bat / run.sh
├── docker/                     library-portal, media-downloader, media-processor
├── dotfiles/                   unchanged
├── zotero/                     references.bib, citekeys.json
├── SECURITY.md · AGENTS.md · README.md · LICENSE · NOTICE · THIRD-PARTY-NOTICES.md
└── .github/workflows/          ci.yml (the gate), release.yml
```

Dependencies point one way:

| Crate | Depends on | Owns |
|---|---|---|
| `vnp-core` | nothing of ours | app registry, docker argv, script/task catalogue, settings schema, output classification, chat/session types, MCP policy, BibTeX model, read-only SQLite reader, time arithmetic |
| `vnp-host` | `vnp-core` | processes, docker, Ollama HTTP, git, RustScan, sysinfo, Zotero snapshot, files/atomic writes, tray, MCP server, single instance |
| `vnp-ui` | `vnp-core` | theme, fonts, icons, widgets, the 14 pages, `World`, `Action`, render tests |
| `apps/vn-personal` | all three | the window, the worker, the tray, the instance lock |
| `apps/vn` | core + host | clap grammar, direct command execution, the TUI until it is retired |

`vnp-core` has no `std::fs`, `std::process` or `std::net`. `vnp-ui` has no `std::fs`,
`std::process` or `std::net`, and no command-line string. Both are enforced by `xtask`, not
by good intentions (§11).

---

## 4. Decisions

Each decision is stated with the consequence it buys and the one it costs. D1–D6 shape
everything else; D7–D12 are policy.

### D1 — Two binaries; the window is the default `cargo run`

`apps/vn-personal` is the default workspace member; `apps/vn` is built with `-p vn`.
The app is the product; the CLI is a first-class interface to the same engine, not a
second implementation. `cargo build --release` produces the window, exactly as
`vn-finance` does.

*Cost:* two binaries to package, and a shared version to keep aligned (workspace
inheritance).

### D2 — The interface draws a `World` and returns `Action`s (ranger's contract)

`vnp-ui` never reads a file, spawns a process or opens a socket. It receives a `World`
built by the shell and returns `Vec<Action>`. The shell owns `vnp-host`, runs the worker,
and reduces `Event`s into the next `World`.

*Why not finance's `Session` in the UI:* finance's writes are short and synchronous; a
docker build or a model pull is neither. A page that could call `Session` would be a page
that can freeze the window.

### D3 — Command lines are data in `vnp-core`, not strings in the UI

Every docker invocation is built by a pure function and asserted against a golden vector.
The UI names an app (`AppId::Library`) or an operation (`Action::StopApp`); it never sees
`"--cap-drop"`, a port, or a path. This is the direct analogue of finance's "no rate
literal outside `assets/rules/`": one place owns the security posture, and a review sees a
diff there.

### D4 — One world crate, one runner, one cancellation model

`vnp-host` is the only crate that touches the machine. Every spawned process goes through
`host::runner`, which owns a process group/job object (`command-group`), streams stdout and
stderr as lines with a job id, and kills the whole tree on cancel or window close. Nothing
that can block runs on the UI thread; the UI polls a channel.

### D5 — Pure Rust, loopback-only network, no C build dependencies in the default build

- `unsafe_code = "forbid"` everywhere we write; OS APIs through safe crates.
- `rusqlite` is removed in favour of a read-only SQLite reader in `vnp-core` (§6.7).
- `reqwest`, `ollama-rs`, `rustls` and `ring` are removed. Ollama and MCP are loopback
  HTTP; a blocking HTTP/1.1 client over `std::net::TcpStream` (or `ureq` with TLS off) is
  enough, and it costs no TLS stack (§6.4).
- TLS is not supported, because nothing this application talks to should be remote. A
  non-loopback Ollama host is allowed only when explicitly configured, and the UI says so.
- If the SQLite reader slips, the fallback is a default-off feature with `rusqlite`, named
  as the one C exception in `THIRD-PARTY-NOTICES.md`, with a removal date. The plan's
  target is zero.

### D6 — The TUI is retired after parity; the CLI is kept

The window is the product's interface. `vn` keeps every subcommand and its output.
`vn tui` becomes a one-line pointer to the window (exit 0) in the cutover phase, and the
`ratatui`/`crossterm` tree is deleted. No SSH/TUI promise is made.

*Why:* two full interfaces over one engine is maintenance that buys nothing for a personal
desktop app; the parity checklist (§10.3) is what makes the removal safe.

### D7 — Configuration stays where it is

`<config_dir>/vn/config.toml` and `<data_local_dir>/vn/sessions/` keep their paths, so an
existing install opens with its settings. New keys (`[ui]`, `[mcp]`) are
`#[serde(default)]`; the loader never rewrites an existing file. The window and the CLI
read the same file. There is no `~/.vn-personal` data directory — a second location would
split one person's state in two.

### D8 — One window per user, but never one CLI

The GUI takes a single-instance lock (`vn-personal.instance` in the data dir); a second
launch asks the running window to come forward and exits. The lock is released if it is
stale. CLI commands take no such lock: `vn app open library` must work while the window is
open.

### D9 — The mark is the suite's crystal, with a new inlay

Same 24-unit geometry, same stroke, same ink tile; only the facet gradient changes (§17).
No new shape, rotation, outline or gradient direction.

### D10 — Parity is proved against fixtures, not by eye

Before any code moves, the current behaviour is recorded as JSON fixtures: app plans and
argv, the script map, the menu tree, MCP tool names and schemas, config parsing, docker
`ps` parsing, output classification, and a BibTeX export. The new crates assert value for
value. A fake `docker` on `PATH` and a fake Ollama server make `host` testable without
Docker or a model.

### D11 — The suite's visual contract, not a new one

The window copies the shared shell: a 264 pt rail in three groups plus a Settings row,
32 pt rows with a 3 pt accent bar, tested light/dark palettes, cards, KPI rows, tables,
status pills and dialogs. Fonts are embedded (Inter, JetBrains Mono), so the window looks
the same on a machine with no fonts installed. Only the accent family and the mark differ.

### D12 — British spelling in prose and identifiers

The suite already writes *colour*, *behaviour*, *licence*. Code follows (`Colour`, not
`Color`; `catalogue`). Field names a person might type (a config key, a JSON field) keep
their existing spelling so old files keep parsing.

---

## 5. `vnp-core` — the domain

Deterministic and total: the same inputs produce the same outputs, and every function that
needs "now" takes it as a parameter. No I/O.

| Module | What it owns |
|---|---|
| `app.rs` | `AppId`, `AppPlan`, `Lifecycle`, `Hardening`, `Mount`, `Readiness`, `plan(id, &Roots)`, `docker_run_args`, `docker_build_args`, `ready_probe_url` |
| `docker.rs` | `ps`, `logs`, `stop`, `rm`, `rmi`, `system df`, `prune`, `start` argv; `ContainerRow`; `parse_ps_line`; `validate_service_name` |
| `scripts.rs` | `ScriptId`, `ScriptSpec { id, label, relative_path, hosts, confirm, group }`, `SCRIPTS`, `resolve(name)` (including every legacy alias) |
| `tasks.rs` | the TUI menu tree as data: `TaskGroup`, `Task { label, group, hosts, action }`, `TASKS`; the single source for the Tasks page and the CLI's `vn run` catalogue |
| `ports.rs` | `COMMON_PORTS`, `subnet_24(ip)`, `rustscan_args(target, is_subnet)` |
| `system.rs` | `format_bytes`, `SysFacts` formatting, memory/disk percentages without a clock |
| `settings.rs` | the `config.toml` schema (`AppConfig`, `OllamaConfig`, `SessionsConfig`, `PromptConfig`, `ZoteroConfig`, `UiConfig`, `McpConfig`), defaults, `Theme`, migration from a file with no `[ui]` |
| `session.rs` | chat session file schema, `MAX_HISTORY_MESSAGES = 12`, `TOOL_USE_REMINDER`, `MCP_NONE_TAG`, `OLLAMA_MARKER`, `MAX_TOOL_ROUNDS = 4` |
| `mcp.rs` | tool names and count, `requires_approval(name)`, the app/approval policy — no `rmcp` types |
| `output.rs` | `LogEntry` (`Command`, `Info`, `Error`, `Stdout`, `Stderr`, `Mcp`), `classify`, `split_to_entries`, `tagged_tone`, `is_non_error_stderr_line` |
| `time.rs` | ISO-8601 from Unix seconds, civil-date arithmetic, weekday; no clock |
| `bib/` | `Item`, `Creator`, citekey assignment (pinned, suffix a/b/c), dedupe signature, deterministic render, merge-only diff |
| `sqlite/` | read-only SQLite over byte slices: header, page btree, overflow pages, record varints, WAL overlay; the Zotero queries in one module (the files are read by `host`) |
| `parity.rs` (test-only) | serialisable snapshots used by the golden fixtures |

Design rules:

- Values, not side effects: `plan()` takes `Roots { repo, home, desktop }`; it never asks
  the environment.
- Every argv vector is `Vec<String>`, never a shell string. No function accepts a command
  line a caller assembled.
- Every parser (`parse_ps_line`, `parse_sqlite`, `parse_bib`) is total: an unexpected shape
  is a typed error with the offending bytes, never a panic.
- No `unwrap`, `expect`, `panic`, `todo`, `unimplemented` (workspace lints); tests stand the
  lint down at crate level.

Acceptance: every golden fixture from §10 passes; `xtask` finds no I/O symbol under
`crates/core`; the AppPlan registry reproduces all six plans byte for byte.

---

## 6. `vnp-host` — the world

The only crate that reads the machine or writes to it. Every entry point returns an
outcome a person can act on.

### 6.1 `runner.rs`

```rust
pub struct JobId(u64);
pub enum RunnerEvent { Started { id, label }, Line { id, entry: LogEntry }, Finished { id, outcome } }
pub struct Runner { /* sender to the shell's channel */ }
impl Runner { pub fn start(&self, job: JobSpec) -> JobHandle; }
pub struct JobSpec { pub label: String, pub program: String, pub args: Vec<String>, pub env: Vec<(String,String)>, pub cwd: Option<PathBuf> }
pub struct JobHandle { pub id: JobId, pub cancel: Arc<AtomicBool> }
```

- `group_spawn()` (command-group), stdout and stderr read on their own threads, lines sent
  with the job id.
- `cancel` kills the group, not just the child, and the outcome says `Cancelled` (not an
  error).
- The runner owns no UI text; labels come from `core`.
- A dropped window drops the runner, which kills every job.

### 6.2 `docker.rs` + `apps.rs`

- `docker.rs` executes the argv `core::docker` builds and parses the output.
- `apps.rs` orchestrates one plan: `check_daemon` → create mount dirs → build (streamed)
  or pull → `rm -f` for recreate, `start` for a clean stopped reuse, `run` otherwise → wait
  for readiness → open browser.
- The readiness wait checks the container is still running on every attempt; a container
  that exits during startup returns the last 15 log lines, not a timeout.
- A missing Docker binary, a stopped daemon, a port taken, a failed build: each is a
  distinct sentence with the next action, never a raw `anyhow` chain.
- `start_docker()`: Windows launches `Docker Desktop.exe` from the known locations;
  Linux runs `systemctl --user start docker` only when it needs no password, otherwise
  says the exact command; macOS is out of scope for the release build.
- The two `vncli-*` container names move to `vn-personal-docs` and
  `vn-personal-doc-processor`; the four unprefixed names (`bentopdf`, `translator`,
  `library`, `media-downloader`) stay. A first-run migration finds the old containers,
  offers to remove them, and never removes anything without the same confirmation as
  `stop`.

### 6.3 `git.rs`, `net.rs`, `sys.rs`, `scripts.rs`, `browser.rs`

Straight ports of today's behaviour, with the same discovery rules and the same allow-list:

- git: default root `~/dev`, direct children with `.git`, `pull --ff-only` or
  `status --short --branch`; the path-traversal refusal stays.
- net: RustScan only, `--greppable --scripts none --tries 1`, common ports for a subnet,
  full scan for an explicit target; a missing binary says how to install it.
- sys: one `sysinfo` snapshot per request, no cache.
- scripts: the resolved path must be inside the repo's `scripts/` or `dotfiles/` tree, the
  name must exist in `core::scripts::SCRIPTS`, `.bat` via `cmd /C`, `.sh` via `bash` or
  `wsl bash`; no user string is ever interpolated into a command line.
- browser: Chrome candidates first, `opener`/OS default second; a headless caller can
  suppress it with `no_open` (the MCP default).

### 6.4 `ollama.rs` — the loopback client

A blocking HTTP/1.1 client over `std::net::TcpStream`, with `Connection: close`, a read
timeout and no redirects:

- `GET /api/tags` → models;
- `POST /api/show` → capabilities (`tools`);
- `POST /api/pull` → NDJSON progress, one event per whole percent or phase change;
- `POST /api/chat` → NDJSON deltas, tool calls, done.

No TLS, no proxy, no cookie jar, no redirect. Host parsing accepts `http://host:port`
(default port 11434); `https://` is refused with a sentence. A non-loopback host is
allowed only with `ollama.allow_remote = true` and is marked on the AI page.

*Why not `ureq`:* it is the first fallback if the hand-written client's tests are not
convincing, built with default features off. Either way, `reqwest`, `rustls` and `ring`
leave the tree.

### 6.5 `mcp/`

`rmcp` 2 stays (it is pure Rust), but it lives here and nowhere else:

- `server.rs`: stdio (`vn mcp serve`) and streamable HTTP (default `127.0.0.1:7332`);
- `apps_toolset.rs`, `docker_toolset.rs`, `system_toolset.rs`: the same 12 tools, same
  names, same schemas;
- `approval.rs`: the gate. In the app it sends an `ApprovalRequested` event and waits for
  an `Action::McpDecision`; headless auto-denies with the same sentence;
- `report.rs`: `run_reported` / `LiveReporter` for streaming tools;
- the embedded server starts with the window and stops with it; the MCP page shows state,
  port and tool count, and lets a person copy the stdio/HTTP command.

Tool names do not change. Descriptions change "vncli" to "vn-personal".

### 6.6 `store.rs` + `paths.rs`

- Atomic replacement: unique temp name in the same directory, write, `sync_all`, rename,
  directory sync. Used for `references.bib`, `citekeys.json`, `config.toml` and settings.
  (This fixes today's plain `fs::write` in `bib`.)
- Session files: one JSON file per session, written atomically, schema unchanged.
- Log: append-only `logs/vn.log` under the data dir, `sync_data` per line if the person
  asked for durable history; the in-memory output is capped at 5,000 entries.
- Config init: create the directory with 0700 and the file with 0600 on Unix; never
  rewrite an existing file.
- Paths: `<config_dir>/vn/config.toml`, `<data_local_dir>/vn/{sessions,logs}`, repo root by
  the same four-step resolution, now also reading `VN_PERSONAL_REPO_ROOT` before
  `VNCLI_REPO_ROOT`.

### 6.7 `bib.rs` + the read-only SQLite reader

This is the one substantial new component. It replaces `rusqlite` (bundled C) with a
reader that does exactly what `vn bib` needs and nothing else. It takes the database bytes
and, when present, the WAL bytes; `host` copies and reads the files, so `vnp-core` stays
I/O-free.

- parse the 100-byte header, page size, encoding;
- walk table btree pages, interior and leaf; follow overflow pages;
- decode records (varint serial types, NULL/INTEGER/REAL/TEXT/BLOB);
- overlay committed WAL frames (header salts, per-frame checksums, commit frames) so a
  snapshot taken while Zotero is open sees the same rows SQLite would;
- expose typed queries: items, item types, fields, item data, creators, item creators,
  deleted items.

Scope guard: read-only, no schema changes, no extensions, no `ATTACH`, no user SQL. An
unknown page type, a bad checksum or a truncated file is an error with the byte offset.
Fixtures: a small synthetic `zotero.sqlite` (+ a WAL variant) checked in with its SHA-256,
and a golden `.bib` export from it. A real library is never committed.

*Go/no-go:* a five-day spike after Phase 2 starts. If the WAL overlay is not trustworthy,
ship the default-off `rusqlite` feature for one release, document the exception in
`THIRD-PARTY-NOTICES.md`, and keep the reader behind the same typed interface so the swap
is invisible to the rest of the port.

### 6.8 `tray.rs` and `instance.rs`

- Tray: `tray-icon` (which wraps the Win32 calls safely), with menu **Open vn-personal**,
  **Open CLI terminal**, **Quit**. It is a separate resident process, as today, so it
  cannot entangle the window's event loop. It starts the window executable (or focuses it
  through the instance lock). The "Open Admin TUI Terminal" item is retired: scripts prompt
  for their own elevation, and the window never runs elevated.
- Instance: a lock file in the data dir with the PID and a start time; a second launch
  writes a "wake" request and exits; the running window sees it on the next frame and
  comes forward. Stale locks are detected and cleared. The CLI takes no lock.

---

## 7. `vnp-ui` — the window

### 7.1 The shell

Copied from the suite, not invented:

- top bar: mark + `vn-personal` + one-line description; on the right the live status
  (jobs running, Docker, Ollama, MCP) and the theme switch;
- rail: 264 pt, four groups (Geral · Aplicações · Ferramentas · Apoio) with Definições and
  Sobre closing the list under a divider, 32 pt rows, 3 pt accent bar, counts where a page
  has a number (running containers, installed models, library PDFs, pending approvals);
- page header: 21 pt title, 11.5 pt subtitle; filters on the right where a page has them;
- content: vertical scroll only, capped at 1440 pt; no horizontal scroll;
- status: a message in the bottom-right corner that goes away (ranger's notice), not a
  permanent line (finance's status bar) — an acknowledgement is not a state;
- dialogs: a 440–520 pt card, a title, the facts, the buttons; destructive actions show the
  exact command and require typing `yes` (the TUI's rule, kept).

Window: `WINDOW_START = [1400, 900]`, `WINDOW_MIN = [980, 760]`; the minimum is measured
from the rail fit, and a test fails if a page is added that pushes the last row under the
foot.

Type (embedded Inter + JetBrains Mono): `PAGE_TITLE 21`, `SECTION 17`, `FIGURE 24`,
`FIGURE_SMALL 18`, `BODY 13`, `BODY_SMALL 12.5`, `CAPTION 12`, `MICRO 11`, `MONO 11.5`.
Nothing below 11.

### 7.2 The pages

Fourteen pages, four groups. Every TUI leaf has a home; the last column says where.

| # | Page | What it draws | TUI equivalent |
|---|---|---|---|
| 1 | **Resumo** | status strip (Docker, Ollama, MCP, jobs), five KPIs (containers running, images, apps ready, models, free disk), a 2×3 app grid with Open, recent activity (last 8 lines, link to Atividade), alerts (daemon down, Ollama unreachable, repo root missing, RustScan missing) | header + dashboard + Docker/Running/MCP panels |
| 2 | **Atividade** | the full CLI Output: filter by text and severity, follow tail, jump to last error, clear view, export; entries tagged `[DOCKER]`, `[MCP]`, `[AI]`, `[SCRIPT]` | CLI Output |
| 3 | **Aplicações** | six app cards: what it is, port/URL, build vs pull, recreate vs reuse, state (absent/stopped/running/building/ready), Open · Stop · Restart · Logs | the Open submenu's six `app open` |
| 4 | **Docker** | daemon status + start button; containers table (port, image, name, state, status) with row actions Start/Stop/Logs; images count and disk usage; Check, Prune, Stop all, Remove containers, Remove images (typed confirm) | Docker panel, `docker ps/up/down/prune/check/stop-all/remove-*` |
| 5 | **Documentos** | the `library/` folder: PDFs with size, modified date, tags and folder from `.portal/portal.json`; open a PDF, open the library portal, reveal the folder; a note that editing happens in the portal | `app open library` (plus a read-only native view) |
| 6 | **Transferências** | the Desktop files produced by media-downloader (name, size, time), open/reveal, open the downloader; the "saved to Desktop" rule stated | `app open media-downloader` (plus a read-only native view) |
| 7 | **IA** | Ollama status, model picker (tool-capable only), pull with live progress, a real chat: message list, tool-call chips with live output, approval cards, composer, model switch warning | AI submenu, select model, download, chat, MCP panel's backend |
| 8 | **Bibliografia** | Zotero status: items, entries in `.bib`, pinned citekeys, missing/deleted counts; Sync dry-run, Sync, open `references.bib`; the merge-only promise stated | `bib sync`, `bib status` |
| 9 | **Rede** | RustScan target (blank = local `/24`), live output, result lines with host:port; Check internet, Check peripherals | network submenu + `net scan` |
| 10 | **Sistema** | host facts (OS, kernel, CPU, RAM, disks), git repos table with Sync and Status per row and a root picker, process table (`sysinfo`, filter, capped), `run update`/`clean` shown as not implemented | `sys info`, `git sync/status`, system MCP tool |
| 11 | **Tarefas** | the OS script catalogue as a table, grouped (Dependencies, Dotfiles, GitHub, Container, Ollama); OS-gated; confirm flag on `setup-dotfiles`; live output per task | the six OS submenus and every `vn run <name>` |
| 12 | **MCP** | server state (on/off, transport, port, uptime, tool count), the 12 tools with descriptions and whether they need approval, pending approvals, copy `vn mcp serve` commands | MCP Server panel + approval input |
| 13 | **Definições** | theme (light/dark, pinned), browser preference, Ollama host/model, repos root, Zotero paths, MCP port, log retention, config/data paths, "open config", "open data folder" | (new: the TUI had none) |
| 14 | **Sobre** | what it does, what it never does (no cloud, no telemetry, no auto-update, no elevation), version, licence, project URL | (new) |

The rail is: Geral (Resumo, Atividade) · Aplicações (Aplicações, Docker, Documentos,
Transferências) · Ferramentas (IA, Bibliografia, Rede, Sistema, Tarefas) · Apoio (MCP,
Definições), with Sobre closing the list under a divider.

`Documentos` and `Transferências` are the only pages that add a read-only view of data the
TUI only opened in a container. They do not replace the portal; they make the app useful
without a browser, which is the point of "a personal app to deal with documents and
downloads". They read files and nothing else.

### 7.3 `World`, `Action`, `Event`

```rust
// vnp-ui
pub struct World {
    pub docker: DockerState,          // Unknown | Down { reason } | Up { containers, images, disk }
    pub apps: Vec<AppCard>,           // six, always in registry order
    pub jobs: Vec<JobRow>,            // id, label, started, state
    pub output: OutputState,          // entries, filter, follow, unread
    pub ai: AiState,                  // reachable, models, selected, turns, streaming, pending approval
    pub bib: BibState,                // last report or Idle
    pub system: Option<SysFacts>,
    pub git: GitState,
    pub net: NetState,
    pub library: LibraryState,        // documents, portal state
    pub downloads: DownloadsState,
    pub mcp: McpState,                // running, port, tool count, approvals
    pub settings: Settings,
    pub paths: Paths,
    pub notice: Option<Notice>,
    pub error: Option<String>,
    pub version: String,
    pub now_unix: u64,
}
```

Actions are the only way to ask for work:

```rust
pub enum Action {
    SetPage(Page), SetTheme(Theme), SetSetting(SettingEdit), DismissNotice,
    OpenApp(AppId), StopApp(AppId), RestartApp(AppId), StartDocker, RefreshDocker,
    DockerLogs { container: String, lines: u32 }, DockerStart(String), DockerStop(String),
    DockerPrune, DockerStopAll, DockerRemoveContainers, DockerRemoveImages,
    AiRefresh, AiSelectModel(String), AiPull(String), AiChat(String), AiResetSession,
    BibStatus, BibSync { dry_run: bool },
    GitSync { root: Option<PathBuf> }, GitStatus { root: Option<PathBuf> },
    NetScan { target: Option<String> }, RefreshSystem,
    RunScript(ScriptId), CancelJob(JobId),
    OpenLibrary, OpenPortal, OpenDownloader, RevealPath(PathBuf), OpenUrl(String), CopyText(String),
    McpStart, McpStop, McpDecision { id: u64, approve: bool },
    Quit,
}
```

`Event` lives in `vnp-core` (with its payload types in `core::state`) so `host` can emit it
and `ui` can consume it:

```rust
pub enum Event {
    JobStarted { id: JobId, label: String },
    JobLine { id: JobId, entry: LogEntry },
    JobFinished { id: JobId, outcome: JobOutcome },
    Docker(DockerState), Apps(Vec<AppCard>), System(SysFacts), Git(GitState),
    Models(Vec<ModelInfo>), AiStatus(AiStatus), ChatDelta(String), ChatTurn(ChatTurn),
    ToolActivity { call_id: String, line: String },
    ApprovalRequested { id: u64, tool: String, description: String },
    Bib(BibReport), Net(NetLine), Library(LibraryState), Downloads(DownloadsState),
    Mcp(McpState), Notice(String), Error(String),
}
```

The worker is the only place that matches on both: `Action` in, `Event` out. `World` is a
pure reduction of the events, so a render test can build one by hand.

### 7.4 States a page must draw

Every page has four, and the render test covers each with a fixture World:

1. **unavailable** — Docker not installed, Ollama unreachable, no Zotero, no repo root:
   the reason and the next action, never zeros that look like data;
2. **empty** — running, nothing to show: what was checked, not "all clean";
3. **busy** — a job running: the live line, a cancel button, the rest of the page still
   works;
4. **populated** — the real table/cards.

### 7.5 Tests

- `theme.rs`: every text pair ≥ 4.5:1 in both palettes, control boundary and scroll bar
  ≥ 3:1, no type below 11, one type scale.
- `tests/render.rs`: one `Context::run_ui` pass per page, both palettes, from a fixture
  `World`; assert the page produced shapes and did not panic; a second pass with the
  unavailable/empty Worlds.
- rail fit: `Page::ALL.len()`, row height, group headers and foot against `WINDOW_MIN`.
- "no page paints past the right edge" (finance's test) is kept.
- `xtask` asserts `vnp-ui` has no `std::fs`, `std::process`, `std::net`, `Command`, or a
  `--flag` string.

---

## 8. The binaries

### 8.1 `apps/vn-personal`

- `main.rs`: `eframe::run_native`, window title `vn-personal <version>`, app id
  `vn-personal`, icon from `assets/logo/vn-personal-app.rgba`, `WINDOW_START/MIN`, a
  `Failure` window when the data directory or config cannot be opened (this build has no
  console).
- `app.rs`: owns `Ui`, `World`, the window session (settings + paths + instance guard), and
  the worker handle. `update()` drains events, calls `Ui::show`, forwards actions, handles
  `Quit`, and asks for a repaint only when there is work.
- `worker.rs`: owns `vnp-host`, receives `Action`, starts jobs, polls docker every 4 s
  while the window is visible (paused when hidden), runs the chat loop, serves MCP,
  forwards approvals.
- `tray.rs` / `instance.rs`: spawn the tray, take the lock.
- Flags: `--version`, `--diagnose` (where the config/data are, whether Docker and Ollama
  answer, MCP port), `--open <app>` (open a window and immediately open one app).

### 8.2 `apps/vn`

The grammar in §2.1 is preserved character for character, because muscle memory, docs and
scripts depend on it. Internally every command becomes three lines: parse → call
`vnp-host` → print. `--repo-root` and `--config` keep their meaning.

Additions, not changes:

- `vn gui` opens the window (or focuses it through the lock), so a terminal person is not
  forced to remember a second binary;
- `vn` with no subcommand prints the subcommand list and one line pointing at `vn gui`; it
  does not silently open a window;
- `vn tui` prints `The dashboard is now the vn-personal window. Run: vn gui` and exits 0
  (Phase 7);
- `VN_PERSONAL_REPO_ROOT` is read before `VNCLI_REPO_ROOT`.

### 8.3 Launchers

| File | Does |
|---|---|
| `scripts/run.bat` / `run.sh` | build `-p vn-personal` in release and open the window |
| `scripts/run_cli.bat` / `scripts/run_cli.sh` | build `-p vn` (no `--target`; one target directory) and run the CLI; keep the RustScan bootstrap |
| `scripts/distribute_cli.bat` / `.sh` | package `vn-personal.exe` + `vn.exe` + `docker/` + `scripts/` + `dotfiles/` + `zotero/` + `README` + licences into one folder; the app is the one a person double-clicks |

The `--target` build in today's `run_cli.bat` is deleted: one `cargo build` writes one
binary, and the launcher runs that binary. That bug is 60% of the confusing bug reports
this repository will otherwise inherit.

---

## 9. The job protocol

One sequence, used by every long operation:

1. The page returns `Action::OpenApp(AppId::Library)`.
2. The shell creates a `JobId`, inserts a `JobRow`, and sends `JobSpec` to the runner.
3. The runner emits `JobStarted`, then `JobLine` per stdout/stderr line (already classified
   by `core::output`), then `JobFinished { outcome }`.
4. The shell reduces each event into `World`; the page redraws. The rail count and the
   status strip update from the same reduction.
5. Cancel is `Action::CancelJob(id)` → `JobHandle.cancel` → process-group kill →
   `JobFinished { Cancelled }`; the page says "cancelled", not "failed".
6. Closing the window drops the runner, which cancels every job. There is no orphaned
   `docker build`.

Approvals are their own small protocol: `ApprovalRequested { id, tool, description }` →
the MCP page (or the dialog over any page) shows the exact tool and arguments → `Action::
McpDecision { id, approve }` → the waiting tool call resumes. Headless: auto-deny, with
the same sentence the TUI prints.

Backpressure: the runner sends lines through a bounded channel (8,192 lines); when full it
blocks the reader threads, not the UI. The output store drops the oldest entries beyond
5,000 and says how many it dropped.

---

## 10. The parity harness

### 10.1 Fixtures, recorded before the move

Add a hidden `vn __parity <dir>` to the **old** binary. It writes:

| Fixture | Content |
|---|---|
| `apps.json` | for all six apps: container, image, build context, lifecycle, hardening, pids, ports, env, mounts, readiness, URL, plus `docker run`/`docker build` argv with the repo root normalised to `<repo>` |
| `docker.json` | argv for ps/logs/stop/rm/rmi/df/prune/start, and parsed rows from a sample `docker ps --format {{json .}}` |
| `scripts.json` | every `map_script` arm and legacy alias → relative path; `try_native` aliases → app/docker operation |
| `menu.json` | the full `MenuKind` tree: menu, items, labels, actions, OS gate, confirm flag |
| `mcp.json` | tool names, descriptions, JSON schemas, approval flags, tool count |
| `config.toml` cases | a default config, an old config without `[zotero]`, an old config without `[ui]` |
| `bib.bib` + `citekeys.json` | export of a small fixture database, dedupe on and off |
| `output.json` | sample lines → `LogEntry` classification and tag tone |
| `sys.json` | a `SysFacts` snapshot shape (values normalised) |

The fixtures are committed under `crates/core/tests/golden/` with a README naming the
commit they came from. The old binary is then allowed to disappear. For `bib`, `__parity`
creates the synthetic Zotero database with the old tree's `rusqlite` (a Zotero-shaped schema
with a handful of items, a duplicate pair and one WAL-only commit), exports it, and checks
both the database and the `.bib` in, so the reader is tested against a file it did not
build.

### 10.2 Fakes

- **fake docker**: a tiny program named `docker` (built as a test helper) placed first on
  `PATH` by the test. It records argv to a file and replays scripted stdout/stderr/exit
  codes: ps running/stopped/absent, build success/failure, run, logs, inspect.
- **fake Ollama**: a `TcpListener` on `127.0.0.1:0` in the test that answers
  `/api/tags`, `/api/show`, `/api/pull` and `/api/chat` with canned NDJSON.
- **fake Zotero**: the synthetic `zotero.sqlite` and a WAL variant.

### 10.3 The checklist (the cutover gate)

Every item is exercised once by hand on Windows and Linux, and the ones with a fixture are
also a test:

- [ ] `vn` with no subcommand prints the pointer (Phase 7); `vn gui` opens the window.
- [ ] Every CLI subcommand from §2.1 still parses and prints the same kind of output.
- [ ] Each of the six apps: open (build/pull, wait, browser), stop, restart, logs, state.
- [ ] Docker: check, ps, start/stop one container, prune, stop-all, remove containers,
      remove images, disk usage.
- [ ] AI: status, models (tools-only), pull, chat; a tool call streams; an approval is
      asked and honoured; a denied approval changes nothing.
- [ ] Bib: status, dry-run, sync; citekeys stable; merge-only; a deleted Zotero item stays
      in the file.
- [ ] System: facts, git sync/status, process table.
- [ ] Network: local `/24` scan, explicit target, missing RustScan message.
- [ ] Tasks: every OS-relevant script, the confirm on dotfiles, live output, cancel.
- [ ] MCP: stdio and HTTP; 12 tools; destructive tools denied headless; approved in the
      window.
- [ ] Window: theme persists, rail fits at the minimum, every page draws its four states,
      close cancels jobs, second launch focuses the first.
- [ ] Release zip runs on a machine with no Rust, no Docker, no Ollama (each says why).

---

## 11. Pure, safe Rust, made checkable

### 11.1 The lint table (workspace)

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
missing_docs = "warn"
unreachable_pub = "warn"

[workspace.lints.clippy]
dbg_macro = "deny"
todo = "deny"
unimplemented = "deny"
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
manual_let_else = "warn"
redundant_else = "warn"
semicolon_if_nothing_returned = "warn"
```

Tests stand the panic lints down at crate level, as ranger does.

### 11.2 The audits (`cargo xtask ci`)

1. `cargo fmt --all --check`
2. `cargo clippy --workspace --all-targets --locked -- -D warnings`
3. `cargo test --workspace --locked`
4. **unsafe audit** — no `unsafe` token outside the lint table in `crates/`, `apps/`,
   `xtask/`.
5. **layer audit** — `crates/core`: no `std::fs`, `std::process`, `std::net`, `std::thread`;
   `crates/ui`: none of those and no `Command`, no `--` flag literal; `crates/host`:
   `std::process` only in `runner.rs` and `browser.rs`, `std::net` only in `ollama.rs` and
   `mcp/`.
6. **dependency audit** — fail on `rusqlite`, `libsqlite3-sys`, `ring`, `aws-lc-sys`,
   `openssl-sys`, `native-tls`, `reqwest`, `rustls`, `curl-sys`, `zlib-sys`; print every
   `*-sys` crate in the resolved graph with its licence. The §6.7 fallback, if it is ever
   active, is the single dated exception and the audit names it as such.
7. **notices check** — `THIRD-PARTY-NOTICES.md` matches `cargo metadata`.
8. **logo check** — every file in `assets/logo/` matches `MANIFEST.toml` (SHA-256).
9. **language check** — mojibake scan and a British-spelling list for prose files.

`xtask` also runs the full gate in the `ci` profile (dependencies unoptimised, no
incremental), so the loop is minutes, not an afternoon.

### 11.3 What "pure" means here, precisely

- **Our code:** 100% safe Rust, no `unsafe` block anywhere.
- **The binary's dependency graph:** no C or C++ build dependency in the default build.
  Every crate is Rust; OS access goes through safe wrappers (`sysinfo`, `command-group`,
  `tray-icon`, `windows-sys` behind a wrapper, `fs4` if used).
- **Network:** loopback only, plain HTTP, no TLS, no redirects. The only sockets are the
  Ollama client and the MCP server. `xtask` names those two modules.
- **The one escape hatch:** if the SQLite reader misses its gate, `rusqlite` returns as a
  default-off feature for one release. It is written down, dated and visible in the notices,
  not quietly accepted.

---

## 12. Phases

Estimates are for one experienced Rust developer, part-time; they are ranges, not dates.

### Phase 0 — Freeze the reference (2–3 days)

- tag `pre-port`;
- add `__parity` and the fake docker/Ollama helpers to the **old** tree;
- record every fixture in §10.1 and check it in;
- write `docs/ARCHITECTURE.md` as the target contract (can start from this plan).

**Done when:** the old binary reproduces every fixture byte for byte, and a test reads
them.

### Phase 1 — Workspace (2–3 days)

- root `Cargo.toml` (edition 2024, rust 1.95, lints, profiles), toolchain, rustfmt,
  clippy, deny, `.cargo`;
- `git mv cli/crates/vn apps/vn`; delete `cli/`; add the three crate skeletons;
- `xtask ci` with the audit skeleton; CI on push/PR; notices generator;
- `scripts/run.*`, `scripts/run_cli.*` updated for the new paths.

**Done when:** `cargo xtask ci` is green and `cargo run -p vn -- sys info` works from the
new layout.

### Phase 2 — `vnp-core` (2–3 weeks)

- app registry + all argv builders against `apps.json`;
- docker argv + `ps` parsing; scripts + tasks; ports + RustScan argv; system formatting;
  settings schema; time; session; MCP policy; output classification;
- BibTeX model: entry, citekey assignment, dedupe, render, merge diff against `bib.bib`;
- SQLite reader spike (5 days) and go/no-go.

**Done when:** every golden fixture passes; the layer audit is green; every public
function has a test or a documented reason.

### Phase 3 — `vnp-host` (3–4 weeks)

- runner + cancellation (test with a long child that spawns a grandchild);
- docker + apps (fake docker end to end: argv, readiness, exit-during-start, browser
  suppressed);
- Ollama client (fake server: tags, show, pull progress, chat deltas, tool calls,
  timeout);
- git, net, sys, scripts, browser, store, paths, instance;
- Bib sync end to end on the fixture DB; atomic writes;
- MCP: the 12 tools, approvals, stdio + HTTP, live reporter;
- tray.

**Done when:** every CLI command runs through `host` with unchanged output, and `vn app
open` against the fake docker produces the exact argv from the fixture.

### Phase 4 — `vnp-ui` (4–5 weeks)

- theme (verdigris) + contrast tests; fonts; icons; widgets; shell;
- `World`/`Action`/`Event` reduction;
- pages in this order: Atividade, Resumo, Aplicações, Docker, IA, Bibliografia, Sistema,
  Tarefas, Rede, Documentos, Transferências, MCP, Definições, Sobre;
- render tests per page and per state.

**Done when:** each page draws four fixture states in both palettes; the rail fits; a
review of screenshots against the suite passes.

### Phase 5 — The window (1–2 weeks)

- eframe shell, worker, instance, tray, icon, failure window, `--diagnose`, `--open`;
- destructive dialogs and approvals;
- window geometry and last page persisted.

**Done when:** the §10.3 checklist passes by hand on Windows and Linux, except the items
that need the cutover.

### Phase 6 — CLI on the new engine (1 week)

- rewrite `apps/vn` as thin wrappers; add `vn gui`; keep output identical;
- launchers rebuilt without `--target`; distribution packages both binaries.

**Done when:** the CLI contract tests pass and `scripts/run_cli.bat` runs the binary it built.

### Phase 7 — Cutover (1–2 weeks)

- retire the TUI (`vn tui` pointer; delete ratatui/crossterm);
- rename `vncli` → `vn-personal` everywhere (docs, MCP descriptions, container names +
  migration, log/tray names, env var fallback);
- logo assets and `BRAND.md`; `cargo xtask logo`;
- README, AGENTS, ARCHITECTURE, UI, MCP-FUNCTIONS, SECURITY, NOTICE, notices;
- release workflow; tag `v0.1.1`.

**Done when:** the full checklist is signed off, `cargo xtask ci` is green on Windows and
Linux, and a release zip opens on a clean VM.

**Total: roughly 12–16 weeks.**

---

## 13. Risks and fallbacks

| Risk | Impact | Mitigation / fallback |
|---|---|---|
| The SQLite reader cannot be trusted (WAL, odd pages) | blocks `bib` | five-day spike before committing; feature-gated `rusqlite` for one release, documented; typed interface so the swap is invisible |
| A hand-written HTTP client mishandles streaming/chunked responses | AI page is flaky | test against the fake server with chunked, slow and truncated bodies; fallback to `ureq` with TLS off; never parse with a regex |
| `tray-icon` fights eframe's event loop | tray unreliable | keep the tray as a separate process that launches/focuses the window, as today; the window knows nothing about the tray |
| Docker unavailable on the test machines | apps untested | fake docker covers argv and orchestration; one manual smoke on a machine with Docker; every page says why when it is down |
| Scope creep in Documentos/Transferências | the port slips | they are read-only lists with an "open the portal/downloader" button; no editing, no download engine in the app |
| Two binaries drift in version | confusing releases | workspace version inheritance; `xtask` asserts both `CARGO_PKG_VERSION`s match |
| Removing `reqwest`/`rusqlite` breaks a dependency's transitive graph | build fails late | do it in Phase 2/3 behind a branch, with `cargo tree` before/after; `xtask` prints the `-sys` set |
| The old TUI's chat logic is lost in the rewrite | model behaves worse | port the constants and prompts verbatim from `core::session`; keep the `[MCP: NONE]` grounding; test the tool loop against the fake Ollama |
| The rail does not fit 14 pages at the minimum height | last row hidden | measure before choosing `WINDOW_MIN`; the fit test fails the build |

---

## 14. Release and distribution

- **Windows 10/11 x86_64**: `vn-personal-<version>-windows-x86_64.zip`, one top-level
  folder with `vn-personal.exe`, `vn.exe`, `docker/`, `scripts/`, `dotfiles/`, `docs/`
  (the mdBook the `docs` app builds), `README.md`, `LICENSE`, `NOTICE`,
  `THIRD-PARTY-NOTICES.md`; no installer, no admin. The author's `zotero/` bibliography is
  not shipped: the folder is the person's own, and `vn bib` resolves it from the config or
  the working repository.
- **Source**: `vn-personal-<version>-source.zip` with `scripts/run.sh` and
  `scripts/run.bat` for Linux/macOS builds from source.
- `SHA256SUMS.txt` after every build; draft release, publish only when the artifact and
  checksums are attached; never replace an asset on a published tag.
- The data folder is created on first launch; the config keeps its current path; the
  library, Desktop mount and Zotero library are the person's own folders and are never
  copied into the package.
- Update is replacing the program folder; the settings, sessions, library and bibliography
  stay where they are.

CI: `.github/workflows/ci.yml` runs on push/PR (not manual), calls `cargo xtask ci`, plus
`cargo-deny` and `cargo-audit`. `release.yml` calls the same gate before it builds with
`cargo build --release --locked -p vn-personal -p vn`; a bare `cargo build --release`
builds only the default member, which is the window, so the CLI must be named.

---

## 15. Documentation that has to change

| File | Change |
|---|---|
| `README.md` | new identity, the window screenshot, install, features, the CLI table, the two data paths, the crystal |
| `AGENTS.md` | rewritten for the four-layer workspace: rules, commands, the page map, the action path, how to add an app/tool/page |
| `docs/ARCHITECTURE.md` | new: the layers, the invariants, the job protocol, the parity harness |
| `docs/UI.md` | new: the palette, type, rail, window, page patterns, the four states |
| `docs/MCP-FUNCTIONS.md` | moved from `docs/mcp-functions.md`, 12 tools, approval policy, the app's embedded server |
| `SECURITY.md` | no unsafe, loopback-only network, docker posture, script allow-list, the SQLite exception if used |
| `THIRD-PARTY-NOTICES.md` | generated; every crate and licence |
| `NOTICE` | copyright + AGPL-3.0-only application |
| `assets/logo/BRAND.md` | the crystal, verdigris, construction, contrast, files |

`CLAUDE.md` keeps pointing at `AGENTS.md`.

---

## 16. The first week, concretely

1. Tag `pre-port`; branch `port/vn-personal-app`.
2. Add `vn __parity` to the old binary and dump the fixtures; commit them with a README.
3. Write the fake `docker` helper and the fake Ollama server; prove them against the old
   code (`vn app open` with the fake on PATH).
4. Create the root workspace, `git mv cli/crates/vn apps/vn`, delete `cli/`.
5. Add the three crate skeletons with `#![forbid(unsafe_code)]`, docs and the lint table.
6. Add `xtask` with `ci`, `fmt-fix`, `lint`, `test` and the audit stubs.
7. Point CI at `cargo xtask ci`; run it on the branch.
8. Port `core::app` and `core::docker` first, against `apps.json`; delete the old plan
   table only when the fixture passes.
9. Port `core::scripts` + `core::tasks` against `scripts.json` and `menu.json`.
10. Write `docs/ARCHITECTURE.md` from §3–§9, so the next person reads the contract rather
    than the plan.

The first visible milestone is Phase 2's `apps.json` test passing: at that point the
repository already knows, mechanically, that the port has not changed a single docker
flag.

---

## 17. The colour: **Verdigris**

### 17.1 The proposal

> **Verdigris — `#0F766E`.**
> The crystal's inlay gradient runs `#5EEAD4` at the crown, `#0F766E` at 55%, and
> `#0B4F4A` at the base. The middle stop is the window's light accent; the crown stop is
> its dark accent; the tile stays the suite's ink `#0B0D10`.

Verdigris is the blue-green patina copper takes on when it is left to the weather — the
colour of an old library roof, a bronze handle, a page that has been kept. It reads as
*archive* rather than *alarm*: this application is where documents and downloads are kept,
not a dashboard that tells you something is on fire. It is also the only hue left on the
suite's colour wheel: ember is warm orange (ranger), cobalt is blue (finance), and verdigris
sits between them without being either.

The suite's rule is one mark and one colour per application; this is the same crystal, and
only the inlay changes. The exact construction and file set are in `assets/logo/BRAND.md`
when the assets are generated; the geometry is copied, not redrawn. A rendered proposal is
in `docs/verdigris-preview.png` (source: `docs/verdigris-preview.html`) — an illustration,
not the generated asset set.

### 17.2 The tokens

Only the accent family differs from the shared palette; `ok`, `warn`, `danger`, `slate`,
the surfaces, borders and text tokens are the suite's tested set.

| Token | Light | Dark | Use |
|---|---|---|---|
| `accent` | `#0F766E` | `#5EEAD4` | nav selection, primary buttons, links, the mark's middle stop |
| `accent_2` | `#115E59` | `#99F6E4` | the primary button's hover |
| `accent_fg` | `#FFFFFF` | `#062B27` | text on an accent fill |
| `accent_bg` | `#ECFDF5` | `#0E2A28` | the selected rail row, a tinted card |
| `accent_border` | `#99F6E4` | `#1E4E49` | a tinted card's border |
| `tool` | `#7C3AED` | `#C4B5FD` | the `[MCP]` tag (new; the suite had no tool colour) |

The inlay gradient is the mark's own: `#5EEAD4` → `#0F766E` → `#0B4F4A`.

### 17.3 Contrast, measured

WCAG 2.1 relative luminance, the pairs this product actually draws:

| Pair | Ratio | Verdict |
|---|---:|---|
| White on verdigris `#0F766E` | 5.47:1 | AA, normal text — the default for a label on an accent button |
| Verdigris on paper `#F7F8FA` | 5.15:1 | AA, normal text — body links and the active nav label |
| Verdigris on its tint `#ECFDF5` | 5.20:1 | AA, normal text |
| Verdigris on ink `#0B0D10` | 3.55:1 | non-text only — the inlay against the tile |
| White on deep `#0B4F4A` | 9.41:1 | AAA, normal text |
| Highlight `#5EEAD4` on ink | 13.15:1 | AAA, normal text |
| Highlight on the dark page `#0B1220` | 12.66:1 | AAA — the dark-mode accent |
| `#062B27` on highlight | 10.27:1 | AAA — text on a dark-mode accent fill |
| Highlight on dark tint `#0E2A28` | 10.28:1 | AAA |
| White on hover `#115E59` | 7.58:1 | AAA |

This is deliberately the same shape as finance's cobalt: white is the label colour on the
light accent (5.47:1), ink is not (3.55:1), so a small label on verdigris is white and
never ink. A 13 px ink label on verdigris would fail, exactly as it would on cobalt.

### 17.4 Why not the obvious alternatives

- **Gold/amber** — it is ranger's ember's neighbour and the `warn` semantic; the mark would
  read as a warning.
- **Cobalt/indigo** — it is finance's colour; the suite would have two blue applications.
- **Plum/magenta** — distinct, but it reads as a creative tool, not an archive, and it
  collides with the `danger`/`tool` violet family.
- **Green** — it collides with the `ok` semantic at status-pill size.

Verdigris is close enough to green to feel calm and far enough to stay a navigation colour.
The rule that keeps it unambiguous: **the accent is identity and navigation, never
status.** Status is only `ok` / `warn` / `danger` / `slate`, with a word beside the colour,
so a teal button and a green "ready" pill are never asked to mean the same thing.

If the suite ever wants maximum separation from the `ok` green, the alternate is
**Plum `#7E22CE`** (`#E9D5FF` highlight, `#581C87` deep; white on it 6.98:1). It is a weaker
fit for "documents", which is why it is the alternate and not the proposal.

### 17.5 Where the colour lands

1. `crates/ui/src/theme.rs`: the six tokens above, with the same contrast tests.
2. `assets/logo/`: `vn-personal.svg`, `-white.svg`, `-app.svg`, the nine PNG sizes, the two
   64×64 `.rgba` files, `contact-sheet.png`, `MANIFEST.toml`, `BRAND.md`.
3. `crates/ui/src/brand.rs`: `TILE` from `vn-personal-app.rgba`; the window icon in
   `apps/vn-personal/src/main.rs` uses the same constant.
4. The tray uses the bare white mark (`vn-personal-white.rgba`), because a status area
   wants a glyph at 16–24 px, not a tile.
5. `cargo xtask logo` regenerates every size from the SVG with `resvg` (pure Rust, dev
   dependency only), writes the unmultiplied RGBA and recomputes `MANIFEST.toml`; CI fails
   if a file and its digest disagree.

The suite keeps one mark and changes one thing: this is the same girdled crystal, in
verdigris.
