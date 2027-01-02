//! Makes the starts of the lessons (K2, wiring round 2, W9; `docs/progress/1.0/wiring-2/W9.md`), headless. It is a tool of
//! the build and no part of the product, since it alone holds the turns that the starts came from ([`turns`]):
//!
//!     c600-k2-lessons --assets DIR --menu FILE --out EMPTY_DIR
//!     c600-k2-lessons --assets DIR --menu FILE --digests
//!
//! The first makes `EMPTY_DIR/<name>/fixture.json` and `EMPTY_DIR/<name>/session` for each start of
//! `tools/looklab/data/learn/lessons.json`, from the solved state by the stored turns of its first level, and reads each
//! back as the program does, which refuses a state with another digest than the file's. Two runs make the same bytes. The
//! second prints one line for each start, `<first level> <digest>`, for that file; it makes nothing. `FILE` is the menu of
//! the turns that the product pins, by which the starts of the jumbled puzzle turn.
//!
//! Exit 0 on success, 1 on a failure, 2 for a usage error.

mod turns;

use std::path::{absolute, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use c600_jumble::corrections;
use c600_jumble::state::State;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_shell_host::fixture::RECORD;
use c600_shell_host::lessons::start;
use c600_shell_host::lessons::table::lessons;
use c600_shell_host::turns::Puzzle;
use turns::Jumbled;

const USAGE: &str = "usage: c600-k2-lessons --assets DIR --menu FILE (--out EMPTY_DIR | --digests)";

fn parse() -> Option<(PathBuf, PathBuf, Option<PathBuf>)> {
    let (mut assets, mut menu, mut out, mut digests) = (None, None, None, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let slot = match flag.to_str()? {
            "--assets" => &mut assets,
            "--menu" => &mut menu,
            "--out" => &mut out,
            "--digests" if !digests => {
                digests = true;
                continue;
            }
            _ => return None,
        };
        if slot.replace(absolute(args.next()?).ok()?).is_some() {
            return None;
        }
    }
    (out.is_some() != digests).then_some((assets?, menu?, out))
}

/// The state after the stored turns of `level`.
fn state(kernel: &Kernel, level: &str) -> Result<Snapshot, String> {
    let turns = turns::of(level).ok_or_else(|| format!("{level} has no stored turns"))?;
    let word = kernel.word(turns).map_err(|refusal| format!("{level}: {}", refusal.message))?;
    match kernel.derive(&kernel.solved(), &word, &ProtectedSet::none()) {
        Ok(Derivation::Derived(made)) => Ok(made.state),
        refused => Err(format!("{level}: {refused:?}")),
    }
}

/// The turns to the start of `level` of the jumbled puzzle, each as an item of `menu` at a cap, and the digest there.
fn jumbled(exact: &Exact, menu: &Arc<Menu>, file: &Value, level: &str) -> Result<(Vec<(u32, u64)>, String), String> {
    let word = match turns::jumbled(level).ok_or_else(|| format!("{level} has no stored turns"))? {
        Jumbled::Walk(length) => {
            let walk = file.get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
            let walk = walk.and_then(|walk| walk.get(..length)).ok_or("the menu's file has no such walk")?;
            let item = |record: &Value| {
                let twist = Twist::from_record(exact, record).ok()?;
                let item = menu.for_cap(exact, twist.grip).ok()?.iter().position(|item| item.matrix == twist.matrix)?;
                Some((twist.grip as u32, item as u64))
            };
            walk.iter().map(item).collect::<Option<Vec<_>>>().ok_or("a turn of the walk is no item of the menu")?
        }
        Jumbled::Correction(id) => {
            let listed = corrections::catalogue().map_err(|error| error.0.clone())?;
            let correction = listed.lookup(id).map_err(|refusal| refusal.message)?;
            correction.letters().iter().map(|&(cap, item)| (u32::from(cap), u64::from(item))).collect()
        }
    };
    let mut state = State::new(Some(Arc::clone(menu)));
    for &(cap, item) in &word {
        let turn = menu.item_at(exact, cap as usize, item as usize).map_err(|error| format!("{level}: {error:?}"))?;
        state.apply(exact, &turn, None, &[]).map_err(|error| format!("{level}: {error:?}"))?;
    }
    Ok((word, state.digest(exact)))
}

fn run(assets: &Path, menu: &Path, out: Option<&Path>) -> Result<(), String> {
    let kernel = Arc::new(Kernel::load(assets).map_err(|error| format!("the model: {}", error.0))?);
    if let Some(out) = out {
        std::fs::create_dir_all(out).map_err(|error| format!("the output folder: {error}"))?;
        let mut held = std::fs::read_dir(out).map_err(|error| format!("the output folder: {error}"))?;
        if held.next().is_some() {
            return Err("the output folder is not empty; a start is never replaced".to_owned());
        }
    }
    let exact = Arc::new(Exact::load(assets).map_err(|error| format!("the exact model: {error}"))?);
    let file = std::fs::read(menu).map_err(|error| format!("the menu: {error}"))?;
    let file = json::parse(&file).map_err(|_| "the menu's file is no JSON")?;
    let record = file.get("menu").ok_or("the menu's file has no menu")?;
    let menu = Arc::new(Menu::from_record(&exact, record)?);
    for lesson in lessons().starts() {
        let folder = out.map(|out| out.join(&lesson.start));
        let digest = if lesson.puzzle == Puzzle::JumbleOn {
            let (word, digest) = jumbled(&exact, &menu, &file, &lesson.level)?;
            if let Some(folder) = &folder {
                let pinned = Menu::from_record(&exact, record)?;
                start::write_word(&kernel, (&exact, pinned), lesson, (&word, &digest), folder)?;
            }
            digest
        } else {
            let state = state(&kernel, &lesson.level)?;
            if let Some(folder) = &folder {
                start::write(&kernel, lesson, &state, folder)?;
            }
            state.digest().to_owned()
        };
        println!("{} {digest}", lesson.level);
        if let Some(folder) = &folder {
            let read = start::read(&kernel, &exact, &menu, &folder.join(RECORD));
            read.map_err(|error| format!("{}: {error}", lesson.level))?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some((assets, menu, out)) = parse() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&assets, &menu, out.as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("c600-k2-lessons: {error}");
            ExitCode::FAILURE
        }
    }
}
