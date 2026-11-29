# Studio editor: Arrange (automatic layouts)

Bead: `ferrofire-7ou.15`. Status: draft for approval. Date: 2026-11-26.

## Intent

A diagram that an agent builds, or that comes in from a MATPOWER case, lands as a grid of boxes; a person then spends
longer dragging than modelling. The user asked for automatic layouts in the editor: a **one-line diagram** for the
power system, a **hierarchical** layout as industrial automation draws control, and the others recommended: a
**process-flow (P&ID)** layout for water, **geographic** from coordinates, **group by subsystem**, and
**force-directed** as a cleanup. An agent must be able to ask for the same layouts, so the API and MCP get them too.

## Goals

1. One **Arrange** menu in the editor toolbar with six layouts: `one_line`, `layered` (left-to-right or
   top-to-bottom), `flow`, `geographic`, `subsystem`, `force`.
2. Arranging is a **one-time tidy** (my pick, the user did not object): it moves blocks once and saves their `at`
   positions; afterwards a person can drag freely. Nothing re-lays out on later edits.
3. The layouts live in the Rust core and are a workspace op, `arrange`, so HTTP, MCP and the editor share one
   implementation, one revision bump and one change event.
4. **Undo of an arrange**: the editor shows `Arranged N blocks. Undo` for 30 s; Undo puts every moved block back in
   one edit.
5. `Arrange selection`: when blocks are selected, only they move; the rest stay as anchors.
6. Deterministic: the same diagram and options always give the same positions (tests compare exact coordinates).
7. Every layout except `force` arranges a 10,000-block diagram in under 2 s on the Lima arm64 rig; `force` refuses
   more than 2,000 blocks with `force layout supports up to 2000 blocks; use one_line, layered or flow`.

## Non-goals

- Live (always-on) layout; edge routing around blocks beyond React Flow's own `smoothstep` edges.
- ISA-95 / ISA-88 plant levels (site, area, unit) as a layout key: blocks carry no such metadata. `layered` top-to-
  bottom covers the look; levels are a follow-up bead if wanted.
- Storing geographic coordinates in the diagram. `geographic` takes them in the request (below).
- A general undo/redo stack (only the arrange undo above).
- New crate or npm dependency (no dagre, ELK or d3-force).

## Anti-goals

- Losing hand placement silently: an arrange without the toast, or an Undo that misses a block.
- A layout that puts two blocks on top of each other (every layout ends with an overlap check, tested).
- Block semantics in the editor: which blocks are buses, devices, links or nodes comes from the API.

## Approaches

1. **Rust core, one workspace op (chosen, my call).** Layout code beside the diagram code; the editor and agents call
   the same op. One implementation, testable without a browser, and an agent gets layouts for free. The editor only
   sends the op and renders positions.
2. Client-side in TypeScript with a layout library (dagre or ELK). Mature algorithms, but agents get nothing, a new
   dependency, and two places would decide block roles.
3. Client-side hand-written. Same agent gap, and the algorithms would live where they are hardest to test.

## Design

### The op

`{op: "arrange", layout: "one_line" | "layered" | "flow" | "geographic" | "subsystem" | "force", ids?: [..],
direction?: "lr" | "tb", coords?: {key: [x, y]}}` in `POST /api/diagrams/{name}/ops` and the MCP `edit_diagram`
tool, plus an MCP tool `arrange_diagram` with the same fields for discoverability. It rewrites `at` of the arranged
blocks in one revision and emits one change event. `ids` limits it to those blocks (others are fixed anchors). The
response lists `moved: [{id, from, to}]`, which is what the editor's Undo replays as `move` ops.

Code: `src/model/diagram/layout.rs` (pure: `pub fn arrange(d: &Diagram, req: &ArrangeRequest) -> Result<Vec<(String,
[f64; 2])>, String>`), one module per layout under `src/model/diagram/layout/` if it grows, called from
`workspace.rs`'s op handler.

Nominal sizes (shared with the editor's rendering, pinned by a test on each side): a block is 160 x 64; a `bus` is a
bar 24 high and `max(160, 120 * devices attached)` wide; grid 20; gaps 80 between columns, 60 between rows.

### The layouts

| Layout | For | What it does |
|---|---|---|
| `one_line` | power | Buses become horizontal bars in rows: by `base_kv` descending (transmission on top), then by breadth-first distance from the slack bus over lines and transformers. Within a row, buses are ordered by the barycentre of their neighbours in the row above (4 sweeps down and up). Generators sit above their bus, loads and shunts below, spread along the bar. Lines and transformers are placed at the midpoint of their two buses, breakers on their line. Non-power blocks go to the right in a `layered` block, near what they drive. |
| `layered` | control, automation | Sugiyama: cycles broken by reversing DFS back-edges; longest-path layering along signal wires; dummy nodes for edges spanning layers; barycentre crossing reduction (4 sweeps); coordinates by median alignment then compaction. `direction` `lr` (default: inputs left, outputs right) or `tb`. |
| `flow` | water | `layered` over the fluid graph with each link's `a` upstream of its `b` (river to pool to dam and lock to lower pool, left to right). Signal blocks attach next to the block they drive or read: commands above, sensors and outputs below. |
| `geographic` | feeders with coordinates | `coords` maps a block id, or a bus `number`, to `[x, y]` (as `Buscoords.dss` gives). Coordinates are scaled to fit a 4000 x 3000 canvas keeping the aspect ratio, y up. Blocks without coordinates sit next to the bus or node they attach to; unattached ones go in a column to the right. No matching coordinate is an error: `no block matches the given coordinates`. The editor's dialog takes a pasted or uploaded `name,x,y` table. |
| `subsystem` | mixed diagrams | Blocks split by registry group: grid (`power`, `frequency`), plant (`water`), controls (`signal`, `control`). Each region is laid out with its own layout (`one_line`, `flow`, `layered`), regions placed left to right with a 200 gap. The editor can draw a labelled box around each region (a view toggle computed from the current positions and the API's groups, so it stays right after a drag; nothing extra is stored). |
| `force` | cleanup | Fruchterman-Reingold, 300 iterations, ideal edge length 200, starting from the current positions (blocks without `at` start on a circle by index), snapped to the grid. Up to 2,000 blocks. |

Every layout ends by resolving overlaps (push apart along the row or column) and snapping to the grid.

### Editor

- Toolbar **Arrange** menu: the six layouts, `layered` with an LR/TB choice, `geographic` opening the coordinates
  dialog. With a selection the menu reads `Arrange selection`.
- After the op: fit the view, toast `Arranged N blocks. Undo` (30 s).
- A `bus` renders as a bar of the nominal size (it did not before); electrical wires draw as `smoothstep`. Fluid and
  signal wires keep their look.
- View toggle `Show subsystems` draws the region boxes.

## Acceptance

1. Each layout has a Rust test on a small hand-made diagram asserting exact positions and no overlaps, plus:
   ieee9 `one_line` puts the 3 generator buses in one row above the rest and every generator above its bus;
   `layered` on a governor/AGC loop orders input to output left to right; `flow` on the lock-and-dam example puts
   the upper pool left of the chamber and the chamber left of the lower pool (if plan 5a has landed, else a small
   water diagram); `geographic` reproduces the relative order of given coordinates; `subsystem` keeps every group in
   its own non-overlapping region; `force` reduces total edge length versus a scrambled start.
2. `ids` moves only the given blocks; unknown ids, an unknown layout, `coords` on a non-geographic layout and more
   than 2,000 blocks for `force` are 422s naming the problem.
3. Performance: a generated 10,000-block power diagram arranges with each layout but `force` in under 2 s
   (`#[ignore]` test, Lima rig).
4. Same input, same output, across runs.
5. Editor (Playwright): import ieee9, Arrange > One-line, every bus is a bar and no two blocks overlap; Undo restores
   the previous positions exactly; an agent's MCP `arrange_diagram` shows live on the canvas.

## Settled after the builder check (my calls)

1. **One-line spacing**: `one_line` uses its own row pitch derived from the sizes, not the 60 row gap: per bus row a
   generator band (64) and 30 above the bar, the bar (24), 30 and a load band (64) below, then 60, a band for lines and
   transformers (64) at the midpoint of their buses, and 60 to the next bus row. A breaker is not wired to its line (it
   names it in `on`), so it sits beside its line, 20 to the right. Tests assert coordinates from this formula. No slack
   bus, or several: the first bus by `number` is the root.
2. **Bus bars and their handles**: the registry gains a presentation hint `shape: "bar"` on `bus` (served by
   `/api/blocks`, so the editor still takes it from the API). A bar draws its one terminal `t` as two handles, top and
   bottom; graph.ts picks the bottom one for a wire whose other end sits below the bar. The wire in the diagram stays
   `bus.t`; no new port, no validator change.
3. **Undo of a block that had no `at`**: `moved[].from` is `null` for it; the editor's Undo moves it back to where the
   editor drew it before (its fallback spot), which is what the person saw. "Restores exactly" means the same picture.
4. **Op result**: `Workspace::edit` returns the `moved` list alongside `rev` when an arrange ran; HTTP `ops` and MCP
   `edit_diagram` include it then and only then.
5. **Flow direction** applies to links with `a` and `b` (valves, gates, weir, turbine); a direct tank-to-tank wire
   has no direction and keeps wire order. Shunts are not blocks; `one_line` has none to place.
6. **One-line rows (refined while planning)**: within a voltage level, generator buses take the first row and the
   other rows follow by breadth-first distance from them (the slack alone when no bus has a generator), so ieee9, all
   at 345 kV, draws generators on top as it is usually drawn.
7. **`one_line` is not grid-snapped**: the pinned offsets (generator to bar 94, row pitch 396) are not multiples of the
   20 grid, so `one_line` only gets the overlap push, always to the right (it ignores `direction`).
8. **Arrange selection** needs multi-select in the editor (today one selected id); it uses React Flow's selection.

## Left to the builder

Internal module split; the exact barycentre tie-breaks (deterministic); toast styling within the existing theme; how
the coordinates dialog parses whitespace or comma separators.
