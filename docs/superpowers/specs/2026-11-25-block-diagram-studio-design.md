# ferrofire studio: block-diagram models that bundle into a provider binary

Bead: `ferrofire-7ou`. Status: draft for approval. Date: 2026-11-25.

## Intent

Range builders should be able to draw a range's physical process (power system, plant dynamics, control loops) as a
block diagram, with no MATLAB, Simulink or PowerWorld, and get out one ferrofire binary that runs that model as the
provider behind stock bennu RTUs in a SCEPTRE / phēnix range. AI agents should be able to do everything a person can
do in the editor, through a web API and an MCP server, so a model can be built, checked and bundled by an agent.

The first real model is the **IEEE 9-bus system** (WSCC 3-machine, 9-bus, MATPOWER `case9`) with generators,
transformers, lines, loads and breakers, and believable **system frequency** behaviour: trip a breaker and the HMI
shows frequency sag and recover as governors and AGC respond.

The editor is a standalone web app served by ferrofire itself. phēnix builder integration is not part of this work.

## Goals

1. Draw the IEEE 9-bus system plus its governor and AGC control in a browser editor, save it, and run it.
2. A versioned diagram model format (`version: 2`) that ferrofire loads and runs. Every `version: 1` model keeps
   loading and behaving exactly as today.
3. Frequency dynamics at "level 2": one aggregate system frequency driven by a swing equation, with governor droop and
   AGC blocks, on top of the existing steady-state AC power flow solved every step.
4. `ferrofire bundle`: one self-contained executable per range (ferrofire engine plus the embedded model and its
   case files) for Linux x86_64 and aarch64.
5. `ferrofire studio`: one Rust server that serves the editor, a JSON web API and an MCP endpoint, all over the same
   Rust core. Every operation the editor can do is available to an agent.
6. A canvas open in a browser updates live while an agent edits the same diagram.
7. Works with ferrofire's own field device and FEP: ferrofire field-device RTUs run against a bundled provider, and a
   FEP gateway (`<mode>fep</mode>`) polls them and re-serves their points, with no changes to either.

## Non-goals

- phēnix builder integration (palette or canvas inside builder). Later, if wanted.
- Code generation (diagram to generated Rust, compiled per model).
- Per-machine transient stability: rotor angles per generator, loss of synchronism, stiff/implicit solvers,
  electromagnetic transients. The README already rules these out.
- The full block list in the bead. This work ships the blocks the 9-bus model needs (below); the rest are follow-up
  beads.
- GPU or ensemble runs (the bead's scaling notes stay notes).
- Multi-user accounts, permissions or merge of concurrent edits beyond "last write wins, everyone sees it".
- Generating field-device or FEP `config.xml` from the diagram (assigning tags to RTUs and FEPs). A follow-up bead.
- Driving a live range from the studio. `probe`, `top` and `doctor` already do that.

## Anti-goals (would make this a failure even if it technically works)

- Diagram semantics implemented twice. The browser editor never decides what a diagram means: validation, port types,
  compile errors and simulation all come from the Rust core through the API.
- Any change in behaviour of existing `version: 1` models: the waterway and pump-station traces must stay identical
  (existing tests keep passing unchanged, except the one assertion in `src/model.rs` that `version: 2` is refused,
  which flips).
- Blocks that draw in the editor but do not run, or run differently in `studio` preview than in the bundled provider.
- A second thing to deploy on the provider VM. The provider is one file.
- A change to the wire between provider and RTUs. Datagram v1, the REP protocol and the bennu power tag names
  (`bus-N.voltage`, `branch-<c>_<f>-<t>.active`, `generator-<c>_bus-<b>.*`, `load-<c>_bus-<b>.*`) stay as they are.

## Constraints

- Rust, edition 2021, `rust-version = "1.99"`. New Rust code meets the existing quality gates (`docs/quality.md`):
  `make check` (fmt, clippy `-D warnings`, tests, CRAP < 10 per function, dryer < 0.8) and `make mutate` (no surviving
  mutants). Thresholds are not relaxed.
- Builds and gates run in the `ff-rust:22.04` container; `cargo` is not on the macOS host. `make check` in the container
  must pass without Node installed (see Editor, below).
- New crates must pass `deny.toml` (licences, advisories). tokio (multi-thread runtime) is already a dependency.
- Provider targets: Linux x86_64 and aarch64 (arm64 phēnix rigs included).
- Real-time stepping at the model's fixed `dt` (today 0.05 to 0.1 s). A 9-bus step, power flow included, has to fit
  well inside `dt` on a provider VM.
- Stock bennu field devices must work unchanged against the bundled provider.

## Approaches considered

### Where the editor, API and MCP live

| | Approach | Trade-off |
|---|---|---|
| **A (picked)** | Everything in ferrofire: `ferrofire studio` serves the editor (assets embedded), a JSON API and MCP, all calling the Rust core that also runs the model | One source of truth, one binary. Costs new Rust deps (HTTP server, MCP) and a frontend build inside a Rust repo |
| B | Separate Node/TypeScript app (editor, API, MCP) that shells out to the `ferrofire` CLI | Fast UI iteration, mature TS MCP SDK. Diagram rules written twice (TS and Rust) and drift; two deploys |
| C | Files and CLI only: `ferrofire validate/simulate/bundle --json`, a thin MCP wrapper, static editor | Cheapest. No real web API and no live shared canvas |

Picked **A**: it matches "one ferrofire binary" and keeps a single definition of what a diagram means.

### How a diagram becomes something a range runs

| | Approach | Trade-off |
|---|---|---|
| 1 | Diagram is a model file; the stock binary loads and compiles it to a flat dataflow at startup | One binary for every range; model changes are file pushes; no toolchain |
| **2 (picked)** | As 1, plus `ferrofire bundle` packs engine and model into one executable per range | Same engine as 1, one-file deploys; about a day more |
| 3 | True codegen: diagram to generated Rust, cargo builds a dedicated binary | Fastest at run time, but a Rust toolchain and an arm64 cross-compile per model change; the bead says no codegen |

Picked **2**.

### Power-system fidelity

| | Level | Trade-off |
|---|---|---|
| 1 | Steady state only (today): flows and voltages jump to the new solution, frequency is a flat 60 Hz | No new physics; nothing for operators to watch after a trip |
| **2 (picked)** | Power flow each step plus one aggregate system frequency (swing equation), governor droop and AGC blocks | Frequency sags and recovers after a trip; control blocks get real use; moderate engine work |
| 3 | Full transient stability per machine | A separate project; stiff solvers and machine models |

Picked **2**.

## Design (decided)

### Pipeline

```mermaid
flowchart LR
  ED["browser editor<br/>(React Flow)"] -- JSON API + live events --> ST
  AI["AI agent"] -- MCP / JSON API --> ST
  subgraph ST["ferrofire studio (one Rust process)"]
    CORE["diagram core:<br/>edit ops, validate,<br/>compile, simulate"]
  end
  CORE -- saves --> F["model.yaml<br/>(version: 2)"]
  F --> B["ferrofire bundle<br/>--target aarch64"]
  B --> P["provider executable<br/>(engine + model)"]
  P -- datagram v1 / REP --> RTU["stock bennu RTUs"]
```

The same compile path runs in three places: `studio` preview, `ferrofire run model.yaml`, and a bundled provider.

### Model format version 2

- YAML, `version: 2`, same file conventions as v1 (`dt`, `params`). The web API and MCP carry the same schema as JSON.
- A v2 model is a diagram: **blocks** (id, type, parameters, editor position), **wires** (`from: block.port`,
  `to: block.port`), and an ordered **published tags** list. The editor layout lives in the same file, so one file
  round-trips through the editor with nothing lost.
- Published tag order defines the provider's publish order, so `publishPoints.txt` falls out of the diagram.
- Parameters may be numbers or expressions over `params`, using the existing expression language (`src/expr.rs`).
- `version: 1` files load through today's code path untouched. The loader picks the path by `version`.

### Execution semantics

- **Fixed step.** The model's `dt`, as today; no solver choice. Continuous states integrate with the existing RK4 and
  substeps.
- **Compile to a flat dataflow.** On load, blocks lower onto the engine's slot vector: algebraic blocks become
  expression nodes in the topologically sorted evaluation order; continuous blocks become ODE states; discrete blocks
  (unit delay, zero-order hold) update once per step; all power blocks become one network case solved once per step by
  the existing AC Newton-Raphson (`src/power`). There is one network solve per step however many power blocks there
  are.
- **Algebraic loops are a compile error** that names the blocks in the loop. A loop is broken by a state or delay block.
- **Engine placement.** v2 diagrams are lowered, in a child module of `model`, onto the existing v1 internal model
  (inputs, ODE states with bounds, `toward` states, expressions, power with drives) and compiled by the existing code,
  so every consumer of `Model` works on v2 files unchanged. Two small additive runtime pieces serve v2 only (integrator
  resets, refusal of writes to wire-driven tags). v1 behaviour is unchanged, guarded by the waterway trace golden.
- **Power solve cadence.** The network re-solves whenever a driven quantity changed, which during a frequency
  transient is every step. A 9-bus Newton-Raphson solve is far below a millisecond; a test or bench records the step
  time against `dt`.
- **Step order** follows today's `Model::step`: latch writes, solve power flow, evaluate algebraic blocks, integrate
  continuous states, update discrete blocks, evaluate, publish.

### Tags and writes

- Power blocks publish the full bennu power tag vocabulary automatically, exactly as `power: {tags: pypower}` does
  today, so stock RTU configs written against the pypower provider keep working. Output blocks add signal tags.
- An **unwired** power port keeps its bennu writable tag: an RTU trips a breaker by writing `branch-<c>_<f>-<t>.active`,
  as stock configs do today.
- A **wired** power port is driven by its wire. Its bennu tag is still published but is read-only: a write to it is
  refused with an error naming the wire. Nothing silently overrides a wire.

### Islands

- v2 models run with `islands: deenergize`.
- The single system frequency belongs to the reference island. Generators and loads in any other island leave the swing
  equation: their inertia, mechanical power and demand drop out, and their buses read 0 V. Opening a generator's step-up
  transformer breaker is therefore a loss of that unit's generation and inertia.
- The reference island is the most-loaded island that has an in-service generator (sum of bus PD; ties go to the island
  with the most in-service generation capacity, then the lowest bus index). If the REF bus is in it, the REF bus stays
  the reference; otherwise the island's first PV bus is promoted. When the slack is islanded (ieee9: its step-up
  branch opens) the old slack's island is de-energized and its unit counts as lost generation and inertia, while the
  loaded grid stays up and the frequency follows the new reference island. `islands: fail` is unchanged.
- Ceiling: one frequency for the whole model; a separated island with its own generation is de-energized, not run as a
  second frequency. A follow-up bead covers per-island frequency if wanted.

### Block library for this work

Signal and control:

- Constant, Input (RTU-writable tag), Output (published tag), Gain, Sum, Product, Expression (escape hatch: an
  expression in the existing language)
- Saturation, Deadband, Rate limiter
- Integrator (limits, reset), First-order lag, Lead-lag, PID (with anti-windup)
- Switch, relational compare, And / Or / Not
- 1-D lookup table, Unit delay / zero-order hold

Power (they lower to the network case; tag names stay bennu's):

- Bus, Line, Transformer (tap ratio, phase shift), Breaker (on a line or transformer; its `closed` input is wired, often
  from an Input so RTUs can trip it), Generator (P setpoint in; P, Q out), Load (P, Q in or fixed)
- The 9-bus case can be imported from MATPOWER `case9.m` into blocks (ferrofire already parses `.m` and `.py` cases),
  so nobody has to type in 9 buses by hand.

Frequency (level 2):

- **System frequency**: one aggregate swing equation. Total inertia comes from the generators' H and ratings;
  accelerating power is total mechanical power (from governors) minus total electrical demand (load plus losses from the
  power-flow solve), with a load-damping term. Output: frequency in Hz and deviation.
- **Governor**: droop R, turbine/governor time constant, power limits; input is the frequency deviation and a setpoint,
  output drives the generator's P.
- **AGC**: integral of area control error, split to generators by participation factors, adding to governor setpoints;
  brings frequency back to nominal.

Defaults for `case9` (it carries no dynamic data): inertia from the WSCC 9-bus dynamic data (Anderson and Fouad),
H = 23.64, 6.40 and 3.01 s on a 100 MVA base for generators 1, 2 and 3; droop R = 5% on each unit's rating; load
damping D = 1 pu; governor time constant 0.5 s. All are block parameters.

Acceptance rule: after a step change in load with AGC off, frequency settles within 30 s (simulated) to within 2% of
the droop-predicted deviation; with AGC on it returns to within 0.01 Hz of nominal within 120 s. Per-unit conventions
and how the slack generator's mismatch maps into the swing equation are left to the builder, within that rule.

Not in this work (follow-up beads): general transfer function, state machines, 2-D lookup, derivative block,
selectors beyond Switch, shunts and other power devices.

### `ferrofire studio`

- `ferrofire studio [--dir DIR] [--listen ADDR]` serves:
  - the editor (static assets embedded in the binary),
  - a JSON API under `/api`,
  - an MCP endpoint over streamable HTTP at `/mcp`,
  - a server-sent event stream that pushes every diagram change to every open canvas.
- `ferrofire studio --mcp-stdio` runs the same MCP tools over stdio for Claude Code and similar clients.
- The server holds open diagrams in memory and saves them as model files inside `--dir` only; paths outside it are
  refused.
- Operations, identical in the API and MCP: list block types (with port and parameter schemas), list / open / create /
  save diagrams, import a MATPOWER or PYPOWER case as power blocks, add / remove block, set parameters, connect /
  disconnect, validate (errors carry block and port ids), simulate (step count and scheduled writes, returns traces of
  chosen tags), explain a tag, bundle (target architecture, returns the executable).
- Concurrency: last write wins; every change is broadcast, so a person and an agent see each other's edits.
- Security: listens on `127.0.0.1` by default with no auth. A non-loopback `--listen` requires `--token`, checked on
  every API, MCP and event request. All input is validated by the core.

### Editor

- TypeScript, React and React Flow (xyflow), built with Vite, in `studio/web/`.
- Palette of block types (from the API), canvas with drag-to-wire, a parameter inspector, validation errors shown on
  the offending blocks and ports, a run panel that simulates through the API and plots traces, and a Bundle action.
- It holds no semantics of its own: types, ports, parameters and errors all come from the API.
- `make check` must pass without Node: building the Rust crate without the built editor assets still works (the
  studio then serves the API, MCP and a notice instead of the editor).

### `ferrofire bundle`

- `ferrofire bundle MODEL.yaml --target {x86_64,aarch64} [--base FERROFIRE_BINARY] -o OUT` writes a copy of a
  ferrofire binary with a payload appended: the model and every file it references (power case files), followed by a
  trailer (magic, length, SHA-256). The base is the running binary when it matches the target, else `--base`
  (a release build for the other architecture). Bundling never compiles.
- At startup ferrofire checks its own executable for the trailer. When one is present and valid, it behaves as
  `ferrofire run` on the embedded model; the usual `run` flags (endpoints, publish settings) still apply. A bad
  checksum is a hard error.
- The base is the full ferrofire binary, studio included: one file, and the size is accepted. A `make` target builds
  release binaries for both architectures: x86_64 in the `ff-rust` container, aarch64 natively on the Lima arm64 phēnix
  rig (or an arm64 `ff-rust` container).
- Through the API and MCP, `bundle` writes `DIR/bundles/<model>-<arch>` and returns its path and a download URL under
  `/api/bundles/`.
- The bundled file drops in wherever the provider binary goes today; tags and datagram v1 are unchanged.

### Proof of done

1. Every existing test passes unchanged, waterway and pump-station trace equality included.
2. `models/ieee9.yaml` (v2), built in the editor (or by an agent over MCP) from blocks: with breakers closed and
   governors at setpoint, bus voltage magnitudes and angles match MATPOWER `case9` within 1e-4 pu / 1e-3 degrees.
3. Step a load or trip a generator in simulation: frequency dips, settles at the droop-predicted deviation with AGC
   off, and returns to nominal with AGC on. Covered by tests.
4. An agent, using only the MCP tools, builds a small diagram, validates it, simulates it and bundles it.
5. A bundled aarch64 provider runs `ieee9.yaml` on the Lima phēnix rig behind `ferrofire field-device` RTUs, with a
   FEP gateway polling those RTUs and re-serving their points over DNP3. A DNP3 master operates a breaker through the
   FEP; the command reaches the provider via the RTU, and the frequency and flows read back through the RTU and FEP
   change as in simulation. One RTU also runs as stock bennu, to show the provider wire is unchanged.
6. New Rust code passes `make check` and `make mutate`.

### Suggested phasing (for the plan)

1. v2 format, compile to flat dataflow, signal and control blocks; v1 untouched.
2. Power blocks lowering to one network case; MATPOWER/PYPOWER import to blocks.
3. System frequency, governor, AGC.
4. `ferrofire bundle` and self-detection at startup.
5. `ferrofire studio`: core edit operations, JSON API, MCP (HTTP and stdio), event stream.
6. Web editor.
7. 9-bus proof and the range run.

## Calls made without the user (check these)

- The editor layout is stored in the model file, not a side file.
- v2 stays YAML; the API and MCP carry the same schema as JSON.
- Studio is loopback with no auth by default; a token is required for any other listen address.
- Concurrent edits are last write wins, broadcast live; no merge.
- Importing a v1 model into the editor (drawing waterway as blocks) is not in this work; v1 models run unchanged.
- The bennu power tag names are kept for power blocks.
- The Rust build and gates do not need Node; the editor assets are optional at build time.
- Block library limited to what the 9-bus model and its control need.
- Power blocks auto-publish the full bennu power tag set; unwired ports stay RTU-writable; wired ports are read-only
  and a write to one is refused.
- Islanding: de-energize; one frequency for the slack's island; units cut off by a breaker count as lost generation
  and inertia.
- v2 lowers onto the existing engine in a child module of `model`; v1 behaviour unchanged, guarded by the trace golden.
- Bundle base is the full binary (studio included); aarch64 base built on the Lima arm64 rig; API/MCP bundles land in
  `DIR/bundles/`.
- Frequency defaults (H from WSCC data, R 5%, D 1 pu, governor 0.5 s) and the settling tolerances above.

## Left to the builder

- Crate choices: HTTP server (axum is the obvious fit on tokio) and MCP (`rmcp`, the Rust MCP SDK, if its licence and
  advisories pass `deny.toml`; else a small hand-written JSON-RPC layer). Check current versions and status at plan
  time.
- Internal structure of the compile step, the exact v2 YAML key names, and block port names.
- How the built editor assets get embedded, and which plotting library the run panel uses.
- Frequency-model constants and per-unit conventions, within the settling rule above.
- Test layout, within the quality gates.
