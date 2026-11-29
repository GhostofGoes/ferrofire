//! The `geographic` layout: blocks with coordinates are scaled onto a 4000 x 3000 canvas keeping the aspect ratio,
//! y up; the others sit next to the block they are wired to, and unattached ones in a column to the right.

use super::{attach, right_edge, sizes, Placed, BLOCK_H, BLOCK_W, COL_GAP, ROW_GAP};
use crate::model::diagram::{num, Diagram};
use std::collections::{BTreeMap, HashMap, HashSet};

const CANVAS: [f64; 2] = [4000.0, 3000.0];

/// The nodes with a coordinate: the block id, or for a bus its `number`, names the entry.
fn matched(
    d: &Diagram,
    nodes: &[usize],
    coords: Option<&BTreeMap<String, [f64; 2]>>,
) -> Result<Vec<(usize, [f64; 2])>, String> {
    let coords = coords.ok_or("geographic layout needs coords")?;
    if let Some((k, _)) = coords
        .iter()
        .find(|(_, v)| !v.iter().all(|x| x.is_finite()))
    {
        return Err(format!("coords for {k} must be finite numbers"));
    }
    let mut by_number: HashMap<u64, [f64; 2]> = HashMap::new();
    for (k, v) in coords {
        if let Ok(n) = k.trim().parse::<f64>() {
            by_number.entry((n + 0.0).to_bits()).or_insert(*v); // + 0.0: -0 is 0
        }
    }
    let hit = |i: usize| {
        let b = &d.blocks[i];
        coords.get(&b.id).copied().or_else(|| {
            let n = num(b, "number").filter(|_| b.ty == "bus")?;
            by_number.get(&(n + 0.0).to_bits()).copied()
        })
    };
    let at: Vec<_> = nodes.iter().filter_map(|&i| Some((i, hit(i)?))).collect();
    match at.is_empty() {
        true => Err("no block matches the given coordinates".into()),
        false => Ok(at),
    }
}

/// `at` scaled to fit the canvas keeping the aspect ratio, y up; a row when there is no extent to scale.
fn project(at: &[(usize, [f64; 2])]) -> Placed {
    let lo = (at.iter()).fold([f64::MAX; 2], |m, (_, p)| [m[0].min(p[0]), m[1].min(p[1])]);
    let hi = (at.iter()).fold([f64::MIN; 2], |m, (_, p)| [m[0].max(p[0]), m[1].max(p[1])]);
    // room for the blocks themselves inside the canvas
    let room = [CANVAS[0] - BLOCK_W, CANVAS[1] - BLOCK_H];
    let scale = (0..2)
        .filter(|&a| hi[a] > lo[a])
        .map(|a| room[a] / (hi[a] - lo[a]))
        .fold(f64::INFINITY, f64::min);
    if scale.is_finite() {
        (at.iter())
            .map(|&(i, p)| (i, [(p[0] - lo[0]) * scale, (hi[1] - p[1]) * scale]))
            .collect()
    } else {
        // one block, or all coordinates equal
        (at.iter().enumerate())
            .map(|(k, &(i, _))| (i, [k as f64 * (BLOCK_W + COL_GAP), 0.0]))
            .collect()
    }
}

pub fn geographic(
    d: &Diagram,
    nodes: &[usize],
    coords: Option<&BTreeMap<String, [f64; 2]>>,
) -> Result<Placed, String> {
    if nodes.is_empty() {
        return Ok(vec![]);
    }
    let mut out = project(&matched(d, nodes, coords)?);
    attach(d, nodes, &mut out, |p, s, _, step| {
        [
            p[0] + s[0] + COL_GAP,
            p[1] + step as f64 * (BLOCK_H + ROW_GAP),
        ]
    });
    let right = right_edge(&sizes(d), &out) + COL_GAP;
    let done: HashSet<usize> = out.iter().map(|&(i, _)| i).collect();
    let rest = nodes.iter().filter(|i| !done.contains(i));
    let column: Vec<_> = (rest.enumerate())
        .map(|(k, &i)| (i, [right, k as f64 * (BLOCK_H + ROW_GAP)]))
        .collect();
    out.extend(column);
    out.sort_by_key(|&(i, _)| i);
    Ok(out)
}
