//! The solve that a plain start opens again (K2 gap package 18, part 3): what must never happen. A window of the program is a
//! host over the folder of the solves, and a start is its first request. The program that dies is a process of its own,
//! which this one ends while it stands where the test wants it.

#[path = "../clock/mod.rs"]
pub mod clock;

use super::*;
use c600_shell_host::lifecycle::{m6h_lifecycle_start, m6h_lifecycle_take, OpeningStep, Watch};
use c600_shell_host::results::{m6h_job_cancel, M6H_JOB_OPENING};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

const NOTE: &str = "last.json";
/// More polls than a solve needs to have been shown.
const SHOWN: usize = 40;

impl Desk {
    /// Another window of the program, over the same solves.
    fn window(&self) -> Desk {
        let (host, shim) = window();
        Desk { host, shim, root: self.root.clone(), looks: 0, _one: None }
    }

    /// What a plain start asks for: the opening's number and the name of its solve, `None` where there is none to open, or
    /// why it opens nothing.
    fn begins(&self) -> Result<Option<(u64, String)>, String> {
        let args = json::object([("last", Value::Bool(true)), ("menu", menu())]);
        let request = json::object([("row", text("session.resume")), ("args", args)]).canonical();
        let mut job = 99;
        match unsafe { m6h_lifecycle_start(self.host, request.as_ptr(), request.len(), &mut job) } {
            M6H_OK => {
                let name = field(&self.answer(), "last").as_str().map(str::to_owned);
                assert_eq!(name.is_some(), job != 0, "a solve is named and not opened");
                Ok(name.map(|name| (job, name)))
            }
            _ => {
                assert_eq!(job, 0);
                Err(self.error())
            }
        }
    }

    /// Takes the opening over once it stands, as the window does: it asks in each frame.
    fn takes(&self, job: u64) -> Result<String, String> {
        loop {
            self.pump(1);
            if unsafe { m6h_lifecycle_take(self.host, job) } == M6H_OK {
                return Ok(name(&self.answer()));
            }
            let why = self.error();
            if !why.starts_with("KN7:busy.lane_full") {
                return Err(why);
            }
        }
    }

    /// A whole start: the name of the solve that stands open then, or why there is none.
    fn starts(&self) -> Result<Option<String>, String> {
        self.begins()?.map(|(job, _)| self.takes(job)).transpose()
    }

    fn pump(&self, times: usize) {
        for _ in 0..times {
            assert_eq!(unsafe { m6h_pump(self.host) }, M6H_OK, "{}", self.error());
        }
    }

    /// Opens the solve in `folder` as the list does, and shows it.
    fn opens(&self, folder: &Path) {
        self.row("session.resume", json::object([("session", text(folder.to_str().unwrap())), ("menu", menu())]));
        self.pump(SHOWN);
    }

    fn stops(&self, job: u64) {
        assert_eq!(unsafe { m6h_job_cancel(self.host, M6H_JOB_OPENING, job, &mut 0) }, M6H_OK, "{}", self.error());
    }

    /// No solve is open here.
    fn empty(&self) -> bool {
        assert_eq!(unsafe { m6h_lifecycle(self.host, "{}".as_ptr(), 2) }, M6H_OK, "{}", self.error());
        field(&self.answer(), "root").as_str().is_some()
    }

    fn note(&self) -> Option<String> {
        fs::read_to_string(self.root.join(NOTE)).ok()
    }

    /// Holds the worker of the next opening at `step` behind a bounded gate until the gate opens or drops.
    fn holds(&self, step: OpeningStep) -> clock::Gate {
        let (gate, pass) = clock::Gate::new();
        let watch: Watch = Arc::new(move |now| {
            if now == step {
                pass.block();
            }
        });
        // SAFETY: a live handle between two calls.
        unsafe { &mut *self.host }.watch_openings(watch);
        gate
    }

    /// Every solve beside the notes of the last one, byte for byte.
    fn solves(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let all = everything(&self.root).into_iter();
        all.filter(|(at, _)| at.parent() != Some(&self.root)).map(|(at, (bytes, _))| (at, bytes)).collect()
    }
}

fn of(folder: &Path) -> String {
    folder.file_name().unwrap().to_str().unwrap().to_owned()
}

fn line(name: &str) -> Option<String> {
    Some(format!("\"{name}\"\n"))
}

/// Ends the program that opened the solve it had last, while it stands at `at`: as the solver ends one that hangs, or as it
/// ends by itself.
fn dies(at: &str) {
    let home = root().ancestors().nth(2).unwrap().to_owned();
    let mut program = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "last::a_program_that_is_ended", "--ignored", "--nocapture"])
        .env("P18_HOME", home)
        .env("P18_AT", at)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(program.stdout.take().unwrap()).lines();
    let stands = said.any(|line| line.unwrap().contains("it stands there"));
    program.kill().unwrap();
    program.wait().unwrap();
    assert!(stands, "the program did not come to its place");
}

#[test]
#[ignore = "the program that `dies` starts and ends"]
fn a_program_that_is_ended() {
    let Ok(at) = std::env::var("P18_AT") else { return };
    let (host, shim) = window();
    let desk = Desk { host, shim, root: root(), looks: 0, _one: None };
    if at == "opening" {
        let gate = desk.holds(OpeningStep::Reading);
        desk.begins().unwrap().unwrap();
        gate.wait_arrived("opening worker reached Reading");
        println!("it stands there");
        std::thread::sleep(Duration::from_secs(600));
    }
    // The solve is open, and one of its first pictures ends the program.
    desk.starts().unwrap().unwrap();
    desk.pump(5);
    println!("it stands there");
    std::thread::sleep(Duration::from_secs(600));
}

/// Never 1: a start that ends the program is not repeated by the next ones, however often the program is started. The
/// solver can open the solve, and once it stood open the starts go on.
#[test]
fn a_start_that_ended_the_program_is_not_repeated() {
    let desk = Desk::new();
    let window = desk.window();
    let solve = {
        window.begins().unwrap();
        window.create("jumble-off")
    };
    drop(window);
    for at in ["opening", "picture"] {
        dies(at);
        let before = desk.solves();
        for _ in 0..3 {
            let window = desk.window();
            let why = window.starts().expect_err("the start that ended the program is repeated");
            assert!(why.contains("the program ended"), "{why}");
            assert!(window.empty());
        }
        assert!(desk.solves() == before, "a start that opens nothing changed the solve");
        assert_eq!(desk.note(), line(&of(&solve)));
        let window = desk.window();
        window.begins().unwrap_err();
        window.opens(&solve);
        drop(window);
        assert_eq!(desk.window().starts(), Ok(Some(of(&solve))), "after {at}");
    }
}

/// Never 1 and 2: whatever is wrong with the last solve, the start says it, changes nothing and leaves a program that works, and the
/// next start looks again. No other solve is opened or made in its place.
#[test]
fn a_solve_that_does_not_open_is_told_and_nothing_takes_its_place() {
    let desk = Desk::new();
    let window = desk.window();
    window.begins().unwrap();
    window.create("jumble-off");
    let solve = window.create("jumble-off");
    drop(window);
    let journal = solve.join("journal");
    let whole = fs::read(&journal).unwrap();
    let mut damaged = whole.clone();
    damaged[40] ^= 1;
    let newer = changed(&whole, |first| drop(first.insert("format".into(), text("magic600-command-session-9"))));
    let aside = desk.root.parent().unwrap().join("aside");
    let lock = || {
        let file = c600_platform::open_lock_file(&solve.join("lock"), true).unwrap();
        file.try_lock().unwrap();
        file
    };
    for case in ["damaged", "newer", "no journal", "locked", "no folder", "a link", "no note", "a torn note"] {
        let mut held = None;
        match case {
            "damaged" => fs::write(&journal, &damaged).unwrap(),
            "newer" => fs::write(&journal, &newer).unwrap(),
            "no journal" => fs::remove_file(&journal).unwrap(),
            "locked" => held = Some(lock()),
            "no folder" | "a link" => fs::rename(&solve, &aside).unwrap(),
            "no note" => fs::remove_file(desk.root.join(NOTE)).unwrap(),
            _ => fs::write(desk.root.join(NOTE), &line(&of(&solve)).unwrap()[..9]).unwrap(),
        }
        if case == "a link" {
            lead(&solve, &aside);
        }
        let before = held.is_none().then(|| desk.solves());
        for _ in 0..2 {
            let window = desk.window();
            let why = window.starts().expect_err(case);
            assert!(!why.is_empty() && !why.contains("the program ended"), "{case}: {why}");
            assert!(window.empty(), "{case}");
            window.pump(3);
        }
        assert!(before.is_none_or(|before| desk.solves() == before), "{case}: a start changed the solves");
        drop(held);
        if case == "a link" {
            fs::remove_dir(&solve).unwrap();
        }
        if aside.exists() {
            fs::rename(&aside, &solve).unwrap();
        }
        fs::write(&journal, &whole).unwrap();
        fs::write(desk.root.join(NOTE), line(&of(&solve)).unwrap()).unwrap();
        assert_eq!(desk.window().starts(), Ok(Some(of(&solve))), "after {case}");
    }
}

/// Never 2: it is the solve that stood open last, and not the one written last. A note that names a place, and not a folder
/// beside it, opens nothing. A user without a solve starts as before, and no folder is made for them.
#[test]
fn only_the_solve_that_was_open_last_is_opened() {
    let desk = Desk::new();
    fs::remove_dir(&desk.root).unwrap();
    assert_eq!(desk.window().starts(), Ok(None));
    assert!(!desk.root.exists(), "the start of a user without a solve makes a folder");

    let window = desk.window();
    window.begins().unwrap();
    let (first, second) = (window.create("jumble-off"), window.create("jumble-on"));
    assert_eq!(desk.note(), line(&of(&second)));
    window.opens(&first);
    written(&second, 4_000_000_000);
    assert_eq!(desk.note(), line(&of(&first)));
    // An undo of a new solve goes back to the one before it.
    let made = window.row("session.new", json::object([("menu", menu()), ("confirm", Value::Bool(true))]));
    assert_eq!(desk.note(), line(&name(&made)));
    let hint = field(field(&made, "mechanical"), "undo").clone();
    window.row("session.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))]));
    assert_eq!(desk.note(), line(&of(&first)));
    drop(window);
    assert_eq!(desk.window().starts(), Ok(Some(of(&first))));

    let outside = put(desk.root.parent().unwrap(), "outside", &fs::read(first.join("journal")).unwrap());
    let before = desk.solves();
    let long = "x".repeat(1 << 20);
    for named in [
        "../outside",
        "..",
        ".",
        "",
        &format!("{}/start", of(&first)),
        &outside.to_str().unwrap().replace('\\', "/"),
        &long,
    ] {
        fs::write(desk.root.join(NOTE), line(named).unwrap()).unwrap();
        let window = desk.window();
        let why = window.starts().expect_err(named);
        assert!(why.contains("the note of the last solve"), "{named}: {why}");
        assert!(window.empty(), "{named}");
    }
    for note in ["", "{}", "\u{0}", "[1]"] {
        fs::write(desk.root.join(NOTE), note).unwrap();
        desk.window().starts().expect_err(note);
    }
    assert!(desk.solves() == before);
    fs::remove_dir_all(&outside).unwrap();
}

/// Never 3: of two windows that start at once one opens the solve and the other says why not, and neither harms the solve
/// or the note.
#[test]
fn two_windows_that_start_at_once_share_no_solve() {
    let desk = Desk::new();
    let window = desk.window();
    window.begins().unwrap();
    let solve = window.create("jumble-off");
    let other = window.create("jumble-off");
    window.opens(&solve);
    drop(window);

    let (one, two) = (desk.window(), desk.window());
    let gate = one.holds(OpeningStep::Reading);
    let (job, named) = one.begins().unwrap().unwrap();
    assert_eq!(named, of(&solve));
    gate.wait_arrived("opening worker reached Reading");
    let why = gate.did_not_wait("second window waited for opening worker", || {
        two.starts().expect_err("two windows open one solve")
    });
    assert!(why.contains("another window"), "{why}");
    assert_eq!(one.takes(job), Ok(of(&solve)));
    one.pump(SHOWN);
    // It stands open now, and its own lock keeps the next window away.
    let why = desk.window().starts().expect_err("an open solve is opened again");
    assert!(why.starts_with("KN4:busy.session_locked"), "{why}");
    // The other window goes on with another solve, which is the last one then.
    two.opens(&other);
    assert_eq!(desk.note(), line(&of(&other)));
    drop((one, two));
    assert_eq!(desk.window().starts(), Ok(Some(of(&other))));

    // Two windows that write the note at the same moments: whoever reads it finds one whole name.
    let window = desk.window();
    let more = [window.create("jumble-off"), window.create("jumble-off")];
    drop(window);
    let whole = [&solve, &other, &more[0], &more[1]].map(|folder| line(&of(folder)).unwrap());
    let (ends, note) = (AtomicBool::new(false), desk.root.join(NOTE));
    fs::write(&note, "?").unwrap();
    let begun = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let [third, fourth] = more;
        let windows = [[solve, third], [other, fourth]].map(|folders| {
            let (root, begun) = (desk.root.clone(), &begun);
            scope.spawn(move || {
                let (host, shim) = super::window();
                let window = Desk { host, shim, root, looks: 0, _one: None };
                window.begins().unwrap_err();
                begun.wait();
                (0..12).for_each(|turn| window.opens(&folders[turn % 2]));
            })
        });
        let reader = scope.spawn(|| {
            let mut read = 0;
            while !ends.load(Ordering::SeqCst) {
                let now = fs::read_to_string(&note).unwrap();
                assert!(whole.contains(&now) || read == 0 && now == "?", "{now}");
                read += u32::from(now != "?");
            }
            read
        });
        let ended: Vec<_> = windows.into_iter().map(|window| window.join()).collect();
        ends.store(true, Ordering::SeqCst);
        assert!(reader.join().unwrap() > 100);
        ended.into_iter().for_each(|window| window.unwrap());
    });
    let files = fs::read_dir(&desk.root).unwrap().map(|entry| entry.unwrap().path()).filter(|at| at.is_file());
    let left: Vec<_> = files.map(|at| of(&at)).collect();
    assert!(left.len() <= 2, "{left:?}");
}

/// Never 4: a window that is no plain start, as a measured run, a driven one or a practice copy's, reads and writes no
/// note. Neither does a plain one for a practice copy, or for a solve that stands somewhere else.
#[test]
fn only_a_plain_start_and_the_solvers_own_solves_are_noted() {
    let desk = Desk::new();
    let window = desk.window();
    let solve = window.create("jumble-off");
    window.pump(SHOWN);
    assert_eq!(desk.note(), None, "a window that nobody asked for the last solve notes one");
    drop(window);

    let measured = desk.window();
    let (session, menu_file) = (desk.root.parent().unwrap().join("measured"), menu().as_str().unwrap().to_owned());
    let session = session.to_str().unwrap();
    let opened = unsafe {
        let (folder, file) = ((session.as_ptr(), session.len()), (menu_file.as_ptr(), menu_file.len()));
        m6h_open_session(measured.host, 0, folder.0, folder.1, file.0, file.1, ptr::null(), 0, ptr::null_mut())
    };
    assert_eq!(opened, M6H_OK, "{}", measured.error());
    measured.begins().expect_err("a measured run opens the last solve");
    drop(measured);
    assert_eq!(desk.note(), None);

    let window = desk.window();
    window.begins().expect_err("a solve is there, and nobody noted which one was open");
    window.opens(&solve);
    let noted = line(&of(&solve));
    assert_eq!(desk.note(), noted);
    let copy = desk.root.join(format!("{}-practice-1", of(&solve)));
    let new = |folder: &Path| {
        json::object([("session", text(folder.to_str().unwrap())), ("menu", menu()), ("confirm", Value::Bool(true))])
    };
    window.row("session.practice", new(&copy));
    window.pump(SHOWN);
    assert_eq!(desk.note(), noted, "a practice copy is noted");
    drop(window);

    let window = desk.window();
    assert_eq!(window.starts(), Ok(Some(of(&solve))));
    window.opens(&copy);
    assert_eq!(desk.note(), noted, "a practice copy that was opened by itself is noted");
    let outside = desk.root.parent().unwrap().join("outside");
    window.row("session.new", new(&outside));
    window.pump(SHOWN);
    assert_eq!(desk.note(), noted, "a solve that stands somewhere else is noted");
    // A second wish, the direct call and a folder beside the wish are refused.
    window.begins().expect_err("a start opens a solve over an open one");
    let last = |wish: &str| format!(r#"{{"row":"session.resume","args":{{{wish}}}}}"#);
    for request in [last(r#""last":true"#), last(r#""last":true,"session":"C:/x""#), last(r#""last":false"#)] {
        assert_eq!(unsafe { m6h_lifecycle(window.host, request.as_ptr(), request.len()) }, M6H_E_SESSION, "{request}");
    }
    drop(window);
    fs::remove_dir_all(&outside).unwrap();
    assert_eq!(desk.window().starts(), Ok(Some(of(&solve))));
}

/// Never 5, and the long solve of never 1: the start returns while the solve is still being read, the frames go on, and
/// the solver stops it or closes the window. Neither leaves a mark, and the next start opens the solve.
#[test]
fn no_frame_waits_for_the_last_solve_and_a_press_stops_it() {
    let desk = Desk::new();
    let window = desk.window();
    window.begins().unwrap();
    let solve = window.create("jumble-off");
    drop(window);
    let before = desk.solves();
    for stops in [true, false] {
        let window = desk.window();
        let gate = window.holds(OpeningStep::Reading);
        // The worker goes no further before the gate opens, so a call that waited for it hits the gate's guard.
        let (job, named) = window.begins().unwrap().unwrap();
        assert_eq!(named, of(&solve));
        gate.wait_arrived("opening worker reached Reading");
        gate.check_call("frame or take waited for opening worker", || {
            window.pump(100);
            assert_eq!(unsafe { m6h_lifecycle_take(window.host, job) }, M6H_E_SESSION);
            assert!(window.error().starts_with("KN7:busy.lane_full"), "{}", window.error());
            if stops {
                window.stops(job);
                assert!(window.takes(job).unwrap_err().starts_with("KN7:cancelled.by_user"));
            }
        });
        gate.release("frame or take waited for opening worker");
        assert!(window.empty());
        drop(window);
        assert!(desk.solves() == before, "a start that was stopped changed the solve");
    }
    // Once the worker let go of the solve, another window opens it while the first one goes on without one.
    let window = desk.window();
    window.stops(window.begins().unwrap().unwrap().0);
    let began = Instant::now();
    loop {
        window.pump(1);
        match desk.window().starts() {
            Err(why) if why.contains("another window") && began.elapsed() < Duration::from_secs(30) => {}
            opened => break assert_eq!(opened, Ok(Some(of(&solve)))),
        }
    }
}

/// Never 2: a note that cannot be written goes, so that no start takes the solve before for the last one.
#[test]
fn a_note_that_cannot_be_written_names_no_other_solve() {
    use std::{cell::Cell, rc::Rc};
    let desk = Desk::new();
    let window = desk.window();
    window.begins().unwrap();
    let (first, second) = (window.create("jumble-off"), window.create("jumble-off"));
    assert_eq!(desk.note(), line(&of(&second)));
    let failed = Rc::new(Cell::new(0));
    let fails = Rc::clone(&failed);
    c600_session::fresh::watch(Some(Box::new(move |_, at| {
        if at.file_name().is_some_and(|name| name.to_string_lossy().starts_with(".last-")) {
            fails.set(fails.get() + 1);
            return Err(std::io::Error::other("the disk is full"));
        }
        Ok(())
    })));
    window.opens(&first);
    c600_session::fresh::watch(None);
    assert!(failed.get() > 0, "the note is written in another way");
    assert_eq!(desk.note(), None);
    drop(window);
    desk.window().starts().expect_err("the solve before is taken for the last one");
}
