//! Suggestions without a model: what people wire after a block, counted from the shipped diagrams, and the names an
//! expression parameter can use.

use super::actions::{self, Source};
use super::lessons as engine;
use super::workspace::{Shared, WsError};
use crate::lessons;
use crate::model::diagram::{self, registry, Diagram, Dir, ParamKind};
use crate::templates;
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    /// `type.port` of the block wired to
    pub to: String,
    pub count: usize,
}

/// (source block type, source port) -> `type.port` wired to -> count.
#[derive(Debug, Default)]
pub struct Table(BTreeMap<(String, String), BTreeMap<String, usize>>);

impl Table {
    #[doc(hidden)]
    pub fn add_for_test(&mut self, d: &Diagram) {
        self.add(d)
    }

    /// Count `d`'s wires.
    pub fn add(&mut self, d: &Diagram) {
        for w in &d.wires {
            if let (Some((ft, fp)), Some((tt, tp))) =
                (engine::block_type(d, &w.from), engine::block_type(d, &w.to))
            {
                let slot = self.0.entry((ft.into(), fp.into())).or_default();
                *slot.entry(format!("{tt}.{tp}")).or_default() += 1;
            }
        }
    }

    /// Every version 2 diagram the binary ships: each template that parses as a diagram, and each lesson's last
    /// reference. Run-only models (which do not parse as diagrams) and lessons that do not build add nothing.
    pub fn build() -> Table {
        let mut t = Table::default();
        for tpl in templates::all() {
            let Ok(files) = templates::instantiate(&tpl, "x") else {
                continue;
            };
            if let Ok(d) = diagram::parse(&files[0].1) {
                t.add(&d);
            }
        }
        for l in lessons::all() {
            if let Some(last) = l.steps.len().checked_sub(1) {
                if let Ok(d) = engine::reference_at(&l, last) {
                    t.add(&d);
                }
            }
        }
        t
    }
}

/// The table, built on first use.
pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(Table::build)
}

/// What is wired after `ty` (on `port`, or any port), most often first, then by name.
pub fn next_steps(t: &Table, ty: &str, port: Option<&str>) -> Vec<Suggestion> {
    let mut sum: BTreeMap<&str, usize> = BTreeMap::new();
    for ((t_, p), to) in &t.0 {
        if t_ == ty && port.is_none_or(|q| q == p) {
            for (k, n) in to {
                *sum.entry(k).or_default() += n;
            }
        }
    }
    let mut v: Vec<Suggestion> = (sum.into_iter())
        .map(|(to, count)| Suggestion {
            to: to.into(),
            count,
        })
        .collect();
    v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.to.cmp(&b.to)));
    v
}

/// The names an expression parameter can use: the diagram's params, the block's input ports and the published tags.
/// Any other parameter gets none.
pub fn param_names(
    d: &Diagram,
    dir: &Path,
    block: &str,
    param: &str,
) -> Result<Vec<String>, String> {
    let b = (d.blocks.iter().find(|b| b.id == block)).ok_or(format!("no block `{block}`"))?;
    let is_expr = (registry().iter().find(|t| t.name == b.ty))
        .and_then(|t| t.params.iter().find(|p| p.name == param))
        .is_some_and(|p| matches!(p.kind, ParamKind::Expr));
    if !is_expr {
        return Ok(vec![]);
    }
    let mut v: Vec<String> = d.params.iter().map(|(k, _)| k.clone()).collect();
    v.extend(
        (diagram::block_ports(d, b).unwrap_or_default().into_iter())
            .filter(|(_, p)| p.dir == Dir::In)
            .map(|(n, _)| n),
    );
    v.extend(
        (actions::tags(Source::Diagram(d.clone()), dir)
            .unwrap_or_default()
            .into_iter())
        .map(|t| t.tag),
    );
    v.sort();
    v.dedup();
    Ok(v)
}

/// `GET /api/suggest` and the `suggest` tool.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Args {
    /// `param` for parameter names; anything else (or none) for next-step suggestions
    pub kind: Option<String>,
    /// Block type to suggest what follows
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// Limit to this output port of the type
    pub port: Option<String>,
    /// For `kind=param`: the diagram, block and parameter
    pub diagram: Option<String>,
    pub block: Option<String>,
    pub param: Option<String>,
}

fn need(v: &Option<String>, what: &str) -> Result<String, WsError> {
    v.clone()
        .ok_or_else(|| WsError::Invalid(format!("{what} is required")))
}

pub fn answer(ws: &Shared, dir: &Path, a: &Args) -> Result<Value, WsError> {
    if a.kind.as_deref() == Some("param") {
        let name = need(&a.diagram, "diagram")?;
        let d = ws.lock().unwrap().get(&name)?.0;
        let names = param_names(
            &d,
            dir,
            &need(&a.block, "block")?,
            &need(&a.param, "param")?,
        )
        .map_err(WsError::Invalid)?;
        return Ok(json!({ "names": names }));
    }
    let ty = need(&a.ty, "type")?;
    Ok(json!({ "suggestions": next_steps(table(), &ty, a.port.as_deref()) }))
}
