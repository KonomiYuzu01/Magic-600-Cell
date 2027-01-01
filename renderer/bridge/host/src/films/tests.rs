//! The rules for a replay (`docs/progress/1.0/wiring-2/W8-window.md`, "Must never happen") without a window: the clock and
//! the steps of a film. `tests/replay/mod.rs` has them with the record pane.
use super::*;
use crate::past::build_bundle;
use c600_command::film::film_source;
use c600_command::{Caller, CommandLayer, History, MemoryStore, Secret, Table, Transaction, TransactionKind};
use c600_display::{array::Array, produce::full_set};
use c600_kernel::{Kernel, ProtectedSet, SLOTS};
use std::sync::OnceLock;

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&assets).unwrap())).clone()
}

/// How many different words a crafted solve has. It makes them one after the other and then takes them back, again and
/// again, so that no step ends where the one before it did.
const WORDS: u64 = 20;

/// A solve with many steps that nobody had to make.
struct Long {
    job: Job,
    /// The digest after so many words.
    digests: Vec<String>,
    /// The action of each step; the first is the start. Every hundredth action moves nothing.
    entries: Vec<u64>,
}

impl Long {
    /// `wrong`: the steps after which the journal says another digest than the state has.
    fn new(steps: u64, turns: usize, wrong: &[u64]) -> Long {
        let k = kernel();
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut letter = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (1 + seed % 1_200) as i64 * if seed >> 63 == 0 { 1 } else { -1 }
        };
        let words: Vec<Vec<i64>> = (0..WORDS).map(|_| (0..turns).map(|_| letter()).collect()).collect();
        let mut state = k.solved();
        let mut digests = vec![state.digest().to_owned()];
        for word in &words {
            let mut way = k.replay(&state, &ProtectedSet::none()).unwrap();
            way.push(word).unwrap();
            let c600_kernel::Derivation::Derived(end) = way.finish() else { panic!() };
            state = end.state;
            digests.push(state.digest().to_owned());
        }
        let (table, key, store) = (Table::h08(), Secret::fixed([0; 32]), MemoryStore::default());
        let layer = CommandLayer::new(k.clone(), table, key, store, "film", k.solved(), ProtectedSet::none());
        let (mut transactions, mut entries) = (Vec::new(), vec![0]);
        let push = |transactions: &mut Vec<Transaction>, kind, recipe, post: String| {
            let order = transactions.len() as u64 + 1;
            transactions.push(Transaction {
                kind,
                event: format!("e{order}"),
                order,
                target: None,
                caller: Caller::Shell,
                command: format!("shell/{order}"),
                row: "operation.execute".into(),
                request: String::new(),
                literal: String::new(),
                pre: String::new(),
                post,
                revision: layer.revision().clone(),
                recipe,
                orbits: Vec::new(),
                confirm: false,
                job: None,
                result: None,
                record: None,
                policy: None,
                records: Vec::new(),
                rotation: None,
                rotations: Vec::new(),
                crossing: None,
                block: None,
                blocks: Vec::new(),
                budget: None,
                history: None,
            });
            order
        };
        for step in 1..=steps {
            let at = (step - 1) % (2 * WORDS);
            let moves = match at < WORDS {
                true => words[at as usize].clone(),
                false => words[(2 * WORDS - 1 - at) as usize].iter().rev().map(|letter| -letter).collect(),
            };
            let moves = Value::Array(moves.into_iter().map(Value::Int).collect());
            let recipe = Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]);
            let post = digests[(depth(step) + 3 * usize::from(wrong.contains(&step))) % digests.len()].clone();
            entries.push(push(&mut transactions, TransactionKind::Commit, recipe, post.clone()));
            if step % 99 == 0 {
                push(&mut transactions, TransactionKind::Workspace, Value::Null, post);
            }
        }
        let history = History {
            genesis: layer.store().genesis.clone().unwrap(),
            epochs: vec![1],
            transactions,
            damaged: None,
        };
        let inputs = film_source(&layer).up_to(u64::MAX).with(history);
        Long { job: Job { read: Arc::new(move |_| Some(inputs.clone())), finishes: BTreeSet::new(), solve: 0, from: 0, to: None }, digests, entries }
    }

    fn digest(&self, step: u64) -> &str {
        &self.digests[depth(step)]
    }
}

/// How many words are made after that step.
fn depth(step: u64) -> usize {
    let at = step % (2 * WORDS);
    at.min(2 * WORDS - at) as usize
}

fn read(film: &mut Film) {
    film.start().unwrap();
    while film.updates.is_some() {
        film.poll();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The digest of the picture that the film stands at.
fn picture(film: &Film) -> String {
    let (values, poses) = film.recipe().unwrap().materialize().unwrap();
    assert!(poses.is_none());
    kernel().state_from_labels(values.to_vec()).unwrap().digest().to_owned()
}

fn told(film: &Film, key: &str) -> Option<i64> {
    film.state().get(key).unwrap().as_i64()
}

fn code(done: Result<(), Failure>) -> i32 {
    done.unwrap_err().0
}

/// Rule 1: the length or a step is told only when it is known. Rule 2: a seek shows the step that it says, also one for which
/// the record has no position.
#[test]
fn each_step_of_a_long_solve_is_shown_as_it_was() {
    let long = Long::new(2_500, 3, &[]);
    let (now, mut film) = (Instant::now(), Film::new("film", long.job.clone()));
    for key in ["position", "entry", "step", "asked", "positions", "steps"] {
        assert_eq!(film.state().get(key), Some(&Value::Null), "{key}");
    }
    assert_eq!(code(film.seek(0, 3, now)), M6H_E_UNAVAILABLE);
    assert_eq!(code(film.begin(0, now)), M6H_E_UNAVAILABLE);
    read(&mut film);
    assert_eq!(film.status().1, "ready", "{}", film.state().canonical());
    assert_eq!((told(&film, "positions"), told(&film, "calculated")), (Some(1_800), Some(1_800)));
    assert_eq!((told(&film, "steps"), told(&film, "step")), (Some(2_500), Some(0)));
    let mut left_out = 0;
    for step in [2_500, 1, 0, 2, 777].into_iter().chain(1_000..1_010).chain([2_499, 99, 100, 3]) {
        let entry = long.entries[step as usize];
        for (what, number) in [(0, step), (1, entry)] {
            film.seek(what, number, now).unwrap();
            let at = film.selected.unwrap();
            left_out += u32::from(film.places()[at.position] != at.place);
            assert!(film.places()[at.position] <= at.place && film.places().get(at.position + 1).is_none_or(|p| *p > at.place));
            let (says, asked) = (["step", "entry"].map(|key| told(&film, key)), told(&film, "asked"));
            assert_eq!((says, asked), ([Some(step as i64), Some(entry as i64)], None), "step {step}");
            assert_eq!(picture(&film), long.digest(step), "step {step}");
            assert_eq!(film.recipe().unwrap().written().as_deref(), Some(long.digest(step)), "step {step}");
        }
    }
    assert!(left_out > 2, "no step without a position was asked for");
    let stood = film.state().canonical();
    // The hundredth action moved nothing, so it is no step.
    for (what, number) in [(0, 2_501), (0, u64::MAX), (1, 100), (1, 2_526), (1, u64::MAX), (2, 1)] {
        assert_eq!(code(film.seek(what, number, now)), M6H_E_INVALID_ARGUMENT, "{what}, {number}");
    }
    assert_eq!(film.state().canonical(), stood);
}

/// Rule 2, for a stretch of a solve: the steps keep their numbers, and one outside of the stretch is refused.
#[test]
fn a_stretch_keeps_the_numbers_of_its_solve() {
    let mut long = Long::new(30, 2, &[]);
    // Each step has two turns, so the sixth position is the end of the third step.
    (long.job.from, long.job.to) = (6, Some(13));
    let (now, mut film) = (Instant::now(), Film::new("film", long.job.clone()));
    read(&mut film);
    assert_eq!(["positions", "steps", "step", "entry"].map(|key| told(&film, key)), [Some(8), Some(30), Some(3), Some(3)]);
    assert_eq!(film.key().map(|key| key.whole), Some(true));
    for step in 3..=6 {
        film.seek(0, step, now).unwrap();
        assert_eq!((told(&film, "step"), picture(&film).as_str()), (Some(step as i64), long.digest(step)));
    }
    for step in [0, 2, 7, 30] {
        assert_eq!(code(film.seek(0, step, now)), M6H_E_INVALID_ARGUMENT, "{step}");
    }
    // The last position stands between the two turns of step 7.
    film.go(film.position(7).unwrap(), None, now);
    assert_eq!((told(&film, "step"), film.key().unwrap().whole), (Some(7), false));
    assert!(film.recipe().unwrap().written().is_none() && !long.digests.contains(&picture(&film)));
}

/// Rule 2: what the journal says of a state is compared with the picture, and with the kept states before any is shown.
#[test]
fn a_state_that_the_journal_does_not_have_is_not_shown() {
    let (now, k) = (Instant::now(), kernel());
    let full = Array::u8s(vec![SLOTS as u64], &full_set());
    let long = Long::new(100, 2, &[50]);
    let mut film = Film::new("film", long.job.clone());
    read(&mut film);
    let build = |film: &Film| {
        let job = crate::past::Job { key: film.key().unwrap(), recipe: film.recipe().unwrap(), exact: None };
        build_bundle(&k.identity(), &full, job).is_ok()
    };
    for (step, holds) in [(49, true), (50, false), (51, true)] {
        film.seek(0, step, now).unwrap();
        assert_eq!(build(&film), holds, "step {step}");
    }
    film.seek(0, 50, now).unwrap();
    film.begin(0, now).unwrap();
    film.break_at(&film.key().unwrap());
    assert_eq!((film.status().1, film.play.is_some(), film.key().is_some()), ("stopped", false, false));
    assert_eq!(told(&film, "stopped_at"), Some(long.entries[50] as i64));
    film.seek(0, 49, now).unwrap();
    assert!(film.key().is_some(), "the others can still be looked at");

    let long = Long::new(100, 2, &[100]);
    let mut film = Film::new("film", long.job.clone());
    read(&mut film);
    assert_eq!((film.status().1, told(&film, "calculated")), ("stopped", Some(1)), "{}", film.state().canonical());
    film.seek(0, 70, now).unwrap();
    assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(0), Some(70)), "it says what it does not show");
    assert_eq!(code(film.begin(0, now)), M6H_E_UNAVAILABLE);
}

/// A film with Jumble on, without its pictures: a position after every second of its steps.
fn posed(positions: usize, calculated: usize) -> Film {
    let mut film = Film::default();
    film.millis = MINUTE;
    let places = (0..positions as u64).map(|n| FilmPlace::after(2 * n)).collect();
    film.reel = Some(Reel { places, steps: (1..=2 * positions as u64).collect(), every_turn: false, tape: None, tape_bytes: 0 });
    calculate(&mut film, calculated);
    film
}

fn calculate(film: &mut Film, more: usize) {
    let frame = || Frame { key: Some([0].into()), changes: [].into(), poses: None, bytes: 0 };
    film.frames.extend((0..more).map(|_| frame()));
    film.poll();
}

fn place(film: &Film) -> usize {
    film.selected.unwrap().position
}

/// Rule 2, where a film has no picture for a step: it shows the one before and says so.
#[test]
fn a_step_without_a_picture_is_told_beside_the_one_that_is_shown() {
    let (now, mut film) = (Instant::now(), posed(10, 10));
    for (step, shown, asked) in [(4, 4, None), (7, 6, Some(7)), (6, 6, None), (17, 16, Some(17)), (0, 0, None)] {
        film.seek(0, step, now).unwrap();
        assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(shown), asked), "step {step}");
    }
    film.seek(0, 7, now).unwrap();
    film.go(film.position(2).unwrap(), None, now);
    assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(4), None));
    // One that is not calculated yet is shown when it is there, and until then it is only asked for.
    let mut film = posed(10, 3);
    film.seek(0, 12, now).unwrap();
    assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(0), Some(12)));
    calculate(&mut film, 3);
    assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(0), Some(12)));
    calculate(&mut film, 1);
    assert_eq!((told(&film, "step"), told(&film, "asked")), (Some(12), None));
}

/// A whole replay takes its time, goes by the clock, and ends on the last picture, when that was shown.
#[test]
fn a_replay_takes_its_time_and_ends_on_its_last_picture() {
    let (start, at) = (Instant::now(), Duration::from_millis);
    for (millis, whole) in [(0, 60_000), (1_000, 1_000), (3_600_000, 3_600_000)] {
        let mut film = posed(61, 61);
        film.begin(millis, start).unwrap();
        assert_eq!((told(&film, "millis"), film.play.is_some()), (Some(whole), true));
        for tenth in 0..600 {
            film.tick(Some(true), start + at(whole as u64 * tenth / 600 + 1));
            assert_eq!((place(&film), film.play.is_some()), (tenth as usize / 10, true), "{tenth}");
        }
        film.tick(Some(true), start + at(whole as u64 + 50));
        assert_eq!((place(&film), film.play.is_some()), (60, true), "the last picture was in no frame yet");
        film.tick(Some(false), start + at(whole as u64 + 100));
        assert!(film.play.is_some());
        film.tick(Some(true), start + at(whole as u64 + 150));
        assert_eq!((place(&film), film.play.is_some()), (60, false));
    }
    for millis in [1, 999, 3_600_001, u32::MAX] {
        assert_eq!(code(posed(3, 3).begin(millis, start)), M6H_E_INVALID_ARGUMENT, "{millis}");
    }
}

/// From the middle it takes the rest of its time, from the end it begins anew, and after a seek it goes on from there.
#[test]
fn a_replay_begins_where_the_bar_is() {
    let (start, at) = (Instant::now(), Duration::from_secs);
    let mut film = posed(61, 61);
    film.seek(0, 2 * 40, start).unwrap();
    film.begin(0, start).unwrap();
    film.tick(None, start + at(5));
    assert_eq!(place(&film), 45);
    film.seek(0, 2 * 10 + 1, start + at(6)).unwrap();
    assert_eq!((place(&film), told(&film, "asked"), film.play.is_some()), (10, Some(21), true));
    film.tick(None, start + at(6 + 49));
    assert_eq!((place(&film), told(&film, "asked"), film.play.is_some()), (59, None, true));
    // Without a pane nobody sees a picture, so the clock alone ends it.
    film.tick(None, start + at(6 + 50));
    assert_eq!((place(&film), film.play.is_some()), (60, false));
    film.begin(0, start + at(100)).unwrap();
    assert_eq!((place(&film), film.play.is_some()), (0, true));
    film.play = None;
    film.tick(None, start + at(3_600));
    assert_eq!((place(&film), film.play.is_some()), (0, false), "it goes on after a stop");
}

/// Rule 5: where a picture takes longer than its time, the replay passes over others, but each that it stands at is shown.
/// Rule 4: also then the last one is.
#[test]
fn a_slow_machine_shows_pictures_and_the_last_one() {
    let (start, mut film) = (Instant::now(), posed(61, 61));
    film.begin(0, start).unwrap();
    let (mut shown, mut ready) = (vec![0], 2_500);
    for ms in (0..).step_by(100) {
        film.tick(Some(ms >= ready), start + Duration::from_millis(ms));
        if film.play.is_none() {
            break;
        }
        if place(&film) != shown[shown.len() - 1] {
            assert!(ms >= ready, "it went on from a picture that nobody saw");
            shown.push(place(&film));
            ready = ms + 2_500;
        }
        assert!(ms < 65_000, "it never ends: {shown:?}");
    }
    assert!(shown.len() > 20 && shown.is_sorted() && shown.last() == Some(&60), "{shown:?}");
}

/// Rule 4: a picture that never comes ends the patience, and not the replay.
#[test]
fn a_replay_does_not_wait_for_ever() {
    let (start, mut film) = (Instant::now(), posed(61, 61));
    film.begin(0, start).unwrap();
    let end = (0..1_000).find(|second| {
        film.tick(Some(false), start + Duration::from_secs(*second));
        film.play.is_none()
    });
    assert_eq!((end, place(&film)), (Some(65), 60));
}

/// Rule 1: the replay waits for what is not calculated yet and then goes on at its pace. Rule 3: an end of the record ends it.
#[test]
fn a_replay_waits_for_the_record_and_ends_with_it() {
    let (start, at) = (Instant::now(), Duration::from_secs);
    let mut film = posed(61, 10);
    film.begin(0, start).unwrap();
    for second in 0..30 {
        film.tick(Some(true), start + at(second));
        assert_eq!((place(&film), film.play.is_some()), ((second as usize).min(9), true));
    }
    calculate(&mut film, 51);
    film.tick(Some(true), start + at(31));
    assert_eq!(place(&film), 11, "the clock stood while it waited");
    film.end = Some((UNREAD, 7));
    film.tick(Some(true), start + at(32));
    assert_eq!((place(&film), film.play.is_some()), (11, false));
    assert_eq!(code(film.begin(0, start)), M6H_E_UNAVAILABLE);
    // After a seek to a step that is not calculated yet, the time begins when that one is there.
    let mut film = posed(61, 10);
    film.begin(0, start).unwrap();
    film.seek(0, 2 * 20, start).unwrap();
    film.tick(Some(true), start + at(15));
    assert_eq!((place(&film), film.play.is_some()), (0, true));
    calculate(&mut film, 51);
    for (second, stands) in [(15, 20), (16, 21), (17, 22)] {
        film.tick(Some(true), start + at(second));
        assert_eq!(place(&film), stands);
    }
    // A record of one state has nothing to replay.
    let mut film = posed(1, 1);
    film.begin(0, start).unwrap();
    film.tick(Some(true), start);
    assert_eq!((place(&film), film.play.is_some()), (0, false));
}

/// Rule 2: the worker may begin at the picture that it built last, before or after the wanted one, but never at one of
/// another record.
#[test]
fn a_picture_made_from_the_last_one_is_the_same() {
    let (long, other, now) = (Long::new(400, 3, &[]), Long::new(40, 3, &[]), Instant::now());
    let mut films = [&long, &other].map(|one| Film::new("film", one.job.clone()));
    films.iter_mut().for_each(read);
    let [film, other] = &mut films;
    // The other record's picture stands at the very turn of the first wanted one.
    other.seek(0, 7, now).unwrap();
    let mut last = other.recipe().unwrap();
    for (step, nearer) in [(7, false), (9, true), (8, true), (200, false), (190, true), (399, false)] {
        film.seek(0, step, now).unwrap();
        let mut recipe = film.recipe().unwrap();
        let Way::Turns(_, kept, _) = recipe.way else { panic!() };
        let (moment, labels) = (last.moment().unwrap(), last.materialize().unwrap().0);
        recipe.go_from(&moment, &labels);
        let Way::Turns(_, from, _) = recipe.way else { panic!() };
        assert_eq!(from != kept, nearer, "step {step}: {kept}, {from}");
        let values = film.recipe().unwrap().materialize().unwrap().0;
        last = Recipe { written: None, ..film.recipe().unwrap() };
        assert!(recipe.materialize().unwrap().0 == values, "step {step}");
        assert_eq!(picture(film), long.digest(step));
    }
}

/// How long a seek takes in a record of 20,000 steps of 24 turns, in a build with optimisation.
#[test]
#[ignore = "measurement: cargo test --release --lib -- --ignored --nocapture a_seek_in_20000_steps"]
fn a_seek_in_20000_steps() {
    let (long, full) = (Long::new(20_000, 24, &[]), Array::u8s(vec![SLOTS as u64], &full_set()));
    let (mut film, now, k) = (Film::new("film", long.job.clone()), Instant::now(), kernel());
    film.start().unwrap();
    while film.reel.is_none() {
        film.poll();
    }
    println!("the length is known after {:?}", now.elapsed());
    read(&mut film);
    println!("every step can be shown after {:?}, {} bytes", now.elapsed(), told(&film, "bytes").unwrap());
    let (mut seeks, mut builds, mut keeps) = (Vec::new(), Vec::new(), Vec::new());
    for n in 0..200_u64 {
        let step = n * 7_919 % 20_001;
        let start = Instant::now();
        film.seek(0, step, now).unwrap();
        let (key, recipe) = (film.key().unwrap(), film.recipe().unwrap());
        film.tick(None, now);
        film.state().canonical();
        seeks.push(start.elapsed());
        let Way::Turns(_, from, to) = &recipe.way else { panic!() };
        keeps.push(to.abs_diff(*from));
        let start = Instant::now();
        build_bundle(&k.identity(), &full, crate::past::Job { key, recipe, exact: None }).unwrap();
        builds.push(start.elapsed());
    }
    for (what, times) in [("a seek and its answer on the frame thread", &mut seeks), ("its picture's state on the worker", &mut builds)] {
        times.sort();
        println!("{what}: median {:?}, longest {:?}", times[times.len() / 2], times[times.len() - 1]);
    }
    println!("at most {} turns from a kept state", keeps.iter().max().unwrap());
}

struct AnyBlock;
impl c600_command::Provenance for AnyBlock {
    fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
        Ok(())
    }
}

/// Another thread reads the journal, as far as it went when it was asked for. It is that of this session and whole, or none.
#[test]
fn a_journal_is_read_up_to_its_moment_or_not_at_all() {
    let folder = std::env::temp_dir().join(format!("c600-film-journal-{}", std::process::id()));
    let disk = c600_session::disk::FsDisk::new(&folder).unwrap();
    let (store, k) = (JournalStore::create(Box::new(disk)).unwrap(), kernel());
    let guard = ProtectedSet::none();
    let (table, key) = (Table::h08(), Secret::fixed([7; 32]));
    let mut layer = CommandLayer::new(k.clone(), table, key.clone(), store, "film", k.solved(), guard);
    layer.set_provenance(Box::new(AnyBlock));
    let mut shell = c600_command::Shell::new(key, "shell");
    let mut record = |layer: &mut CommandLayer<JournalStore>, name: &str| {
        let args = [("record", text(name)), ("payload", json::object([])), ("provenance", text("a test"))];
        let receipt = shell.invoke(layer, c600_command::RECORD_ROW, json::object(args)).unwrap();
        assert!(matches!(receipt.status, c600_command::Status::Completed(_)), "{receipt:?}");
    };
    record(&mut layer, "notes/first");
    let of = || Journal::of(&layer, &folder);
    let (early, released, mut other, mut ahead) = (of(), of(), of(), of());
    record(&mut layer, "notes/second");
    let actions = |read: Option<FilmInputs>| {
        let tape = |inputs: &FilmInputs, last| inputs.tape(last, &mut || false).is_some();
        read.map(|inputs| (0..5).filter(|last| tape(&inputs, *last)).max().unwrap())
    };
    assert_eq!(actions(early.read(&mut || false)), Some(1), "a later action is none of it");
    assert_eq!(actions(early.read(&mut || false)), None, "its reader is gone with the first reading");
    released.release();
    other.session = "another".into();
    ahead.actions = 3;
    for (never, why) in [(&released, "released"), (&other, "another session"), (&ahead, "too short")] {
        assert_eq!(actions(never.read(&mut || false)), None, "{why}");
    }
    assert_eq!(actions(Journal::of(&layer, &folder).read(&mut || true)), None, "a stop");
    assert_eq!(actions(Journal::of(&layer, &folder).read(&mut || false)), Some(2));
    drop((early, released, other, ahead, layer));
    std::fs::remove_dir_all(folder).unwrap();
}
