//! K2 P4-04 with the host's own reader ([`c600_tools::workspace::Reader`], as `c600-lp3-source` installs it): a macro
//! that `macro.save` writes is admitted when the draft that names it is previewed, in this session and after a reopen
//! whose reader keeps no block of this one. Headless; no Windows evidence.

mod process_support;

use c600_command::{
    code, solving, CommandLayer, Completion, CompletionKind, MemoryStore, Provenance, Shell, Status, MACRO_SAVE_ROW,
    RECORD_ROW,
};
use c600_digest::sha256;
use c600_kernel::json::{self, Value as Json};
use c600_kernel::ProtectedSet;
use c600_run::provenance::{self, field, Author, Producer, Profile};
use c600_tools::tool;
use c600_tools::workspace;
use process_support::{kernel, secret};

const CORE: &str = "solving/draft/core";

fn text(s: &str) -> Json {
    Json::String(s.into())
}

fn letters(moves: &[i64]) -> Json {
    Json::Array(moves.iter().copied().map(Json::Int).collect())
}

fn save(name: &str, word: Json) -> Json {
    json::object([("confirm", Json::Bool(true)), ("name", text(name)), ("word", word)])
}

fn recipe(moves: &[i64]) -> Json {
    json::object([("recipe", Json::Array(vec![json::object([("kind", text("word")), ("moves", letters(moves))])]))])
}

fn add(name: &str) -> Json {
    let reference = json::object([("record", text(&format!("macro/{name}"))), ("version", Json::Int(1))]);
    json::object([("macro", reference), ("phase", text("Core"))])
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

fn fixture() -> Fixture {
    let (kernel, none) = (kernel(), ProtectedSet::none());
    let solved = kernel.solved();
    let store = MemoryStore::default();
    let layer = CommandLayer::new(kernel, workspace::table(), secret(), store, "macros", solved, none);
    Fixture { layer, shell: Shell::new(secret(), "shell") }
}

impl Fixture {
    fn write(&mut self, row: &str, args: Json) {
        let answer = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert!(
            matches!(answer, Status::Completed(Completion { kind: CompletionKind::Workspace, .. })),
            "{row}: {answer:?}"
        );
    }

    /// The letters of the previewed draft, or the refusal's code.
    fn preview(&mut self) -> Result<Vec<i64>, &'static str> {
        let args = json::object([("draft", solving::draft_ref())]);
        let answer = self.shell.invoke(&mut self.layer, "operation.preview", args).unwrap().status;
        if let Some(code) = answer.code() {
            return Err(code);
        }
        assert_eq!(self.layer.run_jobs(), 1);
        Ok(self.layer.preview().unwrap().resolved.as_ref().unwrap().letters.clone())
    }

    fn block(&self, name: &str) -> &str {
        &self.layer.record(name).unwrap().provenance
    }

    /// Another start of the host on the same journal: its reader keeps nothing.
    fn again(&self) -> Fixture {
        let mut layer = CommandLayer::open(kernel(), workspace::table(), secret(), self.layer.store().clone()).unwrap();
        assert_eq!(layer.recovery(), None);
        workspace::install(&mut layer);
        Fixture { layer, shell: Shell::new(secret(), "again") }
    }
}

#[test]
fn an_inline_macro_is_admitted_by_the_hosts_reader() {
    let mut f = fixture();
    let reader = workspace::install(&mut f.layer);
    f.write(MACRO_SAVE_ROW, save("m", recipe(&[3, -7, 12])));
    let block = f.block("macro/m").to_owned();
    reader.check(block.as_bytes()).unwrap();
    assert_eq!(provenance::read(block.as_bytes()).unwrap(), provenance::manual(&tool::contract()));
    f.write("macro.add", add("m"));
    assert_eq!(f.preview(), Ok(vec![3, -7, 12]));
    assert_eq!(f.again().preview(), Ok(vec![3, -7, 12]));
}

/// The old text does not read as a block, so the reader refuses it, and it stays unreadable. The macro it stands on is
/// the solver's own inline word, and the reader is asked about that word.
#[test]
fn a_macro_with_the_old_text_is_admitted_as_the_solvers_word() {
    let mut f = fixture();
    f.write(MACRO_SAVE_ROW, save("old", recipe(&[5])));
    assert_eq!(f.block("macro/old"), "macro.save");
    let mut again = f.again();
    let reader = workspace::install(&mut again.layer);
    assert_eq!(reader.check(b"macro.save").unwrap_err().code, code::PROVENANCE_INCOMPATIBLE);
    again.write("macro.add", add("old"));
    assert_eq!(again.preview(), Ok(vec![5]));
}

/// A phase that holds a tool's output gives a macro with that tool's block among its parts, so what the reader refuses in
/// the phase it refuses in the macro (BND.84, BND.85), and saving opens no way round it. Policy table version 1 admits the
/// word of the solver's own tool, whose preview names the tool, and refuses an imported one's.
#[test]
fn a_saved_phase_does_not_hide_the_solvers_own_tool() {
    let mut f = fixture();
    workspace::install(&mut f.layer);
    let produced = |author| {
        let producer = Producer {
            contract: tool::contract(),
            checker: Some(tool::checker()),
            author,
            module: sha256(b"a module\n"),
            entry: "run".into(),
            profile: Profile::Solving,
        };
        String::from_utf8(provenance::canonical(&provenance::program(&producer, false, &[]))).unwrap()
    };
    for (name, author) in [("shipped", Author::BuiltIn), ("mine", Author::Own), ("theirs", Author::Imported)] {
        let args = [("payload", letters(&[2])), ("provenance", text(&produced(author))), ("record", text(name))];
        f.write(RECORD_ROW, json::object(args));
    }
    let phase = |word: Json| json::object([("phase", text("Core")), ("word", word)]);
    let stored = |name: &str| json::object([("record", text(name))]);
    f.write("operation.phase.edit", phase(json::object([("text", text("word[1]"))])));
    f.write("macro.add", json::object([("macro", stored("shipped")), ("phase", text("Core"))]));
    f.write(MACRO_SAVE_ROW, save("whole", stored(CORE)));
    let read = provenance::read(f.block("macro/whole").as_bytes()).unwrap();
    assert_eq!(field::parts(&read), [sha256(produced(Author::BuiltIn).as_bytes())]);
    f.write("operation.phase.edit", phase(json::object([("text", text("word[]"))])));
    f.write("macro.add", add("whole"));
    assert_eq!(f.preview(), Ok(vec![1, 2]));
    assert_eq!(f.again().preview(), Ok(vec![1, 2]));

    let refused = |f: &mut Fixture, row: &str, args: Json| {
        f.shell.invoke(&mut f.layer, row, args).unwrap().status.code().map(str::to_owned)
    };
    let direct = refused(&mut f, "macro.add", json::object([("macro", stored("theirs")), ("phase", text("Core"))]));
    assert_eq!(direct.as_deref(), Some(code::NOT_GRANTED));
    f.write(MACRO_SAVE_ROW, save("tool", stored("theirs")));
    assert_eq!(refused(&mut f, "macro.add", add("tool")).as_deref(), Some(code::NOT_GRANTED));

    f.write(MACRO_SAVE_ROW, save("own", stored("mine")));
    f.write("operation.phase.edit", phase(json::object([("text", text("word[]"))])));
    for operand in [json::object([("macro", stored("mine")), ("phase", text("Core"))]), add("own")] {
        f.write("macro.add", operand);
        f.preview().unwrap();
        let source = f.layer.preview().unwrap().source.as_ref().expect("the tool's label");
        assert_eq!(source.get("author"), Some(&text("own")));
        assert_eq!(source.get("producer"), Some(&text("program")));
    }
}
