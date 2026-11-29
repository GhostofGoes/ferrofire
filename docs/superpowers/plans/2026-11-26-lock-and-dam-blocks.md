# Lock-and-dam physics blocks (studio plan 5a) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eight `water` blocks on a new fluid port kind, lowered onto the existing model engine, and a ready-to-run
`models/lock-and-dam.yaml` whose turbine drives the grid and whose gates freeze when their bus dies.

**Architecture:** A new `src/model/diagram/fluid.rs` sits beside `power.rs` and `freq.rs`. It checks the fluid wiring,
then lowers each tank to a `states` ODE, each actuator to a `toward` state, each flow to an `outputs` expression over
the heads at its two ends, and the vessel to a `bodies` entry. A per-tank stability guard refuses a model whose `dt` is
too coarse. Nothing in `src/model.rs` changes.

**Tech Stack:** Rust, as in plans 1-3. The editor task uses plan 3's React Flow app and Playwright.

**Spec:** `docs/superpowers/specs/2026-11-26-lock-and-dam-blocks-design.md`.

**Builds on:** plan 3 (`docs/superpowers/plans/2026-11-26-studio-editor.md`) on branch `studio-server`, worktree
`/Users/ryanadams/git/ferrofire-wt-server`. Rebase `studio-server` on `studio` first so this plan and its spec are in
the tree. Tasks 1-4 need only plan 3's task 1 (registry `group`/`doc`, `Model::peek`), which is in. Task 5 waits for
bead `ferrofire-7ou.10` to close.

## Global Constraints

- Rust is built only in the container:
  `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux ff-rust:22.04"`.
- Rust tasks end green on `make check`: fmt-check, clippy `--all-targets -D warnings`, tests, CRAP < 10, dryer < 0.8,
  and deny. Then `$IN mutator <files this task changed>` reaches 0 survivors.
- No change to `src/model.rs`, the expression language, datagram v1, REP, bennu tag names, or any `version: 1` model's
  behaviour. A new model construct or expression function needs a stop-and-ask.
- No new crate or npm dependency.
- SI units: m, m², m³/s, s, MW. `G = 9.81`, `RHO = 1000.0`, `H_LIN = 0.01` (m), constants in `fluid.rs`.
- Error messages are copied verbatim from this plan; tests assert them with `contains`.
- Beads: each task's bead is in its heading. The agent claims it; the orchestrator closes it. Stage files by path
  only. Conventional commits ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; never push.

## Review Focus

1. **A tank drained below its outlet**: a tank at `elev 10` draining to a reservoir at head 0 must stop at level 0
   with zero flow, not keep emptying a dry tank. Outflow from a tank is gated on `level > 0`: the step that empties it
   may overshoot into the `min 0` clamp once (one step's flow, bounded), after which the flow is exactly 0. A smooth
   ramp was rejected: its slope (`flow / ramp depth`) would escape the stability guard.
   Test `empty_tank_stops_outflow`, task 1.
2. **Commands out of range**: a `cmd` of 2 or -1 (an input block with no `min`/`max`, or an expression) moves the
   valve or spillway only to 1 or 0. Test `commands_are_clamped`, task 2.
3. **Reverse head across one-way links**: tailwater above headwater gives a turbine `flow`, `p_mw` and a spillway
   or weir `flow` of exactly 0, never NaN from `sqrt` of a negative. Test `one_way_links_never_reverse`, task 2.
4. **The editor sees the new kind**: `block_ports` serialises a fluid terminal as `"kind": "Fluid"`, so the API, MCP
   `list_tags`/ports and the TypeScript `PortInfo` agree. Test `fluid_ports_serialise`, task 1.
5. **A miter gate reversed mid-stroke**: commanded open, then closed at half travel, then open again with
   `|dh| > max_head` (the chamber drained meanwhile) keeps moving, since the interlock only holds a gate that is
   closed. Test `interlock_only_holds_a_closed_gate`, task 2.

---

### Task 1: fluid port kind, wiring checks, tank, reservoir, valve (bead `ferrofire-7ou.14.1`)

**Files:**
- Create: `src/model/diagram/fluid.rs`
- Modify: `src/model/diagram/mod.rs` (`PortKind`, registry, `ports_of`, `check_kind`, `check_wire`, `lower`)
- Modify: `src/model/diagram/power.rs` (`elec`: electrical terminals only)
- Test: `tests/water.rs` (new), `tests/diagram.rs` (wiring errors)

**Interfaces:**
- Produces in `mod.rs`: `PortKind::Fluid`; `const fn fluid(name: &'static str) -> Port` (a `Dir::Terminal` port of
  kind `Fluid`); registry group `"water"` with doc sentences.
- Produces in `fluid.rs`:
  - `pub(super) fn is_fluid(ty: &str) -> bool`: `tank | reservoir | valve | spillway_gate | weir | turbine |
    miter_gate | vessel` (later tasks register the rest; `is_fluid` lists all eight from the start).
  - `pub(super) fn check(b: &Block) -> Result<(), String>`: per-block param checks.
  - `pub(super) fn lower(d: &Diagram, drv: &Drivers, doc: &mut Doc) -> Result<(), String>`.
  - `struct Hyd<'a> { node: HashMap<String, &'a Block> }`: link terminal `block.port` to its node block;
    `fn head(&self, node: &Block, drv: &Drivers) -> String` (expression); `fn dh(&self, b: &Block, drv) -> String`
    (`(head(a) - head(b))`).
  - `fn sq(x: &str) -> String` and `fn sqp(x: &str) -> String`: the spec's signed and one-way square roots with the
    `H_LIN` linear segment, emitted as expression text over `abs`, `sign`, `sqrt`, `max`, `min`.
  - `fn slope(b: &Block, hyd: &Hyd) -> f64` (the link's `k`) and `fn check_stability(d: &Diagram, hyd: &Hyd) ->
    Result<(), String>`.
- Reuses `signal::ode`, `signal::toward` (or `push_state`) and the `out` helper `freq.rs` uses; output symbols stay
  `block.port`.

- [ ] **Step 1: Write the failing tests** in `tests/water.rs` (helpers: `load(blocks, wires) -> Model`, `peek(&m,
  "x.level")`, `run(&mut m, steps)` at the model `dt`, copied in style from `tests/diagram.rs`):

```rust
#[test] fn two_tanks_conserve_volume() // t1 area 100 init 4, t2 area 50 init 1, valve cv 2 cmd 1 (input), dt 0.1:
    // after 10_000 steps |100*l1 + 50*l2 - 450| / 450 < 1e-9, and l1, l2 within 1e-3 of 3.0
#[test] fn equal_pools_never_move() // both init 2.0, valve open: levels equal 2.0 to 1e-12 after 1000 steps
#[test] fn valve_strokes_at_its_rate() // stroke_s 10, cmd 0 -> 1: position 0.5 ± 1e-9 after 5 s, 1.0 after 10 s
#[test] fn unpowered_valve_holds() // `powered` from an input at 0 mid-stroke: position unchanged over 100 steps
#[test] fn reservoir_head_from_input() // reservoir `head` input wired; tank drains to it; tank head -> input value
#[test] fn empty_tank_stops_outflow() // tank area 10 elev 10 init 0.5, valve cv 1 -> reservoir head 0:
    // level >= 0 at every step, reaches 0, then valve `flow` == 0.0 and level == 0.0 for 100 more steps
#[test] fn fluid_ports_serialise() // serde_json of block_ports(tank) contains "\"kind\":\"Fluid\""
#[test] fn stability_guard_names_tank_and_substeps() // t area 1, valve cv 100 to a reservoir, dt 0.1:
    // Model::load err contains "tank t needs substeps >= " and "at dt 0.1 (has 1)"
```

  And in `tests/diagram.rs`, `rejects_bad_fluid_wiring`, one `err(...)` per message:
  - `a fluid terminal cannot be wired to an electrical terminal` (valve.a to bus.t)
  - `a fluid terminal cannot be wired to a signal port`
  - `joins two tanks or reservoirs; wire a valve, gate, weir or turbine between them`
  - `joins two links; wire each end to a tank or reservoir`
  - `block v: fluid terminal `a` is wired to both t1 and t2`
  - `block v: fluid terminal `b` is not connected`
  - `block v: `a` and `b` both reach t1`
  - `block r: needs param `head` or a wire into input `head``
  - `block t: param `init` must be within [0, depth]`
  - `block t: param `area` must be greater than 0` (also `depth`, `cv`, `stroke_s`)

- [ ] **Step 2: Run, expect failure** — `$IN cargo test --test water --test diagram` fails: unknown type `tank`.

- [ ] **Step 3: Registry and port kind.** Add `PortKind::Fluid` and `fluid()`. Register, group `water`:
  - `tank`: ports `fluid("w")`, `opt_in("inflow")`, `out("level")`, `out("head")`, `out("full")`; params
    `area`, `depth`, `init` required Const, `elev` optional Const.
  - `reservoir`: `fluid("w")`, `opt_in("head")`, `out("head")`; param `head` optional Const.
  - `valve`: `fluid("a")`, `fluid("b")`, `port("cmd", In)`, `opt_in("powered")`, `out("position")`, `out("flow")`;
    `cv` required, `stroke_s`, `init` optional Const.
  Raise the registry array length to match.

- [ ] **Step 4: Wiring.** In `check_wire`, a terminal-to-terminal wire whose kinds differ is the electrical/fluid
  error; a fluid terminal to a signal port is the signal error (the existing electrical message stays for electrical
  terminals). `power::elec` returns true only for `PortKind::Electrical`. `Hyd::new(d)` builds `node` from fluid
  wires and returns the node/link, double-wire, unconnected and same-node errors above. `lower` in `mod.rs` excludes
  `is_fluid` blocks from `signal::lower` and calls `fluid::lower` after `freq::lower`; `check_kind` routes to
  `fluid::check`.

- [ ] **Step 5: Lowering.**
  - `tank` `t`: state `t.level`, `ode = (inflow + Σ flow of links whose b is t - Σ flow of links whose a is t) / area`
    (`inflow` 0 when unwired), `init`, `min 0`, `max depth`; outputs `t.level`, `t.head = (elev + t.level)`,
    `t.full = t.level >= depth - 0.01` (Binary).
  - `reservoir`: output `r.head` = the param, or the wired input's symbol.
  - `valve` `v`: `toward` state `v.position`, target `clamp(cmd, 0, 1)`, rate `(powered != 0 ? 1 / stroke_s : 0)`
    (`powered` is 1 when unwired), `init`; output `v.flow = cv * v.position * sq(dh) * out_ok`, where `out_ok` is
    `(level_a > 0)` when `dh > 0` and `(level_b > 0)` otherwise (1 for a reservoir end). `fn out_ok(&self, b:
    &Block) -> String` in `Hyd`, reused by every link.
  - Defaults: `stroke_s` 60, `init` 0, `elev` 0.

- [ ] **Step 6: Stability guard.** `slope(valve) = cv / sqrt(H_LIN)`. For each tank, `Σ slope` of links touching it;
  with `h = dt / substeps`, refuse when `h * Σk / area >= 1`, reporting the smallest passing `substeps`,
  `floor(dt * Σk / area) + 1`: `tank {id} needs substeps >= {n} at dt {dt} (has {substeps})`.

- [ ] **Step 7: Run, expect pass** — `$IN cargo test --test water --test diagram`, then `make check` and
  `$IN mutator src/model/diagram/fluid.rs src/model/diagram/mod.rs src/model/diagram/power.rs`.

- [ ] **Step 8: Commit** — `feat(studio): fluid port kind with tank, reservoir and valve blocks`.

### Task 2: spillway gate, weir, turbine, miter gate (bead `ferrofire-7ou.14.2`)

**Files:** Modify `src/model/diagram/fluid.rs`, `src/model/diagram/mod.rs` (registry); Test `tests/water.rs`,
`tests/diagram.rs`.

**Interfaces:**
- Consumes: task 1's `Hyd`, `head`, `dh`, `sq`, `sqp`, `slope`, `check_stability`, `out_ok`.
- Produces: output ports as in the spec table: `spillway_gate.opening/flow`, `weir.flow/overtopping`,
  `turbine.flow/p_mw/head`, `miter_gate.position/open/closed/blocked/flow`.

- [ ] **Step 1: Write the failing tests** in `tests/water.rs`:

```rust
#[test] fn spillway_flow_matches_orifice() // width 10, max_open 2, crest 5, cd 0.6, cmd 0.5 settled, pool head 15:
    // flow = 0.6*10*1.0*sqrt(2*9.81)*sqrt(10) ± 1e-9 relative (pool a reservoir so head is fixed)
#[test] fn weir_overflows_above_crest_only() // reservoir head 16.5 over crest 16, length 10, cw 1.7:
    // flow = 1.7*10*0.5*sqrt(0.5) ± 1e-9 relative; at head 15.9 flow == 0 and overtopping false
#[test] fn turbine_power_is_rho_g_q_h_eta() // reservoirs 15 and 5, q_max 200, h_rated 10, eta 0.9, gate 0.5:
    // flow = 100 ± 1e-9, p_mw = 1000*9.81*100*10*0.9/1e6 ± 1e-9, head = 10
#[test] fn one_way_links_never_reverse() // heads swapped (5 upstream, 15 downstream): turbine flow, p_mw,
    // spillway flow, weir flow all == 0.0 and finite
#[test] fn commands_are_clamped() // valve cmd 2 -> position 1; spillway cmd -1 -> opening 0
#[test] fn miter_gate_interlock() // tank 6000 m2 init 5 vs reservoir 15, cv_open 500: cmd 1 -> after 200 s
    // position == 0 and blocked == 1; fill the tank to 14.9 via a valve, then position reaches 1 and blocked == 0
#[test] fn interlock_only_holds_a_closed_gate() // dh 0: cmd 1 for 45 s (position ~0.5), cmd 0 for 10 s,
    // drain the tank side so |dh| > 0.3, cmd 1: position keeps rising to 1
#[test] fn open_gate_settles_without_overshoot() // two tanks 0.2 m apart joined by an open miter gate:
    // the higher never falls below the final level by more than 1e-3, levels meet within 1e-3
#[test] fn unpowered_gates_hold() // spillway and miter gate with powered = 0 mid-stroke: no movement
```

  And `rejects_bad_fluid_params` in `tests/diagram.rs`: `width`, `max_open`, `q_max`, `h_rated`, `cv_open`,
  `length`, `stroke_s` `must be greater than 0`; `eta` `must be within (0, 1]`.

- [ ] **Step 2: Run, expect failure** — unknown type `spillway_gate`.

- [ ] **Step 3: Registry** — the four blocks with the spec table's ports and params (all params Const; required as
  marked there; defaults `cd` 0.6, `stroke_s` 300 spillway / 90 miter, `init` 0, `cw` 1.7, `eta` 0.9,
  `max_head` 0.3). `cmd` on `miter_gate` is a binary signal; `gate` on `turbine` is analog.

- [ ] **Step 4: Lowering**, using the spec table's formulas with `sqp` for every one-way flow and `out_ok` on the
  upstream end:
  - `spillway_gate` `s`: state `s.opening`, `toward` target `clamp(cmd, 0, 1) * max_open`, rate
    `powered ? max_open / stroke_s : 0`; `s.flow = cd * width * s.opening * sqrt(2 G) * sqp(head_a - crest)`.
  - `weir` `w`: `w.flow = cw * length * max(head_a - crest, 0) * sqp(head_a - crest)`; `w.overtopping = w.flow > 0`.
  - `turbine` `u`: `u.head = max(dh, 0)`; `u.flow = q_max * clamp(gate, 0, 1) * sqp(dh) / sqrt(h_rated)`;
    `u.p_mw = RHO * G * u.flow * u.head * eta / 1e6`.
  - `miter_gate` `m`: state `m.position`, target `cmd ? 1 : 0`, rate
    `powered && !(cmd && m.position < 0.01 && abs(dh) > max_head) ? 1 / stroke_s : 0`;
    `m.flow = cv_open * m.position * m.position * sq(dh)`; `open`, `closed`, `blocked` (Binary) as in the spec.

- [ ] **Step 5: Slopes** in `slope`: miter `cv_open / sqrt(H_LIN)`; turbine `q_max / sqrt(h_rated * H_LIN)`;
  spillway `cd * width * max_open * sqrt(2 G) / sqrt(H_LIN)`; weir `1.5 * cw * length * sqrt(max(elev + depth -
  crest, H_LIN))` of its upstream tank (0 on a reservoir).

- [ ] **Step 6: Run, expect pass**; `make check`; `$IN mutator` on the changed files.

- [ ] **Step 7: Commit** — `feat(studio): spillway gate, weir, turbine and miter gate blocks`.

### Task 3: vessel (bead `ferrofire-7ou.14.3`)

**Files:** Modify `src/model/diagram/fluid.rs`, `src/model/diagram/mod.rs` (registry, `ports_of`); Test
`tests/water.rs`, `tests/diagram.rs`.

**Interfaces:**
- Consumes: task 1's `lower` entry point.
- Produces: outputs `vessel.x`, `vessel.dir`; `fluid::arity(b: &Block) -> usize` (the `n` param, 0 when invalid).

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn vessel_waits_at_a_closed_barrier() // n 2, at [100, 200], length 300, speed 5, open1 0, open2 0:
    // after 60 s x is in (95, 100]; open1 1 -> after 30 s x in (100, 200]
#[test] fn vessel_go_false_stops_it() // go 0: x unchanged over 100 steps
#[test] fn vessel_bounces_at_the_ends() // both open: after 70 s dir == -1
```

  And in `tests/diagram.rs`: `block v: param `at` needs 2 entries, each within [0, length]` (wrong count; a value
  outside); `block v: input `open2` is not connected`.

- [ ] **Step 2: Run, expect failure.**

- [ ] **Step 3: Registry and ports** — `vessel`: ports `port("open1", In)` (expanded to `open1..openN` in `ports_of`
  for `vessel`, like `in1` for variadic signal blocks), `opt_in("go")`, `out("x")`, `out("dir")`; params `n`, `at`
  (List), `length`, `speed` required, `x0`, `dir0` optional Const.

- [ ] **Step 4: Lowering** — one `doc.bodies` entry named the block id: `speed` = `(go != 0 ? speed : 0)` (`go` 1 when
  unwired), `init {x: x0, dir: dir0}`, `barriers` `{at: at[i], open: <symbol wired to open{i+1}>}`, `bounce [0,
  length]`; outputs `v.x` and `v.dir` read the body (as `models/waterway.yaml` reads `boat.x`).

- [ ] **Step 5: Run, expect pass**; `make check`; mutator.

- [ ] **Step 6: Commit** — `feat(studio): vessel block`.

### Task 4: `models/lock-and-dam.yaml`, scenarios, bench and docs (bead `ferrofire-7ou.14.4`)

**Files:**
- Create: `models/lock-and-dam.yaml` (a `version: 2` diagram with `at` positions laid out left to right: river and
  upper pool, dam row, lock row, lower pool, grid below)
- Modify: `Makefile` (`lock-and-dam-bench`), `docs/studio.md` (a "Water blocks" section: each block's ports, params,
  formula, and the stability message), `README.md` (the "Moving things" row mentions the water blocks)
- Test: `tests/water.rs`

**Interfaces:**
- Consumes: every block from tasks 1-3; the power blocks, `compare`, `breaker`, `input`, `output`.
- Produces: tag names later tasks and plan 5b use: inputs `river.inflow`, `fill_valve.cmd`, `empty_valve.cmd`,
  `upper_gate.cmd`, `lower_gate.cmd`, `spillway.cmd`, `turbine.gate`, `vessel.go`, `br23.closed`; outputs every
  block output the HMI needs, at least `upper_pool.level`, `chamber.level`, `upper_gate.position`,
  `upper_gate.blocked`, `lower_gate.position`, `lower_gate.blocked`, `fill_valve.position`, `empty_valve.position`,
  `spillway.flow`, `dam.overtopping`, `turbine.p_mw`, `vessel.x`.

- [ ] **Step 1: The model.** `dt 0.1`, substeps as the guard requires (expected 1). Sizes:
  - `upper_pool` tank area 2e6, depth 18, init 15; `river` input `river.inflow` default 300 into its `inflow`;
  - `lower_pool` reservoir head 5;
  - `spillway` width 40, max_open 10, crest 5; `dam` weir length 300, crest 16; `turbine` q_max 200, h_rated 10;
  - `chamber` tank area 6130, depth 18, init 5; `fill_valve` (upper pool to chamber) and `empty_valve` (chamber to
    lower pool) cv 65, stroke 60; `upper_gate` and `lower_gate` miter, cv_open 500;
  - `vessel` n 2, at [100, 200], length 300, speed 2, open1 `lower_gate.open`, open2 `upper_gate.open`;
  - grid as `models/pump-station.yaml` (3 buses, bus 1 slack) with a generator (pmax 25) on bus 2 whose `p_set` is
    `turbine.p_mw`, line 2-3 behind breaker `br23`, and `compare(bus3.voltage > 0.9)` into every actuator's
    `powered`.

- [ ] **Step 2: Write the scenario tests** (load `models/lock-and-dam.yaml`):

```rust
#[test] fn upbound_lockage() // writes in order, each when the previous condition holds:
    // lower_gate.cmd 1; vessel.x > 120 -> lower_gate.cmd 0; lower_gate.closed -> fill_valve.cmd 1;
    // |chamber.head - upper_pool.head| < 0.01 * upper_pool.head -> upper_gate.cmd 1;
    // assert vessel.x > 200 within 3600 s, and upper_gate.blocked never 1
#[test] fn interlock_on_the_real_lock() // upper_gate.cmd 1 at rest: after 300 s position 0, blocked 1
#[test] fn flood_overtops_the_dam() // all gates shut, turbine.gate 0, river.inflow 600: upper_pool.level rises,
    // dam.overtopping goes 1, level settles (|inflow - dam.flow| < 0.01 * inflow) with upper_pool.full never 1
    // (about 150_000 steps; cap at 200_000)
#[test] fn turbine_drives_the_generator() // turbine.gate 1: generator p within 0.1 MW of turbine.p_mw
#[test] fn dead_bus_freezes_gates() // fill_valve mid-stroke, br23.closed 0: position constant 100 steps;
    // br23.closed 1: it moves again
#[test] #[ignore] fn one_hour_in_real_time() // release build: 36_000 steps, p99 step time < 1 ms (prints p50/p99/max)
```

- [ ] **Step 3: Run, expect pass** — `$IN cargo test --test water`. Tune sizes within the spec's ranges if a scenario
  misses its bound; never loosen a bound.

- [ ] **Step 4: Bench target** — `lock-and-dam-bench: image src-free   # one hour of lock-and-dam at dt 0.1, p99 < 1 ms
  (manual, not in check)` running `$IN cargo test --release --test water -- --ignored one_hour_in_real_time
  --nocapture`. Run it on the Lima arm64 rig; record p50/p99/max in the task report.

- [ ] **Step 5: Docs**; `ferrofire check models/lock-and-dam.yaml --steps 600` and
  `ferrofire bundle --target aarch64 -o /tmp/ld models/lock-and-dam.yaml` both succeed in the container.

- [ ] **Step 6:** `make check`; mutator on `fluid.rs`.

- [ ] **Step 7: Commit** — `feat(studio): lock-and-dam example with lockage, flood and grid scenarios`.

### Task 5: fluid ports in the editor (bead `ferrofire-7ou.14.5`, blocked on `ferrofire-7ou.10`)

**Files:** Modify `studio/web/src/api.ts` (`PortInfo.kind` gains `"Fluid"`), the canvas port and wire components
plan 3 created, the theme (fluid colour in light and dark); Test: a Vitest unit and `studio/web/e2e/water.spec.ts`.

**Interfaces:**
- Consumes: `GET /api/blocks` (group `water`), ports with `kind: "Fluid"`, live run and writes from plan 3.

- [ ] **Step 1: Failing tests:**
  - Vitest `canConnect`: fluid-fluid true; fluid-electrical, fluid-signal false (whatever plan 3 names its
    connection rule; it reads `kind` from the API, never the block type).
  - Playwright `water.spec.ts`: the palette has a `water` group with 8 blocks; open `lock-and-dam`; start a live run;
    write `upper_gate.cmd` 1; within 10 s the `upper_gate.blocked` readout shows 1.
- [ ] **Step 2: Run, expect failure** — `make web-check`, `make web-e2e`.
- [ ] **Step 3: Implement**: a distinct fluid colour (pick a blue that passes plan 3's contrast check in both themes),
  refuse mismatched kinds in the connect handler with plan 3's existing inline message style.
- [ ] **Step 4: Run, expect pass** — `make web-check` and `make web-e2e` (studio started with `--dir models`).
- [ ] **Step 5: Commit** — `feat(studio): fluid ports and the water palette in the editor`.
