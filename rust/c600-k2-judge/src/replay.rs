use super::*;
use history::writes;
use input::Input;
use std::collections::HashSet;

pub(crate) struct Fold<'a> {
    root: &'a Path,
    kernel: &'a Kernel,
    genesis: &'a Value,
    expect: &'a Value,
    commands: Value,
    pub full: Full,
    labels: Vec<i32>,
    exact: Option<Exact>,
    poses: Option<Poses>,
    partial_word: Option<(u64, Vec<i32>)>,
    entrance: Option<Entrance>,
    on: bool,
    pub hash: String,
    epoch: u64,
    epochs: HashSet<u64>,
    state: u64,
    workspace: u64,
    protection: u64,
    /// The orbits that are locked by themselves.
    locks: Vec<usize>,
    layers: Layers,
    pub(crate) lines: Lines,
    layout: std::collections::BTreeMap<String, Value>,
    /// The window's own record of what stands, which is no step of the layout.
    arranged: Value,
    strict: bool,
    /// The policy that each action set which set one.
    policies: Vec<(u64, String)>,
}

/// The workspace rows whose undo class the round of the ADR changes took away, with the class before (`class_before` in
/// `c600-command`). An action that does not say where it stands goes by it, whichever table lies beside the solve.
const CHANGED: [(&str, &str); 2] = [("work.layout.set", "layout"), ("work.layout.reset", "layout")];

/// An entrance and its inverse change mode only. Discard this proof on any other mechanical step.
struct Entrance {
    parent: u64,
    order: u64,
    witness: Value,
    full: String,
    jumble: String,
}

/// The record in which the window keeps its arrangement.
const ARRANGEMENT: &str = "overlay/hand1";

/// Whether a write of [`ARRANGEMENT`] is the window's own record: what the solver arranged by hand, and from January 2027 on
/// what stands after any change of the layout. Its data begin with three zero bytes (`layer.rs`, `BY_HAND`), and those of a
/// step do not. The journal names the object that holds them.
fn own_record(input: &Input, write: &Value) -> Result<bool> {
    let Some(name) = field(write, "value")?.get("object").and_then(Value::as_str) else { return Ok(false) };
    Ok(input.object(name)?.get("payload").and_then(Value::as_str).is_some_and(|data| data.starts_with("AAAA")))
}

/// The command layer's own rule (`layer.rs`, `hand_record` and `by_hand`): the row of the layout stores it, and nothing else.
fn by_hand(input: &Input, tx: &Value) -> Result<bool> {
    let written: Vec<_> = writes(tx).collect();
    let [write] = written[..] else { return Ok(false) };
    let layout = string(tx, "kind")? == "workspace" && string(tx, "row")? == "work.layout.set";
    Ok(layout && write.get("name") == Some(&text(ARRANGEMENT)) && own_record(input, write)?)
}

fn orbits(tx: &Value) -> Result<Vec<usize>> {
    let list = field(tx, "orbits")?.as_array().ok_or_else(|| bad("orbits"))?;
    let mut set = vec![];
    for v in list {
        let n = v.as_i64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| bad("orbit"))?;
        ensure(n < c600_kernel::ORBITS && set.last().is_none_or(|&prev| prev < n), "orbit order or range")?;
        set.push(n);
    }
    Ok(set)
}

/// The letters of a word as a way goes over them.
fn turned(mut moves: Vec<i32>, back: bool) -> Vec<i32> {
    if back {
        moves.reverse();
        moves.iter_mut().for_each(|letter| *letter = -*letter);
    }
    moves
}

/// The ID of a command without the name of a recording, which the solver typed: that of a played step is
/// `NAME#ID/play/...` with the ID of the press that played it.
fn unnamed(command: &str) -> &str {
    let press = command.rfind("/play/").and_then(|play| command[..play].rfind('#'));
    press.map_or(command, |at| &command[at + 1..])
}

pub(crate) type Class = (&'static str, &'static str);

impl<'a> Fold<'a> {
    pub fn new(
        root: &'a Path,
        kernel: &'a Kernel,
        genesis: &'a Value,
        expect: &'a Value,
        labels: Vec<i32>,
    ) -> Result<Self> {
        let commands = json::parse(include_bytes!("../../../docs/progress/1.0/command-table.json")).map_err(engine)?;
        let epoch = nat(genesis, "epoch")?;
        let mut fold = Self {
            root,
            kernel,
            genesis,
            expect,
            commands,
            full: Full::load(&root.join("assets"), kernel)?,
            hash: labels_hash(&labels),
            labels,
            exact: None,
            poses: None,
            partial_word: None,
            entrance: None,
            on: false,
            epoch,
            epochs: HashSet::from([epoch]),
            state: 0,
            workspace: 0,
            protection: 0,
            locks: orbits(genesis)?,
            layers: Layers::default(),
            lines: Lines::default(),
            layout: Default::default(),
            arranged: Value::Null,
            strict: false,
            policies: Vec::new(),
        };
        if expect.get("jumble").is_some() {
            fold.pin()?;
        }
        Ok(fold)
    }

    fn domain(&self) -> Value {
        text(if self.on { "jumble" } else { "full" })
    }

    /// A reopening. No epoch comes twice, since the IDs of its commands and jobs rest on it.
    pub fn reopen(&mut self, epoch: u64) -> Result<()> {
        ensure(epoch != 0 && self.epochs.insert(epoch), "a reopening under an earlier epoch")?;
        self.epoch = epoch;
        Ok(())
    }

    pub fn boundary(&self, kind: &str, frame: u64) -> Value {
        object([
            ("frame", int(frame)),
            ("kind", text(kind)),
            ("epoch", int(self.epoch)),
            ("domain", self.domain()),
            ("before", text(&self.hash)),
            ("after", text(&self.hash)),
            ("first_difference", Value::Null),
        ])
    }

    /// The orbits that the closed locks hold whole, each by itself or as a part of a layer.
    fn whole_orbits(&self) -> Value {
        Value::Array(self.layers.orbits(&self.locks).iter().map(|&orbit| int(orbit as u64)).collect())
    }

    /// What the steps of the layout made. The window's own record beside them has the steps of an opening in it, so it is
    /// another one after each of them, and after the undo and the redo of one.
    fn layout_digest(&self) -> Value {
        text(&sha256_hex(Value::Object(self.layout.clone()).canonical().as_bytes()))
    }

    pub fn resumed(&self, index: &Index, frame: u64) -> Value {
        extend(
            self.boundary("epoch", frame),
            [
                ("head", int(index.head)),
                ("moves", index.tops(0)),
                ("layout", index.tops(1)),
                ("desk", index.tops(2)),
                ("layout_digest", self.layout_digest()),
                ("arranged", self.arranged.clone()),
                ("protection", int(self.protection)),
                ("orbits", self.whole_orbits()),
            ],
        )
    }

    /// What the action is and the history that it stands in. A change of the desk says that it stands there, and a new
    /// lock or a new arrangement that it stands in no history. An older build's action says nothing and stands where
    /// its row's class put it then.
    pub fn classify(&self, tx: &Value) -> Result<Class> {
        let (name, history) = self.class(tx)?;
        match tx.get("history") {
            None => Ok((name, history)),
            Some(said) => {
                let stands = match said.as_str() {
                    Some("desk") if name == "record" && writes(tx).next().is_some() => "desk",
                    Some("none") if matches!(name, "record" | "protection" | "layout_change") => "none",
                    _ => return Err(bad("an action in a history that it cannot stand in")),
                };
                Ok((name, stands))
            }
        }
    }

    fn class(&self, tx: &Value) -> Result<Class> {
        let (kind, row) = (string(tx, "kind")?, string(tx, "row")?);
        let commands = field(&self.commands, "commands")?.as_array().unwrap();
        let known = commands.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(row));
        let name = match (kind, row) {
            ("branch", lines::OPEN | lines::SELECT) => "branch",
            _ if kind == "branch" || lines::kind_of(row).is_some_and(|own| own != kind) => {
                return Err(bad("a move to a line or a row of the lines in another form than the program's"))
            }
            ("commit", "twist.apply" | "jumble.twist.menu") => "turn",
            ("commit", "session.undo.partial") => "partial_undo",
            ("commit", "operation.execute" | "operation.preview.commit" | "file.log.import") => "word",
            ("commit" | "jumble_word", "session.reset") => "reset",
            ("undo" | "redo", "session.rollback") => "rollback_step",
            ("undo", "layout.undo") => return Ok(("undo", "layout")),
            ("redo", "layout.redo") => return Ok(("redo", "layout")),
            ("undo", "desk.undo") => return Ok(("undo", "desk")),
            ("redo", "desk.redo") => return Ok(("redo", "desk")),
            ("undo", "session.undo") => "undo",
            ("redo", "session.redo") => "redo",
            ("crossing", "jumble.on") => "jumble_on",
            ("exit", "jumble.off") => "jumble_off",
            ("jumble_move", "jumble.twist.menu") => "turn",
            ("jumble_word", "jumble.word.commit") => "word",
            ("commit" | "jumble_word", "session.checkpoint.restore") => "return",
            ("workspace", "session.checkpoint.save" | history::THINGS) => return Ok(("record", "none")),
            ("policy", "protection.policy.set")
            | ("protection", "protection.orbit.set" | "protection.orbit.unlock") => "protection",
            // No undo or redo opens or closes a layer.
            _ if locks::changes(kind, row) => return Ok(("protection", "none")),
            ("record", "session.new" | "session.practice" | "session.reset") => "record",
            ("record", _) if known.is_some_and(|c| c.get("kind") == Some(&text("workspace"))) => "record",
            ("workspace", _) if known.is_some_and(|c| c.get("kind") == Some(&text("workspace"))) => {
                let changed = CHANGED.iter().find(|(id, _)| *id == row);
                let undo = changed.map_or_else(|| string(known.unwrap(), "undo"), |(_, before)| Ok(*before))?;
                let history = if tx.get("records").is_none() {
                    "none"
                } else {
                    match undo {
                        "layout" => "layout",
                        "workspace" => "moves",
                        _ => "none",
                    }
                };
                return Ok((if undo == "layout" { "layout_change" } else { "record" }, history));
            }
            ("undo" | "redo", _) if known.is_some() => return Err(bad("contradictory inverse direction")),
            _ => return Err(missing(format!("unsupported transaction {kind} on {row}"))),
        };
        Ok((name, "moves"))
    }

    fn pin(&mut self) -> Result<()> {
        if self.exact.is_none() {
            let exact = Exact::load(self.root)?;
            exact.pin(self.expect)?;
            self.exact = Some(exact);
        }
        Ok(())
    }

    fn full(&mut self, index: &mut Index, action: &Value, undo: bool) -> Result<Effect> {
        ensure(!self.on, "Full recipe in Jumble")?;
        let mut moves = letters(self.kernel, action)?;
        if let Some(rotation) = action.get("rotation") {
            self.pin()?;
            self.exact.as_ref().unwrap().retained(rotation, &moves)?;
        }
        let order = nat(action, "order")?;
        let mut entry = order;
        let mut applied = moves.len() as u64;
        if string(action, "row")? == "session.undo.partial" {
            let parent = index.get(order)?.parent;
            let prior = index.get(parent)?;
            entry = prior.entry;
            ensure(entry != 0 && applied > 0 && applied <= prior.applied, "partial undo outside the head entry")?;
            applied = prior.applied - applied;
            if self.partial_word.as_ref().is_none_or(|(at,_)| *at != entry) {
                self.partial_word = Some((entry,letters(self.kernel, &index.action(entry)?)?));
            }
            let original = &self.partial_word.as_ref().unwrap().1;
            ensure(
                original.get(applied as usize..prior.applied as usize)
                    .is_some_and(|suffix| suffix.iter().rev().map(|m| -*m).eq(moves.iter().copied())),
                "partial undo differs from head suffix",
            )?;
        }
        moves = turned(moves, undo);
        let held = self.full.held(&self.labels, &self.layers, &self.locks)?;
        let size = self.full.apply(&mut self.labels, &moves, &held, self.strict)?;
        if let Some(poses) = &mut self.poses {
            poses.retained(self.exact.as_ref().unwrap(), &moves)?;
        }
        let steps = moves.iter().map(|&m| Value::Int(m as i64)).collect();
        Ok(Effect { size, steps, literal: labels_hash(&moves), entry, applied })
    }

    /// `again` is a redo: the action goes back onto the branch on which its witness was checked.
    fn cross(&mut self, index: &mut Index, action: &Value, undo: bool, again: bool) -> Result<()> {
        let exit = string(action, "kind")? == "exit";
        ensure(self.on == (exit != undo), "wrong crossing direction")?;
        let order = nat(action,"order")?;
        if let Some(proof) = &mut self.entrance {
            if (if undo { order == proof.order } else { index.head == proof.parent })
                && field(action,"crossing")? == &proof.witness {
                proof.order = order;
                self.on = !self.on;
                return Ok(())
            }
        }
        self.entrance = None;
        self.pin()?;
        let exact = self.exact.as_ref().unwrap();
        let first = self.poses.is_none();
        if first {
            ensure(string(self.genesis, "start")? == self.kernel.solved().digest(), "Jumble without solved witness")?;
        }
        let poses = self.poses.get_or_insert_with(Poses::solved);
        if !undo && !again {
            poses.witness(exact, self.kernel, index, action, first)?;
        }
        if self.on {
            self.labels = poses.project(exact, exit)?;
        } else {
            ensure(poses.project(exact, false)? == self.labels, "crossing labels do not agree with poses")?;
        }
        self.on = !self.on;
        if !exit && !undo && !again {
            self.entrance = Some(Entrance {
                parent: index.head, order, witness: field(action,"crossing")?.clone(),
                full: self.hash.clone(), jumble: poses.hash(exact),
            });
        }
        if exit {
            let record = field(action, "crossing")?;
            ensure(
                string(record, "labels")? == labels_hash(&self.labels) && string(record, "poses")? == poses.hash(exact),
                "exit checkpoint digests",
            )?;
        }
        Ok(())
    }

    /// A move to the step of a line ([`lines::SELECT`], [`lines::OPEN`]) or a step back or forward over one. It gives the node
    /// to which it leads, where the puzzle stands afterwards.
    fn branch(&mut self, index: &mut Index, tx: &Value) -> Result<u64> {
        let written = writes(tx).count();
        let to = match Target::of(tx)? {
            Target::Action(target) => {
                ensure(written == 0, "a record in a step over a move to a line")?;
                let node = index.get(target)?;
                if string(tx, "kind")? == "undo" { node.parent } else { node.after }
            }
            Target::Step(step) => {
                let opens = string(tx, "row")? == lines::OPEN;
                ensure(field(tx, "confirm")? == &Value::Bool(!opens), "confirm in a move to a line")?;
                ensure(written == 0 || opens && written == 1, "a record in a move to a line")?;
                self.workspace += written as u64;
                self.lines.leads_to(step, opens)?
            }
            _ => return Err(bad("a move to a line without its step")),
        };
        self.go(index, to)?;
        Ok(to)
    }

    /// Leads the puzzle from the head to the node `to` over every node between them, as so many steps back and forward would.
    /// The closed locks are asked as the program asks them: of each part of the way between two crossings as of one word, and
    /// over no return to a checkpoint, where the way leads on from the checkpoint. The frames that no sticker shows while
    /// Jumble is off are not the same there, so they go the whole way.
    fn go(&mut self, index: &mut Index, to: u64) -> Result<()> {
        let way = index.way(to, |node| self.lines.mark_of(node))?;
        let whole = index.way(to, |_| None)?;
        let over = way != whole;
        let (mut whole, mut moves, mut word) = (whole.into_iter(), Vec::new(), Vec::new());
        for hop in way.into_iter().map(Some).chain([None]) {
            let mut crossing = None;
            if let Some((node, back)) = hop {
                let action = index.action(node)?;
                match string(&action, "kind")? {
                    "crossing" | "exit" => crossing = Some((node, action, back)),
                    "commit" => {
                        moves.extend(turned(letters(self.kernel, &action)?, back));
                        continue;
                    }
                    "jumble_move" | "jumble_word" => {
                        self.pin()?;
                        word.extend(self.exact.as_ref().unwrap().twists(&action, back)?);
                        continue;
                    }
                    _ => return Err(bad("a way over an action that moves nothing")),
                }
            }
            let mut frames = Vec::new();
            for (node, back) in whole.by_ref().take_while(|_| over) {
                let action = index.action(node)?;
                if matches!(string(&action, "kind")?, "crossing" | "exit") {
                    ensure(crossing.as_ref().is_some_and(|(own, ..)| *own == node), "a return over a crossing")?;
                    break;
                }
                if !self.on {
                    frames.extend(turned(letters(self.kernel, &action)?, back));
                }
            }
            if self.on {
                ensure(moves.is_empty(), "Full recipe in Jumble")?;
                let (exact, poses) = (self.exact.as_ref().unwrap(), self.poses.as_mut().unwrap());
                let held = poses.held(exact, &self.layers, &self.locks)?;
                poses.turn(exact, &word, &held, self.strict)?;
            } else {
                ensure(word.is_empty(), "Jumble word outside Jumble")?;
                let held = self.full.held(&self.labels, &self.layers, &self.locks)?;
                self.full.apply(&mut self.labels, &moves, &held, self.strict)?;
                if let Some(poses) = &mut self.poses {
                    poses.retained(self.exact.as_ref().unwrap(), if over { &frames } else { &moves })?;
                }
            }
            (moves, word) = (Vec::new(), Vec::new());
            if let Some((_, action, back)) = crossing {
                self.cross(index, &action, back, true)?;
            }
        }
        Ok(())
    }

    fn workspace(&mut self, index: &mut Index, tx: &Value, action: &Value, undo: bool) -> Result<()> {
        let order = nat(action, "order")?;
        let kind = string(action, "kind")?;
        self.workspace += 1;
        if matches!(kind, "policy" | "protection") || locks::changes(kind, string(action, "row")?) {
            self.protection += 1;
        }
        if kind == "policy" {
            let mut expected = string(action, "policy")?;
            if undo {
                let earlier = self.policies.partition_point(|policy| policy.0 < order);
                expected = self.policies[..earlier].last().map_or("net", |policy| &policy.1);
            }
            ensure(string(tx, "policy")? == expected, "policy inverse")?;
            self.strict = expected == "strict";
            let policy = expected.to_owned();
            self.policies.push((nat(tx, "order")?, policy));
        } else if kind == "protection" {
            let next = if !undo {
                orbits(action)?
            } else if order == 1 {
                orbits(self.genesis)?
            } else {
                orbits(&index.action(order - 1)?)?
            };
            ensure(
                !self.locks.iter().any(|o| !next.contains(o)) || field(tx, "confirm")? == &Value::Bool(true),
                "unconfirmed release",
            )?;
            let one_less = next.len() + 1 == self.locks.len() && next.iter().all(|o| self.locks.contains(o));
            ensure(string(tx, "row")? != "protection.orbit.unlock" || one_less, "an unlock of other than one orbit")?;
            self.locks = next;
        }
        if nat(tx, "order")? != order {
            ensure(writes(tx).count() == writes(action).count(), "inverse writes")?;
            for (write, original) in writes(tx).zip(writes(action)) {
                let name = field(original, "name")?;
                ensure(field(write, "name")? == name, "inverse record name")?;
                let mut expected = field(original, "value")?.clone();
                if undo {
                    expected = Value::Null;
                    if let Some(earlier) = index.before(string(original, "name")?, order) {
                        let earlier = index.action(earlier)?;
                        let value = writes(&earlier).find(|w| w.get("name") == Some(name));
                        expected = field(value.ok_or_else(|| bad("the record's writer changed"))?, "value")?.clone();
                    }
                }
                ensure(field(write, "value")? == &expected, "inverse record value")?;
            }
        }
        Ok(())
    }

    /// A reset ends at solved, by a word or, when the puzzle is there already, as a record. A new solve and a practice
    /// copy begin there with their first action. Each was confirmed, which a Jumble word has no room to say.
    fn lifecycle(&self, tx: &Value) -> Result<()> {
        let row = string(tx, "row")?;
        if !matches!(row, "session.reset" | "session.new" | "session.practice") {
            return Ok(());
        }
        ensure(
            row == "session.reset" || (nat(tx, "order")? == 1 && self.locks.is_empty()),
            "a session start that is not the first action",
        )?;
        ensure(
            string(tx, "kind")? == "jumble_word" || field(tx, "confirm")? == &Value::Bool(true),
            "a reset or a session start without its confirmation",
        )?;
        let solved = match &self.poses {
            Some(poses) if self.on => poses.are_solved(),
            _ => self.hash == self.kernel.solved().digest(),
        };
        ensure(solved, "a reset or a session start that does not end at solved")
    }

    pub fn action(
        &mut self,
        input: &Input,
        index: &mut Index,
        tx: &Value,
        (offset, frame): (u64, u64),
        (kind, history): Class,
        origin: Value,
    ) -> Result<Value> {
        // A run alone causes no durable action (the command layer's `runtime_may`).
        ensure(field(tx, "caller")? == &text("shell"), "an action whose caller is not the shell")?;
        let before = self.hash.clone();
        let domain = self.domain();
        // An arrangement that the solver made by hand is stored as a change of the layout, and is no step of a history.
        let step = if by_hand(input, tx)? { "stored" } else { history };
        let (target, rollback) = index.advance(tx, offset, self.epoch, step)?;
        let action = target.as_ref().unwrap_or(tx);
        let undo = string(tx, "kind")? == "undo";
        let original = string(action, "kind")?;
        let mechanical = matches!(original, "commit" | "crossing" | "exit" | "jumble_move" | "jumble_word" | "branch");
        if string(tx, "kind")? != "commit" {
            ensure(field(tx, "recipe")? == &Value::Null, "unexpected recipe")?;
        }
        if matches!(original, "workspace" | "lock") && target.is_none() {
            nat(tx, "job")?;
            string(tx, "result")?;
        } else {
            ensure(field(tx, "job")? == &Value::Null && field(tx, "result")? == &Value::Null, "unexpected job")?;
        }
        if target.is_some() && original != "branch" {
            ensure(
                tx.get("policy").is_some() == action.get("policy").is_some()
                    && tx.get("record").is_some() == action.get("record").is_some()
                    && tx.get("records").is_some() == action.get("records").is_some(),
                "inverse payload",
            )?;
        }
        if mechanical && original != "crossing" { self.entrance = None; }
        let mut to = None;
        let effect = match original {
            "commit" => self.full(index, action, undo)?,
            "crossing" | "exit" => {
                self.cross(index, action, undo, target.is_some())?;
                Effect::default()
            }
            "jumble_move" | "jumble_word" => {
                ensure(self.on, "Jumble word outside Jumble")?;
                let (exact, poses) = (self.exact.as_ref().unwrap(), self.poses.as_mut().unwrap());
                let held = poses.held(exact, &self.layers, &self.locks)?;
                poses.apply(exact, action, undo, &held, self.strict)?
            }
            "branch" => {
                to = Some(self.branch(index, tx)?);
                Effect::default()
            }
            _ => {
                self.workspace(index, tx, action, undo)?;
                Effect::default()
            }
        };
        self.layers.follow(input, index, tx)?;
        if mechanical {
            self.state += 1;
            index.move_head(tx, effect.entry, effect.applied, to)?;
            self.hash = if let Some(proof) = &self.entrance {
                if self.on { proof.jumble.clone() } else { proof.full.clone() }
            } else if self.on {
                self.poses.as_ref().unwrap().hash(self.exact.as_ref().unwrap())
            } else {
                labels_hash(&self.labels)
            };
        }
        if target.is_none() {
            self.lifecycle(tx)?;
        }
        let part = target.is_none() && kind == "partial_undo";
        let inside = Some((effect.entry, effect.applied)).filter(|_| part);
        self.lines.follow(input, index, tx, history, (index.head, inside))?;
        let rev = field(tx, "revision")?;
        let pre = string(tx, "pre")?;
        let post = string(tx, "post")?;
        let difference = if pre != before {
            "pre"
        } else if post != self.hash {
            "post"
        } else if string(tx, "literal")? != effect.literal {
            "literal"
        } else if orbits(tx)? != self.locks {
            "orbits"
        } else if string(rev, "digest")? != self.hash {
            "revision digest"
        } else if string(rev, "session")? != string(self.genesis, "session")?
            || nat(rev, "epoch")? != self.epoch
            || string(rev, "identity")? != self.kernel.identity().model_id
        {
            "revision identity"
        } else if string(rev, "mode")? != if self.on { "jumble_on" } else { "jumble_off" }
            || string(rev, "head")? != format!("e{}", index.head)
        {
            "revision head or mode"
        } else if nat(rev, "state")? != self.state
            || nat(rev, "workspace")? != self.workspace
            || nat(rev, "protection")? != self.protection
        {
            "revision counters"
        } else {
            ""
        };
        let partial = if string(action, "row")? == "session.undo.partial" {
            object([("entry", int(effect.entry)), ("applied", int(effect.applied))])
        } else {
            Value::Null
        };
        let head = index.get(index.head)?;
        for write in writes(tx) {
            let name = string(write, "name")?;
            let own = name == ARRANGEMENT && own_record(input, write)?;
            if name == ARRANGEMENT {
                let value = field(write, "value")?;
                self.arranged = if own { text(&sha256_hex(value.canonical().as_bytes())) } else { Value::Null };
            }
            if history == "layout" || kind == "layout_change" || self.layout.contains_key(name) {
                match field(write, "value")? {
                    _ if own => {
                        self.layout.remove(name);
                    }
                    Value::Null => {
                        self.layout.remove(name);
                    }
                    value => {
                        self.layout.insert(name.to_owned(), value.clone());
                    }
                }
            }
        }
        let mut home = std::collections::BTreeMap::new();
        if let Some(watch) = self.expect.get("pieces") {
            for p in watch.as_array().ok_or_else(|| bad("pieces"))? {
                let id = p.as_i64().filter(|&i| (0..c600_kernel::PIECES as i64).contains(&i)).ok_or_else(|| bad("piece"))?;
                home.insert(id.to_string(), Value::Bool(!self.on && self.full.home(&self.labels,id)));
            }
        }
        let row = object([
            ("home", Value::Object(home)),
            (
                "stored_layout",
                Value::Bool(
                    string(tx, "row")? == "work.layout.set"
                        && kind == "layout_change"
                        && writes(tx).map(|w| w.get("name")).eq([Some(&text(ARRANGEMENT))]),
                ),
            ),
            ("orbits", self.whole_orbits()),
            ("frame", int(frame)),
            ("number", field(tx, "order")?.clone()),
            ("off_lattice", int(u64::from(self.on && self.poses.as_ref().is_some_and(Poses::off_lattice)))),
            ("revision", int(self.state)),
            ("protection", int(self.protection)),
            ("epoch", int(self.epoch)),
            ("row", field(tx, "row")?.clone()),
            ("command", text(unnamed(string(tx, "command")?))),
            ("caller", field(tx, "caller")?.clone()),
            ("origin", origin),
            ("domain", domain),
            ("after_domain", self.domain()),
            ("kind", text(kind)),
            ("history", text(history)),
            ("place", self.lines.told()),
            ("partial", partial),
            ("rollback", rollback),
            ("head", int(index.head)),
            ("head_entry", super::target(head.entry)),
            ("applied", int(head.applied)),
            ("moves", index.tops(0)),
            ("layout", index.tops(1)),
            ("desk", index.tops(2)),
            ("layout_digest", self.layout_digest()),
            ("arranged", self.arranged.clone()),
            ("steps", Value::Array(effect.steps)),
            ("effect_size", int(effect.size as u64)),
            ("effect_unit", text(if matches!(original, "jumble_move" | "jumble_word") { "pieces" } else { "slots" })),
            ("literal", text(&effect.literal)),
            ("before", text(&before)),
            ("after", text(&self.hash)),
            ("recorded_before", text(pre)),
            ("recorded_after", text(post)),
            ("first_difference", if difference.is_empty() { Value::Null } else { text(difference) }),
        ]);
        Ok(extend(row, Target::of(tx)?.told()))
    }
}
