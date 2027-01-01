//! The session store's jumbling records: stored menu words ([`word::admit_in`], PS1.18 and PS1.21) and the episodes
//! KN5's journal keeps ([`JournalStore`], PS1.40), with a menu word committed whole (`jumble.word.commit`, draft;
//! ADR-D01.12), with them every kind of action of a solve: what is written reads back
//! ([`every_kind_of_action_reads_back_or_is_not_written`]). CT-PS1-11 and CT-PS1-22, headless, with PHS.62 markers. The twist menu is the I_a fixture's
//! (`research/jumbling/fixtures/wj-I_a.json`), as in c600-command's jumbling tests; Windows, display and performance
//! parts are not run here.

mod common;
mod persist_support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::thread;

use c600_command::layer::{gives_its_form, record_kinds, JUMBLE_ON_MODE, MODE};
use c600_command::things::ROW as THINGS_ROW;
use c600_command::{
    code, draft_args, CommandLayer, Completion, CompletionKind, Direction, Error, Fate, HeadlessFrames, PreviewState,
    Provenance, Receipt, RecordValue, RecordWrite, Reopen, Secret, Shell, Stands, Status, Store as _, Table,
    Transaction, TransactionKind, BOX_ROW, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW,
    POLICY_ROW, TWIST_ROW,
};
use c600_jumble::codes::MENU_WORD_NEEDS_JUMBLE_ON;
use c600_jumble::levels::{self, Base};
use c600_jumble::q5::transpose;
use c600_jumble::rotation;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::codes::IDENTITY_MISMATCH;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{ProtectedSet, ProtectionMode};
use c600_session::command_store::{PendingOpen, SessionDisk};
use c600_session::disk::{Disk, Fault, MemDisk};
use c600_session::journal::{self, Tail};
use c600_session::persist::codec::Json;
use c600_session::persist::codes::{IDENTITY, NEEDS_JUMBLE_ON};
use c600_session::persist::record::identity_json;
use c600_session::persist::word::{self, Current, Letter, Store};
use c600_session::JournalStore;
use persist_support::{ji23, outcome, set};

const SECRET: [u8; 32] = [7; 32];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("the exact model loads"))).clone()
}

/// `research/jumbling/fixtures/wj-I_a.json`'s menu record.
fn menu_record() -> &'static Value {
    static RECORD: OnceLock<Value> = OnceLock::new();
    RECORD.get_or_init(|| {
        let path = repository().join("research/jumbling/fixtures/wj-I_a.json");
        let fixture = json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON");
        fixture.get("menu").expect("a menu").clone()
    })
}

/// The I_a menu, the menu KN3's tests pin.
fn pinned() -> Menu {
    Menu::from_record(&ctx(), menu_record()).expect("the pinned I_a menu")
}

/// [`pinned`], read once, for the presses the tests build.
fn menu() -> &'static Menu {
    static MENU: OnceLock<Menu> = OnceLock::new();
    MENU.get_or_init(pinned)
}

/// The I_a menu with its base reversed: the same set in another order, so another jumbling identity block.
fn reversed() -> Menu {
    let mut record = menu_record().clone();
    if let Value::Object(fields) = &mut record {
        if let Some(Value::Array(base)) = fields.get_mut("base") {
            base.reverse();
        }
    }
    Menu::from_record(&ctx(), &record).expect("the reversed I_a menu")
}

/// The direct press of `menu`'s item at a letter's grip.
fn press(menu: &Menu, (grip, item): Letter) -> Binding {
    Binding {
        request: wire::menu_request(&menu.identity, &menu.order, u64::from(item)),
        cap: u32::from(grip),
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
    }
}

/// Item `index` of the I_a menu at cap 0. At cap 0 item 0 is the identity, items 1 to 11 are retained and 12 to 59
/// are jumble items.
fn item(index: u16) -> Binding {
    press(menu(), (0, index))
}

fn recipe(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

// ------------------------------------------------------------------------------------------------- menu words

/// Whether `letter` is a retained item of `menu` (JI.35), which a session computes from its pinned menu: the press
/// resolves and has a retained word. The identity item is retained, with the empty word.
fn retained(ctx: &Context, menu: &Menu, letter: Letter) -> bool {
    rotation::resolve(ctx, Some(menu), &press(menu, letter))
        .is_ok_and(|resolution| rotation::retained_word(ctx, &resolution).is_ok())
}

/// The inverse of each item of `menu`, by index.
fn inverses(ctx: &Context, menu: &Menu) -> BTreeMap<u16, u16> {
    let items = menu.for_cap(ctx, 0).expect("the menu at cap 0");
    let index = |i: usize| u16::try_from(i).expect("an item");
    let inverse = |item: usize| {
        let back = transpose(&items[item].matrix);
        items.iter().position(|other| *other.matrix == back).expect("the menu holds each inverse")
    };
    (0..items.len()).map(|i| (index(i), index(inverse(i)))).collect()
}

/// A menu word of `letters` recorded under `identity`, with the JI23 fixture's start and provenance, and its chunks
/// by stored digest.
fn menu_word(identity: &Json, letters: &[Letter]) -> (Json, BTreeMap<String, Vec<u8>>) {
    let f = ji23();
    let start = f.record.get("payload").and_then(|payload| payload.get("start")).cloned().expect("a start");
    let provenance = f.record.get("provenance").cloned().expect("a provenance");
    word::write(identity, &start, letters, &[], &[], &provenance).expect("a menu word")
}

/// `identity` with the field `key` replaced.
fn identity_with(identity: &Json, key: &str, value: Json) -> Json {
    let mut identity = identity.clone();
    set(&mut identity, key, value);
    identity
}

/// CT-KN1-01 (part: the store keeps a value of another model out of the live session: a stored word under another
/// model, contract or menu order is refused with `KN1:input.identity_mismatch` before a letter is read).
/// CT-LG2-08 (part: a stored menu word that holds a jumble letter is refused with Jumble off with the command layer's
/// `KN5:input.menu_word_needs_jumble_on`, and a word of another identity is refused; not run: the static check, and a
/// program's call).
/// CT-PS1-11 (part: stored menu words, whole for PS1.18's identity block and PS1.21's Jumble-off rule; the journal
/// part is below): a word recorded under the pinned I_a menu replays its literal letters. One recorded under the
/// reversed I_a order, another contract revision or another model is refused as `KN1:input.identity_mismatch` before
/// a letter is read, so its letters are never read under the current menu instead. With Jumble off a word holding a
/// jumble letter is refused with the command layer's `KN5:input.menu_word_needs_jumble_on`, and a retained word
/// replays.
#[test]
fn ct_ps1_11_a_menu_word_is_admitted_only_under_its_identity_block() {
    let ctx = ctx();
    let menu = pinned();
    let identity = identity_json(&ctx.identity(Some(&menu)));
    let inverse = inverses(&ctx, &menu);
    let pin = word::Menu { id: menu.identity.clone(), order: menu.order.clone() };
    let is_retained = |letter: Letter| retained(&ctx, &menu, letter);
    assert!((0..12).all(|item| is_retained((0, item))), "items 0 to 11 are retained at cap 0");
    assert!(!is_retained((0, 12)), "item 12 is a jumble item");
    assert!(is_retained((5, 7)), "an item index keeps its kind at every cap");
    assert_eq!(NEEDS_JUMBLE_ON, MENU_WORD_NEEDS_JUMBLE_ON, "the store refuses with the command layer's code");

    let none = BTreeMap::new();
    let on = Current { identity: &identity, jumble_on: true, retained: &is_retained };
    let off = Current { jumble_on: false, ..on };
    let mixed: [Letter; 3] = [(0, 3), (0, 12), (5, 7)];
    let (written, blobs) = menu_word(&identity, &mixed);
    let store = Store { blobs: &blobs, records: &none, inverse: &inverse, menu: &pin };
    assert_eq!(word::admit_in(&written, &store, &on), Ok(mixed.to_vec()));
    assert_eq!(outcome(word::admit_in(&written, &store, &off)), NEEDS_JUMBLE_ON);
    let kept: [Letter; 3] = [(0, 3), (5, 7), (0, 0)];
    let (written, blobs) = menu_word(&identity, &kept);
    let store = Store { blobs: &blobs, records: &none, inverse: &inverse, menu: &pin };
    assert_eq!(word::admit_in(&written, &store, &off), Ok(kept.to_vec()));

    let others = [
        (identity_json(&ctx.identity(Some(&reversed()))), "the reversed I_a order"),
        (identity_with(&identity, "contract_rev", Json::text("state-contract 2026-11-14 A1-A5")), "another contract"),
        (identity_with(&identity, "model_id", Json::text(&"0".repeat(64))), "another model"),
    ];
    let empty = BTreeMap::new();
    for (other, what) in &others {
        assert_ne!(other, &identity, "{what}");
        let (written, blobs) = menu_word(other, &mixed);
        let store = Store { blobs: &blobs, records: &none, inverse: &inverse, menu: &pin };
        assert_eq!(outcome(word::admit_in(&written, &store, &on)), IDENTITY, "{what}");
        let bare = Store { blobs: &empty, records: &none, inverse: &inverse, menu: &pin };
        assert_eq!(outcome(word::admit_in(&written, &bare, &on)), IDENTITY, "{what}: before a letter is read");
    }
}

// ------------------------------------------------------------------------------------------------- the journal

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

/// A new session at the solved state on an empty memory disk, with the I_a menu pinned (`pin`) or none.
fn create(disk: &MemDisk, pin: bool) -> Fixture {
    // The kernel loads before the menu's context, so tests that start together load the two in parallel.
    let k = common::kernel();
    let store = JournalStore::create(Box::new(disk.clone())).expect("an empty disk takes a session");
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    let mut layer = CommandLayer::new(k.clone(), table, secret, store, "s1", k.solved(), ProtectedSet::none());
    if pin {
        layer.pin_menu(ctx(), pinned()).expect("the I_a menu pins");
    }
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

/// The session `disk` holds, reopened: with `pin`'s menu, read in its context, pinned before the replay
/// (`CommandLayer::open_with_menu`), or with no menu (`CommandLayer::open`).
fn reopen(disk: &MemDisk, pin: Option<(Arc<Context>, Menu)>) -> Result<Fixture, Error> {
    disk.end_holder();
    let store = JournalStore::open(Box::new(disk.clone())).expect("the journal opens");
    let (k, table, secret) = (common::kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET));
    let layer = match pin {
        Some((context, menu)) => CommandLayer::open_with_menu(k, table, secret, store, context, menu),
        None => CommandLayer::open(k, table, secret, store),
    }?;
    Ok(Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() })
}

/// `reopen` under the I_a menu.
fn reopen_pinned(disk: &MemDisk) -> Fixture {
    reopen(disk, Some((ctx(), pinned()))).expect("the session reopens")
}

impl Fixture {
    /// A row's press naming the current revision, prepared with its token and sent.
    fn crossing(&mut self, row: &str, mut args: BTreeMap<String, Value>) -> Receipt {
        args.insert("revision".to_owned(), self.layer.revision().to_json());
        let press = self.shell.prepare(&self.layer, row, Value::Object(args)).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    fn enter(&mut self) -> Receipt {
        self.crossing(JUMBLE_ON_ROW, BTreeMap::new())
    }

    fn exit(&mut self) -> Receipt {
        self.crossing(JUMBLE_OFF_ROW, BTreeMap::new())
    }

    /// `jumble.twist.menu` for `binding`: with Jumble on, a pose move.
    fn menu_twist(&mut self, binding: &Binding) -> Receipt {
        let Value::Object(mut letter) = binding.to_json() else { panic!("a binding is an object") };
        let cap = letter.remove("cap").expect("a binding has a cap");
        let args = BTreeMap::from([("cap".to_owned(), cap), ("letter".to_owned(), Value::Object(letter))]);
        self.crossing(JUMBLE_TWIST_ROW, args)
    }

    /// `jumble.word.commit` for `letters` in order (draft; ADR-D01.12), after a frame showed the word's preview: it
    /// names that preview, the session's protected orbits and the final poses the letters reach from the head. A commit
    /// that failed leaves its preview shown, so the same word sent again names the same one.
    fn word(&mut self, letters: &[Binding]) -> Receipt {
        let ctx = ctx();
        let head = self.layer.jumbled().expect("Jumble is on");
        let resolve = |letter: &Binding| rotation::resolve(&ctx, Some(menu()), letter).expect("a menu letter").twist;
        let twists: Vec<_> = letters.iter().map(resolve).collect();
        let derived = levels::derive(&ctx, Base::Derived(head), head.identity(), &twists, ProtectionMode::Net, &[]);
        let post = match derived {
            Ok(Ok(levels::Derivation::Derived(derived))) => derived.digest(&ctx),
            _ => panic!("the word does not derive from the head"),
        };
        let pressed = letters.iter().map(|binding| {
            let Value::Object(mut letter) = binding.to_json() else { panic!("a binding is an object") };
            let cap = letter.remove("cap").expect("a binding has a cap");
            json::object([("cap", cap), ("letter", Value::Object(letter))])
        });
        let letters = Value::Array(pressed.collect());
        let shown = self.layer.word_preview().filter(|word| word.state == PreviewState::Presented && word.post == post);
        let preview = shown.map(|word| word.id).unwrap_or_else(|| {
            let draft = json::object([("draft", json::object([("letters", letters.clone())]))]);
            let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft).unwrap();
            let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
            assert_eq!(self.layer.run_jobs(), 1);
            self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
            id
        });
        let orbits = self.layer.protected().orbits().iter().map(|&orbit| Value::Int(orbit as i64)).collect();
        let args = BTreeMap::from([
            ("letters".to_owned(), letters),
            ("preview".to_owned(), Value::Int(preview as i64)),
            ("post".to_owned(), text(&post)),
            ("orbits".to_owned(), Value::Array(orbits)),
        ]);
        self.crossing(JUMBLE_WORD_ROW, args)
    }

    /// `twist.apply` for `binding`: with Jumble off, a retained commit.
    fn twist(&mut self, binding: &Binding) -> Receipt {
        let Value::Object(mut rotation) = binding.to_json() else { panic!("a binding is an object") };
        let cap = rotation.remove("cap").expect("a binding has a cap");
        let args = json::object([("cap", cap), ("rotation", Value::Object(rotation))]);
        let press = self.shell.prepare(&self.layer, TWIST_ROW, args).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    /// Previews `recipe`, presents the preview and commits it.
    fn commit(&mut self, recipe: &Value) -> Receipt {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let args = json::object([("preview", Value::Int(id as i64))]);
        let press = self.shell.prepare(&self.layer, "operation.execute", args).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    /// The undo or redo of the action on top of its stack.
    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.shell.invoke(&mut self.layer, row, json::object([("hint", hint.to_json())])).unwrap()
    }

    fn set_policy(&mut self, policy: &str) -> Receipt {
        self.shell
            .invoke(
                &mut self.layer,
                POLICY_ROW,
                json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]),
            )
            .unwrap()
    }
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
}

/// What a reopen must restore, the epoch aside: the revision, the retained state, the protected set, the undo and
/// redo targets and, with Jumble on, the poses.
fn kept(layer: &CommandLayer<JournalStore>) -> String {
    let mut revision = layer.revision().clone();
    revision.epoch = 0;
    let poses = layer.jumbled().map(|derived| derived.digest(&ctx()));
    format!(
        "{revision:?} {} {:?} {:?} {:?} {poses:?}",
        layer.snapshot().digest(),
        layer.protected().orbits(),
        layer.undo_hint(Direction::Undo),
        layer.undo_hint(Direction::Redo)
    )
}

/// Where a layer stands: its mode, head, state revision and state digest, and whether it holds an episode.
fn position(layer: &CommandLayer<JournalStore>) -> (&'static str, String, u64, String, bool) {
    let r = layer.revision();
    (r.mode, r.head.clone(), r.state, r.digest.clone(), layer.jumbled().is_some())
}

/// The records of a journal whose frames are all whole.
fn records(bytes: &[u8]) -> Vec<Value> {
    let scan = journal::scan(bytes);
    assert_eq!(scan.tail, Tail::Clean, "a journal of whole frames");
    scan.payloads.iter().map(|payload| json::parse(payload).expect("a record is JSON")).collect()
}

/// `records` framed again, each as its canonical bytes.
fn framed(records: &[Value]) -> Vec<u8> {
    records.iter().flat_map(|record| journal::frame(record.canonical().as_bytes())).collect()
}

/// The kind of an action record's transaction; `None` for the session and epoch records.
fn kind(record: &Value) -> Option<&str> {
    record.get("transaction")?.get("kind")?.as_str()
}

/// The field at `path` in `value`.
fn field<'a>(value: &'a mut Value, path: &[&str]) -> &'a mut Value {
    path.iter().fold(value, |value, key| match value {
        Value::Object(fields) => fields.get_mut(*key).unwrap_or_else(|| panic!("no field {key}")),
        other => panic!("{key} of {other:?}"),
    })
}

/// CT-KN1-01 (part: a context of another model does not open the session and writes nothing, and a crossing record
/// edited to another model is not replayed while the journal is kept).
/// CT-PS1-11 (part: the session journal, whole for the replay of a journaled episode): a crossing journaled under the
/// I_a menu replays only under that menu. Reopened with no menu, or with the I_a items in reversed order (the same
/// set, another identity block), the layer stops in read-only recovery at the revision before the crossing with
/// Jumble off, and the journal keeps the episode, which a later reopen under its own menu restores. A context of
/// another model does not open the session (`KN1:input.identity_mismatch`) and writes nothing; a crossing record
/// edited to another contract revision or another model is not replayed. With Jumble off a jumble item is refused
/// (`KN5:input.menu_word_needs_jumble_on`) and writes nothing.
#[test]
fn ct_ps1_11_a_journaled_episode_replays_only_under_its_menu_model_and_contract() {
    let disk = MemDisk::new();
    let mut f = create(&disk, true);
    let writes = disk.writes();
    let receipt = f.twist(&item(12));
    assert_eq!(receipt.status.code(), Some(MENU_WORD_NEEDS_JUMBLE_ON), "{:?}", receipt.status);
    assert_eq!(disk.writes(), writes, "a refused jumble item writes nothing");
    assert!(committed(&f.commit(&recipe(&[2]))));
    let off = position(&f.layer);
    assert_eq!((off.0, off.4), (MODE, false));
    assert!(committed(&f.enter()));
    assert!(committed(&f.menu_twist(&item(12))));
    let on = kept(&f.layer);
    assert!(f.layer.jumbled().is_some());
    drop(f);
    let journal = disk.durable("journal").expect("a journal");
    let kinds: Vec<_> = records(&journal).iter().filter_map(kind).map(str::to_owned).collect();
    assert_eq!(kinds, ["commit", "crossing", "jumble_move"]);

    let g = reopen_pinned(&disk);
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!(kept(&g.layer), on);
    drop(g);
    for (menu, what) in [(None, "no menu"), (Some(reversed()), "the reversed I_a order")] {
        let before = disk.durable("journal").expect("a journal");
        let h = reopen(&disk, menu.map(|menu| (ctx(), menu))).expect("the session reopens");
        assert_eq!(h.layer.recovery().map(|error| error.code), Some(code::READ_ONLY_RECOVERY), "{what}");
        assert_eq!(position(&h.layer), off, "{what}");
        drop(h);
        let after = disk.durable("journal").expect("a journal");
        assert!(after.starts_with(&before), "{what}: the journal is only appended to");
    }
    let g = reopen_pinned(&disk);
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!(kept(&g.layer), on, "the episode survives the reopens that could not replay it");
    drop(g);

    let mut other = Context::load(&repository().join("assets")).expect("the exact model loads");
    other.model.model_id = "0".repeat(64);
    let before = disk.durable("journal");
    match reopen(&disk, Some((Arc::new(other), pinned()))) {
        Err(error) => assert_eq!(error.code, IDENTITY_MISMATCH),
        Ok(_) => panic!("a context of another model opened the session"),
    }
    assert_eq!(disk.durable("journal"), before, "a refused open writes nothing");

    let held = records(&journal);
    assert_eq!(framed(&held), journal, "the records frame again to the journal's bytes");
    let crossing = held.iter().position(|record| kind(record) == Some("crossing")).expect("a crossing");
    for (key, value, what) in [
        ("contract_rev", text("state-contract 2026-11-14 A1-A5"), "another contract revision"),
        ("model_id", text(&"0".repeat(64)), "another model"),
    ] {
        let mut edited = held.clone();
        let entry = field(&mut edited[crossing], &["transaction", "crossing", "identity", key]);
        assert_ne!(*entry, value, "{what}");
        *entry = value;
        disk.overwrite("journal", &framed(&edited));
        let h = reopen_pinned(&disk);
        assert_eq!(h.layer.recovery().map(|error| error.code), Some(code::READ_ONLY_RECOVERY), "{what}");
        assert_eq!(position(&h.layer), off, "{what}");
    }
}

/// CT-PS1-22 (part: the never-on session, whole for its journal): a session that never turns Jumble on keeps no
/// jumbling section. The same retained actions journal the same bytes with the I_a menu pinned as with none; no
/// record is a crossing, a pose move or an exit, and none carries a crossing record; a retained menu press journals a
/// retained commit; and the journal reopens with no menu, so nothing in it needs jumbling support (KN4.5).
#[test]
fn ct_ps1_22_a_never_on_session_journals_no_jumbling_section() {
    let (with_menu, without) = (MemDisk::new(), MemDisk::new());
    let mut a = create(&with_menu, true);
    let mut b = create(&without, false);
    for f in [&mut a, &mut b] {
        assert!(committed(&f.commit(&recipe(&[2]))));
        assert!(committed(&f.commit(&recipe(&[1, -2]))));
        assert!(committed(&f.step(Direction::Undo)));
        assert!(committed(&f.step(Direction::Redo)));
        assert!(completed(&f.set_policy("strict")));
    }
    let journal = with_menu.durable("journal").expect("a journal");
    assert_eq!(Some(&journal), without.durable("journal").as_ref(), "a pinned menu adds no byte");

    assert!(committed(&a.twist(&item(6))));
    let held = records(&with_menu.durable("journal").expect("a journal"));
    for record in &held {
        assert!(!matches!(kind(record), Some("crossing" | "jumble_move" | "exit")), "{}", record.canonical());
        assert!(record.get("transaction").and_then(|t| t.get("crossing")).is_none(), "{}", record.canonical());
    }
    assert_eq!(held.last().and_then(kind), Some("commit"), "a retained menu press is a retained commit");
    let before = kept(&a.layer);
    drop(a);
    let g = reopen(&with_menu, None).expect("the session reopens");
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!(kept(&g.layer), before);
}

/// `jumble.word.commit` through the journal store (draft; ADR-D01.12, revision 6; ADR-D02's finding D02-01): the menu
/// word the solver picked is one appended record, of kind `jumble_word`, whose `rotations` are its letters' rotation
/// records in order, and it reaches the poses its letters reach as separate menu twists. A reopen under the I_a menu
/// replays it; after the reopen one undo takes the whole word back and one redo applies it again, and a second reopen
/// restores that.
#[test]
fn a_menu_word_journals_as_one_record_and_replays_on_reopen() {
    let letters = [item(12), item(30), item(45)];
    let poses = |layer: &CommandLayer<JournalStore>| layer.jumbled().map(|derived| derived.digest(&ctx()));
    let apart = MemDisk::new();
    let mut a = create(&apart, true);
    assert!(committed(&a.enter()));
    for letter in &letters {
        assert!(committed(&a.menu_twist(letter)));
    }
    let separate = poses(&a.layer);
    drop(a);

    let disk = MemDisk::new();
    let mut f = create(&disk, true);
    assert!(committed(&f.enter()));
    let start = poses(&f.layer);
    assert_ne!(start, separate);
    let writes = disk.writes();
    let receipt = f.word(&letters);
    assert!(committed(&receipt), "{:?}", receipt.status);
    assert_eq!(disk.writes() - writes, 3, "one append and its sync, then the note");
    assert_eq!(poses(&f.layer), separate, "the word reaches the poses its letters reach one by one");
    let on = kept(&f.layer);
    drop(f);
    let held = records(&disk.durable("journal").expect("a journal"));
    assert_eq!(held.iter().filter_map(kind).collect::<Vec<_>>(), ["crossing", "jumble_word"]);
    let stored = held.last().and_then(|record| record.get("transaction")).expect("the word's transaction");
    let resolve = |letter: &Binding| rotation::resolve(&ctx(), Some(menu()), letter).expect("a menu letter").to_json();
    assert_eq!(stored.get("rotations"), Some(&Value::Array(letters.iter().map(resolve).collect())));
    assert_eq!(stored.get("rotation"), None);

    let mut g = reopen_pinned(&disk);
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!(kept(&g.layer), on);
    assert!(committed(&g.step(Direction::Undo)));
    assert_eq!(poses(&g.layer), start, "one undo takes the whole word back");
    assert!(committed(&g.step(Direction::Redo)));
    assert_eq!(poses(&g.layer), separate, "one redo applies it again");
    let again = kept(&g.layer);
    drop(g);
    let h = reopen_pinned(&disk);
    assert!(h.layer.recovery().is_none(), "{:?}", h.layer.recovery());
    assert_eq!(kept(&h.layer), again);
}

/// What a solve writes reads back, or it is not written (KN5.23). Must never happen: an action that the journal does not
/// read, which ends the solve before it and takes every later turn with it. First one press at least of each kind of action
/// that the layer has; then each kind once more with every kind of record of every row that writes one, with a value and
/// taken away, in each history. What the store takes, the journal gives back as the same action after a reopen, and what the
/// journal would not read writes nothing.
#[test]
fn every_kind_of_action_reads_back_or_is_not_written() {
    struct Any;
    impl Provenance for Any {
        fn check(&self, _: &[u8]) -> Result<(), Error> {
            Ok(())
        }
        fn admit(&self, _: &[u8]) -> Result<(), Error> {
            Ok(())
        }
    }
    let args = |args: &str| json::parse(args.as_bytes()).unwrap();
    let disk = MemDisk::new();
    let mut f = create(&disk, true);
    f.layer.set_provenance(Box::new(Any));
    for (row, press) in [
        (POLICY_ROW, r#"{"confirm": true, "policy": "strict"}"#),
        (POLICY_ROW, r#"{"confirm": true, "policy": "net"}"#),
        ("protection.orbit.set", r#"{"orbits": [12]}"#),
        ("protection.orbit.set", r#"{"confirm": true, "orbits": []}"#),
        ("workspace.set", r#"{"payload": 1, "provenance": "own", "record": "mine"}"#),
        ("solve.goal.begin", r#"{"done": "", "name": "the first ring"}"#),
    ] {
        let receipt = f.shell.invoke(&mut f.layer, row, args(press)).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{row}: {:?}", receipt.status);
    }
    for direction in [Direction::Undo, Direction::Redo] {
        let hint = f.layer.desk_hint(direction).expect("a step of the desk").to_json();
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        let receipt = f.shell.invoke(&mut f.layer, row, json::object([("hint", hint)])).unwrap();
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
    }
    assert!(committed(&f.commit(&recipe(&[2]))));
    let step = f.layer.position().order;
    assert!(committed(&f.twist(&item(6))));
    for direction in [Direction::Undo, Direction::Redo] {
        assert!(committed(&f.step(direction)));
    }
    let open = args(&format!(r#"{{"at": {step}, "name": "another way"}}"#));
    let receipt = f.shell.invoke(&mut f.layer, "session.branch.open", open).unwrap();
    assert!(committed(&receipt), "{:?}", receipt.status);
    assert!(committed(&f.enter()) && committed(&f.menu_twist(&item(6))) && committed(&f.exit()));
    assert!(committed(&f.enter()) && committed(&f.word(&[item(12), item(30)])));

    let wrote = |f: &Fixture| f.layer.store().history_reader().history().unwrap().transactions;
    let (stood, live) = (kept(&f.layer), wrote(&f));
    let has: BTreeSet<&str> = live.iter().map(|action| action.kind.name()).collect();
    assert_eq!(has, TransactionKind::ALL.into_iter().map(TransactionKind::name).collect());
    drop(f);
    let f = reopen_pinned(&disk);
    assert_eq!(f.layer.recovery(), None);
    assert_eq!(kept(&f.layer), stood);
    assert!(wrote(&f) == live, "an action reads back as another one");
    drop(f);

    let table = Table::h08().with_drafts();
    // No table has the row by which a practice copy gets the things of its solve.
    let rows = || table.rows().map(|row| row.id.as_str()).chain([THINGS_ROW]);
    let writers: Vec<(&str, &str)> = record_kinds()
        .flat_map(|kind| rows().filter(move |row| gives_its_form(row, kind)).map(move |row| (row, kind)))
        .collect();
    let written: BTreeSet<&str> = writers.iter().map(|(_, kind)| *kind).collect();
    assert_eq!(written, record_kinds().collect(), "a kind of records that no row writes");

    disk.end_holder();
    let mut store = JournalStore::open(Box::new(disk.clone())).unwrap();
    let (mut all, mut away) = (live.clone(), BTreeSet::new());
    for kind in TransactionKind::ALL {
        let of = live.iter().rfind(|action| action.kind == kind).unwrap();
        for &(row, record) in &writers {
            let name = if record.ends_with(['/', '.']) { format!("{record}x") } else { record.to_owned() };
            let value = Some(RecordValue { payload: args(r#"{"n": 1}"#), provenance: "own".into() });
            for (value, alone) in [(value.clone(), false), (None, false), (value, true), (None, true)] {
                let taken = value.is_none();
                let write = RecordWrite { name: name.clone(), value };
                let (one, many) = if alone { (Some(write), Vec::new()) } else { (None, vec![write]) };
                for (row, history) in [&*of.row, row]
                    .into_iter()
                    .flat_map(|row| [None, Some(Stands::Desk), Some(Stands::Nowhere)].map(|h| (row, h)))
                {
                    let order = all.len() as u64 + 1;
                    let (event, row) = (format!("more-{order}"), row.to_owned());
                    let action = Transaction {
                        event,
                        order,
                        row,
                        record: one.clone(),
                        records: many.clone(),
                        history,
                        ..of.clone()
                    };
                    let before = disk.durable("journal").map(|bytes| bytes.len());
                    match store.transact(&action) {
                        Fate::Durable => {
                            if kind == TransactionKind::Workspace && taken {
                                away.insert((action.row.clone(), record));
                            }
                            all.push(action);
                        }
                        Fate::RolledBack(why) => {
                            assert!(
                                taken || kind != TransactionKind::Workspace || alone,
                                "{} {name}: {why:?}",
                                action.row
                            );
                            assert_eq!(disk.durable("journal").map(|bytes| bytes.len()), before, "{}", action.row);
                        }
                        Fate::Unknown => panic!("an unknown fate without a fault"),
                    }
                }
            }
        }
    }
    drop(store);
    disk.end_holder();
    let read = JournalStore::open(Box::new(disk.clone())).unwrap().history().unwrap();
    assert_eq!(read.damaged, None, "the journal holds {} of {} actions", read.transactions.len(), all.len());
    assert!(read.transactions == all, "an action reads back as another one");
    // The rows that take a record away. Another one is refused at its first press, until the reader knows it.
    assert_eq!(away, BTreeSet::from([(BOX_ROW.to_owned(), "box/")]));
}

/// How an append fails, and what the power loss after it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    /// The append fails and is cut back: rolled back.
    Error,
    /// The append writes `n` bytes, fails and is cut back: rolled back.
    Partial(usize),
    /// Nothing is written and the cut back fails: unknown, and absent after the power loss.
    Absent,
    /// The append and its sync take effect, the sync reports an error and the cut back fails: unknown, and present.
    Written,
    /// The append takes effect, its sync and the cut back fail, and the power loss keeps `n` bytes of the frame:
    /// unknown, and present only if the whole frame reached the disk.
    Torn(usize),
}

impl Cut {
    fn inject(self, disk: &MemDisk) {
        let next = disk.writes();
        match self {
            Cut::Error => disk.fail_write(next, Fault::Error),
            Cut::Partial(n) => disk.fail_write(next, Fault::Partial(n)),
            Cut::Absent => disk.fail_from(next),
            Cut::Written => {
                disk.fail_write(next + 1, Fault::Persisted);
                disk.fail_write(next + 2, Fault::Error);
            }
            Cut::Torn(_) => disk.fail_from(next + 1),
        }
    }

    fn crash(self, disk: &MemDisk) {
        match self {
            Cut::Torn(n) => disk.crash_keeping("journal", n),
            _ => disk.crash(),
        }
    }
}

/// A session with the I_a menu pinned after a retained commit and the first `n` of: the entry, and a retained item
/// as a pose move.
fn episode(disk: &MemDisk, n: usize) -> Fixture {
    let mut f = create(disk, true);
    assert!(committed(&f.commit(&recipe(&[2]))));
    if n > 0 {
        assert!(committed(&f.enter()));
    }
    if n > 1 {
        assert!(committed(&f.menu_twist(&item(6))));
    }
    f
}

/// A step of an episode: what it is, how many steps of [`episode`] come before it, and the step.
type Step = (&'static str, usize, fn(&mut Fixture) -> Receipt);

const ENTRY: Step = ("the entry", 0, |f| f.enter());
const POSE_MOVE: Step = ("a jumble item as a pose move", 1, |f| f.menu_twist(&item(12)));
const EXIT: Step = ("the exit", 2, |f| f.exit());
const WORD: Step = ("a menu word committed whole", 1, |f| f.word(&[item(12), item(30), item(45)]));

/// `step` on a clean disk: what the layer keeps before and after it, and the length of the frame it appends.
fn clean((what, prefix, step): Step) -> (String, String, usize) {
    let disk = MemDisk::new();
    let mut f = episode(&disk, prefix);
    let before = kept(&f.layer);
    let (writes, length) = (disk.writes(), disk.durable("journal").expect("a journal").len());
    assert!(committed(&step(&mut f)), "{what}");
    let after = kept(&f.layer);
    assert_ne!(after, before, "{what}");
    assert_eq!(disk.writes() - writes, 3, "{what}: one append and its sync, then the note");
    (before, after, disk.durable("journal").expect("a journal").len() - length)
}

/// What the layer keeps when the session `disk` holds after a power loss is reopened under the I_a menu. The layer is
/// out of recovery and never half crossed: its mode is Jumble on exactly when it holds an episode.
fn recovered(disk: &MemDisk, what: &str, cut: Cut) -> String {
    let g = reopen_pinned(disk);
    assert!(g.layer.recovery().is_none(), "{what}, {cut:?}: {:?}", g.layer.recovery());
    let on = g.layer.revision().mode == JUMBLE_ON_MODE;
    assert_eq!(on, g.layer.jumbled().is_some(), "{what}, {cut:?}: no half crossing");
    kept(&g.layer)
}

/// Rolled-back appends at `step`: the step fails and its append is cut back, so the layer, the journal and its durable
/// bytes, which are what a power loss keeps, stay at the last committed revision, and the same step sent again commits
/// and survives the power loss.
fn rolled_back(step: Step) {
    let (what, prefix, run) = step;
    let (before, after, frame) = clean(step);
    for cut in [Cut::Error, Cut::Partial(1), Cut::Partial(frame / 2)] {
        let disk = MemDisk::new();
        let mut f = episode(&disk, prefix);
        assert_eq!(kept(&f.layer), before, "{what}, {cut:?}");
        let journal = disk.durable("journal");
        cut.inject(&disk);
        let receipt = run(&mut f);
        assert!(matches!(receipt.status, Status::Failed(_)), "{what}, {cut:?}: {:?}", receipt.status);
        assert!(f.layer.recovery().is_none(), "{what}, {cut:?}: {:?}", f.layer.recovery());
        assert_eq!(kept(&f.layer), before, "{what}, {cut:?}: the layer adopts nothing");
        assert_eq!(disk.clone().read("journal").expect("a read"), journal, "{what}, {cut:?}: the append is cut back");
        assert_eq!(disk.durable("journal"), journal, "{what}, {cut:?}: the durable journal is as it was");
        assert!(committed(&run(&mut f)), "{what}, {cut:?}: the step again");
        assert_eq!(kept(&f.layer), after, "{what}, {cut:?}: the step again");
        drop(f);
        cut.crash(&disk);
        assert_eq!(recovered(&disk, what, cut), after, "{what}, {cut:?}: the step again, reopened");
    }
}

/// Appends of unknown fate at `step`: the layer stops in read-only recovery without adopting the step, and the reopen
/// after the power loss settles it from the journal: a frame that reached the disk whole is the step, and any shorter
/// tail is cut.
fn unknown_fate(step: Step) {
    let (what, prefix, run) = step;
    let (before, after, frame) = clean(step);
    let mut cuts = vec![Cut::Absent, Cut::Written];
    cuts.extend([1, 8, frame / 2, frame - 1, frame].map(Cut::Torn));
    for cut in cuts {
        let disk = MemDisk::new();
        let mut f = episode(&disk, prefix);
        assert_eq!(kept(&f.layer), before, "{what}, {cut:?}");
        cut.inject(&disk);
        let receipt = run(&mut f);
        assert_eq!(receipt.status, Status::UnknownOutcome, "{what}, {cut:?}");
        assert_eq!(f.layer.recovery().map(|error| error.code), Some(code::COMMIT_FATE), "{what}, {cut:?}");
        assert_eq!(kept(&f.layer), before, "{what}, {cut:?}: the layer adopts nothing unsettled");
        drop(f);
        cut.crash(&disk);
        let done = cut == Cut::Written || cut == Cut::Torn(frame);
        assert_eq!(&recovered(&disk, what, cut), if done { &after } else { &before }, "{what}, {cut:?}");
    }
}

/// CT-PS1-22 (part: an interrupted crossing, whole for the journal's appends and a power loss after each), KN5.23: a
/// failure at the entry, at a pose move or at the exit recovers with the step done or with the session at its last
/// committed revision before it, never half crossed: the reopened mode is Jumble on exactly when the layer holds an
/// episode. A rolled-back append fails the step and is cut back, so the durable journal stays as it was and the same
/// step sent again commits and survives the power loss ([`rolled_back`]); an unknown fate puts the layer in read-only
/// recovery without adopting the step, and the reopen settles it from the journal ([`unknown_fate`]). Each step and
/// each kind of failure runs on a thread of its own. The disk is `MemDisk`, so a pass is no evidence of a real disk's
/// behaviour in a crash.
#[test]
fn ct_ps1_22_an_interrupted_crossing_recovers_on_or_at_the_last_committed_revision() {
    thread::scope(|scope| {
        for step in [ENTRY, POSE_MOVE, EXIT] {
            scope.spawn(move || rolled_back(step));
            scope.spawn(move || unknown_fate(step));
        }
    });
}

/// `jumble.word.commit` interrupted (draft; ADR-D01.12, revision 6): the word is one append, so a rolled-back append
/// fails it whole and the same word sent again commits ([`rolled_back`]), and an append of unknown fate is settled by
/// the reopen after the power loss: every letter is committed when the word's frame reached the disk whole, and none
/// when any shorter tail did ([`unknown_fate`]). The disk is `MemDisk`, so a pass is no evidence of a real disk's
/// behaviour in a crash.
#[test]
fn an_interrupted_menu_word_commits_every_letter_or_none() {
    thread::scope(|scope| {
        scope.spawn(|| rolled_back(WORD));
        scope.spawn(|| unknown_fate(WORD));
    });
}

// ------------------------------------------------------------------- a long solve opens (K2, `k2-fast-resume.md`)

/// The letters of one commit of a long solve: a seed in `count` setups, each its setup, the seed and the setup back.
/// The kernel plays such a stretch once (`c600-kernel/src/compose.rs`), and an opening shares a word out to threads.
fn conjugates(seed: &[i64], count: usize) -> Vec<i64> {
    let setup = |n: usize| [(n * 7 % 1200 + 1) as i64, -((n * 31 % 1200 + 1) as i64), (n * 101 % 1200 + 1) as i64];
    let one = |n| {
        let there = setup(n);
        there.into_iter().chain(seed.iter().copied()).chain(there.into_iter().rev().map(|g| -g)).collect::<Vec<_>>()
    };
    (0..count).flat_map(one).collect()
}

/// The seeds of the two long commits of [`long_solve`], and in how many setups each stands.
fn seeds() -> [Vec<i64>; 2] {
    [3, 11].map(|step| (0..60).map(|n| (n * step * 17 % 1200 + 1) as i64 * if n % 3 == 0 { -1 } else { 1 }).collect())
}
const COPIES: usize = 24;

/// A solve with two long commits, a lock between them, an undo with its redo and an undo at its end. In the jumbled
/// puzzle Jumble goes on after them, with a pose move, a menu word and an undo there.
fn long_solve(disk: &MemDisk, jumbled: bool) -> Fixture {
    let mut f = create(disk, true);
    let [first, second] = seeds();
    assert!(committed(&f.commit(&recipe(&conjugates(&first, COPIES)))));
    assert!(committed(&f.step(Direction::Undo)));
    assert!(committed(&f.step(Direction::Redo)));
    assert!(committed(&f.commit(&recipe(&conjugates(&second, COPIES)))));
    assert!(committed(&f.commit(&recipe(&[5, -9]))));
    if jumbled {
        assert!(committed(&f.enter()));
        assert!(committed(&f.menu_twist(&item(12))));
        let letter = item(12);
        assert!(committed(&f.word(&[letter.clone(), letter])));
    }
    assert!(committed(&f.step(Direction::Undo)));
    f
}

/// Every state on the way back to the start, by undo, and on the way forth again.
fn walked(f: &mut Fixture) -> Vec<(String, Option<String>)> {
    let mut states = Vec::new();
    for direction in [Direction::Undo, Direction::Redo] {
        while f.layer.undo_hint(direction).is_some() {
            let receipt = f.step(direction);
            assert!(committed(&receipt), "{:?}", receipt.status);
            let poses = f.layer.jumbled().map(|derived| derived.digest(&ctx()));
            states.push((f.layer.snapshot().digest().to_owned(), poses));
        }
    }
    states
}

/// N4 (`k2-fast-resume.md`): a long solve opens at the head at which it was left, the last commit in it, and its undo and
/// redo go as far and through the same states as in the solve that was never closed. In both puzzles.
#[test]
fn a_long_solve_opens_with_its_whole_history() {
    for jumbled in [false, true] {
        let (disk, left) = (MemDisk::new(), MemDisk::new());
        let mut live = long_solve(&disk, jumbled);
        drop(long_solve(&left, jumbled));
        assert_eq!(left.durable("journal"), disk.durable("journal"));
        let mut opened = reopen_pinned(&left);
        assert!(opened.layer.recovery().is_none(), "jumbled {jumbled}: {:?}", opened.layer.recovery());
        assert_eq!(kept(&opened.layer), kept(&live.layer), "jumbled {jumbled}");
        let states = walked(&mut opened);
        assert_eq!(states.len(), if jumbled { 5 + 6 } else { 2 + 3 }, "jumbled {jumbled}");
        assert_eq!(states, walked(&mut live), "jumbled {jumbled}");
    }
}

/// How long a fully scrambled jumbled solve takes to open: 727 twists from solved, drawn once and for all and committed
/// one by one, as many as the longest start state of `docs/progress/1.0/k2-expert-units.md` has.
#[test]
#[ignore = "times an opening, in a release build"]
fn a_scrambled_jumbled_solve_opens() {
    let disk = MemDisk::new();
    let mut f = create(&disk, true);
    assert!(committed(&f.enter()));
    let (mut drawn, mut made, mut refused) = (7_303_u64, 0, 0);
    let start = std::time::Instant::now();
    while made < 727 {
        drawn = drawn.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let letter = ((drawn >> 40) as u16 % 120, (drawn >> 20) as u16 % 60);
        match committed(&f.menu_twist(&press(menu(), letter))) {
            true => made += 1,
            false => refused += 1,
        }
    }
    println!("made in {:?}, {refused} twists refused", start.elapsed());
    let live = (kept(&f.layer), f.layer.jumbled().unwrap().digest(&ctx()));
    drop(f);
    for _ in 0..2 {
        let start = std::time::Instant::now();
        let f = reopen_pinned(&disk);
        println!("opened in {:?}", start.elapsed());
        assert_eq!((kept(&f.layer), f.layer.jumbled().unwrap().digest(&ctx())), live);
    }
}

/// N2 and N6: whatever is wrong in a long commit, also in one letter of one copy of its seed and with every digest of the
/// record made to fit that letter, the opening stops before that action, read-only, and names it, though a later action
/// is wrong too. In both puzzles.
#[test]
fn a_wrong_letter_in_a_repeated_stretch_ends_the_opening_at_its_action() {
    let letters = conjugates(&seeds()[1], COPIES);
    let inside = 13 * (letters.len() / COPIES) + 40;
    let mut turned = letters.clone();
    turned[inside] = -turned[inside];
    let mut dropped = letters.clone();
    dropped.remove(inside);
    let literal = |word: &[i64]| {
        let kernel = common::kernel();
        let c600_kernel::Derivation::Derived(made) =
            kernel.derive(&kernel.solved(), &kernel.word(word).unwrap(), &ProtectedSet::none()).unwrap()
        else {
            panic!("refused without a protection")
        };
        made.word
    };
    for jumbled in [false, true] {
        let disk = MemDisk::new();
        drop(long_solve(&disk, jumbled));
        let held = records(&disk.durable("journal").unwrap());
        let at = held.iter().rposition(|r| r.canonical().contains(&format!("{letters:?}").replace(' ', ""))).unwrap();
        assert_eq!(held[at].get("transaction").and_then(|t| t.get("order")), Some(&Value::Int(4)));
        let other_end = text(&"5".repeat(64));
        for (what, edits) in [
            ("a letter turned", vec![("recipe", recipe(&turned))]),
            (
                "a letter turned, and the word's digest",
                vec![("recipe", recipe(&turned)), ("literal", text(&literal(&turned)))],
            ),
            ("a letter gone", vec![("recipe", recipe(&dropped))]),
            (
                "a letter gone, and the word's digest",
                vec![("recipe", recipe(&dropped)), ("literal", text(&literal(&dropped)))],
            ),
            ("another end", vec![("post", other_end)]),
        ] {
            let mut edited = held.clone();
            for (key, value) in edits {
                *field(&mut edited[at], &["transaction", key]) = value;
            }
            // The action after it carries a wrong letter too.
            *field(&mut edited[at + 1], &["transaction", "recipe"]) = recipe(&[6]);
            disk.overwrite("journal", &framed(&edited));
            let opened = reopen_pinned(&disk);
            let error = opened.layer.recovery().unwrap_or_else(|| panic!("{what} opens as intact, jumbled {jumbled}"));
            assert!(error.detail.starts_with("e4: "), "{what}, jumbled {jumbled}: {}", error.detail);
            // The head after the undo and the redo of the first commit is that commit again.
            assert_eq!(
                (opened.layer.position().order, &*opened.layer.revision().head),
                (3, "e1"),
                "{what}, jumbled {jumbled}"
            );
        }
    }
}

/// The solve on `disk` opened over `pending`, as the host opens one: nothing is written before the opening is accepted.
fn replayed(pending: &PendingOpen) -> CommandLayer<JournalStore> {
    let store = JournalStore::open_pending(pending.clone()).expect("the store opens");
    let (k, table, secret) = (common::kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET));
    CommandLayer::open_with_menu(k, table, secret, store, ctx(), pinned()).expect("the session reopens")
}

/// N5: the journal is read once, and an opening goes on from what that reading found or not at all. Whatever happens to
/// the journal between the reading and the acceptance, the opening is refused and the journal stays as it then is. In
/// both puzzles.
#[test]
fn an_opening_goes_on_from_the_journal_that_it_read_or_not_at_all() {
    for jumbled in [false, true] {
        let disk = MemDisk::new();
        let mut live = long_solve(&disk, jumbled);
        let read_then = disk.durable("journal").unwrap();
        assert!(committed(&live.step(Direction::Redo)));
        let longer = disk.durable("journal").unwrap();
        assert!(longer.starts_with(&read_then) && longer.len() > read_then.len());
        drop(live);
        disk.end_holder();
        let held = records(&read_then);
        let mut another = held.clone();
        *field(another.last_mut().unwrap(), &["transaction", "command"]) = text("shell/other");
        let mut flipped = read_then.clone();
        flipped[read_then.len() / 2] ^= 1;
        let torn = [&read_then[..], &longer[read_then.len()..read_then.len() + 40]].concat();
        let shorter = framed(&held[..held.len() - 1]);
        for (what, before, after) in [
            ("one more action", &read_then, &longer),
            ("another last action", &read_then, &framed(&another)),
            ("the last action gone", &read_then, &shorter),
            ("a byte changed", &read_then, &flipped),
            ("a torn end that was not there", &read_then, &torn),
            ("a torn end that became whole", &torn, &longer),
            ("a torn end that is longer", &torn, &longer[..longer.len() - 1].to_vec()),
        ] {
            disk.overwrite("journal", before);
            let locked = SessionDisk::lock_disk(Box::new(disk.clone())).unwrap();
            let pending = locked.read_once(true).unwrap().prepare();
            let layer = replayed(&pending);
            assert!(layer.recovery().is_none(), "{what}: {:?}", layer.recovery());
            assert_eq!(disk.durable("journal").as_ref(), Some(before), "{what}: a replay writes nothing");
            disk.overwrite("journal", after);
            let mut cut = false;
            let refused = pending.accept_with_cut(layer.revision().epoch, &mut cut);
            assert!(refused.is_err() && !cut, "{what}, jumbled {jumbled}: {refused:?}");
            assert_eq!(disk.durable("journal").as_ref(), Some(after), "{what}: a refused opening writes nothing");
            disk.end_holder();
        }
        // The journal that was read is accepted, with one reading for the replay and one for the acceptance.
        for (before, torn) in [(&read_then, false), (&torn, true)] {
            disk.overwrite("journal", before);
            let locked = SessionDisk::lock_disk(Box::new(disk.clone())).unwrap();
            assert_eq!(
                locked.read_once(false).unwrap().damaged().is_some(),
                torn,
                "a torn end is damage unless allowed"
            );
            let read = locked.read_once(true).unwrap();
            assert_eq!(read.torn(), torn.then_some(&before[..]), "the bytes before the cut");
            assert_eq!(read.transactions().len(), held.len() - 1);
            let pending = read.prepare();
            let layer = replayed(&pending);
            let mut cut = false;
            pending.accept_with_cut(layer.revision().epoch, &mut cut).unwrap();
            assert_eq!(cut, torn);
            let after = disk.durable("journal").unwrap();
            let scan = journal::scan(&after);
            assert_eq!((scan.tail, scan.payloads.len()), (Tail::Clean, held.len() + 1), "one epoch more");
            assert!(after.starts_with(&read_then));
            disk.end_holder();
        }
    }
}
