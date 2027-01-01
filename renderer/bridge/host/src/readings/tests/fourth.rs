//! The picture of the fourth direction (P13, version A): the stage against the formula that it stands for, and the counts
//! against a slow one over the slots. What must never happen:
//!
//! 1. A cell or a corner of one is left out, at any depth and any turn.
//! 2. The number is of another depth, turn or state than the text and the answer say.
//! 3. A piece is counted twice because it has two cells, or as pushed while one of its cells stays.
//! 4. A lock, a layer or a filter changes what is pushed.
//! 5. "Nothing is pushed" is another picture than the ordinary one.
//!
//! The stage is computed here by the renderer's reference in binary32, and no GPU has a part in it.

use std::collections::{BTreeMap, BTreeSet};

use c600_check::CheckedStage;
use c600_display::jumble::approximate64;
use c600_jumble::model::NP;
use c600_jumble::q5::Q5;
use c600_jumble::state::State;
use c600_render::stage::{bind, evaluate, Binding, Coverage, Inputs};

use super::*;
use crate::readings::fourth::{Fourth, STOPS};

type Row = [f64; 4];

/// The turns of the count by hand (`docs/progress/1.0/adr-round/P13-push.py`): the view as it opens, and a turned one.
const EYES: [Row; 2] = [[0.0, 0.0, 0.0, 1.0], [0.5, -0.1, 0.7, 0.5]];
const DEPTHS: [&str; 4] = ["0.75", "0.25", "-0.125", "-0.6875"];
/// What that count, which reads the files of the assets and nothing of this program, has for each: the cells, the pieces and
/// the pieces that are partly in front of the depth.
const COUNTED: [[[u64; 3]; 4]; 2] = [
    [[40, 9971, 3782], [190, 52343, 7562], [330, 94895, 5042], [530, 154547, 3782]],
    [[42, 11039, 2774], [203, 56855, 6176], [346, 98921, 6428], [540, 157679, 3404]],
];

/// A solve whose readings keep the poses that they worked out.
struct Desk {
    solve: Solve,
    fourth: Fourth,
}

impl Desk {
    fn new() -> Desk {
        Desk { solve: Solve::new(), fourth: Fourth::default() }
    }

    fn answer(&mut self, request: &Value) -> Value {
        let beside = Beside { fourth: self.fourth.clone(), ..beside(&self.solve.effects, &self.solve.names) };
        answer(&mut self.solve.layer, beside, &request.canonical()).unwrap()
    }

    #[track_caller]
    fn value(&mut self, eye: &Row, at: (&str, Value), named: Option<&[i64]>) -> Value {
        let answer = self.answer(&asked(eye, at, named));
        assert_eq!(get(&answer, "refused"), &Value::Null);
        get(&answer, "value").clone()
    }

    /// The cells, the pieces, and the pieces that are partly in front of `depth`; no cells once one piece is off the lattice.
    #[track_caller]
    fn counts(&mut self, eye: &Row, depth: &str) -> (Option<u64>, u64, u64) {
        let value = self.value(eye, ("depth", text(depth)), None);
        assert_eq!((get(&value, "depth"), get(&value, "text")), (&text(depth), &Value::Null));
        (get(&value, "cells").as_i64().map(|cells| cells as u64), count(&value, "pieces"), count(&value, "partly"))
    }
}

fn real(value: f64) -> Value {
    Value::Number(format!("{value:?}"))
}

fn asked(eye: &Row, (at, value): (&str, Value), named: Option<&[i64]>) -> Value {
    let mut fields = BTreeMap::from([
        ("read".to_owned(), text("view.fourth")),
        ("eye".to_owned(), list(eye.iter().copied().map(real))),
        (at.to_owned(), value),
    ]);
    named.into_iter().for_each(|named| drop(fields.insert("named".into(), letters(named))));
    Value::Object(fields)
}

#[track_caller]
fn count(value: &Value, at: &str) -> u64 {
    get(value, at).as_i64().unwrap() as u64
}

fn dot(a: &Row, b: &Row) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn rows_of(exact: &[Q5; 4]) -> Row {
    std::array::from_fn(|i| approximate64(&exact[i]).unwrap())
}

/// The middles of the cells, each with its four corners at the size `size` of a cell, by the vertices that twenty of them
/// share.
fn cells(size: f64) -> Vec<(Row, [Row; 4])> {
    let model = &model().1.model;
    let length = approximate64(&model.nn).unwrap().sqrt();
    let middles: Vec<Row> = model.poles.iter().map(|pole| rows_of(pole).map(|x| x / length)).collect();
    let mut corners = vec![Vec::new(); middles.len()];
    for piece in (0..NP).filter(|&piece| model.hosts(piece).len() == 20) {
        let hosts = model.hosts(piece);
        let sum: Row = std::array::from_fn(|i| hosts.iter().map(|&cell| middles[cell as usize][i]).sum());
        for &cell in hosts {
            let middle = middles[cell as usize];
            let high = dot(&sum, &middle);
            corners[cell as usize].push(std::array::from_fn(|i| middle[i] + size * (sum[i] / high - middle[i])));
        }
    }
    middles.into_iter().zip(corners.into_iter().map(|corners| corners.try_into().unwrap())).collect()
}

/// Turns of the whole space, the first of them none: products of turns in the coordinate planes.
fn turns(count: usize) -> Vec<[Row; 4]> {
    let mut seed = 1u64;
    let mut random = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let none: [Row; 4] = std::array::from_fn(|i| std::array::from_fn(|k| f64::from(u8::from(i == k))));
    let turned = (1..count).map(|_| {
        let mut turn = none;
        for (i, k) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
            let (sin, cos) = (random() * std::f64::consts::TAU).sin_cos();
            let (a, b) = (turn[i], turn[k]);
            turn[i] = std::array::from_fn(|j| cos * a[j] - sin * b[j]);
            turn[k] = std::array::from_fn(|j| sin * a[j] + cos * b[j]);
        }
        turn
    });
    [none].into_iter().chain(turned).collect()
}

fn apply(turn: &[Row; 4], point: &Row) -> Row {
    std::array::from_fn(|i| dot(&turn[i], point))
}

/// The stage of `source`, as the own view takes it, with its operations counted as declared.
#[track_caller]
fn stage(source: &str) -> (CheckedStage, Binding) {
    let file = c600_syntax::parse(source.as_bytes());
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    let lowered = c600_syntax::lower(std::slice::from_ref(&file)).unwrap();
    let limits = crate::own_stage::limits().unwrap();
    let admission = c600_check::admit_stage(&lowered.program, "fourth_direction", "main", &limits).unwrap();
    assert!(admission.diagnostics.is_empty(), "{:?}", admission.diagnostics);
    c600_display::stage::take_up(&admission).unwrap();
    let stage = admission.stage.unwrap();
    let binding = bind(&stage).unwrap();
    (stage, binding)
}

#[track_caller]
fn drawn((stage, binding): &(CheckedStage, Binding), [x, y, z, w]: [f32; 4]) -> [f32; 3] {
    let made = evaluate(stage, binding, &Inputs { x, y, z, w, ..Inputs::default() }, &[]).unwrap();
    assert_eq!(made.coverage, Coverage::Point, "a corner is left out at {:?}", [x, y, z, w]);
    made.value
}

/// The ordinary picture, as the core computes it.
fn ordinary([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    [x, y, z].map(|x| 1.18f32 * x / (1.18f32 - w))
}

/// The number that the text names `name`.
#[track_caller]
fn amount(source: &str, name: &str) -> f64 {
    let (_, rest) = source.split_once(&format!("let {name} = ~24\"")).unwrap();
    rest.split_once('"').unwrap().0.parse().unwrap()
}

/// The text that the host gives with a depth at the stop of `eye`, its depth, and the same text with the depth `depth`.
fn texts(desk: &mut Desk, eye: &Row, stop: i64) -> (String, f64) {
    let value = desk.value(eye, ("stop", Value::Int(stop)), None);
    let source = get(&value, "text").as_str().unwrap().to_owned();
    assert_eq!(get(&value, "source"), &text(&c600_digest::sha256_hex(source.as_bytes())), "never 2");
    let depth = get(&value, "depth").as_str().unwrap();
    assert_eq!(source.matches(&format!("let depth = ~24\"{depth}\";")).count(), 1, "never 2: {depth}");
    (source, depth.parse().unwrap())
}

fn with_depth(source: &str, depth: f64, other: &str) -> String {
    let now = format!("let depth = ~24\"{}\";", amount_text(source));
    assert_eq!(amount(source, "depth"), depth);
    source.replace(&now, &format!("let depth = ~24\"{other}\";"))
}

fn amount_text(source: &str) -> &str {
    source.split_once("let depth = ~24\"").unwrap().1.split_once('"').unwrap().0
}

/// Never 3: the counts are those of the count by hand, at four depths and two turns, and a slow one over the slots, which
/// looks at each slot by itself, has the same. Turns of the puzzle change none of it, since every place has its piece.
#[test]
fn the_counts_are_those_of_a_count_by_hand() {
    let mut desk = Desk::new();
    let model = &model().1.model;
    let middles: Vec<Row> = cells(1.0).into_iter().map(|(middle, _)| middle).collect();
    for turned in [false, true] {
        if turned {
            desk.solve.commit(&[1, 7, -12]);
        }
        for (eye, counted) in EYES.iter().zip(COUNTED) {
            for (depth, [all, pieces, partly]) in DEPTHS.iter().zip(counted) {
                assert_eq!(desk.counts(eye, depth), (Some(all), pieces, partly), "{eye:?} {depth}, turned: {turned}");
                let mut sides = vec![[0; 2]; NP];
                for (slot, &piece) in model.slot_piece.iter().enumerate() {
                    let front = dot(&middles[slot / 433], eye) > depth.parse().unwrap();
                    sides[piece as usize][usize::from(front)] += 1;
                }
                let of = |side: fn(&&[i32; 2]) -> bool| sides.iter().filter(side).count() as u64;
                assert_eq!((of(|[behind, _]| *behind == 0), of(|[a, b]| *a > 0 && *b > 0)), (pieces, partly));
            }
        }
    }
}

/// The pieces of the jumbled state in front of `depth`, each slot by itself and its cell carried by the exact pose, and the
/// pieces that are partly there. `named` counts those alone.
fn slow(state: &State, eye: &Row, depth: f64, named: Option<&BTreeSet<usize>>) -> (u64, u64) {
    let (_, exact, _) = model();
    let length = approximate64(&exact.model.nn).unwrap().sqrt();
    let mut front = BTreeMap::new();
    let mut sides = vec![[0; 2]; NP];
    for (slot, &piece) in exact.model.slot_piece.iter().enumerate() {
        let (pose, cell) = (state.pose_ids()[piece as usize], slot / 433);
        let front = *front.entry((pose, cell)).or_insert_with(|| {
            let (matrix, pole) = (state.pose_matrix(exact, pose), &exact.model.poles[cell]);
            let posed: [Q5; 4] = std::array::from_fn(|row| {
                (0..4).fold(Q5::zero(), |sum, column| sum.add(&matrix[row][column].mul(&pole[column])))
            });
            dot(&rows_of(&posed), eye) / length > depth
        });
        sides[piece as usize][usize::from(front)] += 1;
    }
    let of = |side: fn(&[i32; 2]) -> bool| {
        let counted = |piece: &usize| named.is_none_or(|named| named.contains(piece));
        (0..NP).filter(counted).filter(|&piece| side(&sides[piece])).count() as u64
    };
    (of(|[behind, _]| *behind == 0), of(|[a, b]| *a > 0 && *b > 0))
}

/// Never 2 and 3, with Jumble on: a piece is counted where it is posed. While every pose is one of the lattice, the 600
/// cells stand as with Jumble off and so do the counts. Once a piece stands off it, no number of cells is told, and the pieces
/// are those of a slow count that carries each cell by the exact pose.
#[test]
fn with_jumble_on_each_piece_is_counted_where_it_is_posed() {
    let mut desk = Desk::new();
    desk.solve.commit(&[1, 7]);
    desk.solve.cross("jumble.on");
    for (eye, counted) in EYES.iter().zip(COUNTED) {
        for (depth, [all, pieces, partly]) in DEPTHS.iter().zip(counted) {
            assert_eq!(desk.counts(eye, depth), (Some(all), pieces, partly), "{eye:?} {depth}");
        }
    }
    for off in [false, true] {
        desk.solve.jumbled(|pose| pose.is_none() == off);
        let state = desk.solve.layer.jumbled().unwrap().state().clone();
        assert_eq!(state.off_lattice_count() > 0, off);
        for (eye, counted) in EYES.iter().zip(COUNTED) {
            for (depth, [all, ..]) in DEPTHS.iter().zip(counted) {
                let (pieces, partly) = slow(&state, eye, depth.parse().unwrap(), None);
                let cells = (!off).then_some(all);
                assert_eq!(desk.counts(eye, depth), (cells, pieces, partly), "{eye:?} {depth}, off the lattice: {off}");
            }
        }
        let value = desk.value(&EYES[1], ("depth", text("0.25")), None);
        assert_eq!(count(&value, "off"), state.off_lattice_count() as u64);
        // What the last turn moved, by its poses.
        let named: BTreeSet<usize> = (0..NP).filter(|&piece| state.pose_ids()[piece] != 0).step_by(7).collect();
        let list: Vec<i64> = named.iter().map(|&piece| piece as i64).collect();
        let value = desk.value(&EYES[1], ("depth", text("0.25")), Some(&list));
        let (pushed, partly) = slow(&state, &EYES[1], 0.25, Some(&named));
        assert_eq!(get(&value, "named"), &told(list.len() as u64, pushed, partly));
    }
    // The state before counts again as it did: nothing of the poses of another state is kept.
    desk.solve.back();
    desk.solve.cross("jumble.off");
    let [all, pieces, partly] = COUNTED[1][1];
    assert_eq!(desk.counts(&EYES[1], DEPTHS[1]), (Some(all), pieces, partly));
}

fn told(pieces: u64, pushed: u64, partly: u64) -> Value {
    json::object([("pieces", number(pieces)), ("pushed", number(pushed)), ("partly", number(partly))])
}

/// Never 2: the pieces that a turn moved are counted where they stand after it, each once, and not at their homes.
#[test]
fn named_pieces_are_counted_where_they_stand_now() {
    let mut desk = Desk::new();
    desk.solve.commit(&[1]);
    let (_, exact, _) = model();
    let middles: Vec<Row> = cells(1.0).into_iter().map(|(middle, _)| middle).collect();
    let labels = desk.solve.layer.snapshot().labels().to_vec();
    let mut cells_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let moved: BTreeSet<usize> = labels
        .iter()
        .enumerate()
        .filter(|&(slot, &label)| slot != label as usize)
        .map(|(_, &label)| exact.model.slot_piece[label as usize] as usize)
        .collect();
    // All of them together stand in the places that they had together, so a part of them is named.
    let moved: BTreeSet<usize> = moved.into_iter().step_by(3).collect();
    for (slot, &label) in labels.iter().enumerate() {
        cells_of.entry(exact.model.slot_piece[label as usize] as usize).or_default().push(slot / 433);
    }
    let named: Vec<i64> = moved.iter().map(|&piece| piece as i64).collect();
    let twice: Vec<i64> = named.iter().chain(&named).copied().collect();
    let mut elsewhere = false;
    for eye in &EYES {
        for depth in DEPTHS {
            let front = |cell: usize| dot(&middles[cell], eye) > depth.parse().unwrap();
            let sides = |home: bool| {
                let of = |piece: &usize| match home {
                    true => exact.model.hosts(*piece).iter().map(|&cell| front(cell as usize)).collect::<Vec<_>>(),
                    false => cells_of[piece].iter().map(|&cell| front(cell)).collect(),
                };
                let sides: Vec<Vec<bool>> = moved.iter().map(of).collect();
                let pushed = sides.iter().filter(|side| side.iter().all(|&front| front)).count() as u64;
                let some = sides.iter().filter(|side| side.iter().any(|&front| front)).count() as u64;
                told(named.len() as u64, pushed, some - pushed)
            };
            let value = desk.value(eye, ("depth", text(depth)), Some(&twice));
            assert_eq!(get(&value, "named"), &sides(false), "{eye:?} {depth}");
            elsewhere |= sides(false) != sides(true);
        }
    }
    assert!(elsewhere, "the turn moved nothing over a depth, so this says nothing");
    let none = desk.value(&EYES[0], ("depth", text("0.25")), Some(&[]));
    assert_eq!(get(&none, "named"), &told(0, 0, 0));
    assert_eq!(get(&desk.value(&EYES[0], ("depth", text("0.25")), None), "named"), &Value::Null);
}

/// Never 4: with one orbit locked, with a closed layer and with every orbit locked, the same cells and pieces are pushed, and
/// the same text is given. A reading changes nothing.
#[test]
fn no_lock_has_a_part_in_what_is_pushed() {
    let mut desk = Desk::new();
    let every: Vec<i64> = (0..35).collect();
    let all = |desk: &mut Desk| -> Vec<Value> {
        let before = desk.solve.layer.revision().clone();
        let stops = (0..=STOPS).map(|stop| ("stop", Value::Int(stop)));
        let asked = stops.chain(DEPTHS.map(|depth| ("depth", text(depth))));
        let values = asked.map(|at| desk.value(&EYES[1], at, Some(&[0, 812, 177_119]))).collect();
        assert_eq!(desk.solve.layer.revision(), &before);
        values
    };
    let open = all(&mut desk);
    for orbits in [&[7][..], &every] {
        desk.solve.protect(orbits);
        assert_eq!(all(&mut desk), open, "{} orbits locked", orbits.len());
    }
}

/// Never 2: every stop of the slider, seen from forty sides, gives a depth between two cells, so that one cell or more stands
/// on either side and none near it, in a text that the own view takes. A further stop pushes as much or more.
#[test]
fn every_stop_is_a_depth_between_the_cells() {
    let mut desk = Desk::new();
    let middles: Vec<Row> = cells(1.0).into_iter().map(|(middle, _)| middle).collect();
    for turn in turns(40) {
        // As the window has it: the numbers of a binary32 matrix.
        let eye = turn[3].map(|x| f64::from(x as f32));
        let heights: Vec<f64> = middles.iter().map(|middle| dot(middle, &eye)).collect();
        let (mut before, mut lowest) = (0, f64::INFINITY);
        for stop in 1..=STOPS {
            let value = desk.value(&eye, ("stop", Value::Int(stop)), None);
            let (source, depth) = texts(&mut desk, &eye, stop);
            let pushed = heights.iter().filter(|&&height| height > depth).count() as u64;
            assert_eq!((count(&value, "cells"), count(&value, "stop")), (pushed, stop as u64));
            assert!((1..600).contains(&pushed) && pushed >= before && depth <= lowest, "stop {stop}: {pushed}");
            let near = heights.iter().map(|height| (height - depth).abs()).fold(f64::INFINITY, f64::min);
            assert!(near > 1e-7, "stop {stop}: a cell stands {near} from the depth");
            (before, lowest) = (pushed, depth);
            // The same numbers for the text while it is still drawn.
            let again = desk.value(&eye, ("depth", get(&value, "depth").clone()), None);
            for same in ["cells", "pieces", "partly", "source"] {
                assert_eq!(get(&again, same), get(&value, same), "stop {stop}");
            }
            if turn == turns(1)[0] || stop % 7 == 0 {
                stage(&source);
            }
        }
        assert!(before > 550, "the last stop pushes only {before}");
    }
}

/// The stage is the formula that it stands for, within the rounding of binary32, and nothing tears: corners that are near to
/// each other stay so, also at the depth.
#[test]
fn the_text_is_the_push_that_it_stands_for() {
    let mut desk = Desk::new();
    let corners: Vec<Row> = cells(0.76).into_iter().flat_map(|(_, corners)| corners).collect();
    for (turn, stop) in turns(5).iter().zip([3, 7, 10, 15, 18]) {
        let (source, depth) = texts(&mut desk, &turn[3], stop);
        let (outwards, back) = (amount(&source, "outwards"), amount(&source, "back"));
        let stage = stage(&source);
        for (number, corner) in corners.iter().enumerate() {
            let at = apply(turn, corner).map(|x| x as f32);
            let [x, y, z, w] = at.map(f64::from);
            let plain = [x, y, z].map(|x| f64::from(1.18f32) * x / (f64::from(1.18f32) - w));
            let push = ((w - depth) * 4.0).clamp(0.0, 1.0);
            let wider = 1.0 + outwards * push;
            let meant = [plain[0] * wider, plain[1] * wider, plain[2] - back * push];
            let made = drawn(&stage, at);
            let apart = (0..3).map(|i| (f64::from(made[i]) - meant[i]).abs()).fold(0.0, f64::max);
            assert!(apart < 2e-5, "corner {number}: {made:?}, and {meant:?} is meant");
            let mut beside = at;
            beside[number % 4] += 1e-3;
            let beside = drawn(&stage, beside);
            let apart = (0..3).map(|i| (beside[i] - made[i]).abs()).fold(0.0, f32::max);
            assert!(apart < 0.05, "corner {number}: a step of 1e-3 is one of {apart}");
        }
    }
}

/// Never 1: every corner of every cell stands in the picture, before the camera and behind nothing that the core cuts off, at
/// every stop of the slider and from ten sides, and no step of it goes out of the frame.
#[test]
fn nothing_goes_out_of_the_picture() {
    let mut desk = Desk::new();
    let corners: Vec<Row> = cells(0.76).into_iter().flat_map(|(_, corners)| corners).collect();
    let (ready, depth) = texts(&mut desk, &EYES[0], 10);
    for other in ["1", "0.5", "0.25", "0", "-0.25", "-0.5", "-0.75", "-1"] {
        let stage = stage(&with_depth(&ready, depth, other));
        for turn in turns(10) {
            for corner in &corners {
                let [x, y, z] = drawn(&stage, apply(&turn, corner).map(|x| x as f32));
                // The camera of the views stands at 5 and sees from 0.05 to 100; its picture is square at the least.
                let away = 5.0 - z;
                let edge = x.abs().max(y.abs()) * 1.15 / away;
                assert!((0.05..100.0).contains(&away) && edge < 0.92, "{other}: {edge} at {away}");
            }
        }
    }
}

/// Never 5: at the first stop there is no text, so that the core draws its ordinary picture, and the text with a depth in
/// front of all cells is that picture to the last bit.
#[test]
fn nothing_pushed_is_the_ordinary_picture() {
    let mut desk = Desk::new();
    let value = desk.value(&EYES[1], ("stop", Value::Int(0)), None);
    for none in ["depth", "source", "text"] {
        assert_eq!(get(&value, none), &Value::Null);
    }
    assert_eq!(["stop", "cells", "pieces", "partly"].map(|name| count(&value, name)), [0; 4]);
    let (source, depth) = texts(&mut desk, &EYES[1], 10);
    let stage = stage(&with_depth(&source, depth, "1.5"));
    let corners: Vec<Row> = cells(1.0).into_iter().flat_map(|(_, corners)| corners).collect();
    for turn in turns(4) {
        for corner in &corners {
            let at = apply(&turn, corner).map(|x| x as f32);
            assert_eq!(drawn(&stage, at).map(f32::to_bits), ordinary(at).map(f32::to_bits), "{at:?}");
        }
    }
}

#[test]
fn another_request_is_refused() {
    let mut desk = Desk::new();
    let good = || asked(&EYES[1], ("stop", Value::Int(3)), None);
    let with = |key: &str, value: Option<Value>| {
        let Value::Object(mut fields) = good() else { unreachable!() };
        fields.remove(key);
        value.into_iter().for_each(|value| drop(fields.insert(key.to_owned(), value)));
        Value::Object(fields)
    };
    let eye = |eye: &[f64]| Some(list(eye.iter().copied().map(real)));
    let at = |depth: &str| asked(&EYES[1], ("depth", text(depth)), None);
    for bad in [
        with("eye", None),
        with("eye", eye(&[0.0, 0.0, 1.0])),
        with("eye", eye(&[0.0, 0.0, 0.0, 0.5])),
        with("eye", eye(&[0.0, 0.0, 0.0, 0.0])),
        with("stop", None),
        with("stop", Some(Value::Int(-1))),
        with("stop", Some(Value::Int(STOPS + 1))),
        with("stop", Some(text("3"))),
        with("depth", Some(text("0.25"))),
        with("named", Some(letters(&[177_120]))),
        with("named", Some(letters(&[-1]))),
        // No list is longer than the puzzle has pieces, so that none holds the window up.
        with("named", Some(letters(&vec![0; NP + 1]))),
        with("named", Some(text("all"))),
        with("more", Some(Value::Null)),
        // Numbers that no answer gave: another way to write one, one that binary32 does not hold, and a text of its own.
        at("0.250"),
        at("+0.25"),
        at("0.1"),
        at("1e-1"),
        at("NaN"),
        at("2"),
        at("0\"; let back = ~24\"0"),
    ] {
        let answer = desk.answer(&bad);
        assert_eq!(get(&answer, "refused.code"), &text(code::ARGUMENT_FORM), "{}", bad.canonical());
        assert_eq!(get(&answer, "value"), &Value::Null);
    }
    assert_eq!(get(&desk.answer(&good()), "refused"), &Value::Null);
}
