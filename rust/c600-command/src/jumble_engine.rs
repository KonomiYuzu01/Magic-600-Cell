//! The jumbled puzzle under the session's pinned menu, for who turns the steps of a solve again outside the layer (W13): the
//! check of a log. Each step is the layer's own, by the same functions as live and as in the journal's replay
//! ([`crate::jumble`]), so that a log, a reopened session and the live one cannot come to different poses. What is turned
//! again was admitted when it was made, so no lock is asked.

use c600_jumble::levels::{self, Base, Derivation, Derived, WordDigest};
use c600_jumble::rotation;
use c600_jumble::twist::Twist;
use c600_kernel::json::Value;
use c600_kernel::request::codes::{MENU_BINDING_MISMATCH, ROTATION_REQUEST_MALFORMED, TWIST_OFF_MENU};
use c600_kernel::request::Binding;
use c600_kernel::{IdentityBlock, Kernel, ProtectionMode, Snapshot};

use crate::jumble;
use crate::receipt::{code, Error};
use crate::twist::{record_reads, Twists};

/// The engine. It shares the exact model and the menu with its layer ([`crate::CommandLayer::jumble_engine`]).
#[derive(Clone)]
pub struct JumbleEngine(pub(crate) Twists);

/// A turn of the pinned menu.
#[derive(Clone)]
pub struct MenuTurn(Twist);

/// The poses at a step with Jumble on, or at an exit.
pub struct Poses {
    derived: Derived,
    digest: String,
    /// The jumbling journal from the solved puzzle to here.
    journal: WordDigest,
}

impl Poses {
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

/// An exit: the labels behind it, the jumbling journal's length and digest, and the certificate of its record.
pub struct Exited {
    pub state: Snapshot,
    pub letters: u64,
    pub word: String,
    pub certificate: Value,
}

fn mismatch(detail: impl Into<String>) -> Error {
    Error::new(code::STATE_HASH_MISMATCH, detail)
}

impl JumbleEngine {
    /// The jumbled puzzle's identity block, which names the pinned menu.
    pub fn identity(&self) -> IdentityBlock {
        self.0.context.identity(Some(&self.0.menu))
    }

    /// The turn of a rotation record. Its exact rotation must be the item of the pinned menu that the record names, and the
    /// record one that the journal would take. Neither the producer nor the chooser of a drag runs again (KN3.9).
    pub fn turn_of(&self, record: &Value) -> Result<MenuTurn, Error> {
        if !record_reads(record) {
            return Err(Error::new(ROTATION_REQUEST_MALFORMED, "this is no rotation record of a menu turn"));
        }
        let (twists, identity) = (&self.0, self.identity());
        let binding = Binding::from_json(record.get("binding").expect("the record reads"))?;
        let pinned = binding.menu.as_ref().map(|menu| (Some(&menu.set), Some(&menu.order)));
        if pinned != Some((identity.menu_id.as_ref(), identity.menu_order.as_ref())) {
            return Err(Error::new(MENU_BINDING_MISMATCH, "the rotation was made under another twist menu"));
        }
        let twist = rotation::replay(&twists.context, record)
            .map_err(|error| Error::new(TWIST_OFF_MENU, format!("the rotation record does not replay: {error}")))?;
        let item = twists.menu.index_of_matrix(&twists.context, twist.grip, &twist.matrix);
        let named = record.get("choice").and_then(|choice| choice.get("index")).and_then(Value::as_i64);
        if item.is_none() || item.and_then(|item| i64::try_from(item).ok()) != named {
            let detail = "the recorded rotation is not the item of the pinned menu that its record names";
            return Err(Error::new(TWIST_OFF_MENU, detail));
        }
        Ok(MenuTurn(twist))
    }

    /// The poses that `letters`, signed primitives of the standard puzzle, lead to from the solved puzzle, or from an exit's
    /// poses: a crossing's witness (JI.25, JI.26). Their labels must have the digest `labels`.
    pub fn enter(&self, from: Option<&Poses>, letters: &[i32], labels: &str) -> Result<Poses, Error> {
        let twists = &self.0;
        let (derived, digest, mut journal) = match from {
            None => {
                let entry = jumble::replay_from_solved(twists, letters, labels)?;
                (entry.derived, entry.digest, WordDigest::of(&[]))
            }
            Some(exit) => {
                let (derived, digest) = jumble::follow_exit(twists, &exit.derived, letters, labels)?;
                (derived, digest, exit.journal.clone())
            }
        };
        let way = letters.iter().map(|&letter| levels::primitive(&twists.context, i64::from(letter)));
        let way = way.collect::<Result<Vec<_>, _>>().map_err(|error| mismatch(format!("the jumbling engine: {error}")));
        journal.extend(&way?);
        Ok(Poses { derived, digest, journal })
    }

    /// The poses after `word`, and the digest of the literal word.
    pub fn turn(&self, poses: &Poses, word: &[MenuTurn]) -> Result<(Poses, String), Error> {
        let (ctx, identity) = (&*self.0.context, self.identity());
        let word: Vec<Twist> = word.iter().map(|turn| turn.0.clone()).collect();
        let base = Base::Derived(&poses.derived);
        let derivation = levels::derive_flat(ctx, base, &identity, &word, ProtectionMode::Net, &[]);
        let derived = match derivation.map_err(|error| mismatch(format!("the jumbling engine: {error}")))?? {
            Derivation::Derived(derived) => derived,
            Derivation::Refused(refused) => return Err(refused.refusal.into()),
        };
        let mut journal = poses.journal.clone();
        journal.extend(&word);
        let digest = derived.digest(ctx);
        Ok((Poses { derived, digest, journal }, levels::word_digest(&word)))
    }

    /// A5's exit at these poses, which must be a label checkpoint ([`jumble::exit`]).
    pub fn leave(&self, kernel: &Kernel, poses: &Poses) -> Result<Exited, Error> {
        // The episode is the journal's name of the crossing. What is answered here does not have it.
        let exit = jumble::exit(&self.0, kernel, &poses.derived, "e0", poses.journal.clone())?;
        let record = |key: &str| exit.record.get(key).cloned().unwrap_or(Value::Null);
        if record("poses").as_str() != Some(poses.digest()) {
            return Err(mismatch("the checkpoint's poses are not these"));
        }
        let (letters, word) = (exit.journal.letters() as u64, exit.journal.digest());
        Ok(Exited { state: exit.state, letters, word, certificate: record("certificate") })
    }
}
