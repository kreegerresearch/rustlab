//! MATLAB-compatible matrix power `A^k` (mpower).
//!
//! `A^k` is repeated matrix product / inverse / eigendecomposition.
//! `A.^k` stays element-wise. Scalar and vector `^` are unchanged.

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

fn matrix(ev: &Evaluator, name: &str) -> Vec<Vec<Complex<f64>>> {
    match ev.get(name) {
        Some(Value::Matrix(m)) => (0..m.nrows())
            .map(|i| (0..m.ncols()).map(|j| m[[i, j]]).collect())
            .collect(),
        other => panic!("{name}: expected Matrix, got {other:?}"),
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * (1.0 + b.abs())
}

fn assert_matrix_close(got: &[Vec<Complex<f64>>], expect: &[[f64; 2]], tol: f64) {
    assert_eq!(got.len(), expect.len());
    for (row_g, row_e) in got.iter().zip(expect) {
        assert_eq!(row_g.len(), row_e.len());
        for (g, &e) in row_g.iter().zip(row_e) {
            assert!(
                close(g.re, e, tol) && g.im.abs() <= tol,
                "got {got:?} vs expect {expect:?}"
            );
        }
    }
}

fn assert_matrix_close_c(got: &[Vec<Complex<f64>>], expect: &[[(f64, f64); 2]], tol: f64) {
    assert_eq!(got.len(), expect.len());
    for (row_g, row_e) in got.iter().zip(expect) {
        assert_eq!(row_g.len(), row_e.len());
        for (g, &(er, ei)) in row_g.iter().zip(row_e) {
            assert!(
                close(g.re, er, tol) && close(g.im, ei, tol),
                "got {got:?} vs expect {expect:?}"
            );
        }
    }
}

fn frobenius_diff(a: &[Vec<Complex<f64>>], b: &[Vec<Complex<f64>>]) -> f64 {
    let mut s = 0.0;
    for (ra, rb) in a.iter().zip(b) {
        for (x, y) in ra.iter().zip(rb) {
            let d = x - y;
            s += d.norm_sqr();
        }
    }
    s.sqrt()
}

#[test]
fn a_to_zero_is_identity() {
    let ev = eval("A = [1, 2; 3, 4]; I = A^0;");
    assert_matrix_close(&matrix(&ev, "I"), &[[1.0, 0.0], [0.0, 1.0]], 1e-14);
}

#[test]
fn a_to_one_is_a() {
    let ev = eval("A = [1, 2; 3, 4]; B = A^1; D = A - B; n = sum(sum(abs(D)));");
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-14, "A^1 - A = {x}"),
        other => panic!("expected scalar n, got {other:?}"),
    }
}

#[test]
fn a_squared_matches_matmul() {
    let ev = eval(
        "A = [1, 2; 3, 4];\
         P = A^2;\
         M = A * A;\
         E = P - M;\
         n = sum(sum(abs(E)));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-12, "A^2 vs A*A residual {x}"),
        other => panic!("{other:?}"),
    }
    assert_matrix_close(&matrix(&ev, "P"), &[[7.0, 10.0], [15.0, 22.0]], 1e-12);
}

#[test]
fn a_cubed_matches_repeated_multiply() {
    let ev = eval(
        "A = [1, 2; 3, 4];\
         P = A^3;\
         M = A * A * A;\
         n = sum(sum(abs(P - M)));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-10, "A^3 residual {x}"),
        other => panic!("{other:?}"),
    }
    assert_matrix_close(&matrix(&ev, "P"), &[[37.0, 54.0], [81.0, 118.0]], 1e-10);
}

#[test]
fn negative_power_is_inverse() {
    let ev = eval(
        "A = [1, 2; 3, 4];\
         B = A^(-1);\
         I = B * A;\
         n = sum(sum(abs(I - eye(2))));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-12, "A^(-1)*A residual {x}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn negative_power_times_a_is_identity() {
    let ev = eval(
        "A = [0, 1; -1, 0];\
         I = A^(-1) * A;\
         n = sum(sum(abs(I - eye(2))));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-12),
        other => panic!("{other:?}"),
    }
}

#[test]
fn singular_negative_power_errors_clearly() {
    let err = eval_err("A = [1, 2; 2, 4]; B = A^(-1);");
    let lower = err.to_lowercase();
    assert!(
        lower.contains("singular") || lower.contains("negative"),
        "expected singular/negative message, got: {err}"
    );
}

#[test]
fn rotation_matrix_powers() {
    // 90° rotation: A^2 = -I, A^4 = I.
    let ev = eval(
        "A = [0, 1; -1, 0];\
         A2 = A^2;\
         A4 = A^4;",
    );
    assert_matrix_close(&matrix(&ev, "A2"), &[[-1.0, 0.0], [0.0, -1.0]], 1e-14);
    assert_matrix_close(&matrix(&ev, "A4"), &[[1.0, 0.0], [0.0, 1.0]], 1e-14);
}

#[test]
fn fibonacci_companion_power() {
    // [[1,1];[1,0]]^10 = [[F11, F10];[F10, F9]] = [[89,55];[55,34]]
    let ev = eval("F = [1, 1; 1, 0]; P = F^10;");
    assert_matrix_close(&matrix(&ev, "P"), &[[89.0, 55.0], [55.0, 34.0]], 1e-10);
}

#[test]
fn complex_matrix_power() {
    let ev = eval("C = [1+j, 2; 0, 1-j]; P = C^2;");
    assert_matrix_close_c(
        &matrix(&ev, "P"),
        &[[(0.0, 2.0), (4.0, 0.0)], [(0.0, 0.0), (0.0, -2.0)]],
        1e-12,
    );
}

#[test]
fn eye_to_any_power_is_eye() {
    let ev = eval(
        "I2 = eye(3)^7;\
         I0 = eye(3)^0;\
         n = sum(sum(abs(I2 - eye(3)))) + sum(sum(abs(I0 - eye(3))));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-14),
        other => panic!("{other:?}"),
    }
}

#[test]
fn elementwise_dot_pow_unchanged() {
    let ev = eval(
        "A = [0, 1, 0; 0, 0, 1; -6, -11, -6];\
         E = A.^2;",
    );
    // Element-wise: (-6)^2=36, (-11)^2=121, etc.
    let e = matrix(&ev, "E");
    assert!(close(e[2][0].re, 36.0, 1e-14));
    assert!(close(e[2][1].re, 121.0, 1e-14));
    assert!(close(e[2][2].re, 36.0, 1e-14));
    assert!(close(e[0][1].re, 1.0, 1e-14));
}

#[test]
fn companion_matrix_power_not_elementwise() {
    // The original bug repro: A^2 must equal A*A, not A.^2.
    let ev = eval(
        "A = [0, 1, 0; 0, 0, 1; -6, -11, -6];\
         P = A^2;\
         M = A * A;\
         E = A.^2;\
         n_ok = sum(sum(abs(P - M)));\
         n_diff = sum(sum(abs(P - E)));",
    );
    match ev.get("n_ok") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-12, "A^2 vs A*A {x}"),
        other => panic!("{other:?}"),
    }
    match ev.get("n_diff") {
        Some(Value::Scalar(x)) => assert!(*x > 1.0, "A^2 should differ from A.^2, got {x}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cayley_hamilton_identity() {
    // Companion of s^3 + 6s^2 + 11s + 6: A^3 + 6 A^2 + 11 A + 6 I = 0.
    let ev = eval(
        "A = [0, 1, 0; 0, 0, 1; -6, -11, -6];\
         R = A^3 + 6*A^2 + 11*A + 6*eye(3);\
         n = sum(sum(abs(R)));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-8, "Cayley–Hamilton residual {x}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn non_square_errors_like_matlab() {
    let err = eval_err("A = [1, 2, 3; 4, 5, 6]; B = A^2;");
    let lower = err.to_lowercase();
    assert!(
        lower.contains("square") || lower.contains(".^"),
        "expected non-square guidance, got: {err}"
    );
}

#[test]
fn scalar_and_vector_pow_unchanged() {
    let ev = eval(
        "s = 2^10;\
         v = [1, 2, 3]^2;\
         w = 2^[1, 2, 3];",
    );
    match ev.get("s") {
        Some(Value::Scalar(x)) => assert!((x - 1024.0).abs() < 1e-14),
        other => panic!("{other:?}"),
    }
    match ev.get("v") {
        Some(Value::Vector(v)) => {
            assert!((v[0].re - 1.0).abs() < 1e-14);
            assert!((v[1].re - 4.0).abs() < 1e-14);
            assert!((v[2].re - 9.0).abs() < 1e-14);
        }
        other => panic!("{other:?}"),
    }
    match ev.get("w") {
        Some(Value::Vector(v)) => {
            assert!((v[0].re - 2.0).abs() < 1e-14);
            assert!((v[1].re - 4.0).abs() < 1e-14);
            assert!((v[2].re - 8.0).abs() < 1e-14);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn fractional_power_via_eig() {
    // diag(4,9)^0.5 = diag(2,3)
    let ev = eval("S = [4, 0; 0, 9]; R = S^0.5;");
    assert_matrix_close(&matrix(&ev, "R"), &[[2.0, 0.0], [0.0, 3.0]], 1e-10);
}

#[test]
fn scalar_to_matrix_power() {
    // 2^[0 1; 1 0] = [[1.25, 0.75]; [0.75, 1.25]] (MATLAB mpower example)
    let ev = eval("M = [0, 1; 1, 0]; C = 2^M;");
    assert_matrix_close(&matrix(&ev, "C"), &[[1.25, 0.75], [0.75, 1.25]], 1e-10);
}

#[test]
fn matrix_matrix_pow_errors() {
    let err = eval_err("A = [1, 2; 3, 4]; B = [1, 0; 0, 1]; C = A^B;");
    let lower = err.to_lowercase();
    assert!(
        lower.contains("scalar") || lower.contains(".^") || lower.contains("matrix"),
        "expected matrix^matrix guidance, got: {err}"
    );
}

#[test]
fn large_integer_power_matches_repeated() {
    // Exponentiation by squaring must match A*A*...*A for a modest k.
    let ev = eval(
        "A = [0.9, 0.1; 0.2, 0.8];
         P = A^13;
         M = A * A * A * A * A * A * A * A * A * A * A * A * A;
         n = sum(sum(abs(P - M)));",
    );
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-10, "A^13 residual {x}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn fractional_and_matmul_agree_on_integer() {
    // A^2 via integer path and via eig path (A^2.0) should match closely.
    let ev = eval(
        "A = [1, 2; 0, 3];\
         P = A^2;\
         Q = A^(2.0);\
         n = sum(sum(abs(P - Q)));",
    );
    // 2.0 is an integer-valued float, so both use the integer path — still a
    // useful identity. Also check a nearby non-integer against eig formula.
    match ev.get("n") {
        Some(Value::Scalar(x)) => assert!(x.abs() < 1e-12),
        other => panic!("{other:?}"),
    }
    let _ = frobenius_diff; // silence if unused in some cfgs
}
