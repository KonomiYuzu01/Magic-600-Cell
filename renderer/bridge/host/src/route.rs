//! Where the turning keys go (K2, draft): onto the puzzle or into one phase of the draft. The rows
//! `input.destination.set` and `operation.phase.select` set it. The session's shell holds it and carries the rows out
//! ([`c600_command::Shell::send`]), so a key, a button, the palette and every call of the host's own end in the same
//! place. This file says it to the window: by a reading, with each key's answer, and in the facts of a press.
//!
//! | Request | `value` of the answer |
//! |---|---|
//! | `{"read": "input.route"}` | `{"destination": "live" or "draft", "phase": "Prepare", "Core" or "Cleanup"}` |
//!
//! In the rows of the C interface the route is one number ([`code`]): the phase, 1 to 3, and [`crate::M6H_ROUTE_DRAFT`]
//! more while turns go into it. 0 is no route: no session is open, or nothing was said.

use c600_command::keys::{Destination, Route, PHASES};
use c600_kernel::json::{self, Value};

use crate::{Failure, M6H_E_INVALID_ARGUMENT, M6H_ROUTE_DRAFT};

/// The value of the reading.
pub(crate) fn value(route: Route) -> Value {
    let destination = match route.destination {
        Destination::Live => "live",
        Destination::Draft => "draft",
    };
    json::object([("destination", destination), ("phase", route.phase)].map(|(k, v)| (k, Value::String(v.to_owned()))))
}

/// The number of `route` in a row of the C interface.
pub(crate) fn code(route: Option<Route>) -> u32 {
    route.map_or(0, |route| {
        let phase = (1..).zip(PHASES).find(|(_, phase)| *phase == route.phase).map_or(0, |(number, _)| number);
        phase + if route.destination == Destination::Draft { M6H_ROUTE_DRAFT } else { 0 }
    })
}

/// The route that `number` is ([`code`]), or none for 0.
pub(crate) fn told(number: u32) -> Result<Option<Route>, Failure> {
    let every = [Destination::Live, Destination::Draft].map(|to| PHASES.map(|phase| Route { destination: to, phase }));
    match number {
        0 => Ok(None),
        _ => every
            .into_iter()
            .flatten()
            .find(|route| code(Some(*route)) == number)
            .map(Some)
            .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("{number} is not a route of this interface"))),
    }
}
