#![forbid(unsafe_code)]

use c600_command::{code, Caller, CommandLayer, Direction, MemoryStore, Profile, Secret, Shell, Status, Table};
use c600_kernel::{
    json::{self, Value},
    Kernel, ProtectedSet,
};
use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

fn fixture(profile: Profile) -> (CommandLayer, Shell) {
    static MODEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    let model = MODEL
        .get_or_init(|| Arc::new(Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()))
        .clone();
    let secret = Secret::launch();
    let layer = CommandLayer::new_with_profile(
        model.clone(),
        Table::h08(),
        secret.clone(),
        MemoryStore::default(),
        "solve",
        model.solved(),
        ProtectedSet::none(),
        profile,
    );
    (layer, Shell::new(secret, "test"))
}

fn action(row: &str, confirm: bool) -> Value {
    let mut args = json::object([("session", Value::String("solve".into())), ("confirm", Value::Bool(confirm))]);
    if row == "session.practice" {
        if let Value::Object(fields) = &mut args {
            fields.insert("fixture".into(), Value::String("start".into()));
        }
    }
    args
}

#[test]
fn lifecycle_requires_a_bound_confirmed_shell_press_and_replays_the_witness() {
    for row in ["session.new", "session.reset", "session.practice"] {
        let (mut layer, mut shell) = fixture(Profile::Solving);
        let before = layer.position();
        let args = action(row, true);
        let mut missing = shell.prepare(&layer, row, args.clone()).unwrap();
        missing.token = None;
        assert_eq!(layer.invoke(&Caller::Shell, missing).status.code(), Some(code::TOKEN_INVALID));
        let press = shell.prepare(&layer, row, args.clone()).unwrap();
        let run = Caller::Runtime { run: "untrusted".into() };
        assert_eq!(layer.invoke(&run, press).status.code(), Some(code::COMMIT_ROW_REFUSED));
        let mut changed = shell.prepare(&layer, row, args.clone()).unwrap();
        changed.args = action(row, false);
        assert_eq!(shell.send(&mut layer, changed).status.code(), Some(code::TOKEN_MISMATCH));
        assert_eq!(
            shell.invoke(&mut layer, row, action(row, false)).unwrap().status.code(),
            Some(code::CONFIRMATION_REQUIRED)
        );
        assert_eq!(layer.position(), before);
        let press = shell.prepare(&layer, row, args).unwrap();
        let receipt = shell.send(&mut layer, press.clone());
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
        assert_eq!(shell.send(&mut layer, press), receipt);
        assert_eq!(layer.position().moves.undo, 1);
        let store = layer.store().clone();
        let mut reopened =
            CommandLayer::open(layer.kernel().clone(), Table::h08(), Secret::launch(), store.clone()).unwrap();
        assert!(reopened.recovery().is_none());
        let hint = reopened.undo_hint(Direction::Undo).unwrap();
        let args = json::object([("hint", hint.to_json())]);
        let mut other = Shell::new(Secret::launch(), "other");
        assert_eq!(other.invoke(&mut reopened, "session.undo", args).unwrap().status.code(), Some(code::TOKEN_INVALID));
        let mut bad = store;
        bad.log[0].confirm = false;
        let damaged = CommandLayer::open(layer.kernel().clone(), Table::h08(), Secret::launch(), bad).unwrap();
        assert!(damaged.recovery().is_some());
    }
}

#[test]
fn profile_and_entropy_fail_closed_and_a_layer_makes_no_new_solve_with_a_puzzle() {
    assert!(Secret::from_os(|| Err(std::io::Error::other("failed"))).is_err());
    assert_eq!(format!("{:?}", Secret::from_os(|| Ok([33; 32])).unwrap()), "Secret(..)");
    let (mut layer, mut shell) = fixture(Profile::Research);
    let resume = json::object([("session", Value::String("solve".into()))]);
    assert_eq!(shell.invoke(&mut layer, "session.resume", resume).unwrap().status.code(), Some(code::NOT_GRANTED));
    let (mut layer, mut shell) = fixture(Profile::Solving);
    // The table names the argument, which the host reads. The layer refuses it, for its own puzzle too.
    for puzzle in ["jumble-on", "jumble-off"] {
        let mut args = action("session.new", true);
        if let Value::Object(fields) = &mut args {
            fields.insert("puzzle".into(), Value::String(puzzle.into()));
        }
        assert_eq!(shell.invoke(&mut layer, "session.new", args).unwrap().status.code(), Some(code::ARGUMENT_FORM));
        assert_eq!(layer.position().order, 0);
    }
}

fn jumble_fixture() -> (CommandLayer, Shell, Arc<c600_jumble::Context>, c600_jumble::twist::Menu) {
    static CTX: OnceLock<Arc<c600_jumble::Context>> = OnceLock::new();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = CTX.get_or_init(|| Arc::new(c600_jumble::Context::load(&repo.join("assets")).unwrap())).clone();
    let record = json::parse(&std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu = c600_jumble::twist::Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap();
    let (mut layer, shell) = fixture(Profile::Solving);
    layer.pin_menu(ctx.clone(), menu).unwrap();
    let menu = c600_jumble::twist::Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap();
    (layer, shell, ctx, menu)
}

fn menu_twist_args(menu: &c600_jumble::twist::Menu, layer: &CommandLayer, cap: i64, item: u64) -> Value {
    let req = String::from_utf8(c600_kernel::request::menu_request(&menu.identity, &menu.order, item)).unwrap();
    let letter = json::object([
        ("request", Value::String(req)),
        ("operation", json::object([("kind", Value::String("menu_direct".into()))])),
        (
            "menu",
            json::object([("set", Value::String(menu.identity.clone())), ("order", Value::String(menu.order.clone()))]),
        ),
    ]);
    json::object([("cap", Value::Int(cap)), ("letter", letter), ("revision", layer.revision().to_json())])
}

#[test]
fn retained_reset_stops_at_the_solved_pose_before_an_exit() {
    let (mut layer, mut shell, ctx, menu) = jumble_fixture();
    let labels = layer.revision().digest.clone();
    let rev = layer.revision().to_json();
    let enter = shell.invoke(&mut layer, "jumble.on", json::object([("revision", rev)])).unwrap();
    assert!(matches!(enter.status, Status::Committed(_)));
    let poses = layer.revision().digest.clone();
    let items = menu.for_cap(&ctx, 0).unwrap();
    let inverse = c600_jumble::q5::transpose(&items[12].matrix);
    let back = items.iter().position(|t| *t.matrix == inverse).unwrap();
    for item in [12, back, 6] {
        let args = menu_twist_args(&menu, &layer, 0, item as u64);
        let twist = shell.invoke(&mut layer, "jumble.twist.menu", args).unwrap();
        assert!(matches!(twist.status, Status::Committed(_)), "{:?}", twist.status);
        if item == back {
            assert_eq!(layer.revision().digest, poses);
        }
    }
    let rev = layer.revision().to_json();
    let exit = shell.invoke(&mut layer, "jumble.off", json::object([("revision", rev)])).unwrap();
    assert!(matches!(exit.status, Status::Committed(_)), "{:?}", exit.status);
    assert_ne!(layer.revision().digest, labels);
    let reset = shell.invoke(&mut layer, "session.reset", action("session.reset", true)).unwrap();
    assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
    assert_eq!(layer.revision().digest, labels);
    let replay = CommandLayer::open_with_menu(
        layer.kernel().clone(),
        Table::h08(),
        Secret::launch(),
        layer.store().clone(),
        ctx,
        menu,
    )
    .unwrap();
    assert!(replay.recovery().is_none(), "{:?}", replay.recovery());
    assert_eq!(replay.revision().digest, labels);
}

#[test]
fn jumble_reset_at_solved_and_repeated_resets_bound_length_and_replay_witness() {
    let (mut layer, mut shell, ctx, menu) = jumble_fixture();
    let rev = layer.revision().to_json();
    let entered = shell.invoke(&mut layer, "jumble.on", json::object([("revision", rev)])).unwrap();
    assert!(matches!(entered.status, Status::Committed(_)), "{:?}", entered.status);
    let solved_poses = layer.revision().digest.clone();

    // Finding 2: reset at solved poses must succeed like standard puzzle (writing session/start) and replay confirm.
    let at_solved = shell.invoke(&mut layer, "session.reset", action("session.reset", true)).unwrap();
    assert!(matches!(at_solved.status, Status::Completed(_)), "reset at solved poses: {:?}", at_solved.status);
    assert_eq!(layer.revision().digest, solved_poses);
    let store_solved = layer.store().clone();
    let reopened = CommandLayer::open_with_menu(
        layer.kernel().clone(),
        Table::h08(),
        Secret::launch(),
        store_solved.clone(),
        ctx.clone(),
        c600_jumble::twist::Menu::from_record(
            &ctx,
            json::parse(
                &std::fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json"),
                )
                .unwrap(),
            )
            .unwrap()
            .get("menu")
            .unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(reopened.recovery().is_none(), "{:?}", reopened.recovery());
    let mut bad_confirm = store_solved;
    bad_confirm.log.last_mut().unwrap().confirm = false;
    let damaged = CommandLayer::open_with_menu(
        layer.kernel().clone(),
        Table::h08(),
        Secret::launch(),
        bad_confirm,
        ctx.clone(),
        c600_jumble::twist::Menu::from_record(
            &ctx,
            json::parse(
                &std::fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json"),
                )
                .unwrap(),
            )
            .unwrap()
            .get("menu")
            .unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(damaged.recovery().is_some(), "unconfirmed solved-poses reset must fail replay");

    // Finding 2 & 6: repeated twist + reset must walk back only to the most recent solved head (length 1, not 2^k).
    for _ in 0..3 {
        let twist_args = menu_twist_args(&menu, &layer, 0, 1);
        let twist = shell.invoke(&mut layer, "jumble.twist.menu", twist_args).unwrap();
        assert!(matches!(twist.status, Status::Committed(_)), "{:?}", twist.status);
        assert_ne!(layer.revision().digest, solved_poses);
        let reset = shell.invoke(&mut layer, "session.reset", action("session.reset", true)).unwrap();
        assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
        assert_eq!(layer.revision().digest, solved_poses);
        assert_eq!(
            layer.store().log.last().unwrap().rotations.len(),
            1,
            "reset must invert only back to the most recent solved head"
        );
    }
    let store = layer.store().clone();
    let load_menu = || {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json");
        let v = json::parse(&std::fs::read(path).unwrap()).unwrap();
        c600_jumble::twist::Menu::from_record(&ctx, v.get("menu").unwrap()).unwrap()
    };
    let reopened = CommandLayer::open_with_menu(
        layer.kernel().clone(),
        Table::h08(),
        Secret::launch(),
        store.clone(),
        ctx.clone(),
        load_menu(),
    )
    .unwrap();
    assert!(reopened.recovery().is_none(), "{:?}", reopened.recovery());
    // Tampering rotations on the reset must fail replay.
    let mut bad_rot = store;
    bad_rot.log.last_mut().unwrap().rotations.clear();
    let damaged = CommandLayer::open_with_menu(
        layer.kernel().clone(),
        Table::h08(),
        Secret::launch(),
        bad_rot,
        ctx.clone(),
        load_menu(),
    )
    .unwrap();
    assert!(damaged.recovery().is_some(), "tampered jumble reset witness must fail replay");
}

#[test]
fn non_solved_jumble_off_reset_replays_and_rejects_tampered_recipe_or_confirm() {
    let (mut layer, mut shell) = fixture(Profile::Solving);
    let recipe = json::parse(br#"[{"kind":"word","moves":[1,2]}]"#).unwrap();
    let job = shell.invoke(&mut layer, "operation.preview", c600_command::draft_args(&recipe)).unwrap().job.unwrap();
    layer.run_jobs();
    c600_command::HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
    let commit =
        shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(job as i64))])).unwrap();
    assert!(matches!(commit.status, Status::Committed(_)));
    let reset = shell.invoke(&mut layer, "session.reset", action("session.reset", true)).unwrap();
    assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
    assert_eq!(layer.revision().digest, layer.kernel().solved().digest());

    let store = layer.store().clone();
    let reopened = CommandLayer::open(layer.kernel().clone(), Table::h08(), Secret::launch(), store.clone()).unwrap();
    assert!(reopened.recovery().is_none());

    let mut bad_recipe = store.clone();
    bad_recipe.log.last_mut().unwrap().recipe = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
    let damaged = CommandLayer::open(layer.kernel().clone(), Table::h08(), Secret::launch(), bad_recipe).unwrap();
    assert!(damaged.recovery().is_some());

    let mut bad_confirm = store;
    bad_confirm.log.last_mut().unwrap().confirm = false;
    let damaged = CommandLayer::open(layer.kernel().clone(), Table::h08(), Secret::launch(), bad_confirm).unwrap();
    assert!(damaged.recovery().is_some());
}

#[test]
fn session_resume_checks_exclusive_lane() {
    let (mut layer, mut shell) = fixture(Profile::Solving);
    let recipe = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
    let queued = shell.invoke(&mut layer, "operation.preview", c600_command::draft_args(&recipe)).unwrap();
    assert!(matches!(queued.status, Status::Running(_)));
    let resume = json::object([("session", Value::String("solve".into()))]);
    let answer = shell.invoke(&mut layer, "session.resume", resume).unwrap();
    assert_eq!(
        answer.status.code(),
        Some(code::LANE_FULL),
        "session.resume must respect exclusive lane: {:?}",
        answer.status
    );
}
