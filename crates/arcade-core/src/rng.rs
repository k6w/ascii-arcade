//! Seedable random number generator.
//!
//! All games go through [`Rng`] rather than the global thread RNG so that
//! every run is reproducible from its seed. The hub records the seed in
//! the game-over screen, daily challenges hash a date into a seed, and
//! replay-style snapshot tests can re-derive identical sequences.
//!
//! Backed by `Xoshiro256PlusPlus`: very fast, statistically sound, and
//! 256-bit state lets games branch off independent sub-streams via
//! [`Rng::fork`] without correlation.

use rand::{Rng as RandRng, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;

/// Seedable random number generator used by every game.
#[derive(Debug, Clone)]
pub struct Rng {
    inner: Xoshiro256PlusPlus,
    seed: u64,
}

impl Rng {
    /// Build an RNG from a 64-bit seed.
    #[must_use]
    pub fn from_seed(seed: u64) -> Self {
        Self {
            inner: Xoshiro256PlusPlus::seed_from_u64(seed),
            seed,
        }
    }

    /// Build an RNG seeded from system entropy. The chosen seed is recorded
    /// and accessible via [`Rng::seed`] so the run can be replayed.
    #[must_use]
    pub fn from_entropy() -> Self {
        let seed = rand::rng().random::<u64>();
        Self::from_seed(seed)
    }

    /// The seed this generator was built with.
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Fork an independent sub-stream by mixing in a discriminator. The two
    /// streams (parent and child) advance independently after this call.
    ///
    /// Useful for giving each game subsystem (board generation, AI, FX)
    /// its own RNG without one starving the other.
    #[must_use]
    pub fn fork(&mut self, label: u64) -> Self {
        // Mix the parent's next u64 with the label so collisions across
        // labels are extremely unlikely while staying deterministic.
        let mixed = self.inner.random::<u64>() ^ label.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        Self::from_seed(mixed)
    }

    /// Borrow the inner [`rand::Rng`] for direct use. Prefer the convenience
    /// methods on this type when possible.
    pub fn inner_mut(&mut self) -> &mut Xoshiro256PlusPlus {
        &mut self.inner
    }

    /// Sample a uniform `u32`.
    pub fn next_u32(&mut self) -> u32 {
        self.inner.random()
    }

    /// Sample a uniform `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.inner.random()
    }

    /// Uniform integer in the half-open range `[low, high)`. Panics in
    /// debug builds if `low >= high`.
    pub fn range_u32(&mut self, low: u32, high: u32) -> u32 {
        self.inner.random_range(low..high)
    }

    /// Uniform integer in the half-open range `[low, high)`.
    pub fn range_i32(&mut self, low: i32, high: i32) -> i32 {
        self.inner.random_range(low..high)
    }

    /// Uniform integer in the half-open range `[low, high)`.
    pub fn range_usize(&mut self, low: usize, high: usize) -> usize {
        self.inner.random_range(low..high)
    }

    /// Coin flip with the given probability of returning `true`.
    pub fn chance(&mut self, p: f64) -> bool {
        let p = p.clamp(0.0, 1.0);
        self.inner.random::<f64>() < p
    }

    /// Pick a random element from a non-empty slice. Returns `None` for
    /// an empty slice.
    pub fn choose<'a, T>(&mut self, slice: &'a [T]) -> Option<&'a T> {
        if slice.is_empty() {
            None
        } else {
            let idx = self.range_usize(0, slice.len());
            Some(&slice[idx])
        }
    }

    /// Fisher–Yates in-place shuffle.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.range_usize(0, i + 1);
            slice.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_from_seed() {
        let mut a = Rng::from_seed(42);
        let mut b = Rng::from_seed(42);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_eq!(a.seed(), 42);
    }

    #[test]
    fn fork_diverges_from_parent() {
        let mut parent = Rng::from_seed(1);
        let mut child = parent.fork(7);
        // After fork, parent and child should produce different sequences.
        let p: Vec<u64> = (0..8).map(|_| parent.next_u64()).collect();
        let c: Vec<u64> = (0..8).map(|_| child.next_u64()).collect();
        assert_ne!(p, c);

        // But forking again with the same seed+label is deterministic.
        let mut parent2 = Rng::from_seed(1);
        let mut child2 = parent2.fork(7);
        let c2: Vec<u64> = (0..8).map(|_| child2.next_u64()).collect();
        assert_eq!(c, c2);
    }

    #[test]
    fn ranges_respect_bounds() {
        let mut r = Rng::from_seed(123);
        for _ in 0..1000 {
            let v = r.range_i32(-5, 10);
            assert!((-5..10).contains(&v));
        }
    }

    #[test]
    fn choose_empty_returns_none() {
        let mut r = Rng::from_seed(0);
        let empty: [u32; 0] = [];
        assert!(r.choose(&empty).is_none());
    }

    #[test]
    fn shuffle_preserves_multiset() {
        let mut r = Rng::from_seed(99);
        let mut v: Vec<u32> = (0..32).collect();
        let original = v.clone();
        r.shuffle(&mut v);
        // Same elements, possibly different order.
        let mut sorted = v.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, original);
    }

    #[test]
    fn chance_extremes() {
        let mut r = Rng::from_seed(7);
        for _ in 0..100 {
            assert!(!r.chance(0.0));
            assert!(r.chance(1.0));
        }
    }
}
