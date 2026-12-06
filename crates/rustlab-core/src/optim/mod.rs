//! Derivative-free and least-squares optimizers matching MATLAB calling
//! conventions (`fminsearch`, `lsqnonlin` / `lsqcurvefit`).
//!
//! Pure Rust — no FFI. Algorithms:
//! - Nelder–Mead simplex (Lagarias et al.) for unconstrained `fminsearch`
//! - Levenberg–Marquardt for nonlinear least squares (bounds via projection;
//!   trust-region-reflective is not implemented)

pub mod fminsearch;
pub mod lsq;

pub use fminsearch::{fminsearch, FminsearchOptions, FminsearchResult};
pub use lsq::{lsqnonlin, LsqOptions, LsqResult};
