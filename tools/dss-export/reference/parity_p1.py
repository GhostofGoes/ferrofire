# Settle-it check: exported Y + native restamp (tap / cap / switch) vs OpenDSS, source injection derived ONCE at base.
import sys, os, time
import numpy as np
import opendssdirect as d
from scipy.sparse import csc_matrix, coo_matrix
from scipy.sparse.linalg import splu
master = sys.argv[1]; out = sys.argv[2]; os.chdir(os.path.dirname(master))
d.Text.Command("compile " + os.path.basename(master))
if len(sys.argv) > 3 and sys.argv[3] == "regulated": d.Solution.Solve(); print("regulated base: default solve converged", d.Solution.Converged(), "iters", d.Solution.Iterations())
d.Text.Command("set controlmode=off tolerance=1e-9 maxiterations=2000")
LOWMODEL = (len(sys.argv) > 4 and sys.argv[4]) or "interp"
def solve():
    d.Solution.Solve(); assert d.Solution.Converged(), "oracle not converged"
    v = np.array(d.Circuit.YNodeVArray()); return v[0::2] + 1j * v[1::2]
def getY():
    da, ia, pa = d.YMatrix.getYsparse(); n = len(pa) - 1
    return csc_matrix((np.asarray(da), np.asarray(ia), np.asarray(pa)), shape=(n, n))
Vd = solve()
order = [s.upper() for s in d.Circuit.YNodeOrder()]; ix = {s: i for i, s in enumerate(order)}; n = len(order)
def same_order(): assert [s.upper() for s in d.Circuit.YNodeOrder()] == order, "node order changed"
# loads
loads = []; d.Loads.First()
while True:
    d.Circuit.SetActiveElement("Load." + d.Loads.Name())
    loads.append((d.CktElement.BusNames()[0].split('.')[0].upper(), list(d.CktElement.NodeOrder()), d.Loads.kW(), d.Loads.kvar(), d.Loads.kV(), d.Loads.Vminpu(), d.Loads.Vmaxpu()))
    if not d.Loads.Next() > 0: break
A = np.array([ix.get("%s.%d" % (b, no[0]), -1) if no[0] else -1 for b, no, *_ in loads])
B = np.array([ix.get("%s.%d" % (b, no[1]), -1) if len(no) > 1 and no[1] else -1 for b, no, *_ in loads])
S = np.array([(l[2] + 1j * l[3]) * 1e3 for l in loads]); Vn = np.array([l[4] * 1e3 for l in loads])
Vmin = np.array([l[5] for l in loads]); Vmax = np.array([l[6] for l in loads]); Yeq = np.conj(S) / Vn**2
def comp(V):
    va = np.where(A >= 0, V[A], 0); vb = np.where(B >= 0, V[B], 0); v = va - vb; m = np.abs(v) / Vn
    il = np.conj(S / np.where(v == 0, 1, v))
    if LOWMODEL == "interp":   # OpenDSS DoConstantPQLoad: linear |I| between Vlowpu (0.5) and Vminpu, constant Z below Vlowpu
        vm = np.maximum(np.abs(v), 1e-9); ilow = Yeq * (0.5 * Vn); i95 = Yeq / Vmin**2 * (Vmin * Vn); m95 = (i95 - ilow) / (Vmin * Vn - 0.5 * Vn)
        il = np.where(m < Vmin, (ilow + m95 * (vm - 0.5 * Vn)) / vm * v, il); il = np.where(m <= 0.5, Yeq * v, il)
    else: il = np.where(m < Vmin, Yeq / Vmin**2 * v, il)
    il = np.where(m > Vmax, Yeq / Vmax**2 * v, il)
    ic = Yeq * v - il; I = np.zeros(n, dtype=complex)
    np.add.at(I, A[A >= 0], ic[A >= 0]); np.add.at(I, B[B >= 0], -ic[B >= 0]); return I, int((m < Vmin).sum())
Y0 = getY(); res = Y0 @ Vd - comp(Vd)[0]; top3 = np.argsort(-np.abs(res))[:3]
Isrc = np.zeros(n, dtype=complex); Isrc[top3] = res[top3]          # derived once, reused for every event
print("LOWMODEL", LOWMODEL, "loads below vmin at base", comp(Vd)[1], "min load V pu %.4f" % float(np.min(np.abs(np.where(A>=0,Vd[A],0)-np.where(B>=0,Vd[B],0))/Vn)))
print("source nodes", [order[i] for i in top3], "residual elsewhere max %.2e A" % np.abs(np.delete(res, top3)).max())
def fp(Y, V0, tol, maxit=2000):
    lu = splu(Y.tocsc(), permc_spec="MMD_AT_PLUS_A"); V = V0.copy()
    for k in range(1, maxit + 1):
        Vx = lu.solve(Isrc + comp(V)[0]); err = np.max(np.abs(Vx - V) / np.maximum(np.abs(Vx), 1.0)); V = Vx
        if not np.isfinite(err): return V, -k, lu
        if err < tol: return V, k, lu
    return V, -maxit, lu
def verr(V, Vo):   # per-unit of each node's own oracle magnitude; dead nodes in volts/7200
    return float(np.max(np.abs(V - Vo) / np.maximum(np.abs(Vo), 100.0)))
def yprim():       # active element: (global index per conductor (-1 = ground), dense Yprim)
    nt = d.CktElement.NumTerminals(); nc = d.CktElement.NumConductors(); no = list(d.CktElement.NodeOrder()); bn = d.CktElement.BusNames()
    g = [ix["%s.%d" % (bn[k // nc].split('.')[0].upper(), no[k])] if no[k] else -1 for k in range(nt * nc)]
    y = np.array(d.CktElement.YPrim()); y = (y[0::2] + 1j * y[1::2]).reshape(nt * nc, nt * nc); return np.array(g), y
def stamp(Y, g, dy):
    m = g >= 0; r, c = np.meshgrid(g[m], g[m], indexing="ij")
    return (Y + coo_matrix((dy[np.ix_(m, m)].ravel(), (r.ravel(), c.ravel())), shape=(n, n))).tocsc()
def ydiff(Ya, Yb):
    D = (Ya - Yb).tocoo(); 
    if D.nnz == 0: return 0.0, set()
    a = np.abs(D.data); k = a > 1e-9 * abs(Yb).max()
    return float(a.max()), set(D.row[k]) | set(D.col[k])
def event(name, Ybefore, Vbefore, Ynative):
    Vo = solve(); same_order(); Yx = getY()
    dmax, _ = ydiff(Ynative, Yx); _, changed = ydiff(Yx, Ybefore)
    V1, k1, _ = fp(Yx, Vbefore, 1e-9); V2, k2, lu = fp(Ynative, Vbefore, 1e-9); _, k4, _ = fp(Ynative, Vbefore, 1e-4)
    ud = np.abs(lu.U.diagonal()); dead = int((np.abs(Vo) < 1.0).sum()); low = comp(Vo)[1]
    row = dict(ev=name, ynat_vs_export_maxabs=dmax, y_scale=float(abs(Yx).max()), changed_nodes=len(changed), verr_exportY=verr(V1, Vo), verr_nativeY=verr(V2, Vo),
               it_1e9=k2, it_1e4=k4, dead=dead, loads_below_vmin=low, pivratio=float(ud.min() / ud.max()), dVmax_pu=float(np.max(np.abs(np.abs(Vo) - np.abs(Vbefore)) / np.maximum(np.abs(Vbefore), 100.0))))
    return row, Yx, Vo
rows = []; QUIET = True
def show(r): print({k: (("%.2e" % v) if isinstance(v, float) else v) for k, v in r.items()}, flush=True)
# ---- taps: every regulator one step up; native = scale winding-2 rows/cols of the base Yprim by t_old/t_new
regs = []; d.RegControls.First()
while True:
    regs.append(d.RegControls.Transformer())
    if not d.RegControls.Next() > 0: break
Ycur, Vcur = Y0, Vd
for tname in regs:
    d.Transformers.Name(tname); d.Transformers.Wdg(2); t0 = d.Transformers.Tap(); t1 = t0 + 0.00625 * (1 if t0 < 1.09 else -1)
    d.Circuit.SetActiveElement("Transformer." + tname); g, y0 = yprim(); nc = d.CktElement.NumConductors()
    sc = np.ones(len(g)); sc[nc:2 * nc] = t0 / t1; ynat = y0 * np.outer(sc, sc)
    d.Transformers.Name(tname); d.Transformers.Wdg(2); d.Transformers.Tap(t1)
    r, Ycur2, Vcur2 = event("tap " + tname, Ycur, Vcur, stamp(Ycur, g, ynat - y0))
    d.Circuit.SetActiveElement("Transformer." + tname); _, y1 = yprim(); r["yprim_scaling_relerr"] = float(np.abs(ynat - y1).max() / np.abs(y1).max())
    rows.append(r); QUIET or show(r); Ycur, Vcur = Ycur2, Vcur2
# ---- capacitors: open each; native = subtract its Yprim
caps = list(d.Capacitors.AllNames())
for c in caps:
    d.Circuit.SetActiveElement("Capacitor." + c); g, y0 = yprim()
    d.Capacitors.Name(c); d.Capacitors.States([0] * d.Capacitors.NumSteps())
    r, Ycur, Vcur = event("cap open " + c, Ycur, Vcur, stamp(Ycur, g, -y0)); rows.append(r); QUIET or show(r)
for c in caps:
    d.Capacitors.Name(c); d.Capacitors.States([1] * d.Capacitors.NumSteps())
Vcur = solve(); Ycur = getY()
# ---- switches: open each enabled switch line, compare, close again; native = subtract the closed line's Yprim
sw = []; d.Lines.First()
while True:
    if d.Lines.IsSwitch(): sw.append(d.Lines.Name())
    if not d.Lines.Next() > 0: break
worstY = None
for s in sw:
    d.Circuit.SetActiveElement("Line." + s)
    if not d.CktElement.Enabled(): continue
    g, y0 = yprim(); d.CktElement.Open(1, 0)
    try:
        r, Yx, Vo = event("sw open " + s, Ycur, Vcur, stamp(Ycur, g, -y0))
        d.Circuit.SetActiveElement("Line." + s); _, yo = yprim(); r["open_yprim_maxabs"] = float(np.abs(yo).max())
        # reclose from the open state (cold pickup of the section): native iteration count
        _, kc, _ = fp(Ycur, Vo, 1e-4); r["reclose_it_1e4"] = kc
        rows.append(r); QUIET or show(r)
        if worstY is None or r["dead"] > worstY[0]: worstY = (r["dead"], s, Yx)
    except AssertionError as e: print("sw", s, "ASSERT", e)
    d.Circuit.SetActiveElement("Line." + s); d.CktElement.Close(1, 0); solve()
import json; json.dump(rows, open(os.path.join(out, "p1-%s-%s.json" % (sys.argv[3], LOWMODEL)), "w"))
for kind in ("tap", "cap", "sw"):
    rr = [r for r in rows if r["ev"].startswith(kind)]
    print("SUMMARY", kind, "n=%d" % len(rr), "max Ynat-vs-export %.2e (Y scale %.2e)" % (max(r["ynat_vs_export_maxabs"] for r in rr), rr[0]["y_scale"]),
          "max verr exportY %.2e nativeY %.2e" % (max(r["verr_exportY"] for r in rr), max(r["verr_nativeY"] for r in rr)),
          "iters@1e-4 min/max %d/%d" % (min(r["it_1e4"] for r in rr), max(r["it_1e4"] for r in rr)), "iters@1e-9 max %d" % max(abs(r["it_1e9"]) for r in rr),
          "max loads<vmin %d" % max(r["loads_below_vmin"] for r in rr), "reclose it max %s" % max(r.get("reclose_it_1e4", 0) for r in rr),
          "changed nodes max %d" % max(r["changed_nodes"] for r in rr), "max dead %d" % max(r["dead"] for r in rr), "min pivratio %.2e" % min(r["pivratio"] for r in rr))
# save the worst dead-section Y (real 2n form triplets) for the Rust LU
Yw = worstY[2].tocoo(); np.savetxt(os.path.join(out, "Y_swopen_worst.txt"), np.c_[Yw.row, Yw.col, Yw.data.real, Yw.data.imag], fmt="%d %d %.17g %.17g", header="%d %s dead=%d" % (n, worstY[1], worstY[0]))
