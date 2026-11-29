# Panel parity prototype (reference only)

`parity_p1.py` is the power engineer's settle-it script from the IEEE 8500 panel (2026-11-26), copied unchanged from
the scratch directory it ran in. It is not run by any test and not shipped; it records how the panel matched OpenDSS to
1e-9 pu from an exported matrix:

- loads sit inside OpenDSS's Y as `Yeq = conj(S) / Vn^2`; each iteration injects the compensation current
  `Yeq * v - I_load(v)` (OpenDSS load model 1, `interp`: linear current between Vlowpu 0.5 and Vminpu, constant
  impedance below Vlowpu and above Vmaxpu);
- the source enters as a Norton current, derived once at base as the residual `Y V - comp(V)` at the source nodes;
- the base state is the regulated one (a default `Solve()` lets the controls move taps), then `controlmode=off`;
- a tap step scales the winding-2 rows and columns of the regulator's base Yprim by `t_old / t_new`; a capacitor or a
  switch open subtracts its Yprim;
- convergence is `max |dV| / max(|V|, 1 V) < tol`.

`p1-regulated-interp.json` is its result: 12 tap steps, 10 capacitor opens and 38 switch opens, with the worst voltage
error against OpenDSS and the iteration counts.
