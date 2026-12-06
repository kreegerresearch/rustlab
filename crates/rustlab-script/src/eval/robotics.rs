//! Script builtins for rotations, SE(3) transforms, and serial-chain FK/IK.
//!
//! Pure math lives in `rustlab_core::robotics`. `numjac` and `ikine_dls`
//! take lambdas / function handles, so they run on the evaluator (like `pcg`).

use super::Evaluator;
use super::value::Value;
use crate::error::ScriptError;
use ndarray::{Array1, Array2, Array3};
use rustlab_core::robotics::{self, Quat, Rotm, Tform};

fn err(msg: impl std::fmt::Display) -> ScriptError {
    ScriptError::runtime(msg.to_string())
}

fn type_err(msg: impl Into<String>) -> ScriptError {
    ScriptError::type_err(msg.into())
}

fn check_args(name: &str, args: &[Value], expected: usize) -> Result<(), ScriptError> {
    if args.len() != expected {
        Err(ScriptError::arg_count(
            name.to_string(),
            expected,
            args.len(),
        ))
    } else {
        Ok(())
    }
}

fn check_args_range(name: &str, args: &[Value], min: usize, max: usize) -> Result<(), ScriptError> {
    if args.len() < min || args.len() > max {
        Err(ScriptError::arg_count_range(
            name.to_string(),
            min,
            max,
            args.len(),
        ))
    } else {
        Ok(())
    }
}

fn is_callable(v: &Value) -> bool {
    matches!(v, Value::Lambda { .. } | Value::FuncHandle(_))
}

fn as_real_scalar(v: &Value, name: &str) -> Result<f64, ScriptError> {
    match v {
        Value::Scalar(x) => Ok(*x),
        Value::Complex(c) if c.im == 0.0 => Ok(c.re),
        Value::Vector(a) if a.len() == 1 && a[0].im == 0.0 => Ok(a[0].re),
        Value::Matrix(m) if m.len() == 1 && m[[0, 0]].im == 0.0 => Ok(m[[0, 0]].re),
        other => Err(type_err(format!(
            "{name}: expected a real scalar, got {}",
            other.type_name()
        ))),
    }
}

fn as_real_vec(v: &Value, name: &str) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Scalar(x) => Ok(vec![*x]),
        Value::Complex(c) if c.im == 0.0 => Ok(vec![c.re]),
        Value::Vector(a) => {
            if a.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected a real vector")));
            }
            Ok(a.iter().map(|z| z.re).collect())
        }
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            if m.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected a real vector")));
            }
            Ok(m.iter().map(|z| z.re).collect())
        }
        other => Err(type_err(format!(
            "{name}: expected a real vector, got {}",
            other.type_name()
        ))),
    }
}

fn as_real_matrix(v: &Value, name: &str) -> Result<Array2<f64>, ScriptError> {
    match v {
        Value::Matrix(m) => {
            if m.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected a real matrix")));
            }
            Ok(Array2::from_shape_fn((m.nrows(), m.ncols()), |(i, j)| {
                m[[i, j]].re
            }))
        }
        Value::Vector(a) => {
            if a.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected a real matrix")));
            }
            Ok(Array2::from_shape_fn((1, a.len()), |(_, j)| a[j].re))
        }
        other => Err(type_err(format!(
            "{name}: expected a real matrix, got {}",
            other.type_name()
        ))),
    }
}

fn value_row(data: &[f64]) -> Value {
    Value::real_matrix(Array2::from_shape_vec((1, data.len()), data.to_vec()).expect("row"))
}

fn value_col(data: &[f64]) -> Value {
    Value::real_matrix(Array2::from_shape_vec((data.len(), 1), data.to_vec()).expect("col"))
}

fn rotm_to_value(r: &Rotm) -> Value {
    Value::real_matrix(Array2::from_shape_fn((3, 3), |(i, j)| r[i][j]))
}

fn tform_to_value(t: &Tform) -> Value {
    Value::real_matrix(Array2::from_shape_fn((4, 4), |(i, j)| t[i][j]))
}

fn value_to_rotm(v: &Value, name: &str) -> Result<Rotm, ScriptError> {
    let m = as_real_matrix(v, name)?;
    if m.nrows() != 3 || m.ncols() != 3 {
        return Err(type_err(format!(
            "{name}: expected a 3×3 rotation matrix, got {}×{}",
            m.nrows(),
            m.ncols()
        )));
    }
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = m[[i, j]];
        }
    }
    Ok(r)
}

fn value_to_tform(v: &Value, name: &str) -> Result<Tform, ScriptError> {
    let m = as_real_matrix(v, name)?;
    if m.nrows() != 4 || m.ncols() != 4 {
        return Err(type_err(format!(
            "{name}: expected a 4×4 transform, got {}×{}",
            m.nrows(),
            m.ncols()
        )));
    }
    let mut t = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            t[i][j] = m[[i, j]];
        }
    }
    Ok(t)
}

fn value_to_quat(v: &Value, name: &str) -> Result<Quat, ScriptError> {
    let q = as_real_vec(v, name)?;
    if q.len() != 4 {
        return Err(type_err(format!(
            "{name}: quaternion must have 4 elements [w x y z], got {}",
            q.len()
        )));
    }
    Ok([q[0], q[1], q[2], q[3]])
}

fn value_to_trvec(v: &Value, name: &str) -> Result<[f64; 3], ScriptError> {
    let t = as_real_vec(v, name)?;
    if t.len() != 3 {
        return Err(type_err(format!(
            "{name}: translation must have 3 elements, got {}",
            t.len()
        )));
    }
    Ok([t[0], t[1], t[2]])
}

fn value_to_eul(v: &Value, name: &str) -> Result<[f64; 3], ScriptError> {
    let e = as_real_vec(v, name)?;
    if e.len() != 3 {
        return Err(type_err(format!(
            "{name}: Euler angles must have 3 elements, got {}",
            e.len()
        )));
    }
    Ok([e[0], e[1], e[2]])
}

fn sequence_arg(args: &[Value], idx: usize, default: &str) -> Result<String, ScriptError> {
    if args.len() > idx {
        args[idx]
            .to_str()
            .map_err(|e| type_err(format!("Euler sequence: {e}")))
    } else {
        Ok(default.to_string())
    }
}

fn map_wrap(name: &str, args: Vec<Value>, f: fn(f64) -> f64) -> Result<Value, ScriptError> {
    check_args(name, &args, 1)?;
    match &args[0] {
        Value::Scalar(x) => Ok(Value::Scalar(f(*x))),
        Value::Complex(c) if c.im == 0.0 => Ok(Value::Scalar(f(c.re))),
        Value::Vector(v) => {
            if v.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected real input")));
            }
            Ok(Value::real_vector(Array1::from_iter(
                v.iter().map(|z| f(z.re)),
            )))
        }
        Value::Matrix(m) => {
            if m.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected real input")));
            }
            Ok(Value::real_matrix(Array2::from_shape_fn(
                (m.nrows(), m.ncols()),
                |(i, j)| f(m[[i, j]].re),
            )))
        }
        other => Err(type_err(format!(
            "{name}: expected real array, got {}",
            other.type_name()
        ))),
    }
}

fn intermediates_to_tensor3(ts: &[Tform]) -> Value {
    // Tensor3 layout is (ny, nx, nz); each 4×4 is one page → shape (4, 4, n).
    let n = ts.len();
    let arr = Array3::from_shape_fn((4, 4, n), |(i, j, k)| ts[k][i][j]);
    Value::real_tensor3(arr)
}

// ─── Registry builtins ──────────────────────────────────────────────────────

pub(crate) fn builtin_wrap_to_pi(args: Vec<Value>) -> Result<Value, ScriptError> {
    map_wrap("wrapToPi", args, robotics::wrap_to_pi)
}
pub(crate) fn builtin_wrap_to_2pi(args: Vec<Value>) -> Result<Value, ScriptError> {
    map_wrap("wrapTo2Pi", args, robotics::wrap_to_2pi)
}
pub(crate) fn builtin_wrap_to_180(args: Vec<Value>) -> Result<Value, ScriptError> {
    map_wrap("wrapTo180", args, robotics::wrap_to_180)
}
pub(crate) fn builtin_wrap_to_360(args: Vec<Value>) -> Result<Value, ScriptError> {
    map_wrap("wrapTo360", args, robotics::wrap_to_360)
}

pub(crate) fn builtin_rotx(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rotx", &args, 1)?;
    Ok(rotm_to_value(&robotics::rotx(as_real_scalar(
        &args[0], "rotx",
    )?)))
}
pub(crate) fn builtin_roty(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("roty", &args, 1)?;
    Ok(rotm_to_value(&robotics::roty(as_real_scalar(
        &args[0], "roty",
    )?)))
}
pub(crate) fn builtin_rotz(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rotz", &args, 1)?;
    Ok(rotm_to_value(&robotics::rotz(as_real_scalar(
        &args[0], "rotz",
    )?)))
}

pub(crate) fn builtin_quaternion(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("quaternion", &args, 1, 4)?;
    let q = if args.len() == 1 {
        value_to_quat(&args[0], "quaternion")?
    } else if args.len() == 4 {
        [
            as_real_scalar(&args[0], "quaternion")?,
            as_real_scalar(&args[1], "quaternion")?,
            as_real_scalar(&args[2], "quaternion")?,
            as_real_scalar(&args[3], "quaternion")?,
        ]
    } else {
        return Err(type_err(
            "quaternion: use quaternion([w x y z]) or quaternion(w, x, y, z)",
        ));
    };
    Ok(value_row(&q))
}

pub(crate) fn builtin_quatnormalize(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quatnormalize", &args, 1)?;
    let q = robotics::quat_normalize(value_to_quat(&args[0], "quatnormalize")?).map_err(err)?;
    Ok(value_row(&q))
}

pub(crate) fn builtin_quatconj(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quatconj", &args, 1)?;
    let q = robotics::quat_conj(value_to_quat(&args[0], "quatconj")?);
    Ok(value_row(&q))
}

pub(crate) fn builtin_quatmultiply(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quatmultiply", &args, 2)?;
    let q = value_to_quat(&args[0], "quatmultiply")?;
    let r = value_to_quat(&args[1], "quatmultiply")?;
    Ok(value_row(&robotics::quat_multiply(q, r)))
}

pub(crate) fn builtin_quatrotate(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quatrotate", &args, 2)?;
    let q = value_to_quat(&args[0], "quatrotate")?;
    let m = as_real_matrix(&args[1], "quatrotate")?;
    if m.ncols() != 3 {
        return Err(type_err(
            "quatrotate: vector argument must be 1×3 or m×3 (Aerospace convention)",
        ));
    }
    let mut out = Array2::zeros((m.nrows(), 3));
    for i in 0..m.nrows() {
        let v = robotics::quat_rotate(q, [m[[i, 0]], m[[i, 1]], m[[i, 2]]]).map_err(err)?;
        out[[i, 0]] = v[0];
        out[[i, 1]] = v[1];
        out[[i, 2]] = v[2];
    }
    Ok(Value::real_matrix(out))
}

pub(crate) fn builtin_quat2rotm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quat2rotm", &args, 1)?;
    Ok(rotm_to_value(&robotics::quat2rotm(value_to_quat(
        &args[0],
        "quat2rotm",
    )?)))
}

pub(crate) fn builtin_rotm2quat(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rotm2quat", &args, 1)?;
    let q = robotics::rotm2quat(&value_to_rotm(&args[0], "rotm2quat")?);
    Ok(value_row(&q))
}

pub(crate) fn builtin_eul2quat(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("eul2quat", &args, 1, 2)?;
    let e = value_to_eul(&args[0], "eul2quat")?;
    let seq = sequence_arg(&args, 1, "ZYX")?;
    let q = robotics::eul2quat(e, &seq).map_err(err)?;
    Ok(value_row(&q))
}

pub(crate) fn builtin_quat2eul(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("quat2eul", &args, 1, 2)?;
    let q = value_to_quat(&args[0], "quat2eul")?;
    let seq = sequence_arg(&args, 1, "ZYX")?;
    let e = robotics::quat2eul(q, &seq).map_err(err)?;
    Ok(value_row(&e))
}

pub(crate) fn builtin_eul2rotm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("eul2rotm", &args, 1, 2)?;
    let e = value_to_eul(&args[0], "eul2rotm")?;
    let seq = sequence_arg(&args, 1, "ZYX")?;
    Ok(rotm_to_value(&robotics::eul2rotm(e, &seq).map_err(err)?))
}

pub(crate) fn builtin_rotm2eul(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("rotm2eul", &args, 1, 2)?;
    let r = value_to_rotm(&args[0], "rotm2eul")?;
    let seq = sequence_arg(&args, 1, "ZYX")?;
    let e = robotics::rotm2eul(&r, &seq).map_err(err)?;
    Ok(value_row(&e))
}

pub(crate) fn builtin_slerp(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("slerp", &args, 3)?;
    let q1 = value_to_quat(&args[0], "slerp")?;
    let q2 = value_to_quat(&args[1], "slerp")?;
    let t = as_real_scalar(&args[2], "slerp")?;
    if !(0.0..=1.0).contains(&t) {
        return Err(err("slerp: interpolation coefficient T must be in [0, 1]"));
    }
    Ok(value_row(&robotics::slerp(q1, q2, t).map_err(err)?))
}

pub(crate) fn builtin_trvec2tform(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("trvec2tform", &args, 1)?;
    Ok(tform_to_value(&robotics::trvec2tform(value_to_trvec(
        &args[0],
        "trvec2tform",
    )?)))
}

pub(crate) fn builtin_tform2trvec(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("tform2trvec", &args, 1)?;
    let t = value_to_tform(&args[0], "tform2trvec")?;
    let p = robotics::tform2trvec(&t).map_err(err)?;
    Ok(value_row(&p))
}

pub(crate) fn builtin_rotm2tform(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rotm2tform", &args, 1)?;
    Ok(tform_to_value(&robotics::rotm2tform(&value_to_rotm(
        &args[0],
        "rotm2tform",
    )?)))
}

pub(crate) fn builtin_tform2rotm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("tform2rotm", &args, 1)?;
    Ok(rotm_to_value(
        &robotics::tform2rotm(&value_to_tform(&args[0], "tform2rotm")?).map_err(err)?,
    ))
}

pub(crate) fn builtin_tformmul(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("tformmul", &args, 2, 16)?;
    let mut acc = value_to_tform(&args[0], "tformmul")?;
    for a in args.iter().skip(1) {
        acc = robotics::tform_mul(&acc, &value_to_tform(a, "tformmul")?);
    }
    Ok(tform_to_value(&acc))
}

pub(crate) fn builtin_tforminv(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("tforminv", &args, 1)?;
    Ok(tform_to_value(
        &robotics::tform_inv(&value_to_tform(&args[0], "tforminv")?).map_err(err)?,
    ))
}

fn parse_dh_table(v: &Value) -> Result<Vec<[f64; 4]>, ScriptError> {
    let m = as_real_matrix(v, "fkine_dh")?;
    if m.ncols() != 4 {
        return Err(type_err(format!(
            "fkine_dh: DH table must be n×4 [a alpha d theta], got {}×{}",
            m.nrows(),
            m.ncols()
        )));
    }
    let mut rows = Vec::with_capacity(m.nrows());
    for i in 0..m.nrows() {
        rows.push([m[[i, 0]], m[[i, 1]], m[[i, 2]], m[[i, 3]]]);
    }
    Ok(rows)
}

fn parse_nx3(v: &Value, name: &str) -> Result<Vec<[f64; 3]>, ScriptError> {
    let m = as_real_matrix(v, name)?;
    if m.ncols() != 3 {
        return Err(type_err(format!(
            "{name}: expected n×3 matrix, got {}×{}",
            m.nrows(),
            m.ncols()
        )));
    }
    let mut rows = Vec::with_capacity(m.nrows());
    for i in 0..m.nrows() {
        rows.push([m[[i, 0]], m[[i, 1]], m[[i, 2]]]);
    }
    Ok(rows)
}

pub(crate) fn builtin_fkine_dh(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("fkine_dh", &args, 2)?;
    let dh = parse_dh_table(&args[0])?;
    let q = as_real_vec(&args[1], "fkine_dh")?;
    let (tee, mid) = robotics::fkine_dh(&dh, &q).map_err(err)?;
    if nargout >= 2 {
        Ok(Value::Tuple(vec![
            tform_to_value(&tee),
            intermediates_to_tensor3(&mid),
        ]))
    } else {
        Ok(tform_to_value(&tee))
    }
}

pub(crate) fn builtin_fkine_joints(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("fkine_joints", &args, 3)?;
    let axes = parse_nx3(&args[0], "fkine_joints")?;
    let offsets = parse_nx3(&args[1], "fkine_joints")?;
    let q = as_real_vec(&args[2], "fkine_joints")?;
    let (tee, mid) = robotics::fkine_joints(&axes, &offsets, &q).map_err(err)?;
    if nargout >= 2 {
        Ok(Value::Tuple(vec![
            tform_to_value(&tee),
            intermediates_to_tensor3(&mid),
        ]))
    } else {
        Ok(tform_to_value(&tee))
    }
}

/// Placeholder so the name is a registered builtin; the evaluator intercepts.
pub(crate) fn builtin_numjac_unreachable(_args: Vec<Value>) -> Result<Value, ScriptError> {
    Err(err("numjac: internal error — evaluator dispatch missed"))
}

pub(crate) fn builtin_ikine_dls_unreachable(
    _args: Vec<Value>,
    _nargout: usize,
) -> Result<Value, ScriptError> {
    Err(err("ikine_dls: internal error — evaluator dispatch missed"))
}

fn value_to_flat_reals(v: &Value, name: &str) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Scalar(x) => Ok(vec![*x]),
        Value::Complex(c) if c.im == 0.0 => Ok(vec![c.re]),
        Value::Vector(a) => {
            if a.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected real output")));
            }
            Ok(a.iter().map(|z| z.re).collect())
        }
        Value::Matrix(m) => {
            if m.iter().any(|z| z.im != 0.0) {
                return Err(type_err(format!("{name}: expected real output")));
            }
            // Column-major flatten so a 4×4 tform becomes 16 elements stably.
            let mut out = Vec::with_capacity(m.len());
            for j in 0..m.ncols() {
                for i in 0..m.nrows() {
                    out.push(m[[i, j]].re);
                }
            }
            Ok(out)
        }
        other => Err(type_err(format!(
            "{name}: expected real vector/matrix, got {}",
            other.type_name()
        ))),
    }
}

impl Evaluator {
    /// `J = numjac(f, x)` / `numjac(f, x, step)` — central-difference Jacobian.
    pub(crate) fn eval_numjac(&mut self, args: Vec<Value>) -> Result<Value, ScriptError> {
        check_args_range("numjac", &args, 2, 3)?;
        if !is_callable(&args[0]) {
            return Err(type_err(
                "numjac: first argument must be a lambda or function handle",
            ));
        }
        let f = args[0].clone();
        let x = as_real_vec(&args[1], "numjac")?;
        let step = if args.len() >= 3 {
            as_real_scalar(&args[2], "numjac")?
        } else {
            1e-6
        };
        let j = robotics::numjac(
            |xv| {
                let arg = value_col(xv);
                let out = self
                    .call_callable(f.clone(), vec![arg])
                    .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?;
                value_to_flat_reals(&out, "numjac")
                    .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))
            },
            &x,
            step,
        )
        .map_err(err)?;
        let m = j.len();
        let n = if m == 0 { 0 } else { j[0].len() };
        let arr = Array2::from_shape_fn((m, n), |(i, c)| j[i][c]);
        Ok(Value::real_matrix(arr))
    }

    /// `[q, converged, iter] = ikine_dls(fk, target, q0, damping, …)`
    pub(crate) fn eval_ikine_dls(
        &mut self,
        args: Vec<Value>,
        nargout: usize,
    ) -> Result<Value, ScriptError> {
        check_args_range("ikine_dls", &args, 3, 7)?;
        if !is_callable(&args[0]) {
            return Err(type_err(
                "ikine_dls: first argument must be a lambda or function handle returning a pose/position vector",
            ));
        }
        let fk = args[0].clone();
        let target = as_real_vec(&args[1], "ikine_dls")?;
        let q0 = as_real_vec(&args[2], "ikine_dls")?;
        let damping = if args.len() >= 4 {
            as_real_scalar(&args[3], "ikine_dls")?
        } else {
            0.05
        };
        let tol = if args.len() >= 5 {
            as_real_scalar(&args[4], "ikine_dls")?
        } else {
            1e-8
        };
        let max_iter = if args.len() >= 6 {
            as_real_scalar(&args[5], "ikine_dls")? as usize
        } else {
            100
        };
        let jac_step = if args.len() >= 7 {
            as_real_scalar(&args[6], "ikine_dls")?
        } else {
            1e-6
        };

        let (q, ok, iters) = robotics::ikine_dls(
            |qv| {
                let arg = value_col(qv);
                let out = self
                    .call_callable(fk.clone(), vec![arg])
                    .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?;
                // Accept a 4×4 tform when the target is length 3 or 6 by
                // extracting position / pose error vs a packed target.
                match &out {
                    Value::Matrix(m) if m.nrows() == 4 && m.ncols() == 4 => {
                        let t = value_to_tform(&out, "ikine_dls").map_err(|e| {
                            rustlab_core::CoreError::InvalidParameter(e.to_string())
                        })?;
                        if target.len() == 3 {
                            Ok(robotics::tform2trvec(&t)
                                .map_err(|e| {
                                    rustlab_core::CoreError::InvalidParameter(e.to_string())
                                })?
                                .to_vec())
                        } else if target.len() == 6 {
                            // Target = [x y z wx wy wz]. Orientation is the
                            // rotation-vector of R relative to identity (so
                            // [x y z 0 0 0] means "reach that point with
                            // R = I"). fk returns the same packing for the
                            // current pose so DLS drives the residual to 0.
                            let p = robotics::tform2trvec(&t).map_err(|e| {
                                rustlab_core::CoreError::InvalidParameter(e.to_string())
                            })?;
                            let id = robotics::eye4();
                            let e = robotics::pose_error(&t, &id).map_err(|e| {
                                rustlab_core::CoreError::InvalidParameter(e.to_string())
                            })?;
                            Ok(vec![p[0], p[1], p[2], e[3], e[4], e[5]])
                        } else if target.len() == 16 {
                            value_to_flat_reals(&out, "ikine_dls").map_err(|e| {
                                rustlab_core::CoreError::InvalidParameter(e.to_string())
                            })
                        } else {
                            Err(rustlab_core::CoreError::InvalidParameter(format!(
                                "ikine_dls: fk returned 4×4 but target length is {} (use 3, 6, or 16)",
                                target.len()
                            )))
                        }
                    }
                    _ => value_to_flat_reals(&out, "ikine_dls").map_err(|e| {
                        rustlab_core::CoreError::InvalidParameter(e.to_string())
                    }),
                }
            },
            &target,
            &q0,
            damping,
            tol,
            max_iter,
            jac_step,
        )
        .map_err(err)?;

        let qv = value_col(&q);
        if nargout >= 3 {
            Ok(Value::Tuple(vec![
                qv,
                Value::Bool(ok),
                Value::Scalar(iters as f64),
            ]))
        } else if nargout == 2 {
            Ok(Value::Tuple(vec![qv, Value::Bool(ok)]))
        } else {
            Ok(qv)
        }
    }
}
