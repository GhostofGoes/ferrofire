# Ladder editor in studio: a real ladder drawing, click-to-edit, live power flow, OpenPLC import

Bead: `ferrofire-a7r` (follows `ferrofire-qmr`, the ladder view). Status: design for the builder. Date: 2026-11-30.

## Intent

The ladder view shipped on the `ladder` branch draws every element as a labelled rectangle and edits the program as
JSON in a textarea. The user looked at it and said "it doesn't actually look like a ladder with rungs". They want
what a vendor ladder editor shows: power rails, numbered rungs, contacts as `-| |-` and `-|/|-`, coils as `-( )-`, parallel
branches, tag names and addresses over every element. They also want to edit by clicking, to watch the program run, and
to import from OpenPLC Editor. The point is that a range builder can write, check and demonstrate a PLC program inside
studio without leaving it or hand-writing JSON.

## Today (what the builder starts from)

- A program is data on the diagram (`programs:` map, `src/model/diagram/ladder.rs`): `vars` (name, address, BOOL or INT,
  init) and `rungs`, each a list of series `Node`s (`contact`, `coil`, `timer`, `counter`, `compare`, `move`, `math`,
  `parallel`, a list of legs that are themselves series). A `plc` block names one program and has one port per `%I`
  (input) and `%Q` (output) variable. `ladder::lower` turns the program into v1 states and expression outputs: held
  `P.v.<var>`, latched inputs `P.i.<var>`, timer and counter members `P.t.<inst>.acc|q|et|cv|in`, a scan instant
  `P.s.scan`. `Scan::series`/`node` carry the power as an expression string, element by element.
- The live run publishes a `RunEvent` every `publish_ms`: `values` (published tags and model inputs) and `ports` (every
  block output port, read with `Model::peek`). Internal variables, timer ET and counter CV are not ports, so the
  browser cannot see them. Writes go to `POST /api/diagrams/{name}/run/writes`, only to model input tags. A plc input
  is a wired port, not a tag, so it is not writable today.
- The ops endpoint already takes `set_program` and `import_tc6 {xml}` (`workspace.rs` `Op`); there is an HTTP export
  (`GET .../programs/{program}/tc6`) and no HTTP import route outside `ops`.
- The studio dialog is `studio/web/src/ladder.ts` (pure layout, 89 lines) and `LadderDialog.tsx` (56 lines). It sends the
  whole program as one `set_program` op through the store's `edit`, which carries `base_rev`, so rev tracking, the 409
  path and undo/redo apply. The studio holds no block semantics: types, ports and issues come from the API. That rule
  stays.

## Goals

1. A ladder drawing in SVG that a controls engineer reads as a ladder: left and right rails, rungs numbered `Rung 001...`,
   contacts, coils (S and R marked), parallel legs joined by vertical connectors, boxes with pins for timers, counters,
   compare, move and math, and over each element the description, tag name and address.
2. Click-to-edit on that drawing: select, insert, wrap in a branch, add a leg, delete, add/delete/reorder rungs, a tag
   picker that can create a variable, in-place preset and operand edits, keyboard and screen-reader support. Every edit
   yields a valid program by construction and goes through `set_program`.
3. Live power flow while the model runs: energized wire and true contacts highlighted, coils lit, live timer ET and
   counter CV, and forcing an input from the drawing with a visible, clearable forced marker.
4. Import and Export buttons using PLCopen TC6, with clear errors for files outside the LD subset.
5. Docs: `docs/ladder.md` and `docs/studio.md`.

## Non-goals

- Free drag-and-draw wiring (OpenPLC Editor style), and typed mnemonics (Rockwell style). Both considered, below.
- Editing while a run is live (online edit), forcing of `%Q` or internal variables, breakpoints, single-step scans.
- New element kinds, edge contacts, REAL/STRING types, a change to scan semantics.
- Structured Text, FBD, SFC.
- A new frontend dependency. React and SVG are enough.

## Anti-goals

- Any change to the published bytes of an existing model, or to an existing test bound. Every model addition is
  optional and skipped when absent.
- Block semantics in the browser. The drawing may know the shape of the program tree; it must not re-implement what a
  scan computes.
- A second program representation. The stored model stays rungs of series elements and parallels.
- Copying OpenPLC Editor or Rockwell/Siemens artwork or code; the look follows the textbook ladder diagram.
- Driving any hardware. Forcing is a simulation input only.

## Constraints

- No cargo on the host; Rust runs in `ff-rust`. The studio web check (`npm run check`) must pass; Playwright is used
  for the acceptance screenshots (2x PNG, per the project's screenshot rule).
- `Param` has no nested value, which is why programs are diagram data; unchanged.
- One run per diagram, edits during a run do not change the run (studio.md). The drawing during a run must therefore
  show the program the run started with.
- The server's own program check (`ladder::check`) is the final arbiter; the client's rules are a courtesy that makes
  invalid programs unreachable by clicking, not a second checker.

## Approaches

- **A. Structured click-to-edit on a true ladder drawing (chosen by the user).** The program model stays a tree of
  series and parallel; the drawing is a view of it and every click is a pure function `Program -> Program`. Cost: the
  editor has a bounded set of edit gestures instead of free drawing.
- B. Free drag-and-draw like OpenPLC Editor. Rejected by the user: it can draw invalid networks (bridges, cycles) and
  needs a graph-to-rung converter and error messages for what it cannot reduce. The importer already refuses such
  graphs, which is the same problem seen from the other side.
- C. Typed Rockwell-style mnemonics (`XIC start XIO stop OTE motor`). Rejected by the user: fast for experts, but not
  the picture they asked for.

## Decided by the user

- Approach A.
- A real ladder drawing in SVG: both rails, numbered rungs, `-| |-` and `-|/|-`, `-( )-` coils right-aligned to the
  right rail with S and R, parallel legs with vertical connectors, boxes with pins, description + tag + address above
  each element. It must look like the reference image and a vendor editor.
- Click-to-edit: select a position or element; a toolbar inserts NO contact, NC contact, coil, set coil, reset coil,
  TON/TOF/TP, CTU/CTD, compare, move, math; a branch button wraps the selected series elements; another adds a leg;
  delete; add, delete and reorder rungs; a tag picker with autocomplete over program vars and addresses that can create
  a var (name, BOOL/INT, address); edit presets and operands in place; keyboard (arrows, Delete, Enter) and accessible
  labels.
- Edits go through the existing `set_program` op, so undo/redo, rev tracking and the server check apply. JSON stays as
  an advanced view.
- Watch it run: live power flow in the same drawing, coils lit, timer ET and counter CV live; clicking a contact while
  running can force it, with an explicit, clearable forced marker. The design decides how state reaches the browser and
  the smallest server addition.
- Import and Export buttons over the existing TC6 code, an HTTP import route if studio needs one, clear errors outside
  the LD subset.
- Acceptance: 2x Playwright PNGs of the seal-in example and a timer rung, editing from empty by clicking, and the live
  view mid-run. A reviewer judges the PNGs against a textbook ladder.

## Orchestrator's calls

Each is mine, not the user's. The builder may change one with a stated reason.

- **The drawing is a pure function of the program, in `ladder.ts`.** `layout(program)` gives a grid of cells
  (rail, wire runs, element boxes, connectors) and a stable element path (`r2.0`, `r2.1.1.0` for rung 2, element 1,
  leg 1, element 0). Everything else (selection, hit-testing, live state, tests) keys on the path. Reason: one id scheme
  shared by edit, select and live data.
- **Layout.** Fixed cell width, one cell per series element; a contact is one cell, a box is two cells wide and as tall
  as its pins; a parallel is as wide as its widest leg, legs shorter than that are padded with wire; a rung's height is
  the sum of its legs' heights. Coils at the tail of a rung or of a final parallel are right-aligned to the right rail. A
  program that has other shapes (JSON-written, imported) is drawn faithfully in place, never reshaped. Reason: the
  drawing must show what is stored, even when the editor would not have produced it.
- **Editor rules keep the textbook shape.** Contacts, compares and boxes insert anywhere in a series; a coil only at the
  tail of a rung or branch; nothing is inserted after a coil; a rung may end in a parallel of coils. Coils, set, reset
  and move/math destinations must name a variable that is not an input (`%I`). Reason: rules the server check already
  has are mirrored; the rest is style. The server's answer to a refused program is shown in the dialog and the edit
  is dropped; the client never writes an invalid program on purpose.
- **Edit gestures.** A selection is either an *element* or a *slot* (the gap before or after an element, or the empty
  rung). Insert puts the toolbar's element into the selected slot, or after the selected element. Branch wraps a
  contiguous selection (shift+arrow extends) of series elements in a one-leg parallel and adds an empty leg, selected as
  a slot. Add leg appends a leg to the selected parallel. Deleting the last element of a leg removes the leg; a parallel
  with one leg left is flattened into its series. An empty rung is a legal rung (the model allows it); the editor
  keeps one placeholder rung so a program is never undrawable. Rung up/down swaps neighbours. Reason: each is a small
  tree edit with no state outside the program.
- **Tag picker.** A combobox over `vars` matching name, address or description, plus timer and counter members
  (`t1.Q`, `t1.ET`, `c1.CV`) wherever the model reads them. "New tag" opens name, BOOL/INT, address and (new, below) a
  description; the address field proposes the next free `%IX`/`%QX`/`%IW`/`%QW`. A coil's picker offers outputs and
  internals, a contact's offers everything. Reason: the model's own read/write rules, shown rather than reported.
- **A description per variable is worth it.** Add optional `desc` to `Var` (`skip_serializing_if` none, so no existing
  file changes by a byte), exported to TC6 as the variable's `documentation` and read back from it (element name
  unverified: written from memory of the schema, as the rest of the importer; the builder checks it against the saved
  file bead `ferrofire-d5o` brings, or marks it unverified). The reference image has the description line; an
  unnamed address-only drawing reads worse. A program with no `desc` draws two lines, not three.
- **Every edit is one `set_program` op through `edit`.** The dialog holds a local copy of the program for selection and
  focus; each gesture sends the whole new program. Reason: it is the existing atomic op, undo/redo steps one gesture, and
  program sizes are tiny. Fine-grained ops stay a later bead.
- **No editing while a run is live.** The toolbar is disabled with a note, the drawing shows the program of the run's
  `rev`. Reason: a run does not change when the diagram does; drawing power flow on a different program than the one
  running would lie.
- **Live data: the server computes it, as one new additive map on the run event.** `RunEvent` gains `ladder`
  (`BTreeMap<String, f64>`, empty and skipped when no plc block): for each plc block `P`, `P.<var>` for every program
  variable (inputs included), `P.<inst>.Q|ET` and `P.<inst>.Q|CV` for each timer and counter, and
  `P.<path>` for the power leaving every element, by the same path `ladder.ts` uses. It is built the way `ports` is
  built (`Probe`, `Model::peek` on compiled names), so no new stream and no new endpoint. `ladder::lower` adds one
  expression output per element carrying the power it already builds (`Scan::node`), gated the way held states are so
  the picture is the solved scan, not the live wire between scans. The wire into an element is the power out of the
  one before it (1 at the left rail); a contact is highlighted when its variable is true. Reason: the studio rule is
  that the browser holds no block semantics. A TypeScript evaluator would duplicate rung-order and set/reset rules and
  drift; the lowering already has each power expression.
  - *Cost to watch.* One extra output per element grows every plc model. The builder measures compile time and step
    time on the tank example and on a 200-rung program, and only builds these outputs for a run (or behind a flag the
    run sets) if the cost shows. `ferrofire check` output for the example must not change.
  - *Fallback.* If publishing power per element proves too costly or too invasive in the lowering, publish variable and
    instance values only and have the browser colour contacts and coils by their variable, with wires coloured by a
    small evaluator. State this in the PR as a deviation; do not do it silently.
- **Forcing.** Plc inputs are wired, so the existing write path cannot reach them. The smallest addition: for every `%I`
  variable of a plc block, the lowering declares two model input tags, `P.force.<var>` (0 or 1, default 0) and
  `P.forceval.<var>` (default 0), and the latch reads `force ? forceval : wire`. They are ordinary writable tags, so
  `POST .../run/writes` and its checks are reused unchanged. Clicking a contact whose variable is an input toggles its
  forced value (first click forces it to the opposite of its current value and sets the marker, a click on the marker
  clears it); a contact on a non-input variable is not forcible and the drawing says why in its tooltip. A forced
  variable draws a boxed `F` and a different colour, and a "Clear all forces" button writes every `force` to 0. Reason: no new
  endpoint and no new write semantics. The cost is that a plc model's tags list gains two entries per input; the
  builder checks no existing test or published file pins that list. Forces last only for the run and are not saved in
  the diagram. Variables the user can not force (outputs, internals, timers) are out of scope on purpose.
- **Import.** Studio sends the file text as `{"op": "import_tc6", "xml": ...}` through the existing `ops` endpoint, so
  rev tracking, undo and the server's `tc6::import` apply and no route is added; the builder confirms that `ops` accepts
  it over HTTP (the Op type is shared) and adds a `POST .../programs/import` only if it does not. Errors come back as
  the importer's message, which already names the `localId` or variable. The UI shows that message under a title that
  says which file and why ("outside the supported ladder subset"), never a bare status code. After a good import of a
  file with several LD pous the dialog opens the first new program and says which program the block runs; a file with one
  LD pou goes into the dialog's current program (`import_tc6 {xml, into}`, a small additive field), so the block runs
  what was imported. Amended after review: OpenPLC writes mixed-case names (`TON0`, `Start_PB`, `Main`) and the user
  requires those files to load, so the importer folds every pou, variable, instance and reference name to lowercase
  (IEC 61131-3 identifiers ignore case), refuses two names that collapse together, and still refuses any other name the
  rule rejects, naming it as written. `set_program` itself keeps "never renamed".
- **Export** is a plain download of `GET .../programs/{program}/tc6`, named `<program>.xml`.
- **Layout of the dialog.** A wide dialog (or full panel): toolbar on top (insert group, branch, leg, delete, rung
  up/down/add, Import, Export, Undo/Redo from the store, Force controls in run mode), the drawing, a status line with the
  selection and server errors, and an "Advanced: JSON" disclosure holding the existing textarea and Apply. Reason: the
  JSON path stays for scripts and agents, off the main path.
- **Keyboard and accessibility.** The drawing is one `role="application"` region with roving focus; arrows move between
  elements and slots, Enter inserts or edits (opens the picker or preset field), Delete removes, Escape clears, `b`
  and `l` are branch and leg. Every element and slot has an `aria-label` ("Rung 2, contact start, normally open, address
  %IX0.0"). Live regions announce edits and server refusals. Reason: the user asked for it; testable with Testing
  Library-style queries by role and name.
- **Colour.** The theme's existing CSS variables; energized wire in the accent colour and not by colour alone (a thicker
  stroke), forced marker an `F` glyph, so the drawing reads in both themes and in greyscale.
- **Test plan.** The pure parts (layout, path scheme, edit functions, tag proposals) get vitest tests, with an
  invariant test that every edit applied to a corpus of programs leaves the program accepted by a mirrored checker; a
  Playwright test applies a long random edit sequence against a real studio and asserts the server never refuses one;
  Rust tests pin the `ladder` map on the tank example (values per scan against the hand trace in `tests/ladder.rs`),
  the force input, and `desc` round trip through TC6 and `set_program`. Screenshots per the acceptance list.
- **Docs.** `docs/ladder.md` gets "Editor and live view" (gestures, path scheme, forces, the `ladder` map);
  `docs/studio.md` replaces the "read-only SVG ... no live power flow yet" paragraph, adds `ladder` to the `RunEvent`
  description and the force tags to the tag list, and lists the import button and its error text.

## Builder questions, settled

Added after the builder check. Items marked (orchestrator) are the orchestrator's call, with the reason; the rest follow
from the request or the code.

- **Reference image (from the request).** It is not in the repo. The user's description is the binding target: rails
  both sides, `Rung 001` numbering left of the left rail, per element a stack of description, tag, address, `-| |-` and
  `-|/|-`, `-( )-` coils with S/R inside, parallel legs below joined by vertical connectors. Everything else (rail
  thickness, spacing, pin layout) is the builder's, judged by the reviewer on the PNGs. A line is omitted when its
  field is missing. (orchestrator: the user is not asked for the file; the spec already lists the style as builder's.)
- **Path scheme (orchestrator: shared key, pinned here).** 0-based everywhere in paths, display adds 1 (`r0` is
  "Rung 001"). Element `r2.1`; element in a leg `r2.1.0.3` (rung 2, element 1, leg 0, element 3). Slots: `r2.s1` is the
  gap before element 1, `r2.s<len>` the tail, an empty rung is `r2.s0`, in a leg `r2.1.0.s2`. Rust and TypeScript use
  the same strings.
- **Power key (orchestrator: collisions are silent in a flat map).** Power keys are `P.pw.<path>` (e.g. `P.pw.r2.0`),
  never `P.<path>`, so they cannot clash with `P.<var>` or `P.<inst>.Q`. Variable and instance names stay as the model
  allows them; a name `pw` is the one clash and the lowering refuses it with a clear message.
- **Power semantics (orchestrator).** `P.pw.<path>` is the power leaving the element; the wire into element N+1 is lit
  iff N's power-out is 1 (rail = 1). A contact glyph is drawn "true" (heavier stroke) iff its variable is true,
  independent of power; the wire after it is lit iff power-out. A coil is lit iff its power-in is 1 (also for S/R; the
  variable's own value is in the label and tooltip). A parallel's own path reports the joined power; elements in a leg
  report power within that leg.
- **Scan gating (orchestrator, measured by the builder).** Inputs are latched, so first build `out_def` expressions
  without held state and add a test comparing them mid-scan with the held-variable result. Only if that fails, gate
  with `follow` as the held states are. Reason: avoids one state per element on a 200-rung program.
- **Run program source (orchestrator).** The dialog draws the program the run started with: the store keeps the
  program from the moment Run was pressed; editing is disabled while running, so it equals the local copy.
- **Force tags (orchestrator).** Named `<blockid>.force.<var>` and `<blockid>.forceval.<var>` (block ids are unique).
  Declared only when the model is compiled for a studio run, not for `check`, `bundle` or `simulate`, so published bytes
  of existing models stay identical. If `doc.inputs` (see `signal.rs` `input_def`) cannot take them, use the smallest
  equivalent and record it as a deviation.
- **Force gestures (orchestrator).** Click on an unforced input contact forces `!current`, current being the latched
  `P.<var>` value. A click on a forced contact toggles the forced value and it stays forced. A click on the `F` glyph
  clears it. "Clear all forces" clears every one. Tooltips say which applies.
- **Programs that break the editor rules (orchestrator).** Draw faithfully; the editor only constrains where it
  inserts. Odd existing shapes stay editable (delete, preset edit) and are never reshaped; insertion slots after a coil
  are not offered. The mirrored checker runs on programs the editor produced from rule-abiding starts.
- **`desc` (orchestrator).** In scope, in the editing package (the tag picker creates descriptions). TC6 form
  `<documentation><xhtml xmlns="http://www.w3.org/1999/xhtml">text</xhtml></documentation>` under `variable`; both
  forms are parsed, marked unverified in a comment, and exports with no `desc` stay byte-identical.
- **Packages and PRs (orchestrator).** Three stacked PRs, one squashed commit each: (1) drawing + live data, (2)
  editing, (3) forcing + import/export. Child beads of `ferrofire-a7r` per package, blocks 1 -> 2 -> 3. The
  orchestrator creates them; the builder does not close beads.
- **E2E and Playwright (from the code).** `@playwright/test` is already a devDependency of `studio/web` and the
  Makefile has an e2e target (`npx playwright test` against a studio in the `ff-e2e` container), so no new dependency.
  The long random edit sequence and the screenshots run through that path, outside `npm run check` if it is slow, and
  are documented in `docs/studio.md`.
- **`import_tc6` over HTTP (to check).** `src/studio/mcp.rs` lists it as an MCP op only. If the shared `Op` type does
  not take it on `ops`, add `POST .../programs/import` as the spec already allows.

## Left to the builder

- Exact cell sizes, symbol drawing, fonts and spacing, as long as the PNGs read as a textbook ladder (the reviewer
  decides; take the reference image the user showed as the target, not this text).
- The exact element path scheme beyond the example above, the exact tooltip and error texts, the toolbar's icons and
  grouping, and whether the dialog is a modal or a docked panel.
- How the lowering gates the per-element power so it equals the solved scan (read `Scan::node`, `keep_boxes` and the
  `follow` held states), and how to name the force tags so they cannot clash with a user tag. Verify that the latched
  input is an expression of the wire (not held) and that the picture is right between scans; add a test that pins
  it.
- Whether the lowering can declare input tags without an `input` block (`doc.inputs` and `input_def`); if it cannot,
  report it and use the smallest equivalent, noting it as a deviation.
- Whether `ops` takes `import_tc6` over HTTP today (above), and the TC6 element for the variable description.
- Follow-ups discovered on the way become beads with `discovered-from:ferrofire-a7r`: examples of candidates are a
  rename on import for invalid pou names, forcing outputs, online edit, fine-grained program ops.
- Sizing: if the work splits, the natural order is (1) drawing + live data on the server, (2) editing, (3) forcing and
  import/export, each shippable alone.
