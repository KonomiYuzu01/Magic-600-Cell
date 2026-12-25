//! Canonical output bytes (DET.59): `c600-json-1` (FP.5) with FP.6's exact and display numbers.
//!
//! - Keys are sorted by Unicode scalar order, separators are compact and the text ends in exactly one line feed.
//! - Strings escape `"` and `\`, use `\b \t \n \f \r`, and write other controls below U+0020 as lowercase `\u00xx`.
//! - Exact numbers are `{"int":"…"}`, `{"rat":["n","d"]}` and `{"q5":["a","b","d"]}`; an approximation is
//!   `{"f64":"<16 lowercase hex digits>"}`.
//! - A Full word is an array of its signed generators, each of magnitude 1 to 1200 (chapter 01, IR-17 draft).
//! - A menu word (LB1.8; LP2 draft) is `{"letters":[[cap,item],…],"menu":{…}}`: its letters, each a pair of indices
//!   below 600, and its alphabet's identity block with its five fields under their names, so a stored or crossing
//!   word names its menu. A menu word whose block is empty names no alphabet and has no form.
//! - A list is an array of its elements in order (LP2 draft). A word equality key has no form: it is never output as
//!   letters (LG2.13).
//! - A set is an array of its distinct elements and a map an array of its `{"key":…,"value":…}` entries, both in
//!   canonical key order (DET.9; LP2 drafts). A set or map out of that order has no canonical form.
//! - A compressed word has no form in the LP2 draft; its letters are output after an explicit `expand`.
//! - The identity tower (T1 drafts; [`crate::tower`]): a canonical ID is `{"<kind>":{"index":N,"puzzle":"<P>"}}`, a
//!   digest `{"digest":{"hex":"<hex>","level":"<L>","puzzle":"<P>"}}`, a cost
//!   `{"cost":{"count":{"int":"N"},"puzzle":"<P>","unit":"<U>"}}` and a partial result `{"<constructor>":[payload, …]}`.
//!   A pose-table index, every other sum value, a certificate and a handle have no form: they are never published or
//!   stored.
//! - A rotation request (T3 draft; [`crate::rotation`]) is `{"rotation_request":<binding>}`, KN3.7's canonical FP.5
//!   binding object; a literal that no run has bound to its pinned menu has no form.
//!
//! The encoder walks with an explicit stack, so a deep value cannot overflow the host stack.

use std::cmp::Ordering;

use crate::tower::Digest;
use crate::value::{entry_key, value_order, Text, Value};

/// Why a value has no canonical form: a closure, a function, a receipt, a word equality key, a compressed word, an F2
/// or F5 element, an approximation that is not exactly a binary64 number, a word with a letter of magnitude above
/// 1200, a menu word that names no alphabet, a record with a repeated key, a set or map out of canonical key order, a
/// host value of the identity tower (T1 drafts), or a rotation request that names no menu (T3 draft).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noncanonical;

/// Why bounded canonical encoding failed: either the value has no canonical form or the output exceeded the caller's
/// byte ceiling before allocation continued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    Noncanonical,
    LimitExceeded(usize),
}

enum Task<'a> {
    Value(&'a Value),
    Key(&'a Text),
    Byte(u8),
}

struct Bounded<'a> {
    out: &'a mut Vec<u8>,
    limit: usize,
}

impl Bounded<'_> {
    fn push(&mut self, b: u8) -> Result<(), EncodeError> {
        let next = self.out.len().checked_add(1).ok_or(EncodeError::LimitExceeded(usize::MAX))?;
        if next > self.limit {
            return Err(EncodeError::LimitExceeded(next));
        }
        self.out.push(b);
        Ok(())
    }

    fn extend(&mut self, bytes: &[u8]) -> Result<(), EncodeError> {
        let next = self.out.len().checked_add(bytes.len()).ok_or(EncodeError::LimitExceeded(usize::MAX))?;
        if next > self.limit {
            return Err(EncodeError::LimitExceeded(next));
        }
        self.out.extend_from_slice(bytes);
        Ok(())
    }
}

fn write_string(s: &str, out: &mut Bounded<'_>) -> Result<(), EncodeError> {
    out.push(b'"')?;
    for c in s.chars() {
        match c {
            '"' => out.extend(b"\\\"")?,
            '\\' => out.extend(b"\\\\")?,
            '\u{8}' => out.extend(b"\\b")?,
            '\t' => out.extend(b"\\t")?,
            '\n' => out.extend(b"\\n")?,
            '\u{c}' => out.extend(b"\\f")?,
            '\r' => out.extend(b"\\r")?,
            c if (c as u32) < 0x20 => out.extend(format!("\\u{:04x}", c as u32).as_bytes())?,
            c => {
                let mut buf = [0u8; 4];
                out.extend(c.encode_utf8(&mut buf).as_bytes())?;
            }
        }
    }
    out.push(b'"')
}

pub(crate) fn string(s: &str, out: &mut Vec<u8>) {
    let _ = write_string(s, &mut Bounded { out, limit: usize::MAX });
}

/// A digest's object `{"hex":"<hex>","level":"<L>","puzzle":"<P>"}` (T1 draft).
fn digest(d: &Digest, out: &mut Bounded<'_>) -> Result<(), EncodeError> {
    out.extend(b"{\"hex\":")?;
    write_string(d.hex(), out)?;
    out.extend(b",\"level\":")?;
    write_string(d.level().name(), out)?;
    out.extend(b",\"puzzle\":")?;
    write_string(d.puzzle().name(), out)?;
    out.push(b'}')
}

fn exact(kind: &str, parts: &[String], out: &mut Bounded<'_>) -> Result<(), EncodeError> {
    out.extend(format!("{{\"{kind}\":").as_bytes())?;
    if let [one] = parts {
        write_string(one, out)?;
    } else {
        out.push(b'[')?;
        for (i, p) in parts.iter().enumerate() {
            if i > 0 {
                out.push(b',')?;
            }
            write_string(p, out)?;
        }
        out.push(b']')?;
    }
    out.push(b'}')
}

/// Appends the canonical encoding of `value` and its terminal line feed to `out`. On an error `out` may hold part of an
/// encoding, which the caller discards.
pub fn encode(value: &Value, out: &mut Vec<u8>) -> Result<(), Noncanonical> {
    encode_bounded(value, out, usize::MAX).map_err(|_| Noncanonical)
}

/// Appends the canonical encoding of `value` and its terminal line feed to `out`, stopping before `out.len()` exceeds
/// `limit`. On an error `out` may hold part of an encoding, which the caller discards.
pub fn encode_bounded(value: &Value, out: &mut Vec<u8>, limit: usize) -> Result<(), EncodeError> {
    encode_value_bounded(value, out, limit)?;
    let mut w = Bounded { out, limit };
    w.push(b'\n')
}

/// Appends the canonical encoding of `value` without its terminal line feed to `out`, stopping before `out.len()`
/// exceeds `limit`.
pub fn encode_value_bounded(value: &Value, out: &mut Vec<u8>, limit: usize) -> Result<(), EncodeError> {
    let mut out = Bounded { out, limit };
    let mut stack = vec![Task::Value(value)];
    while let Some(task) = stack.pop() {
        let value = match task {
            Task::Byte(b) => {
                out.push(b)?;
                continue;
            }
            Task::Key(k) => {
                write_string(k.as_str(), &mut out)?;
                out.push(b':')?;
                continue;
            }
            Task::Value(v) => v,
        };
        match value {
            Value::Unit => out.extend(b"null")?,
            Value::Bool(b) | Value::ApproxBool(b) => out.extend(if *b { b"true" } else { b"false" })?,
            Value::Int(n) => exact("int", &[n.to_str_radix(10)], &mut out)?,
            Value::Rat(r) => exact("rat", &[r.num.to_str_radix(10), r.den.to_str_radix(10)], &mut out)?,
            Value::Q5(q) => {
                exact("q5", &[q.a.to_str_radix(10), q.b.to_str_radix(10), q.d.to_str_radix(10)], &mut out)?
            }
            Value::Approx(x) => {
                let bits = x.f64_bits().ok_or(EncodeError::Noncanonical)?;
                exact("f64", &[format!("{bits:016x}")], &mut out)?;
            }
            Value::Text(t) | Value::Target(t) | Value::Tag(t) | Value::Colour(t) => {
                write_string(t.as_str(), &mut out)?
            }
            Value::Word(w) => {
                if !crate::transfer::canonical_letters(w) {
                    return Err(EncodeError::Noncanonical);
                }
                out.push(b'[')?;
                for (i, l) in w.iter().enumerate() {
                    if i > 0 {
                        out.push(b',')?;
                    }
                    out.extend(l.to_string().as_bytes())?;
                }
                out.push(b']')?;
            }
            // The letters are bounded when the word is built (`value::MenuWord::new`). The identity block's fields are
            // written in key order: `contract_rev`, `menu_id`, `menu_order`, `model_id`, `puzzle`.
            Value::MenuWord(w) => {
                if !w.identity().names_alphabet() {
                    return Err(EncodeError::Noncanonical);
                }
                out.extend(b"{\"letters\":[")?;
                for (k, [cap, item]) in w.letters().iter().enumerate() {
                    if k > 0 {
                        out.push(b',')?;
                    }
                    out.extend(format!("[{cap},{item}]").as_bytes())?;
                }
                out.extend(b"],\"menu\":{")?;
                let mut fields = w.identity().fields();
                fields.sort_by_key(|(name, _)| *name);
                for (k, (name, text)) in fields.iter().enumerate() {
                    if k > 0 {
                        out.push(b',')?;
                    }
                    write_string(name, &mut out)?;
                    out.push(b':')?;
                    write_string(text, &mut out)?;
                }
                out.extend(b"}}")?;
            }
            // An end test's verdict: its outcome's tag and its test's row, in key order (LP2 draft).
            Value::EndTest(test, outcome) => {
                out.extend(b"{\"outcome\":")?;
                write_string(outcome.tag(), &mut out)?;
                out.extend(b",\"test\":")?;
                write_string(test.row(), &mut out)?;
                out.push(b'}')?;
            }
            Value::Record(r) => {
                let fields = r.fields();
                let mut order: Vec<usize> = (0..fields.len()).collect();
                order.sort_by(|&i, &j| fields[i].0.as_str().cmp(fields[j].0.as_str()));
                if order.windows(2).any(|w| fields[w[0]].0.as_str() == fields[w[1]].0.as_str()) {
                    return Err(EncodeError::Noncanonical);
                }
                out.push(b'{')?;
                stack.push(Task::Byte(b'}'));
                for (n, &i) in order.iter().enumerate().rev() {
                    stack.push(Task::Value(&fields[i].1));
                    stack.push(Task::Key(&fields[i].0));
                    if n > 0 {
                        stack.push(Task::Byte(b','));
                    }
                }
            }
            // A list is a JSON array of its elements in order; a set's elements and a map's `{ key, value }` entries
            // are arrays in canonical key order, which a value built outside a run must already have (LP2 drafts).
            Value::List(l) | Value::Set(l) | Value::Map(l) => {
                if !in_key_order(value) {
                    return Err(EncodeError::Noncanonical);
                }
                out.push(b'[')?;
                stack.push(Task::Byte(b']'));
                for (i, item) in l.items().iter().enumerate().rev() {
                    stack.push(Task::Value(item));
                    if i > 0 {
                        stack.push(Task::Byte(b','));
                    }
                }
            }
            // A word key or a trace key is never output as letters (LG2.13, LB1.10); the LP2 draft gives neither a
            // canonical form. Nor does it give one to a compressed word, whose output would be its priced expansion
            // (DET.59), to a generator, a stream's cursor (DET.61), or to an F2 or F5 element: FP.6 wraps only int,
            // rat and q5 (PS1.5), so a program outputs the element's residue.
            // The identity tower's portable values and keys (T1 drafts): an ID, a digest and a cost, each under its
            // kind's name with its fields in key order, and a partial result under its constructor's name with its
            // payloads in order.
            Value::Id(kind, puzzle, index) => {
                out.extend(b"{")?;
                write_string(kind.name(), &mut out)?;
                out.extend(format!(":{{\"index\":{index},\"puzzle\":").as_bytes())?;
                write_string(puzzle.name(), &mut out)?;
                out.extend(b"}}")?;
            }
            Value::Digest(d) => {
                out.extend(b"{\"digest\":")?;
                digest(d, &mut out)?;
                out.push(b'}')?;
            }
            Value::Cost(puzzle, unit, count) => {
                if count.sign() == num_bigint::Sign::Minus {
                    return Err(EncodeError::Noncanonical);
                }
                out.extend(b"{\"cost\":{\"count\":")?;
                exact("int", &[count.to_str_radix(10)], &mut out)?;
                out.extend(b",\"puzzle\":")?;
                write_string(puzzle.name(), &mut out)?;
                out.extend(b",\"unit\":")?;
                write_string(unit.name(), &mut out)?;
                out.extend(b"}}")?;
            }
            // A rotation request is KN3.7's binding object; one that names no menu has no form (T3 draft).
            Value::RotationRequest(r) => {
                if !r.encode(out.out) {
                    return Err(EncodeError::Noncanonical);
                }
                if out.out.len() > out.limit {
                    return Err(EncodeError::LimitExceeded(out.out.len()));
                }
            }
            Value::Sum(s) if s.portable() => {
                out.push(b'{')?;
                write_string(s.ctor(), &mut out)?;
                out.extend(b":[")?;
                stack.push(Task::Byte(b'}'));
                stack.push(Task::Byte(b']'));
                for (i, item) in s.payload().iter().enumerate().rev() {
                    stack.push(Task::Value(item));
                    if i > 0 {
                        stack.push(Task::Byte(b','));
                    }
                }
            }
            Value::Closure(_)
            | Value::Fn(_)
            | Value::Receipt(_)
            | Value::WordEqualityKey(_)
            | Value::TraceEqualityKey(_)
            | Value::MenuWordKey(_)
            | Value::Compressed(_)
            | Value::Generator(_)
            | Value::Field(..)
            | Value::Bytes(_)
            | Value::WordStream(_)
            | Value::PoseTableIndex(_)
            | Value::Sum(_)
            | Value::Holds(_)
            | Value::Handle(_) => return Err(EncodeError::Noncanonical),
        }
    }
    Ok(())
}

/// Whether a set holds distinct elements in canonical key order, and a map `{ key, value }` entries under distinct keys
/// in that order (DET.9). Other values pass.
fn in_key_order(value: &Value) -> bool {
    let increasing = |keys: Vec<&Value>| keys.windows(2).all(|w| value_order(w[0], w[1]) == Ordering::Less);
    match value {
        Value::Set(s) => increasing(s.items().iter().collect()),
        Value::Map(m) => {
            let entry = |e: &Value| match e {
                Value::Record(r) => r.fields().iter().map(|(k, _)| k.as_str()).eq(["key", "value"]),
                _ => false,
            };
            m.items().iter().all(entry) && increasing(m.items().iter().map(entry_key).collect())
        }
        _ => true,
    }
}
