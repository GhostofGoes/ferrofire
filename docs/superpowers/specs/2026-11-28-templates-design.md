# Starter templates (design)

Bead: ferrofire-6zx. Branch: `templates` (studio-server ecb441b plus the ieee8500 branch).

## Intent

The user asked for "templates people can load for ieee 9 bus, ieee 123 bus, ieee 8500 bus, water ways and anything other
common models ... to get them started and as exemplars, also if there is a common industrial automation model people use".
A person who opens studio, or runs the CLI, should get a working model in one step, read where its numbers came from,
and know what to try first.

## Goals

- A template is a directory `templates/<name>/` with a manifest (`template.yaml`) and the model files. Templates ship
  inside the binary.
- Studio gets "New from template" (dialog by category), the same over HTTP and MCP; the CLI gets `ferrofire template list`
  and `ferrofire template new <name> <dir>`. Both reuse the existing create paths.
- The set: ieee9, ieee14, ieee13, ieee123, ieee8500, waterway, lock-and-dam, pump-station, quadruple-tank, tennessee-eastman, and (added by the user later) banshee-feeder1, feeder 1 of the Banshee benchmark
  behind NREL GHOST, from the MIT-licensed EPHCC repository, power flow matched to its published MATPOWER comparison. The full GHOST
  Urban-Banshee microgrid is bead ferrofire-6zx.9, not in this set.
- 2026-11-30: tennessee-eastman was removed before release (user decision, ferrofire-1jt): Ricker's te_4 code carries a copyright with no licence, so the template is out to be safe.
- Every template has a test that loads it and runs a few simulated seconds, plus a closed form or published number where
  one exists. Every number from a paper is cited (page or table) or marked unverified.
- Docs: a templates section in `docs/studio.md` and `README.md`.

## Non-goals

- HIL or hardware. The Kundur two-area system (belongs to the verify branch; bead filed for after it lands). EPANET Net1
  (see findings). Template editing or publishing UI. Vendoring data whose licence is unclear.

## Calls made by the orchestrator (not by the user, not re-argued here)

1. Branch `templates` = studio-server ecb441b + the ieee8500 branch merged in (feeder support, the ieee13/ieee123 feeder
   fixtures, `models/ieee8500.yaml`, `bench/ieee8500`). Only the Makefile conflicted in a test merge.
2. Template = directory + manifest (title, category power|water|industrial, one-paragraph description, source with
   citation and licence, "try this first"). Shipped by `include_str!`/`include_bytes!`, except data that cannot be committed.
3. Loading via studio dialog, HTTP, MCP and CLI, reusing create/import code.
4. The set above, with ieee8500 fetch-then-run, Johansson 2000 quadruple tank (both operating points plus a PI level loop),
   Ricker 1993 simplified Tennessee Eastman if the engine can express it, EPANET Net1 only if the engine models pressurized
   pipe networks, Kundur as a follow-up bead.
5. Distribution feeders open as run-only models (run, tags, plots), not canvas diagrams; the dialog says so.
6. A load-and-run test per template, plus a closed-form or published check.
7. Docs in `docs/studio.md` and README.

## What I found that changes the calls

1. **Run-only needs new studio plumbing, and it is wider than the feeders.** The workspace holds version 2 diagrams only
   (`Workspace::load` returns `Ok(None)` for anything else, and `run`, `tags`, `simulate` all take a `Diagram`). Of the
   existing models only `ieee9` and `lock-and-dam` are version 2. `waterway` and `pump-station` are version 1, as will be
   the Tennessee Eastman model (a v2 diagram would be about 60 blocks and 50 wires; the v1 states and expressions say the
   same in 40 lines). So "run-only model" is a general workspace kind (a version 1 `<name>.yaml`), not a feeder special
   case. It reuses `Model::load_in(text, Some(dir))`, which already resolves `power.feeder` against the workspace directory.
   The alternative (bead ferrofire-3o7, a one-block Feeder diagram) covers the feeders only and was rejected.
2. **The IEEE 13/123 data terms are unclear, so the ruling "if unclear, ship a fetch step" applies.** The only licence is
   `Version8/Distrib/License.txt` in dss-extensions/electricdss-tst (BSD-3, copyright EPRI and DSS-Extensions contributors).
   No file under `IEEETestCases/` carries a licence header, no file says the BSD text covers the IEEE test-feeder data, and
   the IEEE PES test-feeder page (cmte.ieee.org/pes-testfeeders/resources) states no terms for the data (only the site
   footer, "All rights reserved"). The committed `tests/fixtures/feeder/ieee{13,123}.feeder.json` already exist for tests
   and are model-1 variants of the stock cases, not the stock data. So ieee13, ieee123 and ieee8500 all ship with
   `data.mode: fetch` (model and command in the binary, data not). The manifest has a second mode, `bundled`, so flipping
   13/123 later is a one-line manifest change plus two `include_bytes!` lines once the terms are confirmed (bead filed).
   Tests may use the committed fixtures, since they already live in the repo.
3. **MATPOWER's BSD licence covers the code, not the case files.** MATPOWER's LICENSE says the case files "are not covered by
   the BSD license"; `case14.m` says it was converted from the IEEE CDF file at the UW Power Systems Test Case Archive
   (labs.ece.uw.edu/pstca), whose terms I did not find. The same holds for `models/ieee9.yaml` (already committed). Both
   are published numeric test data from 1962 and 1960s textbooks. They ship with attribution and the licence recorded as
   "case data: no explicit licence found (unverified)"; a bead asks for confirmation. This is the user's call (see unresolved).
4. **The quadruple-tank paper does not balance at P-.** Equation (1) and the parameter table are on p. 457 (read from the
   PDF). Setting dh/dt = 0 with the printed k, v, gamma and h0 gives flow residuals (outflow minus inflow, percent of
   outflow) at P- of -1.2, -0.2, +4.7, -0.3 for tanks 1 to 4, and at P+ of +0.2, -0.1, +0.7, -0.9. Tank 3 at P- is off
   by 4.7 percent (steady h3 from the printed inflow is 1.63 cm, printed 1.8 cm); that is the paper's own laboratory data, not a
   bug. The test pins all eight residuals at 1.5 percent except that one, which is asserted as 4.7 percent to within 0.3,
   with the reason in a comment. No bound is loosened silently.
5. **Tennessee Eastman is expressible, with one deviation.** Ricker publishes the reduced model's code
   (depts.washington.edu/control/LARRY/ (its Tennessee Eastman directory, file te4.zip): `te_4.f`, `te_4_pi.m`, `te_4_ss.m`, copyright N. L. Ricker, no licence
   stated). It has 8 states (4 molar holdups, 4 valve positions), 4 inputs, 10 outputs, everything algebraic or first-order
   ODE: this engine's `ode` states and expressions (`sqrt`, `exp`, `pow`, ternary) cover it. The one thing v1 cannot do is
   the 0.1 h sampled-and-delayed gas analyser (no clock symbol, no zero-order hold in v1); the template reports the
   unsampled composition and says so (bead filed). Because the code is copyrighted without a licence, the template
   re-implements the equations (facts) from the code's comments and cites it; it copies no code. The paper itself is paywalled
   and was not read: equation numbers and figure numbers come from the code comments, and the paper's Fig. 6 comparison is
   unverified. The steady-state check is the code's own (`te_4_ss.m`, `rx0`: derivatives of order 1e-13).
6. **EPANET Net1 is skipped.** The fluid blocks (`tank`, `reservoir`, `valve`, `spillway_gate`, `weir`, `turbine`,
   `miter_gate`) are open-channel nodes joined by head-difference links, evaluated explicitly. There is no pressurized
   pipe network solver (loops, Hazen-Williams head loss, demand-driven nodes). Bead filed with what is missing.
7. **ieee8500 and feeders in studio.** The 8500 has 367,921 tags; pushing that through the run event stream would stall the
   browser. Studio refuses to start a run-only model with more than 50,000 tags and names the CLI route instead.
8. Existing models stay where they are (about 28 files reference `models/*.yaml`). The registry table in `src/templates.rs`
   includes them from `models/`; only new templates put model files in `templates/<name>/`.

## Left to the builder

The exact wording of manifest text and dialog copy; the PI gains of the quadruple-tank loop (choose to settle both
levels in a few hundred seconds, show the P+ case is harder); the Tennessee Eastman loop gains (start from `te_4_pi.m`'s Kc and tauI,
continuous-time form, and say it is an adaptation); layout positions of the ieee14 and quadruple-tank diagrams;
whether the 13/123 export modes live in `export.sh` or a sibling script.
