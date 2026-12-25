//! EJ expert-unit start states and hidden states: word search (`c600-k2-fixtures words`),
//! `ej_words.json` reader, and exact census / T15-01 checks.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_jumble::model::NP;
use c600_jumble::q5::{matmul, transpose, Mat4};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use crate::heights::{heights_json, max_height, parse_heights, LeftHeights};
use crate::mt19937::Mt19937;

pub const EJ_TASKS: [&str; 12] =
    ["EJ4", "EJ4-h1", "EJ4-h2", "EJ4-h3", "EJ6", "EJ6-h1", "EJ6-h2", "EJ6-h3", "EJ8", "EJ8-h1", "EJ8-h2", "EJ8-h3"];
pub const WORDS_FORMAT: &str = "m600-k2-ej-words/1";

const CAPS: usize = 600;
const SCRAMBLE_LEN: usize = 500;
const HIDDEN_SEED_START: u64 = 7401;
const HIDDEN_SEED_LIMIT: u64 = 120;
const EJ8_BASE_RECORDS: usize = 723;
const EJ8_TAIL: [[usize; 2]; 4] = [[433, 12], [593, 58], [501, 22], [593, 12]];
const T723_DIGEST: &str = "bd0cbd3337ef16085cba3498916b3c683f04735b5cc3737012c6414af422f7d7";
const EJ8_BASE_DIGEST: &str = "c4277e602ebcb90092e280382e3bebfba4c249bb2a03fc630cab9aa1bd493ff5";

/// Canonical SHA-256 of the complete `ej_words.json` manifest (canonical JSON bytes without trailing newline).
pub const PINNED_MANIFEST_SHA256: &str = "0dcea4208b8b6a4f3ba97c12b35caf0eac1ed3e84f67cb3de07670f3da5ecf4e";

pub struct PinnedEj {
    pub name: &'static str,
    pub height: i64,
    pub hidden: bool,
    pub seed: u64,
    pub word_len: usize,
    pub word_sha256: &'static str,
    pub state_digest: &'static str,
}

/// Independently pinned metadata and canonical word/state digests for all twelve EJ start states.
pub const PINNED_EJ: [PinnedEj; 12] = [
    PinnedEj {
        name: "EJ4",
        height: 4,
        hidden: false,
        seed: 7301,
        word_len: 500,
        word_sha256: "8f060ae434e66be911ee8bedc807f0723da7871d8b46536c5d37fbd81cd33344",
        state_digest: "652563292a056cc109a3a1bc856d8c36a2fec8c49b168fed0297e22ebccf04e8",
    },
    PinnedEj {
        name: "EJ4-h1",
        height: 4,
        hidden: true,
        seed: 7401,
        word_len: 500,
        word_sha256: "42f8f67cb2cb807a234e57eaf6ac6f5d4a4e1b1da9ca252d8de8637ef113ab30",
        state_digest: "049f50254be7d7341da1f0afdb429a261165f0a97cf29266e5919a5e93dc0658",
    },
    PinnedEj {
        name: "EJ4-h2",
        height: 4,
        hidden: true,
        seed: 7402,
        word_len: 500,
        word_sha256: "6e1b8696e6e061c1dab6eed05d572d0243343cd377cbd4be40211d4835772dc8",
        state_digest: "2af2c9d20ef2598833a7a481fa2c7af4dff5571e81b343d400c000453ce6dc55",
    },
    PinnedEj {
        name: "EJ4-h3",
        height: 4,
        hidden: true,
        seed: 7403,
        word_len: 500,
        word_sha256: "b545329206b6bc10d8c46225d0ec0f55128db0421bc1f692b6ac4e5f63e9e3cf",
        state_digest: "0336b02646ba4766f80fd8c887c6152b201aef5ea953c53c97fc9897f93fbf4d",
    },
    PinnedEj {
        name: "EJ6",
        height: 6,
        hidden: false,
        seed: 7303,
        word_len: 500,
        word_sha256: "9c553c2e85d917277652ffe929cef97899404c68e09c56bf1b781b62d2b65589",
        state_digest: "57279c4278f546588574a454375091aedb32a672393acd8119beb86cd0172cc1",
    },
    PinnedEj {
        name: "EJ6-h1",
        height: 6,
        hidden: true,
        seed: 7404,
        word_len: 500,
        word_sha256: "5b273f76eb7085a47e9160ab0d0e060ae5f5a042f8cb2897287f35b7d2a7c2cb",
        state_digest: "35ad5ff6d5c4decad0a8ef274355c833129c08e158c8276dad4d9c2fb4243394",
    },
    PinnedEj {
        name: "EJ6-h2",
        height: 6,
        hidden: true,
        seed: 7449,
        word_len: 500,
        word_sha256: "fa6d783f9c91b5a46dc8e2ff3119642647cc039d3ae14418ef7c17a022bbc43a",
        state_digest: "fb5df3f77ea9e9f6c74b84c72b10e9e3cceb5e8c1b62b1585a58e00b73d63615",
    },
    PinnedEj {
        name: "EJ6-h3",
        height: 6,
        hidden: true,
        seed: 7460,
        word_len: 500,
        word_sha256: "5dd296714b1274c27f93b86557e126e645bd261cb28feb2d169791c4215a0f3f",
        state_digest: "0e5bf59ffbf04944c4e62f5d33431de9b0d960948a2e3a5d44ce1a8a9c265d92",
    },
    PinnedEj {
        name: "EJ8",
        height: 8,
        hidden: false,
        seed: 7501,
        word_len: 1227,
        word_sha256: "b36c882d30a8344263bd0a80537f2645ed28d2371f0de1256d44ecf1b813bed2",
        state_digest: "9083c3c341384cbcb87f24616da6ccb89442217b68385a129c556c2c4906a43c",
    },
    PinnedEj {
        name: "EJ8-h1",
        height: 8,
        hidden: true,
        seed: 7502,
        word_len: 1227,
        word_sha256: "3e0fe3c6e0d5158e0240fb60188f2cdf3bae1f4bfcfd18df8050f4ced38404a6",
        state_digest: "e0a23a5bdb3d131bdbd5fc586e8ec250d632c0cd2d0ac744e1a372c0ba570fe9",
    },
    PinnedEj {
        name: "EJ8-h2",
        height: 8,
        hidden: true,
        seed: 7503,
        word_len: 1227,
        word_sha256: "0ee3707aa4f7754b5439bce6d51e3c35055e3266a09cf7123783c3c94a3c1983",
        state_digest: "d164a39278f558c358708c5c7a4e0e75a5eaebe874ae5478aa9fcbcccb4c5942",
    },
    PinnedEj {
        name: "EJ8-h3",
        height: 8,
        hidden: true,
        seed: 7504,
        word_len: 1227,
        word_sha256: "2ee74a22e86519bc113c61f88d505573b7481f8c30143ab192c15f3435a8917e",
        state_digest: "90c929241b7e0c18b85ee9a41eb31a01e64cce391e9fba72d821b2d4d1d0cdfb",
    },
];

/// One state entry loaded and verified from `ej_words.json`.
pub struct EjWordEntry {
    pub name: &'static str,
    pub height: i64,
    pub word: Vec<[u32; 2]>,
    pub off: usize,
    pub heights: BTreeMap<i64, usize>,
    pub state_digest: String,
}

/// Lazy cache of individual transported menu twists `(cap, item) -> Twist`.
struct TwistCache {
    twists: HashMap<(usize, usize), Twist>,
}

impl TwistCache {
    fn new() -> Self {
        Self { twists: HashMap::new() }
    }

    fn get(&mut self, exact: &Exact, menu: &Menu, cap: usize, item: usize) -> Result<&Twist, String> {
        if !self.twists.contains_key(&(cap, item)) {
            let f = exact.kplus.matrix(exact.kplus.frame_idx[cap], &exact.model);
            let ft = transpose(f);
            let m = &menu.items[item].1;
            let twist = Twist::new(exact, cap, matmul(&matmul(f, m), &ft))
                .map_err(|error| format!("cap {cap} item {item}: {error:?}"))?;
            self.twists.insert((cap, item), twist);
        }
        Ok(&self.twists[&(cap, item)])
    }
}

/// Menu items outside `stab0` (the non-retained jumble items), in menu order, matching `restore.py::jumble_items`.
pub fn jumble_items(exact: &Exact, menu: &Menu) -> Vec<usize> {
    let stab: Vec<&Mat4> = exact.kplus.stab0.iter().map(|&s| exact.kplus.matrix(s, &exact.model)).collect();
    menu.items.iter().enumerate().filter(|(_, (_, m))| !stab.contains(&m)).map(|(i, _)| i).collect()
}

pub fn load_menu_file(exact: &Exact, menu_file: &Path) -> Result<(Arc<Menu>, Value), String> {
    let bytes = std::fs::read(menu_file).map_err(|error| format!("the twist menu file: {error}"))?;
    let file = json::parse(&bytes).map_err(|error| format!("the twist menu file is not JSON: {error:?}"))?;
    let record = file.get("menu").ok_or("the twist menu file has no `menu` record")?;
    let menu = Arc::new(Menu::from_record(exact, record)?);
    Ok((menu, file))
}

struct ScrambleResult {
    word: Vec<[usize; 2]>,
    off: usize,
    heights: BTreeMap<i64, usize>,
    digest: String,
    checkpoints: BTreeMap<usize, (usize, BTreeMap<i64, usize>)>,
}

fn run_scramble(
    exact: &Exact,
    menu: &Arc<Menu>,
    j_items: &[usize],
    cache: &mut TwistCache,
    lh: &mut LeftHeights,
    seed: u64,
    count: usize,
    checkpoints: &[usize],
) -> Result<ScrambleResult, String> {
    let mut rng = Mt19937::seed_u64(seed);
    let mut state = State::new(Some(menu.clone()));
    let mut word = Vec::with_capacity(count);
    let mut cp_out = BTreeMap::new();
    while word.len() < count {
        let (cap, item) = rng.draw_scramble(j_items);
        let twist = cache.get(exact, menu, cap, item)?;
        let outcome =
            state.apply(exact, twist, None, &[]).map_err(|error| format!("a start word: apply failed: {error}"))?;
        if outcome.status == Status::Admissible {
            word.push([cap, item]);
            if checkpoints.contains(&word.len()) {
                let hist = lh.histogram(&state)?;
                cp_out.insert(word.len(), (state.off_lattice_count(), hist));
            }
        }
    }
    let heights = match cp_out.get(&count) {
        Some((_, hist)) => hist.clone(),
        None => lh.histogram(&state)?,
    };
    let off = state.off_lattice_count();
    let digest = state.digest(exact);
    Ok(ScrambleResult { word, off, heights, digest, checkpoints: cp_out })
}

fn check_histogram(
    label: &str,
    got_off: usize,
    got_heights: &BTreeMap<i64, usize>,
    want_off: usize,
    want_heights: &[(i64, usize)],
) -> Result<(), String> {
    let want: BTreeMap<i64, usize> = want_heights.iter().copied().collect();
    if got_off != want_off || got_heights != &want {
        return Err(format!(
            "{label} disagrees with record: expected off={want_off} heights={want:?}, got off={got_off} heights={got_heights:?}"
        ));
    }
    Ok(())
}

fn build_ej8_base(
    exact: &Exact,
    menu: &Arc<Menu>,
    menu_file_json: &Value,
    cache: &mut TwistCache,
    lh: &mut LeftHeights,
) -> Result<(State, Vec<[usize; 2]>, BTreeMap<i64, usize>), String> {
    let records = menu_file_json
        .get("journal")
        .and_then(|j| j.get("records"))
        .and_then(Value::as_array)
        .filter(|r| r.len() >= EJ8_BASE_RECORDS)
        .ok_or("the twist menu file lacks 723 journal records")?;
    let mut state = State::new(Some(menu.clone()));
    let mut word = Vec::with_capacity(EJ8_BASE_RECORDS + EJ8_TAIL.len());
    for (idx, rec) in records[..EJ8_BASE_RECORDS].iter().enumerate() {
        let turn = Twist::from_record(exact, rec).map_err(|error| format!("record {}: {error:?}", idx + 1))?;
        let twists = menu.for_cap(exact, turn.grip).map_err(|error| format!("cap {}: {error:?}", turn.grip))?;
        let item = twists
            .iter()
            .position(|candidate| candidate.matrix == turn.matrix)
            .ok_or_else(|| format!("record {} at cap {} not in pinned menu", idx + 1, turn.grip))?;
        let outcome = state
            .apply(exact, &twists[item], None, &[])
            .map_err(|error| format!("record {}: apply failed: {error}", idx + 1))?;
        if outcome.status != Status::Admissible {
            return Err(format!("record {} at cap {} was {:?}", idx + 1, turn.grip, outcome.status));
        }
        word.push([turn.grip, item]);
    }
    let t723_digest = state.digest(exact);
    if t723_digest != T723_DIGEST {
        return Err(format!("T723 digest disagrees with record: expected {T723_DIGEST}, got {t723_digest}"));
    }
    for [cap, item] in EJ8_TAIL {
        let twist = cache.get(exact, menu, cap, item)?;
        let outcome = state
            .apply(exact, twist, None, &[])
            .map_err(|error| format!("tail ({cap}, {item}): apply failed: {error}"))?;
        if outcome.status != Status::Admissible {
            return Err(format!("tail ({cap}, {item}) was {:?}", outcome.status));
        }
        word.push([cap, item]);
    }
    let base_digest = state.digest(exact);
    if base_digest != EJ8_BASE_DIGEST {
        return Err(format!(
            "EJ8 base (727 twists) digest disagrees with record: expected {EJ8_BASE_DIGEST}, got {base_digest}"
        ));
    }
    let hist = lh.histogram(&state)?;
    let off = state.off_lattice_count();
    check_histogram(
        "EJ8 base (727 twists)",
        off,
        &hist,
        NP - 56_457,
        &[(0, 56_457), (2, 116_435), (4, 4_143), (6, 78), (8, 7)],
    )?;
    Ok((state, word, hist))
}

fn run_ej8_extension(
    exact: &Exact,
    menu: &Arc<Menu>,
    j_items: &[usize],
    cache: &mut TwistCache,
    lh: &mut LeftHeights,
    base_state: &State,
    base_word: &[[usize; 2]],
    seed: u64,
    extra: usize,
) -> Result<(Vec<[usize; 2]>, usize, BTreeMap<i64, usize>, String), String> {
    let mut rng = Mt19937::seed_u64(seed);
    let mut state = base_state.clone();
    let mut backup = state.clone();
    let mut word = Vec::with_capacity(base_word.len() + extra);
    word.extend_from_slice(base_word);
    let mut kept = 0usize;
    while kept < extra {
        let (cap, item) = rng.draw_scramble(j_items);
        let twist = cache.get(exact, menu, cap, item)?;
        let outcome =
            state.apply(exact, twist, None, &[]).map_err(|error| format!("a start word: apply failed: {error}"))?;
        if outcome.status != Status::Admissible {
            continue;
        }
        if lh.has_height(&state, 8)? {
            word.push([cap, item]);
            kept += 1;
            backup = state.clone();
        } else {
            state = backup.clone();
        }
    }
    let hist = lh.histogram(&state)?;
    let off = state.off_lattice_count();
    let digest = state.digest(exact);
    if hist.get(&8).copied().unwrap_or(0) == 0 {
        return Err("a start word ended with no piece at height 8".to_owned());
    }
    Ok((word, off, hist, digest))
}

fn word_json(word: &[[usize; 2]]) -> Value {
    Value::Array(word.iter().map(|&[c, i]| Value::Array(vec![Value::Int(c as i64), Value::Int(i as i64)])).collect())
}

fn state_entry_json(
    name: &str,
    height: i64,
    hidden: bool,
    seed: u64,
    base: Value,
    rule: &str,
    word: &[[usize; 2]],
    off: usize,
    heights: &BTreeMap<i64, usize>,
    digest: &str,
) -> Value {
    let how =
        json::object([("seed", Value::Int(seed as i64)), ("base", base), ("rule", Value::String(rule.to_owned()))]);
    json::object([
        ("name", Value::String(name.to_owned())),
        ("height", Value::Int(height)),
        ("hidden", Value::Bool(hidden)),
        ("how", how),
        ("word", word_json(word)),
        ("off", Value::Int(off as i64)),
        ("heights", heights_json(heights)),
        ("state_digest", Value::String(digest.to_owned())),
    ])
}

fn write_log(log: &mut Option<File>, line: &str) -> Result<(), String> {
    if let Some(file) = log.as_mut() {
        writeln!(file, "{line}").map_err(|error| format!("writing private log: {error}"))?;
    }
    Ok(())
}

/// Finds and writes all twelve EJ words to `out` (subcommand `c600-k2-fixtures words`).
/// Private progress (hidden names, seeds, digests) is written only when `log_path` is provided.
pub fn generate_words(exact: &Exact, menu_file: &Path, out: &Path, log_path: Option<&Path>) -> Result<(), String> {
    let mut log = match log_path {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|error| format!("creating log directory: {error}"))?;
                }
            }
            Some(File::create(path).map_err(|error| format!("creating private log: {error}"))?)
        }
        None => None,
    };
    let (menu, menu_file_json) = load_menu_file(exact, menu_file)?;
    let j_items = jumble_items(exact, &menu);
    if j_items.len() != 48 {
        return Err(format!("expected 48 jumble items in menu {}, found {}", menu.name, j_items.len()));
    }
    let mut cache = TwistCache::new();
    let mut lh = LeftHeights::new()?;

    // 1. Census start states EJ4 (seed 7301) and EJ6 (seed 7303), verified at 250 and 500 twists.
    write_log(&mut log, "words: computing EJ4 (seed 7301, 500 twists)...")?;
    let ej4 = run_scramble(exact, &menu, &j_items, &mut cache, &mut lh, 7301, SCRAMBLE_LEN, &[250, 500])?;
    let (off250, h250) = &ej4.checkpoints[&250];
    check_histogram("seed 7301 at k=250", *off250, h250, 115_694, &[(0, 61_426), (2, 115_218), (4, 476)])?;
    check_histogram("seed 7301 at k=500", ej4.off, &ej4.heights, 122_499, &[(0, 54_621), (2, 121_744), (4, 755)])?;
    write_log(
        &mut log,
        &format!("words: EJ4 verified (off={}, heights={:?}, digest={})", ej4.off, ej4.heights, ej4.digest),
    )?;

    write_log(&mut log, "words: computing EJ6 (seed 7303, 500 twists)...")?;
    let ej6 = run_scramble(exact, &menu, &j_items, &mut cache, &mut lh, 7303, SCRAMBLE_LEN, &[250, 500])?;
    let (off250_6, h250_6) = &ej6.checkpoints[&250];
    check_histogram("seed 7303 at k=250", *off250_6, h250_6, 120_339, &[(0, 56_781), (2, 120_339)])?;
    check_histogram(
        "seed 7303 at k=500",
        ej6.off,
        &ej6.heights,
        120_259,
        &[(0, 56_861), (2, 119_983), (4, 189), (6, 87)],
    )?;
    write_log(
        &mut log,
        &format!("words: EJ6 verified (off={}, heights={:?}, digest={})", ej6.off, ej6.heights, ej6.digest),
    )?;

    // 2. Hidden height-4 and height-6 states from seeds 7401, 7402, ... (limit 120 seeds).
    let mut h4_hidden: Vec<(u64, ScrambleResult)> = Vec::new();
    let mut h6_hidden: Vec<(u64, ScrambleResult)> = Vec::new();
    let mut seeds_tried: Vec<Value> = Vec::new();
    for offset in 0..HIDDEN_SEED_LIMIT {
        if h4_hidden.len() == 3 && h6_hidden.len() == 3 {
            break;
        }
        let seed = HIDDEN_SEED_START + offset;
        let res = run_scramble(exact, &menu, &j_items, &mut cache, &mut lh, seed, SCRAMBLE_LEN, &[])?;
        let mx = max_height(&res.heights);
        let picked_as = if mx == 4 && h4_hidden.len() < 3 {
            Some(format!("EJ4-h{}", h4_hidden.len() + 1))
        } else if mx == 6 && h6_hidden.len() < 3 {
            Some(format!("EJ6-h{}", h6_hidden.len() + 1))
        } else {
            None
        };
        write_log(
            &mut log,
            &format!(
                "words: seed {seed}: off={}, max_height={mx}, heights={:?}, picked={picked_as:?}",
                res.off, res.heights
            ),
        )?;
        seeds_tried.push(json::object([
            ("seed", Value::Int(seed as i64)),
            ("off", Value::Int(res.off as i64)),
            ("max_height", Value::Int(mx)),
            ("heights", heights_json(&res.heights)),
            ("state_digest", Value::String(res.digest.clone())),
            ("picked_as", picked_as.as_ref().map_or(Value::Null, |s| Value::String(s.clone()))),
        ]));
        if mx == 4 && h4_hidden.len() < 3 {
            h4_hidden.push((seed, res));
        } else if mx == 6 && h6_hidden.len() < 3 {
            h6_hidden.push((seed, res));
        }
    }
    if h4_hidden.len() < 3 || h6_hidden.len() < 3 {
        return Err(format!(
            "exceeded {HIDDEN_SEED_LIMIT} candidate seeds: found {} height-4 and {} height-6 states",
            h4_hidden.len(),
            h6_hidden.len()
        ));
    }

    // 3. EJ8 and EJ8-h1..h3 from T15-01 base (727 twists) + 500 height-8-preserving random twists.
    write_log(&mut log, "words: building EJ8 base (723 fixture records + 4 tail letters)...")?;
    let (ej8_base_state, ej8_base_word, ej8_base_hist) =
        build_ej8_base(exact, &menu, &menu_file_json, &mut cache, &mut lh)?;
    let ej8_base_json = json::object([
        ("fixture", Value::String("wj-I_a.json".to_owned())),
        ("records", Value::Int(EJ8_BASE_RECORDS as i64)),
        ("tail", word_json(&EJ8_TAIL)),
        ("length", Value::Int(ej8_base_word.len() as i64)),
        ("state_digest", Value::String(EJ8_BASE_DIGEST.to_owned())),
        ("off", Value::Int((NP - 56_457) as i64)),
        ("heights", heights_json(&ej8_base_hist)),
    ]);

    let mut ej8_states = Vec::new();
    for (name, hidden, seed) in
        [("EJ8", false, 7501u64), ("EJ8-h1", true, 7502u64), ("EJ8-h2", true, 7503u64), ("EJ8-h3", true, 7504u64)]
    {
        write_log(&mut log, &format!("words: computing {name} (seed {seed}, 500 height-8-keeping twists)..."))?;
        let (word, off, hist, digest) = run_ej8_extension(
            exact,
            &menu,
            &j_items,
            &mut cache,
            &mut lh,
            &ej8_base_state,
            &ej8_base_word,
            seed,
            SCRAMBLE_LEN,
        )?;
        write_log(&mut log, &format!("words: {name} done (off={off}, heights={hist:?}, digest={digest})"))?;
        ej8_states.push(state_entry_json(
            name,
            8,
            hidden,
            seed,
            ej8_base_json.clone(),
            "T15-01 base (727 twists) + 500 admissible random I_a jumble twists, each kept only if at least one piece stays at height 8",
            &word,
            off,
            &hist,
            &digest,
        ));
    }

    // Assemble all 12 states in canonical order.
    let rule_census = "500 admissible random I_a jumble twists (restore.py/heights_k.py draw)";
    let rule_hidden = "500 admissible random I_a jumble twists from seeds 7401.. in order, first three with max_height equal to target";
    let mut states = Vec::with_capacity(12);
    states.push(state_entry_json(
        "EJ4",
        4,
        false,
        7301,
        Value::Null,
        rule_census,
        &ej4.word,
        ej4.off,
        &ej4.heights,
        &ej4.digest,
    ));
    for (idx, (seed, res)) in h4_hidden.iter().enumerate() {
        let name = format!("EJ4-h{}", idx + 1);
        states.push(state_entry_json(
            &name,
            4,
            true,
            *seed,
            Value::Null,
            rule_hidden,
            &res.word,
            res.off,
            &res.heights,
            &res.digest,
        ));
    }
    states.push(state_entry_json(
        "EJ6",
        6,
        false,
        7303,
        Value::Null,
        rule_census,
        &ej6.word,
        ej6.off,
        &ej6.heights,
        &ej6.digest,
    ));
    for (idx, (seed, res)) in h6_hidden.iter().enumerate() {
        let name = format!("EJ6-h{}", idx + 1);
        states.push(state_entry_json(
            &name,
            6,
            true,
            *seed,
            Value::Null,
            rule_hidden,
            &res.word,
            res.off,
            &res.heights,
            &res.digest,
        ));
    }
    states.extend(ej8_states);

    let cp_json = |res: &ScrambleResult| {
        Value::Object(
            res.checkpoints
                .iter()
                .map(|(k, (off, hist))| {
                    (k.to_string(), json::object([("off", Value::Int(*off as i64)), ("heights", heights_json(hist))]))
                })
                .collect(),
        )
    };
    let checkpoints = json::object([("7301", cp_json(&ej4)), ("7303", cp_json(&ej6))]);

    let doc = json::object([
        ("format", Value::String(WORDS_FORMAT.to_owned())),
        ("menu_identity", Value::String(menu.identity.clone())),
        ("menu_order", Value::String(menu.order.clone())),
        ("order", Value::Array(EJ_TASKS.iter().map(|&name| Value::String(name.to_owned())).collect())),
        ("states", Value::Array(states)),
        ("seeds_tried", Value::Array(seeds_tried)),
        ("checkpoints", checkpoints),
    ]);
    let body = doc.canonical() + "\n";
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| format!("creating output directory: {error}"))?;
        }
    }
    std::fs::write(out, body.as_bytes()).map_err(|error| format!("writing {}: {error}", out.display()))?;
    Ok(())
}

/// Validates the entire `ej_words.json` manifest against the pinned menu, pinned metadata,
/// seed-selection record, letter bounds, per-word digests and whole-manifest digest.
/// Errors are sanitized: they never emit hidden task names, seeds or digests.
pub fn load_ej_words(words_file: &Path, menu: &Menu) -> Result<Vec<EjWordEntry>, String> {
    let bytes = std::fs::read(words_file).map_err(|error| format!("reading words manifest: {error}"))?;
    let doc = json::parse(&bytes).map_err(|error| format!("words manifest is not JSON: {error:?}"))?;
    if doc.get("format").and_then(Value::as_str) != Some(WORDS_FORMAT) {
        return Err(format!("words manifest is not {WORDS_FORMAT}"));
    }
    if doc.get("menu_identity").and_then(Value::as_str) != Some(menu.identity.as_str())
        || doc.get("menu_order").and_then(Value::as_str) != Some(menu.order.as_str())
    {
        return Err("words manifest menu digests disagree with the pinned menu".to_owned());
    }
    let order = doc.get("order").and_then(Value::as_array).ok_or("words manifest has no `order` list")?;
    if order.len() != EJ_TASKS.len() || !order.iter().zip(EJ_TASKS).all(|(v, want)| v.as_str() == Some(want)) {
        return Err("words manifest `order` disagrees with the pinned task list".to_owned());
    }
    let states = doc.get("states").and_then(Value::as_array).ok_or("words manifest has no `states` list")?;
    let mut seen = HashSet::with_capacity(states.len());
    for (idx, row) in states.iter().enumerate() {
        let name = row.get("name").and_then(Value::as_str).ok_or_else(|| format!("state {idx} has no `name`"))?;
        if !seen.insert(name) {
            return Err(format!("duplicate state name at index {idx}"));
        }
    }
    if states.len() != PINNED_EJ.len() {
        return Err(format!("words manifest has {} states instead of {}", states.len(), PINNED_EJ.len()));
    }
    let menu_len = menu.items.len() as i64;
    let mut entries = Vec::with_capacity(PINNED_EJ.len());
    for (idx, (row, pin)) in states.iter().zip(PINNED_EJ.iter()).enumerate() {
        if row.get("name").and_then(Value::as_str) != Some(pin.name) {
            return Err(format!("state {idx} name disagrees with the pinned list"));
        }
        if row.get("height").and_then(Value::as_i64) != Some(pin.height) {
            return Err(format!("state {idx} declared height disagrees with the pinned list"));
        }
        if !matches!(row.get("hidden"), Some(Value::Bool(h)) if *h == pin.hidden) {
            return Err(format!("state {idx} hidden mark disagrees with the pinned list"));
        }
        let seed = row
            .get("how")
            .and_then(|how| how.get("seed"))
            .and_then(Value::as_i64)
            .and_then(|v| u64::try_from(v).ok())
            .ok_or_else(|| format!("state {idx} has no valid `how.seed`"))?;
        if seed != pin.seed {
            return Err(format!("state {idx} seed disagrees with the pinned list"));
        }
        let raw_word = row.get("word").and_then(Value::as_array).ok_or_else(|| format!("state {idx} has no `word`"))?;
        if raw_word.len() != pin.word_len {
            return Err(format!("state {idx} word length {} disagrees with expected {}", raw_word.len(), pin.word_len));
        }
        let mut word = Vec::with_capacity(raw_word.len());
        let mut word_for_hash = Vec::with_capacity(raw_word.len());
        for pair in raw_word {
            let pair = pair
                .as_array()
                .filter(|p| p.len() == 2)
                .ok_or_else(|| format!("state {idx}: letter must be [cap, item]"))?;
            let cap = pair[0]
                .as_i64()
                .filter(|&v| (0..CAPS as i64).contains(&v))
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| format!("state {idx}: letter cap out of range"))?;
            let item = pair[1]
                .as_i64()
                .filter(|&v| (0..menu_len).contains(&v))
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| format!("state {idx}: letter item out of range"))?;
            word.push([cap, item]);
            word_for_hash.push([cap as usize, item as usize]);
        }
        let off = row
            .get("off")
            .and_then(Value::as_i64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v <= NP)
            .ok_or_else(|| format!("state {idx} has no valid `off`"))?;
        let heights = parse_heights(row.get("heights").ok_or_else(|| format!("state {idx} has no `heights`"))?)?;
        let total: usize = heights.values().copied().sum();
        let on = heights.get(&0).copied().unwrap_or(0);
        if total != NP || on + off != NP || max_height(&heights) != pin.height {
            return Err(format!("state {idx} heights disagree with declared height or piece count"));
        }
        let state_digest = row
            .get("state_digest")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("state {idx} has no `state_digest`"))?;
        if state_digest != pin.state_digest {
            return Err(format!("state {idx} state_digest disagrees with the pinned list"));
        }
        let word_digest = sha256_hex(word_json(&word_for_hash).canonical().as_bytes());
        if word_digest != pin.word_sha256 {
            return Err(format!("state {idx} word digest disagrees with the pinned list"));
        }
        entries.push(EjWordEntry {
            name: pin.name,
            height: pin.height,
            word,
            off,
            heights,
            state_digest: state_digest.to_owned(),
        });
    }
    check_seeds_tried(&doc, &entries)?;
    if sha256_hex(doc.canonical().as_bytes()) != PINNED_MANIFEST_SHA256 {
        return Err("words manifest digest disagrees with the pinned manifest".to_owned());
    }
    Ok(entries)
}

fn check_seeds_tried(doc: &Value, entries: &[EjWordEntry]) -> Result<(), String> {
    let tried = doc
        .get("seeds_tried")
        .and_then(Value::as_array)
        .filter(|arr| !arr.is_empty())
        .ok_or("words manifest has no `seeds_tried` record")?;
    let (mut h4, mut h6) = (0usize, 0usize);
    for (idx, row) in tried.iter().enumerate() {
        let want_seed = HIDDEN_SEED_START + idx as u64;
        let seed = row.get("seed").and_then(Value::as_i64).and_then(|v| u64::try_from(v).ok());
        if seed != Some(want_seed) {
            return Err(format!("seeds_tried[{idx}] has unexpected seed sequence"));
        }
        let heights = parse_heights(row.get("heights").ok_or_else(|| format!("seeds_tried[{idx}] has no `heights`"))?)?;
        let mx = row.get("max_height").and_then(Value::as_i64);
        if mx != Some(max_height(&heights)) {
            return Err(format!("seeds_tried[{idx}] max_height disagrees with heights"));
        }
        let expected_pick: Option<&PinnedEj> = if mx == Some(4) && h4 < 3 {
            h4 += 1;
            Some(&PINNED_EJ[h4]) // indices 1, 2, 3 are EJ4-h1..h3
        } else if mx == Some(6) && h6 < 3 {
            h6 += 1;
            Some(&PINNED_EJ[4 + h6]) // indices 5, 6, 7 are EJ6-h1..h3
        } else {
            None
        };
        let picked = row.get("picked_as").and_then(Value::as_str);
        match (expected_pick, picked) {
            (Some(pin), Some(got)) if got == pin.name => {
                if pin.seed != want_seed
                    || row.get("state_digest").and_then(Value::as_str) != Some(pin.state_digest)
                    || entries.iter().find(|e| e.name == pin.name).is_none_or(|e| e.heights != heights)
                {
                    return Err(format!("seeds_tried[{idx}] disagrees with pinned hidden selection"));
                }
            }
            (None, None) if matches!(row.get("picked_as"), Some(Value::Null)) => {}
            _ => return Err(format!("seeds_tried[{idx}] picked_as disagrees with selection rule")),
        }
        if h4 == 3 && h6 == 3 && idx + 1 != tried.len() {
            return Err("seeds_tried continues after all hidden height-4 and height-6 states were chosen".to_owned());
        }
    }
    if h4 != 3 || h6 != 3 {
        return Err("seeds_tried did not select all hidden height-4 and height-6 states".to_owned());
    }
    Ok(())
}

/// Loads one EJ entry from a fully verified `words_file`.
pub fn load_ej_entry(words_file: &Path, menu: &Menu, task: &str) -> Result<EjWordEntry, String> {
    load_ej_words(words_file, menu)?
        .into_iter()
        .find(|entry| entry.name == task)
        .ok_or_else(|| "words manifest has no matching EJ state".to_owned())
}

/// Replays all twelve canonical EJ words in the exact jumbling engine without creating sessions,
/// checking every word's admissibility, final state digest, off-lattice count, and left-height histogram.
pub fn replay_words(exact: &Exact, menu_file: &Path, words_file: &Path) -> Result<Value, String> {
    let (menu, _) = load_menu_file(exact, menu_file)?;
    let entries = load_ej_words(words_file, &menu)?;
    let mut cache = TwistCache::new();
    let mut lh = LeftHeights::new()?;
    for (idx, entry) in entries.iter().enumerate() {
        let mut state = State::new(Some(menu.clone()));
        for (step, &[cap, item]) in entry.word.iter().enumerate() {
            let twist = cache.get(exact, &menu, cap as usize, item as usize)?;
            let outcome = state
                .apply(exact, twist, None, &[])
                .map_err(|error| format!("state {idx} step {step}: apply failed: {error}"))?;
            if outcome.status != Status::Admissible {
                return Err(format!("state {idx} step {step}: twist was {:?}", outcome.status));
            }
        }
        let digest = state.digest(exact);
        let off = state.off_lattice_count();
        let heights = lh.histogram(&state)?;
        if digest != entry.state_digest
            || off != entry.off
            || heights != entry.heights
            || max_height(&heights) != entry.height
        {
            return Err(format!("state {idx} replayed head disagrees with pinned manifest"));
        }
    }
    Ok(json::object([
        ("format", Value::String(WORDS_FORMAT.to_owned())),
        ("manifest_sha256", Value::String(PINNED_MANIFEST_SHA256.to_owned())),
        ("replayed", Value::Int(entries.len() as i64)),
    ]))
}
