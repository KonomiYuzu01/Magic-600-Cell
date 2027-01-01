//! Makes the start states of K2's solver-agent benchmark (renderer/shell/k2_reference, packet.md section 8), headless and
//! from legal turns only. It is a tool of the benchmark and no part of the product:
//!
//!     c600-k2-fixtures --assets DIR --menu FILE --out EMPTY_DIR [--words FILE] [--task NAME]...
//!     c600-k2-fixtures words --assets DIR --menu FILE --out FILE [--log FILE]
//!     c600-k2-fixtures replay --assets DIR --menu FILE [--words FILE]
//!     c600-k2-fixtures heights --assets DIR --menu FILE --session DIR
//!
//! For each task (M1 to M11 without `--task`; EJ tasks only when named by `--task`) it makes `EMPTY_DIR/<task>/session`,
//! the folder that the program resumes, and prints one line of JSON: what the state is, or what main still lacks for it
//! and which package brings that. Before it prints, it resumes a copy of the session through the host's own
//! `session.resume` and compares the state, all histories and the locks (and for EJ tasks, off-lattice count and left
//! heights). It writes the folder of the command line and nothing else, and `renderer/shell/k2_reference/fixtures.py`
//! turns the lines into the private records.
//!
//! `heights` reads the last whole transaction of a session. A journal that was cut exactly between two transactions is an
//! earlier state of the same solve, which the session alone cannot tell: compare the digest with the record, as
//! `fixtures.py --ej` does.
//!
//! Exit 0 when each task was made or found to lack something, 1 on a failure, 2 for a usage error. Nothing here launches a
//! window or uses a GPU.

mod ej;
mod heights;
mod hidden;
mod host;
mod mt19937;
mod start;

use std::path::{absolute, Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use c600_jumble::model::NP;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_names::{Names, Object};
use c600_session::disk::LOCK;
use c600_shell_host::fixture::SESSION;
use c600_shell_host::overlay;
use c600_shell_host::preload::load_exact;
use c600_shell_host::turns::{Head, Opening, Turns};

use ej::EJ_TASKS;
use heights::{heights_json, LeftHeights, TempDir};
use host::Host;
use start::{is_ej_task, object, Maker, Start, ES_TASK, TASKS};

const USAGE: &str = "\
usage: c600-k2-fixtures --assets DIR --menu FILE --out EMPTY_DIR [--words FILE] [--task NAME]...
       c600-k2-fixtures words --assets DIR --menu FILE --out FILE [--log FILE]
       c600-k2-fixtures replay --assets DIR --menu FILE [--words FILE]
       c600-k2-fixtures heights --assets DIR --menu FILE --session DIR
       c600-k2-fixtures hidden --assets DIR --menu FILE --session DIR --checker FILE --seal SHA256 --closed SHA256 --out FILE";

enum Command {
    Fixtures { assets: PathBuf, menu: PathBuf, out: PathBuf, words: Option<PathBuf>, tasks: Vec<&'static str> },
    Words { assets: PathBuf, menu: PathBuf, out: PathBuf, log: Option<PathBuf> },
    Replay { assets: PathBuf, menu: PathBuf, words: Option<PathBuf> },
    Heights { assets: PathBuf, menu: PathBuf, session: PathBuf },
    Hidden { assets: PathBuf, menu: PathBuf, session: PathBuf, checker: PathBuf, seal: String, closed: String, out: PathBuf },
}

fn parse() -> Option<Command> {
    let mut args = std::env::args_os().skip(1).peekable();
    let sub = args
        .peek()
        .and_then(|arg| arg.to_str())
        .filter(|s| matches!(*s, "words" | "replay" | "heights" | "hidden"))
        .map(str::to_owned);
    if sub.is_some() {
        args.next();
    }
    let (mut assets, mut menu, mut out, mut words, mut session, mut log, mut tasks) =
        (None, None, None, None, None, None, Vec::new());
    let (mut checker, mut seal, mut closed) = (None, None, None);
    while let Some(flag) = args.next() {
        let value = args.next()?;
        let slot = match (sub.as_deref(), flag.to_str()?) {
            (_, "--assets") => &mut assets,
            (_, "--menu") => &mut menu,
            (None | Some("words" | "hidden"), "--out") => &mut out,
            (None | Some("replay"), "--words") => &mut words,
            (Some("words"), "--log") => &mut log,
            (Some("heights" | "hidden"), "--session") => &mut session,
            (Some("hidden"), "--checker") => &mut checker,
            (Some("hidden"), "--closed") if closed.is_none() => {
                closed = Some(value.into_string().ok()?);
                continue;
            }
            (Some("hidden"), "--seal") if seal.is_none() => {
                seal = Some(value.into_string().ok()?);
                continue;
            }
            (None, "--task") => {
                let task = TASKS.into_iter().chain(EJ_TASKS).chain([ES_TASK]).find(|task| value == *task)?;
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
    match sub.as_deref() {
        Some("hidden") => Some(Command::Hidden { assets: assets?, menu: menu?, session: session?, checker: checker?,
            seal: seal?, closed: closed?, out: out? }),
        Some("words") => Some(Command::Words { assets: assets?, menu: menu?, out: out?, log }),
        Some("replay") => Some(Command::Replay { assets: assets?, menu: menu?, words }),
        Some("heights") => Some(Command::Heights { assets: assets?, menu: menu?, session: session? }),
        _ => {
            if tasks.is_empty() {
                tasks = TASKS.to_vec();
            }
            Some(Command::Fixtures { assets: assets?, menu: menu?, out: out?, words, tasks })
        }
    }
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

fn default_words_path(assets: &Path) -> PathBuf {
    assets.parent().unwrap_or(assets).join("renderer").join("shell").join("k2_reference").join("ej_words.json")
}

/// Resumes a copy of `session` in `scratch` as the program does, and compares where it stands with `start`.
fn check(host: &Host, maker: &Maker, session: &Path, scratch: &Path, menu: &Path, start: &Start) -> Result<(), String> {
    copy(session, scratch).map_err(|error| format!("the session's copy: {error}"))?;
    let status = host.resume(scratch, menu).map_err(|error| format!("the resume: {error}"))?;
    let at = |path: &str| path.split('/').try_fold(&status, |value, key| value.get(key)).cloned();
    let locks = start.locks.iter().map(|&orbit| Value::Int(orbit)).collect();
    // As many entries as the last one's order, so the orders are 1, 2, 3 and on, as `prepared` gives them.
    let stands = |name: &str, orders: &[usize]| {
        let newest = orders.last().map_or(Value::Null, |&target| {
            object([("order", Value::Int(start.prepared.len() as i64)), ("target", Value::Int(target as i64))])
        });
        let length = Some(Value::Int(orders.len() as i64));
        at(&format!("{name}/cursor")) == length
            && at(&format!("{name}/length")) == length
            && at(&format!("{name}/undo")) == Some(newest)
    };
    let [moves, desk, layouts] = start.histories();
    if at("revision/digest") != Some(Value::String(start.state.clone())) {
        // No digest and no status in the text: the task can be a hidden one.
        return Err("the resumed state is another than the made one".to_owned());
    }
    if !stands("mechanical", &moves)
        || !stands("desk", &desk)
        || !stands("workspace", &layouts)
        || at("protection") != Some(Value::Array(locks))
    {
        return Err("the resumed histories or locks are others than the made ones".to_owned());
    }
    // No record says that a start state holds a draft or a name, so none may.
    let (roles, draft) = (host.reading("solve.roles")?, host.reading("draft.phases")?);
    let none = |value: &Value, key: &str| value.get(key) == Some(&Value::Null);
    let buffers = roles.get("buffers").is_some_and(|held| none(held, "a") && none(held, "b"));
    let phases = draft.get("phases").and_then(Value::as_array).unwrap_or_default();
    let empty = |phase: &Value| phase.get("parts") == Some(&Value::Array(vec![]));
    if !none(&roles, "orbit") || !none(&roles, "target") || !buffers || phases.len() != 3 || !phases.iter().all(empty) {
        return Err("the start state holds a draft or a name that its record does not say".to_owned());
    }
    host.close()?;

    if let (Some(want_off), Some(want_heights)) = (start.off, start.heights.as_ref()) {
        let gate = overlay::checkout_gate().map_err(|refusal| refusal.to_string())?;
        let exact = maker.exact.clone();
        let mut turns = Turns::resume(Opening {
            kernel: maker.kernel.clone(),
            exact: Box::new(move || Ok(exact)),
            folder: scratch,
            menu_file: menu,
            overlay: None,
            gate: &gate,
            disk: None,
        })?;
        let Head::Jumbled(exact, state) = turns.head()? else {
            return Err("the resumed EJ session does not have Jumble on".to_owned());
        };
        drop(turns);
        let digest = state.digest(&exact);
        let off = state.off_lattice_count();
        let mut lh = LeftHeights::new()?;
        let heights = lh.histogram(&state)?;
        if digest != start.state || off != want_off || &heights != want_heights {
            return Err("resumed EJ head disagrees with start state".to_owned());
        }
    }

    std::fs::remove_dir_all(scratch).map_err(|error| format!("the session's copy: {error}"))
}

/// The names of the pieces and places among a start state's operands, in the form that the program shows and reads
/// (`O30.C3.bad`, a place with `@`). The names' tables are made when the first one is asked for.
fn written(
    maker: &Maker,
    names: &mut Option<Names>,
    operands: &[(&'static str, Value)],
) -> Result<Vec<(&'static str, Value)>, String> {
    let mut told = Vec::new();
    for (operand, value) in operands {
        let Some(id) = value.as_i64().and_then(|id| usize::try_from(id).ok()) else { continue };
        let object = match *operand {
            "Q" | "X" | "Z" => Object::Piece(id),
            "A" | "B" | "X.home" => Object::Position(id),
            _ => continue,
        };
        if names.is_none() {
            *names = Some(Names::new(maker.kernel.clone(), maker.exact.clone()).map_err(|error| error.0)?);
        }
        let name = names.as_ref().and_then(|names| names.typed(object)).ok_or("an operand is no piece and no place")?;
        told.push((*operand, Value::String(name)));
    }
    Ok(told)
}

fn run_fixtures(
    assets: &Path,
    menu: &Path,
    out: &Path,
    words: Option<PathBuf>,
    tasks: &[&'static str],
) -> Result<(), String> {
    let words = words.unwrap_or_else(|| default_words_path(assets));
    let exact = load_exact(assets)?;
    if tasks.iter().any(|&task| is_ej_task(task)) {
        let (pinned_menu, _) = ej::load_menu_file(&exact, menu)?;
        ej::load_ej_words(&words, &pinned_menu)?;
    }
    std::fs::create_dir_all(out).map_err(|error| format!("the output folder: {error}"))?;
    let mut entries = std::fs::read_dir(out).map_err(|error| format!("the output folder: {error}"))?;
    if entries.next().is_some() {
        return Err("the output folder is not empty; a fixture is never replaced".to_owned());
    }
    let kernel = Arc::new(Kernel::load(assets).map_err(|error| format!("the model: {}", error.0))?);
    let maker = Maker { kernel, exact, menu, words, root: assets.parent().unwrap_or(assets) };
    let host = Host::new(assets)?;
    let scratch = out.join("scratch");
    let mut names = None;
    for &task in tasks {
        let label = if task.contains("-h") { "hidden EJ task" } else { task };
        let named = |error: String| format!("{label}: {error}");
        let missing = start::missing(&maker, task, &scratch).map_err(named)?;
        let mut line = vec![("task", Value::String(task.to_owned()))];
        if !missing.is_empty() {
            std::fs::remove_dir_all(&scratch).map_err(|error| named(error.to_string()))?;
            line.push(("missing", Value::Array(missing)));
        } else {
            let folder = out.join(task);
            let start = start::make(&maker, &host, task, &folder).map_err(named)?;
            check(&host, &maker, &folder.join(SESSION), &scratch, menu, &start).map_err(named)?;
            let history = start.histories()[0].len();
            line.extend([
                ("session", Value::String(format!("{task}/{SESSION}"))),
                ("puzzle", Value::String(start.puzzle.name().to_owned())),
                ("state_digest", Value::String(start.state)),
                ("history", Value::Int(history as i64)),
                ("prepared", Value::Array(start.prepared)),
                ("locks", Value::Array(start.locks.into_iter().map(Value::Int).collect())),
                ("library", Value::Array(start.library)),
                ("documents", Value::Array(start.documents)),
                ("names", object(written(&maker, &mut names, &start.operands).map_err(named)?)),
                ("operands", object(start.operands)),
            ]);
            if let (Some(off), Some(heights)) = (start.off, start.heights) {
                line.push(("off", Value::Int(off as i64)));
                line.push(("heights", heights_json(&heights)));
            }
        }
        println!("{}", object(line).canonical());
    }
    Ok(())
}

fn run_words(assets: &Path, menu: &Path, out: &Path, log: Option<&Path>) -> Result<(), String> {
    let exact = load_exact(assets)?;
    ej::generate_words(&exact, menu, out, log)
}

fn run_replay(assets: &Path, menu: &Path, words: Option<PathBuf>) -> Result<(), String> {
    let exact = load_exact(assets)?;
    let words = words.unwrap_or_else(|| default_words_path(assets));
    let summary = ej::replay_words(&exact, menu, &words)?;
    println!("{}", summary.canonical());
    Ok(())
}

fn copied_session(assets: &Path, menu: &Path, session: &Path) -> Result<(TempDir, String), String> {
    if !session.is_dir() {
        return Err("the session folder does not exist".to_owned());
    }
    let scratch = TempDir::new("c600-k2-heights")?;
    copy(session, scratch.path()).map_err(|error| format!("copying session: {error}"))?;
    // Reuse the ordinary lifecycle resume checks (damage, menu pin, final transaction and digest).
    let host = Host::new(assets)?;
    let status = host.resume(scratch.path(), menu).map_err(|error| format!("the resume: {error}"))?;
    if status.get("unfinished_step_dropped") == Some(&Value::Bool(true)) {
        return Err("the session journal had an unfinished tail".to_owned());
    }
    let resumed_digest = status
        .get("revision")
        .and_then(|rev| rev.get("digest"))
        .and_then(Value::as_str)
        .ok_or("the resumed session has no digest")?
        .to_owned();
    Ok((scratch, resumed_digest))
}

fn run_heights(assets: &Path, menu: &Path, session: &Path) -> Result<(), String> {
    let (scratch, resumed_digest) = copied_session(assets, menu, session)?;
    let kernel = Arc::new(Kernel::load(assets).map_err(|error| format!("the model: {}", error.0))?);
    let exact = load_exact(assets)?;
    let gate = overlay::checkout_gate().map_err(|refusal| refusal.to_string())?;
    let exact_for_open = exact.clone();
    let mut turns = Turns::resume(Opening {
        kernel,
        exact: Box::new(move || Ok(exact_for_open)),
        folder: scratch.path(),
        menu_file: menu,
        overlay: None,
        gate: &gate,
        disk: None,
    })?;
    let head = turns.head()?;
    if head.digest() != resumed_digest {
        return Err("reopened session head disagrees with resumed digest".to_owned());
    }
    let summary = match head {
        Head::Jumbled(exact, state) => {
            let mut lh = LeftHeights::new()?;
            lh.summary(&exact, &state)?
        }
        Head::Retained(snapshot) => json::object([
            ("state_digest", Value::String(snapshot.digest().to_owned())),
            ("off", Value::Int(0)),
            ("heights", json::object([("0", Value::Int(NP as i64))])),
        ]),
    };
    println!("{}", summary.canonical());
    Ok(())
}

fn main() -> ExitCode {
    let Some(command) = parse() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = match command {
        Command::Hidden { assets, menu, session, checker, seal, closed, out } =>
            hidden::run(&assets, &menu, &session, &checker, &seal, &closed, &out),
        Command::Fixtures { assets, menu, out, words, tasks } => run_fixtures(&assets, &menu, &out, words, &tasks),
        Command::Words { assets, menu, out, log } => run_words(&assets, &menu, &out, log.as_deref()),
        Command::Replay { assets, menu, words } => run_replay(&assets, &menu, words),
        Command::Heights { assets, menu, session } => run_heights(&assets, &menu, &session),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("c600-k2-fixtures: {error}");
            ExitCode::FAILURE
        }
    }
}
