//! P4-02 through the host's C interface: a key hands over where the keyboard focus was and which preview was on the
//! screen, so the editor has its own preview and commit keys, and a posted key commits the preview it saw or nothing.
//! The bridge's C shim over the fake core; synthetic keys and frames, not a GPU run and not input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use c600_command::code;
use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const PREVIEW: &str = "Ctrl+Enter";
const COMMIT: &str = "Ctrl+Enter";
const IN_EDITOR: &str = "Ctrl+Shift+Enter";

fn text(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

/// A text a call sizes and writes as [`m6h_answer`] does.
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    call(ptr::null_mut(), 0, &mut size);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: String,
}

impl Run {
    fn open(name: &str) -> Run {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p4-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (assets, menu) =
            (text(checkout.join("assets")), text(checkout.join("research/jumbling/fixtures/wj-I_a.json")));
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: text(folder) };
        // SAFETY: a live handle, readable bytes and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
            run.ok(m6h_open_session(
                host,
                M6H_PUZZLE_JUMBLE_OFF,
                run.folder.as_ptr(),
                run.folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
        }
        run.settle();
        run
    }

    fn ok(&self, code: i32) {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let error = || read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) });
        assert_eq!(code, M6H_OK, "{}", error());
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    fn focus(&self, focus: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_focus(self.host, focus) });
    }

    fn draft(&self, word: &[i32]) {
        // SAFETY: a live handle and readable letters.
        self.ok(unsafe { m6h_set_draft_word(self.host, word.as_ptr(), word.len()) });
    }

    /// The route of a clicked button: previews the draft that adds the turn `letter`.
    fn click_preview(&self, letter: i32) {
        let args = format!(r#"{{"draft":{{"recipe":[{{"kind":"word","moves":[{letter}]}}]}}}}"#);
        let (row, mut job) = ("operation.preview", 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
    }

    fn down(&self, chord: &str, repeat: bool) -> u32 {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        self.ok(unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), u32::from(repeat), &mut key) });
        key.press
    }

    fn up(&self, chord: &str) {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_key_up(self.host, chord.as_ptr(), chord.len()) });
    }

    fn press(&self, chord: &str) -> u32 {
        let press = self.down(chord, false);
        self.up(chord);
        press
    }

    /// Posts a key-down and the key-up behind it.
    fn post(&self, chord: &str) -> u64 {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        self.ok(unsafe { m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
        self.up(chord);
        ticket
    }

    /// Polls until `ticket` is answered: its press.
    fn answered(&self, ticket: u64) -> u32 {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            let mut answer = M6hKeyAnswer::default();
            // SAFETY: a live handle and a writable answer.
            self.ok(unsafe { m6h_key_poll(self.host, &mut answer) });
            if answer.ticket == ticket {
                self.ok(answer.code);
                return answer.press;
            }
            assert_eq!(answer.ticket, 0, "the answers come in press order");
            assert!(Instant::now() < end, "the key is not answered");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Submits a frame, confirms it and reads the confirmation, which the host reports to the layer.
    fn show(&self) {
        let mut frame = M6hFrame::default();
        // SAFETY: a live handle and a writable row.
        self.ok(unsafe { m6h_frame(self.host, &mut frame) });
        self.fake().complete();
        let newest = self.fake().submitted.len() as u64;
        assert!(self.fake().show(newest), "the frame is confirmed");
        let mut rows = [M6hPresented::default(); 8];
        let mut count = 0;
        // SAFETY: a live handle, eight writable rows and a writable count.
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 8, &mut count) });
        assert_ne!(count, 0);
    }

    /// Each receipt after number `after`, as its row, outcome, code and message.
    fn receipts(&self, after: usize) -> Vec<[String; 4]> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_receipts(self.host, after as u64, &mut latest) });
        // SAFETY: a live handle; `read` gives the buffer its size.
        let answer = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        let answer = json::parse(answer.as_bytes()).expect("JSON");
        let field =
            |receipt: &Value, name: &str| receipt.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let list = answer.get("receipts").and_then(Value::as_array).expect("a list").to_vec();
        list.iter().map(|r| ["row", "outcome", "code", "message"].map(|name| field(r, name))).collect()
    }

    fn commits(&self) -> usize {
        self.receipts(0).iter().filter(|r| r[0] == "operation.execute" && r[1] == "committed").count()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// ADR-D03.32 on the host's keys: in the editor Ctrl+Enter previews and Ctrl+Shift+Enter commits, another text field
/// keeps both, and outside the text fields Ctrl+Enter commits. A key that stays down commits once, flagged as a repeat
/// or not, although the next preview is on the screen.
#[test]
fn the_editor_has_its_own_preview_and_commit_keys() {
    let run = Run::open("editor");
    run.draft(&[1, 2]);
    run.focus(M6H_FOCUS_EDITOR);
    assert_eq!(run.press(PREVIEW), M6H_PRESS_NONE);
    run.show();
    let before = run.receipts(0).len();
    assert_eq!(run.receipts(before - 1)[0][0], "operation.preview");

    run.focus(M6H_FOCUS_TEXT);
    for chord in [COMMIT, IN_EDITOR] {
        assert_eq!(run.press(chord), M6H_PRESS_NONE);
    }
    assert_eq!(run.receipts(0).len(), before, "a text field keeps the commit keys");

    run.focus(M6H_FOCUS_EDITOR);
    assert_eq!(run.down(IN_EDITOR, false), M6H_PRESS_OTHER);
    assert_eq!(run.commits(), 1);
    run.settle();
    run.click_preview(3);
    run.show();
    for repeat in [true, false, true] {
        assert_eq!(run.down(IN_EDITOR, repeat), M6H_PRESS_NONE);
    }
    assert_eq!(run.commits(), 1, "the key is still down");
    run.up(IN_EDITOR);

    for focus in [M6H_FOCUS_PUZZLE, M6H_FOCUS_VIEW, M6H_FOCUS_PANEL] {
        run.focus(focus);
        assert_eq!(run.press(IN_EDITOR), M6H_PRESS_NONE, "no commit key outside the editor");
    }
    assert_eq!(run.press(COMMIT), M6H_PRESS_OTHER);
    assert_eq!(run.commits(), 2);
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_set_focus(run.host, 5) }, M6H_E_INVALID_ARGUMENT);
}

/// A key posted before a frame showed the preview waits behind the key that makes it. When it is routed the preview is
/// on the screen: the key is refused with that reason and commits nothing, then or later. The next press commits.
#[test]
fn a_posted_key_commits_the_preview_it_saw_or_nothing() {
    for (focus, commit) in [(M6H_FOCUS_EDITOR, IN_EDITOR), (M6H_FOCUS_PUZZLE, COMMIT)] {
        let run = Run::open(if focus == M6H_FOCUS_EDITOR { "posted-editor" } else { "posted-view" });
        run.focus(focus);
        run.draft(&[1, 2]);
        // Outside the editor no key previews: Escape only goes ahead of the early key.
        let first = run.post(if focus == M6H_FOCUS_EDITOR { PREVIEW } else { "Escape" });
        let early = run.post(commit);
        assert_eq!(run.answered(first), M6H_PRESS_NONE);
        if focus == M6H_FOCUS_PUZZLE {
            // The click that previews drains the queue, so the early key is routed before the preview is made.
            run.click_preview(3);
        }
        run.show();
        assert_eq!(run.answered(early), M6H_PRESS_NONE, "{commit}");
        let refused: Vec<_> = run.receipts(0).into_iter().filter(|r| r[0] == "operation.execute").collect();
        let reason = match focus {
            M6H_FOCUS_EDITOR => "the key was pressed before this preview was shown",
            _ => "no presented preview",
        };
        assert_eq!(refused, [["operation.execute", "refused", code::NO_FRESH_PREVIEW, reason].map(str::to_owned)]);
        run.settle();
        run.show();
        assert_eq!(run.commits(), 0, "the early key is not kept");
        let late = run.post(commit);
        assert_eq!(run.answered(late), M6H_PRESS_OTHER);
        assert_eq!(run.commits(), 1);
    }
}
