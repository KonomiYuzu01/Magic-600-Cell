//! Random access to witnesses, never to old states. The fixed-width index lives
//! beside the report, with one link per push for the three pairs of stacks and one
//! to the parent for walking the active mechanical branch. In memory stand only the
//! names that are asked for again: of commands, and of the records that actions wrote.
use super::*;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashSet};
use std::io::{BufReader, Read, Seek, SeekFrom};

#[derive(Default, Clone, Copy)]
pub(crate) struct Node {
    pub offset: u64,
    pub below: u64,
    pub parent: u64,
    pub entry: u64,
    pub applied: u64,
    /// The head after the action: itself, or the node to which a move to a line led.
    pub after: u64,
}

const NODE: u64 = 48;

/// The steps of one stack that wrote a record, by its name. A step's rank grows toward the top of its stack: an undo
/// stack holds its orders ascending, and a redo stack, which only takes the top of the undo stack, descending.
#[derive(Default)]
struct Writers(BTreeMap<String, BTreeSet<i64>>);

fn rank(stack: usize, order: u64) -> i64 {
    if stack == 0 {
        order as i64
    } else {
        -(order as i64)
    }
}

impl Writers {
    /// A move to a line stands in its stack without the name that it can give the line, which no undo takes back.
    fn add(&mut self, action: &Value, rank: i64) {
        if action.get("kind").and_then(Value::as_str) == Some("branch") {
            return;
        }
        for name in names(action) {
            self.0.entry(name.into()).or_default().insert(rank);
        }
    }
    fn remove(&mut self, action: &Value, rank: i64) {
        for name in names(action) {
            if let Some(ranks) = self.0.get_mut(name) {
                ranks.remove(&rank);
            }
        }
    }
    /// The highest step beneath `rank` that wrote `name`.
    fn beneath(&self, name: &str, rank: i64) -> Option<i64> {
        self.0.get(name)?.range(..rank).next_back().copied()
    }
}

/// The row under which the host writes the solver's things into a practice copy, before its first epoch. It is no row of the
/// command table.
pub(crate) const THINGS: &str = "session.practice.things";
/// The record of such a write that says what each of its other records was in the solve: `session/things/<n>`, from 1.
const TAKEN: &str = "session/things/";

/// The histories by their names in the report: that of the moves, of the layout and of the desk.
const HISTORIES: [&str; 3] = ["moves", "layout", "desk"];
const DESK: usize = 2;

pub(crate) struct Index {
    file: File,
    journal: BufReader<File>,
    stacks: [[u64; 2]; 3],
    writers: [[Writers; 2]; 3],
    /// Steps that a write cut out of a stack. They keep their place in its links until the top comes to them.
    cut: HashSet<u64>,
    /// The actions that wrote each record, inverses included, in order.
    written: BTreeMap<String, Vec<u64>>,
    /// How many versions a record had behind it when a practice copy took it from its solve.
    earlier: BTreeMap<String, u64>,
    /// The IDs of every command and of every rollback gesture.
    used: HashSet<String>,
    /// The actions that made a practice copy, which no undo reaches. `None` where the journal is no practice copy.
    start: Option<HashSet<u64>>,
    pub head: u64,
    rollback: Option<(String, u64, u64, String, u64)>,
}

impl Index {
    pub fn new(file: File, journal: File) -> Result<Self> {
        let mut index = Self {
            file,
            journal: BufReader::new(journal),
            stacks: [[0; 2]; 3],
            writers: Default::default(),
            cut: HashSet::new(),
            written: BTreeMap::new(),
            earlier: BTreeMap::new(),
            used: HashSet::new(),
            start: None,
            head: 0,
            rollback: None,
        };
        index.put(0, Node::default())?;
        Ok(index)
    }

    pub fn get(&mut self, order: u64) -> Result<Node> {
        self.file.seek(SeekFrom::Start(order * NODE))?;
        let mut bytes = [0; NODE as usize];
        self.file.read_exact(&mut bytes)?;
        let n = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        Ok(Node { offset: n(0), below: n(8), parent: n(16), entry: n(24), applied: n(32), after: n(40) })
    }

    fn put(&mut self, order: u64, node: Node) -> Result<()> {
        self.file.seek(SeekFrom::Start(order * NODE))?;
        let fields = [node.offset, node.below, node.parent, node.entry, node.applied, node.after];
        let mut bytes = [0; NODE as usize];
        for (slot, value) in bytes.chunks_exact_mut(8).zip(fields) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        self.file.write_all(&bytes)?;
        Ok(())
    }

    pub fn action(&mut self, order: u64) -> Result<Value> {
        let offset = self.get(order)?.offset;
        self.journal.seek(SeekFrom::Start(offset))?;
        let frame = input::frame(&mut self.journal)?.ok_or_else(|| bad("target disappeared"))?;
        let tx = field(&frame.value, "transaction")?;
        ensure(nat(tx, "order")? == order, "changed target")?;
        Ok(tx.clone())
    }

    /// The last action before `order` that wrote the record `name`.
    pub fn before(&self, name: &str, order: u64) -> Option<u64> {
        let orders = self.written.get(name)?;
        orders[..orders.partition_point(|&o| o < order)].last().copied()
    }

    pub fn version(&self, name: &str) -> u64 {
        self.earlier.get(name).copied().unwrap_or(0) + self.written.get(name).map_or(0, |writes| writes.len() as u64)
    }

    /// Takes the versions of the solver's things that the action `tx` wrote into a practice copy, whose records `object`
    /// reads. They come from the shell, directly behind the action that began the copy and the writes before this one, and
    /// the record that says what they were names each of them and nothing else.
    pub fn take(&mut self, tx: &Value, object: impl Fn(&Value) -> Result<Value>) -> Result<()> {
        let order = nat(tx, "order")?;
        ensure(
            tx.get("history") == Some(&text("none"))
                && self.start.as_ref().is_some_and(|start| start.len() as u64 == order && start.contains(&order))
                && self.before(&format!("{TAKEN}{}", order - 1), order) == None
                && (order == 2 || self.before(&format!("{TAKEN}{}", order - 2), order) == Some(order - 1)),
            "the solver's things come elsewhere than at the start of a practice copy",
        )?;
        let (own, things): (Vec<_>, Vec<_>) =
            writes(tx).partition(|write| write.get("name") == Some(&text(&format!("{TAKEN}{}", order - 1))));
        let [own] = own[..] else { return Err(bad("things that do not say what they were")) };
        let was = object(own)?;
        let was =
            field(field(&was, "payload")?, "things")?.as_object().ok_or_else(|| bad("what the things were"))?.clone();
        let named = things.iter().filter_map(|write| write.get("name")?.as_str());
        ensure(named.eq(was.keys().map(String::as_str)), "other things than the write names")?;
        for (name, was) in &was {
            let version = nat(was, "version")?;
            ensure(version > 0 && self.version(name) == 1, "a thing that is in the copy already")?;
            self.earlier.insert(name.clone(), version - 1);
        }
        Ok(())
    }

    /// The action whose write gave the record `name` its version `version`, which every write advances. An undo gives
    /// back what the write before wrote, so that one is the action.
    pub fn write(&mut self, name: &str, version: u64) -> Result<Option<u64>> {
        let first = 1 + self.earlier.get(name).copied().unwrap_or(0);
        let at = version.checked_sub(first).and_then(|n| self.written.get(name)?.get(n as usize)).copied();
        at.map_or(Ok(None), |at| self.source(name, at))
    }

    /// The action whose write gave the record `name` the value that stands before `order`.
    pub fn standing(&mut self, name: &str, order: u64) -> Result<Option<u64>> {
        self.before(name, order).map_or(Ok(None), |at| self.source(name, at))
    }

    fn source(&mut self, name: &str, mut at: u64) -> Result<Option<u64>> {
        loop {
            let tx = self.action(at)?;
            match string(&tx, "kind")? {
                "redo" => return Ok(Some(Target::action(&tx)?)),
                "undo" => match self.before(name, Target::action(&tx)?) {
                    Some(earlier) => at = earlier,
                    None => return Ok(None),
                },
                _ => return Ok(Some(at)),
            }
        }
    }

    fn gesture(&mut self, tx: &Value, epoch: u64) -> Result<Value> {
        let last = self.rollback.take();
        ensure(self.used.insert(string(tx, "command")?.into()), "a command ID that comes twice")?;
        if string(tx, "row")? != "session.rollback" {
            return Ok(Value::Null);
        }
        let (name, tail) = string(tx, "command")?.rsplit_once('#').ok_or_else(|| bad("rollback gesture"))?;
        let (i, k) = tail.split_once('/').ok_or_else(|| bad("rollback step"))?;
        let decimal = |s: &str| {
            s.parse::<u64>()
                .ok()
                .filter(|n| n.to_string() == s && *n <= i64::MAX as u64)
                .ok_or_else(|| bad("rollback count"))
        };
        let (i, k, dir) = (decimal(i)?, decimal(k)?, string(tx, "kind")?);
        ensure(
            !name.is_empty() && i > 0 && i <= k && (i == 1 || last == Some((name.into(), i - 1, k, dir.into(), epoch))),
            "rollback sequence",
        )?;
        ensure(i > 1 || self.used.insert(name.into()), "a rollback gesture whose ID comes twice")?;
        self.rollback = Some((name.into(), i, k, dir.into(), epoch));
        Ok(object([("gesture", text(name)), ("step", int(i)), ("of", int(k)), ("direction", text(dir))]))
    }

    /// Takes out of a stack the steps that a write of `names` reaches: from the top down each that wrote one of the
    /// records, whose own records then reach the steps beneath it. A step above it stays.
    fn cut(&mut self, history: usize, stack: usize, written: &BTreeSet<String>) -> Result<()> {
        let mut reached = written.clone();
        let mut next = BinaryHeap::new();
        for name in written {
            next.extend(self.writers[history][stack].beneath(name, i64::MAX).map(|rank| (rank, name.to_owned())));
        }
        while let Some((rank, name)) = next.pop() {
            if self.cut.insert(rank.unsigned_abs()) {
                let action = self.action(rank.unsigned_abs())?;
                self.writers[history][stack].remove(&action, rank);
                for name in names(&action).filter(|&name| reached.insert(name.to_owned())) {
                    let beneath = self.writers[history][stack].beneath(name, rank);
                    next.extend(beneath.map(|rank| (rank, name.to_owned())));
                }
            }
            next.extend(self.writers[history][stack].beneath(&name, rank).map(|rank| (rank, name)));
        }
        self.settle(history, stack)
    }

    /// Gives the desk the undoable steps of the move history that share a record with a new step of the desk, or with one
    /// that goes over with it: an earlier build wrote them there. They keep their order, beneath the new step, and what
    /// made a practice copy stays. `written` then has all their records.
    fn take_over(&mut self, written: &mut BTreeSet<String>) -> Result<()> {
        let mut taken = BTreeMap::new();
        let mut next: Vec<_> = written.iter().cloned().collect();
        while let Some(name) = next.pop() {
            let ranks: Vec<_> = self.writers[0][0].0.get(&name).into_iter().flatten().copied().collect();
            for order in ranks.into_iter().map(i64::unsigned_abs) {
                if taken.contains_key(&order) || self.start.as_ref().is_some_and(|start| start.contains(&order)) {
                    continue;
                }
                let action = self.action(order)?;
                next.extend(names(&action).filter(|&name| written.insert(name.to_owned())).map(str::to_owned));
                taken.insert(order, action);
            }
        }
        for (&order, action) in &taken {
            self.writers[0][0].remove(action, rank(0, order));
            self.writers[DESK][0].add(action, rank(0, order));
            self.unlink(0, order)?;
            let above = self.above(DESK, order)?;
            let mut node = self.get(order)?;
            node.below = self.link(DESK, above, order)?;
            self.put(order, node)?;
        }
        self.settle(0, 0)
    }

    /// The lowest step above the place of `order` on an undo stack, or 0 when that is the top.
    fn above(&mut self, history: usize, order: u64) -> Result<u64> {
        let (mut above, mut at) = (0, self.stacks[history][0]);
        while at > order {
            above = at;
            at = self.get(at)?.below;
        }
        Ok(above)
    }

    /// Lets `above`, or the top of the undo stack when it is 0, stand on `below`, and gives what it stood on.
    fn link(&mut self, history: usize, above: u64, below: u64) -> Result<u64> {
        if above == 0 {
            return Ok(std::mem::replace(&mut self.stacks[history][0], below));
        }
        let mut node = self.get(above)?;
        let was = std::mem::replace(&mut node.below, below);
        self.put(above, node)?;
        Ok(was)
    }

    fn unlink(&mut self, history: usize, order: u64) -> Result<()> {
        let above = self.above(history, order)?;
        let below = self.get(order)?.below;
        ensure(self.link(history, above, below)? == order, "a step that its history does not hold")
    }

    /// Moves the top of a stack down over the steps that were cut out of it.
    fn settle(&mut self, history: usize, stack: usize) -> Result<()> {
        while self.cut.remove(&self.stacks[history][stack]) {
            self.stacks[history][stack] = self.get(self.stacks[history][stack])?.below;
        }
        Ok(())
    }

    /// Resolve the actual top before applying an inverse. An interrupted
    /// rollback can end after any landed step, including just before an epoch.
    pub fn advance(&mut self, tx: &Value, offset: u64, epoch: u64, history: &str) -> Result<(Option<Value>, Value)> {
        let order = nat(tx, "order")?;
        let kind = string(tx, "kind")?;
        let gesture = self.gesture(tx, epoch)?;
        let h = HISTORIES.iter().position(|&name| name == history).unwrap_or(0);
        if order == 1 && string(tx, "row")? == "session.practice" {
            self.start = Some(HashSet::new());
        }
        if let Some(start) = &mut self.start {
            if string(tx, "command")?.starts_with("start/") && field(tx, "caller")? == &text("shell") {
                start.insert(order);
            }
        }
        let mut node = Node { offset, parent: self.head, ..Node::default() };
        let mut target = None;
        if let Target::Action(named) = Target::of(tx)? {
            let stack = usize::from(kind == "redo");
            let top = self.stacks[h][stack];
            ensure(top > 0 && named == top, "inverse target is not the history top")?;
            let mut moved = self.get(top)?;
            self.stacks[h][stack] = moved.below;
            self.settle(h, stack)?;
            moved.below = self.stacks[h][1 - stack];
            self.stacks[h][1 - stack] = top;
            self.put(top, moved)?;
            let action = self.action(top)?;
            self.writers[h][stack].remove(&action, rank(stack, top));
            self.writers[h][1 - stack].add(&action, rank(1 - stack, top));
            target = Some(action);
        } else {
            let mut written: BTreeSet<_> = names(tx).map(str::to_owned).collect();
            if history != "stored" && !written.is_empty() {
                if history == HISTORIES[DESK] {
                    self.take_over(&mut written)?;
                }
                for other in (0..HISTORIES.len()).filter(|&other| other != h || history == "none") {
                    self.cut(other, 0, &written)?;
                    self.cut(other, 1, &written)?;
                }
            }
            if !matches!(history, "none" | "stored") {
                node.below = self.stacks[h][0];
                self.stacks[h] = [order, 0];
                self.writers[h][0].add(tx, rank(0, order));
                self.writers[h][1] = Writers::default();
            }
        }
        for name in names(tx) {
            self.written.entry(name.into()).or_default().push(order);
        }
        self.put(order, node)?;
        Ok((target, gesture))
    }

    /// A new action makes a node, or leads `to` one that is there.
    pub fn move_head(&mut self, tx: &Value, entry: u64, applied: u64, to: Option<u64>) -> Result<()> {
        let order = nat(tx, "order")?;
        if let Target::Action(target) = Target::of(tx)? {
            let node = self.get(target)?;
            if string(tx, "kind")? == "undo" {
                ensure(node.after == self.head, "undo is not at the mechanical head")?;
                self.head = node.parent;
            } else {
                ensure(node.parent == self.head, "redo has another parent")?;
                self.head = node.after;
            }
        } else {
            let mut node = self.get(order)?;
            (node.entry, node.applied, node.after) = (entry, applied, to.unwrap_or(order));
            self.put(order, node)?;
            self.head = node.after;
        }
        Ok(())
    }

    /// The nodes on the way from the head to the node `to`, in their order, and whether the way goes back over each. Every
    /// node follows one with a lower number. Where `skip` names another node for one, the way leads on from that.
    pub fn way(&mut self, to: u64, skip: impl Fn(u64) -> Option<u64>) -> Result<Vec<(u64, bool)>> {
        let (mut from, mut to, mut back, mut forward) = (self.head, to, Vec::new(), Vec::new());
        while from != to {
            let (node, passed) = if from > to { (&mut from, &mut back) } else { (&mut to, &mut forward) };
            let next = match skip(*node) {
                Some(other) => other,
                None => {
                    passed.push(*node);
                    self.get(*node)?.parent
                }
            };
            ensure(next < *node, "a node that follows a later one")?;
            *node = next;
        }
        Ok(back.into_iter().map(|node| (node, true)).chain(forward.into_iter().rev().map(|node| (node, false))).collect())
    }

    pub fn tops(&self, history: usize) -> Value {
        let [undo, redo] = self.stacks[history];
        object([("undo", target(undo)), ("redo", target(redo))])
    }
}

pub(crate) fn writes(tx: &Value) -> impl Iterator<Item = &Value> {
    tx.get("record").into_iter().chain(tx.get("records").and_then(Value::as_array).into_iter().flatten())
}

/// What an action writes beside the puzzle: its records, and one name each for the locked orbits and for the policy. No
/// record's name begins like those.
fn names(tx: &Value) -> impl Iterator<Item = &str> {
    let beside = match tx.get("kind").and_then(Value::as_str) {
        Some("protection") => Some("\0locked"),
        Some("policy") => Some("\0policy"),
        _ => None,
    };
    writes(tx).filter_map(|write| write.get("name")?.as_str()).chain(beside)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stacks as the product's `cut_stack` defines them: whole lists, walked from the top for every write.
    #[derive(Default)]
    struct Plain {
        stacks: [[Vec<u64>; 2]; 3],
        names: Vec<Vec<String>>,
    }

    impl Plain {
        /// The desk's undo stack takes the older steps over, as the product's `take_over` does.
        fn take_over(&mut self, written: &mut Vec<String>) {
            loop {
                let names = &self.names;
                let shares = |step: &&u64| names[**step as usize].iter().any(|name| written.contains(name));
                let Some(&step) = self.stacks[0][0].iter().find(shares) else { break };
                written.extend(self.names[step as usize].iter().cloned());
                self.stacks[0][0].retain(|&other| other != step);
                self.stacks[DESK][0].push(step);
            }
            self.stacks[DESK][0].sort_unstable();
        }

        fn cut(&mut self, history: usize, stack: usize, written: &[String]) {
            let (mut reached, names) = (written.to_vec(), &self.names);
            let mut kept = Vec::new();
            for step in std::mem::take(&mut self.stacks[history][stack]).into_iter().rev() {
                if names[step as usize].iter().any(|name| reached.contains(name)) {
                    reached.extend(names[step as usize].iter().cloned());
                } else {
                    kept.insert(0, step);
                }
            }
            self.stacks[history][stack] = kept;
        }
    }

    #[test]
    fn the_stacks_and_the_values_before_are_those_of_a_plain_walk() {
        let folder = std::env::temp_dir().join(format!("k2-stacks-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let mut journal = File::create_new(folder.join("journal")).unwrap();
        let file = File::options().read(true).write(true).create_new(true).open(folder.join("index")).unwrap();
        let mut index = Index::new(file, File::open(folder.join("journal")).unwrap()).unwrap();
        let (mut plain, mut seed, mut offset, mut cuts, mut went) = (Plain::default(), 7u64, 0, 0, 0);
        plain.names.push(Vec::new());
        let mut draw = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % n
        };
        for order in 1..=4000u64 {
            let h = draw(3) as usize;
            let stack = draw(3) as usize;
            let top = plain.stacks[h].get(stack).and_then(|steps| steps.last().copied());
            let (mut kind, mut history) = ("record", HISTORIES[h]);
            let mut names: Vec<_> = (0..draw(4)).map(|_| format!("r{}", draw(12))).collect();
            names.sort_unstable();
            names.dedup();
            match top {
                Some(top) => {
                    kind = ["undo", "redo"][stack];
                    names = plain.names[top as usize].clone();
                    let step = plain.stacks[h][stack].pop().unwrap();
                    plain.stacks[h][1 - stack].push(step);
                    plain.names.push(names.clone());
                }
                None => {
                    plain.names.push(names.clone());
                    if draw(5) == 0 {
                        history = "none";
                    }
                    let mut written = names.clone();
                    if history == "desk" {
                        let before = plain.stacks[0][0].len();
                        plain.take_over(&mut written);
                        went += before - plain.stacks[0][0].len();
                    }
                    for other in (0..3).filter(|&other| history == "none" || other != h) {
                        let before = plain.stacks[other].clone();
                        plain.cut(other, 0, &written);
                        plain.cut(other, 1, &written);
                        cuts += u64::from(before != plain.stacks[other]);
                    }
                    if history != "none" {
                        plain.stacks[h][0].push(order);
                        plain.stacks[h][1].clear();
                    }
                }
            }
            let records = names.iter().map(|name| object([("name", text(name))])).collect();
            let tx = object([
                ("order", int(order)),
                ("kind", text(kind)),
                ("row", text("a.row")),
                ("command", text(&format!("c/{order}"))),
                ("caller", text("shell")),
                ("target", top.map_or(Value::Null, int)),
                ("records", Value::Array(records)),
            ]);
            let frame = object([("transaction", tx.clone())]);
            let bytes = c600_session::journal::frame(frame.canonical().as_bytes());
            journal.write_all(&bytes).unwrap();
            index.advance(&tx, offset, 1, history).unwrap();
            offset += bytes.len() as u64;
            for (h, stacks) in plain.stacks.iter().enumerate() {
                let tops = stacks.each_ref().map(|steps| steps.last().copied().unwrap_or(0));
                assert_eq!(index.stacks[h], tops, "after action {order}");
            }
            let (name, at) = (format!("r{}", draw(12)), 1 + draw(order));
            let walked = (1..at).rev().find(|&earlier| plain.names[earlier as usize].contains(&name));
            assert_eq!(index.before(&name, at), walked, "{name} before action {at}");
        }
        assert!(cuts > 100 && went > 100, "{cuts} {went}");
        drop((index, journal));
        fs::remove_dir_all(folder).unwrap();
    }
}
