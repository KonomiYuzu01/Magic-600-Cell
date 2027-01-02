//! Whether an entry only reads: the one answer for the host, which runs such an entry when a control is turned, and for the
//! editor's check, after which a notebook runs a cell again by itself.

use c600_ir::{Effect, Program, Ty};

use crate::{Report, Row, Summary};

/// Whether `function` of `module` changes nothing, prepares nothing and returns no word, whatever it publishes to the view.
/// One that the program or its report does not have does more, as far as anybody can say.
pub fn only_reads(program: &Program, report: &Report, module: &str, function: &str) -> bool {
    let mut functions = program.modules.iter().filter(|m| m.name == module).flat_map(|m| &m.functions);
    report.summary(module, function).is_some_and(changes_nothing)
        && functions.find(|f| f.name == function).is_some_and(|f| !may_hold_word(&f.result.ty))
}

fn changes_nothing(summary: &Summary) -> bool {
    let more = |row: &Row| matches!(row, Row::Workspace(_) | Row::Preview(_) | Row::Unknown);
    summary.vars.is_empty()
        && summary.unresolved.is_empty()
        && !summary.effects.contains(&Effect::PreparePreview)
        && !summary.effects.contains(&Effect::ChangeWorkspace)
        && !summary.rows.iter().any(more)
}

/// Whether a value of type `ty` may hold a word. A type that says nothing of its parts may.
pub fn may_hold_word(ty: &Ty) -> bool {
    match ty {
        Ty::Word | Ty::MenuWord | Ty::CompressedWord | Ty::Var(_) | Ty::Fn(_) | Ty::Named { .. } => true,
        Ty::Record(fields) => fields.iter().any(|(_, field)| may_hold_word(&field.ty)),
        _ => ty.parts().into_iter().any(|part| may_hold_word(&part.ty)),
    }
}
