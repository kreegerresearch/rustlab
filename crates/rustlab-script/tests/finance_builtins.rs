//! cumprod / npv / irr builtins — Excel NPV, MATLAB irr selection, cumprod reverse.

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
        other => panic!("expected scalar {name}, got {other:?}"),
    }
}

fn vector_re(ev: &Evaluator, name: &str) -> Vec<f64> {
    match ev.get(name) {
        Some(Value::Vector(v)) => v.iter().map(|z| z.re).collect(),
        Some(Value::Matrix(m)) => m.iter().map(|z| z.re).collect(),
        other => panic!("expected vector/matrix {name}, got {other:?}"),
    }
}

#[test]
fn cumprod_vector_and_prod_identity() {
    let ev = eval("c = cumprod([1, 2, 3, 4]); p = prod([1, 2, 3, 4]); last = c(end)");
    let c = vector_re(&ev, "c");
    assert_eq!(c, vec![1.0, 2.0, 6.0, 24.0]);
    assert!((scalar(&ev, "last") - scalar(&ev, "p")).abs() < 1e-15);
}

#[test]
fn cumprod_matrix_default_per_column() {
    let ev = eval("R = cumprod([1, 2, 3; 4, 5, 6])");
    match ev.get("R") {
        Some(Value::Matrix(m)) => {
            assert_eq!((m.nrows(), m.ncols()), (2, 3));
            assert_eq!(m[[0, 0]].re, 1.0);
            assert_eq!(m[[1, 0]].re, 4.0);
            assert_eq!(m[[0, 1]].re, 2.0);
            assert_eq!(m[[1, 1]].re, 10.0);
            assert_eq!(m[[0, 2]].re, 3.0);
            assert_eq!(m[[1, 2]].re, 18.0);
        }
        other => panic!("expected Matrix, got {other:?}"),
    }
}

#[test]
fn cumprod_dim_2_and_reverse() {
    let ev = eval(
        "A = [9, 10, 3; 10, 7, 6; 2, 1, 10];\n\
         R = cumprod(A, \"reverse\");\n\
         S = cumprod([1, 2, 3, 4], \"reverse\");\n\
         T = cumprod([1, 2, 3; 4, 5, 6], 2);",
    );
    match ev.get("R") {
        Some(Value::Matrix(m)) => {
            assert!((m[[0, 0]].re - 180.0).abs() < 1e-12);
            assert!((m[[1, 0]].re - 20.0).abs() < 1e-12);
            assert!((m[[2, 0]].re - 2.0).abs() < 1e-12);
            assert!((m[[0, 1]].re - 70.0).abs() < 1e-12);
            assert!((m[[0, 2]].re - 180.0).abs() < 1e-12);
        }
        other => panic!("expected Matrix, got {other:?}"),
    }
    assert_eq!(vector_re(&ev, "S"), vec![24.0, 24.0, 12.0, 4.0]);
    match ev.get("T") {
        Some(Value::Matrix(m)) => {
            assert_eq!(m[[0, 0]].re, 1.0);
            assert_eq!(m[[0, 1]].re, 2.0);
            assert_eq!(m[[0, 2]].re, 6.0);
            assert_eq!(m[[1, 0]].re, 4.0);
            assert_eq!(m[[1, 1]].re, 20.0);
            assert_eq!(m[[1, 2]].re, 120.0);
        }
        other => panic!("expected Matrix, got {other:?}"),
    }
}

#[test]
fn cumprod_column_preserves_shape_and_empty() {
    let ev = eval("R = cumprod([1; 2; 3]); E = cumprod(zeros(0, 3)); C = cumprod(2+3j)");
    match ev.get("R") {
        Some(Value::Matrix(m)) => {
            assert_eq!((m.nrows(), m.ncols()), (3, 1));
            assert_eq!(m[[0, 0]].re, 1.0);
            assert_eq!(m[[1, 0]].re, 2.0);
            assert_eq!(m[[2, 0]].re, 6.0);
        }
        other => panic!("expected Matrix, got {other:?}"),
    }
    match ev.get("E") {
        Some(Value::Matrix(m)) => assert_eq!((m.nrows(), m.ncols()), (0, 3)),
        other => panic!("expected empty Matrix, got {other:?}"),
    }
    match ev.get("C") {
        Some(Value::Complex(c)) => {
            assert!((c.re - 2.0).abs() < 1e-15);
            assert!((c.im - 3.0).abs() < 1e-15);
        }
        other => panic!("expected Complex, got {other:?}"),
    }
}

#[test]
fn npv_excel_known_and_terminal() {
    let ev = eval(
        "v = npv(0.1, [-100, 39, 59, 55, 20]);\n\
         z = npv(0, [10, -3, 7]);\n\
         s = npv(0.1, 50);\n\
         t = npv(0.08, [10, 20, 30], 100);\n\
         vs = npv([0.05, 0.1, 0.15], [-100, 39, 59, 55, 20]);",
    );
    assert!((scalar(&ev, "v") - 35.634053809041816).abs() < 1e-12);
    assert!((scalar(&ev, "z") - 14.0).abs() < 1e-15);
    assert!((scalar(&ev, "s") - 50.0 / 1.1).abs() < 1e-15);
    assert!((scalar(&ev, "t") - 129.60422699791695).abs() < 1e-12);
    let vs = vector_re(&ev, "vs");
    assert!((vs[0] - 52.02163217804846).abs() < 1e-12);
    assert!((vs[1] - 35.634053809041816).abs() < 1e-12);
    assert!((vs[2] - 22.71650221251418).abs() < 1e-12);
}

#[test]
fn npv_errors() {
    let e1 = eval_err("npv(-1, [1, 2])");
    assert!(e1.contains("rate") || e1.contains("-1"), "{e1}");
    let e2 = eval_err("npv(0.1, [])");
    assert!(e2.contains("empty") || e2.contains("non-empty"), "{e2}");
}

#[test]
fn irr_matlab_examples_and_npv_t0_identity() {
    let ev = eval(
        "r = irr([-100000, 10000, 20000, 30000, 40000, 50000]);\n\
         [rm, all] = irr([-1000, 6000, -10900, 5800]);\n\
         cf = [-100000, 10000, 20000, 30000, 40000, 50000];\n\
         t = 0:(length(cf)-1);\n\
         residual = sum(cf ./ (1+r).^t);",
    );
    assert!((scalar(&ev, "r") - 0.120057619541963).abs() < 1e-9);
    assert!((scalar(&ev, "rm") - 1.0).abs() < 1e-9);
    let all = vector_re(&ev, "all");
    assert_eq!(all.len(), 3);
    assert!((all[0] + 0.048808848170152).abs() < 1e-9);
    assert!((all[1] - 1.0).abs() < 1e-9);
    assert!((all[2] - 2.048808848170147).abs() < 1e-9);
    assert!(scalar(&ev, "residual").abs() < 1e-8);
}

#[test]
fn irr_edge_cases() {
    let ev = eval("r = irr([-100, 90])");
    assert!((scalar(&ev, "r") + 0.1).abs() < 1e-12);
    let e = eval_err("irr([1, 2, 3])");
    assert!(e.contains("sign"), "{e}");
    let e2 = eval_err("irr([-5])");
    assert!(!e2.is_empty());
}
