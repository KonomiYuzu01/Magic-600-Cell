//! The separate reader for 0.4 addresses (`incidence-address-v1`, `notation.md` 4.3).
//!
//! Its names are computed directly from the retained model as `work/experiments/magic600-04/mathematical_names.py`
//! computes them, in exact arithmetic without floats or file I/O, once on the first lookup and not at startup.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::sync::atomic::Ordering;

use c600_jumble::model::{CELL_SLOTS, POLES};
use c600_jumble::q5::Q5;

use crate::read::{header, Kind, MAX_NAME_BYTES};
use crate::{fail, sorted, Names, NamesError, Object};

/// The 0.4 naming edition (`work/experiments/magic600-04/mathematical_names.py`).
pub const OLD_EDITION: &str = "incidence-address-v1";

/// Greek letters appended to coarse structure classes with more than one orbit (`mathematical_names.py`).
const STRUCTURE_SYMBOLS: [char; 24] = [
    'α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'ι', 'κ', 'λ', 'μ', 'ν', 'ξ', 'ο', 'π', 'ρ', 'σ', 'τ', 'υ', 'φ', 'χ',
    'ψ', 'ω',
];

/// Why a text is not read as a 0.4 (`incidence-address-v1`) address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OldAddressRefusal {
    Empty,
    TooLong,
    ControlChar,
    AddressParts,
    AddressKind,
    OtherEdition(String),
    OtherModel,
    WitnessParts,
    UnknownPole,
    UnknownWitness,
    Table(NamesError),
}

impl fmt::Display for OldAddressRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            OldAddressRefusal::Empty => "nothing is typed",
            OldAddressRefusal::TooLong => "the text is longer than any address",
            OldAddressRefusal::ControlChar => "only printable characters",
            OldAddressRefusal::AddressParts => "an address has four parts",
            OldAddressRefusal::AddressKind => "unknown kind of address",
            OldAddressRefusal::OtherEdition(edition) => return write!(f, "another naming edition: {edition}"),
            OldAddressRefusal::OtherModel => "another model",
            OldAddressRefusal::WitnessParts => "a 0.4 address needs a cell pole, a structure class and a region word",
            OldAddressRefusal::UnknownPole => "unknown cell pole in 0.4 address",
            OldAddressRefusal::UnknownWitness => "unknown structure class or region word in 0.4 address",
            OldAddressRefusal::Table(error) => return error.fmt(f),
        };
        f.write_str(text)
    }
}

impl std::error::Error for OldAddressRefusal {}

/// The lazily computed 0.4 lookup tables (600 poles and 433 base-cell region addresses).
pub(crate) struct OldAddresses {
    cell_addresses: HashMap<String, usize>,
    address_regions: HashMap<(String, String), usize>,
}

impl OldAddresses {
    /// An estimate of the heap bytes that the tables own, from the capacities of the maps and of their keys.
    pub(crate) fn heap_bytes(&self) -> usize {
        let cell_buckets = self.cell_addresses.capacity() * (std::mem::size_of::<(String, usize)>() + 1);
        let cell_strings: usize = self.cell_addresses.keys().map(String::capacity).sum();
        let region_buckets = self.address_regions.capacity() * (std::mem::size_of::<((String, String), usize)>() + 1);
        let region_strings: usize = self.address_regions.keys().map(|(a, b)| a.capacity() + b.capacity()).sum();
        cell_buckets + cell_strings + region_buckets + region_strings
    }
}

/// 0.4 pole coordinate spelling (`φ−1`, `−(φ−1)`, `−(φ+2)`, etc., matching `mathematical_names.py`).
fn old_coordinate(x: &Q5) -> Option<String> {
    const VALUES: [(i64, i64, i64, &str); 8] = [
        (0, 0, 1, "0"),
        (-1, 1, 2, "φ−1"),
        (1, 0, 1, "1"),
        (1, 1, 2, "φ"),
        (3, 1, 2, "φ²"),
        (1, 1, 1, "2φ"),
        (5, 1, 2, "φ+2"),
        (2, 1, 1, "φ³"),
    ];
    let negative = x.sign() < 0;
    let size = if negative { x.neg() } else { x.clone() };
    let (.., text) = VALUES.iter().find(|&&(a, b, d, _)| Q5::of(a, b, d) == size)?;
    Some(match (negative, text.contains('+') || text.contains('−')) {
        (false, _) => (*text).to_owned(),
        (true, false) => format!("−{text}"),
        (true, true) => format!("−({text})"),
    })
}

fn compact_pole(pole: &[Q5]) -> Option<String> {
    let coords: Option<Vec<String>> = pole.iter().map(old_coordinate).collect();
    Some(format!("⟨{}⟩", coords?.join(",")))
}

fn invert_perm(perm: &[u16]) -> Result<Vec<u16>, NamesError> {
    let mut inv = vec![u16::MAX; perm.len()];
    for (i, &p) in perm.iter().enumerate() {
        let slot = inv.get_mut(usize::from(p)).ok_or_else(|| NamesError("a permutation is out of range".to_owned()))?;
        if *slot != u16::MAX {
            return fail("a permutation is not bijective");
        }
        *slot = i as u16;
    }
    Ok(inv)
}

type Pair = (Vec<u16>, Vec<u16>);

fn map_sorted(perm: &[u16], cells: &[u16]) -> Vec<u16> {
    sorted(cells.iter().map(|&c| perm[usize::from(c)]).collect())
}

impl OldAddresses {
    pub(crate) fn build(names: &Names) -> Result<OldAddresses, NamesError> {
        let model = &names.exact.model;

        // 1. Compact poles for all 600 cells.
        let mut cell_addresses = HashMap::with_capacity(POLES);
        for (cell, pole) in model.poles.iter().enumerate() {
            let text = compact_pole(pole).ok_or_else(|| NamesError("a cell pole is not a supported 0.4 form".to_owned()))?;
            if cell_addresses.insert(text, cell).is_some() {
                return fail("two cell poles share a 0.4 address");
            }
        }

        // 2. Inverse frame permutations and the 12-element cap stabilizer of cell 0.
        let inverse_frames: Vec<Vec<u16>> =
            model.frameperms.iter().map(|perm| invert_perm(perm)).collect::<Result<_, _>>()?;
        let identity: Vec<u16> = (0..POLES as u16).collect();
        let mut rotations = vec![identity.clone()];
        let mut known = BTreeSet::from([identity]);
        let mut head = 0;
        while head < rotations.len() {
            let current = rotations[head].clone();
            head += 1;
            for gen in &model.rotperms[..2] {
                let candidate: Vec<u16> = current.iter().map(|&c| gen[usize::from(c)]).collect();
                if known.insert(candidate.clone()) {
                    rotations.push(candidate);
                    if rotations.len() > 12 {
                        return fail("cap stabilizer exceeds twelve proper rotations");
                    }
                }
            }
        }
        if rotations.len() != 12 || rotations.iter().any(|r| r[0] != 0) {
            return fail("cap stabilizer is not the expected tetrahedral group");
        }

        // 3. Base-cell region incidence pairs and canonical incidence signatures.
        let mut base_pairs: Vec<Pair> = Vec::with_capacity(CELL_SLOTS);
        let mut base_lookup: HashMap<Pair, usize> = HashMap::with_capacity(CELL_SLOTS);
        let mut signatures: Vec<Pair> = Vec::with_capacity(CELL_SLOTS);
        let mut regions: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
        let mut signature_orbits: BTreeMap<Pair, BTreeSet<Option<usize>>> = BTreeMap::new();

        for region in 0..CELL_SLOTS {
            let position = model.slot_piece[region] as usize;
            let host = sorted(model.hosts(position).to_vec());
            let caps = sorted(model.signature(position).to_vec());
            let pair = (host.clone(), caps.clone());
            if base_lookup.insert(pair.clone(), region).is_some() {
                return fail("two base regions share one incidence pair");
            }
            base_pairs.push(pair);

            let mut best: Option<Pair> = None;
            for &anchor in &host {
                let inv = &inverse_frames[usize::from(anchor)];
                let local_host: Vec<u16> = host.iter().map(|&c| inv[usize::from(c)]).collect();
                let local_caps: Vec<u16> = caps.iter().map(|&c| inv[usize::from(c)]).collect();
                for rot in &rotations {
                    let cand = (map_sorted(rot, &local_host), map_sorted(rot, &local_caps));
                    if best.as_ref().is_none_or(|b| cand < *b) {
                        best = Some(cand);
                    }
                }
            }
            let signature = best.ok_or_else(|| NamesError("a base region has no hosting cell".to_owned()))?;
            let orbit = usize::try_from(model.orbit_id[position]).ok();
            signatures.push(signature.clone());
            regions.entry(orbit).or_default().push(region);
            signature_orbits.entry(signature).or_default().insert(orbit);
        }

        if signature_orbits.len() != 36
            || signature_orbits.values().any(|s| s.len() != 1)
            || regions.values().any(|rows| rows.iter().any(|&r| signatures[r] != signatures[rows[0]]))
        {
            return fail("incidence signatures do not classify 35 moving orbits and fixed centres");
        }

        // 4. Orbit structure class short names (with α, β, ... for coarse collisions).
        let progress = names
            .kernel
            .progress(&names.kernel.solved())
            .map_err(|e| NamesError(format!("cannot read orbit census: {e}")))?;
        let mut short_names: BTreeMap<Option<usize>, String> = BTreeMap::new();
        let mut coarse_groups: BTreeMap<(usize, usize, String), Vec<usize>> = BTreeMap::new();
        for (&orbit, rows) in &regions {
            let Some(o) = orbit else {
                short_names.insert(None, "Center".to_owned());
                continue;
            };
            let row = progress.rows.get(o).ok_or_else(|| NamesError("orbit missing from census".to_owned()))?;
            let group = match row.orientation.as_str() {
                "trivial" => "1",
                "C2" => "C2",
                "C5" => "C5",
                "D5 (order 10)" => "D5",
                "A5 (order 60)" => "A5",
                other => return fail(format!("unknown orientation group in census: {other}")),
            };
            let piece = model.slot_piece[rows[0]] as usize;
            let count = model.hosts(piece).len();
            let caps = model.signature(piece).len();
            short_names.insert(Some(o), format!("{count}S·{caps}C·{group}"));
            coarse_groups.entry((count, caps, row.orientation.clone())).or_default().push(o);
        }
        for mut orbits in coarse_groups.into_values() {
            if orbits.len() > 1 {
                orbits.sort_by(|&a, &b| signatures[regions[&Some(a)][0]].cmp(&signatures[regions[&Some(b)][0]]));
                if orbits.len() > STRUCTURE_SYMBOLS.len() {
                    return fail("too many orbits share one coarse structure class");
                }
                for (symbol, o) in STRUCTURE_SYMBOLS.into_iter().zip(orbits) {
                    if let Some(short) = short_names.get_mut(&Some(o)) {
                        short.push('·');
                        short.push(symbol);
                    }
                }
            }
        }
        if short_names.values().collect::<BTreeSet<_>>().len() != 36 {
            return fail("0.4 orbit structure classes are ambiguous");
        }

        // 5. Shortlex H / T / T^-1 region addresses per anchored component.
        let inv_t = invert_perm(&model.rotperms[1])?;
        let gens: [(&str, &[u16]); 3] = [("H", &model.rotperms[0]), ("T", &model.rotperms[1]), ("T^-1", &inv_t)];
        let mut maps: Vec<(&str, Vec<usize>)> = Vec::with_capacity(3);
        for (symbol, perm) in gens {
            let mut mapped = Vec::with_capacity(CELL_SLOTS);
            for pair in &base_pairs {
                let image = (map_sorted(perm, &pair.0), map_sorted(perm, &pair.1));
                let target = *base_lookup
                    .get(&image)
                    .ok_or_else(|| NamesError("address generator leaves the base regions".to_owned()))?;
                mapped.push(target);
            }
            if mapped.iter().copied().collect::<BTreeSet<_>>().len() != CELL_SLOTS {
                return fail("address generator does not permute all reference regions");
            }
            maps.push((symbol, mapped));
        }

        let mut address_regions = HashMap::with_capacity(CELL_SLOTS);
        for (orbit, members) in &regions {
            let mut remaining: BTreeSet<usize> = members.iter().copied().collect();
            let mut components: Vec<Vec<(usize, Vec<&'static str>)>> = Vec::new();
            while !remaining.is_empty() {
                let rep = *remaining.iter().min_by(|&&a, &&b| base_pairs[a].cmp(&base_pairs[b])).unwrap();
                let mut queue = VecDeque::from([rep]);
                let mut words: BTreeMap<usize, Vec<&'static str>> = BTreeMap::from([(rep, Vec::new())]);
                while let Some(region) = queue.pop_front() {
                    let word = words[&region].clone();
                    for &(symbol, ref perm) in &maps {
                        let target = perm[region];
                        if !words.contains_key(&target) {
                            let mut next = word.clone();
                            next.push(symbol);
                            words.insert(target, next);
                            queue.push_back(target);
                        }
                    }
                }
                if words.keys().any(|r| !remaining.contains(r)) {
                    return fail("anchored rotations disagree with structure classes");
                }
                for &r in words.keys() {
                    remaining.remove(&r);
                }
                components.push(words.into_iter().collect());
            }

            let structure_class = &short_names[orbit];
            let multi = components.len() > 1;
            for (index, entries) in components.into_iter().enumerate() {
                for (region, word) in entries {
                    let mut text = if word.is_empty() { "e".to_owned() } else { word.join(" ") };
                    if multi {
                        text = format!("u{index}: {text}");
                    }
                    if address_regions.insert((structure_class.clone(), text), region).is_some() {
                        return fail("0.4 region address is ambiguous");
                    }
                }
            }
        }
        if address_regions.len() != CELL_SLOTS {
            return fail("0.4 addresses do not cover all 433 reference regions");
        }
        Ok(OldAddresses { cell_addresses, address_regions })
    }
}

impl Names {
    /// Reads an address of 0.4 (`incidence-address-v1`, `notation.md` 4.3) back to its object.
    ///
    /// The 0.4 address tables are computed once on the first lookup that reaches witness resolution, never at
    /// [`Names::new`]. Modern (`corner-letters-v1`) addresses and all other editions are refused with
    /// [`OldAddressRefusal::OtherEdition`].
    pub fn read_old_address(&self, text: &str) -> Result<Object, OldAddressRefusal> {
        if text.len() > MAX_NAME_BYTES {
            return Err(OldAddressRefusal::TooLong);
        }
        let text = text.trim_matches([' ', '\t']);
        if text.is_empty() {
            return Err(OldAddressRefusal::Empty);
        }
        // The header first: another edition writes its payload by its own rules.
        let kind = match header(text) {
            Some((None, _)) => return Err(OldAddressRefusal::AddressKind),
            Some((_, edition)) if edition != OLD_EDITION && !edition.chars().any(char::is_control) => {
                return Err(OldAddressRefusal::OtherEdition(edition.to_owned()));
            }
            named => named.and_then(|(kind, _)| kind),
        };
        if text.chars().any(char::is_control) {
            return Err(OldAddressRefusal::ControlChar);
        }
        let fields: Vec<&str> = text.split('|').collect();
        let &[_, _, model, payload] = fields.as_slice() else {
            return Err(OldAddressRefusal::AddressParts);
        };
        let kind = kind.ok_or(OldAddressRefusal::AddressKind)?;
        if model != self.model_id() {
            return Err(OldAddressRefusal::OtherModel);
        }
        let parts: Vec<&str> = payload.split(" / ").collect();
        let &[pole, structure_class, region_word] = parts.as_slice() else {
            return Err(OldAddressRefusal::WitnessParts);
        };
        let tables = self
            .old_addresses
            .get_or_init(|| {
                self.old_builds.fetch_add(1, Ordering::Relaxed);
                OldAddresses::build(self)
            })
            .as_ref()
            .map_err(|e| OldAddressRefusal::Table(e.clone()))?;
        let &cell = tables.cell_addresses.get(pole).ok_or(OldAddressRefusal::UnknownPole)?;
        // Match `mathematical_names.py._parse_address`: normalize display `T⁻¹` tokens to the shortlex `T^-1` key.
        let normalized: String = region_word
            .split(' ')
            .map(|token| if token == "T⁻¹" { "T^-1" } else { token })
            .collect::<Vec<_>>()
            .join(" ");
        let &region = tables
            .address_regions
            .get(&(structure_class.to_owned(), normalized))
            .ok_or(OldAddressRefusal::UnknownWitness)?;
        let slot = cell * CELL_SLOTS + region;
        let place = self.exact.model.slot_piece[slot] as usize;
        Ok(match kind {
            Kind::Slot => Object::Slot(slot),
            Kind::Position => Object::Position(place),
            Kind::Piece => Object::Piece(place),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use c600_jumble::Context;
    use c600_kernel::Kernel;

    use super::*;

    #[test]
    fn old_address_tables_build_lazily_on_first_use() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("assets");
        let kernel = Arc::new(Kernel::load(&assets).expect("kernel loads"));
        let exact = Arc::new(Context::load(&assets).expect("exact model loads"));
        let names = Names::new(kernel, exact).expect("names build");

        // Not built at startup.
        assert!(names.old_addresses.get().is_none());

        // Refusing another edition or wrong model does not trigger building the 0.4 tables.
        let modern = names.copy(Object::Position(1000), crate::CopyForm::Typed).unwrap();
        assert_eq!(names.read_old_address(&modern), Err(OldAddressRefusal::OtherEdition("corner-letters-v1".into())));
        assert!(names.old_addresses.get().is_none());

        // First real 0.4 lookup builds the tables once and resolves position 1000.
        let addr_04 = format!(
            "Magic600.Position|incidence-address-v1|{}|⟨φ³,0,−(φ−1),−φ⟩ / 2S·16C·1 / u1: T⁻¹ H T",
            names.model_id()
        );
        assert_eq!(names.read_old_address(&addr_04), Ok(Object::Position(1000)));
        assert!(names.old_addresses.get().is_some());
    }
}
