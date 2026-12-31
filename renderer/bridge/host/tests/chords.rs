//! P4-02 through the host's C interface: a key hands over where the keyboard focus was and which preview was on the
//! screen, so the editor has its own preview and commit keys, and a posted key commits the preview it saw or nothing.
//! The bridge's C shim over the fake core; synthetic keys and frames, not a GPU run and not input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use c600_command::{code, SETTLE_DRAFT};
use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::preview::m6h_preview_bind;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::*;
use common::previews::{poses, submit_panes, transform};
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const PREVIEW: &str = "Ctrl+Enter";
const COMMIT: &str = "Ctrl+Enter";
const IN_EDITOR: &str = "Ctrl+Shift+Enter";
/// The pane flag of the state after a preview.
const AFTER: u32 = 2;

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
        let mut table = functions();
        table.frame_submit_panes = submit_panes;
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: text(folder) };
        // SAFETY: a live handle, readable bytes and 16 readable floats.
        unsafe {
            run.ok(m6h_preview_bind(host, Some(poses), Some(transform)));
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
        self.key(chord, repeat).press
    }

    fn key(&self, chord: &str, repeat: bool) -> M6hKey {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        self.ok(unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), u32::from(repeat), &mut key) });
        key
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

    /// The facts of a press made now.
    fn facts(&self) -> M6hPressFacts {
        let mut facts = M6hPressFacts::default();
        // SAFETY: a live handle and a writable row.
        self.ok(unsafe { m6h_press_facts(self.host, &mut facts) });
        facts
    }

    /// Posts a key-down that was pressed with `facts`: the call's code and the ticket.
    fn send(&self, chord: &str, facts: &M6hPressFacts) -> (i32, u64) {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes, a readable row and a writable ticket.
        let code = unsafe { m6h_key_post_as(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, facts, &mut ticket) };
        (code, ticket)
    }

    /// Posts a key that the window held back since it was pressed with `facts`, and the key-up behind it: its press.
    fn held_back(&self, chord: &str, facts: &M6hPressFacts) -> u32 {
        let (code, ticket) = self.send(chord, facts);
        self.ok(code);
        self.up(chord);
        self.answered(ticket)
    }

    /// Polls until `ticket` is answered: its press.
    fn answered(&self, ticket: u64) -> u32 {
        self.polled(ticket).press
    }

    fn polled(&self, ticket: u64) -> M6hKeyAnswer {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            let mut answer = M6hKeyAnswer::default();
            // SAFETY: a live handle and a writable answer.
            self.ok(unsafe { m6h_key_poll(self.host, &mut answer) });
            if answer.ticket == ticket {
                self.ok(answer.code);
                return answer;
            }
            assert_eq!(answer.ticket, 0, "the answers come in press order");
            assert!(Instant::now() < end, "the key is not answered");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Submits a frame, confirms it and reads the confirmation, which the host reports to the layer. The frame draws the
    /// preview's pane if there is a preview.
    fn show(&self) {
        let mut frame = M6hFrame::default();
        // SAFETY: a live handle and a writable row. The flag is refused, and stays off, while there is no preview.
        unsafe {
            self.ok(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
            let _ = m6h_set_pane_flags(self.host, 0, AFTER);
            self.ok(m6h_frame(self.host, &mut frame));
        }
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
    run.draft(&[1]);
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
        run.draft(&[1]);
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

/// The window holds a commit key back behind a running sweep, and meanwhile another preview comes up: the key keeps the
/// preview of its press and is refused. While that preview is still there, the key commits it, once.
#[test]
fn a_key_held_back_by_the_window_keeps_the_facts_of_its_press() {
    for (focus, commit) in [(M6H_FOCUS_EDITOR, IN_EDITOR), (M6H_FOCUS_PUZZLE, COMMIT)] {
        let run = Run::open(if focus == M6H_FOCUS_EDITOR { "held-editor" } else { "held-view" });
        run.focus(focus);
        let nothing = run.facts();
        assert_eq!(nothing, M6hPressFacts { place: focus, route: M6H_ROUTE_PREPARE, ..Default::default() });
        run.click_preview(3);
        run.show();
        let first = run.facts();
        assert_eq!((first.place, first.screen), (focus, M6H_SCREEN_PREVIEW));
        run.click_preview(5);
        run.show();
        // A preview that replaced a shown one can be committed by a press after 250 ms (ADR-D01.9).
        std::thread::sleep(Duration::from_millis(300));
        let second = run.facts();
        assert_ne!(second.preview, first.preview);

        for early in [nothing, first] {
            let before = run.receipts(0).len();
            assert_eq!(run.held_back(commit, &early), M6H_PRESS_NONE, "{commit} saw {early:?}");
            let reason = "the key was pressed before this preview was shown";
            let refused = ["operation.execute", "refused", code::NO_FRESH_PREVIEW, reason].map(str::to_owned);
            assert_eq!(run.receipts(before), [refused]);
        }
        assert_eq!(run.commits(), 0);

        assert_eq!(run.held_back(commit, &second), M6H_PRESS_OTHER);
        assert_eq!(run.held_back(commit, &second), M6H_PRESS_NONE);
        assert_eq!(run.commits(), 1, "the preview is committed once");
    }
}

/// A key means what it meant where it was pressed, although the focus moved while the window held it back.
#[test]
fn a_key_held_back_by_the_window_acts_where_it_was_pressed() {
    let run = Run::open("moved");
    run.draft(&[1]);
    run.click_preview(3);
    run.show();
    let outside = run.facts();
    run.focus(M6H_FOCUS_EDITOR);
    let editor = run.facts();
    assert_eq!((editor.place, editor.preview), (M6H_FOCUS_EDITOR, outside.preview));

    // The editor's commit key, and its preview key, while the puzzle has the focus.
    run.focus(M6H_FOCUS_PUZZLE);
    assert_eq!(run.held_back(IN_EDITOR, &editor), M6H_PRESS_OTHER);
    assert_eq!(run.commits(), 1);
    run.settle();
    run.show();
    let before = run.receipts(0).len();
    assert_eq!(run.held_back(PREVIEW, &M6hPressFacts { screen: M6H_SCREEN_NOTHING, ..editor }), M6H_PRESS_NONE);
    let rows: Vec<_> = run.receipts(before).into_iter().map(|r| r[0].clone()).collect();
    assert_eq!(rows, ["operation.preview"], "the editor's Ctrl+Enter previews");
    run.show();

    // The puzzle's commit key while the editor has the focus.
    let outside = run.facts();
    assert_eq!((outside.place, outside.screen), (M6H_FOCUS_PUZZLE, M6H_SCREEN_PREVIEW));
    run.focus(M6H_FOCUS_EDITOR);
    assert_eq!(run.held_back(COMMIT, &outside), M6H_PRESS_OTHER);
    assert_eq!(run.commits(), 2);

    // The editor still has the focus: the next key pressed there is its own.
    run.settle();
    run.show();
    let before = run.receipts(0).len();
    assert_eq!(run.press("KeyJ"), M6H_PRESS_NONE);
    assert_eq!(run.receipts(before).len(), 0, "the editor keeps its typing");
}

/// ADR-D01.9 for a key that waits: a preview that replaced a shown one can be committed 250 ms after it came up, and
/// what counts is the time of the press. A press inside that time commits nothing, however late it is routed; one after
/// it commits, unless a newer preview has come up since.
#[test]
fn a_press_before_the_preview_had_its_time_commits_nothing_later() {
    for (focus, commit) in [(M6H_FOCUS_EDITOR, IN_EDITOR), (M6H_FOCUS_PUZZLE, COMMIT)] {
        let run = Run::open(if focus == M6H_FOCUS_EDITOR { "time-editor" } else { "time-view" });
        run.focus(focus);
        run.click_preview(3);
        run.show();
        // A slow machine can let the 250 ms pass before it looks: then another preview comes up and is looked at.
        let early = (0..20).find_map(|round| {
            run.click_preview([5, 3][round % 2]);
            let since = Instant::now();
            run.show();
            let facts = run.facts();
            (since.elapsed() < SETTLE_DRAFT || facts.screen == M6H_SCREEN_SETTLING).then_some(facts)
        });
        let early = early.expect("a machine that looks within 250 ms once in 20 times");
        std::thread::sleep(Duration::from_millis(300));
        let settled = run.facts();
        assert_eq!((early.place, early.preview), (settled.place, settled.preview));
        assert_eq!((early.screen, settled.screen), (M6H_SCREEN_SETTLING, M6H_SCREEN_PREVIEW));

        let before = run.receipts(0).len();
        assert_eq!(run.held_back(commit, &early), M6H_PRESS_NONE);
        let reason = "the key was pressed before this preview had been shown for its time (ADR-D01.9)";
        let refused = ["operation.execute", "refused", code::PREVIEW_SETTLING, reason].map(str::to_owned);
        assert_eq!(run.receipts(before), [refused]);
        assert_eq!(run.commits(), 0);

        // A newer preview, before a frame shows it and after.
        run.click_preview(7);
        for (shown, refusal) in [(false, code::PREVIEW_REPLACED), (true, code::NO_FRESH_PREVIEW)] {
            if shown {
                run.show();
                std::thread::sleep(Duration::from_millis(300));
            }
            let before = run.receipts(0).len();
            assert_eq!(run.held_back(commit, &settled), M6H_PRESS_NONE);
            let told: Vec<_> = run.receipts(before).into_iter().map(|r| [r[0].clone(), r[2].clone()]).collect();
            assert_eq!(told, [["operation.execute", refusal].map(str::to_owned)], "shown: {shown}");
        }
        assert_eq!(run.commits(), 0);
        assert_eq!(run.held_back(commit, &run.facts()), M6H_PRESS_OTHER);
        assert_eq!(run.commits(), 1);
    }
}

/// A preview that is not to be committed yet can be cancelled all the same.
#[test]
fn a_preview_inside_its_time_can_be_cancelled() {
    let run = Run::open("time-cancel");
    run.click_preview(3);
    run.show();
    run.click_preview(5);
    run.show();
    let before = run.receipts(0).len();
    run.held_back("Ctrl+Shift+Backspace", &run.facts());
    let told: Vec<_> = run.receipts(before).into_iter().map(|r| [r[0].clone(), r[2].clone()]).collect();
    assert_eq!(told, [["operation.preview.cancel", ""].map(str::to_owned)]);
    assert_eq!(run.facts().screen, M6H_SCREEN_NOTHING);
    run.show();
    assert_eq!(run.facts().screen, M6H_SCREEN_NOTHING, "the preview is gone");
}

/// A key that the window held back is routed by the place of its press, and what the keys pressed since then hold stays:
/// a group that is open takes its second key, and a key that is still down repeats.
#[test]
fn a_key_of_an_old_place_leaves_the_open_group_and_the_held_keys() {
    let run = Run::open("open-group");
    let rows = |before: usize| run.receipts(before).into_iter().map(|r| r[0].clone()).collect::<Vec<_>>();
    run.focus(M6H_FOCUS_EDITOR);
    let editor = run.facts();
    run.focus(M6H_FOCUS_PUZZLE);
    run.down("ArrowLeft", false);
    run.press("Ctrl+KeyG");
    let before = run.receipts(0).len();
    assert_eq!(run.held_back("KeyA", &editor), M6H_PRESS_NONE);
    assert_eq!(rows(before), [""; 0], "the editor keeps its typing");
    run.press("KeyF");
    run.down("ArrowLeft", true);
    assert_eq!(rows(before), ["display.frame.toggle", "camera.rotate"]);
}

/// Facts that no press has are refused, and no key is posted.
#[test]
fn facts_out_of_range_post_no_key() {
    let run = Run::open("facts");
    for facts in [
        M6hPressFacts { place: M6H_FOCUS_PANEL + 1, ..Default::default() },
        M6hPressFacts { screen: M6H_SCREEN_SETTLING + 1, ..Default::default() },
        M6hPressFacts { route: M6H_ROUTE_DRAFT, ..Default::default() },
        M6hPressFacts { route: M6H_ROUTE_DRAFT + M6H_ROUTE_CLEANUP + 1, ..Default::default() },
    ] {
        assert_eq!(run.send(COMMIT, &facts), (M6H_E_INVALID_ARGUMENT, 0), "{facts:?}");
    }
    let mut ticket = 0;
    // SAFETY: a live handle and readable bytes; a null row is refused, not read.
    let code =
        unsafe { m6h_key_post_as(run.host, COMMIT.as_ptr(), COMMIT.len(), 0, 0, 0, 0, ptr::null(), &mut ticket) };
    assert_eq!((code, ticket), (M6H_E_INVALID_ARGUMENT, 0));
    // SAFETY: a live handle; a null row is refused, not written.
    assert_eq!(unsafe { m6h_press_facts(run.host, ptr::null_mut()) }, M6H_E_INVALID_ARGUMENT);
    for place in [M6H_FOCUS_PUZZLE, M6H_FOCUS_TEXT, M6H_FOCUS_EDITOR, M6H_FOCUS_VIEW, M6H_FOCUS_PANEL] {
        run.focus(place);
        assert_eq!(run.facts(), M6hPressFacts { place, route: M6H_ROUTE_PREPARE, ..Default::default() });
        assert_eq!(run.held_back("Escape", &run.facts()), M6H_PRESS_NONE);
    }
}

// ----- K2, the draft route: where a turn goes

/// The three phases of the draft, in their order.
const PHASES: [&str; 3] = ["Prepare", "Core", "Cleanup"];

/// Where a solve stands: its puzzle's digest and how many parts each phase of its draft holds, one for each turn that a key
/// appended.
type Stand = (String, [usize; 3]);

impl Run {
    /// Runs `row` as a button or the palette does: its receipt's outcome, code and message.
    fn row(&self, row: &str, args: &str) -> [String; 3] {
        let (before, mut job) = (self.receipts(0).len(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let told = self.receipts(before).into_iter().rfind(|receipt| receipt[0] == row).expect("a receipt");
        [1, 2, 3].map(|at| told[at].clone())
    }

    /// [`Run::row`] of a row that must run.
    fn runs(&self, row: &str, args: &str) {
        let [outcome, code, message] = self.row(row, args);
        assert!(["committed", "no_effect"].contains(&outcome.as_str()), "{row} {args}: {outcome} {code} {message}");
    }

    fn to_draft(&self) {
        self.runs("input.destination.set", r#"{"destination":"draft"}"#);
    }

    fn to_live(&self) {
        self.runs("input.destination.set", r#"{"destination":"live"}"#);
    }

    fn phase(&self, phase: &str) {
        self.runs("operation.phase.select", &format!(r#"{{"phase":"{phase}"}}"#));
    }

    /// The answer of the reading `read`.
    fn reading(&self, read: &str) -> Value {
        self.answer(&format!(r#"{{"read":"{read}"}}"#))
    }

    /// The answer of a read that the window writes with its fields.
    fn answer(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) });
        // SAFETY: a live handle; `read` gives the buffer its size.
        let answer = crate::read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(answer.as_bytes()).expect("JSON")
    }

    /// The shown route: the destination and the active phase.
    fn route(&self) -> [String; 2] {
        let answer = self.reading("input.route");
        let word = |name: &str| answer.get("value").and_then(|value| value.get(name)).and_then(Value::as_str);
        ["destination", "phase"].map(|name| word(name).unwrap_or_default().to_owned())
    }

    fn stands(&self) -> Stand {
        let answer = self.reading("draft.phases");
        let digest = answer.get("revision").and_then(|revision| revision.get("digest")).and_then(Value::as_str);
        let phases =
            answer.get("value").and_then(|value| value.get("phases")).and_then(Value::as_array).expect("phases");
        let parts = |at: usize| phases[at].get("parts").and_then(Value::as_array).map_or(usize::MAX, <[Value]>::len);
        (digest.expect("a digest").to_owned(), [parts(0), parts(1), parts(2)])
    }

    /// Posts `chord` as the window does, with the facts of a press made now, and waits for its answer.
    fn window(&self, chord: &str) -> u32 {
        self.held_back(chord, &self.facts())
    }

    /// The last receipt's row, outcome and message.
    fn last(&self) -> [String; 3] {
        let last = self.receipts(0).pop().expect("a receipt");
        [last[0].clone(), last[1].clone(), last[3].clone()]
    }
}

/// Never 1 and 2: in the draft a turn reaches the live puzzle, or in live it lands in the draft. Every entrance of the
/// host asks the same place: a key routed at once, a posted key, and a key or a click that brings the facts of its press.
#[test]
fn every_entrance_asks_where_a_turn_goes() {
    let run = Run::open("entrances");
    let entrances: [(&str, &dyn Fn(&str) -> u32); 3] = [
        ("routed at once", &|chord| run.press(chord)),
        ("posted", &|chord| run.answered(run.post(chord))),
        ("with its facts", &|chord| run.window(chord)),
    ];
    for (name, turn) in entrances {
        for chord in ["KeyJ", "Shift+KeyK"] {
            run.to_live();
            let (live, draft) = run.stands();
            turn(chord);
            let now = run.stands();
            assert!(now.0 != live && now.1 == draft, "{name}, {chord}: a live turn turns the puzzle and nothing else");

            run.to_draft();
            for (at, phase) in PHASES.into_iter().enumerate() {
                run.phase(phase);
                let (live, mut draft) = run.stands();
                turn(chord);
                draft[at] += 1;
                assert_eq!(run.stands(), (live, draft), "{name}, {chord}: a turn of the draft joins {phase} alone");
            }
        }
    }
}

/// Never 1, in the frame of the switch: keys that wait when the switch is pressed were pressed before it, and keys that
/// are posted behind it come after it. No answer is polled in between.
#[test]
fn a_switch_parts_the_waiting_keys_where_it_was_pressed() {
    let run = Run::open("frame");
    let (start, none) = run.stands();
    assert_eq!(none, [0; 3]);
    let before = [run.post("KeyJ"), run.post("KeyK")];
    run.to_draft();
    let behind = [run.post("KeyL"), run.post("KeyJ"), run.post("KeyK")];
    for ticket in before {
        assert_eq!(run.answered(ticket), M6H_PRESS_COMMITTED);
    }
    for ticket in behind {
        assert_eq!(run.answered(ticket), M6H_PRESS_NONE);
    }
    let (turned, draft) = run.stands();
    assert!(turned != start && draft == [3, 0, 0], "{draft:?}");
    let last = [run.post("KeyL"), run.post("KeyL")];
    run.to_live();
    let live = run.post("KeyJ");
    assert_eq!(last.map(|ticket| run.answered(ticket)), [M6H_PRESS_NONE; 2]);
    assert_eq!(run.answered(live), M6H_PRESS_COMMITTED);
    let (now, draft) = run.stands();
    assert!(now != turned && draft == [5, 0, 0], "{draft:?}");
}

/// Never 1: a held key turns the other place after a switch, whether the platform flags its repeats or not. The key turns
/// again only once it was let go.
#[test]
fn a_switch_lets_the_held_keys_go() {
    let run = Run::open("held-route");
    for (first, second) in [("draft", "live"), ("live", "draft")] {
        let to = |destination: &str| if destination == "draft" { run.to_draft() } else { run.to_live() };
        to(first);
        run.down("KeyJ", false);
        to(second);
        let before = run.stands();
        for repeat in [true, false, true] {
            assert_eq!(run.down("KeyJ", repeat), M6H_PRESS_NONE);
        }
        assert_eq!(run.stands(), before, "{first} to {second}: a held key turned");
        run.up("KeyJ");
        run.press("KeyJ");
        assert_ne!(run.stands(), before, "the next press turns");
    }
    // The phase is part of where a turn goes.
    run.to_draft();
    run.down("KeyJ", false);
    run.phase("Cleanup");
    let before = run.stands();
    run.down("KeyJ", false);
    assert_eq!(run.stands(), before);
}

/// Never 1, 2 and 4: a press that waited, as a click does for its pick, goes to another place or phase than the one that
/// it was made in. It turns nothing, and its receipt says why.
#[test]
fn a_press_goes_where_the_window_showed_or_nowhere() {
    let run = Run::open("old-route");
    let live = run.facts();
    run.to_draft();
    let prepare = run.facts();
    run.phase("Core");
    let core = run.facts();
    let refused = |facts: &M6hPressFacts, row: &str, words: &str| {
        let before = run.stands();
        run.held_back("KeyJ", facts);
        assert_eq!(run.stands(), before, "{words}");
        assert_eq!(run.last(), [row, "refused", words].map(str::to_owned));
    };
    let append = "operation.phase.append_twist";
    refused(&live, append, "the key was pressed while turns went to the puzzle, and they go to Core of the draft now");
    refused(
        &prepare,
        append,
        "the key was pressed while turns went to Prepare of the draft, and they go to Core of the draft now",
    );
    run.held_back("KeyJ", &core);
    assert_eq!(run.stands().1, [0, 1, 0]);
    run.to_live();
    refused(
        &core,
        "twist.apply",
        "the key was pressed while turns went to Core of the draft, and they go to the puzzle now",
    );
    // In live the phase says nothing of a turn, and a key that turns nothing is no turn.
    run.phase("Cleanup");
    assert_eq!(run.held_back("KeyJ", &live), M6H_PRESS_COMMITTED);
    assert_eq!(run.held_back("Ctrl+KeyZ", &core), M6H_PRESS_OTHER);
}

/// Never 3: the shown route is another than the one the next key takes. A refused switch leaves both as they were.
#[test]
fn the_shown_route_is_the_one_the_next_key_takes() {
    let run = Run::open("shown");
    let agrees = |told: [&str; 2]| {
        assert_eq!(run.route(), told.map(str::to_owned));
        let (live, mut draft) = run.stands();
        run.window("KeyK");
        let now = run.stands();
        match told[0] {
            "live" => assert!(now.0 != live && now.1 == draft, "{told:?}"),
            _ => {
                draft[PHASES.iter().position(|phase| *phase == told[1]).unwrap()] += 1;
                assert_eq!(now, (live, draft), "{told:?}");
            }
        }
        assert_eq!(run.route(), told.map(str::to_owned), "a turn does not move the route");
    };
    agrees(["live", "Prepare"]);
    run.phase("Cleanup");
    agrees(["live", "Cleanup"]);
    run.to_draft();
    agrees(["draft", "Cleanup"]);
    run.runs("input.destination.set", r#"{"destination":"draft","phase":"Core"}"#);
    agrees(["draft", "Core"]);
    for (row, args) in [
        ("input.destination.set", "{}"),
        ("input.destination.set", r#"{"destination":"direct"}"#),
        ("input.destination.set", r#"{"destination":"live","phase":"core"}"#),
        ("input.destination.set", r#"{"destination":"live","cap":3}"#),
        ("operation.phase.select", "{}"),
        ("operation.phase.select", r#"{"phase":"Middle"}"#),
        ("operation.phase.select", r#"{"phase":2}"#),
    ] {
        let [outcome, code, message] = run.row(row, args);
        assert_eq!((outcome.as_str(), code.as_str()), ("refused", code::ARGUMENT_FORM), "{row} {args}: {message}");
        agrees(["draft", "Core"]);
    }
    run.to_live();
    agrees(["live", "Core"]);
}

/// The switch is the window's and not the solve's: neither history has a step of it, and no revision moves.
#[test]
fn the_route_leaves_nothing_in_the_solve() {
    let run = Run::open("nothing");
    run.press("KeyJ");
    let stands = || {
        let reading = run.reading("draft.phases");
        (reading.get("revision").cloned(), reading.get("value").cloned())
    };
    let before = stands();
    run.to_draft();
    run.phase("Core");
    run.to_live();
    assert_eq!(stands(), before);
    run.to_draft();
    assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER, "the newest step is still the turn");
    assert_eq!(run.route(), ["draft", "Core"].map(str::to_owned), "and an undo moves no route");
}

/// Never 4 and 5: Jumble comes on and the draft route stays. The route is live from the same command on, the draft cannot
/// be chosen while Jumble is on, and the layer's words say why.
#[test]
fn jumble_takes_the_route_back_to_live() {
    let run = Run::open("jumble-route");
    run.to_draft();
    run.phase("Core");
    let drafting = run.facts();
    run.down("KeyJ", false);
    assert_eq!(run.stands().1, [0, 1, 0]);
    let revision = || run.reading("draft.phases").get("revision").expect("a revision").canonical();
    run.runs("jumble.on", &format!(r#"{{"revision":{}}}"#, revision()));
    assert_eq!(run.route(), ["live", "Core"].map(str::to_owned));
    let turned = |before: String| (before != revision(), run.stands().1);
    let before = revision();
    run.down("KeyJ", true);
    run.held_back("KeyK", &drafting);
    assert_eq!(turned(before), (false, [0, 1, 0]), "neither the held key nor the one of the draft turns the puzzle");
    let before = revision();
    assert_eq!(run.window("KeyK"), M6H_PRESS_COMMITTED);
    assert_eq!(turned(before), (true, [0, 1, 0]));
    let [outcome, code, message] = run.row("input.destination.set", r#"{"destination":"draft"}"#);
    let words = "the retained workflow needs Jumble off";
    assert_eq!([&*outcome, &*code, &*message], ["refused", code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, words]);
    assert_eq!(run.route(), ["live", "Core"].map(str::to_owned));
    // Undone, Jumble is off again, and the route waits for the solver.
    run.press("Ctrl+KeyZ");
    run.press("Ctrl+KeyZ");
    assert_eq!(run.route(), ["live", "Core"].map(str::to_owned));
    run.to_draft();
    run.window("KeyK");
    assert_eq!(run.stands().1, [0, 2, 0]);
}

/// Never 6: a lock keeps a turn out of the draft. The draft may hold what may not be committed: the preview tells it, and
/// the commit refuses it.
#[test]
fn a_lock_stops_the_commit_and_not_the_draft() {
    let run = Run::open("lock");
    let every: Vec<_> = (0..35).map(|orbit| orbit.to_string()).collect();
    run.runs("protection.orbit.set", &format!(r#"{{"orbits":[{}]}}"#, every.join(",")));
    let (live, _) = run.stands();
    assert_eq!(run.press("KeyJ"), M6H_PRESS_REFUSED, "the lock holds in live");
    run.to_draft();
    run.window("KeyJ");
    assert_eq!(run.stands(), (live.clone(), [1, 0, 0]));
    run.row("operation.preview", r#"{"draft":{"record":"solving/draft"}}"#);
    run.settle();
    run.show();
    let shown = run.facts().preview;
    run.row("operation.execute", &format!(r#"{{"preview":{shown}}}"#));
    assert_eq!(run.stands(), (live, [1, 0, 0]), "nothing of it reaches the puzzle: {:?}", run.last());
    assert_eq!(run.commits(), 0);
}

/// Never 8: something is appended without a turning key of the solver. What is typed into a field stays there, in every
/// place that takes text, and a turn joins no scramble.
#[test]
fn nothing_typed_and_no_scramble_takes_a_turn() {
    let run = Run::open("typed");
    run.to_draft();
    let before = run.stands();
    for place in [M6H_FOCUS_TEXT, M6H_FOCUS_EDITOR] {
        run.focus(place);
        run.press("KeyJ");
        run.window("Shift+KeyK");
        run.answered(run.post("KeyL"));
        assert_eq!(run.stands(), before);
    }
    run.focus(M6H_FOCUS_PUZZLE);
    run.runs("session.scramble", r#"{"seed":7,"length":10000,"phase":"Prepare"}"#);
    let before = run.stands();
    for phase in PHASES {
        run.phase(phase);
        run.window("KeyJ");
        let words = "Prepare holds a scramble, which stays apart from other turns; clear Prepare first";
        assert_eq!(run.last(), ["operation.phase.append_twist", "refused", words].map(str::to_owned));
        assert_eq!(run.stands(), before);
    }
}

/// What the desk's undo takes back in the draft: the turns that were appended, one by one, and never the turn of the
/// puzzle before them. That one stands in the move history, which leaves the draft as it is (ADR-D01.14).
#[test]
fn undo_in_the_draft_takes_the_last_turn_back_and_never_the_puzzles() {
    let run = Run::open("undo-route");
    let (start, _) = run.stands();
    run.press("KeyJ");
    let (turned, _) = run.stands();
    run.to_draft();
    run.press("KeyK");
    run.phase("Cleanup");
    run.press("KeyL");
    assert_eq!(run.stands(), (turned.clone(), [1, 0, 1]));
    run.window("Ctrl+KeyZ");
    assert_eq!(run.stands(), (start.clone(), [1, 0, 1]), "the undo of the moves takes the live turn alone");
    run.window("Ctrl+KeyY");
    for left in [[1, 0, 0], [0; 3], [0; 3]] {
        run.window("Ctrl+Alt+KeyZ");
        assert_eq!(run.stands(), (turned.clone(), left), "beyond the draft the live turn stays");
    }
    assert_eq!(run.route(), ["draft", "Cleanup"].map(str::to_owned));
    for back in [[1, 0, 0], [1, 0, 1]] {
        run.window("Ctrl+Alt+KeyY");
        assert_eq!(run.stands(), (turned.clone(), back));
    }
}

/// The route is always there to show: each key's answer says where the next turn goes, as the reading does, for a key that
/// turns, one that is refused and one that does something else. A press that says no route goes by the present one.
#[test]
fn every_keys_answer_says_the_route() {
    let run = Run::open("answers");
    let every = [
        ("live", "Prepare", M6H_ROUTE_PREPARE),
        ("draft", "Cleanup", M6H_ROUTE_DRAFT + M6H_ROUTE_CLEANUP),
        ("draft", "Core", M6H_ROUTE_DRAFT + M6H_ROUTE_CORE),
        ("live", "Core", M6H_ROUTE_CORE),
    ];
    for (destination, phase, route) in every {
        let args = format!(r#"{{"destination":"{destination}","phase":"{phase}"}}"#);
        run.runs("input.destination.set", &args);
        assert_eq!(run.route(), [destination, phase].map(str::to_owned));
        assert_eq!(run.facts().route, route);
        for chord in ["KeyJ", "Ctrl+Enter", "ArrowLeft", "Ctrl+KeyZ"] {
            let key = run.key(chord, false);
            run.up(chord);
            assert_eq!(key.route, route, "{chord}");
            assert_eq!(run.polled(run.post(chord)).route, route, "{chord}");
        }
        let (_, before) = run.stands();
        run.held_back("KeyJ", &M6hPressFacts::default());
        assert_eq!(run.stands().1 == before, destination == "live");
    }
}

/// The window's draft line (SolveDraft.cs) sends these texts. A typed word stands in its phase as the layer reads it, the
/// preview and the commit are of exactly that draft, and the commit empties it. One undo takes the commit back, and the
/// draft is as it was. A wrong word leaves the phase as it was, and the long word of 12,286 letters is taken whole and told by its length.
#[test]
fn a_typed_word_is_read_back_previewed_committed_and_undone() {
    let run = Run::open("typed-draft");
    run.press("KeyJ");
    let (start, _) = run.stands();
    let edit = "operation.phase.edit";
    let typed = |word: &str| run.row(edit, &format!(r#"{{"phase":"Core","word":{{"text":"{word}"}}}}"#));
    let core = |field: &str| {
        let answer = run.reading("draft.phases");
        let phases =
            answer.get("value").and_then(|value| value.get("phases")).and_then(Value::as_array).expect("phases");
        phases[1].get(field).expect("a field").canonical()
    };
    // The window's JSON writes a plus sign by its number.
    let [outcome, _, message] = typed(r"word[\u002B1, -12]");
    assert_eq!((outcome.as_str(), message.as_str()), ("committed", ""));
    assert_eq!([core("letters"), core("turns")], ["[1,-12]", "2"].map(str::to_owned));
    assert_eq!(run.stands(), (start.clone(), [0, 1, 0]), "the puzzle stays");
    let [outcome, _, message] = typed("word[1, x]");
    assert_eq!((outcome.as_str(), message.is_empty()), ("refused", false));
    assert_eq!(core("letters"), "[1,-12]", "a wrong word leaves the phase");

    // A word is worked out as a job, whose receipt comes when it ends; then a frame shows it, and it can be committed.
    let commits = |args: &str| {
        let (row, before, mut job) = ("operation.preview", run.receipts(0).len(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        run.ok(unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let until = std::time::Instant::now() + Duration::from_secs(20);
        while run.receipts(before).is_empty() {
            assert!(std::time::Instant::now() < until, "the preview does not end");
            run.settle();
        }
        run.show();
        std::thread::sleep(Duration::from_millis(300));
        let shown = run.facts().preview;
        run.runs("operation.execute", &format!(r#"{{"preview":{shown}}}"#));
    };
    commits(r#"{"draft":{"record":"solving/draft"}}"#);
    let (after, parts) = run.stands();
    assert_eq!((run.commits(), after != start, parts), (1, true, [0, 0, 0]));
    let digest = after.clone();
    run.window("Ctrl+KeyZ");
    assert_eq!(run.stands(), (start.clone(), [0, 1, 0]), "one undo takes the whole word back, into the draft too");
    run.settle();
    // The same two turns, not typed, end in the same puzzle.
    commits(r#"{"draft":{"recipe":[{"kind":"word","moves":[1,-12]}]}}"#);
    assert_eq!(run.stands().0, digest);
    run.window("Ctrl+KeyZ");
    run.settle();
    // The draft line names the next undo: the head's entry lies behind what stands undone. The numbers have gaps, so the
    // window asks for the page after an entry that it was given, and never for one after a number that it made up.
    let page = |limit: u32, before: &str, at: &str| {
        let rest = format!(r#""limit":{limit},"before":{before},"at":{at}"#);
        run.answer(&format!(r#"{{"read":"history.page","history":"moves",{rest}}}"#))
    };
    let entry = |of: Option<&Value>| of.and_then(|of| of.get("entry")).and_then(Value::as_i64).expect("an entry");
    let entries = |of: &Value| -> Option<Vec<i64>> {
        let rows = of.get("value")?.get("entries")?.as_array()?;
        Some(rows.iter().map(|row| entry(Some(row))).collect())
    };
    let newest = page(1, "null", "null");
    let (first, head) =
        (entries(&newest).expect("a page")[0], entry(newest.get("value").and_then(|of| of.get("head"))));
    let at = newest.get("value").and_then(|of| of.get("reading")).expect("a reading").canonical();
    assert!(first > head, "the newest entry stands undone: {first}, {head}");
    let behind = entries(&page(50, &first.to_string(), &at)).expect("the page behind");
    assert!(behind.contains(&head), "the head's entry is in it: {behind:?}, {head}");
    let gap = (1..first).find(|number| !behind.contains(number)).expect("a number that no entry has");
    assert_eq!(entries(&page(1, &gap.to_string(), &at)), None, "there is no page after the number {gap}");

    let long: Vec<_> = (0..12_286).map(|at| ((1 + at % 1_200) * [1, -1][at as usize % 2]).to_string()).collect();
    let since = std::time::Instant::now();
    let [outcome, _, message] = typed(&format!("word[{}]", long.join(",")));
    let written = since.elapsed();
    assert_eq!((outcome.as_str(), message.as_str()), ("committed", ""));
    let since = std::time::Instant::now();
    assert_eq!([core("letters"), core("turns")], ["null", "12286"].map(str::to_owned));
    eprintln!("12,286 letters: written in {written:?}, read back twice in {:?}", since.elapsed());
    run.runs(edit, r#"{"phase":"Core","word":{"recipe":[]}}"#);
    assert_eq!(run.stands(), (start, [0; 3]));
}
