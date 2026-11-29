//! Actions over a diagram that the HTTP API and the MCP server share: validate, simulate, explain, import, bundle.

use crate::bundle::{self, Arch};
use crate::model::diagram::{block_ports, import as case_import, to_yaml, Diagram, Dir, PortKind};
use crate::model::{Kind, Model, Value};
use crate::power::case::{parse_m, parse_py};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    pub block: Option<String>,
    pub port: Option<String>,
    pub message: String,
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

type Attr = Option<(String, Option<String>)>;

/// `block <id>` or ``block `<id>` ``.
fn by_block(msg: &str, ids: &[&str]) -> Attr {
    let (_, rest) = msg.split_once("block ")?;
    let id: String = rest
        .trim_start_matches('`')
        .chars()
        .take_while(|c| is_id_char(*c))
        .collect();
    ids.contains(&id.as_str()).then_some((id, None))
}

/// `wire <from> -> <to>`: the `to` end.
fn by_wire(msg: &str, ids: &[&str]) -> Attr {
    let (_, rest) = msg.split_once("wire ")?;
    let (_, to) = rest.split_once(" -> ")?;
    let to: String = to
        .chars()
        .take_while(|c| is_id_char(*c) || *c == '.')
        .collect();
    let (b, p) = to.split_once('.')?;
    ids.contains(&b).then(|| (b.into(), Some(p.into())))
}

/// The first `<id>.<port>` token.
fn by_token(msg: &str, ids: &[&str]) -> Attr {
    msg.split(|c: char| !is_id_char(c) && c != '.')
        .filter_map(|t| t.split_once('.'))
        .find(|(b, p)| ids.contains(b) && !p.is_empty())
        .map(|(b, p)| (b.into(), Some(p.trim_end_matches('.').into())))
}

/// The block and port an engine error text points at. ponytail: text heuristic over the first error; structured
/// errors from the engine are a follow-up if it misattributes.
fn attribute(d: &Diagram, msg: &str) -> (Option<String>, Option<String>) {
    let ids: Vec<&str> = d.blocks.iter().map(|b| b.id.as_str()).collect();
    match by_block(msg, &ids)
        .or_else(|| by_wire(msg, &ids))
        .or_else(|| by_token(msg, &ids))
    {
        Some((b, p)) => (Some(b), p),
        None => (None, None),
    }
}

/// Empty when the diagram loads as a model; else the first problem lowering finds.
pub fn validate(d: &Diagram, dir: &Path) -> Vec<Issue> {
    load(d, dir).err().into_iter().collect()
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimedWrite {
    pub t: f64,
    pub tag: String,
    /// A number or a bool.
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimRequest {
    pub seconds: f64,
    #[serde(default)]
    pub writes: Vec<TimedWrite>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trace {
    pub t: Vec<f64>,
    pub series: BTreeMap<String, Vec<f64>>,
    pub refused: Vec<String>,
}

#[derive(Debug)]
pub enum SimError {
    Load(Vec<Issue>),
    Bad(String),
}

const MAX_STEPS: f64 = 200_000.0;
/// Cap on steps * substeps: the diagram's own `substeps` multiplies the work per step.
const MAX_WORK: u64 = 2_000_000;
const MAX_SAMPLES: usize = 5_000;

fn write_value(w: &TimedWrite) -> Result<Value, SimError> {
    match &w.value {
        serde_json::Value::Bool(b) => Ok(Value::Binary(*b)),
        serde_json::Value::Number(n) => Ok(Value::Analog(n.as_f64().unwrap_or(f64::NAN))),
        _ => Err(SimError::Bad(format!(
            "write to `{}`: value must be a number or a bool",
            w.tag
        ))),
    }
}

pub(crate) fn load(d: &Diagram, dir: &Path) -> Result<Model, Issue> {
    Model::load_in(&to_yaml(d), Some(dir)).map_err(|message| {
        let (block, port) = attribute(d, &message);
        Issue {
            block,
            port,
            message,
        }
    })
}

/// Steps to run, refused when `seconds` is not sane or too long.
fn step_count(seconds: f64, dt: f64, substeps: usize) -> Result<usize, SimError> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(SimError::Bad("seconds must be finite and >= 0".into()));
    }
    let steps = (seconds / dt).round();
    if steps > MAX_STEPS {
        return Err(SimError::Bad(format!(
            "{steps} steps is over the limit of {MAX_STEPS}; shorten `seconds` or raise dt"
        )));
    }
    if (steps as u64).saturating_mul(substeps as u64) > MAX_WORK {
        return Err(SimError::Bad(format!(
            "{steps} steps x {substeps} substeps is over the limit of {MAX_WORK}; shorten `seconds`, raise dt or lower `substeps`"
        )));
    }
    Ok(steps as usize)
}

/// The tags to record: those asked for, else every published tag.
fn pick_tags(m: &Model, asked: &[String]) -> Result<Vec<String>, SimError> {
    let all: Vec<String> = m.tags().map(|(t, _)| t.to_string()).collect();
    match asked.iter().find(|t| !all.contains(t)) {
        Some(t) => Err(SimError::Bad(format!("`{t}` is not a published tag"))),
        None if asked.is_empty() => Ok(all),
        None => Ok(asked.to_vec()),
    }
}

/// Latch one write; the reason when the model refuses it.
fn apply(m: &mut Model, tag: &str, v: Value) -> Option<String> {
    if let Some(e) = m.write_spec(tag).and_then(|s| s.check(tag, v).err()) {
        return Some(e);
    }
    let rejected = !m.apply_writes(&[(tag.to_string(), v)]).is_empty();
    rejected.then(|| {
        m.write_refusal(tag)
            .unwrap_or_else(|| format!("`{tag}` is not a writable tag"))
    })
}

fn plot(v: Option<Value>) -> f64 {
    match v {
        Some(Value::Analog(x)) => x,
        Some(Value::Binary(b)) => f64::from(u8::from(b)),
        None => f64::NAN,
    }
}

/// The writes in time order, with their values checked to be a number or a bool.
fn sorted_writes(ws: &[TimedWrite]) -> Result<Vec<(f64, &str, Value)>, SimError> {
    let mut v = ws
        .iter()
        .map(|w| {
            if !w.t.is_finite() || w.t < 0.0 {
                return Err(SimError::Bad(format!(
                    "write time {} is not a finite time >= 0",
                    w.t
                )));
            }
            Ok((w.t, w.tag.as_str(), write_value(w)?))
        })
        .collect::<Result<Vec<_>, SimError>>()?;
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(v)
}

fn sample(m: &Model, now: f64, out: &mut Trace) {
    out.t.push(now);
    for (tag, s) in out.series.iter_mut() {
        s.push(plot(m.get(tag)));
    }
}

type Writes<'a> = std::iter::Peekable<std::vec::IntoIter<(f64, &'a str, Value)>>;

/// Latch every write due at `now`, noting the ones the model refuses.
fn apply_due(m: &mut Model, writes: &mut Writes, now: f64, dt: f64, refused: &mut Vec<String>) {
    while let Some((_, tag, v)) = writes.next_if(|(t, _, _)| *t <= now + dt * 1e-6) {
        refused.extend(apply(m, tag, v));
    }
}

pub fn simulate(d: &Diagram, dir: &Path, r: &SimRequest) -> Result<Trace, SimError> {
    let mut m = load(d, dir).map_err(|i| SimError::Load(vec![i]))?;
    let steps = step_count(r.seconds, d.dt, d.substeps.unwrap_or(1))?;
    let tags = pick_tags(&m, &r.tags)?;
    let mut writes = sorted_writes(&r.writes)?.into_iter().peekable();
    let k = steps.div_ceil(MAX_SAMPLES).max(1);
    let mut out = Trace {
        t: vec![],
        series: tags.iter().map(|t| (t.clone(), vec![])).collect(),
        refused: vec![],
    };
    for i in 0..=steps {
        let now = i as f64 * d.dt;
        apply_due(&mut m, &mut writes, now, d.dt, &mut out.refused);
        if i % k == 0 || i == steps {
            sample(&m, now, &mut out);
        }
        if i < steps {
            m.step(d.dt);
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PortInfo {
    pub name: String,
    pub dir: Dir,
    pub kind: PortKind,
    pub optional: bool,
}

/// Each block's ports, variadic inputs expanded. A block of an unknown type is left out.
pub fn ports(d: &Diagram) -> BTreeMap<String, Vec<PortInfo>> {
    let one = |(name, p): (String, crate::model::diagram::Port)| PortInfo {
        name,
        dir: p.dir,
        kind: p.kind,
        optional: p.optional,
    };
    (d.blocks.iter())
        .filter_map(|b| {
            Some((
                b.id.clone(),
                block_ports(b).ok()?.into_iter().map(one).collect(),
            ))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagInfo {
    pub tag: String,
    /// `analog` or `binary`
    pub kind: String,
    pub writable: bool,
    /// Infinite limits serialize as null.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Why a write is refused, when the tag is not writable.
    pub refused: Option<String>,
}

/// A write limit as the API shows it: infinite means none.
fn limit(x: f64) -> Option<f64> {
    x.is_finite().then_some(x)
}

/// The published tags in publish order, then the model's input tags (sorted) not already listed, with what a write
/// to each would be judged by.
pub fn tags(d: &Diagram, dir: &Path) -> Result<Vec<TagInfo>, Issue> {
    Ok(tags_of(&load(d, dir)?))
}

/// `tags` for a model that is already loaded.
pub(crate) fn tags_of(m: &Model) -> Vec<TagInfo> {
    let mut inputs: Vec<&str> = m
        .input_tags()
        .filter(|t| m.tags().all(|(p, _)| p != *t))
        .collect();
    inputs.sort_unstable();
    m.tags()
        .map(|(tag, kind)| (tag, Some(kind)))
        .chain(inputs.into_iter().map(|t| (t, None)))
        .map(|(tag, kind)| {
            let spec = m.write_spec(tag);
            let kind = kind.or(spec.map(|s| s.kind)).unwrap_or(Kind::Analog);
            TagInfo {
                tag: tag.to_string(),
                kind: if kind == Kind::Binary {
                    "binary"
                } else {
                    "analog"
                }
                .into(),
                writable: m.writable(tag),
                min: spec.and_then(|s| limit(s.min)),
                max: spec.and_then(|s| limit(s.max)),
                refused: m.write_refusal(tag),
            }
        })
        .collect()
}

pub fn explain(d: &Diagram, dir: &Path, tag: &str) -> Result<String, String> {
    crate::model::explain(&to_yaml(d), Some(dir), tag)
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseFormat {
    Py,
    M,
}

/// The diagram for a MATPOWER/PYPOWER case, and what the import left out.
pub fn import(text: &str, fmt: CaseFormat) -> Result<(Diagram, Vec<String>), String> {
    let case = match fmt {
        CaseFormat::Py => parse_py(text)?,
        CaseFormat::M => parse_m(text)?,
    };
    Ok((
        case_import::import_case(&case),
        case_import::warnings(&case),
    ))
}

/// Base executables to bundle into, one per architecture.
#[derive(Debug, Clone, Default)]
pub struct Bases {
    pub x86_64: Option<PathBuf>,
    pub aarch64: Option<PathBuf>,
}

impl Bases {
    /// The running executable fills the slot of its own architecture when that slot is empty.
    pub fn with_host(mut self) -> Bases {
        let slot = if cfg!(target_arch = "x86_64") {
            &mut self.x86_64
        } else {
            &mut self.aarch64
        };
        if slot.is_none() {
            *slot = std::env::current_exe().ok();
        }
        self
    }
}

/// Bundle `DIR/<name>.yaml` into `DIR/bundles/<name>-<arch>`. Errors name no path outside DIR: the server paths
/// are replaced and the full text goes to stderr.
pub fn bundle(name: &str, dir: &Path, arch: Arch, bases: &Bases) -> Result<PathBuf, String> {
    if !super::workspace::name_ok(name) {
        return Err(format!("`{name}` is not a valid diagram name"));
    }
    let (base, flag) = match arch {
        Arch::X86_64 => (&bases.x86_64, "--base-x86-64"),
        Arch::Aarch64 => (&bases.aarch64, "--base-aarch64"),
    };
    let base = base
        .as_ref()
        .ok_or_else(|| format!("no base executable for {arch}: pass {flag}"))?;
    bundle_to(name, dir, arch, base).map_err(|e| {
        eprintln!("bundle {name}-{arch}: {e}");
        let out_dir = dir.join("bundles");
        // longest paths first, so a path inside DIR is not half-replaced
        let known = [
            (
                out_dir.join(format!("{name}-{arch}")),
                format!("bundles/{name}-{arch}"),
            ),
            (dir.join(format!("{name}.yaml")), format!("{name}.yaml")),
            (out_dir, "bundles".to_string()),
            (base.clone(), "base executable".to_string()),
        ];
        known
            .iter()
            .fold(e, |e, (p, to)| e.replace(&*p.display().to_string(), to))
    })?;
    Ok(dir.join("bundles").join(format!("{name}-{arch}")))
}

fn bundle_to(name: &str, dir: &Path, arch: Arch, base: &Path) -> Result<(), String> {
    let out_dir = dir.join("bundles");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let out = out_dir.join(format!("{name}-{arch}"));
    // Write beside the target and rename, so a concurrent bundle or download never sees a half-written file.
    let tmp = out_dir.join(format!(
        ".{name}-{arch}.{}.{:?}.tmp",
        std::process::id(),
        std::thread::current().id()
    ));
    let done = bundle::write(base, &dir.join(format!("{name}.yaml")), arch, &tmp)
        .and_then(|()| std::fs::rename(&tmp, &out).map_err(|e| format!("{}: {e}", out.display())));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::limit;

    #[test]
    fn infinite_limits_are_none() {
        assert_eq!(limit(2.5), Some(2.5));
        assert_eq!(limit(f64::INFINITY), None);
        assert_eq!(limit(f64::NEG_INFINITY), None);
        assert_eq!(limit(f64::NAN), None);
    }
}
