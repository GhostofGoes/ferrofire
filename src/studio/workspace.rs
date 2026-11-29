//! The diagrams of one directory (`<name>.yaml` each): edit operations, atomic autosave, a revision per change and
//! a broadcast of every change. Ops check structure only (ids, types, wire ends), never full validation, so a
//! half-built diagram stays editable.

use super::actions::{self, PortInfo};
use crate::model::diagram::layout::{self, ArrangeRequest};
use crate::model::diagram::{
    block_ports, is_id, parse, terminal_clash, to_yaml, Block, Diagram, Dir, Param, Port, Wire,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    AddBlock {
        id: String,
        #[serde(rename = "type")]
        ty: String,
        #[serde(default)]
        params: BTreeMap<String, Param>,
        at: Option<[f64; 2]>,
    },
    RemoveBlock {
        id: String,
    },
    /// `None` removes the param.
    SetParams {
        id: String,
        params: BTreeMap<String, Option<Param>>,
    },
    Move {
        id: String,
        at: [f64; 2],
    },
    Connect {
        from: String,
        to: String,
    },
    Disconnect {
        from: String,
        to: String,
    },
    SetModel {
        dt: Option<f64>,
        substeps: Option<usize>,
        params: Option<Vec<(String, f64)>>,
        publish: Option<Vec<String>>,
    },
    /// Lay blocks out again; the fields are the request's, next to `op`.
    Arrange(ArrangeRequest),
}

/// A block an arrange moved: where it was (`None`: it had no position) and where it is now.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moved {
    pub id: String,
    pub from: Option<[f64; 2]>,
    pub to: [f64; 2],
}

/// What an edit did: the new revision and, when an arrange ran, the blocks it moved.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    pub rev: u64,
    pub moved: Option<Vec<Moved>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Changed,
    Deleted,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub name: String,
    pub rev: u64,
    pub kind: EventKind,
    pub diagram: Option<Diagram>,
    /// The ports of `diagram`'s blocks, so a client need not know what a block type has.
    pub ports: Option<BTreeMap<String, Vec<PortInfo>>>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub name: String,
    pub rev: u64,
    pub blocks: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WsError {
    BadName(String),
    NotFound(String),
    Exists(String),
    Conflict {
        current: u64,
    },
    Invalid(String),
    /// A well-formed request the layout cannot satisfy.
    Layout(String),
    Io(String),
}

impl WsError {
    /// The JSON body both the HTTP API and MCP return: `{error}`, plus `current` for a revision conflict.
    pub fn json(&self) -> serde_json::Value {
        let mut body = serde_json::json!({ "error": self.to_string() });
        if let Self::Conflict { current } = self {
            body["current"] = (*current).into();
        }
        body
    }
}

impl fmt::Display for WsError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::BadName(n) => {
                write!(f, "bad diagram name `{n}` (use [a-z0-9][a-z0-9_-]{{0,63}})")
            }
            Self::NotFound(n) => write!(f, "no diagram `{n}`"),
            Self::Exists(n) => write!(f, "diagram `{n}` already exists"),
            Self::Conflict { current } => {
                write!(f, "stale base_rev: the diagram is at revision {current}")
            }
            Self::Invalid(m) | Self::Layout(m) | Self::Io(m) => f.write_str(m),
        }
    }
}

pub type Shared = Arc<Mutex<Workspace>>;

/// Most substeps one tick may be split into: each costs a full pass over the model, so this bounds the work a
/// single `set_model` can ask of every later run (a stiff tank needs `dt * k / area + 1`, far below this).
const MAX_SUBSTEPS: usize = 10_000;

/// What identifies a file's content cheaply: its mtime and size. Known gap: a hand edit that keeps the size and lands
/// inside one mtime tick of the previous write is missed until the next change (hash the content to close it).
type Sig = (SystemTime, u64);

fn sig(m: &Metadata) -> Option<Sig> {
    Some((m.modified().ok()?, m.len()))
}

struct Entry {
    d: Diagram,
    rev: u64,
}

pub struct Workspace {
    dir: PathBuf,
    entries: BTreeMap<String, Entry>,
    /// mtime and size of every `*.yaml` already read or written, so the poll reloads only what changed on disk.
    seen: HashMap<String, Sig>,
    /// Files whose last version on disk does not parse, with why: edits refuse to save over them.
    broken: HashMap<String, String>,
    /// Highest revision each name has reached, kept across delete so a recreated diagram never reuses a revision.
    high: HashMap<String, u64>,
    tx: broadcast::Sender<Event>,
}

/// `^[a-z0-9][a-z0-9_-]{0,63}$`
pub(crate) fn name_ok(n: &str) -> bool {
    let b = n.as_bytes();
    (1..=64).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

fn io(e: impl fmt::Display) -> WsError {
    WsError::Io(e.to_string())
}

fn bad(m: impl Into<String>) -> WsError {
    WsError::Invalid(m.into())
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn block<'a>(d: &'a mut Diagram, id: &str) -> Result<&'a mut Block, WsError> {
    (d.blocks.iter_mut().find(|b| b.id == id)).ok_or_else(|| bad(format!("no block `{id}`")))
}

/// The port a wire end `block.port` names; `source` is the `from` end.
fn end(d: &Diagram, s: &str, source: bool) -> Result<Port, WsError> {
    let (id, pn) = s
        .split_once('.')
        .ok_or_else(|| bad(format!("`{s}` is not block.port")))?;
    let b =
        (d.blocks.iter().find(|b| b.id == id)).ok_or_else(|| bad(format!("no block `{id}`")))?;
    let named: Vec<Port> = block_ports(b)
        .map_err(bad)?
        .into_iter()
        .filter(|(n, _)| n == pn)
        .map(|(_, p)| p)
        .collect();
    if named.is_empty() {
        return Err(bad(format!("block {id} has no port `{pn}`")));
    }
    (named
        .iter()
        .find(|p| p.dir == Dir::Terminal || (p.dir == Dir::Out) == source))
    .copied()
    .ok_or_else(|| {
        bad(format!(
            "{s} is not {} port",
            if source { "an output" } else { "an input" }
        ))
    })
}

fn connect(d: &mut Diagram, from: &str, to: &str) -> Result<(), WsError> {
    let (f, t) = (end(d, from, true)?, end(d, to, false)?);
    if f.kind != t.kind {
        let why = terminal_clash(f, t).unwrap_or_else(|| "port kinds differ".into());
        return Err(bad(format!("{from} -> {to}: {why}")));
    }
    if d.wires
        .iter()
        .any(|w| w.to == to && (t.dir == Dir::In || w.from == from))
    {
        return Err(bad(format!("{to} is already wired")));
    }
    d.wires.push(Wire {
        from: from.into(),
        to: to.into(),
    });
    Ok(())
}

fn add_block(d: &mut Diagram, b: Block) -> Result<(), WsError> {
    if !is_id(&b.id) {
        return Err(bad(format!(
            "block `{}`: id must match [a-z][a-z0-9_]*",
            b.id
        )));
    }
    if d.blocks.iter().any(|x| x.id == b.id) {
        return Err(bad(format!("block {}: duplicate id", b.id)));
    }
    if b.at.is_some_and(|a| !finite(&a)) {
        return Err(bad(format!("block {}: position must be finite", b.id)));
    }
    block_ports(&b).map_err(bad)?; // known type
    d.blocks.push(b);
    Ok(())
}

fn remove_block(d: &mut Diagram, id: &str) -> Result<(), WsError> {
    block(d, id)?;
    d.blocks.retain(|b| b.id != id);
    let p = format!("{id}.");
    d.wires
        .retain(|w| !w.from.starts_with(&p) && !w.to.starts_with(&p));
    Ok(())
}

fn set_params(
    d: &mut Diagram,
    id: &str,
    params: &BTreeMap<String, Option<Param>>,
) -> Result<(), WsError> {
    let b = block(d, id)?;
    for (k, v) in params {
        match v {
            Some(v) => b.params.insert(k.clone(), v.clone()),
            None => b.params.remove(k),
        };
    }
    // a variadic block whose ports shrank loses the wires to the ports that are gone
    let live: Vec<String> = block_ports(b)
        .map_err(bad)?
        .into_iter()
        .map(|(n, _)| format!("{id}.{n}"))
        .collect();
    let p = format!("{id}.");
    let gone = |e: &String| e.starts_with(&p) && !live.contains(e);
    d.wires.retain(|w| !gone(&w.from) && !gone(&w.to));
    Ok(())
}

fn move_block(d: &mut Diagram, id: &str, at: [f64; 2]) -> Result<(), WsError> {
    if !finite(&at) {
        return Err(bad("position must be finite"));
    }
    block(d, id)?.at = Some(at);
    Ok(())
}

fn disconnect(d: &mut Diagram, from: &str, to: &str) -> Result<(), WsError> {
    let n = d.wires.len();
    d.wires.retain(|w| !(w.from == from && w.to == to));
    if d.wires.len() == n {
        return Err(bad(format!("no wire {from} -> {to}")));
    }
    Ok(())
}

fn set_model(
    d: &mut Diagram,
    dt: Option<f64>,
    substeps: Option<usize>,
    params: &Option<Vec<(String, f64)>>,
    publish: &Option<Vec<String>>,
) -> Result<(), WsError> {
    if let Some(dt) = dt {
        if !(dt.is_finite() && dt > 0.0) {
            return Err(bad("dt must be a positive number"));
        }
        d.dt = dt;
    }
    if substeps.is_some_and(|n| !(1..=MAX_SUBSTEPS).contains(&n)) {
        return Err(bad(format!("substeps must be from 1 to {MAX_SUBSTEPS}")));
    }
    d.substeps = substeps.or(d.substeps);
    if let Some(p) = params {
        d.params = p.clone();
    }
    if let Some(p) = publish {
        d.publish = Some(p.clone());
    }
    Ok(())
}

fn arrange(d: &mut Diagram, req: &ArrangeRequest) -> Result<Vec<Moved>, WsError> {
    let to = layout::arrange_at(d, req).map_err(WsError::Layout)?;
    Ok(to
        .into_iter()
        .map(|(i, to)| Moved {
            from: d.blocks[i].at.replace(to),
            id: d.blocks[i].id.clone(),
            to,
        })
        .collect())
}

fn apply(d: &mut Diagram, op: &Op) -> Result<Option<Vec<Moved>>, WsError> {
    let plain = |r: Result<(), WsError>| r.map(|()| None);
    match op {
        Op::AddBlock { id, ty, params, at } => plain(add_block(
            d,
            Block {
                id: id.clone(),
                ty: ty.clone(),
                params: params.clone(),
                at: *at,
            },
        )),
        Op::RemoveBlock { id } => plain(remove_block(d, id)),
        Op::SetParams { id, params } => plain(set_params(d, id, params)),
        Op::Move { id, at } => plain(move_block(d, id, *at)),
        Op::Connect { from, to } => plain(connect(d, from, to)),
        Op::Disconnect { from, to } => plain(disconnect(d, from, to)),
        Op::SetModel {
            dt,
            substeps,
            params,
            publish,
        } => plain(set_model(d, *dt, *substeps, params, publish)),
        Op::Arrange(req) => arrange(d, req).map(Some),
    }
}

/// `ops` applied in order to `d`; the blocks an arrange moved, if one ran.
pub fn apply_ops(d: &mut Diagram, ops: &[Op]) -> Result<Option<Vec<Moved>>, WsError> {
    let mut moved: Option<Vec<Moved>> = None;
    for op in ops {
        let Some(m) = apply(d, op)? else {
            continue;
        };
        // two arranges in one edit: keep each block's first `from` and last `to`
        let all = moved.get_or_insert_with(Vec::new);
        for x in m {
            match all.iter_mut().find(|y| y.id == x.id) {
                Some(y) => y.to = x.to,
                None => all.push(x),
            }
        }
    }
    // a block a later arrange put back where it started did not move
    if let Some(m) = &mut moved {
        m.retain(|x| x.from != Some(x.to));
    }
    Ok(moved)
}

/// `Workspace::edit` with the work (a layout can take a while) done on a snapshot, outside the lock; the lock is
/// taken again only to commit. If the diagram changed in between, the edit is refused with a `Conflict`, unless the
/// caller gave no `base_rev` (it asked for last-write-wins): then it is redone on the new snapshot, a few times.
pub fn edit_shared(
    ws: &Shared,
    name: &str,
    base_rev: Option<u64>,
    ops: &[Op],
) -> Result<Edited, WsError> {
    for _ in 0..if base_rev.is_none() { 4 } else { 1 } {
        match try_edit(ws, name, base_rev, ops) {
            Err(WsError::Conflict { .. }) if base_rev.is_none() => {}
            r => return r,
        }
    }
    // An edit without a base revision must land: after losing the race this often, apply it under the lock (a layout then
    // holds it, as before the layout moved off the lock).
    let mut w = ws.lock().unwrap();
    let (mut d, rev) = w.snapshot(name, None)?;
    let moved = apply_ops(&mut d, ops)?;
    w.commit_edit(name, rev, d, moved)
}

/// One optimistic edit: snapshot and lay out off the lock, then commit under it (`Conflict` when another edit landed first).
fn try_edit(ws: &Shared, name: &str, base_rev: Option<u64>, ops: &[Op]) -> Result<Edited, WsError> {
    let (mut d, rev) = ws.lock().unwrap().snapshot(name, base_rev)?;
    let moved = apply_ops(&mut d, ops)?;
    ws.lock().unwrap().commit_edit(name, rev, d, moved)
}

/// A whole diagram checked as ops would build it.
fn check(d: &Diagram) -> Result<(), WsError> {
    if d.version != 2 {
        return Err(bad(format!("unsupported version {}", d.version)));
    }
    let mut t = Diagram {
        blocks: vec![],
        wires: vec![],
        ..d.clone()
    };
    for b in &d.blocks {
        add_block(&mut t, b.clone())?;
    }
    (d.wires.iter()).try_for_each(|w| connect(&mut t, &w.from, &w.to))
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

impl Workspace {
    pub fn open(dir: &Path) -> Result<Workspace, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut w = Workspace {
            dir: dir.to_path_buf(),
            entries: BTreeMap::new(),
            seen: HashMap::new(),
            broken: HashMap::new(),
            high: HashMap::new(),
            tx: broadcast::channel(256).0,
        };
        w.rescan();
        Ok(w)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    pub fn list(&self) -> Vec<Summary> {
        (self.entries.iter())
            .map(|(n, e)| Summary {
                name: n.clone(),
                rev: e.rev,
                blocks: e.d.blocks.len(),
            })
            .collect()
    }

    pub fn get(&self, name: &str) -> Result<(Diagram, u64), WsError> {
        let e = self.entry(name)?;
        Ok((e.d.clone(), e.rev))
    }

    fn entry(&self, name: &str) -> Result<&Entry, WsError> {
        if !name_ok(name) {
            return Err(WsError::BadName(name.into()));
        }
        self.entries
            .get(name)
            .ok_or_else(|| WsError::NotFound(name.into()))
    }

    /// The revision a diagram gets when it is (re)created or reloaded: one past the highest it ever had.
    fn next_rev(&self, name: &str) -> u64 {
        self.high.get(name).map_or(1, |h| h + 1)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(format!("{name}.yaml"))
    }

    fn emit(
        &self,
        name: &str,
        rev: u64,
        kind: EventKind,
        diagram: Option<Diagram>,
        error: Option<String>,
    ) {
        // no subscriber is not an error
        self.tx
            .send(Event {
                name: name.into(),
                rev,
                kind,
                ports: diagram.as_ref().map(actions::ports),
                diagram,
                error,
            })
            .ok();
    }

    /// Write `d` (temp file, then rename), record it at `rev` and broadcast it.
    fn commit(&mut self, name: &str, d: Diagram, rev: u64) -> Result<u64, WsError> {
        let path = self.path(name);
        // unique per process and per call: another process may save the same diagram at the same moment
        static TMP: AtomicU64 = AtomicU64::new(0);
        let tmp = self.dir.join(format!(
            ".{name}.yaml.{}.{}.tmp",
            std::process::id(),
            TMP.fetch_add(1, Ordering::Relaxed)
        ));
        let saved = (|| {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(to_yaml(&d).as_bytes())?;
            f.sync_all()?; // on disk before the rename, so a crash never leaves an empty `<name>.yaml`
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = saved {
            std::fs::remove_file(&tmp).ok();
            return Err(io(e));
        }
        self.high.insert(name.into(), rev);
        if let Some(s) = std::fs::metadata(&path).ok().and_then(|m| sig(&m)) {
            self.seen.insert(name.into(), s);
        }
        self.broken.remove(name);
        self.emit(name, rev, EventKind::Changed, Some(d.clone()), None);
        self.entries.insert(name.into(), Entry { d, rev });
        Ok(rev)
    }

    pub fn create(&mut self, name: &str, d: Option<Diagram>) -> Result<u64, WsError> {
        if !name_ok(name) {
            return Err(WsError::BadName(name.into()));
        }
        if self.entries.contains_key(name) || self.path(name).exists() {
            return Err(WsError::Exists(name.into()));
        }
        let d = d.unwrap_or(Diagram {
            version: 2,
            dt: 0.05,
            substeps: None,
            params: vec![],
            blocks: vec![],
            wires: vec![],
            publish: None,
        });
        check(&d)?;
        let rev = self.next_rev(name);
        self.commit(name, d, rev)
    }

    /// The diagram and its revision for an edit based on `base_rev`, after a look at the disk: a hand edit that
    /// landed since the last poll is loaded first, and one that does not parse refuses the edit.
    fn current(&mut self, name: &str, base_rev: Option<u64>) -> Result<(Diagram, u64), WsError> {
        self.entry(name)?;
        let path = self.path(name);
        let on_disk = std::fs::metadata(&path).ok().filter(Metadata::is_file);
        if let Some(s) = on_disk.as_ref().and_then(sig) {
            if self.seen.insert(name.into(), s) != Some(s) {
                self.reload(name, &path);
            }
        }
        if let Some(why) = self.broken.get(name) {
            return Err(bad(format!(
                "{name}.yaml on disk does not parse ({why}): fix or remove it first"
            )));
        }
        let e = self.entry(name)?;
        match base_rev {
            Some(b) if b != e.rev => Err(WsError::Conflict { current: e.rev }),
            _ => Ok((e.d.clone(), e.rev)),
        }
    }

    /// The first half of an edit done outside the lock: see `edit_shared`.
    pub fn snapshot(
        &mut self,
        name: &str,
        base_rev: Option<u64>,
    ) -> Result<(Diagram, u64), WsError> {
        self.current(name, base_rev)
    }

    /// The second half: save `d`, made from `snapshot`'s diagram at `rev`, unless the diagram moved on since.
    pub fn commit_edit(
        &mut self,
        name: &str,
        rev: u64,
        d: Diagram,
        moved: Option<Vec<Moved>>,
    ) -> Result<Edited, WsError> {
        self.current(name, Some(rev))?;
        let rev = self.commit(name, d, rev + 1)?;
        Ok(Edited { rev, moved })
    }

    pub fn edit(
        &mut self,
        name: &str,
        base_rev: Option<u64>,
        ops: &[Op],
    ) -> Result<Edited, WsError> {
        let (mut d, rev) = self.current(name, base_rev)?;
        let moved = apply_ops(&mut d, ops)?;
        let rev = self.commit(name, d, rev + 1)?;
        Ok(Edited { rev, moved })
    }

    pub fn replace(
        &mut self,
        name: &str,
        base_rev: Option<u64>,
        d: Diagram,
    ) -> Result<u64, WsError> {
        let (_, rev) = self.current(name, base_rev)?;
        check(&d)?;
        self.commit(name, d, rev + 1)
    }

    pub fn delete(&mut self, name: &str) -> Result<(), WsError> {
        let rev = self.entry(name)?.rev;
        match std::fs::remove_file(self.path(name)) {
            // already gone (removed by hand since the last poll): the goal is met
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(io(e)),
            _ => {}
        }
        self.entries.remove(name);
        self.seen.remove(name);
        self.broken.remove(name);
        self.emit(name, rev, EventKind::Deleted, None, None);
        Ok(())
    }

    /// Reload what changed on disk since it was last read or written; the names that changed or vanished.
    /// A file that no longer parses keeps the last good diagram and emits an `Error` event.
    pub fn rescan(&mut self) -> Vec<String> {
        let mut changed = vec![];
        let mut on_disk = vec![];
        // An unreadable directory or entry says nothing about which files exist: keep everything as it is.
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return changed;
        };
        for f in files {
            let Ok(f) = f else {
                return changed;
            };
            let p = f.path();
            let Some(name) = (p.extension().is_some_and(|e| e == "yaml"))
                .then(|| p.file_stem()?.to_str().map(String::from))
                .flatten()
                .filter(|n| name_ok(n))
            else {
                continue;
            };
            on_disk.push(name.clone());
            let Some(s) = f.metadata().ok().and_then(|m| sig(&m)) else {
                continue;
            };
            if self.seen.insert(name.clone(), s) == Some(s) {
                continue;
            }
            if self.reload(&name, &p) {
                changed.push(name);
            }
        }
        let gone: Vec<String> = self
            .entries
            .keys()
            .filter(|n| !on_disk.contains(n))
            .cloned()
            .collect();
        for n in gone {
            let e = self.entries.remove(&n).expect("listed above");
            self.seen.remove(&n);
            self.broken.remove(&n);
            self.emit(&n, e.rev, EventKind::Deleted, None, None);
            changed.push(n);
        }
        changed
    }

    /// Read `name` from `p`: a diagram replaces the entry (true), one that does not parse is remembered as broken
    /// and announced, a file that is not version 2 is ignored.
    fn reload(&mut self, name: &str, p: &Path) -> bool {
        match Self::load(p) {
            Ok(Some(d)) => {
                let rev = self.next_rev(name);
                self.high.insert(name.into(), rev);
                self.broken.remove(name);
                self.emit(name, rev, EventKind::Changed, Some(d.clone()), None);
                self.entries.insert(name.into(), Entry { d, rev });
                true
            }
            Ok(None) => false,
            Err(e) => {
                let rev = self.entries.get(name).map_or(0, |e| e.rev);
                let msg = format!("{name}.yaml: {e}");
                self.emit(name, rev, EventKind::Error, None, Some(msg));
                self.broken.insert(name.into(), e);
                false
            }
        }
    }

    /// `Ok(None)`: not a version 2 file, ignored.
    fn load(p: &Path) -> Result<Option<Diagram>, String> {
        let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
        match serde_saphyr::from_str::<Version>(&text)
            .map_err(|e| e.to_string())?
            .version
        {
            2 => parse(&text).map(Some),
            _ => Ok(None),
        }
    }
}
