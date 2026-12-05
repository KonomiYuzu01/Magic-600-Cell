//! The value store (T2 draft until the IR freeze, PHS.49; KN2.12, KN2.15, ONE.21, ONE.29, ONE.30, ONE.70, DET.16,
//! DET.24): the derived and imported states that a run's kernel rows make, held engine-side by the command layer, one
//! store per engine epoch ([`crate::layer::CommandLayer::values`]), and the host handles that name them.
//!
//! - **Entries** are keyed by their derivation ([`ValueKey`], ONE.21): a derived value by its base, named by its
//!   revision (KN0.2's `RevisionRef`: session, head event and digest) or by the digest of the base value's own key,
//!   by the `Digest<literal word>` of its word, and by the protection it was derived under. An imported value is
//!   keyed by its identity block, raw table and claim. Each entry keeps its stored derivation ([`Recipe`]): the base,
//!   literal letters and protection, or the pinned menu, raw table and claim. The value itself may be evicted
//!   ([`ValueStore::evict`]); the entry, its recipe and its value's digest stay, so a host recomputes the same value
//!   from them (KN2.15).
//! - **Roots** are the snapshots the runs read, by revision or by digest. They are no derived values (KN2.12), so the
//!   store never evicts them.
//! - **Handles** ([`Named`]) name a root, an entry, a level value of one, a piece of evidence or a raw pose table. A
//!   handle's id names the epoch and the handle: its high 32 bits are the engine epoch's handle tag and its low 32
//!   bits are the handle's index. Tags are unique within the engine's session history. An ended epoch's handle is
//!   refused with `KN2:stale.epoch_changed` ([`ValueStore::named`]); the stored derivation it named still recomputes
//!   the same value in the new epoch's store. An unissued index in the current epoch is `KN5:input.argument_form`.
//! - The store holds at most [`HELD_VALUES`] values (KN2.15): keeping one more evicts the least recently used held
//!   value, as [`ValueStore::evict`] does, so its entry, recipe and digest stay and a host recomputes it. Roots are not
//!   counted and never evicted (critical-path read of PR 465, shard 5).
//! - The store is not durable (ONE.30, ONE.70): an engine restart replaces it, and every value and handle ends with it.
//!
//! The store computes nothing. A host computes a value and puts it in ([`ValueStore::insert`]); on a later lookup it
//! gets a hit, or the recipe of an evicted value to recompute, or a miss. A hit, a miss and a recomputation give the
//! same value, and the host charges each the same declared tariff and the value's logical size for each live handle
//! (DET.16, DET.23, DET.24): nothing here is visible to a run. The counts ([`ValueStore::counts`]) are for tests.
//!
//! Every name here is a draft until the IR freeze.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use c600_jumble::levels::{self, Base};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::Value;
use c600_kernel::{IdentityBlock, ProtectionMode, Snapshot};

use crate::receipt::code;
use crate::store::identity_json;

/// KN1.7's levels, as the jumbling engine names them: the level of a level value's handle.
pub use c600_jumble::levels::Level;

/// A state the store holds: a 600-cell-Full label state, or a jumbling snapshot or derived value.
#[derive(Clone, Debug)]
pub enum Stored {
    /// A Full label state with the claim of its verified Full lineage (draft, Astra IR-05).
    Full {
        state: Snapshot,
        witnessed: bool,
    },
    JumblingSnapshot(levels::Snapshot),
    Jumbling(levels::Derived),
}

impl Stored {
    /// The jumbling base of a derivation from this state; `None` for a 600-cell-Full state.
    pub fn base(&self) -> Option<Base<'_>> {
        match self {
            Stored::Full { .. } => None,
            Stored::JumblingSnapshot(snapshot) => Some(Base::Snapshot(snapshot)),
            Stored::Jumbling(derived) => Some(Base::Derived(derived)),
        }
    }
}

/// The base of a derivation as its key names it (ONE.21): a revision (`RevisionRef`'s session, head event and digest;
/// a different epoch does not change it, ONE.17), a standalone root's identity digest, or a value's key digest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BaseKey {
    Revision {
        session: String,
        head: String,
        digest: String,
    },
    Digest(String),
    /// The base value's full store key, by [`ValueKey::identity_digest`] (draft, Astra IR-01).
    Value(String),
}

impl BaseKey {
    /// SHA-256 of this root's canonical key (draft, Astra IR-13).
    pub fn identity_digest(&self) -> String {
        c600_digest::sha256_hex(self.identity_record().canonical().as_bytes())
    }

    /// The tagged fields of the canonical base key (draft).
    fn identity_record(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        Value::Array(match self {
            BaseKey::Revision { session, head, digest } => {
                vec![text("revision"), text(session), text(head), text(digest)]
            }
            BaseKey::Digest(digest) => vec![text("root"), text(digest)],
            BaseKey::Value(digest) => vec![text("value"), text(digest)],
        })
    }
}

/// The key of a stored value (ONE.21; draft).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ValueKey {
    /// A derived value: its base, the `Digest<literal word>` of its word and its protection ([`protection_key`]).
    Derived { base: BaseKey, word: String, protection: String },
    /// An imported value (KN2.14): the digests of its identity block, raw table and stated claim (draft).
    Imported { identity: String, table: String, claim: String },
}

impl ValueKey {
    /// SHA-256 of this value's canonical key, including the base's identity and lineage (draft, Astra IR-01).
    pub fn identity_digest(&self) -> String {
        let text = |s: &str| Value::String(s.to_owned());
        let record = Value::Array(match self {
            ValueKey::Derived { base, word, protection } => {
                vec![text("derived"), base.identity_record(), text(word), text(protection)]
            }
            ValueKey::Imported { identity, table, claim } => {
                vec![text("imported"), text(identity), text(table), text(claim)]
            }
        });
        c600_digest::sha256_hex(record.canonical().as_bytes())
    }
}

/// The literal letters of a stored derivation: 600-cell-Full's signed generators, or the jumbling puzzle's menu letters
/// `[cap, item]` under the base's menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Letters {
    Full(Arc<[i32]>),
    Jumbling(Arc<[[u32; 2]]>),
}

impl Letters {
    /// The word's exact length.
    pub fn len(&self) -> usize {
        match self {
            Letters::Full(letters) => letters.len(),
            Letters::Jumbling(letters) => letters.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Where a stored derivation's base comes from: a root by its key, or another stored value by its key with the
/// stored derivation that recomputes it, so the chain leads back to a root without a handle or another entry (ONE.21).
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Root(BaseKey),
    Value { key: ValueKey, recipe: Arc<Recipe> },
}

/// The identity block and menu retained by an import recipe (draft, Astra IR-06).
#[derive(Clone)]
pub struct ImportPin {
    pub identity: IdentityBlock,
    pub menu: Option<Arc<Menu>>,
}

impl ImportPin {
    /// Captures an import's original model and menu, including free mode (draft).
    pub fn new(ctx: &Context, menu: Option<Arc<Menu>>) -> Self {
        let identity = ctx.identity(menu.as_deref());
        Self { identity, menu }
    }

    /// The identity block's canonical digest (draft).
    pub fn digest(&self) -> String {
        let record = identity_json(&self.identity);
        c600_digest::sha256_hex(record.canonical().as_bytes())
    }
}

impl std::fmt::Debug for ImportPin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ImportPin").field(&self.identity).finish()
    }
}

impl PartialEq for ImportPin {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity
    }
}

/// A stored derivation (ONE.21, ONE.30; draft): what recomputes a value without a handle.
#[derive(Clone, Debug, PartialEq)]
pub enum Recipe {
    /// KN2.11's derivation: the base, the literal letters, and the protection policy and protected set in force (the
    /// orbits for 600-cell-Full, the pieces for the jumbling puzzle).
    Derive { base: Source, letters: Letters, policy: ProtectionMode, protect: Vec<usize> },
    /// KN2.14's import with its recorded identity and menu, raw table and stated claim (draft).
    Import { pin: ImportPin, table: Arc<Value>, kind: String, evidence: Arc<Value> },
}

/// The protection part of a derivation's key (draft): the policy's name and the SHA-256 of the protected set's ids
/// written in increasing order, each followed by a line feed.
pub fn protection_key(policy: ProtectionMode, protect: &[usize]) -> String {
    let mut ids = protect.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let text: String = ids.iter().map(|id| format!("{id}\n")).collect();
    let policy = match policy {
        ProtectionMode::Net => "net",
        ProtectionMode::Strict => "strict",
    };
    format!("{policy}:{}", c600_digest::sha256_hex(text.as_bytes()))
}

/// What a handle names (draft).
#[derive(Clone, Debug, PartialEq)]
pub enum Named {
    /// A snapshot a run read.
    Root(BaseKey),
    /// A derived or imported value.
    Value(ValueKey),
    /// A state's value at a level (KN1.9): the state's handle target, the level and the logical size the host
    /// declared. It is recomputed from the state when it is read.
    Level { of: Box<Named>, level: Level, size: u128 },
    /// An evidence envelope a row answered with (KN0.5): its JSON.
    Evidence(Arc<Value>),
    /// Raw pose data a host gave a run (KN2.14): its JSON record.
    PoseTable(Arc<Value>),
}

/// A stored value or the recipe that recomputes it.
#[derive(Clone, Debug)]
pub enum Lookup {
    Hit(Arc<Stored>),
    Evicted(Recipe),
    Miss,
}

/// How often the store answered (for tests: none of it reaches a run).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub hits: u64,
    pub misses: u64,
    pub recomputed: u64,
    pub evicted: u64,
}

/// One entry: its recipe, its value while held, and its value's digest, which eviction keeps.
#[derive(Clone, Debug)]
struct Entry {
    recipe: Recipe,
    value: Option<Arc<Stored>>,
    digest: String,
    /// When the value was last kept or found: the stamp of its newest place in the store's use queue.
    used: u64,
}

/// The most values one store holds at once (draft): one more evicts the least recently used (KN2.15).
pub const HELD_VALUES: usize = 64;

/// The value store of one engine epoch (draft; see the module).
#[derive(Debug)]
pub struct ValueStore {
    ordinal: u64,
    roots: BTreeMap<BaseKey, Arc<Stored>>,
    entries: BTreeMap<ValueKey, Entry>,
    handles: Vec<Named>,
    counts: Counts,
    /// The held values in order of use, oldest first, as (stamp, key); a pair whose stamp is no longer its entry's is
    /// stale and skipped.
    uses: VecDeque<(u64, ValueKey)>,
    stamp: u64,
    held: usize,
}

/// The engine epoch's tag in a 64-bit handle ID (draft, Astra IR-11). The layer never reuses a tag in a session.
pub(crate) fn epoch_tag(epoch: u64) -> u32 {
    epoch as u32
}

impl Default for ValueStore {
    fn default() -> ValueStore {
        ValueStore::new(1)
    }
}

impl ValueStore {
    /// An empty store for the engine epoch `ordinal` (1 for a layer's first epoch).
    pub fn new(ordinal: u64) -> ValueStore {
        ValueStore {
            ordinal,
            roots: BTreeMap::new(),
            entries: BTreeMap::new(),
            handles: Vec::new(),
            counts: Counts::default(),
            uses: VecDeque::new(),
            stamp: 0,
            held: 0,
        }
    }

    /// The store's full engine epoch.
    pub fn ordinal(&self) -> u64 {
        self.ordinal
    }

    /// A new handle of `named`: its id names this epoch and the handle. `KN7:resource_limit.host_exhausted` after
    /// 2^32 handles in one epoch.
    pub fn handle(&mut self, named: Named) -> Result<u64, &'static str> {
        let index = u32::try_from(self.handles.len()).map_err(|_| HOST_EXHAUSTED)?;
        self.handles.push(named);
        Ok(u64::from(epoch_tag(self.ordinal)) << 32 | u64::from(index))
    }

    /// What handle `id` names. A different epoch is `KN2:stale.epoch_changed`; an unissued index in the current
    /// epoch is `KN5:input.argument_form`.
    pub fn named(&self, id: u64) -> Result<&Named, &'static str> {
        if (id >> 32) as u32 != epoch_tag(self.ordinal) {
            return Err(code::EPOCH_CHANGED);
        }
        self.handles.get(id as u32 as usize).ok_or(code::ARGUMENT_FORM)
    }

    /// The root snapshot `key`, if a run read it in this epoch.
    pub fn root(&self, key: &BaseKey) -> Option<Arc<Stored>> {
        self.roots.get(key).cloned()
    }

    /// Keeps the root snapshot `key`; a root already kept stays as it is.
    pub fn insert_root(&mut self, key: BaseKey, value: Arc<Stored>) -> Arc<Stored> {
        self.roots.entry(key).or_insert(value).clone()
    }

    /// The value of `key`: a hit, the recipe of an evicted value, or a miss.
    pub fn lookup(&mut self, key: &ValueKey) -> Lookup {
        self.stamp += 1;
        match self.entries.get_mut(key) {
            Some(Entry { value: Some(value), used, .. }) => {
                self.counts.hits += 1;
                *used = self.stamp;
                let value = value.clone();
                self.uses.push_back((self.stamp, key.clone()));
                self.trim();
                Lookup::Hit(value)
            }
            Some(entry) => Lookup::Evicted(entry.recipe.clone()),
            None => Lookup::Miss,
        }
    }

    /// The recipe of `key`, if the store has its entry.
    pub fn recipe(&self, key: &ValueKey) -> Option<&Recipe> {
        self.entries.get(key).map(|entry| &entry.recipe)
    }

    /// The digest of `key`'s value, if the store has its entry: kept after an eviction.
    pub fn digest(&self, key: &ValueKey) -> Option<&str> {
        self.entries.get(key).map(|entry| entry.digest.as_str())
    }

    /// Keeps `value`, whose digest is `digest`, under `key` with its recipe: a miss, or the recomputation of an evicted
    /// value. A recomputation must reach the digest the entry kept; `KN5:consistency.state_hash_mismatch` otherwise,
    /// and the entry stays evicted.
    pub fn insert(
        &mut self,
        key: ValueKey,
        recipe: Recipe,
        value: Arc<Stored>,
        digest: String,
    ) -> Result<Arc<Stored>, &'static str> {
        self.stamp += 1;
        let used = self.stamp;
        let kept = match self.entries.get_mut(&key) {
            Some(entry) if entry.value.is_some() => {
                entry.used = used;
                entry.value.clone().expect("a held value")
            }
            Some(entry) => {
                if entry.digest != digest || entry.recipe != recipe {
                    return Err(code::STATE_HASH_MISMATCH);
                }
                self.counts.recomputed += 1;
                self.held += 1;
                entry.value = Some(value.clone());
                entry.used = used;
                value
            }
            None => {
                self.counts.misses += 1;
                self.held += 1;
                self.entries.insert(key.clone(), Entry { recipe, value: Some(value.clone()), digest, used });
                value
            }
        };
        self.uses.push_back((used, key));
        self.trim();
        Ok(kept)
    }

    /// Evicts the least recently used held values until at most [`HELD_VALUES`] are held, and drops stale places
    /// from the use queue whenever it grows past twice that length.
    fn trim(&mut self) {
        while self.held > HELD_VALUES {
            let Some((stamp, key)) = self.uses.pop_front() else { break };
            if let Some(entry) = self.entries.get_mut(&key) {
                if entry.used == stamp && entry.value.take().is_some() {
                    self.held -= 1;
                    self.counts.evicted += 1;
                }
            }
        }
        if self.uses.len() > 2 * HELD_VALUES {
            let entries = &self.entries;
            self.uses.retain(|(stamp, key)| entries.get(key).is_some_and(|e| e.used == *stamp && e.value.is_some()));
        }
    }

    /// Evicts the value of `key`, or every value with `None`; the entries, their recipes and digests stay. Roots are
    /// not values and stay. The number of values evicted.
    pub fn evict(&mut self, key: Option<&ValueKey>) -> usize {
        let mut evicted = 0;
        for (k, entry) in self.entries.iter_mut() {
            let named = match key {
                Some(key) => key == k,
                None => true,
            };
            if named && entry.value.take().is_some() {
                evicted += 1;
            }
        }
        self.counts.evicted += evicted as u64;
        self.held -= evicted;
        evicted
    }

    /// The keys of the store's entries, in key order.
    pub fn keys(&self) -> impl Iterator<Item = &ValueKey> {
        self.entries.keys()
    }

    /// Whether the store holds `key`'s value now.
    pub fn holds(&self, key: &ValueKey) -> bool {
        self.entries.get(key).is_some_and(|entry| entry.value.is_some())
    }

    /// The number of values the store holds now (at most [`HELD_VALUES`]).
    pub fn held(&self) -> usize {
        self.held
    }

    /// The number of entries, held or evicted.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the store has no entry, no root and no handle: a new epoch's store.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.roots.is_empty() && self.handles.is_empty()
    }

    pub fn counts(&self) -> Counts {
        self.counts
    }
}

/// The interpreter's code for an answer that physical limits end (`KN7:resource_limit.host_exhausted`).
const HOST_EXHAUSTED: &str = "KN7:resource_limit.host_exhausted";

#[cfg(test)]
mod tests {
    use super::*;

    fn key(word: &str) -> ValueKey {
        ValueKey::Derived { base: BaseKey::Digest("b".into()), word: word.into(), protection: "net:x".into() }
    }

    fn recipe() -> Recipe {
        Recipe::Derive {
            base: Source::Root(BaseKey::Digest("b".into())),
            letters: Letters::Full(Arc::from(&[1, -2][..])),
            policy: ProtectionMode::Net,
            protect: Vec::new(),
        }
    }

    fn value() -> Arc<Stored> {
        let snapshot = levels::Snapshot::solved(&test_context(), None);
        Arc::new(Stored::JumblingSnapshot(snapshot))
    }

    fn test_context() -> c600_jumble::Context {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        c600_jumble::Context::load(&assets).expect("the jumbling model loads")
    }

    /// Astra IR-11 (draft): handle validity follows the engine epoch, including epochs out of numerical order.
    #[test]
    fn handles_name_their_epoch_and_end_with_it() {
        let mut store = ValueStore::new((1 << 40) | 7);
        let id = store.handle(Named::Value(key("w"))).unwrap();
        assert_eq!(store.named(id), Ok(&Named::Value(key("w"))));
        let next = ValueStore::new(2);
        assert_eq!(next.ordinal(), 2);
        assert!(next.is_empty());
        assert_eq!(next.named(id), Err(code::EPOCH_CHANGED));
        assert_eq!(store.named(id + 1), Err(code::ARGUMENT_FORM), "never issued");
    }

    #[test]
    fn eviction_keeps_the_recipe_and_the_digest() {
        let mut store = ValueStore::new(1);
        assert!(matches!(store.lookup(&key("w")), Lookup::Miss));
        store.insert(key("w"), recipe(), value(), "d".into()).unwrap();
        assert!(matches!(store.lookup(&key("w")), Lookup::Hit(_)));
        assert_eq!(store.evict(None), 1);
        assert!(!store.holds(&key("w")));
        assert!(matches!(store.lookup(&key("w")), Lookup::Evicted(r) if r == recipe()));
        assert_eq!(store.digest(&key("w")), Some("d"));
        assert_eq!(store.insert(key("w"), recipe(), value(), "e".into()).err(), Some(code::STATE_HASH_MISMATCH));
        store.insert(key("w"), recipe(), value(), "d".into()).unwrap();
        assert!(store.holds(&key("w")));
        assert_eq!(store.counts(), Counts { hits: 1, misses: 1, recomputed: 1, evicted: 1 });
        assert_eq!(store.evict(Some(&key("other"))), 0);
    }

    /// Critical-path read of PR 465, shard 5 (draft): the store holds at most `HELD_VALUES` values and evicts the least
    /// recently used one, keeping its recipe and digest; a hit counts as a use.
    #[test]
    fn the_store_evicts_the_least_recently_used_value_past_its_cap() {
        let mut store = ValueStore::new(1);
        let shared = value();
        let name = |i: usize| key(&format!("w{i}"));
        for i in 0..HELD_VALUES {
            store.insert(name(i), recipe(), shared.clone(), format!("d{i}")).unwrap();
        }
        assert_eq!(store.held(), HELD_VALUES);
        assert!(matches!(store.lookup(&name(0)), Lookup::Hit(_)), "w0 is now the most recently used");
        store.insert(name(HELD_VALUES), recipe(), shared.clone(), format!("d{HELD_VALUES}")).unwrap();
        assert_eq!(store.held(), HELD_VALUES);
        assert!(store.holds(&name(0)));
        assert!(!store.holds(&name(1)), "w1 was the least recently used");
        assert!(matches!(store.lookup(&name(1)), Lookup::Evicted(r) if r == recipe()));
        assert_eq!(store.digest(&name(1)), Some("d1"));
        store.insert(name(1), recipe(), shared.clone(), "d1".into()).unwrap();
        assert_eq!(store.held(), HELD_VALUES);
        assert!(!store.holds(&name(2)));
        for round in 0..10 * HELD_VALUES {
            let i = round % (2 * HELD_VALUES);
            if !matches!(store.lookup(&name(i)), Lookup::Hit(_)) {
                store.insert(name(i), recipe(), shared.clone(), format!("d{i}")).unwrap();
            }
            assert!(store.held() <= HELD_VALUES);
            assert!(store.uses.len() <= 2 * HELD_VALUES + 1);
        }
        assert_eq!(store.evict(None), HELD_VALUES);
        assert_eq!(store.held(), 0);
    }
}
