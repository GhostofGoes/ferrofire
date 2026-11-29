# Hardware in the loop without Siren: LabJack and Arduino over Modbus, then hardware blocks in the editor

Bead: `ferrofire-dx8`. Status: draft for approval (builder check done). Date: 2026-11-28.

## Intent

The user drives physical equipment (a LabJack T4 wired to a Siemens S7-1200 PLC on the SOAP rig today; SEL relays fed
by an SEL AMS elsewhere) from the simulation. Today that is bennu's Siren, a Python process polling each device every
0.5 s and reaching the simulation over the publish group and REQ/REP. `make siren-check` (bead `ferrofire-1ik`)
proved Siren runs unchanged against ferrofire and measured why it is slow: device input to the simulation's published
value p50 344 ms (the 0.5 s poll), ferrofire write to device output p50 54 ms (half the 0.1 s publish period). The user
wants ferrofire to drive the hardware itself: lower delay, nothing extra to run, and hardware wired as blocks in the
editor. They chose both: first the bridge in the field device (option 1), then hardware blocks inside the model
(option 2). Testing has three layers: a software stand-in on every build, an Arduino physical loopback on the user's
desk, and the real rig last.

## Goals

1. **Field device bridge (part 1).** `ferrofire field-device` in `fep` mode polls a LabJack T4/T7 over Modbus TCP and
   writes its outputs, with analog points as 32-bit floats (two registers), a scan rate down to 0.01 s, and a way to
   tie each polled point to a simulation tag (its value goes to the simulation as a `WRITE`) and each simulation tag to
   a device output. A shipped example config does what the SOAP `siren.json` and `s7-labjack.json` do today (the T4's
   FIO6 and AIN0 into `branch-1_243-244.active` and `generator-1_bus-243.mw`; those tags out to FIO4 and DAC0, 0 to 100
   scaled to 0 to 5 V).
2. **Hardware blocks (part 2).** A diagram block `modbus_device` (group `hardware`) whose ports are its points, each an
   input or output; plus presets `labjack_t4` (fixed ports AIN0-AIN3, DAC0-DAC1, FIO4-FIO7) and `arduino_modbus` (the
   ports of the sketch in goal 4). `ferrofire run` and the studio's live run exchange values with the device on every
   tick through an I/O thread per device; the tick never waits on a device.
3. **Status and safety.** Every device has `ok` (session up, last exchange answered) and `age_ms` outputs. On loss,
   inputs hold their last value and `ok` goes false (one WARN, then reconnect 1, 2, 4 ... 30 s apart). Outputs are
   driven only by `ferrofire run` (which a person starts; `--no-hardware` turns every device off) and by a studio live
   run in **Hardware mode**, never by `check`, `bench`, `explain` or tests unless a test asks. On a clean stop each output
   is set to its `safe` value (default 0, false); against a crash, a device that supports it zeroes its outputs after 1 s
   without a write (the UNO Q app does; the LabJack's own watchdog is a follow-up bead), and ferrofire rewrites every
   output at least every 250 ms.
3a. **Hardware mode in the studio (the user's choice).** A toggle in the editor toolbar, off by default and off again
   whenever the live run stops or the page reloads. Turning it on opens a walk-through:
   1. a warning: this run will move real equipment;
   2. the devices this diagram opens: endpoint, every output with its `safe` value, watchdog yes or no;
   3. a read-only check of each device (connect, one poll, its live input values shown; nothing written), each passing
      or failing with the reason;
   4. confirm, which arms Hardware mode for this diagram's live run.
   While armed the editor shows a banner `HARDWARE LIVE` with a Disarm button that sets every output to its `safe` value
   and stops driving the devices. Without Hardware mode a live run reads nothing from and writes nothing to a device
   (its ports read `initial`, `ok` false). Agents cannot arm it: MCP has no tool for it, and a run started over MCP never
   drives hardware. (This keeps an agent from moving equipment by mistake; it is not a security boundary against
   someone who can reach the studio's HTTP port.)
4. **Arduino loopback rig.** An UNO Q app (`hardware/arduino/ferrofire_modbus/`: a microcontroller sketch plus a Linux-side
   Modbus TCP server, settled below) that serves its pins as Modbus TCP. A wiring note for the loopback (analog out to A0, D7 to D2), true DAC on UNO R4 and others,
   PWM through an RC filter on UNO R3 and Nano. A `make hil-arduino` check that runs ferrofire against it: a written
   value comes back on the input within the expected delay and accuracy, and the round trip is measured.
5. **Software stand-in.** A fake LabJack T4 (Modbus TCP, the register addresses and float32 layout of LabJack's
   published map) and a fake of the Arduino sketch, used by the Rust tests on every build: both directions, loss and
   reconnect, safe values on stop, the tick never blocked by a silent device.
6. Measured delay in both parts, against Siren's figures above.

## Non-goals

- USB-only LabJacks (U3, U6), LabJack's own C library, Profibus, and the SEL AMS serial protocol (a separate bead after
  this; the AMS is the next device, not part of this design).
- Changing or replacing bennu's Siren; it keeps working as `make siren-check` shows.
- Hard real-time guarantees (that is the Jetson spike, `ferrofire-ug9`).
- Analog accuracy calibration beyond a linear `min`/`max` per point.

## Anti-goals

- A simulation tick that waits on a device, or a dead device that stalls the model.
- Driving physical outputs from anything but a run the user started (no surprise motion on a rig from a test or a
  check).
- Any change to what existing models publish or to the field device's stock-compatible behaviour.

## Approaches

1. **Bridge in the field device (part 1, chosen).** Reuses the existing Modbus client and its `fep` mode; mostly
   config plus float32 registers. Still a separate process with the simulation's network hops, so delay is about one
   scan plus one publish period.
2. **Hardware blocks in the model (part 2, chosen to follow).** Lowest delay (about one tick) and hardware wired in
   the editor, at the cost of new runtime machinery (an I/O thread per device).
3. A Rust stand-in for Siren reading `siren.json`. Keeps existing phenix configs unchanged but keeps Siren's polling
   design; not chosen.

## Testing

Layer 1 (software stand-in) runs in `make check`. Layer 2 (Arduino UNO Q) runs over the network from the Mac, or with
ferrofire on the board's own Linux side. Layer 3 is the SOAP rig, by hand, with the shipped example config.

## Settled after the builder check (my calls)

1. **The Arduino is an UNO Q 4GB** (the user's order): a Debian Linux side (Qualcomm QRB2210, quad-core Cortex-A53) and
   an STM32U585 microcontroller side on one board, with networking on the Linux side. So the loopback rig speaks
   **Modbus TCP over the network**: a small server on the board's Linux side serves the microcontroller's pins, reached
   through Arduino's bridge between the two sides. That runs from the Mac (no USB passthrough into Docker needed) and
   exercises the same Modbus TCP path as a LabJack T4. The UNO Q's Linux side is also linux/arm64, so ferrofire itself
   can run on the board for a one-board loop. Real Modbus RTU framing on serial endpoints (the client's serial mode today
   is stock bennu's MBAP-on-serial, which no real RTU speaks) is a separate bead, not part of this design. Exact pins
   (true DAC if the STM32U585's DAC reaches a header pin, else PWM through an RC filter) and the bridge API are checked
   against Arduino's UNO Q documentation by the builder.
2. **Pass thresholds.** `make hil-arduino` passes when a written analog value reads back within 2 % of span on a board
   with a true DAC (5 % through PWM and the RC filter, after the filter settles) and a digital write reads back within
   3 scan periods at p99; it reports p50, p99 and max for both. Part 1's measured delay is reported against Siren's (344
   ms and 54 ms p50) with no hard bar; part 2's target is device input to model value within one tick plus one scan
   period at p99.
3. **Cadence (part 2).** Each device's I/O thread polls at its own `period_ms` (default 20); the tick reads the latest
   input values and hands over the latest output values (latest value wins, an output is written when it changes and,
   for a device with a watchdog, at least every 250 ms). Before the first answered poll an input reads its `initial`
   param (default 0) and `ok` is false; the model starts without waiting.
4. **Port direction.** Ports are named from the block's side: a device input (AIN0, a digital input) is an output port
   of the block (device to model); a device output (DAC0, a digital output) is an input port. One point schema
   (address, table, type `bit | u16 | i16 | u32 | i32 | f32`, word order, `min`/`max`, `safe`) is shared by the part 1
   XML and the part 2 block params; part 1 lands first and fixes it.
5. **Example config.** Pins, tags and scaling come from `~/git/sceptre-phenix-topologies/soap/injects/siren/`; the T4's
   IP address is a marked placeholder (the SOAP rig reaches its T4 over USB today, so it has none).

## Left to the builder

How polled field-device points reach the simulation (provider `WRITE` per point, or the device's `<logic>`); the
config element names for float32 and word order (follow the existing `<max-value>` style); the I/O thread design and
how the engine reads device inputs (a value per port, like a power tag); the exact LabJack register addresses (from
LabJack's published map, cited in the code); the sketch's pin choices; module split.
