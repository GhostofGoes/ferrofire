"""Independent ODE references for the lowered signal blocks and the swing-governor, committed under tests/golden/ode.

  docker run --rm --platform linux/arm64 -v $PWD:/src -w /src ff-physics:22.04 sh -c \
    'pip install -q --target /tmp/p control==0.10.2 scipy==1.15.3 numpy==2.2.6; python3 -I -W ignore tests/golden/gen_ode.py tests/golden/ode'

The packages are installed in a throwaway container (not baked into ff-physics:22.04); `python -I` ignores PYTHONPATH, so the
script puts $FF_PYPATH (default /tmp/p) on sys.path itself. Committed output, regenerate only to change a case.
Writes <outdir>/<name>.json: {tool, dt, t, u: ["step","ramp"], y: {step: [...], ramp: [...]}, params}, sampled every dt to 10 s.
Blocks: control.forced_response on the transfer function; swing_governor: solve_ivp DOP853 at rtol 1e-12, atol 1e-14.
"""
import json, os, sys
sys.path.insert(0, os.environ.get("FF_PYPATH", "/tmp/p"))
import numpy as np
import control
import scipy
from scipy.integrate import solve_ivp

out = sys.argv[1]
TOOL = f"python-control {control.__version__}, scipy {scipy.__version__}, numpy {np.__version__}"
DT, T_END = 0.01, 10.0
t = np.round(np.arange(0, int(round(T_END / DT)) + 1) * DT, 10)
s = control.tf("s")


def forced(g, u):
    _, y = control.forced_response(g, t, u)
    return np.asarray(y).ravel()


def dump(name, params, y, **extra):
    json.dump({"tool": TOOL, "dt": DT, "t": t.tolist(), "u": list(y), "y": {k: v.tolist() for k, v in y.items()},
               "params": params, **extra}, open(os.path.join(out, name + ".json"), "w"))


def blocks(name, params, g):
    y = {"step": forced(g, np.ones_like(t)), "ramp": forced(g, t)}
    dump(name, params, y)
    return y


k, tt = 2.0, 0.7
y = blocks("lag", {"k": k, "t": tt}, k / (tt * s + 1))
want = k * (t - tt + tt * np.exp(-t / tt))  # the analytic ramp response guards forced_response's input interpolation
assert np.abs(y["ramp"] - want).max() < 1e-9, np.abs(y["ramp"] - want).max()
t1, t2 = 0.3, 1.1
blocks("lead_lag", {"t1": t1, "t2": t2}, (t1 * s + 1) / (t2 * s + 1))
kp, ki, kd, tf = 1.5, 0.8, 0.4, 0.2
blocks("pid", {"kp": kp, "ki": ki, "kd": kd, "tf": tf}, kp + ki / s + kd * s / (tf * s + 1))
blocks("integrator", {"k": 1.5}, 1.5 / s)

# swing + governor after a 20 MW step in electrical power, both in the deviation from the balanced point:
# dw' = ((pm - dP)/base - D dw)/(2H), pm' = (-(rating/R) dw - pm)/Tg
H, D, rating, R, Tg, base, dP = 8.0, 1.0, 200.0, 0.05, 0.5, 100.0, 20.0
sol = solve_ivp(lambda _, x: [((x[1] - dP) / base - D * x[0]) / (2 * H), (-(rating / R) * x[0] - x[1]) / Tg],
                (0, T_END), [0.0, 0.0], method="DOP853", t_eval=t, rtol=1e-12, atol=1e-14)
assert sol.success
dump("swing_governor", {"h": H, "d": D, "rating_mw": rating, "r": R, "tg": Tg, "base_mw": base, "dp_mw": dP},
     {"dw": sol.y[0], "pm": sol.y[1]})
