# Security

**Last updated:** December 2026 · version 0.1.7

This is the promise vn-personal makes to the person running it, and the things it does not
claim. It describes the code in this repository, not a future release.

## The short version

- One unelevated desktop window, local.
- No `unsafe` in anything this repository writes.
- No C build dependency in the default build.
- No container, no `yt-dlp`, no ffmpeg and no audio library.
- No scripts, no shell and no CLI — no subcommands, no TUI. The binary reads four startup
  flags for the window (`--page`, `--theme`, `--version`, `--diagnose`) and nothing else.
  Every action is a Rust module in `vnp-host`; the external programs that remain are `git`
  for a repository clone/pull, the system opener for a file or a link, `pnputil` or `lsusb`
  for the peripheral list, and the Ollama app when you ask for it. The dependency check
  also asks `git`, `ollama` and `winget` for their version.
- The HTTP clients and the GitHub listing share one TLS stack: `rustls` with the pure-Rust
  RustCrypto provider, to the address you chose. The suite's `vn-net` client — compiled for
  its bounded port scan and for the clients that will replace this application's own — is
  built with the same provider, so the tree still has one stack and no `ring`. The only
  other sockets are Ollama on this machine, the internet check's resolver lookup and TCP
  handshakes, and the port scan you start.
- The window opens no listening port.
- No account, no telemetry, no update ping, no elevation.

## The surface

| Surface | What it can do | What it cannot |
|---|---|---|
| The window | read `library/` and the Desktop, write its own data and the PDFs it converts, write the files it downloads, call Ollama on loopback, resolve a name, probe a public endpoint, scan a TCP port | write a library PDF, run elevated, open a port |
| The reader | read a PDF's text and draw its pages | change the file, follow a link inside it, or run JavaScript |
| The converter | read Markdown and images, write a PDF | run pandoc, TeX, or a process |
| The downloader | fetch one URL you choose, follow up to five redirects to public addresses, write the result to the Desktop | reach a loopback, private, link-local or reserved address; run a site's JavaScript; decrypt DRM; transcode |

## No `unsafe`

`unsafe_code = "forbid"` is in the workspace lint table. `cargo xtask ci` also scans every
`.rs` file under `crates/`, `apps/` and `xtask/` for `unsafe {`, `unsafe fn` and
`unsafe impl`, so the lint cannot be undone by an attribute.

OS access goes through safe wrappers: `vn-sys` (over `sysinfo`) for the machine,
`command-group` for process groups and job objects, `fs4` for the window's advisory lock,
`eframe`/`egui` for the window. There is no hand-written FFI.

## No C dependency

The default build has no C or C++ build dependency. `cargo xtask ci` walks the build graph
on every supported target and fails if a C binding (`libsqlite3-sys`, `openssl-sys`,
`ring`, `aws-lc-sys`, …) is compiled. The one deliberate absence is the Zotero SQLite
reader: it is a pure-Rust reader in the plan, not a `rusqlite` dependency.

The document engine is pure Rust: `vn-pdf` reads text, `hayro` rasterises pages, and the
suite's `vn-doc` lays the document out and writes the PDF from a typed document — no HTML,
no CSS and no system font. The downloader's format work is `vn-media`; its socket remains
`vnp-host::media`, so the address policy is this application's. The TLS stack is `rustls`
with `rustls-rustcrypto`, the provider maintained by RustCrypto; the C-backed `ring` and
`aws-lc-rs` providers are not compiled into the binary, and since suite 0.4.2 `vn-net`'s
`ureq` client is built with the same provider rather than `ring`.

That provider is a pre-release (`0.1.0-pre.0`) and its authors say it is not yet for
production. It implements the common TLS 1.2/1.3 suites (AES-GCM and ChaCha20-Poly1305)
and covers most sites; a server that negotiates a suite it does not implement fails with a
sentence rather than falling back to a C provider. This is the honest cost of "no C": a
mature pure-Rust TLS stack with a broader audit history does not exist yet.

The typefaces (Inter, JetBrains Mono) are data files under the SIL OFL 1.1; see
`assets/fonts/` and `THIRD-PARTY-NOTICES.md`.

## Network

- **Ollama:** plain HTTP/1.1 over `std::net::TcpStream` to `http://127.0.0.1:11434` by
  default. `https://` is refused with a sentence. A non-loopback host is refused unless
  `ollama.allow_remote = true` is set, and the AI page says so.
- **Downloads and the GitHub listing:** the URL is fetched directly. The host is resolved
  once, every returned address is checked, the connection goes to the validated address, and
  each redirect is checked again. Only `http` and `https` are accepted. There is no proxy,
  no cookie jar, no third-party service and no telemetry.
- **Internet check:** the system resolver for two well-known names, and a TCP handshake to
  `1.1.1.1:443`, `8.8.8.8:53` and `1.1.1.1:53`, each with a 1.5 s timeout. It sends no
  payload and uses no ICMP — a ping would need a raw socket, which this application does not
  take. The addresses the interfaces hold and the traffic counters behind them are read from
  the machine, not from the network.
- **Port scan:** a TCP connect to each chosen port, with a 300–400 ms timeout and bounded
  threads. It is not a stealth scan and does not send a payload.
- **No other socket.** The window opens no listening port. There is no MCP server, no
  update check and no crash reporter.

## The document tools

- **Reader.** `vnp-core::state` receives page text and sizes from `vn-pdf`, which enforces
  file, object, inflated-byte, page and text budgets while reading. `hayro` draws one page
  at a time in the worker; the UI uploads the pixels and drops them with the page. The path
  is resolved against `library/` and anything that leaves it is refused.
- **Converter.** `vn-doc` parses the Markdown into a typed document, lays it out and writes
  the PDF through a sibling temporary file and a rename; `vnp-host` owns only the file work.
  No shell, no TeX, no pandoc, no HTML and no system font.
- **Downloader.** The extraction is Rust: the page's media tags, the HLS playlist, the sizing
  rules and the caps are `vn-media`'s, and the bytes go to a part file that is renamed when
  complete. The socket and the address policy stay in `vnp-host::media`. A page that needs
  JavaScript, a signature or DRM is reported, not guessed.
- **Port scan.** `vn_net::scan` opens a TCP connection to each port itself; a subnet sweep
  keeps to the common ports and a single host gets every port, with a fixed worker count and
  a cancel checked before each connect. RustScan is no longer a dependency.
- **Tarefas.** Dependency probes, peripherals and Ollama are native tasks. There is no
  script catalogue, no `scripts/` folder and no way for a page to name a path or a shell
  string.

## What is deliberately not protected

- A process running as your user can read your sessions and your library. This is a
  personal application, not a sandbox.
- A downloaded file is a file you chose to open. The downloader removes the container that
  used to isolate `yt-dlp`; it does not run a sandbox.
- The site you download from sees your address. "Local" means no third party in the middle,
  not anonymity.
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
