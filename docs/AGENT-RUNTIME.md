# The agent runtime

**Status:** review and proposal, 2026-12-09. Only the Markdown rendering in §2 is
implemented. The rest is a design the next change can follow, not a description of what the
window does today.

## 0. The short answer

The window is a **transcript**, not an agent. `apps/vn-personal/src/worker.rs` sends one
`POST /api/chat` with `model`, `messages` and `stream`, draws what comes back, appends the
turn and ends the job. No `tools` array is sent, and no second request is made.

A tool-capable model that decides to use a tool therefore has only the text channel. It
either answers from memory (often wrongly) or writes the call as a fenced block, as the
Qwen model did. The turn ends because **the client ended it**, not because the model was
finished with the task. The model is not stopping; the harness is missing.

Rig (MIT) is the strongest general-purpose Rust harness in December 2026, but its default
stack is the opposite of this repository's rules: reqwest, tokio, a 108k-line core and MSRV
1.97.1. The recommended path is a small `vnp-agent` on the socket and `Stop` the app already
has, with rig and DeepSeek Harness as reference designs. §5 gives the three doors and why
this one is first.

## 1. What the window does today

| Piece | File | What it does |
|---|---|---|
| The conversation | `crates/chat/src/lib.rs` | Turns, the turn being written, and the token count. One function moves the state: `Chat::apply(Delta)`. |
| The transport | `crates/host/src/ollama.rs` | A hand-written HTTP/1.1 POST to `/api/chat`, NDJSON read line by line, `Stop` closes the socket. |
| The turn | `apps/vn-personal/src/worker.rs` | Builds the history, calls `chat_stream`, forwards `ChatDelta`, appends one `ChatTurn`. |
| The page | `crates/ui/src/pages/ollama.rs` | Draws turns, thinking and tool rows; returns `Action`s. |

Two facts follow from that table, and they are the whole of the bug:

1. The request body in `chat_stream` is
   `{"model": …, "messages": …, "stream": true}`. There is no `tools` key.
2. `chat` calls `chat_stream` once and returns. Nothing observes `ChatDelta::Tool` except to
   record the line for display.

So the app can draw a tool call but cannot run one, and cannot send a result back. The page's
own welcome text says the model answers "a partir das ferramentas desta janela — os
processos, o disco, o registo". That sentence is not true yet.

## 2. What changed: the answer is Markdown now

`crates/chat/src/markdown.rs` parses an answer into blocks — paragraphs, headings, fenced
code, quotes, nested lists, GFM tables, rules — and carries the inline styles (strong,
emphasis, strikethrough, inline code, links). `crates/ui/src/markdown.rs` draws them: code
gets a framed block, a language label and a copy button; inline code gets the monospaced
face and a tint; links are underlined in the accent; tables are a real grid.

Two details matter for a streaming answer:

- An **unclosed fence** is a code block that runs to the end of the input. That is
  CommonMark's rule and it is exactly what a half-written answer needs: the person sees the
  code block forming, not three backticks and a wall of text.
- The parser never fails. A model that emits something that is not Markdown gets one
  paragraph, which is more useful than an error state.

Raw HTML is shown as source in a code block, never interpreted. An answer is not a program.

The cost is a parse of every finished turn on every frame. At the sizes a conversation
reaches (a few kilobytes per answer) that is tens of microseconds per turn; if it ever
matters, the cache key is the turn's text and belongs in `Window`, not in `Chat`.

## 3. Why the model stops

### 3.1 The protocol

Ollama's `/api/chat` is stateless. A tool call is a **message**, not an action:

```text
POST /api/chat  { model, messages, tools: [ … ], stream: true }
  ← message.tool_calls: [{ function: { name, arguments } }], message.content: ""
  → run the function yourself
POST /api/chat  { model, messages: [ … , assistant{ tool_calls }, tool{ tool_name, content } ], tools, stream: true }
  ← the model's answer, now grounded in the result
```

The daemon does not execute anything. It cannot: it is a model server, not a sandbox. The
loop is the client's job, and it is the only thing that distinguishes an agent from a chat
box.

### 3.2 The experiment, on this machine

Measured on 2026-12-09 with Ollama 0.40.16 and the installed
`lukey03/Qwen3.5-9B-abliterated:latest` (Q4_K_M, 9.0 B, 262k context). `/api/show` reports
the capabilities `completion`, `tools` and `thinking` — the model *can* call tools.

| Request | Result |
|---|---|
| No `tools`, "Search GitHub for Rust malware development resources", `think: false` | A confident list of repositories, no tool call. Several are invented. `done_reason: length` at the token cap. |
| Same prompt, with one tool declared (`mcp-github-search(query, depth)`) | `message.content: ""`, `message.tool_calls: [{ function: { name: "mcp-github-search", arguments: { query: "rust malware" } } }]`, `done_reason: stop`. |
| The call above, plus a `role: "tool"` message with a result and `tool_name` | The model answered from the result and continued. |

Two conclusions, both load-bearing:

1. **The model is not confused.** Given a schema it emits the native wire shape. Given no
   schema it improvises — a fenced `shell` block is one of the improvisations, because the
   model has seen agent transcripts where that is how a tool request looks.
2. **A fenced pseudo-call is not a tool call.** It is text. No parser can turn it into a
   safe action without a declared registry, an approval policy and a result format. The
   honest response to it is "this window did not offer that tool", not a regex.

The user's transcript is the middle row of that table with the improvisation: a model that
wants to search, no declared tools, and a harness that ends the turn.

### 3.3 The `done_reason` the page ignores

`parse_counts` reads `prompt_eval_count` and `eval_count`, but nothing reads `done_reason`.
`length` means the answer was **cut** — by `num_predict` or the context window. A cut answer
is not a finished answer, and a page that draws it as one is lying. The loop should treat
`length` as a step failure with a next action (raise the cap, compact, or ask), not as a
completed turn.

## 4. The reference: how DeepSeek Harness is built

DSH is TypeScript and Cordis plugins, not a Rust library; the installed package is
`@deepseek-ai/dsh-agent-loop` 0.2.2-rc.5. It is useful here because its loop is
unusually honest about where state lives.

- **The session log is the source of truth.** Every request is derived from the log
  (`crates/agent-loop/src/agent.ts`, module doc). The model's messages are a projection, not
  a separate array that can drift.
- **A turn contains steps.** A step prepares a request (model, tool set, system prompt),
  streams one assistant attempt, appends the assistant message, and decides:
  no tool calls → the turn is complete; tool calls → execute the batch, append the results,
  next step.
- **Tools are a per-step registration.** `tools.execute({ calls, toolSet, maxParallelToolCalls })`
  returns results and may add context for the next step. The tool set is resolved before the
  step, so a tool cannot appear halfway through a request.
- **Edges are explicit.** `inbox` separates `next-step` (steer) from `next-turn` (follow up);
  `cancel` carries a cause (`user`, `parent`, `hook`, `disposed`); a failed request goes
  through an `agent/request-error` waterfall that may retry or fail; `maxTokens` is an
  option.
- **The extras are plugins.** Compaction, persistence, titles, telemetry, MCP and subagents
  are separate packages. The loop itself is small.

For this window, four of those are essential: the log, the step boundary, the per-step tool
set, and cancellation. The inbox, plugin lifecycle, compaction and subagents are real
engineering for a multi-user server and a coding agent; they are not the first PR.

## 5. The libraries

The criteria are this repository's, not the ecosystem's: pure Rust, no C binding, no
`reqwest`, a synchronous host, one conversation, an offline build, and the declared MSRV
(1.95). A crate that fails one of those is not "bad"; it is a different project's good
choice.

### 5.1 Harness frameworks

| Crate | Version (date) | Licence | What it gives | For this window |
|---|---|---|---|---|
| `rig` / `rig-core` | 0.47.2 (2026-12-02) | MIT | 20+ providers, typed tools, streaming, hooks, memory, MCP; an agent loop in `rig-agent`; a coding agent built on it | **Watch / door A.** Excellent library; default stack is reqwest + tokio + CLI, and `rig-core` alone has no transport of its own |
| `swiftide` | 0.34.1 (2026-12-01) | MIT | Streaming RAG pipelines, agents, typed task graphs, Ollama integration | **No.** Built around ingestion and vector stores; more surface than one conversation |
| `llm` | 1.3.8 (2026-04-19) | MIT | Multi-provider client with an `agent` feature | **No.** General-purpose; reqwest/tokio; less focused than rig |
| `kalosm` | 0.4.0 (2025-02-09) | MIT/Apache-2.0 | Local models and agents | **No.** Last release Feb 2025; local inference brings llama.cpp (C++) |
| `langchain-rust` | 8.0.0 (2026-11-03) | MIT | Chains, agents, tools, vector stores | **No.** A port of a Python shape; the app has one model and one conversation |
| `autoagents` | 0.4.0 (2026-07-08) | MIT/Apache-2.0 | Autonomous agent framework | **No.** Smaller and less proven than rig |
| `graph-flow` | 0.8.1 (2026-10-21) | MIT | Typed multi-agent workflow graphs | **No.** The graph is the easy part here |
| DeepSeek Harness | 0.2.2-rc.5 | MIT (package) | The reference architecture in §4 | **Reference, not a dependency** (TypeScript) |

**Rig, specifically.** It is a genuinely good library: MIT, first-class Ollama
(`providers::ollama`, with `/v1/chat/completions` for the OpenAI wire and
`native_completion` for `/api/chat`, the route that sends `options` such as `num_ctx`),
typed tools with a derive macro, streaming, hooks, memory and MCP. The README is explicit
that it is pre-1.0 and that "releases break APIs"; 70 releases of `rig-core` in two and a
half years is the price of that pace.

The fit problem is structural, not qualitative:

- `rig-http` "holds no transport of its own" — `rig-reqwest` is the bundled one. A provider
  needs a `HttpClientExt` implementation, whose `send` is an async function returning a
  stream of byte chunks. The app's transport is a blocking `TcpStream` and a `BufReader`.
- The `rig` meta-crate's default features are `rig-core/default`, `reqwest`, `agent`,
  `derive`, `rustls`, `cli`. That is the whole coding agent, not a chat helper.
- `rig-core` 0.47.2 declares `rust-version = 1.97.1`. This workspace declares 1.95. The
  installed toolchain is 1.99, so it builds; the declaration would become a lie.
- `xtask`'s dependency audit refuses `reqwest` by name, because the application's promise is
  no C TLS and one RustCrypto provider. Enabling rig's default transport changes that
  promise, not just a lock file.

None of this makes rig the wrong choice. It makes it a **platform decision**.

### 5.2 Model clients

| Crate | Version | Licence | What it gives | For this window |
|---|---|---|---|---|
| `ollama-rs` | 0.3.7 (2026-11-28) | non-standard | Typed Ollama client, streaming | **No.** The app's 300-line client already streams and can *close the socket* to cancel; the crate uses reqwest/tokio and its licence needs a lawyer's eye |
| `async-openai` | 0.43.0 (2026-11-01) | MIT | OpenAI wire | **No.** Only useful through Ollama's `/v1`; reqwest |
| `genai` | 0.8.0-alpha.1 (2026-12-03) | MIT/Apache-2.0 | Multi-provider incl. Ollama | **Watch.** Alpha; reqwest; unnecessary for one local provider |

The app's own client is not an accident. It is the only place that can both stream a turn
and end it by `shutdown(Shutdown::Both)`, which is stronger than a cancellation token: the
daemon stops generating because the connection is gone. Keep it.

### 5.3 Transport, runtime and streaming

| Crate | Version | Licence | What it gives | For this window |
|---|---|---|---|---|
| std `TcpStream` + `BufReader` | — | — | The current transport | **Keep.** One POST, one stream, one socket to close |
| `tokio` | 1.54.1 | MIT | Async runtime | **Only with rig or MCP.** It adds a second concurrency model beside the shell's threads |
| `futures` | 0.3 | MIT/Apache-2.0 | Streams and executors | **Only with rig.** A hand-written NDJSON reader needs neither |
| `hyper` | 1.x | MIT | Low-level HTTP | **No.** The app needs one request, not HTTP/2 or a server |
| `ureq` | 3.6.0 | MIT/Apache-2.0 | Blocking HTTP client | **Watch.** A clean blocking client, but the streaming cancel path is the feature here, and it is already written |
| `reqwest` | 0.13.5 | MIT/Apache-2.0 | The ecosystem default | **Refused by the audit.** Adopting it is a product decision |
| `eventsource-stream` | 0.2.3 (2022-02-17) | MIT/Apache-2.0 | SSE parser | **No.** Ollama's native API is NDJSON; SSE is only for `/v1` |
| `tower` | 0.5.3 | MIT | Timeout/retry/limit middleware | **No.** Useful in an async HTTP stack; one socket does not need it |
| `tokio-util` | 0.7.20 | MIT | `CancellationToken`, codecs | **Only with tokio.** `Stop` already does the job |
| `crossbeam-channel` | 0.5 | MIT/Apache-2.0 | Bounded MPMC channels | **Optional.** `std::sync::mpsc` is enough for one worker; a bounded channel is nicer under load |

The real-time lesson is here: the transport is not the bottleneck. The model's load and
generation are. §7 has the numbers.

### 5.4 Tools, schema and protocol

| Crate | Version | Licence | What it gives | For this window |
|---|---|---|---|---|
| `serde` / `serde_json` | 1.0 | MIT/Apache-2.0 | The wire | **Already in use** |
| `schemars` | 1.2.3 | MIT | Derive a JSON Schema from a Rust argument struct | **Adopt** when the tool registry lands. Pure, small, and it keeps the schema and the struct from drifting |
| `jsonschema` | 0.65.0 | MIT | Validate arguments against the schema | **Later.** For three read-only tools, `serde` deserialisation is the validation |
| `rmcp` | 3.13.0 (2026-12-09) | Apache-2.0 | Official MCP SDK (client and server) | **Later.** The way to attach a GitHub search server; tokio and a protocol layer, so after native tools |

For the first tools, a `serde_json::json!` schema beside each `serde` argument struct is
enough. `schemars` earns its place when the argument set is larger than a handful.

### 5.5 Observability, retries and tokens

| Crate | Version | Licence | What it gives | For this window |
|---|---|---|---|---|
| `tracing` | 0.1.44 | MIT | Structured spans | **Optional.** The app has its own `Logs`; a step/tool span should feed that, not a second sink |
| `thiserror` / `anyhow` | 2 / 1 | MIT/Apache-2.0 | Errors | **Already the convention** |
| `backon` | 1.7.0 | Apache-2.0 | Retry with backoff | **Optional.** Ollama is local; a retry storm is worse than a clear failure |
| `tiktoken-rs` | — | MIT | Token counting | **No.** Ollama reports the real counts; an approximation would be a lie with a number on it |
| `uuid` | 1.x | MIT/Apache-2.0 | Tool-call ids | **When persisting.** The daemon's `tool_calls` already carry an id |

### 5.6 Local inference and memory

| Crate | Version | Licence | What it gives | For this window |
|---|---|---|---|---|
| Ollama | 0.40.16 | MIT | The model runtime, model cache, GPU, `keep_alive` | **Keep.** It is the reason the window is small |
| `candle-core` | 0.11.1 | MIT/Apache-2.0 | Tensors and inference in Rust | **No.** Embedding a runtime duplicates Ollama and fights it for VRAM |
| `mistralrs` | 0.8.1 | MIT | Inference engine | **No.** Same reason, plus weight |
| llama.cpp bindings | — | — | Local inference | **Refused.** C++ |
| `fastembed` | — | — | Local embeddings | **No.** ONNX Runtime is C++; use Ollama's `/api/embed` |
| `redb` | 5.0.1 | MIT/Apache-2.0 | Pure-Rust embedded KV | **Later.** The session log as JSONL is enough first |
| `tantivy` | 0.27.0 | MIT | Pure-Rust full-text search | **Later.** Searching history is a real feature, not the first one |

## 6. The three doors

### Door A — adopt rig as the harness

Use `rig` with `default-features = false`, or `rig-core` + `rig-agent` + `rig-reqwest`.
Replace `vnp-host::ollama` with rig's Ollama provider, run the worker on tokio, and let
rig's message types become the session. You get the loop, typed tools, hooks, streaming,
20 providers and MCP today.

The bill:

- `reqwest` enters the graph and the `xtask` audit rule must change. That rule exists to
  keep one pure-Rust TLS provider; changing it is a product decision, not a refactor.
- The worker becomes async, or gains a runtime inside a thread. The shell's job protocol,
  `Stop` and the channel events all need an adapter.
- `ChatTurn`, the transcript store and the Markdown page become views over rig's messages.
- MSRV rises to 1.97.1, and a pre-1.0 API breaks on its own schedule.

This is the right door if the product is about to grow providers, MCP, embeddings and
multi-agent work. It is too much door for one local model.

### Door B — build `vnp-agent` (recommended)

Keep the socket, the `Stop` handle, the threads and the event channel. Add a pure loop and a
tool registry. Borrow DSH's session-log/step shape and rig's typed-tool ergonomics; write
the code that fits this window.

The bill: roughly 400–600 lines and tests, and you own them.

The gain: the rules stay; the binary stays small; the loop does exactly what the page
promises; and the first tools are the three the welcome text already names.

### Door C — rig's loop over the app's transport

Implement `rig_http::HttpClientExt` over `TcpStream` (a blocking reader thread feeding a
`futures` stream, or a small executor), use `rig-agent`, and leave `reqwest` out. It is
possible in principle because `rig-http` ships no transport. It is also an async adapter to
a pre-1.0 trait whose body is a stream, and rig's loop may assume a runtime for timers and
parallel tool calls.

Do this only after a spike proves the loop runs on `futures::executor` alone. If the spike
needs tokio, Door C collapses into Door A with extra steps.

**Recommendation: Door B now.** The loop is not the hard part of an agent; the tools,
approvals, history and page are. Rig's value is breadth, and this window has one provider.
Revisit Door A when the product needs a second provider or MCP — and keep rig's Ollama
provider notes, because that is the code to copy when it does.

## 7. What `vnp-agent` looks like

### 7.1 Layers

```text
crates/agent        pure: events, session, step decisions, tool schemas and policy
crates/host         agent.rs: the HTTP calls, the tool functions, the clock
apps/vn-personal    worker.rs: drives the loop, turns steps into Events
crates/ui           draws Stream, tool rows and notices from those Events
```

`vnp-agent` depends on `vnp-core` and `serde_json` (and later `schemars`). No fs, no net, no
thread: the same rule `vnp-core` and `vnp-chat` already follow.

### 7.2 The state is a log, not a vector of pairs

Today `worker.rs` builds `history: Vec<(String, String)>`. That cannot express an assistant
message with two tool calls and their results, so the model would see a transcript that is
not what happened. The log needs entries like:

```rust
pub enum Entry {
    Asked { text: String, at: String },
    Answered { text: String, thinking: Option<String>, calls: Vec<ToolCall>, at: String },
    ToolDone { call: ToolCall, result: ToolResult, at: String },
    Failed { reason: String, at: String },
    Stopped { at: String },
}

pub struct ToolCall {
    pub id: Option<String>,
    pub name: String,
    pub arguments: serde_json::Value,
}
```

The Ollama messages are a **projection** of the log: user text, assistant `content` +
`tool_calls`, and one `role: "tool"` message per call with `tool_name` and the (capped)
content. This is the same shape DSH derives from its session log, for the same reason: a
crash, a retry and a resumed conversation all read the log, not a second array.

### 7.3 The loop is a pure decision

```rust
pub enum Step {
    AskModel { messages: Vec<Message>, tools: Vec<ToolSchema> },
    RunTools(Vec<ToolCall>),
    Done,
    Stop { reason: StopReason },
}

pub fn next(session: &Session, tools: &ToolSet, limits: &Limits) -> Step;
```

The host executes one `Step`, appends the resulting `Entry`, and asks again. Everything
that can go wrong has a name: `UnknownTool`, `BadArguments`, `ToolFailed`, `Length`,
`StepLimit`, `WallClock`.

The reducer tests are a scripted transport: a `Vec<&str>` of NDJSON lines, no socket. That
is how the chat crate is already tested, and it is how the loop should be.

### 7.4 The tool registry

```rust
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: serde_json::Value,
    pub policy: Policy,            // ReadOnly | AsksBeforeWrite
    pub run: fn(serde_json::Value) -> Result<String, ToolError>,
}
```

The first three are read-only and already have a home in `vnp-host`:

| Tool | Arguments | Answer | Existing code |
|---|---|---|---|
| `system_processes` | `{ limit?: integer }` | The processes, as the System page lists them | `host::sys` |
| `disk_usage` | `{ path?: string }` | The largest folders under `downloads/` and `library/` | `host::downloads`, `host::library` |
| `app_log` | `{ lines?: integer, module?: string }` | Recent log lines | `host::store`, `Logs` |

They match the three openers on the page. That is not a coincidence: the page was written
for a model that could call them. Each result is capped (8 KiB) and shaped as data the model
can read, not as a dump of the machine.

A tool that writes — a shell, a file writer, a downloader — is a different policy. It needs
an approval card, a timeout, a sandbox and a kill, and it is not in the first PR. The virus
prompt in the transcript is the argument: the model *will* ask for dangerous tools if they
are offered, and the approval is the only thing between the conversation and the machine.

### 7.5 Limits

- 8 steps per turn; 120 s wall; 8 KiB per tool result; 32 KiB of tool output per turn.
- Three identical `(name, arguments)` calls in one turn → stop with a notice. A loop that
  repeats itself is a bug, not persistence.
- `done_reason: "length"` is `StopReason::Length`, and the page says the answer was cut.
- `Stop` is checked between steps and before each tool; a stop during a tool needs the tool
  to be interruptible or to be bounded by its own timeout.

### 7.6 What the page draws

The existing `Delta` stream is almost right; it needs the second half of the loop:

```rust
Delta::ToolStarted { name, arguments }   // a row with a spinner
Delta::ToolFinished { name, ok, summary } // the same row, settled
Delta::Step(n)                           // "passo 2 de 8", when it matters
```

A tool row that says only `mcp-github-search({...})` is a receipt without a result. The row
should show what came back, in one line, and the full result on hover or in a collapsible.
A failed tool says why, in the model's own next prompt and in the page.

## 8. Real time

"Super real-time" is not a framework property. It is the absence of dead time. Measured on
this machine (Ollama 0.40.16, the same Qwen model, `num_ctx` 4096, `think: false`):

| Phase | Cold turn | Warm turn |
|---|---|---|
| Model load | 2,720 ms | 5 ms |
| Prompt eval (55 tokens) | 151 ms | 39 ms |
| Generation (15 tokens) | 133 ms (113 tok/s) | 143 ms (105 tok/s) |
| Daemon total | 3,007 ms | 191 ms |

The model is warm after the first turn; the load is 94% of the cold turn. `keep_alive` (the
default is five minutes) is worth more than any async runtime. The app already leaves the
daemon loaded; it should also avoid unloading it between pages.

What follows for the loop:

- **Stream, never buffer.** The page repaints at 30 Hz while a turn is writing
  (`app.rs`), which is the right rate: 113 tok/s is ~3.8 tokens per frame, not a reason to
  repaint at 240 Hz.
- **A tool step is another prompt eval.** The whole history is re-evaluated. Keep the
  history compact; cap tool results; do not send a 40 KiB process dump back.
- **The first token is the latency the person feels.** Ollama sends it after prompt eval,
  which is why `num_ctx` (KV cache size) and a short system prompt matter more than
  `num_predict`.
- **Cancel at the socket.** `Stop` already does the one thing a token cannot: the daemon
  stops generating because the connection closed.
- **No retry in the UI path.** A local daemon that refuses is not a transient network
  failure; a retry loop turns a clear error into a spinner.

The ceiling is the model: 105–113 tok/s means a 300-token answer takes ~2.8 s. You cannot
make that faster in Rust. You can make the 2.7 s load happen once, the first token arrive
sooner, and the tool round-trip visible while it happens.

## 9. Safety

Executing a model-proposed tool is arbitrary code execution with the model as the author.
The rules that make it defensible are not library features:

- **A declared schema, not a parsed sentence.** Only a `tool_calls` entry whose name is in
  the registry is a tool call. A fenced block is text, and the page says the tool does not
  exist.
- **Read-only first.** The three tools above only read. A write tool needs an approval card
  that names the exact command, path or URL, and a default of "no".
- **Bounds on everything.** Timeout, output cap, step cap, wall clock, and a duplicate-call
  stop.
- **No shell.** A shell is the largest possible tool and the last one to add; the app's own
  `runner` already has the process-group kill a shell would need.
- **The model is not a source.** The no-tools experiment produced a confident list of
  repositories that do not exist. Grounded answers need tools; ungrounded ones need a page
  that says where the words came from.

## 10. Sources

- Rig: <https://github.com/0xPlaygrounds/rig>, `rig-core` 0.47.2
  (<https://crates.io/crates/rig-core>), the Ollama provider
  (<https://github.com/0xPlaygrounds/rig/blob/main/crates/rig-core/src/providers/ollama.rs>),
  and the transport contract
  (<https://github.com/0xPlaygrounds/rig/blob/main/crates/rig-http/src/lib.rs>).
- DeepSeek Harness: <https://github.com/deepseek-ai/deepseek-harness>; the installed
  `@deepseek-ai/dsh-agent-loop` 0.2.2-rc.5, `src/agent.ts` and `src/assistant-stream.ts`.
- Ollama API: <https://github.com/ollama/ollama/blob/main/docs/api.md>; the daemon and model
  on this machine were probed directly (`/api/show`, `/api/chat`).
- Versions and licences in §5 were read from the crates.io API on 2026-12-09. A version is a
  date, not a promise; re-read it before adding a dependency.
- The experiment in §3.2 and the timings in §8 were run against
  `lukey03/Qwen3.5-9B-abliterated:latest` on Ollama 0.40.16, with `think: false` and
  `temperature` 0.2. A different model, quantisation or context length will give different
  numbers.
