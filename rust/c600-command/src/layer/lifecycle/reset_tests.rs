use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding as Press, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet};

use super::WAY_CALLS;
use crate::jumble::{JUMBLE_ON_ROW, JUMBLE_TWIST_ROW};
use crate::receipt::Status;
use crate::store::MemoryStore;
use crate::table::Table;
use crate::token::Secret;
use crate::{CommandLayer, HeadlessFrames, Shell};

const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";

fn jumbled_layer() -> (CommandLayer<MemoryStore>, Shell, Arc<Context>, Menu, Vec<Value>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kernel = Arc::new(Kernel::load(&root.join("assets")).expect("kernel loads"));
    let ctx = Arc::new(Context::load(&root.join("assets")).expect("exact loads"));
    let fixture = json::parse(&std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu = Menu::from_record(&ctx, fixture.get("menu").unwrap()).unwrap();
    let menu2 = Menu::from_record(&ctx, fixture.get("menu").unwrap()).unwrap();
    let records = fixture.get("journal").unwrap().get("records").unwrap().as_array().unwrap().to_vec();
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08().with_drafts(),
        Secret::fixed([7u8; 32]),
        MemoryStore::default(),
        "reset-test",
        kernel.solved(),
        ProtectedSet::none(),
    );
    layer.pin_menu(ctx.clone(), menu).unwrap();
    let shell = Shell::new(Secret::fixed([7u8; 32]), "shell");
    (layer, shell, ctx, menu2, records)
}

/// Must never happen: a Jumbling reset with a locked orbit (and an open timer) computes the way back more than once.
#[test]
fn jumbling_reset_with_locked_orbit_and_open_timer_computes_way_once() {
    let (mut layer, mut shell, ctx, menu, records) = jumbled_layer();
    let rev = layer.revision().to_json();
    let entered = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
    assert!(matches!(entered.status, Status::Committed(_)), "{:?}", entered.status);

    // Apply a 4-twist commutator [t0, t1, t0^-1, t1^-1] on two distinct caps so most orbits return home
    // while the puzzle stays unsolved, allowing a locked orbit whose pieces are already home.
    let t0 = Twist::from_record(&ctx, &records[0]).unwrap();
    let t1 = records
        .iter()
        .map(|r| Twist::from_record(&ctx, r).unwrap())
        .find(|t| t.grip != t0.grip)
        .unwrap();
    let inv = |t: &Twist| Twist::new(&ctx, t.grip, c600_jumble::q5::transpose(&t.matrix)).unwrap();
    let seq = [t0.clone(), t1.clone(), inv(&t0), inv(&t1)];
    for twist in &seq {
        let items = menu.for_cap(&ctx, twist.grip).unwrap();
        let index = items.iter().position(|item| item.matrix == twist.matrix).unwrap();
        let press = Press {
            request: wire::menu_request(SET, ORDER, index as u64),
            cap: twist.grip as u32,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
        };
        let Value::Object(mut letter) = press.to_json() else { panic!() };
        let cap = letter.remove("cap").unwrap();
        let rev = layer.revision().to_json();
        let moved = shell
            .invoke(
                &mut layer,
                JUMBLE_TWIST_ROW,
                json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", rev)]),
            )
            .unwrap();
        assert!(matches!(moved.status, Status::Committed(_)), "{:?}", moved.status);
    }

    // Lock an orbit that this commutator left at home so reset is allowed under the lock.
    let mut locked = false;
    for orbit in 0..35i64 {
        let r = shell
            .invoke(
                &mut layer,
                "protection.orbit.set",
                json::object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))]),
            )
            .unwrap();
        assert!(
            matches!(r.status, Status::Committed(_) | Status::Completed(_)),
            "protection.orbit.set orbit={orbit}: {:?}",
            r.status
        );
        if layer.may_reset(true).is_ok() {
            locked = true;
            break;
        }
    }
    assert!(locked, "expected at least one unaffected orbit to lock");

    let started = shell.invoke(&mut layer, "session.timer.start", json::object([])).unwrap();
    assert!(matches!(started.status, Status::Completed(_)), "{:?}", started.status);
    assert!(layer.timer_open());

    let session = layer.revision().session.clone();
    WAY_CALLS.store(0, Ordering::SeqCst);
    let reset = shell
        .invoke(
            &mut layer,
            "session.reset",
            json::object([("session", Value::String(session)), ("confirm", Value::Bool(true))]),
        )
        .unwrap();
    assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
    let calls = WAY_CALLS.load(Ordering::SeqCst);
    assert_eq!(calls, 1, "expected 1 way-back calculation on locked-orbit Jumbling reset, got {calls}");
}

/// Must never happen: refusing a Jumbling reset over the single-recipe limit gives no actionable alternative.
#[test]
fn jumbling_reset_over_limit_tells_solver_to_start_a_new_solve() {
    let (mut layer, mut shell, _, _, _) = jumbled_layer();
    // Commit 30,000 retained turns so the inverse rotation records exceed WAY_BYTES (~16 MiB).
    let moves: Vec<Value> = (0..30_000i64).map(|i| Value::Int((i * 7) % 1_200 + 1)).collect();
    let draft = json::object([(
        "recipe",
        Value::Array(vec![json::object([
            ("kind", Value::String("word".into())),
            ("moves", Value::Array(moves)),
        ])]),
    )]);
    let preview = shell.invoke(&mut layer, "operation.preview", json::object([("draft", draft)])).unwrap();
    let Status::Running(id) = preview.status else { panic!("preview: {:?}", preview.status) };
    layer.run_jobs();
    let mut frames = HeadlessFrames::default();
    frames.present(&mut shell, &mut layer, id).unwrap();
    let commit = shell
        .invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
        .unwrap();
    assert!(matches!(commit.status, Status::Committed(_)), "{:?}", commit.status);

    let rev = layer.revision().to_json();
    let entered = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
    assert!(matches!(entered.status, Status::Committed(_)), "{:?}", entered.status);

    let err = layer.may_reset(true).expect_err("30,000 turns must exceed WAY_BYTES");
    assert_eq!(err.code, c600_kernel::codes::PRIMITIVE_CEILING);
    assert!(
        err.detail.contains("start a new solve"),
        "refusal wording must tell the person what to do instead: {}",
        err.detail
    );
}
