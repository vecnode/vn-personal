# MCP functions

Every tool vn-personal exposes to a Model Context Protocol client, and the policy that
decides which of them need a person's word. The tool contract is data in
`crates/core/src/mcp.rs`; the window's MCP page and this document read the same list.

**Status in 0.1.3:** the contract and the page are here; the stdio/HTTP server arrives
with the engine release. `vn mcp serve` says so and exits. The tool names and approval
policy are already frozen, so a client configured today will not have to change.

**Naming:** every docker tool is prefixed `docker_` and every system tool `system_`. All
twelve share one flat `tools/list` namespace with `list_apps`, so the prefix is what tells
an agent whether a name means "docker-wide", "the whole host" or "one application".

**Streaming:** a tool that reports progress (an `open_app` build, `docker_remove_images`)
streams each line while it runs instead of returning one lump at the end. The window's
chat uses the same live reporter; an external client sees the final joined result, because
`tools/call` is request/response.

## Applications

| Tool | What it does | Approval |
|---|---|---|
| `list_apps` | List the Dockerized applications by name. | — |
| `open_app` | Build or pull, start, wait for the port. `no_open` decides the browser. | — |
| `stop_app` | Stop one application's container. | **yes** |
| `restart_app` | Stop then open one application in a single call. | **yes** |

`open_app`'s browser default depends on the caller: an external, headless client defaults
to `no_open = true`; the window's own chat defaults to `false`, because the person is
present and asked for it.

## Docker

| Tool | What it does | Approval |
|---|---|---|
| `docker_list_containers` | Every container docker knows, running or not. | — |
| `docker_container_logs` | Tail a container, or search the last 5,000 lines with a regex. | — |
| `docker_check` | Is the daemon answering, and how many containers/images exist. | — |
| `docker_disk_usage` | `docker system df`. | — |
| `docker_stop_all` | Stop every running container on the host. | **yes** |
| `docker_remove_containers` | Stop and permanently remove every container. | **yes** |
| `docker_remove_images` | Permanently remove every image. | **yes** |

The last three act on everything docker has, not only this application's containers, and
are hard or impossible to undo. That is why they are gated even though there is no
per-application tool that needs approval for the same reason.

## System

| Tool | What it does | Approval |
|---|---|---|
| `system_list_processes` | The host's process table, with an optional substring filter. | — |

Each call is a fresh `sysinfo` snapshot, not a cached list and not a stream; an unfiltered
result is capped at 300 rows and says when it was truncated.

## The approval gate

A gated tool waits for the window to answer. Headless (`vn mcp serve`), there is no console
free to ask on — stdio *is* the protocol — so every gated call is denied automatically,
with the same sentence a person would see. The window never elevates itself, and a gated
tool can only do what the window could do by hand.

## Adding a tool

1. Add the name, description and approval flag to `core::mcp::TOOLS`.
2. Implement the operation in `vnp-host` (prefer the existing `apps`/`docker` functions).
3. Wire it into the future server router and the window's chat dispatch.
4. Add the row above and a test that the approval table still matches.
