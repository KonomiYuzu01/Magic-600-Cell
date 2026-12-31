//! The solver's plan: the reading `solve.plan`.

use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::Value;

pub(super) fn read<S: Store>(layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    layer.solve_plan(asked)
}
