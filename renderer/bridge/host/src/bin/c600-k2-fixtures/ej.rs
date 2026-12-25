//! EJ expert-unit start states and hidden states: word search (`c600-k2-fixtures words`),
//! `ej_words.json` reader, and exact census / T15-01 checks.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use c600_jumble::model::NP;
use c600_jumble::q5::{matmul, transpose, Mat4};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use crate::heights::{heights_json, max_height, parse_heights, LeftHeights};
use crate::mt19937::Mt19937;

pub const EJ_TASKS: [&str; 12] = [
    "EJ4", "EJ4-h1", "EJ4-h2", "EJ4-h3", "EJ6", "EJ6-h1", "EJ6-h2", "EJ6-h3", "EJ8", "EJ8-h1", "EJ8-h2", "EJ8-h3",
];
pub const WORDS_FORMAT: &str = "m600-k2-ej-words/1";

const SCRAMBLE_LEN: usize = 500;
const HIDDEN_SEED_START: u64 = 7401;
const HIDDEN_SEED_LIMIT: u64 = 120;
const EJ8_BASE_RECORDS: usize = 723;
const EJ8_TAIL: [[usize; 2]; 4] = [[433, 12], [593, 58], [501, 22], [593, 12]];
const T723_DIGEST: &str = "bd0cbd3337ef16085cba3498916b3c683f04735b5cc3737012c6414af422f7d7";
const EJ8_BASE_DIGEST: &str = "c4277e602ebcb90092e280382e3bebfba4c249bb2a03fc630cab9aa1bd493ff5";

/// One state entry loaded from `ej_words.json`.
pub struct EjWordEntry {
    pub word: Vec<[usize; 2]>,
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
            state.apply(exact, twist, None, &[]).map_err(|error| format!("seed {seed}: apply failed: {error}"))?;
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
        return Err(format!(
            "T723 digest disagrees with record: expected {T723_DIGEST}, got {t723_digest}"
        ));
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
            state.apply(exact, twist, None, &[]).map_err(|error| format!("seed {seed}: apply failed: {error}"))?;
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
        return Err(format!("seed {seed}: ended with no piece at height 8"));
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
    let how = json::object([
        ("seed", Value::Int(seed as i64)),
        ("base", base),
        ("rule", Value::String(rule.to_owned())),
    ]);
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

/// Finds and writes all twelve EJ words to `out` (subcommand `c600-k2-fixtures words`).
pub fn generate_words(exact: &Exact, menu_file: &Path, out: &Path) -> Result<(), String> {
    let (menu, menu_file_json) = load_menu_file(exact, menu_file)?;
    let j_items = jumble_items(exact, &menu);
    if j_items.len() != 48 {
        return Err(format!("expected 48 jumble items in menu {}, found {}", menu.name, j_items.len()));
    }
    let mut cache = TwistCache::new();
    let mut lh = LeftHeights::new()?;

    // 1. Census start states EJ4 (seed 7301) and EJ6 (seed 7303), verified at 250 and 500 twists.
    eprintln!("words: computing EJ4 (seed 7301, 500 twists)...");
    let ej4 = run_scramble(exact, &menu, &j_items, &mut cache, &mut lh, 7301, SCRAMBLE_LEN, &[250, 500])?;
    let (off250, h250) = &ej4.checkpoints[&250];
    check_histogram("seed 7301 at k=250", *off250, h250, 115_694, &[(0, 61_426), (2, 115_218), (4, 476)])?;
    check_histogram("seed 7301 at k=500", ej4.off, &ej4.heights, 122_499, &[(0, 54_621), (2, 121_744), (4, 755)])?;
    eprintln!("words: EJ4 verified (off={}, heights={:?}, digest={})", ej4.off, ej4.heights, ej4.digest);

    eprintln!("words: computing EJ6 (seed 7303, 500 twists)...");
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
    eprintln!("words: EJ6 verified (off={}, heights={:?}, digest={})", ej6.off, ej6.heights, ej6.digest);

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
            let name = format!("EJ4-h{}", h4_hidden.len() + 1);
            Some(name)
        } else if mx == 6 && h6_hidden.len() < 3 {
            let name = format!("EJ6-h{}", h6_hidden.len() + 1);
            Some(name)
        } else {
            None
        };
        eprintln!(
            "words: seed {seed}: off={}, max_height={mx}, heights={:?}, picked={:?}",
            res.off, res.heights, picked_as
        );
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
        let report = Value::Array(seeds_tried).canonical();
        return Err(format!(
            "exceeded {HIDDEN_SEED_LIMIT} seeds from {HIDDEN_SEED_START}: found {} height-4 and {} height-6 states; tried={report}",
            h4_hidden.len(),
            h6_hidden.len()
        ));
    }

    // 3. EJ8 and EJ8-h1..h3 from T15-01 base (727 twists) + 500 height-8-preserving random twists.
    eprintln!("words: building EJ8 base (723 fixture records + 4 tail letters)...");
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
    for (name, hidden, seed) in [
        ("EJ8", false, 7501u64),
        ("EJ8-h1", true, 7502u64),
        ("EJ8-h2", true, 7503u64),
        ("EJ8-h3", true, 7504u64),
    ] {
        eprintln!("words: computing {name} (seed {seed}, 500 height-8-keeping twists)...");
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
        eprintln!("words: {name} done (off={off}, heights={hist:?}, digest={digest})");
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
                    (
                        k.to_string(),
                        json::object([("off", Value::Int(*off as i64)), ("heights", heights_json(hist))]),
                    )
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

/// Loads one EJ entry from `words_file` and verifies the file's format and pinned menu digests.
pub fn load_ej_entry(words_file: &Path, menu: &Menu, task: &str) -> Result<EjWordEntry, String> {
    let bytes =
        std::fs::read(words_file).map_err(|error| format!("reading {}: {error}", words_file.display()))?;
    let doc = json::parse(&bytes).map_err(|error| format!("{} is not JSON: {error:?}", words_file.display()))?;
    if doc.get("format").and_then(Value::as_str) != Some(WORDS_FORMAT) {
        return Err(format!("{} is not {WORDS_FORMAT}", words_file.display()));
    }
    if doc.get("menu_identity").and_then(Value::as_str) != Some(menu.identity.as_str())
        || doc.get("menu_order").and_then(Value::as_str) != Some(menu.order.as_str())
    {
        return Err(format!("{} menu digests disagree with the pinned menu", words_file.display()));
    }
    let states = doc.get("states").and_then(Value::as_array).ok_or("ej_words.json has no `states` list")?;
    let entry = states
        .iter()
        .find(|row| row.get("name").and_then(Value::as_str) == Some(task))
        .ok_or_else(|| format!("ej_words.json has no state `{task}`"))?;
    let raw_word = entry.get("word").and_then(Value::as_array).ok_or("state entry has no `word`")?;
    let mut word = Vec::with_capacity(raw_word.len());
    for pair in raw_word {
        let pair = pair.as_array().filter(|p| p.len() == 2).ok_or("a word letter must be [cap, item]")?;
        let cap = pair[0].as_i64().and_then(|v| usize::try_from(v).ok()).ok_or("invalid cap in word")?;
        let item = pair[1].as_i64().and_then(|v| usize::try_from(v).ok()).ok_or("invalid item in word")?;
        word.push([cap, item]);
    }
    let off = entry
        .get("off")
        .and_then(Value::as_i64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or("state entry has no valid `off`")?;
    let heights = parse_heights(entry.get("heights").ok_or("state entry has no `heights`")?)?;
    let state_digest = entry
        .get("state_digest")
        .and_then(Value::as_str)
        .ok_or("state entry has no `state_digest`")?
        .to_owned();
    Ok(EjWordEntry { word, off, heights, state_digest })
}
