# vn-personal Docs

This folder is a small Markdown book: the architecture, the interface, and the plan the
application came from.

- [Architecture](ARCHITECTURE.md) — the layers, the job protocol, the invariants
- [The interface](UI.md) — the verdigris palette, type, rail, pages and states
- [The agent runtime](AGENT-RUNTIME.md) — why the model stops, rig and the low-level
  libraries, and the loop this window would grow
- [Port plan](PORT-PLAN.md) — where it came from and the order the work happened in

The book can be rendered with mdBook on a developer machine:

```bash
cargo install mdbook --version 0.4.48 --locked
mdbook serve docs --port 3000
```

Then open `http://localhost:3000`. The window has no Docs page: it is a developer book, not
one of the application's tools, and `docs/Dockerfile` was removed with the containers.
