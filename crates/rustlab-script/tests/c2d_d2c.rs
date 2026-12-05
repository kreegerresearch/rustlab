//! MATLAB-compatible `c2d` / `d2c` reference and edge-case tests.
//!
//! Anchors: first-order lag, double integrator, second-order underdamped,
//! round trips, and argument validation.

use num_complex::Complex;
use rustlab_script::{Evaluator, Value};

fn eval(src: &str) -> Evaluator {
    let src = format!("{src}\n");
    let tokens = rustlab_script::lexer::tokenize(&src).unwrap();
    let stmts = rustlab_script::parser::parse(tokens).unwrap();
    let mut ev = Evaluator::new();
    ev.run(&stmts)
        .unwrap_or_else(|e| panic!("{e}\n--- source ---\n{src}"));
    ev
}

fn eval_err(src: &str) -> String {
    let src = format!("{src}\n");
    let tokens = rustlab_script::lexer::tokenize(&src).unwrap();
    let stmts = rustlab_script::parser::parse(tokens).unwrap();
    let mut ev = Evaluator::new();
    match ev.run(&stmts) {
        Err(e) => e.to_string(),
        Ok(()) => panic!("expected an error\n{src}"),
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * (1.0 + b.abs())
}

fn get_matrix(ev: &Evaluator, name: &str) -> Vec<Vec<Complex<f64>>> {
    match ev.get(name) {
        Some(Value::Matrix(m)) => (0..m.nrows())
            .map(|i| (0..m.ncols()).map(|j| m[[i, j]]).collect())
            .collect(),
        other => panic!("{name}: expected Matrix, got {other:?}"),
    }
}

fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
    match ev.get(name) {
        Some(Value::Scalar(x)) => *x,
        Some(Value::Complex(c)) if c.im.abs() < 1e-12 => c.re,
        Some(Value::Matrix(m)) if m.len() == 1 => m[[0, 0]].re,
        Some(Value::Vector(v)) if v.len() == 1 => v[0].re,
        other => panic!("{name}: expected scalar, got {other:?}"),
    }
}

fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
    match ev.get(name) {
        Some(Value::Vector(v)) => v.iter().map(|c| c.re).collect(),
        Some(Value::Matrix(m)) if m.nrows() == 1 || m.ncols() == 1 => {
            m.iter().map(|c| c.re).collect()
        }
        other => panic!("{name}: expected vector, got {other:?}"),
    }
}

// ── First-order lag ──────────────────────────────────────────────────────────

#[test]
fn zoh_first_order_lag_abcd() {
    // G(s) = a/(s+a) → ss: A=-a, B=a, C=1, D=0
    let a = 2.0_f64;
    let ts = 0.1_f64;
    let ev = eval(&format!(
        "A = {}; B = {}; C = 1; D = 0; Ts = {};\n\
         [Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts);",
        -a, a, ts
    ));
    let ad = get_matrix(&ev, "Ad");
    let bd = get_matrix(&ev, "Bd");
    let expect_ad = (-a * ts).exp();
    let expect_bd = 1.0 - expect_ad;
    assert!(close(ad[0][0].re, expect_ad, 1e-12), "Ad={}", ad[0][0].re);
    assert!(close(bd[0][0].re, expect_bd, 1e-12), "Bd={}", bd[0][0].re);
    assert!(close(get_matrix(&ev, "Cd")[0][0].re, 1.0, 1e-12));
    assert!(get_matrix(&ev, "Dd")[0][0].re.abs() < 1e-12);
}

#[test]
fn zoh_first_order_lag_tf_form() {
    let a = 1.5_f64;
    let ts = 0.05_f64;
    let ev = eval(&format!(
        "[numd, dend] = c2d([{a}], [1, {a}], {ts});"
    ));
    let numd = get_vec(&ev, "numd");
    let dend = get_vec(&ev, "dend");
    let ad = (-a * ts).exp();
    // dend should be [1, -exp(-a Ts)]
    assert!(close(dend[0], 1.0, 1e-10), "dend={dend:?}");
    assert!(close(dend[1], -ad, 1e-10), "dend={dend:?}");
    // DC gain of discrete = sum(numd)/sum(dend) = 1 (same as continuous)
    let gdc = numd.iter().sum::<f64>() / dend.iter().sum::<f64>();
    assert!(close(gdc, 1.0, 1e-8), "DC gain {gdc}");
}

#[test]
fn tustin_first_order_lag_closed_form() {
    let a = 1.0_f64;
    let ts = 0.2_f64;
    let ev = eval(&format!(
        "[Ad, Bd, Cd, Dd] = c2d(-{a}, {a}, 1, 0, {ts}, \"tustin\");"
    ));
    let ad = get_matrix(&ev, "Ad")[0][0].re;
    let bd = get_matrix(&ev, "Bd")[0][0].re;
    let cd = get_matrix(&ev, "Cd")[0][0].re;
    let dd = get_matrix(&ev, "Dd")[0][0].re;
    let expect_ad = (1.0 - a * ts / 2.0) / (1.0 + a * ts / 2.0);
    let expect_bd = a * ts / (1.0 + a * ts / 2.0);
    let expect_cd = 1.0 / (1.0 + a * ts / 2.0);
    let expect_dd = a * ts / (2.0 * (1.0 + a * ts / 2.0));
    assert!(close(ad, expect_ad, 1e-12), "Ad {ad} vs {expect_ad}");
    assert!(close(bd, expect_bd, 1e-12), "Bd {bd} vs {expect_bd}");
    assert!(close(cd, expect_cd, 1e-12), "Cd {cd} vs {expect_cd}");
    assert!(close(dd, expect_dd, 1e-12), "Dd {dd} vs {expect_dd}");
}

// ── Double integrator ────────────────────────────────────────────────────────

#[test]
fn zoh_double_integrator() {
    let ts = 0.1;
    let ev = eval(&format!(
        "A = [0, 1; 0, 0]; B = [0; 1]; C = [1, 0]; D = 0;\n\
         [Ad, Bd, Cd, Dd] = c2d(A, B, C, D, {ts});"
    ));
    let ad = get_matrix(&ev, "Ad");
    let bd = get_matrix(&ev, "Bd");
    assert!(close(ad[0][0].re, 1.0, 1e-12));
    assert!(close(ad[0][1].re, ts, 1e-12));
    assert!(ad[1][0].re.abs() < 1e-12);
    assert!(close(ad[1][1].re, 1.0, 1e-12));
    assert!(close(bd[0][0].re, ts * ts / 2.0, 1e-12));
    assert!(close(bd[1][0].re, ts, 1e-12));
}

#[test]
fn zoh_double_integrator_round_trip() {
    let ev = eval(
        "A = [0, 1; 0, 0]; B = [0; 1]; C = [1, 0]; D = 0; Ts = 0.05;\n\
         [Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts);\n\
         [Ar, Br, Cr, Dr] = d2c(Ad, Bd, Cd, Dd, Ts);\n\
         eA = max(max(abs(Ar - A)));\n\
         eB = max(max(abs(Br - B)));",
    );
    assert!(get_scalar(&ev, "eA") < 1e-9, "A round-trip");
    assert!(get_scalar(&ev, "eB") < 1e-9, "B round-trip");
}

// ── Second-order underdamped ─────────────────────────────────────────────────

#[test]
fn zoh_second_order_underdamped_dc_gain() {
    // G(s) = 1 / (s^2 + 0.4 s + 1), ζ=0.2, ωn=1
    let ev = eval(
        "G = tf([1], [1, 0.4, 1]);\n\
         Gd = c2d(G, 0.1);\n\
         [n, d] = tfdata(Gd);\n\
         gdc = sum(n) / sum(d);",
    );
    assert!(
        close(get_scalar(&ev, "gdc"), 1.0, 1e-8),
        "DC gain of discretized underdamped plant"
    );
}

#[test]
fn zoh_second_order_poles_map_via_exp() {
    // Continuous poles of s^2 + 0.4s + 1 = 0: -0.2 ± j√(1-0.04)
    let wn = 1.0_f64;
    let zeta = 0.2;
    let sigma = -zeta * wn;
    let wd = (wn * wn * (1.0 - zeta * zeta)).sqrt();
    let ts = 0.1;
    let ev = eval(&format!(
        "G = tf([1], [1, {}, 1]);\n\
         Gd = c2d(G, {ts});\n\
         pd = pole(Gd);\n\
         # sort by imag descending so pd(1) is the +j pole",
        2.0 * zeta
    ));
    let pd = match ev.get("pd") {
        Some(Value::Vector(v)) => v.iter().copied().collect::<Vec<_>>(),
        Some(Value::Matrix(m)) => m.iter().copied().collect(),
        other => panic!("pd: {other:?}"),
    };
    assert_eq!(pd.len(), 2);
    let expect = Complex::new(sigma * ts, wd * ts).exp();
    let mut matched = false;
    for p in &pd {
        if (p.re - expect.re).abs() < 1e-8 && (p.im.abs() - expect.im.abs()) < 1e-8 {
            matched = true;
        }
    }
    assert!(matched, "discrete poles {pd:?} vs exp map {expect}");
}

#[test]
fn tustin_round_trip_second_order() {
    let ev = eval(
        "sys = ss(tf([1], [1, 0.4, 1]));\n\
         Ts = 0.05;\n\
         sysd = c2d(sys, Ts, \"tustin\");\n\
         sysc = d2c(sysd, Ts, \"tustin\");\n\
         eA = max(max(abs(sysc.A - sys.A)));\n\
         eB = max(max(abs(sysc.B - sys.B)));\n\
         eC = max(max(abs(sysc.C - sys.C)));\n\
         eD = max(max(abs(sysc.D - sys.D)));",
    );
    assert!(get_scalar(&ev, "eA") < 1e-8, "A");
    assert!(get_scalar(&ev, "eB") < 1e-8, "B");
    assert!(get_scalar(&ev, "eC") < 1e-8, "C");
    assert!(get_scalar(&ev, "eD") < 1e-8, "D");
}

#[test]
fn foh_preserves_dc_gain() {
    let ev = eval(
        "sys = ss(-1, 1, 1, 0);\n\
         sysd = c2d(sys, 0.1, \"foh\");\n\
         # DC: C (I-Ad)^{-1} Bd + Dd = 1\n\
         gdc = sysd.C * inv(eye(1) - sysd.A) * sysd.B + sysd.D;",
    );
    assert!(close(get_scalar(&ev, "gdc"), 1.0, 1e-8));
}

#[test]
fn matched_first_order_maps_pole() {
    let a = 2.0_f64;
    let ts = 0.1_f64;
    let ev = eval(&format!(
        "[numd, dend] = c2d([{a}], [1, {a}], {ts}, \"matched\");"
    ));
    let dend = get_vec(&ev, "dend");
    let expect = -(-a * ts).exp();
    assert!(close(dend[0], 1.0, 1e-10));
    assert!(close(dend[1], expect, 1e-10), "dend={dend:?}");
    let numd = get_vec(&ev, "numd");
    let gdc = numd.iter().sum::<f64>() / dend.iter().sum::<f64>();
    assert!(close(gdc, 1.0, 1e-8), "matched DC gain {gdc}");
}

// ── Edge cases ───────────────────────────────────────────────────────────────

#[test]
fn ts_nonpositive_errors() {
    let e = eval_err("c2d(-1, 1, 1, 0, 0)");
    assert!(e.contains("Ts") && e.contains("positive"), "{e}");
    let e = eval_err("c2d(-1, 1, 1, 0, -0.1)");
    assert!(e.contains("Ts") && e.contains("positive"), "{e}");
}

#[test]
fn nonsquare_a_errors() {
    let e = eval_err("[Ad,Bd,Cd,Dd] = c2d([1, 2], [1], [1], 0, 0.1)");
    assert!(e.contains("square") || e.contains("A"), "{e}");
}

#[test]
fn dimension_mismatch_errors() {
    let e = eval_err("[Ad,Bd,Cd,Dd] = c2d(eye(2), [1], [1, 0], 0, 0.1)");
    assert!(e.contains("B") || e.contains("row"), "{e}");
}

#[test]
fn d_only_system() {
    // n = 0 is awkward via ss(); pure gain via TF order 0
    let ev = eval(
        "[numd, dend] = c2d([3.5], [1], 0.1);\n\
         g = numd(1) / dend(1);",
    );
    assert!(close(get_scalar(&ev, "g"), 3.5, 1e-12));
}

#[test]
fn d2c_zoh_rejects_negative_real_eigenvalue() {
    // Ad = -0.5 has a negative real eigenvalue → logm undefined over reals
    let e = eval_err("[A,B,C,D] = d2c(-0.5, 1, 1, 0, 0.1)");
    assert!(
        e.contains("negative real") || e.contains("logarithm"),
        "{e}"
    );
}

#[test]
fn d2c_requires_ts() {
    let e = eval_err("d2c(ss(-1,1,1,0))");
    assert!(e.contains("Ts") || e.contains("expected"), "{e}");
}

#[test]
fn sys_object_c2d_returns_ss() {
    let ev = eval(
        "sys = ss(-2, 2, 1, 0);\n\
         sysd = c2d(sys, 0.1);\n\
         t = class(sysd);",
    );
    match ev.get("t") {
        Some(Value::Str(s)) => assert_eq!(s, "ss"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn prewarp_tustin_matches_at_warp_freq() {
    // With prewarp at ω, the discrete and continuous responses agree at that
    // frequency (bilinear identity). Check |G_d(e^{jωTs})| ≈ |G_c(jω)|.
    let ev = eval(
        "a = 3; Ts = 0.05; w = 10;\n\
         [Ad, Bd, Cd, Dd] = c2d(-a, a, 1, 0, Ts, \"tustin\", w);\n\
         z = exp(j*w*Ts);\n\
         Gd = Cd * inv(z - Ad) * Bd + Dd;\n\
         Gc = a / (j*w + a);\n\
         err = abs(abs(Gd) - abs(Gc));",
    );
    assert!(get_scalar(&ev, "err") < 1e-10);
}
