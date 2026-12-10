//! Shared seedable RNG used by every random builtin (`rand`, `randn`,
//! `randi`, `rand3`, `randn3`, `sprand`).
//!
//! Startup state matches MATLAB's `rng('default')`: seed `0` in every
//! process (REPL, `rustlab run`, notebooks). `seed(N)` / `rng(N)` /
//! `rng("default")` re-seed deterministically; `seed()` /
//! `rng("shuffle")` re-seed from OS entropy.
//!
//! The generator is `rand::rngs::StdRng` (ChaCha12 in rand 0.8) — **not**
//! MATLAB's MT19937. Sequences are reproducible across rustlab runs with
//! the same seed, but not bit-identical to MATLAB. Switching to MT19937
//! would need a new dependency and is out of scope for this change.
//!
//! All builtins that draw random values must go through [`with_rng`]
//! rather than calling `rand::thread_rng()` directly, otherwise `seed()`
//! won't affect them.

use rand::rngs::{OsRng, StdRng};
use rand::{RngCore, SeedableRng};
use std::cell::{Cell, RefCell};

/// Algorithm id mixed into persistent-cache keys. Bump when the
/// generator type or seeding scheme changes so old rows miss cleanly.
pub const RNG_ALGO_ID: &[u8] = b"stdrng-chacha12-rand0.8\0";

/// Byte length of `StdRng` in rand 0.8 (ChaCha12Rng). Asserted in tests;
/// a mismatch refuses to round-trip cached RNG state.
pub const STD_RNG_SIZE: usize = 320;

thread_local! {
    static RNG: RefCell<StdRng> = RefCell::new(StdRng::seed_from_u64(0));
    /// Tracks the most recent explicit `seed(N)` value on this thread, so
    /// `parmap` can derive deterministic per-task seeds without disturbing
    /// the calling thread's RNG. Starts as `Some(0)` (MATLAB default).
    /// `None` means entropy mode after `seed()` / `rng("shuffle")`.
    static MASTER_SEED: Cell<Option<u64>> = const { Cell::new(Some(0)) };
    /// Number of [`with_rng`] invocations since the last reseed. Used by
    /// [`hash_snapshot`] so fixed-seed keys are stable — raw `StdRng`
    /// bytes include stack padding that is not bit-identical across
    /// two `seed_from_u64(N)` constructions of the same logical state.
    static DRAWS_SINCE_SEED: Cell<u64> = const { Cell::new(0) };
}

/// Run `f` with mutable access to the thread-local RNG. Random builtins use
/// this so a single `seed(N)` call covers every subsequent draw on the same
/// thread. Notifies the cache probe that a draw occurred.
pub fn with_rng<R>(f: impl FnOnce(&mut StdRng) -> R) -> R {
    crate::cache_probe::note_rng_draw();
    DRAWS_SINCE_SEED.with(|c| c.set(c.get().saturating_add(1)));
    RNG.with(|cell| f(&mut cell.borrow_mut()))
}

/// Advance the generator without notifying the cache probe — used when
/// replaying a fixed-seed snapshot by burning draws.
fn with_rng_silent<R>(f: impl FnOnce(&mut StdRng) -> R) -> R {
    DRAWS_SINCE_SEED.with(|c| c.set(c.get().saturating_add(1)));
    RNG.with(|cell| f(&mut cell.borrow_mut()))
}

/// Re-seed the thread-local RNG with a deterministic 64-bit seed.
pub fn seed_rng(seed: u64) {
    crate::cache_probe::note_fixed_seed();
    RNG.with(|cell| *cell.borrow_mut() = StdRng::seed_from_u64(seed));
    MASTER_SEED.with(|c| c.set(Some(seed)));
    DRAWS_SINCE_SEED.with(|c| c.set(0));
}

/// Re-seed from OS entropy — restores non-deterministic behaviour after a
/// previous `seed(N)` call. Marks the active cache probe uncacheable.
pub fn seed_rng_from_entropy() {
    crate::cache_probe::note_entropy_reseed();
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    RNG.with(|cell| *cell.borrow_mut() = StdRng::from_seed(bytes));
    MASTER_SEED.with(|c| c.set(None));
    DRAWS_SINCE_SEED.with(|c| c.set(0));
}

/// Return the master seed last set by `seed(N)` on this thread, or `None`
/// if the RNG is currently in entropy mode. Used by `parmap` to derive
/// per-task seeds deterministically.
pub fn current_master_seed() -> Option<u64> {
    MASTER_SEED.with(|c| c.get())
}

/// Snapshot of the thread-local RNG state, captured by the notebook
/// prefix cache and the persistent function cache so a replay sees the
/// same subsequent `rand`/`randn` draws as the original run.
#[derive(Clone, Debug)]
pub struct RngSnapshot {
    /// Raw bytes of the `StdRng` value (length [`STD_RNG_SIZE`]). Used
    /// for exact in-process restore; not hashed for fixed-seed keys
    /// (see [`hash_snapshot`]).
    rng_bytes: Vec<u8>,
    master_seed: Option<u64>,
    /// [`with_rng`] count since the last reseed at capture time.
    draws: u64,
}

impl RngSnapshot {
    /// Borrow the raw generator bytes (for hashing / wire encode).
    pub fn rng_bytes(&self) -> &[u8] {
        &self.rng_bytes
    }

    pub fn master_seed(&self) -> Option<u64> {
        self.master_seed
    }

    pub fn draws(&self) -> u64 {
        self.draws
    }
}

/// Capture the current thread's RNG state for later restoration.
pub fn capture() -> RngSnapshot {
    RNG.with(|cell| {
        let rng = cell.borrow();
        let rng_bytes = unsafe {
            std::slice::from_raw_parts(
                (&*rng as *const StdRng) as *const u8,
                std::mem::size_of::<StdRng>(),
            )
        }
        .to_vec();
        RngSnapshot {
            rng_bytes,
            master_seed: MASTER_SEED.with(|c| c.get()),
            draws: DRAWS_SINCE_SEED.with(|c| c.get()),
        }
    })
}

/// Restore a previously captured snapshot, overwriting the thread's
/// current RNG state.
///
/// Prefer exact byte restore when the blob matches this binary's
/// `StdRng` size. For fixed-seed snapshots whose bytes are stale
/// (version skew), fall back to `seed(N)` + burning `draws` samples
/// so a cache hit still resumes the correct stream.
pub fn restore(snap: &RngSnapshot) -> bool {
    if snap.rng_bytes.len() == std::mem::size_of::<StdRng>() {
        let restored: StdRng = unsafe { std::ptr::read(snap.rng_bytes.as_ptr() as *const StdRng) };
        RNG.with(|cell| *cell.borrow_mut() = restored);
        MASTER_SEED.with(|c| c.set(snap.master_seed));
        DRAWS_SINCE_SEED.with(|c| c.set(snap.draws));
        return true;
    }
    // Stale layout: only fixed-seed snapshots can be reconstructed.
    let Some(seed) = snap.master_seed else {
        return false;
    };
    // Bypass cache-probe notifications — this is a restore, not a
    // user-level seed/draw.
    RNG.with(|cell| *cell.borrow_mut() = StdRng::seed_from_u64(seed));
    MASTER_SEED.with(|c| c.set(Some(seed)));
    DRAWS_SINCE_SEED.with(|c| c.set(0));
    for _ in 0..snap.draws {
        let _ = with_rng_silent(|r| r.next_u64());
    }
    true
}

/// Encode a snapshot for the persistent-cache wire format.
pub fn encode_snapshot(snap: &RngSnapshot) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + snap.rng_bytes.len());
    out.extend_from_slice(b"RLRNG2\0");
    out.extend_from_slice(RNG_ALGO_ID);
    out.extend_from_slice(&(snap.rng_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&snap.rng_bytes);
    out.extend_from_slice(&snap.draws.to_le_bytes());
    match snap.master_seed {
        Some(s) => {
            out.push(1);
            out.extend_from_slice(&s.to_le_bytes());
        }
        None => out.push(0),
    }
    out
}

/// Decode a snapshot produced by [`encode_snapshot`]. Returns `None` on
/// truncation, algo mismatch, or size mismatch.
pub fn decode_snapshot(bytes: &[u8]) -> Option<RngSnapshot> {
    let mut cur = bytes;
    if cur.len() < 7 || &cur[..7] != b"RLRNG2\0" {
        return None;
    }
    cur = &cur[7..];
    if cur.len() < RNG_ALGO_ID.len() || &cur[..RNG_ALGO_ID.len()] != RNG_ALGO_ID {
        return None;
    }
    cur = &cur[RNG_ALGO_ID.len()..];
    if cur.len() < 4 {
        return None;
    }
    let n = u32::from_le_bytes(cur[..4].try_into().ok()?) as usize;
    cur = &cur[4..];
    // draws (8) + master tag (1) [+ seed (8)]
    if n != std::mem::size_of::<StdRng>() || cur.len() < n + 9 {
        return None;
    }
    let rng_bytes = cur[..n].to_vec();
    cur = &cur[n..];
    let draws = u64::from_le_bytes(cur[..8].try_into().ok()?);
    cur = &cur[8..];
    let master_seed = match cur[0] {
        0 => None,
        1 => {
            if cur.len() < 9 {
                return None;
            }
            Some(u64::from_le_bytes(cur[1..9].try_into().ok()?))
        }
        _ => return None,
    };
    Some(RngSnapshot {
        rng_bytes,
        master_seed,
        draws,
    })
}

/// Stable BLAKE3 fingerprint of an RNG snapshot for cache keys.
///
/// Fixed-seed mode hashes `(seed, draws)` only — raw `StdRng` bytes
/// are not stable across two constructions of the same logical state
/// (stack padding). Entropy mode (`master_seed = None`) has no seed
/// to key on, so the raw bytes are hashed instead (each shuffle is a
/// unique stream; padding is part of that unique instance).
pub fn hash_snapshot(snap: &RngSnapshot) -> [u8; 32] {
    hash_parts(snap.master_seed, snap.draws, Some(snap.rng_bytes.as_slice()))
}

/// Hash the **current** thread RNG for a cache key without copying the
/// 320-byte `StdRng` when the master seed is fixed (the common case).
pub fn hash_current() -> [u8; 32] {
    let seed = MASTER_SEED.with(|c| c.get());
    let draws = DRAWS_SINCE_SEED.with(|c| c.get());
    if seed.is_some() {
        return hash_parts(seed, draws, None);
    }
    // Entropy mode: need the raw bytes for uniqueness.
    hash_snapshot(&capture())
}

fn hash_parts(master_seed: Option<u64>, draws: u64, rng_bytes: Option<&[u8]>) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"rustlab-cache/rng-state/v2\0");
    h.update(RNG_ALGO_ID);
    match master_seed {
        Some(s) => {
            h.update(&[1]);
            h.update(&s.to_le_bytes());
            h.update(&draws.to_le_bytes());
        }
        None => {
            let bytes = rng_bytes.unwrap_or(&[]);
            h.update(&[0]);
            h.update(&(bytes.len() as u64).to_le_bytes());
            h.update(bytes);
            h.update(&draws.to_le_bytes());
        }
    }
    *h.finalize().as_bytes()
}

/// Mix `master_seed` and `task_index` into a deterministic per-task seed
/// via SplitMix64. Two different `task_index` values always produce
/// different output seeds; the same `(master, idx)` pair always produces
/// the same output seed. That's what `parmap`'s determinism contract
/// promises.
pub fn derive_task_seed(master_seed: u64, task_index: usize) -> u64 {
    // SplitMix64 finalizer — fast, good avalanche, deterministic.
    let mut z = master_seed.wrapping_add((task_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::Rng;

    #[test]
    fn std_rng_size_matches_constant() {
        assert_eq!(
            std::mem::size_of::<StdRng>(),
            STD_RNG_SIZE,
            "update STD_RNG_SIZE and RNG_ALGO_ID when StdRng layout changes"
        );
    }

    #[test]
    fn default_startup_matches_seed_zero() {
        let before = capture();
        seed_rng(0);
        let a: f64 = with_rng(|r| r.gen());
        seed_rng(0);
        let b: f64 = with_rng(|r| r.gen());
        assert_eq!(a.to_bits(), b.to_bits());
        assert_eq!(current_master_seed(), Some(0));
        restore(&before);
    }

    #[test]
    fn snapshot_round_trip_preserves_stream() {
        let before = capture();
        seed_rng(42);
        let _ = with_rng(|r| r.gen::<f64>());
        let mid = capture();
        let next_a: f64 = with_rng(|r| r.gen());
        assert!(restore(&mid));
        let next_b: f64 = with_rng(|r| r.gen());
        assert_eq!(next_a.to_bits(), next_b.to_bits());
        restore(&before);
    }

    #[test]
    fn encode_decode_snapshot_round_trip() {
        seed_rng(7);
        let _ = with_rng(|r| r.gen::<u64>());
        let snap = capture();
        let bytes = encode_snapshot(&snap);
        let decoded = decode_snapshot(&bytes).expect("decode");
        assert_eq!(snap.rng_bytes(), decoded.rng_bytes());
        assert_eq!(snap.master_seed(), decoded.master_seed());
        assert_eq!(snap.draws(), decoded.draws());
        assert_eq!(hash_snapshot(&snap), hash_snapshot(&decoded));
    }

    #[test]
    fn different_seeds_hash_differently() {
        seed_rng(1);
        let h1 = hash_snapshot(&capture());
        seed_rng(2);
        let h2 = hash_snapshot(&capture());
        assert_ne!(h1, h2);
    }

    #[test]
    fn same_seed_hashes_equal_after_intervening_draws() {
        seed_rng(1);
        let h1 = hash_snapshot(&capture());
        let _ = with_rng(|r| r.gen::<f64>());
        seed_rng(2);
        let _ = with_rng(|r| r.gen::<f64>());
        seed_rng(1);
        let h2 = hash_snapshot(&capture());
        assert_eq!(h1, h2, "fixed-seed key must ignore StdRng padding");
    }

    #[test]
    fn draw_count_changes_hash() {
        seed_rng(1);
        let h0 = hash_snapshot(&capture());
        let _ = with_rng(|r| r.gen::<f64>());
        let h1 = hash_snapshot(&capture());
        assert_ne!(h0, h1);
    }
}
