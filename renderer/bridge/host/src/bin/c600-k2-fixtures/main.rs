//! Makes the start states of K2's solver-agent benchmark (renderer/shell/k2_reference, packet.md section 8), headless and
//! from legal turns only. It is a tool of the benchmark and no part of the product:
//!
//!     c600-k2-fixtures --assets DIR --menu FILE --out EMPTY_DIR [--task M3]...
//!
//! For each task (all of them without `--task`) it makes `EMPTY_DIR/<task>/session`, the folder that the program resumes,
//! and prints one line of JSON: what the state is, or what main still lacks for it and which package brings that. Before
//! it prints, it resumes a copy of the session through the host's own `session.resume` and compares the state, both
//! histories and the locks. It writes the folder of the command line and nothing else, and
//! `renderer/shell/k2_reference/fixtures.py` turns the lines into the private records.
//!
//! Exit 0 when each task was made or found to lack something, 1 on a failure, 2 for a usage error. Nothing here launches a
//! window or uses a GPU.

mod host;
mod start;

use std::path::{absolute, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use c600_kernel::json::Value;
use c600_kernel::Kernel;
use c600_session::disk::LOCK;
use c600_shell_host::fixture::SESSION;
use c600_shell_host::preload::load_exact;

use host::Host;
use start::{object, Maker, Start, TASKS};

const USAGE: &str = "usage: c600-k2-fixtures --assets DIR --menu FILE --out EMPTY_DIR [--task M3]...";

struct Args {
    assets: PathBuf,
    menu: PathBuf,
    out: PathBuf,
    tasks: Vec<&'static str>,
}

fn parse() -> Option<Args> {
    let (mut assets, mut menu, mut out, mut tasks) = (None, None, None, Vec::new());
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next()?;
        let slot = match flag.to_str()? {
            "--assets" => &mut assets,
            "--menu" => &mut menu,
            "--out" => &mut out,
            "--task" => {
                let task = TASKS.into_iter().find(|task| value == *task)?;
                if tasks.contains(&task) {
                    return None;
                }
                tasks.push(task);
                continue;
            }
            _ => return None,
        };
        if slot.replace(absolute(value).ok()?).is_some() {
            return None;
        }
    }
    if tasks.is_empty() {
        tasks = TASKS.to_vec();
    }
    Some(Args { assets: assets?, menu: menu?, out: out?, tasks })
}

/// Copies a session folder, with an empty `lock` file, as the store makes it.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else if entry.file_name() == LOCK {
            std::fs::File::create(target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Resumes a copy of `session` in `scratch` as the program does, and compares where it stands with `start`.
fn check(host: &Host, session: &Path, scratch: &Path, menu: &Path, start: &Start) -> Result<(), String> {
    copy(session, scratch).map_err(|error| format!("the session's copy: {error}"))?;
    let status = host.resume(scratch, menu).map_err(|error| format!("the resume: {error}"))?;
    let at = |path: &str| path.split('/').try_fold(&status, |value, key| value.get(key)).cloned();
    let history = |undo: usize| (Some(Value::Int(undo as i64)), Some(Value::Int(undo as i64)));
    let locks = start.locks.iter().map(|&orbit| Value::Int(orbit)).collect();
    // As many entries as the last one's order, so the orders are 1, 2, 3 and on, as `prepared` gives them.
    let newest = match start.prepared.len() as i64 {
        0 => Value::Null,
        order => object([("order", Value::Int(order)), ("target", Value::Int(order))]),
    };
    if at("revision/digest") != Some(Value::String(start.state.clone())) {
        return Err(format!("the resumed state is not {}: {}", start.state, status.canonical()));
    }
    if (at("mechanical/cursor"), at("mechanical/length")) != history(start.prepared.len())
        || at("mechanical/undo") != Some(newest)
        || (at("workspace/cursor"), at("workspace/length")) != history(0)
        || at("protection") != Some(Value::Array(locks))
    {
        return Err(format!("the resumed histories or locks are others: {}", status.canonical()));
    }
    host.close()?;
    std::fs::remove_dir_all(scratch).map_err(|error| format!("the session's copy: {error}"))
}

fn run(args: &Args) -> Result<(), String> {
    std::fs::create_dir_all(&args.out).map_err(|error| format!("the output folder: {error}"))?;
    let mut entries = std::fs::read_dir(&args.out).map_err(|error| format!("the output folder: {error}"))?;
    if entries.next().is_some() {
        return Err("the output folder is not empty; a fixture is never replaced".to_owned());
    }
    let kernel = Arc::new(Kernel::load(&args.assets).map_err(|error| format!("the model: {}", error.0))?);
    let maker = Maker { kernel, exact: load_exact(&args.assets)?, menu: &args.menu };
    let host = Host::new(&args.assets)?;
    let scratch = args.out.join("scratch");
    for &task in &args.tasks {
        let named = |error: String| format!("{task}: {error}");
        let missing = start::missing(&maker, task, &scratch).map_err(named)?;
        let mut line = vec![("task", Value::String(task.to_owned()))];
        if !missing.is_empty() {
            std::fs::remove_dir_all(&scratch).map_err(|error| named(error.to_string()))?;
            line.push(("missing", Value::Array(missing)));
        } else {
            let folder = args.out.join(task);
            let start = start::make(&maker, task, &folder).map_err(named)?;
            check(&host, &folder.join(SESSION), &scratch, &args.menu, &start).map_err(named)?;
            line.extend([
                ("session", Value::String(format!("{task}/{SESSION}"))),
                ("puzzle", Value::String(start.puzzle.name().to_owned())),
                ("state_digest", Value::String(start.state)),
                ("history", Value::Int(start.prepared.len() as i64)),
                ("prepared", Value::Array(start.prepared)),
                ("locks", Value::Array(start.locks.into_iter().map(Value::Int).collect())),
                ("library", Value::Array(start.library)),
                ("documents", Value::Array(vec![])), // the tasks with documents still wait for theirs
                ("operands", object(start.operands)),
            ]);
        }
        println!("{}", object(line).canonical());
    }
    Ok(())
}

fn main() -> ExitCode {
    let Some(args) = parse() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("c600-k2-fixtures: {error}");
            ExitCode::FAILURE
        }
    }
}
