//! Process-wide permission for the SQLite persistent function cache.
//!
//! `cache enable` opens or creates a store only when this policy allows
//! it. The CLI and notebook binaries set the policy from `--cache` /
//! `--no-cache` and `[cache] enabled` before they build an evaluator.
//! A library [`crate::Evaluator`] with the policy unset still allows
//! `cache enable`, so in-process tests keep working. Notebook execution
//! treats an unset policy as deny, so a render does not create
//! `cache.db` unless the binary opted in.
//!
//! Precedence (high → low): CLI flag (`--cache` / `--no-cache`) → a
//! `cache enable` typed at an interactive REPL prompt → rc
//! `[cache] enabled` → default off. Soft deny (`Denied`) is what the
//! default and `enabled = false` install; interactive REPL typing may
//! override it. `--no-cache` installs [`PersistentCachePolicy::ForcedOff`],
//! which nothing overrides.

use std::sync::atomic::{AtomicU8, Ordering};

const UNSET: u8 = 0;
const DENY: u8 = 1;
const ALLOW: u8 = 2;
const FORCED_OFF: u8 = 3;

static HOST: AtomicU8 = AtomicU8::new(UNSET);

/// Host policy for whether `cache enable` may open a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistentCachePolicy {
    /// No host installed — library evaluators allow `cache enable`.
    Unset,
    /// Host opted in (`--cache` or `[cache] enabled = true`).
    Allowed,
    /// Soft deny (default / `[cache] enabled = false`). Scripts and
    /// notebooks stay off; an interactive REPL prompt may opt in.
    Denied,
    /// Hard deny (`--no-cache`). Nothing may open a store.
    ForcedOff,
}

impl PersistentCachePolicy {
    fn from_u8(v: u8) -> Self {
        match v {
            ALLOW => Self::Allowed,
            DENY => Self::Denied,
            FORCED_OFF => Self::ForcedOff,
            _ => Self::Unset,
        }
    }

    fn as_u8(self) -> u8 {
        match self {
            Self::Unset => UNSET,
            Self::Denied => DENY,
            Self::Allowed => ALLOW,
            Self::ForcedOff => FORCED_OFF,
        }
    }

    /// `true` when `cache enable` is allowed without an interactive override.
    pub fn is_permitted(self) -> bool {
        matches!(self, Self::Allowed | Self::Unset)
    }

    /// `true` when `--no-cache` (or an equivalent hard deny) is in force.
    pub fn is_forced_off(self) -> bool {
        matches!(self, Self::ForcedOff)
    }
}

/// Install the host policy. `None` restores the unset (library) state.
/// `Some(true)` lets `cache enable` open a store. `Some(false)` is a
/// soft deny (scripts refuse; an interactive REPL may still opt in).
/// Prefer [`set_host_persistent_cache_policy`] when installing
/// [`PersistentCachePolicy::ForcedOff`] for `--no-cache`.
pub fn set_host_persistent_cache(permitted: Option<bool>) {
    let policy = match permitted {
        None => PersistentCachePolicy::Unset,
        Some(false) => PersistentCachePolicy::Denied,
        Some(true) => PersistentCachePolicy::Allowed,
    };
    set_host_persistent_cache_policy(policy);
}

/// Install the full host policy, including hard deny for `--no-cache`.
pub fn set_host_persistent_cache_policy(policy: PersistentCachePolicy) {
    HOST.store(policy.as_u8(), Ordering::Relaxed);
}

/// Current host policy.
pub fn host_persistent_cache_policy() -> PersistentCachePolicy {
    PersistentCachePolicy::from_u8(HOST.load(Ordering::Relaxed))
}

/// `Some(true)` / `Some(false)` when a host set the policy, `None` when unset.
///
/// Both soft deny and forced-off report as `Some(false)` so existing
/// notebook code that only checks a bool keeps refusing `cache enable`.
pub fn host_persistent_cache() -> Option<bool> {
    match host_persistent_cache_policy() {
        PersistentCachePolicy::Allowed => Some(true),
        PersistentCachePolicy::Denied | PersistentCachePolicy::ForcedOff => Some(false),
        PersistentCachePolicy::Unset => None,
    }
}

/// CLI / config resolution as a bool. An explicit flag wins over the rc
/// key. `cli` is `Some(true)` for `--cache` and `Some(false)` for
/// `--no-cache`. Prefer [`resolve_persistent_cache_policy`] when the
/// caller needs to distinguish soft deny from forced off.
pub fn resolve_persistent_cache(cli: Option<bool>, config_enabled: bool) -> bool {
    matches!(
        resolve_persistent_cache_policy(cli, config_enabled),
        PersistentCachePolicy::Allowed
    )
}

/// CLI / config resolution. `--no-cache` → [`ForcedOff`]; `--cache` or
/// rc true → [`Allowed`]; otherwise soft [`Denied`].
pub fn resolve_persistent_cache_policy(
    cli: Option<bool>,
    config_enabled: bool,
) -> PersistentCachePolicy {
    match cli {
        Some(false) => PersistentCachePolicy::ForcedOff,
        Some(true) => PersistentCachePolicy::Allowed,
        None if config_enabled => PersistentCachePolicy::Allowed,
        None => PersistentCachePolicy::Denied,
    }
}
