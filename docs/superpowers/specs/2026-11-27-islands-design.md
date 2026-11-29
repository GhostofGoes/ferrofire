# Islands that stay alive: one reference and one frequency per energized island

Bead: `ferrofire-bmn`. Status: approved 2026-11-27 (option 1). Short design.

## Intent

A breaker attack that splits the grid should leave every island that has generation running on its own, as a real
grid does: each island keeps its own voltage, frequency and phase angle, and drifts away from the others until it is
reclosed. Today only the most-loaded island with a unit stays energized (`seeds()` in `src/power/pf.rs`), every other
island publishes 0 V, and one `system_frequency` block gives one frequency for the whole diagram
(`src/model/diagram/freq.rs`). This blocks split-grid breaker attacks, islanding scenarios and Aurora-style staging
(angle drift, reclose angle, sync-check). It also comes before running bennu's Siren hardware-in-the-loop against
ferrofire (`ferrofire-1ik`).

## Goals

1. In `islands: deenergize`, every island with an in-service generator stays energized. Each has one reference bus:
   the slack if it lies in that island, else the island's generator with the largest `PMAX` (ties: lowest bus index).
   Islands with no in-service generator publish 0 V as today.
2. One frequency state per energized island: `dw_i' = (sum over in-service units g of island i of (pm_g - pe_g) / base
   - d * dw_i) / (2 * H_i)`, `H_i` the sum of their `h_s`; 0 when `H_i` is 0 (the existing formula, per island).
3. Each island's phase angle advances with its frequency: published bus angles are the solved angle plus the island's
   accumulated `360 * f0 * integral(dw_i) dt` (degrees), so two islands drift apart.
4. An open branch whose two ends are both energized, in different islands, publishes the angle difference across it
   (degrees) and the slip (Hz): what a sync-check relay reads.
5. When a branch closes and joins two energized islands, the merged island's frequency starts at the
   inertia-weighted mean of the two, and the angle across the branch at the instant of closing is published.
6. Existing diagrams change nothing they publish while their grid stays in one island (byte for byte); `islands:
   fail`, the IEEE 8500 feeder and the balanced solver's results on an unsplit case are unchanged.

## Diagram surface (my calls)

- A diagram keeps one `system_frequency` block. Its `hz`, `dw` and `df_hz` outputs report the reference island (the
  most-loaded energized island, today's rule), so existing models and tests read the same values.
- Each `generator` gains outputs `hz`, `dw` and `island` (its island's values; `island` is an index, 0 for a
  de-energized unit). A `governor` responds to the `dw` of the island its generator is in.
- Branch tags: `sync_angle` (degrees) and `sync_slip_hz` while open between two energized islands, 0 otherwise;
  `close_angle` holds the angle at the last closing that joined two islands.

## Non-goals

- Per-generator rotor swing (each machine its own angle and speed inside one island): the separate RMS dynamics
  project, which needs each machine's inertia and transient reactance.
- The torque and current shock of an out-of-phase close: that needs waveform (EMT) simulation.
- Islanding in the IEEE 8500 feeder (`src/power/feeder`) or in `islands: fail`.

## Anti-goals

- Any change to what a model publishes while its grid is not split.
- An island kept alive with no unit to hold it (it stays at 0 V).
- A frequency that jumps when a split or a close happens, other than the merge in goal 5.

## Approaches

1. **One frequency per island (chosen by the user).** Covers split-grid attacks, reclose angle and sync-check with
   the data models already have.
2. Each generator swings on its own. Needs per-machine inertia and reactance the user does not have yet; later.
3. Keep every island energized but share one frequency. Cheap, but the cut-off island's frequency is wrong, so it is
   no use for Aurora staging.

## Acceptance

1. IEEE 9-bus split that isolates generator 3 with local load: both islands stay energized; the island short of
   generation slows, the one with surplus speeds up; the angle across the open breaker grows; reclosing publishes
   `close_angle` and the merged frequency is the inertia-weighted mean.
2. A split that leaves an island with no unit publishes 0 V there, as today.
3. `ieee9`, `waterway`, `lock-and-dam` and every existing test publish exactly what they do now while unsplit.
4. Two islands each with their own slack-equivalent solve to the same voltages as solving each island alone.

## Left to the builder

How the per-island sums reach the engine (island index per unit from the solve, per-unit states sharing one
derivative, or an island-indexed state); `enforce_q_lims` per island (a held reference promotes that island's next
unit); module split; the exact branch and generator tag names if the existing naming suggests better ones.
