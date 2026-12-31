//! The page of a piece (`solve.piece`, `readings/piece.rs`) while its thread cannot read, and while it reads what is not
//! the session's. Its content through the C interface is in `tests/piece.rs`.

use std::sync::mpsc::channel;

use c600_command::CommandLayer;
use c600_session::disk::FsDisk;
use c600_session::JournalStore;

use super::super::piece::{Pieces, Source};
use super::*;

/// How long a test waits for the thread before it says that nothing comes.
const NEVER: Duration = Duration::from_secs(120);

/// A piece of the first cap, which the letters 1 and 2 bring to two other places.
fn piece() -> u64 {
    let ((_, exact, _), tables) = (model(), c600_jumble::levels::tables(&model().1).unwrap());
    let at = |letter: usize, piece: usize| tables.image(exact, piece, exact.kplus.gen_idx[letter - 1]) as usize;
    let goes = |piece: usize| at(1, piece) != piece && at(2, piece) != piece && at(1, piece) != at(2, piece);
    exact.model.cap_members(0).iter().map(|&piece| piece as usize).find(|&piece| goes(piece)).unwrap() as u64
}

/// A solve over a journal in a folder of its own.
struct Kept {
    pieces: Pieces,
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    folder: PathBuf,
}

impl Kept {
    fn new(name: &str) -> Kept {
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

    fn run(&mut self, row: &str, args: Value) -> Status {
        let status = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert_eq!(status.code(), None, "{row}: {status:?}");
        status
    }

    fn commit(&mut self, moves: &[i64]) {
        let args = json::object([("draft", recipe(moves))]);
        let Status::Running(id) = self.run("operation.preview", args) else { panic!("no preview") };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.run("operation.execute", json::object([("preview", number(id))]));
    }

    fn source(&self) -> Source {
        let (kernel, exact, _) = model();
        let journal = Arc::new(self.layer.store().history_reader());
        Source { journal, kernel: kernel.clone(), exact: exact.clone(), filters: Arc::default() }
    }

    /// One answer, where the thread reads in `source`.
    fn page(&mut self, source: &Source) -> Value {
        let (effects, names) = Default::default();
        let beside = Beside { pieces: self.pieces.clone(), source: Some(source.clone()), ..beside(&effects, &names) };
        let request = json::object([
            ("read", text("solve.piece")),
            ("piece", number(piece())),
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

    fn end(self) {
        let Kept { pieces, layer, folder, .. } = self;
        drop((pieces, layer));
        std::fs::remove_dir_all(folder).unwrap();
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
        let hold = |_: &[c600_command::Transaction]| {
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
    solve.end();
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
    solve.end();
    other.end();
}
