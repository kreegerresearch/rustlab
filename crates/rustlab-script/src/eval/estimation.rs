//! Script wrappers for linear KF / EKF step functions and Madgwick / Mahony AHRS.
//!
//! Design notes:
//! - `kf_predict` / `kf_update` are discrete-time textbook steps (not MATLAB
//!   System objects). They take plain matrices so scripts can run one sample
//!   at a time on a biped IMU loop.
//! - `ekf_predict` / `ekf_update` take function handles (or lambdas) for `f` /
//!   `h`, plus analytic Jacobians `F` / `H`. Pass `[]` for a Jacobian to use
//!   central finite differences (relative step `1e-6 · max(1, |xᵢ|)`). This is
//!   intentionally lighter than MATLAB `trackingEKF` objects, which carry
//!   measurement models, gating, and multi-object bookkeeping we do not need.
//! - `madgwick` / `mahony` return `[w x y z]` quaternions; gyro is rad/s.

use super::builtins::to_cmatrix_arg;
use super::value::Value;
use super::Evaluator;
use crate::error::ScriptError;
use ndarray::{Array1, Array2};
use num_complex::Complex;
use rustlab_core::estimation::{
    kf_predict as core_kf_predict, kf_update as core_kf_update, madgwick_update, mahony_update,
    MahonyState, Quat,
};
use rustlab_core::CMatrix;

const NUM_JAC_REL: f64 = 1e-6;

// ─── Linear KF (registry builtins) ───────────────────────────────────────────

/// `[x_pred, P_pred] = kf_predict(x, P, A, Q)` or
/// `[x_pred, P_pred] = kf_predict(x, P, A, B, u, Q)`.
pub fn builtin_kf_predict(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("kf_predict", &args, 4, 6)?;
    let x = to_real_col("kf_predict", "x", &args[0])?;
    let p = to_real_mat("kf_predict", "P", &args[1])?;
    let a = to_real_mat("kf_predict", "A", &args[2])?;
    let (q, b, u) = match args.len() {
        4 => (to_real_mat("kf_predict", "Q", &args[3])?, None, None),
        6 => (
            to_real_mat("kf_predict", "Q", &args[5])?,
            Some(to_real_mat("kf_predict", "B", &args[3])?),
            Some(to_real_col("kf_predict", "u", &args[4])?),
        ),
        _ => {
            return Err(ScriptError::runtime(
                "kf_predict: use kf_predict(x, P, A, Q) or kf_predict(x, P, A, B, u, Q)".into(),
            ))
        }
    };
    let out = core_kf_predict(&x, &p, &a, &q, b.as_ref(), u.as_ref())
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(Value::Tuple(vec![
        real_col_value(&out.x),
        real_mat_value(&out.p),
    ]))
}

/// `[x, P, K] = kf_update(x, P, y, C, R)` or with `"joseph"`.
pub fn builtin_kf_update(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("kf_update", &args, 5, 6)?;
    let x = to_real_col("kf_update", "x", &args[0])?;
    let p = to_real_mat("kf_update", "P", &args[1])?;
    let y = to_real_col("kf_update", "y", &args[2])?;
    let c = to_real_mat("kf_update", "C", &args[3])?;
    let r = to_real_mat("kf_update", "R", &args[4])?;
    let joseph = if args.len() == 6 {
        match &args[5] {
            Value::Str(s) if s.eq_ignore_ascii_case("joseph") => true,
            Value::Bool(b) => *b,
            other => {
                return Err(ScriptError::type_err(format!(
                    "kf_update: optional 6th argument must be \"joseph\" or a bool, got {}",
                    other.type_name()
                )))
            }
        }
    } else {
        false
    };
    let out = core_kf_update(&x, &p, &y, &c, &r, joseph)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(Value::Tuple(vec![
        real_col_value(&out.x),
        real_mat_value(&out.p),
        real_mat_value(&out.k),
    ]))
}

/// `q = madgwick(q, gyro, accel, beta, dt)` or with `mag` before `beta`.
pub fn builtin_madgwick(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("madgwick", &args, 5, 6)?;
    let q = to_quat("madgwick", &args[0])?;
    let gyro = to_vec3("madgwick", "gyro", &args[1])?;
    let accel = to_vec3("madgwick", "accel", &args[2])?;
    let (mag, beta, dt) = if args.len() == 5 {
        (
            None,
            to_pos_scalar("madgwick", "beta", &args[3], true)?,
            to_pos_scalar("madgwick", "dt", &args[4], false)?,
        )
    } else {
        (
            Some(to_vec3("madgwick", "mag", &args[3])?),
            to_pos_scalar("madgwick", "beta", &args[4], true)?,
            to_pos_scalar("madgwick", "dt", &args[5], false)?,
        )
    };
    let q_out = madgwick_update(q, gyro, accel, mag, beta, dt)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(quat_value(q_out))
}

/// `[q, eInt] = mahony(q, gyro, accel, kp, ki, dt [, eInt])` or with `mag`.
pub fn builtin_mahony(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("mahony", &args, 6, 8)?;
    let q = to_quat("mahony", &args[0])?;
    let gyro = to_vec3("mahony", "gyro", &args[1])?;
    let accel = to_vec3("mahony", "accel", &args[2])?;

    // Forms:
    //   mahony(q, gyro, accel, kp, ki, dt)
    //   mahony(q, gyro, accel, kp, ki, dt, eInt)
    //   mahony(q, gyro, accel, mag, kp, ki, dt)
    //   mahony(q, gyro, accel, mag, kp, ki, dt, eInt)
    let (mag, kp, ki, dt, integ) = match args.len() {
        6 => (
            None,
            to_pos_scalar("mahony", "kp", &args[3], true)?,
            to_pos_scalar("mahony", "ki", &args[4], true)?,
            to_pos_scalar("mahony", "dt", &args[5], false)?,
            MahonyState::ZERO,
        ),
        7 => {
            // Either trailing eInt (no mag) or mag + (kp,ki,dt)
            if is_vec3_like(&args[6]) && is_scalar_like(&args[3]) {
                (
                    None,
                    to_pos_scalar("mahony", "kp", &args[3], true)?,
                    to_pos_scalar("mahony", "ki", &args[4], true)?,
                    to_pos_scalar("mahony", "dt", &args[5], false)?,
                    to_mahony_state(&args[6])?,
                )
            } else {
                (
                    Some(to_vec3("mahony", "mag", &args[3])?),
                    to_pos_scalar("mahony", "kp", &args[4], true)?,
                    to_pos_scalar("mahony", "ki", &args[5], true)?,
                    to_pos_scalar("mahony", "dt", &args[6], false)?,
                    MahonyState::ZERO,
                )
            }
        }
        8 => (
            Some(to_vec3("mahony", "mag", &args[3])?),
            to_pos_scalar("mahony", "kp", &args[4], true)?,
            to_pos_scalar("mahony", "ki", &args[5], true)?,
            to_pos_scalar("mahony", "dt", &args[6], false)?,
            to_mahony_state(&args[7])?,
        ),
        _ => unreachable!(),
    };

    let (q_out, integ_out) = mahony_update(q, gyro, accel, mag, kp, ki, dt, integ)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    if nargout <= 1 {
        Ok(quat_value(q_out))
    } else {
        Ok(Value::Tuple(vec![
            quat_value(q_out),
            real_row_or_col3(integ_out.as_array()),
        ]))
    }
}

// ─── EKF (evaluator methods — callables) ─────────────────────────────────────

impl Evaluator {
    /// `[x_pred, P_pred] = ekf_predict(x, P, f, F, Q)` or with `u`:
    /// `ekf_predict(x, P, f, F, u, Q)`. `F = []` → numerical Jacobian of `f`.
    pub fn eval_ekf_predict(&mut self, args: Vec<Value>) -> Result<Value, ScriptError> {
        check_args_range("ekf_predict", &args, 5, 6)?;
        let x = to_real_col("ekf_predict", "x", &args[0])?;
        let p = to_real_mat("ekf_predict", "P", &args[1])?;
        let f = require_callable("ekf_predict", "f", &args[2])?;
        let f_jac = optional_jacobian("ekf_predict", "F", &args[3], x.len(), x.len())?;
        let (u, q) = if args.len() == 5 {
            (None, to_real_mat("ekf_predict", "Q", &args[4])?)
        } else {
            (
                Some(args[4].clone()),
                to_real_mat("ekf_predict", "Q", &args[5])?,
            )
        };

        let x_pred = self.call_process(&f, &x, u.as_ref())?;
        if x_pred.len() != x.len() {
            return Err(ScriptError::runtime(format!(
                "ekf_predict: f returned length {}, expected {}",
                x_pred.len(),
                x.len()
            )));
        }
        let ff = match f_jac {
            Some(m) => m,
            None => self.numerical_jacobian_process(&f, &x, u.as_ref())?,
        };
        // Covariance only: x⁻ already comes from f(x[, u]).
        if ff.nrows() != x.len() || ff.ncols() != x.len() {
            return Err(ScriptError::runtime(format!(
                "ekf_predict: F must be {0}×{0}, got {1}×{2}",
                x.len(),
                ff.nrows(),
                ff.ncols()
            )));
        }
        if q.nrows() != x.len() || q.ncols() != x.len() {
            return Err(ScriptError::runtime(format!(
                "ekf_predict: Q must be {0}×{0}, got {1}×{2}",
                x.len(),
                q.nrows(),
                q.ncols()
            )));
        }
        let fp = ff.dot(&p);
        let p_pred = fp.dot(&ff.t().to_owned()) + q;
        let p_sym = symmetrize_real(&p_pred);
        Ok(Value::Tuple(vec![
            real_col_value(&x_pred),
            real_mat_value(&p_sym),
        ]))
    }

    /// `[x, P, K] = ekf_update(x, P, y, h, H, R)`. `H = []` → numerical Jacobian.
    pub fn eval_ekf_update(&mut self, args: Vec<Value>) -> Result<Value, ScriptError> {
        check_args_range("ekf_update", &args, 6, 6)?;
        let x = to_real_col("ekf_update", "x", &args[0])?;
        let p = to_real_mat("ekf_update", "P", &args[1])?;
        let y = to_real_col("ekf_update", "y", &args[2])?;
        let h = require_callable("ekf_update", "h", &args[3])?;
        let h_jac = optional_jacobian("ekf_update", "H", &args[4], y.len(), x.len())?;
        let r = to_real_mat("ekf_update", "R", &args[5])?;

        let y_hat = self.call_measure(&h, &x)?;
        if y_hat.len() != y.len() {
            return Err(ScriptError::runtime(format!(
                "ekf_update: h returned length {}, expected {}",
                y_hat.len(),
                y.len()
            )));
        }
        let hh = match h_jac {
            Some(m) => m,
            None => self.numerical_jacobian_measure(&h, &x, y.len())?,
        };

        // Standard EKF update with innovation y − h(x)
        let n = x.len();
        let m = y.len();
        if hh.nrows() != m || hh.ncols() != n {
            return Err(ScriptError::runtime(format!(
                "ekf_update: H must be {m}×{n}, got {}×{}",
                hh.nrows(),
                hh.ncols()
            )));
        }
        let innov = &y - &y_hat;
        // Reuse linear update algebra with C = H, but innovation already known:
        // build a fake y_lin = H x + innov so (y_lin − H x) = innov.
        let y_lin = hh.dot(&x) + innov;
        let out = core_kf_update(&x, &p, &y_lin, &hh, &r, false)
            .map_err(|e| ScriptError::runtime(format!("ekf_update: {e}")))?;
        Ok(Value::Tuple(vec![
            real_col_value(&out.x),
            real_mat_value(&out.p),
            real_mat_value(&out.k),
        ]))
    }

    fn call_process(
        &mut self,
        f: &Value,
        x: &Array1<f64>,
        u: Option<&Value>,
    ) -> Result<Array1<f64>, ScriptError> {
        let x_arg = real_col_value(x);
        let out = match u {
            None => self.call_callable(f.clone(), vec![x_arg])?,
            Some(uv) => self.call_callable(f.clone(), vec![x_arg, uv.clone()])?,
        };
        to_real_col("ekf_predict", "f(...)", &out)
    }

    fn call_measure(&mut self, h: &Value, x: &Array1<f64>) -> Result<Array1<f64>, ScriptError> {
        let out = self.call_callable(h.clone(), vec![real_col_value(x)])?;
        to_real_col("ekf_update", "h(...)", &out)
    }

    fn numerical_jacobian_process(
        &mut self,
        f: &Value,
        x: &Array1<f64>,
        u: Option<&Value>,
    ) -> Result<Array2<f64>, ScriptError> {
        let n = x.len();
        let f0 = self.call_process(f, x, u)?;
        let mut j = Array2::<f64>::zeros((n, n));
        for i in 0..n {
            let eps = NUM_JAC_REL * (1.0_f64.max(x[i].abs()));
            let mut xp = x.clone();
            let mut xm = x.clone();
            xp[i] += eps;
            xm[i] -= eps;
            let fp = self.call_process(f, &xp, u)?;
            let fm = self.call_process(f, &xm, u)?;
            for r in 0..n {
                j[[r, i]] = (fp[r] - fm[r]) / (2.0 * eps);
            }
        }
        let _ = f0;
        Ok(j)
    }

    fn numerical_jacobian_measure(
        &mut self,
        h: &Value,
        x: &Array1<f64>,
        m: usize,
    ) -> Result<Array2<f64>, ScriptError> {
        let n = x.len();
        let mut j = Array2::<f64>::zeros((m, n));
        for i in 0..n {
            let eps = NUM_JAC_REL * (1.0_f64.max(x[i].abs()));
            let mut xp = x.clone();
            let mut xm = x.clone();
            xp[i] += eps;
            xm[i] -= eps;
            let hp = self.call_measure(h, &xp)?;
            let hm = self.call_measure(h, &xm)?;
            if hp.len() != m || hm.len() != m {
                return Err(ScriptError::runtime(
                    "ekf_update: numerical Jacobian: h changed output length".into(),
                ));
            }
            for r in 0..m {
                j[[r, i]] = (hp[r] - hm[r]) / (2.0 * eps);
            }
        }
        Ok(j)
    }
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn require_callable(fn_name: &str, label: &str, v: &Value) -> Result<Value, ScriptError> {
    match v {
        Value::Lambda { .. } | Value::FuncHandle(_) => Ok(v.clone()),
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: {label} must be a lambda or function handle, got {}",
            other.type_name()
        ))),
    }
}

fn optional_jacobian(
    fn_name: &str,
    label: &str,
    v: &Value,
    rows: usize,
    cols: usize,
) -> Result<Option<Array2<f64>>, ScriptError> {
    match v {
        Value::None | Value::All => Ok(None),
        Value::Matrix(m) if m.nrows() == 0 || m.ncols() == 0 => Ok(None),
        Value::Vector(vv) if vv.is_empty() => Ok(None),
        Value::Matrix(_) | Value::Vector(_) | Value::Scalar(_) => {
            let m = to_real_mat(fn_name, label, v)?;
            if m.nrows() != rows || m.ncols() != cols {
                return Err(ScriptError::runtime(format!(
                    "{fn_name}: {label} must be {rows}×{cols}, got {}×{}",
                    m.nrows(),
                    m.ncols()
                )));
            }
            Ok(Some(m))
        }
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: {label} must be a matrix or [] for numerical Jacobian, got {}",
            other.type_name()
        ))),
    }
}

fn to_real_col(fn_name: &str, label: &str, v: &Value) -> Result<Array1<f64>, ScriptError> {
    match v {
        Value::Scalar(s) => {
            if !s.is_finite() {
                return Err(ScriptError::runtime(format!(
                    "{fn_name}: {label} must be finite"
                )));
            }
            Ok(Array1::from_vec(vec![*s]))
        }
        Value::Complex(c) => {
            if c.im != 0.0 {
                return Err(ScriptError::runtime(format!(
                    "{fn_name}: {label} must be real"
                )));
            }
            Ok(Array1::from_vec(vec![c.re]))
        }
        Value::Vector(vv) => {
            let mut out = Vec::with_capacity(vv.len());
            for z in vv.iter() {
                if z.im != 0.0 || !z.re.is_finite() {
                    return Err(ScriptError::runtime(format!(
                        "{fn_name}: {label} must be real and finite"
                    )));
                }
                out.push(z.re);
            }
            Ok(Array1::from_vec(out))
        }
        Value::Matrix(m) => {
            if m.ncols() == 1 {
                let mut out = Vec::with_capacity(m.nrows());
                for i in 0..m.nrows() {
                    let z = m[[i, 0]];
                    if z.im != 0.0 || !z.re.is_finite() {
                        return Err(ScriptError::runtime(format!(
                            "{fn_name}: {label} must be real and finite"
                        )));
                    }
                    out.push(z.re);
                }
                Ok(Array1::from_vec(out))
            } else if m.nrows() == 1 {
                let mut out = Vec::with_capacity(m.ncols());
                for j in 0..m.ncols() {
                    let z = m[[0, j]];
                    if z.im != 0.0 || !z.re.is_finite() {
                        return Err(ScriptError::runtime(format!(
                            "{fn_name}: {label} must be real and finite"
                        )));
                    }
                    out.push(z.re);
                }
                Ok(Array1::from_vec(out))
            } else {
                Err(ScriptError::type_err(format!(
                    "{fn_name}: {label} must be a vector, got {}×{}",
                    m.nrows(),
                    m.ncols()
                )))
            }
        }
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: {label} must be a real vector, got {}",
            other.type_name()
        ))),
    }
}

fn to_real_mat(fn_name: &str, label: &str, v: &Value) -> Result<Array2<f64>, ScriptError> {
    let m: CMatrix = to_cmatrix_arg(v, fn_name, label)?;
    let mut out = Array2::<f64>::zeros((m.nrows(), m.ncols()));
    for i in 0..m.nrows() {
        for j in 0..m.ncols() {
            let z = m[[i, j]];
            if z.im != 0.0 || !z.re.is_finite() {
                return Err(ScriptError::runtime(format!(
                    "{fn_name}: {label} must be real and finite"
                )));
            }
            out[[i, j]] = z.re;
        }
    }
    Ok(out)
}

fn real_col_value(x: &Array1<f64>) -> Value {
    if x.len() == 1 {
        return Value::Scalar(x[0]);
    }
    let m = Array2::from_shape_fn((x.len(), 1), |(i, _)| Complex::new(x[i], 0.0));
    Value::Matrix(m.into())
}

fn real_mat_value(p: &Array2<f64>) -> Value {
    let m = Array2::from_shape_fn((p.nrows(), p.ncols()), |(i, j)| Complex::new(p[[i, j]], 0.0));
    Value::Matrix(m.into())
}

fn symmetrize_real(p: &Array2<f64>) -> Array2<f64> {
    let n = p.nrows();
    let mut out = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            out[[i, j]] = 0.5 * (p[[i, j]] + p[[j, i]]);
        }
    }
    out
}

fn to_quat(fn_name: &str, v: &Value) -> Result<Quat, ScriptError> {
    let col = to_real_col(fn_name, "q", v)?;
    Quat::from_slice(col.as_slice().unwrap()).map_err(|e| ScriptError::runtime(e.to_string()))
}

fn quat_value(q: Quat) -> Value {
    let a = q.as_array();
    let m = Array2::from_shape_fn((4, 1), |(i, _)| Complex::new(a[i], 0.0));
    Value::Matrix(m.into())
}

fn to_vec3(fn_name: &str, label: &str, v: &Value) -> Result<[f64; 3], ScriptError> {
    let col = to_real_col(fn_name, label, v)?;
    if col.len() != 3 {
        return Err(ScriptError::runtime(format!(
            "{fn_name}: {label} must have 3 elements, got {}",
            col.len()
        )));
    }
    Ok([col[0], col[1], col[2]])
}

fn to_mahony_state(v: &Value) -> Result<MahonyState, ScriptError> {
    let col = to_real_col("mahony", "eInt", v)?;
    MahonyState::from_slice(col.as_slice().unwrap()).map_err(|e| ScriptError::runtime(e.to_string()))
}

fn real_row_or_col3(v: [f64; 3]) -> Value {
    let m = Array2::from_shape_fn((3, 1), |(i, _)| Complex::new(v[i], 0.0));
    Value::Matrix(m.into())
}

fn to_pos_scalar(
    fn_name: &str,
    label: &str,
    v: &Value,
    allow_zero: bool,
) -> Result<f64, ScriptError> {
    let s = match v {
        Value::Scalar(s) => *s,
        Value::Complex(c) if c.im == 0.0 => c.re,
        Value::Matrix(m) if m.nrows() == 1 && m.ncols() == 1 && m[[0, 0]].im == 0.0 => m[[0, 0]].re,
        other => {
            return Err(ScriptError::type_err(format!(
                "{fn_name}: {label} must be a real scalar, got {}",
                other.type_name()
            )))
        }
    };
    if !s.is_finite() {
        return Err(ScriptError::runtime(format!(
            "{fn_name}: {label} must be finite"
        )));
    }
    if allow_zero {
        if s < 0.0 {
            return Err(ScriptError::runtime(format!(
                "{fn_name}: {label} must be non-negative"
            )));
        }
    } else if !(s > 0.0) {
        return Err(ScriptError::runtime(format!(
            "{fn_name}: {label} must be positive"
        )));
    }
    Ok(s)
}

fn is_scalar_like(v: &Value) -> bool {
    match v {
        Value::Scalar(_) | Value::Complex(_) => true,
        Value::Matrix(m) => m.nrows() == 1 && m.ncols() == 1,
        _ => false,
    }
}

fn check_args_range(
    name: &str,
    args: &[Value],
    min: usize,
    max: usize,
) -> Result<(), ScriptError> {
    if args.len() < min || args.len() > max {
        return Err(ScriptError::runtime(format!(
            "{name}: expected {min}..={max} arguments, got {}",
            args.len()
        )));
    }
    Ok(())
}

fn is_vec3_like(v: &Value) -> bool {
    match v {
        Value::Vector(vv) => vv.len() == 3,
        Value::Matrix(m) => {
            (m.nrows() == 3 && m.ncols() == 1) || (m.nrows() == 1 && m.ncols() == 3)
        }
        _ => false,
    }
}
