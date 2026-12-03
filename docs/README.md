# vn-personal Docs

This folder is a small Markdown book: the architecture, the interface, the MCP contract and
the plan the application came from.

- [Architecture](ARCHITECTURE.md) — the layers, the job protocol, the invariants
- [The interface](UI.md) — the verdigris palette, type, rail, pages and states
- [MCP functions](MCP-FUNCTIONS.md) — the twelve tools and the approval policy
- [Port plan](PORT-PLAN.md) — where it came from and the order the work happens in

The book can be served with the Dockerfile in this folder:

```bash
docker build -t vn-personal-docs -f docs/Dockerfile docs
docker run --rm -p 3000:3000 vn-personal-docs
```

Then open `http://localhost:3000`, or use the Aplicações page's **Docs** card, which does
the same build and opens the browser for you.
