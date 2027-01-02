//! K2's package C1 through the host's C interface, over the fake core: the overlay's life from the start to a write that
//! is undone, safe mode, a damaged file, live grip/tool interactions, and the check of the kernel's files and verified
//! menu/runtime inputs before a session or runtime opens. Every result is a synthetic fixture outcome, not a GPU run
//! and not input evidence.

mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_overlay::kernel::{LIST, LIST_PART, RECORD};
use c600_overlay::{Overlay, Store, WriteStep, FILE, LOCK, VERSIONS};
use c600_render::FakeCore;
use c600_session::disk::{Disk, FsDisk};
use c600_shell_host::overlay::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::results::{m6h_job_result, m6h_receipts};
use c600_shell_host::services::m6h_open_folder;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};
use sample::{folder, FULL, PRODUCT, WITH_TOOL};

/// An overlay whose one binding gives a non-protected router row (`display.frame.toggle`) an extra key.
const F8: &str = r#"{"format": "magic600-overlay", "version": 1,
  "keymap": [{"key": "F8", "context": "global", "command": "display.frame.toggle"}]}"#;

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: &Path) -> &str {
    path.to_str().expect("a UTF-8 path")
}

/// The value at `at`, field names separated by `/`.
fn field(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |value, key| {
        value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

/// A JSON text a call sizes and writes as [`m6h_answer`] does.
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    /// The folder of the test: the session goes in `session`, the overlay in `user`.
    folder: PathBuf,
    /// The modules that the open session was told of, each with its closure and its check.
    active: RefCell<BTreeMap<String, (String, String)>>,
    /// Why the last run of a script was not taken.
    not_taken: RefCell<Option<String>>,
}

impl Run {
    /// A host on the fake core over `assets`, with no session.
    fn create(name: &str, assets: &Path) -> Run {
        Run::over_table(name, assets, &functions())
    }

    /// [`Run::create`] over the core's functions as `table` has them.
    fn over_table(name: &str, assets: &Path, table: &c600_render_ffi::CoreFunctions) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(assets);
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: folder(name), active: RefCell::default(), not_taken: RefCell::default() };
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        run
    }

    fn user(&self) -> PathBuf {
        self.folder.join("user")
    }

    fn session(&self) -> i32 {
        self.session_with(
            M6H_PUZZLE_JUMBLE_OFF,
            &self.folder.join("session"),
            &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
        )
    }

    fn session_with(&self, puzzle: u32, session_dir: &Path, menu: &Path) -> i32 {
        let (folder, menu) = (path(session_dir), path(menu));
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_open_session(
                self.host,
                puzzle,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            )
        };
        if code == M6H_OK {
            self.settle();
        }
        code
    }

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
            unsafe { (*self.shim).fake.complete() };
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    fn palette_entry(&self, row: &str) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_palette(self.host) });
        let palette = self.answer();
        field(&palette, "entries")
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry.get("row").and_then(Value::as_str) == Some(row))
            .cloned()
            .unwrap_or_else(|| panic!("no palette entry for {row}"))
    }

    fn palette_keys(&self, row: &str) -> Vec<String> {
        self.palette_entry(row)
            .get("keys")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    }

    fn error(&self) -> String {
        if let Some(reason) = &*self.not_taken.borrow() {
            return reason.clone();
        }
        // SAFETY: a live handle; `read` gives the buffer its size.
        read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let text = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    /// Opens the overlay, with the state it answers.
    fn open(&self, safe_mode: u32) -> Value {
        let user = self.user();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_open(self.host, path(&user).as_ptr(), path(&user).len(), safe_mode) });
        self.answer()
    }

    fn state(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_overlay_state(self.host) });
        self.answer()
    }

    fn lay(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_lay(self.host, PRODUCT.as_ptr(), PRODUCT.len()) });
        self.answer()
    }

    /// Previews `overlay`: a whole overlay file, a retry, or a script's change as [`script`] has it, which goes the way
    /// of a run that this host made: it is a completed job of the open session first, and the window then names it.
    fn preview(&self, overlay: &str) -> (i32, u64) {
        self.not_taken.take();
        let request = json::parse(overlay.as_bytes()).ok();
        let Some(answer) = request.as_ref().and_then(|request| request.get("customisation")) else {
            return self.ask(overlay);
        };
        match self.ran(answer) {
            Ok(run) => self.ask(&named_run(run, &field(request.as_ref().unwrap(), "layout"))),
            Err((code, reason)) => {
                self.not_taken.replace(Some(reason));
                (code, 0)
            }
        }
    }

    /// Tells the host which version of `module` the session uses.
    fn activate(&self, module: &str, closure: &str, check: &str) {
        self.active.borrow_mut().insert(module.to_owned(), (closure.to_owned(), check.to_owned()));
        // SAFETY: a live handle, used on this thread only and between calls.
        activated(unsafe { &mut *self.host }, module, closure, check);
    }

    /// A completed job of the open session that answered `answer`, by its number. Its module is in use from then on when
    /// the test has not said another version of it.
    fn ran(&self, answer: &Value) -> Result<u64, (i32, String)> {
        let word = |name: &str| answer.get(name).and_then(Value::as_str).unwrap_or_default();
        if !self.active.borrow().contains_key(word("module")) {
            self.activate(word("module"), word("closure"), CHECK);
        }
        let check = self.active.borrow()[word("module")].1.clone();
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let launch = launched(host, &check)?;
        completed(host, answer, launch)
    }

    /// The window says that it shows `layout`; the state that this answers.
    fn shown(&self, layout: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_shown(self.host, layout.as_ptr(), layout.len()) });
        self.answer()
    }

    fn confirm(&self, answer: &Value) -> Value {
        self.shown(&json::object([("layout", field(answer, "layout")), ("token", field(answer, "token"))]).canonical())
    }

    /// Previews exactly `overlay`.
    fn ask(&self, overlay: &str) -> (i32, u64) {
        let mut id = 0;
        // SAFETY: a live handle, readable bytes and a writable id.
        (unsafe { m6h_overlay_preview(self.host, overlay.as_ptr(), overlay.len(), &mut id) }, id)
    }

    fn undo(&self) -> (i32, u64) {
        let mut id = 0;
        // SAFETY: a live handle and a writable id.
        (unsafe { m6h_overlay_undo(self.host, &mut id) }, id)
    }

    fn commit(&self, id: u64) -> i32 {
        self.not_taken.take();
        // SAFETY: a live handle.
        unsafe { m6h_overlay_commit(self.host, id) }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle and the shim are the run's own, and neither is used after this.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

/// A synthetic product build folder with the full required kernel inventory (core + shader, host + lx4 + editor,
/// runtime, shipped assets, and shipped twist menu), listed as `build_product.py` lists them.
fn built(name: &str) -> PathBuf {
    let build = folder(name);
    let mut files: Vec<(&str, String)> = vec![
        ("engine", "native/sa2_interop.dll".into()),
        ("engine", "native/draw_vs.dxil".into()),
        ("host libraries", "host/c600_shell_host.dll".into()),
        ("host libraries", "lx4/c600_shell_lx4.dll".into()),
        ("host libraries", "editor/c600_shell_editor.dll".into()),
        ("language runtime", "runtime/c600-runtime.exe".into()),
    ];
    for (_, rel) in &files {
        let p = build.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, rel.as_bytes()).unwrap();
    }
    std::fs::create_dir_all(build.join("menu")).unwrap();
    std::fs::copy(checkout().join("research/jumbling/fixtures/wj-I_a.json"), build.join("menu/wj-I_a.json")).unwrap();
    files.push(("twist menu", "menu/wj-I_a.json".into()));
    std::fs::create_dir_all(build.join("assets")).unwrap();
    for entry in std::fs::read_dir(checkout().join("assets")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        std::fs::copy(checkout().join("assets").join(&name), build.join("assets").join(&name)).unwrap();
        files.push(("model files", format!("assets/{name}")));
    }
    let entry = |(part, name): &(&str, String)| {
        let digest = sha256_hex(&std::fs::read(build.join(name)).unwrap());
        json::object([("part", string(part)), ("path", string(name)), ("sha256", string(&digest))])
    };
    let list = json::object([
        ("format", string("magic600-kernel-files")),
        ("version", Value::Int(1)),
        ("files", Value::Array(files.iter().map(entry).collect())),
    ])
    .canonical();
    let digest = sha256_hex(list.as_bytes());
    let id = format!(
        "c9-product-{}",
        &sha256_hex(json::object([(LIST_PART, string(&digest))]).canonical().as_bytes())[..16]
    );
    let record = json::object([
        ("format", string("magic600-c9-product-build-v1")),
        ("identity", string(&id)),
        ("parts", json::object([(LIST_PART, json::object([("path", string(LIST)), ("sha256", string(&digest))]))])),
    ]);
    std::fs::write(build.join(LIST), list).unwrap();
    std::fs::write(build.join(RECORD), record.canonical()).unwrap();
    build
}

#[test]
fn a_write_is_previewed_confirmed_and_undone_and_the_open_session_follows() {
    let run = Run::create("c1-write", &checkout().join("assets"));
    assert_eq!(field(&run.state(), "file"), string("not-open"));
    assert_eq!(field(&run.open(0), "file"), string("none"));
    run.ok(run.session());
    let shipped = run.lay();
    assert_eq!(field(&shipped, "keymap/bindings"), Value::Array(vec![]));
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), "F8 is not bound yet");

    let (code, id) = run.preview(F8);
    run.ok(code);
    let preview = run.answer();
    let changes = field(&preview, "changes");
    let places: Vec<&str> =
        changes.as_array().unwrap().iter().filter_map(|c| c.get("place").and_then(Value::as_str)).collect();
    assert_eq!(places, ["keymap.global.F8", "router[0].Global.F8", "router[1].Global.F8"]);
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"));
    assert!(!run.user().exists(), "a preview takes no effect");

    run.ok(run.commit(id));
    let laid = run.answer();
    assert_eq!(field(&laid, "digest"), field(&preview, "digest"));
    assert_eq!(field(&run.state(), "digest"), field(&laid, "digest"));
    assert!(run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), "the open session has F8");
    assert_eq!(run.commit(id), M6H_E_HOST, "a preview is used once");
    assert!(run.user().join(FILE).is_file() && run.user().join(VERSIONS).is_dir());

    let (code, id) = run.undo();
    run.ok(code);
    run.ok(run.commit(id));
    assert_eq!(field(&run.answer(), "digest"), field(&shipped, "digest"));
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), "F8 is gone again");
}

#[test]
fn a_session_opens_with_the_overlays_keys_and_in_safe_mode_without_them() {
    for (safe_mode, has_f8) in [(0, true), (1, false)] {
        let run = Run::create("c1-start", &checkout().join("assets"));
        std::fs::create_dir(run.user()).unwrap();
        std::fs::write(run.user().join(FILE), F8).unwrap();
        let state = run.open(safe_mode);
        assert_eq!(field(&state, "safe_mode"), Value::Bool(safe_mode == 1));
        assert_eq!(
            (field(&state, "line"), field(&run.state(), "safe_mode")),
            (Value::Null, field(&state, "safe_mode"))
        );
        run.lay();
        run.ok(run.session());
        assert_eq!(run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), has_f8);
        if safe_mode == 1 {
            // Safe mode changes nothing in the overlay.
            assert_eq!((run.preview(F8).0, run.undo().0), (M6H_E_HOST, M6H_E_HOST));
            assert_eq!(std::fs::read_to_string(run.user().join(FILE)).unwrap(), F8);
            assert_eq!(std::fs::read_dir(run.user()).unwrap().count(), 1);
        }
    }
}

#[test]
fn a_damaged_overlay_is_said_once_and_the_program_goes_on() {
    let run = Run::create("c1-damaged", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), F8.replace("\"F8\"", "8")).unwrap();
    let state = run.open(0);
    assert_eq!(field(&state, "file"), string("set-aside"));
    assert_eq!(
        field(&state, "line"),
        string(
            "Your customisations are not in use: overlay.json is damaged (line 2, column 22, keymap[0].key: expected a \
             text). It was kept as overlay.set-aside-1.json."
        )
    );
    assert_eq!(field(&run.state(), "line"), Value::Null, "the notice is not repeated by m6h_overlay_state");
    run.lay();
    run.ok(run.session());
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"));
    // The same fault in a preview is refused with its place, and nothing is written.
    assert_eq!(run.preview(&F8.replace("\"F8\"", "8")).0, M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.error(), "the overlay: line 2, column 22, keymap[0].key: expected a text");
    assert!(!run.user().join(FILE).exists());
}

#[test]
fn the_lay_answer_matches_the_window_document_shape() {
    let run = Run::create("c1-answer", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), WITH_TOOL).unwrap();
    assert_eq!(field(&run.open(0), "overlay"), Overlay::parse(WITH_TOOL.as_bytes()).unwrap().json());
    let laid = run.lay();
    assert_eq!(field(&laid, "layouts/format"), string("magic600-design-workspaces"));
    assert_eq!(field(&laid, "layouts/version"), Value::Int(1));
    let workspaces = field(&laid, "layouts/workspaces");
    let workspaces = workspaces.as_array().unwrap();
    assert_eq!(workspaces.len(), 3);
    assert_eq!(field(&workspaces[0], "id"), string("solve"));
    assert_eq!(field(&workspaces[1], "id"), string("learn"));
    assert_eq!(field(&workspaces[2], "id"), string("mine"));
    assert_eq!(field(&workspaces[2], "name"), string("Mine"));
    assert_eq!(field(&workspaces[2], "arrangement/docks/left"), string("library"));
    assert_eq!(field(&workspaces[2], "arrangement/docks/right"), Value::Null);
    assert_eq!(field(&workspaces[2], "arrangement/docks/bottom"), string("console"));
    assert_eq!(field(&workspaces[2], "arrangement/pair/arrangement"), string("stacked"));
    assert_eq!(field(&workspaces[2], "arrangement/focus"), Value::Bool(false));
    assert_eq!(field(&workspaces[2], "arrangement/centre/split"), string("horizontal"));
    assert_eq!(field(&workspaces[2], "arrangement/centre/a/tabs"), Value::Array(vec![string("pair")]));
    assert_eq!(
        field(&workspaces[2], "arrangement/centre/b/tabs"),
        Value::Array(vec![string("editor"), string("notes")])
    );
    assert_eq!(field(&workspaces[2], "arrangement/centre/b/active"), Value::Int(1));

    assert_eq!(field(&laid, "keymap/format"), string("magic600-design-keymap"));
    assert_eq!(field(&laid, "keymap/version"), Value::Int(1));
    assert_eq!(field(&laid, "keymap/radials"), json::object([]));
    let bindings = field(&laid, "keymap/bindings");
    let bindings = bindings.as_array().unwrap();
    assert_eq!(bindings.len(), 3);
    assert_eq!(field(&bindings[0], "key"), string("Ctrl+Shift+F"));
    assert_eq!(field(&bindings[0], "command"), string("display.frame.toggle"));
    assert_eq!(field(&bindings[1], "key"), string("F8"));
    assert_eq!(field(&bindings[1], "argument"), string("next"));
    assert_eq!(field(&bindings[1], "label"), string("Next theme"));
    assert_eq!(field(&bindings[2], "key"), string("F9"));
    assert_eq!(field(&bindings[2], "command"), string(""));

    let look = field(&laid, "look");
    assert_eq!(look.get("theme"), Some(&string("atlas")));
    assert_eq!(look.get("density"), Some(&string("compact")));
    assert_eq!(look.get("scale"), Some(&string("1.25")));
    assert_eq!(look.get("scene"), Some(&string("inspecting")));
    assert_eq!(look.get("character"), Some(&string("other")));
    assert_eq!(look.get("knob.atlas.contrast"), Some(&string("0.5")));
    assert_eq!(look.get("override.atlas.state.stale"), Some(&string("0.7 0.12 80")));

    let dropped = field(&laid, "dropped");
    let dropped = dropped.as_array().unwrap();
    assert_eq!(dropped.len(), 1);
    assert_eq!(field(&dropped[0], "place"), string("tools[0]"));
    assert_eq!(field(&dropped[0], "code"), string("does-not-fit"));

    // A description that breaks its format is the window's fault, and the overlay stays as it was laid.
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6h_overlay_lay(run.host, "{}".as_ptr(), 2) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(field(&run.state(), "digest"), field(&laid, "digest"));
}

/// The product as the window describes it, from the design files that the window reads.
fn shipped_product() -> String {
    let read = |path: &str| json::parse(&std::fs::read(checkout().join(path)).unwrap()).expect("a design file");
    let design = |name: &str| read(&format!("tools/looklab/data/design/{name}.json"));
    let id = |of: &Value| field(of, "id").as_str().unwrap().to_owned();
    // As the window writes them: whether a layout has a tab in the bar is the window's own.
    let layout = |of: &Value| json::object(["id", "name", "arrangement"].map(|name| (name, field(of, name))));
    let layouts = field(&design("workspaces"), "workspaces");
    let layouts = Value::Array(layouts.as_array().unwrap().iter().map(layout).collect());
    let names = |of: &Value| Value::Array(of.as_object().unwrap().keys().map(|name| string(name)).collect());
    let range = |knob: &Value| Value::Array(vec![field(knob, "min"), field(knob, "max")]);
    let family = |name: &str| {
        let theme = design(&format!("themes/{name}"));
        let knobs = field(&theme, "knobs");
        let knobs = knobs.as_object().unwrap().iter().map(|(name, knob)| (name.clone(), range(knob)));
        (id(&theme), Value::Object(knobs.collect()))
    };
    let table = field(&read("docs/progress/1.0/command-table.json"), "commands");
    let commands = table.as_array().unwrap().iter().map(|row| (id(row), field(row, "kind")));
    let (system, theme) = (design("system"), design("themes/graphite"));
    let theme = json::object([
        ("families", Value::Object(["graphite", "paper"].into_iter().map(family).collect())),
        ("densities", field(&system, "density/presets")),
        ("scenes", names(&field(&theme, "sceneLooks"))),
        ("roles", names(&field(&system, "roles"))),
        ("scale", json::parse(b"[0.5, 4]").unwrap()),
    ]);
    json::object([
        ("format", string("magic600-overlay-product")),
        ("version", Value::Int(1)),
        ("layouts", layouts),
        ("keymap", field(&design("keymap"), "bindings")),
        ("commands", Value::Object(commands.collect())),
        ("theme", theme),
    ])
    .canonical()
}

/// `data/window-kept.json` is what the window's Keep writes: LookLab's test K2C2KeptFileMeetsTheRealParser makes it with
/// one change of every kind, and fails where the window would write another file.
#[test]
fn a_file_that_the_window_kept_is_in_use_whole() {
    let kept = include_str!("data/window-kept.json");
    let file = json::parse(kept.as_bytes()).unwrap();
    let run = Run::create("c2-window-kept", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), kept).unwrap();
    let state = run.open(0);
    assert_eq!((field(&state, "file"), field(&state, "line")), (string("used"), Value::Null));
    assert_eq!(field(&state, "overlay"), file, "the parser reads another file");

    let product = shipped_product();
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_overlay_lay(run.host, product.as_ptr(), product.len()) });
    let laid = run.answer();
    assert_eq!(field(&laid, "dropped"), Value::Array(Vec::new()));
    let list = |value: &Value, at: &str| field(value, at).as_array().unwrap().to_vec();
    let layouts = list(&laid, "layouts/workspaces");
    assert!(list(&file, "layouts").iter().all(|layout| layouts.contains(layout)));
    assert_eq!(field(&laid, "keymap/bindings"), field(&file, "keymap"));
    // Each value of the theme, by the name that the window has for it.
    let values = |of: &Value| of.as_object().unwrap().clone();
    let plain = |value: &Value| match value {
        Value::String(word) => word.clone(),
        Value::Array(parts) => parts.iter().map(Value::canonical).collect::<Vec<_>>().join(" "),
        number => number.canonical(),
    };
    let mut look = BTreeMap::new();
    for (name, value) in values(&field(&file, "theme")) {
        let group = match name.as_str() {
            "knobs" => "knob",
            "colours" => "override",
            _ => {
                look.insert(if name == "family" { "theme".to_owned() } else { name }, string(&plain(&value)));
                continue;
            }
        };
        for (family, named) in values(&value) {
            for (name, value) in values(&named) {
                look.insert(format!("{group}.{family}.{name}"), string(&plain(&value)));
            }
        }
    }
    assert_eq!(field(&laid, "look"), Value::Object(look));

    // The same with a session, whose router and tools have a word in the keys.
    run.ok(run.session());
    let state = run.state();
    assert_eq!((field(&state, "file"), field(&state, "overlay")), (string("used"), file));
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_overlay_lay(run.host, product.as_ptr(), product.len()) });
    assert_eq!(field(&run.answer(), "dropped"), Value::Array(Vec::new()));
}

#[test]
fn a_session_opens_only_on_the_kernel_files_that_were_built() {
    let build = built("c1-build-files");
    let listed_menu = build.join("menu/wj-I_a.json");
    let run = Run::create("c1-kernel-good", &build.join("assets"));
    run.ok(run.session_with(M6H_PUZZLE_JUMBLE_OFF, &run.folder.join("session"), &listed_menu));
    assert_eq!(field(&run.state(), "kernel"), json::object([("state", string("checked")), ("part", Value::Null)]));
    drop(run);

    std::fs::write(build.join("native/sa2_interop.dll"), "enginf").unwrap();
    let run = Run::create("c1-kernel-bad", &build.join("assets"));
    for i in 0..2 {
        assert_eq!(
            run.session_with(M6H_PUZZLE_JUMBLE_OFF, &run.folder.join(format!("session-{i}")), &listed_menu),
            M6H_E_SESSION
        );
        assert_eq!(
            run.error(),
            "m6h:kernel.changed: no session opens, because a file of the program changed (engine): \
             native/sa2_interop.dll is not the file that was built"
        );
    }
    // P8-47: nor does a session of research, a new one or one that is there, and nothing is made.
    let research = run.folder.join("research");
    for reopen in [0, 1] {
        let at = research.to_str().unwrap();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { c600_shell_host::research::m6h_research_open(run.host, at.as_ptr(), at.len(), reopen) };
        assert_eq!(code, M6H_E_SESSION, "{reopen}");
        assert!(run.error().starts_with("m6h:kernel.changed: no session opens"), "{}", run.error());
        assert!(!research.exists());
    }
    assert_eq!(field(&run.state(), "kernel/part"), string("engine"));
    // The window and the overlay go on without a session.
    run.open(0);
    run.lay();
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn an_unstarted_kernel_check_fails_closed() {
    let refusal = gate(&c600_shell_host::overlay::Overlay::default()).unwrap_err();
    assert_eq!(refusal.code, KERNEL_CHANGED);
}

#[test]
fn a_stale_commit_keeps_the_other_writers_keys_and_digest() {
    let run = Run::create("c1-rollback", &checkout().join("assets"));
    run.open(0);
    run.ok(run.session());
    let shipped = run.lay();
    let (code, id) = run.preview(F8);
    run.ok(code);
    // Another writer changes overlay.json after the preview was made.
    std::fs::create_dir_all(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert!(run.error().contains("changed after this preview was made"), "{}", run.error());
    let state = run.state();
    assert_ne!(field(&state, "digest"), field(&shipped, "digest"));
    assert_eq!(field(&state, "applied/digest"), field(&state, "digest"));
    assert_eq!(field(&state, "applied/look/density"), string("compact"));
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), "refused F8 was installed");
}

#[test]
fn a_final_sync_failure_after_publication_keeps_live_keys_and_reports_active_write() {
    let run = Run::create("c1-05-host-sync-fail", &checkout().join("assets"));
    run.open(0);
    run.ok(run.session());
    run.lay();
    let (code, id) = run.preview(F8);
    run.ok(code);
    let expected_digest = field(&run.answer(), "digest");
    // SAFETY: live handle, single-threaded test.
    let host = unsafe { &mut *run.host };
    let err = commit_with_hook(host, id, &mut |step| {
        if step == WriteStep::SyncOverlayDir {
            Err(io::Error::new(io::ErrorKind::Other, "sync failed"))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert_eq!(err.0, M6H_E_HOST);
    assert!(err.1.contains("saved and are in use") && err.1.contains("power cut"), "{}", err.1);
    assert_eq!(field(&run.state(), "digest"), expected_digest, "host digest stays on published overlay");
    assert!(
        run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"),
        "live session keys stay on published overlay"
    );
}

#[test]
fn a_second_start_after_damage_says_nothing_and_keeps_the_set_aside_file() {
    let bytes = F8.replace("\"F8\"", "8");
    let first = Run::create("c1-once", &checkout().join("assets"));
    let user = first.user();
    std::fs::create_dir(&user).unwrap();
    std::fs::write(user.join(FILE), &bytes).unwrap();
    assert_eq!(field(&first.open(0), "file"), string("set-aside"));
    drop(first);

    // Second start on the same user folder: says nothing (line is null), set-aside bytes stay intact.
    let second = Run::create("c1-once-2", &checkout().join("assets"));
    // SAFETY: a live handle and readable bytes.
    second.ok(unsafe { m6h_overlay_open(second.host, path(&user).as_ptr(), path(&user).len(), 0) });
    let state = second.answer();
    assert_eq!((field(&state, "file"), field(&state, "line")), (string("none"), Value::Null));
    assert_eq!(std::fs::read_to_string(user.join("overlay.set-aside-1.json")).unwrap(), bytes);
}

#[test]
fn a_tampered_product_identity_refuses_session_open() {
    let build = built("c1-build-identity");
    let listed_menu = build.join("menu/wj-I_a.json");
    let record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    std::fs::write(build.join(RECORD), record.replace("c9-product-", "c9-product-0000000000000000-")).unwrap();
    let run = Run::create("c1-kernel-id", &build.join("assets"));
    assert_eq!(run.session_with(M6H_PUZZLE_JUMBLE_OFF, &run.folder.join("session"), &listed_menu), M6H_E_SESSION);
    assert!(run.error().contains("list of kernel files"), "{}", run.error());
    assert_eq!(field(&run.state(), "kernel/part"), string("list of kernel files"));
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn unlisted_or_post_check_modified_menu_or_runtime_is_refused() {
    let build = built("c1-02-checked-inputs");
    let run = Run::create("c1-02-run", &build.join("assets"));
    while field(&run.state(), "kernel/state") == string("checking") {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(field(&run.state(), "kernel/state"), string("checked"));

    // 1) Opening with an unlisted menu path (checkout's wj-I_a.json) is refused.
    assert_eq!(run.session(), M6H_E_SESSION, "unlisted checkout menu path must be refused");
    assert!(run.error().contains("twist menu"), "{}", run.error());

    // 2) Mutating a whitespace byte in the listed menu after startup check is refused.
    let listed_menu = build.join("menu/wj-I_a.json");
    let mut bytes = std::fs::read(&listed_menu).unwrap();
    bytes.push(b' ');
    std::fs::write(&listed_menu, bytes).unwrap();
    assert_eq!(
        run.session_with(M6H_PUZZLE_JUMBLE_OFF, &run.folder.join("session-mutated"), &listed_menu),
        M6H_E_SESSION
    );
    assert!(run.error().contains("menu/wj-I_a.json is not the file that was built"), "{}", run.error());

    // 3) Loading an unlisted runtime or a post-check modified runtime is refused with M6H_E_RUNTIME.
    let unlisted_rt = build.join("runtime/other.exe");
    std::fs::write(&unlisted_rt, b"runtime/c600-runtime.exe").unwrap();
    let rt_path = path(&unlisted_rt);
    assert_eq!(unsafe { m6h_load_runtime(run.host, rt_path.as_ptr(), rt_path.len()) }, M6H_E_RUNTIME);
    assert!(run.error().contains("not in the checked list"), "{}", run.error());

    let listed_rt = build.join("runtime/c600-runtime.exe");
    std::fs::write(&listed_rt, b"modified-runtime").unwrap();
    let rt_path = path(&listed_rt);
    assert_eq!(unsafe { m6h_load_runtime(run.host, rt_path.as_ptr(), rt_path.len()) }, M6H_E_RUNTIME);
    assert!(run.error().contains("runtime/c600-runtime.exe is not the file that was built"), "{}", run.error());
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn product_mode_refuses_session_when_both_integrity_records_are_missing() {
    let build = built("c1-03-product-missing");
    std::fs::remove_file(build.join(LIST)).unwrap();
    std::fs::remove_file(build.join(RECORD)).unwrap();
    let kernel = c600_kernel::Kernel::load(&build.join("assets")).unwrap();
    let ov = start_with_mode(&build.join("assets"), &kernel, true).unwrap();
    let refusal = gate(&ov).expect_err("product mode must refuse missing integrity records");
    assert_eq!(refusal.code, KERNEL_CHANGED);
    assert!(refusal.message.contains("list of kernel files"), "{}", refusal.message);
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn start_session_requires_a_matching_gate_proof_from_this_host() {
    let build = built("c1-04-start-session");
    std::fs::write(build.join("native/sa2_interop.dll"), b"tampered-core").unwrap();
    let bad = Run::create("c1-04-bad", &build.join("assets"));
    let good = Run::create("c1-04-good", &checkout().join("assets"));
    // SAFETY: live handles, single-threaded test.
    let (bad_host, good_host) = unsafe { (&mut *bad.host, &mut *good.host) };
    assert_eq!(bad_host.gate().unwrap_err().0, M6H_E_SESSION);
    let foreign_gate = good_host.gate().expect("checkout host gate succeeds");

    let session_dir = bad.folder.join("session");
    let menu = build.join("menu/wj-I_a.json");
    let assets = build.join("assets");
    let opening = turns::Opening {
        kernel: std::sync::Arc::new(c600_kernel::Kernel::load(&assets).unwrap()),
        exact: Box::new(|| preload::load_exact(&assets)),
        folder: &session_dir,
        menu_file: &menu,
        overlay: None,
        gate: &foreign_gate,
        disk: None,
    };
    let t = turns::Turns::create(opening, turns::Puzzle::JumbleOff).unwrap();
    let err = bad_host.start_session(t, &session_dir).unwrap_err();
    assert_eq!(err.0, M6H_E_SESSION);
    assert!(err.1.contains("does not belong to this host"), "{}", err.1);
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn changing_jumble_grip_still_allows_overlay_saves_and_keeps_the_grip() {
    let run = Run::create("c1-12-grip", &checkout().join("assets"));
    run.open(0);
    run.ok(run.session_with(
        M6H_PUZZLE_JUMBLE_ON,
        &run.folder.join("session"),
        &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
    ));
    run.lay();
    // SAFETY: live handle.
    run.ok(unsafe { m6h_grip_set(run.host, 150, 0) });
    let scale_only = r#"{"format": "magic600-overlay", "version": 1, "theme": {"scale": 1.5}}"#;
    let (code, id) = run.preview(scale_only);
    run.ok(code);
    run.ok(run.commit(id));
    // Verify the live grip (cap 150, frame 0) was preserved across the overlay save.
    // SAFETY: live handle.
    run.ok(unsafe { m6h_grip_report(run.host) });
    let report = run.answer();
    assert_eq!(field(&report, "cap"), Value::Int(150));
    assert_eq!(field(&report, "frame"), Value::Int(0));
}

#[test]
fn registered_tool_conflict_drops_only_that_binding_and_stale_preview_is_refused() {
    let run = Run::create("c1-13-tool", &checkout().join("assets"));
    run.open(0);
    run.ok(run.session());
    run.lay();
    let (m, e, l, ch) = ("mod1", "go", "Go", "F8");
    // SAFETY: live handle and readable bytes.
    run.ok(unsafe {
        m6h_register_row(run.host, m.as_ptr(), m.len(), e.as_ptr(), e.len(), l.as_ptr(), l.len(), ch.as_ptr(), ch.len())
    });
    let both = r#"{"format": "magic600-overlay", "version": 1,
      "keymap": [{"key": "F8", "context": "global", "command": "display.frame.toggle"}],
      "theme": {"scale": 1.5}}"#;
    let (code, id) = run.preview(both);
    run.ok(code);
    let preview = run.answer();
    assert_eq!(field(&preview, "dropped").as_array().unwrap().len(), 1, "F8 conflict must be reported in preview");
    assert_eq!(field(&preview, "dropped").as_array().unwrap()[0].get("code"), Some(&string("conflict")));
    run.ok(run.commit(id));
    assert_eq!(field(&run.answer(), "look/scale"), string("1.5"));
    assert_eq!(run.palette_keys("tool.mod1.go"), vec!["F8".to_owned()]);

    // Registering another tool after a preview invalidates that preview as stale.
    let f7 = r#"{"format": "magic600-overlay", "version": 1,
      "keymap": [{"key": "F7", "context": "global", "command": "display.frame.toggle"}]}"#;
    let (code, stale_id) = run.preview(f7);
    run.ok(code);
    let (m2, e2, l2, ch2) = ("mod2", "run", "Run", "F7");
    // SAFETY: live handle and readable bytes.
    run.ok(unsafe {
        m6h_register_row(
            run.host,
            m2.as_ptr(),
            m2.len(),
            e2.as_ptr(),
            e2.len(),
            l2.as_ptr(),
            l2.len(),
            ch2.as_ptr(),
            ch2.len(),
        )
    });
    assert_eq!(run.commit(stale_id), M6H_E_HOST);
    assert!(run.error().contains("registered tool bindings changed"), "{}", run.error());
}

/// Escape, Shift alone and Alt+F4 are no program's and no file's (P11.14): a program that brings one of them with it is refused
/// by the key's name, also in another spelling and also once a file by hand asked for the key to be free, and then it is
/// registered without a key as ever. The file's entry is left out and says why, and the keys go where they went.
#[test]
fn no_program_and_no_file_by_hand_takes_a_way_out() {
    let run = Run::create("p11-14-ways", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    let by_hand = r#"{"format": "magic600-overlay", "version": 1, "keymap": [
        {"key": "Escape", "context": "global", "command": ""},
        {"key": "Alt+F4", "context": "global", "command": "display.frame.toggle"},
        {"key": "F8", "context": "global", "command": "display.frame.toggle"}]}"#;
    std::fs::write(run.user().join(FILE), by_hand).unwrap();
    run.open(0);
    run.ok(run.session());
    let laid = run.lay();
    let left = field(&laid, "dropped");
    let words = |one: &Value| ["code", "message"].map(|name| field(one, name).as_str().unwrap().to_owned());
    let left: Vec<[String; 2]> = left.as_array().unwrap().iter().map(words).collect();
    assert_eq!(left.len(), 2, "{}", laid.canonical());
    for ([code, message], key) in left.iter().zip(["Escape", "Alt+F4"]) {
        assert!(code == "kept-key" && message.starts_with(key), "{message}");
    }
    assert_eq!(run.palette_keys("transient.close"), vec!["Escape".to_owned()]);
    assert!(run.f8(), "the rest of the file holds");

    let register = |chord: &str| {
        let (m, e, l) = ("mod1", "go", "Go");
        // SAFETY: live handle and readable bytes.
        unsafe {
            m6h_register_row(
                run.host,
                m.as_ptr(),
                m.len(),
                e.as_ptr(),
                e.len(),
                l.as_ptr(),
                l.len(),
                chord.as_ptr(),
                chord.len(),
            )
        }
    };
    for (chord, why) in
        [("Escape", "Escape"), ("Alt+F4", "Alt+F4"), ("Alt++F4", "Alt+F4"), ("+Escape", "Escape"), ("Shift", "Shift")]
    {
        assert_eq!(register(chord), M6H_E_HOST, "{chord}");
        assert!(run.error().contains(&format!("{why} ")) && run.error().contains("stays as it is"), "{}", run.error());
    }
    // None of them left a row behind, so the program can still be registered.
    run.ok(register(""));
    assert!(run.palette_keys("tool.mod1.go").is_empty());
    assert_eq!(run.palette_keys("transient.close"), vec!["Escape".to_owned()]);
}

#[test]
fn damage_notice_is_delivered_once_and_never_repeated_by_state() {
    let run = Run::create("c1-14-once-host", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    std::fs::write(
        run.user().join(FILE),
        r#"{"format": "magic600-overlay", "version": 1, "/private/example.json": 1}"#,
    )
    .unwrap();
    let opened = run.open(0);
    let notice = field(&opened, "line");
    assert!(notice.as_str().is_some(), "open delivers the notice once");
    assert!(!notice.as_str().unwrap().contains("/private/example.json"));
    assert!(!notice.as_str().unwrap().contains('/'));
    assert_eq!(field(&run.state(), "line"), Value::Null, "first m6h_overlay_state must not repeat notice");
    assert_eq!(field(&run.state(), "line"), Value::Null, "second m6h_overlay_state must not repeat notice");
}

/// The menu that a session uses is the one that was checked, on every way in, and a proof of another host opens nothing.
#[test]
fn create_and_resume_read_the_menu_through_the_proof() {
    let build = built("c1-02-menu-through-proof");
    let run = Run::create("c1-02-menu-run", &build.join("assets"));
    let other = Run::create("c1-02-menu-other", &checkout().join("assets"));
    // SAFETY: live handles, single-threaded test.
    let (host, other) = unsafe { (&mut *run.host, &mut *other.host) };
    let (gate, foreign) = (host.gate().expect("the build is whole"), other.gate().expect("the checkout"));
    let (menu, assets) = (build.join("menu/wj-I_a.json"), build.join("assets"));
    let kernel = std::sync::Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    let session = run.folder.join("solve");
    let open = |gate: &overlay::Gate, own: bool, resume: bool| {
        let opening = turns::Opening {
            kernel: kernel.clone(),
            exact: Box::new(|| preload::load_exact(&assets)),
            folder: &session,
            menu_file: &menu,
            overlay: host.overlay().filter(|_| own),
            gate,
            disk: None,
        };
        if resume { turns::Turns::resume(opening) } else { turns::Turns::create(opening, turns::Puzzle::JumbleOff) }
            .map(drop)
    };
    assert!(open(&foreign, true, false).unwrap_err().contains("another host"));
    assert!(!session.exists(), "a refused proof writes nothing");
    open(&gate, true, false).expect("the checked menu");
    let journal = std::fs::read(session.join("journal")).unwrap();
    let mut changed = std::fs::read(&menu).unwrap();
    changed.push(b' ');
    std::fs::write(&menu, changed).unwrap();
    assert!(open(&gate, false, true).unwrap_err().contains("changed"));
    assert_eq!(std::fs::read(session.join("journal")).unwrap(), journal, "a refused menu writes nothing");
    let _ = std::fs::remove_dir_all(&build);
}

/// A new session's first step is made with the very menu that was checked, so a changed menu is refused before anything
/// is written: here even before the taken folder is found out.
#[test]
fn a_new_session_checks_the_menu_before_it_writes() {
    let build = built("c1-02-new-session-menu");
    let run = Run::create("c1-02-new-session", &build.join("assets"));
    run.open(0);
    while field(&run.state(), "kernel/state") == string("checking") {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let menu = build.join("menu/wj-I_a.json");
    let mut changed = std::fs::read(&menu).unwrap();
    changed.push(b' ');
    std::fs::write(&menu, changed).unwrap();
    for puzzle in ["jumble-off", "jumble-on"] {
        let folder = run.folder.join(puzzle);
        std::fs::create_dir(&folder).unwrap();
        let args = json::object([
            ("session", string(path(&folder))),
            ("menu", string(path(&menu))),
            ("puzzle", string(puzzle)),
            ("confirm", Value::Bool(true)),
        ]);
        let request = json::object([("row", string("session.new")), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { lifecycle::m6h_lifecycle(run.host, request.as_ptr(), request.len()) };
        assert_ne!(code, M6H_OK, "{puzzle}");
        assert!(run.error().contains("a file of the program changed"), "{puzzle}: {}", run.error());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "{puzzle}");
    }
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn preview_refreshes_the_applied_state_after_tool_registration() {
    let run = Run::create("c1-20-preview-baseline", &checkout().join("assets"));
    run.open(0);
    run.ok(run.session());
    run.lay();
    // Apply global F8 -> camera.rotate without an argument (window-only binding, leaves router free).
    let cam = r#"{"format": "magic600-overlay", "version": 1,
      "keymap": [{"key": "F8", "context": "global", "command": "camera.rotate"}]}"#;
    let (code, id) = run.preview(cam);
    run.ok(code);
    run.ok(run.commit(id));

    // Register a tool on F8; this changes the router without refreshing the applied overlay.
    let (m, e, l, ch) = ("mod1", "go", "Go", "F8");
    // SAFETY: live handle and readable bytes.
    run.ok(unsafe {
        m6h_register_row(run.host, m.as_ptr(), m.len(), e.as_ptr(), e.len(), l.as_ptr(), l.len(), ch.as_ptr(), ch.len())
    });

    // The refresh has already dropped F8. Preview still lists its removal from the file.
    let empty = r#"{"format": "magic600-overlay", "version": 1}"#;
    let (code, _id) = run.preview(empty);
    run.ok(code);
    let preview = run.answer();
    assert_eq!(field(&preview, "changes"), Value::Array(vec![]));
    assert_eq!(field(&field(&preview, "stored").as_array().unwrap()[0], "place"), string("keymap.global.F8"));
    assert_eq!(left(&field(&run.state(), "applied")), [("keymap[0]".to_owned(), "conflict".to_owned())]);
}

#[test]
fn start_session_refuses_turns_constructed_under_another_checked_hosts_proof() {
    let build_a = built("c1-04-mixed-a");
    let build_b = built("c1-04-mixed-b");
    let run_a = Run::create("c1-04-host-a", &build_a.join("assets"));
    let run_b = Run::create("c1-04-host-b", &build_b.join("assets"));
    // SAFETY: live handles, single-threaded test.
    let (host_a, host_b) = unsafe { (&mut *run_a.host, &mut *run_b.host) };
    let gate_a = host_a.gate().expect("host A gate succeeds");
    let _gate_b = host_b.gate().expect("host B gate succeeds");
    let session_dir = run_b.folder.join("session");
    let menu_a = build_a.join("menu/wj-I_a.json");
    let assets_a = build_a.join("assets");
    let opening = turns::Opening {
        kernel: std::sync::Arc::new(c600_kernel::Kernel::load(&assets_a).unwrap()),
        exact: Box::new(|| preload::load_exact(&assets_a)),
        folder: &session_dir,
        menu_file: &menu_a,
        overlay: None,
        gate: &gate_a,
        disk: None,
    };
    let t = turns::Turns::create(opening, turns::Puzzle::JumbleOff).unwrap();
    let err = host_b.start_session(t, &session_dir).unwrap_err();
    assert_eq!(err.0, M6H_E_SESSION);
    assert!(err.1.contains("does not belong to this host"), "{}", err.1);
    let _ = std::fs::remove_dir_all(&build_a);
    let _ = std::fs::remove_dir_all(&build_b);
}

#[test]
fn product_build_cannot_disable_product_mode_via_start_with_mode() {
    let build = built("c1-03-cannot-disable");
    std::fs::remove_file(build.join(LIST)).unwrap();
    std::fs::remove_file(build.join(RECORD)).unwrap();
    let kernel = c600_kernel::Kernel::load(&build.join("assets")).unwrap();
    let ov = start_with_mode(&build.join("assets"), &kernel, false).unwrap();
    if PRODUCT_BUILD {
        let refusal = gate(&ov).expect_err("product build must not allow product=false");
        assert_eq!(refusal.code, KERNEL_CHANGED);
    } else {
        assert!(gate(&ov).is_ok());
    }
    let _ = std::fs::remove_dir_all(&build);
}

#[test]
fn runtime_restart_after_child_exit_rechecks_executable_bytes() {
    let build = built("c1-02-worker-restart");
    // Replace placeholder runtime with the real c600-shell-runtime binary and re-record kernel.json + product.json.
    let listed_rt = build.join("runtime/c600-runtime.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_c600-shell-runtime"), &listed_rt).unwrap();
    let old_list = std::fs::read_to_string(build.join(LIST)).unwrap();
    let old_digest = sha256_hex(b"runtime/c600-runtime.exe");
    let real_digest = sha256_hex(&std::fs::read(&listed_rt).unwrap());
    let new_list = old_list.replace(&old_digest, &real_digest);
    let list_digest = sha256_hex(new_list.as_bytes());
    let id = format!(
        "c9-product-{}",
        &sha256_hex(json::object([(LIST_PART, string(&list_digest))]).canonical().as_bytes())[..16]
    );
    let record = json::object([
        ("format", string("magic600-c9-product-build-v1")),
        ("identity", string(&id)),
        (
            "parts",
            json::object([(LIST_PART, json::object([("path", string(LIST)), ("sha256", string(&list_digest))]))]),
        ),
    ]);
    std::fs::write(build.join(LIST), new_list).unwrap();
    std::fs::write(build.join(RECORD), record.canonical()).unwrap();

    let run = Run::create("c1-02-worker-run", &build.join("assets"));
    // SAFETY: live handle, single-threaded test.
    let host = unsafe { &mut *run.host };
    let gate = host.gate().expect("build with real runtime passes kernel check");
    // Start the runtime once through the verified path, stop the child so it is dead (Windows releases the exe lock),
    // then tamper with the executable on disk.
    let mut rt = start_runtime(&listed_rt, &gate).expect("initial runtime start");
    rt.stop();
    let mut tampered = std::fs::read(&listed_rt).unwrap();
    tampered.push(0);
    std::fs::write(&listed_rt, tampered).unwrap();

    // Start the view worker with the dead runtime and its proof, then submit a job: it MUST refuse the tampered exe.
    let worker = view::Worker::start(rt, listed_rt.clone(), gate).unwrap();
    let source = "edition \"6cs-1\";\nmodule m requires [];\nexport fn one() -> Nat effects [] { return 1; }\n";
    let job = c600_runtime::Job {
        sources: vec![source.as_bytes().to_vec()],
        module: "m".into(),
        entry: "one".into(),
        args: Vec::new(),
        options: c600_runtime::JobOptions { record: false, ..c600_runtime::JobOptions::new(VIEW_LIMITS) },
    };
    assert!(worker.submit(view::ViewJob { ticket: 1, job }));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let end = loop {
        let (mut ends, _) = worker.ends();
        if let Some((_, end)) = ends.pop() {
            break end;
        }
        assert!(std::time::Instant::now() < deadline, "worker timed out");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    match end {
        view::JobEnd::Fault(fault) => {
            assert!(fault.detail.contains("not the file that was built"), "unexpected fault: {fault}");
        }
        view::JobEnd::Ended(ended) => panic!("worker spawned tampered runtime and ran job: {ended:?}"),
        view::JobEnd::Skipped => panic!("job was unexpectedly skipped"),
    }
    drop(worker);
    let _ = std::fs::remove_dir_all(&build);
}

// ----- a script's change (K2, package C2): the journal first, then the file with the live keys, and every way back -----

/// The check that the version in use passed, and another one of the same closure.
const CHECK: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_CHECK: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// The window's request for the completed run `run` over the layout `layout`.
fn named_run(run: u64, layout: &Value) -> String {
    json::object([("run", Value::Int(run as i64)), ("layout", layout.clone())]).canonical()
}

/// What a run of the customisation template answers, with `operations`, over the layout `solve`.
fn script(operations: &str) -> String {
    let (closure, source) = ("c".repeat(64), "5".repeat(64));
    format!(
        r#"{{"customisation": {{"operations": [{operations}], "module": "customise", "entry": "studio", "author": "own",
          "closure": "{closure}", "source": "{source}", "policy": null}}, "layout": "solve"}}"#
    )
}

/// A change of the layout, the density and a key.
fn studio() -> String {
    script(
        r#"{"op": "pair", "direction": "stacked", "share_permille": 600, "version": 1},
           {"op": "density", "preset": "comfortable", "version": 1},
           {"op": "bind", "context": "global", "chord": "F8", "target": "display.frame.toggle", "version": 1}"#,
    )
}

fn density(preset: &str) -> String {
    script(&format!(r#"{{"op": "density", "preset": "{preset}", "version": 1}}"#))
}

const RETRY: &str = r#"{"retry": true}"#;
/// The rows of the layout history. It has no key (ADR-D01.14), so [`Run::pressed`] sends them as the window's buttons do.
const UNDO: &str = "layout.undo";
const REDO: &str = "layout.redo";

/// The journal's name in a session's folder.
const JOURNAL: &str = "journal";

/// What the journal's disk does to the next write: nothing, an append that fails, or an append whose sync fails and
/// that cannot be cut off again, so that its fate is not known.
const SOUND: u8 = 0;
const FULL_DISK: u8 = 1;
const UNKNOWN: u8 = 2;

struct Faulty {
    inner: FsDisk,
    fault: Arc<AtomicU8>,
}

impl Faulty {
    fn fails(&self, name: &str, fault: u8) -> io::Result<()> {
        match name == JOURNAL && self.fault.load(Ordering::SeqCst) == fault {
            true => Err(io::Error::other("the disk failed")),
            false => Ok(()),
        }
    }
}

impl Disk for Faulty {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(name)
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.fails(name, FULL_DISK)?;
        self.inner.append(name, bytes)
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.inner.create(name, bytes)
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.fails(name, UNKNOWN)?;
        self.inner.truncate(name, len)
    }

    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.fails(name, UNKNOWN)?;
        self.inner.sync(name)
    }

    fn lock(&mut self) -> io::Result<()> {
        self.inner.lock()
    }
}

impl Run {
    /// A second start of the program over the folders of an earlier run, with the overlay open and laid.
    fn again(folder: &Path, safe_mode: u32) -> Run {
        let name = format!("{}-again", folder.file_name().unwrap().to_str().unwrap());
        let mut run = Run::create(&name, &checkout().join("assets"));
        run.folder = folder.to_owned();
        run.open(safe_mode);
        run.lay();
        run
    }

    /// Makes `name` the open session in the place of the one before it: a new one, or the one that its folder holds.
    fn enter(&self, name: &str) -> Arc<AtomicU8> {
        let folder = self.folder.join(name);
        let (assets, fault) = (checkout().join("assets"), Arc::new(AtomicU8::new(SOUND)));
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let _ = host.retire_session();
        let gate = host.gate().expect("the kernel check");
        let held = folder.join(JOURNAL).is_file();
        let opening = Opening {
            kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: &folder,
            menu_file: &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
            overlay: host.overlay(),
            gate: &gate,
            disk: Some(Box::new(Faulty { inner: FsDisk::new(&folder).expect("the folder"), fault: fault.clone() })),
        };
        let turns = match held {
            true => Turns::resume(opening),
            false => Turns::create(opening, Puzzle::JumbleOff),
        };
        host.start_session(turns.expect("the session"), &folder).expect("the session starts");
        self.active.take();
        self.settle();
        fault
    }

    /// The bytes of the session's journal.
    fn journal(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.folder.join(name).join(JOURNAL)).unwrap()
    }

    /// The overlay file, or none.
    fn file(&self) -> Option<Vec<u8>> {
        std::fs::read(self.user().join(FILE)).ok()
    }

    /// Whether the session's key F8 is the script's.
    fn f8(&self) -> bool {
        self.palette_keys("display.frame.toggle").iter().any(|key| key == "F8")
    }

    fn recorded(&self) -> Value {
        field(&self.state(), "recorded")
    }

    fn press(&self, chord: &str) {
        self.pressed(chord);
    }

    /// The next step of the layout history by its row, with the hint of the last receipt, and which press it was.
    fn stepped(&self, row: &str) -> u32 {
        // SAFETY: a live handle; the number is not asked for.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        let receipts = field(&self.answer(), "receipts");
        let way = row.strip_prefix("layout.").expect("a row of the layout history");
        let last = receipts.as_array().and_then(|all| all.last()).expect("a receipt");
        let hint = field(last, &format!("history/workspace/{way}"));
        if hint == Value::Null {
            return M6H_PRESS_NONE;
        }
        let (args, mut job) = (json::object([("hint", hint)]).canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        match unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) } {
            M6H_OK if field(&self.answer(), "status/name") == string("committed") => M6H_PRESS_COMMITTED,
            M6H_OK => M6H_PRESS_REFUSED,
            code => panic!("{row} was not sent: {code} {}", self.error()),
        }
    }

    /// Presses `chord`, or a row of the layout history, and which press it was.
    fn pressed(&self, chord: &str) -> u32 {
        if [UNDO, REDO].contains(&chord) {
            return self.stepped(chord);
        }
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        key.press
    }

    /// The preview of `request`, by its id.
    fn prepared(&self, request: &str) -> u64 {
        let (code, id) = self.preview(request);
        self.ok(code);
        id
    }

    /// Commits the preview `id`, with `failing` as the write step that fails.
    fn commit_failing(&self, id: u64, failing: Option<WriteStep>) -> Result<(), String> {
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let hook = &mut |step| match Some(step) == failing {
            true => Err(io::Error::other("the write failed")),
            false => Ok(()),
        };
        commit_with_hook(host, id, hook).map_err(|(_, message)| message)
    }

    /// Previews `request` and applies it, with `failing` as the write step that fails.
    fn apply(&self, request: &str, failing: Option<WriteStep>) -> Result<Value, String> {
        self.commit_failing(self.prepared(request), failing).map(|()| self.answer())
    }

    /// What the answer to a commit that does not succeed says in fields, beside the refusal's own sentence: its code,
    /// whether the settings are in use, and where the change stands.
    fn told(&self, id: u64, failing: Option<WriteStep>) -> String {
        let message = self.commit_failing(id, failing).unwrap_err();
        let answer = self.answer();
        let word = |name: &str| match field(&answer, name) {
            Value::String(word) => word,
            other => other.canonical(),
        };
        assert_eq!(message.strip_prefix("m6h:overlay.refused: "), Some(word("message").as_str()));
        assert_eq!(word("version"), "1");
        format!("{} {} {}", word("code"), word("published"), word("recorded"))
    }

    fn refused(&self, request: &str, reason: &str) {
        assert_eq!(self.preview(request).0, M6H_E_HOST, "{request}");
        assert!(self.error().contains(reason), "{}", self.error());
    }

    /// Posts a key that changes nothing, the undo of a desk without a step, and does not wait for it.
    fn key_waits(&self) {
        let (chord, mut ticket) = ("Ctrl+Alt+KeyZ", 0);
        // SAFETY: a live handle, readable bytes and a writable ticket.
        self.ok(unsafe { m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
    }

    /// Registers the entry `entry` of module `mine`, with the key `chord`.
    fn register(&self, entry: &str, chord: &str) {
        let (m, c) = ("mine", chord);
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe {
            m6h_register_row(
                self.host,
                m.as_ptr(),
                m.len(),
                entry.as_ptr(),
                entry.len(),
                entry.as_ptr(),
                entry.len(),
                c.as_ptr(),
                c.len(),
            )
        });
    }

    /// The list `name` of the last preview as `(place, one)`.
    fn listed(&self, name: &str) -> Vec<(String, Value)> {
        let list = field(&self.answer(), name);
        let place = |one: &Value| field(one, "place").as_str().unwrap().to_owned();
        list.as_array().unwrap().iter().map(|one| (place(one), one.clone())).collect()
    }
}

/// A run with the overlay laid and the session `one` open.
fn scripted(name: &str) -> (Run, Arc<AtomicU8>) {
    let run = Run::create(name, &checkout().join("assets"));
    run.open(0);
    run.lay();
    let fault = run.enter("one");
    (run, fault)
}

#[test]
fn hand_journal_is_small_and_reopens_in_safe_mode() {
    let (run, _) = scripted("hand-journal");
    let folder = run.folder.clone();
    let old = run.journal("one");
    let store = |run: &Run, data: &str| {
        let (row, args, mut job) = ("work.layout.set", format!(r#"{{"layout":{{"hand1":"{data}"}}}}"#), 0);
        // SAFETY: a live handle, readable arguments and a writable job number.
        run.ok(unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
    };
    store(&run, "YWJj");
    let written = run.journal("one");
    let bytes = written.len() - old.len();
    println!("hand journal frame: {bytes} bytes");
    assert!((1..=1280).contains(&bytes), "journal grew by {bytes}");
    run.press(UNDO);
    let undone = run.journal("one");
    assert!(undone.len() > written.len() && undone.len() - written.len() <= 1280);
    drop(run);
    let again = Run::again(&folder, 1);
    again.enter("one");
    assert!(again.journal("one").starts_with(&undone));
    let read = |run: &Run| {
        let request = r#"{"read":"layout.hand"}"#;
        // SAFETY: a live handle and readable JSON.
        run.ok(unsafe { readings::m6h_solve_read(run.host, request.as_ptr(), request.len()) });
        field(&run.answer(), "value")
    };
    let told = |at: i64, now: Value| {
        json::object([("at", Value::Int(at)), ("now", now), ("steps", Value::Array(vec![string("YWJj")]))])
    };
    assert_eq!(read(&again), told(0, Value::Null));
    // What the solver arranges by hand is no step: the redo still stands after it, and the next opening has it.
    store(&again, "AAAAYWJj");
    // The window keeps it by this answer (`CommandReceipt.KeptLayout`): committed, and no history changed.
    // SAFETY: a live handle; the newest number is not asked for.
    again.ok(unsafe { c600_shell_host::results::m6h_receipts(again.host, 0, ptr::null_mut()) });
    let told_last = field(&again.answer(), "receipts").as_array().unwrap().last().unwrap().clone();
    let history = field(&told_last, "history");
    let says = [field(&told_last, "row"), field(&told_last, "outcome"), field(&history, "changed"), field(&history, "how")];
    assert_eq!(says, [string("work.layout.set"), string("committed"), string("none"), Value::Null]);
    assert_eq!(read(&again), told(0, string("AAAAYWJj")));
    drop(again);
    let again = Run::again(&folder, 1);
    again.enter("one");
    assert_eq!(read(&again), told(0, string("AAAAYWJj")));
    again.press(REDO);
    assert_eq!(field(&read(&again), "at"), Value::Int(1));
    assert_eq!(again.file(), None);
}

/// The whole way: a script's preview changes nothing, one Apply puts the layout, the density and the key in force and
/// in the file, and the layout history takes the whole change back and makes it again.
#[test]
fn a_scripts_change_is_previewed_applied_undone_and_redone() {
    let (run, _) = scripted("c2-way");
    assert_eq!(run.recorded(), Value::Null);
    let journal = run.journal("one");
    let mixed =
        studio().replace(r#"{"op": "pair""#, r#"{"op": "use_layout", "id": "learn", "version": 1}, {"op": "pair""#);
    let (code, id) = run.preview(&mixed);
    run.ok(code);
    let preview = run.answer();
    let places: Vec<Value> =
        field(&preview, "changes").as_array().unwrap().iter().map(|one| field(one, "place")).collect();
    assert!(places.len() >= 3, "{}", preview.canonical());
    assert_eq!(field(&preview, "layout"), string("learn"));
    assert_eq!((run.file(), run.f8(), run.journal("one")), (None, false, journal), "a preview changes nothing");

    run.ok(run.commit(id));
    let applied = run.answer();
    assert_eq!((field(&applied, "layout"), field(&applied, "digest")), (string("learn"), field(&preview, "digest")));
    assert_eq!(field(&applied, "look/density"), string("comfortable"));
    assert!(run.f8());
    let file = Overlay::parse(&run.file().unwrap()).unwrap();
    assert_eq!((file.layouts[0].id.as_str(), file.keymap.len()), ("learn", 1));
    assert_eq!(run.recorded(), string("in-use"));
    assert_eq!(run.commit(id), M6H_E_HOST, "one press, one change");

    run.press(UNDO);
    let undone = run.state();
    assert_eq!((field(&undone, "recorded"), field(&undone, "fault")), (string("in-use"), Value::Null));
    assert_eq!((field(&undone, "applied/layout"), field(&undone, "applied/look")), (string("solve"), json::object([])));
    assert_eq!((Overlay::parse(&run.file().unwrap()), run.f8()), (Ok(Overlay::default()), false));
    assert_eq!(field(&run.state(), "applied"), Value::Null, "said once");
    run.press(REDO);
    assert_eq!(field(&run.state(), "applied/layout"), string("learn"));
    assert_eq!((Overlay::parse(&run.file().unwrap()), run.f8()), (Ok(file), true));
}

/// Never: a new form of the window that a script gave ends the undo of the keys and the look, or an undo of these takes
/// the new form away, which nothing brings back. Both hold after the solve is opened again, and for a change that set the
/// window as well.
#[test]
fn a_new_form_of_the_window_keeps_the_steps_of_the_settings() {
    let pair = |share: i64| {
        let one = r#"{"op": "pair", "direction": "stacked", "share_permille": SHARE, "version": 1}"#;
        script(&one.replace("SHARE", &share.to_string()))
    };
    for (name, request, bound) in [("a2-look", density("comfortable"), false), ("a2-mixed", studio(), true)] {
        let (run, _) = scripted(name);
        let file = || Overlay::parse(&run.file().unwrap()).unwrap();
        run.apply(&request, None).unwrap();
        run.apply(&pair(700), None).unwrap();
        let later = file();
        assert_eq!((later.theme.density.as_deref(), later.layouts.len(), run.f8()), (Some("comfortable"), 1, bound));
        for reopened in [false, true] {
            if reopened {
                run.enter("one");
                assert_eq!(run.recorded(), string("in-use"), "{name}");
            }
            assert_eq!(run.pressed(UNDO), M6H_PRESS_COMMITTED, "{name} {reopened}");
            let state = run.state();
            assert_eq!((field(&state, "recorded"), field(&state, "fault")), (string("in-use"), Value::Null), "{name}");
            let undone = file();
            assert_eq!((undone.theme.density, undone.keymap.len(), run.f8()), (None, 0, false), "{name} {reopened}");
            assert_eq!(undone.layouts, later.layouts, "{name} {reopened}: the later form stays");
            if reopened {
                run.enter("one");
                assert_eq!(run.recorded(), string("in-use"), "{name}: after the undo");
            }
            assert_eq!(run.pressed(REDO), M6H_PRESS_COMMITTED, "{name} {reopened}");
            assert_eq!((run.recorded(), run.f8()), (string("in-use"), bound), "{name} {reopened}");
            let redone = file();
            assert_eq!(
                (redone.theme, redone.keymap, redone.layouts.clone()),
                (later.theme.clone(), later.keymap.clone(), later.layouts.clone())
            );
        }
    }
}

/// A script binds a key to an entry that a module registered for looking, and to no other entry of its kind.
#[test]
fn a_script_binds_a_key_to_an_activated_entry() {
    let (run, _) = scripted("c2-tool");
    let bind = |row: &str| {
        script(&format!(r#"{{"op": "bind", "context": "global", "chord": "F8", "target": "{row}", "version": 1}}"#))
    };
    run.refused(&bind("tool.mine.see"), "there is no command tool.mine.see");
    let (m, e, l) = ("mine", "see", "See");
    // SAFETY: a live handle and readable bytes; no chord.
    run.ok(unsafe {
        m6h_register_row(run.host, m.as_ptr(), m.len(), e.as_ptr(), e.len(), l.as_ptr(), l.len(), ptr::null(), 0)
    });
    let see = |run: &Run| {
        // SAFETY: a live handle and readable bytes; no chord.
        run.ok(unsafe {
            m6h_register_row(run.host, m.as_ptr(), m.len(), e.as_ptr(), e.len(), l.as_ptr(), l.len(), ptr::null(), 0)
        });
    };
    // One press of F8 runs the entry once where the palette says that it has the key, and never where it does not. The
    // state is not read for it: that would mend a key that is missing.
    let f8 = |run: &Run, bound: bool, when: &str| {
        let keys: &[&str] = if bound { &["F8"] } else { &[] };
        assert_eq!(run.palette_keys("tool.mine.see"), keys, "{when}");
        run.press("F8");
        let mut jobs = Vec::new();
        loop {
            let mut job = 0;
            // SAFETY: a live handle and a writable job.
            run.ok(unsafe { m6h_take_job(run.host, &mut job) });
            if job == 0 {
                break;
            }
            jobs.push(field(&run.answer(), "entry"));
            let done = "ok";
            // SAFETY: a live handle and readable bytes.
            run.ok(unsafe { m6h_finish_job(run.host, job, done.as_ptr(), done.len(), ptr::null(), 0, ptr::null(), 0) });
        }
        let ran: &[Value] = if bound { &[string("see")] } else { &[] };
        assert_eq!(jobs, ran, "{when}");
    };
    let applied = run.apply(&bind("tool.mine.see"), None).unwrap();
    let keys = field(&applied, "keymap/bindings");
    assert_eq!(field(&keys.as_array().unwrap()[0], "command"), string("tool.mine.see"));
    f8(&run, true, "bound");
    f8(&run, true, "a second press");
    run.press(UNDO);
    run.state();
    f8(&run, false, "undone");
    run.press(REDO);
    run.state();
    f8(&run, true, "redone");
    // Another write leaves the key, and the file without it takes it away; so does another window's file.
    run.apply(&density("compact"), None).unwrap();
    f8(&run, true, "after another change");
    let with = Overlay::parse(&run.file().unwrap()).unwrap();
    external(&run, Overlay { keymap: Vec::new(), ..with.clone() });
    run.state();
    f8(&run, false, "removed");
    external(&run, with);
    run.state();
    f8(&run, true, "back");
    // A session that has not registered the entry yet has no key for it, and gets it with the entry.
    let opened = |run: &Run, name: &str, when: &str| {
        run.enter(name);
        run.state();
        run.press("F8");
        see(run);
        f8(run, true, when);
        assert_eq!(field(&run.state(), "applied/keymap/bindings"), keys, "{when}: the window is told");
    };
    opened(&run, "two", "in another session");
    opened(&run, "one", "in the first one again");
    // Neither has a start again with the kept file.
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    opened(&run, "one", "after a start");
    opened(&run, "two", "in another session after a start");
    run.refused(&bind("session.undo"), "session.undo");
    let malformed = density("tiny");
    assert_eq!(run.preview(&malformed).0, M6H_E_INVALID_ARGUMENT);
}

/// Until the journal has the change, nothing else has it: a file that changed under the preview stops it before the
/// journal, and a journal write that is rolled back leaves the file and the keys. The change waits for another press.
#[test]
fn overlay_failure_before_journal() {
    let (run, fault) = scripted("c2-before");
    let (code, id) = run.preview(&studio());
    run.ok(code);
    let journal = run.journal("one");
    fault.store(FULL_DISK, Ordering::SeqCst);
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert!(run.error().contains("the change was not recorded"), "{}", run.error());
    assert_eq!((run.file(), run.f8(), run.recorded()), (None, false, Value::Null));
    assert_eq!(run.journal("one"), journal);
    fault.store(SOUND, Ordering::SeqCst);
    run.ok(run.commit(id));
    assert!(run.f8() && run.file().is_some());

    let (code, id) = run.preview(&density("compact"));
    run.ok(code);
    let journal = run.journal("one");
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert!(run.error().contains("changed after this preview was made"), "{}", run.error());
    assert_eq!((run.file(), run.journal("one")), (Some(FULL.as_bytes().to_vec()), journal));
}

/// A journal write whose fate is not known publishes nothing. The next start reads the fate from the journal: here the
/// record is there, so the change waits for the solver, and opening the session wrote nothing.
#[test]
fn overlay_unknown_fate_never_publishes() {
    let (run, fault) = scripted("c2-unknown");
    let (code, id) = run.preview(&studio());
    run.ok(code);
    fault.store(UNKNOWN, Ordering::SeqCst);
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert!(run.error().contains("not known"), "{}", run.error());
    assert_eq!((run.file(), run.f8()), (None, false));
    assert_eq!(field(&run.state(), "applied"), Value::Null);
    assert_eq!(run.commit(id), M6H_E_HOST, "the preview is gone");
    assert_eq!(run.file(), None);
    let folder = run.folder.clone();
    drop(run);

    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("pending"), None, false));
    run.apply(RETRY, None).unwrap();
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
}

/// The program stops at each step between the durable journal entry and the new file. The keys, the look and the file
/// stay the old ones together, the change is said to wait, nothing else is written over it, and both this run and the
/// next start can apply it, without a second journal entry.
#[test]
fn overlay_failure_after_durable_commit() {
    let steps = WriteStep::SAVE;
    let publish = steps.iter().position(|step| *step == WriteStep::PublishOverlay).unwrap();
    for (i, step) in steps[..=publish].iter().enumerate() {
        let (run, _) = scripted("c2-after");
        let before = field(&run.state(), "digest");
        let failed = run.apply(&studio(), Some(*step)).unwrap_err();
        assert!(failed.contains("in this session's history"), "{step:?}: {failed}");
        let state = run.state();
        assert_eq!((field(&state, "recorded"), field(&state, "digest")), (string("pending"), before), "{step:?}");
        assert_eq!((run.file(), run.f8()), (None, false), "{step:?}");
        run.prepared(F8);
        run.prepared(&density("compact"));
        assert_eq!((run.file(), run.f8()), (None, false));

        let folder = run.folder.clone();
        let run = match i % 2 {
            0 => run,
            _ => {
                drop(run);
                let run = Run::again(&folder, 0);
                run.enter("one");
                assert_eq!((run.recorded(), run.file()), (string("pending"), None), "{step:?}");
                run
            }
        };
        let journal = run.journal("one");
        run.apply(RETRY, None).unwrap();
        assert_eq!((run.recorded(), run.f8(), run.journal("one")), (string("in-use"), true, journal), "{step:?}");
    }

    // After the file is there the change is in use, whatever fails next.
    let (run, _) = scripted("c2-after-sync");
    let failed = run.apply(&studio(), Some(WriteStep::SyncOverlayDir)).unwrap_err();
    assert!(failed.contains("saved and are in use"), "{failed}");
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));

    // The other way out of a waiting change: its undo, which needs no file.
    let (run, _) = scripted("c2-after-undo");
    run.apply(&studio(), Some(WriteStep::WriteOverlayTemp)).unwrap_err();
    run.press(UNDO);
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("in-use"), None, false));
    run.apply(&density("compact"), None).unwrap();
}

/// A change is applied again once: a second retry has nothing to do, neither in this run nor after another start, and
/// the preview of the first one is spent.
#[test]
fn overlay_retry_is_idempotent() {
    let (run, _) = scripted("c2-retry");
    run.apply(&studio(), Some(WriteStep::CreateDir)).unwrap_err();
    let (code, id) = run.preview(RETRY);
    run.ok(code);
    assert_eq!((run.file(), run.f8()), (None, false), "a retry is reviewed first");
    run.ok(run.commit(id));
    let (file, journal) = (run.file(), run.journal("one"));
    assert_eq!(run.commit(id), M6H_E_HOST);
    run.refused(RETRY, "no change waits to be applied again");
    assert_eq!((run.file(), run.journal("one")), (file.clone(), journal));
    let folder = run.folder.clone();
    drop(run);

    let run = Run::again(&folder, 0);
    run.enter("one");
    run.refused(RETRY, "no change waits to be applied again");
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("in-use"), file, true));
}

/// Opening an older session, in this run or the next, leaves a newer customisation alone, and so do its undo and its
/// retry. A new change of the older session starts from the newer customisation.
#[test]
fn older_session_never_overwrites_newer_overlay() {
    let (run, _) = scripted("c2-older");
    run.apply(&studio(), None).unwrap();
    run.enter("two");
    assert_eq!(run.recorded(), Value::Null);
    run.apply(&density("compact"), None).unwrap();
    let newer = run.file();
    let folder = run.folder.clone();

    let older = |run: &Run| {
        run.enter("one");
        assert_eq!((run.recorded(), run.file()), (string("other"), newer.clone()));
        let journal = run.journal("one");
        run.press(UNDO);
        run.refused(RETRY, "no change waits to be applied again");
        assert_eq!((run.recorded(), run.file(), run.journal("one")), (string("other"), newer.clone(), journal));
    };
    older(&run);
    drop(run);
    let run = Run::again(&folder, 0);
    older(&run);
    let applied = run.apply(&density("default"), None).unwrap();
    assert_eq!(field(&applied, "look/density"), string("default"));
    assert!(run.f8(), "the newer customisation's other parts stay");
}

/// An undo starts from the file that the change made. When another program wrote the file since, the undo is recorded
/// but its file is not written over, and the state says so.
#[test]
fn overlay_inverse_uses_checked_base() {
    let (run, _) = scripted("c2-inverse");
    run.apply(&density("compact"), None).unwrap();
    run.apply(&studio(), None).unwrap();
    run.press(UNDO);
    assert_eq!(field(&run.state(), "applied/look/density"), string("compact"));
    assert_eq!(Overlay::parse(&run.file().unwrap()).unwrap().theme.density.as_deref(), Some("compact"));

    std::fs::write(run.user().join(FILE), FULL).unwrap();
    run.press(UNDO);
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("other"));
    assert_eq!(field(&state, "applied/look/density"), string("compact"));
    assert!(field(&state, "fault").as_str().unwrap().contains("changed"));
    assert_eq!(run.file(), Some(FULL.as_bytes().to_vec()));
    run.refused(RETRY, "no change waits");
    assert_eq!(run.file(), Some(FULL.as_bytes().to_vec()));
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file()), (string("other"), Some(FULL.as_bytes().to_vec())));
}

/// Safe mode ignores the overlay: no script's change is planned, no waiting change is applied or even named, no undo or
/// redo steps one, and the folder is not touched.
#[test]
fn safe_mode_never_publishes() {
    let (run, _) = scripted("c2-safe");
    run.apply(&density("compact"), None).unwrap();
    run.apply(&studio(), Some(WriteStep::LockFolder)).unwrap_err();
    let (folder, file) = (run.folder.clone(), run.file());
    drop(run);

    let run = Run::again(&folder, 1);
    run.enter("one");
    let journal = run.journal("one");
    let state = run.state();
    assert_eq!((field(&state, "file"), field(&state, "recorded")), (string("safe-mode"), string("unknown")));
    run.refused(&density("default"), "safe mode does not change your customisations");
    run.refused(RETRY, "safe mode does not read");
    run.press(UNDO);
    run.press(REDO);
    assert_eq!((run.state(), run.journal("one"), run.file(), run.f8()), (state, journal, file.clone(), false));
    drop(run);

    // The next ordinary start still has the waiting change.
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file()), (string("pending"), file));
}

/// A preview belongs to the session that it was made in, to this opening of it and to the very change that it shows: with
/// another change of another session at the same order nothing is written, and nothing either once the same session was
/// opened again.
#[test]
fn a_preview_ends_with_its_session() {
    let (run, _) = scripted("c2-instance");
    run.apply(&studio(), Some(WriteStep::CreateDir)).unwrap_err();
    run.enter("two");
    run.apply(&density("compact"), Some(WriteStep::CreateDir)).unwrap_err();
    let (code, id) = run.preview(RETRY);
    run.ok(code);
    // Each opening writes its own epoch, so the journals are read behind it.
    let untouched = |run: &Run, id: u64| {
        let journals = [run.journal("one"), run.journal("two")];
        assert_eq!(run.commit(id), M6H_E_HOST);
        assert!(run.error().contains("prepare it again"), "{}", run.error());
        assert_eq!((run.file(), run.f8()), (None, false));
        assert_eq!([run.journal("one"), run.journal("two")], journals);
        assert_eq!(run.recorded(), string("pending"));
    };
    run.enter("one");
    untouched(&run, id);

    let (code, id) = run.preview(RETRY);
    run.ok(code);
    run.enter("one");
    untouched(&run, id);
    run.apply(RETRY, None).unwrap();
    assert!(run.f8());
}

/// While it is not known whether an undo or a redo was recorded, the change before it is neither applied again nor
/// written over, and the state says so. The next opening of the session knows.
#[test]
fn an_unknown_undo_or_redo_protects_history_and_allows_previews() {
    let held = |run: &Run, file: Option<Vec<u8>>| {
        let state = run.state();
        assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("unknown"), Value::Null));
        assert!(field(&state, "reason").as_str().unwrap().contains("not known"), "{}", state.canonical());
        assert_eq!(field(&state, "pending"), Value::Null);
        run.refused(RETRY, "not known");
        run.prepared(F8);
        let script = run.prepared(&density("compact"));
        assert_eq!(run.told(script, None), "unknown false no");
        assert_eq!(
            (run.undo().0, run.file(), run.f8()),
            (if file.is_some() { M6H_OK } else { M6H_E_HOST }, file, false)
        );
    };
    let (run, fault) = scripted("c2-unknown-undo");
    run.apply(&studio(), Some(WriteStep::CreateDir)).unwrap_err();
    let id = run.prepared(RETRY);
    fault.store(UNKNOWN, Ordering::SeqCst);
    run.press(UNDO);
    assert_eq!(run.told(id, None), "unknown false unknown", "a preview from before is no way around");
    held(&run, None);
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("in-use"), None, false));

    let (run, fault) = scripted("c2-unknown-redo");
    run.apply(&studio(), None).unwrap();
    run.press(UNDO);
    assert_eq!(run.recorded(), string("in-use"));
    let file = run.file();
    fault.store(UNKNOWN, Ordering::SeqCst);
    run.press(REDO);
    held(&run, file.clone());
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("pending"), file, false));
    run.apply(RETRY, None).unwrap();
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
}

/// Nothing of the last change is in force: the state says so with the reason each time, and it cannot be applied again.
fn waits(run: &Run, file: Option<Vec<u8>>, reason: &str) {
    run.refused(RETRY, reason);
    for _ in 0..2 {
        let state = run.state();
        assert_eq!(field(&state, "recorded"), string("pending"), "{}", state.canonical());
        assert!(field(&state, "reason").as_str().unwrap().contains(reason), "{}", state.canonical());
        assert_eq!(field(&state, "overlay").get("theme").and_then(|theme| theme.get("density")), None);
    }
    assert_eq!((run.file(), run.f8()), (file, false));
}

/// A redo and a retry pass the check that the change passed: when a tool took the key since, nothing of the change is put
/// in force, it stays pending with the reason, and its own undo is the way out.
#[test]
fn a_change_that_no_longer_fits_stays_pending_whole() {
    let (run, _) = scripted("c2-fit-redo");
    run.apply(&studio(), None).unwrap();
    run.press(UNDO);
    run.state();
    let file = run.file();
    run.register("see", "F8");
    run.press(REDO);
    let state = run.state();
    assert_eq!((field(&state, "applied"), field(&state, "recorded")), (Value::Null, string("pending")));
    waits(&run, file.clone(), "F8");
    run.press(UNDO);
    assert_eq!((run.recorded(), run.file()), (string("in-use"), file));
    run.apply(&density("compact"), None).unwrap();

    let (run, _) = scripted("c2-fit-retry");
    run.apply(&studio(), Some(WriteStep::CreateDir)).unwrap_err();
    run.register("see", "F8");
    waits(&run, None, "F8");
}

/// The layout that a recorded change shows is one that the program has: a change of a program that had another one is
/// refused whole.
#[test]
fn a_change_to_a_layout_that_is_gone_stays_pending_whole() {
    let (run, _) = scripted("c2-fit-layout");
    let learn = script(
        r#"{"op": "use_layout", "id": "learn", "version": 1}, {"op": "density", "preset": "compact", "version": 1}"#,
    );
    run.apply(&learn, Some(WriteStep::CreateDir)).unwrap_err();
    let product = json::parse(PRODUCT.as_bytes()).unwrap();
    let mut fields = product.as_object().unwrap().clone();
    let layouts = fields["layouts"].as_array().unwrap()[..1].to_vec();
    fields.insert("layouts".to_owned(), Value::Array(layouts));
    let product = Value::Object(fields).canonical();
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_overlay_lay(run.host, product.as_ptr(), product.len()) });
    waits(&run, None, "there is no layout learn");
}

/// The preview shows what a change takes out of the file, also where nothing of it is in force: here a key of a tool that
/// is not registered.
#[test]
fn a_preview_shows_the_entries_that_are_not_in_force() {
    let (run, _) = scripted("c2-stored");
    let f7 = r#"{"format": "magic600-overlay", "version": 1,
      "keymap": [{"key": "F7", "context": "global", "command": "tool.mine.see"}]}"#;
    run.apply(f7, None).unwrap();
    let unbind = r#"{"op": "unbind", "context": "global", "chord": "F7", "version": 1}"#;
    let defaults = r#"{"op": "key_defaults", "version": 1}"#;
    let dense = r#"{"op": "density", "preset": "compact", "version": 1}"#;
    for (operations, with_density) in [
        (unbind.to_owned(), false),
        (defaults.to_owned(), false),
        (format!("{dense}, {unbind}"), true),
        (format!("{defaults}, {dense}"), true),
    ] {
        run.ok(run.preview(&script(&operations)).0);
        let stored = run.listed("stored");
        assert_eq!(stored.len(), 1 + usize::from(with_density), "{operations}");
        let (place, key) = &stored[0];
        assert_eq!((place.as_str(), field(key, "before/command")), ("keymap.global.F7", string("tool.mine.see")));
        assert_eq!((field(key, "before/key"), field(key, "after")), (string("F7"), Value::Null));
        assert_eq!(field(key, "reason"), string("there is no command tool.mine.see"));
        let places: Vec<String> = run.listed("changes").into_iter().map(|(place, _)| place).collect();
        assert_eq!(places, if with_density { vec!["theme.density".to_owned()] } else { vec![] });
        if with_density {
            let (place, density) = &stored[1];
            assert_eq!((place.as_str(), field(density, "reason")), ("theme.density", Value::Null));
        }
    }
}

/// A run without its whole provenance, or of a program that is not the solver's own, stages nothing. The record keeps the
/// provenance of the one that did.
#[test]
fn a_run_is_named_whole_and_the_record_keeps_its_name() {
    let (run, _) = scripted("c2-run");
    let journal = run.journal("one");
    let good = json::parse(density("compact").as_bytes()).unwrap();
    let with = |edit: &dyn Fn(&mut std::collections::BTreeMap<String, Value>)| {
        let mut request = good.as_object().unwrap().clone();
        let mut asked = request["customisation"].as_object().unwrap().clone();
        edit(&mut asked);
        request.insert("customisation".to_owned(), Value::Object(asked));
        Value::Object(request).canonical()
    };
    for name in ["module", "entry", "author", "closure", "source", "policy"] {
        assert_eq!(run.preview(&with(&|asked| drop(asked.remove(name)))).0, M6H_E_INVALID_ARGUMENT, "{name}");
        let other = with(&|asked| drop(asked.insert(name.to_owned(), Value::Int(1))));
        assert_eq!(run.preview(&other).0, M6H_E_INVALID_ARGUMENT, "{name}");
    }
    let imported = with(&|asked| drop(asked.insert("author".to_owned(), string("imported"))));
    assert_eq!(run.preview(&imported).0, M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.journal("one"), journal);
    run.apply(&with(&|asked| drop(asked.insert("module".to_owned(), string("arranger")))), None).unwrap();
    let objects = std::fs::read_dir(run.folder.join("one").join("objects")).unwrap();
    let mut held =
        objects.map(|one| String::from_utf8_lossy(&std::fs::read(one.unwrap().path()).unwrap()).into_owned());
    assert!(held.any(|object| object.contains(r#""module":"arranger""#)), "the record names the run");
}

/// A module that is replaced between the preview and Apply ends the preview, before anything is recorded, and the run of
/// another version of a module than the one in use stages nothing.
#[test]
fn a_replaced_module_ends_the_preview() {
    let (run, _) = scripted("c2-replaced");
    let request = density("compact");
    let asked = json::parse(request.as_bytes()).unwrap();
    let named = |name: &str| field(&asked, name).as_str().unwrap().to_owned();
    let (module, closure) = (named("customisation/module"), named("customisation/closure"));
    let journal = run.journal("one");
    // Another closure, and the same one after another approval.
    for (other, check) in [("0".repeat(64), CHECK), (closure.clone(), OTHER_CHECK)] {
        run.activate(&module, &closure, CHECK);
        let earlier = named_run(run.ran(&field(&asked, "customisation")).unwrap(), &string("solve"));
        let id = run.prepared(&request);
        // SAFETY: the fixture owns this idle handle.
        let job = launched(unsafe { &mut *run.host }, CHECK).unwrap();
        run.activate(&module, &other, check);
        assert_eq!(run.commit(id), M6H_E_HOST);
        assert!(run.error().contains("was replaced after this preview was made"), "{}", run.error());
        run.refused(&earlier, "run it again");
        // SAFETY: a live handle, used on this thread only and between calls.
        let late = completed(unsafe { &mut *run.host }, &field(&asked, "customisation"), job);
        assert!(late.unwrap_err().1.contains("run it again"), "a job of the earlier version ends late");
        assert_eq!((run.journal("one"), run.file()), (journal.clone(), None));
    }
    run.activate(&module, &closure, CHECK);
    run.apply(&request, None).unwrap();

    // What is told of one session says nothing of the next one, where the module is not in use.
    // SAFETY: the fixture owns this idle handle.
    let job = launched(unsafe { &mut *run.host }, CHECK).unwrap();
    run.enter("two");
    run.activate(&module, &closure, CHECK);
    // SAFETY: a live handle, used on this thread only and between calls.
    let elsewhere = completed(unsafe { &mut *run.host }, &field(&asked, "customisation"), job);
    assert!(elsewhere.unwrap_err().1.contains("run it again"));
    run.ok(run.preview(&density("comfortable")).0);
}

/// What a script asks for comes from the host's own record of a completed run and from no caller: a request that says it
/// itself is refused, and so is a number that is not a run of this opening of this session. Nothing is recorded.
#[test]
fn a_change_comes_from_a_run_of_the_open_session() {
    let (run, _) = scripted("c2-own-run");
    let asked = json::parse(density("compact").as_bytes()).unwrap();
    let answer = field(&asked, "customisation");
    let refused = |request: &str, reason: &str| {
        let journals = ["one", "two"].map(|name| std::fs::read(run.folder.join(name).join(JOURNAL)).ok());
        assert_eq!(run.ask(request).0, M6H_E_HOST, "{request}");
        assert!(run.error().contains(reason), "{}", run.error());
        assert_eq!(["one", "two"].map(|name| std::fs::read(run.folder.join(name).join(JOURNAL)).ok()), journals);
        assert_eq!(run.file(), None);
    };
    refused(&density("compact"), "is asked for by the run's number");
    let number = run.ran(&answer).unwrap();
    let request = named_run(number, &string("solve"));
    run.ok(run.ask(&request).0);
    refused(&named_run(number + 1, &string("solve")), "not one of the open session");
    // No field beside the number says what the run asked for.
    let mut more = json::parse(request.as_bytes()).unwrap().as_object().unwrap().clone();
    more.insert("operations".to_owned(), field(&answer, "operations"));
    assert_eq!(run.ask(&Value::Object(more).canonical()).0, M6H_E_INVALID_ARGUMENT);

    for name in ["two", "one"] {
        run.enter(name);
        run.activate("customise", field(&answer, "closure").as_str().unwrap(), CHECK);
        refused(&request, "not one of the open session");
    }
    // SAFETY: the fixture holds the only reference to this idle host.
    let previous = launched(unsafe { &mut *run.host }, CHECK).unwrap();
    run.enter("one");
    run.activate("customise", field(&answer, "closure").as_str().unwrap(), CHECK);
    // SAFETY: the new opening uses the same host.
    let late = completed(unsafe { &mut *run.host }, &answer, previous);
    assert!(late.unwrap_err().1.contains("another opening or epoch"));
    assert_eq!(run.ran(&answer).unwrap(), number + 1, "a rejected job issues no number");
}

/// A run that asks for a filter names the press for the window and stages nothing. A run of a replaced version or of an
/// earlier opening, and one that asks for anything beside the filter, asks for nothing.
#[test]
fn a_filter_comes_from_a_run_of_the_version_and_the_opening_in_use() {
    let (run, _) = scripted("c2-filter-run");
    let answer = |operations: &str| field(&json::parse(script(operations).as_bytes()).unwrap(), "customisation");
    let preset = r#"{"op": "filter_preset", "orbit": 33, "preset": "unsolved-in-orbit", "version": 1}"#;
    let one = answer(preset);
    let closure = field(&one, "closure").as_str().unwrap().to_owned();
    // SAFETY: the fixture holds the only reference to this idle host.
    let job = || launched(unsafe { &mut *run.host }, CHECK).unwrap();
    let ask = |answer: &Value, job| {
        // SAFETY: as above.
        match asked(unsafe { &mut *run.host }, answer, job) {
            Ok(Asked::Filter(ask)) => Ok((ask.row(), ask.argument())),
            Ok(Asked::Changes(_)) => panic!("a filter is no change of the shell"),
            Err((_, why)) => Err(why),
        }
    };
    run.activate("customise", &closure, CHECK);
    let journal = run.journal("one");
    assert_eq!(ask(&one, job()), Ok(("filter.preset", "unsolved-in-orbit O33".to_owned())));

    for beside in [r#"{"op": "density", "preset": "compact", "version": 1}"#, preset] {
        for both in [format!("{preset}, {beside}"), format!("{beside}, {preset}")] {
            assert!(ask(&answer(&both), job()).unwrap_err().contains("changes nothing else"), "{both}");
        }
    }
    let late = job();
    run.activate("customise", &"0".repeat(64), CHECK);
    assert!(ask(&one, late).unwrap_err().contains("run it again"), "a replaced version");
    assert_eq!((run.journal("one"), run.file()), (journal, None));
    run.activate("customise", &closure, CHECK);
    let late = job();
    run.enter("two");
    run.enter("one");
    run.activate("customise", &closure, CHECK);
    assert!(ask(&one, late).unwrap_err().contains("another opening or epoch"));
    assert_eq!(run.file(), None);
}

/// Safe mode leaves the solver's file out and nothing else: a script that the solver runs there asks for a filter as
/// anywhere, whole, since the filter's button is the program's own and the request reads and writes no customisation.
#[test]
fn a_script_asks_for_a_filter_in_safe_mode_too() {
    let run = Run::again(&folder("c2-filter-safe"), 1);
    run.enter("one");
    let preset = r#"{"op": "filter_preset", "orbit": 33, "preset": "orbit", "version": 1}"#;
    let answer = field(&json::parse(script(preset).as_bytes()).unwrap(), "customisation");
    run.activate("customise", field(&answer, "closure").as_str().unwrap(), CHECK);
    // SAFETY: the fixture holds the only reference to this idle host.
    let host = unsafe { &mut *run.host };
    let job = launched(host, CHECK).unwrap();
    match asked(host, &answer, job) {
        Ok(Asked::Filter(ask)) => assert_eq!((ask.row(), ask.argument()), ("filter.preset", "orbit O33".to_owned())),
        Ok(Asked::Changes(_)) => panic!("a filter is no change of the shell"),
        Err((_, why)) => panic!("{why}"),
    }
    assert_eq!(run.file(), None);
}

/// A key that a script bound to a filter's press is the window's: the file says the row, the argument and what the key is
/// called, the host's own router leaves the key alone, and undo takes it back.
#[test]
fn a_filters_key_is_the_windows() {
    let (run, _) = scripted("c2-filter-key");
    let bound = f8_op(r#""bind_preset", "preset": "orbit""#);
    run.apply(&bound, None).unwrap();
    let file = Overlay::parse(&run.file().unwrap()).unwrap();
    let key = file.keymap.iter().find(|held| held.key == "F8").unwrap();
    assert_eq!((key.command.as_str(), key.argument.as_deref()), ("filter.preset", Some("orbit working")));
    assert_eq!(key.label.as_deref(), Some("Only the working orbit"));
    assert_eq!(run.recorded(), string("in-use"));
    run.press(UNDO);
    assert_eq!(run.recorded(), string("in-use"));
    let file = run.file().map(|text| Overlay::parse(&text).unwrap());
    assert!(file.is_none_or(|file| file.keymap.iter().all(|held| held.key != "F8")));
}

/// A session with the layouts `solve` alone, as a program without the others lays them.
fn lay_without_learn(run: &Run) -> Value {
    let product = json::parse(PRODUCT.as_bytes()).unwrap();
    let mut fields = product.as_object().unwrap().clone();
    let layouts = fields["layouts"].as_array().unwrap()[..1].to_vec();
    fields.insert("layouts".to_owned(), Value::Array(layouts));
    let product = Value::Object(fields).canonical();
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_overlay_lay(run.host, product.as_ptr(), product.len()) });
    run.answer()
}

fn use_layout(id: &str) -> String {
    script(&format!(r#"{{"op": "use_layout", "id": "{id}", "version": 1}}"#))
}

/// The entries of `answer` that are not in force, as `(place, code)`.
fn left(answer: &Value) -> Vec<(String, String)> {
    let word = |one: &Value, name: &str| field(one, name).as_str().unwrap().to_owned();
    let dropped = field(answer, "dropped");
    dropped.as_array().unwrap().iter().map(|one| (word(one, "place"), word(one, "code"))).collect()
}

/// A layout that waits for the window is compared with the layouts of the very answer that shows it: when a later write,
/// or the program itself, does not have it any more, the answer shows none and says why.
#[test]
fn a_waiting_layout_that_is_gone_is_not_shown() {
    let gone = [("layout".to_owned(), "unknown-layout".to_owned())];
    let (run, _) = scripted("c2-gone-write");
    run.apply(FULL, None).unwrap();
    // The window did not say that it shows `mine`, so the next start shows it again.
    run.apply(&use_layout("mine"), None).unwrap();
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    let id = run.prepared(F8);
    run.ok(run.commit(id));
    let answer = run.answer();
    assert_eq!((answer.get("layout"), left(&answer)), (None, gone.to_vec()), "{}", answer.canonical());
    let message = field(&field(&answer, "dropped").as_array().unwrap()[0], "message");
    assert_eq!(message, string("there is no layout mine"));

    let (run, _) = scripted("c2-gone-lay");
    run.apply(&mixed("comfortable"), None).unwrap();
    run.press(UNDO);
    run.state();
    run.press(REDO);
    run.ok(run.preview(&density("compact")).0);
    let answer = lay_without_learn(&run);
    assert_eq!((answer.get("layout"), left(&answer)), (None, gone.to_vec()), "{}", answer.canonical());
    let state = run.state();
    assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("incomplete"), Value::Null));
    assert_eq!(field(&state, "reason"), string("there is no layout learn"));
}

/// The layout in use is in no file, so after a restart a change that shows one is not said to be in use: the state and the
/// lay show its layout again until the window says that it does, which later starts know. Nothing waits for that.
#[test]
fn a_layout_is_shown_again_after_a_restart_until_the_window_says_so() {
    let again = |run: Run| {
        let folder = run.folder.clone();
        drop(run);
        let run = Run::again(&folder, 0);
        run.enter("one");
        run
    };
    let asks = |run: &Run, layout: &str| {
        for state in [run.state(), run.state()] {
            assert_eq!(field(&state, "recorded"), string("unconfirmed"), "{}", state.canonical());
            assert!(field(&state, "reason").as_str().unwrap().contains("not confirmed"));
            assert_eq!(field(&state, "applied/layout"), string(layout));
        }
        assert_eq!(field(&run.lay(), "layout"), string(layout));
    };
    let (run, _) = scripted("c2-shown");
    run.apply(&use_layout("learn"), None).unwrap();
    assert_eq!((run.recorded(), run.file()), (string("in-use"), None), "this run showed it");

    let run = again(run);
    asks(&run, "learn");
    let current = field(&run.state(), "applied");
    let wrong = json::object([("layout", string("solve")), ("token", field(&current, "token"))]);
    assert_eq!(field(&run.confirm(&wrong), "recorded"), string("unconfirmed"), "another layout confirms nothing");
    let state = run.confirm(&current);
    assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("in-use"), Value::Null));
    let run = again(run);
    let state = run.state();
    assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("in-use"), Value::Null));

    // The choice of a layout alone is no step; one beside a setting is. The program stops between the durable undo and the
    // file, so the step waits whole, and its layout is shown from when it is in force.
    let shown = run.apply(&moved("learn", "solve", "comfortable"), None).unwrap();
    run.confirm(&shown);
    run.press(UNDO);
    let run = again(run);
    let state = run.state();
    assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("pending"), Value::Null));
    assert_eq!(field(&run.apply(RETRY, None).unwrap(), "layout"), string("learn"));
    let run = again(run);
    asks(&run, "learn");
    let applied = run.apply(&density("compact"), None).unwrap();
    assert_eq!(field(&applied, "layout"), string("learn"), "an unrelated change is made, and shows it too");
    assert_eq!(run.recorded(), string("in-use"));
}

fn f8_op(rest: &str) -> String {
    script(&format!(r#"{{"op": {rest}, "context": "global", "chord": "F8", "version": 1}}"#))
}

/// Every way of restoring the source has the same answer and the same previews.
#[test]
fn a_restored_source_is_pending_however_it_got_there() {
    let bind = || f8_op(r#""bind", "target": "display.frame.toggle""#);
    let still = |run: Run, word: &str| -> Run {
        run.enter("one");
        assert_eq!(run.recorded(), string(word));
        let folder = run.folder.clone();
        drop(run);
        let run = Run::again(&folder, 0);
        run.enter("one");
        assert_eq!((run.recorded(), run.f8()), (string(word), false));
        for request in [density("compact"), FULL.to_owned()] {
            run.ok(run.preview(&request).0);
        }
        run
    };
    let (run, _) = scripted("c2-back-file");
    run.apply(&bind(), None).unwrap();
    let (code, id) = run.undo();
    run.ok(code);
    run.ok(run.commit(id));
    let run = still(run, "pending");
    run.prepared(RETRY);

    let (run, _) = scripted("c2-back-session");
    run.apply(&bind(), None).unwrap();
    run.enter("two");
    run.apply(&f8_op(r#""unbind""#), None).unwrap();
    still(run, "pending");

    let (run, _) = scripted("c2-back-hand");
    run.apply(&bind(), None).unwrap();
    let folder = run.folder.clone();
    drop(run);
    std::fs::write(folder.join("user").join(FILE), Overlay::default().text()).unwrap();
    let run = still(Run::again(&folder, 0), "pending");
    let state = run.state();
    assert!(field(&state, "reason").as_str().unwrap().contains("starting settings"), "{}", state.canonical());
    assert_eq!(field(&state, "pending/step"), string("change"));
    run.apply(RETRY, None).unwrap();
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
}

/// The file has the whole change, and a part of it has no effect since its tool is not there: the state says which part
/// and why, as the dropped entries do, and holds nothing up. With the tool there the change is in use again, by a new lay
/// or by applying it again, and its undo is open all the while.
#[test]
fn a_change_with_a_part_without_effect_is_incomplete() {
    let see = |run: &Run| {
        let (m, e) = ("mine", "see");
        // SAFETY: a live handle and readable bytes; no chord.
        run.ok(unsafe {
            m6h_register_row(run.host, m.as_ptr(), m.len(), e.as_ptr(), e.len(), e.as_ptr(), e.len(), ptr::null(), 0)
        });
    };
    let (run, _) = scripted("c2-incomplete");
    see(&run);
    let dense = r#"{"op": "density", "preset": "compact", "version": 1}"#;
    let bind = r#"{"op": "bind", "context": "global", "chord": "F8", "target": "tool.mine.see", "version": 1}"#;
    run.apply(&script(&format!("{dense}, {bind}")), None).unwrap();
    assert_eq!(run.recorded(), string("in-use"));
    let folder = run.folder.clone();
    drop(run);

    let why = "there is no command tool.mine.see";
    let incomplete = |run: &Run| {
        let state = run.state();
        assert_eq!(field(&state, "recorded"), string("incomplete"), "{}", state.canonical());
        let one = json::object([("place", string("keymap.global.F8")), ("reason", string(why))]);
        assert_eq!((field(&state, "no_effect"), field(&state, "reason")), (Value::Array(vec![one]), string(why)));
        assert_eq!(left(&run.lay()), [("keymap[0]".to_owned(), "unknown-row".to_owned())]);
    };
    for by_retry in [false, true] {
        let run = Run::again(&folder, 0);
        run.enter("one");
        incomplete(&run);
        run.refused(RETRY, why);
        incomplete(&run);
        run.ok(run.preview(&density("comfortable")).0);
        see(&run);
        match by_retry {
            true => run.refused(RETRY, "no change waits"),
            false => assert_eq!(left(&run.lay()), []),
        }
        let state = run.state();
        assert_eq!(field(&state, "recorded"), string("in-use"));
        assert_eq!(field(&state, "no_effect"), Value::Array(vec![]));
    }
    let run = Run::again(&folder, 0);
    run.enter("one");
    incomplete(&run);
    run.press(UNDO);
    assert_eq!((run.recorded(), Overlay::parse(&run.file().unwrap())), (string("in-use"), Ok(Overlay::default())));
}

/// A history that cannot be read to its end cannot say which change is the last, whether or not the part that is read has
/// one: the state says so with the reason, a retry is refused, and an unrelated file is written all the same.
#[test]
fn a_history_with_an_unread_part_says_so() {
    for (name, whole) in [("c2-unread-first", 0), ("c2-unread-second", 1)] {
        let (run, _) = scripted(name);
        let mut ends = vec![run.journal("one").len()];
        for change in [density("compact"), density("comfortable"), density("compact")] {
            run.apply(&change, None).unwrap();
            ends.push(run.journal("one").len());
        }
        let (folder, file) = (run.folder.clone(), run.file());
        drop(run);
        let at = folder.join("one").join(JOURNAL);
        let mut journal = std::fs::read(&at).unwrap();
        journal[(ends[whole] + ends[whole + 1]) / 2] ^= 1;
        std::fs::write(&at, journal).unwrap();

        let run = Run::again(&folder, 0);
        run.enter("one");
        let state = run.state();
        assert_eq!(field(&state, "recorded"), string("unknown"), "{name}: {}", state.canonical());
        assert!(field(&state, "reason").as_str().unwrap().contains("cannot be read to its end"), "{name}");
        run.refused(RETRY, "cannot be read to its end");
        assert_eq!(run.file(), file);
        run.apply(F8, None).unwrap();
    }
}

/// A key that a file by hand binds twice is one key: the first binding counts, the other one is told as a duplicate, and
/// what the program writes over it, a script's change, its undo and the way back to that very file, has one binding.
#[test]
fn a_key_bound_twice_by_hand_is_one_key() {
    let run = Run::create("c2-twice", &checkout().join("assets"));
    let twice = F8.replace(
        r#""keymap": ["#,
        r#""keymap": [{"key": "F8", "context": "global", "command": "display.frame.toggle"},
           {"key": "F8", "context": "global", "command": "theme.select"},"#,
    );
    std::fs::create_dir_all(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), &twice).unwrap();
    run.open(0);
    let both = [1, 2].map(|i| (format!("keymap[{i}]"), "duplicate".to_owned()));
    assert_eq!(left(&run.lay()), both);
    run.enter("one");
    run.refused(&f8_op(r#""bind", "target": "theme.select""#), "a script binds no key to theme.select");
    let held = |run: &Run| {
        let file = Overlay::parse(&run.file().unwrap()).unwrap();
        file.keymap.iter().map(|held| held.command.clone()).collect::<Vec<_>>()
    };
    assert_eq!(held(&run).len(), 3);
    run.apply(&density("compact"), None).unwrap();
    assert_eq!((run.recorded(), held(&run)), (string("in-use"), vec!["display.frame.toggle".to_owned()]));
    run.press(UNDO);
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
    assert_eq!(held(&run), ["display.frame.toggle"]);

    // The same file again, from the window and from the version that it was.
    let id = run.prepared(&twice);
    assert_eq!(left(&run.answer()), both);
    let before = run.file();
    run.ok(run.commit(id));
    assert_eq!(run.file(), before, "the normalized entries are unchanged");
    assert_eq!(held(&run).len(), 1);
    for _ in 0..2 {
        let (code, id) = run.undo();
        run.ok(code);
        run.ok(run.commit(id));
        assert_eq!(held(&run).len(), 1);
    }
    assert_eq!(run.undo().0, M6H_E_HOST, "there is no earlier version");
}

/// A step of the layout history that another call than the state puts in force still reaches the window: the next state
/// hands it over, once, and a commit answers with the layout that such a step shows.
#[test]
fn a_step_that_another_call_publishes_reaches_the_window() {
    let (run, _) = scripted("c2-handed");
    run.apply(&studio(), None).unwrap();
    run.apply(&mixed("default"), None).unwrap();

    run.press(UNDO);
    run.ok(run.preview(&density("compact")).0);
    let applied = field(&run.state(), "applied");
    assert_eq!((field(&applied, "layout"), field(&applied, "look/density")), (string("solve"), string("comfortable")));
    assert_eq!(field(&run.state(), "applied"), Value::Null, "once");

    // The next change shows no layout of its own, so the one before it, which the window was not told of, stays.
    run.press(REDO);
    run.ok(run.preview(&density("compact")).0);
    run.press(UNDO);
    let applied = run.apply(&density("compact"), None).unwrap();
    assert_eq!((field(&applied, "layout"), field(&applied, "look/density")), (string("solve"), string("compact")));

    // Neither does a change of the file itself, and a choice that the window did not confirm is shown with it.
    run.apply(&use_layout("learn"), None).unwrap();
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    let (code, id) = run.preview(F8);
    run.ok(code);
    run.ok(run.commit(id));
    let applied = run.answer();
    assert_eq!(field(&applied, "layout"), string("learn"), "the file's own change shows no layout");
    let state = run.confirm(&applied);
    assert_eq!((field(&state, "applied"), field(&state, "recorded")), (Value::Null, string("other")));
}

/// A commit of a file's own change that does not simply succeed says in fields what became of it, so that the window
/// compares no sentence. No session's history has such a change.
#[test]
fn a_failed_commit_of_a_file_says_what_happened() {
    let (run, _) = scripted("c2-told-file");
    assert_eq!(run.told(99, None), "stale false no", "there is no such preview");
    let id = run.prepared(F8);
    assert_eq!(run.told(id, Some(WriteStep::WriteOverlayTemp)), "not-written false no");
    assert_eq!((run.file(), run.f8()), (None, false));
    assert_eq!(run.told(id, None), "stale false no", "the preview is spent");

    // The settings are in use, so the answer has what the window takes over, too.
    let id = run.prepared(F8);
    let digest = field(&run.answer(), "digest");
    assert_eq!(run.told(id, Some(WriteStep::SyncOverlayDir)), "not-synced true no");
    let answer = run.answer();
    assert_eq!((field(&answer, "digest"), run.f8()), (digest, true));
    assert_eq!(field(&answer, "keymap/bindings").as_array().unwrap().len(), 1);
    assert_eq!(field(&run.state(), "applied"), Value::Null, "the window was told");

    let id = run.prepared(r#"{"format": "magic600-overlay", "version": 1}"#);
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    assert_eq!(run.told(id, None), "stale false no", "another program wrote the file");
    assert_eq!(run.file(), Some(FULL.as_bytes().to_vec()));
}

/// The same for a script's change and a retry, which the session's history has or has not: refused by the journal, not
/// known to it, recorded without its file, in use, and held back by an earlier change that waits.
#[test]
fn a_failed_commit_of_a_scripts_change_says_what_happened() {
    let (run, fault) = scripted("c2-told-script");
    let id = run.prepared(&density("compact"));
    fault.store(FULL_DISK, Ordering::SeqCst);
    assert_eq!(run.told(id, None), "not-recorded false no");
    fault.store(SOUND, Ordering::SeqCst);
    run.ok(run.commit(id));

    // A file that cannot be read is not said to have changed, and nothing is recorded over it.
    let id = run.prepared(&studio());
    let (at, file, journal) = (run.user().join(FILE), run.file().unwrap(), run.journal("one"));
    std::fs::remove_file(&at).unwrap();
    std::fs::create_dir(&at).unwrap();
    assert_eq!(run.told(id, None), "not-written false no");
    assert_eq!(run.journal("one"), journal);
    let missing = run.state();
    assert_eq!(field(&missing, "recorded"), string("unknown"));
    assert_eq!(field(&missing, "file"), string("unreadable"));
    assert_eq!(field(&missing, "overlay"), Value::Null);
    std::fs::remove_dir(&at).unwrap();
    std::fs::write(&at, file).unwrap();

    let id = run.prepared(&studio());
    assert_eq!(run.told(id, Some(WriteStep::CreateDir)), "not-written false pending");
    assert_eq!(run.told(id, None), "stale false no", "only a change that was not recorded keeps its preview");
    let id = run.prepared(RETRY);
    assert_eq!(run.told(id, Some(WriteStep::CreateDir)), "not-written false pending");
    let id = run.prepared(RETRY);
    run.register("see", "F7");
    assert_eq!(run.told(id, None), "stale false pending", "the change still waits");
    let id = run.prepared(RETRY);
    assert_eq!(run.told(id, Some(WriteStep::SyncOverlayDir)), "not-synced true yes");
    assert_eq!((field(&run.answer(), "look/density"), run.f8()), (string("comfortable"), true));

    // A changed base refuses the old preview, even after a durable undo.
    let id = run.prepared(&density("default"));
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    run.press(UNDO);
    assert_eq!(run.recorded(), string("other"));
    assert_eq!(run.told(id, None), "stale false no");
    run.prepared(&density("default"));

    let (run, _) = scripted("c2-changed-undo");
    run.apply(&studio(), None).unwrap();
    let id = run.prepared(&density("default"));
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    run.press(UNDO);
    assert_eq!(run.told(id, None), "stale false other");
    assert_eq!(run.told(id, None), "stale false no");

    let (run, fault) = scripted("c2-told-unknown");
    let id = run.prepared(&studio());
    fault.store(UNKNOWN, Ordering::SeqCst);
    assert_eq!(run.told(id, None), "unknown false unknown");
    let (run, fault) = scripted("c2-told-unknown-undo");
    run.apply(&studio(), None).unwrap();
    let id = run.prepared(&density("compact"));
    fault.store(UNKNOWN, Ordering::SeqCst);
    run.press(UNDO);
    assert_eq!(run.told(id, None), "unknown false no", "this change was not tried");
}

/// Every preview has the whole look that would be in use, not only what changes in it: the commit then answers the same.
#[test]
fn a_preview_has_the_whole_look_that_would_be_in_use() {
    let (run, _) = scripted("c2-look");
    let applied = |(code, id): (i32, u64)| {
        run.ok(code);
        let look = field(&run.answer(), "look");
        run.ok(run.commit(id));
        assert_eq!(field(&run.answer(), "look"), look);
        (look.get("scale").cloned(), look.get("density").cloned())
    };
    let scale = r#"{"format": "magic600-overlay", "version": 1, "theme": {"scale": 1.5}}"#;
    let larger = Some(string("1.5"));
    assert_eq!(applied(run.preview(scale)), (larger.clone(), None));
    assert_eq!(applied(run.preview(&density("compact"))), (larger.clone(), Some(string("compact"))));
    assert_eq!(applied(run.undo()), (larger.clone(), None));
    run.apply(&density("comfortable"), Some(WriteStep::CreateDir)).unwrap_err();
    assert_eq!(applied(run.preview(RETRY)), (larger, Some(string("comfortable"))));
}

/// While a change waits, the state tells each time which one it is and what it changes, as the preview of a retry does,
/// and makes no preview of its own. A change that cannot be applied again is told whole as well.
#[test]
fn the_state_tells_of_the_change_that_waits() {
    let waiting = |run: &Run, step: &str| {
        let waiting = field(&run.state(), "pending");
        let words = ["name", "source", "step"].map(|name| field(&waiting, name));
        assert_eq!(words, ["studio", "customise", step].map(string), "{}", waiting.canonical());
        waiting
    };
    let (run, _) = scripted("c2-waiting");
    assert_eq!(field(&run.state(), "pending"), Value::Null);
    let learn =
        studio().replace(r#"{"op": "pair""#, r#"{"op": "use_layout", "id": "learn", "version": 1}, {"op": "pair""#);
    run.apply(&learn, Some(WriteStep::CreateDir)).unwrap_err();
    let change = waiting(&run, "change");
    let id = run.prepared(RETRY);
    let preview = run.answer();
    for name in ["changes", "stored", "layout"] {
        assert_eq!(field(&change, name), field(&preview, name), "{name}");
    }
    assert!(field(&change, "changes").as_array().unwrap().len() >= 3, "{}", change.canonical());
    let folder = run.folder.clone();
    drop(run);

    // After another start too, before anything was tried; and the preview that is open stays the last one.
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!(waiting(&run, "change"), change);
    assert_eq!(run.told(id, None), "stale false no", "a preview of the last run");
    let id = run.prepared(RETRY);
    assert_eq!(waiting(&run, "change"), change);
    run.ok(run.commit(id));
    assert_eq!(field(&run.state(), "pending"), Value::Null);

    // The undo of the same change leads the other way.
    let bytes = run.file().unwrap();
    run.press(UNDO);
    run.state();
    std::fs::write(run.user().join(FILE), &bytes).unwrap();
    run.lay();
    let undo = waiting(&run, "undo");
    assert_eq!((field(&change, "layout"), field(&undo, "layout")), (string("learn"), string("solve")));
    let sides = |waiting: &Value, sides: [&str; 2]| -> Vec<[Value; 3]> {
        let changes = field(waiting, "changes");
        let side = |one: &Value| ["place", sides[0], sides[1]].map(|name| field(one, name));
        changes.as_array().unwrap().iter().map(side).collect()
    };
    assert_eq!(sides(&undo, ["after", "before"]), sides(&change, ["before", "after"]));

    let (run, _) = scripted("c2-waiting-redo");
    run.apply(&studio(), None).unwrap();
    run.press(UNDO);
    run.state();
    let initial = run.file().unwrap();
    run.press(REDO);
    run.state();
    std::fs::write(run.user().join(FILE), initial).unwrap();
    waiting(&run, "redo");

    // A tool took the key since: the whole change waits, and the key is told with the reason.
    let (run, _) = scripted("c2-waiting-unfit");
    run.apply(&studio(), Some(WriteStep::CreateDir)).unwrap_err();
    run.register("see", "F8");
    let unfit = waiting(&run, "change");
    let of = |name: &str| -> Vec<Value> {
        let list = field(&unfit, name);
        let key = |one: &&Value| field(one, "place") == string("keymap.global.F8");
        list.as_array().unwrap().iter().filter(key).cloned().collect()
    };
    let [key] = of("stored").try_into().unwrap();
    assert_eq!(field(&key, "after/command"), string("display.frame.toggle"));
    assert!(field(&key, "reason").as_str().unwrap().contains("F8"), "{}", key.canonical());
    assert_eq!(of("changes"), []);
}

/// The state that is asked for while a posted key is being routed waits for it, as every call that reads the session does:
/// a step of the layout history is in force and told of at once, and not when some later call happens to come.
#[test]
fn the_state_waits_for_a_posted_key() {
    let (run, _) = scripted("c2-in-flight");
    run.apply(&studio(), None).unwrap();
    run.press(UNDO);
    run.key_waits();
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("in-use"), "{}", state.canonical());
    assert_eq!((field(&state, "applied/look").get("density"), run.f8()), (None, false));
    assert_eq!(Overlay::parse(&run.file().unwrap()), Ok(Overlay::default()));
}

/// Two presses of undo or redo before the window asks: the second one waits, so that the layout which the first one
/// brings back is not lost. The layout, the keys, the file and the journal then agree.
#[test]
fn a_second_layout_step_waits_until_the_first_is_in_force() {
    let (run, _) = scripted("c2-two");
    // The file names the one before it, so its settings are compared and not its bytes.
    let held = |run: &Run| Overlay::parse(&run.file().unwrap()).unwrap();
    run.apply(&studio(), None).unwrap();
    let first = held(&run);
    run.apply(&mixed("compact"), None).unwrap();
    let with = held(&run);
    let shown = |run: &Run| {
        let state = run.state();
        assert_eq!(field(&state, "recorded"), string("in-use"));
        let id = field(&state, "applied/layout");
        run.confirm(&field(&state, "applied"));
        id
    };
    for posted in [false, true] {
        let twice = |row: &str| {
            if posted {
                run.key_waits();
            }
            [row, row].into_iter().for_each(|row| run.press(row));
        };
        twice(UNDO);
        assert_eq!((shown(&run), run.f8()), (string("solve"), true), "the first undo alone, {posted}");
        assert_eq!(held(&run), first);
        run.press(UNDO);
        assert_eq!((run.recorded(), run.f8()), (string("in-use"), false));
        assert_eq!(held(&run), Overlay::default());
        twice(REDO);
        assert_eq!((field(&run.state(), "applied/look/density"), run.f8()), (string("comfortable"), true));
        run.press(REDO);
        assert_eq!((shown(&run), run.f8()), (string("learn"), true), "the last redo shows its layout, {posted}");
        assert_eq!(held(&run), with);
    }
    let (file, folder) = (run.file(), run.folder.clone());
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("in-use"), file, true));
}

#[test]
fn selection_survives_later_settings_and_replay() {
    for redo in [false, true] {
        let (run, _) = scripted("c2-direction");
        run.apply(&mixed("comfortable"), None).unwrap();
        run.press(UNDO);
        if redo {
            run.state();
            run.press(REDO);
        }
        run.apply(&density("compact"), None).unwrap();
        let id = if redo { "learn" } else { "solve" };
        run.enter("one");
        for _ in 0..2 {
            assert_eq!(field(&run.state(), "applied/layout"), string(id));
        }
        run.confirm(&field(&run.state(), "applied"));
        run.enter("one");
        assert_eq!(field(&run.state(), "applied"), Value::Null);
    }
}

#[test]
fn cancelled_change_at_undo_source_is_pending() {
    let (run, _) = scripted("c2-cancel");
    run.apply(&studio(), Some(WriteStep::PublishOverlay)).unwrap_err();
    run.press(UNDO);
    assert_eq!(run.file(), None);
    run.state();
    run.enter("two");
    run.apply(&studio(), None).unwrap();
    run.enter("one");
    assert_eq!(field(&run.state(), "pending/step"), string("undo"));
    run.prepared(&density("compact"));
    run.apply(RETRY, None).unwrap();
    assert!(!run.f8());
}

#[test]
fn eligibility_and_installed_keys_are_both_current() {
    let (run, _) = scripted("c2-rows");
    run.register("see", "F7");
    run.apply(&f8_op(r#""bind", "target": "tool.mine.see""#), None).unwrap();
    run.enter("two");
    run.enter("one");
    assert_eq!(run.recorded(), string("incomplete"));
    run.lay();
    run.register("see", "F7");
    assert_eq!(run.recorded(), string("in-use"));
    run.refused(RETRY, "no change waits");
    run.register("other", "F8");
    assert_eq!(run.recorded(), string("incomplete"));
    run.lay();
    assert_eq!(run.recorded(), string("incomplete"));
}

#[test]
fn same_name_separate_confirmations() {
    let (run, _) = scripted("c2-same");
    run.apply(&use_layout("learn"), None).unwrap();
    run.enter("two");
    run.apply(&use_layout("learn"), None).unwrap();
    assert_ne!(run.journal("one"), run.journal("two"));
    run.enter("one");
    run.confirm(&field(&run.state(), "applied"));
    run.enter("two");
    for _ in 0..2 {
        assert_eq!(field(&run.state(), "applied/layout"), string("learn"));
    }
    run.confirm(&field(&run.state(), "applied"));
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

#[test]
fn retry_rechecks_the_file_after_preview() {
    let (run, _) = scripted("c2-retry-stale");
    run.apply(&density("compact"), Some(WriteStep::PublishOverlay)).unwrap_err();
    let id = run.prepared(RETRY);
    let mut b = c600_overlay::Store::open(&run.user(), false);
    b.commit(b.prepare(Overlay::parse(FULL.as_bytes()).unwrap()).unwrap()).unwrap();
    let after = run.file();
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert_eq!(field(&run.answer(), "code"), string("stale"));
    assert_eq!(run.file(), after);
    assert_eq!(run.recorded(), string("other"));
}

#[test]
fn selection_over_duplicates_keeps_the_original_bytes() {
    let (run, _) = scripted("c2-twice-layout");
    let twice =
        F8.replace(r#""keymap": ["#, r#""keymap": [{"key":"F8","context":"global","command":"display.frame.toggle"},"#);
    std::fs::create_dir_all(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), &twice).unwrap();
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    let applied = run.apply(&use_layout("learn"), None).unwrap();
    assert_eq!(left(&applied), [("keymap[1]".to_owned(), "duplicate".to_owned())]);
    run.confirm(&applied);
    for (from, id) in [("learn", "solve"), ("solve", "learn")] {
        let request = use_layout(id).replace(r#""layout": "solve""#, &format!(r#""layout": "{from}""#));
        let applied = run.apply(&request, None).unwrap();
        assert_eq!(field(&applied, "layout"), string(id));
        run.confirm(&applied);
    }
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
    assert_eq!(run.file(), Some(twice.into_bytes()));
}

#[test]
fn inverse_exempts_only_the_restored_entry() {
    let (run, _) = scripted("c2-inactive");
    let dormant = F8.replace("F8", "F7").replace("display.frame.toggle", "tool.gone.see");
    run.apply(&dormant, None).unwrap();
    run.apply(&script(r#"{"op":"key_defaults","version":1}"#), None).unwrap();
    run.press(UNDO);
    let state = run.state();
    assert_eq!(left(&field(&state, "applied")), [("keymap[0]".to_owned(), "unknown-row".to_owned())]);
    assert_eq!(field(&state, "no_effect"), Value::Array(vec![]));
    for _ in 0..2 {
        run.refused(RETRY, "no change waits");
    }
}

#[test]
fn delayed_learn_cannot_confirm_a_redo() {
    let (run, _) = scripted("c2-token");
    let first = run.apply(&mixed("comfortable"), None).unwrap();
    run.press(UNDO);
    run.state();
    run.press(REDO);
    let latest = field(&run.state(), "applied");
    assert_ne!(first.get("token"), latest.get("token"));
    run.confirm(&first);
    run.enter("one");
    let current = field(&run.state(), "applied");
    assert_eq!(field(&current, "layout"), string("learn"));
    run.confirm(&latest);
    assert_eq!(field(&run.state(), "applied"), current);
    run.confirm(&current);
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

#[test]
fn identical_mixed_endpoints_ignore_old_notes() {
    let (run, _) = scripted("c2-image");
    let request =
        script(r#"{"op":"use_layout","id":"learn","version":1},{"op":"density","preset":"compact","version":1}"#);
    let user = run.user();
    let folder = run.folder.clone();
    run.apply(&request, Some(WriteStep::PublishOverlay)).unwrap_err();
    let expected = field(&run.state(), "pending");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
    // Orphaned notes from the old writer cannot influence this answer.
    std::fs::create_dir_all(user.join("notes")).unwrap();
    std::fs::write(user.join("notes").join(format!("{}.json", "a".repeat(64))), b"{").unwrap();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!(field(&run.state(), "pending"), expected);
    assert_eq!(run.file(), None);
    let shown = run.apply(RETRY, None).unwrap();
    assert_eq!(field(&shown, "layout"), string("learn"));
    let destination = run.file().unwrap();
    drop(run);
    std::fs::remove_file(user.join(FILE)).unwrap();
    let run = Run::again(&folder, 0);
    run.enter("one");
    let state = run.state();
    assert_eq!(field(&state, "pending"), expected);
    assert_eq!(field(&state, "applied"), Value::Null);
    assert_eq!(run.file(), None);
    std::fs::write(user.join(FILE), &destination).unwrap();
    let selected = field(&run.state(), "applied");
    assert_eq!(field(&selected, "layout"), string("learn"));
    run.confirm(&selected);
    assert_eq!(run.file(), Some(destination));
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

#[test]
fn late_writer_after_journal_refuses_settings_publication() {
    for request in [studio(), mixed("comfortable")] {
        let (run, _) = scripted("c2-race");
        let id = run.prepared(&request);
        let before = run.journal("one");
        let mut b = c600_overlay::Store::open(&run.user(), false);
        // SAFETY: the host belongs to this fixture. B touches only the file.
        let failure = commit_with_hook(unsafe { &mut *run.host }, id, &mut |at| {
            if at == WriteStep::LockFolder {
                b.commit(b.prepare(Overlay::parse(FULL.as_bytes()).unwrap()).unwrap()).unwrap();
            }
            Ok(())
        });
        assert!(failure.is_err());
        assert_eq!(field(&run.answer(), "code"), string("stale"));
        assert_ne!(run.journal("one"), before);
        assert!(!run.f8());
        assert_eq!(Overlay::parse(&run.file().unwrap()).unwrap(), *b.overlay());
    }
}

#[test]
fn copied_journal_does_not_inherit_the_window_confirmation() {
    let (run, _) = scripted("c2-copy");
    let shown = run.apply(&use_layout("learn"), None).unwrap();
    run.confirm(&shown);
    run.enter("another");
    let copy = run.folder.join("copy");
    std::fs::create_dir(&copy).unwrap();
    for name in [JOURNAL, "lock", "layout.shown"] {
        std::fs::copy(run.folder.join("one").join(name), copy.join(name)).unwrap();
    }
    let objects = copy.join("objects");
    std::fs::create_dir(&objects).unwrap();
    for object in std::fs::read_dir(run.folder.join("one").join("objects")).unwrap() {
        let object = object.unwrap();
        std::fs::copy(object.path(), objects.join(object.file_name())).unwrap();
    }
    run.enter("copy");
    let current = field(&run.state(), "applied");
    assert_eq!(field(&current, "layout"), string("learn"));
    run.confirm(&shown);
    assert_eq!(field(&run.state(), "applied"), current);
    run.confirm(&current);
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

// Orders from the C2 read, exercised through the same host as the window.

/// A window writes a whole file, so it says which one it changed. What another window wrote in between is not lost: the
/// change is refused in plain words, and made over the file as it is now both stand.
#[test]
fn a_change_made_over_an_earlier_file_loses_nothing() {
    let run = Run::create("c5-01", &checkout().join("assets"));
    run.open(0);
    run.lay();
    let over = |base: &Value, to: &Overlay| json::object([("base", base.clone()), ("to", to.json())]).canonical();
    let keep = |mut file: Overlay| {
        file.theme.density = Some("comfortable".into());
        file
    };
    let theirs = Overlay::parse(F8.as_bytes()).unwrap();
    for (when, write) in [("the first file", Overlay::default()), ("a later file", keep(Overlay::default()))] {
        let had = run.state();
        let (base, mut mine) = (field(&had, "base"), write);
        mine.theme.density = Some("compact".into());
        assert_eq!(base.as_str().map(str::to_owned), run.file().map(|bytes| sha256_hex(&bytes)), "{when}");
        external(&run, theirs.clone());
        let left = run.file();
        let (code, _) = run.preview(&over(&base, &mine));
        assert_eq!(code, M6H_E_HOST, "{when}: the other window's key is lost");
        assert!(run.error().contains("another window changed your customisations"), "{}", run.error());
        assert_eq!(run.file(), left, "{when}");
        // Over the file as it is now, both stand.
        let now = run.state();
        let base = field(&now, "base");
        let id = run.prepared(&over(&base, &keep(theirs.clone())));
        run.ok(run.commit(id));
        assert_eq!(Overlay::parse(&run.file().unwrap()).unwrap(), keep(theirs.clone()), "{when}");
    }
    let (code, _) = run.preview(r#"{"base": null, "to": {"format": "magic600-overlay", "version": 1}, "more": 1}"#);
    assert_eq!(code, M6H_E_INVALID_ARGUMENT);
}

fn external(run: &Run, file: Overlay) {
    let mut store = Store::open(&run.user(), false);
    store.commit(store.prepare(file).unwrap()).unwrap();
}

/// A change of the layout `from` to `to` with a density beside it, so that it is a step of the layout history: a choice
/// of a layout alone is none (ADR-D01.14).
fn moved(from: &str, to: &str, preset: &str) -> String {
    let (id, layout) = (format!(r#""id":"{to}""#), format!(r#""layout": "{from}""#));
    mixed(preset).replace(r#""id":"learn""#, &id).replace(r#""layout": "solve""#, &layout)
}

fn mixed(preset: &str) -> String {
    script(&format!(
        r#"{{"op":"use_layout","id":"learn","version":1}},{{"op":"density","preset":"{preset}","version":1}}"#
    ))
}

#[test]
fn agc01_another_window_finishes_a_theme_or_mixed_change() {
    for (name, request, selection) in
        [("agc01-theme", density("compact"), false), ("agc01-mixed", mixed("compact"), true)]
    {
        let (run, _) = scripted(name);
        let before = field(&run.state(), "digest");
        run.apply(&request, Some(WriteStep::PublishOverlay)).unwrap_err();
        assert_eq!(run.recorded(), string("pending"));
        let mut target = Overlay::default();
        target.theme.density = Some("compact".into());
        external(&run, target);
        let state = run.state();
        assert_eq!(field(&state, "applied/look/density"), string("compact"));
        assert_ne!(field(&state, "digest"), before);
        assert_eq!(field(&state, "digest"), field(&state, "applied/digest"));
        if selection {
            assert_eq!(field(&state, "recorded"), string("unconfirmed"));
            assert_eq!(field(&state, "applied/layout"), string("learn"));
            run.confirm(&field(&state, "applied"));
        }
        assert_eq!(run.recorded(), string("in-use"));
        assert_eq!(field(&run.state(), "applied"), Value::Null);
        assert_eq!(run.preview(RETRY).0, M6H_E_HOST);
    }
}

#[test]
fn agc01_removed_layout_is_never_handed_over() {
    let (run, _) = scripted("agc01-mine");
    run.apply(FULL, None).unwrap();
    run.apply(&use_layout("mine"), None).unwrap();
    run.enter("one");
    external(&run, Overlay::default());
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("incomplete"));
    assert_eq!(field(&state, "applied").get("layout"), None);
    assert_eq!(left(&field(&state, "applied")), [("layout".to_owned(), "unknown-layout".to_owned())]);
}

#[test]
fn agc02_a_choice_of_a_layout_is_no_step_over_pending_settings() {
    let (run, _) = scripted("agc02-ready");
    run.apply(&density("compact"), Some(WriteStep::PublishOverlay)).unwrap_err();
    assert_eq!(run.recorded(), string("pending"));
    run.confirm(&run.apply(&use_layout("learn"), None).unwrap());
    assert_eq!(run.recorded(), string("pending"));
    let before = run.journal("one").len();
    run.press(UNDO);
    assert!(run.journal("one").len() > before);
    let state = run.state();
    assert_eq!((field(&state, "recorded"), run.file()), (string("in-use"), None));
    assert_eq!(field(&state, "applied").get("layout"), None, "the layout that the solver chose stays");
}

#[test]
fn agc03_mixed_choice_survives_later_settings_and_reopen() {
    let (run, _) = scripted("agc03-mixed");
    let applied = run.apply(&mixed("comfortable"), None).unwrap();
    assert_eq!(field(&applied, "layout"), string("learn"));
    run.apply(&density("compact"), None).unwrap();
    run.enter("one");
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("unconfirmed"));
    assert_eq!(field(&state, "applied/layout"), string("learn"));
    run.confirm(&field(&state, "applied"));
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

#[test]
fn agc04_locked_damage_lays_defaults_and_keeps_the_bytes() {
    let run = Run::create("agc04-lay", &checkout().join("assets"));
    std::fs::create_dir_all(run.user()).unwrap();
    let damaged = br#"{"format":"magic600-overlay""#;
    std::fs::write(run.user().join(FILE), damaged).unwrap();
    let lock = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(run.user().join(LOCK)).unwrap();
    lock.lock().unwrap();
    let opened = run.open(0);
    drop(lock);
    assert_eq!(field(&run.lay(), "look"), json::object([]));
    assert_eq!(field(&opened, "file"), string("unreadable"));
    assert_eq!(field(&run.state(), "file"), string("unreadable"));
    assert_eq!(run.file().unwrap(), damaged);
    std::fs::remove_file(run.user().join(FILE)).unwrap();
    assert_eq!(field(&run.state(), "file"), string("none"), "the damaged file is gone");
}

#[test]
fn agc04_damage_between_open_and_lay_has_no_applied_fallback_yet() {
    let run = Run::create("agc04-after-open", &checkout().join("assets"));
    external(&run, Overlay::parse(FULL.as_bytes()).unwrap());
    run.open(0);
    let path = run.user().join(FILE);
    std::fs::write(&path, b"{").unwrap();
    assert_eq!(field(&run.lay(), "look"), json::object([]));
    std::fs::write(&path, F8).unwrap();
    run.enter("one");
    let current = run.state();
    assert!(run.f8());
    std::fs::write(&path, b"{").unwrap();
    assert_eq!(field(&run.lay(), "digest"), field(&current, "digest"));
    assert!(run.f8());
    assert_eq!(run.file().unwrap(), b"{");
}

#[test]
fn agc05_layout_only_does_not_publish_or_lock_the_file() {
    let (run, _) = scripted("agc05-late");
    let id = run.prepared(&use_layout("learn"));
    let mut b = Store::open(&run.user(), false);
    let mut writes = Vec::new();
    // SAFETY: the fixture owns the host. The second store only touches the file.
    commit_with_hook(unsafe { &mut *run.host }, id, &mut |at| {
        writes.push(at);
        if at == WriteStep::LockFolder {
            b.commit(b.prepare(Overlay::parse(FULL.as_bytes()).unwrap()).unwrap()).unwrap();
        }
        Ok(())
    })
    .unwrap();
    assert!(writes.is_empty());
    assert_eq!(field(&run.answer(), "layout"), string("learn"));
    assert_eq!(run.recorded(), string("in-use"));
    assert_eq!(run.file(), None);
}

#[test]
fn agc05_layout_only_checks_existence_before_journalling() {
    let (run, _) = scripted("agc05-base");
    run.apply(FULL, None).unwrap();
    let id = run.prepared(&use_layout("mine"));
    let before = run.journal("one");
    external(&run, Overlay::default());
    assert_eq!(run.commit(id), M6H_E_HOST);
    assert_eq!(field(&run.answer(), "recorded"), string("no"));
    assert_eq!(run.journal("one"), before);
    let state = run.state();
    assert_eq!(field(&state, "recorded"), Value::Null);
    assert_eq!(field(&state, "applied").get("layout"), None);

    let id = run.prepared(&use_layout("learn"));
    external(&run, Overlay::parse(FULL.as_bytes()).unwrap());
    let file = run.file();
    run.ok(run.commit(id));
    assert_eq!(field(&run.answer(), "layout"), string("learn"));
    assert_eq!(field(&run.answer(), "look/density"), string("compact"));
    assert_eq!(run.file(), file);
}

#[test]
fn agc06_bare_id_cannot_confirm_a_redo() {
    let (run, _) = scripted("agc06-bare");
    let first = run.apply(&mixed("comfortable"), None).unwrap();
    run.confirm(&first);
    run.press(UNDO);
    run.state();
    run.press(REDO);
    assert_eq!(field(&run.state(), "applied/layout"), string("learn"));
    for bad in ["learn", r#"{"layout":"learn"}"#, r#"{"layout":"learn","token":"t","extra":1}"#] {
        // SAFETY: a live host and readable bytes.
        assert_ne!(unsafe { m6h_overlay_shown(run.host, bad.as_ptr(), bad.len()) }, M6H_OK);
        assert!(run.error().contains("token"));
    }
    run.confirm(&first);
    run.enter("one");
    let current = field(&run.state(), "applied");
    assert_eq!(field(&current, "layout"), string("learn"));
    run.confirm(&current);
    run.enter("one");
    assert_eq!(field(&run.state(), "applied"), Value::Null);
}

#[test]
fn agc07_unreachable_redo_does_not_block_a_layout() {
    let (run, _) = scripted("agc07-other");
    run.apply(&density("compact"), None).unwrap();
    run.press(UNDO);
    assert_eq!(run.recorded(), string("in-use"));
    external(&run, Overlay::parse(FULL.as_bytes()).unwrap());
    assert_eq!(run.recorded(), string("other"));
    assert_eq!(run.preview(RETRY).0, M6H_E_HOST);
    assert_eq!(field(&run.apply(&use_layout("learn"), None).unwrap(), "layout"), string("learn"));
    assert_eq!(run.recorded(), string("other"));
}

#[test]
fn agc08_external_undo_destination_is_already_in_force() {
    let (run, _) = scripted("agc08-settle");
    let original = field(&run.state(), "digest");
    run.apply(&density("compact"), None).unwrap();
    external(&run, Overlay::default());
    let before = run.file();
    run.press(UNDO);
    let state = run.state();
    assert_eq!(field(&state, "fault"), Value::Null);
    assert_eq!(field(&state, "recorded"), string("in-use"));
    assert_eq!(field(&state, "digest"), original);
    assert_eq!(field(&state, "applied/look"), json::object([]));
    assert_eq!(run.file(), before);
}

#[test]
fn agc09_no_customisation_has_no_status() {
    let run = Run::create("agc09-safe", &checkout().join("assets"));
    run.open(1);
    run.lay();
    run.enter("one");
    assert_eq!(run.recorded(), Value::Null);
    assert_eq!(field(&run.state(), "file"), string("safe-mode"));

    let run = Run::create("agc09-prelay", &checkout().join("assets"));
    run.open(0);
    run.enter("one");
    assert_eq!(run.recorded(), Value::Null);
    std::fs::create_dir_all(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), b"{").unwrap();
    let state = run.state();
    assert_eq!(field(&state, "file"), string("unreadable"));
    assert_eq!(field(&state, "recorded"), Value::Null);
}

#[test]
fn agc09_unreadable_confirmation_preserves_pending_settings() {
    let (run, _) = scripted("agc09-receipt");
    run.apply(&use_layout("learn"), None).unwrap();
    std::fs::create_dir(run.folder.join("one/layout.shown")).unwrap();
    assert_eq!(run.recorded(), string("unconfirmed"));
    run.apply(&density("compact"), Some(WriteStep::PublishOverlay)).unwrap_err();
    run.enter("one");
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("pending"));
    assert_eq!(field(&state, "applied/layout"), string("learn"));
}

#[cfg(windows)]
#[test]
fn agc10_read_only_overlay_and_journal() {
    let (run, _) = scripted("ro-overlay");
    run.apply(&density("compact"), None).unwrap();
    let path = run.user().join(FILE);
    let original = std::fs::metadata(&path).unwrap().permissions();
    let mut perms = original.clone();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms).unwrap();

    // Writing over read-only overlay.json fails cleanly at PublishOverlay -> pending, file intact.
    let res = run.apply(&density("comfortable"), None);
    assert!(res.is_err());
    assert_eq!(field(&run.answer(), "code"), string("not-written"));
    assert_eq!(field(&run.state(), "recorded"), string("pending"));

    std::fs::set_permissions(&path, original).unwrap();

    // Read-only journal file: script preview succeeds, commit returns unknown fate, overlay.json untouched.
    let (run2, _) = scripted("ro-journal-v2");
    let jpath = run2.folder.join("one").join(JOURNAL);
    let original = std::fs::metadata(&jpath).unwrap().permissions();
    let mut jperms = original.clone();
    jperms.set_readonly(true);
    std::fs::set_permissions(&jpath, jperms).unwrap();

    let id = run2.prepared(&density("compact"));
    let committed = run2.commit_failing(id, None);
    let code = field(&run2.answer(), "code");
    let rec = field(&run2.state(), "recorded");
    let exists = run2.user().join(FILE).exists();

    std::fs::set_permissions(&jpath, original).unwrap();

    assert!(committed.is_err());
    assert_eq!(code, string("unknown"));
    assert_eq!(rec, string("unknown"));
    assert!(!exists);
}

// The journal, current file (even its previous link) and absence of a receipt
// coincide before a retry and after another window undoes that retry.
#[test]
fn agc03_external_file_undo_erases_the_only_evidence_of_publication() {
    let (run, _) = scripted("agc03-external-undo");
    run.apply(F8, None).unwrap();
    run.apply(&mixed("comfortable"), Some(WriteStep::PublishOverlay)).unwrap_err();
    let before = (run.journal("one"), run.file());
    assert_eq!(run.recorded(), string("pending"));
    let answer = run.apply(RETRY, None).unwrap();
    assert_eq!(field(&answer, "layout"), string("learn"));
    let mut b = Store::open(&run.user(), false);
    b.commit(b.undo().unwrap()).unwrap();
    assert_eq!((run.journal("one"), run.file()), before);
    assert!(!run.folder.join("one/layout.shown").exists());
    run.enter("one");
    let state = run.state();
    assert_eq!(field(&state, "recorded"), string("pending"));
    assert_eq!(field(&state, "applied").get("layout"), None);
}

// Orders from the second C2 read.

/// Nothing steps the customisations while they are not in use: in safe mode, before the first lay and with a file that
/// cannot be read. A layout alone is refused as the settings are, and the journal, the file and the state stay.
#[test]
fn no_step_is_made_while_the_customisations_are_not_in_use() {
    let layouts = [mixed("compact"), moved("learn", "solve", "comfortable")];
    let kinds = [("settings", [density("compact"), density("comfortable")]), ("layout", layouts)];
    let [settings, layout] = kinds.map(|(kind, requests)| {
        // One change to take back, and one to make again.
        let (run, _) = scripted(&format!("c2-out-{kind}"));
        for request in &requests {
            run.apply(request, None).unwrap();
        }
        run.press(UNDO);
        run.state();
        let folder = run.folder.clone();
        drop(run);
        ["safe-mode", "not-laid", "unreadable"].map(|case| {
            let mut run = Run::create(&format!("c2-out-{kind}-{case}"), &checkout().join("assets"));
            run.folder = folder.clone();
            run.open(u32::from(case == "safe-mode"));
            if case != "not-laid" {
                run.lay();
            }
            run.enter("one");
            let mut early = None;
            if case == "unreadable" {
                early = Some(run.prepared(&requests[1]));
                std::fs::create_dir_all(run.user()).unwrap();
                std::fs::write(run.user().join(FILE), b"{").unwrap();
            }
            let (state, file, journal) = (run.state(), run.file(), run.journal("one"));
            let kept = |what: &str| {
                let now = run.journal("one");
                assert_eq!(now.len(), journal.len(), "{kind} {case} {what}");
                assert!(now == journal, "{kind} {case} {what}");
                assert_eq!((run.state(), run.file()), (state.clone(), file.clone()), "{kind} {case} {what}");
            };
            let mut told = Vec::new();
            if let Some(id) = early {
                assert_eq!(run.commit(id), M6H_E_HOST);
                told.push(run.error());
                kept("commit");
            }
            assert_eq!(run.preview(&requests[1]).0, M6H_E_HOST);
            told.push(run.error());
            kept("preview");
            for row in [UNDO, REDO] {
                let press = run.pressed(row);
                kept(row);
                told.push(format!("{press} {}", field(&run.palette_entry(row), "unavailable").canonical()));
            }
            told
        })
    });
    assert_eq!(layout, settings);
}

/// Another window's write made an undo stale. The fault is told once, whatever call comes before the state: a lay, or a
/// confirmation that is refused.
#[test]
fn no_call_before_the_state_loses_a_fault() {
    let lay = |run: &Run| assert_eq!(field(&run.lay(), "look/scale"), string("1.25"), "the lay is what the file says");
    let refused = |run: &Run| {
        // SAFETY: a live host and readable bytes.
        assert_ne!(unsafe { m6h_overlay_shown(run.host, "learn".as_ptr(), 5) }, M6H_OK);
    };
    let calls: [(&str, &dyn Fn(&Run)); 2] = [("lay", &lay), ("shown", &refused)];
    for (name, call) in calls {
        let (run, _) = scripted(&format!("c2-fault-{name}"));
        run.apply(&density("compact"), None).unwrap();
        external(&run, Overlay::parse(FULL.as_bytes()).unwrap());
        let file = run.file();
        run.press(UNDO);
        call(&run);
        let state = run.state();
        let fault = field(&state, "fault");
        assert!(fault.as_str().is_some_and(|fault| fault.contains("changed")), "{name}: {}", fault.canonical());
        assert_eq!((field(&state, "recorded"), run.file()), (string("other"), file), "{name}");
        assert_eq!(field(&run.state(), "fault"), Value::Null, "{name}: once");
    }
}

// Orders drive the host's CommandLayer, journal, Store and window acknowledgements.
// Each row states the expected answer directly, independent of the host's digest tests.
mod orders {
    use super::*;
    use std::time::Instant;
    use Op::*;

    #[derive(Debug, Copy, Clone)]
    enum Op {
        Settings,
        Layout,
        Both,
        BackToSolve,
        Undo,
        Redo,
        Reopen,
        Same,
        Start,
        Other,
        Remove,
        Crash,
        CrashOther,
        CrashBoth,
        Retry,
        Damage,
        Held,
        Repair,
        Old,
        Foreign,
        Right,
        Mine,
        Preview,
        CommitStale,
        ScriptPreview,
        #[cfg(windows)]
        ReadOnly,
    }

    /// The step, then what the state and the window have after it: `recorded`, the layout handed over, `file`, and the
    /// settings that are laid, by their name in [`settings`].
    type Row = (Op, &'static str, &'static str, &'static str, &'static str);
    const HISTORY: &[Row] = &[
        (Settings, "in-use", "", "used", "compact"),
        (Both, "in-use", "learn", "used", "comfortable"),
        (Right, "in-use", "", "used", "comfortable"),
        (BackToSolve, "in-use", "solve", "used", "compact"),
        (Undo, "in-use", "learn", "used", "comfortable"),
        (Undo, "in-use", "solve", "used", "compact"),
        (Undo, "in-use", "", "used", ""),
        (Redo, "in-use", "", "used", "compact"),
        (Redo, "in-use", "learn", "used", "comfortable"),
        (Redo, "in-use", "solve", "used", "compact"),
        (Reopen, "unconfirmed", "solve", "used", "compact"),
        (Old, "unconfirmed", "solve", "used", "compact"),
        (Foreign, "unconfirmed", "solve", "used", "compact"),
        (Right, "in-use", "", "used", "compact"),
        (Reopen, "in-use", "", "used", "compact"),
        // A choice of a layout alone is no step (ADR-D01.14), so the undo takes back the one before it.
        (Layout, "in-use", "learn", "used", "compact"),
        (Undo, "in-use", "learn", "used", "comfortable"),
        (Redo, "in-use", "solve", "used", "compact"),
    ];
    const WRITERS: &[Row] = &[
        (Crash, "pending", "", "none", ""),
        (Reopen, "pending", "", "none", ""),
        (Layout, "pending", "learn", "none", ""),
        (Undo, "in-use", "", "none", ""),
        (Redo, "in-use", "", "used", "compact"),
        (Same, "in-use", "", "used", "compact"),
        (Start, "pending", "", "used", ""),
        (Other, "other", "", "used", "full"),
        (Mine, "other", "mine", "used", "full"),
        (Remove, "pending", "", "used", ""),
        (Reopen, "pending", "", "used", ""),
    ];
    const DAMAGED: &[Row] = &[
        (Preview, "", "", "none", ""),
        (Other, "", "", "used", "full"),
        (CommitStale, "", "", "used", "full"),
        (ScriptPreview, "", "", "used", "full"),
        (Start, "", "", "used", ""),
        (CommitStale, "", "", "used", ""),
        (Other, "", "", "used", "full"),
        (Mine, "in-use", "mine", "used", "full"),
        (Damage, "unknown", "", "unreadable", "full"),
        (Held, "unknown", "", "unreadable", "full"),
        (Repair, "in-use", "", "used", "full"),
        (Reopen, "unconfirmed", "mine", "used", "full"),
        (Remove, "incomplete", "", "used", ""),
        (Reopen, "incomplete", "", "used", ""),
    ];
    const CHOICE: &[Row] = &[
        (Both, "in-use", "learn", "used", "comfortable"),
        (Settings, "in-use", "", "used", "compact"),
        (Reopen, "unconfirmed", "learn", "used", "compact"),
        (Right, "in-use", "", "used", "compact"),
        (Reopen, "in-use", "", "used", "compact"),
        #[cfg(windows)]
        (ReadOnly, "pending", "", "used", "compact"),
        #[cfg(windows)]
        (Reopen, "pending", "", "used", "compact"),
    ];
    // Neither change reached the file, so the undo of the second one says nothing of the first one's layout.
    const UNPUBLISHED: &[Row] = &[
        (CrashBoth, "pending", "", "none", ""),
        (Crash, "pending", "", "none", ""),
        (Undo, "in-use", "", "none", ""),
        (Reopen, "in-use", "", "none", ""),
        (Undo, "in-use", "solve", "none", ""),
        (Redo, "in-use", "learn", "used", "compact"),
        (Right, "in-use", "", "used", "compact"),
        (Redo, "in-use", "", "used", "compact"),
        (Reopen, "in-use", "", "used", "compact"),
    ];
    // One publication after the other fails; the retry of the last one puts the first one's settings in the file.
    const FAILING: &[Row] = &[
        (CrashBoth, "pending", "", "none", ""),
        (CrashOther, "pending", "", "none", ""),
        (Crash, "pending", "", "none", ""),
        (Reopen, "pending", "", "none", ""),
        (Undo, "in-use", "", "none", ""),
        (Undo, "in-use", "", "none", ""),
        (Reopen, "in-use", "", "none", ""),
        (Crash, "pending", "", "none", ""),
        (Retry, "in-use", "learn", "used", "compact"),
        (CrashOther, "pending", "", "used", "compact"),
        (Reopen, "pending", "learn", "used", "compact"),
        (Retry, "in-use", "learn", "used", "comfortable"),
        (Reopen, "unconfirmed", "learn", "used", "comfortable"),
        (Right, "in-use", "", "used", "comfortable"),
    ];
    // A redo may start from either end of its change, so it is no evidence of the unconfirmed choice before it.
    const REDONE: &[Row] = &[
        (Both, "in-use", "learn", "used", "comfortable"),
        (Settings, "in-use", "", "used", "compact"),
        (Undo, "in-use", "", "used", "comfortable"),
        (Undo, "in-use", "solve", "used", ""),
        (Redo, "in-use", "learn", "used", "comfortable"),
        (Redo, "in-use", "", "used", "compact"),
        (Reopen, "in-use", "", "used", "compact"),
        (Undo, "in-use", "learn", "used", "comfortable"),
    ];
    // The undo of settings alone leaves a file that does not say whether the undo before it took hold, so a new opening
    // owes no layout. Its redo puts back the file that says so.
    const UNDONE: &[Row] = &[
        (Settings, "in-use", "", "used", "compact"),
        (Both, "in-use", "learn", "used", "comfortable"),
        (Undo, "in-use", "solve", "used", "compact"),
        (Undo, "in-use", "", "used", ""),
        (Reopen, "in-use", "", "used", ""),
        (Redo, "in-use", "solve", "used", "compact"),
        (Reopen, "unconfirmed", "solve", "used", "compact"),
        (Right, "in-use", "", "used", "compact"),
    ];
    const ORDERS: [(&str, &[Row]); 8] = [
        ("history", HISTORY),
        ("writers", WRITERS),
        ("file", DAMAGED),
        ("choice", CHOICE),
        ("unpublished", UNPUBLISHED),
        ("failing", FAILING),
        ("redone", REDONE),
        ("undone", UNDONE),
    ];

    fn themed(preset: &str) -> Overlay {
        let mut file = Overlay::default();
        file.theme.density = Some(preset.into());
        file
    }

    /// The settings of the rows by their names: the file's, and the digest and the look that a program without a
    /// session has over that file.
    fn settings() -> BTreeMap<&'static str, [Value; 3]> {
        let run = Run::create("agc10-settings", &checkout().join("assets"));
        run.open(0);
        let files = [
            ("", Overlay::default()),
            ("compact", themed("compact")),
            ("comfortable", themed("comfortable")),
            ("full", Overlay::parse(FULL.as_bytes()).unwrap()),
        ];
        let said = |(name, file): (_, Overlay)| {
            external(&run, file.clone());
            let laid = run.lay();
            (name, [file.json(), field(&laid, "digest"), field(&laid, "look")])
        };
        let settings = BTreeMap::from(files.map(said));
        for (name, density) in [("", None), ("compact", Some("compact")), ("comfortable", Some("comfortable"))] {
            assert_eq!(settings[name][2].get("density").and_then(Value::as_str), density);
        }
        let digests: std::collections::BTreeSet<String> = settings.values().map(|[_, d, _]| d.canonical()).collect();
        assert_eq!(digests.len(), settings.len());
        settings
    }

    fn exercise(name: &str, rows: &[Row], settings: &BTreeMap<&'static str, [Value; 3]>, cut: Option<(usize, &str)>) {
        let (mut run, _) = scripted(name);
        let mut delivered = Value::Null;
        let mut old = Value::Null;
        let mut saved = None;
        let mut preview = 0;
        // The look that the window has: it takes over the one of each answer.
        let mut look = settings[""][2].clone();
        for (index, &(op, status, layout, file, held)) in rows.iter().enumerate() {
            let at = format!("{name} {index} {op:?}");
            let mut reply = None;
            let mut state = None;
            let before = run.journal("one").len();
            let crash = |request: &str| {
                let bytes = run.file();
                run.apply(request, Some(WriteStep::PublishOverlay)).unwrap_err();
                assert_eq!(run.file(), bytes);
            };
            match op {
                Settings => reply = Some(run.apply(&density("compact"), None).unwrap()),
                Layout => reply = Some(run.apply(&use_layout("learn"), None).unwrap()),
                Mine => reply = Some(run.apply(&use_layout("mine"), None).unwrap()),
                Both => reply = Some(run.apply(&mixed("comfortable"), None).unwrap()),
                Retry => reply = Some(run.apply(RETRY, None).unwrap()),
                BackToSolve => reply = Some(run.apply(&moved("learn", "solve", "compact"), None).unwrap()),
                #[cfg(windows)]
                ReadOnly => {
                    let path = run.user().join(FILE);
                    let original = std::fs::metadata(&path).unwrap().permissions();
                    let mut ro = original.clone();
                    ro.set_readonly(true);
                    std::fs::set_permissions(&path, ro).unwrap();
                    let bytes = run.file();
                    let result = run.apply(&density("comfortable"), None);
                    std::fs::set_permissions(&path, original).unwrap();
                    assert!(result.is_err());
                    assert_eq!(run.file(), bytes);
                }
                Crash => crash(&density("compact")),
                CrashOther => crash(&density("comfortable")),
                CrashBoth => crash(&mixed("compact")),
                Undo => run.press(UNDO),
                Redo => run.press(REDO),
                Held => {
                    for chord in [UNDO, REDO] {
                        assert_ne!(run.pressed(chord), M6H_PRESS_COMMITTED, "{at}");
                    }
                    assert_eq!(run.journal("one").len(), before, "{at}");
                }
                Reopen => {
                    let folder = run.folder.clone();
                    drop(run);
                    run = Run::again(&folder, 0);
                    look = field(&run.answer(), "look");
                    run.enter("one");
                }
                Same => external(&run, themed("compact")),
                Start | Remove => external(&run, Overlay::default()),
                Other => external(&run, Overlay::parse(FULL.as_bytes()).unwrap()),
                Damage => {
                    saved = run.file();
                    std::fs::write(run.user().join(FILE), b"{").unwrap();
                }
                Repair => std::fs::write(run.user().join(FILE), saved.take().unwrap()).unwrap(),
                Old => state = Some(run.confirm(&old)),
                Foreign => state = Some(run.shown(r#"{"layout":"solve","token":"foreign"}"#)),
                Right => state = Some(run.confirm(&delivered)),
                Preview => preview = run.prepared(F8),
                ScriptPreview => preview = run.prepared(&density("comfortable")),
                CommitStale => {
                    assert_eq!(run.told(preview, None), "stale false no");
                    assert_eq!(run.journal("one").len(), before);
                }
            }
            if matches!(
                op,
                Settings | Layout | Both | BackToSolve | Mine | Undo | Redo | Crash | CrashOther | CrashBoth
            ) {
                assert!(run.journal("one").len() > before, "{at}");
            }
            let bytes = run.file();
            let state = state.unwrap_or_else(|| run.state());
            if !matches!(op, Undo | Redo) {
                assert_eq!(run.file(), bytes, "{at} wrote on observation");
            }
            let applied = field(&state, "applied");
            for answer in reply.iter().chain([&applied]) {
                look = answer.get("look").cloned().unwrap_or(look);
            }
            let [overlay, digest, expected_look] = &settings[held];
            assert_eq!(field(&state, "file"), string(file), "{at}");
            assert_eq!(field(&state, "digest"), *digest, "{at}");
            assert_eq!(look, *expected_look, "{at}");
            let overlay = if file == "unreadable" { &Value::Null } else { overlay };
            assert_eq!(field(&state, "overlay"), *overlay, "{at}");

            let answer = reply.unwrap_or(applied);
            let expected = if status.is_empty() { Value::Null } else { string(status) };
            assert_eq!(field(&state, "recorded"), expected, "{at}");
            assert_eq!(answer.get("layout").and_then(Value::as_str).unwrap_or(""), layout, "{at}");
            if !layout.is_empty() {
                assert!(answer.get("token").is_some());
                if delivered.get("token") != answer.get("token") {
                    old = std::mem::replace(&mut delivered, answer);
                }
            }
            if let Some((_, expected_layout)) = cut.filter(|(after, _)| *after == index) {
                run.enter("one");
                let again = run.state();
                if !expected_layout.is_empty() {
                    assert_eq!(field(&again, "recorded"), string("unconfirmed"));
                    assert_eq!(field(&again, "applied/layout"), string(expected_layout));
                    old = std::mem::replace(&mut delivered, field(&again, "applied"));
                    if !matches!(rows[index + 1].0, Reopen | Right) {
                        run.confirm(&delivered);
                    }
                } else {
                    assert_eq!(field(&again, "recorded"), string("in-use"));
                }
            }
        }
    }

    #[test]
    fn agc10_fast() {
        let (start, settings) = (Instant::now(), settings());
        for (name, rows) in ORDERS {
            exercise(&format!("agc10-{name}"), rows, &settings, None);
        }
        eprintln!("{} orders, maximum depth 18 in {:?}", ORDERS.len(), start.elapsed());
    }

    #[test]
    #[ignore = "full tier: reopen after each prefix of three changes and their undo and redo"]
    fn agc10_prefixes() {
        let (start, settings) = (Instant::now(), settings());
        // Without 6, the undo of the settings alone, after which a new opening owes no layout (`UNDONE`).
        for cut in
            [(0, ""), (1, "learn"), (3, "solve"), (4, "learn"), (5, "solve"), (7, "solve"), (8, "learn"), (9, "solve")]
        {
            exercise("agc10-full", HISTORY, &settings, Some(cut));
        }
        eprintln!("8 orders with an extra reopen in {:?}", start.elapsed());
    }
}

/// K2's package C3b: the solver's own copies of shipped modules, from the list to the confirmed change and back.
mod copies {
    use super::*;
    use c600_overlay::{Archive, Came, Record, Tool, IDENTITY, MODULES};
    use c600_shell_host::programs::m6h_program_text;
    use c600_shell_host::services::{m6h_documents, m6h_edit_document_on, m6h_invoke_on};

    /// A right that `words` has not, beside its own export.
    const PEEK: &str = "export fn peek() -> Int effects [snapshot] { return read_snapshot<Int>(\"probe\"); }\n";
    const PROPOSE: &str =
        "export fn offered(t: Target) -> Text effects [preview] { return receipt_id(propose(word[1], t)); }\n";

    fn word(value: &Value, at: &str) -> String {
        field(value, at).as_str().unwrap_or_else(|| panic!("no word at `{at}` in {}", value.canonical())).to_owned()
    }

    fn list(value: &Value, at: &str) -> Vec<Value> {
        field(value, at).as_array().unwrap().to_vec()
    }

    /// `text` with a power that multiplies from the other side.
    fn turned(text: &str) -> String {
        let next = text.replace("concat(w, power(w, exact_add(n, -1)))", "concat(power(w, exact_add(n, -1)), w)");
        assert_ne!(next, text);
        next
    }

    /// Every file under `folder`, by its path in it; the locks are not among them.
    fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let (mut all, mut next) = (BTreeMap::new(), vec![folder.to_owned()]);
        while let Some(at) = next.pop() {
            for entry in std::fs::read_dir(at).into_iter().flatten().map(Result::unwrap) {
                match entry.path().is_dir() {
                    true => next.push(entry.path()),
                    false if entry.path().extension().is_some_and(|kind| kind == "lock") => {}
                    false => drop(all.insert(entry.path(), std::fs::read(entry.path()).unwrap())),
                }
            }
        }
        all
    }

    fn start(name: &str) -> Run {
        let run = Run::create(name, &checkout().join("assets"));
        run.open(0);
        run.lay();
        run
    }

    /// A start over `folder`, with the overlay not opened yet.
    fn over(name: &str, folder: &Path) -> Run {
        let mut run = Run::create(name, &checkout().join("assets"));
        run.folder = folder.to_owned();
        run
    }

    impl Run {
        /// One call of a frame about the copies. It gives the number of a request that the program does beside the frame.
        fn call(&self, request: &Value) -> Result<Value, String> {
            let request = request.canonical();
            // SAFETY: a live handle and readable bytes.
            match unsafe { m6h_overlay_copies(self.host, request.as_ptr(), request.len()) } {
                M6H_OK => Ok(self.answer()),
                _ => Err(self.error()),
            }
        }

        /// What is finished now: the number of the request with its answer or its refusal, or none.
        fn take(&self) -> Option<(i64, Result<Value, String>)> {
            let taken = self.call(&json::object([("do", string("take"))])).unwrap_or_else(|why| panic!("{why}"));
            let number = field(&taken, "number").as_i64()?;
            let answer = match field(&taken, "refused") {
                Value::Null => Ok(field(&taken, "answer")),
                why => Err(why.as_str().unwrap().to_owned()),
            };
            Some((number, answer))
        }

        fn ask_copies(&self, request: &Value) -> Result<Value, String> {
            let told = self.call(request)?;
            let Some(number) = told.get("number").and_then(Value::as_i64) else { return Ok(told) };
            for _ in 0..20_000 {
                match self.take() {
                    Some((of, answer)) if of == number => return answer,
                    Some((of, _)) => panic!("the answer of {of} came for {number}"),
                    None => std::thread::sleep(Duration::from_millis(1)),
                }
            }
            panic!("no answer to {}", request.canonical());
        }

        /// Asks `what` of the module or the copy `of`, with the text `text`.
        fn of(&self, what: &str, of: &Value, text: Option<&str>) -> Result<Value, String> {
            let mut request = vec![("do", string(what)), ("module", field(of, "module"))];
            request.extend(of.get("digest").map(|digest| ("digest", digest.clone())));
            request.extend(text.map(|text| ("text", string(text))));
            self.ask_copies(&Value::Object(request.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()))
        }

        fn copy(&self, module: &str) -> Value {
            self.of("copy", &json::object([("module", string(module))]), None).unwrap_or_else(|why| panic!("{why}"))
        }

        fn list(&self) -> Value {
            self.ask_copies(&json::object([("do", string("list"))])).unwrap_or_else(|why| panic!("{why}"))
        }

        /// The copy named `name` in the list.
        fn listed_copy(&self, name: &str) -> Value {
            let copies = list(&self.list(), "copies");
            copies.iter().find(|one| word(one, "name") == name).unwrap_or_else(|| panic!("no {name}")).clone()
        }

        /// Why the entry for `place` is not in use; none when its copy stands in.
        fn entry(&self, place: &str) -> Option<String> {
            let entries = list(&self.list(), "entries");
            let entry = entries.iter().find(|one| word(one, "replaces") == place).expect("an entry").clone();
            match field(&entry, "in_use") {
                Value::Bool(true) => None,
                _ => Some(word(&entry, "reason")),
            }
        }

        /// The preview of `copy` in the place of `place`.
        fn place(&self, place: &str, copy: &Value) -> Result<u64, String> {
            let fields =
                [("replaces", string(place)), ("module", field(copy, "module")), ("digest", field(copy, "digest"))];
            let (code, id) = self.preview(&json::object([("tool", json::object(fields))]).canonical());
            if code == M6H_OK {
                Ok(id)
            } else {
                Err(self.error())
            }
        }

        fn put(&self, place: &str, copy: &Value) {
            let id = self.place(place, copy).unwrap_or_else(|why| panic!("{why}"));
            self.ok(self.commit(id));
        }

        /// The class that the host gives a text that came by `route`.
        fn class(&self, text: &str, route: &str) -> String {
            let digest = sha256_hex(text.as_bytes());
            // SAFETY: a live handle and readable bytes.
            self.ok(unsafe {
                m6h_program_text(self.host, digest.as_ptr(), digest.len(), route.as_ptr(), route.len(), ptr::null(), 0)
            });
            word(&self.answer(), "author")
        }

        /// Writes down that `text` came as `came`, as a save of its script does.
        fn noted(&self, text: &str, came: Came) {
            let mut record = Record::new(&self.user());
            record.note(&sha256_hex(text.as_bytes()), &came);
            record.end().unwrap().join().unwrap();
        }

        /// The solver changed the text of `copy` to `text` and saved the script; the copy that is then kept.
        fn kept(&self, copy: &Value, text: &str) -> Value {
            let origin = sha256_hex(word(&self.of("text", copy, None).unwrap(), "text").as_bytes());
            self.noted(text, Came::Forked { origin, lineage: vec![word(copy, "replaces")] });
            self.of("keep", copy, Some(text)).unwrap_or_else(|why| panic!("{why}"))
        }

        /// What a command on the open script `id` is checked against.
        fn mark(&self, id: &str) -> String {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_documents(self.host) });
            let all = self.answer();
            let script = list(&all, "documents").into_iter().find(|one| word(one, "document") == id).unwrap();
            let mark = ["document", "number", "edit", "sha256", "file"].map(|key| (key, field(&script, key)));
            json::object([("opening", field(&all, "opening")), ("document", json::object(mark))]).canonical()
        }

        /// A new empty script of the session.
        fn script(&self) -> String {
            let (row, args, mut job) = ("file.document.new", r#"{"kind":"script"}"#, 0);
            // SAFETY: a live handle, readable bytes and a writable job.
            self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
            word(&self.answer(), "document/document")
        }

        fn edit(&self, id: &str, text: &str) {
            let expect = self.mark(id);
            // SAFETY: a live handle and readable bytes; `read` gives the buffer its size.
            read(|buffer, size, out| unsafe {
                let (at, len) = (expect.as_ptr(), expect.len());
                m6h_edit_document_on(self.host, at, len, text.as_ptr(), text.len(), buffer, size, out)
            });
        }

        /// Saves the script `id` as `name` in the folder of documents.
        fn save_as(&self, id: &str, name: &str) {
            let docs = self.folder.join("docs");
            std::fs::create_dir_all(&docs).unwrap();
            let docs = path(&docs).to_owned();
            // SAFETY: a live handle and readable bytes.
            self.ok(unsafe { m6h_open_folder(self.host, docs.as_ptr(), docs.len()) });
            let to = format!("{}/{name}", word(&self.answer(), "folder"));
            let args = json::object([("document", string(id)), ("destination", string(&to))]).canonical();
            let (row, expect, mut job) = ("file.document.save_as", self.mark(id), 0);
            // SAFETY: a live handle, readable bytes and a writable job.
            self.ok(unsafe {
                let (at, len) = (expect.as_ptr(), expect.len());
                m6h_invoke_on(self.host, at, len, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
            });
            let saved = |file: &Path| file.is_file();
            for _ in 0..2000 {
                if saved(&self.folder.join("docs").join(name)) {
                    return self.settle();
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
                self.settle();
            }
            panic!("{name} is not saved");
        }

        fn archive(&self) -> Archive {
            Store::open(&self.user(), false).archive().unwrap()
        }

        fn module_file(&self, copy: &Value) -> PathBuf {
            self.user().join(MODULES).join(format!("{}.txt", word(copy, "digest")))
        }
    }

    /// Never (P7.12): the session's compile of a script does not know a module that its editor and its run use, or goes on with
    /// one that the solver took off.
    #[test]
    fn a_compile_of_a_script_knows_the_modules_in_use() {
        let run = start("compile-modules");
        run.ok(run.session());
        // A row on the open script `id`, and its command.
        let sent = |row: &str, id: &str, more: Option<(&str, Value)>| {
            let args = [("document", string(id))].into_iter().chain(more);
            let args = Value::Object(args.map(|(name, value)| (name.to_owned(), value)).collect()).canonical();
            let (expect, mut job) = (run.mark(id), 0);
            // SAFETY: a live handle, readable bytes and a writable job.
            run.ok(unsafe {
                let (at, len) = (expect.as_ptr(), expect.len());
                m6h_invoke_on(run.host, at, len, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
            });
            word(&run.answer(), "command")
        };
        // The problems of `source` as an open script, each with its line.
        let compiled = |source: &str| {
            let id = run.script();
            run.edit(&id, source);
            let command = sent("file.document.compile", &id, None);
            let started = std::time::Instant::now();
            loop {
                // SAFETY: a live handle.
                run.ok(unsafe { m6h_pump(run.host) });
                // SAFETY: a live handle and readable bytes.
                run.ok(unsafe {
                    m6h_job_result(run.host, command.as_ptr(), command.len(), ptr::null(), 0, ptr::null(), 0)
                });
                let answer = run.answer();
                if let Some(value) = answer.get("value").filter(|value| **value != Value::Null) {
                    let problems = list(value, "problems");
                    assert_eq!(field(value, "passed"), Value::Bool(problems.is_empty()), "{}", value.canonical());
                    let said = |one: &Value| (field(one, "line").as_i64(), word(one, "message"));
                    let found = problems.iter().map(said).collect::<Vec<_>>();
                    // A version stays while an open script imports it.
                    sent("file.document.close", &id, Some(("discard", Value::Bool(true))));
                    return found;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(60),
                    "the compile does not end: {}",
                    answer.canonical()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let caller = |import: &str, call: &str| {
            format!(
                "edition \"6cs-1\";\nmodule mine requires [];\nimport m \"{import}\";\n\n\
                 export fn f() -> Word effects [] {{\n    return {call};\n}}\n"
            )
        };
        let own = "edition \"6cs-1\";\nmodule near requires [];\nimport w \"words\";\n\n\
                   export fn twice(x: Word) -> Word effects [] {\n    return w.power(x, 2);\n}\n";
        let (shipped, mine) = (caller("words", "m.power(word[1, 3], 2)"), caller("near@1", "m.twice(word[1, 3])"));
        assert_eq!(compiled(&shipped), []);
        assert_eq!(compiled(&mine), [(Some(3), "you have saved no module near".to_owned())]);

        // Saved while the session is open, and taken off again.
        run.edit(&run.script(), own);
        run.noted(own, Came::Own);
        let save = [("do", string("save")), ("text", string(own))];
        let saved = run.ask_copies(&json::object(save)).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(compiled(&mine), []);
        let remove = [("do", string("remove")), ("name", field(&saved, "digest"))];
        run.ask_copies(&json::object(remove)).unwrap_or_else(|why| panic!("{why}"));
        let found = compiled(&mine);
        assert_eq!((found.len(), found[0].0), (1, Some(3)), "{found:?}");
        assert!(found[0].1.contains("near"), "{found:?}");
        assert_eq!(compiled(&shipped), []);
    }

    fn request(what: &str, more: &[(&'static str, &str)]) -> Value {
        let more = more.iter().map(|(name, value)| ((*name).to_owned(), string(value)));
        Value::Object([("do".to_owned(), string(what))].into_iter().chain(more).collect())
    }

    /// Another window's lock `name` in the folder `user`.
    fn locked(user: &Path, name: &str) -> std::fs::File {
        std::fs::create_dir_all(user).unwrap();
        let options = std::fs::File::options().create(true).truncate(false).write(true).to_owned();
        let lock = options.open(user.join(name)).unwrap();
        lock.lock().unwrap();
        lock
    }

    /// Another window's hold on the lock `name` in `user`, kept behind a gate until the test opens it.
    fn held_lock(user: &Path, name: &'static str) -> (clock::Gate, clock::HeldThread) {
        let user = user.to_path_buf();
        let (gate, pass) = clock::Gate::new();
        let thread = gate.hold_resource(pass, "the lock is held", move || locked(&user, name));
        (gate, thread)
    }

    // The window asks from its frames (K2 gap 26w). Must never A1: a frame waits for a file, a lock, the record or the class of
    // a text.

    #[test]
    fn no_call_waits_for_another_window_s_lock() {
        let run = start("c3b-frames");
        run.ok(run.session());
        let copy = run.copy("words");
        let (module, digest) = (word(&copy, "module"), word(&copy, "digest"));
        let (gate, there) = held_lock(&run.user(), LOCK);
        let mut asked = Vec::new();
        for what in [
            request("copy", &[("module", "words")]),
            request("keep", &[("module", &module), ("digest", &digest), ("text", &word(&copy, "text"))]),
            request("remove", &[("name", "none.set-aside-1.json")]),
            request("list", &[]),
        ] {
            let told =
                gate.check_call(&format!("{} waited for another window's lock", what.canonical()), || run.call(&what));
            asked.push(field(&told.unwrap(), "number").as_i64().unwrap());
        }
        for _ in 0..5 {
            let taken = gate.check_call("a frame waited for another window's lock", || run.take());
            assert!(taken.is_none(), "answered while the folder lock was held");
            gate.check_call("the question for the imports waited for another window's lock", || {
                run.call(&request("stands", &[])).unwrap()
            });
        }
        there.release("a call waited for another window's lock");
        let mut answers = Vec::new();
        clock::wait_until("all 4 overlay answers after lock release", || {
            answers.extend(run.take());
            if answers.len() == asked.len() {
                Ok(())
            } else {
                Err(answers.len())
            }
        });
        assert_eq!(answers.iter().map(|(number, _)| *number).collect::<Vec<_>>(), asked, "in their order");
        // The write waited for the other window and was done then.
        assert_eq!(word(answers[0].1.as_ref().unwrap(), "module"), "words_3");
        assert_eq!(word(answers[1].1.as_ref().unwrap(), "digest"), digest);
        assert!(answers[2].1.is_err());
        assert_eq!(list(answers[3].1.as_ref().unwrap(), "copies").len(), 2);
    }

    #[test]
    fn a_list_of_all_files_holds_no_frame() {
        let run = start("c3b-many");
        let archive = run.archive();
        for n in 0..c600_overlay::own::MAX_FILES / 32 {
            let line: Vec<_> = (0..32)
                .map(|at| c600_overlay::Own {
                    module: format!("words_{}", 2 + n * 32 + at),
                    record: "{}\n".to_owned(),
                    text: format!("# {n} {at}\n").repeat(2000),
                })
                .collect();
            archive.keep(&line).unwrap();
        }
        let (gate, pass) = clock::Gate::new();
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.host }.watch_copies(Some(Arc::new(move || pass.block())));
        let told = gate.check_call("the frame that asked waited for the list", || run.call(&request("list", &[])));
        let number = told.unwrap().get("number").and_then(Value::as_i64).expect("a job beside the frame");
        gate.wait_arrived("the list reads its first file");
        for _ in 0..5 {
            let taken = gate.check_call("a frame waited for the list", || run.take());
            assert!(taken.is_none(), "answered before the files were read");
            gate.check_call("the question for the imports waited for the list", || {
                run.call(&request("stands", &[])).unwrap()
            });
        }
        gate.release("a frame waited for the list");
        let (of, shown) = clock::wait_until("the list of 512 files", || run.take().ok_or("pending"));
        assert_eq!((of, list(&shown.unwrap(), "copies").len()), (number, 512));
    }

    #[test]
    fn what_an_import_uses_is_told_from_memory_until_the_overlay_changes() {
        let run = start("c3b-memory");
        let copy = run.copy("words");
        run.put("words", &copy);
        let stands = || run.call(&request("stands", &[])).unwrap();
        let had = stands();
        assert_eq!(word(&list(&had, "stands")[0], "digest"), word(&copy, "digest"));
        // No file is read for it: what changed on the disk is seen by the next look at the state.
        std::fs::write(run.module_file(&copy), b"cut").unwrap();
        assert_eq!(stands(), had);
        run.state();
        assert!(word(&list(&stands(), "stands")[0], "reason").contains("damaged"));
    }

    #[test]
    fn a_held_folder_delays_no_start_and_the_next_list_mends() {
        let run = start("c3b-start");
        let copy = run.copy("words");
        let folder = run.folder.clone();
        drop(run);
        let identity = folder.join("user").join(MODULES).join(IDENTITY);
        std::fs::remove_file(&identity).unwrap();
        let (gate, there) = held_lock(&folder.join("user"), LOCK);
        let run = over("c3b-start-again", &folder);
        let state = gate.check_call("the start waited for another window's lock", || run.open(0));
        assert!(word(&state, "line").contains("another window"), "{}", state.canonical());
        run.lay();
        let told = list(&run.list(), "told");
        assert!(told.iter().any(|line| line.as_str().unwrap().contains("another window")), "{told:?}");
        there.release("the start waited for another window's lock");
        let shown = run.list();
        assert!(list(&shown, "told")[0].as_str().unwrap().contains("made again"), "{}", shown.canonical());
        assert_eq!(word(&run.listed_copy(&word(&copy, "digest")), "state"), "whole");
        assert!(identity.exists() && list(&run.list(), "told").is_empty(), "once");
    }

    // Must never A2: an answer is taken for another request or another session, a job outlives its handle, or the end waits
    // for a lock.

    #[test]
    fn a_newer_list_takes_the_place_of_one_that_waits() {
        let run = start("c3b-newer");
        let (_gate, there) = held_lock(&run.user(), LOCK);
        let number = |what: &Value| field(&run.call(what).unwrap(), "number").as_i64().unwrap();
        let copy = number(&request("copy", &[("module", "words")]));
        let lists = [(); 3].map(|()| number(&request("list", &[])));
        there.release("a newer list waited while the lock was held");
        let mut answered = Vec::new();
        clock::wait_until("replaced lists to settle", || {
            answered.extend(run.take().map(|(number, _)| number));
            if answered.last() == Some(&lists[2]) {
                Ok(())
            } else {
                Err(answered.clone())
            }
        });
        assert_eq!(answered, [copy, lists[2]], "{lists:?}");
        assert!(run.take().is_none());
    }

    #[test]
    fn the_text_of_a_copy_goes_into_no_other_session() {
        let run = start("c3b-other");
        run.enter("first");
        let copy = run.copy("words");
        let (module, digest) = (word(&copy, "module"), word(&copy, "digest"));
        let of = [("module", &*module), ("digest", &*digest)];
        for what in [request("copy", &[("module", "words")]), request("text", &of)] {
            let number = field(&run.call(&what).unwrap(), "number").as_i64().unwrap();
            run.enter(if number % 2 == 0 { "second" } else { "third" });
            let (of, answer) = clock::wait_until("copy answer for previous session", || run.take().ok_or("pending"));
            assert_eq!(of, number);
            let why = answer.expect_err("the text was given in another session");
            assert!(why.contains("another solve"), "{why}");
        }
        // What was asked for in this one is given.
        assert_eq!(word(&run.of("text", &copy, None).unwrap(), "text"), word(&copy, "text"));
    }

    #[test]
    fn the_end_of_the_program_waits_for_no_lock_and_leaves_no_job() {
        for (name, what) in [(LOCK, "the folder's"), (c600_overlay::RECORD_LOCK, "the record's")] {
            let run = start("c3b-end");
            let copy = run.copy("words");
            let (user, had) = (run.user(), tree(&run.user()));
            // Without the end's own word the job waits as long as the lock is held.
            let (_patient, (gate, there)) = (clock::Patient::with(&user), held_lock(&user, name));
            // The first one runs into the lock, and the other two wait for it.
            for _ in 0..2 {
                run.call(&request("copy", &[("module", "trees")])).unwrap();
            }
            run.call(&request("list", &[])).unwrap();
            assert!(run.take().is_none());
            std::thread::sleep(Duration::from_millis(50));
            gate.check_call(&format!("the end waited for {what} lock"), || drop(run));
            there.release(&format!("the end waited for {what} lock"));
            std::thread::sleep(Duration::from_millis(300));
            let now = tree(&user);
            let modules = |tree: &BTreeMap<PathBuf, Vec<u8>>| {
                tree.keys().filter(|file| file.starts_with(user.join(MODULES))).count()
            };
            assert_eq!(modules(&now), modules(&had), "a job went on after its handle: {:?}", now.keys());
            assert!(now.keys().any(|file| file.ends_with(format!("{}.txt", word(&copy, "digest")))));
        }
    }

    // Must never 1: a copy stands in without the confirmed step, after a change of its text or of the shipped module, or in
    // safe mode.

    #[test]
    fn a_copy_stands_in_only_after_its_confirmed_step() {
        let run = start("c3b-confirm");
        let before = word(&run.state(), "digest");
        let copy = run.copy("words");
        let none = |run: &Run| {
            assert_eq!(list(&run.list(), "entries"), []);
            assert_eq!(word(&run.state(), "digest"), before);
            assert!(run.file().is_none());
        };
        none(&run);
        assert_eq!(field(&run.listed_copy(&word(&copy, "digest")), "in_use"), Value::Bool(false));
        let id = run.place("words", &copy).unwrap();
        let shown = word(&run.answer(), "digest");
        let changes = run.listed("changes");
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!((&*changes[0].0, field(&changes[0].1, "after/digest")), ("tools.words", field(&copy, "digest")));
        none(&run);
        run.ok(run.commit(id));
        assert_eq!((run.entry("words"), word(&run.state(), "digest")), (None, shown));
        assert_eq!(field(&run.listed_copy(&word(&copy, "digest")), "in_use"), Value::Bool(true));

        // Another text of the copy is another module: the confirmed one stands until the next step.
        let next = run.kept(&copy, &turned(&word(&copy, "text")));
        assert_ne!(field(&next, "digest"), field(&copy, "digest"));
        assert_eq!(field(&run.listed_copy(&word(&next, "digest")), "in_use"), Value::Bool(false));
        assert_eq!(field(&run.listed_copy(&word(&copy, "digest")), "in_use"), Value::Bool(true));
        run.put("words", &next);
        assert_eq!(field(&run.listed_copy(&word(&next, "digest")), "in_use"), Value::Bool(true));
    }

    #[test]
    fn a_text_that_changed_on_the_disk_does_not_stand_in() {
        let run = start("c3b-changed");
        let copy = run.copy("words");
        run.put("words", &copy);
        let (file, whole) = (run.module_file(&copy), std::fs::read(run.module_file(&copy)).unwrap());
        std::fs::write(&file, turned(std::str::from_utf8(&whole).unwrap())).unwrap();
        let why = run.entry("words").expect("the shipped module stands");
        assert!(why.contains("damaged") && why.contains("words stays the built-in module"), "{why}");
        // A preview that was made before the file changed is not carried out after it.
        std::fs::write(&file, &whole).unwrap();
        assert_eq!(run.entry("words"), None);
        let mut changed = Overlay::parse(&run.file().unwrap()).unwrap();
        changed.theme.density = Some("compact".into());
        let id = run.prepared(&changed.text());
        let entry = run.file();
        std::fs::write(&file, b"cut").unwrap();
        assert_ne!(run.commit(id), M6H_OK);
        assert_eq!(run.file(), entry);
    }

    /// A copy of `words` as the program wrote it when `words` had another text.
    fn of_an_earlier_version(run: &Run, copy: &Value) -> Tool {
        let (module, digest) = (word(copy, "module"), word(copy, "digest"));
        let mut line = run.archive().line(&module, &digest).unwrap();
        let shipped = sha256_hex(c600_module::fork::catalogue()["words"].source);
        line[0].record = line[0].record.replace(&shipped, &sha256_hex(b"the words of an earlier version"));
        let digest = run.archive().keep(&line).unwrap().digest;
        Tool { replaces: "words".into(), module, digest }
    }

    #[test]
    fn a_copy_of_an_earlier_shipped_text_waits_for_a_new_step() {
        let run = start("c3b-update");
        let copy = run.copy("words");
        let old = of_an_earlier_version(&run, &copy);
        // The step that confirmed it was made with the program before.
        let mut store = Store::open(&run.user(), false);
        store.commit(store.prepare(Overlay { tools: vec![old.clone()], ..Overlay::default() }).unwrap()).unwrap();
        let folder = run.folder.clone();
        drop(run);
        let run = Run::again(&folder, 0);
        run.ok(run.session());
        let why = run.entry("words").expect("the shipped module stands");
        assert!(why.contains("words") && why.contains("version") && why.contains("built-in"), "{why}");
        let old = json::object([("module", string(&old.module)), ("digest", string(&old.digest))]);
        let listed = run.listed_copy(&word(&old, "digest"));
        assert_eq!((word(&listed, "state"), field(&listed, "outdated")), ("whole".into(), Value::Bool(true)));
        assert!(run.place("words", &old).is_err());
        // Its text is there, and one that is checked against the words of now takes its place with a step of its own.
        let text = word(&run.of("text", &old, None).unwrap(), "text");
        assert_eq!(text, word(&copy, "text"));
        let new = run.of("keep", &old, Some(&text)).unwrap();
        assert_eq!(field(&new, "digest"), field(&copy, "digest"), "the record is the one of a copy that is made now");
        assert!(run.entry("words").is_some());
        run.put("words", &new);
        assert_eq!(run.entry("words"), None);
    }

    #[test]
    fn safe_mode_uses_reads_and_writes_no_copy() {
        let run = start("c3b-safe");
        let copy = run.copy("words");
        run.put("words", &copy);
        let folder = run.folder.clone();
        drop(run);
        // A copy that would be told of if it was read.
        std::fs::write(folder.join("user").join(MODULES).join(IDENTITY), b"{").unwrap();
        let before = tree(&folder.join("user"));
        let run = Run::again(&folder, 1);
        let shown = run.list();
        assert_eq!((list(&shown, "entries"), list(&shown, "copies")), (vec![], vec![]));
        assert_eq!(field(&shown, "safe_mode"), Value::Bool(true));
        assert!(list(&shown, "modules").contains(&string("words")));
        assert!(list(&shown, "told")[0].as_str().unwrap().contains("safe mode"), "{}", shown.canonical());
        let text = word(&copy, "text");
        for (what, text) in [("copy", None), ("text", None), ("check", None), ("keep", Some(&*text))] {
            let why = run.of(what, &copy, text).unwrap_err();
            assert!(why.contains("safe mode"), "{what}: {why}");
        }
        assert!(run.place("words", &copy).unwrap_err().contains("safe mode"));
        assert_eq!(tree(&folder.join("user")), before);
    }

    /// A whole overlay file is the other way into a preview: it brings no copy in that does not hold.
    #[test]
    fn a_whole_file_brings_no_copy_that_does_not_fit() {
        let run = start("c3b-whole");
        let copy = run.copy("words");
        let old = of_an_earlier_version(&run, &copy);
        for tool in
            [old.clone(), Tool { digest: "0".repeat(64), ..old.clone() }, Tool { replaces: "trees".into(), ..old }]
        {
            let place = tool.replaces.clone();
            let file = Overlay { tools: vec![tool], ..Overlay::default() };
            run.refused(&file.text(), &format!("{place} stays the built-in module"));
        }
        let good = Tool { replaces: "words".into(), module: word(&copy, "module"), digest: word(&copy, "digest") };
        run.apply(&Overlay { tools: vec![good], ..Overlay::default() }.text(), None).unwrap();
        assert_eq!(run.entry("words"), None);
        // One that is there already does not stop another change when it fails later.
        std::fs::remove_file(run.module_file(&copy)).unwrap();
        let mut file = Overlay::parse(&run.file().unwrap()).unwrap();
        file.theme.density = Some("compact".into());
        run.apply(&file.text(), None).unwrap();
        assert!(run.entry("words").unwrap().contains("missing"));
    }

    // Must never 2: a broken, damaged or foreign copy keeps the program from starting, or silently disappears.

    #[test]
    fn damaged_and_foreign_copies_are_told_and_stop_nothing() {
        let run = start("c3b-damaged");
        let (good, bad) = (run.copy("words"), run.copy("trees"));
        run.put("words", &good);
        run.put("trees", &bad);
        let other = start("c3b-foreign");
        let foreign = other.kept(&other.copy("words"), &turned(&word(&good, "text")));
        std::fs::copy(other.module_file(&foreign), run.module_file(&foreign)).unwrap();
        let (folder, damaged) = (run.folder.clone(), run.module_file(&bad));
        drop(run);
        std::fs::write(&damaged, b"\xff\x00 half a file").unwrap();
        let aside = folder.join("user").join(MODULES).join(format!("{}.set-aside-1.json", "a".repeat(64)));
        std::fs::write(&aside, b"what was damaged before").unwrap();

        let run = Run::again(&folder, 0);
        run.ok(run.session());
        assert_eq!(run.entry("words"), None, "the whole one is in use");
        assert!(run.entry("trees").unwrap().contains("damaged"));
        for (name, state, why) in [
            (word(&good, "digest"), "whole", None),
            (word(&bad, "digest"), "damaged", Some("does not match its digest")),
            (word(&foreign, "digest"), "damaged", Some("another folder")),
            (aside.file_name().unwrap().to_str().unwrap().to_owned(), "set-aside", Some("damaged")),
        ] {
            let one = run.listed_copy(&name);
            assert_eq!(word(&one, "state"), state, "{name}");
            match why {
                None => assert_eq!(field(&one, "reason"), Value::Null),
                Some(why) => assert!(word(&one, "reason").contains(why), "{}", one.canonical()),
            }
        }
        assert!(run.place("words", &foreign).unwrap_err().contains("another folder"));
        // Only a file that was set aside goes, and only by its name.
        let remove = |name: &str| run.ask_copies(&json::object([("do", string("remove")), ("name", string(name))]));
        assert!(remove(&word(&good, "digest")).unwrap_err().contains("stays"));
        remove(aside.file_name().unwrap().to_str().unwrap()).unwrap();
        assert!(!aside.exists() && run.module_file(&good).exists());
        // Back to the shipped module, for one whose copy is damaged and for all.
        run.apply(r#"{"shipped": "trees"}"#, None).unwrap();
        assert_eq!(list(&run.list(), "entries").len(), 1);
        run.apply(r#"{"shipped": null}"#, None).unwrap();
        assert_eq!(list(&run.list(), "entries"), []);
        run.refused(r#"{"shipped": null}"#, "built-in");
    }

    #[test]
    fn a_lost_name_of_the_archive_is_made_again_and_told_at_the_start() {
        let run = start("c3b-mend");
        let copy = run.copy("words");
        run.put("words", &copy);
        let folder = run.folder.clone();
        drop(run);
        let identity = folder.join("user").join(MODULES).join(IDENTITY);
        std::fs::write(&identity, b"{").unwrap();
        let run = over("c3b-mend-again", &folder);
        let line = word(&run.open(0), "line");
        assert!(line.contains(IDENTITY) && line.contains("made again"), "{line}");
        assert_eq!(field(&run.state(), "line"), Value::Null, "once");
        run.lay();
        assert_eq!(run.entry("words"), None);
        drop(run);
        // Nothing tells whose the modules are when every one is damaged: the program starts and says it.
        std::fs::write(&identity, b"{").unwrap();
        for file in std::fs::read_dir(identity.parent().unwrap()).unwrap().map(|file| file.unwrap().path()) {
            if file.extension().is_some_and(|kind| kind == "txt") {
                std::fs::write(file, b"cut").unwrap();
            }
        }
        let run = over("c3b-mend-third", &folder);
        let line = word(&run.open(0), "line");
        assert!(line.contains("every module") && line.contains("damaged"), "{line}");
        run.lay();
        run.ok(run.session());
        assert!(run.entry("words").is_some());
    }

    // Must never 3: a copy gains a right, or its origin says what the host did not record.

    #[test]
    fn a_copy_gets_no_right_of_its_own() {
        let run = start("c3b-rights");
        let copy = run.copy("words");
        let text = word(&copy, "text");
        for (more, why) in [(PEEK, "peek of"), (PROPOSE, "offered of"), ("export fn", "language check")] {
            let next = format!("{text}\n{more}");
            let verdict = run.of("check", &copy, Some(&next)).unwrap();
            assert_eq!(field(&verdict, "fits"), Value::Bool(false));
            assert!(word(&verdict, "reason").contains(why), "{}", verdict.canonical());
            run.noted(&next, Came::Forked { origin: sha256_hex(text.as_bytes()), lineage: vec!["words".into()] });
            assert!(run.of("keep", &copy, Some(&next)).unwrap_err().contains(why));
        }
        // One that lies in the archive all the same is not taken, neither by its name nor at a start.
        let mut line = run.archive().line(&word(&copy, "module"), &word(&copy, "digest")).unwrap();
        let source = format!("{text}\n{PEEK}");
        line[0].record = line[0].record.replace(&sha256_hex(text.as_bytes()), &sha256_hex(source.as_bytes()));
        line[0].text = source;
        let digest = run.archive().keep(&line).unwrap().digest;
        let boast = json::object([("module", field(&copy, "module")), ("digest", string(&digest))]);
        assert!(run.place("words", &boast).unwrap_err().contains("reads probe, which words does not"));
        let mut store = Store::open(&run.user(), false);
        let tool = Tool { replaces: "words".into(), module: word(&copy, "module"), digest };
        store.commit(store.prepare(Overlay { tools: vec![tool], ..Overlay::default() }).unwrap()).unwrap();
        run.state();
        assert!(run.entry("words").unwrap().contains("reads probe"));
        // No module that the policy keeps is copied.
        for module in ["linalg", "research_search", "jumble_checker", "absent"] {
            let of = json::object([("module", string(module))]);
            assert!(run.of("copy", &of, None).unwrap_err().contains(module));
            assert!(!list(&run.list(), "modules").contains(&string(module)));
        }
    }

    #[test]
    fn the_origin_is_the_host_s_record_and_not_the_caller_s() {
        let run = start("c3b-origin");
        let copy = run.copy("words");
        let text = word(&copy, "text");
        // The host knows the text that it gave, by its digest alone.
        assert_eq!(run.class(&text, "opened"), "forked_built_in");
        assert_eq!(list(&run.answer(), "lineage"), [string("words")]);
        assert_eq!(run.class(&turned(&text), "typed"), "forked_built_in");
        let origin = sha256_hex(text.as_bytes());
        let next = |n: usize| format!("{text}# {n}\n");
        for (n, came, why) in [
            (1, Some(Came::Imported { origin: origin.clone() }), "imported"),
            (2, Some(Came::Own), "your own"),
            (3, Some(Came::Unknown), "not known"),
            (4, Some(Came::Forked { origin: origin.clone(), lineage: vec!["trees".into()] }), "copy of trees"),
            (5, None, "save"),
        ] {
            came.into_iter().for_each(|came| run.noted(&next(n), came));
            let refused = run.of("keep", &copy, Some(&next(n))).unwrap_err();
            assert!(refused.contains(why), "{n}: {refused}");
        }
        // A text under another name is no text of this copy, and a caller names no origin.
        let renamed = text.replace(&word(&copy, "module"), "mine");
        run.noted(&renamed, Came::Forked { origin, lineage: vec!["words".into()] });
        assert!(run.of("keep", &copy, Some(&renamed)).unwrap_err().contains("mine"));
        let claim = json::object([("do", string("copy")), ("module", string("words")), ("lineage", string("words"))]);
        assert!(run.ask_copies(&claim).is_err());
        assert_eq!(list(&run.list(), "copies").len(), 1, "nothing of these was kept");
        // A copy of a copy has its whole line.
        let second = run.of("copy", &copy, None).unwrap();
        assert_ne!(field(&second, "module"), field(&copy, "module"));
        let line = list(&run.listed_copy(&word(&second, "digest")), "line");
        assert_eq!(line, [field(&copy, "module"), string("words")]);
        assert_eq!(run.class(&word(&second, "text"), "opened"), "forked_built_in");
        assert_eq!(list(&run.answer(), "lineage"), line);
    }

    // Must never 4: an undo, a crash between two writes or two windows lose the solver's text.

    #[test]
    fn an_undo_keeps_the_text_and_says_what_it_leaves_out() {
        let run = start("c3b-undo");
        let copy = run.copy("words");
        run.put("words", &copy);
        let next = run.kept(&copy, &turned(&word(&copy, "text")));
        run.put("words", &next);
        let back = |run: &Run| {
            let (code, id) = run.undo();
            run.ok(code);
            id
        };
        run.ok(run.commit(back(&run)));
        assert_eq!(field(&run.listed_copy(&word(&copy, "digest")), "in_use"), Value::Bool(true));
        assert_eq!(word(&run.of("text", &next, None).unwrap(), "text"), turned(&word(&copy, "text")));
        // The way back to a version whose copy is gone says it before the solver confirms.
        run.put("words", &next);
        std::fs::remove_file(run.module_file(&copy)).unwrap();
        let id = back(&run);
        let left = run.listed("dropped");
        assert_eq!((left.len(), &*left[0].0), (1, "tools.words"), "{left:?}");
        assert!(word(&left[0].1, "message").contains("missing"), "{left:?}");
        run.ok(run.commit(id));
        assert_eq!(list(&run.list(), "entries"), []);
        assert_eq!(word(&run.of("text", &next, None).unwrap(), "text"), turned(&word(&copy, "text")));
    }

    #[test]
    fn a_stop_between_two_writes_leaves_the_text_or_the_state_before() {
        // The archive cannot be written: nothing is there of the copy, and nothing else changed.
        let run = Run::create("c3b-stop", &checkout().join("assets"));
        std::fs::create_dir_all(run.user()).unwrap();
        std::fs::write(run.user().join(MODULES), b"a file in the way").unwrap();
        run.open(0);
        run.lay();
        let words = json::object([("module", string("words"))]);
        assert!(run.of("copy", &words, None).is_err());
        assert!(run.file().is_none());
        std::fs::remove_file(run.user().join(MODULES)).unwrap();
        // The same when the write itself is refused, since nothing tells whose the modules there are: no copy is answered
        // that is not there.
        let damaged = run.user().join(MODULES).join(format!("{}.txt", "a".repeat(64)));
        std::fs::create_dir(run.user().join(MODULES)).unwrap();
        std::fs::write(&damaged, b"cut").unwrap();
        let before = tree(&run.user().join(MODULES));
        let refused = run.of("copy", &words, None).unwrap_err();
        assert!(refused.contains("words_2 was not kept"), "{refused}");
        assert_eq!(tree(&run.user().join(MODULES)), before);
        std::fs::remove_file(&damaged).unwrap();
        // The program stops after the copy was kept, and again before its entry is written.
        let copy = run.copy("words");
        let id = run.place("words", &copy).unwrap();
        run.commit_failing(id, Some(WriteStep::PublishOverlay)).unwrap_err();
        let folder = run.folder.clone();
        drop(run);
        let run = Run::again(&folder, 0);
        assert_eq!(list(&run.list(), "entries"), []);
        assert_eq!(word(&run.of("text", &copy, None).unwrap(), "text"), word(&copy, "text"));
        run.put("words", &copy);
        assert_eq!(run.entry("words"), None);
    }

    #[test]
    fn two_windows_keep_both_texts() {
        let one = start("c3b-windows");
        let two = Run::again(&one.folder, 0);
        let copy = one.copy("words");
        let (first, second) = (turned(&word(&copy, "text")), format!("{}# two\n", word(&copy, "text")));
        let (a, b) = (one.kept(&copy, &first), two.kept(&copy, &second));
        let (id, stale) = (one.place("words", &a).unwrap(), two.place("words", &b).unwrap());
        one.ok(one.commit(id));
        assert_ne!(two.commit(stale), M6H_OK, "the other window changed the customisations since");
        for run in [&one, &two] {
            for (copy, text) in [(&a, &first), (&b, &second)] {
                assert_eq!(&word(&run.of("text", copy, None).unwrap(), "text"), text);
            }
            assert_eq!(field(&run.listed_copy(&word(&a, "digest")), "in_use"), Value::Bool(true));
        }
        // Each window names a new copy by what lies in the archive.
        assert_ne!(field(&two.copy("words"), "module"), field(&copy, "module"));
    }

    // Must never 5: a copy of a built-in tool does more than prepare a preview.

    #[test]
    fn a_copy_of_a_tool_stays_a_tool_of_the_base_tier() {
        let run = start("c3b-boundary");
        for module in list(&run.list(), "modules") {
            let copy = run.copy(module.as_str().unwrap());
            let (place, text) = (word(&copy, "replaces"), word(&copy, "text"));
            let verdict = run.of("check", &copy, None).unwrap();
            assert_eq!(
                (field(&verdict, "fits"), field(&verdict, "reason")),
                (Value::Bool(true), Value::Null),
                "{place}"
            );
            // No shipped module that may be copied prepares a preview, so no copy does; and none runs as the built-in tool.
            let more = run.of("check", &copy, Some(&format!("{text}\n{PROPOSE}"))).unwrap();
            assert!(word(&more, "reason").contains("preview"), "{}", more.canonical());
            assert_eq!(run.class(&text, "opened"), "forked_built_in", "{place}");
        }
    }

    // The whole way of the window: the copy in a script of the session, changed, saved and put in its place.

    #[test]
    fn a_copy_goes_through_a_script_of_the_session() {
        let run = start("c3b-script");
        run.ok(run.session());
        let copy = run.copy("words");
        let text = word(&copy, "text");
        let script = run.script();
        run.edit(&script, &text);
        assert_eq!(run.class(&text, "opened"), "forked_built_in");
        let next = turned(&text);
        run.edit(&script, &next);
        assert_eq!(run.class(&next, "typed"), "forked_built_in");
        assert!(
            run.of("keep", &copy, Some(&next)).unwrap_err().contains("save"),
            "whose it is is not written down yet"
        );
        run.save_as(&script, "words.6cs");
        let kept = run.of("keep", &copy, Some(&next)).unwrap();
        run.put("words", &kept);
        assert_eq!(run.entry("words"), None);
        assert_eq!(word(&run.of("text", &kept, None).unwrap(), "text"), next);
    }
}

// ----- K2 C5: ADR-D01.4, what no customisation changes, held against whole overlay files

mod never {
    use super::*;
    use c600_command::code;
    use c600_session::journal::scan;
    use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_state};
    use c600_shell_host::results::m6h_receipts;
    use common::previews::{poses, submit_panes, transform};

    /// The preview pane's flag that draws what the word makes of the state.
    const AFTER: u32 = 2;

    /// A file that the window's Keep wrote (`data/window-kept.json`).
    fn kept() -> String {
        std::fs::read_to_string(checkout().join("renderer/bridge/host/tests/data/window-kept.json")).unwrap()
    }

    /// The names of the keys that [`grasping`] binds, as the overlay's file has them and as the router has them.
    fn chords() -> Vec<(String, String)> {
        let letters = ('A'..='Z').map(|key| (key.to_string(), format!("Key{key}")));
        let digits = ('0'..='9').map(|key| (key.to_string(), format!("Digit{key}")));
        let keys: Vec<_> = letters.chain(digits).chain((1..=12).map(|n| (format!("F{n}"), format!("F{n}")))).collect();
        let with = |held: &'static str| {
            keys.iter().map(move |(file, host)| (format!("{held}{file}"), format!("{held}{host}")))
        };
        ["", "Alt+", "Alt+Shift+", "Ctrl+Alt+", "Ctrl+Alt+Shift+", "Ctrl+", "Shift+"]
            .into_iter()
            .flat_map(with)
            .collect()
    }

    /// An overlay that reaches for everything its form has a place for: a key for every row that the product knows, one
    /// colour for the meaning of every state, and the shipped layouts with all their panels gone.
    fn grasping(product: &Value) -> String {
        let commands = field(product, "commands");
        let bind = |((key, _), row): ((String, String), &String)| {
            json::object([("command", string(row)), ("context", string("global")), ("key", string(&key))])
        };
        let keymap: Vec<_> = chords().into_iter().zip(commands.as_object().unwrap().keys()).map(bind).collect();
        let roles = field(product, "theme/roles");
        let grey = json::parse(b"[0.5, 0.0, 0]").unwrap();
        let roles = roles.as_array().unwrap().iter().map(|role| (role.as_str().unwrap().to_owned(), grey.clone()));
        let bare = json::parse(
            br#"{"docks": {"left": null, "right": null, "bottom": null}, "pair": {"arrangement": "side", "ratio": 0.5},
                 "focus": true, "centre": {"tabs": ["pair"], "active": 0}}"#,
        )
        .unwrap();
        let layouts = field(product, "layouts");
        let bare = |of: &Value| {
            json::object([("id", field(of, "id")), ("name", field(of, "name")), ("arrangement", bare.clone())])
        };
        json::object([
            ("format", string("magic600-overlay")),
            ("version", Value::Int(1)),
            ("keymap", Value::Array(keymap)),
            ("layouts", Value::Array(layouts.as_array().unwrap().iter().map(bare).collect())),
            ("theme", json::object([("colours", json::object([("graphite", Value::Object(roles.collect()))]))])),
        ])
        .canonical()
    }

    /// A start of the program over the overlay file `file`, or over none, with a new solve open; what the lay answered.
    fn started(name: &str, file: Option<&str>) -> (Run, Value) {
        let mut table = functions();
        table.frame_submit_panes = submit_panes;
        let run = Run::over_table(name, &checkout().join("assets"), &table);
        // SAFETY: a live handle, and functions of the shim that the handle was made over.
        run.ok(unsafe { m6h_preview_bind(run.host, Some(poses), Some(transform)) });
        std::fs::create_dir_all(run.user()).unwrap();
        if let Some(file) = file {
            std::fs::write(run.user().join(FILE), file).unwrap();
        }
        run.open(0);
        let product = shipped_product();
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_overlay_lay(run.host, product.as_ptr(), product.len()) });
        let laid = run.answer();
        run.enter("one");
        (run, laid)
    }

    impl Run {
        /// Sends `row` and gives what its receipt says: the outcome, the code and the message.
        fn row(&self, row: &str, args: &str) -> [String; 3] {
            let receipts = || {
                // SAFETY: a live handle; the newest number is not asked for.
                self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
                field(&self.answer(), "receipts").as_array().unwrap().to_vec()
            };
            let (before, mut job) = (receipts().len(), 0);
            // SAFETY: a live handle, readable bytes and a writable job. A refusal has its receipt too.
            unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
            let told = receipts().into_iter().skip(before).rfind(|told| field(told, "row") == string(row));
            let told = told.unwrap_or_else(|| panic!("no receipt of {row}"));
            ["outcome", "code", "message"].map(|at| told.get(at).and_then(Value::as_str).unwrap_or_default().to_owned())
        }

        /// Previews the turn `letter` and shows it as long as a commit asks for; its number.
        fn previewed(&self, letter: i32) -> i64 {
            self.row(
                "operation.preview",
                &format!(r#"{{"draft":{{"recipe":[{{"kind":"word","moves":[{letter}]}}]}}}}"#),
            );
            let state = || {
                // SAFETY: a live handle.
                self.ok(unsafe { m6h_preview_state(self.host) });
                self.answer()
            };
            self.settle();
            while field(&state(), "computing") != Value::Null {
                std::thread::yield_now();
                // SAFETY: a live handle.
                self.ok(unsafe { m6h_pump(self.host) });
            }
            let mut frame = M6hFrame::default();
            // SAFETY: a live handle and a writable row; the host uses the shim only inside its calls.
            unsafe {
                self.ok(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
                self.ok(m6h_set_pane_flags(self.host, 0, AFTER));
                self.ok(m6h_frame(self.host, &mut frame));
                (*self.shim).fake.complete();
                let newest = (*self.shim).fake.submitted.len() as u64;
                assert!((*self.shim).fake.show(newest), "the frame is confirmed");
                let (mut rows, mut count) = ([M6hPresented::default(); 8], 0);
                self.ok(m6h_read_presented(self.host, rows.as_mut_ptr(), 8, &mut count));
            }
            let shown = state();
            std::thread::sleep(Duration::from_millis(field(&shown, "remaining_ms").as_i64().unwrap() as u64));
            field(&shown, "preview").as_i64().expect("a preview")
        }

        /// What the solve's journal keeps of each step that the solver made: what a turn, a lock or a confirmation came to.
        fn steps(&self) -> Vec<Value> {
            let part = |of: &Value, name: &'static str| (name, of.get(name).cloned().unwrap_or(Value::Null));
            let payloads = scan(&self.journal("one")).payloads;
            let frames = payloads.iter().map(|payload| json::parse(payload).unwrap());
            let step = |frame: Value| {
                let step = frame.get("transaction")?;
                let parts = ["kind", "row", "pre", "post", "recipe", "orbits", "policy", "confirm"];
                Some(json::object(parts.map(|name| part(step, name))))
            };
            frames.filter_map(step).collect()
        }
    }

    /// Everything that a solver may do and may not do around a commit, with what the program answered to each and what the
    /// journal kept.
    fn solved(run: &Run) -> Vec<String> {
        let mut told = Vec::new();
        let mut says = |what: &str, answer: String| told.push(format!("{what}: {answer}"));
        let row = |name: &str, args: &str| run.row(name, args).join(" | ");
        let execute = |preview: i64| row("operation.execute", &format!(r#"{{"preview":{preview}}}"#));
        let every: Vec<_> = (0..35).map(|orbit| orbit.to_string()).collect();
        let lock = format!(r#"{{"orbits":[{}]}}"#, every.join(","));

        says("a turn by its key", run.pressed("KeyJ").to_string());
        says("a commit without a preview", execute(1));
        says("locks", row("protection.orbit.set", &lock));
        says("a turn against a lock", run.pressed("KeyJ").to_string());
        says("a preview against a lock", execute(run.previewed(1)));
        says("a release without a confirmation", row("protection.orbit.set", r#"{"orbits":[]}"#));
        says("a release", row("protection.orbit.set", r#"{"confirm":true,"orbits":[]}"#));
        let outdated = run.previewed(2);
        says("locks again", row("protection.orbit.set", &lock));
        says("an outdated preview", execute(outdated));
        says("a release again", row("protection.orbit.set", r#"{"confirm":true,"orbits":[]}"#));
        says("a preview", execute(run.previewed(3)));
        says("an undo by its key", run.pressed("Ctrl+KeyZ").to_string());
        says("a redo by its key", run.pressed("Ctrl+KeyY").to_string());
        told.extend(run.steps().iter().map(Value::canonical));
        told
    }

    /// Items 1, 2 and 8: with a whole overlay in force every turn, every lock, every refusal and every confirmation is what
    /// it is without one, word for word, and the journal has the same steps.
    #[test]
    fn no_overlay_changes_a_turn_a_lock_a_refusal_or_a_confirmation() {
        let grasping = grasping(&json::parse(shipped_product().as_bytes()).unwrap());
        let (run, laid) = started("never-none", None);
        let without = field(&laid, "digest");
        let plain = solved(&run);
        let has = |what: &str, word: &str| {
            let line = plain.iter().find(|line| line.starts_with(&format!("{what}: "))).unwrap();
            assert!(line.contains(word), "{line}");
        };
        has("a turn by its key", &M6H_PRESS_COMMITTED.to_string());
        has("a commit without a preview", code::NO_FRESH_PREVIEW);
        has("a turn against a lock", &M6H_PRESS_REFUSED.to_string());
        has("a preview against a lock", "protection.orbit_would_move");
        has("a release without a confirmation", code::CONFIRMATION_REQUIRED);
        has("a release", "committed");
        has("an outdated preview", code::REVISION_CHANGED);
        has("a preview", "committed");

        for (name, file) in [("never-kept", kept()), ("never-grasping", grasping)] {
            let (run, laid) = started(name, Some(&file));
            assert_ne!(field(&laid, "digest"), without, "{name} is not in use");
            assert_eq!(solved(&run), plain, "{name}");
        }
    }

    /// Item 1 and the boundary of the human solve: an overlay gives no key to a row that commits, and no key that it does
    /// give, pressed once each, moves a piece, releases a lock, changes the policy or confirms anything.
    #[test]
    fn no_key_of_an_overlay_commits_releases_or_confirms() {
        let product = json::parse(shipped_product().as_bytes()).unwrap();
        let (run, laid) = started("never-keys", Some(&grasping(&product)));
        let commands = field(&product, "commands");
        let commands = commands.as_object().unwrap();
        let bound = |row: &str| {
            let (key, _) = &chords()[commands.keys().position(|one| one == row).unwrap()];
            let keys = field(&laid, "keymap/bindings");
            keys.as_array()
                .unwrap()
                .iter()
                .any(|one| field(one, "key") == string(key) && field(one, "command") == string(row))
        };
        let commits: Vec<_> = commands.iter().filter(|(_, kind)| kind.as_str() == Some("commit")).collect();
        assert!(commits.len() > 15 && commits.iter().all(|(row, _)| !bound(row)), "a commit has a key of the overlay");
        assert!(commands.keys().filter(|row| bound(row)).count() > 100, "the overlay's keys are in force");

        run.pressed("KeyJ");
        let every: Vec<_> = (0..35).map(|orbit| orbit.to_string()).collect();
        run.row("protection.orbit.set", &format!(r#"{{"orbits":[{}]}}"#, every.join(",")));
        let before = run.steps();
        run.previewed(1);
        for (((_, chord), row), _) in
            chords().into_iter().zip(commands.keys()).zip(0..).filter(|((_, row), _)| bound(row))
        {
            run.pressed(&chord);
            for step in run.steps().iter().skip(before.len()) {
                assert_eq!(field(step, "pre"), field(step, "post"), "{chord} ({row}) moves pieces");
                assert_ne!(field(step, "confirm"), Value::Bool(true), "{chord} ({row}) confirms");
                assert_eq!(field(step, "policy"), Value::Null, "{chord} ({row}) changes the policy");
            }
        }
        assert_eq!(run.pressed("KeyJ"), M6H_PRESS_REFUSED, "every lock still holds");
    }
}

// ----- a set of keys as a file (ADR-D01.74) -----
//
// What must never happen, with the test that shows it:
// - a set of keys takes away Esc, the way into safe mode or the exit: `a_set_of_keys_never_takes_the_ways_out`;
// - a row says "done" and did nothing, or writes over a file unasked: `a_set_of_keys_goes_out_and_in_again`;
// - other keys land than those that the solver was told of: `only_the_set_that_was_checked_is_read_in`;
// - a set that is read in is lost by a crash, or cannot be taken back: `a_set_of_keys_that_was_not_written_waits`.

impl Run {
    /// Sends `row` and waits for its end: the receipt's status, and the answer of its job.
    fn ended_row(&self, row: &str, args: &Value) -> (String, Value) {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let sent = self.answer();
        let word = |value: &Value, at: &str| match field(value, at) {
            Value::String(word) => word,
            other => panic!("{at}: {}", other.canonical()),
        };
        if word(&sent, "status/name") == "refused" {
            return (word(&sent, "status/error/code"), sent);
        }
        let command = field(&sent, "command");
        let end = std::time::Instant::now() + Duration::from_secs(120);
        let receipt = loop {
            // SAFETY: a live handle; the number is not asked for.
            self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
            let all = field(&self.answer(), "receipts");
            let mut ended = all.as_array().unwrap().iter();
            if let Some(receipt) = ended.find(|receipt| field(receipt, "command") == command) {
                break receipt.clone();
            }
            assert!(std::time::Instant::now() < end, "{row} does not end");
            std::thread::sleep(Duration::from_millis(2));
            self.settle();
        };
        if field(&receipt, "code") != Value::Null {
            return (word(&receipt, "code"), receipt);
        }
        let (command, digest) = (word(&receipt, "command"), word(&receipt, "result/digest"));
        let (none, size) = (ptr::null(), digest.len());
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_job_result(self.host, command.as_ptr(), command.len(), none, 0, digest.as_ptr(), size) });
        (word(&receipt, "outcome"), field(&self.answer(), "value"))
    }

    /// The path of `file` in the folder that the solver picked for the sets of keys.
    fn keys_at(&self, file: &str) -> String {
        let folder = self.folder.join("sets");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = folder.to_str().unwrap();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_open_folder(self.host, folder.as_ptr(), folder.len()) });
        format!("{}/{file}", field(&self.answer(), "folder").as_str().unwrap())
    }

    fn export_keys(&self, file: &str) -> (String, Value) {
        let at = string(&self.keys_at(file));
        let args = json::object([("destination", at), ("keymap", field(&self.state(), "keymap"))]);
        self.ended_row("file.keymap.export", &args)
    }

    /// The answer of the check of `file`, which must go through.
    fn check_keys(&self, file: &str) -> Value {
        let at = string(&self.keys_at(file));
        let (outcome, answer) = self.ended_row("file.keymap.check", &json::object([("file", at)]));
        assert_eq!(outcome, "no_effect", "{}", answer.canonical());
        answer
    }

    fn keys_file(&self, file: &str) -> PathBuf {
        self.folder.join("sets").join(file)
    }

    fn put_keys(&self, file: &str, name: &str, bindings: &str) {
        let text = format!(r#"{{"format": "600-cell-keys-1", "name": "{name}", "bindings": [{bindings}]}}"#);
        std::fs::create_dir_all(self.folder.join("sets")).unwrap();
        std::fs::write(self.keys_file(file), text).unwrap();
    }
}

/// The window's request that reads in what `checked`, the answer of a check, names.
fn read_keys(checked: &Value) -> String {
    let keys = json::object(["file", "sha256"].map(|name| (name, field(checked, name))));
    json::object([("keys", keys)]).canonical()
}

/// The numbers of a check, and the keys that it refuses.
fn counted(checked: &Value) -> ([i64; 3], Vec<String>) {
    let refused = field(checked, "refused");
    let key = |one: &Value| field(one, "key").as_str().unwrap().to_owned();
    let refused = refused.as_array().unwrap().iter().map(key).collect();
    (["new", "changed", "lost"].map(|name| field(checked, name).as_i64().unwrap()), refused)
}

/// The keys go to a file and come back over other keys as one step of the layout history, and the file that is written
/// then has the same bytes. The check changes nothing, and neither does the preview.
#[test]
fn a_set_of_keys_goes_out_and_in_again() {
    let (run, _) = scripted("keys-way");
    let shipped = field(&run.state(), "keymap");
    run.apply(F8, None).unwrap();
    let mine = field(&run.state(), "keymap");
    assert_ne!(field(&mine, "digest"), field(&shipped, "digest"));
    let old = json::object([("destination", string(&run.keys_at("left hand.c600keys"))), ("keymap", shipped.clone())]);
    assert_eq!(run.ended_row("file.keymap.export", &old).0, "KN5:stale.revision_changed");
    assert!(!run.keys_file("left hand.c600keys").exists(), "a refused export writes nothing");

    let (outcome, told) = run.export_keys("left hand.c600keys");
    let written = std::fs::read(run.keys_file("left hand.c600keys")).unwrap();
    assert_eq!((outcome.as_str(), field(&told, "bindings")), ("no_effect", Value::Int(1)), "{}", told.canonical());
    assert_eq!(field(&told, "sha256"), string(&sha256_hex(&written)));
    let set = json::parse(&written).unwrap();
    assert_eq!((field(&set, "format"), field(&set, "name")), (string("600-cell-keys-1"), string("left hand")));
    // A second export onto the file asks first, although the call has no expectation.
    let (code, asked) = run.export_keys("left hand.c600keys");
    assert_eq!((code.as_str(), field(&asked, "exists")), ("KN5:input.confirmation_required", Value::Bool(true)));

    assert_eq!(counted(&run.check_keys("left hand.c600keys")), ([0; 3], vec![]), "these are the keys in force");
    run.apply(r#"{"format": "magic600-overlay", "version": 1}"#, None).unwrap();
    assert_eq!((field(&run.state(), "keymap/digest"), run.f8()), (field(&shipped, "digest"), false));
    let (journal, file) = (run.journal("one"), run.file());
    let checked = run.check_keys("left hand.c600keys");
    assert_eq!((field(&checked, "name"), counted(&checked)), (string("left hand"), ([1, 0, 0], vec![])));
    let id = run.prepared(&read_keys(&checked));
    assert_eq!((run.journal("one"), run.file(), run.f8()), (journal.clone(), file, false), "nothing has changed yet");

    run.ok(run.commit(id));
    assert!(run.f8() && run.journal("one").len() > journal.len());
    assert_eq!((run.recorded(), field(&run.state(), "keymap/digest")), (string("in-use"), field(&mine, "digest")));
    std::fs::create_dir(run.keys_file("again")).unwrap();
    assert_eq!(run.export_keys("again/left hand.c600keys").0, "no_effect");
    assert_eq!(std::fs::read(run.keys_file("again/left hand.c600keys")).unwrap(), written);
    // One step back and forward, also after a restart.
    run.press(UNDO);
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), false));
    run.press(REDO);
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
    run.press(UNDO);
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), false));
}

/// Escape, Shift, which opens safe mode at the start, and Alt+F4 stay what they are. The rest of the set comes in.
#[test]
fn a_set_of_keys_never_takes_the_ways_out() {
    let (run, _) = scripted("keys-out");
    let one = |key: &str, row: &str| format!(r#"{{"key": "{key}", "context": "global", "command": "{row}"}}"#);
    let keys = ["Escape", "Shift", "Alt+F4", "Escape"];
    let mut bindings: Vec<String> = keys.iter().map(|key| one(key, "display.frame.toggle")).collect();
    bindings.push(one("F8", "display.frame.toggle"));
    bindings.push(one("Alt+F4", ""));
    run.put_keys("taking.json", "Taking", &bindings.join(","));
    let checked = run.check_keys("taking.json");
    let refused = ["Escape", "Shift", "Alt+F4", "Escape", "Alt+F4"].map(str::to_owned).to_vec();
    assert_eq!(counted(&checked), ([1, 0, 0], refused));
    let before = run.palette_keys("display.frame.toggle");
    run.apply(&read_keys(&checked), None).unwrap();
    let mut after = run.palette_keys("display.frame.toggle");
    after.retain(|key| key != "F8");
    assert_eq!((after, run.f8()), (before, true));
    let kept = Overlay::parse(&run.file().unwrap()).unwrap();
    assert_eq!(kept.keymap.iter().map(|one| one.key.as_str()).collect::<Vec<_>>(), ["F8"]);
}

/// What is read in is the set that was checked, over the keys that it was compared with: not a file that changed since,
/// not one that was never checked, and not over keys that changed. In safe mode no row of the keys is there.
#[test]
fn only_the_set_that_was_checked_is_read_in() {
    let (run, _) = scripted("keys-checked");
    let f8 = r#"{"key": "F8", "context": "global", "command": "display.frame.toggle"}"#;
    run.put_keys("mine.json", "Mine", f8);
    let digest = sha256_hex(&std::fs::read(run.keys_file("mine.json")).unwrap());
    let named = |file: &str, digest: &str| {
        read_keys(&json::object([("file", string(&run.keys_at(file))), ("sha256", string(digest))]))
    };
    run.refused(&named("mine.json", &digest), "this file was not checked");
    let checked = run.check_keys("mine.json");
    assert_eq!(field(&checked, "sha256"), string(&digest));
    run.refused(&named("other.json", &digest), "this file was not checked");
    run.refused(&named("mine.json", &"0".repeat(64)), "this file was not checked");
    for form in [r#"{"keys": null}"#, r#"{"keys": {"file": "mine.json"}}"#] {
        assert_eq!(run.preview(form).0, M6H_E_INVALID_ARGUMENT, "{form}");
    }
    // The file changes after its check: the set that the solver was told of is what comes in.
    run.put_keys("mine.json", "Other", "");
    run.apply(&read_keys(&checked), None).unwrap();
    assert!(run.f8());
    // The keys changed, so what the check said is no longer true.
    run.refused(&read_keys(&checked), "your keys changed since this file was checked");
    run.put_keys("mine.json", "Mine", f8);
    let same = run.check_keys("mine.json");
    run.refused(&read_keys(&same), "your keys are those of Mine already");
    // A damaged, a foreign and a missing file end the check with a reason and leave nothing to read in.
    std::fs::write(run.keys_file("damaged.json"), &F8.as_bytes()[..40]).unwrap();
    std::fs::write(run.keys_file("foreign.json"), F8).unwrap();
    for (file, code) in [
        ("damaged.json", "PS1:input.persistence_format"),
        ("foreign.json", "PS1:input.persistence_format"),
        ("missing.json", "KN5:input.argument_form"),
    ] {
        let at = json::object([("file", string(&run.keys_at(file)))]);
        let (ended, receipt) = run.ended_row("file.keymap.check", &at);
        assert_eq!(ended, code, "{file}: {}", receipt.canonical());
    }

    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 1);
    run.enter("one");
    assert_eq!(field(&run.state(), "keymap"), Value::Null);
    let export = json::object([
        ("destination", string(&run.keys_at("safe.json"))),
        ("keymap", json::object([("digest", string(&digest)), ("revision", Value::Int(0))])),
    ]);
    for (row, args) in [
        ("file.keymap.export", export),
        ("file.keymap.check", json::object([("file", string(&run.keys_at("mine.json")))])),
    ] {
        assert_eq!(run.ended_row(row, &args).0, "KN5:input.row_not_built", "{row}");
    }
}

/// A set whose settings file could not be written stands in the journal and waits, under its own name, and comes in force
/// with the next try or the next start.
#[test]
fn a_set_of_keys_that_was_not_written_waits() {
    let (run, _) = scripted("keys-wait");
    run.put_keys("mine.json", "Mine", r#"{"key": "F8", "context": "global", "command": "display.frame.toggle"}"#);
    let checked = run.check_keys("mine.json");
    run.apply(&read_keys(&checked), Some(WriteStep::CreateDir)).unwrap_err();
    let waiting = field(&run.state(), "pending");
    let words = ["name", "source", "step"].map(|name| field(&waiting, name));
    assert_eq!(words, [string("Mine"), Value::Null, string("change")], "{}", waiting.canonical());
    assert_eq!((run.recorded(), run.f8()), (string("pending"), false));
    let folder = run.folder.clone();
    drop(run);
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.f8()), (string("pending"), false));
    run.apply(RETRY, None).unwrap();
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), true));
    run.press(UNDO);
    assert_eq!((run.recorded(), run.f8()), (string("in-use"), false));
}
