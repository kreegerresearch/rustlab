//! Nonlinear least squares for `lsqnonlin` / `lsqcurvefit`.
//!
//! Algorithms (MATLAB `Algorithm` option):
//! - [`LsqAlgorithm::TrustRegionReflective`] (default) — Coleman–Li interior
//!   reflective Newton with true bound handling (see [`super::trr`]).
//! - [`LsqAlgorithm::LevenbergMarquardt`] — damped Gauss–Newton; bounds are
//!   enforced by projection after each trial step (MATLAB's LM path does not
//!   use reflection; projection is a documented rustlab extension so LM stays
//!   usable with `lb`/`ub`).
//!
//! Finite-difference Jacobian by default; optional analytic Jacobian via
//! [`LsqOptions::user_jacobian`].

use crate::error::CoreError;

/// Solver selected by `optimset('Algorithm', …)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LsqAlgorithm {
    /// MATLAB default for unconstrained / bound-constrained problems.
    TrustRegionReflective,
    /// Selectable via `Algorithm`, `'levenberg-marquardt'`.
    LevenbergMarquardt,
}

/// Options for [`lsqnonlin`].
#[derive(Debug, Clone)]
pub struct LsqOptions {
    pub algorithm: LsqAlgorithm,
    pub tol_x: f64,
    pub tol_fun: f64,
    pub tol_g: f64,
    pub max_iter: Option<usize>,
    pub max_fun_evals: Option<usize>,
    /// Relative step for forward finite differences (default `eps^(1/3)`).
    pub diff_step: f64,
    /// When true, `fun` returns `(residual, Some(jacobian))`.
    pub user_jacobian: bool,
}

impl Default for LsqOptions {
    fn default() -> Self {
        Self {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            tol_x: 1e-6,
            tol_fun: 1e-6,
            tol_g: 1e-6,
            max_iter: None,
            max_fun_evals: None,
            diff_step: f64::EPSILON.powf(1.0 / 3.0),
            user_jacobian: false,
        }
    }
}

/// Result of [`lsqnonlin`].
#[derive(Debug, Clone)]
pub struct LsqResult {
    pub x: Vec<f64>,
    pub resnorm: f64,
    pub residual: Vec<f64>,
    /// MATLAB-style: 1 first-order optimality, 2 step small, 3 residual change
    /// small, 4 search direction small, 0 budget exhausted, −2 infeasible bounds.
    pub exitflag: i32,
    pub iterations: usize,
    pub func_count: usize,
    pub jacobian: Vec<Vec<f64>>,
    pub message: &'static str,
    /// Algorithm name as reported in MATLAB's `output.algorithm`.
    pub algorithm: &'static str,
    /// Lower-bound Lagrange multipliers (`lambda.lower`).
    pub lambda_lower: Vec<f64>,
    /// Upper-bound Lagrange multipliers (`lambda.upper`).
    pub lambda_upper: Vec<f64>,
}

/// Solve `min ‖F(x)‖₂²`.
///
/// `fun` returns the residual vector of length `m`. When
/// `opts.user_jacobian` is true it must also return an `m × n` Jacobian
/// (`jac[i][j] = ∂Fᵢ/∂xⱼ`); otherwise the Jacobian argument should be `None`
/// and forward differences are used.
///
/// `lb` / `ub` may be empty (unbounded). Length must match `n` when present.
///
/// Default algorithm is trust-region-reflective. When that algorithm is
/// selected but `m < n` (underdetermined), MATLAB switches to
/// Levenberg–Marquardt — this entry point does the same.
pub fn lsqnonlin<F>(
    fun: F,
    x0: &[f64],
    lb: Option<&[f64]>,
    ub: Option<&[f64]>,
    opts: &LsqOptions,
) -> Result<LsqResult, CoreError>
where
    F: FnMut(&[f64]) -> Result<(Vec<f64>, Option<Vec<Vec<f64>>>), CoreError>,
{
    let n = x0.len();
    if n == 0 {
        return Err(CoreError::InvalidParameter(
            "lsqnonlin: x0 must be non-empty".into(),
        ));
    }
    for &v in x0 {
        if !v.is_finite() {
            return Err(CoreError::InvalidParameter(
                "lsqnonlin: x0 must be finite".into(),
            ));
        }
    }

    let lb_v = match lb {
        None => vec![f64::NEG_INFINITY; n],
        Some(b) if b.is_empty() => vec![f64::NEG_INFINITY; n],
        Some(b) if b.len() == n => b.to_vec(),
        Some(b) => {
            return Err(CoreError::InvalidParameter(format!(
                "lsqnonlin: lb length {} must match x0 length {n}",
                b.len()
            )))
        }
    };
    let ub_v = match ub {
        None => vec![f64::INFINITY; n],
        Some(b) if b.is_empty() => vec![f64::INFINITY; n],
        Some(b) if b.len() == n => b.to_vec(),
        Some(b) => {
            return Err(CoreError::InvalidParameter(format!(
                "lsqnonlin: ub length {} must match x0 length {n}",
                b.len()
            )))
        }
    };
    for i in 0..n {
        if lb_v[i] > ub_v[i] {
            return Ok(LsqResult {
                x: x0.to_vec(),
                resnorm: f64::NAN,
                residual: vec![],
                exitflag: -2,
                iterations: 0,
                func_count: 0,
                jacobian: vec![],
                message: "No feasible point found: inconsistent bounds.",
                algorithm: match opts.algorithm {
                    LsqAlgorithm::TrustRegionReflective => "trust-region-reflective",
                    LsqAlgorithm::LevenbergMarquardt => "levenberg-marquardt",
                },
                lambda_lower: vec![0.0; n],
                lambda_upper: vec![0.0; n],
            });
        }
    }

    // Probe residual length once to decide TRR vs LM for underdetermined systems.
    let mut fun = fun;
    let mut x_probe = x0.to_vec();
    project(&mut x_probe, &lb_v, &ub_v);
    let (r0, jac0) = fun(&x_probe)?;
    let m = r0.len();
    if m == 0 {
        return Err(CoreError::InvalidParameter(
            "lsqnonlin: residual must be non-empty".into(),
        ));
    }

    let use_trr = match opts.algorithm {
        LsqAlgorithm::TrustRegionReflective if m >= n => true,
        LsqAlgorithm::TrustRegionReflective => false, // MATLAB: fall back to LM
        LsqAlgorithm::LevenbergMarquardt => false,
    };

    if use_trr {
        // Drop the probe evaluation; TRR re-evaluates at its strictly-feasible start.
        // (Avoid caching: TRR may step off the probe via make_strictly_feasible.)
        let _ = (r0, jac0, x_probe);
        return super::trr::lsq_trr(fun, x0, &lb_v, &ub_v, opts);
    }

    lsq_lm(fun, x0, &lb_v, &ub_v, opts, Some((x_probe, r0, jac0)))
}

/// Levenberg–Marquardt path (also used when TRR is requested but `m < n`).
fn lsq_lm<F>(
    mut fun: F,
    x0: &[f64],
    lb_v: &[f64],
    ub_v: &[f64],
    opts: &LsqOptions,
    primed: Option<(Vec<f64>, Vec<f64>, Option<Vec<Vec<f64>>>)>,
) -> Result<LsqResult, CoreError>
where
    F: FnMut(&[f64]) -> Result<(Vec<f64>, Option<Vec<Vec<f64>>>), CoreError>,
{
    let n = x0.len();
    let (mut x, mut r, jac0, mut func_count) = if let Some((xp, r0, j0)) = primed {
        (xp, r0, j0, 1usize)
    } else {
        let mut x = x0.to_vec();
        project(&mut x, lb_v, ub_v);
        let (r, j0) = fun(&x)?;
        (x, r, j0, 1usize)
    };
    let m = r.len();
    let mut j = match (opts.user_jacobian, jac0) {
        (true, Some(jac)) => {
            check_jac(m, n, &jac)?;
            jac
        }
        (true, None) => {
            return Err(CoreError::InvalidParameter(
                "lsqnonlin: JacobianOption requires the residual function to return a Jacobian"
                    .into(),
            ))
        }
        (false, _) => {
            let (jac, evals) = fd_jacobian(&mut fun, &x, &r, lb_v, ub_v, opts.diff_step)?;
            func_count += evals;
            jac
        }
    };

    let max_iter = opts.max_iter.unwrap_or(400);
    // MATLAB: MaxFunEvals default is 200*n for LM, 100*n for TRR.
    let max_fun = opts.max_fun_evals.unwrap_or(200 * n);
    let mut lambda = 1e-2_f64;
    let mut iterations = 0;
    let mut resnorm = dot(&r, &r);

    loop {
        // Gradient g = J' r
        let mut g = vec![0.0; n];
        for i in 0..m {
            for k in 0..n {
                g[k] += j[i][k] * r[i];
            }
        }
        let gnorm = g.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);

        if gnorm <= opts.tol_g * (1.0 + resnorm.sqrt()) {
            return Ok(done_lm(
                x,
                resnorm,
                r,
                1,
                iterations,
                func_count,
                j,
                lb_v,
                ub_v,
                &g,
                "First-order optimality below TolFun/TolG.",
            ));
        }
        if iterations >= max_iter || func_count >= max_fun {
            return Ok(done_lm(
                x,
                resnorm,
                r,
                0,
                iterations,
                func_count,
                j,
                lb_v,
                ub_v,
                &g,
                "Number of iterations or function evaluations exceeded.",
            ));
        }

        // Solve (J'J + λ diag(J'J)) δ = −g  (damped normal equations).
        let mut jtj = vec![vec![0.0; n]; n];
        for i in 0..m {
            for a in 0..n {
                for b in a..n {
                    let v = j[i][a] * j[i][b];
                    jtj[a][b] += v;
                    if a != b {
                        jtj[b][a] += v;
                    }
                }
            }
        }
        let mut a = jtj;
        for k in 0..n {
            let d = a[k][k].abs().max(1e-16);
            a[k][k] += lambda * d;
        }
        let mut rhs: Vec<f64> = g.iter().map(|v| -v).collect();
        if !solve_spd(&mut a, &mut rhs) {
            lambda = (lambda * 10.0).min(1e16);
            iterations += 1;
            continue;
        }
        let delta = rhs;
        let step_norm = l2(&delta);
        let x_norm = l2(&x).max(1.0);
        if step_norm <= opts.tol_x * x_norm {
            return Ok(done_lm(
                x,
                resnorm,
                r,
                2,
                iterations,
                func_count,
                j,
                lb_v,
                ub_v,
                &g,
                "Change in x less than TolX.",
            ));
        }
        if step_norm <= opts.tol_x {
            return Ok(done_lm(
                x,
                resnorm,
                r,
                4,
                iterations,
                func_count,
                j,
                lb_v,
                ub_v,
                &g,
                "Search direction smaller than TolX.",
            ));
        }

        let mut x_trial = x.clone();
        for k in 0..n {
            x_trial[k] += delta[k];
        }
        project(&mut x_trial, lb_v, ub_v);

        let (r_trial, jac_trial) = fun(&x_trial)?;
        func_count += 1;
        if r_trial.len() != m {
            return Err(CoreError::InvalidParameter(
                "lsqnonlin: residual length changed between evaluations".into(),
            ));
        }
        let res_trial = dot(&r_trial, &r_trial);

        // Predicted reduction from the quadratic model: ‖r‖² − ‖r+Jδ‖².
        let mut jdelta = vec![0.0; m];
        for i in 0..m {
            for k in 0..n {
                jdelta[i] += j[i][k] * (x_trial[k] - x[k]);
            }
        }
        let mut r_pred = r.clone();
        for i in 0..m {
            r_pred[i] += jdelta[i];
        }
        let pred = resnorm - dot(&r_pred, &r_pred);
        let actual = resnorm - res_trial;
        let rho = if pred.abs() < 1e-30 {
            if actual > 0.0 {
                1.0
            } else {
                -1.0
            }
        } else {
            actual / pred
        };

        iterations += 1;
        if rho > 1e-4 && actual > 0.0 {
            // Accept.
            let dx = {
                let mut s = 0.0;
                for k in 0..n {
                    s += (x_trial[k] - x[k]).powi(2);
                }
                s.sqrt()
            };
            let df = (resnorm - res_trial).abs();
            x = x_trial;
            r = r_trial;
            let old_res = resnorm;
            resnorm = res_trial;
            j = match (opts.user_jacobian, jac_trial) {
                (true, Some(jac)) => {
                    check_jac(m, n, &jac)?;
                    jac
                }
                _ => {
                    let (jac, evals) = fd_jacobian(&mut fun, &x, &r, lb_v, ub_v, opts.diff_step)?;
                    func_count += evals;
                    jac
                }
            };
            lambda = (lambda / 3.0).max(1e-16);
            let g_now = compute_grad_simple(&j, &r);
            if df <= opts.tol_fun * (1.0 + old_res) {
                return Ok(done_lm(
                    x,
                    resnorm,
                    r,
                    3,
                    iterations,
                    func_count,
                    j,
                    lb_v,
                    ub_v,
                    &g_now,
                    "Change in residual less than TolFun.",
                ));
            }
            if dx <= opts.tol_x * x_norm {
                return Ok(done_lm(
                    x,
                    resnorm,
                    r,
                    2,
                    iterations,
                    func_count,
                    j,
                    lb_v,
                    ub_v,
                    &g_now,
                    "Change in x less than TolX.",
                ));
            }
        } else {
            lambda = (lambda * 7.0).min(1e16);
        }
    }
}

fn compute_grad_simple(j: &[Vec<f64>], r: &[f64]) -> Vec<f64> {
    let m = r.len();
    let n = j[0].len();
    let mut g = vec![0.0; n];
    for i in 0..m {
        for k in 0..n {
            g[k] += j[i][k] * r[i];
        }
    }
    g
}

fn done_lm(
    x: Vec<f64>,
    resnorm: f64,
    residual: Vec<f64>,
    exitflag: i32,
    iterations: usize,
    func_count: usize,
    jacobian: Vec<Vec<f64>>,
    lb: &[f64],
    ub: &[f64],
    g: &[f64],
    message: &'static str,
) -> LsqResult {
    let n = x.len();
    let mut lambda_lower = vec![0.0; n];
    let mut lambda_upper = vec![0.0; n];
    for i in 0..n {
        let tol_l = 1e-10 * (1.0 + lb[i].abs());
        let tol_u = 1e-10 * (1.0 + ub[i].abs());
        if lb[i].is_finite() && (x[i] - lb[i]).abs() <= tol_l {
            lambda_lower[i] = g[i].max(0.0);
        }
        if ub[i].is_finite() && (ub[i] - x[i]).abs() <= tol_u {
            lambda_upper[i] = (-g[i]).max(0.0);
        }
    }
    LsqResult {
        x,
        resnorm,
        residual,
        exitflag,
        iterations,
        func_count,
        jacobian,
        message,
        algorithm: "levenberg-marquardt",
        lambda_lower,
        lambda_upper,
    }
}

/// Shared by TRR.
pub(crate) fn done(
    x: Vec<f64>,
    resnorm: f64,
    residual: Vec<f64>,
    exitflag: i32,
    iterations: usize,
    func_count: usize,
    jacobian: Vec<Vec<f64>>,
    message: &'static str,
) -> LsqResult {
    let n = x.len();
    LsqResult {
        x,
        resnorm,
        residual,
        exitflag,
        iterations,
        func_count,
        jacobian,
        message,
        algorithm: "trust-region-reflective",
        lambda_lower: vec![0.0; n],
        lambda_upper: vec![0.0; n],
    }
}

fn project(x: &mut [f64], lb: &[f64], ub: &[f64]) {
    for i in 0..x.len() {
        if x[i] < lb[i] {
            x[i] = lb[i];
        } else if x[i] > ub[i] {
            x[i] = ub[i];
        }
    }
}

pub(crate) fn check_jac(m: usize, n: usize, jac: &[Vec<f64>]) -> Result<(), CoreError> {
    if jac.len() != m {
        return Err(CoreError::InvalidParameter(format!(
            "lsqnonlin: Jacobian has {} rows, residual length is {m}",
            jac.len()
        )));
    }
    for (i, row) in jac.iter().enumerate() {
        if row.len() != n {
            return Err(CoreError::InvalidParameter(format!(
                "lsqnonlin: Jacobian row {i} has length {}, expected {n}",
                row.len()
            )));
        }
        for &v in row {
            if !v.is_finite() {
                return Err(CoreError::InvalidParameter(
                    "lsqnonlin: Jacobian contains a non-finite entry".into(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn fd_jacobian<F>(
    fun: &mut F,
    x: &[f64],
    r0: &[f64],
    lb: &[f64],
    ub: &[f64],
    rel_step: f64,
) -> Result<(Vec<Vec<f64>>, usize), CoreError>
where
    F: FnMut(&[f64]) -> Result<(Vec<f64>, Option<Vec<Vec<f64>>>), CoreError>,
{
    let n = x.len();
    let m = r0.len();
    let mut jac = vec![vec![0.0; n]; m];
    let mut evals = 0;
    let mut x_pert = x.to_vec();
    for k in 0..n {
        let xk = x[k];
        let mut h = rel_step * xk.abs().max(1.0);
        // Prefer a forward step that stays inside bounds.
        if xk + h > ub[k] {
            h = -h;
        }
        if (xk + h < lb[k] && h < 0.0) || (xk + h > ub[k] && h > 0.0) {
            h = 0.0;
        }
        if h == 0.0 {
            continue;
        }
        x_pert[k] = xk + h;
        let (rp, _) = fun(&x_pert)?;
        evals += 1;
        if rp.len() != m {
            return Err(CoreError::InvalidParameter(
                "lsqnonlin: residual length changed during Jacobian finite differences".into(),
            ));
        }
        for i in 0..m {
            jac[i][k] = (rp[i] - r0[i]) / h;
        }
        x_pert[k] = xk;
    }
    Ok((jac, evals))
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(u, v)| u * v).sum()
}

fn l2(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// In-place Cholesky solve for a dense SPD system. Returns false if a pivot fails.
fn solve_spd(a: &mut [Vec<f64>], b: &mut [f64]) -> bool {
    let n = b.len();
    // Cholesky A = L L'
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i][j];
            for k in 0..j {
                s -= a[i][k] * a[j][k];
            }
            if i == j {
                if s <= 0.0 || !s.is_finite() {
                    return false;
                }
                a[i][j] = s.sqrt();
            } else {
                if a[j][j].abs() < 1e-30 {
                    return false;
                }
                a[i][j] = s / a[j][j];
            }
        }
        for j in (i + 1)..n {
            a[i][j] = 0.0; // clear upper
        }
    }
    // Forward L y = b
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= a[i][k] * b[k];
        }
        b[i] = s / a[i][i];
    }
    // Back L' x = y
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in (i + 1)..n {
            s -= a[k][i] * b[k];
        }
        b[i] = s / a[i][i];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_curve_fit() {
        let xdata: Vec<f64> = (0..=20).map(|i| i as f64 * 0.1).collect();
        let ytrue: Vec<f64> = xdata.iter().map(|&t| 2.5 * (-1.3 * t).exp()).collect();
        let opts = LsqOptions {
            tol_x: 1e-10,
            tol_fun: 1e-12,
            tol_g: 1e-10,
            max_iter: Some(200),
            max_fun_evals: Some(2000),
            ..Default::default()
        };
        let r = lsqnonlin(
            |p| {
                let resid: Vec<f64> = xdata
                    .iter()
                    .zip(&ytrue)
                    .map(|(&t, &y)| p[0] * (p[1] * t).exp() - y)
                    .collect();
                Ok((resid, None))
            },
            &[1.0, -1.0],
            None,
            None,
            &opts,
        )
        .unwrap();
        assert!((r.x[0] - 2.5).abs() < 1e-6, "a={}", r.x[0]);
        assert!((r.x[1] + 1.3).abs() < 1e-6, "b={}", r.x[1]);
        assert!(r.resnorm < 1e-20, "resnorm={}", r.resnorm);
        assert!(r.exitflag > 0);
    }

    #[test]
    fn analytic_jacobian_matches() {
        // F(x) = [x0 - 2, x1 + 3]
        let opts = LsqOptions {
            user_jacobian: true,
            tol_x: 1e-12,
            tol_fun: 1e-12,
            tol_g: 1e-12,
            ..Default::default()
        };
        let r = lsqnonlin(
            |p| {
                Ok((
                    vec![p[0] - 2.0, p[1] + 3.0],
                    Some(vec![vec![1.0, 0.0], vec![0.0, 1.0]]),
                ))
            },
            &[0.0, 0.0],
            None,
            None,
            &opts,
        )
        .unwrap();
        assert!((r.x[0] - 2.0).abs() < 1e-10);
        assert!((r.x[1] + 3.0).abs() < 1e-10);
    }

    #[test]
    fn bounds_active_upper_default_trr() {
        // Unconstrained minimizer is x=5; with ub=1 the bound is active (TRR).
        let opts = LsqOptions::default();
        let r = lsqnonlin(
            |p| Ok((vec![p[0] - 5.0], None)),
            &[0.5],
            Some(&[0.0]),
            Some(&[1.0]),
            &opts,
        )
        .unwrap();
        assert!(
            (r.x[0] - 1.0).abs() < 1e-5,
            "x={}, exit={}, msg={}",
            r.x[0],
            r.exitflag,
            r.message
        );
        assert_eq!(r.algorithm, "trust-region-reflective");
        assert!(
            r.lambda_upper[0] > 0.0,
            "lambda_upper={}, lambda_lower={}, x={}, exit={}",
            r.lambda_upper[0],
            r.lambda_lower[0],
            r.x[0],
            r.exitflag
        );
    }

    #[test]
    fn bounds_projection_lm() {
        let opts = LsqOptions {
            algorithm: LsqAlgorithm::LevenbergMarquardt,
            ..Default::default()
        };
        let r = lsqnonlin(
            |p| Ok((vec![p[0] - 5.0], None)),
            &[0.0],
            Some(&[0.0]),
            Some(&[1.0]),
            &opts,
        )
        .unwrap();
        assert!((r.x[0] - 1.0).abs() < 1e-6);
        assert_eq!(r.algorithm, "levenberg-marquardt");
    }

    #[test]
    fn inconsistent_bounds() {
        let r = lsqnonlin(
            |_| Ok((vec![0.0], None)),
            &[0.0],
            Some(&[2.0]),
            Some(&[1.0]),
            &LsqOptions::default(),
        )
        .unwrap();
        assert_eq!(r.exitflag, -2);
    }
}
