//! Vertical error-bar geometry shared by SVG, terminal, HTML, and viewer.

/// Half-width of the horizontal caps, from the median adjacent-x spacing.
pub fn cap_half_width(x: &[f64]) -> f64 {
    if x.len() < 2 {
        return 0.1;
    }
    let mut gaps: Vec<f64> = x
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .filter(|g| *g > 1e-15)
        .collect();
    if gaps.is_empty() {
        return 0.1;
    }
    gaps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (gaps[gaps.len() / 2] * 0.25).max(1e-6)
}

/// Polylines for vertical bars and top/bottom caps (data coordinates).
///
/// Each point contributes three segments: the vertical whisker, then the
/// lower and upper caps. Non-finite coordinates or error lengths are skipped.
pub fn polylines(
    x: &[f64],
    y: &[f64],
    neg: &[f64],
    pos: &[f64],
) -> Vec<Vec<(f64, f64)>> {
    let n = x.len().min(y.len()).min(neg.len()).min(pos.len());
    let half = cap_half_width(&x[..n]);
    let mut out = Vec::with_capacity(n.saturating_mul(3));
    for i in 0..n {
        let (xi, yi, ne, pe) = (x[i], y[i], neg[i], pos[i]);
        if !(xi.is_finite() && yi.is_finite() && ne.is_finite() && pe.is_finite()) {
            continue;
        }
        let lo = yi - ne.abs();
        let hi = yi + pe.abs();
        out.push(vec![(xi, lo), (xi, hi)]);
        out.push(vec![(xi - half, lo), (xi + half, lo)]);
        out.push(vec![(xi - half, hi), (xi + half, hi)]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_width_is_quarter_median_gap() {
        let x = [0.0, 2.0, 4.0, 6.0];
        assert!((cap_half_width(&x) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn polylines_emit_bar_and_two_caps_per_point() {
        let lines = polylines(&[1.0, 2.0], &[10.0, 20.0], &[1.0, 2.0], &[3.0, 4.0]);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0], vec![(1.0, 9.0), (1.0, 13.0)]);
        let half = cap_half_width(&[1.0, 2.0]);
        assert_eq!(lines[1], vec![(1.0 - half, 9.0), (1.0 + half, 9.0)]);
        assert_eq!(lines[2], vec![(1.0 - half, 13.0), (1.0 + half, 13.0)]);
    }
}
