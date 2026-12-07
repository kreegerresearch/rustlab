//! Trust-region-reflective nonlinear least squares (Coleman–Li).
//!
//! Implements the bound-constrained interior reflective Newton / subspace
//! trust-region method used by MATLAB's default `lsqnonlin` /
//! `lsqcurvefit` algorithm `"trust-region-reflective"` (Coleman & Li 1994/1996;
//! Branch, Coleman & Li 1999). Pure Rust — no FFI.
//!
//! Outline per iteration (strictly feasible iterates):
//! 1. Coleman–Li scaling `v` from the gradient and distance to bounds;
//!    `D = diag(√v)`.
//! 2. Form hat-space Jacobian / gradient and diagonal correction `C`.
//! 3. Solve the trust-region subproblem in hat space (dogleg on
//!    `J_hᵀJ_h + diag(C)`).
//! 4. If the step hits a bound, also consider a single reflection and a
//!    Cauchy (scaled-gradient) step; pick the best quadratic-model decrease.
//! 5. Step back from the boundary by `θ` so the next point stays interior.
//! 6. Accept/reject via actual vs predicted reduction; update `Δ`.

use super::lsq::{check_jac, done, fd_jacobian, LsqOptions, LsqResult};
use crate::error::CoreError;

const THETA_MAX: f64 = 0.95;

/// Run trust-region-reflective NLS. Caller must ensure `m >= n` (MATLAB
/// switches to LM when underdetermined).
pub(crate) fn lsq_trr<F>(
    mut fun: F,
    x0: &[f64],
    lb: &[f64],
    ub: &[f64],
    opts: &LsqOptions,
) -> Result<LsqResult, CoreError>
where
    F: FnMut(&[f64]) -> Result<(Vec<f64>, Option<Vec<Vec<f64>>>), CoreError>,
{
    let n = x0.len();
    let mut x = x0.to_vec();
    project(&mut x, lb, ub);
    make_strictly_feasible(&mut x, lb, ub, 1e-10);

    let (mut r, jac0) = fun(&x)?;
    let mut func_count = 1;
    let m = r.len();
    if m == 0 {
        return Err(CoreError::InvalidParameter(
            "lsqnonlin: residual must be non-empty".into(),
        ));
    }
    if m < n {
        return Err(CoreError::InvalidParameter(format!(
            "lsqnonlin: trust-region-reflective requires at least as many \
             equations as variables (got {m} residuals, {n} variables)"
        )));
    }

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
            let (jac, evals) = fd_jacobian(&mut fun, &x, &r, lb, ub, opts.diff_step)?;
            func_count += evals;
            jac
        }
    };

    let max_iter = opts.max_iter.unwrap_or(400);
    let max_fun = opts.max_fun_evals.unwrap_or(100 * n);
    let mut cost = 0.5 * dot(&r, &r);
    let mut g = compute_grad(&j, &r);
    let (v, _) = cl_scaling(&x, &g, lb, ub);
    let mut delta = {
        let mut s = 0.0;
        for i in 0..n {
            let d = v[i].max(0.0).sqrt().max(1e-16);
            s += (x[i] / d).powi(2);
        }
        let d0 = s.sqrt();
        if d0 > 0.0 {
            d0
        } else {
            1.0
        }
    };

    let mut iterations = 0;
    let mut alpha = 0.0_f64; // unused dogleg LM fallback seed

    loop {
        let (v, dv) = cl_scaling(&x, &g, lb, ub);
        // First-order optimality: ‖v ⊙ g‖_∞ (Coleman–Li / SciPy / MATLAB).
        let g_opt = {
            let mut m = 0.0_f64;
            for i in 0..n {
                m = m.max((v[i] * g[i]).abs());
            }
            m
        };
        if g_opt <= opts.tol_g {
            return Ok(finish(
                x,
                2.0 * cost,
                r,
                1,
                iterations,
                func_count,
                j,
                lb,
                ub,
                &g,
                "First-order optimality measure below OptimalityTolerance.",
            ));
        }
        if iterations >= max_iter || func_count >= max_fun {
            return Ok(finish(
                x,
                2.0 * cost,
                r,
                0,
                iterations,
                func_count,
                j,
                lb,
                ub,
                &g,
                "Number of iterations or function evaluations exceeded.",
            ));
        }

        // D = diag(√v); hat quantities.
        let mut d = vec![0.0; n];
        for i in 0..n {
            d[i] = v[i].max(0.0).sqrt().max(1e-16);
        }
        // diag_h = g ⊙ dv  (C in hat space after the D scaling of Newton).
        let mut diag_h = vec![0.0; n];
        for i in 0..n {
            diag_h[i] = (g[i] * dv[i]).abs().max(0.0);
        }
        // J_h[:, k] = J[:, k] * d[k]; g_h = d ⊙ g
        let mut j_h = j.clone();
        for row in &mut j_h {
            for k in 0..n {
                row[k] *= d[k];
            }
        }
        let mut g_h = vec![0.0; n];
        for k in 0..n {
            g_h[k] = d[k] * g[k];
        }

        // Trust-region step in hat space (dogleg on B = J_h'J_h + diag(diag_h)).
        let (p_h, hit_boundary) = dogleg_hat(&j_h, &g_h, &diag_h, delta, &mut alpha);
        let mut p: Vec<f64> = (0..n).map(|k| d[k] * p_h[k]).collect();

        let theta = {
            let mut t = THETA_MAX;
            for i in 0..n {
                let span = ub[i] - lb[i];
                if span.is_finite() && span > 0.0 {
                    t = t.min(1.0 - (1e-10_f64).max(1e-10 * span.abs().recip().min(1.0)));
                }
            }
            t.clamp(0.0, THETA_MAX)
        };

        let (step, step_h, pred_reduction) = select_step(
            &x, &j_h, &diag_h, &g_h, &mut p, &p_h, &d, delta, lb, ub, theta,
        );

        let step_norm = l2(&step_h);
        if step_norm <= opts.tol_x * (1.0 + l2(&x)) {
            return Ok(finish(
                x,
                2.0 * cost,
                r,
                2,
                iterations,
                func_count,
                j,
                lb,
                ub,
                &g,
                "Change in x less than StepTolerance.",
            ));
        }

        // Strictly feasible trial point.
        let mut x_trial: Vec<f64> = (0..n).map(|i| x[i] + step[i]).collect();
        make_strictly_feasible(&mut x_trial, lb, ub, 1e-10);

        let (r_trial, jac_trial) = fun(&x_trial)?;
        func_count += 1;
        if r_trial.len() != m {
            return Err(CoreError::InvalidParameter(
                "lsqnonlin: residual length changed between evaluations".into(),
            ));
        }
        let cost_trial = 0.5 * dot(&r_trial, &r_trial);
        let actual = cost - cost_trial;

        let (delta_new, ratio) =
            update_tr_radius(delta, actual, pred_reduction, step_norm, hit_boundary);
        delta = delta_new;
        iterations += 1;

        if ratio > 1e-4 && actual > 0.0 {
            let df = (2.0 * cost - 2.0 * cost_trial).abs();
            let dx = {
                let mut s = 0.0;
                for i in 0..n {
                    s += (x_trial[i] - x[i]).powi(2);
                }
                s.sqrt()
            };
            x = x_trial;
            r = r_trial;
            cost = cost_trial;
            j = match (opts.user_jacobian, jac_trial) {
                (true, Some(jac)) => {
                    check_jac(m, n, &jac)?;
                    jac
                }
                _ => {
                    let (jac, evals) = fd_jacobian(&mut fun, &x, &r, lb, ub, opts.diff_step)?;
                    func_count += evals;
                    jac
                }
            };
            g = compute_grad(&j, &r);

            // Residual / cost change (MATLAB exitflag 3).
            if df <= opts.tol_fun * (1.0 + (2.0 * cost).max(1.0)) {
                return Ok(finish(
                    x,
                    2.0 * cost,
                    r,
                    3,
                    iterations,
                    func_count,
                    j,
                    lb,
                    ub,
                    &g,
                    "Change in residual less than FunctionTolerance.",
                ));
            }
            if dx <= opts.tol_x * (1.0 + l2(&x)) {
                return Ok(finish(
                    x,
                    2.0 * cost,
                    r,
                    2,
                    iterations,
                    func_count,
                    j,
                    lb,
                    ub,
                    &g,
                    "Change in x less than StepTolerance.",
                ));
            }
        }
        // else: reject step; Delta already shrunk
    }
}

fn finish(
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
    let (lambda_lower, lambda_upper) = lagrange_multipliers(&x, lb, ub, g);
    let mut r = done(
        x, resnorm, residual, exitflag, iterations, func_count, jacobian, message,
    );
    r.lambda_lower = lambda_lower;
    r.lambda_upper = lambda_upper;
    r.algorithm = "trust-region-reflective";
    r
}

/// KKT multipliers for simple bounds: active lower ⇒ λ = max(g, 0);
/// active upper ⇒ λ = max(−g, 0); inactive ⇒ 0.
///
/// Iterates stay strictly feasible (θ step-back), so "active" uses a relative
/// threshold large enough to catch the interiorised boundary points.
fn lagrange_multipliers(x: &[f64], lb: &[f64], ub: &[f64], g: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = x.len();
    let mut lower = vec![0.0; n];
    let mut upper = vec![0.0; n];
    for i in 0..n {
        let lower_dist = x[i] - lb[i];
        let upper_dist = ub[i] - x[i];
        // Interiorised solutions can sit ~θ·Δ away from a bound; 1e-6 relative
        // (floored at 1e-6 absolute) matches MATLAB's reported active set.
        let lower_thr = (1e-6_f64).max(1e-6 * lb[i].abs());
        let upper_thr = (1e-6_f64).max(1e-6 * ub[i].abs());
        if lb[i].is_finite() && lower_dist <= lower_thr.min(upper_dist.max(lower_thr)) {
            lower[i] = g[i].max(0.0);
        }
        if ub[i].is_finite() && upper_dist <= upper_thr.min(lower_dist.max(upper_thr)) {
            upper[i] = (-g[i]).max(0.0);
        }
    }
    (lower, upper)
}

fn cl_scaling(x: &[f64], g: &[f64], lb: &[f64], ub: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = x.len();
    let mut v = vec![1.0; n];
    let mut dv = vec![0.0; n];
    for i in 0..n {
        if g[i] < 0.0 && ub[i].is_finite() {
            v[i] = ub[i] - x[i];
            dv[i] = -1.0;
        } else if g[i] > 0.0 && lb[i].is_finite() {
            v[i] = x[i] - lb[i];
            dv[i] = 1.0;
        }
        if v[i] < 0.0 {
            v[i] = 0.0;
        }
    }
    (v, dv)
}

fn compute_grad(j: &[Vec<f64>], r: &[f64]) -> Vec<f64> {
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

fn project(x: &mut [f64], lb: &[f64], ub: &[f64]) {
    for i in 0..x.len() {
        if x[i] < lb[i] {
            x[i] = lb[i];
        } else if x[i] > ub[i] {
            x[i] = ub[i];
        }
    }
}

fn make_strictly_feasible(x: &mut [f64], lb: &[f64], ub: &[f64], rstep: f64) {
    let n = x.len();
    for i in 0..n {
        let lower_dist = x[i] - lb[i];
        let upper_dist = ub[i] - x[i];
        let lower_thr = rstep * (1.0_f64).max(lb[i].abs());
        let upper_thr = rstep * (1.0_f64).max(ub[i].abs());
        if lb[i].is_finite() && lower_dist <= lower_thr.min(upper_dist) {
            x[i] = lb[i] + rstep * (1.0_f64).max(lb[i].abs());
        } else if ub[i].is_finite() && upper_dist <= upper_thr.min(lower_dist) {
            x[i] = ub[i] - rstep * (1.0_f64).max(ub[i].abs());
        }
        if x[i] < lb[i] || x[i] > ub[i] {
            if lb[i].is_finite() && ub[i].is_finite() {
                x[i] = 0.5 * (lb[i] + ub[i]);
            } else if lb[i].is_finite() {
                x[i] = lb[i] + rstep.max(1e-10);
            } else if ub[i].is_finite() {
                x[i] = ub[i] - rstep.max(1e-10);
            }
        }
    }
}

fn step_size_to_bound(x: &[f64], s: &[f64], lb: &[f64], ub: &[f64]) -> (f64, Vec<i8>) {
    let n = x.len();
    let mut steps = vec![f64::INFINITY; n];
    let mut hits = vec![0_i8; n];
    for i in 0..n {
        if s[i] == 0.0 {
            continue;
        }
        let t_lb = if lb[i].is_finite() {
            (lb[i] - x[i]) / s[i]
        } else {
            f64::NEG_INFINITY
        };
        let t_ub = if ub[i].is_finite() {
            (ub[i] - x[i]) / s[i]
        } else {
            f64::NEG_INFINITY
        };
        let t = t_lb.max(t_ub);
        if t > 0.0 {
            steps[i] = t;
        }
    }
    let min_step = steps.iter().cloned().fold(f64::INFINITY, f64::min);
    if min_step.is_finite() {
        for i in 0..n {
            if (steps[i] - min_step).abs() <= 1e-14 * (1.0 + min_step) {
                hits[i] = if s[i] > 0.0 { 1 } else { -1 };
            }
        }
    }
    // Unbounded directions → +∞ (callers treat that as "no bound hit").
    (min_step, hits)
}

fn in_bounds(x: &[f64], lb: &[f64], ub: &[f64]) -> bool {
    x.iter()
        .zip(lb)
        .zip(ub)
        .all(|((xi, lo), hi)| *xi >= *lo && *xi <= *hi)
}

fn intersect_trust_region(p: &[f64], s: &[f64], delta: f64) -> f64 {
    // Largest t ≥ 0 with ‖p + t s‖ ≤ Δ. Quadratic a t² + b t + c = 0.
    let mut a = 0.0;
    let mut b = 0.0;
    let mut c = -delta * delta;
    for i in 0..p.len() {
        a += s[i] * s[i];
        b += 2.0 * p[i] * s[i];
        c += p[i] * p[i];
    }
    if a <= 0.0 {
        return 0.0;
    }
    let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
    let t = (-b + disc) / (2.0 * a);
    t.max(0.0)
}

fn evaluate_quadratic(j_h: &[Vec<f64>], g_h: &[f64], p_h: &[f64], diag_h: &[f64]) -> f64 {
    // 0.5 p'(J'J + diag) p + g' p
    let m = j_h.len();
    let n = p_h.len();
    let mut jp = vec![0.0; m];
    for i in 0..m {
        for k in 0..n {
            jp[i] += j_h[i][k] * p_h[k];
        }
    }
    let mut val = 0.5 * dot(&jp, &jp);
    for k in 0..n {
        val += g_h[k] * p_h[k] + 0.5 * diag_h[k] * p_h[k] * p_h[k];
    }
    val
}

fn build_quadratic_1d(
    j_h: &[Vec<f64>],
    g_h: &[f64],
    s: &[f64],
    diag_h: &[f64],
    s0: Option<&[f64]>,
) -> (f64, f64, f64) {
    // f(t) = 0.5 (s0 + t s)' (J'J + diag) (s0 + t s) + g' (s0 + t s)
    let n = s.len();
    let m = j_h.len();
    let mut js = vec![0.0; m];
    let mut js0 = vec![0.0; m];
    for i in 0..m {
        for k in 0..n {
            js[i] += j_h[i][k] * s[k];
            if let Some(s0v) = s0 {
                js0[i] += j_h[i][k] * s0v[k];
            }
        }
    }
    let mut a = 0.5 * dot(&js, &js);
    let mut b = dot(&js, &js0);
    let mut c = 0.5 * dot(&js0, &js0);
    for k in 0..n {
        a += 0.5 * diag_h[k] * s[k] * s[k];
        if let Some(s0v) = s0 {
            b += diag_h[k] * s0v[k] * s[k];
            c += 0.5 * diag_h[k] * s0v[k] * s0v[k];
            c += g_h[k] * s0v[k];
        }
        b += g_h[k] * s[k];
    }
    (a, b, c)
}

fn minimize_quadratic_1d(a: f64, b: f64, lo: f64, hi: f64) -> (f64, f64) {
    // Min of a t² + b t on [lo, hi] (c constant ignored for argmin).
    let mut candidates = vec![lo, hi];
    if a > 0.0 {
        let t_star = -b / (2.0 * a);
        if t_star > lo && t_star < hi {
            candidates.push(t_star);
        }
    }
    let mut best_t = lo;
    let mut best_v = f64::INFINITY;
    for &t in &candidates {
        let v = a * t * t + b * t;
        if v < best_v {
            best_v = v;
            best_t = t;
        }
    }
    (best_t, best_v)
}

fn select_step(
    x: &[f64],
    j_h: &[Vec<f64>],
    diag_h: &[f64],
    g_h: &[f64],
    p: &mut [f64],
    p_h: &[f64],
    d: &[f64],
    delta: f64,
    lb: &[f64],
    ub: &[f64],
    theta: f64,
) -> (Vec<f64>, Vec<f64>, f64) {
    let n = x.len();
    let mut p_h = p_h.to_vec();

    // Path already inside bounds → take it (scaled back by θ still for safety).
    let x_trial: Vec<f64> = (0..n).map(|i| x[i] + p[i]).collect();
    if in_bounds(&x_trial, lb, ub) {
        // Soft step-back near bound for differentiability.
        let (to_bound, _) = step_size_to_bound(x, p, lb, ub);
        let scale = if to_bound.is_finite() && to_bound < 1.0 {
            (theta * to_bound).min(1.0)
        } else {
            1.0
        };
        for i in 0..n {
            p[i] *= scale;
            p_h[i] *= scale;
        }
        let p_val = evaluate_quadratic(j_h, g_h, &p_h, diag_h);
        return (p.to_vec(), p_h, -p_val);
    }

    let (p_stride, hits) = step_size_to_bound(x, p, lb, ub);
    // Reflect hat direction at first-hit components.
    let mut r_h = p_h.clone();
    for i in 0..n {
        if hits[i] != 0 {
            r_h[i] = -r_h[i];
        }
    }
    let mut r: Vec<f64> = (0..n).map(|i| d[i] * r_h[i]).collect();

    // Truncate trust-region step to the bound.
    for i in 0..n {
        p[i] *= p_stride;
        p_h[i] *= p_stride;
    }
    let x_on_bound: Vec<f64> = (0..n).map(|i| x[i] + p[i]).collect();

    let to_tr = intersect_trust_region(&p_h, &r_h, delta);
    let (to_bound, _) = step_size_to_bound(&x_on_bound, &r, lb, ub);
    let r_stride = to_bound.min(to_tr);

    let (r_step, r_value) = if r_stride > 0.0 {
        let r_stride_l = (1.0 - theta) * p_stride / r_stride;
        let r_stride_u = if (r_stride - to_bound).abs() < 1e-14 {
            theta * to_bound
        } else {
            to_tr
        };
        if r_stride_l <= r_stride_u {
            let (a, b, _c) = build_quadratic_1d(j_h, g_h, &r_h, diag_h, Some(&p_h));
            let (t, val) = minimize_quadratic_1d(a, b, r_stride_l, r_stride_u);
            for i in 0..n {
                r_h[i] = p_h[i] + t * r_h[i];
                r[i] = d[i] * r_h[i];
            }
            // val is a t²+b t relative to s0; add the s0 quadratic part via evaluate.
            let true_val = evaluate_quadratic(j_h, g_h, &r_h, diag_h);
            let _ = val;
            (r, true_val)
        } else {
            (r, f64::INFINITY)
        }
    } else {
        (r, f64::INFINITY)
    };

    // Correct truncated p to stay strictly interior.
    for i in 0..n {
        p[i] *= theta;
        p_h[i] *= theta;
    }
    let p_value = evaluate_quadratic(j_h, g_h, &p_h, diag_h);

    // Cauchy step along −g_h.
    let mut ag_h: Vec<f64> = g_h.iter().map(|v| -v).collect();
    let mut ag: Vec<f64> = (0..n).map(|i| d[i] * ag_h[i]).collect();
    let ag_norm = l2(&ag_h);
    let to_tr_c = if ag_norm > 0.0 { delta / ag_norm } else { 0.0 };
    let (to_bound_c, _) = step_size_to_bound(x, &ag, lb, ub);
    let ag_hi = if to_bound_c < to_tr_c {
        theta * to_bound_c
    } else {
        to_tr_c
    };
    let (a, b, _) = build_quadratic_1d(j_h, g_h, &ag_h, diag_h, None);
    let (ag_stride, _) = minimize_quadratic_1d(a, b, 0.0, ag_hi.max(0.0));
    for i in 0..n {
        ag_h[i] *= ag_stride;
        ag[i] *= ag_stride;
    }
    let ag_value = evaluate_quadratic(j_h, g_h, &ag_h, diag_h);

    if p_value <= r_value && p_value <= ag_value {
        (p.to_vec(), p_h, -p_value)
    } else if r_value <= p_value && r_value <= ag_value {
        (r_step, r_h, -r_value)
    } else {
        (ag, ag_h, -ag_value)
    }
}

fn update_tr_radius(
    delta: f64,
    actual: f64,
    predicted: f64,
    step_norm: f64,
    bound_hit: bool,
) -> (f64, f64) {
    let ratio = if predicted > 0.0 {
        actual / predicted
    } else if predicted == 0.0 && actual == 0.0 {
        1.0
    } else {
        0.0
    };
    let mut d = delta;
    if ratio < 0.25 {
        d = 0.25 * step_norm.max(1e-16);
    } else if ratio > 0.75 && bound_hit {
        d = (2.0 * d).max(step_norm);
    }
    (d.max(1e-16), ratio)
}

/// Dogleg trust-region step for min ½ p'(J'J+diag)p + g'p, ‖p‖ ≤ Δ.
/// Returns `(p, hit_tr_boundary)`.
fn dogleg_hat(
    j_h: &[Vec<f64>],
    g_h: &[f64],
    diag_h: &[f64],
    delta: f64,
    _alpha: &mut f64,
) -> (Vec<f64>, bool) {
    let n = g_h.len();
    let m = j_h.len();

    // B = J'J + diag; solve B p_gn = -g (Gauss–Newton / Newton).
    let mut bmat = vec![vec![0.0; n]; n];
    for i in 0..m {
        for a in 0..n {
            for c in a..n {
                let v = j_h[i][a] * j_h[i][c];
                bmat[a][c] += v;
                if a != c {
                    bmat[c][a] += v;
                }
            }
        }
    }
    for k in 0..n {
        bmat[k][k] += diag_h[k];
    }
    let mut p_gn: Vec<f64> = g_h.iter().map(|v| -v).collect();
    let gn_ok = solve_spd(&mut bmat, &mut p_gn);
    if gn_ok {
        let gn_norm = l2(&p_gn);
        if gn_norm <= delta {
            return (p_gn, false);
        }
    }

    // Cauchy point: min along -g of the quadratic within the trust region.
    // α = ‖g‖² / (g' B g), p_c = -min(‖g‖·Δ / ‖g‖² wait):
    // p_c = -τ Δ g/‖g‖ with τ = min(1, ‖g‖³ / (Δ g'Bg)).
    let g_norm = l2(g_h);
    if g_norm < 1e-30 {
        return (vec![0.0; n], false);
    }
    // g' B g = ‖J g‖² + g' diag g
    let mut jg = vec![0.0; m];
    for i in 0..m {
        for k in 0..n {
            jg[i] += j_h[i][k] * g_h[k];
        }
    }
    let mut gbg = dot(&jg, &jg);
    for k in 0..n {
        gbg += diag_h[k] * g_h[k] * g_h[k];
    }
    let gbg = gbg.max(1e-30);
    let tau = (1.0_f64).min(g_norm * g_norm * g_norm / (delta * gbg));
    let mut p_c = vec![0.0; n];
    for k in 0..n {
        p_c[k] = -tau * delta * g_h[k] / g_norm;
    }
    let c_norm = l2(&p_c);

    if !gn_ok || c_norm >= delta - 1e-14 {
        // Boundary Cauchy.
        return (p_c, true);
    }

    // Dogleg: intersect p_c → p_gn with the trust-region sphere.
    let mut diff = vec![0.0; n];
    for k in 0..n {
        diff[k] = p_gn[k] - p_c[k];
    }
    // ‖p_c + t diff‖² = Δ²
    let a = dot(&diff, &diff);
    let b = 2.0 * dot(&p_c, &diff);
    let c = dot(&p_c, &p_c) - delta * delta;
    let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
    let t = if a > 0.0 {
        ((-b + disc) / (2.0 * a)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut p = vec![0.0; n];
    for k in 0..n {
        p[k] = p_c[k] + t * diff[k];
    }
    (p, true)
}

fn solve_spd(a: &mut [Vec<f64>], b: &mut [f64]) -> bool {
    let n = b.len();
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
            a[i][j] = 0.0;
        }
    }
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= a[i][k] * b[k];
        }
        b[i] = s / a[i][i];
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in (i + 1)..n {
            s -= a[k][i] * b[k];
        }
        b[i] = s / a[i][i];
    }
    true
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(u, v)| u * v).sum()
}

fn l2(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optim::lsq::LsqAlgorithm;

    #[test]
    fn unbounded_exponential_fit() {
        let xdata: Vec<f64> = (0..=20).map(|i| i as f64 * 0.1).collect();
        let ytrue: Vec<f64> = xdata.iter().map(|&t| 2.5 * (-1.3 * t).exp()).collect();
        let opts = LsqOptions {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            tol_x: 1e-10,
            tol_fun: 1e-12,
            tol_g: 1e-10,
            max_iter: Some(200),
            max_fun_evals: Some(2000),
            ..Default::default()
        };
        let lb = vec![f64::NEG_INFINITY; 2];
        let ub = vec![f64::INFINITY; 2];
        let r = lsq_trr(
            |p| {
                let resid: Vec<f64> = xdata
                    .iter()
                    .zip(&ytrue)
                    .map(|(&t, &y)| p[0] * (p[1] * t).exp() - y)
                    .collect();
                Ok((resid, None))
            },
            &[1.0, -1.0],
            &lb,
            &ub,
            &opts,
        )
        .unwrap();
        assert!((r.x[0] - 2.5).abs() < 1e-5, "a={}", r.x[0]);
        assert!((r.x[1] + 1.3).abs() < 1e-5, "b={}", r.x[1]);
        assert!(r.exitflag > 0);
        assert_eq!(r.algorithm, "trust-region-reflective");
    }

    #[test]
    fn active_upper_bound() {
        // Unconstrained minimizer of (x-5)² is x=5; with ub=1 the bound is active.
        let opts = LsqOptions {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            tol_g: 1e-10,
            tol_x: 1e-10,
            tol_fun: 1e-12,
            ..Default::default()
        };
        let lb = [0.0];
        let ub = [1.0];
        let r = lsq_trr(|p| Ok((vec![p[0] - 5.0], None)), &[0.5], &lb, &ub, &opts).unwrap();
        assert!(
            (r.x[0] - 1.0).abs() < 1e-5,
            "expected active ub, got {}",
            r.x[0]
        );
        assert!(
            r.lambda_upper[0] > 0.0,
            "upper multiplier should be positive"
        );
        assert!(r.exitflag > 0);
    }

    #[test]
    fn active_lower_bound() {
        let opts = LsqOptions {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            tol_g: 1e-10,
            tol_x: 1e-10,
            ..Default::default()
        };
        let lb = [2.0];
        let ub = [10.0];
        let r = lsq_trr(|p| Ok((vec![p[0] - 0.0], None)), &[3.0], &lb, &ub, &opts).unwrap();
        assert!((r.x[0] - 2.0).abs() < 1e-5, "got {}", r.x[0]);
        assert!(r.lambda_lower[0] > 0.0);
    }

    #[test]
    fn matlab_doc_centrifugal_pump_style() {
        // MATLAB lsqnonlin doc: fit y = x1 * exp(x2 * t) starting at [100, -1]
        // with synthetic data from [20, -0.2]-ish — use exact (20, -0.2).
        let t: Vec<f64> = (0..21).map(|i| i as f64).collect();
        let y: Vec<f64> = t.iter().map(|&ti| 20.0 * (-0.2 * ti).exp()).collect();
        let opts = LsqOptions {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            tol_x: 1e-8,
            tol_fun: 1e-8,
            tol_g: 1e-8,
            ..Default::default()
        };
        let lb = vec![f64::NEG_INFINITY; 2];
        let ub = vec![f64::INFINITY; 2];
        let r = lsq_trr(
            |p| {
                Ok((
                    t.iter()
                        .zip(&y)
                        .map(|(&ti, &yi)| p[0] * (p[1] * ti).exp() - yi)
                        .collect(),
                    None,
                ))
            },
            &[100.0, -1.0],
            &lb,
            &ub,
            &opts,
        )
        .unwrap();
        assert!((r.x[0] - 20.0).abs() < 1e-4, "x1={}", r.x[0]);
        assert!((r.x[1] + 0.2).abs() < 1e-4, "x2={}", r.x[1]);
    }

    /// Timing probe: TRR vs LM on a bounded exponential fit (prints via eprintln).
    #[test]
    fn trr_vs_lm_timing_probe() {
        use crate::optim::lsq::lsqnonlin;
        use std::time::Instant;

        let t: Vec<f64> = (0..80).map(|i| i as f64 * 0.05).collect();
        let y: Vec<f64> = t
            .iter()
            .map(|&ti| 1.15 * (1.0 - (-ti / 0.42).exp()))
            .collect();
        let resid = |p: &[f64]| -> Result<(Vec<f64>, Option<Vec<Vec<f64>>>), _> {
            Ok((
                t.iter()
                    .zip(&y)
                    .map(|(&ti, &yi)| p[0] * (1.0 - (-ti / p[1]).exp()) - yi)
                    .collect(),
                None,
            ))
        };
        let lb = [0.0, 0.01];
        let ub = [1.0, 2.0]; // K ≤ 1 forces the active upper bound
        let x0 = [0.8, 0.2];

        let opts_trr = LsqOptions {
            algorithm: LsqAlgorithm::TrustRegionReflective,
            max_fun_evals: Some(5_000),
            max_iter: Some(1_000),
            ..Default::default()
        };
        let mut opts_lm = opts_trr.clone();
        opts_lm.algorithm = LsqAlgorithm::LevenbergMarquardt;

        // Warm-up
        let _ = lsqnonlin(resid, &x0, Some(&lb), Some(&ub), &opts_trr).unwrap();
        let _ = lsqnonlin(resid, &x0, Some(&lb), Some(&ub), &opts_lm).unwrap();

        const N: u32 = 40;
        let t0 = Instant::now();
        let mut last_trr = None;
        for _ in 0..N {
            last_trr = Some(lsqnonlin(resid, &x0, Some(&lb), Some(&ub), &opts_trr).unwrap());
        }
        let trr_ms = t0.elapsed().as_secs_f64() * 1e3 / f64::from(N);

        let t1 = Instant::now();
        let mut last_lm = None;
        for _ in 0..N {
            last_lm = Some(lsqnonlin(resid, &x0, Some(&lb), Some(&ub), &opts_lm).unwrap());
        }
        let lm_ms = t1.elapsed().as_secs_f64() * 1e3 / f64::from(N);

        let trr = last_trr.unwrap();
        let lm = last_lm.unwrap();
        eprintln!(
            "TRR vs LM (bounded servo fit, avg of {N}): TRR {trr_ms:.3} ms \
             (exit={}, iters={}, fcnt={}) | LM {lm_ms:.3} ms \
             (exit={}, iters={}, fcnt={})",
            trr.exitflag, trr.iterations, trr.func_count, lm.exitflag, lm.iterations, lm.func_count
        );
        assert!((trr.x[0] - 1.0).abs() < 1e-4, "TRR K={}", trr.x[0]);
        assert!((lm.x[0] - 1.0).abs() < 1e-4, "LM K={}", lm.x[0]);
    }
}
