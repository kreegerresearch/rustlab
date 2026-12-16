//! Run-time impurity / RNG tracking for the persistent function cache.
//!
//! While a cache-eligible user function is executing, a probe frame on
//! a thread-local stack records:
//!
//! - whether the body drew from the RNG (`used_rng`)
//! - whether it seeded with a fixed seed *before* any draw (`self_seeded`)
//! - whether it reseeds from OS entropy (`entropy_reseed` — uncacheable)
//! - whether it called a non-RNG impure builtin (`runtime_impure`)
//!
//! Nested cacheable calls push their own frames; an impure event marks
//! every frame on the stack so a helper that plots (or shuffles) also
//! makes the outer caller uncacheable.

use std::cell::RefCell;

thread_local! {
    static STACK: RefCell<Vec<CacheCallProbe>> = const { RefCell::new(Vec::new()) };
}

/// Per-invocation observation record for one cache-eligible call.
#[derive(Debug, Clone, Default)]
pub struct CacheCallProbe {
    /// Any `rand` / `randn` / … draw (or other `with_rng` use).
    pub used_rng: bool,
    /// A fixed `seed(N)` / `rng(N)` / `rng("default")` happened before
    /// the first draw on this frame.
    pub self_seeded: bool,
    /// `seed()` / `rng("shuffle")` (or any entropy reseed) ran.
    pub entropy_reseed: bool,
    /// Clock / I/O / plotting / widget / TTY side effect.
    pub runtime_impure: bool,
}

/// Push a fresh probe frame. Returns a guard that pops on drop.
pub fn push_frame() -> ProbeGuard {
    STACK.with(|s| s.borrow_mut().push(CacheCallProbe::default()));
    ProbeGuard { active: true }
}

/// RAII pop for [`push_frame`]. Calling [`ProbeGuard::take`] extracts
/// the frame early; otherwise drop pops and discards.
pub struct ProbeGuard {
    active: bool,
}

impl ProbeGuard {
    /// Pop and return the frame. Further drop is a no-op.
    pub fn take(mut self) -> CacheCallProbe {
        self.active = false;
        STACK.with(|s| s.borrow_mut().pop().unwrap_or_default())
    }
}

impl Drop for ProbeGuard {
    fn drop(&mut self) {
        if self.active {
            STACK.with(|s| {
                let _ = s.borrow_mut().pop();
            });
        }
    }
}

/// `true` when at least one probe frame is active on this thread.
pub fn is_active() -> bool {
    STACK.with(|s| !s.borrow().is_empty())
}

fn map_all(f: impl Fn(&mut CacheCallProbe)) {
    STACK.with(|s| {
        for frame in s.borrow_mut().iter_mut() {
            f(frame);
        }
    });
}

/// Record an RNG draw (any `with_rng` use).
pub fn note_rng_draw() {
    map_all(|p| {
        p.used_rng = true;
    });
}

/// Record a fixed reseeds (`seed(N)`, `rng(N)`, `rng("default")`).
/// Counts as self-seeding only when no draw has happened yet on that
/// frame.
pub fn note_fixed_seed() {
    map_all(|p| {
        if !p.used_rng {
            p.self_seeded = true;
        }
    });
}

/// Record an entropy reseed (`seed()`, `rng("shuffle")`).
pub fn note_entropy_reseed() {
    map_all(|p| {
        p.entropy_reseed = true;
    });
}

/// Record a non-RNG impure side effect.
pub fn note_runtime_impure() {
    map_all(|p| {
        p.runtime_impure = true;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_frames_share_impurity_upward() {
        let outer = push_frame();
        let inner = push_frame();
        note_runtime_impure();
        let inner_p = inner.take();
        let outer_p = outer.take();
        assert!(inner_p.runtime_impure);
        assert!(outer_p.runtime_impure);
    }

    #[test]
    fn self_seed_before_draw_sets_flag() {
        let g = push_frame();
        note_fixed_seed();
        note_rng_draw();
        let p = g.take();
        assert!(p.self_seeded);
        assert!(p.used_rng);
    }

    #[test]
    fn draw_before_seed_is_not_self_seeded() {
        let g = push_frame();
        note_rng_draw();
        note_fixed_seed();
        let p = g.take();
        assert!(!p.self_seeded);
        assert!(p.used_rng);
    }
}
