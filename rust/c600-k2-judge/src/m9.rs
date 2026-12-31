//! The research task M9: the named archive in a research session, a scored run of claim R01, its report, its reproduction,
//! and the way back to an unchanged solve. The rows of the stream say what was done and shown. What a run was stands in the
//! objects of the research session, which are named by their digests. Where both speak they have to agree.
use super::m1::Outcome;
use super::unit::{is, known, list, nat, read_capped, string};
use super::*;

const IMPORT: &str = "research.archive.import";
const RUN: &str = "research.check.run";
const REPORT: &str = "research.check.report";
const REPRODUCE: &str = "research.run.reproduce";
/// What the program stores of itself in a solve: the arrangement of its window and the running time.
pub(super) const OWN: [&str; 3] = ["work.layout.set", "session.timer.start", "session.timer.stop"];
const OBJECT_BYTES: u64 = 64 << 20;

/// A played unit whose sources were checked against each other.
pub(crate) struct Played<'a> {
    pub report: &'a Value,
    pub rows: &'a [Value],
    pub choices: &'a [Value],
    pub start: &'a Value,
    pub prepared: u64,
    /// The digest of the solve's first frame.
    pub genesis: &'a str,
    /// What `handoff.py` read of the solver's last words.
    pub statement: &'a Value,
    /// The folders of the research sessions.
    pub research: &'a [&'a Path],
}

/// One answer for each sentence of `passed`: exit 2 fails it, and exit 4 leaves it unproven.
pub(crate) type Lines = [Result<()>; 5];

/// The files that the brief names, by their digests.
struct Named {
    manifest: String,
    /// The claim files with their names, without folder and ending.
    files: Vec<(String, String)>,
    claim: String,
}

/// A research job that completed.
struct Job<'a> {
    begin: &'a Value,
    end: &'a Value,
    files: Vec<&'a Value>,
}

/// What the object of a run says: its captured files by name, the place of claim R01 among its checks, and that check's verdict.
struct Ran {
    captured: Vec<(String, String)>,
    check: u64,
    verdict: String,
}

struct Run<'a> {
    job: Job<'a>,
    ran: Result<Ran>,
}

/// `Err` stands for sources that contradict each other or that nobody can read, which leaves no sentence to answer.
pub(crate) fn judge(played: &Played) -> Result<Lines> {
    let named = named(played.start)?;
    let mut best: Option<([Result<()>; 3], Result<String>)> = None;
    for job in jobs(played.rows, RUN) {
        let Some(run) = played.run(job, &named)? else { continue };
        let lines = [played.bound(&run, &named), played.reported(&run)?, played.reproduced(&run)?];
        if best.as_ref().is_none_or(|(before, _)| score(before) <= score(&lines)) { best = Some((lines, run.ran.map(|ran| ran.verdict))); }
    }
    let opened = played.rows.iter().any(|r| is(r, "ropen"));
    let none = || bad(if opened { "no run of claim R01 was finished" } else { "no research session was opened" });
    let ([first, second, third], verdict) = best.unwrap_or_else(|| ([Err(none()), Err(none()), Err(none())], Err(none())));
    Ok([first, second, third, played.returned(), stated(played.statement, verdict)])
}

pub(crate) fn outcome(lines: &Lines) -> (Outcome, Vec<Outcome>) {
    let each: Vec<Outcome> = lines.iter().map(|line| match line {
        Ok(()) => Outcome::Passed,
        Err(f) if f.exit == 2 => Outcome::Failed,
        Err(_) => Outcome::Unprovable,
    }).collect();
    let whole = [Outcome::Failed, Outcome::Unprovable].into_iter().find(|o| each.contains(o)).unwrap_or(Outcome::Passed);
    (whole, each)
}

/// How far a run came: its sentences that hold, and then those that nothing contradicts.
fn score(lines: &[Result<()>; 3]) -> (usize, usize) {
    let count = |test: &dyn Fn(&Result<()>) -> bool| lines.iter().filter(|line| test(line)).count();
    (count(&|line| line.is_ok()), count(&|line| line.as_ref().is_err_and(|f| f.exit != 2)))
}

fn again(f: &Failure) -> Failure {
    Failure { exit: f.exit, detail: f.detail.clone() }
}

fn stem(name: &str) -> String {
    Path::new(name).file_stem().map_or(String::new(), |stem| stem.to_string_lossy().into_owned())
}

fn named(start: &Value) -> Result<Named> {
    let documents = list(start, "documents")?;
    let sha = |name: &str| {
        let found = documents.iter().find(|d| d.get("name") == Some(&text(name)));
        string(found.ok_or_else(|| missing("a file of the brief that the start facts do not list"))?, "sha256").map(str::to_owned)
    };
    let names = unit::field(start, "named")?;
    let mut files = Vec::new();
    for name in string(names, "the claim files")?.split(" and ") {
        files.push((stem(name), sha(name)?));
    }
    let claim = files.iter().find(|(stem, _)| stem == "R01").ok_or_else(|| missing("no file of claim R01 in the brief"))?.1.clone();
    Ok(Named { manifest: sha(string(names, "the archive manifest")?)?, files, claim })
}

fn same(a: &Value, b: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| a.get(k) == b.get(k))
}

/// The place of a row in the stream.
fn place(r: &Value) -> (Option<i64>, Option<i64>) {
    let of = |k: &str| r.get(k).and_then(Value::as_i64);
    (of("launch"), of("seq"))
}

/// The jobs of this row that completed, in the order in which they began.
fn jobs<'a>(rows: &'a [Value], name: &str) -> impl Iterator<Item = Job<'a>> {
    let row = text(&sha256_hex(name.as_bytes()));
    rows.iter().filter(move |r| is(r, "rbegin") && r.get("row") == Some(&row)).filter_map(|begin| {
        let own = |kind: &'static str| rows.iter().filter(move |r| is(r, kind) && same(r, begin, &["launch", "id"]));
        let end = own("rend").find(|r| r.get("fate") == Some(&text("completed")))?;
        Some(Job { begin, end, files: own("rfile").collect() })
    })
}

impl Job<'_> {
    fn holds(&self, digest: &str) -> bool {
        self.files.iter().any(|f| f.get("state") == Some(&text(digest)))
    }
}

impl Played<'_> {
    /// The object that the action of this job left in its research session.
    fn object(&self, job: &Job) -> Result<Value> {
        for folder in self.research {
            let mut journal = BufReader::new(File::open(folder.join("journal"))?);
            while let Some(frame) = input::frame(&mut journal)? {
                let Some(tx) = frame.value.get("transaction") else { continue };
                if Some(&evidence::command(tx)?) != job.begin.get("command") { continue }
                let write = history::writes(tx).next().ok_or_else(|| missing("a research action without a record"))?;
                let sha = string(unit::field(write, "value")?, "object")?;
                known(digest(sha), "a research record without its object")?;
                let bytes = read_capped(&folder.join("objects").join(sha), OBJECT_BYTES, "object of a research action")?;
                ensure(sha256_hex(&bytes) == sha, "a research object is damaged")?;
                let object = json::parse(&bytes).map_err(|_| bad("a research object does not read"))?;
                return unit::field(&object, "payload").cloned();
            }
        }
        Err(missing("a research action that no journal holds"))
    }

    /// The run of this job, if it checked claim R01, or if nothing says what it checked.
    fn run<'a>(&self, job: Job<'a>, named: &Named) -> Result<Option<Run<'a>>> {
        let ran = match self.object(&job).and_then(|payload| ran(&payload, &job, named)) {
            Ok(None) => return Ok(None),
            Ok(Some(ran)) => Ok(ran),
            Err(f) if f.exit == 2 => return Err(f),
            Err(_) if !job.files.is_empty() && !job.holds(&named.claim) => return Ok(None),
            Err(f) => Err(f),
        };
        Ok(Some(Run { job, ran }))
    }

    /// The first frame of the session that the opening of this row had, which the end of its `research.open` names. An earlier
    /// program gave zeros there.
    fn session(&self, of: &Value) -> Option<&str> {
        let open = jobs(self.rows, "research.open").find(|job| same(job.begin, of, &["launch", "opening"]))?;
        open.end.get("last")?.as_str().filter(|sha| sha.bytes().any(|digit| digit != b'0'))
    }

    /// Whether the session of `a` is that of `b`, if a row says so or there is only one.
    fn together(&self, a: &Value, b: &Value) -> Option<bool> {
        if self.research.len() == 1 || same(a, b, &["launch", "opening"]) { return Some(true) }
        Some(self.session(a)? == self.session(b)?)
    }

    fn bound(&self, run: &Run, named: &Named) -> Result<()> {
        let before = |job: &Job| place(job.end) < place(run.job.begin);
        let (mut here, mut elsewhere) = (Vec::new(), false);
        for job in jobs(self.rows, IMPORT).filter(before) {
            match self.together(job.begin, run.job.begin) { Some(true) => here.push(job), Some(false) => {} None => elsewhere = true }
        }
        let manifest = |job: &Job| job.files.iter().any(|f| f.get("order") == Some(&int(0)) && f.get("state") == Some(&text(&named.manifest)));
        let all = here.iter().any(manifest) && named.files.iter().all(|(_, sha)| here.iter().any(|job| job.holds(sha)));
        if !all {
            let told = |job: &Job| nat(job.end, "actions").is_ok_and(|count| count == job.files.len() as u64);
            known(here.iter().all(told), "an import whose files do not all have their row")?;
            known(!elsewhere, "nothing says whether another opening was of the same research session")?;
            return Err(bad("the manifest and the claim files of the brief were not all imported before the run"));
        }
        let ran = run.ran.as_ref().map_err(again)?;
        known(ran.captured.iter().all(|(_, sha)| run.job.holds(sha)), "a file of the run that has no row")?;
        for (stem, sha) in &named.files {
            let input = format!("check[{}]/input/{stem}", ran.check);
            let other = ran.captured.iter().any(|(name, captured)| *name == input && captured != sha);
            ensure(!other, "the run took another file than the one that the brief names")?;
        }
        Ok(())
    }

    fn reported(&self, run: &Run) -> Result<Result<()>> {
        let own = |job: &Job| job.end.get("last") == run.job.end.get("last") && place(run.job.end) < place(job.begin);
        let reports: Vec<_> = jobs(self.rows, REPORT).filter(own).collect();
        if reports.is_empty() { return Ok(Err(bad("no report of the run was opened"))) }
        let ran = match &run.ran { Ok(ran) => ran, Err(f) => return Ok(Err(again(f))) };
        if ran.verdict != "pass" { return Ok(Err(bad("the run of claim R01 did not end with the verdict pass"))) }
        let shown = |job: &Job| self.rows.iter().any(|r| is(r, "rread") && same(r, job.begin, &["launch", "id"])
            && r.get("look") == Some(&int(0)) && r.get("last") == job.end.get("last"));
        for job in reports.iter().filter(|job| job.end.get("actions") == Some(&int(ran.check))) {
            ensure(nat(job.end, "order")? == code(&ran.verdict), "the report's row has another verdict than the run")?;
            if shown(job) { return Ok(Ok(())) }
        }
        Ok(Err(missing("no row says that the window showed the report of the run")))
    }

    fn reproduced(&self, run: &Run) -> Result<Result<()>> {
        let own = |job: &Job| job.end.get("last") == run.job.end.get("last") && place(run.job.end) < place(job.begin);
        let mut found = bad("the run was not reproduced");
        for job in jobs(self.rows, REPRODUCE).filter(own) {
            let payload = match self.object(&job) {
                Ok(payload) => payload,
                Err(f) if f.exit == 2 => return Err(f),
                Err(f) => { found = f; continue }
            };
            let same = string(unit::field(&payload, "answer")?, "kind")? == "same";
            ensure(payload.get("run") == job.end.get("last") && same == (nat(job.end, "order")? == 1),
                "the row of a reproduction says another thing than its object")?;
            if same { return Ok(Ok(())) }
            if found.exit == 2 { found = bad("the reproduction did not give the same answer"); }
        }
        Ok(Err(found))
    }

    fn returned(&self) -> Result<()> {
        let opened = self.rows.iter().find(|r| is(r, "ropen")).ok_or_else(|| bad("no research session was opened, so nobody came back from one"))?;
        for e in list(self.report, "entries")?.iter().filter(|e| nat(e, "number").is_ok_and(|n| n > self.prepared)) {
            let row = string(e, "row")?;
            ensure(OWN.contains(&row) && e.get("before") == e.get("after"), &format!("action {} ({row}) changed the solve", nat(e, "number")?))?;
        }
        let last = self.choices.iter().rfind(|r| is(r, "decision")).ok_or_else(|| missing("no decision of the solver"))?;
        let last = nat(last, "at")?;
        let ends = |opening: &Value, kind: &str| self.rows.iter().find(|r| is(r, kind) && same(r, opening, &["launch", "opening"])).map(|r| nat(r, "at"));
        for session in self.rows.iter().filter(|r| is(r, "ropen")) {
            if ends(session, "rclose").ok_or_else(|| missing("a research session without its end"))?? < last { continue }
            // A session goes on while the window shows another layout, and the solver may leave it that way.
            let views = self.rows.iter().filter(|r| is(r, "view") && same(r, session, &["launch"]) && nat(r, "at").is_ok_and(|at| at <= last));
            let view = views.last().ok_or_else(|| missing("a research session was open to the end, and no row says which view the solver was in"))?;
            ensure(nat(view, "look")? == 0, "the window still showed the research session at the end")?;
        }
        let mut there = false;
        for opening in self.rows.iter().filter(|r| is(r, "opening") && r.get("genesis") == Some(&text(self.genesis))) {
            let closed = ends(opening, "closing").ok_or_else(|| missing("an opening of the solve without its end"))??;
            there |= nat(opening, "at")? <= last && last <= closed;
        }
        ensure(there, "the solve was not open at the end")?;
        known(!self.rows.iter().any(|r| is(r, "previews") && place(opened) < place(r)),
            "a preview in the solve after the research session was opened, and no row says where its word came from")
    }
}

/// How the rows write a verdict (`evidence_summary`, `research.rs`).
fn code(verdict: &str) -> u64 {
    ["pass", "fail", "not_applicable"].iter().position(|name| *name == verdict).map_or(0, |at| at as u64 + 1)
}

/// What the object of a run says of claim R01, or `None` for a run of other claims.
fn ran(payload: &Value, job: &Job, named: &Named) -> Result<Option<Ran>> {
    let read = |bytes: &str| json::parse(bytes.as_bytes()).map_err(|_| bad("a part of a run does not read"));
    let record = string(payload, "record")?;
    ensure(string(job.end, "last")? == sha256_hex(record.as_bytes()), "the row of a run names another one than its object")?;
    let whole = read(record)?;
    let mut parameters = &whole;
    for k in ["payload", "key", "parameters"] { parameters = unit::field(parameters, k)?; }
    let mut captured = Vec::new();
    for file in list(parameters, "captured")? {
        captured.push((string(file, "name")?.to_owned(), string(unit::field(file, "bytes")?, "sha256")?.to_owned()));
    }
    let rows = job.files.iter().filter_map(|f| f.get("state")?.as_str());
    ensure(rows.clone().all(|sha| captured.iter().any(|(_, own)| own == sha)), "a run has a row for a file that it did not take")?;
    let reports = list(payload, "reports")?;
    for (check, report) in (0..).zip(reports) {
        let certificate = format!("check[{check}]/certificate");
        if !captured.iter().any(|(name, sha)| *name == certificate && *sha == named.claim) { continue }
        let report = read(report.as_str().ok_or_else(|| missing("unreadable report of a run"))?)?;
        let verdict = string(unit::field(&report, "verdict")?, "kind")?.to_owned();
        ensure(string(&report, "certificate")? == named.claim, "a report of another certificate than its run")?;
        ensure(check != 0 || nat(job.end, "order")? == code(&verdict), "the row of a run has another verdict than its report")?;
        return Ok(Some(Ran { captured, check, verdict }));
    }
    let taken = captured.iter().any(|(_, sha)| *sha == named.claim);
    known(!taken, "a run that took claim R01 and has no report of it")?;
    Ok(None)
}

/// `verdict` is that of the run's report, also if nobody opened it. The table of what to look for (`handoff.py --table`) expects the
/// status `pass` under the name `verdict`.
fn stated(statement: &Value, verdict: Result<String>) -> Result<()> {
    let verdict = verdict?;
    let items = statement.as_array().map_or(&[][..], |items| items);
    let mut found = items.iter().filter(|item| item.get("item") == Some(&text("verdict")));
    let item = found.next().ok_or_else(|| missing("nobody read a verdict in the solver's last words"))?;
    known(found.next().is_none(), "the verdict in the solver's last words was read twice")?;
    let said = string(item, "verdict")?;
    match (said, verdict == "pass") {
        ("said", true) => Ok(()),
        ("said", false) | ("said otherwise", true) => Err(bad("the solver stated another verdict than the report")),
        ("not said", _) => Err(bad("the solver stated no verdict")),
        ("said otherwise", false) => Err(missing("the solver stated another verdict than pass, and nothing says which")),
        _ => Err(missing("the solver's last words are unclear about the verdict")),
    }
}
