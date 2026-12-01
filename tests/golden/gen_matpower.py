"""MATPOWER's own case9 power-flow solution, from the file its test suite compares against (BSD-licensed, committed).

  uv run --python 3.11 --with scipy==1.17.1 --with numpy==2.4.6 python -I -W ignore tests/golden/gen_matpower.py tests/golden/committed

The manual prints no solved case9 (the spec said the data folder; the file is lib/t/soln9_pf.mat). Pinned to the MATPOWER
8.1 tag commit, SHA-256 checked, downloaded into its own empty directory target/matpower/. The file solves MATPOWER's
t_case9_pf: PYPOWER's case9 with bus 3 renumbered 30 and the generators listed as buses 1, 30, 2. Rows are put back into
PYPOWER case9 order (bus 30 -> 3, gens by bus 1, 2, 3; branches already in case9 order), so the JSON has the same eight
columns and external order as the generated goldens.
"""
import hashlib, json, os, sys, urllib.request
import scipy.io

COMMIT = "1a828c7af590714499284e36ee9c81273388c594"  # tag 8.1
URL = f"https://raw.githubusercontent.com/MATPOWER/matpower/{COMMIT}/lib/t/soln9_pf.mat"
SHA256 = "ffa8e28cb1fc0e2b60ea52f21de40c8b15353ff37b7aaa97f93501ca514d126d"
out = sys.argv[1]
d = "target/matpower"
os.makedirs(d, exist_ok=True)
p = os.path.join(d, "soln9_pf.mat")
if not os.path.exists(p):
    open(p, "wb").write(urllib.request.urlopen(URL).read())
assert hashlib.sha256(open(p, "rb").read()).hexdigest() == SHA256, "soln9_pf.mat changed"
m = scipy.io.loadmat(p)
bus, gen, br = m["bus_soln"], m["gen_soln"], m["branch_soln"]
BUS_I, VM, VA, GEN_BUS, PG, QG = 0, 7, 8, 0, 1, 2
F_BUS, T_BUS, PF, QF, PT, QT = 0, 1, 13, 14, 15, 16
ren = lambda b: 3 if int(b) == 30 else int(b)
assert [ren(b) for b in bus[:, BUS_I]] == list(range(1, 10))
assert [(ren(r[F_BUS]), ren(r[T_BUS])) for r in br] == [(1, 4), (4, 5), (5, 6), (3, 6), (6, 7), (7, 8), (8, 2), (8, 9), (9, 4)]
g = sorted(gen, key=lambda r: ren(r[GEN_BUS]))
json.dump({
    "tool": "MATPOWER 8.1 lib/t/soln9_pf.mat @" + COMMIT[:12],
    "url": URL, "sha256": SHA256, "success": 1,
    "VM": bus[:, VM].tolist(), "VA": bus[:, VA].tolist(),
    "PG": [r[PG] for r in g], "QG": [r[QG] for r in g],
    "PF": br[:, PF].tolist(), "QF": br[:, QF].tolist(), "PT": br[:, PT].tolist(), "QT": br[:, QT].tolist(),
}, open(os.path.join(out, "case9_matpower.json"), "w"))
