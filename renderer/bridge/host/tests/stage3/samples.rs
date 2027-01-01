//! What the player sends: `tools/stage3/sample_arguments.json`, and in it the places that only the open solve can fill.
use std::path::Path;

use c600_kernel::json::{self, Value};
use c600_tools::tool::named_word_block;

use crate::stand::{at, checkout, find, menu, path, text, word};

/// `value` with its open places filled. `{"@": "status/revision"}` is what `known` has there, `{"@file": "docs/a.6cs"}` a path
/// in the entry's own folder, `{"@menu": true}` the pinned twist menu's file and `{"@block": true}` the provenance block of a
/// word that the solver made by hand.
pub fn live(value: &Value, known: &Value, folder: &Path) -> Result<Value, String> {
    match value {
        Value::Array(list) => {
            list.iter().map(|one| live(one, known, folder)).collect::<Result<_, _>>().map(Value::Array)
        }
        Value::Object(fields) if fields.len() == 1 && fields.keys().all(|name| name.starts_with('@')) => {
            let (name, given) = fields.iter().next().expect("one field");
            let words = given.as_str().unwrap_or_default();
            match name.as_str() {
                "@" => {
                    let found = find(known, words).filter(|found| **found != Value::Null);
                    found.cloned().ok_or_else(|| format!("this state has no `{words}`"))
                }
                "@file" => Ok(path(&folder.join(words))),
                "@menu" => Ok(path(&menu())),
                "@block" => Ok(text(&String::from_utf8(named_word_block()).expect("a block is text"))),
                other => Err(format!("the samples have no place `{other}`")),
            }
        }
        Value::Object(fields) => {
            let fields = fields.iter().map(|(name, one)| Ok((name.clone(), live(one, known, folder)?)));
            fields.collect::<Result<_, String>>().map(Value::Object)
        }
        other => Ok(other.clone()),
    }
}

/// The samples and the command table that they fill.
pub struct Samples {
    file: Value,
    table: Value,
}

/// The arguments of one row in one context, still with their open places, and what has to be done first.
pub struct Sample {
    pub args: Value,
    pub prepare: Vec<Value>,
    /// What has to be done after the context's standing steps, such as after its preview is shown.
    pub late: Vec<Value>,
}

impl Samples {
    pub fn read(file: &Path) -> Samples {
        let read = |file: &Path| {
            let bytes = std::fs::read(file).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
            json::parse(&bytes).unwrap_or_else(|why| panic!("{}: {why:?}", file.display()))
        };
        Samples { file: read(file), table: read(&checkout().join("docs/progress/1.0/command-table.json")) }
    }

    pub fn command(&self, row: &str) -> Value {
        let commands = find(&self.table, "commands").and_then(Value::as_array).expect("the table's commands");
        commands.iter().find(|command| word(command, "id") == row).cloned().unwrap_or(Value::Null)
    }

    /// Who carries the row out, everywhere or in `context` alone, when it is not the host's own invocation.
    pub fn carried(&self, row: &str, context: &str) -> Option<String> {
        let carried = self.file.get("carried")?;
        let by = carried.get(row).or_else(|| carried.get(&format!("{context}/{row}")))?;
        Some(word(by, "says"))
    }

    /// The context in which the row's own checks are made.
    pub fn checked_in(&self, row: &str) -> String {
        let named = word(&self.file, &format!("rows/{row}/checked_in"));
        if named.is_empty() {
            "standard".to_owned()
        } else {
            named
        }
    }

    pub fn context(&self, context: &str) -> Value {
        at(&self.file, &format!("contexts/{context}"))
    }

    /// The steps that `names` lists: a step stands there itself, or a text names a list of `steps`.
    pub fn steps(&self, names: &Value) -> Vec<Value> {
        let mut steps = Vec::new();
        for step in names.as_array().unwrap_or_default() {
            match step.as_str() {
                Some(name) => steps.extend(self.steps(&at(&self.file, &format!("steps/{name}")))),
                None => steps.push(step.clone()),
            }
        }
        steps
    }

    /// What the row takes in `context`, or why it cannot be sent: a type without a value.
    pub fn of(&self, row: &str, context: &str) -> Result<Sample, String> {
        self.sample(row, context, "")
    }

    /// The draft that the layer previews before it is sent the row with a token, or null.
    pub fn draft(&self, row: &str) -> Value {
        at(&self.file, &format!("rows/{row}/checks/token-once/draft"))
    }

    /// What the row takes for one of its own checks.
    pub fn for_check(&self, row: &str, check: &str) -> Result<Sample, String> {
        self.sample(row, &self.checked_in(row), check)
    }

    fn sample(&self, row: &str, context: &str, check: &str) -> Result<Sample, String> {
        let everywhere = at(&self.file, &format!("rows/{row}"));
        let part =
            |of: &str, name: &str| everywhere.get(of).and_then(|own| own.get(name)).cloned().unwrap_or(Value::Null);
        let checks =
            if check.is_empty() { [Value::Null, Value::Null] } else { [part("checks", check), part("checks", "any")] };
        let here = part("in", context);
        // What stands for the check or the context alone goes before what stands for the row.
        let own = |part: &str| {
            [&checks[0], &checks[1], &here, &everywhere].into_iter().find_map(|own| own.get(part)).cloned()
        };
        if let Some(why) = own("none") {
            return Err(why.as_str().expect("a sentence").to_owned());
        }
        let [prepare, late] =
            ["prepare", "late"].map(|part| own(part).map(|steps| self.steps(&steps)).unwrap_or_default());
        // A place that gives the arguments all at once.
        if let Some(args) = own("whole") {
            return Ok(Sample { args, prepare, late });
        }
        let mut args = own("args").and_then(|args| args.as_object().cloned()).unwrap_or_default();
        let left_out = own("leave_out").and_then(|names| names.as_array().map(<[Value]>::to_vec)).unwrap_or_default();
        let command = self.command(row);
        for (name, kind) in find(&command, "arguments").and_then(Value::as_object).unwrap_or(&Default::default()) {
            // The host mints the token of a solver's action itself, and an optional argument stands only where a row names it.
            let kind = kind.as_str().expect("a type is a text");
            let absent = kind == "UserActionToken" || kind.ends_with('?') || left_out.contains(&text(name));
            if !absent && !args.contains_key(name) {
                args.insert(name.clone(), self.value(kind, context)?);
            }
        }
        Ok(Sample { args: Value::Object(args), prepare, late })
    }

    /// The value of the type `kind` in `context`.
    pub fn value(&self, kind: &str, context: &str) -> Result<Value, String> {
        let given = self.file.get("types").and_then(|types| types.get(kind));
        let given = given.ok_or_else(|| format!("no value for {kind}: the samples do not know the type"))?;
        let here = given.get("in").and_then(|given| given.get(context)).unwrap_or(given);
        if let Some(value) = here.get("value") {
            return Ok(value.clone());
        }
        Err(format!("no value for {kind}: {}", word(here, "none")))
    }
}
