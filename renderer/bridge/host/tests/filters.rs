//! K2's wiring package P5 through the host's C interface, over the bridge's C shim and the fake core: the filter rows, a
//! count and its members, and the applied filter as the display has it. First what must never happen. Every picture is the
//! fake core's: no GPU run and no input evidence.

mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, PIECES};
use c600_render::FakeCore;
use c600_shell_host::filters::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::services::m6h_invoke_on;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const STALE: &str = "KN5:stale.filter_preview";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).expect("the model"))).clone()
}

fn exact() -> Arc<Context> {
    static EXACT: OnceLock<Arc<Context>> = OnceLock::new();
    EXACT.get_or_init(|| load_exact(&checkout().join("assets")).expect("the exact model")).clone()
}

fn parsed(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap_or_else(|_| panic!("no JSON: {text}"))
}

/// The value at `at`, field names separated by `/`.
fn at(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |value, key| {
        value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

fn word(value: &Value, name: &str) -> String {
    at(value, name).as_str().unwrap_or_else(|| panic!("`{name}` is no text in {}", value.canonical())).to_owned()
}

fn count(value: &Value, name: &str) -> usize {
    at(value, name).as_i64().unwrap_or_else(|| panic!("`{name}` is no number in {}", value.canonical())) as usize
}

fn list(value: &Value, name: &str) -> Vec<Value> {
    at(value, name).as_array().unwrap_or_else(|| panic!("`{name}` is no list in {}", value.canonical())).to_vec()
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    root: PathBuf,
}

impl Run {
    fn open(name: &str) -> Run {
        // Each run has a folder of its own, also where two tests give the same name.
        static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let own = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p5-{name}-{}-{own}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test's folder");
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        assert_eq!(unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) }, M6H_OK);
        let run = Run { shim, host, root };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        let menu = path(checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        let folder = path(run.root.join("session"));
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe {
            m6h_open_session(
                run.host,
                M6H_PUZZLE_JUMBLE_OFF,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            )
        });
        run.settle();
        run
    }

    /// Closes the session and opens it again.
    fn reopen(&self) {
        let name = |text: String| Value::String(text);
        let args = [
            ("session", name(path(self.root.join("session")))),
            ("menu", name(path(checkout().join("research/jumbling/fixtures/wj-I_a.json")))),
            ("puzzle", name("jumble-off".to_owned())),
        ];
        let row = name("session.resume".to_owned());
        let request = json::object([("row", row), ("args", json::object(args))]).canonical();
        let mut pass = 0;
        // SAFETY: a live handle, a writable number and readable bytes.
        unsafe {
            self.ok(m6h_close_session(self.host, 0, &mut pass));
            // No window showed the last turn here, so the close's control is read by its replay.
            let check = parsed(&self.text(m6h_check));
            assert_eq!([at(&check, "reopened"), at(&check, "replayed")], [at(&check, "live"), at(&check, "live")]);
            self.ok(lifecycle::m6h_lifecycle(self.host, request.as_ptr(), request.len()));
        }
        self.settle();
    }

    fn text(&self, call: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a live handle, and a buffer of the size that the call gave.
        unsafe {
            assert_eq!(call(self.host, ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
            let mut buffer = vec![0; size as usize];
            assert_eq!(call(self.host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
            buffer.pop();
            String::from_utf8(buffer).expect("UTF-8")
        }
    }

    fn answer(&self) -> Value {
        parsed(&self.text(m6h_answer))
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.text(m6h_last_error));
    }

    fn pump(&self) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_pump(self.host) });
    }

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls.
            unsafe { (*self.shim).fake.complete() };
            self.pump();
        }
    }

    /// Pumps until `done` gives something.
    fn until<T>(&self, what: &str, done: impl Fn() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(done) = done() {
                return done;
            }
            assert!(Instant::now() < end, "{what} does not come: {}", self.filters().canonical());
            std::thread::sleep(Duration::from_millis(2));
            // SAFETY: the host uses the shim only inside its calls.
            unsafe { (*self.shim).fake.complete() };
            self.pump();
        }
    }

    /// One committed twist.
    fn press(&self) {
        let (chord, mut key) = ("KeyJ", M6hKey::default());
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        assert_eq!(key.press, M6H_PRESS_COMMITTED);
    }

    fn receipts(&self) -> Vec<Value> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { results::m6h_receipts(self.host, 0, &mut latest) });
        list(&self.answer(), "receipts")
    }

    /// Sends `row` with what the window shows, and gives its answer.
    fn send_on(&self, expect: &Value, row: &str, args: &Value) -> Value {
        let (expect, args, mut job) = (expect.canonical(), args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe {
            m6h_invoke_on(
                self.host,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                args.as_ptr(),
                args.len(),
                &mut job,
            )
        });
        self.answer()
    }

    fn send(&self, row: &str, args: &Value) -> Value {
        let opening = json::object([("opening", at(&self.filters(), "opening"))]);
        self.send_on(&opening, row, args)
    }

    /// The receipt of what `sent` answers, once it has ended.
    fn ended(&self, sent: &Value) -> Value {
        let command = at(sent, "command");
        self.until("the receipt", || self.receipts().into_iter().find(|one| at(one, "command") == command))
    }

    fn invoke(&self, row: &str, args: &Value) -> Value {
        self.ended(&self.send(row, args))
    }

    fn done(&self, row: &str, args: &Value) -> Value {
        let receipt = self.invoke(row, args);
        assert_eq!(at(&receipt, "code"), Value::Null, "{}", receipt.canonical());
        receipt
    }

    fn filters(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_filters(self.host) });
        let answer = self.answer();
        assert_eq!(count(&answer, "version"), FILTERS_VERSION as usize);
        answer
    }

    fn serial(&self) -> u64 {
        let mut serial = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_filter_serial(self.host, &mut serial) });
        serial
    }

    fn call(&self, call: unsafe extern "C" fn(*mut ShellHost, *const u8, usize) -> i32, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { call(self.host, request.as_ptr(), request.len()) });
        self.answer()
    }

    fn prepare(&self, request: &str) -> Value {
        let answer = self.call(m6h_filter_prepare, request);
        assert_eq!(at(&answer, "refused"), Value::Null, "{}", answer.canonical());
        answer
    }

    /// Counts what `prepared` holds and gives the kept count.
    fn count(&self, prepared: &Value) -> Value {
        let args =
            json::object([("predicate", at(prepared, "candidate/predicate")), ("revision", at(prepared, "revision"))]);
        self.done("filter.preview", &args);
        let newest = list(&self.filters(), "previews").remove(0);
        assert_eq!(at(&newest, "predicate"), at(prepared, "candidate/predicate"));
        newest
    }

    fn apply(&self, request: &str) -> Value {
        let counted = self.count(&self.prepare(request));
        self.done("filter.apply", &json::object([("preview", at(&counted, "preview"))]))
    }

    /// The applied filter once it is evaluated for the present state.
    fn shown(&self) -> Value {
        self.until("the applied filter", || {
            let applied = at(&self.filters(), "applied");
            (word(&applied, "shown/state") != "counting").then_some(applied)
        })
    }

    /// The mask of `request` with its engine revision, or the code of its refusal.
    fn mask(&self, request: &str) -> Result<(Vec<u8>, u64), i32> {
        let (mut mask, mut revision) = (vec![0xEE; PIECES], 0);
        // SAFETY: a live handle, readable bytes and writable outputs.
        let code = unsafe {
            m6h_filter_mask(self.host, request.as_ptr(), request.len(), mask.as_mut_ptr(), PIECES as u32, &mut revision)
        };
        if code != M6H_OK {
            assert!(mask.iter().all(|&byte| byte == 0xEE) && revision == 0, "a refused mask writes nothing");
            return Err(code);
        }
        Ok((mask, revision))
    }

    /// Takes the last filter back, which is a step of the desk.
    fn undo(&self) {
        let hint = at(self.receipts().last().expect("a receipt"), "history/desk/undo");
        self.done("desk.undo", &json::object([("hint", hint)]));
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn of_preview(preview: &Value, set: &str) -> String {
    format!(r#"{{"of":{{"preview":{}}},"set":"{set}"}}"#, at(preview, "preview").canonical())
}

const APPLIED: &str = r#"{"of":"applied"}"#;

/// Which piece is in each position of `labels`, from the exact model alone.
fn occupants(labels: &[i32]) -> Vec<usize> {
    let home = &exact().model.slot_piece;
    let mut held = vec![0; PIECES];
    home.iter().zip(labels).for_each(|(&at, &label)| held[at as usize] = home[label as usize] as usize);
    held
}

/// The positions of orbit 30 with a slot on `cell`, from the exact model alone.
fn on_cell(cell: usize) -> BTreeSet<usize> {
    let model = exact();
    let slots = model.model.slot_piece.iter().enumerate();
    let slots = slots.filter(|(slot, &position)| {
        slot / (c600_jumble::model::NS / 600) == cell && model.model.orbit_id[position as usize] == 30
    });
    slots.map(|(_, &position)| position as usize).collect()
}

/// The labels after `KeyJ` on the solved state, found among the generators by the digest that the host tells.
fn turned(run: &Run) -> Vec<i32> {
    static LETTER: OnceLock<i64> = OnceLock::new();
    let digest = word(run.receipts().last().unwrap(), "after/digest");
    let (kernel, none) = (kernel(), c600_kernel::ProtectedSet::none());
    let state = |letter: i64| {
        let recipe = kernel.word(&[letter]).expect("a generator");
        match kernel.derive(&kernel.solved(), &recipe, &none).expect("a state") {
            Derivation::Derived(derived) => derived.state,
            Derivation::Refused(_) => panic!("nothing is protected"),
        }
    };
    let letter =
        *LETTER.get_or_init(|| (1..=1200).find(|&letter| state(letter).digest() == digest).expect("one letter"));
    let state = state(letter);
    assert_eq!(state.digest(), digest);
    state.labels().to_vec()
}

// ----- what must never happen

/// A count, a member list, a mask or an apply of an earlier state is refused as soon as the state is another one, and the
/// applied filter has no picture until it is evaluated for the present state. A count that runs meanwhile ends as stale.
#[test]
fn nothing_of_an_earlier_state_passes_for_the_present() {
    let run = Run::open("stale");
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    let shown = run.shown();
    assert_eq!((word(&shown, "shown/state"), count(&shown, "shown/work/pieces")), ("ready".into(), 24));
    let (before, revision) = run.mask(APPLIED).expect("the mask");
    let counted = run.count(&run.prepare(r#"{"text":"O30 & unsolved"}"#));
    assert_eq!((at(&counted, "fresh"), count(&counted, "counts/work/pieces")), (Value::Bool(true), 0));
    // The layer keeps a count whose policy is another one now, and has it again when the policy is back.
    run.call(m6h_filter_context, r#"{"reference_buffers":true}"#);
    let kept = list(&run.filters(), "previews").remove(0);
    assert_eq!(at(&kept, "preview"), at(&counted, "preview"));
    assert_eq!((at(&kept, "fresh"), at(&kept, "counts")), (Value::Bool(false), Value::Null));
    assert_eq!(word(&run.call(m6h_filter_members, &of_preview(&counted, "work")), "refused/code"), STALE);
    assert_eq!(run.mask(&of_preview(&counted, "work")), Err(M6H_E_UNAVAILABLE));
    run.call(m6h_filter_context, r#"{"reference_buffers":false}"#);
    assert_eq!(list(&run.filters(), "previews"), std::slice::from_ref(&counted));
    let late = run.prepare(r#"{"text":"O30 & solved"}"#);
    let args = json::object([("predicate", at(&late, "candidate/predicate")), ("revision", at(&late, "revision"))]);
    let running = run.send("filter.preview", &args);

    run.press();
    let filters = run.filters();
    for preview in list(&filters, "previews") {
        assert_eq!((at(&preview, "fresh"), at(&preview, "counts")), (Value::Bool(false), Value::Null));
    }
    assert_eq!(word(&filters, "applied/shown/state"), "counting", "{}", filters.canonical());
    assert_eq!(at(&filters, "applied/shown").as_object().unwrap().len(), 1, "no number beside `counting`");
    assert_eq!(run.mask(APPLIED), Err(M6H_E_UNAVAILABLE));
    for request in [r#"{"of":"applied","set":"work"}"#, &of_preview(&counted, "work")] {
        let refused = run.call(m6h_filter_members, request);
        assert_eq!(word(&refused, "refused/code"), STALE);
        assert!(refused.get("members").is_none() && refused.get("total").is_none());
    }
    assert_eq!(run.mask(&of_preview(&counted, "work")), Err(M6H_E_UNAVAILABLE));
    let refused = run.invoke("filter.apply", &json::object([("preview", at(&counted, "preview"))]));
    assert_eq!(word(&refused, "code"), STALE);
    let ended = word(&run.ended(&running), "code");
    assert_eq!(ended, "KN7:cancelled.revision_replaced", "the count was of the state before");

    let shown = run.shown();
    assert_eq!(at(&shown, "shown/revision"), at(&run.filters(), "revision"), "it is of the present state");
    run.settle();
    let (after, newer) = run.mask(APPLIED).expect("the mask");
    assert!(newer > revision && after != before, "the turn moved pieces of cell 3");
}

/// A filter selects places. After a turn the mask marks the pieces that are in them now, a member names its place and the
/// piece in it, and a filter of these pieces goes with them.
#[test]
fn a_place_is_never_shown_as_the_piece_of_the_same_number() {
    let run = Run::open("places");
    run.press();
    let held = occupants(&turned(&run));
    run.settle();
    let places = on_cell(2);
    let pieces: BTreeSet<usize> = places.iter().map(|&position| held[position]).collect();
    assert_eq!(places.len(), 24);
    assert_ne!(places, pieces, "the turn put other pieces there");
    let mut names = BTreeMap::new();
    let marked = |mask: &[u8]| (0..PIECES).filter(|&piece| mask[piece] & 3 == MASK_WORK).collect::<BTreeSet<_>>();

    for kind in ["query", "position", "identity"] {
        run.apply(&format!(r#"{{"text":"O30 & cell(C3)","kind":"{kind}"}}"#));
        run.shown();
        assert_eq!(marked(&run.mask(APPLIED).unwrap().0), pieces, "{kind}");
        let page = run.call(m6h_filter_members, r#"{"of":"applied","set":"work"}"#);
        let members = list(&page, "members");
        assert_eq!(members.iter().map(|m| count(m, "position")).collect::<BTreeSet<_>>(), places, "{kind}");
        for member in &members {
            let (position, piece) = (count(member, "position"), count(member, "piece"));
            assert_eq!(piece, held[position]);
            for (id, name) in [(position, &word(member, "position_name")[1..]), (piece, &word(member, "piece_name"))] {
                assert_eq!(names.entry(id).or_insert_with(|| name.to_owned()), name, "one name for one home");
            }
            assert!(word(member, "position_name").starts_with("@O30."));
            let home = |ids: &str, of: usize| {
                let ids: BTreeSet<usize> = list(member, ids).iter().map(|id| id.as_i64().unwrap() as usize).collect();
                let slots = &exact().model.slot_piece;
                assert_eq!(ids, (0..slots.len()).filter(|&slot| slots[slot] as usize == of).collect());
            };
            home("slots", position);
            home("stickers", piece);
        }
    }
    assert_eq!(names.values().collect::<BTreeSet<_>>().len(), names.len(), "and no name for two homes");
}

/// Every number of a count and of the applied filter is the length of its member list and the sum of its mask, and the
/// pages of a list make the whole of it.
#[test]
fn a_number_and_its_pieces_never_differ() {
    let run = Run::open("numbers");
    run.press();
    run.apply(r#"{"text":"O30 & layer(C1, L2)"}"#);
    let rules = r#"{"rules":[{"text":"O30 & cap_of(C3)"},{"text":"O34 & cell(C3)","scope":"reference"}]}"#;
    let counted = run.count(&run.prepare(rules));
    run.settle();
    let mut seen = 0;
    for set in ["matched", "work", "visible", "added", "removed", "reference_only"] {
        let request = of_preview(&counted, set);
        let page = run.call(m6h_filter_members, &request);
        let (number, members) = (at(&counted, &format!("counts/{set}")), list(&page, "members"));
        assert_eq!(at(&page, "total"), number, "{set}");
        assert_eq!(members.len(), count(&number, "pieces"), "{set}");
        assert_eq!(members.iter().map(|m| list(m, "slots").len()).sum::<usize>(), count(&number, "slots"), "{set}");
        let mask = run.mask(&request).expect("a mask").0;
        let marked: BTreeSet<usize> = (0..PIECES).filter(|&piece| mask[piece] == 1).collect();
        assert_eq!(marked, members.iter().map(|m| count(m, "piece")).collect(), "{set}");
        seen += usize::from(!members.is_empty());
    }
    assert_eq!(seen, 6, "each of the sets has members here");

    run.done("filter.apply", &json::object([("preview", at(&counted, "preview"))]));
    let shown = run.shown();
    let mask = run.mask(APPLIED).expect("a mask").0;
    for (set, low) in [("work", MASK_WORK), ("reference", MASK_REFERENCE), ("left_out", MASK_OUT)] {
        let page = run.call(m6h_filter_members, &format!(r#"{{"of":"applied","set":"{set}","count":3}}"#));
        assert_eq!(at(&page, "total"), at(&shown, &format!("shown/{set}")), "{set}");
        assert_eq!(list(&page, "members").len(), 3);
        assert_eq!(mask.iter().filter(|&&byte| byte & 3 == low).count(), count(&page, "total/pieces"), "{set}");
    }
    let page = |from: usize| {
        let page =
            run.call(m6h_filter_members, &format!(r#"{{"of":"applied","set":"work","from":{from},"count":50}}"#));
        assert_eq!(count(&page, "from"), from);
        list(&page, "members")
    };
    let whole = list(&run.call(m6h_filter_members, r#"{"of":"applied","set":"work"}"#), "members");
    assert_eq!([page(0), page(50), page(100), page(150), page(200)].concat(), whole);
}

/// Only a row with a receipt changes the applied filter: not a candidate, a count, the context or `workspace.set`. An apply is
/// one entry, and undo takes it back.
#[test]
fn no_filter_changes_without_an_entry() {
    let run = Run::open("entries");
    let applied = |run: &Run| at(&run.filters(), "applied/filter");
    assert_eq!((applied(&run), word(&run.filters(), "applied/shown/state")), (Value::Null, "all".into()));
    assert_eq!(
        run.mask(APPLIED),
        Err(M6H_E_UNAVAILABLE),
        "without a filter every piece is shown, and there is no mask"
    );
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    let (first, receipts) = (applied(&run), run.receipts().len());
    assert_eq!(word(&list(&first, "rules")[0], "text"), "O30 & cell(C3)");

    let prepared = run.prepare(r#"{"text":"O34"}"#);
    run.call(m6h_filter_context, r#"{"selected_piece":5,"reference_buffers":true}"#);
    assert_eq!((applied(&run), run.receipts().len()), (first.clone(), receipts), "neither is an entry");
    run.call(m6h_filter_context, r#"{"working_orbit":12}"#);
    assert_eq!((applied(&run), run.receipts().len()), (first.clone(), receipts + 1), "the working orbit is one");
    run.count(&run.prepare(r#"{"text":"O34"}"#));
    assert_eq!(applied(&run), first, "a count changes no filter");
    let text = |text: &str| Value::String(text.to_owned());
    let block = String::from_utf8(c600_tools::tool::named_word_block()).expect("a block");
    let payload = at(&prepared, "candidate");
    let forged = [("payload", payload), ("provenance", text(&block)), ("record", text("filter.apply"))];
    let refused = run.invoke("workspace.set", &json::object(forged));
    assert_eq!(word(&refused, "message"), "`filter.apply` is reserved for its owning filter row");
    assert_eq!(applied(&run), first);

    let counted = list(&run.filters(), "previews").remove(0);
    let receipt = run.done("filter.apply", &json::object([("preview", at(&counted, "preview"))]));
    assert_eq!(word(&receipt, "row"), "filter.apply");
    assert_eq!(word(&list(&applied(&run), "rules")[0], "text"), "O34");
    run.undo();
    assert_eq!(applied(&run), first, "undo gives the filter before");
}

/// What a filter leaves out of the protected orbits, of the open preview, of what the protection refuses and of the selection is
/// told in numbers and marked in the mask, and it changes none of these.
#[test]
fn a_filter_hides_no_protected_or_blocked_piece_unsaid() {
    let run = Run::open("marks");
    let orbits = &exact().model.orbit_id;
    let in_orbit = |orbit: i16| (0..PIECES).filter(|&piece| orbits[piece] == orbit).count();
    run.done("protection.orbit.set", &parsed(r#"{"orbits":[30,34]}"#));
    run.call(m6h_filter_context, r#"{"selected_piece":0}"#);
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    let quiet = run.shown();
    let hidden = at(&quiet, "shown/hidden_marks");
    assert_eq!(list(&hidden, "protected/orbits"), [Value::Int(30), Value::Int(34)]);
    assert_eq!(count(&hidden, "protected/pieces"), in_orbit(30) + in_orbit(34) - 24);
    assert_eq!((count(&hidden, "selected/pieces"), count(&hidden, "selected/piece")), (1, 0));
    for none in ["preview/pieces", "blocked/pieces"] {
        assert_eq!(count(&hidden, none), 0);
    }

    run.done("operation.preview", &parsed(r#"{"draft":{"recipe":[{"kind":"word","moves":[3]}]}}"#));
    let shown = run.shown();
    let (hidden, mask) = (at(&shown, "shown/hidden_marks"), run.mask(APPLIED).expect("a mask").0);
    let blocked = |piece: usize| mask[piece] & MASK_BLOCKED != 0;
    assert!((0..PIECES).any(blocked), "the word moves pieces of a protected orbit");
    assert!((0..PIECES).filter(|&piece| blocked(piece)).all(|piece| matches!(orbits[piece], 30 | 34)));
    for (mark, name) in [
        (MASK_PROTECTED, "protected"),
        (MASK_PREVIEW, "preview"),
        (MASK_BLOCKED, "blocked"),
        (MASK_SELECTED, "selected"),
    ] {
        let left_out = mask.iter().filter(|&&byte| byte & 3 == MASK_OUT && byte & mark != 0).count();
        assert_eq!(count(&hidden, &format!("{name}/pieces")), left_out, "{name}");
        assert!(left_out > 0, "{name}");
    }
    let kernel = kernel();
    let word = kernel.word(&[3]).unwrap();
    let moved = kernel.effect(&word).unwrap().moved_pieces;
    assert_eq!(mask.iter().filter(|&&byte| byte & MASK_PREVIEW != 0).count(), moved, "every piece that the word moves");
}

/// What a closed layer holds is protected as an orbit is that is locked by itself: a filter reads it with `protected`, the
/// mask marks it, and what of it is left out is counted. So is what of it the open preview would move. Once the layer is open
/// nothing of it is.
#[test]
fn a_filter_and_its_marks_see_what_a_closed_layer_holds() {
    let run = Run::open("layer");
    let orbits = &exact().model.orbit_id;
    let effect = kernel().effect(&kernel().word(&[3]).unwrap()).unwrap();
    let slot_piece = &exact().model.slot_piece;
    let moved: BTreeSet<usize> = effect.source().iter().map(|&slot| slot_piece[slot as usize] as usize).collect();
    let of_30 = |piece: &usize| orbits[*piece] == 30;
    let others: Vec<usize> = moved.iter().copied().filter(|piece| !of_30(piece) && orbits[*piece] >= 0).collect();
    let still = (0..PIECES).find(|piece| orbits[*piece] >= 0 && !of_30(piece) && !moved.contains(piece)).unwrap();
    // The puzzle is solved, so every piece has the number of its place.
    let mut held: BTreeSet<usize> = (0..PIECES).filter(of_30).collect();
    held.extend([others[0], others[1], still]);
    let layer = format!(
        r#"{{"name":"two","holds":{{"places":[{},{still}],"pieces":[{}],"groups":[],"orbits":[30]}},"on":true}}"#,
        others[0], others[1]
    );
    run.done("protection.layer.save", &parsed(&layer));

    run.apply(r#"{"text":"protected"}"#);
    let marked = |bits: u8| {
        let mask = run.mask(APPLIED).expect("a mask").0;
        (0..PIECES).filter(|&piece| mask[piece] & bits != 0).collect::<BTreeSet<_>>()
    };
    run.shown();
    assert_eq!((marked(MASK_WORK), marked(MASK_PROTECTED)), (held.clone(), held.clone()));

    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    let hidden = || at(&run.shown(), "shown/hidden_marks");
    let (quiet, shown) = (hidden(), marked(MASK_WORK));
    assert_eq!(count(&quiet, "protected/pieces"), held.difference(&shown).count());
    assert_eq!(list(&quiet, "protected/orbits"), [Value::Int(30)]);
    let closed = parsed(r#"[{"layer":{"record":"lock/1","version":1},"name":"two"}]"#);
    assert_eq!(at(&quiet, "protected/layers"), closed);

    run.done("operation.preview", &parsed(r#"{"draft":{"recipe":[{"kind":"word","moves":[3]}]}}"#));
    let blocked: BTreeSet<usize> = held.intersection(&moved).copied().collect();
    let told = hidden();
    assert_eq!(marked(MASK_BLOCKED), blocked);
    assert!(blocked.contains(&others[0]) && blocked.contains(&others[1]) && !blocked.contains(&still));
    assert_eq!(count(&told, "blocked/pieces"), blocked.difference(&shown).count());

    run.done(
        "protection.layer.switch",
        &parsed(r#"{"layer":{"record":"lock/1","version":1},"on":false,"confirm":true}"#),
    );
    let open = hidden();
    assert_eq!((marked(MASK_PROTECTED), marked(MASK_BLOCKED)), Default::default());
    assert_eq!((count(&open, "protected/pieces"), list(&open, "protected/layers").len()), (0, 0));
}

/// Never: a mark is of a preview that can no longer be committed. While a longer word takes the place of the shown one,
/// neither is open, so nothing is marked or counted for a preview, and the protected and the selected pieces keep
/// theirs. The new word brings its own marks, and a word that is given up gives the older one's back.
#[test]
fn no_mark_is_of_a_preview_that_waits_for_another() {
    let run = Run::open("replaced");
    run.done("protection.orbit.set", &parsed(r#"{"orbits":[30,34]}"#));
    run.call(m6h_filter_context, r#"{"selected_piece":0}"#);
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    let host = run.host;
    let marks = |of: u8| {
        run.shown();
        let mask = run.mask(APPLIED).expect("a mask").0;
        (0..PIECES).filter(|&piece| mask[piece] & of != 0).collect::<Vec<_>>()
    };
    let hidden = || at(&run.shown(), "shown/hidden_marks");
    let word = |letters: &[i64]| {
        let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let step = json::object([("kind", Value::String("word".into())), ("moves", moves)]);
        json::object([("draft", json::object([("recipe", Value::Array(vec![step]))]))])
    };
    let moves = |letters: &[i64]| kernel().effect(&kernel().word(letters).unwrap()).unwrap().moved_pieces;
    let kept = [marks(MASK_PROTECTED), marks(MASK_SELECTED)];
    run.done("operation.preview", &word(&[3]));
    let (older, shown) = (marks(MASK_PREVIEW), hidden());
    assert_eq!(older.len(), moves(&[3]));

    for given_up in [true, false] {
        let (gate, pass) = clock::Gate::new();
        // SAFETY: a live handle between two calls.
        unsafe { &mut *host }.watch_previews(Arc::new(move |_| pass.block()));
        let sent = run.send("operation.preview", &word(&[1, -2, 7]));
        assert_eq!(at(&sent, "status/name"), Value::String("running".into()), "{}", sent.canonical());
        gate.wait_arrived("the worker takes the longer word");
        let waiting = hidden();
        for none in ["preview/pieces", "preview/slots", "blocked/pieces", "blocked/slots"] {
            assert_eq!(count(&waiting, none), 0, "{none}");
        }
        assert_eq!(at(&waiting, "preview/preview"), Value::Null);
        for same in ["protected", "selected"] {
            assert_eq!(at(&waiting, same), at(&shown, same));
        }
        assert_eq!([marks(MASK_PREVIEW), marks(MASK_BLOCKED)], [vec![], vec![]]);
        assert_eq!([marks(MASK_PROTECTED), marks(MASK_SELECTED)], kept);
        if given_up {
            run.done("operation.preview.cancel", &json::object([("preview", at(&sent, "job"))]));
            assert_eq!((marks(MASK_PREVIEW), hidden()), (older.clone(), shown.clone()), "the older one is back");
        }
        gate.release("a call waited for the longer word");
        if !given_up {
            run.ended(&sent);
            let now = hidden();
            assert_eq!(at(&now, "preview/preview"), at(&sent, "job"));
            assert_eq!(marks(MASK_PREVIEW).len(), moves(&[1, -2, 7]));
            assert_ne!(marks(MASK_PREVIEW), older);
        }
    }
}

/// A preset waits for the orbit that the solver names, and neither a list nor an answer proposes an orbit, a number for one, a
/// target or an order of merit.
#[test]
fn a_preset_names_no_target() {
    let run = Run::open("presets");
    run.press();
    let filters = run.filters();
    let presets = list(&filters, "presets");
    let names: Vec<String> = presets.iter().map(|preset| word(preset, "preset")).collect();
    assert_eq!(names, ["orbit", "unsolved-in-orbit", "orientation-wrong-in-orbit"]);
    for preset in &presets {
        assert_eq!(preset.as_object().unwrap().keys().collect::<Vec<_>>(), ["object", "preset"]);
        let refused = run.invoke("filter.preset", &json::object([("preset", at(preset, "preset"))]));
        assert_ne!(at(&refused, "code"), Value::Null, "a preset without an orbit does nothing");
    }
    let after = run.filters();
    for field in ["draft", "candidate", "applied/filter", "context/working_orbit", "context/selected_piece"] {
        assert_eq!(at(&after, field), Value::Null, "{field}");
    }
    run.done("filter.preset", &parsed(r#"{"preset":"unsolved-in-orbit","object":{"kind":"orbit","id":30}}"#));
    let draft = at(&run.filters(), "draft");
    assert_eq!(word(&list(&draft, "rules")[0], "text"), "O30 & unsolved");
    assert_eq!(at(&run.filters(), "applied/filter"), Value::Null, "it is staged and not applied");
    let args = json::object([("predicate", at(&draft, "predicate")), ("revision", at(&run.filters(), "revision"))]);
    run.done("filter.preview", &args);
    let counted = list(&run.filters(), "previews").remove(0);
    let members = list(&run.call(m6h_filter_members, &of_preview(&counted, "work")), "members");
    assert!(!members.is_empty() && members.is_sorted_by_key(|member| count(member, "position")), "the model's order");
}

// ----- what the window needs

/// A saved filter comes back as it was, and only the filter that the solver saw is replaced.
#[test]
fn a_saved_filter_is_replaced_only_as_the_solver_saw_it() {
    let run = Run::open("saved");
    let save = |name: &str| {
        let predicate = at(&run.filters(), "applied/filter/predicate");
        json::object([("predicate", predicate), ("name", Value::String(name.into()))])
    };
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    run.done("filter.save", &save("near three"));
    let saved = || at(&list(&run.filters(), "saved")[0], "filter");
    let first = saved();
    run.apply(r#"{"text":"O34"}"#);
    let refused = run.send("filter.save", &save("near three"));
    assert_eq!(word(&refused, "status/error/code"), "KN5:input.saved_set_exists");
    assert_eq!(at(&refused, "existing"), first);
    assert_eq!(saved(), first, "nothing is written over");

    let expect =
        |replace: &Value| json::object([("opening", at(&run.filters(), "opening")), ("replace", replace.clone())]);
    let sent = run.send_on(&expect(&first), "filter.save", &save("near three"));
    assert_eq!(at(&run.ended(&sent), "code"), Value::Null);
    let second = saved();
    assert_ne!(second, first);
    let refused = run.send_on(&expect(&first), "filter.save", &save("near three"));
    assert_eq!(word(&refused, "status/error/code"), "KN5:input.saved_set_exists");
    assert_eq!(at(&refused, "existing"), second);
    assert_eq!(saved(), second, "another filter has the name by now");

    run.apply(r#"{"text":"all"}"#);
    run.done("filter.load", &json::object([("filter", second)]));
    assert_eq!(word(&list(&run.filters(), "draft/rules")[0], "text"), "O34", "a loaded filter is staged");
}

/// "Orbit", "near a cell" and both, as a filter's text; a refused text leaves the candidate before it.
#[test]
fn the_conditions_are_written_as_a_filter() {
    let run = Run::open("conditions");
    let text = |request: &str| word(&list(&run.prepare(request), "candidate/rules")[0], "text");
    for (conditions, expected) in [
        (r#"{"orbits":[30]}"#, "O30"),
        (r#"{"orbits":[34,30]}"#, "O30 | O34"),
        (r#"{"near":{"cell":2}}"#, "adjacent(C3)"),
        (r#"{"near":{"cell":2,"how":"on"}}"#, "cell(C3)"),
        (r#"{"near":{"cell":2,"how":"cap"}}"#, "cap_of(C3)"),
        (r#"{"near":{"cell":2,"how":"home"}}"#, "home_cell(C3)"),
        (r#"{"orbits":[30],"near":{"cell":2}}"#, "O30 & adjacent(C3)"),
        (r#"{"orbits":[30,34],"near":{"cell":2}}"#, "(O30 | O34) & adjacent(C3)"),
    ] {
        assert_eq!(text(&format!(r#"{{"conditions":{conditions}}}"#)), expected);
    }
    let stands = at(&run.filters(), "candidate");
    run.done("filter.open", &parsed("{}"));
    run.done("filter.edit", &json::object([("predicate", at(&stands, "predicate"))]));
    assert_eq!(at(&run.filters(), "draft/rules"), at(&stands, "rules"), "the candidate is kept as the draft");
    let stands = at(&run.filters(), "candidate");
    let refused = run.call(m6h_filter_prepare, r#"{"text":"O30 & nothing_like_it"}"#);
    assert_ne!(word(&refused, "refused/message"), "");
    assert_eq!(at(&run.filters(), "candidate"), stands);
    assert_eq!(at(&run.filters(), "context/working_orbit"), Value::Null, "a group of orbits is not the working orbit");
    let refused = run.call(m6h_filter_context, r#"{"working_orbit":35}"#);
    assert_eq!(word(&refused, "refused/code"), "KN2:input.named_object_invalid");
    for wrong in
        [r#"{"conditions":{}}"#, r#"{"conditions":{"orbits":[35]}}"#, r#"{"text":"O30","rules":[]}"#, "[]", "O30"]
    {
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_filter_prepare(run.host, wrong.as_ptr(), wrong.len()) };
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "{wrong}");
    }
}

/// The serial moves with everything that [`m6h_filters`] may answer, and stands while nothing happens; the applied filter is
/// there again after the session was closed.
#[test]
fn the_serial_tells_a_change_and_a_session_keeps_its_filter() {
    let run = Run::open("serial");
    let moved = |what: &str, act: &dyn Fn()| {
        let before = run.serial();
        act();
        assert_ne!(run.serial(), before, "{what}");
    };
    moved("a candidate", &|| drop(run.prepare(r#"{"text":"O30 & cell(C3)"}"#)));
    moved("the context", &|| drop(run.call(m6h_filter_context, r#"{"working_orbit":30}"#)));
    moved("an applied filter", &|| drop(run.apply(r#"{"text":"O30 & cell(C3)"}"#)));
    let counting = run.serial();
    run.shown();
    assert_ne!(run.serial(), counting, "its evaluation");
    let (still, answer) = (run.serial(), run.filters());
    run.settle();
    assert_eq!((run.serial(), run.filters()), (still, answer));
    let counted = |text: &str| {
        let prepared = run.prepare(text);
        let args = json::object([
            ("predicate", at(&prepared, "candidate/predicate")),
            ("revision", at(&prepared, "revision")),
        ]);
        run.send("filter.preview", &args)
    };
    let sent = counted(r#"{"text":"O34"}"#);
    assert_eq!(list(&run.filters(), "counting").len(), 1);
    moved("a count's end", &|| drop(run.ended(&sent)));
    moved("a turn", &|| run.press());
    moved("the lock", &|| drop(run.done("protection.orbit.set", &parsed(r#"{"orbits":[30]}"#))));

    let filter = at(&run.filters(), "applied/filter/rules");
    let other = Run::open("serial-other");
    assert_eq!(word(&other.filters(), "applied/state"), "none");
    let told = [run.serial(), other.serial()];
    run.reopen();
    assert!(!told.contains(&run.serial()), "an opening never has the serial of another one");
    assert_eq!(at(&run.filters(), "applied/filter/rules"), filter);
    assert_eq!(count(&run.shown(), "shown/work/pieces"), 24);
}

/// `structure.layer` keeps the layer that the solver names, whose places are counted beside the filter, and
/// `structure.compare` tells how far apart two cells are.
#[test]
fn the_structure_rows_answer() {
    let run = Run::open("structure");
    let counts = kernel().layer_counts(2, 1).expect("a layer");
    run.done("structure.layer", &parsed(r#"{"cell":2,"layer":1}"#));
    let filters = run.filters();
    let layer = at(&filters, "layer");
    assert_eq!((count(&layer, "cell"), count(&layer, "layer")), (2, 1));
    let args = json::object([("predicate", at(&layer, "predicate")), ("revision", at(&filters, "revision"))]);
    run.done("filter.preview", &args);
    let counted = list(&run.filters(), "previews").remove(0);
    assert_eq!(count(&counted, "counts/work/pieces"), counts.pieces);
    let receipt = run.done("structure.compare", &parsed(r#"{"cells":[2,599]}"#));
    let command = word(&receipt, "command");
    // SAFETY: a live handle and readable bytes; an absent text has the length 0.
    run.ok(unsafe {
        results::m6h_job_result(run.host, command.as_ptr(), command.len(), ptr::null(), 0, ptr::null(), 0)
    });
    let steps = kernel().compare_cells(2, 599).expect("two cells").steps;
    assert_eq!(at(&run.answer(), "value"), parsed(&format!(r#"{{"cells":[2,599],"steps":{steps}}}"#)));
}

/// Never: a structure row that names no cell or layer of the puzzle does something: the standing layer changes, a
/// comparison answers, or its job stays and no other row runs.
#[test]
fn a_structure_row_without_its_object_does_nothing() {
    let run = Run::open("broken");
    let steps = |cells: [i64; 2]| kernel().compare_cells(cells[0], cells[1]).expect("two cells").steps;
    let compared = |receipt: &Value| {
        let command = word(receipt, "command");
        // SAFETY: a live handle and readable bytes; an absent text has the length 0.
        run.ok(unsafe {
            results::m6h_job_result(run.host, command.as_ptr(), command.len(), ptr::null(), 0, ptr::null(), 0)
        });
        at(&run.answer(), "value")
    };
    for standing in [None, Some([2, 1])] {
        if let Some([cell, layer]) = standing {
            let args = [("cell", Value::Int(cell)), ("layer", Value::Int(layer))];
            run.done("structure.layer", &json::object(args));
        }
        let before = [at(&run.filters(), "layer"), at(&run.filters(), "revision")];
        assert_eq!(before[0] == Value::Null, standing.is_none());
        for (row, args) in [
            ("structure.layer", r#"{"cell":600,"layer":1}"#),
            ("structure.layer", r#"{"cell":-1,"layer":1}"#),
            ("structure.layer", r#"{"cell":2,"layer":99}"#),
            ("structure.layer", r#"{"cell":2,"layer":-1}"#),
            ("structure.layer", r#"{"cell":2}"#),
            ("structure.layer", r#"{"layer":1}"#),
            ("structure.layer", r#"{"cell":"C3","layer":1}"#),
            ("structure.compare", r#"{"cells":[2,600]}"#),
            ("structure.compare", r#"{"cells":[-1,2]}"#),
            ("structure.compare", r#"{"cells":[2]}"#),
            ("structure.compare", r#"{"cells":[2,3,4]}"#),
            ("structure.compare", r#"{"cells":["C3","C4"]}"#),
            ("structure.compare", r#"{}"#),
        ] {
            let ended = run.invoke(row, &parsed(args));
            assert_ne!(at(&ended, "code"), Value::Null, "{row} {args}: {}", ended.canonical());
            assert_eq!([at(&run.filters(), "layer"), at(&run.filters(), "revision")], before, "{row} {args}");
        }
        let cells = [2, 599];
        let args = json::object([("cells", Value::Array(cells.map(Value::Int).to_vec()))]);
        let receipt = run.done("structure.compare", &args);
        assert_eq!(at(&compared(&receipt), "steps"), Value::Int(steps(cells) as i64), "the next row is served");
    }
}

/// Never: a saved layer around a cell counts the state that it was saved in, or showing it makes a turn. (Each row of a
/// filter is a workspace step of the move history, by ADR-D01.14.) Its count is the kernel's own, and it reads and counts
/// as the text of the same layer.
#[test]
fn a_saved_layer_is_of_the_present_places() {
    let run = Run::open("layer");
    let marked = |cell: i64| {
        assert_eq!(count(&run.shown(), "shown/work/pieces"), kernel().layer_counts(cell, 2).unwrap().pieces);
        let (mask, _) = run.mask(APPLIED).unwrap();
        (0..PIECES).filter(|&piece| mask[piece] & 3 == MASK_WORK).collect::<BTreeSet<_>>()
    };
    let turns = || ["after/state", "after/digest"].map(|field| at(run.receipts().last().unwrap(), field));
    let show = |predicate: Value| {
        run.done(
            "filter.preview",
            &json::object([("predicate", predicate.clone()), ("revision", at(&run.filters(), "revision"))]),
        );
        let counted = list(&run.filters(), "previews").remove(0);
        assert_eq!(at(&counted, "predicate"), predicate, "the panel finds the count by it");
        run.done("filter.apply", &json::object([("preview", at(&counted, "preview"))]));
    };
    let start = turns();
    run.apply(r#"{"text":"layer(C1, L2)"}"#);
    assert!(marked(0) == kernel().layer_members(0, 2).unwrap().pieces.into_iter().collect());

    // The key's turn is of cell 1, which keeps every layer around that cell, so the rest is of cell 3.
    let members = kernel().layer_members(2, 2).unwrap().pieces;
    let before = at(&run.filters(), "applied/filter");
    run.done("structure.layer", &parsed(r#"{"cell":2,"layer":2}"#));
    assert_eq!(at(&run.filters(), "applied/filter"), before, "a layer is shown before it is applied");
    assert_eq!(["layer/cell", "layer/layer"].map(|field| count(&run.filters(), field)), [2, 2]);
    show(at(&run.filters(), "layer/predicate"));
    assert_eq!(word(&list(&run.filters(), "applied/filter/rules")[0], "text"), "layer(C3, L2)");
    assert!(marked(2) == members.iter().copied().collect());
    let predicate = at(&run.filters(), "applied/filter/predicate");
    run.done("filter.save", &json::object([("predicate", predicate), ("name", Value::String("second".into()))]));
    run.apply(r#"{"text":"all"}"#);
    assert_eq!(turns(), start, "a display change is a turn");

    run.press();
    let held = occupants(&turned(&run));
    run.settle();
    let now: BTreeSet<usize> = members.iter().map(|&position| held[position]).collect();
    assert!(now != members.iter().copied().collect(), "the turn put other pieces there");
    run.done("filter.load", &json::object([("filter", at(&list(&run.filters(), "saved")[0], "filter"))]));
    show(at(&run.filters(), "draft/predicate"));
    assert!(marked(2) == now, "the layer is of the state that it was saved in");
}

/// With Jumble on a filter is neither counted nor applied, and the panel says why; with Jumble off again it is there again.
#[test]
fn jumble_on_has_no_stored_filter() {
    let run = Run::open("jumble");
    let revision = || at(&run.filters(), "revision");
    run.apply(r#"{"text":"O30 & cell(C3)"}"#);
    run.done("jumble.on", &json::object([("revision", revision())]));
    let needs = "KN5:input.retained_tool_needs_jumble_off";
    let applied = at(&run.filters(), "applied");
    assert_eq!([word(&applied, "state"), word(&applied, "shown/state")], ["unavailable", "unavailable"]);
    assert_eq!(word(&applied, "code"), needs);
    assert_eq!(run.mask(APPLIED), Err(M6H_E_UNAVAILABLE));
    let prepared = run.prepare(r#"{"text":"O30"}"#);
    let args =
        json::object([("predicate", at(&prepared, "candidate/predicate")), ("revision", at(&prepared, "revision"))]);
    assert_eq!(word(&run.invoke("filter.preview", &args), "code"), needs);
    assert_eq!(list(&run.filters(), "previews"), []);
    run.done("jumble.off", &json::object([("revision", revision())]));
    assert_eq!(count(&run.shown(), "shown/work/pieces"), 24);
}
