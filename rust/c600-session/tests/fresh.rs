//! The folder of a new session ([`c600_session::fresh`]) with every step of its making failed, cancelled, stopped for
//! good or raced, and with files of others in it.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use c600_session::command_store::SessionDisk;
use c600_session::fresh::{marked, resolved, watch, Fresh, Own, Step, UNFINISHED};
use c600_session::{refuse_unfinished, JournalStore};

const JOURNAL: &str = "journal";
/// The pieces of [`build`].
const PIECES: usize = 6;

struct Root(PathBuf);
impl Root {
    fn new(name: &str) -> Root {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fresh-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Root(root)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Everything below `dir`, by its path from there; a folder has no bytes.
fn tree(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(dir).unwrap().to_str().unwrap().replace('\\', "/");
            // A lock file that is held does not read; it is always empty.
            let bytes = if path.is_dir() { None } else { Some(fs::read(&path).unwrap_or_default()) };
            if bytes.is_none() {
                open.push(path);
            }
            found.insert(name, bytes);
        }
    }
    found
}

/// Keeps a session out of every other one's folder.
fn outside(folder: &Path) -> io::Result<()> {
    match resolved(folder)?.ancestors().skip(1).find(|dir| dir.join(JOURNAL).exists()) {
        Some(dir) => Err(io::Error::other(format!("`{}` is a session", dir.display()))),
        None => Ok(()),
    }
}

/// Makes a session in `folder` as its creators do, or cancels after `pieces` of it.
fn build(folder: &Path, pieces: usize) -> Result<(), String> {
    let text = |e: io::Error| e.to_string();
    let fresh = Fresh::start(folder, outside).map_err(text)?;
    let mut disk = fresh.disk();
    let mut store = None;
    let mut piece = |at: usize| match at {
        0 => fresh.folder("research"),
        1 => fresh.file("research/session", b"id"),
        2 => {
            store = Some(JournalStore::fresh(&fresh).map_err(|e| io::Error::other(e.detail))?);
            Ok(())
        }
        3 => disk.create("objects/aa", b"state").and_then(|()| disk.sync("objects/aa")),
        4 => disk.append(JOURNAL, b"frame").and_then(|()| disk.sync(JOURNAL)),
        _ => {
            let mut own = Own::default();
            own.folder(&folder.join("start"))?;
            own.file(&folder.join("start/journal"), b"copy")?;
            fresh.adopt(own)
        }
    };
    if let Err(e) = (0..pieces).try_for_each(&mut piece) {
        return Err(fresh.fail(e));
    }
    if pieces < PIECES {
        return Err(fresh.fail("cancelled"));
    }
    fresh.finish().map_err(text)
}

/// Another program's files, which arrive in the folder as it is now.
fn arrive(folder: &Path) {
    if folder.is_dir() {
        fs::write(folder.join("note.txt"), b"note").unwrap();
    }
    if folder.join("objects").is_dir() {
        fs::create_dir_all(folder.join("objects/theirs")).unwrap();
        fs::write(folder.join("objects/theirs/deep.txt"), b"deep").unwrap();
    }
}

/// Fails the `n`th step from now on, after `before`; a crash fails every later one as well, and takes nothing back.
fn fail_at(n: usize, crash: bool, mut before: impl FnMut() + 'static) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let seen = count.clone();
    watch(Some(Box::new(move |step, _| {
        if step != Step::Undo {
            seen.set(seen.get() + 1);
        }
        if step != Step::Undo && seen.get() == n {
            before();
        }
        if seen.get() == n && step != Step::Undo || crash && seen.get() >= n {
            return Err(io::Error::other("injected"));
        }
        Ok(())
    })));
    count
}

const WHOLE: [&str; 9] = [
    "journal",
    "lock",
    "objects",
    "objects/aa",
    "research",
    "research/session",
    "start",
    "start/journal",
    "unfinished",
];

#[test]
fn a_failure_or_a_cancel_at_every_step_takes_back_its_own_and_nothing_else() {
    let root = Root::new("failure");
    let folder = root.0.join("above/session");
    let mut steps = 0;
    for chosen in [false, true] {
        for n in 1.. {
            if chosen {
                fs::create_dir_all(&folder).unwrap();
            }
            let place = folder.clone();
            let count = fail_at(n, false, move || arrive(&place));
            let made = build(&folder, PIECES);
            watch(None);
            if count.get() < n {
                made.unwrap();
                steps = n - 1;
                break;
            }
            let why = made.unwrap_err();
            assert!(why.contains("injected"), "{n}: {why}");
            let left = tree(&root.0);
            let foreign = |name: &&String| name.ends_with(".txt") || name.ends_with("/theirs");
            let own: Vec<_> = left.keys().filter(|name| !foreign(name)).collect();
            if why.contains("was made, but its durability is not certain") {
                // The last sync: the session is there, whole.
                assert_eq!(count.get(), n);
                assert!(!marked(&folder).unwrap() && own.len() == WHOLE.len() - 1 + 2, "{own:?}");
            } else {
                // Of the folders only those stay that hold what others put there, and the one that was there before.
                let holds = |name: &str| left.keys().any(|other| other.starts_with(&format!("{name}/")));
                let given = |name: &str| chosen && ["above", "above/session"].contains(&name);
                assert!(own.iter().all(|name| holds(name) || given(name)), "{n}: {own:?}");
                assert_eq!(left.values().flatten().count(), left.keys().filter(|n| n.ends_with(".txt")).count());
                assert_eq!(why.contains("not taken back"), own.iter().any(|name| !given(name)), "{n}: {why}");
            }
            for (name, bytes) in &left {
                if name.ends_with(".txt") {
                    let word = if name.ends_with("deep.txt") { "deep" } else { "note" };
                    assert_eq!(bytes.as_deref(), Some(word.as_bytes()), "{n}: {name}");
                }
            }
            fs::remove_dir_all(root.0.join("above")).unwrap_or_default();
        }
        fs::remove_dir_all(root.0.join("above")).unwrap();
    }
    assert!(steps > 25, "{steps}");

    for pieces in 0..PIECES {
        assert_eq!(build(&folder, pieces), Err("cancelled".to_owned()));
        assert_eq!(tree(&root.0), BTreeMap::new());
    }
}

#[test]
fn a_crash_at_every_step_leaves_a_folder_that_everyone_refuses() {
    let root = Root::new("crash");
    let folder = root.0.join("above/session");
    let (mut refused, mut free) = (0, 0);
    for n in 1.. {
        let count = fail_at(n, true, || ());
        let made = build(&folder, PIECES);
        watch(None);
        if count.get() < n {
            made.unwrap();
            break;
        }
        made.unwrap_err();
        let left = tree(&root.0);
        if marked(&folder).unwrap() {
            refused += 1;
            let named = format!("a creation in `{}` was not finished", resolved(&folder).unwrap().display());
            for place in [folder.clone(), folder.join("inside/deeper")] {
                assert!(refuse_unfinished(&place).unwrap_err().to_string().contains(&named));
                let Err(new) = Fresh::start(&place, outside) else { panic!("{n}: a new session began") };
                assert!(new.to_string().contains(&named), "{new}");
            }
            let Err(old) = SessionDisk::existing(&folder) else { panic!("{n}: it opened") };
            assert!(old.detail.contains(&named), "{old:?}");
            assert!(tree(&root.0) == left, "{n}: a refusal wrote something");
        } else if left.contains_key("above/session/journal") {
            // Only the last sync did not come: the session exists.
            assert_eq!(left.len(), WHOLE.len() - 1 + 2);
            drop(SessionDisk::existing(&folder).unwrap());
        } else {
            // Nothing but empty folders: the place is free.
            free += 1;
            assert!(left.values().all(Option::is_none), "{n}: {left:?}");
            build(&folder, PIECES).unwrap();
        }
        fs::remove_dir_all(root.0.join("above")).unwrap_or_default();
    }
    assert!(refused > 25 && free > 2, "{refused} {free}");
}

#[test]
fn of_two_that_make_the_same_folder_one_wins() {
    let root = Root::new("race");
    let race = |a: &Path, b: &Path| {
        let gate = std::sync::Barrier::new(2);
        let one = |folder: &Path| {
            gate.wait();
            build(folder, PIECES)
        };
        std::thread::scope(|scope| {
            let (a, b) = (scope.spawn(|| one(a)), scope.spawn(|| one(b)));
            [a.join().unwrap(), b.join().unwrap()]
        })
    };
    for round in 0..60 {
        let folder = root.0.join(format!("{round}/above/session"));
        let won = race(&folder, &folder);
        assert_eq!(won.iter().filter(|made| made.is_ok()).count(), 1, "{won:?}");
        let left = tree(&folder);
        assert!(left.keys().map(String::as_str).eq(WHOLE.into_iter().filter(|name| *name != UNFINISHED)), "{left:?}");

        // One folder inside the other: never both.
        let (outer, inner) = (root.0.join(format!("{round}/outer")), root.0.join(format!("{round}/outer/a/b")));
        let won = race(&outer, &inner);
        assert!(won.iter().filter(|made| made.is_ok()).count() < 2);
        for (folder, made) in [&outer, &inner].into_iter().zip(&won) {
            assert_eq!(folder.join(JOURNAL).exists(), made.is_ok(), "{won:?}");
            assert!(!marked(folder).unwrap());
        }
    }
}

/// Two handles in one thread: the second comes at every step of the first, is refused and changes nothing.
#[test]
fn a_second_opener_at_every_step_is_refused_and_changes_nothing() {
    let root = Root::new("second");
    let folder = root.0.join("session");
    let (place, seen) = (folder.clone(), Rc::new(Cell::new(0)));
    let count = seen.clone();
    watch(Some(Box::new(move |_, _| {
        if marked(&place).unwrap() {
            let before = tree(&place);
            assert!(build(&place, PIECES).is_err());
            assert!(SessionDisk::existing(&place).is_err());
            assert!(tree(&place) == before);
            count.set(count.get() + 1);
        }
        Ok(())
    })));
    build(&folder, PIECES).unwrap();
    // And while it is taken back: as long as there is a journal, the lock is held.
    let refused = build(&root.0.join("other"), PIECES - 1);
    watch(None);
    assert!(refused.is_err() && seen.get() > 25, "{}", seen.get());
    assert!(!root.0.join("other").exists());
}

/// P8-27: the lock is held until the journal of a failed attempt, and all else but the mark, is gone.
#[test]
fn the_lock_outlives_everything_that_a_failed_attempt_takes_back() {
    let root = Root::new("lock");
    let folder = root.0.join("session");
    let (place, order) = (folder.clone(), Rc::new(std::cell::RefCell::new(Vec::new())));
    let seen = order.clone();
    watch(Some(Box::new(move |step, at| {
        if step == Step::Sync && at.ends_with(JOURNAL) {
            return Err(io::Error::other("no sync"));
        }
        if step == Step::Undo {
            let lock = fs::File::options().write(true).open(place.join("lock"));
            let free = lock.is_ok_and(|lock| lock.try_lock().is_ok());
            seen.borrow_mut().push((at.strip_prefix(&place).unwrap().to_str().unwrap().replace('\\', "/"), free));
        }
        Ok(())
    })));
    let why = build(&folder, PIECES).unwrap_err();
    watch(None);
    assert!(why.contains("no sync"), "{why}");
    let order = order.borrow();
    let (names, free): (Vec<_>, Vec<_>) = order.iter().map(|(name, free)| (name.as_str(), *free)).unzip();
    let last = ["journal", "research/session", "research", "objects"];
    assert_eq!(names[..2], ["objects/aa", "journal"]);
    assert_eq!(names[1..], [&last[..], &["lock", UNFINISHED, ""]].concat());
    assert_eq!(free, names.iter().map(|name| *name == "lock").collect::<Vec<_>>());
    assert!(!folder.exists());
}
