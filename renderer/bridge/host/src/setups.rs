//! The setups for a place that the solver names (ADR-D01.68; K2, draft): the row `setup.search`, and the reading of what
//! it found. **Not built yet**: the row goes on to the layer, which refuses it, and the reading answers [`not_built`].
//! The solver starts every search and picks the row; the program chooses, ranks and leaves out none.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "setup.rows", "for"}` | `{"rows": [{"row", "word", "letters"}], "position", "count", "table"}` or `{"why"}` |

use c600_command::{CommandLayer, Error, Receipt, Store};
use c600_kernel::json::Value;

use crate::readings::not_built;
use crate::turns::Turns;

/// What the session keeps of its searches. A reading takes a copy, so what is large lies behind an `Arc`.
#[derive(Clone, Default)]
pub(crate) struct Setups;

/// Carries out a row of this file. None leaves the row to the layer.
pub(crate) fn invoke(_turns: &mut Turns, _row: &str, _args: &Value) -> Option<Result<Receipt, String>> {
    None
}

pub(crate) fn rows<S: Store>(_kept: &Setups, _layer: &CommandLayer<S>, _asked: &Value) -> Result<Value, Error> {
    Err(not_built())
}
