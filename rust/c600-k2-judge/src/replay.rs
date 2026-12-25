use super::*;
use history::writes;

pub(crate) struct Fold<'a> {
    root: &'a Path,
    kernel: &'a Kernel,
    genesis: &'a Value,
    expect: &'a Value,
    commands: Value,
    full: Full,
    labels: Vec<i32>,
    exact: Option<Exact>,
    poses: Option<Poses>,
    on: bool,
    pub hash: String,
    pub epoch: u64,
    state: u64,
    workspace: u64,
    protection: u64,
    locks: Vec<usize>,
    strict: bool,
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
            on: false,
            epoch: nat(genesis, "epoch")?,
            state: 0,
            workspace: 0,
            protection: 0,
            locks: orbits(genesis)?,
            strict: false,
        };
        if expect.get("jumble").is_some() {
            fold.pin()?;
        }
        Ok(fold)
    }

    fn domain(&self) -> Value {
        text(if self.on { "jumble" } else { "full" })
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

    pub fn classify(&self, tx: &Value) -> Result<Class> {
        let (kind, row) = (string(tx, "kind")?, string(tx, "row")?);
        let commands = field(&self.commands, "commands")?.as_array().unwrap();
        let known = commands.iter().find(|c| c.get("id").and_then(Value::as_str) == Some(row));
        let name = match (kind, row) {
            ("commit", "twist.apply" | "jumble.twist.menu") => "turn",
            ("commit", "session.undo.partial") => "partial_undo",
            ("commit", "operation.execute" | "operation.preview.commit" | "file.log.import") => "word",
            ("commit" | "jumble_word", "session.reset") => "reset",
            ("undo" | "redo", "session.rollback") => "rollback_step",
            ("undo", "layout.undo") => return Ok(("undo", "layout")),
            ("redo", "layout.redo") => return Ok(("redo", "layout")),
            ("undo", "session.undo") => "undo",
            ("redo", "session.redo") => "redo",
            ("crossing", "jumble.on") => "jumble_on",
            ("exit", "jumble.off") => "jumble_off",
            ("jumble_move", "jumble.twist.menu") => "turn",
            ("jumble_word", "jumble.word.commit") => "word",
            ("policy", "protection.policy.set") | ("protection", "protection.orbit.set") => "protection",
            ("record", "session.new" | "session.practice" | "session.reset") => "record",
            ("record", _) if known.is_some_and(|c| c.get("kind") == Some(&text("workspace"))) => "record",
            ("workspace", _) if known.is_some_and(|c| c.get("kind") == Some(&text("workspace"))) => {
                let undo = string(known.unwrap(), "undo")?;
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

    fn full(&mut self, index: &mut Index, action: &Value, undo: bool, locks: &[usize]) -> Result<Effect> {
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
            let original = letters(self.kernel, &index.action(entry)?)?;
            ensure(
                original[applied as usize..prior.applied as usize].iter().rev().map(|m| -*m).eq(moves.iter().copied()),
                "partial undo differs from head suffix",
            )?;
        }
        if undo {
            moves = moves.into_iter().rev().map(|m| -m).collect();
        }
        let size = self.full.apply(&mut self.labels, &moves, locks, self.strict)?;
        if let Some(poses) = &mut self.poses {
            poses.retained(self.exact.as_ref().unwrap(), &moves)?;
        }
        let steps = moves.iter().map(|&m| Value::Int(m as i64)).collect();
        Ok(Effect { size, steps, literal: labels_hash(&moves), entry, applied })
    }

    fn cross(&mut self, index: &mut Index, action: &Value, undo: bool) -> Result<()> {
        let exit = string(action, "kind")? == "exit";
        ensure(self.on == (exit != undo), "wrong crossing direction")?;
        self.pin()?;
        let exact = self.exact.as_ref().unwrap();
        let first = self.poses.is_none();
        if first {
            ensure(string(self.genesis, "start")? == self.kernel.solved().digest(), "Jumble without solved witness")?;
        }
        let poses = self.poses.get_or_insert_with(Poses::solved);
        if !undo {
            poses.witness(exact, self.kernel, index, action, first)?;
        }
        if self.on {
            self.labels = poses.project(exact, exit)?;
        } else {
            ensure(poses.project(exact, false)? == self.labels, "crossing labels do not agree with poses")?;
        }
        self.on = !self.on;
        if exit {
            let record = field(action, "crossing")?;
            ensure(
                string(record, "labels")? == labels_hash(&self.labels) && string(record, "poses")? == poses.hash(exact),
                "exit checkpoint digests",
            )?;
        }
        Ok(())
    }

    fn workspace(&mut self, index: &mut Index, tx: &Value, action: &Value, undo: bool) -> Result<()> {
        let order = nat(action, "order")?;
        let kind = string(action, "kind")?;
        self.workspace += 1;
        if matches!(kind, "policy" | "protection") {
            self.protection += 1;
        }
        if kind == "policy" {
            let mut expected = string(action, "policy")?.to_owned();
            if undo {
                expected = "net".into();
                for i in (1..order).rev() {
                    if let Some(v) = index.action(i)?.get("policy").and_then(Value::as_str) {
                        expected = v.to_owned();
                        break;
                    }
                }
            }
            ensure(string(tx, "policy")? == expected, "policy inverse")?;
            self.strict = expected == "strict";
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
                    for i in (1..order).rev() {
                        let earlier = index.action(i)?;
                        if let Some(value) = writes(&earlier).find(|w| w.get("name") == Some(name)) {
                            expected = field(value, "value")?.clone();
                            break;
                        };
                    }
                }
                ensure(field(write, "value")? == &expected, "inverse record value")?;
            }
        }
        Ok(())
    }

    pub fn action(
        &mut self,
        index: &mut Index,
        tx: &Value,
        offset: u64,
        frame: u64,
        (kind, history): Class,
        origin: Value,
    ) -> Result<Value> {
        let before = self.hash.clone();
        let domain = self.domain();
        let (target, rollback) = index.advance(tx, offset, self.epoch, history)?;
        let action = target.as_ref().unwrap_or(tx);
        let undo = string(tx, "kind")? == "undo";
        let original = string(action, "kind")?;
        let mechanical = matches!(original, "commit" | "crossing" | "exit" | "jumble_move" | "jumble_word");
        let locks = self.locks.clone();
        if mechanical || target.is_some() {
            ensure(field(tx, "caller")? == &text("shell"), "non-shell move")?;
        }
        if string(tx, "kind")? != "commit" {
            ensure(field(tx, "recipe")? == &Value::Null, "unexpected recipe")?;
        }
        if original == "workspace" && target.is_none() {
            ensure(field(tx, "caller")? == &text("shell"), "non-shell stored workspace row")?;
            nat(tx, "job")?;
            string(tx, "result")?;
        } else {
            ensure(field(tx, "job")? == &Value::Null && field(tx, "result")? == &Value::Null, "unexpected job")?;
        }
        if target.is_some() {
            ensure(
                tx.get("policy").is_some() == action.get("policy").is_some()
                    && tx.get("record").is_some() == action.get("record").is_some()
                    && tx.get("records").is_some() == action.get("records").is_some(),
                "inverse payload",
            )?;
        }
        let effect = match original {
            "commit" => self.full(index, action, undo, &locks)?,
            "crossing" | "exit" => {
                self.cross(index, action, undo)?;
                Effect::default()
            }
            "jumble_move" | "jumble_word" => {
                ensure(self.on, "Jumble word outside Jumble")?;
                self.poses.as_mut().unwrap().apply(self.exact.as_ref().unwrap(), action, undo, &locks, self.strict)?
            }
            _ => {
                self.workspace(index, tx, action, undo)?;
                Effect::default()
            }
        };
        if mechanical {
            self.state += 1;
            index.move_head(tx, effect.entry, effect.applied)?;
            self.hash = if self.on {
                self.poses.as_ref().unwrap().hash(self.exact.as_ref().unwrap())
            } else {
                labels_hash(&self.labels)
            };
        }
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
        Ok(object([
            ("frame", int(frame)),
            ("number", field(tx, "order")?.clone()),
            ("epoch", int(self.epoch)),
            ("row", field(tx, "row")?.clone()),
            ("command", field(tx, "command")?.clone()),
            ("origin", origin),
            ("domain", domain),
            ("after_domain", self.domain()),
            ("kind", text(kind)),
            ("history", text(history)),
            ("target", field(tx, "target")?.clone()),
            ("partial", partial),
            ("rollback", rollback),
            ("head", int(index.head)),
            ("head_entry", super::target(head.entry)),
            ("applied", int(head.applied)),
            ("moves", index.tops(0)),
            ("layout", index.tops(1)),
            ("steps", Value::Array(effect.steps)),
            ("effect_size", int(effect.size as u64)),
            ("effect_unit", text(if matches!(original, "jumble_move" | "jumble_word") { "pieces" } else { "slots" })),
            ("literal", text(&effect.literal)),
            ("before", text(&before)),
            ("after", text(&self.hash)),
            ("recorded_before", text(pre)),
            ("recorded_after", text(post)),
            ("first_difference", if difference.is_empty() { Value::Null } else { text(difference) }),
        ]))
    }
}
