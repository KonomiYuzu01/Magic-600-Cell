//! The solver's library as the window has it: scripts of a session that are saved as modules, and what the program answers of
//! them (`library.rs`, `packages.rs`).

use c600_digest::sha256_hex;
use c600_shell_host::overlay::m6h_overlay_copies;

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

    /// The panel's editor beside `host`.
    pub fn of(host: Host, name: &str, user: &str) -> Desk {
        let mut editor = std::ptr::null_mut();
        // The window's text field counts Unicode scalars. SAFETY: a writable handle.
        assert_eq!(unsafe { m6e_create(M6E_UNITS_SCALAR, &mut editor) }, M6E_OK);
        Desk { host, editor: Editor(editor), name: name.to_owned(), user: user.to_owned() }
    }

    pub fn call(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.host.ok(unsafe { m6h_overlay_copies(self.host.host, request.as_ptr(), request.len()) }, &request);
        self.host.answer()
    }

    /// The answer to `request`, which the host works out beside the frame, or its refusal.
    pub fn ask(&self, request: &Value) -> Result<Value, String> {
        self.answer_of(number(&self.call(request), "number"))
    }

    /// The answer with the number `asked`, or its refusal. The answers before it are passed over.
    pub fn answer_of(&self, asked: i64) -> Result<Value, String> {
        for _ in 0..20_000 {
            let taken = self.call(&self::request("take", &[]));
            if taken.get("number") == Some(&Value::Int(asked)) {
                return match taken.get("refused").and_then(Value::as_str) {
                    None => Ok(taken.get("answer").unwrap().clone()),
                    Some(why) => Err(why.to_owned()),
                };
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no answer to {asked}");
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

    /// Agrees to the text `source` of another author.
    pub fn agree(&self, source: &str) -> Result<Value, String> {
        self.ask(&request("agree", &[("digest", &sha256_hex(source.as_bytes()))]))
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
        self.host.came(field(&self.editor.set_text(source), "digest"), route, "");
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
