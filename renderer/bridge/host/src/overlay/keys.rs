//! A set of keys as a file (ADR-D01.74; the round of the ADR changes, package P11): what the layer's rows
//! `file.keymap.export` and `file.keymap.check` need of the keys in force, and the prepared change that reads a checked
//! file in ([`super::m6h_overlay_preview`]).
//!
//! - The layer gets the keys of one moment ([`Moment`]) whenever they changed, so a check that runs on the document
//!   worker compares with the keys that were in force when it was asked for.
//! - What was checked is what is read in: the host keeps the last few sets that were checked, by the file and the digest
//!   of its bytes, and reads no file again. A set is read in only over the keys that it was compared with; when they
//!   changed since, the file must be checked again, because the numbers that the solver saw are no longer true.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use c600_command::customisation::KeysInForce;
use c600_command::documents::{CheckedFile, Made, MACRO_CHECKS};
use c600_command::Error;
use c600_kernel::json::Value;
use c600_overlay::{check_keys, lay, name_of, one_each, own_keys, own_set, plan_keys, KeySet, Prepared, Product};
use c600_overlay::{KEYS_FORMAT, KEYS_MAX_BYTES};
use c600_session::persist::codes;

use super::{held, layer, live_tools, place, refuse, with_tools, File, LiveTools, Overlay, Way};
use crate::{Failure, ShellHost, M6H_E_INVALID_ARGUMENT};

/// A set of keys that was checked, with the solver's own keys that it was compared with.
struct Checked {
    file: CheckedFile,
    set: KeySet,
    own: Value,
}

/// The last sets that were checked, the newest last.
type Checks = Arc<Mutex<VecDeque<Checked>>>;

/// The keys in force of one moment.
struct Moment {
    product: Product,
    /// The overlay file, with one entry for each place.
    file: File,
    checks: Checks,
}

impl KeysInForce for Moment {
    fn own(&self) -> Value {
        own_keys(&self.file)
    }

    fn file(&self, destination: &str) -> Made {
        let set = own_set(&self.product, &self.file, &name_of(destination));
        Made { format: KEYS_FORMAT, bytes: set.text().into_bytes(), holds: ("bindings", set.bindings.len()) }
    }

    fn limit(&self) -> usize {
        KEYS_MAX_BYTES
    }

    fn check(&self, bytes: &[u8]) -> Result<Value, Error> {
        Ok(check_keys(&self.product, &self.file, &read(bytes)?).json())
    }

    fn keep(&self, file: &CheckedFile, bytes: &[u8]) {
        let Ok(set) = read(bytes) else { return };
        let mut checks = self.checks.lock().unwrap_or_else(PoisonError::into_inner);
        checks.retain(|held| held.file != *file);
        checks.push_back(Checked { file: file.clone(), set, own: self.own() });
        while checks.len() > MACRO_CHECKS {
            checks.pop_front();
        }
    }
}

fn read(bytes: &[u8]) -> Result<KeySet, Error> {
    KeySet::parse(bytes).map_err(|fault| Error::new(codes::FORMAT, format!("the set of keys: {fault}")))
}

/// What a handle keeps for the rows of a set of keys: the moment that the layer has, with what it was made of, and the
/// checks, which outlive it.
#[derive(Default)]
pub(super) struct Keys {
    now: Option<(File, LiveTools, Arc<Moment>)>,
    checks: Checks,
}

impl Keys {
    /// Forgets the moment, because the product changed.
    pub(super) fn renew(&mut self) {
        self.now = None;
    }
}

impl Overlay {
    /// The keys in force now, for the layer, or none before the overlay is laid. The same keys give the same moment.
    pub(super) fn keys_in_force(&mut self, tools: &LiveTools) -> Option<Arc<dyn KeysInForce>> {
        let file = self.store.as_ref()?.overlay();
        if let Some((_, _, moment)) = self.keys.now.as_ref().filter(|(of, with, _)| of == file && with == tools) {
            return Some(moment.clone());
        }
        // The solver's own modules in the place of shipped ones have no part in the keys.
        let product = with_tools(self.product.as_ref()?, tools);
        let one = one_each(file, &lay(&product, file));
        let moment = Arc::new(Moment { product, file: one, checks: self.keys.checks.clone() });
        self.keys.now = Some((file.clone(), tools.clone(), moment.clone()));
        Some(moment)
    }
}

/// Plans the change that reads in the set of keys which `request` names, `{"keys": {"file", "sha256"}}`, as its check
/// answered them, and stages it in the open session.
pub(super) fn read_in(shell: &mut ShellHost, request: &BTreeMap<String, Value>) -> Result<(Prepared, Way), Failure> {
    let checked = request.get("keys").and_then(CheckedFile::from_json).filter(|_| request.len() == 1);
    let checked = checked.ok_or_else(|| {
        (
            M6H_E_INVALID_ARGUMENT,
            "the set of keys: expected the file and the SHA-256 that its check answered".to_owned(),
        )
    })?;
    let tools = live_tools(shell);
    place(shell).ok_or_else(|| refuse("no session is open"))?;
    let overlay = held(shell)?;
    let store = overlay.store()?;
    let product = overlay.product.as_ref().ok_or_else(|| refuse("the overlay is not laid yet"))?;
    let product = overlay.with(product, &tools, store.overlay());
    let now = own_keys(&one_each(store.overlay(), &lay(&product, store.overlay())));
    let set = {
        let checks = overlay.keys.checks.lock().unwrap_or_else(PoisonError::into_inner);
        let one = checks.iter().find(|held| held.file == checked);
        let one = one.ok_or_else(|| refuse("this file was not checked, or too long ago; check it again"))?;
        if one.own != now {
            return Err(refuse("your keys changed since this file was checked; check it again"));
        }
        one.set.clone()
    };
    let (next, change) = plan_keys(&product, store.overlay(), &set, &checked.sha256).map_err(refuse)?;
    let prepared = store.prepare(next).map_err(refuse)?;
    let layer = layer(shell).ok_or_else(|| refuse("no session is open"))?;
    let staged = layer.stage_key_set(&checked, change).map_err(|error| refuse(error.detail))?;
    Ok((prepared, Way::Script(Box::new(staged))))
}
