//! The sockets of a macro (ADR-D01.69, revision 7; owner, 31 December 2026): the places where the solver joins it to
//! others. `macro.socket.set {macro, sockets}` keeps them.
//!
//! - They are in a record of their own, `macro-socket/<name>` for the macro `macro/<name>`, as a macro's note is
//!   ([`super::macro_notes`]). The macro's record keeps its word, its version and its digest, and what holds the macro is
//!   not stale after a new socket. The sockets stay with the name when the macro gets a new version.
//! - The payload is `{"sockets": [socket, ...]}` in the solver's order, which is that of the parameters below the tile. A
//!   socket is `{"slot": s}` for one of the solver's roles, each at most once ([`ROLES`]), or `{"slot": "value", "name":
//!   n, "type": t}` for a typed value: a name of its own, in the form of the script language's names, and one of the types
//!   that a solver can type in ([`TYPES`]). There are at most [`SOCKETS`]. An empty list takes them away.
//! - It says where something is plugged in and never what: it holds no value, no word, no digest and no result of a check. So
//!   nothing here can pass for an earlier check of what the solver plugs in.
//! - Only the row writes the record, from the solver, for a macro that stands at the version it names. It is one step of
//!   the desk's history. The provenance text binds the row, the record and the payload.
//! - Before this row the name was free. A replay keeps a record that another row wrote there, and without the row's own
//!   text it is no list of sockets ([`read`]).

use super::*;

/// H-08's row that keeps a macro's sockets.
pub const SET: &str = "macro.socket.set";
/// The prefix of the records that keep the sockets of macros.
pub const PREFIX: &str = "macro-socket/";
/// The rows that write under it, and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 1] = [SET];

/// The slots for the solver's roles. A role that is set stands in its socket by default.
pub const ROLES: [&str; 4] = ["target", "buffer_a", "buffer_b", "target_frame"];
/// The slot for a typed value.
const VALUE: &str = "value";
/// The types of a value, as the script language names them.
pub const TYPES: [&str; 6] = ["Bool", "Int", "Nat", "Rat", "Text", "Word"];
/// The most sockets of one macro.
pub const SOCKETS: usize = 16;
/// The most characters of a value's name.
pub const NAME_LENGTH: usize = 64;

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// One place where the solver joins a macro to others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Socket {
    /// One of [`ROLES`].
    Role(&'static str),
    /// A value with its name and its type, which is one of [`TYPES`].
    Value { name: String, ty: &'static str },
}

impl Socket {
    pub fn to_json(&self) -> Value {
        let text = |s: &str| Value::String(s.to_owned());
        match self {
            Socket::Role(slot) => json::object([("slot", text(slot))]),
            Socket::Value { name, ty } => {
                json::object([("name", text(name)), ("slot", text(VALUE)), ("type", text(ty))])
            }
        }
    }

    fn from_json(value: &Value) -> Option<Socket> {
        let text = |key: &str| value.get(key)?.as_str();
        let one_of = |words: &[&'static str], word: &str| words.iter().find(|known| **known == word).copied();
        let read = match text("slot")? {
            VALUE => Socket::Value { name: text("name")?.to_owned(), ty: one_of(&TYPES, text("type")?)? },
            slot => Socket::Role(one_of(&ROLES, slot)?),
        };
        (read.to_json() == *value && read.named_well()).then_some(read)
    }

    /// The name of the parameter that it is.
    pub fn name(&self) -> &str {
        match self {
            Socket::Role(slot) => slot,
            Socket::Value { name, .. } => name,
        }
    }

    /// Whether its name has the form of a parameter's, a letter and then letters, digits and `_`, and no value has the name
    /// of a role.
    fn named_well(&self) -> bool {
        let name = self.name();
        name.len() <= NAME_LENGTH
            && (matches!(self, Socket::Role(_)) || !ROLES.contains(&name))
            && name.starts_with(|first: char| first.is_ascii_alphabetic())
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    }
}

/// Reads H-08's `SocketList` strictly: at most [`SOCKETS`] sockets, no two of one name.
pub fn list(value: &Value) -> Option<Vec<Socket>> {
    let items = value.as_array().filter(|items| items.len() <= SOCKETS)?;
    let sockets: Vec<Socket> = items.iter().map(Socket::from_json).collect::<Option<_>>()?;
    let names: BTreeSet<&str> = sockets.iter().map(Socket::name).collect();
    (names.len() == sockets.len()).then_some(sockets)
}

/// The value of the record `name` that holds `sockets`.
fn value(name: &str, sockets: &[Socket]) -> RecordValue {
    let payload = json::object([("sockets", Value::Array(sockets.iter().map(Socket::to_json).collect()))]);
    let provenance = format!("{SET}/{name}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

/// The sockets that the row wrote as `held` of the record `name`, and `None` for anything else.
pub(super) fn read(name: &str, held: &RecordValue) -> Option<Vec<Socket>> {
    let sockets = held.payload.get("sockets").and_then(list).filter(|_| name.starts_with(PREFIX))?;
    (value(name, &sockets) == *held).then_some(sockets)
}

impl<S: Store> CommandLayer<S> {
    /// The sockets of the macro in the record `macro_name`, in the solver's order; none without a list.
    pub fn macro_sockets(&self, macro_name: &str) -> Vec<Socket> {
        let name = macro_name.strip_prefix(MACRO_PREFIX).map(|name| format!("{PREFIX}{name}"));
        name.and_then(|name| read(&name, self.record(&name)?)).unwrap_or_default()
    }

    /// Whether a row of this file can be pressed now: always, since a socket is no turn.
    pub(super) fn socket_gate(&self, _row: &str) -> Result<(), Error> {
        Ok(())
    }

    /// The record that the row writes for `args`.
    pub(super) fn socketed(&self, args: &Value) -> Result<(String, RecordValue), Error> {
        let missing = Value::Null;
        let sockets = args.get("sockets").and_then(list).ok_or_else(|| {
            let detail = format!(
                "a macro has at most {SOCKETS} sockets: `{}`, each once, and values with a name of their own and one of \
                 the types {}",
                ROLES.join("`, `"),
                TYPES.join(", ")
            );
            Error::new(code::ARGUMENT_FORM, detail)
        })?;
        let pin = self.macro_pin(args.get("macro").unwrap_or(&missing))?;
        let name = format!("{PREFIX}{}", &pin.record[MACRO_PREFIX.len()..]);
        let value = value(&name, &sockets);
        Ok((name, value))
    }

    /// `macro.socket.set {macro, sockets}`: one record write, which one step of the desk's history takes back.
    pub(super) fn write_sockets(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let (name, value) = self.socketed(&invocation.args)?;
        let adoption = self.plan_record(Meta::of(caller, invocation, request), name, value);
        self.transact(adoption)
    }

    /// Whether the stored write of `value` to `name`, by the row or in its form, is one that the row makes.
    pub(super) fn replay_sockets(&self, stored: &Transaction, name: &str, value: &RecordValue) -> Result<(), String> {
        let of = name.strip_prefix(PREFIX).and_then(|name| self.record(&crate::macros::macro_record(name)));
        let ours = matches!(stored.caller, Caller::Shell) && stored.row == SET && !stored.confirm;
        match ours && of.is_some() && read(name, value).is_some() {
            true => Ok(()),
            false => Err(format!("a write of `{name}` by `{}` that no list of sockets makes", stored.row)),
        }
    }
}
