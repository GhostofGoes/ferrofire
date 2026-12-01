# Proving ferrofire's numbers: a verification strategy for every published calculation

Bead: `ferrofire-3t2`. Status: draft for approval. Date: 2026-11-28. Research inputs: an inventory of every
calculation in six areas, a survey of reference tools and V&V methods, and a skeptical review of the first strategy
(the inventory is committed beside this file as `2026-11-28-verification-inventory.md`: 71 calculations in six
areas, each with its current evidence and gap; it bounds "every published calculation").

## Intent

ferrofire is the physics behind field devices, RTUs, PLCs and now real hardware, so a wrong number reaches an operator
or a relay. Today the strongest evidence is one independent power-flow reference (PYPOWER 5.1.19 on the IEEE cases)
and OpenDSS on the 8500 feeder; most other checks compare ferrofire with its own earlier output, which proves
stability, not correctness. The user wants to know, area by area, how we prove the equations and calculations are
right, and to say so honestly in one place.

## What "right" means (the user's rulings, 2026-11-28)

- **Physics is the contract; bennu is a check.** Tests check ferrofire against independent solvers, closed forms and
  invariants. Where stock bennu behaves differently (PV bus made PQ after a write, Modbus clamp or wrap, pybennu
  rounding to 3 decimals, number formatting), the difference is written down and a parity test pins it, unless we
  decide to copy bennu.
- **Open tools only** (no PSS/E, PowerWorld, PowerFactory or PSLF licence): PYPOWER, pandapower, OpenDSS, scipy,
  python-control, and ANDES or MATPOWER on Octave where they fit.
- **Verification, not validation.** We claim the code computes its stated equations correctly. We do not claim the
  models match real plant; there is no measured data now, and the docs say so.
- **The claim to publish:** matches PYPOWER, pandapower and MATPOWER's own case9 solution (the manual prints none; the
  solution ships as `soln9_pf.mat` in MATPOWER's `lib/t/` folder (tag 8.1)); matches OpenDSS on the 8500
  feeder; dynamics and hydraulics match closed forms and an independent ODE solve; physical validity not claimed.
- **Water coefficients move to published values.** The weir default cw = 1.7 is the ideal broad-crested weir
  (discharge coefficient 1.0) and the spillway cd = 0.6 uses head over the crest. Both change to coefficients from a
  cited rating table, with the head convention that table uses, and are verified against it. Existing water models
  will publish different numbers; that change is intended and is called out in the commit and the README.
- **Power-flow coupling stays one solve per step.** The machine equations are RK4, but the network is solved once per
  step, so the coupling is first order in dt. Document it and measure it: a test reports the error as dt shrinks so
  the error at dt 0.1 s is a known number.
- **Hardware outputs clamp to each point's min/max, one warning per point** (bead `ferrofire-4ci`, after the hil branch
  lands).
- **Reproduce published studies.** Where a paper, report or benchmark release publishes its case data and its numbers,
  ferrofire reruns the case and matches them within the paper's printed precision, citing the paper (DOI, table or
  figure). Results produced in commercial tools (PowerWorld, PSS/E, PowerFactory) count as references this way, with
  no licence needed. Each comparison states the modelling assumptions that must match (load model, machine model,
  bases, controls) and which ones differ.
- **The 8500 comparison is a manual make target** that writes a dated results file under `docs/bench/results/`; it is
  run before a merge or release. The feeder data cannot be committed.

## Goals

1. Every published calculation has a named kind of proof (independent reference, published result, closed form,
   invariant, convergence order, metamorphic property, bennu parity, or regression pin only), a tolerance with a reason,
   and a test that fails when it breaks.
2. A second independent power-flow reference (pandapower) beside PYPOWER, so the core does not rest on one lineage.
3. Closed-form tests that settle signs and units goldens can hide: lossless phase shifter, 2-bus flow, PV to PQ at a
   Q limit, droop, RoCoF at t = 0+, first-order response, Torricelli drain, lock fill time, weir level.
4. Convergence-order tests: RK4 shows order 4 on smooth cases; the power-flow coupling shows its order; both measured.
5. An independent ODE reference (scipy `solve_ivp`, python-control `lsim`) for the lowered dynamics and the signal
   blocks, generated once and committed with its generator.
6. Islands: the island rules (ranking of island 1, reference bus per island, dead-bus convention, per-island angle
   offset) written as a spec and tested against a brute-force reimplementation over random splits.
7. A set of reproduced published studies, at least one per area that has one (power flow, frequency response after a
   trip, unbalanced feeder, water), each a test or a manual target with its citation, case source and tolerance.
8. A report, `docs/verification.md`: one table per area naming the proof, the reference and who produced it, the
   tolerance and the test. Regression pins are labelled as such.

## Non-goals

- Validation against measured plant data (no data now; a later layer if a rig run or PMU record appears).
- Commercial-tool comparisons.
- Re-solving the network inside RK stages.
- New physics (controls on the 8500, machine models beyond the classical swing, synchronising torque at a merge).

## Anti-goals

- A tolerance looser than the error the bug it guards would cause.
- A reference produced by ferrofire itself counted as proof of correctness.
- A test that fails on a correct build because two correct solvers stop on different mismatch rules.
- Any change to published values except where a ruling above asks for it (water coefficients), each called out.

## Approaches

1. **Layered proof, each layer labelled (chosen).** Independent references where they exist, closed forms and
   invariants where they do not, convergence order for the integrator, metamorphic properties for indexing and base
   bugs, published results as sanity checks, bennu parity where bennu is compared. Each catches what the others miss.
2. **One strong oracle per area.** Simpler (pandapower for power, OpenDSS for the feeder, scipy for dynamics), but a
   shared convention (MATPOWER's shifter sign, a frozen network) passes unseen, and water and islands have no oracle.
3. **Validation first** (a rig or vendor tool). Settles physical adequacy, but needs data and licences the user does
   not have now, and still needs layer 1 to find code bugs.

## Settled calls (mine, from the review)

1. **Tolerances are measured, not guessed.** Run the references and ferrofire at a tight mismatch (1e-12) on each case,
   record the spread, and gate at about 10x the spread, never looser than today's VM 1e-6 pu / flows 1e-4 MW. Solver
   agreement, closed-form and discretisation tolerances are separate numbers with separate reasons.
2. **Published numbers are matched at the precision printed, and labelled for what they catch.** A table printed to 3
   or 4 decimals catches a wrong case, a wrong convention or a modelling difference, not a 1e-4 slip; the independent
   solvers catch the slips. A plot read off a figure counts only as a qualitative check.
3. **The phase-shifter closed form follows MATPOWER's branch model** (cite the manual's equation), and the report says
   it proves "same convention as MATPOWER", not independent physics. Add shifter cases to the PYPOWER DC goldens too.
4. **Volume balance is bookkeeping.** RK4 keeps linear invariants for any flow law, so the lock-and-dam volume balance
   is a clamp-leak test, not proof of the flow laws.
5. **Water closed forms run on reduced models** (reservoir-fed, instant valve, no pool dynamics) for tight tolerances;
   the full lock-and-dam model gets a stated expected deviation. The drain-order test stays well above `H_LIN`.
6. **Convergence runs change the model's dt** (ZOH and TAU read the file dt), and merge or split runs stay at dt 0.05 or
   below, since TAU = max(0.1, 2 dt) changes the model above that.
7. **Sparse LU** is compared with scipy `splu` on committed case300 and 13/123 Jacobians; the 8500 comparison is an
   `#[ignore]` test with a condition-aware tolerance.
8. **8500 events with tags** are compared per event on the committed 13/123 feeders and on a sampled subset of tags on
   the 8500.
9. **Goldens stay generated by `make golden`** with every package version pinned in the uv line, and the generators
   committed; a small committed set (case9, case14) lets `make check` run offline.
10. **Wire numbers stay full-precision f64 Display.** `docs/datagram-v1.md` shows `-3e-7`, which Rust prints as
    `0.0000003`: fix the doc. Add NaN/inf finiteness at publish to the corpus. bennu's formats (6 decimals in C++,
    Python repr, round to 3) are listed as known differences.

## Published studies to reproduce (candidates, best first)

Found on 2026-11-28; items marked unverified were not opened and must be checked before they are cited. No source
found prints a PowerWorld or PSS/E solved-state table beside a case that can be rerun in full; the commercial-tool
evidence is the solved state stored in the TAMU case files and the TR-18 results files.

1. **Kundur two-area system, load flow** (Kundur 1994, Example 12.6; tabulated with Kundur's book values beside a
   Dynawo run at https://colib.net/testCases/kundur_two_area_system/). All data on one page; bus voltages and angles,
   generator outputs (700, 700, 719, 700 MW) and the 400 MW inter-area transfer. A Newton check and the base for a
   classical-swing two-area model. Eigenvalues are plots only and need exciters and PSS, so not matched.
2. **EPANET example networks** (OpenWaterAnalytics/EPANET on GitHub, MIT licence; EPANET 2.2 manual EPA/600/R-20/133).
   Net1 is small and the repo has a test suite; first check what reference outputs its tests hold. Applies to the pipe,
   tank, pump and valve blocks; EPANET has no weirs or gates. Pin the EPANET version (2.2 and 2.3 differ).
3. **TAMU ACTIVSg200 (and ACTIVSg2000) synthetic grids** (Birchfield et al., IEEE Trans. Power Syst. 32(4), 2017;
   https://electricgrids.engr.tamu.edu/). Made in PowerWorld, shipped in PowerWorld, MATPOWER, PSS/E and PSLF formats
   with the solved state stored. Compare ferrofire's solve with the stored PowerWorld state; switched shunts, taps,
   Q limits and (2000) area interchange must be matched or switched off. Free to use with citation; no formal licence,
   so do not redistribute the files, and keep them out of the repo like the 8500 data.
4. **WSCC 9-bus, generator 3 trip, settling frequency** (A. Birchfield, Texas A&M ECEN667 lecture on governors,
   PowerWorld case wscc_9bus_IsoGov): 85 MW lost, two 5% droop governors on 500 and 250 MVA, 59.66 Hz settled. A
   hand calculation confirmed by a PowerWorld plot; matches the steady state only (no nadir or RoCoF printed). A
   teaching slide, so cited as such.
5. **IEEE 8500 published solution** (Solutions.zip in the working group's 8500node.zip; see Facts checked). Voltages,
   currents, powers and taps per node: the published reference for the 8500, compared through the manual target.
6. **IEEE 8500 / 9500-node feeder, OpenDSS against GridLAB-D** (PNNL-33471, Anderson et al., 2022, Appendix C, Tables
   18-23): voltage, current and power at named sample points (S1-1, S2-1, S1-2, S3-2, also used in the original 8500
   validation), with the percent difference between the two tools (voltage 0.004-0.05%). ferrofire already solves the
   8500 three-phase; compare at those points, after checking whether the 9500's DERs can be switched off to recover
   the 8500 state.
7. **IEEE PES TR-18, Benchmark Systems for Small-Signal Stability Analysis and Control (2015)**
   (https://cmte.ieee.org/pes-psdp/?p=331): six systems checked in at least two tools including PSS/E, with results
   files. Needs exciters and PSS, so out of reach for the classical swing; listed for later, and its power-flow results
   (if printed) can be matched now.
8. **IEEE PES distribution test feeders** (https://cmte.ieee.org/pes-testfeeders/resources): first check which zips hold
   published solution documents (13, 34, 123 are thought to); ferrofire's 13 and 123 fixtures are load-model-1
   variants, so a stock run is needed to compare.

Not found: a generator-trip case with all data and a printed PSS/E or PowerWorld nadir and RoCoF; a lock filling
benchmark with full geometry and printed results (the USACE lock manuals EM 1110-2-1604 and 1610 and ERDC/CHL physical
model reports are the leads, not yet opened).

## Facts checked against sources (2026-11-28)

- **ieee9 inertia basis.** H = 23.64, 6.40, 3.01 s with ratings 247.5, 192, 128 MVA (arXiv 2608.18318, Table I, network
  on a 100 MVA base). On machine base they would be 9.55, 3.33, 2.35 s, so the values ferrofire uses are on the 100 MVA
  system base, as models/ieee9.yaml treats them. This is inferred (no source states the base outright); confirm it
  from Anderson & Fouad before the RoCoF closed form pins a number. The review's "2.3x too little inertia" is not
  supported.
- **MATPOWER case9.** The manual (v3.2 to 8.1) prints no solved case9; case9.m is a flat start; the solution ships as
  `lib/t/soln9_pf.mat`. Use that file, or MATPOWER on Octave, as the reference.
- **IEEE 8500 published solution.** The working group's 8500node.zip holds Solutions.zip with Solution-Balanced.xls and
  Solution-unBalanced.xls: sheets Voltages (per node magnitude, angle, pu), Currents, Powers (kW, kvar per terminal) and
  Taps (for example the substation connector at 11979.7 kW, 537.6 kvar; source 1.05 pu; first regulator tap 1.0125).
  Regulators controlled, capacitors ON at peak. This is the published 8500 reference, beside OpenDSS; compare with the
  taps from its Taps sheet.
- **Water coefficients (USBR Water Measurement Manual).** Broad-crested: Q = Cd (2/3) sqrt(2g/3) L H^1.5 (eq. 2-38/39),
  so 1.705 is Cd = 1; the manual gives no Cd range, so the builder finds the published range (Bos, Discharge
  Measurement Structures, or USBR chapter 7) and cites it. Gates and orifices: free-flow head is upstream water surface
  to the centre of the opening, Cd 0.61 for full contraction, about +/-2-3% (chapter 9, eq. 9-1b, 9-2); ferrofire's
  spillway uses head over the crest, so it changes to the centreline form. Ogee spillways: C about 2.15 SI at design
  head (from 3.90 US; EM 1110-2-1603 not yet read).
- **Tools on linux/arm64, Python 3.10 (ff-physics):** pandapower 3.5.6 (pure Python), OpenDSSDirect.py 0.9.4 with
  dss_python 0.15.7 (aarch64 backend wheel), andes 1.9.3 with kvxopt 1.3.3.1 (aarch64 wheel; andes 2.0 needs 3.11).
  wntr has no Linux aarch64 wheel: compare EPANET by building the MIT EPANET C library in the container, or run wntr
  on the macOS host. pandapower stops on mismatch in MVA (`tolerance_mva`, default 1e-8), handles shifters in AC
  (with `calculate_voltage_angles=True`) and DC, and imports MATPOWER cases (`from_mpc`).

## Settled after the builder check (mine)

1. **Water coefficients: change first, then verify against the new constants.** One slice changes every default water
   coefficient (weir, spillway, ogee, gate and lock valve, culvert losses) to a cited published value with the head
   convention of its source, or, where no source fits, marks it in an assumptions register. The water fixtures and
   snapshots that move are re-pinned in the same slice, the commit lists each one with old and new values, and the
   README says existing water models publish different flows. The closed forms are then written against the new
   constants.
2. **Solver agreement.** ferrofire and each reference run at their tightest stop (1e-12 where the tool allows) for the
   comparison. The gate is about 10x the measured spread and never looser than VM 1e-6 pu / flows 1e-4 MW. If a case's
   own spread exceeds that floor, the case is kept, its gate is widened to 10x the spread, and the report row says why
   (the measured spread and its cause); it is never dropped silently.
3. **Committed vs generated.** PYPOWER and pandapower goldens stay generated by `make golden` (each package pinned,
   one uv environment per tool if their Python floors differ). A small set (case9, case14 from PYPOWER) is committed
   so `make check` runs offline. MATPOWER's `soln9_pf.mat` values, the ODE references (scipy, python-control) and the
   reduced-model closed-form numbers are committed with their generators. Licensed or unredistributable data (8500,
   TAMU) is never committed; their tests read it from a path and are manual targets.
4. **Branches.** Work that touches only the verify tree (power flow, dynamics, islands, water, engine, report) starts
   on branch `verify` now. The 8500 slices and the hardware decoder checks wait for the merge (bead `ferrofire-y9m`),
   then land on the merged tree.
5. **Published studies.** A match within the printed precision is a pass. A mismatch explained by a stated modelling
   difference (switched shunts, area interchange, load-model-1 fixtures, machine model) is a "known difference" row
   with the measured gap. An unexplained mismatch is a bug bead and keeps that study out of the published claim until
   fixed; it does not block unrelated merges.
6. **Unconfirmed facts.** The ieee9 RoCoF test waits until the H basis is confirmed from Anderson & Fouad; if it cannot
   be confirmed, it pins with the assumption stated in the test and the report.
7. **Phase-shifter convention.** ferrofire follows MATPOWER's (the case format is MATPOWER's). pandapower's converter is
   expected to agree; a disagreement becomes a bead and a documented convention row, not a silent tolerance.

## Found while researching (each becomes a bead; none is fixed by this design)

- `models/soap.yaml` (siren branch) drops 29 bus shunts and 8 transformer charging susceptances from case300; under the
  physics contract it should match case300 or say why not.
- No golden case has a nonzero phase shift; the diagram's branch-flow expressions are a second copy of the equations.
- The importer assumes baseMVA 100 (a warning only), and the swing block's `base_mva` is independent of the case base.
- The 8500 fixture is taken with controls off after control-chosen taps, so the published IEEE results come from a
  different run; compare a stock-controls OpenDSS run with them, and say which state is compared.

## Left to the builder

Case selection beyond the ones named, file layout of the references and their generators, how the report table is
generated or kept in step with the tests, the brute-force island reimplementation, which closed forms need a reduced
model, and the order of work (the plan's first slice should be the second power-flow reference, the shifter proof,
the convergence-order tests and the closed forms, which are independent of each other).
