//! What a caller gets from every way to make or leave a session, field by field, against what it got when a session was
//! still built in its own folder: `4b3f7f1f.txt` holds the lines of [`answers`] at that commit.

use std::collections::BTreeMap;

use super::*;
use c600_digest::sha256_hex;
use c600_shell_host::research::{m6h_research_close, m6h_research_open, m6h_research_status};

/// Every field of an answer that a run gave, by the call and the field's name.
#[derive(Default)]
struct Answers(BTreeMap<String, String>);

impl Answers {
    fn add(&mut self, root: &Path, call: &str, value: &Value) {
        match value {
            Value::Object(fields) => {
                for (name, value) in fields {
                    self.add(root, &format!("{call}/{name}"), value);
                }
            }
            Value::Array(values) if !values.is_empty() => {
                for (at, value) in values.iter().enumerate() {
                    self.add(root, &format!("{call}/{at}"), value);
                }
            }
            // A path is written with either sign, and in JSON with two of the one.
            value => {
                let text = value.canonical().replace("\\\\", "/");
                let root = root.to_str().unwrap().replace('\\', "/");
                self.0.insert(call.to_owned(), text.replace(&root, "<root>"));
            }
        }
    }

    /// The lists that do not depend on how a session is made, by their digest alone, and the names of the palette's rows.
    fn host(&mut self, run: &Run, call: &str) {
        unsafe {
            run.ok(m6h_palette(run.0));
            let palette = run.answer();
            self.0.insert(format!("{call} palette"), sha256_hex(palette.canonical().as_bytes()));
            let entries = palette.get("entries").and_then(Value::as_array).unwrap();
            let mut rows: Vec<&str> = entries.iter().map(|entry| entry.get("row").unwrap().as_str().unwrap()).collect();
            rows.sort_unstable();
            self.0.insert(format!("{call} rows"), rows.join(" "));
            run.ok(overlay::m6h_overlay_state(run.0));
            self.0.insert(format!("{call} overlay"), sha256_hex(run.answer().canonical().as_bytes()));
        }
    }

    /// The names of the files in the session's folder, and the rows of its journal.
    fn folder(&mut self, call: &str, folder: &Path) {
        let names = contents(folder).into_keys().filter(|at| at.is_file()).map(|at| {
            let name = at.strip_prefix(folder).unwrap().to_str().unwrap().replace('\\', "/");
            // An object's name is the digest of its bytes, which may hold the session's own name.
            name.split('/').map(|part| if part.len() == 64 { "<object>" } else { part }).collect::<Vec<_>>().join("/")
        });
        self.0.insert(format!("{call} files"), names.collect::<Vec<_>>().join(" "));
        let journal = c600_session::journal::scan(&fs::read(folder.join("journal")).unwrap());
        let rows = journal.payloads.iter().map(|payload| {
            let record = json::parse(payload).unwrap();
            let row = record.get("transaction").and_then(|t| t.get("row")).unwrap_or_else(|| at(&record, "record"));
            row.as_str().unwrap().to_owned()
        });
        self.0.insert(format!("{call} journal"), rows.collect::<Vec<_>>().join(" "));
    }
}

fn receipts(run: &Run) -> Value {
    let mut latest = 0;
    run.ok(unsafe { results::m6h_receipts(run.0, 0, &mut latest) });
    run.answer()
}

fn research(run: &Run, folder: &Path, reopen: u32) -> Value {
    let at = folder.to_str().unwrap();
    run.ok(unsafe { m6h_research_open(run.0, at.as_ptr(), at.len(), reopen) });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        run.ok(unsafe { m6h_research_status(run.0) });
        let status = run.answer();
        if status.get("state") != Some(&text("loading")) {
            return status;
        }
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn once(root: &Path) -> BTreeMap<String, String> {
    let mut all = Answers::default();
    let menu_file = menu().as_str().unwrap().to_owned();
    for (name, puzzle) in [("direct", M6H_PUZZLE_JUMBLE_OFF), ("direct jumble", M6H_PUZZLE_JUMBLE_ON)] {
        let run = Run::new();
        let folder = root.join(name);
        let at = folder.to_str().unwrap();
        let (mut revision, none) = (u64::MAX, ptr::null());
        run.ok(unsafe {
            let (menu, len) = (menu_file.as_ptr(), menu_file.len());
            m6h_open_session(run.0, puzzle, at.as_ptr(), at.len(), menu, len, none, 0, &mut revision)
        });
        all.0.insert(format!("{name} revision"), revision.to_string());
        all.host(&run, name);
        run.ok(unsafe { m6h_state_digest(run.0) });
        all.add(root, &format!("{name} state"), &run.answer());
        run.key();
        all.add(root, &format!("{name} receipts"), &receipts(&run));
        let mut pass = 9;
        run.ok(unsafe { m6h_close_session(run.0, revision, &mut pass) });
        all.0.insert(format!("{name} close passed"), pass.to_string());
        all.add(root, &format!("{name} close"), &run.answer());
        all.folder(name, &folder);
    }

    let run = Run::new();
    let fixture = root.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(&menu_file), &fixture, &["KeyK", "KeyJ"]).unwrap();
    let solve = root.join("solve");
    all.add(root, "new", &run.create(&solve));
    all.host(&run, "new");
    all.add(root, "new receipts", &receipts(&run));
    run.key();
    all.add(root, "new, a key, receipts", &receipts(&run));
    let next = root.join("next");
    all.add(root, "new after another", &run.jumble(&next));
    all.host(&run, "new after another");
    all.folder("new after another", &next);
    run.invoke("session.undo", step(&run.status(), "undo"));
    all.add(root, "undo of the new one", &run.status());
    all.add(root, "new by a row", &run.invoke("session.new", new_args(&root.join("by-row"))));
    all.add(root, "new by a row, then", &run.status());
    run.invoke("session.undo", step(&run.status(), "undo"));
    let practice = json::object([
        ("session", path(&root.join("practice"))),
        ("fixture", path(&fixture.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = run.row("session.practice", practice);
    all.add(root, "practice", &copy);
    all.host(&run, "practice");
    all.folder("practice", &root.join("practice"));
    let Value::Object(mut leave) = at(&copy, "practice").clone() else { panic!() };
    leave.insert("confirm".into(), Value::Bool(true));
    all.add(root, "the end of practice", &run.row("session.practice", Value::Object(leave)));
    let reset = json::object([("session", at(&run.status(), "session").clone()), ("confirm", Value::Bool(true))]);
    all.add(root, "reset", &run.row("session.reset", reset.clone()));
    run.invoke("session.undo", step(&run.status(), "undo"));
    all.add(root, "reset by a row", &run.invoke("session.reset", reset));
    all.folder("reset", &solve);
    run.close();
    all.add(root, "close", &run.answer());
    all.add(root, "resume", &run.resume(&next));
    run.close();

    let place = root.join("research");
    for (name, reopen) in [("research", 0), ("research again", 1)] {
        all.add(root, name, &research(&run, &place, reopen));
        all.folder(name, &place);
        run.ok(unsafe { m6h_research_close(run.0) });
    }
    all.0
}

/// The answers as lines `field = value`. What two runs do not share says so.
pub fn answers() -> Vec<String> {
    let [one, other] = ["a", "b"].map(|name| {
        let tmp = Temp::new(&format!("answers-{name}"));
        once(&tmp.0)
    });
    let line = |(field, value): (&String, &String)| match other.get(field) {
        Some(same) if same == value => format!("{field} = {value}"),
        _ => format!("{field} = <varies>"),
    };
    one.iter().map(line).collect()
}
