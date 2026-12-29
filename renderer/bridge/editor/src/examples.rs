//! Example scripts: how a read and a drawing are called, with the types that they have. The window opens one as a new
//! script of the solver's own. They are plain texts of this crate, not modules of the language's library, and what they
//! name is only a sample: a piece, a slot or a cap with a small number.

use c600_kernel::json::{self, Value};

/// An example script for one puzzle.
#[derive(Clone, Copy, Debug)]
pub struct Example {
    pub name: &'static str,
    /// The puzzle that it runs on: `full` with Jumble off, `jumbling` with Jumble on, as a check's answer names them.
    pub puzzle: &'static str,
    pub text: &'static str,
}

pub const EXAMPLES: [Example; 4] = [
    Example { name: "Reads, standard puzzle", puzzle: "full", text: include_str!("examples/reads_standard.6cs") },
    Example {
        name: "Draw points, standard puzzle",
        puzzle: "full",
        text: include_str!("examples/points_standard.6cs"),
    },
    Example { name: "Reads, Jumble", puzzle: "jumbling", text: include_str!("examples/reads_jumble.6cs") },
    Example { name: "Draw points, Jumble", puzzle: "jumbling", text: include_str!("examples/points_jumble.6cs") },
];

/// [`EXAMPLES`] as [`crate::m6e_examples`] answers them.
pub(crate) fn answer() -> String {
    let one = |example: &Example| {
        let fields = [("name", example.name), ("puzzle", example.puzzle), ("text", example.text)];
        json::object(fields.map(|(field, text)| (field, Value::String(text.to_owned()))))
    };
    Value::Array(EXAMPLES.iter().map(one).collect()).canonical()
}
