//! MATLAB `mpower` / `^` for square matrices.
//!
//! - Integer exponents use exponentiation by squaring (`A^0 = I`,
//!   negative via `inv(A)`).
//! - Non-integer scalar exponents and scalar^matrix use the eigendecomposition
//!   `V * f(D) * inv(V)` (MATLAB's primary path for diagonalizable matrices).
//! - Defective matrices that make `V` singular get a clear error; Schur form
//!   is not implemented yet.
//! - `.^` stays element-wise and never reaches this module.

use ndarray::Array2;
use num_complex::Complex;
use rustlab_core::dense_eig;
use rustlab_core::matmul;
use rustlab_core::{CMatrix, C64};

use super::builtins::matrix_inv;
use super::value::Value;

/// `A ^ exp` for square `A` and scalar `exp`.
pub(crate) fn matrix_power(a: &CMatrix, exp: C64) -> Result<CMatrix, String> {
    let n = a.nrows();
    if n != a.ncols() {
        return Err(format!(
            "^: matrix must be square for matrix power (got {}×{}); use .^ for element-wise power",
            n,
            a.ncols()
        ));
    }
    if n == 0 {
        return Ok(Array2::zeros((0, 0)));
    }
    if let Some(k) = integer_exponent(exp) {
        return integer_power(a, k);
    }
    eig_map(a, |lam| Value::pow_c64(lam, exp))
}

/// `base ^ A` for scalar `base` and square `A`.
pub(crate) fn scalar_matrix_power(base: C64, a: &CMatrix) -> Result<CMatrix, String> {
    let n = a.nrows();
    if n != a.ncols() {
        return Err(format!(
            "^: matrix exponent must be square (got {}×{}); use .^ for element-wise power",
            n,
            a.ncols()
        ));
    }
    if n == 0 {
        return Ok(Array2::zeros((0, 0)));
    }
    eig_map(a, |lam| Value::pow_c64(base, lam))
}

fn integer_exponent(exp: C64) -> Option<i64> {
    if exp.im != 0.0 {
        return None;
    }
    let r = exp.re;
    if !r.is_finite() || r.fract() != 0.0 {
        return None;
    }
    // Stay inside a range where repeated squaring is practical.
    if r.abs() > (i32::MAX as f64) {
        return None;
    }
    Some(r as i64)
}

fn eye(n: usize) -> CMatrix {
    Array2::from_shape_fn((n, n), |(i, j)| {
        Complex::new(if i == j { 1.0 } else { 0.0 }, 0.0)
    })
}

fn integer_power(a: &CMatrix, k: i64) -> Result<CMatrix, String> {
    if k == 0 {
        return Ok(eye(a.nrows()));
    }
    let (mut base, mut exp) = if k < 0 {
        let inv = matrix_inv(a).map_err(|e| {
            format!("^: cannot raise a singular matrix to a negative power ({e})")
        })?;
        (inv, (-k) as u64)
    } else {
        (a.to_owned(), k as u64)
    };
    // Exponentiation by squaring: O(log exp) matrix products.
    let mut result = eye(base.nrows());
    let mut has = false;
    while exp > 0 {
        if exp & 1 == 1 {
            result = if has {
                matmul::matmul(&result.view(), &base.view()).map_err(|e| e.to_string())?
            } else {
                base.clone()
            };
            has = true;
        }
        exp >>= 1;
        if exp > 0 {
            base = matmul::matmul(&base.view(), &base.view()).map_err(|e| e.to_string())?;
        }
    }
    Ok(result)
}

/// `V * diag(f(λ)) * inv(V)`.
fn eig_map(a: &CMatrix, f: impl Fn(C64) -> C64) -> Result<CMatrix, String> {
    let n = a.nrows();
    let (vals, vecs) = dense_eig::eig(a, true).map_err(|e| format!("^: {e}"))?;
    let v = vecs.ok_or_else(|| "^: eigendecomposition did not return eigenvectors".to_string())?;
    let v_inv = matrix_inv(&v).map_err(|_| {
        "^: matrix is defective or nearly defective; fractional powers and scalar^matrix need a full eigenvector basis (Schur form is not implemented yet)".to_string()
    })?;
    let mut d: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        d[[i, i]] = f(vals[i]);
    }
    let vd = matmul::matmul(&v.view(), &d.view()).map_err(|e| e.to_string())?;
    matmul::matmul(&vd.view(), &v_inv.view()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ndarray::array;

    fn c(re: f64, im: f64) -> C64 {
        Complex::new(re, im)
    }

    #[test]
    fn integer_square_matches_product() {
        let a = array![[c(1.0, 0.0), c(2.0, 0.0)], [c(3.0, 0.0), c(4.0, 0.0)]];
        let p = matrix_power(&a, c(2.0, 0.0)).unwrap();
        let m = matmul::matmul(&a.view(), &a.view()).unwrap();
        for i in 0..2 {
            for j in 0..2 {
                assert!((p[[i, j]] - m[[i, j]]).norm() < 1e-12);
            }
        }
    }

    #[test]
    fn zero_is_identity() {
        let a = array![[c(0.0, 0.0), c(1.0, 0.0)], [c(-1.0, 0.0), c(0.0, 0.0)]];
        let i = matrix_power(&a, c(0.0, 0.0)).unwrap();
        assert!((i[[0, 0]] - c(1.0, 0.0)).norm() < 1e-14);
        assert!(i[[0, 1]].norm() < 1e-14);
        assert!(i[[1, 0]].norm() < 1e-14);
        assert!((i[[1, 1]] - c(1.0, 0.0)).norm() < 1e-14);
    }
}
