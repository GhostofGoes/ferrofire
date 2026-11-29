# The field device bridging a LabJack T4: delay

Part 1 of the hardware-in-the-loop bridge ([hil.md](../../hil.md)). 300 samples per direction, `ferrofire run` publishing every 0.1 s
(model step 0.05 s), the shipped `examples/hil/soap-labjack-t4.xml` (20 ms scan, 10 ms cycle) against the fake T4 on 127.0.0.1
(`tests/common/fake_labjack.rs`; no real T4 is involved, so a real device's own response time is not in these numbers). Host: Docker
Desktop's Linux VM (arm64) on an Apple Silicon Mac, one test process, nothing else running. Rerun:
`cargo test --test hil_fd -- --ignored --nocapture --test-threads=1` (about 2 min).

| Direction | ferrofire field device (p50 / p99 / max) | Siren (`make siren-check`, p50) |
|---|---|---|
| T4 input (AIN0 changes) to the model's published value | 79.4 / 139.0 / 148.7 ms | 344 ms |
| Model write (REP `WRITE`) to the T4 output (DAC0) | 64.3 / 117.9 / 1752 ms | 54 ms |

Input to the model is 4.3 times faster at p50 than Siren: the 0.5 s poll is gone, leaving the 20 ms scan, the logic cycle, the REQ to
the model, the model's next step and, for the datagram, the wait for the next 0.1 s publish.

Model to output is not faster, and 10 ms slower at p50: nearly all of it is the publish period (a write is applied at the next step,
and the field device only learns of it from the next publish, about half a period later), and the field device adds its cycle (up to
10 ms to see the new tag value) and write-down (up to 10 ms more). Siren has no such stages. With a 20 ms cycle-time the same run gave
71.6 ms p50 (and 99.3 ms p50 on input), so the cycle-time is worth keeping small. The 1752 ms maximum was one sample of the 300 (the next
slowest is 118 ms); it is not repeated in the other runs here (111 to 190 ms maxima) and its cause is unexplained (a host VM stall is a guess, not measured).

The fake T4's register addresses (AIN 0, DAC 1000, FIO 2000+) are our reading of LabJack's map, not machine-checked against the live page or `ljm_constants.json`: confirm them against a real T4 before relying on these figures or the example config.
Going below the publish period needs the model to talk to the device itself: part 2 (hardware devices in the model).
