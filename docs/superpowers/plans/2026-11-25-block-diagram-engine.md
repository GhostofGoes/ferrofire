# Block-diagram engine and bundle (studio plan 1 of 4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ferrofire loads and runs `version: 2` block-diagram models (signal, control, power and system-frequency
blocks), ships `models/ieee9.yaml` with governors and AGC, and `ferrofire bundle` packs a model into one provider
executable.

**Architecture:** A v2 diagram is parsed into `Diagram`, validated, and **lowered onto the existing v1 internal `Doc`**
(inputs, ODE states with bounds, `toward` states, expression outputs, `power` with an inline case and `drive`
couplings), then compiled by the unchanged `Model::compile`. So `run`, `check`, `probe`, `simulink` and `explain` work on
v2 files through the one `Model::load_in` entry. Two additive runtime pieces exist only for v2: integrator resets and
refusal of writes to wire-driven power tags. `bundle` appends model files plus a checksummed trailer to a copy of a
ferrofire binary; a binary with a valid trailer runs as `ferrofire run` on its embedded model.

**Tech Stack:** Rust 2021 (rust-version 1.99), serde + serde-saphyr (already deps), sha2 (already a dep). No new crates.

**Spec:** `docs/superpowers/specs/2026-11-25-block-diagram-studio-design.md`

**Scope of this plan:** spec phases 1 to 4 and proofs 1 to 3. Studio server (API, MCP, events), the web editor, and the
range run (proof 5, ferrofire field-device RTUs plus a FEP) are later plans, filed as beads that this epic blocks.

## Global Constraints

- Build, test and gates run only in the container. Shorthand used below:
  `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux ff-rust:22.04"`.
  `make test` needs `make golden` first (it depends on it); `target/golden/case9.py` comes from there.
- Every task ends green on `make check` (fmt-check, clippy `--all-targets -D warnings`, tests, CRAP < 10 per function,
  dryer < 0.8). `make mutate` at the end of tasks 3, 5 and 7: no surviving mutants. Thresholds are not changed.
- `make mutate` rewrites `src/` in place: never build or test in the same checkout while it runs.
- v1 behaviour unchanged: every existing test passes unchanged except the assertion at `src/model.rs:1057` that
  `version: 2` is refused, which flips. The waterway trace golden (`tests/golden/waterway_trace.csv`) guards it.
- Provider wire unchanged: datagram v1, REP protocol, and bennu power tag names (`bus-N.*`, `branch-<c>_<f>-<t>.*`,
  `generator-<c>_bus-<b>.*`, `load-<c>_bus-<b>.*`).
- Block ids match `[a-z][a-z0-9_]*`, so a lowered signal named `<block>.<port>` is a plain identifier in the
  expression language and every load error that names a lowered signal names its block.
- `#![deny(unsafe_code)]` stays; no `unsafe` in new code.
- Comments: `ponytail:` marks a deliberate ceiling, as elsewhere in the repo.

## Review Focus

1. **A wire into an input port that already has one, or to a block or port that does not exist.** Expect a load error
   naming both ends of the wire. Task 1 test `rejects_bad_wires`.
2. **A parameter expression naming an unknown `param`, or a block missing a required parameter.** Expect an error
   naming the block id and the parameter. Task 1 test `rejects_bad_params`.
3. **An electrical terminal left unconnected, a line whose two ends are on the same bus, or two buses with one
   number.** Expect an error naming the block. Task 3 test `rejects_bad_network`.
4. **A breaker trip that islands the slack, or every generator going offline.** Expect no NaN anywhere: frequency
   follows the promoted reference, or holds when total inertia is 0. Task 7 test `islanding_the_slack_stays_finite`.
5. **A bundled file whose payload is truncated or edited.** Expect a hard error at startup, never a run of a partial
   model. Task 8 test `tampered_bundle_refuses_to_start`.

---

## File Structure

| File | Responsibility |
|---|---|
| `src/model/diagram/mod.rs` (create) | `Diagram`, `Block`, `Wire` types; parse/serialize; block registry; validation; `lower()` driver |
| `src/model/diagram/signal.rs` (create) | lowering of signal and control blocks |
| `src/model/diagram/power.rs` (create) | lowering of power blocks to an inline case plus drives and signal taps |
| `src/model/diagram/freq.rs` (create) | lowering of system frequency, governor, AGC |
| `src/model/diagram/import.rs` (create) | `Case` to power blocks |
| `src/model.rs` (modify) | `mod diagram`; version sniff in `load_in`; `resets` and driven-write refusal |
| `src/model/explain.rs` (modify) | v2 files explained through their lowered `Doc` |
| `src/power/case.rs` (modify) | `pub(crate)` on `Inline`, `IBus`, `IBranch`, `IGen` fields so lowering can build them |
| `src/bundle.rs` (create), `src/lib.rs`, `src/main.rs` (modify) | `bundle` subcommand, trailer detection at startup, `import-case` subcommand |
| `models/ieee9.yaml` (create) | IEEE 9-bus with governors and AGC |
| `tests/diagram.rs`, `tests/ieee9.rs`, `tests/bundle.rs` (create) | integration tests |

## Model format version 2 (pinned for every task)

```yaml
version: 2
dt: 0.05
substeps: 4                 # optional, as v1
params: {kp: 2.0}           # as v1
blocks:                     # a list, so order survives a save
  - {id: sp,  type: constant, params: {value: 1.5}, at: [40, 80]}
  - {id: err, type: sum, params: {signs: "+-"}, at: [160, 80]}
  - {id: lvl, type: output, params: {tag: tank.level}, at: [400, 80]}
wires:
  - {from: sp.out, to: err.in1}
publish: [tank.level]       # optional: order of Output-block tags; default is block order
```

- `at` is editor layout, ignored by lowering. `params` values are numbers, strings, lists or expressions over
  top-level `params` (a string is compiled as an expression where the registry says the parameter is numeric).
- Input ports are `in`, `in1..inN`; output ports are `out` unless a block defines named outputs. Electrical terminals
  are `t` (one-terminal devices) or `a`/`b` (lines, transformers). Electrical wires are undirected.
- Lowered names: the output port `p` of block `b` is the v1 symbol `b.p`. Input/Output blocks use their `tag` param
  instead, so published tags keep the names RTUs expect.
- Publish order: Output-block tags in `publish` order (else block order), then the power tag set exactly as a v1 doc
  with `power: {tags: pypower}` publishes it.

---

### Task 1: v2 diagram core, validation and basic signal blocks

**Files:**
- Create: `src/model/diagram/mod.rs`, `src/model/diagram/signal.rs`, `tests/diagram.rs`
- Modify: `src/model.rs` (add `mod diagram;` next to `mod explain;`; dispatch in `load_in`; flip the test at line 1057),
  `src/model/explain.rs:246`

**Interfaces:**
- Produces:
  - `pub struct Diagram { pub version: u32, pub dt: f64, pub substeps: Option<usize>, pub params: Vec<(String, f64)>, pub blocks: Vec<Block>, pub wires: Vec<Wire>, pub publish: Option<Vec<String>> }` (serde, `deny_unknown_fields`; `params` serialized as a map in order)
  - `pub struct Block { pub id: String, #[serde(rename = "type")] pub ty: String, pub params: BTreeMap<String, Param>, pub at: Option<[f64; 2]> }`, `pub enum Param { Num(f64), Text(String), List(Vec<f64>) }` (untagged)
  - `pub struct Wire { pub from: String, pub to: String }`
  - `pub fn parse(yaml: &str) -> Result<Diagram, String>`, `pub fn to_yaml(d: &Diagram) -> String` (serde-saphyr; if its serializer cannot emit this, emit JSON with serde_json, which is valid YAML, and say so in a `ponytail:` comment)
  - Registry: `pub struct BlockType { pub name: &'static str, pub ports: &'static [Port], pub params: &'static [ParamSpec] }`, `pub struct Port { pub name: &'static str, pub dir: Dir, pub kind: PortKind }`, `pub enum Dir { In, Out, Terminal }`, `pub enum PortKind { Signal, Electrical }`, `pub struct ParamSpec { pub name: &'static str, pub required: bool, pub kind: ParamKind }`, `pub fn registry() -> &'static [BlockType]`. Studio (plan 2) serves this registry as-is; later tasks only append to it.
  - `pub(crate) fn lower(d: &Diagram) -> Result<Doc, String>` (`Doc` is the private v1 struct in `model.rs`; a child module may build it)
  - `pub(crate) fn sniff_version(yaml: &str) -> Result<u32, String>`: parses only `version` (the v1 `Doc` has `deny_unknown_fields`)

- [ ] **Step 1: Write failing tests in `tests/diagram.rs`**

```rust
#[test] fn v2_gain_sum_runs() {        // constant 2 -> gain 3 -> sum(+ +) with input u -> output y
    let mut m = Model::load(V2_GAIN_SUM).unwrap();
    m.apply_writes(&[("u".into(), Value::Analog(1.0))]);
    assert_eq!(m.get("y"), Some(Value::Analog(7.0)));
}
#[test] fn v1_models_unchanged() { /* waterway trace equals tests/golden/waterway_trace.csv, as tests/waterway.rs does */ }
#[test] fn rejects_bad_wires() {      // second wire into gain.in; wire from nosuch.out
    assert!(err(DOUBLE_INPUT).contains("g.in") && err(DOUBLE_INPUT).contains("c1.out") && err(DOUBLE_INPUT).contains("c2.out"));
    assert!(err(UNKNOWN_BLOCK).contains("nosuch"));
}
#[test] fn rejects_bad_params() {
    assert!(err(UNKNOWN_PARAM_REF).contains("block g") && err(UNKNOWN_PARAM_REF).contains("gain"));
    assert!(err(MISSING_REQUIRED).contains("block c") && err(MISSING_REQUIRED).contains("value"));
}
#[test] fn algebraic_loop_names_blocks() { assert!(err(LOOP_G1_G2).contains("g1") && err(LOOP_G1_G2).contains("g2")); }
#[test] fn round_trips_yaml() { let d = parse(V2_GAIN_SUM).unwrap(); assert_eq!(parse(&to_yaml(&d)).unwrap(), d); }
#[test] fn check_and_explain_accept_v2() { /* ferrofire check FILE --steps 2 exits 0; explain FILE y names block s */ }
```

- [ ] **Step 2: Run them to see them fail**
  Run: `$IN cargo test --test diagram`. Expected: compile errors (no `diagram` module).
- [ ] **Step 3: Implement** the types, `parse`, `to_yaml`, registry, validation and `lower` in `mod.rs`, and in
  `signal.rs` the blocks `constant{value}`, `input{tag, kind: analog|binary, default, min, max}` (out `out`),
  `output{tag, kind}` (in `in`), `gain{gain}`, `sum{signs}` (one `in1..inN` per sign char), `product{n}`,
  `expression{expr, n}` (inputs `in1..inN` referenced as `in1`… inside `expr`). Validation checks, in order: ids,
  types, required params, every wire end exists with matching kind and direction, at most one wire per input port,
  then lowering; the v1 cycle check reports loops by symbol name. `Model::load_in`: `sniff_version` first; 1 goes the
  existing path untouched, 2 goes `parse` then `lower` then `Model::compile`.
- [ ] **Step 4: Run the tests to see them pass**
  Run: `$IN cargo test --test diagram && make check`. Expected: PASS, gates green.
- [ ] **Step 5: Commit** `feat(model): version 2 block diagrams with basic signal blocks` (subject to the git rule at handoff).

### Task 2: dynamic, discrete and logic signal blocks

**Files:** Modify `src/model/diagram/signal.rs`, `src/model.rs` (resets); Test `tests/diagram.rs`

**Interfaces:**
- Consumes: Task 1 registry and `lower`.
- Produces: blocks `saturation{min,max}`, `deadband{width}`, `rate_limiter{rise,fall}`, `integrator{k, init, min, max}`
  (optional input `reset`, param `reset_value`), `lag{k,t}`, `lead_lag{t1,t2}`, `pid{kp,ki,kd,tf,min,max}`,
  `switch` (inputs `cond`, `in1`, `in2`), `compare{op: < <= > >= == !=}`, `and{n}`, `or{n}`, `not`,
  `lookup1d{x: [..], y: [..]}`, `unit_delay{init}`, `zoh{period, init}`.
- Runtime addition in `Model`: `resets: Vec<(usize, Node, Node)>` (slot, condition, value), applied after the step's
  bounds clamp; empty for v1. `Doc` gets `#[serde(skip)] resets` so v1 parsing is untouched.

Lowerings the implementer cannot infer (everything else is an expression):

| Block | Lowers to |
|---|---|
| `rate_limiter` | `toward` state, target = input, rate = `rise` (up) / `fall` (down) via a ternary on the sign of the error |
| `integrator` | ODE `x' = k*u` with v1 state `min`/`max`; reset entry when `reset` is wired |
| `lag` | ODE `x' = (k*u - x)/t` |
| `lead_lag` | ODE `x' = (u - x)/t2`; output `x + (t1/t2)*(u - x)` |
| `pid` | error input `in`. Integral ODE `i' = ki*e`, held at 0 while the unclamped output is past a limit and `e` pushes further (conditional integration). Derivative state `d' = (kd*e - d)/tf`, output part `(kd*e - d)/tf`. Output `clamp(kp*e + i + dpart, min, max)` |
| `unit_delay` | `toward` with `rate: 1e300` (output at step k+1 is the input at step k). `ponytail:` comment |
| `zoh` | `unit_delay` whose target is `tick ? u : self`, with a clock ODE `c' = 1` and `tick = floor((c+dt)/period) != floor(c/period)` |
| `lookup1d` | piecewise-linear ternary chain, ends held. `ponytail: O(n) chain, fine below ~50 points`. `x` must be strictly increasing and the same length as `y`, else a load error naming the block |

- [ ] **Step 1: Write failing tests**: `lag_reaches_63pct_at_t` (k=1, t=1, step 1.0: y(1 s) within 1e-3 of 0.632);
  `rate_limiter_caps_slope` (rise 2/s: y(0.5 s) = 1.0); `integrator_clamps_and_resets` (k=1, max 3: y(5 s) = 3;
  reset true gives y = reset_value next step); `pid_no_windup` (saturated 10 s then error reverses: output leaves the
  limit within 2 steps); `unit_delay_is_one_step`; `zoh_holds_for_period`; `lookup1d_interpolates_and_holds`
  (x [0,1,2], y [0,10,0]: 0.5 gives 5, 3 gives 0); `lookup1d_rejects_unsorted_x`; `switch_and_logic`.
- [ ] **Step 2: Run** `$IN cargo test --test diagram`. Expected: FAIL (unknown block types).
- [ ] **Step 3: Implement** the blocks in `signal.rs` and `resets` in `model.rs`.
- [ ] **Step 4: Run** `$IN cargo test --test diagram && make check`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(model): dynamic, discrete and logic diagram blocks`.

### Task 3: power blocks

**Files:** Create `src/model/diagram/power.rs`; Modify `src/power/case.rs` (field visibility only), `src/model/diagram/mod.rs` (registry); Test `tests/diagram.rs`

**Interfaces:**
- Consumes: Task 1 `lower`, v1 `PowerDef` (built with `inline`, `tags: "pypower"`, `islands: "deenergize"`, `drive`).
- Produces blocks:
  - `bus{number, type: slack|pv|pq, base_kv, vm, va, vmax, vmin}`: terminal `t`; outputs `voltage`, `angle`
  - `line{r, x, b, rate}`: terminals `a`, `b`; outputs `p_from`, `q_from`, `active`
  - `transformer{r, x, tap, shift, rate}`: terminals `a`, `b`; outputs as `line`
  - `breaker{on: <line or transformer id>}`: optional input `closed`; output `closed`
  - `generator{pg, qg, vg, pmin, pmax, qmin, qmax, h_s}`: terminal `t`; optional input `p_set` (MW); outputs `p`, `q`, `online`
  - `load{p_mw, q_mvar}`: terminal `t`; optional inputs `p`, `q`; outputs `p`, `q`
- Lowering: one inline case for every power block in the diagram (bus number from `bus.number`; branch from/to from
  the buses on `a`/`b`). A wired input becomes a `power.drive` entry on the bennu tag (`breaker.closed` drives
  `branch-<c>_<f>-<t>.active`; `generator.p_set` drives `generator-<c>_bus-<b>.mw`, except on a slack bus, where it gets
  no drive and feeds only the frequency block; `load.p`/`q` drive `load-1_bus-<b>.mw`/`.mvar`). Output ports are
  expressions over the bennu tags (`` `bus-3`.voltage ``). `generator.online` = `active && bus voltage > 0`.

- [ ] **Step 1: Write failing tests**: `three_bus_matches_pump_station_case` (a v2 diagram of the 3-bus feeder in
  `models/pump-station.yaml` gives the same `bus-3.voltage` and `bus-3.angle` as the v1 file, within 1e-9);
  `wired_breaker_trips_line` (input `trip` wired through `not` to `breaker.closed`; write `trip=1` and
  `branch-1_2-3.active` reads 0, `bus-3.voltage` reads 0); `power_tags_published_like_pypower` (the tag list equals the
  v1 file's power tags, in order); `rejects_bad_network` (unconnected terminal, line with both ends on one bus,
  duplicate bus number: each error names the block).
- [ ] **Step 2: Run** `$IN cargo test --test diagram`. Expected: FAIL.
- [ ] **Step 3: Implement** in `power.rs`; make the `case::Inline` family's fields `pub(crate)`.
- [ ] **Step 4: Run** `$IN cargo test --test diagram && make check && make mutate`. Expected: PASS, no survivors.
- [ ] **Step 5: Commit** `feat(model): power blocks lower to one network case`.

### Task 4: case import and the IEEE 9-bus grid

**Files:** Create `src/model/diagram/import.rs`, `tests/ieee9.rs`; Modify `src/main.rs` (subcommand `import-case`)

**Interfaces:**
- Consumes: Task 3 blocks; `power::case::load_file(&Path) -> Result<Case, String>`.
- Produces: `pub fn import_case(case: &Case) -> Diagram` (bus blocks `bus_<n>`, lines `line_<f>_<t>`, transformers
  where `TAP != 0` or `SHIFT != 0`, `gen_<bus>`, `load_<bus>`, `breaker_<f>_<t>` on every branch; `at` on a simple grid);
  CLI `ferrofire import-case CASE.{py,m}` prints `to_yaml` of it.

- [ ] **Step 1: Write failing test** `case9_import_matches_golden` in `tests/ieee9.rs`: import `target/golden/case9.py`,
  load the diagram, and compare every `bus-N.voltage` and `bus-N.angle` to the `Power` of the case loaded directly
  (the same comparison `tests/pypower.rs` makes against the PYPOWER golden): within 1e-4 pu and 1e-3 degrees.
- [ ] **Step 2: Run** `$IN cargo test --test ieee9`. Expected: FAIL.
- [ ] **Step 3: Implement** `import.rs` and the subcommand.
- [ ] **Step 4: Run** `$IN cargo test --test ieee9 && make check`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(model): import MATPOWER/PYPOWER cases as power blocks`.

### Task 5: system frequency, governor and AGC

**Files:** Create `src/model/diagram/freq.rs`; Modify registry; Test `tests/diagram.rs`

**Interfaces:**
- Consumes: Task 3 generator lowering (its `p_set` source expression, `online`, bennu `mw` tag), Task 2 ODE/bounds.
- Produces blocks:
  - `system_frequency{f0 = 60, base_mva = 100, d = 1.0}`: no inputs; outputs `dw` (pu), `hz`, `df_hz`. At most one per
    diagram.
  - `governor{r = 0.05, tg = 0.5, rating_mw, p_min, p_max, participation = 0}`: inputs `dw`, `p_set` (MW), optional
    `agc` (MW); output `pm` (MW), state initialised to `p_set`.
  - `agc{ki = 0.1, bias_mw_per_hz, limit_mw}`: input `df_hz`; output `z` (MW).
- Equations (pinned; per unit on `base_mva`; H of each generator from its `h_s`, already on `base_mva`):
  - generator g: `on_g` = its `online`; `pm_g` = the expression wired into its `p_set` (else its `pg` param); `pe_g` = its solved `mw` tag
  - `H = Σ on_g * h_s_g`; `dw' = (Σ on_g*(pm_g - pe_g)/base_mva - d*dw) / (2*H)`, and `dw' = 0` when `H == 0`
  - governor: `pm' = (p_set + participation*agc - (rating_mw/r)*dw - pm)/tg`, state bounds `[p_min, p_max]`
  - agc: `z' = -ki*(bias_mw_per_hz*df_hz)`, state bounds `[-limit_mw, limit_mw]`
  - droop steady state (test oracle): `dw_ss = -(dP/base_mva) / (Σ_online (rating_mw/base_mva)/r + d)`

- [ ] **Step 1: Write failing tests** on a 2-bus diagram (slack generator and one PV generator with governors, one load):
  `load_step_settles_at_droop` (AGC off; step the load by +20 MW with a write to `load-1_bus-2.mw`; at 30 s simulated
  `dw` is within 2% of `dw_ss`); `agc_restores_nominal` (AGC on: `|hz - 60| < 0.01` by 120 s); `balanced_start_is_flat`
  (no event: `|df_hz| < 1e-4` over 10 s); `offline_generator_drops_inertia` (trip the PV unit's breaker: `H` falls to
  the slack's `h_s` and `dw` stays finite).
- [ ] **Step 2: Run** `$IN cargo test --test diagram`. Expected: FAIL.
- [ ] **Step 3: Implement** `freq.rs`.
- [ ] **Step 4: Run** `$IN cargo test --test diagram && make check && make mutate`. Expected: PASS, no survivors.
- [ ] **Step 5: Commit** `feat(model): system frequency, governor and AGC blocks`.

### Task 6: refuse writes to wire-driven power tags

**Files:** Modify `src/model.rs`, the REP write reply in `src/bennu.rs`; Test `tests/diagram.rs`, `tests/bennu.rs`

**Interfaces:**
- Consumes: Task 3 drives.
- Produces: `Model::write_refusal(&self, tag: &str) -> Option<String>` returning
  `` `<tag>` is driven by wire <from> -> <to> `` for a driven tag of a v2 model, else `None`. For those tags
  `writable()` and `write_spec()` report not writable and `apply_writes` rejects them. v1 models behave as today
  (their drive tags stay as they are).

- [ ] **Step 1: Write failing tests**: `driven_tag_write_refused` (write `branch-1_2-3.active` on the Task 3 wired
  breaker diagram: rejected, value unchanged, `write_refusal` names `n.out -> brk.closed`); in `tests/bennu.rs`
  `rep_write_to_driven_tag_errors` (the REP reply carries the refusal text); `v1_drive_unchanged` (pump-station write
  behaviour as before).
- [ ] **Step 2: Run** `$IN cargo test --test diagram --test bennu`. Expected: FAIL.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** `$IN cargo test --test diagram --test bennu && make check`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(model): refuse writes to wire-driven power tags in v2 models`.

### Task 7: `models/ieee9.yaml`

**Files:** Create `models/ieee9.yaml` (start from `ferrofire import-case target/golden/case9.py`, then add the blocks);
Test `tests/ieee9.rs`

Contents: the imported grid; `h_s` 23.64, 6.40, 3.01 on generators at buses 1, 2, 3; ratings from case9 `pmax`; a
`system_frequency` (f0 60, base 100, d 1.0); one governor per generator (r 0.05, tg 0.5, `p_set` = case9 dispatch, the
slack's = its solved PG at t = 0 so the start is balanced; participation 1/3 each); one `agc` with
`bias_mw_per_hz = Σ(rating/r)/f0 + d*base/f0` (the natural response); Output blocks `freq.hz`, `freq.df_hz`,
`agc.z`. Breakers unwired, so RTUs trip them through `branch-…active`.

- [ ] **Step 1: Write failing tests** in `tests/ieee9.rs`: `ieee9_steady_state_matches_case9` (t = 0 voltages and
  angles within 1e-4 pu / 1e-3 degrees of the case9 golden; 10 s idle with `|df_hz| < 1e-4`); `ieee9_gen3_trip`
  (open the branch to bus 3 at 1 s: `hz` dips below 60, with AGC on returns within 0.01 Hz by 120 s);
  `islanding_the_slack_stays_finite` (open the slack's branch: every published value finite for 30 s; then open every
  generator's branch: `hz` holds, no NaN); `ieee9_step_fits_dt` (1000 steps in under `1000*dt` wall time, debug
  build, and print the mean).
- [ ] **Step 2: Run** `$IN cargo test --test ieee9`. Expected: FAIL (no model).
- [ ] **Step 3: Write the model**.
- [ ] **Step 4: Run** `$IN cargo test --test ieee9 && make check && make mutate`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(models): IEEE 9-bus with governors and AGC`.

### Task 8: `ferrofire bundle`

**Files:** Create `src/bundle.rs`, `tests/bundle.rs`; Modify `src/lib.rs`, `src/main.rs`

**Interfaces:**
- Produces:
  - `pub fn write(base: &Path, model: &Path, target: Arch, out: &Path) -> Result<(), String>`, `pub enum Arch { X86_64, Aarch64 }`
    (the base's ELF `e_machine` must match: 0x3E, 0xB7; else an error naming both)
  - `pub fn embedded(exe: &Path) -> Result<Option<Bundle>, String>`, `pub struct Bundle { pub files: Vec<(String, Vec<u8>)> }`
    (first file is the model; the rest are the v1 `power.case` files it references, by relative path)
  - Format: base bytes, then for each file `u32 LE name length, name, u64 LE length, bytes`, then a trailer of
    `u64 LE payload length`, 32-byte SHA-256 of the payload, and 8 bytes of magic `FFBNDL01`. Read only the trailer to
    detect; a present trailer with a bad checksum or length is an error.
  - CLI: `ferrofire bundle MODEL --target x86_64|aarch64 [--base PATH] -o OUT` (base defaults to the running
    executable; mode 0755).
  - Startup in `main`: after the install-name (argv[0]) dispatch, if `embedded(current_exe)` is `Some` and argv has no
    subcommand (no arguments, or the first starts with `-`), extract the files to
    `temp_dir()/ferrofire-bundle-<first 16 hex of the checksum>/` and run as `ferrofire run --model <dir>/<model> <args…>`.
    An explicit subcommand wins, so a bundled file still runs `field-device`, `probe` and the rest.

- [ ] **Step 1: Write failing tests**: `bundle_round_trip` (write then `embedded` gives the same model bytes);
  `bundled_provider_serves_model` (bundle the test binary with `models/ieee9.yaml`, start it with no subcommand and the
  REP/publish endpoint flags `tests/bennu.rs` uses, and read `freq.hz` = 60 over REP); `subcommand_wins`
  (`bundled check models/waterway.yaml --steps 1` runs waterway); `wrong_arch_refused`;
  `tampered_bundle_refuses_to_start` (flip one payload byte: exit non-zero, stderr names the checksum).
- [ ] **Step 2: Run** `$IN cargo test --test bundle`. Expected: FAIL.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** `$IN cargo test --test bundle && make check && make deny`; then build both bases with
  `./build-linux.sh` and `PLATFORM=linux/amd64 ./build-linux.sh` and bundle `models/ieee9.yaml` for each
  (`file OUT` names the right architecture). Expected: PASS.
- [ ] **Step 5: Commit** `feat: ferrofire bundle packs a model into one provider executable`; update `README.md` (one
  row in the table, one usage line).

---

## Later plans (beads blocked by this epic)

- **Plan 2, studio server**: `ferrofire studio`, JSON API, MCP over HTTP and stdio, live event stream, bundle and
  import operations, all over this plan's `registry()`, `parse`/`to_yaml`, `lower` and `bundle::write`.
- **Plan 3, web editor**: `studio/web/` (TypeScript, React, React Flow, Vite); blocked by plan 2.
- **Plan 4, range proof**: spec proof 5 on the Lima phēnix rig: bundled aarch64 `ieee9` provider, ferrofire
  field-device RTUs, a FEP gateway re-serving over DNP3, one stock bennu RTU. Needs only this plan.
- Already filed: generating field-device and FEP `config.xml` from the diagram (follow-up of `ferrofire-7ou`).
