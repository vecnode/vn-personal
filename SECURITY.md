# Security

**Last updated:** December 2026 · version 0.1.3

This is the promise vn-personal makes to the person running it, and the things it does not
claim. It describes the code in this repository, not a future release.

## The short version

- One unelevated desktop window and one CLI, both local.
- No `unsafe` in anything this repository writes.
- No C build dependency in the default build.
- The only HTTP is plain `http://` to Ollama on this machine; the only listening socket is
  the MCP server on `127.0.0.1`.
- Every Docker port is published on `127.0.0.1`; locally built images run without
  capabilities and without new privileges.
- `vn run` accepts a name from a fixed list, never a path or a shell string.
- No account, no telemetry, no update ping, no elevation.

## The surface

| Surface | What it can do | What it cannot |
|---|---|---|
| The window | read the library, the Desktop and its own data; start/stop Docker containers; call Ollama on loopback | write a PDF, change a file in `library/`, run elevated |
| `vn` CLI | the same operations, printed to a terminal | anything the window cannot do |
| `vn run <name>` | execute one allow-listed script under `scripts/` or `dotfiles/` | accept a path, a shell string or a name outside the list |
| Docker apps | serve a local port | reach the internet except what the app itself does (the downloader fetches the URL you give it; the translator downloads its models on first run) |
| Ollama chat | send your message and the conversation history to the configured endpoint | send it anywhere else; there is no other HTTP client |
| MCP | expose twelve tools; five need approval | act while no window can approve them |

## No `unsafe`

`unsafe_code = "forbid"` is in the workspace lint table. `cargo xtask ci` also scans every
`.rs` file under `crates/` and `apps/` for `unsafe {`, `unsafe fn` and `unsafe impl`, so
the lint cannot be undone by an attribute.

OS access goes through safe wrappers: `sysinfo` for the machine, `command-group` for
process groups and job objects, `fs4` for the window's advisory lock, `eframe`/`egui` for
the window. There is no hand-written FFI.

## No C dependency

The default build has no C or C++ build dependency. `cargo xtask ci` fails if a C binding
(`libsqlite3-sys`, `openssl-sys`, `ring`, …) or a TLS/HTTP client crate (`reqwest`,
`rustls`, `curl-sys`, …) enters `Cargo.lock`. The one deliberate absence is the Zotero
SQLite reader: it is a pure-Rust reader in the plan, not a `rusqlite` dependency.

The typefaces (Inter, JetBrains Mono) are data files under the SIL OFL 1.1; see
`assets/fonts/` and `THIRD-PARTY-NOTICES.md`.

## Network

- **Ollama:** plain HTTP/1.1 over `std::net::TcpStream` to `http://127.0.0.1:11434` by
  default. `https://` is refused with a sentence. A non-loopback host is refused unless
  `ollama.allow_remote = true` is set, and the AI page says so.
- **MCP:** loopback only, `127.0.0.1:7332` by default. The server is not in 0.1.3; the
  contract is.
- **No other socket.** There is no HTTP client for the internet, no telemetry, no update
  check, no crash reporter.
- **Docker:** the CLI talks to the daemon through Docker's own local interface, as your
  user. This application does not open that socket itself.

## Docker posture

Every plan in `crates/core/src/apps.rs` publishes `127.0.0.1:<host>:<container>`. Locally
built images run with:

```
--cap-drop ALL
--security-opt no-new-privileges
--pids-limit 512
```

and, on Linux, `--user $(id -u):$(id -g)` for the apps that bind-mount your folders, so
files the container writes stay yours. Pulled vendor images (`bentopdf`, `translator`)
keep their upstream entrypoint, because it legitimately needs caps; they publish loopback
only.

The media downloader is the one app that fetches arbitrary URLs. Its container is
non-root, drops capabilities, rejects non-http(s) URLs and hosts that resolve to
loopback/private/link-local, runs `yt-dlp` with `--ignore-config --restrict-filenames
--max-filesize`, and re-validates every connection through an in-container egress proxy at
connect time (see `docker/media-downloader/app.py`). That is defence in depth, not a
guarantee: a file you download is still a file you chose to open.

## Scripts

`vn run <name>` maps a name through a static allow-list to a fixed relative path under
`scripts/` or `dotfiles/`. It never executes a path a user typed, never interpolates a
string into a shell, and rejects UNC paths when translating to WSL. `.bat` runs through
`cmd /C` on Windows; `.sh` runs through `bash` on Unix and `wsl bash` on Windows.

The scripts themselves are ordinary system administration: some install packages, remove
packages or change settings. They prompt for their own elevation. **The window never
elevates and never runs a script silently**: a script that changes the machine opens a
dialog that names it and asks for `yes`.

## Files

- The application writes only under `<data_local_dir>/vn`: sessions, the log, the window
  lock. A write is a temporary file in the same directory, `sync_all`, rename, directory
  sync.
- `library/` and the Desktop are read-only to the window. Opening a PDF hands it to the
  system's reader.
- `config.toml` is created with 0600 and its folder with 0700 on Unix; an existing file is
  never overwritten by a launch.
- The Zotero database is read through a snapshot copy; the writer, when it lands, will be
  merge-only and atomic.

## What is deliberately not protected

- A process running as your user can read your sessions and your library. This is a
  personal application, not a sandbox.
- The loopback ports are reachable by any local process, as every loopback service is.
- Docker itself is outside this application's threat model; its daemon is root-equivalent
  on many installs.
- A local model can be wrong. The chat shows tool results so you can see what it based an
  answer on; it does not certify the answer.

## Reporting

Open a private security advisory on the repository, or email the address in the commit
metadata. Please do not open a public issue for a vulnerability. Include the version, the
platform, and the smallest reproduction you can.

## Verifying the claims

```bash
cargo xtask ci          # fmt, clippy -D warnings, tests, unsafe/layer/dependency/logo audits
cargo tree -e normal    # what the binary links
```

The audit output names the number of crates and the absence of C bindings. If a claim in
this file stops being true, the build or the review should fail in the same commit.
