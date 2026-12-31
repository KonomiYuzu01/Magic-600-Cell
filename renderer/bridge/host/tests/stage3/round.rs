//! The whole round: the contexts' solves, the parts beside each other, and one line for each entry.
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};

use crate::judge::{Verdict, MADE, NOT_AS_STATED, NOT_PLAYED, RESULTS};
use crate::stand::{checkout, find, path, text, word};

/// The variable that names a worker's job; without it the test `worker` does nothing.
pub const JOB: &str = "C600_STAGE3_JOB";

fn given(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// The commands that prove the lane, one of each kind: an undo, a workspace edit, a row that the window carries, a row whose
/// outcome is not stated, and a refused one. A debug build plays only them.
const FIVE: &str =
    "standard/session.undo=,standard/macro.save=,standard/view.global=,standard/operation.preview.cancel=,\
                    standard/operation.execute=";

/// What the caller may set, each by a variable; the player's own test sets them all.
pub struct Asked {
    pub catalogue: PathBuf,
    pub samples: PathBuf,
    /// The folder of the round, which gets `results.jsonl`.
    pub round: PathBuf,
    /// The entries to play: ids that end in `=`, or beginnings of ids.
    pub entries: Vec<String>,
    pub parts: usize,
    /// How long one entry may take.
    pub limit: Duration,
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
            round: checkout().join("work/stage3").join(round),
            entries: given("C600_STAGE3_ENTRIES").as_deref().unwrap_or(FIVE).split(',').map(str::to_owned).collect(),
            parts: number("C600_STAGE3_PARTS").unwrap_or(parts).max(1),
            limit: Duration::from_secs(number("C600_STAGE3_LIMIT").unwrap_or(60) as u64),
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
                // A worker that ends before its first entry is no fault of the entry's; it would end so again.
                let Some(entry) = part.playing.take().map(|(entry, _)| entry).or_else(|| part.left.pop_front()) else {
                    continue;
                };
                done.insert(word(&entry, "id"), Verdict { result: NOT_AS_STATED, reason: why });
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

    /// Plays the round, writes its lines and says how it went. The answer is what turns the run red.
    pub fn run(mut self) -> Vec<String> {
        let read = |file: &Path| {
            let bytes = std::fs::read(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
            json::parse(&bytes).unwrap_or_else(|why| panic!("{}: {why:?}", file.display()))
        };
        let (catalogue, samples) = (read(&self.asked.catalogue), read(&self.asked.samples));
        let listed = |part: &str| find(&catalogue, part).and_then(Value::as_array).unwrap_or_default().to_vec();
        let mut entries = listed("command_scenarios");
        let wanted = |id: &str| {
            let fits =
                |asked: &String| asked.strip_suffix('=').map_or(id.starts_with(asked.as_str()), |asked| asked == id);
            self.asked.entries.iter().any(fits)
        };
        entries.retain(|entry| wanted(&word(entry, "id")));
        assert!(!entries.is_empty(), "no entry has such an id");
        let context = |entry: &Value| word(entry, "context");
        let made_by = |context: &str| {
            let from = word(&samples, &format!("contexts/{context}/from"));
            if from.is_empty() {
                context.to_owned()
            } else {
                from
            }
        };
        let mut contexts: Vec<String> = Vec::new();
        for entry in &entries {
            let from = made_by(&context(entry));
            if !contexts.contains(&from) && find(&samples, &format!("contexts/{from}/steps")).is_some() {
                contexts.push(from);
            }
        }
        let start = Instant::now();
        let failed = self.templates(&contexts);
        for (context, why) in &failed {
            println!("the solve of `{context}` could not be made: {why}");
        }
        println!("{} contexts made in {:.1} s", contexts.len(), start.elapsed().as_secs_f32());
        let (lost, playable): (Vec<Value>, Vec<Value>) =
            entries.iter().cloned().partition(|entry| failed.contains_key(&made_by(&context(entry))));
        let parts = self.asked.parts;
        let mut done = if playable.is_empty() { BTreeMap::new() } else { self.play(playable, parts) };
        for entry in &lost {
            let why = &failed[&made_by(&context(entry))];
            done.insert(word(entry, "id"), Verdict::not_played(format!("its context could not be made: {why}")));
        }
        println!("{} entries played in {:.1} s in {parts} parts", entries.len(), start.elapsed().as_secs_f32());
        self.write(&entries, &done);
        let mut wrong = self.report(&entries, &done);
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

    fn report(&self, entries: &[Value], done: &BTreeMap<String, Verdict>) -> Vec<String> {
        let mut counts: BTreeMap<(String, &str), usize> = BTreeMap::new();
        let mut unplayed: BTreeMap<&str, usize> = BTreeMap::new();
        let mut wrong = Vec::new();
        for entry in entries {
            let id = word(entry, "id");
            let verdict = &done[&id];
            *counts.entry((word(entry, "context"), verdict.result)).or_default() += 1;
            if verdict.result == NOT_PLAYED {
                *unplayed.entry(&verdict.reason).or_default() += 1;
            }
            if verdict.result == NOT_AS_STATED {
                wrong.push(format!("{id}: {}", verdict.reason));
            }
        }
        for ((context, result), count) in &counts {
            println!("{context}: {count} {result}");
        }
        for (reason, count) in &unplayed {
            println!("not played {count}: {reason}");
        }
        wrong
    }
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
