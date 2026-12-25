//! K2's package C1 through the host's C interface, over the fake core: the overlay's life from the start to a write that
//! is undone, safe mode, a damaged file, live grip/tool interactions, and the check of the kernel's files and verified
//! menu/runtime inputs before a session or runtime opens. Every result is a synthetic fixture outcome, not a GPU run
//! and not input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

use std::io;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_overlay::kernel::{LIST, LIST_PART, RECORD};
use c600_overlay::{Overlay, WriteStep, FILE, VERSIONS};
use c600_render::FakeCore;
use c600_session::disk::{Disk, FsDisk};
use c600_shell_host::overlay::*;
use c600_shell_host::preload::load_exact;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};
use sample::{folder, FULL, PRODUCT};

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

    fn palette_keys(&self, row: &str) -> Vec<String> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_palette(self.host) });
        let palette = self.answer();
        let entry = field(&palette, "entries")
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry.get("row").and_then(Value::as_str) == Some(row))
            .cloned()
            .unwrap_or_else(|| panic!("no palette entry for {row}"));
        entry
            .get("keys")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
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
    std::fs::write(run.user().join(FILE), FULL).unwrap();
    assert_eq!(field(&run.open(0), "overlay"), Overlay::parse(FULL.as_bytes()).unwrap().json());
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
    assert_eq!(field(&dropped[0], "code"), string("not-built"));

    // A description that breaks its format is the window's fault, and the overlay stays as it was laid.
    // SAFETY: a live handle and readable bytes.
    assert_eq!(unsafe { m6h_overlay_lay(run.host, "{}".as_ptr(), 2) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(field(&run.state(), "digest"), field(&laid, "digest"));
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
    assert!(!run.palette_keys("display.frame.toggle").iter().any(|k| k == "F8"), "F8 was rolled back");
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
fn preview_compares_against_the_really_applied_state_after_tool_registration() {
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

    // Preview an empty overlay: it must report removal of the active F8 window binding.
    let empty = r#"{"format": "magic600-overlay", "version": 1}"#;
    let (code, _id) = run.preview(empty);
    run.ok(code);
    let preview = run.answer();
    let changes = field(&preview, "changes");
    let places: Vec<&str> =
        changes.as_array().unwrap().iter().filter_map(|c| c.get("place").and_then(Value::as_str)).collect();
    assert!(places.contains(&"keymap.global.F8"), "preview hid removal of active F8 binding: {places:?}");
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
const UNDO: &str = "Ctrl+Alt+KeyZ";
const REDO: &str = "Ctrl+Alt+KeyY";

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
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
    }

    /// Previews `request` and applies it, with `failing` as the write step that fails.
    fn apply(&self, request: &str, failing: Option<WriteStep>) -> Result<Value, String> {
        let (code, id) = self.preview(request);
        self.ok(code);
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        let hook = &mut |step| match Some(step) == failing {
            true => Err(io::Error::other("the write failed")),
            false => Ok(()),
        };
        commit_with_hook(host, id, hook).map(|()| self.answer()).map_err(|(_, message)| message)
    }

    fn refused(&self, request: &str, reason: &str) {
        assert_eq!(self.preview(request).0, M6H_E_HOST, "{request}");
        assert!(self.error().contains(reason), "{}", self.error());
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
    assert_eq!(run.recorded(), string("published"));
    assert_eq!(run.commit(id), M6H_E_HOST, "one press, one change");

    run.press(UNDO);
    let undone = run.state();
    assert_eq!((field(&undone, "recorded"), field(&undone, "fault")), (string("published"), Value::Null));
    assert_eq!((field(&undone, "applied/layout"), field(&undone, "applied/look")), (string("solve"), json::object([])));
    assert_eq!((Overlay::parse(&run.file().unwrap()), run.f8()), (Ok(Overlay::default()), false));
    assert_eq!(field(&run.state(), "applied"), Value::Null, "said once");
    run.press(REDO);
    assert_eq!(field(&run.state(), "applied/layout"), string("learn"));
    assert_eq!((Overlay::parse(&run.file().unwrap()), run.f8()), (Ok(file), true));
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
    let applied = run.apply(&bind("tool.mine.see"), None).unwrap();
    let keys = field(&applied, "keymap/bindings");
    assert_eq!(field(&keys.as_array().unwrap()[0], "command"), string("tool.mine.see"));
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
    assert_eq!((run.recorded(), run.f8()), (string("published"), true));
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
        assert!(failed.contains("not in your customisations yet"), "{step:?}: {failed}");
        let state = run.state();
        assert_eq!((field(&state, "recorded"), field(&state, "digest")), (string("pending"), before), "{step:?}");
        assert_eq!((run.file(), run.f8()), (None, false), "{step:?}");
        run.refused(F8, "apply it again or undo it first");
        run.refused(&density("compact"), "apply it again or undo it first");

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
        assert_eq!((run.recorded(), run.f8(), run.journal("one")), (string("published"), true, journal), "{step:?}");
    }

    // After the file is there the change is in use, whatever fails next.
    let (run, _) = scripted("c2-after-sync");
    let failed = run.apply(&studio(), Some(WriteStep::SyncOverlayDir)).unwrap_err();
    assert!(failed.contains("saved and are in use"), "{failed}");
    assert_eq!((run.recorded(), run.f8()), (string("published"), true));

    // The other way out of a waiting change: its undo, which needs no file.
    let (run, _) = scripted("c2-after-undo");
    run.apply(&studio(), Some(WriteStep::WriteOverlayTemp)).unwrap_err();
    run.press(UNDO);
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("published"), None, false));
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
    assert_eq!((run.recorded(), run.file(), run.f8()), (string("published"), file, true));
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
    assert_eq!((field(&state, "recorded"), field(&state, "applied")), (string("pending"), Value::Null));
    assert!(field(&state, "fault").as_str().unwrap().contains("changed after this preview was made"));
    assert_eq!(run.file(), Some(FULL.as_bytes().to_vec()));
    assert!(run.apply(RETRY, None).unwrap_err().contains("changed after this preview was made"));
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
    assert_eq!((field(&state, "file"), field(&state, "recorded")), (string("safe-mode"), Value::Null));
    run.refused(&density("default"), "safe mode does not change your customisations");
    run.refused(RETRY, "no change waits to be applied again");
    run.press(UNDO);
    run.press(REDO);
    assert_eq!((run.state(), run.journal("one"), run.file(), run.f8()), (state, journal, file.clone(), false));
    drop(run);

    // The next ordinary start still has the waiting change.
    let run = Run::again(&folder, 0);
    run.enter("one");
    assert_eq!((run.recorded(), run.file()), (string("pending"), file));
}
