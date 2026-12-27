//! Deterministic PRNG parity wrapper and identifier helpers.

/// Deterministic 64-bit XorShift PRNG matching the legacy baseline harness.
///
/// # Examples
///
/// ```
/// use gs_core::XorShift64;
///
/// let mut rng = XorShift64::new(42);
/// let a = rng.next_u64();
/// let mut rng2 = XorShift64::new(42);
/// assert_eq!(a, rng2.next_u64());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    const DEFAULT_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    /// Creates a new generator from `seed`, substituting a non-zero constant if `seed == 0`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { Self::DEFAULT_SEED } else { seed },
        }
    }

    /// Advances the generator and returns the next 64-bit unsigned integer.
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a double in `[0.0, 1.0)` matching IEEE-754 53-bit mantissa scaling.
    #[inline]
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }

    /// Returns an integer in `[low, high)`.
    ///
    /// # Panics
    ///
    /// Panics if `low >= high`.
    #[inline]
    pub fn next_range(&mut self, low: i32, high: i32) -> i32 {
        assert!(low < high, "low ({low}) must be less than high ({high})");
        let span = (high - low) as u64;
        low + (self.next_u64() % span) as i32
    }

    /// Generates an alphanumeric lowercase gesture name of `len` characters.
    #[must_use]
    pub fn next_alnum(&mut self, len: usize) -> String {
        const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let mut out = String::with_capacity(len);
        for _ in 0..len {
            let idx = (self.next_u64() as usize) % ALPHABET.len();
            out.push(ALPHABET[idx] as char);
        }
        out
    }
}
