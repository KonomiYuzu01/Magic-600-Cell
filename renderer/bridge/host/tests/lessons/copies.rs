//! What the tests of the lessons share: the maker's starts, and one program with a solve and the practice copy of a level.

use super::*;
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_shell_host::lessons::start::Begin;

pub fn kernel() -> &'static Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).unwrap()))
}

pub fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("lesson-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The starts, made once by the maker.
pub fn starts() -> &'static Path {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    MADE.get_or_init(|| {
        let out = folder("starts").join("practice");
        let assets = checkout().join("assets");
        let maker = Command::new(env!("CARGO_BIN_EXE_c600-k2-lessons"))
            .args([Path::new("--assets"), &assets, Path::new("--menu"), &stand::menu(), Path::new("--out"), &out])
            .output()
            .unwrap();
        assert!(maker.status.success(), "{}", String::from_utf8_lossy(&maker.stderr));
        out
    })
}

pub fn ints(numbers: &[i64]) -> Value {
    Value::Array(numbers.iter().map(|&n| Value::Int(n)).collect())
}

pub fn letters(moves: &[i64]) -> Value {
    let step = json::object([("kind", text("word")), ("moves", ints(moves))]);
    json::object([("recipe", Value::Array(if moves.is_empty() { vec![] } else { vec![step] }))])
}

pub fn draft() -> Value {
    json::object([("draft", json::object([("record", text("solving/draft"))]))])
}

pub fn back(word: &[i64]) -> Vec<i64> {
    word.iter().rev().map(|letter| -letter).collect()
}

pub fn turned(state: &Snapshot, word: &[i64]) -> Snapshot {
    match kernel().derive(state, &kernel().word(word).unwrap(), &ProtectedSet::none()).unwrap() {
        Derivation::Derived(made) => made.state,
        refused => panic!("{refused:?}"),
    }
}

pub fn exact() -> &'static Arc<Exact> {
    static EXACT: OnceLock<Arc<Exact>> = OnceLock::new();
    EXACT.get_or_init(|| c600_shell_host::preload::load_exact(&checkout().join("assets")).unwrap())
}

pub fn pinned() -> &'static Arc<Menu> {
    static MENU: OnceLock<Arc<Menu>> = OnceLock::new();
    MENU.get_or_init(|| {
        let file = json::parse(&std::fs::read(stand::menu()).unwrap()).unwrap();
        Arc::new(Menu::from_record(exact(), &at(&file, "menu")).unwrap())
    })
}

/// The start state of `level`, which is none of the jumbled puzzle.
pub fn start(level: &str) -> Snapshot {
    let record = starts().join(&lessons().level(level).unwrap().start).join("fixture.json");
    match c600_shell_host::lessons::start::read(kernel(), exact(), pinned(), &record).unwrap().begin {
        Begin::State(state) => state,
        Begin::Word(_) => panic!("{level} begins behind a word"),
    }
}

/// The arguments of `twist.apply` for the turn `item` of cap 0.
pub fn rotation(item: u32) -> Value {
    of_cap(0, item)
}

/// The same for the turn `item` of `cap`.
pub fn of_cap(cap: i64, item: u32) -> Value {
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
    let rotation = json::object([
        ("menu", json::object([("order", text(order)), ("set", text(set))])),
        ("operation", json::object([("kind", text("menu_direct"))])),
        ("request", text(&format!("LX9B1|M|{set}|{order}|{item}\n"))),
    ]);
    json::object([("cap", Value::Int(cap)), ("rotation", rotation)])
}

/// One program with the settings in `user`, a solve, and the practice copy of a level.
pub struct Try {
    pub stand: Stand,
    pub home: PathBuf,
    pub level: &'static str,
}

impl Try {
    pub fn new(level: &'static str) -> Try {
        let run = Try::settings(level, folder(level));
        run.stand.create(&run.home.join("solve"), false);
        run.open(level);
        run
    }

    /// Before there is a solve.
    pub fn settings(level: &'static str, home: PathBuf) -> Try {
        let run = Try { stand: Stand::new(), home, level };
        let user = run.home.join("user");
        let user = user.to_str().unwrap();
        // SAFETY: a live handle and readable bytes.
        run.stand.must(unsafe { m6h_overlay_open(run.stand.host, user.as_ptr(), user.len(), 0) });
        run
    }

    pub fn open(&self, level: &str) {
        let record = starts().join(&lessons().level(level).unwrap().start).join("fixture.json");
        let args = [
            ("session", path(&self.home.join(level))),
            ("menu", path(&stand::menu())),
            ("fixture", path(&record)),
            ("confirm", Value::Bool(true)),
        ];
        self.stand.row("session.practice", json::object(args)).unwrap();
        self.stand.settle();
    }

    pub fn ask(&self, request: &Value) -> Result<Value, Broken> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.stand.ok(unsafe { m6h_lesson(self.stand.host, request.as_ptr(), request.len()) })?;
        Ok(self.stand.answer())
    }

    pub fn list(&self) -> Value {
        self.ask(&json::object([("read", text("list"))])).unwrap()
    }

    /// Checks the level with `answer`; the names of the points that are not done. The check changes nothing of the copy,
    /// and the mark is there when and only when the level is passed, or was before.
    pub fn missing(&self, answer: Value) -> Vec<String> {
        let asked = json::object([("check", text(self.level)), ("answer", answer)]);
        let (before, marked) = (self.stand.status(), self.marked(self.level));
        let told = loop {
            let told = self.ask(&asked).unwrap();
            if told.get("pending").is_none() {
                break told;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(self.stand.status(), before, "a check changes nothing");
        let points = at(&told, "points").as_array().unwrap().to_vec();
        let missing: Vec<String> =
            points.iter().filter(|p| at(p, "done") != Value::Bool(true)).map(|p| word(p, "name")).collect();
        let passed = !points.is_empty() && missing.is_empty();
        assert_eq!(at(&told, "passed"), Value::Bool(passed));
        assert_eq!(at(&told, "marks/fault"), Value::Null);
        assert_eq!(self.marked(self.level), marked || passed, "the mark is that of the check");
        missing
    }

    /// The same without an answer.
    pub fn undone(&self) -> Vec<String> {
        self.missing(json::object([]))
    }

    /// What the review page says that the solver made in the copy of `level`.
    pub fn made(&self, level: &str) -> Vec<(String, String)> {
        let list = self.list();
        let held = |key: &str| at(&list, key).as_array().unwrap().to_vec();
        let of = |row: &Value| word(row, "level") == level;
        let mut parts = ["parts", "branches"].into_iter().flat_map(held);
        let part = parts.find(|part| at(part, "levels").as_array().unwrap().iter().any(of)).unwrap();
        let page = self.ask(&json::object([("review", at(&part, "part"))])).unwrap();
        let made = at(at(&page, "levels").as_array().unwrap().iter().find(|row| of(row)).unwrap(), "made");
        made.as_array().unwrap().iter().map(|made| (word(made, "kind"), word(made, "name"))).collect()
    }

    pub fn marked(&self, level: &str) -> bool {
        let list = self.list();
        let held = |key: &str| at(&list, key).as_array().unwrap().to_vec();
        let parts = ["parts", "branches"].into_iter().flat_map(held);
        let mut levels = parts.flat_map(|part| at(&part, "levels").as_array().unwrap().to_vec());
        levels.any(|row| word(&row, "level") == level && at(&row, "passed") == Value::Bool(true))
    }

    pub fn done(&self, row: &str, args: Value) -> Value {
        self.stand.done(row, args).unwrap_or_else(|why| panic!("{why}"))
    }

    pub fn refused(&self, row: &str, args: Value, code: &str) {
        let why = self.stand.done(row, args).expect_err("the lock holds");
        assert!(why.contains(code), "{why}");
    }

    pub fn undo(&self) {
        let hint = at(&self.stand.status(), "mechanical/undo");
        self.done("session.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))]));
    }

    pub fn phase(&self, phase: &str, moves: &[i64]) {
        self.done("operation.phase.edit", json::object([("phase", text(phase)), ("word", letters(moves))]));
    }

    pub fn preview(&self) {
        self.done("operation.preview", draft());
    }

    /// Previews and commits what stands in the draft.
    pub fn commit(&self) {
        self.preview();
        self.stand.present();
        let preview = at(&self.stand.preview_state(), "preview");
        self.done("operation.execute", json::object([("preview", preview)]));
    }

    /// Commits `moves` as one word.
    pub fn turn(&self, moves: &[i64]) {
        self.phase("Prepare", moves);
        self.phase("Core", &[]);
        self.phase("Cleanup", &[]);
        self.commit();
    }

    /// Drafts one turn as a twist key does.
    pub fn twist(&self, phase: &str, cap: i64, item: u32) {
        let Value::Object(mut args) = of_cap(cap, item) else { unreachable!() };
        args.insert("phase".to_owned(), text(phase));
        self.done("operation.phase.append_twist", Value::Object(args));
    }

    /// The macro `name` of `moves` as it comes from a file, which the solver wrote from a macro of their own.
    pub fn imported(&self, name: &str, moves: &[i64]) -> Value {
        let docs = self.home.join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        self.stand.open_folder(&docs).unwrap();
        let file = format!("{}/mine.c600macros", word(&self.stand.answer(), "folder"));
        let mine = self.macro_of("mine", moves);
        let export = json::object([("destination", text(&file)), ("macros", Value::Array(vec![mine]))]);
        self.done("file.macro.export", export);
        let receipt = self.done("file.macro.check", json::object([("file", text(&file))]));
        let found = at(&receipt, "value");
        let checked = [("check", at(&found, "check")), ("file", text(&file)), ("sha256", at(&found, "sha256"))];
        let import = [
            ("checked", json::object(checked)),
            ("confirm", Value::Bool(true)),
            ("rename", json::object([("mine", text(name))])),
        ];
        self.done("file.macro.import", json::object(import));
        json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))])
    }

    pub fn macro_of(&self, name: &str, moves: &[i64]) -> Value {
        let args = [("name", text(name)), ("word", letters(moves)), ("confirm", Value::Bool(true))];
        self.done("macro.save", json::object(args));
        json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))])
    }

    pub fn add(&self, phase: &str, reference: &Value) {
        self.done("macro.add", json::object([("macro", reference.clone()), ("phase", text(phase))]));
    }

    pub fn core(&self, reference: &Value) {
        self.phase("Core", &[]);
        self.add("Core", reference);
    }

    pub fn target(&self, place: i64) {
        let orbit = kernel().position_orbits()[place as usize];
        self.done("orbit.switch", json::object([("orbit", Value::Int(orbit.into()))]));
        let args = json::object([("piece", Value::Int(place)), ("destination", Value::Int(place))]);
        self.done("target.current.set", args);
    }

    pub fn lock(&self, orbits: &[i64]) {
        let args = json::object([("orbits", ints(orbits)), ("confirm", Value::Bool(true))]);
        self.done("protection.orbit.set", args);
    }

    /// Closes the layer `name` over whole orbits and single places.
    pub fn layer(&self, name: &str, orbits: &[i64], places: &[i64]) {
        let none = || Value::Array(Vec::new());
        let holds = [("places", ints(places)), ("pieces", none()), ("groups", none()), ("orbits", ints(orbits))];
        let args = [("name", text(name)), ("holds", json::object(holds)), ("on", Value::Bool(true))];
        self.done("protection.layer.save", json::object(args));
    }

    pub fn head(&self) -> String {
        word(&self.stand.status(), "revision/digest")
    }
}

pub const NOTHING: [&str; 0] = [];
