//! The D02 preview against real journal commits, with device-free capture of the core uploads.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use c600_display::jumble;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_shell_host::preview::*;
use c600_shell_host::turns::{Head, Puzzle, Turns};
use c600_shell_host::*;
use common::{functions, Shim};

#[derive(Debug, PartialEq)]
struct Uploaded {
    revision: u64,
    index: Vec<i32>,
    rows: Vec<f32>,
    lattice: Vec<i32>,
}

thread_local! {
    static POSES: RefCell<Option<Uploaded>> = const { RefCell::new(None) };
    static PHASE: RefCell<f32> = const { RefCell::new(0.0) };
}

unsafe extern "C" fn poses(
    _: *mut c_void,
    revision: u64,
    index: *const i32,
    pieces: u32,
    rows: *const f32,
    lattice: *const i32,
    count: u32,
    _: *const u8,
) -> i32 {
    POSES.with_borrow_mut(|set| {
        *set = if index.is_null() {
            None
        } else {
            // SAFETY: the host calls with full pose arrays, and the inputs live through this copy.
            Some(unsafe {
                Uploaded {
                    revision,
                    index: std::slice::from_raw_parts(index, pieces as usize).to_vec(),
                    rows: std::slice::from_raw_parts(rows, count as usize * 16).to_vec(),
                    lattice: std::slice::from_raw_parts(lattice, count as usize).to_vec(),
                }
            })
        };
    });
    0
}

unsafe extern "C" fn transform(
    _: *mut c_void,
    _: u64,
    _: *const f32,
    _: *const f32,
    _: f32,
    _: *const u8,
    _: u32,
    phase: f32,
) -> i32 {
    PHASE.with_borrow_mut(|out| *out = phase);
    0
}

struct Run {
    host: *mut ShellHost,
    shim: Box<Shim>,
}

impl Run {
    fn new(assets: &Path, menu: &Path, folder: &Path, puzzle: u32) -> (Self, u64) {
        let mut shim = Box::new(Shim { fake: FakeCore::on_surface(common::support::SIZE), pad: 0 });
        let mut host = null_mut();
        let assets = assets.to_str().unwrap();
        let menu = menu.to_str().unwrap();
        let folder = folder.to_str().unwrap();
        let mut revision = 0;
        // SAFETY: the shim remains alive until after the host is destroyed. All bytes and outputs are live.
        unsafe {
            let code =
                m6h_create(&functions(), (&mut *shim as *mut Shim).cast(), assets.as_ptr(), assets.len(), &mut host);
            assert_eq!(code, M6H_OK, "{}", read_text(host, m6h_last_error));
            let run = Self { host, shim };
            run.ok(m6h_preview_bind(host, Some(poses), Some(transform)));
            run.ok(m6h_open_session(
                host,
                puzzle,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                null(),
                0,
                &mut revision,
            ));
            (run, revision)
        }
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", read_text(self.host, m6h_last_error));
    }

    fn answer(&self) -> Value {
        json::parse(read_text(self.host, m6h_answer).as_bytes()).unwrap()
    }

    fn head(&self) -> Value {
        // SAFETY: the handle is live and exclusively used.
        self.ok(unsafe { m6h_state_digest(self.host) });
        self.answer()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the host and its core shim are both live through destroy.
        unsafe { m6h_destroy(self.host) };
        let _ = &self.shim;
    }
}

fn read_text(
    host: *mut ShellHost,
    read: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32,
) -> String {
    let mut size = 0;
    // SAFETY: ask for the length, then supply exactly that many writable bytes.
    unsafe {
        read(host, null_mut(), 0, &mut size);
        let mut buffer = vec![0; size as usize];
        assert_eq!(read(host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
        assert_eq!(buffer.pop(), Some(0));
        String::from_utf8(buffer).unwrap()
    }
}

/// The same arguments in the session of `revision`: two sessions never share a name, and all else has to be equal.
fn in_session(args: &Value, revision: &Value) -> Value {
    let name =
        |revision: &Value| revision.get("session").and_then(Value::as_str).expect("the revision's session").to_owned();
    let own = name(args.get("revision").expect("the arguments' revision"));
    assert_ne!(own, name(revision), "two sessions share a name");
    let text = args.canonical().replace(&own, &name(revision));
    json::parse(text.as_bytes()).unwrap()
}

/// A folder no other test of this process uses. The tests run on parallel threads and all open a `control` session
/// in their folder, and two of them can read the same clock tick (Windows counts in 100 ns), so a counter keeps their
/// folders apart.
fn fresh() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("d02-preview-{}-{unique}-{n}", std::process::id()))
}

#[test]
fn a_slice_checks_the_selected_item_without_committing() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = repo.join("assets");
    let menu = repo.join("research/jumbling/fixtures/wj-I_a.json");
    let folder = fresh();
    let (run, revision) = Run::new(&assets, &menu, &folder.join("slice"), M6H_PUZZLE_JUMBLE_ON);
    let head = run.head();
    let (cap, item) = (150, 13);
    // SAFETY: the live handle is exclusively used by this test.
    unsafe {
        assert_eq!(m6h_slice_check(run.host, revision + 1, cap, item), M6H_E_UNAVAILABLE);
        let checked = loop {
            run.ok(m6h_slice_check(run.host, revision, cap, item));
            let answer = run.answer();
            if answer.get("status").and_then(Value::as_str) != Some("pending") {
                break answer;
            }
            std::thread::yield_now();
        };
        assert_eq!(checked.get("letter_cap"), Some(&Value::Int(i64::from(cap))));
        assert_eq!(checked.get("applied_letters"), Some(&Value::Int(1)));
        assert!(checked.get("rim_after").and_then(|r| r.get("N_c")).and_then(Value::as_i64).is_some());
        assert_eq!(run.head(), head);
        let kernel = Arc::new(Kernel::load(&assets).unwrap());
        let mut control = Turns::open(kernel, &assets, &folder.join("control"), &menu, Puzzle::JumbleOn).unwrap();
        control.twist_letter(cap, item).unwrap();
        let Head::Jumbled(exact, state) = control.head().unwrap() else { panic!("Jumble on") };
        assert_eq!(checked.get("end_digest").and_then(Value::as_str), Some(state.digest(&exact).as_str()));
        let menu = state.menu().unwrap().for_cap(&exact, cap as usize).unwrap();
        assert_eq!(menu.len(), 60);
        for (item, twist) in menu.iter().enumerate() {
            assert_eq!(jumble::swept_plane(twist).unwrap().is_some(), item != 0, "item {item}");
        }
    }
}

#[test]
fn three_letters_preview_the_same_prefixes_as_the_menu_row() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = repo.join("assets");
    let menu = repo.join("research/jumbling/fixtures/wj-I_a.json");
    let folder = fresh();
    let (run, revision) = Run::new(&assets, &menu, &folder.join("preview"), M6H_PUZZLE_JUMBLE_ON);
    let head = run.head();
    let letters = [[0, 1], [0, 2], [0, 3]];
    // SAFETY: every handle is live, the arrays and outputs match their FFI lengths, and the calls are serial.
    unsafe {
        run.ok(m6h_preview_build(run.host, letters.as_ptr(), letters.len() as u32));
        let preview = run.answer();
        let id = preview.get("id").and_then(Value::as_i64).unwrap() as u64;
        assert_eq!(preview.get("before"), head.get("digest"));
        // D02-01 and D02-06: the word commit's revision and protected orbits, and a protection line that names its source.
        assert_eq!(preview.get("protected_orbits"), Some(&Value::Array(Vec::new())));
        assert_eq!(preview.get("protection").and_then(Value::as_str), Some("No orbit protected in the command layer"));
        let layer_revision = preview.get("layer_revision").cloned().expect("the preview's layer revision");
        assert_ne!(layer_revision, Value::Null);
        assert_eq!(run.head(), head, "building the preview changed the head's digest or pieces");
        run.ok(m6h_preview_report(run.host));
        assert_eq!(run.answer().get("head_revision"), Some(&Value::Int(revision as i64)));
        let steps = preview.get("steps").and_then(Value::as_array).unwrap();

        let kernel = Arc::new(Kernel::load(&assets).expect("the shipped model"));
        let mut control = Turns::open(kernel, &assets, &folder.join("control"), &menu, Puzzle::JumbleOn).unwrap();
        let mut prefix = vec![0u8; 177_120];
        let mut actual = prefix.clone();
        for (n, ([cap, item], step)) in letters.into_iter().zip(steps).enumerate() {
            let transform = control.twist_transform(cap, u64::from(item)).unwrap().unwrap();
            for piece in transform.moving.as_u32() {
                prefix[piece as usize] = 1;
            }
            run.ok(m6h_preview_prefix_moved(run.host, id, (n + 1) as u32, actual.as_mut_ptr(), actual.len() as u32));
            assert_eq!(actual, prefix, "the prefix must cover the union of its exact steps");
            control.twist_letter(cap, u64::from(item)).unwrap();
            let Head::Jumbled(exact, state) = control.head().unwrap() else { panic!("Jumble on") };
            assert_eq!(step.get("digest").and_then(Value::as_str), Some(state.digest(&exact).as_str()));
            let posed = jumble::posed(&exact, &state).unwrap();
            run.ok(m6h_preview_scrub(run.host, id, (n + 1) as u32, 0.0));
            POSES.with_borrow(|set| {
                assert_eq!(
                    set.as_ref(),
                    Some(&Uploaded {
                        revision,
                        index: posed.pose_index.as_i32(),
                        rows: posed.poses.as_f32(),
                        lattice: posed.pose_lattice.as_i32(),
                    })
                )
            });
        }
        assert_eq!(run.head(), head, "scrubbing committed a twist");
        assert_ne!(preview.get("after"), head.get("digest"));
        run.ok(m6h_preview_scrub(run.host, id, 0, 0.5));
        PHASE.with_borrow(|phase| assert_eq!(*phase, 0.5));
        run.ok(m6h_preview_clear(run.host));
        POSES.with_borrow(|set| assert!(set.is_none()));
        assert_ne!(m6h_preview_scrub(run.host, id, 0, 0.0), M6H_OK);
        assert_eq!(run.head(), head);

        run.ok(m6h_preview_build(run.host, letters.as_ptr(), letters.len() as u32));
        let second = run.answer().get("id").and_then(Value::as_i64).unwrap() as u64;
        assert!(second > id);
        assert_ne!(m6h_preview_args(run.host, id, 0), M6H_OK, "opening a new preview left the old one eligible");
        assert_ne!(m6h_preview_prefix_moved(run.host, id, 1, actual.as_mut_ptr(), actual.len() as u32), M6H_OK);
        let row = b"jumble.twist.menu";
        for (step, expected) in control.committed().iter().enumerate() {
            // The two sessions differ in their names and their epochs alone, which every opening draws at random.
            let mut expected = in_session(expected, &layer_revision);
            let Value::Object(fields) = &mut expected else { panic!("{expected:?}") };
            let Some(Value::Object(at)) = fields.get_mut("revision") else { panic!("no revision") };
            at.insert("epoch".to_owned(), layer_revision.get("epoch").cloned().expect("the run's epoch"));
            run.ok(m6h_preview_args(run.host, second, step as u32));
            assert_eq!(run.answer(), expected, "the preview's arguments differ from Turns::twist_letter");
            if step == 0 {
                assert_eq!(run.answer().get("revision"), Some(&layer_revision), "the preview's layer revision");
            }
            let args = expected.canonical();
            let mut job = 0;
            run.ok(m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job));
            let receipt = run.answer();
            assert_eq!(
                receipt.get("status").and_then(|s| s.get("name")).and_then(Value::as_str),
                Some("committed"),
                "{receipt:?}"
            );
        }
        assert_eq!(run.head().get("digest"), preview.get("after"));
        run.ok(m6h_preview_report(run.host));
        assert_eq!(run.answer().get("head_revision"), Some(&Value::Int(revision as i64 + 3)));
        run.ok(m6h_preview_clear(run.host));

        let (off, _) = Run::new(&assets, &menu, &folder.join("off"), M6H_PUZZLE_JUMBLE_OFF);
        let off_head = off.head();
        assert_eq!(m6h_preview_build(off.host, letters.as_ptr(), letters.len() as u32), M6H_E_SESSION);
        assert!(read_text(off.host, m6h_last_error).contains("needs Jumble on"));
        assert_eq!(off.head(), off_head);
    }
}

/// P5-H: a repair that a closed layer refuses is not built, and one that was built takes no press once a layer was closed.
#[test]
fn a_closed_layer_stands_in_the_way_of_a_repair() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = repo.join("assets");
    let menu = repo.join("research/jumbling/fixtures/wj-I_a.json");
    let folder = fresh();
    let (run, _) = Run::new(&assets, &menu, &folder.join("layer"), M6H_PUZZLE_JUMBLE_ON);
    let kernel = Kernel::load(&assets).expect("the shipped model");
    let letters = [[0u32, 1], [0, 2]];
    let close = |name: &str, member: usize| {
        let list = |members: &[i64]| Value::Array(members.iter().map(|&n| Value::Int(n)).collect());
        let holds = json::object([
            ("places", list(&[])),
            ("pieces", list(&[member as i64])),
            ("groups", list(&[])),
            ("orbits", list(&[])),
        ]);
        let args = json::object([("name", Value::String(name.into())), ("holds", holds), ("on", Value::Bool(true))]);
        let (row, args, mut job) = (b"protection.layer.save", args.canonical(), 0);
        // SAFETY: the live handle is exclusively used by this test, and the texts match their lengths.
        run.ok(unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let receipt = run.answer();
        let status = receipt.get("status").and_then(|status| status.get("name")).and_then(Value::as_str);
        assert_eq!(status, Some("completed"), "{receipt:?}");
    };
    let mut moved = vec![0u8; 177_120];
    // SAFETY: the live handle is exclusively used by this test, and each array matches its count.
    unsafe {
        let build = || m6h_preview_build(run.host, letters.as_ptr(), letters.len() as u32);
        run.ok(build());
        let id = run.answer().get("id").and_then(Value::as_i64).unwrap() as u64;
        run.ok(m6h_preview_prefix_moved(run.host, id, 2, moved.as_mut_ptr(), moved.len() as u32));
        let piece = |moves: u8| (0..moved.len()).find(|&at| moved[at] == moves && kernel.position_orbits()[at] >= 0);
        let (still, mover) = (piece(0).unwrap(), piece(1).unwrap());
        run.ok(m6h_preview_args(run.host, id, 0));
        close("Far", still);
        assert_ne!(m6h_preview_args(run.host, id, 0), M6H_OK, "what is locked has changed since it was built");
        run.ok(build());
        let preview = run.answer();
        assert_eq!(preview.get("protection").and_then(Value::as_str), Some("Command-layer locks unchanged"));
        run.ok(m6h_preview_args(run.host, preview.get("id").and_then(Value::as_i64).unwrap() as u64, 0));
        close("Near", mover);
        assert_eq!(build(), M6H_E_SESSION);
        assert!(read_text(run.host, m6h_last_error).contains("Twist 1 refused"));
    }
}

// D02-02: the host builds a repair witness only, c·x, d·y and c·z unless z is the identity.
#[test]
fn a_preview_is_a_two_or_three_twist_witness() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let assets = repo.join("assets");
    let menu = repo.join("research/jumbling/fixtures/wj-I_a.json");
    let folder = fresh();
    let (run, _) = Run::new(&assets, &menu, &folder.join("witness"), M6H_PUZZLE_JUMBLE_ON);
    let head = run.head();
    let pair = [[0u32, 1], [0, 2]];
    // SAFETY: the live handle is exclusively used by this test, and each array matches its count.
    unsafe {
        for letters in [&[[0u32, 1]][..], &[[0, 1], [0, 2], [0, 3], [0, 4]][..]] {
            assert_eq!(m6h_preview_build(run.host, letters.as_ptr(), letters.len() as u32), M6H_E_INVALID_ARGUMENT);
            assert!(read_text(run.host, m6h_last_error).contains("two or three twists"));
        }
        run.ok(m6h_preview_build(run.host, pair.as_ptr(), pair.len() as u32));
        assert_eq!(run.answer().get("steps").and_then(Value::as_array).map(<[Value]>::len), Some(2));
        run.ok(m6h_preview_clear(run.host));
    }
    assert_eq!(run.head(), head);
}
