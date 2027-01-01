//! Recordings of the form that the builds before OV-6 made, for the tests that read, play and convert them. Those builds
//! kept each press that the shell resolved as a step (EV4.10, EV4.11), and nothing of the program makes one any more: here
//! a test hands each of its presses to a [`Tape`]. What `recording.start` and `recording.stop` mark now is in
//! `tests/stretches.rs`.

#![allow(dead_code)]

use c600_command::{
    identity_json, CommandLayer, Invocation, Receipt, RecordedStep, Recording, Shell, Store, TWIST_ROW,
};
use c600_kernel::json::{self, Value};

/// A recording in the making.
pub struct Tape {
    made: Recording,
}

impl Tape {
    pub fn start<S: Store>(layer: &CommandLayer<S>, name: &str) -> Tape {
        let revision = layer.revision();
        let (session, started) = (revision.session.clone(), revision.to_json());
        let identity = identity_json(&layer.kernel().identity());
        Tape { made: Recording { name: name.to_owned(), session, identity, started, steps: Vec::new() } }
    }

    /// The solver's press of `row`, kept as a step.
    pub fn press<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        shell: &mut Shell,
        row: &str,
        args: Value,
    ) -> Receipt {
        let press = shell.prepare(layer, row, args).expect("prepared");
        self.send(layer, shell, press, None)
    }

    /// Sends `press` of the solver's and keeps it as a step; `module` is the active version of the module that serves it.
    pub fn send<S: Store>(
        &mut self,
        layer: &mut CommandLayer<S>,
        shell: &mut Shell,
        press: Invocation,
        module: Option<String>,
    ) -> Receipt {
        let (step, before) = (Tape::step(layer, &press, module), layer.position().order);
        let receipt = shell.send(layer, press);
        let action = Some(layer.position().order).filter(|order| *order != before);
        self.made.steps.push(RecordedStep { request: receipt.request.clone(), action, ..step });
        receipt
    }

    /// The step of `press`, read before it is sent: its arguments without an execution permission, the revisions that it
    /// read, the module that serves its row, and the word that it commits with the block of that word.
    fn step<S: Store>(layer: &CommandLayer<S>, press: &Invocation, module: Option<String>) -> RecordedStep {
        let row = layer.table().row(&press.row).expect("a resolved row");
        let given = press.args.as_object().cloned().unwrap_or_default();
        let ty = |name: &str| row.arguments.get(name).map(|ty| ty.trim_end_matches('?')).unwrap_or_default();
        let read = given.iter().filter(|(name, _)| ty(name) == "RevisionRef").map(|(_, value)| value.clone());
        let depends = std::iter::once(layer.revision().to_json()).chain(read).collect();
        let word = layer.preview().filter(|_| row.id == "operation.execute").map(|shown| {
            let letters = layer.kernel().letters(&shown.recipe).expect("a word");
            let (source, block) = match &shown.resolved {
                Some(read) => (read.source.clone(), layer.record(&read.reads[0].record).map(|r| r.provenance.clone())),
                None => (Value::Null, shown.block.clone()),
            };
            stored(&word(&letters), source, block)
        });
        let kept = given.iter().filter(|(name, _)| {
            *name != "confirm" && *name != "preview" && !matches!(ty(name), "PreviewId" | "UserActionToken")
        });
        RecordedStep {
            row: row.id.clone(),
            arguments: Value::Object(kept.map(|(name, value)| (name.clone(), value.clone())).collect()),
            word,
            depends,
            module: module.filter(|_| row.overlay.is_some()),
            action: None,
            command: press.command.clone(),
            request: String::new(),
            outcome: None,
        }
    }

    /// The recording: each step with the receipt that its command has now. `took` gives the action and the recipe of a
    /// command that the journal has, for one whose job ended later and for a live twist.
    pub fn stop<S: Store>(mut self, layer: &CommandLayer<S>, took: impl Fn(&str) -> Option<(u64, Value)>) -> Recording {
        for step in &mut self.made.steps {
            let receipt = layer.kernel_outcome(&c600_command::Caller::Shell, &step.command, &step.request);
            step.outcome = (receipt.status != c600_command::Status::UnknownOutcome).then(|| receipt.to_json());
            if let Some((action, recipe)) = took(&step.command) {
                step.action = Some(action);
                if step.row == TWIST_ROW {
                    step.word = Some(stored(&recipe, Value::Null, None));
                }
            }
        }
        self.made
    }
}

fn word(letters: &[i32]) -> Value {
    let moves = letters.iter().map(|&letter| Value::Int(letter.into())).collect();
    Value::Array(vec![json::object([("kind", Value::String("word".to_owned())), ("moves", Value::Array(moves))])])
}

fn stored(recipe: &Value, source: Value, block: Option<String>) -> Value {
    json::object([
        ("provenance", block.map_or(Value::Null, Value::String)),
        ("recipe", recipe.clone()),
        ("source", source),
    ])
}
