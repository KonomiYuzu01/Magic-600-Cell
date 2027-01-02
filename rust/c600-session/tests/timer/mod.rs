//! Neither a lost answer nor a restored backup doubles a pause. A broken
//! timer line must never keep a solve from opening.
use super::*;
use c600_command::recording::{PlaybackState, Recorder};
use c600_command::{Fate, Reopen};

thread_local! {
    static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
struct Clock;
impl c600_command::Clock for Clock {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_secs(NOW.get())
    }
}

fn check(f: &Solve, seconds: i64, running: bool, interrupted: bool) {
    let time = f.layer.solve_time();
    assert_eq!(time.get("seconds"), Some(&Value::Int(seconds)));
    assert_eq!(time.get("running"), Some(&Value::Bool(running)));
    assert_eq!(time.get("interrupted"), Some(&Value::Bool(interrupted)));
}

const START: &str = "session.timer.start";
const PAUSE: &str = "session.timer.stop";

fn press(f: &mut Solve, row: &str) -> bool {
    let answer = f.press(row, object([]));
    assert!(!matches!(answer.status, Status::Refused(_)), "{row} {:?}", answer.status);
    landed(&answer)
}

fn running() -> (MemDisk, Solve) {
    let disk = MemDisk::new();
    let mut f = Solve::new(Box::new(disk.clone()));
    NOW.set(0);
    f.layer.set_clock(Box::new(Clock));
    assert!(press(&mut f, START));
    (disk, f)
}

#[test]
fn missing_torn_or_foreign_line_never_blocks_recovery() {
    for bytes in [None, Some(&b"cut"[..]), Some(&b"wrong 300\n"[..]), Some(&[1u8; 512][..])] {
        let (disk, mut f) = running();
        NOW.set(17);
        f.turn(&[1]);
        let at = f.digest();
        drop(f);
        if let Some(bytes) = bytes {
            disk.overwrite("timer", bytes);
        }
        let f = Solve::open(Box::new(disk.clone()));
        check(&f, 17, false, true);
        assert_eq!(f.digest(), at);
        assert_eq!(f.layer.position().order, 3);
        drop(f);
        let f = Solve::open(Box::new(disk));
        assert_eq!(f.layer.position().order, 3);
        check(&f, 17, false, false);
    }
}

#[test]
fn every_pause_write_leaves_a_single_pause() {
    let (disk, mut f) = running();
    NOW.set(24);
    let before = disk.writes();
    assert!(press(&mut f, PAUSE));
    let writes = disk.writes() - before;
    assert!(writes >= 2);
    for fault in [None, Some(Fault::Error), Some(Fault::Partial(7)), Some(Fault::Persisted)] {
        for lost in 0..=writes {
            let (disk, mut f) = running();
            NOW.set(24);
            let write = disk.writes() + lost;
            match fault {
                None => disk.fail_from(write),
                Some(fault) => disk.fail_write(write, fault),
            }
            let answered = press(&mut f, PAUSE);
            drop(f);
            disk.crash();
            let mut f = Solve::open(Box::new(disk));
            assert!(press(&mut f, PAUSE));
            let log = f.layer.store_mut().history().unwrap();
            assert_eq!(log.transactions.len(), 2, "{fault:?} {lost} {answered}");
            assert_eq!(log.transactions[1].row, PAUSE);
            let p = &log.transactions[1].records[0].value.as_ref().unwrap().payload;
            let interrupted = p.get("interrupted") == Some(&Value::Bool(true));
            assert!(!answered || !interrupted, "lost a confirmed pause at {fault:?} {lost}");
            check(&f, if interrupted { 0 } else { 24 }, false, interrupted);
        }
    }
}

#[test]
fn every_start_write_leaves_nothing_or_one_closed_stretch() {
    let (complete, _) = running();
    for fault in [None, Some(Fault::Error), Some(Fault::Partial(7)), Some(Fault::Persisted)] {
        let disk = MemDisk::new();
        let before = Solve::new(Box::new(disk.clone()));
        drop(before);
        for write in disk.writes()..=complete.writes() {
            let disk = MemDisk::new();
            let mut f = Solve::new(Box::new(disk.clone()));
            match fault {
                None => disk.fail_from(write),
                Some(fault) => disk.fail_write(write, fault),
            }
            let answered = press(&mut f, START);
            drop(f);
            disk.crash();
            let f = Solve::open(Box::new(disk.clone()));
            let order = f.layer.position().order;
            assert!(order == 2 || (!answered && order == 0), "{write} {fault:?}");
            if order == 2 {
                check(&f, 0, false, true);
            } else {
                assert_eq!(f.layer.solve_time().get("seconds"), Some(&Value::Null));
            }
            drop(f);
            assert_eq!(Solve::open(Box::new(disk)).layer.position().order, order);
        }
    }
}

#[test]
fn a_kill_during_the_recovery_pause_never_doubles_a_line() {
    let (disk, f) = running();
    drop(f);
    let before = disk.writes();
    drop(Solve::open(Box::new(disk.clone())));
    for n in 0..=disk.writes() - before {
        let (disk, f) = running();
        NOW.set(30);
        assert!(f.layer.store().timer_tick());
        drop(f);
        disk.fail_from(disk.writes() + n);
        if let Ok(store) = JournalStore::open(Box::new(disk.clone())) {
            drop(CommandLayer::open(common::kernel(), Table::h08(), secret(), store));
        }
        disk.heal();
        disk.end_holder();
        let f = Solve::open(Box::new(disk));
        assert_eq!(f.layer.position().order, 2);
        assert_eq!(f.layer.solve_time().get("seconds"), Some(&Value::Int(30)));
    }
}

#[test]
fn backup_preserves_one_pause_and_the_shared_log_omits_both_entries() {
    use c600_command::replay::{plan, JumblePolicy};
    let tmp = Temp::new("timer");
    let source = tmp.0.join("source");
    let mut f = Solve::new(Box::new(FsDisk::new(&source).unwrap()));
    f.layer.set_clock(Box::new(Clock));
    assert!(press(&mut f, START));
    NOW.set(8);
    f.turn(&[1]);
    NOW.set(19);
    assert!(press(&mut f, PAUSE));
    let (k, disk, run) = (common::kernel(), Fs::default(), AtomicBool::new(false));
    let log = c600_session::documents::session_log(&k, &Table::h08(), &f.layer.store_mut().history().unwrap()).unwrap();
    assert_eq!(log.moves.len(), 1);
    assert_eq!(log.moves[0].action.kind(), "commit");
    let film = plan(&source, None, None, k.clone(), None, JumblePolicy::Show, &mut || false).unwrap();
    assert_eq!((film.target, film.turns), (3, 1));
    let backup = Backup::new(&k, None, &disk);
    let (zip, folder) = (tmp.0.join("backup.zip"), tmp.0.join("restored"));
    backup.write(&f.layer.store().history_reader(), &source, &zip, &mut |_| {}, &run).unwrap();
    fs::create_dir(&folder).unwrap();
    backup.unpack(&zip, &folder, &mut |_| {}, &run).unwrap();
    let mut f = Solve::open(Box::new(FsDisk::new(&folder).unwrap()));
    assert!(press(&mut f, PAUSE));
    assert_eq!(f.layer.position().order, 3);
    check(&f, 19, false, false);
}

#[test]
fn a_kill_uses_the_last_line_and_a_gap_freezes_at_it() {
    for kill in [false, true] {
        let (disk, mut f) = running();
        for sec in [30, 60] {
            NOW.set(sec);
            assert!(f.layer.store().timer_tick());
            assert_eq!(disk.durable("timer"), None);
        }
        NOW.set(79);
        f.turn(&[2]);
        check(&f, 79, true, false);
        if kill {
            drop(f);
            f = Solve::open(Box::new(disk.clone()));
        } else {
            NOW.set(121);
            assert!(!f.layer.store().timer_tick());
            assert!(press(&mut f, PAUSE));
        }
        // The turn proves its own second, later than the last line.
        let sum = if kill { 79 } else { 60 };
        check(&f, sum, false, true);
        drop(f);
        let mut f = Solve::open(Box::new(disk.clone()));
        check(&f, sum, false, false);
        assert!(press(&mut f, START));
        drop(f);
        check(&Solve::open(Box::new(disk)), sum, false, true);
    }
}

/// Writes a playback beside the actions whose fate nobody knows, and has the journal read again, which decides it.
fn unknown_write(disk: &MemDisk, f: &Solve, landed: bool) {
    let mut recorder = f.layer.store().recorder();
    let at = disk.writes();
    disk.fail_write(at + u64::from(landed), if landed { Fault::Persisted } else { Fault::Error });
    disk.fail_write(at + 1 + u64::from(landed), Fault::Error);
    assert_eq!(recorder.save_playback("play", &PlaybackState::new("play#shell/1", "d", 0)), Fate::Unknown);
    assert_eq!(recorder.load().unwrap().playbacks.contains_key("play"), landed);
}

/// The time goes on over a write whose fate was unknown: its line is still written, a turn still proves its second, and a kill
/// takes none of it.
#[test]
fn a_write_of_unknown_fate_stops_no_running_time() {
    for landed in [false, true] {
        for turned in [false, true] {
            let what = format!("landed {landed}, turned {turned}");
            let (disk, mut f) = running();
            NOW.set(20);
            unknown_write(&disk, &f, landed);
            NOW.set(50);
            if turned {
                f.turn(&[1]);
            } else {
                assert!(f.layer.store().timer_tick(), "{what}: the line is written no more");
            }
            check(&f, 50, true, false);
            drop(f);
            check(&Solve::open(Box::new(disk)), 50, false, true);
        }
    }
}

/// A pause whose fate was unknown and that the journal has: nothing runs behind it, and its time stands.
#[test]
fn a_pause_of_unknown_fate_that_landed_ends_the_line() {
    for landed in [false, true] {
        let (disk, mut f) = running();
        NOW.set(24);
        assert!(f.layer.store().timer_tick());
        NOW.set(30);
        let at = disk.writes();
        // The record's object is written and synced before its frame.
        disk.fail_write(at + 2 + u64::from(landed), if landed { Fault::Persisted } else { Fault::Error });
        disk.fail_write(at + 3 + u64::from(landed), Fault::Error);
        assert!(!press(&mut f, PAUSE), "landed {landed}");
        let held = f.layer.store().recorder().load().is_ok();
        assert!(held && f.layer.store_mut().history().unwrap().transactions.len() == 1 + usize::from(landed));
        assert_eq!(f.layer.store().timer_tick(), !landed, "landed {landed}");
        drop(f);
        check(&Solve::open(Box::new(disk)), 30, false, !landed);
    }
}
