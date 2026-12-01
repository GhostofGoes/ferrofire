# Field device as a HELICS federate Implementation Plan (revision 2)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Revision 2:** the device and the physics are combination federates (values in, commands out as messages), HELICS settings come from HELICS's JSON config, there is no end time, and the `latest` spike tries more candidates. Tasks 1, 2, 4 to 8 keep their first-plan shape (bead ids unchanged, retitled); Task 3 is new (bead ferrofire-rjf.8); the first plan's Tasks 3 to 7 became 4 to 8 in order except the spike.

**Goal:** `ferrofire field-device` with `<helics>` joins a HELICS federation as a combination federate (subscriptions fill the point store; writes leave as messages to an endpoint), and `ferrofire run` with `helics: {config: ...}` receives those messages as checked writes, in real time by default.

**Architecture:** the device XML and the model YAML hold only a map from HELICS keys and endpoints to points and tags; the federates are created from HELICS JSON with `helicsCreateCombinationFederateFromConfig`. A federate thread in `src/fd/helics.rs` runs its own grant loop against the `crate::helics::Federate` trait (extended with `recv`/`send`), so a scripted Fake tests every branch without libhelics. The existing registered-interface `helics:` form is untouched.

**Tech Stack:** Rust (feature `helics`, libhelics `dlopen`ed, no new crate), roxmltree, serde_json (already a dependency, for the override copy), Python + `ff-physics:22.04` (HELICS 3.6.1) for the bench.

**Spec:** `docs/superpowers/specs/2026-11-28-field-device-helics-design.md`

## Global Constraints

- No change for a stock config without `<helics>` or a model without `helics:`; no libhelics needed to build or run them. `bench/helics` (`controller.py`, `example.yaml`), `tests/helics.rs` and existing `helics::` tests pass unchanged.
- No new `unsafe` outside `src/helics/ffi.rs`; no new crate dependency.
- No ferrofire XML or YAML for what HELICS defines. With `config:` set, `name`, `core`, `broker`, `period` in the YAML are load errors ("set it in the HELICS config"). `commands:` without `config:` is a load error.
- `<helics>` is a child of `<field-device>` only; its sub-elements join the known-element tables (`--strict` and unknown-element warnings do not fire; `did_you_mean` covers them). A build without feature `helics` fails to load a config with it: "built without the helics feature".
- Message wire format is the REP's: `point:value,point:value` text (`scan::item`), no `WRITE=`, no NUL. Judged like a REP `WRITE=`: writable, `parse_value`, `WriteSpec::check`, all-or-nothing; one rate-limited `Warn:` per refusal; no reply. The device acks the store at send.
- Values: analog = double, binary = HELICS boolean. A subscription writes only updated values via `Store::publish`'s drop-and-count rule.
- Messages apply after values on the same tick, in arrival order, read once.
- Targeted endpoints in the bench configs (`destinationTarget`); ferrofire reads whatever endpoints the JSON defines.
- Real time: ferrofire sets the realtime flag (16) under `<pace>realtime</pace>` (default); `rt_lag`/`rt_lead`/`rt_tolerance` are the JSON's, set explicitly (0.2) in shipped examples. Period from the JSON, else `cycle-time / 1000` set by ferrofire and logged. Flag and property numbers from `helics_enums.h` (observer 0, uninterruptible 1, source_only 4, realtime 16, event_triggered 81; period 140, rt_lag 143, rt_lead 144, rt_tolerance 145).
- No end time: the loop ends on stop, a federate error, or a grant at or past 9.0e9. Grant `k` is requested for `k * period`; next request `(floor(granted / period) + 1) * period`; missed grants never replayed.
- `ACK_HOLD` (2 s) unchanged; the scan thread untouched; HELICS calls from one thread per federate.
- Same point in `<input>` and `<subscribe>`, or `<output>` and `<command>`, is a load error naming the point.
- Second builder check (spec section "Settled in the second builder check"): `pace: wall` with `config:` is a load error ("use `real_time` in the HELICS JSON"); physics without a JSON `period` gets `dt` (not a positive multiple of `dt` is a startup error naming both); names match the local or full interface name and `--helics-name` rewrites only `name` and `core_init_string`; `commands` drained in listed order then message order; a value the point cannot hold is counted as dropped, the JSON `type` string is not checked; load checks only that the `<config>`/`config:` file exists and is readable (relative to the XML or model file); the override copy is a std-only 0600 `create_new` file removed right after the config create call; SIGTERM finalizes the federate (bench checks SIGTERM, not kill -9; watchdog is bead ferrofire-k9n); the flicker after a delay over `ACK_HOLD` is documented in docs/helics.md.
- Anything not found in a read source is marked "unverified" in docs and results. No hardware outputs are driven. Existing test bounds stay; no model's published bytes change.

## Review Focus

1. A peer sends a message with an unknown tag, a read-only tag, a bad value or an out-of-range value: refused as a unit, one warning, nothing applied, physics keeps running.
2. The JSON lacks a key or endpoint the map names, or has a different kind: startup error naming it, before executing mode.
3. An old `helics:` section (no `config:`) plans and runs exactly as before.
4. Federation grants far past the request (host stall): one send pass, no replay, rate-limited warning.
5. No broker, or a broker waiting for others: stop ends either federate during `enter_exec` and `request_time`; a core that fails to connect exits 1 with the libhelics message.
6. A write to a point nobody owns is never sent; an empty `<helics>` map still joins and runs.

---

### Task 1 (ferrofire-rjf.1): `<helics>` XML map and ownership

**Files:**
- Create: `src/fd/helics.rs` (config types only here)
- Modify: `src/fd/mod.rs` (`pub mod helics;`), `src/fd/config.rs` (`Config::from_device`, `point_layout`, known-element tables), `src/fd/store.rs` (`pending_owned`)
- Test: inline `mod tests` in `config.rs`, `store.rs`, `helics.rs`

**Interfaces:**
- Produces (always compiled, plain data): `pub enum Pace { Realtime, Latest }`; `pub struct MapPoint { pub id: Option<String>, pub name: String, pub kind: Kind, pub key: String }`; `pub struct Command { pub endpoint: String, pub points: Vec<MapPoint> }`; `pub struct HelicsCfg { pub config: PathBuf, pub library: Option<String>, pub pace: Pace, pub subs: Vec<MapPoint>, pub commands: Vec<Command> }`; `pub fn parse(n: Node, xml_dir: &Path, inputs: &[Section], outputs: &[Section]) -> Result<HelicsCfg, ConfigError>`. `config` is made absolute against the XML's directory.
- Produces: `Config.helics: Option<HelicsCfg>`; all command points share store owner `outputs.len()`.
- Produces: `Store::pending_owned(&self, owner) -> Vec<(String, String, Value)>`, like `pending` but only points that list `owner`.
- Consumes: `Section`, `points_of`, `child`, `text`, `require`, `kind_named` in `config.rs`; `did_you_mean` in `crate::hint`.

- [ ] **Step 1: Write failing tests** with the `device()`/`err()` helpers in `config.rs`: `helics_map_parses_with_defaults` (pace Realtime, key defaults to point name, config path absolute against the XML dir); `helics_requires_config`; `helics_duplicate_points_are_load_errors` (input vs subscribe, output vs command, naming the point; subscribe plus command of one point loads); `helics_bad_values_are_load_errors` (unknown pace `fast`, duplicate keys, a `<name>` or `<broker>` element: "set it in the HELICS config", a misspelt element with a `did_you_mean` hint); `helics_is_not_flagged_unknown_under_strict`; `without_the_feature_a_helics_section_fails` (`#[cfg(not(feature = "helics"))]`). `store.rs`: `pending_owned_skips_unowned_points`.
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib fd::config::tests::helics fd::store::tests::pending_owned`
Expected: FAIL (does not compile).
- [ ] **Step 3: Implement** the types and `parse`; call it from `Config::from_device` when `child(fd, "helics")` exists; extend `point_layout` (subscribe points unowned layout points, command points owner `outputs.len()`); add `Store::pending_owned`.
- [ ] **Step 4: Run to verify they pass**

Run: `$IN cargo test --lib fd::`
Expected: PASS, including every pre-existing `fd::` test.
- [ ] **Step 5: Update `docs/field-device-spec.md`** (the `<helics>` extension: elements, defaults, that HELICS settings live in the JSON), then commit.

```bash
git add src/fd/helics.rs src/fd/mod.rs src/fd/config.rs src/fd/store.rs docs/field-device-spec.md
git commit -m "feat(fd): parse a <helics> map and give command points their own owner"
```

### Task 2 (ferrofire-rjf.2): `Fed` from config, endpoints, realtime flag, boxed stop, shared Fake

**Files:**
- Modify: `src/helics/ffi.rs`, `src/helics/mod.rs` (`Federate` trait, `engine`, test module)
- Test: inline tests in both

**Interfaces:**
- Produces in `ffi.rs`: `pub type Stop = Box<dyn Fn() -> bool + Send>`; `Fed::from_config(lib: &Arc<Lib>, config: &Path, realtime: bool, stop: Stop) -> Result<Fed, String>` (`helicsCreateCombinationFederateFromConfig`, then sets flag 16 when `realtime`, sets `period` to a default argument when the federate reports none; returns the discovered interface lists: `Fed::subs() -> Vec<(String key, Kind)>`, `pubs()`, `endpoints() -> Vec<String>` via counts and by-index calls); `Fed::period()`, `Fed::rt_lag()`, `Fed::rt_lead()` (`helicsFederateGetTimeProperty`); `flags_of(realtime) -> Vec<(c_int, c_int)>` pure. Existing `Fed::new`, `from_plan`, `add_pub`, `add_sub` keep their behaviour; `stop` becomes `Stop` (`engine` passes `Box::new(stopped)`).
- Produces in `Federate`: `recv(&mut self, i: usize) -> Result<Option<Vec<u8>>, String>` (endpoint `i`, one message, read once) and `send(&mut self, i: usize, data: &[u8]) -> Result<(), String>` (default or target destination). `ffi::Fed` implements them with `helicsEndpointHasMessage`/`GetMessage` and `helicsEndpointSendBytes`.
- Produces: `#[cfg(test)] pub mod fake { pub struct Fake }`, the scripted `Federate` moved out of `mod tests`, now with a message queue per endpoint, `pub(crate)`.
- Produces: `pub fn patched_config(path, name: Option<&str>, broker: Option<&str>) -> Result<tempfile path, String>` (serde_json: set `name`, set `core_init_string` to `--broker_address=...`; TOML with an override is an error), for the `--helics-*` flags.

- [ ] **Step 1: Write failing tests**: `flags_of_sets_realtime`; `patched_config_replaces_name_and_broker_and_keeps_the_rest`; `patched_config_rejects_toml`; `fake_delivers_each_message_once`. No libhelics.
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib helics::`
Expected: FAIL (does not compile).
- [ ] **Step 3: Implement.** New symbols are added to the `api!` table (`fed_cfg`, endpoint by index, counts, name getters, has/get message, send bytes, get time property, set flag). A real-libhelics test in `tests/helics.rs` (skipped without `FERROFIRE_HELICS_LIB` as today) creates a federate from a JSON file and lists its interfaces.
- [ ] **Step 4: Run to verify nothing moved**

Run: `$IN cargo test --lib helics:: && $IN cargo test --test helics`
Expected: PASS, all existing helics tests unchanged.
- [ ] **Step 5: Commit**

```bash
git add src/helics/ffi.rs src/helics/mod.rs tests/helics.rs
git commit -m "feat(helics): create a combination federate from a HELICS config; endpoints in the Federate trait"
```

### Task 3 (ferrofire-rjf.8): `ferrofire run` with `config:` and command endpoints

**Files:**
- Modify: `src/helics/mod.rs` (`HelicsDef`, `Plan`, `collect_writes`, `engine`), `src/bennu.rs` (move the REP's write-parse-and-check into a function both call)
- Test: inline tests in `src/helics/mod.rs`, `tests/helics.rs`

**Interfaces:**
- Produces: `HelicsDef { config: Option<String>, commands: Vec<String>, .. }` (still `deny_unknown_fields`); `Plan.source: Source { Registered, Config(PathBuf) }`; with `Config`, `name`/`core`/`broker`/`period` set in the YAML is a plan error; `commands` without `config` is a plan error.
- Produces: `pub fn check_write_text(model_specs, writable, text: &str) -> Result<Writes, String>` shared by the REP `WRITE=` and the command endpoints.
- `collect_writes` drains each command endpoint after the values, applies `check_write_text`, warns once per endpoint-and-reason (rate limited) on a refusal.
- In `Config` mode the engine builds the federate with `Fed::from_config` and checks every `subscribe`/`publish` key against the discovered interfaces and every `commands` endpoint against the endpoint list (errors name the key with `did_you_mean`); `period` is read from the federate and must be a positive multiple of `dt` (same `steps_of` rule).

- [ ] **Step 1: Write failing tests** (Fake): `old_section_plans_exactly_as_before` (existing `FULL` fixture, byte-equal `Plan`); `config_mode_rejects_name_core_broker_period`; `commands_without_config_is_an_error`; `a_message_is_applied_as_a_write`; `messages_apply_after_values_and_in_order`; `a_refused_message_applies_nothing_and_warns_once` (unknown tag, read-only tag, bad value, out of range, one good and one bad point in one message); `a_message_is_read_once`; `missing_or_mismatched_json_key_names_it`.
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib helics::`
Expected: FAIL.
- [ ] **Step 3: Implement** per the interfaces; the REP path calls the shared function and keeps its replies byte for byte (its existing tests unchanged).
- [ ] **Step 4: Run**

Run: `$IN cargo test --lib helics:: bennu:: && $IN cargo test --test helics`
Expected: PASS. In `tests/helics.rs` add a real federation: a physics federate with `config:` and a Python-free Rust or `helics` CLI peer sending one message (skipped without the library).
**Deviation (recorded in review):** the shared function is `bennu::check_write_text(meta: &Meta, text: &str) -> Result<Vec<(String, Value)>, WriteError>`, not `(model_specs, writable, text) -> Result<Writes, String>`; behaviour and REP replies are the same.

- [ ] **Step 5: Commit**

```bash
git add src/helics/mod.rs src/bennu.rs tests/helics.rs
git commit -m "feat(helics): ferrofire run takes HELICS config and applies command messages as checked writes"
```

### Task 4 (ferrofire-rjf.3): the device federate loop (fake-tested)

**Files:**
- Modify: `src/fd/helics.rs`
- Test: inline `mod tests`

**Interfaces:**
- Consumes: `HelicsCfg`, `Federate`, `fake::Fake`, `Store::publish`, `Store::pending_owned`, `Store::ack`, `Store::dropped`, `scan::item`.
- Produces: `pub fn run_loop(cfg: &HelicsCfg, owner: usize, period: f64, store: &Store, fed: &mut dyn Federate, stop: &dyn Fn() -> bool) -> Result<(), String>`. Subscription `i` indexes `cfg.subs`, endpoint `i` indexes `cfg.commands`. `Ok` on stop or end-of-time grant, `Err(msg)` on a federate error; always `fed.finalize()`.

Algorithm: `enter_exec`; then per grant: for each sub with `read(i) == Some(v)`, `store.publish(point, f64_of(v), now_ms)` (binary as 0.0/1.0); for each command, the `pending_owned(owner)` points it lists become one `send(i, "point:value,...")` (binary first, then analog, as `scan::request`), then `store.ack` each; `request_time(t_next)`; `None` means stop. A rate-limited warning (once per 10 s, `tracing::warn!`) when granted minus requested exceeds the tolerance (`rt_lag`, else 0.2). No send when nothing is pending.

- [ ] **Step 1: Write failing tests** with `Fake`: `subscription_value_lands_in_the_store_analog_and_binary`; `binary_subscription_drops_non_boolean_and_counts`; `no_write_when_not_updated`; `queued_write_is_sent_as_one_message_and_acked` (exact text, point leaves `pending_owned`, `ACK_HOLD` holds it); `two_commands_send_only_their_own_points`; `nothing_pending_sends_nothing`; `unowned_write_is_not_sent`; `late_grant_does_not_replay`; `stop_during_enter_exec_and_request_time_returns_ok_and_finalizes`; `federate_error_ends_with_the_message_and_finalizes`; `end_of_time_grant_ends_ok`; `no_end_time_runs_past_a_million_grants`.
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib fd::helics`
Expected: FAIL (no `run_loop`).
- [ ] **Step 3: Implement `run_loop`**, about 50 lines, no refactor of `run_federate`.
- [ ] **Step 4: Run to verify they pass**

Run: `$IN cargo test --lib fd::helics`
Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add src/fd/helics.rs
git commit -m "feat(fd): the field-device HELICS grant loop, tested against a scripted federate"
```

### Task 5 (ferrofire-rjf.4): wire into `fd::run`, flags, process exit

**Files:**
- Modify: `src/fd/mod.rs` (`Cli`, `main`, `run`, `Cli` test literals), `src/fd/helics.rs` (`resolve`, `spawn`), `src/bennu.rs` (`field-device` entry calls `helics::finish()` after `main`; `grep -n "fd::main" src/*.rs`), `src/fd/config.rs` (unowned-writable warning)
- Test: inline tests

**Interfaces:**
- Consumes: `run_loop`, `HelicsCfg`, `Fed::from_config`, `patched_config`, `Lib::open`, `crate::helics::Cli` (flattened), `crate::helics::finish`.
- Produces: `pub fn spawn(cfg: HelicsCfg, flags: &crate::helics::Cli, owner: usize, store: Store, stop: CancellationToken) -> Result<JoinHandle<Result<(), String>>, String>`: opens the lib, applies the flags through `patched_config`, creates the federate, checks every map entry against the discovered interfaces, applies the realtime flag, logs the effective period, `rt_lag`, `rt_lead`, then runs the loop. Without the feature it returns the "built without" error. `pace` `Latest` returns "pace latest is not supported yet" until Task 8. A `spawn_with(fed: Box<dyn Federate + Send>, ...)` seam tests it without libhelics.

- [ ] **Step 1: Write failing tests**: `flags_override_name_and_broker_through_a_copy`; `flag_without_a_helics_section_is_an_error`; `latest_pace_is_rejected_for_now`; `a_failing_federate_ends_the_device_with_its_error`; `stop_token_ends_a_device_waiting_for_a_grant`; `map_key_missing_in_the_json_is_a_startup_error`; `unowned_writable_points_get_one_load_warning`. Test `Cli` literals get `..Default::default()` (derive `Default` on `fd::Cli`).
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib fd::`
Expected: FAIL (does not compile).
- [ ] **Step 3: Implement.** `run` starts the federate thread beside the receivers and scan thread, joins it after `stop.cancel()`, returns its `Err` if the device otherwise ended cleanly; a federate failure cancels the stop token so the device ends. `finish()` is called by the binary entry only.
- [ ] **Step 4: Run the gates**

Run: `$IN cargo test --lib fd:: helics::` then `make check`
Expected: PASS.
- [ ] **Step 5: Commit**

```bash
git add src/fd/mod.rs src/fd/helics.rs src/fd/config.rs src/bennu.rs
git commit -m "feat(fd): run the device as a HELICS federate, with --helics-* overrides"
```

### Task 6 (ferrofire-rjf.6): spike, can `latest` avoid holding the federation back

**Files:**
- Create: `bench/helics/spike_latest.sh`, `bench/helics/spike_latest.py`, JSON configs beside them
- Modify: the spec (a "Spike result" section)

**Interfaces:**
- Consumes: `ff-physics:22.04` (HELICS 3.6.1), the Task 2 `Fed` only if a Rust candidate is wanted (the spike may be pure Python against the wheel).
- Produces: a recorded verdict for each candidate, in the design's order: (1) one combination federate, `event_triggered`, requesting `HELICS_TIME_MAXTIME`; (2) the observer plus source-only pair (two JSON files); (3) anything else found. Each with the speed against real time (physics on default `lockstep`, two devices), whether the physics received the device's commands (including through a `delay` filter), whether the device saw the newest physics values, and the HELICS flags used.

- [ ] **Step 1: Write the check** that fails while the federation runs at about real time: physics plus two devices in the candidate role, judging a run several times faster than real time, commands received, newest values seen.
- [ ] **Step 2: Try candidates 1, 2, 3** in the image.
- [ ] **Step 3: Record the verdict and numbers** in the spec; commit. No `src/` change.

```bash
git add bench/helics docs/superpowers/specs/2026-11-28-field-device-helics-design.md
git commit -m "docs(helics): spike result for a latest-value field-device pace"
```

### Task 7 (ferrofire-rjf.5): bench (physics plus two devices, commands, delay filter) and docs

**Files:**
- Modify: `bench/helics/run.sh`, `Makefile` (`helics` target only if its command changes), `docs/helics.md`, the spec's "Time" unverified list (record measurements)
- Create: `bench/helics/physics.json`, `bench/helics/rtu1.json`, `rtu2.json` (realtime, `rt_lag` and `rt_lead` 0.2, `period` 0.1, `destinationTarget`), `rtu1-delay.json` (adds a `delay` filter), `bench/helics/tank-fed.yaml` (a copy of `example.yaml` with `config:` and `commands:`; `example.yaml` itself unchanged), `bench/helics/rtu.xml` (two copies by `sed`), `bench/helics/fdcheck.py` (about 15 lines raw Modbus/TCP, function 3 read, 6 write, plus judging)
- Test: `make helics`
- Docs must say: a `commands:` target is judged with the REP's rules, so a tag a message writes must also be published under `outputs:` (an input that is only subscribed is refused as "unknown or read-only" by a message). Add a real-libhelics test here if useful for a missing key (done in `tests/helics.rs` as `a_key_the_config_lacks_is_a_startup_error_naming_it`).

**Interfaces:**
- Consumes: the built `ferrofire` binary (`make dut`).
- Produces: `make helics` prints `ok:`/`FAIL:` for: the original controller scenario (unchanged); a physics value served over Modbus by each device; a Modbus write reaching the physics as a message; the same with the delay filter, the write landing later by about the filter value plus at most one period; physics grants taking about their simulated time (bound stated in the script); SIGTERM of a device blocked waiting for a grant exits within 5 s. `helics_broker -f` counts physics plus devices. Separate points for each direction (the 2 s hold).

- [ ] **Step 1: Write the failing check**: extend `run.sh` and `fdcheck.py` first so `make helics` fails on the new scenario.
- [ ] **Step 2: Run to see it fail**

Run: `make helics`
Expected: `HELICS FAIL` on the new checks, the original controller checks still ok.
- [ ] **Step 3: Add the configs and scenario**; document in `docs/helics.md`: "Field device" (element, map, JSON, pace, broker count, one-grant latency, the 2 s hold) and "Endpoints and filters" (targeted versus default, message format, delay and random-drop examples, one way, the physics `config:` form and that the old form is unchanged).
- [ ] **Step 4: Run to verify**

Run: `make helics`
Expected: `HELICS PASS`. Record the measured epoch, whether a `lockstep` physics is paced by its RTUs alone, the forced-grant lag, `period` divisibility, one run with default-destination endpoints, and the effective `rt_lag`/`rt_lead` read back; anything not measured stays "unverified".
- [ ] **Step 5: Ten-device scale check, not a gate**: one template JSON with `--helics-name`, broker `-f 11`; record start, steady state and shutdown order in the spec.
- [ ] **Step 6: Mutation and commit.** Write `.mutate.lock`, run `$IN mutator src/fd/helics.rs src/fd/config.rs src/fd/store.rs src/fd/mod.rs src/helics/ffi.rs src/helics/mod.rs src/bennu.rs` (0 survivors), remove the lock.

```bash
git add bench/helics docs/helics.md docs/superpowers/specs/2026-11-28-field-device-helics-design.md Makefile
git commit -m "test(helics): physics plus two field-device federates in real time, with commands and a delay filter"
```

### Task 8 (ferrofire-rjf.7): `pace=latest` per the spike verdict

**Files:**
- Modify: `src/fd/helics.rs`, `src/fd/mod.rs`, `bench/helics/run.sh`, `docs/helics.md`
- Test: inline tests, `make helics`

**Interfaces:**
- Consumes: the Task 6 verdict, `Fed`, `run_loop`.
- Produces for a single-federate verdict: the found flags set by ferrofire under `<pace>latest</pace>`, same loop. For the pair verdict: `<config-out>` required in `latest`, `<name>` observer (subscriptions) and `<name>.out` source-only (endpoint and filter), each on its own thread running `run_loop` with the other list empty; a name ending in `.out` is a load error in `latest` only; `broker -f N` counts both (documented). For no verdict: `latest` stays a load error "not supported: <reason from the spike>", this task writes the message and its test, and `bd create` a follow-up `--deps discovered-from:ferrofire-rjf`.

- [ ] **Step 1: Write failing tests**: `latest_rejects_with_the_spike_reason` (or `latest_uses_the_found_flags` / `latest_splits_into_two_federates_by_role`).
- [ ] **Step 2: Run to verify they fail**

Run: `$IN cargo test --lib fd::helics::tests::latest`
Expected: FAIL.
- [ ] **Step 3: Implement** per verdict.
- [ ] **Step 4: Bench**: a `latest` scenario in `run.sh` (grants take much less than simulated time, commands and values still flow, SIGTERM works); skipped when `latest` is rejected.
- [ ] **Step 5: Gates, mutation on changed files, commit**

Run: `make check`
Expected: PASS.

```bash
git add src/fd/helics.rs src/fd/mod.rs bench/helics docs/helics.md
git commit -m "feat(fd): pace latest for a field-device federate"
```
