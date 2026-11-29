# ferrofire studio server (studio plan 2 of 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `ferrofire studio` serves a JSON web API, an MCP server (streamable HTTP at `/mcp` and stdio) and a live
event stream over one in-process workspace of v2 diagrams, so a person's canvas and an AI agent edit, validate,
simulate, import and bundle the same models.

**Architecture:** A `Workspace` owns the diagrams of one directory (one `<name>.yaml` each), applies edit operations,
autosaves atomically, bumps a revision per change and broadcasts every change. Stateless actions (validate, simulate,
explain, import, bundle) are free functions over a `Diagram`. The axum router and the rmcp MCP server are thin
adapters over those two, so the API and MCP cannot disagree.

**Tech Stack:** Rust 2021 (1.99), tokio (present), axum 0.8.9, rmcp 3.12.0 (Apache-2.0; features `server`, `macros`,
`transport-io`, `transport-streamable-http-server`), serde_json (made non-optional). `tokio-stream` allowed for the SSE
stream if axum's `Sse` needs it. Nothing else new.

**Spec:** `docs/superpowers/specs/2026-11-25-block-diagram-studio-design.md` (section "`ferrofire studio`").
**Builds on:** `docs/superpowers/plans/2026-11-25-block-diagram-engine.md` (plan 1, done on branch `studio`).

## Global Constraints

- Container-only builds: `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux ff-rust:22.04"`.
- Every task ends green on `make check` (fmt-check, clippy `--all-targets -D warnings`, tests, CRAP < 10, dryer < 0.8,
  deny). Mutation: `$IN mutator <files this task changed>`, 0 survivors (whole-tree `make mutate` takes hours; bead
  `ferrofire-xkw`). A test binary hung > 10 min under the mutator is killed and noted.
- New code sits behind a default-on cargo feature `studio` (like `elastic`), so the gates build it.
- Listens on `127.0.0.1:7654` by default with no auth. A non-loopback `--listen` requires `--token`, checked on every
  API, MCP and event request (`Authorization: Bearer <token>`, or `?token=` for `EventSource`).
- Diagram names match `^[a-z0-9][a-z0-9_-]{0,63}$`; files are `DIR/<name>.yaml`, bundles `DIR/bundles/<name>-<arch>`.
  Nothing is ever read or written outside `DIR`.
- Concurrency is last write wins unless the caller passes `base_rev`; every change is broadcast.
- stdio MCP: stdout carries only JSON-RPC; all logging goes to stderr.
- No change to datagram v1, REP, bennu tag names, or plan 1's diagram semantics.

## Calls made in this plan (beyond the spec)

- **Autosave instead of an explicit save.** Every accepted change is written at once (temp file plus rename). The
  spec's "save" operation is therefore not a tool.
- **Optional `base_rev`** on edits: when given and stale, the edit is refused with the current revision (409), so an
  agent can avoid overwriting a person's edit. Without it, last write wins.
- **Disk is watched by polling** (1 s, mtime). A file changed by hand, or by a second studio process (for example a
  stdio MCP server), is reloaded and broadcast. A file that no longer parses keeps the last good diagram in memory and
  emits an `error` event; nothing is overwritten.
- **For a live canvas, agents use the HTTP MCP endpoint** of the running studio (`claude mcp add --transport http
  ferrofire http://127.0.0.1:7654/mcp`). stdio MCP is a separate process and reaches open canvases only through the
  disk poll (about 1 s late).
- **Validation reports the first problem** (lowering stops at the first error), mapped to a block and port by reading
  the error text. `ponytail:` heuristic; structured errors from the engine are a follow-up if it misattributes.
- **Host and Origin checks** on every request (DNS-rebinding and cross-site protection, which the MCP spec requires
  for streamable HTTP): `Host` must be a loopback name or the configured listen address, and an `Origin`, when
  present, must match it.
- `/` serves a one-paragraph HTML notice until plan 3 ships the editor.

## Review Focus

1. **Two writers on one diagram.** A stale `base_rev` gets 409 and the current revision; without `base_rev` the later
   edit wins and every subscriber sees both changes in order. Task 1 test `stale_base_rev_conflicts`.
2. **A diagram file edited by hand into invalid YAML.** The last good diagram stays served, an `error` event names the
   file, and the file is not overwritten. Task 1 test `broken_file_on_disk_is_not_overwritten`.
3. **Names that escape the directory** (`../x`, `a/b`, `/etc/x`, `x.yaml`, empty) in create, import, bundle and
   bundle download. Expect 400 and no file outside `DIR`. Task 3 test `names_cannot_escape_dir`.
4. **A runaway simulation** (huge `seconds`, or a diagram that does not load). Expect a refusal or issues within
   milliseconds, never a hang or a 500. Task 2 test `simulate_is_capped_and_reports_load_errors`.
5. **A cross-site or rebinding request** (`Host: evil.example`, `Origin: http://evil.example`), and a non-loopback
   listen without `--token`. Expect 403, and a startup error respectively. Task 3 tests `foreign_host_or_origin_refused`
   and `public_listen_needs_token`.

---

## File Structure

| File | Responsibility |
|---|---|
| `src/studio/mod.rs` (create) | `StudioArgs` (clap), `run(args)`: build workspace, start the poll task, serve HTTP or stdio MCP |
| `src/studio/workspace.rs` (create) | `Workspace`, `Op`, `Event`, `Summary`; load, edit, autosave, revisions, broadcast, rescan |
| `src/studio/actions.rs` (create) | `validate`, `simulate`, `explain`, `import`, `bundle` over a `Diagram` |
| `src/studio/http.rs` (create) | axum `router(AppState)`, routes, SSE, security middleware |
| `src/studio/mcp.rs` (create) | rmcp server: tools over workspace and actions; HTTP service and stdio |
| `src/model/diagram/mod.rs` (modify) | `Serialize` on registry types; `Clone` where needed |
| `src/power/case.rs` (modify) | `parse_py` / `parse_m` already `pub`; reuse them |
| `src/lib.rs`, `src/main.rs`, `Cargo.toml` (modify) | `studio` feature, module, `Studio` subcommand |
| `docs/studio.md` (create), `README.md` (modify) | how to run it, the API table, MCP setup |
| `tests/studio_workspace.rs`, `tests/studio_actions.rs`, `tests/studio_http.rs`, `tests/studio_mcp.rs` (create) | integration tests |

---

### Task 1: workspace, edit operations, autosave, events

**Files:** Create `src/studio/mod.rs` (module skeleton only), `src/studio/workspace.rs`, `tests/studio_workspace.rs`;
Modify `Cargo.toml` (feature `studio`), `src/lib.rs`

**Interfaces:**
- Consumes: `model::diagram::{Diagram, Block, Wire, Param, parse, to_yaml, registry}`.
- Produces (all `pub` in `ferrofire::studio::workspace`):
  - `#[serde(tag = "op", rename_all = "snake_case")] pub enum Op { AddBlock { id: String, #[serde(rename = "type")] ty: String, #[serde(default)] params: BTreeMap<String, Param>, at: Option<[f64; 2]> }, RemoveBlock { id: String }, SetParams { id: String, params: BTreeMap<String, Option<Param>> }, Move { id: String, at: [f64; 2] }, Connect { from: String, to: String }, Disconnect { from: String, to: String }, SetModel { dt: Option<f64>, substeps: Option<usize>, params: Option<Vec<(String, f64)>>, publish: Option<Vec<String>> } }`
    (`SetParams` with `null` removes a param; `RemoveBlock` also removes its wires)
  - `pub struct Event { pub name: String, pub rev: u64, pub kind: EventKind, pub diagram: Option<Diagram>, pub error: Option<String> }`, `pub enum EventKind { Changed, Deleted, Error }` (serde snake_case)
  - `pub struct Summary { pub name: String, pub rev: u64, pub blocks: usize }`
  - `pub struct Workspace` with
    `open(dir: &Path) -> Result<Workspace, String>` (loads every `*.yaml` whose version is 2; others ignored),
    `list(&self) -> Vec<Summary>`, `get(&self, name: &str) -> Result<(Diagram, u64), WsError>`,
    `create(&mut self, name: &str, d: Option<Diagram>) -> Result<u64, WsError>` (default `version: 2, dt: 0.05`, empty),
    `edit(&mut self, name: &str, base_rev: Option<u64>, ops: &[Op]) -> Result<u64, WsError>` (atomic: all ops or none),
    `replace(&mut self, name: &str, base_rev: Option<u64>, d: Diagram) -> Result<u64, WsError>`,
    `delete(&mut self, name: &str) -> Result<(), WsError>`, `rescan(&mut self) -> Vec<String>`,
    `subscribe(&self) -> tokio::sync::broadcast::Receiver<Event>`, `dir(&self) -> &Path`
  - `pub enum WsError { BadName(String), NotFound(String), Exists(String), Conflict { current: u64 }, Invalid(String), Io(String) }` with `Display`
  - `pub type Shared = std::sync::Arc<std::sync::Mutex<Workspace>>`
- Ops check structure only (id pattern and uniqueness, known type, wire ends that exist with the right direction and
  kind, at most one wire per input port), never full validation: a half-built diagram must be editable.
- Revision starts at 1 per diagram and increments by one per accepted `create`/`edit`/`replace`/reload. A failed edit
  changes nothing and broadcasts nothing.

- [ ] **Step 1: Write failing tests** in `tests/studio_workspace.rs` (each on a fresh `tempfile`-free temp dir under
  `std::env::temp_dir()` named per test):
  `create_edit_autosaves` (create `a`, add constant `c` and output `o`, connect `c.out -> o.in`: rev 3, the file parses
  to the same diagram); `edit_is_atomic` (ops `[add ok, connect to missing block]`: error, rev and file unchanged);
  `remove_block_drops_its_wires`; `set_params_null_removes`; `stale_base_rev_conflicts` (edit with base_rev 1 at rev 2:
  `Conflict { current: 2 }`); `events_in_order` (subscriber sees revs 1, 2, 3 for create and two edits);
  `rescan_picks_up_disk_edits` (rewrite the file by hand with a later mtime: `rescan` returns `["a"]`, rev bumps, event
  carries the new diagram); `broken_file_on_disk_is_not_overwritten` (write `blocks: [` to the file: `rescan` emits an
  `Error` event naming `a.yaml`, `get` returns the last good diagram, the file still holds the broken text);
  `bad_names_refused` (`../x`, `a/b`, `A`, `""`, a 65-char name: `BadName`); `v1_files_ignored` (a copy of
  `models/waterway.yaml` in the dir is not listed).
- [ ] **Step 2: Run** `$IN cargo test --test studio_workspace`. Expected: FAIL (no module).
- [ ] **Step 3: Implement** `workspace.rs`; files written as `<name>.yaml.tmp` then renamed; broadcast capacity 256.
- [ ] **Step 4: Run** `$IN cargo test --test studio_workspace && make check`, then `$IN mutator src/studio/workspace.rs`. Expected: PASS, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): diagram workspace with edit operations, autosave and change events`.

### Task 2: actions (validate, simulate, explain, import, bundle)

**Files:** Create `src/studio/actions.rs`, `tests/studio_actions.rs`; Modify `src/model/diagram/mod.rs` (derive
`Serialize` on `BlockType`, `Port`, `ParamSpec`, `Dir`, `PortKind`, `ParamKind`)

**Interfaces:**
- Consumes: `model::Model::{load_in, step, apply_writes, get, tags}`, `model::explain::explain(yaml, dir, tag)`,
  `model::diagram::{to_yaml, import::{import_case, warnings}}`, `power::case::{parse_py, parse_m}`,
  `bundle::{write, Arch}`.
- Produces (`pub` in `ferrofire::studio::actions`):
  - `pub struct Issue { pub block: Option<String>, pub port: Option<String>, pub message: String }` (Serialize)
  - `pub fn validate(d: &Diagram, dir: &Path) -> Vec<Issue>`: empty when `Model::load_in(to_yaml(d))` succeeds; else
    one issue. Attribution, in order: `block <id>` or ``block `<id>` `` gives the block; `wire <from> -> <to>` gives the
    `to` end's block and port; the first `<id>.<port>` token whose id is a block of `d` gives both. `ponytail:` text
    heuristic.
  - `pub struct SimRequest { pub seconds: f64, #[serde(default)] pub writes: Vec<TimedWrite>, #[serde(default)] pub tags: Vec<String> }`,
    `pub struct TimedWrite { pub t: f64, pub tag: String, pub value: serde_json::Value }` (number or bool)
  - `pub struct Trace { pub t: Vec<f64>, pub series: BTreeMap<String, Vec<f64>>, pub refused: Vec<String> }`
  - `pub fn simulate(d: &Diagram, dir: &Path, r: &SimRequest) -> Result<Trace, SimError>`, `pub enum SimError { Load(Vec<Issue>), Bad(String) }`.
    Limits: `seconds / dt <= 200_000` steps, else `Bad`; at most 5_000 samples (every k-th step, k = ceil(steps / 5000),
    the last step always kept). `tags` empty means every published tag. Binary values plot as 0/1. Writes the model
    refuses go to `refused`.
  - `pub fn explain(d: &Diagram, dir: &Path, tag: &str) -> Result<String, String>`
  - `pub enum CaseFormat { Py, M }` (serde lowercase), `pub fn import(text: &str, fmt: CaseFormat) -> Result<(Diagram, Vec<String>), String>` (diagram plus `import::warnings`)
  - `pub struct Bases { pub x86_64: Option<PathBuf>, pub aarch64: Option<PathBuf> }`; the running executable fills
    the slot of its own architecture when the flag is absent.
  - `pub fn bundle(name: &str, dir: &Path, arch: Arch, bases: &Bases) -> Result<PathBuf, String>`: bundles
    `DIR/<name>.yaml` to `DIR/bundles/<name>-<x86_64|aarch64>` (created 0755); no base for that arch is an error
    naming the missing flag.

- [ ] **Step 1: Write failing tests** in `tests/studio_actions.rs`: `validate_ok_is_empty`;
  `validate_names_block_and_port` (an unconnected `gain` input: issue block `g`, message contains `not connected`; a
  `gain` with unknown param: block `g`); `simulate_lag_trace` (lag k 1 t 1 driven by constant 1, `seconds` 2, dt 0.05:
  41 samples, last value within 1e-3 of `1 - e^-2`); `simulate_applies_timed_writes` (input written to 5 at t 1: the
  output is 0 before 1 s and 5 from the first sample at or after 1 s); `simulate_is_capped_and_reports_load_errors`
  (`seconds` 1e9 gives `Bad` in under 100 ms; a diagram that fails to load gives `Load` with one issue);
  `simulate_decimates_to_5000` (`seconds` 1000 at dt 0.05: `t.len() <= 5001` and the last `t` is 1000);
  `explain_names_block`; `import_case9_round_trips` (import `target/golden/case9.py` text: 9 bus blocks, and the
  diagram validates empty); `bundle_writes_into_dir` (bundle a small diagram for the host arch: file exists under
  `DIR/bundles/`, mode 0755, `bundle::embedded` reads the model back); `bundle_missing_base_names_flag`;
  `registry_serializes` (`serde_json::to_value(registry())` lists `pid` with param `kp`).
- [ ] **Step 2: Run** `$IN cargo test --test studio_actions`. Expected: FAIL.
- [ ] **Step 3: Implement** `actions.rs` and the derives.
- [ ] **Step 4: Run** `$IN cargo test --test studio_actions && make check`, then `$IN mutator src/studio/actions.rs`. Expected: PASS, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): validate, simulate, explain, import and bundle actions`.

### Task 3: HTTP API, events and the `studio` subcommand

**Files:** Create `src/studio/http.rs`, `tests/studio_http.rs`; Modify `src/studio/mod.rs`, `src/main.rs`, `Cargo.toml` (axum)

**Interfaces:**
- Consumes: Task 1 `Workspace`, `Shared`, `Op`, `Event`, `WsError`; Task 2 actions.
- Produces:
  - `pub struct Config { pub dir: PathBuf, pub token: Option<String>, pub hosts: Vec<String>, pub bases: Bases }`,
    `pub struct AppState { pub ws: Shared, pub cfg: Arc<Config> }` (Clone)
  - `pub fn router(state: AppState) -> axum::Router` (the MCP route is added by Task 4 through
    `pub fn router_with(state: AppState, extra: axum::Router) -> axum::Router`, which applies the same middleware)
  - `pub struct StudioArgs { dir: PathBuf (default "."), listen: SocketAddr (default 127.0.0.1:7654), token: Option<String>, base_x86_64: Option<PathBuf>, base_aarch64: Option<PathBuf>, mcp_stdio: bool }` (clap; flags `--dir --listen --token --base-x86-64 --base-aarch64 --mcp-stdio`)
  - `pub fn run(args: StudioArgs) -> Result<(), String>`; `ferrofire studio` in `main.rs`. Starts the 1 s rescan task.
- Routes (JSON in and out; errors `{ "error": "..." }`; `WsError` maps BadName/Invalid to 400, NotFound 404, Exists and
  Conflict 409 (with `current`), Io 500):

| Method and path | Body | Returns |
|---|---|---|
| `GET /api/blocks` | | registry |
| `GET /api/diagrams` | | `[Summary]` |
| `POST /api/diagrams` | `{name, diagram?}` | `{rev}` |
| `GET /api/diagrams/{name}` | | `{diagram, rev}` |
| `PUT /api/diagrams/{name}` | `{diagram, base_rev?}` | `{rev}` |
| `DELETE /api/diagrams/{name}` | | `{}` |
| `POST /api/diagrams/{name}/ops` | `{ops, base_rev?}` | `{rev}` |
| `POST /api/diagrams/{name}/validate` | | `{issues}` |
| `POST /api/diagrams/{name}/simulate` | `SimRequest` | `Trace`, or 422 `{issues}` / 400 |
| `GET /api/diagrams/{name}/explain?tag=` | | `{text}` |
| `POST /api/diagrams/{name}/bundle` | `{arch}` | `{path, url}` (`url` = `/api/bundles/<file>`) |
| `POST /api/import` | `{name, format, text}` | `{rev, warnings}` |
| `GET /api/bundles/{file}` | | the executable (`application/octet-stream`) |
| `GET /api/events` | | SSE: `change`/`deleted`/`error` events carrying `Event` JSON; `resync` after a lagged receiver |
| `GET /` | | short HTML notice that the editor ships in a later release |

- Middleware on every route: Host check, Origin check, token check (when configured); POST/PUT/DELETE require
  `Content-Type: application/json` (forces a CORS preflight, which is never answered). Simulate and bundle run in
  `spawn_blocking` on a cloned diagram, outside the workspace lock.
- `run` refuses to start with a non-loopback `--listen` and no `--token`.

- [ ] **Step 1: Write failing tests** in `tests/studio_http.rs`, driving `router(...)` with `tower::ServiceExt::oneshot`
  (no sockets): `crud_round_trip`; `ops_and_conflict` (stale `base_rev`: 409 with `current`);
  `simulate_endpoint_returns_trace`; `simulate_bad_diagram_is_422_with_issues`; `bundle_then_download` (bytes equal
  the file); `import_endpoint`; `names_cannot_escape_dir` (create, import, bundle and `/api/bundles/..%2Fx`: 400 or
  404, and no file appears outside the temp dir); `foreign_host_or_origin_refused` (403 for each);
  `token_required_when_configured` (401 without, 200 with header, 200 with `?token=` on `/api/events`);
  `json_content_type_required` (POST with `text/plain`: 415); `events_stream_sees_edit` (open `/api/events`, apply an
  op, read one `change` event with the new rev within 1 s); `public_listen_needs_token` (`run` with `--listen
  0.0.0.0:0` and no token returns an error naming `--token`).
- [ ] **Step 2: Run** `$IN cargo test --test studio_http`. Expected: FAIL.
- [ ] **Step 3: Implement** `http.rs`, `run`, and the subcommand.
- [ ] **Step 4: Run** `$IN cargo test --test studio_http && make check && make deny`, then `$IN mutator src/studio/http.rs src/studio/mod.rs`. Expected: PASS, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): JSON API, live events and the studio subcommand`.

### Task 4: MCP server (HTTP and stdio), docs, and the agent proof

**Files:** Create `src/studio/mcp.rs`, `tests/studio_mcp.rs`, `docs/studio.md`; Modify `src/studio/mod.rs`, `Cargo.toml` (rmcp), `README.md`

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces: `pub struct StudioMcp { state: AppState }` implementing rmcp's `ServerHandler` with server `instructions`
  that tell an agent the workflow (list block types, create, edit with ops, validate, simulate, bundle; diagram ids
  and port names come from `list_block_types`). Tools, each returning its JSON result as text content and failures as
  tool errors (`is_error: true`) with the same messages as the API:
  `list_block_types`, `list_diagrams`, `get_diagram {name}`, `create_diagram {name, diagram?}`,
  `edit_diagram {name, ops, base_rev?}`, `replace_diagram {name, diagram, base_rev?}`, `delete_diagram {name}`,
  `validate {name}`, `simulate {name, seconds, writes?, tags?}`, `explain {name, tag}`,
  `import_case {name, format, text}`, `bundle {name, arch}`. Input schemas via rmcp's schemars derives.
  - HTTP: rmcp's streamable HTTP service mounted at `/mcp` through `router_with`, so Host, Origin and token checks apply.
  - stdio: `ferrofire studio --mcp-stdio --dir DIR` serves the same tools over stdin/stdout (no HTTP listener; the
    rescan task still runs).
- `docs/studio.md`: what studio is, how to start it, the API table from Task 3, the event stream, MCP setup for Claude
  Code (`claude mcp add --transport http ferrofire http://127.0.0.1:7654/mcp`, and the stdio form), the security rules,
  and the live-canvas note from "Calls made in this plan". README: one row in the table, one usage line.

- [ ] **Step 1: Write failing tests** in `tests/studio_mcp.rs`:
  `tools_listed` (over an in-memory `tokio::io::duplex` pair with rmcp's client: the 12 tool names, each with an
  input schema); `agent_builds_validates_simulates_bundles` (spec proof 4, MCP calls only: `create_diagram`, one
  `edit_diagram` adding constant, lag and output and two wires, `validate` returns no issues, `simulate` 2 s returns
  the lag trace, `bundle` for the host arch returns a path whose file `bundle::embedded` reads back);
  `tool_errors_are_tool_errors` (`edit_diagram` on a missing name: `is_error` true, message contains the name);
  `http_mcp_respects_token` (POST `initialize` to `/mcp` through the router without the token: 401; with it: 200 and
  a JSON-RPC result, read from the JSON body or the first SSE `data:` line, whichever rmcp sends);
  `http_mcp_edit_reaches_event_stream` (an `edit_diagram` over `/mcp` produces a `change` event on `/api/events`);
  `stdio_stdout_is_only_jsonrpc` (spawn the test binary `ferrofire studio --mcp-stdio --dir <tmp>`, send `initialize`
  and `tools/list`: every stdout line parses as JSON-RPC).
- [ ] **Step 2: Run** `$IN cargo test --test studio_mcp`. Expected: FAIL.
- [ ] **Step 3: Implement** `mcp.rs`, the stdio mode, the docs.
- [ ] **Step 4: Run** `$IN cargo test --test studio_mcp && make check && make deny`, then `$IN mutator src/studio/mcp.rs`. Expected: PASS, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): MCP server over streamable HTTP and stdio`.
