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
//!   meet the same letter bound at start (IR-17 draft).
//! - [`COMPRESSED_LENGTH_BITS`]: the bits that the derived part lengths of all the compressed words in one payload
//!   take together ([`LengthBits`]). A host's answer whose compressed words take more stops the run as a letter out of
//!   range does. A word a run builds is not bounded: it never crosses, since it has no output form and no checked host
//!   row takes one.
//! - [`MAX_FRAME`]: the complete encoded answer must fit one frame, including its message header (IR-16 draft).

use c600_ir::Ty;
use num_bigint::BigInt;

use crate::interp::code::{HOST_EXHAUSTED, NONCANONICAL_VALUE};
use crate::menu::MenuIdentity;
use crate::menu_key::WORD_KEY;
use crate::tower::{HandleTy, SumTy};
use crate::trace::FULL_GENERATORS;
use crate::value::{Part, Value};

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
/// exceeded (IR-16 draft). The layout follows the runtime's value codec and counts bytes without encoding them.
pub fn check_answer(value: &Value) -> Result<usize, &'static str> {
    let text = |s: &str| 8 + s.len() as u128;
    let integer = |n: &BigInt| 9 + u128::from(n.bits().div_ceil(8));
    let identity = |menu: &MenuIdentity| menu.fields().iter().map(|(_, s)| text(s)).sum::<u128>();
    let word = |letters: &[i32]| {
        if canonical_letters(letters) {
            Ok(8 + 4 * letters.len() as u128)
        } else {
            Err(NONCANONICAL_VALUE)
        }
    };
    // Protocol and message kind, two u64 IDs, and the value answer tag.
    let mut bytes = 2 + 8 + 8 + 1;
    let mut total = 0u64;
    let mut stack = vec![value];
    while let Some(v) = stack.pop() {
        // Every value starts with its tag. Each arm counts the remaining fields.
        bytes += 1 + match v {
            Value::Unit => 0,
            Value::Bool(_) | Value::ApproxBool(_) => 1,
            Value::Int(n) => integer(n),
            Value::Rat(r) => integer(&r.num) + integer(&r.den),
            Value::Q5(q) => integer(&q.a) + integer(&q.b) + integer(&q.d),
            Value::Approx(_) => 4 + 1 + 16 + 16,
            Value::Text(t) | Value::Target(t) | Value::Tag(t) | Value::Colour(t) => text(t.as_str()),
            Value::Bytes(b) => 8 + b.len() as u128,
            Value::Word(l) | Value::WordEqualityKey(l) => word(l)?,
            Value::MenuWord(w) => identity(w.identity()) + 8 + 8 * w.letters().len() as u128,
            Value::TraceEqualityKey(k) => {
                let h = k.header();
                let common = text(&h.puzzle) + text(&h.model_id) + text(&h.key) + text(&h.contract) + 4 + 8 + 32;
                match &h.menu {
                    None => common + word(k.letters())?,
                    Some(m) => {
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
                let mut len = identity(k.identity()) + text(WORD_KEY) + 4 + 4 + 8;
                for token in k.tokens() {
                    len += 4;
                    for q in token.product.iter().flatten() {
                        len += integer(&q.a) + integer(&q.b) + integer(&q.d);
                    }
                }
                len
            }
            Value::Field(..) | Value::EndTest(..) => 2,
            Value::Id(..) => 2 + 4,
            Value::PoseTableIndex(_) => 4,
            Value::Digest(d) => 2 + text(d.hex()),
            Value::Cost(_, _, n) => 2 + integer(n),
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
                stack.extend(r.fields().iter().map(|(_, field)| field));
                8 + r.fields().iter().map(|(name, _)| text(name.as_str())).sum::<u128>()
            }
            Value::Closure(c) => {
                stack.extend(c.captures());
                8 + 8
            }
            Value::Fn(_) => 8,
            Value::List(l) | Value::Set(l) => {
                stack.extend(l.items());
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
                8
            }
            Value::Sum(s) => {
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
