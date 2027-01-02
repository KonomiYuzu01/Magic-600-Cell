//! The ways to a place that the solver names, and the row that puts one around the solver's Core (ADR-D01.68; K2; draft).
//!
//! **The table** is the kernel's: the execution tree of each orbit ([`Kernel::setup_nodes`]). A node is a way, a word
//! that carries the tree's own place, the **base**, to a position and leaves the orbit's two buffers where they are. So a
//! macro that cycles the buffers and the base becomes, between the way undone and the way, the same cycle with the
//! position in the place of the base.
//!
//! **The solver names the place** ([`CommandLayer::setup_place`]): the Target, or where the wanted piece is now, with the
//! Target as it stands at this head, and both buffers. The program names none, and it lists every way of the table in the
//! table's order ([`CommandLayer::setup_ways`]): none is marked, left out or called best. The table has some of the words
//! that do this, so the shortest way here is only the shortest of these.
//!
//! - `setup.search {for}` is the solver's press for the list. The list is the host's to show, so the host sends the row
//!   with the place that it found, `{"for": {"named": "target"|"wanted", "position"}}`, and the answer is `completed`. A
//!   press that did not pass the host is refused. It writes nothing. No run and no recording's conversion may ask it: a
//!   program reads the table for itself (`setups`, the setup-search exception), and the list of the window is the
//!   solver's own.
//! - `setup.row.use {row}`, `{"for", "orbit", "position", "node"}`, writes Prepare, the way undone, and Cleanup, the way.
//!   The layer believes no word: it takes the letters from the kernel and checks what they carry. Both phases are one
//!   action, so one undo brings back what stood in both. Core is never written, and an empty Core refuses the row.
//!
//! **A way says whose it is** ([`TableWay`]; BND.53, BND.54). Its part in both phases is `{"letters", "way"}`, and it
//! keeps `way` as long as its letters stand: in the Cleanup that is made from Prepare, in an edit by hand
//! ([`keeping_ways`]), and in the source of a macro of the phase. The note of an operation with such a part names the way
//! ([`Origin::Way`]), so the solver is not said to have typed it. Nothing but this row makes the first mark, and a replay
//! checks it against the table. Phases that a journal from before the mark holds are bare letters, and stay so.

use super::solving::{literal, parts, phase_value, spelled, undone, CLEANUP, CORE, PREPARE};
use super::*;

/// The stickers of a cell, whose slots stand together.
const CELL_STICKERS: i64 = (c600_kernel::SLOTS / 600) as i64;

const SEARCH: &str = "setup.search";
pub const USE: &str = "setup.row.use";

pub(super) fn row(id: &str) -> bool {
    matches!(id, SEARCH | USE)
}

/// The place that the solver named for the ways, with the orbit and the two buffers that its ways keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupPlace {
    pub orbit: i64,
    pub position: i64,
    pub buffers: [i64; 2],
}

/// One way of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupWay {
    pub node: i64,
    /// The letters that carry the base to the position; none for the base itself.
    pub word: Vec<i64>,
}

/// Where the letters of a way are from: the place that the solver named and the node of its orbit's tree, with the digests
/// of the table's file and of the sources of the kernel that searched it, the entry (BND.53).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableWay {
    /// `target` or `wanted`.
    pub named: String,
    pub orbit: i64,
    pub position: i64,
    pub node: i64,
    pub entry: String,
    pub table: String,
}

impl TableWay {
    pub fn to_json(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        json::object([
            ("entry", text(&self.entry)),
            ("for", text(&self.named)),
            ("node", Value::Int(self.node)),
            ("orbit", Value::Int(self.orbit)),
            ("position", Value::Int(self.position)),
            ("table", text(&self.table)),
        ])
    }

    /// Reads [`TableWay::to_json`]'s form and no other.
    pub fn from_json(value: &Value) -> Option<TableWay> {
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        let int = |key: &str| value.get(key)?.as_i64().filter(|n| *n >= 0);
        let digest = |key: &str| text(key).filter(|digest| notes::sha256(digest));
        let named = text("for").filter(|named| matches!(&**named, "target" | "wanted"))?;
        let (orbit, position, node) = (int("orbit")?, int("position")?, int("node")?);
        let way = TableWay { named, orbit, position, node, entry: digest("entry")?, table: digest("table")? };
        (way.to_json() == *value).then_some(way)
    }

    /// The ways in a list of them.
    pub(crate) fn list(ways: &[Value]) -> Option<Vec<TableWay>> {
        ways.iter().map(Self::from_json).collect()
    }

    /// The way that the part `item` of a phase says it is.
    pub(super) fn of(item: &Value) -> Option<TableWay> {
        item.get("way").filter(|_| item.as_object().is_some_and(|part| part.len() == 2)).and_then(Self::from_json)
    }

    pub(super) fn part(&self, letters: Vec<i64>) -> Value {
        let Value::Object(mut part) = literal(letters) else { unreachable!("a part is an object") };
        part.insert("way".to_owned(), self.to_json());
        Value::Object(part)
    }
}

/// The parts of a phase in which `standing` stood and the solver enters `letters`: a way of the table stays one where its
/// letters still stand together, and all the rest is the solver's. A way of one turn stays one only where the word begins
/// or ends with it, since a turn among others is the solver's own.
pub(super) fn keeping_ways(letters: &[i64], standing: &[Value]) -> Vec<Value> {
    let (mut items, mut rest) = (Vec::new(), letters);
    for item in standing.iter().filter(|item| TableWay::of(item).is_some()) {
        let way = spelled(item).unwrap_or_default();
        let at = match &way[..] {
            [] => None,
            [_] if rest.ends_with(&way) && !rest.starts_with(&way) => Some(rest.len() - 1),
            [_] => rest.starts_with(&way).then_some(0),
            _ => rest.windows(way.len()).position(|word| word == way),
        };
        let Some(at) = at else { continue };
        items.extend((at > 0).then(|| literal(rest[..at].to_vec())));
        items.push(item.clone());
        rest = &rest[at + way.len()..];
    }
    items.extend((!rest.is_empty()).then(|| literal(rest.to_vec())));
    items
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

fn changed(detail: impl Into<String>) -> Error {
    Error::new(code::REVISION_CHANGED, detail)
}

/// The two phases that a way fills, by the names of their records, which a journal keeps in rising order.
/// Without `mark`, as before the ways said whose they are.
fn around(way: &[i64], mark: Option<&TableWay>) -> Vec<RecordWrite> {
    let phase = |name: &str, letters: Vec<i64>| {
        let parts = match mark {
            _ if letters.is_empty() => Vec::new(),
            Some(mark) => vec![mark.part(letters)],
            None => vec![literal(letters)],
        };
        RecordWrite { name: name.to_owned(), value: Some(phase_value(USE, name, parts)) }
    };
    vec![phase(CLEANUP, way.to_vec()), phase(PREPARE, undone(way))]
}

/// The digest that stands for the result of a write of these phases.
pub(super) fn result_of(writes: &[RecordWrite]) -> String {
    let payload = |write: &RecordWrite| write.value.as_ref().map_or(Value::Null, |value| value.payload.clone());
    digest(&Value::Array(writes.iter().map(payload).collect()))
}

/// Why a press that came without a place has no list: what is wrong with the place or with the table's way to it, or else
/// that only the window's press gives one.
fn unlisted(base: Result<i64, Error>) -> Error {
    let elsewhere = || Error::new(code::ROW_NOT_BUILT, "press the search in the window: only it can show the list");
    base.err().unwrap_or_else(elsewhere)
}

impl<S: Store> CommandLayer<S> {
    /// The place that `named`, `target` or `wanted`, says now, or why the table has no way to it.
    pub fn setup_place(&self, named: &str) -> Result<SetupPlace, Error> {
        let (orbit, position) = self.named_place(named)?;
        let buffers = match roles::buffers(self) {
            [Some(a), Some(b)] => [a, b],
            [None, None] => return Err(invalid("name the buffers A and B first")),
            [None, _] => return Err(invalid("name buffer A first")),
            [_, None] => return Err(invalid("name buffer B first")),
        };
        let [first, second] = self.kernel.orbit_buffers(orbit).expect("a moving orbit").map(|buffer| buffer as i64);
        if buffers != [first, second] && buffers != [second, first] {
            let [first, second, a, b] = [first, second, buffers[0], buffers[1]].map(|at| self.place_words(at));
            return Err(invalid(format!(
                "for O{orbit:02} the table knows only ways that keep the buffers {first} and {second}, and yours are \
                 {a} and {b}"
            )));
        }
        if buffers.contains(&position) {
            return Err(invalid(format!(
                "{} is one of your buffers, and no way leads to a buffer",
                self.place_words(position)
            )));
        }
        Ok(SetupPlace { orbit: orbit as i64, position, buffers })
    }

    /// The orbit and the position that `named` says now.
    fn named_place(&self, named: &str) -> Result<(usize, i64), Error> {
        self.setup_mode()?;
        if !matches!(named, "target" | "wanted") {
            return Err(Error::new(code::ARGUMENT_FORM, "the ways are for the Target or for the wanted piece"));
        }
        let target = self.current_target().ok_or_else(|| invalid("name a wanted piece and its Target first"))?;
        if !target.current {
            return Err(changed("the puzzle has turned since you named the Target, so name it again"));
        }
        let at = &self.positions(&[target.piece])?[0];
        let position = match named {
            "target" => target.destination,
            _ => at.position.ok_or_else(|| invalid("the wanted piece is off the lattice"))? as i64,
        };
        match usize::try_from(at.orbit) {
            Ok(orbit) => Ok((orbit, position)),
            Err(_) => Err(invalid("the centre of a cell never moves, so no way leads to it")),
        }
    }

    /// Every way of the table to `place`, in the table's order.
    pub fn setup_ways(&self, place: &SetupPlace) -> Result<Vec<SetupWay>, Error> {
        let nodes = self.kernel.setup_nodes(place.orbit, place.position)?;
        nodes.into_iter().map(|node| self.setup_way(place.orbit, node as i64)).collect()
    }

    fn setup_way(&self, orbit: i64, node: i64) -> Result<SetupWay, Error> {
        let star = [("kind", Value::String("star".into())), ("node", Value::Int(node)), ("orbit", Value::Int(orbit))];
        let recipe = self.kernel.recipe(&Value::Array(vec![json::object(star)]))?;
        let [c600_kernel::Step::Star(star)] = recipe.steps() else { return Err(invalid("no such way")) };
        Ok(SetupWay { node, word: star.path().iter().map(|&letter| letter.into()).collect() })
    }

    /// The base of the ways to `place`: the position that every one of them, undone, carries the place to, and so the one
    /// that the solver's Core moves with the buffers.
    pub fn setup_base(&self, place: &SetupPlace) -> Result<i64, Error> {
        let first = self.setup_ways(place)?.into_iter().next().ok_or_else(|| invalid("no way leads there"))?;
        self.carried(place, &first.word)
    }

    /// Where `way`, undone, carries `place`, when it keeps both buffers and that is the base of the orbit's tree. The
    /// kernel moves the letters here: what the table says of them is not believed.
    fn carried(&self, place: &SetupPlace, way: &[i64]) -> Result<i64, Error> {
        let recipe = if way.is_empty() { None } else { Some(self.kernel.word(&undone(way))?) };
        let effect = recipe.map(|recipe| self.kernel.effect(&recipe)).transpose().map_err(kernel_error)?;
        let to = |slot: &i32| {
            let moved = effect.as_ref().and_then(|net| Some(net.destination()[net.source().binary_search(slot).ok()?]));
            moved.unwrap_or(*slot)
        };
        let (solved, [a, b]) = (self.kernel.solved(), place.buffers);
        let homes = self.kernel.positions(&solved, &[place.position, a, b])?;
        let kept = homes[1..].iter().flat_map(|buffer| &buffer.home).all(|slot| to(slot) == *slot);
        let mut image: Vec<i32> = homes[0].home.iter().map(to).collect();
        image.sort_unstable();
        let near = self.kernel.layer_members(i64::from(image[0]) / CELL_STICKERS, 0)?.pieces;
        let near: Vec<i64> = near.into_iter().map(|piece| piece as i64).collect();
        let base = self.kernel.positions(&solved, &near)?.into_iter().find(|piece| piece.home == image);
        let base = base.map(|piece| piece.piece as i64).filter(|_| kept);
        // The base is the place of the tree's first node.
        let first = |&base: &i64| self.kernel.setup_nodes(place.orbit, base).is_ok_and(|nodes| nodes.contains(&0));
        base.filter(first).ok_or_else(|| Error::new(CERTIFICATE, "the way does not carry what the table says"))
    }

    /// The ways need the retained puzzle.
    fn setup_mode(&self) -> Result<(), Error> {
        self.retained_mode().map_err(|error| Error::new(error.code, "the ways to a place need Jumble off"))
    }

    pub(super) fn setups_gate(&self, id: &str) -> Result<(), Error> {
        match id == USE {
            true => self.core_around(None).map(drop),
            false => self.setup_mode(),
        }
    }

    /// What stands in Core for a way to go around, or why none does: for a press, or for the action `stored` of a journal.
    /// The builds in which a commit empties the draft say of each such action where it stands ([`Transaction::history`]),
    /// so one that says nothing is older: it went around what Core's record holds, also when that was committed already.
    fn core_around(&self, stored: Option<&Transaction>) -> Result<&[Value], Error> {
        self.setup_mode()?;
        let core = match stored.is_some_and(|stored| stored.history.is_none()) {
            true => self.record(CORE).and_then(parts).unwrap_or_default(),
            false => self.in_draft(CORE),
        };
        match core {
            [] => Err(invalid("put your macro into Core first")),
            core => Ok(core),
        }
    }

    /// The check of a setup row's arguments, for its availability and before its write.
    pub(super) fn check_setup(&self, id: &str, args: &Value) -> Result<(), Error> {
        match id {
            SEARCH => {
                let named = args.get("for").map(|asked| asked.get("named").unwrap_or(asked));
                self.setup_place(named.and_then(Value::as_str).unwrap_or_default()).map(drop)
            }
            USE => self.used_way(args).map(drop),
            _ => Ok(()),
        }
    }

    /// The place, the way and the writes of `setup.row.use` for its arguments, when the way still leads to the place that
    /// the solver names. What the letters carry is still to be checked ([`Self::carried`]).
    fn used_way(&self, args: &Value) -> Result<(SetupPlace, Vec<i64>, Vec<RecordWrite>), Error> {
        self.setups_gate(USE)?;
        let row = args.get("row").and_then(Value::as_object).filter(|row| row.len() == 4);
        let number = |key: &str| row?.get(key)?.as_i64();
        let named = row.and_then(|row| row.get("for")?.as_str());
        let (Some(named), Some(orbit), Some(position), Some(node)) =
            (named, number("orbit"), number("position"), number("node"))
        else {
            return Err(Error::new(code::ARGUMENT_FORM, "pick a way from the list"));
        };
        let place = self.setup_place(named)?;
        if (place.orbit, place.position) != (orbit, position) {
            let [then, now] = [position, place.position].map(|at| self.place_words(at));
            return Err(changed(format!("this way leads to {then}, and you name {now} now")));
        }
        if !self.kernel.setup_nodes(orbit, position)?.iter().any(|&known| known as i64 == node) {
            return Err(invalid(format!("the table has no way {node} to {}", self.place_words(position))));
        }
        let way = self.setup_way(orbit, node)?.word;
        let entry = c600_kernel::build().rsplit(':').next().unwrap_or_default().to_owned();
        let table = self.kernel.trees_sha256().to_owned();
        let mark = TableWay { named: named.to_owned(), orbit, position, node, entry, table };
        let writes = around(&way, Some(&mark));
        self.goes_around(&writes, None)?;
        Ok((place, way, writes))
    }

    /// Whether the draft takes the two phases, or why not: for a press, and for the action `stored` of a journal, which is
    /// admitted for nothing else. Something stands in Core ([`Self::core_around`]), no scramble does, the whole word is one
    /// that the kernel reads, and the two change something.
    fn goes_around(&self, writes: &[RecordWrite], stored: Option<&Transaction>) -> Result<(), Error> {
        self.keeps_apart(USE, self.core_around(stored)?)?;
        // As with the working orbit: a press that changes nothing must not cost what a redo can bring back. An older build
        // judged that by the records, and its second write of the same changes nothing here.
        let stands = |write: &RecordWrite| {
            let parts = write.value.as_ref().and_then(parts).unwrap_or_default();
            self.record(&write.name).is_some() && self.in_draft(&write.name) == parts
        };
        if stored.is_none_or(|stored| stored.history.is_some()) && writes.iter().all(stands) {
            return Err(invalid("this way stands in the draft already"));
        }
        let items = |write: &'_ RecordWrite| write.value.as_ref().and_then(parts).unwrap_or_default().to_vec();
        let held: Vec<(&str, Vec<Value>)> = writes.iter().map(|write| (&*write.name, items(write))).collect();
        let phases: Vec<(&str, &[Value])> = held.iter().map(|(name, items)| (*name, &**items)).collect();
        self.phases(None, &phases).map(drop)
    }

    /// The ways of the table that `items` name, each once and in order: the parts that are one, and those of which a macro
    /// among them was made.
    pub(super) fn ways_in(&self, items: &[Value]) -> Vec<TableWay> {
        let mut ways = Vec::new();
        for item in items {
            let name = || item.get("record").and_then(Value::as_str);
            let saved = || Macro::from_payload(&self.record(name()?)?.payload).map(|saved| saved.ways());
            let found = TableWay::of(item).map(|way| vec![way]).or_else(saved).unwrap_or_default();
            for way in found {
                if !ways.contains(&way) {
                    ways.push(way);
                }
            }
        }
        ways
    }

    /// Whether `mark` is what the table says of the way `letters` to the place that the solver names now. The kernel's
    /// sources are not compared: another build wrote what an old journal holds.
    fn is_marked(&self, mark: &TableWay, letters: &[i64]) -> bool {
        self.named_place(&mark.named).is_ok_and(|at| at == (mark.orbit as usize, mark.position))
            && self.table_word(mark).is_some_and(|word| word == letters)
    }

    /// The letters that the table has for `mark`, if it has such a way.
    pub(super) fn table_word(&self, mark: &TableWay) -> Option<Vec<i64>> {
        let at = self.kernel.setup_nodes(mark.orbit, mark.position).ok()?;
        let there = mark.table == self.kernel.trees_sha256() && at.contains(&(mark.node as usize));
        self.setup_way(mark.orbit, mark.node).ok().filter(|_| there).map(|way| way.word)
    }

    pub(super) fn write_setup(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let args = &invocation.args;
        if invocation.row == SEARCH {
            self.check_setup(SEARCH, args)?;
            let asked = args.get("for").expect("the names check saw it");
            let (Some(named), Some(position)) = (asked.get("named").and_then(Value::as_str), asked.get("position"))
            else {
                // The host sends a press on as it came where it found no place, or no base for it.
                let place = self.setup_place(asked.as_str().unwrap_or_default());
                return Err(unlisted(place.and_then(|place| self.setup_base(&place))));
            };
            if Value::Int(self.setup_place(named)?.position) != *position {
                return Err(changed("you name another place now, so press the search again"));
            }
            let revision = self.revision.clone();
            return Ok((None, Status::Completed(Completion { kind: CompletionKind::Query, revision, result: None })));
        }
        let (place, way, writes) = self.used_way(args)?;
        self.carried(&place, &way)?;
        let writes = self.checked_writes(USE, &result_of(&writes), Cow::Owned(writes))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(Meta::of(caller, invocation, request), job, writes, None);
        self.transact(adoption)
    }

    /// Whether a stored completion under a row of this file is one that `setup.row.use` made: Cleanup and Prepare and no
    /// other record, Prepare what undoes Cleanup, where the press could put them ([`Self::goes_around`]), by the solver, and
    /// marked with the way of the table that the letters are ([`Self::is_marked`]). A journal from before the mark has bare
    /// letters. The buffers are not judged again: they decided what the solver could pick, and a phase says nothing of them.
    pub(super) fn replay_setup(&self, stored: &Transaction) -> Result<(), Error> {
        let bad = || {
            let detail = format!("{}: phases that `{}` does not write", stored.event, stored.row);
            Error::new(code::UNADMITTED_JOURNAL_ACTION, detail)
        };
        let shell = matches!(stored.caller, Caller::Shell) && !stored.confirm && stored.budget.is_none();
        let way = stored.records.first().and_then(|write| parts(write.value.as_ref()?)).and_then(|items| match items {
            [] => Some((Vec::new(), None)),
            [item] => Some((spelled(item)?, TableWay::of(item))),
            _ => None,
        });
        let own = way.is_some_and(|(way, mark)| {
            around(&way, mark.as_ref()) == stored.records && mark.is_none_or(|mark| self.is_marked(&mark, &way))
        });
        let result = stored.result.as_deref() == Some(&*result_of(&stored.records));
        if stored.row != USE || !shell || !own || !result {
            return Err(bad());
        }
        self.goes_around(&stored.records, Some(stored)).map_err(|_| bad())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table in `assets` has no such way, and a damaged one does not load, so the failed check itself stands in.
    #[test]
    fn a_search_whose_way_fails_its_check_says_so() {
        let failed = Error::new(CERTIFICATE, "the way does not carry what the table says");
        assert_eq!(unlisted(Err(failed.clone())), failed);
        assert_eq!(unlisted(Ok(0)).detail, "press the search in the window: only it can show the list");
    }
}
