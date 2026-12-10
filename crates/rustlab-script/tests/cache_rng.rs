//! RNG-aware persistent cache: key includes incoming RNG state (unless
//! self-seeding), exit state is restored on a hit, shuffle / helper
//! impurity skips the store.

use rustlab_script::eval::{Evaluator, Value};
use rustlab_script::lexer::tokenize;
use rustlab_script::parser::parse;

fn run(ev: &mut Evaluator, src: &str) -> Result<(), rustlab_script::ScriptError> {
    let toks = tokenize(src)?;
    let stmts = parse(toks)?;
    ev.run_script(&stmts)
}

fn scalar(ev: &Evaluator, name: &str) -> f64 {
    match ev.get(name) {
        Some(Value::Scalar(n)) => *n,
        other => panic!("{name}: expected Scalar, got {other:?}"),
    }
}

#[test]
fn same_seed_cache_hit_matches_uncached_outputs_and_subsequent_draws() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("same.rcache");

    // Uncached reference run.
    let mut ref_ev = Evaluator::new();
    run(
        &mut ref_ev,
        "seed(42)\n\
         function y = draw(x)\n  y = x + rand()\nend\n\
         a = draw(1)\n\
         after = rand()\n",
    )
    .unwrap();
    let ref_a = scalar(&ref_ev, "a");
    let ref_after = scalar(&ref_ev, "after");

    // Re-seed between the two calls so the incoming RNG state matches
    // (a second call without reseed is a different key — see
    // `different_incoming_rng_state_is_a_miss`).
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = draw(x)\n  y = x + rand()\nend\n\
             seed(42)\n\
             a = draw(1)\n\
             seed(42)\n\
             b = draw(1)\n\
             after = rand()\n",
            store.display()
        ),
    )
    .unwrap();
    assert_eq!(scalar(&ev, "a").to_bits(), ref_a.to_bits());
    assert_eq!(scalar(&ev, "b").to_bits(), ref_a.to_bits());
    assert_eq!(scalar(&ev, "after").to_bits(), ref_after.to_bits());
    let c = ev.cache_counters();
    assert_eq!(c.misses, 1);
    assert_eq!(c.hits, 1);
}

#[test]
fn different_incoming_rng_state_is_a_miss() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("diff.rcache");
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = draw(x)\n  y = rand()\nend\n\
             seed(1)\n\
             a = draw(0)\n\
             seed(2)\n\
             b = draw(0)\n\
             seed(1)\n\
             c = draw(0)\n",
            store.display()
        ),
    )
    .unwrap();
    assert_ne!(scalar(&ev, "a").to_bits(), scalar(&ev, "b").to_bits());
    assert_eq!(scalar(&ev, "a").to_bits(), scalar(&ev, "c").to_bits());
    let c = ev.cache_counters();
    assert_eq!(c.misses, 2, "seed 1 then seed 2 are distinct keys");
    assert_eq!(c.hits, 1, "returning to seed 1 hits");
}

#[test]
fn self_seeding_function_hits_regardless_of_incoming_state() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("self.rcache");
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = fixed(_x)\n  seed(99)\n  y = rand()\nend\n\
             seed(1)\n\
             a = fixed(0)\n\
             after_a = rand()\n\
             seed(2)\n\
             b = fixed(0)\n\
             after_b = rand()\n",
            store.display()
        ),
    )
    .unwrap();
    assert_eq!(scalar(&ev, "a").to_bits(), scalar(&ev, "b").to_bits());
    // Exit state restored on the hit, so the next draw matches the
    // miss path's post-call stream (both start from seed 99 + one draw).
    assert_eq!(
        scalar(&ev, "after_a").to_bits(),
        scalar(&ev, "after_b").to_bits()
    );
    let c = ev.cache_counters();
    assert_eq!(c.misses, 1);
    assert_eq!(c.hits, 1);
}

#[test]
fn shuffle_inside_function_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("shuf.rcache");
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = shuffled(x)\n  rng(\"shuffle\")\n  y = x + rand()\nend\n\
             a = shuffled(1)\n\
             b = shuffled(1)\n",
            store.display()
        ),
    )
    .unwrap();
    let c = ev.cache_counters();
    assert_eq!(c.hits, 0, "shuffle must not produce a hit");
    assert!(c.impurity_skips >= 1, "runtime impurity/entropy skip");
    // Two real evaluations — values almost surely differ.
    assert_ne!(scalar(&ev, "a").to_bits(), scalar(&ev, "b").to_bits());
}

#[test]
fn impure_call_via_helper_is_not_cached() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("help.rcache");
    let mut ev = Evaluator::new();
    // Bare `toc` (Expr::Var env-miss → builtin) is invisible to the
    // static Call-name impurity walker. A pure-looking helper that
    // reaches `toc` at run time must still refuse the store — and so
    // must a caller that only invokes that helper.
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = helper(x)\n  y = x + toc\nend\n\
             function y = outer(x)\n  y = helper(x)\nend\n\
             tic\n\
             a = outer(1)\n\
             b = outer(1)\n",
            store.display()
        ),
    )
    .unwrap();
    assert!(
        ev.is_fn_cache_scoped("helper"),
        "bare toc is not a static Call — helper stays scoped"
    );
    assert!(ev.is_fn_cache_scoped("outer"));
    let c = ev.cache_counters();
    assert_eq!(c.hits, 0, "runtime impurity via helper must not hit");
    assert!(
        c.impurity_skips >= 1,
        "run-time probe should refuse to store"
    );
}

#[test]
fn default_startup_seed_is_zero() {
    // Fresh evaluator: first rand() equals seed(0); rand() stream.
    let mut a = Evaluator::new();
    run(&mut a, "x = rand()\n").unwrap();
    let mut b = Evaluator::new();
    run(&mut b, "seed(0)\n y = rand()\n").unwrap();
    assert_eq!(scalar(&a, "x").to_bits(), scalar(&b, "y").to_bits());
}

#[test]
fn rng_default_resets_to_startup_stream() {
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        "a = rand()\n\
         seed(123)\n\
         _ = rand()\n\
         rng(\"default\")\n\
         b = rand()\n",
    )
    .unwrap();
    assert_eq!(scalar(&ev, "a").to_bits(), scalar(&ev, "b").to_bits());
}

#[test]
fn stale_rng_wire_blob_is_a_miss() {
    // A cached row whose exit-RNG envelope predates RLRNG2 must miss
    // (deserialize fails) and recompute — same contract as a rustlab /
    // RNG-algorithm version bump invalidating the key.
    use rusqlite::Connection;

    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("stale_rng.rcache");
    let mut ev = Evaluator::new();
    run(
        &mut ev,
        &format!(
            "cache enable \"{}\"\n\
             function y = draw(x)\n  y = x + rand()\nend\n\
             seed(5)\n\
             a = draw(1)\n",
            store.display()
        ),
    )
    .unwrap();
    assert_eq!(ev.cache_counters().misses, 1);
    drop(ev);

    {
        let conn = Connection::open(&store).unwrap();
        // Truncate every value blob to a lone wrong wire version byte.
        let stale = vec![1u8];
        let n = conn
            .execute(
                "UPDATE cache_entries SET value = ?1",
                rusqlite::params![stale],
            )
            .unwrap();
        assert_eq!(n, 1);
    }

    let mut ev2 = Evaluator::new();
    run(
        &mut ev2,
        &format!(
            "cache enable \"{}\"\n\
             function y = draw(x)\n  y = x + rand()\nend\n\
             seed(5)\n\
             b = draw(1)\n\
             seed(5)\n\
             c = draw(1)\n",
            store.display()
        ),
    )
    .unwrap();
    let c = ev2.cache_counters();
    assert!(
        c.serialization_skips >= 1,
        "stale RNG/wire blob should skip deserialize: {c:?}"
    );
    // After the stale row blocks INSERT OR IGNORE refresh, every call
    // recomputes (miss or ser-skip) — never a clean hit on the old key.
    assert_eq!(c.hits, 0, "{c:?}");
}
