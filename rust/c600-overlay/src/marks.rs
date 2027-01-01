//! The levels that the solver passed (K2, wiring round 2, W9; draft). They belong to the solver's settings and lie beside
//! the overlay, never in a solve: a passed level stays passed when its practice copy is gone and when the program starts
//! again.
//!
//! - **What it holds** ([`MARKS`]): the names of the passed levels. Marks are only added. A name that this version does not
//!   know stays.
//! - **Reading** is a look at the whole small file each time, so that two program windows see each other's marks.
//! - **Writing** is on the caller's thread, under [`MARKS_LOCK`]: the file is read again, what this program knows is added,
//!   and a synced temporary file takes its place by one rename. So two windows lose nothing of each other, and a crash
//!   leaves the old marks or the new ones.
//! - **What could not be written** stays known while the program runs, is tried again at the next look, and
//!   [`Marks::fault`] says so until it is written.
//! - **A damaged file** is set aside beside a new one, and the solver is told once. One that does not read at the moment,
//!   and one of a later version, stays as it is.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_platform::sync_directory;

use crate::file::{create_temp, over, read, set_aside_locked, write_and_sync, FolderLock};
use crate::read::Reason;

/// The file of the marks.
pub const MARKS: &str = "lesson-marks.json";
/// The lock of a write.
pub const MARKS_LOCK: &str = "lesson-marks.lock";
const STEM: &str = "lesson-marks";
const FORMAT: &str = "magic600-lesson-marks";
const VERSION: i64 = 1;
/// How long a write waits for the lock. The caller may be the one that draws, and the next look tries again.
const PATIENCE: Duration = Duration::from_millis(200);
const STEP: Duration = Duration::from_millis(5);

enum Look {
    None,
    Whole(BTreeSet<String>),
    Damaged,
    /// Nothing may be written over it, and this is why.
    Kept(String),
}

fn look(path: &Path) -> Look {
    match read(path) {
        Ok(None) => Look::None,
        Ok(Some(bytes)) => parse(&bytes),
        Err(fault) if fault.reason == Reason::Unreadable => Look::Kept(format!("it cannot be read: {}", fault.message)),
        Err(_) => Look::Damaged,
    }
}

fn parse(bytes: &[u8]) -> Look {
    let Ok(file) = json::parse(bytes) else { return Look::Damaged };
    let version = file.get("version").and_then(Value::as_i64);
    if file.get("format").and_then(Value::as_str) != Some(FORMAT) || version.is_none_or(|version| version < VERSION) {
        return Look::Damaged;
    }
    if version > Some(VERSION) {
        return Look::Kept("it is from a later version of the program".to_owned());
    }
    let passed =
        file.as_object().filter(|fields| fields.len() == 3).and_then(|fields| fields.get("passed")?.as_array());
    let names = passed.and_then(|names| names.iter().map(|name| name.as_str().map(str::to_owned)).collect());
    names.map_or(Look::Damaged, Look::Whole)
}

fn text(passed: &BTreeSet<String>) -> String {
    let passed = passed.iter().map(|level| Value::String(level.clone())).collect();
    let fields = [
        ("format", Value::String(FORMAT.to_owned())),
        ("passed", Value::Array(passed)),
        ("version", Value::Int(VERSION)),
    ];
    json::object(fields).canonical()
}

/// The steps of a write, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteStep {
    MakeFolder,
    Lock,
    SetAside,
    WriteTemp,
    /// The one moment at which the new marks are there.
    Publish,
    SyncFolder,
}

type Hook<'a> = &'a mut dyn FnMut(WriteStep) -> io::Result<()>;

/// Adds `passed` to the marks in `folder`. Gives all that stand there then, and the new name of a damaged file.
fn write(folder: &Path, passed: &BTreeSet<String>, hook: Hook) -> Result<(BTreeSet<String>, Option<String>), String> {
    let path = folder.join(MARKS);
    let failed = |error: io::Error| error.kind().to_string();
    hook(WriteStep::MakeFolder).and_then(|()| fs::create_dir_all(folder)).map_err(failed)?;
    let deadline = Instant::now() + PATIENCE;
    hook(WriteStep::Lock).map_err(failed)?;
    let _guard = loop {
        match FolderLock::try_acquire(folder, MARKS_LOCK) {
            Ok(guard) => break guard,
            Err(error) if over(folder, deadline) => {
                let busy = error.kind() == ErrorKind::WouldBlock;
                return Err(if busy { "another program window holds its lock".to_owned() } else { failed(error) });
            }
            Err(_) => thread::sleep(STEP),
        }
    };
    let (mut all, aside) = match look(&path) {
        Look::None => (BTreeSet::new(), None),
        Look::Whole(stand) if passed.is_subset(&stand) => return Ok((stand, None)),
        Look::Whole(stand) => (stand, None),
        Look::Kept(why) => return Err(why),
        Look::Damaged => {
            hook(WriteStep::SetAside).map_err(failed)?;
            let aside = set_aside_locked(folder, MARKS, STEM, &mut |_| Ok(()));
            (BTreeSet::new(), Some(aside.ok_or("the damaged one could not be renamed")?))
        }
    };
    all.extend(passed.iter().cloned());
    let mut temp = create_temp(folder, "marks").map_err(failed)?;
    hook(WriteStep::WriteTemp).map_err(failed)?;
    write_and_sync(&mut temp, text(&all).as_bytes()).map_err(failed)?;
    hook(WriteStep::Publish).and_then(|()| temp.persist_as(&path)).map_err(failed)?;
    // The marks are there. That the folder did not sync only means that a power cut may take the new ones back.
    let _ = hook(WriteStep::SyncFolder).and_then(|()| sync_directory(folder));
    Ok((all, aside))
}

/// The passed levels as this program knows them.
#[derive(Default)]
pub struct Marks {
    folder: Option<PathBuf>,
    passed: BTreeSet<String>,
    fault: Option<String>,
    line: Option<String>,
}

impl Marks {
    /// The marks lie in `folder` from now on. What was passed before is brought there at the next look.
    pub fn keep_in(&mut self, folder: &Path) {
        self.folder = Some(folder.to_owned());
    }

    /// All passed levels, those of other program windows among them. What is not in the file yet is written now.
    pub fn passed(&mut self) -> &BTreeSet<String> {
        self.settle(&mut |_| Ok(()));
        &self.passed
    }

    /// The solver passed `level`.
    pub fn pass(&mut self, level: &str) {
        self.passed.insert(level.to_owned());
        self.settle(&mut |_| Ok(()));
    }

    /// Why the marks that are known here do not last, or none while they do. [`Marks::passed`] tries again.
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// The line that the program says once about a damaged file.
    pub fn take_line(&mut self) -> Option<String> {
        self.line.take()
    }

    fn settle(&mut self, hook: Hook) {
        let Some(folder) = &self.folder else {
            self.fault = Some("the folder of your settings is not open".to_owned());
            return;
        };
        self.fault = None;
        let stand = match look(&folder.join(MARKS)) {
            Look::Whole(stand) if self.passed.is_subset(&stand) => stand,
            Look::None if self.passed.is_empty() => return,
            Look::Kept(why) => {
                self.fault = Some(why);
                return;
            }
            Look::None | Look::Whole(_) | Look::Damaged => match write(folder, &self.passed, hook) {
                Ok((stand, aside)) => {
                    if let Some(name) = aside {
                        self.line = Some(format!("The list of your passed levels is damaged. It was kept as {name}."));
                    }
                    stand
                }
                Err(why) => {
                    self.fault = Some(why);
                    return;
                }
            },
        };
        self.passed.extend(stand);
    }
}

/// What must never happen: a mark that is lost, by another window, by a crash or by a damaged file; a file of a later
/// version or one that does not read at the moment overwritten; a mark that is said to last and does not.
#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("c600-marks-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }

        fn marks(&self) -> Marks {
            let mut marks = Marks::default();
            marks.keep_in(&self.0);
            marks
        }

        fn file(&self) -> PathBuf {
            self.0.join(MARKS)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(passed: &BTreeSet<String>) -> Vec<&str> {
        passed.iter().map(String::as_str).collect()
    }

    #[test]
    fn marks_last_and_two_windows_keep_each_others() {
        let folder = Folder::new("last");
        let (mut one, mut two) = (folder.marks(), folder.marks());
        assert!(one.passed().is_empty() && !folder.0.exists(), "a look at no marks writes nothing");
        two.passed();
        one.pass("LV1");
        two.pass("LV3");
        assert_eq!((one.fault(), two.fault()), (None, None));
        assert_eq!(names(one.passed()), ["LV1", "LV3"]);
        assert_eq!(names(two.passed()), ["LV1", "LV3"]);
        let before = fs::metadata(folder.file()).unwrap().modified().unwrap();
        one.pass("LV1");
        assert_eq!(fs::metadata(folder.file()).unwrap().modified().unwrap(), before, "nothing new writes nothing");
        drop((one, two));
        assert_eq!(names(folder.marks().passed()), ["LV1", "LV3"]);
    }

    #[test]
    fn a_mark_before_the_settings_are_open_is_brought_there() {
        let folder = Folder::new("early");
        let mut marks = Marks::default();
        marks.pass("LV2");
        assert!(marks.fault().is_some());
        marks.keep_in(&folder.0);
        assert_eq!((names(marks.passed()), names(folder.marks().passed())), (vec!["LV2"], vec!["LV2"]));
        assert_eq!(marks.fault(), None);
    }

    /// A stop at each step leaves the old marks or the new ones, says what did not last, and the next look mends it.
    #[test]
    fn a_write_that_fails_loses_no_mark_and_says_so() {
        use WriteStep::*;
        for step in [MakeFolder, Lock, WriteTemp, Publish, SyncFolder] {
            let folder = Folder::new(&format!("{step:?}"));
            folder.marks().pass("LV1");
            let mut marks = folder.marks();
            marks.passed.insert("LV2".to_owned());
            marks.settle(&mut |at| if at == step { Err(io::Error::from(ErrorKind::StorageFull)) } else { Ok(()) });
            let stand = if step == SyncFolder { vec!["LV1", "LV2"] } else { vec!["LV1"] };
            assert_eq!(names(folder.marks().passed()), stand, "{step:?}");
            assert_eq!(marks.fault().is_some(), step != SyncFolder, "{step:?}");
            let left =
                fs::read_dir(&folder.0).unwrap().filter(|e| e.as_ref().unwrap().path().extension().unwrap() == "tmp");
            assert_eq!(left.count(), 0, "{step:?}");
            assert_eq!(
                (names(marks.passed()), names(folder.marks().passed())),
                (vec!["LV1", "LV2"], vec!["LV1", "LV2"])
            );
            assert_eq!(marks.fault(), None);
        }
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_what_is_known_here_stays() {
        let folder = Folder::new("damaged");
        let mut marks = folder.marks();
        marks.pass("LV1");
        let whole = fs::read(folder.file()).unwrap();
        for (n, bytes) in
            [&whole[..whole.len() / 2], b"", br#"{"format":"another","passed":[],"version":1}"#].iter().enumerate()
        {
            fs::write(folder.file(), bytes).unwrap();
            assert_eq!(names(marks.passed()), ["LV1"]);
            let aside = format!("lesson-marks.set-aside-{}.json", n + 1);
            assert!(marks.take_line().unwrap().contains(&aside) && marks.take_line().is_none());
            assert_eq!(fs::read(folder.0.join(aside)).unwrap(), *bytes);
            assert_eq!(fs::read(folder.file()).unwrap(), whole);
        }
    }

    #[test]
    fn a_later_version_and_one_that_does_not_read_stay_as_they_are() {
        let folder = Folder::new("later");
        folder.marks().pass("LV1");
        let later = br#"{"format":"magic600-lesson-marks","passed":{"LV1":"gold"},"version":2}"#;
        fs::write(folder.file(), later).unwrap();
        let mut marks = folder.marks();
        marks.pass("LV2");
        assert!(marks.fault().unwrap().contains("later version"));
        assert_eq!((names(marks.passed()), fs::read(folder.file()).unwrap()), (vec!["LV2"], later.to_vec()));
        // A folder in the file's place cannot be read as a file.
        fs::remove_file(folder.file()).unwrap();
        fs::create_dir(folder.file()).unwrap();
        marks.pass("LV3");
        assert!(marks.fault().is_some() && folder.file().is_dir());
        fs::remove_dir(folder.file()).unwrap();
        assert_eq!(names(marks.passed()), ["LV2", "LV3"]);
        assert_eq!(names(folder.marks().passed()), ["LV2", "LV3"]);
    }

    #[test]
    fn a_lock_that_another_window_holds_is_waited_for_and_then_told() {
        let folder = Folder::new("lock");
        folder.marks().pass("LV1");
        let held = FolderLock::try_acquire(&folder.0, MARKS_LOCK).unwrap();
        let mut marks = folder.marks();
        marks.pass("LV2");
        assert_eq!(marks.fault(), Some("another program window holds its lock"));
        drop(held);
        assert_eq!(names(marks.passed()), ["LV1", "LV2"]);
        assert_eq!(marks.fault(), None);
    }
}
