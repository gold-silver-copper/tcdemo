//! A seeded random generator for decisions: which note, where a tree
//! stands, how far to detune. Deterministic: the same seed makes the same
//! choices, on every machine (whole-number arithmetic only).

/// A small, fast generator (xorshift64). Not for cryptography. Every world
/// and song is made from its draws: changing it changes what every seed
/// makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rng(u64);

impl Rng {
    /// Any seed works, and seeds next to each other (1, 2, 3: what a
    /// player types) make unrelated draws from the first one on: the seed
    /// is stirred by [`mix`] before xorshift starts from it.
    #[inline]
    pub fn new(seed: u64) -> Rng {
        // (xorshift is stuck at 0, so the one seed that stirs to 0 starts at 1.)
        Rng(mix(0, seed).max(1))
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Uniform in 0..1: one of 2^24 evenly spaced numbers, never 1.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        unit(self.next_u64())
    }

    /// Uniform in -1..1.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }

    /// Uniform in `lo..hi`: never `hi` itself, however narrow the range,
    /// and `lo` when there is nothing between them.
    #[inline]
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        let (u, span) = (self.unit(), hi - lo);
        // (A span wider than the largest float is walked from both ends.)
        let at = if span.is_finite() {
            lo + span * u
        } else {
            lo * (1.0 - u) + hi * u
        };
        // Rounding can land on `hi`: then the last number before it.
        if at >= hi && hi > lo {
            hi.next_down()
        } else {
            at
        }
    }

    /// Uniform in `0..n`; 0 when `n` is 0.
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }

    /// True with probability `p`.
    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }

    /// One of `items`, or `None` if there are none.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.below(items.len()))
    }

    /// `items` in a random order, every order as likely as the others.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }

    /// An index chosen with probability proportional to its weight
    /// (negative weights count as 0); `None` if every weight is 0.
    pub fn weighted(&mut self, weights: &[f32]) -> Option<usize> {
        let total: f32 = weights.iter().map(|w| w.max(0.0)).sum();
        if total.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return None;
        }
        let mut at = self.unit() * total;
        for (i, w) in weights.iter().enumerate() {
            at -= w.max(0.0);
            if at < 0.0 {
                return Some(i);
            }
        }
        weights.iter().rposition(|w| *w > 0.0)
    }

    /// The generator for one part of what `seed` makes, named by `a` and
    /// `b` (a part and a turn, say): changing one stream's draws never
    /// shifts another's, and streams 0, 1 and 2 of a seed are unrelated.
    pub fn stream(seed: u64, a: u64, b: u64) -> Rng {
        Rng::new(mix(mix(seed, a), b))
    }

    /// A new generator whose stream is independent of this one's next
    /// values: give each part (drums, melody, world) its own fork so adding
    /// a choice in one doesn't change the others.
    pub fn fork(&mut self) -> Rng {
        Rng::new(self.next_u64())
    }
}

/// Two numbers stirred into one (the SplitMix64 finish): a small change in
/// either changes about half the bits. For hashing a seed with a name or a
/// position into a choice.
#[inline]
pub fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b
        .wrapping_add(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(a << 6)
        .wrapping_add(a >> 2);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The next seed after `seed`, for a "new seed" button: below a million, so
/// it is short enough to read off the screen and give back with `--seed`.
/// Pressed again and again it walks all million seeds before it repeats:
/// a step `(421 * s + 54_773) % 1_000_000` has the full period because
/// 54_773 shares no factor with a million and 420 is a multiple of 2, 5
/// and 4 (Hull and Dobell). A hash would land in a loop of a few hundred.
pub fn next_seed(seed: u64) -> u64 {
    ((seed % 1_000_000) * 421 + 54_773) % 1_000_000
}

/// A hash as a number in 0..1: one of 2^24 evenly spaced numbers (as many
/// as an `f32` holds exactly below 1), never 1. From the hash's top bits.
#[inline]
pub fn unit(hash: u64) -> f32 {
    (hash >> 40) as f32 / (1u64 << 24) as f32
}

/// The hash of one cell of a grid: what `seed` puts at column `i`, row `j`
/// for the purpose named by `salt`. Draws of one cell under different
/// salts are unrelated to each other and to the cell's position, so a
/// plant's height, kind and turn each take their own salt:
/// `unit(cell(seed, HEIGHT, i, j))`. For more draws than a few,
/// `Rng::new(cell(seed, salt, i, j))` is the cell's own generator.
#[inline]
pub fn cell(seed: u64, salt: u64, i: impl Into<i64>, j: impl Into<i64>) -> u64 {
    mix(column(mix(seed, salt), i.into()), j.into() as u64)
}

/// [`cell`] for a grid in space: column `i`, level `j`, row `k`.
#[inline]
pub fn cell3(seed: u64, salt: u64, i: impl Into<i64>, j: impl Into<i64>, k: impl Into<i64>) -> u64 {
    mix(
        mix(column(mix(seed, salt), i.into()), j.into() as u64),
        k.into() as u64,
    )
}

/// The first step of [`cell`], which the noise shares between the cells of
/// one column.
#[inline]
pub(crate) fn column(key: u64, i: i64) -> u64 {
    mix(key, i as u64)
}

/// A seed from text (a world's name, a part's label): every byte counts,
/// and texts that differ by a letter give unrelated seeds. FNV-1a over the
/// bytes, then stirred.
pub fn from_text(text: &str) -> u64 {
    let hash = text.bytes().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    });
    mix(0, hash)
}
