//! Minimal unit-quaternion helpers for AHRS filters.
//!
//! Layout is `[w, x, y, z]` (Hamilton / MATLAB `quaternion`). Intended as a
//! temporary shared surface: the 0.3.119 quaternion toolbox can replace these
//! internals later without changing Madgwick / Mahony signatures.

use crate::error::CoreError;

/// Relative length floor for a "non-zero" 3-vector / quaternion.
pub const QUAT_EPS: f64 = 1e-12;

/// Unit quaternion `q = w + x i + y j + z k`.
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

    pub fn as_array(self) -> [f64; 4] {
        [self.w, self.x, self.y, self.z]
    }

    pub fn norm_sq(self) -> f64 {
        self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn normalize(self) -> Result<Self, CoreError> {
        let n2 = self.norm_sq();
        if !(n2 > QUAT_EPS * QUAT_EPS) || !n2.is_finite() {
            return Err(CoreError::InvalidParameter(
                "cannot normalize a near-zero quaternion".into(),
            ));
        }
        let n = n2.sqrt();
        Ok(Self::new(self.w / n, self.x / n, self.y / n, self.z / n))
    }

    /// Hamilton product `self ⊗ other`.
    pub fn mul(self, o: Self) -> Self {
        Self::new(
            self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        )
    }

    pub fn conj(self) -> Self {
        Self::new(self.w, -self.x, -self.y, -self.z)
    }

    /// Rotate a body-frame vector into the Earth frame: `q ⊗ [0,v] ⊗ q*`.
    pub fn rotate_body_to_earth(self, v: [f64; 3]) -> [f64; 3] {
        let qv = Self::new(0.0, v[0], v[1], v[2]);
        let r = self.mul(qv).mul(self.conj());
        [r.x, r.y, r.z]
    }

    /// Rotate an Earth-frame vector into the body frame: `q* ⊗ [0,v] ⊗ q`.
    pub fn rotate_earth_to_body(self, v: [f64; 3]) -> [f64; 3] {
        self.conj().rotate_body_to_earth(v)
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
    }

    #[test]
    fn normalize_rejects_zero() {
        assert!(Quat::new(0.0, 0.0, 0.0, 0.0).normalize().is_err());
    }
}
