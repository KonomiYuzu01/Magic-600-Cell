#![forbid(unsafe_code)]

use c600_command::{code, Caller, CommandLayer, Direction, MemoryStore, Profile, Secret, Shell, Status, Table};
use c600_kernel::{
    json::{self, Value},
    Kernel, ProtectedSet, Snapshot,
};
use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

fn model() -> Arc<Kernel> {
    static MODEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    MODEL
        .get_or_init(|| Arc::new(Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()))
        .clone()
}

fn fixture(profile: Profile) -> (CommandLayer, Shell) {
    let start = model().solved();
    fixture_at(profile, start)
}

/// A solve that begins at `start`, as an imported one does at a head that is not solved.
fn fixture_at(profile: Profile, start: Snapshot) -> (CommandLayer, Shell) {
    let (model, secret) = (model(), Secret::launch());
    let layer = CommandLayer::new_with_profile(
        model.clone(),
        Table::h08(),
        secret.clone(),
        MemoryStore::default(),
        "solve",
        start,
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
    // A practice copy of the state behind the exit is made with the same retained turns.
    let way = layer.way_here().unwrap().letters;
    let (mut copy, mut other) = fixture(Profile::Solving);
    commit(&mut copy, &mut other, vec![word(&way)]);
    assert_eq!(copy.revision().digest, layer.revision().digest);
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

fn word(moves: &[i64]) -> Value {
    let moves = Value::Array(moves.iter().copied().map(Value::Int).collect());
    json::object([("kind", Value::String("word".into())), ("moves", moves)])
}

/// Commits `steps` as one recipe.
fn commit(layer: &mut CommandLayer, shell: &mut Shell, steps: Vec<Value>) {
    let draft = c600_command::draft_args(&Value::Array(steps));
    let job = shell.invoke(layer, "operation.preview", draft).unwrap().job.unwrap();
    layer.run_jobs();
    c600_command::HeadlessFrames::after(layer).present(shell, layer, job).unwrap();
    let done = shell.invoke(layer, "operation.execute", json::object([("preview", Value::Int(job as i64))])).unwrap();
    assert!(matches!(done.status, Status::Committed(_)), "{:?}", done.status);
}

fn step(layer: &mut CommandLayer, shell: &mut Shell, row: &str) -> Status {
    let direction = if row == "session.redo" { Direction::Redo } else { Direction::Undo };
    let hint =
        layer.undo_hint(direction).unwrap_or(c600_command::ActionHint { order: layer.position().order, target: 1 });
    shell.invoke(layer, row, json::object([("hint", hint.to_json())])).unwrap().status
}

/// A practice copy is made by the turns that the solver made: every letter of them in its order, with what undid itself,
/// without what was undone, and from the last time that the puzzle was solved.
#[test]
fn the_way_here_is_the_solvers_own_letter_for_letter() {
    let (mut layer, mut shell) = fixture(Profile::Solving);
    assert_eq!(layer.way_here().unwrap().letters, [0; 0]);
    commit(&mut layer, &mut shell, vec![word(&[1, 2]), word(&[-2, 5])]);
    commit(&mut layer, &mut shell, vec![word(&[9, -9, 600, -599])]);
    assert_eq!(layer.way_here().unwrap().letters, [1, 2, -2, 5, 9, -9, 600, -599]);
    commit(&mut layer, &mut shell, vec![word(&[7])]);
    assert!(matches!(step(&mut layer, &mut shell, "session.undo"), Status::Committed(_)));
    let part = json::object([("entry", Value::Int(2)), ("move", Value::Int(3))]);
    assert!(matches!(shell.invoke(&mut layer, "session.undo.partial", part).unwrap().status, Status::Committed(_)));
    let way = layer.way_here().unwrap().letters;
    let (mut copy, mut other) = fixture(Profile::Solving);
    commit(&mut copy, &mut other, vec![word(&way)]);
    assert_eq!(copy.revision().digest, layer.revision().digest);
    assert_eq!(way[..8], [1, 2, -2, 5, 9, -9, 600, -599], "the part that was undone stands in the way too");
    let reset = shell.invoke(&mut layer, "session.reset", action("session.reset", true)).unwrap();
    assert!(matches!(reset.status, Status::Committed(_)), "{:?}", reset.status);
    assert_eq!(layer.way_here().unwrap().letters, [0; 0]);
    commit(&mut layer, &mut shell, vec![word(&[3, 4])]);
    assert_eq!(layer.way_here().unwrap().letters, [3, 4]);
}

/// The way of a solve that began unsolved starts where the solve did, until the puzzle is solved once: from then on it
/// starts there. A copy that begins at the way's start comes to the same state.
#[test]
fn the_way_of_a_solve_that_began_unsolved_starts_where_it_began() {
    let (mut old, mut other) = fixture(Profile::Solving);
    commit(&mut old, &mut other, vec![word(&[11, 12])]);
    let start = old.snapshot().clone();
    let (mut layer, mut shell) = fixture_at(Profile::Solving, start.clone());
    let copied = |layer: &CommandLayer| {
        let way = layer.way_here().unwrap();
        let (mut copy, mut other) = fixture_at(Profile::Solving, way.start.clone());
        let begun = other.invoke(&mut copy, "session.practice", action("session.practice", true)).unwrap();
        assert!(matches!(begun.status, Status::Completed(_)), "{:?}", begun.status);
        if !way.letters.is_empty() {
            commit(&mut copy, &mut other, vec![word(&way.letters)]);
        }
        let again = CommandLayer::open(model(), Table::h08(), Secret::launch(), copy.store().clone()).unwrap();
        assert!(again.recovery().is_none(), "{:?}", again.recovery());
        assert_eq!(again.revision().digest, layer.revision().digest);
        (way.start.digest().to_owned(), way.letters)
    };
    // Only a copy begins so: a new solve begins solved.
    let new = shell.invoke(&mut layer, "session.new", action("session.new", true)).unwrap();
    assert_eq!(new.status.code(), Some(code::STATE_HASH_MISMATCH));
    assert_eq!(copied(&layer), (start.digest().to_owned(), vec![]));
    commit(&mut layer, &mut shell, vec![word(&[5])]);
    assert_eq!(copied(&layer), (start.digest().to_owned(), vec![5]));
    commit(&mut layer, &mut shell, vec![word(&[-5, -12, -11])]);
    let solved = model().solved().digest().to_owned();
    assert_eq!(layer.revision().digest, solved);
    assert_eq!(copied(&layer), (solved.clone(), vec![]));
    commit(&mut layer, &mut shell, vec![word(&[7, 8])]);
    assert_eq!(copied(&layer), (solved, vec![7, 8]));
}

/// There is no way to copy while a commit is in flight, with Jumble on, and beyond what one recipe holds. Each says why.
#[test]
fn the_way_here_is_refused_with_its_reason() {
    let (mut layer, mut shell) = fixture(Profile::Solving);
    commit(&mut layer, &mut shell, vec![word(&[1])]);
    layer.hold_commit_lane(true);
    assert_eq!(layer.way_here().unwrap_err().code, code::COMMIT_IN_FLIGHT);
    layer.hold_commit_lane(false);
    assert_eq!(layer.way_here().unwrap().letters, [1]);
    let long = word(&(0..100_000).map(|n| 1 + n % 600).collect::<Vec<i64>>());
    commit(&mut layer, &mut shell, vec![long.clone(); 30]);
    let over = layer.way_here().unwrap_err();
    assert_eq!(over.code, c600_kernel::codes::PRIMITIVE_CEILING);
    assert!(over.detail.contains("practice copy") && over.detail.contains("3,000,000"), "{}", over.detail);

    let (mut layer, mut shell, ..) = jumble_fixture();
    let revision = json::object([("revision", layer.revision().to_json())]);
    let on = shell.invoke(&mut layer, "jumble.on", revision).unwrap();
    assert!(matches!(on.status, Status::Committed(_)), "{:?}", on.status);
    let on = layer.way_here().unwrap_err();
    assert_eq!(on.code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    assert!(on.detail.contains("practice copy"), "{}", on.detail);
}

/// What made a practice copy is none of the solver's actions: from the opening on nothing undoes it, and the history
/// says so. A journal that was written before that still opens, also with some of it undone.
#[test]
fn what_made_a_practice_copy_is_not_undone() {
    let resume = |layer: &mut CommandLayer, shell: &mut Shell| {
        let args = json::object([("session", Value::String("solve".into()))]);
        assert_eq!(shell.invoke(layer, "session.resume", args).unwrap().status, Status::Accepted);
    };
    let open = |layer: &CommandLayer| {
        let secret = Secret::launch();
        let store = layer.store().clone();
        let opened = CommandLayer::open(layer.kernel().clone(), Table::h08(), secret.clone(), store).unwrap();
        assert!(opened.recovery().is_none(), "{:?}", opened.recovery());
        (opened, Shell::new(secret, "shell"))
    };
    let states = |layer: &CommandLayer| {
        let whole = br#"{"history":"moves","limit":20,"before":null,"at":null}"#;
        let page = layer.history_page(&json::parse(whole).unwrap()).unwrap();
        let entries = page.get("entries").unwrap().as_array().unwrap().to_vec();
        let state = |entry: &Value| entry.get("state").unwrap().as_str().unwrap().to_owned();
        entries.iter().map(state).collect::<Vec<String>>()
    };
    // The last of the turns' actions changes the policy, which an earlier build kept among the moves (ADR-D01.14).
    for (older, undone) in [(true, 0), (true, 1), (true, 2), (true, 3), (false, 0), (false, 2)] {
        for row in ["session.practice", "session.new"] {
            let (made, _) = fixture(Profile::Solving);
            let secret = Secret::launch();
            let (kernel, solved, none) = (made.kernel().clone(), made.kernel().solved(), ProtectedSet::none());
            let store = MemoryStore::default();
            let mut made = CommandLayer::new(kernel, Table::h08(), secret.clone(), store, "solve", solved, none);
            let mut start = Shell::new(secret, "start");
            start.invoke(&mut made, row, action(row, true)).unwrap();
            commit(&mut made, &mut start, vec![word(&[1, 2, 3])]);
            let strict = json::object([("policy", Value::String("strict".into())), ("confirm", Value::Bool(true))]);
            let strict = start.invoke(&mut made, "protection.policy.set", strict).unwrap();
            assert!(matches!(strict.status, Status::Committed(_) | Status::Completed(_)), "{:?}", strict.status);
            let digest = made.revision().digest.clone();
            assert_eq!((made.position().moves.undo, made.position().desk.undo), (2, 0));
            if older {
                made.store_mut().log.iter_mut().for_each(|action| action.history = None);
                assert_eq!(open(&made).0.position().moves.undo, 3);
            }
            // A copy of an earlier build, in which the solver went back past the start.
            let mut first = open(&made);
            for _ in 0..undone {
                if first.0.undo_hint(Direction::Undo).is_some() {
                    step(&mut first.0, &mut first.1, "session.undo");
                }
            }
            let went = (first.0.position().moves, first.0.position().desk);
            let (mut layer, mut shell) = open(&first.0);
            assert_eq!((layer.position().moves, layer.position().desk), went);
            resume(&mut layer, &mut shell);
            if row == "session.new" {
                let kept = (layer.position().moves, layer.position().desk);
                assert_eq!(kept, went, "a solve of one's own keeps its history");
                assert_eq!(layer.nothing_to_undo().detail, "no eligible target");
                continue;
            }
            let at = layer.position();
            assert_eq!((at.moves.undo, at.moves.undo_target), (0, None), "{undone} undone");
            assert_eq!((at.moves.redo, at.moves.redo_target), (0, None), "{undone} undone");
            assert_eq!((at.desk.undo, at.desk.redo), (0, 0), "{undone} undone");
            assert_eq!(step(&mut layer, &mut shell, "session.undo").code(), Some(code::UNDO_SUPERSEDED));
            assert_eq!(layer.nothing_to_undo().detail, "the practice starts here");
            for row in ["session.undo", "session.undo.partial", "session.rollback"] {
                let why = layer.availability(row).unwrap_err();
                let words = "the practice starts here";
                assert_eq!((why.code, &*why.detail), (code::UNDO_SUPERSEDED, words), "{row}, {undone} undone");
            }
            let part = json::object([("entry", Value::Int(2)), ("move", Value::Int(1))]);
            let part = shell.invoke(&mut layer, "session.undo.partial", part).unwrap();
            assert_eq!(part.status.code(), Some(code::UNDO_SUPERSEDED));
            assert!(states(&layer).iter().all(|state| state == "not_undoable"), "{:?}", states(&layer));
            resume(&mut layer, &mut shell);
            assert_eq!(layer.position(), at, "a second time changes nothing");
            commit(&mut layer, &mut shell, vec![word(&[4])]);
            commit(&mut layer, &mut shell, vec![word(&[5])]);
            assert_eq!(layer.position().moves.undo, 2);
            let hint = c600_command::ActionHint { order: layer.position().order, target: 0 };
            shell.invoke(&mut layer, "session.rollback", json::object([("hint", hint.to_json())])).unwrap();
            assert_eq!(layer.position().moves.undo, 0);
            assert_eq!(layer.revision().digest, at.revision.digest, "a jump to the start ends where practice began");
            if undone == 0 {
                assert_eq!(layer.revision().digest, digest);
            }
            step(&mut layer, &mut shell, "session.redo");
            let (mut again, mut other) = open(&layer);
            resume(&mut again, &mut other);
            assert_eq!(again.position().moves, layer.position().moves, "{undone} undone");
            // What an earlier build undid and a turn then replaced is told as replaced.
            if undone == 0 {
                assert_eq!(states(&again), states(&layer));
            }
        }
    }
}

#[test]
fn an_old_copy_with_a_part_of_its_way_undone_still_opens() {
    let (made, _) = fixture(Profile::Solving);
    let secret = Secret::launch();
    let (kernel, solved, none) = (made.kernel().clone(), made.kernel().solved(), ProtectedSet::none());
    let mut old =
        CommandLayer::new(kernel, Table::h08(), secret.clone(), MemoryStore::default(), "solve", solved, none);
    let mut start = Shell::new(secret.clone(), "start");
    start.invoke(&mut old, "session.practice", action("session.practice", true)).unwrap();
    commit(&mut old, &mut start, vec![word(&[1, 2, 3])]);
    // Opened by an earlier build, which let the solver step inside the way.
    let secret = Secret::launch();
    let mut old = CommandLayer::open(old.kernel().clone(), Table::h08(), secret.clone(), old.store().clone()).unwrap();
    let mut shell = Shell::new(secret, "shell");
    let part = json::object([("entry", Value::Int(2)), ("move", Value::Int(1))]);
    let part = shell.invoke(&mut old, "session.undo.partial", part).unwrap();
    assert!(matches!(part.status, Status::Committed(_)), "{:?}", part.status);
    let secret = Secret::launch();
    let mut layer =
        CommandLayer::open(old.kernel().clone(), Table::h08(), secret.clone(), old.store().clone()).unwrap();
    assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
    let resume = json::object([("session", Value::String("solve".into()))]);
    Shell::new(secret, "shell").invoke(&mut layer, "session.resume", resume).unwrap();
    assert_eq!(layer.position().moves.undo, 1);
    assert_eq!(layer.revision().digest, old.revision().digest);
}
