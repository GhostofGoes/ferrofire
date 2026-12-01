//! The `flow` layout for water diagrams: `layered` over the fluid links with each link's `a` upstream of its `b`, and
//! the signal blocks next to the block they drive (before it) or read (after it).

use super::{
    attach, edges, layered, layered_sized, normalise, right_edge, size, sizes, Direction, Placed,
    BLOCK_H, BLOCK_W, COL_GAP, ROW_GAP,
};
use crate::model::diagram::{block_ports, find_type, Diagram, PortKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One end of a wire: the block, whether the port is a link's `a` (`Some(false)`: its `b`) and whether it is fluid.
type End = (usize, Option<bool>, bool);

fn end(d: &Diagram, by_id: &HashMap<&str, usize>, s: &str) -> Option<End> {
    let (b, port) = s.split_once('.')?;
    let i = *by_id.get(b)?;
    let ports = block_ports(d, &d.blocks[i]).ok()?;
    let fluid = |n: &str| {
        ports
            .iter()
            .any(|(p, k)| p == n && k.kind == PortKind::Fluid)
    };
    let side = (fluid("a") && fluid("b") && matches!(port, "a" | "b")).then(|| port == "a");
    Some((i, side, fluid(port)))
}

/// `(upstream, downstream)` for a wire from `f` to `t`: a link takes water in at `a` and passes it on at `b`; between
/// two other blocks the wire keeps its direction.
fn upstream((f, fs, _): End, (t, ts, _): End) -> (usize, usize) {
    match (fs, ts) {
        (Some(true), _) | (_, Some(false)) => (t, f),
        _ => (f, t),
    }
}

/// The fluid wires among `nodes` as `(upstream, downstream)` block indices. Wires that do not resolve or are not
/// fluid at both ends are dropped.
fn fluid_edges(d: &Diagram, nodes: &[usize]) -> Vec<(usize, usize)> {
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for &i in nodes {
        by_id.entry(d.blocks[i].id.as_str()).or_insert(i);
    }
    (d.wires.iter())
        .filter_map(|w| Some((end(d, &by_id, &w.from)?, end(d, &by_id, &w.to)?)))
        .filter(|(f, t)| f.0 != t.0 && f.2 && t.2)
        .map(|(f, t)| upstream(f, t))
        .collect()
}

/// Positions for `nodes`: the fluid blocks `layered` with room around each for the signal blocks that hang on it,
/// those above (they drive) or below (they read) the block (left or right of it for `Tb`), the rest to the right.
/// The grid (`power`, `frequency`, `ibr` blocks) is never hung on a fluid block: it goes with the rest. One position per
/// node, in block order.
pub fn flow(d: &Diagram, nodes: &[usize], dir: Direction) -> Placed {
    let fe = fluid_edges(d, nodes);
    let ends: BTreeSet<usize> = fe.iter().flat_map(|&(a, b)| [a, b]).collect();
    let fluid: Vec<usize> = ends.into_iter().collect();
    let hangs: Vec<usize> = (nodes.iter().copied())
        .filter(|i| {
            ends_has(&fluid, *i)
                || !matches!(
                    find_type(&d.blocks[*i]).map(|t| t.group),
                    Ok("power" | "frequency" | "ibr")
                )
        })
        .collect();
    let (ax, gap, pitch) = match dir {
        Direction::Lr => (1, ROW_GAP, BLOCK_H + ROW_GAP),
        Direction::Tb => (0, COL_GAP, BLOCK_W + COL_GAP),
    };
    let (above, below) = hanging(d, &hangs, &fluid);
    let ext: Vec<[f64; 2]> = (fluid.iter())
        .map(|&i| {
            let mut s = size(d, &d.blocks[i]);
            s[ax] += (above[i] + below[i]) as f64 * pitch;
            s
        })
        .collect();
    let at = layered_sized(&fluid, &staggered(&fe), dir, ext);
    let mut out: Placed = (fluid.iter().copied().zip(at))
        .map(|(i, mut p)| {
            p[ax] += above[i] as f64 * pitch;
            (i, p)
        })
        .collect();
    attach(d, &hangs, &mut out, |p, s, drives, step| {
        let mut q = p;
        q[ax] = if drives {
            p[ax] - (step + 1) as f64 * pitch
        } else {
            p[ax] + s[ax] + gap + step as f64 * pitch
        };
        q
    });
    if !out.is_empty() {
        normalise(&mut out);
    }
    let done: BTreeSet<usize> = out.iter().map(|&(i, _)| i).collect();
    let rest: Vec<usize> = (nodes.iter().copied())
        .filter(|i| !done.contains(i))
        .collect();
    let right = if out.is_empty() {
        0.0
    } else {
        right_edge(&sizes(d), &out) + COL_GAP
    };
    let at = layered(d, &rest, &edges(d, &rest), dir);
    out.extend(
        rest.into_iter()
            .zip(at)
            .map(|(i, p)| (i, [p[0] + right, p[1]])),
    );
    out.sort_by_key(|&(i, _)| i);
    out
}

/// `fe` plus an ordering edge from each link to the next one fed by the same blocks (spillway, dam, turbine, fill valve
/// and upper gate all leave the upper pool), so parallel links take successive layers, a staircase along the flow
/// axis, instead of one tall column across it.
fn staggered(fe: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ins: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut outs: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &(a, b) in fe {
        outs.entry(a).or_default().insert(b);
        ins.entry(b).or_default().insert(a);
    }
    let mut groups: BTreeMap<&BTreeSet<usize>, Vec<usize>> = BTreeMap::new();
    for (l, i) in &ins {
        if outs.contains_key(l) {
            groups.entry(i).or_default().push(*l);
        }
    }
    let mut out = fe.to_vec();
    out.extend(
        groups
            .values()
            .flat_map(|g| g.windows(2).map(|w| (w[0], w[1]))),
    );
    out
}

fn ends_has(fluid: &[usize], i: usize) -> bool {
    fluid.binary_search(&i).is_ok()
}

/// How many neighbours hang above (they drive) and below (they read) each fluid block, by block index.
fn hanging(d: &Diagram, hangs: &[usize], fluid: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let mut above = vec![0usize; d.blocks.len()];
    let mut below = vec![0usize; d.blocks.len()];
    for (a, b) in edges(d, hangs) {
        match (ends_has(fluid, a), ends_has(fluid, b)) {
            (false, true) => above[b] += 1,
            (true, false) => below[a] += 1,
            _ => {}
        }
    }
    (above, below)
}
