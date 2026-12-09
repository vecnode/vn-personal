# Transfers

**Status: the inspector, the destination card, the refusal card and the origin column are
implemented.** The page is [`mockups/transferencias.html`](mockups/transferencias.html)
([still](mockups/transferencias.png)); the plan is
[`mockups/transferencias-plano.html`](mockups/transferencias-plano.html)
([still](mockups/transferencias-plano.png)). This file is the specification the page was
built from and the record of what the downloader already guarantees.

## What the page gains

Four things, and the first is the one that answers «see what is in the link».

| | Today | In the mockup |
|---|---|---|
| the link | one field and a button | the same field, plus **Analisar** |
| what is in it | nothing | a card: container, codecs, size, duration, tracks, host |
| where it goes | a caption after the fact | a card: folder, name, «abrir no fim» |
| what it refuses | one sentence under the field | a card: six rules, and the budget |
| the history | name, type, size, date | the same, plus **Origem** — the host it came from |

The **Origem** column is small and worth stating: a file called `aula-07.m3u8.mp4` on the Desktop
does not say where it came from, and the downloader is the only thing that knew.

## The inspector

The downloader already opens a URL, follows redirects, reads a page for a `<video>`, and reads an
HLS playlist. The inspector is the same machinery asked a different question: **what is in this
link, before I spend 200 MB on it.**

### What it reads

- **A `Range` of 64 KiB**, not the file. `open_with_headers` already takes headers and
  `read_limited` already caps a body; the probe passes `Range: bytes=0-65535` and stops at the
  cap. A server that ignores `Range` answers `200` with the whole body — the reader still stops
  at 64 KiB and drops the connection, so the request is bounded either way.
- **The atom walk**, for ISO-BMFF (`ftyp`, `moov`, `mvhd`, `trak`/`mdia`/`minf`/`stbl`). Each box
  header is 8 bytes: a size and a four-character type, which is enough to say where the next box
  starts. A `moov` at the end of the file — the normal case for anything not written with
  faststart — is reached by jumping over `mdat` **using its declared size**, one small request
  per box, never by downloading it. A box that claims to be larger than the file is refused
  before it is read.
- **An HLS master playlist**, for its variants: bandwidth, resolution, codecs. Today the
  downloader silently takes the highest bandwidth (`max_by_key`); the inspector shows the list
  and lets the person pick.

### What it cannot know, and must say so

- **A size with no `Content-Length`** (chunked, or HLS): the card shows `—`, not a guess.
  A made-up figure that looks like a measurement is the failure mode this project's rules name.
- **A duration in a fragmented MP4** with no `mehd`: the `moov` of a live-style stream carries no
  total. The card says `—` and the reason, rather than reading every fragment to answer.
- **A page that builds its video in JavaScript**: there is no `<video>` to find. Today that is
  `the page names no media file`; the card should say *why* — no element, a script player, or DRM
  — because those are three different next actions for the person.
- **DRM**: an encrypted sample entry (`encv`, `enca`) is visible in `stsd` and is a refusal, not
  a warning. The downloader refuses an encrypted HLS playlist today; the inspector extends that
  to the file.

## Security

### What holds today

Every line below is in `crates/host/src/media.rs` and is a test beside it.

| Rule | Where | Why it matters |
|---|---|---|
| Only `http` and `https` | `download`, `get_text` | no `file://`, `ftp://` or `data:` reaches a socket |
| Only public addresses | `request` → `to_socket_addrs().filter(is_public)` | no loopback, LAN or reserved range, even when DNS says so |
| Connected by validated address | `request` | a second DNS answer cannot swap the host between the check and the connect |
| Every redirect re-checked | `open_with_headers` → `request` per hop | a redirect is a new host; it goes through the scheme and address rules again |
| A cap on every body | `MAX_DOCUMENT_BYTES` 4 MiB, `MAX_MEDIA_BYTES` 4 GiB, `MAX_SEGMENT_BYTES` 256 MiB | a server cannot fill the disk by answering `Content-Length: none` |
| `.part` then rename | `save_stream` | a stopped download is not a file with a final name |
| A name cannot escape | `sanitize`, `collision_safe` | no separators, no `..`, and an existing name gets a suffix instead of being replaced |
| Nothing is executed | there is no interpreter, no archive and no `Command` | the downloader writes bytes; it never runs them |
| One TLS stack | `tls_config` — rustls + `rustls-rustcrypto` | no C in the graph, and no second opinion about a certificate |

### Two gaps this revision should close

Both are real and neither is theoretical:

1. **The concatenated HLS stream has no total cap.** Each segment is capped at 256 MiB, but
   `download_hls_body` sums them with no ceiling, so a playlist with a thousand segments exceeds
   `MAX_MEDIA_BYTES` without ever passing a check. It needs the same running total `save_stream`
   keeps.
2. **HLS writes straight to the final name.** `save_stream` writes `.part` and renames; the HLS
   path creates the final path and removes it on a cancel — but an error returns through `?` and
   leaves the truncated file behind. A kill between the create and the remove does the same. Both
   paths should share one writer.

### The probe is not a loophole

The inspector is the same `open`/`request` path, so it inherits every rule above. Two additions:

- **A cap on requests.** A box walk reads one header at a time; a server that answers with
  64 KiB of valid-looking boxes could ask for many. The probe reads at most **12 requests**, then
  reports what it has.
- **Cancellable like any job.** The probe is a `NativeTask` job with the same `AtomicBool`, so a
  cancel ends it and the card says *cancelado* — not «a analisar…» for ever.

## The ladder

| | What it gives | Cost |
|---|---|---|
| **T0 — today** | the whole file | done |
| **T1 — read the container** | the inspector card; codecs, size, duration, tracks, variants | one module, ~600 lines, no new dependency |
| **T2 — split the tracks** | `.m4a` (AAC samples copied, no re-encode), `.vtt` subtitles, an elementary video stream | T1's walker plus the sample table and an `.m4a` writer; still no decoder |
| **T3 — frames** | a picture at a time | a video decoder — a subsystem, not a button |

T3 is the part of the request that cannot be answered with a small change, and the page must not
pretend otherwise. A frame is a decoded pixel; for H.264 that is a full decoder, with its own
memory-safety and CPU budget, and the alternatives are worse than saying no:

- only streams that are already images (`MJPEG`) — narrow, but honest;
- hand the file to the system player — a process outside the window, which is what this
  application is not;
- do nothing, and say so on the page.

Audio is different. An AAC track is a table of frames that can be copied into an `.m4a` without
being understood. That is T2 and it is worth doing: it is the one part of «frames and audio» that
costs no decoder.

## The budget

The rule is not «few dependencies» as a number — it is *no C, one TLS stack, nothing that runs
outside the window*.

- **Adding T1 and T2 adds no crate.** `url`, `rustls` and the in-house HTML/HLS readers are
  already in the graph; an atom walker is `Read` and arithmetic.
- **The alternative is two binaries.** yt-dlp and ffmpeg are ~120 MB on disk, run as child
  processes with their own network stack, and bring thousands of extractors nobody here
  reviewed. That is a different product, and `xtask audit` exists to keep it out.

## Where the code changes

The layering is the same as every other document tool: the data and the parsing in `vnp-core`,
the machine in `vnp-host`, the page returns an `Action` and the worker runs it as a job.

| Piece | Crate / file |
|---|---|
| `ProbeReport { kind, container, tracks, size, duration, variants, warnings }` | `vnp-core`, a new `probe` module beside `downloads.rs` |
| the `Range` request, the atom walk, the HLS variant list | `vnp-host`, `media.rs` or a `media/probe.rs` beside it |
| `Action::ProbeMedia(url)` and its worker case | `vnp-ui/src/action.rs`, `apps/vn-personal/src/worker.rs` |
| `World.download.probe: Load<ProbeReport>` | `vnp-ui/src/world.rs` |
| the card and the three chips | `vnp-ui/src/pages/apps.rs`, `download_form` |

`Load<T>` already carries `Unknown | Loading | Failed | Ready`, which is exactly the four states
the card needs — including the one this page is most likely to show, «não sei o tamanho».

## Tests

1. `ftyp`+`moov` at the front: the report names the codecs, the duration and the tracks.
2. `moov` at the end: the walker finds it without reading the `mdat`, and the test asserts the
   number of bytes it asked for, not only the answer.
3. a box that declares 40 GiB: refused, with a message — not an allocation.
4. a truncated `moov`: `Err`, not a panic, and the card gets a sentence.
5. an encrypted `stsd` (`encv`): reported as DRM, and the download button refuses.
6. a master playlist with three variants: three rows, and the pick reaches the download.
7. no `Content-Length`: the size is `None` and the card shows `—`. This is the test that keeps the
   page from inventing a figure.
8. the probe is capped at 12 requests against a server that answers with headers for ever.
9. cancel mid-probe ends in `Cancelled` and the card says so.

## What this does not do

- It does not add a decoder, and therefore no frames (T3).
- It does not transcode. An `.m4a` out of T2 is the original AAC samples; converting them would
  choose a bitrate and a quality on someone's behalf.
- It does not use the page's cookies or a login. A link that needs a session is refused, and the
  card says which of the three refusals it was.
- It does not change the download path. The probe is read-only; T2 adds a second output, not a
  second downloader.
