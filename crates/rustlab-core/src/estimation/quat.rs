//! AHRS-facing quaternion helpers over the shared robotics quaternion math.
//!
//! Layout is scalar-first `[w, x, y, z]` — the same Hamilton / MATLAB
//! convention as [`crate::robotics::Quat`]. Multiply / conjugate / normalize
//! and Aerospace-style `quatrotate` (Earth→body) delegate to
//! [`crate::robotics`]; this module only adds the ergonomic field struct and
//! the active body→Earth rotate used by Madgwick / Mahony.

use crate::error::CoreError;
use crate::robotics::{self, quat_conj, quat_multiply, quat_normalize, quat_rotate};

/// Relative length floor for a "non-zero" 3-vector / quaternion.
pub const QUAT_EPS: f64 = 1e-12;

/// Unit quaternion `q = w + x i + y j + z k` (scalar-first).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Quat = Quat {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn new(w: f64, x: f64, y: f64, z: f64) -> Self {
        Self { w, x, y, z }
    }

    /// Build from a length-4 slice `[w, x, y, z]`.
    pub fn from_slice(v: &[f64]) -> Result<Self, CoreError> {
        if v.len() != 4 {
            return Err(CoreError::InvalidParameter(format!(
                "quaternion must have 4 elements, got {}",
                v.len()
            )));
        }
        if !v.iter().all(|c| c.is_finite()) {
            return Err(CoreError::InvalidParameter(
                "quaternion components must be finite".into(),
            ));
        }
        Ok(Self::new(v[0], v[1], v[2], v[3]))
    }

    pub fn as_array(self) -> robotics::Quat {
        [self.w, self.x, self.y, self.z]
    }

    fn from_array(q: robotics::Quat) -> Self {
        Self::new(q[0], q[1], q[2], q[3])
    }

    pub fn normalize(self) -> Result<Self, CoreError> {
        Ok(Self::from_array(quat_normalize(self.as_array())?))
    }

    /// Hamilton product `self ⊗ other` (same as robotics `quatmultiply`).
    pub fn mul(self, o: Self) -> Self {
        Self::from_array(quat_multiply(self.as_array(), o.as_array()))
    }

    pub fn conj(self) -> Self {
        Self::from_array(quat_conj(self.as_array()))
    }

    /// Rotate a body-frame vector into the Earth frame: `q ⊗ [0,v] ⊗ q*`.
    /// Inverse of Aerospace `quatrotate` / [`Self::rotate_earth_to_body`].
    pub fn rotate_body_to_earth(self, v: [f64; 3]) -> [f64; 3] {
        // Active point rotation = conjugate of Aerospace passive rotate.
        self.conj()
            .rotate_earth_to_body(v)
            .unwrap_or([f64::NAN, f64::NAN, f64::NAN])
    }

    /// Rotate an Earth-frame vector into the body frame (Aerospace `quatrotate`).
    pub fn rotate_earth_to_body(self, v: [f64; 3]) -> Result<[f64; 3], CoreError> {
        quat_rotate(self.as_array(), v)
    }
}

/// Normalize a 3-vector; returns `None` when near zero.
pub fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let n2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !(n2 > QUAT_EPS * QUAT_EPS) || !n2.is_finite() {
        return None;
    }
    let n = n2.sqrt();
    Some([v[0] / n, v[1] / n, v[2] / n])
}

pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_rotates_unchanged() {
        let v = [1.0, 2.0, 3.0];
        let r = Quat::IDENTITY.rotate_body_to_earth(v);
        assert!((r[0] - 1.0).abs() < 1e-15);
        assert!((r[1] - 2.0).abs() < 1e-15);
        assert!((r[2] - 3.0).abs() < 1e-15);
        let b = Quat::IDENTITY.rotate_earth_to_body(v).unwrap();
        assert!((b[0] - 1.0).abs() < 1e-15);
    }

    #[test]
    fn normalize_rejects_zero() {
        assert!(Quat::new(0.0, 0.0, 0.0, 0.0).normalize().is_err());
    }

    #[test]
    fn mul_matches_robotics_quat_multiply() {
        let a = Quat::new(1.0, 0.0, 1.0, 0.0);
        let b = Quat::new(1.0, 0.5, 0.5, 0.75);
        let m = a.mul(b).as_array();
        let r = quat_multiply(a.as_array(), b.as_array());
        for i in 0..4 {
            assert!((m[i] - r[i]).abs() < 1e-15);
        }
    }
}
