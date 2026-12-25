//! Equal file versions cannot identify a layout choice. The bounded orders
//! run through the real journal and host in bridge/host/tests/overlay.rs.
mod common;

use c600_command::customisation::{Operation, Run};
use c600_command::keys::default_specs;
use c600_digest::sha256_hex;
use c600_overlay::{plan, Overlay, Product};

#[test]
fn exact_versions_and_an_unconfirmed_mixed_selection() {
    // A valid compact v1 source. The saved file of a former binding and
    // the next mixed change have *identical* previous links after file undo.
    let bytes = br#"{"format":"magic600-overlay","version":1}"#;
    let original = Overlay::parse(bytes).unwrap();
    let previous = sha256_hex(bytes);
    let mut product = Product::parse(common::PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs(), default_specs()];
    product.commands.insert("tool.mine.studio".into(), "view".into());
    let run = Run {
        module: "mine".into(),
        entry: "studio".into(),
        closure: "c".repeat(64),
        source: "5".repeat(64),
        policy: None,
    };
    let bind = Operation::Bind { context: "global".into(), chord: "F8".into(), target: "tool.mine.studio".into() };
    let prior = plan(&product, &original, "solve", std::slice::from_ref(&bind), &run).unwrap();
    let ops = [bind, Operation::UseLayout { id: "learn".into() }];
    let mixed = plan(&product, &original, "solve", &ops, &run).unwrap();
    assert_eq!((&*prior.layout, &*mixed.layout), ("solve", "learn"));
    let version = prior.overlay.text_with_previous(Some(&previous));
    assert_eq!(version, mixed.overlay.text_with_previous(Some(&previous)));
    assert_eq!(Overlay::parse_file(version.as_bytes()).unwrap().1, Some(previous));
}
