//! One commit of a long unit against the rows of the program and the driver, found by index. `m1::opening` asks the same of a whole
//! opening and answers once; a long unit needs the answer for each commit.
use super::*;
use m1::{parent, Sent};
#[cfg(test)]
mod tests;

/// The rows of one launch by kind, in their order, and those that are asked for by a number.
#[derive(Default)]
struct Launch<'a> {
    kinds: BTreeMap<&'a str, Vec<&'a Value>>,
    numbers: BTreeMap<(&'a str, &'a str, u64), Vec<&'a Value>>,
    frames: BTreeMap<[u64; 4], &'a Value>,
    /// The last frame of each revision that was delivered with a live pane, by its `seq`.
    live: BTreeMap<u64, u64>,
}

impl<'a> Launch<'a> {
    fn add(&mut self, row: &'a Value) -> Check<()> {
        let kind = s(row, "kind")?;
        self.kinds.entry(kind).or_default().push(row);
        let key = match kind {
            "action" => "order",
            "look" if row.get("look").is_none() => "previews",
            "look" | "delivery" if row.get("from") == Some(&text("driver")) => kind,
            "decision" => kind,
            _ => "id",
        };
        if let Ok(number) = n(row, key) {
            let work = if kind == "action" { "" } else { s(row, "work").unwrap_or("") };
            self.numbers.entry((kind, work, number)).or_default().push(row);
        }
        if kind == "frame" {
            self.frames.insert(frame_key(row)?, row);
        }
        if let Some(frame) = (kind == "delivery").then(|| frame_key(row).ok()).flatten().and_then(|key| self.frames.get(&key)) {
            if n(frame, "actions")? & 1 != 0 { self.live.insert(n(frame, "order")?, n(frame, "seq")?); }
        }
        Ok(())
    }

    fn all(&self, kind: &str) -> &[&'a Value] {
        self.kinds.get(kind).map_or(&[], Vec::as_slice)
    }

    fn of<'b>(&'b self, kind: &'b str, work: &'b str, number: u64) -> impl Iterator<Item = &'a Value> + 'b {
        self.numbers.get(&(kind, work, number)).into_iter().flatten().copied()
    }

    /// The last row of a kind before a place in the launch, by `seq` for one writer's rows and by `at` across the two.
    fn last(&self, kind: &str, by: &str, until: u64) -> Option<&'a Value> {
        let rows = self.all(kind);
        rows[..rows.partition_point(|r| n(r, by).is_ok_and(|at| at <= until))].last().copied()
    }
}

fn frame_key(row: &Value) -> Check<[u64; 4]> {
    Ok([n(row, "epoch")?, n(row, "id")?, n(row, "row")?, n(row, "frame")?])
}

pub(crate) struct Record<'a> {
    /// The launches that lost their last rows.
    broken: BTreeSet<u64>,
    host: BTreeMap<u64, Launch<'a>>,
    driver: BTreeMap<u64, Launch<'a>>,
    sent: BTreeMap<u64, Sent<'a>>,
    pictures: BTreeMap<u64, &'a Picture>,
}

/// An action of the journal with the command that did it.
pub(crate) struct Act<'a> {
    pub launch: u64,
    pub action: &'a Value,
    opening: &'a Value,
    route: &'a Value,
}

/// What the solver pressed for a command: where the program heard it, and the driver's own row.
pub(crate) struct Press<'a> {
    seq: u64,
    pub row: &'a Value,
}

/// The picture that a commit followed.
pub(crate) struct Sight<'a> {
    pub look: u64,
    pub image: &'a Value,
    pub preview: u64,
}

impl<'a> Record<'a> {
    pub fn new(rows: &'a [Value], choices: &'a [Value], pictures: &'a [Picture]) -> Check<Self> {
        let mut record = Self { broken: m1::broken(rows), host: BTreeMap::new(), driver: BTreeMap::new(), sent: BTreeMap::new(), pictures: BTreeMap::new() };
        for (launches, rows) in [(&mut record.host, rows), (&mut record.driver, choices)] {
            for row in rows {
                launches.entry(n(row, "launch")?).or_default().add(row)?;
            }
        }
        let sent = |own: &Launch<'a>| Sent::new(own.all("press").iter().chain(own.all("pressed")).copied());
        record.sent = record.driver.iter().map(|(&launch, own)| (launch, sent(own))).collect();
        for picture in pictures {
            if record.pictures.insert(picture.0, picture).is_some() { return Err(Unprovable) }
        }
        Ok(record)
    }

    fn driver(&self, launch: u64) -> Check<&Launch<'a>> {
        self.driver.get(&parent(launch)).ok_or(Unprovable)
    }

    fn host(&self, launch: u64) -> Check<&Launch<'a>> {
        self.host.get(&launch).ok_or(Unprovable)
    }

    // A journal action can belong to setup work without a routed input.
    pub(crate) fn action(&self, entry: &Value) -> Check<(u64, &'a Value, &'a Value)> {
        let opened = self.host.values().flat_map(|l| l.all("opening")).copied().filter(|r| r.get("epoch") == entry.get("epoch"));
        let opened = one(opened)?;
        let (launch, opening) = (n(opened, "launch")?, opened.get("opening").ok_or(Unprovable)?);
        let host = self.host(launch)?;
        let begun = |r: &Value| host.of("begin", s(r, "work").unwrap_or(""), n(r, "id").unwrap_or(0)).next();
        let action = one(host.of("action", "", n(entry, "number")?).filter(|r| begun(r).is_some_and(|b| b.get("opening") == Some(opening))))?;
        if action.get("state") != entry.get("after") { return Err(Contradiction) }
        Ok((launch, action, begun(action).ok_or(Unprovable)?))
    }

    pub fn act(&self, entry: &Value) -> Check<Act<'a>> {
        let (launch, action, begun) = self.action(entry)?;
        let opening = begun.get("opening").ok_or(Unprovable)?;
        let route = self.route(launch, begun)?;
        if s(route, "row")? != sha256_hex(s(entry, "row")?.as_bytes()) { return Err(Contradiction) }
        Ok(Act { launch, action, opening, route })
    }

    /// The command that a piece of work belongs to. A job has the ID of the command that started it.
    fn route(&self, launch: u64, begun: &'a Value) -> Check<&'a Value> {
        let host = self.host(launch)?;
        let begun = if s(begun, "work")? == "dispatch" { begun } else {
            one(host.all("begin").iter().copied().filter(|r| s(r, "work") == Ok("dispatch") && r.get("command") == begun.get("command")))?
        };
        one(host.of("dispatch", "", n(begun, "id")?))
    }

    pub fn press(&self, act: &Act<'a>) -> Check<Press<'a>> {
        self.pressed(act.launch, act.route)
    }

    /// The solver's input behind a command (`Sent::behind`), or behind the key that the code editor took for itself (`taken`).
    fn pressed(&self, launch: u64, route: &'a Value) -> Check<Press<'a>> {
        let (host, driver) = (self.host(launch)?, self.driver(launch)?);
        let event = m1::press_number(route, |id| n(one(host.of("pressed","",id))?,"press"))?;
        let sent = |press: &Value| one(driver.all("pressed").iter().copied().filter(|r| r.get("press") == press.get("press")));
        if event == 0 {
            // The code editor takes its own key before the window hears it. That key is the input that was on, or one since the look.
            let at = n(route, "at")?;
            let on = |r: &&Value| n(r, "keys").is_ok_and(|keys| keys > 0) && sent(r).and_then(|r| n(r, "at")).is_ok_and(|end| at <= end);
            let from = driver.last("press", "at", at).filter(on).or_else(|| driver.last("look", "at", at));
            let from = from.map_or(Ok(0), |r| n(r, "at"))?;
            let heard: Vec<u64> = host.all("press").iter().filter_map(|r| n(r, "at").ok()).collect();
            return Ok(Press { seq: n(route, "seq")?, row: taken(driver.all("press").iter().copied(), driver.all("pressed").iter().copied(), &heard, from, at)? });
        }
        let heard = one(host.of("press", "", event))?;
        let row = self.sent.get(&parent(launch)).ok_or(Unprovable)?.behind(n(heard, "at")?)?;
        Ok(Press { seq: n(heard, "seq")?, row })
    }

    pub(super) fn preview_input(&self, act: &Act<'a>) -> Option<u64> {
        let at = n(self.preview(act).ok()?, "at").ok()?;
        n(self.driver(act.launch).ok()?.last("press","at",at)?, "row").ok()
    }

    pub(super) fn preview(&self, act: &Act<'a>) -> Check<&'a Value> {
        let id = n(act.route, "previews")?;
        if id == 0 { return Err(Failed) }
        one(self.host(act.launch)?.of("previews", "", id).filter(|r| r.get("opening") == Some(act.opening)))
    }

    /// Whether the last picture that the solver had before the press shows the preview that `entry` commits, on the state that it
    /// changes, and whether the window still showed it at the press.
    pub fn sight(&self, entry: &Value, act: &Act<'a>, press: &Press<'a>) -> Check<Sight<'a>> {
        let (host, driver) = (self.host(act.launch)?, self.driver(act.launch)?);
        let preview = self.preview(act)?;
        let id = n(preview, "id")?;
        if preview.get("state") != entry.get("before") || preview.get("last") != entry.get("literal")
            || preview.get("actions") != entry.get("effect_size") || n(preview, "order")? >= n(entry, "number")? { return Err(Contradiction) }
        let base = host.all("handed").iter().rfind(|r| r.get("opening") == Some(act.opening) && n(r, "seq").is_ok_and(|seq| seq < press.seq));
        let base = n(base.ok_or(Unprovable)?, "id")?;
        if one(host.of("done", "", base))?.get("state") != entry.get("before") { return Err(Unprovable) }
        let decision = one(driver.of("decision", "", n(press.row, "decision")?))?;
        let had = |key: &str| -> Check<Option<(u64, &'a Value)>> {
            if n(decision, key)? == 0 { return Ok(None) }
            let delivery = one(driver.of("delivery", "", n(decision, key)?))?;
            let look = one(driver.of("look", "", n(delivery, "look")?))?;
            let &&(number, ref image, key, _) = self.pictures.get(&n(look, "look")?).ok_or(Unprovable)?;
            if look.get("frame") != Some(image) { return Err(Contradiction) }
            let frame = host.frames.get(&key).ok_or(Unprovable)?;
            let ordered = n(look, "at")? <= n(delivery, "at")? && n(delivery, "at")? <= n(decision, "at")?
                && n(decision, "at")? <= n(press.row, "at")? && n(frame, "seq")? < press.seq;
            if !ordered { return Err(Unprovable) }
            let shows = n(frame, "previews")? == id && n(frame, "order")? == base && n(preview, "seq")? < n(frame, "seq")?;
            Ok(shows.then_some((number, image)))
        };
        let Some((look, image)) = had("delivery")? else {
            return Err(if had("handed").is_ok_and(|seen| seen.is_some()) { Unprovable } else { Failed })
        };
        let whole = one(host.of("look", "", id))?;
        let stood = host.last("delivery", "seq", press.seq).ok_or(Unprovable)?;
        let stood = host.frames.get(&frame_key(stood)?).ok_or(Unprovable)?;
        m1::standing(whole,stood,press.seq,id,base)?;
        Ok(Sight { look, image, preview: id })
    }

    /// Whether the state after `entry` stood on the screen before another one took its place.
    pub fn shown(&self, entry: &Value, act: &Act<'a>, next: Option<&Act>) -> Check<()> {
        let host = self.host(act.launch)?;
        let handed = host.all("handed").iter().rfind(|r| r.get("opening") == Some(act.opening) && r.get("order") == entry.get("number"));
        let revision = n(handed.ok_or(Unprovable)?, "id")?;
        if let Some(done) = host.of("done", "", revision).next() {
            if done.get("state") != entry.get("after") { return Err(Contradiction) }
            let from = n(done, "seq")?;
            let until = next.filter(|a|a.launch==act.launch).map(|a|n(a.action,"seq")).transpose()?.unwrap_or(u64::MAX);
            let live = |frame: &Value| -> Check<bool> {
                Ok(n(frame,"order")? == revision && n(frame,"actions")? & 1 != 0 && from < n(frame,"seq")? && n(frame,"seq")? < until)
            };
            for delivery in host.all("delivery") {
                if n(delivery,"seq")? >= until {break}
                let Some(frame)=host.frames.get(&frame_key(delivery)?) else {continue};
                if live(frame)? && n(frame,"seq")? < n(delivery,"seq")? {return Ok(())}
            }
            // The display can pass a frame over, or tell of it behind the next commit. Nobody knows then whether that result was seen.
            for frame in host.frames.values() { if live(frame)? { return Err(Unprovable) } }
            if until!=u64::MAX {return Err(Failed)}
        }
        Err(if host.live.keys().any(|&other| other > revision) { Failed } else { Unprovable })
    }

    /// Whether the word of `entry` is the one that a run of the solver gave: the preview has the digest of the word with its block,
    /// and it came while the job of a command went on that the solver started.
    pub fn ran(&self, entry: &Value, act: &Act<'a>, block: &str) -> Check<()> {
        let preview = self.preview(act)?;
        let word = object([("letters", entry.get("steps").ok_or(Unprovable)?.clone()), ("provenance", text(block))]);
        if s(preview, "command")? != sha256_hex(word.canonical().as_bytes()) { return Err(Failed) }
        let (host, at) = (self.host(act.launch)?, n(preview, "seq")?);
        let on = |r: &&Value| n(r, "seq").is_ok_and(|seq| seq < at)
            && host.of("end", "job", n(r, "id").unwrap_or(0)).any(|e| n(e, "seq").is_ok_and(|seq| at < seq));
        let job = one(host.all("begin").iter().copied().filter(|r| s(r, "work") == Ok("job")).filter(on)).map_err(|_| Unprovable)?;
        self.pressed(act.launch, self.route(act.launch, job)?).map(drop).map_err(|_| Unprovable)
    }

    /// The saves of documents in their order: each command that saves one, and whether it did. The program's row names the document and
    /// its text by their digests. For a program without that row the name is the one that the solver typed.
    /// A practice copy keeps its texts apart, so the seals of the unit's own files say nothing of what it saved.
    pub fn saves(&self, log: &[Value]) -> Check<Vec<Save>> {
        let rows = [b"file.document.save".as_slice(), b"file.document.save_as"].map(sha256_hex);
        let mut saves = Vec::new();
        for (&launch, host) in &self.host {
            for route in host.all("dispatch").iter().filter(|r| s(r, "row").is_ok_and(|row| rows.iter().any(|known| known == row))) {
                // A launch that broke off can have done it or not. What the judges make of its lost rows holds for this one too.
                if self.broken.contains(&parent(launch)) && host.of("end", "dispatch", n(route, "id")?).next().is_none() { continue }
                let end = one(host.of("end", "dispatch", n(route, "id")?))?;
                if s(end, "fate")? != "completed" { continue }
                let row = self.pressed(launch, route).and_then(|press| n(press.row, "row")).unwrap_or(0);
                let told = host.of("saved", "", n(route, "id")?).next();
                let file = match told {
                    Some(told) => Some(s(told, "row")?.to_owned()),
                    // Without that row nobody can tell whether a later save that is lost changed the text again.
                    None => (s(route, "row")? == rows[1] && self.broken.range(parent(launch)..).next().is_none()).then(|| typed(log, row)).flatten().map(|name| sha256_hex(format!("files/{name}").as_bytes())),
                };
                let wrote = told.map(|told| s(told, "last").map(str::to_owned)).transpose()?;
                saves.push(Save { launch: parent(launch), copy: launch != parent(launch), at: n(end, "at")?, row, file, wrote });
            }
        }
        saves.sort_by_key(|save| (save.launch, save.at));
        Ok(saves)
    }

    /// Whether the window itself mixed a solve that it had just made (SolveMix.cs). It sends the three commands in the frames after the
    /// solver's one press, so none of them names a press or a ticket, and other commands can come between. What the solver sends does.
    /// `drawn` is the step before a commit: the draw of its word. The program can end between the two. The word stands in the journal
    /// then, and the window of the next launch makes the preview and the commit alone.
    pub(crate) fn creation_mix(&self, entry: &Value, drawn: Option<&Value>) -> bool {
        let window = |r: &Value| n(r,"press") == Ok(0) && n(r,"events") == Ok(0);
        let Ok(act) = self.act(entry) else { return false };
        if !window(act.route) { return false }
        let Some(drawn) = drawn else { return true };
        let chain = || -> Check<bool> {
            let (host, draw) = (self.host(act.launch)?, self.act(drawn)?);
            let opened = n(one(host.all("opening").iter().copied().filter(|r| r.get("opening") == Some(act.opening)))?, "seq")?;
            let here = draw.launch == act.launch && draw.opening == act.opening;
            let earlier = draw.launch < act.launch || draw.launch == act.launch && n(draw.action,"seq")? < opened;
            let from = if here { n(draw.route,"seq")? } else { opened };
            let row = [s(drawn,"row")?, "operation.preview"].map(|name| sha256_hex(name.as_bytes()));
            let before = |row: &String, until: u64| host.all("dispatch").iter().rev().copied()
                .find(|r| n(r,"seq").is_ok_and(|seq| seq < until) && s(r,"row") == Ok(row.as_str()));
            let preview = before(&row[1], n(act.route,"seq")?).ok_or(Unprovable)?;
            // Another draw between them, whose command names a press, would be the solver's.
            let last = before(&row[0], n(preview,"seq")?);
            Ok((here || earlier) && from < n(preview,"seq")? && window(draw.route) && window(preview) && last.is_none_or(window))
        };
        chain() == Ok(true)
    }

    /// A completed job of the named tool, followed in this launch by the picture delivered to the solver.
    pub(crate) fn shown_job(&self, look: u64, command: &str) -> Check<(u64, u64)> {
        let &&(_, ref image, key, _) = self.pictures.get(&look).ok_or(Unprovable)?;
        let route = sha256_hex(command.as_bytes());
        for (&launch, driver) in &self.driver {
            let Some(seen) = driver.of("look", "", look).next() else { continue };
            let host = self.host(launch)?;
            let frame = host.frames.get(&key).ok_or(Unprovable)?;
            let (seq, at) = (n(frame,"seq")?,n(seen,"at")?);
            let shown = |r: &&Value| frame_key(r) == Ok(key) && n(r,"seq").is_ok_and(|s| s > seq)
                && n(r,"at").is_ok_and(|t| t <= at);
            let delivered = |r: &&Value| n(r,"look") == Ok(look) && n(r,"delivery").is_ok_and(|id| id > 0)
                && n(r,"at").is_ok_and(|sent| sent >= at && driver.all("decision").iter()
                    .any(|d| d.get("delivery") == r.get("delivery") && n(d,"at").is_ok_and(|t| t >= sent)));
            if seen.get("frame") != Some(image) || n(frame,"actions")? & 1 == 0 || !host.all("delivery").iter().any(shown)
                || !driver.all("delivery").iter().any(delivered) { return Err(Unprovable) }
            for job in host.all("begin").iter().rev().filter(|r| s(r,"work") == Ok("job")) {
                let Some(end) = host.of("end","job",n(job,"id")?).next() else { continue };
                if s(end,"fate")? != "completed" || n(end,"seq")? >= n(frame,"seq")? { continue }
                // An opening job has no dispatch. Only a routed, pressed job can prove the view.
                let Ok(sent) = self.route(launch, job) else { continue };
                if s(sent,"row")? == route && self.pressed(launch,sent).is_ok() {
                    if host.all("action").iter().chain(host.all("closing")).any(|r|
                        n(r,"seq").is_ok_and(|s| n(sent,"seq").is_ok_and(|start|start<s) && s<seq)) { return Err(Unprovable) }
                    return Ok((launch,n(sent,"at")?))
                }
                // An intervening view job can replace the pixels.
                return Err(Unprovable)
            }
        }
        Err(Unprovable)
    }

    pub fn previews(&self) -> u64 {
        self.host.values().map(|host| host.all("previews").len() as u64).sum()
    }

    /// The previews that came after an action on the solve itself, in their order. A practice copy has its own ones, and one on another solve
    /// is none of these: the window makes one by itself there when it mixes a new solve or goes on with its mix.
    pub fn next_previews(&self, act: &Act) -> Option<Vec<Preview<'a>>> {
        let done = n(act.action, "at").ok()?;
        let solve = |host: &Launch<'a>, opening: &Value| {
            host.all("opening").iter().find(|r| r.get("opening") == Some(opening)).map(|r| r.get("genesis"))
        };
        let own = solve(self.host(act.launch).ok()?, act.opening)?;
        let rows = self.host.iter().flat_map(|(&launch, host)| host.all("previews").iter()
            .filter(move |r| launch == parent(launch) && r.get("opening").and_then(|opening| solve(host, opening)) == Some(own))
            .map(move |r| (launch, r)));
        let places = rows.filter_map(|(launch, row)| Some((launch, n(row, "at").ok()?, *row)));
        let mut later: Vec<_> = places.filter(|&(launch, at, _)| (launch, at) > (act.launch, done)).collect();
        later.sort_by_key(|&(launch, at, _)| (launch, at));
        let input = |launch, at| self.driver.get(&launch).and_then(|driver| n(driver.last("press", "at", at)?, "row").ok());
        Some(later.into_iter().map(|(launch, at, row)| Preview { launch, at, row, input: input(launch, at) }).collect())
    }
}

/// A preview with the program's launch in which it came, and the driver's row of the last input before it.
pub(crate) struct Preview<'a> {
    pub launch: u64,
    pub at: u64,
    pub row: &'a Value,
    pub input: Option<u64>,
}

pub(crate) struct Save {
    pub launch: u64,
    pub at: u64,
    /// Whether a practice copy saved it, among texts of its own.
    pub copy: bool,
    /// The driver's row of the press, or 0 where nobody knows it.
    pub row: u64,
    /// The digest of the document's name with its folder, as the driver's seals have the name.
    pub file: Option<String>,
    /// The digest of the text that the program wrote, if its row says it.
    pub wrote: Option<String>,
}

/// How many replies of the solver, and how many inputs of a person, stand between two rows of the driver's log. A key, a chord, a
/// click, a drag or a turn of the wheel is one, and a text in one field with the key that confirms it is one. Where two readings
/// are possible it is the smaller count.
pub(super) fn effort(log: &[Value], from: u64, to: u64) -> [u64; 2] {
    let rows = || log.get(from as usize..to as usize).unwrap_or(&[]).iter();
    let (mut inputs, mut typing) = (0, false);
    for action in rows().filter(|r| is(r, "input")).filter_map(|r| r.get("action")) {
        let (what, before) = (s(action, "do").unwrap_or(""), typing);
        typing = what == "type";
        let enter = s(action, "key") == Ok("Enter") && list(action, "with").is_ok_and(|with| with.is_empty());
        inputs += u64::from(match what {
            "type" => !before,
            "press" => !(before && enter),
            "click" | "drag" | "scroll" | "hold" => true,
            _ => false,
        });
    }
    [rows().filter(|r| is(r, "decision")).count() as u64, inputs]
}

/// The name that stands behind the command in the last text that the solver typed before the row.
fn typed(log: &[Value], row: u64) -> Option<String> {
    let before = log.get(..(row as usize).checked_sub(1)?)?;
    let text = before.iter().rev().filter(|r| is(r, "input")).filter_map(|r| r.get("action")).find(|a| s(a, "do") == Ok("type"))?;
    let name = s(text, "text").ok()?.trim_start_matches('>').strip_prefix("file.document.save_as ")?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}
