//! Seeded numbers for the property tests, the same ones every run: the
//! workspace's one generator (`seed::Rng`) under the names these tests use.
#![allow(dead_code)]

pub struct Dice(seed::Rng);

impl Dice {
    pub fn seeded(seed: u64) -> Dice {
        Dice(seed::Rng::new(seed))
    }

    /// A whole number below `n` (0 when `n` is 0).
    pub fn below(&mut self, n: u64) -> u64 {
        self.0.below(usize::try_from(n).unwrap_or(usize::MAX)) as u64
    }

    /// A number from 0 up to, not including, 1.
    pub fn share(&mut self) -> f32 {
        self.0.unit()
    }

    /// A number from `low` up to `high`.
    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        self.0.range(low, high)
    }

    /// A whole number from `low` to `high`, both included, as a float:
    /// arithmetic on such numbers is exact.
    pub fn whole(&mut self, low: i32, high: i32) -> f32 {
        (low + self.below((high - low + 1).max(1) as u64) as i32) as f32
    }

    /// True once in `n` times.
    pub fn once_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}
