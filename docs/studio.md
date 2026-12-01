# ferrofire studio

`ferrofire studio` serves a directory of block-diagram models (version 2 YAML, one `<name>.yaml` each) to a canvas and
to AI agents. It has three faces over one in-process workspace, so they cannot disagree:

- a JSON web API,
- a live event stream (server-sent events),
- an MCP server (streamable HTTP at `/mcp`, or over stdio).

The browser editor is built from `studio/web` (`make web`, Node on the host) and embedded in the binary by the next
`cargo build`. A binary built without it serves a short notice at `GET /` instead.

A diagram can also be run live: the model steps in real time on the server and its values stream over the same event
channel (see "Live run").

## Start it

```sh
ferrofire studio --dir models/            # http://127.0.0.1:7654, no auth
ferrofire studio --dir models/ --listen 0.0.0.0:7654 --token "$TOKEN"
ferrofire studio --dir models/ --mcp-stdio  # MCP on stdin/stdout, no HTTP listener
```

| Flag | Meaning |
|---|---|
| `--dir DIR` | where the diagrams live (default `.`); bundles go to `DIR/bundles/` |
| `--listen ADDR` | default `127.0.0.1:7654`; anything but a loopback address needs `--token` |
| `--token T` | required as `Authorization: Bearer T` on every API, MCP and event request (`?token=T` also works on `/api/events`, for `EventSource`) |
| `--base-x86-64 PATH`, `--base-aarch64 PATH` | the ferrofire executable to bundle into for that architecture; the running executable fills its own slot |
| `--mcp-stdio` | serve MCP on stdin/stdout instead of HTTP |

Diagram names match `^[a-z0-9][a-z0-9_-]{0,63}$`. Nothing is read or written outside `DIR`. Every accepted change is
written at once (temp file, then rename) and gets the next revision (1, 2, 3, ...); there is no save step.

## JSON API

Bodies and replies are JSON. Errors are `{"error": "..."}`; a revision conflict also carries `current`. POST, PUT and
DELETE need `Content-Type: application/json`.

| Method and path | Body | Returns |
|---|---|---|
| `GET /api/blocks` | | the block registry: type, `group` (`signal`, `control`, `power`, `frequency`, `water`, `hardware`), one-sentence `doc`, ports, params, and for `bus` a drawing hint `shape: "bar"` (absent on every other block) |
| `GET /api/diagrams` | | `[{name, rev, blocks}]` |
| `POST /api/diagrams` | `{name, diagram?}` | `{rev}` |
| `GET /api/diagrams/{name}` | | `{diagram, rev, ports}`; `ports` maps each block id to its ports (variadic inputs expanded) as `{name, dir, kind, optional}` (`kind` is `Signal`, `Electrical` or `Fluid`) |
| `PUT /api/diagrams/{name}` | `{diagram, base_rev?}` | `{rev}` |
| `DELETE /api/diagrams/{name}` | | `{}` |
| `POST /api/diagrams/{name}/ops` | `{ops, base_rev?}` | `{rev}` |
| `POST /api/diagrams/{name}/validate` | | `{issues}` |
| `POST /api/diagrams/{name}/simulate` | `{seconds, writes?, tags?}` | `{t, series, refused}`; 422 `{issues}` if it does not load, 400 for a bad request |
| `GET /api/diagrams/{name}/tags` | | `{tags: [{tag, kind, writable, min, max, refused}]}` in publish order, then the model's `input` tags (`kind` is `analog` or `binary`, infinite limits are `null`, `refused` says why a tag is not writable); 422 `{issues}` if the diagram does not load |
| `GET /api/diagrams/{name}/explain?tag=` | | `{text}` |
| `POST /api/diagrams/{name}/bundle` | `{arch}` (`x86_64` or `aarch64`) | `{path, url}` |
| `POST /api/import` | `{name, format, text}` (`py` or `m`) | `{rev, warnings}` |
| `GET /api/bundles/{file}` | | the executable |
| `POST /api/diagrams/{name}/run` | `{publish_ms?, hardware?}` | `{tags}`: starts a live run (see below; `hardware: true` drives the diagram's hardware blocks, see "Hardware mode"); 409 if it already runs or four are going, 422 `{error, issues}` if it does not load |
| `POST /api/diagrams/{name}/run/writes` | `{writes: [{tag, value}]}` | `{refused: [{tag, reason}]}`; 404 if not running |
| `POST /api/diagrams/{name}/run/disarm` | | `{}`: writes every hardware output its `safe` value and stops writing, the run goes on; 404 if not running |
| `POST /api/diagrams/{name}/hardware/check` | | `{devices: [{block, endpoint, ok, error?, outputs: [{port, safe}], watchdog, inputs: [{port, value}]}]}`: connects to each hardware block's device and polls it once; writes nothing |
| `GET /api/diagrams/{name}/run` | | the latest run event; 404 if not running |
| `DELETE /api/diagrams/{name}/run` | | `{}`; 404 if not running |
| `GET /api/runs` | | `[name]` of the diagrams that are running |
| `GET /api/events` | | server-sent events |
| `GET /`, `GET /assets/{file}` | | the editor (or a short notice when none is embedded); no token needed, Host and Origin still checked. Any other GET outside `/api` and `/mcp` also serves the editor page |

Status codes: 400 bad name, body or op; 401 missing or wrong token; 403 foreign Host or Origin; 404 no such diagram;
409 exists, or stale `base_rev`; 415 not JSON; 422 the diagram does not load, or an `arrange` the layout cannot do.

### Edit operations

`ops` is a list of objects with an `op` field, applied in order and atomically (all or none):

`add_block {id, type, params?, at?}`, `remove_block {id}` (also drops its wires), `set_params {id, params}` (`null`
removes a param), `move {id, at: [x, y]}`, `connect {from: "block.port", to: "block.port"}`,
`disconnect {from, to}`, `set_model {dt?, substeps?, params?: [[name, value]], publish?: [tag]}`,
`arrange {layout, ids?, direction?, coords?}` (below).

Ops check structure only (known type, wire ends that exist, direction and kind that fit, one driver per input), so a
half-built diagram is editable; `validate` checks that it loads. Without `base_rev` the last write wins; with a stale
`base_rev` the edit is refused with 409 and the current revision (over MCP the tool error is the same JSON,
`{"error": "...", "current": N}`). An edit is computed on a snapshot taken under the workspace lock and committed
under it again, so a slow `arrange` never blocks other calls; if the diagram changed in between, the edit is
refused with the same 409 when `base_rev` was given; without `base_rev` it is redone on the new snapshot (up to 5
times), so last-write-wins holds. A file that does not parse on disk refuses every edit and `replace` until it is
fixed or removed.

`set_params` on a variadic block (`sum`, `product`, `and`, `or`, `expression`) whose ports shrink (fewer `signs`,
a smaller `n`) also removes the wires to the ports that are gone. `set_model` takes `substeps` from 1 to 10000.
Deleting a diagram whose file is already gone succeeds. A diagram whose file on disk was changed by hand is picked
up before an edit; one that does not parse refuses every edit and replace (400, naming the parse error) until the file
is fixed or removed, so an edit never saves over the user's hand edit. Changes on disk are noticed by mtime and size.

### Arrange

`arrange {layout, ids?, direction?, coords?}` lays blocks out automatically and rewrites their `at`, once, in the
edit's single revision; nothing re-lays out later. `layout` is `one_line`, `layered`, `flow`, `geographic`,
`subsystem` or `force`. `layered` puts inputs left and outputs right (`direction` `lr`, the default) or top to bottom
(`tb`); separate pieces of the diagram sit side by side, left to right in block order. `ids` arranges only those
blocks, which keep their old top-left corner, and the rest stay put (an arranged block is pushed clear of them).
Sizes: a block is 160 x 64, a `bus` a bar 24 high and `max(160, 120 * wires on bus.t)` wide, the grid 20, gaps 80
between columns and 60 between rows. The layout does not need a valid diagram: wires that do not resolve are ignored.
It is deterministic.
`flow` is `layered` over the fluid graph (each link's `a` upstream of its `b`), with signal blocks above the block they
drive and below the block they read. `geographic` needs `coords`, a map of block id or bus `number` to `[x, y]`: they are
scaled to fit 4000 x 3000 keeping the aspect ratio (y up), blocks without coordinates sit next to the block they are
wired to, and the rest go in a column to the right; a non-finite coordinate or no match is a 422. `subsystem` lays grid
(`power`, `frequency`), plant (`water`) and controls (everything else) out as `one_line`, `flow` and `layered`, left to
right, 200 apart. `force` is Fruchterman-Reingold from the current positions and refuses more than 2000 blocks.

`one_line` draws power diagrams: one row per voltage level (`base_kv`, high first) and distance from the generator
buses (the slack, else the lowest `number`, when an island has none). Generators sit above their bar, loads below,
lines and transformers at the midpoint of their buses in the band under the upper one, a breaker 20 to the right of
the line its `on` names. Rows are 396 apart and, unlike the other layouts, their y values are not snapped to the grid.
Blocks that are not part of the network go to the right, laid out as `layered` (`direction` does not apply).

The reply is `{rev, moved}`: `moved` lists `{id, from, to}` for each block that changed (`from` is `null` for a block
that had no position), and is present only when an arrange ran. Replaying `moved` as `move` ops with the arrange's
`rev` as `base_rev` undoes it.

Errors (422 over HTTP, a tool error over MCP; the message is in `error`): `unknown block `zz` in ids`, `coords only
apply to the geographic layout`, `unknown layout `x` (use one_line, layered, flow, geographic, subsystem, force)`.
A malformed field (`"direction": "up"`) is a 400 as for any op. A stale `base_rev` is the usual 409.

### Events

`GET /api/events` sends `change`, `deleted` and `error` events, each with the `Event` JSON as data (`name`, `rev`,
`kind`, `diagram`, `ports`, `error`), and `resync` (no data) when a slow reader fell behind and should reload everything.

### Live run

A live run compiles the diagram as it is when started and steps it on its own thread at its `dt` of wall clock (1.0x,
no pause), until it is stopped, its diagram is deleted, or the server exits. Closing the browser does not stop it.
There is one run per diagram and at most four at a time. Editing the diagram during a run does not change the run.

While a run goes, `/api/events` also sends `run` events, every `publish_ms` (default 100, clamped to 50..=1000, and
rounded to a whole number of steps). The data is a `RunEvent`: `name`, `rev` (the revision the run started from), `t`
(simulated seconds), `step_ms` (the longest step since the last event), `overruns` (steps so far that finished after
their deadline plus `dt`), `values` (every listed tag, binary as 0 or 1), `ports` (every block output port keyed
`block.port`; an `input` block's port holds its tag's value), `hardware` (`off`, `armed` or `disarmed`, see "Hardware mode") and `stopped`. The final event of a run has `stopped` set
to `stopped`, `deleted` or `error: ...` (a panic, or a value that is not finite). `resync` is sent to a reader that
fell behind, as for diagram events.

Writes are checked one by one, by the tag's kind, writability and limits (`tags` lists them, and `start` returns the
same list). An accepted write is applied before the next step. A refused one comes back in `refused` with its reason;
the others still apply and the run goes on.

Disk is polled once a second. A file changed by hand, or by another studio process, is reloaded and broadcast. A file
that no longer parses keeps the last good diagram in memory and sends an `error` event; it is never overwritten.

## Editor

Open `http://127.0.0.1:7654/` (with a token: `http://host:7654/?token=TOKEN`). The page reads `?token=` once, keeps it in
`sessionStorage`, removes it from the address bar and sends it as `Authorization: Bearer` on every request (as `?token=`
on the event stream). The page and its files need no token; the data does.

It has one screen, in two states:

- **Editor.** A palette of every block type (grouped, searchable, drag or click to add), the canvas, and an inspector for
  the selected block (parameters, ports, and Explain for its tags). Every canvas action is one `ops` request carrying
  `base_rev`. An edit made elsewhere (an agent over MCP, a file changed by hand) appears on the canvas with an "Edited
  elsewhere" toast; a stale edit of your own is answered with "changed elsewhere, reloaded". The Arrange menu runs the
  `arrange` op (with two or more blocks picked it arranges only those), fits the view and leaves an "Arranged N blocks.
  Undo" toast for 30 seconds; Undo replays `moved` with the arrange's `rev` as `base_rev`, and says "Can't undo: the
  diagram changed since it was arranged" if anything was edited meanwhile. A `bus` is drawn as a bar, and Show
  subsystems draws one labelled box per block group from the current positions (a view; nothing is stored). Validate shows the issues
  as a pill and a red outline on the block. Simulate opens a drawer: seconds, timed writes and tags in, plots out, with
  any refused writes listed. Bundle builds the executable for an architecture and downloads it; Import reads a Python or
  MATLAB case.
- **Live run.** Run live starts a run (see "Live run"). The inspector becomes a list of switches and number inputs, one
  per writable tag, plus an event log of writes and refusals. Blocks show their output values, and rolling plots fill
  the drawer. Reloading the page, or opening it from another browser, finds the run still going, with Stop.

The ◐ button switches between light and dark. The page follows `prefers-color-scheme` until you press it; after that the
choice is kept in `localStorage` (`ff-theme`).

The editor holds no block semantics: types, groups, ports, parameters, tags and issues all come from the API.
`make web-e2e` drives it in Chrome against a studio in a container, one spec per UI path in `studio/web/e2e/`: building a
diagram, an agent edit arriving, issues, import, simulate with timed writes, bundle, palette search, inspector edits, the
Arrange layouts, the theme attribute, axe and keyboard checks on every main view, dark mode, tripping a breaker live on
`ieee9`, live writes, reattaching after a reload, a refused write, arming Hardware mode against a fake LabJack T4 started
inside the container, Disarm, and a reload disarming.
`make web-e2e` is outside `make check` (it needs Node and Chrome on the host). `make gallery` starts the same studio and
writes 2x screenshots (3200x2000) of the six main views, in dark and light, with element crops of the canvas, inspector,
run panel and plots, to `target/gallery/` (`<n>-<view>-<theme>.png`, crops `<n>b-...`); it works on the container's
scratch copies, so `models/` is untouched. `make gallery` and `make web-e2e` share the
container `ff-e2e` and port 17654, so they cannot run together.

## Power ports and islands

Ports added with islands (all read-only outputs):

| Block | Port | Meaning |
|---|---|---|
| generator | `island` | its island number: 0 off or dead, 1 the reference island, 2 and up the other energized islands |
| generator | `dw`, `hz` | speed deviation (pu) and frequency of its island, from the `system_frequency` block; 0 with no such block |
| line, transformer, breaker | `sync_angle` | degrees, wrapped to (-180, 180]: bus angle at the `a` end minus the `b` end while the branch is open between two different energized islands, else 0 |
| line, transformer, breaker | `sync_slip_hz` | frequency of the `a` island minus the `b` island under the same condition, else 0 (0 with no `system_frequency`) |
| line, transformer, breaker | `close_angle` | the `sync_angle` the branch had when it was last closed; 0 until then |

A breaker's ports are those of the branch it names.

The island rules (tested against a brute-force reimplementation and PYPOWER per island in `tests/verify_islands.rs`):

1. An island is a set of in-service buses joined by closed (in-service) branches; type-4 buses are out of the network.
2. An island holds a unit when it has an in-service generator on a reference or PV bus. Every island with a unit stays
   energized and is solved on its own; the rest are dead.
3. Dead-bus convention: a bus in a dead island, or out of the network, reads `VM = VA = 0`; every branch with a dead end,
   or open, reads zero flow; a generator on a dead bus reads zero `PG` and `QG`.
4. Island 1 is the reference island. When a grid splits it is the most loaded island (sum of bus load, summed in bus
   order), ties by the in-service `pmax` sum, then the lowest bus row. While it stays split and that island keeps a unit it
   stays island 1 even if load moves to the other, so the system frequency never jumps between islands. The other
   energized islands are numbered 2 and up by their lowest bus row. An unsplit grid is island 1 and publishes what it
   always did.
5. The reference bus of an island is its slack if that has an in-service unit, else the bus of its largest in-service unit
   (by `pmax`, ties the lowest bus, then the lowest generator row). Its angle is the one in the case data.
6. Each unit carries a speed and a phase angle state; units in one island share a speed. A unit that is out of service
   follows the speed and angle of the island its bus is in, so it rejoins without a step.
7. Per-island angle offset: the published bus angles of an island other than 1 move by that island's angle minus island 1's.
   That offset is accumulated phase, not wrapped, so while split those `bus-N.angle` values keep growing (about 360
   degrees per Hz of slip per second) and only `sync_angle` is wrapped to (-180, 180].
8. When two islands join, the units' speeds and angles are pulled together with time constant `max(0.1, 2 * dt)` seconds,
   so the merged frequency settles to the inertia-weighted mean instead of jumping: after 5 time constants about 0.7 % of
   the gap is left, after 11 it is below 1e-6 pu for a gap of 0.0166 pu (1 Hz).

The `system_frequency` block's own outputs and AGC report island 1; each governor follows the island of the unit it drives. Not modelled: swing between machines
inside one island, and the shock of closing out of phase (`close_angle` only records it). Design:
`docs/superpowers/specs/2026-11-27-islands-design.md`.

Writes to a generator's `mw`: the slack unit's `mw` (the first unit on a slack bus, `generator-1_bus-N.mw`) is
read-only in every model, and a write is refused with "slack generator, its output is the power-flow balance". The
refusal is fixed at load and never depends on run time: a unit that is only an island's reference while split keeps a
writable `mw`, a write to it is acknowledged, and the solver then overrides it with the island's balance. A wired `p_set` refuses the write as before.

The machine equations are RK4 (measured order 3.86 on a damped oscillator, `tests/verify_dynamics.rs`), but the network is
solved once per step and the `toward` states (rate limits) are held at their start-of-step value inside the RK stages, so
the coupling to the power flow is first order in `dt`. Measured on `models/ieee9.yaml` with unit 3 tripped at 1 s and
run to 20 s against a run at dt 0.003125: the largest frequency error on a 0.1 s grid is 3.93e-4 Hz at dt 0.1, 1.90e-4
at 0.05, 8.85e-5 at 0.025 and 3.79e-5 at 0.0125 (fitted order 1.12); the nadir (59.439 Hz) is off by 3.81e-4 Hz at dt 0.1 (the test pins both below 4.33e-4 Hz). First order is the measured end-to-end order of the whole run, which also includes the zero-order-hold and the time-constant blocks; the rate-limit part is isolated by the separate `toward` test.

## Water blocks

The `water` palette group lowers onto the same engine as the signal blocks: nothing in the model language is new. A
**fluid** terminal wires only to another fluid terminal, and one end must be a node (`tank`, `reservoir`), the other a
link (every other water block). Each link terminal `a`, `b` reaches exactly one node; a node's `w` takes any number of
links; a link whose two ends reach the same node is refused. Units are m, m², m³/s, s and MW.

Heads: a tank's head is `elev + level`, a reservoir's is its `head`. `dh = ha - hb`; positive flow runs `a` to `b`.
`sq(x)` is `sign(x) * sqrt(|x|)` with a linear segment, `x / 0.1`, below 0.01 m, so explicit integration does not
chatter at equal levels. `sqp(x)` is the one-way form: 0 for `x <= 0`, else the smaller of `sqrt(x)` and `x / 0.1`. A
link never draws from a dry tank (`level > 0` on its source end), so a tank stops at level 0 with zero flow.

| Block | Ports | Params (default) | Behaviour |
|---|---|---|---|
| `tank` | fluid `w`; in `inflow` (optional); out `level`, `head`, `full` | `area`, `depth`, `init` (required), `elev` (0) | `level' = (inflow + flows in - flows out) / area`, kept in `[0, depth]`; `full = level >= depth - 0.01` |
| `reservoir` | fluid `w`; in `head` (optional); out `head` | `head` (required unless the input is wired) | fixed head, never changed by flows |
| `valve` | fluid `a`, `b`; in `cmd` (0-1), `powered` (optional); out `position`, `flow` | `cv` (required), `stroke_s` (60), `init` (0) | `position` follows `clamp(cmd, 0, 1)` at `1/stroke_s` while powered; `flow = cv * position * sq(dh)` |
| `spillway_gate` | fluid `a`, `b`; in `cmd` (0-1), `powered`; out `opening`, `flow` | `width`, `max_open`, `crest` (required), `cd` (0.61), `stroke_s` (300), `init` (0, metres) | `opening` follows `cmd * max_open` at `max_open/stroke_s`; `flow = cd * width * opening * sqrt(2g) * sqp(ha - crest - opening / 2)` (head to the centre of the opening, so zero until `ha > crest + opening / 2`; see [water-coefficients](water-coefficients.md)) |
| `weir` | fluid `a`, `b`; out `flow`, `overtopping` | `length`, `crest` (required), `cw` (1.6197 = 0.95 * (2/3) * sqrt(2g/3)) | `flow = cw * length * (ha - crest) * sqp(ha - crest)` ([sources](water-coefficients.md)); `overtopping = flow > 0` |
| `turbine` | fluid `a`, `b`; in `gate` (0-1); out `flow`, `p_mw`, `head` | `q_max`, `h_rated` (required), `eta` (0.9) | `flow = q_max * clamp(gate, 0, 1) * sqp(dh) / sqrt(h_rated)`; `head = max(dh, 0)`; `p_mw = 1000 * 9.81 * flow * head * eta / 1e6` |
| `miter_gate` | fluid `a`, `b`; in `cmd` (binary: open), `powered`; out `position`, `open`, `closed`, `blocked`, `flow` | `cv_open` (required), `stroke_s` (90), `max_head` (0.3), `init` (0) | `position` follows `cmd` at `1/stroke_s`, but a closed gate does not start to open while `|dh| > max_head`; `flow = cv_open * position^2 * sq(dh)`; `open = position >= 0.99`, `closed = position <= 0.01`, `blocked = cmd && closed && |dh| > max_head`. Closing is always allowed. |
| `vessel` | in `open1..openN`, `go` (optional, default true); out `x`, `dir` | `n`, `at` (N positions in `[0, length]`), `length`, `speed` (required), `x0` (0), `dir0` (1) | a 1-D `body`: runs at `speed` while `go`, is held at each `at[i]` until `openI` is set, bounces at 0 and `length` |

An unwired `powered` means always powered; a false one freezes the actuator where it stands. The state ports (`level`,
`position`, `opening`, `x`) can be published with an `output` block of the same tag.

**Stability check.** Each link has a bounded slope `k` of flow against head (valve `cv / 0.1`, miter gate `cv_open /
0.1`, turbine `q_max / sqrt(h_rated * 0.01)`, spillway `cd * width * max_open * sqrt(2g) / 0.1`, weir
`cw * length * max(1.5 * sqrt(max(over, 0.01)), 2 * sqrt(0.01))` with `over = elev + depth - crest` of its upstream tank). A tank needs `dt / substeps * sum(k) / area < 1`
over the links touching it (a weir or spillway only counts on its upstream tank; reservoirs are never checked). A model
below the bound is refused at load, for example `tank chamber needs substeps >= 4 at dt 0.1 (has 1)`; set `substeps`
in the diagram.

**Example.** `models/lock-and-dam.yaml` is the whole plant: a river into an upper pool, a spillway gate, a weir and a
turbine to the lower pool, a lock with two miter gates, two valves and a vessel, and a 3-bus grid where the turbine's
`p_mw` sets a generator on bus 2. Every actuator's `powered` is bus 3's voltage above 0.9, so opening `br23.closed`
freezes the gates and valves. Inputs: `river.inflow`, `fill_valve.cmd`, `empty_valve.cmd`, `upper_gate.cmd`,
`lower_gate.cmd`, `spillway.cmd`, `turbine.gate`, `vessel.go`, `br23.closed`. `make lock-and-dam-bench` runs one hour of
it in a release build and checks the p99 step time stays under 1 ms (a manual gate, not part of `make check`).

## Hardware blocks

The `hardware` palette group lowers onto the model's `hardware:` key (docs/hil.md part 2): each block is one Modbus TCP
device named by the block id, and each point is the symbol `id.point`. A point read from the device (`dir: in`) is an
**output** port of the block, a point written to it (`dir: out`) an **input** port; every block also has output ports `ok`
(1 while the device answers) and `age_ms` (time since the last answer). An input port nobody drives is optional: its point
is left out of the device, so the device keeps whatever it holds. Nothing opens a socket in `simulate`, `check`, `explain`
or an MCP run: the diagram only drives hardware when `ferrofire run` is started with it (or a studio run armed in Hardware
mode), and until then every `in` port reads its `initial`. Two blocks on one endpoint and unit id are refused (compared as written, with case and `localhost` folded to 127.0.0.1; a
host name and its IP address are not seen as one device), as are two points with one name in a block.

| Block | Ports | Params (default) |
|---|---|---|
| `modbus_device` | out `ok`, `age_ms`, and one port per point | `endpoint` (required, `host:port`, `tcp://` allowed), `unit_id` (1), `period_ms` (20), `watchdog` (0; 1 rewrites every output at least every 250 ms), `points` (required) |
| `labjack_t4` | out `ok`, `age_ms`, `ain0`..`ain3`; in `dac0`, `dac1`; `fio4`..`fio7` out by default, in when `fioN_dir: out` | `endpoint` (required), `unit_id` (1), `period_ms` (20), `fio4_dir`..`fio7_dir` (`in`) |
| `arduino_modbus` | out `ok`, `age_ms`, `a0`..`a3` (volts), `d2`..`d5`; in `dac0` (volts), `d6`..`d9` | `endpoint` (required), `period_ms` (20); unit id 1, watchdog always on |

A `points` entry is `{name, address, table, type, order, dir, initial, safe}`: `name` (a lowercase id, not `ok` or `age_ms`) and
`address` are required; `table` is `coil`, `discrete`, `holding` (default) or `input`; `type` is `bit` (default on a coil or
discrete input), `u16` (default otherwise), `i16`, `u32`, `i32` or `f32`; `order` is `big` (default, high word first) or
`little`; `dir` is `in` (default) or `out`; `initial` is what an `in` point reads until the first answer, `safe` what an `out`
point is set to on a clean stop and on Disarm, and only a wired `out` point is ever written, so an `out` point nothing drives keeps
whatever the device holds and gets no `safe`. Both default to 0 and must fit the type (a `u16` takes 0 to 65535, an `f32` must be
finite). Unit id 0 is accepted, but a device may not answer it. The presets fix the maps: the T4's AIN0..3 are float32 at 0,
2, 4, 6, DAC0 and DAC1 float32 at 1000 and 1002, FIO4..7 uint16 at 2004..2007; the UNO Q's A0..A3 are float32 input registers
at 0, 2, 4, 6, DAC0 a float32 holding register at 1000, D2..D5 discrete inputs at 2002..2005 and D6..D9 coils at 2006..2009.

### Hardware mode

Only a studio page that was walked through the arm steps drives hardware. `POST .../run` with `hardware: true` opens the
diagram's devices and writes their outputs; the default is `false`, and no MCP tool takes the flag or arms (a run
started with `run_start` never opens a socket to a device). A run of a diagram with no hardware block stays `off`
whatever was asked.

The editor shows a **Hardware mode** button for a diagram that has a hardware block, off on every page load and again
whenever a run ends. Turning it on opens four steps: a warning; the devices (block, endpoint, the outputs and their `safe`
values, watchdog); the result of `hardware/check` (what each device answered, or why it did not); a confirm, which stays
disabled until the check has come back. Cancel leaves the mode off. With it on, Run live starts an armed run and a red
**HARDWARE LIVE** banner with a **Disarm** button stays up. Disarm (`POST .../run/disarm`) writes every output its `safe`
value, waits until they are written (30 s at most; a device that is down gets them when it is back) and stops writing, but
the run keeps reading, and the banner becomes a "disarmed" note (`hardware: "disarmed"`). While a device is down the status is
`"disarming"` instead (the banner says so) and turns `disarmed` once every device has them. The first attempt stalls the run's
tick by up to the device timeout x (outputs + 2) per device. Stopping the run also writes the
`safe` values. The page's live connection (`/api/events`) closing, a reload or a closed tab, disarms every armed run, whichever page armed it (a second tab closing disarms the first tab's run too; the banner then shows
the truth). A run armed over the raw API with no event stream open is not protected by this: disarm it with `run/disarm`. SIGINT or SIGTERM to `ferrofire studio` stops every run first, so each device gets its `safe` values
before the process exits; a SIGKILL or a crash cannot, and a device without a watchdog then keeps its last outputs. The
`hardware/check` opens its own connection to each device, even while a run is armed on it; a device that allows one
connection only may refuse the check or drop the run, so check before arming.

**Example.** `models/hil-loopback.yaml` wires DAC0 to A2 and D6 to D2 on an `arduino_modbus` block (jumper the pins on the board). On the UNO Q, `arduino_modbus` `a0` and `a1` always read 0: those pins are the DAC outputs and are not sampled.

## Expressions

Model expressions (outputs, `ode`, `drive`, block formulas) are evaluated in `f64` with Rust's rules, and none of them
raises an error at run time. The corners, each pinned by `tests/verify_engine.rs`:

- `max(NaN, 1)` and `min(NaN, 1)` are `1`: a NaN argument loses to a number.
- `clamp(x, lo, hi)` is `min(max(x, lo), hi)`: `clamp(NaN, 0, 1)` is `0`, and with `lo > hi` the upper bound wins, so `clamp(1, 2, 0)` is `0`.
- `%` takes the sign of the left operand: `-7 % 3` is `-1`, `7 % -3` is `1`; `5 % 0` is NaN.
- `^` and `pow` of a negative base with a fractional exponent are NaN: `(-8)^(1/3)` is NaN, as are `sqrt(-1)` and `ln(-1)`; `ln(0)` is `-inf`.
- Overflow and division by zero give infinities, not errors: `exp(1000)` is `inf`, `1 / 0` is `inf`, `0 / 0` is NaN.
- NaN `==` anything is `0` and `!=` is `1`; `sign(NaN)` and `step(NaN)` are `0`; `!NaN` is `0`; `NaN ? a : b` is `a` (any value other than `0` is true).
- A NaN or infinity in a published output goes to the wire as Rust prints it (see `datagram-v1.md`).

## MCP

Tools (each returns its JSON result as text; a failure is a tool error, `isError: true`, with the API's message):

`list_block_types`, `list_diagrams`, `list_tags {name}`, `get_diagram {name}`, `create_diagram {name, diagram?}`,
`edit_diagram {name, ops, base_rev?}`, `arrange_diagram {name, layout, ids?, direction?, coords?, base_rev?}`,
`replace_diagram {name, diagram, base_rev?}`, `delete_diagram {name}`,
`validate {name}`, `simulate {name, seconds, writes?, tags?}`, `explain {name, tag}`,
`import_case {name, format, text}`, `bundle {name, arch}`, `run_start {name, publish_ms?}`,
`run_write {name, writes: [{tag, value}]}`, `run_stop {name}`, `run_status {name}`.
`get_diagram` returns the same `ports` map as the HTTP route. `edit_diagram` and `arrange_diagram` return `{rev}`, plus
`moved` when an arrange ran (see Arrange above); `arrange_diagram` is the `arrange` op alone, for discoverability.

The server's instructions tell an agent the workflow: list the block types, create, edit with ops, validate, simulate,
bundle. Block ids and port names come from `list_block_types`. They also say that published tags come from `output`
blocks (or `set_model` `publish`), that writes (`run_write`, a simulation's `writes`) target `input` blocks' tags, and
that `bundle` works for the host architecture only unless the server was started with `--base-x86-64` or
`--base-aarch64`. A revision conflict is a tool error whose text is `{"error": ..., "current": N}`.

### Claude Code

```sh
claude mcp add --transport http ferrofire http://127.0.0.1:7654/mcp
# with a token:
claude mcp add --transport http ferrofire http://host:7654/mcp --header "Authorization: Bearer $TOKEN"
# stdio: Claude Code starts its own studio process
claude mcp add ferrofire -- ferrofire studio --mcp-stdio --dir /path/to/models
```

**For a live canvas, use the HTTP endpoint** of the running studio: the agent and the person then edit the same
in-memory diagrams and every change is broadcast at once. A stdio server is a separate process; it reaches open canvases
only through the disk poll, about a second late. In stdio mode stdout carries only JSON-RPC; logs go to stderr.

The HTTP endpoint is stateless (one JSON reply per POST, no session id).

## Security

- Default listen is `127.0.0.1:7654`, no auth. A non-loopback `--listen` refuses to start without `--token`.
- Every request, `/mcp` included, passes the Host check (a loopback name, or the configured listen address), the Origin
  check (when present, it must equal the Host) and, when configured, the token check. This is the DNS-rebinding and
  cross-site protection the MCP spec asks for.
- Writes need `Content-Type: application/json`, which forces a CORS preflight that is never answered.
- Simulation is capped (200,000 steps, 5,000 returned samples) and runs off the request thread.
- The token is compared in constant time (only its length can leak) and `?token=` on `/api/events` is
  percent-decoded. Keep the listener on a trusted network or behind TLS you terminate yourself.
- The `Content-Type` media type is matched case-insensitively (`Application/JSON; charset=utf-8` is fine).
