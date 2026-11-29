# Arduino UNO Q loopback: round trips

`make hil-arduino-fake` (see [hil.md](../../hil.md)): `models/hil-loopback.yaml` (model step 2 ms, scan 20 ms) with ferrofire's release build against the
software fake of the board (`bench/hil/fake_unoq.py`, which runs the board's own Modbus server code), everything on 127.0.0.1 in Docker Desktop's Linux
VM (arm64) on an Apple Silicon Mac. 63 analog samples (11 ramp steps up and 10 down, 3 reps) and 100 digital toggles per leg. **There is no board here:
these figures show the check and the server work, and bound the part of the loop that is ferrofire and the Modbus server; the real board's Bridge hop
and network are not in them.**

| Leg | Analog read-back error | Analog round trip p50 / p99 / max | Digital round trip p50 / p99 / max (limit 60 ms p99) |
|---|---|---|---|
| fake, ferrofire and check in one container | 0.01 % of span | 14.9 / 30.7 / 30.7 ms | 21.1 / 26.0 / 26.0 ms |
| fake, ferrofire in its own container (the Jetson's shape) | 0.01 % of span | 14.5 / 27.2 / 27.2 ms | 21.3 / 28.6 / 28.6 ms |
| fake with its DAC 5 % of span off (negative control) | check fails, as it should | | |
| fake in `--pwm` mode (2-stage RC lag), `--pwm` check | 0.01 % of span (limit 5 %) | 32.6 / 51.7 / 51.7 ms | 12.5 / 30.7 / 30.7 ms |

Rerun: `make hil-arduino-fake` (about 1 minute). Run to run the digital p99 moved between 26 and 35 ms.

## The board (the user fills this in)

`make hil-arduino HOST=<board ip>` from the Mac, and for the Jetson `arduino_check.py --uno <board ip>:502 --ferrofire-bin ./ferrofire` on the Jetson.
Paste the four lines of its output here, with the date, the wiring (true DAC or PWM) and the network (Wi-Fi, USB, wired):

| Setup | Analog read-back error | Analog round trip | Digital round trip |
|---|---|---|---|
| Mac, true DAC | | | |
| Jetson, true DAC | | | |
