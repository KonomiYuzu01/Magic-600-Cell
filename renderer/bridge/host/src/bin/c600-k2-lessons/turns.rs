//! The stored turns of the starts, as signed generators (KN1). They stand nowhere else: no start, no staged file and no
//! text of the program holds them or says how many there are.
//!
//! None of them is a word to solve with, and no part of two turns or more is: each such part moves hundreds of pieces in
//! many orbits (the test below). LV3, LV4 and LV14 need orbits that are still solved, so theirs are commutators.

const TURNS: [(&str, &[i64]); 16] = [
    ("LV0", &[15, 240]),
    ("LV1", &[27, 8, 53]),
    ("LV2", &[211, 340]),
    ("LV3", &[9, 37, -9, -37]),
    ("LV4", &[109, 55, -109, -55]),
    ("LV5", &[13, 36, 19]),
    ("LV6", &[402, 95]),
    ("LV7", &[630, 17]),
    ("LV8", &[311, 20, 8]),
    ("LV9", &[88, 19, 505]),
    ("LV10", &[733, 260]),
    ("LV11", &[64, 901]),
    ("LV12", &[1012, 77]),
    ("LV13", &[601, 2]),
    ("LV14", &[145, 29, -145, -29]),
    ("LV15", &[18, 33, 118]),
];

pub fn of(level: &str) -> Option<&'static [i64]> {
    TURNS.iter().find(|(of, _)| *of == level).map(|(_, turns)| *turns)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use c600_kernel::Kernel;

    use super::*;
    use crate::{lessons, state};

    /// Fewer pieces or orbits than this, and a part of the turns could be somebody's tool.
    const PIECES_AT_LEAST: usize = 500;
    const ORBITS_AT_LEAST: usize = 15;

    #[test]
    fn every_level_has_turns_whose_state_is_its_own_and_no_part_of_them_is_a_tool() {
        let kernel = Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets")).unwrap();
        let levels: Vec<_> = lessons().lessons.iter().map(|lesson| lesson.level.as_str()).collect();
        assert_eq!(TURNS.map(|(level, _)| level).to_vec(), levels);
        assert_eq!(kernel.identity().model_id, lessons().model_id);
        let mut digests = BTreeSet::from([kernel.solved().digest().to_owned()]);
        for lesson in &lessons().lessons {
            assert_eq!(state(&kernel, &lesson.level).unwrap().digest(), lesson.digest, "{}", lesson.level);
            assert!(digests.insert(lesson.digest.clone()), "{} has a state of its own", lesson.level);
            let turns = of(&lesson.level).unwrap();
            for from in 0..turns.len() {
                for to in from + 2..=turns.len() {
                    let effect = kernel.effect(&kernel.word(&turns[from..to]).unwrap()).unwrap();
                    let pieces: usize = effect.support.iter().map(|row| row.pieces).sum();
                    assert!(pieces >= PIECES_AT_LEAST, "{} {from}..{to} moves {pieces} pieces", lesson.level);
                    assert!(effect.support.len() >= ORBITS_AT_LEAST, "{} {from}..{to}", lesson.level);
                }
            }
        }
    }
}
