//! What the window reads of the solver's working orbit, the Target, the buffers and the locks (K2, draft). **Not built
//! yet**: both readings answer [`not_built`]. The rows are the layer's (`c600-command/src/layer/roles.rs`).
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "solve.roles"}` | `{"orbit", "target": {...} or null, "buffers": {"a", "b"}, "certified", "locked", "policy", "revision"}` |
//! | `{"read": "solve.unfinished", "orbit", "after", "limit", "at"}` | `{"positions": [{"position", "occupant", "issue"}], "left", "next"}` |
//!
//! A place or an occupant that is not known is null, never a number.

use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::Value;

use crate::readings::not_built;

pub(crate) fn roles<S: Store>(_layer: &CommandLayer<S>) -> Result<Value, Error> {
    Err(not_built())
}

pub(crate) fn unfinished<S: Store>(_layer: &CommandLayer<S>, _asked: &Value) -> Result<Value, Error> {
    Err(not_built())
}
