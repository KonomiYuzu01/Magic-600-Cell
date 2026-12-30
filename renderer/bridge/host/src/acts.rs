//! A row of the solver's that takes long, beside the frame (K2, 29 Dec 2026).
//!
//! The commit of a scramble, the undo of one and a return over hundreds of entries take seconds. [`m6h_act`] is
//! [`crate::services::m6h_invoke_on`] for such rows. It asks the command layer what the row is going to cost
//! ([`c600_command::CommandLayer::effort_of`]) before anything of it is done. A row that is short runs in the call, as
//! ever. A long one goes to the worker that has the posted keys ([`crate::keys`]), which hands it to the layer as the
//! call would have: the same command, the same checks and one write.
//!
//! Until it is done the session is with that worker. Every call that needs the session is refused then, with
//! `KN7:busy.lane_full` and one plain sentence, and nothing of it is done later, so no other command comes between. The
//! frame goes on with the head that it has. The stop of a session's job is kept until then. The end of the session waits
//! for the act, and a program that dies meanwhile leaves the journal before it or after it, as after any command.

use c600_kernel::json::{self, Value};

use crate::keys::Input;
#[doc(hidden)]
pub use crate::keys::{ActStep, Watch};
use crate::{lifecycle, services, utf8, with_host, ShellHost, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, M6H_OK};

impl ShellHost {
    /// The input that takes long now, for [`m6h_act_state`].
    fn long_act(&mut self) -> Value {
        let number = |n: u64| Value::Int(n as i64);
        self.keys.long().map_or(Value::Null, |long| {
            let done = long.done.load(std::sync::atomic::Ordering::Relaxed);
            json::object([
                ("ticket", number(long.ticket)),
                ("row", Value::String(long.row.clone())),
                ("what", Value::String(long.what().to_owned())),
                ("done", number(done)),
                ("total", number(long.total)),
            ])
        })
    }

    /// Calls `watch` at every step of an input that takes long, on its worker, so that a test can hold it there.
    #[doc(hidden)]
    pub fn watch_acts(&mut self, watch: Watch) {
        self.keys.watch = Some(watch);
    }
}

/// [`crate::services::m6h_invoke_on`] of a row that may take long. `*out_ticket` is 0 for one that did not: the call has
/// answered as that one does. Otherwise the row runs on, `*out_ticket` is its number, and the call has no answer.
/// [`m6h_act_state`] says how far it is. [`crate::m6h_key_poll`] answers the ticket when the row has ended, and its
/// receipt is there then ([`crate::results::m6h_receipts`]), which alone says how.
///
/// # Safety
///
/// As [`crate::services::m6h_invoke_on`]; `out_ticket` is null, which is refused, or writable.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn m6h_act(
    handle: *mut ShellHost,
    expect: *const u8,
    expect_len: usize,
    row: *const u8,
    row_len: usize,
    args: *const u8,
    args_len: usize,
    out_job: *mut u64,
    out_ticket: *mut u64,
) -> i32 {
    if handle.is_null() || out_job.is_null() || out_ticket.is_null() {
        return M6H_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        out_job.write(0);
        out_ticket.write(0);
        // An edit may come meanwhile, as in the other call, which enters for itself.
        let Ok(admission) = services::Admission::enter(handle) else { return M6H_E_SESSION };
        let (mut ticket, object) = (0, |text: &str| json::parse(text.as_bytes()).ok());
        let code = with_host(handle, |shell| {
            let (expect, row) = (utf8(expect, expect_len, "expect")?, utf8(row, row_len, "row")?);
            // What is wrong with a text that does not read, the other call says.
            let args = if args_len == 0 { None } else { object(utf8(args, args_len, "arguments")?) };
            let (Some(expect), Some(args)) = (object(expect), args) else { return Ok(()) };
            shell.drain_keys()?;
            admission.after_drain(&shell.opening);
            // So it does where the window shows another opening, and where the row leaves the open solve.
            if expect != json::object([("opening", Value::String(shell.opening.clone()))])
                || lifecycle::routed(shell, row, &args)
                || !shell.turns.as_mut().is_some_and(|turns| turns.takes_long(row, &args))
            {
                return Ok(());
            }
            let press = crate::evidence::pressed();
            ticket = shell.keys.post(Input::Act { row: row.to_owned(), args, press });
            shell.answer.clear();
            shell.launch_keys()
        });
        if code != M6H_OK || ticket != 0 {
            out_ticket.write(ticket);
            return code;
        }
        drop(admission);
        services::invoke(handle, Some((expect, expect_len)), row, row_len, args, args_len, out_job)
    }
}

/// The input that takes long now, whether [`m6h_act`] or a posted key began it: `{"ticket", "row", "what", "done",
/// "total"}`, its name for the solver and how many of its turns are done, or `null`. The turns of a commit whose preview has
/// computed them are not counted: `done` stays 0. The call waits for nothing and changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_act_state(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.answer = shell.long_act().canonical();
            Ok(())
        })
    }
}
