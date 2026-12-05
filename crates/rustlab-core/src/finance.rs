//! Cash-flow helpers: net present value (Excel convention) and internal
//! rate of return (MATLAB Financial Toolbox `irr` selection rules).
//!
//! Pure Rust — no FFI. IRR solves the discount-factor polynomial via the
//! companion-matrix eigenvalues in [`crate::dense_eig`].

use crate::dense_eig;
use crate::error::CoreError;
use crate::types::{CMatrix, C64};
use ndarray::Array2;
use num_complex::Complex;

/// Present value of end-of-period cash flows (Excel / numpy-financial `npv`).
///
/// `cf[0]` is discounted at period 1: `Σ cf[t] / (1+rate)^(t+1)`.
/// Optional `terminal` is added at the last period (`t = cf.len()`).
///
/// Errors when `rate <= -1` (discount factor non-positive) or `cf` is empty.
pub fn npv(rate: f64, cf: &[f64], terminal: Option<f64>) -> Result<f64, CoreError> {
    if !(rate > -1.0) || !rate.is_finite() {
        return Err(CoreError::InvalidParameter(
            "npv: rate must be finite and strictly greater than -1".into(),
        ));
    }
    if cf.is_empty() {
        return Err(CoreError::InvalidParameter(
            "npv: cash-flow vector must be non-empty".into(),
        ));
    }
    let one_plus = 1.0 + rate;
    let mut pv = 0.0;
    let mut disc = one_plus; // (1+r)^1 for the first cash flow
    for &c in cf {
        if !c.is_finite() {
            return Err(CoreError::InvalidParameter(
                "npv: cash flows must be finite".into(),
            ));
        }
        pv += c / disc;
        disc *= one_plus;
    }
    if let Some(tv) = terminal {
        if !tv.is_finite() {
            return Err(CoreError::InvalidParameter(
                "npv: terminal value must be finite".into(),
            ));
        }
        // Terminal shares the last period: t = numel(cf) ⇒ (1+r)^n.
        // `disc` was advanced one step past the last CF, so undo it.
        pv += tv / (disc / one_plus);
    }
    Ok(pv)
}

/// Vectorized NPV: one present value per rate.
pub fn npv_rates(rates: &[f64], cf: &[f64], terminal: Option<f64>) -> Result<Vec<f64>, CoreError> {
    rates.iter().map(|&r| npv(r, cf, terminal)).collect()
}

/// Present value with cash flow at t = 0 included (MATLAB `pvvar` convention).
///
/// Used by [`irr`] to evaluate `Σ cf[t] / (1+r)^t` with `cf[0]` at t0.
pub fn npv_t0(rate: f64, cf: &[f64]) -> Result<f64, CoreError> {
    if !(rate > -1.0) || !rate.is_finite() {
        return Err(CoreError::InvalidParameter(
            "irr: rate must be finite and strictly greater than -1".into(),
        ));
    }
    if cf.is_empty() {
        return Err(CoreError::InvalidParameter(
            "irr: cash-flow vector must be non-empty".into(),
        ));
    }
    let one_plus = 1.0 + rate;
    let mut pv = 0.0;
    let mut disc = 1.0; // (1+r)^0
    for &c in cf {
        if !c.is_finite() {
            return Err(CoreError::InvalidParameter(
                "irr: cash flows must be finite".into(),
            ));
        }
        pv += c / disc;
        disc *= one_plus;
    }
    Ok(pv)
}

/// True when the cash-flow sequence has at least one sign change (zeros skipped).
pub fn has_sign_change(cf: &[f64]) -> bool {
    let mut prev: Option<i8> = None;
    for &c in cf {
        if c == 0.0 || !c.is_finite() {
            continue;
        }
        let s = if c > 0.0 { 1 } else { -1 };
        if let Some(p) = prev {
            if p != s {
                return true;
            }
        }
        prev = Some(s);
    }
    false
}

/// All real IRRs with `r > -1`, plus the MATLAB-selected primary return.
///
/// Convention matches MATLAB Financial Toolbox `irr`:
/// - `cf[0]` is the t0 cash flow (usually the initial outlay).
/// - Solve `Σ cf[t] · d^t = 0` with `d = 1/(1+r)` via companion eigenvalues.
/// - Keep real discount factors with `d > 0` (⇔ `r > -1`).
/// - Primary return: minimum strictly positive rate, else maximum non-positive.
///
/// Returns an error when there is no sign change (caller-facing message for
/// the script builtin). Returns `Ok((NaN, []))` only when roots exist but none
/// are real with `r > -1` (MATLAB returns `NaN` with no warning).
pub fn irr(cf: &[f64]) -> Result<(f64, Vec<f64>), CoreError> {
    if cf.len() < 2 {
        return Err(CoreError::InvalidParameter(
            "irr: need at least two cash flows".into(),
        ));
    }
    if cf.iter().any(|c| !c.is_finite()) {
        return Err(CoreError::InvalidParameter(
            "irr: cash flows must be finite".into(),
        ));
    }
    if !has_sign_change(cf) {
        return Err(CoreError::InvalidParameter(
            "irr: cash flows never change sign — no real internal rate of return".into(),
        ));
    }

    // Polynomial in d: cf0 + cf1 d + … + cfn d^n = 0.
    // Companion / `roots` want highest power first: [cfn, …, cf0].
    let mut coeffs: Vec<C64> = cf.iter().rev().map(|&c| Complex::new(c, 0.0)).collect();

    // Strip leading near-zeros (highest powers).
    while coeffs.len() > 1 && coeffs[0].norm() < 1e-15 {
        coeffs.remove(0);
    }
    let deg = coeffs.len().saturating_sub(1);
    if deg == 0 {
        return Ok((f64::NAN, vec![]));
    }

    let ds = poly_roots(&coeffs)?;
    let mut rates: Vec<f64> = Vec::new();
    for d in ds {
        if d.im.abs() > 1e-10 {
            continue;
        }
        let dr = d.re;
        if !(dr > 0.0) || !dr.is_finite() {
            continue;
        }
        let r = 1.0 / dr - 1.0;
        if r.is_finite() && r > -1.0 {
            rates.push(r);
        }
    }
    rates.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // Deduplicate near-equal roots from eig roundoff.
    let mut uniq: Vec<f64> = Vec::new();
    for r in rates {
        if uniq
            .last()
            .map(|p| (r - p).abs() > 1e-10 * (1.0 + p.abs()))
            .unwrap_or(true)
        {
            uniq.push(r);
        }
    }

    let primary = select_irr(&uniq);
    Ok((primary, uniq))
}

/// MATLAB primary-return rule over candidate real rates (`r > -1`).
fn select_irr(rates: &[f64]) -> f64 {
    if rates.is_empty() {
        return f64::NAN;
    }
    let mut positives: Vec<f64> = rates.iter().copied().filter(|&r| r > 0.0).collect();
    if !positives.is_empty() {
        positives.sort_by(|a, b| a.partial_cmp(b).unwrap());
        return positives[0];
    }
    rates.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

fn poly_roots(coeffs_high_first: &[C64]) -> Result<Vec<C64>, CoreError> {
    let deg = coeffs_high_first.len().saturating_sub(1);
    if deg == 0 {
        return Ok(vec![]);
    }
    if deg == 1 {
        // a x + b = 0 → x = -b/a
        return Ok(vec![-coeffs_high_first[1] / coeffs_high_first[0]]);
    }
    let lead = coeffs_high_first[0];
    let mut comp: CMatrix = Array2::zeros((deg, deg));
    for j in 0..deg {
        comp[[0, j]] = -coeffs_high_first[j + 1] / lead;
    }
    for i in 1..deg {
        comp[[i, i - 1]] = Complex::new(1.0, 0.0);
    }
    dense_eig::eigenvalues(&comp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npv_excel_known_value() {
        // numpy-financial / Excel: first CF at t=1
        let cf = [-100.0, 39.0, 59.0, 55.0, 20.0];
        let v = npv(0.1, &cf, None).unwrap();
        assert!((v - 35.634053809041816).abs() < 1e-12, "got {v}");
    }

    #[test]
    fn npv_zero_rate_is_sum() {
        let cf = [10.0, -3.0, 7.0];
        assert!((npv(0.0, &cf, None).unwrap() - 14.0).abs() < 1e-15);
    }

    #[test]
    fn npv_single_cash_flow() {
        let v = npv(0.1, &[50.0], None).unwrap();
        assert!((v - 50.0 / 1.1).abs() < 1e-15);
    }

    #[test]
    fn npv_terminal_at_last_period() {
        let cf = [10.0, 20.0, 30.0];
        let v = npv(0.08, &cf, Some(100.0)).unwrap();
        assert!((v - 129.60422699791695).abs() < 1e-12, "got {v}");
    }

    #[test]
    fn npv_vectorized_rates() {
        let cf = [-100.0, 39.0, 59.0, 55.0, 20.0];
        let out = npv_rates(&[0.05, 0.1, 0.15], &cf, None).unwrap();
        assert!((out[0] - 52.02163217804846).abs() < 1e-12);
        assert!((out[1] - 35.634053809041816).abs() < 1e-12);
        assert!((out[2] - 22.71650221251418).abs() < 1e-12);
    }

    #[test]
    fn npv_rejects_rate_le_minus_one_and_empty() {
        assert!(npv(-1.0, &[1.0], None).is_err());
        assert!(npv(-1.5, &[1.0], None).is_err());
        assert!(npv(0.1, &[], None).is_err());
    }

    #[test]
    fn irr_matlab_simple_example() {
        let cf = [-100_000.0, 10_000.0, 20_000.0, 30_000.0, 40_000.0, 50_000.0];
        let (r, all) = irr(&cf).unwrap();
        assert!((r - 0.120057619541963).abs() < 1e-9, "got {r}");
        assert_eq!(all.len(), 1);
        assert!((npv_t0(r, &cf).unwrap()).abs() < 1e-8);
    }

    #[test]
    fn irr_multiple_rates_matlab_selection() {
        // MATLAB doc: CashFlow = [-1000 6000 -10900 5800]
        // AllRates ≈ [-0.0488, 1.0, 2.0488]; Return = 1.0 (min positive)
        let cf = [-1000.0, 6000.0, -10900.0, 5800.0];
        let (r, all) = irr(&cf).unwrap();
        assert_eq!(all.len(), 3);
        assert!((all[0] + 0.048808848170152).abs() < 1e-9);
        assert!((all[1] - 1.0).abs() < 1e-9);
        assert!((all[2] - 2.048808848170147).abs() < 1e-9);
        assert!((r - 1.0).abs() < 1e-9, "got {r}");
    }

    #[test]
    fn irr_no_sign_change_errors() {
        assert!(irr(&[1.0, 2.0, 3.0]).is_err());
        assert!(irr(&[-1.0, -2.0, -3.0]).is_err());
    }

    #[test]
    fn irr_negative_but_above_minus_one() {
        // -100 at t0, +90 at t1 → r = -0.1
        let (r, _) = irr(&[-100.0, 90.0]).unwrap();
        assert!((r + 0.1).abs() < 1e-12, "got {r}");
    }

    #[test]
    fn has_sign_change_skips_zeros() {
        assert!(has_sign_change(&[-1.0, 0.0, 2.0]));
        assert!(!has_sign_change(&[0.0, 1.0, 2.0]));
    }
}
