//! The `subsystem` layout: grid (`power`, `frequency`, `ibr`), plant (`water`) and controls (everything else) each get their
//! own layout (`one_line`, `flow`, `layered`), left to right, 200 apart.

use super::{edges, flow, layered, one_line, right_edge, sizes, snap, Direction, Placed};
use crate::model::diagram::{find_type, Diagram};

const REGION_GAP: f64 = 200.0;

/// 0 for the grid, 1 for the plant, 2 for the controls (and for a block of an unknown type).
fn region(d: &Diagram, i: usize) -> usize {
    match find_type(&d.blocks[i]).map(|t| t.group) {
        Ok("power" | "frequency" | "ibr") => 0,
        Ok("water") => 1,
        _ => 2,
    }
}

/// The blocks `ns` of region `r`, laid out with that region's layout, top-left at the origin and on the grid (the
/// `one_line` grid region keeps its exact distances).
fn lay(d: &Diagram, r: usize, ns: &[usize], dir: Direction) -> Placed {
    let snapped = |p: Placed| -> Placed {
        (p.into_iter())
            .map(|(i, q)| (i, [snap(q[0]), snap(q[1])]))
            .collect()
    };
    match r {
        0 => one_line::one_line(d, ns),
        1 => snapped(flow::flow(d, ns, dir)),
        _ => snapped(
            ns.iter()
                .copied()
                .zip(layered(d, ns, &edges(d, ns), dir))
                .collect(),
        ),
    }
}

pub fn subsystem(d: &Diagram, nodes: &[usize], dir: Direction) -> Placed {
    let (mut out, mut left, sz) = (vec![], 0.0, sizes(d));
    for r in 0..3 {
        let ns: Vec<usize> = (nodes.iter().copied())
            .filter(|&i| region(d, i) == r)
            .collect();
        if ns.is_empty() {
            continue;
        }
        let p = lay(d, r, &ns, dir);
        let right = right_edge(&sz, &p);
        out.extend(p.into_iter().map(|(i, q)| (i, [q[0] + left, q[1]])));
        left += right + REGION_GAP;
    }
    out.sort_by_key(|&(i, _)| i);
    out
}
