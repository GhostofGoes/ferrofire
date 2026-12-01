"""Committed reference for the sparse LU: the case300 Newton Jacobian at the PYPOWER solution, a seeded RHS and scipy splu's solution.

  uv run --python 3.11 --with PYPOWER==5.1.19 --with 'numpy<2' --with 'scipy<1.14' python -I -W ignore tests/golden/gen_lu.py tests/golden/lu

Writes <outdir>/case300.json: n, triplets (row, col, val; the Jacobian assembled by PYPOWER's own dSbus_dV, [dP/dVa dP/dVm; dQ/dVa dQ/dVm]
over pv+pq angles and pq magnitudes), b (seeded numpy RandomState(300)), x = splu(J).solve(b), cond = numpy.linalg.cond(J).
The committed file came from the uv pins above; rerunning in ff-physics (scipy 1.15, numpy 2) gives the same n, nnz and index pattern but values that differ by about 1e-11 (PYPOWER solver noise).
"""
import json, os, sys
import numpy as np
import scipy, scipy.sparse as sp
from scipy.sparse.linalg import splu
from pypower.api import ppoption, runpf, ext2int, makeYbus, makeSbus, bustypes, dSbus_dV
from pypower.case300 import case300
from pypower.idx_bus import VM, VA

r, ok = runpf(case300(), ppoption(VERBOSE=0, OUT_ALL=0, PF_TOL=1e-12, PF_MAX_IT=30))
assert ok
r = ext2int(r)
bus, gen, branch, base = r["bus"], r["gen"], r["branch"], r["baseMVA"]
Ybus, _, _ = makeYbus(base, bus, branch)
ref, pv, pq = bustypes(bus, gen)
V = bus[:, VM] * np.exp(1j * np.pi / 180 * bus[:, VA])
dS_dVm, dS_dVa = dSbus_dV(Ybus, V)
pvpq = np.r_[pv, pq]
J = sp.bmat([[dS_dVa[pvpq, :][:, pvpq].real, dS_dVm[pvpq, :][:, pq].real],
             [dS_dVa[pq, :][:, pvpq].imag, dS_dVm[pq, :][:, pq].imag]], format="csc")
n = J.shape[0]
b = np.random.RandomState(300).uniform(-1, 1, n)
x = splu(J).solve(b)
c = J.tocoo()
json.dump({
    "tool": f"PYPOWER 5.1.19, scipy {scipy.__version__}, numpy {np.__version__}", "n": n, "nnz": int(c.nnz),
    "rows": c.row.tolist(), "cols": c.col.tolist(), "vals": c.data.tolist(),
    "b": b.tolist(), "x": x.tolist(), "cond": float(np.linalg.cond(J.toarray())),
}, open(os.path.join(sys.argv[1], "case300.json"), "w"))
