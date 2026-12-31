//! One part of the entries, played one after another in a process of its own.
use std::any::Any;
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::Duration;

use c600_kernel::json::{self, Value};

use crate::judge::{Look, Sent, Verdict, MADE, NOT_AS_STATED};
use crate::play::{copy, Place};
use crate::samples::Samples;
use crate::stand::{at, find, text, word, Broken, Stand};

/// The time in which a row has to reach its end.
const END: Duration = Duration::from_secs(40);

pub struct Worker {
    samples: Samples,
    /// The folder with the contexts' solves, `<context>/solve`, `<context>/docs` and `<context>/made.json`.
    templates: PathBuf,
    /// The folder for the entries' copies.
    copies: PathBuf,
    stand: Option<Stand>,
    count: u64,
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
            count: 0,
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
                std::mem::forget(worker.stand.take());
                Verdict { result: NOT_AS_STATED, reason: format!("PANIC: {}", words(&*payload)) }
            });
            line(vec![("end", id), ("reason", text(&verdict.reason)), ("result", text(verdict.result))]);
        }
        worker.stand = None;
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
            return match self.make(context) {
                Ok(()) => Verdict { result: MADE, reason: String::new() },
                Err(why) => Verdict::not_played(why),
            };
        }
        self.command(entry).unwrap_or_else(Verdict::not_played)
    }

    fn stand(&mut self) -> Stand {
        self.stand.take().unwrap_or_else(Stand::new)
    }

    /// Makes the solve that the entries of `context` start from.
    fn make(&mut self, context: &str) -> Result<(), String> {
        let of = self.samples.context(context);
        let folder = self.templates.join(context);
        let mut place =
            Place { folder: folder.clone(), from: folder.clone(), template: Value::Null, answers: Default::default() };
        std::fs::create_dir_all(place.docs()).map_err(|why| why.to_string())?;
        let stand = Stand::new();
        stand.create(&place.solve(), word(&of, "puzzle") == "jumble-on");
        stand
            .open_folder(&place.docs())
            .map_err(|Broken(code, why)| format!("the documents' folder: {code}, {why}"))?;
        place.steps(&stand, &self.samples.steps(&at(&of, "steps")))?;
        let made = json::object([("status", lasting(&stand.status())), ("answers", Value::Object(place.answers))]);
        std::fs::write(folder.join("made.json"), made.canonical()).map_err(|why| why.to_string())?;
        // Documents that no file holds do not stand in the way of the close: the entries start without them.
        stand.close().map_err(|Broken(code, why)| format!("the close of the context's solve: {code}, {why}"))?;
        Ok(())
    }

    /// Opens a copy of the solve of `context` and does what has to be done anew at each opening.
    fn open(&mut self, context: &str) -> Result<(Stand, Place), String> {
        let of = self.samples.context(context);
        let from = find(&of, "from").and_then(Value::as_str).unwrap_or(context);
        self.count += 1;
        let folder = self.copies.join(self.count.to_string());
        let from = self.templates.join(from);
        copy(&from, &folder).map_err(|why| format!("the copy of the context's solve: {why}"))?;
        let made = file(&folder.join("made.json"));
        let mut place = Place { folder, from, template: at(&made, "answers"), answers: Default::default() };
        let stand = self.stand();
        stand.resume(&place.solve()).map_err(|Broken(code, why)| format!("the solve does not open: {code}, {why}"))?;
        let stands = lasting(&stand.status());
        if stands != at(&made, "status") {
            return Err(format!("the opened copy is not the solve that was made: {}", stands.canonical()));
        }
        stand
            .open_folder(&place.docs())
            .map_err(|Broken(code, why)| format!("the documents' folder: {code}, {why}"))?;
        place.steps(&stand, &self.samples.steps(&at(&of, "standing")))?;
        Ok((stand, place))
    }

    /// Closes the entry's solve and throws its copy away; a handle that does not close cleanly is not used again.
    fn leave(&mut self, stand: Stand, place: Place) {
        if stand.close().is_ok() {
            self.stand = Some(stand);
        }
        let _ = std::fs::remove_dir_all(&place.folder);
    }

    fn command(&mut self, entry: &Value) -> Result<Verdict, String> {
        let (row, context) = (word(entry, "command"), word(entry, "context"));
        if let Some(who) = self.samples.carried(&row) {
            return Err(who);
        }
        let sample = self.samples.of(&row, &context)?;
        let (stand, mut place) = self.open(&context)?;
        let played = (|| {
            place.steps(&stand, &sample.prepare).map_err(|why| format!("its start could not be made: {why}"))?;
            let args = place.live(&stand, &sample.args)?;
            Ok(self.send(&stand, &row, &args).judge(entry))
        })();
        self.leave(stand, place);
        played
    }

    pub fn look(stand: &Stand) -> Look {
        let documents = stand.documents().unwrap_or(Value::Null);
        let lasting_documents = ["documents", "recordings", "folders"].map(|name| (name, at(&documents, name)));
        Look {
            status: lasting(&stand.status()),
            preview: stand.preview_state(),
            documents: json::object(lasting_documents),
        }
    }

    /// Sends the row and waits for its end.
    fn send(&self, stand: &Stand, row: &str, args: &Value) -> Sent {
        let palette = stand.palette().unwrap_or(Value::Null);
        let listed = find(&palette, "entries").and_then(Value::as_array).unwrap_or_default();
        let unavailable = listed.iter().find(|entry| word(entry, "row") == row).map(|entry| at(entry, "unavailable"));
        let before = Worker::look(stand);
        let after = stand.latest();
        let (answer, broken) = match stand.send(row, args) {
            Ok((answer, _)) => (answer, None),
            Err(Broken(code, words)) => (Value::Null, Some((code, words))),
        };
        let command = word(&answer, "command");
        if !command.is_empty() {
            stand.ended(&command, after, END);
        }
        stand.settle();
        let mine = |receipt: &Value| {
            word(receipt, "row") == row && (command.is_empty() || word(receipt, "command") == command)
        };
        let receipts: Vec<Value> = stand.receipts(after).into_iter().filter(mine).collect();
        let result = receipts.last().map(|receipt| word(receipt, "result/type")).unwrap_or_default();
        Sent {
            unavailable: unavailable.unwrap_or(Value::Null),
            answer,
            broken,
            receipts,
            result,
            before,
            after: Worker::look(stand),
        }
    }
}
