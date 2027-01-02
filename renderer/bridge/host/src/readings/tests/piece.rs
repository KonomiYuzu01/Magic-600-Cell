//! The page of a piece (`solve.piece`, `readings/piece.rs`) while its thread cannot read, and while it reads what is not
//! the session's. Its content through the C interface is in `tests/piece.rs`.

use std::sync::mpsc::channel;

use c600_command::CommandLayer;
use c600_session::disk::FsDisk;
use c600_session::JournalStore;

use super::super::piece::{Pieces, Source};
use super::*;

/// How long a test waits for the thread before it says that nothing comes.
pub(super) const NEVER: Duration = Duration::from_secs(120);

/// A piece of the first cap, which the letters 1 and 2 bring to two other places.
fn piece() -> u64 {
    let ((_, exact, _), tables) = (model(), c600_jumble::levels::tables(&model().1).unwrap());
    let at = |letter: usize, piece: usize| tables.image(exact, piece, exact.kplus.gen_idx[letter - 1]) as usize;
    let goes = |piece: usize| at(1, piece) != piece && at(2, piece) != piece && at(1, piece) != at(2, piece);
    exact.model.cap_members(0).iter().map(|&piece| piece as usize).find(|&piece| goes(piece)).unwrap() as u64
}

/// A solve over a journal in a folder of its own.
pub(super) struct Kept {
    pieces: Pieces,
    pub(super) layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    folder: PathBuf,
}

impl Kept {
    pub(super) fn new(name: &str) -> Kept {
        let folder = std::env::temp_dir().join(format!("c600-page-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = JournalStore::create(Box::new(FsDisk::new(&folder).unwrap())).unwrap();
        let ((kernel, exact, _), secret) = (model(), Secret::fixed(SECRET));
        let (start, protected) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
        let table = Table::h08().with_drafts();
        let mut layer = CommandLayer::new(kernel.clone(), table, secret.clone(), store, "solve", start, protected);
        layer.set_filter_context(exact.clone()).unwrap();
        workspace::install(&mut layer);
        Kept {
            pieces: Pieces::default(),
            layer,
            shell: Shell::new(secret, "shell"),
            frames: HeadlessFrames::new(),
            folder,
        }
    }

    pub(super) fn run(&mut self, row: &str, args: Value) -> Status {
        let status = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert_eq!(status.code(), None, "{row}: {status:?}");
        status
    }

    pub(super) fn commit(&mut self, moves: &[i64]) {
        let args = json::object([("draft", recipe(moves))]);
        let Status::Running(id) = self.run("operation.preview", args) else { panic!("no preview") };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.run("operation.execute", json::object([("preview", number(id))]));
    }

    pub(super) fn source(&self) -> Source {
        let (kernel, exact, _) = model();
        let journal = Arc::new(self.layer.store().history_reader());
        Source { journal, kernel: kernel.clone(), exact: exact.clone(), filters: Arc::default() }
    }

    /// One answer, where the thread reads in `source`.
    fn page(&mut self, source: &Source) -> Value {
        self.page_of(piece(), source)
    }

    fn page_of(&mut self, piece: u64, source: &Source) -> Value {
        let (effects, names) = Default::default();
        let beside = Beside { pieces: self.pieces.clone(), source: Some(source.clone()), ..beside(&effects, &names) };
        let request = json::object([
            ("read", text("solve.piece")),
            ("piece", number(piece)),
            ("before", Value::Null),
            ("limit", number(50)),
        ]);
        let answer = answer(&mut self.layer, beside, &request.canonical()).unwrap();
        assert_eq!(get(&answer, "refused"), &Value::Null, "{}", answer.canonical());
        get(&answer, "value").clone()
    }

    /// The first answer without a list that is worked out.
    fn whole(&mut self, source: &Source) -> Value {
        let start = Instant::now();
        loop {
            let page = self.page(source);
            if rows(&page, "pending").is_empty() {
                return page;
            }
            assert!(start.elapsed() < NEVER, "no page comes: {}", page.canonical());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Takes the folder away. Each source over its journal has to be dropped before: it has the journal's file open.
    pub(super) fn end(self) {
        let Kept { pieces, layer, folder, .. } = self;
        drop((pieces, layer));
        // The thread that reads the journal ends by itself, and nobody waits for it: until then Windows keeps the file.
        let start = Instant::now();
        while let Err(why) = std::fs::remove_dir_all(&folder) {
            assert!(start.elapsed() < NEVER, "the folder stays in use: {why}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Never: an answer waits for the journal or for the thread that reads it. Somebody else has the journal here until the
/// answers were given.
#[test]
fn an_answer_does_not_wait_for_the_journal() {
    let mut solve = Kept::new("held");
    solve.commit(&[1]);
    solve.commit(&[2]);
    // The letter 1 is a half turn: twice, it leaves the piece as it stood, and that is no step of the piece.
    let (_, exact, _) = model();
    assert_eq!(exact.kplus.compose(exact.kplus.gen_idx[0], exact.kplus.gen_idx[0]), 0);
    solve.commit(&[1, 1]);
    let source = solve.source();
    let ((holds, held), (go_on, waits)) = (channel(), channel::<()>());
    let journal = source.journal.clone();
    let holder = std::thread::spawn(move || {
        let hold = |_: &c600_command::Actions| {
            holds.send(()).unwrap();
            waits.recv_timeout(NEVER).is_ok()
        };
        journal.read_transactions(hold).unwrap()
    });
    held.recv_timeout(NEVER).unwrap();
    for _ in 0..50 {
        let page = solve.page(&source);
        for list in ["steps", "filters", "groups", "macros"] {
            assert!(rows(&page, "pending").contains(&text(list)), "{list} is not there yet: {}", page.canonical());
            assert_eq!(rows(&page, list), [], "{list}");
        }
        assert_eq!(get(&page, "next"), &Value::Null);
    }
    go_on.send(()).unwrap();
    assert!(holder.join().unwrap(), "an answer waited until the journal was free");
    let page = solve.whole(&source);
    let steps: Vec<_> = rows(&page, "steps").iter().map(|step| get(step, "step").clone()).collect();
    assert_eq!(steps, [number(2), number(1)]);
    drop(source);
    solve.end();
}

/// Never: the piece that is asked for now waits behind pieces that nobody asks for any more. What the thread has not begun
/// is in the order of the questions, the newest first and its steps before all, and a piece that several questions for
/// another one passed over is given up; pieces that are asked for in turn all stay.
#[test]
fn the_piece_asked_for_now_goes_first() {
    let mut solve = Kept::new("first");
    solve.commit(&[1]);
    let source = solve.source();
    let ((holds, held), (go_on, waits)) = (channel(), channel::<()>());
    let journal = source.journal.clone();
    let holder = std::thread::spawn(move || {
        let hold = |_: &c600_command::Actions| {
            holds.send(()).unwrap();
            waits.recv_timeout(NEVER).is_ok()
        };
        journal.read_transactions(hold).unwrap()
    });
    held.recv_timeout(NEVER).unwrap();
    solve.page_of(0, &source);
    // The thread is at the steps of the piece 0, which need the journal.
    let start = Instant::now();
    while solve.pieces.waiting().contains(&(0, "steps")) {
        assert!(start.elapsed() < NEVER, "the thread does not begin");
        std::thread::yield_now();
    }
    for piece in [1, 2, 3, 0, 1, 2, 3] {
        solve.page_of(piece, &source);
    }
    let steps = |pieces: &Pieces| -> Vec<u32> {
        pieces.waiting().iter().filter(|(_, what)| *what == "steps").map(|(piece, _)| *piece).collect()
    };
    assert_eq!(steps(&solve.pieces), [3, 2, 1], "in the order of the questions");
    assert_eq!(solve.pieces.waiting()[0], (3, "steps"));
    solve.page_of(1, &source);
    assert_eq!(steps(&solve.pieces), [1, 3, 2]);
    assert_eq!(solve.pieces.waiting()[0], (1, "steps"));
    for _ in 0..2 {
        solve.page_of(1, &source);
    }
    assert!(solve.pieces.waiting().iter().all(|(piece, what)| *piece == 1 || *what == "holders"), "given up");
    // One that was given up is worked out when it is asked for again.
    solve.page_of(2, &source);
    assert_eq!(steps(&solve.pieces), [2, 1]);
    go_on.send(()).unwrap();
    assert!(holder.join().unwrap());
    let start = Instant::now();
    while !rows(&solve.page_of(0, &source), "pending").is_empty() {
        assert!(start.elapsed() < NEVER, "no page comes");
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(source);
    solve.end();
}

/// Never: a list that could not be worked out once, for a reason that passed, stays null until the next step. The other
/// journal lacks the step at first and has it when the page is asked for again. One that never has it is given up.
#[test]
fn a_list_that_failed_is_tried_again() {
    let (mut solve, mut other) = (Kept::new("again"), Kept::new("late"));
    let late = other.source();
    solve.commit(&[1]);
    let page = solve.page(&late);
    assert!(rows(&page, "pending").contains(&text("steps")));
    let start = Instant::now();
    while !solve.pieces.rests() {
        assert!(start.elapsed() < NEVER, "the thread does not end");
        std::thread::yield_now();
    }
    other.commit(&[1]);
    let page = solve.whole(&late);
    assert_eq!(rows(&page, "steps").len(), 1);
    for list in ["filters", "groups", "macros"] {
        assert_eq!(rows(&page, list), [], "{list}");
    }
    drop(late);
    solve.end();
    other.end();
}

/// Never: what could not be worked out looks like nothing, or like what another journal says. The other one lacks a step in
/// the first case and turned something else in the second.
#[test]
fn a_page_of_another_journal_gives_no_list() {
    let (mut solve, mut other) = (Kept::new("own"), Kept::new("other"));
    let (own, wrong) = (solve.source(), other.source());
    solve.commit(&[1]);
    let page = solve.whole(&wrong);
    for list in ["steps", "filters", "groups", "macros", "next"] {
        assert_eq!(get(&page, list), &Value::Null, "{list}");
    }
    other.commit(&[2]);
    solve.pieces = Pieces::default();
    assert_eq!(get(&solve.whole(&wrong), "steps"), &Value::Null);
    solve.pieces = Pieces::default();
    assert_eq!(rows(&solve.whole(&own), "steps").len(), 1);
    drop((own, wrong));
    solve.end();
    other.end();
}
