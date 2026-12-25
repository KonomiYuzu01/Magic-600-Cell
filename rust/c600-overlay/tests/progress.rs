//! Bounded recovery experiment. The reference follows the events, including
//! crashes. The implementation below sees only the journal, local receipt,
//! present file and live store. Both journals have the same display name.
mod common;

use std::collections::HashMap;
use std::time::Instant;

use c600_command::customisation::{Operation, Run};
use c600_command::keys::default_specs;
use c600_digest::sha256_hex;
use c600_overlay::{plan, Overlay, Product};

const DEPTH: usize = 4;
const EMPTY: u16 = 1;
const BOUND: u16 = 2;
const OTHER: u16 = 3;

// A small, injective name for the exact bytes: (previous, settings). In
// particular a save after undo can reproduce a former version byte for byte.
fn save(previous: u16, settings: u16) -> u16 {
    previous * 4 + settings
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
struct Step {
    from: u16,
    to: u16,
    selects: bool,
    back: bool,
    action: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
struct Journal {
    incarnation: u8,
    redo: bool,
    steps: [Step; DEPTH + 1],
    order: u8,
}

impl Journal {
    fn last(self) -> Option<Step> {
        self.order.checked_sub(1).map(|n| self.steps[n as usize])
    }

    fn append(&mut self, step: Step) {
        self.steps[self.order as usize] = step;
        self.order += 1;
    }
}

type Token = (u8, u8); // folder incarnation and directional journal order
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Disk {
    journals: [Journal; 2],
    shown: [Option<Token>; 2],
    file: u16,
}

impl Disk {
    fn initial() -> Self {
        Self {
            journals: [1, 2].map(|incarnation| Journal { incarnation, ..Journal::default() }),
            shown: [None; 2],
            file: EMPTY,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
struct Store {
    safe: bool,
    unread: bool,
    tool: bool,
    applied: bool,
    preview: Option<(u16, u8, bool)>,
    delivered: Option<(u8, u8)>,
    delayed: Option<(u8, u8)>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Seen {
    disk: Disk,
    stores: [Store; 2],
}

impl Seen {
    fn reopen(disk: Disk) -> Self {
        let store = Store { tool: true, applied: disk.file % 4 == BOUND, ..Store::default() };
        Self { disk, stores: [store; 2] }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Op {
    Change,
    Mixed,
    Layout,
    Undo,
    Redo,
    Save,
    FileUndo,
    PreviewRetry,
    ApplyRetry,
    Show,
    Confirm,
    Delayed,
    ToggleTool,
    Safe,
    Copy,
    Unread,
    Served,
    New,
    Restore(u16),
    Restart,
}

use Op::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Cut {
    JournalDurable,
    Temp,
    Synced,
    Renamed,
    DirectorySynced,
    Live,
    SyncError,
}
use Cut::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Status {
    Unknown,
    InUse,
    Pending,
    Other,
    Incomplete,
    NoneYet,
}
use Status::*;

type Answer = (Status, Option<Token>);

fn decision(s: Seen, i: usize) -> Answer {
    let j = s.disk.journals[i];
    let a = s.stores[i];
    if a.safe || a.unread {
        return (Unknown, None);
    }
    let steps = &j.steps[..j.order as usize];
    let now = s.disk.file % 4;
    let status = |step: &Step| match now {
        n if n == step.to && ((n == BOUND) != a.applied || (n == BOUND && !a.tool)) => Incomplete,
        n if n == step.to => InUse,
        n if n == step.from => Pending,
        _ => Other,
    };
    let settings = steps.iter().rev().find(|x| x.from != x.to).map_or(NoneYet, status);
    let owed = steps.iter().rposition(|x| x.selects).and_then(|k| {
        let event = (j.incarnation, k as u8 + 1);
        let eligible = steps[k].from == steps[k].to || status(&steps[k]) == InUse;
        (eligible && Some(event) != s.disk.shown[i]).then_some(event)
    });
    (settings, owed)
}

// The oracle accumulates endpoints and outstanding requests directly as
// events arrive, independently of backward journal lookup and receipt reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Facts {
    settings: Option<(u16, u16)>,
    selection: Option<(u8, Option<u16>)>,
    confirmed: bool,
}

impl Facts {
    fn answer(self, state: Seen, i: usize) -> Answer {
        let a = state.stores[i];
        if a.unread || a.safe {
            return (Unknown, None);
        }
        let now = state.disk.file % 4;
        let fits = if now == BOUND { a.tool && a.applied } else { !a.applied };
        let in_file = match self.settings {
            None => NoneYet,
            Some((_, to)) if to == now => {
                if fits {
                    InUse
                } else {
                    Incomplete
                }
            }
            Some((from, _)) if from == now => Pending,
            _ => Other,
        };
        let owed = self.selection.filter(|(_, to)| !self.confirmed && to.is_none_or(|t| t == now && fits));
        (in_file, owed.map(|(order, _)| (state.disk.journals[i].incarnation, order)))
    }
}

fn successors(before: Seen, i: usize, op: Op, mut visit: impl FnMut(Seen, Cut)) {
    let mut state = before;
    let mut emit = |s: Seen, cut| {
        visit(if matches!(cut, Live | SyncError) { s } else { Seen::reopen(s.disk) }, cut);
    };
    let (status, owed) = decision(before, i);
    let disk = &mut state.disk;
    let store = &mut state.stores[i];
    let j = disk.journals[i];
    let old = disk.file;
    let now = old % 4;
    match op {
        Restart => return emit(Seen::reopen(*disk), Live),
        Safe => store.safe = !store.safe,
        Unread => store.unread = !store.unread,
        ToggleTool => store.tool = !store.tool,
        Served => {
            if j.redo && !matches!(status, InUse | NoneYet) {
                return;
            }
            disk.journals[i].redo = false;
        }
        Copy => {
            let incarnation = disk.journals.iter().map(|j| j.incarnation).max().unwrap() + 1;
            disk.journals[i] = Journal { incarnation, ..disk.journals[1 - i] };
            disk.shown[i] = disk.shown[1 - i]; // even a whole-folder copy is foreign
            *store = Seen::reopen(*disk).stores[i];
        }
        Restore(bytes) => {
            disk.file = bytes;
            return emit(Seen::reopen(*disk), Live);
        }
        _ if store.safe => return,
        Show => {
            if owed.is_none() || owed == store.delivered {
                return;
            }
            store.delayed = store.delivered;
            store.delivered = owed;
        }
        Confirm | Delayed => {
            let token = if op == Confirm { store.delivered } else { store.delayed };
            if token.is_none() || token != owed {
                return;
            }
            emit(state, Temp);
            emit(state, Synced);
            state.disk.shown[i] = token;
            emit(state, Renamed);
            emit(state, DirectorySynced);
            emit(state, SyncError);
            return emit(state, Live);
        }
        Save | FileUndo | ApplyRetry | PreviewRetry | New | Change | Layout | Mixed | Undo | Redo => {
            let target = match op {
                Save if now == OTHER => old,
                Save => save(old, OTHER),
                FileUndo if old > OTHER => old / 4,
                FileUndo => return,
                PreviewRetry | ApplyRetry => {
                    let steps = &j.steps[..j.order as usize];
                    let Some(step) = steps.iter().rev().find(|s| s.from != s.to) else { return };
                    if !matches!(status, Pending | Incomplete) || step.to == BOUND && !store.tool {
                        return;
                    }
                    let base = Some((old, j.order, store.tool));
                    if op == PreviewRetry {
                        store.preview = base;
                        return emit(state, Live);
                    }
                    if store.preview.take() != base {
                        return;
                    }
                    if now == step.to {
                        old
                    } else {
                        save(old, step.to)
                    }
                }
                _ if store.unread => return,
                _ => {
                    let step = match op {
                        Undo | Redo => {
                            let Some(s) = j.last() else { return };
                            if s.back != (op == Redo)
                                || s.back && !j.redo
                                || (s.from != now && s.to != now && s.from != s.to)
                            {
                                return;
                            }
                            Step { from: s.to, to: s.from, back: !s.back, ..s }
                        }
                        _ => Step {
                            from: now,
                            to: match op {
                                Layout => now,
                                New if now != OTHER => OTHER,
                                New => EMPTY,
                                _ if now == BOUND => EMPTY,
                                _ => BOUND,
                            },
                            selects: matches!(op, Layout | Mixed),
                            back: false,
                            action: j.order + 1,
                        },
                    };
                    if step.to == BOUND && !store.tool && op != Layout {
                        return;
                    }
                    if step.from == step.to
                        && j.redo
                        && !matches!(status, InUse | NoneYet)
                        && !matches!(op, Undo | Redo)
                    {
                        return;
                    }
                    disk.journals[i].redo = step.back;
                    disk.journals[i].append(step);
                    emit(state, JournalDurable);
                    if step.to == now || step.from == step.to {
                        old
                    } else {
                        save(old, step.to)
                    }
                }
            };
            if target != old {
                emit(state, Temp);
                emit(state, Synced);
                state.disk.file = target;
                emit(state, Renamed);
                emit(state, DirectorySynced);
            }
            state.stores[i].applied = target % 4 == BOUND && state.stores[i].tool;
            if target != old {
                emit(state, SyncError);
            }
            return emit(state, Live);
        }
    };
    emit(state, Live)
}

fn advance(mut facts: [Facts; 2], s: Seen, i: usize, op: Op, cut: Cut) -> [Facts; 2] {
    match op {
        Copy => facts[i] = Facts { confirmed: false, ..facts[1 - i] },
        Confirm | Delayed if !matches!(cut, Temp | Synced) => facts[i].confirmed = true,
        Change | Mixed | New | Layout | Undo | Redo => {
            let j = s.disk.journals[i];
            let step = j.last().unwrap();
            let mixed = step.from != step.to;
            if mixed {
                facts[i].settings = Some((step.from, step.to));
            }
            if step.selects {
                facts[i].selection = Some((j.order, mixed.then_some(step.to)));
                facts[i].confirmed = false;
            }
        }
        _ => {}
    }
    facts
}

fn live(s: Seen, i: usize, op: Op) -> Option<Seen> {
    let mut out = None;
    successors(s, i, op, |next, cut| {
        if cut == Live {
            out = Some(next)
        }
    });
    out
}

#[test]
fn bounded_histories() {
    let start = Instant::now();
    let initial = Seen::reopen(Disk::initial());
    let mut seen = HashMap::from([(initial, [Facts::default(); 2])]);
    let mut frontier = vec![initial];
    let mut edges = 0;
    for depth in 1..=DEPTH {
        let mut next = vec![];
        for s in frontier {
            let facts = seen[&s];
            for i in 0..2 {
                for op in [
                    Change,
                    Mixed,
                    Layout,
                    New,
                    Undo,
                    Redo,
                    Save,
                    FileUndo,
                    PreviewRetry,
                    ApplyRetry,
                    Show,
                    Confirm,
                    Delayed,
                    ToggleTool,
                    Safe,
                    Unread,
                    Served,
                    Copy,
                    Restore(EMPTY),
                    Restore(save(EMPTY, BOUND)),
                    Restart,
                ] {
                    successors(s, i, op, |image, cut| {
                        edges += 1;
                        let required = advance(facts, image, i, op, cut);
                        for (k, fact) in required.iter().enumerate() {
                            assert_eq!(decision(image, k), fact.answer(image, k), "{s:?} {i} {op:?}/{cut:?}");
                        }
                        if !matches!(op, Change | New | Mixed | Undo | Redo | ApplyRetry | Save | FileUndo | Restore(_))
                        {
                            assert_eq!(s.disk.file, image.disk.file);
                        }
                        assert_eq!(s.disk.journals[1 - i], image.disk.journals[1 - i]);
                        assert_eq!(s.disk.shown[1 - i], image.disk.shown[1 - i]);
                        if !matches!(op, Copy | Change | New | Mixed | Layout | Undo | Redo) {
                            assert_eq!(s.disk.journals[i].steps, image.disk.journals[i].steps);
                            if s.disk.journals[i].redo && !matches!(decision(s, i).0, InUse | NoneYet) {
                                assert!(image.disk.journals[i].redo);
                            }
                        }
                        // All original journal events survive, including explicit
                        // supersession. Only that session's own preview and
                        // press can replace an unresolved settings step.
                        if op != Copy {
                            let n = s.disk.journals[i].order as usize;
                            assert_eq!(&s.disk.journals[i].steps[..n], &image.disk.journals[i].steps[..n]);
                        }
                        if op == Show {
                            assert_eq!(image.stores[i].delivered, facts[i].answer(s, i).1);
                        }
                        if let Some(prior) = seen.insert(image, required) {
                            assert_eq!(prior, required, "{s:?} {i} {op:?}/{cut:?}");
                        } else if depth < DEPTH {
                            next.push(image);
                        }
                    });
                }
            }
        }
        frontier = next;
    }
    for &s in seen.keys() {
        for i in 0..2 {
            if matches!(decision(s, i).0, Pending | Other | Incomplete) {
                // A new, previewed settings change from now is always
                // available, even if a missing tool makes retry impossible.
                let retry = live(s, i, PreviewRetry).and_then(|p| live(p, i, ApplyRetry));
                let out = retry.or_else(|| live(s, i, New)).unwrap();
                assert_eq!(decision(out, i).0, InUse, "{s:?}");
            }
        }
    }
    eprintln!("depth {DEPTH}, {edges} transitions, {} observations, {:?}", seen.len(), start.elapsed());
}

fn image(path: &[(usize, Op, Cut)]) -> Seen {
    let mut state = Seen::reopen(Disk::initial());
    for &(i, op, at) in path {
        let mut found = None;
        successors(state, i, op, |s, cut| {
            if cut == at {
                found = Some(s)
            }
        });
        state = found.unwrap();
    }
    state
}

#[test]
fn repeated_layout_and_stale_preview() {
    let s = image(&[
        (0, Layout, Live),
        (0, Show, Live),
        (0, Undo, Live),
        (0, Redo, Live),
        (0, Show, Live),
        (1, Layout, Live),
        (1, Show, Live),
        (1, Confirm, Live),
    ]);
    assert_eq!(decision(s, 0).1, Some((1, 3)));
    assert_eq!(decision(s, 1).1, None);
    successors(s, 0, Delayed, |_, _| panic!("old learn token confirmed redo"));
    let s = image(&[(0, Change, JournalDurable), (0, PreviewRetry, Live), (1, Save, Live)]);
    successors(s, 0, ApplyRetry, |_, _| panic!("overwrote B's settings"));
    assert!(!s.stores[0].applied);
}

#[test]
fn exact_versions_and_an_unconfirmed_mixed_selection() {
    // A valid compact v1 source. The saved file of a former binding and
    // the next mixed change have *identical* previous links after file undo.
    let bytes = br#"{"format":"magic600-overlay","version":1}"#;
    let original = Overlay::parse(bytes).unwrap();
    let previous = sha256_hex(bytes);
    let mut product = Product::parse(common::PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs(), default_specs()];
    product.commands.insert("tool.mine.studio".into(), "view".into());
    let run = Run {
        module: "mine".into(),
        entry: "studio".into(),
        closure: "c".repeat(64),
        source: "5".repeat(64),
        policy: None,
    };
    let bind = Operation::Bind { context: "global".into(), chord: "F8".into(), target: "tool.mine.studio".into() };
    let prior = plan(&product, &original, "solve", std::slice::from_ref(&bind), &run).unwrap();
    let ops = [bind, Operation::UseLayout { id: "learn".into() }];
    let mixed = plan(&product, &original, "solve", &ops, &run).unwrap();
    assert_eq!((&*prior.layout, &*mixed.layout), ("solve", "learn"));
    let version = prior.overlay.text_with_previous(Some(&previous));
    assert_eq!(version, mixed.overlay.text_with_previous(Some(&previous)));
    assert_eq!(Overlay::parse_file(version.as_bytes()).unwrap().1, Some(previous));
    eprintln!("compact {}, bound {}", sha256_hex(bytes), sha256_hex(version.as_bytes()));

    let staged = (0, Mixed, Synced);
    let durable = (0, Mixed, Renamed);
    let restore_source = (1, Restore(EMPTY), Live);
    let restore_bound = (1, Restore(save(EMPTY, BOUND)), Live);
    for (left, right) in [
        (vec![staged], vec![durable, restore_source]),
        (vec![staged, restore_bound], vec![durable]),
        (vec![staged, restore_bound, (1, Save, Live)], vec![durable, (1, Save, Live)]),
    ] {
        let a = image(&left);
        let b = image(&right);
        assert_eq!(a, b, "all decision inputs, including the two stores");
        assert_eq!(decision(a, 0), decision(b, 0));
        assert_eq!(decision(a, 0).1, (a.disk.file % 4 == BOUND).then_some((1, 1)));
    }
}
