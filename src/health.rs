//! Provider health tags: how late the engine ticks run, and whether the last solve converged. Served and published by
//! `ferrofire run` after the model's own tags (not part of any model; `--no-health-tags` leaves them out).

use crate::model::Value;
use std::time::{Duration, Instant};

pub const TAGS: [&str; 4] = [
    "ferrofire.overruns",
    "ferrofire.lag_ms",
    "ferrofire.worst_tick_ms",
    "ferrofire.converged",
];

/// At most one overrun log line per this long.
const LOG_EVERY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Health {
    pub overruns: u64,
    pub lag_ms: f64,
    pub worst_tick_ms: f64,
    pub converged: bool,
    last_log: Option<Instant>,
}

impl Default for Health {
    fn default() -> Self {
        Self::new()
    }
}

impl Health {
    /// No late ticks yet, converged (`const` so the engine can keep one in a `static`).
    pub const fn new() -> Self {
        Health {
            overruns: 0,
            lag_ms: 0.0,
            worst_tick_ms: 0.0,
            converged: true,
            last_log: None,
        }
    }

    /// One finished tick: it took `tick`, and the next deadline is `lag` behind the clock. Returns the log line when the
    /// tick was late and no line went out in the last 10 s.
    pub fn record(
        &mut self,
        tick: Duration,
        lag: Duration,
        dt: f64,
        converged: bool,
        now: Instant,
    ) -> Option<String> {
        let ms = tick.as_secs_f64() * 1e3;
        self.lag_ms = lag.as_secs_f64() * 1e3;
        self.worst_tick_ms = self.worst_tick_ms.max(ms);
        self.converged = converged;
        if tick.as_secs_f64() <= dt {
            return None;
        }
        self.overruns += 1;
        if self
            .last_log
            .is_some_and(|t| now.duration_since(t) < LOG_EVERY)
        {
            return None;
        }
        self.last_log = Some(now);
        Some(format!(
            "Warn: tick took {ms:.1} ms (dt {:.0} ms); {} late ticks, lag {:.1} ms",
            dt * 1e3,
            self.overruns,
            self.lag_ms
        ))
    }

    pub fn values(&self) -> [(&'static str, Value); 4] {
        [
            (TAGS[0], Value::Analog(self.overruns as f64)),
            (TAGS[1], Value::Analog(self.lag_ms)),
            (TAGS[2], Value::Analog(self.worst_tick_ms)),
            (TAGS[3], Value::Binary(self.converged)),
        ]
    }
}
