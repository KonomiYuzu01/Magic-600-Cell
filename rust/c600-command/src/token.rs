//! User-action tokens (KN5.14 to KN5.16; LI.6).
//!
//! The shell mints a token for one press from a per-launch secret; the engine checks its authenticator against the
//! same secret. The runtime never receives a token or the secret (KN5.15): nothing in this crate hands either to a
//! [`crate::Caller::Runtime`]. A token binds the session, the epoch, the invocation, the row, the absolute arguments
//! and the whole identity block (model, menu identity, menu-order digest, contract revision; L9). A word commit's
//! token also binds the presented preview's ID, its literal digest, its dependencies and the stamp of the frame that
//! presented it (ONE.41); every other token binds the state and protection revisions, and an undo or redo token also
//! binds the action hint (LI.6).

use std::collections::hash_map::RandomState;
use std::collections::BTreeSet;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use c600_digest::sha256;
use c600_kernel::json::{self, Value};

use crate::frame::FrameStamp;
use crate::receipt::{digest, ActionHint, PreviewDeps};

/// The per-launch secret. Its bytes never leave this module; `Debug` does not show them.
#[derive(Clone)]
pub struct Secret([u8; 32]);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

static LAUNCHES: AtomicU64 = AtomicU64::new(0);

/// Headless launches and epoch tags. Product secrets use the platform's OS source.
fn fresh() -> [u8; 32] {
    let mut seed = Vec::with_capacity(64);
    for _ in 0..4 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(LAUNCHES.fetch_add(1, Ordering::Relaxed));
        seed.extend_from_slice(&hasher.finish().to_le_bytes());
    }
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    sha256(&seed)
}

/// 32 random bits: the seed of a scramble whose seed the solver does not say.
pub(crate) fn random_bits() -> u32 {
    let bytes = fresh();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// A fresh engine epoch for an open or a restart: 63 random bits, at least 2 and none of `taken`, whatever secret the
/// launch holds (L10). Epoch 1 is a new session's first.
pub fn fresh_epoch(taken: &BTreeSet<u64>) -> u64 {
    use crate::values::epoch_tag;

    // Astra IR-11 (draft): the handle ID has room for a 32-bit epoch tag. Keep it unique across reopens too.
    let tags: BTreeSet<_> = taken.iter().copied().map(epoch_tag).collect();
    loop {
        let bytes = fresh();
        let mut word = [0u8; 8];
        word.copy_from_slice(&bytes[..8]);
        let epoch = u64::from_le_bytes(word) >> 1;
        if epoch >= 2 && !tags.contains(&epoch_tag(epoch)) {
            return epoch;
        }
    }
}

impl Secret {
    /// The trusted host supplies the operating system's random source. Never fall back on failure.
    pub fn from_os(source: impl FnOnce() -> std::io::Result<[u8; 32]>) -> std::io::Result<Secret> {
        source().map(Secret)
    }

    /// A fresh secret for this launch ([`fresh`]'s draft source).
    pub fn launch() -> Secret {
        Secret(fresh())
    }

    /// A fixed secret, for tests.
    pub fn fixed(bytes: [u8; 32]) -> Secret {
        Secret(bytes)
    }

    /// HMAC-SHA-256 under this secret.
    pub(crate) fn mac(&self, message: &[u8]) -> [u8; 32] {
        let mut inner = Vec::with_capacity(64 + message.len());
        let mut outer = Vec::with_capacity(64 + 32);
        let mut key = [0u8; 64];
        key[..32].copy_from_slice(&self.0);
        inner.extend(key.iter().map(|b| b ^ 0x36));
        inner.extend_from_slice(message);
        outer.extend(key.iter().map(|b| b ^ 0x5c));
        outer.extend_from_slice(&sha256(&inner));
        sha256(&outer)
    }
}

/// The preview a word commit's token names, and the frame that presented it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewBinding {
    pub id: u64,
    /// `Digest<literal word>` of the preview.
    pub literal: String,
    pub deps: PreviewDeps,
    /// The stamp of the newest reported frame that presented the preview (ONE.41).
    pub frame: FrameStamp,
}

/// What a token binds (LI.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenBinding {
    /// Unique per launch; a used nonce is `KN5:stale.token_used`.
    pub nonce: u64,
    pub session: String,
    pub epoch: u64,
    /// The invocation's command ID.
    pub command: String,
    pub row: String,
    /// The digest of the absolute arguments.
    pub args: String,
    /// The digest of the identity block's canonical JSON ([`crate::CommandLayer::identity_binding`]).
    pub identity: String,
    pub preview: Option<PreviewBinding>,
    /// The state and protection revisions of a token row without a preview.
    pub revision: Option<(u64, u64)>,
    pub hint: Option<ActionHint>,
}

impl TokenBinding {
    /// The binding's canonical JSON. It enters the request digest; the authenticator does not (LI.5).
    pub fn to_json(&self) -> Value {
        let nat = |n: u64| Value::Int(n as i64);
        json::object([
            ("nonce", nat(self.nonce)),
            ("session", Value::String(self.session.clone())),
            ("epoch", nat(self.epoch)),
            ("command", Value::String(self.command.clone())),
            ("row", Value::String(self.row.clone())),
            ("args", Value::String(self.args.clone())),
            ("identity", Value::String(self.identity.clone())),
            (
                "preview",
                self.preview.as_ref().map_or(Value::Null, |p| {
                    json::object([
                        ("id", nat(p.id)),
                        ("literal", Value::String(p.literal.clone())),
                        ("deps", p.deps.to_json()),
                        ("frame", p.frame.to_json()),
                    ])
                }),
            ),
            (
                "revision",
                self.revision.map_or(Value::Null, |(state, protection)| {
                    json::object([("state", nat(state)), ("protection", nat(protection))])
                }),
            ),
            ("hint", self.hint.as_ref().map_or(Value::Null, ActionHint::to_json)),
        ])
    }
}

/// A minted token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub binding: TokenBinding,
    mac: [u8; 32],
}

impl Token {
    pub fn mint(secret: &Secret, binding: TokenBinding) -> Token {
        let mac = secret.mac(binding.to_json().canonical().as_bytes());
        Token { binding, mac }
    }

    /// Whether the authenticator matches the binding under `secret`, compared in constant time.
    pub fn verify(&self, secret: &Secret) -> bool {
        let expected = secret.mac(self.binding.to_json().canonical().as_bytes());
        expected.iter().zip(&self.mac).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
    }

    /// The authenticator in hex. Only an envelope's full digest covers it, which keys the refusals issued before
    /// authentication (ruling 4); the request digest does not (LI.5).
    pub(crate) fn authenticator(&self) -> String {
        self.mac.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// The digest of absolute arguments, as a token binds them.
pub fn args_digest(args: &Value) -> String {
    digest(args)
}
