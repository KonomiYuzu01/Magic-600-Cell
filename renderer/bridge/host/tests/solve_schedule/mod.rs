//! The made schedule of a whole solve, for the tests that need one of its size (`k2_factors.rs`, `k2_fast_resume.rs`).
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use c600_kernel::archive::gunzip;
use c600_kernel::json::{self, Value};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// Builds `count` conjugator words `g` for `orbit` from real tree paths, padded by joining additional tree paths
/// (with no immediate inverse cancellation at join points) so that the factors `g * seed * g^-1` reach `target_turns`
/// (or `target_turns + 1` if parity requires an even total).
pub fn build_conjugators(seed_len: usize, paths: &[Vec<i64>], count: usize, target_turns: usize) -> Vec<Vec<i64>> {
    let need_sum_g = target_turns.saturating_sub(count * seed_len).div_ceil(2);
    let base_g = need_sum_g / count;
    let extra = need_sum_g % count;
    let mut out = Vec::with_capacity(count);
    let mut cursor = 0usize;
    for i in 0..count {
        let target_g = base_g + usize::from(i < extra);
        let mut g = Vec::with_capacity(target_g);
        while g.len() < target_g {
            let p = &paths[cursor % paths.len()];
            cursor += 1;
            for &m in p {
                if g.len() == target_g {
                    break;
                }
                if g.last().is_some_and(|&prev| prev == -m) {
                    continue;
                }
                g.push(m);
            }
        }
        out.push(g);
    }
    out
}

/// Packs `letters` into a recipe JSON array of `<= 100,000`-turn word steps.
pub fn word_steps_json(letters: &[i64]) -> Value {
    Value::Array(
        letters
            .chunks(100_000)
            .map(|chunk| {
                json::object([
                    ("kind", Value::String("word".into())),
                    ("moves", Value::Array(chunk.iter().copied().map(Value::Int).collect())),
                ])
            })
            .collect(),
    )
}

/// Loads all 35 round-11 seeds: replaced seeds from `realign.json.gz`, and the 4 unreplaced orbits
/// (O10, O24, O25, O26) as `inv(relocation) + seed + relocation` from `assets/execution_trees.json.gz`.
fn load_all_realign_seeds() -> Vec<Vec<i64>> {
    let gz = fs::read(checkout().join("research/jumbling/restoration/09-general-method/data/realign.json.gz"))
        .expect("realign.json.gz");
    let raw = gunzip(&gz, 1 << 26).expect("gunzip realign");
    let parsed = json::parse(&raw).expect("parse realign");
    let tgz = fs::read(checkout().join("assets/execution_trees.json.gz")).expect("execution_trees.json.gz");
    let traw = gunzip(&tgz, 1 << 28).expect("gunzip execution_trees");
    let tparsed = json::parse(&traw).expect("parse execution_trees");
    let trees = tparsed.as_array().expect("trees");

    let mut out = vec![Vec::new(); 35];
    for entry in parsed.get("orbits").and_then(Value::as_array).expect("orbits") {
        let o = entry.get("orbit").and_then(Value::as_i64).expect("orbit") as usize;
        if let Some(word) = entry.get("choice").and_then(|c| c.get("word")).and_then(Value::as_array) {
            out[o] = word.iter().map(|v| v.as_i64().expect("int")).collect();
        } else {
            let tree = &trees[o];
            let seed: Vec<i64> = tree
                .get("seed")
                .and_then(Value::as_array)
                .expect("tree.seed")
                .iter()
                .map(|v| v.as_i64().expect("int"))
                .collect();
            let reloc: Vec<i64> = tree
                .get("relocation")
                .and_then(Value::as_array)
                .expect("tree.relocation")
                .iter()
                .map(|v| v.as_i64().expect("int"))
                .collect();
            let mut w = Vec::with_capacity(seed.len() + 2 * reloc.len());
            w.extend(reloc.iter().rev().map(|&m| -m));
            w.extend_from_slice(&seed);
            w.extend_from_slice(&reloc);
            out[o] = w;
        }
    }
    out
}

/// Loads all 35 orbits' non-empty tree paths from `assets/execution_trees.json.gz`.
fn load_all_tree_paths() -> Vec<Vec<Vec<i64>>> {
    let gz = fs::read(checkout().join("assets/execution_trees.json.gz")).expect("execution_trees.json.gz");
    let raw = gunzip(&gz, 1 << 28).expect("gunzip execution_trees");
    let parsed = json::parse(&raw).expect("parse execution_trees");
    let trees = parsed.as_array().expect("trees array");
    let mut all = Vec::with_capacity(trees.len());
    for tree in trees {
        let parents = tree.get("parent").and_then(Value::as_array).expect("parent");
        let moves = tree.get("move").and_then(Value::as_array).expect("move");
        let mut paths = Vec::new();
        for node in 1..parents.len() {
            let mut p = Vec::new();
            let mut cur = node;
            while let Some(par) = parents[cur].as_i64() {
                if par < 0 {
                    break;
                }
                p.push(moves[cur].as_i64().expect("move"));
                cur = par as usize;
            }
            p.reverse();
            if !p.is_empty() {
                paths.push(p);
            }
        }
        all.push(paths);
    }
    all
}

/// Builds a made schedule of the exact round-11 first-state size: 88,352 factors, 15,761,436 turns, 618 commits
/// (<= 150 factors per commit, orbit by orbit in `cascade_order`), matching every orbit's exact factor and turn count.
pub fn build_schedule_b() -> (Vec<Vec<i64>>, usize, usize) {
    let (commits, total_factors, total_turns) = build_schedule();
    (commits.into_iter().map(|(_, word)| word).collect(), total_factors, total_turns)
}

/// [`build_schedule_b`], each commit with the orbit that it brings home.
pub fn build_schedule() -> (Vec<(usize, Vec<i64>)>, usize, usize) {
    let summary_bytes = fs::read(
        checkout().join("research/jumbling/restoration/09-general-method/runs/schedule11/restore-summary.json"),
    )
    .expect("restore-summary.json");
    let summary = json::parse(&summary_bytes).expect("parse restore-summary");
    let order: Vec<usize> = summary
        .get("cascade_order")
        .and_then(Value::as_array)
        .expect("cascade_order")
        .iter()
        .map(|v| v.as_i64().unwrap() as usize)
        .collect();
    let run0 = &summary.get("runs").and_then(Value::as_array).expect("runs")[0];
    let factors_map = run0.get("factors_per_orbit").expect("factors_per_orbit");
    let length_map = run0.get("length_per_orbit").expect("length_per_orbit");

    let seeds = load_all_realign_seeds();
    let all_paths = load_all_tree_paths();

    let mut commits: Vec<(usize, Vec<i64>)> = Vec::with_capacity(618);
    let mut total_factors = 0usize;
    let mut total_turns = 0usize;

    for orbit in order {
        let key = orbit.to_string();
        let n_factors = factors_map.get(&key).and_then(Value::as_i64).expect("factors") as usize;
        let target_turns = length_map.get(&key).and_then(Value::as_i64).expect("length") as usize;
        let seed = &seeds[orbit];
        let paths = &all_paths[orbit];
        let gs = build_conjugators(seed.len(), paths, n_factors, target_turns);
        let orbit_turns: usize = gs.iter().map(|g| seed.len() + 2 * g.len()).sum();
        assert_eq!(orbit_turns, target_turns, "orbit {orbit} turn count mismatch");

        for chunk in gs.chunks(150) {
            let cap: usize = chunk.iter().map(|g| seed.len() + 2 * g.len()).sum();
            let mut batch = Vec::with_capacity(cap);
            for g in chunk {
                batch.extend_from_slice(g);
                batch.extend_from_slice(seed);
                batch.extend(g.iter().rev().map(|&m| -m));
            }
            commits.push((orbit, batch));
        }
        total_factors += n_factors;
        total_turns += orbit_turns;
    }
    assert_eq!(commits.len(), 618, "expected 618 commits");
    assert_eq!(total_factors, 88_352, "expected 88,352 factors");
    assert_eq!(total_turns, 15_761_436, "expected 15,761,436 turns");
    (commits, total_factors, total_turns)
}
