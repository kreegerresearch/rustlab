//! Nelder–Mead simplex search matching MATLAB `fminsearch` (Lagarias et al.).
//!
//! Initial simplex: for each coordinate `i`, displace `x0(i)` by `5%` of
//! `|x0(i)|`, or by `0.00025` when `x0(i) == 0` (MATLAB's rule).
//! Coefficients: ρ = 1 (reflect), χ = 2 (expand), γ = ½ (contract), σ = ½
//! (shrink). Stops when **both** TolX and TolFun are satisfied (or when
//! MaxIter / MaxFunEvals is hit).

use crate::error::CoreError;

/// Options for [`fminsearch`]. Defaults match MATLAB `optimset` for fminsearch.
#[derive(Debug, Clone)]
pub struct FminsearchOptions {
    /// Termination tolerance on `x` (default `1e-4`).
    pub tol_x: f64,
    /// Termination tolerance on the function value (default `1e-4`).
    pub tol_fun: f64,
    /// Maximum iterations. `None` → `200 * n`.
    pub max_iter: Option<usize>,
    /// Maximum function evaluations. `None` → `200 * n`.
    pub max_fun_evals: Option<usize>,
}

impl Default for FminsearchOptions {
    fn default() -> Self {
        Self {
            tol_x: 1e-4,
            tol_fun: 1e-4,
            max_iter: None,
            max_fun_evals: None,
        }
    }
}

/// Result of [`fminsearch`].
#[derive(Debug, Clone)]
pub struct FminsearchResult {
    /// Best point found.
    pub x: Vec<f64>,
    /// `f(x)`.
    pub fval: f64,
    /// `1` converged, `0` exhausted MaxIter / MaxFunEvals.
    pub exitflag: i32,
    pub iterations: usize,
    pub func_count: usize,
    pub message: &'static str,
}

/// Minimize a real scalar objective with Nelder–Mead.
///
/// `fun` must return a finite real. Complex / NaN / Inf abort with
/// [`CoreError::InvalidParameter`].
pub fn fminsearch<F>(
    mut fun: F,
    x0: &[f64],
    opts: &FminsearchOptions,
) -> Result<FminsearchResult, CoreError>
where
    F: FnMut(&[f64]) -> Result<f64, CoreError>,
{
    let n = x0.len();
    if n == 0 {
        return Err(CoreError::InvalidParameter(
            "fminsearch: x0 must be non-empty".into(),
        ));
    }
    for (i, &v) in x0.iter().enumerate() {
        if !v.is_finite() {
            return Err(CoreError::InvalidParameter(format!(
                "fminsearch: x0({i}) is not finite"
            )));
        }
    }
    if !(opts.tol_x >= 0.0 && opts.tol_x.is_finite())
        || !(opts.tol_fun >= 0.0 && opts.tol_fun.is_finite())
    {
        return Err(CoreError::InvalidParameter(
            "fminsearch: TolX and TolFun must be nonnegative and finite".into(),
        ));
    }

    let max_iter = opts.max_iter.unwrap_or(200 * n);
    let max_fun = opts.max_fun_evals.unwrap_or(200 * n);

    // Simplex of n+1 points. Row 0 is x0; row i (i≥1) displaces coordinate i-1.
    let mut simplex: Vec<Vec<f64>> = Vec::with_capacity(n + 1);
    simplex.push(x0.to_vec());
    for i in 0..n {
        let mut p = x0.to_vec();
        let xi = x0[i];
        p[i] = if xi != 0.0 { xi * 1.05 } else { 0.00025 };
        simplex.push(p);
    }

    let mut fvals = Vec::with_capacity(n + 1);
    for p in &simplex {
        fvals.push(eval_finite(&mut fun, p)?);
    }
    let mut func_count = n + 1;
    let mut iterations = 0;

    // Lagarias coefficients.
    const RHO: f64 = 1.0;
    const CHI: f64 = 2.0;
    const GAMMA: f64 = 0.5;
    const SIGMA: f64 = 0.5;

    loop {
        // Order simplex by ascending f.
        let mut order: Vec<usize> = (0..=n).collect();
        order.sort_by(|&a, &b| {
            fvals[a]
                .partial_cmp(&fvals[b])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        // Reorder in place via permutation.
        {
            let s_tmp: Vec<Vec<f64>> = order.iter().map(|&i| simplex[i].clone()).collect();
            let f_tmp: Vec<f64> = order.iter().map(|&i| fvals[i]).collect();
            simplex = s_tmp;
            fvals = f_tmp;
        }

        // Stopping: both TolX and TolFun (MATLAB).
        let f1 = fvals[0];
        let mut max_x_diff = 0.0_f64;
        let mut max_f_diff = 0.0_f64;
        for i in 1..=n {
            max_f_diff = max_f_diff.max((fvals[i] - f1).abs());
            for j in 0..n {
                max_x_diff = max_x_diff.max((simplex[i][j] - simplex[0][j]).abs());
            }
        }
        let size_x = simplex[0]
            .iter()
            .map(|v| v.abs())
            .fold(0.0_f64, f64::max)
            .max(1.0);
        if max_x_diff <= opts.tol_x * size_x && max_f_diff <= opts.tol_fun * (1.0 + f1.abs()) {
            return Ok(FminsearchResult {
                x: simplex[0].clone(),
                fval: f1,
                exitflag: 1,
                iterations,
                func_count,
                message: "Optimization terminated: both TolX and TolFun satisfied.",
            });
        }
        if iterations >= max_iter || func_count >= max_fun {
            return Ok(FminsearchResult {
                x: simplex[0].clone(),
                fval: f1,
                exitflag: 0,
                iterations,
                func_count,
                message: "Exiting: Maximum number of iterations or function evaluations reached.",
            });
        }

        iterations += 1;

        // Centroid of the best n points (exclude worst = index n).
        let mut m = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                m[j] += simplex[i][j];
            }
        }
        for j in 0..n {
            m[j] /= n as f64;
        }

        // Reflect: r = m + ρ (m − x_worst)
        let mut r = vec![0.0; n];
        for j in 0..n {
            r[j] = m[j] + RHO * (m[j] - simplex[n][j]);
        }
        let fr = eval_finite(&mut fun, &r)?;
        func_count += 1;

        if fr < fvals[0] {
            // Expand: s = m + χ (m − x_worst) = m + χ/ρ (r − m) with ρ=1 → m + χ(r−m)
            // MATLAB: s = m + 2(m − x_{n+1}) = m + χ (m − x_worst) with χ=2.
            let mut s = vec![0.0; n];
            for j in 0..n {
                s[j] = m[j] + CHI * (m[j] - simplex[n][j]);
            }
            let fs = eval_finite(&mut fun, &s)?;
            func_count += 1;
            if fs < fr {
                simplex[n] = s;
                fvals[n] = fs;
            } else {
                simplex[n] = r;
                fvals[n] = fr;
            }
            continue;
        }

        if fr < fvals[n - 1] {
            // Accept reflection.
            simplex[n] = r;
            fvals[n] = fr;
            continue;
        }

        // Contraction.
        if fr < fvals[n] {
            // Outside contraction: c = m + γ (r − m)
            let mut c = vec![0.0; n];
            for j in 0..n {
                c[j] = m[j] + GAMMA * (r[j] - m[j]);
            }
            let fc = eval_finite(&mut fun, &c)?;
            func_count += 1;
            if fc < fr {
                simplex[n] = c;
                fvals[n] = fc;
                continue;
            }
        } else {
            // Inside contraction: cc = m + γ (x_worst − m)
            let mut cc = vec![0.0; n];
            for j in 0..n {
                cc[j] = m[j] + GAMMA * (simplex[n][j] - m[j]);
            }
            let fcc = eval_finite(&mut fun, &cc)?;
            func_count += 1;
            if fcc < fvals[n] {
                simplex[n] = cc;
                fvals[n] = fcc;
                continue;
            }
        }

        // Shrink toward best.
        for i in 1..=n {
            for j in 0..n {
                simplex[i][j] = simplex[0][j] + SIGMA * (simplex[i][j] - simplex[0][j]);
            }
            fvals[i] = eval_finite(&mut fun, &simplex[i])?;
            func_count += 1;
            if func_count >= max_fun {
                break;
            }
        }
    }
}

fn eval_finite<F>(fun: &mut F, x: &[f64]) -> Result<f64, CoreError>
where
    F: FnMut(&[f64]) -> Result<f64, CoreError>,
{
    let v = fun(x)?;
    if !v.is_finite() {
        return Err(CoreError::InvalidParameter(
            "fminsearch: objective returned a non-finite value".into(),
        ));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rosen(x: &[f64]) -> Result<f64, CoreError> {
        let a = x[1] - x[0] * x[0];
        let b = 1.0 - x[0];
        Ok(100.0 * a * a + b * b)
    }

    #[test]
    fn rosenbrock_default_tol() {
        let r = fminsearch(rosen, &[-1.2, 1.0], &FminsearchOptions::default()).unwrap();
        assert_eq!(r.exitflag, 1);
        assert!((r.x[0] - 1.0).abs() < 2e-4, "x0={}", r.x[0]);
        assert!((r.x[1] - 1.0).abs() < 2e-4, "x1={}", r.x[1]);
        assert!(r.fval < 1e-7, "fval={}", r.fval);
    }

    #[test]
    fn rosenbrock_tight() {
        let opts = FminsearchOptions {
            tol_x: 1e-8,
            tol_fun: 1e-8,
            max_iter: Some(10_000),
            max_fun_evals: Some(20_000),
        };
        let r = fminsearch(rosen, &[-1.2, 1.0], &opts).unwrap();
        assert_eq!(r.exitflag, 1);
        assert!((r.x[0] - 1.0).abs() < 1e-6);
        assert!((r.x[1] - 1.0).abs() < 1e-6);
        assert!(r.fval < 1e-12);
    }

    #[test]
    fn scalar_quadratic() {
        let r = fminsearch(
            |x| Ok((x[0] - 3.0).powi(2)),
            &[0.0],
            &FminsearchOptions::default(),
        )
        .unwrap();
        assert!((r.x[0] - 3.0).abs() < 1e-3);
    }

    #[test]
    fn empty_x0_errors() {
        assert!(fminsearch(|_| Ok(0.0), &[], &FminsearchOptions::default()).is_err());
    }
}
