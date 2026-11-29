# ferrofire studio editor and live run (studio plan 3 of 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `ferrofire studio` serves a browser editor in which a person draws, validates, simulates, bundles and runs a
block diagram in real time. The canvas updates live while an AI agent edits the same diagram over MCP, and a live run
lets the person flip breakers and change setpoints while the model steps at its `dt` of wall clock.

**Architecture:** The server gains four things:
- block groups and docs in the registry;
- per-diagram port lists and tag lists, so the editor holds no block semantics;
- a live-run manager that steps a compiled model on its own thread and broadcasts values over the existing SSE stream;
- static assets for the editor, embedded at build time when they have been built.

The editor is a small React and TypeScript app (Vite build) in `studio/web/`. It uses React Flow for the canvas and is
a thin view over the JSON API and the event stream.

**Tech Stack:**
- Server: Rust as in plan 2. A `build.rs` embeds `studio/web/dist` with no new crate.
- Web: React 19, `@xyflow/react` 12, Vite, TypeScript (strict), Vitest, and Playwright (`@playwright/test`, using the
  host's installed Chrome through `channel: "chrome"`, so no browser download).
- Plots are hand-drawn SVG; no chart library.

**Spec:** `docs/superpowers/specs/2026-11-25-block-diagram-studio-design.md` (sections "`ferrofire studio`" and
"Editor").

**Builds on:** plan 2, `docs/superpowers/plans/2026-11-26-studio-server.md` (done on branch `studio-server`). Read
`docs/studio.md` for the API as built.

**Look:** the approved mockup https://claude.ai/artifact/3aPKLHcyZ1uVPgTx6sNwht has two views, Editor and Live run,
each in light and dark. Its source is `docs/superpowers/mockups/studio-editor.html`.

## Global Constraints

- Rust is built only in the container:
  `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux ff-rust:22.04"`.
- Node runs on the macOS host only (Node 26 at `/opt/homebrew/bin`). The container has no Node.
- `make check` must pass without Node and without `studio/web/dist`. In that case the studio serves the API, MCP and
  a notice instead of the editor.
- Rust tasks end green on `make check`: fmt-check, clippy `--all-targets -D warnings`, tests, CRAP < 10, dryer < 0.8,
  and deny.
- Mutation testing: run `$IN mutator <files this task changed>` and reach 0 survivors.
  - Whole-tree `make mutate` takes hours (bead `ferrofire-xkw`).
  - Kill and note any test binary idle for more than 10 minutes.
- Web tasks end green on `make web-check`: `tsc --noEmit` (strict), `vitest run`, and the licence check.
- Web dependencies:
  - Pin exact versions (no `^` or `~`), released at least two weeks ago, and commit `package-lock.json`.
  - Allowed licences: MIT, ISC, Apache-2.0, BSD-2-Clause, BSD-3-Clause and 0BSD.
  - Add nothing beyond the stack above without a line in the task's report saying why.
- The editor holds no semantics of its own: block types, groups, ports (variadic ones included), parameters, tags,
  writability and validation issues all come from the API.
- Security is unchanged from plan 2, with one addition:
  - Every request keeps the Host and Origin checks.
  - The token is still required on `/api/*` and `/mcp`.
  - New: static editor files (`/` and `/assets/*`) need no token, since they hold no data.
- The page reads `?token=` once, keeps it in `sessionStorage` and removes it from the address bar. It sends it as
  `Authorization: Bearer` on every fetch and as `?token=` on `EventSource`.
- No change to datagram v1, REP, bennu tag names, or the diagram semantics of plans 1 and 2.
- Beads: each task's bead is given in its heading. The agent claims it; the orchestrator closes it. Stage files by
  path only. Use conventional commits; never push.

## Calls made in this plan (beyond the spec)

- **Live run** (bead `ferrofire-7ou.12`) is added to the studio. The spec's non-goal "driving a live range from the
  studio" still stands: a live run is a model stepping inside the studio process, with no REP and no field devices.
  - One run per diagram, at most 4 at a time.
  - Real time (1.0x) only.
  - A run keeps going until stopped, its diagram is deleted, or the server exits; closing the browser does not stop it.
  - A run uses the diagram as it was at start. Edits made during a run show a "restart to apply" banner.
- **Live values are pushed over the existing `/api/events` stream** as `run` events, every 100 ms by default.
  - Each event carries every published tag (`values`) and every block output port (`ports`, keyed `block.port`), so
    the canvas can label blocks without knowing what they mean.
  - Binary values are sent as 0 or 1.
- **Writes during a live run are checked one by one, not all or nothing**, using the model's own `writable`,
  `write_spec` and `write_refusal`. Refused writes come back with their reason and the run continues.
- **The registry gains `group` and `doc`** per block type, so the palette can group and explain blocks. The groups are
  `signal`, `control`, `power` and `frequency`; plan 5's water, process and instrument blocks will add more.
- **Editing:** every canvas action is one `ops` POST carrying `base_rev`.
  - A 409 reloads the diagram and shows "changed elsewhere, reloaded"; nothing is retried.
  - Moving a block sends `move` on drag stop only.
- **Theme:** follows `prefers-color-scheme`; a ◐ toggle overrides it and is remembered in `localStorage`
  (`ff-theme`). Both themes come from one set of CSS variables, as in the mockup.
- **Not in this plan:** pause, run speeds other than 1.0x, undo, copy and paste, multiple selection beyond React Flow's
  default, or a minimap.

## Review Focus

1. **Two writers on one diagram.** The editor is at rev N, and an agent edits through MCP to rev N+1.
   - The agent's edit shows on the canvas without a reload, with an "edited elsewhere" toast.
   - The person's next edit then succeeds, because the event raised the editor to N+1.
   - If the person's edit races the event, it gets a 409 and the editor reloads; neither edit is lost.
   - Tests: Task 4 `store.test.ts`, "a stale edit reloads", and Task 6 e2e `agent edit appears live`.
2. **The browser closes during a live run.** The run keeps stepping. Reopening the page shows it running, with Stop.
   Tests: Task 2 `run_survives_without_subscribers` and Task 5 `live.test.ts` "attaches to a running run on load".
3. **A bad write during a live run** (wrong kind, out of range, a wired tag, an unknown tag). It is refused with its
   reason, shown in the event log, and the run keeps stepping. Test: Task 2 `run_writes_are_checked_one_by_one`.
4. **The event stream drops**, because the server restarted or the laptop slept. `EventSource` reconnects, and on
   reconnect or `resync` the editor reloads the diagram list, the open diagram and the run status.
   Test: Task 3 `events.test.ts`, "reconnect reloads".
5. **A diagram is deleted while it runs** (by an agent, or with `rm`). The run stops with reason `deleted`, and the
   canvas shows "deleted" and leaves the live view.
   Tests: Task 2 `deleting_a_diagram_stops_its_run` and Task 5 `live.test.ts` "run stopped event leaves live view".

## File Structure

| File | Responsibility |
|---|---|
| `src/model/diagram/mod.rs` (modify) | `BlockType.group` and `BlockType.doc` on every registry entry |
| `src/model.rs` (modify) | `Model::peek(name) -> Option<f64>`: any compiled symbol, not only published tags |
| `src/studio/actions.rs` (modify) | `tags(d, dir) -> Result<Vec<TagInfo>, Issue>`, `ports(d) -> BTreeMap<String, Vec<PortInfo>>` |
| `src/studio/run.rs` (create) | `Runs`: start, write, stop, status, list; the stepping thread; `RunEvent` |
| `src/studio/assets.rs` (create) | the embedded editor files and their content types |
| `build.rs` (create) | generates `$OUT_DIR/assets.rs` from `studio/web/dist` (empty when absent) |
| `src/studio/http.rs`, `src/studio/mcp.rs`, `src/studio/mod.rs`, `src/studio/workspace.rs` (modify) | new routes, MCP tools, `ports` on diagram replies and events, runs in `AppState`, static serving |
| `studio/web/` (create) | the editor: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/*.ts(x)`, `e2e/*.spec.ts`, `playwright.config.ts` |
| `Makefile` (modify) | `web`, `web-check`, `web-e2e` |
| `docs/studio.md`, `README.md` (modify) | the editor, the live run, and the new API and MCP surface |
| `tests/studio_run.rs` (create), `tests/studio_http.rs`, `tests/studio_mcp.rs`, `tests/studio_actions.rs` (modify) | Rust integration tests |

---

### Task 1: registry groups, port and tag lists (bead: new, `ferrofire-7ou.10.1`)

**Files:** Modify `src/model/diagram/mod.rs`, `src/model.rs`, `src/studio/actions.rs`, `src/studio/workspace.rs`,
`src/studio/http.rs`, `src/studio/mcp.rs`, `docs/studio.md`. Tests: `tests/studio_actions.rs`,
`tests/studio_http.rs`, `tests/studio_mcp.rs`, `tests/diagram.rs`.

**Interfaces:**
- Produces:
  - `BlockType { name, group: &'static str, doc: &'static str, ports, params }`, serialized in `GET /api/blocks`.
    `group` is one of `signal`, `control`, `power` and `frequency`. `doc` is one sentence.
  - `Model::peek(&self, name: &str) -> Option<f64>`. It reads any symbol the model compiled (input, state, output,
    lowered `block.port`, or published tag) through the model's name-to-slot map. Binary values read as 0 or 1.
  - `pub struct PortInfo { name: String, dir: Dir, kind: PortKind, optional: bool }` and
    `pub fn ports(d: &Diagram) -> BTreeMap<String, Vec<PortInfo>>` (block id to its expanded ports, from
    `block_ports`).
  - `pub struct TagInfo { tag: String, kind: String /* "analog" | "binary" */, writable: bool, min: Option<f64>,
    max: Option<f64>, refused: Option<String> }` and
    `pub fn tags(d: &Diagram, dir: &Path) -> Result<Vec<TagInfo>, Issue>`, listing the published tags in publish
    order. Infinite limits serialize as `null`.
  - `GET /api/diagrams/{name}` returns `{diagram, rev, ports}`. Every `Event` carrying a diagram also carries `ports`.
  - `GET /api/diagrams/{name}/tags` returns `{tags}`, or 422 `{issues}` when the diagram does not load.
  - MCP tool `list_tags {name}`.

- [ ] **Step 1: Write failing tests.**
  - `tests/diagram.rs`:
    - `every_block_type_has_a_group_and_doc`: every group is in the four-name set, and every `doc` is non-empty and
      ends with `.`.
  - `tests/studio_actions.rs`:
    - `ports_expand_variadic_inputs`: a `sum` with `signs: "+-+"` lists `in1`, `in2`, `in3` and `out`.
    - `tags_of_ieee9`:
      - `branch-1_3-6.active` is binary, writable, and has no refusal;
      - `generator-1_bus-2.mw` is not writable, and its `refused` contains `driven by wire`;
      - `freq.hz` is analog and not writable.
    - `peek_reads_lowered_ports`: after loading `ieee9`, `peek("sf.hz") == Some(60.0)`, and `peek("nope")` is None.
  - `tests/studio_http.rs`:
    - `diagram_reply_and_events_carry_ports`;
    - `tags_route_answers_and_422s_a_broken_diagram`.
  - `tests/studio_mcp.rs`:
    - `list_tags_tool_matches_http`.
- [ ] **Step 2: Run** `$IN cargo test --test diagram --test studio_actions --test studio_http --test studio_mcp`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Fill `group` and `doc` for every existing registry entry.
  - Expand ports by reusing `block_ports` (plan 2 made it pub).
  - Load models for `tags` through the existing `actions::load`.
- [ ] **Step 4: Run** the tests and `make check`, then `$IN mutator` over the changed `src/` files. Expected: PASS and 0
  survivors.
- [ ] **Step 5: Commit** `feat(studio): block groups, per-diagram ports and tag lists`.

### Task 2: live run (bead `ferrofire-7ou.12`)

**Files:** Create `src/studio/run.rs` and `tests/studio_run.rs`. Modify `src/studio/mod.rs` (runs in `AppState`, and a
task that stops a run when its diagram is deleted), `src/studio/http.rs`, `src/studio/mcp.rs` and `docs/studio.md`.

**Interfaces:**
- Consumes: Task 1 `TagInfo` and `tags`, `Model::peek`, plan 2 `actions::load`, and `Workspace::subscribe`.
- Produces (in `ferrofire::studio::run`):
  - `pub struct RunEvent { name: String, rev: u64, t: f64, step_ms: f64, overruns: u64, values: BTreeMap<String, f64>,
    ports: BTreeMap<String, f64>, stopped: Option<String> }`.
    - `step_ms` is the longest step since the last event.
    - `overruns` is the number of steps so far that finished after their deadline plus `dt`.
    - `stopped` is set once, on the final event: `"stopped"`, `"deleted"` or `"error: ..."`.
  - `pub struct Refusal { tag: String, reason: String }`.
  - `pub struct Runs`, constructed with `Runs::new(tx: broadcast::Sender<RunEvent>)` and shared as `Arc<Runs>` in
    `AppState.runs`. Methods:
    - `start(&self, name: &str, d: &Diagram, rev: u64, dir: &Path, publish: Duration) -> Result<Vec<TagInfo>, RunError>`
    - `write(&self, name: &str, writes: &[(String, serde_json::Value)]) -> Result<Vec<Refusal>, RunError>`
    - `stop(&self, name: &str, reason: &str) -> Result<(), RunError>`
    - `status(&self, name: &str) -> Option<RunEvent>`
    - `list(&self) -> Vec<String>`
  - `pub enum RunError { NotRunning, AlreadyRunning, TooMany, Load(Issue) }`, mapped to HTTP 404, 409, 409 and 422.
  - Routes:
    - `POST /api/diagrams/{name}/run` with `{publish_ms?}` (default 100, clamped to 50..=1000) returns `{tags}`.
    - `POST /api/diagrams/{name}/run/writes` with `{writes: [{tag, value}]}` returns `{refused}`.
    - `DELETE /api/diagrams/{name}/run` returns `{}`.
    - `GET /api/diagrams/{name}/run` returns the latest `RunEvent`, or 404.
    - `GET /api/runs` returns `[name]`.
  - SSE: `/api/events` also sends `event: run`, with a `RunEvent` as data. A dropped receiver (lag) sends `resync`, as
    for diagram events.
  - MCP tools: `run_start {name, publish_ms?}`, `run_write {name, writes}`, `run_stop {name}` and `run_status {name}`.
- Stepping loop: one `std::thread` per run.
  - The deadline for step k is `t0 + k*dt`, as in `bennu::engine`, sleeping between steps.
  - Queued writes are applied with `Model::apply_writes` before each step.
  - An event is published every `round(publish/dt)` steps, minimum 1.
  - A stop flag (`AtomicBool`) is checked each step.
  - A panic or non-finite state ends the run with `stopped: "error: ..."`.
  - Write checks:
    - The tag must be in `TagInfo` and writable; otherwise the reason is `refused`, or "unknown or read-only".
    - A binary tag takes `true`, `false`, 0 or 1.
    - An analog tag takes a finite number within `min..=max`.

- [ ] **Step 1: Write failing tests** in `tests/studio_run.rs`, driving `Runs` directly with a `broadcast` receiver,
  on the `ieee9` and `constant_to_output` fixtures:
  - `run_steps_in_real_time`: after 1.0 s of wall clock, the latest `t` is in 0.8..=1.2, and at least 8 events have
    arrived at `publish_ms = 100`.
  - `run_trips_a_breaker`: write `branch-1_3-6.active=false`. Within 2 s of wall clock some event has
    `values["freq.hz"] < 59.9`.
  - `run_writes_are_checked_one_by_one`: writes are `freq.hz=1` (refused, not writable), `branch-1_3-6.active=2`
    (refused, not 0 or 1), `nope=1` (refused, unknown) and `branch-1_3-6.active=false` (accepted). Exactly three
    refusals come back, each with a non-empty reason, and the run keeps stepping.
  - `one_run_per_diagram_and_at_most_four`: a second start is `AlreadyRunning`; the fifth distinct diagram is
    `TooMany`.
  - `run_survives_without_subscribers`: drop every receiver for 0.5 s. `status` keeps advancing `t`.
  - `stop_sends_a_final_event`: the last event has `stopped == Some("stopped")`, and then `status` is None.
  - `deleting_a_diagram_stops_its_run` (through `studio::state` and a workspace delete): the final event has
    `stopped == Some("deleted")`.
  - `a_diagram_that_does_not_load_is_refused`: the result is `RunError::Load` with the block id.
  - In `tests/studio_http.rs`: `run_routes_round_trip` (start, writes, status, events stream has `event: run`, stop,
    404 after).
  - In `tests/studio_mcp.rs`: `run_tools_round_trip`.
- [ ] **Step 2: Run** `$IN cargo test --test studio_run --test studio_http --test studio_mcp`. Expected: FAIL.
- [ ] **Step 3: Implement** `run.rs`, the routes and the tools.
  - The run thread owns its `Model`; the HTTP side never locks it.
  - Writes go through a `Mutex<Vec<(String, Value)>>` queue.
  - The latest `RunEvent` is kept in a `Mutex<Option<RunEvent>>`.
- [ ] **Step 4: Run** the tests and `make check`, then `$IN mutator src/studio/run.rs` and the changed lines' files.
  Expected: PASS and 0 survivors. Timing assertions keep their stated slack. Do not widen them to make a flaky run
  pass; report it instead.
- [ ] **Step 5: Commit** `feat(studio): live run in real time with checked writes and streamed values`.

### Task 3: serve the editor and scaffold the web app (bead: new, `ferrofire-7ou.10.2`)

**Files:**
- Create `build.rs`, `src/studio/assets.rs` and `studio/web/` (`package.json`, `package-lock.json`,
  `tsconfig.json`, `vite.config.ts`, `index.html`, and `src/{main.tsx, App.tsx, api.ts, events.ts, store.ts,
  theme.css, theme.ts}` plus their `*.test.ts`).
- Modify `src/studio/http.rs`, `Makefile`, `.gitignore` (`studio/web/node_modules/`) and `tests/studio_http.rs`.

**Interfaces:**
- Consumes: the plan 2 API, plus Task 1 `ports` and `tags`, and Task 2's routes and `run` events.
- Produces:
  - `assets::get(path: &str) -> Option<(&'static [u8], &'static str)>`, returning bytes and content type for `html`,
    `js`, `css`, `svg`, `png`, `woff2` and `json`.
  - `assets::present() -> bool`.
  - `build.rs` generates `pub static ASSETS: &[(&str, &[u8])]` from every file under `studio/web/dist`, with
    `include_bytes!` and an absolute path. When the directory is absent the slice is empty.
  - Serving:
    - `GET /` serves `index.html`, or plan 2's notice when no assets are embedded.
    - `GET /assets/{file}` serves that file.
    - Any other GET that is not under `/api` or `/mcp` serves `index.html`.
    - Static responses carry `Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline';
      img-src 'self' data:`. They carry `Cache-Control: no-cache` for `index.html` and `max-age=31536000, immutable`
      under `/assets/`.
    - Static paths skip the token check but not the Host and Origin checks.
  - Make targets:
    - `make web`: `cd studio/web && npm ci && npm run build`.
    - `make web-check`: `npm run check`, which runs `tsc --noEmit`, `vitest run` and the licence check
      (`npx --yes license-checker-rseidelsohn --production --onlyAllow "MIT;ISC;Apache-2.0;BSD-2-Clause;BSD-3-Clause;0BSD"`).
  - Web modules (later tasks import these names):
    - `api.ts`: `token(): string | null`, `api<T>(method, path, body?): Promise<T>` (throws `ApiError {status,
      error, current?}`), and `eventsUrl(): string`.
    - `events.ts`: `connect(onEvent: (e: StudioEvent) => void, onReset: () => void): () => void`. `StudioEvent` is
      `{type: "change" | "deleted" | "error", event}` or `{type: "run", run}`. `onReset` fires on `resync` and on every
      reconnect after the first open.
    - `store.ts`: `type State`, `reducer(s: State, a: Action): State`, a `StoreProvider` and `useStore()`.
      - `State` holds `registry`, `diagrams` (summaries), `open?: {name, rev, diagram, ports, issues}`,
        `run?: RunEvent`, `toasts` and `theme`.
      - `Action` includes `loaded`, `event`, `run`, `issues`, `conflictReloaded` and `toast`.
    - `theme.ts`: `initTheme()` and `toggleTheme()`, with CSS variables in `theme.css` matching the mockup's light and
      dark palettes.
  - `App.tsx` at the end of this task: the header (logo, diagram picker with New…, rev, ◐ toggle) and the empty canvas
    area. Choosing a diagram loads it into the store.

- [ ] **Step 1: Write failing tests.**
  - Rust: `static_editor_is_served` in `tests/studio_http.rs`.
    - The test branches on `assets::present()`: when present, `GET /` returns HTML containing `id="root"`; when
      absent, it returns plan 2's notice. `make check` covers the absent case, and Step 4's release build with `dist`
      covers the present one.
    - In both cases, `GET /` without a token on a token-protected server is not 401, while `GET /api/diagrams` is.
    - Static responses carry the CSP header.
  - Web, Vitest:
    - `api.test.ts`:
      - "reads ?token once, stores it and strips it from the URL";
      - "sends Bearer on fetch";
      - "eventsUrl carries ?token".
    - `events.test.ts`, with a fake `EventSource`:
      - "change, deleted, error and run are dispatched";
      - "reconnect reloads" (`onReset` after a second `open`, not the first);
      - "resync reloads".
    - `store.test.ts`:
      - "event with a newer rev replaces the open diagram";
      - "event with an older or equal rev is ignored";
      - "deleted event for the open diagram closes it with a toast".
    - `theme.test.ts`:
      - "follows prefers-color-scheme when no choice is stored";
      - "toggle stores ff-theme and sets data-theme".
- [ ] **Step 2: Run** `$IN cargo test --test studio_http` and `make web-check`. Expected: FAIL.
- [ ] **Step 3: Implement** `build.rs` and `assets.rs`, the serving, the scaffold and these modules.
  - Use `vite.config.ts` `base: "/"` with assets under `/assets/`.
  - Use `tsconfig` `strict: true`.
- [ ] **Step 4: Run** `make check` (no Node, no dist: green), then `make web && make web-check`.
  - Then `$IN cargo build --release`, and check that `GET /` from the built studio returns the Vite `index.html`.
  - Then `$IN mutator src/studio/assets.rs src/studio/http.rs`.
  - Expected: all green and 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): serve the embedded editor; web app scaffold with API, events, store and theme`.

### Task 4: canvas editor (bead: new, `ferrofire-7ou.10.3`)

**Files:** Create `studio/web/src/{graph.ts, Canvas.tsx, BlockNode.tsx, Palette.tsx, Inspector.tsx, Toasts.tsx}`, plus
`graph.test.ts` and additions to `store.test.ts`. Modify `App.tsx` and `store.ts`.

**Interfaces:**
- Consumes: Task 3 `api`, `connect`, `useStore`, theme; Task 1 `ports` and `group`/`doc`; and plan 2 ops, `validate`
  and `explain`.
- Produces:
  - `graph.ts`: `toFlow(d: Diagram, ports: Ports, issues: Issue[], selected?: string) -> {nodes, edges}` and
    `nextId(d: Diagram, type: string): string` (`<type>_<n>`, the lowest free n ≥ 1). Plus op builders:
    - `addOp(type, at)`
    - `moveOp(id, at)`
    - `connectOp(conn)`, which orients In and Out handles from→to and leaves a terminal pair as drawn
    - `disconnectOp(edge)`
    - `removeOps(nodes, edges)`
    - `paramOp(id, name, text)`, which writes a number when `text` parses as a finite number, else the string;
      empty means `null`
  - `store.ts`: `edit(ops: Op[]): Promise<void>`.
    - It POSTs `{ops, base_rev}`.
    - On success it sets the rev and runs `validate` again.
    - On a 409 it reloads the diagram and adds the toast "Changed elsewhere, reloaded".
    - On a 400 it adds a toast with the API's error.
- Behaviour, as in the mockup's Editor view:
  - **Palette:** grouped by `group`, with a search filter and `doc` as the tooltip. Dragging onto the canvas sends
    `add_block`.
  - **Blocks:** each `BlockNode` has a stripe coloured by group, the id, and the type.
    - In handles sit on the left, Out on the right and Terminal on top, with `ConnectionMode.Loose`.
    - Issues show as a red outline plus the message under the block. A port issue also turns its handle red.
  - **Canvas actions:**
    - drawing a connection sends `connect`;
    - Backspace or Delete on a selection sends `remove_block` or `disconnect`;
    - drag stop sends `move`.
  - **Inspector:**
    - For a selected block: a parameter form from `ParamSpec`, committed on blur or Enter; the ports with what each
      is wired to; and an "Explain" button for each published tag of that block, showing `explain` text.
    - With nothing selected: the model's `dt`, `substeps`, `params` and `publish` list.
  - **Header:** an issue pill ("N issues", which selects the first issue's block when clicked) and a Validate button.
  - **Live sync:** an SSE change with a rev above the editor's own last rev updates the canvas and shows the toast
    "Edited elsewhere (rev N)".

- [ ] **Step 1: Write failing tests.**
  - `graph.test.ts`:
    - "toFlow makes a node per block and an edge per wire";
    - "variadic ports come from the ports map";
    - "issues mark node and handle";
    - "connectOp orients out→in even when drawn backwards";
    - "nextId skips used ids";
    - "paramOp parses numbers, keeps expressions, empties to null".
  - `store.test.ts`:
    - "a stale edit reloads" (the mock API returns 409 and then the GET);
    - "a 400 edit toasts the error and keeps the diagram".
- [ ] **Step 2: Run** `make web-check`. Expected: FAIL.
- [ ] **Step 3: Implement** the modules and components.
- [ ] **Step 4: Run** `make web-check`, then `make web` and `$IN cargo build --release`. Open the studio on `ieee9` and
  check by eye against the mockup's Editor view in both themes. Expected: tests green, and the 9-bus diagram draws
  with its wiring.
- [ ] **Step 5: Commit** `feat(studio): canvas editor with palette, wiring, inspector and live sync`.

### Task 5: simulate, live run, bundle and import in the editor (bead: new, `ferrofire-7ou.10.4`)

**Files:** Create `studio/web/src/{Plot.tsx, plot.ts, RunPanel.tsx, LivePanel.tsx, live.ts, Bundle.tsx,
ImportDialog.tsx}`, plus `plot.test.ts` and `live.test.ts`. Modify `App.tsx`, `BlockNode.tsx` and `store.ts`.

**Interfaces:**
- Consumes: Task 1 `tags`; Task 2's run routes and `run` events; plan 2 `simulate`, `bundle` and `import`.
- Produces:
  - `plot.ts`:
    - `scale(t: number[], ys: number[][], w, h) -> {x(t), y(v), ticks}`, with the y range padded 5% and flat series
      given ±1;
    - `path(t, y, sx, sy) -> string`, which skips non-finite points as gaps and decimates to at most 2 points per
      pixel column (minimum and maximum).
  - `live.ts`:
    - `controls(tags: TagInfo[]) -> Control[]`, where a binary writable tag gets a switch, an analog writable tag a
      number input (bounded when `min` and `max` are known), and read-only tags get nothing;
    - `window(history, t, seconds = 120)`;
    - `blockLabel(ports: Record<string, number>, id: string) -> string[]`, at most two `port=value` lines for the
      block's own `id.*` entries, in port order, with 4 significant digits.
  - `Plot.tsx`: a responsive SVG drawn with `ResizeObserver`, with series colours from theme variables.
- Behaviour, as in the mockup's Live run view:
  - **Simulate (bottom drawer):**
    - inputs: seconds, a timed-writes table (t, tag from `tags`, value) and a tag picker (defaults to the first two
      published analog tags);
    - Run draws one plot per selected unit group (analog together, binary apart) and lists `refused`;
    - a 422 marks the issues on the canvas.
  - **Run live:**
    - starts a run, swaps the inspector for `LivePanel` and opens the bottom drawer with rolling 120 s plots of the
      picked tags;
    - each block shows `blockLabel` values under it;
    - the header shows `● LIVE t=… · step x ms of dt ms · overruns n` and a Stop button;
    - writes come from `controls`, and every write and refusal goes to the panel's event log;
    - a diagram rev above the run's rev shows the banner "Diagram changed since start: restart to apply";
    - a `stopped` event leaves the live view with a toast giving the reason;
    - on load, if `GET /api/runs` lists the open diagram, the editor attaches to that run.
  - **Bundle menu:** `x86_64` or `aarch64` calls `bundle` and offers the returned `url` as a download link; an error
    is shown as a toast.
  - **Import:** a dialog with a name, a format (`py` or `m`) and a file input or pasted text. It calls `import`, shows
    any warnings, and opens the new diagram.

- [ ] **Step 1: Write failing tests.**
  - `plot.test.ts`:
    - "scale pads the range";
    - "flat series gets ±1";
    - "path breaks on NaN";
    - "path decimates 100k points to ≤ 2 per column".
  - `live.test.ts`:
    - "controls: binary switch, bounded analog, read-only skipped";
    - "blockLabel picks the block's own ports, two at most";
    - "window keeps 120 s";
    - "attaches to a running run on load";
    - "run stopped event leaves live view";
    - "rev above run rev shows the restart banner".
- [ ] **Step 2: Run** `make web-check`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `make web-check`, `make web` and the release build. By hand on `ieee9`:
  - Simulate 60 s with `branch-1_3-6.active=false@10` and plot `freq.hz`.
  - Run live, trip the same breaker, and watch the `sf` block label and the plot dip, then recover.
  - Expected: green tests, and the behaviour matches the mockup.
- [ ] **Step 5: Commit** `feat(studio): simulate, live run, bundle and import in the editor`.

### Task 6: browser end-to-end proof and docs (bead: new, `ferrofire-7ou.10.5`)

**Files:** Create `studio/web/playwright.config.ts` and `studio/web/e2e/{editor.spec.ts, live.spec.ts}`. Modify
`Makefile`, `docs/studio.md` and `README.md`.

**Interfaces:**
- Consumes: everything above.
- Produces `make web-e2e`, which:
  1. runs `make web`, then the release build in the container;
  2. starts the studio in the container, published on the host: `docker run -d -p 127.0.0.1:17654:7654 ... ferrofire
     studio --dir /tmp/e2e --listen 0.0.0.0:7654 --token e2e`, with `models/ieee9.yaml` copied into `/tmp/e2e`;
  3. runs `npx playwright test` (Chrome channel, base URL `http://127.0.0.1:17654/?token=e2e`);
  4. always stops the container.

- [ ] **Step 1: Write the specs.**
  - `editor.spec.ts`:
    - "build a diagram by hand": create `e2e1`, drag `constant` and `output` from the palette, wire them, set the
      constant's `value` to 3, and Validate (no issues). Then Simulate 1 s; the plot exists and the `refused` list is
      empty.
    - "agent edit appears live": with `e2e1` open, the test POSTs `ops` `[{op: "move", ...}]` with the token through
      `request`. The node moves and an "Edited elsewhere" toast shows, with no reload.
    - "issues show on the block": remove the wire, Validate, and the output block gets the red outline.
    - "dark mode": `colorScheme: "dark"` gives a dark `body` background; clicking ◐ gives a light one, which survives
      a reload.
  - `live.spec.ts`:
    - "trip a breaker live on ieee9": open `ieee9`, Run live, and turn off the `branch-1_3-6.active` switch. Within
      5 s the `sf` block label shows `hz` < 59.9 and the event log has the write. Stop; the live view closes.
    - "reattach after reload": start a run, reload the page, and the live view comes back. Stop.
    - "refused write is logged": write `generator-1_bus-2.mw` through the API; the response lists it refused, and the
      run keeps stepping.
- [ ] **Step 2: Run** `make web-e2e`. Expected: all pass. A failure blocks the task; it is never skipped.
- [ ] **Step 3: Docs.**
  - `docs/studio.md`: an "Editor" section (how to open it, with a token; the views; dark mode), a "Live run" section
    (routes, `run` events, MCP tools, limits), and the new routes and tools in the tables.
  - Drop "The editor page itself is not shipped yet".
  - `README.md`: one line on `make web` and opening the editor.
- [ ] **Step 4: Run** `make check`, `make web-check` and `make web-e2e`. Expected: all green.
- [ ] **Step 5: Commit** `test(studio): browser end-to-end proof of the editor and live run; docs`.
