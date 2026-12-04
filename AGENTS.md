# AGENTS.md — vn-personal

Guidance for contributors and AI agents. This is the single source of truth for both
toolchains.

## What this is

vn-personal is the fourth application in the vecnode/vn suite, and the successor of the
`vncli` CLI. It is a **pure-Rust, local-first desktop window** for the things a working
machine accumulates: the PDFs in `library/`, the files a downloader leaves on the Desktop,
the Docker containers that serve them, the local Ollama, and the scripts that keep the
machine in order.

It is also the `vn` command line, built from the same engine:

```bash
vn app open library
vn docker ps
vn sys info
vn sys deps
vn ai chat "what is running?"
vn gui
```

There is no account, no telemetry, no cloud and no JavaScript build step.

## Layout

```
Cargo.toml                 workspace; default-members = ["apps/vn-personal"]
crates/
  core/                    vnp-core   pure: no I/O, no clock, no fs, no socket, no thread
  host/                    vnp-host   the only crate that touches the machine
  ui/                      vnp-ui     egui: World in, Action out; no I/O
apps/
  vn-personal/             the window: eframe shell, worker, tray, instance lock
  vn/                      the CLI: clap grammar, direct execution
xtask/                     cargo xtask ci | fmt-fix | lint | test | audit
assets/
  logo/                    the crystal in verdigris, BRAND.md, MANIFEST.toml
  fonts/                   Inter and JetBrains Mono (OFL)
  screenshots/             reference captures for the release notes and docs
docs/                      ARCHITECTURE, UI, MCP-FUNCTIONS, PORT-PLAN
scripts/                   the OS task scripts (unchanged from the CLI era)
dotfiles/                  the two matched dotfile setups
docker/                    library-portal, media-downloader, media-processor
```

**Layering is a rule, not a suggestion.**

- `vnp-core` depends on nothing in the workspace and has no filesystem, process, socket or
  thread. "Now" is a parameter. Every decision is a pure function with a test beside it.
- `vnp-host` may use `vnp-core`. It is the only crate that reads the machine or writes to
  it.
- `vnp-ui` may use `vnp-core`. It must not do I/O, read a config file, spawn a process or
  build a command line. It draws a `World` and returns `Action`s.
- Only `apps/vn-personal` and `apps/vn` know about all three.

`cargo xtask ci` enforces the first, third and fifth of these by scanning the sources.

## Build, run, check

```bash
cargo run --release                    # build and open the window
cargo build --release                  # build the window -> target/release/vn-personal
cargo build --release -p vn            # build the CLI    -> target/release/vn

cargo xtask ci                         # exactly what CI runs
cargo xtask fmt-fix                    # apply formatting
cargo xtask lint                       # clippy over the workspace, warnings denied
cargo xtask test                       # unit, binary and integration tests
cargo xtask audit                      # unsafe, layer, dependency and logo audits
```

The window is the default workspace member, so `cargo run` opens it. The CLI is named with
`-p vn`. `cargo xtask ci` runs `cargo fmt --check`, `clippy -D warnings`, the tests, and
four audits:

1. **unsafe** — no `unsafe {`, `unsafe fn` or `unsafe impl` in `crates/` or `apps/`.
2. **layers** — `core` and `ui` contain no `std::fs`, `std::process`, `std::net`,
   `std::thread`.
3. **dependencies** — no C binding and no TLS/HTTP client crate in `Cargo.lock`.
4. **logo** — every file in `assets/logo/` matches its digest in `MANIFEST.toml`.

CI runs once per change, on the pull request to `main`; `dev` and other branches run
nothing. See `.github/workflows/ci.yml`.

## Golden rules

### Never crash

A missing Docker daemon, a stopped Ollama, a malformed `portal.json`, a container that
exits between the list and the inspect, or a full disk must produce an outcome a person can
act on — never a panic.

- Non-test code never panics. No `unwrap()`, `expect()`, `panic!`, `unreachable!`,
  `todo!` or `unimplemented!`; the workspace lints deny all of them.
- Test builds stand those lints down at crate level.
- **No `unsafe`.** `unsafe_code = "forbid"` is in the workspace lint table.
- A panic in a worker must not leave a page saying "a perguntar…" for ever; the channel
  closes with an outcome the window can draw.

### Never lie

- A page with no data says so. Zeros that look like figures are a bug.
- "Docker is not installed" is a state with a next action, not an empty table.
- The Zotero writer and the MCP server are not in 0.1.3; the pages say that rather than
  offering a button that does nothing.
- If a documented promise stops being true, the documentation changes in the same commit.

### Never phone home

- No HTTP client to the internet. The only HTTP is plain `http://` to the Ollama endpoint
  on this machine, and the MCP server on `127.0.0.1`.
- `xtask` fails the build if `reqwest`, `rustls`, `ring` or a similar crate enters
  `Cargo.lock`.
- No telemetry, no update ping, no account.

### Never elevate

The window runs unelevated. `docker` runs as the signed-in user; the task scripts prompt
for whatever they need themselves. There is no service, driver or persistent privileged
helper.

## The pages

Fourteen, in four rail groups:

| Group | Pages |
|---|---|
| Geral | Resumo, Atividade |
| Aplicações | Aplicações, Docker, Documentos, Transferências |
| Ferramentas | IA, Bibliografia, Rede, Sistema, Tarefas |
| Apoio | MCP, Definições, Sobre |

Every page returns `Vec<Action>`; `apps/vn-personal/src/worker.rs` executes them. A page
never writes, never spawns and never knows a docker flag.

**A new page:** an arm in `Page` (`crates/ui/src/action.rs`), a branch in `pages::show`,
the page function in one of the four page modules, and a capture in `assets/screenshots/`
when the change should be shown in the release notes. If it needs a fact the world does not
carry, the fact belongs in `World` and in the worker's reduction, not in the page.

**A new application:** one arm in `AppId`, one in `plan()`, one in `AppId::ALL`. The plan
carries image, build, lifecycle, hardening, ports, mounts, readiness and URL. `run_args`
applies the security posture; no page sees it.

**A new task script:** drop the file in `scripts/` (and its pair in the other OS folder),
add a `ScriptSpec` to `SCRIPTS`, a `Task` to `TASKS`, and a test that the task names a
script. `vn run <name>` and the Tarefas page both pick it up.

**A new native task:** a `NativeTask` arm, a `native_task` row in `TASKS`, and a case in
the worker. The module that does the work lives in `vnp-core` for the data and the parsing
and in `vnp-host` for the machine; the page shows "nativo" instead of a script path.

## Docker posture

Every plan publishes its ports on `127.0.0.1`. Locally built images run with
`--cap-drop ALL`, `--security-opt no-new-privileges` and a pid limit; on Linux the plans
that bind-mount user folders also pass `--user $(uid):$(gid)`. Pulled vendor images keep
their upstream entrypoint. Do not bypass `run_args`.

Readiness is an HTTP `GET /`, not a TCP connect: Docker Desktop's port proxy accepts a
connection for a dead process. A container that exits during startup returns its last 15
log lines, not a timeout.

## The MCP contract

Twelve tools, listed in `crates/core/src/mcp.rs` and documented in
`docs/MCP-FUNCTIONS.md`. Five need approval: `stop_app`, `restart_app`,
`docker_stop_all`, `docker_remove_containers`, `docker_remove_images`. Headless callers
are denied automatically.

The server itself is the next engine release. Do not add a tool without adding the row and
the approval test; the count on the MCP page and the schema an external client sees must
agree.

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
- Commit on `dev`; open one pull request to `main` when the change is ready. Do not commit
  `target/`.

## Where the tricky parts are

| Concern | File | Why it is subtle |
|---|---|---|
| App plans | `crates/core/src/apps.rs` | The security posture and the mount paths are the whole feature; one wrong flag is a container with the host's files and no capability drop. |
| Readiness | `crates/host/src/apps.rs` | A TCP connect succeeds through Docker Desktop's proxy even when the process is dead. |
| The runner | `crates/host/src/runner.rs` | A cancel must kill the group, not the child; the reader threads must end, and the outcome must be `Cancelled`, not `Failed`. |
| Ollama | `crates/host/src/ollama.rs` | Chunked bodies, NDJSON, no TLS, a read timeout longer than a slow model's first token. |
| Script paths | `crates/host/src/scripts.rs` | `.bat` via `cmd`, `.sh` via `wsl bash` on Windows, UNC refusal, no user string in a command line. |
| The window | `crates/ui/src/app.rs` | Panels are built from the root `Ui`; a `with_layout` inside a scroll area can consume the page's height if it is not constrained. |
| The mark | `crates/ui/src/brand.rs` | The geometry is shared with three other applications; the icon is rasterised from it, not shipped as a bitmap. |
