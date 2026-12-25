//! K2 P3. The window can be one or more answers behind. Check the ruling before building the bridge.
//! BFS merges identical prefixes. Replay only the *effective* host operations, on fresh real stores.
//! The session boundary models lifecycle::nothing_unsaved and an undo crossing the start of solve B.

mod common;

use c600_command::{CommandLayer, Documents, Secret, Table};
use c600_kernel::{json::Value, ProtectedSet};
use c600_session::{
    disk::MemDisk,
    documents::{DocumentStore, MemFiles},
    JournalStore,
};
use std::collections::{HashMap, HashSet};

const IDS: [&str; 2] = ["a.6cs", "b.6cs"];
const OTHER: [&str; 2] = ["a-copy.6cs", "b-copy.6cs"];
const LOG: &str = "solve.c600log";

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Action {
    Select,
    Read,
    Type,
    Revert,
    Refuse,
    Copy,
    Take,
    LoseAnswer,
    PostUndo,
    PostClose,
    PostOpen,
    PostSave,
    Pump,
    Close,
    Open,
    SaveAs,
    Switch,
    Leave,
}
use Action::*;

const ACTIONS: [Action; 18] = [
    Select, Read, Type, Revert, Refuse, Copy, Take, LoseAnswer, PostUndo, PostClose, PostOpen, PostSave, Pump, Close,
    Open, SaveAs, Switch, Leave,
];

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Doc {
    number: i64,
    edit: i64,
    // One byte identifies the entire text (so equality here is stronger than comparing its digest).
    byte: u8,
    other: bool,
    dirty: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct View {
    opening: u8,
    solve: usize,
    docs: [Option<Doc>; 2],
}

impl View {
    fn unsaved(self) -> [Option<(i64, i64)>; 2] {
        self.docs.map(|d| d.filter(|d| d.dirty).map(|d| (d.number, d.edit)))
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Input(Action, usize, View);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Window {
    host: usize,
    shown: View,
    selected: usize,
    queue: Vec<Input>,
    refused: Option<(Input, u8)>,
    lose: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Effect(Action, usize, u8);

struct Host {
    view: View,
    path: Vec<Effect>,
}

struct Model {
    layers: [CommandLayer<JournalStore>; 2],
    hosts: Vec<Host>,
    edges: HashMap<(usize, Effect), usize>,
    exits: HashSet<usize>,
    stale: usize,
    switched: usize,
    copied: usize,
    lost: usize,
}

fn initial(solve: usize, i: usize) -> u8 {
    b'A' + (2 * solve + i) as u8
}

impl Model {
    fn replay(&self, path: Vec<Effect>, exit: bool) -> Host {
        let files = [MemFiles::new(), MemFiles::new()];
        for (s, disk) in files.iter().enumerate() {
            for (i, name) in IDS.iter().enumerate() {
                disk.put(name, &[initial(s, i)]);
            }
        }
        let install = |s: usize| {
            let layer = &self.layers[s];
            let mut store = DocumentStore::new(
                common::kernel(),
                layer.table().clone(),
                layer.store().history_reader(),
                Box::new(files[s].clone()),
                LOG,
            );
            for id in IDS {
                store.open(id).unwrap();
            }
            store
        };
        let (mut solve, mut opening) = (0, 1);
        let mut store = install(solve);
        for &Effect(action, i, byte) in &path {
            let id = IDS[i];
            match action {
                Type | Revert => store.edit(id, &[byte]).unwrap(),
                Close => {
                    store.close(id, true).unwrap();
                }
                Open => {
                    store.open(id).unwrap();
                }
                SaveAs => {
                    let saved = store.save_as(id, OTHER[i]).unwrap();
                    assert_eq!(files[solve].get(OTHER[i]), Some(vec![byte]));
                    assert_eq!(saved.get("edit"), store.document(id).unwrap().get("edit"));
                }
                Switch | PostUndo => {
                    assert_eq!(store.unsaved(), 0);
                    solve ^= 1;
                    opening += 1;
                    store = install(solve);
                }
                _ => unreachable!(),
            }
        }
        let docs = std::array::from_fn(|i| {
            let d = store.document(IDS[i]).ok()?;
            let byte = d.get("contents")?.as_str()?.as_bytes()[0];
            let other = d.get("file")?.as_str()? == OTHER[i];
            let dirty = d.get("dirty") == Some(&Value::Bool(true));
            if !dirty {
                assert_eq!(files[solve].get(d.get("file")?.as_str()?), Some(vec![byte]));
            }
            Some(Doc { number: d.get("number")?.as_i64()?, edit: d.get("edit")?.as_i64()?, byte, other, dirty })
        });
        let view = View { opening, solve, docs };
        assert_eq!(view.unsaved().iter().flatten().count(), store.unsaved());
        if exit {
            let answer = store.exit().unwrap();
            assert_eq!(answer.get("file").unwrap().as_str(), Some(LOG));
            let log = c600_log::read(&files[solve].get(LOG).unwrap()).unwrap();
            for (i, d) in docs.iter().enumerate() {
                if let Some(d) = d.filter(|d| d.dirty) {
                    let name = if d.other { OTHER[i] } else { IDS[i] };
                    assert!(log.documents.iter().any(|entry| entry.dirty
                        && entry.contents == [d.byte]
                        && entry.identity == c600_log::DocumentIdentity::Path(name.into())));
                }
            }
        }
        Host { view, path }
    }

    fn apply(&mut self, w: &mut Window, input: Input, byte: u8) -> bool {
        let Input(action, i, seen) = input;
        let now = self.hosts[w.host].view;
        let doc = now.docs[i];
        if seen.opening != now.opening
            || match action {
                Switch | PostUndo | Open => false,
                Leave => seen.unsaved() != now.unsaved(),
                _ => doc.is_none() || doc != seen.docs[i],
            }
        {
            self.stale += 1;
            return false;
        }
        match action {
            Refuse => return false,
            PostUndo if now.solve == 0 => return false,
            PostUndo | Switch if now.unsaved() != [None; 2] => return false,
            PostUndo | Switch => self.switched += 1,
            Leave => {
                if self.exits.insert(w.host) {
                    self.replay(self.hosts[w.host].path.clone(), true);
                }
                return true;
            }
            // Reopen the original file after close. An open tab is selected by Read.
            Open if doc.is_some() => return false,
            _ => (),
        }
        let effect = Effect(action, i, if action == SaveAs { doc.unwrap().byte } else { byte });
        let key = (w.host, effect);
        let next = match self.edges.get(&key) {
            Some(&n) => n,
            None => {
                let mut path = self.hosts[w.host].path.clone();
                path.push(effect);
                let host = self.replay(path, false);
                let n = self.hosts.len();
                self.hosts.push(host);
                self.edges.insert(key, n);
                n
            }
        };
        w.host = next;
        let after = self.hosts[next].view;
        // Every disappearing text must be on disk, explicitly superseded or explicitly discarded.
        for (j, old) in now.docs.iter().enumerate() {
            if let Some(old) = old.filter(|d| d.dirty) {
                if after.docs[j].map(|d| d.byte) != Some(old.byte) {
                    assert_eq!((i, seen.solve, seen.opening), (j, now.solve, now.opening));
                    assert_eq!(seen.docs[j], Some(old));
                    assert!(matches!(action, Type | Revert | Close));
                }
            }
        }
        if matches!(action, Type | Revert) {
            let changed = after.docs[i].unwrap();
            assert_eq!((after.solve, changed.number, changed.byte), (seen.solve, seen.docs[i].unwrap().number, byte));
            assert_eq!(after.docs[1 - i], now.docs[1 - i]);
        }
        true
    }

    fn drain(&mut self, w: &mut Window) {
        for input in std::mem::take(&mut w.queue) {
            self.apply(w, input, 0);
        }
    }

    // An acknowledged exit, or explicit copy of the refused field, refresh and exit, is reachable
    // even after a lost answer. No more input is posted during this witness.
    fn escape(&mut self, mut w: Window) {
        if w.refused.is_some() {
            self.step(&mut w, Copy);
        }
        self.drain(&mut w);
        self.step(&mut w, Read);
        if !self.step(&mut w, Leave) {
            // One answer can go missing. Ask again with the exact inventory after the unknown outcome.
            self.step(&mut w, Read);
            assert!(self.step(&mut w, Leave));
        }
    }

    fn step(&mut self, w: &mut Window, action: Action) -> bool {
        let i = w.selected;
        let input = |action| Input(action, i, w.shown);
        match action {
            Copy | Take => {
                if w.refused.take().is_some() {
                    self.copied += usize::from(action == Copy);
                    w.shown = self.hosts[w.host].view;
                }
            }
            Pump => self.drain(w),
            LoseAnswer => w.lose = true,
            _ if w.refused.is_some() => (), // the question must be answered first
            Select => w.selected ^= 1,
            Read => w.shown = self.hosts[w.host].view,
            PostUndo => w.queue.push(input(PostUndo)),
            PostOpen => w.queue.push(input(Open)),
            PostClose => w.queue.push(input(Close)),
            PostSave => w.queue.push(input(SaveAs)),
            Type | Refuse | Revert if w.shown.docs[i].is_none() => (),
            _ => {
                let request = input(action);
                let editing = matches!(action, Type | Refuse | Revert);
                let byte = match action {
                    Revert => initial(w.shown.solve, i),
                    Type | Refuse => initial(w.shown.solve, i) + 32,
                    _ => 0,
                };
                self.drain(w);
                let accepted = self.apply(w, request, byte);
                let answer = accepted.then_some(self.hosts[w.host].view);
                let delivered = if std::mem::take(&mut w.lose) {
                    self.lost += 1;
                    None
                } else {
                    answer
                };
                if editing && delivered.is_none() {
                    w.refused = Some((request, byte));
                }
                if let Some(confirmed) = delivered {
                    assert!(accepted);
                    assert_eq!(confirmed, self.hosts[w.host].view);
                    if editing {
                        assert_eq!(confirmed.docs[i].unwrap().byte, byte);
                    }
                    if action == Leave {
                        assert!(self.exits.contains(&w.host));
                        assert_eq!((confirmed.opening, confirmed.unsaved()), (w.shown.opening, w.shown.unsaved()));
                        return true;
                    }
                    w.shown = confirmed;
                }
            }
        }
        false
    }
}

#[test]
fn every_order_through_six_events() {
    let layers = ["A", "B"].map(|s| {
        let k = common::kernel();
        let journal = JournalStore::create(Box::new(MemDisk::new())).unwrap();
        CommandLayer::new(k.clone(), Table::h08(), Secret::fixed([7; 32]), journal, s, k.solved(), ProtectedSet::none())
    });
    let mut m = Model {
        layers,
        hosts: vec![],
        edges: HashMap::new(),
        exits: HashSet::new(),
        stale: 0,
        switched: 0,
        copied: 0,
        lost: 0,
    };
    let first = m.replay(Vec::new(), false);
    let w = Window { host: 0, shown: first.view, selected: 0, queue: vec![], refused: None, lose: false };
    m.hosts.push(first);
    let mut frontier = vec![(w.clone(), vec![])];
    let mut visited = HashSet::from([w]);
    let mut edges = 0;
    for depth in 1..=6 {
        let mut next = Vec::new();
        for (w, path) in frontier {
            for a in ACTIONS {
                let mut u = w.clone();
                edges += 1;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if m.step(&mut u, a) {
                        return;
                    }
                    if let Some(held) = w.refused {
                        if !matches!(a, Copy | Take) {
                            assert_eq!(u.refused, Some(held));
                        }
                    }
                    if visited.insert(u.clone()) {
                        m.escape(u.clone());
                        if depth < 6 {
                            let mut path = path.clone();
                            path.push(a);
                            next.push((u, path));
                        }
                    }
                }));
                assert!(result.is_ok(), "shortest prefix {path:?} then {a:?}");
            }
        }
        frontier = next;
        eprintln!("depth {depth}, {} states, {edges} edges, {} exits", visited.len(), m.exits.len());
    }
    assert!(m.stale > 0 && m.lost > 0 && m.switched > 0 && m.copied > 0);
}
