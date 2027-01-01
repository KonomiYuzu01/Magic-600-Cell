use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use c600_command::jumble::{JUMBLE_ON_ROW, JUMBLE_TWIST_ROW};
use c600_command::table::Kind;
use c600_command::{
    code, CommandLayer, HeadlessFrames, MemoryStore, Overlay, Secret, Shell, Status, Table,
};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding as Press, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectedSet};

fn kernel() -> Arc<Kernel> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Arc::new(Kernel::load(&root.join("assets")).expect("kernel loads"))
}

/// Point 13 — Must never happen: a second script refused because an earlier script is standing ("Run on") says only
/// "the program lane is full" without naming the standing run.
#[test]
fn standing_script_refusal_names_standing_run() {
    let k = kernel();
    let table = Table::h08().with_drafts();
    let secret = Secret::fixed([9u8; 32]);
    let mut layer = CommandLayer::new(
        k.clone(),
        table,
        secret.clone(),
        MemoryStore::default(),
        "stand-test",
        k.solved(),
        ProtectedSet::none(),
    );
    layer
        .register_overlay("tool.mine.first", Kind::Query, &[], Overlay { module: "mine".into(), entry: "first".into() })
        .unwrap();
    layer
        .register_overlay("tool.mine.second", Kind::Query, &[], Overlay { module: "mine".into(), entry: "second".into() })
        .unwrap();
    let mut shell = Shell::new(secret, "shell");

    let first = shell.invoke(&mut layer, "tool.mine.first", json::object([])).unwrap();
    let Status::Running(job) = first.status else { panic!("expected running, got {:?}", first.status) };
    let taken = layer.take_program_job().expect("take first job");
    assert_eq!(taken.job, job);
    assert!(layer.let_stand(job), "first job stands at its limit");

    let second = shell.invoke(&mut layer, "tool.mine.second", json::object([])).unwrap();
    let Status::Refused(err) = second.status else { panic!("expected refused, got {:?}", second.status) };
    assert_eq!(err.code, code::LANE_FULL);
    assert!(
        err.detail.contains("tool.mine.first") && err.detail.contains("standing"),
        "refusal must name the standing run: {}",
        err.detail
    );
}

/// Point 4 & Point 5 measurement harness (release build):
/// Measures Exact::load (Point 5 worst wait) and Jumbling session.reset at 1,000, 10,000, and 25,000 turns (Point 4).
#[test]
#[ignore = "release-mode timing measurement for Points 4 and 5"]
fn measure_jumbling_reset_and_exact_load() {
    const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
    const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let t_exact = Instant::now();
    let ctx = Arc::new(Context::load(&root.join("assets")).expect("exact loads"));
    eprintln!("MEASURE Exact::load: {:.1} ms", t_exact.elapsed().as_secs_f64() * 1000.0);

    let k = kernel();
    let fixture = json::parse(&std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu_json = fixture.get("menu").unwrap();
    let menu_ref = Menu::from_record(&ctx, menu_json).unwrap();
    let record0 = &fixture.get("journal").unwrap().get("records").unwrap().as_array().unwrap()[0];
    let twist0 = Twist::from_record(&ctx, record0).unwrap();
    let idx0 = menu_ref.for_cap(&ctx, twist0.grip).unwrap().iter().position(|i| i.matrix == twist0.matrix).unwrap();

    for n in [1_000i64, 10_000, 25_000] {
        let secret = Secret::fixed([4u8; 32]);
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret.clone(),
            MemoryStore::default(),
            &format!("meas-{n}"),
            k.solved(),
            ProtectedSet::none(),
        );
        let menu = Menu::from_record(&ctx, menu_json).unwrap();
        layer.pin_menu(ctx.clone(), menu).unwrap();
        let mut shell = Shell::new(secret, "shell");

        let moves: Vec<Value> = (0..n).map(|i| Value::Int((i * 7) % 1_200 + 1)).collect();
        let draft = json::object([(
            "recipe",
            Value::Array(vec![json::object([
                ("kind", Value::String("word".into())),
                ("moves", Value::Array(moves)),
            ])]),
        )]);
        let p = shell.invoke(&mut layer, "operation.preview", json::object([("draft", draft)])).unwrap();
        let Status::Running(id) = p.status else { panic!("{:?}", p.status) };
        layer.run_jobs();
        let mut frames = HeadlessFrames::default();
        frames.present(&mut shell, &mut layer, id).unwrap();
        let c = shell
            .invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
            .unwrap();
        assert!(matches!(c.status, Status::Committed(_)));

        let rev = layer.revision().to_json();
        let on = shell.invoke(&mut layer, JUMBLE_ON_ROW, json::object([("revision", rev)])).unwrap();
        assert!(matches!(on.status, Status::Committed(_)));

        let press = Press {
            request: wire::menu_request(SET, ORDER, idx0 as u64),
            cap: twist0.grip as u32,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
        };
        let Value::Object(mut letter) = press.to_json() else { panic!() };
        let cap = letter.remove("cap").unwrap();
        let rev = layer.revision().to_json();
        let mv = shell
            .invoke(&mut layer, JUMBLE_TWIST_ROW, json::object([("cap", cap), ("letter", Value::Object(letter)), ("revision", rev)]))
            .unwrap();
        assert!(matches!(mv.status, Status::Committed(_)));

        let session = layer.revision().session.clone();
        let t0 = Instant::now();
        let res = shell
            .invoke(
                &mut layer,
                "session.reset",
                json::object([("session", Value::String(session)), ("confirm", Value::Bool(true))]),
            )
            .unwrap();
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        eprintln!("MEASURE jumbling_reset n={n}: {dt:.1} ms status={:?}", res.status);
    }
}
