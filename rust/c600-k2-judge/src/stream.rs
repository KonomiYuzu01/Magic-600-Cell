//! The private chains of a unit, read row by row. A unit that plays for days writes gigabytes of them, and nearly all of it is what the
//! window drew and the display confirmed while a picture moved. [`sealed_rows`] checks every byte and holds one row at a time. [`Kept`] says
//! which rows of the screen stay for the judges of a long unit, and [`Window`] holds those that a later row can still belong to.
use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::BufRead;
#[cfg(test)]
mod tests;

/// The longest row of a chain, with its end.
pub(crate) const ROW_BYTES: u64 = 4096;
/// So many frames back a confirmation or an earlier state is looked for. The program itself forgets a frame after 256 (`FRAMES`, the host's
/// evidence.rs), so that no row that it writes belongs to an older one.
const WAITING: usize = 4096;

/// The device's epoch, the surface, its generation and the number of a frame.
pub type Key = [u64; 4];

/// The place of a frame, or of what the display said of one.
pub(crate) fn place(row: &Value) -> Result<Key> {
    Ok([nat(row, "epoch")?, nat(row, "id")?, nat(row, "row")?, nat(row, "frame")?])
}

/// What is known of the newest [`WAITING`] frames.
pub(crate) struct Window<T> {
    own: BTreeMap<Key, (u64, T)>,
    order: VecDeque<(u64, Key)>,
    count: u64,
}

impl<T> Default for Window<T> {
    fn default() -> Self {
        Self { own: BTreeMap::new(), order: VecDeque::new(), count: 0 }
    }
}

impl<T> Window<T> {
    pub(crate) fn put(&mut self, key: Key, one: T) {
        self.count += 1;
        self.own.insert(key, (self.count, one));
        self.order.push_back((self.count, key));
        if self.order.len() > WAITING {
            let (count, key) = self.order.pop_front().unwrap();
            if self.own.get(&key).is_some_and(|one| one.0 == count) { self.own.remove(&key); }
        }
    }

    pub(crate) fn get(&self, key: &Key) -> Option<&T> {
        self.own.get(key).map(|one| &one.1)
    }

    pub(crate) fn take(&mut self, key: &Key) -> Option<T> {
        self.own.remove(key).map(|one| one.1)
    }
}

/// Reads a private chain once against its independent driver seal and gives `each` body in its order; the answer is the header. `before` are
/// the seals that the driver gave the same file at earlier rests: it must still begin with those bytes. A fault of a row waits for the seal,
/// and so must whoever collects the bodies: without an answer they count for nothing.
pub fn sealed_rows(file: impl Read, seal: &Value, before: &[&Value], choices: bool, mut each: impl FnMut(Value)) -> Result<Value> {
    let (format, what) = if choices { ("c600-k2-choices-1", "private choices") } else { ("c600-k2-evidence-1", "private stream") };
    let (len, sha) = unit::pair(seal).ok_or_else(|| missing(format!("unreadable seal of the {what}")))?;
    let before = before.iter().map(|seal| unit::pair(seal).ok_or_else(|| missing("invalid segment prefix"))).collect::<Result<Vec<_>>>()?;
    let mut file = BufReader::with_capacity(1 << 20, file);
    let (mut whole, mut size, mut line) = (Sha256::new(), 0u64, Vec::new());
    let (mut header, mut last, mut count) = (None, String::new(), 0u64);
    let wrong = |found: &str| bad(format!("{found} in the {what}"));
    let mut row = |line: &[u8]| -> Result<()> {
        if line.len() as u64 > ROW_BYTES { return Err(wrong("a line over the limit")) }
        let line = line.strip_suffix(b"\n").ok_or_else(|| wrong("a cut row"))?;
        let row = json::parse(line).ok().filter(|row| row.canonical().as_bytes() == line).ok_or_else(|| wrong("a row that does not read"))?;
        let before = std::mem::replace(&mut last, sha256_hex(line));
        if header.is_none() {
            if string(&row, "format").ok() != Some(format) { return Err(wrong("an unknown header")) }
            header = Some(row);
            return Ok(());
        }
        count += 1;
        let Value::Object(mut row) = row else { return Err(wrong("a row that is none")) };
        let follows = row.len() == 3 && row.get("n") == Some(&int(count)) && row.get("prev").and_then(Value::as_str) == Some(&before);
        if !follows { return Err(wrong("a broken hash chain")) }
        each(row.remove("body").filter(|body| body.as_object().is_some()).ok_or_else(|| wrong("a row without its body"))?);
        Ok(())
    };
    let mut fault = Ok(());
    loop {
        line.clear();
        if (&mut file).take(ROW_BYTES + 1).read_until(b'\n', &mut line)? == 0 { break }
        for &(len, sha) in before.iter().filter(|seal| size < seal.0 && seal.0 <= size + line.len() as u64) {
            let part = &line[..(len - size) as usize];
            let mut then = whole.clone();
            then.update(part);
            fault = fault.and(ensure(hex(&then.finish()) == sha, "the record does not go on from a rest of the unit"))
                .and(ensure(part.ends_with(b"\n"), "incomplete kept segment"));
        }
        if fault.is_ok() { fault = row(&line) }
        whole.update(&line);
        size += line.len() as u64;
    }
    unit::known(size >= len, &format!("the {what} is cut"))?;
    ensure(size == len && hex(&whole.finish()) == sha, &format!("the {what} is damaged or altered"))?;
    fault?;
    unit::known(before.iter().all(|seal| seal.0 <= size), "short segment prefix")?;
    ensure(before.iter().all(|seal| seal.0 > 0), "incomplete kept segment")?;
    header.ok_or_else(|| bad(format!("the {what} is empty")))
}

/// The rows of the program that the judges of a long unit look at: every one but those of the screen, `frame` and `delivery`, which are
/// written for each picture that moves. Of these stay, in each launch,
/// - the frames that the solver had as pictures, with their confirmations, and the first frame that came after each on its surface;
/// - what stood on the screen at each press and each command: the last confirmation before it, with its frame;
/// - of each revision the first live frame after it was adopted, and the first confirmation of one, which show its result;
/// - of the revisions whose live frame was confirmed, each that is newer than all before.
///
/// No judge asks for another one, so it answers the same from these rows as from all (`tests.rs`, and each unit of the ES and EJ tests).
pub struct Kept<'a> {
    pictures: &'a BTreeSet<Key>,
    count: u64,
    rows: BTreeMap<u64, Value>,
    screens: BTreeMap<u64, Screen>,
}

/// A row with its place in the stream.
type Numbered = (u64, Value);

#[derive(Default)]
struct Screen {
    drawn: Window<Numbered>,
    /// The last confirmation, until a press or a command has kept it.
    last: Option<(Numbered, Key)>,
    /// The adopted revisions, and which of their first frames have stayed: the drawn one and the confirmed one.
    adopted: BTreeMap<u64, (u64, [bool; 2])>,
    newest: Option<u64>,
    /// The newest frame of each surface.
    surfaces: BTreeMap<[u64; 2], Key>,
}

impl<'a> Kept<'a> {
    pub fn new(pictures: &'a BTreeSet<Key>) -> Self {
        Self { pictures, count: 0, rows: BTreeMap::new(), screens: BTreeMap::new() }
    }

    pub fn add(&mut self, row: Value) {
        self.count += 1;
        let kind = string(&row, "kind").unwrap_or("");
        let (Ok(launch), "host") = (nat(&row, "launch"), string(&row, "from").unwrap_or("")) else {
            self.rows.insert(self.count, row);
            return
        };
        let screen = self.screens.entry(launch).or_default();
        let own = match kind {
            // A row without its place stays: whoever asks for it has to see that.
            "frame" => place(&row).ok().map(|key| screen.frame(self.count, &row, key, self.pictures)),
            "delivery" => place(&row).ok().map(|key| screen.delivery(self.count, &row, key, self.pictures)),
            "press" | "dispatch" => Some(screen.stood()).map(|own| [own, vec![(self.count, row.clone())]].concat()),
            "done" => {
                if let Ok(id) = nat(&row, "id") { screen.adopted.entry(id).or_insert((self.count, [false; 2])); }
                None
            }
            "stop" => {
                self.screens.remove(&launch);
                None
            }
            _ => None,
        };
        match own {
            Some(own) => self.rows.extend(own),
            None => _ = self.rows.insert(self.count, row),
        }
    }

    pub fn rows(self) -> Vec<Value> {
        self.rows.into_values().collect()
    }
}

/// The revision that a frame shows in a live view.
fn live(frame: &Value) -> Option<u64> {
    nat(frame, "actions").is_ok_and(|panes| panes & 1 == 1).then(|| nat(frame, "order").ok()).flatten()
}

impl Screen {
    fn frame(&mut self, count: u64, row: &Value, key: Key, pictures: &BTreeSet<Key>) -> Vec<Numbered> {
        let mut stays = pictures.contains(&key);
        let newest = self.surfaces.entry([key[0], key[1]]).or_insert([key[0], key[1], 0, 0]);
        if *newest < key {
            stays |= pictures.range(*newest..key).next().is_some();
            *newest = key;
        }
        if let Some((_, [drawn, _])) = live(row).and_then(|revision| self.adopted.get_mut(&revision)) {
            stays |= !std::mem::replace(drawn, true);
        }
        self.drawn.put(key, (count, row.clone()));
        if stays { vec![(count, row.clone())] } else { vec![] }
    }

    fn delivery(&mut self, count: u64, row: &Value, key: Key, pictures: &BTreeSet<Key>) -> Vec<Numbered> {
        self.last = Some(((count, row.clone()), key));
        let mut own = Vec::new();
        let frame = self.drawn.get(&key);
        if let Some((frame, revision)) = frame.and_then(|frame| Some((frame, live(&frame.1)?))) {
            let mut first = self.newest < Some(revision);
            self.newest = self.newest.max(Some(revision));
            if let Some((_, [_, confirmed])) = self.adopted.get_mut(&revision).filter(|own| own.0 < frame.0) {
                first |= !std::mem::replace(confirmed, true);
            }
            if first { own.push(frame.clone()) }
        }
        if !own.is_empty() || pictures.contains(&key) { own.push((count, row.clone())) }
        own
    }

    fn stood(&mut self) -> Vec<Numbered> {
        let Some((delivery, key)) = self.last.take() else { return vec![] };
        self.drawn.get(&key).cloned().into_iter().chain([delivery]).collect()
    }
}
