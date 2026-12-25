//! CPython's Mersenne Twister (MT19937) with integer seeding and `_randbelow` (from CPython's
//! `Modules/_randommodule.c` and `Lib/random.py`). No floating point is used anywhere.

const N: usize = 624;
const M: usize = 397;
const MATRIX_A: u32 = 0x9908_b0df;
const UPPER_MASK: u32 = 0x8000_0000;
const LOWER_MASK: u32 = 0x7fff_ffff;

/// CPython `random.Random` state.
#[derive(Clone, Debug)]
pub struct Mt19937 {
    mt: [u32; N],
    index: usize,
}

impl Mt19937 {
    fn init_genrand(s: u32) -> Self {
        let mut mt = [0u32; N];
        mt[0] = s;
        for mti in 1..N {
            mt[mti] = 1_812_433_253u32.wrapping_mul(mt[mti - 1] ^ (mt[mti - 1] >> 30)).wrapping_add(mti as u32);
        }
        Self { mt, index: N }
    }

    fn init_by_array(init_key: &[u32]) -> Self {
        let mut rng = Self::init_genrand(19_650_218);
        let key_len = init_key.len();
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = N.max(key_len);
        while k > 0 {
            let prev = rng.mt[i - 1];
            rng.mt[i] = (rng.mt[i] ^ ((prev ^ (prev >> 30)).wrapping_mul(1_664_525)))
                .wrapping_add(init_key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                rng.mt[0] = rng.mt[N - 1];
                i = 1;
            }
            if j >= key_len {
                j = 0;
            }
            k -= 1;
        }
        for _ in 0..(N - 1) {
            let prev = rng.mt[i - 1];
            rng.mt[i] = (rng.mt[i] ^ ((prev ^ (prev >> 30)).wrapping_mul(1_566_083_941))).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                rng.mt[0] = rng.mt[N - 1];
                i = 1;
            }
        }
        rng.mt[0] = UPPER_MASK;
        rng
    }

    /// Seeds the generator from a non-negative integer, matching CPython `random.Random(seed)`.
    pub fn seed_u64(mut seed: u64) -> Self {
        let mut key = Vec::new();
        if seed == 0 {
            key.push(0);
        } else {
            while seed != 0 {
                key.push((seed & 0xffff_ffff) as u32);
                seed >>= 32;
            }
        }
        Self::init_by_array(&key)
    }

    fn twist(&mut self) {
        for kk in 0..(N - M) {
            let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
            self.mt[kk] = self.mt[kk + M] ^ (y >> 1) ^ if (y & 1) != 0 { MATRIX_A } else { 0 };
        }
        for kk in (N - M)..(N - 1) {
            let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
            self.mt[kk] = self.mt[kk + M - N] ^ (y >> 1) ^ if (y & 1) != 0 { MATRIX_A } else { 0 };
        }
        let y = (self.mt[N - 1] & UPPER_MASK) | (self.mt[0] & LOWER_MASK);
        self.mt[N - 1] = self.mt[M - 1] ^ (y >> 1) ^ if (y & 1) != 0 { MATRIX_A } else { 0 };
        self.index = 0;
    }

    /// `genrand_uint32` / `getrandbits(32)`.
    pub fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            self.twist();
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// CPython `getrandbits(k)` for `1 <= k <= 32`.
    pub fn getrandbits(&mut self, k: u32) -> u32 {
        assert!((1..=32).contains(&k), "k must be in 1..=32");
        self.next_u32() >> (32 - k)
    }

    /// CPython `_randbelow_with_getrandbits(n)` for `n > 0`.
    pub fn randbelow(&mut self, n: u32) -> u32 {
        assert!(n > 0, "n must be positive");
        let k = 32 - n.leading_zeros();
        loop {
            let r = self.getrandbits(k);
            if r < n {
                return r;
            }
        }
    }

    /// Advances the generator by one CPython `random()` call (two 32-bit draws) without floating point.
    /// In `restore.py` and `heights_k.py`, `every if rng.random() < 0.0 else J` evaluates `rng.random()`
    /// before selecting from `J`, and `random() < 0.0` is always false.
    pub fn skip_random(&mut self) {
        let _ = self.next_u32();
        let _ = self.next_u32();
    }

    /// One scramble draw matching `restore.py` / `heights_k.py` with `retained_mix = 0.0`:
    /// `c = rng.randrange(600)`, `rng.random() < 0.0`, `i = rng.choice(J)`.
    #[allow(dead_code)] // used by ej.rs and tests
    pub fn draw_scramble(&mut self, jumble_items: &[usize]) -> (usize, usize) {
        let cap = self.randbelow(600) as usize;
        self.skip_random();
        let item = jumble_items[self.randbelow(jumble_items.len() as u32) as usize];
        (cap, item)
    }
}
