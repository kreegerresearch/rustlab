//! Process-wide starting preference for the SQLite persistent function
//! cache.
//!
//! `[cache] enabled` / `--cache` set the host's **default** starting
//! state (`Allowed` vs soft `Denied`). An explicit `cache enable` (or
//! `cache enable "path"` / `cache "path"`) opens a store in every host
//! — scripts, notebooks, piped stdin, and the REPL — unless
//! `--no-cache` installed [`PersistentCachePolicy::ForcedOff`].
//! `cache disable` / `cache off` closes an open store even when the
//! default was `Allowed`.
//!
//! Precedence (high → low): `--no-cache` → explicit `cache enable` /
//! `cache disable` → `--cache` / rc `[cache] enabled` → built-in
//! default off. A library [`crate::Evaluator`] with the policy unset
//! still allows `cache enable` so in-process tests keep working.

use std::sync::atomic::{AtomicU8, Ordering};

const UNSET: u8 = 0;
const DENY: u8 = 1;
const ALLOW: u8 = 2;
const FORCED_OFF: u8 = 3;

static HOST: AtomicU8 = AtomicU8::new(UNSET);

/// Host default for the persistent cache before any `cache enable` /
/// `cache disable` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistentCachePolicy {
    /// No host installed — library evaluators allow `cache enable`.
    Unset,
    /// Starting preference on (`--cache` or `[cache] enabled = true`).
    Allowed,
    /// Starting preference off (default / `[cache] enabled = false`).
    /// An explicit `cache enable` still opens a store.
    Denied,
    /// Hard deny (`--no-cache`). `cache enable` prints the disabled
    /// notice and never opens a store.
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

    /// `true` when the host's starting preference is on (or unset).
    pub fn is_permitted(self) -> bool {
        matches!(self, Self::Allowed | Self::Unset)
    }

    /// `true` when `--no-cache` (or an equivalent hard deny) is in force.
    pub fn is_forced_off(self) -> bool {
        matches!(self, Self::ForcedOff)
    }
}

/// Install the host starting preference. `None` restores the unset
/// (library) state. `Some(true)` is [`PersistentCachePolicy::Allowed`];
/// `Some(false)` is soft [`PersistentCachePolicy::Denied`]. Prefer
/// [`set_host_persistent_cache_policy`] when installing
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
/// Both soft deny and forced-off report as `Some(false)` (the starting
/// preference is off). Forced-off is distinguished only via
/// [`host_persistent_cache_policy`].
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
