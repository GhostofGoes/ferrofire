# Ladder logic: the `plc` block

Bead: `ferrofire-qmr`. Status: draft for approval. Date: 2026-11-28.

## Intent

Range builders want ladder logic in a ferrofire model: the control program a real PLC would run, drawn as rungs, wired
to the plant blocks (tanks, valves, gates, breakers) and loaded from OpenPLC Editor files. The user chose to run it
inside ferrofire, not OpenPLC beside it, so a diagram is one deterministic simulation, a live run needs no second
process, and an attack on a ladder input shows on the plant in the same step.

## Goals

1. A `plc` block type holds one ladder program; each `plc` block is one controller.
2. Its I/O variables (`%IX` / `%QX` bits, `%IW` / `%QW` words, as OpenPLC addresses them) are ports on the block, wired
   like any signal port.
3. A scan reads inputs, solves the rungs top to bottom, writes outputs. The scan period is a whole multiple of the
   model `dt`; outputs hold between scans.
4. Elements: NO and NC contacts, coils, set and reset coils, TON, TOF, TP, CTU, CTD, compare boxes, move and math boxes,
   with IEC 61131-3 semantics.
5. Studio gets a ladder view to edit the rungs of a plc block (HTTP and MCP edit it too).
6. Import and export PLCopen TC6 XML, the LD subset OpenPLC Editor saves.
7. One example model with a ladder program and a test that its outputs match a hand-worked scan trace.

## Non-goals

- Structured Text, Instruction List, Function Block Diagram and SFC (Structured Text is a later bead).
- Running or linking OpenPLC, Modbus to a PLC, a PLC runtime protocol, online edit of a running program.
- User-defined function blocks, nested programs, multiple tasks or interrupts per controller, retentive memory across
  runs, forcing variables.
- Edge contacts (`P`/`N`) and real, string or time-of-day types in the first cut; the importer says so when it meets one.

## Anti-goals

- Any copied or linked OpenPLC code. OpenPLC is GPL-3, ferrofire is MIT; behaviour comes from IEC 61131-3 and PLCopen
  only.
- A change to a `version: 1` model, an existing block, or the published bytes of an existing model.
- A new crate dependency for the first cut beyond an XML reader, and only if the tree has none (check `Cargo.toml`
  first; a small hand-rolled reader of the fixed TC6 subset is the alternative).

## Constraints

- A diagram lowers onto the v1 `Doc` (expression outputs, `states` with `ode` or `toward`, bodies, power) and the
  unchanged `Model::compile` runs it (`src/model/diagram/mod.rs`, `lower`). The lowering step knows only those
  constructs; a new construct in `src/model.rs` is a stop-and-ask, as in the lock-and-dam design.
- Blocks are static registry entries (`BlockType`: `ports`, `params`, `group`, `doc`); only variadic types
  (`in1..inN`) get ports computed per block (`ports_of`, `signal::arity`). The plc block needs ports computed from its
  variable list, the same hook.
- A `Param` is a number, text or number list; there is no nested value. A ladder program is a tree.
- Binary values are 0 or 1 doubles (`Kind::Binary` on tags); a word is a double holding an integer 16 bit value.
- Everything the block does is reachable over HTTP ops and MCP, because the registry and `ports` actions feed both.
- Time is model time. The existing `zoh` block counts ticks from a clock state and assumes the file's `dt`
  (a `ponytail:` comment in `signal.rs`); the plc scan must not inherit that caveat silently.

## Approaches

1. **Ladder runs inside ferrofire, lowered to existing constructs (chosen by the user, with this lowering as the
   orchestrator's call).** Fits the one-simulation model; costs a new lowering module (`ladder.rs` beside
   `signal.rs`, `fluid.rs`).
2. OpenPLC beside ferrofire, exchanging I/O over Modbus. Rejected by the user. It is what SCEPTRE ranges already do
   (OpenPLC v2 next to bennu field devices), so range users keep that path; ferrofire does not replace it.
3. A new interpreter construct in `src/model.rs` (a "program" the engine steps). Simpler lowering, but it is a
   stop-and-ask and a second evaluator. Kept as the fallback if approach 1 cannot meet the scan semantics below.

## Decided by the user

- Ladder runs in ferrofire, not in OpenPLC.
- A `plc` block holds a ladder program; one block, one controller.
- I/O variables use IEC 61131-3 addressing as OpenPLC does (`%IX0.0`, `%QX0.0`, `%IW0`, `%QW0`) and appear as ports.
- Scan model: top-to-bottom per scan period, scan period an integer multiple of `dt`, outputs hold between scans.
- Elements as listed in goal 4, IEC 61131-3 semantics.
- Studio ladder view; PLCopen TC6 import and export of the LD subset OpenPLC Editor saves.
- No OpenPLC code copied or linked. Structured Text is out of scope.
- The example lives in one model, with a test against a hand-worked scan trace.

## Orchestrator's calls

- **The program is data on the diagram, not a block param.** A top-level optional `programs:` map (name to rungs) in
  the `Diagram`, skipped when empty so existing files keep their bytes; the plc block's text param `program` names an
  entry. Reason: `Param` cannot hold a tree and widening it touches every block.
- **Variables are declared on the program** (`name`, `address`, `type` BOOL or INT, optional `init`), and the port name
  is the variable name. Reason: names survive a TC6 round trip and read better on a wire than `ix0_0`; the address
  drives direction (`%I` in, `%Q` out) and the PLC word size.
- **Internal variables (`%M`-style memory and timer or counter instances) are declared the same way and have no port.**
  Reason: seal-in rungs need them.
- **INT is a 16-bit signed integer, math wraps as IEC INT does or saturates only where the standard says.** Unverified:
  clause numbers are not read yet; the builder cites IEC 61131-3 (3rd ed., 2013) for each function it implements, or
  marks it unverified.
- **Scan tick comes from an integer step counter, not a float clock.** Reason: avoids the `zoh` caveat that a different
  `--dt` shifts sampling. If a counter cannot be a state, the builder reports it and we take approach 3.
- **Inputs are latched at the scan tick; outputs are expression outputs of held states.** Reason: gives the "outputs
  hold between scans" rule with only `states` and expression outputs.
- **A coil written earlier in the scan is read at its new value by later rungs, and at its previous-scan value by
  earlier rungs.** Reason: it is the defined top-to-bottom behaviour of a real scan and the most common bug in
  homemade ladder engines.
- **Timers accumulate in whole scan periods** (elapsed grows by the scan period per scan, as a real PLC's resolution
  allows), so a 3 s TON on a 0.5 s scan fires on the 6th true scan. Reason: deterministic, hand-checkable.
- **Studio ladder view is a second screen for the selected plc block (a dialog or a tab), not a new canvas mode.**
  Reason: reuses the store, ops and revision conflict handling. Rung edits are one new op, `set_program
  {name, program}`, replacing a whole program atomically; fine-grained rung ops are later.
- **Example: tank start/stop with a seal-in rung and a high-level TON alarm**, on the existing `tank` and `valve`
  blocks in `models/`. Reason: smallest plant that exercises contacts, a seal-in, a coil and a timer.

## Design sketch

### Block

`plc` in a new palette group `control` (existing group; no new group needed). Params: `program` (text, required),
`scan` (a whole number of `dt` steps, default 1). Ports: one per external variable, direction from the address,
kind Signal. `check` rejects a missing program, an unknown name, a scan that is not a whole number at least 1, two
variables of one name, an address that does not parse, and a wire into an `%Q` port.

### Rung model

A program is rungs top to bottom. A rung is a network: a series of elements with parallel branches (a tree of series
and parallel nodes), ending in one or more coils or boxes. Element kinds: `contact` (var, `no`/`nc`), `coil` (var,
`normal`/`set`/`reset`), `timer` (TON, TOF, TP; instance, preset in ms), `counter` (CTU, CTD; instance, preset),
`compare` (op, two operands), `move` (source, destination), `math` (op ADD SUB MUL DIV, operands, destination).
Operands are a variable or a literal.

### Semantics

Each scan: latch the `%I` ports; for each rung in order compute power flow left to right (series is AND, parallel is
OR); apply coils and boxes as the rung is solved; latch `%Q` values to the output states. TON: `Q` after input true for
`PT`; resets when the input drops. TOF: `Q` stays true for `PT` after the input drops. TP: a pulse of `PT` on a rising
input, ignoring input until it ends. CTU counts rising edges of `CU` up to `PV`, `RESET` clears; CTD counts down from
`PV` on `LOAD`. Divide by zero leaves the destination unchanged and sets nothing; the builder records this as the
choice, as the standard leaves it to the implementation (unverified).

### Lowering

`ladder.rs` turns a plc block into: a scan counter state; per external input a held state sampled on the tick; per
internal variable and box instance a held state; per output an expression output of its held state. Rung solving is a
chain of expressions where each coil's "next" value is an expression over inputs and earlier coils' next values and
later coils' held values. The `expr` language has `?:`, `floor`, `clamp`, comparisons and `&&` (as `signal.rs` uses);
the builder confirms the set before choosing the exact form and reports any gap.

### PLCopen TC6

Import reads `pou` with a `body/LD`, `interface` variables with their `address`, and the LD objects `leftPowerRail`,
`rightPowerRail`, `contact` (`negated`), `coil` (`storage` set or reset, `negated`), `block` for the standard function
blocks (TON, TOF, TP, CTU, CTD, comparison and arithmetic functions), `inVariable`, `outVariable`, and
`connectionPointIn` / `refLocalId` links. It rebuilds the rung tree from the links; a graph it cannot reduce to series
and parallel is refused with the object's `localId`, never guessed. Export writes the same subset, positions on a grid.
The namespace and element names above are from memory of the PLCopen TC6 schema (`tc6_0201`) and unverified; the
builder reads the schema or a real OpenPLC Editor file first, and the round-trip test uses a file that tool saved
(checked in with its provenance stated), not one written by us.

## Left to the builder

- Exact YAML shape of `programs`, kept small and stable; the type of the scan counter.
- Whether lowering to existing constructs meets the scan semantics; if not, stop and ask for approach 3.
- Port name rules (variable names must be block-port safe, `is_id`), how addresses map to names on import.
- The hand-worked trace for the example: written on paper in the test file's comment first (inputs, each scan's
  rung results, outputs), then the test asserts it, seen failing before the code exists.
- Tests per element (each timer's edge cases, counters at preset, set/reset order, rung order effects), invalid-program
  messages naming `block.program.rung N`, mutation to zero survivors on the changed `src/` files.
- Studio: the ladder view component, `set_program` op over HTTP and MCP, `docs/studio.md` section (blocks table, ops,
  view), web tests.
- Follow-up beads: Structured Text, edge contacts, extra types, fine-grained rung ops.

## Builder questions settled (orchestrator's calls, 2026-11-28)

Each is the orchestrator's call, made to best serve the approved request; none changes what the user approved.

### Answered by the code

- **XML reader:** `roxmltree = "0.20"` is already in `Cargo.toml`; use it. No new crate.
- **Plant ports:** `valve` has an input port `cmd` (the valve strokes toward its command, so 0 or 1 from a `%QX` is fully
  closed or open) and `tank` has an output `level` (`fluid.rs`, `mod.rs`). The signal group already has `compare`
  (`op` text param) and `switch`. The example wires `tank.level` -> `compare` -> `plc` `%IX` and `plc` `%QX` -> `valve.cmd`.
  No new plant block, no change to an existing block.
- **Group:** `control` exists already (`mod.rs`).
- **Mutation:** `make mutate` runs `$(IN) mutator src`; the scoped form is `$IN mutator <files>` over the changed `src/`
  files (`ladder.rs`, the TC6 import/export module), zero survivors, `.mutate.lock` held while it runs. The XML
  import/export files are in scope.
- **Port direction:** whether the existing check already rejects a wire into an `out` port is looked up by the builder;
  if the plc ports are `Dir::Out` for `%Q` the existing check covers it, else one check in `ladder.rs`.
- **dt:** `models/pump-station.yaml` uses `dt: 0.1`. The example is `models/tank-start-stop.yaml` at `dt: 0.1`.

### Scan timing and the counter

- **Integer scan counter:** a state that gains exactly 1 per step (a `toward`/`ode` state whose rate is baked from
  the model `dt`, compared with a half-step tolerance, never the `zoh` form). A test runs 1e6 steps and asserts the tick
  count and the scan instants. If it drifts, stop and ask for approach 3 (already in this doc).
- **Latency:** scan 1 runs on the first step (t = 0). Outputs show the new value from the next step, one `dt` of
  latency. Stated in the block doc and the trace comment; the test asserts it.
- **Example scan:** `scan: 5` on `dt: 0.1` (0.5 s scan), so the multiple-of-`dt` rule is exercised; TON `PT` 3000 ms
  fires on the 6th true scan.
- **Coil order without a cycle:** each coil and internal variable has a held state (previous-scan value) plus a chain
  of "next" expressions in rung order. A read before the variable's last write in the scan uses the held state, a read
  after uses the latest "next" expression. Expression size grows with the square of the rung count: a `ponytail:`
  ceiling noted in `ladder.rs`.

### Values and arithmetic

- **Inputs:** bit = (value != 0). Word: truncate toward zero, then clamp to -32768..32767 at latch time. Outputs are
  whole numbers in the INT range (bits 0 or 1).
- **INT math:** ADD, SUB, MUL wrap modulo 2^16 into -32768..32767 (as a C implementation does); DIV truncates toward
  zero; divide by zero leaves the destination unchanged. CTU saturates at PV, CTD at 0. Compare and MOVE do not
  alter values. IEC 61131-3 clause numbers are unverified; each is marked `unverified` in a comment unless the builder
  reads the clause.
- **Timers:** fire when `acc * scan_ms >= PT`, so `PT` rounds up to the next scan. `PT <= 0`: TON `Q` true on the
  first true scan, TOF `Q` false once the input drops, TP gives no pulse. `Q` and `ET` are instance members
  (`t1.Q`, `t1.ET`) readable by contacts and compares, with no ports. The first true scan counts as accumulation 1,
  matching the 6th-scan example.

### Rung grammar

- Compare is a series element that passes power when true. Move and math run only when power-in is true and pass power
  through. Timers and counters are series boxes whose power-in is `IN` / `CU`; their `Q`, `ET`, `CV` are read by
  contacts and compares naming `instance.Q`. Boxes may sit in parallel branches. Coils and boxes other than pass-through
  boxes may only end a rung or branch. Anything else is refused as `block.program.rung N`.

### Programs, names, TC6

- **`programs:`** is top-level on the `Diagram`, skipped when empty so existing files stay byte-identical,
  `deny_unknown_fields` unchanged. A program may be shared by several plc blocks, each with its own state namespaced by
  block id. Unknown program is an error; an unused program is a warning, not a failure. `set_program` creates or
  replaces by name and never deletes.
- **Names:** an invalid name (`is_id`) is refused with the variable name in the message, never renamed. `%MX`, `%MW` and
  variables with no address are internal. Accepted: `%IX` and `%QX` 0.0-127.7, `%IW` and `%QW` 0..1023. Anything else,
  and `%MD`/`%ML`, is refused as unsupported.
- **TC6 test file:** no OpenPLC Editor file exists in the tree and none can be saved here. The round-trip test uses a
  file hand-written from the published `tc6_0201` schema, labelled "hand-written from schema, not saved by OpenPLC
  Editor". It is a stopgap; a follow-up bead swaps in a real saved file. Namespace and element names stay unverified
  until then.

### Studio

- First cut: a dialog opened from the selected plc block that draws the rungs as read-only SVG and offers a text edit
  of the program body applied through `set_program`. No drag editing, no live power flow. Web tests cover the layout
  function and the apply path. Follow-up beads: graphical editing, live power flow.
