//! Rotation requests in a run (T3 draft until the IR freeze, PHS.49): LG2.4's [D] sentence on amendment A6, KN3.4 and
//! KN3.7 to KN3.9, the language half of CT-LG2-16.
//!
//! A [`RotationRequest`] holds one KN3.7 binding: the request line as written, the cap, a menu operation and the pinned
//! menu's set and order digests. A program gets one from the host, as an argument or a host row's answer, or writes an
//! exact literal ([`c600_ir::Lit::Rotation`]); nothing else makes one. The run never decodes the line: the kernel does
//! when the host resolves the request (`resolve`, [`c600_ir::KernelOp::Resolve`]), and refuses a malformed line with
//! `KN2:input.rotation_request_malformed`, with nothing chosen. A literal names no menu until a run reads it with its
//! pinned menu, as a menu-word literal does (KN3.8: a run's literal binds the menu the run pins); a run that pins none
//! stops at the literal with [`MENU_BINDING_MISMATCH`], as free mode, which pins no menu, refuses a menu request
//! (KN3.7). A host value keeps the digests it names, and the kernel checks them, and an M line's own, against the menu
//! its state pins.
//!
//! # Drafts
//!
//! - The logical size (DET.57): one byte per byte of the line, 4 for the cap, 1 for the operation and 64 for each
//!   digest.
//! - The canonical form (FP.5): `{"rotation_request":<binding>}`, where the binding is KN3.7's canonical FP.5 object
//!   with its keys in order, `{"cap":N,"menu":{"order":"<hex>","set":"<hex>"},"operation":{"kind":"menu_drag"},
//!   "request":"<line>"}`. A request that names no menu, a literal not yet read by a run, has none.
//! - A request has no exact equality and no key order, and no goal or evidence takes one (the checker's rules); it is
//!   never converted to or from text, bytes, a number, an approximation or a record.

use c600_ir::RotationOp;

use crate::encode::string;

/// `KN2:input.menu_binding_mismatch`: a rotation request literal in a run that pins no menu (KN3.7, KN3.8).
pub const MENU_BINDING_MISMATCH: &str = "KN2:input.menu_binding_mismatch";

/// ERR.8's typed rotation refusal context at the host boundary (IR-15 draft).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailedFact {
    MalformedField { field: String },
    MenuBinding { source: String, differs: String, expected: Option<String>, held: Option<String> },
    SearchBound { n: String, d: String, limit: u128 },
    SearchBoundNat { field: String, digits: usize },
}

impl FailedFact {
    /// The fact of a rotation request literal in a run that pins no menu (ERR.8; FREEZE-15, IR-15 draft): the one the
    /// kernel gives a binding in free mode, which pins no menu, so `expected` is none, and the literal names none, so
    /// `held` is none too (KN3.7, KN3.8).
    pub fn free_mode_literal() -> FailedFact {
        FailedFact::MenuBinding {
            source: "binding".into(),
            differs: "free_mode_pins_no_menu".into(),
            expected: None,
            held: None,
        }
    }
}

/// The bytes a digest of the binding counts in the logical size: 64 lowercase hexadecimal digits (KN3.7).
const DIGEST_SIZE: u128 = 64;

/// One KN3.7 binding of a menu request (T3 draft).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RotationRequest {
    line: String,
    cap: u32,
    operation: RotationOp,
    /// The pinned menu's set and order digests; `None` for a literal that no run has read yet.
    menu: Option<(String, String)>,
}

impl RotationRequest {
    /// A request bound to a menu by its set and order digests, as a host gives one.
    pub fn new(operation: RotationOp, cap: u32, line: &str, set: &str, order: &str) -> RotationRequest {
        RotationRequest { line: line.into(), cap, operation, menu: Some((set.into(), order.into())) }
    }

    /// A literal's request, which names no menu until a run reads it.
    pub fn literal(operation: RotationOp, cap: u32, line: &str) -> RotationRequest {
        RotationRequest { line: line.into(), cap, operation, menu: None }
    }

    /// This request bound to the menu `set` and `order`, the run's pinned menu for a literal.
    pub fn pinned(&self, set: &str, order: &str) -> RotationRequest {
        RotationRequest { menu: Some((set.into(), order.into())), ..self.clone() }
    }

    /// The request line as written: the bytes KN3.7's decoder reads.
    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn cap(&self) -> u32 {
        self.cap
    }

    pub fn operation(&self) -> RotationOp {
        self.operation
    }

    /// The set and order digests of the menu the request binds, if it names one.
    pub fn menu(&self) -> Option<(&str, &str)> {
        self.menu.as_ref().map(|(set, order)| (set.as_str(), order.as_str()))
    }

    /// DET.57's logical size.
    pub fn size(&self) -> u128 {
        (self.line.len() as u128).saturating_add(4 + 1 + 2 * DIGEST_SIZE)
    }

    /// An upper bound of the canonical form's length: the line's escaped text, the cap, the operation, both digests'
    /// escaped text and 96 bytes of keys and punctuation.
    pub fn bound(&self) -> u128 {
        let escaped = |s: &str| 2 + 6 * s.len() as u128;
        let (set, order) = self.menu().unwrap_or(("", ""));
        escaped(&self.line) + 10 + self.operation.name().len() as u128 + escaped(set) + escaped(order) + 96
    }

    /// Appends the canonical form, or `false` when the request names no menu and so has none.
    pub(crate) fn encode(&self, out: &mut Vec<u8>) -> bool {
        let Some((set, order)) = self.menu() else { return false };
        out.extend_from_slice(b"{\"rotation_request\":{\"cap\":");
        out.extend_from_slice(self.cap.to_string().as_bytes());
        out.extend_from_slice(b",\"menu\":{\"order\":");
        string(order, out);
        out.extend_from_slice(b",\"set\":");
        string(set, out);
        out.extend_from_slice(b"},\"operation\":{\"kind\":");
        string(self.operation.name(), out);
        out.extend_from_slice(b"},\"request\":");
        string(&self.line, out);
        out.extend_from_slice(b"}}");
        true
    }
}
