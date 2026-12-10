//! Interactive REPL opt-in for `cache enable`.
//!
//! Soft-denied hosts (default / `[cache] enabled = false`) still refuse
//! `cache enable` from scripts, but a statement marked as typed at an
//! interactive prompt may open the store. `--no-cache` (forced off)
//! blocks even that path. `run` of a script file clears the interactive
//! flag so a file's `cache enable` stays opt-in.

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

fn capture_enable(ev: &mut Evaluator, src: &str) -> String {
    rustlab_script::start_capture();
    run(ev, src).expect("script");
    rustlab_script::stop_capture()
}

#[test]
fn interactive_prompt_enables_under_soft_deny() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repl.rcache");
    let src = format!("cache enable \"{}\"\n", path.display());

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_permitted(false);
    ev.set_interactive_cache_opt_in(true);

    let out = capture_enable(&mut ev, &src);
    assert!(
        out.contains("cache: active"),
        "interactive enable should confirm the store, got:\n{out}"
    );
    assert!(ev.cache_active(), "store should be open");
    assert!(path.is_file(), "interactive enable must create the store");
    // Typed opt-in sticks for the rest of the session.
    assert!(
        ev.persistent_cache_is_permitted(),
        "interactive enable should mark the session as opted in"
    );
}

#[test]
fn interactive_prompt_blocked_when_forced_off() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blocked.rcache");
    let src = format!("cache enable \"{}\"\n", path.display());

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_forced_off(true);
    ev.set_persistent_cache_permitted(false);
    ev.set_interactive_cache_opt_in(true);

    let out = capture_enable(&mut ev, &src);
    assert!(
        out.contains("cache: disabled"),
        "forced-off must keep the disabled notice, got:\n{out}"
    );
    assert!(!ev.cache_active());
    assert!(!path.exists(), "--no-cache must not create a store file");
}

#[test]
fn soft_deny_without_interactive_stays_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("script.rcache");
    let src = format!("cache enable \"{}\"\n", path.display());

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_permitted(false);
    // interactive_cache_opt_in defaults to false — script / piped path.

    let out = capture_enable(&mut ev, &src);
    assert!(out.contains("cache: disabled"), "stdout:\n{out}");
    assert!(!ev.cache_active());
    assert!(!path.exists());
}

#[test]
fn run_script_from_interactive_session_does_not_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("needs_optin.rlab");
    let store = dir.path().join("from_run.rcache");
    std::fs::write(
        &script,
        format!("cache enable \"{}\"\ncache status\n", store.display()),
    )
    .unwrap();

    let mut ev = Evaluator::new();
    ev.set_persistent_cache_permitted(false);
    // Simulate a typed `run file.rlab` at the prompt: the outer
    // interactive flag is on, but exec_run_path must clear it.
    ev.set_interactive_cache_opt_in(true);

    rustlab_script::start_capture();
    ev.exec_run_path(script.to_str().unwrap())
        .expect("run script");
    let out = rustlab_script::stop_capture();

    assert!(
        out.contains("cache: disabled"),
        "run from REPL must not treat the file as typed opt-in:\n{out}"
    );
    assert!(
        out.contains("cache: off"),
        "status should stay off:\n{out}"
    );
    assert!(!store.exists(), "run-of-script must not create the store");
    assert!(
        ev.interactive_cache_opt_in_is_set(),
        "exec_run_path should restore the caller's interactive flag"
    );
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
        "default / rc false is soft deny"
    );
    assert_eq!(
        resolve_persistent_cache_policy(Some(true), false),
        PersistentCachePolicy::Allowed,
        "--cache wins over rc false"
    );
    assert_eq!(
        resolve_persistent_cache_policy(None, true),
        PersistentCachePolicy::Allowed,
        "rc enabled = true allows"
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
