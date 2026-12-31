//! The whole round: the contexts' solves, the parts beside each other, and one line for each entry.
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};

use crate::judge::{Verdict, MADE, NOT_AS_STATED, NOT_BUILT, NOT_PLAYED, NOT_SHOWN, RESULTS};
use crate::research::{is_research, RESEARCH};
use crate::stand::{at, checkout, find, path, text, word};

/// The variable that names a worker's job; without it the test `worker` does nothing.
pub const JOB: &str = "C600_STAGE3_JOB";

fn given(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The commands that prove the lane, one of each kind: an undo, a workspace edit, a row that the window carries, a row whose
/// outcome is not stated, and a refused one. A debug build plays only them.
const FIVE: &str = "standard/session.undo=,standard/macro.save=,standard/view.global=,\
                    standard/operation.preview.cancel=,standard/operation.execute=";

/// What the caller may set, each by a variable; the player's own test sets them all.
pub struct Asked {
    pub catalogue: PathBuf,
    pub samples: PathBuf,
    /// The entries that are known not to go as stated, by finding.
    pub findings: PathBuf,
    /// The folder of the round, which gets `results.jsonl`.
    pub round: PathBuf,
    /// The entries to play: ids that end in `=`, or beginnings of ids.
    pub entries: Vec<String>,
    pub parts: usize,
    /// How long one entry may take.
    pub limit: Duration,
    /// Whether every entry gets a new handle and a new copy of its solve.
    pub fresh: bool,
}

impl Asked {
    pub fn read() -> Asked {
        let file = |name: &str, usual: &str| given(name).map_or_else(|| checkout().join(usual), PathBuf::from);
        let number =
            |name: &str| given(name).map(|n| n.parse::<usize>().unwrap_or_else(|_| panic!("{name} is a number")));
        let parts = std::thread::available_parallelism().map_or(2, |n| n.get());
        let round = given("C600_STAGE3_ROUND").unwrap_or_else(|| "local".to_owned());
        assert!(round.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'), "a round has a plain name");
        Asked {
            catalogue: file("C600_STAGE3_CATALOGUE", "docs/progress/1.0/stage3-scenarios.json"),
            samples: file("C600_STAGE3_SAMPLES", "tools/stage3/sample_arguments.json"),
            findings: file("C600_STAGE3_FINDINGS", "tools/stage3/player_findings.json"),
            round: checkout().join("work/stage3").join(round),
            entries: given("C600_STAGE3_ENTRIES").as_deref().unwrap_or(FIVE).split(',').map(str::to_owned).collect(),
            parts: number("C600_STAGE3_PARTS").unwrap_or(parts).max(1),
            limit: Duration::from_secs(number("C600_STAGE3_LIMIT").unwrap_or(180) as u64),
            fresh: given("C600_STAGE3_FRESH").is_some(),
        }
    }
}

/// One worker process and what is known of it.
struct Part {
    child: Child,
    lines: PathBuf,
    /// How much of the lines was read.
    read: usize,
    left: VecDeque<Value>,
    playing: Option<(Value, Instant)>,
}

pub struct Round {
    asked: Asked,
    /// The solves of this round, which are thrown away at its end.
    ground: PathBuf,
    jobs: usize,
}

impl Drop for Round {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ground);
    }
}

impl Round {
    pub fn new(asked: Asked) -> Round {
        let ground = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("stage3-{}", std::process::id()));
        std::fs::create_dir_all(&ground).expect("a folder for the round's solves");
        Round { asked, ground, jobs: 0 }
    }

    fn start(&mut self, entries: VecDeque<Value>) -> Part {
        self.jobs += 1;
        let of = |name: &str| self.ground.join(format!("{name}-{}", self.jobs));
        let (job, lines, copies) = (of("job"), of("lines"), of("copies"));
        std::fs::create_dir_all(&copies).expect("a folder for the part");
        std::fs::write(&lines, "").expect("the part's lines");
        let all = json::object([
            ("samples", path(&self.asked.samples)),
            ("templates", path(&self.ground.join("templates"))),
            ("copies", path(&copies)),
            ("lines", path(&lines)),
            ("fresh", Value::Bool(self.asked.fresh)),
            ("entries", Value::Array(entries.iter().cloned().collect())),
        ]);
        std::fs::write(&job, all.canonical()).expect("the part's job");
        let said = std::fs::File::create(of("said")).expect("the part's output");
        let child = Command::new(std::env::current_exe().expect("this program"))
            .args(["worker", "--exact", "--nocapture", "--test-threads=1"])
            .env(JOB, &job)
            .stdout(Stdio::null())
            .stderr(said)
            .spawn()
            .expect("a worker");
        Part { child, lines, read: 0, left: entries, playing: None }
    }

    /// Plays `entries` in `parts` processes beside each other. A worker that stands still too long or ends early costs the
    /// entry that it played its line, and a new one takes the rest.
    fn play(&mut self, entries: Vec<Value>, parts: usize) -> BTreeMap<String, Verdict> {
        let mut shares = vec![VecDeque::new(); parts.min(entries.len())];
        let count = shares.len();
        for (n, entry) in entries.into_iter().enumerate() {
            shares[n % count].push_back(entry);
        }
        let mut done = BTreeMap::new();
        let mut running: Vec<Part> = shares.into_iter().map(|share| self.start(share)).collect();
        while !running.is_empty() {
            std::thread::sleep(Duration::from_millis(20));
            for mut part in std::mem::take(&mut running) {
                let ended = part.child.try_wait().expect("the worker's state");
                part.take(&mut done);
                let late = part.playing.as_ref().is_some_and(|(_, since)| since.elapsed() > self.asked.limit);
                if ended.is_none() && !late {
                    running.push(part);
                    continue;
                }
                let _ = part.child.kill();
                let _ = part.child.wait();
                part.take(&mut done);
                let why = match ended {
                    None => format!("HANG: no end after {} seconds", self.asked.limit.as_secs()),
                    Some(status) => format!("CRASH: the player's process ended with it ({status})"),
                };
                let entry = part.playing.take().map(|(entry, _)| entry);
                // A worker that ends by itself between two entries would end so again, so the next one gets the line; one
                // that came to an entry's end just before it was stopped goes on with the rest.
                let entry = entry.or_else(|| ended.and_then(|_| part.left.pop_front()));
                if let Some(entry) = entry {
                    done.insert(word(&entry, "id"), Verdict::broke(&entry, why));
                }
                if !part.left.is_empty() {
                    running.push(self.start(std::mem::take(&mut part.left)));
                }
            }
        }
        done
    }

    /// The contexts' solves, by the context: why one could not be made.
    fn templates(&mut self, contexts: &[String]) -> BTreeMap<String, String> {
        let entry = |context: &String| {
            json::object([
                ("id", text(&format!("template/{context}"))),
                ("template", text(context)),
                ("command", text("")),
            ])
        };
        let made = self.play(contexts.iter().map(entry).collect(), contexts.len().max(1));
        let failed = made.into_iter().filter(|(_, verdict)| verdict.result != MADE);
        failed.map(|(id, verdict)| (id["template/".len()..].to_owned(), verdict.reason)).collect()
    }

    /// The read checks with what the player needs of them. Two reads stand in the table once for each puzzle under one name,
    /// and so do their checks, in the table's order.
    fn reads(&self, catalogue: &Value, samples: &Value, listed: &[Value]) -> Vec<Value> {
        let table =
            json::parse(&std::fs::read(checkout().join("docs/progress/1.0/command-table.json")).expect("the table"));
        let table = table.expect("the command table");
        let rows = find(&table, "reads/rows").and_then(Value::as_array).unwrap_or_default();
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut entries = Vec::new();
        for entry in listed {
            let (id, read, check) = (word(entry, "id"), word(entry, "read"), word(entry, "check"));
            let before = seen.entry(id.clone()).or_default();
            let fits = |row: &&Value| {
                let puzzle = word(row, "puzzle");
                let other = match check.as_str() {
                    "needs-jumble-on" => "Full",
                    "needs-jumble-off" => "jumbling",
                    "argument" if row.get("argument") == Some(&Value::Null) => return false,
                    _ => "",
                };
                word(row, "id") == read && puzzle != other
            };
            let row = rows.iter().filter(fits).nth(*before).unwrap_or(&Value::Null);
            let puzzle = word(row, "puzzle");
            let twice = rows.iter().filter(|row| word(row, "id") == read).count() > 1;
            *before += 1;
            // A check that the other mode refuses the read is made in the other mode.
            let jumbled = (puzzle == "jumbling") != check.starts_with("needs-");
            let Value::Object(mut fields) = entry.clone() else { panic!("an entry is an object") };
            if twice && !check.starts_with("needs-") {
                fields.insert("id".to_owned(), text(&format!("{id}@{}", puzzle.to_lowercase())));
            }
            let codes = find(catalogue, &format!("read_checks/{check}/codes")).cloned();
            fields.insert("codes".to_owned(), codes.unwrap_or(Value::Array(Vec::new())));
            fields.insert("place".to_owned(), text(if jumbled { "jumble_on" } else { "standard" }));
            fields.insert("answer".to_owned(), text(&word(row, "answer")));
            let sample = find(samples, &format!("reads/{puzzle}/{read}")).cloned();
            fields.insert("sample".to_owned(), sample.unwrap_or(Value::Null));
            entries.push(Value::Object(fields));
        }
        entries
    }

    /// Plays the round, writes its lines and says how it went. The answer is what turns the run red.
    pub fn run(mut self) -> Vec<String> {
        let read = |file: &Path| {
            let bytes = std::fs::read(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
            json::parse(&bytes).unwrap_or_else(|why| panic!("{}: {why:?}", file.display()))
        };
        let (catalogue, samples) = (read(&self.asked.catalogue), read(&self.asked.samples));
        let listed = |part: &str| find(&catalogue, part).and_then(Value::as_array).unwrap_or_default().to_vec();
        let mut entries = listed("command_scenarios");
        // A row check gets the codes that its kind states and the context that the samples make it in.
        entries.extend(listed("row_scenarios").into_iter().map(|entry| {
            let (row, check) = (word(&entry, "command"), word(&entry, "check"));
            let codes = find(&catalogue, &format!("row_checks/{check}/codes")).cloned();
            let place = word(&samples, &format!("rows/{row}/checked_in"));
            let Value::Object(mut fields) = entry else { panic!("an entry is an object") };
            fields.insert("codes".to_owned(), codes.unwrap_or(Value::Array(Vec::new())));
            fields.insert("place".to_owned(), text(if place.is_empty() { "standard" } else { &place }));
            Value::Object(fields)
        }));
        entries.extend(self.reads(&catalogue, &samples, &listed("read_scenarios")));
        let wanted = |id: &str| {
            let fits =
                |asked: &String| asked.strip_suffix('=').map_or(id.starts_with(asked.as_str()), |asked| asked == id);
            self.asked.entries.iter().any(fits)
        };
        entries.retain(|entry| wanted(&word(entry, "id")));
        assert!(!entries.is_empty(), "no entry has such an id");
        let context = |entry: &Value| {
            let context = word(entry, "context");
            if context.is_empty() {
                word(entry, "place")
            } else {
                context
            }
        };
        let made_by = |context: &str| {
            let from = word(&samples, &format!("contexts/{context}/from"));
            if from.is_empty() {
                context.to_owned()
            } else {
                from
            }
        };
        let mut contexts: Vec<String> = Vec::new();
        // The checks of the command layer are made on the standard solve, whatever the row's own context is, and its palette
        // says which rows are not in this build.
        let checked = entries.iter().any(|entry| entry.get("command").is_some() || entry.get("check").is_some());
        for from in entries.iter().map(|entry| made_by(&context(entry))).chain(checked.then(|| "standard".to_owned())) {
            if !contexts.contains(&from) && find(&samples, &format!("contexts/{from}/steps")).is_some() {
                contexts.push(from);
            }
        }
        if entries.iter().any(|entry| is_research(&word(entry, "command"))) {
            contexts.push(RESEARCH.to_owned());
        }
        let start = Instant::now();
        let failed = self.templates(&contexts);
        for (context, why) in &failed {
            println!("the solve of `{context}` could not be made: {why}");
        }
        println!("{} contexts made in {:.1} s", contexts.len(), start.elapsed().as_secs_f32());
        let lacking = |entry: &Value| {
            let research = if is_research(&word(entry, "command")) { failed.get(RESEARCH) } else { None };
            failed.get(&made_by(&context(entry))).or(research)
        };
        let (lost, playable): (Vec<Value>, Vec<Value>) =
            entries.iter().cloned().partition(|entry| lacking(entry).is_some());
        let parts = self.asked.parts;
        let mut done = if playable.is_empty() { BTreeMap::new() } else { self.play(playable, parts) };
        for entry in &lost {
            let why = lacking(entry).expect("a failed context");
            done.insert(word(entry, "id"), Verdict::not_played(format!("its context could not be made: {why}")));
        }
        println!("{} entries played in {:.1} s in {parts} parts", entries.len(), start.elapsed().as_secs_f32());
        self.write(&entries, &done);
        let findings = read(&self.asked.findings);
        let mut wrong = self.report(&entries, &done, &known(&findings, "findings"), &known(&findings, "left_out"));
        if self.asked.entries.iter().any(String::is_empty) {
            left_over(&catalogue, &entries, &done);
        }
        // A round that could not make its contexts played nothing, which must not look like a good one.
        wrong.extend(failed.iter().map(|(context, why)| format!("the solve of `{context}` could not be made: {why}")));
        wrong
    }

    fn write(&self, entries: &[Value], done: &BTreeMap<String, Verdict>) {
        let build = build();
        let mut lines = String::new();
        for entry in entries {
            let id = word(entry, "id");
            let verdict = done.get(&id).unwrap_or_else(|| panic!("`{id}` has no line"));
            let line = json::object([
                ("id", text(&id)),
                ("lane", text("A")),
                ("build", text(&build)),
                ("result", text(verdict.result)),
                ("reason", text(&verdict.reason)),
            ]);
            lines.push_str(&line.canonical());
            lines.push('\n');
        }
        std::fs::create_dir_all(&self.asked.round).expect("the round's folder");
        std::fs::write(self.asked.round.join("results.jsonl"), lines).expect("the round's lines");
    }

    /// Prints the counts. The answer is what is not known: an entry that does not go as stated and is in no finding, or goes
    /// wrong otherwise than its finding says, and a finding's entry that goes as stated now. In the same way an entry that is
    /// not played needs its reason: the host says that the row is not in this build, or `left_out` has the entry.
    fn report(
        &self,
        entries: &[Value],
        done: &BTreeMap<String, Verdict>,
        known: &BTreeMap<String, (String, String)>,
        left_out: &BTreeMap<String, (String, String)>,
    ) -> Vec<String> {
        let mut found: BTreeMap<&str, usize> = BTreeMap::new();
        let mut counts: BTreeMap<(String, &str), usize> = BTreeMap::new();
        let mut unplayed: BTreeMap<&str, usize> = BTreeMap::new();
        let mut unseen = Vec::new();
        let mut wrong = Vec::new();
        for entry in entries {
            let id = word(entry, "id");
            let verdict = &done[&id];
            let check = word(entry, "check");
            let part = if check.is_empty() { word(entry, "context") } else { format!("#{check}") };
            *counts.entry((part, verdict.result)).or_default() += 1;
            if verdict.result == NOT_SHOWN {
                unseen.push(format!("{id}: {}", verdict.reason));
            }
            if verdict.result == NOT_PLAYED {
                *unplayed.entry(&verdict.reason).or_default() += 1;
            }
            match (left_out.get(&id), verdict.result == NOT_PLAYED) {
                (Some((_, shows)), true) if verdict.reason.contains(shows) => {}
                (None, true) if verdict.reason.contains(NOT_BUILT) => {}
                (_, true) => wrong.push(format!("{id}: not played, and nobody states why: {}", verdict.reason)),
                (Some((name, _)), false) => {
                    wrong.push(format!("{id}: {} now, so it leaves {name}: {}", verdict.result, verdict.reason));
                }
                (None, false) => {}
            }
            match (known.get(&id), verdict.result == NOT_AS_STATED) {
                (Some((finding, shows)), true) if verdict.reason.contains(shows) => {
                    *found.entry(finding).or_default() += 1;
                }
                (Some((finding, _)), true) => wrong.push(format!("{id}: not as {finding} has it: {}", verdict.reason)),
                (None, true) => wrong.push(format!("{id}: {}", verdict.reason)),
                (Some((finding, _)), false) => {
                    wrong.push(format!("{id}: {} now, so it leaves {finding}: {}", verdict.result, verdict.reason));
                }
                (None, false) => {}
            }
        }
        for ((part, result), count) in &counts {
            println!("{part}: {count} {result}");
        }
        for (reason, count) in &unplayed {
            println!("not played {count}: {reason}");
        }
        for line in &unseen {
            println!("not shown: {line}");
        }
        for (finding, count) in &found {
            println!("known {finding}: {count} not as stated");
        }
        wrong
    }
}

/// The finding of each entry that is known not to go as stated, and the words that its reason has; with `left_out`, the same
/// of the entries that are known not to be played. A finding lists its entries as rows by their context, or by their check
/// with a `#` before it.
fn known(findings: &Value, part: &str) -> BTreeMap<String, (String, String)> {
    let mut known = BTreeMap::new();
    for finding in find(findings, part).and_then(Value::as_array).unwrap_or_default() {
        let about = (word(finding, "id"), word(finding, "shows"));
        for (place, rows) in find(finding, "entries").and_then(Value::as_object).expect("a finding's entries") {
            for row in rows.as_array().expect("a list of rows").iter().filter_map(Value::as_str) {
                let id = if place.starts_with('#') { format!("{row}{place}") } else { format!("{place}/{row}") };
                let twice = known.insert(id.clone(), about.clone());
                assert!(twice.is_none(), "`{id}` is in two findings");
            }
        }
    }
    known
}

/// Prints the catalogue's items that no played entry speaks for: an entry speaks for the sources of its rule, its effect or
/// its check, and every played entry for those of the rule that always holds.
fn left_over(catalogue: &Value, entries: &[Value], done: &BTreeMap<String, Verdict>) {
    let mut named: BTreeMap<String, bool> = BTreeMap::new();
    for entry in entries {
        let played = done[&word(entry, "id")].looked();
        let check = word(entry, "check");
        let kind = if word(entry, "command").is_empty() { "read_checks" } else { "row_checks" };
        // A rule's name has a stroke in it, so it is no path.
        for (part, name) in [("rules", word(entry, "rule")), ("effects", word(entry, "effect")), (kind, check)] {
            let of = find(catalogue, part).and_then(|part| part.get(&name)).map(|one| at(one, "sources"));
            for source in of.iter().flat_map(|of| of.as_array().unwrap_or_default()).filter_map(Value::as_str) {
                *named.entry(source.to_owned()).or_default() |= played;
            }
        }
    }
    let any = done.values().any(Verdict::looked);
    for source in at(catalogue, "always/sources").as_array().unwrap_or_default().iter().filter_map(Value::as_str) {
        *named.entry(source.to_owned()).or_default() |= any;
    }
    let items = find(catalogue, "items").and_then(Value::as_array).unwrap_or_default();
    let ids = |wanted: Option<bool>| -> Vec<String> {
        let ids = items.iter().map(|item| word(item, "id"));
        ids.filter(|id| named.get(id).copied() == wanted).collect()
    };
    let (played, unplayed, unnamed) = (ids(Some(true)), ids(Some(false)), ids(None));
    println!("items: {} of {} have a played check", played.len(), items.len());
    println!("left over {}: every check not played or not shown: {}", unplayed.len(), unplayed.join(" "));
    println!("left over {}: no entry of the catalogue names them (build_scenarios.py --gaps)", unnamed.len());
}

/// What was played: the checkout's commit, marked when a file in it differs.
fn build() -> String {
    if let Some(build) = given("C600_STAGE3_BUILD") {
        return build;
    }
    let git =
        Command::new("git").arg("-C").arg(checkout()).args(["describe", "--always", "--dirty", "--abbrev=12"]).output();
    let said =
        git.ok().filter(|git| git.status.success()).map(|git| String::from_utf8_lossy(&git.stdout).trim().to_owned());
    said.unwrap_or_else(|| "unknown".to_owned())
}

impl Part {
    /// Reads the lines that the worker wrote since the last look.
    fn take(&mut self, done: &mut BTreeMap<String, Verdict>) {
        let bytes = std::fs::read(&self.lines).unwrap_or_default();
        let Some(end) = bytes.iter().rposition(|&b| b == b'\n').map(|at| at + 1).filter(|&end| end > self.read) else {
            return;
        };
        for line in bytes[self.read..end].split(|&b| b == b'\n').filter(|line| !line.is_empty()) {
            let line = json::parse(line).expect("a worker's line");
            if line.get("begin").is_some() {
                let entry = self.left.pop_front().expect("the worker plays its entries in their order");
                assert_eq!(line.get("begin"), entry.get("id"));
                self.playing = Some((entry, Instant::now()));
            } else {
                self.playing = None;
                let result = word(&line, "result");
                let result =
                    RESULTS.into_iter().find(|known| *known == result).expect("a result that the player knows");
                done.insert(word(&line, "end"), Verdict { result, reason: word(&line, "reason") });
            }
        }
        self.read = end;
    }
}
