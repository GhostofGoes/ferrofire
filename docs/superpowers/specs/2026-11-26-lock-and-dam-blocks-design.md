# Studio plan 5a: lock-and-dam physics blocks

Bead: `ferrofire-7ou.14` (child of `ferrofire-7ou`). Status: draft for approval. Date: 2026-11-26.

## Intent

Range builders asked for waterway and industrial-automation blocks next to the power blocks. The first plant they want
to draw end to end in the studio editor is a **lock and dam**: river inflow into an upper pool, a dam with spillway
gates and a hydro turbine, a navigation lock with filling and emptying valves and miter gates, and a vessel passing
through. The hydro turbine drives a generator on the power side, so an attack on the water side shows on the grid and
a dead bus freezes the gate actuators. Everything compiles to the existing model engine, runs in real time and bundles
into a provider like the 9-bus model.

Field-device config for the plant's RTUs and SCPI instruments is plan 5b (`ferrofire-m8y`), not this work.

## Goals

1. Eight new blocks in a new palette group `water`: `tank`, `reservoir`, `valve`, `spillway_gate`, `weir`, `turbine`,
   `miter_gate`, `vessel`.
2. A new port kind `Fluid` (beside `Signal` and `Electrical`): a link block's fluid terminal wires to a node block's
   fluid terminal, the way a line's terminal wires to a bus.
3. Lumped hydraulics: every tank level is a state; every flow is an expression of the heads at its two ends.
4. A miter gate cannot open against more than `max_head` of head difference, and says so on a `blocked` output.
5. Actuators (valve, spillway gate, miter gate) take an optional `powered` signal; while it is false they hold position.
6. `models/lock-and-dam.yaml`: a `version: 2` diagram of the whole plant on a 3-bus grid, loadable by `ferrofire check`,
   `ferrofire bundle` and `ferrofire studio --dir models`.
7. The editor (plan 3) draws fluid ports in their own colour and refuses a fluid-to-signal or fluid-to-electrical wire.

## Non-goals

- A pressure-network solve (EPANET-style), storage-less junctions, pipe friction networks.
- Pumps, motors, VFDs, conveyors, timers, chlorine dosing: follow-up bead after this lands.
- Submerged spillway flow (tailwater effect), hydraulic transients (surges, water hammer), waves, vessel buoyancy.
- Electrical load of the actuators on the bus (a few kW, below the grid model's resolution).
- RTU / FEP / SCPI config generation (plan 5b).

## Anti-goals

- Levels that oscillate or go negative at the example's `dt`. A user who opens a gate between two equal pools must see
  them stay equal.
- Any change in behaviour of a `version: 1` model or an existing block.
- A new crate dependency.

## Constraints

- Builds on the `studio-server` branch after plan 3 (editor, `ferrofire-7ou.10`) lands there; the registry, the
  `ports`/`tags` actions and the web palette come from plans 2 and 3.
- Lowering targets the existing model constructs only: `states` (`ode` / `toward`, with `min` / `max`), `outputs`
  expressions, `bodies` (1-D movers with `barriers` and `bounce`), and `power.drive`. A new construct in
  `src/model.rs` needs a stop-and-ask.
- SI units throughout: m, m², m³/s, s, MW. `g = 9.81`, `rho = 1000`.

## Approaches

1. **Primitive blocks plus an example diagram (chosen by the user).** Seven small blocks; `models/lock-and-dam.yaml`
   wires them into a lock and dam that opens ready to run. Flexible (a bypass culvert or a third gate is a wire away);
   more wiring on the canvas, which the example absorbs.
2. One composite `lock` block. Easy to place, but a black box: a different lock layout is a code change.
3. Both, with the composite built from primitives. Needs nested/grouped blocks, which the editor does not have.

Fidelity, also decided: lumped hydraulics, every fluid node is a tank or a reservoir (a junction without storage would
need an algebraic solve each step; a small tank behaves the same), and the plant couples to the grid through signal
wires (turbine `p_mw` to a generator's `p_set`, a bus voltage through a `compare` to an actuator's `powered`), with no
new electrical terminal on the water blocks.

## Design

### Blocks

Heads: a tank's head is `elev + level`; a reservoir's is its `head`. `ha`, `hb` are the heads at a link's `a` and `b`
ends, `dh = ha - hb`. `sq(dh)` is the signed square root with a linear segment near zero, so explicit integration does
not chatter at equal levels: `sq(dh) = sign(dh) * sqrt(|dh|)` for `|dh| >= h_lin`, `dh / sqrt(h_lin)` below, with
`h_lin = 0.01` m. Positive flow runs `a` to `b`. `sqp(x)` is the one-way form for the spillway, weir and turbine: `sqrt(x)` for
`x >= h_lin`, `x / sqrt(h_lin)` for `0 <= x < h_lin`, 0 below; it removes the infinite slope at zero head.

| Block | Ports | Params | Behaviour |
|---|---|---|---|
| `tank` | fluid `w`; opt in `inflow`; out `level`, `head`, `full` | `area` (m², req), `depth` (m, req), `elev` (0), `init` (req) | state `level`, `ode = (inflow + Σ flows in - Σ flows out) / area`, `min 0`, `max depth`; `full = level >= depth - 0.01` (the clamp at `depth` is a backstop that loses mass; a dam should carry a `weir` below it) |
| `reservoir` | fluid `w`; opt in `head`; out `head` | `head` (m, req unless the input is wired) | fixed head; never changes from flows |
| `valve` | fluid `a`, `b`; in `cmd` (0-1); opt in `powered`; out `position`, `flow` | `cv` (m³/s per √m at full open, req), `stroke_s` (60), `init` (0) | `position` moves `toward` `cmd` at `1/stroke_s` while `powered` (else holds); `flow = cv * position * sq(dh)` |
| `spillway_gate` | fluid `a` (upstream), `b`; in `cmd` (0-1); opt in `powered`; out `opening`, `flow` | `width` (m, req), `max_open` (m, req), `crest` (m elevation, req), `cd` (0.6), `stroke_s` (300), `init` (0) | `opening` (m) moves toward `cmd * max_open` at `max_open/stroke_s` while powered; `flow = cd * width * opening * sqrt(2g) * sqp(ha - crest)`, one way only |
| `weir` | fluid `a` (upstream), `b`; out `flow`, `overtopping` | `length` (m, req), `crest` (m elevation, req), `cw` (1.7) | uncontrolled overflow of a fixed crest (the dam's overtopping or an emergency spillway): `flow = cw * length * (ha - crest) * sqp(ha - crest)` for `ha > crest`, else 0; `overtopping = flow > 0` |
| `turbine` | fluid `a` (headwater), `b`; in `gate` (0-1); out `flow`, `p_mw`, `head` | `q_max` (m³/s at rated head, req), `h_rated` (m, req), `eta` (0.9) | `flow = q_max * gate * sqp(dh) / sqrt(h_rated)`; `p_mw = rho * g * flow * max(dh,0) * eta / 1e6`; `head = max(dh, 0)` |
| `miter_gate` | fluid `a`, `b`; in `cmd` (binary: open); opt in `powered`; out `position`, `open`, `closed`, `blocked`, `flow` | `cv_open` (m³/s per √m, req), `stroke_s` (90), `max_head` (0.3 m), `init` (0) | `position` moves toward `cmd ? 1 : 0` at `1/stroke_s` while powered, except that it does not move toward open while `position < 0.01 && |dh| > max_head`; `flow = cv_open * position² * sq(dh)`; `open = position >= 0.99`, `closed = position <= 0.01`, `blocked = cmd && closed && |dh| > max_head` |
| `vessel` | variadic in `open1..openN` (barrier open); opt in `go` (binary, default true); out `x`, `dir` | `n` (req), `at` (list of N barrier positions, req), `length` (req), `speed` (m/s, req), `x0` (0), `dir0` (1) | lowers to one `bodies` entry: `speed = go ? speed : 0`, `barriers = [{at: at[i], open: openI}]`, `bounce: [0, length]` |

Closing a miter gate is always allowed, as on a real gate (it swings into still water once heads equalise).
`blocked` is the operator's "gate strain" alarm and the tag an attacker probing the interlock would watch.

### Wiring rules (checked at load, errors name the blocks)

- A fluid terminal wires only to a fluid terminal; one end must be a node (`tank`, `reservoir`), the other a link.
- Each link terminal (`a`, `b`) wires to exactly one node. A node's `w` takes any number of links.
- A link whose `a` and `b` reach the same node is an error.
- A vessel's `at` list has exactly `n` entries, each inside `[0, length]`.

### Lowering

A new `src/model/diagram/fluid.rs`, alongside `power.rs` and `freq.rs`, lowers the `water` group after the signal
blocks: each link's `flow` (and other outputs) becomes an `outputs` expression over the node heads; each tank becomes a
`states` entry whose `ode` sums the flows touching it; actuator positions become `toward` states whose `rate` is zero
while `powered` is false (and, for a miter gate, while the interlock holds). Output names follow the existing
`block.port` rule, so `ports` / `tags` / `peek` and the editor's live plots work without change.

### Stability check

A conservative guard, not an exact limit. Every link's flow has a bounded slope `k` with respect to head (the linear
segments above give it): valve `cv / sqrt(h_lin)`, miter gate `cv_open / sqrt(h_lin)`, turbine
`q_max / sqrt(h_rated * h_lin)`, spillway `cd * width * max_open * sqrt(2g) / sqrt(h_lin)`, weir its slope at
`depth - crest` of the upstream tank, `1.5 * cw * length * sqrt(depth - crest)`. For each tank, the check sums the `k`
of every link touching it and requires `h * Σk / A < 1` (the forward-Euler bound with margin for the neighbour; the
engine's RK4 per substep, `src/model.rs` step loop, is stabler still), with `h = dt / substeps`. Reservoirs are never
checked. At load the compiler computes this for
every tank and refuses the model with the smallest `substeps` that would pass: `tank chamber needs substeps >= 4 at dt 0.1 (has
1)` (the loader prefixes the file name, as it does for other load errors; `Diagram` has no name).

### Example: `models/lock-and-dam.yaml`

Geometry follows `models/waterway.yaml` (lower approach `[0,100]`, chamber `(100,200]`, upper approach `(200,300]`,
lower gate at 100, upper at 200) so the vessel behaves like the existing waterway boat. Sizes in the order of a
Mississippi lock and a small run-of-river plant, the builder picks exact values within these:

- upper pool: `tank`, area ~2e6 m², init 15 m; `inflow` from an input tag `river.inflow` (default ~300 m³/s);
- lower pool: `reservoir`, head 5 m;
- dam: one `spillway_gate`, one `weir` (the dam crest, about 1 m below the upper pool's `depth`), and one `turbine` (~15-20 MW at rated head 10 m) whose `p_mw` drives a generator on bus 2
  of a 3-bus feeder (as `models/pump-station.yaml`, bus 1 slack);
- lock chamber: `tank`, area ~6000 m² (33.5 m by 183 m), init 5 m; filling `valve` upper pool to chamber, emptying
  `valve` chamber to lower pool, sized to fill or empty in 8-15 minutes;
- `miter_gate` upper (upper pool to chamber) and lower (chamber to lower pool);
- `vessel` with barriers at 100 (lower gate `open`) and 200 (upper gate `open`);
- actuator `powered` from `compare(bus-3.voltage > 0.9)`; a breaker on the 2-3 line;
- input blocks for every command (`*.cmd`, `turbine.gate`, `river.inflow`, `vessel.go`), output blocks for levels,
  positions, flows, `blocked` alarms, `dam.overtopping`, `turbine.p_mw` and `vessel.x`.

## Acceptance

Tests 1-9 are in `tests/water.rs` (or `tests/diagram.rs` where it is a load error), run by `make check`:

1. **Upbound lockage**: from rest, a scripted sequence of writes (open lower gate, vessel enters, close, fill, open
   upper gate) gets the vessel past x = 200, with the chamber within 1 % of the upper pool before the upper gate moves.
2. **Interlock**: commanding the upper gate open with the chamber at the lower level leaves `position` at 0 and sets
   `blocked`; once the chamber fills, the same command opens it.
3. **Mass conservation**: two tanks and a valve, no inflow: total volume constant to 1e-9 relative over 10,000 steps.
4. **Equal pools stay equal**: an open miter gate between two tanks 0.2 m apart settles monotonically (no overshoot
   beyond 1 mm) and two equal pools never move.
5. **Turbine**: `p_mw` matches `rho*g*Q*H*eta/1e6` to 1e-9, and the generator's `p` follows it in the power flow.
6. **Power coupling**: opening the 2-3 breaker freezes every actuator wired to `powered` mid-stroke; closing it
   resumes.
7. **Stability check**: a model below the bound is refused with the message above; the example loads at its own `dt`.
8. **Wiring errors**: each rule above has a test asserting its message.
9. **Overtopping**: with every gate shut and the turbine off, `river.inflow` raises the upper pool until the weir
   overtops; the level then levels off below `depth` (inflow equals weir flow within 1 %), and `full` stays false.
10. **Real time**: `ferrofire check models/lock-and-dam.yaml --steps 36000` (one hour at dt 0.1) with p99 step time
   under 1 ms on the Lima arm64 rig. A manual gate (`make lock-and-dam-bench`), not part of `make check`.
11. **Editor**: the palette shows a `water` group with all seven blocks and their docs; a Playwright test opens
    `lock-and-dam`, runs it live, writes `upper_gate.cmd` and sees `upper_gate.blocked` go to 1. Runs under `make web-e2e` (plan 3), not `make check`.

## Settled after the builder check (my calls)

1. **Task split**: server work (fluid port kind, `water` group, wiring checks, lowering, stability check, example,
   tests 1-10) is plannable now on `studio-server`. Editor work (fluid port colour, refusing mismatched wires in the
   canvas, acceptance 11) becomes beads blocked on `ferrofire-7ou.10`.
2. **Stability check**: a conservative per-tank guard with linear segments on every one-way flow (above), not an exact
   limit. The example sits near 0.1 against a bound of 1.
3. **Full tanks**: the `weir` block gives a dam a physical overflow, so the `depth` clamp is a backstop that the
   example never reaches. Closing the spillway gates in a flood until the dam overtops is a scenario the model now
   shows (`dam.overtopping`, test 9).
4. **Code facts the plan relies on**: `water` blocks are excluded from the `signal::lower` path; fluid terminals get a
   kind check where terminal wires are judged electrical today (`src/model/diagram/mod.rs`, `check_wire`); the vessel
   extends the variadic-port rule for `open1..openN` and uses the existing `List` param for `at`; the reservoir's
   `head` param is required unless its `head` input is wired (a new conditional check); the turbine to generator to
   bus voltage to `powered` loop has a one-step lag, as in `pump-station.yaml`, and no output cycle.

## Left to the builder

Exact example sizes within the ranges above; the editor colour for fluid ports; test file layout; whether `sq` lowers
to an inline expression or a helper in the expression language (no new expression function without a stop-and-ask).
