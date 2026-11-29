# Sparse LU trial (ferrofire-1ij.3, spec Settled 8 gate)

Host: Apple M5 Max, 18 cores, ff-rust:22.04 container, linux/arm64, `cargo test --release`.
Trial: `cargo test --release --test lu -- --ignored lu_feeder_scale --nocapture` (about 1.2 s of test time once
built; the work itself, writing, tests and mutation, took one session, well inside the 2-day stop rule).

Matrix: 8,531 complex nodes expanded to 17,062 reals (`[[G, -B], [B, G]]`), one run on a synthetic radial
3-phase feeder and one on the real 8500's Y matrix (`Y.txt`, the `export_y.sh` row), which `sh bench/ieee8500/export_y.sh` has OpenDSS write to
`target/ieee8500/Y.txt` (the test reads it, or `FF_Y8500`, and fails when it is missing).

| input | n | nnz(A) | order | refactor p50 / p99 / max (50 runs) | solve p50 / p99 / max (500 runs) | nnz(L+U) | rel. residual |
|---|---|---|---|---|---|---|---|
| synthetic | 17062 | 238,748 | 236 ms | 4.64 / 6.73 / 6.73 ms | 0.268 / 0.449 / 3.68 ms | 297,188 | 2.6e-14 |
| `export_y.sh` Y.txt | 17062 | 185,036 | 226 ms | 3.86 / 4.28 / 4.28 ms | 0.217 / 0.317 / 0.687 ms | 217,292 | 2.1e-10 |

Gate (refactor p50 <= 10 ms, solve p50 <= 0.5 ms, residual <= 1e-9): PASS on both inputs. The test asserts only the
residual (`rel < 1e-9`); timing is host-dependent, so the two p50 limits are read off the printed numbers by whoever runs the
trial, not asserted.

The `export_y.sh` row was regenerated on 2026-11-28 (it replaces an earlier row, nnz(L+U) 217,466 and residual 1.65e-10,
that came from an uncommitted Y.txt, probably a different tap state: `export_y.py` runs a default `Solve()`, so the controls
move taps before Y is written). To reproduce: `sh bench/ieee8500/export_y.sh`, then
`cargo test --release --test lu -- --ignored lu_feeder_scale --nocapture` in the ff-rust container. nnz(A), nnz(L+U) and the
residual are deterministic; the times vary run to run.
Ordering runs once per topology (about a quarter of a second); only `refactor` and `solve` sit on the tick path.
