# IBR Blocks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Four studio blocks, `pv`, `wind_turbine`, `battery` and `inverter` in a new palette group `ibr`, that behave like a real solar, wind or storage plant behind SCADA tags and inject P and Q into the existing power flow.

**Architecture:** A new `src/model/diagram/ibr.rs` (beside `power.rs`, `freq.rs`) recognises the four blocks (`is_ibr`), checks them and lowers them to the unchanged v1 `Doc`: closed-form expressions for pv and wind, one SOC state for the battery, and for the inverter two lagged states (P, Q) plus one extra negative-load row per inverter appended to the power case. Blocks pass MW over ordinary signal wires; the inverter reads the last solved bus voltage and its island's frequency (`freq::island_dw`) and is never a `generator`.

**Tech Stack:** Rust (ferrofire) in the `ff-rust` container, TypeScript/React in `studio/web`.

**Spec:** `docs/superpowers/specs/2026-11-28-ibr-blocks-design.md` (sections "Decided in this design" and "Settled before the build" win over the earlier parameter list where they differ).

## Global Constraints

- "Nothing that existing models publish changes, byte for byte; no existing model file changes." A diagram without these blocks lowers to what it does today; the inverter's load row is appended after existing rows only when an inverter exists.
- No new engine syntax, port kind or solver feature; `/api/blocks`, MCP and the editor stay generic (only registry rows, `GROUPS`, `ORDER` and layout group checks change in web code).
- Powers in MW and Mvar, `mbase` in MVA, `kwp` in kW, battery energy in MWh, time in seconds; power base 100 MVA fixed in `power.rs`.
- Defaults: `gamma` -0.004 per degC, `noct` 45, `eta_rt` 0.9 (each way its square root), `tg` 0.02 s (clamped to at least 2*dt), `pmax` 1, `pmin` -1 pu, frequency-watt droop `fw_k` 0.05, `f0` 60 Hz when no `system_frequency` block.
- The inverter has no inertia, keeps no island alive (no in-service generator: 0 V, injects nothing), never exceeds `mbase`; the battery never leaves `[soc_min, soc_max]`.
- Numbers from a standard or paper are cited (document, clause, table); the pv `gamma`, `noct` and IEEE 1547 points are marked unverified unless read from the source. Never invent.
- `make check` green; scoped `$IN mutator <files>` with 0 survivors per task over the `src/` files changed; studio web tests when web code changes. No hardware, no push, no existing test bound loosened, no published bytes of an existing model changed.
- Commits: explicit paths, conventional subject, plain-English body with numbers, `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, no claude.ai session links.

## Review Focus

1. Several inverters on one bus, and an inverter on a slack or pv bus: three on one pq bus sum correctly, slack/pv is a validation error naming the block (Task 4: `three_inverters_on_one_bus_add_up`, `inverter_on_slack_bus_is_rejected`).
2. Dead bus or `enable` 0: `p`, `q`, `status` 0, no NaN, `p_curt` per spec item 9, and recovery when the bus returns (Task 4: `dead_bus_reads_zero_and_recovers`).
3. Battery commanded past its limits or with `e_mwh` tiny and a large step: SOC stays in `[soc_min, soc_max]`, never NaN (Task 3: `soc_never_leaves_limits_under_extreme_command`).
4. Wind lookup tables that are malformed (not increasing, length mismatch, one point, negative p) and `cut_out` at or below the table's first point: a validation error naming the param, never a silent curve (Task 2: `bad_wind_tables_are_rejected`).
5. Irradiance negative or a very cold cell (`1 + gamma*(T-25)` large): pv output clamps at 0 and stays finite (Task 2: `pv_clamps_at_zero`); `p_set` below 0 on a DC-source inverter floors at 0 (Task 4: `p_set_below_zero_floors_for_dc_source`).

---

### Task 1: Registry rows, ibr group and validation (bead ferrofire-613.1)

**Files:**
- Create: `src/model/diagram/ibr.rs`, `tests/ibr.rs`
- Modify: `src/model/diagram/mod.rs` (`REGISTRY` 39 -> 43 rows, `mod ibr;`, `check_kind`, `is_signal`, `lower`)

**Interfaces:**
- Produces: `ibr::is_ibr(ty: &str) -> bool`; `ibr::check(b: &Block) -> Result<(), String>`; `ibr::lower(d: &Diagram, drv: &Drivers, doc: &mut Doc) -> Result<(), String>` (called after `freq::lower` in `diagram::lower`; Tasks 2-5 fill in each block and until then a block of that type errors `block <id>: <type> is not lowered yet`).
- Registry (group `ibr`; ports and params pinned): `pv` in `g`, `t_cell`(opt), `t_amb`(opt), out `p_dc`, `p_avail`, `status`, params `kwp` (req Num), `gamma`, `noct` (opt Num). `wind_turbine` in `v`, out `p_dc`, `p_avail`, `status`, params `cut_in`, `rated_speed`, `p_rated_mw` (opt Num), `cut_out` (req Num), `curve_v`, `curve_p` (opt List). `battery` in `p`, out `soc`, `p_dis_avail`, `p_chg_avail`, `status`, params `e_mwh`, `p_dis_max_mw`, `p_chg_max_mw` (req Num), `eta_rt`, `soc_min`, `soc_max`, `soc_init` (opt Num). `inverter` terminal `t`; in (all opt) `p_dc`, `p_set`, `p_hi`, `p_lo`, `q_set`, `enable`; out `p`, `q`, `p_avail`, `p_curt`, `status`, `hz`, `v`; params `mbase` (req), `pmax`, `pmin`, `qmax`, `qmin`, `tg`, `rrpwr`, `rrpwr_dn` (opt Num), `priority` (Text, `p`|`q`), `vv_v`, `vv_q`, `fw_db_hz`, `fw_k` (opt; `fw_db_hz`, `fw_k` Num, `vv_*` List).

- [ ] **Step 1: Write the failing tests** in `tests/ibr.rs`, parsing inline v2 YAML as `tests/diagram.rs` does:
  - `registry_lists_the_ibr_group`: `registry()` has 43 rows and exactly `pv`, `wind_turbine`, `battery`, `inverter` in group `ibr`, with the port names above.
  - `bad_wind_tables_are_rejected`: `curve_v` not strictly increasing, `curve_p` of another length, one point, a negative `curve_p`, only one of the two lists, and `cut_out` at or below `curve_v[0]` each fail `check` with an error naming the param. Without a table, `cut_in >= rated_speed`, `rated_speed >= cut_out` and `p_rated_mw <= 0` fail.
  - `pv_needs_a_positive_kwp_and_battery_a_sane_envelope`: `kwp <= 0`, `e_mwh <= 0`, `eta_rt` outside (0, 1], `soc_min >= soc_max`, `soc_init` outside the limits, negative `p_*_max_mw` fail.
  - `inverter_checks`: neither `p_dc` nor `p_set` wired; `p_dc` with `p_hi` or `p_lo`; `priority` not `p`/`q`; `mbase <= 0`; `vv_v`/`vv_q` not both given, not 4 points, `vv_v` not increasing; `fw_k <= 0` each fail with an error naming the block.
  - `unchanged_models_still_lower`: `models/ieee9.yaml` parses and lowers.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test ibr`
- [ ] **Step 3: Add the four registry rows** (follow the `generator` row's style, `opt_in`, `opt_num`, `req_num`, `spec(..., ParamKind::List)`), one-sentence docs; `ibr::is_ibr`, `ibr::check` (per-block param checks above, wire checks that need the diagram, such as "an inverter wired both `p_dc` and `p_hi`", live in a `check_wires(d: &Diagram)` called from `check_blocks`); the bus-type rule needs `power::` helpers and lands in Task 4. `is_signal` excludes `is_ibr`.
- [ ] **Step 4: Run** `$IN cargo test --test ibr --test diagram --test layout` (all pass).
- [ ] **Step 5: Gates and commit.** `make check`; `$IN mutator src/model/diagram/ibr.rs src/model/diagram/mod.rs`, 0 survivors. Commit `feat(studio): ibr blocks in the registry with validation`.

### Task 2: pv and wind_turbine blocks (bead ferrofire-613.2)

**Files:**
- Modify: `src/model/diagram/ibr.rs` (`lower`, `pv`, `wind`), `docs/studio.md` (group `ibr` in the `/api/blocks` row; `pv` and `wind_turbine` rows in a new "IBR blocks" section with the formulas)
- Test: `tests/ibr.rs`

**Interfaces:**
- Consumes: Task 1's `ibr::lower`, `check`; `signal::out_def`/`freq::out` style output helpers (`freq::out(doc, b, port, expr)`).
- Produces: outputs `{id}.p_dc`, `{id}.p_avail` (same expression), `{id}.status` (1 when `p_dc > 0`... pv: 1 when `g > 0`; wind: 1 when `v >= cut_in` and `< cut_out`).

- [ ] **Step 1: Write the failing tests**, running the lowered diagram (`input` blocks driving `g`, `t_cell`, `t_amb`, `v`; read ports through the model's peek as `tests/islands.rs` does):
  - `pv_matches_the_formula`: `kwp` 1000: `g` 1000, `t_cell` 25 -> `p_dc` 1.0 MW; `g` 800, `t_cell` 45 -> `1.0 * 0.8 * (1 - 0.004*20)` = 0.736; `t_amb` 30, `g` 800, `noct` 45 -> `Tcell = 30 + 25/800*800` = 55, value `0.8 * (1 - 0.004*30)` = 0.704; neither temperature -> 25 degC.
  - `pv_clamps_at_zero`: `g` -50 -> 0; `gamma` -0.004 with `t_cell` 400 -> 0, finite.
  - `wind_curve_points`: cut-in 3, rated 12, cut-out 25, `p_rated_mw` 3: v 2 -> 0; 12 and 20 -> 3; 25 -> 0; v 7.5 -> `3*(7.5^3 - 27)/(12^3 - 27)` = 0.5457 (to 1e-4); `status` 0 at 2 and 25, 1 at 12.
  - `wind_table_reproduces_and_interpolates`: `curve_v` [3, 6, 12], `curve_p` [0.1, 1, 3], `cut_out` 25: its own points, 9 -> 2.0, 2 -> 0, 25 -> 0, 20 -> 3.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test ibr`
- [ ] **Step 3: Implement** `fn pv(b, drv, doc)` and `fn wind(b, drv, doc)` in `ibr.rs` as pure expressions; the table lowers to a chain of `if()` (one segment per pair, hard `cut_out` outermost).
- [ ] **Step 4: Run** `$IN cargo test --test ibr` (pass).
- [ ] **Step 5: Gates and commit.** `make check`; scoped mutator on `ibr.rs`, 0 survivors. Commit `feat(studio): pv and wind_turbine blocks`.

### Task 3: battery block (bead ferrofire-613.3)

**Files:**
- Modify: `src/model/diagram/ibr.rs` (`battery`), `docs/studio.md` (battery row)
- Test: `tests/ibr.rs`

**Interfaces:**
- Consumes: Task 1 registry; state/ODE emission as `freq.rs` does (`doc.states`).
- Produces: state `{id}.soc`; outputs `soc`, `p_dis_avail`, `p_chg_avail`, `status` (1 while `soc` is inside the limits, 0 otherwise... pinned: 1 always when `p_dis_avail > 0 || p_chg_avail > 0`). Convention used by Task 4 and the plant model: `p` discharge positive; wire `p_dis_avail` -> inverter `p_hi`, `-p_chg_avail` -> `p_lo`, inverter `p` -> battery `p`.

- [ ] **Step 1: Write the failing tests** (battery alone with an `input` driving `p`; dt as the diagram's):
  - `charging_stores_with_the_efficiency`: `e_mwh` 100, `eta_rt` 0.81, `soc_init` 0.5, `p` -10 for 3600 s -> `soc` 0.59 within 1e-3.
  - `discharging_costs_the_efficiency`: `p` +10 for 3600 s -> 0.5 - 10/0.9/100 = 0.38889 within 1e-3.
  - `limits_stop_charge_and_discharge`: charge until `soc_max`: `soc` stops there, `p_chg_avail` 0; discharge to `soc_min`: `p_dis_avail` 0.
  - `availability_never_crosses_a_limit_in_one_step`: with `p = p_dis_avail` one step later `soc >= soc_min`; same for charge.
  - `soc_never_leaves_limits_under_extreme_command`: `e_mwh` 0.001, `p` +1e6 and -1e6: `soc` in `[soc_min, soc_max]`, finite.
  - `defaults`: `eta_rt` 0.9, `soc_min` 0, `soc_max` 1, `soc_init` 0.5 unless given.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test ibr battery`
- [ ] **Step 3: Implement `fn battery(b, drv, doc)`**: ODE `dsoc/dt = -(p>0 ? p/eta_d : p*eta_c) / (e_mwh*3600)` with the derivative zeroed when it would push past a limit (hard clamp); `p_dis_avail`/`p_chg_avail` per spec item 10 with `dt = d.dt`, `eta_c = eta_d = sqrt(eta_rt)`.
- [ ] **Step 4: Run** `$IN cargo test --test ibr` (pass).
- [ ] **Step 5: Gates and commit.** `make check`; scoped mutator, 0 survivors. Commit `feat(studio): battery block with state of charge`.

### Task 4: inverter core: injection, limits, MVA priority (bead ferrofire-613.4)

**Files:**
- Modify: `src/model/diagram/ibr.rs` (`inverter`), `src/model/diagram/power.rs` (`case_of`, `drive_block`/`drives`, `tag_names`, `lower`: the inverter load rows), `src/model/diagram/mod.rs` (`is_power`-style hook so `Net` attachments see the inverter's terminal), `docs/studio.md` (inverter row, injection rule)
- Test: `tests/ibr.rs`

**Interfaces:**
- Consumes: Tasks 1-3 (ports, battery loop); `power::bus_tag(n, field)`, `Devices`.
- Produces: per inverter one load row on its bus, device `load-ibr{k}_bus-{n}` style name distinct from any `load` block's `load-1_bus-N` (spike below fixes the final name), driven by `-p` and `-q`; states `{id}.pst`, `{id}.qst` (lag `tg`, ODE `(target - x)/tg`); outputs `p`, `q`, `p_avail`, `p_curt`, `status`, `v`. Reads `bus-N.voltage` and `bus-N.island` (internal symbols exactly as `generator` does).

- [ ] **Step 1: Spike (one command, result recorded in the commit body):** does bennu/`Power` accept a negative `mw` on a load row and report the bus balance right? Test `negative_load_row_injects`: a 3-bus case, inverter row of -9 MW on a pq bus lowers the slack output by 9 MW and raises the bus voltage. If bennu refuses, stop and report the bead id as blocked; do not switch to a gen row without the orchestrator.
- [ ] **Step 2: Write the failing tests** (stiff bus: slack bus plus one pq bus on a short line, inverter terminal on the pq bus, tests run to steady state, tolerance 1e-3):
  - `pv_inverter_injects_the_plant`: `p_dc` from a `pv` (`kwp` 10000, `g` 1000, `t_cell` 25), `mbase` 12: `p` 10, `q` 0, `p_avail` 10, `p_curt` 0; at `g` 800, `t_cell` 45 `p` = 10 * 0.8 * 0.92 = 7.36.
  - `p_set_curtails_a_pv_inverter`: same plant with `p_set` 6: `p` 6, `p_curt` = `p_avail - p` = 4.
  - `p_set_below_zero_floors_for_dc_source`: `p_set` -5 with `p_dc` 10 -> `p` 0.
  - `p_set_alone_uses_pmax_and_pmin`: no `p_dc`, no limits: `p_set` 50 on `mbase` 10 -> `p` 10 (`pmax` 1 pu), -50 -> -10; `p_hi` 4, `p_lo` -3 wired: `p_set` 9 -> 4, -9 -> -3; `p_avail` = `p_hi`.
  - `mva_limit_with_each_priority`: `mbase` 10, `p_set` 9, `q_set` 6: `priority: p` -> p 9, q 4.359 (sqrt(100-81)); `priority: q` -> q 6, p 8 (sqrt(100-36)); `hypot(p, q)` <= 10 in both.
  - `q_is_clamped_to_qmin_qmax`: `q_set` 20, `qmax` 0.5 pu on `mbase` 10 -> 5.
  - `dead_bus_reads_zero_and_recovers`: bus de-energised (open the line) or `enable` 0: `p`, `q`, `status` 0, `p_curt` = `p_avail` for a DC source and 0 for a `p_set`-only one; closing it brings `p` back; no NaN (dead is `voltage < 0.01`).
  - `three_inverters_on_one_bus_add_up`: three inverters of `p_set` 2, 3, 4 on one pq bus: slack output falls by 9 MW; each reads its own `p`.
  - `inverter_on_slack_bus_is_rejected`: terminal on a slack or pv bus: error naming the inverter block.
  - `an_island_with_only_an_inverter_stays_dead`: an island whose only source is an inverter reads 0 V, `p` 0.
  - `no_inverter_means_identical_tags`: the tag list and order of `models/ieee9.yaml` equal BASE (`unsplit_models_publish_as_before` in `tests/islands.rs` still passes).
- [ ] **Step 3: Run to see them fail.** `$IN cargo test --test ibr inverter`
- [ ] **Step 4: Implement** per spec items 3, 4 (limits order), 9 and settled 1-3, 7, 9, 12: `fn inverter(d, b, drv, doc)` in `ibr.rs` (target, limits, lag states, MVA limit as `p = min(p, sqrt(mbase^2 - q^2))` for P priority and the mirror for Q priority, `status`/`p_curt`/`p_avail`); `power.rs` appends one load row per inverter after all existing rows and adds its two drive entries and tag names only when an inverter exists; the pq-bus check lives in `ibr::check_wires`.
- [ ] **Step 5: Run** `$IN cargo test --test ibr --test power --test islands --test diagram` (pass).
- [ ] **Step 6: Gates and commit.** `make check`; `$IN mutator src/model/diagram/ibr.rs src/model/diagram/power.rs src/model/diagram/mod.rs`, 0 survivors. Commit `feat(studio): inverter injects P and Q on a bus`.

### Task 5: inverter grid response: volt-var, frequency-watt, ramp, islands (bead ferrofire-613.5)

**Files:**
- Modify: `src/model/diagram/ibr.rs` (`inverter`: `volt_var`, `freq_watt`, ramp, `hz`), `docs/studio.md` (curves, cited numbers)
- Test: `tests/ibr.rs`

**Interfaces:**
- Consumes: Task 4's target and lag states; `freq::island_dw(d: &Diagram, sf: &Block, island: &str) -> String` and `freq::the_frequency` (make it `pub(super)` if needed) to find `system_frequency`.
- Produces: `hz` output = `f0 * (1 + island_dw(bus-N.island))`, 60 with no `system_frequency` block (frequency-watt then a no-op).

- [ ] **Step 1: Read the sources.** IEEE 1547-2018 clauses 5.3 (volt-var) and 5.4 (frequency-watt) and their tables, and the WECC REGC_A/REEC_A parameter documents for `Tg`, `Rrpwr`, `Mbase`; correct the spec's from-memory numbers, cite document and table in the code comment and `docs/studio.md`; anything not found stays "unverified". Record what was read (and what was not reachable) in the commit body.
- [ ] **Step 2: Write the failing tests** (tolerance 1e-3, steady state):
  - `volt_var_points_and_between`: `vv_v` [0.92, 0.98, 1.02, 1.08], `vv_q` [0.44, 0, 0, -0.44], `mbase` 10, `q_set` unwired, bus held at each `vv_v` point (a `bus` with fixed `vm`, or the model's voltage drive): `q` = 4.4, 0, 0, -4.4; at 0.95 -> 2.2, at 1.05 -> -2.2; outside the end points the end value holds; off when the curve is absent.
  - `volt_var_adds_to_q_set`: `q_set` 1 and volt-var 2.2 -> `q` 3.2 before the clamp.
  - `frequency_watt_edge_and_beyond`: `f0` 60, `fw_db_hz` 0.036, `fw_k` 0.05, `P_pre` 8: at `hz` 60.036 `p` 8.0; at 60.536 `p` = 8 - 8 * 0.5 / (60 * 0.05) = 6.667; floors at 0 for a DC source and at `p_lo` for `p_set`-only; at 59.5 (under frequency) `p` unchanged.
  - `ramp_limits_p_not_just_lags_it`: `rrpwr` 0.1 pu/s, `mbase` 10, `p_set` step 0 -> 9: `p` rises 1 MW/s (to 1e-2 after 3 s), reaches 9; `rrpwr_dn` 0.5 limits the way down at 5 MW/s; without `rrpwr` only the lag applies.
  - `lag_time_constant`: `tg` 2 s, a step reaches 63.2% of its value after 2 s (to 1e-2); `tg` below 2*dt is clamped to 2*dt.
  - `split_island_follows_its_own_hz`: 9-bus with `system_frequency` and generators, inverter with frequency-watt on bus 8 inside the cut-off island; open the ties so that island runs above 60.5 Hz: the inverter's `hz` equals the island's generator `hz`, differs from island 1's, and `p` is reduced by the droop from that island's `hz`.
  - `an_inverter_without_a_system_frequency_block_reads_60`: `hz` 60, frequency-watt no-op.
- [ ] **Step 3: Run to see them fail.** `$IN cargo test --test ibr`
- [ ] **Step 4: Implement** per spec items 4, 5 and settled 4-7: volt-var as a piecewise-linear chain (shared helper with the wind table from Task 2, `fn pwl(x: &str, xs: &[f64], ys: &[f64]) -> String`, moved to `ibr.rs` top level if Task 2 kept it local), over-frequency-only frequency-watt, a clamped-derivative ramp in the P state's ODE.
- [ ] **Step 5: Run** `$IN cargo test --test ibr --test islands` (pass).
- [ ] **Step 6: Gates and commit.** `make check`; scoped mutator over `ibr.rs` (and `freq.rs` if changed), 0 survivors. Commit `feat(studio): inverter volt-var, frequency-watt and ramp`.

### Task 6: Layout and studio palette for the ibr group (bead ferrofire-613.6)

**Files:**
- Modify: `src/model/diagram/layout/flow.rs` (the `Ok("power" | "frequency")` arm, line ~63), `src/model/diagram/layout/subsystem.rs` (line ~12), `src/model/diagram/layout/one_line.rs` (where power blocks are picked) and the shared helper they use (`power || frequency || ibr`), `studio/web/src/Palette.tsx` (`ORDER`: `["power", "frequency", "ibr", "control", "signal", "water"]`), `studio/web/src/graph.ts` (`GROUPS`: add `ibr` with a stripe colour distinct from the five existing, e.g. `#16a34a`), `docs/studio.md` (layout paragraph, group list)
- Test: `tests/layout.rs`, `studio/web/src/graph.test.ts`, `studio/web/src/App.test.ts`

**Interfaces:**
- Consumes: Tasks 1-5 registry. Produces: palette section "ibr" after "frequency"; stripe colour for `ibr`.

- [ ] **Step 1: Write the failing tests:** `tests/layout.rs::ibr_blocks_lay_out_in_the_grid_region` (an inverter on a bus with a `pv` wired to it: all four layouts place pv and inverter in the grid region with no overlapping boxes, and an existing model's layout is byte-identical to before); `graph.test.ts`: `ibr` has its own stripe colour not equal to any other group's; `App.test.ts` (or the palette test that exists): the palette lists the `ibr` group after `frequency` with the four chips.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test layout ibr`; web: `make web-check` (as the Makefile runs node, `cd studio/web && npm run check`).
- [ ] **Step 3: Implement** the one-word group checks and the two web constants; no editor logic.
- [ ] **Step 4: Run** the same commands (pass); `make check` and the studio web tests.
- [ ] **Step 5: Mutate and commit.** Scoped mutator over the layout files changed, 0 survivors. Commit `feat(studio): ibr group in the palette and layouts`.

### Task 7: Model ibr-plant.yaml, docs and unchanged-bytes proof (bead ferrofire-613.7)

**Files:**
- Create: `models/ibr-plant.yaml`
- Modify: `tests/ibr.rs` (model test), `docs/studio.md` (the "IBR blocks" section completed: every block's ports, params, defaults, formulas, the pairing recipes, tags, non-goals; no WECC claim), `Makefile` (only if models are copied by name into a gate; add `ibr-plant.yaml` alongside the existing explicit lists)
- Test: `tests/ibr.rs`, `tests/cli.rs` (check and bundle)

**Interfaces:**
- Consumes: Tasks 1-6. Produces: a loadable model with slack plus three pq buses over lines: a pv farm, a wind farm, and a BESS behind inverters (battery loop per Decided 2), a `system_frequency` block, `input` blocks for `g`, `t_cell`, `v` and the BESS command, `output` tags for each P, Q, SOC, `p_avail`, `p_curt` and `status`.

- [ ] **Step 1: Write the failing tests:**
  - `ibr_plant_model_runs`: loads via `ferrofire check` and `ferrofire bundle`; a 120 s run: at `g` 1000 the pv inverter `p` equals `kwp/1000` within 1e-2 MW, the BESS `soc` falls when commanded to discharge and rises when charging, wind output follows the curve at `v` 12, every published value finite, no `bus-alert`.
  - `ibr_plant_model_opens_in_studio`: `ferrofire studio --dir models` lists it (the `tests/cli.rs` studio listing).
  - `existing_models_unchanged`: `unsplit_models_publish_as_before` (Task 1 of the islands plan, `tests/islands.rs`) passes unmodified, and `git diff 1e4147d -- models/ieee9.yaml models/waterway.yaml models/lock-and-dam.yaml models/pump-station.yaml` is empty.
- [ ] **Step 2: Run to see them fail.** `$IN cargo test --test ibr --test cli`
- [ ] **Step 3: Write the model and docs.** Parameters in comments cite where numbers came from; unverified ones say so.
- [ ] **Step 4: Run** `$IN cargo test --test ibr --test cli --test islands --test diagram` (pass).
- [ ] **Step 5: Gates and commit.** `make check`; studio web tests; the scoped mutator over every `src/` file changed in this task (none expected: report "no src changes"). Commit `feat(studio): ibr-plant model and ibr docs`, then squash the branch into one local commit (`git reset --soft 1e4147d`, one conventional commit with the combined body), no push.

## Self-Review

- Coverage: goals 1-9 and acceptance 1-7 map to Tasks 1 (1), 2 (2, acc 2), 3 (3, acc 3), 4 (5-6 tags, acc 1, 4, 6 dead island), 5 (acc 5, 6), 6 (palette, acc 7 web), 7 (8, 9, acc 7). Non-goals and deferred items are beads: ferrofire-chz (WECC), ferrofire-e1m (grid-forming), ferrofire-ih8 (under-frequency), ferrofire-usf (hybrid DC bus), ferrofire-9dp (collector network, weather).
- Names used across tasks: `ibr::is_ibr`, `ibr::check`, `ibr::lower`, `check_wires`, `pwl`, `{id}.soc`, `{id}.pst`, `{id}.qst`, `freq::island_dw`.
