//! The row checks: what the catalogue asks of a row beside its outcome in a context.
use std::path::Path;

use c600_command::code;
use c600_kernel::json::{self, Value};

use crate::judge::{Sent, Verdict, AS_STATED, NOT_BUILT};
use crate::play::Place;
use crate::research::is_research;
use crate::samples::Sample;
use crate::stand::{at, find, said, text, word, Stand};
use crate::worker::{Open, Worker, END};

/// A step of the player's own.
fn step(row: &str, args: Value) -> Value {
    json::object([("row", text(row)), ("args", args)])
}

/// An open place, as the samples write one.
fn open_place(name: &str) -> Value {
    json::object([("@", text(name))])
}

fn protect(orbits: impl Iterator<Item = i64>) -> Value {
    step("protection.orbit.set", json::object([("orbits", Value::Array(orbits.map(Value::Int).collect()))]))
}

fn with(args: &Value, name: &str, value: Option<Value>) -> Value {
    let Value::Object(mut fields) = args.clone() else { panic!("the arguments are an object") };
    match value {
        Some(value) => fields.insert(name.to_owned(), value),
        None => fields.remove(name),
    };
    Value::Object(fields)
}

/// `value` with the digests that name a model, a menu or a contract changed in their first digit; the names that it met.
fn another_model(value: &Value, met: &mut Vec<String>) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields.iter().map(|(name, one)| {
                let digest =
                    one.as_str().filter(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()));
                let changed = match digest {
                    Some(digest) if ["identity", "order", "set", "contract", "menu"].contains(&name.as_str()) => {
                        met.push(name.clone());
                        text(&format!("{}{}", if digest.starts_with('0') { '1' } else { '0' }, &digest[1..]))
                    }
                    _ => another_model(one, met),
                };
                (name.clone(), changed)
            });
            Value::Object(fields.collect())
        }
        Value::Array(list) => Value::Array(list.iter().map(|one| another_model(one, met)).collect()),
        other => other.clone(),
    }
}

/// Changes the first digit of the model that `file` names, and seals the file again where it has a seal, so that nothing but
/// the model is wrong with it.
fn remodel(file: &Path) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
    let mut record = json::parse(&bytes).map_err(|why| format!("the file is no JSON: {why:?}"))?;
    let named = word(&record, "identity/model_id");
    if named.is_empty() {
        return Err("the file does not name its model".to_owned());
    }
    let other = format!("{}{}", if named.starts_with('0') { '1' } else { '0' }, &named[1..]);
    let sealed = at(&record, "payload/seal/sha256") != Value::Null;
    let Value::Object(fields) = &mut record else { return Err("the file is no record".to_owned()) };
    if let Some(Value::Object(identity)) = fields.get_mut("identity") {
        identity.insert("model_id".to_owned(), text(&other));
    }
    if let Some(Value::Object(payload)) = fields.get_mut("payload").filter(|_| sealed) {
        payload.remove("seal");
    }
    let seal = c600_digest::sha256_hex(format!("{}\n", record.canonical()).as_bytes());
    if let Value::Object(fields) = &mut record {
        if let Some(Value::Object(payload)) = fields.get_mut("payload").filter(|_| sealed) {
            payload.insert("seal".to_owned(), json::object([("role", text("content")), ("sha256", text(&seal))]));
        }
    }
    std::fs::write(file, format!("{}\n", record.canonical())).map_err(|why| why.to_string())
}

/// What the solve holds beside its two histories: what an undo has to bring back.
fn contents(stand: &Stand) -> Value {
    let status = stand.status();
    let read = |request: &str| {
        let answer = stand.read(&json::parse(request.as_bytes()).expect("a request"));
        answer.map_or_else(|broken| text(&format!("{broken:?}")), |answer| at(&answer, "value"))
    };
    let (filters, hand) = (stand.filters(), read(r#"{"read": "layout.hand"}"#));
    json::object([
        ("protection", at(&status, "protection")),
        ("drafts", at(&status, "drafts")),
        ("library", read(r#"{"read": "macro.library", "limit": 50, "after": null, "at": null}"#)),
        ("phases", read(r#"{"read": "draft.phases"}"#)),
        ("roles", read(r#"{"read": "solve.roles"}"#)),
        ("filter", at(&filters, "applied/filter/predicate/digest")),
        ("filters", at(&filters, "saved")),
        ("draft of a filter", at(&filters, "draft/predicate/digest")),
        ("layer", at(&filters, "layer")),
        ("layout", at(&hand, &format!("steps/{}", at(&hand, "at").as_i64().unwrap_or(0) - 1))),
    ])
}

/// Whether the applied slot map is the one that the context was made with. Nothing that the host answers shows the map, but
/// `grip.rebind` takes the digest of the map that it replaces and is refused with any other.
fn slot_map_kept(stand: &Stand, place: &mut Place, probe: &[Value]) -> Result<bool, String> {
    match place.steps(stand, probe) {
        Ok(()) => Ok(true),
        Err(why) if why.contains("KN5:stale.revision_changed") => Ok(false),
        Err(why) => Err(format!("the slot map cannot be asked for: {why}")),
    }
}

/// The parts of two contents that differ, but for what is worked out beside the frame and comes when it comes.
fn differ(before: &Value, after: &Value) -> Vec<String> {
    fn plain(value: &Value) -> Value {
        match value {
            Value::Object(fields) => {
                let kept = |name: &str| {
                    !["effect", "pending", "saved", "at", "order", "revision", "job", "occupant"].contains(&name)
                };
                Value::Object(fields.iter().filter(|(n, _)| kept(n)).map(|(n, v)| (n.clone(), plain(v))).collect())
            }
            Value::Array(list) => Value::Array(list.iter().map(plain).collect()),
            other => other.clone(),
        }
    }
    let names = before.as_object().expect("contents").keys();
    names.filter(|name| plain(&at(before, name)) != plain(&at(after, name))).cloned().collect()
}

/// The histories as the status names them, each with the row that goes a step back in it.
const HISTORIES: [(&str, &str); 3] = [("mechanical", "session"), ("workspace", "layout"), ("desk", "desk")];

fn undo_targets(sent: &Sent) -> [(Value, Value); 3] {
    HISTORIES.map(|(history, _)| {
        let of = |status: &Value| at(status, &format!("{history}/undo/target"));
        (of(&sent.before.status), of(&sent.after.status))
    })
}

/// The line of a check that starts from a completed row, when the row does not complete: only a row that did what it does
/// shows what it leaves alone. A row that this build does not have is not played; any other end shows nothing.
pub fn unfinished(sent: &Sent) -> Option<Verdict> {
    if sent.completed() {
        None
    } else if sent.code() == NOT_BUILT {
        Some(Verdict::not_played(format!("the row is not in this build: {}", sent.told())))
    } else {
        Some(Verdict::not_shown(format!("the row does not come to its end here: {}", sent.told())))
    }
}

/// Whether the row was refused with one of `codes`, or with any typed code if there are none, and changed nothing.
fn refused(sent: &Sent, codes: &[&str], what: &str) -> Result<Verdict, String> {
    if sent.code() == NOT_BUILT {
        return Err(format!("the row is not in this build: {}", sent.told()));
    }
    let coded = if codes.is_empty() { !sent.code().is_empty() } else { codes.contains(&sent.code().as_str()) };
    let changed = sent.before.changed(&sent.after);
    let told = match &changed {
        Some(changed) => format!("{what}: {}; it changed {changed}", sent.told()),
        None => format!("{what}: {}", sent.told()),
    };
    Ok(Verdict::when(sent.terminal() == "refused" && coded && changed.is_none(), told))
}

impl Worker {
    pub fn check(&mut self, entry: &Value, row: &str, check: &str) -> Result<Verdict, String> {
        match check {
            "not-from-a-run" => return Ok(self.bench("standard").from_a_run(row)),
            "held-key-once" | "held-key-repeats" => {
                return self.bench("standard").held(row, check == "held-key-repeats");
            }
            "token-once" => {
                let args = self.samples.for_check(row, check)?.args;
                let draft = self.samples.draft(row);
                // The layer shows its own preview, so the standard solve serves the rows that need one.
                let context = self.samples.checked_in(row).replace("preview_open", "standard");
                let folder = self.templates.join(&context);
                return self.bench(&context).token_once(row, &args, draft, &folder);
            }
            "palette" => return self.palette(row),
            _ => {}
        }
        if let Some(who) = self.samples.carried(row, "") {
            return Err(who);
        }
        let context = self.samples.checked_in(row);
        let codes: Vec<&str> = find(entry, "codes")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let Sample { args, mut prepare, late } = self.samples.for_check(row, check)?;
        let mut context = context;
        if check == "protection" {
            // Every orbit is protected, so whatever the row moves is under protection. A start that needs a turn after or
            // before that says so itself.
            if !prepare.iter().any(|step| word(step, "row") == "protection.orbit.set") {
                prepare.insert(0, protect(0..c600_kernel::ORBITS as i64));
            }
            if row == "operation.execute" {
                context = "standard".to_owned();
                prepare.extend(self.samples.steps(&at(&self.samples.context("preview_open"), "standing")));
            }
        }
        let mut open = self.enter(&context, &prepare)?;
        if is_research(row) {
            let ready = self.enter_research(&mut open, &late);
            let played = ready.and_then(|()| self.checked(&mut open, row, check, &codes, &args));
            let closed = open.stand.close_research();
            self.exit(open, false);
            closed?;
            return played.map(|(verdict, _)| verdict);
        }
        let fresh = prepare.is_empty();
        let played = self.checked(&mut open, row, check, &codes, &args);
        let untouched = fresh && played.as_ref().map_or(true, |(_, untouched)| *untouched);
        self.exit(open, untouched);
        played.map(|(verdict, _)| verdict)
    }

    /// Makes one check on the open solve; beside the verdict, whether the solve is as it was.
    fn checked(
        &self,
        open: &mut Open,
        row: &str,
        check: &str,
        codes: &[&str],
        given: &Value,
    ) -> Result<(Verdict, bool), String> {
        let Open { stand, place, .. } = open;
        let does = |place: &mut Place, row: &str, args: Value| place.step(stand, &step(row, args));
        let args = place.live(stand, given)?;
        // Step lists of the samples that only the checks use.
        let list = |name: &str| self.samples.steps(&Value::Array(vec![text(name)]));
        match check {
            "form" => {
                let sent = Worker::send(stand, row, &with(&args, "no_such_argument", Some(Value::Int(1))));
                let untouched = sent.untouched();
                refused(&sent, codes, "with an argument that it does not have").map(|verdict| (verdict, untouched))
            }
            "confirm" => {
                let sent = Worker::send(stand, row, &with(&args, "confirm", None));
                let untouched = sent.untouched();
                refused(&sent, codes, "without `confirm`").map(|verdict| (verdict, untouched))
            }
            "model-match" => {
                let mut met = Vec::new();
                let args = another_model(&args, &mut met);
                if met.is_empty() {
                    // The row takes a file, which names its model itself.
                    let file = find(&args, "file").or_else(|| find(&args, "fixture")).and_then(Value::as_str);
                    let Some(file) = file.map(str::to_owned) else {
                        return Err("none of its arguments names a model, a menu or a contract".to_owned());
                    };
                    let path = place.folder.join(&file);
                    remodel(&path)?;
                    met.push("model in the file".to_owned());
                }
                met.dedup();
                let sent = Worker::send(stand, row, &args);
                let what = format!("with another {}", met.join(" and "));
                // A check of a file completes, and its result says that the file does not pass and why.
                let problems = find(&sent.value, "problems").and_then(Value::as_array).unwrap_or_default();
                if at(&sent.value, "passed") == Value::Bool(false) && !problems.is_empty() {
                    let found: Vec<String> = problems.iter().map(|problem| word(problem, "code")).collect();
                    let held = found.iter().any(|code| codes.contains(&code.as_str()));
                    return Ok((
                        Verdict::when(held, format!("{what}: the file does not pass: {}", found.join(", "))),
                        false,
                    ));
                }
                refused(&sent, codes, &what).map(|verdict| (verdict, false))
            }
            "protection" => {
                let sent = Worker::send(stand, row, &args);
                if sent.code() == NOT_BUILT {
                    return Err(format!("the row is not in this build: {}", sent.told()));
                }
                // The rule names the head and the state; a blocked word's own preview may stand and show what blocks it.
                let still = sent.before.status == sent.after.status;
                let held = still && sent.terminal() == "refused" && codes.contains(&sent.code().as_str());
                let left =
                    sent.before.changed(&sent.after).map(|what| format!("; it changed {what}")).unwrap_or_default();
                Ok((Verdict::when(held, format!("with what it moves protected: {}{left}", sent.told())), false))
            }
            "explore-pauses" => {
                does(place, "explore.set", json::object([("on", Value::Bool(true))]))?;
                let sent = Worker::send(stand, row, &args);
                refused(&sent, codes, "while exploring").map(|verdict| (verdict, false))
            }
            "hint" => {
                place.steps(stand, &list(if row.starts_with("layout.") { "another layout" } else { "a turn" }))?;
                let sent = Worker::send(stand, row, &args);
                refused(&sent, codes, "with the hint from before another action").map(|verdict| (verdict, false))
            }
            "fresh-preview" => {
                does(place, "protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(5)]))]))?;
                let first = refused(&Worker::send(stand, row, &args), codes, "after a change of protection")?;
                place.steps(stand, &list("another draft"))?;
                let second = refused(&Worker::send(stand, row, &args), codes, "after a change of the draft")?;
                let held = first.result == AS_STATED && second.result == AS_STATED;
                Ok((Verdict::when(held, format!("{}; {}", first.reason, second.reason)), false))
            }
            "fresh-filter-preview" => {
                place.steps(stand, &list("another layout"))?;
                let kept = Worker::send(stand, row, &args);
                if !kept.completed() {
                    let told = format!("after an edit that the filter does not read: {}", kept.told());
                    return Ok((Verdict::when(false, told), false));
                }
                place.steps(stand, &list("a counted filter"))?;
                let args = place.live(stand, given)?;
                place.steps(stand, &list("a turn"))?;
                let sent = Worker::send(stand, row, &args);
                refused(&sent, codes, "after a turn").map(|verdict| (verdict, false))
            }
            "file-check" => {
                let file = word(&args, "checked/file");
                let (folder, name) = file.rsplit_once('/').ok_or("the checked file has no folder")?;
                let twin = format!("{folder}/twin-{name}");
                let (from, to) = (place.folder.join(&file), place.folder.join(&twin));
                std::fs::copy(&from, to).map_err(|why| format!("{file}: {why}"))?;
                let unchecked = with(&at(&args, "checked"), "file", Some(text(&twin)));
                let sent = Worker::send(stand, row, &with(&args, "checked", Some(unchecked)));
                let first = refused(&sent, codes, "with a file that nobody checked")?;
                let mut bytes = std::fs::read(&from).map_err(|why| format!("{file}: {why}"))?;
                bytes.push(b'\n');
                std::fs::write(&from, bytes).map_err(|why| format!("{file}: {why}"))?;
                let second =
                    refused(&Worker::send(stand, row, &args), codes, "with bytes that changed after the check")?;
                let held = first.result == AS_STATED && second.result == AS_STATED;
                Ok((Verdict::when(held, format!("{}; {}", first.reason, second.reason)), false))
            }
            "undo-none" => {
                let sent = Worker::send(stand, row, &args);
                if let Some(other) = unfinished(&sent) {
                    return Ok((other, false));
                }
                let kept = undo_targets(&sent).iter().all(|(before, after)| before == after);
                let told = if kept { "every undo target is the same" } else { "an undo target moved" };
                Ok((Verdict::when(kept, format!("{told}; {}", sent.told())), false))
            }
            "slot-map-kept" => {
                let sent = Worker::send(stand, row, &args);
                if let Some(other) = unfinished(&sent) {
                    return Ok((other, false));
                }
                let kept = slot_map_kept(stand, place, &list("the slot map's probe"))?;
                let told = if kept { "the slot map is the same" } else { "the slot map is another one" };
                Ok((Verdict::when(kept, format!("{told}; {}", sent.told())), false))
            }
            "slot-map-new" => {
                let sent = Worker::send(stand, row, &args);
                if let Some(other) = unfinished(&sent) {
                    return Ok((other, false));
                }
                let probe = list("the slot map's probe");
                let stays = slot_map_kept(stand, place, &probe)?;
                let undo = json::object([("hint", open_place("status/desk/undo"))]);
                does(place, "desk.undo", undo)?;
                let back = slot_map_kept(stand, place, &probe)?;
                let told = match (stays, back) {
                    (false, true) => "the map is new, and one desk.undo brings the old one back",
                    (true, _) => "the old map still stands after it",
                    (false, false) => "one desk.undo does not bring the old map back",
                };
                Ok((Verdict::when(!stays && back, format!("{told}; {}", sent.told())), false))
            }
            "undo-journal" | "undo-workspace" | "undo-layout" => {
                Worker::undone(stand, place, row, check, &args).map(|verdict| (verdict, false))
            }
            "undo-new-session" => {
                let hint = at(&stand.status(), "mechanical/undo");
                let sent = Worker::send(stand, row, &args);
                if let Some(other) = unfinished(&sent) {
                    return Ok((other, false));
                }
                if row == "session.practice" {
                    // The copy has nothing to undo and so no hint; the one of the solve that it was made of has the form.
                    let undone = Worker::send(stand, "session.undo", &json::object([("hint", hint)]));
                    let superseded = [code::UNDO_SUPERSEDED];
                    return refused(&undone, &superseded, "session.undo in the new copy")
                        .map(|verdict| (verdict, false));
                }
                // It would leave the new solve, so it asks first and goes back only with a yes.
                let undo = json::object([("hint", at(&stand.status(), "mechanical/undo"))]);
                let asked = Worker::send(stand, "session.undo", &undo);
                let asks = refused(&asked, &[code::CONFIRMATION_REQUIRED], "session.undo without a yes")?;
                if asks.result != AS_STATED {
                    return Ok((asks, false));
                }
                let yes = [("hint", open_place("status/mechanical/undo")), ("confirm", Value::Bool(true))];
                let told = match does(place, "session.undo", json::object(yes)) {
                    Err(why) => format!("session.undo does not go back: {why}"),
                    Ok(()) if word(&stand.status(), "revision/digest") == sent.before.digest() => String::new(),
                    Ok(()) => "session.undo goes to another state than the one before".to_owned(),
                };
                let back = told.is_empty();
                let told = if back {
                    "session.undo asks first, and with a yes goes back to the solve before".to_owned()
                } else {
                    told
                };
                Ok((Verdict::when(back, told), false))
            }
            "key-set-check" => Err("the window reads the file of a key set itself".to_owned()),
            "job" => {
                let answered = stand.send(row, &args);
                let (answer, job) = answered.map_err(|broken| format!("the row does not start here: {broken:?}"))?;
                let started = word(&answer, "status/name");
                if started == "refused" {
                    return Err(format!("the row does not start here: {}", word(&answer, "status/error/code")));
                }
                if job == 0 {
                    return Ok((
                        Verdict::when(false, format!("it answers at once, `{started}`, and runs as no job")),
                        false,
                    ));
                }
                let stopped = if is_research(row) {
                    match stand.research_cancel(job) {
                        Ok(answer) => format!("its cancel answers {}", at(&answer, "cancelled").canonical()),
                        Err(broken) => format!("its cancel fails: {broken:?}"),
                    }
                } else {
                    match stand.send("job.stop", &json::object([("job", Value::Int(job as i64))])) {
                        Ok((answer, _)) => format!("job.stop is {}", word(&answer, "status/name")),
                        Err(broken) => format!("job.stop fails: {broken:?}"),
                    }
                };
                let receipt = stand.end_of(row, &answer, 0, END).ok_or("its job came to no end")?;
                let told = format!(
                    "it runs as a job; {stopped}; its end is {}: {}",
                    word(&receipt, "outcome"),
                    said(&receipt)
                );
                if word(&receipt, "outcome") == "cancelled" {
                    let clean =
                        word(&receipt, "code") == "KN7:cancelled.by_user" && word(&receipt, "result/digest").is_empty();
                    return Ok((Verdict::when(clean, told), false));
                }
                Ok((Verdict::not_shown(format!("{told}: it ended before a stop could reach it")), false))
            }
            other => Err(format!("the player does not know the check `{other}`")),
        }
    }

    /// Sends the row, looks at what it moved, takes it back and looks again.
    fn undone(stand: &Stand, place: &mut Place, row: &str, check: &str, args: &Value) -> Result<Verdict, String> {
        let before = contents(stand);
        let sent = Worker::send(stand, row, args);
        if let Some(other) = unfinished(&sent) {
            return Ok(other);
        }
        let after = contents(stand);
        let own = ["undo-journal", "undo-layout", "undo-workspace"].iter().position(|name| *name == check);
        let (history, rows) = HISTORIES[own.expect("a check of an undo")];
        let mut wrong = Vec::new();
        for ((name, _), (before, after)) in HISTORIES.iter().zip(undo_targets(&sent)) {
            if *name == history && before == after {
                wrong.push("it adds no step to its history".to_owned());
            }
            if *name != history && before != after {
                wrong.push(format!("it adds a step to the history `{name}` too"));
            }
        }
        let puzzle =
            |status: &Value| ["head", "state", "digest", "mode"].map(|part| word(status, &format!("revision/{part}")));
        if check != "undo-journal" && puzzle(&sent.before.status) != puzzle(&sent.after.status) {
            wrong.push("it moves the puzzle's head, revision or digest".to_owned());
        }
        if !wrong.is_empty() {
            return Ok(Verdict::when(false, format!("{}; {}", wrong.join("; "), sent.told())));
        }
        let mut go = |way: &str| {
            let row = format!("{rows}.{way}");
            let hint = json::object([("hint", open_place(&format!("status/{history}/{way}")))]);
            let args = if rows == "session" { with(&hint, "confirm", Some(Value::Bool(true))) } else { hint };
            place.step(stand, &step(&row, args)).map(|()| (row, stand.status(), contents(stand)))
        };
        let (row, back, held) = match go("undo") {
            Ok(done) => done,
            Err(why) => return Ok(Verdict::when(false, format!("it cannot be taken back: {why}"))),
        };
        let digest = |status: &Value| (word(status, "revision/digest"), word(status, "revision/mode"));
        if digest(&back) != digest(&sent.before.status) {
            wrong.push(format!("one {row} does not bring the state's digest back"));
        }
        let left = differ(&before, &held);
        if !left.is_empty() {
            wrong.push(format!("after one {row} there is another {}", left.join(", ")));
        }
        if check == "undo-journal" {
            match go("redo") {
                Ok((_, again, _)) if digest(&again) == digest(&sent.after.status) => {}
                Ok(_) => wrong.push("one session.redo does not bring the state's digest again".to_owned()),
                Err(why) => wrong.push(format!("it cannot be done again: {why}")),
            }
        }
        if !wrong.is_empty() {
            return Ok(Verdict::when(false, wrong.join("; ")));
        }
        let moved = differ(&before, &after);
        let state = digest(&sent.before.status) != digest(&sent.after.status);
        let moved = state.then(|| "the state".to_owned()).into_iter().chain(moved).collect::<Vec<_>>();
        if moved.is_empty() {
            let told = format!("one {row} goes a step back, but nothing that the player reads had changed");
            return Ok(Verdict::not_shown(told));
        }
        Ok(Verdict::when(true, format!("one {row} takes it back; it had changed {}", moved.join(", "))))
    }

    /// The host's own list for the palette and its search. What the window draws of it is the window's.
    fn palette(&mut self, row: &str) -> Result<Verdict, String> {
        let open = self.enter("standard", &[])?;
        let palette = open.stand.palette();
        self.exit(open, true);
        let palette = palette.map_err(|broken| format!("the palette: {broken:?}"))?;
        let listed = find(&palette, "entries").and_then(Value::as_array).unwrap_or_default();
        let Some(entry) = listed.iter().find(|entry| word(entry, "row") == row) else {
            return Ok(Verdict::when(false, "the host's palette does not list it".to_owned()));
        };
        let (label, code) = (word(entry, "label"), word(entry, "unavailable"));
        let told = match code.as_str() {
            "" => format!("listed and found as `{label}`, available"),
            code => format!("listed and found as `{label}`, unavailable: {code}"),
        };
        if let Err(why) = self.bench("standard").finds(row) {
            return Ok(Verdict::when(false, format!("{told}; {why}")));
        }
        // The host gives the typed reason as its code; the sentence is the window's.
        let typed = code.is_empty() || code.split_once(':').is_some_and(|(_, name)| name.contains('.'));
        Ok(Verdict::when(!label.is_empty() && typed, told))
    }
}
