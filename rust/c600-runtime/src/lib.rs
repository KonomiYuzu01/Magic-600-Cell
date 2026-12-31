//! The 600 Cell Script runtime in a process of its own: route RT1 (LQ9; RTE.21, ONE.69, ADR-L12.9), for LP3.
//!
//! The binary `c600-runtime` is the child. It reads framed messages on standard input and writes framed messages on
//! standard output. It parses, lowers, admits, loads and runs each job with `c600-syntax`, `c600-check` and
//! `c600-run`, and forwards every host call (`tariff`, `perform`, `sink`) to the parent. The [`parent`] module is the
//! other end: [`parent::Runtime`] starts the child, sends it a job, serves its calls from the caller's
//! `c600_run::interp::Host` and returns the run's end or a typed [`parent::Fault`]. [`program::run_in_process`] is the
//! same compile-and-run path inside the caller's process, the reference the tests hold the child to.
//!
//! # Protocol (draft `c600-rt1-wire-1`)
//!
//! - Frame: a little-endian `u32` length and the payload, at most [`wire::MAX_FRAME`] (16 MiB) either way; the
//!   payload starts with the protocol byte [`wire::PROTOCOL`] and a kind byte ([`message::kind`]).
//! - Child to parent: `hello` (protocol, IR version, execution contract) once; `call` (run, call id, acknowledged
//!   call id, and a `tariff`, `perform`, `sink` or `more` request); `done` (run, acknowledgement, and the summary, value and
//!   output, or the refusal stage, codes and detail).
//! - Parent to child: `run` (sources, module, entry, arguments, limits, shares, tariffs, seed, record flag, profile,
//!   grant, declassifiers, policy table version 1's inputs, source-range flag), `answer` (tariff, value, delivered,
//!   refusal code, or whether the run gets a share), `cancel` (run, why), `hold` (run, whether it stands still).
//! - Values, types and summaries use [`codec`]'s canonical tagged encoding: exactly one encoding per value.
//! - KI.5: a new call acknowledges the last answer; the parent answers a repeated delivery of the open call from its
//!   record, at most [`parent::MAX_REPEATS`] times, and never calls the host twice for it.
//! - Faults ([`parent::FaultKind`]): `Spawn`, `Incompatible`, `Lost`, `Malformed`, `Oversized`, `Protocol` and
//!   `RefusalCodes` end the job as `error` with `KN7:resource_limit.runtime_lost`; `Deadline` ends it as `cut_off`
//!   with `KN7:resource_limit.safety_stop`. The child is killed and reaped, and the next run starts a fresh one.
//!
//! # Drafts
//!
//! Every choice below fills a hole the frozen architecture leaves open. Each names the clause it touches; none of
//! them is accepted, and each may change with the protocol byte.
//!
//! 1. **Messages and framing** (KI.15, "the concrete ABI or messages"; ONE.69): seven message kinds over the child's
//!    standard streams, length-prefixed frames, one protocol byte. `hello` names the IR version and the execution
//!    contract, and the parent refuses a child that names others.
//! 2. **Transfer encoding** (KI.15, "canonical transfer encoding"; DET.59): DET.59's `c600-json-1` unit measures
//!    output and cannot carry closures, functions or receipts, so values cross in [`codec`]'s own encoding:
//!    fixed-width little-endian integers, minimal sign-magnitude big integers, and a refusal of every noncanonical
//!    form (a ratio not in lowest terms, an unnormalised `Q5`, an approximation mantissa out of range, a word letter
//!    outside 1..=1200, a record with a repeated field) on both sides. A closure crosses as its code index and
//!    captures and means something only to the program of the same run. LP2's draft collections cross too: a
//!    list's elements in order, a word key's letters, freely reduced (LG2.18), and a set's elements and a map's
//!    `{ key, value }` entries, strictly increasing in the canonical key order without its secondary key (DET.9), so
//!    a written order never reaches the bytes. A compressed word crosses as its parts (draft 15).
//! 3. **Acknowledgement and retry** (KI.5; KI.15, "acknowledgement/retry protocol"): every call carries its id and
//!    the id of the last answer the child received. The child is synchronous, so a new call must acknowledge the
//!    last answer and at most one answer is open: the parent keeps the open answer's bytes until the next call or the
//!    `done` acknowledges it, and answers a repeated delivery of the open call, with its request and acknowledgement
//!    as first sent, with identical bytes from that record, at most [`parent::MAX_REPEATS`] (4) times per call.
//!    Anything else is a protocol fault: a new call that does not acknowledge the last answer, a repeated id with
//!    another request or acknowledgement, a call repeated more often, an acknowledged id, a skipped id, or a `done`
//!    that leaves the last answer unacknowledged. The child never repeats a call by itself: over a pipe an answer is
//!    lost only with the process. The debug-only `duplicate` rehearsal exercises the repeat path, `repeat` its bound
//!    and `unacked` the acknowledgement rule.
//! 4. **Process-loss reclamation** (KI.15, "process-loss reclamation"; KN7.13; ONE.70): on any fault the parent
//!    kills and reaps the child. The child owns no engine state, so everything it held ends with it; the child also
//!    exits when its input closes. Missing and not built (RTE.21 placement only; no OS isolation was in scope): a
//!    Windows job object with kill-on-close, a restricted or AppContainer token, and filesystem or network
//!    confinement of the child.
//! 5. **Resource bounds** (KI.15, "resource bounds"): [`wire::MAX_FRAME`] both ways, checked before any payload
//!    byte is allocated; [`codec::TYPE_DEPTH`] for transferred IR types; [`codec::COMPRESSED_LENGTH_BITS`] for the
//!    lengths that a frame's compressed words derive together (draft 15); values decode without recursion; every
//!    length is checked against the bytes left before allocation; [`parent::STDERR_TAIL`] bytes of standard error
//!    are kept; the child keeps at most [`child::INTERNED_CODES`] (1024) distinct host refusal codes of at most
//!    [`child::INTERNED_CODE_BYTES`] (256) bytes for its life, and the parent, which counts the codes it sends to
//!    each child, ends the run as `RefusalCodes` before it sends one the child cannot keep, where the child would
//!    exit. A call above the frame bound stops the run with `KN7:resource_limit.host_exhausted`, and so does an
//!    answer above it; a job above it is refused at the start stage with that code, and a run whose result would
//!    not fit ends as an error with it at `entry#done`, without its value and output, in both executors
//!    (`program::job_frame` and `program::fit_done`; review finding FREEZE-08). A result above it that the child
//!    still writes ends the child.
//!    The parent's output reader holds at most [`parent::READ_AHEAD`] frames besides the one it reads, and the KI.5
//!    record at most one answer (draft 3). The parent's queue of frames to the child's input holds at most
//!    [`parent::INPUT_QUEUE`] (8) frames besides the one being written, and the parent never waits for room in it: a
//!    child that leaves its input unread while it keeps calling ends the run as a `Protocol` fault once the queue is
//!    full, and a run gets at most one `cancel` frame (draft 9). Not bounded yet: the time the parent spends checking
//!    a decoded set's or map's order, which compares elements outside any meter: a crafted frame costs time within
//!    the frame bound only.
//! 6. **Fault codes** (KN7.13, ERR.19, CT-ERR-14; KN7.10, ERR.16, DET.17): a lost runtime is
//!    `KN7:resource_limit.runtime_lost` with outcome `error`; a passed deadline is `KN7:resource_limit.safety_stop`
//!    inside `cut_off`, measured from the start of the run with host time included and outside the deterministic
//!    key. The parent checks the deadline before it takes each message from the child, so a child that keeps sending
//!    cannot hold a run past it; a host call that blocks is not interrupted, and a deadline it passes is noticed only
//!    after it returns. A child that does not start or names another protocol also ends as `runtime_lost`: no clause
//!    names a failure to start. So does a run whose host refuses with a code the child cannot keep (draft 5).
//! 7. **Values that cannot cross** (PS1, `PS1:input.noncanonical_value`): a host value without a canonical form is
//!    answered as a refusal with that code; a call the child cannot encode stops the run with it; a job whose
//!    arguments cannot be encoded is refused at the start stage with it. In process `Loaded::run` refuses with it
//!    the arguments it has no form for, and a host's answer with a word letter outside 1 to 1200, or with compressed
//!    words above draft 15's bound, stops the run with it after its row, where the parent's refusal stops the child's
//!    (`c600_run::transfer::check_answer`; P2-10 (a)). Both executors refuse zero word letters and negative costs at
//!    start (IR-17 draft). An encoded host answer above the frame limit stops both with `host_exhausted` (IR-16 draft).
//!    An object ID outside its puzzle's model has no transfer form: the codec neither writes nor reads one, an
//!    argument that holds one is refused at the start stage and a host's answer that holds one stops the run after
//!    its row (`c600_run::tower::IdKind::count`; review finding FREEZE-07). Both executors also refuse at start
//!    arguments that bind one type variable of the entry to values of different types (FREEZE-04).
//! 8. **Stop codes** (KN7, ERR chapter 13): a host refusal crosses as text with its ERR.8 fact when supplied
//!    (IR-15 draft). The child interns the code as the
//!    `&'static str` the interpreter needs; the parent resolves a summary's codes against the meter's and the
//!    interpreter's static codes and the codes its host returned during the run, and any other code is malformed.
//! 9. **Cancellation** (DET.56, KN7.6): `cancel` names the run. The child's input thread records each run's number
//!    as it reads the `run`, before the main loop takes the run, and applies a `cancel` at once to the interpreter's
//!    pending interruption, so a `cancel` that follows its run is never lost and an interruption the parent sends
//!    before an answer is observed before that answer is used; a `cancel` for another run is ignored. The parent
//!    makes a run visible to its [`parent::Canceller`]s only once the run's frame is queued, so a `cancel` always
//!    follows its run. A run gets one `cancel` frame: the child keeps a run's first interruption, so a later cancel of
//!    the same run sends nothing, and cancels never fill the child's input. A canceller never waits: it reports
//!    whether the run in progress has its interruption on the way, and does nothing when the parent's queue to the
//!    child is full (draft 5). One that outlives its child holds nothing of it.
//! 10. **No authority on the wire** (KN5.15): no message has a field for a user-action token or any other
//!     authority. [`message::SCHEMA`] lists every field, and `tests/protocol.rs` holds the encodings to it. A preview
//!     a run proposes is confirmed outside the runtime, through the host.
//! 11. **What a job carries** (KI.6; ADR-L12.9): source bytes, so the child runs the same compile stage as
//!     [`program::run_in_process`]. Sending checked IR instead (KI.6's checked isolate entry) is open, and so is
//!     where `c600_run::boundary`'s placement and provenance checks sit: the parent leaves them to the caller's host.
//! 12. **Fault rehearsals** (LX-2 is not run here): `C600_RUNTIME_FAULT=<kind>@<answers>` is read only in debug
//!     builds (`cfg(debug_assertions)`); a release build contains no rehearsal code, and the parent removes the
//!     variable from the child's inherited environment unless [`parent::Config::env`] sets it. Rehearsal results
//!     are source and synthetic evidence, not LX-2 evidence.
//! 13. **Closing the output** (rehearsal limit): the standard library has no safe way to close standard output while
//!     the process lives, so the `close` rehearsal exits with status 0 before the result and `truncate` writes part
//!     of a frame and exits.
//! 14. **Type depth** (KI.15, "canonical transfer encoding"; ONE.69; P2-10 (a)): an IR type crosses only to
//!     [`codec::TYPE_DEPTH`] (64) levels, because the parent decodes types into `c600_ir::Ty`, which is cloned,
//!     compared, printed and dropped recursively. The bound is `c600_run::transfer::TYPE_DEPTH`, which the
//!     interpreter shares: `c600_run::interp::load` refuses a program whose host rows (a snapshot read, a
//!     declassifier, a file read, a workspace write, a kernel row) declare a deeper type with
//!     `LG4:input.ir_rejected`, so both executors refuse it at the load stage and no call of a loaded program lacks a
//!     transfer form. The codec keeps the bound both ways for a frame it did not write.
//! 15. **Compressed words** (KI.15, "canonical transfer encoding"; LG2.16; LP2's pull request 185; P2-10 (a)): a
//!     compressed word crosses as its parts in order, as `c600_run::value::Compressed::part_list`
//!     gives them: a leaf as its letters, a concatenation as its two part numbers. The receiver rebuilds the word with
//!     the checked `Compressed::from_parts`, which derives the lengths, heights and logical size again. Compressed
//!     words compare by their parts, so equal words have equal bytes. `from_parts` derives a length for every part,
//!     and a chain of n doublings derives about n²/2 bits, so both sides first bound the derived lengths' bits of
//!     all the compressed words in a frame together by [`codec::COMPRESSED_LENGTH_BITS`], a frame's bits: one word
//!     of up to 16,382 doublings of a letter crosses in a frame, or two of up to 11,583. Compressed words above the
//!     bound are refused when encoded, and a frame that carries them is malformed. The bound is
//!     `c600_run::transfer::COMPRESSED_LENGTH_BITS`, which the interpreter shares: a host's answer above it stops the
//!     run after its row with `PS1:input.noncanonical_value` in both executors, in process by
//!     `c600_run::transfer::check_answer` and in the child by the parent's refusal (draft 7). A word a run builds is
//!     not bounded, since it never crosses: it has no output form and no checked host row takes one. Both
//!     executors refuse a compressed word as an argument at the start stage, since it has no DET.59 output form,
//!     and so no run returns or outputs one; the parent sends one within the bound, and the child refuses it with
//!     the same detail as `Loaded::run`.
//! 16. **LX-2's fault hook** (the feature `lx2-faults`, off by default; LX-2 is not run here): `child::main_with` runs
//!     the child as [`child::main`] does and calls a hook on the interpreter's thread with the answers the child has
//!     received, before each call frame and each result is written, next to where debug builds rehearse faults.
//!     The faults belong to the binary that gives the hook (c600-lx2's injection device); this crate has none, and
//!     [`FAULT_HOOK`] says whether a build has the hook. The product build has the feature off. The test child
//!     `c600-runtime-hooked`, built only with the feature, records the hook's calls and injects nothing.
//! 17. **Bound jobs** (EV1.7, EV1.11; LP4-2): [`bound::BoundJob`] builds a job wholly from one checked module version,
//!     a `c600_module::Binding`, and [`Runtime::run_bound`] runs it. An entry that the host approved under policy table
//!     version 1 (OV-5) crosses with that policy's inputs ([`EntryPolicy`]; protocol byte 3, and byte 4 with the
//!     puzzle that version 3 of the table asks for), and the child admits it under the same table; before, the child
//!     read every bound entry under the interim reading and refused an own
//!     tool that prepares a preview. The policy is an admission input, no authority (draft 10). The child gets the bound
//!     bytes with the run and holds them to its end, so a run suspended at a host call resumes on them after another
//!     version activates. The drafts of the binding are in [`bound`].
//! 18. **Another share** (KN7.7, KN7.10; OV-11; owner, 31 December 2026; protocol byte 5): at its step limit the child
//!     asks its host with the call `more`, as it asks for anything else, so KI.5's record keeps one yes at one share. At
//!     the deadline the parent sends `hold`, asks the host itself, and sends the end of the `hold` after a yes. The
//!     child's input thread applies a `hold` at once, and the interpreter waits before its next operation; a `cancel`
//!     ends the wait. A share of steps is in the summary and in the job, since a repeat needs it; a share of time is
//!     neither, since a clock is never in the key (DET.17).

#![forbid(unsafe_code)]

pub mod bound;
pub mod child;
pub mod codec;
pub mod message;
pub mod parent;
pub mod program;
pub mod wire;

pub use bound::{run_bound_in_process, BoundJob};
pub use parent::{Canceller, Config, Fault, FaultKind, Halter, Killer, Runtime};
pub use program::{run_in_process, Ended, EntryPolicy, Job, JobOptions, Refused, Stage};

/// The variable that selects a fault rehearsal in a debug build of the child: `<kind>@<answers>`.
pub const FAULT_VARIABLE: &str = "C600_RUNTIME_FAULT";

/// Whether this build has LX-2's fault hook, `child::main_with` (the feature `lx2-faults`). The product build has it
/// off.
pub const FAULT_HOOK: bool = cfg!(feature = "lx2-faults");
