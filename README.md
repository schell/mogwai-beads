# mogwai-beads

This is a Rust WASM client/server app built on `mogwai` and `iti` that allow
an operator to view and edit `beads`.

## Architecture

A 4-crate Cargo workspace:

| Crate | Type | Role |
| --- | --- | --- |
| `mogwai-beads-wire` | lib | serde `Request`/`Response`/`IssueDto` types shared over the WebSocket. No platform deps — compiles for host and `wasm32`. |
| `mogwai-beads-server` | lib | axum WebSocket server. Each `Request` maps to one `bd` CLI subprocess (stdout JSON parsed, stderr role-warning ignored). Serves the built UI as static files via `tower-http`. |
| `mogwai-beads-ui` | `cdylib`+`rlib` | mogwai + iti WASM frontend. `App` widget with a `TitleBar`, refresh `PrimaryButton`, and an issue `List`. Pull-based `step()` event loop races WS messages, the refresh button, the close button, and list clicks (`FutureExt::or`). iti styles are embedded offline via `embed-assets`. |
| `mogwai-beads` | bin | Parses `--addr`/`--ui-dist`/`--beads-dir`, inits tracing, runs the server on a single port serving both `/ws` and the UI. |

```
mogwai-beads/main/
├── Cargo.toml
├── Trunk.toml
├── index.html
└── crates/
    ├── mogwai-beads-wire/src/lib.rs
    ├── mogwai-beads-server/src/{lib,bd,ws}.rs + tests/{integration,ws_e2e}.rs
    ├── mogwai-beads-ui/src/{lib,app,issue_row,ws}.rs
    └── mogwai-beads/src/main.rs
```

## Getting started

### Prerequisites

- Rust toolchain
- `wasm32-unknown-unknown` target: `rustup target add wasm32-unknown-unknown`
- [Trunk](https://trunkrs.dev/): `cargo install trunk`
- `bd` on `PATH`, with a beads database (`~/.beads` or a project-local `.beads`)

### Build & run

```sh
# 1. Build the UI into dist/
trunk build

# 2. Run the server (serves dist/ + /ws on one port)
cargo run -p mogwai-beads -- --ui-dist ./dist --addr 127.0.0.1:8080
```

`--beads-dir <path>` is passed through to `bd` as `--db`. Omitting it makes the
server resolve the database at startup via `bd where` (which finds the
project-local `.beads` when run from the repo root).

Open `http://127.0.0.1:8080/`. The UI connects to `/ws` on the same origin,
requests the issue list, and renders it in an iti Platinum-styled list.

### Dev flow

For live UI reload during development:

```sh
trunk serve           # serves UI on :8080 with auto-reload
```

In a second terminal run the server (it serves the WS endpoint the UI talks
to); in dev point the UI at it by keeping both on the same origin, or adjust
`ws_url()` in `mogwai-beads-ui/src/lib.rs`.

## Tests

```sh
# Host unit + wire tests
cargo test -p mogwai-beads-wire

# Server unit + integration tests (require bd; resolved via `bd where`)
cargo test -p mogwai-beads-server -- --ignored
```

The `--ignored` tests exercise the live `bd` CLI and mutate the user's beads
database; they are skipped by default. The WS end-to-end test boots the axum
router on an ephemeral port and round-trips a real `List` request.

## Wire protocol

JSON frames over WebSocket, tagged with `type`:

```jsonc
// client -> server
{ "type": "list" }
{ "type": "show", "id": "schell-abc" }
{ "type": "create", "title": "...", "description": "...", "issue_type": "task", "priority": 2 }
{ "type": "close", "id": "schell-abc", "reason": "done" }
{ "type": "update", "id": "schell-abc", "status": "in_progress" }

// server -> client
{ "type": "issues", "issues": [ { "id": "...", "title": "...", "status": "open", "issue_type": "task", "priority": 2, "description": "..." } ] }
{ "type": "issue", "issue": { ... } }
{ "type": "created", "id": "schell-xyz" }
{ "type": "closed" }
{ "type": "updated" }
{ "type": "error", "message": "bd exited with ..." }
```