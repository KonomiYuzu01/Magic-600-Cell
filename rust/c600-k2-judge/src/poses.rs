//! Exact left action on pieces. The K+ tables, region vertex forms, interval primitives and A3
//! projection are shared. Neither State::apply, State::classify nor State::digest is used.
use super::*;
use c600_digest::{hex, Sha256};
use c600_jumble::{
    eval::{iv_mul_shift, iv_pullback, mat_iv, pullback, Class, Evaluator, Iv4, IvMat, KAPPA_IV},
    kplus::IntMat,
    levels::{self, Partial},
    model::POLES,
    nu,
    q5::{self, Mat4},
    regions::VForm,
    rotation,
    state::Pose,
    twist::{Menu, Twist},
    Context, CONTRACT_REVISION,
};
use c600_kernel::PIECES;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

pub(crate) struct Exact {
    pub(crate) ctx: Context,
    pub(crate) menu: Arc<Menu>,
    identity: Value,
}

impl Exact {
    pub(crate) fn single(&self, cap: usize, item: usize, steps: &Value) -> bool {
        let turn = self.menu.item_at(&self.ctx, cap, item).ok();
        let word = turn.and_then(|t| t.kidx).and_then(|k| self.ctx.kplus.a4_word(cap, k));
        word.is_some_and(|w| !w.is_empty() && *steps == Value::Array(w.into_iter().map(Value::Int).collect()))
    }

    /// The one of the judge's own files, which is read once: that takes seconds, and the tests ask a judge thousands of times.
    pub fn shared() -> Option<&'static Self> {
        static EXACT: OnceLock<Option<Exact>> = OnceLock::new();
        EXACT.get_or_init(|| Self::load(model::root().ok()?).ok()).as_ref()
    }

    pub fn load(root: &Path) -> Result<Self> {
        Self::read(root).map_err(|fault| model::unread(fault.detail))
    }

    fn read(root: &Path) -> Result<Self> {
        let ctx = Context::load(&root.join("assets")).map_err(engine)?;
        let data = fs::read(root.join(model::MENU))?;
        let fixture = json::parse(&data).map_err(engine)?;
        let menu = Arc::new(Menu::from_record(&ctx, field(&fixture, "menu")?).map_err(engine)?);
        let identity = object([
            ("puzzle", text("jumbling")),
            ("model_id", text(&ctx.model.model_id)),
            ("menu_id", text(&menu.identity)),
            ("menu_order", text(&menu.order)),
            ("contract_rev", text(CONTRACT_REVISION)),
        ]);
        Ok(Self { ctx, menu, identity })
    }

    pub fn pin(&self, expect: &Value) -> Result<()> {
        ensure(required(expect, "jumble")? == &self.identity, "foreign expected Jumble identity")
    }

    fn rotation(&self, record: &Value) -> Result<Twist> {
        let t = rotation::replay(&self.ctx, record).map_err(engine)?;
        let pin = field(field(record, "binding")?, "menu")?;
        let index = nat(field(record, "choice")?, "index")? as usize;
        ensure(
            string(pin, "set")? == self.menu.identity
                && string(pin, "order")? == self.menu.order
                && t.kidx != Some(0)
                && self.menu.item_at(&self.ctx, t.grip, index).is_ok_and(|item| item.matrix == t.matrix),
            "rotation disagrees with pinned menu",
        )?;
        Ok(t)
    }

    pub fn retained(&self, record: &Value, letters: &[i32]) -> Result<()> {
        let turn = self.rotation(record)?;
        let word = turn.kidx.and_then(|k| self.ctx.kplus.a4_word(turn.grip, k));
        ensure(
            word.is_some_and(|w| w.iter().copied().eq(letters.iter().map(|&m| i64::from(m)))),
            "turn differs from its retained word",
        )
    }

    pub fn twists(&self, tx: &Value, undo: bool) -> Result<Vec<Twist>> {
        let records = match tx.get("rotation") {
            Some(r) => std::slice::from_ref(r),
            None => field(tx, "rotations")?.as_array().ok_or_else(|| bad("rotations"))?,
        };
        let mut word = records.iter().map(|r| self.rotation(r)).collect::<Result<Vec<_>>>()?;
        if undo {
            word.reverse();
            for t in &mut word {
                *t = Twist::new(&self.ctx, t.grip, q5::transpose(&t.matrix)).map_err(engine)?;
            }
        }
        Ok(word)
    }
}

/// What an exit proved of the active branch, which every later crossing on that branch begins with.
struct Exit {
    word: Sha256,
    count: u64,
    record: String,
}

struct Coset {
    mat: Arc<Mat4>,
    iv: Option<IvMat>,
    text: String,
}

impl Coset {
    fn of(mat: Mat4) -> Coset {
        let (iv, text) = (mat_iv(&mat), q5::matrix_spaced(&mat));
        Coset { mat: Arc::new(mat), iv, text }
    }
}

/// Independent coset-factored poses: `g_p = h_{coset_of[p]} * K_{k_of[p]}`, occupied chamber `slot_of[p] = k_of[p] * p`.
pub(crate) struct Poses {
    cosets: Vec<Option<Coset>>,
    coset_lookup: HashMap<Mat4, u32>,
    coset_of: Vec<u32>,
    k_of: Vec<u16>,
    slot_of: Vec<u32>,
    occupant: Vec<usize>,
    anchors: HashMap<u32, Vec<(usize, Vec<u32>)>>,
    exits: HashMap<u64, Exit>,
}

fn feed(h: &mut Sha256, t: &Twist) {
    h.update(&(t.grip as u32).to_le_bytes());
    h.update(q5::matrix_compact(&t.matrix).as_bytes());
    h.update(b"\n");
}

#[inline]
fn iv_sign(y: &Iv4, v: &Iv4) -> i32 {
    let (mut lo, mut hi) = (-KAPPA_IV.1, -KAPPA_IV.0);
    for i in 0..4 {
        let (a, b) = iv_mul_shift(y[i], v[i]);
        (lo, hi) = (lo + a, hi + b);
    }
    if lo > 0 { 1 } else if hi < 0 { -1 } else { 0 }
}

/// Evaluates `m(r * v)` against `pole`: `r = None` for a cap superset, `Some` for a transported orbit rep.
fn eval_cut(
    y_iv: Option<Iv4>,
    exact: &OnceCell<Evaluator>,
    m: &Mat4,
    pole: &[q5::Q5],
    r: Option<(&IntMat, Option<&IvMat>)>,
    v: &VForm,
    v_iv: Option<&[Iv4]>,
) -> Class {
    let eff_iv = match r {
        Some((_, riv)) => y_iv.and_then(|y| riv.and_then(|ri| iv_pullback(ri, &y))),
        None => y_iv,
    };
    let e_t = r.map_or(v.e, |(rm, _)| v.e.checked_mul(rm.d).expect("transported denom"));
    let (mut below, mut above, mut n) = (None, None, 0u64);
    for j in 0..v.rows.len() {
        let mut s = eff_iv.zip(v_iv).map_or(0, |(y, ivs)| iv_sign(&y, &ivs[j]));
        if s == 0 {
            let row = match r {
                None => v.rows[j],
                Some((rm, _)) => {
                    let mut out = [0i64; 8];
                    for i in 0..4 {
                        let (mut y1, mut y2) = (0i128, 0i128);
                        for k in 0..4 {
                            y1 += v.rows[j][k] as i128 * rm.g1[i][k] as i128 + 5 * v.rows[j][4 + k] as i128 * rm.g2[i][k] as i128;
                            y2 += v.rows[j][4 + k] as i128 * rm.g1[i][k] as i128 + v.rows[j][k] as i128 * rm.g2[i][k] as i128;
                        }
                        (out[i], out[4 + i]) = (i64::try_from(y1).expect("i64"), i64::try_from(y2).expect("i64"));
                    }
                    out
                }
            };
            s = exact.get_or_init(|| Evaluator::new(&pullback(m, pole))).sign_row(e_t, &row);
        }
        n += 1;
        if s < 0 {
            let fb = *below.get_or_insert(j);
            if let Some(fa) = above {
                return Class::Straddle { n, below: fb, above: fa };
            }
        } else if s > 0 {
            let fa = *above.get_or_insert(j);
            if let Some(fb) = below {
                return Class::Straddle { n, below: fb, above: fa };
            }
        }
    }
    if below.is_none() { Class::In(n) } else { Class::Out(n) }
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn mat_i128(m: &Mat4) -> Option<([[i128; 4]; 4], [[i128; 4]; 4], i128)> {
    let lim = 1u128 << 112;
    let (mut d, mut ra, mut rb, mut rd) = (1u128, [[0i128; 4]; 4], [[0i128; 4]; 4], [[1i128; 4]; 4]);
    for r in 0..4 {
        for c in 0..4 {
            ra[r][c] = m[r][c].a().to_string().parse().ok()?;
            rb[r][c] = m[r][c].b().to_string().parse().ok()?;
            rd[r][c] = m[r][c].d().to_string().parse().ok()?;
            let du = u128::try_from(rd[r][c]).ok()?;
            d = (d / gcd_u128(d, du)).checked_mul(du)?;
            if d >= lim {
                return None;
            }
        }
    }
    let di = d as i128;
    let (mut g1, mut g2) = ([[0i128; 4]; 4], [[0i128; 4]; 4]);
    for r in 0..4 {
        for c in 0..4 {
            let s = di / rd[r][c];
            (g1[r][c], g2[r][c]) = (ra[r][c].checked_mul(s)?, rb[r][c].checked_mul(s)?);
            if g1[r][c].unsigned_abs() >= lim || g2[r][c].unsigned_abs() >= lim {
                return None;
            }
        }
    }
    Some((g1, g2, di))
}

fn spaced_mul_i128(h: &([[i128; 4]; 4], [[i128; 4]; 4], i128), im: &IntMat) -> String {
    let (dd, mut out) = (h.2 * im.d as i128, String::with_capacity(224));
    out.push('[');
    for r in 0..4 {
        if r > 0 { out.push_str(", "); }
        out.push('[');
        for c in 0..4 {
            if c > 0 { out.push_str(", "); }
            let (mut a, mut b) = (0i128, 0i128);
            for k in 0..4 {
                let (t1, t2) = (im.g1[k][c] as i128, im.g2[k][c] as i128);
                a += h.0[r][k] * t1 + 5 * h.1[r][k] * t2;
                b += h.0[r][k] * t2 + h.1[r][k] * t1;
            }
            let g = gcd_u128(gcd_u128(a.unsigned_abs(), b.unsigned_abs()), dd as u128).max(1) as i128;
            let _ = write!(out, "[{}, {}, {}]", a / g, b / g, dd / g);
        }
        out.push(']');
    }
    out.push(']');
    out
}

fn build_anchors(model: &c600_jumble::model::Model, slot_of: &[u32], members: &[u32]) -> Vec<(usize, Vec<u32>)> {
    if members.len() == 1 {
        return vec![(model.signature(slot_of[members[0] as usize] as usize)[0] as usize, vec![members[0]])];
    }
    let (mut counts, mut touched, mut total) = ([0u32; POLES], Vec::with_capacity(64), 0usize);
    for &p in members {
        for &c in model.signature(slot_of[p as usize] as usize) {
            if counts[c as usize] == 0 { touched.push(c); }
            counts[c as usize] += 1;
            total += 1;
        }
    }
    let (mut start, mut cursor, mut off) = ([0u32; POLES], [0u32; POLES], 0u32);
    for &c in &touched {
        (start[c as usize], cursor[c as usize]) = (off, off);
        off += counts[c as usize];
    }
    let mut by_pole = vec![0u32; total];
    for (idx, &p) in members.iter().enumerate() {
        for &c in model.signature(slot_of[p as usize] as usize) {
            by_pole[cursor[c as usize] as usize] = idx as u32;
            cursor[c as usize] += 1;
        }
    }
    let (mut taken, mut rem, mut out) = (vec![false; members.len()], members.len(), Vec::new());
    while rem > 0 {
        let (mut best, mut a) = (0u32, usize::MAX);
        for &c in &touched {
            let cnt = counts[c as usize];
            if cnt > best || (cnt == best && cnt > 0 && (c as usize) < a) { (best, a) = (cnt, c as usize); }
        }
        let mut sel = Vec::with_capacity(best as usize);
        for &idx in &by_pole[start[a] as usize..cursor[a] as usize] {
            if !std::mem::replace(&mut taken[idx as usize], true) {
                rem -= 1;
                let p = members[idx as usize];
                sel.push(p);
                model.signature(slot_of[p as usize] as usize).iter().for_each(|&c| counts[c as usize] -= 1);
            }
        }
        out.push((a, sel));
    }
    out
}

impl Poses {
    pub fn off_lattice(&self) -> bool { self.cosets.len() > 1 }

    pub fn solved() -> Self {
        Self {
            cosets: vec![None],
            coset_lookup: HashMap::new(),
            coset_of: vec![0; PIECES],
            k_of: vec![0; PIECES],
            slot_of: (0..PIECES as u32).collect(),
            occupant: (0..PIECES).collect(),
            anchors: HashMap::new(),
            exits: HashMap::new(),
        }
    }

    pub fn are_solved(&self) -> bool {
        self.coset_of.iter().zip(&self.k_of).all(|(&u, &k)| u == 0 && k == 0)
    }

    fn intern_coset(&mut self, mat: Mat4) -> u32 {
        if let Some(&u) = self.coset_lookup.get(&mat) {
            return u;
        }
        let u = self.cosets.len() as u32;
        self.cosets.push(Some(Coset::of(mat.clone())));
        self.coset_lookup.insert(mat, u);
        u
    }

    fn compact_cosets(&mut self) {
        let mut used = vec![false; self.cosets.len()];
        used[0] = true;
        for &u in &self.coset_of {
            used[u as usize] = true;
        }
        if used.iter().all(|&b| b) {
            return;
        }
        let mut remap = vec![u32::MAX; self.cosets.len()];
        let mut kept = Vec::with_capacity(self.cosets.len());
        for (i, c) in std::mem::take(&mut self.cosets).into_iter().enumerate() {
            if used[i] {
                remap[i] = kept.len() as u32;
                kept.push(c);
            }
        }
        self.cosets = kept;
        for u in &mut self.coset_of {
            *u = remap[*u as usize];
        }
        self.coset_lookup.retain(|_, u| used[*u as usize]);
        for u in self.coset_lookup.values_mut() {
            *u = remap[*u as usize];
        }
        self.anchors = std::mem::take(&mut self.anchors)
            .into_iter()
            .filter_map(|(u, a)| (used[u as usize]).then(|| (remap[u as usize], a)))
            .collect();
    }

    fn pose_eq(&self, ctx: &Context, p: usize, old: &(Option<Arc<Mat4>>, u16)) -> bool {
        let (u, k) = (self.coset_of[p] as usize, self.k_of[p]);
        match (&old.0, u == 0) {
            (None, true) => old.1 == k,
            (None, false) | (Some(_), true) => false,
            (Some(oh), false) => {
                let nh = &self.cosets[u].as_ref().expect("coset").mat;
                if old.1 == k && oh == nh {
                    return true;
                }
                q5::matmul(oh, ctx.kplus.matrix(old.1, &ctx.model)) == q5::matmul(nh, ctx.kplus.matrix(k, &ctx.model))
            }
        }
    }

    /// Independent exact cut classification on the judge's factored coset/slot state.
    fn classify_cut(&mut self, ctx: &Context, e: usize) -> Result<Vec<u32>> {
        let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
        let mut inside = Vec::new();
        let mut groups: Vec<Vec<u32>> = vec![Vec::new(); self.cosets.len()];
        for p in 0..PIECES {
            let u = self.coset_of[p] as usize;
            if u == 0 {
                if model.in_sig(self.slot_of[p] as usize, e) {
                    inside.push(p as u32);
                }
            } else {
                groups[u].push(p as u32);
            }
        }
        let (pole, pole_iv) = (&model.poles[e], &model.pole_iv[e]);
        for (u, members) in groups.into_iter().enumerate().skip(1) {
            if members.is_empty() {
                continue;
            }
            let anchors = self
                .anchors
                .entry(u as u32)
                .or_insert_with(|| build_anchors(model, &self.slot_of, &members));
            let coset = self.cosets[u].as_ref().expect("coset");
            let y_iv = coset.iv.as_ref().and_then(|iv| iv_pullback(iv, pole_iv));
            let exact: OnceCell<Evaluator> = OnceCell::new();
            for (anchor, sub) in anchors.iter() {
                match eval_cut(y_iv, &exact, &coset.mat, pole, None, reg.cap_vform(*anchor, kp, model), reg.cap_iv(*anchor, kp, model)) {
                    Class::In(_) => inside.extend_from_slice(sub),
                    Class::Out(_) => {}
                    Class::Straddle { .. } => {
                        for &p in sub {
                            let (o, k) = reg.rep_of(self.slot_of[p as usize] as usize);
                            match eval_cut(
                                y_iv,
                                &exact,
                                &coset.mat,
                                pole,
                                Some((kp.int_matrix(k, model), kp.int_mat_iv(k, model))),
                                &reg.rep_vform[o],
                                reg.rep_iv[o].as_deref(),
                            ) {
                                Class::In(_) => inside.push(p),
                                Class::Out(_) => {}
                                _ => return Err(bad("blocked Jumble cut")),
                            }
                        }
                    }
                    Class::Uncertain(_) => return Err(bad("blocked Jumble cut")),
                }
            }
        }
        Ok(inside)
    }

    // Retained turns after an exit also move invisible frames. Never
    // reconstruct a pose from a sticker permutation.
    pub fn retained(&mut self, exact: &Exact, moves: &[i32]) -> Result<()> {
        ensure(self.cosets.len() == 1, "non-lattice Full pose")?;
        let ctx = &exact.ctx;
        let table = levels::tables(ctx).map_err(engine)?;
        let mut next = Vec::new();
        for &m in moves {
            let twist = levels::primitive(ctx, m as i64).map_err(engine)?;
            let t = twist.kidx.ok_or_else(|| bad("non-lattice primitive"))?;
            let after = ctx.kplus.products(t);
            for &c in ctx.model.cap_members(twist.grip) {
                let p = self.occupant[c as usize];
                self.k_of[p] = after[self.k_of[p] as usize];
                let to = table.image(ctx, c as usize, t);
                self.slot_of[p] = to;
                next.push((to as usize, p));
            }
            for (c, p) in next.drain(..) {
                self.occupant[c] = p;
            }
        }
        Ok(())
    }

    /// The pieces that a closed lock holds now ([`Layers::held`]).
    pub fn held(&self, exact: &Exact, layers: &Layers, own: &[usize]) -> Result<Vec<bool>> {
        let orbits = &exact.ctx.model.orbit_id;
        let place = |p: usize| match orbits[p] {
            ..0 => Some(p),
            _ => (self.coset_of[p] == 0).then(|| self.slot_of[p] as usize),
        };
        layers.held(own, PIECES, |p| orbits[p] as usize, place, |p| p)
    }

    pub fn apply(&mut self, exact: &Exact, tx: &Value, undo: bool, held: &[bool], strict: bool) -> Result<Effect> {
        self.turn(exact, &exact.twists(tx, undo)?, held, strict)
    }

    /// Turns the poses, and proves that none of the pieces `held` ends in another pose, and under Strict that no twist
    /// takes one along.
    pub fn turn(&mut self, exact: &Exact, word: &[Twist], held: &[bool], strict: bool) -> Result<Effect> {
        let ctx = &exact.ctx;
        let table = levels::tables(ctx).map_err(engine)?;
        let protected = |p: usize| held.get(p) == Some(&true);
        let mut before: HashMap<usize, (Option<Arc<Mat4>>, u16)> = HashMap::new();
        let mut steps = Vec::new();
        let mut hash = Sha256::new();
        let mut carried = Vec::new();
        for t in word {
            if self.cosets.len() == 1 && t.kidx.is_some() {
                let tk = t.kidx.unwrap();
                let after = ctx.kplus.products(tk);
                carried.clear();
                for &c in ctx.model.cap_members(t.grip) {
                    let p = self.occupant[c as usize];
                    ensure(!strict || !protected(p), "protected pose prefix")?;
                    before.entry(p).or_insert((None, self.k_of[p]));
                    self.k_of[p] = after[self.k_of[p] as usize];
                    let to = table.image(ctx, c as usize, tk);
                    self.slot_of[p] = to;
                    carried.push((to as usize, p));
                }
                for &(c, p) in &carried {
                    self.occupant[c] = p;
                }
            } else {
                let was_lattice = self.cosets.len() == 1;
                let inside = self.classify_cut(ctx, t.grip)?;
                let mut action: HashMap<u32, (u32, Option<u16>)> = HashMap::new();
                for &piece in &inside {
                    let p = piece as usize;
                    ensure(!strict || !protected(p), "protected pose prefix")?;
                    let u = self.coset_of[p];
                    before
                        .entry(p)
                        .or_insert_with(|| (self.cosets[u as usize].as_ref().map(|c| c.mat.clone()), self.k_of[p]));
                    let (new_u, q) = match action.get(&u) {
                        Some(&entry) => entry,
                        None => {
                            let entry = match (u, t.kidx) {
                                (0, Some(tk)) => (0, Some(tk)),
                                (0, None) => (self.intern_coset((*t.matrix).clone()), None),
                                (u, Some(_)) => {
                                    let m = q5::matmul(&t.matrix, &self.cosets[u as usize].as_ref().unwrap().mat);
                                    (self.intern_coset(m), None)
                                }
                                (u, None) => {
                                    let m = q5::matmul(&t.matrix, &self.cosets[u as usize].as_ref().unwrap().mat);
                                    match ctx.kplus.index_of_matrix(&m, &ctx.model) {
                                        Some(q) => (0, Some(q)),
                                        None => (self.intern_coset(m), None),
                                    }
                                }
                            };
                            action.insert(u, entry);
                            entry
                        }
                    };
                    self.coset_of[p] = new_u;
                    if let Some(q) = q {
                        if q != 0 {
                            self.k_of[p] = ctx.kplus.compose(q, self.k_of[p]);
                            self.slot_of[p] = table.image(ctx, self.slot_of[p] as usize, q);
                        }
                    }
                }
                for (&u, &(nu, _)) in &action {
                    self.anchors.remove(&u);
                    self.anchors.remove(&nu);
                }
                self.compact_cosets();
                if !was_lattice && self.cosets.len() == 1 {
                    for p in 0..PIECES {
                        self.occupant[self.slot_of[p] as usize] = p;
                    }
                }
            }
            feed(&mut hash, t);
            steps.push(object([("cap", int(t.grip as u64)), ("matrix", q5::matrix_json(&t.matrix))]));
        }
        let mut size = 0;
        for (p, old) in before {
            if !self.pose_eq(ctx, p, &old) {
                ensure(!protected(p), "protected pose net")?;
                size += 1;
            }
        }
        Ok(Effect { steps, size, literal: hex(&hash.finish()), ..Effect::default() })
    }

    pub fn hash(&self, exact: &Exact) -> String {
        let ctx = &exact.ctx;
        let mut moved: Vec<(u32, u16, u32)> = Vec::new();
        for p in 0..PIECES {
            let (u, k) = (self.coset_of[p], self.k_of[p]);
            if u != 0 || k != 0 {
                moved.push((u, k, p as u32));
            }
        }
        moved.sort_unstable();
        let mut runs: Vec<(Cow<str>, usize, usize)> = Vec::new();
        let mut cached_i128: Option<(u32, Option<([[i128; 4]; 4], [[i128; 4]; 4], i128)>)> = None;
        let mut i = 0;
        while i < moved.len() {
            let (u, k, _) = moved[i];
            let start = i;
            i += 1;
            while i < moved.len() && moved[i].0 == u && moved[i].1 == k {
                i += 1;
            }
            let key: Cow<str> = if u == 0 {
                Cow::Borrowed(ctx.kplus.text(k, &ctx.model))
            } else {
                let coset = self.cosets[u as usize].as_ref().expect("coset");
                if k == 0 {
                    Cow::Borrowed(&coset.text)
                } else {
                    if cached_i128.as_ref().is_none_or(|(cu, _)| *cu != u) {
                        cached_i128 = Some((u, mat_i128(&coset.mat)));
                    }
                    let s = match &cached_i128.as_ref().unwrap().1 {
                        Some(h) => spaced_mul_i128(h, ctx.kplus.int_matrix(k, &ctx.model)),
                        None => q5::matrix_spaced(&q5::matmul(&coset.mat, ctx.kplus.matrix(k, &ctx.model))),
                    };
                    Cow::Owned(s)
                }
            };
            runs.push((key, start, i));
        }
        runs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut hash = Sha256::new();
        let mut r = 0;
        while r < runs.len() {
            let key = &runs[r].0;
            let mut end_r = r + 1;
            while end_r < runs.len() && runs[end_r].0 == *key {
                end_r += 1;
            }
            hash.update(key.as_bytes());
            if end_r == r + 1 {
                for &(_, _, p) in &moved[runs[r].1..runs[r].2] {
                    hash.update(&p.to_le_bytes());
                }
            } else {
                let mut merged: Vec<u32> = Vec::new();
                for &(_, s, e) in &runs[r..end_r] {
                    merged.extend(moved[s..e].iter().map(|&(_, _, p)| p));
                }
                merged.sort_unstable();
                for p in merged {
                    hash.update(&p.to_le_bytes());
                }
            }
            r = end_r;
        }
        hex(&hash.finish())
    }

    pub fn project(&mut self, exact: &Exact, exit: bool) -> Result<Vec<i32>> {
        ensure(self.cosets.len() == 1, "incomplete exit labels")?;
        let ctx = &exact.ctx;
        let pieces: Vec<Pose> = self.k_of.iter().map(|&k| Pose::K(k)).collect();
        let state = levels::state_of(ctx, Some(exact.menu.clone()), &pieces).map_err(engine)?;
        let Partial::Total(labels) = levels::labels(ctx, &state).map_err(engine)? else {
            return Err(bad("incomplete exit labels"));
        };
        if exit {
            ensure(levels::displaced_centres(ctx, &state).map_err(engine)?.is_empty(), "displaced centres")?;
            ensure(
                matches!(nu::value(ctx,&state).map_err(engine)?,Partial::Total(v) if v.values().iter().all(|&n| n==0)),
                "nonzero or undefined exit invariant",
            )?;
        }
        for p in 0..PIECES {
            self.occupant[self.slot_of[p] as usize] = p;
        }
        Ok(labels.labels)
    }

    // Entry proves the retained suffix since the last active exit. Exit
    // binds the whole active exact word, even across previous episodes. Both
    // read the branch from that exit on, so each letter is read once or twice.
    pub fn witness(
        &mut self,
        exact: &Exact,
        kernel: &Kernel,
        index: &mut Index,
        action: &Value,
        first: bool,
    ) -> Result<()> {
        let crossing = field(action, "crossing")?;
        ensure(field(crossing, "identity")? == &exact.identity, "crossing identity")?;
        let exit = string(action, "kind")? == "exit";
        let (mut since, mut root) = (Vec::new(), index.head);
        while root != 0 && !self.exits.contains_key(&root) {
            since.push(root);
            root = index.get(root)?.parent;
        }
        let (mut count, mut hash, mut episode) = (0, Sha256::new(), 0);
        if let Some(last) = self.exits.get(&root).filter(|_| exit) {
            (count, hash) = (last.count, last.word.clone());
        }
        for at in since.into_iter().rev() {
            let tx = index.action(at)?;
            match string(&tx, "kind")? {
                "commit" => {
                    let moves = letters(kernel, &tx)?;
                    if first {
                        self.retained(exact, &moves)?;
                    }
                    count += moves.len() as u64;
                    for m in moves {
                        if exit {
                            feed(&mut hash, &levels::primitive(&exact.ctx, m as i64).map_err(engine)?);
                        } else {
                            hash.update(&m.to_le_bytes());
                        }
                    }
                }
                "crossing" => episode = at,
                "exit" => return Err(bad("an exit without its witness")),
                "jumble_move" | "jumble_word" if exit => {
                    for t in exact.twists(&tx, false)? {
                        feed(&mut hash, &t);
                        count += 1;
                    }
                }
                _ => {}
            }
        }
        let witness = if exit {
            ensure(string(crossing, "episode")? == format!("e{episode}"), "exit episode")?;
            let cert = field(crossing, "certificate")?;
            ensure(
                string(cert, "contract_revision")? == CONTRACT_REVISION
                    && string(cert, "program")? == nu::CERTIFICATE_PROGRAM_SHA256
                    && string(cert, "c5_convention")? == nu::C5_CONVENTION,
                "exit certificate identity",
            )?;
            field(crossing, "journal")?
        } else {
            ensure(
                match self.exits.get(&root) {
                    Some(last) => {
                        string(crossing, "entrance")? == "exit_root"
                            && string(crossing, "crossing")? == format!("e{root}")
                            && string(crossing, "exit")? == last.record
                    }
                    None => string(crossing, "entrance")? == "solved_witness",
                },
                "Jumble entrance",
            )?;
            crossing
        };
        ensure(
            nat(witness, "letters")? == count && string(witness, "word")? == hex(&hash.clone().finish()),
            "crossing word",
        )?;
        if exit {
            let record = sha256_hex(crossing.canonical().as_bytes());
            self.exits.insert(nat(action, "order")?, Exit { word: hash, count, record });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> usize {
            let over = n.wrapping_neg() % n;
            loop {
                let d = self.next();
                if d >= over {
                    return (d % n) as usize;
                }
            }
        }
    }

    /// Flat test-only reference: one exact 4x4 matrix per piece, no cosets, no slots, no anchors.
    struct FlatPoses {
        id: Arc<Mat4>,
        mats: Vec<Arc<Mat4>>,
    }

    impl FlatPoses {
        fn solved() -> Self {
            let id = Arc::new(q5::identity4());
            Self { mats: vec![Arc::clone(&id); PIECES], id }
        }

        fn are_solved(&self) -> bool {
            self.mats.iter().all(|m| Arc::ptr_eq(m, &self.id) || **m == *self.id)
        }

        fn classify_cut(&self, ctx: &Context, e: usize) -> std::result::Result<Vec<u32>, ()> {
            let (model, kp, reg) = (&ctx.model, &ctx.kplus, &ctx.regions);
            let mut inside = Vec::new();
            let mut by_ptr: HashMap<usize, (&Mat4, Vec<u32>)> = HashMap::new();
            for (p, m) in self.mats.iter().enumerate() {
                if Arc::ptr_eq(m, &self.id) {
                    if model.in_sig(p, e) {
                        inside.push(p as u32);
                    }
                    continue;
                }
                let key = Arc::as_ptr(m) as usize;
                by_ptr.entry(key).or_insert_with(|| (m.as_ref(), Vec::new())).1.push(p as u32);
            }
            let (pole, pole_iv) = (&model.poles[e], &model.pole_iv[e]);
            for (_, (m, members)) in by_ptr {
                let y = pullback(m, pole);
                if let Some(f) = model.pole_of(&y) {
                    for p in members {
                        if model.in_sig(p as usize, f) {
                            inside.push(p);
                        }
                    }
                    continue;
                }
                let y_iv = mat_iv(m).and_then(|iv| iv_pullback(&iv, pole_iv));
                let exact: OnceCell<Evaluator> = OnceCell::new();
                for p in members {
                    let (o, k) = reg.rep_of(p as usize);
                    match eval_cut(
                        y_iv,
                        &exact,
                        m,
                        pole,
                        Some((kp.int_matrix(k, model), kp.int_mat_iv(k, model))),
                        &reg.rep_vform[o],
                        reg.rep_iv[o].as_deref(),
                    ) {
                        Class::In(_) => inside.push(p),
                        Class::Out(_) => {}
                        Class::Straddle { .. } | Class::Uncertain(_) => return Err(()),
                    }
                }
            }
            inside.sort_unstable();
            Ok(inside)
        }

        fn apply_twist(&mut self, ctx: &Context, t: &Twist) -> std::result::Result<Vec<u32>, ()> {
            let inside = self.classify_cut(ctx, t.grip)?;
            let mut cache: HashMap<usize, Arc<Mat4>> = HashMap::new();
            for &p in &inside {
                let key = Arc::as_ptr(&self.mats[p as usize]) as usize;
                let new_m = match cache.get(&key) {
                    Some(m) => Arc::clone(m),
                    None => {
                        let prod = q5::matmul(&t.matrix, self.mats[p as usize].as_ref());
                        let arc = if prod == *self.id { Arc::clone(&self.id) } else { Arc::new(prod) };
                        cache.insert(key, Arc::clone(&arc));
                        arc
                    }
                };
                self.mats[p as usize] = new_m;
            }
            Ok(inside)
        }

        fn digest(&self) -> String {
            let mut text_cache: HashMap<usize, Option<String>> = HashMap::new();
            let mut groups: HashMap<String, Vec<u32>> = HashMap::new();
            for (p, m) in self.mats.iter().enumerate() {
                if Arc::ptr_eq(m, &self.id) {
                    continue;
                }
                let key = Arc::as_ptr(m) as usize;
                let text = text_cache
                    .entry(key)
                    .or_insert_with(|| (**m != *self.id).then(|| q5::matrix_spaced(m)));
                if let Some(s) = text {
                    groups.entry(s.clone()).or_default().push(p as u32);
                }
            }
            let mut items: Vec<(String, Vec<u32>)> = groups.into_iter().collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            let mut hash = Sha256::new();
            for (key, members) in items {
                hash.update(key.as_bytes());
                for p in members {
                    hash.update(&p.to_le_bytes());
                }
            }
            hex(&hash.finish())
        }
    }

    fn poses_matrix(poses: &Poses, ctx: &Context, p: usize) -> Mat4 {
        let u = poses.coset_of[p] as usize;
        let k = poses.k_of[p];
        if u == 0 {
            ctx.kplus.matrix(k, &ctx.model).clone()
        } else {
            let h = &poses.cosets[u].as_ref().expect("coset").mat;
            if k == 0 {
                (**h).clone()
            } else {
                q5::matmul(h, ctx.kplus.matrix(k, &ctx.model))
            }
        }
    }

    fn rotation_tx(exact: &Exact, cap: usize, item: usize) -> Value {
        let pin = MenuPin { set: exact.menu.identity.clone(), order: exact.menu.order.clone() };
        let request = menu_request(&exact.menu.identity, &exact.menu.order, item as u64);
        let binding = Binding { request, cap: cap as u32, operation: Operation::MenuDirect, menu: Some(pin) };
        let res = rotation::resolve(&exact.ctx, Some(&exact.menu), &binding).expect("resolve");
        object([("rotation", res.to_json())])
    }

    fn compare_all(poses: &mut Poses, flat: &FlatPoses, exact: &Exact, probe_caps: &[usize], tag: &str) {
        assert_eq!(poses.are_solved(), flat.are_solved(), "{tag}: solved");
        assert_eq!(poses.hash(exact), flat.digest(), "{tag}: digest");
        let mut verified: HashMap<(u32, u16, usize), bool> = HashMap::new();
        for p in 0..PIECES {
            let (u, k) = (poses.coset_of[p], poses.k_of[p]);
            let ptr = Arc::as_ptr(&flat.mats[p]) as usize;
            if u == 0 && k == 0 && Arc::ptr_eq(&flat.mats[p], &flat.id) {
                continue;
            }
            let ok = *verified
                .entry((u, k, ptr))
                .or_insert_with(|| poses_matrix(poses, &exact.ctx, p) == *flat.mats[p]);
            assert!(ok, "{tag}: pose of piece {p}");
        }
        for &cap in probe_caps {
            let got = poses.classify_cut(&exact.ctx, cap).map(|mut v| {
                v.sort_unstable();
                v
            });
            let want = flat.classify_cut(&exact.ctx, cap);
            match (got, want) {
                (Ok(g), Ok(w)) => assert_eq!(g, w, "{tag}: cap {cap} inside"),
                (Err(_), Err(())) => {}
                (g, w) => panic!("{tag}: cap {cap} admissibility mismatch: poses={:?}, flat={:?}", g.is_ok(), w.is_ok()),
            }
        }
    }

    #[test]
    fn poses_match_flat_reference_across_60_seeded_words() {
        let exact = Exact::load(model::root().unwrap()).expect("load exact");
        let id4 = q5::identity4();
        let non_id: Vec<usize> =
            exact.menu.items.iter().enumerate().filter(|(_, (_, m))| *m != id4).map(|(i, _)| i).collect();
        let lattice_items: Vec<usize> = exact
            .menu
            .items
            .iter()
            .enumerate()
            .filter(|(_, (_, m))| *m != id4 && exact.ctx.kplus.index_of_matrix(m, &exact.ctx.model).is_some())
            .map(|(i, _)| i)
            .collect();
        let off_items: Vec<usize> = exact
            .menu
            .items
            .iter()
            .enumerate()
            .filter(|(_, (_, m))| exact.ctx.kplus.index_of_matrix(m, &exact.ctx.model).is_none())
            .map(|(i, _)| i)
            .collect();
        let inv: Vec<usize> = exact
            .menu
            .items
            .iter()
            .map(|(_, m)| {
                let t = q5::transpose(m);
                exact.menu.items.iter().position(|(_, n)| *n == t).expect("inverse")
            })
            .collect();
        assert!(!lattice_items.is_empty() && !off_items.is_empty());

        // Precompute one neighbor cap per cap (shares pieces at solved, so turning one off-lattice blocks the other).
        let neighbor: Vec<usize> = (0..POLES)
            .map(|c| {
                let first = exact.ctx.model.cap_members(c)[0] as usize;
                exact
                    .ctx
                    .model
                    .signature(first)
                    .iter()
                    .map(|&e| e as usize)
                    .find(|&e| e != c)
                    .unwrap_or((c + 1) % POLES)
            })
            .collect();

        let mut rng = Rng(0x2026_1226_F1A7_0060);
        let mut words_left_lattice = 0usize;
        let mut words_returned_lattice = 0usize;
        let mut words_returned_solved = 0usize;
        let mut blocked_seen = 0usize;
        let mut admissible_seen = 0usize;

        for seed in 0..64usize {
            let mut poses = Poses::solved();
            let mut flat = FlatPoses::solved();
            let mut applied: Vec<(usize, usize)> = Vec::new();
            let mut left_lattice = false;

            // Optional retained prefix on half the words.
            if seed % 2 == 1 {
                let mut ret = Vec::new();
                for _ in 0..3 {
                    let g = 1 + rng.below(1200) as i32;
                    let m = if g % 2 == 0 && rng.below(2) == 1 { -g } else { g };
                    ret.push(m);
                }
                poses.retained(&exact, &ret).expect("retained");
                for &m in &ret {
                    let tw = levels::primitive(&exact.ctx, m as i64).expect("prim");
                    flat.apply_twist(&exact.ctx, &tw).expect("flat retained");
                }
                compare_all(&mut poses, &flat, &exact, &[0, (seed * 7) % POLES], &format!("w={seed} retained"));
            }

            // Forward steps: mix off-lattice jumble items, lattice items, blocked-neighbor probes, and random menu items.
            let target_steps = if seed % 4 == 0 { 4 } else { 3 };
            let mut tries = 0usize;
            while applied.len() < target_steps && tries < 30 {
                tries += 1;
                let cap = if tries == 2 && !applied.is_empty() {
                    neighbor[applied[0].0]
                } else {
                    rng.below(POLES as u64)
                };
                let item = match (applied.len(), seed % 3) {
                    (0, _) => off_items[rng.below(off_items.len() as u64)],
                    (1, 0) | (2, 1) => lattice_items[rng.below(lattice_items.len() as u64)],
                    _ => non_id[rng.below(non_id.len() as u64)],
                };
                let tw = exact.menu.item_at(&exact.ctx, cap, item).expect("item_at");
                let tx = rotation_tx(&exact, cap, item);
                let got_res = poses.apply(&exact, &tx, false, &[], false);
                let want_res = flat.apply_twist(&exact.ctx, &tw);
                match (got_res, want_res) {
                    (Ok(_), Ok(_)) => {
                        admissible_seen += 1;
                        applied.push((cap, item));
                        if poses.cosets.len() > 1 {
                            left_lattice = true;
                        }
                    }
                    (Err(_), Err(())) => {
                        blocked_seen += 1;
                    }
                    (g, w) => panic!("w={seed} try={tries} cap={cap} item={item}: poses={:?}, flat={:?}", g.is_ok(), w.is_ok()),
                }
                let next_cap = if tries == 1 { neighbor[cap] } else { (cap + 1 + seed) % POLES };
                compare_all(&mut poses, &flat, &exact, &[next_cap], &format!("w={seed} fwd try={tries}"));
            }

            if left_lattice {
                words_left_lattice += 1;
            }

            // Unwind applied turns in reverse so the state returns to the lattice (and to solved when no prefix).
            for &(cap, item) in applied.iter().rev() {
                let inv_item = inv[item];
                let tw = exact.menu.item_at(&exact.ctx, cap, inv_item).expect("inv item_at");
                let tx = rotation_tx(&exact, cap, inv_item);
                poses.apply(&exact, &tx, false, &[], false).expect("unwind poses");
                flat.apply_twist(&exact.ctx, &tw).expect("unwind flat");
                compare_all(&mut poses, &flat, &exact, &[(cap + 13) % POLES], &format!("w={seed} unwind"));
            }
            if left_lattice && poses.cosets.len() == 1 {
                words_returned_lattice += 1;
            }
            if seed % 2 == 0 {
                assert!(poses.are_solved() && flat.are_solved(), "w={seed} back at solved");
                words_returned_solved += 1;
            }
        }

        assert!(words_left_lattice >= 60, "words_left_lattice={words_left_lattice}");
        assert!(words_returned_lattice >= 60, "words_returned_lattice={words_returned_lattice}");
        assert!(words_returned_solved >= 30, "words_returned_solved={words_returned_solved}");
        assert!(admissible_seen >= 180, "admissible_seen={admissible_seen}");
        assert!(blocked_seen >= 20, "blocked_seen={blocked_seen}");
    }
}
