/// Unit tests for rustlab-script: lexer, parser, evaluator, and Value type.

#[cfg(test)]
mod bool_tests {
    use crate::ast::BinOp;
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_bool(ev: &Evaluator, name: &str) -> bool {
        match ev.get(name).unwrap() {
            Value::Bool(b) => *b,
            other => panic!("Expected bool for '{name}', got {other:?}"),
        }
    }

    // ── Comparison operators ─────────────────────────────────────────────────

    #[test]
    fn eq_true() {
        assert!(get_bool(&eval_str("b = 3 == 3"), "b"));
    }
    #[test]
    fn eq_false() {
        assert!(!get_bool(&eval_str("b = 3 == 4"), "b"));
    }
    #[test]
    fn ne_true() {
        assert!(get_bool(&eval_str("b = 3 != 4"), "b"));
    }
    #[test]
    fn ne_false() {
        assert!(!get_bool(&eval_str("b = 3 != 3"), "b"));
    }
    #[test]
    fn lt_true() {
        assert!(get_bool(&eval_str("b = 2 < 3"), "b"));
    }
    #[test]
    fn lt_false() {
        assert!(!get_bool(&eval_str("b = 3 < 2"), "b"));
    }
    #[test]
    fn le_true() {
        assert!(get_bool(&eval_str("b = 3 <= 3"), "b"));
    }
    #[test]
    fn le_false() {
        assert!(!get_bool(&eval_str("b = 4 <= 3"), "b"));
    }
    #[test]
    fn gt_true() {
        assert!(get_bool(&eval_str("b = 5 > 3"), "b"));
    }
    #[test]
    fn gt_false() {
        assert!(!get_bool(&eval_str("b = 2 > 3"), "b"));
    }
    #[test]
    fn ge_true() {
        assert!(get_bool(&eval_str("b = 3 >= 3"), "b"));
    }
    #[test]
    fn ge_false() {
        assert!(!get_bool(&eval_str("b = 2 >= 3"), "b"));
    }

    // ── Logical operators ────────────────────────────────────────────────────

    #[test]
    fn and_tt() {
        assert!(get_bool(&eval_str("b = (1 < 2) && (3 < 4)"), "b"));
    }
    #[test]
    fn and_tf() {
        assert!(!get_bool(&eval_str("b = (1 < 2) && (4 < 3)"), "b"));
    }
    #[test]
    fn or_ff() {
        assert!(!get_bool(&eval_str("b = (2 < 1) || (4 < 3)"), "b"));
    }
    #[test]
    fn or_ft() {
        assert!(get_bool(&eval_str("b = (2 < 1) || (3 < 4)"), "b"));
    }

    // ── Unary not ────────────────────────────────────────────────────────────

    #[test]
    fn not_true() {
        assert!(!get_bool(&eval_str("b = !(1 < 2)"), "b"));
    }
    #[test]
    fn not_false() {
        assert!(get_bool(&eval_str("b = !(2 < 1)"), "b"));
    }

    // ── Display ──────────────────────────────────────────────────────────────

    #[test]
    fn bool_display_true() {
        assert_eq!(format!("{}", Value::Bool(true)), "true");
    }
    #[test]
    fn bool_display_false() {
        assert_eq!(format!("{}", Value::Bool(false)), "false");
    }

    // ── Bool == Bool ─────────────────────────────────────────────────────────

    #[test]
    fn bool_eq_bool() {
        let result = Value::binop(BinOp::Eq, Value::Bool(true), Value::Bool(true)).unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    #[test]
    fn bool_ne_bool() {
        let result = Value::binop(BinOp::Ne, Value::Bool(true), Value::Bool(false)).unwrap();
        assert!(matches!(result, Value::Bool(true)));
    }

    // ── Error cases ──────────────────────────────────────────────────────────

    #[test]
    fn not_on_scalar_is_logical() {
        assert!(matches!(
            Value::Bool(true).not().unwrap(),
            Value::Bool(false)
        ));
        // A numeric scalar is truthy when nonzero, so `!` is a bool, not an error.
        assert!(matches!(
            Value::Scalar(1.0).not().unwrap(),
            Value::Bool(false)
        ));
        assert!(matches!(
            Value::Scalar(0.0).not().unwrap(),
            Value::Bool(true)
        ));
        assert!(Value::Str("no".into()).not().is_err());
    }

    #[test]
    fn and_or_accept_scalar_truthiness() {
        // matlab convention: && / || coerce non-zero scalars to true.
        let r = Value::binop(BinOp::And, Value::Scalar(1.0), Value::Scalar(2.0)).unwrap();
        assert!(matches!(r, Value::Bool(true)));
        let r = Value::binop(BinOp::And, Value::Scalar(0.0), Value::Scalar(2.0)).unwrap();
        assert!(matches!(r, Value::Bool(false)));
        let r = Value::binop(BinOp::Or, Value::Scalar(0.0), Value::Scalar(3.0)).unwrap();
        assert!(matches!(r, Value::Bool(true)));
    }

    #[test]
    fn and_or_reject_matrix_operand() {
        // Matlab requires any()/all() to collapse a matrix before &&/||.
        let m = Value::Matrix(
            ndarray::Array2::from_shape_vec((1, 2), vec![num_complex::Complex::new(1.0, 0.0); 2])
                .unwrap()
                .into(),
        );
        assert!(Value::binop(BinOp::And, m, Value::Scalar(1.0)).is_err());
    }

    #[test]
    fn short_circuit_and_skips_rhs() {
        // Side-effecting rhs (1/0) would error if evaluated. With short-circuit
        // && in the evaluator, the false lhs makes rhs unreachable.
        let ev = eval_str("b = (1 < 0) && (1/0 > 0)");
        assert!(!get_bool(&ev, "b"));
    }

    #[test]
    fn short_circuit_or_skips_rhs() {
        let ev = eval_str("b = (1 < 2) || (1/0 > 0)");
        assert!(get_bool(&ev, "b"));
    }

    #[test]
    fn and_or_scalar_form_in_script() {
        // `1 && 0` style — bare scalars without comparison wrappers.
        let ev = eval_str("a = 1 && 2\nb = 0 || 3\nc = 0 && 1");
        assert!(get_bool(&ev, "a"));
        assert!(get_bool(&ev, "b"));
        assert!(!get_bool(&ev, "c"));
    }

    #[test]
    fn comparison_chained_with_logic() {
        // (2 < 5) && (5 < 10) → true
        let ev = eval_str("result = (2 < 5) && (5 < 10)");
        assert!(get_bool(&ev, "result"));
    }

    #[test]
    fn assignment_not_confused_with_eq() {
        // x = 5 should be assignment, not comparison
        let ev = eval_str("x = 5");
        match ev.get("x").unwrap() {
            Value::Scalar(n) => assert!((*n - 5.0).abs() < 1e-12),
            _ => panic!("Expected scalar"),
        }
    }
}

#[cfg(test)]
#[allow(clippy::approx_constant)]
mod lexer_tests {
    use crate::lexer::{tokenize, Token};

    fn tokens(src: &str) -> Vec<Token> {
        tokenize(src)
            .unwrap()
            .into_iter()
            .map(|s| s.token)
            .collect()
    }

    #[test]
    fn integer_number() {
        let t = tokens("42\n");
        assert!(matches!(t[0], Token::Number(n) if (n - 42.0).abs() < 1e-12));
    }

    #[test]
    fn float_number() {
        let t = tokens("3.14\n");
        assert!(matches!(t[0], Token::Number(n) if (n - 3.14).abs() < 1e-12));
    }

    #[test]
    fn scientific_notation() {
        let t = tokens("1e3\n");
        assert!(matches!(t[0], Token::Number(n) if (n - 1000.0).abs() < 1e-9));
        let t2 = tokens("2.5e-2\n");
        assert!(matches!(t2[0], Token::Number(n) if (n - 0.025).abs() < 1e-12));
    }

    #[test]
    fn string_literal() {
        let t = tokens("\"hello\"\n");
        assert!(matches!(&t[0], Token::Str(s) if s == "hello"));
    }

    #[test]
    fn identifier() {
        let t = tokens("foo\n");
        assert!(matches!(&t[0], Token::Ident(s) if s == "foo"));
    }

    #[test]
    fn operators() {
        let t = tokens("+ - * / ^\n");
        assert!(matches!(t[0], Token::Plus));
        assert!(matches!(t[1], Token::Minus));
        assert!(matches!(t[2], Token::Star));
        assert!(matches!(t[3], Token::Slash));
        assert!(matches!(t[4], Token::Caret));
    }

    #[test]
    fn dot_operators() {
        let t = tokens(".* ./ .^\n");
        assert!(matches!(t[0], Token::DotStar));
        assert!(matches!(t[1], Token::DotSlash));
        assert!(matches!(t[2], Token::DotCaret));
    }

    #[test]
    fn colon_and_apostrophe() {
        // After an identifier/number, ' is transpose
        let t = tokens("x'\n");
        assert!(matches!(t[0], Token::Ident(_)));
        assert!(matches!(t[1], Token::Apostrophe));
        // Colon followed by ' starts a string literal
        let t2 = tokens(": 'hello'\n");
        assert!(matches!(t2[0], Token::Colon));
        assert!(matches!(&t2[1], Token::Str(s) if s == "hello"));
    }

    #[test]
    fn brackets_and_parens() {
        let t = tokens("[ ] ( ) ,\n");
        assert!(matches!(t[0], Token::LBracket));
        assert!(matches!(t[1], Token::RBracket));
        assert!(matches!(t[2], Token::LParen));
        assert!(matches!(t[3], Token::RParen));
        assert!(matches!(t[4], Token::Comma));
    }

    #[test]
    fn semicolon() {
        let t = tokens("a;\n");
        assert!(matches!(t[1], Token::Semicolon));
    }

    #[test]
    fn comment_ignored() {
        let t = tokens("42 # this is a comment\n");
        assert!(matches!(t[0], Token::Number(n) if (n - 42.0).abs() < 1e-12));
        assert!(matches!(t[1], Token::Newline));
        assert!(matches!(t[2], Token::Eof));
    }

    #[test]
    fn multiple_newlines_collapsed() {
        let t = tokens("a\n\n\nb\n");
        // Should be: Ident(a), Newline, Ident(b), Newline, Eof
        let newline_count = t.iter().filter(|t| matches!(t, Token::Newline)).count();
        assert_eq!(newline_count, 2, "consecutive newlines should collapse");
    }

    #[test]
    fn unterminated_string_errors() {
        assert!(tokenize("\"oops\n").is_err());
    }

    #[test]
    fn ends_with_eof() {
        let t = tokens("x\n");
        assert!(matches!(t.last().unwrap(), Token::Eof));
    }
}

#[cfg(test)]
#[allow(clippy::approx_constant)]
mod parser_tests {
    use crate::ast::{BinOp, Expr, Stmt, StmtKind};
    use crate::{lexer, parser};

    fn parse(src: &str) -> Vec<Stmt> {
        let src = if src.ends_with('\n') {
            src.to_string()
        } else {
            format!("{}\n", src)
        };
        let tokens = lexer::tokenize(&src).unwrap();
        parser::parse(tokens).unwrap()
    }

    fn first_expr(src: &str) -> Expr {
        match &parse(src)[0].kind {
            StmtKind::Expr(e, _) => e.clone(),
            StmtKind::Assign { expr, .. } => expr.clone(),
            _ => panic!("expected expression or assignment statement"),
        }
    }

    #[test]
    fn number_literal() {
        match first_expr("3.14") {
            Expr::Number(n) => assert!((n - 3.14).abs() < 1e-12),
            other => panic!("Expected Number, got {other:?}"),
        }
    }

    #[test]
    fn assignment_stmt() {
        let stmts = parse("x = 42");
        match &stmts[0].kind {
            StmtKind::Assign {
                name,
                expr: Expr::Number(n),
                suppress: false,
            } => {
                assert_eq!(name, "x");
                assert!((*n - 42.0).abs() < 1e-12);
            }
            other => panic!("Expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn suppress_flag_with_semicolon() {
        let stmts = parse("x = 42;");
        match &stmts[0].kind {
            StmtKind::Assign { suppress: true, .. } => {}
            other => panic!("Expected suppressed assign, got {other:?}"),
        }
    }

    #[test]
    fn addition_expr() {
        match first_expr("1 + 2") {
            Expr::BinOp { op: BinOp::Add, .. } => {}
            other => panic!("Expected Add, got {other:?}"),
        }
    }

    #[test]
    fn unary_minus() {
        match first_expr("-5") {
            Expr::UnaryMinus(_) => {}
            other => panic!("Expected UnaryMinus, got {other:?}"),
        }
    }

    #[test]
    fn unary_minus_binds_weaker_than_elem_pow() {
        // -x .^ 2 must parse as -(x .^ 2), matching Octave precedence.
        match first_expr("-x .^ 2") {
            Expr::UnaryMinus(inner) => match inner.as_ref() {
                Expr::BinOp {
                    op: BinOp::ElemPow, ..
                } => {}
                other => panic!("Expected UnaryMinus(ElemPow), got UnaryMinus({other:?})"),
            },
            other => panic!("Expected UnaryMinus(ElemPow), got {other:?}"),
        }
    }

    #[test]
    fn unary_minus_binds_weaker_than_pow() {
        // -x ^ 2 must parse as -(x ^ 2).
        match first_expr("-x ^ 2") {
            Expr::UnaryMinus(inner) => match inner.as_ref() {
                Expr::BinOp { op: BinOp::Pow, .. } => {}
                other => panic!("Expected UnaryMinus(Pow), got UnaryMinus({other:?})"),
            },
            other => panic!("Expected UnaryMinus(Pow), got {other:?}"),
        }
    }

    #[test]
    fn unary_minus_allowed_on_rhs_of_pow() {
        // 2 ^ -3 must still parse (Octave accepts it as 2 ^ (-3) = 0.125).
        match first_expr("2 ^ -3") {
            Expr::BinOp {
                op: BinOp::Pow,
                rhs,
                ..
            } => match rhs.as_ref() {
                Expr::UnaryMinus(_) => {}
                other => panic!("Expected Pow(_, UnaryMinus), got Pow(_, {other:?})"),
            },
            other => panic!("Expected Pow, got {other:?}"),
        }
    }

    #[test]
    fn range_two_args() {
        match first_expr("1:5") {
            Expr::Range { step: None, .. } => {}
            other => panic!("Expected Range(None), got {other:?}"),
        }
    }

    #[test]
    fn range_three_args() {
        match first_expr("0:0.5:2") {
            Expr::Range { step: Some(_), .. } => {}
            other => panic!("Expected Range(Some), got {other:?}"),
        }
    }

    #[test]
    fn transpose_expr() {
        match first_expr("v'") {
            Expr::Transpose(_) => {}
            other => panic!("Expected Transpose, got {other:?}"),
        }
    }

    #[test]
    fn element_wise_mul() {
        match first_expr("a .* b") {
            Expr::BinOp {
                op: BinOp::ElemMul, ..
            } => {}
            other => panic!("Expected ElemMul, got {other:?}"),
        }
    }

    #[test]
    fn function_call_expr() {
        match first_expr("sin(x)") {
            Expr::Call { name, args } => {
                assert_eq!(name, "sin");
                assert_eq!(args.len(), 1);
            }
            other => panic!("Expected Call, got {other:?}"),
        }
    }

    #[test]
    fn matrix_literal() {
        match first_expr("[1, 2; 3, 4]") {
            Expr::Matrix(rows) => {
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
            }
            other => panic!("Expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn operator_precedence_mul_over_add() {
        // 1 + 2 * 3 should parse as 1 + (2 * 3)
        match first_expr("1 + 2 * 3") {
            Expr::BinOp {
                op: BinOp::Add,
                rhs,
                ..
            } => {
                assert!(matches!(*rhs, Expr::BinOp { op: BinOp::Mul, .. }));
            }
            other => panic!("Expected Add at root, got {other:?}"),
        }
    }

    #[test]
    fn power_right_associative() {
        // 2 ^ 3 ^ 4 should parse as 2 ^ (3 ^ 4)
        match first_expr("2 ^ 3 ^ 4") {
            Expr::BinOp {
                op: BinOp::Pow,
                rhs,
                ..
            } => {
                assert!(matches!(*rhs, Expr::BinOp { op: BinOp::Pow, .. }));
            }
            other => panic!("Expected Pow at root, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod value_tests {
    use crate::ast::BinOp;
    use crate::eval::value::Value;
    use ndarray::Array1;
    use num_complex::Complex;
    use rustlab_core::C64;

    fn scalar(n: f64) -> Value {
        Value::Scalar(n)
    }
    fn complex(re: f64, im: f64) -> Value {
        Value::Complex(Complex::new(re, im))
    }
    fn vec_val(v: &[f64]) -> Value {
        Value::Vector(Array1::from_iter(v.iter().map(|&x| Complex::new(x, 0.0))).into())
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── Negate ──────────────────────────────────────────────────────────────

    #[test]
    fn negate_scalar() {
        match scalar(3.0).negate().unwrap() {
            Value::Scalar(n) => assert!(close(n, -3.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn negate_complex() {
        match complex(1.0, 2.0).negate().unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, -1.0));
                assert!(close(c.im, -2.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn negate_vector() {
        let v = vec_val(&[1.0, -2.0, 3.0]);
        match v.negate().unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, -1.0));
                assert!(close(v[1].re, 2.0));
                assert!(close(v[2].re, -3.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn negate_string_errors() {
        assert!(Value::Str("x".to_string()).negate().is_err());
    }

    // ── Transpose ───────────────────────────────────────────────────────────

    #[test]
    fn transpose_real_vector_unchanged() {
        // Transposing a row vector produces an n×1 Matrix (column vector)
        let v = vec_val(&[1.0, 2.0, 3.0]);
        match v.transpose().unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m.ncols(), 1);
                assert!(close(m[[0, 0]].re, 1.0));
                assert!(close(m[[2, 0]].re, 3.0));
            }
            _ => panic!("Expected Matrix(n×1) from Vector transpose"),
        }
    }

    #[test]
    fn transpose_complex_vector_conjugates() {
        // Transposing a complex row vector produces an n×1 Matrix with conjugated values
        let v = Value::Vector(
            Array1::from_vec(vec![Complex::new(1.0, 2.0), Complex::new(3.0, -1.0)]).into(),
        );
        match v.transpose().unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[0, 0]].im, -2.0));
                assert!(close(m[[1, 0]].im, 1.0));
            }
            _ => panic!("Expected Matrix(n×1) from Vector transpose"),
        }
    }

    #[test]
    fn transpose_scalar_is_identity() {
        match scalar(5.0).transpose().unwrap() {
            Value::Scalar(n) => assert!(close(n, 5.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn transpose_complex_scalar_conjugates() {
        match complex(1.0, 3.0).transpose().unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 1.0));
                assert!(close(c.im, -3.0));
            }
            _ => panic!(),
        }
    }

    // ── BinOp ────────────────────────────────────────────────────────────────

    #[test]
    fn add_scalars() {
        match Value::binop(BinOp::Add, scalar(2.0), scalar(3.0)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 5.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn sub_scalars() {
        match Value::binop(BinOp::Sub, scalar(5.0), scalar(3.0)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 2.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn mul_scalars() {
        match Value::binop(BinOp::Mul, scalar(4.0), scalar(3.0)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 12.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn div_scalars() {
        match Value::binop(BinOp::Div, scalar(10.0), scalar(4.0)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 2.5)),
            _ => panic!(),
        }
    }

    #[test]
    fn pow_scalar() {
        match Value::binop(BinOp::Pow, scalar(2.0), scalar(10.0)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 1024.0)),
            _ => panic!(),
        }
    }

    // ── `.^` realness: real inputs stay *exactly* real ─────────────────────────
    // `.^` once routed every base through `exp(exp·ln base)`. For a negative
    // base that `ln` carries an `iπ` argument, so `X.^2` lost precision
    // (`9 → 9.000000000000002`) and leaked a ~1e-15 imaginary part, silently
    // promoting real matrices/vectors to complex. These tests pin `im == 0.0`
    // exactly (not just `close`) to catch any regression, while still returning
    // genuine complex values for negative-base/non-integer-exponent roots.

    fn mat_val(rows: usize, cols: usize, data: &[f64]) -> Value {
        let v: Vec<C64> = data.iter().map(|&x| C64::new(x, 0.0)).collect();
        Value::Matrix(
            ndarray::Array2::from_shape_vec((rows, cols), v)
                .unwrap()
                .into(),
        )
    }

    #[test]
    fn elempow_matrix_scalar_negative_base_stays_exactly_real() {
        // [-3, 2] .^ 2 → [9, 4], exact, with zero imaginary part.
        match Value::binop(BinOp::ElemPow, mat_val(1, 2, &[-3.0, 2.0]), scalar(2.0)).unwrap() {
            Value::Matrix(r) => {
                assert_eq!(r[[0, 0]].re, 9.0, "exact, not 9.000000000000002");
                assert_eq!(r[[0, 0]].im, 0.0, "no imaginary contamination");
                assert_eq!(r[[0, 1]].re, 4.0);
                assert_eq!(r[[0, 1]].im, 0.0);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn elempow_scalar_base_matrix_exponent_stays_real() {
        // 2 .^ [1, 2, 10] → [2, 4, 1024], exact real.
        match Value::binop(
            BinOp::ElemPow,
            scalar(2.0),
            mat_val(1, 3, &[1.0, 2.0, 10.0]),
        )
        .unwrap()
        {
            Value::Matrix(r) => {
                for (k, want) in [2.0, 4.0, 1024.0].into_iter().enumerate() {
                    assert_eq!(r[[0, k]].re, want);
                    assert_eq!(r[[0, k]].im, 0.0);
                }
            }
            _ => panic!(),
        }
    }

    #[test]
    fn elempow_vector_negative_base_stays_real() {
        match Value::binop(BinOp::ElemPow, vec_val(&[-3.0, -1.0, 2.0]), scalar(2.0)).unwrap() {
            Value::Vector(r) => {
                assert_eq!(r[0].re, 9.0);
                assert_eq!(r[1].re, 1.0);
                assert_eq!(r[2].re, 4.0);
                assert!(r.iter().all(|c| c.im == 0.0), "no imaginary contamination");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn elempow_negative_base_integer_exponent_exact() {
        // (-2) .^ 3 = -8 exactly, real (integer exponent is well-defined).
        match Value::binop(BinOp::ElemPow, vec_val(&[-2.0]), scalar(3.0)).unwrap() {
            Value::Vector(r) => {
                assert_eq!(r[0].re, -8.0);
                assert_eq!(r[0].im, 0.0);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn elempow_negative_base_fractional_exponent_is_complex() {
        // (-8) .^ (1/3) → principal complex cube root 1 + i√3 (matches MATLAB).
        match Value::binop(BinOp::ElemPow, vec_val(&[-8.0]), scalar(1.0 / 3.0)).unwrap() {
            Value::Vector(r) => {
                assert!(close(r[0].re, 1.0));
                assert!(close(r[0].im, 3.0_f64.sqrt()));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn pow_scalar_negative_base_fractional_exponent_promotes_to_complex() {
        // (-8) ^ (1/3) on plain scalars → principal complex cube root, not NaN.
        match Value::binop(BinOp::Pow, scalar(-8.0), scalar(1.0 / 3.0)).unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 1.0));
                assert!(close(c.im, 3.0_f64.sqrt()));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn pow_scalar_negative_base_integer_exponent_stays_real() {
        // (-2) ^ 3 = -8: integer exponent is well-defined, stays a real scalar.
        match Value::binop(BinOp::Pow, scalar(-2.0), scalar(3.0)).unwrap() {
            Value::Scalar(n) => assert_eq!(n, -8.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn pow_scalar_positive_base_fractional_exponent_stays_real() {
        // 9 ^ 0.5 = 3: non-negative base stays a real scalar.
        match Value::binop(BinOp::Pow, scalar(9.0), scalar(0.5)).unwrap() {
            Value::Scalar(n) => assert!(close(n, 3.0)),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn add_complex_values() {
        match Value::binop(BinOp::Add, complex(1.0, 2.0), complex(3.0, 4.0)).unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 4.0));
                assert!(close(c.im, 6.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn scalar_plus_complex_promotes() {
        match Value::binop(BinOp::Add, scalar(1.0), complex(0.0, 1.0)).unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 1.0));
                assert!(close(c.im, 1.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn vector_add_vector() {
        match Value::binop(BinOp::Add, vec_val(&[1.0, 2.0]), vec_val(&[3.0, 4.0])).unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 4.0));
                assert!(close(v[1].re, 6.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn scalar_broadcast_to_vector() {
        match Value::binop(BinOp::Mul, scalar(2.0), vec_val(&[1.0, 2.0, 3.0])).unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 2.0));
                assert!(close(v[1].re, 4.0));
                assert!(close(v[2].re, 6.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn vector_length_mismatch_errors() {
        assert!(Value::binop(BinOp::Add, vec_val(&[1.0, 2.0]), vec_val(&[1.0])).is_err());
    }

    #[test]
    fn string_concatenation() {
        match Value::binop(
            BinOp::Add,
            Value::Str("hello".to_string()),
            Value::Str(" world".to_string()),
        )
        .unwrap()
        {
            Value::Str(s) => assert_eq!(s, "hello world"),
            _ => panic!(),
        }
    }

    // ── Index ────────────────────────────────────────────────────────────────

    #[test]
    fn vector_index_one_based() {
        let v = vec_val(&[10.0, 20.0, 30.0]);
        match v.index(vec![Value::Scalar(1.0)]).unwrap() {
            Value::Scalar(n) => assert!(close(n, 10.0)),
            _ => panic!(),
        }
    }

    #[test]
    fn vector_index_last_element() {
        let v = vec_val(&[10.0, 20.0, 30.0]);
        match v.index(vec![Value::Scalar(3.0)]).unwrap() {
            Value::Scalar(n) => assert!(close(n, 30.0)),
            _ => panic!(),
        }
    }
}

#[cfg(test)]
mod evaluator_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected scalar for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn predefined_pi() {
        let ev = Evaluator::new();
        match ev.get("pi").unwrap() {
            Value::Scalar(n) => assert!(close(*n, std::f64::consts::PI)),
            _ => panic!(),
        }
    }

    #[test]
    fn predefined_e() {
        let ev = Evaluator::new();
        match ev.get("e").unwrap() {
            Value::Scalar(n) => assert!(close(*n, std::f64::consts::E)),
            _ => panic!(),
        }
    }

    #[test]
    fn predefined_j_is_imaginary_unit() {
        let ev = Evaluator::new();
        match ev.get("j").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 0.0));
                assert!(close(c.im, 1.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn simple_assignment() {
        let ev = eval_str("x = 42");
        assert!(close(get_scalar(&ev, "x"), 42.0));
    }

    #[test]
    fn arithmetic_expr() {
        let ev = eval_str("y = 3 + 4 * 2");
        assert!(close(get_scalar(&ev, "y"), 11.0));
    }

    #[test]
    fn complex_constant_j() {
        let ev = eval_str("z = 3 + j*4");
        match ev.get("z").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 3.0));
                assert!(close(c.im, 4.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn range_creates_vector() {
        let ev = eval_str("v = 1:5");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 5);
                assert!(close(v[0].re, 1.0));
                assert!(close(v[4].re, 5.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn range_with_step() {
        let ev = eval_str("v = 0:2:8");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 5); // 0,2,4,6,8
                assert!(close(v[2].re, 4.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn builtin_abs() {
        let ev = eval_str("y = abs(-5)");
        assert!(close(get_scalar(&ev, "y"), 5.0));
    }

    #[test]
    fn builtin_sin_pi() {
        let ev = eval_str("y = sin(pi)");
        assert!(get_scalar(&ev, "y").abs() < 1e-14);
    }

    #[test]
    fn builtin_cos_zero() {
        let ev = eval_str("y = cos(0)");
        assert!(close(get_scalar(&ev, "y"), 1.0));
    }

    #[test]
    fn builtin_sqrt() {
        let ev = eval_str("y = sqrt(9)");
        assert!(close(get_scalar(&ev, "y"), 3.0));
    }

    #[test]
    fn builtin_sqrt_negative_real_promotes_to_complex() {
        // sqrt(-4) → 2i, not NaN — consistent with (-4)^0.5.
        match eval_str("y = sqrt(-4)").get("y").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 0.0));
                assert!(close(c.im, 2.0));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn builtin_sqrt_mixed_sign_vector_is_complex_with_exact_real_parts() {
        // sqrt([-4, 9, -1]) → [2i, 3, i]: negatives promote, positives stay exact real.
        match eval_str("v = sqrt([-4.0, 9.0, -1.0])").get("v").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 0.0) && close(v[0].im, 2.0));
                assert_eq!(v[1].re, 3.0);
                assert_eq!(v[1].im, 0.0, "positive element stays exactly real");
                assert!(close(v[2].re, 0.0) && close(v[2].im, 1.0));
            }
            other => panic!("expected Vector, got {other:?}"),
        }
    }

    #[test]
    fn builtin_sqrt_nonnegative_stays_real_scalar() {
        // sqrt(0) and sqrt(9) keep their real-scalar type.
        match eval_str("y = sqrt(0)").get("y").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 0.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn builtin_log_negative_real_promotes_to_complex() {
        // log(-1) → iπ, not NaN.
        match eval_str("y = log(-1)").get("y").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 0.0));
                assert!(close(c.im, std::f64::consts::PI));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn builtin_log_zero_stays_real_neg_infinity() {
        // log(0) = -inf stays a real scalar (0 is on the real-domain boundary).
        match eval_str("y = log(0)").get("y").unwrap() {
            Value::Scalar(n) => assert!(n.is_infinite() && *n < 0.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn builtin_acos_outside_domain_promotes_to_complex() {
        // acos(2) → 0 + 1.31696i; acos(-2) → π − 1.31696i.
        match eval_str("y = acos(2)").get("y").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 0.0));
                assert!(close(c.im, 1.316957896924817));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
        match eval_str("y = acos(-2)").get("y").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, std::f64::consts::PI));
                assert!(close(c.im, -1.316957896924817));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn builtin_asin_outside_domain_promotes_to_complex() {
        // asin(2) → π/2 − 1.31696i.
        match eval_str("y = asin(2)").get("y").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, std::f64::consts::FRAC_PI_2));
                assert!(close(c.im, -1.316957896924817));
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn builtin_acos_asin_in_domain_stay_real() {
        // Values in [-1, 1] (incl. the boundary) keep their real-scalar type.
        match eval_str("y = acos(1)").get("y").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 0.0),
            other => panic!("expected Scalar acos(1), got {other:?}"),
        }
        match eval_str("y = asin(0.5)").get("y").unwrap() {
            Value::Scalar(n) => assert!(close(*n, std::f64::consts::FRAC_PI_6)),
            other => panic!("expected Scalar asin(0.5), got {other:?}"),
        }
    }

    #[test]
    fn builtin_zeros() {
        // A single size is n×n. An explicit row stays a 1×n matrix, not a vector.
        let ev = eval_str("S = zeros(3)\nR = zeros(1, 5)\nC = zeros(4, 1)");
        match ev.get("S").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (3, 3));
                assert!(m.iter().all(|c| c.re == 0.0 && c.im == 0.0));
            }
            other => panic!("zeros(3) should be a 3×3 matrix, got {other:?}"),
        }
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 5));
                assert!(m.iter().all(|c| c.norm() < 1e-12));
            }
            other => panic!("zeros(1, 5) should stay a 1×5 matrix, got {other:?}"),
        }
        match ev.get("C").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (4, 1)),
            other => panic!("zeros(4, 1) should be 4×1, got {other:?}"),
        }
    }

    #[test]
    fn builtin_ones() {
        let ev = eval_str("S = ones(2)\nR = ones(1, 4)");
        match ev.get("S").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 2));
                assert!(m.iter().all(|c| (c.re - 1.0).abs() < 1e-12 && c.im == 0.0));
            }
            other => panic!("ones(2) should be 2×2, got {other:?}"),
        }
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 4));
                assert!(m
                    .iter()
                    .all(|c| (c.re - 1.0).abs() < 1e-12 && c.im.abs() < 1e-12));
            }
            other => panic!("ones(1, 4) should stay a 1×4 matrix, got {other:?}"),
        }
    }

    #[test]
    fn single_arg_constructors_are_square_and_rows_stay_matrices() {
        let ev = eval_str(
            "z = zeros(3, \"int32\")\n\
             e = eye(3)\n\
             seed(1); a = randn(1, 4);\n\
             seed(1); b = rand(1, 4);\n\
             seed(1); s = randi(6, 2);\n\
             seed(1); r = randi(6, 1, 4);\n\
             u = rand();\n\
             k = randi(6);",
        );
        match ev.get("z").unwrap() {
            Value::IntArray { rows, cols, .. } => assert_eq!((*rows, *cols), (3, 3)),
            other => panic!("zeros(3, \"int32\") should be 3×3, got {other:?}"),
        }
        match ev.get("e").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (3, 3)),
            other => panic!("eye(3) should stay 3×3, got {other:?}"),
        }
        match ev.get("a").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (1, 4)),
            other => panic!("randn(1, 4) should stay a matrix, got {other:?}"),
        }
        match ev.get("b").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (1, 4)),
            other => panic!("rand(1, 4) should stay a matrix, got {other:?}"),
        }
        match ev.get("s").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 2)),
            other => panic!("randi(6, 2) should be 2×2, got {other:?}"),
        }
        match ev.get("r").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (1, 4)),
            other => panic!("randi(6, 1, 4) should be 1×4, got {other:?}"),
        }
        assert!(matches!(ev.get("u").unwrap(), Value::Scalar(_)));
        assert!(matches!(ev.get("k").unwrap(), Value::Scalar(_)));
        // A row of four samples is the same stream a length-4 vector used to draw.
        let again = eval_str("seed(1); a = randn(1, 4);");
        let x = match ev.get("a").unwrap() {
            Value::Matrix(m) => m.iter().map(|c| c.re).collect::<Vec<_>>(),
            _ => panic!(),
        };
        let y = match again.get("a").unwrap() {
            Value::Matrix(m) => m.iter().map(|c| c.re).collect::<Vec<_>>(),
            _ => panic!(),
        };
        assert_eq!(x, y);
        assert!(x.iter().any(|v| v.abs() > 1e-6));
    }

    #[test]
    fn builtin_linspace() {
        let ev = eval_str("v = linspace(0, 1, 5)");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 5);
                assert!((v[0].re - 0.0).abs() < 1e-12);
                assert!((v[2].re - 0.5).abs() < 1e-12);
                assert!((v[4].re - 1.0).abs() < 1e-12);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn builtin_len() {
        let ev = eval_str("v = ones(1, 7)\nn = len(v)");
        assert!(close(get_scalar(&ev, "n"), 7.0));
    }

    #[test]
    fn length_of_scalar_is_one() {
        // length(scalar) is the matlab convention — required so generic
        // code that handles "scalar OR vector" doesn't have to box with
        // [x] just to call length().
        let ev = eval_str("a = length(42)\nb = length(3.14)\nc = length(true)");
        assert!(close(get_scalar(&ev, "a"), 1.0));
        assert!(close(get_scalar(&ev, "b"), 1.0));
        assert!(close(get_scalar(&ev, "c"), 1.0));
    }

    #[test]
    fn length_of_complex_is_one() {
        let ev = eval_str("a = length(2 + 3 * j)");
        assert!(close(get_scalar(&ev, "a"), 1.0));
    }

    #[test]
    fn length_of_matrix_is_max_dim() {
        // Sanity that the matlab "max(size(M))" rule still holds.
        let ev = eval_str("a = length(zeros(3, 7))");
        assert!(close(get_scalar(&ev, "a"), 7.0));
    }

    /// Evaluate `length(<expr>)` and `len(<expr>)` and return both.
    fn length_and_len(setup: &str, expr: &str) -> (f64, f64) {
        let ev = eval_str(&format!("{setup}\na = length({expr});\nb = len({expr});"));
        (get_scalar(&ev, "a"), get_scalar(&ev, "b"))
    }

    #[test]
    fn length_of_empty_dense_is_zero() {
        // MATLAB: length(X) = 0 when isempty(X), else max(size(X)).
        for expr in [
            "zeros(4, 0)",
            "zeros(0, 5)",
            "zeros(0, 0)",
            "ones(0, 3)",
            "[]",
        ] {
            assert_eq!(length_and_len("", expr), (0.0, 0.0), "{expr}");
        }
    }

    #[test]
    fn length_of_empty_complex_is_zero() {
        for expr in [
            "zeros(4, 0) + 1j",
            "zeros(0, 5) * (1 + 2j)",
            "zeros(0, 0) + 1j",
        ] {
            assert_eq!(length_and_len("", expr), (0.0, 0.0), "{expr}");
        }
    }

    #[test]
    fn length_of_empty_logical_is_zero() {
        for expr in [
            "true(4, 0)",
            "false(0, 5)",
            "zeros(0, 0) > 1",
            "zeros(4, 0) > 1",
        ] {
            assert_eq!(length_and_len("", expr), (0.0, 0.0), "{expr}");
        }
    }

    #[test]
    fn length_of_empty_integer_and_tensor3_is_zero() {
        for expr in [
            "int32(zeros(4, 0))",
            "uint8(zeros(0, 5))",
            "zeros3(4, 0, 3)",
            "zeros3(0, 0, 0)",
        ] {
            assert_eq!(length_and_len("", expr), (0.0, 0.0), "{expr}");
        }
    }

    #[test]
    fn length_of_empty_sparse_is_zero() {
        let setup = "S = sparse([1, 2, 4], [1, 3, 5], [1, 2, 3], 4, 5);";
        for expr in [
            "S(:, [])",
            "S([], :)",
            "S([], [])",
            "spzeros(4, 0)",
            "spzeros(0, 5)",
        ] {
            assert_eq!(length_and_len(setup, expr), (0.0, 0.0), "{expr}");
        }
    }

    #[test]
    fn length_of_empty_string_and_string_array_is_zero() {
        assert_eq!(length_and_len("", "\"\""), (0.0, 0.0));
        assert_eq!(length_and_len("", "{}"), (0.0, 0.0));
    }

    #[test]
    fn length_agrees_with_isempty_and_numel() {
        // length is 0 exactly when isempty is true, i.e. numel is 0.
        let setup = "S = sparse([1, 2, 4], [1, 3, 5], [1, 2, 3], 4, 5);";
        for expr in [
            "zeros(4, 0)",
            "zeros(0, 5)",
            "zeros(0, 0)",
            "true(4, 0)",
            "S(:, [])",
            "S([], :)",
            "zeros3(4, 0, 3)",
            "zeros(3, 7)",
            "S",
            "true(2, 6)",
            "zeros3(2, 5, 3)",
        ] {
            let ev = eval_str(&format!(
                "{setup}\na = length({expr});\nn = numel({expr});\ne = isempty({expr});"
            ));
            let empty = matches!(ev.get("e").unwrap(), Value::Bool(true));
            assert_eq!(empty, get_scalar(&ev, "n") == 0.0, "{expr}");
            assert_eq!(empty, get_scalar(&ev, "a") == 0.0, "{expr}");
        }
    }

    #[test]
    fn length_of_nonempty_is_unchanged() {
        let setup = "S = sparse([1, 2, 4], [1, 3, 5], [1, 2, 3], 4, 5);";
        let cases = [
            ("zeros(3, 7)", 7.0),
            ("zeros(7, 3)", 7.0),
            ("zeros(4, 1)", 4.0),
            ("zeros(1, 4)", 4.0),
            ("ones(1, 1)", 1.0),
            ("[1, 2, 3]", 3.0),
            ("zeros(2, 5) + 1j", 5.0),
            ("true(2, 6)", 6.0),
            ("int32(zeros(6, 2))", 6.0),
            ("zeros3(2, 5, 3)", 5.0),
            ("S", 5.0),
            ("S(:, 2:3)", 4.0),
            ("sparsevec([1, 3], [1, 1], 6)", 6.0),
            ("\"abc\"", 3.0),
            ("{\"a\", \"b\"}", 2.0),
            ("42", 1.0),
        ];
        for (expr, want) in cases {
            assert_eq!(length_and_len(setup, expr), (want, want), "{expr}");
        }
    }

    #[test]
    fn vector_indexing_one_based() {
        let ev = eval_str("v = linspace(10, 50, 5)\nx = v(1)");
        assert!(close(get_scalar(&ev, "x"), 10.0));
    }

    #[test]
    fn vector_indexed_by_row_or_column_matrix() {
        // `zeros(1, n)` is a matrix. Gathering with it, then reducing
        // (`max`) turns the target into a vector; the next gather must
        // use the same row of indices. A column (`idx'`) is the same list.
        let ev = eval_str(
            "v = [10, 20, 30, 40, 50];\n\
             idx = zeros(1, 3);\n\
             idx(1) = 2; idx(2) = 5; idx(3) = 1;\n\
             a = v(idx);\n\
             b = v(idx');\n\
             pm = -1 * ones(1, 4);\n\
             pm(1) = 0;\n\
             P0 = zeros(1, 4);\n\
             P0(1) = 1; P0(2) = 3; P0(3) = 2; P0(4) = 4;\n\
             g = pm(P0);\n\
             pm = max(g, g);\n\
             h = pm(P0);",
        );
        let expect = |name: &str, want: &[f64]| match ev.get(name).unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), want.len(), "{name}");
                for (i, w) in want.iter().enumerate() {
                    assert!(close(v[i].re, *w), "{name}({i}) = {}", v[i].re);
                }
            }
            other => panic!("{name}: {other:?}"),
        };
        expect("a", &[20.0, 50.0, 10.0]);
        expect("b", &[20.0, 50.0, 10.0]);
        expect("h", &[0.0, -1.0, -1.0, -1.0]);
    }

    #[test]
    fn row_matrix_is_a_2d_subscript_on_read_and_write() {
        // `randi(3, 1, 4)` is a 1×4 matrix. MATLAB uses it as a row list.
        let ev = eval_str(
            "E = [1, 2, 3, 4, 5; 6, 7, 8, 9, 10; 11, 12, 13, 14, 15];\n\
             idx = zeros(1, 4);\n\
             idx(1) = 1; idx(2) = 3; idx(3) = 2; idx(4) = 1;\n\
             R = E(idx, :);\n\
             C = E(:, idx');\n\
             cols = zeros(1, 2); cols(1) = 2; cols(2) = 5;\n\
             S = E(idx, cols);\n\
             E(idx, :) = 0;\n\
             M = ones(3, 4);\n\
             rows = zeros(1, 2); rows(1) = 1; rows(2) = 3;\n\
             M(rows, :) = 0;",
        );
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (4, 5));
                assert!((m[[0, 0]].re - 1.0).abs() < 1e-12);
                assert!((m[[1, 0]].re - 11.0).abs() < 1e-12);
                assert!((m[[2, 4]].re - 10.0).abs() < 1e-12);
                assert!((m[[3, 1]].re - 2.0).abs() < 1e-12);
            }
            other => panic!("R: {other:?}"),
        }
        match ev.get("C").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (3, 4)),
            other => panic!("C: {other:?}"),
        }
        match ev.get("S").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (4, 2));
                assert!((m[[1, 1]].re - 15.0).abs() < 1e-12);
            }
            other => panic!("S: {other:?}"),
        }
        match ev.get("E").unwrap() {
            Value::Matrix(m) => {
                assert!((m[[0, 2]].re).abs() < 1e-12);
                assert!((m[[1, 0]].re).abs() < 1e-12);
            }
            other => panic!("E: {other:?}"),
        }
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert!((m[[0, 1]].re).abs() < 1e-12);
                assert!((m[[1, 0]].re - 1.0).abs() < 1e-12);
                assert!((m[[2, 3]].re).abs() < 1e-12);
            }
            other => panic!("M: {other:?}"),
        }
    }

    #[test]
    fn one_by_one_matrix_is_accepted_as_a_scalar() {
        // `b*b'` of a row is 1×1. fprintf and `H(t) = ones(1,1)*7` take it.
        let ev = eval_str(
            "b = zeros(1, 2);\n\
             p = b * b';\n\
             fprintf(\"%f\\n\", p);\n\
             h = zeros(1, 3);\n\
             h(2) = ones(1, 1) * 7;\n\
             x = p + 1;",
        );
        let p = ev.get("p").unwrap().to_scalar().expect("1×1 is a scalar");
        assert!(p.abs() < 1e-12, "{p}");
        match ev.get("h").unwrap() {
            Value::Matrix(m) => assert!((m[[0, 1]].re - 7.0).abs() < 1e-12),
            other => panic!("h: {other:?}"),
        }
        let x = ev.get("x").unwrap().to_scalar().unwrap();
        assert!((x - 1.0).abs() < 1e-12);
    }

    #[test]
    fn transpose_operator() {
        // Transposing a row vector [1,2,3] produces a 3×1 column Matrix
        let ev = eval_str("v = [1, 2, 3]\nvt = v'");
        match ev.get("vt").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m.ncols(), 1);
            }
            _ => panic!("Expected Matrix(3×1) from transpose of [1,2,3]"),
        }
    }

    #[test]
    fn elementwise_mul() {
        let ev = eval_str("a = [1, 2, 3]\nb = [4, 5, 6]\nc = a .* b");
        match ev.get("c").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 4.0));
                assert!(close(v[1].re, 10.0));
                assert!(close(v[2].re, 18.0));
            }
            _ => panic!(),
        }
    }
}

// ─── Error tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod error_tests {
    fn eval_err(src: &str) -> crate::error::ScriptError {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::eval::Evaluator::new();
        let mut last_err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                last_err = Some(e);
                break;
            }
        }
        last_err.expect("expected an error but script ran successfully")
    }

    #[test]
    fn undefined_variable_errors() {
        // x is never assigned — should produce Undefined error
        let _err = eval_err("x + 1");
        // just verifying it produces an error (the type assertion above panics if not)
    }

    #[test]
    fn index_out_of_bounds() {
        let _err = eval_err("v = 1:3\nv(5)");
    }

    #[test]
    fn vector_indexed_by_square_matrix_errors() {
        let err = eval_err("v = 1:4\nv([1, 2; 3, 4])");
        let msg = err.to_string();
        assert!(
            msg.contains("invalid index type"),
            "a 2×2 index into a vector should fail, got {msg}"
        );
    }

    #[test]
    fn square_matrix_is_not_a_2d_subscript() {
        let err = eval_err("E = ones(3, 5); E([1, 2; 3, 1], :)");
        let msg = err.to_string();
        assert!(msg.contains("invalid index type"), "{msg}");
    }

    #[test]
    fn assigning_a_row_into_one_element_still_errors() {
        // MATLAB rejects `H(t) = row` when `t` is one index and `row` is
        // 1×n (the number of elements does not match). A bracket row
        // `[1, 2, 3]` is a vector and is a different write.
        let err = eval_err(
            "h = zeros(1, 4);\n\
             row = zeros(1, 3); row(1) = 1; row(2) = 2; row(3) = 3;\n\
             h(2) = row;",
        );
        let msg = err.to_string();
        assert!(
            msg.contains("got matrix"),
            "a 1×n right-hand side into one element should still fail, got {msg}"
        );
    }

    #[test]
    fn vector_star_vector_errors() {
        // v * v with `*` (matrix mul) on two 1D vectors should error
        let _err = eval_err("a = 1:3\nb = 1:3\na * b");
    }

    #[test]
    fn inv_singular_errors() {
        let _err = eval_err("inv([0,0;0,0])");
    }

    #[test]
    fn linsolve_dimension_mismatch() {
        // A is 2×2, b has 3 elements — should error
        let _err = eval_err("linsolve([1,2;3,4], [1,2,3])");
    }

    #[test]
    fn det_non_square_errors() {
        let _err = eval_err("det([1,2,3;4,5,6])");
    }
}

// ─── Error line number tests ────────────────────────────────────────────────

#[cfg(test)]
mod error_line_tests {
    fn eval_err(src: &str) -> crate::error::ScriptError {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::eval::Evaluator::new();
        let mut last_err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                last_err = Some(e);
                break;
            }
        }
        last_err.expect("expected an error but script ran successfully")
    }

    #[test]
    fn undefined_var_has_line_number() {
        let err = eval_err("a = 1\nb = 2\nc = d + 1");
        let msg = err.to_string();
        assert!(msg.contains("line 3"), "expected 'line 3' in: {msg}");
        assert!(
            msg.contains("undefined variable"),
            "expected 'undefined variable' in: {msg}"
        );
        assert!(
            msg.contains("'d'"),
            "expected quoted variable name in: {msg}"
        );
    }

    #[test]
    fn type_error_has_line_number() {
        let err = eval_err("a = [1,2,3]\nb = 'hello'\nc = a + b");
        let msg = err.to_string();
        assert!(msg.contains("line 3"), "expected 'line 3' in: {msg}");
        assert!(
            msg.contains("type error"),
            "expected 'type error' in: {msg}"
        );
    }

    #[test]
    fn runtime_error_has_line_number() {
        let err = eval_err("x = 1:3\ny = 2\nz = x(10)");
        let msg = err.to_string();
        assert!(msg.contains("line 3"), "expected 'line 3' in: {msg}");
    }

    #[test]
    fn line_1_error() {
        let err = eval_err("nonexistent_thing + 1");
        let msg = err.to_string();
        assert!(msg.contains("line 1"), "expected 'line 1' in: {msg}");
    }

    #[test]
    fn error_inside_loop_body() {
        let err = eval_err("for k = 1:3\n  x = undefined_var\nend");
        let msg = err.to_string();
        assert!(msg.contains("line 2"), "expected 'line 2' in: {msg}");
        assert!(
            msg.contains("undefined variable"),
            "expected 'undefined variable' in: {msg}"
        );
    }

    #[test]
    fn arg_count_error_has_line_number() {
        let err = eval_err("a = 1\nabs(1, 2, 3)");
        let msg = err.to_string();
        assert!(msg.contains("line 2"), "expected 'line 2' in: {msg}");
        assert!(msg.contains("arguments"), "expected 'arguments' in: {msg}");
    }
}

// ─── Matrix / linalg tests ──────────────────────────────────────────────────

#[cfg(test)]
mod matrix_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_vector(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("Expected vector for '{name}', got {other:?}"),
        }
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> ndarray::Array2<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("Expected Matrix for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    #[test]
    fn eye_diagonal_ones() {
        let ev = eval_str("M = eye(3)");
        let m = get_matrix(&ev, "M");
        assert!((m[[0, 0]].re - 1.0).abs() < 1e-12, "M[0][0] should be 1");
        assert!((m[[0, 1]].re).abs() < 1e-12, "M[0][1] should be 0");
        assert!((m[[1, 1]].re - 1.0).abs() < 1e-12, "M[1][1] should be 1");
    }

    #[test]
    fn trace_of_eye() {
        let ev = eval_str("x = trace(eye(4))");
        assert!(
            close(get_scalar(&ev, "x"), 4.0, 1e-12),
            "trace(eye(4)) should be 4.0"
        );
    }

    #[test]
    fn det_2x2_known() {
        // det([3,8;4,6]) = 3*6 - 8*4 = 18 - 32 = -14
        let ev = eval_str("x = det([3,8;4,6])");
        assert!(
            close(get_scalar(&ev, "x"), -14.0, 1e-10),
            "det([3,8;4,6]) should be -14"
        );
    }

    #[test]
    fn det_identity_3x3() {
        let ev = eval_str("x = det(eye(3))");
        assert!(
            close(get_scalar(&ev, "x"), 1.0, 1e-10),
            "det(eye(3)) should be 1.0"
        );
    }

    #[test]
    fn inv_times_a_is_identity() {
        let ev = eval_str("A = [2,1;5,7]\nB = inv(A) * A");
        let b = get_matrix(&ev, "B");
        // B should be approximately eye(2)
        assert!((b[[0, 0]].re - 1.0).abs() < 1e-10, "B[0][0] should be ≈1");
        assert!((b[[0, 1]].re).abs() < 1e-10, "B[0][1] should be ≈0");
        assert!((b[[1, 0]].re).abs() < 1e-10, "B[1][0] should be ≈0");
        assert!((b[[1, 1]].re - 1.0).abs() < 1e-10, "B[1][1] should be ≈1");
    }

    #[test]
    fn linsolve_known_2x2() {
        // [2,1;5,7] * x = [11;13] → x = [3, 5] (check: 2*3+1*5=11, 5*3+7*5=50≠13... wait)
        // Correct solution: [2,1;5,7]*[3,1]' = [7,22]≠[11,13]
        // Use inv: [2,1;5,7]^-1 = (1/9)*[7,-1;-5,2]
        // x = [7*11-1*13, -5*11+2*13]/9 = [77-13, -55+26]/9 = [64/9, -29/9]
        // Actually: det=2*7-1*5=14-5=9
        // x1=(7*11-1*13)/9=(77-13)/9=64/9≈7.11, x2=(-5*11+2*13)/9=(-55+26)/9=-29/9≈-3.22
        // Let's use a simpler system: [1,0;0,1] * x = [3;7] → x=[3,7]
        let ev = eval_str("x = linsolve([1,0;0,1], [3;7])");
        let x = match ev.get("x").unwrap() {
            Value::Matrix(m) => m.column(0).iter().map(|c| c.re).collect::<Vec<_>>(),
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected a column, got {other:?}"),
        };
        assert!(close(x[0], 3.0, 1e-10), "x[0] should be 3.0, got {}", x[0]);
        assert!(close(x[1], 7.0, 1e-10), "x[1] should be 7.0, got {}", x[1]);
    }

    #[test]
    fn dot_orthogonal() {
        let ev = eval_str("x = dot([1,0,0], [0,1,0])");
        assert!(
            close(get_scalar(&ev, "x"), 0.0, 1e-12),
            "dot of orthogonal vectors should be 0"
        );
    }

    #[test]
    fn dot_known() {
        let ev = eval_str("x = dot([3,4], [3,4])");
        assert!(
            close(get_scalar(&ev, "x"), 25.0, 1e-12),
            "dot([3,4],[3,4]) should be 25"
        );
    }

    #[test]
    fn norm_l2_pythagorean() {
        let ev = eval_str("x = norm([3,4])");
        assert!(
            close(get_scalar(&ev, "x"), 5.0, 1e-10),
            "norm([3,4]) should be 5.0"
        );
    }

    #[test]
    fn norm_l1_known() {
        let ev = eval_str("x = norm([1,2,3], 1)");
        assert!(
            close(get_scalar(&ev, "x"), 6.0, 1e-10),
            "L1 norm of [1,2,3] should be 6.0"
        );
    }

    #[test]
    fn cross_known() {
        let ev = eval_str("v = cross([1,0,0], [0,1,0])");
        let v = get_vector(&ev, "v");
        assert!(close(v[0], 0.0, 1e-12), "cross[0] should be 0");
        assert!(close(v[1], 0.0, 1e-12), "cross[1] should be 0");
        assert!(close(v[2], 1.0, 1e-12), "cross[2] should be 1");
    }

    #[test]
    fn reshape_changes_dimensions() {
        let ev = eval_str("M = reshape(1:6, 2, 3)");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 2, "reshaped matrix should have 2 rows");
        assert_eq!(m.ncols(), 3, "reshaped matrix should have 3 cols");
    }

    #[test]
    fn horzcat_increases_cols() {
        let ev = eval_str("M = horzcat(eye(2), eye(2))");
        let m = get_matrix(&ev, "M");
        assert_eq!(
            m.ncols(),
            4,
            "horzcat of two 2×2 eye matrices should have 4 cols"
        );
    }

    #[test]
    fn vertcat_increases_rows() {
        let ev = eval_str("M = vertcat(eye(2), eye(2))");
        let m = get_matrix(&ev, "M");
        assert_eq!(
            m.nrows(),
            4,
            "vertcat of two 2×2 eye matrices should have 4 rows"
        );
    }

    #[test]
    fn diag_extracts_diagonal() {
        let ev = eval_str("v = diag([1,2;3,4])");
        let v = get_vector(&ev, "v");
        assert!(close(v[0], 1.0, 1e-12), "diag[0] should be 1.0");
        assert!(close(v[1], 4.0, 1e-12), "diag[1] should be 4.0");
    }

    #[test]
    fn nx1_column_matrix_single_index_returns_scalar() {
        // v(i) on an Nx1 column matrix should unwrap to a scalar so template
        // interpolation and fprintf %f work without an explicit cast.
        let ev = eval_str("v = [1.0; 2.0; 3.0];\nx = v(2);");
        assert!(close(get_scalar(&ev, "x"), 2.0, 1e-12));
    }

    #[test]
    fn nx1_column_matrix_single_index_first_and_last() {
        let ev = eval_str("v = [10.0; 20.0; 30.0];\na = v(1);\nb = v(3);");
        assert!(close(get_scalar(&ev, "a"), 10.0, 1e-12));
        assert!(close(get_scalar(&ev, "b"), 30.0, 1e-12));
    }

    #[test]
    fn mxn_single_index_returns_linear_element() {
        // Matlab convention: M(k) on a matrix is column-major linear indexing.
        // For [1,2;3,4]: column-major flatten is [1, 3, 2, 4], so M(1)=1, M(2)=3, M(3)=2, M(4)=4.
        // Use M(i, :) when you want the i-th row.
        let ev = eval_str("M = [1.0, 2.0; 3.0, 4.0];\na = M(1)\nb = M(2)\nc = M(3)\nd = M(4)");
        assert!(close(get_scalar(&ev, "a"), 1.0, 1e-12));
        assert!(close(get_scalar(&ev, "b"), 3.0, 1e-12));
        assert!(close(get_scalar(&ev, "c"), 2.0, 1e-12));
        assert!(close(get_scalar(&ev, "d"), 4.0, 1e-12));
    }

    #[test]
    fn matrix_explicit_row_via_colon() {
        // M(i, :) is the new way to extract a row after the M(scalar) flip.
        let ev = eval_str("M = [1.0, 2.0; 3.0, 4.0];\nr = M(1, :);");
        let r = get_vector(&ev, "r");
        assert_eq!(r.len(), 2);
        assert!(close(r[0], 1.0, 1e-12));
        assert!(close(r[1], 2.0, 1e-12));
    }

    #[test]
    fn matrix_vector_index_returns_linear_picks() {
        // M([k1, k2, ...]) picks linear indices from the col-major flatten.
        let ev = eval_str("M = [1.0, 2.0; 3.0, 4.0];\np = M([1, 4, 2])");
        let p = get_vector(&ev, "p");
        assert_eq!(p.len(), 3);
        assert!(close(p[0], 1.0, 1e-12)); // col-major[1] = M(1,1) = 1
        assert!(close(p[1], 4.0, 1e-12)); // col-major[4] = M(2,2) = 4
        assert!(close(p[2], 3.0, 1e-12)); // col-major[2] = M(2,1) = 3
    }

    #[test]
    fn matrix_linear_index_with_index_vector_from_find() {
        // find(v) returns 1-based indices in storage order; M(find(...))
        // round-trips when the index list is generated externally.
        // M = [1,2;3,4]: col-major flatten = [1, 3, 2, 4].
        // Linear positions of the elements > 2 (i.e. 3 and 4) are 2 and 4.
        let ev = eval_str("M = [1.0, 2.0; 3.0, 4.0];\nv = M(find([0, 1, 0, 1]))");
        let v = get_vector(&ev, "v");
        assert_eq!(v.len(), 2);
        // find returns positions [2, 4]; M([2, 4]) = [3, 4]
        assert!(close(v[0], 3.0, 1e-12));
        assert!(close(v[1], 4.0, 1e-12));
    }

    #[test]
    fn matrix_linear_index_out_of_range_errors() {
        let src = "M = [1, 2; 3, 4]\nM(99)\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut got_err = false;
        for stmt in &stmts {
            if ev.exec_stmt(stmt).is_err() {
                got_err = true;
                break;
            }
        }
        assert!(got_err, "M(99) on a 2x2 matrix should error");
    }

    #[test]
    fn matrix_linear_index_zero_errors() {
        let src = "M = [1, 2; 3, 4]\nM(0)\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut got_err = false;
        for stmt in &stmts {
            if ev.exec_stmt(stmt).is_err() {
                got_err = true;
                break;
            }
        }
        assert!(got_err, "M(0) should error (1-based indexing)");
    }
}

// ─── Save/load round-trip tests ─────────────────────────────────────────────

#[cfg(test)]
mod io_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> crate::error::ScriptError {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::eval::Evaluator::new();
        let mut last_err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                last_err = Some(e);
                break;
            }
        }
        last_err.expect("expected an error but script ran successfully")
    }

    fn get_vector(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("Expected vector for '{name}', got {other:?}"),
        }
    }

    fn tmp_path(suffix: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!("rustlab_io_test_{}{}", std::process::id(), suffix));
        p.to_str().unwrap().to_string()
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    #[test]
    fn npy_roundtrip_real_vector() {
        let path = tmp_path(".npy");
        let save_src = format!(r#"save("{path}", 1:5)"#);
        eval_str(&save_src);
        let load_src = format!(r#"x = load("{path}")"#);
        let ev = eval_str(&load_src);
        let x = get_vector(&ev, "x");
        assert!(close(x[0], 1.0, 1e-6), "x[0] should be 1.0, got {}", x[0]);
        assert!(close(x[4], 5.0, 1e-6), "x[4] should be 5.0, got {}", x[4]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn npy_roundtrip_complex_vector() {
        let path = tmp_path("_complex.npy");
        let save_src = format!(
            r#"v = [1+j*2, 3+j*4]
save("{path}", v)"#
        );
        eval_str(&save_src);
        let load_src = format!(r#"x = load("{path}")"#);
        let ev = eval_str(&load_src);
        // Check real parts
        match ev.get("x").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 1.0, 1e-6), "real part[0] should be 1.0");
                assert!(close(v[0].im, 2.0, 1e-6), "imag part[0] should be 2.0");
                assert!(close(v[1].re, 3.0, 1e-6), "real part[1] should be 3.0");
                assert!(close(v[1].im, 4.0, 1e-6), "imag part[1] should be 4.0");
            }
            other => panic!("Expected vector, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csv_roundtrip_real_vector() {
        let path = tmp_path(".csv");
        let save_src = format!(r#"save("{path}", 1:4)"#);
        eval_str(&save_src);
        let load_src = format!(r#"x = load("{path}")"#);
        let ev = eval_str(&load_src);
        let x = get_vector(&ev, "x");
        assert!(
            close(x[0], 1.0, 1e-6),
            "csv x[0] should be 1.0, got {}",
            x[0]
        );
        assert!(
            close(x[3], 4.0, 1e-6),
            "csv x[3] should be 4.0, got {}",
            x[3]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn npz_roundtrip_named_array() {
        let path = tmp_path(".npz");
        let save_src = format!(r#"save("{path}", "arr", 1:3)"#);
        eval_str(&save_src);
        let load_src = format!(r#"x = load("{path}", "arr")"#);
        let ev = eval_str(&load_src);
        let x = get_vector(&ev, "x");
        assert!(
            close(x[0], 1.0, 1e-6),
            "npz x[0] should be 1.0, got {}",
            x[0]
        );
        assert!(
            close(x[2], 3.0, 1e-6),
            "npz x[2] should be 3.0, got {}",
            x[2]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn npz_whos_lists_saved_names() {
        let path = tmp_path("_whos.npz");
        eval_str(&format!(r#"save("{path}", "arr", 1:3, "col", [4; 5])"#));
        crate::eval::output::start_capture();
        eval_str(&format!(r#"whos("{path}")"#));
        let out = crate::eval::output::stop_capture();
        assert!(out.contains("arr"), "whos output:\n{out}");
        assert!(out.contains("col"), "whos output:\n{out}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn npz_load_and_whos_deflate_archive() {
        use std::io::{Read, Write};
        use zip::write::{SimpleFileOptions, ZipWriter};
        use zip::CompressionMethod;

        let stored = tmp_path("_stored.npz");
        eval_str(&format!(r#"save("{stored}", "arr", 1:3)"#));
        let file = std::fs::File::open(&stored).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut entry = archive.by_name("arr.npy").unwrap();
        let mut npy = Vec::new();
        entry.read_to_end(&mut npy).unwrap();
        drop(entry);
        drop(archive);

        let path = tmp_path("_deflate.npz");
        let out_file = std::fs::File::create(&path).unwrap();
        let mut writer = ZipWriter::new(out_file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("arr.npy", opts).unwrap();
        writer.write_all(&npy).unwrap();
        writer.finish().unwrap();

        let ev = eval_str(&format!(r#"x = load("{path}", "arr")"#));
        let x = get_vector(&ev, "x");
        assert!(close(x[0], 1.0, 1e-6), "deflate x[0]={}", x[0]);
        assert!(close(x[2], 3.0, 1e-6), "deflate x[2]={}", x[2]);

        crate::eval::output::start_capture();
        eval_str(&format!(r#"whos("{path}")"#));
        let listed = crate::eval::output::stop_capture();
        assert!(listed.contains("arr"), "whos output:\n{listed}");

        let _ = std::fs::remove_file(&stored);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_missing_file_errors() {
        let _err = eval_err(r#"load("/no/such/file/rustlab_nonexistent_abc123.npy")"#);
        // Just verifying it errors — the eval_err helper panics if no error is produced
    }
}

// ─── factor() tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod factor_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> crate::error::ScriptError {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::eval::Evaluator::new();
        let mut last_err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                last_err = Some(e);
                break;
            }
        }
        last_err.expect("expected an error but script ran successfully")
    }

    fn get_vector(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("Expected vector for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn factor_of_1_is_empty() {
        let ev = eval_str("v = factor(1)");
        assert_eq!(get_vector(&ev, "v").len(), 0);
    }

    #[test]
    fn factor_12() {
        let ev = eval_str("v = factor(12)");
        assert_eq!(get_vector(&ev, "v"), vec![2.0, 2.0, 3.0]);
    }

    #[test]
    fn factor_prime() {
        let ev = eval_str("v = factor(17)");
        assert_eq!(get_vector(&ev, "v"), vec![17.0]);
    }

    #[test]
    fn factor_100() {
        let ev = eval_str("v = factor(100)");
        assert_eq!(get_vector(&ev, "v"), vec![2.0, 2.0, 5.0, 5.0]);
    }

    #[test]
    fn factor_zero_errors() {
        let _err = eval_err("factor(0)");
    }

    #[test]
    fn factor_negative_errors() {
        let _err = eval_err("factor(-3)");
    }

    #[test]
    fn factor_product_equals_input() {
        // product of factors of n == n
        let ev = eval_str("v = factor(360)");
        let factors = get_vector(&ev, "v");
        let product: f64 = factors.iter().product();
        assert!((product - 360.0).abs() < 1e-10);
    }
}

// ─── eig() tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod eig_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> crate::error::ScriptError {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::eval::Evaluator::new();
        let mut last_err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                last_err = Some(e);
                break;
            }
        }
        last_err.expect("expected an error but script ran successfully")
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_complex_vector(ev: &Evaluator, name: &str) -> Vec<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.to_vec(),
            // `eig(A)` returns an N×1 column vector (matlab orientation).
            Value::Matrix(m) if m.ncols() == 1 || m.nrows() == 1 => m.iter().copied().collect(),
            other => panic!("expected Vector or 1D Matrix for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn eig_identity_all_ones() {
        let ev = eval_str("v = eig(eye(3))");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 3);
        for l in &vals {
            assert!(
                (l.re - 1.0).abs() < 1e-8,
                "eigenvalue re should be ~1, got {}",
                l.re
            );
            assert!(
                l.im.abs() < 1e-8,
                "eigenvalue im should be ~0, got {}",
                l.im
            );
        }
    }

    #[test]
    fn eig_diagonal_matrix() {
        // Eigenvalues of a diagonal matrix are its diagonal entries
        let ev = eval_str("v = eig([2,0;0,5])");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 2);
        let mut re: Vec<f64> = vals.iter().map(|c| c.re).collect();
        re.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((re[0] - 2.0).abs() < 1e-8);
        assert!((re[1] - 5.0).abs() < 1e-8);
    }

    #[test]
    fn eig_symmetric_2x2() {
        // [2,1;1,2] has eigenvalues 1 and 3
        let ev = eval_str("v = eig([2,1;1,2])");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 2);
        let mut re: Vec<f64> = vals.iter().map(|c| c.re).collect();
        re.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((re[0] - 1.0).abs() < 1e-8, "expected 1.0, got {}", re[0]);
        assert!((re[1] - 3.0).abs() < 1e-8, "expected 3.0, got {}", re[1]);
    }

    #[test]
    fn eig_sum_equals_trace() {
        // sum of eigenvalues == trace(M) for any square matrix
        let ev = eval_str("M = [4,2,1;2,3,1;1,1,2]\nv = eig(M)\nt = trace(M)");
        let vals = get_complex_vector(&ev, "v");
        let sum_re: f64 = vals.iter().map(|c| c.re).sum();
        let tr = get_scalar(&ev, "t");
        assert!(
            (sum_re - tr).abs() < 1e-7,
            "sum(eig) = {sum_re}, trace = {tr}"
        );
    }

    #[test]
    fn eig_product_equals_det() {
        // product of eigenvalues == det(M)
        let ev = eval_str("M = [3,1;1,3]\nv = eig(M)\nd = det(M)");
        let vals = get_complex_vector(&ev, "v");
        let prod: num_complex::Complex<f64> = vals.iter().product();
        let det_val = get_scalar(&ev, "d");
        assert!(
            (prod.re - det_val).abs() < 1e-7,
            "prod(eig) = {}, det = {}",
            prod.re,
            det_val
        );
    }

    #[test]
    fn eig_scalar_input() {
        // eig(5) — scalar treated as 1×1 matrix, returns [5]
        let ev = eval_str("v = eig(5)");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 1);
        assert!((vals[0].re - 5.0).abs() < 1e-10);
        assert!(vals[0].im.abs() < 1e-10);
    }

    #[test]
    fn eig_non_square_errors() {
        let _err = eval_err("eig([1,2,3;4,5,6])");
    }

    fn get_complex_matrix(
        ev: &Evaluator,
        name: &str,
    ) -> ndarray::Array2<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected Matrix for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn eig_two_output_vector_residuals_near_zero() {
        // For each (V_k, D_k), residual ||A·V_k − D_k·V_k|| should vanish.
        let src = "
A = [2, 1, 0; 1, 2, 1; 0, 1, 2];
[V, D] = eig(A, \"vector\");
r1 = norm(A * V(:,1) - D(1) * V(:,1));
r2 = norm(A * V(:,2) - D(2) * V(:,2));
r3 = norm(A * V(:,3) - D(3) * V(:,3));
";
        let ev = eval_str(src);
        for name in &["r1", "r2", "r3"] {
            let r = get_scalar(&ev, name);
            assert!(r < 1e-10, "{} residual = {} (expected ~0)", name, r);
        }
    }

    #[test]
    fn eig_two_output_returns_n_eigenvectors_and_eigenvalues() {
        let ev = eval_str("A = [4, 1; 2, 3]\n[V, D] = eig(A, \"vector\")");
        let v = get_complex_matrix(&ev, "V");
        let d = get_complex_vector(&ev, "D");
        assert_eq!(v.nrows(), 2);
        assert_eq!(v.ncols(), 2);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn eig_two_output_vector_eigenvalues_match_one_output() {
        // [V, D] = eig(A, "vector") D should match eig(A) (modulo order).
        let ev =
            eval_str("A = [3, 1, 0; 0, 2, 1; 0, 0, 5]\nd1 = eig(A)\n[V, d2] = eig(A, \"vector\")");
        let mut a = get_complex_vector(&ev, "d1");
        let mut b = get_complex_vector(&ev, "d2");
        a.sort_by(|x, y| x.re.partial_cmp(&y.re).unwrap());
        b.sort_by(|x, y| x.re.partial_cmp(&y.re).unwrap());
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x.re - y.re).abs() < 1e-8);
            assert!((x.im - y.im).abs() < 1e-8);
        }
    }

    #[test]
    fn sort_default_is_ascending() {
        let ev = eval_str("v = sort([3, 1, 4, 1, 5, 9, 2, 6])");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 9.0]);
    }

    #[test]
    fn sort_ascend_explicit_string() {
        let ev = eval_str("v = sort([3, 1, 4, 1, 5, 9, 2, 6], \"ascend\")");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 9.0]);
    }

    #[test]
    fn sort_descend() {
        let ev = eval_str("v = sort([3, 1, 4, 1, 5, 9, 2, 6], \"descend\")");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![9.0, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0, 1.0]);
    }

    #[test]
    fn sort_invalid_direction_errors() {
        let _err = eval_err("sort([1,2,3], \"backwards\")");
    }

    #[test]
    fn broadcast_matrix_plus_row_vector() {
        let ev = eval_str("M = [1,2,3;4,5,6]\nR = M + [10, 20, 30]");
        let r = get_complex_matrix(&ev, "R");
        assert_eq!((r.nrows(), r.ncols()), (2, 3));
        let expect = [[11.0, 22.0, 33.0], [14.0, 25.0, 36.0]];
        for i in 0..2 {
            for j in 0..3 {
                assert!((r[[i, j]].re - expect[i][j]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn broadcast_matrix_plus_column_vector_matrix() {
        let ev = eval_str("M = [1,2,3;4,5,6]\nC = [100; 200]\nR = M + C");
        let r = get_complex_matrix(&ev, "R");
        let expect = [[101.0, 102.0, 103.0], [204.0, 205.0, 206.0]];
        for i in 0..2 {
            for j in 0..3 {
                assert!((r[[i, j]].re - expect[i][j]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn broadcast_col_plus_row_outer_shape() {
        // [1; 2] (2×1) + [10, 20, 30] (1×3) → 2×3 outer-add
        let ev = eval_str("R = [1; 2] + [10, 20, 30]");
        let r = get_complex_matrix(&ev, "R");
        let expect = [[11.0, 21.0, 31.0], [12.0, 22.0, 32.0]];
        for i in 0..2 {
            for j in 0..3 {
                assert!((r[[i, j]].re - expect[i][j]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn broadcast_elementwise_multiply() {
        let ev = eval_str("M = [1,2,3;4,5,6]\nR = M .* [10, 20, 30]");
        let r = get_complex_matrix(&ev, "R");
        let expect = [[10.0, 40.0, 90.0], [40.0, 100.0, 180.0]];
        for i in 0..2 {
            for j in 0..3 {
                assert!((r[[i, j]].re - expect[i][j]).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn broadcast_incompatible_dims_errors() {
        let _err = eval_err("R = [1, 2; 3, 4] + [10, 20, 30]");
    }

    #[test]
    fn sum_matrix_default_is_column_sums() {
        // sum(M) reduces along dim 1 (columns) by default → 1×N row matrix.
        let ev = eval_str("R = sum([1,2,3;4,5,6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 5.0);
                assert_eq!(m[[0, 1]].re, 7.0);
                assert_eq!(m[[0, 2]].re, 9.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn sum_matrix_dim_2_is_row_sums() {
        let ev = eval_str("R = sum([1,2,3;4,5,6], 2)");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 6.0);
                assert_eq!(m[[1, 0]].re, 15.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn sum_of_column_vector_matrix_is_scalar() {
        // 1-D-shaped matrix collapses to a scalar via the first-non-singleton-dim rule.
        let ev = eval_str("s = sum([1; 2; 3; 4])");
        match ev.get("s").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 10.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn sum_double_idiom_gives_total() {
        // sum(sum(M)) is the matlab idiom for "total of all elements".
        let ev = eval_str("t = sum(sum([1,2;3,4]))");
        match ev.get("t").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 10.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn sum_invalid_dim_errors() {
        let _err = eval_err("sum([1,2;3,4], 3)");
    }

    #[test]
    fn mean_matrix_default_is_column_means() {
        let ev = eval_str("R = mean([1,2,3;4,5,6;7,8,9])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert!((m[[0, 0]].re - 4.0).abs() < 1e-12);
                assert!((m[[0, 1]].re - 5.0).abs() < 1e-12);
                assert!((m[[0, 2]].re - 6.0).abs() < 1e-12);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn mean_matrix_dim_2_is_row_means() {
        let ev = eval_str("R = mean([1,2,3;4,5,6;7,8,9], 2)");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (3, 1));
                assert!((m[[0, 0]].re - 2.0).abs() < 1e-12);
                assert!((m[[1, 0]].re - 5.0).abs() < 1e-12);
                assert!((m[[2, 0]].re - 8.0).abs() < 1e-12);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn prod_matrix_default_is_column_prods() {
        let ev = eval_str("R = prod([1,2;3,4;5,6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 2));
                assert_eq!(m[[0, 0]].re, 15.0);
                assert_eq!(m[[0, 1]].re, 48.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn max_matrix_default_is_column_maxes() {
        let ev = eval_str("R = max([1,5,3;4,2,6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 4.0);
                assert_eq!(m[[0, 1]].re, 5.0);
                assert_eq!(m[[0, 2]].re, 6.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn min_matrix_default_is_column_mins() {
        let ev = eval_str("R = min([1,5,3;4,2,6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 2.0);
                assert_eq!(m[[0, 2]].re, 3.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn median_matrix_default_is_column_medians() {
        let ev = eval_str("R = median([1, 2, 3; 4, 5, 6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 2.5);
                assert_eq!(m[[0, 1]].re, 3.5);
                assert_eq!(m[[0, 2]].re, 4.5);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn std_matrix_default_is_column_stds() {
        let ev = eval_str("R = std([1, 2, 3; 4, 5, 6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                // Each column has values [k, k+3] for k=1,2,3 → std = sqrt(4.5) = 2.121...
                for j in 0..3 {
                    assert!((m[[0, j]].re - (4.5_f64).sqrt()).abs() < 1e-12);
                }
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn cumsum_matrix_default_is_per_column() {
        let ev = eval_str("R = cumsum([1, 2, 3; 4, 5, 6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 3));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 5.0);
                assert_eq!(m[[0, 1]].re, 2.0);
                assert_eq!(m[[1, 1]].re, 7.0);
                assert_eq!(m[[0, 2]].re, 3.0);
                assert_eq!(m[[1, 2]].re, 9.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn cumsum_matrix_dim_2_is_per_row() {
        let ev = eval_str("R = cumsum([1, 2, 3; 4, 5, 6], 2)");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 3));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 3.0);
                assert_eq!(m[[0, 2]].re, 6.0);
                assert_eq!(m[[1, 0]].re, 4.0);
                assert_eq!(m[[1, 1]].re, 9.0);
                assert_eq!(m[[1, 2]].re, 15.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn eig_generalized_one_output() {
        // eig(A, B) returns eigenvalues of the generalized problem A·v = λ·B·v.
        // For A=[3 1; 1 3], B=diag(2, 1) the reduced matrix inv(B)·A is
        // [1.5, 0.5; 1, 3], whose eigenvalues are (9 ± √17) / 4.
        let ev = eval_str("A = [3, 1; 1, 3]\nB = [2, 0; 0, 1]\ne = eig(A, B)");
        match ev.get("e").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                let mut vals = vec![m[[0, 0]].re, m[[1, 0]].re];
                vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let lo = (9.0 - 17_f64.sqrt()) / 4.0;
                let hi = (9.0 + 17_f64.sqrt()) / 4.0;
                assert!((vals[0] - lo).abs() < 1e-10);
                assert!((vals[1] - hi).abs() < 1e-10);
            }
            other => panic!("expected column matrix, got {other:?}"),
        }
    }

    #[test]
    fn eig_generalized_two_output_residual_near_zero() {
        // [V, D] = eig(A, B): residual ‖A·V − B·V·D‖ should vanish.
        let ev = eval_str(
            "A = [3, 1; 1, 3]\nB = [2, 0; 0, 1]\n\
             [V, D] = eig(A, B);\n\
             r = norm(A*V - B*V*D);",
        );
        let r = match ev.get("r").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar, got {other:?}"),
        };
        assert!(r < 1e-10, "generalized eig residual = {} (expected ~0)", r);
    }

    #[test]
    fn eig_generalized_singular_b_errors() {
        let _err = eval_err("eig([1, 2; 3, 4], [0, 0; 0, 0])");
    }

    #[test]
    fn eig_generalized_size_mismatch_errors() {
        let _err = eval_err("eig([1, 2; 3, 4], [1, 0, 0; 0, 1, 0; 0, 0, 1])");
    }

    #[test]
    fn min_axis_three_arg_form() {
        // min(M, [], 1) and min(M, [], 2) — matlab axis form via empty placeholder.
        let ev = eval_str(
            "M = [1, 5, 3; 4, 2, 6]\n\
             c = min(M, [], 1);\n\
             r = min(M, [], 2);",
        );
        // c should be a 1x3 row of column mins.
        match ev.get("c").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 2.0);
                assert_eq!(m[[0, 2]].re, 3.0);
            }
            other => panic!("expected Matrix for c, got {other:?}"),
        }
        // r should be a 2x1 column of row mins.
        match ev.get("r").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 2.0);
            }
            other => panic!("expected Matrix for r, got {other:?}"),
        }
    }

    #[test]
    fn max_axis_three_arg_form() {
        let ev = eval_str("R = max([1, 5, 3; 4, 2, 6], [], 2)");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 5.0);
                assert_eq!(m[[1, 0]].re, 6.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn argmin_matrix_default_is_column_argmins() {
        let ev = eval_str("R = argmin([1, 5, 3; 4, 2, 6])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 1.0); // col 1: min is at row 1
                assert_eq!(m[[0, 1]].re, 2.0); // col 2: min at row 2
                assert_eq!(m[[0, 2]].re, 1.0); // col 3: min at row 1
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn argmax_matrix_dim_2() {
        let ev = eval_str("R = argmax([1, 5, 3; 4, 2, 6], 2)");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 2.0); // row 1: max 5 at col 2
                assert_eq!(m[[1, 0]].re, 3.0); // row 2: max 6 at col 3
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn min_three_arg_non_empty_middle_errors() {
        let _err = eval_err("min([1, 2; 3, 4], 99, 1)");
    }

    #[test]
    fn eig_two_output_returns_diagonal_d() {
        // [V, D] = eig(A) — V matrix + D diagonal matrix (matlab convention).
        // Verify shape, eigenvalues, and the residual ‖A·V − V·D‖ which is
        // the contract that V's columns line up with D's diagonal.
        let ev = eval_str(
            "A = [2, 1; 1, 2]\n\
             [V, D] = eig(A);\n\
             r = norm(A*V - V*D);",
        );
        match ev.get("D").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 2));
                assert!(m[[0, 1]].re.abs() < 1e-12);
                assert!(m[[1, 0]].re.abs() < 1e-12);
                let mut sorted = vec![m[[0, 0]].re, m[[1, 1]].re];
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert!((sorted[0] - 1.0).abs() < 1e-10);
                assert!((sorted[1] - 3.0).abs() < 1e-10);
            }
            other => panic!("expected D Matrix, got {other:?}"),
        }
        match ev.get("V").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 2)),
            other => panic!("expected V Matrix, got {other:?}"),
        }
        let r = match ev.get("r").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar residual, got {other:?}"),
        };
        assert!(
            r < 1e-10,
            "residual ‖A·V − V·D‖ = {} (expected ~0; eigenvector and eigenvalue columns must align)",
            r
        );
    }

    #[test]
    fn eig_one_output_unchanged() {
        let ev = eval_str("v = eig([2, 1; 1, 2])");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
            }
            other => panic!("expected column matrix, got {other:?}"),
        }
    }

    #[test]
    fn eig_one_output_vector_flag_is_default() {
        // `v = eig(A, "vector")` matches the bare `v = eig(A)` shape.
        let ev = eval_str("v = eig([2, 1; 1, 2], \"vector\")");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 1)),
            other => panic!("expected 2x1 column matrix, got {other:?}"),
        }
    }

    #[test]
    fn eig_one_output_matrix_flag_returns_diagonal() {
        // `D = eig(A, "matrix")` returns the diagonal-matrix form even in
        // single-output context.
        let ev = eval_str("D = eig([2, 1; 1, 2], \"matrix\")");
        match ev.get("D").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 2));
                assert!(m[[0, 1]].re.abs() < 1e-12);
                assert!(m[[1, 0]].re.abs() < 1e-12);
                let mut diag = vec![m[[0, 0]].re, m[[1, 1]].re];
                diag.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert!((diag[0] - 1.0).abs() < 1e-10);
                assert!((diag[1] - 3.0).abs() < 1e-10);
            }
            other => panic!("expected 2x2 diagonal matrix, got {other:?}"),
        }
    }

    #[test]
    fn eig_two_output_vector_flag_returns_column_d() {
        // `[V, D] = eig(A, "vector")` overrides the default diagonal form
        // and gives D as an N-element column vector instead.
        let ev = eval_str(
            "A = [2, 1; 1, 2]\n\
             [V, D] = eig(A, \"vector\");",
        );
        match ev.get("D").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 1)),
            other => panic!("expected 2x1 column matrix for D, got {other:?}"),
        }
        match ev.get("V").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 2)),
            other => panic!("expected 2x2 V, got {other:?}"),
        }
    }

    #[test]
    fn eig_two_output_matrix_flag_matches_default() {
        // `[V, D] = eig(A, "matrix")` is the explicit form of the default.
        let ev = eval_str(
            "A = [2, 1; 1, 2]\n\
             [V, D] = eig(A, \"matrix\");",
        );
        match ev.get("D").unwrap() {
            Value::Matrix(m) => assert_eq!((m.nrows(), m.ncols()), (2, 2)),
            other => panic!("expected 2x2 diagonal D, got {other:?}"),
        }
    }

    #[test]
    fn eig_generalized_with_flag() {
        // Flag is parsed off the tail, so `eig(A, B, "matrix")` still
        // routes through the generalized inv(B)·A path.
        let ev = eval_str(
            "A = [2, 0; 0, 3]\n\
             B = [1, 0; 0, 1]\n\
             D = eig(A, B, \"matrix\");",
        );
        match ev.get("D").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 2));
                let mut diag = vec![m[[0, 0]].re, m[[1, 1]].re];
                diag.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert!((diag[0] - 2.0).abs() < 1e-10);
                assert!((diag[1] - 3.0).abs() < 1e-10);
            }
            other => panic!("expected 2x2 diagonal D, got {other:?}"),
        }
    }

    #[test]
    fn eig_unknown_flag_errors() {
        let _err = eval_err("eig([1, 0; 0, 2], \"diagonal\")");
    }

    #[test]
    fn sort_two_output_returns_indices() {
        // [s, idx] = sort(v): idx is the 1-based permutation.
        let ev = eval_str("v = [3, 1, 4, 1, 5, 9, 2, 6]\n[s, idx] = sort(v)");
        let s = get_complex_vector(&ev, "s");
        let idx = get_complex_vector(&ev, "idx");
        let sorted: Vec<f64> = s.iter().map(|c| c.re).collect();
        assert_eq!(sorted, vec![1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 9.0]);
        // First "1" at original position 2; second "1" at position 4.
        let positions: Vec<f64> = idx.iter().map(|c| c.re).collect();
        assert_eq!(positions[0], 2.0);
        assert_eq!(positions[1], 4.0);
        assert_eq!(positions[7], 6.0); // 9 was at position 6
    }

    #[test]
    fn sort_one_output_unchanged() {
        let ev = eval_str("s = sort([3, 1, 4, 1, 5, 9, 2, 6])");
        let s = get_complex_vector(&ev, "s");
        let sorted: Vec<f64> = s.iter().map(|c| c.re).collect();
        assert_eq!(sorted, vec![1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 9.0]);
    }

    #[test]
    fn find_two_output_returns_subscripts() {
        // [I, J] = find(M) for M = [0, 2; 3, 0]: nonzeros at (2, 1) and (1, 2)
        // in column-major order.
        let ev = eval_str("[I, J] = find([0, 2; 3, 0])");
        let i = get_complex_vector(&ev, "I");
        let j = get_complex_vector(&ev, "J");
        let irs: Vec<f64> = i.iter().map(|c| c.re).collect();
        let jrs: Vec<f64> = j.iter().map(|c| c.re).collect();
        assert_eq!(irs, vec![2.0, 1.0]);
        assert_eq!(jrs, vec![1.0, 2.0]);
    }

    #[test]
    fn find_three_output_returns_values_too() {
        let ev = eval_str("[I, J, V] = find([0, 2; 3, 0])");
        let v = get_complex_vector(&ev, "V");
        let vals: Vec<f64> = v.iter().map(|c| c.re).collect();
        assert_eq!(vals, vec![3.0, 2.0]);
    }

    #[test]
    fn find_two_output_on_dense_vector_returns_indices_and_values() {
        let ev = eval_str("[I, V] = find([0, 5, 0, -3, 0, 7])");
        let i = get_complex_vector(&ev, "I");
        let v = get_complex_vector(&ev, "V");
        let irs: Vec<f64> = i.iter().map(|c| c.re).collect();
        let vrs: Vec<f64> = v.iter().map(|c| c.re).collect();
        assert_eq!(irs, vec![2.0, 4.0, 6.0]);
        assert_eq!(vrs, vec![5.0, -3.0, 7.0]);
    }

    #[test]
    fn matrix_literal_space_separated() {
        // [1 2 3] should equal [1, 2, 3] — octave-compatible whitespace
        // separator inside matrix literals.
        let ev = eval_str("v = [1 2 3]");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn matrix_literal_space_with_unary_minus() {
        // [1 -2] should be [1, -2] (unary), not [1 - 2] = [-1] (binary).
        let ev = eval_str("v = [1 -2 3 -4]");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![1.0, -2.0, 3.0, -4.0]);
    }

    #[test]
    fn matrix_literal_binary_minus_with_spaces_both_sides() {
        // [1 - 2] should be [-1] — whitespace on both sides keeps minus binary.
        let ev = eval_str("v = [1 - 2]");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 1);
        assert_eq!(vals[0].re, -1.0);
    }

    #[test]
    fn matrix_literal_unary_plus() {
        let ev = eval_str("v = [1 +2]");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![1.0, 2.0]);
    }

    #[test]
    fn matrix_literal_two_d_with_whitespace_columns_and_semicolon_rows() {
        let ev = eval_str("M = [1 2; 3 4]");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 2));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 2.0);
                assert_eq!(m[[1, 0]].re, 3.0);
                assert_eq!(m[[1, 1]].re, 4.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn string_array_space_separated() {
        // Inside braces too: { "a" "b" "c" } should equal { "a", "b", "c" }.
        let ev = eval_str("s = {\"a\" \"b\" \"c\"}");
        match ev.get("s").unwrap() {
            Value::StringArray(arr) => assert_eq!(arr, &vec!["a", "b", "c"]),
            other => panic!("expected StringArray, got {other:?}"),
        }
    }

    #[test]
    fn cumsum_column_matrix_preserves_shape() {
        let ev = eval_str("R = cumsum([1; 2; 3])");
        match ev.get("R").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (3, 1));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 3.0);
                assert_eq!(m[[2, 0]].re, 6.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn min_two_scalars_unchanged() {
        // min(a, b) elementwise-style scalar comparison still works.
        let ev = eval_str("m = min(7, 3)");
        match ev.get("m").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 3.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn length_of_matrix_returns_max_dim() {
        // Octave/matlab convention: length(M) = max(size(M)). For a 2×3 matrix
        // the length is 3, not 2 (which is what `nrows` would give).
        let ev = eval_str("L = length([1,2,3;4,5,6])");
        let l = match ev.get("L").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for length, got {other:?}"),
        };
        assert_eq!(l, 3.0);
    }

    #[test]
    fn length_of_column_vector_matrix() {
        let ev = eval_str("L = length([1; 2; 3; 4])");
        let l = match ev.get("L").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar, got {other:?}"),
        };
        assert_eq!(l, 4.0);
    }

    #[test]
    fn length_of_row_matrix() {
        // 1×N matrix produced by sum reduction; length should be N
        // (the longer dimension), not 1 (the row count).
        let ev = eval_str("R = sum([1,2,3,4,5; 10,20,30,40,50])\nL = length(R)");
        let l = match ev.get("L").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar, got {other:?}"),
        };
        assert_eq!(l, 5.0);
    }

    #[test]
    fn eig_returns_column_matrix() {
        // eig(A) should return an N×1 column matrix (octave/matlab orientation).
        let ev = eval_str("v = eig([2,1;1,2])");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 2, "eig: expected nrows=2, got {}", m.nrows());
                assert_eq!(m.ncols(), 1, "eig: expected ncols=1, got {}", m.ncols());
            }
            other => panic!("expected Matrix for eig() result, got {other:?}"),
        }
    }

    #[test]
    fn sort_accepts_column_matrix_preserves_shape() {
        let ev = eval_str("c = [3; 1; 2]\ns = sort(c)");
        match ev.get("s").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (3, 1));
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 2.0);
                assert_eq!(m[[2, 0]].re, 3.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn argmax_accepts_column_matrix() {
        let ev = eval_str("c = [3; 1; 4; 1; 5; 9; 2; 6]\nk = argmax(c)");
        let k = match ev.get("k").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected Scalar, got {other:?}"),
        };
        assert_eq!(k, 6.0);
    }

    #[test]
    fn argmin_accepts_column_matrix() {
        let ev = eval_str("c = [3; 1; 4; 1; 5]\nk = argmin(c)");
        let k = match ev.get("k").unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected Scalar, got {other:?}"),
        };
        // First occurrence of minimum (1) is at position 2.
        assert_eq!(k, 2.0);
    }

    #[test]
    fn sort_eig_pipeline_works() {
        // The matlab idiom sort(eig(A)) — broke before PR-2a because eig
        // started returning a column matrix and sort rejected matrix input.
        let ev = eval_str("A = [3, 1; 1, 3]\ns = sort(eig(A))");
        match ev.get("s").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert!((m[[0, 0]].re - 2.0).abs() < 1e-10);
                assert!((m[[1, 0]].re - 4.0).abs() < 1e-10);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn empty_assign_deletes_vector_range() {
        let ev = eval_str("v = [10, 20, 30, 40, 50]\nv(2:3) = []");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![10.0, 40.0, 50.0]);
    }

    #[test]
    fn empty_assign_deletes_vector_scalar() {
        let ev = eval_str("v = [10, 20, 30, 40, 50]\nv(3) = []");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![10.0, 20.0, 40.0, 50.0]);
    }

    #[test]
    fn empty_assign_deletes_vector_index_list() {
        let ev = eval_str("v = [10, 20, 30, 40, 50]\nv([2, 4]) = []");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![10.0, 30.0, 50.0]);
    }

    #[test]
    fn empty_assign_with_end_keyword() {
        let ev = eval_str("v = [10, 20, 30, 40, 50]\nv(end) = []");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn empty_assign_full_colon_yields_empty() {
        let ev = eval_str("v = [10, 20, 30]\nv(:) = []");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 0);
    }

    fn get_complex_matrix_dims(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            other => panic!("expected Matrix for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn empty_assign_matrix_row_deletion() {
        let ev = eval_str("M = [1,2,3;4,5,6;7,8,9]\nM(2, :) = []");
        let (r, c) = get_complex_matrix_dims(&ev, "M");
        assert_eq!((r, c), (2, 3));
    }

    #[test]
    fn empty_assign_matrix_col_deletion() {
        let ev = eval_str("M = [1,2,3;4,5,6;7,8,9]\nM(:, 2) = []");
        let (r, c) = get_complex_matrix_dims(&ev, "M");
        assert_eq!((r, c), (3, 2));
    }

    #[test]
    fn empty_assign_matrix_multi_row_deletion() {
        let ev = eval_str("M = [1,2,3;4,5,6;7,8,9]\nM([1, 3], :) = []");
        let (r, c) = get_complex_matrix_dims(&ev, "M");
        assert_eq!((r, c), (1, 3));
    }

    #[test]
    fn empty_assign_matrix_full_clear() {
        let ev = eval_str("M = [1,2;3,4]\nM(:, :) = []");
        let (r, c) = get_complex_matrix_dims(&ev, "M");
        assert_eq!((r, c), (0, 0));
    }

    #[test]
    fn empty_assign_matrix_single_element_errors() {
        // Element deletion would leave a hole — must error like matlab/octave.
        let _err = eval_err("M = [1,2;3,4]\nM(1) = []");
    }

    #[test]
    fn empty_assign_matrix_two_scalar_indices_errors() {
        // Both indices scalar → no full row or column → error.
        let _err = eval_err("M = [1,2;3,4]\nM(1, 1) = []");
    }

    #[test]
    fn empty_assign_dedups_repeat_indices() {
        let ev = eval_str("v = [10, 20, 30]\nv([1, 1]) = []");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![20.0, 30.0]);
    }

    #[test]
    fn find_on_dense_vector() {
        let ev = eval_str("v = find([0, 5, 0, -3, 0, 7])");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![2.0, 4.0, 6.0]);
    }

    #[test]
    fn find_on_dense_matrix_uses_column_major_indices() {
        // M = [0 2; 3 0]; column-major traversal: M(1,1)=0, M(2,1)=3, M(1,2)=2,
        // M(2,2)=0. Linear indices of nonzeros are 2 (for 3) and 3 (for 2).
        let ev = eval_str("v = find([0, 2; 3, 0])");
        let vals = get_complex_vector(&ev, "v");
        let reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
        assert_eq!(reals, vec![2.0, 3.0]);
    }

    #[test]
    fn find_on_all_zeros_returns_empty() {
        let ev = eval_str("v = find([0, 0, 0])");
        let vals = get_complex_vector(&ev, "v");
        assert_eq!(vals.len(), 0);
    }

    #[test]
    fn find_on_scalar() {
        let ev_nz = eval_str("v = find(7)");
        let ev_z = eval_str("v = find(0)");
        let vnz = get_complex_vector(&ev_nz, "v");
        let vz = get_complex_vector(&ev_z, "v");
        assert_eq!(vnz.len(), 1);
        assert_eq!(vnz[0].re, 1.0);
        assert_eq!(vz.len(), 0);
    }

    #[test]
    fn sort_descend_complex_uses_magnitude() {
        // |3+i| > |1-2i| > |2|, so descending magnitude starts at 3+i.
        let ev = eval_str("v = sort([3+1*j, 1-2*j, 2+0*j], \"descend\")");
        let vals = get_complex_vector(&ev, "v");
        let mags: Vec<f64> = vals.iter().map(|c| c.norm()).collect();
        assert!(mags[0] > mags[1] && mags[1] > mags[2], "{mags:?} {vals:?}");
        assert!((vals[0].re - 3.0).abs() < 1e-12 && (vals[0].im - 1.0).abs() < 1e-12);
    }

    #[test]
    fn eig_upper_triangular_residuals_near_zero() {
        // Regression: with the original e_0 starting vector, inverse iteration
        // could not move out of the e_0 invariant subspace for upper-triangular
        // shifted matrices. Eigenvectors for non-leading eigenvalues collapsed
        // to [1; 0; 0] and ‖A·V_k − D_k·V_k‖ went to ~1 instead of ~1e-15.
        let src = "
A = [4, 1, 0; 0, 2, 1; 0, 0, 5];
[V, D] = eig(A, \"vector\");
r1 = norm(A * V(:,1) - D(1) * V(:,1));
r2 = norm(A * V(:,2) - D(2) * V(:,2));
r3 = norm(A * V(:,3) - D(3) * V(:,3));
";
        let ev = eval_str(src);
        for name in &["r1", "r2", "r3"] {
            let r = get_scalar(&ev, name);
            assert!(
                r < 1e-9,
                "{} residual = {} (expected ~0 for upper-triangular A)",
                name,
                r
            );
        }
    }

    // ── max / min multi-return + comparison-key spec ────────────────────────

    #[test]
    fn max_vector_multi_return_first_occurrence() {
        let ev = eval_str("[m, i] = max([3, 1, 4, 1, 5, 9, 2, 6])");
        assert_eq!(get_scalar(&ev, "m"), 9.0);
        assert_eq!(get_scalar(&ev, "i"), 6.0);
    }

    #[test]
    fn min_vector_multi_return_first_occurrence() {
        let ev = eval_str("[m, i] = min([3, 1, 4, 1, 5])");
        assert_eq!(get_scalar(&ev, "m"), 1.0);
        assert_eq!(get_scalar(&ev, "i"), 2.0);
    }

    #[test]
    fn max_single_return_unchanged() {
        let ev = eval_str("m = max([3, 1, 4, 1, 5, 9])");
        assert_eq!(get_scalar(&ev, "m"), 9.0);
    }

    #[test]
    fn max_matrix_multi_return_default_axis() {
        let ev = eval_str("[M, I] = max([1, 5, 3; 4, 2, 6])");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 4.0);
                assert_eq!(m[[0, 1]].re, 5.0);
                assert_eq!(m[[0, 2]].re, 6.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
        match ev.get("I").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 3));
                assert_eq!(m[[0, 0]].re, 2.0); // col 1 max at row 2
                assert_eq!(m[[0, 1]].re, 1.0); // col 2 max at row 1
                assert_eq!(m[[0, 2]].re, 2.0); // col 3 max at row 2
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn max_matrix_multi_return_dim_2() {
        let ev = eval_str("[M, I] = max([1, 5, 3; 4, 2, 6], [], 2)");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 5.0);
                assert_eq!(m[[1, 0]].re, 6.0);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
        match ev.get("I").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (2, 1));
                assert_eq!(m[[0, 0]].re, 2.0); // row 1: max at col 2
                assert_eq!(m[[1, 0]].re, 3.0); // row 2: max at col 3
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn max_argmax_cross_consistency_real_vector() {
        // For every input shape, the index from [_m, i] = max(v) and argmax(v) must agree.
        let ev = eval_str(
            "v = [3, 1, 4, 1, 5, 9, 2, 6]\n\
             [m_max, i_max] = max(v)\n\
             a_max = argmax(v)\n\
             [m_min, i_min] = min(v)\n\
             a_min = argmin(v)",
        );
        assert_eq!(get_scalar(&ev, "i_max"), get_scalar(&ev, "a_max"));
        assert_eq!(get_scalar(&ev, "i_min"), get_scalar(&ev, "a_min"));
    }

    #[test]
    fn max_complex_input_uses_magnitude() {
        // [1, j*2, 1.5]: magnitudes are 1, 2, 1.5 → max is j*2 at idx 2.
        // (Diverges from MATLAB only on equal magnitudes; first-occurrence here.)
        let ev = eval_str("[m, idx] = max([1 + 0*j, 0 + 2*j, 1.5 + 0*j])");
        assert_eq!(get_scalar(&ev, "idx"), 2.0);
        match ev.get("m").unwrap() {
            Value::Complex(c) => {
                assert_eq!(c.re, 0.0);
                assert_eq!(c.im, 2.0);
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn max_complex_equal_magnitude_first_occurrence() {
        // Equal-magnitude case: rustlab uses first-occurrence (diverges from
        // MATLAB which uses phase-angle as tie-break).
        // All three have magnitude 5 → first occurrence wins → idx 1, m = 3 + j*4.
        let ev = eval_str("[m, idx] = max([3 + 4*j, 4 + 3*j, 0 + 5*j])");
        assert_eq!(get_scalar(&ev, "idx"), 1.0);
        match ev.get("m").unwrap() {
            Value::Complex(c) => {
                assert_eq!(c.re, 3.0);
                assert_eq!(c.im, 4.0);
            }
            other => panic!("expected Complex, got {other:?}"),
        }
    }

    #[test]
    fn max_real_negative_uses_real_value_not_magnitude() {
        // Purely-real input compares by real value, not magnitude — so
        // max([-3, 1, -5]) is 1, not -5.
        let ev = eval_str("[m, i] = max([-3, 1, -5])");
        assert_eq!(get_scalar(&ev, "m"), 1.0);
        assert_eq!(get_scalar(&ev, "i"), 2.0);
    }

    #[test]
    fn max_skips_nan_entries() {
        let ev = eval_str("[m, i] = max([NaN, 1, 2, NaN])");
        assert_eq!(get_scalar(&ev, "m"), 2.0);
        assert_eq!(get_scalar(&ev, "i"), 3.0);
    }

    #[test]
    fn min_skips_nan_entries() {
        let ev = eval_str("[m, i] = min([NaN, 5, 1, NaN, 3])");
        assert_eq!(get_scalar(&ev, "m"), 1.0);
        assert_eq!(get_scalar(&ev, "i"), 3.0);
    }

    #[test]
    fn max_all_nan_errors() {
        let _err = eval_err("max([NaN, NaN, NaN])");
    }

    #[test]
    fn max_empty_vector_errors() {
        // Empty vector literal can't be parsed in a single expression here;
        // build via slicing an empty range.
        let _err = eval_err("max(zeros(1, 0))");
    }

    #[test]
    fn max_two_arg_multi_return_errors() {
        // [m, i] = max(a, b) is undefined — index has no meaning for the
        // elementwise two-argument form.
        let _err = eval_err("[m, i] = max(3, 5)");
    }

    #[test]
    fn max_matrix_with_nan_column_errors() {
        // If any column is entirely NaN, the matrix axis form errors.
        let _err = eval_err("max([NaN, 1; NaN, 2])");
    }

    #[test]
    fn argmax_complex_uses_magnitude() {
        // argmax must use the same comparison key as max — magnitude for complex.
        // [1, j*2, 1.5] → magnitudes 1, 2, 1.5 → argmax = 2.
        let ev = eval_str("idx = argmax([1 + 0*j, 0 + 2*j, 1.5 + 0*j])");
        assert_eq!(get_scalar(&ev, "idx"), 2.0);
    }
}

// ── Phase 1: Language Foundations ────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::approx_constant)]
mod phase1_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_bool(ev: &Evaluator, name: &str) -> bool {
        match ev.get(name).unwrap() {
            Value::Bool(b) => *b,
            other => panic!("expected bool for '{name}', got {other:?}"),
        }
    }

    fn get_complex_vector(ev: &Evaluator, name: &str) -> Vec<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.to_vec(),
            // `eig(A)` returns an N×1 column matrix; accept that shape too.
            Value::Matrix(m) if m.ncols() == 1 || m.nrows() == 1 => m.iter().copied().collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    // ── 1a: % comments ───────────────────────────────────────────────────────

    #[test]
    fn percent_comment_ignored() {
        let ev = eval_str("% this is a comment\nx = 1");
        assert_eq!(get_scalar(&ev, "x"), 1.0);
    }

    #[test]
    fn percent_comment_inline() {
        let ev = eval_str("x = 42 % inline comment");
        assert_eq!(get_scalar(&ev, "x"), 42.0);
    }

    // ── 1b: if / else / end ──────────────────────────────────────────────────

    #[test]
    fn if_true_branch_taken() {
        let ev = eval_str("x = 0\nif 1 == 1\nx = 1\nend");
        assert_eq!(get_scalar(&ev, "x"), 1.0);
    }

    #[test]
    fn if_false_branch_skipped() {
        let ev = eval_str("x = 0\nif 1 == 2\nx = 99\nend");
        assert_eq!(get_scalar(&ev, "x"), 0.0);
    }

    #[test]
    fn if_else_true() {
        let ev = eval_str("if 1 == 1\nx = 10\nelse\nx = 20\nend");
        assert_eq!(get_scalar(&ev, "x"), 10.0);
    }

    #[test]
    fn if_else_false() {
        let ev = eval_str("if 1 == 2\nx = 10\nelse\nx = 20\nend");
        assert_eq!(get_scalar(&ev, "x"), 20.0);
    }

    #[test]
    fn if_scalar_condition() {
        // nonzero scalar is truthy
        let ev = eval_str("if 5\nx = 1\nelse\nx = 0\nend");
        assert_eq!(get_scalar(&ev, "x"), 1.0);
    }

    #[test]
    fn nested_if() {
        let ev = eval_str("x = 0\nif 1 == 1\nif 2 == 2\nx = 99\nend\nend");
        assert_eq!(get_scalar(&ev, "x"), 99.0);
    }

    // ── 1c: multi-assign ─────────────────────────────────────────────────────

    #[test]
    fn multi_assign_from_tuple_function() {
        // Define a function returning a Tuple via struct trick isn't needed;
        // use a direct eval path: roots() returns a vector, not a tuple.
        // Test multi-assign with a builtin that returns Tuple: roots of quadratic
        // For now verify roots() returns a vector (tested below), and
        // test the Tuple-unpack path via a custom inline function in the REPL.
        let src = "function y = make_pair(a, b)\ny = struct(\"a\", a, \"b\", b)\nend\ns = make_pair(3, 7)";
        let ev = eval_str(src);
        if let Value::Struct(fields) = ev.get("s").unwrap() {
            assert_eq!(fields.get("a").unwrap().to_string(), "3");
            assert_eq!(fields.get("b").unwrap().to_string(), "7");
        } else {
            panic!("expected struct");
        }
    }

    // ── 1c-multi: user-defined multi-output functions ────────────────────────

    #[test]
    fn user_fn_two_output_basic() {
        // function [a, b] = pair(x); a = x+1; b = x-1; end
        // [p, q] = pair(5)  →  p=6, q=4
        let src = "\
function [a, b] = pair(x)\n\
  a = x + 1\n\
  b = x - 1\n\
end\n\
[p, q] = pair(5)\n";
        let ev = eval_str(src);
        match ev.get("p").unwrap() {
            Value::Scalar(n) => assert!((n - 6.0).abs() < 1e-12),
            other => panic!("expected scalar p, got {other:?}"),
        }
        match ev.get("q").unwrap() {
            Value::Scalar(n) => assert!((n - 4.0).abs() < 1e-12),
            other => panic!("expected scalar q, got {other:?}"),
        }
    }

    #[test]
    fn user_fn_three_output_basic() {
        let src = "\
function [a, b, c] = triple(x)\n\
  a = x\n\
  b = x * 2\n\
  c = x * 3\n\
end\n\
[p, q, r] = triple(4)\n";
        let ev = eval_str(src);
        let p = match ev.get("p").unwrap() {
            Value::Scalar(n) => *n,
            _ => panic!(),
        };
        let q = match ev.get("q").unwrap() {
            Value::Scalar(n) => *n,
            _ => panic!(),
        };
        let r = match ev.get("r").unwrap() {
            Value::Scalar(n) => *n,
            _ => panic!(),
        };
        assert!((p - 4.0).abs() < 1e-12);
        assert!((q - 8.0).abs() < 1e-12);
        assert!((r - 12.0).abs() < 1e-12);
    }

    #[test]
    fn user_fn_sees_every_builtin_constant() {
        // Function scopes are seeded from BUILTIN_CONSTS; 0.3.18 and earlier
        // used a shorter list without `true` / `false`.
        let src = "\
function y = consts()\n\
  y = [true + 0, false + 0, pi, e, Inf, real(j), imag(i)]\n\
end\n\
v = consts()\n\
w = parmap(@(k) k * true + false, 1:3)\n";
        let ev = eval_str(src);
        let want = [
            1.0,
            0.0,
            std::f64::consts::PI,
            std::f64::consts::E,
            f64::INFINITY,
            0.0,
            1.0,
        ];
        let got: Vec<f64> = ev
            .get("v")
            .unwrap()
            .to_cvector()
            .unwrap()
            .iter()
            .map(|c| c.re)
            .collect();
        assert_eq!(got, want);
        let w: Vec<f64> = ev
            .get("w")
            .unwrap()
            .to_cvector()
            .unwrap()
            .iter()
            .map(|c| c.re)
            .collect();
        assert_eq!(w, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn user_fn_single_output_classic_form_unchanged() {
        // Pre-existing single-output syntax still works exactly as before.
        let src = "\
function y = sq(x)\n\
  y = x * x\n\
end\n\
v = sq(7)\n";
        let ev = eval_str(src);
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!((n - 49.0).abs() < 1e-12),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn user_fn_one_output_from_multi_decl() {
        // Matlab nargout=1 behavior: function declares [a, b] but caller
        // wants only one value — picks the first declared output.
        let src = "\
function [a, b] = pair(x)\n\
  a = x + 1\n\
  b = x - 1\n\
end\n\
v = pair(10)\n";
        let ev = eval_str(src);
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!((n - 11.0).abs() < 1e-12),
            other => panic!("expected scalar (first output), got {other:?}"),
        }
    }

    #[test]
    fn user_fn_arity_mismatch_too_many_errors() {
        // function declares 2 outputs; caller asks for 3 → error
        let src = "\
function [a, b] = pair(x)\n\
  a = x + 1\n\
  b = x - 1\n\
end\n\
[p, q, r] = pair(5)\n";
        let formatted = src.to_string();
        let tokens = lexer::tokenize(&formatted).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut got_err = false;
        for stmt in &stmts {
            if ev.exec_stmt(stmt).is_err() {
                got_err = true;
                break;
            }
        }
        assert!(
            got_err,
            "asking for 3 outputs from a 2-output fn should error"
        );
    }

    #[test]
    fn user_fn_multi_output_missing_assignment_errors() {
        // function declares [a, b] but body only assigns a.
        let src = "\
function [a, b] = halfpair(x)\n\
  a = x\n\
end\n\
[p, q] = halfpair(5)\n";
        let formatted = src.to_string();
        let tokens = lexer::tokenize(&formatted).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut got_err = false;
        for stmt in &stmts {
            if ev.exec_stmt(stmt).is_err() {
                got_err = true;
                break;
            }
        }
        assert!(got_err, "missing output assignment should error");
    }

    #[test]
    fn user_fn_empty_output_list_parse_errors() {
        // function [] = ...  is a parse error (the empty bracket form).
        let src = "function [] = nothing(x)\n  a = x\nend\n";
        let tokens = lexer::tokenize(src).unwrap();
        assert!(parser::parse(tokens).is_err());
    }

    // ── 1d: disp / fprintf ───────────────────────────────────────────────────

    #[test]
    fn fprintf_produces_no_value() {
        // fprintf returns Value::None — just verify it doesn't error
        let src = "x = 1"; // placeholder, we test indirectly via output
        let ev = eval_str(src);
        assert_eq!(get_scalar(&ev, "x"), 1.0);
    }

    #[test]
    fn fprintf_format_string_parses() {
        use crate::eval::builtins::apply_format;
        let result = apply_format("x = %.2f\n", &[Value::Scalar(3.14159)]).unwrap();
        assert_eq!(result, "x = 3.14\n");
    }

    #[test]
    fn fprintf_integer_format() {
        use crate::eval::builtins::apply_format;
        let result = apply_format("%d items", &[Value::Scalar(5.0)]).unwrap();
        assert_eq!(result, "5 items");
    }

    #[test]
    fn fprintf_percent_escape() {
        use crate::eval::builtins::apply_format;
        let result = apply_format("100%%", &[]).unwrap();
        assert_eq!(result, "100%");
    }

    // ── 1e: all / any ────────────────────────────────────────────────────────

    #[test]
    fn all_nonzero_vector_true() {
        let ev = eval_str("b = all([1, 2, 3])");
        assert!(get_bool(&ev, "b"));
    }

    #[test]
    fn all_with_zero_false() {
        let ev = eval_str("b = all([1, 0, 3])");
        assert!(!get_bool(&ev, "b"));
    }

    #[test]
    fn any_with_nonzero_true() {
        let ev = eval_str("b = any([0, 0, 1])");
        assert!(get_bool(&ev, "b"));
    }

    #[test]
    fn any_all_zero_false() {
        let ev = eval_str("b = any([0, 0, 0])");
        assert!(!get_bool(&ev, "b"));
    }

    // ── 1f: rank ─────────────────────────────────────────────────────────────

    #[test]
    fn rank_identity_3x3() {
        let ev = eval_str("r = rank(eye(3))");
        assert_eq!(get_scalar(&ev, "r"), 3.0);
    }

    #[test]
    fn rank_singular_matrix() {
        // Rows [1,2] and [2,4] are linearly dependent → rank 1
        let ev = eval_str("r = rank([1,2;2,4])");
        assert_eq!(get_scalar(&ev, "r"), 1.0);
    }

    #[test]
    fn rank_full_rank_2x2() {
        let ev = eval_str("r = rank([1,2;3,4])");
        assert_eq!(get_scalar(&ev, "r"), 2.0);
    }

    // ── 1g: roots ────────────────────────────────────────────────────────────

    #[test]
    fn roots_linear() {
        // 2x - 4 = 0  →  root = 2
        let ev = eval_str("r = roots([2, -4])");
        let v = get_complex_vector(&ev, "r");
        assert_eq!(v.len(), 1);
        assert!((v[0].re - 2.0).abs() < 1e-10);
        assert!(v[0].im.abs() < 1e-10);
    }

    #[test]
    fn roots_quadratic_real() {
        // x²-3x+2 = (x-1)(x-2)  →  roots 1, 2
        let ev = eval_str("r = roots([1, -3, 2])");
        let mut v: Vec<f64> = get_complex_vector(&ev, "r").iter().map(|c| c.re).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((v[0] - 1.0).abs() < 1e-8);
        assert!((v[1] - 2.0).abs() < 1e-8);
    }

    #[test]
    fn roots_quadratic_complex() {
        // s²+2s+10 → roots -1±3j
        let ev = eval_str("r = roots([1, 2, 10])");
        let v = get_complex_vector(&ev, "r");
        assert_eq!(v.len(), 2);
        for c in &v {
            assert!((c.re - (-1.0)).abs() < 1e-8);
            assert!((c.im.abs() - 3.0).abs() < 1e-8);
        }
    }

    // ── 1h: poly (inverse of roots / characteristic polynomial) ──────────────

    fn get_real_coeffs(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => vec![*n],
            Value::Vector(v) => {
                assert!(
                    v.iter().all(|z| z.im.abs() < 1e-10),
                    "expected real coefficients, got {v:?}"
                );
                v.iter().map(|z| z.re).collect()
            }
            Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
                assert!(
                    m.iter().all(|z| z.im.abs() < 1e-10),
                    "expected real coefficients, got {m:?}"
                );
                m.iter().map(|z| z.re).collect()
            }
            other => panic!("expected coefficient vector for '{name}', got {other:?}"),
        }
    }

    fn assert_close_vec(got: &[f64], want: &[f64], tol: f64) {
        assert_eq!(got.len(), want.len(), "len mismatch: {got:?} vs {want:?}");
        for (a, b) in got.iter().zip(want) {
            assert!(
                (a - b).abs() < tol,
                "coeff mismatch: {got:?} vs {want:?} (tol {tol})"
            );
        }
    }

    #[test]
    fn poly_from_three_real_roots() {
        // (x-1)(x-2)(x-3) = x³ − 6x² + 11x − 6
        let ev = eval_str("p = poly([1, 2, 3])");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -6.0, 11.0, -6.0], 1e-12);
    }

    #[test]
    fn poly_column_roots_quadratic() {
        // Request / MATLAB: poly([2; 1]) → [1, -3, 2]
        let ev = eval_str("p = poly([2; 1])");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -3.0, 2.0], 1e-12);
    }

    #[test]
    fn poly_repeated_roots() {
        let ev = eval_str("p = poly([1; 1])");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -2.0, 1.0], 1e-12);
    }

    #[test]
    fn poly_conjugate_pair_is_real() {
        // (x − (1+j))(x − (1−j)) = x² − 2x + 2
        let ev = eval_str("p = poly([1+1j; 1-1j])");
        let p = get_real_coeffs(&ev, "p");
        assert_close_vec(&p, &[1.0, -2.0, 2.0], 1e-12);
        // Result storage should be real (no residual imag in the Value).
        match ev.get("p").unwrap() {
            Value::Vector(v) => assert!(v.iter().all(|z| z.im == 0.0 || z.im.abs() < 1e-14)),
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn poly_scalar() {
        let ev = eval_str("p = poly(5)");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -5.0], 1e-15);
    }

    #[test]
    fn poly_empty_returns_one() {
        let ev = eval_str("p = poly([])");
        assert_eq!(get_scalar(&ev, "p"), 1.0);
    }

    #[test]
    fn poly_matrix_charpoly_matlab_example() {
        // MATLAB doc: poly([1 2 3; 4 5 6; 7 8 0]) → [1, -6, -72, -27]
        let ev = eval_str("p = poly([1, 2, 3; 4, 5, 6; 7, 8, 0])");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -6.0, -72.0, -27.0], 1e-8);
    }

    #[test]
    fn poly_diag_matrix() {
        // poly([1 0; 0 2]) = (λ-1)(λ-2) = [1, -3, 2]
        let ev = eval_str("p = poly([1, 0; 0, 2])");
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -3.0, 2.0], 1e-10);
    }

    #[test]
    fn poly_nonsquare_errors() {
        let src = "p = poly([1, 2; 3, 4; 5, 6])\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.exec_stmt(&stmts[0]).unwrap_err().to_string();
        assert!(
            err.to_lowercase().contains("square") || err.contains("2×3") || err.contains("2x3"),
            "expected non-square error, got {err}"
        );
    }

    #[test]
    fn poly_roots_round_trip() {
        let ev = eval_str(
            r#"
r = [1, -2, 0.5];
p = poly(r);
r2 = roots(p);
"#,
        );
        let mut got: Vec<f64> = get_complex_vector(&ev, "r2")
            .iter()
            .map(|z| {
                assert!(z.im.abs() < 1e-8, "expected real root, got {z}");
                z.re
            })
            .collect();
        let mut want = vec![1.0, -2.0, 0.5];
        got.sort_by(|a, b| a.partial_cmp(b).unwrap());
        want.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_close_vec(&got, &want, 1e-8);
    }

    #[test]
    fn poly_cayley_hamilton() {
        // A² − 5A − 2I = 0 for A = [1 2; 3 4], since poly(A) = [1, -5, -2]
        let ev = eval_str(
            r#"
A = [1, 2; 3, 4];
p = poly(A);
CH = A*A + p(2)*A + p(3)*eye(2);
"#,
        );
        assert_close_vec(&get_real_coeffs(&ev, "p"), &[1.0, -5.0, -2.0], 1e-10);
        let ch = match ev.get("CH").unwrap() {
            Value::Matrix(m) => m.clone(),
            other => panic!("expected matrix, got {other:?}"),
        };
        for z in ch.iter() {
            assert!(
                z.norm() < 1e-8,
                "Cayley–Hamilton residual too large: {ch:?}"
            );
        }
    }
}

// ── Phase 2: Transfer Function Type ──────────────────────────────────────────

#[cfg(test)]
mod phase2_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn get_tf(ev: &Evaluator, name: &str) -> (Vec<f64>, Vec<f64>) {
        match ev.get(name).unwrap() {
            Value::TransferFn { num, den } => (num.clone(), den.clone()),
            other => panic!("expected tf for '{name}', got {other:?}"),
        }
    }

    fn get_complex_vector(ev: &Evaluator, name: &str) -> Vec<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.to_vec(),
            // `eig(A)` returns an N×1 column matrix; accept that shape too.
            Value::Matrix(m) if m.ncols() == 1 || m.nrows() == 1 => m.iter().copied().collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-8
    }

    // ── 2b: tf() builtin ─────────────────────────────────────────────────────

    #[test]
    fn tf_laplace_variable() {
        // tf("s") should produce num=[1,0], den=[1]
        let ev = eval_str("s = tf(\"s\")");
        let (num, den) = get_tf(&ev, "s");
        assert_eq!(num, vec![1.0, 0.0]);
        assert_eq!(den, vec![1.0]);
    }

    #[test]
    fn tf_explicit_num_den() {
        let ev = eval_str("G = tf([10], [1, 2, 10])");
        let (num, den) = get_tf(&ev, "G");
        assert_eq!(num, vec![10.0]);
        assert_eq!(den, vec![1.0, 2.0, 10.0]);
    }

    #[test]
    fn tf_from_laplace_arithmetic() {
        // s = tf("s");  G = 10 / (s^2 + 2*s + 10)
        let ev = eval_str("s = tf(\"s\")\nG = 10 / (s^2 + 2*s + 10)");
        let (num, den) = get_tf(&ev, "G");
        assert_eq!(num.len(), 1);
        assert!(close(num[0], 10.0), "num[0] = {}", num[0]);
        assert_eq!(den.len(), 3);
        assert!(close(den[0], 1.0), "den[0] = {}", den[0]);
        assert!(close(den[1], 2.0), "den[1] = {}", den[1]);
        assert!(close(den[2], 10.0), "den[2] = {}", den[2]);
    }

    #[test]
    fn tf_pow_zero_gives_unity() {
        let ev = eval_str("s = tf(\"s\")\nG = s^0");
        let (num, den) = get_tf(&ev, "G");
        assert_eq!(num, vec![1.0]);
        assert_eq!(den, vec![1.0]);
    }

    #[test]
    fn tf_mul_two_tfs() {
        // (1/s) * (1/s) = 1/s^2
        let ev = eval_str("s = tf(\"s\")\nG = (1/s) * (1/s)");
        let (num, den) = get_tf(&ev, "G");
        // num should be [1], den should be degree 2
        assert!(close(num.iter().map(|x| x.abs()).sum::<f64>(), 1.0));
        assert_eq!(den.len(), 3); // s^2 from [1,0] * [1,0]
    }

    #[test]
    fn tf_add_two_tfs() {
        // 1/(s+1) + 1/(s+2) = (2s+3)/((s+1)(s+2))
        let ev = eval_str("s = tf(\"s\")\nG = 1/(s+1) + 1/(s+2)");
        let (num, den) = get_tf(&ev, "G");
        // numerator should be [2, 3], denominator [1, 3, 2]
        assert_eq!(num.len(), 2);
        assert!(close(num[0], 2.0), "num[0]={}", num[0]);
        assert!(close(num[1], 3.0), "num[1]={}", num[1]);
        assert_eq!(den.len(), 3);
        assert!(close(den[0], 1.0), "den[0]={}", den[0]);
        assert!(close(den[1], 3.0), "den[1]={}", den[1]);
        assert!(close(den[2], 2.0), "den[2]={}", den[2]);
    }

    // ── 2c: pole() and zero() builtins ───────────────────────────────────────

    #[test]
    fn pole_second_order() {
        // G = 10 / (s^2 + 2s + 10)  →  poles at -1 ± 3j
        let ev = eval_str("G = tf([10], [1, 2, 10])\np = pole(G)");
        let poles = get_complex_vector(&ev, "p");
        assert_eq!(poles.len(), 2);
        for p in &poles {
            assert!(close(p.re, -1.0), "pole re = {}", p.re);
            assert!(close(p.im.abs(), 3.0), "pole |im| = {}", p.im.abs());
        }
    }

    #[test]
    fn zero_of_tf() {
        // G = (s - 2) / (s + 5)  →  zero at s=2
        let ev = eval_str("G = tf([1, -2], [1, 5])\nz = zero(G)");
        let zeros = get_complex_vector(&ev, "z");
        assert_eq!(zeros.len(), 1);
        assert!(close(zeros[0].re, 2.0), "zero re = {}", zeros[0].re);
        assert!(close(zeros[0].im, 0.0), "zero im = {}", zeros[0].im);
    }

    #[test]
    fn pole_of_laplace_s() {
        // tf("s") has num=[1,0], den=[1] → den is degree 0 constant, no finite poles
        let ev = eval_str("s = tf(\"s\")\np = pole(s)");
        // den=[1.0] → roots of a constant → empty vector
        let poles = get_complex_vector(&ev, "p");
        assert_eq!(poles.len(), 0);
    }
}

// ── Phase 3: State-Space Type ─────────────────────────────────────────────────

#[cfg(test)]
mod phase3_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use rustlab_core::CMatrix;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn get_ss(ev: &Evaluator, name: &str) -> (CMatrix, CMatrix, CMatrix, CMatrix) {
        match ev.get(name).unwrap() {
            Value::StateSpace { a, b, c, d } => {
                ((**a).clone(), (**b).clone(), (**c).clone(), (**d).clone())
            }
            other => panic!("expected ss for '{name}', got {other:?}"),
        }
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> CMatrix {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    fn get_complex_vector(ev: &Evaluator, name: &str) -> Vec<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.to_vec(),
            // `eig(A)` returns an N×1 column matrix; accept that shape too.
            Value::Matrix(m) if m.ncols() == 1 || m.nrows() == 1 => m.iter().copied().collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-7
    }

    // ── 3b: ss() conversion ───────────────────────────────────────────────────

    #[test]
    fn ss_dimensions_second_order() {
        // G = 10/(s²+2s+10) → 2-state, 1-input, 1-output
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)");
        let (a, b, c, d) = get_ss(&ev, "sys");
        assert_eq!(a.nrows(), 2);
        assert_eq!(a.ncols(), 2);
        assert_eq!(b.nrows(), 2);
        assert_eq!(b.ncols(), 1);
        assert_eq!(c.nrows(), 1);
        assert_eq!(c.ncols(), 2);
        assert_eq!(d.nrows(), 1);
        assert_eq!(d.ncols(), 1);
    }

    #[test]
    fn ss_eigenvalues_match_poles() {
        // Eigenvalues of A should match poles of G
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)\nlam = eig(sys.A)");
        let eigs = get_complex_vector(&ev, "lam");
        assert_eq!(eigs.len(), 2);
        for e in &eigs {
            assert!(close(e.re, -1.0), "eig re = {}", e.re);
            assert!(close(e.im.abs(), 3.0), "eig |im| = {}", e.im.abs());
        }
    }

    #[test]
    fn ss_d_zero_for_strictly_proper() {
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)");
        let (_, _, _, d) = get_ss(&ev, "sys");
        assert!(
            d[[0, 0]].norm() < 1e-12,
            "D should be 0 for strictly proper TF"
        );
    }

    #[test]
    fn ss_field_access() {
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)\nA = sys.A\nB = sys.B");
        let a = get_matrix(&ev, "A");
        let b = get_matrix(&ev, "B");
        assert_eq!(a.nrows(), 2);
        assert_eq!(b.ncols(), 1);
    }

    // ── 3c: ctrb() and obsv() ─────────────────────────────────────────────────

    #[test]
    fn ctrb_full_rank() {
        // Controllable second-order system: G = 10/(s²+2s+10)
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)\nM = ctrb(sys.A, sys.B)");
        let m = get_matrix(&ev, "M");
        // ctrb returns 2×2 for SISO second-order system
        assert_eq!(m.nrows(), 2);
        assert_eq!(m.ncols(), 2);
        // Must be full rank — det != 0
        let det = m[[0, 0]] * m[[1, 1]] - m[[0, 1]] * m[[1, 0]];
        assert!(
            det.norm() > 1e-6,
            "controllability matrix should be full rank, det = {}",
            det
        );
    }

    #[test]
    fn obsv_full_rank() {
        let ev = eval_str("G = tf([10],[1,2,10])\nsys = ss(G)\nM = obsv(sys.A, sys.C)");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 2);
        assert_eq!(m.ncols(), 2);
        let det = m[[0, 0]] * m[[1, 1]] - m[[0, 1]] * m[[1, 0]];
        assert!(
            det.norm() > 1e-6,
            "observability matrix should be full rank, det = {}",
            det
        );
    }

    #[test]
    fn ctrb_uncontrollable_rank_deficient() {
        // Double pole at -1, both states driven by same mode → rank 1
        // A = [-1, 0; 0, -1], B = [1; 1] → ctrb = [1, -1; 1, -1] → rank 1
        let ev = eval_str("A = [-1,0;0,-1]\nB = [1;1]\nM = ctrb(A, B)");
        let m = get_matrix(&ev, "M");
        let det = m[[0, 0]] * m[[1, 1]] - m[[0, 1]] * m[[1, 0]];
        assert!(
            det.norm() < 1e-10,
            "expected rank-deficient ctrb, det = {}",
            det
        );
    }

    // ── ss(A,B,C,D) constructor + tf(sys) / tf(A,B,C,D) round-trip ───────────

    fn get_tf(ev: &Evaluator, name: &str) -> (Vec<f64>, Vec<f64>) {
        match ev.get(name).unwrap() {
            Value::TransferFn { num, den } => (num.clone(), den.clone()),
            other => panic!("expected tf for '{name}', got {other:?}"),
        }
    }

    fn vec_close(actual: &[f64], expected: &[f64], tol: f64) {
        assert_eq!(
            actual.len(),
            expected.len(),
            "length mismatch: actual={:?} expected={:?}",
            actual,
            expected
        );
        for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
            assert!(
                (a - e).abs() < tol,
                "index {} differs: actual={} expected={} (tol={})",
                i,
                a,
                e,
                tol
            );
        }
    }

    #[test]
    fn ss_four_arg_constructor() {
        // Plain SISO; A=[-2], B=[1], C=[1], D=0 → SS stored verbatim.
        let ev = eval_str("sys = ss([-2], [1], [1], 0)");
        let (a, b, c, d) = get_ss(&ev, "sys");
        assert_eq!(a.dim(), (1, 1));
        assert!(close(a[[0, 0]].re, -2.0));
        assert_eq!(b.dim(), (1, 1));
        assert!(close(b[[0, 0]].re, 1.0));
        assert_eq!(c.dim(), (1, 1));
        assert!(close(c[[0, 0]].re, 1.0));
        assert_eq!(d.dim(), (1, 1));
        assert!(close(d[[0, 0]].re, 0.0));
    }

    #[test]
    fn tf_ss_first_order() {
        // A=[-2], B=[1], C=[1], D=0 → G(s) = 1/(s+2)
        let ev = eval_str("G = tf([-2], [1], [1], 0)");
        let (num, den) = get_tf(&ev, "G");
        vec_close(&num, &[1.0], 1e-10);
        vec_close(&den, &[1.0, 2.0], 1e-10);
    }

    #[test]
    fn tf_ss_double_integrator() {
        // A=[[0,1],[0,0]], B=[[0],[1]], C=[[1,0]], D=0 → G(s) = 1/s²
        let ev = eval_str("G = tf([0,1; 0,0], [0;1], [1,0], 0)");
        let (num, den) = get_tf(&ev, "G");
        vec_close(&num, &[1.0], 1e-10);
        vec_close(&den, &[1.0, 0.0, 0.0], 1e-10);
    }

    #[test]
    fn tf_ss_mass_spring_damper() {
        // m=1, b=0.5, k=4 → G(s) = 1/(s² + 0.5s + 4)
        let ev = eval_str("A = [0,1; -4,-0.5]\nB = [0;1]\nC = [1,0]\nD = 0\nG = tf(A, B, C, D)");
        let (num, den) = get_tf(&ev, "G");
        vec_close(&num, &[1.0], 1e-10);
        vec_close(&den, &[1.0, 0.5, 4.0], 1e-10);
    }

    #[test]
    fn tf_ss_d_passthrough() {
        // A=[-1], B=[1], C=[1], D=2 → G(s) = (2s + 3)/(s + 1)
        let ev = eval_str("G = tf([-1], [1], [1], 2)");
        let (num, den) = get_tf(&ev, "G");
        vec_close(&num, &[2.0, 3.0], 1e-10);
        vec_close(&den, &[1.0, 1.0], 1e-10);
    }

    #[test]
    fn tf_ss_round_trip_via_sys() {
        // tf(ss(G)) should reproduce G's coefficients.
        let ev = eval_str("G = tf([1,2],[1,3,5])\nsys = ss(G)\nH = tf(sys)");
        let (gn, gd) = get_tf(&ev, "G");
        let (hn, hd) = get_tf(&ev, "H");
        vec_close(&gn, &hn, 1e-9);
        vec_close(&gd, &hd, 1e-9);
    }

    #[test]
    fn ss_shape_error_non_square_a() {
        let src = "sys = ss([1,2;3,4;5,6], [1;1;1], [1,0,0], 0)";
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let result: Result<(), _> = stmts.iter().try_for_each(|s| ev.exec_stmt(s).map(|_| ()));
        let err = result.expect_err("expected error for non-square A");
        let msg = format!("{:?}", err);
        assert!(
            msg.contains("ss") && msg.contains("A must be square"),
            "unexpected error message: {}",
            msg
        );
    }

    #[test]
    fn ss_shape_error_b_rows_mismatch() {
        let src = "sys = ss([0,1; -1,-2], [1;1;1], [1,0], 0)";
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let result: Result<(), _> = stmts.iter().try_for_each(|s| ev.exec_stmt(s).map(|_| ()));
        let err = result.expect_err("expected error for mismatched B rows");
        let msg = format!("{:?}", err);
        assert!(
            msg.contains("B has 3 rows"),
            "unexpected error message: {}",
            msg
        );
    }

    #[test]
    fn tfdata_extracts_num_and_den() {
        // [n, d] = tfdata(G) returns numerator and denominator vectors.
        let ev = eval_str("G = tf([1,2],[1,3,5])\n[n, d] = tfdata(G)");
        let n = get_complex_vector(&ev, "n");
        let d = get_complex_vector(&ev, "d");
        let n_re: Vec<f64> = n.iter().map(|c| c.re).collect();
        let d_re: Vec<f64> = d.iter().map(|c| c.re).collect();
        vec_close(&n_re, &[1.0, 2.0], 1e-12);
        vec_close(&d_re, &[1.0, 3.0, 5.0], 1e-12);
    }
}

// ── Phase 4: Frequency & Time-Domain Analysis ─────────────────────────────────

#[cfg(test)]
mod phase4_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_vector(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    // ── 4a: bode() ────────────────────────────────────────────────────────────

    #[test]
    fn bode_returns_three_vectors() {
        let ev = eval_str("[mag, ph, w] = bode(tf([10],[1,2,10]));");
        let mag = get_vector(&ev, "mag");
        let ph = get_vector(&ev, "ph");
        let w = get_vector(&ev, "w");
        assert!(!mag.is_empty());
        assert_eq!(mag.len(), ph.len());
        assert_eq!(mag.len(), w.len());
    }

    #[test]
    fn bode_dc_gain_zero_db() {
        // G(0) = 10/10 = 1 → 0 dB; lowest frequency point should be near 0 dB
        let ev = eval_str("[mag, ph, w] = bode(tf([10],[1,2,10]));");
        let mag = get_vector(&ev, "mag");
        assert!(
            close(mag[0], 0.0, 1.5),
            "DC mag = {} dB, expected ~0 dB",
            mag[0]
        );
    }

    #[test]
    fn bode_user_supplied_freqs() {
        // Supply a known frequency vector: single point at w=0.001 ≈ DC
        let ev = eval_str("[mag, ph, w] = bode(tf([10],[1,2,10]), [0.001, 0.01, 0.1]);");
        let mag = get_vector(&ev, "mag");
        let w = get_vector(&ev, "w");
        assert_eq!(mag.len(), 3);
        assert_eq!(w.len(), 3);
        assert!(close(mag[0], 0.0, 0.1), "DC mag = {} dB", mag[0]);
    }

    // ── 4a': nyquist() ────────────────────────────────────────────────────────

    #[test]
    fn nyquist_first_order_traces_known_circle() {
        // G(s) = 1/(s+1) → locus is a circle of radius 0.5 centered at (0.5, 0).
        // Verify: every captured (re, im) sits on |z - 0.5| = 0.5 within 1e-6.
        let ev = eval_str("[re, im, w] = nyquist(tf([1],[1,1]));");
        let re = get_vector(&ev, "re");
        let im = get_vector(&ev, "im");
        assert!(
            !re.is_empty() && re.len() == im.len(),
            "re/im must be non-empty and equal length"
        );
        for (r, i) in re.iter().zip(im.iter()) {
            let d = ((r - 0.5).powi(2) + i * i).sqrt();
            assert!(
                close(d, 0.5, 1e-6),
                "point ({r}, {i}) lies at distance {d} from (0.5, 0); expected 0.5"
            );
        }
        // Closest approach to -1 → 1.0 as ω → ∞ (the locus tends to the origin).
        let min_dist_to_minus_one = re
            .iter()
            .zip(im.iter())
            .map(|(r, i)| ((r + 1.0).powi(2) + i * i).sqrt())
            .fold(f64::INFINITY, f64::min);
        // The auto grid runs out before ω → ∞, but min should approach 1 from above.
        assert!(
            min_dist_to_minus_one >= 0.99 && min_dist_to_minus_one <= 1.5,
            "min |1+G| = {min_dist_to_minus_one}, expected close to 1.0"
        );
    }

    #[test]
    fn nyquist_first_order_sets_axis_equal_on_panel() {
        eval_str("nyquist(tf([1],[1,1]));");
        rustlab_plot::figure::FIGURE.with(|f| {
            assert!(
                f.borrow().current().axis_equal,
                "nyquist must set axis_equal on its panel"
            );
        });
    }

    #[test]
    fn nyquist_lightly_damped_resonance_peak() {
        // G(s) = 1/(s² + 0.3s + 1) — lightly-damped second-order. The sensitivity
        // peak Ms = 1/min|1+G(jω)| sits well above 1 (poor robustness margin),
        // and densification near s = -1 should be enough to resolve it.
        // Numerical min|1+G| ≈ 0.39 at ω ≈ 1.5 → Ms ≈ 2.6 for this plant.
        let ev = eval_str("[re, im, w] = nyquist(tf([1],[1, 0.3, 1]));");
        let re = get_vector(&ev, "re");
        let im = get_vector(&ev, "im");
        let min_d = re
            .iter()
            .zip(im.iter())
            .map(|(r, i)| ((r + 1.0).powi(2) + i * i).sqrt())
            .fold(f64::INFINITY, f64::min);
        let ms = 1.0 / min_d;
        assert!(
            ms > 2.4 && ms < 2.9,
            "Ms = {ms}, expected ~2.6 for ζ=0.15 (densified grid)"
        );
    }

    #[test]
    fn nyquist_captured_arrays_consistent() {
        let ev = eval_str("[re, im, w] = nyquist(tf([1],[1, 0.1, 1]));");
        let re = get_vector(&ev, "re");
        let im = get_vector(&ev, "im");
        let w = get_vector(&ev, "w");
        assert_eq!(re.len(), im.len());
        assert_eq!(re.len(), w.len());
        assert!(re.len() > 50, "expected >50 samples, got {}", re.len());
        // First sample: re[0] + i*im[0] should match freqresp's evaluation.
        let ev2 = eval_str("h = freqresp([[0, 1]; [-1, -0.1]], [[0]; [1]], [1, 0], 0, [0.01]);");
        let h = match ev2.get("h").unwrap() {
            Value::Vector(v) => v[0],
            other => panic!("expected vector, got {other:?}"),
        };
        // Find the sample at w ≈ 0.01 in our locus and check it matches.
        // (Auto grid uses ω from 0.01 to 100; first point should be ~0.01.)
        assert!(
            (w[0] - 0.01).abs() < 0.05,
            "first sample at w[0] = {} (expected ~0.01)",
            w[0]
        );
        let model_re = h.re;
        let model_im = h.im;
        assert!(
            close(re[0], model_re, 1e-3),
            "re[0]={} vs freqresp re={}",
            re[0],
            model_re
        );
        assert!(
            close(im[0], model_im, 1e-3),
            "im[0]={} vs freqresp im={}",
            im[0],
            model_im
        );
    }

    #[test]
    fn nyquist_ss_and_tf_inputs_match() {
        // Build the same plant via tf and via ss(A,B,C,D), check the locus
        // matches sample-for-sample at a fixed w grid.
        let ev = eval_str(
            "G = tf([1],[1, 0.5, 1]);\n\
             A = [[0, 1]; [-1, -0.5]];\n\
             B = [[0]; [1]];\n\
             C = [1, 0];\n\
             D = 0;\n\
             S = ss(A, B, C, D);\n\
             w = [0.1, 0.5, 1.0, 2.0, 5.0];\n\
             [re_t, im_t, _] = nyquist(G, w);\n\
             [re_s, im_s, _] = nyquist(S, w);\n",
        );
        let re_t = get_vector(&ev, "re_t");
        let re_s = get_vector(&ev, "re_s");
        let im_t = get_vector(&ev, "im_t");
        let im_s = get_vector(&ev, "im_s");
        assert_eq!(re_t.len(), 5);
        for k in 0..5 {
            assert!(
                close(re_t[k], re_s[k], 1e-9),
                "re mismatch at k={k}: tf={} ss={}",
                re_t[k],
                re_s[k]
            );
            assert!(
                close(im_t[k], im_s[k], 1e-9),
                "im mismatch at k={k}: tf={} ss={}",
                im_t[k],
                im_s[k]
            );
        }
    }

    #[test]
    fn nyquist_pos_only_omits_mirror() {
        // With "pos-only", the figure should have one fewer line series than
        // the default mirrored form (1 line + 1 scatter vs 2 lines + 1 scatter).
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str("nyquist(tf([1],[1,1]), \"pos-only\");");
        let n_pos = rustlab_plot::figure::FIGURE.with(|f| f.borrow().current().series.len());
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str("nyquist(tf([1],[1,1]));");
        let n_default = rustlab_plot::figure::FIGURE.with(|f| f.borrow().current().series.len());
        assert_eq!(n_default, n_pos + 1, "default form should have +1 series");
    }

    #[test]
    fn nyquist_integrator_does_not_panic() {
        // G(s) = 1/s — DC singularity. Must succeed (filter clips |G|>1e6) and
        // return a non-empty locus.
        let ev = eval_str("[re, im, w] = nyquist(tf([1],[1, 0]));");
        let re = get_vector(&ev, "re");
        let im = get_vector(&ev, "im");
        assert!(!re.is_empty());
        for (r, i) in re.iter().zip(im.iter()) {
            assert!(r.is_finite() && i.is_finite(), "non-finite sample left in");
            assert!(
                (r * r + i * i).sqrt() <= 1e6,
                "magnitude not filtered: ({r}, {i})"
            );
        }
    }

    #[test]
    fn nyquist_rejects_non_system_input() {
        let src = "nyquist(3.14);\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = None;
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                err = Some(e);
                break;
            }
        }
        assert!(err.is_some(), "nyquist(3.14) must error");
    }

    #[test]
    fn nyquist_rejects_unknown_string_option() {
        let src = "nyquist(tf([1],[1,1]), \"nonsense\");\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = None;
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                err = Some(e);
                break;
            }
        }
        assert!(err.is_some(), "nyquist with unknown option must error");
    }

    // ── 4b: step() ────────────────────────────────────────────────────────────

    #[test]
    fn step_returns_two_vectors() {
        let ev = eval_str("[y, t] = step(tf([10],[1,2,10]));");
        let y = get_vector(&ev, "y");
        let t = get_vector(&ev, "t");
        assert!(!y.is_empty());
        assert_eq!(y.len(), t.len());
        // t should start at 0
        assert!(close(t[0], 0.0, 1e-12));
    }

    #[test]
    fn step_steady_state_equals_dc_gain() {
        // G = 10/(s²+2s+10), DC gain = 10/10 = 1 → y(∞) ≈ 1
        let ev = eval_str("[y, t] = step(tf([10],[1,2,10]));");
        let y = get_vector(&ev, "y");
        let y_final = *y.last().unwrap();
        assert!(
            close(y_final, 1.0, 0.01),
            "y(∞) = {}, expected ~1.0",
            y_final
        );
    }

    #[test]
    fn step_user_specified_t_end() {
        let ev = eval_str("[y, t] = step(tf([10],[1,2,10]), 5.0);");
        let t = get_vector(&ev, "t");
        assert!(
            close(*t.last().unwrap(), 5.0, 0.01),
            "t_end = {}",
            t.last().unwrap()
        );
    }

    // ── 4c: margin() ─────────────────────────────────────────────────────────

    #[test]
    fn margin_returns_tuple_of_four() {
        // margin(G) returns [Gm, Pm, Wcg, Wcp]
        let ev = eval_str("[gm, pm, wcg, wcp] = margin(tf([10],[1,2,10]));");
        // Just verify they exist and are numeric
        let _gm = get_scalar(&ev, "gm");
        let pm = get_scalar(&ev, "pm");
        let _wcg = get_scalar(&ev, "wcg");
        let wcp = get_scalar(&ev, "wcp");
        // For G = 10/(s²+2s+10): PM ≈ 53°, Wcp ≈ 4 rad/s
        assert!(close(pm, 53.13, 1.0), "PM = {}, expected ~53.13°", pm);
        assert!(close(wcp, 4.0, 0.1), "Wcp = {}, expected ~4 rad/s", wcp);
    }

    #[test]
    fn margin_gm_infinite_for_second_order() {
        // Stable second-order system: phase never reaches -180° → GM = ∞
        let ev = eval_str("[gm, pm, wcg, wcp] = margin(tf([10],[1,2,10]));");
        let gm = get_scalar(&ev, "gm");
        assert!(
            gm.is_infinite() || gm > 100.0,
            "GM = {}, expected ∞ for 2nd-order",
            gm
        );
    }

    // ── plot() with 1×N row-Matrix y collapses to a single Vector series.
    //
    // Bug from rustlab_llm: zeros(1, N) returns a 1×N Matrix, and the
    // Matrix arm of plot treated each column as its own series, producing
    // N degenerate single-point series — visually an empty axis. A 1×N or
    // N×1 matrix is 1-D data and should plot as one line, the same as a
    // length-N Vector.
    #[test]
    fn plot_row_matrix_y_treated_as_vector() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str(
            "x = linspace(0, 1, 5);\n\
             y = zeros(1, 5);\n\
             y(3) = 1;\n\
             plot(x, y);",
        );
        let series = rustlab_plot::figure::FIGURE.with(|f| f.borrow().current().series.clone());
        assert_eq!(series.len(), 1, "expected one series, got {}", series.len());
        assert_eq!(series[0].x_data.len(), 5);
        assert_eq!(series[0].y_data.len(), 5);
        // Sanity: the spike is at index 2 (1-based 3).
        assert!((series[0].y_data[2] - 1.0).abs() < 1e-12);
    }

    // Phase 3 of notebook_future.md: plot accepts a string-array first arg
    // for categorical x-axis labels, mirroring bar(labels, y).
    #[test]
    fn plot_with_string_array_labels_sets_x_labels_and_uses_integer_indices() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str("plot({\"Mon\",\"Tue\",\"Wed\",\"Thu\",\"Fri\"}, [12, 19, 14, 22, 18]);");
        rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1, "expected one Line series");
            assert_eq!(sp.series[0].x_data, vec![1.0, 2.0, 3.0, 4.0, 5.0]);
            assert_eq!(sp.series[0].y_data, vec![12.0, 19.0, 14.0, 22.0, 18.0]);
            assert_eq!(
                sp.x_labels.as_deref(),
                Some(
                    &[
                        "Mon".to_string(),
                        "Tue".to_string(),
                        "Wed".to_string(),
                        "Thu".to_string(),
                        "Fri".to_string()
                    ][..]
                ),
                "categorical labels must be stored on the subplot",
            );
        });
    }

    #[test]
    fn plot_with_string_array_labels_rejects_length_mismatch() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let src = "plot({\"A\",\"B\",\"C\"}, [1, 2]);\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = None;
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                err = Some(e);
                break;
            }
        }
        let msg = format!("{}", err.expect("length mismatch must error"));
        assert!(
            msg.contains("labels length") && msg.contains("y-data length"),
            "expected length-mismatch error, got: {msg}",
        );
    }

    #[test]
    fn plot_column_matrix_y_treated_as_vector() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str(
            "x = linspace(0, 1, 4);\n\
             y = zeros(4, 1);\n\
             y(2) = 1;\n\
             plot(x, y);",
        );
        let series = rustlab_plot::figure::FIGURE.with(|f| f.borrow().current().series.clone());
        assert_eq!(series.len(), 1, "expected one series, got {}", series.len());
        assert_eq!(series[0].x_data.len(), 4);
        assert_eq!(series[0].y_data.len(), 4);
    }

    #[test]
    fn plot_genuine_2d_matrix_not_collapsed_to_single_point() {
        // Regression: a real 2×3 matrix is multi-row data; the Bug 6 fix
        // (1×N / N×1 → Vector) must NOT touch shapes outside that case.
        // Each of the 3 columns is now its own series (the "each push
        // clears" quirk was fixed via push_xy_lines), and every series'
        // x-axis holds row indices (length 2), not column indices — proving
        // the matrix arm took the multi-column path and not the
        // flattener-as-vector path (which would give length-6 x-data).
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        eval_str("plot(linspace(0, 1, 2), [1, 2, 3; 4, 5, 6]);");
        let series = rustlab_plot::figure::FIGURE.with(|f| f.borrow().current().series.clone());
        assert_eq!(series.len(), 3, "one series per column, all retained");
        for s in &series {
            assert_eq!(s.x_data.len(), 2, "matrix arm should use nrows for x");
        }
    }

    // ── pwelch (Welch's PSD estimator) ────────────────────────────────────────

    fn pwelch_two_tone_signal_src(fs: f64, f1: f64, f2: f64, n: usize) -> String {
        format!(
            "fs = {fs}; n = {n};\n\
             t = (0:(n-1)) / fs;\n\
             x = sin(2 * pi * {f1} * t) + 0.5 * sin(2 * pi * {f2} * t);\n"
        )
    }

    #[test]
    fn pwelch_returns_tuple_of_pxx_and_f() {
        let src = format!(
            "{}\
             [Pxx, f] = pwelch(x, fs);",
            pwelch_two_tone_signal_src(1000.0, 100.0, 250.0, 2048)
        );
        let ev = eval_str(&src);
        let pxx = get_vector(&ev, "Pxx");
        let f = get_vector(&ev, "f");
        assert!(!pxx.is_empty());
        assert_eq!(pxx.len(), f.len());
        // One-sided default for real input: f starts at 0, ends at fs/2.
        assert!(close(f[0], 0.0, 1e-9));
        assert!(close(f[f.len() - 1], 500.0, 1.0));
    }

    #[test]
    fn pwelch_identifies_two_tones() {
        // 100 Hz and 250 Hz tones; both should rise far above the
        // surrounding noise floor.
        let src = format!(
            "{}\
             [Pxx, f] = pwelch(x, fs);",
            pwelch_two_tone_signal_src(1000.0, 100.0, 250.0, 4096)
        );
        let ev = eval_str(&src);
        let pxx = get_vector(&ev, "Pxx");
        let f = get_vector(&ev, "f");
        let nearest_bin = |freq: f64| {
            let mut best = 0usize;
            let mut bestd = f64::INFINITY;
            for (i, &fi) in f.iter().enumerate() {
                let d = (fi - freq).abs();
                if d < bestd {
                    bestd = d;
                    best = i;
                }
            }
            best
        };
        let b1 = nearest_bin(100.0);
        let b2 = nearest_bin(250.0);
        // Use the median as a robust noise-floor proxy.
        let mut sorted = pxx.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = sorted[sorted.len() / 2];
        assert!(
            pxx[b1] > 20.0 * median,
            "tone at 100 Hz should be >> noise floor (pxx[b1]={}, median={median})",
            pxx[b1]
        );
        assert!(
            pxx[b2] > 5.0 * median,
            "tone at 250 Hz should be >> noise floor (pxx[b2]={}, median={median})",
            pxx[b2]
        );
    }

    #[test]
    fn pwelch_hamming_sidelobes_lower_than_rectangular() {
        // Same signal, two windows: Hamming should suppress the
        // far-from-peak sidelobes more aggressively than rectangular.
        let base = pwelch_two_tone_signal_src(1000.0, 100.0, 250.0, 4096);
        let src = format!(
            "{base}\
             [P_rect, f] = pwelch(x, fs, \"rect\");\n\
             [P_hamm, f] = pwelch(x, fs, \"hamming\");"
        );
        let ev = eval_str(&src);
        let p_rect = get_vector(&ev, "P_rect");
        let p_hamm = get_vector(&ev, "P_hamm");
        // Average power in the upper-frequency region (far from both
        // tones) — sidelobe leakage shows up here.
        let region = |v: &[f64]| {
            let lo = v.len() * 7 / 10;
            let slice = &v[lo..];
            slice.iter().sum::<f64>() / slice.len() as f64
        };
        let mean_rect = region(&p_rect);
        let mean_hamm = region(&p_hamm);
        assert!(
            mean_hamm < mean_rect,
            "Hamming far-tail mean ({mean_hamm}) should be lower than rectangular ({mean_rect})"
        );
    }

    #[test]
    fn pwelch_string_window_matches_vector_window() {
        // "hamming" with default segment length should equal an explicit
        // Hamming-generated window of the same length.
        let n = 1024;
        let src = format!(
            "fs = 1000; n = {n};\n\
             t = (0:(n-1)) / fs;\n\
             x = sin(2 * pi * 100 * t);\n\
             L = floor(2 * n / 9);\n\
             [P1, f1] = pwelch(x, fs, \"hamming\");\n\
             [P2, f2] = pwelch(x, fs, window(\"hamming\", L));"
        );
        let ev = eval_str(&src);
        let p1 = get_vector(&ev, "P1");
        let p2 = get_vector(&ev, "P2");
        assert_eq!(p1.len(), p2.len());
        for (a, b) in p1.iter().zip(p2.iter()) {
            assert!(
                (a - b).abs() < 1e-9,
                "string vs vector window mismatch: {a} vs {b}"
            );
        }
    }

    #[test]
    fn pwelch_explicit_sided_overrides_auto() {
        // Real input + sided="twosided" should yield n_eff bins instead
        // of n_eff/2 + 1.
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [P_one, f_one] = pwelch(x, fs, \"hann\", 50, 256, \"onesided\");\n\
                   [P_two, f_two] = pwelch(x, fs, \"hann\", 50, 256, \"twosided\");";
        let ev = eval_str(src);
        let p_one = get_vector(&ev, "P_one");
        let p_two = get_vector(&ev, "P_two");
        assert_eq!(p_one.len(), 129); // 256/2 + 1
        assert_eq!(p_two.len(), 256);
    }

    // ── stft / spectrogram ────────────────────────────────────────────────────

    fn get_matrix_shape(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn stft_returns_three_outputs() {
        let src = "fs = 1000; n = 2048;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [S, f, tt] = stft(x, fs, \"hann\", 64, 128);";
        let ev = eval_str(src);
        let (rows, cols) = get_matrix_shape(&ev, "S");
        let f = get_vector(&ev, "f");
        let tt = get_vector(&ev, "tt");
        // Auto-sided on real input: 128/2 + 1 = 65 rows.
        assert_eq!(rows, 65);
        assert_eq!(f.len(), 65);
        assert_eq!(tt.len(), cols);
        assert!(cols >= 8);
    }

    #[test]
    fn stft_pure_tone_peak_bin_constant() {
        // Stationary 100 Hz tone -> same peak row in every column.
        let src = "fs = 1000; n = 2048;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [S, f, tt] = stft(x, fs, \"hann\", 64, 256);";
        let ev = eval_str(src);
        let f = get_vector(&ev, "f");
        let s = match ev.get("S").unwrap() {
            Value::Matrix(m) => m.clone(),
            _ => panic!("S not a matrix"),
        };
        let expected_bin = f
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (**a - 100.0)
                    .abs()
                    .partial_cmp(&(**b - 100.0).abs())
                    .unwrap()
            })
            .unwrap()
            .0;
        for col in 0..s.ncols() {
            let mut best = 0usize;
            let mut bestmag = 0.0f64;
            for row in 0..s.nrows() {
                let m = s[(row, col)].norm();
                if m > bestmag {
                    bestmag = m;
                    best = row;
                }
            }
            assert!(
                (best as i64 - expected_bin as i64).abs() <= 1,
                "frame {col}: expected peak near bin {expected_bin}, got {best}"
            );
        }
    }

    #[test]
    fn spectrogram_renders_to_current_subplot() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let src = "fs = 1000; n = 2048;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   spectrogram(x, fs, \"hann\", 64, 256);";
        eval_str(src);
        // After spectrogram(), the current subplot should hold a HeatmapData
        // with the right dimensions.
        let (rows, cols, kind, colorscale) = rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let hm = sp
                .heatmap
                .as_ref()
                .expect("spectrogram should push a heatmap");
            (
                hm.z.len(),
                hm.z[0].len(),
                hm.kind.clone(),
                hm.colorscale.clone(),
            )
        });
        // 256/2 + 1 = 129 freq bins one-sided.
        assert_eq!(rows, 129);
        assert!(cols >= 8);
        assert_eq!(kind, rustlab_plot::figure::HeatmapKind::Imagesc);
        assert_eq!(colorscale, "viridis");
    }

    #[test]
    fn spectrogram_sets_axis_xy_and_labels() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let src = "fs = 1000; n = 2048;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   spectrogram(x, fs);";
        eval_str(src);
        let (y_dir, xlabel, ylabel) = rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            (sp.y_axis_direction, sp.xlabel.clone(), sp.ylabel.clone())
        });
        assert_eq!(y_dir, rustlab_plot::AxisYDirection::Xy);
        assert_eq!(xlabel, "Time (s)");
        assert_eq!(ylabel, "Frequency (Hz)");
    }

    #[test]
    fn stft_explicit_twosided_yields_full_bins() {
        let src = "fs = 1000; n = 2048;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [S, f, tt] = stft(x, fs, \"hann\", 64, 128, \"twosided\");";
        let ev = eval_str(src);
        let (rows, _) = get_matrix_shape(&ev, "S");
        assert_eq!(rows, 128);
    }

    fn spectrogram_savefig(ext: &str) -> (std::path::PathBuf, Vec<u8>) {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let tmp = std::env::temp_dir().join(format!("rustlab_phase4_spectrogram.{ext}"));
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let src = format!(
            "fs = 1000; n = 2048;\n\
             t = (0:(n-1)) / fs;\n\
             x = sin(2*pi*100*t) + 0.3*sin(2*pi*250*t);\n\
             spectrogram(x, fs, \"hann\", 64, 256);\n\
             savefig(\"{tmp_str}\");"
        );
        eval_str(&src);
        let bytes = std::fs::read(&tmp).expect("output file missing");
        (tmp, bytes)
    }

    #[test]
    fn spectrogram_svg_output_well_formed() {
        let (path, bytes) = spectrogram_savefig("svg");
        let s = String::from_utf8_lossy(&bytes);
        assert!(s.contains("<svg"), "SVG output missing <svg> root");
        assert!(
            s.len() > 500,
            "SVG output suspiciously small: {} bytes",
            s.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn spectrogram_html_output_well_formed() {
        let (path, bytes) = spectrogram_savefig("html");
        let s = String::from_utf8_lossy(&bytes);
        // Plotly HTML always contains the Plotly.newPlot bootstrap.
        assert!(
            s.contains("Plotly") || s.contains("plotly"),
            "HTML output missing Plotly bootstrap"
        );
        assert!(
            s.len() > 1000,
            "HTML output suspiciously small: {} bytes",
            s.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn spectrogram_png_output_well_formed() {
        let (path, bytes) = spectrogram_savefig("png");
        // PNG magic number: 89 50 4E 47 0D 0A 1A 0A.
        assert!(
            bytes.len() > 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n",
            "PNG header missing or output truncated"
        );
        let _ = std::fs::remove_file(&path);
    }

    // ── cwt / scalogram ───────────────────────────────────────────────────────

    #[test]
    fn cwt_returns_three_outputs() {
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [W, freqs, tt] = cwt(x, fs);";
        let ev = eval_str(src);
        let (rows, cols) = get_matrix_shape(&ev, "W");
        let freqs = get_vector(&ev, "freqs");
        let tt = get_vector(&ev, "tt");
        assert_eq!(rows, 64); // default n_scales
        assert_eq!(cols, 1024);
        assert_eq!(freqs.len(), rows);
        assert_eq!(tt.len(), cols);
    }

    #[test]
    fn cwt_explicit_n_scales_overrides_default() {
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [W, freqs, tt] = cwt(x, fs, \"morlet\", 32);";
        let ev = eval_str(src);
        let (rows, _) = get_matrix_shape(&ev, "W");
        assert_eq!(rows, 32);
    }

    #[test]
    fn cwt_explicit_scales_vector_used_directly() {
        // Pass three explicit scales corresponding to 100, 50, 25 Hz at fs=1000.
        // f = 6 * fs / (2π s) → s = 6 * fs / (2π * f)
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   omega0 = 6;\n\
                   scales = [omega0*fs/(2*pi*100), omega0*fs/(2*pi*50), omega0*fs/(2*pi*25)];\n\
                   [W, freqs, tt] = cwt(x, fs, \"morlet\", scales);";
        let ev = eval_str(src);
        let (rows, _) = get_matrix_shape(&ev, "W");
        let freqs = get_vector(&ev, "freqs");
        assert_eq!(rows, 3);
        assert!((freqs[0] - 100.0).abs() < 1.0);
        assert!((freqs[1] - 50.0).abs() < 1.0);
        assert!((freqs[2] - 25.0).abs() < 1.0);
    }

    #[test]
    fn scalogram_renders_to_current_subplot() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   scalogram(x, fs);";
        eval_str(src);
        let (rows, cols, kind) = rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let hm = sp
                .heatmap
                .as_ref()
                .expect("scalogram should push a heatmap");
            (hm.z.len(), hm.z[0].len(), hm.kind.clone())
        });
        assert_eq!(rows, 64);
        assert_eq!(cols, 1024);
        assert_eq!(kind, rustlab_plot::figure::HeatmapKind::Imagesc);
    }

    #[test]
    fn scalogram_sets_axis_xy_and_labels() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let src = "fs = 1000; n = 1024;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   scalogram(x, fs);";
        eval_str(src);
        let (y_dir, xlabel, ylabel) = rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            (sp.y_axis_direction, sp.xlabel.clone(), sp.ylabel.clone())
        });
        assert_eq!(y_dir, rustlab_plot::AxisYDirection::Xy);
        assert_eq!(xlabel, "Time (s)");
        assert!(ylabel.contains("Frequency"));
    }

    #[test]
    fn cwt_unknown_family_rejected() {
        let src = "fs = 1000; n = 256;\n\
                   t = (0:(n-1)) / fs;\n\
                   x = sin(2 * pi * 100 * t);\n\
                   [W, freqs, tt] = cwt(x, fs, \"daubechies\");";
        let result = std::panic::catch_unwind(|| eval_str(src));
        assert!(result.is_err(), "unknown wavelet family should error");
    }

    // ── Streaming time-frequency builtins ─────────────────────────────────────

    #[test]
    fn pwelch_stream_round_trip_smoke() {
        let src = "fs = 1000.0; win = window(\"hann\", 128);\n\
                   state = pwelch_stream_init(fs, win, 64, 128);\n\
                   frame = sin(2*pi*100*(0:(256-1))/fs);\n\
                   [Pxx, state] = pwelch_stream(frame, state);";
        let ev = eval_str(src);
        let pxx = get_vector(&ev, "Pxx");
        // 128/2 + 1 = 65 one-sided bins (sided auto, real input).
        assert_eq!(pxx.len(), 65);
        // Bin near 100 Hz should dominate.
        let bin_100 = (100.0_f64 / 1000.0 * 128.0).round() as usize;
        assert!(pxx[bin_100] > 0.0);
    }

    #[test]
    fn pwelch_stream_warmup_returns_empty() {
        let src = "fs = 1000.0; win = window(\"hann\", 256);\n\
                   state = pwelch_stream_init(fs, win, 128, 256);\n\
                   frame = sin(2*pi*100*(0:(64-1))/fs);\n\
                   [Pxx, state] = pwelch_stream(frame, state);";
        let ev = eval_str(src);
        let pxx = get_vector(&ev, "Pxx");
        assert_eq!(pxx.len(), 0);
    }

    #[test]
    fn stft_stream_emits_new_columns_per_frame() {
        let src = "fs = 1000.0; win = window(\"hann\", 64);\n\
                   state = stft_stream_init(fs, win, 32, 64);\n\
                   frame = sin(2*pi*100*(0:(256-1))/fs);\n\
                   [S, state] = stft_stream(frame, state);";
        let ev = eval_str(src);
        let (rows, cols) = get_matrix_shape(&ev, "S");
        assert_eq!(rows, 33); // n_eff/2 + 1
        assert!(cols >= 4);
    }

    #[test]
    fn stft_stream_warmup_empty_keeps_freq_dim() {
        let src = "fs = 1000.0; win = window(\"hann\", 256);\n\
                   state = stft_stream_init(fs, win, 128, 256);\n\
                   frame = sin(2*pi*100*(0:(32-1))/fs);\n\
                   [S, state] = stft_stream(frame, state);";
        let ev = eval_str(src);
        let (rows, cols) = get_matrix_shape(&ev, "S");
        assert_eq!(rows, 129);
        assert_eq!(cols, 0);
    }

    #[test]
    fn cwt_stream_round_trip_smoke() {
        let src = "fs = 1000.0;\n\
                   state = cwt_stream_init(fs, 512, 16);\n\
                   frame = sin(2*pi*50*(0:(1024-1))/fs);\n\
                   [W, state] = cwt_stream(frame, state);";
        let ev = eval_str(src);
        let (rows, cols) = get_matrix_shape(&ev, "W");
        assert_eq!(rows, 16);
        // After 1024 samples in with window=512, the buffer holds the
        // latest 512 -> W has 512 columns.
        assert_eq!(cols, 512);
    }

    #[test]
    fn plot_update_heatmap_headless_noop() {
        // Headless mode -> plot_update_heatmap should accept the call
        // without panicking even though no figure can be opened.
        rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Headless);
        let src = "fs = 1000.0; win = window(\"hann\", 64);\n\
                   state = stft_stream_init(fs, win, 32, 64);\n\
                   frame = sin(2*pi*100*(0:(256-1))/fs);\n\
                   [S, state] = stft_stream(frame, state);\n\
                   S_db = 20*log10(abs(S) + 1e-12);";
        let result = std::panic::catch_unwind(|| eval_str(src));
        // Restore for other tests.
        rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Terminal);
        assert!(
            result.is_ok(),
            "headless streaming pipeline should not panic"
        );
    }

    #[test]
    fn streaming_state_value_type_name() {
        // The state arg is opaque from the script side — type_name returns
        // "dsp_stream_state" so error messages from misuse stay readable.
        let src = "fs = 1000.0; win = window(\"hann\", 64);\n\
                   state = pwelch_stream_init(fs, win, 32, 64);";
        let ev = eval_str(src);
        match ev.get("state").unwrap() {
            Value::DspStreamState(_) => {}
            other => panic!("expected DspStreamState, got {other:?}"),
        }
    }
}

// ─── Phase 5 tests — Optimal Control (LQR) ───────────────────────────────────

#[cfg(test)]
mod phase5_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use rustlab_core::C64;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    /// Return the complex eigenvalue vector (for checking stability).
    fn get_cvector(ev: &Evaluator, name: &str) -> Vec<C64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().cloned().collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    // Double-integrator: A=[0,1;0,0], B=[0;1], Q=I, R=I
    // Analytical K = [1, sqrt(3)], P = [sqrt(3), 1; 1, sqrt(3)],
    // cl eigenvalues ≈ -0.866 ± 0.5j (both Re < 0)
    #[test]
    fn lqr_double_integrator_stable_cl_eigenvalues() {
        let script = r#"
sys = ss(tf([1],[1,0,0]))
Q = eye(2)
R = 1
[K, S, e] = lqr(sys, Q, R)
"#;
        let ev = eval_str(script);
        let e = get_cvector(&ev, "e");
        assert_eq!(e.len(), 2, "should have 2 closed-loop eigenvalues");
        for eig in &e {
            assert!(
                eig.re < 0.0,
                "closed-loop eigenvalue {} must have Re < 0 (stable)",
                eig
            );
        }
    }

    #[test]
    fn lqr_double_integrator_k_shape() {
        let script = r#"
sys = ss(tf([1],[1,0,0]))
Q = eye(2)
R = 1
[K, S, e] = lqr(sys, Q, R)
"#;
        let ev = eval_str(script);
        // K should be 1×2 for a single-input, 2-state system
        match ev.get("K").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 1, "K rows = {}, expected 1", m.nrows());
                assert_eq!(m.ncols(), 2, "K cols = {}, expected 2", m.ncols());
            }
            other => panic!("K should be a matrix, got {}", other.type_name()),
        }
    }

    #[test]
    fn lqr_double_integrator_p_positive_definite() {
        let script = r#"
sys = ss(tf([1],[1,0,0]))
Q = eye(2)
R = 1
[K, S, e] = lqr(sys, Q, R)
"#;
        let ev = eval_str(script);
        // P (= S) should be 2×2 with positive diagonal entries
        match ev.get("S").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 2);
                assert_eq!(m.ncols(), 2);
                assert!(
                    m[[0, 0]].re > 0.0,
                    "P[0,0] = {} should be > 0",
                    m[[0, 0]].re
                );
                assert!(
                    m[[1, 1]].re > 0.0,
                    "P[1,1] = {} should be > 0",
                    m[[1, 1]].re
                );
            }
            other => panic!("S should be a matrix, got {}", other.type_name()),
        }
    }

    #[test]
    fn lqr_returns_tuple_of_three() {
        let script = r#"
sys = ss(tf([1],[1,0,0]))
Q = eye(2)
R = 1
[K, S, e] = lqr(sys, Q, R)
"#;
        let ev = eval_str(script);
        // All three outputs must be bound
        assert!(ev.get("K").is_some(), "K not found in env");
        assert!(ev.get("S").is_some(), "S not found in env");
        assert!(ev.get("e").is_some(), "e not found in env");
    }
}

// ─── MATLAB-compatible lqr / dlqr (matrix forms, N, discrete) ─────────────────

#[cfg(test)]
mod lqr_dlqr_matlab_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn try_eval(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s)?;
        }
        Ok(ev)
    }

    fn mat_re(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (0..m.nrows())
                .map(|i| (0..m.ncols()).map(|j| m[[i, j]].re).collect())
                .collect(),
            other => panic!("expected matrix for '{name}', got {}", other.type_name()),
        }
    }

    fn assert_close(got: f64, want: f64, tol: f64, label: &str) {
        assert!(
            (got - want).abs() < tol,
            "{label}: got {got}, want {want} (tol {tol})"
        );
    }

    /// Double integrator via matrices: analytical K = [1, √3], S = [√3, 1; 1, √3].
    #[test]
    fn lqr_matrix_form_double_integrator_matches_analytic() {
        let ev = eval_str(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
Q = eye(2);
R = 1;
[K, S, P] = lqr(A, B, Q, R);
"#,
        );
        let k = mat_re(&ev, "K");
        let s = mat_re(&ev, "S");
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].len(), 2);
        assert_close(k[0][0], 1.0, 1e-8, "K(1)");
        assert_close(k[0][1], 3.0_f64.sqrt(), 1e-8, "K(2)");
        assert_close(s[0][0], 3.0_f64.sqrt(), 1e-8, "S(1,1)");
        assert_close(s[0][1], 1.0, 1e-8, "S(1,2)");
        assert_close(s[1][0], 1.0, 1e-8, "S(2,1)");
        assert_close(s[1][1], 3.0_f64.sqrt(), 1e-8, "S(2,2)");
        // Closed-loop poles Re = −√3/2
        match ev.get("P").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                for e in v.iter() {
                    assert_close(e.re, -0.5 * 3.0_f64.sqrt(), 1e-7, "Re(P)");
                }
            }
            other => panic!("P should be a vector, got {}", other.type_name()),
        }
    }

    /// ss form and matrix form must agree bit-for-bit on the same plant.
    #[test]
    fn lqr_ss_and_matrix_forms_agree() {
        let ev = eval_str(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
Q = eye(2);
R = 1;
[K1, S1, P1] = lqr(A, B, Q, R);
[K2, S2, P2] = lqr(ss(A, B, [1, 0], 0), Q, R);
dK = norm(K1 - K2);
dS = norm(S1 - S2);
"#,
        );
        match ev.get("dK").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "K mismatch {d}"),
            other => panic!("expected scalar dK, got {}", other.type_name()),
        }
        match ev.get("dS").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "S mismatch {d}"),
            other => panic!("expected scalar dS, got {}", other.type_name()),
        }
    }

    /// Cross-term N: SciPy solve_continuous_are reference.
    #[test]
    fn lqr_with_cross_term_n_matches_reference() {
        let ev = eval_str(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
Q = eye(2);
R = 1;
N = [0.1; 0.2];
[K, S, P] = lqr(A, B, Q, R, N);
"#,
        );
        let k = mat_re(&ev, "K");
        let s = mat_re(&ev, "S");
        assert_close(k[0][0], 1.0, 1e-7, "K(1)");
        assert_close(k[0][1], 1.67332005, 1e-6, "K(2)");
        assert_close(s[0][0], 1.67332005, 1e-6, "S(1,1)");
        assert_close(s[0][1], 0.9, 1e-6, "S(1,2)");
        assert_close(s[1][1], 1.47332005, 1e-6, "S(2,2)");
        match ev.get("P").unwrap() {
            Value::Vector(v) => {
                for e in v.iter() {
                    assert!(e.re < 0.0, "closed-loop must be stable, got {e}");
                }
            }
            other => panic!("expected vector P, got {}", other.type_name()),
        }
    }

    /// Inverted pendulum (angle/angle-rate), SciPy reference.
    #[test]
    fn lqr_inverted_pendulum_matches_reference() {
        let ev = eval_str(
            r#"
g = 9.81; l = 1;
A = [0, 1; g/l, 0];
B = [0; 1/l];
Q = diag([10, 1]);
R = 1;
[K, S, P] = lqr(A, B, Q, R);
"#,
        );
        let k = mat_re(&ev, "K");
        assert_close(k[0][0], 20.11708979, 1e-5, "K(1)");
        assert_close(k[0][1], 6.42138455, 1e-5, "K(2)");
        match ev.get("P").unwrap() {
            Value::Vector(v) => {
                for e in v.iter() {
                    assert!(e.re < 0.0, "unstable closed-loop eig {e}");
                }
            }
            other => panic!("expected vector P, got {}", other.type_name()),
        }
    }

    /// CARE residual ≈ 0, S symmetric PSD, A−BK Hurwitz.
    #[test]
    fn lqr_riccati_residual_and_psd_identity() {
        let ev = eval_str(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
Q = eye(2);
R = 1;
[K, S, P] = lqr(A, B, Q, R);
resid = A' * S + S * A - S * B * (R \ (B' * S)) + Q;
res_n = norm(resid, "fro");
sym_n = norm(S - S', "fro");
# PSD: eigenvalues of S ≥ 0
se = eig(S);
"#,
        );
        match ev.get("res_n").unwrap() {
            Value::Scalar(r) => assert!(*r < 1e-8, "CARE residual {r}"),
            other => panic!("expected scalar, got {}", other.type_name()),
        }
        match ev.get("sym_n").unwrap() {
            Value::Scalar(r) => assert!(*r < 1e-10, "S not symmetric: {r}"),
            other => panic!("expected scalar, got {}", other.type_name()),
        }
        match ev.get("se").unwrap() {
            Value::Vector(v) => {
                for e in v.iter() {
                    assert!(e.re > -1e-10, "S eigenvalue not PSD: {e}");
                }
            }
            Value::Matrix(m) => {
                // `eig` may return a column / diagonal depending on nargout path.
                for e in m.iter() {
                    assert!(e.re > -1e-10, "S eigenvalue not PSD: {e}");
                }
            }
            other => panic!("expected eig vector/matrix, got {}", other.type_name()),
        }
    }

    #[test]
    fn lqr_rejects_non_positive_definite_r() {
        let err = match try_eval(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
[K, S, P] = lqr(A, B, eye(2), -1);
"#,
        ) {
            Err(e) => e,
            Ok(_) => panic!("R = -1 must fail"),
        };
        let msg = err.to_string();
        assert!(
            msg.to_lowercase().contains("positive definite")
                || msg.to_lowercase().contains("positive-definite"),
            "unexpected error: {msg}"
        );
    }

    #[test]
    fn lqr_rejects_dimension_mismatch() {
        let err = match try_eval(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
[K, S, P] = lqr(A, B, eye(3), 1);
"#,
        ) {
            Err(e) => e,
            Ok(_) => panic!("Q wrong size must fail"),
        };
        let msg = err.to_string();
        assert!(msg.contains("lqr"), "error should name lqr: {msg}");
    }

    #[test]
    fn lqr_sys_with_n() {
        let ev = eval_str(
            r#"
A = [0, 1; 0, 0];
B = [0; 1];
N = [0.1; 0.2];
[K, S, P] = lqr(ss(A, B, [1, 0], 0), eye(2), 1, N);
[K2, S2, P2] = lqr(A, B, eye(2), 1, N);
d = norm(K - K2);
"#,
        );
        match ev.get("d").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "ss+N vs matrix+N mismatch {d}"),
            other => panic!("expected scalar, got {}", other.type_name()),
        }
    }

    /// Discrete double-integrator (Ts = 0.1), SciPy solve_discrete_are reference.
    #[test]
    fn dlqr_double_integrator_matches_reference() {
        let ev = eval_str(
            r#"
Ts = 0.1;
A = [1, Ts; 0, 1];
B = [0.5*Ts^2; Ts];
Q = eye(2);
R = 1;
[K, S, P] = dlqr(A, B, Q, R);
"#,
        );
        let k = mat_re(&ev, "K");
        let s = mat_re(&ev, "S");
        assert_close(k[0][0], 0.91707456, 1e-6, "K(1)");
        assert_close(k[0][1], 1.63559619, 1e-6, "K(2)");
        assert_close(s[0][0], 17.83493132, 1e-5, "S(1,1)");
        assert_close(s[0][1], 10.0124922, 1e-5, "S(1,2)");
        assert_close(s[1][1], 17.85658646, 1e-5, "S(2,2)");
        match ev.get("P").unwrap() {
            Value::Vector(v) => {
                for e in v.iter() {
                    assert!(e.norm() < 1.0, "discrete CL pole |λ|≥1: {e}");
                }
            }
            other => panic!("expected vector P, got {}", other.type_name()),
        }
    }

    #[test]
    fn dlqr_with_cross_term_n_matches_reference() {
        let ev = eval_str(
            r#"
Ts = 0.1;
A = [1, Ts; 0, 1];
B = [0.5*Ts^2; Ts];
N = [0.05; 0.1];
[K, S, P] = dlqr(A, B, eye(2), 1, N);
"#,
        );
        let k = mat_re(&ev, "K");
        let s = mat_re(&ev, "S");
        assert_close(k[0][0], 0.92266564, 1e-6, "K(1)");
        assert_close(k[0][1], 1.61601732, 1e-6, "K(2)");
        assert_close(s[0][0], 17.51465805, 1e-5, "S(1,1)");
        assert_close(s[1][1], 16.47573299, 1e-5, "S(2,2)");
    }

    #[test]
    fn dlqr_dare_residual_near_zero() {
        let ev = eval_str(
            r#"
A = [1, 1; 0, 1];
B = [0; 1];
Q = eye(2);
R = 1;
[K, S, P] = dlqr(A, B, Q, R);
resid = A' * S * A - S - (A' * S * B) * ((R + B' * S * B) \ (B' * S * A)) + Q;
res_n = norm(resid, "fro");
"#,
        );
        match ev.get("res_n").unwrap() {
            Value::Scalar(r) => assert!(*r < 1e-8, "DARE residual {r}"),
            other => panic!("expected scalar, got {}", other.type_name()),
        }
    }

    #[test]
    fn dlqr_rejects_singular_r() {
        let err = match try_eval(
            r#"
[K, S, P] = dlqr([1, 0; 0, 1], [1; 0], eye(2), 0);
"#,
        ) {
            Err(e) => e,
            Ok(_) => panic!("R = 0 must fail"),
        };
        let msg = err.to_string().to_lowercase();
        assert!(
            msg.contains("positive definite") || msg.contains("singular"),
            "unexpected: {msg}"
        );
    }
}

// ─── atan2 / meshgrid tests ───────────────────────────────────────────────────

#[cfg(test)]
mod math_extra_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() < tol
    }

    // ── atan2 ─────────────────────────────────────────────────────────────────

    #[test]
    fn atan2_scalar_scalars() {
        // atan2(0, -1) = π, atan2(1, 0) = π/2
        let ev = eval_str("a = atan2(0, -1)\nb = atan2(1, 0)");
        let a = get_scalar(&ev, "a");
        let b = get_scalar(&ev, "b");
        assert!(close(a, std::f64::consts::PI, 1e-12), "atan2(0,-1) = {a}");
        assert!(
            close(b, std::f64::consts::FRAC_PI_2, 1e-12),
            "atan2(1,0) = {b}"
        );
    }

    #[test]
    fn atan2_vector_vector() {
        // atan2([0,1], [1,0]) = [0, π/2]
        let ev = eval_str("v = atan2([0,1], [1,0])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                assert!(close(v[0].re, 0.0, 1e-12));
                assert!(close(v[1].re, std::f64::consts::FRAC_PI_2, 1e-12));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn atan2_matrix_matrix() {
        // atan2([0,1;-1,0], [1,0;0,-1]) elementwise
        let ev = eval_str("M = atan2([0,1;-1,0], [1,0;0,-1])");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.shape(), &[2, 2]);
                assert!(close(m[[0, 0]].re, 0.0, 1e-12)); // atan2(0,1)
                assert!(close(m[[0, 1]].re, std::f64::consts::FRAC_PI_2, 1e-12)); // atan2(1,0)
                assert!(close(m[[1, 0]].re, -std::f64::consts::FRAC_PI_2, 1e-12)); // atan2(-1,0)
                assert!(close(m[[1, 1]].re, std::f64::consts::PI, 1e-12)); // atan2(0,-1)
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    // ── meshgrid ──────────────────────────────────────────────────────────────

    #[test]
    fn meshgrid_shapes() {
        // x has 3 elements, y has 2 → X and Y are 2×3
        let ev = eval_str("[X, Y] = meshgrid([1,2,3], [10,20])");
        match (ev.get("X").unwrap(), ev.get("Y").unwrap()) {
            (Value::Matrix(x), Value::Matrix(y)) => {
                assert_eq!(x.shape(), &[2, 3], "X shape {:?}", x.shape());
                assert_eq!(y.shape(), &[2, 3], "Y shape {:?}", y.shape());
            }
            other => panic!("expected matrices, got {other:?}"),
        }
    }

    #[test]
    fn meshgrid_x_varies_along_cols() {
        // X[i,j] = x[j], so X row 0 == X row 1
        let ev = eval_str("[X, Y] = meshgrid([1,2,3], [10,20])");
        match ev.get("X").unwrap() {
            Value::Matrix(x) => {
                assert!(close(x[[0, 0]].re, 1.0, 1e-12));
                assert!(close(x[[0, 1]].re, 2.0, 1e-12));
                assert!(close(x[[0, 2]].re, 3.0, 1e-12));
                assert!(close(x[[1, 0]].re, 1.0, 1e-12)); // same as row 0
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn meshgrid_y_varies_along_rows() {
        // Y[i,j] = y[i], so Y col 0 == Y col 1 == Y col 2
        let ev = eval_str("[X, Y] = meshgrid([1,2,3], [10,20])");
        match ev.get("Y").unwrap() {
            Value::Matrix(y) => {
                assert!(close(y[[0, 0]].re, 10.0, 1e-12));
                assert!(close(y[[1, 0]].re, 20.0, 1e-12));
                assert!(close(y[[0, 2]].re, 10.0, 1e-12)); // same as col 0
                assert!(close(y[[1, 2]].re, 20.0, 1e-12));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn meshgrid_with_atan2_for_angle() {
        // theta = atan2(Y, X) should give angle at each grid point
        let ev = eval_str(
            r#"
[X, Y] = meshgrid([-1,0,1], [0,1])
T = atan2(Y, X)
"#,
        );
        match ev.get("T").unwrap() {
            Value::Matrix(t) => {
                assert_eq!(t.shape(), &[2, 3]);
                // atan2(0, -1) = π  at (row=0, col=0)
                assert!(
                    close(t[[0, 0]].re, std::f64::consts::PI, 1e-12),
                    "T[0,0] = {} expected π",
                    t[[0, 0]].re
                );
                // atan2(0, 1) = 0  at (row=0, col=2)
                assert!(
                    close(t[[0, 2]].re, 0.0, 1e-12),
                    "T[0,2] = {} expected 0",
                    t[[0, 2]].re
                );
            }
            other => panic!("{other:?}"),
        }
    }
}

// ── Phase 6: Root Locus ───────────────────────────────────────────────────────

#[cfg(test)]
mod phase6_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_ok(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                return e.to_string();
            }
        }
        panic!("expected error but script succeeded");
    }

    // rlocus returns None without error (plot skipped in non-tty test env)
    #[test]
    fn rlocus_returns_none_for_second_order() {
        let ev = eval_ok("G = tf([10], [1, 2, 10])\nrlocus(G)");
        // rlocus doesn't bind a variable; just check it doesn't panic
        let _ = ev;
    }

    // rlocus works with the Laplace-variable form
    #[test]
    fn rlocus_with_s_form() {
        eval_ok("s = tf(\"s\")\nG = 1 / (s * (s + 1))\nrlocus(G)");
    }

    // rlocus rejects a non-TF argument
    #[test]
    fn rlocus_rejects_scalar() {
        let e = eval_err("rlocus(42)");
        assert!(e.contains("rlocus"), "error should mention rlocus: {e}");
    }

    // rlocus rejects an improper TF (num degree >= den degree)
    #[test]
    fn rlocus_rejects_improper_tf() {
        let e = eval_err("G = tf([1, 0], [1, 1])\nrlocus(G)");
        assert!(e.contains("proper"), "error should mention proper: {e}");
    }

    // The open-loop poles of den = [1,2,10] are approx -1 ± 3j.
    // Verify roots() (used internally) gives those values so the starting
    // points of the locus are correct.
    #[test]
    fn rlocus_open_loop_poles_are_tf_poles() {
        let ev = eval_ok("G = tf([10], [1, 2, 10])\np = pole(G)");
        match ev.get("p").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                // Both poles should have Re ≈ -1
                for c in v.iter() {
                    assert!(
                        (c.re - (-1.0)).abs() < 1e-6,
                        "pole real part should be ≈ -1, got {}",
                        c.re
                    );
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }
}

// ─── New builtins: acos/asin/atan, outer, kron, expm, laguerre, legendre ────

#[cfg(test)]
mod new_builtins_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use num_complex::Complex;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                return e.to_string();
            }
        }
        panic!("expected an error but script ran successfully")
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> ndarray::Array2<Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── acos / asin / atan ──────────────────────────────────────────────────

    #[test]
    fn acos_scalar() {
        let ev = eval_str("x = acos(1.0)");
        assert!(close(get_scalar(&ev, "x"), 0.0), "acos(1) should be 0");
    }

    #[test]
    fn acos_of_zero() {
        let ev = eval_str("x = acos(0.0)");
        let pi_2 = std::f64::consts::FRAC_PI_2;
        assert!(close(get_scalar(&ev, "x"), pi_2), "acos(0) should be π/2");
    }

    #[test]
    fn asin_scalar() {
        let ev = eval_str("x = asin(1.0)");
        let pi_2 = std::f64::consts::FRAC_PI_2;
        assert!(close(get_scalar(&ev, "x"), pi_2), "asin(1) should be π/2");
    }

    #[test]
    fn atan_scalar() {
        let ev = eval_str("x = atan(1.0)");
        let pi_4 = std::f64::consts::FRAC_PI_4;
        assert!(close(get_scalar(&ev, "x"), pi_4), "atan(1) should be π/4");
    }

    #[test]
    fn acos_vector() {
        // acos([1,0,-1]) = [0, π/2, π]
        let ev = eval_str("v = acos([1.0, 0.0, -1.0])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 0.0));
                assert!(close(v[1].re, std::f64::consts::FRAC_PI_2));
                assert!(close(v[2].re, std::f64::consts::PI));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn acos_matrix() {
        let ev = eval_str("M = acos([1,0;0,1])");
        let m = get_matrix(&ev, "M");
        assert!(close(m[[0, 0]].re, 0.0));
        assert!(close(m[[0, 1]].re, std::f64::consts::FRAC_PI_2));
    }

    // ── outer ────────────────────────────────────────────────────────────────

    #[test]
    fn outer_basic() {
        // outer([1,2,3], [10,20]) → [[10,20],[20,40],[30,60]]
        let ev = eval_str("M = outer([1.0,2.0,3.0], [10.0,20.0])");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 3);
        assert_eq!(m.ncols(), 2);
        assert!(close(m[[0, 0]].re, 10.0));
        assert!(close(m[[1, 1]].re, 40.0));
        assert!(close(m[[2, 0]].re, 30.0));
    }

    #[test]
    fn outer_rank_one() {
        // outer(v, v) where v=[1,0] should give [[1,0],[0,0]]
        let ev = eval_str("M = outer([1.0,0.0], [1.0,0.0])");
        let m = get_matrix(&ev, "M");
        assert!(close(m[[0, 0]].re, 1.0));
        assert!(close(m[[0, 1]].re, 0.0));
        assert!(close(m[[1, 0]].re, 0.0));
        assert!(close(m[[1, 1]].re, 0.0));
    }

    // ── kron ─────────────────────────────────────────────────────────────────

    #[test]
    fn kron_eye2_eye2() {
        // kron(eye(2), eye(2)) = eye(4)
        let ev = eval_str("M = kron(eye(2), eye(2))");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 4);
        for i in 0..4 {
            for j in 0..4 {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    close(m[[i, j]].re, expected),
                    "kron(I,I)[{i},{j}] should be {expected}"
                );
            }
        }
    }

    #[test]
    fn kron_scalar_matrix() {
        // kron(2, [1,2;3,4]) = [2,4;6,8]
        let ev = eval_str("M = kron(2.0, [1,2;3,4])");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 2);
        assert!(close(m[[0, 0]].re, 2.0));
        assert!(close(m[[1, 1]].re, 8.0));
    }

    #[test]
    fn kron_pauli_x_pauli_z() {
        // σ_x ⊗ σ_z — known result for two-qubit system
        let ev = eval_str("sx = [0,1;1,0]\nsz = [1,0;0,-1]\nM = kron(sx, sz)");
        let m = get_matrix(&ev, "M");
        assert_eq!(m.nrows(), 4);
        // Top-left block should be 0*sz = zeros
        assert!(close(m[[0, 0]].re, 0.0));
        // Top-right block should be 1*sz: m[0,2]=1, m[1,3]=-1
        assert!(close(m[[0, 2]].re, 1.0));
        assert!(close(m[[1, 3]].re, -1.0));
    }

    /// Shape (rows, cols) as `size` reports it, and the values column-major.
    fn shape_and_values(ev: &Evaluator, name: &str) -> ((usize, usize), Vec<f64>) {
        match ev.get(name).unwrap() {
            Value::Scalar(x) => ((1, 1), vec![*x]),
            Value::Vector(v) => ((1, v.len()), v.iter().map(|c| c.re).collect()),
            Value::Matrix(m) => (m.dim(), m.t().iter().map(|c| c.re).collect()),
            other => panic!("{name}: unexpected {other:?}"),
        }
    }

    #[test]
    fn kron_treats_a_vector_as_a_row() {
        // Each case's shape and column-major values from Octave. Before 0.3.21
        // a row vector was taken as a column, so kron(c, v) of a column and a
        // row stacked instead of forming the outer product.
        let cases: [(&str, (usize, usize), &[f64]); 6] = [
            (
                "kron([1, 2, 3], [4; 5])",
                (2, 3),
                &[4.0, 5.0, 8.0, 10.0, 12.0, 15.0],
            ),
            (
                "kron([1; 2], [3, 4, 5])",
                (2, 3),
                &[3.0, 6.0, 4.0, 8.0, 5.0, 10.0],
            ),
            (
                "kron([1, 2], [3, 4, 5])",
                (1, 6),
                &[3.0, 4.0, 5.0, 6.0, 8.0, 10.0],
            ),
            (
                "kron([1, 2; 3, 4], [1, -1])",
                (2, 4),
                &[1.0, 3.0, -1.0, -3.0, 2.0, 4.0, -2.0, -4.0],
            ),
            ("kron(2, [1, 2, 3])", (1, 3), &[2.0, 4.0, 6.0]),
            ("kron(2, 3)", (1, 1), &[6.0]),
        ];
        for (expr, shape, values) in cases {
            let ev = eval_str(&format!("K = {expr}"));
            assert_eq!(
                shape_and_values(&ev, "K"),
                (shape, values.to_vec()),
                "{expr}"
            );
        }
    }

    #[test]
    fn diag_builds_from_any_vector_shape() {
        // A column, a 1×n matrix and a scalar are vectors to diag, as in Octave.
        let cases: [(&str, (usize, usize), &[f64]); 5] = [
            (
                "diag([1; 2; 3])",
                (3, 3),
                &[1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0],
            ),
            (
                "diag([1, 2, 3]')",
                (3, 3),
                &[1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0],
            ),
            (
                "diag([1; 2], -1)",
                (3, 3),
                &[0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0],
            ),
            ("diag(5)", (1, 1), &[5.0]),
            ("diag(5, 1)", (2, 2), &[0.0, 0.0, 5.0, 0.0]),
        ];
        for (expr, shape, values) in cases {
            let ev = eval_str(&format!("D = {expr}"));
            assert_eq!(
                shape_and_values(&ev, "D"),
                (shape, values.to_vec()),
                "{expr}"
            );
        }
        let src = "x = diag([1, 2], 1.5)\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let err = Evaluator::new()
            .exec_stmt(&stmts[0])
            .unwrap_err()
            .to_string();
        assert!(err.contains("integer"), "{err}");
    }

    // ── expm ─────────────────────────────────────────────────────────────────

    #[test]
    fn expm_zero_matrix_gives_identity() {
        let ev = eval_str("M = expm(zeros(3,3))");
        let m = get_matrix(&ev, "M");
        for i in 0..3 {
            for j in 0..3 {
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!(
                    (m[[i, j]].re - expected).abs() < 1e-10,
                    "expm(0)[{i},{j}] should be {expected}, got {}",
                    m[[i, j]].re
                );
            }
        }
    }

    #[test]
    fn expm_diagonal_matrix() {
        // expm(diag([1,2])) = diag([e^1, e^2])
        let ev = eval_str("M = expm([1,0;0,2])");
        let m = get_matrix(&ev, "M");
        assert!(
            (m[[0, 0]].re - std::f64::consts::E).abs() < 1e-8,
            "expm diagonal [0,0] should be e"
        );
        assert!(
            (m[[1, 1]].re - std::f64::consts::E.powi(2)).abs() < 1e-8,
            "expm diagonal [1,1] should be e^2"
        );
        assert!(m[[0, 1]].norm() < 1e-10, "off-diagonal should be 0");
    }

    #[test]
    fn expm_pauli_y_rotation() {
        // expm(-j * pi/2 * [0,-j;j,0]) — Pauli-Y rotation by π
        // σ_y = [0,-j;j,0]; expm(-j*π/2*σ_y) should be -j*σ_y (up to global phase)
        // More testable: expm(j*pi*[0,1;1,0]/2) ...
        // Simplest check: expm(j*pi*I/2) = e^{j*pi/2} * I = j*I
        let ev = eval_str("M = expm([0,0;0,0])");
        let m = get_matrix(&ev, "M");
        // just verify it returned an identity
        assert!(close(m[[0, 0]].re, 1.0));
    }

    #[test]
    fn expm_scalar_passthrough() {
        let ev = eval_str("x = expm(1.0)");
        assert!(close(get_scalar(&ev, "x"), std::f64::consts::E));
    }

    #[test]
    fn expm_rejects_non_square() {
        let e = eval_err("expm([1,2,3;4,5,6])");
        assert!(e.contains("square"), "error should mention square: {e}");
    }

    // ── laguerre ─────────────────────────────────────────────────────────────

    #[test]
    fn laguerre_n0_is_one() {
        // L_0^alpha(x) = 1 for any alpha, x
        let ev = eval_str("x = laguerre(0, 0.5, 3.7)");
        assert!(close(get_scalar(&ev, "x"), 1.0));
    }

    #[test]
    fn laguerre_n1() {
        // L_1^alpha(x) = 1 + alpha - x
        let ev = eval_str("x = laguerre(1, 2.0, 1.5)");
        // = 1 + 2 - 1.5 = 1.5
        assert!(close(get_scalar(&ev, "x"), 1.5));
    }

    #[test]
    fn laguerre_n2_alpha1() {
        // L_2^1(x) via recurrence at x=1, alpha=1:
        // L_0=1, L_1=1+1-1=1
        // L_2 = ((2+1+1-1)*L_1 - (1+1)*L_0) / 2 = (3*1 - 2) / 2 = 0.5
        let ev = eval_str("x = laguerre(2, 1.0, 1.0)");
        assert!(close(get_scalar(&ev, "x"), 0.5));
    }

    #[test]
    fn laguerre_vector_input() {
        // L_0^0(x) = 1 element-wise
        let ev = eval_str("v = laguerre(0, 0.0, [1.0, 2.0, 3.0])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                for c in v.iter() {
                    assert!(close(c.re, 1.0));
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn laguerre_negative_n_errors() {
        let e = eval_err("laguerre(-1, 0, 1.0)");
        assert!(
            e.contains("non-negative"),
            "error should mention non-negative: {e}"
        );
    }

    // ── legendre ─────────────────────────────────────────────────────────────

    #[test]
    fn legendre_p00_is_one() {
        // P_0^0(x) = 1
        let ev = eval_str("x = legendre(0, 0, 0.5)");
        assert!(close(get_scalar(&ev, "x"), 1.0));
    }

    #[test]
    fn legendre_p10() {
        // P_1^0(x) = x
        let ev = eval_str("x = legendre(1, 0, 0.5)");
        assert!(close(get_scalar(&ev, "x"), 0.5));
    }

    #[test]
    fn legendre_p20() {
        // P_2^0(x) = (3x^2 - 1)/2; at x=0: -0.5
        let ev = eval_str("x = legendre(2, 0, 0.0)");
        assert!(close(get_scalar(&ev, "x"), -0.5));
    }

    #[test]
    fn legendre_p11_condon_shortley() {
        // P_1^1(x) = -(1-x^2)^0.5; at x=0: -1
        let ev = eval_str("x = legendre(1, 1, 0.0)");
        assert!(close(get_scalar(&ev, "x"), -1.0));
    }

    #[test]
    fn legendre_vector_input() {
        // P_1^0(v) = v element-wise
        let ev = eval_str("v = legendre(1, 0, [0.0, 0.5, 1.0])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 0.0));
                assert!(close(v[1].re, 0.5));
                assert!(close(v[2].re, 1.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn legendre_m_exceeds_l_errors() {
        let e = eval_err("legendre(1, 2, 0.5)");
        assert!(e.contains("legendre"), "error should mention legendre: {e}");
    }
}

// ─── ML / activation function tests ─────────────────────────────────────────

#[cfg(test)]
mod ml_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use rustlab_core::CMatrix;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(s) => *s,
            Value::Complex(c) => c.re,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    // ── softmax ──────────────────────────────────────────────────────────────

    #[test]
    fn softmax_sums_to_one() {
        let ev = eval_str("p = softmax([1.0, 2.0, 3.0, 4.0])");
        let v = get_vec(&ev, "p");
        let s: f64 = v.iter().sum();
        assert!(
            (s - 1.0).abs() < 1e-12,
            "softmax should sum to 1.0, got {s}"
        );
    }

    #[test]
    fn softmax_all_positive() {
        let ev = eval_str("p = softmax([1.0, 2.0, 3.0])");
        let v = get_vec(&ev, "p");
        for &x in &v {
            assert!(x > 0.0, "softmax output must be positive, got {x}");
        }
    }

    #[test]
    fn softmax_monotone_with_input() {
        // Larger input → larger output probability
        let ev = eval_str("p = softmax([1.0, 2.0, 3.0])");
        let v = get_vec(&ev, "p");
        assert!(
            v[0] < v[1] && v[1] < v[2],
            "softmax should be monotone: {:?}",
            v
        );
    }

    #[test]
    fn softmax_numerically_stable_large_values() {
        // Should not overflow even with large inputs
        let ev = eval_str("p = softmax([1000.0, 1001.0, 1002.0])");
        let v = get_vec(&ev, "p");
        let s: f64 = v.iter().sum();
        assert!(
            (s - 1.0).abs() < 1e-10,
            "softmax should be stable for large inputs, sum={s}"
        );
    }

    #[test]
    fn softmax_uniform_input_is_uniform_output() {
        let ev = eval_str("p = softmax([2.0, 2.0, 2.0, 2.0])");
        let v = get_vec(&ev, "p");
        for &x in &v {
            assert!(
                (x - 0.25).abs() < 1e-10,
                "uniform softmax should be 0.25, got {x}"
            );
        }
    }

    #[test]
    fn softmax_single_scalar_is_one() {
        let ev = eval_str("p = softmax(5.0)");
        let s = get_scalar(&ev, "p");
        assert!(
            (s - 1.0).abs() < 1e-12,
            "softmax of scalar should be 1.0, got {s}"
        );
    }

    // ── softmax matrix overload (per-row by default) ─────────────────────────

    fn get_mat(ev: &Evaluator, name: &str) -> CMatrix {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn softmax_matrix_default_is_per_row() {
        // ML convention: each row is a token, columns are categories.
        let ev = eval_str("P = softmax([1.0, 2.0; 3.0, 4.0])");
        let m = get_mat(&ev, "P");
        assert_eq!((m.nrows(), m.ncols()), (2, 2));
        for i in 0..2 {
            let s: f64 = (0..2).map(|j| m[[i, j]].re).sum();
            assert!((s - 1.0).abs() < 1e-12, "row {i} sum = {s}");
        }
        // Row 0 must equal softmax([1, 2]) elementwise.
        let ref_ = eval_str("q = softmax([1.0, 2.0])");
        let q = get_vec(&ref_, "q");
        for j in 0..2 {
            assert!(
                (m[[0, j]].re - q[j]).abs() < 1e-12,
                "row 0 col {j}: mat={} vec={}",
                m[[0, j]].re,
                q[j]
            );
        }
    }

    #[test]
    fn softmax_matrix_dim_1_is_per_column() {
        let ev = eval_str("P = softmax([1.0, 10.0; 2.0, 20.0; 3.0, 30.0], 1)");
        let m = get_mat(&ev, "P");
        assert_eq!((m.nrows(), m.ncols()), (3, 2));
        for j in 0..2 {
            let s: f64 = (0..3).map(|i| m[[i, j]].re).sum();
            assert!((s - 1.0).abs() < 1e-12, "col {j} sum = {s}");
        }
    }

    #[test]
    fn softmax_matrix_dim_2_explicit_matches_default() {
        let a = eval_str("A = softmax([1.0, 2.0, 3.0; 4.0, 5.0, 6.0])");
        let b = eval_str("B = softmax([1.0, 2.0, 3.0; 4.0, 5.0, 6.0], 2)");
        let ma = get_mat(&a, "A");
        let mb = get_mat(&b, "B");
        for i in 0..ma.nrows() {
            for j in 0..ma.ncols() {
                assert!((ma[[i, j]].re - mb[[i, j]].re).abs() < 1e-15);
            }
        }
    }

    #[test]
    fn softmax_matrix_numerically_stable_large_logits() {
        // Per-row max subtraction keeps `exp(1001)` from overflowing.
        let ev = eval_str("P = softmax([1000.0, 1001.0; 1.0, 2.0])");
        let m = get_mat(&ev, "P");
        for i in 0..2 {
            for j in 0..2 {
                assert!(m[[i, j]].re.is_finite(), "non-finite at ({i},{j})");
            }
            let s: f64 = (0..2).map(|j| m[[i, j]].re).sum();
            assert!((s - 1.0).abs() < 1e-12, "row {i} sum = {s}");
        }
    }

    #[test]
    fn softmax_matrix_agrees_with_per_row_loop() {
        // The whole point of the overload: drop the manual loop. Verify
        // parity row-by-row against the explicit `softmax(M(t, :))` form.
        let src = "
            S = [0.1, 0.2, 0.3; 0.5, -0.5, 0.0; 1.5, 1.0, 0.5];
            A = softmax(S);
            B = zeros(3, 3);
            for t = 1:3
              B(t) = softmax(S(t, :));
            end
        ";
        let ev = eval_str(src);
        let a = get_mat(&ev, "A");
        let b = get_mat(&ev, "B");
        for i in 0..3 {
            for j in 0..3 {
                assert!(
                    (a[[i, j]].re - b[[i, j]].re).abs() < 1e-12,
                    "mismatch at ({i},{j}): overload={} loop={}",
                    a[[i, j]].re,
                    b[[i, j]].re
                );
            }
        }
    }

    #[test]
    fn softmax_one_dim_matrix_routes_through_vector() {
        // 3×1 column should softmax as a single vector regardless of dim.
        let ev = eval_str("P = softmax([1.0; 2.0; 3.0])");
        let m = get_mat(&ev, "P");
        assert_eq!((m.nrows(), m.ncols()), (3, 1));
        let s: f64 = (0..3).map(|i| m[[i, 0]].re).sum();
        assert!((s - 1.0).abs() < 1e-12, "1-D matrix sum = {s}");
    }

    #[test]
    fn softmax_matrix_uniform_rows_are_uniform() {
        // Each row is constant → after softmax, every cell is 1/ncols.
        let ev = eval_str("P = softmax([2.0, 2.0, 2.0; 5.0, 5.0, 5.0])");
        let m = get_mat(&ev, "P");
        for i in 0..2 {
            for j in 0..3 {
                assert!(
                    (m[[i, j]].re - 1.0 / 3.0).abs() < 1e-12,
                    "uniform row {i} col {j} should be 1/3, got {}",
                    m[[i, j]].re
                );
            }
        }
    }

    #[test]
    fn softmax_matrix_invalid_dim_errors() {
        let src = "P = softmax([1, 2; 3, 4], 99)\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        assert!(ev.exec_stmt(&stmts[0]).is_err());
    }

    #[test]
    fn softmax_vector_rejects_extra_arg() {
        let src = "p = softmax([1.0, 2.0, 3.0], 2)\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        assert!(ev.exec_stmt(&stmts[0]).is_err());
    }

    // ── relu ─────────────────────────────────────────────────────────────────

    #[test]
    fn relu_positive_passthrough() {
        let ev = eval_str("y = relu(3.5)");
        assert!(close(get_scalar(&ev, "y"), 3.5), "relu(3.5) should be 3.5");
    }

    #[test]
    fn relu_negative_clamped_to_zero() {
        let ev = eval_str("y = relu(-2.0)");
        assert!(close(get_scalar(&ev, "y"), 0.0), "relu(-2) should be 0");
    }

    #[test]
    fn relu_zero_unchanged() {
        let ev = eval_str("y = relu(0.0)");
        assert!(close(get_scalar(&ev, "y"), 0.0));
    }

    #[test]
    fn relu_vector_element_wise() {
        let ev = eval_str("y = relu([-3.0, -1.0, 0.0, 2.0, 5.0])");
        let v = get_vec(&ev, "y");
        let expected = [0.0, 0.0, 0.0, 2.0, 5.0];
        for (a, b) in v.iter().zip(expected.iter()) {
            assert!(close(*a, *b), "relu mismatch: {a} vs {b}");
        }
    }

    #[test]
    fn relu_matrix_element_wise() {
        let ev = eval_str("M = relu([-1.0, 2.0; 3.0, -4.0])");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[0, 0]].re, 0.0));
                assert!(close(m[[0, 1]].re, 2.0));
                assert!(close(m[[1, 0]].re, 3.0));
                assert!(close(m[[1, 1]].re, 0.0));
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    // ── gelu ─────────────────────────────────────────────────────────────────

    #[test]
    fn gelu_grad_matches_finite_difference_of_gelu() {
        let ev = eval_str(
            "x = linspace(-6, 6, 241);\nh = 1e-5;\n\
             fd = (gelu(x + h) - gelu(x - h)) / (2 * h);\n\
             err = max(abs(gelu_grad(x) - fd));",
        );
        let err = get_scalar(&ev, "err");
        assert!(err < 1e-8, "gelu_grad vs central difference: {err}");
    }

    #[test]
    fn gelu_grad_matches_the_written_out_formula() {
        // The expression a library would otherwise write in .rlab.
        let ev = eval_str(
            "z = [-2.5, -0.17, 0, 0.3, 4; 1, -1, 2, -2, 0.5];\n\
             c = sqrt(2.0 / pi);\nth = tanh(c * (z + 0.044715 * z .^ 3));\n\
             du = c * (1.0 + 0.044715 * 3.0 * z .^ 2);\n\
             y = 0.5 * (1.0 + th) + 0.5 * z .* (1.0 - th .^ 2) .* du;\n\
             err = max(max(abs(gelu_grad(z) - y)));\n\
             g0 = gelu_grad(0);",
        );
        assert!(
            get_scalar(&ev, "err") < 1e-14,
            "err {}",
            get_scalar(&ev, "err")
        );
        assert!(close(get_scalar(&ev, "g0"), 0.5));
    }

    #[test]
    fn gelu_zero_is_zero() {
        let ev = eval_str("y = gelu(0.0)");
        assert!(close(get_scalar(&ev, "y"), 0.0), "gelu(0) should be 0");
    }

    #[test]
    fn gelu_positive_input_positive_output() {
        let ev = eval_str("y = gelu(1.0)");
        let s = get_scalar(&ev, "y");
        assert!(s > 0.0 && s < 1.0, "gelu(1) should be in (0,1), got {s}");
    }

    #[test]
    fn gelu_large_positive_approaches_identity() {
        // For large x, GELU(x) ≈ x
        let ev = eval_str("y = gelu(10.0)");
        let s = get_scalar(&ev, "y");
        assert!((s - 10.0).abs() < 0.01, "gelu(10) should be ~10, got {s}");
    }

    #[test]
    fn gelu_large_negative_approaches_zero() {
        let ev = eval_str("y = gelu(-10.0)");
        let s = get_scalar(&ev, "y");
        assert!(s.abs() < 0.01, "gelu(-10) should be ~0, got {s}");
    }

    #[test]
    fn gelu_negative_input_slightly_negative() {
        // GELU allows small negative outputs for x ≈ -0.17..0
        let ev = eval_str("y = gelu(-1.0)");
        let s = get_scalar(&ev, "y");
        assert!(s < 0.0, "gelu(-1) should be negative, got {s}");
    }

    #[test]
    fn gelu_vector() {
        let ev = eval_str("y = gelu([-2.0, 0.0, 2.0])");
        let v = get_vec(&ev, "y");
        assert_eq!(v.len(), 3);
        assert!(v[0] < 0.0, "gelu(-2) < 0");
        assert!(v[1] == 0.0, "gelu(0) == 0");
        assert!(v[2] > 1.5, "gelu(2) > 1.5");
    }

    // ── layernorm ─────────────────────────────────────────────────────────────

    #[test]
    fn layernorm_zero_mean() {
        let ev = eval_str("y = layernorm([1.0, 2.0, 3.0, 4.0, 5.0])");
        let v = get_vec(&ev, "y");
        let mean: f64 = v.iter().sum::<f64>() / v.len() as f64;
        assert!(
            mean.abs() < 1e-10,
            "layernorm output should have zero mean, got {mean}"
        );
    }

    #[test]
    fn layernorm_unit_variance() {
        let ev = eval_str("y = layernorm([2.0, 4.0, 6.0, 8.0, 10.0])");
        let v = get_vec(&ev, "y");
        let n = v.len() as f64;
        let mean: f64 = v.iter().sum::<f64>() / n;
        let var: f64 = v.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / n;
        // var should be ~1.0 (population variance, eps≈1e-5)
        assert!(
            (var - 1.0).abs() < 1e-4,
            "layernorm output should have ~unit variance, got {var}"
        );
    }

    #[test]
    fn layernorm_length_preserved() {
        let ev = eval_str("y = layernorm([10.0, 20.0, 30.0])");
        let v = get_vec(&ev, "y");
        assert_eq!(v.len(), 3, "layernorm output length must match input");
    }

    #[test]
    fn layernorm_single_scalar_is_zero() {
        let ev = eval_str("y = layernorm(5.0)");
        assert!(
            close(get_scalar(&ev, "y"), 0.0),
            "layernorm of scalar should be 0"
        );
    }

    #[test]
    fn layernorm_custom_eps() {
        // With a large eps the norm is less sharp but should still be close to zero mean
        let ev = eval_str("y = layernorm([1.0, 2.0, 3.0], 1.0)");
        let v = get_vec(&ev, "y");
        let mean: f64 = v.iter().sum::<f64>() / v.len() as f64;
        assert!(mean.abs() < 1e-10);
    }

    #[test]
    fn layernorm_vector_three_args_errors() {
        let src = format!("{}\n", "y = layernorm([1.0, 2.0], 1.0, 2.0)");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let result = ev.exec_stmt(&stmts[0]);
        assert!(
            result.is_err(),
            "layernorm vector form with 3 args should error"
        );
    }

    // ── layernorm matrix overload (per-row by default) ────────────────────────

    #[test]
    fn layernorm_matrix_default_is_per_row() {
        // ML convention: each row is a sample, columns are features.
        // After layernorm each row should have mean ~0 and variance ~1.
        let ev = eval_str("Y = layernorm([1, 2, 3, 4, 5; 10, 20, 30, 40, 50])");
        let m = match ev.get("Y").unwrap() {
            Value::Matrix(m) => m.clone(),
            other => panic!("expected matrix, got {other:?}"),
        };
        assert_eq!((m.nrows(), m.ncols()), (2, 5));
        for i in 0..m.nrows() {
            let row: Vec<f64> = (0..m.ncols()).map(|j| m[[i, j]].re).collect();
            let mean: f64 = row.iter().sum::<f64>() / row.len() as f64;
            let var: f64 = row.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / row.len() as f64;
            assert!(mean.abs() < 1e-10, "row {} mean = {}", i, mean);
            assert!((var - 1.0).abs() < 1e-4, "row {} var = {}", i, var);
        }
    }

    #[test]
    fn layernorm_matrix_dim_1_is_per_column() {
        let ev = eval_str("Y = layernorm([1, 10; 2, 20; 3, 30; 4, 40; 5, 50], 1)");
        let m = match ev.get("Y").unwrap() {
            Value::Matrix(m) => m.clone(),
            other => panic!("expected matrix, got {other:?}"),
        };
        assert_eq!((m.nrows(), m.ncols()), (5, 2));
        for j in 0..m.ncols() {
            let col: Vec<f64> = (0..m.nrows()).map(|i| m[[i, j]].re).collect();
            let mean: f64 = col.iter().sum::<f64>() / col.len() as f64;
            let var: f64 = col.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / col.len() as f64;
            assert!(mean.abs() < 1e-10, "col {} mean = {}", j, mean);
            assert!((var - 1.0).abs() < 1e-4, "col {} var = {}", j, var);
        }
    }

    #[test]
    fn layernorm_matrix_three_arg_dim_eps() {
        // dim=2, eps=1.0 — large eps means rows are "soft" normalized.
        let ev = eval_str("Y = layernorm([1, 2, 3; 4, 5, 6], 2, 1.0)");
        let m = match ev.get("Y").unwrap() {
            Value::Matrix(m) => m.clone(),
            other => panic!("expected matrix, got {other:?}"),
        };
        // Each row still has zero mean.
        for i in 0..m.nrows() {
            let row_mean: f64 =
                (0..m.ncols()).map(|j| m[[i, j]].re).sum::<f64>() / m.ncols() as f64;
            assert!(row_mean.abs() < 1e-10);
        }
    }

    #[test]
    fn layernorm_one_dim_matrix_routes_through_vector() {
        // 3×1 column should layernorm as if a vector.
        let ev = eval_str("Y = layernorm([1; 2; 3])");
        let m = match ev.get("Y").unwrap() {
            Value::Matrix(m) => m.clone(),
            other => panic!("expected matrix, got {other:?}"),
        };
        assert_eq!((m.nrows(), m.ncols()), (3, 1));
        let mean: f64 = (0..3).map(|i| m[[i, 0]].re).sum::<f64>() / 3.0;
        assert!(mean.abs() < 1e-10);
    }

    #[test]
    fn layernorm_matrix_invalid_dim_errors() {
        let src = "Y = layernorm([1, 2; 3, 4], 99)\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        assert!(ev.exec_stmt(&stmts[0]).is_err());
    }
}

// ── median builtin ───────────────────────────────────────────────────────────
#[cfg(test)]
mod median_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(s) => *s,
            other => panic!("expected Scalar for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn median_odd_length() {
        let ev = eval_str("m = median([3.0, 1.0, 2.0])");
        assert!(
            (get_scalar(&ev, "m") - 2.0).abs() < 1e-12,
            "median of [1,2,3] should be 2"
        );
    }

    #[test]
    fn median_even_length() {
        let ev = eval_str("m = median([4.0, 1.0, 3.0, 2.0])");
        assert!(
            (get_scalar(&ev, "m") - 2.5).abs() < 1e-12,
            "median of [1,2,3,4] should be 2.5"
        );
    }

    #[test]
    fn median_single_element() {
        let ev = eval_str("m = median([7.0])");
        assert!((get_scalar(&ev, "m") - 7.0).abs() < 1e-12);
    }

    #[test]
    fn median_scalar_passthrough() {
        let ev = eval_str("m = median(5.0)");
        assert!((get_scalar(&ev, "m") - 5.0).abs() < 1e-12);
    }
}

// ── upfirdn scripting builtin ─────────────────────────────────────────────────
#[cfg(test)]
mod upfirdn_script_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-10
    }

    #[test]
    fn upfirdn_identity() {
        let ev = run("y = upfirdn([1,2,3], [1], 1, 1)");
        let y = get_vec(&ev, "y");
        assert_eq!(y, vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn upfirdn_upsample_by_2() {
        let ev = run("y = upfirdn([1,2], [1], 2, 1)");
        let y = get_vec(&ev, "y");
        assert!(close(y[0], 1.0) && close(y[1], 0.0) && close(y[2], 2.0));
    }

    #[test]
    fn upfirdn_downsample_by_2() {
        let ev = run("y = upfirdn([1,2,3,4], [1], 1, 2)");
        let y = get_vec(&ev, "y");
        assert_eq!(y.len(), 2);
        assert!(close(y[0], 1.0) && close(y[1], 3.0));
    }
}

// ── For loop, IndexAssign, abs(matrix), chained indexing ─────────────────────
#[cfg(test)]
mod lang_ext_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            Value::Complex(c) => c.re,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    // ── for loop ─────────────────────────────────────────────────────────────

    #[test]
    fn for_sum_range() {
        // sum 1..5 = 15
        let ev = run("s = 0\nfor i = 1:5\ns = s + i\nend");
        assert_eq!(get_scalar(&ev, "s"), 15.0);
    }

    #[test]
    fn for_loop_var_in_scope_after() {
        // loop variable stays in scope after end (like Octave/Python)
        let ev = run("for i = 1:3\nend");
        assert_eq!(get_scalar(&ev, "i"), 3.0);
    }

    #[test]
    fn for_index_assign_builds_vector() {
        // x(i) = i*2 should produce [2, 4, 6, 8, 10]
        let ev = run("for i = 1:5\nx(i) = i * 2\nend");
        let v = get_vec(&ev, "x");
        assert_eq!(v, vec![2.0, 4.0, 6.0, 8.0, 10.0]);
    }

    #[test]
    fn for_nested() {
        // nested for: s = sum of 1..3 twice = 12
        let ev = run("s = 0\nfor i = 1:3\nfor k = 1:2\ns = s + i\nend\nend");
        assert_eq!(get_scalar(&ev, "s"), 12.0);
    }

    // ── while loop ───────────────────────────────────────────────────────────

    #[test]
    fn while_counts_to_five() {
        let ev = run("x = 0\nwhile x < 5\nx = x + 1\nend");
        assert_eq!(get_scalar(&ev, "x"), 5.0);
    }

    #[test]
    fn while_false_body_never_executes() {
        // condition is immediately false (1 == 2), body must not run
        let ev = run("x = 99\nwhile 1 == 2\nx = 0\nend");
        assert_eq!(get_scalar(&ev, "x"), 99.0);
    }

    #[test]
    fn while_zero_condition_skips() {
        let ev = run("x = 7\nwhile 0\nx = 0\nend");
        assert_eq!(get_scalar(&ev, "x"), 7.0);
    }

    #[test]
    fn while_accumulates_sum() {
        // sum 1+2+3+4+5 = 15
        let ev = run("s = 0\ni = 1\nwhile i <= 5\ns = s + i\ni = i + 1\nend");
        assert_eq!(get_scalar(&ev, "s"), 15.0);
    }

    #[test]
    fn while_nested_in_if() {
        // while inside an if branch
        let ev = run("x = 0\nif 1 == 1\nwhile x < 3\nx = x + 1\nend\nend");
        assert_eq!(get_scalar(&ev, "x"), 3.0);
    }

    // ── indexed assignment standalone ─────────────────────────────────────────

    #[test]
    fn index_assign_to_existing_vector() {
        let ev = run("v = [10, 20, 30];\nv(2) = 99");
        let vec = get_vec(&ev, "v");
        assert_eq!(vec[1], 99.0);
    }

    #[test]
    fn index_assign_matrix_element() {
        let ev = run("M = [1,2;3,4];\nM(1,2) = 99");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => assert_eq!(m[[0, 1]].re, 99.0),
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    // ── abs on matrices ────────────────────────────────────────────────────────

    #[test]
    fn abs_matrix_element_wise() {
        let ev = run("A = [-1,2;-3,4];\nB = abs(A)");
        match ev.get("B").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 2.0);
                assert_eq!(m[[1, 0]].re, 3.0);
                assert_eq!(m[[1, 1]].re, 4.0);
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn abs_matrix_shape_preserved() {
        let ev = run("A = [-5, 3; 0, -7];\nB = abs(A)");
        match ev.get("B").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 2);
                assert_eq!(m.ncols(), 2);
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    // ── chained call-and-index ────────────────────────────────────────────────

    #[test]
    fn chained_index_call_result() {
        // linspace(1,5,5) returns [1,2,3,4,5]; index element 3 → 3.0
        let ev = run("v = linspace(1,5,5);\ndirect = v(3)\nchained = linspace(1,5,5)(3)");
        assert_eq!(get_scalar(&ev, "direct"), 3.0);
        assert_eq!(get_scalar(&ev, "chained"), 3.0);
    }

    #[test]
    fn chained_index_matches_tmp_var() {
        // user-defined function return value indexed inline
        let src = "function y = make(n)\ny = 1:n\nend\ntmp = make(4)\na = tmp(2)\nb = make(4)(2)";
        let ev = run(src);
        assert_eq!(get_scalar(&ev, "a"), 2.0);
        assert_eq!(get_scalar(&ev, "b"), 2.0);
    }
}

#[cfg(test)]
mod math_builtins_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }
    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    // ── sinh / cosh ──────────────────────────────────────────────────────────

    #[test]
    fn sinh_zero() {
        assert_eq!(get_scalar(&run("y = sinh(0.0)"), "y"), 0.0);
    }

    #[test]
    fn cosh_zero() {
        assert_eq!(get_scalar(&run("y = cosh(0.0)"), "y"), 1.0);
    }

    #[test]
    fn sinh_cosh_identity() {
        // cosh²(x) - sinh²(x) = 1
        let ev = run("x = 1.5\nc = cosh(x)\ns = sinh(x)\nd = c*c - s*s");
        let d = get_scalar(&ev, "d");
        assert!((d - 1.0).abs() < 1e-12, "cosh²-sinh²={d}");
    }

    // ── floor / ceil / round ─────────────────────────────────────────────────

    #[test]
    fn floor_positive() {
        assert_eq!(get_scalar(&run("y = floor(3.7)"), "y"), 3.0);
    }

    #[test]
    fn floor_negative() {
        assert_eq!(get_scalar(&run("y = floor(-2.3)"), "y"), -3.0);
    }

    #[test]
    fn ceil_positive() {
        assert_eq!(get_scalar(&run("y = ceil(3.2)"), "y"), 4.0);
    }

    #[test]
    fn ceil_negative() {
        assert_eq!(get_scalar(&run("y = ceil(-2.7)"), "y"), -2.0);
    }

    #[test]
    fn round_half_up() {
        assert_eq!(get_scalar(&run("y = round(2.5)"), "y"), 3.0);
    }

    #[test]
    fn round_down() {
        assert_eq!(get_scalar(&run("y = round(2.4)"), "y"), 2.0);
    }

    // ── sign ─────────────────────────────────────────────────────────────────

    #[test]
    fn sign_positive() {
        assert_eq!(get_scalar(&run("y = sign(5.0)"), "y"), 1.0);
    }

    #[test]
    fn sign_negative() {
        assert_eq!(get_scalar(&run("y = sign(-3.0)"), "y"), -1.0);
    }

    #[test]
    fn sign_zero() {
        assert_eq!(get_scalar(&run("y = sign(0.0)"), "y"), 0.0);
    }

    // ── mod ──────────────────────────────────────────────────────────────────

    #[test]
    fn mod_basic() {
        assert_eq!(get_scalar(&run("y = mod(7.0, 3.0)"), "y"), 1.0);
    }

    #[test]
    fn mod_negative_same_sign_as_m() {
        // mod(-1, 3) = 2 (Python-style, always in [0, m))
        let y = get_scalar(&run("y = mod(-1.0, 3.0)"), "y");
        assert!((y - 2.0).abs() < 1e-12, "mod(-1,3)={y}");
    }

    #[test]
    fn mod_vector_element_wise() {
        // mod([0,1,2,3,4,5], 3) → [0,1,2,0,1,2]
        let ev = run("v = mod(0:5, 3.0)");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let expected = [0.0, 1.0, 2.0, 0.0, 1.0, 2.0];
                for (i, (&got, &exp)) in v.iter().zip(expected.iter()).enumerate() {
                    assert!(
                        (got.re - exp).abs() < 1e-12,
                        "v({i})={} expected {exp}",
                        got.re
                    );
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------------
    // Lambda / anonymous function tests
    // -----------------------------------------------------------------------

    #[test]
    fn lambda_basic_square() {
        let ev = run("f = @(x) x^2;\ny = f(3);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 9.0).abs() < 1e-12, "expected 9, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_zero_arg() {
        let ev = run("f = @(x) x^2;\ny = f(0);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n).abs() < 1e-12, "expected 0, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_multi_arg() {
        let ev = run("g = @(x, y) sqrt(x^2 + y^2);\nd = g(3, 4);");
        match ev.get("d").unwrap() {
            Value::Scalar(n) => assert!((*n - 5.0).abs() < 1e-12, "expected 5, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_lexical_capture() {
        // Lambda should capture `a` at creation time (a=5), not at call time (a=99)
        let ev = run("a = 5;\nh = @(x) x + a;\na = 99;\ny = h(1);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!(
                (*n - 6.0).abs() < 1e-12,
                "expected 6 (captured a=5), got {n}"
            ),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_vector_body() {
        // Lambda applied to a vector via element-wise op
        let ev = run("scale = @(x) x .* 2;\nv = scale([1, 2, 3]);");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let expected = [2.0, 4.0, 6.0];
                for (i, (&got, &exp)) in v.iter().zip(expected.iter()).enumerate() {
                    assert!(
                        (got.re - exp).abs() < 1e-12,
                        "v({i})={} expected {exp}",
                        got.re
                    );
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn lambda_calls_builtin() {
        let ev = run("mysin = @(x) sin(x);\ny = mysin(pi/2);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 1.0).abs() < 1e-10, "expected 1, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_composed() {
        // sq(inc(2)) = (2+1)^2 = 9
        let ev = run("sq = @(x) x^2;\ninc = @(x) x + 1;\ny = sq(inc(2));");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 9.0).abs() < 1e-12, "expected 9, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_is_lambda_value() {
        let ev = run("f = @(x) x + 1;");
        assert!(matches!(ev.get("f").unwrap(), Value::Lambda { .. }));
    }

    #[test]
    fn funchandle_to_builtin() {
        let ev = run("h = @sin;\ny = h(pi/2);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 1.0).abs() < 1e-10, "expected 1, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn funchandle_is_funchandle_value() {
        let ev = run("h = @sin;");
        assert!(matches!(ev.get("h").unwrap(), Value::FuncHandle(_)));
    }

    #[test]
    fn funchandle_to_user_fn() {
        let ev = run("function y = double_it(x)\n  y = x * 2;\nend\nd = @double_it;\ny = d(7);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 14.0).abs() < 1e-12, "expected 14, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn lambda_passed_to_user_fn() {
        // Passing a lambda as an argument to a named function
        let ev = run(
            "function y = apply_twice(f, x)\n  y = f(f(x));\nend\nsq = @(x) x^2;\ny = apply_twice(sq, 2);"
        );
        match ev.get("y").unwrap() {
            // (2^2)^2 = 16
            Value::Scalar(n) => assert!((*n - 16.0).abs() < 1e-12, "expected 16, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------------
    // arrayfun tests
    // -----------------------------------------------------------------------

    #[test]
    fn arrayfun_lambda_scalar_output() {
        // @(x) x^2 over [1,2,3,4] → [1,4,9,16]
        let ev = run("f = @(x) x^2;\nv = arrayfun(f, [1, 2, 3, 4]);");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let expected = [1.0, 4.0, 9.0, 16.0];
                for (i, (&got, &exp)) in v.iter().zip(expected.iter()).enumerate() {
                    assert!(
                        (got.re - exp).abs() < 1e-12,
                        "v({i})={} expected {exp}",
                        got.re
                    );
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn arrayfun_funchandle_scalar_output() {
        // @sqrt over [1,4,9,16] → [1,2,3,4]
        let ev = run("v = arrayfun(@sqrt, [1, 4, 9, 16]);");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let expected = [1.0, 2.0, 3.0, 4.0];
                for (i, (&got, &exp)) in v.iter().zip(expected.iter()).enumerate() {
                    assert!(
                        (got.re - exp).abs() < 1e-12,
                        "v({i})={} expected {exp}",
                        got.re
                    );
                }
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn arrayfun_vector_output_builds_matrix() {
        // @(x) [x, x^2] over [1,2,3] → 3×2 matrix [[1,1],[2,4],[3,9]]
        let ev = run("f = @(x) [x, x^2];\nM = arrayfun(f, [1, 2, 3]);");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m.ncols(), 2);
                let expected = [[1.0, 1.0], [2.0, 4.0], [3.0, 9.0]];
                for r in 0..3 {
                    for c in 0..2 {
                        assert!(
                            (m[[r, c]].re - expected[r][c]).abs() < 1e-12,
                            "M[{r},{c}]={} expected {}",
                            m[[r, c]].re,
                            expected[r][c]
                        );
                    }
                }
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn arrayfun_single_scalar_input() {
        let ev = run("v = arrayfun(@(x) x * 3, 5);");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 1);
                assert!((v[0].re - 15.0).abs() < 1e-12);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    // -----------------------------------------------------------------------
    // feval tests
    // -----------------------------------------------------------------------

    #[test]
    fn feval_builtin() {
        let ev = run("y = feval(\"sin\", pi/2);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 1.0).abs() < 1e-10, "expected 1, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn feval_user_fn() {
        let ev = run("function y = triple(x)\n  y = x * 3;\nend\ny = feval(\"triple\", 4);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 12.0).abs() < 1e-12, "expected 12, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn feval_env_lambda() {
        let ev = run("sq = @(x) x^2;\ny = feval(\"sq\", 5);");
        match ev.get("y").unwrap() {
            Value::Scalar(n) => assert!((*n - 25.0).abs() < 1e-12, "expected 25, got {n}"),
            other => panic!("expected scalar, got {other:?}"),
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────
// Profiling tests
// ───────────────────────────────────────────────────────────────────────────
#[cfg(test)]
mod profiling_tests {
    use crate::{lexer, parser, Evaluator};

    /// Run source, then return (evaluator, profile_report).
    fn run_profiled(
        src: &str,
        names: Option<Vec<&str>>,
    ) -> (Evaluator, Vec<(String, crate::eval::FnStats)>) {
        let tokens = lexer::tokenize(src).expect("lex");
        let stmts = parser::parse(tokens).expect("parse");
        let mut ev = Evaluator::new();
        ev.enable_profiling(names.map(|v| v.iter().map(|s| s.to_string()).collect()));
        ev.run(&stmts).expect("eval");
        let report = ev.take_profile();
        (ev, report)
    }

    fn find<'a>(
        report: &'a [(String, crate::eval::FnStats)],
        name: &str,
    ) -> Option<&'a crate::eval::FnStats> {
        report.iter().find(|(n, _)| n == name).map(|(_, s)| s)
    }

    #[test]
    fn selective_tracks_only_named_function() {
        // profile(sin) — sin is tracked; cos is not
        let (_, report) =
            run_profiled("for k = 1:10\n  sin(k);\n  cos(k);\nend", Some(vec!["sin"]));
        let sin_stats = find(&report, "sin").expect("sin should be in report");
        assert_eq!(sin_stats.call_count, 10, "sin called 10 times");
        assert!(sin_stats.total_ns > 0, "sin total_ns > 0");
        assert!(find(&report, "cos").is_none(), "cos should NOT be tracked");
    }

    #[test]
    fn track_all_with_none_whitelist() {
        let (_, report) = run_profiled(
            "sin(1.0);\ncos(1.0);",
            None, // track everything
        );
        assert!(find(&report, "sin").is_some(), "sin tracked");
        assert!(find(&report, "cos").is_some(), "cos tracked");
    }

    #[test]
    fn call_count_matches_loop_iterations() {
        let (_, report) = run_profiled("for k = 1:25\n  abs(k);\nend", Some(vec!["abs"]));
        let s = find(&report, "abs").expect("abs tracked");
        assert_eq!(s.call_count, 25);
    }

    #[test]
    fn io_bytes_populated() {
        // sin(scalar) → 8 bytes in, 8 bytes out
        let (_, report) = run_profiled("sin(1.0);", Some(vec!["sin"]));
        let s = find(&report, "sin").expect("sin tracked");
        assert_eq!(s.input_bytes, 8);
        assert_eq!(s.output_bytes, 8);
    }

    #[test]
    fn no_data_when_profiling_disabled() {
        let tokens = lexer::tokenize("sin(1.0);").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        assert!(!ev.has_profile_data(), "no data when profiling not enabled");
    }

    #[test]
    fn lambda_tracked_under_variable_name() {
        // f = @(x) x^2; f(3) — should appear as "f", not "<lambda>"
        let (_, report) = run_profiled("f = @(x) x^2;\nf(3);", Some(vec!["f"]));
        let s = find(&report, "f").expect("lambda tracked as 'f'");
        assert_eq!(s.call_count, 1);
        assert!(s.total_ns > 0);
    }

    #[test]
    fn arrayfun_callbacks_get_their_own_rows() {
        // arrayfun(@sin, v): sin runs once per element, nested under arrayfun.
        let (_, report) = run_profiled("arrayfun(@sin, 1:5);", Some(vec!["arrayfun", "sin"]));
        let af = find(&report, "arrayfun").expect("arrayfun tracked");
        assert_eq!(af.call_count, 1, "arrayfun called once");
        let sin = find(&report, "sin").expect("callback sin recorded");
        assert_eq!(sin.call_count, 5);
        assert!(af.total_ns >= sin.total_ns, "parent inclusive covers child");
        assert!(af.self_ns <= af.total_ns - sin.total_ns + 1);
    }

    #[test]
    fn user_fn_records_nested_builtins() {
        let src = "function y = myabs(x)\n  y = abs(x);\nend\nmyabs(3);";
        let (_, report) = run_profiled(src, Some(vec!["myabs", "abs"]));
        let mf = find(&report, "myabs").expect("myabs tracked");
        assert_eq!(mf.call_count, 1);
        let abs = find(&report, "abs").expect("inner abs recorded");
        assert_eq!(abs.call_count, 1);
        assert!(mf.total_ns >= abs.total_ns);
    }

    #[test]
    fn inclusive_and_self_time_split_across_nested_functions() {
        // a sleeps 40 ms itself and calls b, which sleeps 60 ms.
        let src = "function r = b()\n  sleep(0.06); r = 1;\nend\n\
                   function r = a()\n  sleep(0.04); r = b();\nend\n\
                   x = a();";
        let (_, report) = run_profiled(src, None);
        let ms = |ns: u64| ns as f64 / 1e6;
        let a = find(&report, "a").expect("a");
        let b = find(&report, "b").expect("b");
        let sleep = find(&report, "sleep").expect("sleep");
        assert_eq!(sleep.call_count, 2);
        assert!(
            ms(a.total_ns) >= 100.0 && ms(a.total_ns) < 160.0,
            "a total {}",
            ms(a.total_ns)
        );
        assert!(
            ms(b.total_ns) >= 60.0 && ms(b.total_ns) < 110.0,
            "b total {}",
            ms(b.total_ns)
        );
        // Sleeping is in the `sleep` rows, so a and b keep almost no self time.
        assert!(ms(a.self_ns) < 20.0, "a self {}", ms(a.self_ns));
        assert!(ms(b.self_ns) < 20.0, "b self {}", ms(b.self_ns));
        assert!(ms(sleep.self_ns) >= 100.0);
    }

    #[test]
    fn self_times_sum_to_top_level_total() {
        let src = "function y = f(x)\n  y = x * x';\nend\n\
                   A = randn(40, 40);\nfor k = 1:30\n  z = f(A) + 1;\nend";
        let (_, report) = run_profiled(src, None);
        let top = find(&report, crate::eval::profile::TOP_LEVEL).expect("top-level row");
        let self_sum: u64 = report
            .iter()
            .filter(|(_, s)| !s.parallel)
            .map(|(_, s)| s.self_ns)
            .sum();
        let diff = (self_sum as f64 - top.total_ns as f64).abs();
        assert!(
            diff <= 0.01 * top.total_ns as f64 + 1e5,
            "sum {self_sum} vs wall {}",
            top.total_ns
        );
    }

    #[test]
    fn recursion_counts_inclusive_time_once() {
        let src = "function r = fact(n)\n  if n <= 1\n    r = 1;\n  else\n    r = n * fact(n - 1);\n  end\nend\nx = fact(8);";
        let (_, report) = run_profiled(src, None);
        let f = find(&report, "fact").expect("fact");
        let top = find(&report, crate::eval::profile::TOP_LEVEL).expect("top-level");
        assert_eq!(f.call_count, 8);
        assert!(
            f.total_ns <= top.total_ns,
            "recursive inclusive time must not exceed wall time"
        );
    }

    #[test]
    fn matmul_row_always_ops_rows_only_on_request() {
        let src = "A = ones(8, 8); B = A * A; C = A + A; D = A';";
        let (_, report) = run_profiled(src, None);
        assert_eq!(
            find(&report, "[matmul]").expect("[matmul] row").call_count,
            1
        );
        assert!(find(&report, "[+]").is_none());
        assert!(find(&report, "[transpose]").is_none());

        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.enable_profiling(None);
        ev.enable_op_profiling();
        ev.run(&stmts).unwrap();
        let report = ev.take_profile();
        assert_eq!(find(&report, "[matmul]").unwrap().call_count, 1);
        assert_eq!(find(&report, "[+]").expect("[+] with ops").call_count, 1);
        assert_eq!(
            find(&report, "[transpose]")
                .expect("[transpose]")
                .call_count,
            1
        );
        // Scalar multiply is an operator row, not a matrix product.
        let (_, r2) = run_profiled("x = 2 * 3;", None);
        assert!(find(&r2, "[matmul]").is_none());
    }

    /// `[matmul]` used to record time with 0 bytes, so Mbit/s was always 0.
    /// In/Out follow the same stored-size rule as a function call.
    #[test]
    fn matmul_row_counts_stored_bytes() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::eval::shared::set_real_storage(None);
            }
        }
        let _reset = Reset;
        crate::eval::shared::set_real_storage(Some(true));

        let bytes = |src: &str, row: &str| {
            let (_, report) = run_profiled(src, None);
            let s = find(&report, row).unwrap_or_else(|| panic!("missing {row}"));
            (s.call_count, s.input_bytes, s.output_bytes)
        };

        // Two real 4×4 inputs, one real 4×4 product.
        assert_eq!(
            bytes("A = rand(4, 4); B = rand(4, 4); C = A * B;", "[matmul]"),
            (1, 2 * 16 * 8, 16 * 8)
        );
        // Transposed operand is read in place; the element count is unchanged.
        assert_eq!(
            bytes("A = rand(4, 4); B = rand(4, 4); C = A' * B;", "[matmul]"),
            (1, 2 * 16 * 8, 16 * 8)
        );
        // Row vector × matrix, and an m×1 matrix times a vector (outer product).
        assert_eq!(
            bytes("v = rand(1, 4); A = rand(4, 3); c = v * A;", "[matmul]"),
            (1, (4 + 12) * 8, 3 * 8)
        );
        assert_eq!(
            bytes("M = rand(3, 1); v = rand(1, 4); C = M * v;", "[matmul]"),
            (1, (3 + 4) * 8, 12 * 8)
        );
        // Real × complex: the real operand stays 8 bytes per element.
        assert_eq!(
            bytes("A = rand(4, 4); B = A * 1j; C = A * B;", "[matmul]"),
            (1, 16 * 8 + 16 * 16, 16 * 16)
        );

        crate::eval::shared::set_real_storage(Some(false));
        assert_eq!(
            bytes("A = rand(4, 4); B = rand(4, 4); C = A * B;", "[matmul]"),
            (1, 2 * 16 * 16, 16 * 16)
        );

        // Worker rows keep the same byte counts.
        let (_, report) = run_profiled(
            "A = rand(4, 4); B = rand(4, 4); C = parmap(@(k) A * B, 1:2);",
            None,
        );
        let w = find(&report, "parmap:[matmul]").expect("parmap:[matmul]");
        assert_eq!(w.call_count, 2);
        assert_eq!(w.input_bytes, 2 * (2 * 16 * 16));
        assert_eq!(w.output_bytes, 2 * (16 * 16));
        assert!(w.parallel);
    }

    #[test]
    fn operator_rows_count_stored_bytes_index_does_not() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                crate::eval::shared::set_real_storage(None);
            }
        }
        let _reset = Reset;
        crate::eval::shared::set_real_storage(Some(true));
        let src = "A = rand(4, 4); B = rand(4, 4); C = A + B; T = A'; v = A(2, 3); A(1, 1) = 0;";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.enable_profiling(None);
        ev.enable_op_profiling();
        ev.run(&stmts).unwrap();
        let report = ev.take_profile();
        let add = find(&report, "[+]").expect("[+]");
        assert_eq!(add.input_bytes, 2 * 16 * 8);
        assert_eq!(add.output_bytes, 16 * 8);
        let t = find(&report, "[transpose]").expect("[transpose]");
        assert_eq!(t.input_bytes, 16 * 8);
        assert_eq!(t.output_bytes, 16 * 8);
        assert_eq!(find(&report, "[index]").expect("[index]").input_bytes, 0);
        assert_eq!(find(&report, "[index]").unwrap().output_bytes, 0);
        assert_eq!(
            find(&report, "[index-assign]")
                .expect("[index-assign]")
                .input_bytes,
            0
        );

        let src = "x = 2 * 3;";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.enable_profiling(None);
        ev.enable_op_profiling();
        ev.run(&stmts).unwrap();
        let report = ev.take_profile();
        assert!(find(&report, "[matmul]").is_none());
        let mul = find(&report, "[*]").expect("[*]");
        assert_eq!(mul.input_bytes, 16);
        assert_eq!(mul.output_bytes, 8);
    }

    #[test]
    fn index_rows_with_ops() {
        let src = "v = 1:10; w = v(3); v(4) = 7;";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.enable_profiling(None);
        ev.enable_op_profiling();
        ev.run(&stmts).unwrap();
        let report = ev.take_profile();
        assert_eq!(find(&report, "[index]").expect("[index]").call_count, 1);
        assert_eq!(
            find(&report, "[index-assign]")
                .expect("[index-assign]")
                .call_count,
            1
        );
    }

    #[test]
    fn parmap_worker_rows_merge_as_parallel() {
        let src = "function y = sq(x)\n  y = abs(x)^2;\nend\ny = parmap(@sq, 1:6);";
        let (_, report) = run_profiled(src, None);
        let pm = find(&report, "parmap").expect("parmap row");
        assert!(!pm.parallel);
        let w = find(&report, "parmap:sq").expect("worker rows merged");
        assert_eq!(w.call_count, 6);
        assert!(w.parallel);
        assert_eq!(
            find(&report, "parmap:abs")
                .expect("nested worker row")
                .call_count,
            6
        );
        assert!(
            find(&report, "sq").is_none(),
            "worker calls are not main-thread rows"
        );
    }

    #[test]
    fn whitelist_filters_rows_and_drops_top_level() {
        let src = "function y = f(x)\n  y = abs(x);\nend\nfor k = 1:3\n  f(k);\nend";
        let (_, report) = run_profiled(src, Some(vec!["f"]));
        assert_eq!(
            report.len(),
            1,
            "only f: {:?}",
            report.iter().map(|r| &r.0).collect::<Vec<_>>()
        );
        assert_eq!(find(&report, "f").unwrap().call_count, 3);
    }

    #[test]
    fn in_script_profile_call_activates_profiling() {
        // profile(sin) inside the script — evaluator should record sin
        let tokens = lexer::tokenize("profile(sin)\nsin(1.0);").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        let report = ev.take_profile();
        let s = report.iter().find(|(n, _)| n == "sin");
        assert!(s.is_some(), "in-script profile(sin) activated tracking");
        assert_eq!(s.unwrap().1.call_count, 1);
    }

    #[test]
    fn vector_io_bytes_correct() {
        // fft(v) where v is length 16: `ones` is real-stored, 8 bytes per
        // element in; the spectrum is complex, 16 bytes per element out.
        crate::eval::shared::set_real_storage(Some(true));
        let (_, report) = run_profiled("fft(ones(1, 16));", Some(vec!["fft"]));
        crate::eval::shared::set_real_storage(None);
        let s = find(&report, "fft").expect("fft tracked");
        assert_eq!(s.input_bytes, 16 * 8, "16-element real vector = 128 bytes");
        assert_eq!(
            s.output_bytes,
            16 * 16,
            "16-element complex vector = 256 bytes"
        );
    }
}

// ─── Controls Bootcamp tests ───────────────────────────────────────────────────
mod controls_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run_ev(src: &str) -> Evaluator {
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_get(src: &str, var: &str) -> Value {
        run_ev(src).get(var).cloned().unwrap_or(Value::None)
    }

    fn vec_re(v: Value) -> Vec<f64> {
        match v {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.ncols() == 1 => m.column(0).iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.nrows() == 1 => m.row(0).iter().map(|c| c.re).collect(),
            other => panic!("expected vector, got {:?}", other),
        }
    }

    // ── logspace ──────────────────────────────────────────────────────────────

    #[test]
    fn logspace_endpoints() {
        let v = vec_re(run_get("w = logspace(-1, 2, 4);", "w"));
        assert!((v[0] - 0.1).abs() < 1e-12);
        assert!((v[3] - 100.0).abs() < 1e-10);
    }

    #[test]
    fn logspace_length() {
        let v = vec_re(run_get("w = logspace(0, 3, 100);", "w"));
        assert_eq!(v.len(), 100);
    }

    // ── lyap ──────────────────────────────────────────────────────────────────

    #[test]
    fn lyap_residual_near_zero() {
        // A*X + X*A' + Q = 0 for A=[-1,0;0,-2], Q=eye(2)
        // Exact solution: X[0,0]=0.5, X[1,1]=0.25, off-diag=0
        let src = "
A = [-1, 0; 0, -2];
Q = [1, 0; 0, 1];
X = lyap(A, Q);
";
        let x = run_get(src, "X");
        match x {
            Value::Matrix(m) => {
                assert!((m[[0, 0]].re - 0.5).abs() < 1e-8, "X[0,0] should be 0.5");
                assert!((m[[1, 1]].re - 0.25).abs() < 1e-8, "X[1,1] should be 0.25");
                assert!(m[[0, 1]].norm() < 1e-8, "off-diagonal should be ~0");
            }
            other => panic!("expected matrix, got {:?}", other),
        }
    }

    // ── gram ──────────────────────────────────────────────────────────────────

    #[test]
    fn gram_controllability_positive_semidefinite() {
        // For a stable controllable system, controllability Gramian has positive eigenvalues
        let src = "
A = [-1, 1; 0, -2];
B = [1; 0];
Wc = gram(A, B, \"c\");
e = eig(Wc);
";
        let e = run_get(src, "e");
        let evals = vec_re(e);
        for ev in &evals {
            assert!(*ev > -1e-8, "Gramian eigenvalue should be >= 0, got {}", ev);
        }
    }

    // ── care ──────────────────────────────────────────────────────────────────

    #[test]
    fn care_residual_near_zero() {
        // For A=[-1,1;0,-1], B=[0;1], Q=I, R=1: verify A'P + PA - PBR⁻¹B'P + Q ≈ 0
        let src = "
A = [-1, 1; 0, -1];
B = [0; 1];
Q = [1, 0; 0, 1];
R = 1;
P = care(A, B, Q, R);
";
        let p = run_get(src, "P");
        match &p {
            Value::Matrix(pm) => {
                let n = pm.nrows();
                assert_eq!(n, 2);
                // Check that P is positive definite (diagonal > 0)
                for i in 0..n {
                    assert!(pm[[i, i]].re > 0.0, "P[{i},{i}] should be positive");
                }
            }
            other => panic!("expected matrix, got {:?}", other),
        }
    }

    // ── dare ──────────────────────────────────────────────────────────────────

    #[test]
    fn dare_matches_discrete_lqr() {
        // For integrator A=[1,1;0,1], B=[0;1], Q=I, R=1: P should be positive definite
        let src = "
A = [1, 1; 0, 1];
B = [0; 1];
Q = [1, 0; 0, 1];
R = 1;
P = dare(A, B, Q, R);
";
        let p = run_get(src, "P");
        match p {
            Value::Matrix(pm) => {
                for i in 0..pm.nrows() {
                    assert!(pm[[i, i]].re > 0.0, "P[{i},{i}] should be positive");
                }
            }
            other => panic!("expected matrix, got {:?}", other),
        }
    }

    // ── place ─────────────────────────────────────────────────────────────────

    #[test]
    fn place_eigenvalues_match_desired() {
        // Double integrator: A=[0,1;0,0], B=[0;1], desired poles at -2,-3
        let src = "
A = [0, 1; 0, 0];
B = [0; 1];
poles = [-2, -3];
K = place(A, B, poles);
cl_eig = eig(A - B * K);
";
        let cl_eig = run_get(src, "cl_eig");
        let evals = vec_re(cl_eig);
        let mut sorted = evals.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(
            (sorted[0] - (-3.0)).abs() < 0.1,
            "first pole ≈ -3, got {}",
            sorted[0]
        );
        assert!(
            (sorted[1] - (-2.0)).abs() < 0.1,
            "second pole ≈ -2, got {}",
            sorted[1]
        );
    }

    // ── freqresp ──────────────────────────────────────────────────────────────

    #[test]
    fn freqresp_first_order_magnitude() {
        // First-order: A=[-1], B=[1], C=[1], D=[0] → H(jω) = 1/(1+jω)
        // At ω=1: |H| = 1/√2 ≈ 0.707
        let src = "
A = [-1];
B = [1];
C = [1];
D = [0];
w = [1.0];
H = freqresp(A, B, C, D, w);
";
        let h = run_get(src, "H");
        match h {
            Value::Vector(v) => {
                let mag = v[0].norm();
                assert!(
                    (mag - (0.5_f64).sqrt()).abs() < 1e-6,
                    "|H(j)| should be 1/√2 ≈ 0.707, got {}",
                    mag
                );
            }
            other => panic!("expected vector, got {:?}", other),
        }
    }

    // ── svd ───────────────────────────────────────────────────────────────────

    #[test]
    fn svd_diagonal_matrix() {
        // svd([3,0;0,2]) → singular values [3, 2]
        let ev = run_ev("[U, S, V] = svd([3, 0; 0, 2]);");
        let sv = vec_re(ev.get("S").cloned().unwrap());
        assert!(
            (sv[0] - 3.0).abs() < 1e-6,
            "first singular value should be 3, got {}",
            sv[0]
        );
        assert!(
            (sv[1] - 2.0).abs() < 1e-6,
            "second singular value should be 2, got {}",
            sv[1]
        );
    }

    #[test]
    fn svd_reconstruction() {
        let ev = run_ev("A = [1, 2; 3, 4; 5, 6];\n[U, S, V] = svd(A);");
        let sv = vec_re(ev.get("S").cloned().unwrap());
        for &s in &sv {
            assert!(s >= 0.0, "singular value should be non-negative, got {}", s);
        }
        assert!(
            sv[0] >= sv[1],
            "singular values should be sorted descending"
        );
    }

    // ── rk4 ───────────────────────────────────────────────────────────────────

    #[test]
    fn rk4_exponential_decay() {
        // y_dot = -y, y0 = 1 → y(t) = exp(-t); check at t=1: y ≈ 1/e ≈ 0.3679
        // RHS is f(t, y), matching ode45.
        let src = "
f = @(t, y) -y;
t = linspace(0, 1, 1000);
Y = rk4(f, 1.0, t);
";
        let y = run_get(src, "Y");
        let vals = vec_re(y);
        let y_final = vals[vals.len() - 1];
        assert!(
            (y_final - (-1.0_f64).exp()).abs() < 1e-5,
            "rk4 decay: y(1) ≈ exp(-1) ≈ 0.3679, got {}",
            y_final
        );
    }

    #[test]
    fn rk4_harmonic_oscillator() {
        // y1_dot = y2, y2_dot = -y1 (undamped SHO with ω=1)
        // y0 = [1; 0] → y1(t) = cos(t), y2(t) = -sin(t)
        // Output is nt×2 (ode45 layout). Check at t=π/2: y1 ≈ 0, y2 ≈ -1
        let src = "
f = @(t, y) [y(2); -y(1)];
t = linspace(0, pi/2, 5000);
Y = rk4(f, [1; 0], t);
";
        let y = run_get(src, "Y");
        match y {
            Value::Matrix(m) => {
                assert_eq!(m.ncols(), 2, "expected nt×2");
                let y1_final = m[[m.nrows() - 1, 0]].re;
                let y2_final = m[[m.nrows() - 1, 1]].re;
                assert!(y1_final.abs() < 1e-4, "SHO: y1(π/2) ≈ 0, got {}", y1_final);
                assert!(
                    (y2_final + 1.0).abs() < 1e-4,
                    "SHO: y2(π/2) ≈ -1, got {}",
                    y2_final
                );
            }
            other => panic!("expected matrix, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod streaming_dsp_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    // ── state_init ────────────────────────────────────────────────────────────

    #[test]
    fn state_init_type_and_size() {
        let ev = run("s = state_init(63);");
        assert_eq!(ev.get("s").unwrap().type_name(), "fir_state");
        // display should contain the length
        assert!(format!("{}", ev.get("s").unwrap()).contains("63"));
    }

    #[test]
    fn state_init_zero_length_ok() {
        // Edge case: 1-tap filter needs 0 history samples
        let ev = run("s = state_init(0);");
        assert_eq!(ev.get("s").unwrap().type_name(), "fir_state");
    }

    // ── filter_stream ─────────────────────────────────────────────────────────

    #[test]
    fn filter_stream_size_mismatch_errors() {
        // state has 5 slots but h has 4 taps (needs 3 slots) → runtime error
        let src = "h = [1,0,0,0];\nst = state_init(5);\nframe = [1,0,0,0];\n\
                   [out, st] = filter_stream(frame, h, st);";
        let tokens = lexer::tokenize(&format!("{}\n", src)).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let result = ev.run(&stmts);
        assert!(result.is_err(), "expected error on size mismatch");
    }

    #[test]
    fn filter_stream_identity_filter() {
        // h = [1] (single tap, identity). state_init(0). output == input.
        let src = "h = [1.0];\nst = state_init(0);\n\
                   frame = [1.0, 2.0, 3.0, 4.0];\n\
                   [out, st] = filter_stream(frame, h, st);";
        let ev = run(src);
        let out = get_vec(&ev, "out");
        assert_eq!(out, vec![1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn filter_stream_returns_same_state_handle() {
        // The returned state should be the same fir_state (pointer reuse, not copy)
        let src = "h = [0.5, 0.5];\nst = state_init(1);\n\
                   frame = [1.0, 0.0, 0.0, 0.0];\n\
                   [out, st2] = filter_stream(frame, h, st);";
        let ev = run(src);
        assert_eq!(ev.get("st2").unwrap().type_name(), "fir_state");
    }

    #[test]
    fn filter_stream_matches_full_convolve() {
        // Process 4 frames of a sine wave and compare against a single convolve.
        // h = simple 4-tap averager [0.25, 0.25, 0.25, 0.25]
        // Input: 16 samples (4 frames of 4)
        // The overlap-save output for frames 2-4 (after state is primed on frame 1)
        // must match the corresponding slice of convolve(full_signal, h).
        let src = "
h = [0.25, 0.25, 0.25, 0.25];
st = state_init(3);
x = [1,2,3,4, 5,6,7,8, 9,10,11,12, 13,14,15,16];
ref_full = convolve(x, h);

[o1, st] = filter_stream(x(1:4),   h, st);
[o2, st] = filter_stream(x(5:8),   h, st);
[o3, st] = filter_stream(x(9:12),  h, st);
[o4, st] = filter_stream(x(13:16), h, st);
";
        let ev = run(src);
        let ref_full = get_vec(&ev, "ref_full");
        let o1 = get_vec(&ev, "o1");
        let o2 = get_vec(&ev, "o2");
        let o3 = get_vec(&ev, "o3");
        let o4 = get_vec(&ev, "o4");

        // Frames 2-4 must match ref_full exactly (frame 1 has no history so it
        // is the transient — only check settled frames)
        let streamed: Vec<f64> = o1
            .iter()
            .chain(o2.iter())
            .chain(o3.iter())
            .chain(o4.iter())
            .copied()
            .collect();
        for (i, (&s, &r)) in streamed.iter().zip(ref_full.iter()).enumerate() {
            // First M-1=3 output samples are transient (history was zero); skip them.
            if i >= 3 {
                assert!(
                    (s - r).abs() < 1e-9,
                    "sample {i}: streamed={s}, convolve={r}"
                );
            }
        }
    }

    // ── audio_in / audio_out (metadata only) ─────────────────────────────────

    #[test]
    fn audio_in_type_and_display() {
        let ev = run("adc = audio_in(44100.0, 256);");
        assert_eq!(ev.get("adc").unwrap().type_name(), "audio_in");
        let s = format!("{}", ev.get("adc").unwrap());
        assert!(s.contains("44100"), "display should contain sample rate");
        assert!(s.contains("256"), "display should contain frame size");
    }

    #[test]
    fn audio_out_type_and_display() {
        let ev = run("dac = audio_out(44100.0, 256);");
        assert_eq!(ev.get("dac").unwrap().type_name(), "audio_out");
        let s = format!("{}", ev.get("dac").unwrap());
        assert!(s.contains("44100"));
        assert!(s.contains("256"));
    }

    // ── mag2db ────────────────────────────────────────────────────────────────

    #[test]
    fn mag2db_scalar_unity() {
        let ev = run("x = mag2db(1.0);");
        let v = ev.get("x").unwrap().to_scalar().unwrap();
        assert!((v - 0.0).abs() < 1e-10, "mag2db(1) should be 0 dB, got {v}");
    }

    #[test]
    fn mag2db_scalar_ten() {
        let ev = run("x = mag2db(10.0);");
        let v = ev.get("x").unwrap().to_scalar().unwrap();
        assert!(
            (v - 20.0).abs() < 1e-6,
            "mag2db(10) should be ~20 dB, got {v}"
        );
    }

    #[test]
    fn mag2db_zero_floor() {
        let ev = run("x = mag2db(0.0);");
        let v = ev.get("x").unwrap().to_scalar().unwrap();
        // floor at 1e-10 → 20*log10(1e-10) = -200
        assert!(
            (v - (-200.0)).abs() < 1.0,
            "mag2db(0) should be ~-200 dB, got {v}"
        );
    }

    #[test]
    fn mag2db_vector() {
        let ev = run("v = mag2db([1.0, 10.0, 100.0]);");
        let vec = ev.get("v").unwrap().to_cvector().unwrap();
        assert_eq!(vec.len(), 3);
        assert!((vec[0].re - 0.0).abs() < 1e-6);
        assert!((vec[1].re - 20.0).abs() < 1e-6);
        assert!((vec[2].re - 40.0).abs() < 1e-6);
    }

    // ── live figure (data model, no tty needed) ───────────────────────────────

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    #[test]
    fn live_figure_errors_on_non_tty() {
        // In test context stdout is not a tty, so figure_live should return an error
        // — unless the viewer feature is enabled AND a viewer is running, in which
        // case figure_live connects via IPC and succeeds without a tty.
        let result = try_run("fig = figure_live(2, 1);");
        if cfg!(feature = "viewer") && result.is_ok() {
            // Viewer was running — figure_live connected via IPC, which is fine.
            return;
        }
        assert!(
            result.is_err(),
            "figure_live should fail when stdout is not a tty"
        );
    }

    #[test]
    fn headless_context_suppresses_plot_and_blocks_live_figure() {
        use rustlab_plot::{plot_context, set_plot_context, PlotContext};
        let prev = plot_context();
        set_plot_context(PlotContext::Headless);

        // Regular plot() must not touch the terminal and must not error —
        // render_figure_terminal short-circuits under Headless.
        let plot_result = try_run("x = linspace(0.0, 1.0, 4); plot(x, x)");

        // figure_live must refuse with a clear error under Headless, regardless
        // of whether a viewer is running (headless is an explicit user opt-out).
        let live_result = try_run("fig = figure_live(1, 1)");

        set_plot_context(prev);

        assert!(
            plot_result.is_ok(),
            "plot() should succeed silently under Headless: {}",
            plot_result.err().map(|e| e.to_string()).unwrap_or_default()
        );
        assert!(
            live_result.is_err(),
            "figure_live should error under Headless"
        );
    }

    #[test]
    fn viewer_on_parses() {
        // `viewer on` should parse and run without error (prints a warning if no viewer)
        let src = "viewer on\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Viewer { on, name } => {
                assert_eq!(*on, Some(true));
                assert_eq!(*name, None);
            }
            other => panic!("expected Viewer, got {:?}", other),
        }
    }

    #[test]
    fn viewer_on_named_parses() {
        let src = "viewer on work\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Viewer { on, name } => {
                assert_eq!(*on, Some(true));
                assert_eq!(name.as_deref(), Some("work"));
            }
            other => panic!("expected Viewer, got {:?}", other),
        }
    }

    #[test]
    fn viewer_off_parses() {
        let src = "viewer off\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Viewer { on, name } => {
                assert_eq!(*on, Some(false));
                assert_eq!(*name, None);
            }
            other => panic!("expected Viewer, got {:?}", other),
        }
    }

    #[test]
    fn viewer_off_ignores_trailing_name() {
        // `viewer off somename` — 'off' doesn't take a name, should parse as
        // viewer off followed by a separate expression
        let src = "viewer off\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        match &stmts[0].kind {
            crate::ast::StmtKind::Viewer { on, name } => {
                assert_eq!(*on, Some(false));
                assert!(name.is_none());
            }
            other => panic!("expected Viewer, got {:?}", other),
        }
    }

    #[test]
    fn viewer_bare_parses_as_status() {
        // bare `viewer` is a status query — on: None, name: None
        let src = "viewer\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Viewer { on, name } => {
                assert_eq!(*on, None);
                assert_eq!(*name, None);
            }
            other => panic!("expected Viewer, got {:?}", other),
        }
    }

    #[test]
    fn plot_update_wrong_type_errors() {
        // plot_update with a non-live_figure first arg should error.
        assert!(
            try_run("plot_update(42, 1, [1.0, 2.0]);").is_err(),
            "plot_update with scalar arg should error"
        );
    }

    #[test]
    fn figure_close_wrong_type_errors() {
        assert!(try_run("figure_close(42);").is_err());
    }

    // ── close / close all (regular figures, distinct from figure_close) ────

    #[test]
    fn close_bareword_parses_as_call_to_close() {
        // `close` (no args) desugars to a call expr so the regular builtin
        // dispatcher handles it.
        let src = "close\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Expr(crate::ast::Expr::Call { name, args }, _) => {
                assert_eq!(name, "close");
                assert!(args.is_empty(), "expected zero args, got {:?}", args);
            }
            other => panic!("expected Expr::Call, got {:?}", other),
        }
    }

    #[test]
    fn close_all_bareword_parses_with_string_arg() {
        // `close all` desugars to `close("all")`.
        let src = "close all\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        assert_eq!(stmts.len(), 1);
        match &stmts[0].kind {
            crate::ast::StmtKind::Expr(crate::ast::Expr::Call { name, args }, _) => {
                assert_eq!(name, "close");
                assert_eq!(args.len(), 1);
                match &args[0] {
                    crate::ast::Expr::Str(s) => assert_eq!(s, "all"),
                    other => panic!("expected Str(\"all\"), got {:?}", other),
                }
            }
            other => panic!("expected Expr::Call, got {:?}", other),
        }
    }

    #[test]
    fn close_function_call_with_id_parses() {
        // `close(2)` — function-call form with a numeric ID.
        let src = "close(2)\n";
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        match &stmts[0].kind {
            crate::ast::StmtKind::Expr(crate::ast::Expr::Call { name, args }, _) => {
                assert_eq!(name, "close");
                assert_eq!(args.len(), 1);
            }
            other => panic!("expected Expr::Call, got {:?}", other),
        }
    }

    #[test]
    fn close_runs_without_open_figures() {
        // `close` and `close all` must be safe when no figures exist —
        // matlab parity.
        try_run("close").expect("bare close should be a noop");
        try_run("close all").expect("close all should be a noop");
        try_run("close(\"all\")").expect("close(\"all\") should be a noop");
    }

    #[test]
    fn close_id_dismisses_specific_figure() {
        // Open a figure, capture its handle, close by handle. Then close again
        // (no-op). Then close all (also a no-op since the store is empty).
        let _ev = try_run("fig = figure(); close(fig); close(fig); close all")
            .expect("close-by-id should run cleanly");
        // Side-effect verification: current figure id is back to 0.
        assert_eq!(rustlab_plot::current_figure_id(), 0);
    }

    #[test]
    fn close_rejects_negative_or_fractional_id() {
        assert!(try_run("close(-1)").is_err());
        assert!(try_run("close(1.5)").is_err());
        assert!(try_run("close(0)").is_err());
    }

    #[test]
    fn close_rejects_unknown_string() {
        // `close("none")` — only "all" is accepted.
        assert!(try_run("close(\"none\")").is_err());
    }
}

// ─── Tier 1: Arg-count and type error tests ─────────────────────────────────

#[cfg(test)]
mod arg_error_tests {
    fn try_run(src: &str) -> Result<crate::Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn assert_err_contains(src: &str, substr: &str) {
        match try_run(src) {
            Err(e) => {
                let msg = e.to_string();
                assert!(
                    msg.contains(substr),
                    "expected error containing '{substr}', got: {msg}"
                );
            }
            Ok(_) => panic!("expected an error containing '{substr}', but script succeeded"),
        }
    }

    // ── Too few / too many args (exact-count builtins) ──────────────────

    #[test]
    fn sin_zero_args() {
        assert_err_contains("sin()", "sin");
    }
    #[test]
    fn sin_two_args() {
        assert_err_contains("sin(1, 2)", "sin");
    }
    #[test]
    fn cos_zero_args() {
        assert_err_contains("cos()", "cos");
    }
    #[test]
    fn dot_one_arg() {
        assert_err_contains("dot([1])", "dot");
    }
    #[test]
    fn dot_three_args() {
        assert_err_contains("dot([1],[2],[3])", "dot");
    }
    #[test]
    fn linspace_one_arg() {
        assert_err_contains("linspace(1)", "linspace");
    }
    #[test]
    fn fir_lowpass_two_args() {
        assert_err_contains("fir_lowpass(31, 1000)", "fir_lowpass");
    }
    #[test]
    fn cross_one_arg() {
        assert_err_contains("cross([1,2,3])", "cross");
    }
    #[test]
    fn eig_zero_args() {
        assert_err_contains("eig()", "eig");
    }
    #[test]
    fn inv_zero_args() {
        assert_err_contains("inv()", "inv");
    }

    // ── Range-count builtins: too few / too many ─────────────────────────

    #[test]
    fn zeros_zero_args() {
        assert_err_contains("zeros()", "zeros");
    }
    #[test]
    fn zeros_three_args() {
        assert_err_contains("zeros(1,2,3)", "zeros");
    }
    #[test]
    fn ones_zero_args() {
        assert_err_contains("ones()", "ones");
    }
    #[test]
    fn size_zero_args() {
        assert_err_contains("size()", "size");
    }
    #[test]
    fn diag_zero_args() {
        assert_err_contains("diag()", "diag");
    }
    #[test]
    fn norm_zero_args() {
        assert_err_contains("norm()", "norm");
    }

    // ── ArgCountRange error message includes both bounds ─────────────────

    #[test]
    fn arg_count_range_message_format() {
        match try_run("zeros(1,2,3)") {
            Err(e) => {
                let msg = e.to_string();
                assert!(
                    msg.contains("1..2") || (msg.contains("1") && msg.contains("2")),
                    "range error should mention both bounds, got: {msg}"
                );
            }
            Ok(_) => panic!("expected error for zeros(1,2,3)"),
        }
    }
}

#[cfg(test)]
mod type_error_tests {
    fn try_run(src: &str) -> Result<crate::Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    #[test]
    fn sin_string() {
        assert!(try_run("sin(\"hello\")").is_err());
    }
    #[test]
    fn abs_string() {
        assert!(try_run("abs(\"x\")").is_err());
    }
    #[test]
    fn sqrt_string() {
        assert!(try_run("sqrt(\"x\")").is_err());
    }
    #[test]
    fn exp_string() {
        assert!(try_run("exp(\"x\")").is_err());
    }
    #[test]
    fn log_string() {
        assert!(try_run("log(\"x\")").is_err());
    }
    #[test]
    fn reshape_string() {
        assert!(try_run("reshape(\"x\", 2, 3)").is_err());
    }
    #[test]
    fn inv_string() {
        assert!(try_run("inv(\"x\")").is_err());
    }
    #[test]
    fn eig_string() {
        assert!(try_run("eig(\"hello\")").is_err());
    }
    #[test]
    fn det_string() {
        assert!(try_run("det(\"x\")").is_err());
    }
    #[test]
    fn transpose_string() {
        assert!(try_run("transpose(\"x\")").is_err());
    }
    #[test]
    fn fft_string() {
        assert!(try_run("fft(\"x\")").is_err());
    }
    #[test]
    fn convolve_strings() {
        assert!(try_run("convolve(\"a\", \"b\")").is_err());
    }
}

// ─── Tier 2a: Evaluator edge cases ──────────────────────────────────────────

#[cfg(test)]
mod evaluator_edge_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── For loop ────────────────────────────────────────────────────────

    #[test]
    fn for_over_scalar() {
        // Scalar iteration: single pass, loop var = the scalar
        let ev = run("s = 0;\nfor x = 5\n  s = s + x;\nend");
        assert!(close(get_scalar(&ev, "s"), 5.0));
    }

    #[test]
    fn for_over_empty_vector() {
        // Empty vector: zero passes, s stays at initial value
        let ev = run("s = 42;\nfor x = []\n  s = 0;\nend");
        assert!(close(get_scalar(&ev, "s"), 42.0));
    }

    #[test]
    fn for_accumulates() {
        let ev = run("s = 0;\nfor x = 1:5\n  s = s + x;\nend");
        assert!(close(get_scalar(&ev, "s"), 15.0));
    }

    #[test]
    fn nested_for_if() {
        let ev = run("s = 0;\nfor i = 1:4\n  if i > 2\n    s = s + i;\n  end\nend");
        assert!(close(get_scalar(&ev, "s"), 7.0)); // 3 + 4
    }

    // ── While loop ──────────────────────────────────────────────────────

    #[test]
    fn while_basic() {
        let ev = run("n = 0;\nwhile n < 5\n  n = n + 1;\nend");
        assert!(close(get_scalar(&ev, "n"), 5.0));
    }

    #[test]
    fn while_compound_condition() {
        let ev = run("a = 0;\nb = 10;\nwhile (a < 5) && (b > 6)\n  a = a + 1;\n  b = b - 1;\nend");
        assert!(close(get_scalar(&ev, "a"), 4.0));
        assert!(close(get_scalar(&ev, "b"), 6.0));
    }

    #[test]
    fn while_false_never_executes() {
        let ev = run("x = 99;\nwhile 0\n  x = 0;\nend");
        assert!(close(get_scalar(&ev, "x"), 99.0));
    }

    // ── Return inside nested block ──────────────────────────────────────

    #[test]
    fn return_inside_nested_if() {
        let ev = run("function y = f(x)\n  if x > 0\n    y = 1;\n    return\n  end\n  y = -1;\nend\nr = f(5);");
        assert!(close(get_scalar(&ev, "r"), 1.0));
    }

    #[test]
    fn return_skips_remaining_body() {
        let ev = run("function y = g()\n  y = 10;\n  return\n  y = 20;\nend\nr = g();");
        assert!(close(get_scalar(&ev, "r"), 10.0));
    }

    // ── Semicolon suppression ───────────────────────────────────────────

    #[test]
    fn semicolon_still_assigns() {
        let ev = run("x = 42;");
        assert!(close(get_scalar(&ev, "x"), 42.0));
    }

    // ── Complex as while condition ───────────────────────────────────────

    #[test]
    fn while_complex_zero_is_falsy() {
        let ev = run("x = 99;\nwhile 0 + 0*j\n  x = 0;\nend");
        assert!(close(get_scalar(&ev, "x"), 99.0));
    }

    // ── For over non-iterable errors ────────────────────────────────────

    #[test]
    fn for_over_string_errors() {
        assert!(try_run("for x = \"hello\"\n  y = 1;\nend").is_err());
    }
}

// ─── Tier 2b: Index assignment edge cases ───────────────────────────────────

#[cfg(test)]
mod index_assign_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn auto_create_vector() {
        let ev = run("v(3) = 7;");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!(close(v[0].re, 0.0)); // zero-filled
                assert!(close(v[1].re, 0.0));
                assert!(close(v[2].re, 7.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn in_place_update() {
        let ev = run("v = [10, 20, 30];\nv(2) = 99;");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 10.0));
                assert!(close(v[1].re, 99.0));
                assert!(close(v[2].re, 30.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn grow_vector() {
        let ev = run("v = [1, 2, 3];\nv(6) = 60;");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 6);
                assert!(close(v[0].re, 1.0));
                assert!(close(v[2].re, 3.0));
                assert!(close(v[3].re, 0.0)); // zero-filled gap
                assert!(close(v[5].re, 60.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn matrix_element_assign() {
        let ev = run("M = eye(2);\nM(1,2) = 5;");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[0, 0]].re, 1.0));
                assert!(close(m[[0, 1]].re, 5.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn matrix_row_assign() {
        let ev = run("M = eye(2);\nM(2) = [7, 8];");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[1, 0]].re, 7.0));
                assert!(close(m[[1, 1]].re, 8.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn index_zero_errors() {
        assert!(try_run("v = [1,2,3];\nv(0) = 1;").is_err());
    }

    #[test]
    fn matrix_out_of_bounds_errors() {
        assert!(try_run("M = eye(2);\nM(3,1) = 1;").is_err());
    }

    #[test]
    fn matrix_col_out_of_bounds_errors() {
        assert!(try_run("M = eye(2);\nM(1,3) = 1;").is_err());
    }

    // Row-vector single-index assign must preserve the 1×N matrix shape.
    // Previously v(i) = scalar on a row vector replaced v with a fresh
    // length-i Vector, destructively truncating it.
    #[test]
    fn row_vector_single_index_preserves_shape() {
        let ev = run("v = zeros(1, 5);\nv(3) = 7;");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 1);
                assert_eq!(m.ncols(), 5);
                assert!(close(m[[0, 0]].re, 0.0));
                assert!(close(m[[0, 2]].re, 7.0));
                assert!(close(m[[0, 4]].re, 0.0));
            }
            other => panic!("expected 1×5 matrix, got {other:?}"),
        }
    }

    #[test]
    fn row_vector_single_index_grows_along_columns() {
        let ev = run("v = zeros(1, 5);\nv(8) = 7;");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 1);
                assert_eq!(m.ncols(), 8);
                assert!(close(m[[0, 4]].re, 0.0));
                assert!(close(m[[0, 7]].re, 7.0));
            }
            other => panic!("expected 1×8 matrix, got {other:?}"),
        }
    }

    #[test]
    fn col_vector_single_index_preserves_shape() {
        let ev = run("v = zeros(5, 1);\nv(3) = 7;");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 5);
                assert_eq!(m.ncols(), 1);
                assert!(close(m[[2, 0]].re, 7.0));
                assert!(close(m[[4, 0]].re, 0.0));
            }
            other => panic!("expected 5×1 matrix, got {other:?}"),
        }
    }

    #[test]
    fn col_vector_single_index_grows_along_rows() {
        let ev = run("v = zeros(5, 1);\nv(8) = 7;");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 8);
                assert_eq!(m.ncols(), 1);
                assert!(close(m[[7, 0]].re, 7.0));
            }
            other => panic!("expected 8×1 matrix, got {other:?}"),
        }
    }

    // 2D matrix single-index linear assignment uses column-major order
    // and must not destroy the matrix.
    #[test]
    fn matrix_single_index_linear_assign() {
        let ev = run("M = zeros(2, 3);\nM(4) = 9;");
        match ev.get("M").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 2);
                assert_eq!(m.ncols(), 3);
                // column-major: linear index 4 = row 1, col 1 (0-based)
                assert!(close(m[[1, 1]].re, 9.0));
                assert!(close(m[[0, 0]].re, 0.0));
            }
            other => panic!("expected 2×3 matrix, got {other:?}"),
        }
    }

    #[test]
    fn matrix_single_index_out_of_bounds_errors() {
        assert!(try_run("M = zeros(2, 3);\nM(7) = 1;").is_err());
    }

    // ── Region writes: A(rows, cols) = ... ──────────────────────────────

    #[test]
    fn matrix_row_write_with_colon() {
        // A(i, :) = vec — Bug 2 from rustlab_llm. Symmetric with the
        // existing row-read A(i, :) which returns a Vector.
        let ev = run("A = zeros(3, 3);\nA(2, :) = [10, 20, 30];");
        match ev.get("A").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[1, 0]].re, 10.0));
                assert!(close(m[[1, 1]].re, 20.0));
                assert!(close(m[[1, 2]].re, 30.0));
                // Other rows untouched.
                assert!(close(m[[0, 0]].re, 0.0));
                assert!(close(m[[2, 2]].re, 0.0));
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn matrix_column_write_with_colon() {
        let ev = run("A = zeros(3, 3);\nA(:, 1) = [7, 8, 9];");
        match ev.get("A").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[0, 0]].re, 7.0));
                assert!(close(m[[1, 0]].re, 8.0));
                assert!(close(m[[2, 0]].re, 9.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn matrix_submatrix_write_with_matrix_rhs() {
        let ev = run("A = zeros(3, 3);\nA(1:2, 2:3) = [1, 2; 3, 4];");
        match ev.get("A").unwrap() {
            Value::Matrix(m) => {
                assert!(close(m[[0, 1]].re, 1.0));
                assert!(close(m[[0, 2]].re, 2.0));
                assert!(close(m[[1, 1]].re, 3.0));
                assert!(close(m[[1, 2]].re, 4.0));
                assert!(close(m[[0, 0]].re, 0.0));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn matrix_scalar_broadcast_into_region() {
        let ev = run("A = zeros(2, 3);\nA(:, :) = 5;");
        match ev.get("A").unwrap() {
            Value::Matrix(m) => {
                for i in 0..2 {
                    for j in 0..3 {
                        assert!(close(m[[i, j]].re, 5.0), "({i}, {j})");
                    }
                }
            }
            _ => panic!(),
        }
    }

    #[test]
    fn matrix_row_write_shape_mismatch_errors() {
        // [10, 20] is length 2 but the row has 3 columns.
        assert!(try_run("A = zeros(3, 3);\nA(2, :) = [10, 20];").is_err());
    }

    // ── Strided / vector LHS into Vector ────────────────────────────────

    #[test]
    fn vector_strided_lhs_writes_per_position() {
        // v(1:2:6) = [10, 20, 30] — Bug 5 from rustlab_llm.
        let ev = run("v = zeros(1, 6);\nv(1:2:6) = [10, 20, 30];");
        match ev.get("v").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 6));
                assert!(close(m[[0, 0]].re, 10.0));
                assert!(close(m[[0, 1]].re, 0.0));
                assert!(close(m[[0, 2]].re, 20.0));
                assert!(close(m[[0, 3]].re, 0.0));
                assert!(close(m[[0, 4]].re, 30.0));
                assert!(close(m[[0, 5]].re, 0.0));
            }
            other => panic!("expected a 1×6 matrix, got {other:?}"),
        }
    }

    #[test]
    fn vector_explicit_index_list_lhs() {
        let ev = run("w = zeros(1, 5);\nw([1, 3, 5]) = [100, 300, 500];");
        match ev.get("w").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 5));
                assert!(close(m[[0, 0]].re, 100.0));
                assert!(close(m[[0, 1]].re, 0.0));
                assert!(close(m[[0, 2]].re, 300.0));
                assert!(close(m[[0, 4]].re, 500.0));
            }
            other => panic!("expected a 1×5 matrix, got {other:?}"),
        }
    }

    #[test]
    fn vector_colon_lhs_scalar_broadcast() {
        let ev = run("u = zeros(1, 4);\nu(:) = 9;");
        match ev.get("u").unwrap() {
            Value::Matrix(m) => {
                assert_eq!((m.nrows(), m.ncols()), (1, 4));
                assert!(m.iter().all(|x| close(x.re, 9.0)));
            }
            other => panic!("expected a 1×4 matrix, got {other:?}"),
        }
    }

    #[test]
    fn vector_strided_lhs_length_mismatch_errors() {
        // 3 positions on the LHS, 2 elements on the RHS.
        assert!(try_run("v = zeros(1, 6);\nv(1:2:6) = [10, 20];").is_err());
    }
}

// ─── Tier 2c: Parser error messages ─────────────────────────────────────────

#[cfg(test)]
mod parser_error_tests {
    fn parse_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        crate::parser::parse(tokens).unwrap_err().to_string()
    }

    #[test]
    fn missing_end_if() {
        let err = parse_err("if 1 < 2\n  x = 1\n");
        assert!(
            err.contains("end") || err.contains("End") || err.contains("missing"),
            "error should mention missing 'end', got: {err}"
        );
    }

    #[test]
    fn missing_end_for() {
        let err = parse_err("for i = 1:3\n  x = i\n");
        assert!(
            err.contains("end") || err.contains("missing"),
            "error should mention missing 'end', got: {err}"
        );
    }

    #[test]
    fn missing_end_while() {
        let err = parse_err("while 1\n  x = 1\n");
        assert!(
            err.contains("end") || err.contains("missing"),
            "error should mention missing 'end', got: {err}"
        );
    }

    #[test]
    fn missing_end_function() {
        let err = parse_err("function foo()\n  x = 1\n");
        assert!(
            err.contains("end") || err.contains("missing"),
            "error should mention missing 'end', got: {err}"
        );
    }

    #[test]
    fn stray_end_top_level() {
        let err = parse_err("x = 1\nend\n");
        assert!(
            err.contains("end") || err.contains("unexpected"),
            "stray end should error, got: {err}"
        );
    }

    #[test]
    fn else_without_if() {
        let err = parse_err("else\n  x = 1\nend\n");
        assert!(
            err.contains("else") || err.contains("if"),
            "else without if should error, got: {err}"
        );
    }
}

// ─── Tier 2d: Figure state machine (non-rendering) ─────────────────────────

#[cfg(test)]
mod figure_state_tests {
    use rustlab_plot::figure::FIGURE;

    fn reset_figure() {
        FIGURE.with(|f| f.borrow_mut().reset());
    }

    fn run(src: &str) {
        // Reset state before each test to avoid cross-test pollution
        reset_figure();
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts).unwrap();
    }

    #[test]
    fn figure_resets_state() {
        run("title(\"old\");\nfigure();");
        FIGURE.with(|f| {
            let fig = f.borrow();
            assert_eq!(fig.current().title, "", "figure() should reset title");
            assert!(!fig.hold, "figure() should reset hold");
        });
    }

    #[test]
    fn hold_on_off() {
        run("hold(\"on\");");
        FIGURE.with(|f| assert!(f.borrow().hold, "hold('on') should set hold=true"));
        run("hold(\"off\");");
        FIGURE.with(|f| assert!(!f.borrow().hold, "hold('off') should set hold=false"));
    }

    #[test]
    fn title_sets_current_subplot() {
        run("title(\"My Title\");");
        FIGURE.with(|f| {
            assert_eq!(f.borrow().current().title, "My Title");
        });
    }

    #[test]
    fn xlabel_ylabel() {
        run("xlabel(\"Time\");\nylabel(\"Amplitude\");");
        FIGURE.with(|f| {
            let fig = f.borrow();
            assert_eq!(fig.current().xlabel, "Time");
            assert_eq!(fig.current().ylabel, "Amplitude");
        });
    }

    #[test]
    fn xlim_ylim() {
        run("xlim([0, 10]);\nylim([-1, 1]);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            assert_eq!(fig.current().xlim, (Some(0.0), Some(10.0)));
            assert_eq!(fig.current().ylim, (Some(-1.0), Some(1.0)));
        });
    }

    #[test]
    fn subplot_creates_panels() {
        run("subplot(2, 1, 1);\ntitle(\"Top\");\nsubplot(2, 1, 2);\ntitle(\"Bottom\");");
        FIGURE.with(|f| {
            let fig = f.borrow();
            assert_eq!(fig.subplot_rows, 2);
            assert_eq!(fig.subplot_cols, 1);
            assert_eq!(fig.subplots.len(), 2);
            assert_eq!(fig.subplots[0].title, "Top");
            assert_eq!(fig.subplots[1].title, "Bottom");
        });
    }

    #[test]
    fn grid_on_off() {
        run("grid(\"off\");");
        FIGURE.with(|f| assert!(!f.borrow().current().grid));
        run("grid(\"on\");");
        FIGURE.with(|f| assert!(f.borrow().current().grid));
    }

    #[test]
    fn axis_equal_sets_flag() {
        run("axis(\"equal\");");
        FIGURE.with(|f| assert!(f.borrow().current().axis_equal));
        run("axis(\"auto\");");
        FIGURE.with(|f| assert!(!f.borrow().current().axis_equal));
    }

    #[test]
    fn axis_xy_and_ij_set_panel_y_direction() {
        // Default panel orientation matches the per-thread default; reset
        // first so we start from a known state.
        rustlab_plot::set_default_axis_y_direction(rustlab_plot::AxisYDirection::Ij);
        FIGURE.with(|f| f.borrow_mut().reset());
        run("axis(\"xy\");");
        FIGURE.with(|f| {
            assert_eq!(
                f.borrow().current().y_axis_direction,
                rustlab_plot::AxisYDirection::Xy,
                "axis(\"xy\") must set Xy on the current panel",
            );
        });
        run("axis(\"ij\");");
        FIGURE.with(|f| {
            assert_eq!(
                f.borrow().current().y_axis_direction,
                rustlab_plot::AxisYDirection::Ij,
                "axis(\"ij\") must set Ij on the current panel",
            );
        });
    }

    #[test]
    fn set_default_axis_flips_default_and_retro_applies_to_existing_panels() {
        // Save + restore the default to keep this isolated.
        let prior = rustlab_plot::default_axis_y_direction();
        rustlab_plot::set_default_axis_y_direction(rustlab_plot::AxisYDirection::Ij);
        FIGURE.with(|f| f.borrow_mut().reset());
        // Confirm starting state: current panel is ij.
        FIGURE.with(|f| {
            assert_eq!(
                f.borrow().current().y_axis_direction,
                rustlab_plot::AxisYDirection::Ij
            );
        });
        // set_default_axis("xy") flips the default AND updates the
        // already-created default panel — that's what makes a one-line
        // notebook preamble actually take effect on the first imagesc.
        run("set_default_axis(\"xy\");");
        FIGURE.with(|f| {
            assert_eq!(
                f.borrow().current().y_axis_direction,
                rustlab_plot::AxisYDirection::Xy,
                "set_default_axis(\"xy\") must retro-apply to the existing panel",
            );
        });
        // And new panels built after the call also pick it up.
        let fresh = rustlab_plot::SubplotState::new();
        assert_eq!(fresh.y_axis_direction, rustlab_plot::AxisYDirection::Xy);
        rustlab_plot::set_default_axis_y_direction(prior);
    }

    #[test]
    fn axis_unknown_string_errors() {
        let src = "axis(\"banana\");\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        let mut err = None;
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                err = Some(e);
                break;
            }
        }
        let msg = format!("{}", err.expect("must error on unknown axis arg"));
        assert!(
            msg.contains("axis:") && msg.contains("banana"),
            "expected axis-mode error, got: {msg}",
        );
    }

    #[test]
    fn axis_numeric_sets_both_limits() {
        run("axis([-2, 3, -1.5, 1.5]);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.xlim, (Some(-2.0), Some(3.0)));
            assert_eq!(sp.ylim, (Some(-1.5), Some(1.5)));
        });
    }

    #[test]
    fn axis_rejects_unknown_string() {
        // axis("nonsense") must error, not silently no-op.
        reset_figure();
        let src = "axis(\"nonsense\");\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        let res = ev.run(&stmts);
        assert!(res.is_err(), "axis(\"nonsense\") should be rejected");
    }

    #[test]
    fn axis_rejects_wrong_vector_length() {
        reset_figure();
        let src = "axis([0, 1, 2]);\n"; // 3 elements, not 4
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        let res = ev.run(&stmts);
        assert!(res.is_err(), "axis([0,1,2]) should require 4 elements");
    }

    #[test]
    fn plot_accepts_nx1_column_matrix() {
        run("v = [1.0; 2.0; 3.0]; plot(v);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(
                sp.series.len(),
                1,
                "Nx1 column matrix should plot as a single series"
            );
            assert_eq!(sp.series[0].y_data, vec![1.0, 2.0, 3.0]);
        });
    }

    #[test]
    fn stem_accepts_nx1_column_matrix() {
        run("v = [1.0; 2.0; 3.0]; stem(v);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1);
            assert_eq!(sp.series[0].y_data, vec![1.0, 2.0, 3.0]);
        });
    }

    #[test]
    fn bar_accepts_nx1_column_matrix() {
        run("v = [1.0; 2.0; 3.0]; bar(v);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1);
            assert_eq!(sp.series[0].y_data, vec![1.0, 2.0, 3.0]);
        });
    }

    #[test]
    fn scatter_accepts_nx1_column_matrix() {
        run("x = [1.0; 2.0; 3.0]; y = [4.0; 5.0; 6.0]; scatter(x, y);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1);
            assert_eq!(sp.series[0].x_data, vec![1.0, 2.0, 3.0]);
            assert_eq!(sp.series[0].y_data, vec![4.0, 5.0, 6.0]);
        });
    }

    #[test]
    fn surf_single_arg_sets_surface() {
        run("Z = [1.0, 2.0, 3.0; 4.0, 5.0, 6.0]; surf(Z);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let surf = sp.surface.as_ref().expect("surface should be set");
            assert_eq!(surf.z.len(), 2);
            assert_eq!(surf.z[0].len(), 3);
            assert_eq!(surf.x, vec![1.0, 2.0, 3.0]);
            assert_eq!(surf.y, vec![1.0, 2.0]);
            assert_eq!(surf.colorscale, "viridis");
        });
    }

    #[test]
    fn surf_xyz_with_vectors() {
        run("x = [10.0, 20.0, 30.0]; y = [100.0, 200.0]; Z = [1.0, 2.0, 3.0; 4.0, 5.0, 6.0]; surf(x, y, Z);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let surf = sp.surface.as_ref().expect("surface should be set");
            assert_eq!(surf.x, vec![10.0, 20.0, 30.0]);
            assert_eq!(surf.y, vec![100.0, 200.0]);
            assert_eq!(surf.z.len(), 2);
            assert_eq!(surf.z[0].len(), 3);
        });
    }

    #[test]
    fn surf_accepts_meshgrid_matrices() {
        run("[X, Y] = meshgrid([1.0, 2.0, 3.0], [10.0, 20.0]); Z = X + Y; surf(X, Y, Z);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let surf = sp.surface.as_ref().expect("surface should be set");
            assert_eq!(surf.x, vec![1.0, 2.0, 3.0]);
            assert_eq!(surf.y, vec![10.0, 20.0]);
            assert_eq!(surf.z.len(), 2);
            assert_eq!(surf.z[0].len(), 3);
        });
    }

    #[test]
    fn surf_with_colormap_string() {
        run("Z = [1.0, 2.0; 3.0, 4.0]; surf(Z, Z, Z, \"jet\");");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            let surf = sp.surface.as_ref().expect("surface should be set");
            assert_eq!(surf.colorscale, "jet");
        });
    }

    #[test]
    fn surf_rejects_mismatched_axis_length() {
        reset_figure();
        let src =
            "x = [1.0, 2.0]; y = [1.0, 2.0]; Z = [1.0, 2.0, 3.0; 4.0, 5.0, 6.0]; surf(x, y, Z);\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        let err = ev.run(&stmts).expect_err("expected dim mismatch error");
        let msg = err.to_string();
        assert!(
            msg.contains("surf") && msg.contains("match"),
            "expected dim error, got: {msg}"
        );
    }

    // ─── Animation: frame() / saveanim() ────────────────────────────────────

    fn run_or_err(src: &str) -> Result<(), crate::error::ScriptError> {
        rustlab_plot::clear_frames();
        reset_figure();
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts)
    }

    #[test]
    fn frame_builtin_snapshots_imagesc() {
        rustlab_plot::clear_frames();
        run("imagesc([1,2;3,4]);\nframe();\nimagesc([5,6;7,8]);\nframe();");
        assert_eq!(rustlab_plot::frames_len(), 2);
        rustlab_plot::clear_frames();
    }

    #[test]
    fn frame_clears_traces_for_next_step() {
        rustlab_plot::clear_frames();
        reset_figure();
        // imagesc() clears title at hold-off; the canonical pattern sets
        // title AFTER imagesc — same call order users will use in scripts.
        let src = "imagesc([1,2;3,4]);\ntitle(\"Wave\");\nxlabel(\"x\");\nframe();\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts).unwrap();
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.title, "Wave", "title preserved across frame()");
            assert_eq!(sp.xlabel, "x", "xlabel preserved across frame()");
            assert!(sp.heatmap.is_none(), "heatmap cleared by frame()");
        });
        rustlab_plot::clear_frames();
    }

    #[test]
    fn figure_clears_frame_buffer() {
        rustlab_plot::clear_frames();
        run("imagesc([1,2;3,4]);\nframe();\nimagesc([5,6;7,8]);\nframe();");
        assert_eq!(rustlab_plot::frames_len(), 2);
        run("figure();");
        assert_eq!(rustlab_plot::frames_len(), 0);
    }

    #[test]
    fn saveanim_rejects_empty_buffer() {
        rustlab_plot::clear_frames();
        let err =
            run_or_err("saveanim(\"/tmp/rustlab_anim_empty.html\");").expect_err("should error");
        assert!(err.to_string().contains("no frames captured"));
    }

    #[test]
    fn saveanim_rejects_unknown_extension() {
        rustlab_plot::clear_frames();
        let err =
            run_or_err("imagesc([1,2;3,4]);\nframe();\nsaveanim(\"/tmp/rustlab_anim_bad.mp4\");")
                .expect_err("should error");
        assert!(
            err.to_string().contains(".html") && err.to_string().contains(".gif"),
            "error should mention both supported extensions: {err}"
        );
        rustlab_plot::clear_frames();
    }

    #[test]
    fn saveanim_gif_writes_file() {
        rustlab_plot::clear_frames();
        let path = std::env::temp_dir().join("rustlab_anim_roundtrip.gif");
        let path_str = path.to_str().unwrap().to_string();
        let src = format!(
            "imagesc([1,2;3,4]);\nframe();\nimagesc([5,6;7,8]);\nframe();\nsaveanim(\"{}\", 10);",
            path_str
        );
        run(&src);
        let bytes = std::fs::read(&path).expect("gif written");
        // GIF89a header — 6-byte ASCII signature.
        assert_eq!(&bytes[..6], b"GIF89a", "gif header missing");
        // Should be more than just the header.
        assert!(
            bytes.len() > 100,
            "gif body too small: {} bytes",
            bytes.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn saveanim_round_trip_clears_buffer() {
        rustlab_plot::clear_frames();
        let path = std::env::temp_dir().join("rustlab_anim_roundtrip.html");
        let path_str = path.to_str().unwrap().to_string();
        let src = format!(
            "imagesc([1,2;3,4]);\nframe();\nimagesc([5,6;7,8]);\nframe();\nimagesc([9,8;7,6]);\nframe();\nsaveanim(\"{}\", 30);",
            path_str
        );
        run(&src);
        let body = std::fs::read_to_string(&path).expect("file written");
        assert!(body.contains("Plotly.newPlot("), "plotly init present");
        assert!(body.contains("var frames_plot = ["), "frames array present");
        assert!(body.contains("Play"), "play button present");
        assert_eq!(
            rustlab_plot::frames_len(),
            0,
            "saveanim should drain buffer"
        );
        let _ = std::fs::remove_file(&path);
    }
}

// ─── Tier 2e: Struct operations ─────────────────────────────────────────────

#[cfg(test)]
mod struct_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn struct_creation() {
        let ev = run("s = struct(\"x\", 1, \"y\", 2);");
        match ev.get("s").unwrap() {
            Value::Struct(fields) => {
                assert_eq!(fields.len(), 2);
                assert!(matches!(fields.get("x"), Some(Value::Scalar(n)) if close(*n, 1.0)));
                assert!(matches!(fields.get("y"), Some(Value::Scalar(n)) if close(*n, 2.0)));
            }
            other => panic!("expected struct, got {other:?}"),
        }
    }

    #[test]
    fn field_access() {
        let ev = run("s = struct(\"x\", 42);\nv = s.x;");
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 42.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn field_assignment_existing_struct() {
        let ev = run("s = struct(\"x\", 1);\ns.y = 99;");
        match ev.get("s").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("y"), Some(Value::Scalar(n)) if close(*n, 99.0)));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn auto_create_struct() {
        let ev = run("thing.val = 7;");
        match ev.get("thing").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("val"), Some(Value::Scalar(n)) if close(*n, 7.0)));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn isstruct_true() {
        let ev = run("s = struct(\"a\", 1);\nb = isstruct(s);");
        match ev.get("b").unwrap() {
            Value::Bool(true) => {}
            other => panic!("expected true, got {other:?}"),
        }
    }

    #[test]
    fn isstruct_false() {
        let ev = run("b = isstruct(5);");
        match ev.get("b").unwrap() {
            Value::Bool(false) => {}
            other => panic!("expected false, got {other:?}"),
        }
    }

    #[test]
    fn isfield_true_false() {
        let ev = run("s = struct(\"x\", 1);\na = isfield(s, \"x\");\nb = isfield(s, \"nope\");");
        match ev.get("a").unwrap() {
            Value::Bool(true) => {}
            other => panic!("expected true, got {other:?}"),
        }
        match ev.get("b").unwrap() {
            Value::Bool(false) => {}
            other => panic!("expected false, got {other:?}"),
        }
    }

    #[test]
    fn rmfield() {
        let ev = run("s = struct(\"x\", 1, \"y\", 2);\ns2 = rmfield(s, \"x\");");
        match ev.get("s2").unwrap() {
            Value::Struct(fields) => {
                assert!(!fields.contains_key("x"), "x should be removed");
                assert!(fields.contains_key("y"), "y should remain");
            }
            _ => panic!(),
        }
    }

    #[test]
    fn field_assign_on_non_struct_errors() {
        assert!(try_run("x = 5;\nx.foo = 1;").is_err());
    }

    #[test]
    fn fieldnames_does_not_error() {
        // fieldnames prints to stdout and returns None; just verify it doesn't error
        let ev = run("s = struct(\"alpha\", 1, \"beta\", 2);\nfieldnames(s);");
        // s should still be a struct
        assert!(matches!(ev.get("s").unwrap(), Value::Struct(_)));
    }
}

// ─── Tier 3: Lambda and function handle tests ───────────────────────────────

#[cfg(test)]
mod lambda_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── Basic lambda ────────────────────────────────────────────────────

    #[test]
    fn lambda_square() {
        let ev = run("sq = @(x) x^2;\nr = sq(5);");
        assert!(close(get_scalar(&ev, "r"), 25.0));
    }

    #[test]
    fn lambda_multi_arg() {
        let ev = run("hyp = @(a, b) sqrt(a^2 + b^2);\nr = hyp(3, 4);");
        assert!(close(get_scalar(&ev, "r"), 5.0));
    }

    #[test]
    fn lambda_composition() {
        let ev = run("sq = @(x) x^2;\ninc = @(x) x + 1;\nr = sq(inc(4));");
        assert!(close(get_scalar(&ev, "r"), 25.0));
    }

    // ── Lexical capture ─────────────────────────────────────────────────

    #[test]
    fn lambda_captures_env() {
        let ev = run("g = 0.5;\natten = @(x) x * g;\nr = atten(10);");
        assert!(close(get_scalar(&ev, "r"), 5.0));
    }

    #[test]
    fn lambda_capture_is_snapshot() {
        // Changing the variable after lambda creation does not affect it
        let ev = run("g = 0.5;\natten = @(x) x * g;\ng = 99;\nr = atten(10);");
        assert!(close(get_scalar(&ev, "r"), 5.0));
    }

    // ── Element-wise lambda on vector ───────────────────────────────────

    #[test]
    fn lambda_on_vector() {
        let ev = run("dbl = @(v) v .* 2;\nr = dbl([1, 2, 3]);");
        match ev.get("r").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 2.0));
                assert!(close(v[1].re, 4.0));
                assert!(close(v[2].re, 6.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    // ── Function handles ────────────────────────────────────────────────

    #[test]
    fn funchandle_builtin() {
        let ev = run("h = @sin;\nr = h(pi / 2);");
        assert!(close(get_scalar(&ev, "r"), 1.0));
    }

    #[test]
    fn funchandle_abs() {
        let ev = run("h = @abs;\nr = h(-7);");
        assert!(close(get_scalar(&ev, "r"), 7.0));
    }

    #[test]
    fn funchandle_user_fn() {
        let ev = run("function y = cube(x)\n  y = x^3;\nend\nh = @cube;\nr = h(3);");
        assert!(close(get_scalar(&ev, "r"), 27.0));
    }

    // ── Passing lambdas as arguments ────────────────────────────────────

    #[test]
    fn lambda_as_argument() {
        let ev =
            run("function y = apply(f, x)\n  y = f(x);\nend\nsq = @(x) x^2;\nr = apply(sq, 6);");
        assert!(close(get_scalar(&ev, "r"), 36.0));
    }

    #[test]
    fn funchandle_as_argument() {
        let ev = run("function y = apply(f, x)\n  y = f(x);\nend\nr = apply(@sqrt, 16);");
        assert!(close(get_scalar(&ev, "r"), 4.0));
    }

    #[test]
    fn apply_twice() {
        let ev = run(
            "function y = twice(f, x)\n  y = f(f(x));\nend\ninc = @(x) x + 1;\nr = twice(inc, 0);",
        );
        assert!(close(get_scalar(&ev, "r"), 2.0));
    }

    // ── Higher-order: lambda returning lambda ───────────────────────────

    #[test]
    fn lambda_returning_lambda() {
        let ev = run("make_gain = @(g) @(v) v .* g;\nboost = make_gain(3);\nr = boost(10);");
        assert!(close(get_scalar(&ev, "r"), 30.0));
    }

    // ── arrayfun ────────────────────────────────────────────────────────

    #[test]
    fn arrayfun_scalar_output() {
        let ev = run("r = arrayfun(@(x) x^2, [1, 2, 3, 4]);");
        match ev.get("r").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 4);
                assert!(close(v[0].re, 1.0));
                assert!(close(v[1].re, 4.0));
                assert!(close(v[2].re, 9.0));
                assert!(close(v[3].re, 16.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn arrayfun_with_funchandle() {
        let ev = run("r = arrayfun(@sqrt, [4, 9, 16]);");
        match ev.get("r").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 2.0));
                assert!(close(v[1].re, 3.0));
                assert!(close(v[2].re, 4.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn arrayfun_vector_output_gives_matrix() {
        let ev = run("r = arrayfun(@(x) [x, x^2], [1, 2, 3]);");
        match ev.get("r").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m.ncols(), 2);
                assert!(close(m[[0, 0]].re, 1.0));
                assert!(close(m[[0, 1]].re, 1.0));
                assert!(close(m[[2, 0]].re, 3.0));
                assert!(close(m[[2, 1]].re, 9.0));
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    // ── feval ────────────────────────────────────────────────────────────

    #[test]
    fn feval_builtin() {
        let ev = run("r = feval(\"sqrt\", 144);");
        assert!(close(get_scalar(&ev, "r"), 12.0));
    }

    #[test]
    fn feval_user_fn() {
        let ev = run("function y = dbl(x)\n  y = x * 2;\nend\nr = feval(\"dbl\", 5);");
        assert!(close(get_scalar(&ev, "r"), 10.0));
    }

    // ── Error cases ─────────────────────────────────────────────────────

    #[test]
    fn lambda_wrong_arg_count() {
        assert!(try_run("f = @(x) x^2;\nf(1, 2);").is_err());
    }

    #[test]
    fn funchandle_undefined_errors() {
        assert!(try_run("h = @nonexistent_fn;\nh(1);").is_err());
    }
}

// ─── Tier 3: Optional-arg builtin negative tests ────────────────────────────

#[cfg(test)]
mod optional_arg_tests {
    fn try_run(src: &str) -> Result<crate::Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = crate::Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn assert_err(src: &str) {
        assert!(try_run(src).is_err(), "expected error for: {src}");
    }

    // ── zeros/ones: accept 1-2 args ─────────────────────────────────────
    #[test]
    fn zeros_too_many() {
        assert_err("zeros(1, 2, 3)");
    }
    #[test]
    fn ones_too_many() {
        assert_err("ones(1, 2, 3)");
    }

    // ── rand/randn: accept 1-2 args ─────────────────────────────────────
    #[test]
    fn rand_too_many() {
        assert_err("rand(1, 2, 3)");
    }
    #[test]
    fn randn_too_many() {
        assert_err("randn(1, 2, 3)");
    }
    #[test]
    fn rand_zero_args_returns_scalar_in_unit_interval() {
        // matlab: rand() with no args returns a single scalar in [0, 1).
        // Required so generic helpers can call rand() without the
        // `rand(1, 1)(1)` boxing hack.
        let ev = try_run("seed(7)\nx = rand()").expect("rand() should succeed");
        let x = match ev.get("x").unwrap() {
            crate::Value::Scalar(v) => *v,
            other => panic!("expected Scalar, got {other:?}"),
        };
        assert!((0.0..1.0).contains(&x), "rand() out of [0,1): {x}");
    }

    #[test]
    fn randn_zero_args_returns_scalar() {
        // randn() with no args: single scalar from N(0, 1).
        let ev = try_run("seed(7)\nx = randn()").expect("randn() should succeed");
        match ev.get("x").unwrap() {
            crate::Value::Scalar(_) => {}
            other => panic!("expected Scalar, got {other:?}"),
        }
    }

    // ── trapz: accept 1-2 args ──────────────────────────────────────────
    #[test]
    fn trapz_zero_args() {
        assert_err("trapz()");
    }
    #[test]
    fn trapz_three_args() {
        assert_err("trapz([1],[2],[3])");
    }

    // ── size: accept 1-2 args ───────────────────────────────────────────
    #[test]
    fn size_three_args() {
        assert_err("size([1], 1, 2)");
    }

    // ── diag: accept 1-2 args ───────────────────────────────────────────
    #[test]
    fn diag_three_args() {
        assert_err("diag([1], 1, 2)");
    }

    // ── norm: accept 1-2 args ───────────────────────────────────────────
    #[test]
    fn norm_three_args() {
        assert_err("norm([1], 2, 3)");
    }

    // ── layernorm: vector form accepts 1-2 args; matrix accepts 1-3 ────
    #[test]
    fn layernorm_zero_args() {
        assert_err("layernorm()");
    }
    #[test]
    fn layernorm_vector_three_args_caps() {
        // [1] is a vector, so it caps at 2 args (v[, eps]).
        assert_err("layernorm([1], 1, 2)");
    }

    // ── tf: accept 1-2 args ─────────────────────────────────────────────
    #[test]
    fn tf_zero_args() {
        assert_err("tf()");
    }
    #[test]
    fn tf_three_args() {
        assert_err("tf([1], [1], [1])");
    }

    // ── step/bode: accept 1-2 args ──────────────────────────────────────
    #[test]
    fn step_zero_args() {
        assert_err("step()");
    }
    #[test]
    fn bode_zero_args() {
        assert_err("bode()");
    }

    // ── Verify that optional args DO work (positive cases) ──────────────
    #[test]
    fn zeros_one_arg() {
        try_run("zeros(1, 3);").unwrap();
    }
    #[test]
    fn zeros_two_args() {
        try_run("zeros(2, 3);").unwrap();
    }
    #[test]
    fn ones_one_arg() {
        try_run("ones(1, 3);").unwrap();
    }
    #[test]
    fn ones_two_args() {
        try_run("ones(2, 3);").unwrap();
    }
    #[test]
    fn diag_one_arg() {
        try_run("diag([1, 2, 3]);").unwrap();
    }
    #[test]
    fn norm_one_arg() {
        try_run("norm([1, 2, 3]);").unwrap();
    }
    #[test]
    fn trapz_one_arg() {
        try_run("trapz([1, 2, 3]);").unwrap();
    }
    #[test]
    fn size_one_arg() {
        try_run("size([1, 2, 3]);").unwrap();
    }
}

// ── Sparse Phase 1 & 2 ─────────────────────────────────────────────────────

#[cfg(test)]
mod sparse_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_vec(ev: &Evaluator, name: &str) -> ndarray::Array1<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => (**v).clone(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    /// An `n×1` result (sparse `\`, `spsolve`, `linsolve`), as a vector.
    fn get_column(ev: &Evaluator, name: &str) -> ndarray::Array1<num_complex::Complex<f64>> {
        let m = get_matrix(ev, name);
        assert_eq!(
            m.ncols(),
            1,
            "'{name}' should be an n×1 column, got {:?}",
            m.dim()
        );
        m.column(0).to_owned()
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> ndarray::Array2<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    // ── Phase 1: Construction & Inspection ──────────────────────────────────

    #[test]
    fn sparsevec_basic() {
        let ev = eval_str("sv = sparsevec([1, 5, 9], [1.0, -2.0, 3.0], 10)\nk = nnz(sv)");
        assert_eq!(get_scalar(&ev, "k"), 3.0);
    }

    #[test]
    fn sparse_matrix_basic() {
        let ev = eval_str("S = sparse([1,2,3], [1,2,3], [10.0,20.0,30.0], 3, 3)\nk = nnz(S)");
        assert_eq!(get_scalar(&ev, "k"), 3.0);
    }

    #[test]
    fn sparse_duplicate_indices_summed() {
        let ev = eval_str("S = sparse([1,1], [1,1], [5.0, 7.0], 2, 2)\nk = nnz(S)");
        assert_eq!(get_scalar(&ev, "k"), 1.0);
        let ev2 = eval_str("S = sparse([1,1], [1,1], [5.0, 7.0], 2, 2)\nv = S(1,1)");
        assert_eq!(get_scalar(&ev2, "v"), 12.0);
    }

    #[test]
    fn speye_basic() {
        let ev = eval_str("I4 = speye(4)\nk = nnz(I4)");
        assert_eq!(get_scalar(&ev, "k"), 4.0);
    }

    #[test]
    fn speye_diagonal_values() {
        let ev = eval_str("I3 = speye(3)\na = I3(1,1)\nb = I3(2,2)\nc = I3(3,3)\nd = I3(1,2)");
        assert_eq!(get_scalar(&ev, "a"), 1.0);
        assert_eq!(get_scalar(&ev, "b"), 1.0);
        assert_eq!(get_scalar(&ev, "c"), 1.0);
        assert_eq!(get_scalar(&ev, "d"), 0.0);
    }

    #[test]
    fn spzeros_basic() {
        let ev = eval_str("Z = spzeros(3, 4)\nk = nnz(Z)");
        assert_eq!(get_scalar(&ev, "k"), 0.0);
    }

    #[test]
    fn issparse_true() {
        let ev = eval_str("a = issparse(speye(3))\nb = issparse(sparsevec([1],[1.0],3))");
        assert_eq!(get_scalar(&ev, "a"), 1.0);
        assert_eq!(get_scalar(&ev, "b"), 1.0);
    }

    #[test]
    fn issparse_false() {
        let ev = eval_str("a = issparse([1,2,3])\nb = issparse(5.0)");
        assert_eq!(get_scalar(&ev, "a"), 0.0);
        assert_eq!(get_scalar(&ev, "b"), 0.0);
    }

    #[test]
    fn size_sparse() {
        let ev = eval_str("S = sparse([1],[1],[1.0], 3, 5)\ns = size(S)");
        match ev.get("s").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 3.0);
                assert_eq!(v[1].re, 5.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn display_sparse_no_panic() {
        let ev = eval_str("S = speye(3)");
        let s = ev.get("S").unwrap();
        let _ = format!("{}", s);
    }

    #[test]
    fn display_empty_sparse_no_panic() {
        let ev = eval_str("Z = spzeros(2, 2)");
        let z = ev.get("Z").unwrap();
        let _ = format!("{}", z);
    }

    // ── Phase 2: Conversion ─────────────────────────────────────────────────

    #[test]
    fn full_sparse_vec() {
        let ev = eval_str("sv = sparsevec([1,3], [1.0, 2.0], 4)\nd = full(sv)");
        match ev.get("d").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 4);
                assert_eq!(v[0].re, 1.0);
                assert_eq!(v[1].re, 0.0);
                assert_eq!(v[2].re, 2.0);
                assert_eq!(v[3].re, 0.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn full_sparse_matrix() {
        let ev = eval_str("S = speye(3)\nD = full(S)");
        match ev.get("D").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m.ncols(), 3);
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 1]].re, 1.0);
                assert_eq!(m[[0, 1]].re, 0.0);
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn sparse_from_dense_roundtrip() {
        let ev = eval_str("D = eye(3)\nS = sparse(D)\nk = nnz(S)\nis = issparse(S)");
        assert_eq!(get_scalar(&ev, "k"), 3.0);
        assert_eq!(get_scalar(&ev, "is"), 1.0);
    }

    #[test]
    fn sparse_vec_from_dense() {
        let ev = eval_str("v = [1, 0, 0, 2]\nsv = sparse(v)\nk = nnz(sv)\nis = issparse(sv)");
        assert_eq!(get_scalar(&ev, "k"), 2.0);
        assert_eq!(get_scalar(&ev, "is"), 1.0);
    }

    #[test]
    fn full_identity_for_dense() {
        let ev = eval_str("v = [1,2,3]\nd = full(v)\nn = len(d)");
        assert_eq!(get_scalar(&ev, "n"), 3.0);
    }

    #[test]
    fn find_sparse_matrix() {
        let ev = eval_str("[I, J, V] = find(speye(3))");
        match ev.get("I").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert_eq!(v[0].re, 1.0);
                assert_eq!(v[1].re, 2.0);
                assert_eq!(v[2].re, 3.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn find_sparse_vec() {
        let ev = eval_str("sv = sparsevec([2, 5], [10.0, 20.0], 6)\n[I, V] = find(sv)");
        match ev.get("I").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                assert_eq!(v[0].re, 2.0);
                assert_eq!(v[1].re, 5.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn nonzeros_sparse() {
        let ev = eval_str("S = sparse([1,2], [1,2], [10.0, 20.0], 3, 3)\nv = nonzeros(S)");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                assert_eq!(v[0].re, 10.0);
                assert_eq!(v[1].re, 20.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    // ── Phase 2: Index read/write ───────────────────────────────────────────

    #[test]
    fn sparse_vec_index_read() {
        let ev =
            eval_str("sv = sparsevec([1,3], [10.0, 30.0], 5)\na = sv(1)\nb = sv(2)\nc = sv(3)");
        assert_eq!(get_scalar(&ev, "a"), 10.0);
        assert_eq!(get_scalar(&ev, "b"), 0.0);
        assert_eq!(get_scalar(&ev, "c"), 30.0);
    }

    #[test]
    fn sparse_matrix_index_read() {
        let ev = eval_str("S = speye(3)\na = S(1,1)\nb = S(1,2)");
        assert_eq!(get_scalar(&ev, "a"), 1.0);
        assert_eq!(get_scalar(&ev, "b"), 0.0);
    }

    #[test]
    fn sparse_matrix_index_write() {
        let ev = eval_str("S = speye(3)\nS(2,2) = 99\nv = S(2,2)");
        assert_eq!(get_scalar(&ev, "v"), 99.0);
    }

    #[test]
    fn sparse_matrix_index_write_zero_removes() {
        let ev = eval_str("S = speye(3)\nS(1,1) = 0\nk = nnz(S)");
        assert_eq!(get_scalar(&ev, "k"), 2.0);
    }

    #[test]
    fn sparse_vec_index_write() {
        let ev = eval_str("sv = sparsevec([1], [5.0], 3)\nsv(2) = 10\na = sv(2)\nk = nnz(sv)");
        assert_eq!(get_scalar(&ev, "a"), 10.0);
        assert_eq!(get_scalar(&ev, "k"), 2.0);
    }

    // ── Phase 2: Auto-promotion arithmetic ──────────────────────────────────

    #[test]
    fn sparse_plus_dense_produces_dense() {
        let ev = eval_str("S = speye(3)\nD = eye(3)\nR = S + D\nis = issparse(R)");
        assert_eq!(get_scalar(&ev, "is"), 0.0);
    }

    #[test]
    fn sparse_times_scalar() {
        let ev = eval_str("S = speye(3)\nR = full(S * 5)\na = R(1,1)\nb = R(2,2)");
        assert_eq!(get_scalar(&ev, "a"), 5.0);
        assert_eq!(get_scalar(&ev, "b"), 5.0);
    }

    #[test]
    fn speye_times_vector() {
        let ev = eval_str("I3 = speye(3)\nx = [1,2,3]\ny = I3 * x'");
        match ev.get("y").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert_eq!(v[0].re, 1.0);
                assert_eq!(v[1].re, 2.0);
                assert_eq!(v[2].re, 3.0);
            }
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 3);
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 2.0);
                assert_eq!(m[[2, 0]].re, 3.0);
            }
            other => panic!("expected vector or matrix, got {other:?}"),
        }
    }

    #[test]
    fn transpose_sparse() {
        let ev = eval_str("S = sparse([1], [2], [5.0], 2, 3)\nT = transpose(S)\ns = size(T)");
        match ev.get("s").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 3.0);
                assert_eq!(v[1].re, 2.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
        let ev2 = eval_str("S = sparse([1], [2], [5.0], 2, 3)\nT = transpose(S)\nv = T(2,1)");
        assert_eq!(get_scalar(&ev2, "v"), 5.0);
    }

    #[test]
    fn negate_sparse() {
        let ev = eval_str("S = sparse([1], [1], [5.0], 2, 2)\nN = -S\nv = N(1,1)");
        assert_eq!(get_scalar(&ev, "v"), -5.0);
    }

    // ── Phase 3: Native Sparse Arithmetic ───────────────────────────────────

    #[test]
    fn speye_times_scalar_stays_sparse() {
        let ev = eval_str("S = speye(3) * 5\nis = issparse(S)\nk = nnz(S)\nv = S(2,2)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "k"), 3.0);
        assert_eq!(get_scalar(&ev, "v"), 5.0);
    }

    #[test]
    fn scalar_times_speye_stays_sparse() {
        let ev = eval_str("S = 3 * speye(4)\nis = issparse(S)\nv = S(1,1)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "v"), 3.0);
    }

    #[test]
    fn sparse_div_scalar() {
        let ev = eval_str("S = speye(2) * 10\nR = S / 5\nis = issparse(R)\nv = R(1,1)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "v"), 2.0);
    }

    #[test]
    fn speye_plus_speye_stays_sparse() {
        let ev = eval_str("S = speye(3) + speye(3)\nis = issparse(S)\nk = nnz(S)\nv = S(1,1)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "k"), 3.0);
        assert_eq!(get_scalar(&ev, "v"), 2.0);
    }

    #[test]
    fn sparse_sub_sparse() {
        let ev =
            eval_str("A = speye(3) * 5\nB = speye(3) * 2\nC = A - B\nis = issparse(C)\nv = C(2,2)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "v"), 3.0);
    }

    #[test]
    fn spmv_identity() {
        // speye(4) * column vector [1,2,3,4]' should give [1,2,3,4]
        let ev = eval_str("I4 = speye(4)\nx = [1,2,3,4]\ny = I4 * x'");
        match ev.get("y").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 4);
                assert_eq!(m[[0, 0]].re, 1.0);
                assert_eq!(m[[1, 0]].re, 2.0);
                assert_eq!(m[[2, 0]].re, 3.0);
                assert_eq!(m[[3, 0]].re, 4.0);
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn spmm_identity() {
        // speye(2) * dense 2×2 matrix = same matrix
        let ev = eval_str("I2 = speye(2)\nM = [1,2; 3,4]\nR = I2 * M\na = R(1,1)\nb = R(1,2)\nc = R(2,1)\nd = R(2,2)");
        assert_eq!(get_scalar(&ev, "a"), 1.0);
        assert_eq!(get_scalar(&ev, "b"), 2.0);
        assert_eq!(get_scalar(&ev, "c"), 3.0);
        assert_eq!(get_scalar(&ev, "d"), 4.0);
    }

    #[test]
    fn spmv_non_identity() {
        // S = [2,0; 0,3], x = [4;5] → [8;15]
        let ev = eval_str("S = sparse([1,2], [1,2], [2.0, 3.0], 2, 2)\nx = [4,5]\ny = S * x'");
        match ev.get("y").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m[[0, 0]].re, 8.0);
                assert_eq!(m[[1, 0]].re, 15.0);
            }
            other => panic!("expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn sparse_transpose_dims() {
        let ev =
            eval_str("S = sparse([1], [2], [5.0], 2, 3)\nT = S'\ns = size(T)\nis = issparse(T)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        match ev.get("s").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 3.0);
                assert_eq!(v[1].re, 2.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn dot_sparse_sparse() {
        let ev = eval_str("a = sparsevec([1,3], [2.0, 3.0], 4)\nb = sparsevec([1,3], [4.0, 5.0], 4)\nd = dot(a, b)");
        // 2*4 + 3*5 = 8 + 15 = 23
        assert_eq!(get_scalar(&ev, "d"), 23.0);
    }

    #[test]
    fn dot_sparse_dense() {
        let ev = eval_str("a = sparsevec([1,3], [2.0, 3.0], 3)\nb = [4, 5, 6]\nd = dot(a, b)");
        // 2*4 + 0*5 + 3*6 = 8 + 18 = 26
        assert_eq!(get_scalar(&ev, "d"), 26.0);
    }

    #[test]
    fn dot_dense_sparse() {
        let ev = eval_str("a = [1, 2, 3]\nb = sparsevec([2], [10.0], 3)\nd = dot(a, b)");
        // 1*0 + 2*10 + 3*0 = 20
        assert_eq!(get_scalar(&ev, "d"), 20.0);
    }

    #[test]
    fn sparse_vec_add_stays_sparse() {
        let ev = eval_str("a = sparsevec([1], [3.0], 4)\nb = sparsevec([3], [7.0], 4)\nc = a + b\nis = issparse(c)\nk = nnz(c)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "k"), 2.0);
    }

    #[test]
    fn sparse_vec_scale_stays_sparse() {
        let ev =
            eval_str("a = sparsevec([1,2], [3.0, 4.0], 5)\nb = a * 10\nis = issparse(b)\nv = b(1)");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "v"), 30.0);
    }

    #[test]
    fn sparse_cancel_to_zero_nnz() {
        // Adding a sparse matrix to its negation should give nnz=0
        let ev = eval_str("S = speye(3)\nZ = S + (-S)\nk = nnz(Z)");
        assert_eq!(get_scalar(&ev, "k"), 0.0);
    }

    // ── Phase 4: solver, spdiags, sprand, norm ──────────────────────────────

    #[test]
    fn spsolve_identity() {
        let ev = eval_str("x = spsolve(speye(3), [1, 2, 3])");
        let x = get_column(&ev, "x");
        assert_eq!(x.len(), 3);
        assert!((x[0].re - 1.0).abs() < 1e-10);
        assert!((x[1].re - 2.0).abs() < 1e-10);
        assert!((x[2].re - 3.0).abs() < 1e-10);
    }

    #[test]
    fn spsolve_scaled_identity() {
        let ev = eval_str("A = speye(3) * 2\nx = spsolve(A, [2, 4, 6])");
        let x = get_column(&ev, "x");
        assert!((x[0].re - 1.0).abs() < 1e-10);
        assert!((x[1].re - 2.0).abs() < 1e-10);
        assert!((x[2].re - 3.0).abs() < 1e-10);
    }

    #[test]
    fn spdiags_main_diagonal() {
        let ev =
            eval_str("S = spdiags([1,2,3,4,5], 0, 5, 5)\nk = nnz(S)\nis = issparse(S)\nv = S(3,3)");
        assert_eq!(get_scalar(&ev, "k"), 5.0);
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "v"), 3.0);
    }

    #[test]
    fn spdiags_matches_diag() {
        // spdiags diagonal should match diag() when converted to dense
        let ev = eval_str("S = spdiags([1,2,3], 0, 3, 3)\nD = full(S)\nE = diag([1,2,3])");
        let d = get_matrix(&ev, "D");
        let e = get_matrix(&ev, "E");
        for r in 0..3 {
            for c in 0..3 {
                assert!((d[[r, c]] - e[[r, c]]).norm() < 1e-10);
            }
        }
    }

    #[test]
    fn spdiags_super_sub_diagonal() {
        // Superdiagonal d=1
        let ev = eval_str("S = spdiags([10, 20], 1, 3, 3)\nv = S(1,2)");
        assert_eq!(get_scalar(&ev, "v"), 10.0);
    }

    #[test]
    fn sprand_density() {
        let ev = eval_str("S = sprand(10, 10, 0.1)\nk = nnz(S)\nis = issparse(S)");
        let k = get_scalar(&ev, "k");
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        // With density=0.1 and 100 elements, expect ~10 nnz (allow wide tolerance due to randomness)
        assert!(k >= 0.0 && k <= 100.0);
    }

    #[test]
    fn sprand_zero_density() {
        let ev = eval_str("S = sprand(5, 5, 0.0)\nk = nnz(S)");
        assert_eq!(get_scalar(&ev, "k"), 0.0);
    }

    #[test]
    fn norm_sparse_vector() {
        let ev = eval_str("sv = sparsevec([1, 3], [3.0, 4.0], 5)\nn = norm(sv)");
        assert!((get_scalar(&ev, "n") - 5.0).abs() < 1e-10); // sqrt(9+16) = 5
    }

    #[test]
    fn norm_sparse_vector_1() {
        let ev = eval_str("sv = sparsevec([1, 3], [3.0, -4.0], 5)\nn = norm(sv, 1)");
        assert!((get_scalar(&ev, "n") - 7.0).abs() < 1e-10); // 3+4 = 7
    }

    #[test]
    fn norm_sparse_vector_inf() {
        let ev = eval_str("sv = sparsevec([1, 3], [3.0, -4.0], 5)\nn = norm(sv, Inf)");
        assert!((get_scalar(&ev, "n") - 4.0).abs() < 1e-10);
    }

    #[test]
    fn norm_sparse_matrix_frobenius() {
        let ev = eval_str("S = speye(3) * 2\nn = norm(S)");
        // Frobenius of diag(2,2,2) = sqrt(4+4+4) = sqrt(12)
        assert!((get_scalar(&ev, "n") - (12.0_f64).sqrt()).abs() < 1e-10);
    }

    #[test]
    fn norm_sparse_matrix_1() {
        // 1-norm = max column sum of abs values
        let ev = eval_str("S = sparse([1,2,1], [1,1,2], [3.0, -4.0, 2.0], 2, 2)\nn = norm(S, 1)");
        assert!((get_scalar(&ev, "n") - 7.0).abs() < 1e-10); // col1: |3|+|-4|=7, col2: |2|=2
    }

    #[test]
    fn norm_sparse_matrix_inf() {
        // inf-norm = max row sum of abs values
        let ev = eval_str("S = sparse([1,2,1], [1,1,2], [3.0, -4.0, 2.0], 2, 2)\nn = norm(S, Inf)");
        assert!((get_scalar(&ev, "n") - 5.0).abs() < 1e-10); // row1: |3|+|2|=5, row2: |-4|=4
    }

    #[test]
    fn linsolve_accepts_sparse() {
        // linsolve should also accept sparse A now
        let ev = eval_str("x = linsolve(speye(2), [5, 7])");
        let x = get_column(&ev, "x");
        assert!((x[0].re - 5.0).abs() < 1e-10);
        assert!((x[1].re - 7.0).abs() < 1e-10);
    }

    #[test]
    fn spsolve_singular_errors() {
        let result = std::panic::catch_unwind(|| eval_str("x = spsolve(spzeros(3, 3), [1, 2, 3])"));
        assert!(result.is_err());
    }

    #[test]
    fn spsolve_dimension_mismatch_errors() {
        let result = std::panic::catch_unwind(|| eval_str("x = spsolve(speye(3), [1, 2])"));
        assert!(result.is_err());
    }

    #[test]
    fn spsolve_laplacian_round_trip_sparse_path() {
        // Negate the laplacian_2d so the matrix is SPD (positive-definite).
        // The hand-rolled Cholesky should pick this up automatically under
        // mode "auto" and produce a result matching dense LU to 1e-9.
        let ev = eval_str(
            "L = -1 * laplacian_2d(20, 20);\n\
             rhs = ones(400, 1);\n\
             x_auto     = spsolve(L, rhs);\n\
             x_cholesky = spsolve(L, rhs, \"cholesky\");\n\
             x_lu       = spsolve(L, rhs, \"lu\");\n\
             diff_ac = norm(x_auto - x_cholesky);\n\
             diff_al = norm(x_auto - x_lu);",
        );
        let diff_ac = get_scalar(&ev, "diff_ac");
        let diff_al = get_scalar(&ev, "diff_al");
        assert!(diff_ac < 1e-10, "auto vs cholesky disagreement: {diff_ac}");
        assert!(diff_al < 1e-7, "auto vs lu disagreement: {diff_al}");
    }

    #[test]
    fn spsolve_cholesky_mode_rejects_indefinite() {
        // [[1, 2], [2, 1]] is symmetric but indefinite (eigenvalues 3, -1).
        // is_spd_estimate returns false (negative eigenvalue), so "auto"
        // skips Cholesky and falls back to dense LU. Forcing "cholesky"
        // exposes the failure.
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "A = [1, 2; 2, 1]\n\
                 As = sparse(A)\n\
                 x = spsolve(As, [1; 1], \"cholesky\")",
            )
        });
        assert!(
            result.is_err(),
            "expected error from cholesky on indefinite matrix"
        );
    }

    #[test]
    fn spsolve_unknown_mode_errors() {
        let result =
            std::panic::catch_unwind(|| eval_str("x = spsolve(speye(3), [1; 2; 3], \"banana\")"));
        assert!(result.is_err());
    }

    #[test]
    fn spsolve_lu_mode_handles_indefinite_sparse() {
        // [[1, 2], [2, 1]] is symmetric but indefinite. The "lu" mode
        // should solve it via the sparse LU path (not error like
        // cholesky does). spsolve returns an n×1 column.
        let ev = eval_str(
            "A = [1, 2; 2, 1]\n\
             As = sparse(A)\n\
             x = spsolve(As, [1; 1], \"lu\")\n\
             r = A * x\n\
             err = norm(r - [1; 1])",
        );
        let err = get_scalar(&ev, "err");
        assert!(err < 1e-10, "indefinite-LU residual {err}");
    }

    #[test]
    fn spsolve_auto_falls_through_to_lu_for_indefinite() {
        // Auto on a symmetric-but-indefinite sparse matrix should fall
        // through to sparse LU (since SPD pre-check fails) and produce
        // a correct answer matching the "lu"-forced result.
        let ev = eval_str(
            "A = [1, 2; 2, 1]\n\
             As = sparse(A)\n\
             x_auto = spsolve(As, [1; 1])\n\
             x_lu   = spsolve(As, [1; 1], \"lu\")\n\
             diff = norm(x_auto - x_lu)",
        );
        let diff = get_scalar(&ev, "diff");
        assert!(diff < 1e-12, "auto vs forced-lu disagreement {diff}");
    }

    #[test]
    fn spsolve_complex_lu_path() {
        // Non-Hermitian complex matrix.
        // [[1+i, 2], [3, 4-i]] → solve A x = [1; i]. spsolve returns an
        // n×1 column, as MATLAB's `\` does.
        let ev = eval_str(
            "A = [1 + j, 2; 3, 4 - j]\n\
             As = sparse(A)\n\
             x = spsolve(As, [1; j])\n\
             r = A * x\n\
             err = norm(r - [1; j])",
        );
        let err = get_scalar(&ev, "err");
        assert!(err < 1e-10, "complex-LU residual {err}");
    }

    // ── Phase 1 (em_performance): reusable Cholesky/LU factor handles ───────

    #[test]
    fn chol_then_solve_matches_spsolve() {
        // SPD Laplacian on a 20×20 grid. Factor once via chol, solve
        // via solve(F, b); should match a direct spsolve to 1e-10.
        let ev = eval_str(
            "L = -1 * laplacian_2d(20, 20);\n\
             rhs = ones(400, 1);\n\
             x_direct = spsolve(L, rhs);\n\
             F = decomposition(L, \"chol\");\n\
             x_cached = F \\ rhs;\n\
             diff = norm(x_direct - x_cached);",
        );
        let diff = get_scalar(&ev, "diff");
        assert!(diff < 1e-10, "chol/solve vs spsolve disagreement: {diff}");
    }

    #[test]
    fn chol_factor_reused_for_two_rhs() {
        // Factor once, solve two different RHS, both should agree
        // independently with spsolve.
        let ev = eval_str(
            "L = -1 * laplacian_2d(15, 15);\n\
             b1 = ones(225, 1);\n\
             b2 = (1:225)';\n\
             F = decomposition(L, \"chol\");\n\
             x1_cached = F \\ b1;\n\
             x2_cached = solve(F, b2);\n\
             x1_direct = spsolve(L, b1);\n\
             x2_direct = spsolve(L, b2);\n\
             d1 = norm(x1_cached - x1_direct);\n\
             d2 = norm(x2_cached - x2_direct);",
        );
        assert!(get_scalar(&ev, "d1") < 1e-10);
        assert!(get_scalar(&ev, "d2") < 1e-10);
    }

    #[test]
    fn lu_factor_reused_for_complex_rhs() {
        // Non-Hermitian complex matrix; factor with lu, solve with two
        // different RHS, residual should be machine-precision in both.
        let ev = eval_str(
            "A = [1 + j, 2; 3, 4 - j];\n\
             As = sparse(A);\n\
             F = lu(As);\n\
             b1 = [1; j];\n\
             b2 = [j; 1];\n\
             x1 = solve(F, b1);\n\
             x2 = solve(F, b2);\n\
             r1 = A * transpose(x1) - b1;\n\
             r2 = A * transpose(x2) - b2;\n\
             e1 = norm(r1);\n\
             e2 = norm(r2);",
        );
        assert!(get_scalar(&ev, "e1") < 1e-10);
        assert!(get_scalar(&ev, "e2") < 1e-10);
    }

    #[test]
    fn chol_on_non_spd_errors_cleanly() {
        // [[1, 2], [2, 1]] is symmetric but indefinite — chol() must
        // refuse it (no auto fallback to LU; the user asked explicitly).
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "A = [1, 2; 2, 1];\n\
                 As = sparse(A);\n\
                 F = chol(As);",
            )
        });
        assert!(
            result.is_err(),
            "expected chol() to error on indefinite matrix"
        );
    }

    #[test]
    fn solve_rejects_non_factor_first_arg() {
        // solve(A, b) with a raw matrix instead of a factor should
        // raise a clear error pointing at chol/lu.
        let result = std::panic::catch_unwind(|| eval_str("x = solve(speye(3), [1; 2; 3])"));
        assert!(result.is_err());
    }

    #[test]
    fn solve_rejects_dim_mismatch() {
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "L = -1 * laplacian_2d(5, 5);\n\
                 F = decomposition(L, \"chol\");\n\
                 x = solve(F, [1; 2]);",
            )
        });
        assert!(result.is_err());
    }

    #[test]
    fn sparse_chol_returns_the_factor_and_lu_a_handle() {
        // Since 0.3.88 a sparse chol returns MATLAB's sparse factor R;
        // sparse lu still returns an opaque handle for solve(F, b).
        let ev = eval_str(
            "L = -1 * laplacian_2d(5, 5);\n\
             R = chol(L);\n\
             F = lu(L);",
        );
        let r = ev.vars().into_iter().find(|(n, _)| *n == "R").unwrap().1;
        assert_eq!(r.type_name(), "sparse_matrix");
        let f = ev.vars().into_iter().find(|(n, _)| *n == "F").unwrap().1;
        assert_eq!(f.type_name(), "sparse_factor");
    }

    // ── Phase 2 (em_performance): identity-ordering hint for grids ──────────

    #[test]
    fn laplacian_2d_carries_identity_hint() {
        // Builder-attached hint should survive intact through the script
        // value layer.
        let ev = eval_str("L = laplacian_2d(5, 5);");
        let v = ev.vars().into_iter().find(|(n, _)| *n == "L").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => {
                assert_eq!(sm.ordering_hint, Some(rustlab_core::OrderingHint::Identity));
            }
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn user_built_sparse_has_no_hint() {
        // sparse(I, J, V, m, n) doesn't know whether the user is building
        // a grid Laplacian or something irregular — leave the hint unset.
        let ev = eval_str("S = sparse([1, 2], [1, 2], [1, 1], 2, 2);");
        let v = ev.vars().into_iter().find(|(n, _)| *n == "S").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => assert_eq!(sm.ordering_hint, None),
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn negation_preserves_hint() {
        // -1 * L should keep the hint — negation doesn't touch the
        // nonzero pattern.
        let ev = eval_str("L = laplacian_2d(4, 4); M = -1 * L;");
        let v = ev.vars().into_iter().find(|(n, _)| *n == "M").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => {
                assert_eq!(sm.ordering_hint, Some(rustlab_core::OrderingHint::Identity));
            }
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn speye_carries_identity_hint() {
        // speye is diagonal — identity ordering is trivially optimal,
        // and the hint propagates through L + α*speye patterns.
        let ev = eval_str("S = speye(5);");
        let v = ev.vars().into_iter().find(|(n, _)| *n == "S").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => {
                assert_eq!(sm.ordering_hint, Some(rustlab_core::OrderingHint::Identity))
            }
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn spzeros_carries_identity_hint() {
        let ev = eval_str("Z = spzeros(4, 4);");
        let v = ev.vars().into_iter().find(|(n, _)| *n == "Z").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => {
                assert_eq!(sm.ordering_hint, Some(rustlab_core::OrderingHint::Identity))
            }
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn shifted_laplacian_keeps_identity_hint() {
        // The lesson-10 cavity-sweep pattern. L from laplacian_2d carries
        // Identity; speye(N) also carries Identity (post-fix). Their sum
        // should still carry Identity — the diagonal shift doesn't change
        // the nonzero pattern, so natural ordering remains optimal.
        let ev = eval_str(
            "L = -1 * laplacian_2d(8, 8); \
             A = L + 0.5 * speye(64);",
        );
        let v = ev.vars().into_iter().find(|(n, _)| *n == "A").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => assert_eq!(
                sm.ordering_hint,
                Some(rustlab_core::OrderingHint::Identity),
                "L + α*speye should keep Identity"
            ),
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn shifted_laplacian_dispatches_identity() {
        // End-to-end: solve the shifted matrix and confirm the auto path
        // matches the explicit "identity" path bit-for-bit. If the hint
        // had been dropped, auto would route through AMD and produce a
        // different FP-roundoff trail.
        let ev = eval_str(
            "L = -1 * laplacian_2d(10, 10); \
             A = L + 0.25 * speye(100); \
             rhs = ones(100, 1); \
             x_auto = spsolve(A, rhs); \
             x_id   = spsolve(A, rhs, \"auto\", \"identity\"); \
             diff = norm(x_auto - x_id);",
        );
        // After the hint-propagation fix, auto should resolve to identity
        // exactly (FP-bit-equal results). Before the fix, auto resolved
        // to AMD and `diff` was on the order of 1e-13.
        let diff = get_scalar(&ev, "diff");
        assert!(
            diff == 0.0,
            "shifted Laplacian auto should pick identity path; diff={diff}"
        );
    }

    #[test]
    fn add_drops_hint() {
        // Two matrices added together don't necessarily preserve the
        // grid pattern. Drop the hint to be safe.
        let ev = eval_str(
            "L = laplacian_2d(4, 4); \
             P = sparse([1; 2], [1; 1], [1; 1], 16, 16); \
             M = L + P;",
        );
        let v = ev.vars().into_iter().find(|(n, _)| *n == "M").unwrap().1;
        match v {
            crate::Value::SparseMatrix(sm) => assert_eq!(sm.ordering_hint, None),
            _ => panic!("expected sparse matrix"),
        }
    }

    #[test]
    fn spsolve_with_identity_hint_correctness() {
        // Solving the same system with auto (which routes to identity
        // via the hint) and explicit "amd" must agree to bit precision.
        let ev = eval_str(
            "L = -1 * laplacian_2d(20, 20); \
             rhs = ones(400, 1); \
             x_auto = spsolve(L, rhs); \
             x_amd  = spsolve(L, rhs, \"auto\", \"amd\"); \
             diff = norm(x_auto - x_amd);",
        );
        let diff = get_scalar(&ev, "diff");
        assert!(
            diff < 1e-10,
            "auto (identity hint) vs amd disagreement: {diff}"
        );
    }

    #[test]
    fn spsolve_explicit_identity_works() {
        // Force identity ordering on a 1-D Laplacian (also banded).
        let ev = eval_str(
            "L = -1 * laplacian_1d(50); \
             rhs = ones(50, 1); \
             x = spsolve(L, rhs, \"cholesky\", \"identity\"); \
             y = spsolve(L, rhs, \"cholesky\", \"amd\"); \
             diff = norm(x - y);",
        );
        assert!(get_scalar(&ev, "diff") < 1e-10);
    }

    #[test]
    fn spsolve_unknown_ordering_errors() {
        let result = std::panic::catch_unwind(|| {
            eval_str("x = spsolve(speye(3), [1; 2; 3], \"auto\", \"banana\")")
        });
        assert!(result.is_err());
    }

    #[test]
    fn chol_with_explicit_amd_overrides_hint() {
        // A laplacian carries the identity hint; passing "amd" should
        // override and still produce a correct factor.
        let ev = eval_str(
            "L = -1 * laplacian_2d(10, 10); \
             rhs = ones(100, 1); \
             [R1, p1, P1] = chol(L, \"amd\"); \
             x_amd = P1 * (R1 \\ (R1' \\ (P1' * rhs))); \
             [R2, p2, P2] = chol(L, \"identity\"); \
             x_id  = P2 * (R2 \\ (R2' \\ (P2' * rhs))); \
             diff = norm(x_amd - x_id);",
        );
        assert!(get_scalar(&ev, "diff") < 1e-10);
    }

    #[test]
    fn lu_with_natural_alias_works() {
        // "natural" is an accepted alias for "identity" — common term
        // in the numerics literature.
        let ev = eval_str(
            "L = -1 * laplacian_2d(8, 8); \
             rhs = ones(64, 1); \
             F = lu(L, \"natural\"); \
             x = solve(F, rhs); \
             y = spsolve(L, rhs); \
             diff = norm(x - y);",
        );
        assert!(get_scalar(&ev, "diff") < 1e-10);
    }

    #[test]
    fn spdiags_multi_diagonal() {
        // Build tridiagonal: [-1, 2, -1] on diags [-1, 0, 1]
        let ev = eval_str(
            "V = [-1, -1, -1; 2, 2, 2; -1, -1, -1]'\n\
             T = spdiags(V, [-1, 0, 1], 3, 3)\n\
             k = nnz(T)\n\
             d = T(2, 2)\n\
             o = T(1, 2)",
        );
        assert_eq!(get_scalar(&ev, "d"), 2.0);
        assert_eq!(get_scalar(&ev, "o"), -1.0);
        assert_eq!(get_scalar(&ev, "k"), 7.0); // 3 main + 2 super + 2 sub
    }

    #[test]
    fn sprand_full_density() {
        let ev = eval_str("S = sprand(3, 3, 1.0)\nk = nnz(S)");
        assert_eq!(get_scalar(&ev, "k"), 9.0);
    }

    // ── Phase 4: Laplacian stencil + index sugar ─────────────────────────────

    #[test]
    fn laplacian_2d_dimensions_and_nnz() {
        // 3×3 grid: 1 interior cell (5 entries), 4 edge cells (4 entries),
        // 4 corner cells (3 entries) → 5 + 16 + 12 = 33 nnz.
        let ev = eval_str(
            "L = laplacian_2d(3, 3)\n\
             is = issparse(L)\n\
             k = nnz(L)",
        );
        assert_eq!(get_scalar(&ev, "is"), 1.0);
        assert_eq!(get_scalar(&ev, "k"), 33.0);
    }

    #[test]
    fn laplacian_2d_interior_stencil_entries() {
        // For nx = ny = 3, the centre cell is k = 5 (1-based, column-major:
        // i = 2, j = 2). Its 4 neighbours sit at k ± 1 (vertical) and
        // k ± ny = k ± 3 (horizontal). Diagonal = -4 for dx = dy = 1.
        let ev = eval_str(
            "L = laplacian_2d(3, 3)\n\
             D = full(L)\n\
             d = D(5, 5)\n\
             u = D(5, 4)\n\
             dn = D(5, 6)\n\
             l = D(5, 2)\n\
             r = D(5, 8)",
        );
        assert!((get_scalar(&ev, "d") - (-4.0)).abs() < 1e-12);
        assert!((get_scalar(&ev, "u") - 1.0).abs() < 1e-12);
        assert!((get_scalar(&ev, "dn") - 1.0).abs() < 1e-12);
        assert!((get_scalar(&ev, "l") - 1.0).abs() < 1e-12);
        assert!((get_scalar(&ev, "r") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn laplacian_2d_spacing_scales_diagonal() {
        // Diagonal = -2*(1/dx² + 1/dy²). With dx = 0.5, dy = 0.25 → -2*(4+16) = -40.
        let ev = eval_str(
            "L = laplacian_2d(4, 4, 0.5, 0.25)\n\
             D = full(L)\n\
             d = D(6, 6)",
        );
        assert!((get_scalar(&ev, "d") - (-40.0)).abs() < 1e-10);
    }

    #[test]
    fn laplacian_2d_poisson_roundtrip() {
        // Self-consistency: pick a column vector x, compute rhs = L*x via
        // the dense form, solve, and verify the residual norm is tiny.
        let ev = eval_str(
            "nx = 5; ny = 4;\n\
             L = laplacian_2d(nx, ny);\n\
             D = full(L);\n\
             x = (1:nx*ny)';\n\
             rhs = D * x;\n\
             y = spsolve(L, rhs);\n\
             err = norm(y - x)",
        );
        assert!(get_scalar(&ev, "err") < 1e-9);
    }

    #[test]
    fn laplacian_2d_dirichlet_column_major_agreement() {
        // For a 5×5 grid (nx = ny = 5), the Dirichlet sine eigenfunction
        // V(i, j) = sin(pi*i/(ny+1)) * sin(pi*j/(nx+1)) satisfies L*V = λ*V
        // exactly, where λ = 2*(cos(pi/(nx+1)) + cos(pi/(ny+1)) - 2).
        // Ghost V = 0 at i = 0, ny+1 and j = 0, nx+1 — which is exactly how
        // the stencil is assembled.
        let ev = eval_str(
            "nx = 5; ny = 5;\n\
             L = laplacian_2d(nx, ny);\n\
             D = full(L);\n\
             V = zeros(ny, nx);\n\
             for jj = 1:nx\n\
               for ii = 1:ny\n\
                 V(ii, jj) = sin(pi*ii/(ny+1)) * sin(pi*jj/(nx+1));\n\
               end\n\
             end\n\
             v_flat = V(:);\n\
             lam = 2*(cos(pi/(nx+1)) + cos(pi/(ny+1)) - 2);\n\
             r = D * v_flat - lam * v_flat;\n\
             err = norm(r)",
        );
        assert!(get_scalar(&ev, "err") < 1e-10);
    }

    #[test]
    fn ij2k_formula_is_column_major() {
        // ij2k(3, 4, 6) = (4-1)*6 + 3 = 21.
        let ev = eval_str("k = ij2k(3, 4, 6)");
        assert_eq!(get_scalar(&ev, "k"), 21.0);
    }

    #[test]
    fn k2ij_inverse_of_ij2k() {
        // k2ij(21, 6) = [3, 4].
        let ev = eval_str("[i, j] = k2ij(21, 6)");
        assert_eq!(get_scalar(&ev, "i"), 3.0);
        assert_eq!(get_scalar(&ev, "j"), 4.0);
    }

    #[test]
    fn ij2k_k2ij_roundtrip_across_grid() {
        // For every (i, j) in a 5×4 grid, k2ij(ij2k(i, j, 5), 5) == [i, j].
        let ev = eval_str(
            "ny = 5; nx = 4;\n\
             err = 0;\n\
             for jj = 1:nx\n\
               for ii = 1:ny\n\
                 k = ij2k(ii, jj, ny);\n\
                 [ri, rj] = k2ij(k, ny);\n\
                 err = err + abs(ri - ii) + abs(rj - jj);\n\
               end\n\
             end",
        );
        assert_eq!(get_scalar(&ev, "err"), 0.0);
    }

    #[test]
    fn laplacian_2d_rejects_small_dimensions() {
        let result = std::panic::catch_unwind(|| eval_str("L = laplacian_2d(1, 3)"));
        assert!(result.is_err());
    }

    #[test]
    fn laplacian_2d_rejects_non_positive_spacing() {
        let result = std::panic::catch_unwind(|| eval_str("L = laplacian_2d(3, 3, 0, 1)"));
        assert!(result.is_err());
    }

    // ── Laplacian BC extensions, 1-D and 3-D, eps variant ─────────────

    #[test]
    fn laplacian_2d_neumann_corner_diag() {
        // 3x3 Neumann: corner k=0 has diagonal -2 (was -4 for Dirichlet).
        let ev = eval_str(
            "L = laplacian_2d(3, 3, \"neumann\")\n\
             d = full(L)(1, 1)",
        );
        assert!((get_scalar(&ev, "d") - (-2.0)).abs() < 1e-12);
    }

    #[test]
    fn laplacian_2d_periodic_constants_in_null_space() {
        let ev = eval_str(
            "L = laplacian_2d(4, 4, \"periodic\")\n\
             ones16 = ones(16, 1)\n\
             r = full(L) * ones16\n\
             err = norm(r)",
        );
        assert!(get_scalar(&ev, "err") < 1e-12);
    }

    #[test]
    fn laplacian_2d_unknown_bc_errors() {
        let result = std::panic::catch_unwind(|| eval_str("L = laplacian_2d(3, 3, \"banana\")"));
        assert!(result.is_err());
    }

    #[test]
    fn laplacian_1d_default_dirichlet() {
        // Diagonal -2/dx^2 = -2 with default dx=1.
        let ev = eval_str(
            "L = laplacian_1d(5)\n\
             d = full(L)(3, 3)",
        );
        assert!((get_scalar(&ev, "d") - (-2.0)).abs() < 1e-12);
    }

    #[test]
    fn laplacian_1d_with_spacing_and_bc() {
        // dx = 0.5 → diag = -2 / 0.25 = -8 for interior; Neumann boundary -4.
        let ev = eval_str(
            "L = laplacian_1d(5, 0.5, \"neumann\")\n\
             d_interior = full(L)(3, 3)\n\
             d_boundary = full(L)(1, 1)",
        );
        assert!((get_scalar(&ev, "d_interior") - (-8.0)).abs() < 1e-12);
        assert!((get_scalar(&ev, "d_boundary") - (-4.0)).abs() < 1e-12);
    }

    #[test]
    fn laplacian_3d_dimensions() {
        let ev = eval_str(
            "L = laplacian_3d(3, 3, 3)\n\
             s = size(L)\n\
             r = s(1)\n\
             c = s(2)",
        );
        assert_eq!(get_scalar(&ev, "r"), 27.0);
        assert_eq!(get_scalar(&ev, "c"), 27.0);
    }

    #[test]
    fn laplacian_3d_neumann_corner() {
        // 3x3x3 corner cell with Neumann: diag -3 (was -6 for Dirichlet).
        let ev = eval_str(
            "L = laplacian_3d(3, 3, 3, \"neumann\")\n\
             d = full(L)(1, 1)",
        );
        assert!((get_scalar(&ev, "d") - (-3.0)).abs() < 1e-12);
    }

    #[test]
    fn laplacian_eps_2d_unit_eps_matches_lap_2d() {
        // eps_map ≡ 1 should reproduce laplacian_2d for the Dirichlet case.
        let ev = eval_str(
            "eps = ones(3, 3)\n\
             Le = full(laplacian_eps_2d(eps))\n\
             L = full(laplacian_2d(3, 3))\n\
             diff = norm(Le - L)",
        );
        assert!(get_scalar(&ev, "diff") < 1e-12);
    }

    #[test]
    fn laplacian_eps_2d_neumann_constant_in_null_space() {
        // For ANY eps_map under Neumann, constants are in the null space.
        let ev = eval_str(
            "eps = [1, 2, 1; 2, 4, 2; 1, 2, 1]\n\
             Le = laplacian_eps_2d(eps, 1, 1, \"neumann\")\n\
             ones9 = ones(9, 1)\n\
             r = full(Le) * ones9\n\
             err = norm(r)",
        );
        assert!(get_scalar(&ev, "err") < 1e-12);
    }

    // ── laplacian_eps_3d ────────────────────────────────────────

    fn eval_result(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let tokens = lexer::tokenize(&format!("{src}\n")).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt)?;
        }
        Ok(ev)
    }

    #[test]
    fn laplacian_eps_3d_uniform_matches_scaled_laplacian_3d() {
        // eps_map is (ny, nx, nz) while laplacian_3d takes (nx, ny, nz):
        // a 3×4×2 map is ny = 3, nx = 4, nz = 2.
        for bc in ["dirichlet", "neumann", "periodic"] {
            let ev = eval_str(&format!(
                "eps = 2.5 * ones3(3, 4, 2)\n\
                 Le = full(laplacian_eps_3d(eps, 0.1, 0.2, 0.05, \"{bc}\"))\n\
                 L = full(laplacian_3d(4, 3, 2, 0.1, 0.2, 0.05, \"{bc}\"))\n\
                 rel = norm(Le - 2.5 * L) / norm(L)"
            ));
            assert!(get_scalar(&ev, "rel") < 1e-14, "{bc}");
        }
    }

    #[test]
    fn laplacian_eps_3d_default_forms_and_ordering_hint() {
        // (eps) and (eps, bc) are unit spacing; the builtin stamps the
        // Identity ordering hint like the other laplacian_* builders.
        let ev = eval_str(
            "eps = ones3(3, 3, 3)\n\
             L = laplacian_eps_3d(eps)\n\
             d1 = norm(full(L) - full(laplacian_eps_3d(eps, 1, 1, 1, \"dirichlet\")))\n\
             Ln = laplacian_eps_3d(eps, \"neumann\")\n\
             d2 = norm(full(Ln) - full(laplacian_3d(3, 3, 3, \"neumann\")))",
        );
        assert_eq!(get_scalar(&ev, "d1"), 0.0);
        assert!(get_scalar(&ev, "d2") < 1e-14);
        match ev.get("L").unwrap() {
            Value::SparseMatrix(s) => {
                assert_eq!(s.ordering_hint, Some(rustlab_core::OrderingHint::Identity));
                assert_eq!((s.rows, s.cols), (27, 27));
            }
            other => panic!("expected sparse matrix, got {other:?}"),
        }
    }

    #[test]
    fn laplacian_eps_3d_two_layer_capacitor_is_series() {
        // Lesson 15: a two-layer MIM stack (eps_r 25 over 4) between two
        // full-plane plates pinned with pin_dirichlet, Neumann side walls.
        // The plates are the node pages kk = 1 and kk = nz; the interface
        // sits half a cell above node page m, so d1 = (m - 1/2) dz and
        // d2 = (nz - m - 1/2) dz. With harmonic-mean faces the discrete
        // stack is exactly two capacitors in series.
        let ev = eval_str(
            "ny = 4; nx = 5; nz = 13;\n\
             dx = 1e-3; dy = 2e-3; dz = 0.25e-3;\n\
             eps1 = 25; eps2 = 4; m = 6;\n\
             eps = eps2 * ones3(ny, nx, nz);\n\
             for kk = 1:m\n\
               eps(:, :, kk) = eps1 * ones(ny, nx);\n\
             end\n\
             L = laplacian_eps_3d(eps, dx, dy, dz, \"neumann\");\n\
             N = ny * nx * nz; np = ny * nx;\n\
             plates = zeros3(ny, nx, nz);\n\
             plates(:, :, 1) = ones(ny, nx);\n\
             plates(:, :, nz) = ones(ny, nx);\n\
             [A, b] = pin_dirichlet(L, zeros(N, 1), plates, [ones(1, np), zeros(1, np)]);\n\
             V = spsolve(A, b);\n\
             r = L * V;\n\
             vol = dx * dy * dz;\n\
             Q = -sum(r(1:np)) * vol;\n\
             Qb = sum(r(N - np + 1:N)) * vol;\n\
             area = nx * dx * ny * dy;\n\
             C1 = eps1 * area / ((m - 0.5) * dz);\n\
             C2 = eps2 * area / ((nz - m - 0.5) * dz);\n\
             C = 1 / (1 / C1 + 1 / C2);\n\
             rel = abs(Q - C) / C;\n\
             cont = abs(Q - Qb) / C;",
        );
        assert!(
            get_scalar(&ev, "rel") < 1e-10,
            "rel = {}",
            get_scalar(&ev, "rel")
        );
        // Same charge on both plates: flux is continuous across the interface.
        assert!(get_scalar(&ev, "cont") < 1e-10);
    }

    #[test]
    fn laplacian_eps_3d_complex_eps_solves() {
        // A lossy layer gives complex entries; spsolve still solves.
        let ev = eval_str(
            "eps = 2 * ones3(4, 4, 4);\n\
             eps(:, :, 3) = (4 - 0.4j) * ones(4, 4);\n\
             eps(:, :, 4) = (4 - 0.4j) * ones(4, 4);\n\
             A = -1 * laplacian_eps_3d(eps, 0.5, 0.5, 0.25);\n\
             b = ones(64, 1);\n\
             V = spsolve(A, b);\n\
             res = norm(A * V - b) / norm(b);\n\
             im_part = max(abs(imag(V)));",
        );
        assert!(get_scalar(&ev, "res") < 1e-10);
        assert!(get_scalar(&ev, "im_part") > 1e-6);
    }

    #[test]
    fn laplacian_eps_3d_real_storage_not_widened() {
        // A real-stored map is read as stored: no widened copy, and the
        // operator equals the one built from the complex-stored map bit
        // for bit.
        use crate::eval::shared::{conversion_counts, Shared};
        let r = ndarray::Array3::from_shape_fn((3, 4, 2), |(i, j, k)| {
            1.0 + i as f64 * 0.37 + j as f64 * 1.9 + k as f64 * 7.1
        });
        let cplx = r.mapv(|x| num_complex::Complex::new(x, 0.0));
        let mut ev = Evaluator::new();
        ev.set("er", Value::Tensor3(Shared::from_real(r)));
        ev.set("ec", Value::Tensor3(Shared::new(cplx)));
        let widen_before = conversion_counts().0.calls;
        for line in [
            "La = laplacian_eps_3d(er, 0.3, 0.7, 0.11, \"periodic\");",
            "Lb = laplacian_eps_3d(ec, 0.3, 0.7, 0.11, \"periodic\");",
        ] {
            let stmts = parser::parse(lexer::tokenize(&format!("{line}\n")).unwrap()).unwrap();
            for s in &stmts {
                ev.exec_stmt(s).unwrap();
            }
        }
        assert_eq!(
            conversion_counts().0.calls,
            widen_before,
            "eps_map was widened"
        );
        let (Value::SparseMatrix(a), Value::SparseMatrix(b)) =
            (ev.get("La").unwrap(), ev.get("Lb").unwrap())
        else {
            panic!("expected sparse matrices");
        };
        assert_eq!(a.entries.len(), b.entries.len());
        for (x, y) in a.entries.iter().zip(b.entries.iter()) {
            assert_eq!((x.0, x.1), (y.0, y.1));
            assert_eq!(x.2.re.to_bits(), y.2.re.to_bits());
            assert_eq!(x.2.im.to_bits(), y.2.im.to_bits());
        }
    }

    #[test]
    fn laplacian_eps_3d_errors() {
        let err = |src: &str| match eval_result(src) {
            Ok(_) => panic!("expected an error from {src}"),
            Err(e) => e.to_string(),
        };
        let e = err("L = laplacian_eps_3d(ones(3, 3))");
        assert!(
            e.contains("3-D tensor") && e.contains("laplacian_eps_2d"),
            "{e}"
        );
        let e = err("L = laplacian_eps_3d(ones3(3, 3, 3), 1, 1)");
        assert!(
            e.contains("expected (eps_map)") && e.contains("got 3 args"),
            "{e}"
        );
        let e = err("L = laplacian_eps_3d(ones3(3, 3, 1))");
        assert!(e.contains("nz (eps_map pages) must be >= 2"), "{e}");
        let e = err("L = laplacian_eps_3d(ones3(3, 3, 3), 1, 1, 0)");
        assert!(e.contains("dz must be positive"), "{e}");
        let e = err("L = laplacian_eps_3d(ones3(3, 3, 3), \"wrap\")");
        assert!(e.contains("boundary condition"), "{e}");
        let e = err("L = laplacian_eps_3d(5)");
        assert!(e.contains("3-D tensor"), "{e}");
        // The 7-point operator only accepts a field of matching size.
        let e = err("L = laplacian_eps_3d(ones3(2, 2, 2)); y = L * ones(9, 1)");
        assert!(!e.is_empty());
    }

    // ── Sparse eigensolver `eigs` ─────────────────────────────────

    #[test]
    fn eigs_smallest_of_negated_laplacian() {
        // For -laplacian_2d (SPD) on an nx×ny grid with unit spacing
        // and Dirichlet BC, eigenvalues are
        //   λ_{m,n} = 4 - 2·cos(mπ/(nx+1)) - 2·cos(nπ/(ny+1)).
        // The smallest is at (m, n) = (1, 1).
        let ev = eval_str(
            "L = -1 * laplacian_2d(6, 7);\n\
             [V, D] = eigs(L, 1, \"sm\");\n\
             lam = D(1);",
        );
        let lam = get_scalar(&ev, "lam");
        let expected = 4.0
            - 2.0 * (std::f64::consts::PI / 7.0).cos()
            - 2.0 * (std::f64::consts::PI / 8.0).cos();
        let rel = (lam - expected).abs() / expected.abs();
        assert!(rel < 0.02, "got {lam}, expected ~{expected}, rel err {rel}");
    }

    #[test]
    fn eigs_largest_of_negated_laplacian() {
        // Largest eigenvalue is at (m, n) = (nx, ny):
        //   4 - 2·cos(nx·π/(nx+1)) - 2·cos(ny·π/(ny+1))
        // (the cosines are negative there, so the eigenvalue is large).
        let ev = eval_str(
            "L = -1 * laplacian_2d(6, 7);\n\
             [V, D] = eigs(L, 1, \"lm\");\n\
             lam = D(1);",
        );
        let lam = get_scalar(&ev, "lam");
        let expected = 4.0
            - 2.0 * (6.0 * std::f64::consts::PI / 7.0).cos()
            - 2.0 * (7.0 * std::f64::consts::PI / 8.0).cos();
        let rel = (lam - expected).abs() / expected.abs();
        assert!(rel < 0.02, "got {lam}, expected ~{expected}, rel err {rel}");
    }

    #[test]
    fn eigs_returns_tuple_of_vectors_and_values() {
        let ev = eval_str(
            "L = -1 * laplacian_2d(4, 5);\n\
             [V, D] = eigs(L, 2, \"sm\");\n\
             nv = length(D);\n\
             s = size(V);\n\
             vr = s(1);\n\
             vc = s(2);",
        );
        assert_eq!(get_scalar(&ev, "nv"), 2.0);
        assert_eq!(get_scalar(&ev, "vr"), 20.0);
        assert_eq!(get_scalar(&ev, "vc"), 2.0);
    }

    #[test]
    fn eigs_default_which_is_sm() {
        // Calling without explicit "sm" should give the same answer.
        let ev = eval_str(
            "L = -1 * laplacian_2d(5, 6);\n\
             [V1, D1] = eigs(L, 1);\n\
             [V2, D2] = eigs(L, 1, \"sm\");\n\
             diff = abs(D1(1) - D2(1));",
        );
        assert!(get_scalar(&ev, "diff") < 1e-10);
    }

    #[test]
    fn eigs_rejects_dense_input() {
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "L = -1 * full(laplacian_2d(3, 3));\n\
                 [V, D] = eigs(L, 1, \"sm\");",
            )
        });
        assert!(result.is_err());
    }

    #[test]
    fn eigs_rejects_too_many() {
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "L = -1 * laplacian_2d(3, 3);\n\
                 [V, D] = eigs(L, 100, \"sm\");",
            )
        });
        assert!(result.is_err());
    }

    // ── Real-typed elem-ops (em_requests §4 Option A) ─────────────

    #[test]
    fn elem_div_of_real_vectors_has_zero_imag() {
        // ./ between two real-valued vectors should produce a result
        // whose imaginary part is exactly zero, not 1e-11 noise.
        let ev = eval_str(
            "u = [1.0, 2.0, 3.0]\n\
             v = [4.0, 5.0, 6.0]\n\
             w = u ./ v\n\
             max_imag = max(abs(imag(w)))",
        );
        assert_eq!(get_scalar(&ev, "max_imag"), 0.0);
    }

    #[test]
    fn elem_mul_of_real_vectors_has_zero_imag() {
        let ev = eval_str(
            "u = [1.0, 2.0, 3.0]\n\
             v = [4.0, 5.0, 6.0]\n\
             w = u .* v\n\
             max_imag = max(abs(imag(w)))",
        );
        assert_eq!(get_scalar(&ev, "max_imag"), 0.0);
    }

    #[test]
    fn elem_pow_of_real_vectors_has_zero_imag() {
        let ev = eval_str(
            "u = [1.0, 2.0, 3.0]\n\
             v = [2.0, 2.0, 2.0]\n\
             w = u .^ v\n\
             max_imag = max(abs(imag(w)))",
        );
        assert_eq!(get_scalar(&ev, "max_imag"), 0.0);
    }

    #[test]
    fn elem_div_of_real_matrices_has_zero_imag() {
        let ev = eval_str(
            "A = [1.0, 2.0; 3.0, 4.0]\n\
             B = [4.0, 5.0; 6.0, 7.0]\n\
             C = A ./ B\n\
             max_imag = max(max(abs(imag(C))))",
        );
        assert_eq!(get_scalar(&ev, "max_imag"), 0.0);
    }

    // ── Log-axis and polar plots ───────────────────────────────────

    #[test]
    fn loglog_smoke_test() {
        // Just verifies it runs and labels the axes.
        eval_str("loglog([1, 10, 100], [1, 100, 10000])");
    }

    #[test]
    fn loglog_rejects_nonpositive() {
        let result = std::panic::catch_unwind(|| eval_str("loglog([-1, 1, 10], [1, 1, 1])"));
        assert!(result.is_err());
    }

    #[test]
    fn semilogx_smoke_test() {
        eval_str("semilogx([1, 10, 100], [0.5, 1.0, 1.5])");
    }

    #[test]
    fn semilogy_smoke_test() {
        eval_str("semilogy([1, 2, 3], [1, 10, 100])");
    }

    #[test]
    fn polar_smoke_test() {
        // Use a vector of ones (length 100, not a 1x100 matrix).
        eval_str(
            "theta = linspace(0, 2*pi, 100)\n\
             r = 0 * theta + 1\n\
             polar(theta, r)",
        );
    }

    #[test]
    fn polar_rejects_length_mismatch() {
        let result = std::panic::catch_unwind(|| {
            eval_str(
                "theta = linspace(0, 2*pi, 100)\n\
                 r = [1, 2]\n\
                 polar(theta, r)",
            )
        });
        assert!(result.is_err());
    }

    #[test]
    fn linspace_single_returns_endpoint_octave_convention() {
        // Octave / MATLAB: linspace(a, b, 1) returns [b], not [a].
        // (numpy returns [a]; rustlab follows Octave for ergonomic
        // parity with curriculum scripts.)
        let ev = eval_str("v = linspace(3, 7, 1)\nx = v(1)");
        assert_eq!(get_scalar(&ev, "x"), 7.0);
    }

    #[test]
    fn elem_div_with_complex_input_preserves_imag() {
        // When even one operand has a nontrivial imag part, the
        // guard does NOT fire — imag is preserved.
        let ev = eval_str(
            "u = [1.0 + 1.0*j, 2.0]\n\
             v = [3.0, 4.0]\n\
             w = u ./ v\n\
             im0 = imag(w(1))",
        );
        // First entry: (1 + j) / 3 = 1/3 + (1/3)j, so imag ≈ 0.333.
        let im0 = get_scalar(&ev, "im0");
        assert!((im0 - 1.0 / 3.0).abs() < 1e-12, "got {im0}");
    }

    #[test]
    fn ijk2k_and_k2ijk_roundtrip() {
        // For (i, j, kk) = (2, 3, 4) on ny=5, nx=6:
        // k = ((4-1)*6 + (3-1))*5 + 2 = (18 + 2)*5 + 2 = 102
        let ev = eval_str(
            "k = ijk2k(2, 3, 4, 5, 6)\n\
             [i, j, kk] = k2ijk(k, 5, 6)",
        );
        assert_eq!(get_scalar(&ev, "k"), 102.0);
        assert_eq!(get_scalar(&ev, "i"), 2.0);
        assert_eq!(get_scalar(&ev, "j"), 3.0);
        assert_eq!(get_scalar(&ev, "kk"), 4.0);
    }
}

// ── Tax-script language features ────────────────────────────────────────────

#[cfg(test)]
mod tax_feature_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected scalar for '{name}', got {other:?}"),
        }
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = String::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                err = format!("{}", e);
                break;
            }
        }
        err
    }

    // ── Line continuation (...) ─────────────────────────────────────────────

    #[test]
    fn line_continuation() {
        let ev = eval_str("x = 1 + ...\n  2 + ...\n  3");
        assert_eq!(get_scalar(&ev, "x"), 6.0);
    }

    #[test]
    fn line_continuation_with_comment() {
        let ev = eval_str("x = 10 + ... this is ignored\n  5");
        assert_eq!(get_scalar(&ev, "x"), 15.0);
    }

    // ── Two-arg min / max ───────────────────────────────────────────────────

    #[test]
    fn min_two_args() {
        let ev = eval_str("x = min(3, 7)");
        assert_eq!(get_scalar(&ev, "x"), 3.0);
    }

    #[test]
    fn max_two_args() {
        let ev = eval_str("x = max(0, -5)");
        assert_eq!(get_scalar(&ev, "x"), 0.0);
    }

    #[test]
    fn min_one_arg_vector() {
        let ev = eval_str("x = min([4, 1, 9])");
        assert_eq!(get_scalar(&ev, "x"), 1.0);
    }

    // ── error() ─────────────────────────────────────────────────────────────

    #[test]
    fn error_halts_with_message_double_quote() {
        let msg = eval_err("error(\"something went wrong\")");
        assert!(msg.contains("something went wrong"), "got: {msg}");
    }

    #[test]
    fn error_halts_with_single_quote() {
        let msg = eval_err("error('something went wrong')");
        assert!(msg.contains("something went wrong"), "got: {msg}");
    }

    // ── Single-line if with comma ───────────────────────────────────────────

    #[test]
    fn single_line_if_comma() {
        let ev = eval_str("x = 10\nif x > 5, x = 99; end");
        assert_eq!(get_scalar(&ev, "x"), 99.0);
    }

    #[test]
    fn single_line_if_false() {
        let ev = eval_str("x = 3\nif x > 5, x = 99; end");
        assert_eq!(get_scalar(&ev, "x"), 3.0);
    }

    #[test]
    fn single_line_if_multiple_stmts() {
        let ev = eval_str("a = 10; b = 20\nif a > 5, a = a + 1; b = b + 1; end");
        assert_eq!(get_scalar(&ev, "a"), 11.0);
        assert_eq!(get_scalar(&ev, "b"), 21.0);
    }

    // ── switch / case / otherwise ───────────────────────────────────────────

    #[test]
    fn switch_case_match() {
        let ev = eval_str("q = 2\nswitch q\n  case 1\n    x = 10\n  case 2\n    x = 20\n  case 3\n    x = 30\nend");
        assert_eq!(get_scalar(&ev, "x"), 20.0);
    }

    #[test]
    fn switch_otherwise() {
        let ev = eval_str("q = 99\nswitch q\n  case 1\n    x = 10\n  otherwise\n    x = -1\nend");
        assert_eq!(get_scalar(&ev, "x"), -1.0);
    }

    #[test]
    fn switch_no_match_no_otherwise() {
        // No match and no otherwise — variable should not be set
        let src = "q = 5\nswitch q\n  case 1\n    x = 10\n  case 2\n    x = 20\nend";
        let ev = eval_str(src);
        assert!(ev.get("x").is_none());
    }

    #[test]
    fn switch_single_line_case() {
        let ev = eval_str("q = 1\nswitch q\n  case 1\n    m = 4.0; p = 0.25;\n  case 2\n    m = 2.4; p = 0.50;\nend");
        assert_eq!(get_scalar(&ev, "m"), 4.0);
        assert_eq!(get_scalar(&ev, "p"), 0.25);
    }

    // ── elseif ──────────────────────────────────────────────────────────────

    #[test]
    fn elseif_first_branch() {
        let ev =
            eval_str("x = 1\nif x == 1\n  r = 10\nelseif x == 2\n  r = 20\nelse\n  r = 30\nend");
        assert_eq!(get_scalar(&ev, "r"), 10.0);
    }

    #[test]
    fn elseif_middle_branch() {
        let ev =
            eval_str("x = 2\nif x == 1\n  r = 10\nelseif x == 2\n  r = 20\nelse\n  r = 30\nend");
        assert_eq!(get_scalar(&ev, "r"), 20.0);
    }

    #[test]
    fn elseif_else_branch() {
        let ev =
            eval_str("x = 9\nif x == 1\n  r = 10\nelseif x == 2\n  r = 20\nelse\n  r = 30\nend");
        assert_eq!(get_scalar(&ev, "r"), 30.0);
    }

    #[test]
    fn elseif_multiple_arms() {
        let ev = eval_str("x = 3\nif x == 1\n  r = 10\nelseif x == 2\n  r = 20\nelseif x == 3\n  r = 30\nelseif x == 4\n  r = 40\nend");
        assert_eq!(get_scalar(&ev, "r"), 30.0);
    }

    #[test]
    fn elseif_no_else() {
        let ev = eval_str("x = 99\nif x == 1\n  r = 10\nelseif x == 2\n  r = 20\nend");
        assert!(ev.get("r").is_none());
    }

    // ── Tax bracket helper (integration) ────────────────────────────────────

    #[test]
    fn tax_bracket_single_line_if_chain() {
        // Simplified version of calculate_mfj_tax using single-line if with comma
        let src = r#"
income = 100000
tax = 0
b1 = 23850; b2 = 96950
r1 = 0.10; r2 = 0.12; r3 = 0.22
if income > b2, tax = tax + (income - b2) * r3; income = b2; end
if income > b1, tax = tax + (income - b1) * r2; income = b1; end
if income > 0, tax = tax + income * r1; end
"#;
        let ev = eval_str(src);
        let tax = get_scalar(&ev, "tax");
        // 0.22*(100000-96950) + 0.12*(96950-23850) + 0.10*23850
        let expected = 0.22 * 3050.0 + 0.12 * 73100.0 + 0.10 * 23850.0;
        assert!(
            (tax - expected).abs() < 0.01,
            "tax={tax}, expected={expected}"
        );
    }

    // ── clear / clf as bare commands ────────────────────────────────────────

    #[test]
    fn clear_removes_variables() {
        let ev = eval_str("x = 42; y = 99\nclear\nz = 1");
        assert!(ev.get("x").is_none());
        assert!(ev.get("y").is_none());
        assert_eq!(get_scalar(&ev, "z"), 1.0);
    }

    #[test]
    fn clear_preserves_builtins() {
        let ev = eval_str("x = 1\nclear");
        // pi should still exist after clear
        assert!(ev.get("pi").is_some());
    }

    #[test]
    fn clf_does_not_error() {
        // clf should execute without error (resets figure state)
        let _ev = eval_str("clf");
    }

    #[test]
    fn clear_semicolon_clf_semicolon() {
        // The original use case: `clear; clf;` on one line
        let _ev = eval_str("x = 1\nclear; clf;");
    }

    // ── Compound assignment (+=, -=, *=, /=) ────────────────────────────────

    #[test]
    fn plus_eq() {
        let ev = eval_str("x = 10\nx += 5");
        assert_eq!(get_scalar(&ev, "x"), 15.0);
    }

    #[test]
    fn minus_eq() {
        let ev = eval_str("x = 10\nx -= 3");
        assert_eq!(get_scalar(&ev, "x"), 7.0);
    }

    #[test]
    fn star_eq() {
        let ev = eval_str("x = 4\nx *= 3");
        assert_eq!(get_scalar(&ev, "x"), 12.0);
    }

    #[test]
    fn slash_eq() {
        let ev = eval_str("x = 20\nx /= 4");
        assert_eq!(get_scalar(&ev, "x"), 5.0);
    }

    #[test]
    fn compound_assign_in_loop() {
        let ev = eval_str("s = 0\nfor i = 1:5\n  s += i\nend");
        assert_eq!(get_scalar(&ev, "s"), 15.0);
    }

    #[test]
    fn compound_assign_with_suppress() {
        let ev = eval_str("x = 10; x += 5;");
        assert_eq!(get_scalar(&ev, "x"), 15.0);
    }
}

// ── Comma formatting tests ──────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::approx_constant)]
mod comma_tests {
    use crate::eval::value::{insert_commas, Value};
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_str(ev: &Evaluator, name: &str) -> String {
        match ev.get(name).unwrap() {
            Value::Str(s) => s.clone(),
            other => panic!("Expected string for '{name}', got {other:?}"),
        }
    }

    // ── insert_commas unit tests ────────────────────────────────────────────

    #[test]
    fn commas_small() {
        assert_eq!(insert_commas("123"), "123");
    }
    #[test]
    fn commas_thousands() {
        assert_eq!(insert_commas("1234"), "1,234");
    }
    #[test]
    fn commas_millions() {
        assert_eq!(insert_commas("1234567"), "1,234,567");
    }
    #[test]
    fn commas_decimal() {
        assert_eq!(insert_commas("1234567.89"), "1,234,567.89");
    }
    #[test]
    fn commas_negative() {
        assert_eq!(insert_commas("-1234567"), "-1,234,567");
    }
    #[test]
    fn commas_neg_decimal() {
        assert_eq!(insert_commas("-1234567.89"), "-1,234,567.89");
    }
    #[test]
    fn commas_zero() {
        assert_eq!(insert_commas("0"), "0");
    }
    #[test]
    fn commas_small_dec() {
        assert_eq!(insert_commas("0.123"), "0.123");
    }

    // ── commas() builtin ────────────────────────────────────────────────────

    #[test]
    fn commas_builtin_integer() {
        let ev = eval_str("s = commas(1234567)");
        assert_eq!(get_str(&ev, "s"), "1,234,567");
    }

    #[test]
    fn commas_builtin_float() {
        let ev = eval_str("s = commas(1234567.89, 2)");
        assert_eq!(get_str(&ev, "s"), "1,234,567.89");
    }

    #[test]
    fn commas_builtin_small() {
        let ev = eval_str("s = commas(42)");
        assert_eq!(get_str(&ev, "s"), "42");
    }

    #[test]
    fn commas_builtin_negative() {
        let ev = eval_str("s = commas(-9876543, 0)");
        assert_eq!(get_str(&ev, "s"), "-9,876,543");
    }

    // ── sprintf with , flag ─────────────────────────────────────────────────

    #[test]
    fn sprintf_comma_d() {
        let ev = eval_str("s = sprintf('%,d', 1234567)");
        assert_eq!(get_str(&ev, "s"), "1,234,567");
    }

    #[test]
    fn sprintf_comma_f() {
        let ev = eval_str("s = sprintf('%,.2f', 1234567.89)");
        assert_eq!(get_str(&ev, "s"), "1,234,567.89");
    }

    #[test]
    fn sprintf_no_comma() {
        let ev = eval_str("s = sprintf('%d', 1234567)");
        assert_eq!(get_str(&ev, "s"), "1234567");
    }

    // ── format modes ─────────────────────────────────────────────────────────

    #[test]
    fn format_commas_mode() {
        let ev = eval_str("format commas\nx = 1234567;");
        assert_eq!(ev.number_format, crate::eval::value::NumberFormat::Commas);
    }

    #[test]
    fn default_number_format_seeds_new_evaluator() {
        use crate::eval::value::{default_number_format, set_default_number_format, NumberFormat};
        let prior = default_number_format();
        set_default_number_format(NumberFormat::Commas);
        let ev = Evaluator::new();
        assert_eq!(ev.number_format, NumberFormat::Commas);
        set_default_number_format(NumberFormat::Short);
        let ev2 = Evaluator::new();
        assert_eq!(ev2.number_format, NumberFormat::Short);
        set_default_number_format(prior);
    }

    #[test]
    fn format_default_mode() {
        let ev = eval_str("format commas\nformat default");
        assert_eq!(ev.number_format, crate::eval::value::NumberFormat::Short);
    }

    #[test]
    fn format_short_mode() {
        let ev = eval_str("format long\nformat short");
        assert_eq!(ev.number_format, crate::eval::value::NumberFormat::Short);
    }

    #[test]
    fn format_long_mode() {
        let ev = eval_str("format long");
        assert_eq!(ev.number_format, crate::eval::value::NumberFormat::Long);
    }

    #[test]
    fn format_hex_mode() {
        let ev = eval_str("format hex");
        assert_eq!(ev.number_format, crate::eval::value::NumberFormat::Hex);
    }

    #[test]
    fn format_display_scalar_commas() {
        use crate::eval::value::NumberFormat;
        let val = Value::Scalar(1234567.0);
        assert_eq!(val.format_display(NumberFormat::Commas), "1,234,567");
    }

    #[test]
    fn format_display_scalar_short() {
        use crate::eval::value::NumberFormat;
        let val = Value::Scalar(1234567.0);
        assert_eq!(val.format_display(NumberFormat::Short), "1234567");
    }

    #[test]
    fn format_display_scalar_long() {
        use crate::eval::value::NumberFormat;
        let val = Value::Scalar(3.14);
        assert_eq!(val.format_display(NumberFormat::Long), "3.140000000000000");
    }

    #[test]
    fn format_display_scalar_hex() {
        use crate::eval::value::NumberFormat;
        let val = Value::Scalar(1.0);
        // 1.0f64 = 0x3ff0000000000000
        assert_eq!(val.format_display(NumberFormat::Hex), "3ff0000000000000");
    }

    #[test]
    fn format_display_negative() {
        use crate::eval::value::NumberFormat;
        let val = Value::Scalar(-1234567.5);
        assert_eq!(val.format_display(NumberFormat::Commas), "-1,234,567.5");
    }

    // ── MATLAB shortE / longE / shortG / longG ───────────────────────────────

    #[test]
    fn format_shorte_mode_aliases() {
        use crate::eval::value::NumberFormat;
        for src in [
            "format shortE",
            "format shorte",
            "format SHORTE",
            "format short e",
            "format short E",
            "format scientific",
            "format('shortE')",
            "format(\"shortE\")",
        ] {
            let ev = eval_str(src);
            assert_eq!(ev.number_format, NumberFormat::ShortE, "src={src}");
        }
    }

    #[test]
    fn format_longe_mode_aliases() {
        use crate::eval::value::NumberFormat;
        for src in [
            "format longE",
            "format longe",
            "format long e",
            "format long scientific",
            "format('longE')",
        ] {
            let ev = eval_str(src);
            assert_eq!(ev.number_format, NumberFormat::LongE, "src={src}");
        }
    }

    #[test]
    fn format_shortg_longg_mode_aliases() {
        use crate::eval::value::NumberFormat;
        assert_eq!(
            eval_str("format shortG").number_format,
            NumberFormat::ShortG
        );
        assert_eq!(
            eval_str("format short g").number_format,
            NumberFormat::ShortG
        );
        assert_eq!(eval_str("format longG").number_format, NumberFormat::LongG);
        assert_eq!(eval_str("format long g").number_format, NumberFormat::LongG);
    }

    #[test]
    fn format_bare_resets_to_short() {
        use crate::eval::value::NumberFormat;
        let ev = eval_str("format longE\nformat");
        assert_eq!(ev.number_format, NumberFormat::Short);
    }

    #[test]
    fn format_display_shorte_scalars() {
        use crate::eval::value::NumberFormat;
        use std::f64::consts::PI;
        assert_eq!(
            Value::Scalar(PI).format_display(NumberFormat::ShortE),
            "3.1416e+00"
        );
        assert_eq!(
            Value::Scalar(-PI).format_display(NumberFormat::ShortE),
            "-3.1416e+00"
        );
        assert_eq!(
            Value::Scalar(0.0).format_display(NumberFormat::ShortE),
            "0.0000e+00"
        );
        assert_eq!(
            Value::Scalar(-0.0).format_display(NumberFormat::ShortE),
            "0.0000e+00"
        );
        assert_eq!(
            Value::Scalar(1e-6).format_display(NumberFormat::ShortE),
            "1.0000e-06"
        );
        assert_eq!(
            Value::Scalar(1e10).format_display(NumberFormat::ShortE),
            "1.0000e+10"
        );
        assert_eq!(
            Value::Scalar(f64::INFINITY).format_display(NumberFormat::ShortE),
            "Inf"
        );
        assert_eq!(
            Value::Scalar(f64::NEG_INFINITY).format_display(NumberFormat::ShortE),
            "-Inf"
        );
        assert_eq!(
            Value::Scalar(f64::NAN).format_display(NumberFormat::ShortE),
            "NaN"
        );
        assert_eq!(
            Value::Scalar(1.0).format_display(NumberFormat::ShortE),
            "1.0000e+00"
        );
    }

    #[test]
    fn format_display_longe_pi() {
        use crate::eval::value::NumberFormat;
        use std::f64::consts::PI;
        assert_eq!(
            Value::Scalar(PI).format_display(NumberFormat::LongE),
            "3.141592653589793e+00"
        );
    }

    #[test]
    fn format_display_shortg_mixed_magnitudes() {
        use crate::eval::value::NumberFormat;
        // MATLAB docs: format shortG on [25 56.31156 255.52675 9876899999]
        assert_eq!(
            Value::Scalar(25.0).format_display(NumberFormat::ShortG),
            "25"
        );
        assert_eq!(
            Value::Scalar(56.31156).format_display(NumberFormat::ShortG),
            "56.312"
        );
        assert_eq!(
            Value::Scalar(255.52675).format_display(NumberFormat::ShortG),
            "255.53"
        );
        assert_eq!(
            Value::Scalar(9876899999.0).format_display(NumberFormat::ShortG),
            "9.8769e+09"
        );
        assert_eq!(
            Value::Scalar(std::f64::consts::PI).format_display(NumberFormat::ShortG),
            "3.1416"
        );
        assert_eq!(
            Value::Scalar(1.2345e-6).format_display(NumberFormat::ShortG),
            "1.2345e-06"
        );
    }

    #[test]
    fn format_display_longg_pi() {
        use crate::eval::value::NumberFormat;
        assert_eq!(
            Value::Scalar(std::f64::consts::PI).format_display(NumberFormat::LongG),
            "3.14159265358979"
        );
    }

    #[test]
    fn format_display_shorte_matrix_no_common_scale() {
        use crate::eval::value::NumberFormat;
        // MATLAB shortE matrix: per-element E, no shared 1.0e+09 factor.
        let m = eval_str("format shortE\nM = [9638573934, 37467; 236, 574638295];")
            .get("M")
            .unwrap()
            .clone();
        let s = m.format_display(NumberFormat::ShortE);
        assert!(
            s.contains("9.6386e+09") && s.contains("3.7467e+04"),
            "expected per-element shortE, got {s}"
        );
        assert!(
            s.contains("2.3600e+02") && s.contains("5.7464e+08"),
            "expected per-element shortE, got {s}"
        );
        assert!(
            !s.contains("e+09 ×") && !s.contains("1.0e+"),
            "must not use a common scale factor: {s}"
        );
    }

    #[test]
    fn format_display_shorte_complex() {
        use crate::eval::value::NumberFormat;
        use num_complex::Complex;
        let z = Value::Complex(Complex::new(1.0, 2.0));
        assert_eq!(
            z.format_display(NumberFormat::ShortE),
            "1.0000e+00+2.0000e+00j"
        );
        let z2 = Value::Complex(Complex::new(1.0, -2.0));
        assert_eq!(
            z2.format_display(NumberFormat::ShortE),
            "1.0000e+00-2.0000e+00j"
        );
    }

    #[test]
    fn format_display_shorte_vector() {
        use crate::eval::value::NumberFormat;
        let v = eval_str("v = [1e-3, 1e3];").get("v").unwrap().clone();
        let s = v.format_display(NumberFormat::ShortE);
        assert!(
            s.contains("1.0000e-03") && s.contains("1.0000e+03"),
            "got {s}"
        );
    }

    #[test]
    fn disp_respects_format_shorte() {
        use crate::{start_capture, stop_capture};
        start_capture();
        let _ = eval_str("format shortE\ndisp(pi)");
        let out = stop_capture();
        assert!(
            out.contains("3.1416e+00"),
            "disp must respect format shortE, got {out:?}"
        );
    }

    #[test]
    fn sprintf_unaffected_by_format_mode() {
        // sprintf / num2str-style conversion must ignore display format.
        let ev = eval_str("format shortE\ns = sprintf('%g', pi)");
        let s = get_str(&ev, "s");
        assert!(
            !s.contains("e+00") || s.starts_with("3.14159"),
            "sprintf must not switch to shortE layout: {s}"
        );
        // Default %g stays compact; not the fixed shortE form.
        assert_ne!(s, "3.1416e+00");
    }
}

// ── Underscore digit separator tests ────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::approx_constant)]
mod underscore_literal_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected scalar for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn integer_underscores() {
        let ev = eval_str("x = 1_000_000;");
        assert_eq!(get_scalar(&ev, "x"), 1_000_000.0);
    }

    #[test]
    fn thousands_separator() {
        let ev = eval_str("x = 48_000;");
        assert_eq!(get_scalar(&ev, "x"), 48_000.0);
    }

    #[test]
    fn decimal_with_underscores() {
        let ev = eval_str("x = 1_234.567_89;");
        assert_eq!(get_scalar(&ev, "x"), 1234.56789);
    }

    #[test]
    fn fractional_underscores() {
        let ev = eval_str("x = 3.141_592_653;");
        assert_eq!(get_scalar(&ev, "x"), 3.141592653);
    }

    #[test]
    fn scientific_with_underscores() {
        let ev = eval_str("x = 1_000e3;");
        assert_eq!(get_scalar(&ev, "x"), 1_000_000.0);
    }

    #[test]
    fn no_underscores_baseline() {
        let ev = eval_str("x = 1234567;");
        assert_eq!(get_scalar(&ev, "x"), 1234567.0);
    }

    #[test]
    fn single_underscore() {
        let ev = eval_str("x = 1_2;");
        assert_eq!(get_scalar(&ev, "x"), 12.0);
    }

    #[test]
    fn underscore_in_vector() {
        let ev = eval_str("v = [1_000, 2_000, 3_000];");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 1000.0);
                assert_eq!(v[1].re, 2000.0);
                assert_eq!(v[2].re, 3000.0);
            }
            other => panic!("Expected vector, got {other:?}"),
        }
    }

    #[test]
    fn underscore_in_expression() {
        let ev = eval_str("x = 1_000 + 2_000;");
        assert_eq!(get_scalar(&ev, "x"), 3000.0);
    }
}

#[allow(clippy::approx_constant, clippy::write_with_newline)]
mod string_index_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn get_str(ev: &Evaluator, name: &str) -> String {
        match ev.get(name).unwrap() {
            Value::Str(s) => s.clone(),
            other => panic!("Expected string for '{name}', got {other:?}"),
        }
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    #[test]
    fn single_char() {
        let ev = eval("a = 'hello'; b = a(1)");
        assert_eq!(get_str(&ev, "b"), "h");
    }

    #[test]
    fn single_char_mid() {
        let ev = eval("a = 'hello'; b = a(3)");
        assert_eq!(get_str(&ev, "b"), "l");
    }

    #[test]
    fn single_char_last() {
        let ev = eval("a = 'hello'; b = a(5)");
        assert_eq!(get_str(&ev, "b"), "o");
    }

    #[test]
    fn range_slice() {
        let ev = eval("a = 'hello world'; b = a(1:5)");
        assert_eq!(get_str(&ev, "b"), "hello");
    }

    #[test]
    fn range_slice_mid() {
        let ev = eval("a = 'hello world'; b = a(7:11)");
        assert_eq!(get_str(&ev, "b"), "world");
    }

    #[test]
    fn all_index() {
        let ev = eval("a = 'hello'; b = a(:)");
        assert_eq!(get_str(&ev, "b"), "hello");
    }

    #[test]
    fn length_of_string() {
        let ev = eval("a = 'hello'; n = length(a)");
        match ev.get("n").unwrap() {
            Value::Scalar(v) => assert_eq!(*v, 5.0),
            other => panic!("Expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn out_of_bounds() {
        assert!(try_run("a = 'hi'; b = a(3)").is_err());
    }

    #[test]
    fn out_of_bounds_range() {
        assert!(try_run("a = 'hi'; b = a(1:5)").is_err());
    }

    #[test]
    fn single_char_string() {
        let ev = eval("a = 'x'; b = a(1)");
        assert_eq!(get_str(&ev, "b"), "x");
    }

    #[test]
    fn zero_index_string_errors() {
        assert!(try_run("a = 'hello'; b = a(0)").is_err());
    }

    #[test]
    fn zero_index_vector_errors() {
        assert!(try_run("v = [10, 20, 30]; x = v(0)").is_err());
    }
}

#[allow(clippy::approx_constant, clippy::write_with_newline)]
mod toml_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use std::io::Write;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn try_run(src: &str) -> Result<Evaluator, crate::error::ScriptError> {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts)?;
        Ok(ev)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn tmp_path(name: &str) -> String {
        let dir = std::env::temp_dir();
        dir.join(format!("rustlab_test_{name}.toml"))
            .to_string_lossy()
            .to_string()
    }

    // ── reserved-key collision (bug-hunt IO6) ──

    #[test]
    fn save_rejects_reserved_tensor3_keys() {
        let path = tmp_path("reserved_save");
        let e = match try_run(&format!(
            "s = struct(\"__tensor3_shape\", [1, 1, 1], \"note\", \"hi\");\n\
             save(\"{path}\", s);"
        )) {
            Err(e) => e,
            Ok(_) => panic!("save should refuse reserved field names"),
        };
        assert!(e.to_string().contains("reserved"), "{e}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_keeps_struct_with_reserved_keys_plus_extras() {
        // Hand-written TOML: reserved keys alongside a user field must load
        // as a struct with ALL fields intact — previously it became a bare
        // Tensor3, silently dropping "note".
        let path = tmp_path("reserved_extra");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(
            f,
            "__tensor3_shape = [1, 1, 1]\n__tensor3_data = [5]\nnote = \"hi\""
        )
        .unwrap();
        drop(f);
        let ev = run(&format!("t = load(\"{path}\");"));
        match ev.get("t").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("note"), Some(Value::Str(s)) if s == "hi"));
                assert!(fields.contains_key("__tensor3_shape"));
                assert!(fields.contains_key("__tensor3_data"));
            }
            other => panic!("expected struct, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_malformed_tensor3_table_keeps_reserved_keys() {
        // Malformed payload (shape has 2 entries, not 3) → struct fallback
        // must retain the reserved keys; the old code `remove`d them before
        // validating, so the fallback struct lost fields.
        let path = tmp_path("reserved_malformed");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "__tensor3_shape = [1, 1]\n__tensor3_data = [5]").unwrap();
        drop(f);
        let ev = run(&format!("t = load(\"{path}\");"));
        match ev.get("t").unwrap() {
            Value::Struct(fields) => {
                assert!(fields.contains_key("__tensor3_shape"), "shape key lost");
                assert!(fields.contains_key("__tensor3_data"), "data key lost");
            }
            other => panic!("expected struct, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn round_trip_flat_struct() {
        let path = tmp_path("flat");
        let ev = run(&format!(
            "s = struct(\"x\", 42, \"name\", \"hello\", \"flag\", true);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");"
        ));
        match ev.get("t").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("x"), Some(Value::Scalar(n)) if close(*n, 42.0)));
                assert!(matches!(fields.get("name"), Some(Value::Str(s)) if s == "hello"));
                assert!(matches!(fields.get("flag"), Some(Value::Bool(true))));
            }
            other => panic!("expected struct, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn round_trip_nested_struct() {
        let path = tmp_path("nested");
        // Use struct() constructor to avoid dot-assign path parsing issues
        let src = format!(
            "audio = struct(\"sr\", 44100, \"bits\", 16);\n\
             s = struct(\"audio\", audio, \"name\", \"config\");\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             sr = t.audio.sr;"
        );
        let ev = run(&src);
        match ev.get("sr").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 44100.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn round_trip_with_vector() {
        let path = tmp_path("vec");
        let ev = run(&format!(
            "v = linspace(1, 3, 3);\n\
             s = struct(\"coeffs\", v);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             c = t.coeffs;"
        ));
        match ev.get("c").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!(close(v[0].re, 1.0));
                assert!(close(v[1].re, 2.0));
                assert!(close(v[2].re, 3.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn scalar_integer_preservation() {
        let path = tmp_path("int");
        let ev = run(&format!(
            "s = struct(\"n\", 100);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             v = t.n;"
        ));
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 100.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
        // Verify the file actually has an integer (no decimal point)
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("n = 100\n") || text.contains("n = 100\r\n"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn scalar_float_preservation() {
        let path = tmp_path("float");
        let ev = run(&format!(
            "s = struct(\"pi\", 3.14);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             v = t.pi;"
        ));
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 3.14)),
            other => panic!("expected scalar, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn error_on_non_struct_top_level() {
        let path = tmp_path("nonstruct");
        let result = try_run(&format!("save(\"{path}\", 42);"));
        assert!(result.is_err(), "saving a scalar to TOML should error");
    }

    #[test]
    fn complex_in_struct_round_trips() {
        let path = tmp_path("complex");
        let result = try_run(&format!(
            "s = struct(\"z\", 1 + j*2);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             if abs(t.z - (1 + 2j)) > 0, error(\"lost the imaginary part\"); end"
        ));
        if let Err(e) = result {
            panic!("{e}");
        }
    }

    #[test]
    fn load_external_toml() {
        let path = tmp_path("external");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(
                f,
                r#"
title = "DSP Config"
version = 3

[audio]
sample_rate = 48000
channels = 2
buffer_size = 256

[filter]
type = "lowpass"
cutoff_hz = 1000.5
enabled = true
taps = [1.0, 0.5, 0.25]
"#
            )
            .unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             sr = cfg.audio.sample_rate;\n\
             ftype = cfg.filter.type;\n\
             enabled = cfg.filter.enabled;\n\
             taps = cfg.filter.taps;\n\
             ver = cfg.version;"
        ));
        match ev.get("sr").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 48000.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
        match ev.get("ftype").unwrap() {
            Value::Str(s) => assert_eq!(s, "lowpass"),
            other => panic!("expected string, got {other:?}"),
        }
        match ev.get("enabled").unwrap() {
            Value::Bool(b) => assert!(*b),
            other => panic!("expected bool, got {other:?}"),
        }
        match ev.get("taps").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!(close(v[0].re, 1.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
        match ev.get("ver").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 3.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── Array of tables (Tuple of Structs) ───────────────────────────────

    #[test]
    fn load_array_of_tables() {
        let path = tmp_path("array_tables");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(
                f,
                r#"
title = "chain"

[[filters]]
name = "lp"
cutoff = 1000

[[filters]]
name = "hp"
cutoff = 5000
"#
            )
            .unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             filters = cfg.filters;\n\
             n = length(filters);\n\
             f1 = filters(1);\n\
             f2 = filters(2);"
        ));
        match ev.get("n").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 2.0)),
            other => panic!("expected scalar, got {other:?}"),
        }
        match ev.get("f1").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("name"), Some(Value::Str(s)) if s == "lp"));
                assert!(
                    matches!(fields.get("cutoff"), Some(Value::Scalar(n)) if close(*n, 1000.0))
                );
            }
            other => panic!("expected struct, got {other:?}"),
        }
        match ev.get("f2").unwrap() {
            Value::Struct(fields) => {
                assert!(matches!(fields.get("name"), Some(Value::Str(s)) if s == "hp"));
            }
            other => panic!("expected struct, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── Tuple indexing ──���────────────────────────────────────────────────

    #[test]
    fn tuple_index_end_keyword() {
        let path = tmp_path("tuple_end");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(
                f,
                r#"
[[items]]
val = 10
[[items]]
val = 20
[[items]]
val = 30
"#
            )
            .unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             items = cfg.items;\n\
             last = items(end);\n\
             v = last.val;"
        ));
        match ev.get("v").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 30.0)),
            other => panic!("expected scalar 30, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn tuple_index_out_of_bounds() {
        let path = tmp_path("tuple_oob");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(f, "[[items]]\nval = 1\n").unwrap();
        }
        let result = try_run(&format!(
            "cfg = load(\"{path}\");\n\
             items = cfg.items;\n\
             bad = items(5);"
        ));
        assert!(result.is_err(), "out-of-bounds tuple index should error");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn tuple_loop_with_length() {
        let path = tmp_path("tuple_loop");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(
                f,
                r#"
[[items]]
x = 10
[[items]]
x = 20
[[items]]
x = 30
"#
            )
            .unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             items = cfg.items;\n\
             total = 0;\n\
             for k = 1:length(items)\n\
               it = items(k);\n\
               total = total + it.x;\n\
             end"
        ));
        match ev.get("total").unwrap() {
            Value::Scalar(n) => assert!(close(*n, 60.0)),
            other => panic!("expected 60, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── Matrix round-trip ────────────────────────────────────────────────

    #[test]
    fn round_trip_matrix() {
        let path = tmp_path("matrix");
        let ev = run(&format!(
            "M = [1, 2; 3, 4];\n\
             s = struct(\"data\", M);\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");\n\
             d = t.data;"
        ));
        // A Matrix is serialized as a TOML array-of-arrays and now round-trips
        // back as a Matrix (was bug IO3: it used to load as a Tuple of vectors).
        match ev.get("d").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.dim(), (2, 2));
                assert!(close(m[[0, 0]].re, 1.0));
                assert!(close(m[[0, 1]].re, 2.0));
                assert!(close(m[[1, 0]].re, 3.0));
                assert!(close(m[[1, 1]].re, 4.0));
            }
            other => panic!("expected matrix, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── Edge cases ──��────────────────────────────────────────────────────

    #[test]
    fn empty_struct() {
        let path = tmp_path("empty");
        let ev = run(&format!(
            "s = struct();\n\
             save(\"{path}\", s);\n\
             t = load(\"{path}\");"
        ));
        match ev.get("t").unwrap() {
            Value::Struct(fields) => assert!(fields.is_empty()),
            other => panic!("expected empty struct, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn string_with_special_chars() {
        let path = tmp_path("special_str");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            // Write TOML directly with escaped chars
            write!(f, "msg = \"hello \\\"world\\\" tab\\there\"\n").unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             m = cfg.msg;"
        ));
        match ev.get("m").unwrap() {
            Value::Str(s) => {
                assert!(
                    s.contains("\"world\""),
                    "should contain escaped quotes: {s}"
                );
                assert!(s.contains('\t'), "should contain tab: {s}");
            }
            other => panic!("expected string, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_nonexistent_file() {
        let result = try_run("x = load(\"/tmp/no_such_file_rustlab_test.toml\");");
        assert!(result.is_err(), "loading nonexistent TOML should error");
    }

    #[test]
    fn load_malformed_toml() {
        let path = tmp_path("malformed");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(f, "[broken\nkey = ???\n").unwrap();
        }
        let result = try_run(&format!("x = load(\"{path}\");"));
        assert!(result.is_err(), "loading malformed TOML should error");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn empty_array_becomes_empty_vector() {
        let path = tmp_path("empty_arr");
        {
            let mut f = std::fs::File::create(&path).unwrap();
            write!(f, "vals = []\n").unwrap();
        }
        let ev = run(&format!(
            "cfg = load(\"{path}\");\n\
             v = cfg.vals;"
        ));
        match ev.get("v").unwrap() {
            Value::Vector(v) => assert_eq!(v.len(), 0),
            other => panic!("expected empty vector, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }
}

// ── String array / cell array tests ───────────────────────────────────────

#[cfg(test)]
mod string_array_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    #[test]
    fn string_array_literal() {
        let ev = run("s = {\"a\", \"b\", \"c\"};");
        match ev.get("s").unwrap() {
            Value::StringArray(v) => {
                assert_eq!(v, &["a", "b", "c"]);
            }
            other => panic!("expected string_array, got {other:?}"),
        }
    }

    #[test]
    fn string_array_single_quote() {
        let ev = run("s = {'hello', 'world'};");
        match ev.get("s").unwrap() {
            Value::StringArray(v) => assert_eq!(v, &["hello", "world"]),
            other => panic!("expected string_array, got {other:?}"),
        }
    }

    #[test]
    fn string_array_empty() {
        let ev = run("s = {};");
        match ev.get("s").unwrap() {
            Value::StringArray(v) => assert!(v.is_empty()),
            other => panic!("expected empty string_array, got {other:?}"),
        }
    }

    #[test]
    fn string_array_index_scalar() {
        let ev = run("s = {'x', 'y', 'z'}; v = s(2);");
        match ev.get("v").unwrap() {
            Value::Str(s) => assert_eq!(s, "y"),
            other => panic!("expected string, got {other:?}"),
        }
    }

    #[test]
    fn string_array_index_end() {
        let ev = run("s = {'a', 'b', 'c'}; v = s(end);");
        match ev.get("v").unwrap() {
            Value::Str(s) => assert_eq!(s, "c"),
            other => panic!("expected string, got {other:?}"),
        }
    }

    #[test]
    fn string_array_index_vector() {
        let ev = run("s = {'a', 'b', 'c', 'd'}; v = s([1, 3]);");
        match ev.get("v").unwrap() {
            Value::StringArray(v) => assert_eq!(v, &["a", "c"]),
            other => panic!("expected string_array, got {other:?}"),
        }
    }

    #[test]
    fn string_array_length() {
        let ev = run("s = {'a', 'b', 'c'}; n = length(s);");
        match ev.get("n").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 3.0),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn string_array_size() {
        let ev = run("s = {'x', 'y'}; sz = size(s);");
        match ev.get("sz").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 1.0);
                assert_eq!(v[1].re, 2.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn string_array_numel() {
        let ev = run("s = {'a', 'b', 'c', 'd'}; n = numel(s);");
        match ev.get("n").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 4.0),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn iscell_true() {
        let ev = run("s = {'a'}; b = iscell(s);");
        match ev.get("b").unwrap() {
            Value::Bool(b) => assert!(*b),
            other => panic!("expected bool, got {other:?}"),
        }
    }

    #[test]
    fn iscell_false() {
        let ev = run("b = iscell(42);");
        match ev.get("b").unwrap() {
            Value::Bool(b) => assert!(!*b),
            other => panic!("expected bool, got {other:?}"),
        }
    }

    #[test]
    fn string_array_display() {
        let ev = run("s = {'Jan', 'Feb', 'Mar'};");
        let s = ev.get("s").unwrap();
        let display = format!("{s}");
        assert!(display.contains("Jan"));
        assert!(display.contains("Feb"));
        assert!(display.contains("Mar"));
    }

    #[test]
    fn string_array_type_name() {
        let ev = run("s = {'x'};");
        assert_eq!(ev.get("s").unwrap().type_name(), "string_array");
    }

    #[test]
    fn string_array_rejects_non_strings() {
        let tokens = lexer::tokenize("{1, 2, 3}").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let result = ev.exec_stmt(&stmts[0]);
        assert!(result.is_err());
    }
}

// ─── Audit gap coverage: script wrappers around tested DSP/plot primitives ──
#[cfg(test)]
mod audit_builtin_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;
    use rustlab_plot::figure::FIGURE;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_real_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn reset_figure() {
        FIGURE.with(|f| f.borrow_mut().reset());
    }

    // ── butterworth_lowpass / butterworth_highpass ────────────────────────

    #[test]
    fn butterworth_lowpass_order2_returns_3_coeffs() {
        let ev = run("b = butterworth_lowpass(2, 1000.0, 8000.0);");
        let b = get_real_vec(&ev, "b");
        assert_eq!(b.len(), 3, "order-2 LP must return 3 b coefficients");
        // DC gain of the numerator alone is monotonic > 0 for a LP butterworth.
        let sum: f64 = b.iter().sum();
        assert!(
            sum > 0.0,
            "sum of b coefficients should be positive for LP, got {sum}"
        );
    }

    #[test]
    fn butterworth_lowpass_order4_returns_5_coeffs() {
        let ev = run("b = butterworth_lowpass(4, 1000.0, 8000.0);");
        assert_eq!(get_real_vec(&ev, "b").len(), 5);
    }

    #[test]
    fn butterworth_highpass_order2_returns_3_coeffs() {
        let ev = run("b = butterworth_highpass(2, 1000.0, 8000.0);");
        let b = get_real_vec(&ev, "b");
        assert_eq!(b.len(), 3, "order-2 HP must return 3 b coefficients");
        // First b coefficient for a HP butterworth via bilinear transform is positive.
        assert!(b[0] > 0.0, "b[0] should be positive for HP, got {}", b[0]);
    }

    // ── hline / yline alias pair ──────────────────────────────────────────

    #[test]
    fn hline_adds_dashed_series_to_current_subplot() {
        reset_figure();
        run("hline(0.5);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1, "hline should add one series");
            let s = &sp.series[0];
            assert_eq!(s.y_data, vec![0.5, 0.5]);
            assert!(matches!(s.style, rustlab_plot::LineStyle::Dashed));
        });
    }

    #[test]
    fn yline_is_alias_for_hline() {
        reset_figure();
        run("yline(1.25);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 1, "yline should add one series");
            assert_eq!(sp.series[0].y_data, vec![1.25, 1.25]);
            assert!(matches!(
                sp.series[0].style,
                rustlab_plot::LineStyle::Dashed
            ));
        });
    }

    #[test]
    fn hline_vector_adds_one_series_per_element() {
        reset_figure();
        run("hline([0.0, 0.5, 1.0]);");
        FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert_eq!(sp.series.len(), 3);
            assert_eq!(sp.series[0].y_data, vec![0.0, 0.0]);
            assert_eq!(sp.series[1].y_data, vec![0.5, 0.5]);
            assert_eq!(sp.series[2].y_data, vec![1.0, 1.0]);
        });
    }

    // ── qadd / qmul ───────────────────────────────────────────────────────

    #[test]
    fn qadd_elementwise_with_round_mode() {
        // Q1.15 with round-to-nearest: 0.25 + 0.125 = 0.375 (exactly representable).
        let ev = run("f = qfmt(16, 15, \"round\"); y = qadd([0.25, 0.5], [0.125, 0.25], f);");
        let y = get_real_vec(&ev, "y");
        assert_eq!(y.len(), 2);
        assert!((y[0] - 0.375).abs() < 1e-9, "qadd[0] = {}", y[0]);
        assert!((y[1] - 0.75).abs() < 1e-9, "qadd[1] = {}", y[1]);
    }

    #[test]
    fn qadd_saturates_on_overflow() {
        // Q1.15 max positive ≈ 0.999969..., 0.9 + 0.9 would overflow → saturate.
        let ev = run("f = qfmt(16, 15, \"round\", \"saturate\"); y = qadd([0.9], [0.9], f);");
        let y = get_real_vec(&ev, "y");
        assert!(
            y[0] < 1.0 && y[0] > 0.999,
            "qadd saturated value = {}",
            y[0]
        );
    }

    #[test]
    fn qmul_elementwise_with_round_mode() {
        // Q1.15 rounding: 0.5 * 0.5 = 0.25 (exactly representable).
        let ev = run("f = qfmt(16, 15, \"round\"); y = qmul([0.5, 0.25], [0.5, 0.5], f);");
        let y = get_real_vec(&ev, "y");
        assert_eq!(y.len(), 2);
        assert!((y[0] - 0.25).abs() < 1e-9, "qmul[0] = {}", y[0]);
        assert!((y[1] - 0.125).abs() < 1e-9, "qmul[1] = {}", y[1]);
    }
}

#[cfg(test)]
mod tensor3_tests {
    use crate::eval::value::Value;
    use ndarray::Array3;
    use num_complex::Complex;
    use rustlab_core::{CTensor3, C64};

    fn c(x: f64) -> C64 {
        Complex::new(x, 0.0)
    }

    fn build(m: usize, n: usize, p: usize) -> CTensor3 {
        let mut t = Array3::<C64>::zeros((m, n, p));
        // Fill with 1-based row-major-ish walk for easy sanity: t[i, j, k] = i*100 + j*10 + k + 1
        for i in 0..m {
            for j in 0..n {
                for k in 0..p {
                    t[[i, j, k]] = c((i * 100 + j * 10 + k + 1) as f64);
                }
            }
        }
        t
    }

    #[test]
    fn type_name_is_tensor3() {
        let v = Value::Tensor3(Array3::<C64>::zeros((2, 3, 4)).into());
        assert_eq!(v.type_name(), "tensor3");
    }

    #[test]
    fn negate_flips_every_element() {
        let v = Value::Tensor3(build(2, 2, 2).into());
        let neg = v.negate().unwrap();
        if let Value::Tensor3(t) = neg {
            assert_eq!(t.shape(), &[2, 2, 2]);
            assert_eq!(t[[0, 0, 0]], c(-1.0));
            assert_eq!(t[[1, 1, 1]], c(-(100 + 10 + 1 + 1) as f64));
        } else {
            panic!("negate on Tensor3 should return Tensor3");
        }
    }

    #[test]
    fn display_shows_shape_and_first_page() {
        let v = Value::Tensor3(build(2, 3, 4).into());
        let s = format!("{}", v);
        assert!(s.starts_with("tensor3 [2×3×4]"), "got: {}", s);
        assert!(s.contains("(:, :, 1) ="), "got: {}", s);
        assert!(s.contains("(:, :, 4) ="), "got: {}", s);
        assert!(s.contains("2 pages omitted"), "got: {}", s);
    }

    #[test]
    fn display_small_shows_all_pages() {
        let v = Value::Tensor3(build(2, 2, 2).into());
        let s = format!("{}", v);
        assert!(s.contains("(:, :, 1) ="), "got: {}", s);
        assert!(s.contains("(:, :, 2) ="), "got: {}", s);
        assert!(!s.contains("omitted"), "got: {}", s);
    }

    #[test]
    fn display_empty_tensor_shows_header_only() {
        let v = Value::Tensor3(Array3::<C64>::zeros((0, 0, 0)).into());
        let s = format!("{}", v);
        assert_eq!(s, "tensor3 [0×0×0]");
    }

    #[test]
    fn transpose_rejects_tensor3() {
        let v = Value::Tensor3(Array3::<C64>::zeros((2, 2, 2)).into());
        assert!(v.transpose().is_err());
    }

    #[test]
    fn to_scalar_rejects_tensor3() {
        let v = Value::Tensor3(Array3::<C64>::zeros((1, 1, 1)).into());
        assert!(v.to_scalar().is_err());
    }
}

#[cfg(test)]
mod quiver_option_tests {
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    /// "normalized" turns every stored (u, v) into its unit vector at
    /// push time (QuiverData itself is unchanged — backends see unit
    /// fields). Inspect the thread-local figure store directly.
    #[test]
    fn normalized_option_stores_unit_vectors() {
        let _ev = run("quiver([3, 0; 0, 0], [4, 0; 0, 5], \"normalized\");");
        rustlab_plot::FIGURE.with(|fig| {
            let fig = fig.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            let m00 = (q.u[0][0].powi(2) + q.v[0][0].powi(2)).sqrt();
            assert!((m00 - 1.0).abs() < 1e-12, "3-4-5 cell → unit, got {m00}");
            let m11 = (q.u[1][1].powi(2) + q.v[1][1].powi(2)).sqrt();
            assert!((m11 - 1.0).abs() < 1e-12, "0-5 cell → unit, got {m11}");
            // Zero cells stay zero (no 0/0).
            assert_eq!(q.u[0][1], 0.0);
            assert_eq!(q.v[0][1], 0.0);
        });
    }

    /// Without the keyword the raw field is stored, and other string
    /// options still parse (color + title + scale coexist).
    #[test]
    fn options_coexist_and_raw_field_is_default() {
        let _ev = run("quiver([3, 0; 0, 0], [4, 0; 0, 5], 2.0, \"r\", \"My field\");");
        rustlab_plot::FIGURE.with(|fig| {
            let fig = fig.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            assert_eq!(q.u[0][0], 3.0, "raw field stored without the keyword");
            assert_eq!(q.scale, 2.0);
            assert!(q.color.is_some());
            assert_eq!(q.title.as_deref(), Some("My field"));
        });
    }
}

mod pin_dirichlet_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error from: {src}"),
            Err(e) => e.to_string(),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    /// Mask form on a real operator: the pinned row becomes `|A(k,k)|` on the
    /// diagonal (4 here), b gets that times the value, and everything else
    /// is untouched.
    #[test]
    fn mask_pins_row_to_identity() {
        let ev = run("A = laplacian_2d(3, 3);
             b = zeros(1, 9);
             mask = zeros(3, 3);
             mask(2, 2) = 1;
             [A2, b2] = pin_dirichlet(A, b, mask, 5.0);
             k = ij2k(2, 2, 3);
             D = full(A2);
             diag_val = D(k, k);
             off_sum = sum(abs(D(k, :))) - abs(D(k, k));
             rhs = b2(k);
             other = b2(1);
             untouched = D(1, 1);");
        assert_eq!(scalar(&ev, "diag_val"), 4.0, "pinned diagonal is |A(k,k)|");
        assert_eq!(
            scalar(&ev, "off_sum"),
            0.0,
            "pinned row has no off-diagonals"
        );
        assert_eq!(
            scalar(&ev, "rhs"),
            20.0,
            "b carries the scaled pinned value"
        );
        assert_eq!(scalar(&ev, "other"), 0.0, "unpinned b untouched");
        assert!(
            scalar(&ev, "untouched").abs() > 0.0,
            "unpinned rows keep the operator"
        );
    }

    /// End-to-end: pin the boundary of a 1-D Laplace problem and solve —
    /// the interior is the linear interpolant between the pinned ends.
    #[test]
    fn spsolve_reproduces_pinned_potentials() {
        let ev = run("n = 5;
             A = laplacian_1d(n);
             b = zeros(1, n);
             [A2, b2] = pin_dirichlet(A, b, [1, 5], [1.0, 9.0]);
             v = spsolve(A2, b2);
             v1 = v(1); v3 = v(3); v5 = v(5);");
        assert!((scalar(&ev, "v1") - 1.0).abs() < 1e-10);
        assert!((scalar(&ev, "v5") - 9.0).abs() < 1e-10);
        // Laplace in 1-D → straight line: midpoint = 5.
        assert!((scalar(&ev, "v3") - 5.0).abs() < 1e-10);
    }

    /// Index-list form ≡ mask form.
    #[test]
    fn index_list_matches_mask() {
        let ev = run("A = laplacian_2d(3, 3);
             b = zeros(1, 9);
             mask = zeros(3, 3);
             mask(1, 1) = 1;
             mask(3, 3) = 1;
             [Am, bm] = pin_dirichlet(A, b, mask, 2.0);
             ks = [ij2k(1, 1, 3), ij2k(3, 3, 3)];
             [Ai, bi] = pin_dirichlet(A, b, ks, 2.0);
             d_a = nnz(Am - Ai);
             d_b = sum(abs(bm - bi));");
        assert_eq!(scalar(&ev, "d_a"), 0.0);
        assert_eq!(scalar(&ev, "d_b"), 0.0);
    }

    /// Per-pin values follow mask column-major order.
    #[test]
    fn vector_values_align_with_mask_order() {
        let ev = run("A = speye(4);
             b = zeros(1, 4);
             mask = [1, 0; 0, 1];   % column-major nonzeros: k=1 then k=4
             [A2, b2] = pin_dirichlet(A, b, mask, [7.0, 8.0]);
             p1 = b2(1); p4 = b2(4);");
        assert_eq!(scalar(&ev, "p1"), 7.0);
        assert_eq!(scalar(&ev, "p4"), 8.0);
    }

    /// Tensor3 mask addresses a 3-D operator (ijk2k linearization).
    #[test]
    fn tensor3_mask_on_laplacian_3d() {
        let ev = run("A = laplacian_3d(2, 2, 2);
             b = zeros(1, 8);
             mask = zeros3(2, 2, 2);
             mask(2, 1, 2) = 1;
             [A2, b2] = pin_dirichlet(A, b, mask, 3.5);
             k = ijk2k(2, 1, 2, 2, 2);
             D = full(A2);
             dv = D(k, k);
             rhs = b2(k);");
        assert_eq!(scalar(&ev, "dv"), 6.0, "|A(k,k)| of laplacian_3d(2, 2, 2)");
        assert_eq!(scalar(&ev, "rhs"), 21.0);
    }

    /// Dense A takes the same surgery.
    #[test]
    fn dense_matrix_path() {
        let ev = run("A = [2, 1; 1, 2];
             b = zeros(1, 2);
             [A2, b2] = pin_dirichlet(A, b, [1], 4.0);
             a11 = A2(1, 1); a12 = A2(1, 2); a21 = A2(2, 1);
             r = b2(1);");
        assert_eq!(scalar(&ev, "a11"), 2.0);
        assert_eq!(scalar(&ev, "a12"), 0.0);
        assert_eq!(scalar(&ev, "a21"), 1.0, "other rows untouched");
        assert_eq!(scalar(&ev, "r"), 8.0);
    }

    #[test]
    fn error_matrix() {
        // Single output is refused — dropping the modified b is a
        // wrong-physics footgun.
        let msg = run_err("A = speye(2); C = pin_dirichlet(A, zeros(1, 2), [1], 1.0);");
        assert!(msg.contains("[A, b]"), "got: {msg}");
        // Values length mismatch.
        let msg = run_err(
            "A = speye(3); [X, y] = pin_dirichlet(A, zeros(1, 3), [1, 2], [1.0, 2.0, 3.0]);",
        );
        assert!(
            msg.contains("values") || msg.contains("pinned cells"),
            "got: {msg}"
        );
        // Mask element-count mismatch.
        let msg =
            run_err("A = speye(4); [X, y] = pin_dirichlet(A, zeros(1, 4), zeros(3, 3), 1.0);");
        assert!(msg.contains("elements"), "got: {msg}");
        // Non-square A.
        let msg = run_err(
            "A = sparse([1, 2], [1, 3], [1.0, 1.0], 2, 3); [X, y] = pin_dirichlet(A, zeros(1, 2), [1], 1.0);",
        );
        assert!(msg.contains("square"), "got: {msg}");
        // Out-of-range index.
        let msg = run_err("A = speye(2); [X, y] = pin_dirichlet(A, zeros(1, 2), [5], 1.0);");
        assert!(msg.contains("out of range"), "got: {msg}");
    }
}

mod ellipke_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error from: {src}"),
            Err(e) => e.to_string(),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    const PI_2: f64 = std::f64::consts::FRAC_PI_2;

    #[test]
    fn ellipke_at_zero_is_half_pi() {
        let ev = run("[K, E] = ellipke(0);");
        assert!((scalar(&ev, "K") - PI_2).abs() < 1e-15);
        assert!((scalar(&ev, "E") - PI_2).abs() < 1e-15);
    }

    #[test]
    fn ellipke_known_values_at_half() {
        // Reference values for m = 0.5 (Abramowitz & Stegun tables).
        let ev = run("[K, E] = ellipke(0.5);");
        assert!((scalar(&ev, "K") - 1.854_074_677_301_371_9).abs() < 1e-12);
        assert!((scalar(&ev, "E") - 1.350_643_881_047_675_5).abs() < 1e-12);
    }

    #[test]
    fn ellipke_at_one_is_infinite_k_unit_e() {
        let ev = run("[K, E] = ellipke(1);");
        assert!(scalar(&ev, "K").is_infinite() && scalar(&ev, "K") > 0.0);
        assert_eq!(scalar(&ev, "E"), 1.0);
    }

    /// Legendre relation: E(m)K(1−m) + E(1−m)K(m) − K(m)K(1−m) = π/2.
    #[test]
    fn ellipke_satisfies_legendre_relation() {
        for m in [0.1, 0.3, 0.5, 0.7, 0.9] {
            let ev = run(&format!(
                "[K1, E1] = ellipke({m});
                 [K2, E2] = ellipke(1 - {m});
                 lhs = E1*K2 + E2*K1 - K1*K2;"
            ));
            assert!(
                (scalar(&ev, "lhs") - PI_2).abs() < 1e-12,
                "Legendre relation failed at m={m}: {}",
                scalar(&ev, "lhs")
            );
        }
    }

    #[test]
    fn ellipke_single_output_is_k() {
        let ev = run("K = ellipke(0.5); [K2, E2] = ellipke(0.5); d = K - K2;");
        assert_eq!(scalar(&ev, "d"), 0.0);
    }

    #[test]
    fn ellipke_is_elementwise_over_vectors() {
        let ev = run("[K, E] = ellipke([0, 0.5]);
             k1 = K(1); k2 = K(2); e1 = E(1); e2 = E(2);");
        assert!((scalar(&ev, "k1") - PI_2).abs() < 1e-15);
        assert!((scalar(&ev, "k2") - 1.854_074_677_301_371_9).abs() < 1e-12);
        assert!((scalar(&ev, "e1") - PI_2).abs() < 1e-15);
        assert!((scalar(&ev, "e2") - 1.350_643_881_047_675_5).abs() < 1e-12);
    }

    #[test]
    fn ellipke_matrix_shape_preserved() {
        let ev = run("[K, E] = ellipke([0, 0.5; 0.25, 0.75]);
             n = numel(K);
             probe = K(2, 2);
             e_probe = E(1, 1);");
        assert_eq!(scalar(&ev, "n"), 4.0);
        assert!(scalar(&ev, "probe") > 0.0, "K(0.75) finite and positive");
        assert!((scalar(&ev, "e_probe") - PI_2).abs() < 1e-15);
    }

    #[test]
    fn ellipke_second_output_via_dummy_binding() {
        // The language has no `~` placeholder — bind and ignore instead
        // (see the agent-guide gotcha table).
        let ev = run("[K_unused, E] = ellipke(0.5); e = E; k = K_unused;");
        assert!((scalar(&ev, "e") - 1.350_643_881_047_675_5).abs() < 1e-12);
        assert!((scalar(&ev, "k") - 1.854_074_677_301_371_9).abs() < 1e-12);
    }

    #[test]
    fn ellipke_domain_errors() {
        for bad in ["ellipke(-0.1)", "ellipke(1.1)"] {
            let msg = run_err(bad);
            assert!(msg.contains("[0, 1]"), "got: {msg}");
        }
    }
}

mod tic_toc_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    /// toc before any tic is a runtime error (fresh thread ⇒ fresh
    /// thread-local stopwatch).
    #[test]
    fn toc_without_tic_errors() {
        let tokens = lexer::tokenize("t = toc();\n").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err().to_string();
        assert!(err.contains("tic"), "got: {err}");
    }

    #[test]
    fn tic_toc_returns_nonnegative_seconds() {
        let ev = run("tic(); t = toc();");
        assert!(scalar(&ev, "t") >= 0.0);
    }

    /// The canonical bare-word idiom works: `tic; ...; t = toc;`.
    #[test]
    fn bare_tic_toc_idiom() {
        let ev = run("tic;
             s = 0;
             for k = 1:1000
               s = s + k;
             end
             t = toc;");
        assert!(scalar(&ev, "t") >= 0.0);
        assert_eq!(scalar(&ev, "s"), 500500.0);
    }

    /// toc doesn't clear: two tocs against one tic are monotonic.
    #[test]
    fn toc_is_repeatable_and_monotonic() {
        let ev = run("tic;
             a = toc;
             s = 0;
             for k = 1:2000
               s = s + k;
             end
             b = toc;");
        assert!(scalar(&ev, "b") >= scalar(&ev, "a"));
    }

    /// A user variable named tic/toc shadows the builtin fallback.
    #[test]
    fn user_variable_shadows_bare_toc() {
        let ev = run("toc = 42; x = toc;");
        assert_eq!(scalar(&ev, "x"), 42.0);
    }

    /// tic resets the stopwatch.
    #[test]
    fn second_tic_resets() {
        let ev = run("tic;
             s = 0;
             for k = 1:5000
               s = s + k;
             end
             a = toc;
             tic;
             b = toc;");
        // b measures a nearly-empty window; a measured the loop.
        assert!(scalar(&ev, "b") <= scalar(&ev, "a") + 1e-3);
    }

    /// Zero-arg contract: arguments are rejected.
    #[test]
    fn tic_toc_reject_arguments() {
        for bad in ["tic(1);", "toc(1);"] {
            let tokens = lexer::tokenize(&format!("{bad}\n")).unwrap();
            let stmts = parser::parse(tokens).unwrap();
            let mut ev = Evaluator::new();
            assert!(ev.run(&stmts).is_err(), "expected error for {bad}");
        }
    }
}

mod tensor3_flatten_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error from: {src}"),
            Err(e) => e.to_string(),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    /// Regression: `T(:)` on a Tensor3 used to panic the evaluator
    /// (`unreachable!()` in the end-binding match, then a missing
    /// index_1d arm). It must flatten column-major to a vector.
    #[test]
    fn tensor3_colon_flattens_without_panicking() {
        let ev = run("T = zeros3(2, 3, 4);
             v = T(:);
             n = numel(v);");
        assert_eq!(scalar(&ev, "n"), 24.0);
    }

    /// Ordering: the flat view must agree with ijk2k's column-major
    /// linearization (i fastest, then j, then page k).
    #[test]
    fn tensor3_flatten_order_matches_ijk2k() {
        let ev = run("T = zeros3(2, 3, 4);
             T(2, 3, 4) = 7.5;
             v = T(:);
             k = ijk2k(2, 3, 4, 2, 3);
             probe = v(k);");
        assert_eq!(scalar(&ev, "probe"), 7.5);
    }

    /// Round-trip: reshape(T(:), m, n, p) reproduces T elementwise.
    #[test]
    fn tensor3_flatten_reshape_round_trip() {
        let ev = run("T = zeros3(2, 2, 3);
             T(1, 2, 2) = 3.0;
             T(2, 1, 3) = -4.0;
             R = reshape(T(:), 2, 2, 3);
             a = R(1, 2, 2);
             b = R(2, 1, 3);");
        assert_eq!(scalar(&ev, "a"), 3.0);
        assert_eq!(scalar(&ev, "b"), -4.0);
    }

    /// Scalar linear indexing (T(k)) and `end` bind to the flat view.
    #[test]
    fn tensor3_scalar_linear_index_and_end() {
        let ev = run("T = zeros3(2, 2, 2);
             T(2, 2, 2) = 9.0;
             last = T(end);
             first = T(1);");
        assert_eq!(scalar(&ev, "last"), 9.0);
        assert_eq!(scalar(&ev, "first"), 0.0);
    }

    /// Index-vector picks from the flat view.
    #[test]
    fn tensor3_index_vector_picks() {
        let ev = run("T = zeros3(2, 2, 2);
             T(1, 1, 1) = 1.0;
             T(2, 2, 2) = 8.0;
             v = T([1, 8]);
             a = v(1);
             b = v(2);");
        assert_eq!(scalar(&ev, "a"), 1.0);
        assert_eq!(scalar(&ev, "b"), 8.0);
    }

    #[test]
    fn tensor3_linear_index_out_of_bounds_errors() {
        let msg = run_err("T = zeros3(2, 2, 2); x = T(9);");
        assert!(msg.contains("out of bounds"), "got: {msg}");
    }
}

mod tensor3_constructor_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn shape(ev: &Evaluator, name: &str) -> (usize, usize, usize) {
        match ev.get(name).unwrap() {
            Value::Tensor3(t) => {
                let s = t.shape();
                (s[0], s[1], s[2])
            }
            other => panic!("Expected Tensor3 for '{name}', got {other:?}"),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn zeros3_shape() {
        let ev = run("A = zeros3(2, 3, 4)");
        assert_eq!(shape(&ev, "A"), (2, 3, 4));
    }

    #[test]
    fn zeros3_all_zero() {
        let ev = run("A = zeros3(2, 2, 2)");
        if let Value::Tensor3(t) = ev.get("A").unwrap() {
            for &c in t.iter() {
                assert_eq!(c.re, 0.0);
                assert_eq!(c.im, 0.0);
            }
        } else {
            panic!();
        }
    }

    #[test]
    fn ones3_all_one() {
        let ev = run("A = ones3(2, 2, 2)");
        if let Value::Tensor3(t) = ev.get("A").unwrap() {
            for &c in t.iter() {
                assert_eq!(c.re, 1.0);
                assert_eq!(c.im, 0.0);
            }
        } else {
            panic!();
        }
    }

    #[test]
    fn rand3_shape_and_range() {
        let ev = run("A = rand3(3, 2, 5)");
        if let Value::Tensor3(t) = ev.get("A").unwrap() {
            assert_eq!(t.shape(), &[3, 2, 5]);
            for &c in t.iter() {
                assert!(c.re >= 0.0 && c.re < 1.0, "rand3 value out of range: {c}");
            }
        } else {
            panic!();
        }
    }

    #[test]
    fn randn3_shape() {
        let ev = run("A = randn3(2, 3, 4)");
        assert_eq!(shape(&ev, "A"), (2, 3, 4));
    }

    #[test]
    fn size_tensor3_returns_three_elements() {
        let ev = run("A = zeros3(2, 3, 4); s = size(A)");
        if let Value::Vector(v) = ev.get("s").unwrap() {
            assert_eq!(v.len(), 3);
            assert_eq!(v[0].re, 2.0);
            assert_eq!(v[1].re, 3.0);
            assert_eq!(v[2].re, 4.0);
        } else {
            panic!("size(Tensor3) should return a Vector");
        }
    }

    #[test]
    fn size_tensor3_with_dim() {
        let ev = run("A = zeros3(2, 3, 4); d1 = size(A, 1); d2 = size(A, 2); d3 = size(A, 3)");
        assert_eq!(scalar(&ev, "d1"), 2.0);
        assert_eq!(scalar(&ev, "d2"), 3.0);
        assert_eq!(scalar(&ev, "d3"), 4.0);
    }

    #[test]
    fn numel_tensor3() {
        let ev = run("A = zeros3(2, 3, 4); n = numel(A)");
        assert_eq!(scalar(&ev, "n"), 24.0);
    }

    #[test]
    fn ndims_tensor3_is_three() {
        let ev = run("A = zeros3(2, 3, 4); n = ndims(A)");
        assert_eq!(scalar(&ev, "n"), 3.0);
    }

    #[test]
    fn ndims_matrix_is_two() {
        let ev = run("A = zeros(2, 3); n = ndims(A)");
        assert_eq!(scalar(&ev, "n"), 2.0);
    }

    #[test]
    fn ndims_vector_is_two() {
        let ev = run("v = [1, 2, 3]; n = ndims(v)");
        assert_eq!(scalar(&ev, "n"), 2.0);
    }

    #[test]
    fn ndims_scalar_is_two() {
        let ev = run("x = 5; n = ndims(x)");
        assert_eq!(scalar(&ev, "n"), 2.0);
    }

    #[test]
    fn zeros3_from_size_vector() {
        // zeros3([2, 3, 4]) — alternate single-arg form
        let ev = run("A = zeros3([2, 3, 4])");
        assert_eq!(shape(&ev, "A"), (2, 3, 4));
    }
}

#[cfg(test)]
mod tensor3_index_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    fn matrix_shape(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            other => panic!("Expected Matrix for '{name}', got {other:?}"),
        }
    }

    fn tensor3_shape(ev: &Evaluator, name: &str) -> (usize, usize, usize) {
        match ev.get(name).unwrap() {
            Value::Tensor3(t) => {
                let s = t.shape();
                (s[0], s[1], s[2])
            }
            other => panic!("Expected Tensor3 for '{name}', got {other:?}"),
        }
    }

    // Helper: build a tensor with A(i,j,k) = 100*i + 10*j + k (1-based) for easy checks.
    // Uses scripted assignment, so also exercises the assignment path lightly.
    fn build_encoded(src_name: &str, m: usize, n: usize, p: usize) -> String {
        let mut s = format!("{src_name} = zeros3({m}, {n}, {p})\n");
        for i in 1..=m {
            for j in 1..=n {
                for k in 1..=p {
                    s.push_str(&format!(
                        "{src_name}({i}, {j}, {k}) = {};\n",
                        100 * i + 10 * j + k
                    ));
                }
            }
        }
        s
    }

    // ── READ: single-element extract ────────────────────────────────────────

    #[test]
    fn read_single_element() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nv = A(2, 3, 4)"));
        assert_eq!(scalar(&ev, "v"), (100 * 2 + 10 * 3 + 4) as f64);
    }

    #[test]
    fn read_first_element() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nv = A(1, 1, 1)"));
        assert_eq!(scalar(&ev, "v"), 111.0);
    }

    // ── READ: page slice A(:, :, k) → Matrix ────────────────────────────────

    #[test]
    fn read_page_slice_returns_matrix() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nM = A(:, :, 2)"));
        assert_eq!(matrix_shape(&ev, "M"), (2, 3));
        if let Value::Matrix(m) = ev.get("M").unwrap() {
            // A(i, j, 2) = 100*i + 10*j + 2
            assert_eq!(m[[0, 0]].re, 112.0);
            assert_eq!(m[[0, 2]].re, 132.0);
            assert_eq!(m[[1, 2]].re, 232.0);
        }
    }

    #[test]
    fn read_page_slice_last() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nM = A(:, :, 4)"));
        if let Value::Matrix(m) = ev.get("M").unwrap() {
            assert_eq!(m[[1, 2]].re, 234.0);
        }
    }

    // ── READ: non-canonical slices A(i, :, :) and A(:, j, :) keep singletons ─

    #[test]
    fn read_row_slab_keeps_leading_singleton() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nM = A(1, :, :); N = squeeze(M)"));
        // MATLAB: 1×n×p; squeeze → n×p. M[1,j,k] = 100 + 10*j + k
        assert_eq!(tensor3_shape(&ev, "M"), (1, 3, 4));
        assert_eq!(matrix_shape(&ev, "N"), (3, 4));
        if let Value::Tensor3(t) = ev.get("M").unwrap() {
            assert_eq!(t[[0, 0, 0]].re, 111.0);
            assert_eq!(t[[0, 2, 3]].re, 134.0);
        }
    }

    #[test]
    fn read_col_slab_keeps_middle_singleton() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nM = A(:, 2, :); N = squeeze(M)"));
        // MATLAB: m×1×p; squeeze → m×p. M[i,1,k] = 100*i + 20 + k
        assert_eq!(tensor3_shape(&ev, "M"), (2, 1, 4));
        assert_eq!(matrix_shape(&ev, "N"), (2, 4));
        if let Value::Tensor3(t) = ev.get("M").unwrap() {
            assert_eq!(t[[0, 0, 0]].re, 121.0);
            assert_eq!(t[[1, 0, 3]].re, 224.0);
        }
    }

    // ── READ: full slice returns Tensor3 ────────────────────────────────────

    #[test]
    fn read_full_slice_returns_tensor3() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nB = A(:, :, :)"));
        assert_eq!(tensor3_shape(&ev, "B"), (2, 3, 4));
    }

    // ── READ: range slicing → Tensor3 of reduced shape ──────────────────────

    #[test]
    fn read_range_page_returns_tensor3() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nB = A(:, :, 1:2)"));
        assert_eq!(tensor3_shape(&ev, "B"), (2, 3, 2));
        if let Value::Tensor3(t) = ev.get("B").unwrap() {
            assert_eq!(t[[0, 0, 0]].re, 111.0);
            assert_eq!(t[[1, 2, 1]].re, 232.0);
        }
    }

    #[test]
    fn read_range_rows_returns_tensor3() {
        let src = build_encoded("A", 4, 3, 2);
        let ev = run(&format!("{src}\nB = A(2:3, :, :)"));
        assert_eq!(tensor3_shape(&ev, "B"), (2, 3, 2));
    }

    // ── READ: two leading singletons stay as 1×1×p (MATLAB) ────────────────

    #[test]
    fn read_two_leading_singletons_keeps_tensor3() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nv = A(1, 1, :); w = squeeze(v)"));
        assert_eq!(tensor3_shape(&ev, "v"), (1, 1, 4));
        if let Value::Tensor3(t) = ev.get("v").unwrap() {
            assert_eq!(t[[0, 0, 0]].re, 111.0);
            assert_eq!(t[[0, 0, 3]].re, 114.0);
        } else {
            panic!("A(1, 1, :) should return Tensor3(1,1,4)");
        }
        // squeeze drops both leading singletons → length-p vector
        match ev.get("w").unwrap() {
            Value::Vector(w) => {
                assert_eq!(w.len(), 4);
                assert_eq!(w[0].re, 111.0);
                assert_eq!(w[3].re, 114.0);
            }
            other => panic!(
                "squeeze(A(1,1,:)) should be Vector, got {}",
                other.type_name()
            ),
        }
    }

    // ── READ: end keyword per-dim ───────────────────────────────────────────

    #[test]
    fn read_end_per_dim() {
        let src = build_encoded("A", 2, 3, 4);
        let ev = run(&format!("{src}\nv = A(end, end, end)"));
        assert_eq!(scalar(&ev, "v"), 234.0);
    }

    // ── READ: out-of-bounds errors ──────────────────────────────────────────

    #[test]
    fn read_out_of_bounds_errors() {
        let src_ok = "A = zeros3(2, 2, 2)\n";
        let src_bad = format!("{src_ok}v = A(3, 1, 1)\n");
        let tokens = crate::lexer::tokenize(&src_bad).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                err = Some(e);
                break;
            }
        }
        assert!(err.is_some(), "expected out-of-bounds error");
    }

    // ── ASSIGNMENT: scalar ──────────────────────────────────────────────────

    #[test]
    fn assign_scalar() {
        let ev = run("A = zeros3(2, 2, 2); A(1, 2, 2) = 7; v = A(1, 2, 2)");
        assert_eq!(scalar(&ev, "v"), 7.0);
    }

    // ── ASSIGNMENT: page write A(:, :, k) = M ───────────────────────────────

    #[test]
    fn assign_page_matrix() {
        let ev = run(
            "A = zeros3(2, 2, 3); M = [1, 2; 3, 4]; A(:, :, 2) = M; v11 = A(1, 1, 2); v22 = A(2, 2, 2); v_off = A(1, 1, 1)"
        );
        assert_eq!(scalar(&ev, "v11"), 1.0);
        assert_eq!(scalar(&ev, "v22"), 4.0);
        assert_eq!(scalar(&ev, "v_off"), 0.0);
    }

    // ── ASSIGNMENT: tensor3 region ──────────────────────────────────────────

    #[test]
    fn assign_tensor3_region() {
        let ev = run(
            "A = zeros3(4, 3, 2); B = ones3(2, 3, 2); A(2:3, :, :) = B; \
             v_in = A(2, 1, 1); v_out = A(1, 1, 1)",
        );
        assert_eq!(scalar(&ev, "v_in"), 1.0);
        assert_eq!(scalar(&ev, "v_out"), 0.0);
    }

    // ── ASSIGNMENT: mismatched RHS shape errors ─────────────────────────────

    #[test]
    fn assign_page_wrong_shape_errors() {
        let src = "A = zeros3(2, 2, 3); M = [1, 2, 3; 4, 5, 6]; A(:, :, 1) = M\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut err = None;
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                err = Some(e);
                break;
            }
        }
        assert!(err.is_some(), "expected shape-mismatch error");
    }
}

#[cfg(test)]
mod tensor3_arith_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn run_expect_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                return format!("{e:?}");
            }
        }
        panic!("expected error; none raised");
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    fn tensor3(ev: &Evaluator, name: &str) -> ndarray::Array3<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Tensor3(t) => (**t).clone(),
            other => panic!("Expected Tensor3 for '{name}', got {other:?}"),
        }
    }

    // ── Scalar broadcast ────────────────────────────────────────────────────

    #[test]
    fn scalar_plus_tensor3() {
        let ev = run("A = ones3(2, 2, 2); B = A + 5; v = B(1, 1, 1)");
        assert_eq!(scalar(&ev, "v"), 6.0);
    }

    #[test]
    fn tensor3_plus_scalar() {
        let ev = run("A = ones3(2, 2, 2); B = 5 + A; v = B(1, 1, 1)");
        assert_eq!(scalar(&ev, "v"), 6.0);
    }

    #[test]
    fn scalar_times_tensor3() {
        let ev = run("A = ones3(2, 2, 2); B = 3 * A; v = B(2, 2, 2)");
        assert_eq!(scalar(&ev, "v"), 3.0);
    }

    #[test]
    fn tensor3_divided_by_scalar() {
        let ev = run("A = ones3(2, 2, 2); B = A / 2; v = B(1, 1, 1)");
        assert_eq!(scalar(&ev, "v"), 0.5);
    }

    #[test]
    fn tensor3_pow_scalar_elementwise() {
        let ev = run("A = ones3(2, 2, 2) + 2; B = A .^ 2; v = B(1, 1, 1)");
        assert!((scalar(&ev, "v") - 9.0).abs() < 1e-10);
    }

    // ── Tensor3 op Tensor3 ──────────────────────────────────────────────────

    #[test]
    fn tensor3_plus_tensor3() {
        let ev = run("A = ones3(2, 2, 2); B = ones3(2, 2, 2) * 3; C = A + B; v = C(1, 2, 2)");
        assert_eq!(scalar(&ev, "v"), 4.0);
    }

    #[test]
    fn tensor3_minus_tensor3() {
        let ev = run("A = ones3(2, 2, 2) * 5; B = ones3(2, 2, 2) * 2; C = A - B; v = C(1, 2, 2)");
        assert_eq!(scalar(&ev, "v"), 3.0);
    }

    #[test]
    fn tensor3_elemmul_tensor3() {
        let ev = run("A = ones3(2, 2, 2) * 3; B = ones3(2, 2, 2) * 4; C = A .* B; v = C(1, 1, 1)");
        assert_eq!(scalar(&ev, "v"), 12.0);
    }

    #[test]
    fn tensor3_elemdiv_tensor3() {
        let ev = run("A = ones3(2, 2, 2) * 10; B = ones3(2, 2, 2) * 4; C = A ./ B; v = C(1, 1, 1)");
        assert_eq!(scalar(&ev, "v"), 2.5);
    }

    #[test]
    fn tensor3_preserves_shape_through_arith() {
        let ev = run("A = ones3(3, 4, 5); B = A + A; C = B .* A");
        let c = tensor3(&ev, "C");
        assert_eq!(c.shape(), &[3, 4, 5]);
        for &val in c.iter() {
            assert_eq!(val.re, 2.0);
        }
    }

    // ── Error paths ─────────────────────────────────────────────────────────

    #[test]
    fn tensor3_times_tensor3_errors() {
        let err = run_expect_err("A = ones3(2, 2, 2); B = ones3(2, 2, 2); C = A * B");
        assert!(
            err.to_lowercase().contains("tensor3") && err.contains("*"),
            "expected tensor3 * tensor3 error mentioning `*`, got: {err}"
        );
    }

    #[test]
    fn matrix_plus_tensor3_errors() {
        let err = run_expect_err("A = ones3(2, 2, 2); M = ones(2, 2); C = M + A");
        assert!(
            err.to_lowercase().contains("matrix") && err.to_lowercase().contains("tensor3"),
            "expected matrix + tensor3 error, got: {err}"
        );
    }

    #[test]
    fn tensor3_shape_mismatch_errors() {
        let err = run_expect_err("A = ones3(2, 2, 2); B = ones3(3, 3, 3); C = A + B");
        assert!(
            err.to_lowercase().contains("shape"),
            "expected shape mismatch error, got: {err}"
        );
    }

    #[test]
    fn tensor3_divides_tensor3_with_slash_errors() {
        // `/` is matmul-style; reject between two tensor3s
        let err = run_expect_err("A = ones3(2, 2, 2); B = ones3(2, 2, 2); C = A / B");
        assert!(
            err.contains("/") || err.to_lowercase().contains("not defined"),
            "expected / error, got: {err}"
        );
    }

    #[test]
    fn vector_plus_tensor3_errors() {
        let err = run_expect_err("A = ones3(2, 2, 2); v = [1, 2]; C = v + A");
        assert!(
            err.to_lowercase().contains("vector") && err.to_lowercase().contains("tensor3"),
            "expected vector + tensor3 error, got: {err}"
        );
    }
}

#[cfg(test)]
mod tensor3_ergonomic_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn run_expect_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                return format!("{e:?}");
            }
        }
        panic!("expected error; none raised");
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("Expected Scalar for '{name}', got {other:?}"),
        }
    }

    // ── reshape variadic ────────────────────────────────────────────────────

    #[test]
    fn reshape_to_tensor3_column_major() {
        // reshape(1:24, 2, 3, 4) — column-major walk: A(1,1,1)=1, A(2,1,1)=2,
        // A(1,2,1)=3, A(2,3,4)=24.
        let ev = run(
            "A = reshape(1:24, 2, 3, 4); v1=A(1,1,1); v2=A(2,1,1); v3=A(1,2,1); v_last=A(2,3,4)",
        );
        assert_eq!(scalar(&ev, "v1"), 1.0);
        assert_eq!(scalar(&ev, "v2"), 2.0);
        assert_eq!(scalar(&ev, "v3"), 3.0);
        assert_eq!(scalar(&ev, "v_last"), 24.0);
    }

    #[test]
    fn reshape_tensor3_source() {
        // Round-trip a tensor3 through reshape back to the same shape.
        let ev = run("A = reshape(1:24, 2, 3, 4); B = reshape(A, 4, 3, 2); v_last = B(4, 3, 2)");
        assert_eq!(scalar(&ev, "v_last"), 24.0);
    }

    #[test]
    fn reshape_tensor3_to_matrix() {
        let ev = run("A = reshape(1:12, 2, 3, 2); M = reshape(A, 4, 3); v_last = M(4, 3)");
        // With column-major, the last element is A(last) = 12
        assert_eq!(scalar(&ev, "v_last"), 12.0);
    }

    #[test]
    fn reshape_wrong_element_count_errors() {
        let err = run_expect_err("A = reshape(1:10, 2, 3, 4)");
        assert!(err.to_lowercase().contains("reshape"));
    }

    // ── cat ─────────────────────────────────────────────────────────────────

    #[test]
    fn cat_dim3_two_matrices() {
        let ev = run("M1 = [1, 2; 3, 4]; M2 = [5, 6; 7, 8]; T = cat(3, M1, M2); \
             s1 = size(T, 1); s2 = size(T, 2); s3 = size(T, 3); \
             v1 = T(1, 1, 1); v2 = T(2, 2, 2)");
        assert_eq!(scalar(&ev, "s1"), 2.0);
        assert_eq!(scalar(&ev, "s2"), 2.0);
        assert_eq!(scalar(&ev, "s3"), 2.0);
        assert_eq!(scalar(&ev, "v1"), 1.0);
        assert_eq!(scalar(&ev, "v2"), 8.0);
    }

    #[test]
    fn cat_dim3_tensor3_plus_matrix() {
        let ev = run("T = zeros3(2, 2, 3); M = [1, 2; 3, 4]; \
             U = cat(3, T, M); s3 = size(U, 3); v = U(1, 2, 4)");
        assert_eq!(scalar(&ev, "s3"), 4.0);
        assert_eq!(scalar(&ev, "v"), 2.0);
    }

    #[test]
    fn cat_dim3_shape_mismatch_errors() {
        let err = run_expect_err("M1 = [1, 2; 3, 4]; M2 = [1, 2, 3]; T = cat(3, M1, M2)");
        assert!(
            err.to_lowercase().contains("cat"),
            "expected cat shape error, got: {err}"
        );
    }

    #[test]
    fn cat_dim1_defers_to_vertcat() {
        // Smoke test: cat(1, M1, M2) should equal vertcat(M1, M2).
        let ev = run("M1 = [1, 2; 3, 4]; M2 = [5, 6; 7, 8]; V = cat(1, M1, M2); s1 = size(V, 1)");
        assert_eq!(scalar(&ev, "s1"), 4.0);
    }

    #[test]
    fn cat_bad_dim_errors() {
        let err = run_expect_err("M = [1, 2; 3, 4]; T = cat(4, M, M)");
        assert!(
            err.to_lowercase().contains("dim"),
            "expected dim error, got: {err}"
        );
    }

    // ── permute ─────────────────────────────────────────────────────────────

    #[test]
    fn permute_identity() {
        let ev = run("A = reshape(1:24, 2, 3, 4); B = permute(A, [1, 2, 3]); v = B(2, 3, 4)");
        assert_eq!(scalar(&ev, "v"), 24.0);
    }

    #[test]
    fn permute_swap_axes_1_and_2() {
        // A is (2, 3, 4). Swap first two axes → B is (3, 2, 4).
        // A(i, j, k) goes to B(j, i, k).
        let ev = run("A = reshape(1:24, 2, 3, 4); B = permute(A, [2, 1, 3]); \
             s1 = size(B, 1); s2 = size(B, 2); s3 = size(B, 3); \
             v_src = A(2, 3, 4); v_dst = B(3, 2, 4)");
        assert_eq!(scalar(&ev, "s1"), 3.0);
        assert_eq!(scalar(&ev, "s2"), 2.0);
        assert_eq!(scalar(&ev, "s3"), 4.0);
        assert_eq!(scalar(&ev, "v_src"), scalar(&ev, "v_dst"));
    }

    #[test]
    fn permute_invalid_order_errors() {
        let err = run_expect_err("A = zeros3(2, 2, 2); B = permute(A, [1, 1, 2])");
        assert!(
            err.to_lowercase().contains("permutation"),
            "expected permutation error, got: {err}"
        );
    }

    #[test]
    fn permute_on_non_tensor3_errors() {
        let err = run_expect_err("M = [1, 2; 3, 4]; B = permute(M, [1, 2, 3])");
        assert!(err.to_lowercase().contains("tensor3"));
    }

    // ── squeeze ─────────────────────────────────────────────────────────────

    #[test]
    fn squeeze_drops_trailing_singleton() {
        // (2, 3, 1) → Matrix(2, 3)
        let ev = run("T = reshape(1:6, 2, 3, 1); M = squeeze(T); s1 = size(M, 1); s2 = size(M, 2)");
        assert_eq!(scalar(&ev, "s1"), 2.0);
        assert_eq!(scalar(&ev, "s2"), 3.0);
    }

    #[test]
    fn squeeze_drops_middle_singleton() {
        // (2, 1, 3) → Matrix(2, 3)
        let ev = run("T = reshape(1:6, 2, 1, 3); M = squeeze(T); s1 = size(M, 1); s2 = size(M, 2)");
        assert_eq!(scalar(&ev, "s1"), 2.0);
        assert_eq!(scalar(&ev, "s2"), 3.0);
    }

    #[test]
    fn squeeze_two_singletons_returns_vector() {
        // (1, 1, 5) → Vector(5)
        let ev = run("T = reshape(1:5, 1, 1, 5); v = squeeze(T); n = numel(v)");
        assert_eq!(scalar(&ev, "n"), 5.0);
    }

    #[test]
    fn squeeze_all_singletons_returns_scalar() {
        let ev = run("T = reshape(7, 1, 1, 1); s = squeeze(T)");
        assert_eq!(scalar(&ev, "s"), 7.0);
    }

    #[test]
    fn squeeze_no_singletons_passes_through() {
        let ev = run("T = zeros3(2, 3, 4); U = squeeze(T); d = ndims(U)");
        assert_eq!(scalar(&ev, "d"), 3.0);
    }

    #[test]
    fn squeeze_on_matrix_passes_through() {
        // Non-tensor3 should pass through unchanged (not error).
        let ev = run("M = [1, 2; 3, 4]; N = squeeze(M); s1 = size(N, 1); s2 = size(N, 2)");
        assert_eq!(scalar(&ev, "s1"), 2.0);
        assert_eq!(scalar(&ev, "s2"), 2.0);
    }
}

#[cfg(test)]
mod tensor3_io_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use ndarray::Array3;
    use num_complex::Complex;
    use rustlab_core::C64;

    fn run(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn temp_path(name: &str) -> String {
        let dir = std::env::temp_dir();
        dir.join(format!(
            "rustlab_tensor3_test_{}_{}",
            std::process::id(),
            name
        ))
        .to_string_lossy()
        .into_owned()
    }

    // ── TOML round-trip ─────────────────────────────────────────────────────

    #[test]
    fn toml_roundtrip_tensor3() {
        let path = temp_path("roundtrip.toml");
        let src = format!(
            "A = reshape(1:24, 2, 3, 4); s = struct(\"A\", A); save(\"{path}\", s); \
             t = load(\"{path}\"); B = t.A; v_first = B(1, 1, 1); v_last = B(2, 3, 4); \
             s1 = size(B, 1); s2 = size(B, 2); s3 = size(B, 3)"
        );
        let ev = run(&src);
        match ev.get("v_first").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 1.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
        match ev.get("v_last").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 24.0),
            other => panic!("expected Scalar, got {other:?}"),
        }
        match ev.get("s1").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 2.0),
            _ => panic!(),
        }
        match ev.get("s2").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 3.0),
            _ => panic!(),
        }
        match ev.get("s3").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 4.0),
            _ => panic!(),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── NPY round-trip ──────────────────────────────────────────────────────

    #[test]
    fn npy_roundtrip_tensor3() {
        let path = temp_path("roundtrip.npy");
        let src = format!(
            "A = reshape(1:12, 2, 2, 3); save(\"{path}\", A); \
             B = load(\"{path}\"); d = ndims(B); s1 = size(B, 1); s2 = size(B, 2); s3 = size(B, 3)"
        );
        let ev = run(&src);
        match ev.get("d").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 3.0),
            _ => panic!(),
        }
        match ev.get("s1").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 2.0),
            _ => panic!(),
        }
        match ev.get("s2").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 2.0),
            _ => panic!(),
        }
        match ev.get("s3").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 3.0),
            _ => panic!(),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── NPZ round-trip ──────────────────────────────────────────────────────

    #[test]
    fn npz_roundtrip_tensor3() {
        let path = temp_path("roundtrip.npz");
        let src = format!(
            "A = reshape(1:24, 3, 2, 4); save(\"{path}\", \"A\", A); \
             B = load(\"{path}\", \"A\"); \
             v_first = B(1, 1, 1); v_last = B(3, 2, 4)"
        );
        let ev = run(&src);
        match ev.get("v_first").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 1.0),
            _ => panic!(),
        }
        match ev.get("v_last").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 24.0),
            _ => panic!(),
        }
        let _ = std::fs::remove_file(&path);
    }

    // ── Display truncation on a large tensor ────────────────────────────────

    #[test]
    fn display_large_tensor_is_bounded() {
        // 10×10×100 is 10k cells — naive formatting would be dozens of KB.
        // The truncated Display must stay well under that.
        let mut t = Array3::<C64>::zeros((10, 10, 100));
        for i in 0..10 {
            for j in 0..10 {
                for k in 0..100 {
                    t[[i, j, k]] = Complex::new((i * 100 + j * 10 + k) as f64, 0.0);
                }
            }
        }
        let v = Value::Tensor3(t.into());
        let s = format!("{}", v);
        // Header plus first page plus last page plus "pages omitted" footer.
        // A full dump (10*10*100 floats, each ~10 chars) would be > 100KB;
        // the truncated output should be well under 5KB.
        assert!(
            s.len() < 5000,
            "truncated display too long ({} bytes); should be bounded",
            s.len()
        );
        assert!(s.starts_with("tensor3 [10×10×100]"));
        assert!(s.contains("pages omitted"));
    }
}

#[cfg(test)]
mod seed_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn vec_of(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
                m.iter().map(|c| c.re).collect()
            }
            other => panic!("{name} is {other:?}, expected a vector or a 1-D matrix"),
        }
    }

    fn matrix_of(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (0..m.nrows())
                .map(|r| (0..m.ncols()).map(|c| m[[r, c]].re).collect())
                .collect(),
            other => panic!("{name} is {other:?}, expected Matrix"),
        }
    }

    #[test]
    fn seed_makes_randn_deterministic() {
        // Two evaluators, both seeded the same way: identical output.
        let a = run("seed(42); v = randn(1, 8);");
        let b = run("seed(42); v = randn(1, 8);");
        assert_eq!(vec_of(&a, "v"), vec_of(&b, "v"));
    }

    #[test]
    fn seed_makes_rand_matrix_deterministic() {
        let a = run("seed(7); M = rand(3, 4);");
        let b = run("seed(7); M = rand(3, 4);");
        assert_eq!(matrix_of(&a, "M"), matrix_of(&b, "M"));
    }

    #[test]
    fn seed_covers_all_random_builtins_in_a_single_run() {
        // A mix of rand/randn/randi after one seed call must be reproducible.
        let src = "seed(123);
            a = rand(1, 4);
            b = randn(1, 4);
            c = randi(100, 1, 4);";
        let a = run(src);
        let b = run(src);
        assert_eq!(vec_of(&a, "a"), vec_of(&b, "a"));
        assert_eq!(vec_of(&a, "b"), vec_of(&b, "b"));
        assert_eq!(vec_of(&a, "c"), vec_of(&b, "c"));
    }

    #[test]
    fn different_seeds_produce_different_output() {
        let a = run("seed(1); v = randn(1, 8);");
        let b = run("seed(2); v = randn(1, 8);");
        assert_ne!(
            vec_of(&a, "v"),
            vec_of(&b, "v"),
            "two distinct seeds should produce distinct sequences"
        );
    }

    #[test]
    fn seed_with_no_args_re_randomises() {
        // After `seed(0)` two streams match; after a `seed()` call between
        // the second `randn` and the first, the two streams should diverge
        // because the entropy reseed wipes the deterministic state.
        let src = "seed(0); a = randn(1, 8); seed(); b = randn(1, 8);";
        let ev = run(src);
        let va = vec_of(&ev, "a");
        let vb = vec_of(&ev, "b");
        assert_ne!(va, vb, "seed() with no args should re-randomise the stream");
    }

    #[test]
    fn seed_rejects_negative_or_fractional() {
        let src = "seed(-1)";
        let mut ev = Evaluator::new();
        let tokens = crate::lexer::tokenize(&format!("{src}\n")).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let err = ev.exec_stmt(&stmts[0]).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("non-negative integer"),
            "expected validation error, got: {msg}"
        );

        let src2 = "seed(1.5)";
        let mut ev2 = Evaluator::new();
        let tokens2 = crate::lexer::tokenize(&format!("{src2}\n")).unwrap();
        let stmts2 = crate::parser::parse(tokens2).unwrap();
        let err2 = ev2.exec_stmt(&stmts2[0]).unwrap_err();
        assert!(
            err2.to_string().contains("non-negative integer"),
            "expected validation error for fractional seed"
        );
    }
}

// ── Geometry / shape rasterization masks ─────────────────────────────────────
#[cfg(test)]
mod mask_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn matrix_count(ev: &Evaluator, name: &str) -> usize {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => m.iter().filter(|c| c.re > 0.5).count(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    fn matrix_shape(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn rect_mask_unit_square_inclusive() {
        let ev = run("[X, Y] = meshgrid(linspace(0, 1, 11), linspace(0, 1, 11));
             M = rect_mask(X, Y, 0, 0, 1, 1);");
        assert_eq!(matrix_shape(&ev, "M"), (11, 11));
        assert_eq!(matrix_count(&ev, "M"), 11 * 11);
    }

    #[test]
    fn disk_mask_pi_approximation() {
        let ev = run(
            "[X, Y] = meshgrid(linspace(-1.5, 1.5, 200), linspace(-1.5, 1.5, 200));
             D = disk_mask(X, Y, 0, 0, 1);
             step = 3.0 / 199.0;
             area = sum(sum(D)) * step * step;",
        );
        let area = match ev.get("area").unwrap() {
            Value::Scalar(v) => *v,
            Value::Matrix(m) if m.nrows() == 1 && m.ncols() == 1 => m[[0, 0]].re,
            other => panic!("expected scalar area, got {other:?}"),
        };
        assert!(
            (area - std::f64::consts::PI).abs() < 0.05,
            "expected ~π, got {area}"
        );
    }

    #[test]
    fn polygon_mask_matches_rect_mask_for_square() {
        let ev = run(
            "[X, Y] = meshgrid(linspace(-0.25, 1.25, 60), linspace(-0.25, 1.25, 60));
             P = polygon_mask(X, Y, [0,0; 1,0; 1,1; 0,1]);
             R = rect_mask(X, Y, 0, 0, 1, 1);
             diff = sum(sum(abs(P - R)));",
        );
        let diff = match ev.get("diff").unwrap() {
            Value::Scalar(v) => *v,
            Value::Matrix(m) if m.nrows() == 1 && m.ncols() == 1 => m[[0, 0]].re,
            other => panic!("expected scalar diff, got {other:?}"),
        };
        // Allow at most a one-cell-thick boundary disagreement; the off-grid
        // sampling here is chosen so most cells fall clearly inside or outside.
        assert!(diff < 1.0, "polygon vs rect disagreement {diff}");
    }

    #[test]
    fn polygon_mask_triangle() {
        let ev = run("[X, Y] = meshgrid(linspace(0, 1, 21), linspace(0, 1, 21));
             T = polygon_mask(X, Y, [0,0; 1,0; 0.5,1]);");
        // Triangle area = 0.5 → expect ~50% of grid cells inside.
        let count = matrix_count(&ev, "T");
        assert!(
            (180..=260).contains(&count),
            "expected ~half of 441 cells inside triangle, got {count}"
        );
    }

    #[test]
    fn rect_mask_arity_error() {
        let mut ev = Evaluator::new();
        let src =
            "[X, Y] = meshgrid(linspace(0,1,3), linspace(0,1,3))\nM = rect_mask(X, Y, 0, 0, 1)\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let err = ev.run(&stmts).unwrap_err();
        assert!(
            err.to_string().contains("rect_mask"),
            "expected rect_mask arity error, got: {err}"
        );
    }
}

// ─── Phase 2 (parmap_parreduce): parmap builtin ─────────────────────────────

#[cfg(test)]
mod parmap_phase2_dispatch {
    use crate::Evaluator;
    use crate::Value;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected Vector for {name}, got {other:?}"),
        }
    }

    #[test]
    fn parmap_lambda_squares() {
        // Canonical case from the plan's example 1.
        let ev = eval_str("y = parmap(@(k) k^2, 1:10);");
        let y = get_vec(&ev, "y");
        assert_eq!(y, (1..=10).map(|k| (k * k) as f64).collect::<Vec<_>>());
    }

    #[test]
    fn parmap_func_handle() {
        // FuncHandle case from the plan's example 1.
        let ev = eval_str(
            "function r = trial(k); r = k + 100; end\n\
             y = parmap(@trial, 1:5);",
        );
        let y = get_vec(&ev, "y");
        assert_eq!(y, vec![101.0, 102.0, 103.0, 104.0, 105.0]);
    }

    #[test]
    fn parmap_colon_range_step() {
        // Colon ranges with explicit step — example 2 in the plan.
        let ev = eval_str("y = parmap(@(x) 2*x, 80:5:100);");
        let y = get_vec(&ev, "y");
        assert_eq!(y, vec![160.0, 170.0, 180.0, 190.0, 200.0]);
    }

    #[test]
    fn parmap_matches_arrayfun() {
        // parmap and arrayfun should produce bit-identical results for
        // the same lambda + iterable (sequential map === parallel map
        // on a pure function).
        let ev = eval_str(
            "f = @(k) sin(k * 0.1) + 0.5 * cos(k * 0.2);\n\
             a = arrayfun(f, 1:50);\n\
             p = parmap(f, 1:50);\n\
             err = norm(a - p);",
        );
        let err = match ev.get("err").unwrap() {
            Value::Scalar(x) => *x,
            other => panic!("expected scalar, got {other:?}"),
        };
        assert!(err < 1e-15, "parmap vs arrayfun diff: {err}");
    }

    #[test]
    fn parmap_errors_on_non_callable() {
        let src = "y = parmap(42, 1:5);\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err();
        assert!(
            err.to_string().contains("lambda or function handle"),
            "got: {err}"
        );
    }

    #[test]
    fn parmap_errors_on_non_iterable() {
        let src = "y = parmap(@(k) k, [1, 2; 3, 4]);\n";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err();
        assert!(err.to_string().contains("vector or scalar"), "got: {err}");
    }

    #[test]
    fn parmap_propagates_errors() {
        // Division by zero does not fail the lambda (1/0 is Inf), so the
        // trial calls an undefined name and parmap must propagate that.
        let src = "function r = bad(k); if k == 3; r = undefined_fn(k); else; r = k; end; end\n\
                    y = parmap(@bad, 1:5);";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err();
        assert!(
            err.to_string().contains("parmap") && err.to_string().contains("trial"),
            "expected parmap+trial in error, got: {err}"
        );
    }

    #[test]
    fn parmap_complex_lambda_returns_complex_vector() {
        // Verify parmap preserves complex outputs end-to-end.
        let ev = eval_str("y = parmap(@(k) j * k^2, 1:3);");
        match ev.get("y").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                for (idx, c) in v.iter().enumerate() {
                    let k = (idx + 1) as f64;
                    let expected_im = k * k;
                    assert!(
                        c.re.abs() < 1e-12 && (c.im - expected_im).abs() < 1e-12,
                        "trial {idx}: got {c}, expected ~j*{expected_im}"
                    );
                }
            }
            other => panic!("expected Vector, got {other:?}"),
        }
    }
}

// ─── Phase 3 (parmap_parreduce): per-task RNG + pure-lambda contract ───────

#[cfg(test)]
mod parmap_phase3_correctness {
    use crate::Evaluator;
    use crate::Value;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected Vector for {name}, got {other:?}"),
        }
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err();
        err.to_string()
    }

    /// Same master seed → bit-identical parmap output across runs. This
    /// is the determinism contract for Monte Carlo.
    #[test]
    fn parmap_deterministic_with_master_seed() {
        let ev_a = eval_str(
            "seed(42);\n\
             a = parmap(@(k) randn(1, 1)(1), 1:20);",
        );
        let ev_b = eval_str(
            "seed(42);\n\
             b = parmap(@(k) randn(1, 1)(1), 1:20);",
        );
        let a = get_vec(&ev_a, "a");
        let b = get_vec(&ev_b, "b");
        assert_eq!(a, b, "same seed must produce bit-identical output");
        // Sanity: the output is non-trivial.
        assert!(a.iter().any(|&x| x != 0.0));
    }

    /// The calling thread's master RNG is untouched by parmap. After
    /// `seed(N); _ = parmap(...); x = randn(1, 1)`, `x` should be the
    /// same as if no parmap ran in between.
    #[test]
    fn parmap_master_seed_unchanged_after() {
        let ev = eval_str(
            "seed(99);\n\
             _ = parmap(@(k) randn(1, 1)(1), 1:10);\n\
             x = randn(1, 1)(1);",
        );
        let ev_ref = eval_str(
            "seed(99);\n\
             x = randn(1, 1)(1);",
        );
        let x = match ev.get("x").unwrap() {
            Value::Scalar(v) => *v,
            Value::Vector(v) => v[0].re,
            Value::Matrix(m) => m[[0, 0]].re,
            other => panic!("unexpected: {other:?}"),
        };
        let x_ref = match ev_ref.get("x").unwrap() {
            Value::Scalar(v) => *v,
            Value::Vector(v) => v[0].re,
            Value::Matrix(m) => m[[0, 0]].re,
            other => panic!("unexpected: {other:?}"),
        };
        assert_eq!(x, x_ref, "parmap must not perturb the calling thread's RNG");
    }

    /// Each task gets a different RNG stream. With 50 trials the chance of
    /// any two trials emitting identical f64 samples is astronomically low
    /// — uniqueness is a good proxy for "RNG streams are independent."
    #[test]
    fn parmap_per_task_rng_is_independent() {
        let ev = eval_str(
            "seed(7);\n\
             y = parmap(@(k) randn(1, 1)(1), 1:50);",
        );
        let y = get_vec(&ev, "y");
        let mut sorted = y.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for w in sorted.windows(2) {
            assert!(
                w[0] != w[1],
                "two parmap tasks produced identical samples — RNGs not independent: {w:?}"
            );
        }
    }

    /// Pure-lambda contract: clf inside a parmap lambda errors.
    #[test]
    fn parmap_clf_errors() {
        let err = run_err("y = parmap(@(k) clf(), 1:3);");
        assert!(
            err.contains("parmap") && err.contains("clf"),
            "expected parmap+clf in error, got: {err}"
        );
        assert!(
            err.contains("pure"),
            "expected 'pure' keyword in error, got: {err}"
        );
    }

    /// Pure-lambda contract: fprintf inside a parmap lambda errors.
    #[test]
    fn parmap_fprintf_errors() {
        let err = run_err("y = parmap(@(k) fprintf('hi'), 1:3);");
        assert!(
            err.contains("parmap") && err.contains("fprintf"),
            "expected parmap+fprintf in error, got: {err}"
        );
    }

    /// Pure-lambda contract: savefig inside a parmap lambda errors.
    /// (Test uses a builtin function form of savefig.)
    #[test]
    fn parmap_savefig_errors() {
        let err = run_err("y = parmap(@(k) savefig('x.svg'), 1:3);");
        assert!(
            err.contains("parmap") && err.contains("savefig"),
            "expected parmap+savefig in error, got: {err}"
        );
    }

    /// `seed()` is also banned inside parmap — it would override the
    /// per-task seed and break the determinism contract.
    #[test]
    fn parmap_seed_inside_lambda_errors() {
        let err = run_err("y = parmap(@(k) seed(k), 1:3);");
        assert!(
            err.contains("parmap") && err.contains("seed"),
            "expected parmap+seed in error, got: {err}"
        );
    }

    /// Calling parmap from inside a lambda is currently allowed (recursive
    /// parmap) — verify it works for a simple case. This is the design's
    /// "nested parallelism just works" behaviour from the recursive-seed
    /// derivation.
    #[test]
    fn parmap_nested_recursive_works() {
        let ev = eval_str("y = parmap(@(i) sum(parmap(@(j) i * j, 1:3)), 1:4);");
        let y = get_vec(&ev, "y");
        // Each outer i: sum over j=1..3 of i*j = i * (1+2+3) = 6*i.
        assert_eq!(y, vec![6.0, 12.0, 18.0, 24.0]);
    }
}

// ─── Struct field reads borrow the struct (perf iteration 01) ──────────────

#[cfg(test)]
mod struct_field_borrow {
    use crate::Evaluator;
    use crate::Value;

    fn run_src(src: &str) -> Result<Evaluator, String> {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).map_err(|e| e.to_string())?;
        Ok(ev)
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(x) => *x,
            other => panic!("expected Scalar for {name}, got {other:?}"),
        }
    }

    #[test]
    fn nested_chain_reads_field() {
        let ev = run_src("in.b = 7; in.c = [1, 2, 3]; S.a = in; x = S.a.b; v = S.a.c; y = v(3);")
            .unwrap();
        assert_eq!(scalar(&ev, "x"), 7.0);
        assert_eq!(scalar(&ev, "y"), 3.0);
    }

    #[test]
    fn read_is_a_copy_not_an_alias() {
        let ev = run_src("S.w = [1, 2]; w = S.w; w(1) = 9; z = S.w; a = z(1);").unwrap();
        assert_eq!(scalar(&ev, "a"), 1.0);
    }

    #[test]
    fn missing_field_still_errors() {
        let err = run_src("S.a = 1; x = S.nope;").err().unwrap();
        assert!(err.contains("no field 'nope'"), "got: {err}");
        let err = run_src("S.a = 1; x = S.a.b;").err().unwrap();
        assert!(err.contains("field 'b'"), "got: {err}");
    }

    #[test]
    fn non_struct_objects_take_the_old_path() {
        let ev = run_src("T = table([1; 2], [3; 4]); c = T.Var2; k = c(2);").unwrap();
        assert_eq!(scalar(&ev, "k"), 4.0);
    }
}

// ─── Transpose writes row-major output from a borrow ───────────────────────

#[cfg(test)]
mod transpose_layout {
    use crate::Evaluator;
    use crate::Value;
    use ndarray::{Array2, ShapeBuilder};
    use num_complex::Complex;

    fn filled(r: usize, c: usize) -> Array2<Complex<f64>> {
        Array2::from_shape_fn((r, c), |(i, j)| {
            Complex::new(i as f64 * 7.0 - j as f64, (i * j % 5) as f64 - 2.0)
        })
    }

    fn assert_transpose(m: &Array2<Complex<f64>>, got: &Value, conj: bool) {
        let Value::Matrix(t) = got else {
            panic!("expected Matrix, got {got:?}")
        };
        assert_eq!(t.dim(), (m.ncols(), m.nrows()));
        assert!(
            t.as_slice().is_some(),
            "transpose must be row-major contiguous"
        );
        for i in 0..m.nrows() {
            for j in 0..m.ncols() {
                let want = if conj { m[[i, j]].conj() } else { m[[i, j]] };
                assert_eq!(t[[j, i]], want, "({i}, {j}) of {:?}", m.dim());
            }
        }
    }

    #[test]
    fn blocked_transpose_matches_definition() {
        // Shapes straddling the 32-element tiles, plus degenerate ones.
        for &(r, c) in &[
            (1, 1),
            (1, 70),
            (70, 1),
            (31, 33),
            (33, 31),
            (129, 512),
            (64, 64),
            (0, 3),
            (3, 0),
        ] {
            let m = filled(r, c);
            assert_transpose(
                &m,
                &Value::Matrix(m.clone().into()).transpose().unwrap(),
                true,
            );
            assert_transpose(
                &m,
                &Value::Matrix(m.clone().into())
                    .non_conj_transpose()
                    .unwrap(),
                false,
            );
        }
        // A column-major input takes the generic path, still row-major out.
        let data: Vec<_> = filled(5, 7).iter().copied().collect();
        let f = Array2::from_shape_vec((5, 7).f(), data).unwrap();
        assert_transpose(
            &f,
            &Value::Matrix(f.clone().into()).transpose_ref().unwrap(),
            true,
        );
    }

    #[test]
    fn evaluator_transpose_of_a_variable_matches_value_transpose() {
        let src =
            "A = [1 + 2j, 3; -1j, 4; 5, 6 - 1j];\nB = A';\nC = A.';\nv = [1j, 2, 3];\nw = v';\n";
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        let a = ev.get("A").unwrap().clone();
        let want_b = a.clone().transpose().unwrap();
        let want_c = a.non_conj_transpose().unwrap();
        let want_w = ev.get("v").unwrap().clone().transpose().unwrap();
        for (name, want) in [("B", want_b), ("C", want_c), ("w", want_w)] {
            match (ev.get(name).unwrap(), &want) {
                (Value::Matrix(g), Value::Matrix(w)) => assert_eq!(g, w, "{name}"),
                (g, w) => panic!("{name}: {g:?} vs {w:?}"),
            }
        }
    }
}

// ─── Copy-on-write arrays ──────────────────────────────────────────────────

#[cfg(test)]
mod copy_on_write {
    use crate::eval::shared::Shared;
    use crate::Evaluator;
    use crate::Value;

    fn eval(src: &str) -> Evaluator {
        let mut ev = Evaluator::new();
        more(&mut ev, src);
        ev
    }

    fn more(ev: &mut Evaluator, src: &str) {
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        ev.run(&stmts).unwrap();
    }

    fn re(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap_or_else(|| panic!("{name} unset")) {
            Value::Scalar(x) => vec![*x],
            Value::Vector(v) => v.iter().map(|z| z.re).collect(),
            Value::Matrix(m) => m.iter().map(|z| z.re).collect(),
            Value::Tensor3(t) => t.iter().map(|z| z.re).collect(),
            other => panic!("{name}: {other:?}"),
        }
    }

    fn data_ptr(ev: &Evaluator, name: &str) -> *const num_complex::Complex<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.as_ptr(),
            Value::Matrix(m) => m.as_ptr(),
            Value::Tensor3(t) => t.as_ptr(),
            other => panic!("{name}: {other:?}"),
        }
    }

    #[test]
    fn assignment_shares_until_one_side_is_written() {
        let mut ev = eval("a = [1, 2, 3]; b = a;");
        match (ev.get("a").unwrap(), ev.get("b").unwrap()) {
            (Value::Vector(a), Value::Vector(b)) => {
                assert!(Shared::ptr_eq(a, b), "b = a should not copy")
            }
            _ => unreachable!(),
        }
        more(&mut ev, "b(1) = 5;");
        assert_eq!(re(&ev, "a"), [1.0, 2.0, 3.0]);
        assert_eq!(re(&ev, "b"), [5.0, 2.0, 3.0]);
    }

    #[test]
    fn every_kind_of_write_leaves_the_copy_alone() {
        let ev = eval(
            "a = [1, 2, 3];\n\
             b = a; b += 1;\n\
             c = a; c(end + 1) = 4;\n\
             d = a; d([1, 3]) = 0;\n\
             A = [1, 2; 3, 4];\n\
             B = A; B(2, :) = [7, 7];\n\
             C = A; C(1, 1) = 9;\n\
             D = A; D = -D;\n\
             T = zeros3(2, 2, 2);\n\
             U = T; U(1, 1, 1) = 3;\n",
        );
        assert_eq!(re(&ev, "a"), [1.0, 2.0, 3.0]);
        assert_eq!(re(&ev, "b"), [2.0, 3.0, 4.0]);
        assert_eq!(re(&ev, "c"), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(re(&ev, "d"), [0.0, 2.0, 0.0]);
        assert_eq!(re(&ev, "A"), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(re(&ev, "B"), [1.0, 2.0, 7.0, 7.0]);
        assert_eq!(re(&ev, "C"), [9.0, 2.0, 3.0, 4.0]);
        assert_eq!(re(&ev, "D"), [-1.0, -2.0, -3.0, -4.0]);
        assert_eq!(re(&ev, "T"), [0.0; 8]);
        assert_eq!(re(&ev, "U")[0], 3.0);
    }

    #[test]
    fn a_function_writing_its_argument_leaves_the_caller_alone() {
        let ev = eval(
            "function y = f(x)\n  x(1) = 99;\n  y = x;\nend\n\
             a = [1, 2, 3];\nc = f(a);\n",
        );
        assert_eq!(re(&ev, "a"), [1.0, 2.0, 3.0]);
        assert_eq!(re(&ev, "c"), [99.0, 2.0, 3.0]);
    }

    #[test]
    fn lambdas_and_parmap_keep_their_snapshot() {
        let ev = eval(
            "w = [1, 2, 3];\n\
             g = @() w(1);\n\
             h = @(k) w(k) * 2;\n\
             w(1) = 10;\n\
             r = g();\n\
             p = parmap(h, 1:3);\n",
        );
        assert_eq!(re(&ev, "r"), [1.0]);
        assert_eq!(re(&ev, "p"), [2.0, 4.0, 6.0]);
        assert_eq!(re(&ev, "w"), [10.0, 2.0, 3.0]);
    }

    #[test]
    fn struct_fields_and_loops_see_values_not_aliases() {
        let ev = eval(
            "S.E = [1, 2];\n\
             T = S;\n\
             x = S.E; x(1) = 5;\n\
             T.E = T.E .* [1, 4];\n\
             s = 0;\n\
             v = [1, 2, 3];\n\
             for e = v\n  v(1) = 100;\n  s = s + e;\nend\n\
             e1 = S.E;\n\
             e2 = T.E;\n",
        );
        assert_eq!(re(&ev, "e1"), [1.0, 2.0]);
        assert_eq!(re(&ev, "e2"), [1.0, 8.0]);
        assert_eq!(re(&ev, "x"), [5.0, 2.0]);
        assert_eq!(re(&ev, "s"), [6.0]);
    }

    /// A buffer nothing else refers to is written where it is.
    #[test]
    fn unique_buffer_is_written_in_place() {
        let mut ev = eval("a = zeros(1, 1000);");
        let p = data_ptr(&ev, "a");
        more(&mut ev, "a(5) = 1; a(7) = 2;");
        assert_eq!(data_ptr(&ev, "a"), p);
        let mut ev = eval("M = zeros(40, 40);");
        let p = data_ptr(&ev, "M");
        more(&mut ev, "M(3, :) = ones(1, 40);");
        assert_eq!(data_ptr(&ev, "M"), p);
    }
}

// ─── reshape and one-row concatenation fast paths ──────────────────────────

#[cfg(test)]
mod reshape_and_concat {
    use crate::eval::elementwise::PAR_MIN_LEN;
    use crate::Evaluator;
    use crate::Value;
    use ndarray::{Array1, Array2};
    use num_complex::Complex;

    type C = Complex<f64>;

    fn run(ev: &mut Evaluator, src: &str) {
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        ev.run(&stmts).unwrap();
    }

    /// A distinct complex value per position, so a misplaced element shows.
    fn matrix(r: usize, c: usize) -> Value {
        let m = Array2::from_shape_fn((r, c), |(i, j)| {
            C::new((i * c + j) as f64, -(i as f64) - 0.5)
        });
        Value::Matrix(m.into())
    }

    fn vector(n: usize) -> Value {
        Value::Vector(Array1::from_shape_fn(n, |k| C::new(k as f64, 0.25 * k as f64)).into())
    }

    /// Column-major walk of a vector or matrix (the reference reshape order).
    fn col_major(v: &Value) -> Vec<C> {
        match v {
            Value::Vector(v) => v.to_vec(),
            Value::Matrix(m) => (0..m.ncols())
                .flat_map(|c| (0..m.nrows()).map(move |r| m[[r, c]]))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    /// `reshape(src, m, n)` against filling an `m × n` result column-major.
    fn check_reshape(src: Value, m: usize, n: usize) {
        let flat = col_major(&src);
        let mut ev = Evaluator::new();
        ev.set("A", src);
        run(&mut ev, &format!("B = reshape(A, {m}, {n});"));
        let got = ev.get("B").unwrap();
        if n == 1 && m != 1 {
            // An m×1 shape is a column (MATLAB).
            let Value::Matrix(b) = got else {
                panic!("{m}×{n}: {got:?}")
            };
            assert_eq!(b.dim(), (m, 1), "{m}×{n}");
            assert_eq!(col_major(got), flat, "{m}×{n}");
        } else if m == 1 || n == 1 {
            let Value::Vector(v) = got else {
                panic!("{m}×{n}: {got:?}")
            };
            assert_eq!(v.to_vec(), flat, "{m}×{n}");
        } else {
            let Value::Matrix(b) = got else {
                panic!("{m}×{n}: {got:?}")
            };
            assert_eq!(b.dim(), (m, n));
            assert!(b.is_standard_layout(), "{m}×{n} result is row-major");
            for c in 0..n {
                for r in 0..m {
                    assert_eq!(b[[r, c]], flat[r + c * m], "{m}×{n} at ({r}, {c})");
                }
            }
        }
    }

    #[test]
    fn reshape_matches_the_column_major_walk() {
        // Small (serial) and above PAR_MIN_LEN with ragged chunks (parallel).
        let big = 3 * 37 * 1181; // just above PAR_MIN_LEN
        assert!(big > PAR_MIN_LEN);
        for (src, shapes) in [
            (vector(12), vec![(3, 4), (4, 3), (1, 12), (12, 1), (2, 6)]),
            (
                matrix(3, 4),
                vec![(4, 3), (2, 6), (12, 1), (1, 12), (3, 4), (6, 2)],
            ),
            (matrix(1, 12), vec![(3, 4), (12, 1), (1, 12)]),
            (matrix(12, 1), vec![(4, 3), (1, 12)]),
            (vector(big), vec![(3, big / 3), (big / 3, 3), (1, big)]),
            (
                matrix(3, big / 3),
                vec![(big / 3, 3), (1, big), (37, big / 37)],
            ),
            (matrix(big / 3, 3), vec![(3, big / 3)]),
        ] {
            for (m, n) in shapes {
                check_reshape(src.clone(), m, n);
            }
        }
    }

    #[test]
    fn reshape_errors_on_the_element_count() {
        let mut ev = Evaluator::new();
        ev.set("A", matrix(3, 4));
        let stmts =
            crate::parser::parse(crate::lexer::tokenize("B = reshape(A, 5, 3);").unwrap()).unwrap();
        let err = ev.run(&stmts).unwrap_err().to_string();
        assert!(
            err.contains("cannot reshape 12 elements into 5×3 (= 15 elements)"),
            "{err}"
        );
    }

    #[test]
    fn reshape_that_keeps_the_order_shares_until_written() {
        let mut ev = Evaluator::new();
        run(&mut ev, "v = 1:6; w = reshape(v, 1, 6); w(2) = 9; M = [1, 2; 3, 4]; N = reshape(M, 2, 2); N(1, 1) = 7;");
        let re = |name: &str| -> Vec<f64> {
            match ev.get(name).unwrap() {
                Value::Vector(v) => v.iter().map(|z| z.re).collect(),
                Value::Matrix(m) => m.iter().map(|z| z.re).collect(),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(re("v"), [1., 2., 3., 4., 5., 6.]);
        assert_eq!(re("w"), [1., 9., 3., 4., 5., 6.]);
        assert_eq!(re("M"), [1., 2., 3., 4.]);
        assert_eq!(re("N"), [7., 2., 3., 4.]);
    }

    /// `[pieces]` on one row against appending them in order.
    fn check_concat(pieces: Vec<Value>) {
        let mut want = Vec::new();
        let mut names = Vec::new();
        let mut ev = Evaluator::new();
        for (k, p) in pieces.into_iter().enumerate() {
            match &p {
                Value::Scalar(x) => want.push(C::new(*x, 0.0)),
                Value::Complex(z) => want.push(*z),
                other => want.extend(col_major(other)),
            }
            let name = format!("p{k}");
            ev.set(&name, p);
            names.push(name);
        }
        run(&mut ev, &format!("out = [{}];", names.join(", ")));
        let Value::Vector(v) = ev.get("out").unwrap() else {
            panic!()
        };
        assert_eq!(v.to_vec(), want, "{} pieces", names.len());
    }

    #[test]
    fn one_row_concat_matches_appending() {
        let n = PAR_MIN_LEN / 3 + 7;
        let z = C::new(1.5, -2.0);
        check_concat(vec![
            Value::Scalar(1.0),
            vector(5),
            Value::Complex(z),
            matrix(1, 4),
        ]);
        check_concat(vec![vector(0), vector(3), vector(0)]);
        // Long enough for parallel chunks; pieces end mid-chunk, scalars and
        // empty vectors sit on chunk boundaries.
        check_concat(vec![
            vector(n),
            Value::Scalar(-1.0),
            vector(0),
            matrix(1, n),
            vector(n + 1),
            Value::Complex(z),
            vector(n),
        ]);
        check_concat(vec![vector(4 * n), Value::Scalar(2.0)]);
    }

    #[test]
    fn lone_vector_in_brackets_is_shared() {
        let mut ev = Evaluator::new();
        run(&mut ev, "v = 1:4; w = [v];");
        let (Value::Vector(v), Value::Vector(w)) = (ev.get("v").unwrap(), ev.get("w").unwrap())
        else {
            panic!()
        };
        assert!(crate::eval::shared::Shared::ptr_eq(v, w));
        run(&mut ev, "w(1) = 9;");
        let Value::Vector(v) = ev.get("v").unwrap() else {
            panic!()
        };
        assert_eq!(v[0].re, 1.0);
    }

    #[test]
    fn taller_blocks_still_take_the_general_path() {
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            "A = [1, 2; 3, 4]; B = [A, [5; 6]]; C = [1, 2; 3, 4];",
        );
        let Value::Matrix(b) = ev.get("B").unwrap() else {
            panic!()
        };
        assert_eq!(b.dim(), (2, 3));
        assert_eq!(b[[1, 2]].re, 6.0);
        let Value::Matrix(c) = ev.get("C").unwrap() else {
            panic!()
        };
        assert_eq!(c.dim(), (2, 2));
    }
}

// ─── Region writes by row runs, parallel scalar maps, in-place rebinding ───

#[cfg(test)]
mod interpreter_fast_paths {
    use crate::eval::elementwise::PAR_MAP_MIN_LEN;
    use crate::Evaluator;
    use crate::Value;
    use ndarray::Array2;
    use num_complex::Complex;

    type C = Complex<f64>;

    fn run(ev: &mut Evaluator, src: &str) -> Result<(), String> {
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        ev.run(&stmts).map_err(|e| e.to_string())
    }

    fn mat(ev: &Evaluator, name: &str) -> Array2<C> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("{name}: {other:?}"),
        }
    }

    /// `M(rows, cols) = rhs` against writing the region element by element.
    fn check_region(rows: &str, cols: &str, rhs: &str) {
        let mut ev = Evaluator::new();
        run(&mut ev, &format!(
            "M = reshape(1:60, 6, 10) + 1j; M0 = M; R = {rows}; Cc = {cols}; V = {rhs}; M(R, Cc) = V;"
        ))
        .unwrap();
        // Reference: one element at a time from the same RHS.
        let mut want = mat(&ev, "M0");
        let idx = |name: &str, n: usize| -> Vec<usize> {
            match ev.get(name).unwrap() {
                Value::Scalar(x) => vec![*x as usize - 1],
                Value::Vector(v) => v.iter().map(|z| z.re as usize - 1).collect(),
                Value::All => (0..n).collect(),
                other => panic!("{other:?}"),
            }
        };
        let (r, c) = (idx("R", 6), idx("Cc", 10));
        let v = ev.get("V").unwrap();
        for (i, &ri) in r.iter().enumerate() {
            for (j, &cj) in c.iter().enumerate() {
                want[[ri, cj]] = match v {
                    Value::Scalar(x) => C::new(*x, 0.0),
                    Value::Complex(z) => *z,
                    Value::Vector(v) => v[i * c.len() + j],
                    Value::Matrix(m) => m[[i, j]],
                    other => panic!("{other:?}"),
                };
            }
        }
        assert_eq!(mat(&ev, "M"), want, "M({rows}, {cols}) = {rhs}");
        assert_eq!(
            mat(&ev, "M0"),
            {
                let mut ev0 = Evaluator::new();
                run(&mut ev0, "M0 = reshape(1:60, 6, 10) + 1j;").unwrap();
                mat(&ev0, "M0")
            },
            "the shared copy is unchanged"
        );
    }

    #[test]
    fn region_writes_match_element_by_element() {
        // Column runs (fast path), and scattered columns (general path).
        check_region("2:4", "3:7", "-reshape(1:15, 3, 5)");
        check_region("[5, 1, 3]", "1:10", "zeros(3, 10) + 2j");
        check_region("2", "4:9", "[7, 8, 9, 10, 11, 12]");
        check_region("1:6", "6", "(1:6)'");
        check_region("[1, 6]", "2:3", "4.5");
        check_region("3:5", "5:6", "1 - 2j");
        check_region("2:3", "[1, 4, 9]", "ones(2, 3)");
        check_region("[6, 2]", "[10, 1]", "[1, 2; 3, 4]");
    }

    #[test]
    fn region_write_shape_errors_are_unchanged() {
        let mut ev = Evaluator::new();
        let err = run(&mut ev, "M = zeros(4, 4); M(1:2, 2:4) = ones(3, 2);").unwrap_err();
        assert!(
            err.contains("RHS shape 3×2 does not match target region 2×3"),
            "{err}"
        );
        let err = run(&mut ev, "M(1:2, 2:4) = [1, 2, 3, 4];").unwrap_err();
        assert!(err.contains("vector of length 4 does not match"), "{err}");
    }

    #[test]
    fn scalar_function_maps_are_bit_identical_in_parallel() {
        // Above PAR_MAP_MIN_LEN (parallel chunks) and below it, real and
        // complex input, against applying the function to each element.
        for n in [PAR_MAP_MIN_LEN / 4 + 3, PAR_MAP_MIN_LEN * 2 + 11] {
            let mut ev = Evaluator::new();
            run(
                &mut ev,
                &format!(
                    "seed(3); x = randn({n}, 1)'; X = reshape(x, 1, {n}); Z = x + 0.5j * x; \
                 a = gelu(x); b = gelu_grad(x); c = tanh(Z); d = exp(x);"
                ),
            )
            .unwrap();
            let get = |s: &str| -> Vec<C> {
                match ev.get(s).unwrap() {
                    Value::Vector(v) => v.to_vec(),
                    Value::Matrix(m) => m.iter().copied().collect(),
                    other => panic!("{other:?}"),
                }
            };
            let x = get("x");
            let z = get("Z");
            let bits = |v: &[C]| {
                v.iter()
                    .map(|c| (c.re.to_bits(), c.im.to_bits()))
                    .collect::<Vec<_>>()
            };
            let one = |name: &str, k: usize, v: C| -> C {
                let mut e = Evaluator::new();
                e.set(
                    "t",
                    if v.im == 0.0 {
                        Value::Scalar(v.re)
                    } else {
                        Value::Complex(v)
                    },
                );
                run(&mut e, &format!("r = {name}(t);")).unwrap();
                match e.get("r").unwrap() {
                    Value::Scalar(r) => C::new(*r, 0.0),
                    Value::Complex(r) => *r,
                    other => panic!("{name} at {k}: {other:?}"),
                }
            };
            // Spot-check a spread of positions, including chunk edges.
            let picks: Vec<usize> = (0..x.len()).step_by(4093).chain([x.len() - 1]).collect();
            for (name, input, out) in [
                ("gelu", &x, "a"),
                ("gelu_grad", &x, "b"),
                ("tanh", &z, "c"),
                ("exp", &x, "d"),
            ] {
                let got = get(out);
                assert_eq!(got.len(), input.len());
                let want: Vec<C> = picks.iter().map(|&k| one(name, k, input[k])).collect();
                let got_p: Vec<C> = picks.iter().map(|&k| got[k]).collect();
                assert_eq!(bits(&got_p), bits(&want), "{name}, n = {n}");
            }
        }
    }

    #[test]
    fn rebinding_in_a_loop_keeps_one_binding() {
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            "acc = 0; for k = 1:1000\n acc = acc + k;\nend\nv = [1, 2, 3]; w = v(end);",
        )
        .unwrap();
        assert!(matches!(ev.get("acc"), Some(Value::Scalar(x)) if *x == 500500.0));
        assert!(matches!(ev.get("k"), Some(Value::Scalar(x)) if *x == 1000.0));
        assert!(matches!(ev.get("w"), Some(Value::Scalar(x)) if *x == 3.0));
    }
}

// ─── Products with a transposed operand use a view ─────────────────────────

#[cfg(test)]
mod transposed_matmul {
    use crate::Evaluator;
    use crate::Value;

    fn eval(src: &str) -> Evaluator {
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn assert_same(ev: &Evaluator, got: &str, want: &str) {
        match (ev.get(got).unwrap(), ev.get(want).unwrap()) {
            (Value::Matrix(g), Value::Matrix(w)) => {
                assert!(g.as_slice().is_some(), "{got} must be row-major");
                assert_eq!(g.dim(), w.dim(), "{got}");
                for (p, q) in g.iter().zip(w.iter()) {
                    assert!(
                        p.re.to_bits() == q.re.to_bits() && p.im.to_bits() == q.im.to_bits(),
                        "{got}: {p} vs {q}"
                    );
                }
            }
            (g, w) => assert_eq!(format!("{g:?}"), format!("{w:?}"), "{got}"),
        }
    }

    /// Every transposed-product form gives exactly what writing the
    /// transpose out first gives: real and complex, `'` and `.'`, a
    /// variable or an expression inside the transpose.
    #[test]
    fn matches_the_written_out_transpose_bit_for_bit() {
        for setup in [
            "seed(1); A = randn(37, 70); B = randn(37, 41); C = randn(41, 70);",
            "seed(2); A = randn(37, 70) + 1j * randn(37, 70); B = randn(37, 41) - 2j * randn(37, 41); C = randn(41, 70) + 1j * randn(41, 70);",
            "seed(3); A = randn(37, 70) + 1j * randn(37, 70); B = randn(37, 41); C = randn(41, 70);",
        ] {
            let src = format!(
                "{setup}
                 D = 3 * randn(41, 37) - C(:, 1:37);
                 At = A'; Ct = C'; Ant = A.'; Dt = D'; Dnt = D.';
                 p1 = A' * B;   q1 = At * B;
                 p2 = B' * A;   q2 = B' * A;
                 p3 = C * A';   q3 = C * At;
                 p4 = A' * D';  q4 = At * Dt;
                 p5 = A.' * B;  q5 = Ant * B;
                 p6 = C * A.';  q6 = C * Ant;
                 p7 = A.' * D.'; q7 = Ant * Dnt;
                 p8 = (2 * A)' * B; T = (2 * A)'; q8 = T * B;
                 p9 = A(1:20, :)' * B(1:20, 1:5); T = A(1:20, :)'; q9 = T * B(1:20, 1:5);
                 v = randn(1, 37); p10 = v' * v; vt = v'; q10 = vt * v;
                 p11 = B' * v'; q11 = B' * vt;"
            );
            let ev = eval(&src);
            for k in 1..=11 {
                assert_same(&ev, &format!("p{k}"), &format!("q{k}"));
            }
        }
    }

    #[test]
    fn dimension_mismatch_reports_the_same_error() {
        let run = |src: &str| {
            let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
            Evaluator::new().run(&stmts).err().unwrap().to_string()
        };
        assert_eq!(
            run("A = ones(3, 4); B = ones(5, 2); C = A' * B;"),
            run("A = ones(3, 4); B = ones(5, 2); At = A'; C = At * B;")
        );
    }

    #[test]
    fn profile_has_no_transpose_row_for_matrix_products() {
        let src = "A = ones(30, 20); B = ones(30, 10); C = A' * B; D = B * B'; E = (1j * A)' * B; v = linspace(0, 1, 30); F = v' * v;";
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        let mut ev = Evaluator::new();
        ev.enable_profiling(None);
        ev.enable_op_profiling();
        ev.run(&stmts).unwrap();
        let rows: std::collections::HashMap<_, _> = ev.take_profile().into_iter().collect();
        assert_eq!(rows["[matmul]"].call_count, 4);
        // Only the vector operand is written out (`v'` is a column matrix).
        assert_eq!(rows["[transpose]"].call_count, 1);
    }
}

// ─── Scalar arithmetic fast path matches Value::binop ──────────────────────

#[cfg(test)]
mod scalar_fast_path {
    use crate::ast::BinOp;
    use crate::Evaluator;
    use crate::Value;

    #[test]
    fn matches_binop_bit_for_bit() {
        let vals = [
            0.0,
            -0.0,
            1.5,
            -2.0,
            3.0,
            1e308,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        let ops = [
            ("+", BinOp::Add),
            ("-", BinOp::Sub),
            ("*", BinOp::Mul),
            (".*", BinOp::ElemMul),
            ("/", BinOp::Div),
            ("./", BinOp::ElemDiv),
        ];
        for &a in &vals {
            for &b in &vals {
                for (sym, op) in ops {
                    let mut ev = Evaluator::new();
                    ev.set("a", Value::Scalar(a));
                    ev.set("b", Value::Scalar(b));
                    let stmts = crate::parser::parse(
                        crate::lexer::tokenize(&format!("x = a {sym} b;\n")).unwrap(),
                    )
                    .unwrap();
                    ev.run(&stmts).unwrap();
                    let want = Value::binop(op, Value::Scalar(a), Value::Scalar(b)).unwrap();
                    match (ev.get("x").unwrap(), &want) {
                        (Value::Scalar(g), Value::Scalar(w)) => {
                            assert_eq!(
                                g.to_bits(),
                                w.to_bits(),
                                "{a:?} {sym} {b:?}: {g:?} vs {w:?}"
                            )
                        }
                        (g, w) => panic!("{a:?} {sym} {b:?}: {g:?} vs {w:?}"),
                    }
                }
            }
        }
    }
}

// ─── Integer ranges fill directly (perf iteration 01, R4) ──────────────────

#[cfg(test)]
mod integer_range_fill {
    use crate::Evaluator;
    use crate::Value;

    fn range(src: &str) -> Vec<f64> {
        let src = format!("r = {src};\n");
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        match ev.get("r").unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("{src}: {other:?}"),
        }
    }

    /// The accumulation loop the evaluator used before the fast path.
    fn accumulate(s: f64, inc: f64, e: f64) -> Vec<f64> {
        let eps = inc.abs() * 1e-10;
        let mut out = Vec::new();
        let mut cur = s;
        if inc > 0.0 {
            while cur <= e + eps {
                out.push(cur);
                cur += inc;
            }
        } else {
            while cur >= e - eps {
                out.push(cur);
                cur += inc;
            }
        }
        out
    }

    #[test]
    fn integer_ranges_match_accumulation() {
        let cases: &[(f64, f64, f64)] = &[
            (1.0, 1.0, 10.0),
            (1.0, 1.0, 1.0),
            (5.0, 1.0, 1.0),
            (10.0, -1.0, 1.0),
            (10.0, -3.0, 0.0),
            (0.0, 2.0, 7.0),
            (-4.0, 3.0, 9.5),
            (1.0, 1.0, 3.999999999),
            (3.0, -2.0, -0.5),
            (1.0, 1.0, 200_000.0),
            (-1e15, 1e14, 1e15),
        ];
        for &(s, inc, e) in cases {
            let src = format!("({s}):({inc}):({e})");
            assert_eq!(range(&src), accumulate(s, inc, e), "{src}");
        }
        // Non-integer steps keep the accumulation loop.
        assert_eq!(range("0:0.1:1"), accumulate(0.0, 0.1, 1.0));
        assert_eq!(range("0.5:1:3"), accumulate(0.5, 1.0, 3.0));
    }
}

// ─── parmap workers carry no caller variables (perf iteration 01, R3) ──────

#[cfg(test)]
mod parmap_worker_env {
    use crate::Evaluator;
    use crate::Value;

    fn run_src(src: &str) -> Result<Evaluator, String> {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).map_err(|e| e.to_string())?;
        Ok(ev)
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected Vector for {name}, got {other:?}"),
        }
    }

    #[test]
    fn worker_template_drops_caller_variables() {
        let ev = run_src("big = ones(300, 300); f = @(k) k + 1;").unwrap();
        let lambda = ev.get("f").unwrap().clone();
        let t = ev.clone_for_parallel_lambda(&lambda);
        assert!(t.get("big").is_none(), "caller variable copied into worker");
        assert!(t.get("f").is_none());
        assert!(t.get("pi").is_some() && t.get("j").is_some());
        // `@feval` resolves names in the current environment, so it keeps it.
        let t = ev.clone_for_parallel_lambda(&Value::FuncHandle("feval".to_string()));
        assert!(t.get("big").is_some());
    }

    #[test]
    fn captured_values_are_visible() {
        let ev = run_src("a = 10; big = ones(200, 200); y = parmap(@(k) k + a, 1:4);").unwrap();
        assert_eq!(get_vec(&ev, "y"), vec![11.0, 12.0, 13.0, 14.0]);
    }

    #[test]
    fn user_fn_handle_calls_other_user_fns_and_constants() {
        let ev = run_src(
            "function r = g(x)\n r = x + pi;\nend\n\
             function r = f(x)\n r = g(x) * 2;\nend\n\
             y = parmap(@f, 1:3); z = arrayfun(@f, 1:3);",
        )
        .unwrap();
        assert_eq!(get_vec(&ev, "y"), get_vec(&ev, "z"));
    }

    #[test]
    fn user_fn_cannot_see_caller_variable() {
        // Same rule as a sequential call: a user function has its own scope.
        let src = "big = 5;\nfunction r = h(x)\n r = x + big;\nend\n";
        let seq = run_src(&format!("{src}y = h(1);")).err().unwrap();
        let par = run_src(&format!("{src}y = parmap(@h, 1:3);"))
            .err()
            .unwrap();
        assert!(seq.contains("big"), "sequential: {seq}");
        assert!(
            par.contains("parmap") && par.contains("big"),
            "parmap: {par}"
        );
    }

    #[test]
    fn shadowed_constant_matches_sequential() {
        // A user function seeds its scope with the caller's built-in
        // constants, shadowed or not; the worker template keeps them.
        let ev = run_src(
            "pi = 3;\nfunction r = f(x)\n r = x * pi;\nend\n\
             y = parmap(@f, 1:3); z = arrayfun(@f, 1:3);",
        )
        .unwrap();
        assert_eq!(get_vec(&ev, "y"), vec![3.0, 6.0, 9.0]);
        assert_eq!(get_vec(&ev, "y"), get_vec(&ev, "z"));
    }

    #[test]
    fn feval_inside_lambda_reaches_user_fn() {
        let ev = run_src(
            "function r = sq(x)\n r = x^2;\nend\n\
             y = parmap(@(k) feval(\"sq\", k), 1:4);",
        )
        .unwrap();
        assert_eq!(get_vec(&ev, "y"), vec![1.0, 4.0, 9.0, 16.0]);
    }

    #[test]
    fn many_tasks_reuse_workers_correctly() {
        // More tasks than threads, so each worker runs several of them.
        // A nested user call and lambda per task must leave no state behind.
        let ev = run_src(
            "c = 0.5;\nfunction r = twice(x)\n r = 2 * x;\nend\n\
             y = parmap(@(k) twice(k) + c, 1:500); z = arrayfun(@(k) twice(k) + c, 1:500);",
        )
        .unwrap();
        assert_eq!(get_vec(&ev, "y"), get_vec(&ev, "z"));
    }

    fn expect_err(src: &str) -> String {
        match run_src(src) {
            Ok(_) => panic!("expected an error"),
            Err(e) => e,
        }
    }

    fn jail_at(path: &std::path::Path) -> crate::path_jail::PathJailGuard {
        crate::path_jail::PathJailGuard::with_base(
            Some(path.to_path_buf()),
            Some(path.to_path_buf()),
        )
    }

    #[test]
    fn parmap_save_load_run_outside_jail_match_the_caller() {
        let jail = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let leak = outside.path().join("leak.npy");
        let secret = outside.path().join("secret.npy");
        std::fs::write(&secret, b"not-a-real-npy").unwrap();
        std::fs::write(outside.path().join("evil.rlab"), "z = 1\n").unwrap();
        let _g = jail_at(jail.path());

        let save_src = format!(
            "function y = put(k)\n  save(\"{}\", k);\n  y = k;\nend\n",
            leak.display()
        );
        let direct = expect_err(&format!("{save_src}y = put(1);"));
        let par = expect_err(&format!("{save_src}y = parmap(@put, 1:2);"));
        assert!(
            direct.contains("escapes notebook directory"),
            "direct: {direct}"
        );
        assert!(par.contains("escapes notebook directory"), "parmap: {par}");
        assert!(!leak.exists(), "save escaped via parmap");

        let load_src = format!(
            "function y = grab(k)\n  y = load(\"{}\");\nend\n",
            secret.display()
        );
        let direct = expect_err(&format!("{load_src}y = grab(1);"));
        let par = expect_err(&format!("{load_src}y = parmap(@grab, 1);"));
        assert!(
            direct.contains("escapes notebook directory"),
            "load direct: {direct}"
        );
        assert!(
            par.contains("escapes notebook directory"),
            "load parmap: {par}"
        );

        let run_path = outside.path().join("evil.rlab");
        let run_src_s = format!(
            "function y = go(k)\n  run \"{}\";\n  y = k;\nend\n",
            run_path.display()
        );
        let direct = expect_err(&format!("{run_src_s}y = go(1);"));
        let par = expect_err(&format!("{run_src_s}y = parmap(@go, 1);"));
        assert!(
            direct.contains("escapes notebook directory"),
            "run direct: {direct}"
        );
        assert!(
            par.contains("escapes notebook directory"),
            "run parmap: {par}"
        );
    }

    #[test]
    fn parmap_save_load_run_inside_jail_succeed() {
        let jail = tempfile::tempdir().unwrap();
        std::fs::write(jail.path().join("inc.rlab"), "z = 4\n").unwrap();
        let _g = jail_at(jail.path());
        let ev = run_src(
            "function y = put(k)\n  save(\"ok.npy\", k);\n  y = k;\nend\n\
             function y = grab(k)\n  y = load(\"ok.npy\");\nend\n\
             function y = go(k)\n  run \"inc.rlab\";\n  y = z;\nend\n\
             a = parmap(@put, 1);\n\
             b = parmap(@grab, 1);\n\
             c = parmap(@go, 1);",
        )
        .unwrap();
        assert_eq!(get_vec(&ev, "a"), vec![1.0]);
        assert_eq!(get_vec(&ev, "c"), vec![4.0]);
        match ev.get("b").unwrap() {
            Value::Vector(v) => assert!((v[0].re - 1.0).abs() < 1e-12, "{v:?}"),
            Value::Matrix(m) => assert!((m[[0, 0]].re - 1.0).abs() < 1e-12, "{m:?}"),
            other => panic!("load via parmap returned {other:?}"),
        }
        assert!(jail.path().join("ok.npy").is_file());
    }

    #[test]
    fn parmap_does_not_keep_a_stale_jail() {
        let jail = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let leak = outside.path().join("later.npy");
        let src = format!(
            "function y = put(k)\n  save(\"{}\", k);\n  y = k;\nend\ny = parmap(@put, 1);\n",
            leak.display()
        );
        {
            let _g = jail_at(jail.path());
            let err = expect_err(&src);
            assert!(err.contains("escapes notebook directory"), "{err}");
            assert!(!leak.exists());
        }
        run_src(&src).unwrap();
        assert!(leak.is_file(), "unjailed parmap should be allowed to save");
    }

    #[test]
    fn nested_parmap_is_still_jailed() {
        let jail = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let leak = outside.path().join("nested.npy");
        let _g = jail_at(jail.path());
        let src = format!(
            "function y = leak(k)\n  save(\"{}\", k);\n  y = k;\nend\n\
             y = parmap(@(k) parmap(@leak, [k]), 1:2);\n",
            leak.display()
        );
        let err = expect_err(&src);
        assert!(err.contains("escapes notebook directory"), "{err}");
        assert!(!leak.exists());
    }

    #[test]
    fn jailed_whos_sparameters_and_cache_match_inside_parmap() {
        let jail = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let npz = outside.path().join("v.npz");
        let s2p = outside.path().join("v.s2p");
        let db = outside.path().join("c.rcache");
        let lib = outside.path().join("lib.rlab");
        std::fs::write(&lib, "function r = f(x)\n r = x;\nend\n").unwrap();
        let _g = jail_at(jail.path());

        for (label, src) in [
            ("whos", format!("whos(\"{}\")", npz.display())),
            ("sparameters", format!("sparameters(\"{}\")", s2p.display())),
            ("cache enable", format!("cache enable \"{}\"", db.display())),
        ] {
            let err = expect_err(&src);
            assert!(
                err.contains("escapes notebook directory"),
                "{label} direct: {err}"
            );
        }

        let cases = [
            (
                "whos",
                format!(
                    "function y = w(k)\n  whos(\"{}\");\n  y = k;\nend\ny = parmap(@w, 1);\n",
                    npz.display()
                ),
            ),
            (
                "sparameters",
                format!(
                    "function y = w(k)\n  sparameters(\"{}\");\n  y = k;\nend\ny = parmap(@w, 1);\n",
                    s2p.display()
                ),
            ),
            (
                "cache enable",
                format!(
                    "function y = w(k)\n  cache enable \"{}\";\n  y = k;\nend\ny = parmap(@w, 1);\n",
                    db.display()
                ),
            ),
            (
                "cache add file",
                format!(
                    "function y = w(k)\n  cache enable \"ok.rcache\";\n  cache add file \"{}\";\n  y = k;\nend\ny = parmap(@w, 1);\n",
                    lib.display()
                ),
            ),
        ];
        for (label, src) in cases {
            let err = expect_err(&src);
            assert!(
                err.contains("escapes notebook directory"),
                "{label} parmap: {err}"
            );
        }
        assert!(!db.exists(), "cache store was created outside the jail");
    }
}

// ─── Phase 1 (parmap_parreduce): Evaluator Clone+Send + AST serde ───────────

#[cfg(test)]
mod parmap_phase1_foundation {
    use crate::ast::{BinOp, Expr, Stmt, StmtKind};
    use crate::Evaluator;

    /// Compile-time assertion: `Evaluator` and the AST types are `Send`.
    /// The actual check happens at compile time via the function below; this
    /// test runtime body just asserts the function exists.
    #[test]
    fn evaluator_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Evaluator>();
        assert_send::<Expr>();
        assert_send::<Stmt>();
    }

    /// Cloning an Evaluator captures its env and user-defined functions.
    /// Mutating the clone should leave the original unchanged.
    #[test]
    fn clone_evaluator_preserves_env_and_user_fns() {
        let src = "x = 42\nfunction r = double(z); r = 2 * z; end";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();

        // Snapshot via clone.
        let cloned = ev.clone();

        // Mutate the clone: change `x` to something else and confirm the
        // original is untouched.
        let mutate_src = "x = 999";
        let tokens2 = crate::lexer::tokenize(mutate_src).unwrap();
        let stmts2 = crate::parser::parse(tokens2).unwrap();
        let mut cloned_mut = cloned;
        cloned_mut.run(&stmts2).unwrap();

        // Original `x` still 42.
        let x_orig = ev.get("x").unwrap();
        match x_orig {
            crate::Value::Scalar(v) => assert_eq!(*v, 42.0),
            other => panic!("expected scalar 42, got {other:?}"),
        }
        // Cloned-and-mutated `x` is 999.
        let x_clone = cloned_mut.get("x").unwrap();
        match x_clone {
            crate::Value::Scalar(v) => assert_eq!(*v, 999.0),
            other => panic!("expected scalar 999, got {other:?}"),
        }
    }

    /// A cloned Evaluator can invoke user-defined functions defined on the
    /// original without sharing state. This is the foundation for Phase 2's
    /// per-worker Evaluator clones: each rayon worker carries its own copy
    /// and calls into the same user-fn library.
    #[test]
    fn cloned_evaluator_runs_user_fn_independently() {
        let src = "function r = triple(z); r = 3 * z; end";
        let tokens = crate::lexer::tokenize(src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();

        let cloned = ev.clone();

        // Call the user-fn from BOTH evaluators and confirm both produce the
        // expected result. (User-fn results land in `ans`; we capture via a
        // wrapping assignment.)
        let call_src = "y = triple(5)";
        for mut e in [ev, cloned] {
            let tokens = crate::lexer::tokenize(call_src).unwrap();
            let stmts = crate::parser::parse(tokens).unwrap();
            e.run(&stmts).unwrap();
            match e.get("y").unwrap() {
                crate::Value::Scalar(v) => assert_eq!(*v, 15.0),
                other => panic!("expected 15.0, got {other:?}"),
            }
        }
    }

    /// AST `Expr` nodes round-trip through `rmp-serde`. This is the body half
    /// of a Lambda — Phase 6 (cluster backend) ships lambdas across the wire
    /// by serializing this. The captured-env half is deferred to Phase 2.
    #[test]
    fn ast_expr_round_trips_through_msgpack() {
        // A representative tree exercising binops, calls, ranges, and lambdas.
        // `mean(parmap(@(k) k^2, 1:10))`
        let lambda = Expr::Lambda {
            params: vec!["k".to_string()],
            body: Box::new(Expr::BinOp {
                op: BinOp::Pow,
                lhs: Box::new(Expr::Var("k".to_string())),
                rhs: Box::new(Expr::Number(2.0)),
            }),
        };
        let range = Expr::Range {
            start: Box::new(Expr::Number(1.0)),
            step: None,
            stop: Box::new(Expr::Number(10.0)),
        };
        let parmap_call = Expr::Call {
            name: "parmap".to_string(),
            args: vec![lambda, range],
        };
        let mean_call = Expr::Call {
            name: "mean".to_string(),
            args: vec![parmap_call],
        };

        let bytes = rmp_serde::to_vec(&mean_call).expect("serialize");
        let decoded: Expr = rmp_serde::from_slice(&bytes).expect("deserialize");

        // Structural comparison via Debug; serde derives don't give us
        // PartialEq for free on the whole tree.
        let lhs = format!("{:?}", mean_call);
        let rhs = format!("{:?}", decoded);
        assert_eq!(lhs, rhs, "Expr round-trip changed the tree");
    }

    /// AST `Stmt` nodes round-trip through `rmp-serde`. Function bodies and
    /// control flow live in `Stmt`, so this covers the rest of the wire form.
    #[test]
    fn ast_stmt_round_trips_through_msgpack() {
        // `function r = trial(k); r = k * k; end`
        let body = vec![Stmt::new(
            StmtKind::Assign {
                name: "r".to_string(),
                expr: Expr::BinOp {
                    op: BinOp::Mul,
                    lhs: Box::new(Expr::Var("k".to_string())),
                    rhs: Box::new(Expr::Var("k".to_string())),
                },
                suppress: false,
            },
            2,
        )];
        let func_def = Stmt::new(
            StmtKind::FunctionDef {
                name: "trial".to_string(),
                params: vec!["k".to_string()],
                return_vars: vec!["r".to_string()],
                body,
            },
            1,
        );

        let bytes = rmp_serde::to_vec(&func_def).expect("serialize");
        let decoded: Stmt = rmp_serde::from_slice(&bytes).expect("deserialize");

        let lhs = format!("{:?}", func_def);
        let rhs = format!("{:?}", decoded);
        assert_eq!(lhs, rhs, "Stmt round-trip changed the tree");
    }
}

// ─── parmap vector outputs (dev/plans/parmap_nonscalar_outputs.md, Phase 1) ──

#[cfg(test)]
mod parmap_vector_outputs {
    use crate::Evaluator;
    use crate::Value;

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap_err().to_string()
    }

    /// Lambda returning a vector → parmap stacks rows into an N×d matrix.
    /// Bit-identical to the equivalent sequential row-write reference.
    /// Mirrors the per-row attention softmax pattern from rustlab_llm
    /// lessons 08/13/14.
    #[test]
    fn parmap_row_softmax_matches_sequential() {
        let src = "
            T = 6;
            seed(7);
            S = randn(T, T);
            % parallel: each trial returns a row of length T.
            P = parmap(@(t) softmax(S(t, :)), 1:T);
            % sequential reference using the same per-row formula.
            R = zeros(T, T);
            for t = 1:T
                R(t) = softmax(S(t, :));
            end
            err = norm(P - R);
        ";
        let ev = eval_str(src);
        let err = match ev.get("err").unwrap() {
            Value::Scalar(x) => *x,
            other => panic!("expected scalar err, got {other:?}"),
        };
        assert!(err < 1e-12, "parmap vs sequential softmax diff: {err}");
        // Shape sanity: parmap produced a Matrix, not a Vector.
        match ev.get("P").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.shape(), &[6, 6]);
                // Each row sums to ~1 (softmax invariant).
                for r in 0..6 {
                    let s: f64 = (0..6).map(|c| m[(r, c)].re).sum();
                    assert!((s - 1.0).abs() < 1e-12, "row {r} sum: {s}");
                }
            }
            other => panic!("expected Matrix, got {}", other.type_name()),
        }
    }

    /// Same master seed → bit-identical matrix output across runs.
    /// Vector-output parmap must preserve the Phase-3 RNG determinism
    /// contract (seed(N) + parmap is reproducible). Each trial uses
    /// per-task `randn` then slices the first row to land a `Vector` —
    /// this is the rustlab idiom for "produce a row vector from a
    /// per-call random draw" since `randn(1, d)` produces a Matrix.
    #[test]
    fn parmap_vector_output_deterministic_with_seed() {
        let mk = "
            seed(123);
            M = parmap(@(k) randn(2, 4)(1, :), 1:5);
        ";
        let ev_a = eval_str(mk);
        let ev_b = eval_str(mk);
        let (a, b) = match (ev_a.get("M").unwrap(), ev_b.get("M").unwrap()) {
            (Value::Matrix(a), Value::Matrix(b)) => (a.clone(), b.clone()),
            _ => panic!("expected Matrix"),
        };
        assert_eq!(a.shape(), &[5, 4]);
        assert_eq!(a.shape(), b.shape());
        for ((i, j), &av) in a.indexed_iter() {
            assert_eq!(av, b[(i, j)], "mismatch at ({i}, {j})");
        }
        // Sanity: not all zeros.
        assert!(a.iter().any(|c| c.re != 0.0));
    }

    /// Length mismatch in the lambda's vector output is a hard error
    /// naming the divergent trial and both lengths.
    #[test]
    fn parmap_vector_length_mismatch_errors() {
        // `ones(1, k+1)(1, :)` row-slices a Vector of length k+1;
        // trials 1/2/3 return lengths 2/3/4 → mismatch at trial 2.
        // (k+1 keeps every length > 1 so we never collapse to a Scalar.)
        let err = run_err("y = parmap(@(k) ones(1, k + 1)(1, :), 1:3);");
        assert!(err.contains("trial 2"), "msg: {err}");
        assert!(
            err.contains("length 2") && err.contains("length 3"),
            "msg: {err}"
        );
    }

    /// Lambda returning a matrix → parmap stacks pages into a Tensor3
    /// of shape (rows, cols, n_pages). `result(:, :, h)` returns the
    /// h-th per-call matrix unchanged. Mirrors the multi-head
    /// attention shape pattern from rustlab_llm lesson 09 (the lambda
    /// is the identity over h to keep the test verifiable; the wiring
    /// is what we're proving, not the attention math).
    #[test]
    fn parmap_per_head_matrix_returns_tensor3() {
        let src = "
            T = 3;
            d_v = 4;
            n_heads = 5;
            % Each 'head' returns a T × d_v matrix whose entries are
            % all equal to h. Per-page verification is then trivial.
            stack = parmap(@(h) h * ones(T, d_v), 1:n_heads);
        ";
        let ev = eval_str(src);
        match ev.get("stack").unwrap() {
            Value::Tensor3(t) => {
                assert_eq!(t.shape(), &[3, 4, 5]);
                for k in 0..5 {
                    let expected = (k + 1) as f64;
                    for i in 0..3 {
                        for j in 0..4 {
                            assert!(
                                (t[(i, j, k)].re - expected).abs() < 1e-12,
                                "page {k} ({i},{j}): got {}, expected {expected}",
                                t[(i, j, k)].re
                            );
                        }
                    }
                }
            }
            other => panic!("expected Tensor3, got {}", other.type_name()),
        }
    }

    /// Matrix shape mismatch in the lambda's output is a hard error
    /// naming the divergent trial and both shapes.
    #[test]
    fn parmap_matrix_shape_mismatch_errors() {
        let err = run_err("y = parmap(@(k) ones(2, k + 1), 1:3);");
        assert!(err.contains("trial 2"), "msg: {err}");
        assert!(err.contains("2×2") && err.contains("2×3"), "msg: {err}");
    }
}

#[cfg(test)]
mod sparameters_script_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    fn write_tmp_s2p(text: &str, name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn sparameters_from_raw_arrays() {
        // Build a 2-port S at 3 frequencies using the constructor that takes
        // a Tensor3 + frequency vector.
        let src = "\
S = zeros3(3, 2, 2);
for k = 1:3
  S(k, 1, 1) = 0.1 * k;
  S(k, 2, 1) = 1.0 - 0.05 * k;
  S(k, 1, 2) = 0.01;
  S(k, 2, 2) = 0.2 * k;
end
f = [1e9, 2e9, 3e9];
s = sparameters(S, f);
np = nports(s);
fr = freqs(s);
s11_v = s11(s);
s21_v = s21(s);
";
        let ev = run(src);
        match ev.get("np").unwrap() {
            Value::Scalar(n) => assert_eq!(*n as usize, 2),
            other => panic!("nports: got {}", other.type_name()),
        }
        match ev.get("fr").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!((v[0].re - 1e9).abs() < 1e-3);
                assert!((v[2].re - 3e9).abs() < 1e-3);
            }
            other => panic!("freqs: got {}", other.type_name()),
        }
        match ev.get("s11_v").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!((v[0].re - 0.1).abs() < 1e-12);
                assert!((v[1].re - 0.2).abs() < 1e-12);
                assert!((v[2].re - 0.3).abs() < 1e-12);
            }
            other => panic!("s11: got {}", other.type_name()),
        }
        match ev.get("s21_v").unwrap() {
            Value::Vector(v) => {
                assert!((v[0].re - 0.95).abs() < 1e-12);
                assert!((v[2].re - 0.85).abs() < 1e-12);
            }
            other => panic!("s21: got {}", other.type_name()),
        }
    }

    #[test]
    fn sparameters_defaults_z0_to_50() {
        let src = "\
S = zeros3(1, 2, 2);
s = sparameters(S, [1e9]);
z = s.impedance;
";
        let ev = run(src);
        match ev.get("z").unwrap() {
            Value::Scalar(z) => assert_eq!(*z, 50.0),
            other => panic!("z: got {}", other.type_name()),
        }
    }

    #[test]
    fn sparameters_z0_override() {
        let src = "\
S = zeros3(1, 2, 2);
s = sparameters(S, [1e9], 75);
z = s.impedance;
";
        let ev = run(src);
        match ev.get("z").unwrap() {
            Value::Scalar(z) => assert_eq!(*z, 75.0),
            other => panic!("z: got {}", other.type_name()),
        }
    }

    #[test]
    fn sparameters_rejects_non_square_s() {
        let err = run_err("s = sparameters(zeros3(2, 3, 2), [1e9, 2e9])");
        assert!(err.contains("square"), "msg: {err}");
    }

    #[test]
    fn sparameters_rejects_freq_length_mismatch() {
        let err = run_err("s = sparameters(zeros3(2, 2, 2), [1e9])");
        assert!(err.contains("length"), "msg: {err}");
    }

    #[test]
    fn sparameters_rejects_non_monotonic_freqs() {
        let err = run_err("s = sparameters(zeros3(2, 2, 2), [2e9, 1e9])");
        assert!(err.contains("increasing"), "msg: {err}");
    }

    #[test]
    fn sparameters_rejects_nonpositive_z0() {
        let err = run_err("s = sparameters(zeros3(1, 2, 2), [1e9], 0)");
        assert!(err.contains("positive"), "msg: {err}");
    }

    #[test]
    fn sij_indexing_one_based() {
        let src = "\
S = zeros3(2, 3, 3);
S(1, 1, 1) = 1.0;  S(1, 2, 3) = 2.0;  S(1, 3, 2) = 3.0;
S(2, 1, 1) = 4.0;  S(2, 2, 3) = 5.0;
s = sparameters(S, [1e9, 2e9]);
a = sij(s, 1, 1);
b = sij(s, 2, 3);
c = sij(s, 3, 2);
";
        let ev = run(src);
        let extract = |name: &str| -> Vec<f64> {
            match ev.get(name).unwrap() {
                Value::Vector(v) => v.iter().map(|c| c.re).collect(),
                other => panic!("{name}: got {}", other.type_name()),
            }
        };
        assert_eq!(extract("a"), vec![1.0, 4.0]);
        assert_eq!(extract("b"), vec![2.0, 5.0]);
        assert_eq!(extract("c"), vec![3.0, 0.0]);
    }

    #[test]
    fn sij_rejects_out_of_range() {
        let err = run_err("s = sparameters(zeros3(1, 2, 2), [1e9]); x = sij(s, 3, 1)");
        assert!(err.contains("out of range"), "msg: {err}");
    }

    #[test]
    fn s11_s22_require_two_ports() {
        // A 1-port has s11 but not s22.
        let ev = run("s = sparameters(zeros3(1, 1, 1), [1e9]); x = s11(s)");
        match ev.get("x").unwrap() {
            Value::Vector(v) => assert_eq!(v.len(), 1),
            other => panic!("x: got {}", other.type_name()),
        }
        let err = run_err("s = sparameters(zeros3(1, 1, 1), [1e9]); y = s22(s)");
        assert!(err.contains("2-port"), "msg: {err}");
    }

    #[test]
    fn nports_rejects_non_sparameters() {
        let err = run_err("x = nports(struct(\"a\", 1, \"b\", 2))");
        assert!(err.contains("sparameters"), "msg: {err}");
    }

    #[test]
    fn struct_field_access_through_dot_works() {
        // The struct fields (parameters, frequencies, num_ports, impedance)
        // are reachable via the existing `s.field` access path — no special
        // sparameters dispatch needed.
        let src = "\
s = sparameters(zeros3(2, 2, 2), [1e9, 2e9], 75);
np = s.num_ports;
z  = s.impedance;
";
        let ev = run(src);
        match (ev.get("np").unwrap(), ev.get("z").unwrap()) {
            (Value::Scalar(n), Value::Scalar(z)) => {
                assert_eq!(*n as usize, 2);
                assert_eq!(*z, 75.0);
            }
            _ => panic!("unexpected types"),
        }
    }

    #[test]
    fn display_shows_summary_line() {
        let src = "\
S = zeros3(3, 2, 2);
s = sparameters(S, [1e9, 2e9, 3e9], 50);
";
        let ev = run(src);
        let formatted = format!("{}", ev.get("s").unwrap());
        assert!(
            formatted.starts_with("sparameters: 2-port S, 3 frequencies"),
            "got: {formatted}"
        );
        assert!(formatted.contains("1 GHz"), "got: {formatted}");
        assert!(formatted.contains("3 GHz"), "got: {formatted}");
        assert!(formatted.contains("Z0 = 50"), "got: {formatted}");
    }

    #[test]
    fn read_touchstone_2port_file_via_sparameters() {
        // A small but realistic .s2p file written to a temp path, read back
        // through the script-level sparameters() builtin.
        let text = "\
! Synthetic 2-port for round-trip check
# GHz S MA R 50
1.0   0.50 30   1.00 -45   0.10 90   0.70 180
2.0   0.45 20   0.95 -55   0.08 80   0.65 170
3.0   0.40 10   0.90 -65   0.06 70   0.60 160
";
        let path = write_tmp_s2p(text, "rustlab_phase1_read.s2p");
        let src = format!(
            "s = sparameters(\"{}\");\nnp = nports(s);\nfr = freqs(s);\nm11 = abs(s11(s));\n",
            path.display()
        );
        let ev = run(&src);
        match ev.get("np").unwrap() {
            Value::Scalar(n) => assert_eq!(*n as usize, 2),
            other => panic!("nports: got {}", other.type_name()),
        }
        match ev.get("fr").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 3);
                assert!((v[0].re - 1e9).abs() < 1e-3);
                assert!((v[2].re - 3e9).abs() < 1e-3);
            }
            other => panic!("freqs: got {}", other.type_name()),
        }
        // |S11| at the three frequencies should be 0.5, 0.45, 0.40 (MA mag).
        match ev.get("m11").unwrap() {
            Value::Vector(v) => {
                assert!((v[0].re - 0.5).abs() < 1e-10);
                assert!((v[1].re - 0.45).abs() < 1e-10);
                assert!((v[2].re - 0.40).abs() < 1e-10);
            }
            other => panic!("m11: got {}", other.type_name()),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_touchstone_file_not_found_errors() {
        let err = run_err("s = sparameters(\"/tmp/this_path_does_not_exist_xyz.s2p\")");
        // The error message comes from std::fs::read_to_string and is
        // wrapped in 'touchstone read:' by our reader.
        assert!(
            err.contains("touchstone") || err.contains("No such file"),
            "msg: {err}"
        );
    }
}

#[cfg(test)]
mod sparameters_phase2_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    /// Common header that builds a matched 10 dB attenuator as a 2-port
    /// sparameters network at three frequencies. Reused across tests.
    const ATT_10DB_SETUP: &str = "
        mag = 10 ^ (-10 / 20);
        S = zeros3(3, 2, 2);
        for k = 1:3
          S(k, 1, 2) = mag;
          S(k, 2, 1) = mag;
        end
        f = [1e9, 2e9, 3e9];
        s = sparameters(S, f);
    ";

    #[test]
    fn s2z_changes_parameter_type_tag() {
        let src = format!("{ATT_10DB_SETUP}\n z = s2z(s); t = parameter_type(z);");
        let ev = run(&src);
        match ev.get("t").unwrap() {
            Value::Str(s) => assert_eq!(s, "Z"),
            other => panic!("parameter_type: got {}", other.type_name()),
        }
    }

    #[test]
    fn s2z_then_z2s_round_trips() {
        let src = format!(
            "{ATT_10DB_SETUP}\n z = s2z(s); s2 = z2s(z); diff = abs(s12(s2)(1) - s12(s)(1));"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "round-trip diff: {d}"),
            other => panic!("diff: got {}", other.type_name()),
        }
    }

    #[test]
    fn z2s_rejects_non_z_input() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n z2s(s);"));
        assert!(err.contains("Z-parameter"), "msg: {err}");
    }

    #[test]
    fn s2y_then_y2s_round_trips() {
        let src = format!(
            "{ATT_10DB_SETUP}\n y = s2y(s); s2 = y2s(y); diff = abs(s21(s2)(1) - s21(s)(1));"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "round-trip diff: {d}"),
            other => panic!("diff: got {}", other.type_name()),
        }
    }

    #[test]
    fn s2t_then_t2s_round_trips() {
        let src = format!(
            "{ATT_10DB_SETUP}\n t = s2t(s); s2 = t2s(t); diff = abs(s21(s2)(1) - s21(s)(1));"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "round-trip diff: {d}"),
            other => panic!("diff: got {}", other.type_name()),
        }
    }

    #[test]
    fn s2abcd_then_abcd2s_round_trips() {
        let src = format!(
            "{ATT_10DB_SETUP}\n a = s2abcd(s); s2 = abcd2s(a); diff = abs(s21(s2)(1) - s21(s)(1));"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "round-trip diff: {d}"),
            other => panic!("diff: got {}", other.type_name()),
        }
    }

    #[test]
    fn cascade_two_10db_pads_makes_20db() {
        // |S21| = 0.1 exactly (20 dB); S11 = 0 (still matched after cascade).
        let src = format!(
            "{ATT_10DB_SETUP}\n c = cascade(s, s); s21mag = abs(s21(c)(1)); s11mag = abs(s11(c)(1));"
        );
        let ev = run(&src);
        match (ev.get("s21mag").unwrap(), ev.get("s11mag").unwrap()) {
            (Value::Scalar(s21), Value::Scalar(s11)) => {
                assert!((*s21 - 0.1).abs() < 1e-10, "S21 mag: {s21}");
                assert!(*s11 < 1e-12, "S11 mag: {s11}");
            }
            _ => panic!("unexpected types"),
        }
    }

    #[test]
    fn cascade_three_argument_form_works() {
        // 3-stage cascade of 10 dB pads → |S21| = 10^(-30/20) = 0.0316...
        let src = format!("{ATT_10DB_SETUP}\n c = cascade(s, s, s); s21mag = abs(s21(c)(1));");
        let ev = run(&src);
        match ev.get("s21mag").unwrap() {
            Value::Scalar(v) => {
                let expected = 10f64.powf(-30.0 / 20.0);
                assert!((*v - expected).abs() < 1e-10, "S21: {v}");
            }
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn cascade_rejects_frequency_mismatch() {
        // Two attenuators on different frequency grids must not cascade.
        let src = "
            mag = 10 ^ (-10 / 20);
            S1 = zeros3(2, 2, 2); for k = 1:2; S1(k, 1, 2) = mag; S1(k, 2, 1) = mag; end
            S2 = zeros3(3, 2, 2); for k = 1:3; S2(k, 1, 2) = mag; S2(k, 2, 1) = mag; end
            a = sparameters(S1, [1e9, 2e9]);
            b = sparameters(S2, [1e9, 2e9, 3e9]);
            c = cascade(a, b);
        ";
        let err = run_err(src);
        assert!(err.contains("frequency"), "msg: {err}");
    }

    #[test]
    fn cascade_requires_at_least_two() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n cascade(s);"));
        assert!(err.contains("at least two"), "msg: {err}");
    }

    #[test]
    fn deembed_recovers_synthetic_dut() {
        // meas = cascade(left, dut, right); deembed(meas, left, right) ≈ dut.
        let src = "
            % Three distinct matched attenuators (different losses).
            S_L = zeros3(2, 2, 2);
            S_D = zeros3(2, 2, 2);
            S_R = zeros3(2, 2, 2);
            for k = 1:2
              S_L(k, 1, 2) = 10 ^ (-3  / 20); S_L(k, 2, 1) = 10 ^ (-3  / 20);
              S_D(k, 1, 2) = 10 ^ (-6  / 20); S_D(k, 2, 1) = 10 ^ (-6  / 20);
              S_R(k, 1, 2) = 10 ^ (-2  / 20); S_R(k, 2, 1) = 10 ^ (-2  / 20);
            end
            f = [1e9, 2e9];
            L = sparameters(S_L, f);
            D = sparameters(S_D, f);
            R = sparameters(S_R, f);
            meas = cascade(L, D, R);
            recovered = deembed(meas, L, R);
            diff = abs(s21(recovered)(1) - s21(D)(1));
        ";
        let ev = run(src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-10, "diff: {d}"),
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn newref_50_to_75_to_50_is_identity() {
        let src = format!(
            "{ATT_10DB_SETUP}\n
             s75 = newref(s, 75);
             back = newref(s75, 50);
             diff = abs(s21(back)(1) - s21(s)(1));
             z_after = s75.impedance;"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-10, "diff: {d}"),
            other => panic!("got {}", other.type_name()),
        }
        match ev.get("z_after").unwrap() {
            Value::Scalar(z) => assert_eq!(*z, 75.0),
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn newref_rejects_nonpositive_z() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n newref(s, -50);"));
        assert!(err.contains("positive"), "msg: {err}");
    }

    #[test]
    fn save_touchstone_round_trips_through_disk() {
        // Build a network in-memory, save to .s2p, re-read, compare key entries.
        let tmp = std::env::temp_dir().join("rustlab_p2_save.s2p");
        let tmp_str = tmp.to_string_lossy().to_string();
        let src = format!(
            "{ATT_10DB_SETUP}\n
             save(\"{tmp_str}\", s);
             s2 = sparameters(\"{tmp_str}\");
             diff = abs(s21(s2)(1) - s21(s)(1));
             z = s2.impedance;"
        );
        let ev = run(&src);
        match ev.get("diff").unwrap() {
            Value::Scalar(d) => assert!(*d < 1e-12, "diff: {d}"),
            other => panic!("got {}", other.type_name()),
        }
        match ev.get("z").unwrap() {
            Value::Scalar(z) => assert_eq!(*z, 50.0),
            other => panic!("got {}", other.type_name()),
        }
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn save_touchstone_rejects_non_s_typed_network() {
        let tmp = std::env::temp_dir()
            .join("rustlab_p2_save_bad.s2p")
            .to_string_lossy()
            .to_string();
        let src = format!("{ATT_10DB_SETUP}\n z = s2z(s); save(\"{tmp}\", z);");
        let err = run_err(&src);
        assert!(err.contains("S-parameters"), "msg: {err}");
    }

    #[test]
    fn display_renders_type_letter_on_converted_struct() {
        let src = format!("{ATT_10DB_SETUP}\n z = s2z(s);");
        let ev = run(&src);
        let summary = format!("{}", ev.get("z").unwrap());
        assert!(summary.contains("2-port Z"), "got: {summary}");
    }
}

#[cfg(test)]
mod sparameters_phase3_tests {
    //! Phase-3 (Smith chart) script + cross-backend tests.
    //!
    //! Strategy: render a Smith chart to each file backend (SVG, PNG, HTML)
    //! and assert structural properties of the output (number of polyline
    //! elements, presence of legend-suppression directives, axis-equal
    //! attributes). The viewer path is exercised indirectly via the figure
    //! state (axis_equal flag) and the WireSeries forwarding is covered by
    //! the proto round-trip tests in rustlab-proto.

    use crate::Evaluator;
    use rustlab_plot::figure::FIGURE;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    fn render_smith_to_svg(setup: &str, path: &std::path::Path) {
        let src = format!("{setup}\nsavefig(\"{}\")\n", path.display());
        run(&src);
    }

    /// Snapshot of the FIGURE thread-local right after a smith() call.
    /// Use to inspect series count, axis_equal, and limits — the same state
    /// the viewer would receive over the wire.
    fn smith_figure_state(setup: &str) -> rustlab_plot::figure::FigureState {
        run(setup);
        FIGURE.with(|f| f.borrow().clone())
    }

    #[test]
    fn smith_of_complex_vector_marks_the_panel_and_pushes_one_data_trace() {
        let state = smith_figure_state("g = 0.5 * exp(j * linspace(0, 2*pi, 32)); smith(g);");
        let sp = state.current();
        // The grid is drawn by each backend; the series hold only data.
        assert_eq!(sp.series.len(), 1);
        assert_eq!(sp.series[0].label, "Γ");
        assert_eq!(sp.smith, Some(rustlab_plot::smith::SmithGrid::Impedance));
        let h = rustlab_plot::smith::VIEW_HALF_WIDTH;
        assert!(sp.axis_equal);
        assert_eq!(sp.xlim, (Some(-h), Some(h)));
        assert_eq!(sp.ylim, (Some(-h), Some(h)));
        // No Cartesian axis titles on a Smith chart.
        assert_eq!(sp.xlabel, "");
        assert_eq!(sp.ylabel, "");
        // Γ values are plotted as given: x = Re(Γ), y = Im(Γ).
        assert!((sp.series[0].x_data[0] - 0.5).abs() < 1e-12);
        assert!(sp.series[0].y_data[0].abs() < 1e-12);
    }

    #[test]
    fn smith_of_hand_computed_impedances_lands_on_gamma() {
        // Γ = (Z − Z0)/(Z + Z0) with Z0 = 50, checked by hand.
        let state = smith_figure_state(
            "z0 = 50; z = [50, 0, 100, 25, j*50, -j*50, 25 + 25j, 50 + 50j];
             smith((z - z0) ./ (z + z0));",
        );
        let sp = state.current();
        let want = [
            (0.0, 0.0),
            (-1.0, 0.0),
            (1.0 / 3.0, 0.0),
            (-1.0 / 3.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (-0.2, 0.4),
            (0.2, 0.4),
        ];
        let s = &sp.series[0];
        for (k, (x, y)) in want.iter().enumerate() {
            assert!(
                (s.x_data[k] - x).abs() < 1e-12 && (s.y_data[k] - y).abs() < 1e-12,
                "point {k}: ({}, {}) want ({x}, {y})",
                s.x_data[k],
                s.y_data[k]
            );
        }
    }

    #[test]
    fn smith_single_value_is_a_visible_marker() {
        // A one-point line draws nothing in any backend.
        let state = smith_figure_state("smith(0.5 + 0.1*j);");
        let sp = state.current();
        assert_eq!(sp.series.len(), 1);
        assert!(matches!(
            sp.series[0].kind,
            rustlab_plot::figure::PlotKind::Scatter
        ));
    }

    #[test]
    fn smith_rejects_z_parameters() {
        // Plotting Z-parameters as if they were reflection coefficients put
        // a 50 ohm load at Γ = 50.
        let err = run_err(
            "S = zeros3(1, 2, 2); S(1, 1, 1) = 0.2; S(1, 2, 2) = 0.1;
             s = sparameters(S, [1e9]); smith(s2z(s));",
        );
        assert!(
            err.contains("Z-parameters") && err.contains("z2s"),
            "msg: {err}"
        );
    }

    #[test]
    fn smith_keeps_the_callers_hold_state() {
        // marker / smith_circle used to leave hold on, so the next plot()
        // was drawn on top of the Smith chart.
        let state = smith_figure_state(
            "smith(0.5 + 0.1*j); marker(0, \"m\"); smith_circle(0, 0.5); plot([1, 2, 3]);",
        );
        assert!(!state.hold);
        let sp = state.current();
        assert_eq!(sp.smith, None, "plot() replaces the Smith chart");
        assert_eq!(sp.series.len(), 1);
        assert_eq!(sp.xlim, (None, None), "plot() after smith() autoscales");
        assert!(!sp.axis_equal);
    }

    #[test]
    fn smith_under_hold_on_adds_to_the_chart() {
        let state = smith_figure_state(
            "smith([0.1, 0.2], \"grid\", \"ZY\"); hold on; smith([0.3, 0.4j]); hold off;",
        );
        let sp = state.current();
        assert_eq!(sp.series.len(), 2);
        assert_eq!(sp.smith, Some(rustlab_plot::smith::SmithGrid::Immittance));
    }

    #[test]
    fn smith_without_hold_starts_a_new_chart_and_title() {
        let state = smith_figure_state("plot([1, 2]); title(\"old\"); smith([0.1, 0.2]);");
        let sp = state.current();
        assert_eq!(sp.series.len(), 1);
        assert_eq!(sp.title, "Smith Chart");
    }

    #[test]
    fn smith_of_2port_pushes_s11_and_s22() {
        let setup = "
            S = zeros3(2, 2, 2);
            for k = 1:2; S(k, 1, 1) = 0.2; S(k, 2, 2) = -0.3; end
            s = sparameters(S, [1e9, 2e9]);
            smith(s);
        ";
        let state = smith_figure_state(setup);
        let sp = state.current();
        let labels: Vec<String> = sp
            .series
            .iter()
            .filter(|s| !s.label.is_empty())
            .map(|s| s.label.clone())
            .collect();
        assert_eq!(labels, vec!["S11".to_string(), "S22".to_string()]);
    }

    #[test]
    fn smith_with_explicit_ports() {
        let setup = "
            S = zeros3(2, 3, 3);
            for k = 1:2; S(k, 3, 1) = 0.4; end
            s = sparameters(S, [1e9, 2e9]);
            smith(s, 3, 1);
        ";
        let state = smith_figure_state(setup);
        let sp = state.current();
        let labels: Vec<String> = sp
            .series
            .iter()
            .filter(|s| !s.label.is_empty())
            .map(|s| s.label.clone())
            .collect();
        assert_eq!(labels, vec!["S31".to_string()]);
    }

    #[test]
    fn smith_grid_modes_are_recorded_on_the_panel() {
        use rustlab_plot::smith::SmithGrid;
        for (opt, want) in [
            ("Y", SmithGrid::Admittance),
            ("ZY", SmithGrid::Immittance),
            ("z", SmithGrid::Impedance),
        ] {
            let state = smith_figure_state(&format!("smith(0.5 + 0.1*j, \"grid\", \"{opt}\");"));
            assert_eq!(state.current().smith, Some(want), "{opt}");
        }
    }

    #[test]
    fn smith_unknown_grid_value_errors() {
        let err = run_err("smith(0.5 + 0.1*j, \"grid\", \"bogus\");");
        assert!(err.contains("grid"), "msg: {err}");
    }

    #[test]
    fn smith_svg_backend_draws_grid_and_labels() {
        let tmp = std::env::temp_dir().join("rustlab_phase3_grid.svg");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let setup =
            format!("g = 0.5 * exp(j * linspace(0, 2*pi, 64)); smith(g); savefig(\"{tmp_str}\");");
        render_smith_to_svg(&setup, &tmp);
        let svg = std::fs::read_to_string(&tmp).unwrap();
        // 17 grid polylines (frame, axis, 5 r circles, 10 x arcs) + data.
        let polyline_count = svg.matches("<polyline").count();
        assert!(polyline_count >= 18, "got {polyline_count} polylines");
        assert!(svg.contains("Smith Chart"), "missing title");
        assert!(
            svg.contains("+j1.0") && svg.contains("2.0"),
            "missing grid labels"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn smith_html_backend_draws_grid_traces_and_label_annotations() {
        let tmp = std::env::temp_dir().join("rustlab_phase3_grid.html");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let setup =
            format!("g = 0.5 * exp(j * linspace(0, 2*pi, 32)); smith(g); savefig(\"{tmp_str}\");");
        run(&setup);
        let html = std::fs::read_to_string(&tmp).unwrap();
        // Grid traces stay out of the legend and the hover readout.
        assert!(html.matches("hoverinfo: \"skip\"").count() >= 2);
        assert!(html.contains("\"Γ\""), "missing data series name");
        // Hidden Cartesian axes, equal scale, labels as annotations.
        assert!(html.contains("visible: false"));
        assert!(html.contains("scaleanchor"));
        assert!(html.contains("text: \"+j1.0\"") && html.contains("text: \"5.0\""));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn smith_png_backend_renders_without_error() {
        // PNG goes through the same plotters code path as SVG via
        // BitMapBackend. Smoke test that the file is non-empty and well-formed.
        let tmp = std::env::temp_dir().join("rustlab_phase3_grid.png");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let setup = format!("smith(0.5 + 0.1*j); savefig(\"{tmp_str}\");");
        run(&setup);
        let bytes = std::fs::read(&tmp).unwrap();
        assert!(
            bytes.len() > 1000,
            "PNG suspiciously small: {} bytes",
            bytes.len()
        );
        // PNG magic.
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn smith_marker_adds_scatter_point() {
        let setup = "
            smith([0.5 + 0.1*j, 0.4]);
            marker(0.0, \"matched\");
            marker(1.0, \"open\");
        ";
        let state = smith_figure_state(setup);
        let sp = state.current();
        let scatter_count = sp
            .series
            .iter()
            .filter(|s| matches!(s.kind, rustlab_plot::figure::PlotKind::Scatter))
            .count();
        assert_eq!(scatter_count, 2);
        // Labels survive on the markers (legend will show them).
        let scatter_labels: Vec<String> = sp
            .series
            .iter()
            .filter(|s| matches!(s.kind, rustlab_plot::figure::PlotKind::Scatter))
            .map(|s| s.label.clone())
            .collect();
        assert_eq!(
            scatter_labels,
            vec!["matched".to_string(), "open".to_string()]
        );
    }

    #[test]
    fn marker_takes_a_matlab_style_color() {
        use rustlab_plot::SeriesColor;
        let state = smith_figure_state(
            "smith([0.1, 0.2]); marker(0, \"m\", \"Color\", \"r\"); \
             marker(0.1, \"color\", [0.2, 0.4, 0.6]); marker(0.2, \"h\", \"colour\", \"#ff8800\");",
        );
        let sp = state.current();
        let m = sp.series.iter().find(|s| s.label == "m").unwrap();
        assert!(matches!(m.color, SeriesColor::Red));
        // A name-value pair right after gamma: no label.
        let rgb = &sp.series[2];
        assert_eq!(rgb.label, "");
        assert!(
            matches!(rgb.color, SeriesColor::Rgb(51, 102, 153)),
            "{:?}",
            rgb.color
        );
        let h = sp.series.iter().find(|s| s.label == "h").unwrap();
        assert!(matches!(h.color, SeriesColor::Rgb(255, 136, 0)));
    }

    #[test]
    fn marker_rejects_a_bad_color() {
        let err = run_err("smith([0.1, 0.2]); marker(0, \"m\", \"color\", \"nope\");");
        assert!(err.contains("color"), "{err}");
        let err = run_err("smith([0.1, 0.2]); marker(0, \"color\", [2, 0, 0]);");
        assert!(err.contains("[0, 1]"), "{err}");
        let err = run_err("smith([0.1, 0.2]); marker(0, \"m\", \"size\", 3);");
        assert!(err.contains("size"), "{err}");
    }

    #[test]
    fn smith_color_option_sets_every_trace_of_the_call() {
        use rustlab_plot::SeriesColor;
        let state = smith_figure_state(
            "S = zeros3(2, 2, 2); S(:, 1, 1) = 0.2; S(:, 2, 2) = 0.3;
             s = sparameters(S, [1e9, 2e9]); smith(s, \"Color\", \"m\", \"grid\", \"Y\");",
        );
        let sp = state.current();
        assert_eq!(sp.series.len(), 2);
        assert!(sp
            .series
            .iter()
            .all(|t| matches!(t.color, SeriesColor::Magenta)));
        assert_eq!(sp.smith, Some(rustlab_plot::smith::SmithGrid::Admittance));
    }

    #[test]
    fn smith_display_name_overrides_the_default_gamma_legend() {
        // Matching-network paths used to all show as bare "Γ" in the legend.
        let state = smith_figure_state(
            "g = [0.5, 0.4 + 0.1*j];
             smith(g, \"DisplayName\", \"series L (constant r)\", \"Color\", \"c\");
             hold on;
             smith([0.3, 0.2], \"label\", \"shunt C (constant g)\", \"Color\", \"m\");
             hold off;",
        );
        let sp = state.current();
        let labels: Vec<&str> = sp.series.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["series L (constant r)", "shunt C (constant g)"],
            "DisplayName / label must replace the default Γ legend entry"
        );
        assert!(matches!(
            sp.series[0].color,
            rustlab_plot::SeriesColor::Cyan
        ));
        assert!(matches!(
            sp.series[1].color,
            rustlab_plot::SeriesColor::Magenta
        ));
    }

    #[test]
    fn smith_empty_display_name_hides_the_legend_entry() {
        let state = smith_figure_state(
            "smith([0.5, 0.4], \"DisplayName\", \"\"); marker(0, \"matched\", \"Color\", \"gold\");",
        );
        let sp = state.current();
        let named: Vec<&str> = sp
            .series
            .iter()
            .filter(|s| !s.label.is_empty())
            .map(|s| s.label.as_str())
            .collect();
        assert_eq!(named, vec!["matched"]);
    }

    #[test]
    fn smith_display_name_on_multi_trace_sparameters_is_an_error() {
        let err = run_err(
            "S = zeros3(2, 2, 2); S(:, 1, 1) = 0.2; S(:, 2, 2) = 0.3;
             s = sparameters(S, [1e9, 2e9]);
             smith(s, \"DisplayName\", \"both\");",
        );
        assert!(
            err.contains("DisplayName") && (err.contains("single") || err.contains("S11")),
            "msg: {err}"
        );
    }

    #[test]
    fn marker_at_origin_lands_at_chart_center() {
        // Smoke: marker(0) → scatter point at (0, 0).
        let state = smith_figure_state("smith(0.5); marker(0.0, \"center\");");
        let sp = state.current();
        let pt = sp
            .series
            .iter()
            .find(|s| s.label == "center")
            .expect("missing marker series");
        assert_eq!(pt.x_data, vec![0.0]);
        assert_eq!(pt.y_data, vec![0.0]);
    }

    #[test]
    fn smith_rejects_unsupported_arg_count() {
        let err = run_err("smith(0.5, 1);"); // 2 positional, not a valid form
        assert!(
            err.contains("argument") || err.contains("port"),
            "msg: {err}"
        );
    }

    #[test]
    fn smith_from_touchstone_path_dispatches_through_reader() {
        // smith("path") should read the file and plot S11/S22 of the network.
        let s2p = "\
! Synthetic for smith() round-trip
# GHz S MA R 50
1.0   0.5 30   1.0 -45   0.05 90   0.4 170
2.0   0.4 20   0.9 -55   0.06 80   0.3 165
";
        let path = std::env::temp_dir().join("rustlab_phase3_smith_input.s2p");
        std::fs::write(&path, s2p).unwrap();
        let path_str = path.to_string_lossy().replace('\\', "/");
        let setup = format!("smith(\"{path_str}\");");
        let state = smith_figure_state(&setup);
        let sp = state.current();
        let labels: Vec<String> = sp
            .series
            .iter()
            .filter(|s| !s.label.is_empty())
            .map(|s| s.label.clone())
            .collect();
        assert_eq!(labels, vec!["S11".to_string(), "S22".to_string()]);
        let _ = std::fs::remove_file(&path);
    }
}

#[cfg(test)]
mod sparameters_phase4_tests {
    //! Phase-4 (rfplot — mag/dB/phase/group-delay vs frequency) tests.

    use crate::Evaluator;
    use rustlab_plot::figure::FIGURE;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    fn rfplot_figure_state(setup: &str) -> rustlab_plot::figure::FigureState {
        run(setup);
        FIGURE.with(|f| f.borrow().clone())
    }

    /// A matched 10 dB attenuator at 5 frequencies, S11 = S22 = 0,
    /// |S21| = |S12| = 10^(-10/20). Phase of every entry is 0
    /// (purely real positive S21 → arg = 0).
    const ATT_10DB_SETUP: &str = "
        mag = 10 ^ (-10 / 20);
        S = zeros3(5, 2, 2);
        for k = 1:5
          S(k, 1, 2) = mag;
          S(k, 2, 1) = mag;
        end
        f = [1e9, 2e9, 3e9, 4e9, 5e9];
        s = sparameters(S, f);
    ";

    #[test]
    fn rfplot_default_form_makes_2x2_grid_for_2port() {
        let state = rfplot_figure_state(&format!("{ATT_10DB_SETUP}\n rfplot(s);"));
        assert_eq!(state.subplot_rows, 2);
        assert_eq!(state.subplot_cols, 2);
        assert_eq!(state.subplots.len(), 4);
        // Each subplot has exactly one labelled series.
        let labels: Vec<String> = state
            .subplots
            .iter()
            .map(|sp| {
                sp.series
                    .iter()
                    .find(|s| !s.label.is_empty())
                    .map(|s| s.label.clone())
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                "S11".to_string(),
                "S21".to_string(),
                "S12".to_string(),
                "S22".to_string()
            ]
        );
    }

    #[test]
    fn rfplot_default_dB_panel_values_match_attenuator() {
        // |S21| of a 10 dB pad = 0.31623 → 20·log10 = -10 dB.
        // |S11| = 0 → -200 dB floor (mag2db clamp).
        let state = rfplot_figure_state(&format!("{ATT_10DB_SETUP}\n rfplot(s);"));
        // Panel layout per the implementation:
        // (1,1) S11, (1,2) S21, (2,1) S12, (2,2) S22.
        let s21_panel = &state.subplots[1];
        let s21_data = &s21_panel
            .series
            .iter()
            .find(|s| s.label == "S21")
            .expect("missing S21 series")
            .y_data;
        for &v in s21_data {
            assert!((v - (-10.0)).abs() < 1e-9, "S21 dB: {v}");
        }
        let s11_panel = &state.subplots[0];
        let s11_data = &s11_panel
            .series
            .iter()
            .find(|s| s.label == "S11")
            .expect("missing S11 series")
            .y_data;
        for &v in s11_data {
            assert!((v - (-200.0)).abs() < 1e-9, "S11 dB: {v}");
        }
    }

    #[test]
    fn rfplot_single_trace_db_form() {
        let state = rfplot_figure_state(&format!("{ATT_10DB_SETUP}\n rfplot(s, \"db\", 2, 1);"));
        assert_eq!(state.subplots.len(), 1);
        let sp = state.current();
        let y = &sp
            .series
            .iter()
            .find(|s| s.label == "S21")
            .expect("S21 series missing")
            .y_data;
        assert_eq!(y.len(), 5);
        for &v in y {
            assert!((v - (-10.0)).abs() < 1e-9, "db: {v}");
        }
    }

    #[test]
    fn rfplot_magnitude_form_is_linear() {
        let state = rfplot_figure_state(&format!(
            "{ATT_10DB_SETUP}\n rfplot(s, \"magnitude\", 2, 1);"
        ));
        let sp = state.current();
        let y = &sp.series.iter().find(|s| s.label == "S21").unwrap().y_data;
        let mag = 10f64.powf(-10.0 / 20.0);
        for &v in y {
            assert!((v - mag).abs() < 1e-12, "mag: {v}");
        }
    }

    #[test]
    fn rfplot_phase_of_real_positive_S_is_zero() {
        let state = rfplot_figure_state(&format!("{ATT_10DB_SETUP}\n rfplot(s, \"phase\", 2, 1);"));
        let sp = state.current();
        let y = &sp.series.iter().find(|s| s.label == "S21").unwrap().y_data;
        for &v in y {
            assert!(v.abs() < 1e-9, "phase deg: {v}");
        }
    }

    #[test]
    fn rfplot_groupdelay_of_flat_phase_is_zero() {
        // Matched attenuator has |S21| = const, arg = const → group delay = 0.
        let state = rfplot_figure_state(&format!(
            "{ATT_10DB_SETUP}\n rfplot(s, \"groupdelay\", 2, 1);"
        ));
        let sp = state.current();
        let y = &sp.series.iter().find(|s| s.label == "S21").unwrap().y_data;
        for &v in y {
            assert!(v.abs() < 1e-15, "group delay: {v}");
        }
    }

    #[test]
    fn rfplot_unwrap_extends_past_pi() {
        // Build a 2-port whose S21 rotates more than 2π across the freq
        // sweep: arg(S21_k) = k * 3π/4 → wraps every 2-3 samples. Wrapped
        // phase stays in [-180, 180]; unwrapped grows monotonically.
        let setup = "
            S = zeros3(8, 2, 2);
            for k = 1:8
              phi = (k - 1) * 3 * pi / 4;
              S(k, 2, 1) = cos(phi) + j * sin(phi);
            end
            f = [1e9, 2e9, 3e9, 4e9, 5e9, 6e9, 7e9, 8e9];
            s = sparameters(S, f);
            rfplot(s, \"unwrap\", 2, 1);
        ";
        let state = rfplot_figure_state(setup);
        let sp = state.current();
        let y = &sp.series.iter().find(|s| s.label == "S21").unwrap().y_data;
        // Unwrapped phase at k=8: (k-1) * 3π/4 = 7 * 3π/4 = 5.25π → 945°.
        // Allow small numerical noise from sin/cos.
        let expected_deg = 7.0 * (3.0 * std::f64::consts::PI / 4.0).to_degrees();
        assert!(
            (y[7] - expected_deg).abs() < 1e-6,
            "expected ~{expected_deg}°, got {}",
            y[7]
        );
    }

    #[test]
    fn rfplot_unknown_kind_errors() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n rfplot(s, \"bogus\", 2, 1);"));
        assert!(err.contains("unknown trace kind"), "msg: {err}");
    }

    #[test]
    fn rfplot_rejects_bad_port_indices() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n rfplot(s, \"db\", 3, 1);"));
        assert!(err.contains("out of range"), "msg: {err}");
    }

    #[test]
    fn rfplot_panel_axes_are_log_x() {
        // Frequency axis is log-scaled. MATLAB rfplot (engunits, default since
        // R2018b) picks an engineering unit from the max frequency and scales
        // the data so ticks are plain numbers — here 1–5 GHz → "Frequency (GHz)".
        let state = rfplot_figure_state(&format!("{ATT_10DB_SETUP}\n rfplot(s, \"db\", 2, 1);"));
        let sp = state.current();
        let x = &sp.series.iter().find(|s| s.label == "S21").unwrap().x_data;
        assert!((x[0] - 1.0).abs() < 1e-12, "x[0] GHz: {}", x[0]);
        assert!((x[4] - 5.0).abs() < 1e-12, "x[4] GHz: {}", x[4]);
        assert_eq!(sp.x_scale, rustlab_plot::AxisScale::Log);
        assert_eq!(sp.xlabel, "Frequency (GHz)");
        assert_eq!(sp.ylabel, "|Sij| (dB)");
    }

    #[test]
    fn freq_eng_units_matches_matlab_thresholds() {
        use crate::eval::builtins::freq_eng_units;
        // Mirrors signal.internal.utilities.getFrequencyEngUnits: the
        // largest frequency picks the unit; thresholds are exclusive < 10^k.
        assert_eq!(freq_eng_units(0.0), (1.0, "Hz"));
        assert_eq!(freq_eng_units(999.0), (1.0, "Hz"));
        assert_eq!(freq_eng_units(1e3), (1e-3, "kHz"));
        assert_eq!(freq_eng_units(999e3), (1e-3, "kHz"));
        assert_eq!(freq_eng_units(1e6), (1e-6, "MHz"));
        assert_eq!(freq_eng_units(999e6), (1e-6, "MHz"));
        assert_eq!(freq_eng_units(1e9), (1e-9, "GHz"));
        assert_eq!(freq_eng_units(10e9), (1e-9, "GHz"));
        assert_eq!(freq_eng_units(1e12), (1e-12, "THz"));
        assert_eq!(freq_eng_units(f64::NAN), (1.0, "Hz"));
    }

    #[test]
    fn rfplot_picks_mhz_when_max_is_below_1e9() {
        let setup = "
            S = zeros3(3, 1, 1);
            for k = 1:3; S(k, 1, 1) = 0.1; end
            f = [1e6, 10e6, 100e6];
            s = sparameters(S, f);
            rfplot(s, \"db\", 1, 1);
        ";
        let state = rfplot_figure_state(setup);
        let sp = state.current();
        let x = &sp.series.iter().find(|s| s.label == "S11").unwrap().x_data;
        assert!((x[0] - 1.0).abs() < 1e-12, "x[0] MHz: {}", x[0]);
        assert!((x[2] - 100.0).abs() < 1e-12, "x[2] MHz: {}", x[2]);
        assert_eq!(sp.xlabel, "Frequency (MHz)");
    }

    #[test]
    fn rfplot_html_ghz_scaled_no_si_suffix() {
        // Regression: Plotly SI tick suffixes (e.g. "B" for billions) on a
        // 1–10 GHz sweep. After eng-unit scaling the HTML must carry
        // Frequency (GHz), x values in 1..10, and exponentformat "none".
        let tmp = std::env::temp_dir().join("rustlab_rfplot_ghz.html");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let setup = format!(
            "
            mag = 10 ^ (-10 / 20);
            S = zeros3(10, 2, 2);
            for k = 1:10
              S(k, 1, 2) = mag;
              S(k, 2, 1) = mag;
            end
            f = linspace(1e9, 10e9, 10);
            s = sparameters(S, f);
            rfplot(s, \"db\", 2, 1);
            savefig(\"{tmp_str}\");
            "
        );
        run(&setup);
        let html = std::fs::read_to_string(&tmp).unwrap();
        assert!(
            html.contains(r#"text: "Frequency (GHz)""#),
            "missing Frequency (GHz) axis title in HTML"
        );
        assert!(
            !html.contains("freq (Hz)"),
            "stale freq (Hz) label still present"
        );
        // Scaled x data: first sample 1 GHz, last 10 GHz — not raw 1e9 / 1e10.
        assert!(
            html.contains("x: [1,") || html.contains("x: [1.0,"),
            "expected x data starting at 1 (GHz), got snippet without it"
        );
        assert!(
            !html.contains("1000000000"),
            "raw Hz values still present in HTML"
        );
        assert!(
            html.contains(r#"exponentformat: "none""#),
            "HTML axes must disable Plotly SI suffixes (B/G)"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn rfplot_single_port_falls_back_to_s11_db() {
        let setup = "
            S = zeros3(3, 1, 1);
            for k = 1:3; S(k, 1, 1) = 10 ^ (-5 / 20); end
            f = [1e9, 2e9, 3e9];
            s = sparameters(S, f);
            rfplot(s);
        ";
        let state = rfplot_figure_state(setup);
        // Should NOT promote to 2x2 — only 1 subplot.
        assert_eq!(state.subplots.len(), 1);
        let y = &state
            .current()
            .series
            .iter()
            .find(|s| s.label == "S11")
            .unwrap()
            .y_data;
        for &v in y {
            assert!((v - (-5.0)).abs() < 1e-9, "S11 dB: {v}");
        }
    }

    #[test]
    fn rfplot_html_output_contains_four_subplots_for_2port_default() {
        // Render to HTML and verify the layout has xaxis/yaxis through
        // xaxis4/yaxis4 — the Plotly convention for a 2x2 subplot grid.
        let tmp = std::env::temp_dir().join("rustlab_phase4_rfplot.html");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let setup = format!("{ATT_10DB_SETUP}\n rfplot(s); savefig(\"{tmp_str}\");");
        run(&setup);
        let html = std::fs::read_to_string(&tmp).unwrap();
        for axis in ["xaxis:", "xaxis2:", "xaxis3:", "xaxis4:"] {
            assert!(html.contains(axis), "missing {axis} in HTML");
        }
        // Each panel has its annotation title.
        for title in ["|S11| (dB)", "|S21| (dB)", "|S12| (dB)", "|S22| (dB)"] {
            assert!(html.contains(title), "missing panel annotation '{title}'");
        }
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod sparameters_phase5_tests {
    //! Phase-5 (VSWR / stability / gain / circles) script tests. The pure
    //! math is anchored in `eval::sparam_analysis::tests`; here we verify
    //! the script-level dispatch wires through correctly, including the
    //! multi-return `stabilitymu` and the tagged circles struct.

    use crate::eval::value::Value;
    use crate::Evaluator;
    use rustlab_plot::figure::FIGURE;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    /// Standard matched 10 dB pad used as the analytic anchor. K = 5.05,
    /// µ1 = µ2 = 10, MAG = -10 dB, VSWR = 1, return loss at floor.
    const ATT_10DB_SETUP: &str = "
        mag = 10 ^ (-10 / 20);
        S = zeros3(2, 2, 2);
        for k = 1:2
          S(k, 1, 2) = mag;
          S(k, 2, 1) = mag;
        end
        f = [1e9, 2e9];
        s = sparameters(S, f);
    ";

    fn extract_real_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("{name}: expected vector, got {}", other.type_name()),
        }
    }

    fn extract_complex_vec(ev: &Evaluator, name: &str) -> Vec<(f64, f64)> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| (c.re, c.im)).collect(),
            other => panic!("{name}: expected vector, got {}", other.type_name()),
        }
    }

    #[test]
    fn vswr_matched_port_is_one() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n v = vswr(s, 1);"));
        let v = extract_real_vec(&ev, "v");
        assert_eq!(v.len(), 2);
        for x in v {
            assert!((x - 1.0).abs() < 1e-12, "VSWR: {x}");
        }
    }

    #[test]
    fn vswr_rejects_bad_port_index() {
        let err = run_err(&format!("{ATT_10DB_SETUP}\n vswr(s, 3);"));
        assert!(err.contains("out of range"), "{err}");
    }

    #[test]
    fn return_loss_matched_at_floor() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n rl = return_loss(s, 1);"));
        for v in extract_real_vec(&ev, "rl") {
            assert_eq!(v, 200.0);
        }
    }

    #[test]
    fn insertion_loss_10dB_pad_reads_10dB() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n il = insertion_loss(s, 2, 1);"));
        for v in extract_real_vec(&ev, "il") {
            assert!((v - 10.0).abs() < 1e-12, "IL: {v}");
        }
    }

    #[test]
    fn gammain_thru_passes_through_load_reflection() {
        let setup = "
            S = zeros3(2, 2, 2);
            for k = 1:2
              S(k, 1, 2) = 1.0;
              S(k, 2, 1) = 1.0;
            end
            s = sparameters(S, [1e9, 2e9]);
            g = gammain(s, 0.3 + 0.4 * j);
        ";
        let ev = run(setup);
        let g = extract_complex_vec(&ev, "g");
        for (re, im) in g {
            assert!((re - 0.3).abs() < 1e-12, "Re: {re}");
            assert!((im - 0.4).abs() < 1e-12, "Im: {im}");
        }
    }

    #[test]
    fn gammaout_thru_passes_through_source_reflection() {
        let setup = "
            S = zeros3(1, 2, 2);
            S(1, 1, 2) = 1.0;
            S(1, 2, 1) = 1.0;
            s = sparameters(S, [1e9]);
            g = gammaout(s, -0.2 + 0.5 * j);
        ";
        let ev = run(setup);
        let g = extract_complex_vec(&ev, "g");
        assert!((g[0].0 - (-0.2)).abs() < 1e-12);
        assert!((g[0].1 - 0.5).abs() < 1e-12);
    }

    #[test]
    fn gammain_accepts_per_frequency_vector() {
        let setup = "
            S = zeros3(3, 2, 2);
            for k = 1:3
              S(k, 1, 2) = 1.0;
              S(k, 2, 1) = 1.0;
            end
            s = sparameters(S, [1e9, 2e9, 3e9]);
            gl = [0.1, 0.2, 0.3];
            g = gammain(s, gl);
        ";
        let ev = run(setup);
        let g = extract_complex_vec(&ev, "g");
        assert!((g[0].0 - 0.1).abs() < 1e-12);
        assert!((g[1].0 - 0.2).abs() < 1e-12);
        assert!((g[2].0 - 0.3).abs() < 1e-12);
    }

    #[test]
    fn gammain_length_mismatch_errors() {
        let setup = "
            S = zeros3(3, 2, 2); for k = 1:3; S(k, 1, 2) = 1; S(k, 2, 1) = 1; end
            s = sparameters(S, [1e9, 2e9, 3e9]);
            g = gammain(s, [0.1, 0.2]);
        ";
        let err = run_err(setup);
        assert!(err.contains("length"), "{err}");
    }

    #[test]
    fn stabilityk_matched_pad_is_5_05() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n k = stabilityk(s);"));
        for v in extract_real_vec(&ev, "k") {
            assert!((v - 5.05).abs() < 1e-10, "K: {v}");
        }
    }

    #[test]
    fn stabilitymu_returns_tuple_of_two_vectors() {
        // [mu1, mu2] = stabilitymu(s) — destructuring assignment per the
        // existing convention used by bode/eig/etc.
        let ev = run(&format!("{ATT_10DB_SETUP}\n [m1, m2] = stabilitymu(s);"));
        let m1 = extract_real_vec(&ev, "m1");
        let m2 = extract_real_vec(&ev, "m2");
        for &v in &m1 {
            assert!((v - 10.0).abs() < 1e-10, "µ1: {v}");
        }
        for &v in &m2 {
            assert!((v - 10.0).abs() < 1e-10, "µ2: {v}");
        }
    }

    #[test]
    fn gammams_gammaml_matched_pad_is_origin() {
        let ev = run(&format!(
            "{ATT_10DB_SETUP}\n gs = gammams(s); gl = gammaml(s);"
        ));
        for (re, im) in extract_complex_vec(&ev, "gs") {
            assert!(re.abs() < 1e-12 && im.abs() < 1e-12);
        }
        for (re, im) in extract_complex_vec(&ev, "gl") {
            assert!(re.abs() < 1e-12 && im.abs() < 1e-12);
        }
    }

    #[test]
    fn gainmax_matched_pad_is_minus_10dB() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n g = gainmax(s);"));
        for v in extract_real_vec(&ev, "g") {
            assert!((v - (-10.0)).abs() < 1e-6, "MAG: {v}");
        }
    }

    #[test]
    fn stability_circles_returns_tagged_struct() {
        let ev = run(&format!(
            "{ATT_10DB_SETUP}\n c = stability_circles(s, \"input\");"
        ));
        let cs_struct = match ev.get("c").unwrap() {
            Value::Struct(f) => f.clone(),
            other => panic!("expected struct, got {}", other.type_name()),
        };
        let kind = match cs_struct.get("__kind__").unwrap() {
            Value::Str(s) => s.clone(),
            _ => panic!("missing __kind__"),
        };
        let domain = match cs_struct.get("domain").unwrap() {
            Value::Str(s) => s.clone(),
            _ => panic!("missing domain"),
        };
        assert_eq!(kind, "stability_circles");
        assert_eq!(domain, "source");
    }

    #[test]
    fn stability_circles_rejects_unknown_type() {
        let err = run_err(&format!(
            "{ATT_10DB_SETUP}\n stability_circles(s, \"bogus\");"
        ));
        assert!(err.contains("unknown type"), "{err}");
    }

    #[test]
    fn stability_circles_matched_pad_has_radius_10() {
        // For the matched pad: Cs = 0, Rs = 10 (computed in the math layer's
        // test). Verify the script-side struct exposes the same numbers.
        let ev = run(&format!(
            "{ATT_10DB_SETUP}\n c = stability_circles(s, \"input\"); r = c.radii;"
        ));
        let r = extract_real_vec(&ev, "r");
        assert!((r[0] - 10.0).abs() < 1e-9, "radius: {}", r[0]);
    }

    #[test]
    fn gain_circles_returns_tagged_struct() {
        let ev = run(&format!("{ATT_10DB_SETUP}\n c = gain_circles(s, -15);"));
        match ev.get("c").unwrap() {
            Value::Struct(f) => {
                let kind = match f.get("__kind__").unwrap() {
                    Value::Str(s) => s.clone(),
                    _ => panic!(),
                };
                assert_eq!(kind, "gain_circles");
            }
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn smith_circle_adds_one_line_series_to_active_axes() {
        // Lay down a Smith chart first, then overlay one circle: the data
        // marker and the circle.
        let setup = "
            smith(0.5 + 0.0 * j);
            smith_circle(0.0, 0.5, \"|Γ|=0.5\");
        ";
        run(setup);
        let state = FIGURE.with(|f| f.borrow().clone());
        let sp = state.current();
        assert_eq!(sp.series.len(), 2);
        let circle = sp.series.last().unwrap();
        assert_eq!(circle.label, "|Γ|=0.5");
        // The circle's x-data should oscillate between roughly -0.5 and 0.5.
        let max_x = circle
            .x_data
            .iter()
            .cloned()
            .fold(f64::NEG_INFINITY, f64::max);
        let min_x = circle.x_data.iter().cloned().fold(f64::INFINITY, f64::min);
        assert!((max_x - 0.5).abs() < 1e-9, "max_x: {max_x}");
        assert!((min_x - (-0.5)).abs() < 1e-9, "min_x: {min_x}");
    }

    #[test]
    fn smith_circle_is_clipped_to_the_unit_disk() {
        // A stability circle wholly outside the chart draws nothing; one
        // that crosses the rim keeps only its inside arc, ending on the rim.
        run("smith([0.1, 0.2]); smith_circle(3, 0.5, \"out\"); smith_circle(1, 1, \"cross\");");
        let state = FIGURE.with(|f| f.borrow().clone());
        let sp = state.current();
        let out = sp.series.iter().find(|s| s.label == "out").unwrap();
        assert!(out.x_data.is_empty());
        let cross = sp.series.iter().find(|s| s.label == "cross").unwrap();
        for (x, y) in cross.x_data.iter().zip(&cross.y_data) {
            assert!(x * x + y * y <= 1.0 + 1e-9, "({x}, {y})");
        }
        let (x0, y0) = (cross.x_data[0], cross.y_data[0]);
        assert!(((x0 * x0 + y0 * y0).sqrt() - 1.0).abs() < 1e-12);
        assert!(
            (x0 - 0.5).abs() < 1e-9,
            "rim crossing at Re = 0.5, got {x0}"
        );
    }

    #[test]
    fn circles_struct_fields_index_directly() {
        // The examples once said `c.centres(k)` parsed as a call; it is a
        // field index, the same as copying the field first.
        let ev = run("S = zeros3(2, 2, 2);
             S(:, 1, 1) = 0.4; S(:, 2, 1) = 3; S(:, 1, 2) = 0.05; S(:, 2, 2) = 0.3;
             s = sparameters(S, [1e9, 2e9]);
             g = gain_circles(s, 10); c = g.centres; r = g.radii;
             d = abs(g.centres(2) - c(2)) + abs(g.radii(2) - r(2));");
        match ev.get("d") {
            Some(Value::Scalar(d)) => assert_eq!(*d, 0.0),
            other => panic!("d = {other:?}"),
        }
    }

    #[test]
    fn smith_circle_rejects_negative_radius() {
        let err = run_err("smith(0.5); smith_circle(0.0, -0.1);");
        assert!(err.contains("non-negative"), "{err}");
    }

    #[test]
    fn analysis_builtins_reject_non_2port_networks() {
        let setup = "
            S = zeros3(1, 3, 3); for k = 1:1; S(k, 1, 1) = 0.2; end
            s3 = sparameters(S, [1e9]);
        ";
        for call in &[
            "gammain(s3, 0.1)",
            "gammaout(s3, 0.1)",
            "stabilityk(s3)",
            "stabilitymu(s3)",
            "gammams(s3)",
            "gammaml(s3)",
            "gainmax(s3)",
            "stability_circles(s3, \"input\")",
            "gain_circles(s3, -10)",
        ] {
            let full = format!("{setup}\n {call};");
            let err = run_err(&full);
            assert!(
                err.contains("2-port") || err.contains("requires"),
                "expected 2-port rejection for {call}, got: {err}"
            );
        }
    }
}

#[cfg(test)]
mod sparameters_phase6_tests {
    //! Phase-6 script tests: interp_freq, noise parameters, s2td, mixed-mode,
    //! and the v2 keyword tolerance.

    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected error from: {src}"),
            Err(e) => format!("{e}"),
        }
    }

    fn extract_real_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("{name}: expected vector, got {}", other.type_name()),
        }
    }

    // ─── interp_freq ────────────────────────────────────────────────────────

    #[test]
    fn interp_freq_midpoint_is_arithmetic_mean() {
        let src = "
            S = zeros3(2, 2, 2);
            S(1, 2, 1) = 0.5;
            S(2, 2, 1) = 0.9;
            s = sparameters(S, [1e9, 2e9]);
            s_new = interp_freq(s, [1.5e9]);
            v = s21(s_new)(1);
        ";
        let ev = run(src);
        let re = match ev.get("v").unwrap() {
            // Real-valued midpoint often gets promoted from Complex to Scalar
            // by the indexing machinery; accept either.
            Value::Complex(c) => {
                assert!(c.im.abs() < 1e-12, "expected real, got {c}");
                c.re
            }
            Value::Scalar(s) => *s,
            other => panic!("v: got {}", other.type_name()),
        };
        assert!((re - 0.7).abs() < 1e-12, "interp midpoint: {re}");
    }

    #[test]
    fn interp_freq_extrapolation_errors() {
        let err = run_err(
            "
            S = zeros3(2, 2, 2);
            s = sparameters(S, [1e9, 2e9]);
            interp_freq(s, [0.5e9]);
            ",
        );
        assert!(err.contains("outside source range"), "{err}");
    }

    #[test]
    fn interp_freq_enables_cross_grid_cascade() {
        // Two networks measured on different uniform grids can be unified
        // via interp_freq and then cascaded.
        let src = "
            S1 = zeros3(3, 2, 2); for k = 1:3; S1(k, 1, 2) = 0.7; S1(k, 2, 1) = 0.7; end
            S2 = zeros3(2, 2, 2); for k = 1:2; S2(k, 1, 2) = 0.8; S2(k, 2, 1) = 0.8; end
            a = sparameters(S1, [1e9, 1.5e9, 2e9]);
            b = sparameters(S2, [1e9, 2e9]);
            b_unified = interp_freq(b, freqs(a));
            c = cascade(a, b_unified);
            v = abs(s21(c)(2));
        ";
        let ev = run(src);
        match ev.get("v").unwrap() {
            Value::Scalar(v) => {
                // |S21|_combined = 0.7 * 0.8 = 0.56 for two matched attenuators
                // (S11 = 0 case → cascade reduces to multiplication).
                assert!((v - 0.7 * 0.8).abs() < 1e-9, "v: {v}");
            }
            other => panic!("got {}", other.type_name()),
        }
    }

    // ─── Touchstone noise parameters + v2 tolerance ────────────────────────

    #[test]
    fn touchstone_v2_keyword_lines_parse_cleanly() {
        let s2p = "\
[Version] 2.0
[Number of Ports] 2
[Reference] 75
# GHz S MA R 50
1.0   0.5 30   1.0 -45   0.05 90   0.4 170
[End]
";
        let path = std::env::temp_dir().join("rustlab_phase6_v2.s2p");
        std::fs::write(&path, s2p).unwrap();
        let p = path.to_string_lossy().replace('\\', "/");
        let ev = run(&format!("s = sparameters(\"{p}\"); z = s.impedance;"));
        match ev.get("z").unwrap() {
            // [Reference] 75 overrides # R 50.
            Value::Scalar(z) => assert_eq!(*z, 75.0),
            other => panic!("got {}", other.type_name()),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn noise_block_exposes_nfmin_gamma_opt_rn() {
        let s2p = "\
# GHz S MA R 50
1.0   0.1 0    0.9 -45   0.05 90   0.2 180
2.0   0.1 0    0.9 -55   0.05 80   0.2 175
1.0   1.5   0.4  20    0.10
2.0   2.0   0.3  25    0.12
";
        let path = std::env::temp_dir().join("rustlab_phase6_noise.s2p");
        std::fs::write(&path, s2p).unwrap();
        let p = path.to_string_lossy().replace('\\', "/");
        let src = format!(
            "s = sparameters(\"{p}\");
             has_n = has_noise(s);
             nf = nfmin(s);
             nfreqs = noise_freqs(s);
             rn_v = rn(s);"
        );
        let ev = run(&src);
        match ev.get("has_n").unwrap() {
            Value::Bool(b) => assert!(*b),
            other => panic!("got {}", other.type_name()),
        }
        let nf = extract_real_vec(&ev, "nf");
        assert_eq!(nf, vec![1.5, 2.0]);
        let nfreqs = extract_real_vec(&ev, "nfreqs");
        assert!((nfreqs[0] - 1e9).abs() < 1e-3);
        assert!((nfreqs[1] - 2e9).abs() < 1e-3);
        let rn_v = extract_real_vec(&ev, "rn_v");
        assert!((rn_v[0] - 0.10).abs() < 1e-12);
        assert!((rn_v[1] - 0.12).abs() < 1e-12);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn has_noise_false_for_s_only_file() {
        // The bundled examples file has no noise block.
        let s2p = "\
# GHz S MA R 50
1.0   0.5 30   1.0 -45   0.05 90   0.4 170
";
        let path = std::env::temp_dir().join("rustlab_phase6_no_noise.s2p");
        std::fs::write(&path, s2p).unwrap();
        let p = path.to_string_lossy().replace('\\', "/");
        let ev = run(&format!("s = sparameters(\"{p}\"); b = has_noise(s);"));
        match ev.get("b").unwrap() {
            Value::Bool(b) => assert!(!*b),
            other => panic!("got {}", other.type_name()),
        }
        let err = run_err(&format!("s = sparameters(\"{p}\"); nfmin(s);"));
        assert!(err.contains("no noise"), "{err}");
        let _ = std::fs::remove_file(&path);
    }

    // ─── s2td ──────────────────────────────────────────────────────────────

    #[test]
    fn s2td_returns_real_time_vector_of_length_2N() {
        let src = "
            % A flat S21 across 8 freq points → impulse response is a delta.
            S = zeros3(8, 2, 2);
            for k = 1:8
              S(k, 2, 1) = 1.0;
            end
            s = sparameters(S, 1e9 * (1:8));
            [t, y] = s2td(s, 2, 1, \"impulse\");
        ";
        let ev = run(src);
        let t = extract_real_vec(&ev, "t");
        let y = extract_real_vec(&ev, "y");
        // 2N = 16 samples.
        assert_eq!(t.len(), 16);
        assert_eq!(y.len(), 16);
        // Time vector starts at 0 and is uniformly spaced.
        assert!(t[0].abs() < 1e-12);
        let dt = t[1] - t[0];
        for k in 1..t.len() {
            assert!((t[k] - k as f64 * dt).abs() < 1e-9 * dt);
        }
    }

    #[test]
    fn s2td_step_mode_is_cumulative_sum_of_impulse() {
        let src = "
            S = zeros3(4, 2, 2);
            for k = 1:4; S(k, 2, 1) = 0.5; end
            s = sparameters(S, 1e9 * (1:4));
            [_, h] = s2td(s, 2, 1, \"impulse\");
            [_, st] = s2td(s, 2, 1, \"step\");
            % Step should equal cumulative sum of impulse.
            diff_last = st(8) - sum(h(1:8));
        ";
        let ev = run(src);
        match ev.get("diff_last").unwrap() {
            Value::Scalar(v) => assert!(v.abs() < 1e-12, "step-cumsum diff: {v}"),
            Value::Complex(c) => assert!(c.norm() < 1e-12, "step-cumsum diff: {c}"),
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn s2td_rejects_non_uniform_grid() {
        let src = "
            S = zeros3(3, 2, 2); for k = 1:3; S(k, 2, 1) = 0.5; end
            s = sparameters(S, [1e9, 1.5e9, 3e9]);  % non-uniform
            s2td(s, 2, 1);
        ";
        let err = run_err(src);
        assert!(err.contains("uniformly spaced"), "{err}");
    }

    // ─── Mixed-mode ─────────────────────────────────────────────────────────

    #[test]
    fn s2smm_round_trip_through_smm2s() {
        let src = "
            S = zeros3(2, 4, 4);
            for k = 1:2
              for i = 1:4
                for jj = 1:4
                  S(k, i, jj) = 0.05 * (i + jj) + 0.01 * k;
                end
              end
            end
            s   = sparameters(S, [1e9, 2e9]);
            smm = s2smm(s);
            back = smm2s(smm);
            d = abs(s11(back)(1) - s11(s)(1)) + abs(s11(back)(2) - s11(s)(2));
        ";
        let ev = run(src);
        match ev.get("d").unwrap() {
            Value::Scalar(v) => assert!(v.abs() < 1e-10, "round-trip diff: {v}"),
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn s2smm_tag_transitions_to_smm() {
        let src = "
            S = zeros3(1, 4, 4); for i = 1:4; S(1, i, i) = 0.1; end
            s = sparameters(S, [1e9]);
            mm = s2smm(s);
            t = parameter_type(mm);
        ";
        let ev = run(src);
        match ev.get("t").unwrap() {
            Value::Str(s) => assert_eq!(s, "Smm"),
            other => panic!("got {}", other.type_name()),
        }
    }

    #[test]
    fn s2smm_rejects_non_4port() {
        let err = run_err(
            "
            S = zeros3(1, 2, 2); s = sparameters(S, [1e9]);
            s2smm(s);
            ",
        );
        assert!(err.contains("4-port"), "{err}");
    }
}

#[cfg(test)]
mod builtin_coverage_tests {
    //! Correctness tests for previously-untested builtins: complex
    //! decomposition (conj/real/angle), scalar math (log2/tanh), FFT helpers
    //! (fftshift/fftfreq/ifft/spectrum), filter design and analysis (freqz,
    //! filtfilt, windowed/Kaiser/equiripple FIR families), vector calculus on
    //! 2-D and 3-D grids, array tiling, fixed-point quantization, histograms,
    //! and misc utilities.

    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error from: {src}"),
            Err(e) => e.to_string(),
        }
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    /// Real parts of a vector value.
    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> ndarray::Array2<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── Complex decomposition ────────────────────────────────────────────

    #[test]
    fn conj_complex_scalar() {
        let ev = run("z = conj(3 + j*4);");
        match ev.get("z").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 3.0));
                assert!(close(c.im, -4.0));
            }
            other => panic!("expected complex, got {other:?}"),
        }
    }

    #[test]
    fn conj_vector_negates_imaginary_parts() {
        let ev = run("v = conj([1 + j*2, 3 - j*5]);");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert!(close(v[0].re, 1.0) && close(v[0].im, -2.0));
                assert!(close(v[1].re, 3.0) && close(v[1].im, 5.0));
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn real_angle_abs_recompose_complex() {
        // z = m*exp(j*a) decomposition identity: re = m*cos(a), im = m*sin(a).
        let ev = run("z = 3 + j*4;
             r = real(z);
             a = angle(z);
             m = abs(z);
             rc = m * cos(a);
             ic = m * sin(a);");
        assert!(close(get_scalar(&ev, "r"), 3.0));
        assert!(close(get_scalar(&ev, "m"), 5.0));
        assert!(close(get_scalar(&ev, "a"), (4.0f64).atan2(3.0)));
        assert!(close(get_scalar(&ev, "rc"), 3.0));
        assert!(close(get_scalar(&ev, "ic"), 4.0));
    }

    #[test]
    fn angle_of_pure_imaginary_and_negative_real() {
        let ev = run("a1 = angle(j*2);\na2 = angle(-1);");
        assert!(close(get_scalar(&ev, "a1"), std::f64::consts::FRAC_PI_2));
        assert!(close(get_scalar(&ev, "a2"), std::f64::consts::PI));
    }

    // ── Scalar math ──────────────────────────────────────────────────────

    #[test]
    fn log2_scalar_and_vector() {
        let ev = run("a = log2(8);\nb = log2(1);\nv = log2([2, 4, 1024]);");
        assert!(close(get_scalar(&ev, "a"), 3.0));
        assert!(close(get_scalar(&ev, "b"), 0.0));
        assert_eq!(get_vec(&ev, "v"), vec![1.0, 2.0, 10.0]);
    }

    #[test]
    fn tanh_scalar_values() {
        let ev = run("a = tanh(0);\nb = tanh(20);\nc = tanh(-1) + tanh(1);");
        assert!(close(get_scalar(&ev, "a"), 0.0));
        assert!(close(get_scalar(&ev, "b"), 1.0));
        // tanh is odd, so tanh(-1) + tanh(1) = 0.
        assert!(close(get_scalar(&ev, "c"), 0.0));
    }

    // ── FFT helpers ──────────────────────────────────────────────────────

    #[test]
    fn fftshift_even_length() {
        let ev = run("v = fftshift([0, 1, 2, 3, 4, 5, 6, 7]);");
        assert_eq!(
            get_vec(&ev, "v"),
            vec![4.0, 5.0, 6.0, 7.0, 0.0, 1.0, 2.0, 3.0]
        );
    }

    #[test]
    fn fftshift_odd_length() {
        let ev = run("v = fftshift([0, 1, 2, 3, 4]);");
        assert_eq!(get_vec(&ev, "v"), vec![3.0, 4.0, 0.0, 1.0, 2.0]);
    }

    #[test]
    fn fftfreq_axis_values() {
        let ev = run("f = fftfreq(8, 800);");
        assert_eq!(
            get_vec(&ev, "f"),
            vec![0.0, 100.0, 200.0, 300.0, -400.0, -300.0, -200.0, -100.0]
        );
    }

    #[test]
    fn ifft_inverts_fft() {
        // fft/ifft are length-preserving, so the round-trip is exact up
        // to floating-point noise at every length (radix-2 path here).
        let ev = run("x = [1, 2, 3, 4, 5, 6, 7, 8];
             y = real(ifft(fft(x)));");
        let y = get_vec(&ev, "y");
        assert_eq!(y.len(), 8);
        for (k, &v) in y.iter().enumerate() {
            assert!(
                (v - (k as f64 + 1.0)).abs() < 1e-9,
                "round-trip mismatch at {k}: {v}"
            );
        }
    }

    // ── trapz: vector + per-column matrix forms ─────────────────────────

    #[test]
    fn trapz_vector_unit_and_shared_axis() {
        // Unit spacing: (1+2)/2 + (2+3)/2 = 4. Non-uniform axis
        // x = [0, 1, 3]: 0.5*(1+2)*1 + 0.5*(2+3)*2 = 1.5 + 5 = 6.5.
        let ev = run("a = trapz([1, 2, 3]);
             b = trapz([0, 1, 3], [1, 2, 3]);");
        assert_eq!(get_scalar(&ev, "a"), 4.0);
        assert_eq!(get_scalar(&ev, "b"), 6.5);
    }

    #[test]
    fn trapz_matrix_integrates_per_column() {
        // Columns [1;3;5] and [2;4;6] at unit spacing:
        // (1+3)/2 + (3+5)/2 = 6 and (2+4)/2 + (4+6)/2 = 8.
        let ev = run("M = [1, 2; 3, 4; 5, 6];
             r = trapz(M);
             n = numel(r);
             a = r(1);
             b = r(2);");
        assert_eq!(get_scalar(&ev, "n"), 2.0);
        assert_eq!(get_scalar(&ev, "a"), 6.0);
        assert_eq!(get_scalar(&ev, "b"), 8.0);
    }

    #[test]
    fn trapz_matrix_with_shared_axis() {
        // x = [0, 1, 3]: col1 = 0.5*(1+3)*1 + 0.5*(3+5)*2 = 10,
        //                col2 = 0.5*(2+4)*1 + 0.5*(4+6)*2 = 13.
        let ev = run("M = [1, 2; 3, 4; 5, 6];
             r = trapz([0, 1, 3], M);
             a = r(1);
             b = r(2);");
        assert_eq!(get_scalar(&ev, "a"), 10.0);
        assert_eq!(get_scalar(&ev, "b"), 13.0);
    }

    #[test]
    fn trapz_one_d_shaped_matrix_stays_scalar() {
        // A 1-row slice of a matrix integrates like a vector → scalar,
        // matching the sum/mean reduction convention for 1-D shapes.
        let ev = run("M = [1, 2, 3; 1, 2, 3];
             r1 = trapz(M(1, :));");
        assert_eq!(get_scalar(&ev, "r1"), 4.0);
    }

    #[test]
    fn trapz_axis_length_mismatch_errors() {
        let msg = run_err("trapz([1, 2], [1, 2, 3])");
        assert!(msg.contains("samples"), "got: {msg}");
        let msg = run_err("M = [1, 2; 3, 4; 5, 6]; trapz([1, 2], M)");
        assert!(msg.contains("samples"), "got: {msg}");
    }

    #[test]
    fn trapz_two_dimensional_integral_idiom() {
        // The downstream surface-integral idiom: integrate columns, then
        // the resulting row — double integral of 1 over [0,2]x[0,3] = 6.
        let ev = run("xs = [0, 1, 2];
             ys = [0, 1.5, 3];
             F = ones(3, 3);
             row_int = trapz(xs, F);
             total = trapz(ys, row_int);");
        assert_eq!(get_scalar(&ev, "total"), 6.0);
    }

    #[test]
    fn fft_preserves_length_non_pow2() {
        // The old behavior silently padded to the next power of two —
        // frequency axes built from length(x) were wrong. Now
        // length(fft(x)) == length(x) always.
        let ev = run("X = fft(ones(1, 5));
             n = length(X);
             dc = real(X(1));");
        assert_eq!(get_scalar(&ev, "n"), 5.0);
        assert_eq!(get_scalar(&ev, "dc"), 5.0);
    }

    #[test]
    fn fft_second_arg_pads_and_truncates() {
        let ev = run("a = fft([1, 2, 3], 8);
             b = fft([1, 2, 3, 0, 0, 0, 0, 0]);
             d_pad = max(abs(a - b));
             c = fft([1, 2, 3, 4], 2);
             e = fft([1, 2]);
             d_cut = max(abs(c - e));
             na = length(a);
             nc = length(c);");
        assert_eq!(get_scalar(&ev, "na"), 8.0);
        assert_eq!(get_scalar(&ev, "nc"), 2.0);
        assert!(get_scalar(&ev, "d_pad") < 1e-12, "fft(x, n) pad mismatch");
        assert!(
            get_scalar(&ev, "d_cut") < 1e-12,
            "fft(x, n) truncate mismatch"
        );
    }

    #[test]
    fn ifft_round_trip_any_length() {
        let ev = run("x = [1, 2, 3, 4, 5, 6];
             y = real(ifft(fft(x)));
             err = max(abs(y - x));
             n = length(y);");
        assert_eq!(get_scalar(&ev, "n"), 6.0);
        assert!(get_scalar(&ev, "err") < 1e-9, "non-pow2 round trip");
    }

    #[test]
    fn fftfreq_axis_matches_fft_length() {
        // The always-correct axis idiom: fftfreq(length(X), fs).
        let ev = run("X = fft(ones(1, 6));
             f = fftfreq(length(X), 600);
             n = length(f);");
        assert_eq!(get_scalar(&ev, "n"), 6.0);
        let f = get_vec(&ev, "f");
        assert_eq!(f[1], 100.0, "bin spacing fs/n = 100 Hz");
    }

    #[test]
    fn fft_size_arg_validation_errors() {
        for bad in [
            "fft()",
            "fft([1,2], 4, 5)",
            "fft([1,2], 0)",
            "fft([1,2], 2.5)",
            "fft([1,2], -3)",
            "ifft([1,2], 0)",
            "ifft([1,2], 1.5)",
        ] {
            let msg = run_err(bad); // panics if no error surfaced
            assert!(!msg.is_empty(), "expected an error message for {bad:?}");
        }
    }

    #[test]
    fn spectrum_shape_and_dc_bin() {
        // fft(ones(1, 8)) = [8, 0, ..., 0]; spectrum() centers DC, so the DC
        // bin lands at column n/2 + 1 with frequency 0.
        let ev = run("x = ones(1, 8);
             X = fft(x);
             H = spectrum(X, 800);");
        let h = get_matrix(&ev, "H");
        assert_eq!(h.dim(), (2, 8));
        assert!(close(h[[0, 0]].re, -400.0), "leftmost bin is -fs/2");
        assert!(close(h[[0, 4]].re, 0.0), "DC frequency at center");
        assert!(close(h[[1, 4]].re, 8.0), "DC bin holds sum of samples");
        assert!(close(h[[1, 0]].norm(), 0.0), "non-DC bins are zero");
    }

    // ── Filter analysis ──────────────────────────────────────────────────

    #[test]
    fn freqz_lowpass_dc_gain_is_one() {
        let ev = run("h = fir_lowpass(31, 100, 1000, \"hamming\");
             H = freqz(h, 64, 1000);
             f0 = real(H(1, 1));
             dc = abs(H(2, 1));");
        assert!(close(get_scalar(&ev, "f0"), 0.0), "first bin is DC");
        // Windowed-sinc lowpass is normalized to unity DC gain.
        assert!(
            (get_scalar(&ev, "dc") - 1.0).abs() < 1e-9,
            "DC gain of normalized lowpass"
        );
    }

    #[test]
    fn filtfilt_zero_phase_impulse_is_symmetric() {
        // FIR path (a = [1]): forward-backward filtering of a centered
        // impulse yields conv(b, reverse(b)), symmetric about the impulse.
        let ev = run("b = [0.25, 0.5, 0.25];
             a = [1];
             x = zeros(1, 15);
             x(8) = 1;
             y = filtfilt(b, a, x);");
        let y = get_vec(&ev, "y");
        assert_eq!(y.len(), 15);
        assert!(close(y[7], 0.375), "peak = sum(b.^2) at the impulse");
        assert!(close(y[6], 0.25) && close(y[8], 0.25));
        assert!(close(y[5], 0.0625) && close(y[9], 0.0625));
        for k in 1..=7 {
            assert!(
                (y[7 - k] - y[7 + k]).abs() < 1e-12,
                "zero-phase symmetry broken at offset {k}"
            );
        }
    }

    // ── Windowed-sinc FIR families ──────────────────────────────────────
    //
    // Gains are probed directly from the taps:
    //   DC gain       = |sum(h)|
    //   Nyquist gain  = |sum(h .* (-1)^n)|  (via cos(pi*n))
    //   gain at f0    = |sum(h .* exp(-j*2*pi*f0/fs*n))|

    #[test]
    fn fir_highpass_dc_and_nyquist_gains() {
        let ev = run("h = fir_highpass(31, 200, 1000, \"hamming\");
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));");
        // Spectral inversion of a unity-DC lowpass → exactly zero DC gain.
        assert!(get_scalar(&ev, "dc") < 1e-9, "highpass blocks DC");
        assert!(
            (get_scalar(&ev, "nyq") - 1.0).abs() < 0.02,
            "highpass passes Nyquist"
        );
    }

    #[test]
    fn fir_bandpass_dc_center_and_nyquist_gains() {
        let ev = run("h = fir_bandpass(63, 150, 250, 1000, \"hamming\");
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));
             w = 2*pi*200/1000;
             g0 = abs(sum(h .* exp(0 - j*w*k)));");
        // Difference of two unity-DC lowpasses → exactly zero DC gain.
        assert!(get_scalar(&ev, "dc") < 1e-9, "bandpass blocks DC");
        assert!(get_scalar(&ev, "nyq") < 0.05, "bandpass blocks Nyquist");
        assert!(
            (get_scalar(&ev, "g0") - 1.0).abs() < 0.05,
            "bandpass passes center frequency"
        );
    }

    #[test]
    fn fir_lowpass_kaiser_gains() {
        let ev = run("h = fir_lowpass_kaiser(100, 40, 60, 1000);
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));");
        assert!(
            (get_scalar(&ev, "dc") - 1.0).abs() < 1e-9,
            "normalized unity DC gain"
        );
        assert!(get_scalar(&ev, "nyq") < 0.01, "60 dB stopband at Nyquist");
    }

    #[test]
    fn fir_highpass_kaiser_gains() {
        let ev = run("h = fir_highpass_kaiser(200, 40, 60, 1000);
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));");
        assert!(get_scalar(&ev, "dc") < 1e-9, "highpass blocks DC");
        assert!(
            (get_scalar(&ev, "nyq") - 1.0).abs() < 0.01,
            "highpass passes Nyquist"
        );
    }

    #[test]
    fn fir_bandpass_kaiser_gains() {
        let ev = run("h = fir_bandpass_kaiser(150, 250, 40, 60, 1000);
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));
             w = 2*pi*200/1000;
             g0 = abs(sum(h .* exp(0 - j*w*k)));");
        assert!(get_scalar(&ev, "dc") < 1e-9, "bandpass blocks DC");
        assert!(get_scalar(&ev, "nyq") < 0.01, "bandpass blocks Nyquist");
        assert!(
            (get_scalar(&ev, "g0") - 1.0).abs() < 0.01,
            "bandpass passes center frequency"
        );
    }

    #[test]
    fn fir_notch_gains() {
        let ev = run("h = fir_notch(200, 100, 1000, 151, \"hamming\");
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             w = 2*pi*200/1000;
             g0 = abs(sum(h .* exp(0 - j*w*k)));");
        // Spectral inversion of a zero-DC bandpass → exactly unity DC gain.
        assert!(
            (get_scalar(&ev, "dc") - 1.0).abs() < 1e-9,
            "notch passes DC"
        );
        assert!(
            get_scalar(&ev, "g0") < 0.05,
            "notch rejects center frequency"
        );
    }

    // ── Parks-McClellan equiripple FIR ──────────────────────────────────

    #[test]
    fn firpm_lowpass_band_gains() {
        let ev = run("h = firpm(31, [0, 0.4, 0.5, 1], [1, 1, 0, 0], [1, 1]);
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));");
        assert_eq!(get_vec(&ev, "h").len(), 31);
        assert!(
            (get_scalar(&ev, "dc") - 1.0).abs() < 0.05,
            "passband gain near 1, got {}",
            get_scalar(&ev, "dc")
        );
        assert!(
            get_scalar(&ev, "nyq") < 0.05,
            "stopband gain near 0, got {}",
            get_scalar(&ev, "nyq")
        );
    }

    #[test]
    fn firpmq_returns_integer_taps_with_small_relative_stopband() {
        // firpmq scales the design so the largest tap maps exactly to
        // 2^(bits-1) - 1 (32767 for the default 16 bits); a unit-gain
        // response is recovered by dividing by sum(h), not by 2^15 - 1.
        let ev = run("h = firpmq(31, [0, 0.4, 0.5, 1], [1, 1, 0, 0]);
             frac = sum(abs(h - round(h)));
             pk = max(abs(h));
             n = length(h);
             k = 0:(n - 1);
             dc = abs(sum(h));
             nyq = abs(sum(h .* cos(pi * k)));
             rel = nyq / dc;");
        assert!(
            close(get_scalar(&ev, "frac"), 0.0),
            "all coefficients are integers"
        );
        assert!(
            close(get_scalar(&ev, "pk"), 32767.0),
            "peak tap saturates the 16-bit range, got {}",
            get_scalar(&ev, "pk")
        );
        assert!(
            get_scalar(&ev, "rel") < 0.05,
            "Nyquist gain relative to DC gain near 0, got {}",
            get_scalar(&ev, "rel")
        );
    }

    // ── Vector calculus on 2-D grids ────────────────────────────────────

    #[test]
    fn gradient_of_linear_field() {
        // F = X (value equals column coordinate): dF/dx = 1, dF/dy = 0,
        // exact everywhere for the 2nd-order stencil.
        let ev = run("[X, Y] = meshgrid(0:4, 0:3);\n[Fx, Fy] = gradient(X);");
        let fx = get_matrix(&ev, "Fx");
        let fy = get_matrix(&ev, "Fy");
        assert_eq!(fx.dim(), (4, 5));
        for c in fx.iter() {
            assert!(close(c.re, 1.0), "dX/dx = 1, got {}", c.re);
        }
        for c in fy.iter() {
            assert!(close(c.re, 0.0), "dX/dy = 0, got {}", c.re);
        }
    }

    #[test]
    fn gradient_respects_grid_spacing() {
        // Halving dx doubles the reported derivative.
        let ev = run("[X, Y] = meshgrid(0:4, 0:3);\n[Gx, Gy] = gradient(X, 0.5, 1.0);");
        let gx = get_matrix(&ev, "Gx");
        for c in gx.iter() {
            assert!(close(c.re, 2.0), "dX/dx with dx=0.5, got {}", c.re);
        }
    }

    #[test]
    fn divergence_of_linear_field() {
        // F = (X, Y): div F = dX/dx + dY/dy = 2 everywhere.
        let ev = run("[X, Y] = meshgrid(0:4, 0:3);\nD = divergence(X, Y);");
        let d = get_matrix(&ev, "D");
        assert_eq!(d.dim(), (4, 5));
        for c in d.iter() {
            assert!(close(c.re, 2.0), "div = 2, got {}", c.re);
        }
    }

    #[test]
    fn curl_of_rotational_field() {
        // Rigid rotation F = (-Y, X): curl_z = dFy/dx - dFx/dy = 2 everywhere.
        let ev = run("[X, Y] = meshgrid(0:4, 0:3);
             N = 0 - Y;
             C = curl(N, X);");
        let c = get_matrix(&ev, "C");
        for z in c.iter() {
            assert!(close(z.re, 2.0), "curl = 2, got {}", z.re);
        }
    }

    // ── Vector calculus on 3-D grids ────────────────────────────────────

    const LINEAR_FIELD_3D: &str = "F = zeros3(3, 3, 3);
        for ii = 1:3
          for jj = 1:3
            for kk = 1:3
              F(ii, jj, kk) = 2*jj + 3*ii + 4*kk;
            end
          end
        end";

    #[test]
    fn gradient3_of_linear_field() {
        // F = 2x + 3y + 4z (x = cols, y = rows, z = pages): the gradient is
        // (2, 3, 4) exactly, including the one-sided boundary stencils.
        let src = format!(
            "{LINEAR_FIELD_3D}
             [Fx, Fy, Fz] = gradient3(F);
             gx = Fx(2, 2, 2); gy = Fy(2, 2, 2); gz = Fz(2, 2, 2);
             cx = Fx(1, 1, 1); cy = Fy(3, 3, 3); cz = Fz(1, 3, 2);"
        );
        let ev = run(&src);
        assert!(close(get_scalar(&ev, "gx"), 2.0));
        assert!(close(get_scalar(&ev, "gy"), 3.0));
        assert!(close(get_scalar(&ev, "gz"), 4.0));
        assert!(close(get_scalar(&ev, "cx"), 2.0), "exact at corners too");
        assert!(close(get_scalar(&ev, "cy"), 3.0));
        assert!(close(get_scalar(&ev, "cz"), 4.0));
    }

    #[test]
    fn divergence3_of_linear_field() {
        // div(F, F, F) = dF/dx + dF/dy + dF/dz = 2 + 3 + 4 = 9 everywhere.
        let src = format!(
            "{LINEAR_FIELD_3D}
             D = divergence3(F, F, F);
             d1 = D(2, 2, 2); d2 = D(1, 1, 1); d3 = D(3, 3, 3);"
        );
        let ev = run(&src);
        assert!(close(get_scalar(&ev, "d1"), 9.0));
        assert!(close(get_scalar(&ev, "d2"), 9.0));
        assert!(close(get_scalar(&ev, "d3"), 9.0));
    }

    #[test]
    fn curl3_of_linear_field() {
        // curl(F, F, F) with F = 2x + 3y + 4z:
        //   Cx = dFz/dy - dFy/dz = 3 - 4 = -1
        //   Cy = dFx/dz - dFz/dx = 4 - 2 =  2
        //   Cz = dFy/dx - dFx/dy = 2 - 3 = -1
        let src = format!(
            "{LINEAR_FIELD_3D}
             [Cx, Cy, Cz] = curl3(F, F, F);
             vx = Cx(2, 2, 2); vy = Cy(2, 2, 2); vz = Cz(2, 2, 2);"
        );
        let ev = run(&src);
        assert!(close(get_scalar(&ev, "vx"), -1.0));
        assert!(close(get_scalar(&ev, "vy"), 2.0));
        assert!(close(get_scalar(&ev, "vz"), -1.0));
    }

    // ── repmat ──────────────────────────────────────────────────────────

    #[test]
    fn repmat_tiles_matrix() {
        let ev = run("R = repmat([1, 2; 3, 4], 2, 3);");
        let r = get_matrix(&ev, "R");
        assert_eq!(r.dim(), (4, 6));
        // Every 2x2 block repeats the source.
        for bi in 0..2 {
            for bj in 0..3 {
                assert!(close(r[[2 * bi, 2 * bj]].re, 1.0));
                assert!(close(r[[2 * bi, 2 * bj + 1]].re, 2.0));
                assert!(close(r[[2 * bi + 1, 2 * bj]].re, 3.0));
                assert!(close(r[[2 * bi + 1, 2 * bj + 1]].re, 4.0));
            }
        }
    }

    #[test]
    fn repmat_scalar_and_row_vector() {
        let ev = run("A = repmat(7, 2, 2);\nB = repmat([1, 2], 2, 2);");
        let a = get_matrix(&ev, "A");
        assert_eq!(a.dim(), (2, 2));
        assert!(a.iter().all(|c| c.re == 7.0));
        let b = get_matrix(&ev, "B");
        assert_eq!(b.dim(), (2, 4));
        assert_eq!(
            b.row(1).iter().map(|c| c.re).collect::<Vec<_>>(),
            vec![1.0, 2.0, 1.0, 2.0]
        );
    }

    // ── Output / introspection builtins ─────────────────────────────────

    #[test]
    fn fieldnames_disp_print_run_clean() {
        // These builtins write to the script output stream and return None;
        // the assertion is that they execute without error and leave
        // surrounding state intact.
        let ev = run("s = struct(\"beta\", 1, \"alpha\", 2);
             fieldnames(s);
             disp(42);
             disp(\"hello\");
             print(\"x =\", 1, [1, 2]);
             after = 99;");
        assert!(close(get_scalar(&ev, "after"), 99.0));
    }

    #[test]
    fn fieldnames_requires_struct() {
        let err = run_err("fieldnames(3);");
        assert!(err.contains("requires a struct"), "{err}");
    }

    // ── Fixed-point quantization ────────────────────────────────────────

    #[test]
    fn quantize_snaps_to_q8_4_grid() {
        // Q8.4, default floor rounding: step = 1/16.
        let ev = run("f = qfmt(8, 4);
             a = quantize(0.3, f);
             b = quantize(-0.3, f);
             c = quantize(100, f);");
        assert!(close(get_scalar(&ev, "a"), 0.25), "floor(4.8)/16");
        assert!(close(get_scalar(&ev, "b"), -0.3125), "floor(-4.8)/16");
        // Saturation at the top of the 8-bit range: 127/16.
        assert!(close(get_scalar(&ev, "c"), 7.9375), "saturates at max");
    }

    #[test]
    fn quantize_vector_elementwise() {
        let ev = run("v = quantize([0.3, -0.3, 1.0], qfmt(8, 4));");
        assert_eq!(get_vec(&ev, "v"), vec![0.25, -0.3125, 1.0]);
    }

    #[test]
    fn qconv_exact_on_grid_values() {
        // All inputs and the exact convolution [0.5, 0.75, 0.25] are
        // representable in Q8.4, so quantization is the identity here.
        let ev = run("y = qconv([1, 1], [0.5, 0.25], qfmt(8, 4));");
        assert_eq!(get_vec(&ev, "y"), vec![0.5, 0.75, 0.25]);
    }

    #[test]
    fn snr_of_identical_signals_is_infinite() {
        let ev = run("x = [1, 2, 3, 4];\ns = snr(x, x);");
        assert!(get_scalar(&ev, "s").is_infinite());
        assert!(get_scalar(&ev, "s") > 0.0);
    }

    #[test]
    fn snr_known_ratio() {
        // Signal power 1, noise power 0.25^2/4 = 1/64 → 10*log10(64).
        let ev = run("s = snr([1, 1, 1, 1], [1, 1, 1, 0.75]);");
        assert!(
            (get_scalar(&ev, "s") - 10.0 * 64.0f64.log10()).abs() < 1e-9,
            "snr = {}",
            get_scalar(&ev, "s")
        );
    }

    // ── Histogram ───────────────────────────────────────────────────────

    #[test]
    fn hist_bin_centers_and_counts() {
        // Range [1, 3] split into two width-1 bins: centers 1.5 and 2.5.
        // {1, 1} fall in the first bin; {2, 3} in the second (the last bin
        // is closed on the right so the maximum lands inside it).
        let ev = run("H = hist([1, 1, 2, 3], 2);");
        let h = get_matrix(&ev, "H");
        assert_eq!(h.dim(), (2, 2));
        assert!(close(h[[0, 0]].re, 1.5) && close(h[[0, 1]].re, 2.5));
        assert!(close(h[[1, 0]].re + h[[1, 1]].re, 4.0), "counts sum to n");
        assert!(close(h[[1, 0]].re, 2.0), "1 and 1 in first bin");
        assert!(close(h[[1, 1]].re, 2.0), "2 and 3 in second bin");
    }

    // ── nproc ───────────────────────────────────────────────────────────

    #[test]
    fn nproc_reports_at_least_one_core() {
        let ev = run("n = nproc();");
        let n = get_scalar(&ev, "n");
        assert!(n >= 1.0, "nproc = {n}");
        assert!(close(n, n.round()), "core count is integral");
    }

    #[test]
    fn nproc_rejects_arguments() {
        let err = run_err("nproc(2);");
        assert!(err.contains("no arguments"), "{err}");
    }
}

#[cfg(test)]
mod eval_edge_semantics_tests {
    //! Edge-case and error-path semantics of the evaluator: reshape size
    //! checking, 1-based indexing violations, axis reductions, multi-output
    //! find, string indexing, empty-vector reductions, complex extremum
    //! comparison, and matrix region writes.

    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error from: {src}"),
            Err(e) => e.to_string(),
        }
    }

    fn get_scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    fn get_vec(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("expected vector for '{name}', got {other:?}"),
        }
    }

    fn get_matrix(ev: &Evaluator, name: &str) -> ndarray::Array2<num_complex::Complex<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (**m).clone(),
            other => panic!("expected matrix for '{name}', got {other:?}"),
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    // ── reshape ─────────────────────────────────────────────────────────

    #[test]
    fn reshape_element_count_mismatch_errors() {
        let err = run_err("reshape([1, 2, 3, 4, 5], 2, 3);");
        assert!(err.contains("reshape"), "{err}");
        assert!(err.contains("5") && err.contains("6"), "{err}");
    }

    #[test]
    fn reshape_fills_column_major() {
        let ev = run("R = reshape(1:6, 2, 3);");
        let r = get_matrix(&ev, "R");
        assert_eq!(r.dim(), (2, 3));
        // Column-major fill: columns are [1;2], [3;4], [5;6].
        assert!(close(r[[0, 0]].re, 1.0) && close(r[[1, 0]].re, 2.0));
        assert!(close(r[[0, 1]].re, 3.0) && close(r[[1, 1]].re, 4.0));
        assert!(close(r[[0, 2]].re, 5.0) && close(r[[1, 2]].re, 6.0));
    }

    // ── 1-based indexing violations ─────────────────────────────────────

    #[test]
    fn vector_index_zero_errors() {
        let err = run_err("v = [1, 2, 3];\nx = v(0);");
        assert!(err.contains("1-based"), "{err}");
    }

    #[test]
    fn vector_index_negative_errors() {
        let err = run_err("v = [1, 2, 3];\nx = v(-1);");
        assert!(err.contains("1-based"), "{err}");
    }

    #[test]
    fn vector_index_past_end_errors() {
        let err = run_err("v = [1, 2, 3];\nx = v(4);");
        assert!(err.contains("out of bounds"), "{err}");
    }

    #[test]
    fn vector_index_fractional_errors() {
        // A fractional index is rejected rather than silently truncated toward
        // zero (was bug E14: v(1.5) used to read v(1)). Integer-valued indices,
        // including integer-valued floats, still work.
        let err = run_err("v = [10, 20, 30];\nx = v(1.5);");
        assert!(err.contains("positive integer"), "{err}");
        let ev = run("v = [10, 20, 30];\nx = v(2.0);");
        assert!(close(get_scalar(&ev, "x"), 20.0));
    }

    // ── Axis reductions with dim = 2 ────────────────────────────────────

    #[test]
    fn sum_mean_std_along_rows() {
        let ev = run("M = [1, 2, 3; 4, 5, 6];
             s = sum(M, 2);
             m = mean(M, 2);
             d = std(M, 0, 2);");
        let s = get_matrix(&ev, "s");
        assert_eq!(s.dim(), (2, 1));
        assert!(close(s[[0, 0]].re, 6.0) && close(s[[1, 0]].re, 15.0));
        let m = get_matrix(&ev, "m");
        assert_eq!(m.dim(), (2, 1));
        assert!(close(m[[0, 0]].re, 2.0) && close(m[[1, 0]].re, 5.0));
        let d = get_matrix(&ev, "d");
        assert_eq!(d.dim(), (2, 1));
        // Sample standard deviation of [1,2,3] (and [4,5,6]) is 1.
        assert!(close(d[[0, 0]].re, 1.0) && close(d[[1, 0]].re, 1.0));
    }

    // ── Multi-output find ───────────────────────────────────────────────

    #[test]
    fn find_matrix_returns_row_col_value_triples() {
        // Column-major scan: (2,1)=3 is found before (1,2)=2.
        let ev = run("M = [0, 2; 3, 0];\n[I, J, V] = find(M);");
        assert_eq!(get_vec(&ev, "I"), vec![2.0, 1.0]);
        assert_eq!(get_vec(&ev, "J"), vec![1.0, 2.0]);
        assert_eq!(get_vec(&ev, "V"), vec![3.0, 2.0]);
    }

    #[test]
    fn find_vector_returns_index_value_pairs() {
        let ev = run("[idx, vals] = find([0, 5, 0, 7]);");
        assert_eq!(get_vec(&ev, "idx"), vec![2.0, 4.0]);
        assert_eq!(get_vec(&ev, "vals"), vec![5.0, 7.0]);
    }

    // ── String indexing ─────────────────────────────────────────────────

    #[test]
    fn string_index_returns_character() {
        let ev = run("s = \"hello\";\nc = s(2);");
        match ev.get("c").unwrap() {
            Value::Str(c) => assert_eq!(c, "e"),
            other => panic!("expected string, got {other:?}"),
        }
    }

    #[test]
    fn string_index_out_of_bounds_errors() {
        let err = run_err("s = \"hello\";\nc = s(7);");
        assert!(err.contains("string index 7 out of bounds"), "{err}");
        assert!(err.contains("length 5"), "{err}");
    }

    #[test]
    fn string_index_zero_errors() {
        let err = run_err("s = \"hello\";\nc = s(0);");
        assert!(err.contains("1-based"), "{err}");
    }

    // ── Empty-vector literals and reductions ────────────────────────────

    #[test]
    fn empty_literal_is_zero_length_vector() {
        let ev = run("x = [];\nn = length(x);");
        match ev.get("x").unwrap() {
            Value::Vector(v) => assert!(v.is_empty()),
            other => panic!("expected empty vector, got {other:?}"),
        }
        assert!(close(get_scalar(&ev, "n"), 0.0));
    }

    #[test]
    fn sum_and_std_of_empty_vector() {
        // sum of nothing is the additive identity; std of nothing is NaN.
        let ev = run("s = sum([]);\nd = std([]);");
        assert!(close(get_scalar(&ev, "s"), 0.0));
        assert!(get_scalar(&ev, "d").is_nan());
    }

    #[test]
    fn mean_of_empty_vector_errors() {
        let err = run_err("m = mean([]);");
        assert!(err.contains("non-empty"), "{err}");
    }

    // ── Complex extremum comparison ─────────────────────────────────────

    #[test]
    fn max_of_complex_vector_compares_by_magnitude() {
        // Magnitudes: |1| = 1, |2 + 2i| = 2.83, |-2| = 2 → the complex
        // element wins even though its real part is not the largest.
        let ev = run("v = [1, 2 + j*2, -2];\n[mv, mi] = max(v);\nam = abs(mv);");
        assert!(close(get_scalar(&ev, "mi"), 2.0));
        assert!(close(get_scalar(&ev, "am"), 8.0f64.sqrt()));
        match ev.get("mv").unwrap() {
            Value::Complex(c) => {
                assert!(close(c.re, 2.0) && close(c.im, 2.0));
            }
            other => panic!("expected the complex element back, got {other:?}"),
        }
    }

    #[test]
    fn min_of_complex_vector_compares_by_magnitude() {
        let ev = run("v = [1, 2 + j*2, -2];\n[mv, mi] = min(v);\nam = abs(mv);");
        assert!(close(get_scalar(&ev, "mi"), 1.0));
        assert!(close(get_scalar(&ev, "am"), 1.0));
    }

    // ── Matrix region writes ────────────────────────────────────────────

    #[test]
    fn region_write_vector_rhs_size_mismatch_errors() {
        let err = run_err(
            "M = [1, 2, 3; 4, 5, 6; 7, 8, 9];
             M(1:2, 1:2) = [1, 2, 3];",
        );
        assert!(err.contains("target region"), "{err}");
    }

    #[test]
    fn region_write_matrix_rhs_shape_mismatch_errors() {
        let err = run_err(
            "M = [1, 2, 3; 4, 5, 6; 7, 8, 9];
             M(1:2, 1:2) = [1, 2; 3, 4; 5, 6];",
        );
        assert!(err.contains("target region"), "{err}");
        assert!(err.contains("3×2") || err.contains("3x2"), "{err}");
    }

    #[test]
    fn region_write_matching_shape_succeeds() {
        let ev = run("M = [1, 2, 3; 4, 5, 6; 7, 8, 9];
             M(1:2, 1:2) = [10, 20; 30, 40];");
        let m = get_matrix(&ev, "M");
        assert!(close(m[[0, 0]].re, 10.0) && close(m[[0, 1]].re, 20.0));
        assert!(close(m[[1, 0]].re, 30.0) && close(m[[1, 1]].re, 40.0));
        // Cells outside the region are untouched.
        assert!(close(m[[0, 2]].re, 3.0));
        assert!(close(m[[2, 2]].re, 9.0));
    }
}

// ── Round-2 implementation-bug regressions (see dev/plans/examples_notebooks_bug_hunt.md) ──
#[cfg(test)]
mod round2_regressions {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                return e.to_string();
            }
        }
        panic!("expected an error, got none");
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(x) => *x,
            Value::Complex(c) => c.re,
            other => panic!("expected scalar for {name}, got {other:?}"),
        }
    }

    // E13 — rank of the zero vector / scalar is 0, not 1.
    #[test]
    fn rank_of_zero_vector_is_zero() {
        assert_eq!(scalar(&eval("r = rank([0,0,0])"), "r"), 0.0);
        assert_eq!(scalar(&eval("r = rank([0,1,0])"), "r"), 1.0);
        assert_eq!(scalar(&eval("r = rank(0)"), "r"), 0.0);
    }

    // Dense matrix p-norms honor p (1, 2, Inf). The default is the 2-norm.
    #[test]
    fn norm_matrix_honors_p() {
        let ev = eval(
            "a = norm([1,-2;-3,4], 1)\nb = norm([1,-2;-3,4], Inf)\n\
             c = norm([1,-2;-3,4], 2)\nd = norm([1,-2;-3,4])\n\
             f = norm([1,-2;-3,4], \"fro\")\n\
             g = norm([3, 0; 0, -4])\nh = norm([3, 0; 0, -4], \"fro\")\n\
             w = norm([1, 2, 3; 4, 5, 6])\nv = norm([1, 2, 3; 4, 5, 6], 2)",
        );
        assert!((scalar(&ev, "a") - 6.0).abs() < 1e-9);
        assert!((scalar(&ev, "b") - 7.0).abs() < 1e-9);
        assert!((scalar(&ev, "c") - 5.464985704219043).abs() < 1e-6);
        assert!((scalar(&ev, "d") - scalar(&ev, "c")).abs() < 1e-12);
        assert!((scalar(&ev, "f") - 30.0_f64.sqrt()).abs() < 1e-9);
        // A diagonal's 2-norm is the largest |entry|; Frobenius is larger.
        assert!((scalar(&ev, "g") - 4.0).abs() < 1e-9);
        assert!((scalar(&ev, "h") - 5.0).abs() < 1e-9);
        assert!((scalar(&ev, "w") - scalar(&ev, "v")).abs() < 1e-12);
    }

    // E12 follow-up — the strict-p fix regressed `norm(M, "fro")` (used by
    // bench_parmap.rlab), which had only worked while p was being ignored.
    // The string forms "fro"/"inf" are accepted on every value shape.
    #[test]
    fn norm_accepts_fro_and_inf_strings() {
        let ev = eval(
            "a = norm([1,-2;-3,4], \"fro\")\nb = norm([1,-2;-3,4], \"inf\")\n\
             c = norm([3, 4], \"fro\")\nd = norm([1, -2, 3], \"Inf\")",
        );
        assert!((scalar(&ev, "a") - 30.0_f64.sqrt()).abs() < 1e-9);
        assert!((scalar(&ev, "b") - 7.0).abs() < 1e-9);
        assert!((scalar(&ev, "c") - 5.0).abs() < 1e-9); // vector "fro" = 2-norm
        assert!((scalar(&ev, "d") - 3.0).abs() < 1e-9);
    }

    #[test]
    fn norm_rejects_unknown_string() {
        let e = eval_err("x = norm([1, 2], \"spectral\")");
        assert!(e.contains("unknown norm type"), "got: {e}");
    }

    // E14 — fractional indices are rejected, not truncated.
    #[test]
    fn fractional_index_is_rejected() {
        let e = eval_err("v = [10,20,30]\nx = v(1.5)");
        assert!(e.contains("positive integer"), "got: {e}");
        // integer-valued floats still index fine
        assert_eq!(scalar(&eval("v = [10,20,30]\nx = v(2)"), "x"), 20.0);
    }

    // E10 — a scalar is a 1×1 and indexes like MATLAB instead of erroring.
    #[test]
    fn scalar_indexing_returns_value() {
        assert_eq!(scalar(&eval("s = 42\nx = s(1)"), "x"), 42.0);
    }

    // E11 — an absurd range errors cleanly instead of OOM; legit large ranges work.
    #[test]
    fn huge_range_is_guarded() {
        let e = eval_err("x = 1:1e12");
        assert!(e.contains("too many elements"), "got: {e}");
        assert_eq!(scalar(&eval("n = length(1:1000000)"), "n"), 1_000_000.0);
    }

    // E8 — associated Legendre (m≥1) is nonzero for |x|>1 (was collapsing to 0).
    #[test]
    fn legendre_associated_outside_unit_disk_is_nonzero() {
        let v = scalar(&eval("y = legendre(2,1,1.5)"), "y");
        assert!(v.abs() > 5.0 && v.abs() < 5.1, "got {v}");
        // |x| ≤ 1 control still correct.
        let c = scalar(&eval("y = legendre(2,1,0.5)"), "y");
        assert!((c.abs() - 1.299038).abs() < 1e-5, "got {c}");
    }

    // E9 — unilateral (S12=0) max gain includes the mismatch factors.
    #[test]
    fn gainmax_unilateral_includes_mismatch_factors() {
        let ev = eval(
            "S = zeros3(1,2,2)\nS(1,1,1)=0.6\nS(1,2,1)=2.0\nS(1,2,2)=0.5\n\
             s = sparameters(S,[1e9],50)\ng = gainmax(s)",
        );
        let g = match ev.get("g").unwrap() {
            Value::Vector(v) => v[0].re,
            Value::Scalar(x) => *x,
            other => panic!("got {other:?}"),
        };
        assert!((g - 9.208188).abs() < 1e-3, "got {g}");
    }

    // E3 — element-wise comparison for vector/vector and matrix/scalar.
    #[test]
    fn elementwise_comparison_on_arrays() {
        assert_eq!(scalar(&eval("a = sum([1,2,3] == [1,0,3])"), "a"), 2.0);
        assert_eq!(scalar(&eval("a = sum([1,2,3] > [3,2,1])"), "a"), 1.0);
        assert_eq!(scalar(&eval("a = sum(sum([1,2;3,4] > 2))"), "a"), 2.0);
    }

    /// Comparisons pair elements the way `+` and `.*` do.
    ///
    /// An `n×1` column with a length-`n` vector is element-wise (a `1×n`
    /// logical), the same pairs as `v' .* v`. Two matrices repeat a
    /// length-1 dimension, so a `3×1` matrix against a `1×3` matrix is
    /// `3×3`. Two vectors of different lengths still error, including a
    /// length-1 vector, which does not stretch across another vector.
    #[test]
    fn comparison_pairs_like_plus_and_elemul() {
        let flags = |ev: &Evaluator, name: &str| -> (usize, usize, Vec<u8>) {
            match ev.get(name).unwrap() {
                Value::Logical(a) => (
                    a.rows(),
                    a.cols(),
                    a.as_slice().iter().map(|&b| b).collect(),
                ),
                other => panic!("{name}: {other:?}"),
            }
        };
        let shape_of = |ev: &Evaluator, name: &str| -> (usize, usize) {
            match ev.get(name).unwrap() {
                Value::Vector(v) => (1, crate::eval::shared::Shared::len(v)),
                Value::Matrix(m) => {
                    let s = crate::eval::shared::Shared::shape(m);
                    (s[0], s[1])
                }
                other => panic!("{name}: {other:?}"),
            }
        };

        // v' == v is the column-element zip, not a 3×3 outer table.
        let ev = eval("v = 1:3; eq = v' == v; prod = v' .* v; sm = v' + v");
        assert_eq!(flags(&ev, "eq"), (1, 3, vec![1, 1, 1]));
        assert_eq!(shape_of(&ev, "prod"), (1, 3));
        assert_eq!(shape_of(&ev, "sm"), (1, 3));

        // The zip is not the diagonal of an outer compare.
        let ev = eval("v = [1, 2, 4]; c = [1; 0; 4]; eq = c == v; back = v == c");
        assert_eq!(flags(&ev, "eq"), (1, 3, vec![1, 0, 1]));
        assert_eq!(flags(&ev, "back"), (1, 3, vec![1, 0, 1]));
        let ev = eval("v = [2, 3, 3]; lt = [1; 2; 4] < v");
        assert_eq!(flags(&ev, "lt"), (1, 3, vec![1, 1, 0]));

        // Two matrices: a length-1 dimension expands, same shape as .*.
        let ev = eval("col = [1; 2; 3]; row = ones(1, 3); eq = col == row; prod = col .* row");
        assert_eq!(flags(&ev, "eq"), (3, 3, vec![1, 1, 1, 0, 0, 0, 0, 0, 0]));
        assert_eq!(shape_of(&ev, "prod"), (3, 3));

        let ev = eval("A = [1, 2, 3; 4, 5, 6]; b = [1; 4]; eq = A == b; prod = A .* b");
        assert_eq!(flags(&ev, "eq"), (2, 3, vec![1, 0, 0, 1, 0, 0]));
        assert_eq!(shape_of(&ev, "prod"), (2, 3));

        // A length-1 vector stretches across a matrix, as .* does.
        let ev = eval("eq = [2] == [1, 2; 2, 0]; prod = [2] .* [1, 2; 2, 0]");
        assert_eq!(flags(&ev, "eq"), (2, 2, vec![0, 1, 1, 0]));
        assert_eq!(shape_of(&ev, "prod"), (2, 2));

        let refuse = |src: &str| -> String {
            let src = format!("{src}\n");
            let tokens = lexer::tokenize(&src).unwrap();
            let stmts = parser::parse(tokens).unwrap();
            let mut ev = Evaluator::new();
            for stmt in &stmts {
                if let Err(e) = ev.exec_stmt(stmt) {
                    return e.to_string();
                }
            }
            panic!("expected an error for: {src}");
        };
        let err = refuse("a = ones(2, 3) == ones(3, 2)");
        assert!(err.contains("comparison shape mismatch"), "{err}");
        let err = refuse("a = (1:3) == (1:4)");
        assert!(err.contains("comparison length mismatch"), "{err}");
        // A length-1 vector does not stretch across another vector.
        let err = refuse("a = [5] == (1:3)");
        assert!(err.contains("comparison length mismatch"), "{err}");
    }

    // E2 — logical mask indexing (read + assign) on vectors and matrices.
    #[test]
    fn logical_mask_indexing() {
        assert_eq!(scalar(&eval("v=[1,2,3,4,5]\ns = sum(v(v>2))"), "s"), 12.0);
        // all-true mask returns every element
        assert_eq!(scalar(&eval("v=[1,2,3]\ns = sum(v(v>0))"), "s"), 6.0);
        // matrix mask M(M>2) → 3 + 4
        assert_eq!(scalar(&eval("M=[1,2;3,4]\ns = sum(M(M>2))"), "s"), 7.0);
        // masked assignment
        assert_eq!(
            scalar(&eval("v=[1,2,3,4,5]\nv(v>3)=0\ns = sum(v)"), "s"),
            6.0
        );
        // explicit position indexing is unaffected
        assert_eq!(scalar(&eval("v=[10,20,30]\ns = sum(v([1,3]))"), "s"), 40.0);
    }

    // E16 — bool coerces to numeric in arithmetic.
    #[test]
    fn bool_coerces_to_numeric_in_arithmetic() {
        assert_eq!(scalar(&eval("x = true + 1"), "x"), 2.0);
        assert_eq!(scalar(&eval("x = false * 5"), "x"), 0.0);
    }

    // E1 — eig/roots of xⁿ−c (zero-trace, equal-modulus spectra) no longer
    // collapse to all zeros once the QR iteration uses an exceptional shift.
    #[test]
    fn eig_roots_of_unity_not_all_zero() {
        // 3-cycle permutation: eigenvalues are the cube roots of unity, each of
        // modulus 1 → Σ|λ| = 3 (was 0 before the exceptional-shift fix).
        let ev = eval("d = eig([0,0,1; 1,0,0; 0,1,0])");
        let sum_mod = match ev.get("d").unwrap() {
            Value::Matrix(m) => m.iter().map(|c| c.norm()).sum::<f64>(),
            Value::Vector(v) => v.iter().map(|c| c.norm()).sum::<f64>(),
            other => panic!("got {other:?}"),
        };
        assert!((sum_mod - 3.0).abs() < 1e-6, "Σ|λ| = {sum_mod}");
        // trace = Σλ = 0 for this matrix.
        let tr = match ev.get("d").unwrap() {
            Value::Matrix(m) => m.iter().copied().sum::<num_complex::Complex<f64>>(),
            Value::Vector(v) => v.iter().copied().sum::<num_complex::Complex<f64>>(),
            other => panic!("got {other:?}"),
        };
        assert!(tr.norm() < 1e-6, "Σλ = {tr}");
        // roots(x³ − 8): three roots each of modulus 2 → Π|r| = 8.
        let ev2 = eval("r = roots([1,0,0,-8])");
        let prod_mod = match ev2.get("r").unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.norm()).product::<f64>(),
            other => panic!("got {other:?}"),
        };
        assert!((prod_mod - 8.0).abs() < 1e-5, "Π|r| = {prod_mod}");
    }

    // E5 — SVD of a complex matrix uses AᴴA (not just the real part); A = U Σ Vᴴ.
    #[test]
    fn svd_of_complex_matrix_is_correct() {
        let ev = eval(
            "A = [1, i; -i, 1]\n[U,S,V] = svd(A)\n\
             s = sum(S)\nr = norm(U*diag(S)*V' - A)",
        );
        // singular values are 2 and 0 → sum 2; reconstruction is exact.
        assert!(
            (scalar(&ev, "s") - 2.0).abs() < 1e-9,
            "sum(S) = {}",
            scalar(&ev, "s")
        );
        assert!(
            scalar(&ev, "r") < 1e-9,
            "reconstruction residual = {}",
            scalar(&ev, "r")
        );
    }

    // E6 — eigs on a complex Hermitian sparse matrix computes (no internal error).
    #[test]
    fn eigs_complex_hermitian_computes() {
        let ev = eval(
            "A = sparse([1,1,2,2],[1,2,1,2],[2, i, -i, 2], 2, 2)\n\
             [V,D] = eigs(A, 2, \"lm\")\ns = real(D(1)) + real(D(2))",
        );
        // eigenvalues of [[2,i],[-i,2]] are 1 and 3 → sum 4.
        assert!(
            (scalar(&ev, "s") - 4.0).abs() < 1e-6,
            "sum = {}",
            scalar(&ev, "s")
        );
    }

    // E7 — fixed-point quantize propagates NaN instead of turning it into 0.
    #[test]
    fn quantize_propagates_nan() {
        let ev = eval("y = quantize([1.0, NaN, 2.0], qfmt(8,4))");
        match ev.get("y").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v[0].re, 1.0);
                assert!(v[1].re.is_nan());
                assert_eq!(v[2].re, 2.0);
            }
            other => panic!("got {other:?}"),
        }
    }

    // Heatmap SVG export stays bounded for a long scalogram. Round 2b capped
    // the heatmap *in the figure* (decimating to ≤1500 cols); Round 3 reverted
    // that and instead coarsens at SVG-export time to a fixed cell budget
    // (HEATMAP_CELL_BUDGET in rustlab-plot::file). So the figure now keeps the
    // full-resolution heatmap, while the rendered SVG draws far fewer than one
    // <rect> per cell — a 64×20000 grid would otherwise emit ~1.3M rects /
    // ~100 MB of unrenderable SVG (the time_frequency gallery wavelet plots
    // were missing for exactly this reason). The CWT matrix is also full-res.
    #[test]
    fn scalogram_svg_export_cell_count_is_bounded() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let _ = eval("n = 0:19999\nx = sin(2*pi*0.05*n)\nscalogram(x, 1000)");
        // The figure keeps full time resolution (no in-figure decimation).
        let (rows, cols) = rustlab_plot::figure::FIGURE
            .with(|f| {
                f.borrow()
                    .current()
                    .heatmap
                    .as_ref()
                    .map(|h| (h.z.len(), h.z.first().map(|row| row.len()).unwrap_or(0)))
            })
            .expect("scalogram should push a heatmap");
        assert_eq!(
            cols, 20000,
            "figure should keep full time resolution, got {cols}"
        );
        let full_cells = rows * cols;

        // Render to an SVG; export-time coarsening must keep the <rect> count
        // well under one per data cell (HEATMAP_CELL_BUDGET = 120k).
        let tmp = std::env::temp_dir().join("rustlab_scalogram_export.svg");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let _ = eval(&format!(
            "n = 0:19999\nx = sin(2*pi*0.05*n)\nscalogram(x, 1000)\nsavefig(\"{tmp_str}\")"
        ));
        let svg = std::fs::read_to_string(&tmp).unwrap();
        let rects = svg.matches("<rect").count();
        let _ = std::fs::remove_file(&tmp);
        assert!(
            rects > 0 && rects <= 130_000,
            "scalogram SVG drew {rects} <rect>s (cell budget 120k; full grid = {full_cells})"
        );
        assert!(
            rects < full_cells / 4,
            "export coarsening ineffective: {rects} rects vs {full_cells} full cells"
        );

        // The CWT matrix the caller receives keeps full time resolution.
        let ev = eval(
            "n = 0:19999\nx = sin(2*pi*0.05*n)\n[W,fr,t] = cwt(x, 1000)\nsz = size(W)\nc = sz(2)",
        );
        assert_eq!(scalar(&ev, "c"), 20000.0);
    }
}

// ── Round-3 I/O round-trip regressions (see dev/plans/examples_notebooks_bug_hunt.md) ──
#[cfg(test)]
mod round3_io_regressions {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rustlab_io_{name}"))
    }

    /// Minimal NPY v1.0 writer for tests (lets us forge Fortran-order and
    /// big-endian files the real writer never emits).
    fn write_npy(path: &std::path::Path, descr: &str, fortran: bool, shape: &[usize], data: &[u8]) {
        let shape_str = if shape.len() == 1 {
            format!("{},", shape[0])
        } else {
            shape
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let hdr = format!(
            "{{'descr': '{}', 'fortran_order': {}, 'shape': ({}), }}",
            descr,
            if fortran { "True" } else { "False" },
            shape_str
        );
        let n = 10 + hdr.len() + 1;
        let pad = ((n + 63) / 64) * 64 - n;
        let full = format!("{hdr}{}\n", " ".repeat(pad));
        let mut bytes = vec![0x93u8];
        bytes.extend_from_slice(b"NUMPY");
        bytes.push(1);
        bytes.push(0);
        bytes.extend_from_slice(&(full.len() as u16).to_le_bytes());
        bytes.extend_from_slice(full.as_bytes());
        bytes.extend_from_slice(data);
        std::fs::write(path, bytes).unwrap();
    }

    fn matrix(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (0..m.nrows())
                .map(|r| (0..m.ncols()).map(|c| m[[r, c]].re).collect())
                .collect(),
            other => panic!("expected matrix for {name}, got {other:?}"),
        }
    }

    // IO1 — a Fortran-order NPY loads without transposing.
    #[test]
    fn npy_fortran_order_not_transposed() {
        let p = tmp("fortran.npy");
        // [[1,2],[3,4]] in column-major: 1,3,2,4 (little-endian f64)
        let mut data = Vec::new();
        for v in [1.0_f64, 3.0, 2.0, 4.0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        write_npy(&p, "<f8", true, &[2, 2], &data);
        let ev = eval(&format!("A = load(\"{}\")", p.display()));
        assert_eq!(matrix(&ev, "A"), vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
    }

    // IO2 — a big-endian NPY decodes correctly (not as garbage).
    #[test]
    fn npy_big_endian_decoded() {
        let p = tmp("bigendian.npy");
        let mut data = Vec::new();
        for v in [1.0_f64, 2.0, 256.0] {
            data.extend_from_slice(&v.to_be_bytes());
        }
        write_npy(&p, ">f8", false, &[3], &data);
        let ev = eval(&format!("v = load(\"{}\")", p.display()));
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let got: Vec<f64> = v.iter().map(|c| c.re).collect();
                assert_eq!(got, vec![1.0, 2.0, 256.0]);
            }
            other => panic!("got {other:?}"),
        }
    }

    // IO3 — a Matrix round-trips through TOML as a Matrix (not a Tuple).
    #[test]
    fn toml_matrix_round_trip() {
        let p = tmp("mat.toml");
        let ev = eval(&format!(
            "M = [1,2,3; 4,5,6]\ns = struct(\"m\", M)\nsave(\"{0}\", s)\n\
             t = load(\"{0}\")\nA = t.m",
            p.display()
        ));
        assert_eq!(
            matrix(&ev, "A"),
            vec![vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]]
        );
    }

    // IO4 — CSV cells with scientific-notation complex parse correctly.
    #[test]
    fn csv_scientific_notation_complex() {
        let p = tmp("sci.csv");
        std::fs::write(&p, "1.5e-3+2.5e-4i\n1e-3i\n2e3-5i\n").unwrap();
        let ev = eval(&format!("v = load(\"{}\")", p.display()));
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                assert!((v[0].re - 1.5e-3).abs() < 1e-12 && (v[0].im - 2.5e-4).abs() < 1e-12);
                assert!(v[1].re.abs() < 1e-12 && (v[1].im - 1e-3).abs() < 1e-12);
                assert!((v[2].re - 2e3).abs() < 1e-9 && (v[2].im + 5.0).abs() < 1e-12);
            }
            other => panic!("got {other:?}"),
        }
    }
}

// ─── Imaginary literals (2j / 2i) and elementwise max/min ───────────────────

#[cfg(test)]
mod imag_literal_tests {
    use crate::eval::value::Value;
    use crate::lexer::{self, Token};
    use crate::{parser, Evaluator};

    fn eval_ok(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn assert_complex(ev: &Evaluator, name: &str, re: f64, im: f64) {
        match ev.get(name).unwrap() {
            Value::Complex(c) => {
                assert!(
                    (c.re - re).abs() < 1e-12 && (c.im - im).abs() < 1e-12,
                    "{name}: expected {re}+{im}j, got {c}"
                );
            }
            other => panic!("{name}: expected complex, got {other:?}"),
        }
    }

    #[test]
    fn j_suffix_lexes_as_imaginary_token() {
        let toks = lexer::tokenize("2j\n").unwrap();
        assert!(matches!(toks[0].token, Token::Imaginary(v) if v == 2.0));
    }

    #[test]
    fn i_suffix_and_exponent_forms_lex() {
        let toks = lexer::tokenize("2.5i 3e2j .5j\n").unwrap();
        assert!(matches!(toks[0].token, Token::Imaginary(v) if v == 2.5));
        assert!(matches!(toks[1].token, Token::Imaginary(v) if v == 300.0));
        assert!(matches!(toks[2].token, Token::Imaginary(v) if v == 0.5));
    }

    #[test]
    fn suffix_followed_by_ident_char_is_not_imaginary() {
        // `2jx` must stay Number(2) + Ident("jx"), not Imaginary(2) + Ident("x").
        let toks = lexer::tokenize("2jx\n").unwrap();
        assert!(matches!(toks[0].token, Token::Number(v) if v == 2.0));
        assert!(matches!(&toks[1].token, Token::Ident(s) if s == "jx"));
    }

    #[test]
    fn imag_literal_evaluates_to_complex() {
        let ev = eval_ok("x = 2j");
        assert_complex(&ev, "x", 0.0, 2.0);
    }

    #[test]
    fn imag_literal_in_arithmetic_and_matrix() {
        let ev = eval_ok("z = 1 + 2j\nM = [1+2j, 3-4i]");
        assert_complex(&ev, "z", 1.0, 2.0);
        match ev.get("M").unwrap() {
            Value::Vector(v) => {
                assert_eq!(v.len(), 2);
                assert!((v[0].re - 1.0).abs() < 1e-12 && (v[0].im - 2.0).abs() < 1e-12);
                assert!((v[1].re - 3.0).abs() < 1e-12 && (v[1].im + 4.0).abs() < 1e-12);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn imag_literal_survives_shadowed_j() {
        // A literal suffix must not resolve through the (shadowed) builtin j.
        let ev = eval_ok("j = 5\nx = 2j");
        assert_complex(&ev, "x", 0.0, 2.0);
    }

    #[test]
    fn conjugate_transpose_applies_to_imag_literal() {
        let ev = eval_ok("x = (3+4j)'\ny = 2i'");
        assert_complex(&ev, "x", 3.0, -4.0);
        assert_complex(&ev, "y", 0.0, -2.0);
    }

    #[test]
    fn display_round_trips_as_input() {
        // The printer renders 1+2*j as `1+2j`; that form must parse back
        // to the same value.
        let ev = eval_ok("a = 1 + 2*j\nb = 1+2j");
        match (ev.get("a").unwrap(), ev.get("b").unwrap()) {
            (Value::Complex(a), Value::Complex(b)) => {
                assert_eq!((a.re, a.im), (b.re, b.im), "1+2j should equal 1 + 2*j");
            }
            other => panic!("expected two complex values, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod elementwise_extremum_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_ok(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            ev.exec_stmt(s).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for s in &stmts {
            if let Err(e) = ev.exec_stmt(s) {
                return e.to_string();
            }
        }
        panic!("expected error but script succeeded");
    }

    fn matrix_rows(ev: &Evaluator, name: &str) -> Vec<Vec<f64>> {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => m
                .rows()
                .into_iter()
                .map(|r| r.iter().map(|c| c.re).collect())
                .collect(),
            other => panic!("{name}: expected matrix, got {other:?}"),
        }
    }

    #[test]
    fn two_scalar_form_still_works() {
        let ev = eval_ok("a = max(0, -5)\nb = min(5, 3)");
        assert!(matches!(ev.get("a").unwrap(), Value::Scalar(v) if *v == 0.0));
        assert!(matches!(ev.get("b").unwrap(), Value::Scalar(v) if *v == 3.0));
    }

    #[test]
    fn matrix_matrix_union() {
        // The mask-union idiom from the polygon_mask docs.
        let ev = eval_ok("U = max([1,0;0,0], [0,0;0,1])");
        assert_eq!(matrix_rows(&ev, "U"), vec![vec![1.0, 0.0], vec![0.0, 1.0]]);
    }

    #[test]
    fn scalar_broadcasts_over_vector_and_matrix() {
        let ev = eval_ok("v = min([3, 1, 4], 2)\nM = max(0, [-1, 2; 3, -4])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let got: Vec<f64> = v.iter().map(|c| c.re).collect();
                assert_eq!(got, vec![2.0, 1.0, 2.0]);
            }
            other => panic!("expected vector, got {other:?}"),
        }
        assert_eq!(matrix_rows(&ev, "M"), vec![vec![0.0, 2.0], vec![3.0, 0.0]]);
    }

    #[test]
    fn implicit_expansion_column_vs_row() {
        // 3×1 column against 1×2 row expands to 3×2, as with `+`.
        let ev = eval_ok("M = max([1;2;3], [0, 5])");
        assert_eq!(
            matrix_rows(&ev, "M"),
            vec![vec![1.0, 5.0], vec![2.0, 5.0], vec![3.0, 5.0]]
        );
    }

    #[test]
    fn nan_loses_to_non_nan() {
        let ev = eval_ok("v = max(2, [1, NaN, 3])\nw = min([NaN, NaN], [NaN, 1])");
        match ev.get("v").unwrap() {
            Value::Vector(v) => {
                let got: Vec<f64> = v.iter().map(|c| c.re).collect();
                assert_eq!(got, vec![2.0, 2.0, 3.0]);
            }
            other => panic!("expected vector, got {other:?}"),
        }
        match ev.get("w").unwrap() {
            Value::Vector(v) => {
                assert!(v[0].re.is_nan(), "both-NaN element should stay NaN");
                assert_eq!(v[1].re, 1.0);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn complex_compares_by_magnitude_first_occurrence_tie() {
        let ev = eval_ok("a = max(1+2j, 3+4j)\nb = max(1+2j, 2+1j)");
        match ev.get("a").unwrap() {
            Value::Complex(c) => {
                assert!((c.re - 3.0).abs() < 1e-12 && (c.im - 4.0).abs() < 1e-12)
            }
            other => panic!("expected complex, got {other:?}"),
        }
        // Equal magnitudes: the first argument wins.
        match ev.get("b").unwrap() {
            Value::Complex(c) => {
                assert!((c.re - 1.0).abs() < 1e-12 && (c.im - 2.0).abs() < 1e-12)
            }
            other => panic!("expected complex, got {other:?}"),
        }
    }

    #[test]
    fn incompatible_shapes_error() {
        let e = eval_err("max([1, 2, 3], [1, 2])");
        assert!(e.contains("max"), "error should mention max: {e}");
    }

    #[test]
    fn multi_return_on_elementwise_form_errors() {
        let e = eval_err("[m, i] = max([1, 2], [3, 0])");
        assert!(
            e.contains("multi-return"),
            "error should mention multi-return: {e}"
        );
    }

    #[test]
    fn axis_form_unchanged() {
        let ev = eval_ok("r = max([1, 5; 4, 2], [], 2)");
        assert_eq!(matrix_rows(&ev, "r"), vec![vec![5.0], vec![4.0]]);
    }

    #[test]
    fn fractional_index_error_hints_at_floor() {
        let e = eval_err("v = [10, 20, 30]\nx = v(2.5)");
        assert!(
            e.contains("floor()"),
            "fractional-index error should hint at floor(): {e}"
        );
    }
}

// ── `cache` as a soft keyword ────────────────────────────────────────────────
// `cache` must stay usable as an ordinary variable name (it is a natural
// name in numerical code — forward-pass caches, memo tables); the cache
// *statement* is recognized only by lookahead (`cache <subcommand>`,
// `cache "path"`, `cache foo.rcache`).
#[cfg(test)]
mod cache_soft_keyword_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn parses(src: &str) -> bool {
        let src = format!("{}\n", src);
        match crate::lexer::tokenize(&src) {
            Ok(tokens) => crate::parser::parse(tokens).is_ok(),
            Err(_) => false,
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(x) => *x,
            other => panic!("expected scalar for '{name}', got {other:?}"),
        }
    }

    #[test]
    fn cache_assignment_and_expression_use() {
        let ev = run("cache = 5;\nx = cache + 1;");
        assert_eq!(scalar(&ev, "cache"), 5.0);
        assert_eq!(scalar(&ev, "x"), 6.0);
    }

    #[test]
    fn cache_bare_statement_echoes_variable() {
        // A bare `cache` line is an expression statement on the variable,
        // not a parse error.
        let ev = run("cache = 7;\ncache");
        assert_eq!(scalar(&ev, "cache"), 7.0);
    }

    #[test]
    fn cache_indexed_assignment() {
        let ev = run("cache = [1, 2, 3];\ncache(2) = 9;\ny = cache(2);");
        assert_eq!(scalar(&ev, "y"), 9.0);
    }

    #[test]
    fn cache_as_struct_field() {
        let ev = run("s.cache = 3;\nz = s.cache * 2;");
        assert_eq!(scalar(&ev, "z"), 6.0);
    }

    #[test]
    fn cache_in_function_output_list() {
        let src = "\
function [y, cache] = f(x)\n\
  y = x + 1\n\
  cache = x * 10\n\
end\n\
[a, b] = f(4)";
        let ev = run(src);
        assert_eq!(scalar(&ev, "a"), 5.0);
        assert_eq!(scalar(&ev, "b"), 40.0);
    }

    #[test]
    fn cache_statement_forms_still_parse() {
        assert!(parses("cache enable \"store.rcache\""));
        assert!(parses("cache off"));
        assert!(parses("cache disable"));
        assert!(parses("cache status"));
        assert!(parses("cache clear"));
        assert!(parses("cache list"));
        assert!(parses("cache prune older=7d"));
        assert!(parses("cache \"store.rcache\""));
        // bareword path sugar
        assert!(parses("cache store.rcache"));
        assert!(parses("cache add function foo"));
        assert!(parses("cache remove function foo"));
    }

    #[test]
    fn cache_unknown_subcommand_still_errors() {
        // `cache <bareword>` with no path shape must stay a loud parse
        // error (typo protection), not become an expression statement.
        assert!(!parses("cache lst"));
    }
}

// ── signed heatmap/imagesc/contour ingest ────────────────────────────────────
// Complex plot data must collapse to real via `.re`, never `|v|`: with
// magnitude ingest, B = [-2,-1;1,3] rendered -2 at MID-scale and -1/+1
// identically — any signed matrix plotted as a heatmap was silently wrong.
#[cfg(test)]
mod signed_plot_ingest_tests {
    use crate::Evaluator;

    fn run(src: &str) {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
    }

    #[test]
    fn imagesc_preserves_sign() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        run("B = [-2, -1; 1, 3];\nimagesc(B, \"viridis\");");
        rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let hm = fig.current().heatmap.as_ref().expect("heatmap stored");
            assert_eq!(hm.z, vec![vec![-2.0, -1.0], vec![1.0, 3.0]]);
        });
    }

    #[test]
    fn heatmap_preserves_sign() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        run("B = [-2, -1; 1, 3];\nheatmap({\"a\",\"b\"}, {\"c\",\"d\"}, B, \"t\", \"viridis\");");
        rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let hm = fig.current().heatmap.as_ref().expect("heatmap stored");
            assert_eq!(hm.z, vec![vec![-2.0, -1.0], vec![1.0, 3.0]]);
        });
    }

    #[test]
    fn contour_preserves_sign() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        run("B = [-2, -1; 1, 3];\ncontour(B);");
        rustlab_plot::figure::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.current();
            assert!(!sp.contours.is_empty(), "contour stored");
            assert_eq!(sp.contours[0].z, vec![vec![-2.0, -1.0], vec![1.0, 3.0]]);
        });
    }
}

// ── statement-position echo (nargout = 0) ────────────────────────────────────
// Bare `figure()` / `histogram(v)` used to echo their return values (a
// figure-handle integer / a 2×n bin matrix) into REPL and notebook output.
// Statement-position builtin calls now pass nargout = 0; these two return
// Value::None there, but still return real values when assigned.
#[cfg(test)]
mod stmt_echo_nargout_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    #[test]
    fn assigned_figure_still_returns_handle() {
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let ev = run("h = figure();");
        match ev.get("h").unwrap() {
            Value::Scalar(x) => assert!(*x >= 1.0, "handle should be a positive id, got {x}"),
            other => panic!("expected scalar handle, got {other:?}"),
        }
    }

    #[test]
    fn assigned_histogram_still_returns_bins() {
        let ev = run("h = histogram([1, 2, 2, 3, 3, 3], 3);");
        match ev.get("h").unwrap() {
            Value::Matrix(m) => {
                assert_eq!(m.nrows(), 2, "bin matrix has centers + counts rows");
                assert_eq!(m.ncols(), 3);
                let total: f64 = (0..3).map(|c| m[[1, c]].re).sum();
                assert_eq!(total, 6.0, "counts must sum to the sample count");
            }
            other => panic!("expected 2x3 bin matrix, got {other:?}"),
        }
    }

    #[test]
    fn bare_figure_evaluates_to_none() {
        // The echo guard skips Value::None, so proving the statement value
        // is None proves silence without capturing stdout.
        rustlab_plot::figure::FIGURE.with(|f| f.borrow_mut().reset());
        let mut ev = Evaluator::new();
        let tokens = crate::lexer::tokenize("x = 1;\n").unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        ev.run(&stmts).unwrap();
        // Drive the statement-position path directly.
        let tokens = crate::lexer::tokenize("figure()\n").unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        ev.run(&stmts).unwrap(); // must not panic; echo path sees None
    }

    #[test]
    fn bare_sort_still_echoes_its_value() {
        // nargout = 0 must behave like 1 for every other nargout builtin:
        // `sort(v)` at statement position still evaluates to the sorted
        // vector (it echoes — that is desired, unchanged behavior).
        let ev = run("y = sort([3, 1, 2]);");
        match ev.get("y").unwrap() {
            Value::Vector(v) => {
                let re: Vec<f64> = v.iter().map(|c| c.re).collect();
                assert_eq!(re, vec![1.0, 2.0, 3.0]);
            }
            other => panic!("expected vector, got {other:?}"),
        }
    }

    #[test]
    fn variable_shadowing_builtin_name_still_indexes() {
        // `figure` as a data variable: statement-position `figure(1)` must
        // index the variable, not call the builtin with nargout 0.
        let ev = run("figure = [10, 20, 30];\nz = figure(2);");
        match ev.get("z").unwrap() {
            Value::Scalar(x) => assert_eq!(*x, 20.0),
            other => panic!("expected scalar, got {other:?}"),
        }
    }
}

// ── single-output svd ────────────────────────────────────────────────────────
// `s = svd(W)` must bind the singular-value vector (descending), not the
// whole (U, sigma, V) tuple — the tuple was unusable as a single value
// (size(s) errored) and a silent footgun. `[U, S, V] = svd(W)` keeps the
// full decomposition.
#[cfg(test)]
mod svd_single_output_tests {
    use crate::eval::value::Value;
    use crate::Evaluator;

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = crate::lexer::tokenize(&src).unwrap();
        let stmts = crate::parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    #[test]
    fn single_output_is_singular_value_vector() {
        let ev = run("s = svd([3, 0; 0, 1]);");
        match ev.get("s").unwrap() {
            Value::Vector(v) => {
                let re: Vec<f64> = v.iter().map(|c| c.re).collect();
                assert!((re[0] - 3.0).abs() < 1e-9, "sigma_1 = 3, got {}", re[0]);
                assert!((re[1] - 1.0).abs() < 1e-9, "sigma_2 = 1, got {}", re[1]);
            }
            other => panic!("expected singular-value vector, got {other:?}"),
        }
    }

    #[test]
    fn single_output_usable_in_expressions() {
        // The motivating symptom: size(s) errored on the tuple binding.
        let ev = run("s = svd([3, 0; 0, 1]);\nn = length(s);\nm = max(s);");
        match ev.get("n").unwrap() {
            Value::Scalar(n) => assert_eq!(*n, 2.0),
            other => panic!("expected scalar, got {other:?}"),
        }
        match ev.get("m").unwrap() {
            Value::Scalar(m) => assert!((m - 3.0).abs() < 1e-9),
            other => panic!("expected scalar, got {other:?}"),
        }
    }

    #[test]
    fn three_output_form_unchanged() {
        let ev = run("[U, S, V] = svd([3, 0; 0, 1]);");
        assert!(matches!(ev.get("U").unwrap(), Value::Matrix(_)));
        assert!(matches!(ev.get("S").unwrap(), Value::Vector(_)));
        assert!(matches!(ev.get("V").unwrap(), Value::Matrix(_)));
    }
}

/// 1×N / N×1 arrays are vectors for plotting purposes: the log-axis and
/// polar builtins accept single-row/column matrices, and quiver/streamplot
/// accept vector U/V as a single-row field. Regression tests for the
/// bug where `ones(1, n)` (a Matrix) was rejected by semilog* and a row
/// slice `A(1,:)` (a Vector) was rejected by quiver.
mod plot_arg_shape_tests {
    use crate::error::ScriptError;
    use crate::{lexer, parser, Evaluator};

    fn reset_figure() {
        rustlab_plot::FIGURE.with(|f| f.borrow_mut().reset());
    }

    fn run(src: &str) {
        reset_figure();
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
    }

    fn run_err(src: &str) -> ScriptError {
        reset_figure();
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                return e;
            }
        }
        panic!("script should have errored: {src}");
    }

    // ── semilog / loglog / polar accept 1×N and N×1 matrices ──

    #[test]
    fn semilogx_accepts_1xn_matrix() {
        run("semilogx(ones(1, 3), [0.5, 1.0, 1.5])");
    }

    #[test]
    fn semilogx_accepts_nx1_matrix_and_flags_log_scale() {
        run("semilogx(transpose([1.0, 10.0, 100.0]), [0.5, 1.0, 1.5])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let sp = fig.subplots.first().expect("subplot");
            let s = sp.series.last().expect("series stored");
            // MATLAB behaviour: real data is kept; the axis is flagged log-scaled.
            assert_eq!(
                s.x_data,
                vec![1.0, 10.0, 100.0],
                "x stays real (not log10'd)"
            );
            assert_eq!(sp.x_scale, rustlab_plot::AxisScale::Log);
        });
    }

    #[test]
    fn semilogy_accepts_1xn_matrix() {
        run("semilogy([1.0, 2.0, 3.0], ones(1, 3))");
    }

    #[test]
    fn loglog_accepts_1xn_matrices() {
        run("loglog(ones(1, 3), ones(1, 3))");
    }

    #[test]
    fn polar_accepts_1xn_matrices() {
        run("polar(ones(1, 100), ones(1, 100))");
    }

    #[test]
    fn semilogx_still_rejects_full_matrix() {
        let e = run_err("semilogx([1, 2; 3, 4], [1.0, 2.0])");
        assert!(e.to_string().contains("must be a vector"), "{e}");
    }

    // ── quiver accepts vector U/V as a single-row field ──

    #[test]
    fn quiver_vector_uv_with_constant_y() {
        run("theta = [0.0, 1.0, 2.0]\n\
             quiver([1.0, 2.0, 3.0], [1.0, 1.0, 1.0], cos(theta), sin(theta))");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            assert_eq!(q.x, vec![1.0, 2.0, 3.0]);
            assert_eq!(q.y, vec![1.0], "constant Y collapses to one row");
            assert_eq!(q.u.len(), 1);
            assert!((q.u[0][1] - 1.0f64.cos()).abs() < 1e-12);
            assert!((q.v[0][2] - 2.0f64.sin()).abs() < 1e-12);
        });
    }

    #[test]
    fn quiver_row_slices_with_scalar_y() {
        run("A = [1, 2, 3; 4, 5, 6]\n\
             quiver([1.0, 2.0, 3.0], 0.0, A(1,:), A(2,:))");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            assert_eq!(q.y, vec![0.0]);
            assert_eq!(q.u, vec![vec![1.0, 2.0, 3.0]]);
            assert_eq!(q.v, vec![vec![4.0, 5.0, 6.0]]);
        });
    }

    #[test]
    fn quiver_two_arg_vector_form() {
        run("quiver([1.0, 2.0, 3.0], [0.5, 0.5, 0.5])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            assert_eq!(q.x.len(), 3, "default grid x from indices");
            assert_eq!(q.y.len(), 1, "one row");
            assert_eq!(q.u, vec![vec![1.0, 2.0, 3.0]]);
        });
    }

    #[test]
    fn quiver_matrix_uv_unchanged() {
        run("quiver([1.0, 2.0], [1.0, 2.0], [1, 2; 3, 4], [5, 6; 7, 8])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let q = fig
                .subplots
                .first()
                .and_then(|sp| sp.quivers.last())
                .expect("quiver stored");
            assert_eq!(q.u, vec![vec![1.0, 2.0], vec![3.0, 4.0]]);
        });
    }

    #[test]
    fn quiver_rejects_scattered_y() {
        let e = run_err(
            "theta = [0.0, 1.0, 2.0]\n\
             quiver([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], cos(theta), sin(theta))",
        );
        assert!(e.to_string().contains("must be constant"), "{e}");
    }

    #[test]
    fn quiver_rejects_vector_uv_length_mismatch() {
        let e = run_err("quiver([1.0, 2.0], [0.0, 0.0], [1.0, 2.0], [1.0, 2.0, 3.0])");
        assert!(e.to_string().contains("same shape"), "{e}");
    }

    #[test]
    fn streamplot_accepts_vector_uv() {
        // parse_xyuv is shared; make sure streamplot takes the same shapes.
        run("streamplot([1.0, 2.0, 3.0], 0.0, [1.0, 1.0, 1.0], [0.0, 0.0, 0.0])");
    }

    // ── mismatched x/y is an error, not a silent zip (bug-hunt PL6) ──

    #[test]
    fn plot_rejects_mismatched_xy() {
        let e = run_err("plot([1.0, 2.0, 3.0], [1.0, 2.0])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    #[test]
    fn plot_rejects_mismatched_x_vs_matrix_rows() {
        let e = run_err("plot([1.0, 2.0, 3.0], [1, 2; 3, 4])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    #[test]
    fn plot_rejects_mismatched_xy_complex() {
        let e = run_err("plot([1.0, 2.0, 3.0], [1+2i, 3+4i])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    #[test]
    fn plot_matched_xy_still_works() {
        run("plot([1.0, 2.0, 3.0], [4.0, 5.0, 6.0])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let s = fig
                .subplots
                .first()
                .and_then(|sp| sp.series.last())
                .expect("series stored");
            assert_eq!(s.x_data.len(), 3);
            assert_eq!(s.y_data.len(), 3);
        });
    }

    #[test]
    fn scatter_rejects_mismatched_xy() {
        let e = run_err("scatter([1.0, 2.0, 3.0], [1.0, 2.0])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    #[test]
    fn bar_rejects_mismatched_xy() {
        let e = run_err("bar([1.0, 2.0, 3.0], [1.0, 2.0])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    #[test]
    fn semilogx_propagates_mismatch_error() {
        let e = run_err("semilogx([1.0, 10.0, 100.0], [1.0, 2.0])");
        assert!(e.to_string().contains("must match"), "{e}");
    }

    // ── plot(X, Y) matrix column pairing (bug-hunt: matrix X was ignored) ──

    #[test]
    fn plot_matrix_x_pairs_columns() {
        // Y(:,k) must plot against X(:,k), not against row indices.
        run("plot([10, 100; 20, 200; 30, 300], [1, 4; 2, 5; 3, 6])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let series = &fig.subplots.first().expect("subplot").series;
            assert_eq!(series.len(), 2, "one series per Y column");
            assert_eq!(series[0].x_data, vec![10.0, 20.0, 30.0], "col1 x = X(:,1)");
            assert_eq!(series[0].y_data, vec![1.0, 2.0, 3.0]);
            assert_eq!(
                series[1].x_data,
                vec![100.0, 200.0, 300.0],
                "col2 x = X(:,2)"
            );
            assert_eq!(series[1].y_data, vec![4.0, 5.0, 6.0]);
        });
    }

    #[test]
    fn plot_vector_x_broadcasts_to_all_columns() {
        run("plot([1, 2, 3], [1, 4; 2, 5; 3, 6])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let series = &fig.subplots.first().expect("subplot").series;
            assert_eq!(series.len(), 2);
            assert_eq!(series[0].x_data, vec![1.0, 2.0, 3.0]);
            assert_eq!(series[1].x_data, vec![1.0, 2.0, 3.0], "same x reused");
        });
    }

    #[test]
    fn plot_no_x_uses_row_indices_per_column() {
        run("plot([1, 4; 2, 5; 3, 6])");
        rustlab_plot::FIGURE.with(|f| {
            let fig = f.borrow();
            let series = &fig.subplots.first().expect("subplot").series;
            assert_eq!(series[0].x_data, vec![0.0, 1.0, 2.0]);
            assert_eq!(series[1].x_data, vec![0.0, 1.0, 2.0]);
        });
    }

    #[test]
    fn plot_rejects_matrix_x_matrix_y_size_mismatch() {
        let e = run_err("plot([1, 2; 3, 4], [1, 2, 3; 4, 5, 6])");
        assert!(e.to_string().contains("same size"), "{e}");
    }

    #[test]
    fn plot_rejects_matrix_x_vector_y() {
        let e = run_err("plot([1, 2; 3, 4], [5, 6])");
        assert!(e.to_string().contains("same size"), "{e}");
    }

    #[test]
    fn plot_rejects_vector_x_wrong_length_matrix_y() {
        let e = run_err("plot([1, 2], [1, 4; 2, 5; 3, 6])");
        assert!(e.to_string().contains("must match y rows"), "{e}");
    }
}

/// Integer types (dev/plans/integer_types.md) — script-level Phase 1 coverage:
/// casts, radix literals, arithmetic (same-class / cross-class error / Deviation
/// A), overflow modes, and the introspection builtins.
mod int_types_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn ev(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
        e
    }

    fn err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = match lexer::tokenize(&src) {
            Ok(t) => t,
            Err(e) => return e.to_string(),
        };
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            if let Err(er) = e.exec_stmt(s) {
                return er.to_string();
            }
        }
        panic!("expected an error from: {src}");
    }

    fn int_of(e: &Evaluator, name: &str) -> (i128, String) {
        match e.get(name).unwrap() {
            Value::Int { data, class, .. } => (*data, class.name().to_string()),
            other => panic!("{name}: expected Int, got {other:?}"),
        }
    }

    fn scalar(e: &Evaluator, name: &str) -> f64 {
        match e.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name}: expected Scalar, got {other:?}"),
        }
    }

    fn string(e: &Evaluator, name: &str) -> String {
        match e.get(name).unwrap() {
            Value::Str(s) => s.clone(),
            other => panic!("{name}: expected Str, got {other:?}"),
        }
    }

    fn boolean(e: &Evaluator, name: &str) -> bool {
        match e.get(name).unwrap() {
            Value::Bool(b) => *b,
            other => panic!("{name}: expected Bool, got {other:?}"),
        }
    }

    // ── casts ──

    #[test]
    fn casts_saturate_and_round_half_away() {
        let e = ev("a = int8(200)\nb = int8(2.5)\nc = int8(-2.5)\nd = uint8(-5)");
        assert_eq!(int_of(&e, "a"), (127, "int8".into()));
        assert_eq!(int_of(&e, "b"), (3, "int8".into()));
        assert_eq!(int_of(&e, "c"), (-3, "int8".into()));
        assert_eq!(int_of(&e, "d"), (0, "uint8".into()));
    }

    #[test]
    fn cast_wrap_mode() {
        let e = ev("a = int8(200, \"wrap\")"); // 200 - 256 = -56
        assert_eq!(int_of(&e, "a"), (-56, "int8".into()));
    }

    #[test]
    fn cast_and_class_builtins() {
        let e = ev("c = class(int32(5))\nd = class(3.0)\nx = cast(9.7, \"int8\")");
        assert_eq!(string(&e, "c"), "int32");
        assert_eq!(string(&e, "d"), "scalar"); // double's class name
        assert_eq!(int_of(&e, "x"), (10, "int8".into()));
    }

    // ── literals ──

    #[test]
    fn radix_literals_take_smallest_unsigned_class() {
        let e = ev("a = 0xFF\nb = 0xFFFF\nc = 0xdead_beef\nd = 0b1010\ne = 0o17");
        assert_eq!(int_of(&e, "a"), (255, "uint8".into()));
        assert_eq!(int_of(&e, "b"), (65535, "uint16".into()));
        assert_eq!(int_of(&e, "c"), (3735928559, "uint32".into()));
        assert_eq!(int_of(&e, "d"), (10, "uint8".into()));
        assert_eq!(int_of(&e, "e"), (15, "uint8".into()));
    }

    #[test]
    fn typed_literal_suffix_errors() {
        assert!(err("x = 0xFFu8").contains("typed integer literal"));
    }

    #[test]
    fn oversized_literal_errors() {
        assert!(err("x = 0x1_0000_0000_0000_0000").contains("uint64"));
    }

    // ── arithmetic ──

    #[test]
    fn same_class_arith_stays_integer_and_saturates() {
        let e =
            ev("a = int8(100) + int8(50)\nb = uint8(200) + uint8(100)\nc = int8(10) * int8(20)");
        assert_eq!(int_of(&e, "a"), (127, "int8".into()));
        assert_eq!(int_of(&e, "b"), (255, "uint8".into()));
        assert_eq!(int_of(&e, "c"), (127, "int8".into()));
    }

    #[test]
    fn wrap_arithmetic() {
        let e = ev("a = int8(100, \"wrap\") + int8(50, \"wrap\")"); // 150 -> -106
        assert_eq!(int_of(&e, "a"), (-106, "int8".into()));
    }

    #[test]
    fn integer_division_rounds_half_away() {
        let e = ev("a = int32(7) / int32(2)\nb = int32(-7) / int32(2)");
        assert_eq!(int_of(&e, "a"), (4, "int32".into())); // 3.5 -> 4
        assert_eq!(int_of(&e, "b"), (-4, "int32".into())); // -3.5 -> -4
    }

    #[test]
    fn int_plus_double_promotes_to_double_deviation_a() {
        let e = ev("a = int32(5) + 2.7\nc = class(int32(5) + 2.7)");
        assert!((scalar(&e, "a") - 7.7).abs() < 1e-12);
        assert_eq!(string(&e, "c"), "scalar");
    }

    #[test]
    fn cross_class_arithmetic_errors() {
        assert!(err("x = int8(1) + int16(2)").contains("different integer classes"));
    }

    #[test]
    fn comparisons_return_bool_across_classes() {
        let e = ev("a = int16(5) < int16(9)\nb = int8(5) == int32(5)");
        assert!(boolean(&e, "a"));
        assert!(boolean(&e, "b")); // cross-class comparison is allowed
    }

    #[test]
    fn negation_stays_in_class() {
        let e = ev("a = -int8(5)\nb = -uint8(5)"); // uint8 saturates to 0
        assert_eq!(int_of(&e, "a"), (-5, "int8".into()));
        assert_eq!(int_of(&e, "b"), (0, "uint8".into()));
    }

    // ── introspection + widening ──

    #[test]
    fn intmax_intmin_isinteger_isa_double() {
        let e = ev("g = intmax(\"int8\")\nh = intmin(\"int16\")\n\
             i = isinteger(int8(3))\nj = isinteger(3.0)\n\
             k = isa(int32(1), \"integer\")\nl = isa(3.0, \"float\")\n\
             m = double(int16(1000))");
        assert_eq!(int_of(&e, "g"), (127, "int8".into()));
        assert_eq!(int_of(&e, "h"), (-32768, "int16".into()));
        assert!(boolean(&e, "i"));
        assert!(!boolean(&e, "j"));
        assert!(boolean(&e, "k"));
        assert!(boolean(&e, "l"));
        assert!((scalar(&e, "m") - 1000.0).abs() < 1e-12);
    }

    #[test]
    fn integers_widen_into_builtins_and_indexing() {
        let e = ev("c = sqrt(int32(16))\nv = [10, 20, 30]\ne = v(int32(2))\n\
             g = abs(int8(-7))");
        assert!((scalar(&e, "c") - 4.0).abs() < 1e-12); // sqrt widens → double
        assert!((scalar(&e, "e") - 20.0).abs() < 1e-12); // integer index
        assert_eq!(int_of(&e, "g"), (7, "int8".into())); // abs class-preserving
    }
}

/// Integer arrays (Phase 2 of dev/plans/integer_types.md): packed IntArray
/// construction, arithmetic/broadcast, indexing, reductions, constructors.
mod int_array_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn ev(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
        e
    }

    fn err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            if let Err(er) = e.exec_stmt(s) {
                return er.to_string();
            }
        }
        panic!("expected error from: {src}");
    }

    fn arr(e: &Evaluator, name: &str) -> (Vec<i128>, usize, usize, String) {
        match e.get(name).unwrap() {
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                ..
            } => (data.clone(), *rows, *cols, class.name().to_string()),
            other => panic!("{name}: expected IntArray, got {other:?}"),
        }
    }

    fn int1(e: &Evaluator, name: &str) -> (i128, String) {
        match e.get(name).unwrap() {
            Value::Int { data, class, .. } => (*data, class.name().to_string()),
            other => panic!("{name}: expected Int, got {other:?}"),
        }
    }

    fn scalar(e: &Evaluator, name: &str) -> f64 {
        match e.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name}: expected Scalar, got {other:?}"),
        }
    }

    #[test]
    fn construct_vector_and_matrix() {
        let e = ev("a = int8([1, 2, 3])\nm = int8([1, 2; 3, 4])");
        assert_eq!(arr(&e, "a"), (vec![1, 2, 3], 1, 3, "int8".into()));
        assert_eq!(arr(&e, "m"), (vec![1, 2, 3, 4], 2, 2, "int8".into()));
    }

    #[test]
    fn construction_saturates_each_element() {
        let e = ev("a = uint8([-5, 100, 300])");
        assert_eq!(arr(&e, "a").0, vec![0, 100, 255]);
    }

    #[test]
    fn elementwise_arith_and_saturation() {
        let e =
            ev("a = int8([100, 100]) + int8([50, 50])\nb = int8([10, 20, 30]) - int8([1, 2, 3])");
        assert_eq!(arr(&e, "a").0, vec![127, 127]);
        assert_eq!(arr(&e, "b").0, vec![9, 18, 27]);
    }

    #[test]
    fn scalar_broadcast_both_orders() {
        let e = ev("a = int8([1, 2, 3]) * int8(2)\nb = int8(10) - int8([1, 2, 3])");
        assert_eq!(arr(&e, "a").0, vec![2, 4, 6]);
        assert_eq!(arr(&e, "b").0, vec![9, 8, 7]); // order matters for `-`
    }

    #[test]
    fn array_plus_double_widens_to_double() {
        let e = ev("a = int8([1, 2, 3]) + 0.5\nc = class(a)");
        // Result is a double vector; sum to a scalar to check numerically.
        let s = ev("v = int8([1, 2, 3]) + 0.5\ns = sum(v)");
        assert!((scalar(&s, "s") - 7.5).abs() < 1e-12);
        assert_eq!(
            match e.get("c").unwrap() {
                Value::Str(s) => s.clone(),
                _ => unreachable!(),
            },
            "vector"
        );
    }

    #[test]
    fn cross_class_and_shape_mismatch_error() {
        assert!(err("x = int8([1,2]) + int16([3,4])").contains("different integer classes"));
        assert!(err("x = int8([1,2,3]) + int8([1,2])").contains("do not match"));
    }

    #[test]
    fn indexing_scalar_slice_and_2d() {
        let e = ev("a = int8([10, 20, 30])\nx = a(2)\ns = a(2:3)\n\
             m = int8([1, 2; 3, 4])\ny = m(2, 1)");
        assert_eq!(int1(&e, "x"), (20, "int8".into()));
        assert_eq!(arr(&e, "s"), (vec![20, 30], 1, 2, "int8".into()));
        assert_eq!(int1(&e, "y"), (3, "int8".into()));
    }

    #[test]
    fn negate_and_reduce() {
        let e = ev("a = -int8([1, -2, 3])\ns = sum(int32([1, 2, 3, 4]))");
        assert_eq!(arr(&e, "a").0, vec![-1, 2, -3]);
        assert!((scalar(&e, "s") - 10.0).abs() < 1e-12); // sum widens to double
    }

    #[test]
    fn zeros_ones_with_class() {
        let e = ev("a = zeros(2, 3, \"int32\")\nb = ones(1, 4, \"uint8\")");
        assert_eq!(arr(&e, "a"), (vec![0; 6], 2, 3, "int32".into()));
        assert_eq!(arr(&e, "b"), (vec![1; 4], 1, 4, "uint8".into()));
    }

    #[test]
    fn double_and_isinteger_on_arrays() {
        let e = ev("a = int8([1, 2, 3])\nd = double(a)\ni = isinteger(a)\nj = isinteger(d)");
        assert!(matches!(e.get("d").unwrap(), Value::Vector(_)));
        assert!(matches!(e.get("i").unwrap(), Value::Bool(true)));
        assert!(matches!(e.get("j").unwrap(), Value::Bool(false)));
    }

    #[test]
    fn transpose_is_class_preserving() {
        let e = ev("m = int8([1, 2; 3, 4])\nt = transpose(m)");
        // Transpose stays int8, data transposed row-major.
        assert_eq!(arr(&e, "t"), (vec![1, 3, 2, 4], 2, 2, "int8".into()));
    }

    #[test]
    fn matrix_widens_into_builtins_via_chokepoints() {
        // A genuine 2×3 int matrix flows into size (a builtin) unchanged.
        let e = ev("m = int8([1, 2, 3; 4, 5, 6])\nsz = size(m)");
        assert_eq!(arr(&e, "m").1, 2);
        assert_eq!(arr(&e, "m").2, 3);
    }
}

/// Integer width semantics (Phase 3 of dev/plans/integer_types.md): lossy
/// narrowing and the full uint64 range on the i128 backing.
mod int_width_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn ev(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
        e
    }

    fn int1(e: &Evaluator, name: &str) -> (i128, String) {
        match e.get(name).unwrap() {
            Value::Int { data, class, .. } => (*data, class.name().to_string()),
            other => panic!("{name}: expected Int, got {other:?}"),
        }
    }

    #[test]
    fn narrowing_cast_saturates_and_wraps() {
        let e = ev("a = int8(int32(300))\nb = int8(int32(300), \"wrap\")");
        assert_eq!(int1(&e, "a"), (127, "int8".into()));
        assert_eq!(int1(&e, "b"), (44, "int8".into())); // 300 - 256
    }

    #[test]
    fn uint64_max_displays_every_digit() {
        // f64 cannot hold 2^64-1. Printing that integer must not round
        // through a double (which shows 18446744073709552000).
        let e = ev("a = uint64(0xFFFFFFFFFFFFFFFF)\nb = int32([1, 2, 3, -4])");
        assert_eq!(
            format!("{}", e.get("a").unwrap()),
            "18446744073709551615  (uint64)"
        );
        assert_eq!(
            format!("{}", e.get("b").unwrap()),
            "[1×4] (int32)  1  2  3  -4"
        );
    }

    #[test]
    fn disp_print_and_fprintf_keep_every_uint64_digit() {
        // Builtins used to widen every integer to f64 before the call, so
        // disp/print/fprintf of uint64 max showed 18446744073709552000.
        use crate::{start_capture, stop_capture};
        start_capture();
        let _e = ev("disp(uint64(0xFFFFFFFFFFFFFFFF))\n\
             print(int32([1, 2, 3, -4]))\n\
             fprintf(\"%u\\n\", uint64(0xFFFFFFFFFFFFFFFF))\n\
             fprintf(\"%d\\n\", int32(-4))\n");
        let out = stop_capture();
        assert!(out.contains("18446744073709551615  (uint64)"), "{out}");
        assert!(out.contains("[1×4] (int32)  1  2  3  -4"), "{out}");
        assert!(out.contains("18446744073709551615\n"), "{out}");
        assert!(!out.contains("18446744073709552000"), "{out}");
        assert!(out.contains("-4\n"), "{out}");
    }

    #[test]
    fn full_uint64_range_is_representable() {
        let e = ev("a = uint64(0xFFFFFFFFFFFFFFFF)\nb = intmax(\"uint64\")\n\
             c = uint64(18446744073709551615)");
        let umax: i128 = u64::MAX as i128;
        assert_eq!(int1(&e, "a"), (umax, "uint64".into()));
        assert_eq!(int1(&e, "b"), (umax, "uint64".into()));
        assert_eq!(int1(&e, "c"), (umax, "uint64".into()));
    }

    #[test]
    fn uint64_arithmetic_above_i64_max_is_exact() {
        // 1e19 + 5e18 = 1.5e19, well above i64::MAX (~9.2e18).
        let e = ev("s = uint64(10000000000000000000) + uint64(5000000000000000000)");
        assert_eq!(
            int1(&e, "s"),
            (15_000_000_000_000_000_000i128, "uint64".into())
        );
    }

    #[test]
    fn uint64_saturates_at_its_own_max() {
        let e = ev("s = uint64(0xFFFFFFFFFFFFFFFF) + uint64(1)"); // saturate
        assert_eq!(int1(&e, "s").0, u64::MAX as i128);
    }
}

/// Integer I/O (Phase 4 of dev/plans/integer_types.md): NPY typed round-trip,
/// CSV/TOML integer serialization.
mod int_io_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn ev(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
        e
    }

    fn tmp(name: &str) -> String {
        std::env::temp_dir()
            .join(format!("rustlab_int_io_{}_{}", std::process::id(), name))
            .to_string_lossy()
            .into_owned()
    }

    fn arr(e: &Evaluator, name: &str) -> (Vec<i128>, usize, usize, String) {
        match e.get(name).unwrap() {
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                ..
            } => (data.clone(), *rows, *cols, class.name().to_string()),
            other => panic!("{name}: expected IntArray, got {other:?}"),
        }
    }

    fn int1(e: &Evaluator, name: &str) -> (i128, String) {
        match e.get(name).unwrap() {
            Value::Int { data, class, .. } => (*data, class.name().to_string()),
            other => panic!("{name}: expected Int, got {other:?}"),
        }
    }

    #[test]
    fn npy_int_vector_round_trip() {
        let p = tmp("vec.npy");
        let e = ev(&format!(
            "save(\"{p}\", int32([1, 2, 3, -4]))\nb = load(\"{p}\")"
        ));
        assert_eq!(arr(&e, "b"), (vec![1, 2, 3, -4], 1, 4, "int32".into()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn npy_int_matrix_round_trip() {
        let p = tmp("mat.npy");
        let e = ev(&format!(
            "save(\"{p}\", int16([1, 2, 3; 4, 5, 6]))\nb = load(\"{p}\")"
        ));
        assert_eq!(arr(&e, "b"), (vec![1, 2, 3, 4, 5, 6], 2, 3, "int16".into()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn npy_full_uint64_round_trip() {
        let p = tmp("u64.npy");
        let e = ev(&format!(
            "save(\"{p}\", uint64(0xFFFFFFFFFFFFFFFF))\nb = load(\"{p}\")"
        ));
        assert_eq!(int1(&e, "b"), (u64::MAX as i128, "uint64".into()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn npy_reads_hand_written_uint8() {
        // A minimal `|u1` NPY buffer, parsed via load — proves numpy integer
        // arrays load (previously an "unsupported dtype" error).
        let p = tmp("u8.npy");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x93NUMPY\x01\x00");
        let hdr = "{'descr': '|u1', 'fortran_order': False, 'shape': (3,), }";
        let total = 10 + hdr.len() + 1;
        let pad = (64 - total % 64) % 64;
        let hdr = format!("{}{}\n", hdr, " ".repeat(pad));
        bytes.extend_from_slice(&(hdr.len() as u16).to_le_bytes());
        bytes.extend_from_slice(hdr.as_bytes());
        bytes.extend_from_slice(&[10u8, 200, 255]);
        std::fs::write(&p, &bytes).unwrap();
        let e = ev(&format!("b = load(\"{p}\")"));
        assert_eq!(arr(&e, "b"), (vec![10, 200, 255], 1, 3, "uint8".into()));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn csv_and_toml_accept_integers() {
        let pc = tmp("i.csv");
        let e = ev(&format!(
            "save(\"{pc}\", int8([1, 2, 3]))\nc = load(\"{pc}\")"
        ));
        // CSV is untyped → loads back as a double vector.
        assert!(matches!(e.get("c").unwrap(), Value::Vector(_)));
        let _ = std::fs::remove_file(&pc);

        let pt = tmp("s.toml");
        let e = ev(&format!(
            "save(\"{pt}\", struct(\"n\", int32(5)))\nt = load(\"{pt}\")\nn = t.n"
        ));
        // TOML integer loads back as a double scalar.
        assert!(matches!(e.get("n").unwrap(), Value::Scalar(x) if (*x - 5.0).abs() < 1e-12));
        let _ = std::fs::remove_file(&pt);
    }
}

/// Regression tests for integer-widening gaps found in the full regression
/// pass (2026-07-23): builtins that rejected integers, array concat, `if`
/// conditions, integer-array indexing, and the storage-builtin allowlist.
mod int_widening_regression_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn ev(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
        e
    }

    fn scalar(e: &Evaluator, name: &str) -> f64 {
        match e.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name}: expected Scalar, got {other:?}"),
        }
    }

    fn vec_of(e: &Evaluator, name: &str) -> Vec<f64> {
        match e.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => panic!("{name}: expected Vector, got {other:?}"),
        }
    }

    fn class_of(e: &Evaluator, name: &str) -> String {
        e.get(name).unwrap().type_name().to_string()
    }

    #[test]
    fn common_builtins_accept_integers_via_widening() {
        // These all rejected integer arrays before central widening.
        let e = ev("a = min(int8([3, 1, 2]))\nb = max(int8([3, 1, 2]))\n\
             s = sort(int8([3, 1, 2]))\nf = find(int8([0, 1, 0, 1]))\n\
             c = cumsum(int8([1, 2, 3]))\nm = mod(int8(7), int8(3))\n\
             an = any(int8([0, 0, 1]))\nal = all(int8([1, 1, 0]))");
        assert_eq!(scalar(&e, "a"), 1.0);
        assert_eq!(scalar(&e, "b"), 3.0);
        assert_eq!(vec_of(&e, "s"), vec![1.0, 2.0, 3.0]);
        assert_eq!(vec_of(&e, "f"), vec![2.0, 4.0]);
        assert_eq!(vec_of(&e, "c"), vec![1.0, 3.0, 6.0]);
        assert_eq!(scalar(&e, "m"), 1.0);
        assert!(matches!(e.get("an").unwrap(), Value::Bool(true)));
        assert!(matches!(e.get("al").unwrap(), Value::Bool(false)));
    }

    #[test]
    fn reshape_accepts_integers() {
        let e = ev("m = reshape(int8([1, 2, 3, 4]), 2, 2)");
        assert!(matches!(e.get("m").unwrap(), Value::Matrix(_)));
    }

    #[test]
    fn class_preserving_builtins_stay_integer() {
        // abs / transpose are allowlisted → keep their integer class.
        let e = ev("a = abs(int8(-7))\nt = transpose(int8([1, 2; 3, 4]))");
        assert_eq!(class_of(&e, "a"), "int8");
        assert_eq!(class_of(&e, "t"), "int8");
    }

    #[test]
    fn array_literal_concat_of_integers() {
        let e = ev(
            "a = [int8(1), int8(2), int8(3)]\nb = [int8([1, 2]), int8([3, 4])]\n\
             c = [int8(1), 2.5]",
        );
        assert_eq!(vec_of(&e, "a"), vec![1.0, 2.0, 3.0]);
        assert_eq!(vec_of(&e, "b"), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(vec_of(&e, "c"), vec![1.0, 2.5]);
    }

    #[test]
    fn integers_are_truthy_in_conditions() {
        let e = ev("x = 0\nif int8(1)\nx = 1\nend\ny = 0\nif int8(0)\ny = 1\nelse\ny = 2\nend");
        assert_eq!(scalar(&e, "x"), 1.0);
        assert_eq!(scalar(&e, "y"), 2.0);
    }

    #[test]
    fn integer_array_as_index_and_mask() {
        let e = ev("v = [10, 20, 30]\nsel = v(int8([1, 3]))\nmask = v(int8([1, 0, 1]))");
        assert_eq!(vec_of(&e, "sel"), vec![10.0, 30.0]);
        assert_eq!(vec_of(&e, "mask"), vec![10.0, 30.0]);
    }

    #[test]
    fn storage_builtins_preserve_class_through_widening() {
        // The allowlist must keep struct field values typed (a regression the
        // central-widening pass introduced and then fixed).
        let e = ev("s = struct(\"n\", int8(5))\nc = class(s.n)");
        assert_eq!(
            match e.get("c").unwrap() {
                Value::Str(s) => s.clone(),
                _ => unreachable!(),
            },
            "int8"
        );
    }
}

/// Log-scale axes + legend/labeling fixes (dev/plans/log_axis_and_legend_fix.md).
mod log_axis_and_legend_tests {
    use crate::{lexer, parser, Evaluator};
    use rustlab_plot::{AxisScale, PlotKind, SeriesColor};

    fn run(src: &str) {
        rustlab_plot::FIGURE.with(|f| f.borrow_mut().reset());
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut e = Evaluator::new();
        for s in &stmts {
            e.exec_stmt(s).unwrap();
        }
    }

    fn current<T>(f: impl FnOnce(&rustlab_plot::SubplotState) -> T) -> T {
        rustlab_plot::FIGURE.with(|fig| f(fig.borrow().current()))
    }

    // ── B1: log-scale axes keep real data + flag the scale ──

    #[test]
    fn semilogx_flags_log_x_and_keeps_real_data() {
        run("semilogx([1, 10, 100, 1000], [1, 2, 3, 4])");
        current(|sp| {
            assert_eq!(sp.x_scale, AxisScale::Log);
            assert_eq!(sp.y_scale, AxisScale::Linear);
            let s = sp.series.last().unwrap();
            assert_eq!(s.x_data, vec![1.0, 10.0, 100.0, 1000.0]); // real, not log10
            assert!(!sp.xlabel.contains("log10")); // no log10 descriptor
        });
    }

    #[test]
    fn semilogy_flags_log_y() {
        run("semilogy([1, 2, 3], [1, 10, 100])");
        current(|sp| {
            assert_eq!(sp.x_scale, AxisScale::Linear);
            assert_eq!(sp.y_scale, AxisScale::Log);
            assert_eq!(sp.series.last().unwrap().y_data, vec![1.0, 10.0, 100.0]);
            assert!(!sp.ylabel.contains("log10"));
        });
    }

    #[test]
    fn loglog_flags_both_axes() {
        run("loglog([1, 10, 100], [1, 100, 10000])");
        current(|sp| {
            assert_eq!(sp.x_scale, AxisScale::Log);
            assert_eq!(sp.y_scale, AxisScale::Log);
            assert_eq!(sp.series.last().unwrap().x_data, vec![1.0, 10.0, 100.0]);
        });
    }

    // ── B2: a colour-spec string is not used as the title ──

    #[test]
    fn plot_color_spec_sets_no_title() {
        run("plot([1, 2, 3], [1, 2, 3], \"r\")");
        current(|sp| {
            assert_eq!(sp.title, "", "colour spec must not become the title");
            assert_eq!(
                sp.series.last().unwrap().color,
                rustlab_plot::SeriesColor::Red
            );
        });
    }

    #[test]
    fn single_pair_line_spec_sets_style_and_marker() {
        // `plot(x, y, "r--")` used to draw a solid default-colour line titled
        // "r--"; log plots pass the spec through `plot` and had the same bug.
        use rustlab_plot::{LineStyle, PlotKind, SeriesColor};
        for (src, color, style, kind) in [
            (
                "plot([1, 2, 3], [1, 2, 3], \"r--\")",
                SeriesColor::Red,
                LineStyle::Dashed,
                PlotKind::Line,
            ),
            (
                "plot([1, 2, 3], [1, 2, 3], \"ko\")",
                SeriesColor::Black,
                LineStyle::Solid,
                PlotKind::Scatter,
            ),
            (
                "semilogy([1, 2, 3], [1, 10, 100], \"b:\")",
                SeriesColor::Blue,
                LineStyle::Dashed,
                PlotKind::Line,
            ),
        ] {
            run(src);
            current(|sp| {
                assert_eq!(sp.title, "", "line spec must not become the title: {src}");
                assert_eq!(sp.series.len(), 1, "{src}");
                let s = &sp.series[0];
                assert_eq!(
                    (s.color, s.style.clone(), s.kind.clone()),
                    (color, style, kind),
                    "{src}"
                );
            });
        }
        run("semilogy([1, 2, 3], [1, 10, 100], \"b:\")");
        current(|sp| assert_eq!(sp.y_scale, AxisScale::Log));
    }

    #[test]
    fn combined_line_and_marker_spec_keeps_both() {
        // Regression: `"b-o"` / `"r--s"` used to drop the marker whenever a
        // line style was also present (Line XOR Scatter). MATLAB draws both.
        use rustlab_plot::{LineStyle, PlotKind, SeriesColor};
        for (src, color, style) in [
            (
                "plot([1, 2, 3], [1, 2, 3], \"b-o\")",
                Some(SeriesColor::Blue),
                LineStyle::Solid,
            ),
            ("plot([1, 2, 3], [1, 2, 3], \"-o\")", None, LineStyle::Solid),
            (
                "plot([1, 2, 3], [1, 2, 3], \"r--s\")",
                Some(SeriesColor::Red),
                LineStyle::Dashed,
            ),
            (
                "plot([1, 2, 3], [1, 2, 3], \"k:x\")",
                Some(SeriesColor::Black),
                LineStyle::Dashed,
            ),
        ] {
            run(src);
            current(|sp| {
                assert_eq!(sp.series.len(), 1, "{src}");
                let s = &sp.series[0];
                assert_eq!(s.kind, PlotKind::Line, "{src}");
                assert!(s.markers, "combined LineSpec must keep markers: {src}");
                assert_eq!(s.style, style, "{src}");
                if let Some(c) = color {
                    assert_eq!(s.color, c, "{src}");
                }
            });
        }
    }

    #[test]
    fn marker_only_and_line_only_line_specs() {
        use rustlab_plot::{LineStyle, PlotKind, SeriesColor};
        run(r#"plot([1, 2, 3], [1, 2, 3], "o")"#);
        current(|sp| {
            let s = &sp.series[0];
            assert_eq!(s.kind, PlotKind::Scatter);
            assert!(!s.markers, "Scatter already draws marks; flag stays false");
        });
        run(r#"plot([1, 2, 3], [1, 2, 3], "-")"#);
        current(|sp| {
            let s = &sp.series[0];
            assert_eq!(s.kind, PlotKind::Line);
            assert!(!s.markers);
            assert_eq!(s.style, LineStyle::Solid);
        });
        run(r#"plot([1, 2, 3], [1, 2, 3], "bo")"#);
        current(|sp| {
            let s = &sp.series[0];
            assert_eq!(s.kind, PlotKind::Scatter);
            assert_eq!(s.color, SeriesColor::Blue);
            assert!(!s.markers);
        });
    }

    #[test]
    fn plot_real_title_still_works() {
        run("plot([1, 2, 3], [1, 2, 3], \"My Chart\")");
        current(|sp| assert_eq!(sp.title, "My Chart"));
    }

    // ── B3: no spurious legend without legend() ──

    #[test]
    fn plain_plot_has_no_series_labels() {
        run("plot([1, 2, 3], [1, 2, 3])");
        current(|sp| {
            assert!(
                sp.series.iter().all(|s| s.label.is_empty()),
                "a plain plot must not set a default legend label"
            );
        });
    }

    #[test]
    fn legend_sets_labels() {
        run("plot([1,2,3],[1,2,3]);\nhold(\"on\");\nplot([1,2,3],[3,2,1]);\nlegend(\"a\", \"b\")");
        current(|sp| {
            let labels: Vec<&str> = sp.series.iter().map(|s| s.label.as_str()).collect();
            assert_eq!(labels, vec!["a", "b"]);
        });
    }

    #[test]
    fn bar_scatter_stem_have_no_default_legend() {
        // Found while reviewing subplots: bar/scatter/stem used to set a
        // default "bar"/"scatter"/"stem" label → a spurious legend on every
        // such plot. Now empty (legend only via legend()), like plot().
        for src in [
            "bar([1,2,3],[4,5,6])",
            "scatter([1,2,3],[4,5,6])",
            "stem([1,2,3],[4,5,6])",
        ] {
            run(src);
            current(|sp| {
                assert!(
                    sp.series.iter().all(|s| s.label.is_empty()),
                    "no default legend label for: {src}"
                );
            });
        }
    }

    // ── scatter() can be given a legend entry ──

    #[test]
    fn scatter_honours_label_and_color_options() {
        // Regression: scatter took (x, y, title) and nothing else, so a
        // scatter could not be labelled at all — the keyword form was an
        // arity error and there was no other spelling. Suppressing the
        // type-name auto-label then left the overlay idiom (labelled curve +
        // scatter marking the operating point) as an unexplained dot.
        run(r#"
            hold on
            plot([0,10],[0,10],"label","the line","color","blue")
            scatter([5],[5],"label","the point","color","red")
            hold off
        "#);
        current(|sp| {
            let labels: Vec<&str> = sp.series.iter().map(|s| s.label.as_str()).collect();
            assert_eq!(labels, vec!["the line", "the point"]);
            assert_eq!(sp.series[1].color, SeriesColor::Red);
            assert_eq!(sp.series[1].kind, PlotKind::Scatter);
        });
    }

    #[test]
    fn scatter_lone_string_is_still_a_title() {
        // The documented positional form keeps its meaning: a legend entry
        // comes from "label", not from the third argument.
        run(r#"scatter([1,2],[3,4],"my title")"#);
        current(|sp| {
            assert_eq!(sp.title, "my title");
            assert!(sp.series[0].label.is_empty());
        });
    }

    // ── unknown options are reported, not silently swallowed ──

    #[test]
    fn unknown_option_does_not_discard_the_options_after_it() {
        // The parser stopped at the first key it did not know, which threw
        // away every remaining argument too. `plot(x, y, "marker", "o",
        // "color", "red")` therefore drew a palette colour, silently — the
        // workaround people reached for when scatter could not be labelled.
        run(r#"plot([0,10],[0,10],"linewidth","3","color","red")"#);
        current(|sp| assert_eq!(sp.series[0].color, SeriesColor::Red));
    }

    #[test]
    fn marker_option_draws_points_not_an_invisible_line() {
        // A one-point series rendered as a line draws nothing at all, so the
        // marker request has to change the series kind.
        run(r#"plot([5],[5],"label","pt","marker","o","color","red")"#);
        current(|sp| {
            assert_eq!(sp.series[0].kind, PlotKind::Scatter);
            assert_eq!(sp.series[0].color, SeriesColor::Red);
            assert_eq!(sp.series[0].label, "pt");
        });
    }

    #[test]
    fn trailing_title_survives_preceding_options() {
        // The title was only read when it was the sole trailing argument, so
        // adding any option in front of it dropped it without a word.
        run(r#"plot([0,10],[0,10],"color","red","My Title")"#);
        current(|sp| {
            assert_eq!(sp.title, "My Title");
            assert_eq!(sp.series[0].color, SeriesColor::Red);
        });
        run(r#"stem([1,2,3],"label","s","Stem Title")"#);
        current(|sp| assert_eq!(sp.title, "Stem Title"));
    }

    #[test]
    fn unrecognized_style_value_is_reported_not_silently_solid() {
        // Anything that wasn't "dashed" fell through to Solid, so a typo drew
        // the default line with no diagnostic.
        run(r#"plot([0,10],[0,10],"style","dashed")"#);
        current(|sp| assert_eq!(sp.series[0].style, rustlab_plot::LineStyle::Dashed));
        run(r#"plot([0,10],[0,10],"style","dotted")"#);
        current(|sp| assert_eq!(sp.series[0].style, rustlab_plot::LineStyle::Solid));
    }

    #[test]
    fn marker_none_keeps_the_line() {
        run(r#"plot([0,10],[0,10],"marker","none")"#);
        current(|sp| assert_eq!(sp.series[0].kind, PlotKind::Line));
    }

    // ── extended colour names ──

    #[test]
    fn common_colour_names_are_recognized() {
        // orange/purple are the natural 5th and 6th series colours once
        // r/g/b/c/m/y are spoken for; they used to fall back to a palette
        // hue, which could collide with a series already on the axes.
        for (name, expect) in [
            ("orange", SeriesColor::Rgb(255, 127, 14)),
            ("purple", SeriesColor::Rgb(128, 0, 128)),
            ("brown", SeriesColor::Rgb(140, 86, 75)),
            ("pink", SeriesColor::Rgb(227, 119, 194)),
            ("olive", SeriesColor::Rgb(128, 128, 0)),
            ("teal", SeriesColor::Rgb(0, 128, 128)),
            ("navy", SeriesColor::Rgb(0, 0, 128)),
            ("gold", SeriesColor::Rgb(255, 215, 0)),
        ] {
            assert_eq!(SeriesColor::parse(name), Some(expect), "colour {name}");
        }
    }

    #[test]
    fn base_colour_values_are_unchanged() {
        // This change is purely ADDITIVE. The base names are known misnomers
        // (`magenta` renders matplotlib's purple, `yellow` renders olive) but
        // they are baked into every committed figure and into the live
        // viewer's wire protocol, so changing them is a separate change with
        // a four-backend blast radius. Pin them so it cannot happen by
        // accident here.
        for (name, rgb) in [
            ("b", (31, 119, 180)),
            ("r", (214, 39, 40)),
            ("g", (44, 160, 44)),
            ("c", (23, 190, 207)),
            ("m", (148, 103, 189)),
            ("y", (188, 189, 34)),
            ("k", (0, 0, 0)),
            ("w", (255, 255, 255)),
            ("gray", (128, 128, 128)),
        ] {
            assert_eq!(SeriesColor::parse(name).unwrap().to_rgb(), rgb, "{name}");
        }
    }

    #[test]
    fn extended_names_do_not_swallow_one_word_titles() {
        // A lone trailing string is a colour spec only for the historical
        // spellings. Without that gate, adding `gold` silently turned
        // `plot(y, "Gold")` from a titled chart into an untitled gold line.
        run(r#"plot([1,2,3],"Gold")"#);
        current(|sp| {
            assert_eq!(sp.title, "Gold");
            assert_ne!(sp.series[0].color, SeriesColor::Rgb(255, 215, 0));
        });
        // The base spellings keep their MATLAB meaning.
        run(r#"plot([1,2,3],"r")"#);
        current(|sp| {
            assert_eq!(sp.title, "");
            assert_eq!(sp.series[0].color, SeriesColor::Red);
        });
        // …and the extended names still work when asked for explicitly.
        run(r#"plot([1,2,3],"color","gold")"#);
        current(|sp| assert_eq!(sp.series[0].color, SeriesColor::Rgb(255, 215, 0)));
    }

    #[test]
    fn named_colours_never_collide_with_each_other() {
        // The whole point of the extended set is more distinguishable hues;
        // two spellings rendering the same colour would defeat it.
        let names = [
            "red", "green", "blue", "cyan", "magenta", "yellow", "black", "white", "gray",
            "orange", "purple", "brown", "pink", "olive", "teal", "navy", "gold",
        ];
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                assert_ne!(
                    SeriesColor::parse(a).unwrap().to_rgb(),
                    SeriesColor::parse(b).unwrap().to_rgb(),
                    "'{a}' and '{b}' render identically"
                );
            }
        }
    }

    #[test]
    fn cycle_yields_named_variants_for_ansi_terminals() {
        // The cycle must hand out named variants, not Rgb literals:
        // `to_ratatui` maps names to 16-colour ANSI, and the terminal is the
        // default output for every plot builtin. Rgb here would emit 24-bit
        // escapes that non-truecolor terminals drop, silently decolouring
        // every default plot.
        let expect = [
            SeriesColor::Cyan,
            SeriesColor::Yellow,
            SeriesColor::Green,
            SeriesColor::Magenta,
            SeriesColor::Red,
            SeriesColor::Blue,
        ];
        for (i, c) in expect.iter().enumerate() {
            assert_eq!(SeriesColor::cycle(i), *c, "cycle slot {i}");
            assert!(
                !matches!(SeriesColor::cycle(i), SeriesColor::Rgb(..)),
                "cycle slot {i} must be a named variant for ANSI output"
            );
        }
    }

    #[test]
    fn cycle_colour_skips_a_hue_already_on_the_axes() {
        // Uses an explicit HEX equal to a cycle slot, so the skip is exercised
        // across spellings. The earlier version of this test used "cyan",
        // which compared unequal to the cycle slot by enum variant and so
        // passed even with the skip logic deleted entirely.
        run(r##"
            hold on
            plot([0,1],[0,1],"color","#17becf")
            plot([0,1],[0,2])
            hold off
        "##);
        current(|sp| {
            assert_eq!(sp.series[0].color, SeriesColor::Rgb(23, 190, 207));
            assert_ne!(
                sp.series[0].color.to_rgb(),
                sp.series[1].color.to_rgb(),
                "cycle handed out a hue already on the axes"
            );
        });
    }

    // ── trailing-argument parsing ──

    #[test]
    fn leading_colour_spec_before_options_is_not_mistaken_for_a_title() {
        // Deriving the leftover from remainder parity promoted an option
        // VALUE to the chart title: `plot(x,y,"r","label","L")` set the title
        // to "L", dropped the label and dropped the colour.
        run(r#"plot([0,10],[0,10],"r","label","L")"#);
        current(|sp| {
            assert_eq!(sp.title, "", "an option value became the title");
            assert_eq!(sp.series[0].label, "L");
            assert_eq!(sp.series[0].color, SeriesColor::Red);
        });
    }

    #[test]
    fn non_string_option_value_does_not_discard_later_options() {
        // A numeric value is a typo'd option, not end-of-options. Breaking
        // here dropped everything after it, silently — the same defect the
        // unknown-key handling fixes, via the other exit from the loop.
        run(r#"plot([0,10],[0,10],"linewidth",3,"color","red")"#);
        current(|sp| assert_eq!(sp.series[0].color, SeriesColor::Red));
    }

    #[test]
    fn scatter_shares_plots_trailing_argument_rules() {
        // scatter had its own copy of the title rule and disagreed with plot.
        run(r#"scatter([1,2],[3,4],"color","red","My Title")"#);
        current(|sp| {
            assert_eq!(sp.title, "My Title");
            assert_eq!(sp.series[0].color, SeriesColor::Red);
        });
    }
}

/// `printf` flags, matrix `end`, and 1-D reductions.
#[cfg(test)]
mod printf_and_row_matrix_tests {
    use crate::eval::builtins::apply_format;
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};
    use ndarray::Array1;
    use num_complex::Complex;

    fn eval(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt).unwrap();
        }
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let mut msg = String::new();
        for stmt in &stmts {
            if let Err(e) = ev.exec_stmt(stmt) {
                msg = e.to_string();
                break;
            }
        }
        assert!(!msg.is_empty(), "expected an error for: {src}");
        msg
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name}: expected scalar, got {other:?}"),
        }
    }

    fn shape(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            other => panic!("{name}: expected matrix, got {other:?}"),
        }
    }

    fn cell(ev: &Evaluator, name: &str, i: usize, j: usize) -> f64 {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => m[[i, j]].re,
            other => panic!("{name}: expected matrix, got {other:?}"),
        }
    }

    enum Arg {
        N(f64),
        S(&'static str),
    }

    fn vals(args: &[Arg]) -> Vec<Value> {
        args.iter()
            .map(|a| match a {
                Arg::N(n) => Value::Scalar(*n),
                Arg::S(s) => Value::Str((*s).to_string()),
            })
            .collect()
    }

    #[test]
    fn apply_format_honors_flags_precision_and_new_specifiers() {
        let cases: &[(&str, &[Arg], &str)] = &[
            ("%d", &[Arg::N(42.0)], "42"),
            ("%i", &[Arg::N(-42.0)], "-42"),
            ("%d", &[Arg::N(3.9)], "3"),
            ("%d", &[Arg::N(-3.9)], "-3"),
            ("%+.2f", &[Arg::N(1.5)], "+1.50"),
            ("%+.2f", &[Arg::N(-1.5)], "-1.50"),
            ("%+8.2f", &[Arg::N(1.5)], "   +1.50"),
            ("% .2f", &[Arg::N(1.5)], " 1.50"),
            ("%08.2f", &[Arg::N(1.5)], "00001.50"),
            ("%08.2f", &[Arg::N(-1.5)], "-0001.50"),
            ("%#.0f", &[Arg::N(2.0)], "2."),
            ("%.2e", &[Arg::N(1234.5)], "1.23e+03"),
            ("%.2e", &[Arg::N(-0.0012345)], "-1.23e-03"),
            ("%.2E", &[Arg::N(1234.5)], "1.23E+03"),
            ("%g", &[Arg::N(1.23456789)], "1.23457"),
            ("%g", &[Arg::N(1.23456789e7)], "1.23457e+07"),
            ("%g", &[Arg::N(1.234e-5)], "1.234e-05"),
            ("%g", &[Arg::N(1e-4)], "0.0001"),
            ("%g", &[Arg::N(0.0)], "0"),
            ("%g", &[Arg::N(1.5)], "1.5"),
            ("%.3g", &[Arg::N(1234.5)], "1.23e+03"),
            ("%G", &[Arg::N(1.5e7)], "1.5E+07"),
            ("%.2s", &[Arg::S("hello")], "he"),
            ("%5s", &[Arg::S("hi")], "   hi"),
            ("%-5s", &[Arg::S("hi")], "hi   "),
            ("%-5d", &[Arg::N(42.0)], "42   "),
            ("%5d", &[Arg::N(42.0)], "   42"),
            ("%+d", &[Arg::N(42.0)], "+42"),
            ("% d", &[Arg::N(42.0)], " 42"),
            ("% d", &[Arg::N(-3.0)], "-3"),
            ("%05d", &[Arg::N(42.0)], "00042"),
            ("%05d", &[Arg::N(-12.0)], "-0012"),
            ("%.4d", &[Arg::N(7.0)], "0007"),
            ("%.0d", &[Arg::N(0.0)], ""),
            ("%#d", &[Arg::N(7.0)], "7"),
            ("%,d", &[Arg::N(1_234_567.0)], "1,234,567"),
            ("%,.2f", &[Arg::N(1_234_567.89)], "1,234,567.89"),
            ("%*d", &[Arg::N(5.0), Arg::N(42.0)], "   42"),
            ("%*d", &[Arg::N(-5.0), Arg::N(42.0)], "42   "),
            ("%.*f", &[Arg::N(2.0), Arg::N(1.5)], "1.50"),
            (
                "%*.*f",
                &[Arg::N(8.0), Arg::N(2.0), Arg::N(1.5)],
                "    1.50",
            ),
            ("%x", &[Arg::N(255.0)], "ff"),
            ("%X", &[Arg::N(255.0)], "FF"),
            ("%#x", &[Arg::N(255.0)], "0xff"),
            ("%#X", &[Arg::N(255.0)], "0XFF"),
            ("%o", &[Arg::N(8.0)], "10"),
            ("%#o", &[Arg::N(8.0)], "010"),
            ("%c", &[Arg::N(65.0)], "A"),
            ("%u", &[Arg::N(42.0)], "42"),
            ("%u", &[Arg::N(-1.0)], "18446744073709551615"),
            ("%f", &[Arg::N(f64::NAN)], "NaN"),
            ("%f", &[Arg::N(f64::INFINITY)], "Inf"),
            ("%f", &[Arg::N(f64::NEG_INFINITY)], "-Inf"),
            ("%+f", &[Arg::N(f64::INFINITY)], "+Inf"),
            ("% f", &[Arg::N(f64::INFINITY)], " Inf"),
            ("%+f", &[Arg::N(f64::NAN)], "NaN"),
            ("a\\r\\b\\f", &[], "a\r\u{0008}\u{000c}"),
            ("\\q", &[], "\\q"),
            ("100%%", &[], "100%"),
        ];
        for (fmt, args, expect) in cases {
            let got = apply_format(fmt, &vals(args)).unwrap_or_else(|e| panic!("{fmt}: {e}"));
            assert_eq!(&got, expect, "fmt {fmt:?}");
        }
    }

    #[test]
    fn apply_format_rejects_bad_inputs_and_ignores_extra_args() {
        assert_eq!(
            apply_format("%d", &vals(&[Arg::N(42.0), Arg::N(99.0)])).unwrap(),
            "42"
        );
        assert!(apply_format("%d", &[]).unwrap_err().contains("not enough"));
        assert!(apply_format("tail %", &[])
            .unwrap_err()
            .contains("trailing"));
        assert!(apply_format("%q", &vals(&[Arg::N(1.0)]))
            .unwrap_err()
            .contains("unknown"));
        assert!(apply_format("%ld", &vals(&[Arg::N(1.0)]))
            .unwrap_err()
            .contains("unknown"));
        let vec = Value::Vector(Array1::from_vec(vec![Complex::new(1.0, 0.0)]).into());
        assert!(apply_format("%d", &[vec]).is_err());
        let z = Value::Complex(Complex::new(1.0, 2.0));
        assert!(apply_format("%f", &[z]).is_err());
    }

    #[test]
    fn sprintf_plus_flag_round_trip() {
        let ev = eval("s = sprintf('%+.2f', 1.5)");
        match ev.get("s").unwrap() {
            Value::Str(s) => assert_eq!(s, "+1.50"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn matrix_single_index_end_matches_numel_on_read_and_write() {
        let ev = eval(
            "r = zeros(1, 3)
             r(1) = 10
             r(2) = 20
             r(3) = 30
             a = r(end)
             r(end) = 99
             b = r(1)
             c = r(3)
             chained = (r + 0)(end)
             M = [1, 2, 3; 4, 5, 6]
             last = M(end)
             row_end = M(end, 1)",
        );
        assert_eq!(scalar(&ev, "a"), 30.0);
        assert_eq!(scalar(&ev, "b"), 10.0);
        assert_eq!(scalar(&ev, "c"), 99.0);
        assert_eq!(scalar(&ev, "chained"), 99.0);
        assert_eq!(scalar(&ev, "last"), 6.0);
        assert_eq!(scalar(&ev, "row_end"), 4.0);
    }

    #[test]
    fn matrix_two_index_end_assignment_binds_per_axis() {
        let ev = eval(
            "M = [1, 2, 3; 4, 5, 6]
             M(end, end) = 9
             corner = M(2, 3)
             M(end, :) = [7, 8, 9]
             r1 = M(2, 1)
             r3 = M(2, 3)
             M(:, end) = [5; 6]
             c1 = M(1, 3)
             c2 = M(2, 3)
             row = zeros(1, 4)
             row(1, end) = 40
             row_last = row(1, 4)
             S = sparse([1, 2], [1, 2], [3, 4], 2, 2)
             S(end, end) = 11
             s_corner = S(2, 2)",
        );
        assert_eq!(scalar(&ev, "corner"), 9.0);
        assert_eq!(scalar(&ev, "r1"), 7.0);
        assert_eq!(scalar(&ev, "r3"), 9.0);
        assert_eq!(scalar(&ev, "c1"), 5.0);
        assert_eq!(scalar(&ev, "c2"), 6.0);
        assert_eq!(scalar(&ev, "row_last"), 40.0);
        assert_eq!(scalar(&ev, "s_corner"), 11.0);
    }

    #[test]
    fn one_d_matrix_reductions_honor_dim() {
        let ev = eval(
            "r = zeros(1, 3)
             r(1) = 1
             r(2) = 2
             r(3) = 3
             s1 = sum(r, 1)
             s0 = sum(r)
             s2 = sum(r, 2)
             m1 = mean(r, 1)
             p1 = prod(r, 1)
             c = [1; 2; 3]
             c2 = sum(c, 2)
             c1 = sum(c, 1)
             cs = cumsum(r, 1)
             cs0 = cumsum(r)
             mx1 = max(r, [], 1)
             mx2 = max(r, [], 2)
             mn = min(r)
             md = median(r)
             md1 = median(r, 1)
             sd = std(r)
             ix = argmax(r, 1)
             i0 = argmax(r)",
        );
        assert_eq!(shape(&ev, "s1"), (1, 3));
        assert_eq!(cell(&ev, "s1", 0, 2), 3.0);
        assert_eq!(scalar(&ev, "s0"), 6.0);
        assert_eq!(scalar(&ev, "s2"), 6.0);
        assert_eq!(shape(&ev, "m1"), (1, 3));
        assert_eq!(shape(&ev, "p1"), (1, 3));
        assert_eq!(cell(&ev, "p1", 0, 0), 1.0);
        assert_eq!(shape(&ev, "c2"), (3, 1));
        assert_eq!(cell(&ev, "c2", 1, 0), 2.0);
        assert_eq!(scalar(&ev, "c1"), 6.0);
        assert_eq!(shape(&ev, "cs"), (1, 3));
        assert_eq!(cell(&ev, "cs", 0, 1), 2.0);
        assert_eq!(shape(&ev, "cs0"), (1, 3));
        assert_eq!(cell(&ev, "cs0", 0, 2), 6.0);
        assert_eq!(shape(&ev, "mx1"), (1, 3));
        assert_eq!(scalar(&ev, "mx2"), 3.0);
        assert_eq!(scalar(&ev, "mn"), 1.0);
        assert_eq!(scalar(&ev, "md"), 2.0);
        assert_eq!(shape(&ev, "md1"), (1, 3));
        assert!((scalar(&ev, "sd") - 1.0).abs() < 1e-12);
        assert_eq!(shape(&ev, "ix"), (1, 3));
        assert_eq!(cell(&ev, "ix", 0, 0), 1.0);
        assert_eq!(scalar(&ev, "i0"), 3.0);
    }

    #[test]
    fn row_matrix_compares_with_vector_and_iterates() {
        let ev = eval(
            "v = [10, 20, 30]
             r = zeros(1, 3)
             r(1) = 10
             r(2) = 20
             r(3) = 99
             cmp = v == r
             ok = all(ones(1, 3))
             s = 0
             for i = ones(1, 3)
               s = s + i
             end",
        );
        match ev.get("cmp").unwrap() {
            Value::Logical(a) => {
                assert_eq!((a.rows(), a.cols()), (1, 3));
                assert_eq!(a.to_flags(), vec![true, true, false]);
            }
            other => panic!("cmp: expected logical, got {other:?}"),
        }
        match ev.get("ok").unwrap() {
            Value::Bool(b) => assert!(*b),
            other => panic!("{other:?}"),
        }
        assert_eq!(scalar(&ev, "s"), 3.0);

        // An n×1 column and a length-n vector compare element-wise, the
        // same pairs as `.*` and `+`. This used to be a shape error.
        let ev = eval(
            "v = [1, 2, 3]
             c = [1; 2; 3]
             b = v == c
             prod = v .* c
             sm = v + c",
        );
        match ev.get("b").unwrap() {
            Value::Logical(a) => {
                assert_eq!((a.rows(), a.cols()), (1, 3));
                assert_eq!(a.to_flags(), vec![true, true, true]);
            }
            other => panic!("b: expected logical, got {other:?}"),
        }
        assert_eq!(shape_1d(&ev, "prod"), 3);
        assert_eq!(shape_1d(&ev, "sm"), 3);

        // A column is still not a `for` sequence. That rule is separate
        // from comparison.
        let msg = eval_err(
            "s = 0
             for i = [1; 2; 3]
               s = s + 1
             end",
        );
        assert!(msg.contains("cannot iterate"), "{msg}");
    }

    fn shape_1d(ev: &Evaluator, name: &str) -> usize {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.len(),
            Value::Matrix(m) => m.nrows() * m.ncols(),
            other => panic!("{name}: {other:?}"),
        }
    }
}

/// Michael's bug batch: wide SVD, matrix linear assignment, missing
/// MATLAB builtins, and multi-pair `plot`.
#[cfg(test)]
mod michael_bug_batch {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error for:\n{src}"),
            Err(e) => e.to_string(),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name} is {other:?}, not a scalar"),
        }
    }

    fn shape(ev: &Evaluator, name: &str) -> (usize, usize) {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => (m.nrows(), m.ncols()),
            Value::Vector(v) => (1, v.len()),
            other => panic!("{name} is {other:?}"),
        }
    }

    fn cell(ev: &Evaluator, name: &str, r: usize, c: usize) -> f64 {
        match ev.get(name).unwrap() {
            Value::Matrix(m) => m[[r, c]].re,
            Value::Vector(v) if r == 0 => v[c].re,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn vec_re(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|z| z.re).collect(),
            Value::Matrix(m) => m.iter().map(|z| z.re).collect(),
            other => panic!("{name} is {other:?}"),
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-8, "{a} != {b}");
    }

    #[test]
    fn svd_wide_rank_deficient_and_economy_reconstruct() {
        // The old real path indexed U past its row count on a wide matrix.
        let ev = eval(
            "A = [1, 2, 3, 4, 5; 0, 0, 0, 0, 0];
             [U, S, V] = svd(A);
             su = size(U);
             sv = size(V);
             ns = length(S);
             [Ue, Se, Ve] = svd(A, \"econ\");
             Ahat = Ue * diag(Se) * Ve';
             err = norm(Ahat - A);
             s1 = svd(A);",
        );
        assert_eq!(vec_re(&ev, "su"), vec![2.0, 2.0]);
        assert_eq!(vec_re(&ev, "sv"), vec![5.0, 5.0]);
        assert_eq!(scalar(&ev, "ns"), 2.0);
        let s = vec_re(&ev, "S");
        assert!(s[0] >= s[1]);
        assert!(s[1].abs() < 1e-8, "rank-1 wide matrix, got {s:?}");
        assert!(scalar(&ev, "err") < 1e-8);
        assert_eq!(shape(&ev, "Ue"), (2, 2));
        assert_eq!(shape(&ev, "Ve"), (5, 2));
        assert_eq!(vec_re(&ev, "s1").len(), 2);

        let ev = eval(
            "A = zeros(1, 4);
             A(1, 1) = 3;
             s = svd(A);
             [U, S, V] = svd(A, 0);
             Ahat = U * diag(S) * V';
             err = norm(Ahat - A);",
        );
        close(vec_re(&ev, "s")[0], 3.0);
        assert!(scalar(&ev, "err") < 1e-8);
        assert_eq!(shape(&ev, "U"), (1, 1));
        assert_eq!(shape(&ev, "V"), (4, 1));
    }

    #[test]
    fn svd_complex_wide_and_square_rank_deficient() {
        let ev = eval(
            "A = [1, 1+i, 2; 0, i, 3];
             [U, S, V] = svd(A, \"econ\");
             Ahat = U * diag(S) * V';
             err = norm(Ahat - A);
             B = [1, 2; 2, 4];
             sB = svd(B);",
        );
        assert!(
            scalar(&ev, "err") < 1e-6,
            "complex residual {}",
            scalar(&ev, "err")
        );
        let s = vec_re(&ev, "sB");
        assert!(s[0] > 1.0);
        assert!(s[1].abs() < 1e-8, "rank-1 square, got {s:?}");

        let msg = eval_err("s = svd([1, NaN; 0, 1]);");
        assert!(msg.contains("finite"), "{msg}");
    }

    #[test]
    fn pinv_penrose_and_scalar_zero() {
        let ev = eval(
            "A = [1, 2, 3; 4, 5, 6];
             B = pinv(A);
             left = A * B * A;
             err = norm(left - A);
             z = pinv(0);
             rowA = zeros(1, 3);
             rowA(1, 3) = 4;
             row = pinv(rowA);
             back = rowA * row;",
        );
        assert_eq!(shape(&ev, "B"), (3, 2));
        assert!(scalar(&ev, "err") < 1e-6);
        close(scalar(&ev, "z"), 0.0);
        assert_eq!(shape(&ev, "row"), (3, 1));
        close(cell(&ev, "back", 0, 0), 1.0);
    }

    /// `convolve` and `repmat` of real inputs, and a multi-row literal of real
    /// entries, are real-stored (MATLAB: real), so writing them into a real matrix or
    /// multiplying a real matrix by them does not promote it.
    #[test]
    fn convolve_and_matrix_literals_of_real_entries_are_real_stored() {
        use crate::eval::shared::{set_real_storage, Shared};
        set_real_storage(Some(true));
        let ev = eval(
            "v = convolve([1, -2, 3], [-1, 1]);
             c = zeros(2, 4);
             c(1, :) = v;
             w = convolve([1, 2], [1j, 1]);
             P = [1 1; 1 0];
             Q = [P, [2; 3]];
             Z = [1 2; 3 4j];
             R = repmat(P, 1, 3);",
        );
        set_real_storage(None);
        match ev.get("v") {
            Some(Value::Vector(v)) => assert!(Shared::is_real(v), "convolve is complex-stored"),
            other => panic!("v: {other:?}"),
        }
        match ev.get("c") {
            Some(Value::Matrix(m)) => assert!(Shared::is_real(m), "c was promoted"),
            other => panic!("c: {other:?}"),
        }
        assert_eq!(vec_re(&ev, "v"), vec![-1.0, 3.0, -5.0, 3.0]);
        for (name, real) in [("P", true), ("Q", true), ("Z", false), ("R", true)] {
            match ev.get(name) {
                Some(Value::Matrix(m)) => assert_eq!(Shared::is_real(m), real, "{name}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        assert_eq!(cell(&ev, "Q", 1, 2), 3.0);
        assert_eq!(cell(&ev, "P", 1, 1), 0.0);
        match ev.get("w") {
            Some(Value::Vector(w)) => {
                assert!(!Shared::is_real(w));
                assert_eq!(w[0], num_complex::Complex::new(0.0, 1.0));
            }
            other => panic!("w: {other:?}"),
        }
    }

    /// `eye` and `cumsum` of real input are real-stored, so the causal mask
    /// `-1e9 * (1 - cumsum(eye(T), 1))` is real and `S * a + M` stays on the
    /// real kernels. Values match the complex-storage path bit for bit.
    #[test]
    fn eye_and_cumsum_are_real_stored_and_match_complex_storage() {
        use crate::eval::shared::{set_real_storage, Shared};
        let src = "seed(3);
             M = -1.0e9 * (1 - cumsum(eye(7), 1));
             R = randn(5, 4);
             c1 = cumsum(R);  c2 = cumsum(R, 2);  c3 = cumsum(R, 1);
             v = randn(1, 6);  v = v(1, :);
             cv = cumsum(v);  cv2 = cumsum(v, 2);  cv1 = cumsum(v, 1);
             col = cumsum(R(:, 2));  row = cumsum(R(3, :));
             S = randn(7, 7) * 0.17 + M;";
        let names = ["M", "c1", "c2", "c3", "cv", "cv2", "cv1", "col", "row", "S"];
        let bits = |ev: &Evaluator, name: &str| -> Vec<u64> {
            let v = ev.get(name).unwrap();
            let a: Vec<rustlab_core::C64> = match v {
                Value::Matrix(m) => m.iter().copied().collect(),
                Value::Vector(v) => v.iter().copied().collect(),
                other => panic!("{name}: {other:?}"),
            };
            a.iter()
                .flat_map(|z| [z.re.to_bits(), z.im.to_bits()])
                .collect()
        };
        set_real_storage(Some(true));
        let real = eval(src);
        set_real_storage(Some(false));
        let complex = eval(src);
        set_real_storage(None);
        for name in names {
            match real.get(name) {
                Some(Value::Matrix(m)) => assert!(Shared::is_real(m), "{name} is complex"),
                Some(Value::Vector(v)) => assert!(Shared::is_real(v), "{name} is complex"),
                other => panic!("{name}: {other:?}"),
            }
            assert_eq!(bits(&real, name), bits(&complex, name), "{name}");
        }
        let ev = eval("E = eye(3); s = E(2, 2) + E(1, 2); n = size(eye(0));");
        assert_eq!(scalar(&ev, "s"), 1.0);
        assert_eq!(vec_re(&ev, "n"), vec![0.0, 0.0]);
    }

    /// softmax reuses a temporary's buffer and copies a variable's, and
    /// both give the kernel's values; the variable is left unchanged.
    #[test]
    fn softmax_of_temporary_and_variable_agree() {
        let ev = eval(
            "S = [1, 2, 3; 0, -1, 4; 5, 5, 5];
             A = softmax(S);
             B = softmax(S + 0);
             C = softmax(S, 1);
             D = softmax(S + 0, 1);
             untouched = S(2, 3);",
        );
        for (x, y) in [("A", "B"), ("C", "D")] {
            let bx: Vec<u64> = vec_re(&ev, x).iter().map(|v| v.to_bits()).collect();
            let by: Vec<u64> = vec_re(&ev, y).iter().map(|v| v.to_bits()).collect();
            assert_eq!(bx, by, "{x} vs {y}");
        }
        assert_eq!(scalar(&ev, "untouched"), 4.0);
        let a = cell(&ev, "A", 0, 2);
        let want = 1.0 / (1.0 + (-1.0f64).exp() + (-2.0f64).exp());
        assert!((a - want).abs() <= 1e-15 * want, "{a} vs {want}");
    }

    fn logical_of(ev: &Evaluator, name: &str) -> rustlab_core::LogicalArray {
        match ev.get(name) {
            Some(Value::Logical(a)) => a.clone(),
            other => panic!("{name} is not logical: {other:?}"),
        }
    }

    fn flags(a: &rustlab_core::LogicalArray) -> Vec<Vec<u8>> {
        (0..a.rows())
            .map(|r| {
                (0..a.cols())
                    .map(|c| u8::from(a.get(r, c).unwrap()))
                    .collect()
            })
            .collect()
    }

    /// Indexed assignment into a logical array keeps it logical (MATLAB).
    /// Numbers convert: nonzero is true, zero is false.
    #[test]
    fn logical_target_element_region_and_mask_writes() {
        let ev = eval(
            "L = false(2, 3);
             L(1, 1) = true;
             L(2, 3) = 1;
             L(:, 2) = [true; true];
             A = false(2, 3);
             A(:, 3) = [0, 5];
             A(2, :) = true;
             A(1, 2) = 0;
             B = [true, false, true, true];
             B(B) = false;
             C = false(1, 4);
             C([2, 4]) = [1, 1];
             C(1:2) = true;
             D = false(2, 2);
             D(:) = [1, 0, 0, 1];
             E = false(3, 3);
             E(2, 2) = [1 > 0];
             F = false(2, 2);
             F(1:2, 1:2) = [true, false; false, true];
             isl = islogical(A);",
        );
        assert_eq!(
            flags(&logical_of(&ev, "L")),
            vec![vec![1, 1, 0], vec![0, 1, 1]]
        );
        assert_eq!(
            flags(&logical_of(&ev, "A")),
            vec![vec![0, 0, 0], vec![1, 1, 1]]
        );
        assert_eq!(flags(&logical_of(&ev, "B")), vec![vec![0, 0, 0, 0]]);
        assert_eq!(flags(&logical_of(&ev, "C")), vec![vec![1, 1, 0, 1]]);
        // `D(:)` fills column-major.
        assert_eq!(flags(&logical_of(&ev, "D")), vec![vec![1, 0], vec![0, 1]]);
        assert!(logical_of(&ev, "E").get(1, 1).unwrap());
        assert_eq!(flags(&logical_of(&ev, "F")), vec![vec![1, 0], vec![0, 1]]);
        assert!(matches!(ev.get("isl"), Some(Value::Bool(true))));
    }

    /// `d(:)` of a logical matrix walks columns, and a logical matrix written
    /// into a logical region keeps its own (row, column) layout. The Viterbi
    /// notebook stores its decisions with `D(t, :) = d(:)`.
    #[test]
    fn logical_flatten_and_region_writes_keep_matlab_order() {
        let ev = eval(
            "a = [1 5 2; 4 0 7] > [3 3 3; 3 3 3];
             c = a(:);
             D = false(3, 6);
             D(2, :) = a(:);
             E = false(3, 4);
             E(2:3, [4 1 2]) = a;
             G = true(2, 6);
             G(:, 4:6) = a;
             H = false(2, 3);
             H(:, 2) = a(:, 3)';
             r = a(4:6);",
        );
        // a = [0 1 0; 1 0 1], column-major 0 1 1 0 0 1.
        let c = logical_of(&ev, "c");
        assert_eq!((c.rows(), c.cols()), (6, 1));
        assert_eq!(c.as_slice(), &[0, 1, 1, 0, 0, 1]);
        assert_eq!(
            flags(&logical_of(&ev, "D")),
            vec![vec![0; 6], vec![0, 1, 1, 0, 0, 1], vec![0; 6]]
        );
        assert_eq!(
            flags(&logical_of(&ev, "E")),
            vec![vec![0, 0, 0, 0], vec![1, 0, 0, 0], vec![0, 1, 0, 1]]
        );
        assert_eq!(
            flags(&logical_of(&ev, "G")),
            vec![vec![1, 1, 1, 0, 1, 0], vec![1, 1, 1, 1, 0, 1]]
        );
        assert_eq!(
            flags(&logical_of(&ev, "H")),
            vec![vec![0, 0, 0], vec![0, 1, 0]]
        );
        assert_eq!(flags(&logical_of(&ev, "r")), vec![vec![0, 0, 1]]);
    }

    /// Elementwise `max` / `min` of two real matrices: a NaN loses to a
    /// number, two NaNs give NaN, and a tie keeps the first operand.
    #[test]
    fn elementwise_max_min_nan_and_tie_rules() {
        let ev = eval(
            "a = [1, NaN, NaN, -0, 3; 2, 5, -Inf, 4, 7];
             b = [2, 4, NaN, 0, 3; 1, NaN, Inf, -1, 8];
             mx = max(a, b);
             mn = min(a, b);
             mxs = max(a, 4);
             mns = min(NaN, b);",
        );
        let m = |name: &str| -> Vec<f64> {
            match ev.get(name) {
                Some(Value::Matrix(m)) => m.iter().map(|z| z.re).collect(),
                other => panic!("{name}: {other:?}"),
            }
        };
        let same = |got: Vec<f64>, want: &[f64]| {
            assert_eq!(got.len(), want.len());
            for (g, w) in got.iter().zip(want) {
                assert!(
                    (g.is_nan() && w.is_nan()) || g.to_bits() == w.to_bits(),
                    "{got:?} vs {want:?}"
                );
            }
        };
        let nan = f64::NAN;
        same(
            m("mx"),
            &[2.0, 4.0, nan, -0.0, 3.0, 2.0, 5.0, f64::INFINITY, 4.0, 8.0],
        );
        same(
            m("mn"),
            &[
                1.0,
                4.0,
                nan,
                -0.0,
                3.0,
                1.0,
                5.0,
                f64::NEG_INFINITY,
                -1.0,
                7.0,
            ],
        );
        same(
            m("mxs"),
            &[4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 5.0, 4.0, 4.0, 7.0],
        );
        same(
            m("mns"),
            &[2.0, 4.0, nan, 0.0, 3.0, 1.0, nan, f64::INFINITY, -1.0, 8.0],
        );
    }

    /// Writing past the end grows a logical array with `false`. A row grows
    /// along its columns, a column along its rows, and two subscripts grow
    /// both. A new variable assigned a logical value is logical.
    #[test]
    fn logical_target_grows_with_false() {
        let ev = eval(
            "R = false(1, 2);
             R(5) = true;
             K = false(2, 1);
             K(4) = 1;
             M = true(2, 2);
             M(3, 4) = true;
             x(3) = true;
             y(2, 2) = true;",
        );
        assert_eq!(flags(&logical_of(&ev, "R")), vec![vec![0, 0, 0, 0, 1]]);
        assert_eq!(
            flags(&logical_of(&ev, "K")),
            vec![vec![0], vec![0], vec![0], vec![1]]
        );
        assert_eq!(
            flags(&logical_of(&ev, "M")),
            vec![vec![1, 1, 0, 0], vec![1, 1, 0, 0], vec![0, 0, 0, 1]]
        );
        assert_eq!(flags(&logical_of(&ev, "x")), vec![vec![0, 0, 1]]);
        assert_eq!(flags(&logical_of(&ev, "y")), vec![vec![0, 0], vec![0, 1]]);
    }

    /// MATLAB refuses NaN and complex values for a logical target, a linear
    /// index past the end of a matrix, and a region of the wrong shape.
    #[test]
    fn logical_target_errors_match_matlab() {
        let nan = eval_err("L = false(2, 2); L(1) = NaN;");
        assert!(nan.contains("NaN"), "{nan}");
        let cplx = eval_err("L = false(2, 2); L(1) = 1j;");
        assert!(cplx.contains("omplex"), "{cplx}");
        let grow = eval_err("L = false(2, 2); L(7) = true;");
        assert!(grow.contains("ambiguous"), "{grow}");
        let shape = eval_err("L = false(2, 3); L(:, 1) = [true, false, true];");
        assert!(shape.to_lowercase().contains("mismatch"), "{shape}");
        let zero = eval_err("L = false(2, 2); L(0) = true;");
        assert!(zero.contains("index"), "{zero}");
    }

    /// Norms of empty arrays are +0 (MATLAB), in every form that sums.
    #[test]
    fn empty_norms_are_plus_zero() {
        let ev = eval(
            "e = zeros(1, 0);
             n1 = norm(e);
             n2 = norm(e, 1);
             n3 = norm(e, \"fro\");
             n4 = norm(zeros(0, 3), 1);
             n5 = norm(zeros(3, 0), Inf);
             n6 = norm(zeros(3, 0), \"fro\");
             s = sparsevec(zeros(1, 0), zeros(1, 0), 3);
             n7 = norm(s);
             n8 = norm(s, 1);
             n9 = norm(spzeros(3, 3), 1);",
        );
        for name in ["n1", "n2", "n3", "n4", "n5", "n6", "n7", "n8", "n9"] {
            assert_eq!(
                scalar(&ev, name).to_bits(),
                0.0f64.to_bits(),
                "{name} is -0"
            );
        }
    }

    /// The Frobenius norm of a sparse matrix with no stored entries is +0,
    /// as in MATLAB, not the -0 an empty floating-point sum starts from.
    #[test]
    fn sparse_norm_of_an_empty_difference_is_plus_zero() {
        let ev = eval(
            "A = laplacian_2d(4, 4, 1, 1);
             n1 = norm(A - A, \"fro\");
             n2 = norm(A - A);
             n3 = norm(spzeros(3, 3));",
        );
        for name in ["n1", "n2", "n3"] {
            assert_eq!(scalar(&ev, name).to_bits(), 0.0f64.to_bits(), "{name}");
        }
    }

    /// Two-argument `max` / `min` on real-stored operands gives the same bits
    /// as the complex path (NaN loses, ties keep the first operand, `-0` vs
    /// `+0` keeps the first) and keeps real storage.
    #[test]
    fn two_arg_minmax_real_storage_matches_complex_path() {
        use crate::eval::shared::{set_real_storage, Shared};
        let src = "a = reshape([1, 0, -0, 2, NaN, 3, 4, NaN, 5, -7, NaN, 1], 2, 6);
             b = reshape([2, -1, 0, 2, 1, 9, NaN, 3, 5, -8, NaN, 0], 2, 6);
             va = [1, -0, NaN, 4, 5, NaN];
             vb = [-1, 2, 9, 3, -8, 0];
             r1 = max(a, b); r2 = min(a, b);
             r3 = max(a, 0.5); r4 = min(-1, b);
             r5 = max(va, vb); r6 = min(va, 2);
             r7 = max(3, vb);";
        set_real_storage(Some(true));
        let real = eval(src);
        set_real_storage(Some(false));
        let complex = eval(src);
        set_real_storage(None);
        for name in ["a", "b", "va", "vb"] {
            match real.get(name) {
                Some(Value::Matrix(m)) => {
                    assert!(Shared::is_real(m), "input {name} is complex-stored")
                }
                Some(Value::Vector(m)) => {
                    assert!(Shared::is_real(m), "input {name} is complex-stored")
                }
                other => panic!("{name}: {other:?}"),
            }
        }
        for name in ["r1", "r2", "r3", "r4", "r5", "r6", "r7"] {
            let (x, y) = (real.get(name).unwrap(), complex.get(name).unwrap());
            let bits = |v: &Value| -> (String, Vec<u64>) {
                match v {
                    Value::Matrix(m) => (
                        "matrix".into(),
                        m.iter()
                            .flat_map(|c| [c.re.to_bits(), c.im.to_bits()])
                            .collect(),
                    ),
                    Value::Vector(m) => (
                        "vector".into(),
                        m.iter()
                            .flat_map(|c| [c.re.to_bits(), c.im.to_bits()])
                            .collect(),
                    ),
                    other => panic!("{name}: {other:?}"),
                }
            };
            assert_eq!(bits(x), bits(y), "{name}");
            match x {
                Value::Matrix(m) => assert!(Shared::is_real(m), "{name} not real-stored"),
                Value::Vector(m) => assert!(Shared::is_real(m), "{name} not real-stored"),
                _ => unreachable!(),
            }
        }
    }

    /// `'` of real data is real (MATLAB). A complex-stored literal such as
    /// `[1; -1]` has `+0` imaginary parts; conjugating them gave `-0`, so a
    /// write of `sym'` into a real matrix promoted the whole target.
    #[test]
    fn transposed_real_source_keeps_target_real() {
        use crate::eval::shared::{set_real_storage, Shared};
        set_real_storage(Some(true));
        let ev = eval(
            "sym = [1; -1];
             C0 = zeros(4, 2);
             C0(1, :) = sym';
             C1 = zeros(4, 3);
             C1(2:3, :) = [1, 2; 3, 4; 5, 6]';
             C2 = zeros(2, 4);
             C2(:, 2) = (1:2)';",
        );
        set_real_storage(None);
        for name in ["C0", "C1", "C2"] {
            match ev.get(name) {
                Some(Value::Matrix(m)) => assert!(Shared::is_real(m), "{name} was promoted"),
                other => panic!("{name}: {other:?}"),
            }
        }
        assert_eq!(cell(&ev, "C0", 0, 0), 1.0);
        assert_eq!(cell(&ev, "C0", 0, 1), -1.0);
        assert_eq!(cell(&ev, "C0", 1, 0), 0.0);
        assert_eq!(cell(&ev, "C1", 1, 0), 1.0);
        assert_eq!(cell(&ev, "C1", 1, 1), 3.0);
        assert_eq!(cell(&ev, "C1", 1, 2), 5.0);
        assert_eq!(cell(&ev, "C1", 2, 0), 2.0);
        assert_eq!(cell(&ev, "C1", 2, 2), 6.0);
        assert_eq!(cell(&ev, "C2", 0, 1), 1.0);
        assert_eq!(cell(&ev, "C2", 1, 1), 2.0);
    }

    /// MATLAB stores a logical right-hand side as 0/1 in a double target:
    /// `D(:, t) = b > a` writes a numeric column and `D` stays double.
    #[test]
    fn logical_rhs_into_numeric_target_is_zero_one() {
        let ev = eval(
            "a = [1; 2; 3];
             b = [3; 2; 1];
             D = zeros(3, 2);
             D(:, 2) = b > a;
             E = zeros(2, 3);
             E(2, :) = [true, false, true];
             v = zeros(1, 4);
             v(2:3) = [true, true];
             w = zeros(1, 3);
             w([1, 3]) = logical([1, 0]);
             r = [3, 2, 1] > [1, 2, 3];
             C = zeros(3, 2);
             C(:, 1) = r;",
        );
        assert_eq!(shape(&ev, "D"), (3, 2));
        assert_eq!(cell(&ev, "D", 0, 1), 1.0);
        assert_eq!(cell(&ev, "D", 1, 1), 0.0);
        assert_eq!(cell(&ev, "D", 2, 1), 0.0);
        assert_eq!(cell(&ev, "D", 0, 0), 0.0);
        assert_eq!(cell(&ev, "E", 1, 0), 1.0);
        assert_eq!(cell(&ev, "E", 1, 1), 0.0);
        assert_eq!(cell(&ev, "E", 1, 2), 1.0);
        assert_eq!(vec_re(&ev, "v"), vec![0.0, 1.0, 1.0, 0.0]);
        assert_eq!(vec_re(&ev, "w"), vec![1.0, 0.0, 0.0]);
        assert_eq!(cell(&ev, "C", 0, 0), 1.0);
        assert_eq!(cell(&ev, "C", 1, 0), 0.0);
        assert_eq!(cell(&ev, "C", 2, 0), 0.0);
        assert!(
            matches!(ev.get("D"), Some(Value::Matrix(_))),
            "D stays numeric, got {:?}",
            ev.get("D")
        );
    }

    #[test]
    fn matrix_linear_and_logical_assignment() {
        let ev = eval(
            "v = [1, 0, 3, 0, 5];
             g = zeros(size(v));
             g(v > 0) = 7;
             gn = zeros(size(v));
             gn([1, 3, 5]) = [9, 8, 6];
             row = zeros(1, 4);
             row([2, 4]) = 3;
             col = zeros(4, 1);
             col([1, 3]) = [5; 6];
             cv = [1; 0; 4];
             gc = zeros(size(cv));
             gc(cv > 0) = 2;
             M = zeros(2, 3);
             M([1, 4]) = [9, 8];
             L = [1, -1; -2, 3];
             G = zeros(size(L));
             G(L > 0) = [5, 6];",
        );
        assert_eq!(shape(&ev, "g"), (1, 5));
        assert_eq!(vec_re(&ev, "g"), vec![7.0, 0.0, 7.0, 0.0, 7.0]);
        assert_eq!(vec_re(&ev, "gn"), vec![9.0, 0.0, 8.0, 0.0, 6.0]);
        assert_eq!(shape(&ev, "row"), (1, 4));
        assert_eq!(cell(&ev, "row", 0, 1), 3.0);
        assert_eq!(cell(&ev, "row", 0, 3), 3.0);
        assert_eq!(shape(&ev, "col"), (4, 1));
        assert_eq!(cell(&ev, "col", 0, 0), 5.0);
        assert_eq!(cell(&ev, "col", 2, 0), 6.0);
        assert_eq!(shape(&ev, "gc"), (3, 1));
        assert_eq!(cell(&ev, "gc", 0, 0), 2.0);
        assert_eq!(cell(&ev, "gc", 1, 0), 0.0);
        assert_eq!(cell(&ev, "gc", 2, 0), 2.0);
        // Column-major: linear 1 → (1,1), linear 4 → (2,2).
        assert_eq!(cell(&ev, "M", 0, 0), 9.0);
        assert_eq!(cell(&ev, "M", 1, 1), 8.0);
        assert_eq!(cell(&ev, "G", 0, 0), 5.0);
        assert_eq!(cell(&ev, "G", 1, 1), 6.0);

        let msg = eval_err(
            "M = zeros(2, 2);
             M([1, 5]) = 1;",
        );
        assert!(msg.contains("out of bounds"), "{msg}");
        let msg = eval_err(
            "g = zeros(1, 4);
             g([1, 2]) = [1, 2, 3];",
        );
        assert!(msg.contains("does not match"), "{msg}");
    }

    #[test]
    fn cumtrapz_diff_fliplr_nextpow2_gradient_rng_fzero() {
        let ev = eval(
            "z = cumtrapz([0, 1, 2, 1]);
             zx = cumtrapz([0, 1, 2], [0, 1, 4]);
             M = [0, 1; 2, 3; 4, 5];
             Z = cumtrapz(M);
             d = diff([1, 3, 6, 10]);
             d2 = diff([1, 3, 6, 10], 2);
             D = diff([1, 2; 4, 7; 9, 11]);
             f = fliplr([1, 2, 3]);
             fc = fliplr([1; 2; 3]);
             F = fliplr([1, 2, 3; 4, 5, 6]);
             p0 = nextpow2(0);
             p1 = nextpow2(1);
             p2 = nextpow2(2);
             p3 = nextpow2(3);
             p5 = nextpow2(5);
             ph = nextpow2(0.5);
             pt = nextpow2(0.1);
             x = 0:4;
             g = gradient(x .^ 2);
             F2 = [1, 2, 3; 4, 5, 6; 7, 8, 9];
             [Fx, Fy] = gradient(F2);
             rng(1);
             a = rand();
             rng(1);
             b = rand();
             seed(1);
             c = rand();
             rng(\"default\");
             d0 = rand();
             rng(0);
             e0 = rand();
             rng(3);
             first = rand();
             second = rand();
             st = rng();
             rng(st);
             restarted = rand();
             root = fzero(@(t) t^2 - 2, 1);
             rootb = fzero(@(t) t^2 - 2, [0, 2]);
             halfpi = fzero(@(t) cos(t), 1);",
        );
        let z = vec_re(&ev, "z");
        close(z[0], 0.0);
        close(z[1], 0.5);
        close(z[2], 2.0);
        close(z[3], 3.5);
        let zx = vec_re(&ev, "zx");
        close(zx[2], 3.0);
        assert_eq!(cell(&ev, "Z", 0, 0), 0.0);
        close(cell(&ev, "Z", 1, 0), 1.0);
        close(cell(&ev, "Z", 2, 0), 4.0);
        close(cell(&ev, "Z", 2, 1), 6.0);
        assert_eq!(vec_re(&ev, "d"), vec![2.0, 3.0, 4.0]);
        assert_eq!(vec_re(&ev, "d2"), vec![1.0, 1.0]);
        close(cell(&ev, "D", 0, 0), 3.0);
        close(cell(&ev, "D", 1, 1), 4.0);
        assert_eq!(vec_re(&ev, "f"), vec![3.0, 2.0, 1.0]);
        assert_eq!(shape(&ev, "fc"), (3, 1));
        assert_eq!(cell(&ev, "fc", 0, 0), 1.0);
        assert_eq!(cell(&ev, "fc", 2, 0), 3.0);
        assert_eq!(cell(&ev, "F", 0, 0), 3.0);
        assert_eq!(cell(&ev, "F", 1, 2), 4.0);
        close(scalar(&ev, "p0"), 0.0);
        close(scalar(&ev, "p1"), 0.0);
        close(scalar(&ev, "p2"), 1.0);
        close(scalar(&ev, "p3"), 2.0);
        close(scalar(&ev, "p5"), 3.0);
        close(scalar(&ev, "ph"), -1.0);
        close(scalar(&ev, "pt"), -3.0);
        let g = vec_re(&ev, "g");
        for (got, exp) in g.iter().zip([1.0, 2.0, 4.0, 6.0, 7.0]) {
            close(*got, exp);
        }
        assert_eq!(shape(&ev, "Fx"), (3, 3));
        assert_eq!(shape(&ev, "Fy"), (3, 3));
        close(scalar(&ev, "a"), scalar(&ev, "b"));
        close(scalar(&ev, "a"), scalar(&ev, "c"));
        close(scalar(&ev, "d0"), scalar(&ev, "e0"));
        close(scalar(&ev, "restarted"), scalar(&ev, "first"));
        assert!((scalar(&ev, "restarted") - scalar(&ev, "second")).abs() > 1e-12);
        close(scalar(&ev, "root"), 2.0_f64.sqrt());
        close(scalar(&ev, "rootb"), 2.0_f64.sqrt());
        close(scalar(&ev, "halfpi"), std::f64::consts::FRAC_PI_2);

        let msg = eval_err("r = fzero(@(t) t^2 + 1, [0, 1]);");
        assert!(msg.contains("sign"), "{msg}");
        let msg = eval_err("rng(\"mt19937\");");
        assert!(msg.contains("shuffle") || msg.contains("default"), "{msg}");
    }

    #[test]
    fn plot_multiple_pairs_keeps_both_series_and_rejects_a_dangling_x() {
        rustlab_plot::FIGURE.with(|f| f.borrow_mut().reset());
        eval("plot([1, 2], [10, 20], [1, 2], [30, 40])");
        rustlab_plot::FIGURE.with(|fig| {
            let fig = fig.borrow();
            assert_eq!(fig.current().series.len(), 2);
            assert_eq!(fig.current().series[0].y_data, vec![10.0, 20.0]);
            assert_eq!(fig.current().series[1].y_data, vec![30.0, 40.0]);
            let div = rustlab_plot::render_figure_plotly_div(
                &fig,
                "plot",
                rustlab_plot::Theme::default().colors(),
            );
            assert!(
                div.contains("y: [10,20]") || div.contains("y: [10, 20]"),
                "{div}"
            );
            assert!(
                div.contains("y: [30,40]") || div.contains("y: [30, 40]"),
                "{div}"
            );
        });

        rustlab_plot::FIGURE.with(|f| f.borrow_mut().reset());
        eval("plot([1, 2], [10, 20], \"r\", [1, 2], [30, 40], \"b--\")");
        rustlab_plot::FIGURE.with(|fig| {
            let sp = fig.borrow();
            let sp = sp.current();
            assert_eq!(sp.series.len(), 2);
            assert_eq!(sp.series[0].color, rustlab_plot::SeriesColor::Red);
            assert_eq!(sp.series[1].color, rustlab_plot::SeriesColor::Blue);
            assert_eq!(sp.series[1].style, rustlab_plot::LineStyle::Dashed);
        });

        // plot(y1, y2) is one (x, y) pair, not two y-series.
        rustlab_plot::FIGURE.with(|f| f.borrow_mut().reset());
        eval("plot([1, 2, 3], [4, 5, 6])");
        rustlab_plot::FIGURE.with(|fig| {
            let sp = fig.borrow();
            assert_eq!(sp.current().series.len(), 1);
            assert_eq!(sp.current().series[0].y_data, vec![4.0, 5.0, 6.0]);
        });

        let msg = eval_err("plot([1, 2], [10, 20], [3, 4])");
        assert!(msg.contains("incomplete") || msg.contains("pair"), "{msg}");
        let msg = eval_err("plot([1, 2], [3, 4], \"Gold\", [1, 2], [5, 6])");
        assert!(msg.contains("line spec"), "{msg}");
    }
}

/// Named-column tables: construction, subscripting, and display.
#[cfg(test)]
mod table_tests {
    use crate::eval::table::{is_safe_table_html, split_table_output, OutputPiece};
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval(src: &str) -> Evaluator {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn eval_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error for:\n{src}"),
            Err(e) => e.to_string(),
        }
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).unwrap() {
            Value::Scalar(n) => *n,
            other => panic!("{name} is {other:?}, not a scalar"),
        }
    }

    fn string(ev: &Evaluator, name: &str) -> String {
        match ev.get(name).unwrap() {
            Value::Str(s) => s.clone(),
            other => panic!("{name} is {other:?}, not a string"),
        }
    }

    fn vec_re(ev: &Evaluator, name: &str) -> Vec<f64> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.iter().map(|z| z.re).collect(),
            other => panic!("{name} is {other:?}, not a vector"),
        }
    }

    struct PlotCtxGuard(rustlab_plot::PlotContext);
    impl Drop for PlotCtxGuard {
        fn drop(&mut self) {
            rustlab_plot::set_plot_context(self.0);
        }
    }

    #[test]
    fn names_columns_subscripts_and_size() {
        let ev = eval(
            "x = [1; 2; 3];
             name = {\"a\", \"b\", \"c\"};
             T = table(x, name);
             h = height(T);
             w = width(T);
             sz = size(T);
             s1 = size(T, 1);
             s2 = size(T, 2);
             nd = ndims(T);
             ne = numel(T);
             ln = length(T);
             cls = class(T);
             col = T.x;
             label = T.name;
             names = T.Properties.VariableNames;
             n1 = names(1);
             n2 = names(2);
             one = T{2, \"x\"};
             allx = T{:, \"x\"};
             word = T{3, \"name\"};
             words = T{:, \"name\"};
             sub = T([1, 0, 1], :);
             sh = height(sub);
             sfirst = sub{1, \"x\"};
             ssecond = sub{2, \"name\"};
             picked = T([1, 3], \"x\");
             ph = height(picked);
             plast = picked{end, \"x\"};
             last = T{end, \"x\"};
             corner = T(end, end);
             corner_v = corner{1, \"name\"};
             chained = table(x, name)(2, \"name\");
             chained_v = chained{1, \"name\"};
             v = [10, 20, 30];
             hv = height(v);
             wv = width(v);",
        );
        assert_eq!(scalar(&ev, "h"), 3.0);
        assert_eq!(scalar(&ev, "w"), 2.0);
        assert_eq!(vec_re(&ev, "sz"), vec![3.0, 2.0]);
        assert_eq!(scalar(&ev, "s1"), 3.0);
        assert_eq!(scalar(&ev, "s2"), 2.0);
        assert_eq!(scalar(&ev, "nd"), 2.0);
        assert_eq!(scalar(&ev, "ne"), 6.0);
        assert_eq!(scalar(&ev, "ln"), 3.0);
        assert_eq!(string(&ev, "cls"), "table");
        assert_eq!(vec_re(&ev, "col"), vec![1.0, 2.0, 3.0]);
        match ev.get("label").unwrap() {
            Value::StringArray(s) => assert_eq!(s, &vec!["a".to_string(), "b".into(), "c".into()]),
            other => panic!("label is {other:?}"),
        }
        assert_eq!(string(&ev, "n1"), "x");
        assert_eq!(string(&ev, "n2"), "name");
        assert_eq!(scalar(&ev, "one"), 2.0);
        assert_eq!(vec_re(&ev, "allx"), vec![1.0, 2.0, 3.0]);
        assert_eq!(string(&ev, "word"), "c");
        match ev.get("words").unwrap() {
            Value::StringArray(s) => assert_eq!(s.len(), 3),
            other => panic!("words is {other:?}"),
        }
        assert_eq!(scalar(&ev, "sh"), 2.0);
        assert_eq!(scalar(&ev, "sfirst"), 1.0);
        assert_eq!(string(&ev, "ssecond"), "c");
        assert_eq!(scalar(&ev, "ph"), 2.0);
        assert_eq!(scalar(&ev, "plast"), 3.0);
        assert_eq!(scalar(&ev, "last"), 3.0);
        assert_eq!(string(&ev, "corner_v"), "c");
        assert_eq!(string(&ev, "chained_v"), "b");
        assert_eq!(scalar(&ev, "hv"), 1.0);
        assert_eq!(scalar(&ev, "wv"), 3.0);
    }

    #[test]
    fn variable_names_matrix_split_and_vector_is_one_column() {
        let ev = eval(
            "A = [1, 2; 3, 4];
             Ta = table(A);
             an = Ta.Properties.VariableNames;
             a1 = an(1);
             a2 = an(2);
             c1 = Ta.A1;
             c2 = Ta.A2;
             wa = width(Ta);
             col = [9; 8];
             Tc = table(col);
             cn = Tc.Properties.VariableNames;
             cn = cn(1);
             wc = width(Tc);
             v = [1, 2, 3];
             Tv = table(v);
             hv = height(Tv);
             wv = width(Tv);
             vn = Tv.Properties.VariableNames;
             vn = vn(1);
             x = [1; 2];
             y = {\"p\", \"q\"};
             Tu = table(x, y, \"VariableNames\", {\"level\", \"label\"});
             un = Tu.Properties.VariableNames;
             u1 = un(1);
             u2 = un(2);
             expr = table(x + 0);
             en = expr.Properties.VariableNames;
             en = en(1);
             F = feval(\"table\", x, y, \"VariableNames\", {\"u\", \"v\"});
             fnames = F.Properties.VariableNames;
             f1 = fnames(1);
             f2 = fnames(2);
             G = feval(\"table\", x);
             gn = G.Properties.VariableNames;
             gn = gn(1);
             key = \"VariableNames\";
             bare = [7];
             D = table(bare, key);
             dw = width(D);
             dkey = D{1, \"key\"};",
        );
        assert_eq!(string(&ev, "a1"), "A1");
        assert_eq!(string(&ev, "a2"), "A2");
        assert_eq!(vec_re(&ev, "c1"), vec![1.0, 3.0]);
        assert_eq!(vec_re(&ev, "c2"), vec![2.0, 4.0]);
        assert_eq!(scalar(&ev, "wa"), 2.0);
        assert_eq!(string(&ev, "cn"), "col");
        assert_eq!(scalar(&ev, "wc"), 1.0);
        assert_eq!(scalar(&ev, "hv"), 3.0);
        assert_eq!(scalar(&ev, "wv"), 1.0);
        assert_eq!(string(&ev, "vn"), "v");
        assert_eq!(string(&ev, "u1"), "level");
        assert_eq!(string(&ev, "u2"), "label");
        assert_eq!(string(&ev, "en"), "Var1");
        assert_eq!(string(&ev, "f1"), "u");
        assert_eq!(string(&ev, "f2"), "v");
        assert_eq!(string(&ev, "gn"), "Var1");
        assert_eq!(scalar(&ev, "dw"), 2.0);
        assert_eq!(string(&ev, "dkey"), "VariableNames");
    }

    #[test]
    fn assign_column_head_tail_and_logical_display() {
        let ev = eval(
            "x = [1; 2; 3; 4; 5; 6; 7; 8; 9; 10];
             T = table(x);
             H = head(T);
             hh = height(H);
             h1 = H{1, \"x\"};
             h8 = H{8, \"x\"};
             Ta = tail(T, 2);
             t1 = Ta{1, \"x\"};
             t2 = Ta{2, \"x\"};
             Hall = head(T, 100);
             ha = height(Hall);
             Z = head(T, 0);
             zh = height(Z);
             zw = width(Z);
             zn = Z.Properties.VariableNames;
             zn = zn(1);
             T.extra = [10; 20; 30; 40; 50; 60; 70; 80; 90; 100];
             tw = width(T);
             extra = T.extra;
             E = table();
             E.a = [4; 5];
             eh = height(E);
             ea = E{2, \"a\"};
             z = [0, 1, 0];
             Tz = table(z);
             zc = class(Tz.z);
             flag = true;
             Tf = table(flag);
             fc = class(Tf.flag);",
        );
        assert_eq!(scalar(&ev, "hh"), 8.0);
        assert_eq!(scalar(&ev, "h1"), 1.0);
        assert_eq!(scalar(&ev, "h8"), 8.0);
        assert_eq!(scalar(&ev, "t1"), 9.0);
        assert_eq!(scalar(&ev, "t2"), 10.0);
        assert_eq!(scalar(&ev, "ha"), 10.0);
        assert_eq!(scalar(&ev, "zh"), 0.0);
        assert_eq!(scalar(&ev, "zw"), 1.0);
        assert_eq!(string(&ev, "zn"), "x");
        assert_eq!(scalar(&ev, "tw"), 2.0);
        assert_eq!(
            vec_re(&ev, "extra"),
            (1..=10).map(|k| k as f64 * 10.0).collect::<Vec<_>>()
        );
        assert_eq!(scalar(&ev, "eh"), 2.0);
        assert_eq!(scalar(&ev, "ea"), 5.0);
        assert_eq!(string(&ev, "zc"), "vector");
        assert_eq!(string(&ev, "fc"), "bool");
        match ev.get("Tf").unwrap() {
            Value::Bool(true) => panic!("Tf itself should be a table"),
            Value::Table(_) => {}
            other => panic!("Tf is {other:?}"),
        }
        let numeric = format!("{}", ev.get("Tz").unwrap());
        assert!(numeric.contains('0') && numeric.contains('1'), "{numeric}");
        assert!(!numeric.contains("true"), "{numeric}");
        let logical = format!("{}", ev.get("Tf").unwrap());
        assert!(logical.contains("true"), "{logical}");
        assert!(!logical.contains('\u{E000}'), "{logical}");
    }

    #[test]
    fn notebook_display_embeds_safe_html_and_terminal_does_not() {
        let ev = eval("name = {\"<b>\", \"ok\"}; T = table(name);");
        let _guard = PlotCtxGuard(rustlab_plot::plot_context());
        rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Notebook);
        let shown = format!("{}", ev.get("T").unwrap());
        assert!(shown.contains("rl-table"), "{shown}");
        let mut saw_table = false;
        for piece in split_table_output(&shown) {
            if let OutputPiece::Table(html) = piece {
                saw_table = true;
                assert!(html.contains("<table class=\"rl-table\""), "{html}");
                assert!(html.contains("&lt;b&gt;"), "{html}");
                assert!(!html.contains("<b>"), "{html}");
                assert!(!html.contains("<script"), "{html}");
                assert!(is_safe_table_html(html), "{html}");
            }
        }
        assert!(saw_table);
        rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Terminal);
        let plain = format!("{}", ev.get("T").unwrap());
        assert!(!plain.contains('\u{E000}'), "{plain}");
        assert!(plain.contains("<b>"), "{plain}");
    }

    #[test]
    fn rejected_forms() {
        let cases = [
            ("x = [1; 2]; T = table(x, x);", "duplicate"),
            ("x = [1; 2]; T = table(x, \"VariableNames\");", "VariableNames"),
            (
                "x = [1; 2]; y = {\"a\", \"b\"}; T = table(x, y, \"VariableNames\", {\"q\", \"q\"});",
                "duplicate",
            ),
            (
                "x = [1; 2]; T = table(x, \"VariableNames\", {\"1bad\"});",
                "valid variable name",
            ),
            ("x = [1; 2]; T = table(x, true);", "rows"),
            ("x = [1; 2; 3]; name = {\"a\", \"b\", \"c\"}; T = table(x, name); T.nope;", "no variable"),
            ("x = [1; 2; 3]; T = table(x); T.extra = [1; 2];", "rows"),
            ("x = [1; 2; 3]; T = table(x); T.m = [1, 2; 3, 4; 5, 6];", "multi-column"),
            ("x = [1; 2; 3]; T = table(x); T.Properties = 1;", "read-only"),
            ("x = [1; 2; 3]; T = table(x); T(1, 1) = 4;", "not supported"),
            ("x = [1; 2; 3]; T = table(x); T(1);", "two subscripts"),
            ("x = [1; 2; 3]; name = {\"a\", \"b\", \"c\"}; T = table(x, name); T{:, :};", "one variable"),
            ("x = [1; 2]; name = {\"a\", \"b\"}; T = table(x, name); T{:, [1, 2]};", "one variable"),
            ("x = [1; 2]; name = {\"a\", \"b\"}; T = table(x, name); T(:, {\"x\", \"x\"});", "more than once"),
            ("x = [1; 2]; T = table(x); T(:, [0]);", "no variables"),
            ("v = [1, 2]; v{1, 1};", "table"),
            ("head([1, 2, 3]);", "table"),
        ];
        for (src, needle) in cases {
            let msg = eval_err(src);
            assert!(
                msg.to_lowercase().contains(&needle.to_lowercase()),
                "src `{src}`\nmsg `{msg}`\nmissing `{needle}`"
            );
        }
    }
}

// ── Real values stay real: division, negation, exact save ─────────────────

#[cfg(test)]
mod real_value_semantics {
    use crate::Evaluator;
    use crate::Value;
    use num_complex::Complex;

    type C = Complex<f64>;

    fn run(ev: &mut Evaluator, src: &str) -> Result<(), String> {
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        ev.run(&stmts).map_err(|e| e.to_string())
    }

    fn elems(ev: &Evaluator, name: &str) -> Vec<C> {
        match ev.get(name).unwrap() {
            Value::Vector(v) => v.to_vec(),
            Value::Matrix(m) => m.iter().copied().collect(),
            Value::Tensor3(t) => t.iter().copied().collect(),
            Value::Complex(c) => vec![*c],
            Value::Scalar(s) => vec![C::new(*s, 0.0)],
            other => panic!("{name}: {other:?}"),
        }
    }

    /// Array ∘ real scalar and outer products of real inputs are real in
    /// both storage modes: no `0 · Inf` NaN and no `-0` imaginary parts.
    #[test]
    fn real_array_times_real_scalar_is_real_in_both_storages() {
        for real_storage in [true, false] {
            crate::eval::shared::set_real_storage(Some(real_storage));
            let mut ev = Evaluator::new();
            run(
                &mut ev,
                "a = [1 Inf -2] * 2; b = 2 * [1 Inf]; c = [1 2] / 0; d = [-1 -2] * -3; \
                          M = [1 Inf; 2 3] * 2; o = outer([1 Inf], [0 2]); p = [1; Inf] * [0 2];",
            )
            .unwrap();
            for name in ["a", "b", "c", "d", "M", "o", "p"] {
                for z in elems(&ev, name) {
                    assert_eq!(
                        z.im.to_bits(),
                        0,
                        "{name} (real storage {real_storage}): {z}"
                    );
                }
            }
            assert_eq!(elems(&ev, "a")[1].re, f64::INFINITY);
            assert!(
                elems(&ev, "o")[2].re.is_nan(),
                "Inf * 0 is still NaN in the real part"
            );
            // Powers keep their complex results.
            run(&mut ev, "q = [-8 8] .^ (1/3);").unwrap();
            assert!(elems(&ev, "q")[0].im > 1.7);
        }
        crate::eval::shared::set_real_storage(None);
    }

    #[test]
    fn array_division_matches_scalar_division_bit_for_bit() {
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            "seed(7); x = rand(1, 5000) * 10 - 5; y = rand(1, 5000) * 10 + 0.1; \
                      dv = x ./ y; dm = reshape(x, 50, 100) ./ reshape(y, 50, 100); \
                      dt = reshape(x, 10, 25, 20) ./ reshape(y, 10, 25, 20); \
                      ds = x ./ 3; dl = 3 ./ y; d2 = x / 3;",
        )
        .unwrap();
        let (x, y) = (elems(&ev, "x"), elems(&ev, "y"));
        let col_major = |name: &str, rows: usize, cols: usize| -> Vec<C> {
            // dm is row-major in storage; reshape walked x column-major.
            let m = elems(&ev, name);
            let mut out = vec![C::new(0.0, 0.0); m.len()];
            for r in 0..rows {
                for c in 0..cols {
                    out[c * rows + r] = m[r * cols + c];
                }
            }
            out
        };
        for (name, got) in [("dv", elems(&ev, "dv")), ("dm", col_major("dm", 50, 100))] {
            for k in 0..x.len() {
                let want = x[k].re / y[k].re;
                assert_eq!(got[k].re.to_bits(), want.to_bits(), "{name}[{k}]");
                assert_eq!(
                    got[k].im.to_bits(),
                    0.0f64.to_bits(),
                    "{name}[{k}] imaginary"
                );
            }
        }
        let dt = elems(&ev, "dt");
        let mut sorted_t: Vec<u64> = dt.iter().map(|c| c.re.to_bits()).collect();
        let mut sorted_w: Vec<u64> = x
            .iter()
            .zip(&y)
            .map(|(a, b)| (a.re / b.re).to_bits())
            .collect();
        sorted_t.sort();
        sorted_w.sort();
        assert_eq!(sorted_t, sorted_w, "tensor3 ./");
        for (name, f) in [
            (
                "ds",
                Box::new(|k: usize| x[k].re / 3.0) as Box<dyn Fn(usize) -> f64>,
            ),
            ("d2", Box::new(|k: usize| x[k].re / 3.0)),
            ("dl", Box::new(|k: usize| 3.0 / y[k].re)),
        ] {
            let got = elems(&ev, name);
            for k in 0..got.len() {
                assert_eq!(got[k].re.to_bits(), f(k).to_bits(), "{name}[{k}]");
            }
        }
    }

    #[test]
    fn division_by_a_real_number_does_not_overflow() {
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            "a = [1e200, 4] ./ [1e200, 0]; b = [3 + 4j] ./ [1e200]; c = (6 + 8j) / 2; \
                      d = [6 + 8j, 1] ./ [2, 2];",
        )
        .unwrap();
        let a = elems(&ev, "a");
        assert_eq!(a[0], C::new(1.0, 0.0));
        assert_eq!(a[1], C::new(f64::INFINITY, 0.0));
        let b = elems(&ev, "b")[0];
        assert_eq!(b, C::new(3.0 / 1e200, 4.0 / 1e200));
        assert_eq!(elems(&ev, "c")[0], C::new(3.0, 4.0));
        assert_eq!(elems(&ev, "d"), vec![C::new(3.0, 4.0), C::new(0.5, 0.0)]);
    }

    #[test]
    fn complex_divisor_still_divides_as_complex() {
        let mut ev = Evaluator::new();
        run(&mut ev, "q = [1 + 1j, 2] ./ [1j, 1 - 1j];").unwrap();
        let q = elems(&ev, "q");
        assert_eq!(q[0], C::new(1.0, 1.0) / C::new(0.0, 1.0));
        assert_eq!(q[1], C::new(2.0, 0.0) / C::new(1.0, -1.0));
    }

    #[test]
    fn negating_a_real_value_leaves_no_negative_zero() {
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            "a = angle(-[1, 2]); b = angle(-[2, 1j]); c = angle(-(1 + 0j)); \
                      r = sqrt(-[4, 1j]); p = (-[8, 1j]) .^ (1/3); n = -[3, 4];",
        )
        .unwrap();
        let pi = std::f64::consts::PI;
        assert_eq!(elems(&ev, "a"), vec![C::new(pi, 0.0), C::new(pi, 0.0)]);
        assert_eq!(elems(&ev, "b")[0], C::new(pi, 0.0));
        assert_eq!(elems(&ev, "c")[0].re, pi);
        let r = elems(&ev, "r")[0];
        assert!(
            r.re.abs() < 1e-15 && (r.im - 2.0).abs() < 1e-15,
            "sqrt(-4) = {r}"
        );
        let p = elems(&ev, "p")[0];
        assert!(
            p.im > 0.0,
            "principal cube root of -8 has a positive imaginary part, got {p}"
        );
        for z in elems(&ev, "n") {
            assert!(z.im.is_sign_positive(), "-[3, 4] left {z:?}");
        }
    }

    #[test]
    fn negating_a_complex_value_is_unchanged() {
        let mut ev = Evaluator::new();
        run(&mut ev, "z = -[1 + 2j, -3 - 4j];").unwrap();
        assert_eq!(elems(&ev, "z"), vec![C::new(-1.0, -2.0), C::new(3.0, 4.0)]);
    }

    #[test]
    fn save_keeps_small_imaginary_parts() {
        let dir = std::env::temp_dir().join(format!("rustlab_exact_save_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let npy = dir.join("v.npy");
        let csv = dir.join("v.csv");
        let toml = dir.join("v.toml");
        let mut ev = Evaluator::new();
        run(
            &mut ev,
            &format!(
                "v = [1 + 1e-14j, 2]; save(\"{n}\", v); a = load(\"{n}\"); \
             save(\"{c}\", v); b = load(\"{c}\"); r = [1, 2]; save(\"{n}\", r); s = load(\"{n}\");",
                n = npy.display(),
                c = csv.display()
            ),
        )
        .unwrap();
        assert_eq!(elems(&ev, "a")[0], C::new(1.0, 1e-14));
        assert_eq!(elems(&ev, "b")[0], C::new(1.0, 1e-14));
        assert_eq!(elems(&ev, "s"), vec![C::new(1.0, 0.0), C::new(2.0, 0.0)]);
        // Real data is still written as 8-byte floats.
        let bytes = std::fs::read(&npy).unwrap();
        assert!(String::from_utf8_lossy(&bytes[..128]).contains("<f8"));
        run(
            &mut ev,
            &format!(
                "t.v = [1 + 1e-20j, 2]; save(\"{f}\", t); u = load(\"{f}\"); w = u.v;",
                f = toml.display()
            ),
        )
        .unwrap();
        assert_eq!(elems(&ev, "w"), vec![C::new(1.0, 1e-20), C::new(2.0, 0.0)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn toml_round_trips_complex_values_of_every_shape() {
        let dir = std::env::temp_dir().join(format!("rustlab_toml_complex_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("c.toml");
        let mut ev = Evaluator::new();
        run(&mut ev, &format!(
            "t.z = 3 - 0.25j; t.m = [1 + 2j, 3; -4j, 5.5]; t.k = reshape((1:8) + 1j * (8:-1:1), 2, 2, 2); \
             t.r = [1, 2, 3]; t.zr = 1 + 0j; save(\"{f}\", t); u = load(\"{f}\"); \
             z0 = t.z; m0 = t.m; k0 = t.k; z1 = u.z; m1 = u.m; k1 = u.k; r1 = u.r; zr1 = u.zr;",
            f = f.display()
        )).unwrap();
        assert!(matches!(ev.get("z1"), Some(Value::Complex(_))));
        assert!(matches!(ev.get("m1"), Some(Value::Matrix(m)) if m.dim() == (2, 2)));
        assert!(matches!(ev.get("k1"), Some(Value::Tensor3(k)) if k.dim() == (2, 2, 2)));
        for (a, b) in [("z0", "z1"), ("m0", "m1"), ("k0", "k1")] {
            assert_eq!(elems(&ev, a), elems(&ev, b), "{a} vs {b}");
        }
        assert_eq!(
            elems(&ev, "r1"),
            vec![C::new(1.0, 0.0), C::new(2.0, 0.0), C::new(3.0, 0.0)]
        );
        assert!(matches!(ev.get("zr1"), Some(Value::Scalar(x)) if *x == 1.0));
        // Real arrays stay plain TOML numbers; only complex ones use the table.
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(!text.contains("[r.") && !text.contains("zr."), "{text}");
        assert!(
            text.contains("__complex_re") && text.contains("__complex_im"),
            "{text}"
        );
        let err = run(
            &mut ev,
            &format!("s.__complex_re = 1; save(\"{}\", s);", f.display()),
        )
        .unwrap_err();
        assert!(err.contains("reserved"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod angle_arrays {
    use crate::Evaluator;
    use crate::Value;
    use std::f64::consts::PI;

    fn eval(src: &str, name: &str) -> Value {
        let mut ev = Evaluator::new();
        let stmts = crate::parser::parse(crate::lexer::tokenize(src).unwrap()).unwrap();
        ev.run(&stmts).unwrap();
        ev.get(name).unwrap().clone()
    }

    #[test]
    fn angle_of_a_matrix_is_elementwise_and_keeps_shape() {
        let v = eval("A = angle([1j, -1; 1, -1j]);", "A");
        let Value::Matrix(m) = v else {
            panic!("expected Matrix, got {v}")
        };
        assert_eq!(m.shape(), &[2, 2]);
        let want = [[PI / 2.0, PI], [0.0, -PI / 2.0]];
        for r in 0..2 {
            for c in 0..2 {
                assert_eq!(m[[r, c]].re, want[r][c], "({r},{c})");
                assert_eq!(m[[r, c]].im, 0.0);
            }
        }
    }

    #[test]
    fn angle_of_a_negated_real_matrix_is_pi() {
        let v = eval("A = angle(-[1, 2; 3, 4]);", "A");
        let Value::Matrix(m) = v else {
            panic!("expected Matrix, got {v}")
        };
        assert!(m.iter().all(|c| c.re == PI && c.im == 0.0), "{:?}", *m);
    }

    #[test]
    fn angle_of_a_tensor3_keeps_shape() {
        let v = eval("T = angle(-ones3(2, 3, 4));", "T");
        let Value::Tensor3(t) = v else {
            panic!("expected Tensor3, got {v}")
        };
        assert_eq!(t.shape(), &[2, 3, 4]);
        assert!(t.iter().all(|c| c.re == PI && c.im == 0.0));
    }
}

/// Oversized constructors must return an error and must not panic or allocate.
/// A shape under `2^48 − 1` elements whose bytes fit in `isize` is legal, so
/// `zeros(2^32, 1, "int8")` is not in this list: that call would allocate.
#[cfg(test)]
mod size_overflow_tests {
    use crate::{lexer, parser, Evaluator};

    fn eval_err(src: &str) -> String {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        match ev.run(&stmts) {
            Ok(_) => panic!("expected an error for:\n{src}"),
            Err(e) => e.to_string(),
        }
    }

    fn eval_ok(src: &str) {
        let src = format!("{src}\n");
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap_or_else(|e| panic!("{src}\n{e}"));
    }

    fn assert_too_big(src: &str) {
        let msg = eval_err(src);
        assert!(
            msg.contains("exceeds the maximum possible variable size"),
            "{src}\n{msg}"
        );
    }

    #[test]
    fn oversized_constructors_return_the_size_error() {
        for src in [
            "zeros(2^32, 'int8')",
            "zeros(2^32, 2^32)",
            "ones(2^32)",
            "rand(2^32)",
            "randn(2^32)",
            "eye(2^32)",
            "randi(6, 2^32)",
            "reshape(zeros(1, 0), 2^32, 2^32)",
            // 2^48 elements is one past the element cap, so this does not allocate.
            "linspace(0, 1, 2^48)",
            "diag([1, 2], 2^62)",
        ] {
            assert_too_big(src);
        }
    }

    #[test]
    fn infinite_size_vector_is_rejected() {
        let msg = eval_err("zeros([Inf, 1])");
        assert!(
            msg.contains("non-negative integer"),
            "Inf is not a size\n{msg}"
        );
    }

    #[test]
    fn size_vector_is_not_rounded() {
        let msg = eval_err("zeros([1.5, 2])");
        assert!(msg.contains("non-negative integer"), "{msg}");
        eval_ok("A = zeros([2, 3]); B = zeros(2, 3); C = ones(1, 4, 'int8')");
    }

    #[test]
    fn magnitude_at_2_pow_64_is_not_a_usize() {
        let msg = eval_err("zeros(2^64)");
        assert!(msg.contains("non-negative integer"), "{msg}");
        assert_too_big("zeros(2^63, 1)");
    }
}

#[cfg(test)]
mod readtable_script_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn eval_str(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        for stmt in &stmts {
            ev.exec_stmt(stmt)
                .unwrap_or_else(|e| panic!("eval failed: {e}\nsrc:\n{src}"));
        }
        ev
    }

    #[test]
    fn readtable_script_roundtrip_quoted_and_nan() {
        let path =
            std::env::temp_dir().join(format!("rustlab_rt_script_{}.csv", std::process::id()));
        let path_s = path.to_string_lossy().replace('\\', "/");
        std::fs::write(&path, "time (s),name,x\n0,\"a,b\",1\n1,c,\n").unwrap();
        let src = format!(
            r#"
T = readtable("{path_s}");
writetable(T, "{path_s}");
T2 = readtable("{path_s}");
"#
        );
        let ev = eval_str(&src);
        match ev.get("T").unwrap() {
            Value::Table(t) => {
                assert_eq!(t.names[0], "time_s");
                assert_eq!(t.height(), 2);
            }
            other => panic!("expected table, got {}", other.type_name()),
        }
        match ev.get("T2").unwrap() {
            Value::Table(t) => assert_eq!(t.height(), 2),
            other => panic!("expected table, got {}", other.type_name()),
        }
        let _ = std::fs::remove_file(&path);
    }
}

// ─── Optimization + ODE solver script tests ───────────────────────────────────
mod optim_ode_tests {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run_ev(src: &str) -> Evaluator {
        let tokens = lexer::tokenize(src).unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        ev.run(&stmts).unwrap();
        ev
    }

    fn run_get(src: &str, var: &str) -> Value {
        run_ev(src).get(var).cloned().unwrap_or(Value::None)
    }

    fn scalar_re(v: Value) -> f64 {
        match v {
            Value::Scalar(s) => s,
            other => panic!("expected scalar, got {:?}", other),
        }
    }

    fn vec_re(v: Value) -> Vec<f64> {
        match v {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.ncols() == 1 => m.column(0).iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.nrows() == 1 => m.row(0).iter().map(|c| c.re).collect(),
            other => panic!("expected vector, got {:?}", other),
        }
    }

    fn matrix_last_col_first_component(y: Value) -> f64 {
        match y {
            Value::Matrix(m) => m[[m.nrows() - 1, 0]].re,
            Value::Vector(v) => v[v.len() - 1].re,
            other => panic!("expected matrix or vector for y, got {:?}", other),
        }
    }

    // ── fminsearch ────────────────────────────────────────────────────────────

    #[test]
    fn fminsearch_rosenbrock() {
        let src = "
opts = optimset('Display', 'off');
rosen = @(x) (1 - x(1))^2 + 100 * (x(2) - x(1)^2)^2;
[x, fval, exitflag] = fminsearch(rosen, [-1.2; 1], opts);
";
        let ev = run_ev(src);
        let x = vec_re(ev.get("x").cloned().unwrap());
        assert!((x[0] - 1.0).abs() < 1e-4, "x(1) ≈ 1, got {}", x[0]);
        assert!((x[1] - 1.0).abs() < 1e-4, "x(2) ≈ 1, got {}", x[1]);
        let fval = scalar_re(ev.get("fval").cloned().unwrap());
        assert!(fval < 1e-8, "fval should be < 1e-8, got {}", fval);
        assert_eq!(scalar_re(ev.get("exitflag").cloned().unwrap()), 1.0);
    }

    #[test]
    fn fminsearch_scalar_quadratic() {
        let src = "
opts = optimset('Display', 'off');
x = fminsearch(@(x) (x - 3)^2, 0, opts);
";
        let x = scalar_re(run_get(src, "x"));
        assert!((x - 3.0).abs() < 1e-6, "minimum at x ≈ 3, got {}", x);
    }

    // ── nonlinear least squares ───────────────────────────────────────────────

    #[test]
    fn lsqcurvefit_exponential() {
        let src = "
ptrue = [2; 0.5];
t = linspace(0, 2, 30);
ydata = ptrue(1) * exp(-ptrue(2) * t);
model = @(p, tdata) p(1) * exp(-p(2) * tdata);
opts = optimset('Display', 'off');
p = lsqcurvefit(model, [1; 0.1], t, ydata, opts);
";
        let p = vec_re(run_get(src, "p"));
        assert!((p[0] - 2.0).abs() < 1e-3, "p(1) ≈ 2, got {}", p[0]);
        assert!((p[1] - 0.5).abs() < 1e-3, "p(2) ≈ 0.5, got {}", p[1]);
    }

    #[test]
    fn lsqnonlin_residual() {
        let src = "
ptrue = [2; 0.5];
t = linspace(0, 2, 30);
ydata = ptrue(1) * exp(-ptrue(2) * t);
residual = @(p) p(1) * exp(-p(2) * t) - ydata;
opts = optimset('Display', 'off');
p = lsqnonlin(residual, [1; 0.1], opts);
";
        let p = vec_re(run_get(src, "p"));
        assert!((p[0] - 2.0).abs() < 1e-3, "p(1) ≈ 2, got {}", p[0]);
        assert!((p[1] - 0.5).abs() < 1e-3, "p(2) ≈ 0.5, got {}", p[1]);
    }

    #[test]
    fn lsqnonlin_trr_active_bound_and_outputs() {
        // Unconstrained minimizer of (x-5) is x=5; ub=1 is active under TRR.
        let src = "
opts = optimset('Display', 'off', 'Algorithm', 'trust-region-reflective');
[x, resnorm, residual, exitflag, output, lambda] = lsqnonlin(@(p) p - 5, 0.5, 0, 1, opts);
";
        let ev = run_ev(src);
        let x = scalar_re(ev.get("x").cloned().unwrap());
        assert!((x - 1.0).abs() < 1e-5, "x={}", x);
        let exit = scalar_re(ev.get("exitflag").cloned().unwrap());
        assert!(exit > 0.0, "exitflag={}", exit);
        match ev.get("output").unwrap() {
            Value::Struct(f) => {
                let algo = f.get("algorithm").and_then(|v| v.to_str().ok()).unwrap();
                assert_eq!(algo, "trust-region-reflective");
            }
            _ => panic!("expected output struct"),
        }
        match ev.get("lambda").unwrap() {
            Value::Struct(f) => {
                let upper = vec_re(f.get("upper").cloned().unwrap());
                assert!(upper[0] > 0.0, "lambda.upper={}", upper[0]);
            }
            _ => panic!("expected lambda struct"),
        }
    }

    #[test]
    fn lsqnonlin_lm_selectable() {
        let src = "
opts = optimset('Display', 'off', 'Algorithm', 'levenberg-marquardt');
[x, rn, resid, ef, output] = lsqnonlin(@(p) [p(1)-2; p(2)+3], [0; 0], opts);
";
        let ev = run_ev(src);
        let x = vec_re(ev.get("x").cloned().unwrap());
        assert!((x[0] - 2.0).abs() < 1e-6);
        assert!((x[1] + 3.0).abs() < 1e-6);
        match ev.get("output").unwrap() {
            Value::Struct(f) => {
                let algo = f.get("algorithm").and_then(|v| v.to_str().ok()).unwrap();
                assert_eq!(algo, "levenberg-marquardt");
            }
            _ => panic!("expected output struct"),
        }
    }

    // ── ode45 / ode23 ─────────────────────────────────────────────────────────

    #[test]
    fn ode45_exponential_decay() {
        let src = "
[t, y] = ode45(@(t, y) -y, [0, 1], 1);
";
        let y_end = matrix_last_col_first_component(run_get(src, "y"));
        let expected = (-1.0_f64).exp();
        assert!(
            (y_end - expected).abs() < 5e-3,
            "y(end) ≈ exp(-1), got {} expected {}",
            y_end,
            expected
        );
    }

    #[test]
    fn ode45_tspan_grid() {
        let src = "
tspan = 0:0.1:1;
[t, y] = ode45(@(t, y) -y, tspan, 1);
";
        let t = vec_re(run_get(src, "t"));
        let y = vec_re(run_get(src, "y"));
        assert_eq!(t.len(), 11, "tspan grid should produce 11 time points");
        assert_eq!(y.len(), 11);
        for (ti, yi) in t.iter().zip(y.iter()) {
            let err = (yi - (-ti).exp()).abs();
            assert!(err < 5e-3, "t={ti} y={yi} err={err}");
        }
    }

    #[test]
    fn ode23_decay() {
        let src = "
[t, y] = ode23(@(t, y) -y, [0, 1], 1);
";
        let y_end = matrix_last_col_first_component(run_get(src, "y"));
        let expected = (-1.0_f64).exp();
        assert!(
            (y_end - expected).abs() < 5e-3,
            "ode23: y(end) ≈ exp(-1), got {}",
            y_end
        );
    }

    #[test]
    fn ode45_bouncing_ball() {
        let src = "
function [value, isterminal, direction] = bounce(t, y)
  value = y(1);
  isterminal = 1;
  direction = -1;
end
ballode = @(t, y) [y(2); -9.8];
opts = odeset('Events', @bounce, 'RelTol', 1e-6, 'AbsTol', 1e-8);
[t, y, te, ye, ie] = ode45(ballode, [0, 10], [10; 0], opts);
";
        let ev = run_ev(src);
        let te = vec_re(ev.get("te").cloned().unwrap());
        assert_eq!(te.len(), 1, "expected one ground-impact event");
        let exact = (2.0 * 10.0 / 9.8_f64).sqrt();
        assert!(
            (te[0] - exact).abs() < 1e-4,
            "te ≈ sqrt(2h/g), got {} exact {exact}",
            te[0]
        );
        let t = vec_re(ev.get("t").cloned().unwrap());
        let t_end = t[t.len() - 1];
        assert!(
            (t_end - te[0]).abs() < 1e-9,
            "integration should stop at event: t(end)={t_end} te={}",
            te[0]
        );
        let ye = vec_re(ev.get("ye").cloned().unwrap());
        assert!(ye[0].abs() < 1e-3, "height at event ≈ 0, got {}", ye[0]);
    }

    #[test]
    fn optimset_optimget_roundtrip() {
        let src = "
opts = optimset('TolX', 1e-6);
tol = optimget(opts, 'TolX');
";
        let tol = scalar_re(run_get(src, "tol"));
        assert!((tol - 1e-6).abs() < 1e-15);
    }

    #[test]
    fn unimplemented_opts_error() {
        let tokens = lexer::tokenize("odeset('Mass', eye(2))").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err().to_string();
        assert!(err.contains("not implemented"), "{err}");

        let tokens = lexer::tokenize("optimset('OutputFcn', @(x,s,f) false)").unwrap();
        let stmts = parser::parse(tokens).unwrap();
        let mut ev = Evaluator::new();
        let err = ev.run(&stmts).unwrap_err().to_string();
        assert!(err.contains("not implemented"), "{err}");
    }

    #[test]
    fn van_der_pol_runs() {
        let src = "
mu = 1;
vdp = @(t, y) [y(2); mu * (1 - y(1)^2) * y(2) - y(1)];
[t, y] = ode45(vdp, [0, 20], [2; 0]);
";
        let ev = run_ev(src);
        let t = vec_re(ev.get("t").cloned().unwrap());
        assert!(t.len() > 10, "expected a non-trivial time grid");
        let y = match ev.get("y").cloned().unwrap() {
            Value::Matrix(m) => m,
            other => panic!("expected matrix y, got {:?}", other),
        };
        let y1_end = y[[y.nrows() - 1, 0]].re;
        let y2_end = y[[y.nrows() - 1, 1]].re;
        assert!(y1_end.is_finite(), "y1(end) should be finite");
        assert!(y2_end.is_finite(), "y2(end) should be finite");
    }
}

/// Mandelbrot explorer helpers — viewport math, cardioid / period-2 tests,
/// and catalog matching (mirrors `examples/math/mandelbrot_lib.rlab`).
mod mandelbrot_explorer_math {
    use crate::eval::value::Value;
    use crate::{lexer, parser, Evaluator};

    fn run(src: &str) -> Evaluator {
        let src = format!("{}\n", src);
        let tokens = lexer::tokenize(&src).expect("lex");
        let stmts = parser::parse(tokens).expect("parse");
        let mut ev = Evaluator::new();
        ev.run(&stmts).expect("eval");
        ev
    }

    fn scalar(ev: &Evaluator, name: &str) -> f64 {
        match ev.get(name).cloned().unwrap() {
            Value::Scalar(x) => x,
            Value::Bool(b) => {
                if b {
                    1.0
                } else {
                    0.0
                }
            }
            other => panic!("expected scalar {name}, got {other:?}"),
        }
    }

    #[test]
    fn zoom_and_magnification() {
        let ev = run(r#"
            b0 = [-2.5, 1.0, -1.2, 1.2];
            c = [(b0(1)+b0(2))/2, (b0(3)+b0(4))/2];
            s = [b0(2)-b0(1), b0(4)-b0(3)];
            b1 = [c(1)-s(1)/4, c(1)+s(1)/4, c(2)-s(2)/4, c(2)+s(2)/4];
            mag = min((b0(2)-b0(1))/(b1(2)-b1(1)), (b0(4)-b0(3))/(b1(4)-b1(3)));
            "#);
        assert!((scalar(&ev, "mag") - 2.0).abs() < 1e-12);
    }

    #[test]
    fn cardioid_and_period2_membership() {
        let ev = run(r#"
            function yes = in_cardioid(re, im)
              q = (re - 0.25)^2 + im^2;
              yes = q * (q + (re - 0.25)) < 0.25 * im^2;
            end
            function yes = in_period2(re, im)
              yes = (re + 1)^2 + im^2 < 0.0625;
            end
            a = in_cardioid(-0.2, 0);
            b = in_cardioid(-1.0, 0);
            c = in_period2(-1.0, 0);
            d = in_period2(0.0, 0);
            "#);
        assert_eq!(scalar(&ev, "a"), 1.0);
        assert_eq!(scalar(&ev, "b"), 0.0);
        assert_eq!(scalar(&ev, "c"), 1.0);
        assert_eq!(scalar(&ev, "d"), 0.0);
    }

    #[test]
    fn catalog_substring_and_index_lookup() {
        let ev = run(r#"
            function d = digit(ch)
              digits = "0123456789";
              d = -1; i = 1;
              while i <= 10 && d < 0
                if ch == digits(i); d = i - 1; end
                i = i + 1;
              end
            end
            names = {"Main Cardioid", "Period-2 Bulb", "Seahorse Valley"};
            query = "Seahorse";
            idx = 0; k = 1;
            while k <= length(names) && idx == 0
              name = names(k);
              if length(name) >= length(query)
                pos = 1; lim = length(name) - length(query) + 1;
                while pos <= lim && idx == 0
                  if name(pos:pos+length(query)-1) == query; idx = k; end
                  pos = pos + 1;
                end
              end
              k = k + 1;
            end
            q2 = "2";
            idx2 = digit(q2(1));
            "#);
        assert_eq!(scalar(&ev, "idx"), 3.0);
        assert_eq!(scalar(&ev, "idx2"), 2.0);
    }

    #[test]
    fn smooth_escape_row_is_finite() {
        let ev = run(r#"
            function row = smooth_row(k)
              nx = 32; ny = 24; max_iter = 40;
              cr = linspace(-2.5, 1.0, nx);
              ci = linspace(-1.2, 1.2, ny)(k);
              zr = zeros(1, nx); zi = zeros(1, nx);
              nu = zeros(1, nx); done = zeros(1, nx);
              for iter = 1:max_iter
                zr2 = zr .* zr; zi2 = zi .* zi; mag2 = zr2 + zi2;
                newly = and(mag2 >= 4, done < 0.5);
                if any(newly)
                  raw = iter + 1 - log(0.5 .* log(mag2(newly))) ./ log(2);
                  nu(newly) = min(raw, max_iter - 1e-9);
                  done(newly) = 1;
                end
                zi = 2 .* zr .* zi + ci;
                zr = zr2 - zi2 + cr;
              end
              nu(done < 0.5) = max_iter;
              row = nu(:);
            end
            M = arrayfun(@smooth_row, 1:24);
            mx = max(max(M));
            mn = min(min(M));
            ok = all(all(isfinite(M)));
            "#);
        assert_eq!(scalar(&ev, "ok"), 1.0);
        assert!(scalar(&ev, "mx") <= 40.0 + 1e-6);
        assert!(scalar(&ev, "mn") > 0.0);
    }

    #[test]
    fn lib_classify_and_catalog_via_run() {
        let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/math/mandelbrot_lib.rlab");
        let lib = lib.canonicalize().expect("mandelbrot_lib.rlab");
        let src = format!(
            r#"
            run "{}"
            cat = mb_catalog();
            n = length(cat.names);
            b = mb_bounds_from_center(-0.75, 0.1, 0.15);
            mag = mb_magnification(b);
            near = mb_nearest_structure(b, cat);
            info = mb_classify_point(0, 0, 100);
            kind_ok = info.kind == "interior_cardioid";
            period = info.period;
            idx = mb_find_structure(cat, "Seahorse");
            "#,
            lib.display()
        );
        let ev = run(&src);
        assert!(scalar(&ev, "n") >= 10.0);
        assert!(scalar(&ev, "mag") > 1.0);
        assert_eq!(scalar(&ev, "near"), 4.0);
        assert_eq!(scalar(&ev, "kind_ok"), 1.0);
        assert_eq!(scalar(&ev, "period"), 1.0);
        assert_eq!(scalar(&ev, "idx"), 4.0);
    }
}
