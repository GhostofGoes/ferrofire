# The full-set clock: provider CPU with and without `--full-rate` (bead ferrofire-1ij.5)

`ferrofire run` publishing one all-tags endpoint, with the full set every publish and with `--full-rate 2` (the full set spread over 40 publishes).

- **Host:** Apple M5 Max, Docker VM with 18 vCPU, linux/arm64 container `ff-rust:22.04`, release build, loopback UDP.
- **Model:** the 8,112-tag maxrate model (`python3 bench/maxrate/gen.py L 1 50 50 DIR`, its `publish_slices` removed so the all-tags endpoint is the only target; the four `ferrofire.*` health tags ride along).
- **Run:** `ferrofire run MODEL --rate 0.05 --publish udp://127.0.0.1:47777 [--full-rate 2]`, a `ferrofire probe watch` listening, 2 s of warm-up, then the provider's own utime+stime from `/proc/PID/stat` over 10 s (as `docs/bench/max-rate.md` reads it). Three runs each.

| | CPU ticks in 10 s (100/s) | provider CPU % of one core | tags per publish |
|---|---|---|---|
| every publish carries every tag | 34, 35, 35 | 3.4 to 3.5 | 8,116 |
| `--full-rate 2` (N = 40) | 12, 13, 13 | 1.2 to 1.3 | about 203 |

The whole set still goes out once every 2 s. The listener reported 16,696 sequence gaps over the window in the unspread run and none in the spread run; they are the listener's (it is a separate process on the same VM), so the CPU column is the provider's alone.

At the plan's scale (368,756 tags) the same spread sends about 9,200 tags per publish at N = 40, inside the 8,112-tag envelope above.
