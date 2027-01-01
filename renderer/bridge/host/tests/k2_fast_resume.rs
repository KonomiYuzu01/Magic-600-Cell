//! How long a long solve takes to open again (`docs/progress/1.0/k2-fast-resume.md`), without a window.
//!
//! The tests are `#[ignore]`d and take the folder `C600_LONG_SOLVE`: the first makes the solve there, once; the others
//! open a copy of it, through the host's own `session.resume` or part by part, and commit words to one.
//!
//! ```text
//! C600_LONG_SOLVE=DIR cargo test --release --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host \
//!     --test k2_fast_resume -- --ignored --nocapture make_a_long_solve
//! C600_LONG_SOLVE=DIR cargo test --release ... -- --ignored --nocapture a_long_solve_opens
//! ```
//!
//! The solve has the size of a whole one: the 618 commits of round 11's schedule (88,352 factors, 15,761,436 turns), a
//! scramble before them, and what a solver does between two commits: the working orbit, a target, a draft, buffers, a
//! macro and a lock for each orbit, and an undo with its redo after every tenth commit. `C600_LONG_SOLVE_PART=n` keeps
//! every n-th commit only.

#[allow(dead_code)]
#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;
mod solve_schedule;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use c600_command::{CommandLayer, FrameChain, FrameStamp, PresentedFrame, Secret, ShownPreview, Status, Table};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::command_store::{JournalStore, SessionDisk};
use c600_session::disk::FsDisk;
use c600_session::journal;
use c600_shell_host::overlay;
use c600_shell_host::preload::load_exact;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use host::Host;
use solve_schedule::{build_schedule, word_steps_json};

fn repo() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}

fn menu() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}

fn long_solve() -> PathBuf {
    PathBuf::from(std::env::var_os("C600_LONG_SOLVE").expect("C600_LONG_SOLVE names the folder of the long solve"))
}

fn part() -> usize {
    std::env::var("C600_LONG_SOLVE_PART").map_or(1, |n| n.parse().expect("C600_LONG_SOLVE_PART is a number"))
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// Letters of a scramble, drawn once and for all: no stretch of them comes again.
fn drawn(count: usize) -> Vec<i64> {
    let mut drawn = 600_u64;
    let mut letter = || {
        drawn = drawn.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let letter = 1 + (drawn >> 34) as i64 % 1_200 / 2;
        if drawn >> 63 == 0 {
            letter
        } else {
            -letter
        }
    };
    (0..count).map(|_| letter()).collect()
}

struct Solver {
    turns: Turns,
    actions: usize,
    left_out: Vec<String>,
}

impl Solver {
    /// Sends `row`, which must take effect.
    fn does(&mut self, row: &str, args: Value) {
        let receipt = self.turns.invoke(row, args).unwrap_or_else(|error| panic!("{row}: {error}"));
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
        self.actions += 1;
    }

    /// Sends `row`, which is left out when this solve has no place for it.
    fn may(&mut self, row: &str, args: Value) {
        match self.turns.invoke(row, args).map(|receipt| receipt.status) {
            Ok(Status::Committed(_) | Status::Completed(_)) => self.actions += 1,
            other => self.left_out.push(format!("{row}: {other:?}")),
        }
    }

    /// One word as the solver commits it: its preview is built, a frame shows it, and the commit binds that frame.
    fn word(&mut self, letters: &[i64]) {
        let draft = json::object([("draft", json::object([("recipe", word_steps_json(letters))]))]);
        let receipt = self.turns.invoke("operation.preview", draft).unwrap();
        assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
        self.turns.run_jobs().unwrap();
        let pending = self.turns.pending().expect("a preview is pending");
        let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
        let stamp =
            FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: self.actions as u64 + 1 };
        self.turns.present(&PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn }).unwrap();
        self.does("operation.execute", json::object([("preview", Value::Int(pending.id as i64))]));
    }

    /// Steps back over the commit `target`, or forth again.
    fn steps(&mut self, row: &str, target: usize) {
        let [order, target] = [self.actions, target].map(|n| Value::Int(n as i64));
        self.does(row, json::object([("hint", json::object([("order", order), ("target", target)]))]));
    }
}

#[test]
#[ignore = "makes the long solve that the other test opens"]
fn make_a_long_solve() {
    let folder = long_solve();
    assert!(!folder.exists(), "{} is there already", folder.display());
    let kernel = Arc::new(Kernel::load(&repo().join("assets")).unwrap());
    let exact = load_exact(&repo().join("assets")).unwrap();
    let gate = overlay::checkout_gate().unwrap();
    let menu = menu();
    let opening = Opening {
        kernel: kernel.clone(),
        exact: Box::new(|| Ok(exact.clone())),
        folder: &folder,
        menu_file: &menu,
        overlay: None,
        gate: &gate,
        disk: None,
    };
    let disk = FsDisk::new(&folder).unwrap();
    let turns = Turns::create_on(opening, Puzzle::JumbleOff, Box::new(disk), "a long solve", None).unwrap();
    let mut solver = Solver { turns, actions: 0, left_out: Vec::new() };
    let start = Instant::now();

    let scramble = drawn(1_000);
    solver.word(&scramble);

    let every: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
    let places = kernel.positions(&kernel.solved(), &every).unwrap();
    let pieces = |orbit: usize| -> Vec<i64> {
        places.iter().filter(|p| p.orbit == orbit as i32).map(|p| p.piece as i64).collect()
    };
    let (commits, _, _) = build_schedule();
    let commits: Vec<_> = commits.into_iter().step_by(part()).collect();
    let (mut working, mut mine, mut locked) = (usize::MAX, Vec::new(), Vec::new());
    let mut turns = scramble.len();
    for (n, (orbit, letters)) in commits.iter().enumerate() {
        if *orbit != working {
            if working != usize::MAX {
                locked.push(Value::Int(working as i64));
                let lock = json::object([("orbits", Value::Array(locked.clone()))]);
                solver.may("protection.orbit.set", lock);
            }
            (working, mine) = (*orbit, pieces(*orbit));
            solver.may("orbit.switch", json::object([("orbit", Value::Int(working as i64))]));
            for (role, place) in [("A", mine[0]), ("B", mine[1])] {
                solver.may("buffer.assign", json::object([("role", text(role)), ("position", Value::Int(place))]));
            }
            let word = json::object([("recipe", word_steps_json(&letters[..letters.len().min(200)]))]);
            let name = text(&format!("orbit-{working}"));
            solver.may("macro.save", json::object([("word", word), ("name", name), ("confirm", Value::Bool(true))]));
        }
        for shift in [2, 3] {
            let [piece, destination] =
                [mine[(n + shift) % mine.len()], mine[(n + 2 * shift) % mine.len()]].map(Value::Int);
            solver.may("target.current.set", json::object([("piece", piece), ("destination", destination)]));
        }
        let draft = json::object([("text", text(&format!("word[{}, {}]", n + 1, -(n as i64) - 2)))]);
        solver.may("operation.phase.edit", json::object([("phase", text("Core")), ("word", draft)]));
        solver.word(letters);
        turns += letters.len();
        if n % 10 == 9 {
            let commit = solver.actions;
            solver.steps("session.undo", commit);
            solver.steps("session.redo", commit);
            turns += 2 * letters.len();
        }
    }
    let head = solver.turns.head().unwrap().digest();
    println!(
        "made: {} commits, {} actions, {turns} turns to replay, head {}, {:.1} s",
        commits.len() + 1,
        solver.actions,
        &head[..16],
        start.elapsed().as_secs_f64()
    );
    solver.left_out.sort();
    solver.left_out.dedup();
    println!("left out: {} kinds", solver.left_out.len());
    solver.left_out.iter().take(12).for_each(|row| println!("  {row:.300}"));
    drop(solver);
    fs::write(folder.with_extension("head"), head).unwrap();
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let (from, to) = {
            let entry = entry.unwrap();
            (entry.path(), to.join(entry.file_name()))
        };
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

struct Taken(PathBuf);

impl Drop for Taken {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A copy of the long solve, since an opening writes its epoch.
fn copied(tag: &str) -> Taken {
    let name = format!("k2-fast-resume-{tag}-{}", std::process::id());
    let to = Taken(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
    copy(&long_solve(), &to.0);
    to
}

fn timed<T>(what: &str, work: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let made = work();
    println!("{:>9.2} s  {what}", start.elapsed().as_secs_f64());
    made
}

#[test]
#[ignore = "times the opening of a long solve"]
fn a_long_solve_opens() {
    let expected = fs::read_to_string(long_solve().with_extension("head")).unwrap();
    let host = timed("the host: model and window's core", || Host::new(&repo().join("assets")).unwrap());
    // The jumbling model loads beside the host from its start on; a solve that opens later finds it there.
    timed("the exact model, loaded on its own", || drop(load_exact(&repo().join("assets")).unwrap()));
    let solve = copied("opens");
    let answer = timed("session.resume, whole", || host.resume(&solve.0, &menu()).unwrap());
    let digest = answer.canonical();
    assert!(digest.contains(&expected), "another head than {expected}: {digest:.600}");
    timed("close", || host.close().unwrap());
    let answer = timed("session.resume, whole, the second time", || host.resume(&solve.0, &menu()).unwrap());
    assert!(answer.canonical().contains(&expected));
    host.close().unwrap();
}

/// Whether the way an opening is made costs a commit anything (N8): words of one turn, of a long commit of the schedule
/// and of as many turns without a repeat, each previewed, shown and committed nine times.
#[test]
#[ignore = "times the commits to a long solve that was opened"]
fn a_commit_after_the_opening() {
    let solve = copied("commits");
    let kernel = Arc::new(Kernel::load(&repo().join("assets")).unwrap());
    let exact = load_exact(&repo().join("assets")).unwrap();
    let (gate, menu) = (overlay::checkout_gate().unwrap(), menu());
    let opening = Opening {
        kernel,
        exact: Box::new(|| Ok(exact.clone())),
        folder: &solve.0,
        menu_file: &menu,
        overlay: None,
        gate: &gate,
        disk: None,
    };
    let turns = timed("the opening", || Turns::resume(opening).unwrap());
    let mut solver = Solver { turns, actions: 1_000_000, left_out: Vec::new() };
    solver.does("protection.orbit.set", json::parse(br#"{"confirm": true, "orbits": []}"#).unwrap());
    let long = build_schedule().0.into_iter().map(|(_, letters)| letters).max_by_key(Vec::len).unwrap();
    for (what, word) in [("one turn", vec![7]), ("a long commit", long.clone()), ("no repeat", drawn(long.len()))] {
        let mut times: Vec<f64> = (0..9)
            .map(|_| {
                let start = Instant::now();
                solver.word(&word);
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{:>9.1} ms {what}, {} turns; {:.1} to {:.1}", times[4], word.len(), times[0], times[8]);
    }
}

#[test]
#[ignore = "times the parts of an opening of a long solve"]
fn the_parts_of_an_opening() {
    let solve = copied("parts");
    let path = solve.0.join("journal");
    let bytes = timed("reading the journal once", || fs::read(&path).unwrap());
    println!("            {} bytes", bytes.len());
    let scan = timed("checking its frames once", || journal::scan(&bytes));
    println!("            {} records", scan.payloads.len());
    let values = timed("parsing its records once", || {
        scan.payloads.iter().map(|payload| json::parse(payload).unwrap()).collect::<Vec<_>>()
    });
    timed("writing them canonically once", || values.iter().map(|v| v.canonical().len()).sum::<usize>());
    let disk = SessionDisk::existing(&solve.0).unwrap();
    let read = timed("SessionDisk::read_once", || disk.read_once(true).unwrap());
    let actions: Vec<_> = read.transactions().iter().cloned().collect();
    println!("            {} transactions", actions.len());
    let kernel = timed("the kernel's model", || Kernel::load(&repo().join("assets")).unwrap());
    let recipes = timed("its recipes, read", || {
        let recipes = actions.iter().filter(|t| t.recipe != Value::Null);
        recipes.map(|t| kernel.recipe(&t.recipe).unwrap()).collect::<Vec<_>>()
    });
    let turns: usize = recipes.iter().map(|recipe| recipe.primitive_count()).sum();
    println!("            {} words, {turns} turns", recipes.len());
    let solved = kernel.solved();
    timed("100 states' digests", || {
        for _ in 0..100 {
            assert_eq!(kernel.state_from_labels(solved.labels().to_vec()).unwrap().digest(), solved.digest());
        }
    });
    drop((recipes, values, scan, bytes));

    // The replay itself, on the store that an opening makes, by the row of each action.
    let exact = load_exact(&repo().join("assets")).unwrap();
    let file = json::parse(&fs::read(menu()).unwrap()).unwrap();
    let pinned = c600_jumble::twist::Menu::from_record(&exact, file.get("menu").unwrap()).unwrap();
    let store = timed("JournalStore::open_pending", || JournalStore::open_pending(read.prepare()).unwrap());
    let (start, mut last) = (Instant::now(), Instant::now());
    let (mut at, mut rows) = (None::<usize>, BTreeMap::new());
    let mut goes_on = |done: usize, _: usize| {
        let row = at.map_or("before the first action", |at| actions[at].row.as_str());
        let spent: &mut (usize, f64) = rows.entry(row.to_owned()).or_default();
        *spent = (spent.0 + 1, spent.1 + last.elapsed().as_secs_f64());
        (at, last) = (Some(done), Instant::now());
        true
    };
    let (table, secret) = (Table::h08(), Secret::fixed([7; 32]));
    let layer = CommandLayer::open_with_menu_while(Arc::new(kernel), table, secret, store, exact, pinned, &mut goes_on)
        .unwrap();
    println!("{:>9.2} s  the replay, whole", start.elapsed().as_secs_f64());
    println!("{:>9.2} s    after the last action", last.elapsed().as_secs_f64());
    rows.iter().for_each(|(row, (count, spent))| println!("{spent:>9.2} s    {row} ({count})"));
    assert_eq!(layer.snapshot().digest(), fs::read_to_string(long_solve().with_extension("head")).unwrap());
}
