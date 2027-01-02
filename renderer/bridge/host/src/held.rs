//! Why a turn that the solver asked for has no picture (K2, draft; ADR-D01.65, revision 7): the closed locks that it would
//! touch, or the pieces that cross the cut of its cap. [`crate::m6h_turn_transform`] says only that there is no such turn.
//!
//! [`m6h_turn_held`] reads the session's head and asks the one judge of the locks, as the commit of that turn would. It
//! makes no turn, writes nothing, and names no other turn that would pass.
//!
//! ## An answer
//!
//! `{"version", "revision", "touched", "cap", "blocked_by", "message"}`. `revision` is the engine revision that was
//! handed to the head which was read. `touched` has the form that a preview's effect and a refusal have
//! (`c600_command::layer::locks::Judged::touched`): each lock with the turn, which is 1 under Strict and null under Net,
//! and its pieces. `cap` is null but where the cut of this cap is crossed with Jumble on: then `blocked_by` has every piece
//! that crosses it, and `message` says so. Where nothing holds the turn, `touched` is empty and `cap` is null.

use c600_command::layer::locks::{End, Judged, Motion};
use c600_jumble::rotation;
use c600_jumble::state::Status;
use c600_kernel::json::{self, Value};
use c600_kernel::request::MenuPin;

use crate::turns::{binding, menu_letter, Turns};
use crate::{with_host, ShellHost, M6H_E_SESSION};

/// The version of this module's answers.
pub const HELD_VERSION: i64 = 1;

/// The cap and the pieces that cross its cut, ascending.
type Crossed = Option<(u32, Vec<u32>)>;

/// What holds the turn `item` of the pinned menu at cap `cap` from the head.
fn holds(turns: &mut Turns, cap: u32, item: u64) -> Result<(Judged, Crossed), String> {
    let menu = turns.pinned_menu()?;
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let args = json::object([("cap", Value::Int(i64::from(cap))), ("letter", menu_letter(&pin, item))]);
    let session = turns.session().ok_or("the session is closed")?;
    let (exact, layer) = (session.exact, session.layer);
    let turn = rotation::resolve(exact, Some(&menu), &binding(&args, "letter")?)
        .map_err(|refusal| format!("the letter [{cap}, {item}] does not resolve: {refusal:?}"))?;
    let told = |error: c600_command::Error| format!("{}: {}", error.code, error.detail);
    let Some(jumbled) = layer.jumbled() else {
        // A turn of the menu that leaves the grid is no turn without Jumble, and no lock is the reason for that.
        let word = rotation::retained_word(exact, &turn).ok().filter(|word| !word.is_empty());
        let judged = word.map_or(Ok(Judged::Free), |word| layer.judges_turn(&word));
        return Ok((judged.map_err(told)?, None));
    };
    let (base, mut state) = (jumbled.state(), jumbled.state().clone());
    let engine = |error| format!("the jumbling engine failed: {error:?}");
    match state.apply(exact, &turn.twist, None, &[]).map_err(engine)?.status {
        Status::Admissible => {
            let motion = Motion::Turns { context: exact, base, word: &[turn.twist], end: End::At(&state) };
            Ok((layer.locks().judge(motion).map_err(told)?, None))
        }
        Status::Blocked => {
            let crossing = state.straddler_set(exact, cap as usize, None).map_err(engine)?.pieces;
            Ok((Judged::Free, Some((cap, crossing))))
        }
        _ => Ok((Judged::Free, None)),
    }
}

fn answer(revision: u64, (judged, crossed): (Judged, Crossed)) -> Value {
    let message = crossed.as_ref().map(|(cap, pieces)| match pieces.len() {
        1 => format!("The turn is blocked: 1 piece crosses cap {cap}'s cut"),
        n => format!("The turn is blocked: {n} pieces cross cap {cap}'s cut"),
    });
    let (cap, pieces) = crossed.map_or((None, Vec::new()), |(cap, pieces)| (Some(cap), pieces));
    json::object([
        ("version", Value::Int(HELD_VERSION)),
        ("revision", Value::Int(revision as i64)),
        ("touched", judged.touched()),
        ("cap", cap.map_or(Value::Null, |cap| Value::Int(i64::from(cap)))),
        ("blocked_by", Value::Array(pieces.into_iter().map(|piece| Value::Int(i64::from(piece))).collect())),
        ("message", message.map_or(Value::Null, Value::String)),
    ])
}

/// Writes what holds the turn `item` of the pinned menu at cap `cap` from the session's head ([`crate::m6h_answer`]; the
/// module's documentation has the form), with or without Jumble. The solve is as it was.
///
/// # Safety
///
/// The handle is live and exclusively owned.
#[no_mangle]
pub unsafe extern "C" fn m6h_turn_held(handle: *mut ShellHost, cap: u32, item: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let held = holds(shell.turns_read()?, cap, item).map_err(|error| (M6H_E_SESSION, error))?;
            shell.answer = answer(shell.assigned, held).canonical();
            Ok(())
        })
    }
}
