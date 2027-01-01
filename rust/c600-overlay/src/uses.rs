//! What the solver did with the lessons beside passing them (K2, wiring round 2, W9; draft): which skills they used in solves
//! of their own, how often, and what they made in the practice copies. It belongs to the solver's settings on this computer
//! and lies beside the marks ([`crate::marks`]), never in a solve.
//!
//! - **What it holds** ([`USES`]): the levels whose skill was `used`, the `shares`, each as how many times out of how many,
//!   what was `made` in the practice copy of a level when it was passed, and the `open` solves. Names and shares are only
//!   added. What a level's copy made is replaced when the level is passed again with something made in it.
//! - **The open solves.** An [`Opening`] names the solve and its epoch, which is drawn at random for each opening, and up to
//!   which action it was read. What was read and where the reading stands change in one write. So after a program that was
//!   killed the next opening of that solve reads the rest of that epoch, each action once, and nothing that was done on
//!   another computer or before this program opened the solve. An opening that ended leaves no entry.
//! - **Reading and writing** is that of [`crate::lasting`]. What could not be written stays known while the program runs, is
//!   tried again at the next look, and [`Uses::fault`] says so until it is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use c600_kernel::json::{self, Value};

use crate::lasting::{look, write, Content, Hook, Look, Name};

/// The file.
pub const USES: &str = "lesson-uses.json";
/// The lock of a write.
pub const USES_LOCK: &str = "lesson-uses.lock";
/// The openings without an end that are kept, the newest of them: those of programs that were killed in solves that nobody
/// opened again.
const OPEN: usize = 64;
/// What one level keeps of what was made in its copy.
const MADE: usize = 64;
/// So many actions behind the last write, the next ones are written, so that a kill leaves little to be read again.
const FAR: u64 = 100;
/// The longest name that is kept, in characters.
const NAME: usize = 100;

/// A thing that the solver made in a practice copy: what kind it is, and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub kind: String,
    pub name: String,
}

/// An opening of a solve of the solver's own, and the newest action in it that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub session: String,
    pub epoch: u64,
    pub read: u64,
}

impl Opening {
    fn is(&self, other: &Opening) -> bool {
        (&self.session, self.epoch) == (&other.session, other.epoch)
    }
}

/// How many times, and out of how many.
pub type Share = (u64, u64);

/// What the file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub used: BTreeSet<String>,
    pub shares: BTreeMap<String, Share>,
    pub made: BTreeMap<String, Vec<Made>>,
    pub open: Vec<Opening>,
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn number(value: &Value) -> Option<u64> {
    u64::try_from(value.as_i64()?).ok()
}

/// The values of exactly these fields.
fn exactly<'a, const N: usize>(value: &'a Value, names: [&str; N]) -> Option<[&'a Value; N]> {
    let fields = value.as_object().filter(|fields| fields.len() == N)?;
    let mut read = names.map(|name| fields.get(name));
    read.iter().all(Option::is_some).then(|| std::array::from_fn(|at| read[at].take().expect("it is there")))
}

fn made(value: &Value) -> Option<Made> {
    let [kind, name] = exactly(value, ["kind", "name"])?;
    Some(Made { kind: kind.as_str()?.to_owned(), name: name.as_str()?.to_owned() })
}

fn share(value: &Value) -> Option<Share> {
    let [of, times] = exactly(value, ["of", "times"])?;
    Some((number(times)?, number(of)?))
}

fn opening(value: &Value) -> Option<Opening> {
    let [epoch, read, session] = exactly(value, ["epoch", "read", "session"])?;
    Some(Opening { session: session.as_str()?.to_owned(), epoch: number(epoch)?, read: number(read)? })
}

fn each<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Vec<T>> {
    value.as_array()?.iter().map(read).collect()
}

fn named<T>(value: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<BTreeMap<String, T>> {
    value.as_object()?.iter().map(|(name, value)| Some((name.clone(), read(value)?))).collect()
}

impl Content for Held {
    const NAME: Name = Name {
        file: USES,
        lock: USES_LOCK,
        stem: "lesson-uses",
        temp: "uses",
        format: "magic600-lesson-uses",
        version: 1,
    };

    fn read(fields: &[(&str, &Value)]) -> Option<Held> {
        let [("made", things), ("open", open), ("shares", shares), ("used", used)] = fields else { return None };
        Some(Held {
            used: each(used, |name| Some(name.as_str()?.to_owned()))?.into_iter().collect(),
            shares: named(shares, share)?,
            made: named(things, |things| each(things, made))?,
            open: each(open, opening)?,
        })
    }

    fn fields(&self) -> Vec<(&'static str, Value)> {
        let int = |number: u64| Value::Int(i64::try_from(number).unwrap_or(i64::MAX));
        let made = |made: &Made| json::object([("kind", text(&made.kind)), ("name", text(&made.name))]);
        let things =
            |(level, things): (&String, &Vec<Made>)| (level.clone(), Value::Array(things.iter().map(made).collect()));
        let share = |(level, &(times, of)): (&String, &Share)| {
            (level.clone(), json::object([("of", int(of)), ("times", int(times))]))
        };
        let open = |open: &Opening| {
            json::object([("epoch", int(open.epoch)), ("read", int(open.read)), ("session", text(&open.session))])
        };
        vec![
            ("made", Value::Object(self.made.iter().map(things).collect())),
            ("open", Value::Array(self.open.iter().map(open).collect())),
            ("shares", Value::Object(self.shares.iter().map(share).collect())),
            ("used", Value::Array(self.used.iter().map(|level| text(level)).collect())),
        ]
    }
}

/// What is not in the file yet.
#[derive(Default)]
struct Waiting {
    used: BTreeSet<String>,
    shares: BTreeMap<String, Share>,
    made: BTreeMap<String, Vec<Made>>,
    /// The openings that were read to their end.
    ended: Vec<Opening>,
}

/// What the lessons know beside the marks, as this program knows it.
#[derive(Default)]
pub struct Uses {
    folder: Option<PathBuf>,
    held: Held,
    waiting: Waiting,
    /// The opening of the solve that stands open here.
    open: Option<Opening>,
    /// Up to which of its actions was read at the last try to write.
    tried: u64,
    fault: Option<String>,
    line: Option<String>,
}

impl Waiting {
    /// Adds all of it to what stands in the file, with the opening that stands.
    fn add(&self, open: Option<&Opening>, all: &mut Held) {
        all.used.extend(self.used.iter().cloned());
        for (level, (times, of)) in &self.shares {
            let share = all.shares.entry(level.clone()).or_default();
            let times = share.0.saturating_add(*times);
            // A turn that was counted in a file which is gone can still be taken back.
            *share = (times, share.1.saturating_add(*of).max(times));
        }
        all.made.extend(self.made.iter().map(|(level, things)| (level.clone(), things.clone())));
        all.open.retain(|stands| !self.ended.iter().any(|ended| ended.is(stands)));
        // In its place, so that two programs do not change the order of their openings by turns.
        match (open, all.open.iter_mut().find(|stands| open.is_some_and(|open| open.is(stands)))) {
            (Some(open), Some(stands)) => stands.read = open.read,
            (open, _) => all.open.extend(open.cloned()),
        }
        let old = all.open.len().saturating_sub(OPEN);
        all.open.drain(..old);
    }
}

impl Uses {
    /// The file lies in `folder` from now on. What is known before is brought there at the next look.
    pub fn keep_in(&mut self, folder: &Path) {
        self.folder = Some(folder.to_owned());
    }

    /// All of it, what other program windows added among it. What is not in the file yet is written now.
    pub fn held(&mut self) -> Held {
        self.settle(&mut |_| Ok(()));
        self.stands()
    }

    /// The file as it was read last, with what waits here.
    fn stands(&self) -> Held {
        let mut all = self.held.clone();
        self.waiting.add(self.open.as_ref(), &mut all);
        all
    }

    /// The levels whose skill was used, as far as this program knows without a look at the file.
    pub fn known(&self) -> BTreeSet<String> {
        self.held.used.union(&self.waiting.used).cloned().collect()
    }

    /// The opening of the solve that stands open here.
    pub fn open(&self) -> Option<&Opening> {
        self.open.as_ref()
    }

    /// The openings of the solve `session` that have no end: a program that had it open was killed. Whoever asks reads what
    /// they left and gives each one back to [`Uses::begin`].
    pub fn left(&mut self, session: &str) -> Vec<Opening> {
        self.held().open.into_iter().filter(|open| open.session == session).collect()
    }

    /// The solve of `open` stands open here from now on, and the openings `left` were read to their end.
    pub fn begin(&mut self, open: Opening, left: Vec<Opening>) {
        self.end_of(left);
        self.open = Some(open);
        self.settle(&mut |_| Ok(()));
    }

    /// What the actions up to `read` of the open solve say: the levels whose skill they use, and what they add to the shares.
    /// A level that is new is written at once. A share waits for the next write, at most [`FAR`] actions, and after a kill it
    /// is read again.
    pub fn read(&mut self, read: u64, used: BTreeSet<String>, shares: BTreeMap<String, Share>) {
        if let Some(open) = &mut self.open {
            open.read = read;
        }
        let new = !used.is_subset(&self.known());
        self.count(used, shares);
        // From the last try and not from the last write: a file that cannot be written is not tried at each action.
        if new || read >= self.tried.saturating_add(FAR) {
            self.settle(&mut |_| Ok(()));
        }
    }

    /// Adds what a left opening says ([`Uses::left`]).
    pub fn count(&mut self, used: BTreeSet<String>, shares: BTreeMap<String, Share>) {
        self.waiting.used.extend(used);
        for (level, (times, of)) in shares {
            let share = self.waiting.shares.entry(level).or_default();
            *share = (share.0 + times, share.1 + of);
        }
    }

    /// The open solve is closed, and everything in it was read.
    pub fn end(&mut self) {
        let open = self.open.take();
        self.end_of(open);
        self.settle(&mut |_| Ok(()));
    }

    /// The open solve went without an end, and what is in it behind the last look was not read. Its next opening reads it.
    pub fn lose(&mut self) {
        self.settle(&mut |_| Ok(()));
        self.open = None;
    }

    fn end_of(&mut self, left: impl IntoIterator<Item = Opening>) {
        self.waiting.ended.extend(left);
    }

    /// What the solver made in the practice copy of `level`, which they passed. A copy in which nothing was made keeps what
    /// an earlier one of the level made.
    pub fn made(&mut self, level: &str, things: Vec<Made>) {
        if things.is_empty() {
            return;
        }
        let short = |made: Made| Made { kind: made.kind, name: made.name.chars().take(NAME).collect() };
        self.waiting.made.insert(level.to_owned(), things.into_iter().take(MADE).map(short).collect());
        self.settle(&mut |_| Ok(()));
    }

    /// Why what is known here does not last, or none while it does. [`Uses::held`] tries again.
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// The line that the program says once about a damaged file.
    pub fn take_line(&mut self) -> Option<String> {
        self.line.take()
    }

    fn settle(&mut self, hook: Hook) {
        self.tried = self.open.as_ref().map_or(0, |open| open.read);
        let Some(folder) = &self.folder else {
            self.fault = Some("the folder of your settings is not open".to_owned());
            return;
        };
        self.fault = None;
        let all = |mut stand: Held| {
            self.waiting.add(self.open.as_ref(), &mut stand);
            stand
        };
        let stand = match look::<Held>(folder) {
            Look::Whole(stand) if all(stand.clone()) == stand => stand,
            Look::None if all(self.held.clone()) == Held::default() => Held::default(),
            Look::Kept(why) => {
                self.fault = Some(why);
                return;
            }
            Look::None | Look::Whole(_) | Look::Damaged => {
                let add = |stand: &mut Held| self.waiting.add(self.open.as_ref(), stand);
                match write(folder, &self.held, add, hook) {
                    Ok((stand, aside)) => {
                        let line = |name| {
                            format!("The list of what you used of the lessons is damaged. It was kept as {name}.")
                        };
                        self.line = aside.map(line).or(self.line.take());
                        stand
                    }
                    Err(why) => {
                        self.fault = Some(why);
                        return;
                    }
                }
            }
        };
        (self.held, self.waiting) = (stand, Waiting::default());
    }
}

/// What must never happen (W9.md, M13 to M15 and M18, as far as the file is concerned): a mark that is lost or a share that
/// is counted twice, by another window, by a stop at any step of a write or by a damaged file; a solve that leaves an entry
/// after its end; a later version, or a file that does not read at the moment, overwritten; something that is said to last
/// and does not.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{self, ErrorKind};

    use super::*;
    use crate::file::FolderLock;
    use crate::lasting::WriteStep;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("c600-uses-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }

        fn uses(&self) -> Uses {
            let mut uses = Uses::default();
            uses.keep_in(&self.0);
            uses
        }

        fn file(&self) -> PathBuf {
            self.0.join(USES)
        }

        fn bytes(&self) -> Vec<u8> {
            fs::read(self.file()).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn opening(session: &str, epoch: u64, read: u64) -> Opening {
        Opening { session: session.to_owned(), epoch, read }
    }

    fn levels(levels: &[&str]) -> BTreeSet<String> {
        levels.iter().map(|level| level.to_string()).collect()
    }

    fn shares(level: &str, times: u64, of: u64) -> BTreeMap<String, Share> {
        BTreeMap::from([(level.to_owned(), (times, of))])
    }

    fn a_macro(name: &str) -> Vec<Made> {
        vec![Made { kind: "macro".to_owned(), name: name.to_owned() }]
    }

    #[test]
    fn a_solve_that_was_only_opened_leaves_the_file_as_it_was() {
        let folder = Folder::new("only-opened");
        let mut uses = folder.uses();
        assert!(uses.held() == Held::default() && !folder.0.exists(), "a look at nothing writes nothing");
        uses.begin(opening("s", 7, 3), vec![]);
        uses.read(3, levels(&["LV7"]), shares("LV6", 1, 4));
        uses.end();
        let before = folder.bytes();
        let mut later = folder.uses();
        later.begin(opening("s", 8, 3), vec![]);
        assert_eq!(later.held().open, [opening("s", 8, 3)]);
        later.end();
        assert_eq!(folder.bytes(), before);
    }

    #[test]
    fn two_windows_keep_what_the_other_one_added() {
        let folder = Folder::new("two");
        let (mut one, mut two) = (folder.uses(), folder.uses());
        one.begin(opening("a", 11, 0), vec![]);
        two.begin(opening("b", 12, 0), vec![]);
        one.read(5, levels(&["LV7"]), shares("LV2", 1, 3));
        two.read(9, levels(&["LV14"]), shares("LV2", 2, 4));
        two.made("LV7", a_macro("star"));
        for held in [one.held(), two.held(), folder.uses().held()] {
            assert_eq!(held.used, levels(&["LV14", "LV7"]));
            assert_eq!(held.shares, shares("LV2", 3, 7));
            assert_eq!(held.made["LV7"], a_macro("star"));
            assert_eq!(held.open, [opening("a", 11, 5), opening("b", 12, 9)]);
        }
        let before = fs::metadata(folder.file()).unwrap().modified().unwrap();
        one.held();
        two.held();
        one.read(5, levels(&["LV14"]), BTreeMap::new());
        assert_eq!(fs::metadata(folder.file()).unwrap().modified().unwrap(), before, "nothing new writes nothing");
        one.end();
        two.end();
        assert!(folder.uses().held().open.is_empty());
    }

    /// A copied folder has the solve of its original, and both can be open at once, each in a window of its own.
    #[test]
    fn an_opening_ends_alone() {
        let folder = Folder::new("alone");
        let all = [opening("s", 7, 1), opening("s", 8, 2), opening("t", 7, 3)];
        let mut windows = all.clone().map(|open| {
            let mut uses = folder.uses();
            uses.begin(open, vec![]);
            uses
        });
        assert_eq!(folder.uses().held().open, all);
        windows[0].end();
        assert_eq!(folder.uses().held().open, all[1..]);
    }

    /// The solve went without an end. Its entry stays as far as it was read, whatever is opened next.
    #[test]
    fn a_lost_solve_is_read_to_its_end_later() {
        let folder = Folder::new("lost");
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 2), vec![]);
        uses.read(4, BTreeSet::new(), shares("LV2", 0, 2));
        uses.lose();
        assert!(uses.open().is_none());
        uses.begin(opening("t", 9, 1), vec![]);
        uses.end();
        let held = folder.uses().held();
        assert_eq!((held.open, held.shares), (vec![opening("s", 7, 4)], shares("LV2", 0, 2)));
    }

    /// A program that is killed leaves no more than some of its actions to be read, however long it ran.
    #[test]
    fn what_is_left_to_read_has_an_end() {
        let folder = Folder::new("far");
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 2), vec![]);
        uses.read(1 + FAR, BTreeSet::new(), shares("LV2", 0, 1));
        assert_eq!(folder.uses().left("s"), [opening("s", 7, 2)]);
        uses.read(2 + FAR, BTreeSet::new(), shares("LV2", 0, 1));
        assert_eq!(folder.uses().left("s"), [opening("s", 7, 2 + FAR)]);
        assert_eq!(folder.uses().held().shares, shares("LV2", 0, 2));
    }

    /// A file that cannot be written is tried again after as many actions, and not at each one.
    #[test]
    fn a_fault_is_not_met_at_every_action() {
        let folder = Folder::new("again");
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 2), vec![]);
        let good = fs::read(folder.file()).unwrap();
        fs::write(folder.file(), br#"{"format":"magic600-lesson-uses","version":2}"#).unwrap();
        uses.read(2 + FAR, BTreeSet::new(), shares("LV2", 0, 1));
        assert!(uses.fault().is_some());
        fs::write(folder.file(), &good).unwrap();
        uses.read(1 + 2 * FAR, BTreeSet::new(), shares("LV2", 0, 1));
        assert_eq!(fs::read(folder.file()).unwrap(), good);
        uses.read(2 + 2 * FAR, BTreeSet::new(), shares("LV2", 0, 1));
        assert!(uses.fault().is_none());
        assert_eq!(folder.uses().held().shares, shares("LV2", 0, 3));
    }

    /// A share waits for the next write. After a kill the opening says from where it is read again.
    #[test]
    fn a_killed_program_says_how_far_it_read() {
        let folder = Folder::new("killed");
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 2), vec![]);
        uses.read(4, BTreeSet::new(), shares("LV2", 0, 2));
        uses.held();
        uses.read(9, BTreeSet::new(), shares("LV2", 1, 1));
        drop(uses);
        let mut later = folder.uses();
        assert!(later.left("other").is_empty());
        assert_eq!(later.left("s"), [opening("s", 7, 4)]);
        assert_eq!(later.held().shares, shares("LV2", 0, 2));
        later.count(levels(&["LV10"]), shares("LV2", 1, 1));
        later.begin(opening("s", 8, 9), vec![opening("s", 7, 4)]);
        let held = folder.uses().held();
        assert_eq!((held.open, held.shares), (vec![opening("s", 8, 9)], shares("LV2", 1, 3)));
        assert_eq!(held.used, levels(&["LV10"]));
    }

    /// A stop at each step leaves the old content or the new one, each share is counted once, and the next look mends it.
    #[test]
    fn a_write_that_fails_loses_nothing_and_counts_nothing_twice() {
        use WriteStep::*;
        for step in [MakeFolder, Lock, WriteTemp, Publish, SyncFolder] {
            let folder = Folder::new(&format!("{step:?}"));
            let mut uses = folder.uses();
            uses.begin(opening("s", 7, 0), vec![]);
            uses.read(1, levels(&["LV7"]), shares("LV2", 1, 1));
            uses.count(levels(&["LV8"]), shares("LV2", 1, 2));
            uses.open.as_mut().unwrap().read = 3;
            uses.settle(&mut |at| if at == step { Err(io::Error::from(ErrorKind::StorageFull)) } else { Ok(()) });
            let (old, new) =
                ((levels(&["LV7"]), shares("LV2", 1, 1), 1), (levels(&["LV7", "LV8"]), shares("LV2", 2, 3), 3));
            let stand = |held: Held| (held.used, held.shares, held.open[0].read);
            assert_eq!(stand(folder.uses().held()), if step == SyncFolder { new.clone() } else { old }, "{step:?}");
            assert_eq!(uses.fault().is_some(), step != SyncFolder, "{step:?}");
            let files = fs::read_dir(&folder.0).unwrap().map(|entry| entry.unwrap().path());
            assert!(!files.into_iter().any(|file| file.extension().unwrap() == "tmp"), "{step:?}");
            assert_eq!((stand(uses.held()), uses.fault()), (new.clone(), None));
            assert_eq!(stand(folder.uses().held()), new);
        }
    }

    #[test]
    fn a_damaged_or_missing_file_gets_back_what_is_known_here() {
        let folder = Folder::new("damaged");
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 0), vec![]);
        uses.read(4, levels(&["LV7"]), shares("LV2", 1, 2));
        uses.made("LV7", a_macro("star"));
        let whole = folder.bytes();
        let odd = [&whole[..whole.len() / 2], b"", br#"{"format":"magic600-lesson-uses","used":[],"version":1}"#];
        for (n, bytes) in odd.iter().enumerate() {
            fs::write(folder.file(), bytes).unwrap();
            assert_eq!(uses.held().used, levels(&["LV7"]));
            let aside = format!("lesson-uses.set-aside-{}.json", n + 1);
            assert!(uses.take_line().unwrap().contains(&aside) && uses.take_line().is_none());
            assert_eq!(fs::read(folder.0.join(aside)).unwrap(), *bytes);
            assert_eq!(folder.bytes(), whole);
        }
        fs::remove_file(folder.file()).unwrap();
        uses.held();
        assert_eq!(folder.bytes(), whole);
    }

    #[test]
    fn a_later_version_and_a_locked_file_stay_as_they_are_and_it_is_said() {
        let folder = Folder::new("later");
        folder.uses().made("LV7", a_macro("star"));
        let mine = folder.bytes();
        let later = br#"{"format":"magic600-lesson-uses","used":{"LV7":"gold"},"version":2}"#;
        fs::write(folder.file(), later).unwrap();
        let mut uses = folder.uses();
        uses.begin(opening("s", 7, 0), vec![]);
        uses.read(1, levels(&["LV8"]), BTreeMap::new());
        assert!(uses.fault().unwrap().contains("later version"));
        assert_eq!((uses.held().used, folder.bytes()), (levels(&["LV8"]), later.to_vec()));
        fs::write(folder.file(), mine).unwrap();
        let held = FolderLock::try_acquire(&folder.0, USES_LOCK).unwrap();
        assert_eq!(uses.held().used, levels(&["LV8"]));
        assert_eq!(uses.fault(), Some("another program window holds its lock"));
        drop(held);
        assert_eq!((uses.held().made["LV7"].clone(), uses.fault()), (a_macro("star"), None));
        assert_eq!(folder.uses().held().used, levels(&["LV8"]));
    }

    #[test]
    fn a_copy_without_things_keeps_the_earlier_ones_and_nothing_grows_without_end() {
        let folder = Folder::new("made");
        let mut uses = folder.uses();
        uses.made("LV7", a_macro("star"));
        uses.made("LV7", vec![]);
        assert_eq!(uses.held().made["LV7"], a_macro("star"));
        uses.made("LV7", a_macro(&"x".repeat(500)).into_iter().cycle().take(500).collect());
        let things = uses.held().made["LV7"].clone();
        assert!(things.len() == MADE && things.iter().all(|made| made.name.len() == NAME));
        for epoch in 0..OPEN as u64 + 3 {
            folder.uses().begin(opening(&format!("s{epoch}"), epoch + 2, 0), vec![]);
        }
        let open = folder.uses().held().open;
        assert_eq!((open.len(), open[0].epoch), (OPEN, 5));
    }

    /// The program is killed, its file is thrown away, and then a turn is taken back whose twist only that file counted.
    #[test]
    fn a_share_never_has_more_times_than_there_were() {
        let folder = Folder::new("more");
        folder.uses().count(BTreeSet::new(), BTreeMap::new());
        let mut uses = folder.uses();
        uses.count(BTreeSet::new(), shares("LV2", 1, 0));
        assert_eq!(uses.held().shares, shares("LV2", 1, 1));
    }
}
