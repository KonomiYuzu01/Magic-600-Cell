//! The script cells of a notebook, each a script like one in a file of its own (P7-H1 and P7-H2; ADR-D01.59), headless and
//! through the C interfaces. Every frame is a fake core's and every key synthetic, so none of this is Windows, input or GPU
//! evidence.
//!
//! What must never happen, each with its tests below:
//!
//! 1. a cell that the solver wrote is taken for another author's, after a restart too;
//! 2. a cell of another author becomes the solver's own, by a save, a restart or an own cell beside it;
//! 3. a cell of another author runs without a consent for its text, or by that for another cell;
//! 4. nobody can agree to a cell, since the program has no sheet of it;
//! 5. a run goes on, or its result stands, after the text of its own cell changed, and ends for the change of another one.

mod driver;

use c600_digest::sha256_hex;
use c600_editor::notebook::{self, Body, Cell, Edit, Notebook};
use c600_kernel::json::{self, Value};
use c600_shell_host::*;
use driver::desk::*;
use driver::*;

const NOT_AGREED: &str = "another author wrote it, and you have not agreed to it";
const CHANGED: &str = "another author wrote it, and your consent ended when its file had another text";
const TWO_TEXTS: &str = "its file has another text on the disk by now; choose one of the two first";
const FILE: &str = "rings.6nb";

/// A module with one command, whose word is its cycle `times` times.
fn rings(times: u32) -> String {
    let body = format!("export command turn() -> Word effects [] {{\n    return w.power(word[1, 3], {times});\n}}\n");
    source("rings", "import w \"words\";\n", &body)
}

fn digest(source: &str) -> String {
    sha256_hex(source.as_bytes())
}

/// A notebook with a text and the script cells `cells`, each an id with its text.
fn notebook(cells: &[(&str, &str)]) -> String {
    let text = Body::Text { text: "What I try today".to_owned() };
    let script = |text: &str| Body::Script { module: "rings".to_owned(), text: text.to_owned(), result: None };
    let all = std::iter::once(("t", text)).chain(cells.iter().map(|(id, text)| (*id, script(text))));
    let mut book = Notebook::new("Rings").unwrap();
    for (at, (id, body)) in all.enumerate() {
        notebook::apply(&mut book, Edit::Insert { at, cell: Cell { id: id.to_owned(), body, extra: Vec::new() } })
            .unwrap();
    }
    String::from_utf8(notebook::write(&book)).unwrap()
}

impl Desk {
    /// The text of each script cell of the open notebook `id`.
    fn cells(&self, id: &str) -> Vec<(String, String)> {
        let book = notebook::read(field(&self.host.document(id), "contents").as_bytes()).unwrap();
        let script = |cell: &Cell| match &cell.body {
            Body::Script { text, .. } => Some((cell.id.clone(), text.clone())),
            _ => None,
        };
        book.cells().iter().filter_map(script).collect()
    }

    /// The field shows the script cell `cell` of the open notebook `id`: whose it is.
    fn shows_cell(&self, id: &str, cell: &str) -> String {
        let all = self.cells(id);
        let source = &all.iter().find(|(one, _)| one == cell).expect("the cell").1;
        self.host.came(&digest(source), "opened", &Value::Array(vec![text(id), text(cell)]).canonical());
        let whose = field(&self.host.answer(), "author").to_owned();
        self.shown(source);
        whose
    }

    /// The solver types until the shown cell `cell` of the notebook `id` is `source`.
    fn types_cell(&self, id: &str, cell: &str, source: &str) {
        let mut all = self.cells(id);
        source.clone_into(&mut all.iter_mut().find(|(one, _)| one == cell).expect("the cell").1);
        self.host.changed();
        self.puts(id, &all.iter().map(|(id, text)| (&**id, &**text)).collect::<Vec<_>>());
        self.host.came(&digest(source), "typed", "");
        self.shown(source);
    }

    /// The notebook `id` has these script cells from now on.
    fn puts(&self, id: &str, cells: &[(&str, &str)]) {
        self.host.edit_script(id, &notebook(cells));
    }

    /// A new notebook with the empty script cells `cells`.
    fn new_notebook(&self, cells: &[&str]) -> String {
        let (made, _) = self.host.invoke_with("file.document.new", r#"{"kind":"notebook"}"#);
        let id = field(made.get("document").expect("a document"), "document").to_owned();
        self.puts(&id, &cells.iter().map(|cell| (*cell, "")).collect::<Vec<_>>());
        id
    }

    /// Saves the notebook `id` as `name`.
    fn saves_as(&self, id: &str, name: &str) {
        let folder = self.host.grant(self.file(name).parent().unwrap().to_str().unwrap());
        let args = [("document", text(id)), ("destination", text(&format!("{folder}/{name}")))];
        self.host.document_row("file.document.save_as", &json::object(args));
    }

    fn saves(&self, id: &str) {
        self.host.document_row("file.document.save", &json::object([("document", text(id))]));
    }

    /// Puts a notebook with `cells` into the file [`FILE`], as another author sent it, and opens that.
    fn receives(&self, cells: &[(&str, &str)]) -> String {
        std::fs::write(self.file(FILE), notebook(cells)).unwrap();
        self.brings(FILE)
    }

    /// Looks at the cell with the text `source` and agrees to it.
    fn trust(&self, source: &str) {
        self.sheet(source).unwrap_or_else(|why| panic!("{why}"));
        self.agree(source).unwrap_or_else(|why| panic!("{why}"));
    }

    /// Runs the active module by its key: the run and the last result.
    fn pressed(&self) -> (Value, Value) {
        let had = self.host.programs().0.get("job").cloned();
        self.host.focus(M6H_FOCUS_PUZZLE);
        self.host.press(KEY);
        for _ in 0..1_000 {
            let ran = self.host.ran();
            if ran.0.get("job") != had.as_ref() {
                return ran;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the key started no run: {}", self.host.error())
    }

    /// Checks, activates and runs the shown cell: the length of its word.
    fn letters(&self) -> usize {
        self.activate().unwrap_or_else(|why| panic!("{why}"));
        let (run, result) = self.pressed();
        assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
        rows(&result, "word").len()
    }

    /// The state of the last result, and why it is void.
    fn result(&self) -> (String, Option<String>) {
        let result = self.host.programs().1;
        (field(&result, "state").to_owned(), result.get("detail").and_then(Value::as_str).map(str::to_owned))
    }
}

/// The shown cell is not activated, for the reason `why`.
fn stays_out(desk: &Desk, why: &str) {
    let refusal = desk.activate().expect_err("it was activated");
    assert!(refusal.contains("LG3:capability.not_granted: rings does not run: ") && refusal.contains(why), "{refusal}");
}

// Never 1 and 2: whose cell it is.

/// A cell that was typed and saved, or kept with the solve at its end, and that never ran.
#[test]
fn an_own_cell_is_the_solvers_after_a_restart() {
    let user = fresh("cells-own-user");
    let desk = Desk::at_home("cells-own-1", &user);
    for (kept, times) in [(false, 2), (true, 3)] {
        let id = desk.new_notebook(&["a", "b"]);
        assert_eq!(desk.shows_cell(&id, "b"), "own");
        desk.types_cell(&id, "b", &rings(times));
        if kept {
            desk.host.document_row("app.exit", &json::object([]));
        } else {
            desk.saves_as(&id, FILE);
            desk.closes(&id);
        }
    }
    drop(desk);
    let desk = Desk::at_home("cells-own-2", &user);
    let id = desk.brings(FILE);
    assert_eq!((desk.shows_cell(&id, "b"), desk.letters()), ("own".to_owned(), 4));
    // The one that no file has came back by itself.
    assert_eq!(desk.shows_cell("untitled-2", "b"), "own");
    assert_eq!(desk.letters(), 6);
    let why = desk.sheet(&rings(2)).unwrap_err();
    assert!(why.contains("it is your own text, and nobody has to agree to it"), "{why}");
}

/// The solver writes a cell of their own into the notebook of another author and saves it.
#[test]
fn a_cell_of_another_author_stays_theirs_beside_an_own_one() {
    let user = fresh("cells-mixed-user");
    let mut desk = Desk::at_home("cells-mixed-1", &user);
    let mut id = desk.receives(&[("a", &rings(2)), ("b", &rings(3))]);
    assert_eq!(desk.shows_cell(&id, "a"), "imported");
    // The second cell is not looked at before the save.
    desk.puts(&id, &[("a", &rings(2)), ("b", &rings(3)), ("c", "")]);
    assert_eq!(desk.shows_cell(&id, "c"), "own");
    desk.types_cell(&id, "c", &rings(4));
    desk.saves(&id);
    for restarted in [false, true] {
        if restarted {
            drop(desk);
            desk = Desk::at_home("cells-mixed-2", &user);
            id = desk.brings(FILE);
        }
        for (cell, whose) in [("c", "own"), ("a", "imported"), ("b", "imported")] {
            assert_eq!(desk.shows_cell(&id, cell), whose, "{cell}, restarted: {restarted}");
            if whose == "own" {
                assert_eq!(desk.letters(), 8);
            } else {
                stays_out(&desk, NOT_AGREED);
            }
        }
        // What is typed into a cell of another author makes it nobody else's.
        desk.shows_cell(&id, "b");
        desk.types_cell(&id, "b", &rings(5));
        stays_out(&desk, NOT_AGREED);
        desk.types_cell(&id, "b", &rings(3));
        desk.saves(&id);
    }
}

/// The field told of an own cell last, and the solver types into one of another author.
#[test]
fn a_cell_that_nobody_told_of_is_not_made_the_solvers() {
    let desk = Desk::new("cells-untold");
    let id = desk.receives(&[("a", &rings(2)), ("b", &rings(3))]);
    desk.puts(&id, &[("a", &rings(2)), ("b", &rings(3)), ("c", "")]);
    assert_eq!(desk.shows_cell(&id, "c"), "own");
    desk.types_cell(&id, "b", &rings(5));
    stays_out(&desk, NOT_AGREED);
    assert_eq!(desk.shows_cell(&id, "b"), "imported");
}

// Never 3 and 4: the consent for a cell.

#[test]
fn a_cell_of_another_author_has_the_sheet_of_an_opened_script() {
    let user = fresh("cells-sheet-user");
    let desk = Desk::at_home("cells-sheet-1", &user);
    let id = desk.receives(&[("a", &rings(2)), ("b", &rings(3))]);
    desk.shows_cell(&id, "a");
    let sheet = desk.sheet(&rings(2)).unwrap();
    assert_eq!((field(&sheet, "module"), field(&sheet, "digest")), ("rings", &*digest(&rings(2))));
    assert_eq!(rows(&sheet, "entries").len(), 1, "{}", sheet.canonical());
    desk.agree(&rings(2)).unwrap();
    assert_eq!(desk.letters(), 4);
    // The consent goes on for what is typed there, and is none for the cell beside it.
    desk.types_cell(&id, "a", &rings(4));
    assert_eq!(desk.letters(), 8);
    desk.shows_cell(&id, "b");
    stays_out(&desk, NOT_AGREED);
    desk.types_cell(&id, "b", &rings(5));
    stays_out(&desk, NOT_AGREED);
    desk.saves(&id);
    drop(desk);
    let desk = Desk::at_home("cells-sheet-2", &user);
    let id = desk.brings(FILE);
    desk.shows_cell(&id, "a");
    assert_eq!(desk.letters(), 8);
    desk.shows_cell(&id, "b");
    stays_out(&desk, NOT_AGREED);
    desk.trust(&rings(5));
    assert_eq!(desk.letters(), 10);
}

#[test]
fn a_file_that_changes_on_the_disk_ends_the_consents_for_its_cells() {
    let desk = Desk::new("cells-changed");
    let id = desk.receives(&[("a", &rings(2)), ("b", &rings(3))]);
    desk.shows_cell(&id, "a");
    desk.trust(&rings(2));
    assert_eq!(desk.letters(), 4);
    std::fs::write(desk.file(FILE), notebook(&[("a", &rings(4)), ("b", &rings(3))])).unwrap();
    // Nobody has told the program: the run finds it.
    let (run, _) = desk.pressed();
    assert_eq!(field(&run, "status"), "failed", "{}", run.canonical());
    assert!(field(&run, "detail").contains(CHANGED), "{}", run.canonical());
    stays_out(&desk, CHANGED);
    let why = desk.sheet(&rings(3)).unwrap_err();
    assert!(why.contains(TWO_TEXTS), "{why}");
}

/// Of a notebook that was closed and comes back with other cells only those that are others ask again.
#[test]
fn a_closed_notebook_that_opens_with_another_cell_asks_for_that_one() {
    let desk = Desk::new("cells-closed");
    let id = desk.receives(&[("a", &rings(2)), ("b", &rings(3))]);
    for (cell, source) in [("a", rings(2)), ("b", rings(3))] {
        desk.shows_cell(&id, cell);
        desk.trust(&source);
        desk.letters();
    }
    desk.closes(&id);
    let id = desk.receives(&[("a", &rings(4)), ("b", &rings(3))]);
    desk.shows_cell(&id, "a");
    stays_out(&desk, NOT_AGREED);
    desk.shows_cell(&id, "b");
    assert_eq!(desk.letters(), 6);
}

// Never 5: of which cell a run is.

#[test]
fn a_run_stands_on_its_own_cell() {
    let desk = Desk::new("cells-runs");
    let id = desk.new_notebook(&["a", "b"]);
    let runs = || {
        desk.shows_cell(&id, "a");
        desk.types_cell(&id, "a", &rings(2));
        assert_eq!(desk.letters(), 4);
    };
    runs();
    let (state, _) = desk.result();
    assert_ne!(state, "void");
    // Another cell is shown, typed into, made and taken away.
    desk.shows_cell(&id, "b");
    desk.types_cell(&id, "b", &rings(3));
    desk.puts(&id, &[("a", &rings(2)), ("b", &rings(3)), ("c", "")]);
    desk.puts(&id, &[("a", &rings(2))]);
    desk.host.present();
    assert_eq!(desk.result(), (state, None));
    assert_eq!(desk.host.preview().get("older"), None, "{}", desk.host.preview().canonical());
    let last = desk.host.ends(desk.host.session(), 0).1.pop().unwrap();
    assert_eq!((field(&last, "document"), field(&last, "cell")), (&*id, "a"), "{}", last.canonical());
    // Its own text: typed into, and gone with its cell or with the notebook.
    let changes: [&dyn Fn(); 3] =
        [&|| desk.types_cell(&id, "a", &rings(4)), &|| desk.puts(&id, &[("b", &rings(3))]), &|| desk.closes(&id)];
    for (n, change) in changes.iter().enumerate() {
        desk.puts(&id, &[("a", &rings(2)), ("b", &rings(3))]);
        runs();
        change();
        let older = desk.host.preview().get("older") == Some(&Value::Bool(true));
        assert!(older || desk.result().0 == "void", "{n}: {} {:?}", desk.host.preview().canonical(), desk.result());
    }
}

/// A version that was active comes back with the cell that it came from.
#[test]
fn a_restored_cell_ends_with_its_file() {
    let user = fresh("cells-restored-user");
    let desk = Desk::at_home("cells-restored-1", &user);
    let id = desk.receives(&[("a", &rings(2)), ("b", &rings(2))]);
    desk.shows_cell(&id, "b");
    desk.trust(&rings(2));
    let program = desk.activate().unwrap().1;
    drop(desk);
    let desk = Desk::at_home("cells-restored-2", &user);
    let id = desk.brings(FILE);
    let kept = json::object([
        ("text", text(&digest(&rings(2)))),
        ("closure", text(field(&program, "closure"))),
        ("author", text("imported")),
        ("script", text(&id)),
        ("cell", text("b")),
    ]);
    desk.host.restore(&program, &kept.canonical()).unwrap_or_else(|why| panic!("{why}"));
    desk.host.register("rings", TURN, TURN, KEY);
    let (run, _) = desk.pressed();
    assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
    let last = desk.host.ends(desk.host.session(), 0).1.pop().unwrap();
    assert_eq!((field(&last, "document"), field(&last, "cell")), (&*id, "b"), "{}", last.canonical());
    std::fs::write(desk.file(FILE), notebook(&[("b", &rings(4))])).unwrap();
    let (run, _) = desk.pressed();
    assert!(field(&run, "detail").contains(CHANGED), "{}", run.canonical());
}

/// A module of the library stays while a cell of an open notebook uses it.
#[test]
fn a_module_that_a_cell_uses_stays() {
    let desk = Desk::new("cells-library");
    desk.save(&cycles(2)).unwrap();
    let id = desk.receives(&[("a", &rings(2)), ("b", &caller("cycles@1"))]);
    let why = desk.remove("cycles", 1).unwrap_err();
    assert_eq!(why, "your module cycles@1 stays: the notebook rings.6nb, which is open, uses it");
    desk.closes(&id);
    desk.remove("cycles", 1).unwrap();
}
