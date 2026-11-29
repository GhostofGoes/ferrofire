//! The live run: a compiled model stepping on its own thread at its `dt` of wall clock, with values broadcast as
//! `RunEvent`s and writes from the browser or an agent checked one by one. A run belongs to no subscriber: it goes on
//! until it is stopped, its diagram is deleted, or it fails.

use super::actions::{self, Issue, TagInfo};
use super::workspace::{Event, EventKind};
use crate::model::diagram::{Diagram, Dir, Param};
use crate::model::{Kind, Model, Value, WriteSpec};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::broadcast::{self, error::RecvError};

/// Runs at once, across all diagrams.
const MAX_RUNS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunEvent {
    pub name: String,
    pub rev: u64,
    /// Simulated seconds.
    pub t: f64,
    /// The longest step since the last event, in milliseconds.
    pub step_ms: f64,
    /// Steps so far that finished after their deadline plus `dt`.
    pub overruns: u64,
    /// Every published tag and model input, binary as 0 or 1.
    pub values: BTreeMap<String, f64>,
    /// Every block output port, keyed `block.port`.
    pub ports: BTreeMap<String, f64>,
    /// Set once, on the final event: `stopped`, `deleted` or `error: ...`.
    pub stopped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Refusal {
    pub tag: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RunError {
    NotRunning,
    Gone,
    AlreadyRunning,
    TooMany,
    Load(Issue),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::NotRunning => f.write_str("no live run for this diagram"),
            Self::Gone => f.write_str("the diagram was deleted"),
            Self::AlreadyRunning => f.write_str("this diagram is already running"),
            Self::TooMany => write!(f, "{MAX_RUNS} runs are going: stop one first"),
            Self::Load(i) => f.write_str(&i.message),
        }
    }
}

/// How often to publish: `ms` clamped to 50..=1000, 100 when absent.
pub fn publish_interval(ms: Option<u64>) -> Duration {
    Duration::from_millis(ms.unwrap_or(100).clamp(50, 1000))
}

/// `f`, with a panic turned into its message.
pub fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|p| {
        match (p.downcast_ref::<&str>(), p.downcast_ref::<String>()) {
            (Some(s), _) => s.to_string(),
            (_, Some(s)) => s.clone(),
            _ => "panicked".to_string(),
        }
    })
}

struct Run {
    stop: AtomicBool,
    reason: Mutex<String>,
    writes: Mutex<Vec<(String, Value)>>,
    latest: Mutex<Option<RunEvent>>,
    tags: Vec<TagInfo>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

type Table = Arc<Mutex<HashMap<String, Arc<Run>>>>;

pub struct Runs {
    tx: broadcast::Sender<RunEvent>,
    table: Table,
}

/// What an event is made of.
struct Probe {
    name: String,
    rev: u64,
    dt: f64,
    tags: Vec<String>,
    /// (`block.port`, the model symbol that holds its value)
    ports: Vec<(String, String)>,
}

impl Probe {
    fn event(&self, m: &Model, k: u64, step_ms: f64, overruns: u64) -> RunEvent {
        let value = |sym: &str| m.peek(sym);
        let ports = self.ports.iter();
        RunEvent {
            name: self.name.clone(),
            rev: self.rev,
            t: k as f64 * self.dt,
            step_ms,
            overruns,
            values: (self.tags.iter())
                .filter_map(|t| Some((t.clone(), value(t)?)))
                .collect(),
            ports: ports
                .filter_map(|(key, sym)| Some((key.clone(), value(sym)?)))
                .collect(),
            stopped: None,
        }
    }
}

/// Every output port of the diagram as (`block.port`, model symbol). An `input` block's value lives under its tag.
fn out_ports(d: &Diagram) -> Vec<(String, String)> {
    let symbol = |b: &str, key: String| {
        let tag = (d.blocks.iter()).find(|x| x.id == b && x.ty == "input");
        match tag.and_then(|x| x.params.get("tag")) {
            Some(Param::Text(t)) => t.clone(),
            _ => key,
        }
    };
    let outs = |(b, ps): (String, Vec<actions::PortInfo>)| {
        (ps.into_iter())
            .filter(|p| p.dir == Dir::Out)
            .map(|p| format!("{b}.{}", p.name))
            .map(|key| (key.clone(), symbol(&b, key)))
            .collect::<Vec<_>>()
    };
    actions::ports(d).into_iter().flat_map(outs).collect()
}

/// A write as a model value, when the tag takes it.
fn judge(t: &TagInfo, v: &serde_json::Value) -> Result<Value, String> {
    let val = match v {
        serde_json::Value::Bool(b) => Some(Value::Binary(*b)),
        serde_json::Value::Number(n) => n.as_f64().map(Value::Analog),
        _ => None,
    }
    .ok_or_else(|| format!("`{}`: the value must be a number or a bool", t.tag))?;
    let spec = WriteSpec {
        kind: if t.kind == "binary" {
            Kind::Binary
        } else {
            Kind::Analog
        },
        min: t.min.unwrap_or(f64::NEG_INFINITY),
        max: t.max.unwrap_or(f64::INFINITY),
    };
    spec.check(&t.tag, val).map(|()| val)
}

impl Runs {
    pub fn new(tx: broadcast::Sender<RunEvent>) -> Runs {
        Runs {
            tx,
            table: Table::default(),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RunEvent> {
        self.tx.subscribe()
    }

    /// Compile `d` and start stepping it, publishing about every `publish`. Returns the tags the run can be asked
    /// about and written to. `exists` is asked once the run is registered: a diagram deleted while it compiled would
    /// otherwise leave a run nothing stops.
    pub fn start(
        &self,
        name: &str,
        d: &Diagram,
        rev: u64,
        dir: &Path,
        publish: Duration,
        exists: impl FnOnce() -> bool,
    ) -> Result<Vec<TagInfo>, RunError> {
        let m = actions::load(d, dir).map_err(RunError::Load)?;
        let tags = actions::tags_of(&m);
        let probe = Probe {
            name: name.to_string(),
            rev,
            dt: m.dt,
            tags: tags.iter().map(|t| t.tag.clone()).collect(),
            ports: out_ports(d),
        };
        let every = ((publish.as_secs_f64() / m.dt).round() as u64).max(1);
        let first = probe.event(&m, 0, 0.0, 0);
        let run = Arc::new(Run {
            stop: AtomicBool::new(false),
            reason: Mutex::new("stopped".into()),
            writes: Mutex::default(),
            latest: Mutex::new(Some(first.clone())),
            tags: tags.clone(),
            handle: Mutex::default(),
        });
        // held until the thread is registered, so a run that ends at once still finds its entry
        let mut table = self.table.lock().unwrap();
        if table.contains_key(name) {
            return Err(RunError::AlreadyRunning);
        }
        if table.len() >= MAX_RUNS {
            return Err(RunError::TooMany);
        }
        let _ = self.tx.send(first);
        let (r, tx, t) = (run.clone(), self.tx.clone(), self.table.clone());
        let handle = std::thread::spawn(move || {
            let reason = guarded(|| drive(m, &r, &probe, every, &tx))
                .unwrap_or_else(|e| format!("error: {e}"));
            let mut table = t.lock().unwrap();
            if table.get(&probe.name).is_some_and(|x| Arc::ptr_eq(x, &r)) {
                table.remove(&probe.name);
            }
            drop(table);
            let last = r.latest.lock().unwrap().take();
            if let Some(last) = last {
                let _ = tx.send(RunEvent {
                    stopped: Some(reason),
                    ..last
                });
            }
        });
        *run.handle.lock().unwrap() = Some(handle);
        table.insert(name.to_string(), run);
        drop(table);
        if !exists() {
            let _ = self.stop(name, "deleted");
            return Err(RunError::Gone);
        }
        Ok(tags)
    }

    fn get(&self, name: &str) -> Result<Arc<Run>, RunError> {
        let run = self.table.lock().unwrap().get(name).cloned();
        run.ok_or(RunError::NotRunning)
    }

    /// Queue the writes the run's tags accept; the others come back with their reasons.
    pub fn write(
        &self,
        name: &str,
        writes: &[(String, serde_json::Value)],
    ) -> Result<Vec<Refusal>, RunError> {
        let run = self.get(name)?;
        let (mut refused, mut accepted) = (vec![], vec![]);
        for (tag, v) in writes {
            let judged = match run.tags.iter().find(|t| t.tag == *tag) {
                Some(t) if t.writable => judge(t, v),
                Some(TagInfo {
                    refused: Some(r), ..
                }) => Err(r.clone()),
                _ => Err(format!("`{tag}` is unknown or read-only")),
            };
            match judged {
                Ok(val) => accepted.push((tag.clone(), val)),
                Err(reason) => refused.push(Refusal {
                    tag: tag.clone(),
                    reason,
                }),
            }
        }
        run.writes.lock().unwrap().extend(accepted);
        Ok(refused)
    }

    /// End a run and wait for its final event, which carries `reason`.
    pub fn stop(&self, name: &str, reason: &str) -> Result<(), RunError> {
        let run = (self.table.lock().unwrap().remove(name)).ok_or(RunError::NotRunning)?;
        *run.reason.lock().unwrap() = reason.to_string();
        run.stop.store(true, Ordering::Release);
        let handle = run.handle.lock().unwrap().take();
        if let Some(h) = handle {
            h.thread().unpark();
            let _ = h.join();
        }
        Ok(())
    }

    /// The latest event of a running diagram.
    pub fn status(&self, name: &str) -> Option<RunEvent> {
        let run = self.get(name).ok()?;
        let latest = run.latest.lock().unwrap().clone();
        latest
    }

    /// The names of the running diagrams, sorted.
    pub fn list(&self) -> Vec<String> {
        let mut v: Vec<String> = self.table.lock().unwrap().keys().cloned().collect();
        v.sort_unstable();
        v
    }
}

/// Step until stopped or until a published value is not finite; the reason the run ended. The deadline for step k
/// is `t0 + k*dt`, as in `bennu::engine`.
fn drive(
    mut m: Model,
    run: &Run,
    p: &Probe,
    every: u64,
    tx: &broadcast::Sender<RunEvent>,
) -> String {
    let t0 = Instant::now();
    let at = |k: u64| t0 + Duration::from_secs_f64(k as f64 * p.dt);
    let (mut k, mut worst, mut overruns) = (0u64, 0.0f64, 0u64);
    loop {
        if run.stop.load(Ordering::Acquire) {
            return run.reason.lock().unwrap().clone();
        }
        let now = Instant::now();
        if now < at(k) {
            std::thread::park_timeout(at(k) - now);
            continue;
        }
        let queued = std::mem::take(&mut *run.writes.lock().unwrap());
        m.apply_writes(&queued);
        m.step(p.dt);
        k += 1;
        let done = Instant::now();
        worst = worst.max((done - now).as_secs_f64() * 1e3);
        overruns += u64::from(done > at(k));
        if k % every == 0 {
            let ev = p.event(&m, k, worst, overruns);
            worst = 0.0;
            if let Some((n, _)) = (ev.values.iter().chain(&ev.ports)).find(|(_, x)| !x.is_finite())
            {
                return format!("error: `{n}` is not finite at t={}", ev.t);
            }
            *run.latest.lock().unwrap() = Some(ev.clone());
            let _ = tx.send(ev);
        }
    }
}

/// Stop the run of every diagram that is deleted, until `events` closes. `exists` answers, after the receiver has
/// fallen behind and so may have missed a deletion, whether a diagram is still there.
pub fn watch_deleted(
    mut events: broadcast::Receiver<Event>,
    runs: Arc<Runs>,
    exists: impl Fn(&str) -> bool,
) {
    loop {
        match events.blocking_recv() {
            Ok(e) if e.kind == EventKind::Deleted => {
                let _ = runs.stop(&e.name, "deleted");
            }
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => {
                for n in runs.list().iter().filter(|n| !exists(n)) {
                    let _ = runs.stop(n, "deleted");
                }
            }
            Err(RecvError::Closed) => return,
        }
    }
}
