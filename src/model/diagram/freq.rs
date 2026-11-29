//! Lowering of the system frequency, governor and AGC blocks. Each is a state with an ODE on the v1 engine; the
//! frequency block reads every generator of the diagram (its `online`, set point and solved `p`).

use super::{num, num_text, signal, Block, Diagram, Doc, Drivers};
use crate::model::Kind;

pub(super) fn is_freq(ty: &str) -> bool {
    matches!(ty, "system_frequency" | "governor" | "agc")
}

pub(super) fn opt(b: &Block, k: &str, default: f64) -> String {
    match b.params.contains_key(k) {
        true => num_text(b, k),
        false => format!("({default:?})"),
    }
}

/// Block-specific parameter checks that need no other block.
pub(super) fn check(b: &Block) -> Result<(), String> {
    let bad = |p: &str, m: &str| Err(format!("block {}: param `{p}` {m}", b.id));
    let above_0 = |ps: &[&'static str]| {
        ps.iter()
            .find(|p| num(b, p).is_some_and(|v| v <= 0.0))
            .copied()
    };
    let positive = match b.ty.as_str() {
        "system_frequency" => above_0(&["f0", "base_mva"]),
        "governor" => above_0(&["r", "tg"]),
        _ => above_0(&["limit_mw"]),
    };
    if let Some(p) = positive {
        return bad(p, "must be greater than 0");
    }
    match (num(b, "p_min"), num(b, "p_max")) {
        (Some(lo), Some(hi)) if lo > hi => bad("p_min", "must not exceed `p_max`"),
        _ => Ok(()),
    }
}

pub(super) fn out(doc: &mut Doc, b: &Block, port: &str, e: String) {
    out_as(doc, b, port, Kind::Analog, e);
}

/// The output `block.port` of kind `ty`.
pub(super) fn out_as(doc: &mut Doc, b: &Block, port: &str, ty: Kind, e: String) {
    let name = format!("{}.{port}", b.id);
    doc.outputs.0.push((name, signal::out_def(ty, e)));
}

fn state_of(b: &Block) -> String {
    format!("{}.x", b.id)
}

fn input(b: &Block, drv: &Drivers, port: &str) -> Option<String> {
    drv.get(&format!("{}.{port}", b.id)).map(|d| d.1.clone())
}

/// `dw' = (sum on_g * (pm_g - pe_g) / base - d * dw) / (2 H)`, with `H = sum on_g * h_s_g`; 0 when `H` is 0.
fn frequency(d: &Diagram, b: &Block, drv: &Drivers, doc: &mut Doc) {
    let x = state_of(b);
    let (mut h, mut dp) = (vec!["0".to_string()], vec!["0".to_string()]);
    for g in d.blocks.iter().filter(|g| g.ty == "generator") {
        let on = format!("{}.online", g.id);
        let pm = input(g, drv, "p_set")
            .unwrap_or_else(|| format!("({:?})", num(g, "pg").unwrap_or(0.0)));
        h.push(format!("({on} ? ({:?}) : 0)", num(g, "h_s").unwrap_or(0.0)));
        dp.push(format!("({on} ? (({pm}) - {}.p) : 0)", g.id));
    }
    let (h, dp) = (h.join(" + "), dp.join(" + "));
    let (f0, base) = (opt(b, "f0", 60.0), opt(b, "base_mva", 100.0));
    let f = format!(
        "(({h}) == 0 ? 0 : (({dp}) / {base} - {} * {x}) / (2 * ({h})))",
        opt(b, "d", 1.0)
    );
    signal::ode(doc, &x, "0".into(), f);
    out(doc, b, "dw", x.clone());
    out(doc, b, "hz", format!("{f0} * (1 + {x})"));
    out(doc, b, "df_hz", format!("{f0} * {x}"));
    out(doc, b, "h", h);
}

/// `pm' = (p_set + participation * agc - (rating / r) * dw - pm) / tg`, bounded, starting at `p_set`.
fn governor(b: &Block, drv: &Drivers, doc: &mut Doc) {
    let x = state_of(b);
    let (dw, p_set) = (input(b, drv, "dw"), input(b, drv, "p_set"));
    let agc = input(b, drv, "agc").map_or("0".into(), |a| {
        format!("{} * ({a})", opt(b, "participation", 0.0))
    });
    let droop = format!(
        "({} / {}) * ({})",
        num_text(b, "rating_mw"),
        opt(b, "r", 0.05),
        dw.unwrap_or_default()
    );
    let p = p_set.unwrap_or_default();
    let f = format!("(({p}) + {agc} - {droop} - {x}) / {}", opt(b, "tg", 0.5));
    signal::ode(doc, &x, "0".into(), f);
    let s = doc.states.0.last_mut().expect("just pushed");
    (s.1.min, s.1.max) = (num(b, "p_min"), num(b, "p_max"));
    doc.seeds.push((x.clone(), format!("({p})")));
    out(doc, b, "pm", x);
}

/// `z' = -ki * bias * df_hz`, bounded by `limit_mw`.
fn agc(b: &Block, drv: &Drivers, doc: &mut Doc) {
    let x = state_of(b);
    let df = input(b, drv, "df_hz").unwrap_or_default();
    let f = format!(
        "-{} * ({} * ({df}))",
        opt(b, "ki", 0.1),
        num_text(b, "bias_mw_per_hz")
    );
    signal::ode(doc, &x, "0".into(), f);
    let lim = num(b, "limit_mw").expect("validated");
    let s = doc.states.0.last_mut().expect("just pushed");
    (s.1.min, s.1.max) = (Some(-lim), Some(lim));
    out(doc, b, "z", x);
}

pub(super) fn lower(d: &Diagram, drv: &Drivers, doc: &mut Doc) -> Result<(), String> {
    let mut seen: Option<&Block> = None;
    for b in d.blocks.iter().filter(|b| is_freq(&b.ty)) {
        match b.ty.as_str() {
            "system_frequency" => {
                if let Some(old) = seen.replace(b) {
                    return Err(format!(
                        "block {}: a diagram has one system_frequency, and {} is already one",
                        b.id, old.id
                    ));
                }
                frequency(d, b, drv, doc)
            }
            "governor" => governor(b, drv, doc),
            _ => agc(b, drv, doc),
        }
    }
    Ok(())
}
