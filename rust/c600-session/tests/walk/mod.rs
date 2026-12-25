//! Walks through every step of a creation ([`c600_session::fresh`]) and disturbs it there in every way of [`CASES`]: the
//! step fails, the program stops, or another program or creator does something just before it. What must hold after
//! each run is the same for a solve, a practice copy, a research session and the copy of a solve beside it, so the
//! shell host's tests use this file too.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use c600_session::command_store::SessionDisk;
use c600_session::fresh::{watch, Fresh, Rules, Step};

/// A creation, by its place, to its end; or why it gave no open session.
pub type Make = Rc<dyn Fn(&Path) -> Result<(), String>>;

/// One kind of creation.
pub struct Walk<'a> {
    /// Makes everything as it is before a run.
    pub prepare: &'a dyn Fn(),
    /// The creation that is walked through.
    pub make: &'a dyn Fn() -> Result<(), String>,
    /// Another creator, which runs to its end at some step of the first.
    pub rival: Make,
    /// Opens the session at a place as a program would, and replays it.
    pub opens: &'a dyn Fn(&Path) -> Result<(), String>,
    /// Looks after each run at what must not have changed: the solve that was active before.
    pub still: &'a dyn Fn(&str),
    /// Whether a session of this kind may be in the folder of another one.
    pub nested: bool,
    /// How many steps of each kind the creation has. A step that is added later changes this.
    pub steps: &'a str,
    /// Which steps this walk takes, for several threads that share one: `(1, 3)` takes the second of every three.
    pub part: (usize, usize),
}

/// What happens at a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// The step fails.
    Fail,
    /// The program stops before the step: nothing more happens, and nothing is taken back.
    Stop,
    /// Another creation for the same place runs to its end; or the program stops right after that.
    Rival,
    RivalStop,
    /// The same for the folder above the place, and for one inside it.
    Above,
    AboveStop,
    Inside,
    InsideStop,
    /// Somebody puts files into the place; or a file in its stead.
    Place,
    PlaceFile,
    /// Somebody puts files into the folder that is being built.
    Build,
    /// Somebody replaces every file that the creation made in that folder by one of the same name.
    Replace,
    /// The rename works, and says that it failed.
    Lie,
}

pub const CASES: [Case; 13] = [
    Case::Fail,
    Case::Stop,
    Case::Rival,
    Case::RivalStop,
    Case::Above,
    Case::AboveStop,
    Case::Inside,
    Case::InsideStop,
    Case::Place,
    Case::PlaceFile,
    Case::Build,
    Case::Replace,
    Case::Lie,
];

/// What a run saw.
#[derive(Default)]
struct Seen {
    /// Each step, without those that take back or try again: `tests/fresh.rs` disturbs these.
    steps: Vec<Step>,
    /// Where the session was to be.
    place: PathBuf,
    /// The files of others and their bytes.
    foreign: Vec<(PathBuf, &'static [u8])>,
    /// What the other creator got.
    rival: Option<Result<(), String>>,
}

/// The folders in `parent` in which a creation was not finished.
pub fn unfinished(parent: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(parent) else { return Vec::new() };
    entries
        .map(|entry| entry.unwrap())
        .filter(|entry| {
            let name = entry.file_name().into_string().unwrap();
            name.starts_with('.') && name.ends_with(".new")
        })
        .map(|entry| entry.path())
        .collect()
}

/// Every file and folder below `dir` with its bytes; a folder, and a lock that is held, has none.
pub fn tree(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(&at).into_iter().flatten() {
            let path = entry.unwrap().path();
            let folder = path.symlink_metadata().unwrap().is_dir();
            found.insert(path.clone(), if folder { None } else { fs::read(&path).ok() });
            if folder {
                open.push(path);
            }
        }
    }
    found
}

/// The number of steps of each kind.
fn kinds(steps: &[Step]) -> String {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for step in steps {
        *kinds.entry(format!("{step:?}")).or_default() += 1;
    }
    kinds.iter().map(|(kind, count)| format!("{kind} {count}")).collect::<Vec<_>>().join(", ")
}

impl Walk<'_> {
    /// Runs the creation with `case` just before its step `at`, which is counted from 0.
    fn run(&self, case: Option<(Case, usize)>) -> (Result<(), String>, Rc<RefCell<Seen>>) {
        (self.prepare)();
        let seen = Rc::new(RefCell::new(Seen::default()));
        let (log, rival) = (seen.clone(), self.rival.clone());
        let mut stopped = false;
        watch(Some(Box::new(move |step, path| {
            let mut log = log.borrow_mut();
            let stop = || Err(io::Error::other("injected"));
            if stopped {
                return stop();
            }
            if matches!(step, Step::Undo | Step::Retry) {
                return Ok(());
            }
            if log.steps.is_empty() {
                // A creation begins with a look at its place. What came before belongs to something else.
                if step != Step::Check {
                    return Ok(());
                }
                log.place = path.to_owned();
            }
            log.steps.push(step);
            let Some((case, at)) = case else { return Ok(()) };
            if at + 1 != log.steps.len() {
                return Ok(());
            }
            let place = log.place.clone();
            let parent = place.parent().unwrap();
            let mut put = |at: PathBuf, bytes: &'static [u8]| {
                fs::create_dir_all(at.parent().unwrap()).unwrap();
                fs::write(&at, bytes).unwrap();
                log.foreign.push((at, bytes));
            };
            match case {
                Case::Fail => return stop(),
                Case::Stop => {
                    stopped = true;
                    return stop();
                }
                Case::Rival | Case::RivalStop => log.rival = Some(rival(&place)),
                Case::Above | Case::AboveStop => log.rival = Some(rival(parent)),
                Case::Inside | Case::InsideStop => log.rival = Some(rival(&place.join("inside"))),
                Case::Place => put(place.join("note.txt"), b"note"),
                Case::PlaceFile => {
                    // Only where nothing but the empty folder that the creation made is in its way.
                    let _ = fs::remove_dir(&place);
                    if !place.exists() {
                        put(place, b"in its stead");
                    }
                }
                Case::Build => {
                    for new in unfinished(parent) {
                        put(new.join("note.txt"), b"note");
                        if new.join("objects").is_dir() {
                            put(new.join("objects/theirs/deep.txt"), b"deep");
                        }
                    }
                }
                // Nobody looks between the comparison and the rename.
                Case::Replace if step == Step::Publish => {}
                Case::Replace => {
                    for (file, _) in unfinished(parent).iter().flat_map(|new| tree(new)) {
                        if file.is_file() {
                            fs::remove_file(&file).unwrap();
                            put(file, b"theirs");
                        }
                    }
                }
                Case::Lie => {
                    if step == Step::Publish {
                        fs::rename(&unfinished(parent)[0], &place).unwrap();
                        return stop();
                    }
                }
            }
            stopped = matches!(case, Case::RivalStop | Case::AboveStop | Case::InsideStop);
            Ok(())
        })));
        let made = (self.make)();
        watch(None);
        (made, seen)
    }

    /// Every case at every step of this part.
    pub fn walk(&self) {
        let (made, whole) = self.run(None);
        made.unwrap();
        assert_eq!(kinds(&whole.borrow().steps), self.steps);
        // To the first step that a run does not have: what is copied may grow from run to run, and its steps with it.
        for at in (self.part.0..).step_by(self.part.1) {
            for case in CASES {
                let (made, seen) = self.run(Some((case, at)));
                let seen = seen.borrow();
                let Some(step) = seen.steps.get(at) else {
                    assert!(case == CASES[0] && at >= whole.borrow().steps.len(), "{case:?} at step {at}: {made:?}");
                    return made.unwrap();
                };
                let what = format!("{case:?} at step {at} ({step:?}): {made:?}, {:?}", seen.rival);
                self.check(case, at, made, &seen, &what);
            }
        }
    }

    fn check(&self, case: Case, at: usize, made: Result<(), String>, seen: &Seen, what: &str) {
        let publishes = seen.steps[at] == Step::Publish;
        let published = seen.steps[..at].contains(&Step::Publish);
        let place = &seen.place;
        let parent = place.parent().unwrap();
        let session = |place: &Path| place.join("journal").exists();
        let stop = matches!(case, Case::Stop | Case::RivalStop | Case::AboveStop | Case::InsideStop);

        // The outcome is one of three, and it is true.
        let why = made.as_ref().err().map_or("", String::as_str);
        let stands = made.is_ok() || why.contains("was made, but it is not open");
        let uncertain = why.contains("it is not certain that the session");
        let theirs = matches!(case, Case::Rival | Case::RivalStop) && seen.rival == Some(Ok(()));
        assert_eq!(session(place), stands || uncertain || theirs, "{what}");
        assert!(!(stands && theirs), "{what}");
        assert_eq!(uncertain, case == Case::Lie && publishes, "{what}");
        match case {
            Case::Fail | Case::Stop => assert!(made.is_err() && stands == published, "{what}"),
            Case::Rival | Case::RivalStop => assert_eq!(theirs, !published, "{what}"),
            Case::Place => assert!(made.is_ok() == published, "{what}"),
            Case::Replace => assert_eq!(made.is_ok(), seen.foreign.is_empty(), "{what}"),
            Case::Lie => assert!(made.is_ok() != uncertain, "{what}"),
            _ => {}
        }

        // What others put there is as it was, or it moved with the folder.
        for (file, bytes) in &seen.foreign {
            let moved = unfinished(parent).into_iter().chain([place.clone()]).find_map(|folder| {
                let inner: PathBuf = file.strip_prefix(parent).unwrap().iter().skip(1).collect();
                fs::read(if inner.as_os_str().is_empty() { folder } else { folder.join(inner) }).ok()
            });
            assert_eq!(fs::read(file).ok().or(moved).as_deref(), Some(*bytes), "{what}: {}", file.display());
        }

        // Every session that stands is whole, and none is in one that does not admit it.
        let found: Vec<PathBuf> =
            [parent, place, &place.join("inside")].into_iter().filter(|p| session(p)).map(Path::to_owned).collect();
        for place in &found {
            (self.opens)(place).unwrap_or_else(|e| panic!("{what}: {}: {e}", place.display()));
        }
        // The folder above may be a session itself before the run: the solve that a copy is made of.
        let above = matches!(case, Case::Above | Case::AboveStop) && seen.rival == Some(Ok(()));
        let inside = matches!(case, Case::Inside | Case::InsideStop) && seen.rival == Some(Ok(()));
        assert!(self.nested || !(above || inside) || !stands, "{what}");

        // Nobody opens a folder that is being built, or was left so. Only a stop, or what others put there, leaves one.
        let left = unfinished(parent);
        for new in &left {
            let before = tree(new);
            assert!(stop || matches!(case, Case::Build | Case::Replace), "{what}: left behind");
            assert!(why.contains(new.to_str().unwrap()), "{what}: not named");
            for folder in [new.clone(), new.join("start"), new.join("deeper/inside")] {
                let refused = (self.opens)(&folder).unwrap_err();
                // One inside a session may be refused for that already.
                assert!(refused.contains("was not finished") || !folder.exists() || above, "{what}: {refused}");
                let begun = (self.rival)(&folder).unwrap_err();
                let named = begun.contains("was not finished") || begun.contains("is being built");
                assert!(named || above || !folder.parent().unwrap().exists(), "{what}: {begun}");
                assert!(SessionDisk::existing(&folder).is_err() && SessionDisk::read_only(&folder).is_err());
            }
            assert!(tree(new) == before, "{what}");
        }

        // After a stop the place is free, or a whole session stands there; what is left behind is named.
        if stop && !above && !inside {
            if session(place) {
                let refused = (self.rival)(place).unwrap_err();
                assert!(refused.contains("not empty"), "{what}: {refused}");
            } else {
                let rules = Rules { admit: |_| Ok(()), single: |_| Ok(()) };
                assert_eq!(Fresh::start(place, rules).unwrap().beside().len(), left.len(), "{what}");
                (self.rival)(place).unwrap_or_else(|e| panic!("{what}: {e}"));
                (self.opens)(place).unwrap_or_else(|e| panic!("{what}: {e}"));
            }
            assert_eq!(unfinished(parent), left, "{what}");
        }
        (self.still)(what);
    }
}
