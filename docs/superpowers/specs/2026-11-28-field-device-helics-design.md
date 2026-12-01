# A field device as a HELICS federate (design, ferrofire-rjf)

Status: design, revision 2. The user approved approach A on 2026-11-29 and then asked for four changes on top of it (below), and
accepted a redesign of the physics side. Items marked "orchestrator's call" are not the user's words and are open to change. Items
marked "unverified" were not found in a source that was read, and the builder proves them with an experiment before relying on them.

## Revision 2 (what changed from the 2026-11-28 design, and why)

The first design made the device a HELICS value federate that published its writes as values. The user asked for a proper HELICS
combination federation, and accepts redesigning `ferrofire run`'s federate to match ("better now than instability in the future").

1. **Combination federates, not values only.** Measurements stay values (the physics publishes, the RTUs subscribe). SCADA commands and
   other device writes leave the RTU as HELICS messages to an endpoint on the physics federate, so HELICS filters (delay, random delay,
   random drop; endpoints only) can model the network between the control center or RTU and the field. `ferrofire run` gains endpoints
   that receive the messages and apply them as checked writes. Changed: the device `<publish>` of values is gone; `ferrofire run` is no
   longer value-only.
2. **HELICS's own JSON config** holds every HELICS-side setting (name, core, broker, period, flags and properties, interfaces, filters).
   Federates are created with the config API. ferrofire adds only a small map from HELICS keys and endpoints to points and tags.
   Changed: the XML elements `<name>`, `<core>`, `<broker>`, `<period>`, `<rt-tolerance>` and the key lists of the first design are gone.
3. **No fixed end time; `rt_lag` and `rt_lead` exposed.** Changed: the loop never ends on a time, and the example configs set
   `rt_lag` and `rt_lead` explicitly.
4. **`pace=latest` is proven by a spike before it is promised.** Changed: the spike is first, and tries more candidates than the
   observer-plus-source-only pair.

Kept: approach A (the device is the federate, in `ferrofire field-device`), reuse of `src/helics`, real time by default, the federate on
its own thread, the Fake federate pattern for unit tests, the stop behaviour, `ACK_HOLD`, and the builder answers in "Settled" where noted.

## Intent and why

`ferrofire run` with a `helics:` section is already a HELICS value federate (docs/helics.md). `ferrofire field-device`, the RTU, is not.
It takes values from a bennu-style provider (UDP multicast datagrams through `<input>`, `src/fd/input.rs`) and sends its writes back to
the provider's ZeroMQ REP through `<output>` (`src/fd/scan.rs`), and it serves SCADA protocols on the wall clock.

The user wants one ferrofire federate (the physics) with, say, ten field devices, each device its own federate, so the pieces talk as
one HELICS federation, in real time, with the network between them modelled by HELICS itself.

## Goals

- A `<helics>` element in the field-device XML makes the device a HELICS combination federate, built into `ferrofire field-device`, using
  `src/helics`.
- The physics values the device needs arrive by subscription and land in the point store like `<input>` datagrams.
- The device's writes (SCADA commands, logic results) go out as messages from an endpoint, directed and read once; a HELICS filter on that
  path changes their timing.
- `ferrofire run` can take the same messages: endpoints defined in its HELICS config, each message applied as a checked write.
- HELICS settings live in HELICS's JSON config for both programs. Real time is the default, with `rt_lag` and `rt_lead` set explicitly.
- No fixed end time. A stop signal ends either program cleanly, including while it waits for a grant.

## Non-goals

- Translators, iterative time, a control-center federate (SCADA reaches the RTU over its protocols as today).
- A device that is also a model. The physics stays in `ferrofire run`.
- Replies: a message is one way. The device does not wait for an ACK from the physics (see "Commands").
- Publishing device values to other federates (the first design had it; with the physics owning state there is no user for it yet; a
  follow-up if a control-center federate needs it).
- Changing how any protocol module reads the store.

## Anti-goals

- No change for a stock device config without `<helics>`, and none for a model without `helics:`; no libhelics needed to build or run them.
- No new unsafe outside `src/helics/ffi.rs`; no new crate dependency.
- No ferrofire XML or YAML for what HELICS already defines (names, timing, interfaces, filters).
- No bridge process.

## Constraints

- Stock bennu configs stay valid; `<helics>` is a ferrofire extension, so `--strict` and unknown-element warnings do not fire for it. A
  build without the `helics` feature fails to load a config with one, with a message saying why.
- HELICS calls come from one thread per federate. The device already has a scan thread, a tokio runtime and one receiver thread per
  `<input>`; the federate gets its own thread.
- A value reaches a receiver at its next grant, a message at the first grant at or after its (filtered) delivery time, so each hop costs
  at least one grant (docs/helics.md, "Time").
- A federation starts only when every federate has joined (`helics_broker -f N`).
- The existing `helics:` YAML section of `ferrofire run` keeps working unchanged: `bench/helics`, `tests/helics.rs` and the Python
  controller pass without edits.
- The device config has no `dt`; its time unit is `<cycle-time>` in milliseconds (default 1000).

## What the code does today

- `ferrofire run` (`src/helics/mod.rs`): `HelicsDef` (serde, `deny_unknown_fields`) is checked against a `Model` into a `Plan`
  (`steps_of` forces `period` to be a multiple of `dt`). `run_federate` is the grant loop over the `Federate` trait (`enter_exec`, `read`,
  `publish`, `request_time`, `finalize`). `collect_writes` judges each updated subscription with the model's `WriteSpec::check` (type,
  min, max) and warns once per subscription; the writes join the engine queue after REP writes, so HELICS wins on the same tick.
  `ffi::Fed` is the libhelics side: `helicsCreateValueFederate` with `period` and the uninterruptible flag, `wait()` polls
  `async_ready` so a stop ends a blocked grant, and an abandoned federate sets `ABANDONED` so `helics::finish()` leaves with `_exit`.
- The REP `WRITE=point:value,...` path (`src/bennu.rs`, `reply`) checks writable, parses the value (`parse_value`), then applies
  `WriteSpec::check`, all-or-nothing, and queues. The engine applies the queue at the next tick (`engine_tick`).
- `ferrofire field-device` (`src/fd`): an external write only queues in the `Store`; `scan::Output::process` sends the queue of the
  points an output owns (`Store::pending(owner)`; points no output lists go to every output) as `WRITE=` text (`scan::item`, `request`)
  and the store takes the value on `ACK=` (then holds it for 2 s, `ACK_HOLD`); on `ERR=` it retries per point and `Store::reject`
  applies the value anyway. `input::apply` publishes datagram values with `Store::publish`, which drops a value a point cannot hold.
- Nothing in `fd` knows HELICS. `bench/helics` and `make helics` run `ferrofire run` and one Python federate.
- The block registry, studio, HTTP and MCP listings and the power coupling are not involved: this is the engine's HELICS link and the
  device's store, not a model block.

## HELICS facts relied on (read 2026-11-29 unless marked)

- Config file keys (<https://docs.helics.org/en/latest/references/configuration_options_reference.html>): `real_time` (default false):
  "uses `rt_lag` and `rt_lead` to match the time grants of a federate to the computer wall clock"; `rt_lag` and `rt_lead` default 0.2
  each, keep simulated time "within this window of wall-clock time"; `rt_tolerance` sets both. `observer`: "produces no data and only has
  inputs/subscriptions"; `source_only`: "only producing data and has no inputs/subscriptions"; `event_triggered`: "must be set" for
  event-driven federates; `uninterruptible`; `period`. Endpoint keys: `name`, `type`, `destination` (alternative `target`: the default
  destination), and a `global` option. Publications: `key`, `type`, `global`, `targets`.
- Targeted endpoints (<https://docs.helics.org/en/latest/user-guide/advanced_topics/targeted_endpoints.html>): targeted endpoints
  "create a dependency link between the sending and receiving endpoints, just like in value exchanges", which lets the core grant time
  more efficiently; default-destination endpoints do not create the link. The page's JSON uses `destinationTarget`. The page does not
  say whether filters apply to targeted endpoints.
- Filters (<https://docs.helics.org/en/latest/user-guide/fundamental_topics/filters.html>): "Messages can be filtered, values cannot."
  Filters act on endpoints, as source filters and destination filters; the examples are delaying or randomly dropping a share of messages.
  That page does not list filter types or JSON keys; those come from the C API header (`helics_filter_type_delay` 1, `random_delay` 2,
  `random_drop` 3 in `helics_enums.h`) and the check below.
- Messages (<https://docs.helics.org/en/latest/user-guide/fundamental_topics/message_federates.html>): "HELICS messages are only readable
  once when collected from an endpoint"; messages are queued, not overwritten; HELICS is "a perfect communication system" until a filter
  says otherwise.
- Timing (<https://docs.helics.org/en/latest/user-guide/fundamental_topics/timing_configuration.html>): an interruptible federate
  requesting `HELICS_TIME_MAXTIME` "may first receive an earlier grant for pending data"; `uninterruptible` "forces the granted time to be
  the requested time"; `period` forces grants at `n*period`. The earlier first-design quotes about real time (running ahead inserts
  delay, lagging forces a grant that can be non-deterministic) come from the same reference and the helics2 Timing page.
- Interface configuration (<https://docs.helics.org/en/latest/user-guide/fundamental_topics/interface_configuration.html>): the sample
  JSON has `name`, `coreType`, `period`, `uninterruptible`, `core_init_string` (broker address and port go there, as
  `--broker_address`), `endpoints`, `publications`, `subscriptions`, `inputs`. There is no separate `broker` key.
- C API (`helics.h`, `helics_enums.h` in `ff-physics:22.04`, HELICS 3.6.1): `helicsCreateCombinationFederateFromConfig(file)`,
  `helicsFederateRegisterInterfaces(fed, file)` ("JSON, or TOML"), `helicsFederateGetEndpointByIndex` / `InputByIndex` /
  `PublicationByIndex` and the matching counts, `helicsEndpointSendBytes` (default destination) and `SendBytesTo`,
  `helicsEndpointGetMessage`, `helicsFederateGetTimeProperty`. Flags: `helics_flag_observer` 0, `uninterruptible` 1, `source_only` 4,
  `realtime` 16, `event_triggered` 81; properties: `time_period` 140, `rt_lag` 143, `rt_lead` 144, `rt_tolerance` 145. There is no flag
  for "send and receive without regulating time".
- Checked in session (HELICS 3.6.1 wheel in `ff-physics:22.04`, scratch script, not kept): two combination federates created from JSON
  files, both `realtime` with `rt_lag`/`rt_lead` 0.2 and `period` 0.1; the RTU file has a value subscription and an endpoint with
  `destinationTarget` (and, in another run, `destination`) plus a `delay` filter (`operation: delay`, `properties: {name: delay, value:
  0.5}`, `sourcetargets: [rtu1/out]`). A message sent at federate time 0.5 was read by the physics at its grant at 1.1 (the delay worked
  and was about 0.5 s plus one grant of rounding), about 1.0 s of wall time after entering executing mode. Not established: whether
  `destinationTarget` actually adds a dependency, whether a message sent in a federate's past is delivered, and the exact epoch.

## Approaches

| | A. each device is a federate | B. sidecar bridge per RTU | C. status quo |
|---|---|---|---|
| What | `ferrofire field-device` joins as a combination federate | a bridge is the federate, talks datagrams and REP to the device | one `ferrofire run` federate, RTUs on datagrams |
| Processes per RTU | 1 | 2 and an extra hop | 1 |
| Network modelling | HELICS filters on the device's endpoint | on the bridge's endpoint, not the device's | none |
| Cost | new element, new thread | a script to ship | none |

The user picked A. B makes the bridge, not the device, the federate. C works but the devices are not federation members.

Two sub-choices inside A, each one the user's or the orchestrator's:
- Values only versus combination: the user chose combination (writes as messages), because only messages can carry filters.
- HELICS JSON versus ferrofire-invented XML/YAML for HELICS settings: the user chose HELICS JSON.

## Decided by the user

- Approach A; reuse `src/helics`; stock configs and models unchanged in behaviour.
- Measurements stay values; commands and device writes are messages to a physics endpoint, directed and read once, so filters can sit on
  the path. `ferrofire run` gets endpoints that apply them as checked writes (same type, min, max checks and warnings as its REP writes and
  value subscriptions). Values may stay an input path on the physics side where that keeps existing models working.
- HELICS-side settings in HELICS's JSON config, created with the config API; referenced from the device XML and from the model, together
  with a small ferrofire map from HELICS keys and endpoints to points and tags. No ferrofire XML or YAML for what HELICS defines. The
  existing `helics:` YAML keeps working, or has a documented, tested migration.
- No fixed end time; `rt_lag` and `rt_lead` exposed, set explicitly.
- Real time is the default and what is wanted now: the HELICS realtime flag, grants follow the wall clock.
- `pace=latest` (never holding the federation back) is proven by a spike first; shipped only if a candidate works, otherwise rejected at
  load with a clear error and a follow-up bead.
- The redesign of the physics side is accepted now.

## The design (orchestrator's calls unless stated above)

### The federation

One `ferrofire run` federate (physics) and N `ferrofire field-device` federates, all combination federates:

| path | HELICS object | direction |
|---|---|---|
| measurements (tank level, ...) | value: publication on physics, subscription on RTU | physics to RTU |
| SCADA command, logic write | message: endpoint on the RTU, targeted at an endpoint on physics | RTU to physics |
| network model | a filter on the RTU's endpoint (or the physics one) | on the command path |

### Physics side: keeping `helics:` working

The current `helics:` section is unchanged and still means "register these keys myself" (value federate). It gains one optional key,
`config:`, additive, so no existing model changes and no migration is needed (the tests that pass today are the proof; a new test pins
this). Orchestrator's call: additive rather than replacing, because the old form is small, tested, and enough for a value-only model,
and a migration would break the bench the user wants unchanged.

```yaml
helics:
  config: tank-fed.json        # HELICS federate config: name, core, broker, period, flags, interfaces, filters
  library: /opt/helics/lib64/libhelics.so   # unchanged, ferrofire-side
  pace: lockstep               # unchanged
  subscribe: [{key: rtu1/valve, tag: valve.open}]   # key -> input tag, as before
  publish:   [{tag: tank.level, key: tank/level}]   # tag -> key, as before
  commands:  [tank/cmd]        # new: endpoints whose messages are writes
```

With `config:` the federate is created with `helicsCreateCombinationFederateFromConfig`. The JSON owns name, core, broker
(`core_init_string`), period, flags and the interfaces; the YAML keys `name`, `core`, `broker`, `period` become load errors that say
"set it in the HELICS config" (no silent winner). `subscribe`/`publish` stop registering interfaces and only map: each `key` must exist
as a subscription or publication in the JSON, found through the interface lists after creation (counts and by-index calls, so ferrofire
does not parse JSON or TOML itself); a missing one, or one with a different kind, is a startup error naming the key (with
`did_you_mean`), before the federate enters executing mode. `commands` without `config` is a load error. `ferrofire check` still does
not look at the section. `period` comes back from the federate (`helicsFederateGetTimeProperty`) and must be a positive multiple of `dt`
as today (checked once the federate exists; unverified that the getter returns the configured value, the builder checks).

### Commands: messages to physics

- The device sends each write as one message from its endpoint with the same text the REP uses, minus `WRITE=` and the NUL:
  `point:value,point:value` (`scan::item` already formats it). The physics parses it with the REP's own checks. Reuse, not a new wire
  format (orchestrator's call: one format for both transports, testable against the REP).
- On the physics, `collect_writes` also drains each `commands` endpoint (`HasMessage`, `GetMessage`, read once). For each `point:value`:
  must be writable, value parses, `WriteSpec::check` passes; a message is judged as a unit like a REP `WRITE=` (all or nothing). A refused
  message is dropped with one rate-limited `Warn:` line naming the endpoint, the message source and the reason; nothing is sent back.
  Messages are applied after values on the same tick, so a command wins over a stale subscription value, and in arrival order.
- No reply. The RTU treats a send as accepted and acks the store at once (`Store::ack`), which gives the same visible result as today's
  REP `ERR=` path (`Store::reject` applies the value anyway). Orchestrator's call: a reply would add a reverse message path, a second
  delay to model and a reverse time dependency, for a diagnostic the physics already logs.
- **Targeted, not default-destination.** The device's endpoint is declared in the RTU's JSON with a target (`destinationTarget`), which
  per the targeted-endpoints page creates a dependency link, "just like in value exchanges". Orchestrator's call, one reason: with the
  link the core knows the physics must wait for the sender's time, so a command and its filter delay are ordered correctly against the
  physics grants; without it the physics may be granted past a message's time (consequence unverified, and the page says only that
  default destinations create no link). Cost: the physics now depends on every RTU that sends, so a stalled RTU holds the physics (in
  real time, with all of them required by the broker, this is what is wanted). An RTU with no `<command>` declares no endpoint and adds no
  dependency. ferrofire reads whatever endpoints the JSON defines, so a user can choose the default-destination form in their own JSON; the
  bench uses targeted and one run with the other form is recorded. Whether filters work on targeted endpoints is unverified in the page
  but was seen working in the check above.
- Values stay accepted on the physics (`subscribe`), so existing models work; the device does not publish values.

### Device config

```xml
<field-device>
  <name>rtu1</name>
  <cycle-time>100</cycle-time>
  <helics>
    <config>rtu1.json</config>        <!-- HELICS config, relative to this XML file -->
    <library>/opt/helics/lib64/libhelics.so</library>   <!-- optional -->
    <pace>realtime</pace>             <!-- realtime (default) | latest -->
    <subscribe><analog><id>I0</id><name>tank.level</name><key>tank/level</key></analog></subscribe>
    <command><endpoint>rtu1/out</endpoint><analog><id>O0</id><name>valve.open</name></analog></command>
  </helics>
</field-device>
```

- `<config>` is required. Everything HELICS defines (federate name, core, broker, period, flags, the `tank/level` subscription itself, the
  endpoint, its target, filters) is in the JSON. The XML holds only the map: `<subscribe>` maps a subscription key to a point (`<key>`
  defaults to the point name), `<command>` names an endpoint and the points whose queued writes it carries, like `<output>` listing the
  points it owns. A key or endpoint not in the JSON, or a kind mismatch, is a startup error with a `did_you_mean` hint.
- `<pace>` is the only other ferrofire-side element: it is ferrofire's toggle, not a HELICS key. `realtime` means ferrofire sets the
  HELICS realtime flag on the federate whatever the JSON says (and logs it), so real time is the default even for a JSON that omits it;
  `rt_lag`, `rt_lead`, `rt_tolerance` come from the JSON and are not overridden.
- `rt_lag` and `rt_lead` exposed: the shipped example configs and `docs/helics.md` set them explicitly to 0.2 (the reference default);
  ferrofire logs the effective values at start (read back with `helicsFederateGetTimeProperty`; unverified that the getters return them).
- Period: from the JSON `period`. If it is unset (HELICS's own default is 1 ns), ferrofire sets it to `cycle-time / 1000` seconds and
  says so in the log, as in the first design.
- Ownership: a `<command>` point is owned by that element (owner index after the `<output>` ones). A command point listed in an
  `<output>` too, or a `<subscribe>` point also in an `<input>`, is a load error naming the point. Subscribe plus command of one point is
  allowed (the 2 s `ACK_HOLD` already covers the echo). `<helics>` may sit beside `<input>`/`<output>`.
- Overrides: `--helics-broker ADDR`, `--helics-name NAME`, `--helics-lib PATH`, in `ferrofire field-device` and (same flags, same meaning)
  `ferrofire run` with `config:`. The config API takes only a file, so ferrofire writes a copy of the JSON with `name` and
  `core_init_string` (`--broker_address=`) replaced in a private temp file and passes that. Orchestrator's call, with the reason that
  ten devices from one template and a container's broker address are the user's case; JSON only (a TOML config with these flags is a load
  error), and the builder may drop the two flags if the copy proves fragile (the library flag is independent). A flag without `<helics>`
  (or, for `ferrofire run`, without `helics:`) is the same error as today.

### Time

- **Real time (default).** HELICS realtime flag, `uninterruptible`, `period` from the JSON, `rt_lag`/`rt_lead` explicit. The reference
  says a federate "uses `rt_lag` and `rt_lead` to match the time grants of a federate to the computer wall clock"; running faster than
  real time inserts delay, running slower forces a grant, which can be non-deterministic. The RTUs are time-regulating, so the physics
  cannot be granted past an RTU's next request and the federation cannot run ahead of its RTUs. Source:
  <https://docs.helics.org/en/latest/references/configuration_options_reference.html>.
- **No end time.** The loop runs until a stop signal, a federate error, or a grant at or past `END_OF_TIME` (the federation closing).
  There is no ferrofire end-time key and none is added. OT-sim's I/O module stops after `end-time` 3600 by default; ferrofire does not.
  HELICS does not tell a federate that its peers have left, so a lone federate free-runs until stopped (docs/helics.md).
- **Grant `k` is requested for `k * period`** from entry to executing mode; the loop requests `(floor(granted / period) + 1) * period`,
  never replays missed grants, publishes once per grant, and logs a rate-limited warning when granted minus requested exceeds the
  tolerance (the JSON's `rt_lag`, else 0.2).
- Unverified, measured by the bench and recorded here afterwards: the wall-clock epoch (assumed: entry to executing mode); whether a
  `lockstep` physics federate is paced to real time by its RTUs alone; the lag at which a forced grant happens on this host (the
  reference says under about 5 ms is unlikely to be achievable on a general-purpose OS); whether `period` must divide the physics period;
  whether a message sent when the receiver is already ahead is delivered.

### `pace=latest`: spike first

The RTU must not hold the federation back, yet send commands and receive values. Candidates, tried in the `ff-physics` image with HELICS
3.6.1 against a `ferrofire run` federate on its default `lockstep`, in this order:
1. One combination federate, `event_triggered`, requesting `HELICS_TIME_MAXTIME` each time and taking early grants for pending data
   (the timing page describes this for event-driven federates and says it is granted a time when another federate sends it data;
   whether it also lets the federation run ahead, and whether it can send, is unverified).
2. The first design's pair: `<name>` with the observer flag (subscriptions only) and `<name>.out` with the source-only flag (the endpoint
   and its filter), two federates in one process, each its own thread. Because a config describes one federate, this candidate needs
   two JSON files (`<config>` and `<config-out>`); that is why it is tried second.
3. Anything the spike finds (for example the `only_update_on_change` and `wait_for_current_time_update` flags in the enums).
The pass test: the federation runs at several times real time with two devices, the physics receives the device's commands, the device
sees the newest physics values. The first candidate that passes ships. If none does, `pace=latest` is rejected at load with "not
supported: <reason>" and a follow-up bead is filed. It is never shipped holding the federation back. The build is real-time-first and
does not wait for the spike. For OT-sim, the nearest analogue, the federate is regulating in realtime; it has no latest mode.

### Code shape

- `src/helics/mod.rs`: `HelicsDef` gains `config: Option<String>` and `commands: Vec<String>` (serde, still `deny_unknown_fields`);
  `Plan` gains a source (`Registered` as today, or `Config(path)` with the keys checked after the federate exists); the `Federate` trait
  gains `recv(i) -> Option<Vec<u8>>` (endpoint `i`, read once) and `send(i, bytes)`; `collect_writes` drains commands through the REP's
  parse-and-check code, moved into one function both call.
- `src/helics/ffi.rs`: `Fed::from_config(lib, path, opts, stop)` (the config API; combination federate), index-based discovery of
  interfaces, endpoint send/receive, the realtime flag and `period` default set after creation, and the boxed stop closure. The existing
  `Fed::new`/`from_plan` stay as they are for the registered form. All new unsafe stays in this file.
- `src/fd/helics.rs` (safe): the XML map types and checks, and the federate thread against the `Federate` trait, so a scripted Fake tests
  every branch. The Fake in `src/helics`'s tests becomes shared test code and learns messages.
- `src/fd/mod.rs`: `run` starts the federate thread beside the receivers and joins it on stop; `src/bennu.rs` calls `helics::finish()`
  after `main` returns (it already does so for `ferrofire run`).
- Feature `helics` gates the runtime as for `ferrofire run`; the config types are plain data and always compiled.

### Stop

A stop (SIGINT, SIGTERM, token) ends either federate even while it waits for the federation to start or for a grant: `Fed::wait` already
polls the stop test between `async_ready` calls. Everything the program owns stops and flushes first; `finish()` then leaves the
process if a call was abandoned.

## Tests

- Unit, with the Fake: a subscription lands in the store (analog, binary, out-of-range dropped and counted, no write when not updated);
  a queued write is sent as one `point:value` message and acked; a message on the physics is applied, and refused with one warning for
  an unknown tag, a read-only tag, a bad value, an out-of-range value (nothing applied, all-or-nothing); commands apply after values; a
  second message is read once; stop during `enter_exec` and `request_time` returns; an error from the federate ends the run with its
  message; config errors (key missing in the JSON, kind mismatch, duplicate point, `commands` without `config`, `name` beside `config`,
  build without the feature). A test pins that a model with the old `helics:` section loads and plans exactly as before.
- Real libhelics, in `ff-physics:22.04`: extend `bench/helics` (and `make helics`) with one `ferrofire run` physics federate and at
  least two field-device federates (JSON configs per federate). Checks: a physics value is served over Modbus by an RTU; a SCADA write
  over Modbus reaches the physics as a message; the same with a `delay` filter on the RTU endpoint, showing the delay (the write lands
  later by about the filter value, plus at most one period); in real time the physics grants take about their simulated time; SIGTERM of
  a device waiting for a grant exits. The original `controller.py` scenario runs unchanged. The Modbus client is about 15 lines of raw
  Modbus/TCP in the check script (function 3 read, 6 write).
- Scale check, not a gate: ten devices on one broker (one JSON template and `--helics-name`), recorded here.
- `docs/helics.md` gains "Field device" and "Endpoints and filters" sections; `docs/field-device-spec.md` lists `<helics>` as an
  extension. Mutation, as for all of `src/`, on the files changed.

## Spike result (Task 6, bead ferrofire-rjf.6, 2026-11-30)

Run: `sh bench/helics/spike_latest.sh` (`ff-physics:22.04`, HELICS 3.6.1 Python wheel, one fresh container and broker per candidate,
`SIM=20` simulated seconds, pass needs at least 3x real time). The physics federate is a Python stand-in for `ferrofire run` on its
default `lockstep`: combination federate, `period` 0.1, `uninterruptible`, publishes `tank/level` (its own time) each grant, and
receives on a global endpoint `tank/cmd`. It is not ferrofire itself (unverified against the Rust federate; the flags are the same).
Two devices: `rtu1` (a `delay` filter of 0.5 s on its endpoint, as in the Time section) and `rtu2`, each subscribing to `tank/level`
and sending one message per grant over a `destinationTarget` endpoint. Each check below is one run of 20 simulated seconds on a host at
load 5 to 15; speeds vary run to run, so the order of magnitude is the finding. Commands count is per device, out of about 200 sent
(the last few land after the physics finishes).

| Candidate | Federate flags (JSON) | Speed vs real time | Commands received | Newest value seen | Verdict |
|---|---|---|---|---|---|
| baseline: the realtime device | `realtime`, `rt_lag`/`rt_lead` 0.2, `period` 0.1, `uninterruptible`; requests next 0.1 | 1.02x (19.7 s wall) | 199 and 194 | lag 0.1 s | holds the federation at real time (the check fails, as it must) |
| 1: one combination federate | `event_triggered` (81), requests `HELICS_TIME_MAXTIME` | no result: deadlock | none | n/a | fails: the physics' first request and the devices' first request wait for each other. every run but one never finished (the 40 s limit, and 15 s in interactive tries; about nine runs in all); that one finished 3 simulated seconds in 0.05 s, so a hang is the usual outcome and a finish is luck of ordering |
| 1b: candidate 1 plus an input delay | candidate 1 plus `"input_delay": 0.1` | 145.7x (0.14 s wall); 76x to 108x in three more runs | 192 and 198 | median lag 0.1 s (equal to the delay) | passes in all 4 runs (the first, then three repeats); a later review re-ran it 6 more times: 5 passed at 97x to 155x, 1 was a harness error (a corrupt output line, not a hang) |
| 1c: candidate 1 plus an output delay | candidate 1 plus `"output_delay": 0.1` | 83.1x (0.24 s wall); 115x in another run | 193 and 198 | median lag 0.0 s | passes; commands arrive one extra 0.1 s later (0.2 s, 0.7 s through the filter) |
| 2: observer plus source-only pair | `observer` (0) on `<name>` with the subscription, `source_only` (4) on `<name>.out` with the endpoint and filter | 199.0x (0.10 s wall); 284x in a later run | 194 and 199 | lag 0.0 s | passes in 4 of 5 runs (one hung, cause not found: a startup race or a deadlock, unverified); conditions below |

What the numbers say:
- **Candidate 1 as designed deadlocks.** The physics depends on the device (it receives its commands) and the device depends on the
  physics (it subscribes to its values), both with zero delay, so neither side can be granted its first time. Extra tries on the same
  JSON (a `period` of 0.1 on the device, `event_triggered` false, with `HELICS_TIME_MAXTIME` requests) also hung.
  The cause is not confirmed in the HELICS docs (unverified); it matches HELICS's need for a nonzero delay on a cycle of dependencies.
- **A nonzero delay breaks the cycle, and a tiny one is enough.** `input_delay` of 0.1, 0.01 and 0.001 each finished (at about 100x,
  46x and 46x real time; one run each for the last two); the device sees the level that many seconds old (median lag equals the delay).
  Commands reach the physics at its next grant (min delay 0.1, and 0.6 through the 0.5 s filter), as with the baseline.
- **Whether the filter works here:** every candidate's `rtu1` commands arrived 0.5 s later than `rtu2`'s, on top of the grant lag.
- **The pair also passes (4 of 5 runs), but the source-only half needs a bound.** It stepped by 0.1 on its own and waited whenever it was more than
  1 s ahead of the observer. A source-only federate stepped only to the observer's grants was not tried with the right broker count
  (unverified; the physics would wait on it first). Left free-running, a source-only federate gets every request granted at once and
  would queue messages without bound (not run to a failure here; unverified). It also needs two JSON files, two threads, and a broker count of 2 per device (`-f 5` for
  physics plus two devices; with `-f 3` the run hung).
- **Tools to remember:** a stale broker on the default port keeps old federates ("already in initialization mode"), so each candidate
  gets a fresh container. `pkill helics_broker` did not stop them reliably.

**Verdict: `pace=latest` ships as candidate 1b, one combination federate** with `event_triggered`, requests `HELICS_TIME_MAXTIME`
each time, and a nonzero `input_delay`. Reasons: it hung in none of its 4 runs while the pair hung in 1 of 5, one federate and one JSON (the shape the rest of the design already has), no
second thread, no unbounded source-only free run, and the broker count stays one per device. Open points left to Task 8:
- ferrofire sets `input_delay` itself under `<pace>latest</pace>` only when the JSON has none; the value is the physics-visible
  trade: the device sees values that much older. The spike's `input_delay` 0.001 worked, 0.1 is the safe default (the physics period
  here). Whether a smaller value stays deadlock-free against the real ferrofire physics, or when its period is not 0.1, is unverified.
- Candidate 1 without a delay hangs rather than errors, so Task 8 must never leave both delays at 0: ferrofire sets `input_delay`
  when the JSON has neither, and a JSON that sets `input_delay` and `output_delay` both to 0 is a load error naming the deadlock.
- The ferrofire physics (`helics:` with `config:`) on `lockstep` was not used here; Task 8's bench scenario repeats the check against it.

The wheel's own flags used, from `helics_enums.h`: `event_triggered` 81, `observer` 0, `source_only` 4, `realtime` 16,
`uninterruptible` 1; the JSON keys `input_delay`, `output_delay` are the config reference's names (unverified there; read back only
by their effect in these runs).

## Settled before the build (orchestrator's calls)

Carried over from the first design where nothing above contradicts them; the changed ones say so.

- **Order and the spike.** Realtime lands first and does not wait for the spike; the spike is its own bead. A device name ending in `.out`
  is rejected in `latest` only if the pair candidate wins.
- **Federate thread versus scan thread.** Independent; the scan thread is untouched. Per grant the thread reads updated subscriptions into
  the store, then drains `Store::pending_owned(owner)` and sends one message per grant with the latest queued values (changed: a message,
  not a publication). A write made mid-cycle goes out at the next grant.
- **Wire types.** Values as `ferrofire run` does: analog = double, binary = HELICS boolean. Messages carry text.
- **Parsing.** `<helics>` is a child of `<field-device>` only, parsed into `Option<HelicsCfg>` on `Config`, always compiled, validated at
  parse; without the feature `Some` makes parse fail with "built without the helics feature". `helics` and its sub-elements join the
  known-element tables. Existing `Config` literals use `..Default::default()`.
- **Time origin and late grants.** As in "Time" above.
- **Reuse.** `run_federate` is not refactored; `src/fd/helics.rs` has its own loop (about 40 lines) against the `Federate` trait.
- **Hold window.** `ACK_HOLD` (2 s) unchanged; bench checks use separate points for each direction.
- **Writes nobody owns.** A point in no `<output>` and no `<command>` keeps today's behaviour (queued, never acked); one load warning
  lists them. No rejection added; a follow-up bead if SCADA semantics should change.
- **CLI.** `crate::helics::Cli` is flattened into the field-device `Cli`. Precedence: flag, then the JSON `name`, then the device `<name>`
  (changed: the JSON name replaces `<helics><name>`). Flags apply under `--strict`.
- **Shutdown and `finish()`.** `fd::main` returns an exit code and never calls `finish()`; the binary entry calls it after `main`.
- **Acceptance gate.** Unit tests with the Fake, plus `make helics` with the realtime scenarios (values, commands, filter delay); the
  `latest` scenario is gated on the spike; the ten-device check is not a gate.
- **Realtime tuning.** `rt_lag`, `rt_lead`, `rt_tolerance` are HELICS's keys in the JSON (changed: the first design's `<rt-tolerance>` is gone).
- **Anything missing in a source is marked "unverified"**; follow-ups become beads.

## Settled in the second builder check (orchestrator's calls)

Each is a sensible default that changes no approved behaviour; the reason is given.

- **Real time with `config:`.** `pace: wall` beside `config:` is a load error saying "use `real_time` in the HELICS JSON" (two clocks would
  regulate twice and stutter). `lockstep` stays the default and means "the JSON decides"; physics does not force the realtime flag. The
  shipped example JSONs set `real_time`, `rt_lag` and `rt_lead`. The old YAML-only path keeps `wall` unchanged.
- **Slow or dead federate.** A documented limitation (docs/helics.md): HELICS does not tell peers a federate left, and a stalled RTU holds
  the physics, as accepted above. A clean stop (SIGTERM, SIGINT) finalizes the federate so peers move on; the bench checks SIGTERM only,
  not `kill -9`. A watchdog is a follow-up bead (ferrofire-rjf is its parent), not part of this build.
- **Names and `--helics-name`.** XML `<key>` and `<endpoint>` and physics `commands` entries match the interface's local (unprefixed)
  name, or its full name when written in full. The override copy rewrites only `name` and `core_init_string`. Docs say filter
  `sourcetargets` and physics endpoint targets must use names that survive the rename (global names, or one JSON per device). The flag may
  be dropped if this proves fragile, as already allowed.
- **Delay beyond `ACK_HOLD`.** Accepted: a command delayed past 2 s makes the store show the new value for 2 s, revert, then show it
  again when the delayed command lands. It is the honest effect of modelling latency; `ACK_HOLD` stays 2 s; docs/helics.md says so. The
  bench delay check uses a delay under 2 s or a separate readback point.
- **Several command endpoints and writers.** `commands` may list any number of endpoints, drained in the order listed and, within one
  endpoint, in HELICS message order (time, then arrival). Nothing further is promised or tested for concurrent writers to one point.
  An RTU with several `<command>` elements is allowed; the same rule applies.
- **Physics `period` with `config:`.** If the JSON has no `period`, ferrofire sets it to `dt` after creation and logs it (as the device
  does with `cycle-time / 1000`). If set and not a positive multiple of `dt`, startup fails naming both values. If the getter does not
  return the configured value (unverified), the fallback is to require `period` in the JSON.
- **Point types.** A start check only that the key exists as a subscription or input. Each value is read with the getter matching the
  point (double for analog, boolean for binary); a value the point cannot hold is counted as dropped, as `Store::publish` does. The JSON
  `type` string is not validated; docs say use `double` or `boolean`.
- **`ferrofire check` and the config file.** At parse, only that the `<config>` path exists and is readable, resolved relative to the XML
  file, failing with the path. The JSON is not parsed; key checks wait for the federate. Skipped in a build without the feature, which
  fails earlier. Same for `config:` in a model's `helics:`.
- **Override temp file.** Created exclusively with mode 0600 by a std-only helper (`OpenOptions::create_new`, `mode(0o600)`, random
  suffix from pid and time); the repo has no `tempfile` crate and none is added. Deleted right after the config create call returns,
  because the config is read at creation (the builder confirms; if not, kept until the end of startup). A `_exit` after an abandoned call
  can then leak at most a file written while startup is blocked.

## Left to the builder

- Finding interfaces by index versus by key after creation, and the exact C calls for message read and send (the header has both
  `helicsEndpointGetMessage` and an object API).
- Whether the override copy of the JSON is worth it, and the temp-file handling.
- The unverified items above: epoch, `lockstep` physics paced by RTUs, `period` divisibility, targeted-endpoint dependency and
  delivery of past-time messages, getters for `rt_lag`/`rt_lead`/`period`, TOML support for the override flags.
- The spike's candidates and verdict, and the `latest` code that follows it.

## Correction found in Task 2 (ferrofire-rjf.2)

Measured in `ff-physics:22.04` (HELICS 3.6.1), 2026-11-29: a combination federate made from JSON with
`"federate_init_string": "--broker_address=tcp://127.0.0.1:24500"` and a broker on that non-default port failed ("Unable to connect to
broker->unable to register federate"); the same file with `"core_init_string"` (and with `"broker_address"`, and with `"broker"`)
connected. Measured against HELICS 3.6.1 only; the ff-rust container's libhelics (3.7.1, per the test banner) ran the
`core_init_string` JSON-config test and connected, but the `federate_init_string` failure was not re-run there. So the `--helics-broker` override copy sets `core_init_string`, not `federate_init_string` as the sections above say. The
flag and property getters, the interface discovery names (a subscription's target, a publication's key, an endpoint's full name
`federate/local`) and the type strings (`double`, `boolean`, empty for an unset type) were read the same way. An unset `rt_lag` read back as 0.0, not 0.2 (the documented default is not reported by the getter).

## Measured in Task 7 (ferrofire-rjf.5, 2026-11-30)

`sh bench/helics/run.sh` (`make helics`), `ff-physics:22.04` (HELICS 3.6.1 wheel libhelics), the ferrofire debug binary, host at load
5 to 15. The physics is the real `ferrofire run` with `config: physics.json` (a `lockstep` federate: period 0.1, `uninterruptible`,
no realtime flag); two real `ferrofire field-device` RTUs from `rtu.xml`; broker `-f 3`. Results of the "unverified" Time list:

- **Real-time pacing by the RTUs alone: yes.** The physics, with no realtime flag of its own, advanced its model clock 5.00 simulated
  seconds in 5.00 wall seconds (1.00 over a 5 s window, in 4 runs: plain twice, delay twice, plus the default-destination run).
  The check's bound is 0.85 to 1.15.
- **Latency of a command, end to end** (Modbus write on one RTU, to the changed value read back on the other over Modbus):
  0.40 s median (0.35 to 0.41 over 6 writes per RTU). With a 0.5 s `delay` filter on rtu1's endpoint: 0.90 s median (0.80 to 0.90),
  so the filter added 0.50 s (0.496 and 0.505 in two runs); rtu2's path stayed 0.40 s.
- **Forced grants.** With the physics stopped (SIGSTOP) the RTUs, which have `rt_lag` 0.2, got forced grants in step with the wall
  clock (a libhelics warning `rtu1 ... forced Granted Time=20.3`, one per 0.1 s); the lag at which the first forced grant happens was
  not measured (unverified). While the physics was stopped, SIGTERM of an RTU ended it in under 5 s in both runs.
- **`rt_lag` and `rt_lead` read back:** the device logged `rt_lag 0.2s, rt_lead 0.2s` for a JSON that sets both to 0.2 (the getters
  return what is set; an unset `rt_lag` reads 0.0, from Task 2).
- **Default-destination endpoints:** one run with `"destination":"tank/cmd"` in place of `"destinationTarget"` passed the plain scenario
  (latency 0.40 s). Message delivery with a targeted endpoint is the shipped form.
- **Period divisibility:** only period 0.1 on both sides was run (`dt` 0.1 on the physics), so whether a device `period` must divide
  the physics period stays unverified. The wall-clock epoch (entry to executing mode) was not measured separately; the clock check
  only shows the rate.
- **Ten devices on one template** (not a gate): one `rtu1.json` with `--helics-name dev1` to `dev10`, broker `-f 11`, Modbus ports
  5101 to 5110. All ten served Modbus when the check first looked (about 3 s after launch; start-up was not timed more finely),
  the physics clock advanced 5.00 s in 5 s as read on dev1 and dev10, and SIGTERM to the ten devices and then the physics left no
  device or physics process (the broker process was not examined after shutdown).
