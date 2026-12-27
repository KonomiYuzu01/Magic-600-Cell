//! P7-02 acceptance tests: compares `observations::live_observation` against independent kernel oracle calls on
//! solved, I_a prefixes 1, 2 and 8, a deep export (`ia-k3000-s7302.json`), and the start states of
//! `renderer/shell/k2_reference/ej_words.json`, plus rules 1 to 6 (exact zeros, undefined blocked rims, pending
//! uncertain rows, complete totals only, budget/cancel stopping, canonical non-collision across cuts, bounds checks).

mod common;

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_display::jumble::{contacts, observations as obs, Missing};
use c600_display::pick::Partial;
use c600_jumble::model::POLES;
use c600_jumble::observe::{self, cuts, Batch, Rows, Scope};
use c600_jumble::state::{Cancel, Halt, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Engine;
use c600_kernel::json::{self, Value};

use common::assets;

const WHOLE: Batch = Batch { chunk: 1 << 12, budget: None, cancel_after: None };

struct Fixture {
    engine: Engine,
    menu: Arc<Menu>,
    records: Vec<Value>,
}

fn repo() -> PathBuf {
    assets().join("..")
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let engine = Engine::load(&assets()).expect("the jumbling model loads");
        let parsed =
            json::parse(&std::fs::read(repo().join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
        let menu = Arc::new(Menu::from_record(&engine, parsed.get("menu").unwrap()).unwrap());
        let records = parsed.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap().to_vec();
        Fixture { engine, menu, records }
    })
}

fn replay_records(n: usize) -> State {
    let f = fixture();
    let mut state = State::new(Some(f.menu.clone()));
    for (i, rec) in f.records[..n].iter().enumerate() {
        let twist = Twist::from_record(&f.engine, rec).unwrap();
        assert_eq!(state.apply(&f.engine, &twist, None, &[]).unwrap().status, Status::Admissible, "record {i}");
    }
    state
}

#[test]
fn early_and_whole_are_identical_for_every_worker_count() {
    let e = &fixture().engine;
    let state = replay_records(40);
    assert!(state.coset_count() > 16);
    observe::tables(e).unwrap();
    // Interrupt a parallel read after counting the pieces, while its frame readers are active.
    let calls = Cell::new(0);
    let stop = || {
        calls.set(calls.get() + 1);
        calls.get() > state.pose_ids().len().div_ceil(4096) + 1
    };
    let stopped =
        obs::live_observation_parts(e, &mut state.clone(), None, &WHOLE, None, Cancel(Some(&stop)), 4, |_| {
            panic!("a cancelled read offered a part")
        });
    assert_eq!(stopped.unwrap_err(), Missing::Incomplete { row: "J07", status: "cancelled".to_owned() });
    for budget in [None, Some(1)] {
        let one = obs::live_observation(e, &mut state.clone(), Some(56), &WHOLE, budget).unwrap();
        let metadata = one.canonical_metadata();
        for workers in [1, 2, 4, 2] {
            let mut first = None;
            let whole = obs::live_observation_parts(
                e,
                &mut state.clone(),
                Some(56),
                &WHOLE,
                budget,
                Cancel::NEVER,
                workers,
                |part| first = Some(part),
            )
            .unwrap();
            let first = first.unwrap();
            for key in ["state_digest", "heights", "off_lattice"] {
                assert_eq!(first.get(key), metadata.get(key));
            }
            assert_eq!(first.get("domains"), Some(&Value::Int(one.domains.len() as i64)));
            assert_eq!(whole.canonical_bytes(), one.canonical_bytes());
        }
    }
}

fn replay_letters(letters: &Value) -> State {
    let f = fixture();
    let mut state = State::new(Some(f.menu.clone()));
    let mut by_cap: Vec<Option<Vec<Twist>>> = vec![None; POLES];
    for (i, pair) in letters.as_array().unwrap().iter().enumerate() {
        let pair = pair.as_array().unwrap();
        let (cap, item) = (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize);
        let twists = by_cap[cap].get_or_insert_with(|| f.menu.for_cap(&f.engine, cap).unwrap());
        assert_eq!(state.apply(&f.engine, &twists[item], None, &[]).unwrap().status, Status::Admissible, "letter {i}");
    }
    state
}

fn assert_matches_oracle(label: &str, state: &State, named_cap: Option<u32>, live: &obs::LiveObservation) {
    let f = fixture();
    let mut oracle = state.clone();
    assert_eq!(
        (live.form.as_str(), &live.identity, live.named_cap),
        (obs::LIVE_FORM, &f.engine.identity(state.menu()), named_cap),
        "{label}"
    );
    assert_eq!(
        (live.state_digest.as_str(), live.complete, live.rim_complete, live.uncertain_caps),
        (state.digest(&f.engine).as_str(), true, true, 0),
        "{label}"
    );

    let h = observe::heights(&f.engine, state).unwrap();
    let off = h.get("off").and_then(Value::as_i64).unwrap() as u64;
    let hc = h.get("height_counts").and_then(Value::as_object).unwrap();
    let bins: Vec<_> =
        hc.iter().filter(|(k, _)| k.as_str() != "max_above_6").map(|(k, v)| (k.clone(), v.as_i64().unwrap())).collect();
    assert_eq!(
        (live.on_lattice, live.off_lattice, &live.heights.bins, live.heights.max_above_6),
        (off == 0, off, &bins, hc.get("max_above_6").and_then(Value::as_i64)),
        "{label}"
    );
    assert_eq!(
        (live.heights.max_above_6.is_some(), live.max_left_height, live.phi),
        (
            live.heights.bin("n_above_6") > 0,
            h.get("max_left_height").and_then(Value::as_i64).unwrap(),
            h.get("phi").and_then(Value::as_i64).unwrap()
        ),
        "{label}"
    );

    let sf = observe::seam_facts(&f.engine, &mut oracle, Scope::All, &WHOLE, Rows::None, None).unwrap();
    let (totals, st) = (live.seams.totals.expect("complete totals"), sf.get("totals").unwrap());
    let u = |v: &Value, k: &str| v.get(k).and_then(Value::as_i64).unwrap() as u64;
    assert_eq!(
        (live.seams.status, totals.total_n, totals.on_grip, totals.off_grip, totals.aligned),
        (
            obs::ReadStatus::Complete,
            u(st, "total_N"),
            u(st, "on_grip_mismatches"),
            u(st, "off_grip_mismatches"),
            u(st, "aligned")
        ),
        "{label}"
    );
    assert_eq!(
        (totals.total_n, live.seams.cells, live.seams.domains),
        (totals.on_grip + totals.off_grip, u(&sf, "cells"), u(&sf, "domains")),
        "{label}"
    );

    let summary = cuts::rim_summary(&f.engine, &mut oracle, None, None).unwrap();
    let rows = summary.get("rows").and_then(Value::as_array).unwrap();
    assert_eq!((live.caps.len(), rows.len()), (POLES, POLES), "{label}");
    let mut grip_sum = 0i64;
    for (cap, row) in live.caps.iter().zip(rows) {
        assert_eq!(cap.status, row.get("status").and_then(Value::as_str).unwrap(), "{label} cap {}", cap.cap);
        match cap.status.as_str() {
            "admissible" => {
                let rim = cap.rim.expect("admissible rim");
                assert_eq!(
                    (cap.blocked, cap.undefined.as_deref(), rim.n, rim.floor),
                    (
                        Some(false),
                        None,
                        row.get("N_c").and_then(Value::as_i64).unwrap(),
                        row.get("F_c").and_then(Value::as_i64).unwrap()
                    )
                );
                grip_sum += rim.n;
            }
            "blocked" => assert_eq!(
                (cap.blocked, cap.rim, cap.undefined.as_deref()),
                (Some(true), None, Some("cap_not_admissible"))
            ),
            other => panic!("{label}: unexpected {other}"),
        }
    }
    assert_eq!(live.grip_n, Partial::Total(grip_sum), "{label}");
    match named_cap {
        None => assert!(live.named_cap_summary.is_none(), "{label}: no default named cap"),
        Some(c) => {
            let nc = live.named_cap_summary.as_ref().unwrap();
            let cap_sf =
                observe::seam_facts(&f.engine, &mut oracle, Scope::Cap(i64::from(c)), &WHOLE, Rows::None, None)
                    .unwrap();
            if nc.status == "admissible" {
                let want = cap_sf.get("totals").and_then(|t| t.get("N_c")).and_then(Value::as_i64).unwrap() as u64;
                assert_eq!((nc.cap, nc.on_cap, nc.off_cap), (c, Some(want), Some(totals.total_n - want)), "{label}");
            } else {
                assert_eq!((nc.cap, nc.rim, nc.on_cap, nc.off_cap), (c, None, None, None), "{label}");
            }
        }
    }

    let tables = observe::tables(&f.engine).unwrap();
    assert_eq!(
        (
            live.pose_ids.as_slice(),
            live.poses.len(),
            live.poses[0].kidx,
            live.domains[live.lattice_domain as usize].as_str()
        ),
        (state.pose_ids(), state.poses().len(), Some(0), tables.lattice_key()),
        "{label}"
    );
    let mut counts = vec![0u64; state.poses().len()];
    for &pid in state.pose_ids() {
        counts[pid as usize] += 1;
    }
    for (pid, (row, pose)) in live.poses.iter().zip(state.poses()).enumerate() {
        let tf = tables.facts(&f.engine, pose).unwrap();
        let step = match tf.dl {
            ..=0 => 0,
            1..=2 => 1,
            3..=4 => 2,
            5..=6 => 3,
            _ => 4,
        };
        assert_eq!(
            (
                row.kidx,
                live.domains[row.domain as usize].as_str(),
                row.heights,
                row.branches,
                row.count,
                row.height_step
            ),
            (pose.kidx(), tf.domain.as_str(), [tf.dl, tf.dr], [tf.bl, tf.br], counts[pid], step),
            "{label} pose {pid}"
        );
    }

    let graph = contacts::contact_graph(&f.engine, state).unwrap();
    let cs = live.contacts.as_ref().expect("contacts");
    let idx: Vec<u32> = graph.keys.iter().map(|k| live.domains.binary_search(k).unwrap() as u32).collect();
    let mut edges: Vec<_> = graph
        .edges
        .iter()
        .map(|e| {
            let (a, b) = (idx[e.a as usize], idx[e.b as usize]);
            contacts::Contact { a: a.min(b), b: a.max(b), on_grip: e.on_grip, off_grip: e.off_grip }
        })
        .collect();
    edges.sort_by_key(|e| (e.a, e.b));
    assert_eq!(
        (&cs.edges, cs.seam_faces, cs.planes, cs.tests, cs.classes[live.lattice_domain as usize]),
        (&edges, graph.seam_faces, graph.planes, graph.tests, 0),
        "{label}"
    );
    for e in &cs.edges {
        if e.a != live.lattice_domain && e.b != live.lattice_domain {
            let (ca, cb) = (cs.classes[e.a as usize], cs.classes[e.b as usize]);
            assert!(ca == 7 || cb == 7 || ca != cb, "{label}: touching domains share class {ca}");
        }
    }
    assert!(live.poses.iter().all(|r| r.contact_class == Some(cs.classes[r.domain as usize])), "{label}");
    assert_eq!(live.byte_len(), live.canonical_bytes().len() as u64, "{label}");
}

#[test]
fn p7_02_solved_and_ia_prefixes_match_independent_oracle() {
    let f = fixture();
    let mut solved = State::new(Some(f.menu.clone()));
    let s0 = obs::live_observation(&f.engine, &mut solved, None, &WHOLE, None).expect("solved");
    assert_matches_oracle("solved(none)", &solved, None, &s0);
    assert!(
        s0.on_lattice && s0.off_lattice == 0 && s0.seams.totals.unwrap().total_n == 0 && s0.grip_n == Partial::Total(0)
    );
    let sc0 = obs::live_observation(&f.engine, &mut solved, Some(0), &WHOLE, None).expect("solved c0");
    assert_matches_oracle("solved(cap 0)", &solved, Some(0), &sc0);
    assert_eq!(
        (sc0.named_cap_summary.as_ref().unwrap().on_cap, sc0.named_cap_summary.as_ref().unwrap().off_cap),
        (Some(0), Some(0))
    );
    for n in [1usize, 2, 8] {
        let mut state = replay_records(n);
        let live = obs::live_observation(&f.engine, &mut state, None, &WHOLE, None).expect("prefix");
        assert_matches_oracle(&format!("I_a[{n}](none)"), &state, None, &live);
        assert!(!live.on_lattice && live.off_lattice > 0);
        let open = live.caps.iter().find(|c| c.rim.is_some_and(|r| r.n > 0)).unwrap().cap;
        let blocked = live.caps.iter().find(|c| c.status == "blocked").unwrap().cap;
        for cap in [open, blocked] {
            let named = obs::live_observation(&f.engine, &mut state, Some(cap), &WHOLE, None).expect("named");
            assert_matches_oracle(&format!("I_a[{n}](cap {cap})"), &state, Some(cap), &named);
        }
    }
}

#[test]
fn p7_02_deep_and_ej_starts_match_oracle_and_report_timings() {
    let f = fixture();
    let deep_json = json::parse(
        &std::fs::read(
            repo().join("research/jumbling/restoration/11-scramble-census/runs/heights/ia-k3000-s7302.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut deep = replay_letters(deep_json.get("history").unwrap());
    let (t0, live_deep) =
        (Instant::now(), obs::live_observation(&f.engine, &mut deep, None, &WHOLE, None).expect("deep cold"));
    let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (t1, warm_deep) =
        (Instant::now(), obs::live_observation(&f.engine, &mut deep, None, &WHOLE, None).expect("deep warm"));
    let warm_ms = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!((live_deep.canonical_bytes(), live_deep.digest()), (warm_deep.canonical_bytes(), warm_deep.digest()));
    assert_matches_oracle("deep-1", &deep, None, &live_deep);
    let tracked_path = repo().join("tools/looklab/data/samples/jumble/deep-1/contact.json");
    if tracked_path.is_file() {
        let tracked = json::parse(&std::fs::read(&tracked_path).unwrap()).unwrap();
        let want: Vec<u8> = tracked
            .get("classes")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as u8)
            .collect();
        assert_eq!(live_deep.contacts.as_ref().unwrap().classes, want, "deep-1 DSatur classes");
    }
    eprintln!(
        "P7-02 deep-1: poses={} domains={} N={} bytes={} cold_ms={:.1} warm_ms={:.1}",
        live_deep.poses.len(),
        live_deep.domains.len(),
        live_deep.seams.totals.unwrap().total_n,
        live_deep.byte_len(),
        cold_ms,
        warm_ms
    );
    let ej_path = repo().join("renderer/shell/k2_reference/ej_words.json");
    if ej_path.is_file() {
        let ej = json::parse(&std::fs::read(&ej_path).unwrap()).unwrap();
        let mut saw_above_6 = false;
        for entry in ej
            .get("states")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter(|s| s.get("hidden") == Some(&Value::Bool(false)))
        {
            let name = entry.get("name").and_then(Value::as_str).unwrap();
            let mut state = replay_letters(entry.get("word").unwrap());
            assert_eq!(state.digest(&f.engine), entry.get("state_digest").and_then(Value::as_str).unwrap(), "{name}");
            let (t0, live) =
                (Instant::now(), obs::live_observation(&f.engine, &mut state, None, &WHOLE, None).expect("ej cold"));
            let cold = t0.elapsed().as_secs_f64() * 1000.0;
            let (t1, warm_obs) =
                (Instant::now(), obs::live_observation(&f.engine, &mut state, None, &WHOLE, None).expect("ej warm"));
            let warm = t1.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(live.canonical_bytes(), warm_obs.canonical_bytes(), "{name}");
            assert_matches_oracle(name, &state, None, &live);
            if live.heights.bin("n_above_6") > 0 {
                saw_above_6 = true;
                assert_eq!(live.heights.max_above_6, Some(8), "{name}");
            }
            eprintln!(
                "P7-02 {name}: poses={} domains={} N={} bytes={} cold_ms={:.1} warm_ms={:.1}",
                live.poses.len(),
                live.domains.len(),
                live.seams.totals.unwrap().total_n,
                live.byte_len(),
                cold,
                warm
            );
        }
        assert!(saw_above_6, "EJ8 must exercise n_above_6 > 0 and max_above_6 = Some(8)");
    }
}

#[test]
fn p7_02_uncertain_cutoff_cancelled_noncollision_and_bounds() {
    let f = fixture();
    let (mut s1, mut s2) = (replay_records(1), replay_records(2));
    let cut = Batch { chunk: 1, budget: Some(1), cancel_after: None };
    let (p1, p2) = (
        obs::live_observation(&f.engine, &mut s1, Some(0), &cut, Some(0)).unwrap(),
        obs::live_observation(&f.engine, &mut s2, Some(0), &cut, Some(0)).unwrap(),
    );
    for (tag, p) in [("s1", &p1), ("s2", &p2)] {
        assert!(!p.complete && !p.rim_complete && p.uncertain_caps > 0, "{tag}");
        assert_eq!(
            (p.seams.status, p.seams.totals, &p.grip_n),
            (obs::ReadStatus::CutOff, None, &Partial::Undefined("uncertain_caps".to_owned())),
            "{tag}"
        );
        assert!(p.contacts.is_none() && p.poses.iter().all(|r| r.contact_class.is_none()), "{tag}");
        let pending = p.caps.iter().find(|c| c.status == "uncertain").expect("pending cap");
        assert_eq!(
            (pending.blocked, pending.rim, pending.undefined.as_deref()),
            (None, None, Some("uncertain_under_budget")),
            "{tag}"
        );
        assert_eq!(p.named_cap_summary.as_ref().unwrap().off_cap, None, "{tag}");
    }
    assert_ne!(p1.state_digest, p2.state_digest);
    assert_ne!((p1.canonical_bytes(), p1.digest()), (p2.canonical_bytes(), p2.digest()));
    let cancelled = Batch { chunk: 1, budget: None, cancel_after: Some(0) };
    assert_eq!(
        obs::live_observation(&f.engine, &mut s1, None, &cancelled, None).err(),
        Some(Missing::Incomplete { row: "J07", status: "cancelled".to_owned() })
    );
    assert_eq!(
        obs::live_observation(&f.engine, &mut s1, Some(POLES as u32), &WHOLE, None).err(),
        Some(Missing::NoSuchCap { cap: POLES as u32 })
    );
    let zero_chunk = Batch { chunk: 0, budget: None, cancel_after: None };
    assert_eq!(
        obs::live_observation(&f.engine, &mut s1, None, &zero_chunk, None).err(),
        Some(Missing::Malformed { row: "J07", field: "chunk" })
    );
    assert!(contacts::contact_classes(2, Some(2), &[]).is_err());
    assert!(contacts::contact_classes(2, None, &[contacts::Contact { a: 0, b: 0, on_grip: true, off_grip: false }])
        .is_err());
    assert!(contacts::contact_classes(2, None, &[contacts::Contact { a: 0, b: 5, on_grip: true, off_grip: false }])
        .is_err());
}

/// One of the three visible expert starts, by name.
fn visible_start(name: &str) -> State {
    assert!(["EJ4", "EJ6", "EJ8"].contains(&name), "no such start: {name}");
    let ej = json::parse(&std::fs::read(repo().join("renderer/shell/k2_reference/ej_words.json")).unwrap()).unwrap();
    let states = ej.get("states").and_then(Value::as_array).unwrap();
    let entry = states.iter().find(|s| s.get("name").and_then(Value::as_str) == Some(name)).unwrap();
    assert_eq!(entry.get("hidden"), Some(&Value::Bool(false)), "{name} is a visible start");
    replay_letters(entry.get("word").unwrap())
}

/// What `read` answers when it is told to stop from its question number `at` on, and how many questions it asked.
fn stopped_at<T>(at: u64, read: impl FnOnce(Cancel) -> T) -> (T, u64) {
    let asked = Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() >= at
    };
    let answer = read(Cancel(Some(&stop)));
    (answer, asked.get())
}

/// P7-03: a read that is told to stop, at whichever of its questions, does nothing more: it asks nothing further and has
/// no answer. The live read asks as often as its parts do, so none of them runs unasked, and the caps' read asks at
/// least once for each cap. The next read of the same state is whole.
#[test]
fn p7_03_a_read_told_to_stop_does_nothing_more_and_leaves_the_next_one_whole() {
    let e = &fixture().engine;
    let state = replay_records(8);
    let whole = obs::live_observation(e, &mut state.clone(), Some(56), &WHOLE, None).unwrap();
    // Each read says whether it was cancelled.
    let cap =
        |cancel: Cancel| state.clone().classify_until(e, 56, false, false, None, cancel).err() == Some(Halt::Cancelled);
    let seams = |cancel: Cancel| {
        observe::seam_facts_until(e, &mut state.clone(), Scope::All, &WHOLE, Rows::None, None, cancel)
            == Err(Halt::Cancelled)
    };
    let rims =
        |cancel: Cancel| cuts::rim_summary_until(e, &mut state.clone(), None, None, cancel) == Err(Halt::Cancelled);
    let touching = |cancel: Cancel| contacts::contact_graph_until(e, &state, cancel).err() == Some(Halt::Cancelled);
    let cancelled = Missing::Incomplete { row: "J07", status: "cancelled".to_owned() };
    let live = |cancel: Cancel| {
        obs::live_observation_until(e, &mut state.clone(), None, &WHOLE, None, cancel).err() == Some(cancelled.clone())
    };
    let heights = |cancel: Cancel| observe::height_totals_until(e, &state, 1, cancel) == Err(Halt::Cancelled);
    let reads: [(&str, &dyn Fn(Cancel) -> bool); 6] = [
        ("a cap", &cap),
        ("the heights", &heights),
        ("the seams", &seams),
        ("the rims", &rims),
        ("the contacts", &touching),
        ("the whole", &live),
    ];
    let questions = reads.map(|(name, read)| {
        let (cancelled, asked) = stopped_at(u64::MAX, read);
        assert!(!cancelled && asked > 0, "{name}: {asked}");
        for at in (0..6).map(|part| 1 + (asked - 1) * part / 5) {
            assert_eq!(stopped_at(at, read), (true, at), "{name}, told to stop at question {at} of {asked}");
        }
        asked
    });
    let [_, heights, seams, rims, touching, live] = questions;
    assert_eq!(live, heights + 1 + seams + rims + touching); // also check after the early callback
    assert!(rims >= POLES as u64, "{rims}");
    let again = obs::live_observation_until(e, &mut state.clone(), Some(56), &WHOLE, None, Cancel(Some(&|| false)));
    assert_eq!(again.unwrap().canonical_bytes(), whole.canonical_bytes());
}

/// P7-03: naming a cap on an observation is the reading that a read of the state with that cap named gives, and the
/// form says that the contact classes are for display.
#[test]
fn p7_03_a_named_cap_is_read_from_the_observation_and_the_classes_are_for_display() {
    let e = &fixture().engine;
    let mut state = replay_records(8);
    let live = obs::live_observation(e, &mut state, None, &WHOLE, None).unwrap();
    let find = |status: &str| live.caps.iter().find(|c| c.status == status && c.cap > 0).unwrap().cap;
    for cap in [0, find("admissible"), find("blocked"), 599] {
        let named = obs::live_observation(e, &mut state, Some(cap), &WHOLE, None).unwrap();
        assert_eq!(live.named(cap).ok(), named.named_cap_summary, "cap {cap}");
        assert_eq!(live.named(cap).unwrap().to_json(), *named.canonical_metadata().get("named_cap_summary").unwrap());
    }
    assert_eq!(live.named(600).err(), Some(Missing::NoSuchCap { cap: 600 }));
    let metadata = live.canonical_metadata();
    let of = |field: &str| metadata.get("contacts").and_then(|c| c.get(field)).and_then(Value::as_str);
    assert_eq!((of("use"), of("arithmetic"), of("tolerance")), (Some("display"), Some("binary64"), Some("1e-7")));
}

/// How long a read of the deepest visible start goes on after its flag is set, over its whole length: with the pose
/// facts of a new state still to make, and with them known.
#[test]
#[ignore = "a measurement: run it in a release build, by name"]
fn p7_03_measure_how_soon_a_cancelled_read_ends() {
    let e = &fixture().engine;
    let deep = visible_start("EJ8");
    // The model's own tables are built once per process and by no state: they are not what a flag ends.
    observe::tables(e).unwrap();
    contacts::contact_graph(e, &replay_records(1)).unwrap();
    let flag = AtomicBool::new(false);
    let ended_after = |wait: Duration| {
        flag.store(false, Ordering::Relaxed);
        std::thread::scope(|scope| {
            let mut state = deep.clone();
            let flag = &flag;
            let read = scope.spawn(move || {
                let stop = || flag.load(Ordering::Relaxed);
                let halted =
                    obs::live_observation_until(e, &mut state, None, &WHOLE, None, Cancel(Some(&stop))).is_err();
                (halted, Instant::now())
            });
            std::thread::sleep(wait);
            let set = Instant::now();
            flag.store(true, Ordering::Relaxed);
            let (halted, ended) = read.join().unwrap();
            halted.then(|| ended.saturating_duration_since(set).as_secs_f64() * 1000.0)
        })
    };
    for part in ["facts still to make", "facts known"] {
        let mut late: Vec<f64> = (0..60).filter_map(|i| ended_after(Duration::from_millis(5 + 61 * i))).collect();
        late.sort_by(f64::total_cmp);
        println!(
            "EJ8, {part}: {} reads ended {:.1} ms after the flag in the middle, {:.1} ms at most",
            late.len(),
            late[late.len() / 2],
            late[late.len() - 1]
        );
    }
}

/// The seconds of each part of a live observation, for one start in a process of its own: `C600_MEASURE_START` names
/// it (`M8`, `EJ4`, `EJ6` or `EJ8`), `C600_MEASURE_STOP=replay` ends after the replay, for the memory before the read, and
/// `C600_MEASURE_STOP=cold` after the process's first read.
#[test]
#[ignore = "a measurement: run it in a release build, by name"]
fn p7_03_measure_the_parts_of_one_start() {
    let f = fixture();
    let name = std::env::var("C600_MEASURE_START").expect("C600_MEASURE_START names the start");
    let start = if name == "M8" { replay_records(2) } else { visible_start(&name) };
    let stop = std::env::var("C600_MEASURE_STOP").unwrap_or_default();
    if stop == "replay" {
        return;
    }
    let e = &f.engine;
    if stop == "cold" {
        let mut state = start.clone();
        let t = Instant::now();
        obs::live_observation(e, &mut state, None, &WHOLE, None).unwrap();
        println!("{name} first read of the process: {:.3} s", t.elapsed().as_secs_f64());
        return;
    }
    let timed = |part: &str, run: &mut dyn FnMut(&mut State)| {
        let mut seconds: Vec<f64> = (0..3)
            .map(|_| {
                let mut state = start.clone();
                let t = Instant::now();
                run(&mut state);
                t.elapsed().as_secs_f64()
            })
            .collect();
        let first = seconds[0];
        seconds.sort_by(f64::total_cmp);
        println!("{name} {part}: first {first:.3} s, smallest {:.3} s, middle {:.3} s", seconds[0], seconds[1]);
    };
    timed("tables", &mut |_| assert!(observe::tables(e).is_ok()));
    timed("pose rows", &mut |s| drop(observe::pose_rows(e, s).unwrap()));
    timed("heights", &mut |s| drop(observe::heights(e, s).unwrap()));
    timed("seams", &mut |s| drop(observe::seam_facts(e, s, Scope::All, &WHOLE, Rows::None, None).unwrap()));
    timed("rims", &mut |s| drop(cuts::rim_summary(e, s, None, None).unwrap()));
    timed("contacts", &mut |s| drop(contacts::contact_graph(e, s).unwrap()));
    timed("digest", &mut |s| drop(s.digest(e)));
    timed("clone", &mut |s| drop(s.clone()));
    let mut caps: Vec<(f64, &str)> = Vec::new();
    let mut state = start.clone();
    for cap in 0..POLES {
        let t = Instant::now();
        let status = state.classify(e, cap, false, true, None).unwrap().status();
        caps.push((t.elapsed().as_secs_f64(), status.as_str()));
    }
    let sum = |of: &str| caps.iter().filter(|(_, s)| *s == of).map(|(t, _)| t).sum::<f64>();
    let longest = caps.iter().map(|(t, _)| *t).fold(0.0, f64::max);
    let (open, blocked) = (sum("admissible"), sum("blocked"));
    println!("{name} caps: admissible {open:.3} s, blocked {blocked:.3} s, the longest one {longest:.3} s");
    let mut last = None;
    timed("whole", &mut |s| last = Some(obs::live_observation(e, s, Some(56), &WHOLE, None).unwrap()));
    let live = last.unwrap();
    timed("metadata", &mut |_| drop(live.canonical_metadata().canonical()));
    let contacts = live.contacts.as_ref().unwrap();
    println!(
        "{name}: poses {} domains {} off {} N {} seam cells {} edges {} tests {} metadata {} bytes blocked {}",
        live.poses.len(),
        live.domains.len(),
        live.off_lattice,
        live.seams.totals.unwrap().total_n,
        live.seams.cells,
        contacts.edges.len(),
        contacts.tests,
        live.canonical_metadata().canonical().len(),
        live.caps.iter().filter(|c| c.status == "blocked").count(),
    );
}
