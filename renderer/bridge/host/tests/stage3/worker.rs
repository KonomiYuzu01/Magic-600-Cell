//! One part of the entries, played one after another in a process of its own.
use std::any::Any;
use std::collections::BTreeMap;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::Duration;

use c600_kernel::json::{self, Value};

use crate::bench::{Bench, Model};
use crate::judge::{Look, Sent, Verdict, MADE};
use crate::play::{at_home, copy, Place};
use crate::research::{beside, is_research, RESEARCH};
use crate::samples::Samples;
use crate::stand::{at, find, text, word, Broken, Stand};

/// The time in which a row has to reach its end. The first `jumble.scramble` of a program takes about 25 seconds on a quiet
/// machine, whatever its length.
pub const END: Duration = Duration::from_secs(150);

pub struct Worker {
    pub samples: Samples,
    /// The folder with the contexts' solves, `<context>/solve`, `<context>/docs` and `<context>/made.json`.
    pub templates: PathBuf,
    /// The folder for the entries' copies.
    copies: PathBuf,
    /// A handle without a solve, and whether it is in safe mode.
    stand: Option<(bool, Stand)>,
    /// The solve that the entry before left untouched.
    open: Option<Open>,
    /// Whether every entry gets a new handle and a new copy, which shows that the shared ones change no result.
    fresh: bool,
    count: u64,
    pub bench: Option<(Bench, PathBuf)>,
    model: Option<Model>,
    /// What the host's palette says of each row on the standard solve: the code that it is unavailable with, or an empty text.
    listed: Option<BTreeMap<String, String>>,
}

/// The open solve of one entry.
pub struct Open {
    context: String,
    safe: bool,
    pub stand: Stand,
    pub place: Place,
    /// What the steps before the entry answered.
    answers: BTreeMap<String, Value>,
}

fn file(at: &Path) -> Value {
    let bytes = std::fs::read(at).unwrap_or_else(|why| panic!("{}: {why}", at.display()));
    json::parse(&bytes).unwrap_or_else(|why| panic!("{}: {why:?}", at.display()))
}

pub fn words(payload: &(dyn Any + Send)) -> String {
    let plain = payload.downcast_ref::<&str>().map(|words| (*words).to_owned());
    plain.or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "a panic without words".to_owned())
}

/// `status` without what only names the opening.
fn lasting(status: &Value) -> Value {
    let Value::Object(mut fields) = status.clone() else { return Value::Null };
    for name in ["folder", "opening", "engine_revision", "copy"] {
        fields.remove(name);
    }
    if let Some(Value::Object(revision)) = fields.get_mut("revision") {
        revision.remove("epoch");
    }
    Value::Object(fields)
}

impl Worker {
    /// Plays the entries of `job`, and writes a line as each begins and as it ends.
    pub fn run(job: &Path) {
        let job = file(job);
        let named = |name: &str| PathBuf::from(word(&job, name));
        let mut worker = Worker {
            samples: Samples::read(&named("samples")),
            templates: named("templates"),
            copies: named("copies"),
            stand: None,
            open: None,
            fresh: job.get("fresh") == Some(&Value::Bool(true)),
            count: 0,
            bench: None,
            model: None,
            listed: None,
        };
        let lines = std::fs::OpenOptions::new().create(true).append(true).open(named("lines"));
        let mut lines = lines.expect("the part's lines");
        let mut line = |fields: Vec<(&str, Value)>| {
            let fields = fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
            lines.write_all(format!("{}\n", Value::Object(fields).canonical()).as_bytes()).expect("a line");
        };
        for entry in find(&job, "entries").and_then(Value::as_array).expect("the part's entries") {
            let id = at(entry, "id");
            line(vec![("begin", id.clone())]);
            let verdict = catch_unwind(AssertUnwindSafe(|| worker.play(entry))).unwrap_or_else(|payload| {
                // Whatever the handle is now, the next entry does not get it.
                std::mem::forget((worker.stand.take(), worker.open.take(), worker.bench.take()));
                Verdict::broke(entry, format!("PANIC: {}", words(&*payload)))
            });
            line(vec![("end", id), ("reason", text(&verdict.reason)), ("result", text(verdict.result))]);
        }
        (worker.open, worker.stand, worker.bench) = (None, None, None);
    }

    fn play(&mut self, entry: &Value) -> Verdict {
        let command = word(entry, "command");
        match command.as_str() {
            // Entries that only the player's own test has: they show that one entry takes no other with it.
            "made.hang" => loop {
                std::thread::sleep(Duration::from_secs(1));
            },
            "made.panic" => panic!("a made entry panics"),
            "made.abort" => std::process::abort(),
            _ => {}
        }
        if let Some(context) = entry.get("template").and_then(Value::as_str) {
            return match if context == RESEARCH { self.make_research() } else { self.make(context) } {
                Ok(()) => Verdict { result: MADE, reason: String::new() },
                Err(why) => Verdict::not_played(why),
            };
        }
        let played = match entry.get("check").and_then(Value::as_str) {
            Some(check) if command.is_empty() => self.read(entry, &word(entry, "read"), check),
            Some(check) => self.check(entry, &command, check),
            None => self.command(entry),
        };
        played.unwrap_or_else(|why| self.left_out(&command, why))
    }

    /// The line of an entry that is not played. The samples say why some rows are left out; a reason that names a code, as
    /// `(KN5:...)`, is held against the host's palette, so that an entry turns red once its row is there.
    fn left_out(&mut self, row: &str, why: String) -> Verdict {
        let code = why.split_once("(KN5:").and_then(|(_, rest)| rest.split_once(')')).map(|(code, _)| code);
        let Some(code) = code.map(|code| format!("KN5:{code}")) else { return Verdict::not_played(why) };
        if self.listed.is_none() {
            let listed = self.enter("standard", &[]).and_then(|open| {
                let palette = open.stand.palette();
                self.exit(open, true);
                palette.map_err(|broken| format!("the palette: {broken:?}"))
            });
            let listed = match listed {
                Ok(listed) => listed,
                Err(broken) => return Verdict::when(false, format!("{why}; that cannot be checked: {broken}")),
            };
            let entries = find(&listed, "entries").and_then(Value::as_array).unwrap_or_default();
            self.listed = Some(entries.iter().map(|one| (word(one, "row"), word(one, "unavailable"))).collect());
        }
        match self.listed.as_ref().expect("the palette").get(row) {
            Some(is) if *is == code => Verdict::not_played(why),
            Some(is) if is.is_empty() => {
                Verdict::when(false, format!("the palette has the row as available, yet: {why}"))
            }
            Some(is) => Verdict::when(false, format!("the palette has the row as {is}, yet: {why}")),
            None => Verdict::when(false, format!("the palette does not list the row, yet: {why}")),
        }
    }

    /// The command layer over a copy of the solve of `context` that no entry changed.
    pub fn bench(&mut self, context: &str) -> &mut Bench {
        let other = |(bench, _): &(Bench, PathBuf)| bench.spent || self.fresh || bench.context != context;
        if self.bench.as_ref().is_some_and(other) {
            let (bench, folder) = self.bench.take().expect("a bench");
            drop(bench);
            let _ = std::fs::remove_dir_all(folder);
        }
        if self.bench.is_none() {
            self.count += 1;
            let folder = self.copies.join(format!("bench-{}", self.count));
            copy(&self.templates.join(context), &folder).expect("a copy of the context's solve");
            let model = self.model.get_or_insert_with(Model::load).clone();
            self.bench = Some((Bench::open(model, context, &folder.join("solve")), folder));
        }
        &mut self.bench.as_mut().expect("a bench").0
    }

    /// Makes the solve that the entries of `context` start from.
    fn make(&mut self, context: &str) -> Result<(), String> {
        let of = self.samples.context(context);
        let folder = self.templates.join(context);
        let (folder, from) = (folder.clone(), folder);
        let mut place = Place {
            folder,
            from,
            template: Value::Null,
            answers: Default::default(),
            made: Value::Null,
            without: false,
        };
        std::fs::create_dir_all(place.docs()).map_err(|why| why.to_string())?;
        let stand = Stand::new();
        stand.create(&place.solve(), word(&of, "puzzle") == "jumble-on");
        stand
            .open_folder(&place.docs())
            .map_err(|Broken(code, why)| format!("the documents' folder: {code}, {why}"))?;
        place.steps(&stand, &self.samples.steps(&at(&of, "steps")))?;
        let answers = Value::Object(place.answers.clone());
        let made = json::object([("status", lasting(&stand.status())), ("answers", answers)]);
        std::fs::write(place.folder.join("made.json"), made.canonical()).map_err(|why| why.to_string())?;
        // Documents that no file holds do not stand in the way of the close: the entries start without them.
        stand.close().map_err(|Broken(code, why)| format!("the close of the context's solve: {code}, {why}"))?;
        Ok(())
    }

    /// The solve of `context` for one entry: a fresh copy on which `prepare` and then the context's standing steps were done,
    /// or the open one, if the entry before changed nothing in it and this one prepares nothing.
    pub fn enter(&mut self, context: &str, prepare: &[Value]) -> Result<Open, String> {
        if let Some(mut open) = self.open.take() {
            if prepare.is_empty() && open.context == context && !self.fresh {
                open.place.answers = open.answers.clone();
                return Ok(open);
            }
            self.leave(open);
        }
        let of = self.samples.context(context);
        if of == Value::Null {
            return Err(format!("the samples have no context `{context}`"));
        }
        let without = of.get("solve") == Some(&Value::Bool(false));
        let from = self.templates.join(find(&of, "from").and_then(Value::as_str).unwrap_or(context));
        self.count += 1;
        let folder = self.copies.join(self.count.to_string());
        let told = |what: &str| {
            let what = what.to_owned();
            move |Broken(code, why): Broken| format!("{what}: {code}, {why}")
        };
        copy(&from, &folder)
            .and_then(|()| at_home(&folder.join("solve"), &from, &folder))
            .map_err(|why| format!("the copy of the context's solve: {why}"))?;
        let made = file(&folder.join("made.json"));
        let settings = of.get("safe_mode").and_then(Value::as_str);
        // A handle is in safe mode until it ends, so it serves that context alone.
        let stand = self.stand.take().filter(|(safe, _)| *safe == settings.is_some() && !self.fresh);
        let stand = match stand {
            Some((_, stand)) => stand,
            None => {
                let stand = Stand::new();
                if let Some(settings) = settings {
                    stand.safe_mode(&self.copies.join("settings"), settings).map_err(told("safe mode"))?;
                }
                stand
            }
        };
        stand.folder.replace(Some(folder.clone()));
        let place = Place {
            folder,
            from,
            template: at(&made, "answers"),
            answers: Default::default(),
            made: at(&made, "status"),
            without,
        };
        let mut open =
            Open { context: context.to_owned(), safe: settings.is_some(), stand, place, answers: Default::default() };
        if without {
            // Only what lies beside a solve can be made ready without one.
            let ready = |step: &&Value| ["solve", "fixture", "file"].iter().any(|kind| step.get(kind).is_some());
            let prepare: Vec<Value> = prepare.iter().filter(ready).cloned().collect();
            open.place.steps(&open.stand, &prepare).map_err(|why| format!("its start could not be made: {why}"))?;
            return Ok(open);
        }
        open.stand.resume(&open.place.solve()).map_err(told("the solve does not open"))?;
        let stands = lasting(&open.stand.status());
        if stands != at(&made, "status") {
            return Err(format!("the opened copy is not the solve that was made: {}", stands.canonical()));
        }
        open.stand.open_folder(&open.place.docs()).map_err(told("the documents' folder"))?;
        let named = at(&open.stand.documents().map_err(told("the documents"))?, "folders");
        if named != Value::Array(vec![text("docs")]) {
            return Err(format!("the documents' folder has another name here: {}", named.canonical()));
        }
        open.place.steps(&open.stand, prepare).map_err(|why| format!("its start could not be made: {why}"))?;
        let standing = self.samples.steps(&at(&of, "standing"));
        open.place.steps(&open.stand, &standing).map_err(|why| format!("its context could not be made: {why}"))?;
        open.answers = open.place.answers.clone();
        Ok(open)
    }

    /// Gives the solve back. The next entry gets it as it is only if this one left it `untouched`.
    pub fn exit(&mut self, open: Open, untouched: bool) {
        if untouched {
            self.open = Some(open);
        } else {
            self.leave(open);
        }
    }

    /// Closes the entry's solve and throws its copy away; a handle that does not close cleanly is not used again.
    fn leave(&mut self, open: Open) {
        let closed = open.context == "no_solve" && open.stand.status() == Value::Null || open.stand.close().is_ok();
        if closed {
            self.stand = Some((open.safe, open.stand));
        }
        let _ = std::fs::remove_dir_all(&open.place.folder);
    }

    fn command(&mut self, entry: &Value) -> Result<Verdict, String> {
        let (row, context) = (word(entry, "command"), word(entry, "context"));
        if let Some(who) = self.samples.carried(&row, &context) {
            return Err(who);
        }
        let sample = self.samples.of(&row, &context)?;
        let mut open = self.enter(&context, &sample.prepare)?;
        let research = is_research(&row);
        let ready = if research {
            self.enter_research(&mut open, &sample.late)
        } else {
            open.place.steps(&open.stand, &sample.late)
        };
        if let Err(why) = ready {
            self.exit(open, false);
            return Err(format!("its start could not be made: {why}"));
        }
        let shared = sample.prepare.is_empty() && sample.late.is_empty();
        let args = match open.place.live(&open.stand, &sample.args) {
            Ok(args) => args,
            Err(why) => {
                self.exit(open, shared);
                return Err(why);
            }
        };
        let sent = Worker::send(&open.stand, &row, &args);
        if research {
            let closed = open.stand.close_research();
            self.exit(open, closed.is_ok() && beside(&sent));
            return closed.map(|()| sent.judge(entry));
        }
        self.exit(open, shared && sent.untouched());
        Ok(sent.judge(entry))
    }

    pub fn look(stand: &Stand) -> Look {
        let documents = stand.documents().unwrap_or(Value::Null);
        let lasting_documents = ["documents", "recordings", "folders"].map(|name| (name, at(&documents, name)));
        let (preview, mut phases) = (stand.preview_state(), Value::Null);
        if at(&preview, "preview") != Value::Null {
            let asked = json::object([("read", Value::String("draft.phases".to_owned()))]);
            phases = stand.read(&asked).unwrap_or(Value::Null);
        }
        Look {
            status: lasting(&stand.status()),
            preview,
            phases,
            documents: json::object(lasting_documents),
            jobs: stand.jobs(),
            research: stand.research_data(),
            files: stand.files(),
        }
    }

    /// Sends the row and waits for its end.
    pub fn send(stand: &Stand, row: &str, args: &Value) -> Sent {
        let palette = stand.palette().unwrap_or(Value::Null);
        let listed = find(&palette, "entries").and_then(Value::as_array).unwrap_or_default();
        let unavailable = listed.iter().find(|entry| word(entry, "row") == row).map(|entry| at(entry, "unavailable"));
        let unavailable = if is_research(row) { Some(stand.research_unavailable(row)) } else { unavailable };
        let before = Worker::look(stand);
        let after = stand.latest();
        let (answer, broken) = match stand.send(row, args) {
            Ok((answer, _)) => (answer, None),
            Err(Broken(code, words)) => (Value::Null, Some((code, words))),
        };
        let command = word(&answer, "command");
        let ended = if command.is_empty() { None } else { stand.end_of(row, &answer, after, END) };
        stand.settle();
        let mine = |receipt: &Value| {
            word(receipt, "row") == row && (command.is_empty() || word(receipt, "command") == command)
        };
        let mut receipts: Vec<Value> = stand.receipts(after).into_iter().filter(mine).collect();
        let result = receipts.last().map(|receipt| word(receipt, "result/type")).unwrap_or_default();
        let mut value = receipts.last().map_or(Value::Null, |receipt| at(&stand.result(receipt), "value"));
        if is_research(row) {
            value = ended.as_ref().map_or(Value::Null, |ended| at(ended, "value"));
            receipts = ended.into_iter().collect();
        }
        Sent {
            unavailable: unavailable.unwrap_or(Value::Null),
            answer,
            broken,
            receipts,
            result,
            value,
            before,
            after: Worker::look(stand),
            all: stand.receipts(0),
        }
    }
}
