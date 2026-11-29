//! The `force` layout: Fruchterman-Reingold from the current positions, as a cleanup.

use super::{edges, normalise, Placed};
use crate::model::diagram::Diagram;
use std::collections::{BTreeSet, HashMap};
use std::f64::consts::TAU;

const MAX_BLOCKS: usize = 2000;
const ITERATIONS: usize = 300;
const IDEAL: f64 = 200.0;

/// The start: each block's own position when it has a finite one, else a spot on a circle by index.
fn start(d: &Diagram, nodes: &[usize]) -> Vec<[f64; 2]> {
    let radius = (IDEAL * nodes.len() as f64 / TAU).max(IDEAL);
    (nodes.iter().enumerate())
        .map(|(k, &b)| {
            let a = TAU * k as f64 / nodes.len() as f64;
            (d.blocks[b].at.filter(|p| p.iter().all(|v| v.is_finite())))
                .unwrap_or([radius * a.cos(), radius * a.sin()])
        })
        .collect()
}

/// One iteration: every pair repels, every wire pulls, and each block moves by at most `temp`.
// ponytail: all pairs repel, O(n^2) per iteration, hence the 2000 cap; a grid or Barnes-Hut if the cap must go.
fn step(pos: &mut [[f64; 2]], es: &BTreeSet<(usize, usize)>, temp: f64) {
    let n = pos.len();
    let mut disp = vec![[0.0f64; 2]; n];
    for i in 0..n {
        for j in i + 1..n {
            let mut dx = pos[i][0] - pos[j][0];
            let mut dy = pos[i][1] - pos[j][1];
            if dx * dx + dy * dy < 1e-9 {
                (dx, dy) = ((j - i) as f64 * 0.1, 0.1); // apart, and the same way every run
            }
            let f = IDEAL * IDEAL / (dx * dx + dy * dy); // k^2 / d, over d to normalise (dx, dy)
            disp[i] = [disp[i][0] + dx * f, disp[i][1] + dy * f];
            disp[j] = [disp[j][0] - dx * f, disp[j][1] - dy * f];
        }
    }
    for &(a, b) in es {
        let (dx, dy) = (pos[a][0] - pos[b][0], pos[a][1] - pos[b][1]);
        let f = dx.hypot(dy) / IDEAL; // d^2 / k, over d
        disp[a] = [disp[a][0] - dx * f, disp[a][1] - dy * f];
        disp[b] = [disp[b][0] + dx * f, disp[b][1] + dy * f];
    }
    for (p, v) in pos.iter_mut().zip(&disp) {
        let len = v[0].hypot(v[1]);
        if len > 0.0 {
            let s = len.min(temp) / len;
            *p = [p[0] + v[0] * s, p[1] + v[1] * s];
        }
    }
}

pub fn force(d: &Diagram, nodes: &[usize]) -> Result<Placed, String> {
    if nodes.len() > MAX_BLOCKS {
        return Err(format!(
            "force layout supports up to {MAX_BLOCKS} blocks; use one_line, layered or flow"
        ));
    }
    let local: HashMap<usize, usize> = nodes.iter().enumerate().map(|(l, &b)| (b, l)).collect();
    let es: BTreeSet<(usize, usize)> = (edges(d, nodes).into_iter())
        .map(|(a, b)| (local[&a].min(local[&b]), local[&a].max(local[&b])))
        .collect();
    let mut pos = start(d, nodes);
    for it in 0..ITERATIONS {
        step(&mut pos, &es, IDEAL * (1.0 - it as f64 / ITERATIONS as f64));
    }
    let mut out: Placed = nodes.iter().copied().zip(pos).collect();
    if !out.is_empty() {
        normalise(&mut out);
    }
    Ok(out)
}
