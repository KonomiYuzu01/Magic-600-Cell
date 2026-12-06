//! The bounds a value or a type meets to cross between route RT1's two executors (LQ9, ONE.69): the run in the
//! caller's process and the run in the runtime's own process, whose transfer encoding is `c600-runtime`'s codec
//! (draft `c600-rt1-wire-1`). Each bound is defined here once. The codec checks it on every frame it writes or reads,
//! and the interpreter checks it at the earliest point where one program meets it in both executors, with the code
//! that stops the child's run there, so the two refuse the same programs at the same point with the same code (external
//! review finding P2-10 (a)). The bounds, the points and the codes are LP2-style drafts until the IR freeze (PHS.49).
//!
//! - [`TYPE_DEPTH`]: a type that a run hands its host (a snapshot read's, a declassifier's, a file read's, a
//!   workspace write's or a kernel row's) is nested at most this deep ([`type_within_depth`]). [`crate::interp::load`]
//!   refuses a program that declares a deeper one with `LG4:input.ir_rejected`, so in both executors the job stops at
//!   its load stage, and no loaded program makes a request without a transfer form. The codec still refuses a deeper
//!   type both ways, for a frame it did not write.
//! - [`canonical_letters`]: a Full word's letters are generators, of magnitude 1 to [`FULL_GENERATORS`] (chapter 01;
//!   PS1.22's word step excludes zero). A host's answer that holds a word, a word key, a Full trace key or a
//!   compressed word's leaf with another letter stops the run after its row with `PS1:input.noncanonical_value`
//!   ([`check_answer`]), where the parent's refusal of the same answer stops the child's run. Captured arguments
//!   meet the same letter bound at start (IR-17 draft). An object ID's index lies inside its puzzle's model
//!   ([`crate::tower::IdKind::count`]): the codec writes and reads no other, so an argument with another index is
//!   refused at start and a host's answer that holds one stops the run after its row, both with
//!   `PS1:input.noncanonical_value` (review finding FREEZE-07).
//! - [`COMPRESSED_LENGTH_BITS`]: the bits that the derived part lengths of all the compressed words in one payload
//!   take together ([`LengthBits`]). A host's answer whose compressed words take more stops the run as a letter out of
//!   range does. A word a run builds is not bounded by it, but a call that hands one to its host, a `derive` or a
//!   proposal, must fit one frame.
//! - [`MAX_FRAME`]: the complete encoded answer must fit one frame, including its message header (IR-16 draft), and so
//!   must every call to the host ([`check_request`], [`check_sink`]): a call above it stops the run at its row with
//!   `KN7:resource_limit.host_exhausted`, as the child's proxy stops it (critical-path read of the IR line, shard 3).

use std::cmp::Ordering;
use std::collections::BTreeSet;

use c600_ir::{KernelOp, QTy, Ty};
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed};

use crate::approx::{Approx, PRECISIONS};
use crate::interp::code::{HOST_EXHAUSTED, NONCANONICAL_VALUE};
use crate::interp::{Request, Sink};
use crate::menu::{MenuIdentity, MENU_INDEX_LIMIT};
use crate::menu_key::WORD_KEY;
use crate::tower::{HandleTy, SumTy};
use crate::trace::{TraceKey, FULL_GENERATORS};
use crate::value::{value_order, Part, Quad, Ratio, Value};

/// The largest payload a transfer frame may carry, excluding the four-byte length prefix (IR-16 draft).
pub const MAX_FRAME: usize = 16 << 20;

/// The deepest type that crosses between the executors: a type's own level is 0, and a record's fields, a function's
/// parameters and result, a collection's elements, a map's keys and values and a partial result's payload are one
/// level below it. The runtime's parent decodes a type into `c600_ir::Ty`, which is cloned, compared, printed and
/// dropped recursively, so the bound is generous for types from checked signatures and keeps that recursion short.
pub const TYPE_DEPTH: usize = 64;

/// Whether no level of `ty` is deeper than [`TYPE_DEPTH`], counted as the codec counts them. It walks with an explicit
/// stack and stops at the first level past the bound.
pub fn type_within_depth(ty: &Ty) -> bool {
    let mut stack = vec![(ty, 0usize)];
    while let Some((t, depth)) = stack.pop() {
        if depth > TYPE_DEPTH {
            return false;
        }
        let below = depth + 1;
        match t {
            Ty::Record(fields) => stack.extend(fields.iter().map(|(_, field)| (&field.ty, below))),
            Ty::Fn(f) => {
                stack.extend(f.params.iter().map(|p| (&p.ty, below)));
                stack.push((&f.result.ty, below));
            }
            Ty::List(element) | Ty::Set(element) | Ty::Partial(element) => stack.push((&element.ty, below)),
            Ty::Map(key, value) => {
                stack.push((&key.ty, below));
                stack.push((&value.ty, below));
            }
            _ => {}
        }
    }
    true
}

/// Whether every letter is a generator of 600-cell-Full: of magnitude 1 to [`FULL_GENERATORS`], never 0.
pub fn canonical_letters(letters: &[i32]) -> bool {
    letters.iter().all(|l| (1..=FULL_GENERATORS).contains(&l.unsigned_abs()))
}

// The canonical forms below are the runtime codec's (`c600-runtime`'s `codec.rs` calls these same functions), so
// [`check_answer`] refuses in process every host answer that the parent refuses to write to its child (critical-path
// read G-2 draft; P2-10 (a)).

/// A rational in lowest terms with a positive denominator.
pub fn canonical_ratio(r: &Ratio) -> bool {
    r.den.is_positive() && r.num.gcd(&r.den).is_one()
}

/// An element of Q(√5) in lowest terms with a positive denominator.
pub fn canonical_quad(q: &Quad) -> bool {
    q.d.is_positive() && q.a.gcd(&q.b).gcd(&q.d).is_one()
}

/// A normalised approximation at one of the [`PRECISIONS`]: zero is positive with exponent 0, and any other mantissa
/// has exactly its precision's bits.
pub fn canonical_approx(x: &Approx) -> bool {
    if !PRECISIONS.contains(&x.precision) {
        return false;
    }
    if x.mantissa == 0 {
        return !x.negative && x.exponent == 0;
    }
    let p = x.precision;
    x.mantissa >= 1u128 << (p - 1) && (p >= 128 || x.mantissa < 1u128 << p)
}

/// LG2.18: no letter is followed by its inverse. It never overflows, so a letter out of range reaches its own refusal.
pub fn freely_reduced(letters: &[i32]) -> bool {
    letters.windows(2).all(|w| w[0].checked_neg() != Some(w[1]))
}

/// Strictly increasing in the canonical key order without its secondary key (DET.9; [`value_order`]), so no two are
/// one key: an `Int` and a `Rat` of one number are one.
pub fn increasing<'a>(mut keys: impl Iterator<Item = &'a Value>) -> bool {
    let Some(mut last) = keys.next() else { return true };
    keys.all(|k| {
        let less = value_order(last, k) == Ordering::Less;
        last = k;
        less
    })
}

/// Whether a sum value's constructor and payload count fit its type (T1 draft): a built-in type's constructor with its
/// payload count, and a declared type's nonempty names.
pub fn sum_form(t: &SumTy, ctor: &str, payloads: usize) -> Result<(), &'static str> {
    let fits = match t.builtin() {
        Some(ctors) => ctors.iter().any(|(name, n)| *name == ctor && *n == payloads),
        None => match t {
            SumTy::Named { module, name } => !ctor.is_empty() && !module.is_empty() && !name.is_empty(),
            _ => false,
        },
    };
    fits.then_some(()).ok_or("a constructor that its sum type does not have")
}

/// A trace key's form as the codec writes it: a menu key (menu letters) under a menu header whose identity names an
/// alphabet, with caps and items below [`MENU_INDEX_LIMIT`]; a Full key under a Full header with canonical letters;
/// and neither header with an empty field.
pub fn trace_key_form(k: &TraceKey) -> Result<(), &'static str> {
    let h = k.header();
    if k.is_menu() {
        let Some(identity) = h.menu_identity() else { return Err("a menu trace key under a Full header") };
        if h.key.is_empty() || h.contract.is_empty() || !identity.names_alphabet() {
            return Err("a trace key header with an empty field");
        }
        if k.menu_letters().iter().flatten().any(|&i| i >= MENU_INDEX_LIMIT) {
            return Err("a menu index of 600 or more");
        }
    } else {
        if h.menu.is_some() {
            return Err("a Full trace key under a menu header");
        }
        if [&h.puzzle, &h.model_id, &h.key, &h.contract].iter().any(|t| t.is_empty()) {
            return Err("a trace key header with an empty field");
        }
        if !canonical_letters(k.letters()) {
            return Err("a letter outside 1 to 1200");
        }
    }
    Ok(())
}

/// The most bits that the derived part lengths of all the compressed words in one payload may take together: as many
/// as one transfer frame holds, eight times the 16 MiB of `c600-runtime`'s `wire::MAX_FRAME`, which the codec asserts.
/// `Compressed::from_parts` derives a length for every part, and a chain of n doublings derives about n²/2 bits in
/// all, so the codec counts them in a payload's encoder or decoder before a word is rebuilt: compressed words above
/// the bound are refused when encoded and when decoded. The bound counts bits: a length is stored in whole 64-bit
/// limbs, which adds at most one limb per part, and a part takes at least 9 bytes of the payload. By this count one
/// word of up to 16,382 doublings of a letter crosses, or two of up to 11,583.
pub const COMPRESSED_LENGTH_BITS: u64 = 8 * MAX_FRAME as u64;

/// The bits of one compressed word's derived lengths, part by part: a leaf's length has its letter count's bits, and
/// a concatenation's at most one more than its larger operand's.
#[derive(Default)]
pub struct LengthBits {
    bits: Vec<u32>,
}

impl LengthBits {
    /// Adds the next part's bits to `total`, the payload's running count. It refuses a concatenation of a part not
    /// before it, as `from_parts` does, and a count above [`COMPRESSED_LENGTH_BITS`]; no part's bits can then
    /// overflow.
    pub fn push(&mut self, part: &Part, total: &mut u64) -> Result<(), &'static str> {
        let bits = match part {
            Part::Leaf(l) => usize::BITS - l.len().leading_zeros(),
            Part::Concat(i, j) => match (self.bits.get(*i), self.bits.get(*j)) {
                (Some(a), Some(b)) => 1 + *a.max(b),
                _ => return Err("a concatenation of a part not before it"),
            },
        };
        *total += u64::from(bits);
        if *total > COMPRESSED_LENGTH_BITS {
            return Err("compressed words above the transfer bound");
        }
        self.bits.push(bits);
        Ok(())
    }
}

/// The encoded payload size of a host answer including its header, or the stop code when a transfer bound is
/// exceeded (IR-16 draft). The layout follows the runtime's value codec and counts bytes without encoding them; an
/// answer the codec refuses to write is `PS1:input.noncanonical_value`, with the codec's own canonical forms (read G-2
/// draft).
pub fn check_answer(value: &Value) -> Result<usize, &'static str> {
    // Protocol and message kind, two u64 IDs, and the value answer tag.
    frame_bytes(2 + 8 + 8 + 1, &[value])
}

/// A host call that carries `request` as `c600-runtime`'s `message::encode_call` writes it, against the frame: the
/// call's header, the request's fields, types and values. The child's proxy stops its run at the row when the call has
/// no transfer form (`PS1:input.noncanonical_value`) or does not fit one frame (`KN7:resource_limit.host_exhausted`),
/// and the run in process stops there alike, before the host sees the call (critical-path read of the IR line,
/// shard 3; draft).
pub fn check_request(request: &Request) -> Result<usize, &'static str> {
    let text = |s: &str| 8 + s.len() as u128;
    let bytes = |b: &[u8]| 8 + b.len() as u128;
    let (fixed, values): (u128, Vec<&Value>) = match request {
        Request::Snapshot { query, ty } => (text(query) + qty_bytes(ty, 0)?, vec![]),
        Request::Declassified { id, ty } => (text(id) + ty_bytes(ty, 0)?, vec![]),
        Request::FileRead { path, ty } => (text(path) + ty_bytes(ty, 0)?, vec![]),
        Request::Clock => (0, vec![]),
        Request::Propose { word, target, request } => {
            if !canonical_letters(word) {
                return Err(NONCANONICAL_VALUE);
            }
            (8 + 4 * word.len() as u128 + text(target) + bytes(request), vec![])
        }
        Request::SnapshotWith { query, arg, ty } => (text(query) + bytes(arg) + qty_bytes(ty, 0)?, vec![]),
        Request::ProposeMenu { letters, menu, target, request } => {
            if letters.iter().flatten().any(|&i| i >= MENU_INDEX_LIMIT) || !menu.names_alphabet() {
                return Err(NONCANONICAL_VALUE);
            }
            let identity: u128 = menu.fields().iter().map(|(_, s)| text(s)).sum();
            (8 + 8 * letters.len() as u128 + identity + text(target) + bytes(request), vec![])
        }
        // The row's tag and its one byte of puzzle, level or goal, where it has one; the arguments' count.
        Request::Kernel { op, args, ty } => {
            let op = match op {
                KernelOp::Snapshot(_) | KernelOp::Project(_) | KernelOp::Compare(_) | KernelOp::Check(_) => 2,
                KernelOp::Digest | KernelOp::Derive | KernelOp::Import | KernelOp::Reachability | KernelOp::Resolve => {
                    1
                }
            };
            (op + 8 + qty_bytes(ty, 0)?, args.iter().collect())
        }
    };
    // Protocol and message kind, three u64 IDs (run, call, ack), the call's tag and the request's tag.
    frame_bytes(2 + 8 + 8 + 8 + 1 + 1 + fixed, &values)
}

/// A host call that hands `value` and `bytes` to `sink`, as `message::encode_call` writes it, against the frame; as
/// [`check_request`] (critical-path read of the IR line, shard 3; draft).
pub fn check_sink(sink: &Sink, value: &Value, bytes: &[u8]) -> Result<usize, &'static str> {
    let text = |s: &str| 8 + s.len() as u128;
    let fixed = match sink {
        Sink::View => 0,
        Sink::Workspace { record, ty } => text(record) + qty_bytes(ty, 0)?,
        Sink::File { path } => text(path),
        Sink::Exact { .. } => 1,
    };
    // Protocol and message kind, three u64 IDs, the call's tag and the sink's tag; the bytes after the value.
    frame_bytes(2 + 8 + 8 + 8 + 1 + 1 + fixed + 8 + bytes.len() as u128, &[value])
}

/// A type's bytes as the codec writes it, or [`NONCANONICAL_VALUE`] past [`TYPE_DEPTH`], which the codec refuses.
fn qty_bytes(q: &QTy, depth: usize) -> Result<u128, &'static str> {
    Ok(ty_bytes(&q.ty, depth)? + 1)
}

fn ty_bytes(t: &Ty, depth: usize) -> Result<u128, &'static str> {
    if depth > TYPE_DEPTH {
        return Err(NONCANONICAL_VALUE);
    }
    let text = |s: &str| 8 + s.len() as u128;
    // Every type starts with its tag; each arm counts the rest.
    Ok(1 + match t {
        Ty::Unit | Ty::Bool | Ty::Nat | Ty::Int | Ty::Rat | Ty::Q5 | Ty::Text | Ty::Word | Ty::Target => 0,
        Ty::Budget | Ty::Status | Ty::Colour | Ty::ApproxBool | Ty::Receipt | Ty::WordEqualityKey(_) => 0,
        Ty::CompressedWord | Ty::MenuWord | Ty::TraceEqualityKey | Ty::Generator | Ty::Bytes | Ty::WordStream => 0,
        Ty::Pose | Ty::PoseTableIndex | Ty::PoseTable | Ty::Evidence | Ty::RotationRequest => 0,
        Ty::Approx(_) => 4,
        Ty::Record(fields) => {
            let mut n = 8;
            for (name, field) in fields {
                n += text(name) + qty_bytes(field, depth + 1)?;
            }
            n
        }
        Ty::Fn(f) => {
            let mut n = 8 + qty_bytes(&f.result, depth + 1)?;
            for p in &f.params {
                n += qty_bytes(p, depth + 1)?;
            }
            n + 8
                + f.effects.effects.len() as u128
                + 8
                + f.effects.capabilities.len() as u128
                + 8
                + f.effects.vars.iter().map(|v| text(v)).sum::<u128>()
        }
        Ty::Var(name) => text(name),
        Ty::List(q) | Ty::Set(q) | Ty::Partial(q) => qty_bytes(q, depth + 1)?,
        Ty::Map(k, v) => qty_bytes(k, depth + 1)? + qty_bytes(v, depth + 1)?,
        Ty::EndTest(_) | Ty::Field(_) | Ty::Piece(_) | Ty::Sticker(_) | Ty::Slot(_) | Ty::State(_) => 1,
        Ty::Reachability(_) | Ty::Derivation(_) => 1,
        Ty::Digest(..) | Ty::LevelValue(..) | Ty::Holds(..) | Ty::Cost(..) => 2,
        // Puzzle and level, then an optional goal: a flag and the goal's byte.
        Ty::Verdict(_, _, g) => 2 + 1 + u128::from(g.is_some()),
        Ty::Named { module, name } => text(module) + text(name),
    })
}

/// `fixed` bytes and `values` written in one frame as the codec writes them, or the stop code when a transfer bound is
/// exceeded: the values' compressed words share one bound, and the whole fits [`MAX_FRAME`].
fn frame_bytes(fixed: u128, values: &[&Value]) -> Result<usize, &'static str> {
    let text = |s: &str| 8 + s.len() as u128;
    let integer = |n: &BigInt| 9 + u128::from(n.bits().div_ceil(8));
    let identity = |menu: &MenuIdentity| menu.fields().iter().map(|(_, s)| text(s)).sum::<u128>();
    let refuse = |canonical: bool| if canonical { Ok(()) } else { Err(NONCANONICAL_VALUE) };
    let word = |letters: &[i32]| {
        if canonical_letters(letters) {
            Ok(8 + 4 * letters.len() as u128)
        } else {
            Err(NONCANONICAL_VALUE)
        }
    };
    let mut bytes = fixed;
    if bytes > MAX_FRAME as u128 {
        return Err(HOST_EXHAUSTED);
    }
    let mut total = 0u64;
    let mut stack = values.to_vec();
    while let Some(v) = stack.pop() {
        // Every value starts with its tag. Each arm counts the remaining fields.
        bytes += 1 + match v {
            Value::Unit => 0,
            Value::Bool(_) | Value::ApproxBool(_) => 1,
            Value::Int(n) => integer(n),
            Value::Rat(r) => {
                refuse(canonical_ratio(r))?;
                integer(&r.num) + integer(&r.den)
            }
            Value::Q5(q) => {
                refuse(canonical_quad(q))?;
                integer(&q.a) + integer(&q.b) + integer(&q.d)
            }
            Value::Approx(x) => {
                refuse(canonical_approx(x))?;
                4 + 1 + 16 + 16
            }
            Value::Text(t) | Value::Target(t) | Value::Tag(t) | Value::Colour(t) => text(t.as_str()),
            Value::Bytes(b) => 8 + b.len() as u128,
            Value::Word(l) => word(l)?,
            Value::WordEqualityKey(l) => {
                refuse(freely_reduced(l))?;
                word(l)?
            }
            Value::MenuWord(w) => {
                refuse(w.identity().names_alphabet())?;
                refuse(w.letters().iter().flatten().all(|&i| i < MENU_INDEX_LIMIT))?;
                identity(w.identity()) + 8 + 8 * w.letters().len() as u128
            }
            // The codec writes a key by its letters, a menu key under its identity block, and refuses a header of the
            // other kind ([`trace_key_form`]), so the letters choose the layout here too.
            Value::TraceEqualityKey(k) => {
                trace_key_form(k).map_err(|_| NONCANONICAL_VALUE)?;
                let h = k.header();
                let common = text(&h.puzzle) + text(&h.model_id) + text(&h.key) + text(&h.contract) + 4 + 8 + 32;
                match (k.is_menu(), &h.menu) {
                    (false, _) | (true, None) => common + word(k.letters())?,
                    (true, Some(m)) => {
                        common
                            + text(&m.menu_id)
                            + text(&m.menu_order)
                            + text(&m.contract_rev)
                            + 4
                            + 8
                            + 8 * k.menu_letters().len() as u128
                    }
                }
            }
            Value::MenuWordKey(k) => {
                refuse(k.canonical() && k.identity().names_alphabet())?;
                let mut len = identity(k.identity()) + text(WORD_KEY) + 4 + 4 + 8;
                for token in k.tokens() {
                    len += 4;
                    for q in token.product.iter().flatten() {
                        len += integer(&q.a) + integer(&q.b) + integer(&q.d);
                    }
                }
                len
            }
            Value::Field(field, residue) => {
                refuse(*residue < field.modulus())?;
                2
            }
            Value::EndTest(..) => 2,
            Value::Id(kind, puzzle, index) => {
                refuse(kind.holds(*puzzle, *index))?;
                2 + 4
            }
            Value::PoseTableIndex(_) => 4,
            Value::Digest(d) => 2 + text(d.hex()),
            Value::Cost(_, _, n) => {
                refuse(!n.is_negative())?;
                2 + integer(n)
            }
            Value::Holds(h) => 1 + 2 + text(h.subject().hex()) + 1 + h.bound().map_or(0, integer),
            Value::Handle(h) => {
                let indices = match h.ty() {
                    HandleTy::State(_) => 1,
                    HandleTy::LevelValue(..) => 2,
                    _ => 0,
                };
                1 + indices + 8 + 16 + 1 + h.key().map_or(0, text)
            }
            Value::RotationRequest(r) => {
                let (set, order) = r.menu().ok_or(NONCANONICAL_VALUE)?;
                1 + 4 + text(r.line()) + text(set) + text(order)
            }
            Value::Record(r) | Value::Receipt(r) => {
                let names: BTreeSet<&str> = r.fields().iter().map(|(name, _)| name.as_str()).collect();
                refuse(names.len() == r.fields().len())?;
                stack.extend(r.fields().iter().map(|(_, field)| field));
                8 + r.fields().iter().map(|(name, _)| text(name.as_str())).sum::<u128>()
            }
            Value::Closure(c) => {
                stack.extend(c.captures());
                8 + 8
            }
            Value::Fn(_) => 8,
            Value::List(l) => {
                stack.extend(l.items());
                8
            }
            Value::Set(s) => {
                refuse(increasing(s.items().iter()))?;
                stack.extend(s.items());
                8
            }
            Value::Map(m) => {
                for entry in m.items() {
                    let Value::Record(r) = entry else { return Err(NONCANONICAL_VALUE) };
                    let [(k, key), (v, value)] = r.fields() else { return Err(NONCANONICAL_VALUE) };
                    if k.as_str() != "key" || v.as_str() != "value" {
                        return Err(NONCANONICAL_VALUE);
                    }
                    stack.extend([key, value]);
                }
                let keys = m.items().iter().filter_map(|entry| match entry {
                    Value::Record(r) => r.fields().first().map(|(_, key)| key),
                    _ => None,
                });
                refuse(increasing(keys))?;
                8
            }
            Value::Sum(s) => {
                sum_form(s.ty(), s.ctor(), s.payload().len()).map_err(|_| NONCANONICAL_VALUE)?;
                stack.extend(s.payload());
                let indices = match s.ty() {
                    SumTy::Verdict(_, _, goal) => 3 + u128::from(goal.is_some()),
                    SumTy::Partial => 0,
                    SumTy::Reachability(_) | SumTy::Derivation(_) => 1,
                    SumTy::Named { module, name } => text(module) + text(name),
                };
                1 + indices + text(s.ctor()) + 8
            }
            Value::Compressed(c) => {
                let mut len = 8;
                let mut bound = LengthBits::default();
                for part in c.part_list() {
                    bound.push(part, &mut total).map_err(|_| NONCANONICAL_VALUE)?;
                    len += match part {
                        Part::Leaf(l) => 1 + word(l)?,
                        Part::Concat(..) => 1 + 8 + 8,
                    };
                }
                len
            }
            Value::Generator(_) | Value::WordStream(_) => return Err(NONCANONICAL_VALUE),
        };
        if bytes > MAX_FRAME as u128 {
            return Err(HOST_EXHAUSTED);
        }
    }
    Ok(bytes as usize)
}
