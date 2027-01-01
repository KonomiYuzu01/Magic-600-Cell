//! What was done on a day: the reading `solve.day`. The layer counts what its journal has since the window's midnight
//! ([`CommandLayer::solve_day`]); here come how many documents are open and how many of them no file holds for certain.

use c600_command::{CommandLayer, Error, Store};
use c600_kernel::json::Value;

pub(super) fn read<S: Store>(
    layer: &CommandLayer<S>,
    [open, unsaved]: [usize; 2],
    asked: &Value,
) -> Result<Value, Error> {
    let mut day = layer.solve_day(asked)?;
    if let Value::Object(fields) = &mut day {
        fields.insert("documents".to_owned(), super::number(open as u64));
        fields.insert("unsaved".to_owned(), super::number(unsaved as u64));
    }
    Ok(day)
}
