//! What must hold between the packages of the round of the ADR changes (owner, 31 December 2026): one solve that holds
//! everything they add goes through each way out of a solve and back into one, and every record is compared with what
//! stood before. Each package has its own tests; these are the seams. What must never happen:
//!
//! 1. A record is lost in silence: either it is there again, or the answer names it or counts it.
//! 2. An undo or a redo opens or closes a lock, or a closed layer is changed by a way round it.
//! 3. The program chooses a step of the solving.
//! 4. An older file does not open, or an older program takes a newer one for its own.

#[path = "seams/full.rs"]
mod full;
#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;

use std::path::{Path, PathBuf};

use c600_kernel::json::Value;

use full::*;

/// Sends the same solve through `way` and answers how it stood before, and the folder in which it stands afterwards.
fn through(name: &str, way: impl FnOnce(&Path, &Path) -> PathBuf) -> (Temp, Stand, Stand) {
    let tmp = Temp::new(name);
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let after = Stand::of(&way(&tmp.0, &solve));
    (tmp, before, after)
}

/// The solve of these tests holds every kind of record of the round. A kind that comes later has to be put into it.
#[test]
fn the_solve_holds_everything() {
    let tmp = Temp::new("everything");
    let solve = full(&tmp.0);
    let stand = records(&solve);
    let without: Vec<_> = KINDS.iter().filter(|kind| !stand.keys().any(|name| name.starts_with(**kind))).collect();
    assert!(without.is_empty(), "the solve holds no {without:?}");
    let host = resumed(&solve);
    for (row, args) in NOT_BUILT {
        let receipt = host.invoke(row, &parsed(args)).unwrap();
        let code = at(&receipt, "status/error/code");
        assert_eq!(code, &text("KN5:input.row_not_built"), "{row} is built now: the solve has to hold what it keeps");
    }
}

/// Closed and opened again, all of it stands as the host had it that wrote it, and the opening writes nothing that the
/// solver did not do.
#[test]
fn closed_and_opened_again() {
    let tmp = Temp::new("again");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    another_day(&host);
    let live = seen(&host);
    host.close().unwrap();
    let first = Stand::of(&solve);
    let mut opened = first.seen.clone();
    let refused = opened.remove("a turn against a closed layer").unwrap();
    assert_eq!(at(&refused, "code"), &text("KN2:protection.piece_would_move"));
    assert_eq!(lost(&live, &opened), Vec::<String>::new());
    assert_eq!(first.lost(&Stand::of(&solve)), Vec::<String>::new());
}

/// A backup that is brought back is the same solve in every record, and the solve that it was made of stays as it is.
#[test]
fn a_backup_brought_back() {
    let (tmp, before, after) = through("backup", |root, solve| {
        let host = resumed(solve);
        let (kept, back) = (root.join("kept"), root.join("back"));
        std::fs::create_dir(&kept).unwrap();
        let started = host.backup_start(&kept).unwrap();
        let receipt = ended_of(&host, &started);
        assert_eq!(at(&receipt, "code"), &Value::Null, "{}", receipt.canonical());
        host.bring_back(&kept, &back, &menu()).unwrap();
        host.close().unwrap();
        back
    });
    assert_eq!(before.lost(&after), Vec::<String>::new());
    assert_eq!(before.lost(&Stand::of(&tmp.0.join("solve"))), Vec::<String>::new());
}
