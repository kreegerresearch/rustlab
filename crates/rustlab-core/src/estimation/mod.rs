//! State estimation: linear Kalman steps, and Madgwick / Mahony AHRS.
//!
//! Quaternion helpers in [`quat`] are a thin AHRS-facing facade over the
//! shared scalar-first `[w x y z]` math in [`crate::robotics`] (0.3.119).
//!
//! Steady-state `lqe` / `kalman` design reuses the CARE/DARE path in
//! `rustlab-script` (same place as `lqr` / `dlqr`).

pub mod ahrs;
pub mod kf;
pub mod quat;

pub use ahrs::{madgwick_update, mahony_update, MahonyState};
pub use kf::{kf_predict, kf_update, KfPredict, KfUpdate};
pub use quat::{Quat, QUAT_EPS};
