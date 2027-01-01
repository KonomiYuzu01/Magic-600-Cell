//! Damage a fresh copy of one closed unit. No solver text, path, or child diagnostics on stdout.
#![forbid(unsafe_code)]
use c600_digest::{hex, sha256_hex, Sha256};
use c600_kernel::json::{self, object, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

mod cases;

type Result<T> = io::Result<T>;
type Files = BTreeMap<PathBuf, Vec<u8>>;
type Change = (PathBuf, Option<Vec<u8>>);
const USAGE: &str = "c600-k2-drill UNIT --start FILE --expect Passed|Failed|Unprovable --handoff FILE \
    [--world DIR] [--record DIR] [--other OTHER_RECORD_DIR] [--judge EXE] [--shard k/n] [--progress DIR]";
/// No answer was wrong, and some cases were not run or tell nothing.
const INCOMPLETE: u8 = 3;
fn invalid() -> io::Error {
    io::Error::other("invalid input")
}
fn parse(bytes: &[u8]) -> Result<Value> {
    json::parse(bytes).map_err(|_| invalid())
}
fn s<'a>(r: &'a Value, k: &str) -> Option<&'a str> {
    r.get(k)?.as_str()
}
fn is(r: &Value, k: &str) -> bool {
    s(r, "kind") == Some(k)
}
fn text(t: &str) -> Value {
    Value::String(t.into())
}
fn int(n: usize) -> Value {
    Value::Int(n as i64)
}

struct Args {
    unit: PathBuf,
    flags: BTreeMap<String, PathBuf>,
    shard: (usize, usize),
}
impl Args {
    fn read() -> Result<Self> {
        let mut args = std::env::args_os().skip(1);
        let unit = PathBuf::from(args.next().ok_or_else(invalid)?).canonicalize()?;
        let mut flags = BTreeMap::new();
        while let Some(k) = args.next() {
            let key = k.into_string().map_err(|_| invalid())?;
            if !["--start", "--expect", "--handoff", "--other", "--world", "--record", "--judge", "--shard", "--progress"]
                .contains(&key.as_str())
                || flags.insert(key, PathBuf::from(args.next().ok_or_else(invalid)?)).is_some()
            {
                return Err(invalid());
            }
        }
        let (a, b) =
            flags.get("--shard").map_or(Some("1/1"), |p| p.to_str()).and_then(|p| p.split_once('/')).ok_or_else(invalid)?;
        let (k, n) = (a.parse().map_err(|_| invalid())?, b.parse().map_err(|_| invalid())?);
        if k == 0 || k > n || !matches!(flags.get("--expect").and_then(|v| v.to_str()), Some("Passed" | "Failed" | "Unprovable")) {
            return Err(invalid());
        }
        Ok(Self { unit, flags, shard: (k, n) })
    }
    fn files(&self) -> Result<Files> {
        let mut files = Files::new();
        let config = self.unit.join("unit.json");
        let cfg = if config.exists() { parse(&fs::read(config)?)? } else { Value::Null };
        let world = self
            .flags
            .get("--world")
            .cloned()
            .or_else(|| s(&cfg, "world").map(PathBuf::from))
            .unwrap_or_else(|| self.unit.join("world"));
        let record = if let Some(r) = self.flags.get("--record") {
            r.clone()
        } else if let Some(base) = cfg.get("record").and_then(|r| s(r, "folder")) {
            let prefix = format!("{}.evidence-1-", s(&cfg, "unit").ok_or_else(invalid)?.replace('/', "."));
            let mut names = fs::read_dir(base)?
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix));
            let folder = names.next().ok_or_else(invalid)?.path();
            if names.next().is_some() {
                return Err(invalid());
            }
            folder
        } else {
            self.unit.join("record")
        };
        let start = self.flags.get("--start").ok_or_else(invalid)?;
        files.insert("start.json".into(), fs::read(start)?);
        let handoff = self.flags.get("--handoff").cloned().unwrap_or_else(|| self.unit.join("handoff.json"));
        files.insert("handoff.json".into(), fs::read(&handoff)?);
        // M6 and M10 may read the starting files beside the facts.
        let mut skip = vec![world.canonicalize()?, record.canonicalize()?, handoff.canonicalize()?, start.canonicalize()?];
        let initial = start.with_extension("");
        if initial.is_dir() {
            collect(&initial, Path::new("start"), &[], &mut files)?;
            skip.push(initial.canonicalize()?);
        }
        if let Some(folder) = self.flags.get("--progress") {
            let mut base = folder.as_path();
            while !base.exists() {
                base = base.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            }
            let at = base.canonicalize()?;
            let other = self.flags.get("--other").map(|p| p.canonicalize()).transpose()?;
            if at.starts_with(&self.unit) || skip.iter().chain(&other).any(|p| at.starts_with(p)) {
                return Err(invalid());
            }
        }
        collect(&world, Path::new("world"), &[], &mut files)?;
        collect(&record, Path::new("record"), &[], &mut files)?;
        collect(&self.unit, Path::new("unit"), &skip, &mut files)?;
        Ok(files)
    }
}

fn collect(src: &Path, dest: &Path, skip: &[PathBuf], files: &mut Files) -> Result<()> {
    if skip.iter().any(|p| p == src) {
        return Ok(());
    }
    let meta = src.symlink_metadata()?;
    if meta.is_symlink() {
        return Err(invalid()); // a junction of Windows is one too
    }
    if meta.is_file() {
        files.insert(dest.to_owned(), fs::read(src)?);
    } else if meta.is_dir() {
        for e in fs::read_dir(src)? {
            let e = e?;
            collect(&e.path(), &dest.join(e.file_name()), skip, files)?;
        }
    } else {
        return Err(invalid());
    }
    Ok(())
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Scratch {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("k2-drill-{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
    fn write(&self, path: &Path, bytes: Option<&[u8]>) -> Result<()> {
        let target = self.0.join(path);
        if let Some(bytes) = bytes {
            fs::create_dir_all(target.parent().ok_or_else(invalid)?)?;
            fs::write(target, bytes)
        } else {
            fs::remove_file(target)
        }
    }

    fn verdict(&self, exe: &Path) -> Result<Value> {
        let out = self.0.join("answer.json");
        if out.exists() {
            fs::remove_file(&out)?;
        }
        let mut child = Command::new(exe)
            .arg("unit")
            .arg(self.0.join("unit"))
            .arg("--world")
            .arg(self.0.join("world"))
            .arg("--record")
            .arg(self.0.join("record"))
            .arg("--start")
            .arg(self.0.join("start.json"))
            .arg("--handoff")
            .arg(self.0.join("handoff.json"))
            .arg("--out")
            .arg(&out)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() > Duration::from_secs(600) {
                let _ = child.kill();
                child.wait()?;
                return Err(io::Error::other("timeout"));
            }
            std::thread::sleep(Duration::from_millis(15));
        };
        let bytes = fs::read(&out)?;
        fs::remove_file(out)?;
        let verdict = parse(&bytes)?;
        let field = match (status.code(), s(&verdict, "verdict")) {
            (Some(0), Some("Passed")) => "reasons",
            (Some(2), Some("Failed")) => "reasons",
            (Some(4), Some("Unprovable")) => "missing",
            _ => return Err(invalid()),
        };
        let why = verdict.get(field).and_then(Value::as_array).ok_or_else(invalid)?;
        if !why.iter().any(|r| {
            r.as_str().is_some_and(|t| {
                t.split_whitespace().count() >= 2
                    && t.split_whitespace()
                        .any(|word| !matches!(word, "row" | "line") && word.chars().filter(char::is_ascii_alphabetic).count() >= 2)
            })
        }) {
            return Err(invalid());
        }
        Ok(verdict)
    }
}

#[derive(Debug, Clone, Copy)]
enum Expect {
    Same,
    Damaged,
    Missing,
    Failed,
    TaskOpen,
    Line(usize, &'static str),
}
/// What an answer says of its case. `Untold`: the untouched unit is open or failed already, and this answer does not show that the judge
/// saw the damage. That is no success, and no fault either.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Answer {
    Right,
    Wrong,
    Untold,
}
fn alike(a: &Value, b: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|key| a.get(key) == b.get(key))
}
const VERDICT: [&str; 6] = ["unit", "task", "end", "general", "verdict", "lines"];

impl Expect {
    fn answer(self, original: &Value, v: &Value) -> Answer {
        let admitted = self.admits(original, v);
        let same = alike(original, v, &VERDICT) && alike(original, v, &["reasons", "missing"]);
        let passed = s(original, "general") == Some("Passed");
        // The reading can end where the evidence of the untouched unit has its gap. A fault behind that gap is not reached.
        let unreached = matches!(self, Self::Failed) && s(original, "general") == Some("Unprovable") && s(v, "general") == Some("Unprovable");
        match self {
            Self::Same => (),
            _ if same && (admitted || !passed) || unreached => return Answer::Untold,
            _ => (),
        }
        if admitted { Answer::Right } else { Answer::Wrong }
    }
    fn admits(self, original: &Value, v: &Value) -> bool {
        let verdict = s(v, "verdict");
        match self {
            Self::Same => alike(original, v, &VERDICT),
            Self::Damaged => matches!(verdict, Some("Failed" | "Unprovable")) && s(v, "general") != Some("Passed"),
            Self::Missing => {
                let early = s(original, "end").is_some_and(|end| end != "finish");
                s(v, "general") == Some("Unprovable") && verdict == Some(if early { "Failed" } else { "Unprovable" })
            }
            Self::Failed => verdict == Some("Failed") && s(v, "general") == verdict,
            Self::TaskOpen => verdict == Some("Unprovable") && s(v, "general") == Some("Passed"),
            // Each other line stands as it stood or loses its evidence with the same file. So a unit that failed by one of them may fail still.
            Self::Line(i, answer) => {
                let (was, now) = (lines(original), lines(v));
                now.get(i - 1) == Some(&answer)
                    && was.len() == now.len()
                    && (0..now.len()).all(|n| n == i - 1 || now[n] == was[n] || now[n] == "Unprovable")
                    && s(v, "general") == s(original, "general")
                    && verdict
                        == Some(if s(original, "end") != Some("finish") || now.contains(&"Failed") {
                            "Failed"
                        } else if now.contains(&"Unprovable") {
                            "Unprovable"
                        } else {
                            "Passed"
                        })
            }
        }
    }
}

fn lines(v: &Value) -> Vec<&str> {
    v.get("lines").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

struct Run {
    home: Scratch,
    exe: PathBuf,
    base: Value,
    shard: (usize, usize),
    done: BTreeSet<usize>,
    progress: File,
    total: usize,
    checked: usize,
    bad: usize,
    untold: usize,
    omitted: usize,
    touched: BTreeSet<String>,
}

impl Run {
    /// A case that cannot run without another input. Every shard names it and one counts it. It keeps its number, so that the later cases
    /// have theirs with that input and without it.
    fn omit(&mut self, group: &str, needs: &str) {
        self.total += 1;
        println!("not run case={} group={group} it needs {needs}", self.total);
        self.omitted += usize::from((self.total - 1) % self.shard.1 == self.shard.0 - 1);
    }

    // Cases are numbered before sharding. Journal only successes, never data or paths.
    fn case(
        &mut self,
        files: &Files,
        group: &str,
        want: Expect,
        kind: &str,
        change: impl FnOnce() -> Result<Vec<Change>>,
    ) -> Result<()> {
        self.total += 1;
        let i = self.total;
        if (i - 1) % self.shard.1 != self.shard.0 - 1 {
            return Ok(());
        }
        self.checked += 1;
        if !kind.is_empty() {
            self.touched.insert(kind.into());
        }
        if self.done.contains(&i) {
            return Ok(());
        }
        let changed = change()?;
        let want = if changed.iter().all(|(path, data)| files.get(path) == data.as_ref()) {
            println!("unobservable case={i} group={group} identical bytes give no new evidence");
            Expect::Same
        } else {
            want
        };
        for (name, data) in &changed {
            self.home.write(name, data.as_deref())?;
        }
        let answer = self.home.verdict(&self.exe);
        for (name, _) in changed {
            self.home.write(&name, files.get(&name).map(Vec::as_slice))?;
        }
        let got = answer.as_ref().ok().and_then(|v| s(v, "verdict")).unwrap_or("invalid or missing verdict");
        match answer.as_ref().map_or(Answer::Wrong, |v| want.answer(&self.base, v)) {
            Answer::Right => {
                writeln!(self.progress, "{i} ok")?;
                self.progress.flush()?;
            }
            Answer::Untold => {
                self.untold += 1;
                println!("untold case={i} group={group} expected={want:?} got={got} as the untouched unit, so nobody knows that the judge saw it");
            }
            Answer::Wrong => {
                self.bad += 1;
                let now = answer.as_ref().map(lines).unwrap_or_default();
                println!("outside case={i} group={group} expected={want:?} got={got} lines={now:?} of {:?}", lines(&self.base));
            }
        }
        Ok(())
    }
}

fn run() -> Result<ExitCode> {
    let args = Args::read()?;
    let files = args.files()?;
    let other = args
        .flags
        .get("--other")
        .map(|p| -> Result<_> { Ok([fs::read(p.join("stream.jsonl"))?, fs::read(p.join("choices.jsonl"))?]) })
        .transpose()?;
    let exe = if let Some(exe) = args.flags.get("--judge") {
        exe.clone()
    } else {
        std::env::current_exe()?.with_file_name(format!("c600-k2-judge{}", std::env::consts::EXE_SUFFIX))
    };
    let home = Scratch::new()?;
    let mut hash = Sha256::new();
    let mut feed = |data: &[u8]| {
        hash.update(&(data.len() as u64).to_le_bytes());
        hash.update(data)
    };
    feed(&fs::read(&exe)?);
    feed(&fs::read(std::env::current_exe()?)?);
    for data in other.iter().flatten() {
        feed(data)
    }
    for (name, data) in &files {
        feed(name.as_os_str().as_encoded_bytes());
        feed(data);
        home.write(name, Some(data))?;
    }
    let base = home.verdict(&exe)?;
    let expected = args.flags.get("--expect").and_then(|p| p.to_str()).ok_or_else(invalid)?;
    if s(&base, "verdict") != Some(expected) {
        println!("outside untouched unit");
        return Ok(ExitCode::FAILURE);
    }
    if home.verdict(&exe)? != base {
        println!("outside repeated verdict");
        return Ok(ExitCode::FAILURE);
    }
    for name in files.keys() {
        home.write(name, None)?;
    }
    for (name, data) in files.iter().rev() {
        home.write(name, Some(data))?;
    }
    if home.verdict(&exe)? != base {
        println!("outside reverse file order");
        return Ok(ExitCode::FAILURE);
    }
    let (k, n) = args.shard;
    let folder = args.flags.get("--progress").cloned().unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&folder)?;
    let path = folder.join(format!("k2-drill-{}-{k}-{n}.log", hex(&hash.finish())));
    let mut done = BTreeSet::new();
    if path.is_file() {
        for line in fs::read_to_string(&path)?.lines() {
            if let Some(id) = line.strip_suffix(" ok").and_then(|v| v.parse().ok()) {
                done.insert(id);
            }
        }
    }
    let mut progress = File::options().append(true).create(true).open(path)?;
    writeln!(progress)?;
    let mut r = Run { home, exe, base, shard: args.shard, done, progress, total: 0, checked: 0, bad: 0, untold: 0, omitted: 0,
        touched: BTreeSet::new() };
    cases::exercise(&mut r, &files, other)?;
    println!("drill baseline={expected} shard={k}/{n} cases={} kinds={} outside={} untold={} not-run={}",
        r.checked, r.touched.len(), r.bad, r.untold, r.omitted);
    Ok(match (r.bad, r.untold + r.omitted) {
        (0, 0) => ExitCode::SUCCESS,
        (0, _) => ExitCode::from(INCOMPLETE),
        _ => ExitCode::FAILURE,
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Drill could not read the unit or run the judge ({:?}).\n{USAGE}", e.kind());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(general: &str, verdict: &str, missing: &str) -> Value {
        let list = |t: &str| Value::Array(if t.is_empty() { vec![] } else { vec![text(t)] });
        object([("end", text("finish")), ("general", text(general)), ("lines", list("Unprovable")), ("missing", list(missing)),
            ("reasons", list("")), ("task", text("M11")), ("unit", text("run1/M11/1")), ("verdict", text(verdict))])
    }

    #[test]
    fn an_answer_like_that_of_an_open_unit_shows_nothing() {
        use Answer::*;
        let (whole, open) = (verdict("Passed", "Passed", ""), verdict("Unprovable", "Unprovable", "a result nobody saw"));
        let other = verdict("Unprovable", "Unprovable", "a row is cut");
        let (failed, missed) = (verdict("Failed", "Failed", ""), verdict("Passed", "Unprovable", "a gap"));
        for (want, base, got, answer) in [
            // A whole unit has to change its answer.
            (Expect::Damaged, &whole, &whole, Wrong),
            (Expect::Damaged, &whole, &other, Right),
            (Expect::Damaged, &missed, &missed, Wrong),
            (Expect::Failed, &whole, &failed, Right),
            (Expect::Failed, &whole, &other, Wrong),
            // An open one gives the same answer whether the judge saw the damage or not. Another gap or a fault shows that it did.
            (Expect::Damaged, &open, &open, Untold),
            (Expect::Damaged, &open, &other, Right),
            (Expect::Damaged, &open, &failed, Right),
            (Expect::Missing, &open, &open, Untold),
            (Expect::Missing, &open, &other, Right),
            (Expect::Failed, &open, &failed, Right),
            (Expect::Failed, &open, &open, Untold),
            (Expect::Failed, &open, &other, Untold),
            (Expect::Failed, &open, &whole, Wrong),
            (Expect::Failed, &failed, &failed, Untold),
            (Expect::Line(1, "Unprovable"), &missed, &missed, Untold),
            (Expect::Same, &open, &open, Right),
            (Expect::Same, &open, &failed, Wrong),
        ] {
            assert_eq!(want.answer(base, got), answer, "{want:?} {} {}", base.canonical(), got.canonical());
        }
    }
}
