//! Random access to witnesses, never to old states. The fixed-width index lives
//! beside the report, with one link per push for the two pairs of stacks and
//! parent/child links for walking the active mechanical branch in forward order.
use super::*;
use std::io::{BufReader, Read, Seek, SeekFrom};

#[derive(Default, Clone, Copy)]
pub(crate) struct Node {
    pub offset: u64,
    pub below: u64,
    pub parent: u64,
    pub child: u64,
    pub entry: u64,
    pub applied: u64,
}

pub(crate) struct Index {
    file: File,
    journal: BufReader<File>,
    stacks: [[u64; 2]; 2],
    pub head: u64,
    rollback: Option<(String, u64, u64, String, u64)>,
}

impl Index {
    pub fn new(file: File, journal: File) -> Result<Self> {
        let mut index = Self { file, journal: BufReader::new(journal), stacks: [[0; 2]; 2], head: 0, rollback: None };
        index.put(0, Node::default())?;
        Ok(index)
    }

    pub fn get(&mut self, order: u64) -> Result<Node> {
        self.file.seek(SeekFrom::Start(order * 48))?;
        let mut bytes = [0; 48];
        self.file.read_exact(&mut bytes)?;
        let n = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
        Ok(Node { offset: n(0), below: n(8), parent: n(16), child: n(24), entry: n(32), applied: n(40) })
    }

    fn put(&mut self, order: u64, node: Node) -> Result<()> {
        self.file.seek(SeekFrom::Start(order * 48))?;
        let fields = [node.offset, node.below, node.parent, node.child, node.entry, node.applied];
        let mut bytes = [0; 48];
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

    fn gesture(&mut self, tx: &Value, epoch: u64) -> Result<Value> {
        let last = self.rollback.take();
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
        self.rollback = Some((name.into(), i, k, dir.into(), epoch));
        Ok(object([("gesture", text(name)), ("step", int(i)), ("of", int(k)), ("direction", text(dir))]))
    }

    // Propagate cuts from the top down. Even the transitive set of overwritten
    // names may be long, so keep a linked list of the dropped writes on disk.
    fn cut(&mut self, history: usize, stack: usize, tx: &Value) -> Result<()> {
        let mut current = self.stacks[history][stack];
        let (mut previous, mut dropped) = (0, 0);
        while current != 0 {
            let mut node = self.get(current)?;
            let next = node.below;
            let action = self.action(current)?;
            let overlaps =
                |other: &Value| writes(&action).any(|a| writes(other).any(|b| a.get("name") == b.get("name")));
            let mut remove = overlaps(tx);
            let mut link = dropped;
            while !remove && link != 0 {
                remove = overlaps(&self.action(link)?);
                link = self.get(link)?.below;
            }
            if remove {
                if previous == 0 {
                    self.stacks[history][stack] = next;
                } else {
                    let mut above = self.get(previous)?;
                    above.below = next;
                    self.put(previous, above)?;
                }
                node.below = dropped;
                self.put(current, node)?;
                dropped = current;
            } else {
                previous = current;
            }
            current = next;
        }
        Ok(())
    }

    /// Resolve the actual top before applying an inverse. An interrupted
    /// rollback can end after any landed step, including just before an epoch.
    pub fn advance(&mut self, tx: &Value, offset: u64, epoch: u64, history: &str) -> Result<(Option<Value>, Value)> {
        let order = nat(tx, "order")?;
        let kind = string(tx, "kind")?;
        let gesture = self.gesture(tx, epoch)?;
        let h = usize::from(history == "layout");
        let mut node = Node { offset, parent: self.head, ..Node::default() };
        let mut target = None;
        if matches!(kind, "undo" | "redo") {
            let stack = usize::from(kind == "redo");
            let top = self.stacks[h][stack];
            ensure(top > 0 && nat(tx, "target")? == top, "inverse target is not the history top")?;
            let mut moved = self.get(top)?;
            self.stacks[h][stack] = moved.below;
            moved.below = self.stacks[h][1 - stack];
            self.stacks[h][1 - stack] = top;
            self.put(top, moved)?;
            target = Some(self.action(top)?);
        } else {
            ensure(field(tx, "target")? == &Value::Null, "unexpected inverse target")?;
            if writes(tx).next().is_some() {
                for other in 0..2 {
                    if other != h || history == "none" {
                        self.cut(other, 0, tx)?;
                        self.cut(other, 1, tx)?;
                    }
                }
            }
            if history != "none" {
                node.below = self.stacks[h][0];
                self.stacks[h] = [order, 0];
            }
        }
        self.put(order, node)?;
        Ok((target, gesture))
    }

    pub fn move_head(&mut self, tx: &Value, entry: u64, applied: u64) -> Result<()> {
        let order = nat(tx, "order")?;
        match string(tx, "kind")? {
            "undo" => {
                ensure(nat(tx, "target")? == self.head, "undo is not at the mechanical head")?;
                self.head = self.get(self.head)?.parent;
            }
            "redo" => {
                let to = nat(tx, "target")?;
                ensure(self.get(to)?.parent == self.head, "redo has another parent")?;
                self.head = to;
            }
            _ => {
                let mut parent = self.get(self.head)?;
                parent.child = order;
                self.put(self.head, parent)?;
                let mut node = self.get(order)?;
                node.entry = entry;
                node.applied = applied;
                self.put(order, node)?;
                self.head = order;
            }
        }
        Ok(())
    }

    pub fn tops(&self, history: usize) -> Value {
        let [undo, redo] = self.stacks[history];
        object([("undo", target(undo)), ("redo", target(redo))])
    }
}

pub(crate) fn writes(tx: &Value) -> impl Iterator<Item = &Value> {
    tx.get("record").into_iter().chain(tx.get("records").and_then(Value::as_array).into_iter().flatten())
}
