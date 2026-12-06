//! State estimation: linear Kalman steps, and Madgwick / Mahony AHRS.
//!
//! Quaternion helpers live here as a small internal module so this crate
//! does not depend on the separate 0.3.119 quaternion PR; that work can
//! later absorb [`quat`] without changing the public filter APIs.
//!
//! Steady-state `lqe` / `kalman` design reuses the CARE/DARE path in
//! `rustlab-script` (same place as `lqr` / `dlqr`).

pub mod ahrs;
pub mod kf;
pub mod quat;

pub use ahrs::{madgwick_update, mahony_update, MahonyState};
pub use kf::{kf_predict, kf_update, KfPredict, KfUpdate};
pub use quat::{Quat, QUAT_EPS};
