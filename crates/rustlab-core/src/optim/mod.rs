//! Derivative-free and least-squares optimizers matching MATLAB calling
//! conventions (`fminsearch`, `lsqnonlin` / `lsqcurvefit`).
//!
//! Pure Rust — no FFI. Algorithms:
//! - Nelder–Mead simplex (Lagarias et al.) for unconstrained `fminsearch`
//! - Trust-region-reflective (Coleman–Li; MATLAB default) and Levenberg–Marquardt
//!   for nonlinear least squares

pub mod fminsearch;
pub mod lsq;
pub(crate) mod trr;

pub use fminsearch::{fminsearch, FminsearchOptions, FminsearchResult};
pub use lsq::{lsqnonlin, LsqAlgorithm, LsqOptions, LsqResult};
