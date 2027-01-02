//! The solver's things in a practice copy (wiring round 2, W4): which of them the request takes, the sets that the locks of
//! the copy need beside them, and what the answer says.
//!
//! `things` of `session.practice` is an object of `macros`, `filters`, `keys`, `layouts` and `scripts`, each `true` or `false`.
//! A kind that it does not name comes along, so a request without it takes everything. The layer writes the records
//! ([`c600_command::things`]), the keys, the layouts, the appearance and the own modules of the solver's customisations come
//! as the copy's own ([`crate::overlay::practice`]), and so do the files of the scripts ([`scripts`]).
//!
//! What must never happen:
//! - **A name of the copy means another thing than in the solve.** A lock needs its sets also when the solver leaves the
//!   filters behind, and a block comes as sets under names that are made up here. Such a set takes no name that a set or a
//!   filter of the solve has for something else ([`locking`]).
//! - **Something stays behind without a word.** The answer counts every kind, and gives the reason for what stayed ([`told`]).

use c600_command::things::{Brought, Kind, Kinds, Things};
use c600_command::{saved_set_record, CarriedLayer, CommandLayer, SavedSet, SET_SAVE_ROW};
use c600_kernel::json::{self, Value};
use c600_overlay::Overlay as File;
use c600_session::fresh::Fresh;
use c600_session::JournalStore;

mod scripts;

pub(super) use scripts::{there, Scripts};

use super::{fail, store_error, text, Ground, Making};
use crate::overlay::practice::{Carried, Count};
use crate::Failure;

/// Every kind that the layer keeps.
pub(super) const ALL: Kinds = Kinds { macros: true, filters: true, keys: true, layouts: true, scripts: true };
/// What a name can be taken by.
const NAMES: Kinds = Kinds { macros: false, filters: true, keys: false, layouts: false, scripts: false };

/// Which things `args` of `session.practice` take along.
pub(super) fn taken(args: &Value) -> Result<Kinds, Failure> {
    let mut kinds = ALL;
    let Some(things) = args.get("things") else { return Ok(kinds) };
    if args.get("fixture").is_some() {
        return Err(fail("`things` are those of the open solve: a fixture has none"));
    }
    let things = things.as_object().ok_or_else(|| fail("`things` must be an object"))?;
    for (name, comes) in things {
        let kind = match name.as_str() {
            "macros" => &mut kinds.macros,
            "filters" => &mut kinds.filters,
            "keys" => &mut kinds.keys,
            "layouts" => &mut kinds.layouts,
            "scripts" => &mut kinds.scripts,
            _ => return Err(fail(format!("`things` has no kind `{name}`"))),
        };
        let Value::Bool(comes) = comes else { return Err(fail(format!("`{name}` must be true or false"))) };
        *kind = *comes;
    }
    Ok(kinds)
}

/// The things of a solve as they stood at the request, shared with it.
pub(super) struct Present {
    things: Things,
    /// Its sets and its saved filters, whatever the solver leaves behind.
    names: Things,
    kinds: Kinds,
    customisations: Option<Carried>,
    scripts: Scripts,
}

impl Present {
    pub(super) fn of(
        layer: &CommandLayer<JournalStore>,
        kinds: Kinds,
        customisations: Option<Carried>,
        scripts: Scripts,
    ) -> Present {
        Present { things: layer.things(kinds), names: layer.things(NAMES), kinds, customisations, scripts }
    }

    /// Writes them into the copy `layer`, which has only begun, and the files of the scripts into its folder `fresh`, and
    /// gives what the answer says of them.
    pub(super) fn bring(
        &self,
        ground: &Ground,
        fresh: &Fresh,
        shell: &mut c600_command::Shell,
        layer: &mut CommandLayer<JournalStore>,
    ) -> Result<Told, Failure> {
        let mut more = Told::default();
        let things = if self.kinds.scripts {
            self.scripts.write(ground, fresh, &self.things, &mut more)?
        } else {
            self.scripts.leave(&mut more);
            self.things.clone()
        };
        let brought = shell.bring(layer, &things).map_err(store_error)?;
        ground.held.brought(&brought.receipts, layer.position().order);
        let mut told = told(&brought);
        told.came.append(&mut more.came);
        told.stayed.append(&mut more.stayed);
        Ok(told)
    }

    /// Writes the customisations of the copy into `fresh`, adds to `told` what the answer says of them, and gives the file
    /// that the copy must open with.
    pub(super) fn customise(&self, fresh: &Fresh, told: &mut Told) -> Result<Option<File>, Failure> {
        let Some(own) = &self.customisations else { return Ok(None) };
        let Kinds { keys, layouts, scripts, .. } = self.kinds;
        let file = own.file(keys, layouts, scripts);
        let copied = own.write(fresh, &file, scripts).map_err(fail)?;
        told.kind(own.keys(), keys);
        told.kind(own.layouts(), layouts);
        told.kind(own.theme(), true);
        told.kind(own.tools(), scripts);
        for (kind, of) in [("own_module", &copied.modules), ("consent", &copied.consents)] {
            told.kind((kind, of.count), scripts);
            for (name, why) in &of.stay {
                told.stays(kind, 1, vec![text(name)], "unusable", why);
            }
        }
        if own.safe_mode {
            let why = "safe mode does not read your customisations, so the copy begins with the built-in ones";
            told.stays("customisations", 0, Vec::new(), "safe_mode", why);
        }
        Ok(Some(file))
    }

    /// The rows that keep the layers of locks `layers` again in the copy `layer`, each with its switch. What a layer holds of
    /// a set or a block comes first, as a set of the copy: one that came along, where it has the same members, or a new one
    /// under the name of the set, and for a block one of its places and one of its pieces. A new set takes no name by which
    /// a filter would find another thing, in the copy or in the solve.
    pub(super) fn locking(&self, layers: &[CarriedLayer], layer: &CommandLayer<JournalStore>) -> Vec<Making> {
        let list = |members: &[u64]| Value::Array(members.iter().map(|&n| Value::Int(n as i64)).collect());
        let (mut sets, theirs) = (layer.things(NAMES).sets(), self.names.sets());
        let (came, mut rows) = (sets.len(), Vec::new());
        for layer in layers {
            let mut groups = Vec::new();
            for group in &layer.groups {
                let block = !group.places.is_empty() && !group.pieces.is_empty();
                let parts = [("position", "places", &group.places), ("identity", "pieces", &group.pieces)];
                for (kind, part, members) in parts {
                    if members.is_empty() {
                        continue;
                    }
                    let own = if block { format!("{} {part}", group.name) } else { group.name.clone() };
                    let same = |set: &&SavedSet| set.kind == kind && set.members == *members;
                    let stands =
                        sets.iter().filter(same).find(|set| set.name == own).or_else(|| sets.iter().find(same));
                    let name = match stands {
                        Some(set) => set.name.clone(),
                        None => {
                            let free = |name: &String| {
                                let here = sets.iter().any(|set| set.name == *name);
                                // The very set of the solve keeps its name.
                                let there =
                                    self.names.named(name) && !theirs.iter().filter(same).any(|set| set.name == *name);
                                !here && !there
                            };
                            let others = (2..).map(|n| format!("{own} {n}"));
                            let name = [own.clone()].into_iter().chain(others).find(free).expect("a free name");
                            sets.push(SavedSet { name: name.clone(), kind, members: members.clone() });
                            name
                        }
                    };
                    groups.push(text(&saved_set_record(&name)));
                }
            }
            let holds = [
                ("places", list(&layer.places)),
                ("pieces", list(&layer.pieces)),
                ("groups", Value::Array(groups)),
                ("orbits", list(&layer.orbits)),
            ];
            let args = [("name", text(&layer.name)), ("holds", json::object(holds)), ("on", Value::Bool(layer.on))];
            rows.push(Making::Row("protection.layer.save", json::object(args)));
        }
        let set = |SavedSet { name, kind, members }: SavedSet| {
            let args = [("name", text(&name)), ("kind", text(kind)), ("members", list(&members))];
            Making::Row(SET_SAVE_ROW, json::object(args))
        };
        sets.into_iter().skip(came).map(set).chain(rows).collect()
    }
}

/// The name of a kind in the answer.
fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Macro => "macro",
        Kind::MacroNote => "macro_note",
        Kind::MacroSockets => "macro_sockets",
        Kind::LastBuffer => "last_buffer",
        Kind::Reference => "reference",
        Kind::Set => "set",
        Kind::SavedFilter => "saved_filter",
        Kind::AppliedFilter => "applied_filter",
        Kind::GripMap => "grip_map",
        Kind::Arrangement => "arrangement",
        Kind::Script => "script",
        Kind::BoxedFile => "boxed_file",
        Kind::StagedFilter => "staged_filter",
        Kind::MarkedPlace => "marked_place",
    }
}

/// What the answer says: `came`, `{"kind", "count"}` each, and `stayed`, `{"kind", "count", "names", "reason", "why"}` each.
/// `reason` is `left_out` for what the solver did not take, `of_the_solve` for what no copy has, `unusable` for what does not
/// read as its kind, and `safe_mode` for what safe mode does not read. `names` has the names of those that have one.
#[derive(Default)]
pub(super) struct Told {
    came: Vec<Value>,
    stayed: Vec<Value>,
}

impl Told {
    /// A kind that `comes` along whole or stays whole, where there is any of it.
    fn kind(&mut self, (kind, count): Count, comes: bool) {
        match (count, comes) {
            (0, _) => {}
            (_, true) => {
                self.came.push(json::object([("count", Value::Int(count as i64)), ("kind", text(kind))]));
            }
            (_, false) => self.stays(kind, count, Vec::new(), "left_out", "it was left out"),
        }
    }

    fn stays(&mut self, kind: &str, count: usize, names: Vec<Value>, reason: &str, why: &str) {
        self.stayed.push(json::object([
            ("count", Value::Int(count as i64)),
            ("kind", text(kind)),
            ("names", Value::Array(names)),
            ("reason", text(reason)),
            ("why", text(why)),
        ]));
    }

    pub(super) fn answer(self) -> Value {
        json::object([("came", Value::Array(self.came)), ("stayed", Value::Array(self.stayed))])
    }
}

/// What the answer says of the records.
fn told(brought: &Brought) -> Told {
    let mut told = Told::default();
    brought.came.iter().for_each(|(kind, n)| told.kind((name_of(*kind), *n), true));
    brought.out.iter().for_each(|(kind, n)| told.kind((name_of(*kind), *n), false));
    let mut left = &brought.left[..];
    while let Some(first) = left.first() {
        // They come by kinds, so those of one reason that follow each other are told together.
        let (alike, rest) =
            left.split_at(left.iter().take_while(|one| (one.kind, &one.why) == (first.kind, &first.why)).count());
        let names = alike.iter().filter(|one| !one.name.is_empty()).map(|one| text(&one.name)).collect();
        let solves = matches!(first.kind, Kind::BoxedFile | Kind::StagedFilter | Kind::MarkedPlace);
        let reason = if solves { "of_the_solve" } else { "unusable" };
        told.stays(name_of(first.kind), alike.len(), names, reason, &first.why);
        left = rest;
    }
    told
}
