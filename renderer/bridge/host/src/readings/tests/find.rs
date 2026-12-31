//! What a name names and where it is now (`object.find`, `crate::find`). Each test is one case that must never happen.

use c600_command::{CanonicalObjectRef, Object};

use super::*;

const PIECE: usize = 1000;
const NAME: &str = "O30.C3.bad";

pub(super) fn asked(name: &str) -> Value {
    json::object([("read", text("object.find")), ("text", text(name))])
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|n| n.as_i64().unwrap()).collect()
}

/// The home slots of `piece`, by the model itself.
fn home(piece: usize) -> Vec<i64> {
    let of = &model().1.model.slot_piece;
    (0..of.len()).filter(|&slot| of[slot] as usize == piece).map(|slot| slot as i64).collect()
}

/// Where the labels of the head have the stickers of `piece`.
fn labelled(solve: &Solve, piece: usize) -> Vec<i64> {
    let labels = solve.layer.snapshot().labels();
    home(piece).iter().map(|&home| labels.iter().position(|&l| i64::from(l) == home).unwrap() as i64).collect()
}

impl Solve {
    fn found(&mut self, name: &str) -> Value {
        get(&self.settled(&asked(name)), "value").clone()
    }

    fn on(&mut self, orbit: i64) {
        self.run("orbit.switch", json::object([("orbit", Value::Int(orbit))]));
    }

    /// The address of `piece`, as a copy gives it.
    pub(super) fn name(&mut self, piece: usize) -> String {
        let object = CanonicalObjectRef::of(Object::Piece(piece)).to_json();
        let args = json::object([("form", text("typed")), ("object", object)]);
        let receipt = self.shell.invoke(&mut self.layer, "object.copy", args).unwrap();
        self.layer.copied_text(&receipt).unwrap().to_owned()
    }

    /// The last piece whose pose is as `wanted` after the first turn of cap 0 that gives one. The turn stands.
    pub(super) fn jumbled(&mut self, wanted: impl Fn(Option<u16>) -> bool) -> usize {
        for item in 1..60 {
            self.turn("jumble.twist.menu", "letter", item);
            let state = self.layer.jumbled().unwrap().state();
            if let Some(piece) = (0..177_120).rev().find(|&piece| wanted(state.pose_of(piece).kidx())) {
                return piece;
            }
            self.back();
        }
        panic!("no turn gives such a piece");
    }

    /// The first cap whose turn moves `piece`.
    fn away(&mut self, piece: usize) {
        for cap in 0..600 {
            self.commit(&[2 * cap + 1]);
            if labelled(self, piece) != home(piece) {
                return;
            }
            self.back();
        }
        panic!("no turn moves the piece");
    }
}

/// Never: a frame waits while the names are made, or they are made twice, also when a copy makes them meanwhile.
#[test]
fn no_frame_makes_the_names() {
    let mut solve = Solve::new();
    let builds = |solve: &Solve| solve.layer.names_table_builds().0;
    let first = solve.read(&asked(NAME));
    assert_eq!((get(&first, "value").canonical().as_str(), builds(&solve)), (r#"{"pending":true}"#, 0));
    solve.found(NAME);
    assert_eq!(builds(&solve), 1);

    let mut solve = Solve::new();
    solve.read(&asked(NAME));
    solve.name(PIECE);
    assert_eq!(get(&solve.read(&asked(NAME)), "value.object.id"), &Value::Int(PIECE as i64), "no wait for the thread");
    assert_eq!(builds(&solve), 1);
}

/// Never: a short name is read against another orbit than the solve's, or guessed without one. An undo of a switch and
/// a solve that is opened again count too.
#[test]
fn a_short_name_is_of_the_solves_orbit() {
    let mut solve = Solve::new();
    solve.found(NAME);
    solve.refused(&asked("C3.bad"), code::NAMED_OBJECT_INVALID);
    let id = |solve: &mut Solve| get(&solve.found("C3.bad"), "object.id").as_i64().unwrap();
    solve.on(30);
    assert_eq!(id(&mut solve), 1000);
    solve.on(5);
    assert_eq!(id(&mut solve), 932);
    solve.desk_back();
    assert_eq!(id(&mut solve), 1000, "the switch is undone");
    let mut again = solve.reopened();
    assert_eq!(id(&mut again), 1000, "opened again");
    let mut fresh = Solve::new();
    fresh.found(NAME);
    fresh.refused(&asked("C3.bad"), code::NAMED_OBJECT_INVALID);
}

/// Never: a piece is told at the place that it left, after a turn, an undo or a pending preview.
#[test]
fn a_piece_is_where_the_head_has_it() {
    let mut solve = Solve::new();
    let object = r#"{"canonical":"piece 1000","id":1000,"kind":"piece","name":"O30.C3.bad"}"#;
    let found = solve.found(NAME);
    assert_eq!(get(&found, "object").canonical(), object);
    let told = |found: &Value| (ints(get(found, "places.home")), ints(get(found, "places.slots")));
    assert_eq!(told(&found), (home(PIECE), home(PIECE)));
    solve.away(PIECE);
    let away = labelled(&solve, PIECE);
    let found = solve.found(NAME);
    assert_eq!(told(&found), (home(PIECE), away.clone()));
    assert_eq!(get(&found, "places.cell"), &Value::Int(away[0] / 433));

    // The place itself stays, and another piece is there, or none is told.
    let place = solve.found("@O30.C3.bad");
    assert_eq!(told(&place), (home(PIECE), home(PIECE)));
    let there = solve.layer.snapshot().labels()[home(PIECE)[0] as usize] as usize;
    assert_eq!(get(&place, "places.occupant"), &Value::Int(model().1.model.slot_piece[there].into()));
    assert_ne!(get(&place, "places.occupant"), &Value::Int(PIECE as i64));

    solve.run("operation.preview", json::object([("draft", recipe(&[4]))]));
    assert_eq!(solve.layer.run_jobs(), 1);
    assert_eq!(told(&solve.found(NAME)), (home(PIECE), away), "a preview moves nothing");
    solve.back();
    assert_eq!(told(&solve.found(NAME)), (home(PIECE), home(PIECE)));
}

/// Never: finding changes a role, the head, a history, a record or the filter, or picks one of several.
#[test]
fn finding_changes_nothing() {
    let mut solve = told();
    solve.on(30);
    let stands = |solve: &mut Solve| (stood(solve), get(&solve.value(&bare("solve.roles")), "value").clone());
    let before = stands(&mut solve);
    let names = ["O30.C3.bad", "C3.bad", "@C3.bad", "@C3.bad:C20", "C14", "O05", "C3.0", "", "C3.b", "bad", "O99"];
    let kinds: Vec<String> = names
        .iter()
        .map(|name| {
            let answer = solve.settled(&asked(name));
            get(&answer, "value").get("object").map_or("-".into(), |object| get(object, "kind").canonical())
        })
        .collect();
    let kinds = kinds.join(" ").replace('"', "");
    assert_eq!(kinds, "piece piece position slot cell orbit piece - - - -");
    assert_eq!(stands(&mut solve), before);
}

/// Never: with Jumble on, a piece off the lattice gets a cell. One on it is where its pose has it, sticker by sticker.
#[test]
fn off_the_lattice_there_is_no_cell() {
    let mut solve = Solve::new();
    solve.found(NAME);
    solve.cross("jumble.on");
    let off = solve.jumbled(|pose| pose.is_none());
    let gone = solve.name(off);
    let gone = solve.found(&gone);
    assert_eq!(get(&gone, "object.id"), &Value::Int(off as i64));
    assert_eq!([get(&gone, "places.slots"), get(&gone, "places.cell")], [&Value::Null, &Value::Null]);
    assert_eq!(ints(get(&gone, "places.home")), home(off));
    let place = solve.found("@O30.C3.bad");
    assert_eq!(get(&place, "places.occupant"), &Value::Null, "what stands there is not known with Jumble on");
    solve.back();

    let turned = solve.jumbled(|pose| pose.is_some_and(|k| k != 0));
    let exact = &model().1;
    let k = solve.layer.jumbled().unwrap().state().pose_of(turned).kidx().unwrap();
    let name = solve.name(turned);
    let slots = ints(get(&solve.found(&name), "places.slots"));
    let truth = c600_jumble::levels::tables(exact).unwrap().piece_slots(exact, turned, k).unwrap();
    assert_eq!(slots, truth.iter().map(|&slot| i64::from(slot)).collect::<Vec<_>>());
    assert_ne!(slots, home(turned));
}

/// What the frame thread does: it hands the names to their thread, takes them in, and reads a name.
#[test]
#[ignore = "times, measured by hand in a release build"]
fn measured_find() {
    let mut takes = vec![Vec::new(); 5];
    for _ in 0..15 {
        let mut solve = Solve::new();
        let mut time = |solve: &mut Solve, at: usize, name: &str| {
            let start = Instant::now();
            let answer =
                answer(&mut solve.layer, beside(&solve.effects, &solve.names), &asked(name).canonical()).unwrap();
            let bytes = answer.canonical();
            takes[at].push(start.elapsed());
            bytes
        };
        assert!(time(&mut solve, 0, NAME).contains("pending"));
        std::thread::sleep(Duration::from_millis(60));
        assert!(!time(&mut solve, 1, NAME).contains("pending"));
        time(&mut solve, 2, NAME);
        time(&mut solve, 3, "@O30.C3.bad");
        solve.cross("jumble.on");
        time(&mut solve, 4, NAME);
    }
    for (name, mut took) in ["hands over", "takes in", "a piece", "a position", "Jumble on"].into_iter().zip(takes) {
        took.sort();
        println!("{name}: smallest {:?}, middle {:?}, longest {:?}", took[0], took[7], took[14]);
    }
}
