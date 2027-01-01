//! Makes the starts of the lessons (K2, wiring round 2, W9; `docs/progress/1.0/wiring-2/W9.md`), headless. It is a tool of
//! the build and no part of the product, since it alone holds the turns that the starts came from ([`turns`]):
//!
//!     c600-k2-lessons --assets DIR --out EMPTY_DIR
//!     c600-k2-lessons --assets DIR --digests
//!
//! The first makes `EMPTY_DIR/<name>/fixture.json` and `EMPTY_DIR/<name>/session` for each level of
//! `tools/looklab/data/learn/lessons.json`, from the solved state by the level's stored turns, and reads each back as the
//! program does, which refuses a state with another digest than the file's. Two runs make the same bytes. The second
//! prints one line for each level, `<level> <digest>`, for that file; it makes nothing.
//!
//! Exit 0 on success, 1 on a failure, 2 for a usage error.

mod turns;

use std::path::{absolute, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_shell_host::fixture::RECORD;
use c600_shell_host::lessons::start;
use c600_shell_host::lessons::table::lessons;

const USAGE: &str = "usage: c600-k2-lessons --assets DIR (--out EMPTY_DIR | --digests)";

fn parse() -> Option<(PathBuf, Option<PathBuf>)> {
    let (mut assets, mut out, mut digests) = (None, None, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let slot = match flag.to_str()? {
            "--assets" => &mut assets,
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
    (out.is_some() != digests).then_some((assets?, out))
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

fn run(assets: &Path, out: Option<&Path>) -> Result<(), String> {
    let kernel = Arc::new(Kernel::load(assets).map_err(|error| format!("the model: {}", error.0))?);
    if let Some(out) = out {
        std::fs::create_dir_all(out).map_err(|error| format!("the output folder: {error}"))?;
        let mut held = std::fs::read_dir(out).map_err(|error| format!("the output folder: {error}"))?;
        if held.next().is_some() {
            return Err("the output folder is not empty; a start is never replaced".to_owned());
        }
    }
    for lesson in &lessons().lessons {
        let state = state(&kernel, &lesson.level)?;
        println!("{} {}", lesson.level, state.digest());
        let Some(folder) = out.map(|out| out.join(&lesson.start)) else { continue };
        start::write(&kernel, lesson, &state, &folder)?;
        start::read(&kernel, &folder.join(RECORD)).map_err(|error| format!("{}: {error}", lesson.level))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some((assets, out)) = parse() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&assets, out.as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("c600-k2-lessons: {error}");
            ExitCode::FAILURE
        }
    }
}
