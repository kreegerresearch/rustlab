//! MATLAB-compatible continuous ↔ discrete conversion (`c2d` / `d2c`).
//!
//! Builds on existing [`Value::TransferFn`] and [`Value::StateSpace`] (neither
//! stores a sample time, so `Ts` is always an argument) plus the plain matrix
//! and polynomial coefficient forms MATLAB accepts.
//!
//! Methods:
//! - **`zoh`** (default): zero-order hold via the augmented-matrix `expm` /
//!   `logm` identity.
//! - **`foh`**: first-order hold (`c2d` only).
//! - **`tustin`**: bilinear transform; optional prewarp frequency (rad/s).
//! - **`matched`**: pole-zero matching (`c2d` SISO only).
//!
//! `d2c` inverts `zoh` and `tustin`. A ZOH inverse that needs a real matrix
//! logarithm errors clearly when `Ad` has a zero or negative-real eigenvalue.

use ndarray::Array2;
use num_complex::Complex;
use rustlab_core::dense_eig;
use rustlab_core::{CMatrix, C64};

use super::builtins::{
    matrix_expm, matrix_inv, ss_to_tf, tf_to_ss, to_cmatrix_arg, to_cmatrix_arg_row,
    validate_abcd_shapes,
};
use super::value::Value;
use crate::error::ScriptError;

/// Discretization / continuous-reconstruction method.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Method {
    Zoh,
    Foh,
    Tustin { prewarp: Option<f64> },
    Matched,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Method::Zoh => "zoh",
            Method::Foh => "foh",
            Method::Tustin { .. } => "tustin",
            Method::Matched => "matched",
        }
    }
}

/// Parsed call: either ABCD matrices, numerator/denominator polynomials, or a
/// `tf` / `ss` system object, plus sample time and method.
enum SystemIn {
    Abcd {
        a: CMatrix,
        b: CMatrix,
        c: CMatrix,
        d: CMatrix,
    },
    Tf {
        num: Vec<f64>,
        den: Vec<f64>,
    },
    Sys(Value),
}

// ── Public builtins ──────────────────────────────────────────────────────────

/// `c2d(...)` — continuous to discrete. Nargout-aware.
pub(crate) fn builtin_c2d(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    let (sys, ts, method) = parse_c2d_args(&args, "c2d")?;
    if matches!(method, Method::Foh) && matches!(sys, SystemIn::Tf { .. }) {
        // FOH goes through state-space; convert polynomials first.
    }
    convert_c2d(sys, ts, method, nargout)
}

/// `d2c(...)` — discrete to continuous. Nargout-aware.
pub(crate) fn builtin_d2c(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    let (sys, ts, method) = parse_d2c_args(&args, "d2c")?;
    convert_d2c(sys, ts, method, nargout)
}

// ── Argument parsing ─────────────────────────────────────────────────────────

fn parse_c2d_args(args: &[Value], fname: &str) -> Result<(SystemIn, f64, Method), ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(format!(
            "{fname}: expected at least a system and Ts"
        )));
    }

    // ABCD form: c2d(A,B,C,D,Ts[, method[, w]])
    if args.len() >= 5 && is_numeric_matrixish(&args[0]) && is_numeric_matrixish(&args[1]) {
        let a = to_cmatrix_arg(&args[0], fname, "A")?;
        let b = to_cmatrix_arg(&args[1], fname, "B")?;
        let c = to_cmatrix_arg_row(&args[2], fname, "C")?;
        let d = to_cmatrix_arg(&args[3], fname, "D")?;
        let (a, b, c, d) = validate_abcd_shapes(fname, a, b, c, d)?;
        let ts = require_positive_ts(fname, &args[4])?;
        let method = parse_method(fname, &args[5..], /*allow_foh*/ true, /*allow_matched*/ true)?;
        return Ok((SystemIn::Abcd { a, b, c, d }, ts, method));
    }

    // Polynomial form: c2d(num, den, Ts[, method[, w]])
    if args.len() >= 3 && is_poly_arg(&args[0]) && is_poly_arg(&args[1]) && !is_sys(&args[0]) {
        let num = require_real_poly(fname, "num", &args[0])?;
        let den = require_real_poly(fname, "den", &args[1])?;
        let ts = require_positive_ts(fname, &args[2])?;
        let method = parse_method(fname, &args[3..], true, true)?;
        return Ok((SystemIn::Tf { num, den }, ts, method));
    }

    // System object: c2d(sys, Ts[, method[, w]])
    if args.len() >= 2 && is_sys(&args[0]) {
        let ts = require_positive_ts(fname, &args[1])?;
        let method = parse_method(fname, &args[2..], true, true)?;
        return Ok((SystemIn::Sys(args[0].clone()), ts, method));
    }

    Err(ScriptError::runtime(format!(
        "{fname}: expected c2d(sys, Ts, …), c2d(A,B,C,D,Ts, …), or c2d(num, den, Ts, …)"
    )))
}

fn parse_d2c_args(args: &[Value], fname: &str) -> Result<(SystemIn, f64, Method), ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(format!(
            "{fname}: expected at least a discrete system and Ts \
             (rustlab tf/ss do not store Ts, so it is always required)"
        )));
    }

    if args.len() >= 5 && is_numeric_matrixish(&args[0]) && is_numeric_matrixish(&args[1]) {
        let a = to_cmatrix_arg(&args[0], fname, "Ad")?;
        let b = to_cmatrix_arg(&args[1], fname, "Bd")?;
        let c = to_cmatrix_arg_row(&args[2], fname, "Cd")?;
        let d = to_cmatrix_arg(&args[3], fname, "Dd")?;
        let (a, b, c, d) = validate_abcd_shapes(fname, a, b, c, d)?;
        let ts = require_positive_ts(fname, &args[4])?;
        let method = parse_method(fname, &args[5..], /*allow_foh*/ false, /*allow_matched*/ false)?;
        return Ok((SystemIn::Abcd { a, b, c, d }, ts, method));
    }

    if args.len() >= 3 && is_poly_arg(&args[0]) && is_poly_arg(&args[1]) && !is_sys(&args[0]) {
        let num = require_real_poly(fname, "numd", &args[0])?;
        let den = require_real_poly(fname, "dend", &args[1])?;
        let ts = require_positive_ts(fname, &args[2])?;
        let method = parse_method(fname, &args[3..], false, false)?;
        return Ok((SystemIn::Tf { num, den }, ts, method));
    }

    if args.len() >= 2 && is_sys(&args[0]) {
        let ts = require_positive_ts(fname, &args[1])?;
        let method = parse_method(fname, &args[2..], false, false)?;
        return Ok((SystemIn::Sys(args[0].clone()), ts, method));
    }

    Err(ScriptError::runtime(format!(
        "{fname}: expected d2c(sys, Ts, …), d2c(Ad,Bd,Cd,Dd,Ts, …), or d2c(numd, dend, Ts, …)"
    )))
}

fn parse_method(
    fname: &str,
    rest: &[Value],
    allow_foh: bool,
    allow_matched: bool,
) -> Result<Method, ScriptError> {
    if rest.is_empty() {
        return Ok(Method::Zoh);
    }
    let name = rest[0]
        .to_str()
        .map_err(|_| {
            ScriptError::type_err(format!(
                "{fname}: method must be a string (\"zoh\", \"foh\", \"tustin\", \"matched\")"
            ))
        })?
        .to_ascii_lowercase();

    match name.as_str() {
        "zoh" => {
            if rest.len() > 1 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: method \"zoh\" takes no extra arguments"
                )));
            }
            Ok(Method::Zoh)
        }
        "foh" => {
            if !allow_foh {
                return Err(ScriptError::runtime(format!(
                    "{fname}: method \"foh\" is only supported for c2d"
                )));
            }
            if rest.len() > 1 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: method \"foh\" takes no extra arguments"
                )));
            }
            Ok(Method::Foh)
        }
        "tustin" | "bilinear" => {
            let prewarp = if rest.len() >= 2 {
                Some(require_positive_freq(fname, &rest[1])?)
            } else {
                None
            };
            if rest.len() > 2 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: too many arguments after \"tustin\""
                )));
            }
            Ok(Method::Tustin { prewarp })
        }
        "prewarp" => {
            if rest.len() < 2 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: \"prewarp\" requires a frequency in rad/s"
                )));
            }
            if rest.len() > 2 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: too many arguments after \"prewarp\""
                )));
            }
            Ok(Method::Tustin {
                prewarp: Some(require_positive_freq(fname, &rest[1])?),
            })
        }
        "matched" | "matchedpolezero" | "mpz" => {
            if !allow_matched {
                return Err(ScriptError::runtime(format!(
                    "{fname}: method \"matched\" is only supported for c2d"
                )));
            }
            if rest.len() > 1 {
                return Err(ScriptError::runtime(format!(
                    "{fname}: method \"matched\" takes no extra arguments"
                )));
            }
            Ok(Method::Matched)
        }
        other => Err(ScriptError::runtime(format!(
            "{fname}: unknown method \"{other}\"; use \"zoh\", \"foh\", \"tustin\", or \"matched\""
        ))),
    }
}

fn require_positive_ts(fname: &str, v: &Value) -> Result<f64, ScriptError> {
    let ts = v.to_scalar().map_err(|e| ScriptError::type_err(e))?;
    if !(ts > 0.0) || !ts.is_finite() {
        return Err(ScriptError::runtime(format!(
            "{fname}: Ts must be a positive finite scalar (got {ts})"
        )));
    }
    Ok(ts)
}

fn require_positive_freq(fname: &str, v: &Value) -> Result<f64, ScriptError> {
    let w = v.to_scalar().map_err(|e| ScriptError::type_err(e))?;
    if !(w > 0.0) || !w.is_finite() {
        return Err(ScriptError::runtime(format!(
            "{fname}: prewarp frequency must be a positive finite scalar in rad/s (got {w})"
        )));
    }
    Ok(w)
}

fn is_sys(v: &Value) -> bool {
    matches!(v, Value::TransferFn { .. } | Value::StateSpace { .. })
}

fn is_numeric_matrixish(v: &Value) -> bool {
    matches!(
        v,
        Value::Matrix(_)
            | Value::Vector(_)
            | Value::Scalar(_)
            | Value::Complex(_)
            | Value::Int { .. }
            | Value::IntArray { .. }
    )
}

fn is_poly_arg(v: &Value) -> bool {
    matches!(
        v,
        Value::Vector(_) | Value::Matrix(_) | Value::Scalar(_) | Value::Complex(_)
    )
}

fn require_real_poly(fname: &str, what: &str, v: &Value) -> Result<Vec<f64>, ScriptError> {
    let cv = v.to_cvector().map_err(|e| ScriptError::type_err(e))?;
    if cv.is_empty() {
        return Err(ScriptError::runtime(format!(
            "{fname}: {what} must be non-empty"
        )));
    }
    let mut out = Vec::with_capacity(cv.len());
    for (i, c) in cv.iter().enumerate() {
        if c.im.abs() > 1e-12 {
            return Err(ScriptError::type_err(format!(
                "{fname}: {what} coefficients must be real (imaginary part at index {})",
                i + 1
            )));
        }
        out.push(c.re);
    }
    Ok(out)
}

// ── Conversion dispatch ──────────────────────────────────────────────────────

fn convert_c2d(
    sys: SystemIn,
    ts: f64,
    method: Method,
    nargout: usize,
) -> Result<Value, ScriptError> {
    match sys {
        SystemIn::Abcd { a, b, c, d } => {
            let (ad, bd, cd, dd) = c2d_abcd(&a, &b, &c, &d, ts, method)?;
            pack_abcd_result(ad, bd, cd, dd, nargout)
        }
        SystemIn::Tf { num, den } => {
            let (numd, dend) = c2d_tf(&num, &den, ts, method)?;
            pack_tf_result(numd, dend, nargout)
        }
        SystemIn::Sys(Value::StateSpace { a, b, c, d }) => {
            let (ad, bd, cd, dd) = c2d_abcd(&a, &b, &c, &d, ts, method)?;
            if nargout >= 4 {
                pack_abcd_result(ad, bd, cd, dd, nargout)
            } else {
                Ok(Value::StateSpace {
                    a: Box::new(ad),
                    b: Box::new(bd),
                    c: Box::new(cd),
                    d: Box::new(dd),
                })
            }
        }
        SystemIn::Sys(Value::TransferFn { num, den }) => {
            let (numd, dend) = c2d_tf(&num, &den, ts, method)?;
            if nargout >= 2 {
                pack_tf_result(numd, dend, nargout)
            } else {
                Ok(Value::TransferFn {
                    num: numd,
                    den: dend,
                })
            }
        }
        SystemIn::Sys(other) => Err(ScriptError::type_err(format!(
            "c2d: expected tf or ss, got {}",
            other.type_name()
        ))),
    }
}

fn convert_d2c(
    sys: SystemIn,
    ts: f64,
    method: Method,
    nargout: usize,
) -> Result<Value, ScriptError> {
    match sys {
        SystemIn::Abcd { a, b, c, d } => {
            let (ac, bc, cc, dc) = d2c_abcd(&a, &b, &c, &d, ts, method)?;
            pack_abcd_result(ac, bc, cc, dc, nargout)
        }
        SystemIn::Tf { num, den } => {
            let (numc, denc) = d2c_tf(&num, &den, ts, method)?;
            pack_tf_result(numc, denc, nargout)
        }
        SystemIn::Sys(Value::StateSpace { a, b, c, d }) => {
            let (ac, bc, cc, dc) = d2c_abcd(&a, &b, &c, &d, ts, method)?;
            if nargout >= 4 {
                pack_abcd_result(ac, bc, cc, dc, nargout)
            } else {
                Ok(Value::StateSpace {
                    a: Box::new(ac),
                    b: Box::new(bc),
                    c: Box::new(cc),
                    d: Box::new(dc),
                })
            }
        }
        SystemIn::Sys(Value::TransferFn { num, den }) => {
            let (numc, denc) = d2c_tf(&num, &den, ts, method)?;
            if nargout >= 2 {
                pack_tf_result(numc, denc, nargout)
            } else {
                Ok(Value::TransferFn {
                    num: numc,
                    den: denc,
                })
            }
        }
        SystemIn::Sys(other) => Err(ScriptError::type_err(format!(
            "d2c: expected tf or ss, got {}",
            other.type_name()
        ))),
    }
}

fn pack_abcd_result(
    a: CMatrix,
    b: CMatrix,
    c: CMatrix,
    d: CMatrix,
    nargout: usize,
) -> Result<Value, ScriptError> {
    if nargout >= 4 {
        Ok(Value::Tuple(vec![
            Value::Matrix(a.into()),
            Value::Matrix(b.into()),
            Value::Matrix(c.into()),
            Value::Matrix(d.into()),
        ]))
    } else {
        // Single-output ABCD form → state-space object (Ts is not stored).
        Ok(Value::StateSpace {
            a: Box::new(a),
            b: Box::new(b),
            c: Box::new(c),
            d: Box::new(d),
        })
    }
}

fn pack_tf_result(num: Vec<f64>, den: Vec<f64>, nargout: usize) -> Result<Value, ScriptError> {
    if nargout >= 2 {
        Ok(Value::Tuple(vec![
            real_coeffs_to_value(&num),
            real_coeffs_to_value(&den),
        ]))
    } else {
        Ok(Value::TransferFn { num, den })
    }
}

fn real_coeffs_to_value(coeffs: &[f64]) -> Value {
    Value::Vector(ndarray::Array1::from_iter(coeffs.iter().map(|&x| Complex::new(x, 0.0))).into())
}

// ── TF wrappers (via state-space, except matched) ────────────────────────────

fn c2d_tf(
    num: &[f64],
    den: &[f64],
    ts: f64,
    method: Method,
) -> Result<(Vec<f64>, Vec<f64>), ScriptError> {
    if matches!(method, Method::Matched) {
        return matched_c2d_tf(num, den, ts);
    }
    // Pure feedthrough G(s) = D.
    if den.len() <= 1 {
        return Ok((num.to_vec(), den.to_vec()));
    }
    let ss = tf_to_ss(num, den).map_err(ScriptError::runtime)?;
    let Value::StateSpace { a, b, c, d } = ss else {
        unreachable!("tf_to_ss returns StateSpace");
    };
    let (ad, bd, cd, dd) = c2d_abcd(&a, &b, &c, &d, ts, method)?;
    match ss_to_tf(&ad, &bd, &cd, &dd)? {
        Value::TransferFn { num, den } => Ok((num, den)),
        other => Err(ScriptError::runtime(format!(
            "c2d: internal ss→tf produced {}",
            other.type_name()
        ))),
    }
}

fn d2c_tf(
    num: &[f64],
    den: &[f64],
    ts: f64,
    method: Method,
) -> Result<(Vec<f64>, Vec<f64>), ScriptError> {
    if den.len() <= 1 {
        return Ok((num.to_vec(), den.to_vec()));
    }
    let ss = tf_to_ss(num, den).map_err(ScriptError::runtime)?;
    let Value::StateSpace { a, b, c, d } = ss else {
        unreachable!("tf_to_ss returns StateSpace");
    };
    let (ac, bc, cc, dc) = d2c_abcd(&a, &b, &c, &d, ts, method)?;
    match ss_to_tf(&ac, &bc, &cc, &dc)? {
        Value::TransferFn { num, den } => Ok((num, den)),
        other => Err(ScriptError::runtime(format!(
            "d2c: internal ss→tf produced {}",
            other.type_name()
        ))),
    }
}

// ── State-space kernels ──────────────────────────────────────────────────────

fn c2d_abcd(
    a: &CMatrix,
    b: &CMatrix,
    c: &CMatrix,
    d: &CMatrix,
    ts: f64,
    method: Method,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = a.nrows();
    let m = b.ncols();
    // D-only / static gain: Ad empty, Bd empty, Cd empty, Dd = D.
    if n == 0 {
        return Ok((
            Array2::zeros((0, 0)),
            Array2::zeros((0, m)),
            Array2::zeros((c.nrows(), 0)),
            d.clone(),
        ));
    }
    match method {
        Method::Zoh => c2d_zoh(a, b, c, d, ts),
        Method::Foh => c2d_foh(a, b, c, d, ts),
        Method::Tustin { prewarp } => c2d_tustin(a, b, c, d, ts, prewarp),
        Method::Matched => {
            // Route through TF for SISO; MIMO matched is not defined.
            if b.ncols() != 1 || c.nrows() != 1 {
                return Err(ScriptError::runtime(
                    "c2d: method \"matched\" requires a SISO system".to_string(),
                ));
            }
            let tf = ss_to_tf(a, b, c, d)?;
            let Value::TransferFn { num, den } = tf else {
                unreachable!();
            };
            let (numd, dend) = matched_c2d_tf(&num, &den, ts)?;
            let ss = tf_to_ss(&numd, &dend).map_err(ScriptError::runtime)?;
            let Value::StateSpace { a, b, c, d } = ss else {
                unreachable!();
            };
            Ok((*a, *b, *c, *d))
        }
    }
}

fn d2c_abcd(
    ad: &CMatrix,
    bd: &CMatrix,
    cd: &CMatrix,
    dd: &CMatrix,
    ts: f64,
    method: Method,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = ad.nrows();
    let m = bd.ncols();
    if n == 0 {
        return Ok((
            Array2::zeros((0, 0)),
            Array2::zeros((0, m)),
            Array2::zeros((cd.nrows(), 0)),
            dd.clone(),
        ));
    }
    match method {
        Method::Zoh => d2c_zoh(ad, bd, cd, dd, ts),
        Method::Tustin { prewarp } => d2c_tustin(ad, bd, cd, dd, ts, prewarp),
        Method::Foh | Method::Matched => Err(ScriptError::runtime(format!(
            "d2c: method \"{}\" is not supported (use \"zoh\" or \"tustin\")",
            method.name()
        ))),
    }
}

/// Zero-order hold via the (n+m)×(n+m) augmented exponential.
fn c2d_zoh(
    a: &CMatrix,
    b: &CMatrix,
    c: &CMatrix,
    d: &CMatrix,
    ts: f64,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = a.nrows();
    let m = b.ncols();
    let mut m_aug: CMatrix = Array2::zeros((n + m, n + m));
    for i in 0..n {
        for j in 0..n {
            m_aug[[i, j]] = a[[i, j]] * ts;
        }
        for j in 0..m {
            m_aug[[i, n + j]] = b[[i, j]] * ts;
        }
    }
    let phi = matrix_expm(&m_aug).map_err(ScriptError::runtime)?;
    let mut ad: CMatrix = Array2::zeros((n, n));
    let mut bd: CMatrix = Array2::zeros((n, m));
    for i in 0..n {
        for j in 0..n {
            ad[[i, j]] = phi[[i, j]];
        }
        for j in 0..m {
            bd[[i, j]] = phi[[i, n + j]];
        }
    }
    Ok((ad, bd, c.clone(), d.clone()))
}

/// First-order hold (scipy / MATLAB convention).
fn c2d_foh(
    a: &CMatrix,
    b: &CMatrix,
    c: &CMatrix,
    d: &CMatrix,
    ts: f64,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = a.nrows();
    let m = b.ncols();
    // Block matrix [[A, B, 0], [0, 0, I], [0, 0, 0]] * Ts
    let dim = n + 2 * m;
    let mut m_aug: CMatrix = Array2::zeros((dim, dim));
    for i in 0..n {
        for j in 0..n {
            m_aug[[i, j]] = a[[i, j]] * ts;
        }
        for j in 0..m {
            m_aug[[i, n + j]] = b[[i, j]] * ts;
        }
    }
    // Continuous lift has I/Ts in the (2,3) block (Franklin / Octave / MATLAB),
    // so the expm argument carries plain I there (A·Ts and B·Ts above).
    for j in 0..m {
        m_aug[[n + j, n + m + j]] = Complex::new(1.0, 0.0);
    }
    let phi = matrix_expm(&m_aug).map_err(ScriptError::runtime)?;
    let mut ad: CMatrix = Array2::zeros((n, n));
    let mut g1: CMatrix = Array2::zeros((n, m));
    let mut g2: CMatrix = Array2::zeros((n, m));
    for i in 0..n {
        for j in 0..n {
            ad[[i, j]] = phi[[i, j]];
        }
        for j in 0..m {
            g1[[i, j]] = phi[[i, n + j]];
            g2[[i, j]] = phi[[i, n + m + j]];
        }
    }
    // Bd = G1 + Ad·G2 − G2, Dd = D + C·G2
    let bd = &g1 + &ad.dot(&g2) - &g2;
    let dd = d + &c.dot(&g2);
    Ok((ad, bd, c.clone(), dd))
}

/// Bilinear (Tustin) transform with optional prewarp frequency (rad/s).
fn c2d_tustin(
    a: &CMatrix,
    b: &CMatrix,
    c: &CMatrix,
    d: &CMatrix,
    ts: f64,
    prewarp: Option<f64>,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = a.nrows();
    let t = tustin_constant(ts, prewarp)?;
    // λ = 2/T_eff;  Ad = (I - A/λ)^{-1}(I + A/λ), etc. with T_eff = 2/λ.
    // Equivalently use τ = 1/λ = T_eff/2.
    let tau = 1.0 / t; // = Ts/2 without prewarp
    let eye: CMatrix = Array2::eye(n);
    let a_tau = a.mapv(|x| x * tau);
    let den = &eye - &a_tau;
    let den_inv = matrix_inv(&den).map_err(|_| {
        ScriptError::runtime(
            "c2d: tustin transform failed — (I − A·τ) is singular \
             (a continuous pole may sit at the bilinear singularity)"
                .to_string(),
        )
    })?;
    let num = &eye + &a_tau;
    let ad = den_inv.dot(&num);
    let bd = den_inv.dot(&b.mapv(|x| x * (2.0 * tau)));
    let cd = c.dot(&den_inv);
    let dd = d + &c.dot(&den_inv.dot(&b.mapv(|x| x * tau)));
    Ok((ad, bd, cd, dd))
}

fn d2c_zoh(
    ad: &CMatrix,
    bd: &CMatrix,
    cd: &CMatrix,
    dd: &CMatrix,
    ts: f64,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = ad.nrows();
    let m = bd.ncols();
    // Build Φ = [[Ad, Bd], [0, I]]
    let mut phi: CMatrix = Array2::zeros((n + m, n + m));
    for i in 0..n {
        for j in 0..n {
            phi[[i, j]] = ad[[i, j]];
        }
        for j in 0..m {
            phi[[i, n + j]] = bd[[i, j]];
        }
    }
    for j in 0..m {
        phi[[n + j, n + j]] = Complex::new(1.0, 0.0);
    }
    let log_phi = matrix_logm(&phi).map_err(ScriptError::runtime)?;
    let mut a: CMatrix = Array2::zeros((n, n));
    let mut b: CMatrix = Array2::zeros((n, m));
    for i in 0..n {
        for j in 0..n {
            a[[i, j]] = log_phi[[i, j]] / ts;
        }
        for j in 0..m {
            b[[i, j]] = log_phi[[i, n + j]] / ts;
        }
    }
    // Prefer a real result when the discrete system was real.
    realify_if_possible(&mut a, "d2c")?;
    realify_if_possible(&mut b, "d2c")?;
    Ok((a, b, cd.clone(), dd.clone()))
}

fn d2c_tustin(
    ad: &CMatrix,
    bd: &CMatrix,
    cd: &CMatrix,
    dd: &CMatrix,
    ts: f64,
    prewarp: Option<f64>,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = ad.nrows();
    let t = tustin_constant(ts, prewarp)?; // λ = 2/T_eff
    let eye: CMatrix = Array2::eye(n);
    let sum = ad + &eye;
    let sum_inv = matrix_inv(&sum).map_err(|_| {
        ScriptError::runtime(
            "d2c: tustin inverse failed — (Ad + I) is singular \
             (a discrete pole at z = −1)"
                .to_string(),
        )
    })?;
    let diff = ad - &eye;
    // A = λ (Ad − I)(Ad + I)^{-1}
    let a = diff.dot(&sum_inv).mapv(|x| x * t);
    // B = λ (Ad + I)^{-1} Bd   (matches c2d_tustin with τ = 1/λ)
    let b = sum_inv.dot(bd).mapv(|x| x * t);
    // C = Cd (Ad + I) / 2?  Inverse of Cd = C (I − A τ)^{-1}.
    // With the forward map Cd = C * den_inv and den_inv = (I − Aτ)^{-1},
    // C = Cd * (I − Aτ) = Cd * 2 (Ad + I)^{-1} ? 
    // Forward: den_inv = (I − Aτ)^{-1}, Ad = den_inv (I + Aτ),
    // so (Ad + I) = den_inv(I+Aτ) + I = den_inv(I+Aτ) + den_inv(I−Aτ) = 2 den_inv
    // ⇒ den_inv = (Ad + I)/2 ⇒ C = Cd * den_inv^{-1} = Cd * 2 (Ad+I)^{-1}? 
    // Wait: Cd = C * den_inv ⇒ C = Cd * inv(den_inv) = Cd * (I − Aτ).
    // And I − Aτ = 2 (Ad + I)^{-1} from above? den_inv = (Ad+I)/2, so
    // I − Aτ = inv(den_inv) = 2 (Ad+I)^{-1}. Yes.
    // Forward: den_inv = (I − Aτ)^{-1} = (Ad + I)/2, so C = Cd · 2 · (Ad+I)^{-1}.
    let mut c = cd.dot(&sum_inv).mapv(|x| x * 2.0);
    // Forward: Dd = D + C·den_inv·B·τ with den_inv·B·τ = (Ad+I)^{-1}·Bd
    // (because B = λ (Ad+I)^{-1} Bd and τ = 1/λ).
    let mut d = dd - &cd.dot(&sum_inv.dot(bd));
    let mut a = a;
    let mut b = b;
    realify_if_possible(&mut a, "d2c")?;
    realify_if_possible(&mut b, "d2c")?;
    realify_if_possible(&mut c, "d2c")?;
    realify_if_possible(&mut d, "d2c")?;
    Ok((a, b, c, d))
}

/// λ used by the bilinear transform: `2/Ts`, or `ω/tan(ω Ts/2)` with prewarp.
fn tustin_constant(ts: f64, prewarp: Option<f64>) -> Result<f64, ScriptError> {
    match prewarp {
        None => Ok(2.0 / ts),
        Some(w) => {
            let half = w * ts / 2.0;
            if half <= 0.0 || half >= std::f64::consts::FRAC_PI_2 {
                return Err(ScriptError::runtime(format!(
                    "c2d/d2c: prewarp frequency {w} rad/s is outside (0, π/Ts); \
                     got ω·Ts/2 = {half}"
                )));
            }
            Ok(w / half.tan())
        }
    }
}

// ── Matrix logarithm (eigendecomposition) ────────────────────────────────────

/// Principal matrix logarithm via inverse scaling-and-squaring + Taylor series.
///
/// Handles Jordan blocks (e.g. the ZOH lift of a double integrator) that make
/// a pure eigendecomposition fail. Errors when any eigenvalue is zero or lies
/// on the negative real axis (the real logarithm is then undefined).
pub(super) fn matrix_logm(a: &CMatrix) -> Result<CMatrix, String> {
    let n = a.nrows();
    if n != a.ncols() {
        return Err(format!(
            "logm: matrix must be square (got {}×{})",
            n,
            a.ncols()
        ));
    }
    if n == 0 {
        return Ok(Array2::zeros((0, 0)));
    }
    // Spectral checks (zero / negative-real) before the iteration.
    let evals = dense_eig::eigenvalues(a).map_err(|e| format!("logm: {e}"))?;
    for (k, lam) in evals.iter().enumerate() {
        if !lam.re.is_finite() || !lam.im.is_finite() {
            return Err("logm: non-finite eigenvalue".to_string());
        }
        if lam.norm() < 1e-14 {
            return Err(format!(
                "d2c: discrete matrix has a zero eigenvalue (index {}); \
                 the matrix logarithm is undefined",
                k + 1
            ));
        }
        if lam.re < 0.0 && lam.im.abs() <= 1e-10 * (1.0 + lam.norm()) {
            return Err(format!(
                "d2c: discrete matrix has a negative real eigenvalue ≈ {}; \
                 the real matrix logarithm is not defined — try method \"tustin\", \
                 or choose a sample time that avoids this",
                lam.re
            ));
        }
    }

    let eye: CMatrix = Array2::eye(n);
    let mut ak = a.clone();
    let mut s: i32 = 0;
    // Inverse scaling: take square roots until ||A − I||_1 is small.
    let theta = 0.25_f64;
    while s < 40 {
        let mut norm1 = 0.0_f64;
        for j in 0..n {
            let mut col = 0.0_f64;
            for i in 0..n {
                let v = if i == j {
                    ak[[i, j]] - Complex::new(1.0, 0.0)
                } else {
                    ak[[i, j]]
                };
                col += v.norm();
            }
            norm1 = norm1.max(col);
        }
        if norm1 <= theta {
            break;
        }
        ak = denman_beavers_sqrt(&ak)?;
        s += 1;
    }

    // Taylor series for log(I + X), X = A_k − I, valid for ||X|| ≲ 0.25.
    let x = &ak - &eye;
    let mut xpow = x.clone();
    let mut log_ak = x.clone(); // k = 1 term
    for k in 2..=40 {
        xpow = xpow.dot(&x);
        let coeff = if k % 2 == 0 {
            -1.0 / (k as f64)
        } else {
            1.0 / (k as f64)
        };
        log_ak = &log_ak + &xpow.mapv(|v| v * coeff);
    }
    Ok(log_ak.mapv(|c| c * (2.0_f64).powi(s)))
}

/// Denman–Beavers iteration for the principal square root.
fn denman_beavers_sqrt(a: &CMatrix) -> Result<CMatrix, String> {
    let n = a.nrows();
    let eye: CMatrix = Array2::eye(n);
    let mut y = a.clone();
    let mut z = eye.clone();
    for _ in 0..40 {
        let y_inv = matrix_inv(&y).map_err(|_| {
            "d2c: matrix square root failed (singular iterate in Denman–Beavers)".to_string()
        })?;
        let z_inv = matrix_inv(&z).map_err(|_| {
            "d2c: matrix square root failed (singular iterate in Denman–Beavers)".to_string()
        })?;
        let y_next = (&y + &z_inv).mapv(|c| c * 0.5);
        let z_next = (&z + &y_inv).mapv(|c| c * 0.5);
        // Convergence: ||Y_{k+1} − Y_k||_F
        let mut diff = 0.0_f64;
        for i in 0..n {
            for j in 0..n {
                diff += (y_next[[i, j]] - y[[i, j]]).norm_sqr();
            }
        }
        y = y_next;
        z = z_next;
        if diff.sqrt() < 1e-14 * (1.0 + frobenius_norm(&y)) {
            break;
        }
    }
    Ok(y)
}

fn frobenius_norm(m: &CMatrix) -> f64 {
    m.iter().map(|c| c.norm_sqr()).sum::<f64>().sqrt()
}

fn realify_if_possible(m: &mut CMatrix, fname: &str) -> Result<(), ScriptError> {
    let mut max_im = 0.0_f64;
    for v in m.iter() {
        max_im = max_im.max(v.im.abs());
    }
    if max_im > 1e-8 {
        return Err(ScriptError::runtime(format!(
            "{fname}: result has a non-negligible imaginary part (max |Im| = {max_im}); \
             the continuous system is not real"
        )));
    }
    for v in m.iter_mut() {
        *v = Complex::new(v.re, 0.0);
    }
    Ok(())
}

// ── Matched pole-zero (SISO TF) ───────────────────────────────────────────────

/// Pole-zero matching: z = e^{s·Ts}, pad excess poles with z = −1, match DC
/// (or Nyquist gain when the continuous plant has a pole at s = 0).
fn matched_c2d_tf(num: &[f64], den: &[f64], ts: f64) -> Result<(Vec<f64>, Vec<f64>), ScriptError> {
    let z_c = poly_roots(num)?;
    let p_c = poly_roots(den)?;
    let z_d: Vec<C64> = z_c.iter().map(|s| (s * ts).exp()).collect();
    let p_d: Vec<C64> = p_c.iter().map(|s| (s * ts).exp()).collect();

    // Excess poles → zeros at z = −1 (MATLAB matched).
    let mut z_d = z_d;
    while z_d.len() < p_d.len() {
        z_d.push(Complex::new(-1.0, 0.0));
    }

    let den_d = roots_to_monic_poly(&p_d);
    let mut num_d = roots_to_monic_poly(&z_d);
    // Pad numerator to same degree as denominator (leading zeros ok).
    while num_d.len() < den_d.len() {
        num_d.insert(0, 0.0);
    }

    // Match gain: prefer DC (z=1) unless continuous has a pole at 0.
    let has_integrator = p_c.iter().any(|p| p.norm() < 1e-10);
    let k_d = if has_integrator {
        // Match |G| at ω = π/(3 Ts); z = e^{j ω Ts}.
        let omega = std::f64::consts::PI / (3.0 * ts);
        let s = Complex::new(0.0, omega);
        let z = Complex::new(0.0, omega * ts).exp();
        let g_c = poly_eval_c(num, s) / poly_eval_c(den, s);
        let g_d_unit = poly_eval_c_real(&num_d, z) / poly_eval_c_real(&den_d, z);
        if g_d_unit.norm() < 1e-14 || g_c.norm() < 1e-14 {
            leading(num) / leading(den)
        } else {
            (g_c / g_d_unit).re
        }
    } else {
        let g_c = poly_eval_real(num, 0.0) / poly_eval_real(den, 0.0);
        let g_d_unit = poly_eval_real(&num_d, 1.0) / poly_eval_real(&den_d, 1.0);
        if g_d_unit.abs() < 1e-14 {
            return Err(ScriptError::runtime(
                "c2d: matched method cannot match DC gain (discrete DC response is zero)"
                    .to_string(),
            ));
        }
        g_c / g_d_unit
    };

    for c in &mut num_d {
        *c *= k_d;
    }
    // Trim leading near-zeros on numerator.
    while num_d.len() > 1 && num_d[0].abs() < 1e-14 {
        num_d.remove(0);
    }
    Ok((num_d, den_d))
}

fn leading(p: &[f64]) -> f64 {
    for &c in p {
        if c.abs() > 1e-15 {
            return c;
        }
    }
    0.0
}

fn poly_eval_real(coeffs: &[f64], x: f64) -> f64 {
    coeffs.iter().fold(0.0, |acc, &c| acc * x + c)
}

fn poly_eval_c(coeffs: &[f64], s: C64) -> C64 {
    coeffs
        .iter()
        .fold(Complex::new(0.0, 0.0), |acc, &c| acc * s + c)
}

fn poly_eval_c_real(coeffs: &[f64], z: C64) -> C64 {
    poly_eval_c(coeffs, z)
}

fn poly_roots(coeffs: &[f64]) -> Result<Vec<C64>, ScriptError> {
    // Strip leading zeros.
    let mut c = coeffs.to_vec();
    while c.len() > 1 && c[0].abs() < 1e-15 {
        c.remove(0);
    }
    if c.len() <= 1 {
        return Ok(vec![]);
    }
    // Reuse builtin roots via companion matrix through Value path would pull
    // Evaluator; call dense roots through the same companion approach as
    // builtin_roots — use rustlab's roots by building the companion and eig.
    let n = c.len() - 1;
    let a0 = c[0];
    if a0.abs() < 1e-15 {
        return Err(ScriptError::runtime(
            "c2d: matched method needs a non-zero leading polynomial coefficient".to_string(),
        ));
    }
    let monic: Vec<f64> = c.iter().map(|x| x / a0).collect();
    if n == 1 {
        return Ok(vec![Complex::new(-monic[1], 0.0)]);
    }
    // Companion matrix for z^n + a1 z^{n-1} + … + an (monic descending).
    // Last row = [-an, -a_{n-1}, …, -a1].
    let mut comp: CMatrix = Array2::zeros((n, n));
    for i in 0..n - 1 {
        comp[[i, i + 1]] = Complex::new(1.0, 0.0);
    }
    for j in 0..n {
        comp[[n - 1, j]] = Complex::new(-monic[n - j], 0.0);
    }
    dense_eig::eigenvalues(&comp)
        .map_err(|e| ScriptError::runtime(format!("c2d: roots failed: {e}")))
}

fn roots_to_monic_poly(roots: &[C64]) -> Vec<f64> {
    // Start with 1; multiply by (z − r) for each root; keep real coefficients.
    let mut poly = vec![Complex::new(1.0, 0.0)];
    for &r in roots {
        // poly ← poly * [1, −r]
        let mut next = vec![Complex::new(0.0, 0.0); poly.len() + 1];
        for (i, &c) in poly.iter().enumerate() {
            next[i] += c;
            next[i + 1] += c * (-r);
        }
        poly = next;
    }
    poly.iter().map(|c| c.re).collect()
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn zoh_double_integrator_closed_form() {
        // A = [0 1; 0 0], B = [0; 1], C = [1 0], D = 0, Ts = 0.1
        let a = Array2::from_shape_vec(
            (2, 2),
            vec![
                Complex::new(0.0, 0.0),
                Complex::new(1.0, 0.0),
                Complex::new(0.0, 0.0),
                Complex::new(0.0, 0.0),
            ],
        )
        .unwrap();
        let b = Array2::from_shape_vec(
            (2, 1),
            vec![Complex::new(0.0, 0.0), Complex::new(1.0, 0.0)],
        )
        .unwrap();
        let c = Array2::from_shape_vec(
            (1, 2),
            vec![Complex::new(1.0, 0.0), Complex::new(0.0, 0.0)],
        )
        .unwrap();
        let d = Array2::from_elem((1, 1), Complex::new(0.0, 0.0));
        let ts = 0.1;
        let (ad, bd, cd, dd) = c2d_zoh(&a, &b, &c, &d, ts).unwrap();
        assert!((ad[[0, 0]].re - 1.0).abs() < 1e-12);
        assert!((ad[[0, 1]].re - ts).abs() < 1e-12);
        assert!(ad[[1, 0]].re.abs() < 1e-12);
        assert!((ad[[1, 1]].re - 1.0).abs() < 1e-12);
        assert!((bd[[0, 0]].re - ts * ts / 2.0).abs() < 1e-12);
        assert!((bd[[1, 0]].re - ts).abs() < 1e-12);
        assert!((cd[[0, 0]].re - 1.0).abs() < 1e-12);
        assert!(dd[[0, 0]].re.abs() < 1e-12);
    }

    #[test]
    fn zoh_first_order_lag() {
        // A = -a, B = a, C = 1, D = 0
        let a_c = 2.0;
        let ts = 0.1;
        let a = Array2::from_elem((1, 1), Complex::new(-a_c, 0.0));
        let b = Array2::from_elem((1, 1), Complex::new(a_c, 0.0));
        let c = Array2::from_elem((1, 1), Complex::new(1.0, 0.0));
        let d = Array2::from_elem((1, 1), Complex::new(0.0, 0.0));
        let (ad, bd, _, _) = c2d_zoh(&a, &b, &c, &d, ts).unwrap();
        let expect_ad = (-a_c * ts).exp();
        let expect_bd = 1.0 - expect_ad;
        assert!((ad[[0, 0]].re - expect_ad).abs() < 1e-12);
        assert!((bd[[0, 0]].re - expect_bd).abs() < 1e-12);
    }

    #[test]
    fn logm_rejects_negative_real_eigenvalue() {
        let a = Array2::from_elem((1, 1), Complex::new(-0.5, 0.0));
        let err = matrix_logm(&a).unwrap_err();
        assert!(err.contains("negative real"), "{err}");
    }
}
