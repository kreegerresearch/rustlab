//! MATLAB-compatible rotations / SE(3) / FK / IK script builtins.

use rustlab_script::{Evaluator, Value};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

fn eval(src: &str) -> Evaluator {
    let src = format!("{src}\n");
    let tokens = rustlab_script::lexer::tokenize(&src).unwrap();
    let stmts = rustlab_script::parser::parse(tokens).unwrap();
    let mut ev = Evaluator::new();
    ev.run(&stmts)
        .unwrap_or_else(|e| panic!("{e}\n--- source ---\n{src}"));
    ev
}

fn scalar(ev: &Evaluator, name: &str) -> f64 {
    match ev.get(name) {
        Some(Value::Scalar(n)) => *n,
        Some(Value::Bool(b)) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        other => panic!("expected scalar {name}, got {other:?}"),
    }
}

fn matrix_re(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
    match ev.get(name) {
        Some(Value::Matrix(m)) => (0..m.nrows())
            .map(|i| (0..m.ncols()).map(|j| m[[i, j]].re).collect())
            .collect(),
        other => panic!("expected matrix {name}, got {other:?}"),
    }
}

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} ≉ {b}");
}

#[test]
fn wrap_edge_cases_script() {
    let ev = eval(
        "a = wrapToPi(pi); b = wrapToPi(-pi); c = wrapTo2Pi(2*pi);\n\
         d = wrapTo180(180); e = wrapTo360(360);",
    );
    close(scalar(&ev, "a"), PI, 1e-14);
    close(scalar(&ev, "b"), -PI, 1e-14);
    close(scalar(&ev, "c"), 2.0 * PI, 1e-14);
    close(scalar(&ev, "d"), 180.0, 1e-14);
    close(scalar(&ev, "e"), 360.0, 1e-14);
}

#[test]
fn rotx_and_quat_matlab_examples() {
    let ev = eval(
        "R = rotx(30);\n\
         q = quatmultiply([1 0 1 0], [1 0.5 0.5 0.75]);\n\
         n = quatrotate([1 0 1 0], [1 1 1]);\n\
         Q = eul2quat([0 pi/2 0]);\n\
         Rm = eul2rotm([0 pi/2 0]);\n\
         Q2 = rotm2quat(Rm);\n\
         E = rotm2eul(Rm);",
    );
    let r = matrix_re(&ev, "R");
    close(r[1][1], 3f64.sqrt() / 2.0, 1e-12);
    close(r[1][2], -0.5, 1e-12);
    let q = matrix_re(&ev, "q");
    close(q[0][0], 0.5, 1e-12);
    close(q[0][1], 1.25, 1e-12);
    let n = matrix_re(&ev, "n");
    close(n[0][0], -1.0, 1e-12);
    close(n[0][1], 1.0, 1e-12);
    let qq = matrix_re(&ev, "Q");
    close(qq[0][0], FRAC_1_SQRT_2, 1e-12);
    close(qq[0][2], FRAC_1_SQRT_2, 1e-12);
    let e = matrix_re(&ev, "E");
    close(e[0][1], PI / 2.0, 1e-12);
    let q2 = matrix_re(&ev, "Q2");
    close(q2[0][0].abs(), FRAC_1_SQRT_2, 1e-12);
}

#[test]
fn rotm_identity_and_tform_inv() {
    let ev = eval(
        "R = rotz(45); I = R * R';\n\
         T = rotm2tform(rotx(30)); T(1,4) = 1; T(2,4) = 2; T(3,4) = 3;\n\
         Ti = tforminv(T); Id = tformmul(T, Ti);\n\
         p = tform2trvec(T);",
    );
    let i = matrix_re(&ev, "I");
    for k in 0..3 {
        close(i[k][k], 1.0, 1e-12);
    }
    let id = matrix_re(&ev, "Id");
    for r in 0..4 {
        for c in 0..4 {
            close(id[r][c], if r == c { 1.0 } else { 0.0 }, 1e-10);
        }
    }
    let p = matrix_re(&ev, "p");
    close(p[0][0], 1.0, 1e-14);
    close(p[0][1], 2.0, 1e-14);
}

#[test]
fn slerp_and_quat_roundtrip() {
    let ev = eval(
        "a = eul2quat([pi/4, 0, 0]);\n\
         c = eul2quat([-pi/4, 0, 0]);\n\
         b = slerp(a, c, 0.5);\n\
         e = quat2eul(b);\n\
         R = quat2rotm(quaternion(a));\n\
         q2 = rotm2quat(R);",
    );
    let e = matrix_re(&ev, "e");
    close(e[0][0], 0.0, 1e-10);
    close(e[0][1], 0.0, 1e-10);
    close(e[0][2], 0.0, 1e-10);
}

#[test]
fn fkine_dh_two_link() {
    let ev = eval(
        "dh = [1, 0, 0, 0; 1, 0, 0, 0];\n\
         T = fkine_dh(dh, [0; 0]);\n\
         p = tform2trvec(T);\n\
         [T2, Ti] = fkine_dh(dh, [pi/2; 0]);\n\
         p2 = tform2trvec(T2);",
    );
    let p = matrix_re(&ev, "p");
    close(p[0][0], 2.0, 1e-12);
    close(p[0][1], 0.0, 1e-12);
    let p2 = matrix_re(&ev, "p2");
    close(p2[0][0], 0.0, 1e-12);
    close(p2[0][1], 2.0, 1e-12);
    match ev.get("Ti") {
        Some(Value::Tensor3(t)) => {
            assert_eq!(t.shape(), &[4, 4, 2]);
        }
        other => panic!("expected Tensor3 intermediates, got {other:?}"),
    }
}

#[test]
fn numjac_and_ikine_dls() {
    let ev = eval(
        "f = @(x) [2*x(1) + 3*x(2); 4*x(1)];\n\
         J = numjac(f, [1; -2]);\n\
         dh = [1, 0, 0, 0; 1, 0, 0, 0];\n\
         fk = @(q) fkine_dh(dh, q);\n\
         [q, ok, it] = ikine_dls(fk, [1; 1; 0], [0.2; 0.2], 0.05, 1e-8, 80);\n\
         T = fkine_dh(dh, q); p = tform2trvec(T);",
    );
    let j = matrix_re(&ev, "J");
    close(j[0][0], 2.0, 1e-6);
    close(j[0][1], 3.0, 1e-6);
    close(j[1][0], 4.0, 1e-6);
    assert!(scalar(&ev, "ok") > 0.5, "ikine should converge");
    let p = matrix_re(&ev, "p");
    close(p[0][0], 1.0, 1e-5);
    close(p[0][1], 1.0, 1e-5);
}
