//! The layers of locks (ADR-D01.65): the reading `solve.locks`, which [`CommandLayer::solve_locks`] answers.
//!
//! Without more it is `{"policy", "layers", "omitted"}`: every layer in the order of its number, and then every orbit that
//! is locked by itself in the order of the rail. A layer is `{"layer": {"record", "version"} | null, "orbit", "name", "on",
//! "places", "pieces", "orbits", "groups": [{"name", "kind", "members", "missing"}], "slots", "unjudged"}`. `places`,
//! `pieces` and `slots` are counts. `unjudged` says why nobody can say now what the layer holds: while it is closed, every
//! change of the puzzle is refused with these words. An orbit that is locked by itself has no `layer`, and `orbit` names it.
//!
//! With `"layer": {"record", "version"}` it is `{"layer", "holds", "slots"}`: the members that `protection.layer.save` takes,
//! and with `"slots": true` the slots that the layer holds now or would hold if it were closed, ascending.

use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::Value;

pub(super) fn read<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    layer.solve_locks(asked)
}
