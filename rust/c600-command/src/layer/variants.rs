//! `macro.variant.create {macro, transform}` (H-08; U2-048, U3-077, U5-031, U6-027; ADR-D01.8, .68): a new macro that is
//! a saved one changed in a way that the solver names. A copy that the solver laid on the puzzle by hand is kept here too.
//!
//! - The transform is `"inverse"`, what undoes the macro; `{"rotation": n}`, the macro carried by the rotation n of K⁺, 0 to
//!   7199, turn by turn into legal turns ([`rigid::copy_word`]); or `{"reference": word}`, R⁻¹ M R in the order of the
//!   turns, for a word R as `macro.add` takes it. A rotation of 0 and a word without turns are the identity: a macro of
//!   the same turns. A mirror image is no transform of this row.
//! - The solver names all of it. No target, state or place is read, and nothing is sought, ranked or scored.
//! - What the rotated turns do is checked against what the macro's do before anything is saved. The kernel applies both
//!   words whole.
//! - The macro that it is made from stays as it is. The new one gets a name that no macro has, made of the old name and
//!   the transform, and is saved in one action, which one step of the desk's history takes back. Nothing is selected, put
//!   into the draft or run.
//! - The new record's source is the pin of the macro and `transform`, where a word R is the list of its one part, as a
//!   phase of the draft holds it, or of none. The turns, the name and the ways of the table follow from that and from
//!   the records, so a replay computes them again. The ways are those of the words that it was made of, also where a
//!   rotation has carried their turns to another place: the table's work is told as such.
//! - The block names the blocks of the words that it is made of, as that of a phase does ([`super::library`]), and an
//!   identity keeps the macro's own.

use c600_jumble::kplus::ORDER;
use c600_jumble::{levels, rigid};

use super::library::{as_written, with_ways};
use super::solving::{undoing, INVERSE};
use super::*;

/// H-08's row that saves a changed copy of a macro.
pub const CREATE: &str = "macro.variant.create";
/// The member of a macro's source that says how it was made from the macro that the source pins.
pub(super) const TRANSFORM: &str = "transform";
const ROTATION: &str = "rotation";
const REFERENCE: &str = "reference";

pub(super) fn row(id: &str) -> bool {
    id == CREATE
}

/// The only member of `value`, by its name.
fn only<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.as_object().filter(|fields| fields.len() == 1)?.get(name)
}

fn rotation(value: &Value) -> Option<u16> {
    only(value, ROTATION)?.as_i64().and_then(|n| u16::try_from(n).ok()).filter(|&n| usize::from(n) < ORDER)
}

/// Whether `value` has the form of H-08's `ExactTransformRef`, or that of a source, where a word R is a list of its one part or
/// of none. The row that saves a variant takes no list ([`CommandLayer::transformed`]), and the one that checks one takes that
/// of its own source ([`super::compare`]).
pub(crate) fn is_transform(value: &Value) -> bool {
    let one = |word: &Value| word.as_object().is_some() || word.as_array().is_some_and(|parts| parts.len() <= 1);
    value.as_str() == Some(INVERSE) || rotation(value).is_some() || only(value, REFERENCE).is_some_and(one)
}

/// What the source of a variant says.
#[derive(Clone)]
pub(super) struct Variant {
    /// The macro that it was made from, as the source pins it.
    of: RecordRead,
    transform: Value,
    /// The parts of its word, as a phase of the draft would hold them.
    items: Vec<Value>,
    /// The rotation that carries them.
    rotation: u16,
}

impl Variant {
    /// Whether `other` has the same transform. A macro in it is the same one at every version that has its record, as undo and
    /// redo give it another version.
    pub(super) fn same_transform(&self, other: &Variant) -> bool {
        let pins = |of: &Variant| {
            let mut parts = only(&of.transform, REFERENCE)?.as_array()?.to_vec();
            for part in &mut parts {
                let Value::Object(fields) = part else { continue };
                fields.remove("version");
            }
            Some(parts)
        };
        self.transform == other.transform || pins(self).is_some_and(|own| pins(other) == Some(own))
    }

    /// The variant of the macro `of` under `transform` in the source's form.
    fn new(of: RecordRead, transform: Value) -> Option<Variant> {
        let pin = of.to_json();
        let (items, turned) = if transform.as_str() == Some(INVERSE) {
            (vec![undoing(&pin)?], 0)
        } else if let Some(turned) = rotation(&transform) {
            (vec![pin], turned)
        } else {
            let word = only(&transform, REFERENCE)?.as_array().filter(|parts| parts.len() <= 1)?;
            let is_word = |part: &Value| part.get("record").is_some() || solving::entered(part).is_some();
            let back = word.iter().map(undoing).collect::<Option<Vec<_>>>().filter(|_| word.iter().all(is_word))?;
            ([&back[..], &[pin], word].concat(), 0)
        };
        Some(Variant { of, transform, items, rotation: turned })
    }

    /// Reads the source of a macro. `None` for one that is no variant.
    pub(super) fn read(source: &Value) -> Option<Variant> {
        let text = |key: &str| source.get(key)?.as_str().map(str::to_owned);
        let version = u64::try_from(source.get("version")?.as_i64()?).ok()?;
        let record = text("record").filter(|name| name.starts_with(MACRO_PREFIX))?;
        let of = RecordRead { record, version, digest: text("digest")? };
        Variant::new(of, source.get(TRANSFORM)?.clone())
    }

    pub(super) fn of(&self) -> &RecordRead {
        &self.of
    }

    pub(super) fn transform(&self) -> &Value {
        &self.transform
    }

    pub(super) fn items(&self) -> &[Value] {
        &self.items
    }

    pub(super) fn rotation(&self) -> u16 {
        self.rotation
    }

    /// The macro and the transform, for the library's list.
    pub(super) fn told(&self) -> Value {
        json::object([
            ("record", Value::String(self.of.record.clone())),
            (TRANSFORM, self.transform.clone()),
            ("version", Value::Int(self.of.version as i64)),
        ])
    }

    /// The name of its macro, while no other macro has it.
    fn name(&self) -> String {
        let of = &self.of.record[MACRO_PREFIX.len()..];
        match self.transform.as_str() {
            Some(how) => format!("{of} {how}"),
            None if only(&self.transform, ROTATION).is_some() => format!("{of} {ROTATION} {}", self.rotation),
            None => format!("{of} {REFERENCE}"),
        }
    }
}

/// The word of a variant with the blocks of the words in it, and whether it is one of them as it stands.
type Word = (Vec<i64>, Vec<String>, bool);

impl<S: Store> CommandLayer<S> {
    /// Only turns of 600-cell-Full are changed, by the kernel of the retained puzzle.
    pub(super) fn variant_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The word of `variant`. With `admit`, the host's reader must admit the words in it, as for a phase of the draft.
    fn variant_word(&self, variant: &Variant, admit: bool) -> Result<Word, Error> {
        let (letters, blocks, single) = self.parts_word(&variant.items, admit)?;
        if variant.rotation == 0 {
            return Ok((letters, blocks, single));
        }
        let copy = rigid::copy_word(self.exact_model()?, &letters, variant.rotation);
        Ok((copy.map_err(|error| Error::new(CERTIFICATE, error.0))?, blocks, false))
    }

    fn exact_model(&self) -> Result<&c600_jumble::Context, Error> {
        let missing = || Error::new(code::ROW_NOT_BUILT, "a turned copy needs the host's pinned twist menu");
        self.twists.as_ref().map(|twists| &*twists.context).ok_or_else(missing)
    }

    /// The first name that no macro has: the variant's own, or that with a number from 2 on.
    fn free_name(&self, variant: &Variant) -> String {
        let name = variant.name();
        let free = |name: &String| self.record(&macro_record(name)).is_none();
        let numbered = (2..).map(|n: u64| format!("{name} {n}"));
        std::iter::once(name.clone()).chain(numbered).find(free).expect("the library is finite")
    }

    /// The variant that `args` name and its word, when it can be saved.
    pub(super) fn variant(&self, args: &Value) -> Result<(Variant, Word), Error> {
        self.variant_gate()?;
        let missing = Value::Null;
        let of = self.macro_pin(args.get("macro").unwrap_or(&missing))?;
        let variant = self.transformed(of, args.get(TRANSFORM).unwrap_or(&missing))?;
        let word = self.variant_word(&variant, true)?;
        self.no_scramble(&word.0)?;
        self.word_recipe(&word.0)?;
        Ok((variant, word))
    }

    /// The variant of the macro `of` under `asked`, an `ExactTransformRef`, whose word R is looked up as it stands now.
    pub(super) fn transformed(&self, of: RecordRead, asked: &Value) -> Result<Variant, Error> {
        let form = || {
            let detail = "a macro is changed by `\"inverse\"`, `{\"rotation\": n}` with n from 0 to 7199, or \
                          `{\"reference\": word}`";
            Error::new(code::ARGUMENT_FORM, detail)
        };
        let asked = Some(asked).filter(|asked| is_transform(asked)).ok_or_else(form)?;
        let transform = match only(asked, REFERENCE) {
            Some(Value::Array(_)) => return Err(form()),
            Some(word) => json::object([(REFERENCE, Value::Array(self.word_part(word)?.into_iter().collect()))]),
            None => asked.clone(),
        };
        Variant::new(of, transform).ok_or_else(form)
    }

    /// Whether what `letters` do is the image, under the rotation of `variant`, of what its macro does.
    fn carries(&self, variant: &Variant, letters: &[i64]) -> Result<(), Error> {
        if variant.rotation == 0 {
            return Ok(());
        }
        let broken = |error: c600_jumble::state::EngineError| Error::new(CERTIFICATE, error.0);
        let exact = self.exact_model()?;
        let tables = levels::tables(exact).map_err(broken)?;
        let does = |word: &[i64]| self.kernel.effect(&self.word_recipe(word)?).map_err(kernel_error);
        let (original, copy) = (does(&self.parts_word(&variant.items, false)?.0)?, does(letters)?);
        match rigid::is_copy(exact, &tables, &original, &copy, variant.rotation).map_err(broken)? {
            true => Ok(()),
            false => Err(Error::new(CERTIFICATE, "the copy of this macro does something else than the macro")),
        }
    }

    /// The turns `word` as the kernel reads them.
    fn word_recipe(&self, word: &[i64]) -> Result<Recipe, Error> {
        self.recipe_of(&word.iter().map(|&turn| turn as i32).collect::<Vec<_>>())
    }

    /// `macro.variant.create {macro, transform}`: one record write under a name that was free.
    pub(super) fn write_variant(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (variant, (letters, blocks, single)) = self.variant(&invocation.args)?;
        self.carries(&variant, &letters)?;
        let provenance = self.block_over(&letters, &blocks, single)?;
        let name = self.free_name(&variant);
        let record = macro_record(&name);
        let made = Macro {
            name,
            alphabet: Alphabet::Full,
            identity: self.kernel.identity(),
            length: letters.len() as u64,
            literal: crate::macros::literal_digest(Alphabet::Full, &letters),
            letters,
            start: self.state_digest().to_owned(),
            source: self.variant_source(&variant),
            keys: Alphabet::Full.contracts(),
        };
        let value = RecordValue { payload: made.to_payload(), provenance };
        let adoption = self.plan_record(Meta::of(caller, invocation, request), record, value);
        self.transact(adoption)
    }

    fn variant_source(&self, variant: &Variant) -> Value {
        let Value::Object(mut fields) = variant.of.to_json() else { unreachable!("a pin is an object") };
        fields.insert(TRANSFORM.to_owned(), variant.transform.clone());
        with_ways(Value::Object(fields), &self.ways_in(&variant.items))
    }

    /// Whether the stored write of `value` to `name` by the row is one that it makes while the records stand as they do:
    /// the turns, the name and the source follow from the macro that the source pins, and the block is one of its words'.
    pub(super) fn replay_variant(&self, stored: &Transaction, name: &str, value: &RecordValue) -> Result<(), String> {
        let bad = |why: &str| format!("a write of `{name}` by `{CREATE}` {why}");
        let shell = matches!(stored.caller, Caller::Shell) && !stored.confirm;
        let read = Macro::from_payload(&value.payload).filter(|_| shell);
        let (read, variant) = read
            .and_then(|read| Variant::read(&read.source).map(|variant| (read, variant)))
            .ok_or_else(|| bad("that is no variant of a macro"))?;
        if variant.rotation != 0 && self.twists.is_none() {
            return Err(bad("replays only under its twist menu (open_with_menu)"));
        }
        let stands = RecordRead::of(&variant.of.record, self.records.get(&variant.of.record)) == variant.of;
        let word = self.variant_word(&variant, false).ok().filter(|_| stands && self.variant_gate().is_ok());
        let (letters, blocks, single) = word.ok_or_else(|| bad("whose macro does not stand as it names it"))?;
        let typed = variant.items.iter().any(|item| solving::entered(item).is_some());
        let made = read.name == self.free_name(&variant)
            && macro_record(&read.name) == name
            && read.identity == self.kernel.identity()
            && read.letters == letters
            && read.source == self.variant_source(&variant)
            && as_written(&value.provenance, &blocks, single, typed);
        match made {
            true => Ok(()),
            false => Err(bad("whose turns, name or block do not follow from its macro")),
        }
    }
}
