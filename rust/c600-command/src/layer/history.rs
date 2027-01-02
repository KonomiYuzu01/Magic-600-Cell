//! ADR-D01.14–16, P4-07. The frozen `session.history` query takes no arguments.
//! Its host reads one list with [CommandLayer::history_page], then resolves a
//! selection with [CommandLayer::history_action]. Neither read takes a token,
//! issues a job, consults the receipt feed or opens the store.
//!
//! The index follows the same *admitted* adoptions on the live and reopen paths.
//! Keep a header per push or non-undoable workspace completion, never another recipe or puzzle state.
//! Inverse actions advance the order and the cursor, without becoming pushes.

use super::*;
use json::object;

pub const ROW: &str = "session.history";
pub const PAGE_LIMIT: u64 = 200;
/// Canonical UTF-8, including the revision, cursor, action hints and punctuation.
pub const PAGE_BYTES: usize = 128 * 1024;
const NO_SCRAMBLE: &str = "A scramble is not saved as a macro.";
const NO_WORD: &str = "Only turns that the solver committed with Jumble off become a macro: no start, reset or import.";
const NO_RUN: &str = "These entries do not follow each other.";
/// What the page says when an action of this opening has no note because the note could not be written.
const NO_TIME: &str = "Time not recorded.";

#[derive(Default)]
pub(super) struct Ledger {
    moves: BTreeMap<u64, Entry>,
    layout: BTreeMap<u64, Entry>,
    desk: BTreeMap<u64, Entry>,
    rollback: Option<Gesture>,
    // Release edges on the current branch, indexed in durable action order.
    undo_releases: BTreeSet<u64>,
    redo_releases: BTreeSet<u64>,
    /// The notes that the store holds, by the order of their actions ([`notes`]).
    pub(super) notes: BTreeMap<u64, notes::Note>,
    /// The note of the action being written.
    pub(super) noting: Option<notes::Note>,
    /// How many actions of this opening have no note because it could not be written.
    pub(super) unnoted: u64,
    pub(super) clock: Option<fn() -> std::time::SystemTime>,
    pub(super) proposed: notes::Proposed,
    pub(super) states: earlier::States,
}

struct Entry {
    /// The node of the move tree that the head stood at after it.
    head: u64,
    class: &'static str,
    row: String,
    caller: Caller,
    witness: Option<Witness>,
    undoable: bool,
    ended: Option<(&'static str, u64)>,
    /// The provenance block of its journal record. A partial undo has none: its turns step back over an earlier word, and
    /// no program gave them.
    block: Option<String>,
}

/// The turns of one entry of the history, or of several in a row.
pub(super) struct EntriesWord {
    pub letters: Vec<i64>,
    /// The provenance blocks of their words, each once and in order.
    pub blocks: Vec<String>,
    /// Whether they are one word as it was committed.
    pub single: bool,
    pub orders: Vec<u64>,
}

struct Witness {
    literal: String,
    pre: String,
    post: String,
}

struct Gesture {
    order: u64,
    name: String,
    direction: Direction,
    landed: u64,
    of: u64,
    target: Option<u64>,
}

fn class(t: &Transaction) -> &'static str {
    match t.row.as_str() {
        TWIST_ROW => "turn",
        PARTIAL_UNDO_ROW => "partial_undo",
        "session.new" | "session.practice" | super::things::ROW => "opening",
        "session.reset" => "reset",
        super::marks::RESTORE_ROW => "return",
        _ => match t.kind {
            TransactionKind::Commit => "word",
            TransactionKind::Crossing => "jumble_on",
            TransactionKind::Exit => "jumble_off",
            TransactionKind::JumbleMove => "jumble_turn",
            other => other.name(),
        },
    }
}

impl Ledger {
    pub(super) fn at(start: &Snapshot) -> Ledger {
        Ledger { states: earlier::States::at(start), ..Ledger::default() }
    }

    /// Where the head stood after entry `order` of any history; `None` for a number that is no entry.
    pub(super) fn head_after(&self, order: u64) -> Option<u64> {
        [&self.moves, &self.layout, &self.desk].into_iter().find_map(|entries| entries.get(&order)).map(|e| e.head)
    }

    /// Lists the entry `order` of the moves with the history of the desk from now on ([`CommandLayer::take_over`]).
    pub(super) fn take_over(&mut self, order: u64) {
        let entry = self.moves.remove(&order).expect("a stacked push");
        self.desk.insert(order, entry);
    }

    /// Whether one of these actions of the move history needs the solver's word to be taken back or repeated.
    fn releases(&self, edges: &BTreeSet<u64>, orders: impl std::ops::RangeBounds<u64>) -> bool {
        edges.range(orders).any(|order| self.moves.contains_key(order))
    }

    /// The provenance block of move entry `order`.
    pub(super) fn block(&self, order: u64) -> Option<&str> {
        self.moves.get(&order)?.block.as_deref()
    }

    /// The row that made the entry `order` of the move history.
    pub(super) fn row(&self, order: u64) -> Option<&str> {
        self.moves.get(&order).map(|entry| &*entry.row)
    }

    /// The literal digests of the words that a program made and an entry of the moves committed, each with its maker, the
    /// newest first.
    pub(super) fn programs_words(&self) -> Vec<(String, notes::Maker)> {
        let made = |(order, entry): (&u64, &Entry)| {
            let (block, witness) = (entry.block.clone()?, entry.witness.as_ref()?);
            let origin = self.notes.get(order).and_then(|note| note.origin.as_ref());
            let document = origin.and_then(notes::Origin::document).map(str::to_owned);
            Some((witness.literal.clone(), notes::Maker { block, document, import: None }))
        };
        let made = self.moves.iter().rev().filter_map(made).filter(|(_, maker)| notes::by_program(&maker.block));
        made.take(notes::PROPOSED).collect()
    }

    fn entries(&self, history: History) -> &BTreeMap<u64, Entry> {
        match history {
            History::Moves => &self.moves,
            History::Layout => &self.layout,
            History::Desk => &self.desk,
        }
    }

    fn entries_mut(&mut self, history: History) -> &mut BTreeMap<u64, Entry> {
        match history {
            History::Moves => &mut self.moves,
            History::Layout => &mut self.layout,
            History::Desk => &mut self.desk,
        }
    }

    pub(super) fn end(&mut self, history: History, order: u64, reason: &'static str, by: u64) {
        self.entries_mut(history).get_mut(&order).expect("a stacked push").ended = Some((reason, by));
        self.undo_releases.remove(&order);
        self.redo_releases.remove(&order);
    }
}

impl<S: Store> CommandLayer<S> {
    /// Called after record cuts and before changing the stacks, including during replay.
    pub(super) fn follow_history(&mut self, t: &Transaction, tree: &Tree) {
        let (history, change, redo) = match tree {
            Tree::Push { change, .. } => (History::Moves, Some(change), self.redo.as_slice()),
            Tree::LayoutPush(change) => (History::Layout, Some(change), self.layout_redo.as_slice()),
            Tree::DeskPush(change) => (History::Desk, Some(change), self.desk_redo.as_slice()),
            // A durable completion can cut earlier writes, but pushes nothing
            // and does not replace any surviving redo branch.
            Tree::None => (History::Layout, None, &[][..]),
            Tree::Undo | Tree::Redo => {
                self.ledger.rollback = self.gesture(t);
                return;
            }
            Tree::LayoutUndo | Tree::LayoutRedo | Tree::DeskUndo | Tree::DeskRedo => return,
        };
        if history == History::Moves {
            self.ledger.rollback = None;
        }
        for &order in redo {
            self.ledger.end(history, order, "replaced", t.order);
        }
        if let Some(Change::Protection { before, after }) = change {
            if after.iter().any(|orbit| !before.contains(orbit)) {
                self.ledger.undo_releases.insert(t.order);
            }
            if before.iter().any(|orbit| !after.contains(orbit)) {
                self.ledger.redo_releases.insert(t.order);
            }
        }
        let witness = matches!(tree, Tree::Push { node: Some(_), .. }).then(|| Witness {
            literal: t.literal.clone(),
            pre: t.pre.clone(),
            post: t.post.clone(),
        });
        if let Tree::Push { node: Some((key, node)), .. } = tree {
            if node.exit.is_some() {
                self.ledger.states.keep(*key, &self.current);
            }
        }
        let entry = Entry {
            head: self.head,
            class: class(t),
            row: t.row.clone(),
            caller: t.caller.clone(),
            witness,
            undoable: change.is_some(),
            ended: None,
            block: t.block.clone(),
        };
        self.ledger.entries_mut(history).insert(t.order, entry);
    }

    fn gesture(&self, t: &Transaction) -> Option<Gesture> {
        if t.row != ROLLBACK_ROW {
            return None;
        }
        let (gesture, landed, of) = rollback_step(&t.command)?;
        let direction = if t.kind == TransactionKind::Undo { Direction::Undo } else { Direction::Redo };
        // The stack still includes this step. Locate the original destination
        // here, before an unrelated record write could cut a stack on replay.
        let stack = self.stack(History::Moves, direction);
        let target = usize::try_from(of - landed + 1).ok().and_then(|left| {
            let at = stack.len().checked_sub(left)?;
            Some(match direction {
                Direction::Undo => at.checked_sub(1).map_or(0, |i| stack[i]),
                Direction::Redo => stack[at],
            })
        });
        Some(Gesture { order: t.order, name: gesture.into(), direction, landed, of, target })
    }

    /// Where the session stands, as every page of a list names it: its name, the epoch, the newest action and the
    /// generation ([`CommandLayer::generation`]). A list that goes on after a page gives it back
    /// ([`CommandLayer::check_reading`]).
    pub fn reading(&self) -> Value {
        // Session occurs twice in the header. Keep a distinct key for an
        // oversized ID so its digest can never alias a literal session name.
        let session = text(&self.revision.session);
        let key = if session.canonical().len() > PAGE_BYTES / 4 {
            ("session_digest", text(&digest(&session)))
        } else {
            ("session", session)
        };
        object([
            key,
            ("epoch", number(self.revision.epoch)),
            ("order", number(self.order)),
            ("generation", number(self.generation)),
        ])
    }

    /// Refuses a reading `at` that is not the present one, so that no list goes on over a change.
    pub fn check_reading(&self, at: &Value) -> Result<(), Error> {
        if at.as_object().is_none_or(|fields| fields.len() != 4)
            || at.get("session").or_else(|| at.get("session_digest")).and_then(Value::as_str).is_none()
            || natural(at, "generation").is_none()
            || natural(at, "epoch").is_none()
            || natural(at, "order").is_none()
        {
            return Err(form());
        }
        if *at != self.reading() {
            return Err(Error::new(code::REVISION_CHANGED, "the solve changed after this was read"));
        }
        Ok(())
    }

    /// Read {history: "moves" | "layout" | "desk", limit, before, at}. Begin with
    /// null before and at. Continue with the previous page's next (exclusive
    /// stable number) and reading. A generation change invalidates the reading.
    /// A session name in both the revision and reading, and the rollback
    /// gesture, each get at most a quarter of the page. An oversized session
    /// is bound by session_digest. Omitted text is null with a plain notice.
    /// Entry actions still resolve by stable number.
    pub fn history_page(&self, request: &Value) -> Result<Value, Error> {
        if request.as_object().is_none_or(|fields| fields.len() != 4) {
            return Err(form());
        }
        let history = list(request)?;
        let limit = natural(request, "limit").filter(|n| (1..=PAGE_LIMIT).contains(n)).ok_or_else(form)?;
        let at = request.get("at").ok_or_else(form)?;
        if *at != Value::Null {
            self.check_reading(at)?;
        }
        let entries = self.ledger.entries(history);
        let before = match request.get("before") {
            Some(Value::Null) => u64::MAX,
            _ if *at == Value::Null => return Err(form()),
            _ => {
                let cursor = natural(request, "before").ok_or_else(form)?;
                if !entries.contains_key(&cursor) {
                    return Err(gone());
                }
                cursor
            }
        };
        let top = |direction| self.stack(history, direction).last().copied().unwrap_or(0);
        let head = top(Direction::Undo);
        let mut position = BTreeMap::from([
            ("entry".into(), number(head)),
            ("undo".into(), self.step_action(history, Direction::Undo, head)),
            ("redo".into(), self.step_action(history, Direction::Redo, top(Direction::Redo))),
        ]);
        if history == History::Moves {
            position.insert("start".into(), self.roll_action(0));
            position.insert("inside".into(), place(self.head_entry()));
        }
        let reading = self.reading();
        let mut revision = self.revision.to_json();
        if reading.get("session_digest").is_some() {
            omit_text(&mut revision, "session", "The session name is too long to list.");
        }
        let unrecorded = match self.ledger.unnoted {
            0 => Value::Null,
            entries => object([("entries", number(entries)), ("notice", text(NO_TIME))]),
        };
        let mut page = object([
            ("version", number(1)),
            ("unrecorded", unrecorded),
            ("history", request.get("history").unwrap().clone()),
            ("reading", reading),
            ("revision", revision),
            ("head", Value::Object(position)),
            ("rollback", if history == History::Moves { self.gesture_json() } else { Value::Null }),
            ("entries", Value::Array(Vec::new())),
            ("next", number(i64::MAX as u64)),
        ]);
        // Reserve the longest cursor first. Account for escaping, UTF-8 and
        // commas exactly. Defer a whole entry if it will fit on a fresh page.
        let mut bytes = page.canonical().len();
        let mut records = Vec::new();
        let mut last = None;
        let mut iter = entries.range(..before).rev().peekable();
        while let Some(&(&order, entry)) = iter.peek() {
            if records.len() == limit as usize {
                break;
            }
            let mut value = self.entry_json(history, head, order, entry);
            let size = value.canonical().len() + usize::from(!records.is_empty());
            if bytes + size > PAGE_BYTES {
                if !records.is_empty() {
                    break;
                }
                // Only row IDs and runtime names are unbounded. Keep the
                // event, witness, counts, state and all of the action hints.
                let notice = "This entry's text is too long to list.";
                let (longer, shorter) = match &entry.caller {
                    Caller::Runtime { run } if text(run).canonical().len() > text(&entry.row).canonical().len() => {
                        ("caller", "row")
                    }
                    _ => ("row", "caller"),
                };
                omit_text(&mut value, longer, notice);
                if bytes + value.canonical().len() > PAGE_BYTES {
                    omit_text(&mut value, shorter, notice);
                }
                bytes += value.canonical().len();
            } else {
                bytes += size;
            }
            records.push(value);
            last = Some(order);
            iter.next();
        }
        debug_assert!(bytes <= PAGE_BYTES);
        let next = if iter.peek().is_some() { number(last.expect("a page always advances")) } else { Value::Null };
        if let Value::Object(fields) = &mut page {
            fields.insert("next".into(), next);
            fields.insert("entries".into(), Value::Array(records));
        }
        Ok(page)
    }

    fn gesture_json(&self) -> Value {
        let Some(g) = &self.ledger.rollback else { return Value::Null };
        let direction = if g.direction == Direction::Undo { "undo" } else { "redo" };
        let mut rollback = object([
            ("class", text("rollback")),
            ("order", number(g.order)),
            ("gesture", text(&g.name)),
            ("direction", text(direction)),
            ("landed", number(g.landed)),
            ("of", number(g.of)),
            ("target", g.target.map_or(Value::Null, number)),
            (
                "resume",
                match g.target {
                    Some(target) if g.landed < g.of => self.roll_action(target),
                    _ => Value::Null,
                },
            ),
        ]);
        if rollback.canonical().len() > PAGE_BYTES / 4 {
            omit_text(&mut rollback, "gesture", "The gesture name is too long to list.");
        }
        rollback
    }

    fn entry_json(&self, history: History, head: u64, order: u64, entry: &Entry) -> Value {
        // Within the surviving branch pushes are strictly increasing. Cuts
        // can leave holes, so never count back from the head to make a hint.
        let state = match entry.ended {
            Some((state, _)) => state,
            None if !entry.undoable => "not_undoable",
            None if order <= head => "applied",
            None => "undone",
        };
        let note = self.ledger.notes.get(&order);
        let origin = self.origin_at(order);
        let node = self.nodes.get(&order);
        let letters = node.map_or(0, |n| n.recipe.as_ref().map_or(n.twists.len(), Recipe::primitive_count));
        let event = text(&format!("e{order}"));
        let witness = entry.witness.as_ref().map_or(Value::Null, |w| {
            object([
                ("event", event.clone()),
                ("literal", if w.literal.is_empty() { Value::Null } else { text(&w.literal) }),
                ("pre", text(&w.pre)),
                ("post", text(&w.post)),
            ])
        });
        let mut actions = BTreeMap::from([
            ("undo".into(), self.step_action(history, Direction::Undo, order)),
            ("redo".into(), self.step_action(history, Direction::Redo, order)),
        ]);
        if history == History::Moves {
            actions.insert("rollback".into(), self.roll_action(order));
            actions.insert("partial".into(), self.partial_action(order, None));
            actions.insert("copy".into(), self.word_action(order, false, false));
            let preview = self.word_action(order, true, false);
            actions.insert("preview".into(), Import::mark(preview, self.import_at(order)));
            let saved = self.turns_of(order).and_then(|_| self.availability(MACRO_SAVE_ROW));
            let hint = |()| object([("entry", number(order)), ("row", text(MACRO_SAVE_ROW))]);
            actions.insert("save".into(), saved.map_or_else(|error| unavailable(&error.detail), hint));
            actions.insert("branch".into(), self.branch_action(order));
        }
        let row = object([
            ("entry", number(order)),
            ("event", event),
            ("class", text(entry.class)),
            ("row", text(&entry.row)),
            ("caller", entry.caller.to_json()),
            ("utc", note.map_or(Value::Null, |note| text(&note.utc))),
            ("origin", origin.as_ref().map_or(Value::Null, notes::Origin::to_json)),
            ("aids", text("not recorded")),
            ("state", text(state)),
            ("ended_by", entry.ended.map_or(Value::Null, |(_, by)| number(by))),
            ("letters", number(letters as u64)),
            ("witness", witness),
            ("partial", place(node.and_then(|n| n.partial))),
            ("line", if history == History::Moves { number(self.lines.tree.line_of(order)) } else { Value::Null }),
            ("actions", Value::Object(actions)),
        ]);
        Import::mark(row, self.import_at(order))
    }

    /// Resolve {history, at, entry, action, move?, from?} against a fresh reading.
    /// "undo" and "redo" are single steps. "rollback" undoes to an earlier
    /// entry or rolls forward to a redo entry. "branch" goes to an entry of any
    /// line. Zero is the start, to which only these two go. The host still routes an opening undo through lifecycle
    /// (only it knows whether a previous solve exists). For partial undo, move defaults
    /// to one letter back. "save" gives the row that keeps the entry, or the
    /// entries `from` to it, as a macro; the window adds the name. Copy returns
    /// the recorded recipe directly. Preview
    /// returns only a draft, never a token or permission to execute it.
    /// A word handed out from an entry that is not known to be the solver's
    /// own is remembered with the entry's provenance block, so that its next
    /// commit is not noted as typed and a program's word stays the program's.
    ///
    /// The shell sends only row and args. If confirm is true, it must first
    /// ask the solver, then add confirm:true to args before minting a token.
    /// The row rechecks every hint (UNDO_SUPERSEDED), revision and protection.
    pub fn history_action(&mut self, request: &Value) -> Result<Value, Error> {
        let history = list(request)?;
        let order = natural(request, "entry").ok_or_else(form)?;
        let action = request.get("action").and_then(Value::as_str).ok_or_else(form)?;
        let keep = match request.get("move") {
            None => None,
            Some(_) if action == "partial" => Some(natural(request, "move").ok_or_else(form)?),
            _ => return Err(form()),
        };
        let from = match request.get("from") {
            None => None,
            Some(_) if action == "save" => Some(natural(request, "from").ok_or_else(form)?),
            _ => return Err(form()),
        };
        if request.as_object().unwrap().len() != 4 + usize::from(keep.is_some()) + usize::from(from.is_some()) {
            return Err(form());
        }
        self.check_reading(request.get("at").ok_or_else(form)?)?;
        if order == 0 {
            return match (history, action) {
                (History::Moves, "rollback") => Ok(self.roll_action(0)),
                (History::Moves, "branch") => Ok(self.branch_action(0)),
                _ => Err(gone()),
            };
        }
        if !self.ledger.entries(history).contains_key(&order) {
            return Err(gone());
        }
        Ok(match action {
            "undo" => self.step_action(history, Direction::Undo, order),
            "redo" => self.step_action(history, Direction::Redo, order),
            _ if history != History::Moves => return Err(form()),
            "rollback" => self.roll_action(order),
            "partial" => self.partial_action(order, keep),
            "copy" | "preview" => {
                let word = self.word_action(order, action == "preview", true);
                let origin = self.origin_at(order);
                let import = self.import_at(order);
                if import.is_some() || !matches!(origin, Some(notes::Origin::Turn | notes::Origin::Typed)) {
                    // A partial undo has no block of its own: its turns are some of the word that it steps back in.
                    let whole = self.nodes.get(&order).and_then(|node| node.partial).map_or(order, |(whole, _)| whole);
                    let block = self.ledger.block(whole).map(str::to_owned);
                    let document = origin.as_ref().and_then(notes::Origin::document).map(str::to_owned);
                    // A copy is the draft itself; a preview has it in its arguments.
                    let draft = word.get("args").and_then(|args| args.get("draft")).unwrap_or(&word);
                    let maker = |block| notes::Maker { block: self.part_block(block, import), document, import };
                    self.propose(draft, block.map(maker));
                }
                Import::mark(word, import.filter(|_| action == "preview"))
            }
            "save" => self.save_action(from.unwrap_or(order), order),
            "branch" => self.branch_action(order),
            _ => return Err(form()),
        })
    }

    fn step_action(&self, history: History, direction: Direction, order: u64) -> Value {
        let Some(hint) = self.hint(history, direction).filter(|h| h.target == order) else {
            return unavailable(code::UNDO_SUPERSEDED);
        };
        let row = match (history, direction) {
            (History::Moves, Direction::Undo) => "session.undo",
            (History::Moves, Direction::Redo) => "session.redo",
            (History::Layout, Direction::Undo) => LAYOUT_UNDO_ROW,
            (History::Layout, Direction::Redo) => LAYOUT_REDO_ROW,
            (History::Desk, Direction::Undo) => DESK_UNDO_ROW,
            (History::Desk, Direction::Redo) => DESK_REDO_ROW,
        };
        let confirm = match direction {
            Direction::Undo => self.ledger.undo_releases.contains(&order),
            Direction::Redo => self.ledger.redo_releases.contains(&order),
        };
        self.press_action(row, object([("hint", hint.to_json())]), confirm)
    }

    fn roll_action(&self, target: u64) -> Value {
        let head = self.undo.last().copied().unwrap_or(0);
        if target == head || (target != 0 && self.ledger.moves.get(&target).is_none_or(|e| e.ended.is_some())) {
            return unavailable(code::UNDO_SUPERSEDED);
        }
        // Undo excludes its destination; redo includes it. A single press
        // confirms all releases, even if a later step restores protection.
        let confirm = if target < head {
            self.ledger.releases(&self.ledger.undo_releases, target + 1..=head)
        } else {
            self.ledger.releases(&self.ledger.redo_releases, head + 1..=target)
        };
        let hint = ActionHint { order: self.order, target };
        let mut action = self.press_action(ROLLBACK_ROW, object([("hint", hint.to_json())]), confirm);
        // How far it goes is part of what the solver agrees to; an action that is refused goes nowhere.
        if let (Value::Object(of), Some((_, steps))) = (&mut action, self.span(target)) {
            if of.contains_key("row") {
                of.insert("steps".to_owned(), number(steps));
            }
        }
        action
    }

    /// The way to the step that the solver was at after the entry `order`, on whatever line it is. What the closed locks say
    /// of it is in the reading `solve.tree`, as is how far it is.
    fn branch_action(&self, order: u64) -> Value {
        match self.leads_to(order, false) {
            Ok(_) => self.press_action(branches::SELECT, object([("head", number(order))]), true),
            Err(error) => unavailable(&error.detail),
        }
    }

    fn press_action(&self, row: &str, args: Value, confirm: bool) -> Value {
        if let Err(error) = self.availability(row) {
            return unavailable(error.code);
        }
        object([("row", text(row)), ("args", args), ("confirm", Value::Bool(confirm))])
    }

    fn partial_action(&self, order: u64, keep: Option<u64>) -> Value {
        if self.jumbled.is_some() {
            return unavailable(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
        }
        let Some((_, applied)) = self.head_entry().filter(|&(entry, n)| entry == order && n > 0) else {
            return unavailable(code::UNDO_SUPERSEDED);
        };
        if let Err(error) = self.may_undo_part(order) {
            return unavailable(error.code);
        }
        let keep = keep.unwrap_or(applied as u64 - 1);
        if keep >= applied as u64 {
            return unavailable(code::UNDO_SUPERSEDED);
        }
        // A later workspace action may have protected an orbit of this
        // word. Only the selected suffix matters, even under Net. The
        // actual press still rechecks the token, revision, hash and policy.
        if !self.locks().is_empty() {
            if let Err(error) = self.partial_allowed(order, applied, keep as usize) {
                return unavailable(error.code);
            }
        }
        let args = object([("entry", number(order)), ("move", number(keep))]);
        self.press_action(PARTIAL_UNDO_ROW, args, false)
    }

    fn partial_allowed(&self, entry: u64, applied: usize, keep: usize) -> Result<(), Error> {
        self.availability(PARTIAL_UNDO_ROW)?;
        let recipe = self.partial_recipe(entry, applied, keep)?;
        let effect = self.kernel.effect(&recipe).map_err(kernel_error)?;
        let (kernel, base) = (&*self.kernel, &self.current);
        self.locks().judge(Motion::Word { kernel, base, recipe: &recipe, effect: &effect })?.free()
    }

    fn save_action(&self, first: u64, last: u64) -> Value {
        let entries = object([("first", number(first)), ("last", number(last))]);
        let word = self.entries_word(&entries).and_then(|run| self.no_scramble(&run.letters).map(|()| run));
        let run = match word {
            Ok(run) => run,
            Err(error) => return unavailable(&error.detail),
        };
        let word = object([("history", entries)]);
        let mut action = self.press_action(MACRO_SAVE_ROW, object([("word", word)]), true);
        if let (Value::Object(of), false) = (&mut action, self.availability(MACRO_SAVE_ROW).is_err()) {
            of.insert("letters".to_owned(), number(run.letters.len() as u64));
        }
        action
    }

    /// The recipe of the entry `order`, when it is turns that the solver committed: no start, reset, import or scramble,
    /// and no step back inside one of them.
    fn turns_of(&self, order: u64) -> Result<&Recipe, Error> {
        let refused = |why: &str| Err(Error::new(code::NAMED_OBJECT_INVALID, why));
        if self.scramble_at(order).is_some() {
            return refused(NO_SCRAMBLE);
        }
        let row = self.ledger.moves.get(&order).map(|entry| &*entry.row);
        let node = self
            .nodes
            .get(&order)
            .filter(|_| matches!(row, Some(TWIST_ROW | "operation.execute" | ONE_KEY_ROW | PARTIAL_UNDO_ROW)));
        if let Some((whole, _)) = node.and_then(|node| node.partial) {
            self.turns_of(whole)?;
        }
        node.and_then(|node| node.recipe.as_ref()).map_or_else(|| refused(NO_WORD), Ok)
    }

    /// The word of the entries that `bounds`, `{"first", "last"}`, names: each stands on the one before it, on the branch of
    /// the last one, also when that was undone. The journal alone says it, so a replay reads the same.
    pub(super) fn entries_word(&self, bounds: &Value) -> Result<EntriesWord, Error> {
        let named = bounds.as_object().is_some_and(|fields| fields.len() == 2);
        let (Some(first), Some(last), true) = (natural(bounds, "first"), natural(bounds, "last"), named) else {
            return Err(Error::new(code::ARGUMENT_FORM, "entries are named as `{\"first\": entry, \"last\": entry}`"));
        };
        let refused = |why: &str| Err(Error::new(code::NAMED_OBJECT_INVALID, why));
        let (mut entries, mut length, mut at) = (Vec::new(), 0, last);
        loop {
            let recipe = self.turns_of(at)?;
            length += recipe.primitive_count();
            if length > WORD_CHUNK {
                return refused("These entries have more turns than a macro takes.");
            }
            entries.push((at, recipe));
            if at == first {
                break;
            }
            at = self.nodes[&at].parent;
            if at < first {
                return refused(NO_RUN);
            }
        }
        entries.reverse();
        let (mut letters, mut blocks) = (Vec::with_capacity(length), Vec::new());
        for (order, recipe) in &entries {
            letters.extend(self.kernel.letters(recipe)?.into_iter().map(i64::from));
            // A step back inside a word turns some of its turns back, so its block has a part in them.
            let whole = self.nodes[order].partial.map_or(*order, |(whole, _)| whole);
            let block = self.ledger.block(whole).map(str::to_owned).filter(|block| !blocks.contains(block));
            blocks.extend(block);
        }
        let single = matches!(entries[..], [(order, _)] if self.nodes[&order].partial.is_none());
        let orders = entries.into_iter().map(|(order, _)| order).collect();
        Ok(EntriesWord { letters, blocks, single, orders })
    }

    fn word_action(&self, order: u64, preview: bool, expand: bool) -> Value {
        let Some(recipe) = self.nodes.get(&order).and_then(|node| node.recipe.as_ref()) else {
            return unavailable("No retained word for this entry.");
        };
        if preview {
            // The entry's word is a retained one.
            if let Err(error) = self.retained_mode().and_then(|()| self.availability("operation.preview")) {
                return unavailable(error.code);
            }
        }
        match (expand, preview) {
            (false, false) => object([("entry", number(order))]),
            (false, true) => object([("entry", number(order)), ("row", text("operation.preview"))]),
            (true, false) => object([("recipe", Value::Array(steps_json(recipe, false)))]),
            (true, true) => {
                let args = crate::draft_args(&Value::Array(steps_json(recipe, false)));
                object([("row", text("operation.preview")), ("args", args)])
            }
        }
    }
}

fn list(request: &Value) -> Result<History, Error> {
    match request.get("history").and_then(Value::as_str) {
        Some("moves") => Ok(History::Moves),
        Some("layout") => Ok(History::Layout),
        Some(crate::store::DESK) => Ok(History::Desk),
        _ => Err(form()),
    }
}

fn place(inside: Option<(u64, usize)>) -> Value {
    inside
        .map_or(Value::Null, |(entry, applied)| object([("entry", number(entry)), ("applied", number(applied as u64))]))
}

pub(super) fn natural(request: &Value, field: &str) -> Option<u64> {
    u64::try_from(request.get(field)?.as_i64()?).ok()
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn text(value: &str) -> Value {
    Value::String(value.into())
}

fn unavailable(reason: &str) -> Value {
    object([("unavailable", text(reason))])
}

pub(super) fn form() -> Error {
    Error::new(code::ARGUMENT_FORM, "invalid history request")
}

pub(super) fn gone() -> Error {
    Error::new(code::REVISION_GONE, "no such entry in this history")
}

fn omit_text(value: &mut Value, key: &str, notice: &str) {
    if let Value::Object(fields) = value {
        fields.insert(key.into(), Value::Null);
        fields.insert("notice".into(), text(notice));
    }
}
