//! The certificate of a macro (H-08's `file.certificate.export {macro, destination}`; K2 P6.25; U1-032, U4-020; draft): a file
//! that says exactly which word a macro is and what the word does, so that somebody else can play it and find the same.
//!
//! - It is one JSON document with a line for each field, as the record of a solve is ([`super::record_file`]): the macro's
//!   `name` and `macro_version`, the `identity` of the model, the `program` that wrote it, the number of `turns`, the `effect`
//!   by orbit with every orbit that the word moves, and the word as a `.6cs` program (`source`) that proposes it.
//! - `literal` is the digest of the turns in their order ([`crate::macros::literal_digest`]), and `net_sha256` that of where each
//!   moved sticker goes ([`Effect::net_sha256`]). Both are the kernel's, from playing the turns for this file, and not taken
//!   over from an earlier reading.
//! - `makers` says whose parts the macro has when it is not the solver's alone ([`CommandLayer::makers`]), and the program says
//!   it too. Its turns are remembered as theirs then, as those of a page of the macro are ([`CommandLayer::macro_word`]). A
//!   macro that no preview takes, because of who made it, has no certificate either ([`CommandLayer::admit_macro`]): the
//!   program in the file would hand its turns on as a word that nobody asks about.
//! - **What it does not prove** is written into it ([`PROVES_NOT`]): that the macro solves anything, or fits a state. It grants
//!   nothing either: who uses the word previews it anew.
//! - Of the solver's texts it has the name alone, and neither the note nor a state, a history or a time.
//!
//! The macro is taken as it stands when the row is pressed. The turns are played by the job, away from the frame, and the
//! document service writes the file whole or not at all.

use super::library::{of_this_puzzle, read_macro, MacroRevisionRef};
use super::record_file::document;
use super::*;
use crate::recording::word_source;

/// The word of the export's answer for the form of the file, and the document's `format`.
pub const FORMAT: &str = "c600-macro-certificate";
/// What a reader could take the file for, and what it says instead.
pub const PROVES: &str =
    "These turns, played in this order on this model, carry the stickers as net_sha256 and effect say.";
pub const PROVES_NOT: &str =
    "It does not say that the macro solves anything, that it is good for a state or a target, or \
                              that locks let it pass.";

/// A macro whose certificate was asked for.
pub struct Certificate {
    kernel: Arc<Kernel>,
    read: Macro,
    version: u64,
    makers: Option<String>,
}

impl Certificate {
    /// How many turns the macro has.
    pub fn turns(&self) -> usize {
        self.read.letters.len()
    }

    /// Plays the macro and writes the file. It fails where the kernel finds another word than the record names.
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        let Certificate { kernel, read, version, makers } = self;
        let text = |s: &str| Value::String(s.to_owned());
        let step = |turns: &[i64]| {
            let moves = turns.iter().copied().map(Value::Int).collect();
            json::object([("kind", text("word")), ("moves", Value::Array(moves))])
        };
        let recipe = kernel.recipe(&Value::Array(read.letters.chunks(WORD_CHUNK).map(step).collect()))?;
        let effect = kernel.effect(&recipe).map_err(kernel_error)?;
        if effect.expansion_sha256 != read.literal || effect.primitive_count as u64 != read.length {
            let detail = format!("the turns of `{}` are not the ones that its record names", read.name);
            return Err(Error::new(CERTIFICATE, detail));
        }
        let mut from = format!("The macro `{}`, version {version}.", read.name);
        makers.iter().for_each(|makers| from.extend([" ", makers]));
        let source = word_source(&format!("macro_{}", &read.literal[..12]), &from, &read.letters, &[]);
        Ok(document(&[
            ("format", text(FORMAT)),
            ("version", Value::Int(1)),
            ("proves", text(PROVES)),
            ("proves_not", text(PROVES_NOT)),
            ("name", text(&read.name)),
            ("macro_version", Value::Int(*version as i64)),
            ("makers", makers.as_deref().map_or(Value::Null, text)),
            ("puzzle", text(c600_kernel::PUZZLE_NAME)),
            ("identity", crate::store::identity_json(&read.identity)),
            ("turns", Value::Int(read.length as i64)),
            ("literal", text(&effect.expansion_sha256)),
            ("net_sha256", text(&effect.net_sha256)),
            ("moved_pieces", Value::Int(effect.moved_pieces as i64)),
            ("moved_stickers", Value::Int(effect.moved_stickers() as i64)),
            ("effect", rows_json(&effect.support)),
            ("source", text(&source)),
            ("program", text(&crate::build())),
        ])
        .into_bytes())
    }
}

impl<S: Store> CommandLayer<S> {
    /// The macro that `args` name, at the version that stands. It reads no turn.
    pub(super) fn certified(&self, args: &Value) -> Result<MacroRevisionRef, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, "a certificate is of one macro at its version");
        let reference = args.get("macro").and_then(MacroRevisionRef::from_json).ok_or_else(form)?;
        self.macro_at(&reference).map(|_| reference)
    }

    /// The certificate of the macro in `args`, with the record that it is of.
    pub(super) fn certificate(&self, args: &Value) -> Result<(Certificate, String), Error> {
        let reference = self.certified(args)?;
        let value = self.macro_at(&reference)?;
        let read = read_macro(value)?;
        of_this_puzzle(&read, &self.kernel)?;
        self.admit_macro(value)?;
        let makers = self.makers(&value.provenance);
        Ok((
            Certificate { kernel: Arc::clone(&self.kernel), read, version: reference.version, makers },
            reference.record,
        ))
    }

    /// Remembers the turns of the macro in `record` as those of whoever made it, since a file hands them out now.
    pub(super) fn certificate_hands_out(&mut self, record: &str) {
        let Some(value) = self.records.get(record).and_then(|held| held.value.clone()) else { return };
        let literal = value.payload.get("literal").and_then(Value::as_str).map(str::to_owned);
        if let Some(literal) = literal.filter(|_| library::others(&value.provenance)) {
            let maker = notes::Maker { block: value.provenance.clone(), document: None, import: None };
            self.keep_handed_out(vec![literal], maker);
        }
    }
}
