//! The solver's own plan of the 35 orbits (ADR-D01.64, .78 and .88, revision 7; P4-H; draft).
//!
//! - A solve has one plan, the record `plan/<solve>` ([`super::kept::Plan`]), `<solve>` being the action that began the
//!   solve, so a new solve begins without one and a step back into an earlier solve gives that solve's plan again.
//! - [`SET`] writes it, all of its edits or none. An edit is no step of a history: no undo reaches it, and it takes no redo
//!   away. The version before stays in the journal.
//! - The seconds of an orbit are the running time of the solve while it was the working orbit. The journal has the seconds
//!   of each stretch and the actions that changed the orbit, and the notes have the times of day of those actions, so a
//!   stretch is cut at whole seconds and its parts always make the whole.
//! - [`TAKE`] takes over what the plan says for the orbit that is next, as one step of the desk's history that also brings
//!   back the orbit, the Target and the buffers from before. It checks everything first, asks once where a Target or a buffer
//!   would be let go, and prepares, runs and locks nothing. The engine keeps no chosen tool: the result names it.
//! - All of it is the solver's: an order, a note, a tool or a buffer that the solver did not write is an empty list or
//!   `null` in every answer, and `next` is the first orbit of the solver's own order that is neither finished nor put aside.

use super::kept::{planned_pair, Kept, OrbitPlan, Plan, PlanTool};
use super::marks::none;
use super::solve_record::{number, or_null, text};
use super::timer::{START, STOP};
use super::*;
use c600_kernel::ORBITS;

/// H-08's row that writes the plan.
pub const SET: &str = "solve.plan.set";
/// H-08's row that takes over what the plan says for an orbit.
pub const TAKE: &str = "solve.plan.take";
/// The prefix of the records that a `PlanRef` names, the plan of a solve: `plan/<the action that began the solve>`
/// ([`super::kept::Plan`]).
pub const PREFIX: &str = "plan/";
/// The row that writes under it, and no other does ([`super::OWNERS`]).
pub(super) const WRITERS: [&str; 1] = [SET];
/// The most edits of one press.
pub const EDITS: usize = 64;
/// The most characters of a note, of the line for tomorrow and of the name of a tool.
pub const LENGTH: usize = 500;

pub(super) fn row(id: &str) -> bool {
    id == SET || id == TAKE
}

fn name_of(solve: u64) -> String {
    format!("{PREFIX}{solve}")
}

/// The plan that [`SET`] wrote as `held`, and `None` for anything else.
fn read(held: &RecordValue) -> Option<Plan> {
    Plan::from_payload(&held.payload).filter(|_| held.provenance == SET)
}

fn form<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error::new(code::ARGUMENT_FORM, why))
}

/// What the solver wrote, `None` for nothing.
fn words(to: &Value, what: &str) -> Result<Option<String>, Error> {
    match to {
        Value::Null => Ok(None),
        Value::String(said) if said.chars().count() <= LENGTH => Ok(Some(said.clone()).filter(|said| !said.is_empty())),
        _ => form(format!("{what} is a text of at most {LENGTH} characters, or null")),
    }
}

fn ticked(to: &Value, what: &str) -> Result<Option<bool>, Error> {
    match to {
        Value::Null => Ok(None),
        Value::Bool(to) => Ok(Some(*to)),
        _ => form(format!("`{what}` is true, false or null")),
    }
}

/// The edits that make `plan` from an empty one, for a copy of its solve and for the judge of a stored one.
fn edits_of(plan: &Plan) -> Vec<Value> {
    let edit = |set: &str, orbit: Option<u64>, to: Option<Value>| {
        let mut edit = json::object([("set", text(set)), ("to", to?)]);
        if let (Value::Object(fields), Some(orbit)) = (&mut edit, orbit) {
            fields.insert("orbit".to_owned(), number(orbit));
        }
        Some(edit)
    };
    let order = (!plan.order.is_empty()).then(|| Value::Array(plan.order.iter().copied().map(number).collect()));
    let mut edits = vec![edit("order", None, order)];
    for (&orbit, own) in &plan.orbits {
        let fields = own.write();
        let of = |name: &str| fields.get(name).filter(|to| !matches!(to, Value::Null | Value::Bool(false))).cloned();
        edits.extend(["note", "tool", "buffers", "aside"].map(|set| edit(set, Some(orbit), of(set))));
    }
    edits.push(edit("tomorrow", None, plan.tomorrow.as_deref().map(text)));
    edits.push(edit("told", None, plan.told.map(Value::Bool)));
    edits.into_iter().flatten().collect()
}

/// What a take-over of the plan makes: its writes, what of the solver's roles they let go, and the digest that names the
/// plan, the orbit and the tool.
struct Taking {
    writes: Vec<RecordWrite>,
    let_go: Vec<String>,
    result: String,
}

/// What the journal says of the working orbit and of the running time, followed action by action.
#[derive(Default)]
pub(super) struct Hours {
    /// Each action that left another solve or another working orbit, with both, in their order.
    orbits: Vec<(u64, u64, Option<usize>)>,
    stretches: Vec<Stretch>,
}

/// One stretch of running time, from the action that started it to the one that ended it.
struct Stretch {
    start: u64,
    /// The time of day of its start.
    utc: String,
    /// The action that ended it, the solve that has its seconds, and these. `None` while the time runs.
    end: Option<(u64, u64, u64)>,
}

impl Hours {
    /// The solve and the working orbit that stood after the action `order`.
    fn stood(&self, order: u64) -> (u64, Option<usize>) {
        let at = self.orbits.partition_point(|(changed, ..)| *changed <= order);
        at.checked_sub(1).map_or((0, None), |at| (self.orbits[at].1, self.orbits[at].2))
    }

    /// The changes between the actions `after` and `before`.
    fn within(&self, after: u64, before: u64) -> &[(u64, u64, Option<usize>)] {
        let from = self.orbits.partition_point(|(order, ..)| *order <= after);
        &self.orbits[from..self.orbits.partition_point(|(order, ..)| *order < before).max(from)]
    }
}

/// The seconds from the time of day `from` to `to`, none where the clock was set back between them.
fn seconds_to(from: &str, to: &str) -> Option<u64> {
    let (from, to) = (notes::read_utc(from)?, notes::read_utc(to)?);
    Some(to.duration_since(from).map_or(0, |gone| gone.as_secs()))
}

impl<S: Store> CommandLayer<S> {
    /// The plan of the present solve, and the version of its record: 0 with an empty plan before the solver wrote one.
    fn own_plan(&self) -> (u64, Plan) {
        let held = self.records.get(&name_of(self.completion.solve));
        let plan = held.and_then(|held| read(held.value.as_ref()?));
        (held.map_or(0, |held| held.version), plan.unwrap_or_default())
    }

    /// Makes one edit in `plan`.
    fn edit(&self, plan: &mut Plan, edit: &Value) -> Result<(), Error> {
        let set = edit.get("set").and_then(Value::as_str).unwrap_or_default();
        let of_orbit = matches!(set, "note" | "tool" | "buffers" | "aside");
        if !of_orbit && !matches!(set, "order" | "tomorrow" | "told") {
            return form("an edit sets `order`, `note`, `tool`, `buffers`, `aside`, `tomorrow` or `told`");
        }
        let named = edit.as_object().map_or(0, BTreeMap::len) == if of_orbit { 3 } else { 2 };
        let to = edit.get("to").filter(|_| named && edit.get("orbit").is_some() == of_orbit);
        let Some(to) = to else {
            let of = if of_orbit { "`set`, `orbit` and `to`" } else { "`set` and `to`" };
            return form(format!("an edit of `{set}` has {of}"));
        };
        if !of_orbit {
            match set {
                "order" => plan.order = placed(to)?,
                "tomorrow" => plan.tomorrow = words(to, "the line for tomorrow")?,
                _ => plan.told = ticked(to, set)?,
            }
            return Ok(());
        }
        let orbit = roles::orbit_in(edit)?;
        let own = plan.orbits.entry(orbit as u64).or_default();
        match set {
            "note" => own.note = words(to, "a note")?,
            "tool" => own.tool = tool(to)?,
            "aside" => own.aside = ticked(to, set)?.unwrap_or(false),
            _ => own.buffers = self.planned_buffers(orbit, to)?,
        }
        Ok(())
    }

    /// The pair of `to`, each side a place of `orbit`. Without both it is none.
    fn planned_buffers(&self, orbit: usize, to: &Value) -> Result<Option<[Option<u64>; 2]>, Error> {
        let empty = |to: &Value| to.as_array() == Some(&[Value::Null, Value::Null]);
        if *to == Value::Null || empty(to) {
            return Ok(None);
        }
        let Some(pair) = planned_pair(to) else {
            return form("the buffers are two different places, of which one may be null, or null");
        };
        for place in pair.into_iter().flatten() {
            let inside = i64::try_from(place).is_ok_and(|place| self.is_of(orbit, place));
            if !inside {
                let why = format!("place {place} is outside O{orbit:02}");
                return Err(Error::new(code::NAMED_OBJECT_INVALID, why));
            }
        }
        Ok(Some(pair))
    }

    fn is_of(&self, orbit: usize, place: i64) -> bool {
        self.orbit_members().is_ok_and(|members| members[orbit].binary_search(&place).is_ok())
    }

    /// `plan` after `edits`, or why one of them cannot be made.
    fn after_edits(&self, mut plan: Plan, edits: &[Value]) -> Result<Plan, Error> {
        edits.iter().try_for_each(|edit| self.edit(&mut plan, edit))?;
        plan.orbits.retain(|_, own| *own != OrbitPlan::default());
        Ok(plan)
    }

    /// The write that makes the edits in `args`, or why it makes none.
    fn plan_write(&self, args: &Value) -> Result<RecordWrite, Error> {
        let Some(edits) = args.get("plan").and_then(Value::as_array).filter(|edits| edits.len() <= EDITS) else {
            return form(format!("`plan` is a list of at most {EDITS} edits"));
        };
        let (_, before) = self.own_plan();
        let plan = self.after_edits(before.clone(), edits)?;
        if plan == before {
            return none(code::NAMED_OBJECT_INVALID, "The plan says this already.");
        }
        Ok(self.plan_as(&plan))
    }

    fn plan_as(&self, plan: &Plan) -> RecordWrite {
        let value = RecordValue { payload: plan.to_payload(), provenance: SET.to_owned() };
        RecordWrite { name: name_of(self.completion.solve), value: Some(value) }
    }

    /// The orbit and the plan in `args`, when that is the newest version of this solve's plan and `orbit` is next in it.
    fn next_at(&self, args: &Value) -> Result<(u64, OrbitPlan), Error> {
        let named = args.get("plan").and_then(|plan| forms::record_ref(plan, PREFIX));
        let named = named.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`plan` names a version of a plan"))?;
        let orbit = roles::orbit_in(args)? as u64;
        self.plan_gate(TAKE)?;
        let (version, mut plan) = self.own_plan();
        if named != (&*name_of(self.completion.solve), version) || self.next_of(&plan)? != Some(orbit) {
            return none(code::REVISION_GONE, "The plan has changed since.");
        }
        Ok((orbit, plan.orbits.remove(&orbit).unwrap_or_default()))
    }

    /// The edits that make this solve's plan from an empty one, for a copy of the solve. [`SET`] takes [`EDITS`] at once.
    pub fn plan_edits(&self) -> Vec<Value> {
        edits_of(&self.own_plan().1)
    }

    /// `{"orbit", "plan", "tool"}` of a take-over, by the digest that its completion names, until the plan or the working
    /// orbit is another one. The engine keeps no chosen tool.
    pub fn plan_taken(&self, hash: &str) -> Option<Value> {
        let (version, plan) = self.own_plan();
        let orbit = self.working_orbit()? as u64;
        let tool = plan.orbits.get(&orbit).and_then(|own| own.tool.as_ref());
        let now = tool.map(|tool| self.tool_now(tool).unwrap_or_else(|_| tool.clone()));
        let taken = [None, now.as_ref()].map(|tool| self.taken(orbit, version, tool));
        taken.into_iter().find(|taken| digest(taken) == hash)
    }

    fn taken(&self, orbit: u64, version: u64, tool: Option<&PlanTool>) -> Value {
        json::object([
            ("orbit", number(orbit)),
            ("plan", json::object([("record", text(&name_of(self.completion.solve))), ("version", number(version))])),
            ("tool", or_null(tool.map(PlanTool::write))),
        ])
    }

    /// What a take-over with these arguments makes, or why it makes nothing. A replay does not ask again whether a module is
    /// there: only the host of that day could say it.
    fn taking(&self, args: &Value, replayed: bool) -> Result<Taking, Error> {
        let tick = |name: &str| match args.get(name) {
            Some(Value::Bool(ticked)) => Ok(*ticked),
            _ => form(format!("`{name}` is true or false")),
        };
        let (with_tool, with_buffers) = (tick("tool")?, tick("buffers")?);
        let (orbit, own) = self.next_at(args)?;
        let missing =
            |what: &str| Error::new(code::NAMED_OBJECT_INVALID, format!("The plan has no {what} for O{orbit:02}."));
        let tool = match own.tool.filter(|_| with_tool) {
            Some(tool) if replayed && matches!(tool, PlanTool::Module { .. }) => Some(tool),
            Some(tool) => Some(self.tool_now(&tool)?),
            None if with_tool => return Err(missing("tool")),
            None => None,
        };
        let buffers = match own.buffers.unwrap_or_default() {
            _ if !with_buffers => None,
            [Some(a), Some(b)] => Some([a as i64, b as i64]),
            [None, Some(_)] => return Err(missing("buffer A")),
            [Some(_), None] => return Err(missing("buffer B")),
            [None, None] => return Err(missing("buffer A and buffer B")),
        };
        let (writes, let_go) = self.to_orbit(orbit as usize, buffers)?;
        if writes.is_empty() && tool.is_none() {
            let why = format!("O{orbit:02} is the working orbit already, and no buffer would change.");
            return none(code::NAMED_OBJECT_INVALID, why);
        }
        let taken = self.taken(orbit, self.own_plan().0, tool.as_ref());
        Ok(Taking { writes, let_go, result: digest(&taken) })
    }

    /// `solve.plan.take {plan, orbit, tool, buffers}`: one action of the desk's history, once all of it is found to hold.
    /// Where only the tool is taken and no role changes there is nothing to step back to, so the press completes and names
    /// the tool without an action, and no redo is lost.
    fn take_plan(&mut self, meta: Meta, args: &Value) -> Result<(Option<u64>, Status), Error> {
        let Taking { writes, let_go, result } = self.taking(args, false)?;
        let asked = !let_go.is_empty();
        if asked && !meta.confirm {
            let why = format!("This lets go {}. It needs a confirmation.", let_go.join(", "));
            return none(code::CONFIRMATION_REQUIRED, why);
        }
        if writes.is_empty() {
            let result = Some(ResultRef { job: None, digest: result });
            let done = Completion { kind: CompletionKind::Workspace, revision: self.revision.clone(), result };
            return Ok((None, Status::Completed(done)));
        }
        let writes = self.checked_writes(TAKE, &result, Cow::Owned(writes))?;
        let job = self.next_job();
        let mut adoption = self.workspace_adoption(meta, job, writes, None);
        adoption.transaction.confirm = asked;
        self.transact(adoption)
    }

    /// Whether `stored` is a take-over of the present plan by the solver's press. The journal says which orbit and which
    /// buffers, and the digest of the result whether the tool was ticked.
    fn is_taking(&self, stored: &Transaction) -> bool {
        let payload = |name: &str| {
            let write = stored.records.iter().find(|write| write.name == name)?;
            Some(&write.value.as_ref()?.payload)
        };
        let orbit = payload(roles::ORBIT).and_then(|orbit| nat(orbit.get("orbit")));
        let orbit = orbit.or(self.working_orbit().map(|orbit| orbit as u64));
        let buffers =
            stored.records.first().and_then(|write| payload(&write.name)).is_some_and(|to| *to != Value::Null);
        let plan = [("record", text(&name_of(self.completion.solve))), ("version", number(self.own_plan().0))];
        let pressed = |tool: bool| {
            let args = json::object([
                ("buffers", Value::Bool(buffers)),
                ("orbit", or_null(orbit.map(number))),
                ("plan", json::object(plan.clone())),
                ("tool", Value::Bool(tool)),
            ]);
            self.taking(&args, true).is_ok_and(|taking| {
                taking.writes == stored.records
                    && stored.result.as_ref() == Some(&taking.result)
                    && stored.confirm != taking.let_go.is_empty()
            })
        };
        stored.kind == TransactionKind::Workspace
            && stored.caller == Caller::Shell
            && stored.budget.is_none()
            && [false, true].into_iter().any(pressed)
    }

    /// Whether a row of this file can be pressed now.
    pub(super) fn plan_gate(&self, row: &str) -> Result<(), Error> {
        match row {
            SET => Ok(()),
            _ => self.retained_mode(),
        }
    }

    /// The check of the arguments of a row of this file, for its availability.
    pub(super) fn check_plan(&self, row: &str, args: &Value) -> Result<(), Error> {
        match row {
            SET => self.plan_write(args).map(|_| ()),
            TAKE => self.taking(args, false).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// Carries out a row of this file. An edit is one durable write that no undo reaches.
    pub(super) fn write_plan(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        self.plan_gate(&invocation.row)?;
        let meta = Meta::of(caller, invocation, request);
        if invocation.row == TAKE {
            return self.take_plan(meta, &invocation.args);
        }
        let write = self.plan_write(&invocation.args)?;
        self.write_kept(meta, vec![write], None)
    }

    /// Whether a stored action under [`SET`], or one that writes a plan, is one that the solver's press made where the
    /// journal has it: the one plan of the present solve, which edits can make and which was another before.
    pub(super) fn replay_plan(&self, stored: &Transaction) -> Result<(), String> {
        let plan = |write: &RecordWrite| read(write.value.as_ref()?).filter(|_| write.name.starts_with(PREFIX));
        if stored.row == TAKE {
            let made = self.is_taking(stored).then_some(());
            return made.ok_or_else(|| "a take-over of a plan that no press of the solver makes".to_owned());
        }
        if stored.row != SET && !stored.record.iter().chain(&stored.records).any(|write| plan(write).is_some()) {
            return Ok(());
        }
        let made = |plan: Plan| {
            let same = self.after_edits(Plan::default(), &edits_of(&plan)).is_ok_and(|made| made == plan);
            same && plan != self.own_plan().1 && self.is_kept(stored, &[self.plan_as(&plan)])
        };
        match stored.row == SET && stored.records.first().and_then(plan).is_some_and(made) {
            true => Ok(()),
            false => Err(format!("a plan by `{}` that no press of the solver makes", stored.row)),
        }
    }

    /// Whether `orbit` is finished at the head, read from the labels alone, so that a reader of the journal that keeps no
    /// facts judges as the solve did. `None` with Jumble on.
    fn finished(&self, orbit: u64) -> Result<Option<bool>, Error> {
        if self.jumbled.is_some() {
            return Ok(None);
        }
        let (homes, labels) = (self.home_slots()?, self.current.labels());
        let home = |&place: &i64| homes.of(place as usize).iter().all(|&slot| labels[slot as usize] == slot as i32);
        Ok(Some(self.orbit_members()?[orbit as usize].iter().all(home)))
    }

    /// The first orbit of the solver's order that is neither finished nor put aside. Where it is not known which orbits
    /// are finished, as with Jumble on, there is none.
    fn next_of(&self, plan: &Plan) -> Result<Option<u64>, Error> {
        for &orbit in &plan.order {
            if plan.orbits.get(&orbit).is_some_and(|own| own.aside) {
                continue;
            }
            match self.finished(orbit)? {
                Some(true) => {}
                Some(false) => return Ok(Some(orbit)),
                None => return Ok(None),
            }
        }
        Ok(None)
    }

    /// `tool` as it stands now, or why it is not there. A macro is there while its record holds what it held at the version
    /// that the plan names, and the answer has the version of now: a step taken back and again brings the same macro back
    /// at a later one. The engine keeps the macros and asks the host about a module ([`ModuleVersions::there`]).
    fn tool_now(&self, tool: &PlanTool) -> Result<PlanTool, Error> {
        match tool {
            PlanTool::Macro { record, version } => {
                let named = self.macro_versions.get(&(record.clone(), *version));
                match self.records.get(record).filter(|held| named.is_some() && held.value.as_ref() == named) {
                    Some(held) => Ok(PlanTool::Macro { record: record.clone(), version: held.version }),
                    None => {
                        let gone = self.macro_pin(&tool.write()).err().map(|error| error.detail);
                        none(code::NAMED_OBJECT_INVALID, gone.unwrap_or_else(|| format!("`{record}` is another macro")))
                    }
                }
            }
            PlanTool::Module { module } => match self.module_there(module) {
                Some(true) => Ok(tool.clone()),
                Some(false) => none(code::NAMED_OBJECT_INVALID, format!("The module `{module}` is not there.")),
                None => none(code::NAMED_OBJECT_INVALID, format!("Nobody can say here whether `{module}` is there.")),
            },
        }
    }

    /// A tool as the readings give it: as it stands now, or as the plan names it where it is missing, with its name and
    /// whether it is missing, which is `null` for a module while no host can say.
    fn told_tool(&self, tool: &PlanTool) -> Value {
        let now = self.tool_now(tool);
        let (name, missing) = match tool {
            PlanTool::Macro { record, .. } => (record.strip_prefix(MACRO_PREFIX).unwrap_or(record), Some(now.is_err())),
            PlanTool::Module { module } => {
                (module.split('@').next().unwrap_or(module), self.module_there(module).map(|there| !there))
            }
        };
        let mut told = now.as_ref().unwrap_or(tool).write();
        if let Value::Object(fields) = &mut told {
            fields.insert("name".to_owned(), text(name));
            fields.insert("missing".to_owned(), or_null(missing.map(Value::Bool)));
        }
        told
    }

    /// Follows the action `t`, once the records, the solve and the timer have taken it over.
    pub(super) fn follow_hours(&mut self, t: &Transaction) {
        let now = (self.completion.solve, self.working_orbit());
        if self.hours.stood(t.order) != now {
            self.hours.orbits.push((t.order, now.0, now.1));
        }
        if !matches!(&*t.row, START | STOP) || t.budget.is_some() {
            return;
        }
        let Some(said) = t.records.first().and_then(|write| Some(&write.value.as_ref()?.payload)) else { return };
        match (&*t.row, self.hours.stretches.last_mut()) {
            (START, _) => {
                let utc = said.get("utc").and_then(Value::as_str).unwrap_or_default().to_owned();
                self.hours.stretches.push(Stretch { start: t.order, utc, end: None });
            }
            (_, Some(stretch)) => stretch.end = Some((t.order, now.0, nat(said.get("seconds")).unwrap_or(0))),
            _ => {}
        }
    }

    /// The stretches of running time: the action and the time of day of each start, the action of its end, the solve that
    /// has it and its seconds, as [`CommandLayer::solve_time`] counts them.
    fn stretches(&self) -> impl Iterator<Item = (u64, &str, u64, u64, u64)> {
        self.hours.stretches.iter().map(|stretch| {
            let (end, solve, seconds) =
                stretch.end.unwrap_or_else(|| (u64::MAX, self.completion.solve, self.timer_elapsed()));
            (stretch.start, &*stretch.utc, end, solve, seconds)
        })
    }

    /// The seconds of the present solve on each orbit, and with no working orbit in it last. All together are the seconds of
    /// [`CommandLayer::solve_time`]. An action whose time nobody knows counts as made at the same time as the one before.
    fn seconds_on(&self) -> [u64; ORBITS + 1] {
        let present = self.completion.solve;
        let place = |(solve, orbit): (u64, Option<usize>)| orbit.filter(|_| solve == present).unwrap_or(ORBITS);
        let mut on = [0u64; ORBITS + 1];
        for (start, utc, end, _, seconds) in self.stretches().filter(|(_, _, _, solve, _)| *solve == present) {
            let (mut at, mut stood) = (0, place(self.hours.stood(start)));
            for &(order, solve, orbit) in self.hours.within(start, end) {
                let noted = self.ledger.notes.get(&order).and_then(|note| seconds_to(utc, &note.utc));
                let cut = noted.unwrap_or(at).clamp(at, seconds);
                on[stood] = on[stood].saturating_add(cut - at);
                (at, stood) = (cut, place((solve, orbit)));
            }
            on[stood] = on[stood].saturating_add(seconds - at);
        }
        on
    }

    /// What the reading `solve.plan` answers: `{"plan": {"record", "version"}, "order", "tiles", "next", "tomorrow",
    /// "told", "seconds_elsewhere"}`. The version is 0 before the solver wrote a plan. `tiles` has the 35 orbits by their
    /// numbers, each with what is left of it, `null` while that is not known, as with Jumble on, how much of it the closed
    /// locks hold (`none`, `partial` or `whole`), and the seconds spent there, `null` while no time was ever taken in this
    /// solve. All of them and `seconds_elsewhere`, the time without a working orbit, are the seconds of the solve.
    pub fn solve_plan(&self, asked: &Value) -> Result<Value, Error> {
        if asked.as_object().is_none_or(|fields| !fields.is_empty()) {
            return none(code::ARGUMENT_FORM, "the plan of a solve takes no argument");
        }
        let (version, plan) = self.own_plan();
        let (members, facts) = (self.orbit_members()?, self.completion().facts.filter(|_| self.jumbled.is_none()));
        let left = |orbit: usize| {
            let row = facts.as_ref()?.orbits.iter().find(|row| usize::try_from(row.orbit) == Ok(orbit))?;
            Some(number((row.pieces - row.home) as u64))
        };
        let said = |own: &OrbitPlan| {
            let fields = own.write();
            let of = |name: &str| fields.get(name).cloned().unwrap_or(Value::Null);
            [of("note"), or_null(own.tool.as_ref().map(|tool| self.told_tool(tool))), of("buffers")]
        };
        let locks = self.shares()?;
        let hours = nat(self.solve_time().get("seconds")).map(|_| self.seconds_on());
        let on = |place: usize| or_null(hours.map(|hours| number(hours[place])));
        let nothing = OrbitPlan::default();
        let of = |orbit: u64| plan.orbits.get(&orbit).unwrap_or(&nothing);
        let tile = |orbit: usize| {
            let own = of(orbit as u64);
            let [note, tool, buffers] = said(own);
            json::object([
                ("orbit", number(orbit as u64)),
                ("left", or_null(left(orbit))),
                ("pieces", number(members[orbit].len() as u64)),
                ("lock", text(locks[orbit].name())),
                ("note", note),
                ("tool", tool),
                ("buffers", buffers),
                ("aside", Value::Bool(own.aside)),
                ("seconds", on(orbit)),
            ])
        };
        let next = self.next_of(&plan)?;
        let next = next.map(|orbit| {
            let [note, tool, buffers] = said(of(orbit));
            json::object([("orbit", number(orbit)), ("note", note), ("tool", tool), ("buffers", buffers)])
        });
        let reference = json::object([("record", text(&name_of(self.completion.solve))), ("version", number(version))]);
        Ok(json::object([
            ("plan", reference),
            ("order", Value::Array(plan.order.iter().copied().map(number).collect())),
            ("tiles", Value::Array((0..ORBITS).map(tile).collect())),
            ("next", or_null(next)),
            ("tomorrow", or_null(plan.tomorrow.as_deref().map(text))),
            ("told", or_null(plan.told.map(Value::Bool))),
            ("seconds_elsewhere", on(ORBITS)),
        ]))
    }

    /// What the reading `solve.day {since}` answers of the time from `since` on, a time of day as the notes write it:
    /// `{"since", "commits", "turns", "seconds", "finished", "goals", "macros", "macros_omitted", "marks", "tomorrow"}`.
    ///
    /// All solves of the session count, each action on the day of its own time, and an action without a time on no day.
    /// Commits, turns and macros are those that stand, as the record of a solve counts them. `finished` has the orbits that
    /// stand finished since an action of that time, `goals` the names of the goals that ended in it and `marks` how many
    /// were saved. What is not known is `null`, never 0. The host adds what it knows of the documents.
    pub fn solve_day(&self, asked: &Value) -> Result<Value, Error> {
        let since = asked.get("since").and_then(Value::as_str);
        let Some(since) = since.filter(|since| notes::read_utc(since).is_some() && only(asked, "since")) else {
            return form("a day takes `since`, a time in the form 2026-12-31T00:00:00Z");
        };
        let noted = |order: &u64| self.ledger.notes.get(order).is_some_and(|note| *note.utc >= *since);
        let mut solves: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for at in self.line() {
            if let Some(solve) = self.lines.tree.solve_of(at) {
                solves.entry(solve).or_default().push(at);
            }
        }
        let mut commits = BTreeMap::new();
        let mut finished = Some(BTreeSet::new());
        for (solve, steps) in solves {
            let today = |order: &u64| self.utc_of(solve, *order).is_some_and(|utc| utc >= since);
            let made: BTreeMap<u64, usize> =
                self.commits_of(solve, steps.iter()).0.into_iter().filter(|(order, _)| today(order)).collect();
            if made.is_empty() {
                continue;
            }
            commits.extend(made);
            let stands = self.finished_in(solve).flatten();
            finished = finished.zip(stands).map(|(mut finished, rows)| {
                let own = rows[1..].iter().enumerate();
                let own = own.filter(|(_, at)| at.is_some_and(|at| at > solve && today(&at)));
                finished.extend(own.map(|(orbit, _)| orbit as u64));
                finished
            });
        }
        let (macros, omitted) = self.macros_in(commits.keys(), true).unzip();
        let mut seconds = self.time_known().then_some(0u64);
        for (_, utc, _, _, whole) in self.stretches() {
            let before = seconds_to(utc, since).unwrap_or(0).min(whole);
            seconds = seconds.map(|seconds| seconds.saturating_add(whole - before));
        }
        let goals = self.tree_goals().into_iter().filter(|goal| goal.to.is_some_and(|to| noted(&(to + 1))));
        Ok(json::object([
            ("since", text(since)),
            ("commits", number(commits.len() as u64)),
            ("turns", number(commits.values().sum::<usize>() as u64)),
            ("seconds", or_null(seconds.map(number))),
            ("finished", or_null(finished.map(|orbits| Value::Array(orbits.into_iter().map(number).collect())))),
            ("goals", Value::Array(goals.map(|goal| text(&goal.name)).collect())),
            ("macros", or_null(macros)),
            ("macros_omitted", or_null(omitted.map(number))),
            ("marks", number(self.marks_saved().filter(|order| noted(order)).count() as u64)),
            ("tomorrow", or_null(self.own_plan().1.tomorrow.as_deref().map(text))),
        ]))
    }
}

fn only(asked: &Value, name: &str) -> bool {
    asked.as_object().is_some_and(|fields| fields.keys().all(|key| key == name))
}

/// The orbits of `to`, each a moving one with one place.
fn placed(to: &Value) -> Result<Vec<u64>, Error> {
    let to = match to {
        Value::Null => &[][..],
        Value::Array(orbits) => orbits,
        _ => return form("the order is a list of orbits, or null"),
    };
    let mut order = Vec::new();
    for orbit in to {
        let orbit =
            roles::moving(orbit.as_i64().ok_or_else(|| Error::new(code::ARGUMENT_FORM, "an orbit is a number"))?)?;
        if order.contains(&(orbit as u64)) {
            return none(code::NAMED_OBJECT_INVALID, format!("O{orbit:02} has two places in this order"));
        }
        order.push(orbit as u64);
    }
    Ok(order)
}

fn tool(to: &Value) -> Result<Option<PlanTool>, Error> {
    if *to == Value::Null {
        return Ok(None);
    }
    let tool = PlanTool::read(to).filter(|tool| {
        let (PlanTool::Macro { record: name, .. } | PlanTool::Module { module: name }) = tool;
        name.chars().count() <= LENGTH
    });
    let why = "a tool is a macro with its version, a module of your own with its version, a shipped module, or null";
    tool.map(Some).ok_or_else(|| Error::new(code::ARGUMENT_FORM, why))
}
