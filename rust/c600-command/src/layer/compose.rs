//! `macro.compose {operands, composition}` (H-08; U1-058, U4-051): the draft made of words that the solver names.
//!
//! - An operand is what `macro.add` takes, a macro at its version or a word, and becomes the same one part of the draft. The
//!   composition is `concat`, the words one after the other; `conjugate`, A B A⁻¹; `commutator`, A B A⁻¹ B⁻¹; or
//!   `inverse`, what undoes the words. A star without a sign has the sign +1, as everywhere.
//! - A macro stays named by its version, also where it is undone, so the draft shows what it is made of and every preview
//!   reads the macros again.
//! - The composition becomes the Core, and Prepare and Cleanup are empty: the draft holds it and nothing else. The three
//!   phases are one action, and so one step of the desk's history, which brings the earlier draft back. Operands that do
//!   not fit write nothing.
//! - The solver alone presses it. It previews, saves and turns nothing, and it looks at no target and no state: what it
//!   computes is a function of the words that it is given (ADR-D01.8).

use super::setups::result_of;
use super::solving::{phase_value, undoing, CLEANUP, CORE, INVERSE, PREPARE};
use super::*;

/// H-08's row that composes words into the draft.
pub const COMPOSE: &str = "macro.compose";
/// The most words of one composition.
pub const OPERANDS: usize = 64;

pub(super) fn row(id: &str) -> bool {
    id == COMPOSE
}

/// Reads the form of H-08's `WordRefs`: 1 to [`OPERANDS`] words, each an object that the row reads as `macro.add` does.
pub(crate) fn operands(value: &Value) -> Option<&[Value]> {
    let words = value.as_array().filter(|words| (1..=OPERANDS).contains(&words.len()))?;
    words.iter().all(|word| word.as_object().is_some()).then_some(words)
}

fn undone(parts: &[Value]) -> Option<Vec<Value>> {
    parts.iter().map(undoing).collect()
}

/// The parts of the composition `how` of `words`, one part for each.
fn composed(how: &str, mut words: Vec<Value>) -> Result<Vec<Value>, Error> {
    let wrong = |detail: String| Error::new(code::ARGUMENT_FORM, detail);
    let back = undone(&words).ok_or_else(|| wrong("a scramble is no word of a composition".into()))?;
    match (how, words.len()) {
        ("inverse", _) => Ok(back.into_iter().rev().collect()),
        ("concat", 2..) => Ok(words),
        ("concat", _) => Err(wrong("`concat` takes two words or more".into())),
        ("conjugate", 2) => Ok([words, back[..1].to_vec()].concat()),
        ("commutator", 2) => {
            words.extend(back);
            Ok(words)
        }
        ("conjugate" | "commutator", _) => Err(wrong(format!("`{how}` takes exactly two words, A and B"))),
        _ => Err(wrong("a composition is `inverse`, `concat`, `conjugate` or `commutator`".into())),
    }
}

/// Whether `core` is a composition of words ([`composed`]). Letters do not say whether they were undone.
fn is_composed(core: &[Value]) -> bool {
    let word = |part: &Value| part.get("record").is_some() || solving::entered(part).is_some();
    let forward = |part: &Value| part.get(INVERSE).is_none();
    let back = |part: &Value| part.get("record").is_none() || !forward(part);
    let of_two = |how: &str| {
        let two = core.get(..2).filter(|two| core.len() > 2 && two.iter().all(forward));
        two.is_some_and(|two| composed(how, two.to_vec()).is_ok_and(|made| made == core))
    };
    let in_a_row = core.len() <= OPERANDS
        && (!core.is_empty() && core.iter().all(back) || core.len() > 1 && core.iter().all(forward));
    core.iter().all(word) && (in_a_row || of_two("conjugate") || of_two("commutator"))
}

/// The three phases with `core` alone, by the names of their records, which a journal keeps in rising order.
fn written(core: Vec<Value>) -> Vec<RecordWrite> {
    let phases = [(CLEANUP, Vec::new()), (CORE, core), (PREPARE, Vec::new())];
    let write =
        |(name, parts)| RecordWrite { name: str::to_owned(name), value: Some(phase_value(COMPOSE, name, parts)) };
    phases.map(write).into()
}

impl<S: Store> CommandLayer<S> {
    /// The turns of 600-cell-Full are composed, so the row needs the retained puzzle.
    pub(super) fn compose_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The Core that the row writes for `args`, with the operands' parts, when the draft takes it.
    pub(super) fn composition(&self, args: &Value) -> Result<(Vec<Value>, Vec<Value>), Error> {
        self.compose_gate()?;
        let form = || Error::new(code::ARGUMENT_FORM, format!("a composition takes a list of 1 to {OPERANDS} words"));
        let operands = args.get("operands").and_then(operands).ok_or_else(form)?;
        let how = args.get("composition").and_then(Value::as_str).unwrap_or_default();
        let words = operands.iter().map(|operand| self.added_part(operand)).collect::<Result<Vec<_>, _>>()?;
        let core = composed(how, words.clone())?;
        self.fits_alone(&core, Some(&mut Vec::new()))?;
        Ok((words, core))
    }

    /// Whether the draft takes `core` alone: no scramble stands in it, and the word is one that the kernel reads.
    fn fits_alone(&self, core: &[Value], reads: Option<&mut Vec<RecordRead>>) -> Result<(), Error> {
        self.keeps_apart(COMPOSE, core)?;
        self.phases(reads, &[(PREPARE, &[]), (CORE, core), (CLEANUP, &[])]).map(drop)
    }

    pub(super) fn write_composition(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (words, core) = self.composition(&invocation.args)?;
        self.keep_makers_undone(&words, &core);
        let writes = written(core);
        let writes = self.checked_writes(COMPOSE, &result_of(&writes), Cow::Owned(writes))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(Meta::of(caller, invocation, request), job, writes, None);
        self.transact(adoption)
    }

    /// Letters that were handed out stay the work of whoever made them ([`notes`]), also when they stand undone in `core`
    /// and nothing there names the word any more: those of one operand, and the word that all the operands spell together,
    /// as a phase counts it that holds them ([`CommandLayer::phase_blocks`]).
    fn keep_makers_undone(&mut self, words: &[Value], core: &[Value]) {
        let undone = |word: &&Value| undoing(word).is_some_and(|back| core.contains(&back));
        let spelled =
            |parts: &[Value]| parts.iter().map(solving::entered).collect::<Option<Vec<_>>>().map(|all| all.concat());
        let all = spelled(words).filter(|all| spelled(core) == Some(solving::undone(all)));
        let each = words.iter().filter(undone).filter_map(solving::entered);
        for letters in each.chain(all).filter(|letters| letters.len() > 1) {
            let Some(maker) = self.handed_out(&letters).cloned() else { continue };
            let back = crate::macros::literal_digest(Alphabet::Full, &solving::undone(&letters));
            self.keep_handed_out(vec![back], maker);
        }
    }

    /// Whether a stored completion under the row is one that it makes: the three phases with a composition as the Core and
    /// nothing in the others, by the solver.
    pub(super) fn replay_composition(&self, stored: &Transaction) -> Result<(), String> {
        let shell = matches!(stored.caller, Caller::Shell) && !stored.confirm && stored.budget.is_none();
        let core = stored.records.iter().find(|write| write.name == CORE).and_then(|write| write.value.as_ref());
        let core = core.and_then(solving::parts).unwrap_or_default();
        let own = is_composed(core)
            && written(core.to_vec()) == stored.records
            && stored.result.as_deref() == Some(&*result_of(&stored.records));
        match shell && own && self.fits_alone(core, None).is_ok() {
            true => Ok(()),
            false => Err(format!("{}: phases that `{COMPOSE}` does not write", stored.event)),
        }
    }
}
