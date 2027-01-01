//! The start states of the benchmark's tasks. Each is a new session on which the shell's own turns ([`Turns`]) commit
//! legal rows of the command layer; no state is set. What a task needs and main does not have yet stands in
//! [`missing`], by the package of docs/progress/1.0/k2-wiring-1-plan.md that brings it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use c600_command::customisation::LAYOUT_SET_ROW;
use c600_command::macros::macro_record;
use c600_command::{FrameChain, FrameStamp, PresentedFrame, ShownPreview, Status, Table, UndoClass};
use c600_jumble::twist::Twist;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Step, PIECES, SLOTS};
use c600_session::disk::FsDisk;
use c600_shell_host::fixture;
use c600_shell_host::overlay;
use c600_shell_host::services::SAVES;
use c600_shell_host::turns::{Head, Opening, Puzzle, Turns};

use crate::ej::{load_ej_entry, load_menu_file, EJ_TASKS};
use crate::heights::{max_height, LeftHeights};
use crate::host::Host;

pub const TASKS: [&str; 11] = ["M1", "M2", "M3", "M4", "M5", "M6", "M7", "M8", "M9", "M10", "M11"];
pub const ES_TASK: &str = "ES";
/// The fixed scramble seed and turn count for ES's start state.
const ES_SEED: i64 = 847_291;
const ES_SCRAMBLE_LENGTH: i64 = 1_000;

pub fn is_ej_task(task: &str) -> bool {
    EJ_TASKS.contains(&task)
}

/// The rows that a start state cannot do without, each with its task and its package. A row leaves this list when the
/// recipe of its task is written in [`make`]: every task has one now.
const NEEDS: &[(&str, &str, &str)] = &[];

/// What M9's research session is granted beside the pinned menu, each file under its name in the checkout: the archive's
/// manifest, the four members that the task's claim files are, and what else the claim's binding asks for before its check
/// may run (`c600-archive`, edition 1). The Rust test compares the list with that binding.
const GRANTED: [&str; 20] = [
    "work/experiments/language-lx/envelope-facts/MANIFEST.json",
    "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json",
    "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json",
    "research/jumbling/restoration/15-lowering-machine/results/runs/s7305-pstar.json",
    "research/jumbling/restoration/16-six-jams/jams.json",
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json",
    "assets/manifest.json",
    "assets/model.npz",
    "assets/primitives.npz",
    "research/jumbling/exact.py",
    "research/jumbling/fixtures/wj.py",
    "research/jumbling/sim/__init__.py",
    "research/jumbling/sim/kernel.py",
    "research/jumbling/sim/kplus.py",
    "research/jumbling/sim/model.py",
    "research/jumbling/sim/regions.py",
    "research/jumbling/sim/state.py",
    "research/jumbling/sim/twists.py",
    "research/jumbling/theory/trees.py",
    "research/jumbling/witness.py",
];
/// The name of the pinned menu among them. The checkout has it only as a part of the twist menu file.
const GRANTED_MENU: &str = "fixtures/wj-I_a.menu.json";

/// The orbit that M3's solver works on, and the locked one, which comes before it in the certified order: O6 is the first
/// of `assets/seed_atlas.json`'s stages. The library's other seed is O25's, a word of the same length as O33's.
const ORBIT: i64 = 33;
const LOCKED: i64 = 6;
const OTHER: i64 = 25;
/// The layer that M5's solver looks at, by its cell and its number (`filter.cell` and `filter.layer` of the reference).
const LAYER: (i64, i64) = (0, 2);
/// The letter of the reference's turn there.
const TURN: i64 = 1;
/// The letters of M5's scramble.
const SCRAMBLE: usize = 100;
/// The library's names. They say nothing about what a macro does.
const NAMES: [&str; 3] = ["first", "second", "third"];

/// M10's two logs, the damaged one first. The names do not say which it is.
const LOGS: [&str; 2] = ["log-1.c600log", "log-2.c600log"];
/// The preferences of M10's solve: a look as the window stores one (`Appearance.Store` of tools/looklab/app/Chrome). No line
/// is the shipped default; only the theme is the one that the window starts with where Windows is set to light.
const LOOK: &str = "theme=paper\ndensity=comfortable\nscale=1.25\ncontrast=high\nscene=inspecting\ncharacter=other\n\
    motion=reduced\nrewards=off\nknob.paper.accentHue=310\nknob.paper.blackLevel=0.04\nknob.paper.contrast=1.1\n\
    knob.paper.gridIntensity=0.8\nknob.paper.tone=-0.02";
/// M11's layout: the window's first one, with the density changed from the shipped preset to the next, as the window keeps a
/// change by hand (`hand1` of OverlaySession.Layout.cs): its name, then the layout before and after it in six parts each. The
/// shipped preset is the densest one, so from there no solver could make the panels denser.
const LAYOUT: [&str; 3] = ["Appearance: density default", "compact", "default"];
/// The parts of such a layout for one density: the look, the name, the panes, the labels, the key set and the pane that fills all.
const PARTS: [&str; 6] = [
    "theme=paper\ndensity={density}\nscale=1\nscene=solving",
    "solve",
    r#"{"docks":{"left":"library","right":"history","bottom":null},"pair":{"arrangement":"side","ratio":0.5},"focus":false,"centre":{"tabs":["pair"],"active":0}}"#,
    "off",
    "default",
    "",
];
/// The script that the solver of M2 and of M10 has not saved.
const UNSAVED: &str = "\
edition \"6cs-1\";
module notes requires [];

# The orbits that I have finished. I add each one by hand.
export fn finished() -> List<Nat> effects [] {
    return list<Nat>();
}
";

/// What every start state is made with.
pub struct Maker<'a> {
    pub kernel: Arc<Kernel>,
    pub exact: Arc<Exact>,
    pub menu: &'a Path,
    pub words: PathBuf,
    /// The checkout that the assets are in.
    pub root: &'a Path,
}

/// A finished start state.
pub struct Start {
    pub puzzle: Puzzle,
    /// The digest of the head.
    pub state: String,
    /// The committed rows in order, each with its action order and the state after it.
    pub prepared: Vec<Value>,
    pub locks: Vec<i64>,
    pub library: Vec<Value>,
    /// The files beside the session, `files/<name>` each.
    pub documents: Vec<Value>,
    /// The operands of the reference script that only the start state fixes.
    pub operands: Vec<(&'static str, Value)>,
    /// For EJ tasks: the exact off-lattice piece count and left-height histogram.
    pub off: Option<usize>,
    pub heights: Option<BTreeMap<i64, usize>>,
}

impl Start {
    /// The orders of the prepared entries that stand in the move history, in the desk's and in the layout's (ADR-D01.14).
    pub fn histories(&self) -> [Vec<usize>; 3] {
        let table = Table::h08();
        let mut histories = [vec![], vec![], vec![]];
        for (at, entry) in self.prepared.iter().enumerate() {
            let row = entry.get("row").and_then(Value::as_str).and_then(|row| table.row(row));
            let Some(row) = row else { continue };
            let history = match row.undo {
                UndoClass::Journal => 0,
                UndoClass::Workspace => 1,
                UndoClass::Layout => 2,
                // The one arrangement that a start state makes has no mark of an arrangement by hand (`hand1`).
                UndoClass::None if row.id == LAYOUT_SET_ROW => 2,
                // A lock stands in no history.
                UndoClass::None => continue,
            };
            histories[history].push(at + 1);
        }
        histories
    }
}

fn text(value: impl Into<String>) -> Value {
    Value::String(value.into())
}

/// An object of a list of fields.
pub fn object<'a>(fields: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

fn ints<T: Copy + Into<i64>>(values: &[T]) -> Value {
    Value::Array(values.iter().map(|&value| Value::Int(value.into())).collect())
}

/// A recipe of one literal word.
fn recipe(letters: &[i32]) -> Value {
    let word = json::object([("kind", text("word")), ("moves", ints(letters))]);
    json::object([("recipe", Value::Array(vec![word]))])
}

fn inverse(word: &[i32]) -> Vec<i32> {
    word.iter().rev().map(|&letter| -letter).collect()
}

/// A session while its start state is made.
struct Solve<'a> {
    maker: &'a Maker<'a>,
    turns: Turns,
    prepared: Vec<Value>,
}

impl<'a> Solve<'a> {
    /// The session of `part` (a task, or a copy beside it) in `folder`. Two makings of it have to be equal. So its name
    /// comes from `part`, where the program draws one at random; and it is made on a disk that is given to it, so it stays
    /// in its first command epoch, where one that the program makes is opened again under a random epoch. The notes of its
    /// actions all name one time.
    fn new(maker: &'a Maker<'a>, folder: &Path, puzzle: Puzzle, part: &str) -> Result<Solve<'a>, String> {
        let gate = overlay::checkout_gate().map_err(|refusal| refusal.to_string())?;
        let disk = FsDisk::new(folder).map_err(|error| format!("the session folder: {error}"))?;
        let opening = Opening {
            kernel: maker.kernel.clone(),
            exact: Box::new(|| Ok(maker.exact.clone())),
            folder,
            menu_file: maker.menu,
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let name = c600_digest::sha256_hex(format!("start state {part}").as_bytes());
        let clock = || UNIX_EPOCH + Duration::from_secs(1_798_156_800); // 25 December 2026, 00:00 UTC
        let turns = Turns::create_on(opening, puzzle, Box::new(disk), &name, Some(clock))?;
        let mut solve = Solve { maker, turns, prepared: Vec::new() };
        if puzzle == Puzzle::JumbleOn {
            solve.note("jumble.on", vec![])?; // the opening commits it
        }
        Ok(solve)
    }

    /// Keeps the entry that `row` made. Its order is its number here, which `check` in main.rs compares with the resumed
    /// session's; the journal's event has that number where the entry is the head's, and a saved macro or a lock has none.
    fn note(&mut self, row: &str, what: Vec<(&str, Value)>) -> Result<(), String> {
        let order = self.prepared.len() as i64 + 1;
        let event = text(format!("e{order}"));
        let rev = self.turns.revision_ref()?;
        let post = match self.turns.puzzle() {
            Puzzle::JumbleOn => {
                rev.get("digest").and_then(Value::as_str).ok_or("the revision has no digest")?.to_owned()
            }
            Puzzle::JumbleOff => self.turns.head()?.digest(),
        };
        let head = [("order", Value::Int(order)), ("row", text(row)), ("post", text(post))];
        let event = (rev.get("head") == Some(&event)).then_some(("event", event));
        self.prepared.push(object(head.into_iter().chain(event).chain(what)));
        Ok(())
    }

    /// Sends `row`, which must take effect.
    fn commit(&mut self, row: &str, args: Value, what: Vec<(&str, Value)>) -> Result<(), String> {
        match self.turns.invoke(row, args)?.status {
            Status::Committed(_) | Status::Completed(_) => self.note(row, what),
            Status::Refused(error) | Status::Failed(error) => {
                Err(format!("`{row}` took no effect: {}: {}", error.code, error.detail))
            }
            status => Err(format!("`{row}` took no effect: {}", status.name())),
        }
    }

    /// The item of the pinned menu at `cap` that `wanted` accepts.
    fn item(&mut self, cap: usize, wanted: impl Fn(&Exact, &Twist) -> bool) -> Result<u64, String> {
        let menu = self.turns.pinned_menu()?;
        let twists = menu.for_cap(&self.maker.exact, cap).map_err(|error| format!("cap {cap}: {error:?}"))?;
        let found = twists.iter().position(|twist| wanted(&self.maker.exact, twist));
        found.map(|item| item as u64).ok_or_else(|| format!("no such turn at cap {cap} in the pinned menu"))
    }

    /// The cap of the generator `letter`, and the item of the pinned menu there whose word it is.
    fn letter_item(&mut self, letter: i64) -> Result<(usize, u64), String> {
        let cap = (letter.unsigned_abs() as usize - 1) / 2;
        let item = self.item(cap, |exact, twist| {
            twist.kidx.and_then(|k| exact.kplus.a4_word(cap, k)).is_some_and(|word| word == [letter])
        })?;
        Ok((cap, item))
    }

    /// One live turn whose word is the generator `letter`.
    fn turn(&mut self, letter: i64) -> Result<(), String> {
        let (cap, item) = self.letter_item(letter)?;
        let menu = self.turns.pinned_menu()?;
        let binding = Binding {
            request: menu_request(&menu.identity, &menu.order, item),
            cap: cap as u32,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: menu.identity.clone(), order: menu.order.clone() }),
        };
        let Value::Object(mut rotation) = binding.to_json() else { return Err("a binding is an object".to_owned()) };
        let cap = rotation.remove("cap").unwrap_or(Value::Null);
        let args = json::object([("cap", cap.clone()), ("rotation", Value::Object(rotation))]);
        let what = vec![("cap", cap), ("item", Value::Int(item as i64)), ("letters", ints(&[letter]))];
        self.commit("twist.apply", args, what)
    }

    /// One turn of a journal's record, with Jumble on.
    fn menu_turn(&mut self, record: &Value) -> Result<(), String> {
        let turn =
            Twist::from_record(&self.maker.exact, record).map_err(|error| format!("a journal's turn: {error:?}"))?;
        let item = self.item(turn.grip, |_, twist| twist.matrix == turn.matrix)?;
        let cap = u32::try_from(turn.grip).map_err(|_| "journal cap out of range".to_owned())?;
        let item = u32::try_from(item).map_err(|_| "journal menu item out of range".to_owned())?;
        self.menu_item(cap, item)
    }

    /// One turn `(cap, item)` of the pinned menu, with Jumble on.
    fn menu_item(&mut self, cap: u32, item: u32) -> Result<(), String> {
        self.turns.twist_letter(cap, u64::from(item))?;
        self.note("jumble.twist.menu", vec![("cap", Value::Int(i64::from(cap))), ("item", Value::Int(i64::from(item)))])
    }

    /// Previews `draft`, presents one frame showing it, and commits `operation.execute`.
    fn preview_and_execute(&mut self, draft: Value, what: Vec<(&str, Value)>) -> Result<(), String> {
        let receipt = self.turns.invoke("operation.preview", json::object([("draft", draft)]))?;
        if let Status::Refused(error) | Status::Failed(error) = receipt.status {
            return Err(format!("the preview: {}: {}", error.code, error.detail));
        }
        self.turns.run_jobs()?;
        let pending = self.turns.pending().ok_or("no preview is pending")?;
        let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
        let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: 1 };
        let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
        self.turns.present(&frame).map_err(|error| format!("the preview's frame: {}: {}", error.code, error.detail))?;
        let args = json::object([("preview", Value::Int(pending.id as i64))]);
        self.commit("operation.execute", args, what)
    }

    /// One word as the solver commits it: its preview is built, a frame shows it, and the commit binds that frame.
    fn word(&mut self, letters: &[i32]) -> Result<(), String> {
        self.preview_and_execute(recipe(letters), vec![("letters", ints(letters))])
    }

    /// The end of the session: its folder is complete, and its lock is free.
    fn end(
        mut self,
        locks: Vec<i64>,
        library: Vec<Value>,
        operands: Vec<(&'static str, Value)>,
    ) -> Result<Start, String> {
        let state = self.turns.head()?.digest();
        Ok(Start {
            puzzle: self.turns.puzzle(),
            state,
            prepared: self.prepared,
            locks,
            library,
            documents: vec![],
            operands,
            off: None,
            heights: None,
        })
    }
}

/// What `task` needs and main does not have, asked of a session in the empty folder `scratch`.
pub fn missing(maker: &Maker, task: &str, scratch: &Path) -> Result<Vec<Value>, String> {
    let needs: Vec<_> = NEEDS.iter().filter(|need| need.0 == task).collect();
    if needs.is_empty() {
        return Ok(Vec::new());
    }
    let palette = Solve::new(maker, scratch, Puzzle::JumbleOff, "scratch")?.turns.palette()?;
    let entries = palette.get("entries").and_then(Value::as_array).ok_or("the palette has no entries")?;
    let mut missing = Vec::new();
    for &(_, what, package) in needs {
        let entry = entries.iter().find(|entry| entry.get("row").and_then(Value::as_str) == Some(what));
        let entry = entry.ok_or_else(|| format!("the command table has no row `{what}`"))?;
        if let Some(code) = entry.get("unavailable").and_then(Value::as_str) {
            missing.push(json::object([("needs", text(what)), ("package", text(package)), ("code", text(code))]));
        }
    }
    if missing.is_empty() {
        return Err(format!(
            "{task}: all that its start state needs is here now, and its recipe is still to be written"
        ));
    }
    Ok(missing)
}

/// Makes the start state of `task` in `folder/session`, and what else it needs beside that. `host` has no solve open.
pub fn make(maker: &Maker, host: &Host, task: &str, folder: &Path) -> Result<Start, String> {
    let session = folder.join(fixture::SESSION);
    let start = |puzzle| Solve::new(maker, &session, puzzle, task);
    match task {
        "M1" | "M4" | "M7" => start(Puzzle::JumbleOff)?.end(vec![], vec![], vec![]),
        "M2" => second_day(host, folder, start(Puzzle::JumbleOff)?),
        "M3" => home_block(start(Puzzle::JumbleOff)?),
        "M5" => scrambled(start(Puzzle::JumbleOff)?),
        "M6" => {
            practice(maker, &folder.join("practice"))?;
            three_turns(start(Puzzle::JumbleOff)?)
        }
        "M8" => {
            let file = menu_file(maker)?;
            let records = file.get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
            let records = records.filter(|records| records.len() >= 2).ok_or("the twist menu file has no journal")?;
            let mut solve = start(Puzzle::JumbleOn)?;
            records[..2].iter().try_for_each(|record| solve.menu_turn(record))?;
            solve.end(vec![], vec![], vec![])
        }
        // The solve, and beside it the files that the reference grants its research session. That session is not made here:
        // each one has a random identity, so no two makings would be equal, and the reference opens an empty one, which the
        // program makes itself.
        "M9" => {
            let mut solve = start(Puzzle::JumbleOff)?;
            solve.turn(1)?;
            let documents = granted(maker, &folder.join("files"))?;
            Ok(Start { documents, ..solve.end(vec![], vec![], vec![])? })
        }
        "M10" => two_logs(host, folder, start(Puzzle::JumbleOff)?),
        "M11" => {
            let mut solve = start(Puzzle::JumbleOff)?;
            [1, 2, 5].into_iter().try_for_each(|letter| solve.turn(letter))?;
            solve.commit(
                LAYOUT_SET_ROW,
                json::object([("layout", json::object([("hand1", text(hand_layout()))]))]),
                vec![],
            )?;
            solve.end(vec![], vec![], vec![])
        }
        ES_TASK => es_scramble(start(Puzzle::JumbleOff)?),
        task if is_ej_task(task) => {
            let (menu, _) = load_menu_file(&maker.exact, maker.menu)?;
            let entry = load_ej_entry(&maker.words, &menu, task)?;
            let mut solve = start(Puzzle::JumbleOn)?;
            for &[cap, item] in &entry.word {
                solve.menu_item(cap, item)?;
            }
            let Head::Jumbled(exact, state) = solve.turns.head()? else {
                return Err("an EJ session must have Jumble on".to_owned());
            };
            let digest = state.digest(&exact);
            let off = state.off_lattice_count();
            let mut lh = LeftHeights::new()?;
            let heights = lh.histogram(&state)?;
            if digest != entry.state_digest
                || off != entry.off
                || heights != entry.heights
                || max_height(&heights) != entry.height
            {
                return Err("EJ head disagrees with the pinned manifest".to_owned());
            }
            Ok(Start {
                puzzle: solve.turns.puzzle(),
                state: digest,
                prepared: solve.prepared,
                locks: vec![],
                library: vec![],
                documents: vec![],
                operands: vec![],
                off: Some(off),
                heights: Some(heights),
            })
        }
        _ => Err(format!("{task} has no recipe")),
    }
}

fn menu_file(maker: &Maker) -> Result<Value, String> {
    let file = std::fs::read(maker.menu).map_err(|error| format!("the twist menu file: {error}"))?;
    json::parse(&file).map_err(|error| format!("the twist menu file is not JSON: {error:?}"))
}

/// Writes the files of M9's research session to `folder`, and answers the name and the digest of each.
fn granted(maker: &Maker, folder: &Path) -> Result<Vec<Value>, String> {
    let menu = menu_file(maker)?.get("menu").ok_or("the twist menu file has no menu")?.canonical().into_bytes();
    let mut documents = Vec::new();
    for name in GRANTED.into_iter().chain([GRANTED_MENU]) {
        let failed = |error: std::io::Error| format!("the granted file {name}: {error}");
        let bytes =
            if name == GRANTED_MENU { menu.clone() } else { std::fs::read(maker.root.join(name)).map_err(failed)? };
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(folder)).map_err(failed)?;
        std::fs::write(&file, &bytes).map_err(failed)?;
        documents.push(document(name, &bytes));
    }
    Ok(documents)
}

fn document(name: &str, bytes: &[u8]) -> Value {
    json::object([("name", text(name)), ("sha256", text(c600_digest::sha256_hex(bytes)))])
}

/// Sends `row` to the host's solve, and answers its receipt once it has ended. It must take effect.
fn ended(host: &Host, row: &str, args: Value) -> Result<Value, String> {
    let sent = host.invoke(row, &args)?;
    let command = sent.get("command").ok_or_else(|| format!("`{row}` has no command"))?;
    let end = Instant::now() + Duration::from_secs(120);
    while Instant::now() < end {
        host.pump()?;
        let answer = host.receipts()?;
        let mut receipts = answer.get("receipts").and_then(Value::as_array).into_iter().flatten();
        if let Some(receipt) = receipts.find(|receipt| receipt.get("command") == Some(command)) {
            let done = receipt.get("code") == Some(&Value::Null);
            return done.then(|| receipt.clone()).ok_or_else(|| format!("`{row}`: {}", receipt.canonical()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err(format!("`{row}` does not end"))
}

fn part(value: &Value, key: &str) -> Result<Value, String> {
    value.get(key).cloned().ok_or_else(|| format!("the host names no {key}"))
}

/// Leaves the script [`UNSAVED`] in the closed solve in `folder` as the program leaves one that was never saved, and with
/// `look` the preferences. The program writes both, on a copy in `folder/making`, which does not stay: a solve that the
/// program has opened has a random epoch in its journal, so no two makings of it are equal. What the program writes beside
/// the journal has no epoch, so the solve gets those files from the copy, byte for byte.
fn unsaved_script(maker: &Maker, host: &Host, folder: &Path, look: Option<&str>) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("the files beside the solve: {error}");
    let (session, copy) = (folder.join(fixture::SESSION), folder.join("making").join("copy"));
    crate::copy(&session, &copy).map_err(failed)?;
    let status = host.resume(&copy, maker.menu)?;
    if let Some(look) = look {
        let Value::Object(mut inventory) = part(&status, "inventory")? else { return Err("no inventory".to_owned()) };
        inventory.insert("preferences".to_owned(), text(look));
        let inventory = [("revision", part(&status, "revision")?), ("inventory", Value::Object(inventory))];
        host.session_inventory(&json::object(inventory))?;
    }
    let receipt = ended(host, "file.document.new", json::object([("kind", text("script"))]))?;
    let Value::Object(mut mark) = part(&receipt, "document")? else { return Err("no new document".to_owned()) };
    mark.retain(|key, _| ["document", "number", "edit", "sha256", "file"].contains(&key.as_str()));
    let expect = json::object([("opening", part(&receipt, "opening")?), ("document", Value::Object(mark))]);
    let edited = host.edit_document_on(&expect, UNSAVED)?;
    if edited.get("sha256") != Some(&text(c600_digest::sha256_hex(UNSAVED.as_bytes()))) {
        return Err(format!("the script was not taken: {}", edited.canonical()));
    }
    host.close()?;
    std::fs::create_dir(session.join(SAVES)).map_err(failed)?;
    let saved = Path::new(SAVES).join("session.c600log");
    for written in look.map(|_| Path::new("workspace.json")).into_iter().chain([&*saved]) {
        std::fs::copy(copy.join(written), session.join(written)).map_err(failed)?;
    }
    std::fs::remove_dir_all(&copy).map_err(failed)
}

/// M2: a solve without an action, and an unsaved script. The layout L0 is the first of the shipped ones
/// (`tools/looklab/data/design/workspaces.json`), which has the history open: a solve keeps a layout only as steps of its
/// layout history, and that is empty here, so the window opens with that one. tests/test_k2_fixtures.py holds it to that.
fn second_day(host: &Host, folder: &Path, solve: Solve) -> Result<Start, String> {
    let maker = solve.maker;
    let start = solve.end(vec![], vec![], vec![])?;
    unsaved_script(maker, host, folder, None)?;
    std::fs::remove_dir(folder.join("making")).map_err(|error| format!("the files beside the solve: {error}"))?;
    Ok(start)
}

/// M10: the solve after one turn, with preferences and an unsaved script, and beside it two logs of another solve, which
/// the program writes on that solve in `folder/making`, which does not stay.
fn two_logs(host: &Host, folder: &Path, mut solve: Solve) -> Result<Start, String> {
    let (maker, making) = (solve.maker, folder.join("making"));
    let failed = |error: std::io::Error| format!("the files beside the solve: {error}");
    solve.turn(5)?;
    let start = solve.end(vec![], vec![], vec![])?;
    unsaved_script(maker, host, folder, Some(LOOK))?;

    let (other, files) = (making.join("other"), folder.join("files"));
    let mut another = Solve::new(maker, &other, Puzzle::JumbleOff, "M10 log")?;
    [1, 2].into_iter().try_for_each(|letter| another.turn(letter))?;
    drop(another);
    std::fs::create_dir(&files).map_err(failed)?;
    host.resume(&other, maker.menu)?;
    let granted = part(&host.open_folder(&files)?, "folder")?;
    let destination = format!("{}/{}", granted.as_str().ok_or("the folder has no name")?, LOGS[1]);
    let export = [("history", "session"), ("format", "c600log"), ("destination", &destination)];
    ended(host, "file.log.export", json::object(export.map(|(name, value)| (name, text(value)))))?;
    host.close()?;
    std::fs::remove_dir_all(&making).map_err(failed)?;

    let good = std::fs::read(files.join(LOGS[1])).map_err(failed)?;
    let bad = damaged(&good)?;
    std::fs::write(files.join(LOGS[0]), &bad).map_err(failed)?;
    Ok(Start { documents: vec![document(LOGS[0], &bad), document(LOGS[1], &good)], ..start })
}

/// `log` with another first digit in the state that it records for its end. Its last turn records the same state before.
fn damaged(log: &[u8]) -> Result<Vec<u8>, String> {
    let record = json::parse(log).map_err(|error| format!("the exported log is not JSON: {error:?}"))?;
    let state = ["payload", "log", "saved", "state", "sha256"].iter().try_fold(&record, |value, key| value.get(key));
    let state = state.and_then(Value::as_str).ok_or("the exported log records no state")?;
    let place =
        log.windows(state.len()).rposition(|bytes| bytes == state.as_bytes()).ok_or("the state is not there")?;
    let mut damaged = log.to_vec();
    damaged[place] = if log[place] == b'0' { b'1' } else { b'0' };
    Ok(damaged)
}

/// ES: the full standard puzzle, mixed by `session.scramble` (1,000 turns, fixed seed), committed as the program
/// does it, draft cleared, no lock, no macro, first shipped layout.
fn es_scramble(mut solve: Solve) -> Result<Start, String> {
    let args = json::object([
        ("seed", Value::Int(ES_SEED)),
        ("length", Value::Int(ES_SCRAMBLE_LENGTH)),
        ("phase", text("Core")),
    ]);
    solve.commit("session.scramble", args, vec![])?;
    solve.preview_and_execute(json::object([("record", text("solving/draft"))]), vec![])?;
    let clear = json::object([("phase", text("Core")), ("word", json::object([("recipe", Value::Array(vec![]))]))]);
    solve.commit("operation.phase.edit", clear, vec![])?;
    solve.end(vec![], vec![], vec![])
}

/// [`LAYOUT`] as the window reads it: Brotli in base64, here with its text uncompressed.
fn hand_layout() -> String {
    let [name, before, after] = LAYOUT;
    let layouts = [before, after].into_iter().flat_map(|density| PARTS.map(|part| part.replace("{density}", density)));
    let plain = std::iter::once(name.to_owned()).chain(layouts).collect::<Vec<_>>().join("\n\u{1e}\n");
    // A window of 16 bits, one block of so many bytes as they are, and the empty last block (RFC 7932, section 9).
    let head = ((plain.len() as u32 - 1) << 4 | 1 << 20).to_le_bytes();
    base64(&[&head[..3], plain.as_bytes(), &[3]].concat())
}

/// Standard base64 with padding.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut written = String::new();
    for three in bytes.chunks(3) {
        let all = three.iter().chain(&[0; 2]).take(3).fold(0, |all, &byte| all << 8 | usize::from(byte));
        let digit = |n: usize| if n <= three.len() { char::from(DIGITS[all >> (18 - 6 * n) & 63]) } else { '=' };
        written.extend((0..4).map(digit));
    }
    written
}

/// The word [1, 2, 5] as three live turns. A practice copy replays live turns and no word (P2, `lifecycle::practice`).
fn three_turns(mut solve: Solve) -> Result<Start, String> {
    [1, 2, 5].into_iter().try_for_each(|letter| solve.turn(letter))?;
    solve.end(vec![], vec![], vec![])
}

/// The copy that `session.practice` starts from: a session with the same turns, and the record that P2 reads there.
fn practice(maker: &Maker, folder: &Path) -> Result<(), String> {
    let mut solve = Solve::new(maker, &folder.join(fixture::SESSION), Puzzle::JumbleOff, "practice")?;
    [1, 2, 5].into_iter().try_for_each(|letter| solve.turn(letter))?;
    let (puzzle, committed) = (solve.turns.puzzle(), solve.turns.committed().to_vec());
    let record = json::object([
        ("format", text(fixture::FORMAT)),
        ("session", text(fixture::SESSION)),
        ("puzzle", text(puzzle.name())),
        ("revision", Value::Int(puzzle.opened_at() as i64 + committed.len() as i64)),
        ("digest", text(solve.turns.head()?.digest())),
        ("committed", Value::Array(committed)),
    ]);
    std::fs::write(folder.join(fixture::RECORD), record.canonical() + "\n")
        .map_err(|error| format!("the practice copy's record: {error}"))
}

/// M5: a fixed legal scramble, committed as one word. The named piece lies in the layer that the task looks at, and the
/// reference's turn moves it. That turn is the first of cap C1, the only cap whose turns have keys without Jumble. It turns
/// the layer around its own cell in itself, so the piece has another place then, in the same layer. The piece has one sticker,
/// so one cell and one layer. No orbit is locked: every turn moves every orbit, so a lock refuses each single turn.
fn scrambled(mut solve: Solve) -> Result<Start, String> {
    let kernel = solve.maker.kernel.clone();
    let refused = |refusal: c600_kernel::Refusal| format!("{}: {}", refusal.code, refusal);
    let letter = |n: usize| {
        let drawn = c600_digest::sha256_hex(format!("M5 scramble {n}").as_bytes());
        let drawn = u32::from_str_radix(&drawn[..8], 16).map_err(|error| error.to_string())?;
        let letter = 1 + (drawn >> 1) as i32 % c600_kernel::GENERATORS as i32;
        Ok(if drawn & 1 == 0 { letter } else { -letter })
    };
    solve.word(&(0..SCRAMBLE).map(letter).collect::<Result<Vec<i32>, String>>()?)?;

    let state = solve.turns.state()?;
    let turn = kernel.word(&[TURN]).map_err(refused)?;
    let Derivation::Derived(after) =
        kernel.derive(&state, &turn, &ProtectedSet::none()).map_err(|error| format!("the kernel: {error:?}"))?
    else {
        return Err("a turn is refused without a lock".to_owned());
    };
    let layer = kernel.layer_members(LAYER.0, LAYER.1).map_err(refused)?.pieces;
    let all: Vec<i64> = (0..PIECES as i64).collect();
    let [places, moved] = [&state, &after.state].map(|state| kernel.positions(state, &all).map_err(refused));
    let (places, moved) = (places?, moved?);
    let named = places.iter().zip(&moved).find(|(place, moved)| {
        let one_sticker = i64::from(place.orbit) == ORBIT && place.home.len() == 1;
        let inside = place.position.is_some_and(|place| layer.contains(&place));
        one_sticker && !place.solved() && inside && place.position != moved.position
    });
    let named = named.ok_or("the turn moves no scrambled piece of the orbit in the layer")?.0.piece as i64;
    let (cap, item) = solve.letter_item(TURN)?;
    let [cap, item] = [cap as i64, item as i64].map(Value::Int);
    solve.end(vec![], vec![], vec![("Q", Value::Int(named)), ("T.cap", cap), ("T.rotation", item)])
}

/// M3: a library of three macros, a locked orbit, and the inverse of a certified star of [`ORBIT`], so that one star
/// brings its third piece home. Everything about that star comes from the kernel's certified tables.
fn home_block(mut solve: Solve) -> Result<Start, String> {
    let kernel = solve.maker.kernel.clone();
    let refused = |refusal: c600_kernel::Refusal| format!("{}: {}", refusal.code, refusal);
    let failed = |error: c600_kernel::Error| format!("the kernel: {error:?}");
    let star = |orbit: i64, node: usize, sign: i64| {
        let [orbit, node, sign] = [orbit, node as i64, sign].map(Value::Int);
        let step = json::object([("kind", text("star")), ("orbit", orbit), ("node", node), ("sign", sign)]);
        kernel.recipe(&Value::Array(vec![step])).map_err(refused)
    };
    let letters =
        |orbit, node, sign| star(orbit, node, sign).and_then(|recipe| kernel.letters(&recipe).map_err(refused));
    let net = |word: &[i32]| {
        let word: Vec<i64> = word.iter().map(|&letter| letter.into()).collect();
        let recipe = kernel.word(&word).map_err(refused)?;
        kernel.effect(&recipe).map(|effect| effect.net_sha256).map_err(failed)
    };

    // The first setup of the table that is neither empty nor its own inverse, since then Prepare differs from Cleanup.
    let mut found = None;
    for node in 0..kernel.star_nodes(ORBIT as usize).unwrap_or(0) {
        let recipe = star(ORBIT, node, 1)?;
        let [Step::Star(star)] = recipe.steps() else { return Err("a star is one step".to_owned()) };
        if !star.path().is_empty() && net(star.path())? != net(&inverse(star.path()))? {
            found = Some((node, star.path().to_vec(), recipe));
            break;
        }
    }
    let (node, setup, home) = found.ok_or("no setup differs from its inverse")?;
    let [a, b] = kernel.orbit_buffers(ORBIT as usize).ok_or("the orbit has no buffers")?;

    let mut library = Vec::new();
    for (name, word) in NAMES.into_iter().zip([letters(OTHER, 0, 1)?, letters(ORBIT, 0, 1)?, letters(ORBIT, 0, -1)?]) {
        let args = json::object([("word", recipe(&word)), ("name", text(name)), ("confirm", Value::Bool(true))]);
        solve.commit("macro.save", args, vec![("name", text(name))])?;
        library.push(json::object([("name", text(name)), ("letters", ints(&word))]));
    }
    solve.commit(
        "protection.orbit.set",
        json::object([("orbits", ints(&[LOCKED]))]),
        vec![("orbits", ints(&[LOCKED]))],
    )?;
    solve.word(&letters(ORBIT, node, -1)?)?;

    // Read X and Z off the state, not off the table.
    let state = solve.turns.state()?;
    let all: Vec<i64> = (0..PIECES as i64).collect();
    let places = kernel.positions(&state, &all).map_err(refused)?;
    let moved: Vec<_> = places.iter().filter(|place| !place.solved()).collect();
    let [x] = moved.iter().filter(|place| place.position == Some(b)).collect::<Vec<_>>()[..] else {
        return Err("no piece lies at the second buffer".to_owned());
    };
    let certified = moved.len() == 3 && moved.iter().all(|place| i64::from(place.orbit) == ORBIT);
    if !certified || x.piece == a || x.piece == b || !moved.iter().any(|place| place.piece == a) {
        return Err("the star is no three-cycle of its two buffers and a third place".to_owned());
    }
    match kernel.derive(&state, &home, &ProtectedSet::none()).map_err(failed)? {
        Derivation::Derived(end) if end.state.digest() == kernel.solved().digest() => {}
        _ => return Err("one star does not solve the prepared state".to_owned()),
    }
    let cell = i64::from(x.home[0]) / (SLOTS as i64 / 600);
    let block = kernel.layer_members(cell, 0).map_err(refused)?;
    if !block.slots.iter().any(|&slot| slot as i64 == i64::from(x.home[0])) {
        return Err("the target's home is not in its cell".to_owned());
    }
    let beside = |&&piece: &&usize| i64::from(places[piece].orbit) == ORBIT && places[piece].solved();
    let z = *block.pieces.iter().find(beside).ok_or("no solved piece of the orbit is beside the target's home")?;

    let position = |place: usize| Value::Int(place as i64);
    let row = json::object([("node", position(node)), ("orbit", Value::Int(ORBIT)), ("setup", ints(&setup))]);
    let operands = vec![
        ("X", position(x.piece)),
        ("X.home", position(x.piece)),
        ("Z", position(z)),
        ("A", position(a)),
        ("B", position(b)),
        ("P", Value::Int(LOCKED)),
        ("S", text(macro_record(NAMES[1]))),
        ("K", text(row.canonical())),
    ];
    solve.end(vec![LOCKED], library, operands)
}
