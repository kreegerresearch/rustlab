//! Adaptive RK drivers: Dormand–Prince 5(4) (`ode45`) and Bogacki–Shampine
//! 3(2) (`ode23`).

use crate::error::CoreError;
use crate::ode::dense::{bs32_interp, dp54_interp};
use crate::ode::events::{locate_events, EventSpec};

/// Which embedded pair to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OdeSolver {
    /// Dormand–Prince 5(4) — MATLAB `ode45`.
    Dp54,
    /// Bogacki–Shampine 3(2) — MATLAB `ode23`.
    Bs32,
}

/// Options matching a subset of MATLAB `odeset`.
#[derive(Debug, Clone)]
pub struct OdeOptions {
    pub rel_tol: f64,
    /// Scalar or per-component absolute tolerance.
    pub abs_tol: Vec<f64>,
    pub max_step: Option<f64>,
    pub initial_step: Option<f64>,
    /// Output refinement factor. `None` → solver default (4 for DP54, 1 for BS32).
    pub refine: Option<usize>,
}

impl Default for OdeOptions {
    fn default() -> Self {
        Self {
            rel_tol: 1e-3,
            abs_tol: vec![1e-6],
            max_step: None,
            initial_step: None,
            refine: None,
        }
    }
}

/// Integration result. `y` is stored as `nt` rows of length `n` (MATLAB:
/// each row of `y` is a time sample).
#[derive(Debug, Clone)]
pub struct OdeResult {
    pub t: Vec<f64>,
    pub y: Vec<Vec<f64>>,
    pub te: Vec<f64>,
    pub ye: Vec<Vec<f64>>,
    pub ie: Vec<usize>,
}

/// Integrate with Dormand–Prince 5(4).
pub fn ode45<F>(
    f: F,
    tspan: &[f64],
    y0: &[f64],
    opts: &OdeOptions,
    events: Option<&mut dyn FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError>>,
) -> Result<OdeResult, CoreError>
where
    F: FnMut(f64, &[f64]) -> Result<Vec<f64>, CoreError>,
{
    integrate(OdeSolver::Dp54, f, tspan, y0, opts, events)
}

/// Integrate with Bogacki–Shampine 3(2).
pub fn ode23<F>(
    f: F,
    tspan: &[f64],
    y0: &[f64],
    opts: &OdeOptions,
    events: Option<&mut dyn FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError>>,
) -> Result<OdeResult, CoreError>
where
    F: FnMut(f64, &[f64]) -> Result<Vec<f64>, CoreError>,
{
    integrate(OdeSolver::Bs32, f, tspan, y0, opts, events)
}

fn integrate<F>(
    solver: OdeSolver,
    mut f: F,
    tspan: &[f64],
    y0: &[f64],
    opts: &OdeOptions,
    mut events: Option<&mut dyn FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError>>,
) -> Result<OdeResult, CoreError>
where
    F: FnMut(f64, &[f64]) -> Result<Vec<f64>, CoreError>,
{
    if tspan.len() < 2 {
        return Err(CoreError::InvalidParameter(
            "ode: tspan must have at least 2 elements".into(),
        ));
    }
    let n = y0.len();
    if n == 0 {
        return Err(CoreError::InvalidParameter(
            "ode: y0 must be non-empty".into(),
        ));
    }
    for &v in y0 {
        if !v.is_finite() {
            return Err(CoreError::InvalidParameter("ode: y0 must be finite".into()));
        }
    }
    if !(opts.rel_tol > 0.0 && opts.rel_tol.is_finite()) {
        return Err(CoreError::InvalidParameter(
            "ode: RelTol must be positive and finite".into(),
        ));
    }
    let abs_tol = normalize_atol(n, &opts.abs_tol)?;

    let t_dir = (tspan[tspan.len() - 1] - tspan[0]).signum();
    if t_dir == 0.0 {
        return Err(CoreError::InvalidParameter(
            "ode: tspan endpoints must differ".into(),
        ));
    }
    for w in tspan.windows(2) {
        if (w[1] - w[0]).signum() != t_dir && (w[1] - w[0]) != 0.0 {
            return Err(CoreError::InvalidParameter(
                "ode: tspan must be monotonic".into(),
            ));
        }
    }

    let refine = opts.refine.unwrap_or(match solver {
        OdeSolver::Dp54 => 4,
        OdeSolver::Bs32 => 1,
    });
    if refine == 0 {
        return Err(CoreError::InvalidParameter(
            "ode: Refine must be a positive integer".into(),
        ));
    }

    let output_times: Option<Vec<f64>> = if tspan.len() > 2 {
        Some(tspan.to_vec())
    } else {
        None
    };

    let t0 = tspan[0];
    let tf = tspan[tspan.len() - 1];
    let span = (tf - t0).abs();
    let max_step = opts.max_step.unwrap_or(span).abs().max(f64::MIN_POSITIVE);

    let mut t = t0;
    let mut y = y0.to_vec();
    let mut k1 = f(t, &y)?;
    check_f(n, &k1, "ode")?;

    let mut h = opts.initial_step.unwrap_or_else(|| {
        initial_step(
            span,
            max_step,
            &y,
            &k1,
            opts.rel_tol,
            &abs_tol,
            match solver {
                OdeSolver::Dp54 => 5,
                OdeSolver::Bs32 => 3,
            },
        )
    });
    h = h.abs().min(max_step) * t_dir;

    let mut ts = vec![t];
    let mut ys = vec![y.clone()];
    let mut te = Vec::new();
    let mut ye = Vec::new();
    let mut ie = Vec::new();

    let mut ev_prev = if let Some(ev) = events.as_mut() {
        Some(ev(t, &y)?)
    } else {
        None
    };

    let mut out_idx = 1usize; // next index into output_times
    let order = match solver {
        OdeSolver::Dp54 => 5.0,
        OdeSolver::Bs32 => 3.0,
    };

    let mut rejected = 0usize;
    let mut accepted = 0usize;
    let mut stopped_on_event = false;

    while (t - tf) * t_dir < 0.0 {
        // Don't step past tf.
        if (t + h - tf) * t_dir > 0.0 {
            h = tf - t;
        }
        if h.abs() < 10.0 * f64::EPSILON * (1.0 + t.abs()) {
            break;
        }

        let step = match solver {
            OdeSolver::Dp54 => dp54_step(&mut f, t, &y, h, &k1)?,
            OdeSolver::Bs32 => bs32_step(&mut f, t, &y, h, &k1)?,
        };

        let err = scaled_error(&step.y_err, &y, &step.y_new, opts.rel_tol, &abs_tol);
        let accept = err <= 1.0;
        // Step-size update (Hairer).
        let fac = if accept { 5.0 } else { 1.0 };
        let factor = if err == 0.0 {
            fac
        } else {
            (0.9 * err.powf(-1.0 / (order + 1.0))).max(0.2).min(fac)
        };

        if !accept {
            h *= factor;
            rejected += 1;
            if rejected > 100_000 {
                return Err(CoreError::InvalidParameter(
                    "ode: step size repeatedly rejected — check tolerances or stiffness".into(),
                ));
            }
            continue;
        }
        rejected = 0;
        accepted += 1;

        let t_new = t + h;
        let y_new = step.y_new;
        let k_stages = step.stages; // includes FSAL last stage
        let k_fsal = k_stages.last().unwrap().clone();

        // Dense interpolant over this accepted step.
        let y_at_start = y.clone();
        let y_at_end = y_new.clone();
        let h_step = h;
        let stages = k_stages;
        let interp = |theta: f64| -> Vec<f64> {
            match solver {
                OdeSolver::Dp54 => dp54_interp(theta, &y_at_start, h_step, &stages),
                OdeSolver::Bs32 => bs32_interp(
                    theta,
                    &y_at_start,
                    &y_at_end,
                    h_step,
                    &stages[0],
                    stages.last().unwrap(),
                ),
            }
        };

        // Events.
        let mut stop = false;
        if let (Some(ev), Some(prev)) = (events.as_mut(), ev_prev.as_ref()) {
            let (hits, terminal) =
                locate_events(t, t_new, prev, |tt, yy| ev(tt, yy), |th| interp(th))?;
            for hit in &hits {
                te.push(hit.t);
                ye.push(hit.y.clone());
                ie.push(hit.index);
            }
            if terminal {
                if let Some(hit) = hits.first() {
                    push_output(
                        &mut ts,
                        &mut ys,
                        hit.t,
                        &hit.y,
                        output_times.as_deref(),
                        &mut out_idx,
                        refine,
                        t,
                        h_step,
                        &interp,
                        true,
                    );
                    stop = true;
                    stopped_on_event = true;
                    t = hit.t;
                    y = hit.y.clone();
                }
            }
            if !stop {
                ev_prev = Some(ev(t_new, &y_new)?);
            }
        }

        if stop {
            break;
        }

        // Output samples.
        push_output(
            &mut ts,
            &mut ys,
            t_new,
            &y_new,
            output_times.as_deref(),
            &mut out_idx,
            refine,
            t,
            h_step,
            &interp,
            false,
        );

        t = t_new;
        y = y_new;
        k1 = k_fsal;
        h = (h * factor).abs().min(max_step) * t_dir;

        if accepted > 10_000_000 {
            return Err(CoreError::InvalidParameter(
                "ode: exceeded internal step budget".into(),
            ));
        }
    }

    // Ensure final time is present when using two-point tspan — but not
    // after a terminal event, where MATLAB stops at `te` (no pad to `tf`).
    if !stopped_on_event {
        if output_times.is_none() {
            if let Some(&last_t) = ts.last() {
                if (last_t - tf).abs() > 1e-12 * (1.0 + tf.abs()) {
                    ts.push(tf);
                    ys.push(y);
                } else {
                    // Snap.
                    let last = ts.len() - 1;
                    ts[last] = tf;
                    ys[last] = y;
                }
            }
        } else {
            // Fill any remaining requested output times by holding the final state
            // (should already be filled by push_output as we hit them).
            while out_idx < tspan.len() {
                ts.push(tspan[out_idx]);
                ys.push(y.clone());
                out_idx += 1;
            }
        }
    }

    Ok(OdeResult {
        t: ts,
        y: ys,
        te,
        ye,
        ie,
    })
}

struct StepResult {
    y_new: Vec<f64>,
    y_err: Vec<f64>,
    /// Stage derivatives, last is FSAL f(t+h, y_new).
    stages: Vec<Vec<f64>>,
}

fn dp54_step<F>(f: &mut F, t: f64, y: &[f64], h: f64, k1: &[f64]) -> Result<StepResult, CoreError>
where
    F: FnMut(f64, &[f64]) -> Result<Vec<f64>, CoreError>,
{
    let n = y.len();
    // Butcher tableau (Dormand–Prince RK5(4)7M).
    const C: [f64; 7] = [0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
    const A: [[f64; 6]; 6] = [
        [1.0 / 5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
        [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
        [
            19372.0 / 6561.0,
            -25360.0 / 2187.0,
            64448.0 / 6561.0,
            -212.0 / 729.0,
            0.0,
            0.0,
        ],
        [
            9017.0 / 3168.0,
            -355.0 / 33.0,
            46732.0 / 5247.0,
            49.0 / 176.0,
            -5103.0 / 18656.0,
            0.0,
        ],
        [
            35.0 / 384.0,
            0.0,
            500.0 / 1113.0,
            125.0 / 192.0,
            -2187.0 / 6784.0,
            11.0 / 84.0,
        ],
    ];
    const B5: [f64; 7] = [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
        0.0,
    ];
    const B4: [f64; 7] = [
        5179.0 / 57600.0,
        0.0,
        7571.0 / 16695.0,
        393.0 / 640.0,
        -92097.0 / 339200.0,
        187.0 / 2100.0,
        1.0 / 40.0,
    ];

    let mut k = vec![k1.to_vec()];
    for stage in 1..6 {
        let mut yy = y.to_vec();
        for j in 0..stage {
            let a = A[stage - 1][j];
            if a == 0.0 {
                continue;
            }
            for i in 0..n {
                yy[i] += h * a * k[j][i];
            }
        }
        let ki = f(t + C[stage] * h, &yy)?;
        check_f(n, &ki, "ode45")?;
        k.push(ki);
    }
    // y5 using B5 (stages 0..5); k6 is FSAL at the new point.
    let mut y5 = y.to_vec();
    for j in 0..6 {
        let b = B5[j];
        if b == 0.0 {
            continue;
        }
        for i in 0..n {
            y5[i] += h * b * k[j][i];
        }
    }
    let k7 = f(t + h, &y5)?;
    check_f(n, &k7, "ode45")?;
    k.push(k7);

    let mut y_err = vec![0.0; n];
    for j in 0..7 {
        let e = B5[j] - B4[j];
        for i in 0..n {
            y_err[i] += h * e * k[j][i];
        }
    }
    Ok(StepResult {
        y_new: y5,
        y_err,
        stages: k,
    })
}

fn bs32_step<F>(f: &mut F, t: f64, y: &[f64], h: f64, k1: &[f64]) -> Result<StepResult, CoreError>
where
    F: FnMut(f64, &[f64]) -> Result<Vec<f64>, CoreError>,
{
    let n = y.len();
    // Bogacki–Shampine:
    // k2 = f(t+h/2, y + h/2 k1)
    // k3 = f(t+3h/4, y + 3h/4 k2)
    // y3 = y + h (2/9 k1 + 1/3 k2 + 4/9 k3)
    // k4 = f(t+h, y3)  (FSAL)
    // y2 = y + h (7/24 k1 + 1/4 k2 + 1/3 k3 + 1/8 k4)
    let mut y2s = y.to_vec();
    for i in 0..n {
        y2s[i] += 0.5 * h * k1[i];
    }
    let k2 = f(t + 0.5 * h, &y2s)?;
    check_f(n, &k2, "ode23")?;

    let mut y3s = y.to_vec();
    for i in 0..n {
        y3s[i] += 0.75 * h * k2[i];
    }
    let k3 = f(t + 0.75 * h, &y3s)?;
    check_f(n, &k3, "ode23")?;

    let mut y3 = y.to_vec();
    for i in 0..n {
        y3[i] += h * (2.0 / 9.0 * k1[i] + 1.0 / 3.0 * k2[i] + 4.0 / 9.0 * k3[i]);
    }
    let k4 = f(t + h, &y3)?;
    check_f(n, &k4, "ode23")?;

    let mut y2 = y.to_vec();
    for i in 0..n {
        y2[i] += h * (7.0 / 24.0 * k1[i] + 0.25 * k2[i] + 1.0 / 3.0 * k3[i] + 0.125 * k4[i]);
    }
    let mut y_err = vec![0.0; n];
    for i in 0..n {
        y_err[i] = y3[i] - y2[i];
    }
    Ok(StepResult {
        y_new: y3,
        y_err,
        stages: vec![k1.to_vec(), k2, k3, k4],
    })
}

fn push_output<I>(
    ts: &mut Vec<f64>,
    ys: &mut Vec<Vec<f64>>,
    t_new: f64,
    y_new: &[f64],
    output_times: Option<&[f64]>,
    out_idx: &mut usize,
    refine: usize,
    t_old: f64,
    h: f64,
    interp: &I,
    terminal_cut: bool,
) where
    I: Fn(f64) -> Vec<f64>,
{
    if let Some(times) = output_times {
        while *out_idx < times.len() {
            let t_req = times[*out_idx];
            let past = if h >= 0.0 {
                t_req > t_new + 1e-15 * (1.0 + t_new.abs())
            } else {
                t_req < t_new - 1e-15 * (1.0 + t_new.abs())
            };
            if past {
                break;
            }
            let at_end = (t_req - t_new).abs() <= 1e-14 * (1.0 + t_new.abs());
            if at_end {
                ts.push(t_new);
                ys.push(y_new.to_vec());
            } else {
                let theta = (t_req - t_old) / h;
                ts.push(t_req);
                ys.push(interp(theta.clamp(0.0, 1.0)));
            }
            *out_idx += 1;
        }
        return;
    }

    // Two-point tspan: Refine subdivides each accepted step.
    if refine <= 1 || terminal_cut {
        // Avoid duplicating the starting point.
        if ts.last().is_none_or(|lt| (*lt - t_new).abs() > 0.0) {
            ts.push(t_new);
            ys.push(y_new.to_vec());
        }
        return;
    }
    for r in 1..refine {
        let theta = r as f64 / refine as f64;
        let tt = t_old + theta * h;
        ts.push(tt);
        ys.push(interp(theta));
    }
    ts.push(t_new);
    ys.push(y_new.to_vec());
}

fn scaled_error(err: &[f64], y: &[f64], y_new: &[f64], rtol: f64, atol: &[f64]) -> f64 {
    let n = err.len();
    let mut acc = 0.0;
    for i in 0..n {
        let sc = atol[i].max(rtol * y[i].abs().max(y_new[i].abs()));
        let e = err[i] / sc;
        acc += e * e;
    }
    (acc / n as f64).sqrt()
}

fn initial_step(
    span: f64,
    max_step: f64,
    y: &[f64],
    f0: &[f64],
    rtol: f64,
    atol: &[f64],
    _order: i32,
) -> f64 {
    // Hairer-style crude guess (positive magnitude; caller applies direction).
    let mut d0 = 0.0;
    let mut d1 = 0.0;
    let n = y.len();
    for i in 0..n {
        let sc = atol[i].max(rtol * y[i].abs());
        d0 += (y[i] / sc).powi(2);
        d1 += (f0[i] / sc).powi(2);
    }
    d0 = (d0 / n as f64).sqrt();
    d1 = (d1 / n as f64).sqrt();
    let h0 = if d0 < 1e-5 || d1 < 1e-5 {
        1e-6
    } else {
        0.01 * d0 / d1
    };
    h0.min(span).min(max_step).max(1e-12)
}

fn normalize_atol(n: usize, atol: &[f64]) -> Result<Vec<f64>, CoreError> {
    if atol.len() == 1 {
        if !(atol[0] >= 0.0 && atol[0].is_finite()) {
            return Err(CoreError::InvalidParameter(
                "ode: AbsTol must be nonnegative and finite".into(),
            ));
        }
        return Ok(vec![atol[0]; n]);
    }
    if atol.len() != n {
        return Err(CoreError::InvalidParameter(format!(
            "ode: AbsTol length {} must be 1 or match y0 length {n}",
            atol.len()
        )));
    }
    for &a in atol {
        if !(a >= 0.0 && a.is_finite()) {
            return Err(CoreError::InvalidParameter(
                "ode: AbsTol must be nonnegative and finite".into(),
            ));
        }
    }
    Ok(atol.to_vec())
}

fn check_f(n: usize, f: &[f64], who: &str) -> Result<(), CoreError> {
    if f.len() != n {
        return Err(CoreError::InvalidParameter(format!(
            "{who}: f(t,y) returned length {}, expected {n}",
            f.len()
        )));
    }
    for &v in f {
        if !v.is_finite() {
            return Err(CoreError::InvalidParameter(format!(
                "{who}: f(t,y) returned a non-finite derivative"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ode::events::EventSpec;

    #[test]
    fn exponential_decay_ode45() {
        let opts = OdeOptions::default();
        let r = ode45(|_t, y| Ok(vec![-y[0]]), &[0.0, 1.0], &[1.0], &opts, None).unwrap();
        let yend = r.y.last().unwrap()[0];
        let err = (yend - (-1.0_f64).exp()).abs();
        assert!(err < 5e-3, "yend={yend} err={err}");
        assert!((r.t[0] - 0.0).abs() < 1e-15);
        assert!((r.t.last().unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn exponential_decay_tspan_grid() {
        let tspan: Vec<f64> = (0..=10).map(|i| i as f64 * 0.1).collect();
        let r = ode45(
            |_t, y| Ok(vec![-y[0]]),
            &tspan,
            &[1.0],
            &OdeOptions::default(),
            None,
        )
        .unwrap();
        assert_eq!(r.t.len(), tspan.len());
        for (t, y) in r.t.iter().zip(&r.y) {
            let err = (y[0] - (-t).exp()).abs();
            assert!(err < 5e-3, "t={t} y={} err={err}", y[0]);
        }
    }

    #[test]
    fn ode23_decay() {
        let r = ode23(
            |_t, y| Ok(vec![-y[0]]),
            &[0.0, 1.0],
            &[1.0],
            &OdeOptions::default(),
            None,
        )
        .unwrap();
        let yend = r.y.last().unwrap()[0];
        assert!((yend - (-1.0_f64).exp()).abs() < 5e-3);
    }

    #[test]
    fn van_der_pol_runs() {
        let f = |_t: f64, y: &[f64]| Ok(vec![y[1], (1.0 - y[0] * y[0]) * y[1] - y[0]]);
        let r = ode45(f, &[0.0, 20.0], &[2.0, 0.0], &OdeOptions::default(), None).unwrap();
        assert!(r.t.len() > 10);
        assert!(r.y.last().unwrap()[0].is_finite());
    }

    #[test]
    fn bouncing_ball_event() {
        let f = |_t: f64, y: &[f64]| Ok(vec![y[1], -9.8]);
        let mut ev = |_t: f64, y: &[f64]| {
            Ok(vec![EventSpec {
                value: y[0],
                isterminal: true,
                direction: -1,
            }])
        };
        let opts = OdeOptions {
            rel_tol: 1e-6,
            abs_tol: vec![1e-8],
            ..Default::default()
        };
        let r = ode45(f, &[0.0, 10.0], &[10.0, 0.0], &opts, Some(&mut ev)).unwrap();
        assert_eq!(r.te.len(), 1);
        let exact = (2.0 * 10.0 / 9.8_f64).sqrt();
        assert!(
            (r.te[0] - exact).abs() < 1e-4,
            "te={} exact={exact}",
            r.te[0]
        );
        assert_eq!(r.ie[0], 1);
        assert!(r.ye[0][0].abs() < 1e-3);
        // Terminal event must stop the integration (MATLAB).
        assert!(
            (r.t.last().unwrap() - r.te[0]).abs() < 1e-9,
            "t_end={} te={}",
            r.t.last().unwrap(),
            r.te[0]
        );
    }

    #[test]
    fn bouncing_ball_from_ground() {
        // Launch from y = 0 with upward velocity — large adaptive steps made
        // plain regula falsi stagnate (Illinois fix in events.rs).
        let f = |_t: f64, y: &[f64]| Ok(vec![y[1], -9.81]);
        let mut ev = |_t: f64, y: &[f64]| {
            Ok(vec![EventSpec {
                value: y[0],
                isterminal: true,
                direction: -1,
            }])
        };
        let opts = OdeOptions {
            rel_tol: 1e-6,
            abs_tol: vec![1e-8],
            ..Default::default()
        };
        let r = ode45(f, &[0.0, 5.0], &[0.0, 10.0], &opts, Some(&mut ev)).unwrap();
        let exact = 2.0 * 10.0 / 9.81;
        assert_eq!(r.te.len(), 1, "te={:?}", r.te);
        assert!(
            (r.te[0] - exact).abs() < 1e-4,
            "te={} exact={exact}",
            r.te[0]
        );
        assert!(r.ye[0][0].abs() < 1e-3, "ye={:?}", r.ye[0]);
        assert!((r.t.last().unwrap() - r.te[0]).abs() < 1e-9);
    }
}
