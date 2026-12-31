//! What was done on a day: the reading `solve.day`.

use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::Value;

pub(super) fn read<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    layer.solve_day(asked)
}
