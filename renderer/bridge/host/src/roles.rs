//! What the window reads of the solver's working orbit, the Target, the buffers and the locks (K2, draft). The rows and
//! what they mean are the layer's (`c600-command/src/layer/roles.rs`), and the window keeps no copy of its own.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "solve.roles"}` | `{"orbit", "target": {...} or null, "buffers": {"a", "b"}, "next": {...} or null, "certified", "locked", "policy", "revision"}` |
//! | `{"read": "solve.unfinished", "orbit", "after", "limit", "at"}` | `{"positions": [{"position", "occupant", "issue"}], "left", "next"}` |
//!
//! - A position's number is that of the piece whose home it is. A place, an occupant or a count that is not known is null,
//!   never a number: with Jumble on, what stands at a position is not known.
//! - `target` is `{"position", "occupant", "wanted", "wanted_at", "current", "frame"}`: `wanted` is the piece that belongs there by
//!   the solver's word, `wanted_at` is where it stands, and `current` says whether it was named at the present head. A
//!   buffer is `{"position", "occupant"}`. Each is null until the solver names it in this solve; the program fills in none.
//! - `frame` is how the piece has to be turned there by the solver's word, `{"frame": "home" | "captured", "state", "stands"}`,
//!   null until the solver set one for this Target ([`c600_command::layer::frame`]). `state` is the number of the turn at
//!   which it was set, and `stands` whether the piece stands there in this way now, null while that is not known.
//! - `next` is the piece that the solver kept for afterwards, `{"piece", "destination", "orbit", "at", "version"}`: where it
//!   stands is `at`, and `version` is that of `solving/next`, as `target.next.clear` and `.activate` take it. No program
//!   fills it ([`c600_command::layer::next`]).
//! - `certified` are the two buffers and the third position of the working orbit's certified star, a fact beside the
//!   solver's own choice. `locked` are the orbits that are locked by themselves, which `protection.orbit.unlock` takes;
//!   what the layers hold is in `solve.locks`. `policy` is `net` or `strict`.
//! - `positions` are up to `limit` (1 to [`LEFT_LIMIT`]) unfinished positions of the orbit in the order of their numbers,
//!   which says nothing else. `issue` is `moved` or `turned`. `left` counts all of them, so an empty page never says by
//!   itself that an orbit is finished. `next` is the last position of the page when more follow, for `after`, and the
//!   pages go on as those of `solve.completion` do ([`crate::readings`]).

use c600_command::layer::roles::Place;
use c600_command::{code, CommandLayer, Error, Store};
use c600_jumble::completion::PieceIssue;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectionMode;

use crate::readings::LEFT_LIMIT;

fn known(number: Option<i64>) -> Value {
    number.map_or(Value::Null, Value::Int)
}

fn place(place: &Place) -> [(&'static str, Value); 2] {
    [("position", Value::Int(place.position)), ("occupant", known(place.occupant))]
}

pub(crate) fn roles<S: Store>(layer: &CommandLayer<S>) -> Result<Value, Error> {
    let roles = layer.roles()?;
    let frame = layer.target_frame()?.map_or(Value::Null, |set| {
        json::object([
            ("frame", Value::String(set.frame.name().to_owned())),
            ("state", Value::Int(set.state)),
            ("stands", set.stands.map_or(Value::Null, Value::Bool)),
        ])
    });
    let target = roles.target.map(|target| {
        let [position, occupant] = place(&target.place);
        let (wanted, wanted_at) = (("wanted", Value::Int(target.wanted)), ("wanted_at", known(target.wanted_at)));
        json::object([
            position,
            occupant,
            wanted,
            wanted_at,
            ("current", Value::Bool(target.current)),
            ("frame", frame),
        ])
    });
    let [a, b] = roles.buffers.map(|buffer| buffer.map_or(Value::Null, |buffer| json::object(place(&buffer))));
    let certified = roles.certified.map_or(Value::Null, |at| Value::Array(at.map(Value::Int).to_vec()));
    let locked = layer.locked_orbits().iter().map(|&orbit| Value::Int(orbit as i64)).collect();
    let policy = match layer.policy() {
        ProtectionMode::Strict => "strict",
        ProtectionMode::Net => "net",
    };
    Ok(json::object([
        ("orbit", known(roles.orbit)),
        ("target", target.unwrap_or(Value::Null)),
        ("buffers", json::object([("a", a), ("b", b)])),
        ("next", layer.next_piece()?.unwrap_or(Value::Null)),
        ("certified", certified),
        ("locked", Value::Array(locked)),
        ("policy", Value::String(policy.to_owned())),
        ("revision", layer.revision().to_json()),
    ]))
}

pub(crate) fn unfinished<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let detail = "the unfinished positions take an orbit, a limit, a position to go on after and a reading";
    let form = || Error::new(code::ARGUMENT_FORM, detail);
    let fields = asked.as_object().filter(|fields| fields.len() == 4).ok_or_else(form)?;
    let whole = |name: &str| fields.get(name).and_then(Value::as_i64).filter(|&number| number >= 0);
    let limit = whole("limit").and_then(|limit| usize::try_from(limit).ok());
    let limit = limit.filter(|limit| (1..=LEFT_LIMIT).contains(limit)).ok_or_else(form)?;
    let after = match (fields.get("after").ok_or_else(form)?, fields.get("at").ok_or_else(form)?) {
        (Value::Null, Value::Null) => None,
        (_, at) => {
            let after = whole("after").ok_or_else(form)?;
            layer.check_reading(at)?;
            Some(after)
        }
    };
    let page = layer.unfinished(whole("orbit").ok_or_else(form)?, after, limit)?;
    let next = page.positions.last().filter(|_| page.more).map(|last| last.position);
    let positions = page.positions.iter().map(|at| {
        let issue = match at.issue {
            PieceIssue::TurnedInPlace => "turned",
            PieceIssue::Moved => "moved",
            PieceIssue::OffLattice => "off_lattice",
        };
        let issue = ("issue", Value::String(issue.to_owned()));
        json::object([("position", Value::Int(at.position)), ("occupant", known(at.occupant)), issue])
    });
    Ok(json::object([
        ("positions", Value::Array(positions.collect())),
        ("left", known(page.left.map(|left| left as i64))),
        ("next", known(next)),
    ]))
}
