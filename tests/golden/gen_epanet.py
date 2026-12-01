"""EPANET reference for two tanks joined by a throttle control valve (TCV), committed under tests/golden/epanet.

  uv run --python 3.11 --with wntr==1.5.0 --with six --with numpy --with scipy --with pandas --with networkx \
    --with matplotlib python -I -W ignore tests/golden/gen_epanet.py tests/golden/epanet

wntr 1.5.0 ships the EPANET 2.2.0 toolkit (ENgetversion = 20200); both are written into the JSON and the Rust test asserts them.
Hydraulic step 1 s, report step 60 s, 1 h. A TCV loses `K v^2 / 2g` with v = Q / A_valve (EPANET's constant is 0.02517 = 8 / (pi^2 g) in ft, so g = 32.2037 ft/s2).
EPANET steps tank levels explicitly (Euler) with a hydraulic step of at least 1 s (the .inp clock has whole seconds). EPANET needs one junction, so a dead-end
junction hangs off tank 2 on a pipe with no demand; it carries no flow. Output: {tool, epanet, units, tanks, valve, t, l1, l2, q}.
"""
import ctypes, json, math, os, sys, tempfile
import wntr

out = sys.argv[1]
lib = ctypes.CDLL(os.path.join(os.path.dirname(wntr.__file__), "epanet/libepanet/darwin-arm/libepanet2.dylib"))
v = ctypes.c_int()
lib.ENgetversion(ctypes.byref(v))
T1 = dict(elev=2.0, init=8.0, diameter=60.0)
T2 = dict(elev=0.0, init=1.5, diameter=40.0)
VALVE = dict(diameter=0.4, k=15.0)

wn = wntr.network.WaterNetworkModel()
for name, t in (("T1", T1), ("T2", T2)):
    wn.add_tank(name, elevation=t["elev"], init_level=t["init"], min_level=0, max_level=10, diameter=t["diameter"])
wn.add_valve("V", "T1", "T2", diameter=VALVE["diameter"], valve_type="TCV", minor_loss=0.0, initial_setting=VALVE["k"])
wn.add_junction("J", base_demand=0, elevation=0)
wn.add_pipe("P", "T2", "J", length=1, diameter=0.3, roughness=100, minor_loss=0)
t = wn.options.time
t.duration, t.hydraulic_timestep, t.report_timestep, t.pattern_timestep = 3600, 1, 60, 3600
r = wntr.sim.EpanetSimulator(wn).run_sim(file_prefix=os.path.join(tempfile.mkdtemp(), "t"))
lvl = r.node["pressure"]  # tank pressure = head above the tank bottom = level (m)
json.dump(
    {
        "tool": f"wntr {wntr.__version__}",
        "epanet": v.value,
        "units": "m, m3/s",
        "tanks": {"T1": T1, "T2": T2},
        "valve": VALVE,
        "t": [float(x) for x in lvl.index],
        "l1": lvl["T1"].tolist(),
        "l2": lvl["T2"].tolist(),
        "q": r.link["flowrate"]["V"].tolist(),
    },
    open(os.path.join(out, "two_tanks_tcv.json"), "w"),
)
