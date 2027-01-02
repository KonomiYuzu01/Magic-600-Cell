//! The folder of a new session ([`c600_session::fresh`]) with every step of its making disturbed ([`walk`]), cancelled
//! or raced, and the opening of a session that somebody changes meanwhile.

mod walk;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use c600_command::Error;
use c600_session::command_store::SessionDisk;
use c600_session::fresh::{one_name, resolved, watch, Fresh, NotOpen, Rules, Step};
use c600_session::{admission, code, journal, refuse_unfinished, JournalStore};
use walk::{tree, unfinished, Walk};

const JOURNAL: &str = "journal";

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

/// Keeps a session out of every other one's folder.
const OUTSIDE: Rules = Rules {
    admit: |folder| {
        let refused = |why: String| Err(Error::new(code::PERSISTENCE_FORMAT, why));
        if let Err(e) = refuse_unfinished(folder) {
            return refused(e.to_string());
        }
        match resolved(folder).unwrap().ancestors().skip(1).find(|dir| dir.join(JOURNAL).exists()) {
            Some(dir) => refused(format!("`{}` is a session", dir.display())),
            None => Ok(()),
        }
    },
    single: one_name,
};

const PIECES: usize = 5;
const WHOLE: [&str; 8] = ["extra", "extra/part", "journal", "lock", "objects", "objects/aa", "start", "start/journal"];

/// Makes a session in `place` as its creators do and opens it, or cancels after `pieces` of it.
fn build(place: &Path, pieces: usize) -> Result<SessionDisk, NotOpen> {
    let fresh = Fresh::start(place, OUTSIDE).map_err(|e| NotOpen::Refused(e.to_string()))?;
    let mut disk = fresh.disk();
    let mut store = None;
    let mut piece = |at: usize| match at {
        0 => fresh.folder("extra").and_then(|()| fresh.file("extra/part", b"id")),
        1 => {
            store = Some(JournalStore::fresh(&fresh).map_err(|e| io::Error::other(e.detail))?);
            Ok(())
        }
        2 => disk.create("objects/aa", b"state").and_then(|()| disk.sync("objects/aa")),
        3 => disk.append(JOURNAL, &journal::frame(b"start")).and_then(|()| disk.sync(JOURNAL)),
        _ => fresh.folder("start").and_then(|()| fresh.file("start/journal", b"copy")),
    };
    let made = (0..pieces.min(PIECES)).try_for_each(&mut piece);
    drop((store, disk));
    if let Err(e) = made {
        return Err(NotOpen::Refused(fresh.fail(e)));
    }
    if pieces < PIECES {
        return Err(NotOpen::Refused(fresh.fail("cancelled")));
    }
    fresh.publish(|| if pieces == PIECES { Ok(()) } else { Err(io::Error::other("cancelled")) })?.open()
}

fn make(place: &Path) -> Result<(), String> {
    build(place, PIECES).map(drop).map_err(|e| e.to_string())
}

/// The names of what is in `dir`.
fn names(dir: &Path) -> Vec<String> {
    tree(dir).keys().map(|at| at.strip_prefix(dir).unwrap().to_str().unwrap().replace('\\', "/")).collect()
}

/// Rules 1 to 4, for a folder that the solver chose and for one that is not there, with the one above it.
#[test]
fn every_step_of_a_creation_can_fail_stop_or_meet_somebody_else() {
    let root = Root::new("walk");
    let place = root.0.join("above/session");
    for chosen in [false, true] {
        let walk = Walk {
            prepare: &|| {
                let _ = fs::remove_dir_all(root.0.join("above"));
                if chosen {
                    fs::create_dir_all(&place).unwrap();
                }
            },
            make: &|| make(&place),
            rival: Rc::new(make),
            opens: &|place| {
                let mut disk = SessionDisk::existing(place).map_err(|e| e.detail)?;
                let bytes = c600_session::disk::Disk::read(&mut disk, JOURNAL).unwrap().unwrap();
                assert_eq!(journal::scan(&bytes).payloads, [b"start"]);
                assert!(WHOLE.iter().all(|name| place.join(name).exists()));
                Ok(())
            },
            still: &|_| (),
            nested: false,
            // The folder above is made and synced only when it is missing.
            steps: if chosen {
                "Barrier 5, Check 4, File 5, Folder 5, Open 1, Publish 1, Sync 6, Write 5"
            } else {
                "Barrier 6, Check 4, File 5, Folder 6, Open 1, Publish 1, Sync 6, Write 5"
            },
            part: (0, 1),
        };
        walk.walk();
    }
}

/// Rule 4: what stands above the place is looked at three times. A session arrives there by files, as from a program that
/// syncs folders: right before each look it is seen by that look, and the first two end the attempt at its start.
#[test]
fn a_session_that_arrives_above_is_seen_by_each_look() {
    let root = Root::new("above");
    for look in 1..=3 {
        let above = root.0.join(look.to_string());
        fs::create_dir(&above).unwrap();
        let (place, at, looks) = (above.join("session"), above.clone(), Rc::new(Cell::new(0)));
        let (seen, looked) = (looks.clone(), place.clone());
        watch(Some(Box::new(move |step, path| {
            if step == Step::Check && path == looked {
                seen.set(seen.get() + 1);
                if seen.get() == look {
                    fs::write(at.join(JOURNAL), b"theirs")?;
                }
            }
            Ok(())
        })));
        let started = Fresh::start(&place, OUTSIDE);
        assert_eq!(started.is_err(), look < 3, "look {look}");
        let why = match started {
            Ok(fresh) => fresh.publish(|| Ok(())).err().unwrap().to_string(),
            Err(why) => why.to_string(),
        };
        watch(None);
        assert!(why.contains("is a session") && looks.get() == look, "look {look}: {why}");
        assert_eq!(names(&above), [JOURNAL]);
    }
}

#[test]
fn a_cancel_after_every_piece_takes_everything_back() {
    let root = Root::new("cancel");
    // The last one is cancelled right before the rename.
    for pieces in (0..PIECES).chain([PIECES + 1]) {
        let Err(NotOpen::Refused(why)) = build(&root.0.join("above/session"), pieces) else { panic!("{pieces}") };
        assert_eq!(why, "cancelled");
        assert_eq!(tree(&root.0), BTreeMap::new());
    }
}

/// P8-50, P8-64: the same at every step in which a cancelled creation is taken back. What is not its own stays, and
/// what stays is named, is opened by nobody and is not in the way of the next creation.
#[test]
fn every_step_of_taking_back_can_fail_stop_or_meet_somebody_else() {
    for what in ["fail", "stop", "add", "replace"] {
        for n in 0.. {
            let root = Root::new(&format!("back-{what}-{n}"));
            let above = root.0.join("above");
            let undone = Rc::new(Cell::new(0));
            let foreign = Rc::new(RefCell::new(Vec::new()));
            let (seen, put, parent) = (undone.clone(), foreign.clone(), above.clone());
            watch(Some(Box::new(move |step, _| {
                if step != Step::Undo {
                    return Ok(());
                }
                seen.set(seen.get() + 1);
                let now = seen.get() == n + 1;
                if what == "stop" && seen.get() > n || what == "fail" && now {
                    return Err(io::Error::other("injected"));
                }
                for new in unfinished(&parent).iter().filter(|_| now) {
                    let theirs = match what {
                        "add" => vec![new.join("note.txt")],
                        "replace" => tree(new).into_keys().filter(|at| at.is_file()).collect(),
                        _ => Vec::new(),
                    };
                    for at in theirs {
                        let _ = fs::remove_file(&at);
                        fs::write(&at, b"theirs").unwrap();
                        put.borrow_mut().push(at);
                    }
                }
                Ok(())
            })));
            let made = build(&above.join("session"), PIECES - 1);
            watch(None);
            let Err(NotOpen::Refused(why)) = made else { panic!("{what} {n}") };
            let left = unfinished(&above);
            assert!(why.starts_with("cancelled"), "{why}");
            assert_eq!(why == "cancelled", tree(&root.0).is_empty(), "{what} {n}: {why}");
            for at in foreign.borrow().iter() {
                assert_eq!(fs::read(at).unwrap(), b"theirs", "{what} {n}: {why}");
            }
            for new in &left {
                assert!(why.contains(new.to_str().unwrap()), "{what} {n}: {why}");
                assert!(SessionDisk::existing(new).err().unwrap().detail.contains("was not finished"));
            }
            // Whoever finds the folder changed before anything went leaves all of it.
            if n == 0 && what != "stop" && what != "fail" {
                assert!(["extra/part", JOURNAL, "lock", "objects/aa"].iter().all(|at| left[0].join(at).exists()));
            }
            make(&above.join("session")).unwrap();
            if undone.get() <= n {
                assert!(n > 5 && why == "cancelled", "{what}: {n}");
                break;
            }
        }
    }
}

#[test]
fn of_two_that_make_the_same_folder_one_wins() {
    let root = Root::new("race");
    let race = |a: &Path, b: &Path| {
        let gate = std::sync::Barrier::new(2);
        let one = |folder: &Path| {
            gate.wait();
            make(folder)
        };
        std::thread::scope(|scope| {
            let (a, b) = (scope.spawn(|| one(a)), scope.spawn(|| one(b)));
            [a.join().unwrap(), b.join().unwrap()]
        })
    };
    for round in 0..60 {
        let above = root.0.join(format!("{round}/above"));
        let won = race(&above.join("session"), &above.join("session"));
        assert_eq!(won.iter().filter(|made| made.is_ok()).count(), 1, "{won:?}");
        assert_eq!(names(&above.join("session")), WHOLE);
        assert_eq!(unfinished(&above), [] as [PathBuf; 0]);

        // One folder inside the other: never both.
        let (outer, inner) = (root.0.join(format!("{round}/outer")), root.0.join(format!("{round}/outer/a/b")));
        let won = race(&outer, &inner);
        assert!(won.iter().filter(|made| made.is_ok()).count() < 2);
        for (folder, made) in [&outer, &inner].into_iter().zip(&won) {
            assert_eq!(folder.join(JOURNAL).exists(), made.is_ok(), "{won:?}");
        }
    }
}

/// P8-49: a second opener comes at every step of a creation, and at every step in which a cancelled one is taken back.
/// The folder that it tries is the one that is really there, and what it saw is counted for each.
#[test]
fn a_second_opener_at_every_step_is_refused_and_changes_nothing() {
    let root = Root::new("second");
    for (name, pieces) in [("whole", PIECES), ("cancelled", PIECES - 1)] {
        let parent = root.0.join(name);
        // While it is made, and while it is taken back; each with a whole journal in it.
        let seen = Rc::new(RefCell::new([0, 0]));
        let (count, place) = (seen.clone(), parent.clone());
        watch(Some(Box::new(move |step, _| {
            for new in unfinished(&place) {
                let before = tree(&new);
                let refused = |why: String| assert!(why.contains("was not finished"), "{why}");
                refused(SessionDisk::existing(&new).err().unwrap().detail);
                refused(SessionDisk::read_only(&new).err().unwrap().detail);
                refused(make(&new.join("inside")).unwrap_err());
                assert!(make(&new).unwrap_err().contains("is being built"));
                assert!(tree(&new) == before);
                if before.get(&new.join(JOURNAL)).is_some_and(|bytes| bytes.as_ref().is_some_and(|b| !b.is_empty())) {
                    count.borrow_mut()[usize::from(step == Step::Undo)] += 1;
                }
            }
            Ok(())
        })));
        let made = build(&parent.join("session"), pieces);
        watch(None);
        assert_eq!(made.is_ok(), pieces == PIECES);
        assert_eq!(unfinished(&parent), [] as [PathBuf; 0]);
        let [making, taking_back] = *seen.borrow();
        assert!(making >= if pieces == PIECES { 12 } else { 1 }, "{name}: {making}");
        assert_eq!(taking_back >= 1, pieces < PIECES, "{name}: {taking_back}");
    }
}

/// Rule 3: which names and marks tell that a creation was not finished, and that they do so for everything below.
#[test]
fn a_folder_that_is_being_built_is_known_by_its_name_or_by_an_earlier_mark() {
    let root = Root::new("names");
    for (name, builds) in [
        (".solve.12-3.new", true),
        (".a.b c.1-1.new", true),
        ("..1-1.new", false),
        (".solve.12-3.New2", false),
        ("solve.12-3.new", false),
        (".solve.12-.new", false),
        (".solve.12-3-4.new", false),
        (".solve.1a-3.new", false),
        (".solve.new", false),
    ] {
        let folder = root.0.join(name);
        for place in [folder.clone(), folder.join("in/it")] {
            assert_eq!(refuse_unfinished(&place).is_err(), builds, "{}", place.display());
            assert_eq!(make(&place).is_err(), builds, "{}", place.display());
            let _ = fs::remove_dir_all(&folder);
        }
    }
    for mark in ["unfinished", "creating"] {
        let folder = root.0.join(format!("old-{mark}"));
        make(&folder).unwrap();
        // A folder with that name is no mark.
        fs::create_dir(folder.join(mark)).unwrap();
        drop(SessionDisk::existing(&folder).unwrap());
        fs::remove_dir(folder.join(mark)).unwrap();
        fs::write(folder.join(mark), []).unwrap();
        let before = tree(&root.0);
        for place in [folder.clone(), folder.join("in/it")] {
            assert!(refuse_unfinished(&place).unwrap_err().to_string().contains("was not finished"));
            assert!(make(&place).unwrap_err().contains("was not finished"));
        }
        assert!(SessionDisk::existing(&folder).err().unwrap().detail.contains("was not finished"));
        assert!(SessionDisk::read_only(&folder).err().unwrap().detail.contains("was not finished"));
        assert!(tree(&root.0) == before);
    }
}

/// P8-45, and rule 5: an opener looks again under the lock, and an opening creates nothing.
#[test]
fn what_changes_while_a_session_is_opened_is_seen_and_nothing_is_made() {
    let root = Root::new("open");
    let folder = root.0.join("session");
    let open = |change: fn(&Path)| {
        let _ = fs::remove_dir_all(&folder);
        make(&folder).unwrap();
        let after = Rc::new(RefCell::new(BTreeMap::new()));
        let (place, seen) = (folder.clone(), after.clone());
        watch(Some(Box::new(move |step, _| {
            assert_eq!(step, Step::Open);
            change(&place);
            *seen.borrow_mut() = tree(&place);
            Ok(())
        })));
        let opened = SessionDisk::existing(&folder).map(drop);
        watch(None);
        assert!(tree(&folder) == *after.borrow(), "an opening made something");
        opened.map_err(|e| (e.code, e.detail))
    };
    open(|_| ()).unwrap();
    for mark in [
        |at: &Path| fs::write(at.join("unfinished"), []).unwrap(),
        |at: &Path| fs::write(at.join("creating"), []).unwrap(),
    ] {
        assert!(open(mark).unwrap_err().1.contains("was not finished"));
    }
    assert_eq!(open(|at| fs::remove_file(at.join("lock")).unwrap()).unwrap_err().0, code::SESSION_LOCKED);
    open(|at| fs::remove_file(at.join(JOURNAL)).unwrap()).unwrap_err();
    open(|at| fs::remove_dir_all(at.join("objects")).unwrap()).unwrap_err();
    open(|at| fs::remove_dir_all(at).unwrap()).unwrap_err();

    // An open session whose journal goes away does not make another one.
    make(&root.0.join("later")).unwrap();
    let mut disk = SessionDisk::existing(&root.0.join("later")).unwrap();
    fs::remove_file(root.0.join("later/journal")).unwrap();
    assert!(c600_session::disk::Disk::append(&mut disk, JOURNAL, b"x").is_err());
    assert!(!root.0.join("later/journal").exists());
}

/// Rule 5: the creator does not open what somebody else opened first and changed, or still has open.
#[test]
fn a_session_that_somebody_else_took_first_stands_and_is_not_opened() {
    let root = Root::new("first");
    for (n, (change, why)) in [
        (0, "session_locked"),
        (1, "another program changed `journal`"),
        (2, "another program changed `extra/part`"),
        (3, "another program changed `start/journal`"),
        (4, "another program made `objects/theirs`"),
    ]
    .into_iter()
    .enumerate()
    {
        let place = root.0.join(n.to_string());
        let held = Rc::new(Cell::new(None));
        let (at, other) = (place.clone(), held.clone());
        watch(Some(Box::new(move |step, _| {
            // The first step after the rename.
            if step == Step::Barrier && at.join(JOURNAL).exists() {
                let mut disk = SessionDisk::existing(&at).unwrap();
                match change {
                    0 => other.set(Some(disk)),
                    1 => c600_session::disk::Disk::append(&mut disk, JOURNAL, &journal::frame(b"more")).unwrap(),
                    2 => fs::write(at.join("extra/part"), b"another").unwrap(),
                    4 => fs::create_dir(at.join("objects/theirs")).unwrap(),
                    _ => fs::remove_file(at.join("start/journal")).unwrap(),
                }
            }
            Ok(())
        })));
        let made = build(&place, PIECES);
        watch(None);
        let Err(NotOpen::Published(told)) = made else { panic!("{n}") };
        assert!(told.contains(&place.display().to_string()) && told.contains(why), "{told}");
        // A code stands in front of the sentence and never in it.
        let front = if n == 0 { "KN4:busy.session_locked: the session in `" } else { "the session in `" };
        assert!(told.starts_with(front) && told.matches("KN4:").count() == usize::from(n == 0), "{told}");
        drop(held.take());
        assert!(SessionDisk::existing(&place).is_ok());
    }
}

/// A disk of the new session that is still in use, or a file that is still open, refuses the publication.
#[test]
fn a_session_is_not_published_while_a_part_of_it_is_in_use() {
    let root = Root::new("use");
    let fresh = Fresh::start(&root.0.join("disk"), OUTSIDE).unwrap();
    let disk = fresh.disk();
    let Err(NotOpen::Refused(why)) = fresh.publish(|| Ok(())) else { panic!() };
    assert!(why.contains("still in use"), "{why}");
    drop(disk);
    assert_eq!(tree(&root.0), BTreeMap::new());

    // Windows refuses to rename a folder with an open file, for as long as it is tried; it works once that is closed. Each
    // try looks at the place again (P8-64).
    #[cfg(windows)]
    for (closes, meanwhile, why) in [
        (false, "nothing", ""),
        (true, "nothing", ""),
        (false, "a failure", "injected"),
        (true, "a session above", "is a session"),
        (true, "a file in its stead", "is not a plain folder"),
        (true, "files in it", "not empty"),
    ] {
        let above = root.0.join("above");
        fs::create_dir(&above).unwrap();
        let place = above.join("file");
        let fresh = Fresh::start(&place, OUTSIDE).unwrap();
        fresh.file("part", b"part").unwrap();
        let open = Rc::new(Cell::new(None));
        let (file, new, at, tries) = (open.clone(), above.clone(), place.clone(), Rc::new(Cell::new(0)));
        let tried = tries.clone();
        watch(Some(Box::new(move |step, _| {
            if step == Step::Publish {
                file.set(Some(fs::File::open(unfinished(&new)[0].join("part")).unwrap()));
            }
            if step == Step::Retry {
                tried.set(tried.get() + 1);
                if closes {
                    drop(file.take());
                }
                match meanwhile {
                    "a failure" => return Err(io::Error::other("injected")),
                    "a session above" => fs::write(new.join(JOURNAL), b"theirs").unwrap(),
                    "a file in its stead" => {
                        fs::remove_dir(&at).unwrap();
                        fs::write(&at, b"theirs").unwrap();
                    }
                    "files in it" => fs::write(at.join("note.txt"), b"theirs").unwrap(),
                    _ => {}
                }
            }
            Ok(())
        })));
        let published = fresh.publish(|| Ok(()));
        watch(None);
        drop(open.take());
        assert!(tries.get() > 0);
        let made = closes && why.is_empty();
        let told = published.err().map(|e| e.to_string());
        assert_eq!(told.is_none(), made, "{meanwhile}: {told:?}");
        assert!(told.unwrap_or_default().contains(why), "{meanwhile}");
        assert_eq!(place.join("part").exists(), made, "{meanwhile}");
        assert_eq!(unfinished(&above), [] as [PathBuf; 0], "{meanwhile}");
        let theirs: Vec<Vec<u8>> = tree(&above).into_values().flatten().filter(|bytes| bytes == b"theirs").collect();
        assert_eq!(theirs.len(), usize::from(closes && !why.is_empty()), "{meanwhile}");
        fs::remove_dir_all(&above).unwrap();
    }
}

/// Rule 3, P8-53: research anywhere in a solve, and an own folder of it that is a link, keep every opener out, also one
/// that comes after the creator.
#[test]
fn a_solve_with_research_or_a_link_in_it_is_opened_by_nobody() {
    let root = Root::new("mixed");
    let place = root.0.join("solve");
    make(&place).unwrap();
    let refused = |what: &str| {
        let before = tree(&root.0);
        let codes = [SessionDisk::existing(&place).err(), SessionDisk::read_only(&place).err()]
            .map(|e| e.unwrap_or_else(|| panic!("{what}: opened")).code);
        assert!(tree(&root.0) == before, "{what}");
        assert_eq!(codes[0], codes[1]);
        codes[0]
    };
    for inner in ["", "objects/theirs", "start", "recovery-1/objects", "notes/deeper"] {
        let research = place.join(inner).join("research");
        fs::create_dir_all(&research).unwrap();
        fs::write(research.join("session"), b"theirs").unwrap();
        assert_eq!(refused(inner), "LG3:capability.grant_mismatch");
        fs::remove_dir_all(&research).unwrap();
        SessionDisk::existing(&place).unwrap();
    }
    #[cfg(windows)]
    for own in ["start", "previous", "recovery-2"] {
        let (at, aside) = (place.join(own), root.0.join("aside"));
        let there = at.exists();
        if there {
            fs::rename(&at, &aside).unwrap();
        } else {
            fs::create_dir(&aside).unwrap();
        }
        let link = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", at.to_str().unwrap(), aside.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        assert_eq!(refused(own), code::PERSISTENCE_FORMAT);
        fs::remove_dir(&at).unwrap();
        if there {
            fs::rename(&aside, &at).unwrap();
        } else {
            fs::remove_dir(&aside).unwrap();
        }
        SessionDisk::existing(&place).unwrap();
    }
}

/// Rule 3, P8-53: a folder that cannot be listed is an error, for the creator's opening and for every later one.
#[cfg(windows)]
#[test]
fn a_folder_of_a_session_that_does_not_read_is_an_error() {
    // Nobody may list the folder; its files still open by their names. "S-1-1-0" is everyone.
    fn closed(folder: &Path, on: bool) {
        let how: &[&str] = if on { &["/deny", "*S-1-1-0:(RD)"] } else { &["/remove:d", "*S-1-1-0"] };
        let done = std::process::Command::new("icacls").arg(folder).args(how).output().unwrap();
        assert!(done.status.success(), "{done:?}");
        assert_eq!(fs::read_dir(folder).is_err(), on);
    }
    let root = Root::new("unread");
    let place = root.0.join("solve");
    let start = place.join("start");
    let at = start.clone();
    watch(Some(Box::new(move |step, _| {
        if step == Step::Open {
            closed(&at, true);
        }
        Ok(())
    })));
    let made = build(&place, PIECES);
    watch(None);
    let later = SessionDisk::existing(&place).map(drop);
    closed(&start, false);
    let Err(NotOpen::Published(why)) = made else { panic!("the creator opened it") };
    assert!(why.contains("was made, but it is not open"), "{why}");
    let why = later.unwrap_err().detail;
    assert!(why.contains("start") && why.contains("does not read"), "{why}");
    SessionDisk::existing(&place).unwrap();
}

/// Rule 3, P8-54: a research session writes into its own folders, so none of them is a link.
#[test]
fn a_research_session_has_no_link_among_its_folders() {
    let root = Root::new("redirected");
    let (session, elsewhere) = (root.0.join("research-session"), root.0.join("elsewhere"));
    fs::create_dir(&elsewhere).unwrap();
    for own in ["objects", "research", "research/files", "research/occurrences"] {
        fs::create_dir_all(session.join(own)).unwrap();
    }
    admission::research(&session).unwrap();
    for own in ["research/files", "research/occurrences", "research", "objects"] {
        let at = session.join(own);
        fs::remove_dir_all(&at).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&elsewhere, &at).unwrap();
        #[cfg(windows)]
        {
            let (at, to) = (at.to_str().unwrap().replace('/', "\\"), elsewhere.to_str().unwrap());
            let link = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &at, to]).output().unwrap();
            assert!(link.status.success(), "{link:?}");
        }
        assert!(admission::research(&session).unwrap_err().detail.contains("is not a plain folder"), "{own}");
        let _ = fs::remove_dir(&at).or_else(|_| fs::remove_file(&at));
        fs::create_dir(&at).unwrap();
        admission::research(&session).unwrap();
    }
    assert_eq!(names(&elsewhere), [] as [String; 0]);
}

/// Rule 1: only a missing folder or a plain empty one is a place.
#[test]
fn a_file_a_link_and_a_full_folder_are_no_place() {
    let root = Root::new("place");
    fs::write(root.0.join("file"), b"mine").unwrap();
    fs::create_dir_all(root.0.join("full/empty")).unwrap();
    let before = tree(&root.0);
    assert!(make(&root.0.join("file")).unwrap_err().contains("is not a plain folder"));
    assert!(make(&root.0.join("full")).unwrap_err().contains("not empty"));
    assert!(tree(&root.0) == before);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.0.join("full/empty"), root.0.join("link")).unwrap();
        assert!(make(&root.0.join("link")).unwrap_err().contains("is not a plain folder"));
        assert_eq!(names(&root.0.join("full")), ["empty"]);
    }
    #[cfg(windows)]
    {
        let (junction, empty) = (root.0.join("junction"), root.0.join("full").join("empty"));
        let link = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", junction.to_str().unwrap(), empty.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        let before = tree(&root.0);
        assert!(make(&junction).unwrap_err().contains("is not a plain folder"));
        // One that takes the place of the folder while the session is built.
        let place = root.0.join("place");
        let (from, to) = (junction.clone(), place.clone());
        watch(Some(Box::new(move |step, _| {
            if step == Step::Publish {
                fs::remove_dir(&to)?;
                fs::rename(&from, &to)?;
            }
            Ok(())
        })));
        let made = make(&place);
        watch(None);
        let why = made.unwrap_err();
        assert!(why.contains("is not a plain folder") && why.contains("it is a link now"), "{why}");
        assert_eq!(names(&root.0.join("full")), ["empty"]);
        fs::rename(&place, &junction).unwrap();
        assert!(tree(&root.0) == before);
    }
}

/// Nothing writes in place into a file that may have another name: an object that is there with other bytes is replaced.
#[test]
fn an_object_that_has_another_name_keeps_its_bytes_there() {
    use c600_session::disk::{Disk, FsDisk};
    let root = Root::new("linked");
    let mut disk = FsDisk::new(&root.0.join("store")).unwrap();
    let (object, outside) = (root.0.join("store/objects/aa"), root.0.join("outside"));
    fs::write(&outside, b"mine").unwrap();
    fs::hard_link(&outside, &object).unwrap();
    disk.create("objects/aa", b"state").unwrap();
    assert_eq!((fs::read(&outside).unwrap(), fs::read(&object).unwrap()), (b"mine".to_vec(), b"state".to_vec()));
    // One that is right already stays the file that it is.
    fs::remove_file(&outside).unwrap();
    fs::hard_link(&object, &outside).unwrap();
    disk.create("objects/aa", b"state").unwrap();
    fs::write(&outside, b"other").unwrap();
    assert_eq!(fs::read(&object).unwrap(), b"other");
}
