//! Event detection for ODE solvers.
//!
//! An event function returns, for each event component, a continuous
//! `value`, an `isterminal` flag (nonzero → stop), and a `direction`
//! (`−1` / `0` / `+1`). Roots are refined by dense-output interpolation.

use crate::error::CoreError;

/// One recorded event crossing.
#[derive(Debug, Clone)]
pub struct EventHit {
    pub t: f64,
    pub y: Vec<f64>,
    /// 1-based event index (MATLAB `ie`).
    pub index: usize,
}

/// Spec for a single event channel after evaluating the event function.
#[derive(Debug, Clone, Copy)]
pub struct EventSpec {
    pub value: f64,
    pub isterminal: bool,
    pub direction: i8,
}

/// Evaluate events at `(t, y)`. Returns one [`EventSpec`] per channel.
pub type EventFn<'a> = dyn FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError> + 'a;

/// Locate event roots on `[t0, t1]` given values at the endpoints and a
/// dense interpolant `interp(θ)` for `θ ∈ [0, 1]`.
pub fn locate_events<I, E>(
    t0: f64,
    t1: f64,
    y0_events: &[EventSpec],
    mut eval_at: E,
    mut interp: I,
) -> Result<(Vec<EventHit>, bool), CoreError>
where
    I: FnMut(f64) -> Vec<f64>,
    E: FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError>,
{
    let h = t1 - t0;
    if h == 0.0 {
        return Ok((vec![], false));
    }
    let y1 = interp(1.0);
    let y1_events = eval_at(t1, &y1)?;
    if y1_events.len() != y0_events.len() {
        return Err(CoreError::InvalidParameter(
            "ode event: number of event components changed during the step".into(),
        ));
    }

    let mut hits = Vec::new();
    let mut terminal = false;
    let n_ev = y0_events.len();

    for i in 0..n_ev {
        let a = y0_events[i].value;
        let b = y1_events[i].value;
        let dir = y0_events[i].direction;
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        // Direction filter: +1 rising, −1 falling, 0 either.
        let crossed = a == 0.0
            || b == 0.0
            || (a.signum() != b.signum() && a.signum() != 0.0 && b.signum() != 0.0);
        if !crossed && a != 0.0 {
            continue;
        }
        if dir > 0 && !(b > a) {
            continue;
        }
        if dir < 0 && !(b < a) {
            continue;
        }
        // Skip a root already recorded at t0 (a == 0), unless b also zero.
        if a == 0.0 && b != 0.0 {
            continue;
        }

        let (te, ye) = refine_root(t0, h, a, b, i, &mut interp, &mut eval_at)?;
        hits.push(EventHit {
            t: te,
            y: ye,
            index: i + 1,
        });
        if y0_events[i].isterminal || y1_events[i].isterminal {
            terminal = true;
        }
    }

    // Earliest terminal event wins; drop later hits.
    if terminal && hits.len() > 1 {
        hits.sort_by(|p, q| p.t.partial_cmp(&q.t).unwrap_or(std::cmp::Ordering::Equal));
        let t_stop = hits
            .iter()
            .find(|h| {
                let idx = h.index - 1;
                y0_events[idx].isterminal || y1_events[idx].isterminal
            })
            .map(|h| h.t)
            .unwrap_or(hits[0].t);
        hits.retain(|h| h.t <= t_stop + 1e-15 * (1.0 + t_stop.abs()));
        let stop_hits: Vec<EventHit> = hits
            .iter()
            .filter(|h| (h.t - t_stop).abs() <= 1e-14 * (1.0 + t_stop.abs()))
            .cloned()
            .collect();
        let mut earlier: Vec<EventHit> = hits
            .into_iter()
            .filter(|h| h.t < t_stop - 1e-14 * (1.0 + t_stop.abs()))
            .collect();
        earlier.extend(stop_hits);
        hits = earlier;
    } else if !hits.is_empty() {
        hits.sort_by(|p, q| p.t.partial_cmp(&q.t).unwrap_or(std::cmp::Ordering::Equal));
    }

    Ok((hits, terminal))
}

/// Illinois regula falsi on the dense interpolant.
///
/// Plain regula falsi stagnates when one endpoint sits on the root
/// (`fa ≈ 0`): the secant step never moves and `hi` stays put, so a
/// 50-iteration midpoint fallback lands far from the root. Halving the
/// retained side's value (Illinois) forces progress; bisection is the
/// fallback when the secant leaves the bracket.
fn refine_root<I, E>(
    t0: f64,
    h: f64,
    mut fa: f64,
    mut fb: f64,
    event_idx: usize,
    interp: &mut I,
    eval_at: &mut E,
) -> Result<(f64, Vec<f64>), CoreError>
where
    I: FnMut(f64) -> Vec<f64>,
    E: FnMut(f64, &[f64]) -> Result<Vec<EventSpec>, CoreError>,
{
    if fa == 0.0 {
        let y = interp(0.0);
        return Ok((t0, y));
    }
    if fb == 0.0 {
        let y = interp(1.0);
        return Ok((t0 + h, y));
    }
    let scale = 1.0 + fa.abs().max(fb.abs());
    let atol = 1e-14 * scale;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..80 {
        let mut theta = if (fb - fa).abs() > 1e-30 * scale {
            lo - fa * (hi - lo) / (fb - fa)
        } else {
            0.5 * (lo + hi)
        };
        if !(theta > lo && theta < hi) {
            theta = 0.5 * (lo + hi);
        }
        let y = interp(theta);
        let t = t0 + theta * h;
        let specs = eval_at(t, &y)?;
        let f = specs[event_idx].value;
        if !f.is_finite() || f.abs() <= atol {
            return Ok((t, y));
        }
        // Illinois: shrink the retained endpoint so the next secant moves.
        if fa.signum() == f.signum() {
            lo = theta;
            fa = f;
            fb *= 0.5;
        } else {
            hi = theta;
            fb = f;
            fa *= 0.5;
        }
        if (hi - lo).abs() <= 1e-15 {
            let y = interp(0.5 * (lo + hi));
            return Ok((t0 + 0.5 * (lo + hi) * h, y));
        }
    }
    let theta = 0.5 * (lo + hi);
    Ok((t0 + theta * h, interp(theta)))
}
