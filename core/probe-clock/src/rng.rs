use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

/// Deterministic seeded RNG.
///
/// All plugins and adapters **must** use this RNG instead of wall-time
/// random sources (BR-004). Same seed → same sequence. Always.
#[derive(Debug, Clone)]
pub struct SeededRng {
    seed: u64,
    inner: ChaCha8Rng,
}

impl SeededRng {
    /// Create a new RNG from a seed.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            inner: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    /// The original seed.
    #[must_use]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Generate a random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.inner.random()
    }

    /// Generate a random `f64` in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        self.inner.random()
    }

    /// Generate a random `u32` in `[0, max)`.
    ///
    /// # Panics
    ///
    /// Panics if `max == 0` (empty range).
    pub fn next_u32_below(&mut self, max: u32) -> u32 {
        assert!(max > 0, "next_u32_below: max must be > 0");
        self.inner.random_range(0..max)
    }

    /// Fork a child RNG with a derived seed.
    ///
    /// Useful for giving each plugin its own deterministic stream.
    #[must_use]
    pub fn fork(&mut self) -> Self {
        let child_seed = self.next_u64();
        Self::new(child_seed)
    }

    /// Reset to the original seed state.
    pub fn reset(&mut self) {
        self.inner = ChaCha8Rng::seed_from_u64(self.seed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = SeededRng::new(42);
        let mut b = SeededRng::new(42);

        let seq_a: Vec<u64> = (0..10).map(|_| a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..10).map(|_| b.next_u64()).collect();
        assert_eq!(seq_a, seq_b);
    }

    #[test]
    fn different_seed_different_sequence() {
        let mut a = SeededRng::new(42);
        let mut b = SeededRng::new(99);
        assert_ne!(a.next_u64(), b.next_u64());
    }

    #[test]
    fn reset_restores_sequence() {
        let mut rng = SeededRng::new(42);
        let first = rng.next_u64();
        rng.next_u64();
        rng.next_u64();

        rng.reset();
        assert_eq!(rng.next_u64(), first);
    }

    #[test]
    fn fork_produces_deterministic_child() {
        let mut parent_a = SeededRng::new(42);
        let mut child_a = parent_a.fork();

        let mut parent_b = SeededRng::new(42);
        let mut child_b = parent_b.fork();

        let seq_a: Vec<u64> = (0..5).map(|_| child_a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..5).map(|_| child_b.next_u64()).collect();
        assert_eq!(seq_a, seq_b);
    }

    #[test]
    fn f64_in_range() {
        let mut rng = SeededRng::new(42);
        for _ in 0..100 {
            let v = rng.next_f64();
            assert!((0.0..1.0).contains(&v));
        }
    }

    #[test]
    fn seed_getter() {
        let rng = SeededRng::new(12345);
        assert_eq!(rng.seed(), 12345);
    }

    #[test]
    fn u32_below_one_always_zero() {
        let mut rng = SeededRng::new(42);
        for _ in 0..20 {
            assert_eq!(rng.next_u32_below(1), 0);
        }
    }

    #[test]
    fn fork_chain_deterministic() {
        let mut parent_a = SeededRng::new(42);
        let mut child_a = parent_a.fork();
        let mut grandchild_a = child_a.fork();

        let mut parent_b = SeededRng::new(42);
        let mut child_b = parent_b.fork();
        let mut grandchild_b = child_b.fork();

        let seq_a: Vec<u64> = (0..5).map(|_| grandchild_a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..5).map(|_| grandchild_b.next_u64()).collect();
        assert_eq!(seq_a, seq_b);
    }

    #[test]
    fn multiple_forks_produce_different_streams() {
        let mut parent = SeededRng::new(42);
        let mut child_1 = parent.fork();
        let mut child_2 = parent.fork();
        // Different children should produce different sequences.
        assert_ne!(child_1.next_u64(), child_2.next_u64());
    }

    #[test]
    fn f64_never_one() {
        let mut rng = SeededRng::new(42);
        for _ in 0..1000 {
            let v = rng.next_f64();
            assert!(v < 1.0, "next_f64() must be < 1.0, got {v}");
            assert!(v >= 0.0, "next_f64() must be >= 0.0, got {v}");
        }
    }

    #[test]
    fn u32_below_range() {
        let mut rng = SeededRng::new(42);
        for _ in 0..100 {
            let v = rng.next_u32_below(10);
            assert!(v < 10);
        }
    }
}
