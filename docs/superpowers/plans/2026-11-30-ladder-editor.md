# Ladder Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Studio draws a plc program as a textbook ladder, edits it by clicking, shows power flowing while the model runs, lets the user force inputs, and imports and exports PLCopen TC6 from the same dialog.

**Architecture:** The stored program stays rungs of series elements and parallels. `ladder.ts` is a pure function `Program -> layout` keyed by a path string shared with Rust; every edit is a pure `Program -> Program` sent as one `set_program` op. The server computes live data: `ladder::lower` adds one expression output per element carrying the power it already builds, and `RunEvent` gains an additive `ladder` map read the way `ports` is. Forcing is two ordinary input tags per `%I` variable, so the existing run-writes path is reused.

**Tech Stack:** Rust (`src/model/diagram/ladder.rs`, `tc6.rs`, `src/studio/run.rs`), TypeScript/React/SVG (`studio/web`, vitest, Playwright already a devDependency). No new dependency.

**Spec:** `docs/superpowers/specs/2026-11-30-ladder-editor-design.md` (its "Builder questions, settled" section is binding; this plan says "settled" for it). Epic bead `ferrofire-a7r`.

## Global Constraints

- No cargo on the host: every cargo command runs in `ff-rust` (`$IN cargo test --test ladder`). Gates: `make check IN="$IN"` and `npm run check` in `studio/web` (`make web-check`) when web code changes.
- "Any change to the published bytes of an existing model, or to an existing test bound": out. Every model addition is optional and skipped when absent (`desc` is `skip_serializing_if` none; `ladder` on `RunEvent` skipped when empty; `ferrofire check` output for the tank example must not change).
- The browser holds no block semantics: it knows the shape of the program tree and nothing about what a scan computes. The server's `ladder::check` is the final arbiter; the client's rules only make invalid programs unreachable by clicking.
- A second program representation is out; no free drag-and-draw wiring, no typed mnemonics, no online edit, no REAL/STRING, no change to scan semantics, no new frontend dependency.
- Paths are 0-based everywhere, display adds 1 (`r0` is "Rung 001"): element `r2.1`; element in a leg `r2.1.0.3` (rung 2, element 1, leg 0, element 3); slots `r2.s1` (gap before element 1), `r2.s<len>` tail, empty rung `r2.s0`, in a leg `r2.1.0.s2`. Rust and TypeScript use the same strings.
- Power keys are `P.pw.<path>`; the wire into element N+1 is lit iff N's power-out is 1 (rail = 1); a variable or instance named `pw` is refused by the lowering with a clear message.
- One run per diagram; the drawing during a run shows the program the run started with; editing is disabled while running.
- Force tags are `<blockid>.force.<var>` and `<blockid>.forceval.<var>`, declared only when compiled for a studio run (not `check`, `bundle`, `simulate`). Forces last only for the run. Hardware outputs are never driven.
- Numbers from a standard or paper are cited; anything not found in a source read is marked `unverified` (the TC6 `documentation` element in particular, bead `ferrofire-d5o`).
- Screenshots: 2x PNG via Playwright plus crops (project rule). Colour: existing theme CSS variables; energized wire is a thicker stroke, forced is an `F` glyph, so the drawing reads in greyscale.
- Mutation: scoped `$IN mutator --lines ...` per changed `src/` Rust file, 0 survivors, `.mutate.lock` held while it runs.
- Commits: explicit paths, conventional subject, plain-English body with numbers, `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, no claude.ai links, never push, never `--no-verify`. Three stacked PRs, one squashed commit each: (1) Tasks 1-3, (2) Tasks 4-5, (3) Tasks 6-7.

## Review Focus

1. A program with no `desc`, or a diagram with no plc block, serialises and draws exactly as before (no extra line, no `ladder` key, same bytes): pinned in Tasks 1 and 4.
2. A program the editor would not produce (JSON-written or imported: coil mid-rung, a parallel in a parallel, empty leg, empty rung) draws faithfully in place and stays deletable and editable: Tasks 2 and 5.
3. Deleting the last element of a leg, flattening a one-leg parallel, deleting the only rung, and moving the first rung up never yield an invalid or undrawable program: Task 5 invariant test.
4. A plc input forced while its wire is also driven: the forced value wins, clearing returns the wire value the same scan; forcing a non-input is refused with a reason, not silently ignored: Task 6.
5. A TC6 file with a pou named `Main`, a non-LD pou, or an unsupported address: the dialog shows the importer's message under "outside the supported ladder subset" and the program is unchanged: Task 7.

---

### Task 1: Per-element power and the `ladder` map on `RunEvent`

**Files:**
- Modify: `src/model/diagram/ladder.rs` (`Scan::series`, `Scan::node`, `Scan::parallel`, `solve`, `plc`, `check`)
- Modify: `src/studio/run.rs` (`RunEvent`, `Probe`, `Runs::start`)
- Test: `tests/ladder.rs`, `tests/studio_run.rs`
- Modify: `docs/ladder.md` (new "Editor and live view" section, live-data part), `docs/studio.md` (`RunEvent` paragraph)

**Interfaces:**
- Consumes: `Scan::node(&mut self, n, p) -> Result<String,String>` (power string in, out); `emit(name, expr) -> symbol`; held symbols `P.v.<var>`, `P.i.<var>`, `P.t.<inst>.acc|q|et|cv|in`.
- Produces: `Scan::series(&mut self, nodes: &'a [Node], p: String, base: &str)` where element `i` has path `format!("{base}.{i}")`; rung base is `r{n}`, leg `l` of element `e` is `{path_of_e}.{l}`. For each element and parallel an output `P.pw.<path>` (analog, 0 or 1). `RunEvent.ladder: BTreeMap<String, f64>` with `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`, keys `P.<var>` (all variables, inputs included), `P.<inst>.Q`, `P.<inst>.ET` (timers), `P.<inst>.CV` (counters), `P.pw.<path>`. TS side: `RunEvent.ladder?: Record<string, number>` in `studio/web/src/api.ts`.

- [ ] **Step 1: Failing tests.** In `tests/ladder.rs`, `power_follows_the_hand_trace`: the tank example's seal-in rung stepped scan by scan; assert `P.pw.r0.0..` equal the hand trace already in that file for each scan, and `power_between_scans_matches_held` compares the per-element outputs mid-scan with the held-variable result (settled "scan gating": expressions first, `follow` gating only if this fails). `pw_name_refused`: a variable named `pw` fails `check` naming the variable. `no_extra_outputs_without_plc`: a diagram with no plc block compiles to the same `Doc` outputs as before. In `tests/studio_run.rs`, `run_event_carries_ladder_map`: start a run of the tank example, the event has keys `P.<var>` for every var, `P.t1.ET` for a timer, `P.pw.r0.0`; and `run_event_without_plc_has_no_ladder_key` asserts the JSON has no `ladder` field.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test ladder --test studio_run` fails to compile or asserts missing keys.
- [ ] **Step 3: Implement the lowering.** Thread `base` through `series`/`parallel`; after each element `emit`/push an output `P.pw.<path>` = the power string `node` returns (a parallel's own path is the joined power, legs use their leg bases). Use `out_def(Kind::Analog, ...)` via `s.doc.outputs`. Refuse `pw` in `check`.
- [ ] **Step 4: Implement the probe.** `Probe` gains `ladder: Vec<(String,String)>` (key, compiled symbol) built from the diagram's plc blocks next to `out_ports`; `event()` fills `ladder` with `Model::peek`. Held and latched symbols are what `peek` reads for `P.<var>`; timer members map `ET` to `P.t.<inst>.et`, `Q` to `.q`, CV to `.cv`.
- [ ] **Step 5: Measure the cost.** Time `Model::compile` and per-step time on the tank example and on a generated 200-rung program, before and after, in `tests/ladder.rs` as a printed `#[ignore]` test; record the numbers in the commit body. If power outputs are built only for a run (flag set by `Runs::start` through `actions::load`), say so in `docs/ladder.md`; if the cost is not visible leave them always on. If per-element power proves too costly, take the settled fallback (variable and instance values only) and say so in the commit and PR as a deviation.
- [ ] **Step 6: Docs.** `docs/ladder.md` "Editor and live view": the `ladder` map, key forms, power semantics (settled: contact heavy iff its variable is true, wire lit iff power-out, coil lit iff power-in, parallel path is the joined power). `docs/studio.md` `RunEvent` paragraph gains `ladder`.
- [ ] **Step 7: Run to see them pass.** `$IN cargo test --test ladder --test studio_run` passes; `make check IN="$IN"` green; `ferrofire check` output for the tank example unchanged (diff it against the pre-change output).
- [ ] **Step 8: Mutation and commit.** `$IN mutator --lines ... src/model/diagram/ladder.rs` and `src/studio/run.rs` on the new-side lines, 0 survivors; `git add` the files above; `feat: publish per-element power and live ladder values on the run event`.

### Task 2: Ladder drawing in SVG (static)

**Files:**
- Modify: `studio/web/src/ladder.ts` (replace `layoutRungs` with the cell layout; keep `parseProgram`), `studio/web/src/LadderDialog.tsx`, `studio/web/src/theme.css`, `studio/web/src/api.ts` (add `desc?: string` to `Var`, `ladder?` to `RunEvent`)
- Test: `studio/web/src/ladder.test.ts`, `studio/web/e2e/ladder.spec.ts` (new)
- Modify: `docs/studio.md` (replace the "read-only SVG ... no live power flow yet" paragraph with the drawing description)

**Interfaces:**
- Consumes: `Program`, `Node`, `Var` from `api.ts`.
- Produces: `layout(p: Program): Layout` with `Layout = { width: number; height: number; rungs: RungBox[]; cells: Cell[]; wires: Wire[] }`; `Cell = { path: string; kind: "contact"|"coil"|"timer"|"counter"|"compare"|"move"|"math"|"slot"; x; y; w; h; lines: string[] /* description, tag, address; a missing field omits its line */; nc?: boolean; mode?: "set"|"reset"; pins?: string[]; label: string /* aria-label */ }`; `pathOf`/`parsePath(path: string): {rung: number; steps: number[]; slot?: number}` as the single place the scheme lives. `ladderLabel(cell): string` ("Rung 2, contact start, normally open, address %IX0.0").

- [ ] **Step 1: Failing tests** in `ladder.test.ts`: `paths_follow_the_scheme` (seal-in: `r0.0.0.0`, `r0.0.1.0`, `r0.1`, `r0.2`), `slots_follow_the_scheme` (`r0.s0`, `r0.s3`, `r0.0.1.s1`, empty rung `r1.s0`), `parsePath_roundtrips`, `cell_width_fixed_box_two_cells_parallel_widest_leg` (contact w = 1 cell, timer w = 2 cells, parallel padded with wire to its widest leg, rung height is the sum of leg heights), `coil_at_tail_aligns_to_right_rail`, `odd_shapes_drawn_in_place` (coil mid-rung, empty leg, nested parallel: same cells, no reshaping), `no_desc_draws_two_lines`, `rung_numbers_start_at_001`. A render test (`react-dom/server` or the existing test style) asserts the SVG has `Rung 001`, a left and a right rail, `-| |-` as two verticals and a slash for NC, S and R in coils, vertical connectors for a parallel.
- [ ] **Step 2: Run to see them fail.** `cd studio/web && npx vitest run src/ladder.test.ts`.
- [ ] **Step 3: Implement `layout`** per the settled layout rules (fixed cell width, one cell per series element, box two cells wide and as tall as its pins). Pin names come from the node kind only as labels (`IN`, `PT`, `Q`, `ET`; `CU`/`CD`, `PV`, `R`/`LD`, `CV`); no semantics.
- [ ] **Step 4: Implement the drawing** in `LadderDialog.tsx`: SVG with rails, numbered rungs, symbols (`-| |-`, `-|/|-`, `-( )-`, `(S)`, `(R)`), description/tag/address text stacked above each element, boxes with pins, vertical connectors. Dialog layout per the spec: toolbar slot (empty for now), drawing, status line, "Advanced: JSON" disclosure holding the existing textarea and Apply. Wide dialog (modal stays).
- [ ] **Step 5: e2e.** `e2e/ladder.spec.ts` opens the seal-in example and a timer rung, saves 2x PNGs plus crops under `test-results/` (not committed); a human or reviewer judges them against a textbook ladder. Doc: how to run it (`make web-e2e`) in `docs/studio.md`.
- [ ] **Step 6: Run to see it pass.** `npm run check` in `studio/web` green; e2e spec runs and writes the PNGs.
- [ ] **Step 7: Commit.** `git add` the listed files; `feat: draw plc programs as a ladder with rails, rungs and symbols`.

### Task 3: Live power flow in the drawing

**Files:**
- Modify: `studio/web/src/store.ts` (keep the program the run started with), `studio/web/src/LadderDialog.tsx`, `studio/web/src/ladder.ts`, `studio/web/src/theme.css`
- Test: `studio/web/src/ladder.test.ts`, `studio/web/src/store.test.ts`, `studio/web/e2e/ladder.spec.ts`
- Modify: `docs/studio.md` (live view, the stopped-run behaviour), `docs/ladder.md` (reading the picture)

**Interfaces:**
- Consumes: Task 1 `RunEvent.ladder`, Task 2 `layout`, `Cell.path`.
- Produces: `live(layout: Layout, ladder: Record<string, number>, block: string): LiveView` with `LiveView = { wireOn: Set<string> /* wire into the cell at path */; contactTrue: Set<string>; coilLit: Set<string>; values: Record<string, string> /* path -> "ET 3200 ms" or "CV 4" */ }`. Store: `state.runProgram?: Program` set when Run starts, cleared when the run ends; `LadderDialog` draws `runProgram ?? local copy` while a run is live.

- [ ] **Step 1: Failing tests:** `live_wire_into_next_cell_follows_power_out` (rail lit; after a cell with power 0 the next wire is off), `contact_true_independent_of_power`, `coil_lit_iff_power_in` (also for S and R), `parallel_join_uses_its_own_path`, `timer_et_and_counter_cv_shown`, `missing_keys_draw_unlit` (no `ladder` map: nothing lit, no crash), `drawing_uses_run_program` (store test: edit after Run does not change the drawn program).
- [ ] **Step 2: Run to see them fail** (`npx vitest run`).
- [ ] **Step 3: Implement `live`** as set lookups over the path strings; no evaluation. Energized wire gets a thicker stroke class, lit coil a filled body, true contact a heavier stroke; text values near timers and counters.
- [ ] **Step 4: Wire the dialog** to `state.run.ladder` and the block id of the plc block that owns the program; edit toolbar slot shows "Stop the run to edit".
- [ ] **Step 5: e2e.** Mid-run 2x PNG of the tank example with at least one lit rung and a live timer ET; assert in the spec that a lit-wire element exists.
- [ ] **Step 6: Gate and commit.** `npm run check`; `make web-e2e`; `feat: show live power flow, timer ET and counter CV in the ladder drawing`.

**As built (task 3):** the store keeps `runPrograms: Record<string, Program>` (one snapshot per plc block, taken when Run starts) instead of a single `runProgram`; `LiveView` has an extra `fromOn` set (a cell's own power-out lights its right lead); `LivePanel` gets a "View ladder <block>" button. The mid-run PNG shows `ET 0 ms` (the tank timer is idle in the example); a changing ET is covered by the `timer_et_and_counter_cv_shown` unit test only.

### Task 4: `desc` on variables, TC6 round trip

**Files:**
- Modify: `src/model/diagram/ladder.rs` (`Var.desc`), `src/model/diagram/tc6.rs` (`read_var`, the exporter), `studio/web/src/api.ts` (already has `desc?`)
- Test: `tests/ladder.rs`, `tests/tc6.rs`, `tests/studio_workspace.rs`
- Modify: `docs/ladder.md` (TC6 section: description mapping, marked unverified)

**Interfaces:**
- Produces: `Var { ..., #[serde(default, skip_serializing_if = "Option::is_none")] pub desc: Option<String> }`; export writes `<documentation><xhtml xmlns="http://www.w3.org/1999/xhtml">text</xhtml></documentation>` under `variable`, import reads that form and a bare `<documentation>text</documentation>`.

- [ ] **Step 1: Failing tests:** `no_desc_keeps_bytes` (tank example YAML and TC6 export byte-identical to a committed snapshot taken before the change), `desc_roundtrips_yaml`, `desc_roundtrips_tc6_both_forms`, `desc_via_set_program` (the `set_program` op stores it and `GET` returns it).
- [ ] **Step 2: Run to see them fail** (`$IN cargo test --test ladder --test tc6 --test studio_workspace`).
- [ ] **Step 3: Implement.** Add the field everywhere `Var` is built (compiler lists them); export only when `Some`; both parse forms; a comment on the element name marking it `unverified` until `ferrofire-d5o`'s real file arrives.
- [ ] **Step 4: Gate.** `make check IN="$IN"`; mutator on the new lines of `ladder.rs` and `tc6.rs`, 0 survivors.
- [ ] **Step 5: Commit.** `feat: optional description on ladder variables, carried through TC6`.

### Task 5: Click-to-edit

**Files:**
- Create: `studio/web/src/ladderEdit.ts` (pure edit functions, tag proposals, mirrored checker), `studio/web/src/TagPicker.tsx`
- Modify: `studio/web/src/LadderDialog.tsx`, `studio/web/src/ladder.ts`, `studio/web/src/theme.css`
- Test: `studio/web/src/ladderEdit.test.ts`, `studio/web/src/LadderDialog.test.ts`, `studio/web/e2e/ladder.spec.ts`, `studio/web/e2e/ladder-random.spec.ts`
- Modify: `docs/studio.md` (editor gestures, keyboard, e2e), `docs/ladder.md` ("Editor and live view": gestures and path scheme)

**Interfaces:**
- Consumes: `layout`, `parsePath`, `Program`, the store's `edit(ops, {done, onError})`, `Op` `set_program`.
- Produces (all pure, return a new `Program`, never mutate; a refused gesture returns `{error: string}` instead):
  `insertAt(p: Program, slot: string, el: NewElement): Edited`, `insertAfter(p, path, el): Edited`, `branch(p, from: string, to: string): Edited` (wraps a contiguous selection in a one-leg parallel plus an empty leg), `addLeg(p, path): Edited`, `remove(p, path): Edited` (last element of a leg removes the leg; one-leg parallel flattens; the last rung is replaced by an empty placeholder rung), `addRung(p, after: number): Program`, `moveRung(p, i, dir: -1|1): Program`, `setPreset(p, path, v: number): Edited`, `setOperand(p, path, field: string, v: string|number): Edited`, `addVar(p, v: Var): Edited`, `proposeAddress(p, ty: "BOOL"|"INT", dir: "in"|"out"): string` (next free `%IX`/`%QX`/`%IW`/`%QW`), `suggest(p, role: "contact"|"coil"|"dest", q: string): Suggestion[]`, `mirrorCheck(p): string[]` (the courtesy rules). `Edited = Program | {error: string}`.

- [ ] **Step 1: Failing tests (pure):** one per function with the exact expected program for the seal-in example; `coil_only_at_tail`, `nothing_after_a_coil`, `coil_dest_not_an_input`, `branch_wraps_contiguous_selection`, `remove_flattens_one_leg_parallel`, `remove_last_leg_element_removes_leg`, `remove_last_rung_leaves_placeholder`, `moveRung_swaps_neighbours`, `proposeAddress_skips_used`, `suggest_matches_name_address_description_and_timer_members` (`t1.Q`, `t1.ET`, `c1.CV`; a coil's role offers outputs and internals only). Invariant `every_edit_leaves_a_checked_program`: a corpus of programs (empty, seal-in, nested, timer, counter) times every gesture at every legal path, `mirrorCheck` returns no complaint.
- [ ] **Step 2: Failing tests (dialog):** by role and name (Testing Library style, or the repo's existing render style): arrows move focus between elements and slots, Enter on a slot opens the picker, `Delete` removes, Escape clears, `b` branches, `l` adds a leg, every element and slot has the `aria-label` from `ladderLabel`, a server refusal appears in a live region and the local copy is not changed, toolbar is disabled with a note while `state.run` is live.
- [ ] **Step 3: Run to see them fail.**
- [ ] **Step 4: Implement `ladderEdit.ts`** per the settled editor rules. Odd existing shapes stay editable (delete, preset edit) and are never reshaped; slots after a coil are not offered.
- [ ] **Step 5: Implement the dialog:** one `role="application"` region with roving focus; selection is an element or slot path; toolbar inserts NO contact, NC contact, coil, set, reset, TON/TOF/TP, CTU/CTD, compare, move, math; branch, leg, delete, rung add/delete/up/down; Undo/Redo from the store; in-place preset and operand fields; `TagPicker` combobox with "New tag" (name, BOOL/INT, address from `proposeAddress`, description). Each gesture sends one `set_program` via `edit`; a 409 or refusal shows in the status line.
- [ ] **Step 6: e2e.** `ladder.spec.ts`: from an empty program, click-build the seal-in rung and a TON rung, assert the server's program, save 2x PNGs. `ladder-random.spec.ts`: a seeded random sequence of 300 gestures against a real studio; assert the server never refuses one (outside `npm run check` if slow; documented in `docs/studio.md`).
- [ ] **Step 7: Gate and commit.** `npm run check`, `make web-e2e`; `feat: edit ladder programs by clicking on the drawing`.

### Task 6: Forcing inputs (server)

**Files:**
- Modify: `src/model/diagram/ladder.rs` (`plc`, latch), `src/model/diagram/mod.rs` or wherever the compile entry for a studio run is chosen, `src/studio/actions.rs` (`load`, `tags_of`), `src/studio/run.rs`
- Test: `tests/ladder.rs`, `tests/studio_run.rs`
- Modify: `docs/studio.md` (force tags in the tag list, "compiled for a run only"), `docs/ladder.md` (forcing semantics)

**Interfaces:**
- Consumes: `doc.inputs.0.push((name, InputDef))` (`signal.rs::input_def` shape), `latch(ty, wire)`.
- Produces: for each `%I` variable `v` of plc block `P`, when compiling for a studio run: input tags `P.force.v` (binary, default 0) and `P.forceval.v` (default 0), and the latch expression `P.force.v != 0 ? P.forceval.v : <wire>` (through `latch`, so BOOL/INT fitting still applies). `actions::load` gains a flag (name left to the builder) that only `Runs::start` sets.

- [ ] **Step 1: Failing tests:** `force_tags_only_for_a_run` (compile for `check`/`bundle`/`simulate` has no `.force.` input, bytes of published models identical; this also confirms no existing test or file pins the tags list), `forced_value_wins_then_clears_same_scan`, `force_an_int_input_fits_like_the_wire`, `run_writes_accept_force_tags` (POST `.../run/writes` sets `P.force.v` and `P.forceval.v`), `non_input_force_is_not_declared` (writing `P.force.motor` is refused as an unknown tag, naming it), `tags_list_gains_two_per_input`.
- [ ] **Step 2: Run to see them fail.**
- [ ] **Step 3: Implement.** If `doc.inputs` cannot take tags without an `input` block, use the smallest equivalent and record it as a deviation in the commit and PR.
- [ ] **Step 4: Gate.** `make check IN="$IN"`; mutator on the new lines of the changed `src/` files, 0 survivors.
- [ ] **Step 5: Commit.** `feat: force plc inputs from a run through two input tags`.

### Task 7: Force controls, Import, Export

**Files:**
- Modify: `studio/web/src/LadderDialog.tsx`, `studio/web/src/ladder.ts`, `studio/web/src/api.ts`, `studio/web/src/store.ts`, `studio/web/src/theme.css`
- Create (only if `POST /api/diagrams/{name}/ops` rejects `import_tc6`): `POST .../programs/import` in `src/studio/http.rs` with a test in `tests/studio_http.rs`
- Test: `studio/web/src/ladder.test.ts`, `studio/web/src/LadderDialog.test.ts`, `studio/web/e2e/ladder.spec.ts`
- Modify: `docs/studio.md` (force controls, Import button and its error text, Export), `docs/ladder.md`

**Interfaces:**
- Consumes: Task 6 force tags, Task 3 `live`, `api("POST", `/api/diagrams/${enc(name)}/run/writes`, ...)`, `Op` `import_tc6 {xml}`, `GET .../programs/{program}/tc6`.
- Produces: `forceOf(ladder: Record<string, number>, tags: string[], block: string): Record<string, {on: boolean; value: number}>`; `forceWrites(block, v, current): Record<string, number>` (first click forces `!current` and sets the marker; a click on a forced contact toggles `forceval`; the `F` glyph click writes `force = 0`); `clearAllWrites(block, vars): Record<string, number>`; `importError(file: string, msg: string): string` ("<file> is outside the supported ladder subset: <importer message>").

- [ ] **Step 1: Failing tests:** `first_click_forces_opposite_of_current`, `click_on_forced_toggles_value_stays_forced`, `glyph_click_clears`, `clear_all_writes_every_force_to_0`, `non_input_contact_not_forcible_tooltip_says_why`, `forced_contact_draws_F_and_differs_in_colour`, `import_error_names_file_and_reason` (a `Main` pou: message shown, program unchanged), `import_success_opens_first_new_program`, `export_downloads_<program>.xml`. If HTTP import is needed, a Rust test `import_route_applies_ops_semantics` (rev bump, undo works).
- [ ] **Step 2: Run to see them fail.**
- [ ] **Step 3: Implement** the force gestures through the existing writes call; "Clear all forces" button; Import (file picker, text sent as one `import_tc6` op through `edit`), Export (plain download). Confirm `ops` accepts `import_tc6` over HTTP before adding a route (the `Op` type is shared; expected yes).
- [ ] **Step 4: e2e.** Force an input mid-run, the `F` shows and the coil lights; clear it; import a TC6 file and a refused one. Final acceptance PNGs: seal-in, a timer rung, empty-to-built by clicking, and the live view mid-run, 2x plus crops, for the reviewer.
- [ ] **Step 5: Gate and commit.** `npm run check`, `make web-e2e`, `make check IN="$IN"` if Rust changed; `feat: force inputs from the ladder drawing and import or export TC6`.

---

## Self-review

- Spec coverage: drawing (2), editing and tag picker and keyboard (5), live (1, 3), forcing (6, 7), import/export (7), `desc` (4), docs folded into 1, 2, 3, 5, 6, 7, acceptance PNGs (2, 3, 5, 7), random-edit e2e (5), cost measurement and fallback (1). Fine-grained ops, rename on import and the other candidates are deferred as beads.
- Types: `layout`, `Cell.path`, `live`, `ladderLabel`, `parsePath` are defined in Tasks 2-3 and used by 5 and 7; the path scheme is in Global Constraints and Task 1's `series(base)`.
