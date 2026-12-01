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
//!   ([`check_answer`]), where the parent's refusal of the same answer stops the child's run. A run's argument is not
//!   held to it: `Loaded::run` still takes a letter of 0, which `c600-jumble-tool`'s entries read as a grip or item
//!   index, while the parent refuses such an argument at the start stage (P2-10 (a), open).
//! - [`COMPRESSED_LENGTH_BITS`]: the bits that the derived part lengths of all the compressed words in one payload
//!   take together ([`LengthBits`]). A host's answer whose compressed words take more stops the run as a letter out of
//!   range does. A word a run builds is not bounded: it never crosses, since it has no output form and no checked host
//!   row takes one.

use c600_ir::Ty;

use crate::trace::FULL_GENERATORS;
use crate::value::{Part, Value};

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
pub const COMPRESSED_LENGTH_BITS: u64 = 8 * (16 << 20);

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

/// Whether a host's answer meets the letter bound and the compressed-word bound, as the codec holds a payload to
/// them: every word, Full word key, Full trace key and compressed word's leaf has [`canonical_letters`], and the
/// compressed words' derived lengths take at most [`COMPRESSED_LENGTH_BITS`] together. It walks records, receipts,
/// closures' captures, lists, sets, maps and sum values' payloads with an explicit stack. Every other part of the
/// codec's canonical form is outside this check.
pub fn check_answer(value: &Value) -> Result<(), &'static str> {
    const OUTSIDE: &str = "a letter outside 1 to 1200";
    let mut total = 0u64;
    let mut stack = vec![value];
    while let Some(v) = stack.pop() {
        match v {
            Value::Word(letters) | Value::WordEqualityKey(letters) if !canonical_letters(letters) => {
                return Err(OUTSIDE)
            }
            // A menu key's letters are menu letters, which the codec bounds as a menu word's; `letters` gives none.
            Value::TraceEqualityKey(k) if !canonical_letters(k.letters()) => return Err(OUTSIDE),
            Value::Compressed(c) => {
                let mut bound = LengthBits::default();
                for part in c.part_list() {
                    bound.push(part, &mut total)?;
                    if matches!(part, Part::Leaf(l) if !canonical_letters(l)) {
                        return Err(OUTSIDE);
                    }
                }
            }
            Value::Record(r) | Value::Receipt(r) => stack.extend(r.fields().iter().map(|(_, field)| field)),
            Value::Closure(c) => stack.extend(c.captures()),
            Value::List(l) | Value::Set(l) | Value::Map(l) => stack.extend(l.items()),
            Value::Sum(s) => stack.extend(s.payload()),
            _ => {}
        }
    }
    Ok(())
}
