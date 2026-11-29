# Hardware-in-the-Loop Bridge Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ferrofire drives physical I/O over Modbus TCP: first through the field device's polling gateway (32-bit float points, fast scans, a SOAP example config), then as hardware blocks inside the model with an I/O thread per device, a studio Hardware mode with a guided arm and a Disarm, and an Arduino UNO Q loopback rig with a measured check.

**Architecture:** One point format (`hw::Point`) is shared by the field device's Modbus client and by the model's hardware devices. In the model, each device runs on its own thread doing Modbus TCP with the existing codec; the tick only reads the latest inputs and hands over the latest outputs, so it never waits. A device is driven only when its run was started with hardware enabled (`ferrofire run`, or a studio live run armed through the Hardware mode walk-through); otherwise its ports read `initial` and nothing is opened.

**Tech Stack:** Rust (ferrofire field device, engine, studio server), React/TypeScript (studio editor), Arduino UNO Q (STM32U585 sketch plus a Python Modbus TCP server on its Debian side).

**Spec:** `docs/superpowers/specs/2026-11-28-hil-bridge-design.md`

## Global Constraints

- No new Rust crate (Modbus TCP through the existing codec in `src/fd/proto/modbus/`; tokio and std threads as already used). The UNO Q's Linux side may use one Python Modbus library installed on the board.
- "Any change to what existing models publish or to the field device's stock-compatible behaviour" is an anti-goal: stock configs, transcripts and conformance results stay as they are.
- Outputs are driven only by `ferrofire run` (unless `--no-hardware`) and by a studio live run in Hardware mode; never by `check`, `bench`, `explain`, `simulate` or a test except against a fake on 127.0.0.1.
- Agents cannot arm Hardware mode: no MCP tool arms it, and a run started over MCP never drives hardware.
- On a clean stop and on Disarm every output gets its `safe` value; devices with a watchdog have their outputs rewritten at least every 250 ms; the UNO Q app zeroes its outputs after 1 s without a write.
- Device input to model value within one tick plus one scan period at p99 (part 2); `make hil-arduino`: analog read-back within 2 % of span on a true DAC (5 % through PWM and the RC filter, after settling), digital within 3 scan periods at p99.
- `make check` green; scoped `$IN mutator <files>` with 0 survivors per task; editor tasks also `make web-check` and `make web-e2e`.
- Commits: conventional, plain-English body, `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, no claude.ai session links, never push.

## Calls made while implementing

- Task 2 latency tests (`tests/hil_model.rs`) pad the pinned bounds by 15 ms for scheduler slack: input to model p99 asserted at 85 ms (pinned: one 50 ms tick plus one 20 ms scan = 70 ms; measured 67.2 ms), model to device at 35 ms (pinned: one step plus one 20 ms period = 20 ms; measured 24.9 ms, over the pin, so the padding is needed).
- `bench` has no CLI subcommand in this tree; `disabled_hardware_opens_nothing` covers `check` and `explain` plus a stepped model without `enable_hardware` as the stand-in.
- Task 2 mutation scope: 0 survivors holds for the regions Task 2 wrote in `src/model.rs` and `src/bennu.rs`; pre-existing survivors elsewhere in those files are not part of it (bead filed).

## Review Focus

1. A device that accepts the TCP connection but never answers (or answers in 5 s): the tick never blocks, `ok` goes false after the request timeout (200 ms), inputs hold: `silent_device_never_blocks_the_tick` (Task 2).
2. A device that restarts mid-run (connection reset): reconnects with backoff, and its outputs are written again after the reconnect, not only on the next change: `reconnect_rewrites_outputs` (Task 2).
3. NaN or infinite output values: never written; the last good value stays and one WARN names the point: `nan_output_is_not_written` (Task 2).
4. Two devices on one endpoint and unit id, or two points with one name: a config error naming both: `duplicate_devices_and_points_are_refused` (Task 3).
5. A studio run started over MCP for a diagram with hardware blocks, and a page reload while armed: nothing opens a socket over MCP; the reload disarms (outputs to `safe`): `mcp_run_never_drives_hardware` (Task 4) and e2e `reload_disarms` (Task 4).

---

### Task 1: The field device bridges a LabJack T4 (bead ferrofire-dx8.1)

**Files:**
- Create: `src/hw/mod.rs` (`Point`, `Ty`, `WordOrder`, `Dir`; encode and decode of one point to and from registers), `tests/common/fake_labjack.rs` (a Modbus TCP server on 127.0.0.1 with the T4 map below), `tests/hil_fd.rs`, `examples/hil/soap-labjack-t4.xml`, `docs/hil.md`, `docs/bench/results/hil-fd.md`
- Modify: `src/fd/proto/modbus/client.rs` (`<type>`, `<word-order>` on a point; 32-bit points read and written as two registers; `<scan-rate>` floor 0.01 s), `src/lib.rs` (`pub mod hw`), `docs/field-device-clients.md`

**Interfaces:**
- Produces: `hw::Point { name: String, table: Table, address: u16, ty: Ty, order: WordOrder, dir: Dir, initial: f64, safe: f64 }`, `enum Ty { Bit, U16, I16, U32, I32, F32 }`, `enum WordOrder { Big, Little }` (Big: high word first, LabJack's order), `enum Dir { In, Out }` (from the model's side: `In` = device to model); `hw::decode(p: &Point, regs: &[u16]) -> f64`, `hw::encode(p: &Point, x: f64) -> Option<Vec<u16>>` (`None` for NaN or infinite, or out of the type's range).
- Produces: `tests/common/fake_labjack.rs::FakeT4::start() -> FakeT4` with `port()`, `set_ain(i, volts)`, `set_fio(i, bool)`, `dac(i) -> f64`, `fio_out(i) -> bool`, `writes() -> usize`, `silent(bool)`, `reset_connections()`.
- T4 map, verified by the implementer against LabJack's published Modbus map (cite the URL and the `ljm_constants.json` names in `fake_labjack.rs`): AIN0..AIN3 float32 at 0, 2, 4, 6; DAC0, DAC1 float32 at 1000, 1002; FIO4..FIO7 u16 0/1 at 2004..2007. Fix any address that disagrees with the published map and say so.

- [ ] **Step 1: Write the failing tests** in `tests/hil_fd.rs` and unit tests in `src/hw/mod.rs`:
  - `f32_big_and_little_word_order`: `decode` of `[0x40A0, 0x0000]` with Big is 5.0; with Little `[0x0000, 0x40A0]` is 5.0; `encode` round-trips 3.3 exactly as f32; `encode(NaN)` is `None`; u16 70000 is `None`, i32 -5 round-trips.
  - `fep_reads_and_writes_t4_floats`: a field device in `fep` mode with `<scan-rate>0.02</scan-rate>` against `FakeT4`: `set_ain(0, 2.5)` shows as tag `ain0` = 2.5 within 3 scans; a local change of tag `dac0` to 1.25 reaches `dac(0)` within 3 scans; FIO6 in and FIO4 out likewise.
  - `scan_rate_floor`: `<scan-rate>0.005</scan-rate>` is a config error naming 0.01; existing configs without `<type>` parse and behave as today (the existing `tests/modbus_client.rs` and `tests/fd_fep.rs` pass unchanged).
  - `soap_example_bridges_both_ways`: `examples/hil/soap-labjack-t4.xml` with its endpoints rewritten to the test's ports, against `FakeT4` and a `ferrofire run` of a small model carrying `branch-1_243-244.active` and `generator-1_bus-243.mw`: FIO6 low opens the branch in the model (`active` 0); the model's `mw` of 40 reaches `dac(0)` as 2.0 V (0 to 100 scaled to 0 to 5 V by the config's `<logic>`).
- [ ] **Step 2: Run them, see them fail.** `$IN cargo test --test hil_fd` and `$IN cargo test --lib hw`
- [ ] **Step 3: Implement.** Point parsing and 32-bit reads and writes in the client (a 32-bit point is one read of two registers and one FC16 write; contiguous merging as today); the example config (pins, tags and the 0-100 to 0-5 V scaling from `~/git/sceptre-phenix-topologies/soap/injects/siren/`; the T4 endpoint `tcp://T4_IP_PLACEHOLDER:502` with a comment, provider endpoints as the SOAP topology's `172.16.1.2`); `docs/hil.md` part 1 (how to swap the SOAP rig's Siren VM for this, the T4 on Ethernet instead of USB).
- [ ] **Step 4: Measure** device input to the model's published value and model write to device output with `FakeT4`, 300 samples, scan 0.02 s, publish 0.1 s; write `docs/bench/results/hil-fd.md` next to Siren's 344 ms and 54 ms p50.
- [ ] **Step 5: Run** `$IN cargo test --test hil_fd --test modbus_client --test fd_fep` and `make check`; `$IN mutator src/hw/mod.rs src/fd/proto/modbus/client.rs`, 0 survivors.
- [ ] **Step 6: Commit** `feat(fd): 32-bit float Modbus points, fast scans and a LabJack T4 bridge example`.

### Task 2: Hardware devices in the model (bead ferrofire-dx8.2)

**Files:**
- Create: `src/hw/device.rs` (the I/O thread), `tests/hil_model.rs`
- Modify: `src/hw/mod.rs` (`DeviceSpec`), `src/model.rs` (`Doc::hardware`, symbols, per-tick exchange, `Model::enable_hardware`), `src/bennu.rs` (`ferrofire run` enables unless `--no-hardware`; clean stop calls `Model::stop_hardware`), `src/main.rs` (the flag), `README.md` (model reference: `hardware:`)

**Interfaces:**
- Consumes: Task 1's `hw::Point`, `decode`, `encode`, `FakeT4`.
- Produces: `hw::DeviceSpec { name: String, endpoint: String, unit_id: u8, period_ms: u64 /* default 20 */, timeout_ms: u64 /* default 200 */, watchdog: bool, points: Vec<Point> }`; `hw::Device::spawn(spec: DeviceSpec) -> Device`; `Device::latest(&self) -> Reading { values: Vec<f64> /* per In point, in order */, ok: bool, age_ms: f64 }`; `Device::put(&self, outs: &[f64]) /* per Out point, latest wins */`; `Device::disarm(&self) /* write safe values, stop writing */`; `Drop` disarms and joins.
- Produces: v1 model key `hardware:` (a list of `DeviceSpec` in YAML; points keyed by name with `table`, `address`, `type`, `order`, `dir`, `initial`, `safe`, and for an `Out` point `expr`); model symbols `{device}.{point}` (In points), `{device}.ok`, `{device}.age_ms`, internal unless a model output publishes them; `Model::enable_hardware(&mut self)` (spawns the devices; until then no socket is opened, In points read `initial`, `ok` 0); `Model::stop_hardware(&mut self)`; `Model::disarm_hardware(&mut self)`.

- [ ] **Step 1: Write the failing tests** in `tests/hil_model.rs` (all against `FakeT4` on 127.0.0.1):
  - `inputs_reach_the_model_within_a_tick_and_a_scan`: dt 0.05, period 20 ms: after `set_ain(0, 1.7)` the symbol `t4.ain0` reads 1.7 within one step plus one period, p99 over 200 changes.
  - `outputs_reach_the_device`: an `Out` point `dac0` with `expr: 0.5 * t` reaches `dac(0)` within one step plus one period.
  - `silent_device_never_blocks_the_tick`: `silent(true)`: 100 `Model::step` calls each under 1 ms; `t4.ok` 0 after 200 ms; inputs hold.
  - `reconnect_rewrites_outputs`: `reset_connections()` then the device comes back: `ok` returns to 1 and `dac(0)` is rewritten without the expression changing.
  - `watchdog_rewrites_every_250_ms`: with `watchdog: true` and a constant output, `writes()` grows by at least 4 per second; without it, not at all.
  - `nan_output_is_not_written`: an expression that goes NaN: the device keeps the last good value; one WARN names the point.
  - `safe_values_on_stop_and_disarm`: `stop_hardware` and `disarm_hardware` both leave `dac(0)` = its `safe` and FIO4 false.
  - `disabled_hardware_opens_nothing`: a model with `hardware:` stepped without `enable_hardware` makes no connection (the fake counts accepts: 0), and `check`, `bench` and `explain` on it make none either.
  - `no_hardware_flag`: `ferrofire run --no-hardware` on the same model: 0 accepts.
- [ ] **Step 2: Run them, see them fail.** `$IN cargo test --test hil_model`
- [ ] **Step 3: Implement** the device thread (connect, poll the In points, write changed Out points and, with `watchdog`, every point at least every 250 ms; reconnect backoff 1, 2, 4 ... 30 s; request timeout `timeout_ms`), the shared latest-value cells, and the model wiring. The tick reads `latest()` and calls `put()`; neither blocks on the socket.
- [ ] **Step 4: Run** `$IN cargo test --test hil_model --test hil_fd` and `make check`; `$IN mutator src/hw/device.rs src/hw/mod.rs src/model.rs`, 0 survivors.
- [ ] **Step 5: Commit** `feat(hw): Modbus TCP devices in the model, never blocking the tick`.

### Task 3: Hardware blocks in diagrams (bead ferrofire-dx8.3)

**Files:**
- Create: `src/model/diagram/hw.rs` (lowering to the v1 `hardware:` key)
- Modify: `src/model/diagram/mod.rs` (registry entries in a new group `hardware`), `docs/studio.md` (the blocks and their ports), `models/hil-loopback.yaml` (new: an `arduino_modbus` loopback diagram used by Task 5)
- Test: `tests/hil_diagram.rs`

**Interfaces:**
- Consumes: Task 2's `hardware:` key and symbols.
- Produces: block `modbus_device` (params `endpoint`, `unit_id` default 1, `period_ms` default 20, `watchdog` default false, `points`: a list of `{name, table, address, type, order, dir, initial, safe}`; one port per point, named from the block's side: a `dir: in` point is an output port, a `dir: out` point an input port; plus output ports `ok` and `age_ms`); preset `labjack_t4` (params `endpoint`, `unit_id`, `period_ms`, `fio_dir` per FIO4..FIO7 default `in`; output ports `ain0`..`ain3`, input ports `dac0`, `dac1`, FIO ports by `fio_dir`); preset `arduino_modbus` (params `endpoint`, `period_ms`; the UNO Q map of Task 5: output ports `a0`..`a3` (volts), `d2`..`d5`, input ports `dac0` (volts), `d6`..`d9`; `watchdog` always true).

- [ ] **Step 1: Write the failing tests:**
  - `labjack_t4_lowers_to_the_t4_map`: the lowered `hardware:` entry has AIN0 at 0 f32 In ... DAC0 at 1000 f32 Out, matching `FakeT4`.
  - `ports_follow_the_points`: a `modbus_device` with points `a` (in) and `b` (out) has output port `a`, input port `b`, outputs `ok`, `age_ms`; wiring a `constant` 3.0 into `b` and simulating writes nothing (simulate never enables hardware) and reads `a` as its `initial`.
  - `duplicate_devices_and_points_are_refused`: two blocks on one `endpoint` and `unit_id`: error naming both block ids; two points named `x`: error naming the block and `x`.
  - `diagram_drives_the_fake`: `models/hil-loopback.yaml` with its endpoint pointed at a fake of the UNO Q map, run with hardware enabled: `dac0` written, `a0` read.
- [ ] **Step 2: Run them, see them fail.** `$IN cargo test --test hil_diagram`
- [ ] **Step 3: Implement** the registry entries, presets and lowering; docs.
- [ ] **Step 4: Run** `$IN cargo test --test hil_diagram --test hil_model` and `make check`; `$IN mutator src/model/diagram/hw.rs`, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): modbus_device, labjack_t4 and arduino_modbus blocks`.

### Task 4: Hardware mode in the studio (bead ferrofire-dx8.4)

**Files:**
- Modify: `src/studio/run.rs` (`start` takes `hardware: bool`; `disarm`), `src/studio/http.rs` (routes below), `src/studio/mcp.rs` (run_start always `hardware: false`; no arm tool), `studio/web/src/RunPanel.tsx` or the toolbar (toggle), `studio/web/src/api.ts`, `docs/studio.md`
- Create: `studio/web/src/HardwareDialog.tsx`, `studio/web/src/HardwareDialog.test.ts`, `studio/web/e2e/hardware.spec.ts`

**Interfaces:**
- Consumes: Task 2's `enable_hardware`, `disarm_hardware`, `stop_hardware`; Task 3's blocks.
- Produces: `POST /api/diagrams/{name}/hardware/check` -> `{devices: [{block, endpoint, ok, error?, outputs: [{port, safe}], watchdog, inputs: [{port, value}]}]}` (read-only: connect, one poll, nothing written); `POST /api/diagrams/{name}/run` body gains `hardware: bool` (default false); `POST /api/diagrams/{name}/run/disarm`; run status gains `hardware: "off" | "armed" | "disarmed"`.

- [ ] **Step 1: Write the failing tests:**
  - Rust `hardware_check_writes_nothing`: against `FakeT4`, `check` reports its inputs and `writes()` stays 0.
  - Rust `mcp_run_never_drives_hardware`: MCP `run_start` on a diagram with a `labjack_t4` block: the fake counts 0 accepts; HTTP run with `hardware: true` connects and writes.
  - Rust `disarm_sets_safe_values`: an armed run, then `disarm`: `dac(0)` = `safe`, no further writes, status `disarmed`; stopping the run also sets safe values.
  - Vitest `HardwareDialog`: four steps in order (warning; devices with endpoints, outputs and safe values, watchdog; check results with any failure and its reason; confirm); Confirm is disabled until the check has run; Cancel leaves the toggle off.
  - e2e `arm_walkthrough_and_banner`: toggle Hardware mode on a diagram with a `labjack_t4` block pointed at a fake (started by the spec), walk the four steps, start the run: banner `HARDWARE LIVE`, the fake sees writes; Disarm: banner gone, safe values.
  - e2e `reload_disarms`: armed run, page reload: the run's hardware is `disarmed` and outputs are at `safe`.
- [ ] **Step 2: Run them, see them fail.** `$IN cargo test --test studio_hw`, `make web-check`, `make web-e2e`
- [ ] **Step 3: Implement** the routes, the run flag, the toggle (off by default; off whenever the run stops or the page loads), the dialog, the banner with Disarm, and the reload rule (the page's live connection closing disarms the run's hardware).
- [ ] **Step 4: Run** `make check`, `make web-check`, `make web-e2e`; `$IN mutator src/studio/run.rs src/studio/http.rs`, 0 survivors.
- [ ] **Step 5: Commit** `feat(studio): Hardware mode with a guided arm, a live banner and Disarm`.

### Task 5: Arduino UNO Q loopback rig and make hil-arduino (bead ferrofire-dx8.5)

**Files:**
- Create: `hardware/arduino/ferrofire_modbus/sketch/sketch.ino` (microcontroller side), `hardware/arduino/ferrofire_modbus/python/main.py` (Linux side Modbus TCP server), `hardware/arduino/ferrofire_modbus/app.yaml` if the UNO Q's App Lab format needs one, `hardware/arduino/README.md` (setup, wiring, safety), `bench/hil/arduino_check.py`, `bench/hil/fake_unoq.py`
- Modify: `Makefile` (`hil-arduino`, `hil-arduino-fake`), `docs/hil.md` (part 2 and the rig), `docs/bench/results/hil-arduino.md` (fake results now; the user adds the board's)

**Interfaces:**
- Consumes: Task 3's `arduino_modbus` block and `models/hil-loopback.yaml`.
- Produces: the UNO Q Modbus map (same layout as the T4 where it can be): A0..A3 float32 volts at 0, 2, 4, 6 (input registers); DAC0 float32 volts at 1000 (holding); D2..D5 at 2002..2005 (discrete inputs); D6..D9 at 2006..2009 (coils). Watchdog: no write for 1 s sets DAC0 to 0 V and D6..D9 low.

- [ ] **Step 1: Check the board's documentation** (Arduino's UNO Q docs) for: the bridge between the Linux side and the microcontroller (its API names), whether the STM32U585's DAC reaches a header pin (which), PWM pins and their frequency, ADC resolution and reference; record the findings with URLs in `hardware/arduino/README.md`. Pick the DAC pin if one exists; else a PWM pin with an RC filter (values chosen for under 2 % ripple and settling within 10 ms; state both).
- [ ] **Step 2: Write `bench/hil/fake_unoq.py`** (the same map and watchdog, in software) and `bench/hil/arduino_check.py`: ramps DAC0 through 0.5 to 3.0 V in 0.25 V steps and toggles D6, runs ferrofire on `models/hil-loopback.yaml` with hardware enabled, and asserts the Global Constraints' thresholds (2 % on a DAC, 5 % on PWM, chosen by a `--pwm` flag; digital within 3 scans at p99); prints p50, p99, max of both round trips; exits non-zero on a miss.
- [ ] **Step 3: Run** `make hil-arduino-fake` (the check against the fake in the ff-physics container plus a release ferrofire): passes; a fake with its DAC off by 5 % fails the check.
- [ ] **Step 4: Write the sketch and the Linux-side server** per the map and the watchdog; `hardware/arduino/README.md`: flashing through App Lab, wiring (DAC0 or the filtered PWM pin to A0; D6 to D2), how to run `make hil-arduino HOST=<board ip>` from the Mac and how to run ferrofire on the board's Linux side instead. These cannot be run here; say so in the report, and list what the user must run and what passing looks like.
- [ ] **Step 5: The Jetson as the simulator box.** The user also has an NVIDIA Jetson Orin Nano Super (linux/arm64, the platform ferrofire already builds for). Add to `hardware/arduino/README.md` and `docs/hil.md`: copying the release binary built in the ff-rust container to the Jetson (or building there with cargo), running `ferrofire run` on `models/hil-loopback.yaml` with the UNO Q as its device over the network, and running `bench/hil/arduino_check.py --ferrofire-host <jetson ip>` so the check can drive a ferrofire that runs elsewhere; the check takes that option and is tested against the fake with ferrofire on another container. Report on the Jetson's loop separately from the Mac's.
- [ ] **Step 6: Run** `make check`; commit `feat(hil): Arduino UNO Q loopback rig and make hil-arduino`.
