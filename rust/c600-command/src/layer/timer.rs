//! Only pauses add time. A replay never starts a clock, even for an unpaired start.
use super::*;
use solve_record::{number, or_null, text};
use std::sync::Mutex;

pub const START: &str = "session.timer.start";
pub const STOP: &str = "session.timer.stop";
pub const REPORT: &str = "session.report";

#[derive(Default)]
pub(super) struct Timer {
    totals: BTreeMap<u64, u64>,
    open: Option<Open>,
    interrupted: bool,
    /// The next `app.exit` is the end of the session ([`CommandLayer::leave`]).
    leaves: bool,
    /// An `app.exit` has completed.
    pub(super) exited: bool,
}

struct Open {
    utc: String,
    key: String,
    live: Option<Arc<Pulse>>,
    recovered: u64,
}

/// A worker shares only the clock and the last sample. A long gap freezes both
/// the displayed time and the next pause at that sample, even before the worker wakes.
pub struct Pulse {
    pub key: String,
    clock: Arc<dyn Clock>,
    start: Duration,
    last: Mutex<Duration>,
}

impl Pulse {
    pub fn sample(&self, tick: bool) -> (u64, bool) {
        let mut last = self.last.lock().unwrap();
        let now = self.clock.now().saturating_sub(self.start);
        if now.saturating_sub(*last) > Duration::from_secs(60) {
            return (last.as_secs(), true);
        }
        if tick {
            *last = now;
        }
        (now.as_secs(), false)
    }
}

impl Open {
    fn elapsed(&self) -> (u64, bool) {
        self.live.as_ref().map_or((self.recovered, true), |pulse| pulse.sample(false))
    }
}

fn entry(row: &str, solve: u64, utc: &str, pause: Option<(u64, bool)>) -> RecordWrite {
    let mut payload = json::object([("solve", number(solve)), ("utc", text(utc))]);
    if let (Value::Object(fields), Some((seconds, interrupted))) = (&mut payload, pause) {
        fields.insert("seconds".into(), number(seconds));
        fields.insert("interrupted".into(), Value::Bool(interrupted));
    }
    RecordWrite { name: row.into(), value: Some(RecordValue { payload, provenance: row.into() }) }
}

impl<S: Store> CommandLayer<S> {
    pub(super) fn timer_valid(&self, t: &Transaction) -> bool {
        let owned = |w: &RecordWrite| w.name.starts_with(START) || w.name.starts_with(STOP);
        if !matches!(&*t.row, START | STOP) || t.budget.is_some() {
            return !t.record.iter().chain(&t.records).any(owned);
        }
        let [write] = &*t.records else { return false };
        let Some(value) = &write.value else { return false };
        let p = &value.payload;
        let Some(utc) = p.get("utc").and_then(Value::as_str) else { return false };
        let pause = if t.row == STOP {
            let (Some(n), Some(Value::Bool(b))) = (nat(p.get("seconds")), p.get("interrupted")) else { return false };
            Some((n, *b))
        } else {
            None
        };
        let solve = self.completion.solve;
        t.kind == TransactionKind::Workspace
            && !t.confirm
            && t.budget.is_none()
            && t.recipe == Value::Null
            && self.timer.open.is_some() == pause.is_some()
            && notes::read_utc(utc).is_some()
            && *write == entry(&t.row, solve, utc, pause)
            && t.result.as_ref() == Some(&digest(p))
    }

    pub(super) fn follow_timer(&mut self, t: &Transaction) {
        let solve = self.completion.solve;
        if solve == t.order
            && (self.scramble_at(solve).is_some() || self.completion.practice || !self.timer.totals.is_empty())
        {
            self.timer.totals.entry(solve).or_default();
        }
        if !matches!(&*t.row, START | STOP) || t.budget.is_some() {
            return;
        }
        let p = &t.records[0].value.as_ref().unwrap().payload;
        let total = self.timer.totals.entry(solve).or_default();
        self.timer.open = if t.row == START {
            let utc = p.get("utc").unwrap().as_str().unwrap().to_owned();
            Some(Open { utc, key: digest(&t.to_json()), live: None, recovered: 0 })
        } else {
            *total = total.saturating_add(nat(p.get("seconds")).unwrap());
            None
        };
    }

    pub fn timer_open(&self) -> bool {
        self.timer.open.is_some()
    }

    pub fn timer_interrupted(&self) -> bool {
        self.timer.open.as_ref().is_some_and(|o| o.elapsed().1)
    }

    pub fn take_interruption(&mut self) -> bool {
        std::mem::take(&mut self.timer.interrupted)
    }

    pub fn solve_time(&self) -> Value {
        let open = self.timer.open.as_ref();
        let (elapsed, gap) = open.map_or((0, false), Open::elapsed);
        let sum = self.timer.totals.get(&self.completion.solve).map(|n| number(n.saturating_add(elapsed)));
        let running = open.is_some() && !gap;
        json::object([
            ("seconds", or_null(sum)),
            ("running", Value::Bool(running)),
            ("since", or_null(open.filter(|_| running).map(|o| text(&o.utc)))),
            ("interrupted", Value::Bool(self.timer.interrupted || gap)),
        ])
    }

    pub fn session_report(&self) -> Value {
        let puzzle = if self.jumbled.is_some() { "jumble-on" } else { "jumble-off" };
        json::object([
            ("puzzle", text(puzzle)),
            ("solve", number(self.completion.solve)),
            ("entries", number(self.order)),
            ("time", self.solve_time()),
        ])
    }

    pub(super) fn timer_action(&mut self, meta: Meta) -> Result<(Option<u64>, Status), Error> {
        self.availability(&meta.row)?;
        let starting = meta.row == START;
        if starting && self.timer_interrupted() {
            self.pause_timer()?;
        }
        if meta.row == REPORT || starting == self.timer_open() {
            let kind = if meta.row == REPORT { CompletionKind::Query } else { CompletionKind::Workspace };
            let done = Completion { kind, revision: self.revision.clone(), result: None };
            return Ok((None, Status::Completed(done)));
        }
        let now = self.clock.now();
        let utc = self
            .note(self.order + 1, None, None)
            .ok_or_else(|| Error::new(code::ARGUMENT_FORM, "No UTC time is available."))?
            .utc;
        let pause = self.timer.open.as_ref().map(Open::elapsed);
        let write = entry(&meta.row, self.completion.solve, &utc, pause);
        let result = digest(&write.value.as_ref().unwrap().payload);
        let writes = self.checked_writes(&meta.row, &result, Cow::Owned(vec![write]))?;
        let job = self.next_job();
        let answer = self.transact(self.workspace_adoption(meta, job, writes, None))?;
        if matches!(answer.1, Status::Completed(_)) {
            self.timer.interrupted |= pause.is_some_and(|(_, gap)| gap);
            if let Some(open) = self.timer.open.as_mut() {
                let (key, clock, last) = (open.key.clone(), self.clock.clone(), Mutex::default());
                let pulse = Arc::new(Pulse { key, clock, start: now, last });
                self.store.watch_timer(Arc::downgrade(&pulse));
                open.live = Some(pulse);
            }
        }
        Ok(answer)
    }

    pub(super) fn interrupt_timer(&mut self) {
        let Some(open) = self.timer.open.as_mut() else { return };
        open.live = None;
        self.timer.interrupted = true;
        open.recovered = self.store.timer_seconds(&open.key);
        if !self.store.opening_pending() && self.recovery.is_none() {
            let _ = self.pause_timer();
        }
    }

    pub(super) fn pause_timer(&mut self) -> Result<(), Error> {
        if !self.timer_open() {
            return Ok(());
        }
        let epoch = self.revision.epoch;
        let command = format!("pause/{epoch}/{}/timer", self.order);
        let i = Invocation { command, row: STOP.into(), args: json::object([]), token: None, epoch, budget: None };
        let request = self.request(&Caller::Shell, &i, &[]);
        match self.timer_action(Meta::of(&Caller::Shell, &i, &request))?.1 {
            Status::Completed(_) => Ok(()),
            Status::Failed(e) => Err(e),
            _ => Err(Error::new(code::COMMIT_FATE, "The pause could not be confirmed.")),
        }
    }

    /// Whether the next `app.exit` is the end of the session. The window sends that row before its solver has said yes to
    /// closing, and a solver who stays keeps their running time, so only the host's own close says so. One that is refused
    /// takes it back.
    pub fn leave(&mut self, leaves: bool) {
        self.timer.leaves = leaves;
    }

    /// Whether the time still runs behind a completed `app.exit`: a host that goes without a close pauses it then.
    pub fn time_runs_behind_exit(&self) -> bool {
        self.timer.exited && self.timer_open()
    }

    /// The exit that ends the session pauses its time ([`CommandLayer::leave`]). A pause that cannot be written does not
    /// keep the solver in: the next opening ends the stretch as an interruption.
    pub(super) fn pause_before_exit(&mut self) {
        if self.timer.leaves {
            let _ = self.pause_timer();
        }
    }

    /// Stops the time in front of steps that leave the solve, and only when they get there: a way that ends before leaves
    /// the solve its time. What refuses a step is a lock: one that it lets go without the solver's word (LI.26), or one
    /// that the solver set after the turns were made, which no step of the moves takes back (ADR-D01.14). So with a lock
    /// about, the steps are tried first. An undo of the opening lands whole or not at all.
    pub(super) fn pause_before_steps(&mut self, direction: Direction, count: u64, confirm: bool) -> Result<(), Error> {
        let steps: Vec<u64> =
            self.stack(History::Moves, direction).iter().rev().take(count as usize).copied().collect();
        let Some(edge) = steps.iter().position(|&n| self.crosses_solve(n)).filter(|_| self.timer_open()) else {
            return Ok(());
        };
        let whole = direction == Direction::Undo && self.opening_undo.is_some();
        let way = &steps[..if whole { steps.len() } else { edge + 1 }];
        let locks = |step| matches!(self.changes.get(step), Some(Change::Protection { .. }));
        if !self.locks().is_empty() || way.iter().any(locks) {
            let (caller, row) = (Caller::Shell, ROLLBACK_ROW.to_owned());
            let (command, request) = (String::new(), String::new());
            let step = Meta { caller, command, row, request, confirm, stored: None };
            if self.rehearse(vec![step; way.len()], direction).is_err() {
                return Ok(());
            }
        }
        self.pause_timer()
    }

    /// The seconds of the stretch that runs, as [`CommandLayer::solve_time`] counts them, and 0 while none does.
    pub(super) fn timer_elapsed(&self) -> u64 {
        self.timer.open.as_ref().map_or(0, |open| open.elapsed().0)
    }

    /// Whether the time was ever taken in this session.
    pub(super) fn time_known(&self) -> bool {
        self.timer.open.is_some() || !self.timer.totals.is_empty()
    }
}
