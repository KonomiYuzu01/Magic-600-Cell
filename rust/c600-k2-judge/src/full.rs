//! Read the authenticated source/destination arrays, independently of the
//! kernel's engine, effect cache, derive, replay and snapshot digest.
use super::*;
use c600_kernel::{
    archive::{read_npy, Zip},
    GENERATORS, SLOTS,
};

pub(crate) struct Full {
    offsets: Vec<i32>,
    sources: Vec<i32>,
    destinations: Vec<i32>,
    orbit: Vec<usize>,
    pieces: Vec<i32>,
}

impl Full {
    pub fn load(assets: &Path, kernel: &Kernel) -> Result<Self> {
        Self::read(assets, kernel).map_err(|fault| model::unread(fault.detail))
    }

    fn read(assets: &Path, kernel: &Kernel) -> Result<Self> {
        let files = c600_kernel::verify_assets(assets, &["primitives.npz", "model.npz"]).map_err(engine)?;
        ensure(files.model_id == kernel.identity().model_id, "different primitive model")?;
        let read = |file: &str, member: &str| -> Result<Vec<i32>> {
            let zip = Zip::parse(&files.files[file]).map_err(engine)?;
            let bytes = zip.read(member, 1 << 30).map_err(engine)?;
            Ok(read_npy(&bytes).map_err(engine)?.values)
        };
        let offsets = read("primitives.npz", "offsets.npy")?;
        let sources = read("primitives.npz", "src.npy")?;
        let destinations = read("primitives.npz", "dst.npy")?;
        let pieces = read("model.npz", "slot_piece.npy")?;
        let orbits = read("model.npz", "orbit_id.npy")?;
        // Kernel::load has checked the bounds and permutations of these same arrays.
        ensure(
            offsets.len() == GENERATORS + 1 && pieces.len() == SLOTS && sources.len() == destinations.len(),
            "primitive arrays",
        )?;
        let orbit = pieces.iter().map(|&p| orbits[p as usize] as usize).collect();
        Ok(Self { offsets, sources, destinations, orbit, pieces })
    }

    /// Position, irrespective of orientation. Both the labels and slot owners are zero based.
    pub fn home(&self, labels: &[i32], piece: i64) -> bool {
        self.pieces.iter().enumerate().all(|(d,&p)| i64::from(p) != piece || self.pieces[labels[d] as usize] == p)
    }

    /// What a word puts at each slot, by the slot that it came from.
    pub fn net(&self, letters: &[i32]) -> Result<Vec<i32>> {
        let mut net = (0..SLOTS as i32).collect::<Vec<_>>();
        self.apply(&mut net, letters, &[], false)?;
        Ok(net)
    }

    /// The slots that a letter moves.
    pub fn moved(&self, letter: usize) -> impl Iterator<Item = usize> + '_ {
        let own = self.offsets[letter - 1] as usize..self.offsets[letter] as usize;
        self.sources[own.clone()].iter().zip(&self.destinations[own]).filter(|(a, b)| a != b).map(|(_, &d)| d as usize)
    }

    /// The orbit and the piece that a slot belongs to. The fixed centres have an orbit beyond the moving ones.
    pub fn owner(&self, slot: usize) -> (usize, i32) {
        (self.orbit[slot], self.pieces[slot])
    }

    /// The stickers that a closed lock holds while `labels` stand ([`Layers::held`]).
    pub fn held(&self, labels: &[i32], layers: &Layers, own: &[usize]) -> Result<Vec<bool>> {
        let piece = |label: usize| self.pieces[label] as usize;
        layers.held(own, SLOTS, |slot| self.orbit[slot], |slot| Some(piece(slot)), |slot| piece(labels[slot] as usize))
    }

    /// Turns `labels`, and proves that no sticker moves that stood on one of the slots `held` before: at the end, and
    /// under Strict by any letter.
    pub fn apply(&self, labels: &mut [i32], letters: &[i32], held: &[bool], strict: bool) -> Result<usize> {
        let locked = |slot: usize| held.get(slot) == Some(&true);
        ensure(letters.iter().all(|m| (1..=GENERATORS).contains(&(m.unsigned_abs() as usize))), "invalid turn")?;
        // A single letter already has its complete support. Avoid building a dense identity map for
        // every step of a long partial undo. Copy all sources before writing any destination.
        if let &[letter] = letters {
            let i = letter.unsigned_abs() as usize;
            let range = self.offsets[i - 1] as usize..self.offsets[i] as usize;
            let (a,b) = (&self.sources[range.clone()], &self.destinations[range]);
            let (from,to) = if letter > 0 { (a,b) } else { (b,a) };
            let mut old = Vec::with_capacity(from.len());
            for (&s,&d) in from.iter().zip(to) {
                ensure(!strict && s==d || !locked(s as usize), if strict { "protected prefix" } else { "protected net" })?;
                old.push(labels[s as usize]);
            }
            for (&d,label) in to.iter().zip(old) { labels[d as usize] = label; }
            return Ok(from.iter().zip(to).filter(|(a,b)| a != b).count())
        }
        let mut old = Vec::new();
        let mut net: Vec<i32> = (0..SLOTS as i32).collect();
        for &letter in letters {
            let i = letter.unsigned_abs() as usize;
            let range = self.offsets[i - 1] as usize..self.offsets[i] as usize;
            let (a, b) = (&self.sources[range.clone()], &self.destinations[range]);
            let (from, to) = if letter > 0 { (a, b) } else { (b, a) };
            if strict && !held.is_empty() {
                ensure(!from.iter().any(|&s| locked(s as usize)), "protected prefix")?;
            }
            old.clear();
            old.extend(from.iter().map(|&s| net[s as usize]));
            for (&d, &source) in to.iter().zip(&old) {
                net[d as usize] = source;
            }
        }
        // net[d] names the original source of the sticker now at d. Read
        // every source before assigning any destination, including on undo.
        old.clear();
        old.extend_from_slice(labels);
        let mut moved = 0;
        for (d, &source) in net.iter().enumerate() {
            if d != source as usize {
                ensure(!locked(d), "protected net")?;
                labels[d] = old[source as usize];
                moved += 1;
            }
        }
        Ok(moved)
    }
}

pub(crate) fn letters(kernel: &Kernel, action: &Value) -> Result<Vec<i32>> {
    let recipe = kernel.recipe(field(action, "recipe")?).map_err(engine)?;
    kernel.letters(&recipe).map_err(engine)
}

pub(crate) fn labels_hash(labels: &[i32]) -> String {
    let bytes: Vec<_> = labels.iter().flat_map(|n| n.to_le_bytes()).collect();
    sha256_hex(&bytes)
}
