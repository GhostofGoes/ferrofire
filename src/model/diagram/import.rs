//! Import of a MATPOWER/PYPOWER case as a version 2 diagram of power blocks: one bus block per bus, a line or
//! transformer per branch with a breaker on it, a generator and a load per device, wired and laid out on a grid.
// ponytail: bus shunts (gs, bs), a transformer's charging b, offline branches or generators, isolated buses and a
// baseMVA other than 100 are not carried over; `warnings` reports them. Add block params when a case needs it.

use super::{Block, Diagram, Param, Wire};
use crate::power::case::{self, Case};
use std::collections::{BTreeMap, HashMap};

const GRID: f64 = 240.0;

fn block(id: &str, ty: &str, at: [f64; 2], params: &[(&str, Param)]) -> Block {
    Block {
        id: id.to_string(),
        ty: ty.to_string(),
        params: (params.iter())
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect::<BTreeMap<_, _>>(),
        at: Some(at),
    }
}

fn wire(a: &str, b: &str) -> Wire {
    Wire {
        from: a.to_string(),
        to: b.to_string(),
    }
}

fn n(x: f64) -> Param {
    Param::Num(x)
}

/// Only the parameters that differ from the block's default.
fn nonzero<'a>(p: &[(&'a str, f64)]) -> Vec<(&'a str, Param)> {
    (p.iter().filter(|(_, v)| *v != 0.0))
        .map(|(k, v)| (*k, n(*v)))
        .collect()
}

/// `base`, then `base_2`, `base_3`, ... for repeats (parallel branches, a second generator on a bus).
fn unique(seen: &mut HashMap<String, usize>, base: String) -> String {
    let c = seen.entry(base.clone()).or_insert(0);
    *c += 1;
    if *c == 1 {
        base
    } else {
        format!("{base}_{c}")
    }
}

fn bus_type(t: f64) -> &'static str {
    match t {
        case::REF => "slack",
        case::PV => "pv",
        _ => "pq",
    }
}

type Pos = HashMap<i64, [f64; 2]>;

#[derive(Default)]
struct Out {
    blocks: Vec<Block>,
    wires: Vec<Wire>,
    seen: HashMap<String, usize>,
}

impl Out {
    fn add(&mut self, b: Block, wire_to_bus: Option<(i64, &str)>) {
        if let Some((bus, port)) = wire_to_bus {
            self.wires
                .push(wire(&format!("bus_{bus}.t"), &format!("{}.{port}", b.id)));
        }
        self.blocks.push(b);
    }
}

/// A bus block per live bus, and a load block where it has demand; returns their grid positions.
fn buses(case: &Case, out: &mut Out) -> Pos {
    let live: Vec<_> = (case.bus.iter())
        .filter(|b| b[case::BUS_TYPE] != case::NONE)
        .collect();
    let cols = (live.len() as f64).sqrt().ceil().max(1.0) as usize;
    let mut pos = Pos::new();
    for (i, b) in live.iter().enumerate() {
        let num = b[case::BUS_I] as i64;
        let at = [(i % cols) as f64 * GRID, (i / cols) as f64 * GRID];
        pos.insert(num, at);
        let mut p = nonzero(&[("base_kv", b[case::BASE_KV]), ("va", b[case::VA])]);
        p.extend([
            ("number", n(num as f64)),
            ("type", Param::Text(bus_type(b[case::BUS_TYPE]).into())),
            ("vm", n(b[case::VM])),
            // MATPOWER bus columns 12 and 13: VMAX, VMIN
            ("vmax", n(b[11])),
            ("vmin", n(b[12])),
        ]);
        out.add(block(&format!("bus_{num}"), "bus", at, &p), None);
        if b[case::PD] != 0.0 || b[case::QD] != 0.0 {
            let p = nonzero(&[("p_mw", b[case::PD]), ("q_mvar", b[case::QD])]);
            let l = block(
                &format!("load_{num}"),
                "load",
                [at[0] + 80.0, at[1] + 90.0],
                &p,
            );
            out.add(l, Some((num, "t")));
        }
    }
    pos
}

fn generators(case: &Case, pos: &Pos, out: &mut Out) {
    for g in case.gen.iter().filter(|g| g[case::GEN_STATUS] > 0.0) {
        let bus = g[case::GEN_BUS] as i64;
        let Some(at) = pos.get(&bus) else { continue };
        let id = unique(&mut out.seen, format!("gen_{bus}"));
        let mut p = nonzero(&[
            ("pg", g[case::PG]),
            ("qg", g[case::QG]),
            ("pmin", g[case::PMIN]),
            ("pmax", g[case::PMAX]),
            ("qmin", g[case::QMIN]),
            ("qmax", g[case::QMAX]),
        ]);
        p.push(("vg", n(g[case::VG])));
        let b = block(&id, "generator", [at[0] - 80.0, at[1] + 90.0], &p);
        out.add(b, Some((bus, "t")));
    }
}

fn branches(case: &Case, pos: &Pos, out: &mut Out) {
    for r in case.branch.iter().filter(|r| r[case::BR_STATUS] > 0.0) {
        let (f, t) = (r[case::F_BUS] as i64, r[case::T_BUS] as i64);
        let (Some(pf), Some(pt)) = (pos.get(&f), pos.get(&t)) else {
            continue;
        };
        let xfmr = r[case::TAP] != 0.0 || r[case::SHIFT] != 0.0;
        let kind = if xfmr { "transformer" } else { "line" };
        let key = unique(&mut out.seen, format!("{f}_{t}"));
        let id = format!("{kind}_{key}");
        let mid = [(pf[0] + pt[0]) / 2.0, (pf[1] + pt[1]) / 2.0 + 40.0];
        let mut p = vec![("r", n(r[case::BR_R])), ("x", n(r[case::BR_X]))];
        p.extend(nonzero(&[("rate", r[case::RATE_A])]));
        p.extend(if xfmr {
            nonzero(&[("tap", r[case::TAP]), ("shift", r[case::SHIFT])])
        } else {
            nonzero(&[("b", r[case::BR_B])])
        });
        out.add(block(&id, kind, mid, &p), None);
        out.wires
            .push(wire(&format!("bus_{f}.t"), &format!("{id}.a")));
        out.wires
            .push(wire(&format!("{id}.b"), &format!("bus_{t}.t")));
        let br = block(
            &format!("breaker_{key}"),
            "breaker",
            [mid[0], mid[1] - 80.0],
            &[("on", Param::Text(id))],
        );
        out.add(br, None);
    }
}

/// What `import_case` leaves out of this case, one line each; empty when the diagram is the same network.
pub fn warnings(case: &Case) -> Vec<String> {
    let mut w = vec![];
    let mut add = |n: usize, what: &str| {
        if n > 0 {
            w.push(format!("warning: import-case drops {n} {what}"));
        }
    };
    add(
        case.bus
            .iter()
            .filter(|b| b[case::GS] != 0.0 || b[case::BS] != 0.0)
            .count(),
        "bus shunt(s) (gs/bs)",
    );
    add(
        case.bus
            .iter()
            .filter(|b| b[case::BUS_TYPE] == case::NONE)
            .count(),
        "isolated bus(es)",
    );
    add(
        case.gen
            .iter()
            .filter(|g| g[case::GEN_STATUS] <= 0.0)
            .count(),
        "offline generator(s)",
    );
    add(
        case.branch
            .iter()
            .filter(|r| r[case::BR_STATUS] <= 0.0)
            .count(),
        "offline branch(es)",
    );
    add(
        case.branch
            .iter()
            .filter(|r| (r[case::TAP] != 0.0 || r[case::SHIFT] != 0.0) && r[case::BR_B] != 0.0)
            .count(),
        "transformer charging susceptance(s)",
    );
    if case.base_mva != 100.0 {
        w.push(format!(
            "warning: import-case ignores baseMVA {} (assumes 100)",
            case.base_mva
        ));
    }
    w
}

pub fn import_case(case: &Case) -> Diagram {
    let mut out = Out::default();
    let pos = buses(case, &mut out);
    generators(case, &pos, &mut out);
    branches(case, &pos, &mut out);
    Diagram {
        version: 2,
        dt: 0.1,
        substeps: None,
        params: vec![],
        blocks: out.blocks,
        wires: out.wires,
        publish: None,
    }
}
