//! Exact left heights on the Bruhat-Tits tree at 2 over Q(sqrt(5)), without branches or domain keys.
//!
//! `c600_jumble::observe::Tables::tree_facts` computes `(dl, dr, bl, br)` including the 60-element A5 branch
//! search on both sides, and lacks a height-only entry point. This module computes `dl` directly using
//! `c600_jumble::q5` exact arithmetic (no floating point, no new dependencies) and caches by exact `Mat4`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use c600_jumble::model::NP;
use c600_jumble::q5::{det4, dot, identity4, matmul, matvec, solve, Mat4, Vec4, Q5};
use c600_jumble::state::{Pose, State};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

type Quat = Vec4;

fn qmul(p: &Quat, r: &Quat) -> Quat {
    let m = |i: usize, j: usize| p[i].mul(&r[j]);
    [
        m(0, 0).sub(&m(1, 1)).sub(&m(2, 2)).sub(&m(3, 3)),
        m(0, 1).add(&m(1, 0)).add(&m(2, 3)).sub(&m(3, 2)),
        m(0, 2).sub(&m(1, 3)).add(&m(2, 0)).add(&m(3, 1)),
        m(0, 3).add(&m(1, 2)).sub(&m(2, 1)).add(&m(3, 0)),
    ]
}

fn qconj(p: &Quat) -> Quat {
    [p[0].clone(), p[1].neg(), p[2].neg(), p[3].neg()]
}

fn iqmul(p: [i64; 4], r: [i64; 4]) -> [i64; 4] {
    [
        p[0] * r[0] - p[1] * r[1] - p[2] * r[2] - p[3] * r[3],
        p[0] * r[1] + p[1] * r[0] + p[2] * r[3] - p[3] * r[2],
        p[0] * r[2] - p[1] * r[3] + p[2] * r[0] + p[3] * r[1],
        p[0] * r[3] + p[1] * r[2] - p[2] * r[1] + p[3] * r[0],
    ]
}

/// Exact 2-adic valuation on Q(sqrt(5)): Z[phi] has basis (1, phi) with sqrt(5) = 2*phi - 1.
fn v2(x: &Q5) -> Result<i64, String> {
    if x.is_zero() {
        return Err("v2(0) is undefined".into());
    }
    let c0 = x.a() - x.b();
    let c1 = x.b() + x.b();
    let low = [c0.trailing_zeros(), c1.trailing_zeros()].into_iter().flatten().min();
    match (low, x.d().trailing_zeros()) {
        (Some(low), Some(den)) => Ok(low as i64 - den as i64),
        _ => Err("v2: malformed Q5 value".into()),
    }
}

fn permutations4() -> Vec<[usize; 4]> {
    let mut out = Vec::new();
    for a in 0..4 {
        for b in 0..4 {
            for c in 0..4 {
                for d in 0..4 {
                    let p = [a, b, c, d];
                    if (0..4).all(|x| p.contains(&x)) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

fn icosian_units() -> Result<Vec<Quat>, String> {
    let z = Q5::zero();
    let mut out: Vec<Quat> = Vec::new();
    for i in 0..4 {
        for s in [1, -1] {
            let mut v = [z.clone(), z.clone(), z.clone(), z.clone()];
            v[i] = Q5::int(s);
            out.push(v);
        }
    }
    for mask in 0..16 {
        let h = |k: usize| Q5::of(if mask >> k & 1 == 1 { -1 } else { 1 }, 0, 2);
        out.push([h(0), h(1), h(2), h(3)]);
    }
    let (a, b, c) = (Q5::of(1, 1, 4), Q5::of(1, 0, 2), Q5::of(-1, 1, 4));
    for p in permutations4() {
        let inversions = (0..4).flat_map(|x| (x + 1..4).map(move |y| (x, y))).filter(|&(x, y)| p[x] > p[y]).count();
        if inversions % 2 != 0 {
            continue;
        }
        for signs in 0..8 {
            let s = |k: usize, v: &Q5| if signs >> k & 1 == 1 { v.neg() } else { v.clone() };
            let base = [s(0, &a), s(1, &b), s(2, &c), z.clone()];
            out.push([base[p[0]].clone(), base[p[1]].clone(), base[p[2]].clone(), base[p[3]].clone()]);
        }
    }
    let distinct: HashSet<Quat> = out.iter().cloned().collect();
    if distinct.len() != 120 || out.len() != 120 {
        return Err(format!("expected 120 unit icosians, built {} ({} distinct)", out.len(), distinct.len()));
    }
    out.sort();
    Ok(out)
}

/// Exact cached left-height calculator.
pub struct LeftHeights {
    binv: Mat4,
    em: [[[[i8; 4]; 4]; 4]; 4],
    cache: HashMap<Mat4, i64>,
}

impl LeftHeights {
    pub fn new() -> Result<Self, String> {
        let units = icosian_units()?;
        let mut basis = None;
        'search: for i in 0..120 {
            for j in i + 1..120 {
                for k in j + 1..120 {
                    for l in k + 1..120 {
                        let b = [&units[i], &units[j], &units[k], &units[l]];
                        let gram: Mat4 =
                            std::array::from_fn(|r| std::array::from_fn(|c| dot(b[r], b[c]).mul(&Q5::int(2))));
                        let g = det4(&gram);
                        if !g.is_zero() && v2(&g)? == 0 {
                            basis = Some([b[0].clone(), b[1].clone(), b[2].clone(), b[3].clone()]);
                            break 'search;
                        }
                    }
                }
            }
        }
        let basis = basis.ok_or("no local basis of unit icosians")?;
        let bt: Vec<Vec<Q5>> = (0..4).map(|r| (0..4).map(|c| basis[c][r].clone()).collect()).collect();
        let eye: Vec<Vec<Q5>> =
            (0..4).map(|r| (0..4).map(|c| if r == c { Q5::one() } else { Q5::zero() }).collect()).collect();
        let inv = solve(&bt, &eye).ok_or("the local basis is singular")?;
        let binv: Mat4 = std::array::from_fn(|r| std::array::from_fn(|c| inv[r][c].clone()));
        let btm: Mat4 = std::array::from_fn(|r| std::array::from_fn(|c| bt[r][c].clone()));
        if matmul(&binv, &btm) != identity4() {
            return Err("the local basis inverse does not check".into());
        }
        let e = |i: usize| -> [i64; 4] { std::array::from_fn(|k| (k == i) as i64) };
        let mut em = [[[[0i8; 4]; 4]; 4]; 4];
        for (i, row) in em.iter_mut().enumerate() {
            for (j, m) in row.iter_mut().enumerate() {
                let v = e(j);
                let conj = [v[0], -v[1], -v[2], -v[3]];
                for b in 0..4 {
                    let col = iqmul(iqmul(e(i), e(b)), conj);
                    for a in 0..4 {
                        m[a][b] = col[a] as i8;
                    }
                }
            }
        }
        Ok(Self { binv, em, cache: HashMap::new() })
    }

    fn kval(&self, x: &Quat) -> Result<i64, String> {
        let mut low: Option<i64> = None;
        for c in matvec(&self.binv, x).iter().filter(|c| !c.is_zero()) {
            let v = v2(c)?;
            low = Some(low.map_or(v, |l| l.min(v)));
        }
        low.ok_or_else(|| "kval of the zero quaternion".into())
    }

    fn dist(&self, x: &Quat) -> Result<i64, String> {
        Ok(v2(&dot(x, x))? - 2 * self.kval(x)?)
    }

    fn factors(&self, m: &Mat4) -> Result<(Quat, Quat), String> {
        let quarter = Q5::of(1, 0, 4);
        let mut a: [[Q5; 4]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| Q5::zero()));
        for (i, row) in a.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                let mut s = Q5::zero();
                for (r, mrow) in m.iter().enumerate() {
                    for (c, x) in mrow.iter().enumerate() {
                        match self.em[i][j][r][c] {
                            1 => s = s.add(x),
                            -1 => s = s.sub(x),
                            _ => {}
                        }
                    }
                }
                *cell = s.mul(&quarter);
            }
        }
        let j = (0..4).find(|&j| (0..4).any(|i| !a[i][j].is_zero())).ok_or("the factor matrix is zero")?;
        let i = (0..4).find(|&i| (0..4).any(|j| !a[i][j].is_zero())).ok_or("the factor matrix is zero")?;
        let l: Quat = std::array::from_fn(|k| a[k][j].clone());
        let r: Quat = std::array::from_fn(|k| a[i][k].clone());
        let rc = qconj(&r);
        let mut ratio: Option<Q5> = None;
        for b in 0..4 {
            let eb: Quat = std::array::from_fn(|k| if k == b { Q5::one() } else { Q5::zero() });
            let y = qmul(&qmul(&l, &eb), &rc);
            for (row, yv) in m.iter().zip(&y) {
                let mv = &row[b];
                if mv.is_zero() {
                    if !yv.is_zero() {
                        return Err("quaternion factor extraction failed".into());
                    }
                    continue;
                }
                let q = yv.div(mv).ok_or("quaternion factor extraction failed")?;
                match &ratio {
                    None => ratio = Some(q),
                    Some(r0) if *r0 != q => return Err("quaternion factor extraction failed".into()),
                    _ => {}
                }
            }
        }
        match ratio {
            Some(r0) if !r0.is_zero() => Ok((l, r)),
            _ => Err("quaternion factor extraction failed".into()),
        }
    }

    /// Exact left height `d_L(M)` of a rotation matrix.
    pub fn left_height(&mut self, m: &Mat4) -> Result<i64, String> {
        if let Some(&h) = self.cache.get(m) {
            return Ok(h);
        }
        let (l, _) = self.factors(m)?;
        let dl = self.dist(&l)?;
        self.cache.insert(m.clone(), dl);
        Ok(dl)
    }

    pub fn pose_height(&mut self, pose: &Pose) -> Result<i64, String> {
        match pose {
            Pose::K(_) => Ok(0),
            Pose::M(m) => self.left_height(m),
        }
    }

    /// Exact histogram of piece counts by left height (including height 0 for lattice pieces).
    pub fn histogram(&mut self, state: &State) -> Result<BTreeMap<i64, usize>, String> {
        let mut counts = vec![0usize; state.poses().len()];
        for &id in state.pose_ids() {
            counts[id as usize] += 1;
        }
        let mut hist: BTreeMap<i64, usize> = BTreeMap::new();
        let mut total = 0usize;
        for (pid, &n) in counts.iter().enumerate() {
            if n == 0 {
                continue;
            }
            let h = self.pose_height(&state.poses()[pid])?;
            *hist.entry(h).or_insert(0) += n;
            total += n;
        }
        if total != NP {
            return Err(format!("height histogram totals {total} pieces instead of {NP}"));
        }
        Ok(hist)
    }

    /// Whether at least one piece in `state` currently has exact left height `target`.
    pub fn has_height(&mut self, state: &State, target: i64) -> Result<bool, String> {
        let mut used = vec![false; state.poses().len()];
        for &id in state.pose_ids() {
            used[id as usize] = true;
        }
        for (pid, &is_used) in used.iter().enumerate() {
            if is_used && self.pose_height(&state.poses()[pid])? == target {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Summary JSON `{state_digest, off, heights}` for a jumbling state.
    pub fn summary(&mut self, exact: &Exact, state: &State) -> Result<Value, String> {
        let hist = self.histogram(state)?;
        let off = state.off_lattice_count();
        let on = hist.get(&0).copied().unwrap_or(0);
        if on + off != NP {
            return Err(format!("lattice count {on} + off count {off} != {NP}"));
        }
        Ok(json::object([
            ("state_digest", Value::String(state.digest(exact))),
            ("off", Value::Int(off as i64)),
            ("heights", heights_json(&hist)),
        ]))
    }
}

pub fn max_height(hist: &BTreeMap<i64, usize>) -> i64 {
    hist.keys().copied().max().unwrap_or(0)
}

pub fn heights_json(hist: &BTreeMap<i64, usize>) -> Value {
    Value::Object(hist.iter().map(|(h, &n)| (h.to_string(), Value::Int(n as i64))).collect())
}

pub fn parse_heights(value: &Value) -> Result<BTreeMap<i64, usize>, String> {
    let map = value.as_object().ok_or("heights must be a JSON object")?;
    let mut out = BTreeMap::new();
    for (k, v) in map {
        let h: i64 = k.parse().map_err(|_| format!("invalid height key {k:?}"))?;
        let n = v
            .as_i64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| format!("invalid height count for {k:?}"))?;
        out.insert(h, n);
    }
    Ok(out)
}

/// Atomically reserved temporary directory; only a directory created by this guard is removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    #[allow(dead_code)] // used by main.rs
    pub fn new(prefix: &str) -> Result<Self, String> {
        Self::in_dir(&std::env::temp_dir(), prefix)
    }

    pub fn in_dir(base: &Path, prefix: &str) -> Result<Self, String> {
        let pid = std::process::id();
        for n in 0..64u64 {
            let path = base.join(format!("{prefix}-{pid}-{n}"));
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("could not create temporary folder: {error}")),
            }
        }
        Err("could not pick a temporary folder".to_owned())
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
