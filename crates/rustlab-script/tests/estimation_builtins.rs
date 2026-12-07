//! State-estimation builtins: lqe / kalman, KF / EKF steps, Madgwick / Mahony.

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

fn scalar(ev: &Evaluator, name: &str) -> f64 {
    match ev.get(name) {
        Some(Value::Scalar(n)) => *n,
        Some(Value::Matrix(m)) if m.nrows() == 1 && m.ncols() == 1 => m[[0, 0]].re,
        Some(Value::Vector(v)) if v.len() == 1 => v[0].re,
        other => panic!("expected scalar {name}, got {other:?}"),
    }
}

fn mat_re(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
    match ev.get(name).unwrap() {
        Value::Matrix(m) => (0..m.nrows())
            .map(|i| (0..m.ncols()).map(|j| m[[i, j]].re).collect())
            .collect(),
        other => panic!("expected matrix {name}, got {}", other.type_name()),
    }
}

fn assert_close(got: f64, want: f64, tol: f64, label: &str) {
    assert!(
        (got - want).abs() < tol,
        "{label}: got {got}, want {want} (tol {tol})"
    );
}

// ─── lqe / kalman (MATLAB dual of LQR / CARE) ────────────────────────────────

/// Classic LTH example: A=[0 1;1 0], G=[1;1], C=[1 0], Q=R=1 → L = (1+√2)·[1;1].
#[test]
fn lqe_matches_matlab_doc_style_example() {
    let ev = eval(
        r#"
A = [0, 1; 1, 0];
G = [1; 1];
C = [1, 0];
Q = 1;
R = 1;
[L, P, E] = lqe(A, G, C, Q, R);
ref = 1 + sqrt(2);
dL = norm(L - ref * [1; 1]);
# Dual of lqr must agree
[K, S, Ee] = lqr(A', C', G * Q * G', R);
dDual = norm(L - K');
dP = norm(P - S);
"#,
    );
    assert_close(scalar(&ev, "dL"), 0.0, 1e-8, "L vs analytic");
    assert_close(scalar(&ev, "dDual"), 0.0, 1e-10, "L vs lqr dual");
    assert_close(scalar(&ev, "dP"), 0.0, 1e-10, "P vs CARE dual");
    match ev.get("E").unwrap() {
        Value::Vector(v) => {
            assert_eq!(v.len(), 2);
            for e in v.iter() {
                assert!(e.re < 0.0, "estimator poles must be Hurwitz, got {e}");
            }
        }
        other => panic!("E should be a vector, got {}", other.type_name()),
    }
}

#[test]
fn lqe_with_cross_covariance_n() {
    let ev = eval(
        r#"
A = [0, 1; 0, 0];
G = eye(2);
C = [1, 0];
Q = eye(2);
R = 1;
N = [0.1; 0];
[L, P, E] = lqe(A, G, C, Q, R, N);
[K, S] = lqr(A', C', G * Q * G', R, G * N);
d = norm(L - K');
"#,
    );
    assert_close(scalar(&ev, "d"), 0.0, 1e-9, "N cross-term dual");
}

#[test]
fn kalman_returns_kest_l_p_and_matches_lqe() {
    let ev = eval(
        r#"
A = [0, 1; 0, -0.5];
B = [0; 1];
G = [1; 0.1];
C = [1, 0];
BG = [B, G];
D = zeros(1, 2);
sys = ss(A, BG, C, D);
Qn = 1;
Rn = 0.1;
[kest, L, P] = kalman(sys, Qn, Rn);
[L2, P2, E] = lqe(A, G, C, Qn, Rn);
dL = norm(L - L2);
dP = norm(P - P2);
# kest A = A - L C
Ae = kest.A;
dA = norm(Ae - (A - L * C));
"#,
    );
    assert_close(scalar(&ev, "dL"), 0.0, 1e-10, "kalman L vs lqe");
    assert_close(scalar(&ev, "dP"), 0.0, 1e-10, "kalman P vs lqe");
    assert_close(scalar(&ev, "dA"), 0.0, 1e-10, "kest.A");
    match ev.get("kest").unwrap() {
        Value::StateSpace { b, c, .. } => {
            // inputs = [u; y] → 1 + 1 = 2; outputs = [yhat; xhat] → 1 + 2 = 3
            assert_eq!(b.ncols(), 2);
            assert_eq!(c.nrows(), 3);
        }
        other => panic!("expected ss kest, got {}", other.type_name()),
    }
}

#[test]
fn kalman_rejects_nonzero_h() {
    let err = eval_err(
        r#"
A = [0, 1; 0, 0];
Bu = [0; 1];
G = [1; 0];
C = [1, 0];
D = zeros(1, 2);
D(1, 2) = 0.5;
sys = ss(A, [Bu, G], C, D);
kalman(sys, 1, 1);
"#,
    );
    assert!(
        err.contains("noise feedthrough") || err.contains("H"),
        "{err}"
    );
}

#[test]
fn lqe_rejects_non_pd_r() {
    let err = eval_err("lqe([0], [1], [1], 1, 0)");
    assert!(err.contains("positive definite"), "{err}");
}

// ─── Linear KF steps ─────────────────────────────────────────────────────────

#[test]
fn kf_predict_update_scalar_converges() {
    let ev = eval(
        r#"
x = 0;
P = 10;
A = 1;
Q = 0.01;
C = 1;
R = 1;
for k = 1:20
  [x, P] = kf_predict(x, P, A, Q);
  [x, P, K] = kf_update(x, P, 5, C, R);
end
"#,
    );
    assert_close(scalar(&ev, "x"), 5.0, 0.2, "KF mean near measurement");
    assert!(scalar(&ev, "P") < 1.0, "variance should shrink");
}

#[test]
fn kf_predict_with_control() {
    let ev = eval(
        r#"
[x, P] = kf_predict([0; 0], eye(2), [1, 1; 0, 1], [0; 1], 2, 0.01 * eye(2));
"#,
    );
    let x = mat_re(&ev, "x");
    assert_close(x[0][0], 0.0, 1e-12, "x1"); // A*[0;0] + B*2 = [0;2] wait
                                              // A*[0;0]=0, B*u = [0;1]*2 = [0;2]
    assert_close(x[1][0], 2.0, 1e-12, "x2");
}

// ─── EKF ─────────────────────────────────────────────────────────────────────

#[test]
fn ekf_predict_update_with_analytic_and_numerical_jacobians() {
    let ev = eval(
        r#"
# Scalar nonlinear: x+ = x + 0.1*sin(x), y = x^3
f = @(x) x + 0.1 * sin(x);
F = @(x) 1 + 0.1 * cos(x);   # not used as handle — pass matrix
h = @(x) x^3;
x = 1.0;
P = 0.5;
Q = 0.01;
R = 0.1;
Fa = 1 + 0.1 * cos(x);
[xp, Pp] = ekf_predict(x, P, f, Fa, Q);
[xu, Pu, K] = ekf_update(xp, Pp, 1.2, h, 3 * xp^2, R);
# Numerical Jacobians
[xp2, Pp2] = ekf_predict(x, P, f, [], Q);
[xu2, Pu2, K2] = ekf_update(xp2, Pp2, 1.2, h, [], R);
dP = abs(Pp - Pp2);
dX = abs(xu - xu2);
"#,
    );
    assert!(scalar(&ev, "dP") < 1e-5, "num Jac P");
    assert!(scalar(&ev, "dX") < 1e-5, "num Jac x");
}

// ─── Madgwick / Mahony ───────────────────────────────────────────────────────

#[test]
fn madgwick_static_tilt_converges() {
    let ev = eval(
        r#"
q = [1; 0; 0; 0];
# True 20° roll about x; Earth gravity +z → body [0, sin θ, cos θ]
th = 20 * pi / 180;
g_body = [0; sin(th); cos(th)];
for k = 1:400
  q = madgwick(q, [0, 0, 0], g_body, 0.2, 0.01);
end
qh = [cos(th/2); sin(th/2); 0; 0];
d = min(norm(q - qh), norm(q + qh));
"#,
    );
    assert!(
        scalar(&ev, "d") < 0.05,
        "Madgwick tilt error too large: {}",
        scalar(&ev, "d")
    );
}

#[test]
fn mahony_static_level_and_integral_state() {
    let ev = eval(
        r#"
q = [1; 0; 0; 0];
eInt = [0; 0; 0];
for k = 1:100
  [q, eInt] = mahony(q, [0, 0, 0], [0, 0, 1], 2.0, 0.01, 0.01, eInt);
end
nq = norm(q);
"#,
    );
    assert_close(scalar(&ev, "nq"), 1.0, 1e-9, "unit quaternion");
    let q = mat_re(&ev, "q");
    assert_close(q[0][0], 1.0, 1e-3, "w≈1");
}

#[test]
fn madgwick_constant_yaw_rate_tracks() {
    let ev = eval(
        r#"
q = [1; 0; 0; 0];
dt = 0.01;
omega = 0.5;   # rad/s about z
# Integrate true quaternion in parallel
qt = [1; 0; 0; 0];
err = 0;
for k = 1:200
  # Level accel in body while yawing: gravity stays +z in body for pure yaw
  q = madgwick(q, [0, 0, omega], [0, 0, 1], 0.05, dt);
  # True: q <- q ⊗ [cos(ωdt/2), 0, 0, sin(ωdt/2)]
  dq = [cos(omega*dt/2); 0; 0; sin(omega*dt/2)];
  # Hamilton product
  qt = [qt(1)*dq(1) - qt(2)*dq(2) - qt(3)*dq(3) - qt(4)*dq(4);
        qt(1)*dq(2) + qt(2)*dq(1) + qt(3)*dq(4) - qt(4)*dq(3);
        qt(1)*dq(3) - qt(2)*dq(4) + qt(3)*dq(1) + qt(4)*dq(2);
        qt(1)*dq(4) + qt(2)*dq(3) - qt(3)*dq(2) + qt(4)*dq(1)];
  qt = qt / norm(qt);
end
d = min(norm(q - qt), norm(q + qt));
"#,
    );
    assert!(
        scalar(&ev, "d") < 0.15,
        "Madgwick yaw tracking error {}",
        scalar(&ev, "d")
    );
}

#[test]
fn madgwick_rejects_bad_dt() {
    let err = eval_err("madgwick([1;0;0;0], [0,0,0], [0,0,1], 0.1, 0)");
    assert!(err.contains("dt"), "{err}");
}
