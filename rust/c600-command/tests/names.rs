//! Integration tests for mathematical names through the public interface of `CommandLayer` (K2, package N1):
//! - `object.copy` in `typed` and `canonical` forms for every object kind (Cell, Orbit, Piece, Position, Slot, Sticker)
//! - Round trip for >= 2,000 objects spread across all 35 orbits, fixed centres, cells, orbits, pieces, positions and slots
//! - 0.4 (`incidence-address-v1`) addresses accepted as input and answered in the present 1.0 form
//! - Bounded neutral `find_names` query (`FIND_LIMIT` + `beyond`)
//! - Every refusal (with its layer error code and typed `NameReason`)
//! - Invariance of state digest, both histories (move + layout), workspace and journal before/after every call
//! - Full coverage with Jumble on (`jumble.on` + pose move)
//! - Lazy one-time table construction and measured build time & memory footprint

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::{
    code, draft_args, object_copy_args, Caller, CanonicalObjectRef, CommandLayer, CompletionKind, CopyForm, Error,
    ExpectedKind, FindResult, HeadlessFrames, Invocation, MemoryStore, NameReason, Object, Overlay, Position,
    Provenance, ResolvedObject, Secret, Shell, Status, Table, FIND_LIMIT, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW,
    OBJECT_COPY_ROW, RECORD_ROW,
};
use c600_jumble::model::{CELL_SLOTS, NP, NS, POLES};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet, ORBITS};
use c600_names::{Kind as NameKind, OldAddressRefusal, Refusal as NameRefusal};

const SECRET: [u8; 32] = [11; 32];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| Arc::new(Kernel::load(&repository().join("assets")).expect("kernel loads")))
        .clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("exact model loads")))
        .clone()
}

fn pinned_menu() -> Menu {
    let context = ctx();
    let base: Vec<Value> = context
        .kplus
        .stab0
        .iter()
        .enumerate()
        .map(|(i, &idx)| {
            let m = context.kplus.matrix(idx, &context.model);
            json::object([
                ("label", Value::String(format!("a4_{i}"))),
                ("matrix", c600_jumble::q5::matrix_json(m)),
            ])
        })
        .collect();
    let rec = json::object([("name", Value::String("A4".into())), ("base", Value::Array(base))]);
    Menu::from_record(&context, &rec).expect("A4 menu builds from exact context")
}

struct AcceptAllProvenance;

impl Provenance for AcceptAllProvenance {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

/// Complete observable state that name queries and `object.copy` must never alter.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LayerSnapshot {
    position: Position,
    state_digest: String,
    workspace_records: Vec<(String, u64, Option<String>)>,
    journal_len: usize,
    working_orbit: Option<usize>,
}

fn snapshot(layer: &CommandLayer) -> LayerSnapshot {
    let records = layer
        .records()
        .iter()
        .map(|(k, v)| (k.clone(), v.version, v.value.as_ref().map(|val| val.payload.canonical())))
        .collect();
    LayerSnapshot {
        position: layer.position(),
        state_digest: layer.revision().digest.clone(),
        workspace_records: records,
        journal_len: layer.store().log.len(),
        working_orbit: layer.working_orbit(),
    }
}

fn new_layer(with_context: bool) -> (CommandLayer, Shell) {
    let k = kernel();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08().with_drafts(),
        Secret::fixed(SECRET),
        MemoryStore::default(),
        "s-names",
        k.solved(),
        ProtectedSet::none(),
    );
    if with_context {
        layer.set_exact_context(ctx()).unwrap();
    }
    (layer, Shell::new(Secret::fixed(SECRET), "shell"))
}

fn copy_via_row(layer: &mut CommandLayer, shell: &mut Shell, object: CanonicalObjectRef, form: CopyForm) -> String {
    let before = snapshot(layer);
    let receipt = shell.invoke(layer, OBJECT_COPY_ROW, object_copy_args(&object, form)).unwrap();
    let Status::Completed(completion) = receipt.status else {
        panic!("expected Completed for object.copy, got {:?}", receipt.status);
    };
    assert_eq!(completion.kind, CompletionKind::App);
    assert_eq!(completion.revision, *layer.revision());
    let result = completion.result.expect("object.copy returns a ResultRef");
    assert_eq!(result.job, None);
    let text = layer.copied_text(&result.digest).expect("copied text stored under result digest").to_owned();
    assert_eq!(snapshot(layer), before, "object.copy must change no state, history or workspace");
    text
}

fn invoke_refused(layer: &mut CommandLayer, shell: &mut Shell, args: Value) -> &'static str {
    let before = snapshot(layer);
    let receipt = shell.invoke(layer, OBJECT_COPY_ROW, args).unwrap();
    let code = receipt.status.code().unwrap_or_else(|| panic!("expected refusal, got {:?}", receipt.status));
    assert_eq!(snapshot(layer), before, "refused object.copy must change nothing");
    code
}

/// Builds a layer with a real move commit, a workspace record write, and a layout-history step so both histories and
/// the workspace are non-empty when invariance is verified.
fn populated_layer() -> (CommandLayer, Shell) {
    let (mut layer, mut shell) = new_layer(true);
    let mut frames = HeadlessFrames::new();
    layer.set_provenance(Box::new(AcceptAllProvenance));

    // 1. Move-history commit (generator 6 = C3(acb))
    let recipe = json::parse(br#"[{"kind":"word","moves":[6]}]"#).unwrap();
    let prev = shell.invoke(&mut layer, "operation.preview", draft_args(&recipe)).unwrap();
    let Status::Running(pid) = prev.status else { panic!("preview failed: {:?}", prev.status) };
    layer.run_jobs();
    frames.present(&mut shell, &mut layer, pid).unwrap();
    let exec = shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(pid as i64))])).unwrap();
    assert!(matches!(exec.status, Status::Committed(_)));

    // 2. Workspace record write (goes on move history too)
    let ws_args = json::object([
        ("record", Value::String("note/test".into())),
        ("payload", Value::String("hello".into())),
        ("provenance", Value::String("{}".into())),
    ]);
    let ws = shell.invoke(&mut layer, RECORD_ROW, ws_args).unwrap();
    assert!(matches!(ws.status, Status::Completed(_)));

    // 3. Layout-history step via a stored layout-undo workspace row (`keymap.name`) served by an overlay
    layer
        .serve_row("keymap.name", Overlay { module: "tools/layout".into(), entry: "name".into() })
        .unwrap();
    let layout_args = json::object([
        ("keymap", Value::String("k1".into())),
        ("name", Value::String("custom".into())),
    ]);
    let lr = shell.invoke(&mut layer, "keymap.name", layout_args).unwrap();
    let Status::Running(job_id) = lr.status else { panic!("layout row failed: {:?}", lr.status) };
    let job = layer.take_program_job().expect("layout program job");
    let mut records = std::collections::BTreeMap::new();
    records.insert(
        "layout/keymap".to_owned(),
        c600_command::RecordValue { payload: Value::String("custom".into()), provenance: "{}".into() },
    );
    let done = layer
        .finish_program_job_with(
            job.job,
            Ok(c600_command::JobOutput { value: Value::Null, views: Vec::new(), records }),
        )
        .unwrap();
    assert!(matches!(done.status, Status::Completed(_)));
    assert_eq!(job.job, job_id);

    // Verify both histories and workspace are non-empty!
    let pos = layer.position();
    assert!(pos.moves.undo >= 2);
    assert_eq!(pos.layout.undo, 1);
    assert!(layer.records().contains_key("note/test"));
    assert!(layer.records().contains_key("layout/keymap"));
    (layer, shell)
}

#[test]
fn object_copy_both_forms_for_every_kind_and_invariance() {
    let (mut layer, mut shell) = populated_layer();
    let model = layer.revision().identity.clone();
    let before_all = snapshot(&layer);

    let cases: &[(Object, String, &str)] = &[
        (Object::Cell(13), "C14".to_owned(), "C14"),
        (Object::Orbit(30), "O30".to_owned(), "O30"),
        (Object::Piece(1000), format!("Magic600.Piece|corner-letters-v1|{model}|O30.C3.bad"), "piece 1000"),
        (Object::Position(1000), format!("Magic600.Position|corner-letters-v1|{model}|@O30.C3.bad"), "position 1000"),
        (Object::Slot(8577), format!("Magic600.Slot|corner-letters-v1|{model}|@O30.C3.bad:C20"), "slot 8577"),
        (Object::Sticker(8577), "O30.C3.bad:C20".to_owned(), "sticker 8577"),
        // Fixed cell centres too
        (Object::Piece(4670), format!("Magic600.Piece|corner-letters-v1|{model}|C14.0"), "piece 4670"),
        (Object::Position(4670), format!("Magic600.Position|corner-letters-v1|{model}|@C14.0"), "position 4670"),
        (Object::Slot(5629), format!("Magic600.Slot|corner-letters-v1|{model}|@C14.0:C14"), "slot 5629"),
        (Object::Sticker(5629), "C14.0:C14".to_owned(), "sticker 5629"),
    ];

    for (object, expected_typed, expected_canon) in cases {
        // Without explicit model pin
        let typed = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(*object), CopyForm::Typed);
        let canon = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(*object), CopyForm::Canonical);
        assert_eq!(typed, *expected_typed, "typed form for {object:?}");
        assert_eq!(canon, *expected_canon, "canonical form for {object:?}");

        // With explicit matching model pin
        let typed_pinned =
            copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::for_model(*object, &model), CopyForm::Typed);
        assert_eq!(typed_pinned, *expected_typed, "pinned typed form for {object:?}");
    }

    // Retry idempotency & command-ID reuse refusal
    let args1 = object_copy_args(&CanonicalObjectRef::of(Object::Piece(1000)), CopyForm::Typed);
    let args2 = object_copy_args(&CanonicalObjectRef::of(Object::Piece(1001)), CopyForm::Typed);
    let inv = shell.prepare(&layer, OBJECT_COPY_ROW, args1.clone()).unwrap();
    let r1 = shell.send(&mut layer, inv.clone());
    let r2 = shell.send(&mut layer, inv.clone());
    assert_eq!(r1, r2);
    let reused = Invocation { args: args2, ..inv };
    let r3 = shell.send(&mut layer, reused);
    assert_eq!(r3.status.code(), Some(code::COMMAND_ID_REUSED));

    assert_eq!(snapshot(&layer), before_all);
}

#[test]
fn round_trip_over_2000_objects_spread_across_all_orbits() {
    let (mut layer, mut shell) = new_layer(true);
    let exact = ctx();
    let model = &exact.model;
    let before = snapshot(&layer);

    let mut total = 0usize;
    let mut orbits_seen = BTreeSet::new();

    // 1. 60 cells (spread across 0..600)
    for cell in (0..POLES).step_by(10) {
        let obj = Object::Cell(cell);
        let copied = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(obj), CopyForm::Typed);
        let read_exact = layer.read_object(&copied, ExpectedKind::Cell).unwrap();
        let read_any = layer.read_object(&copied, ExpectedKind::Any).unwrap();
        let found = layer.find_names(&copied).unwrap();
        assert_eq!(read_exact.object, obj);
        assert_eq!(read_any, read_exact);
        assert_eq!(found, FindResult { matches: vec![read_exact], limit: FIND_LIMIT, beyond: 0 });
        total += 1;
    }

    // 2. All 35 orbits
    for orbit in 0..ORBITS {
        let obj = Object::Orbit(orbit);
        let copied = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(obj), CopyForm::Typed);
        let read_exact = layer.read_object(&copied, ExpectedKind::Orbit).unwrap();
        let found = layer.find_names(&copied).unwrap();
        assert_eq!(read_exact.object, obj);
        assert_eq!(found.matches, vec![read_exact]);
        assert_eq!(found.beyond, 0);
        total += 1;
    }

    // 3. Collect 25 pieces from EVERY moving orbit (35 * 25 = 875 pieces) plus 25 fixed centres = 900 places.
    // For each place, round-trip Piece, Position AND a hosting Slot -> 900 * 3 = 2,700 objects!
    let mut by_orbit: Vec<Vec<usize>> = vec![Vec::new(); ORBITS + 1]; // index 35 = centres
    for id in 0..NP {
        let bucket = usize::try_from(model.orbit_id[id]).unwrap_or(ORBITS);
        if by_orbit[bucket].len() < 25 {
            by_orbit[bucket].push(id);
        }
    }
    for (bucket, ids) in by_orbit.iter().enumerate() {
        assert_eq!(ids.len(), 25, "orbit bucket {bucket} should have at least 25 pieces");
        for &id in ids {
            if bucket < ORBITS {
                orbits_seen.insert(bucket);
            }
            // Piece
            let p_obj = Object::Piece(id);
            let p_addr = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(p_obj), CopyForm::Typed);
            let p_read = layer.read_object(&p_addr, ExpectedKind::Piece).unwrap();
            assert_eq!(p_read.object, p_obj);
            assert_eq!(p_read.address, p_addr);
            assert!(!p_read.from_old_edition);
            assert_eq!(layer.read_object(&p_read.typed, ExpectedKind::Piece).unwrap(), p_read);
            assert_eq!(layer.find_names(&p_addr).unwrap().matches, vec![p_read]);
            total += 1;

            // Position
            let pos_obj = Object::Position(id);
            let pos_addr = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(pos_obj), CopyForm::Typed);
            let pos_read = layer.read_object(&pos_addr, ExpectedKind::Position).unwrap();
            assert_eq!(pos_read.object, pos_obj);
            assert_eq!(pos_read.address, pos_addr);
            assert_eq!(layer.find_names(&pos_addr).unwrap().matches, vec![pos_read]);
            total += 1;

            // Slot (first hosting cell)
            let cell = usize::from(model.hosts(id)[0]);
            let slot = (cell * CELL_SLOTS..(cell + 1) * CELL_SLOTS)
                .find(|&s| model.slot_piece[s] as usize == id)
                .unwrap();
            let s_obj = Object::Slot(slot);
            let s_addr = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(s_obj), CopyForm::Typed);
            let s_read = layer.read_object(&s_addr, ExpectedKind::Slot).unwrap();
            assert_eq!(s_read.object, s_obj);
            assert_eq!(s_read.address, s_addr);
            assert_eq!(layer.find_names(&s_addr).unwrap().matches, vec![s_read]);
            total += 1;
        }
    }

    assert_eq!(orbits_seen.len(), ORBITS, "must cover all 35 orbits");
    assert!(total >= 2_795, "round-tripped {total} objects (requirement: >= 2,000)");
    assert_eq!(snapshot(&layer), before);
}

#[test]
fn working_orbit_controls_short_forms_only() {
    let (mut layer, _shell) = new_layer(true);

    // Without a working orbit, short forms are refused and never guessed.
    assert_eq!(layer.working_orbit(), None);
    let err = layer.read_object("C3.bad", ExpectedKind::Piece).unwrap_err();
    assert_eq!(err.error.code, code::NAMED_OBJECT_INVALID);
    assert_eq!(err.reason, NameReason::Name(NameRefusal::NoWorkingOrbit));
    assert_eq!(
        layer.read_object("@C3.bad", ExpectedKind::Position).unwrap_err().reason,
        NameReason::Name(NameRefusal::NoWorkingOrbit)
    );
    assert_eq!(
        layer.read_object("@C3.bad:C20", ExpectedKind::Slot).unwrap_err().reason,
        NameReason::Name(NameRefusal::NoWorkingOrbit)
    );
    assert_eq!(
        layer.find_names("C3.bad").unwrap_err().reason,
        NameReason::Name(NameRefusal::NoWorkingOrbit)
    );

    // Setting working orbit to O30 resolves C3.bad to piece 1000.
    layer.set_working_orbit(Some(30)).unwrap();
    assert_eq!(layer.working_orbit(), Some(30));
    let before = snapshot(&layer);
    let r30 = layer.read_object("C3.bad", ExpectedKind::Piece).unwrap();
    assert_eq!(r30.object, Object::Piece(1000));
    assert_eq!(r30.typed, "O30.C3.bad");
    assert_eq!(layer.read_object("@C3.bad", ExpectedKind::Position).unwrap().object, Object::Position(1000));
    assert_eq!(layer.read_object("@C3.bad:C20", ExpectedKind::Slot).unwrap().object, Object::Slot(8577));
    assert_eq!(layer.find_names("C3.bad").unwrap().matches[0].object, Object::Piece(1000));
    assert_eq!(snapshot(&layer), before);

    // Changing working orbit to O05 resolves the same short form to piece 932, while full names stay unchanged.
    layer.set_working_orbit(Some(5)).unwrap();
    assert_eq!(layer.read_object("C3.bad", ExpectedKind::Piece).unwrap().object, Object::Piece(932));
    assert_eq!(layer.read_object("O30.C3.bad", ExpectedKind::Piece).unwrap().object, Object::Piece(1000));

    // A copied address missing its orbit is still refused even when a working orbit is set!
    let bad_addr = format!("Magic600.Piece|corner-letters-v1|{}|C3.bad", layer.revision().identity);
    assert_eq!(
        layer.read_object(&bad_addr, ExpectedKind::Piece).unwrap_err().reason,
        NameReason::Name(NameRefusal::NoWorkingOrbit)
    );

    // Clearing working orbit makes short forms refused again.
    layer.set_working_orbit(None).unwrap();
    assert_eq!(
        layer.read_object("C3.bad", ExpectedKind::Piece).unwrap_err().reason,
        NameReason::Name(NameRefusal::NoWorkingOrbit)
    );

    // Out-of-range working orbit is refused.
    assert_eq!(layer.set_working_orbit(Some(ORBITS)).unwrap_err().code, code::NAMED_OBJECT_INVALID);
}

#[test]
fn old_04_addresses_accepted_and_answered_in_present_form() {
    let (layer, _shell) = new_layer(true);
    let before = snapshot(&layer);

    let fixture_path = repository().join("rust/c600-names/tests/old_addresses_04.json");
    let doc = json::parse(&std::fs::read(fixture_path).expect("0.4 fixture")).expect("valid JSON");
    let entries = doc.get("entries").and_then(Value::as_array).expect("entries array");
    assert!(entries.len() >= 100);

    for entry in entries {
        let kind_str = entry.get("kind").and_then(Value::as_str).unwrap();
        let id = entry.get("id").and_then(Value::as_i64).unwrap() as usize;
        let addr_04 = entry.get("address").and_then(Value::as_str).unwrap();
        let (expected_obj, expected_kind, wrong_kind) = match kind_str {
            "Piece" => (Object::Piece(id), ExpectedKind::Piece, ExpectedKind::Position),
            "Position" => (Object::Position(id), ExpectedKind::Position, ExpectedKind::Piece),
            "Slot" => (Object::Slot(id), ExpectedKind::Slot, ExpectedKind::Position),
            other => panic!("unexpected kind {other}"),
        };

        // Specific kind
        let resolved = layer.read_object(addr_04, expected_kind).unwrap();
        assert_eq!(resolved.object, expected_obj);
        assert!(resolved.from_old_edition);
        assert!(resolved.address.contains("|corner-letters-v1|"), "answered in present 1.0 form: {}", resolved.address);
        // Any kind & Find
        assert_eq!(layer.read_object(addr_04, ExpectedKind::Any).unwrap(), resolved);
        assert_eq!(layer.find_names(addr_04).unwrap(), FindResult { matches: vec![resolved.clone()], limit: FIND_LIMIT, beyond: 0 });
        // The answered 1.0 address round-trips back to the exact same object (now with from_old_edition = false)
        let round = layer.read_object(&resolved.address, expected_kind).unwrap();
        assert_eq!(round.object, expected_obj);
        assert!(!round.from_old_edition);
        assert_eq!(round.address, resolved.address);
        assert_eq!(round.display, resolved.display);
        assert_eq!(round.typed, resolved.typed);
        assert_eq!(round.canonical, resolved.canonical);
        // Wrong kind refuses the 0.4 address
        let wrong = layer.read_object(addr_04, wrong_kind).unwrap_err();
        assert_eq!(wrong.error.code, code::NAMED_OBJECT_INVALID);
        assert!(matches!(wrong.reason, NameReason::Name(NameRefusal::WrongKind { .. })));
    }

    // 0.4 address into Cell/Orbit reader is refused
    let sample_04 = entries[0].get("address").and_then(Value::as_str).unwrap();
    assert_eq!(layer.read_object(sample_04, ExpectedKind::Cell).unwrap_err().reason, NameReason::Name(NameRefusal::NotACell));
    assert_eq!(layer.read_object(sample_04, ExpectedKind::Orbit).unwrap_err().reason, NameReason::Name(NameRefusal::NotAnOrbit));

    assert_eq!(snapshot(&layer), before);
}

#[test]
fn every_refusal_for_copy_read_and_find() {
    // 1. Without exact model context: row_not_built everywhere, and tables are NOT built.
    let (mut bare, mut bare_shell) = new_layer(false);
    assert_eq!(bare.availability(OBJECT_COPY_ROW).unwrap_err().code, code::ROW_NOT_BUILT);
    assert_eq!(
        invoke_refused(
            &mut bare,
            &mut bare_shell,
            object_copy_args(&CanonicalObjectRef::of(Object::Cell(0)), CopyForm::Typed)
        ),
        code::ROW_NOT_BUILT
    );
    let err = bare.read_object("C1", ExpectedKind::Cell).unwrap_err();
    assert_eq!(err.error.code, code::ROW_NOT_BUILT);
    assert_eq!(err.reason, NameReason::NotReady);
    assert_eq!(bare.find_names("C1").unwrap_err().reason, NameReason::NotReady);
    assert!(!bare.names_ready());

    // 2. With context installed
    let (mut layer, mut shell) = populated_layer();
    let model = layer.revision().identity.clone();
    let other_model = "0".repeat(64);
    let before = snapshot(&layer);

    // object.copy availability and availability_for checks
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    let valid_args = object_copy_args(&CanonicalObjectRef::of(Object::Cell(0)), CopyForm::Typed);
    assert!(layer.availability_for(OBJECT_COPY_ROW, &valid_args).is_ok());
    let bad_form_args = json::object([
        ("object", CanonicalObjectRef::of(Object::Cell(0)).to_json()),
        ("form", Value::String("short".into())),
    ]);
    assert_eq!(layer.availability_for(OBJECT_COPY_ROW, &bad_form_args).unwrap_err().code, code::ARGUMENT_FORM);

    // Unexpected argument blocks (inputs) on object.copy are refused with ARGUMENT_FORM
    let inv_inputs = shell.prepare(&layer, OBJECT_COPY_ROW, valid_args).unwrap();
    let r_inputs = layer.invoke_with_inputs(&Caller::Shell, inv_inputs, vec![b"{}".to_vec()]);
    assert_eq!(r_inputs.status.code(), Some(code::ARGUMENT_FORM));

    // Runtime caller is refused object.copy (Kind::App, KN5.15)
    let rt_inv = Invocation {
        command: "run1/1".into(),
        row: OBJECT_COPY_ROW.into(),
        args: object_copy_args(&CanonicalObjectRef::of(Object::Cell(0)), CopyForm::Typed),
        token: None,
        epoch: layer.revision().epoch,
        budget: None,
    };
    let rt_receipt = layer.invoke(&Caller::Runtime { run: "run1".into() }, rt_inv);
    assert_eq!(rt_receipt.status.code(), Some(code::COMMIT_ROW_REFUSED));

    // Wrong epoch
    let bad_epoch = Invocation {
        command: "shell/bad-epoch".into(),
        row: OBJECT_COPY_ROW.into(),
        args: object_copy_args(&CanonicalObjectRef::of(Object::Cell(0)), CopyForm::Typed),
        token: None,
        epoch: layer.revision().epoch + 99,
        budget: None,
    };
    assert_eq!(layer.invoke(&Caller::Shell, bad_epoch).status.code(), Some(code::EPOCH_CHANGED));

    // Malformed arguments
    for bad_args in [
        json::object([]),
        json::object([("object", CanonicalObjectRef::of(Object::Cell(0)).to_json()), ("form", Value::String("display".into()))]),
        json::object([("object", Value::String("C1".into())), ("form", Value::String("typed".into()))]),
        json::object([("object", json::object([("kind", Value::String("vertex".into())), ("id", Value::Int(0))])), ("form", Value::String("typed".into()))]),
        json::object([("object", json::object([("kind", Value::String("cell".into())), ("id", Value::String("0".into()))])), ("form", Value::String("typed".into()))]),
        json::object([("object", json::object([("kind", Value::String("cell".into())), ("id", Value::Int(0)), ("extra", Value::Int(1))])), ("form", Value::String("typed".into()))]),
        json::object([("object", json::object([("kind", Value::String("cell".into())), ("id", Value::Int(0)), ("model", Value::String("".into()))])), ("form", Value::String("typed".into()))]),
    ] {
        assert_eq!(invoke_refused(&mut layer, &mut shell, bad_args), code::ARGUMENT_FORM);
    }

    // Object of another model
    assert_eq!(
        invoke_refused(
            &mut layer,
            &mut shell,
            object_copy_args(&CanonicalObjectRef::for_model(Object::Piece(1000), &other_model), CopyForm::Typed)
        ),
        c600_kernel::codes::IDENTITY_MISMATCH
    );

    // Nonexistent objects (out-of-range id for every kind + negative id)
    for bad_obj in [
        Object::Cell(POLES),
        Object::Orbit(ORBITS),
        Object::Piece(NP),
        Object::Position(NP),
        Object::Slot(NS),
        Object::Sticker(NS),
    ] {
        assert_eq!(
            invoke_refused(&mut layer, &mut shell, object_copy_args(&CanonicalObjectRef::of(bad_obj), CopyForm::Typed)),
            code::NAMED_OBJECT_INVALID
        );
    }
    assert_eq!(
        invoke_refused(
            &mut layer,
            &mut shell,
            json::object([
                ("object", json::object([("kind", Value::String("piece".into())), ("id", Value::Int(-1))])),
                ("form", Value::String("typed".into())),
            ])
        ),
        code::NAMED_OBJECT_INVALID
    );

    // Reading back & Find refusals
    layer.set_working_orbit(Some(30)).unwrap();
    let too_long = "A".repeat(300);
    let read_cases: &[(&str, ExpectedKind, &'static str, NameReason)] = &[
        ("", ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::Empty)),
        (&too_long, ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::TooLong)),
        ("С3", ExpectedKind::Cell, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::NotPlain)),
        ("C013", ExpectedKind::Cell, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::CellZero)),
        ("C601", ExpectedKind::Cell, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::CellRange)),
        ("O35", ExpectedKind::Orbit, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::NotAnOrbit)),
        ("C3", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::CellAlone)),
        ("O30.C14.0", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::CentreWithOrbit)),
        ("C3.aaa", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::CornerTwice)),
        ("C3.ba", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::LetterCount { orbit: 30, letters: 3 })),
        ("O04.C3.bad", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::NoSuchOrder { orbit: 4, twin: true })),
        ("@C3.bad:C4", ExpectedKind::Slot, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::NotOnCell(3))),
        ("C3.bad:C20", ExpectedKind::Any, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::Sticker)),
        ("@C3.bad", ExpectedKind::Piece, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::WrongKind { wanted: NameKind::Piece, found: NameKind::Position })),
        ("C3.bad", ExpectedKind::Position, code::NAMED_OBJECT_INVALID, NameReason::Name(NameRefusal::WrongKind { wanted: NameKind::Position, found: NameKind::Piece })),
        ("C3(acb)", ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::NotAName)),
        ("[5, 6]", ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::NotAName)),
        ("Magic600.Piece|corner-letters-v1|only-three", ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::AddressParts)),
        ("Magic600.Vertex|corner-letters-v1|m|x", ExpectedKind::Any, code::ARGUMENT_FORM, NameReason::Name(NameRefusal::AddressKind)),
    ];
    for (text, kind, expected_code, expected_reason) in read_cases {
        let err = layer.read_object(text, *kind).unwrap_err();
        assert_eq!(err.error.code, *expected_code, "code for `{text}` ({kind:?})");
        assert_eq!(err.reason, *expected_reason, "reason for `{text}` ({kind:?})");
    }

    // Stale edition, wrong model, disagreeing kind, non-exact address (1.0)
    let stale_ed = format!("Magic600.Piece|corner-letters-v2|{model}|O30.C3.bad");
    assert_eq!(
        layer.read_object(&stale_ed, ExpectedKind::Any).unwrap_err(),
        c600_command::NameReadError {
            error: Error::new(c600_kernel::codes::IDENTITY_MISMATCH, "another naming edition: corner-letters-v2"),
            reason: NameReason::Name(NameRefusal::OtherEdition("corner-letters-v2".into())),
        }
    );
    let wrong_m = format!("Magic600.Piece|corner-letters-v1|{other_model}|O30.C3.bad");
    assert_eq!(layer.read_object(&wrong_m, ExpectedKind::Any).unwrap_err().error.code, c600_kernel::codes::IDENTITY_MISMATCH);
    assert_eq!(layer.read_object(&wrong_m, ExpectedKind::Any).unwrap_err().reason, NameReason::Name(NameRefusal::OtherModel));

    let disagrees = format!("Magic600.Piece|corner-letters-v1|{model}|@O30.C3.bad");
    assert_eq!(
        layer.read_object(&disagrees, ExpectedKind::Any).unwrap_err().reason,
        NameReason::Name(NameRefusal::AddressDisagrees { says: NameKind::Piece, name: NameKind::Position })
    );
    let non_exact = format!("Magic600.Piece|corner-letters-v1|{model}|O30.C20.cad");
    assert_eq!(layer.read_object(&non_exact, ExpectedKind::Any).unwrap_err().reason, NameReason::Name(NameRefusal::AddressNotExact));

    // 0.4 address refusals: wrong model, partial parts, bad witness, unknown pole, unknown witness, control char
    let old_wrong_model = format!("Magic600.Position|incidence-address-v1|{other_model}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T");
    let err_04m = layer.read_object(&old_wrong_model, ExpectedKind::Any).unwrap_err();
    assert_eq!(err_04m.error.code, c600_kernel::codes::IDENTITY_MISMATCH);
    assert_eq!(err_04m.reason, NameReason::OldAddress(OldAddressRefusal::OtherModel));

    let old_partial = format!("Magic600.Position|incidence-address-v1|{model}");
    assert_eq!(
        layer.read_object(&old_partial, ExpectedKind::Any).unwrap_err().reason,
        NameReason::OldAddress(OldAddressRefusal::AddressParts)
    );
    let old_bad_witness = format!("Magic600.Position|incidence-address-v1|{model}|only-two / parts");
    assert_eq!(
        layer.read_object(&old_bad_witness, ExpectedKind::Any).unwrap_err().reason,
        NameReason::OldAddress(OldAddressRefusal::WitnessParts)
    );
    let old_bad_pole = format!("Magic600.Position|incidence-address-v1|{model}|⟨9,9,9,9⟩ / 2S·16C·1 / u1: T⁻¹ H T");
    assert_eq!(
        layer.read_object(&old_bad_pole, ExpectedKind::Any).unwrap_err().reason,
        NameReason::OldAddress(OldAddressRefusal::UnknownPole)
    );
    let old_bad_region = format!("Magic600.Position|incidence-address-v1|{model}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / nonsense");
    assert_eq!(
        layer.read_object(&old_bad_region, ExpectedKind::Any).unwrap_err().reason,
        NameReason::OldAddress(OldAddressRefusal::UnknownWitness)
    );
    let old_ctrl = format!("Magic600.Position|incidence-address-v1|{model}|bad\nline");
    assert_eq!(
        layer.read_object(&old_ctrl, ExpectedKind::Any).unwrap_err().reason,
        NameReason::OldAddress(OldAddressRefusal::ControlChar)
    );

    // Restore working orbit to None to compare with `before`
    layer.set_working_orbit(None).unwrap();
    assert_eq!(snapshot(&layer), before);
}

#[test]
fn layer_in_jumbling_copies_reads_and_finds_without_mutating() {
    let k = kernel();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08().with_drafts(),
        Secret::fixed(SECRET),
        MemoryStore::default(),
        "s-jumble",
        k.solved(),
        ProtectedSet::none(),
    );
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    // Pinning the twist menu alone provides the exact Context to names (no extra `set_exact_context` needed!).
    let menu = pinned_menu();
    let (set_id, order_id) = (menu.identity.clone(), menu.order.clone());
    layer.pin_menu(ctx(), menu).unwrap();
    assert!(!layer.names_ready(), "pin_menu must not build names eagerly");

    // Enter Jumble on and apply a real pose move (item 1 at cap 0)
    let rev = layer.revision().to_json();
    let enter = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
    assert!(matches!(enter.status, Status::Committed(_)));
    assert_eq!(layer.revision().mode, JUMBLE_ON_MODE);
    assert!(layer.jumbled().is_some());

    let binding = Binding {
        request: wire::menu_request(&set_id, &order_id, 1),
        cap: 0,
        operation: Operation::MenuDirect,
        menu: Some(MenuPin { set: set_id, order: order_id }),
    };
    let Value::Object(mut fields) = binding.to_json() else { panic!("binding is an object") };
    let cap = fields.remove("cap").expect("binding has cap");
    let twist_args = json::object([
        ("cap", cap),
        ("letter", Value::Object(fields)),
        ("revision", layer.revision().to_json()),
    ]);
    let moved = shell.invoke(&mut layer, JUMBLE_TWIST_ROW, twist_args).unwrap();
    assert!(matches!(moved.status, Status::Committed(_)));
    assert_eq!(layer.revision().mode, JUMBLE_ON_MODE);

    // Still lazy before first name operation!
    assert!(!layer.names_ready());
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    assert!(!layer.names_ready());

    layer.set_working_orbit(Some(30)).unwrap();
    let before = snapshot(&layer);

    // Copy, read back (1.0 + short + 0.4), and find while Jumble is ON
    let model = layer.revision().identity.clone();
    let p_typed = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(Object::Piece(1000)), CopyForm::Typed);
    assert!(layer.names_ready());
    assert_eq!(p_typed, format!("Magic600.Piece|corner-letters-v1|{model}|O30.C3.bad"));
    assert_eq!(
        copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(Object::Piece(1000)), CopyForm::Canonical),
        "piece 1000"
    );
    assert_eq!(layer.read_object(&p_typed, ExpectedKind::Piece).unwrap().object, Object::Piece(1000));
    assert_eq!(layer.read_object("C3.bad", ExpectedKind::Piece).unwrap().object, Object::Piece(1000));
    assert_eq!(layer.find_names("@C3.bad:C20").unwrap().matches[0].object, Object::Slot(8577));

    let addr_04 = format!(
        "Magic600.Position|incidence-address-v1|{model}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T"
    );
    let r04 = layer.read_object(&addr_04, ExpectedKind::Position).unwrap();
    assert_eq!(r04.object, Object::Position(1000));
    assert!(r04.from_old_edition);
    assert_eq!(r04.address, format!("Magic600.Position|corner-letters-v1|{model}|@O30.C3.bad"));

    // Pose digest, mode, histories, workspace and journal are completely unchanged!
    assert_eq!(layer.revision().mode, JUMBLE_ON_MODE);
    assert_eq!(snapshot(&layer), before);
}

#[test]
fn find_result_bounding_preserves_neutral_order_and_counts_beyond() {
    let (layer, _shell) = new_layer(true);
    let all: Vec<ResolvedObject> = (0..100)
        .map(|cell| layer.read_object(&format!("C{}", cell + 1), ExpectedKind::Cell).unwrap())
        .collect();
    let bounded = FindResult::bounded(all.clone(), FIND_LIMIT);
    assert_eq!(bounded.limit, FIND_LIMIT);
    assert_eq!(bounded.matches.len(), FIND_LIMIT);
    assert_eq!(bounded.beyond, 100 - FIND_LIMIT);
    // Exact neutral order preserved, no ranking.
    assert_eq!(bounded.matches, all[..FIND_LIMIT]);
}

#[test]
fn lazy_once_build_and_measured_time_and_memory() {
    let (mut layer, mut shell) = new_layer(true);

    // Not built after creation, set_exact_context, availability check, or pre-table refusals
    assert!(!layer.names_ready());
    assert_eq!(layer.names_memory_bytes(), 0);
    assert!(layer.availability(OBJECT_COPY_ROW).is_ok());
    assert!(!layer.names_ready());
    let wrong_model = "0".repeat(64);
    assert_eq!(
        invoke_refused(
            &mut layer,
            &mut shell,
            object_copy_args(&CanonicalObjectRef::for_model(Object::Piece(1000), &wrong_model), CopyForm::Typed)
        ),
        c600_kernel::codes::IDENTITY_MISMATCH
    );
    assert!(!layer.names_ready(), "wrong-model refusal must not trigger lazy build");

    // First real use builds the 1.0 names tables once
    let t0 = Instant::now();
    let _ = copy_via_row(&mut layer, &mut shell, CanonicalObjectRef::of(Object::Piece(1000)), CopyForm::Typed);
    let first_build = t0.elapsed();
    assert!(layer.names_ready());
    let mem_base = layer.names_memory_bytes();
    assert!(mem_base > 0);

    // Subsequent calls reuse the built table
    let t1 = Instant::now();
    for id in 0..100 {
        let _ = layer.read_object(&format!("C{}", id + 1), ExpectedKind::Cell).unwrap();
    }
    let reuse_100 = t1.elapsed();
    assert_eq!(layer.names_memory_bytes(), mem_base, "no rebuild or growth on repeated 1.0 lookups");

    // First 0.4 address builds the 0.4 tables lazily once
    let model = layer.revision().identity.clone();
    let addr_04 = format!(
        "Magic600.Position|incidence-address-v1|{model}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T"
    );
    let t2 = Instant::now();
    let _ = layer.read_object(&addr_04, ExpectedKind::Position).unwrap();
    let first_04 = t2.elapsed();
    let mem_with_04 = layer.names_memory_bytes();
    assert!(mem_with_04 > mem_base);

    let t3 = Instant::now();
    let _ = layer.read_object(&addr_04, ExpectedKind::Position).unwrap();
    let reuse_04 = t3.elapsed();
    assert_eq!(layer.names_memory_bytes(), mem_with_04);

    eprintln!(
        "MEASURED_NAMES first_1_0_ms={:.3} reuse_100_ms={:.3} mem_1_0_bytes={} first_0_4_ms={:.3} reuse_0_4_ms={:.3} mem_with_0_4_bytes={}",
        first_build.as_secs_f64() * 1000.0,
        reuse_100.as_secs_f64() * 1000.0,
        mem_base,
        first_04.as_secs_f64() * 1000.0,
        reuse_04.as_secs_f64() * 1000.0,
        mem_with_04,
    );
}
