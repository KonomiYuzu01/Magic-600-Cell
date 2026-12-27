//! The shell's turns through the host's C interface (C9, charter E2; a draft), over the bridge's C shim and the fake
//! core on route B: a session in a fresh folder, twist keys committed through the command layer and adopted at the
//! next engine revision, frames that name the adopted and the published revision, keys that are no press, an undo
//! that the host shows and the control reports, a twist adopted while the device is lost and published at the
//! recovery, the refusals, and the correctness control at the close. Charter E3 (a
//! draft): a session fixture written through the same turns, a copy of it reopened at the revision that counts its
//! presses, its refusals, and the runtime load's refusals. LX-4's jumble-on half (a draft): `jumble.on` committed at
//! the open, twist keys that commit `jumble.twist.menu`, the control's pose replay, a jumble-on fixture, the posed
//! bundle and plan that c600-display validates, and the core's adoption of the posed bundle's arrays. Charter E3's
//! startup (a draft): a host created from a preload reopens a fixture as a host that loads on the caller's thread
//! does, and opens a session after a refused open. Every result is a synthetic fixture outcome, not a GPU run and not
//! input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;
mod references;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Arc;

use c600_command::keys::{Arg, BindingSpec, ChordIntent, RoutingClass};
use c600_command::{FrameChain, FrameStamp, PresentedFrame, ShownPreview};
use c600_display::jumble;
use c600_display::pick::{LabelProjection, Partial, Projection};
use c600_display::plan::{ObjectId, StateRef};
use c600_display::produce::{self, GeometryInput};
use c600_display::validate::{validate, validate_engine_bundle, EngineBundle, LimitProfile};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, Puzzle as Model};
use c600_render::FakeCore;
use c600_shell_host::turns::{Head, Press, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

/// A session folder that does not exist yet, under the build's own temporary folder (never %TEMP%).
fn fresh(name: &str) -> String {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("c9-turns-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    text(path)
}

fn menu() -> String {
    text(checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn last_error(handle: *mut ShellHost) -> String {
    let mut size = 0u32;
    // SAFETY: a null buffer only asks for the size.
    assert_eq!(unsafe { m6h_last_error(handle, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: the buffer holds `size` bytes.
    assert_eq!(unsafe { m6h_last_error(handle, buffer.as_mut_ptr(), size, &mut size) }, M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

/// The control's record after the close.
fn record_of(handle: *mut ShellHost) -> Value {
    let mut size = 0u32;
    // SAFETY: a null buffer only asks for the size.
    assert_eq!(unsafe { m6h_check(handle, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: the buffer holds `size` bytes.
    assert_eq!(unsafe { m6h_check(handle, buffer.as_mut_ptr(), size, &mut size) }, M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    json::parse(&buffer).expect("the record is JSON")
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
}

impl Run {
    /// A host on the fake core with its first publication installed and a viewport and camera set.
    fn new() -> Run {
        Run::created(None)
    }

    /// [`Run::new`] from a preload ([`m6h_preload`] and [`m6h_create_preloaded`]); with `session` the preload loads
    /// the exact model too.
    fn preloaded(session: bool) -> Run {
        Run::created(Some(session))
    }

    fn created(preload: Option<bool>) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = text(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, the path's bytes are readable, and the preload is
        // passed to one call.
        let code = unsafe {
            match preload {
                None => m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host),
                Some(session) => {
                    let mut loads = ptr::null_mut();
                    let started = m6h_preload(assets.as_ptr(), assets.len(), u32::from(session), &mut loads);
                    assert_eq!(started, M6H_OK, "{}", last_error(ptr::null_mut()));
                    assert!(!loads.is_null());
                    m6h_create_preloaded(&functions(), shim.cast(), loads, &mut host)
                }
            }
        };
        assert_eq!(code, M6H_OK, "{}", last_error(ptr::null_mut()));
        let run = Run { shim, host };
        run.fake().complete();
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            assert_eq!(m6h_pump(host), M6H_OK);
            assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
            assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
        }
        run
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn open(&self, folder: &str, menu: &str) -> i32 {
        self.open_as(M6H_PUZZLE_JUMBLE_OFF, folder, menu)
    }

    fn open_as(&self, puzzle: u32, folder: &str, menu: &str) -> i32 {
        // SAFETY: a live handle and readable bytes; no fixture and no revision output.
        unsafe {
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
        }
    }

    /// Opens a copy of a fixture's session; the code and the revision the session opened at.
    fn reopen(&self, folder: &str, menu: &str, fixture: &str) -> (i32, u64) {
        self.reopen_as(M6H_PUZZLE_JUMBLE_OFF, folder, menu, fixture)
    }

    fn reopen_as(&self, puzzle: u32, folder: &str, menu: &str, fixture: &str) -> (i32, u64) {
        let mut revision = 0u64;
        // SAFETY: a live handle, readable bytes and a writable revision.
        let code = unsafe {
            m6h_open_session(
                self.host,
                puzzle,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                fixture.as_ptr(),
                fixture.len(),
                &mut revision,
            )
        };
        (code, revision)
    }

    fn load_runtime(&self, program: &str) -> i32 {
        // SAFETY: a live handle and readable bytes.
        unsafe { m6h_load_runtime(self.host, program.as_ptr(), program.len()) }
    }

    fn down(&self, chord: &str, repeat: bool) -> (i32, M6hKey) {
        let mut out = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        let code = unsafe { m6h_key_down(self.host, chord.as_ptr(), chord.len(), u32::from(repeat), &mut out) };
        (code, out)
    }

    /// A key-down and its key-up; the press it was and the adopted revision after it.
    fn press(&self, chord: &str) -> (u32, u64) {
        let (code, key) = self.down(chord, false);
        assert_eq!(code, M6H_OK, "{chord}: {}", last_error(self.host));
        // SAFETY: a live handle and readable bytes.
        assert_eq!(unsafe { m6h_key_up(self.host, chord.as_ptr(), chord.len()) }, M6H_OK);
        (key.press, key.engine_revision)
    }

    /// Adopts the head a key left pending, waiting for its build: [`m6h_pump`].
    fn settle(&self) {
        // SAFETY: a live handle.
        assert_eq!(unsafe { m6h_pump(self.host) }, M6H_OK, "{}", last_error(self.host));
    }

    fn frame(&self) -> M6hFrame {
        let mut submitted = M6hFrame::default();
        // SAFETY: a live handle and a writable row.
        assert_eq!(unsafe { m6h_frame(self.host, &mut submitted) }, M6H_OK, "{}", last_error(self.host));
        submitted
    }

    /// Confirms every submitted frame up to the last and reads the confirmations.
    fn present(&self) -> Vec<M6hPresented> {
        self.fake().complete();
        let last = self.fake().submitted.len() as u64;
        assert!(self.fake().show(last));
        let mut rows = vec![M6hPresented::default(); 16];
        let mut count = 0u32;
        // SAFETY: `rows` holds 16 rows.
        assert_eq!(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 16, &mut count) }, M6H_OK);
        rows.truncate(count as usize);
        rows
    }

    fn close(&self, shown_revision: u64) -> (i32, u32) {
        let mut pass = u32::MAX;
        // SAFETY: a live handle and a writable flag.
        let code = unsafe { m6h_close_session(self.host, shown_revision, &mut pass) };
        (code, pass)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

fn int(record: &Value, key: &str) -> Option<i64> {
    record.get(key).and_then(Value::as_i64)
}

#[test]
fn twist_keys_commit_through_the_command_layer_and_the_control_passes() {
    assert_eq!(m6h_abi_version(), 18);
    let run = Run::new();
    let folder = fresh("pass");

    // Keys before the session opens are refused.
    assert_eq!(run.down("KeyJ", false).0, M6H_E_SESSION);
    assert!(last_error(run.host).contains("no session"), "{}", last_error(run.host));
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.open(&fresh("again"), &menu()), M6H_E_SESSION, "a handle opens one session");
    assert!(Path::new(&folder).join("objects").is_dir(), "the journal's folder");

    // KeyJ commits item 1 of the I_a menu at cap 0: the key names revision 2 and returns before the view's work, so
    // the core has not adopted it yet. A pump waits for the head's build; then the core adopts revision 2, and the
    // view is published for it.
    assert_eq!(run.fake().adoptions.len(), 1);
    let prepared = run.fake().prepared.len();
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert_eq!(run.fake().adoptions.len(), 1, "the key call leaves the adoption to the worker and a later call");
    assert_eq!(run.fake().prepared.len(), prepared, "nor does it publish");
    run.settle();
    assert_eq!(run.fake().adoptions.len(), 2);
    assert_eq!(run.fake().adoptions[1].0, 2, "the core adopts the next revision");
    assert_eq!(run.fake().prepared.len(), prepared + 1, "the view is published again");

    // Until the new publication installs, frames draw revision 2's labels over revision 1's publication.
    let before = run.frame();
    assert_eq!((before.engine_revision, before.publication_revision), (2, 1));
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    let after = run.frame();
    assert_eq!((after.engine_revision, after.publication_revision), (2, 2));

    // Shift+KeyK commits item 5 (KeyK's inverse); a repeat, a key without a built row and a focus loss are no press.
    assert_eq!(run.press("Shift+KeyK"), (M6H_PRESS_COMMITTED, 3));
    let (code, key) = run.down("KeyL", true);
    assert_eq!((code, key.press, key.engine_revision), (M6H_OK, M6H_PRESS_NONE, 3));
    assert_eq!(run.press("Escape"), (M6H_PRESS_NONE, 3));
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_focus_lost(run.host) }, M6H_OK);
    assert_eq!(run.down("KeyNope", false).0, M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.down("Hyper+KeyJ", false).0, M6H_E_INVALID_ARGUMENT);
    run.settle();
    assert_eq!(run.fake().adoptions.len(), 3, "only the two commits were adopted");

    // The newest presented frame names revision 3; the control at the close passes.
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    let last = run.frame();
    assert_eq!((last.engine_revision, last.publication_revision), (3, 3));
    let shown = run.present();
    assert_eq!(shown.last().map(|row| (row.sequence, row.engine_revision)), Some((last.sequence, 3)));
    assert_eq!(run.close(3), (M6H_OK, 1), "{}", last_error(run.host));
    let control = record_of(run.host);
    assert_eq!(control.get("control").and_then(Value::as_str), Some("journal-reopen-and-kernel-replay"));
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    assert_eq!((int(&control, "committed"), int(&control, "refused")), (Some(2), Some(0)));
    assert_eq!((int(&control, "other_changes"), int(&control, "shown_revision")), (Some(0), Some(3)));
    let live = control.get("live").and_then(Value::as_str).expect("the live digest");
    assert_eq!(control.get("reopened").and_then(Value::as_str), Some(live));
    assert_eq!(control.get("replayed").and_then(Value::as_str), Some(live));
    assert_eq!(control.get("shown").and_then(Value::as_str), Some(live));

    // After the close, keys, a second close and a new session are refused.
    assert_eq!(run.down("KeyJ", false).0, M6H_E_SESSION);
    assert_eq!(run.close(3).0, M6H_E_SESSION);
    assert_eq!(run.open(&fresh("after"), &menu()), M6H_E_SESSION);
    let _ = std::fs::remove_dir_all(&folder);
}

/// The frame thread's share of a twist (26 Nov 2026): the key call commits, with the journal written before it returns,
/// and does none of the view's work, which a stalled frame thread showed as one long frame per key. Frames wait for
/// the head's build only briefly, after their submission: each draws the adopted revision, and the first frame call
/// that finds the build ended adopts the press's revision and publishes it, so a later frame shows the press.
#[test]
fn a_twist_key_leaves_the_view_work_to_later_frames() {
    let run = Run::new();
    let folder = fresh("deferred");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let journal = Path::new(&folder).join("journal");
    let written = std::fs::metadata(&journal).map_or(0, |m| m.len());
    let (adopted, prepared) = (run.fake().adoptions.len(), run.fake().prepared.len());

    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert!(std::fs::metadata(&journal).expect("the journal").len() > written, "the commit is written by the key call");
    assert_eq!(run.fake().adoptions.len(), adopted, "no adoption in the key call");
    assert_eq!(run.fake().prepared.len(), prepared, "no publication in the key call");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let shown = loop {
        run.fake().complete();
        let frame = run.frame();
        assert!(frame.engine_revision == 1 || frame.engine_revision == 2, "{frame:?}");
        assert!(frame.publication_revision <= frame.engine_revision, "{frame:?}");
        if (frame.engine_revision, frame.publication_revision) == (2, 2) {
            break frame;
        }
        assert!(std::time::Instant::now() < deadline, "no frame showed the press");
    };
    assert_eq!(run.fake().adoptions.len(), adopted + 1, "the press's head was adopted once");
    let rows = run.present();
    assert_eq!(rows.last().map(|row| (row.sequence, row.engine_revision)), Some((shown.sequence, 2)));
    assert_eq!(run.close(2), (M6H_OK, 1), "{}", last_error(run.host));
    let _ = std::fs::remove_dir_all(&folder);
}

/// A burst of keys faster than the builds: each commit is durable and names its own revision, in order; the frames
/// between them never go back to an older revision; the core adopts revisions in increasing order,
/// skipping only ones a newer head replaced, and ends on the newest; the control at the close passes on the frame
/// that shows it.
#[test]
fn a_burst_of_twists_adopts_in_revision_order_ends_on_the_newest_and_the_control_passes() {
    let run = Run::new();
    let folder = fresh("burst");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let adopted = run.fake().adoptions.len();
    let chords = ["KeyJ", "KeyK", "KeyL", "Shift+KeyJ", "Shift+KeyK", "Shift+KeyL"];
    let mut drawn = Vec::new();
    for i in 0..12u64 {
        assert_eq!(run.press(chords[i as usize % chords.len()]), (M6H_PRESS_COMMITTED, i + 2));
        if i % 2 == 1 {
            run.fake().complete();
            drawn.push(run.frame().engine_revision);
        }
    }
    run.settle();
    run.fake().complete();
    run.settle();
    let last = run.frame();
    drawn.push(last.engine_revision);
    assert!(drawn.windows(2).all(|pair| pair[0] <= pair[1]), "frames never go back: {drawn:?}");
    let revisions: Vec<u64> = run.fake().adoptions[adopted..].iter().map(|adoption| adoption.0).collect();
    assert!(revisions.windows(2).all(|pair| pair[0] < pair[1]), "adopted in increasing order: {revisions:?}");
    assert_eq!(revisions.last(), Some(&13), "the newest head is adopted: {revisions:?}");
    assert_eq!((last.engine_revision, last.publication_revision), (13, 13));
    let shown = run.present();
    assert_eq!(shown.last().map(|row| row.engine_revision), Some(13));
    assert_eq!(run.close(13), (M6H_OK, 1), "{}", last_error(run.host));
    assert_eq!(int(&record_of(run.host), "committed"), Some(12));
    let _ = std::fs::remove_dir_all(&folder);
}

/// K2 P1, item 8: a session with an undo closes on its journal, since the strict replay knows only twists.
#[test]
fn an_undo_is_shown_and_the_control_passes_on_the_journal() {
    let run = Run::new();
    let folder = fresh("undo");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    // Ctrl+KeyZ is the checked key map's `session.undo` under US QWERTY, which the layer builds: the host adopts the
    // solved state again.
    assert_eq!(run.press("Ctrl+KeyZ"), (M6H_PRESS_OTHER, 3));
    run.settle();
    // Two heads were handed out before the pump; the worker builds the newer and the older may never be adopted.
    assert_eq!(run.fake().adoptions.last().map(|adoption| adoption.0), Some(3));
    assert_eq!(run.close(3), (M6H_OK, 1), "{}", record_of(run.host).canonical());
    let control = record_of(run.host);
    assert_eq!(control.get("form").and_then(Value::as_str), Some("journal"));
    assert_eq!((int(&control, "committed"), int(&control, "other_changes")), (Some(1), Some(1)));
    assert_eq!(control.get("reopened"), control.get("live"), "the journal still replays the live state");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_shown_revision_the_host_never_adopted_fails_the_control() {
    let run = Run::new();
    let folder = fresh("unseen");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    assert_eq!(run.close(5), (M6H_OK, 0));
    let control = record_of(run.host);
    assert_eq!(control.get("pass"), Some(&Value::Bool(false)));
    assert_eq!(control.get("expected_shown"), Some(&Value::Null));
    let _ = std::fs::remove_dir_all(&folder);

    // No frame presented at all: the control cannot tie the screen to the journal, so it fails too.
    let run = Run::new();
    let folder = fresh("none");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.close(0), (M6H_OK, 0));
    assert_eq!(record_of(run.host).get("shown_revision"), Some(&Value::Null));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_twist_while_the_device_is_lost_is_published_at_the_recovery() {
    let run = Run::new();
    let folder = fresh("lost");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let prepared = run.fake().prepared.len();
    run.fake().remove_device();
    let mut submitted = M6hFrame::default();
    // SAFETY: a live handle and a writable row.
    assert_eq!(unsafe { m6h_frame(run.host, &mut submitted) }, M6H_E_UNAVAILABLE);

    // The host adopts the twist while the device is lost (the core keeps its image); its publication waits.
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    // SAFETY: a live handle; the pump adopts the pending head and then notices the lost device.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.fake().adoptions.last().map(|adoption| adoption.0), Some(2));
    assert_eq!(run.fake().prepared.len(), prepared, "nothing is prepared on a lost device");

    // The installed publication read revision 1, so the recovery publishes revision 2's for the new device.
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_recover(run.host) }, M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.fake().prepared.len(), prepared + 1, "revision 2's publication is prepared for the new device");
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    let after = run.frame();
    assert_eq!((after.device_epoch, after.engine_revision, after.publication_revision), (2, 2, 2));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_session_does_not_open_on_a_used_folder_or_a_missing_menu() {
    let run = Run::new();
    let used = fresh("used");
    std::fs::create_dir_all(&used).expect("a folder");
    std::fs::write(Path::new(&used).join("journal"), b"x").expect("a file");
    assert_eq!(run.open(&used, &menu()), M6H_E_SESSION);
    assert!(last_error(run.host).contains("not empty"), "{}", last_error(run.host));
    let missing = text(checkout().join("research/jumbling/fixtures/no-such-menu.json"));
    assert_eq!(run.open(&fresh("menu"), &missing), M6H_E_SESSION);
    assert!(last_error(run.host).contains("twist menu"), "{}", last_error(run.host));
    // SAFETY: invalid UTF-8 and null pointers are refused before any use.
    unsafe {
        let none = ptr::null_mut();
        let off = M6H_PUZZLE_JUMBLE_OFF;
        assert_eq!(m6h_open_session(run.host, off, [0xFFu8].as_ptr(), 1, ptr::null(), 0, ptr::null(), 0, none), 1);
        assert_eq!(m6h_open_session(ptr::null_mut(), off, ptr::null(), 0, ptr::null(), 0, ptr::null(), 0, none), 1);
        let (folder, menu) = (fresh("null-fixture"), menu());
        let (f, m) = ((folder.as_ptr(), folder.len()), (menu.as_ptr(), menu.len()));
        let code = m6h_open_session(run.host, off, f.0, f.1, m.0, m.1, ptr::null(), 3, none);
        assert_eq!(code, M6H_E_INVALID_ARGUMENT);
        // A puzzle code outside the two is refused before any use.
        assert_eq!(m6h_open_session(run.host, 2, f.0, f.1, m.0, m.1, ptr::null(), 0, none), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_key_down(ptr::null_mut(), ptr::null(), 0, 0, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        assert_eq!(m6h_close_session(run.host, 0, ptr::null_mut()), M6H_E_INVALID_ARGUMENT);
        let mut size = 0u32;
        assert_eq!(m6h_check(ptr::null_mut(), ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    }
    // Before a close the record is empty.
    let mut size = 0u32;
    // SAFETY: a null buffer only asks for the size.
    assert_eq!(unsafe { m6h_check(run.host, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    assert_eq!(size, 1);
    let _ = std::fs::remove_dir_all(&used);
}

/// Copies the folder `from` into the new folder `to`, as the launcher copies a fixture's session.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder");
    for entry in std::fs::read_dir(from).expect("a folder") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("a copy");
        }
    }
}

/// A fixture of `keys` in a new folder; its folder and record.
fn write_fixture(name: &str, keys: &[&str]) -> (PathBuf, Value) {
    let assets = checkout().join("assets");
    let kernel = Arc::new(Kernel::load(&assets).expect("the model"));
    let out = PathBuf::from(fresh(name));
    let record = fixture::write(kernel, &assets, Path::new(&menu()), &out, keys).expect("the fixture");
    (out, record)
}

const KEYS: [&str; 3] = ["KeyJ", "Shift+KeyK", "KeyL"];

#[test]
fn a_fixture_session_reopens_at_the_revision_that_counts_its_presses() {
    let (out, record) = write_fixture("fixture", &KEYS);
    assert_eq!(record.get("format").and_then(Value::as_str), Some(fixture::FORMAT));
    assert_eq!(
        (int(&record, "revision"), record.get("committed").and_then(Value::as_array).map(<[_]>::len)),
        (Some(4), Some(3))
    );
    assert_eq!(record.get("control").and_then(|c| c.get("pass")), Some(&Value::Bool(true)));
    assert!(out.join("session").join("lock").is_file(), "the fixture keeps its session's lock file");
    let read = fixture::read(&out.join(fixture::RECORD)).expect("the record reads");
    assert_eq!((read.revision, read.committed.len()), (4, 3));
    let assets = checkout().join("assets");
    let kernel = Arc::new(Kernel::load(&assets).expect("the model"));
    let again = fixture::write(kernel, &assets, Path::new(&menu()), &out, &KEYS);
    assert!(again.is_err_and(|e| e.contains("never replaced")));
    let record_path = text(out.join(fixture::RECORD));

    // A copy reopens at revision 4: the core adopts it, and the view is published for it.
    let run = Run::new();
    let copy = fresh("fixture-copy");
    copy_dir(&out.join("session"), Path::new(&copy));
    assert_eq!(run.reopen(&copy, &menu(), &record_path), (M6H_OK, 4), "{}", last_error(run.host));
    assert_eq!(run.fake().adoptions.iter().map(|a| a.0).collect::<Vec<_>>(), vec![1, 4]);
    let before = run.frame();
    assert_eq!((before.engine_revision, before.publication_revision), (4, 1));
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    let first = run.frame();
    assert_eq!((first.engine_revision, first.publication_revision), (4, 4), "charter E3's first correct frame");

    // A press continues the session at revision 5; the control replays the fixture's presses and the run's.
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 5));
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    run.frame();
    run.present();
    assert_eq!(run.close(5), (M6H_OK, 1), "{}", last_error(run.host));
    let control = record_of(run.host);
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    assert_eq!(int(&control, "committed"), Some(4));
    drop(run);

    // A cold start shows the fixture's state and closes without a press: the control passes at revision 4.
    let run = Run::new();
    let copy = fresh("fixture-cold");
    copy_dir(&out.join("session"), Path::new(&copy));
    assert_eq!(run.reopen(&copy, &menu(), &record_path), (M6H_OK, 4), "{}", last_error(run.host));
    run.fake().complete();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
    run.frame();
    let shown = run.present();
    assert_eq!(shown.last().map(|row| row.engine_revision), Some(4));
    assert_eq!(run.close(4), (M6H_OK, 1), "{}", last_error(run.host));
    let control = record_of(run.host);
    assert_eq!(control.get("shown"), record.get("digest"));
    assert_eq!((int(&control, "committed"), int(&control, "shown_revision")), (Some(3), Some(4)));
    let _ = std::fs::remove_dir_all(&out);
}

/// Charter E3's startup (a draft): a host created from a preload that loaded the exact model reopens a copy of the
/// fixture as [`Run::new`]'s host does: the same adoptions, the same first correct frame and the same control record.
/// A preload without the exact model opens a new session, which loads it on the caller's thread.
#[test]
fn a_preloaded_host_reopens_a_fixture_as_a_host_that_loads_on_its_thread() {
    let (out, _) = write_fixture("preload", &KEYS);
    let record_path = text(out.join(fixture::RECORD));
    let shown = |run: Run, name: &str| -> (Vec<u64>, M6hFrame, Value) {
        let copy = fresh(name);
        copy_dir(&out.join("session"), Path::new(&copy));
        assert_eq!(run.reopen(&copy, &menu(), &record_path), (M6H_OK, 4), "{}", last_error(run.host));
        let adoptions = run.fake().adoptions.iter().map(|a| a.0).collect();
        run.fake().complete();
        // SAFETY: a live handle.
        assert_eq!(unsafe { m6h_pump(run.host) }, M6H_OK);
        let first = run.frame();
        run.present();
        assert_eq!(run.close(4), (M6H_OK, 1), "{}", last_error(run.host));
        let control = record_of(run.host);
        let _ = std::fs::remove_dir_all(&copy);
        (adoptions, first, control)
    };
    let loaded = shown(Run::new(), "preload-loaded");
    let preloaded = shown(Run::preloaded(true), "preload-preloaded");
    assert_eq!(loaded.0, vec![1, 4]);
    assert_eq!((loaded.1.engine_revision, loaded.1.publication_revision), (4, 4), "charter E3's first correct frame");
    assert_eq!(preloaded, loaded);

    let run = Run::preloaded(false);
    let folder = fresh("preload-new");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&out);
}

/// A refused open takes the preload's exact model with it; the next open of the handle loads it on the caller's
/// thread and opens.
#[test]
fn a_preloaded_host_opens_its_session_after_a_refused_open() {
    let (out, _) = write_fixture("preload-retry", &KEYS[..1]);
    let record_path = text(out.join(fixture::RECORD));
    let run = Run::preloaded(true);
    let missing = fresh("preload-retry-missing");
    assert_eq!(run.reopen(&missing, &menu(), &record_path), (M6H_E_SESSION, 0));
    assert!(last_error(run.host).contains("does not exist"), "{}", last_error(run.host));
    let copy = fresh("preload-retry-copy");
    copy_dir(&out.join("session"), Path::new(&copy));
    assert_eq!(run.reopen(&copy, &menu(), &record_path), (M6H_OK, 2), "{}", last_error(run.host));
    drop(run);
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_fixture_that_does_not_match_its_session_is_refused() {
    let (out, record) = write_fixture("tampered", &KEYS[..1]);
    let session = out.join("session");
    let refused = |name: &str, fixture: &Value, folder: Option<&Path>| -> String {
        let path = out.join(format!("{name}.json"));
        std::fs::write(&path, fixture.canonical()).expect("a record");
        let copy = fresh(name);
        if let Some(folder) = folder {
            copy_dir(folder, Path::new(&copy));
        }
        let run = Run::new();
        let (code, revision) = run.reopen(&copy, &menu(), &text(path));
        assert_eq!((code, revision), (M6H_E_SESSION, 0), "{name}");
        assert_eq!(run.fake().adoptions.len(), 1, "{name}: nothing was adopted");
        last_error(run.host)
    };
    let with = |key: &str, value: Value| {
        let mut fields = record.as_object().expect("an object").clone();
        fields.insert(key.to_owned(), value);
        Value::Object(fields)
    };
    let wrong = "0".repeat(64);
    assert!(refused("digest", &with("digest", Value::String(wrong)), Some(&session)).contains("is not the fixture's"));
    assert!(refused("revision", &with("revision", Value::Int(7)), Some(&session)).contains("does not count"));
    assert!(refused("format", &with("format", Value::String("v0".to_owned())), Some(&session)).contains("is not"));
    assert!(refused("missing", &record, None).contains("does not exist"));
    assert!(refused("presses", &with("committed", Value::Int(1)), Some(&session)).contains("not a list"));
    let sideways = with("puzzle", Value::String("jumble-sideways".to_owned()));
    assert!(refused("puzzle", &sideways, Some(&session)).contains("puzzle is unknown"));
    // The record's revision counts the presses from where its puzzle opens: Jumble on opens one revision later.
    let on = with("puzzle", Value::String("jumble-on".to_owned()));
    assert!(refused("puzzle-on", &on, Some(&session)).contains("does not count"));
    // An empty folder holds no journal to reopen.
    let empty = PathBuf::from(fresh("empty"));
    std::fs::create_dir_all(empty.join("x")).expect("a folder");
    assert!(refused("empty", &record, Some(&empty)).contains("journal"));
    let _ = std::fs::remove_dir_all(&out);
    let _ = std::fs::remove_dir_all(&empty);
}

#[test]
fn the_product_fixture_keys_all_commit() {
    let (out, record) = write_fixture("product-keys", &fixture::KEYS);
    assert_eq!(int(&record, "revision"), Some(1 + fixture::KEYS.len() as i64));
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn a_runtime_that_does_not_start_is_refused() {
    let run = Run::new();
    let missing = text(checkout().join("work/no-such-runtime/c600-runtime.exe"));
    assert_eq!(run.load_runtime(&missing), M6H_E_RUNTIME);
    assert!(last_error(run.host).contains("did not start"), "{}", last_error(run.host));
    // SAFETY: a null program is refused before any use.
    assert_eq!(unsafe { m6h_load_runtime(run.host, ptr::null(), 0) }, M6H_E_INVALID_ARGUMENT);
}

fn assets() -> PathBuf {
    checkout().join("assets")
}

fn kernel() -> Arc<Kernel> {
    Arc::new(Kernel::load(&assets()).expect("the model"))
}

/// ADR-D02 finding D02-01: a whole word that a frame showed commits through `jumble.word.commit` as one engine
/// revision. The host keeps it as one committed entry, and the control at the close replays its letters in order and
/// passes.
#[test]
fn a_word_commit_is_one_revision_and_the_control_replays_its_letters() {
    let letters = [(0u32, 1u64), (0, 2), (0, 3)];
    let (mut control, control_folder) = jumble_on("word-control");
    for &(cap, item) in &letters {
        control.twist_letter(cap, item).expect("the letter commits");
    }
    let post = control.head().expect("the head").digest();
    let word: Vec<Value> = control
        .committed()
        .iter()
        .map(|args| {
            json::object([
                ("cap", args.get("cap").cloned().expect("the cap")),
                ("letter", args.get("letter").cloned().expect("the letter")),
            ])
        })
        .collect();
    control.check(None);
    let (mut turns, folder) = jumble_on("word-commit");
    let word = Value::Array(word);
    let draft = json::object([("draft", json::object([("letters", word.clone())]))]);
    turns.invoke("operation.preview", draft).expect("the preview is sent");
    turns.run_jobs().expect("the preview is built");
    let pending = turns.pending().expect("the word's preview");
    let shown = ShownPreview { id: pending.id, literal: pending.literal, base: pending.state };
    let stamp = FrameStamp { device_epoch: 1, surface: 1, surface_generation: 1, sequence: 1 };
    let frame = PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn };
    assert_eq!(turns.present(&frame).expect("the preview's frame"), Some(pending.id));
    let args = json::object([
        ("letters", word),
        ("preview", Value::Int(pending.id as i64)),
        ("revision", turns.revision_ref().expect("the revision")),
        ("post", Value::String(post.clone())),
        ("orbits", Value::Array(Vec::new())),
    ]);
    let receipt = turns.invoke("jumble.word.commit", args).expect("the row is sent");
    assert_eq!(receipt.status.name(), "committed", "{}", receipt.to_json().canonical());
    assert_eq!(turns.head().expect("the head").digest(), post, "the word reached the three twists' poses");
    assert_eq!(turns.presses(), (1, 0), "one committed entry for the whole word");
    let record = turns.check(Some((Puzzle::JumbleOn.opened_at() + 1, post.clone())));
    assert_eq!(record.get("pass"), Some(&Value::Bool(true)), "{}", record.canonical());
    assert_eq!((int(&record, "committed"), int(&record, "other_changes")), (Some(1), Some(0)));
    for key in ["live", "reopened", "replayed", "expected_shown"] {
        assert_eq!(record.get(key).and_then(Value::as_str), Some(post.as_str()), "{key}");
    }
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&control_folder);
}

/// A new jumble-on session's turns in a fresh folder.
fn jumble_on(name: &str) -> (Turns, String) {
    let folder = fresh(name);
    let turns = Turns::open(kernel(), &assets(), Path::new(&folder), Path::new(&menu()), Puzzle::JumbleOn)
        .expect("the session opens and `jumble.on` commits");
    (turns, folder)
}

/// ADR-D02 B18: a committed jumble twist carries its certified transform. Before the commit the letter's row names an
/// engine plane and an angle in (0, pi], and its moving set is exactly the pieces whose pose the commit changes.
#[test]
fn a_committed_jumble_twist_carries_its_certified_transform() {
    let (mut turns, _folder) = jumble_on("jumble-transform");
    let pose_ids = |turns: &mut Turns| turns.pose_index().expect("the head").1.expect("Jumble on").0;
    let before = pose_ids(&mut turns);
    // Menu item 0 is the identity, which turns no plane and has no swept preview; item 1 is a turn.
    let identity = turns.twist_transform(0, 0).expect("a row").expect("the identity is admissible");
    assert!(identity.plane.is_none() && identity.angle == 0.0, "the identity turns no plane");
    let row = turns.twist_transform(0, 1).expect("a row").expect("an admissible twist at the solved poses");
    assert!(row.plane.is_some(), "the engine names the twist's plane");
    assert!(row.angle > 0.0 && row.angle <= std::f32::consts::PI, "the angle {} lies in (0, pi]", row.angle);
    turns.twist_letter(0, 1).expect("the letter commits");
    let after = pose_ids(&mut turns);
    let changed: Vec<u32> = (0..before.len()).filter(|&p| before[p] != after[p]).map(|p| p as u32).collect();
    assert!(!changed.is_empty(), "the twist moved pieces");
    assert_eq!(row.moving.as_u32(), changed, "the certified moving set is the pieces the commit turned");
}

#[test]
fn a_twist_keeps_the_certified_rows_at_its_own_cut() {
    let (mut turns, folder) = jumble_on("keep-cut-rows");
    turns.set_grip(2, 0).expect("the grip");
    let Head::Jumbled(exact, state) = turns.head().expect("the head") else { panic!("Jumble on has poses") };
    let items = state.menu().expect("the menu").for_cap(&exact, 2).expect("cap 2's menu");
    let item = items.iter().position(|twist| twist.kidx.is_none()).expect("an off-lattice twist");
    turns.twist_letter(2, item as u64).expect("a pose move");
    assert!(matches!(turns.head().expect("the head"), Head::Jumbled(_, poses) if poses.off_lattice_count() > 0));
    let row = turns.twist_transform(2, 1).expect("the slice row").expect("cap 2 is admissible");
    turns.twist_transform(0, 1).expect("another cap's row");
    // These eight rows rank ahead of the slice and other cap. Neither of those can be warmed by read-ahead.
    for item in 2..=9 {
        turns.twist_transform(2, item).expect("a row at the twisted cap");
    }
    assert_eq!(turns.key_down("KeyK", false), Ok(Press::Committed));
    assert!(turns.twist_row_kept(2, 1), "the new head has the slice row before the shell reads it");
    assert!(!turns.twist_row_kept(0, 1), "another cut needs its own certification");
    assert_eq!(turns.twist_transform(2, 1).expect("the kept row"), Some(row.clone()));
    assert_eq!(turns.fresh_twist_transform(2, 1).expect("an exact read of the new head"), Some(row));
    drop(turns);
    let _ = std::fs::remove_dir_all(&folder);
}

/// Review finding B18-02: the row judges protection as the command layer judges a press. From solved with Jumble on and
/// orbit 0 protected, item 1 at cap 0 moves pieces that carry orbit 0, so the layer refuses the press
/// (`KN2:protection.piece_would_move`) and the row is the refused one (`None`, the C interface's status 0).
#[test]
fn a_twist_that_moves_a_protected_orbit_has_no_transform_row() {
    let (mut turns, _folder) = jumble_on("jumble-transform-protected");
    assert!(turns.twist_transform(0, 1).expect("a row").is_some(), "unprotected, item 1 is admissible");
    let orbits = json::object([("orbits", Value::Array(vec![Value::Int(0)]))]);
    let receipt = turns.invoke("protection.orbit.set", orbits).expect("the row is sent");
    assert!(
        matches!(receipt.status.name(), "completed" | "committed"),
        "protecting orbit 0: {}",
        receipt.status.name()
    );
    assert!(turns.twist_transform(0, 1).expect("a row").is_none(), "a protected orbit's pieces would move: no row");
    let refused = turns.twist_letter(0, 1).expect_err("the command layer refuses the press");
    assert!(refused.contains("piece_would_move"), "{refused}");
    assert!(turns.twist_transform(0, 0).expect("a row").is_some(), "the identity moves no piece and stays admissible");
}

/// LX-4, jumble-on half (a draft): a new jumble-on session commits `jumble.on` at once; the router's twist keys then
/// commit `jumble.twist.menu` with the same menu item as the row's `letter`, its cap and the layer's revision; a
/// repeat is no press; the retained state stays the one the crossing entered from; and the control at the close
/// replays the journal and the poses (the solved labels at revision 1, the solved poses at 2, one press each after).
#[test]
fn jumble_on_twist_keys_commit_the_menu_row_and_the_control_replays_the_poses() {
    let (mut turns, folder) = jumble_on("jumble-on-turns");
    assert_eq!(turns.puzzle(), Puzzle::JumbleOn);
    assert_eq!((Puzzle::JumbleOff.opened_at(), Puzzle::JumbleOn.opened_at()), (1, 2));
    assert_eq!(Puzzle::NAMES.map(Puzzle::from_name), [Some(Puzzle::JumbleOff), Some(Puzzle::JumbleOn)]);
    let solved = kernel().solved();
    assert_eq!(turns.state().expect("the retained state").digest(), solved.digest(), "entered from solved");
    let Head::Jumbled(exact, poses) = turns.head().expect("the head") else { panic!("Jumble on has a posed head") };
    assert_eq!(poses.off_lattice_count(), 0, "the solved poses");
    let entered = Head::Jumbled(exact, poses).digest();

    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    turns.key_up("KeyJ").expect("a key-up");
    assert_eq!(turns.key_down("Shift+KeyK", false), Ok(Press::Committed));
    turns.key_up("Shift+KeyK").expect("a key-up");
    assert_eq!(turns.key_down("KeyL", true), Ok(Press::None), "a repeat is no press");
    assert_eq!(turns.presses(), (2, 0));
    // The same keys with Jumble off commit `twist.apply`; each letter is the rotation Jumble off names for its key.
    let off_folder = fresh("jumble-off-turns");
    let mut off = Turns::open(kernel(), &assets(), Path::new(&off_folder), Path::new(&menu()), Puzzle::JumbleOff)
        .expect("a Jumble-off session");
    for chord in ["KeyJ", "Shift+KeyK"] {
        assert_eq!(off.key_down(chord, false), Ok(Press::Committed));
        off.key_up(chord).expect("a key-up");
    }
    assert_eq!(turns.committed().len(), off.committed().len());
    for (args, retained) in turns.committed().iter().zip(off.committed()) {
        assert!(retained.get("rotation").is_some(), "{}", retained.canonical());
        assert_eq!(args.get("letter"), retained.get("rotation"), "{}", args.canonical());
        assert_eq!(args.get("cap"), Some(&Value::Int(0)));
        assert!(args.get("rotation").is_none(), "no `twist.apply` argument");
        let mode = args.get("revision").and_then(|revision| revision.get("mode")).and_then(Value::as_str);
        assert_eq!(mode, Some("jumble_on"));
    }
    off.check(None);
    let _ = std::fs::remove_dir_all(&off_folder);
    let head = turns.head().expect("the head").digest();
    assert_ne!(head, entered, "the presses moved the poses");
    assert_eq!(turns.state().expect("the retained state").digest(), solved.digest(), "no retained twist");

    let control = turns.check(Some((4, head.clone())));
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    assert_eq!((int(&control, "committed"), int(&control, "other_changes")), (Some(2), Some(0)));
    for key in ["live", "reopened", "replayed", "expected_shown"] {
        assert_eq!(control.get(key).and_then(Value::as_str), Some(head.as_str()), "{key}");
    }
    let _ = std::fs::remove_dir_all(&folder);

    // The solved poses are revision 2's head: a frame of revision 2 shown last, before the press's frame came, is
    // the entry's digest, and the control still passes, since a shown frame may lag the head.
    let (mut turns, folder) = jumble_on("jumble-on-entered");
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let control = turns.check(Some((2, entered.clone())));
    assert_eq!(control.get("expected_shown").and_then(Value::as_str), Some(entered.as_str()));
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    let _ = std::fs::remove_dir_all(&folder);
}

/// LX-4, jumble-on half: the head's adoption is a jumbling bundle that c600-display's bundle check accepts (labels'
/// place taken by `pose_index`, `poses` and `pose_lattice`, one revision) and one posed plan that validates against
/// c600-display's declared jumbling context for the menu's identity block; with Jumble off it is the labels and the
/// retained plan under the declared Full context, as before.
#[test]
fn jumble_on_bundles_and_plans_pass_c600_display_validation() {
    let geometry = GeometryInput::load(&assets()).expect("the geometry");
    let limits = || LimitProfile::uniform(LIMITS, 1 << 40);
    let (mut turns, folder) = jumble_on("jumble-on-bundle");
    assert_eq!(turns.key_down("KeyL", false), Ok(Press::Committed));
    let head = turns.head().expect("the head");
    let (base, bundle, primitive) = adoption(&geometry, &head, 3).expect("the posed row");
    validate_engine_bundle(&bundle).expect("one revision, three arrays");
    assert_eq!((bundle.revision.identity.puzzle, bundle.revision.state), (Model::Jumbling, 3));
    let names: Vec<&str> = bundle.arrays.iter().map(|array| array.name.as_str()).collect();
    assert_eq!(names, ["pose_index", "poses", "pose_lattice"]);
    assert_eq!(base.digest, head.digest(), "the revision names the head's pose digest");
    let ctx = jumble::fixture_context(&geometry, base.identity.clone(), limits());
    let plan = publication(&geometry, primitive, &base);
    validate(&plan, &ctx).expect("the posed plan validates");
    turns.check(None);
    let _ = std::fs::remove_dir_all(&folder);

    let head = Head::Retained(kernel().solved());
    let (base, bundle, primitive) = adoption(&geometry, &head, 1).expect("the labels");
    validate_engine_bundle(&bundle).expect("the labels' bundle");
    assert_eq!(bundle.revision.identity.puzzle, Model::Full);
    validate(&publication(&geometry, primitive, &base), &produce::fixture_context(&geometry, limits()))
        .expect("the retained plan validates");
}

/// The core's record of a posed adoption of `bundle`: its revision, its pose count and its arrays' digests.
fn posed_record(bundle: &EngineBundle) -> (u64, u32, [String; 3]) {
    let digest = |name: &str| bundle.arrays.iter().find(|a| a.name == name).expect(name).array.desc.digest.clone();
    let count = bundle.arrays.iter().find(|a| a.name == "pose_lattice").expect("the lattice").array.rows();
    (bundle.revision.state, count as u32, [digest("pose_index"), digest("poses"), digest("pose_lattice")])
}

/// LX-4, jumble-on half, at the C interface (a draft): a jumble-on session commits `jumble.on`, and the core adopts
/// the posed bundle of the solved poses at revision 2 over the home labels: the pose arrays it received are those of
/// the layer's head (render/1 section 7). A twist key adopts the next poses at revision 3, and the view's publication
/// for it draws every slot, each stamped in the ID pass as its home slot + 1 (ADR-D02 B17; the plan still carries no
/// instance, J13).
#[test]
fn a_jumble_on_session_commits_jumble_on_and_the_core_adopts_its_posed_row() {
    let geometry = GeometryInput::load(&assets()).expect("the geometry");
    let run = Run::new();
    let folder = fresh("jumble-on-open");
    assert_eq!(run.open_as(M6H_PUZZLE_JUMBLE_ON, &folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert!(Path::new(&folder).join("objects").is_dir(), "the journal holds `jumble.on`");
    let (mut turns, layer) = jumble_on("jumble-on-open-layer");
    let (_, entered, _) = adoption(&geometry, &turns.head().expect("the head"), 2).expect("the posed row");
    assert_eq!(run.fake().adoptions.last(), Some(&(2, 0)), "the home labels: slot 0 shows sticker 0");
    assert_eq!(run.fake().posed, [posed_record(&entered)]);

    let prepared = run.fake().prepared.len();
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 3));
    run.settle();
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let (_, moved, _) = adoption(&geometry, &turns.head().expect("the head"), 3).expect("the posed row");
    assert_eq!(run.fake().posed.last(), Some(&posed_record(&moved)), "the press's poses");
    assert_ne!(run.fake().posed[0].2[0], run.fake().posed[1].2[0], "the press moved pieces to new poses");
    assert_eq!(run.fake().prepared.len(), prepared + 1, "the view is published again");
    let (_, instances, visibility) = run.fake().prepared.last().expect("a preparation").clone();
    assert!(visibility.iter().all(|&v| v == 1), "every slot drawn");
    assert_eq!(instances.len(), visibility.len(), "every slot pickable");
    assert!(instances.iter().all(|(&slot, &id)| id as usize == slot + 1), "each slot stamped as its home slot + 1");
    turns.check(None);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&layer);
}

/// A pick at target pixel `(x, y)` of the newest frame, answered by the fake's ID pass.
fn pick(run: &Run, x: u32, y: u32) -> M6hPick {
    let mut ticket = 0u64;
    // SAFETY: a live handle and a writable ticket.
    assert_eq!(unsafe { m6h_pick_request(run.host, x, y, &mut ticket) }, M6H_OK, "{}", last_error(run.host));
    let mut out = M6hPick::default();
    // SAFETY: a live handle and a writable row.
    assert_eq!(unsafe { m6h_pick_poll(run.host, ticket, &mut out) }, M6H_OK, "{}", last_error(run.host));
    assert_eq!(out.state, M6H_PICK_PENDING, "the ID pass has not run yet");
    run.fake().complete();
    // SAFETY: as above.
    assert_eq!(unsafe { m6h_pick_poll(run.host, ticket, &mut out) }, M6H_OK, "{}", last_error(run.host));
    // SAFETY: as above; an answered pick is forgotten.
    assert_eq!(unsafe { m6h_pick_poll(run.host, ticket, &mut M6hPick::default()) }, M6H_E_INVALID_ARGUMENT);
    out
}

/// ADR-D02 B17: a base sticker has its model piece and the occupied slot in the label projection after a turn.
#[test]
fn a_base_pick_resolves_to_its_slot() {
    let run = Run::new();
    let folder = fresh("base-pick");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    run.fake().complete();
    let frame = run.frame();
    assert_eq!((frame.engine_revision, frame.publication_revision), (2, 2));

    let layer = fresh("base-pick-layer");
    let mut turns = Turns::open(kernel(), &assets(), Path::new(&layer), Path::new(&menu()), Puzzle::JumbleOff)
        .expect("the base session opens");
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let state = turns.state().expect("the labels");
    let (slot, &label) = state
        .labels()
        .iter()
        .enumerate()
        .find(|&(slot, &label)| slot != label as usize)
        .expect("the twist moved a sticker");
    let sticker = label as u32;
    let geometry = GeometryInput::load(&assets()).expect("the geometry");
    let subject = StateRef::Snapshot(produce::revision(&geometry.identity, 2, &state));
    let projection = LabelProjection::new(state.labels(), state.digest());
    run.fake().place(10, 20, slot);
    let hit = pick(&run, 10, 20);
    assert_eq!((hit.state, hit.hit, hit.engine_revision, hit.lattice), (M6H_PICK_READY, 1, 2, 1));
    assert_eq!((hit.sticker, hit.piece), (sticker, geometry.slot_piece.as_u32()[sticker as usize]));
    assert_eq!(projection.slot(&subject, &ObjectId::Sticker(sticker)), Partial::Total(hit.slot));
    assert_ne!(hit.slot, hit.sticker, "a turned sticker sits in another slot");
    drop(turns);
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&layer);
}

/// ADR-D02 B17: a fixture pick waits for the opened head's ID resources, then hits without a committed key.
#[test]
fn a_jumble_fixture_is_pickable_as_soon_as_its_publication_installs() {
    let fixture = PathBuf::from(fresh("jumble-pick-fixture"));
    let record = fixture::write_for(Puzzle::JumbleOn, kernel(), &assets(), Path::new(&menu()), &fixture, &["KeyJ"])
        .expect("the fixture");
    let revision = int(&record, "revision").expect("the fixture revision") as u64;
    let folder = fresh("jumble-pick-reopen");
    copy_dir(&fixture.join("session"), Path::new(&folder));
    let run = Run::new();
    let path = text(fixture.join(fixture::RECORD));
    assert_eq!(run.reopen_as(M6H_PUZZLE_JUMBLE_ON, &folder, &menu(), &path), (M6H_OK, revision));

    let before = run.frame();
    assert_eq!((before.engine_revision, before.publication_revision), (revision, 1));
    let mut ticket = 0;
    // SAFETY: B17's request has a live handle and a writable ticket.
    assert_eq!(unsafe { m6h_pick_request(run.host, 10, 20, &mut ticket) }, M6H_E_UNAVAILABLE);
    assert_eq!(ticket, 0);

    run.fake().complete();
    let current = run.frame();
    assert_eq!((current.engine_revision, current.publication_revision), (revision, revision));
    assert_ne!(run.fake().submitted.last().expect("the frame").resource_set, 0);
    run.fake().place(10, 20, 5);
    let hit = pick(&run, 10, 20);
    assert_eq!((hit.state, hit.hit, hit.sticker, hit.engine_revision), (M6H_PICK_READY, 1, 5, revision));
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&fixture);
}

/// ADR-D02 B17: in a jumble-on session a pick resolves the sticker under the point to its piece and the slot it
/// occupies, through the pose projection, at the revision the frame drew. A point with no sticker is no hit.
#[test]
fn a_jumble_pick_resolves_to_its_piece() {
    let run = Run::new();
    let folder = fresh("jumble-pick");
    assert_eq!(run.open_as(M6H_PUZZLE_JUMBLE_ON, &folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let (mut turns, layer) = jumble_on("jumble-pick-layer");
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 3));
    run.settle();
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let Head::Jumbled(exact, state) = turns.head().expect("the head") else { panic!("a jumbled head") };
    // The posed publication of revision 3 becomes ready and the view installs it.
    run.fake().complete();
    run.settle();
    let frame = run.frame();
    assert_eq!((frame.engine_revision, frame.publication_revision), (3, 3));
    // The slots c600-display's pose projection gives (J13), which the host must answer.
    let projection = jumble::PoseProjection::new(&exact, &state).expect("the pose projection");
    let subject = StateRef::Snapshot(jumble::revision(&exact, &state, 3));
    let slot_of = |s: u32| match projection.slot(&subject, &ObjectId::Sticker(s)) {
        Partial::Total(slot) => slot,
        _ => M6H_NONE,
    };
    // A sticker of a piece the twist moved to another slot, and one it left at home.
    let moved = (0..exact.model.slot_piece.len() as u32)
        .find(|&s| {
            state.pose_of(exact.model.slot_piece[s as usize] as usize).kidx().is_some_and(|k| k != 0) && slot_of(s) != s
        })
        .expect("the twist moved a sticker to another slot");
    let still = (0..exact.model.slot_piece.len() as u32)
        .find(|&s| state.pose_of(exact.model.slot_piece[s as usize] as usize).kidx() == Some(0))
        .expect("the twist left a piece at home");
    run.fake().place(10, 20, moved as usize);
    run.fake().place(11, 20, still as usize);
    let hit = pick(&run, 10, 20);
    assert_eq!((hit.state, hit.hit, hit.engine_revision), (M6H_PICK_READY, 1, 3));
    assert_eq!((hit.sticker, hit.piece), (moved, exact.model.slot_piece[moved as usize]));
    assert_eq!(hit.lattice, 1);
    assert_eq!(hit.slot, slot_of(moved), "the pose projection's slot");
    assert_ne!(hit.slot, moved, "a turned piece's sticker sits in another slot");
    let home = pick(&run, 11, 20);
    assert_eq!((home.hit, home.sticker, home.slot), (1, still, still), "a piece at home occupies its home slots");
    let empty = pick(&run, 12, 20);
    assert_eq!((empty.state, empty.hit, empty.sticker, empty.piece), (M6H_PICK_READY, 0, M6H_NONE, M6H_NONE));
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&layer);
}

/// ADR-D02 B17: a pick whose frame drew a revision the head has since moved past is dropped as stale, never resolved
/// against the newer state; so is one the core finds stale. Without a frame there is nothing to pick.
#[test]
fn a_stale_jumble_pick_is_dropped() {
    let run = Run::new();
    let folder = fresh("jumble-pick-stale");
    assert_eq!(run.open_as(M6H_PUZZLE_JUMBLE_ON, &folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let mut ticket = 0u64;
    // SAFETY: a live handle and a writable ticket.
    assert_eq!(unsafe { m6h_pick_request(run.host, 1, 1, &mut ticket) }, M6H_E_UNAVAILABLE, "no frame yet");
    run.fake().complete();
    run.settle();
    let frame = run.frame();
    assert_eq!((frame.engine_revision, frame.publication_revision), (2, 2));
    run.fake().place(10, 20, 5);
    // SAFETY: as above.
    assert_eq!(unsafe { m6h_pick_request(run.host, 10, 20, &mut ticket) }, M6H_OK, "{}", last_error(run.host));
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 3));
    run.settle();
    run.fake().complete();
    let mut out = M6hPick::default();
    // SAFETY: a live handle and a writable row.
    assert_eq!(unsafe { m6h_pick_poll(run.host, ticket, &mut out) }, M6H_OK, "{}", last_error(run.host));
    assert_eq!(
        (out.state, out.hit, out.piece),
        (M6H_PICK_STALE, 0, M6H_NONE),
        "the twist moved the head past the frame"
    );
    // A point outside the frame is refused before the core is asked; a null ticket is refused.
    // SAFETY: as above.
    assert_ne!(unsafe { m6h_pick_request(run.host, 1 << 20, 0, &mut ticket) }, M6H_OK);
    // SAFETY: as above.
    assert_eq!(unsafe { m6h_pick_request(run.host, 1, 1, ptr::null_mut()) }, M6H_E_INVALID_ARGUMENT);
    let _ = std::fs::remove_dir_all(&folder);
}

/// LX-4's jumble-on fixture (a draft): the product's fixture keys all commit `jumble.twist.menu` after `jumble.on`,
/// the record names the puzzle and revision 2 plus the presses, a copy reopens with the fixture's head, and the
/// control replays the fixture's presses. At the C interface a jumble-on fixture opened as Jumble off is refused, and
/// opened as Jumble on the core adopts the fixture head's poses at the revision that counts its presses.
#[test]
fn a_jumble_on_fixture_records_its_puzzle_and_reopens_with_its_head() {
    let out = PathBuf::from(fresh("jumble-on-fixture"));
    let record = fixture::write_for(Puzzle::JumbleOn, kernel(), &assets(), Path::new(&menu()), &out, &fixture::KEYS)
        .expect("the fixture");
    assert_eq!(record.get("puzzle").and_then(Value::as_str), Some("jumble-on"));
    assert_eq!(int(&record, "revision"), Some(2 + fixture::KEYS.len() as i64));
    assert_eq!(record.get("control").and_then(|c| c.get("pass")), Some(&Value::Bool(true)));
    let record_path = out.join(fixture::RECORD);
    let read = fixture::read(&record_path).expect("the record reads");
    assert_eq!((read.puzzle, read.revision, read.committed.len()), (Puzzle::JumbleOn, 26, 24));

    let copy = fresh("jumble-on-fixture-copy");
    copy_dir(&out.join("session"), Path::new(&copy));
    let mut turns =
        Turns::reopen(kernel(), &assets(), Path::new(&copy), Path::new(&menu()), &read).expect("the copy reopens");
    let fixture_head = turns.head().expect("the head");
    assert_eq!(fixture_head.digest(), read.digest);
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let head = turns.head().expect("the head").digest();
    let control = turns.check(Some((27, head)));
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    assert_eq!(int(&control, "committed"), Some(25));
    let _ = std::fs::remove_dir_all(&copy);

    let path = text(record_path);
    let run = Run::new();
    let copy = fresh("jumble-on-fixture-off");
    copy_dir(&out.join("session"), Path::new(&copy));
    assert_eq!(run.reopen(&copy, &menu(), &path), (M6H_E_SESSION, 0));
    assert!(last_error(run.host).contains("puzzle is jumble-on, not jumble-off"), "{}", last_error(run.host));
    let copy = fresh("jumble-on-fixture-on");
    copy_dir(&out.join("session"), Path::new(&copy));
    let opened = run.reopen_as(M6H_PUZZLE_JUMBLE_ON, &copy, &menu(), &path);
    assert_eq!(opened, (M6H_OK, 26), "{}", last_error(run.host));
    let geometry = GeometryInput::load(&assets()).expect("the geometry");
    let (_, bundle, _) = adoption(&geometry, &fixture_head, 26).expect("the posed row");
    assert_eq!(run.fake().adoptions.last(), Some(&(26, 0)), "the home labels");
    assert_eq!(run.fake().posed, [posed_record(&bundle)], "the fixture head's poses at revision 26");
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_dir_all(&out);
}

/// The answer of the last call that gives one ([`m6h_answer`]).
fn answer_of(handle: *mut ShellHost) -> Value {
    let mut size = 0u32;
    // SAFETY: a null buffer only asks for the size.
    assert_eq!(unsafe { m6h_answer(handle, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: the buffer holds `size` bytes.
    assert_eq!(unsafe { m6h_answer(handle, buffer.as_mut_ptr(), size, &mut size) }, M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    json::parse(&buffer).expect("the answer is JSON")
}

/// The head's state digests through the C interface ([`m6h_state_digest`]).
fn state_digest(run: &Run) -> Value {
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_state_digest(run.host) }, M6H_OK, "{}", last_error(run.host));
    answer_of(run.host)
}

/// ADR-D02 B5: a word fixture commits each menu letter `[cap, item]` as `jumble.twist.menu` through the shell's route,
/// at any cap. Its record names the word and the head's state digests; a copy reopens with that head and those
/// digests, and the control replays the letters. The empty word's digests are the D02 sample `on-zero`'s, by which the
/// shell binds that sample. A letter outside the menu fails the writer.
#[test]
fn a_word_fixture_reopens_at_its_digest() {
    let letters = [[57u64, 17], [388, 44], [62, 46]];
    let out = PathBuf::from(fresh("word-fixture"));
    let record = fixture::write_word(kernel(), &assets(), Path::new(&menu()), &out, &letters).expect("the fixture");
    assert_eq!(record.get("puzzle").and_then(Value::as_str), Some("jumble-on"));
    assert_eq!(int(&record, "revision"), Some(2 + 3));
    assert_eq!(record.get("control").and_then(|c| c.get("pass")), Some(&Value::Bool(true)));
    let word = letters.iter().map(|&[cap, item]| Value::Array(vec![Value::Int(cap as i64), Value::Int(item as i64)]));
    assert_eq!(record.get("word"), Some(&Value::Array(word.collect())));
    let read = fixture::read(&out.join(fixture::RECORD)).expect("the record reads");
    let caps: Vec<_> = read.committed.iter().map(|args| args.get("cap").and_then(Value::as_i64)).collect();
    assert_eq!(caps, [Some(57), Some(388), Some(62)]);

    let copy = fresh("word-fixture-copy");
    copy_dir(&out.join("session"), Path::new(&copy));
    let mut turns =
        Turns::reopen(kernel(), &assets(), Path::new(&copy), Path::new(&menu()), &read).expect("the copy reopens");
    let digests = turns.state_digests().expect("the digests");
    assert_eq!(digests.get("digest").and_then(Value::as_str), Some(read.digest.as_str()));
    assert_eq!(Some(&digests), record.get("state_digests"));
    let control = turns.check(Some((5, read.digest.clone())));
    assert_eq!(control.get("pass"), Some(&Value::Bool(true)), "{}", control.canonical());
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_dir_all(&out);

    // The empty word: the solved poses, with the digests of the sample `on-zero`.
    let out = PathBuf::from(fresh("word-fixture-empty"));
    let record = fixture::write_word(kernel(), &assets(), Path::new(&menu()), &out, &[]).expect("the empty word");
    let sample =
        std::fs::read(checkout().join("tools/looklab/data/samples/jumble/on-zero/state.json")).expect("a file");
    let sample = json::parse(&sample).expect("the sample is JSON");
    let (sample, digests) = (sample.get("digests").expect("its digests"), record.get("state_digests").expect("ours"));
    assert_eq!(digests.get("digest"), sample.get("adapter"));
    for key in ["pose_ids_sha256", "pose_lattice_sha256"] {
        assert_eq!(digests.get(key), sample.get(key), "{key}");
    }
    let _ = std::fs::remove_dir_all(&out);

    // A letter outside the menu's 60 items does not commit, and the writer fails.
    let out = PathBuf::from(fresh("word-fixture-refused"));
    let error = fixture::write_word(kernel(), &assets(), Path::new(&menu()), &out, &[[0, 60]]).expect_err("refused");
    assert!(error.starts_with("letter 0: "), "{error}");
    let _ = std::fs::remove_dir_all(&out);
}

/// ADR-D02 B5: the head's state digests at the C interface follow the session: a twist changes them, an undo brings
/// back the earlier ones and a redo the later. With Jumble off the two pose digests are null; with no session the call
/// is refused.
#[test]
fn the_state_digest_follows_undo_and_redo() {
    let run = Run::new();
    // SAFETY: a live handle.
    assert_eq!(unsafe { m6h_state_digest(run.host) }, M6H_E_SESSION);
    let folder = fresh("state-digest");
    assert_eq!(run.open_as(M6H_PUZZLE_JUMBLE_ON, &folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let entered = state_digest(&run);
    assert!(entered.get("pose_ids_sha256").and_then(Value::as_str).is_some(), "{}", entered.canonical());
    assert_eq!(int(&entered, "off_lattice"), Some(0), "the solved poses are all on the lattice");
    assert_eq!(run.press("KeyJ").0, M6H_PRESS_COMMITTED);
    let twisted = state_digest(&run);
    assert_ne!(twisted.get("digest"), entered.get("digest"));
    assert_ne!(twisted.get("pose_ids_sha256"), entered.get("pose_ids_sha256"));
    assert!(int(&twisted, "off_lattice").is_some(), "{}", twisted.canonical());
    assert_eq!(run.press("Ctrl+KeyZ").0, M6H_PRESS_OTHER);
    assert_eq!(state_digest(&run), entered, "the undo");
    assert_eq!(run.press("Ctrl+KeyY").0, M6H_PRESS_OTHER);
    assert_eq!(state_digest(&run), twisted, "the redo");
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);

    let run = Run::new();
    let folder = fresh("state-digest-off");
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    let off = state_digest(&run);
    assert!(off.get("digest").and_then(Value::as_str).is_some());
    for key in ["pose_ids_sha256", "pose_lattice_sha256", "off_lattice"] {
        assert_eq!(off.get(key), Some(&Value::Null), "{key}");
    }
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);
}

/// ADR-D02 B18b: a session's host with Local open and installed, Global on the left half and Local on the right.
fn two_views(name: &str) -> (Run, String) {
    let run = Run::new();
    let folder = fresh(name);
    assert_eq!(run.open(&folder, &menu()), M6H_OK, "{}", last_error(run.host));
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(m6h_open_local(run.host), M6H_OK, "{}", last_error(run.host));
        run.fake().complete();
        assert_eq!(m6h_pump(run.host), M6H_OK);
        let (w, h) = (SIZE.0 / 2, SIZE.1);
        assert_eq!(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, w, h, 0), M6H_OK, "{}", last_error(run.host));
        assert_eq!(m6h_set_pane(run.host, 1, LOCAL.0, w as i32, 0, w, h, 0), M6H_OK, "{}", last_error(run.host));
    }
    (run, folder)
}

#[test]
fn two_views_publish_one_revision() {
    let (run, folder) = two_views("two-views");
    let first = run.frame();
    assert_eq!((first.panes, first.held, first.engine_revision, first.publication_revision), (2, 0, 1, 1));
    let before = run.fake().prepared.len();
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    // One adoption publishes both views: one preparation each, from the same bundle.
    let views: Vec<u64> = run.fake().prepared[before..].iter().map(|(view, _, _)| *view).collect();
    assert_eq!(views, [VIEW.0, LOCAL.0]);
    assert_eq!(run.fake().adoptions.last().map(|a| a.0), Some(2));
    run.fake().complete();
    let shown = run.frame();
    assert_eq!((shown.panes, shown.held, shown.engine_revision, shown.publication_revision), (2, 0, 2, 2));
    let input = *run.fake().submitted.last().expect("a frame");
    let panes = run.fake().submitted_panes.last().cloned().expect("a frame");
    assert_eq!(input.engine_revision, 2);
    assert_eq!(panes.iter().map(|p| p.view).collect::<Vec<_>>(), [VIEW.0, LOCAL.0]);
    assert!(panes.iter().all(|p| p.resource_set != 0), "both panes draw their installed sets of revision 2");
    let rows = run.present();
    assert_eq!(rows.last().map(|row| (row.sequence, row.engine_revision)), Some((shown.sequence, 2)));
    assert_eq!(run.close(2), (M6H_OK, 1), "{}", last_error(run.host));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_reference_never_holds_the_head_or_speaks_for_a_live_pane() {
    let (run, folder) = two_views("reference-hold");
    // SAFETY: the host and its shim are live and exclusively used here.
    unsafe {
        let slot = references::install(&mut *run.host);
        (*run.host).set_pane_reference(0, slot).unwrap();
        run.fake().hold_view = Some(VIEW.0);
        assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
        run.settle();
        run.fake().complete();
        let shown = run.frame();
        assert_eq!((shown.panes, shown.held, shown.engine_revision, shown.publication_revision), (2, 0, 2, 2));
        assert_eq!(run.fake().submitted.last().unwrap().view, LOCAL.0, "only Local is live");
        let panes = run.fake().submitted_panes.last().unwrap();
        assert_ne!(panes[0].resource_set, 0);
        assert_eq!((panes[1].view, panes[1].resource_set), (VIEW.0, 0));
        run.fake().complete();
        let source = (*run.host).pane_source(1).unwrap();
        assert_eq!((source.slot, source.revision), (slot, 1));
        assert_eq!((*run.host).pane_source(0).unwrap().slot, 0);
        (*run.host).set_pane_reference(1, slot).unwrap();
        let submitted = run.fake().submitted.len();
        assert_eq!(run.frame().held, 1, "no live pane can stamp this frame");
        (*run.host).set_pane_reference(0, 0).unwrap();
        assert_eq!(run.frame().held, 1, "the delayed Global is live again");
        assert_eq!(run.fake().submitted.len(), submitted);
        // What a held frame tells is the frame that stays on the screen, not the panes that are set now.
        (*run.host).set_pane_reference(0, slot).unwrap();
        assert_eq!(m6h_clear_pane(run.host, 1), M6H_OK);
        let held = run.frame();
        assert_eq!((held.held, held.panes, held.sequence), (1, 2, shown.sequence));
        let (w, h) = (SIZE.0 / 2, SIZE.1);
        assert_eq!(m6h_set_pane(run.host, 1, LOCAL.0, w as i32, 0, w, h, 0), M6H_OK, "{}", last_error(run.host));
        (*run.host).set_pane_reference(1, slot).unwrap();
        (*run.host).set_pane_reference(0, 0).unwrap();
        let mut ticket = 0;
        assert_eq!(m6h_pick_request(run.host, 1, 1, &mut ticket), M6H_E_UNAVAILABLE, "last drawn reference");
        run.fake().hold_view = None;
        run.fake().complete();
        assert_eq!(run.frame().held, 0);
        (*run.host).set_pane_reference(1, 0).unwrap();
        (*run.host).retire_reference(slot).unwrap();
        assert_eq!(run.frame().held, 0, "the legacy call resumes");
        assert!(run.fake().submitted_panes.last().unwrap().iter().all(|p| p.resource_set != 0));
    }
    drop(run);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_frame_never_mixes_revisions() {
    let (run, folder) = two_views("never-mixes");
    let first = run.frame();
    assert_eq!((first.panes, first.held, first.engine_revision), (2, 0, 1));
    // The fake core delays Local's activation: its preparation for the next revision stays pending.
    run.fake().hold_view = Some(LOCAL.0);
    assert_eq!(run.press("KeyJ"), (M6H_PRESS_COMMITTED, 2));
    run.settle();
    let submitted = run.fake().submitted.len();
    for _ in 0..3 {
        run.fake().complete();
        let held = run.frame();
        assert_eq!(held.held, 1, "Global shows revision 2 and Local revision 1: no frame");
        assert_eq!((held.sequence, held.engine_revision, held.panes), (first.sequence, 1, 2), "{held:?}");
    }
    assert_eq!(run.fake().submitted.len(), submitted, "a held frame submits nothing");
    // Local's preparation lands: the next frame draws both views at revision 2.
    run.fake().hold_view = None;
    run.fake().complete();
    let shown = run.frame();
    assert_eq!((shown.held, shown.engine_revision, shown.publication_revision), (0, 2, 2), "{shown:?}");
    assert!(shown.sequence > first.sequence);
    // Every composite frame the core took drew one revision: the fake core refuses a pane of another.
    let revisions: Vec<u64> = run.fake().submitted.iter().map(|input| input.engine_revision).collect();
    assert!(revisions.windows(2).all(|pair| pair[0] <= pair[1]), "{revisions:?}");
    let rows = run.present();
    assert_eq!(rows.last().map(|row| (row.sequence, row.engine_revision)), Some((shown.sequence, 2)));
    assert_eq!(run.close(2), (M6H_OK, 1), "{}", last_error(run.host));
    let _ = std::fs::remove_dir_all(&folder);
}

/// K2, package C2: a new key map takes the place of the old one whole. A map that is refused leaves every key as it was;
/// one that applies lets go of the keys that are held and of a prefix that waits for its second key.
#[test]
fn rebind_is_atomic_and_releases_held_input() {
    let folder = fresh("rebind");
    let kernel = Arc::new(Kernel::load(&checkout().join("assets")).expect("the model"));
    let open =
        Turns::open(kernel, &checkout().join("assets"), Path::new(&folder), Path::new(&menu()), Puzzle::JumbleOff);
    let mut turns = open.expect("the session");
    let bindings = turns.bindings().to_vec();
    let group = bindings.iter().find(|spec| spec.sequence.len() == 2).expect("a prefix group").clone();
    let undo = bindings.iter().find(|spec| spec.command == "session.undo").expect("the key of undo").clone();

    // Refused: undo's key a second time, after a binding that would hold alone.
    let new = BindingSpec::new(&["Ctrl+Alt+Shift+F11"], RoutingClass::Global, "display.frame.toggle", vec![]);
    let taken = BindingSpec { command: "display.frame.toggle".into(), args: vec![], ..undo };
    turns.rebind([bindings.clone(), vec![new.clone(), taken]].concat()).unwrap_err();
    assert_eq!(turns.bindings(), bindings);
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed), "the keys do what they did");
    assert_eq!(turns.key_down("KeyJ", true), Ok(Press::None), "held");

    // The old map waits for the group's second key. The new map does not: the second key is a key of its own.
    let ChordIntent::Physical(first) = group.sequence[0] else { panic!("a physical group") };
    assert_eq!(turns.key_down(&first.to_string(), false), Ok(Press::None));
    turns.rebind([bindings.clone(), vec![new]].concat()).expect("the new map");
    assert_eq!(turns.bindings().len(), bindings.len() + 1);
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed), "neither held nor the group's second key");
    let _ = turns.close(None);
    let _ = std::fs::remove_dir_all(&folder);
}

/// K2, never: a key that the solver bound to the switch goes past the queue of the turning keys. It is a key as the others
/// are: what is pressed before it goes by the old route and what is pressed after it by the new one, and held it switches
/// once.
#[test]
fn a_key_bound_to_the_switch_takes_its_turn_among_the_keys() {
    let folder = fresh("switch-key");
    let open = Turns::open(kernel(), &assets(), Path::new(&folder), Path::new(&menu()), Puzzle::JumbleOff);
    let mut turns = open.expect("the session");
    let to = |chord: &str, to: &str| {
        let word = Arg::Fixed(Value::String(to.to_owned()));
        BindingSpec::new(&[chord], RoutingClass::Global, "input.destination.set", vec![("destination", word)])
    };
    let bound = [turns.bindings().to_vec(), vec![to("F6", "draft"), to("F7", "live")]].concat();
    turns.rebind(bound).expect("the two keys");
    let mut press = |chord: &str| {
        let press = turns.key_down(chord, false).expect("routed");
        turns.key_up(chord).expect("let go");
        press
    };
    assert_eq!(press("KeyJ"), Press::Committed);
    assert_eq!([press("F6"), press("KeyJ"), press("KeyK")], [Press::None; 3]);
    assert_eq!([press("F7"), press("KeyJ")], [Press::None, Press::Committed]);
    assert_eq!(turns.key_down("F6", false), Ok(Press::None));
    turns.key_down("F7", false).expect("routed");
    assert_eq!(turns.key_down("F6", true), Ok(Press::None), "a held switch switches once");
    assert_eq!(turns.key_down("KeyJ", false), Ok(Press::Committed));
    let _ = turns.close(None);
    let _ = std::fs::remove_dir_all(&folder);
}
