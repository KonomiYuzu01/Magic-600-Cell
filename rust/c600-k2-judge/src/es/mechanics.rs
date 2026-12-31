//! What each step of the commits did to the pieces. The rules are those of `docs/progress/1.0/k2-expert-units.md`, "How the three
//! numbers are counted".
use super::*;
use c600_kernel::{ORBITS, SLOTS};
use std::rc::Rc;

/// The puzzle's own tables, loaded once for a unit.
pub struct Model {
    kernel: Kernel,
    full: Full,
    /// For each cell, whether a turn of it shares a sticker with a turn of each other cell. Two that share none change places freely.
    touch: Vec<Vec<bool>>,
}

/// What a row of turns does, in whatever order and with whatever letters it was written: the turns of cells that share no sticker
/// change places, and those of one cell are one turn of it, or none.
#[derive(Clone, Default)]
struct Line {
    /// The cell, where its corners are now, and how many letters of the scramble went into that. A turn of the scramble keeps its place
    /// when a later word has taken it back, since the next one can bring it again.
    turns: Vec<(usize, [usize; 4], usize)>,
    /// How many letters of the scramble are taken back now, and how many were at most.
    back: usize,
    most: usize,
}

const HOME: [usize; 4] = [0, 1, 2, 3];

/// The slots of each piece, by the orbit.
type Pieces = BTreeMap<usize, Vec<Vec<usize>>>;

fn right(slots: &[usize], labels: &[i32]) -> bool {
    slots.iter().all(|&slot| labels[slot] as usize == slot)
}

/// What a commit did, step by step where it has steps.
#[derive(Default)]
pub(super) struct Work {
    /// Pieces this application brought home, even if later work displaced them.
    pub brought: u64,
    /// For each step the orbits of the bar on which it is one factor.
    pub factors: Vec<Vec<usize>>,
    /// The pieces of the bar's orbits that came home in it and stayed, by their orbit. Of a commit that was taken back it is those
    /// that it brought home until then.
    pub home: BTreeMap<usize, u64>,
    /// The steps in which such a piece came home on an orbit where the step is a factor.
    pub credits: BTreeSet<usize>,
    /// The pieces that it moved or turned, by orbit.
    pub moved: BTreeMap<usize, u64>,
}

pub(super) struct Walk {
    /// What the commits did that stand at the end, and what those did that were taken back.
    pub works: BTreeMap<u64, Work>,
    pub undone: BTreeMap<u64, Work>,
    /// The pieces of each of the bar's orbits, and how many of them stand right at the end.
    pub orbits: BTreeMap<usize, (u64, u64)>,
}

impl Walk {
    pub fn work(&self, number: u64) -> Option<&Work> {
        self.works.get(&number).or_else(|| self.undone.get(&number))
    }
}

/// The cell that a letter turns.
fn cell(letter: usize) -> usize {
    (letter - 1) / 2
}

pub(super) fn letters(steps: &Value) -> Check<Vec<i32>> {
    let steps = steps.as_array().ok_or(Unprovable)?;
    steps.iter().map(|v| v.as_i64().and_then(|m| i32::try_from(m).ok())
        .filter(|m| (1..=c600_kernel::GENERATORS).contains(&(m.unsigned_abs() as usize))).ok_or(Unprovable)).collect()
}

/// The word of an entry. A step of Jumble is no letter, and this unit has none.
pub(super) fn word(entry: &Value) -> Check<Vec<i32>> {
    letters(entry.get("steps").ok_or(Unprovable)?)
}

impl Model {
    pub fn load() -> Result<Self> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let kernel = Kernel::load(&assets).map_err(engine)?;
        let full = Full::load(&assets, &kernel)?;
        let mut cells = vec![Vec::new(); SLOTS];
        for letter in 1..=c600_kernel::GENERATORS {
            for slot in full.moved(letter) {
                if cells[slot].last() != Some(&cell(letter)) { cells[slot].push(cell(letter)) }
            }
        }
        let mut touch = vec![vec![false; c600_kernel::GENERATORS / 2]; c600_kernel::GENERATORS / 2];
        for (&a, own) in cells.iter().flat_map(|own| own.iter().map(move |a| (a, own))) { own.iter().for_each(|&b| touch[a][b] = true) }
        Ok(Self { full, kernel, touch })
    }

    /// The orbit of a piece.
    pub(super) fn orbit(&self, piece: i64) -> Option<usize> {
        (0..SLOTS).map(|slot| self.full.owner(slot)).find(|&(_, own)| i64::from(own) == piece).map(|(orbit, _)| orbit)
    }

    /// Puts the letters of a word behind a line. A cell has twelve turns, those of a tetrahedron: its first letter exchanges two pairs of
    /// the four corners, and its second turns three of them.
    fn add(&self, line: &mut Line, word: &[i32], scramble: bool) {
        for &letter in word {
            let (own, mine) = (cell(letter.unsigned_abs() as usize), usize::from(scramble));
            let turn = if letter % 2 != 0 { [1, 0, 3, 2] } else if letter > 0 { [1, 2, 0, 3] } else { [2, 0, 1, 3] };
            match line.turns.iter().rposition(|&(other, now, _)| other == own || now != HOME && self.touch[other][own]) {
                Some(at) if line.turns[at].0 == own => {
                    let (_, now, letters) = &mut line.turns[at];
                    if *now == HOME { line.back -= *letters }
                    (*now, *letters) = (now.map(|corner| turn[corner]), *letters + mine);
                    if *now == HOME && (scramble || *letters == 0) { line.turns.remove(at); }
                    else if *now == HOME { line.back += *letters }
                    line.most = line.most.max(line.back);
                }
                _ => line.turns.push((own, turn, mine)),
            }
        }
    }

    /// How many letters of the entry `scramble` were taken back at one time at most, by the words that stand or by some that were undone.
    pub(super) fn taken_back(&self, history: &History, scramble: u64) -> Check<usize> {
        let mut line = Line::default();
        let mut most = 0;
        for entry in std::iter::once(None).chain(history.path.iter().map(Some)) {
            let mut number = 0;
            if let Some(entry) = entry {
                number = n(entry, "number")?;
                self.add(&mut line, &word(entry)?, number == scramble);
            }
            let above = |number: u64, line: &Line| {
                let line = history.undone.contains_key(&number).then(|| Rc::new(line.clone()));
                history.undone.get(&number).into_iter().flatten().filter_map(move |&entry| Some((line.clone()?, entry))).collect::<Vec<_>>()
            };
            let mut open = above(number, &line);
            while let Some((before, entry)) = open.pop() {
                let mut line = (*before).clone();
                self.add(&mut line, &word(entry)?, false);
                most = most.max(line.most);
                open.extend(above(n(entry, "number")?, &line));
            }
        }
        Ok(most.max(line.most))
    }

    /// The steps of an entry by the recipe of its action, each as its letters, or its whole word where the journal has no recipe.
    fn steps(&self, entry: &Value, made: Option<&Made>) -> Check<Vec<Vec<i32>>> {
        let whole = word(entry)?;
        let Some(made) = made else { return Ok(vec![whole]) };
        let steps = made.recipe.as_array().ok_or(Unprovable)?.iter().map(|step| {
            let recipe = self.kernel.recipe(&Value::Array(vec![step.clone()])).map_err(|_| Unprovable)?;
            self.kernel.letters(&recipe).map_err(|_| Unprovable)
        });
        let steps = steps.collect::<Check<Vec<_>>>()?;
        if steps.concat() == whole { Ok(steps) } else { Err(Contradiction) }
    }

    /// Whether a step is one factor on an orbit: one three-cycle of pieces, with or without their frames, or a correction that
    /// turns a pair, a triple or the last buffer and moves none.
    fn factor(&self, net: &[i32], pieces: &[Vec<usize>]) -> bool {
        let (mut moved, mut turned) = (0, 0);
        for slots in pieces {
            let came = |&slot: &usize| self.full.owner(net[slot] as usize).1 != self.full.owner(slot).1;
            if slots.iter().any(came) { moved += 1 } else if slots.iter().any(|&slot| net[slot] as usize != slot) { turned += 1 }
        }
        matches!((moved, turned), (3, 0) | (0, 1..=3))
    }

    /// Plays an entry on `labels` and shows `then` the state after each step.
    fn play(&self, entry: &Value, made: Option<&Made>, orbits: &Pieces, labels: &mut Vec<i32>, mut then: impl FnMut(usize, &[i32])) -> Check<Work> {
        let (before, mut work) = (labels.clone(), Work::default());
        for (at, step) in self.steps(entry, made)?.iter().enumerate() {
            let net = self.full.net(step).map_err(|_| Contradiction)?;
            *labels = net.iter().map(|&from| labels[from as usize]).collect();
            work.factors.push(orbits.iter().filter(|(_, pieces)| self.factor(&net, pieces)).map(|(&orbit, _)| orbit).collect());
            then(at, labels);
        }
        let moved: BTreeSet<_> = (0..SLOTS).filter(|&slot| labels[slot] != before[slot]).map(|slot| self.full.owner(slot)).collect();
        work.brought = orbits.values().flatten().filter(|slots| !right(slots,&before) && right(slots,labels)).count() as u64;
        for (orbit, _) in moved.into_iter().filter(|(orbit, _)| *orbit < ORBITS) { *work.moved.entry(orbit).or_insert(0) += 1; }
        Ok(work)
    }

    /// The pieces of these orbits.
    fn pieces<'b>(&self, bar: impl Iterator<Item = &'b usize>) -> Pieces {
        let mut slots: BTreeMap<(usize, i32), Vec<usize>> = BTreeMap::new();
        for slot in 0..SLOTS {
            slots.entry(self.full.owner(slot)).or_default().push(slot);
        }
        let mut orbits: Pieces = bar.map(|&orbit| (orbit, Vec::new())).collect();
        for ((orbit, _), slots) in slots {
            if let Some(pieces) = orbits.get_mut(&orbit) { pieces.push(slots); }
        }
        orbits
    }

    /// What a word does that nobody played, as one step.
    pub(super) fn effect<'b>(&self, letters: &Value, bar: impl Iterator<Item = &'b usize>) -> Check<Work> {
        let mut labels = (0..SLOTS as i32).collect();
        self.play(&object([("steps", letters.clone())]), None, &self.pieces(bar), &mut labels, |_, _| {})
    }

    /// Plays what was taken back above the entry `from`, which left the state `labels`.
    fn undone(&self, history: &History, made: &BTreeMap<u64, Made>, orbits: &Pieces, from: u64, labels: &[i32], works: &mut BTreeMap<u64, Work>) -> Check<()> {
        let above = |number: u64| history.undone.get(&number).into_iter().flatten().copied();
        if above(from).next().is_none() { return Ok(()) }
        let state = Rc::new(labels.to_vec());
        let mut open: Vec<(Rc<Vec<i32>>, &Value)> = above(from).map(|entry| (state.clone(), entry)).collect();
        while let Some((before, entry)) = open.pop() {
            let (number, mut labels) = (n(entry, "number")?, before.to_vec());
            let mut work = self.play(entry, made.get(&number), orbits, &mut labels, |_, _| {})?;
            for (&orbit, pieces) in orbits {
                let came = pieces.iter().filter(|slots| !right(slots, &before) && right(slots, &labels)).count() as u64;
                if came > 0 { work.home.insert(orbit, came); }
            }
            works.insert(number, work);
            let state = Rc::new(labels);
            open.extend(above(number).map(|entry| (state.clone(), entry)));
        }
        Ok(())
    }

    /// Follows the history from the solved puzzle to the state `last`. `made` has the recipes by number.
    pub(super) fn walk(&self, history: &History, made: &BTreeMap<u64, Made>, bar: &[usize], last: &str) -> Check<Walk> {
        let orbits = self.pieces(bar.iter());
        // The commit and the step that brought each piece home for good so far.
        let mut homes: Vec<Option<(u64, usize)>> = vec![Some((0, 0)); orbits.values().map(Vec::len).sum()];
        let mut labels: Vec<i32> = (0..SLOTS as i32).collect();
        let (mut works, mut undone) = (BTreeMap::new(), BTreeMap::new());
        self.undone(history, made, &orbits, 0, &labels, &mut undone)?;
        for entry in &history.path {
            let (number, old) = (n(entry, "number")?, homes.clone());
            let work = self.play(entry, made.get(&number), &orbits, &mut labels, |at, labels| {
                for (home, slots) in homes.iter_mut().zip(orbits.values().flatten()) {
                    *home = if right(slots, labels) { home.or(Some((number, at))) } else { None };
                }
            })?;
            // What a commit moves and puts back never left.
            for (home, old) in homes.iter_mut().zip(old) { *home = home.and(old.or(*home)); }
            works.insert(number, work);
            self.undone(history, made, &orbits, number, &labels, &mut undone)?;
        }
        if labels_hash(&labels) != last { return Err(Contradiction) }
        let (mut homes, mut counts) = (homes.into_iter(), BTreeMap::new());
        for (&orbit, pieces) in &orbits {
            let homes: Vec<_> = homes.by_ref().take(pieces.len()).flatten().collect();
            counts.insert(orbit, (pieces.len() as u64, homes.len() as u64));
            for (number, at) in homes {
                let Some(work): Option<&mut Work> = works.get_mut(&number) else { continue };
                *work.home.entry(orbit).or_insert(0) += 1;
                if work.factors[at].contains(&orbit) { work.credits.insert(at); }
            }
        }
        Ok(Walk { works, undone, orbits: counts })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_kernel::Kernel;

    /// The numbers of the pieces here are those of the program's positions: the two buffers of each orbit are in that orbit.
    #[test]
    fn a_piece_is_in_the_orbit_of_its_buffer() {
        let kernel = Kernel::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let model = Model::load().unwrap();
        for orbit in 0..35 {
            for buffer in kernel.orbit_buffers(orbit).unwrap() {
                assert_eq!(model.orbit(buffer as i64), Some(orbit));
            }
        }
        assert_eq!([-1, i64::MAX].map(|piece| model.orbit(piece)), [None; 2]);
    }
}
