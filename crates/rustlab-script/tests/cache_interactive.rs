//! Explicit `cache enable` / `cache disable` override the rc default.
//!
//! Only `--no-cache` (forced off) blocks `cache enable`. Soft deny
//! (default / `[cache] enabled = false`) is just the starting state:
//! an explicit enable opens the store from scripts, `run`, and the
//! REPL alike. `cache disable` (alias of `cache off`) closes it even
//! when the host default was Allowed.

use rustlab_script::eval::Evaluator;
use rustlab_script::lexer::tokenize;
use rustlab_script::parser::parse;
use rustlab_script::{
    host_persistent_cache_policy, set_host_persistent_cache_policy, PersistentCachePolicy,
};
use std::sync::Mutex;

static HOST_LOCK: Mutex<()> = Mutex::new(());

fn run(ev: &mut Evaluator, src: &str) -> Result<(), rustlab_script::ScriptError> {
    let toks = tokenize(src)?;
    let stmts = parse(toks)?;
    ev.run_script(&stmts)
}

fn capture(ev: &mut Evaluator, src: &str) -> String {
    rustlab_script::start_capture();
    run(ev, src).expect("script");
    rustlab_script::stop_capture()
}

#[test]
fn enable_overrides_soft_deny() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("script.rcache");
    let src = format!("cache enable \"{}\"\n", path.display());

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_permitted(false); // soft deny / rc false

    let out = capture(&mut ev, &src);
    assert!(
        out.contains("cache: active"),
        "explicit enable should open under soft deny:\n{out}"
    );
    assert!(ev.cache_active());
    assert!(path.is_file());
}

#[test]
fn enable_blocked_when_forced_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocked.rcache");
    let src = format!("cache enable \"{}\"\n", path.display());

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_forced_off(true);

    let out = capture(&mut ev, &src);
    assert!(
        out.contains("cache: disabled"),
        "forced-off must keep the disabled notice:\n{out}"
    );
    assert!(!ev.cache_active());
    assert!(!path.exists());
}

#[test]
fn run_script_enable_overrides_soft_deny() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("from_run.rlab");
    let store = dir.path().join("from_run.rcache");
    std::fs::write(
        &script,
        format!("cache enable \"{}\"\ncache status\n", store.display()),
    )
    .unwrap();

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_permitted(false);

    let out = {
        rustlab_script::start_capture();
        ev.exec_run_path(script.to_str().unwrap())
            .expect("run script");
        rustlab_script::stop_capture()
    };

    assert!(
        out.contains("cache: active"),
        "run-of-script enable should open under soft deny:\n{out}"
    );
    assert!(store.is_file());
    assert!(ev.cache_active());
}

#[test]
fn disable_closes_store_after_enable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.rcache");
    let mut ev = Evaluator::new();
    // Simulate rc enabled = true starting permission.
    ev.set_persistent_cache_permitted(true);

    let out = capture(
        &mut ev,
        &format!(
            "cache enable \"{}\"\ncache disable\ncache status\n",
            path.display()
        ),
    );
    assert!(
        out.contains("cache: active"),
        "enable should open first:\n{out}"
    );
    assert!(
        out.contains("cache: off"),
        "disable should leave status off:\n{out}"
    );
    assert!(!ev.cache_active(), "disable must close the store");
    assert!(path.is_file(), "disable preserves the DB file");
}

#[test]
fn disable_is_alias_of_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alias.rcache");
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!("cache enable \"{}\"\ncache off\n", path.display()),
    )
    .unwrap();
    assert!(!ev.cache_active());

    run(
        &mut ev,
        &format!("cache enable \"{}\"\ncache disable\n", path.display()),
    )
    .unwrap();
    assert!(!ev.cache_active());
}

#[test]
fn resolve_policy_distinguishes_no_cache_from_default() {
    use rustlab_script::resolve_persistent_cache_policy;

    assert_eq!(
        resolve_persistent_cache_policy(Some(false), true),
        PersistentCachePolicy::ForcedOff,
        "--no-cache wins over rc enabled = true"
    );
    assert_eq!(
        resolve_persistent_cache_policy(None, false),
        PersistentCachePolicy::Denied,
        "default / rc false is soft deny (starting off)"
    );
    assert_eq!(
        resolve_persistent_cache_policy(Some(true), false),
        PersistentCachePolicy::Allowed,
        "--cache wins over rc false"
    );
    assert_eq!(
        resolve_persistent_cache_policy(None, true),
        PersistentCachePolicy::Allowed,
        "rc enabled = true is starting on"
    );
}

#[test]
fn host_policy_forced_off_round_trips() {
    let _guard = HOST_LOCK.lock().unwrap();
    set_host_persistent_cache_policy(PersistentCachePolicy::ForcedOff);
    assert_eq!(
        host_persistent_cache_policy(),
        PersistentCachePolicy::ForcedOff
    );
    assert_eq!(rustlab_script::host_persistent_cache(), Some(false));
    set_host_persistent_cache_policy(PersistentCachePolicy::Unset);
}
