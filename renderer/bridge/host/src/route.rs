//! Where the turning keys go (K2, draft): onto the puzzle or into one phase of the draft. The rows
//! `input.destination.set` and `operation.phase.select` set it, and one reading says it. **Not built yet**: the rows go
//! on to the layer, which refuses them, and the reading answers [`not_built`].
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "input.route"}` | `{"destination": "live" or "draft", "phase": "Prepare", "Core" or "Cleanup"}` |

use c600_command::{Error, Receipt};
use c600_kernel::json::Value;

use crate::readings::not_built;
use crate::turns::Turns;

/// Carries out a row of this file. None leaves the row to the layer.
pub(crate) fn invoke(_turns: &mut Turns, _row: &str, _args: &Value) -> Option<Result<Receipt, String>> {
    None
}

pub(crate) fn route(_turns: &Turns) -> Result<Value, Error> {
    Err(not_built())
}
