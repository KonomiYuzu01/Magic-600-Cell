//! Completion follows the same unreserved name lookup as lowering.

mod support;

use c600_editor::{complete, CandidateKind, ModuleContext, NameKind};
use support::{open, tool};

#[test]
fn turn_is_offered_only_when_unbound() {
    for (params, kind) in [("", CandidateKind::Builtin), ("turn: Nat", CandidateKind::Local(NameKind::Parameter))] {
        let src = tool(&format!("fn f({params}) -> Nat effects [] {{ return tur; }}\n"));
        let doc = open(&src);
        let at = src.find("tur;").unwrap() + 3;
        let answer = complete(&doc, doc.digest(), at, &ModuleContext::new()).unwrap();
        let turns: Vec<_> = answer.candidates.iter().filter(|c| c.label == "turn").map(|c| c.kind).collect();
        assert_eq!(turns, [kind]);
    }
}
