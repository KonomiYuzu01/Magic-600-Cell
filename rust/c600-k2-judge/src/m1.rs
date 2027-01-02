//! Proof B for one M1 launch. The caller supplies checked stream and choices bodies, in file order.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use Outcome::*;

mod jumble;
pub(crate) mod library;
pub use library::{m2,m2_arranged,m3,m4};
pub(crate) use library::Proof;
pub use jumble::{m7, m8};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Passed, Failed, Unprovable, Contradiction }

/// Look number, image digest, independently matched full picture's (device, surface, generation, sequence),
/// and frame count of the checked journal prefix at that look. Never choose a frame by proximity.
pub type Picture = (u64, Value, [u64; 4], u64);
pub(crate) type Check<T> = std::result::Result<T, Outcome>;

pub(crate) fn n(r: &Value, k: &str) -> Check<u64> { nat(r, k).map_err(|_| Unprovable) }
pub(crate) fn s<'a>(r: &'a Value, k: &str) -> Check<&'a str> { string(r, k).map_err(|_| Unprovable) }
pub(crate) fn is(r: &Value, kind: &str) -> bool { s(r, "kind") == Ok(kind) }
pub(crate) fn stored(e:&Value) -> bool {
    e.get("stored_layout") == Some(&Value::Bool(true)) && s(e,"row")==Ok("work.layout.set")
        && is(e,"layout_change") && e.get("before")==e.get("after")
}
pub(crate) fn by_press(route: &Value) -> bool {
    ["press", "events"].iter().any(|key| n(route, key).is_ok_and(|id| id != 0))
}

/// A posted ticket can arrive after its dispatch. Resolve it in the same launch.
pub(crate) fn press_number(route: &Value, posted: impl FnOnce(u64) -> Check<u64>) -> Check<u64> {
    let ticket = if is(route,"dispatch") { n(route,"events")? } else { 0 };
    if ticket == 0 { n(route,"press") } else { posted(ticket) }
}
pub(crate) fn one<'a>(mut it: impl Iterator<Item = &'a Value>) -> Check<&'a Value> {
    let r = it.next().ok_or(Unprovable)?;
    if it.next().is_some() { return Err(Contradiction) }
    Ok(r)
}

/// The rows of one launch. A practice copy's rows, which have a number of their own, stand among those of the launch that opened it.
pub(crate) fn launch(rows:&[Value], id:u64) -> Vec<Value> {
    rows.iter().filter(|r| n(r,"launch") == Ok(id)).cloned().collect()
}

/// How long after the driver's receipt the window can still hear an input: a window that draws reads its keys later. Of the 174,000
/// that it heard in run 1, the latest came after 393 ms. Whose the input is that comes still later, nobody knows.
pub(crate) const LATE: u64 = 1_000_000_000;

/// Whether nobody knows the end of the work or of the practice copy that this row tells of. A copy that died has none either.
pub(crate) fn unended(r:&Value) -> bool {
    let unknown = s(r,"fate") == Ok("unknown_outcome");
    unknown && (is(r,"end") || is(r,"rend")) || is(r,"outcome") && (unknown || s(r,"fate") == Ok("failed"))
}

/// The launch of the driver in which a launch of the program stands. A practice copy's has the number of its parent in the upper half.
pub(crate) fn parent(launch:u64) -> u64 { if launch >> 32 == 0 { launch } else { launch >> 32 } }

/// The driver's inputs of one launch in the order in which they began, each with its receipt.
pub(crate) struct Sent<'a>(Vec<(u64, &'a Value, Check<&'a Value>)>);

/// Whether an input put nothing in, as a `wait` does.
fn idle(receipt:&Check<&Value>) -> bool { receipt.is_ok_and(|r| s(r,"outcome")==Ok("done") && n(r,"events")==Ok(0)) }

impl<'a> Sent<'a> {
    pub(crate) fn new(driver: impl Iterator<Item=&'a Value>) -> Self {
        let (mut presses, mut receipts) = (Vec::new(), BTreeMap::new());
        for r in driver {
            if is(r,"press") { presses.push(r) }
            else if is(r,"pressed") { receipts.entry(n(r,"press").ok()).and_modify(|r| *r = Err(Contradiction)).or_insert(Ok(r)); }
        }
        let receipt = |p:&Value| receipts.get(&n(p,"press").ok()).copied().unwrap_or(Err(Unprovable));
        let mut all: Vec<_> = presses.into_iter().filter_map(|p| Some((n(p,"at").ok()?, p, receipt(p)))).collect();
        all.sort_by_key(|p| p.0);
        Self(all)
    }

    /// The input behind what the window heard at `at`. The driver sends one after the other, so it is the last that had begun by then and
    /// put anything in. An input that was still on when that one began leaves both of them possible. Typing puts in keys that the window
    /// hears, as a press does.
    fn cause(&self, at:u64) -> Check<&'a Value> {
        let mut begun = self.0[..self.0.partition_point(|p| p.0 <= at)].iter().rev().filter(|(.., receipt)| !idle(receipt));
        let &(from, press, receipt) = begun.next().ok_or(Unprovable)?;
        if let Some(&(.., before)) = begun.next() {
            if n(before?,"at")? > from { return Err(Unprovable) }
        }
        let receipt = receipt?;
        if s(receipt,"outcome")? != "done" || n(receipt,"at")? < from || at > n(receipt,"at")?.saturating_add(LATE) { return Err(Unprovable) }
        Ok(press)
    }

    /// The same input, where it can have given a command: motion, a wait, a release and typed text give none.
    pub(crate) fn behind(&self, at:u64) -> Check<&'a Value> {
        let press = self.cause(at)?;
        // Direct callers with old choice rows have no log enrichment. A unit always has it.
        if press.get("input").is_some() && !matches!(s(press,"input")?, "press"|"hold"|"click"|"drag"|"scroll") {
            return Err(Unprovable)
        }
        Ok(press)
    }

    /// Whether `press` alone can have done what came at `at`: it was over by then, not long ago, and no other was on or came since.
    fn alone(&self, press:&Value, at:u64) -> Check<()> {
        let &(from, _, receipt) = self.0.iter().find(|p| std::ptr::eq(p.1,press)).ok_or(Unprovable)?;
        let over = n(receipt?,"at")?;
        if !(over..=over.saturating_add(LATE)).contains(&at) { return Err(Unprovable) }
        for &(begun, _, receipt) in self.0.iter().filter(|p| p.0<=at && !std::ptr::eq(p.1,press) && !idle(&p.2)) {
            if begun > from || n(receipt?,"at")? > from { return Err(Unprovable) }
        }
        Ok(())
    }
}

/// Whether the solver made what `route` names a press for: the window heard that press in `rows`, and the driver had put it in. A row
/// without a press is nobody's. One whose press the driver does not have is not proven to be the solver's.
pub(crate) fn by_solver(route:&Value, rows:&[Value], driver:&[Value]) -> Check<bool> {
    if !by_press(route) { return Ok(false) }
    let id = n(route,"launch")?;
    let host = |kind: &'static str| rows.iter().filter(move |r| is(r,kind) && n(r,"launch")==Ok(id));
    let press = press_number(route, |ticket| n(one(host("pressed").filter(|r| n(r,"id")==Ok(ticket)))?,"press"))?;
    let heard = one(host("press").filter(|r| n(r,"id")==Ok(press)))?;
    Sent::new(driver.iter().filter(|r| n(r,"launch")==Ok(parent(id)))).behind(n(heard,"at")?).map(|_| true)
}

/// The whole preview must still be on the last delivered frame at the press.
pub(crate) fn standing(whole:&Value, frame:&Value, before:u64, id:u64, base:u64) -> Check<()> {
    if n(whole,"seq")? >= before || n(frame,"previews")? != id || n(frame,"order")? != base { return Err(Failed) }
    Ok(())
}

/// The solver's press behind a commit whose row names none. The code editor takes its own key before the window hears it, and the
/// window hears the other keys of the chord (`Shell.Presses.cs`, `ShellAdapters.Editor.cs`). So of the driver's presses between the
/// look at `lo` and the commit at `at` it is the one that put down more keys than the window `heard`, if the commit did not come too
/// late for it. `keys` is how many a press put down, and null where the solver pressed nothing. No press there at all: the solver did
/// not commit.
pub(crate) fn taken<'a>(presses:impl Iterator<Item=&'a Value>, mut receipts:impl Iterator<Item=&'a Value>, heard:&[u64], lo:u64, at:u64) -> Check<&'a Value> {
    let within: Vec<_> = presses.filter(|p| n(p,"at").is_ok_and(|t| lo <= t && t <= at)).collect();
    let (mut some, mut found) = (false, Vec::new());
    for (i,p) in within.iter().enumerate() {
        if p.get("keys") == Some(&Value::Null) { continue }
        some = true;
        let (from, next) = (n(p,"at")?, within.get(i+1).map_or(Ok(at+1), |p| n(p,"at"))?);
        let count = heard.iter().filter(|&&t| from <= t && t < next).count() as u64;
        if n(p,"keys").is_ok_and(|keys| keys > count) { found.push(*p); }
    }
    match found[..] {
        [press] => {
            let sent = receipts.find(|r| r.get("press")==press.get("press")).ok_or(Unprovable)?;
            if at > n(sent,"at")?.saturating_add(LATE) { Err(Unprovable) } else { Ok(press) }
        }
        _ if some => Err(Unprovable),
        _ => Err(Failed),
    }
}

/// The launches whose end nobody saw, as the record names them (`known_exits`, unit.rs). The last rows of their programs are lost.
pub(crate) fn broken(rows:&[Value]) -> BTreeSet<u64> {
    rows.iter().filter(|r| is(r,"exit") && r.get("unseen") == Some(&Value::Bool(true))).filter_map(|r| n(r,"launch").ok()).collect()
}

/// Whether this is the last input of a launch whose end nobody saw. The driver or the program died in it, and nothing can follow it.
fn broke_off(press:Option<&Value>, launch:Option<&Value>, driver:&[Value], rows:&[Value]) -> bool {
    let last = driver.iter().rfind(|p| is(p,"press") && p.get("launch") == launch);
    last.is_some_and(|p| p.get("press") == press) && launch.and_then(Value::as_i64).is_some_and(|launch| broken(rows).contains(&(launch as u64)))
}

/// Whether the driver put something in and does not say what became of it, which it does of each input before the next one. A wait puts
/// nothing in.
pub(crate) fn unanswered(driver:&[Value], rows:&[Value]) -> bool {
    let told: BTreeSet<_> = driver.iter().filter(|r| is(r,"pressed")).filter_map(|r| n(r,"press").ok()).collect();
    driver.iter().filter(|p| is(p,"press") && s(p,"input") != Ok("wait") && n(p,"press").is_ok_and(|press| !told.contains(&press)))
        .any(|p| !broke_off(p.get("press"), p.get("launch"), driver, rows))
}

/// Whether nobody knows what became of an input. The last press of a launch can close the program before all of its key events went
/// in (Alt+F4). The driver calls it unknown then, but the program says that it closed by this press, and nothing can follow it.
pub(crate) fn unsure<'a>(mut sent:impl Iterator<Item=&'a Value>, driver:&[Value], rows:&[Value]) -> bool {
    let quit = sha256_hex(b"app.exit");
    sent.any(|r| {
        if !matches!(s(r,"outcome"), Ok("unknown" | "unknown_outcome")) && s(r,"fate") != Ok("unknown_outcome") { return false }
        if broke_off(r.get("press"), r.get("launch"), driver, rows) { return false }
        let mine = |o:&&Value| o.get("launch") == r.get("launch");
        let last = driver.iter().filter(mine).rfind(|p| is(p,"press"));
        let Some(press) = last.filter(|p| p.get("press") == r.get("press")) else { return true };
        let (Ok(from), Ok(to)) = (n(press,"at"), n(r,"at")) else { return true };
        let within = |o:&&Value| is(o,"press") && n(o,"at").is_ok_and(|at| from <= at && at <= to);
        let heard: Vec<_> = rows.iter().filter(mine).filter(within).filter_map(|o| o.get("id")).collect();
        !rows.iter().filter(mine).any(|d| is(d,"dispatch") && s(d,"row") == Ok(&quit) && d.get("press").is_some_and(|p| heard.contains(&p))
            && rows.iter().filter(mine).any(|e| is(e,"end") && e.get("id") == d.get("id") && s(e,"work") == Ok("dispatch") && s(e,"fate") == Ok("completed")))
    })
}

/// `boundary` is the pinned d0 only after the file/chain, picture, manifest, start and stream
/// checks. Propagate their failure here (exit 2 contradicts, any other error leaves no proof).
pub fn judge(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture],
             boundary: Result<&Value>, every_commit: bool) -> Outcome {
    prove(report, rows, driver, pictures, boundary, every_commit, &mut [])
}

pub(crate) fn history(moved: &[&Value], initial: &Value) -> Check<bool> {
    let &[commit, undo, redo] = moved else { return Ok(false) };
    let number = n(commit, "number")?;
    Ok(s(undo,"row")? == "session.undo" && is(undo,"undo") && n(undo,"target")? == number
        && s(redo,"row")? == "session.redo" && is(redo,"redo") && n(redo,"target")? == number
        && commit.get("before") == Some(initial) && undo.get("after") == Some(initial)
        && undo.get("before") == commit.get("after") && redo.get("before") == Some(initial)
        && redo.get("after") == commit.get("after"))
}

/// The epoch of the last step after the `prepared` ones. An opening without a step has an entry too, and no number.
fn last_epoch(entries: &[Value], prepared: u64) -> Option<&Value> {
    entries.iter().rev().find(|e| n(e,"number").is_ok_and(|v| v > prepared)).or(entries.last())?.get("epoch")
}

fn prove(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture],
         boundary: Result<&Value>, every_commit: bool, lines: &mut [Outcome]) -> Outcome {
    // The steps stand in one launch. The driver or the solver can start the program again after them.
    let first = if lines.len() == 5 { 3 } else { 0 };
    let last = report.get("entries").and_then(Value::as_array).and_then(|entries| last_epoch(entries, first));
    let opened = last.and_then(|epoch| rows.iter().find(|r| is(r,"opening") && r.get("epoch") == Some(epoch)));
    let id = opened.map_or(Ok(1), |r| n(r,"launch")).unwrap_or(1);
    let whole = rows.iter().all(|r| !(is(r,"exit") && n(r,"code") != Ok(0) || is(r,"stop") && n(r,"lost") != Ok(0)));
    if !whole && n(report,"exit") != Ok(2) { return Unprovable }
    opening(report,&launch(rows,id),&launch(driver,id),pictures,boundary,every_commit,lines,None)
}

pub(crate) fn opening(report: &Value, rows: &[Value], driver: &[Value], pictures: &[Picture],
           boundary: Result<&Value>, every_commit: bool, lines: &mut [Outcome], mut unit: Option<&mut library::Proof>) -> Outcome {
    let library = unit.is_some();
    let check = || -> Check<Outcome> {
        if n(report, "exit")? == 2 || matches!(&boundary, Err(f) if f.exit == 2) { return Err(Contradiction) }
        let initial = boundary.map_err(|_| Unprovable)?;
        let host = |k: &'static str| rows.iter().filter(move |r| is(r, k));
        let choices = |k: &'static str| driver.iter().filter(move |r| is(r, k));
        let inputs = Sent::new(driver.iter());
        let launch = n(one(host("exit"))?,"launch")?;
        if n(report, "exit")? != 0 || n(one(host("exit"))?, "code")? != 0 || n(one(host("stop"))?, "lost")? != 0
            || rows.iter().chain(driver).any(|r| n(r, "launch") != Ok(launch)) { return Err(Unprovable) }
        let entries = report.get("entries").and_then(Value::as_array).ok_or(Unprovable)?;
        let prepared = unit.as_ref().map_or(if lines.len()==5 {3} else {0}, |u| u.prepared);
        // Work numbers span the launch. Journal orders, revisions and preview IDs can recur.
        let epoch = unit.as_ref().map(|u| int(u.epoch)).or_else(|| last_epoch(entries, prepared).cloned());
        let epoch = epoch.as_ref();
        let actions = entries.iter().filter(|e| n(e,"number").is_ok_and(|v| v > prepared)
            && (!library || e.get("epoch")==epoch));
        let mut matching = host("opening").filter(|r| r.get("epoch") == epoch);
        let opening = matching.next().ok_or(Unprovable)?;
        if matching.next().is_some() { return Err(Unprovable) }
        let mine = |r: &Value| r.get("opening") == opening.get("opening");
        let close = one(host("closing").filter(|r| mine(r)))?;
        let range = n(opening,"seq")?..=n(close,"seq")?;
        let multiple = host("opening").count() > 1;
        let mut work = BTreeSet::new();
        let mut revisions = BTreeMap::new();
        let mut previews = BTreeMap::new();
        let mut scoped = Vec::new();
        for r in rows.iter().filter(|r| is(r, "handed")) {
            if !mine(r) {
                revisions.entry(n(r, "id")?).or_insert(false);
            }
        }
        for r in rows.iter().filter(|r| n(r,"seq").is_ok_and(|seq| range.contains(&seq))) {
            let kind = s(r,"kind")?;
            if matches!(kind, "handed" | "previews") {
                let owners = if kind == "handed" { &mut revisions } else { &mut previews };
                if owners.insert(n(r,"id")?, mine(r)).is_some_and(|prev| prev != mine(r)) { return Err(Unprovable) }
            }
            if r.get("opening").is_some() && !mine(r) { continue }
            if kind == "begin" { work.insert((s(r,"work")?, n(r,"id")?)); }
            if kind == "dispatch" && !work.contains(&("dispatch",n(r,"id")?)) { continue }
            if matches!(kind, "action" | "end" | "refused") && n(r,"id")? != 0
                && !work.contains(&(s(r,"work")?, n(r,"id")?)) { continue }
            if kind == "done" && revisions.get(&n(r,"id")?) == Some(&false)
                || kind == "look" && previews.get(&n(r,"previews")?) == Some(&false) { continue }
            scoped.push(r);
        }
        let host = |k: &'static str| scoped.iter().copied().filter(move |r| is(r,k));
        let active = n(opening,"at")?..=n(close,"at")?;
        if host("end").any(|r| s(r,"fate") == Ok("unknown_outcome"))
            || unsure(driver.iter().filter(|r| !multiple || n(r,"at").is_ok_and(|t| active.contains(&t))), driver, rows) {
            return Err(Unprovable)
        }
        let first = host("handed").rev().find(|r| n(r,"order") == Ok(prepared)).ok_or(Unprovable)?;
        let base = n(first,"id")?;
        if one(host("done").filter(|r| n(r,"id") == Ok(base)))?.get("state") != Some(initial) {
            return Err(Contradiction)
        }
        let moved: Vec<_> = actions.clone().filter(|e| e.get("before") != e.get("after")).collect();
        if !library && lines.is_empty() && (!history(&moved,initial)? || s(moved[0],"row")? != "operation.execute"
            || !is(moved[0],"word") || n(moved[0],"effect_size")? == 0) { return Err(Failed) }
        // Input and pictures are read within one opening, so steps on both sides of a restart are not judged here.
        if !library && actions.clone().any(|e| e.get("epoch") != epoch) { return Err(Unprovable) }

        let mut frames = BTreeMap::new();
        let key = |r: &Value| -> Check<[u64; 4]> { Ok([n(r,"epoch")?, n(r,"id")?, n(r,"row")?, n(r,"frame")?]) };
        let mut confirmed = BTreeMap::new();
        let mut outside = BTreeSet::new();
        for f in rows.iter().filter(|r| is(r,"frame")) {
            let ord = n(f,"order")?;
            if !range.contains(&n(f,"seq")?) || revisions.get(&ord) == Some(&false)
                || (ord == 0 && !revisions.contains_key(&0)) {
                outside.insert(key(f)?);
            }
        }
        // The device outlives the solve. A confirmation can arrive after its closing.
        for r in rows {
            if !is(r,"delivery") && !range.contains(&n(r,"seq")?) { continue }
            if is(r, "frame") {
                let ord = n(r,"order")?;
                if revisions.get(&ord) == Some(&false) || (ord == 0 && !revisions.contains_key(&0)) { continue }
                if outside.contains(&key(r)?) { return Err(Unprovable) }
                if frames.insert(key(r)?, r).is_some() { return Err(Contradiction) }
            }
            if is(r, "delivery") {
                if outside.contains(&key(r)?) { continue }
                let f = frames.get(&key(r)?).ok_or(Unprovable)?;
                if confirmed.insert(key(r)?, (*f, r)).is_some() { return Err(Contradiction) }
            }
        }
        for &r in &scoped {
            if is(r,"refused") && n(r,"actions")? != 0 {
                if lines.len() == 3 { lines[1] = Failed }
                return Err(Failed)
            }
            if is(r,"end") && s(r,"fate")? == "refused" {
                one(host("refused").filter(|a| a.get("work") == r.get("work") && a.get("id") == r.get("id")))?;
            }
        }
        let mut seen = Vec::new();
        let mut previous = (0, 0);
        for look in choices("look") {
            let id = n(look,"look")?;
            let mut matched = pictures.iter().filter(|p| p.0 == id);
            let Some(&(_, ref image, key, prefix)) = matched.next() else {
                let at = n(look, "at")?;
                let outside_time = at < n(opening, "at")? || at > n(close, "at")?;
                let used_in_open = choices("delivery").filter(|d| n(d, "look") == Ok(id)).any(|d| {
                    choices("decision").any(|dec| dec.get("delivery") == d.get("delivery")
                        && n(dec, "at").is_ok_and(|t| active.contains(&t)))
                });
                if outside_time && !used_in_open { continue }
                return Err(Unprovable);
            };
            if matched.next().is_some() { return Err(Unprovable) }
            if outside.contains(&key) { continue }
            if look.get("frame") != Some(image) { return Err(Contradiction) }
            let &(frame, ack) = confirmed.get(&key).ok_or(Unprovable)?;
            if n(ack,"at")? > n(look,"at")?
                || n(ack,"seq")? < previous.0 || prefix < previous.1 { return Err(Unprovable) }
            previous = (n(ack,"seq")?, prefix);
            seen.push((id, frame, prefix, n(look,"at")?));
        }
        let mut used = BTreeSet::new();
        let mut pressed = BTreeSet::new();
        let mut input = |route: &Value, durable: Option<(u64,&Value,bool)>| {
            let ticket = if is(route,"dispatch") { n(route,"events")? } else { 0 };
            let event = press_number(route, |id| n(one(host("pressed").filter(|r| n(r,"id")==Ok(id)))?,"press"))?;
            // A press does one durable thing. The layout that the window stores beside it is not that one.
            let once = durable.is_some_and(|(_,_,stored)| !stored);
            let editor_commit = event == 0 && ticket == 0 && durable.is_some() && is(route, "dispatch")
                && s(route, "row") == Ok(&sha256_hex(b"operation.execute"));
            if event == 0 && !editor_commit { return Err(Unprovable) }
            let (sent_at, rec_seq) = if editor_commit {
                (n(route, "at")?, n(route, "seq")?)
            } else {
                if once && !used.insert(event) { return Err(Failed) }
                let r = one(host("press").filter(|r| n(r,"id") == Ok(event)))?;
                (n(r, "at")?, n(r, "seq")?)
            };
            let span = seen.windows(2).find(|w| match durable {
                Some((journal,..)) => w[0].2 < journal && journal <= w[1].2,
                None => w[0].3 <= sent_at && sent_at < w[1].3,
            }).ok_or(Unprovable)?;
            let (lo, hi) = (span[0].3, span[1].3);
            let press = if editor_commit {
                let heard: Vec<_> = host("press").filter_map(|r| n(r,"at").ok()).collect();
                taken(choices("press"), choices("pressed"), &heard, lo, sent_at)?
            } else {
                inputs.behind(sent_at)?
            };
            if !(lo..hi).contains(&n(press,"at")?) { return Err(Unprovable) }
            if once && !pressed.insert(n(press,"press")?) { return Err(Failed) }
            let decision = one(choices("decision").filter(|d| d.get("decision") == press.get("decision")))?;
            let sent = one(choices("pressed").filter(|r| r.get("press") == press.get("press")))?;
            if s(sent,"outcome")? != "done" || n(sent,"events")? == 0 || sent_at < n(press,"at")?
                || (!editor_commit && rec_seq >= n(route,"seq")?) || n(route,"at")? > hi
                || n(decision,"at")? > n(press,"at")? { return Err(Unprovable) }
            if let Some((_,action,_)) = durable {
                if n(action,"at")? > hi || n(route,"seq")? >= n(action,"seq")? { return Err(Unprovable) }
            }
            Ok((rec_seq,decision,press))
        };
        if !lines.is_empty() {
            let mut by_solver = |r: &Value| {
                let (rec_seq,decision,_) = input(r,None)?;
                if !is(r,"actions") { return Ok((0,0)) }
                let picture = |key: &str| -> Check<u64> {
                    if n(decision,key)? == 0 { return Ok(0) }
                    let delivery = one(choices("delivery").filter(|d| d.get("delivery")==decision.get(key)))?;
                    let id = n(delivery,"look")?;
                    let &(_,frame,_,at) = seen.iter().find(|v| v.0==id).ok_or(Unprovable)?;
                    if at > n(delivery,"at")? || n(delivery,"at")? > n(decision,"at")?
                        || n(frame,"seq")? >= rec_seq { return Err(Unprovable) }
                    n(frame,"seq")
                };
                Ok((picture("delivery")?, picture("handed").unwrap_or(0)))
            };
            match jumble::sentences(lines, entries, &moved, &scoped, initial, &mut by_solver) {
                Err(Unprovable) if lines.contains(&Unprovable) => (),
                result => result?,
            }
        }
        let mut turn = None;
        if let Some(u) = unit.as_mut() {
            if u.histories {
                for pane in rows.iter().filter(|r|is(r,"past")) {
                    let Some(&(frame,ack)) = confirmed.get(&key(pane)?) else { continue };
                    if n(ack,"seq")? >= n(pane,"seq")? { return Err(Unprovable) }
                    let revision = n(frame,"order")?;
                    let head = one(host("handed").filter(|r| n(r,"id")==Ok(revision)))?;
                    let done = one(host("done").filter(|r| n(r,"id")==Ok(revision)))?;
                    if n(done,"seq")? >= n(frame,"seq")? { return Err(Unprovable) }
                    let latest = host("action").rev().find(|r|n(r,"seq").ok()<n(ack,"seq").ok()).unwrap_or(head);
                    u.views.push((pane.clone(),n(head,"order")?,n(latest,"order")?,n(frame,"actions")? & 1 != 0));
                }
            }
            for r in host("dispatch").filter(|d| s(d,"row").ok()==Some(&sha256_hex(b"macro.select"))) {
                let end = one(host("end").filter(|e| s(e,"work")==Ok("dispatch") && e.get("id")==r.get("id")))?;
                if s(end,"fate")? != "completed" { continue }
                if n(r,"press")? == 0 && n(r,"events")? == 0 { u.automatic_selection = true }
                else { input(r,None)?; }
            }
        }
        let mut rollback = None;
        for e in actions {
            let order = n(e, "number")?;
            let action = one(host("action").filter(|a| n(a, "order") == Ok(order)))?;
            if s(e, "caller")? != "shell"
                || e.get("epoch") != opening.get("epoch")
                || action.get("state") != e.get("after")
            {
                return Err(Contradiction);
            }
            let append = s(e, "row")? == "operation.phase.append_twist";
            let target = s(e, "row")? == "target.current.set";
            let choice = library
                && (library::choice(e)?
                    || unit.as_ref().is_some_and(|u| u.histories)
                        && (s(e, "history")? == "layout" || is(e, "layout_change")));
            let gesture = e.get("rollback").and_then(|r| r.get("gesture"));
            if !append
                && !target
                && !choice
                && gesture.is_none()
                && !(library && is(e, "word"))
                && e.get("before") == e.get("after")
            {
                continue;
            }
            let route = one(host("dispatch").filter(|d| d.get("id") == action.get("id")))?;
            if s(action,"work")? != "dispatch" || s(route,"row")? != sha256_hex(s(e,"row")?.as_bytes()) {
                return Err(Contradiction)
            }
            // Replay binds the contiguous steps to the gesture. Only the first consumes its dispatch's press.
            if let Some(name) = gesture {
                let key = (name,n(route,"id")?);
                if rollback == Some(key) {
                    if let Some(u) = unit.as_mut() {
                        u.checks.insert(order,*u.checks.get(&(order-1)).ok_or(Unprovable)?);
                    }
                    continue
                }
                rollback = Some(key);
            }
            if let Some(u) = unit.as_mut() {
                // The window stores a layout after the press that changed it, and often without naming one. Only what the last press
                // before it can have done, and nothing else, proves a hand layout.
                if stored(e) {
                    let mut check = || -> Check<()> {
                        let frame = n(e,"frame")?;
                        if route.get("layout_press").is_some() {
                            let id = n(route,"layout_press")?;
                            if id == 0 { return Err(Unprovable) }
                            let mut by = route.clone();
                            if let Value::Object(fields) = &mut by {
                                fields.insert("press".into(),int(id));
                                fields.insert("events".into(),int(0));
                            }
                            let (start,_,source) = input(&by,Some((frame,action,true)))?;
                            if start >= n(route,"seq")? || !matches!(s(source,"input")?, "click"|"drag"|"press") {
                                return Err(Unprovable)
                            }
                            return Ok(())
                        }
                        let span = seen.windows(2).find(|w| w[0].2 < frame && frame <= w[1].2).ok_or(Unprovable)?;
                        let (lo,seq,at) = (span[0].3,n(route,"seq")?,n(route,"at")?);
                        let heard: Vec<_> = host("press").filter(|p| n(p,"seq").is_ok_and(|v| v<seq) && n(p,"at").is_ok_and(|t| t>=lo)).collect();
                        let last = *heard.last().ok_or(Unprovable)?;
                        let (id,start) = (n(last,"id")?,n(last,"seq")?);
                        for other in &heard { inputs.cause(n(other,"at")?)?; }
                        let by = inputs.behind(n(last,"at")?)?;
                        inputs.alone(by,at)?;
                        // A click or a drag moves panes. A key does it only if the window names it, and Escape never does: the window
                        // names the last key also for what it stores by itself later.
                        let named = by_press(route);
                        let hand = match s(by,"input")? {
                            "click" | "drag" => true,
                            "press" => named && s(by,"key")? != "Escape",
                            _ => false,
                        };
                        if !hand || by.get("held") == Some(&Value::Bool(true)) { return Err(Unprovable) }
                        // Another command, or work that ended meanwhile, can have changed the layout too.
                        let mut own = BTreeSet::new();
                        for r in scoped.iter().filter(|r| n(r,"seq").is_ok_and(|v| start<v && v<seq)) {
                            if is(r,"dispatch") {
                                if !named || n(r,"press")? != id { return Err(Unprovable) }
                                own.insert(n(r,"id")?);
                            } else if is(r,"end") && !(s(r,"work")? == "dispatch" && own.contains(&n(r,"id")?)) { return Err(Unprovable) }
                        }
                        let mut by = route.clone();
                        if let (false, Value::Object(fields)) = (named, &mut by) { fields.insert("press".into(),int(id)); }
                        if input(&by,Some((frame,action,true)))?.0 != start { return Err(Unprovable) }
                        Ok(())
                    };
                    u.checks.insert(order,check().map_or_else(|o|o, |()|Passed));
                    if let Ok(parts) = n(route,"layout_parts") { u.parts.insert(order,parts); }
                    continue
                }
                if n(route,"press")? == 0 && n(route,"events")? == 0 && s(e,"row")? != "operation.execute" {
                    // M2 may include an incidental density change on opening a view. It cannot prove a step.
                    if u.histories && is(e,"layout_change") && s(e,"row")? == "density.preset.set" { u.incidental.insert(order); }
                    u.checks.insert(order,Failed);
                    continue
                }
            }
            let (rec_seq,decision,press) = match input(route,Some((n(e,"frame")?,action,false))) {
                Err(Failed) if library => {
                    if let Some(u) = unit.as_mut() { u.checks.insert(order,Failed); }
                    continue
                }
                found => found?,
            };
            if let Some(u) = unit.as_mut() {
                u.checks.insert(order,Passed);
                if target && !library::target_matches(e,route)? { u.checks.insert(order,Failed); }
            }
            if target { continue }
            if append {
                turn = Some((order, n(route,"look")?, n(route,"decision")?));
                continue
            }
            if is(e,"word") && lines.len() != 3 {
                let commit = e;
                let steps = commit.get("steps").ok_or(Unprovable)?;
                let (draft,size) = if library {
                    (prepared,n(commit,"effect_size")?)
                } else if lines.is_empty() {
                    let (draft, cap, item) = turn.ok_or(Unprovable)?;
                    let exact = Exact::shared().ok_or(Unprovable)?;
                    if !exact.single(cap as usize, item as usize, steps) { return Err(Failed) }
                    (draft,n(commit,"effect_size")?)
                } else { (prepared,steps.as_array().ok_or(Unprovable)?.len() as u64) };
                let preview = || {
                    let id = n(route,"previews")?;
                    if id == 0 { return Err(Failed) }
                    let p = one(host("previews").filter(|p| n(p,"id") == Ok(id)))?;
                    let (base,state) = if library {
                        let prev = moved.iter().rev().find(|m| n(m,"number").is_ok_and(|v| v < order));
                        let head = prev.map(|m| n(m,"number")).transpose()?.unwrap_or(prepared);
                        let revision = host("handed").rev().find(|r| n(r,"order")==Ok(head)).ok_or(Unprovable)?;
                        if n(p,"order")? < head || n(p,"order")? >= order { return Err(Failed) }
                        (n(revision,"id")?,commit.get("before").ok_or(Unprovable)?)
                    } else { (base,initial) };
                    if p.get("state") != Some(state) || p.get("last") != commit.get("literal")
                        || n(p,"actions")? != size || p.get("opening") != opening.get("opening") {
                        return Err(Contradiction)
                    }
                    let had = |key: &str| -> Check<bool> {
                        if n(decision,key)? == 0 { return Ok(false) }
                        let delivery = one(choices("delivery").filter(|d| d.get("delivery") == decision.get(key)))?;
                        let look = n(delivery,"look")?;
                        let &(_, frame, _, at) = seen.iter().find(|v| v.0 == look).ok_or(Unprovable)?;
                        Ok(n(frame,"previews")? == id && n(frame,"order")? == base && n(p,"order")? >= draft
                            && n(p,"seq")? < n(frame,"seq")? && n(frame,"seq")? < rec_seq
                            && at <= n(delivery,"at")? && n(delivery,"at")? <= n(decision,"at")?
                            && n(decision,"at")? <= n(press,"at")?)
                    };
                    // `delivery` is the last picture that the solver had for certain, `handed` the last one on its way. A picture
                    // that nobody knows to have arrived is missing evidence.
                    if !had("delivery")? { return Err(if had("handed") == Ok(true) { Unprovable } else { Failed }) }
                    let shown = one(host("look").filter(|r| n(r,"previews") == Ok(id)))?;
                    let before = rec_seq;
                    let (visible, _) = confirmed.values().filter(|(_,ack)| n(ack,"seq").is_ok_and(|t| t < before))
                        .max_by_key(|(_,ack)| n(ack,"seq").ok()).ok_or(Unprovable)?;
                    standing(shown,visible,before,id,base)?;
                    Ok(p)
                };
                match (unit.as_mut(),preview()) {
                    (Some(u),Ok(p)) => { u.previews.insert(order,p.clone()); }
                    (Some(u),Err(Failed)) => { u.checks.insert(order,Failed); }
                    (_,Err(error)) => return Err(error),
                    _ => (),
                }
            }
        }
        let live = |f: &Value| n(f,"actions").is_ok_and(|mask| mask & 1 != 0);
        for e in moved {
            // The host hands out just the final head of a rollback, even if the gesture stopped early.
            if let Some(name) = e.get("rollback").and_then(|r|r.get("gesture")) {
                if entries.iter().any(|r| n(r,"number").ok()>n(e,"number").ok()
                    && r.get("rollback").and_then(|v|v.get("gesture"))==Some(name)) { continue }
            }
            // A failed build can be handed out again for the same journal action.
            let head = host("handed").rev().find(|r| r.get("order") == e.get("number")).ok_or(Unprovable)?;
            let rev = n(head,"id")?;
            let adopted = host("done").find(|r| n(r,"id") == Ok(rev));
            if let Some(done) = adopted {
                if done.get("state") != e.get("after") { return Err(Contradiction) }
                let start = n(done,"seq")?;
                if confirmed.values().any(|(f,_)| live(f) && n(f,"order") == Ok(rev)
                    && n(f,"seq").is_ok_and(|seq| seq > start)) { continue }
                // The display can pass a frame over. Nobody knows then whether that result was seen.
                if frames.values().any(|f| live(f) && n(f,"order") == Ok(rev) && n(f,"seq").is_ok_and(|seq| seq > start)) {
                    return Err(Unprovable)
                }
            }
            let later = confirmed.values().any(|(f,_)| live(f) && n(f,"order").is_ok_and(|id| id > rev)
                && host("done").any(|d| d.get("id") == f.get("order") && n(d,"seq").ok() < n(f,"seq").ok()));
            if !later { return Err(Unprovable) }
            if every_commit || adopted.is_some() { return Err(Failed) }
        }
        if library || !lines.is_empty() { return Ok(Passed) }
        // A frame's `state` is the digest of the 4D rotation that the host drew Global with (`Host::drawn`), without zoom and pan. The
        // arrangement of the panels, their density and Local's view have no part in it, so none of them there and back is a turn.
        let home = seen.first().ok_or(Unprovable)?.1;
        if n(home,"actions")? & 2 == 0 || n(home,"order")? != base { return Err(Unprovable) }
        let last = seen.last().ok_or(Unprovable)?.1;
        if n(last,"actions")? & 2 == 0 { return Err(Unprovable) }
        if s(last,"state")? != s(home,"state")? { return Err(Failed) }
        let mut moved_view = false;
        let mut ambiguous = false;
        let mut previous = (home, seen[0].2);
        for &(_, frame, prefix, _) in &seen[1..] {
            if n(frame,"actions")? & 2 == 0 { continue }
            if s(frame,"state")? != s(previous.0,"state")? {
                moved_view = true;
                // Camera/view rows never belong in history. A stream-attributed non-camera moves/layout/desk
                // action between two camera looks is allowed; an unattributed history entry is unprovable. What the
                // window stores of its arrangement with its own mark (`arranged`) is no step of a history.
                let mark = |entry: &Value| stored(entry) && s(entry, "arranged").is_ok();
                for entry in entries {
                    let at = n(entry,"frame")?;
                    if previous.1 < at && at <= prefix {
                        let row = s(entry,"row").ok();
                        if row.is_some_and(|r| r.starts_with("camera.") || r.starts_with("view.")) {
                            return Err(Failed);
                        }
                        if matches!(s(entry, "history"), Ok("layout" | "moves" | "desk")) && !mark(entry) {
                            let attributed = entry.get("number").is_some()
                                && n(entry, "number").ok().is_some_and(|ord| {
                                    host("action").find(|a| n(a, "order") == Ok(ord)).is_some_and(|act| {
                                        let by_id = (s(act, "work") == Ok("dispatch"))
                                            .then(|| host("dispatch").find(|d| d.get("id") == act.get("id")))
                                            .flatten();
                                        let by_cmd = host("begin")
                                            .find(|b| b.get("work") == act.get("work") && b.get("id") == act.get("id"))
                                            .and_then(|b| host("begin").find(|d| s(d, "work") == Ok("dispatch") && d.get("command") == b.get("command")))
                                            .and_then(|b| host("dispatch").find(|d| d.get("id") == b.get("id")));
                                        by_id.or(by_cmd).is_some_and(|d| {
                                            row.is_some_and(|r| s(d, "row").ok() == Some(&sha256_hex(r.as_bytes())))
                                                && (n(d, "press").unwrap_or(0) != 0 || n(d, "events").unwrap_or(0) != 0)
                                        })
                                    })
                                });
                            ambiguous |= !attributed;
                        }
                    }
                }
            }
            previous = (frame, prefix);
        }
        if moved_view && !ambiguous { Ok(Passed) } else { Err(Unprovable) }
    };
    let outcome = check().unwrap_or_else(|outcome| outcome);
    if outcome != Passed {
        for line in lines.iter_mut().filter(|l| **l == Passed) { *line = Unprovable }
        return outcome
    }
    if lines.contains(&Failed) { Failed } else if lines.contains(&Unprovable) { Unprovable } else { Passed }
}
