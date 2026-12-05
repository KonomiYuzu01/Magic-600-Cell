//! Review finding FREEZE-07: the interpreter holds an object ID to its puzzle's model by counts of its own
//! (`c600_run::tower::IdKind::count`, which gives both puzzles `PIECES` and `STICKER_SLOTS`; `c600-runtime`'s
//! `tower_wire` test holds every kind and puzzle to them), since it does not depend on the kernel or this crate. This
//! pins the counts to the models: 600-cell-Full's pieces and sticker slots (`c600_kernel`) and the jumbling puzzle's
//! (`c600_jumble::model`).

use c600_run::tower::{PIECES, STICKER_SLOTS};

#[test]
fn id_counts() {
    assert_eq!(PIECES as usize, c600_kernel::PIECES);
    assert_eq!(STICKER_SLOTS as usize, c600_kernel::SLOTS);
    assert_eq!(PIECES as usize, c600_jumble::model::NP);
    assert_eq!(STICKER_SLOTS as usize, c600_jumble::model::NS);
}
