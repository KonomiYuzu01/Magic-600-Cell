//! K2's package C1 through the host's C interface, over the fake core: the overlay's life from the start to a write that
//! is undone, safe mode, a damaged file, and the check of the kernel's files before a session opens. Every result is a
//! synthetic fixture outcome, not a GPU run and not input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

use std::path::{Path, PathBuf};
use std::ptr;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_overlay::kernel::{LIST, LIST_PART, PARTS, RECORD};
use c600_overlay::{Overlay, FILE, LAST};
use c600_render::FakeCore;
use c600_shell_host::overlay::*;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};
use sample::{folder, FULL, PRODUCT};

/// An overlay whose one binding gives undo a second key.
const F8: &str = r#"{"format": "magic600-overlay", "version": 1,
  "keymap": [{"key": "F8", "context": "global", "command": "session.undo"}]}"#;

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
}

impl Run {
    /// A host on the fake core over `assets`, with no session.
    fn create(name: &str, assets: &Path) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(assets);
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: folder(name) };
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        run
    }

    fn user(&self) -> PathBuf {
        self.folder.join("user")
    }

    fn session(&self) -> i32 {
        let (folder, menu) = (self.folder.join("session"), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        let (folder, menu) = (path(&folder), path(&menu));
        // SAFETY: a live handle and readable bytes.
        let code = unsafe {
            m6h_open_session(
                self.host,
                M6H_PUZZLE_JUMBLE_OFF,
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

    /// The engine revision after the key.
    fn press(&self, chord: &str) -> u64 {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        self.settle();
        key.engine_revision
    }

    fn error(&self) -> String {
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

    fn preview(&self, overlay: &str) -> (i32, u64) {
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

#[test]
fn a_write_is_previewed_confirmed_and_undone_and_the_open_session_follows() {
    let run = Run::create("c1-write", &checkout().join("assets"));
    assert_eq!(field(&run.state(), "file"), string("not-open"));
    assert_eq!(field(&run.open(0), "file"), string("none"));
    run.ok(run.session());
    let shipped = run.lay();
    assert_eq!(field(&shipped, "keymap/bindings"), Value::Array(vec![]));
    assert_eq!((run.press("KeyJ"), run.press("F8")), (2, 2), "F8 does nothing yet");

    let (code, id) = run.preview(F8);
    run.ok(code);
    let preview = run.answer();
    let changes = field(&preview, "changes");
    assert_eq!(changes.as_array().unwrap().len(), 1);
    assert_eq!(field(&changes.as_array().unwrap()[0], "place"), string("keymap.global.F8"));
    assert_eq!((run.press("F8"), run.user().exists()), (2, false), "a preview takes no effect");

    run.ok(run.commit(id));
    let laid = run.answer();
    assert_eq!(field(&laid, "digest"), field(&preview, "digest"));
    assert_eq!(field(&run.state(), "digest"), field(&laid, "digest"));
    assert_eq!(run.press("F8"), 3, "the open session has the key");
    assert_eq!(run.commit(id), M6H_E_HOST, "a preview is used once");
    assert!(run.user().join(FILE).is_file() && run.user().join(LAST).is_file());

    let (code, id) = run.undo();
    run.ok(code);
    run.ok(run.commit(id));
    assert_eq!(field(&run.answer(), "digest"), field(&shipped, "digest"));
    assert_eq!((run.press("KeyJ"), run.press("F8")), (4, 4), "the key is gone again");
}

#[test]
fn a_session_opens_with_the_overlays_keys_and_in_safe_mode_without_them() {
    for (safe_mode, after) in [(0, 3), (1, 2)] {
        let run = Run::create("c1-start", &checkout().join("assets"));
        std::fs::create_dir(run.user()).unwrap();
        std::fs::write(run.user().join(FILE), F8).unwrap();
        let state = run.open(safe_mode);
        assert_eq!(field(&state, "safe_mode"), Value::Bool(safe_mode == 1));
        assert_eq!((field(&state, "line"), field(&run.state(), "safe_mode")), (Value::Null, field(&state, "safe_mode")));
        run.lay();
        run.ok(run.session());
        assert_eq!((run.press("KeyJ"), run.press("F8")), (2, after));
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
    run.lay();
    run.ok(run.session());
    assert_eq!((run.press("KeyJ"), run.press("F8")), (2, 2));
    // The same fault in a preview is refused with its place, and nothing is written.
    assert_eq!(run.preview(&F8.replace("\"F8\"", "8")).0, M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.error(), "the overlay: line 2, column 22, keymap[0].key: expected a text");
    assert!(!run.user().join(FILE).exists());
}

#[test]
fn the_window_gets_documents_that_its_own_readers_read() {
    let run = Run::create("c1-answer", &checkout().join("assets"));
    std::fs::create_dir(run.user()).unwrap();
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    assert_eq!(field(&run.open(0), "overlay"), Overlay::parse(FULL.as_bytes()).unwrap().json());
    let laid = run.lay();
    assert_eq!(field(&laid, "layouts/format"), string("magic600-design-workspaces"));
    assert_eq!(field(&laid, "layouts/workspaces").as_array().unwrap().len(), 3);
    assert_eq!(field(&laid, "keymap/format"), string("magic600-design-keymap"));
    assert_eq!(field(&laid, "keymap/radials"), json::object([]));
    assert_eq!(field(&laid, "keymap/bindings").as_array().unwrap().len(), 3);
    assert_eq!(field(&laid, "look/override.atlas.state.stale".split('/').next().unwrap()), field(&laid, "look"));
    assert_eq!(field(&laid, "look").get("override.atlas.state.stale"), Some(&string("0.7 0.12 80")));
    assert_eq!(field(&laid, "dropped").as_array().unwrap().len(), 1);
    // A description that breaks its format is the window's fault, and the overlay stays as it was laid.
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6h_overlay_lay(run.host, "{}".as_ptr(), 2) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(field(&run.state(), "digest"), field(&laid, "digest"));
}

/// A build's folder with the model's files and one file for each other part, listed as the build lists them.
fn built(name: &str) -> PathBuf {
    let build = folder(name);
    let mut files: Vec<(&str, String)> = vec![];
    for part in PARTS.into_iter().filter(|part| *part != "model files") {
        let name = format!("{}.bin", part.replace(' ', "-"));
        std::fs::write(build.join(&name), part).unwrap();
        files.push((part, name));
    }
    std::fs::create_dir(build.join("assets")).unwrap();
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
fn a_session_opens_only_on_the_kernel_files_that_were_built() {
    let build = built("c1-build-files");
    let run = Run::create("c1-kernel-good", &build.join("assets"));
    run.ok(run.session());
    assert_eq!(field(&run.state(), "kernel"), json::object([("state", string("checked")), ("part", Value::Null)]));
    drop(run);

    std::fs::write(build.join("engine.bin"), "enginf").unwrap();
    let run = Run::create("c1-kernel-bad", &build.join("assets"));
    for _ in 0..2 {
        assert_eq!(run.session(), M6H_E_SESSION);
        assert_eq!(
            run.error(),
            "m6h:kernel.changed: no session opens, because a file of the program changed (engine): engine.bin is not \
             the file that was built"
        );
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
fn a_failed_commit_rolls_back_the_open_sessions_keys_and_digest() {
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
    assert_eq!(field(&run.state(), "digest"), field(&shipped, "digest"));
    assert_eq!((run.press("KeyJ"), run.press("F8")), (2, 2), "F8 was rolled back");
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
    let record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    std::fs::write(build.join(RECORD), record.replace("c9-product-", "c9-product-0000000000000000-")).unwrap();
    let run = Run::create("c1-kernel-id", &build.join("assets"));
    assert_eq!(run.session(), M6H_E_SESSION);
    assert!(run.error().contains("list of kernel files"), "{}", run.error());
    assert_eq!(field(&run.state(), "kernel/part"), string("list of kernel files"));
    let _ = std::fs::remove_dir_all(&build);
}
