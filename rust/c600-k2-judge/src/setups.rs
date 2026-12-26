//! The two rows that fill phases of the draft: `setup.row.use`, whose Prepare and Cleanup stand around the solver's Core,
//! and `operation.cleanup.from_prepare`. What is certainly wrong is refused: other records than these, and a Cleanup that
//! is not Prepare undone; another caller than the solver is refused for every action ([`crate::replay`]). So is a way that
//! does not say where the program's table has it, or says it wrongly: nobody could tell it from the solver's own letters.
//! Whether a way leads where the solver wanted is no question of the journal. The inverse is worked out here, not by the
//! layer. A solve without these records is judged as before.
use super::*;
use input::Input;

const PREPARE: &str = "solving/draft/prepare";
const CLEANUP: &str = "solving/draft/cleanup";

pub(crate) fn check(input: &Input, index: &mut Index, tx: &Value, kernel: &Kernel) -> Result<()> {
    let row = string(tx, "row")?;
    let used = row == "setup.row.use";
    if !used && row != "operation.cleanup.from_prepare" {
        return Ok(());
    }
    let names: Vec<&str> = history::writes(tx).map(|write| string(write, "name")).collect::<Result<_>>()?;
    let whole = used && string(tx, "kind")? == "workspace";
    if !whole && !names.iter().any(|name| name.starts_with("solving/")) {
        return Ok(());
    }
    let own: &[&str] = if used { &[CLEANUP, PREPARE] } else { &[CLEANUP] };
    if whole != used || names != own {
        return Err(bad(format!("records that `{row}` does not write")));
    }
    let mut parts = history::writes(tx).map(|write| parts(input, write)).collect::<Result<Vec<_>>>()?.into_iter();
    let cleanup = parts.next().unwrap_or_default();
    if used {
        cleanup.iter().try_for_each(|part| in_table(kernel, part))?;
    }
    let prepare = match parts.next() {
        Some(prepare) => prepare,
        None => match index.standing(PREPARE, nat(tx, "order")?)? {
            Some(at) => {
                let earlier = index.action(at)?;
                let write = history::writes(&earlier).find(|write| write.get("name") == Some(&text(PREPARE)));
                self::parts(input, write.ok_or_else(|| bad("the record of Prepare"))?)?
            }
            None => Vec::new(),
        },
    };
    if prepare.len() == cleanup.len() && prepare.iter().rev().zip(&cleanup).all(|(a, b)| undoes(a, b)) {
        return Ok(());
    }
    Err(bad(format!("a Cleanup of `{row}` that does not undo Prepare")))
}

/// Whether the table of `kernel` has the letters of `part` as the way that it says it is.
fn in_table(kernel: &Kernel, part: &Value) -> Result<()> {
    let way = field(part, "way")?;
    input::check_way(way)?;
    let int = |key: &str| way.get(key).and_then(Value::as_i64).unwrap_or(-1);
    let (node, orbit, position) = (int("node"), int("orbit"), int("position"));
    let star = [("kind", text("star")), ("node", Value::Int(node)), ("orbit", Value::Int(orbit))];
    let recipe = kernel.recipe(&Value::Array(vec![json::object(star)])).ok();
    let path = recipe.as_ref().and_then(|recipe| match recipe.steps() {
        [c600_kernel::Step::Star(star)] => Some(star.path().iter().map(|&letter| Value::Int(letter.into())).collect()),
        _ => None,
    });
    let there = kernel.setup_nodes(orbit, position).is_ok_and(|nodes| nodes.iter().any(|&at| at as i64 == node));
    let table = string(way, "table")? == kernel.trees_sha256();
    let known = there && table && path.map(Value::Array).as_ref() == part.get("letters");
    ensure(known, "a way that is not in the table as it says")
}

/// The parts of the phase that `write` gives.
fn parts(input: &Input, write: &Value) -> Result<Vec<Value>> {
    let content = input.object(string(field(write, "value")?, "object")?)?;
    Ok(field(field(&content, "payload")?, "parts")?.as_array().ok_or_else(|| bad("the parts of a phase"))?.to_vec())
}

/// Whether `b` is the part `a` played backwards: the letters turned back, from the last to the first, of the same way of
/// the table if they are one, or the same pinned word with the mark on one of the two.
fn undoes(a: &Value, b: &Value) -> bool {
    let way = a.get("way") == b.get("way");
    if let (Some(a), Some(b)) = (a.get("letters").and_then(Value::as_array), b.get("letters").and_then(Value::as_array))
    {
        let sum =
            |(a, b): (&Value, &Value)| a.as_i64().zip(b.as_i64()).is_some_and(|(a, b)| a.checked_add(b) == Some(0));
        return way && a.len() == b.len() && a.iter().zip(b.iter().rev()).all(sum);
    }
    let pin = |part: &Value| ["record", "version", "digest"].map(|key| part.get(key).cloned());
    let marked = |part: &Value| part.get("inverse") == Some(&Value::Bool(true));
    a.get("record").is_some() && pin(a) == pin(b) && marked(a) != marked(b)
}
