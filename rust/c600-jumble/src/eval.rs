//! The exact sign kernel: signs of y·v − κ for a pulled-back cut normal y = Gᵀn_e over vertex sets.
//!
//! All poles share |n|² = 12 + 4√5, so the sign of h_e(G v) is the sign of y·v − κ with κ = (1452 + 484√5)/125.
//! A row is evaluated in 128-bit integers when every product fits, and in big integers otherwise; both give the
//! exact sign.

use std::sync::OnceLock;

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::kplus::IntMat;
use crate::model::KAPPA_FORM;
use crate::q5::{dot, int_form, sign5, sign5_small, Mat4, Vec4, Q5, SMALL_LIMIT};
use crate::regions::VForm;

/// Fixed-point shift for proven integer intervals: `lo / 2^40 <= x <= hi / 2^40`.
pub const IV_SHIFT: u32 = 40;
const IV_SCALE: i128 = 1i128 << IV_SHIFT;
/// Proven floor and ceil of `sqrt(5) * 2^40`: `SQRT5_LO^2 < 5 * 2^80 < SQRT5_HI^2`.
pub const SQRT5_LO: i128 = 2_458_582_741_758;
pub const SQRT5_HI: i128 = 2_458_582_741_759;
/// Proven enclosure of `kappa * 2^40` where `kappa = (1452 + 484*sqrt(5)) / 125`.
pub const KAPPA_IV: (i128, i128) = (
    ((KAPPA_FORM.0 as i128) << IV_SHIFT) / (KAPPA_FORM.2 as i128)
        + ((KAPPA_FORM.1 as i128) * SQRT5_LO + (((KAPPA_FORM.0 as i128) << IV_SHIFT) % (KAPPA_FORM.2 as i128)))
            / (KAPPA_FORM.2 as i128),
    (((KAPPA_FORM.0 as i128) << IV_SHIFT) + (KAPPA_FORM.1 as i128) * SQRT5_HI + (KAPPA_FORM.2 as i128) - 1)
        / (KAPPA_FORM.2 as i128),
);
/// Maximum magnitude of a stored interval endpoint (`16 * 2^40`); any square is `< 2^89 << 2^126`.
pub const IV_BOUND: i64 = 1i64 << 44;

pub type Iv = (i64, i64);
pub type Iv4 = [Iv; 4];
pub type IvMat = [[Iv; 4]; 4];

/// Common-denominator exact integer form `(G1 + G2*sqrt(5)) / D` of a matrix with small entries (`|v| < 2^45`).
#[derive(Clone, Debug)]
pub struct SmallMat {
    pub g1: [[i64; 4]; 4],
    pub g2: [[i64; 4]; 4],
    pub d: i64,
}

const SMALL_MAT_LIMIT: u64 = 1u64 << 45;

impl SmallMat {
    pub fn from_mat4(m: &Mat4) -> Option<SmallMat> {
        let mut d = BigInt::one();
        for row in m {
            for x in row {
                d = d.lcm(x.d());
                if d.bits() > 45 {
                    return None;
                }
            }
        }
        let d_i64 = d.to_i64().filter(|&v| v > 0 && (v as u64) < SMALL_MAT_LIMIT)?;
        let mut g1 = [[0i64; 4]; 4];
        let mut g2 = [[0i64; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                let scale = &d / m[i][j].d();
                let a = (m[i][j].a() * &scale).to_i64().filter(|v| v.unsigned_abs() < SMALL_MAT_LIMIT)?;
                let b = (m[i][j].b() * &scale).to_i64().filter(|v| v.unsigned_abs() < SMALL_MAT_LIMIT)?;
                g1[i][j] = a;
                g2[i][j] = b;
            }
        }
        Some(SmallMat { g1, g2, d: d_i64 })
    }
}

/// Exact integer interval `[lo, hi]` at scale `2^40` for `(a + b*sqrt(5)) / d` (`d > 0`).
/// Uses `i128` when small and non-canceling, and exact `BigInt::sqrt()` otherwise so `hi - lo <= 2` always.
pub fn q5_iv(x: &Q5) -> Option<Iv> {
    if let (Some(a), Some(b), Some(d)) = (x.a().to_i64(), x.b().to_i64(), x.d().to_i64()) {
        if d > 0 && b.unsigned_abs() <= d as u64 && a.unsigned_abs() < (1u64 << 48) {
            return int_q5_iv(a, b, d);
        }
    }
    let (d, a_sh) = (x.d(), x.a() << (IV_SHIFT as usize));
    let (num_lo, num_hi) = if x.b().is_zero() {
        (a_sh.clone(), a_sh)
    } else {
        let r = ((BigInt::from(5) * x.b() * x.b()) << (2 * IV_SHIFT as usize)).sqrt();
        if x.b().is_positive() {
            (&a_sh + &r, &a_sh + &r + BigInt::one())
        } else {
            (&a_sh - &r - BigInt::one(), &a_sh - &r)
        }
    };
    let (lo, hi) = (num_lo.div_floor(d).to_i64()?, num_hi.div_ceil(d).to_i64()?);
    (lo >= -IV_BOUND && hi <= IV_BOUND).then_some((lo, hi))
}

/// Fast `i128` interval for `(a + b*sqrt(5)) / d` (`d > 0`) when `|b| <= d` and no overflow occurs.
pub fn int_q5_iv(a: i64, b: i64, d: i64) -> Option<Iv> {
    if d <= 0 {
        return None;
    }
    let d128 = d as i128;
    let a_sh = (a as i128).checked_shl(IV_SHIFT)?;
    let (b_lo, b_hi) = if b >= 0 {
        ((b as i128).checked_mul(SQRT5_LO)?, (b as i128).checked_mul(SQRT5_HI)?)
    } else {
        ((b as i128).checked_mul(SQRT5_HI)?, (b as i128).checked_mul(SQRT5_LO)?)
    };
    let lo = i64::try_from(a_sh.checked_add(b_lo)?.div_euclid(d128)).ok()?;
    let hi = i64::try_from(a_sh.checked_add(b_hi)?.checked_add(d128 - 1)?.div_euclid(d128)).ok()?;
    (lo >= -IV_BOUND && hi <= IV_BOUND).then_some((lo, hi))
}

fn int_entry_iv(a: i64, b: i64, d: i64) -> Option<Iv> {
    if d > 0 && b.unsigned_abs() <= d as u64 {
        int_q5_iv(a, b, d)
    } else {
        q5_iv(&Q5::of(a, b, d))
    }
}

pub fn mat_iv(m: &Mat4) -> Option<IvMat> {
    let mut out = [[(0i64, 0i64); 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = q5_iv(&m[i][j])?;
        }
    }
    Some(out)
}

pub fn int_mat_to_iv(m: &IntMat) -> Option<IvMat> {
    let mut out = [[(0i64, 0i64); 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] = int_entry_iv(m.g1[i][j], m.g2[i][j], m.d)?;
        }
    }
    Some(out)
}

pub fn vform_iv(v: &VForm) -> Option<Vec<Iv4>> {
    v.rows
        .iter()
        .map(|r| {
            Some([
                int_entry_iv(r[0], r[4], v.e)?,
                int_entry_iv(r[1], r[5], v.e)?,
                int_entry_iv(r[2], r[6], v.e)?,
                int_entry_iv(r[3], r[7], v.e)?,
            ])
        })
        .collect()
}

/// Proven overflow-free interval product `(a * b) / 2^40` for any `i64` endpoints:
/// `|a_i * b_j| <= 2^126` and `p_hi + (2^40 - 1) < i128::MAX`, so no `i128` operation can overflow.
#[inline]
pub fn iv_mul_shift(a: Iv, b: Iv) -> (i128, i128) {
    let (a0, a1, b0, b1) = (a.0 as i128, a.1 as i128, b.0 as i128, b.1 as i128);
    let (p0, p1, p2, p3) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    (p0.min(p1).min(p2.min(p3)) >> IV_SHIFT, (p0.max(p1).max(p2.max(p3)) + (IV_SCALE - 1)) >> IV_SHIFT)
}

/// Interval enclosure of `G^T * v` (`trans = true`) or `G * v` (`trans = false`) at scale `2^40`.
#[inline]
fn iv_mv(g: &IvMat, v: &Iv4, trans: bool) -> Option<Iv4> {
    let mut out = [(0i64, 0i64); 4];
    for r in 0..4 {
        let (mut lo, mut hi) = (0i128, 0i128);
        for c in 0..4 {
            let (p_lo, p_hi) = iv_mul_shift(if trans { g[c][r] } else { g[r][c] }, v[c]);
            lo += p_lo;
            hi += p_hi;
        }
        out[r] = (i64::try_from(lo).ok()?, i64::try_from(hi).ok()?);
    }
    Some(out)
}

#[inline]
pub fn iv_pullback(g: &IvMat, v: &Iv4) -> Option<Iv4> {
    iv_mv(g, v, true)
}

#[inline]
pub fn iv_matvec(g: &IvMat, v: &Iv4) -> Option<Iv4> {
    iv_mv(g, v, false)
}

/// Checked `i128` numerator `(Y1, Y2)` of `G^T * pole` (`trans = true`) or `G * pole` (`trans = false`),
/// where `pole = (n1 + n2*sqrt(5)) / 2` and `G = (g1 + g2*sqrt(5)) / d` (common denominator `2 * d`).
pub(crate) fn small_mv_pole_i128(
    sm: &SmallMat,
    n1: &[i64; 4],
    n2: &[i64; 4],
    trans: bool,
) -> Option<([i128; 4], [i128; 4])> {
    let (mut y1, mut y2) = ([0i128; 4], [0i128; 4]);
    for r in 0..4 {
        let (mut a, mut b) = (0i128, 0i128);
        for c in 0..4 {
            let (g1, g2) = if trans {
                (sm.g1[c][r] as i128, sm.g2[c][r] as i128)
            } else {
                (sm.g1[r][c] as i128, sm.g2[r][c] as i128)
            };
            let (p1, p2) = (n1[c] as i128, n2[c] as i128);
            a = a.checked_add(g1.checked_mul(p1)?)?.checked_add(g2.checked_mul(p2)?.checked_mul(5)?)?;
            b = b.checked_add(g1.checked_mul(p2)?)?.checked_add(g2.checked_mul(p1)?)?;
        }
        y1[r] = a;
        y2[r] = b;
    }
    Some((y1, y2))
}

/// Fast exact `G * pole` using `SmallMat` and `i128` gcd reduction; `None` if any intermediate overflows.
pub(crate) fn small_matvec_pole(sm: &SmallMat, n1: &[i64; 4], n2: &[i64; 4]) -> Option<Vec4> {
    let d2 = (sm.d as i128).checked_mul(2)?;
    let (y1, y2) = small_mv_pole_i128(sm, n1, n2, false)?;
    Some(std::array::from_fn(|i| Q5::of_i128_fast(y1[i], y2[i], d2)))
}

fn gcd_u128_local(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Common-denominator exact integer form `(G1 + G2*sqrt(5)) / D` of any `Mat4`, using `i128` when `|v| < 2^112`.
pub(crate) enum MatInt {
    I128 { g1: [[i128; 4]; 4], g2: [[i128; 4]; 4], d: i128 },
    Big { g1: [[BigInt; 4]; 4], g2: [[BigInt; 4]; 4], d: BigInt },
}

impl MatInt {
    pub(crate) fn of(m: &Mat4) -> MatInt {
        let d = m.iter().flatten().fold(BigInt::one(), |acc, e| acc.lcm(e.d()));
        let lim = 1u128 << 112;
        if let Some(di) = d.to_i128().filter(|&v| v > 0 && (v as u128) < lim) {
            let (mut g1, mut g2, mut ok) = ([[0i128; 4]; 4], [[0i128; 4]; 4], true);
            'fit: for r in 0..4 {
                for c in 0..4 {
                    let s = &d / m[r][c].d();
                    match ((m[r][c].a() * &s).to_i128(), (m[r][c].b() * &s).to_i128()) {
                        (Some(a), Some(b)) if a.unsigned_abs() < lim && b.unsigned_abs() < lim => {
                            (g1[r][c], g2[r][c]) = (a, b);
                        }
                        _ => {
                            ok = false;
                            break 'fit;
                        }
                    }
                }
            }
            if ok {
                return MatInt::I128 { g1, g2, d: di };
            }
        }
        let g1 = std::array::from_fn(|r| std::array::from_fn(|c| m[r][c].a() * (&d / m[r][c].d())));
        let g2 = std::array::from_fn(|r| std::array::from_fn(|c| m[r][c].b() * (&d / m[r][c].d())));
        MatInt::Big { g1, g2, d }
    }

    pub(crate) fn from_small(sm: &SmallMat) -> MatInt {
        MatInt::I128 { g1: sm.g1.map(|r| r.map(i128::from)), g2: sm.g2.map(|r| r.map(i128::from)), d: sm.d as i128 }
    }

    fn cell_i128(g1: &[[i128; 4]; 4], g2: &[[i128; 4]; 4], im: &IntMat, r: usize, c: usize) -> (i128, i128) {
        let (mut a, mut b) = (0i128, 0i128);
        for k in 0..4 {
            let (t1, t2) = (im.g1[k][c] as i128, im.g2[k][c] as i128);
            a += g1[r][k] * t1 + 5 * g2[r][k] * t2;
            b += g1[r][k] * t2 + g2[r][k] * t1;
        }
        (a, b)
    }

    fn cell_big(g1: &[[BigInt; 4]; 4], g2: &[[BigInt; 4]; 4], im: &IntMat, r: usize, c: usize) -> (BigInt, BigInt) {
        let (mut a, mut b) = (BigInt::zero(), BigInt::zero());
        for k in 0..4 {
            let (t1, t2) = (im.g1[k][c], im.g2[k][c]);
            if t1 != 0 {
                a += &g1[r][k] * t1;
                b += &g2[r][k] * t1;
            }
            if t2 != 0 {
                a += &g2[r][k] * (5 * t2);
                b += &g1[r][k] * t2;
            }
        }
        (a, b)
    }

    pub(crate) fn mul_int_mat(&self, im: &IntMat) -> Mat4 {
        match self {
            MatInt::I128 { g1, g2, d } => std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    let (a, b) = Self::cell_i128(g1, g2, im, r, c);
                    Q5::of_i128_fast(a, b, d * im.d as i128)
                })
            }),
            MatInt::Big { g1, g2, d } => {
                let dd = d * im.d;
                std::array::from_fn(|r| {
                    std::array::from_fn(|c| {
                        let (a, b) = Self::cell_big(g1, g2, im, r, c);
                        Q5::new(a, b, dd.clone())
                    })
                })
            }
        }
    }

    pub(crate) fn mul_int_spaced(&self, im: &IntMat) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(224);
        out.push('[');
        for r in 0..4 {
            if r > 0 {
                out.push_str(", ");
            }
            out.push('[');
            for c in 0..4 {
                if c > 0 {
                    out.push_str(", ");
                }
                match self {
                    MatInt::I128 { g1, g2, d } => {
                        let (a, b) = Self::cell_i128(g1, g2, im, r, c);
                        let dd = d * im.d as i128;
                        let g = gcd_u128_local(gcd_u128_local(a.unsigned_abs(), b.unsigned_abs()), dd as u128).max(1) as i128;
                        let _ = write!(out, "[{}, {}, {}]", a / g, b / g, dd / g);
                    }
                    MatInt::Big { g1, g2, d } => {
                        let (a, b) = Self::cell_big(g1, g2, im, r, c);
                        let dd = d * im.d;
                        let g = a.gcd(&b).gcd(&dd);
                        if g.is_one() {
                            let _ = write!(out, "[{a}, {b}, {dd}]");
                        } else {
                            let _ = write!(out, "[{}, {}, {}]", &a / &g, &b / &g, &dd / &g);
                        }
                    }
                }
            }
            out.push(']');
        }
        out.push(']');
        out
    }
}

/// Checked `i128` conjugation `f^T * sm * f` for a K⁺ frame `f` and small rotation `sm`; `None` on overflow.
pub(crate) fn small_conj_int_mat(f: &IntMat, sm: &SmallMat) -> Option<Mat4> {
    let (mut t1, mut t2) = ([[0i128; 4]; 4], [[0i128; 4]; 4]);
    for r in 0..4 {
        for c in 0..4 {
            for k in 0..4 {
                let (f1, f2, s1, s2) = (f.g1[k][r] as i128, f.g2[k][r] as i128, sm.g1[k][c] as i128, sm.g2[k][c] as i128);
                t1[r][c] = t1[r][c].checked_add(f1.checked_mul(s1)?)?.checked_add(f2.checked_mul(s2)?.checked_mul(5)?)?;
                t2[r][c] = t2[r][c].checked_add(f1.checked_mul(s2)?)?.checked_add(f2.checked_mul(s1)?)?;
            }
        }
    }
    let d = (sm.d as i128).checked_mul(f.d as i128)?.checked_mul(f.d as i128)?;
    if d <= 0 {
        return None;
    }
    let mut out = std::array::from_fn(|_| std::array::from_fn(|_| Q5::zero()));
    for r in 0..4 {
        for c in 0..4 {
            let (mut a, mut b) = (0i128, 0i128);
            for k in 0..4 {
                let (f1, f2) = (f.g1[k][c] as i128, f.g2[k][c] as i128);
                a = a.checked_add(t1[r][k].checked_mul(f1)?)?.checked_add(t2[r][k].checked_mul(f2)?.checked_mul(5)?)?;
                b = b.checked_add(t1[r][k].checked_mul(f2)?)?.checked_add(t2[r][k].checked_mul(f1)?)?;
            }
            out[r][c] = Q5::of_i128_fast(a, b, d);
        }
    }
    Some(out)
}

/// Proven sign of `y · v - kappa` from `i64` intervals, or `0` when indeterminate.
#[inline]
fn iv_sign_dot_minus_kappa(y: &Iv4, v: &Iv4) -> i32 {
    let (mut lo, mut hi) = (-KAPPA_IV.1, -KAPPA_IV.0);
    for i in 0..4 {
        let (p_lo, p_hi) = iv_mul_shift(y[i], v[i]);
        lo += p_lo;
        hi += p_hi;
    }
    if lo > 0 {
        1
    } else if hi < 0 {
        -1
    } else {
        0
    }
}

/// Exact integer pullback `y = G^T n = (Y1 + Y2*sqrt(5)) / (2 D)` in checked `i128`, scaled by `KAPPA_FORM.2`.
fn small_pullback(m: &SmallMat, n1: &[i64; 4], n2: &[i64; 4]) -> Option<([i128; 4], [i128; 4], i128)> {
    let (y1, y2) = small_mv_pole_i128(m, n1, n2, true)?;
    let (mut a, mut b, k2) = ([0i128; 4], [0i128; 4], KAPPA_FORM.2 as i128);
    for j in 0..4 {
        a[j] = y1[j].checked_mul(k2)?;
        b[j] = y2[j].checked_mul(k2)?;
        if a[j].unsigned_abs() >= SMALL_INPUT as u128 || b[j].unsigned_abs() >= SMALL_INPUT as u128 {
            return None;
        }
    }
    let dy = (m.d as i128).checked_mul(2)?;
    (dy.unsigned_abs() < SMALL_INPUT as u128).then_some((a, b, dy))
}

#[inline]
fn sign_small_parts(a: &[i128; 4], b: &[i128; 4], dy: i128, e: i64, row: &[i64; 8]) -> Option<i32> {
    let mut p: i128 = 0;
    let mut q: i128 = 0;
    for i in 0..4 {
        let (x, z) = (row[i] as i128, row[4 + i] as i128);
        p = p.checked_add(a[i].checked_mul(x)?)?.checked_add(b[i].checked_mul(z)?.checked_mul(5)?)?;
        q = q.checked_add(a[i].checked_mul(z)?)?.checked_add(b[i].checked_mul(x)?)?;
    }
    let de = dy.checked_mul(e as i128)?;
    let x = p.checked_sub(de.checked_mul(KAPPA_FORM.0 as i128)?)?;
    let y = q.checked_sub(de.checked_mul(KAPPA_FORM.1 as i128)?)?;
    if x.unsigned_abs() >= SMALL_LIMIT || y.unsigned_abs() >= SMALL_LIMIT {
        return None;
    }
    Some(sign5_small(x, y))
}

/// Fast exact evaluator for one off-lattice pose against one cut pole: uses a proven 2^40 integer interval
/// first, then lazily computes checked `i128` common-denominator arithmetic, and lazily constructs the exact
/// `BigInt` `Evaluator` only when both fast paths are indeterminate or overflow.
pub(crate) struct FastEval<'a> {
    g: &'a Mat4,
    g_small: Option<&'a SmallMat>,
    pole: &'a [Q5],
    n1: &'a [i64; 4],
    n2: &'a [i64; 4],
    y_iv: Option<Iv4>,
    small_y: OnceLock<Option<([i128; 4], [i128; 4], i128)>>,
    exact: OnceLock<Evaluator>,
}

#[inline]
fn scan_signs(len: usize, budget: Option<u64>, mut sign_at: impl FnMut(usize) -> i32) -> Class {
    let (mut below, mut above, mut n) = (None, None, 0u64);
    for j in 0..len {
        if budget.is_some_and(|b| n >= b) {
            return Class::Uncertain(n);
        }
        let s = sign_at(j);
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
    if below.is_none() {
        Class::In(n)
    } else {
        Class::Out(n)
    }
}

impl<'a> FastEval<'a> {
    pub(crate) fn new(
        g: &'a Mat4,
        g_iv: Option<&IvMat>,
        g_small: Option<&'a SmallMat>,
        pole: &'a [Q5],
        pole_iv: &Iv4,
        n1: &'a [i64; 4],
        n2: &'a [i64; 4],
    ) -> FastEval<'a> {
        let y_iv = g_iv.and_then(|iv| iv_pullback(iv, pole_iv));
        FastEval { g, g_small, pole, n1, n2, y_iv, small_y: OnceLock::new(), exact: OnceLock::new() }
    }

    fn exact(&self) -> &Evaluator {
        self.exact.get_or_init(|| Evaluator::new(&pullback(self.g, self.pole)))
    }

    #[inline]
    fn exact_sign_row(&self, e: i64, row: &[i64; 8]) -> i32 {
        let small = self.small_y.get_or_init(|| self.g_small.and_then(|sm| small_pullback(sm, self.n1, self.n2)));
        if let Some((a, b, dy)) = small {
            if let Some(s) = sign_small_parts(a, b, *dy, e, row) {
                return s;
            }
        }
        self.exact().sign_row(e, row)
    }

    pub(crate) fn classify_vform(&self, v: &VForm, v_iv: Option<&[Iv4]>, budget: Option<u64>) -> Class {
        let use_iv = self.y_iv.zip(v_iv);
        scan_signs(v.rows.len(), budget, |j| match use_iv {
            Some((y_iv, ivs)) => {
                let fs = iv_sign_dot_minus_kappa(&y_iv, &ivs[j]);
                if fs != 0 {
                    fs
                } else {
                    self.exact_sign_row(v.e, &v.rows[j])
                }
            }
            None => self.exact_sign_row(v.e, &v.rows[j]),
        })
    }

    /// Classifies `r * rep_v` without allocating a transported `VForm`, using `(r^T y) · v_j = y · (r v_j)`.
    pub(crate) fn classify_transported(
        &self,
        r: &IntMat,
        r_iv: Option<&IvMat>,
        rep_v: &VForm,
        rep_iv: Option<&[Iv4]>,
        budget: Option<u64>,
    ) -> Class {
        let yr_iv = self.y_iv.and_then(|y| r_iv.and_then(|riv| iv_pullback(riv, &y)));
        let use_iv = yr_iv.zip(rep_iv);
        let e_trans = rep_v.e.checked_mul(r.d).expect("transported denominator fits in i64");
        scan_signs(rep_v.rows.len(), budget, |j| match use_iv {
            Some((y_iv, ivs)) => {
                let fs = iv_sign_dot_minus_kappa(&y_iv, &ivs[j]);
                if fs != 0 {
                    fs
                } else {
                    self.exact_sign_row(e_trans, &transport_single_row(r, &rep_v.rows[j]))
                }
            }
            None => self.exact_sign_row(e_trans, &transport_single_row(r, &rep_v.rows[j])),
        })
    }
}

#[inline]
fn transport_single_row(r: &IntMat, row: &[i64; 8]) -> [i64; 8] {
    let (x1, x2) = (&row[..4], &row[4..]);
    let mut out = [0i64; 8];
    for i in 0..4 {
        let mut y1: i128 = 0;
        let mut y2: i128 = 0;
        for j in 0..4 {
            y1 += x1[j] as i128 * r.g1[i][j] as i128 + 5 * x2[j] as i128 * r.g2[i][j] as i128;
            y2 += x2[j] as i128 * r.g1[i][j] as i128 + x1[j] as i128 * r.g2[i][j] as i128;
        }
        out[i] = i64::try_from(y1).expect("transported vertex fits in i64");
        out[4 + i] = i64::try_from(y2).expect("transported vertex fits in i64");
    }
    out
}

/// The outcome of classifying one vertex set, with the number of exact evaluations used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Every vertex has h ≥ 0.
    In(u64),
    /// Every vertex has h ≤ 0.
    Out(u64),
    /// Vertices `below` (h < 0) and `above` (h > 0), the first of each sign.
    Straddle { n: u64, below: usize, above: usize },
    /// The budget ran out first.
    Uncertain(u64),
}

impl Class {
    pub fn evaluations(&self) -> u64 {
        match *self {
            Class::In(n) | Class::Out(n) | Class::Uncertain(n) | Class::Straddle { n, .. } => n,
        }
    }
}

pub struct Evaluator {
    a: [BigInt; 4],
    b: [BigInt; 4],
    dy: BigInt,
    small: Option<([i128; 4], [i128; 4], i128)>,
}

/// y = Gᵀn: y_j = Σ_i G[i][j]·n[i].
pub fn pullback(g: &Mat4, n: &[Q5]) -> Vec<Q5> {
    (0..4).map(|j| dot(&[g[0][j].clone(), g[1][j].clone(), g[2][j].clone(), g[3][j].clone()], n)).collect()
}

const SMALL_INPUT: i128 = 1 << 62;

impl Evaluator {
    pub fn new(y: &[Q5]) -> Evaluator {
        let form = int_form(y);
        let k3 = BigInt::from(KAPPA_FORM.2);
        let a: [BigInt; 4] = std::array::from_fn(|i| &form.a[i] * &k3);
        let b: [BigInt; 4] = std::array::from_fn(|i| &form.b[i] * &k3);
        let fits = |x: &BigInt| x.to_i128().filter(|v| v.unsigned_abs() < SMALL_INPUT as u128);
        let small = (|| {
            let sa = [fits(&a[0])?, fits(&a[1])?, fits(&a[2])?, fits(&a[3])?];
            let sb = [fits(&b[0])?, fits(&b[1])?, fits(&b[2])?, fits(&b[3])?];
            Some((sa, sb, fits(&form.d)?))
        })();
        Evaluator { a, b, dy: form.d, small }
    }

    fn sign_small(&self, e: i64, row: &[i64; 8]) -> Option<i32> {
        let (a, b, dy) = self.small.as_ref()?;
        sign_small_parts(a, b, *dy, e, row)
    }

    fn sign_big(&self, e: i64, row: &[i64; 8]) -> i32 {
        let mut p = BigInt::from(0);
        let mut q = BigInt::from(0);
        for i in 0..4 {
            let (x, z) = (BigInt::from(row[i]), BigInt::from(row[4 + i]));
            p += &self.a[i] * &x + BigInt::from(5) * &self.b[i] * &z;
            q += &self.a[i] * &z + &self.b[i] * &x;
        }
        let de = &self.dy * BigInt::from(e);
        sign5(&(p - &de * KAPPA_FORM.0), &(q - &de * KAPPA_FORM.1))
    }

    pub fn sign_row(&self, e: i64, row: &[i64; 8]) -> i32 {
        self.sign_small(e, row).unwrap_or_else(|| self.sign_big(e, row))
    }

    /// Scans the rows in order and stops as soon as both signs are seen; with a budget, `Uncertain` when it runs out.
    pub fn classify(&self, v: &VForm, budget: Option<u64>) -> Class {
        scan_signs(v.rows.len(), budget, |j| self.sign_row(v.e, &v.rows[j]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_and_big_paths_agree() {
        // y = (1, 0, 0, 0): the sign of x₀ − κ with κ ≈ 20.27, for x₀ = 20 and 21.
        let y = vec![Q5::one(), Q5::zero(), Q5::zero(), Q5::zero()];
        let ev = Evaluator::new(&y);
        let rows = vec![[20, 0, 0, 0, 0, 0, 0, 0], [21, 0, 0, 0, 0, 0, 0, 0]];
        for row in &rows {
            assert_eq!(ev.sign_small(1, row), Some(ev.sign_big(1, row)));
        }
        assert_eq!(ev.sign_row(1, &rows[0]), -1);
        assert_eq!(ev.sign_row(1, &rows[1]), 1);
        let v = VForm { e: 1, rows };
        assert_eq!(ev.classify(&v, None), Class::Straddle { n: 2, below: 0, above: 1 });
        assert_eq!(ev.classify(&v, Some(1)), Class::Uncertain(1));
        assert_eq!(ev.classify(&v, Some(0)), Class::Uncertain(0));
    }

    #[test]
    fn interval_bounds_are_proven() {
        let five_scaled = BigInt::from(5) << (2 * IV_SHIFT as usize);
        assert!(BigInt::from(SQRT5_LO).pow(2) < five_scaled);
        assert!(five_scaled < BigInt::from(SQRT5_HI).pow(2));
        let k_lo_lhs = BigInt::from(KAPPA_IV.0) * BigInt::from(KAPPA_FORM.2);
        let k_hi_lhs = BigInt::from(KAPPA_IV.1) * BigInt::from(KAPPA_FORM.2);
        let k_lo_rhs =
            (BigInt::from(KAPPA_FORM.0) << (IV_SHIFT as usize)) + BigInt::from(KAPPA_FORM.1) * BigInt::from(SQRT5_LO);
        let k_hi_rhs =
            (BigInt::from(KAPPA_FORM.0) << (IV_SHIFT as usize)) + BigInt::from(KAPPA_FORM.1) * BigInt::from(SQRT5_HI);
        assert!(k_lo_lhs <= k_lo_rhs && k_hi_lhs >= k_hi_rhs);
        // High-bit canceling Q5 stays tightly bracketed with width <= 2.
        let (mut l0, mut l1) = (BigInt::from(2), BigInt::from(1));
        let (mut f0, mut f1) = (BigInt::from(0), BigInt::from(1));
        for _ in 0..160 {
            let nl = &l0 + &l1;
            l0 = l1;
            l1 = nl;
            let nf = &f0 + &f1;
            f0 = f1;
            f1 = nf;
        }
        let tiny = Q5::new(l0, -f0, BigInt::from(1));
        let (lo, hi) = q5_iv(&tiny).expect("canceling tiny Q5 fits");
        assert!(lo <= 0 && hi >= 0 && hi - lo <= 2);
    }
}
