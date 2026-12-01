# Verification (prove the equations) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every calculation ferrofire publishes on the verify tree (power flow, dynamics, islands, water, engine) gets a named kind of proof, a tolerance with a reason and a test that fails when it breaks, written up in `docs/verification.md`.

**Architecture:** Independent references are produced by small Python generators (PYPOWER, pandapower, MATPOWER's `soln9_pf.mat`, scipy, python-control, EPANET) and read by Rust integration tests named `tests/verify_*.rs`; closed forms, convergence order and metamorphic properties are pure Rust tests on reduced models. Goldens that a pinned tool regenerates stay in `target/golden` (`make golden`); small references (case9/case14, MATPOWER, ODE, EPANET, Kundur, LU) are committed with their generators under `tests/golden/`. Water defaults change first, to cited coefficients, so every later water test is written against the new constants.

**Tech Stack:** Rust (cargo test in `ff-rust:22.04`), uv-run Python 3.11 (PYPOWER 5.1.19, pandapower 3.5.6, scipy, python-control, wntr or owa-epanet on the macOS host), make.

**Spec:** `docs/superpowers/specs/2026-11-28-verification-design.md` (approved 2026-11-28); evidence and gaps per calculation in `docs/superpowers/specs/2026-11-28-verification-inventory.md`.

## Global Constraints

- Open tools only: PYPOWER, pandapower, OpenDSS, scipy, python-control, and ANDES or MATPOWER on Octave where they fit. No PSS/E, PowerWorld, PowerFactory or PSLF licence.
- Verification, not validation: tests and docs claim the code computes its stated equations; they never claim plant fidelity.
- Solver agreement: run ferrofire and each reference at their tightest stop (1e-12 where the tool allows); gate at about 10x the measured spread, never looser than VM 1e-6 pu / flows 1e-4 MW. A case whose own spread exceeds that floor keeps a gate of 10x its spread, and its report row gives the measured spread and its cause; it is never dropped silently.
- Published numbers are matched at the precision printed. A match within the printed precision is a pass; a mismatch explained by a stated modelling difference is a "known difference" row with the measured gap; an unexplained mismatch is a bug bead (`--deps discovered-from:ferrofire-3t2`) and keeps that study out of the claim.
- A reference produced by ferrofire itself never counts as proof; regression pins are labelled "regression pin" in `docs/verification.md`.
- No change to published values except the water coefficients (Task 1), each called out in its commit and the README.
- Never loosen a pinned test bound; relaxing one needs the user's approval (fixing the code does not).
- Licensed or unredistributable data (IEEE 8500, TAMU) is never committed; tests read it from a path and are `#[ignore]` manual targets.
- Generated goldens: every package version pinned in the uv line; Python runs with `python -I`; downloaded files go in their own empty directory under `target/`.
- Convergence runs change the model's `dt` (ZOH and TAU read the file dt); merge or split runs stay at dt 0.05 or below.
- Gates per task: `make check` green (fmt, lint, test, crap < 10, dryer < 0.8, deny); scoped `mutator <changed src files>` ends with 0 survivors when a task changes `src/`.
- Container command: `IN="docker run --rm --platform linux/arm64 -v $PWD:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux -e CARGO_BUILD_JOBS=4 ff-rust:22.04"`, `RUST_TEST_THREADS=4`; never use `/private/tmp/claude-501/in.sh`.
- Commits: conventional, one per task (plus review fixes), ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; never push. Each task claims and closes its bead.
- 8500 and hardware work is not in this plan: it lands after the merge (bead `ferrofire-y9m`).

## Review Focus

1. **Spillway with the pool below the gate lip** (`ha - crest < opening`): the centreline orifice law is outside its range there. Expect flow continuous and non-decreasing in `ha` across `ha - crest = opening` and zero at `ha <= crest` (test in Task 1).
2. **A reference tool's minor release changes its numbers**: each generator writes the tool version into its JSON, and the Rust test asserts it equals the pinned one, so drift fails loudly instead of moving a gate (Task 2).
3. **Convergence-order fit on another host**: errors near round-off make the fitted order noise. Every order test asserts its smallest error is above `1e-11` before fitting (Task 6).
4. **NaN or inf from a model expression reaching the wire**: `0/0` or an `exp` overflow in an output. Every shipped model runs with seeded random writes and stays finite; a deliberate `0/0` output is published as `docs/datagram-v1.md` states, or a bead is filed for the missing rule (Task 12).
5. **A phase shifter on a reversed branch**: swapping from and to with shift negated, ratio inverted and impedance scaled by the ratio squared (b = 0) must give the same bus solution (Task 4).

---

## File Structure

| File | Responsibility |
|---|---|
| `src/model/diagram/fluid.rs` | spillway head convention and weir default (Task 1) |
| `docs/water-coefficients.md` | assumptions register: every water constant, its value, source and head convention (Task 1) |
| `tests/golden/gen_pypower.py` | add tight-stop and phase-shifter outputs, island sub-cases (Tasks 2, 4, 11) |
| `tests/golden/gen_pandapower.py` | pandapower 3.5.6 reference, same cases and JSON shape (Task 2) |
| `tests/golden/committed/` | committed case9/case14 PYPOWER goldens, MATPOWER case9 solution, Kundur case and printed values (Tasks 3, 9) |
| `tests/golden/gen_matpower.py` | reads `soln9_pf.mat` (pinned MATPOWER commit) into JSON (Task 3) |
| `tests/golden/gen_ode.py`, `tests/golden/ode/*.json` | scipy / python-control references, committed (Task 8) |
| `tests/golden/gen_epanet.py`, `tests/golden/epanet/*.json` | EPANET tank-and-valve reference, committed (Task 10) |
| `tests/golden/gen_lu.py`, `tests/golden/lu/case300.json` | case300 Jacobian, RHS and scipy `splu` solution, committed (Task 13) |
| `tests/verify_power.rs` | pandapower, MATPOWER, shifter, closed forms, metamorphic, Kundur, LU (Tasks 2-5, 9, 13) |
| `tests/verify_dynamics.rs` | convergence order, frequency closed forms, ODE references, WSCC9 trip (Tasks 6-8) |
| `tests/verify_water.rs` | reduced-model closed forms, EPANET, lock-and-dam bookkeeping (Tasks 1, 10) |
| `tests/verify_islands.rs` | brute-force island rules, PYPOWER per-island goldens (Task 11) |
| `tests/verify_engine.rs` | finiteness, expression corners, wire formatting (Task 12) |
| `tests/verify_tamu.rs`, `bench/tamu/fetch.sh` | `#[ignore]` ACTIVSg200 comparison, manual `make tamu` (Task 14) |
| `docs/verification.md`, `tests/verification_doc.rs` | the report and the check that every test it names exists (Task 15) |
| `Makefile` | `golden` gains the pandapower line; `tamu` target |

---

### Task 1: Water coefficients to published values

**Files:**
- Modify: `src/model/diagram/fluid.rs:241-270` (`slope` spillway arm), `:375-403` (`spillway`, `weir`)
- Modify: `docs/studio.md:215-226` (block table and stability text), `README.md` (one line under the water blocks row, line 110)
- Create: `docs/water-coefficients.md`
- Modify: `tests/water.rs:243-275` (`SPILL`, `spillway_flow_matches_orifice`, `WEIR`, `weir_overflows_above_crest_only`), `tests/fixtures/islands/unsplit/lock-and-dam.txt` (re-record)
- Create: `tests/verify_water.rs`

**Interfaces:**
- Produces: spillway `flow = cd * width * opening * sqrt(2g) * sqp(ha - crest - opening / 2) * down_ok`, default `cd` 0.61; weir `flow = cw * length * max(over, 0) * sqp(over) * down_ok` with default `cw = CW_DEFAULT`, `const CW_DEFAULT: f64 = CD_BROAD * (2.0 / 3.0) * (2.0 * G / 3.0).sqrt()` in `fluid.rs`, `CD_BROAD` the cited broad-crested discharge coefficient. Later tasks write water closed forms against these.
- Produces in `tests/verify_water.rs`: `fn pools(up: f64, dn: f64, links: &[(&str, &str)], extra: &[String], wires: &[&str]) -> Model` (copied from `tests/water.rs:220`), `fn rel(a: f64, b: f64) -> f64`, `fn flow_of_spillway(up: f64, cmd: f64) -> f64` (width 10, max_open 2, crest 5, default `cd`, settled opening), `fn flow_of_weir_default(up: f64, crest: f64) -> f64` (length 10, default `cw`), `const CW: f64` (the cited value as a literal; `CW_DEFAULT` is private to `fluid.rs`).

- [ ] **Step 1: Find and cite the coefficients.** Write `docs/water-coefficients.md` with one row per constant: `G` 9.81, `RHO` 1000, `H_LIN` 0.01, weir `cw`, spillway `cd`, turbine `eta` 0.9, valve `cv` (m3/s per sqrt(m), not a US Cv or Kv; `cv = Cd * A * sqrt(2g)`), miter `cv_open`; columns value, unit, source (document, equation or table number), head convention, validity range. Weir: USBR Water Measurement Manual eq. 2-38/39, `Q = Cd (2/3) sqrt(2g/3) L H^1.5`, so `cw = 1.705 * Cd`; take `Cd` from a published broad-crested range (Bos, *Discharge Measurement Structures*, or USBR chapter 7) and state the H/L it assumes. Spillway: USBR chapter 9, eq. 9-1b/9-2, free flow, head to the centre of the opening, `Cd` 0.61 for full contraction, about +/-2-3%, valid while the gate lip is under water (`ha - crest > opening`). Constants with no fitting source (eta, H_LIN, g) are marked "assumption" with the reason.

- [ ] **Step 2: Write the failing tests in `tests/verify_water.rs`** (reuse the `pools` pattern from `tests/water.rs:220`: two reservoirs and one link).

```rust
#[test]
fn spillway_uses_centreline_head_and_cited_cd() {
    // up 15, crest 5, opening 1 (cmd 0.5 of max_open 2), cd default
    let want = 0.61 * 10.0 * 1.0 * (2.0 * 9.81_f64).sqrt() * (15.0 - 5.0 - 0.5_f64).sqrt();
    assert!(rel(flow_of_spillway(15.0, 0.5), want) < 1e-9);
}
#[test]
fn spillway_flow_is_continuous_at_the_gate_lip() {
    // Review Focus 1: ha - crest swept 0..3 m in 1 mm steps around opening 1 m
    let q: Vec<f64> = (0..=3000).map(|i| flow_of_spillway(5.0 + i as f64 * 1e-3, 0.5)).collect();
    assert_eq!(q[0], 0.0);
    assert!(q.windows(2).all(|w| w[1] >= w[0]), "non-decreasing");
    assert!(q.windows(2).all(|w| w[1] - w[0] < 0.05 * q[3000]), "no jump");
}
#[test]
fn weir_default_is_the_cited_coefficient() {
    let want = CW * 10.0 * 0.5_f64.powf(1.5); // CW = the Step 1 value, as a literal with its source in a comment
    assert!(rel(flow_of_weir_default(16.5, 16.0), want) < 1e-9);
}
```

- [ ] **Step 3: Run:** `$IN cargo test --test verify_water` — expect FAIL (cd 0.6 and crest head; cw 1.7).

- [ ] **Step 4: Change `fluid.rs`:** spillway head becomes `ha - crest - opening / 2` (both in `spillway` and in the `slope` spillway arm, which keeps `cd * width * max_open * sqrt(2g) / sqrt(H_LIN)`), default `cd` 0.61; weir default `CW_DEFAULT` in both `weir` and `weir_slope`. Update the `tests/water.rs` spillway and weir tests to the new laws (their explicit `cd: 0.6`/`cw: 1.7` params stay as written, so only the head convention moves the spillway one).

- [ ] **Step 5: Re-pin what moves.** Run `$IN cargo test` and list every failing water test or fixture. Re-record `tests/fixtures/islands/unsplit/lock-and-dam.txt` with the `#[ignore] record_unsplit_fixtures` test. For each re-pinned value write old and new in the commit body. A failure outside water (power, ieee9, waterway v1) is a bug in this change, not a re-pin.

- [ ] **Step 6: Docs.** `docs/studio.md` table rows for `spillway_gate` and `weir` show the new law and defaults and link `docs/water-coefficients.md`; `README.md` gains: "Water defaults changed on 2026-11-28 to cited coefficients (`docs/water-coefficients.md`); existing water models publish different spillway and weir flows."

- [ ] **Step 7: Verify:** `make check` green; `$IN mutator src/model/diagram/fluid.rs` 0 survivors.

- [ ] **Step 8: Commit** `feat(water)!: cited spillway and weir coefficients, centreline gate head` with the old/new list in the body.

---

### Task 2: pandapower as a second power-flow reference, with measured gates

**Files:**
- Create: `tests/golden/gen_pandapower.py`
- Modify: `tests/golden/gen_pypower.py` (tight outputs), `Makefile:27-28` (`golden`)
- Create: `tests/verify_power.rs`

**Interfaces:**
- Produces: `target/golden/<case>.tight.json` (PYPOWER, `PF_TOL=1e-12`, `PF_MAX_IT=30`) and `target/golden/<case>.pp.json` (pandapower) for case9, 14, 30, 57, 118, 300; same keys as today's goldens (`VM VA PG QG PF QF PT QT success`, external row order) plus `"tool": "<name> <version>"`.
- Produces in `tests/verify_power.rs`: `fn gdir() -> PathBuf`, `fn golden(name: &str) -> serde_json::Value`, `fn case_of(name: &str) -> Case`, `fn spread(a: &serde_json::Value, b: &serde_json::Value, k: &str) -> f64` (max abs diff of column `k`), `fn solved(c: &Case) -> Case` (runpf with `Opts { tol: 1e-12, max_it: 30, ..Default::default() }`), `fn cols(s: &Case) -> serde_json::Value` (the same eight columns from a solved case), `const CASES: [&str; 6]`, `const GATES: [(&str, f64); 8]`, `fn gate_for(case: &str, col: &str, gate: f64) -> f64`. Tasks 3, 4, 5, 9 and 13 reuse them in the same file; Task 11 copies `GATES` into its own file.

- [ ] **Step 1: Write `gen_pandapower.py`.** For each case: `pandapower.converter.from_ppc(ppc, f_hz=60)`, `runpp(net, algorithm="nr", calculate_voltage_angles=True, init="flat", tolerance_mva=1e-12 * baseMVA, max_iteration=30, enforce_q_lims=False)`; map bus, gen (ext_grid for the slack) and branch (lines and trafos) results back to ppc row order, asserting the mapping is a bijection; write `<case>.pp.json` with `"tool": "pandapower 3.5.6"`. In `gen_pypower.py` add a loop writing `<case>.tight.json` with `ppoption(PF_TOL=1e-12, PF_MAX_IT=30)` and `"tool": "PYPOWER 5.1.19"`.

- [ ] **Step 2: `Makefile` `golden`** gains a second line: `uv run --python 3.11 --with pandapower==3.5.6 --with <numpy, scipy, pandas pinned to the versions uv resolves today> python -I -W ignore tests/golden/gen_pandapower.py target/golden`. Pin exact `==` versions; write them in the generator's docstring too.

- [ ] **Step 3: Write the failing tests.**

```rust
#[test]
fn references_record_their_pinned_versions() {           // Review Focus 2
    for c in CASES {
        assert_eq!(golden(&format!("{c}.tight"))["tool"], "PYPOWER 5.1.19");
        assert_eq!(golden(&format!("{c}.pp"))["tool"], "pandapower 3.5.6");
    }
}
#[test]
fn references_agree_at_tight_stop() {
    // prints a table: case, column, spread PYPOWER-pandapower, ferrofire-PYPOWER, ferrofire-pandapower, gate
    for c in CASES {
        let (py, pp, ff) = (golden(&format!("{c}.tight")), golden(&format!("{c}.pp")), cols(&solved(&case_of(c))));
        for (k, gate) in GATES {
            for (a, b) in [(&ff, &py), (&ff, &pp), (&py, &pp)] {
                let s = spread(a, b, k);
                assert!(s < gate_for(c, k, *gate), "{c} {k}: {s:e}");
            }
        }
    }
}
```

`GATES: [(&str, f64); 8]` starts at the floor (`VM` 1e-6, the rest 1e-4); `gate_for` returns a per-case override from `const WIDER: &[(&str, &str, f64, &str)]` (case, column, gate, reason), empty at first.

- [ ] **Step 4: Run** `make golden && $IN cargo test --test verify_power -- --nocapture`; expect FAIL only until the generator exists, then read the printed spreads.

- [ ] **Step 5: Pin measured gates.** Set each column's gate to about 10x the largest measured spread over the cases, capped at the floor, as a literal with the measured spread in a comment. A case/column whose spread exceeds the floor goes in `WIDER` with gate 10x its spread and the cause (for example pandapower's MVA stop rule). Record the spread table for Task 15.

- [ ] **Step 6: Verify** `make check` green. **Commit** `test(power): pandapower as a second reference, gates from the measured spread`.

---

### Task 3: MATPOWER's own case9 solution and the committed offline set

**Files:**
- Create: `tests/golden/gen_matpower.py`, `tests/golden/committed/case9_matpower.json`, `tests/golden/committed/{case9,case14}.json` and `.py`
- Modify: `tests/verify_power.rs`

**Interfaces:**
- Consumes: `cols`, `spread`, `solved` (Task 2).
- Produces: `fn committed(name: &str) -> serde_json::Value` reading `tests/golden/committed/<name>.json`, `fn committed_path(file: &str) -> PathBuf`.

- [ ] **Step 1: `gen_matpower.py`** downloads `data/soln9_pf.mat` from the MATPOWER GitHub repository at a pinned commit into `target/matpower/` (its own empty directory), checks its SHA-256 (pinned in the script), reads it with `scipy.io.loadmat`, and writes `case9_matpower.json` (same eight columns, `"tool": "MATPOWER <version> soln9_pf.mat @<commit>"`, the URL). MATPOWER is BSD-licensed, so the JSON is committed. Copy `target/golden/case9.json`, `case14.json` and their `.py` (PYPOWER, default stop) into `tests/golden/committed/`.

- [ ] **Step 2: Write the tests.**

```rust
#[test]
fn case9_matches_matpowers_published_solution() {
    let m = committed("case9_matpower");
    let ff = cols(&solved(&load_file(&committed_path("case9.py")).unwrap()));
    for (k, gate) in GATES { assert!(spread(&ff, &m, k) < *gate, "{k}"); }
}
#[test]
fn committed_goldens_match_without_make_golden() {
    for c in ["case9", "case14"] { /* same compare as tests/power.rs:33 at today's tolerances */ }
}
```

- [ ] **Step 3: Run, expect PASS** (the references exist; if case9 disagrees beyond the gate, stop and file a bug bead: it is the claim's anchor).

- [ ] **Step 4: Commit** `test(power): MATPOWER's case9 solution and an offline case9/case14 set`.

---

### Task 4: Phase shifter closed form and shifter goldens

**Files:**
- Modify: `tests/golden/gen_pypower.py`, `tests/golden/gen_pandapower.py`, `tests/verify_power.rs`

**Interfaces:**
- Produces: goldens `case9_shift`, `case9_shift_dc`, `case14_shift` (PYPOWER `.tight.json` and pandapower `.pp.json`) whose JSON carries `"case": "<base>", "patch": [[branch_row, RATIO, SHIFT], ...]`; Rust `fn patched(g: &serde_json::Value) -> Case` applies the same patch to `case_of(base)` (the `QLIM` pattern in `gen_pypower.py:77`).

- [ ] **Step 1: Write the failing closed-form tests.** MATPOWER manual, branch model (eq. 3.2-3.4): `N = tau e^{j theta_shift}`; for a lossless branch (r = 0, b = 0) `P_f = V_f V_t sin(theta_f - theta_t - theta_shift) / (tau x)`.

```rust
#[test]
fn lossless_shifter_matches_matpowers_branch_model() {
    // 2 buses: slack 1.0 pu at 0 deg, PQ load 50 MW at bus 2, x 0.1, tau 1, shift +10 deg
    let s = solved(&two_bus_shifter(0.1, 1.0, 10.0, 50.0));
    let (vf, vt, af, at) = (s.bus[0][VM], s.bus[1][VM], s.bus[0][VA], s.bus[1][VA]);
    let pf = 100.0 * vf * vt * ((af - at - 10.0).to_radians()).sin() / (1.0 * 0.1);
    assert!((s.branch[0][PF] - pf).abs() < 1e-9 && (s.branch[0][PF] - 50.0).abs() < 1e-9);
}
#[test]
fn dc_shifter_injection_matches_the_closed_form() {
    // DC: P_f = (theta_f - theta_t - shift) / (x tau) in pu on 100 MVA
}
#[test]
fn reversed_shifter_branch_gives_the_same_solution() {       // Review Focus 5
    // swap f/t, shift -> -shift, ratio -> 1/ratio, r and x -> r tau^2, x tau^2, b = 0: VM, VA equal within 1e-9
}
#[test]
fn shifter_cases_match_pypower_and_pandapower() {
    for c in ["case9_shift", "case14_shift"] { /* Task 2 gates against both */ }
}
```

- [ ] **Step 2: Add the golden cases.** case9: branch row 3 (3-6) shift +5 deg, ratio 1; branch row 6 (8-2) ratio 0.98, shift -7 deg; also DC. case14: one transformer row with shift +3 deg. pandapower converts them through `from_ppc` (trafo `shift_degree`). (8-2 rather than 9-4: 9-4 has line charging b of 0.176 and pandapower from_ppc cannot carry positive b on a transformer.)

- [ ] **Step 3: Run** `make golden && $IN cargo test --test verify_power shifter`. A pandapower disagreement beyond the gate is a convention row and a bead (spec settled call 7), not a wider gate; ferrofire follows MATPOWER.

- [ ] **Step 4: Commit** `test(power): phase-shifter closed form and shifter goldens`.

---

### Task 5: Power-flow closed forms and metamorphic properties

**Files:**
- Modify: `tests/verify_power.rs`

**Interfaces:**
- Consumes: `solved` (Task 2); the seeded random 5-bus generator pattern from `tests/power.rs:247-254` (copy it; tests do not share modules).

- [ ] **Step 1: Write the tests.**

```rust
#[test]
fn two_bus_lossless_line_angle_is_asin_of_the_transfer() {
    // slack 1.0 pu, PV bus 1.0 pu with 80 MW load and no gen P, x 0.2: delta = asin(0.8 * 0.2 / 1.0)
}
#[test]
fn two_bus_constant_pq_load_solves_the_quadratic() {
    // r 0, x 0.1, load P + jQ on a PQ bus: |V2| is the larger root of V^4 + (2Qx - 1) V^2 + x^2 (P^2 + Q^2) = 0 (1e-9)
}
#[test]
fn a_pv_bus_past_its_q_limit_becomes_pq_at_the_limit() {
    // 2 buses with enforce_q_lims: QG pinned at qmax (1e-9) and |V2| equals the PQ-bus closed form above with Q = load Q - qmax
}
#[test]
fn renumbering_buses_does_not_move_the_solution() {
    // 25 seeded random 5-bus cases: permute bus numbers and row order; VM/VA/PG/flows equal after mapping back (1e-10)
}
#[test]
fn two_copies_of_a_case_solve_as_two_islands_equal_to_one() {
    // case9 duplicated with bus numbers + 100 and the second slack kept: each half equals case9 alone (1e-10)
}
#[test]
fn system_losses_equal_the_sum_of_branch_losses() {
    // case9/14/30: sum(PG) - sum(PD) - sum(GS*VM^2) == sum(PF + PT) within 1e-6 MW
}
```

- [ ] **Step 2: Run** `$IN cargo test --test verify_power` — expect PASS on a correct solver; any failure is a solver bug: fix the code, not the bound.

- [ ] **Step 3: Commit** `test(power): closed forms, Q-limit switch and metamorphic properties`.

---

### Task 6: Convergence order: RK4 and the power-flow coupling

**Files:**
- Create: `tests/verify_dynamics.rs`
- Modify: `docs/studio.md` (one paragraph in the frequency section: one power-flow solve per step, first order in dt, the measured error at dt 0.1)

**Interfaces:**
- Produces: `fn order(errors: &[(f64, f64)]) -> f64` (least-squares slope of ln e against ln h), `fn with_dt(yaml: &str, dt: f64) -> String` (replaces the first `dt:` line). Tasks 7 and 8 reuse them.

- [ ] **Step 1: Write the tests.**

```rust
#[test]
fn rk4_is_fourth_order_on_a_damped_oscillator() {
    // v1 model: x' = v, v' = -x - 0.2 v, x(0) = 1, v(0) = 0; closed form at t = 10
    // dt in [0.4, 0.2, 0.1, 0.05]; also substeps 1, 2, 4 at dt 0.4
    let e = errors_at(&[0.4, 0.2, 0.1, 0.05]);
    assert!(e.iter().all(|(_, err)| *err > 1e-11), "above round-off"); // Review Focus 3
    let p = order(&e);
    assert!((3.8..4.2).contains(&p), "{p}");
}
#[test]
fn power_flow_coupling_is_first_order_and_its_dt_0_1_error_is_pinned() {
    // models/ieee9.yaml, generator-1_bus-3.active = false at t = 1 s, run to 20 s
    // dt in [0.1, 0.05, 0.025, 0.0125], reference dt 0.003125; error = max |hz - hz_ref| over the run
    // and |nadir - nadir_ref|
    let p = order(&e);
    assert!((0.8..1.3).contains(&p), "{p}");
    assert!(e[0].1 < E_DT_0_1, "{}", e[0].1); // E_DT_0_1 = measured value x 1.1, measured value in a comment
}
#[test]
fn toward_states_frozen_in_rk_stages_are_first_order() {
    // v1 model: a rate-limited state feeding an ODE (x' = -x + y, y toward 1 at rate 0.5): measured order in 0.8..1.3
}
```

- [ ] **Step 2: Run** `$IN cargo test --release --test verify_dynamics -- --nocapture`, read the errors, pin `E_DT_0_1`.

- [ ] **Step 3: Doc paragraph** in `docs/studio.md` with the measured order and `E_DT_0_1` in Hz.

- [ ] **Step 4: Commit** `test(dynamics): RK4 order 4, power-flow coupling order 1, error at dt 0.1 pinned`.

---

### Task 7: Frequency closed forms (RoCoF, first-order response, droop transient, limits)

**Files:**
- Modify: `tests/verify_dynamics.rs`

**Interfaces:**
- Consumes: the two-bus frequency diagram pattern of `tests/diagram.rs:934-986` (copy it as `fn grid(h1, h2, d, governors: bool) -> String`).

- [ ] **Step 1: Write the tests.** No governor: `pm` is each unit's `pg`, so after a load step the slack takes `dP` and `dw(t) = -(dP/base)/D * (1 - exp(-D t / (2H)))`, `H = sum h_s`, `base` 100.

```rust
#[test]
fn rocof_at_0_plus_is_dp_over_2h() {
    // h 5 + 3, d 1, load +20 MW; dP = change in the slack's solved mw after the step
    // (dw after one step of 1e-3 s) / 1e-3 within 1e-4 relative of -(dP/100)/(2*8)
}
#[test]
fn ungoverned_frequency_follows_the_first_order_closed_form() {
    // same case, dt 0.01, every sample to 60 s within 1e-9 pu of the closed form
}
#[test]
fn governor_lag_reaches_63_percent_at_tg() {
    // governor with dw wired from a constant input -0.01, rating 100, r 0.05, tg 0.5: pm rises by 20 MW, 63.2% at t = 0.5 (1e-6)
}
#[test]
fn governor_saturates_at_p_max_and_recovers() {
    // p_max binds: pm == p_max exactly while saturated; after the input returns, pm leaves p_max within one step
}
#[test]
fn droop_and_swing_bases_differ_when_rating_differs_from_base() {
    // rating 250 on base 100, d 0: dw_ss = -(dP/100) / (250/(100*0.05)) within 1e-6 relative
}
```

- [ ] **Step 2: Run, expect PASS**; a failure is a model bug: fix `src/model/diagram/freq.rs` and say so in the commit.

- [ ] **Step 3: ieee9 RoCoF:** not in this task (spec settled call 6); it waits for bead `ferrofire-g8j`.

- [ ] **Step 4: Commit** `test(dynamics): RoCoF, first-order response, governor lag and limits against closed forms`.

---

### Task 8: Independent ODE references (scipy, python-control) and the WSCC9 trip

**Files:**
- Create: `tests/golden/gen_ode.py`, `tests/golden/ode/{lag,lead_lag,pid,integrator,swing_governor}.json`
- Modify: `tests/verify_dynamics.rs`

**Interfaces:**
- Produces: each JSON `{ "tool": "...", "dt": 0.01, "t": [...], "u": [...], "y": [...], "params": {...} }` (as built: `u` is the input samples list; `y` is a list, or for `swing_governor` a dict `{dw, pm}`; `swing_governor` also carries `dp_mw`).

- [ ] **Step 1: `gen_ode.py`** (uv: python-control and scipy pinned). `control.forced_response` on the transfer functions `k/(t s + 1)`, `(t1 s + 1)/(t2 s + 1)`, `kp + ki/s + kd s/(tf s + 1)` (no saturation), `k/s`, each for a unit step and a unit ramp, sampled every 0.01 s to 10 s. `solve_ivp(method="DOP853", rtol=1e-12, atol=1e-14)` on `dw' = ((pm - pe)/base - D dw)/(2H)`, `pm' = (p_set - (rating/R) dw - pm)/Tg` with a 20 MW load step (H 8, D 1, rating 200, R 0.05, Tg 0.5). Commit the JSON (small) and the generator.

- [ ] **Step 2: Tests.** Each signal block in a one-block diagram (ramp = `integrator` of a constant 1 into the block) at dt 0.01 against its JSON, within `1e-6` (RK4 at dt 0.01 on these is about 1e-8; the step at t = 0 sets the floor); the swing-governor diagram against `swing_governor.json` within `1e-7` pu.

- [ ] **Step 3: WSCC9 published study** (A. Birchfield, Texas A&M ECEN667 governors lecture, case `wscc_9bus_IsoGov`; cited as a teaching slide). Test edits `models/ieee9.yaml` text: governors on units 1 and 2 with `rating_mw` 500 and 250, `r` 0.05, unit 3 without a governor, `d` 0, AGC `ki` 0; trip unit 3 (85 MW) at 1 s, run 60 s at dt 0.05. Pass: `|hz - 59.66| < 0.005`. If the gap is the change in losses after the trip, the test asserts the measured value and Task 15 lists a known-difference row with the gap; otherwise file a bug bead. Task 15 known-difference row (measured in Task 8): slide closed form 59.66 (printed, source slide number unverified) against the model's 59.6618, a 0.0018 Hz gap from the 0.4556 MW fall in network losses after the trip.

- [ ] **Step 4: Commit** `test(dynamics): scipy/python-control references and the WSCC9 trip settling frequency`.

---

### Task 9: Kundur two-area load flow (published study)

**Files:**
- Create: `tests/golden/committed/kundur_two_area.m`, `tests/golden/committed/kundur_two_area.json`
- Modify: `tests/verify_power.rs`

- [ ] **Step 1: Transcribe** Kundur 1994, Example 12.6 (tabulated at https://colib.net/testCases/kundur_two_area_system/) into a MATPOWER `.m` case (11 buses, 4 units, base 100 MVA, the book's line and transformer data and the 967/1767 MW loads with their shunt capacitors), with the citation in a header comment. `kundur_two_area.json` holds the printed bus voltages, angles and unit outputs (700, 700, 719, 700 MW) at their printed precision, plus `"digits"` per column.

- [ ] **Step 2: Test.**

```rust
#[test]
fn kundur_two_area_load_flow_matches_the_book() {
    // parse_m, solved(); every printed value within half a unit of its last printed digit; transfer bus 7 to 9 ~ 400 MW
}
```

- [ ] **Step 3: Run.** A mismatch explained by the data (book rounding, Q limits) is a known-difference row; otherwise a bug bead.

- [ ] **Step 4: Commit** `test(power): Kundur two-area load flow against the published values`.

---

### Task 10: Water closed forms on reduced models, EPANET, lock-and-dam bookkeeping

**Files:**
- Create: `tests/golden/gen_epanet.py`, `tests/golden/epanet/two_tanks_tcv.json`
- Modify: `tests/verify_water.rs`

**Interfaces:**
- Consumes: Task 1 laws, `pools`, `rel` and `CW`; reduced models are reservoir-fed with the valve `init: 1`, no pool dynamics.

- [ ] **Step 1: Closed-form tests** (dt 0.1, heads well above `H_LIN`):

```rust
#[test]
fn torricelli_drain_through_a_valve() {
    // tank area A, init l0 = 9, valve cv into a reservoir at head 0: l(t) = (sqrt(l0) - cv t / (2A))^2, until l = 0.1 (1e-6 m)
}
#[test]
fn lock_fill_time_from_a_constant_head() {
    // reservoir head H = 15 into a chamber A = 6130, cv 65, from 5 m to 14.9 m: t = 2A (sqrt(H - l0) - sqrt(H - l)) / cv (within one step)
}
#[test]
fn weir_holds_the_closed_form_steady_level() {
    // inflow 600 m3/s into a tank with only the dam weir (length 300, crest 16): level -> (600 / (CW * 300))^(2/3) + 16 (1e-4 m)
}
#[test]
fn full_lock_fill_time_is_within_its_stated_deviation() {
    // models/lock-and-dam.yaml upbound lockage: fill time within the deviation measured from the reduced form, stated in a comment
}
#[test]
fn lock_and_dam_volume_balance_is_bookkeeping() {
    // spec settled call 4: sum(area * level) + integral of outflows - integral of inflows constant within 1e-9 relative
    // while no tank clamps; then drive one tank into its depth clamp and assert the published clamp loss equals the lost volume
}
```

If the clamp has no published loss tag, the second half asserts the lost volume equals the integral of the overflow and Task 15 lists the clamp leak as a stated limitation.

- [ ] **Step 2: EPANET reference.** `gen_epanet.py` (macOS host, uv with `wntr` pinned, EPANET 2.2 engine): two tanks joined by a TCV with minor-loss `K`, extended-period run at a 1 s hydraulic step. ferrofire's `cv = A_valve sqrt(2g/K)`; the test compares tank levels every 60 s within 1e-4 m over 1 h. Commit the JSON with the EPANET version.

- [ ] **Step 3: Run, commit** `test(water): closed forms on reduced models, EPANET tank and valve, lock-and-dam volume balance`.

---

### Task 11: Island rules as a spec, brute force and PYPOWER per island

**Files:**
- Modify: `docs/studio.md` islands section (the rules as a numbered list: island 1 ranking and stickiness, reference bus per island, dead-bus convention VM = VA = 0 and zero flows, per-island angle offset)
- Create: `tests/verify_islands.rs`
- Modify: `tests/golden/gen_pypower.py` (island sub-cases)

**Interfaces:**
- Consumes: `pf::runpf` with `Opts { deenergize: true, .. }` and `Solved.island`.
- Produces: goldens `case14_split_<k>`, `case30_split_<k>`: each energized island as its own PYPOWER case, with the reference chosen by the documented rule in Python (a third implementation), `"case"`, `"open": [branch rows]`, `"buses": [...]`.

- [ ] **Step 1: Brute-force test.** In the test file, components by repeated breadth-first search over an adjacency matrix (not union-find), then the ranking and reference rules as written in `docs/studio.md`. Over 200 seeded random splits of case14 and case30 (open 1-4 random branches, random load scaling), assert: island numbers equal `Solved.island`; dead buses read VM = VA = 0 and their branches zero flow; each energized island equals that island solved alone with the brute-force reference as the only REF (VM 1e-10, VA 1e-8).

- [ ] **Step 2: PYPOWER per island.** For three fixed splits of each case, compare VM, PG, flows and VA (after removing the island's angle offset) against `case*_split_*` at the Task 2 gates.

- [ ] **Step 3: Run, commit** `test(islands): the rules as a spec, a brute-force check and PYPOWER on each island`.

---

### Task 12: Engine: finiteness, expression corners, wire formatting

**Files:**
- Create: `tests/verify_engine.rs`
- Modify: `docs/datagram-v1.md:18` (`-3e-7` becomes `-0.0000003`), `docs/datagram-v1.md` (a line on NaN/inf), `src/simulink/contract.rs` doc comment (6-decimal quantisation stated)

- [ ] **Step 1: Tests.**

```rust
#[test]
fn shipped_models_stay_finite_under_random_writes() {   // Review Focus 4
    // models/*.yaml, 2000 steps, seeded writes within each writable tag's min/max: every published analog finite
}
#[test]
fn a_nan_output_is_published_as_the_datagram_doc_says() {
    // a v2 expression output 0/0: what bennu::fmt_value and the REP READ produce, asserted equal to the doc's sentence
}
#[test]
fn expression_corners_follow_their_stated_rules() {
    // max(NaN, 1), clamp(NaN, 0, 1), clamp(1, 2, 0), -7 % 3, (-8)^(1/3), exp(1000): each asserted equal to the value docs/studio.md states
}
#[test]
fn display_round_trips_every_published_value() {
    // 10_000 seeded f64 incl. 1e-300, 1e300, -0.0, 5e-324: parse(format(x)) == x bit for bit; and -3e-7 formats as -0.0000003
}
```

- [ ] **Step 2:** Where a corner has no stated rule, add it to `docs/studio.md`'s expression section as the current behaviour (no code change). If a NaN reaching the wire is not handled by any rule, file a bead (`discovered-from:ferrofire-3t2`) for a finiteness policy instead of inventing one here.

- [ ] **Step 3: Commit** `test(engine): finiteness, expression corners and wire formatting; datagram doc fix`.

---

### Task 13: Sparse LU against scipy `splu` on the case300 Jacobian

**Files:**
- Create: `tests/golden/gen_lu.py`, `tests/golden/lu/case300.json`
- Modify: `tests/verify_power.rs`

- [ ] **Step 1: `gen_lu.py`** (uv, PYPOWER and scipy pinned as in `make golden`): case300 solved by PYPOWER; the Newton Jacobian at the solution (`dSbus_dV`, PYPOWER's own assembly) as triplets, an RHS `b` from a seeded generator, `x = splu(J).solve(b)`, and `numpy.linalg.cond(J)`. Commit if under 1 MB; else store the triplets in a compact binary of f64 with a header.

- [ ] **Step 2: Test.**

```rust
#[test]
fn lu_matches_scipy_splu_on_the_case300_jacobian() {
    // pf::lu_solve on the dense expansion; max |x - x_scipy| / max |x_scipy| < cond * 1e-15 (cond from the file, the bound in a comment)
}
```

- [ ] **Step 3: Commit** `test(power): sparse LU against scipy splu on the case300 Jacobian`.

---

### Task 14: TAMU ACTIVSg200 against its stored PowerWorld state (manual)

**Files:**
- Create: `bench/tamu/fetch.sh`, `tests/verify_tamu.rs`
- Modify: `Makefile` (`tamu:` target), `src/power/case.rs` only if the MATPOWER parser refuses the file's extra fields (`bus_name`, `gencost`)

- [ ] **Step 1: `fetch.sh`** downloads the ACTIVSg200 MATPOWER case from https://electricgrids.engr.tamu.edu/ into `target/tamu/` with a pinned SHA-256; never committed (spec: free with citation, no redistribution).

- [ ] **Step 2: `#[ignore]` test** `activsg200_matches_its_stored_powerworld_state`: the stored bus VM/VA are the reference; ferrofire solves from flat start with switched shunts and taps fixed at their stored values; compare at the file's printed precision; print per-column worst and known differences (Q limits, area interchange off). `make tamu` runs fetch and the test and writes `docs/bench/results/tamu-activsg200-<date>.md`.

- [ ] **Step 3: Parser.** If `parse_m` refuses the file, extend it to skip unknown `mpc.*` fields with a unit test, gates and scoped mutator on `src/power/case.rs`.

- [ ] **Step 4: Run `make tamu`** once, commit the dated results file, **commit** `test(power): ACTIVSg200 against the stored PowerWorld state (manual make tamu)`.

---

### Task 15: The report, `docs/verification.md`

**Files:**
- Create: `docs/verification.md`, `tests/verification_doc.rs`
- Modify: `docs/testing.md` (link to the report; "physics is not validated" line kept and reworded to "verification only, see docs/verification.md")

- [ ] **Step 1: Write the report.** Header: the claim exactly as the spec words it ("matches PYPOWER, pandapower and MATPOWER's own case9 solution; matches OpenDSS on the 8500 feeder; dynamics and hydraulics match closed forms and an independent ODE solve; physical validity not claimed"), with the 8500 line marked "after the merge". One table per area (power flow, dynamics, islands, water, engine, bennu parity) with columns: calculation, kind of proof (independent reference, published result, closed form, invariant, convergence order, metamorphic, bennu parity, regression pin), reference and who produced it (tool and version, paper with DOI and table), tolerance and its reason (Task 2's measured spreads), test (`tests/<file>.rs::<name>`). Every inventory row is in a table; rows with only a regression pin say so. Known differences: bennu formats (6 decimals C++, Python repr, round to 3), PV-stays-PV, Modbus clamp vs wrap, and every known-difference row from Tasks 4, 8, 9, 10, 14. Cite the Task 14 case as MATPOWER 8.1 `data/case_ACTIVSg200.m` (CC BY 4.0; the TAMU page sits behind a personal-details form, so `bench/tamu/fetch.sh` takes it from the MATPOWER release) with Birchfield et al., IEEE Trans. Power Syst. 32(4), 2017 as the origin; known-difference (3) there is area interchange as a likely, unverified cause of the 0.029 MW slack Pg gap.

- [ ] **Step 2: Test.**

```rust
#[test]
fn every_test_the_report_names_exists() {
    // each `tests/x.rs::name` in docs/verification.md: the file exists and contains `fn name(`
}
```

- [ ] **Step 3: Commit** `docs: verification report, one table per area`.

---

## Not in this plan (beads, blocked on `ferrofire-y9m` or on research)

- `ferrofire-1eg` 8500 manual target vs the IEEE published `Solutions.zip` and PNNL-33471 sample points; `ferrofire-xu4` a stock-controls OpenDSS run (after y9m).
- `ferrofire-vva` sparse LU vs `splu` on the 13/123 Jacobians and the 8500 `#[ignore]` test; `ferrofire-4kx` per-event tag comparison on 13/123 and a sampled 8500 subset (after y9m).
- `ferrofire-5fy` PES test feeder published solutions (13, 34, 123) (after y9m).
- `ferrofire-4pg` hardware decoder checks (`hw::decode`/`encode` edge cases against an independent decoder) (after y9m).
- `ferrofire-g8j` ieee9 RoCoF pin, waiting for the H basis from Anderson & Fouad.
- `ferrofire-vu3` TR-18 power-flow results.
- Found while researching: `ferrofire-38t` soap.yaml shunts, `ferrofire-922` diagram branch-flow second copy, `ferrofire-tne` baseMVA 100 assumption; the 8500 controls-off item is `ferrofire-xu4`.
