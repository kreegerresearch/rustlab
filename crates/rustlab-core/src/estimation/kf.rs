//! Discrete-time linear Kalman filter predict / update steps.
//!
//! Predict (optional control):
//! ```text
//! x⁻ = A x + B u
//! P⁻ = A P A' + Q
//! ```
//!
//! Update:
//! ```text
//! K  = P⁻ C' (C P⁻ C' + R)⁻¹
//! x⁺ = x⁻ + K (y − C x⁻)
//! P⁺ = (I − K C) P⁻           (Joseph form when requested)
//! ```

use crate::error::CoreError;
use ndarray::{Array1, Array2};

/// Result of a predict step.
#[derive(Clone, Debug)]
pub struct KfPredict {
    pub x: Array1<f64>,
    pub p: Array2<f64>,
}

/// Result of an update step.
#[derive(Clone, Debug)]
pub struct KfUpdate {
    pub x: Array1<f64>,
    pub p: Array2<f64>,
    pub k: Array2<f64>,
}

/// `x_pred = A x + B u` (omit `b`/`u` for free response), `P_pred = A P A' + Q`.
pub fn kf_predict(
    x: &Array1<f64>,
    p: &Array2<f64>,
    a: &Array2<f64>,
    q: &Array2<f64>,
    b: Option<&Array2<f64>>,
    u: Option<&Array1<f64>>,
) -> Result<KfPredict, CoreError> {
    let n = x.len();
    check_square(a, n, "kf_predict", "A")?;
    check_square(p, n, "kf_predict", "P")?;
    check_square(q, n, "kf_predict", "Q")?;
    require_finite_vec(x, "kf_predict", "x")?;
    require_finite_mat(p, "kf_predict", "P")?;
    require_finite_mat(a, "kf_predict", "A")?;
    require_finite_mat(q, "kf_predict", "Q")?;

    let mut x_pred = a.dot(x);
    match (b, u) {
        (None, None) => {}
        (Some(bm), Some(um)) => {
            if bm.nrows() != n {
                return Err(CoreError::InvalidParameter(format!(
                    "kf_predict: B has {} rows but state length is {n}",
                    bm.nrows()
                )));
            }
            if bm.ncols() != um.len() {
                return Err(CoreError::InvalidParameter(format!(
                    "kf_predict: B has {} columns but u has length {}",
                    bm.ncols(),
                    um.len()
                )));
            }
            require_finite_mat(bm, "kf_predict", "B")?;
            require_finite_vec(um, "kf_predict", "u")?;
            x_pred = x_pred + bm.dot(um);
        }
        _ => {
            return Err(CoreError::InvalidParameter(
                "kf_predict: B and u must both be provided or both omitted".into(),
            ));
        }
    }

    let ap = a.dot(p);
    let p_pred = ap.dot(&a.t().to_owned()) + q;
    Ok(KfPredict {
        x: x_pred,
        p: symmetrize(&p_pred),
    })
}

/// Measurement update with optional Joseph covariance form.
///
/// Default `P⁺ = (I − K C) P⁻`. With `joseph = true`:
/// `P⁺ = (I−KC) P⁻ (I−KC)' + K R K'` (more numerically stable).
pub fn kf_update(
    x: &Array1<f64>,
    p: &Array2<f64>,
    y: &Array1<f64>,
    c: &Array2<f64>,
    r: &Array2<f64>,
    joseph: bool,
) -> Result<KfUpdate, CoreError> {
    let n = x.len();
    let m = y.len();
    check_square(p, n, "kf_update", "P")?;
    check_square(r, m, "kf_update", "R")?;
    if c.nrows() != m || c.ncols() != n {
        return Err(CoreError::InvalidParameter(format!(
            "kf_update: C must be {m}×{n}, got {}×{}",
            c.nrows(),
            c.ncols()
        )));
    }
    require_finite_vec(x, "kf_update", "x")?;
    require_finite_vec(y, "kf_update", "y")?;
    require_finite_mat(p, "kf_update", "P")?;
    require_finite_mat(c, "kf_update", "C")?;
    require_finite_mat(r, "kf_update", "R")?;

    // S = C P C' + R
    let cp = c.dot(p);
    let s = cp.dot(&c.t().to_owned()) + r;
    let s_inv = invert_spd(&s).map_err(|e| {
        CoreError::InvalidParameter(format!("kf_update: innovation covariance not invertible: {e}"))
    })?;

    // K = P C' S⁻¹
    let pct = p.dot(&c.t().to_owned());
    let k = pct.dot(&s_inv);

    // innovation = y − C x
    let innov = y - &c.dot(x);
    let x_upd = x + &k.dot(&innov);

    let kc = k.dot(c);
    let eye = Array2::<f64>::eye(n);
    let i_kc = &eye - &kc;
    let p_upd = if joseph {
        let term1 = i_kc.dot(p).dot(&i_kc.t().to_owned());
        let term2 = k.dot(r).dot(&k.t().to_owned());
        term1 + term2
    } else {
        i_kc.dot(p)
    };

    Ok(KfUpdate {
        x: x_upd,
        p: symmetrize(&p_upd),
        k,
    })
}

fn check_square(m: &Array2<f64>, n: usize, fn_name: &str, label: &str) -> Result<(), CoreError> {
    if m.nrows() != n || m.ncols() != n {
        return Err(CoreError::InvalidParameter(format!(
            "{fn_name}: {label} must be {n}×{n}, got {}×{}",
            m.nrows(),
            m.ncols()
        )));
    }
    Ok(())
}

fn require_finite_vec(v: &Array1<f64>, fn_name: &str, label: &str) -> Result<(), CoreError> {
    if v.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidParameter(format!(
            "{fn_name}: {label} must be finite"
        )));
    }
    Ok(())
}

fn require_finite_mat(m: &Array2<f64>, fn_name: &str, label: &str) -> Result<(), CoreError> {
    if m.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidParameter(format!(
            "{fn_name}: {label} must be finite"
        )));
    }
    Ok(())
}

fn symmetrize(p: &Array2<f64>) -> Array2<f64> {
    let n = p.nrows();
    let mut out = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            out[[i, j]] = 0.5 * (p[[i, j]] + p[[j, i]]);
        }
    }
    out
}

/// Invert a small dense SPD (or at least nonsingular) matrix via Gauss–Jordan.
fn invert_spd(a: &Array2<f64>) -> Result<Array2<f64>, String> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err("not square".into());
    }
    let mut m = Array2::<f64>::zeros((n, 2 * n));
    for i in 0..n {
        for j in 0..n {
            m[[i, j]] = a[[i, j]];
        }
        m[[i, n + i]] = 1.0;
    }
    for col in 0..n {
        let mut piv = col;
        let mut best = m[[col, col]].abs();
        for r in (col + 1)..n {
            let v = m[[r, col]].abs();
            if v > best {
                best = v;
                piv = r;
            }
        }
        if best < 1e-15 {
            return Err("singular".into());
        }
        if piv != col {
            for j in 0..(2 * n) {
                let tmp = m[[col, j]];
                m[[col, j]] = m[[piv, j]];
                m[[piv, j]] = tmp;
            }
        }
        let diag = m[[col, col]];
        for j in 0..(2 * n) {
            m[[col, j]] /= diag;
        }
        for r in 0..n {
            if r == col {
                continue;
            }
            let f = m[[r, col]];
            if f == 0.0 {
                continue;
            }
            for j in 0..(2 * n) {
                m[[r, j]] -= f * m[[col, j]];
            }
        }
    }
    let mut inv = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            inv[[i, j]] = m[[i, n + j]];
        }
    }
    Ok(inv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::array;

    #[test]
    fn predict_free_response_identity_a() {
        let x = array![1.0, 2.0];
        let p = array![[1.0, 0.0], [0.0, 1.0]];
        let a = array![[1.0, 0.0], [0.0, 1.0]];
        let q = array![[0.1, 0.0], [0.0, 0.1]];
        let out = kf_predict(&x, &p, &a, &q, None, None).unwrap();
        assert!((out.x[0] - 1.0).abs() < 1e-15);
        assert!((out.p[[0, 0]] - 1.1).abs() < 1e-15);
    }

    #[test]
    fn update_scalar_measurement_reduces_variance() {
        let x = array![0.0];
        let p = array![[1.0]];
        let y = array![1.0];
        let c = array![[1.0]];
        let r = array![[1.0]];
        let out = kf_update(&x, &p, &y, &c, &r, false).unwrap();
        // K = 1/(1+1) = 0.5, x = 0.5, P = 0.5
        assert!((out.k[[0, 0]] - 0.5).abs() < 1e-12);
        assert!((out.x[0] - 0.5).abs() < 1e-12);
        assert!((out.p[[0, 0]] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn rejects_mismatched_b_without_u() {
        let x = array![0.0];
        let p = array![[1.0]];
        let a = array![[1.0]];
        let q = array![[0.1]];
        let b = array![[1.0]];
        assert!(kf_predict(&x, &p, &a, &q, Some(&b), None).is_err());
    }
}
