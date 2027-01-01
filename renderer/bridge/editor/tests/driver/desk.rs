//! The solver's library as the window has it: scripts of a session that are saved as modules, and what the program answers of
//! them (`library.rs`, `packages.rs`).

use std::collections::BTreeMap;

use c600_digest::sha256_hex;

use super::*;

/// The entry that has the key [`KEY`].
pub const TURN: &str = "turn";
pub const KEY: &str = "Ctrl+Shift+KeyR";
pub const NAMED: &str = "tool.mine.named";

pub fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

pub fn request(what: &str, more: &[(&str, &str)]) -> Value {
    let all = [("do", what)].into_iter().chain(more.iter().copied());
    Value::Object(all.map(|(name, value)| (name.to_owned(), text(value))).collect())
}

pub fn rows(value: &Value, key: &str) -> Vec<Value> {
    let list = value.get(key).and_then(Value::as_array);
    list.unwrap_or_else(|| panic!("no list `{key}` in {}", value.canonical())).to_vec()
}

pub fn number(value: &Value, key: &str) -> i64 {
    value.get(key).and_then(Value::as_i64).unwrap_or_else(|| panic!("no number `{key}` in {}", value.canonical()))
}

pub fn source(module: &str, imports: &str, body: &str) -> String {
    format!("edition \"6cs-1\";\nmodule {module} requires [];\n{imports}\n{body}")
}

/// A module whose `go` gives its word `times` times.
pub fn cycles(times: u32) -> String {
    let body = format!("export fn go(x: Word) -> Word effects [] {{\n    return w.power(x, {times});\n}}\n");
    source("cycles", "import w \"words\";\n", &body)
}

/// A module `name` that passes the call on to what `of` names.
pub fn passes(name: &str, of: &str) -> String {
    let body = "export fn go(x: Word) -> Word effects [] {\n    return c.go(x);\n}\n";
    source(name, &format!("import c \"{of}\";\n"), body)
}

/// The solver's script with one command, which calls `go` of what `of` names.
pub fn caller(of: &str) -> String {
    let body = "export command named() -> Word effects [] {\n    return c.go(word[1, 3]);\n}\n";
    source("mine", &format!("import c \"{of}\";\n"), body)
}

pub fn times(times: usize) -> Vec<i64> {
    [1, 3].repeat(times)
}

/// The program with an open session, the account's folder and the panel's editor.
pub struct Desk {
    pub host: Host,
    pub editor: Editor,
    pub name: String,
    /// The account's folder.
    pub user: String,
    /// The sheet that the program showed last of each text of another author, by the text's digest.
    pub sheets: RefCell<BTreeMap<String, String>>,
}

/// Puts every sheet in `answer` into `sheets`, that of the answer itself over those in its parts.
fn sheets_in(answer: &Value, sheets: &mut BTreeMap<String, String>) {
    match answer {
        Value::Object(of) => {
            of.values().for_each(|value| sheets_in(value, sheets));
            if let (Some(Value::String(digest)), Some(Value::String(sheet))) = (of.get("digest"), of.get("sheet")) {
                sheets.insert(digest.clone(), sheet.clone());
            }
        }
        Value::Array(of) => of.iter().for_each(|value| sheets_in(value, sheets)),
        _ => {}
    }
}

impl Desk {
    pub fn new(name: &str) -> Desk {
        Desk::over(name, &fresh(&format!("{name}-user")), false)
    }

    /// A start of the program over the account's folder `user`.
    pub fn over(name: &str, user: &str, safe_mode: bool) -> Desk {
        let host = Host::open(name);
        host.account_in(user, safe_mode);
        Desk::of(host, name, user)
    }

    /// A start of the program over the account's folder `user` with the solver's own solve beside it, which the first start
    /// makes. A session of [`Desk::over`] is apart from the account and leaves nothing in its record of the texts.
    pub fn at_home(name: &str, user: &str) -> Desk {
        let host = Host::start();
        host.account(user);
        let solve = format!("{user}-solve");
        let menu = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../research/jumbling/fixtures/wj-I_a.json");
        let place = [("session", text(&solve)), ("menu", text(menu.to_str().unwrap()))];
        if Path::new(&solve).exists() {
            host.solve("session.resume", json::object(place));
        } else {
            let [session, menu] = place;
            host.solve("session.new", json::object([session, menu, ("confirm", Value::Bool(true))]));
        }
        Desk::of(host, name, user)
    }

    /// The panel's editor beside `host`.
    pub fn of(host: Host, name: &str, user: &str) -> Desk {
        let mut editor = std::ptr::null_mut();
        // The window's text field counts Unicode scalars. SAFETY: a writable handle.
        assert_eq!(unsafe { m6e_create(M6E_UNITS_SCALAR, &mut editor) }, M6E_OK);
        let sheets = RefCell::default();
        Desk { host, editor: Editor(editor), name: name.to_owned(), user: user.to_owned(), sheets }
    }

    pub fn call(&self, request: &Value) -> Value {
        self.host.copies(request)
    }

    /// The answer to `request`, which the host works out beside the frame, or its refusal.
    pub fn ask(&self, request: &Value) -> Result<Value, String> {
        self.answer_of(number(&self.call(request), "number"))
    }

    /// The answer with the number `asked`, or its refusal. The answers before it are passed over.
    pub fn answer_of(&self, asked: i64) -> Result<Value, String> {
        let answer = self.host.copies_told(asked)?;
        sheets_in(&answer, &mut self.sheets.borrow_mut());
        Ok(answer)
    }

    /// Writes `source`, which came by `route`, into a script of the session and saves that as `name`: the script's document.
    pub fn write(&self, name: &str, source: &str, route: &str) -> String {
        let (made, _) = self.host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
        let id = field(made.get("document").expect("a document"), "document").to_owned();
        // The editor shows the new empty script.
        self.host.came(&sha256_hex(b""), "typed", "");
        self.host.edit_script(&id, source);
        self.host.came(&sha256_hex(source.as_bytes()), route, "");
        let folder = fresh(&format!("{}-{name}", self.name));
        std::fs::create_dir_all(&folder).unwrap();
        let to = text(&format!("{}/{name}.6cs", self.host.grant(&folder)));
        let args = json::object([("document", text(&id)), ("destination", to)]);
        self.host.document_row("file.document.save_as", &args);
        self.host.came(&sha256_hex(b""), "typed", "");
        id
    }

    /// Ends the script `id`, so that the session has it no longer.
    pub fn end(&self, id: &str) {
        self.host.document_row("file.document.close", &json::object([("document", text(id))]));
    }

    /// The solver writes `source` and saves it as a module: the answer of that.
    pub fn save(&self, source: &str) -> Result<Value, String> {
        self.save_from(source, "typed")
    }

    pub fn save_from(&self, source: &str, route: &str) -> Result<Value, String> {
        let id = self.write("module", source, route);
        let saved = self.ask(&request("save", &[("text", source)]));
        self.end(&id);
        saved
    }

    pub fn list(&self) -> Value {
        self.ask(&request("list", &[])).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The row of the module `name` in the list's library.
    pub fn row(&self, name: &str) -> Value {
        let all = rows(&self.list(), "library");
        all.iter().find(|row| field(row, "name") == name).unwrap_or_else(|| panic!("no {name}")).clone()
    }

    /// The version `number` of the module `name` in the list's library.
    pub fn version(&self, name: &str, number: i64) -> Value {
        let all = rows(&self.row(name), "versions");
        all.into_iter().find(|one| self::number(one, "version") == number).expect("a version")
    }

    /// Agrees to the text `source` of another author, as the program showed it last or as the list shows it now.
    pub fn agree(&self, source: &str) -> Result<Value, String> {
        let digest = sha256_hex(source.as_bytes());
        let shown = || self.sheets.borrow().get(&digest).cloned();
        let shown = shown().or_else(|| self.ask(&request("list", &[])).ok().and_then(|_| shown()));
        self.agree_to(source, &shown.unwrap_or_else(|| sha256_hex(b"no sheet")))
    }

    /// Agrees to what `sheet` shows of the text `source`.
    pub fn agree_to(&self, source: &str, sheet: &str) -> Result<Value, String> {
        self.ask(&request("agree", &[("digest", &sha256_hex(source.as_bytes())), ("sheet", sheet)]))
    }

    /// What the program shows of the open script with the text `source`.
    pub fn sheet(&self, source: &str) -> Result<Value, String> {
        self.ask(&request("script", &[("digest", &sha256_hex(source.as_bytes()))]))
    }

    /// The file `name` of the folder that the solver keeps scripts in.
    pub fn file(&self, name: &str) -> PathBuf {
        let folder = PathBuf::from(format!("{}-scripts", self.user));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(name)
    }

    /// Opens the file `name` and shows it: the script's document.
    pub fn opens(&self, name: &str) -> String {
        let id = self.brings(name);
        self.shows(&id);
        id
    }

    /// Opens the script `name` while the field shows another one.
    pub fn brings(&self, name: &str) -> String {
        let file = self.file(name);
        let file = format!("{}/{name}", self.host.grant(file.parent().unwrap().to_str().unwrap()));
        let (opened, _) =
            self.host.invoke_with("file.document.open", &json::object([("file", text(&file))]).canonical());
        assert_eq!(status(&opened), "completed", "{}", opened.canonical());
        field(opened.get("document").expect("a document"), "document").to_owned()
    }

    /// The field shows the open script `id`.
    pub fn shows(&self, id: &str) {
        let contents = field(&self.host.document(id), "contents").to_owned();
        let named = Value::Array(vec![text(id)]).canonical();
        self.host.came(&sha256_hex(contents.as_bytes()), "opened", &named);
        self.shown(&contents);
    }

    /// The solver types until the shown script `id` is `source`.
    pub fn types(&self, id: &str, source: &str) {
        self.host.changed();
        self.host.edit_script(id, source);
        self.host.came(&sha256_hex(source.as_bytes()), "typed", "");
        self.shown(source);
    }

    /// A new script of the session with the text `source`, which the program gave, as the window opens one from the library.
    pub fn gives(&self, source: &str) -> String {
        let (made, _) = self.host.invoke_with("file.document.new", r#"{"kind":"script"}"#);
        let id = field(made.get("document").expect("a document"), "document").to_owned();
        self.host.edit_script(&id, source);
        self.shows(&id);
        id
    }

    /// Closes the script `id`, saved or not.
    pub fn closes(&self, id: &str) {
        let args = json::object([("document", text(id)), ("discard", Value::Bool(true))]);
        self.host.document_row("file.document.close", &args);
    }

    pub fn remove(&self, name: &str, number: i64) -> Result<Value, String> {
        self.ask(&request("remove", &[("name", field(&self.version(name, number), "digest"))]))
    }

    /// The answer to bringing the version `number` of `name` back, which has the digest `digest`.
    pub fn restore(&self, name: &str, number: i64, digest: &str) -> Result<Value, String> {
        let of =
            [("do", text("restore")), ("name", text(name)), ("version", Value::Int(number)), ("digest", text(digest))];
        self.ask(&json::object(of))
    }

    /// What the host has for the script `source`, as the panel asks for it.
    pub fn stands(&self, source: &str) -> Value {
        self.call(&request("stands", &[("text", source)]))
    }

    /// Gives `source` and what the host has for it to the editor.
    pub fn show(&self, source: &str) {
        self.show_from(source, "typed");
    }

    /// The same for a text that came by `route`, with the class that the host has for it.
    pub fn show_from(&self, source: &str, route: &str) {
        // Into a new empty script, since a text that is typed over another one goes on being that one's.
        self.host.came(&sha256_hex(b""), "typed", "");
        self.host.came(&sha256_hex(source.as_bytes()), route, "");
        self.shown(source);
    }

    /// Gives the editor `source`, which the host was told of last, with the class and the modules that the host has for it.
    pub fn shown(&self, source: &str) {
        self.editor.set_text(source);
        let author = field(&self.host.answer(), "author").to_owned();
        assert_eq!(self.editor.set_author(&author), M6E_OK, "{}", self.editor.error());
        let stands = self.stands(source).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6e_set_modules(self.editor.0, stands.as_ptr(), stands.len()) };
        assert_eq!(code, M6E_OK, "{}", self.editor.error());
    }

    pub fn check(&self, source: &str) -> Result<Value, String> {
        self.show(source);
        self.checked()
    }

    /// Checks the text that is shown.
    fn checked(&self) -> Result<Value, String> {
        match self.editor.check() {
            (M6E_OK, answer) => Ok(parse(&answer)),
            (_, why) => Err(why),
        }
    }

    /// Checks and activates `source`: the check's answer.
    pub fn install(&self, source: &str) -> Value {
        self.install_from(source, "typed").unwrap_or_else(|why| panic!("{why}")).0
    }

    /// Checks and activates `source`, which came by `route`: the check's answer and the program, or the refusal of the editor
    /// or of the host.
    pub fn install_from(&self, source: &str, route: &str) -> Result<(Value, Value), String> {
        self.show_from(source, route);
        self.activate()
    }

    /// The same for the text that is shown.
    pub fn activate(&self) -> Result<(Value, Value), String> {
        let checked = self.checked()?;
        let expected = checked.get("active").and_then(Value::as_str).map(unhex);
        let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
        let code = self.editor.activate(field(&checked, "module"), expected, candidate, reference);
        let program = self.editor.ok(code, "activate").get("program").expect("the active program").clone();
        if self.host.set_program(&program) != M6H_OK {
            return Err(self.host.error());
        }
        for entry in rows(&program, "entries") {
            let entry = entry.as_str().unwrap();
            // A row stays registered over the versions of its module.
            let key = if entry == TURN { KEY } else { "" };
            let _ = self.host.register(field(&program, "module"), entry, entry, key);
        }
        Ok((checked, program))
    }

    pub fn run(&self) -> (Value, Value) {
        let (receipt, _) = self.host.invoke(NAMED);
        assert_eq!(status(&receipt), "running", "{}", receipt.canonical());
        self.host.ran()
    }

    /// The word that the script's run gives, which is the open preview then.
    pub fn word(&self) -> Vec<i64> {
        let (run, result) = self.run();
        assert_eq!(field(&run, "status"), "completed", "{}", run.canonical());
        assert_eq!(field(&result, "state"), "preview", "{}", result.canonical());
        rows(&result, "word").iter().map(|letter| letter.as_i64().unwrap()).collect()
    }

    /// Every file of the archive, by its name.
    pub fn files(&self) -> Vec<(String, Vec<u8>)> {
        let modules = Path::new(&self.user).join("modules");
        let mut files = Vec::new();
        for before in ["", "removed/", "consents/"] {
            for entry in std::fs::read_dir(modules.join(before)).into_iter().flatten().map(Result::unwrap) {
                if entry.path().is_file() {
                    let name = format!("{before}{}", entry.file_name().to_string_lossy());
                    files.push((name, std::fs::read(entry.path()).unwrap()));
                }
            }
        }
        files.sort();
        files
    }
}
