# Studio editor Arrange (automatic layouts) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An `arrange` workspace op with six layouts (`one_line`, `layered`, `flow`, `geographic`, `subsystem`,
`force`), reachable from HTTP, MCP and an Arrange menu in the editor, with Undo.

**Architecture:** Pure layout code in `src/model/diagram/layout.rs` (plus `layout/` submodules) computes new `at`
positions from a `Diagram`; `workspace.rs` applies them as one revisioned edit and returns what moved. The editor sends
the op, renders buses as bars from an API hint, and replays `moved` for Undo.

**Tech Stack:** Rust (no new crate); React 19 + `@xyflow/react` 12 (no new npm package); Vitest, Playwright.

**Spec:** `docs/superpowers/specs/2026-11-26-editor-layouts-design.md` (with its "Settled" section).

**Builds on:** plans 2, 3 and 5a on branch `studio-server`, worktree `/Users/ryanadams/git/ferrofire-wt-server`.
Start after the plan 5a Workflow has finished; rebase `studio-server` on `studio` first so this plan is in the tree.

## Global Constraints

- Rust only in the container:
  `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux ff-rust:22.04"`.
  Node only on the macOS host.
- Rust tasks: `make check` green, then `$IN mutator <files>` with 0 survivors. Web tasks: `make web-check` and
  `make web-e2e` green.
- No new crate or npm dependency. No change to diagram semantics, compile, validation, datagram v1 or REP.
- Sizes, pinned on both sides: block 160 x 64; `bus` bar 24 high, `max(160, 120 * terminal wires on bus.t)` wide;
  grid 20; column gap 80; row gap 60 (`one_line` uses its own pitch, below).
- Deterministic: ties break by block order in `d.blocks`; no hash-map iteration order reaches the output.
- Error copy is verbatim from this plan; tests assert it with `contains`.
- Beads in headings; the agent claims, the orchestrator closes. Stage by path; conventional commits ending
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; never push.

## Review Focus

1. **Arranging a diagram that does not validate** (a dangling wire, a block mid-edit, an unknown type): wires that do
   not resolve are ignored and the rest is laid out; never an error or panic. Test
   `arrange_tolerates_an_invalid_diagram`, task 1.
2. **Disconnected pieces** (two islands, a stray constant): components are laid out side by side left to right in
   block order, never stacked on each other. Test `components_sit_side_by_side`, task 1.
3. **An edit between Arrange and Undo** (an agent moved a block): Undo sends the arrange's returned `rev` as
   `base_rev`; a 409 shows `Can't undo: the diagram changed since it was arranged` and changes nothing. Test
   `undo_refuses_after_another_edit` (Vitest), task 5.
4. **Degenerate coordinates**: all coordinates equal, one coordinate, NaN or infinity in `coords`: no division by
   zero; non-finite entries are a 422 `coords for {key} must be finite numbers`; zero extent places the matched blocks
   in a row. Test `geographic_degenerate_coords`, task 3.
5. **Empty and tiny diagrams**: 0 or 1 block arranges to `moved: []` or one position, for every layout. Test
   `every_layout_handles_tiny_diagrams`, task 3.

---

### Task 1: the `arrange` op, `layered`, overlap settling, HTTP and MCP (bead `ferrofire-7ou.15.1`)

**Files:** Create `src/model/diagram/layout.rs`; Modify `src/model/diagram/mod.rs` (`pub mod layout`),
`src/studio/workspace.rs` (`Op::Arrange`, `edit` result), `src/studio/http.rs`, `src/studio/mcp.rs`,
`docs/studio.md`; Test `tests/layout.rs` (new), `tests/studio_http.rs`, `tests/studio_mcp.rs`.

**Interfaces:**
- Produces in `layout.rs`:
  - `#[serde(rename_all = "snake_case")] pub enum Layout { OneLine, Layered, Flow, Geographic, Subsystem, Force }`;
  - `#[serde(rename_all = "lowercase")] pub enum Direction { Lr, Tb }` (default `Lr`);
  - `pub struct ArrangeRequest { pub layout: Layout, pub ids: Option<Vec<String>>, pub direction:
    Option<Direction>, pub coords: Option<BTreeMap<String, [f64; 2]>> }` (`Deserialize`, `Serialize`);
  - `pub fn arrange(d: &Diagram, req: &ArrangeRequest) -> Result<Vec<(String, [f64; 2])>, String>`: only blocks
    whose position changes;
  - `pub fn size(d: &Diagram, b: &Block) -> [f64; 2]` and consts `BLOCK_W, BLOCK_H, BAR_H, GRID, COL_GAP, ROW_GAP`;
  - `fn layered(d: &Diagram, nodes: &[usize], edges: &[(usize, usize)], dir: Direction) -> Vec<[f64; 2]>`
    (reused by `one_line`, `flow` and `subsystem`);
  - `fn settle(placed: &mut [(usize, [f64; 2])], fixed: &[(usize, [f64; 2])], d: &Diagram)`: snap to `GRID`, then
    push overlapping blocks right (LR) or down (TB) until no two rectangles intersect; fixed blocks never move.
- Produces in `workspace.rs`: `Op::Arrange(ArrangeRequest)` (serde `op: "arrange"`, fields flattened);
  `pub struct Moved { pub id: String, pub from: Option<[f64; 2]>, pub to: [f64; 2] }`;
  `Workspace::edit` returns `Edited { rev: u64, moved: Option<Vec<Moved>> }` (`moved` set only when an arrange ran).
- HTTP `POST /api/diagrams/{name}/ops` response `{rev}` gains `moved` when present; MCP `edit_diagram` likewise;
  new MCP tool `arrange_diagram {name, base_rev, layout, ids?, direction?, coords?}`.

- [ ] **Step 1: Failing tests** (`tests/layout.rs` builds small diagrams in code; positions compared exactly):

```rust
#[test] fn layered_orders_input_to_output() // input -> gain -> sum -> output: x strictly increasing, equal y
#[test] fn layered_tb_stacks_downward() // same chain, Direction::Tb: y increasing, equal x
#[test] fn layered_breaks_cycles() // pid -> lag -> back to pid.in2: arranges, every block placed, no overlap
#[test] fn layered_reduces_crossings() // a hand-made K(2,2)-with-crossing input arranges to 0 crossings
#[test] fn arrange_tolerates_an_invalid_diagram() // dangling wire + unknown type: Ok, all known blocks placed
#[test] fn components_sit_side_by_side() // two chains: second chain's min x > first chain's max x + COL_GAP
#[test] fn ids_move_only_those_blocks() // ids [b, c]: a and d unchanged; b, c keep their bounding box's top-left
#[test] fn settle_leaves_no_overlap_and_snaps() // 20 random rectangles: no intersections, all on the 20 grid
#[test] fn same_input_same_output() // arrange twice -> identical Vec
#[test] fn bus_bar_size() // bus with 3 terminal wires: size == [360, 24]; with 0: [160, 24]
```

  `tests/studio_http.rs`: `arrange_op_moves_and_reports` (`moved` has `from`/`to`; GET shows new `at`; one rev bump);
  `arrange_errors_are_422` with `unknown block `zz` in ids`, `coords only apply to the geographic layout`, an
  unknown layout name; `arrange_with_stale_rev_is_409`. `tests/studio_mcp.rs`: `arrange_diagram_tool`.

- [ ] **Step 2: Run, expect failure** — `$IN cargo test --test layout --test studio_http --test studio_mcp`.

- [ ] **Step 3: Implement** `layered` as the spec says: DFS back-edges reversed; longest-path layering; dummy nodes on
  long edges; 4 down/up barycentre sweeps (ties by block order); x from layer (`layer * (BLOCK_W + COL_GAP)`), y by
  order then median alignment and compaction; components placed left to right. With `ids`, lay out the induced
  subgraph, translate it to the selection's old bounding-box top-left, settle against the others as fixed.

- [ ] **Step 4: Plumbing**: `Op::Arrange` in the op handler; `moved` from old `at` (`None` when absent); 422 for
  layout errors through the existing op error path; MCP tool and docs (`docs/studio.md`: the op, the tool, every
  message).

- [ ] **Step 5: Pass**; `make check`; mutator on `src/model/diagram/layout.rs src/studio/workspace.rs
  src/studio/http.rs src/studio/mcp.rs`.

- [ ] **Step 6: Commit** — `feat(studio): arrange op with a layered layout`.

### Task 2: `one_line` and the bus bar hint (bead `ferrofire-7ou.15.2`)

**Files:** Create `src/model/diagram/layout/one_line.rs`; Modify `src/model/diagram/mod.rs` (`BlockType` gains
`#[serde(skip_serializing_if = "Option::is_none")] pub shape: Option<&'static str>`, `Some("bar")` on `bus` only),
`layout.rs`; Test `tests/layout.rs`, `tests/studio_http.rs` (`/api/blocks` shows `shape: "bar"` on bus only).

**Interfaces:**
- Consumes: `layered`, `settle`, `size`.
- Produces: `fn one_line(d: &Diagram, nodes: &[usize]) -> Vec<(usize, [f64; 2])>`.

- [ ] **Step 1: Failing tests:**

```rust
#[test] fn one_line_ieee9() // import_case(case9): buses 1, 2, 3 (generators) share the top row; 4, 6, 8
    // (their step-up neighbours) the next; 5, 7, 9 the third;
    // each generator's y + BLOCK_H + 30 == its bus's y; each load's y == its bus y + BAR_H + 30; no overlaps
#[test] fn one_line_rows_by_kv_then_distance() // 3 buses 230 kV and 2 at 13.8 kV via a transformer:
    // 230 kV rows above 13.8 kV rows; within a kV, generator buses first, then rows by BFS distance from them
#[test] fn one_line_line_at_midpoint() // a line between buses at x 0 and 400: line x centred between their centres,
    // y in the band between their rows
#[test] fn one_line_breaker_beside_its_line() // breaker.x == line.x + BLOCK_W + 20, same y
#[test] fn one_line_no_generator_uses_slack_then_first_bus() // no generator: the slack is the root; no slack
    // either: the lowest `number`
#[test] fn one_line_puts_controls_right() // governor + agc: min x > max x of every power block + COL_GAP
```

- [ ] **Step 2: Run, expect failure.**

- [ ] **Step 3: Implement.** Row pitch per bus row, from the spec's Settled 1: generator band 64, 30, bar 24, 30,
  load band 64, 60, line band 64, 60. Rows: `base_kv` descending; within a kV, every bus with a generator in the first row, then multi-source BFS
  distance from them over lines and transformers (`a`/`b` terminals). This draws ieee9 the classic way, generators on
  top, and is a refinement of the spec's "distance from the slack" (recorded in the spec's Settled section). Within a row, barycentre of neighbours in the row above (4 sweeps down and up).
  Generators and loads spread along their bar in block order. Lines and transformers at the midpoint of their two
  buses' centres in the band below the upper bus. Breakers found by `on`. Non-power blocks: `layered` to the right.

- [ ] **Step 4: Pass**; `make check`; mutator on the changed files.

- [ ] **Step 5: Commit** — `feat(studio): one-line layout for power diagrams`.

### Task 3: `flow`, `geographic`, `subsystem`, `force`, and scale (bead `ferrofire-7ou.15.3`)

**Files:** Create `src/model/diagram/layout/{flow,geographic,subsystem,force}.rs`; Modify `layout.rs`; Test
`tests/layout.rs`.

**Interfaces:**
- Consumes: `layered`, `one_line`, `settle`, `size`; registry `group`.
- Produces: the four layout functions, same shape as `one_line`.

- [ ] **Step 1: Failing tests:**

```rust
#[test] fn flow_runs_upstream_to_downstream() // models/lock-and-dam.yaml: upper_pool.x < chamber.x < lower_pool.x;
    // every command input above the block it drives, every output block below the block it reads
#[test] fn geographic_keeps_relative_order() // 4 buses with coords: x order and y order (y up) preserved;
    // fit inside 4000 x 3000; a load sits beside its bus; keys by block id or bus `number` both match
#[test] fn geographic_degenerate_coords() // all equal -> one row; NaN -> 422 text `coords for b1 must be finite numbers`;
    // no key matches -> `no block matches the given coordinates`; missing coords -> `geographic layout needs coords`
#[test] fn subsystem_regions_do_not_overlap() // ieee9 + governors + a water tank: bounding boxes of grid, plant,
    // controls are disjoint, left to right in that order, 200 apart
#[test] fn force_shortens_edges() // a scrambled 50-block diagram: total wire length after < 0.7 x before; no overlap
#[test] fn force_refuses_big_diagrams() // 2001 blocks: `force layout supports up to 2000 blocks; use one_line, layered or flow`
#[test] fn every_layout_handles_tiny_diagrams() // 0 and 1 block, each layout: Ok, no panic
#[test] #[ignore] fn ten_thousand_blocks_under_two_seconds() // generated 10,000-block radial power diagram:
    // one_line, layered, flow (its signal part), subsystem, geographic (generated coords) each < 2 s, prints times
```

- [ ] **Step 2: Run, expect failure.**

- [ ] **Step 3: Implement** per the spec table: `flow` = `layered` over fluid links (`a` upstream of `b`) then signal
  blocks attached above or below; `geographic` scales to 4000 x 3000 keeping aspect, y up, unmatched blocks beside
  their attached bus or node, else in a column to the right; `subsystem` = groups grid (`power`, `frequency`), plant
  (`water`), controls (`signal`, `control`), each with its own layout, regions left to right 200 apart;
  `force` = Fruchterman-Reingold, 300 iterations, ideal length 200, start from current `at` (absent: circle by index),
  temperature linear to 0, then `settle`.

- [ ] **Step 4: Pass**; run the ignored scale test in release on the Lima rig or the container and report times;
  `make check`; mutator on the changed files.

- [ ] **Step 5: Commit** — `feat(studio): flow, geographic, subsystem and force layouts`.

### Task 4: the editor (bead `ferrofire-7ou.15.4`)

**Files:** Modify `studio/web/src/api.ts` (`Op` gains `arrange`; `BlockType.shape`; ops response `moved`),
`Canvas.tsx` (multi-select; electrical wires as `smoothstep`), `BlockNode.tsx` (bar rendering with top and bottom
handles for `t`), `graph.ts` (`size()` mirroring Rust; pick the bottom handle when the other end is below the bar),
`store.ts` (arrange and undo), the toolbar component plan 3 created, `theme.css`; Create `ArrangeMenu.tsx`,
`CoordsDialog.tsx`; Test Vitest specs beside them, `studio/web/e2e/layout.spec.ts`.

**Interfaces:**
- Consumes: the task 1 op and response; `/api/blocks` `shape` and `group`.

- [ ] **Step 1: Failing tests:**
  - Vitest: `size_matches_rust` (bus with 3 terminal wires `[360, 24]`, a block `[160, 64]`);
    `bar_wire_uses_bottom_handle_when_below`; `undo_replays_moved` (one `ops` call with `move` per moved block and
    `base_rev` = the arrange's rev; `from: null` moves to the spot the canvas drew); `undo_refuses_after_another_edit`
    (409 shows `Can't undo: the diagram changed since it was arranged`); `coords_dialog_parses` (`bus_1, 10, 20`,
    `bus_1 10 20` and `650 10 20` all parse; a bad line is reported with its number).
  - Playwright `layout.spec.ts`: import ieee9; Arrange > One-line: every bus renders as a bar, no two node rectangles
    intersect; Undo: every node back at its old position; an MCP `arrange_diagram` call (through the API from the
    test) moves the canvas live; Show subsystems draws one box per group present.
- [ ] **Step 2: Run, expect failure** — `make web-check`, `make web-e2e`.
- [ ] **Step 3: Implement.** Menu items: One-line, Layered (left to right), Layered (top to bottom), Process flow,
  Geographic..., By subsystem, Force-directed; with a multi-selection the label is `Arrange selection`. After an
  arrange: fit view and toast `Arranged N blocks. Undo` for 30 s. `Show subsystems` is a view toggle drawing labelled
  boxes from current positions and API groups; nothing stored.
- [ ] **Step 4: Pass**; screenshot ieee9 one-line and lock-and-dam flow in both themes and fix what is clearly off.
- [ ] **Step 5: Commit** — `feat(studio): Arrange menu with undo, bus bars and subsystem boxes in the editor`.
