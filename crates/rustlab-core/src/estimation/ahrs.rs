//! Madgwick and Mahony orientation filters (gyro + accel, optional mag).
//!
//! Both return an updated unit quaternion `[w, x, y, z]`. Gyroscope inputs
//! are **rad/s** (paper / MATLAB Sensor Fusion convention). Accelerometer and
//! magnetometer are direction vectors (any common scale; they are normalised
//! internally). A near-zero accel (or mag, when used) skips that correction
//! for the sample so a free-fall / magnetic dropout does not NaN the state.
//!
//! ## Versus MATLAB `imufilter` / `ahrsfilter`
//!
//! MATLAB's Sensor Fusion Toolbox objects are **error-state Kalman filters**
//! that also estimate gyro bias, linear acceleration, and (for `ahrsfilter`)
//! magnetic disturbance. These step functions are the classic complementary /
//! gradient-descent algorithms of Madgwick (2011) and Mahony (2008): one
//! orientation quaternion, explicit gains (`beta` or `kp`/`ki`), no bias state
//! unless the caller wraps them. Prefer these for embedded biped IMU fusion
//! where the published algorithms are the teaching target; use an EKF
//! (`ekf_predict` / `ekf_update`) when you need a custom process model.

use crate::error::CoreError;
use crate::estimation::quat::{cross, normalize3, Quat, QUAT_EPS};

/// Carried Mahony integral feedback state (body-frame rad/s).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MahonyState {
    pub ex_int: f64,
    pub ey_int: f64,
    pub ez_int: f64,
}

impl MahonyState {
    pub const ZERO: MahonyState = MahonyState {
        ex_int: 0.0,
        ey_int: 0.0,
        ez_int: 0.0,
    };

    pub fn as_array(self) -> [f64; 3] {
        [self.ex_int, self.ey_int, self.ez_int]
    }

    pub fn from_slice(v: &[f64]) -> Result<Self, CoreError> {
        if v.len() != 3 {
            return Err(CoreError::InvalidParameter(format!(
                "mahony integral state must have 3 elements, got {}",
                v.len()
            )));
        }
        if !v.iter().all(|c| c.is_finite()) {
            return Err(CoreError::InvalidParameter(
                "mahony integral state must be finite".into(),
            ));
        }
        Ok(Self {
            ex_int: v[0],
            ey_int: v[1],
            ez_int: v[2],
        })
    }
}

/// One Madgwick step. `mag = None` → IMU (6-DoF); `Some` → MARG (9-DoF).
pub fn madgwick_update(
    q: Quat,
    gyro: [f64; 3],
    accel: [f64; 3],
    mag: Option<[f64; 3]>,
    beta: f64,
    dt: f64,
) -> Result<Quat, CoreError> {
    validate_gains("madgwick", beta, dt, gyro, accel)?;
    let q = q.normalize()?;
    let mut qw = q.w;
    let mut qx = q.x;
    let mut qy = q.y;
    let mut qz = q.z;

    // q̇ from gyroscope (rad/s)
    let mut q_dot1 = 0.5 * (-qx * gyro[0] - qy * gyro[1] - qz * gyro[2]);
    let mut q_dot2 = 0.5 * (qw * gyro[0] + qy * gyro[2] - qz * gyro[1]);
    let mut q_dot3 = 0.5 * (qw * gyro[1] - qx * gyro[2] + qz * gyro[0]);
    let mut q_dot4 = 0.5 * (qw * gyro[2] + qx * gyro[1] - qy * gyro[0]);

    if let Some(a) = normalize3(accel) {
        let (s0, s1, s2, s3) = match mag.and_then(normalize3) {
            Some(m) => madgwick_grad_marg(qw, qx, qy, qz, a, m),
            None => madgwick_grad_imu(qw, qx, qy, qz, a),
        };
        let sn = (s0 * s0 + s1 * s1 + s2 * s2 + s3 * s3).sqrt();
        if sn > QUAT_EPS {
            q_dot1 -= beta * s0 / sn;
            q_dot2 -= beta * s1 / sn;
            q_dot3 -= beta * s2 / sn;
            q_dot4 -= beta * s3 / sn;
        }
    }

    qw += q_dot1 * dt;
    qx += q_dot2 * dt;
    qy += q_dot3 * dt;
    qz += q_dot4 * dt;
    Quat::new(qw, qx, qy, qz).normalize()
}

/// One Mahony step. Returns the new quaternion and updated integral state.
pub fn mahony_update(
    q: Quat,
    gyro: [f64; 3],
    accel: [f64; 3],
    mag: Option<[f64; 3]>,
    kp: f64,
    ki: f64,
    dt: f64,
    integral: MahonyState,
) -> Result<(Quat, MahonyState), CoreError> {
    if !(kp >= 0.0) || !kp.is_finite() {
        return Err(CoreError::InvalidParameter(
            "mahony: kp must be a non-negative finite scalar".into(),
        ));
    }
    if !(ki >= 0.0) || !ki.is_finite() {
        return Err(CoreError::InvalidParameter(
            "mahony: ki must be a non-negative finite scalar".into(),
        ));
    }
    validate_gains("mahony", 0.0, dt, gyro, accel)?;
    let q = q.normalize()?;
    let mut qw = q.w;
    let mut qx = q.x;
    let mut qy = q.y;
    let mut qz = q.z;
    let mut gx = gyro[0];
    let mut gy = gyro[1];
    let mut gz = gyro[2];
    let mut integ = integral;

    if let Some(a) = normalize3(accel) {
        // Estimated gravity direction in the body frame (Earth +z down → body).
        let vx = 2.0 * (qx * qz - qw * qy);
        let vy = 2.0 * (qw * qx + qy * qz);
        let vz = qw * qw - qx * qx - qy * qy + qz * qz;
        let mut ex = a[1] * vz - a[2] * vy;
        let mut ey = a[2] * vx - a[0] * vz;
        let mut ez = a[0] * vy - a[1] * vx;

        if let Some(m) = mag.and_then(normalize3) {
            // Reference magnetic field in Earth frame from current attitude.
            let hx = 2.0 * m[0] * (0.5 - qy * qy - qz * qz)
                + 2.0 * m[1] * (qx * qy - qw * qz)
                + 2.0 * m[2] * (qx * qz + qw * qy);
            let hy = 2.0 * m[0] * (qx * qy + qw * qz)
                + 2.0 * m[1] * (0.5 - qx * qx - qz * qz)
                + 2.0 * m[2] * (qy * qz - qw * qx);
            let bx = (hx * hx + hy * hy).sqrt();
            let bz = 2.0 * m[0] * (qx * qz - qw * qy)
                + 2.0 * m[1] * (qw * qx + qy * qz)
                + 2.0 * m[2] * (0.5 - qx * qx - qy * qy);

            // Estimated magnetic direction in body frame.
            let wx = 2.0 * bx * (0.5 - qy * qy - qz * qz) + 2.0 * bz * (qx * qz - qw * qy);
            let wy = 2.0 * bx * (qx * qy - qw * qz) + 2.0 * bz * (qw * qx + qy * qz);
            let wz = 2.0 * bx * (qw * qy + qx * qz) + 2.0 * bz * (0.5 - qx * qx - qy * qy);

            let em = cross(m, [wx, wy, wz]);
            ex += em[0];
            ey += em[1];
            ez += em[2];
        }

        if ki > 0.0 {
            integ.ex_int += ex * ki * dt;
            integ.ey_int += ey * ki * dt;
            integ.ez_int += ez * ki * dt;
            gx += integ.ex_int;
            gy += integ.ey_int;
            gz += integ.ez_int;
        } else {
            integ = MahonyState::ZERO;
        }
        gx += kp * ex;
        gy += kp * ey;
        gz += kp * ez;
    }

    // Integrate corrected rate
    let qa = qw;
    let qb = qx;
    let qc = qy;
    qw += 0.5 * (-qb * gx - qc * gy - qz * gz) * dt;
    qx += 0.5 * (qa * gx + qc * gz - qz * gy) * dt;
    qy += 0.5 * (qa * gy - qb * gz + qz * gx) * dt;
    qz += 0.5 * (qa * gz + qb * gy - qc * gx) * dt;

    Ok((Quat::new(qw, qx, qy, qz).normalize()?, integ))
}

fn validate_gains(
    name: &str,
    beta: f64,
    dt: f64,
    gyro: [f64; 3],
    accel: [f64; 3],
) -> Result<(), CoreError> {
    if name == "madgwick" && (!(beta >= 0.0) || !beta.is_finite()) {
        return Err(CoreError::InvalidParameter(
            "madgwick: beta must be a non-negative finite scalar".into(),
        ));
    }
    if !(dt > 0.0) || !dt.is_finite() {
        return Err(CoreError::InvalidParameter(format!(
            "{name}: dt must be a positive finite scalar"
        )));
    }
    if !gyro.iter().all(|c| c.is_finite()) {
        return Err(CoreError::InvalidParameter(format!(
            "{name}: gyro must be finite"
        )));
    }
    if !accel.iter().all(|c| c.is_finite()) {
        return Err(CoreError::InvalidParameter(format!(
            "{name}: accel must be finite"
        )));
    }
    Ok(())
}

/// Gradient of the IMU objective (accel only) — Madgwick eqs. for 6-DoF.
fn madgwick_grad_imu(qw: f64, qx: f64, qy: f64, qz: f64, a: [f64; 3]) -> (f64, f64, f64, f64) {
    let _2qw = 2.0 * qw;
    let _2qx = 2.0 * qx;
    let _2qy = 2.0 * qy;
    let _2qz = 2.0 * qz;
    let _4qw = 4.0 * qw;
    let _4qx = 4.0 * qx;
    let _4qy = 4.0 * qy;
    let _8qx = 8.0 * qx;
    let _8qy = 8.0 * qy;
    let qwqw = qw * qw;
    let qxqx = qx * qx;
    let qyqy = qy * qy;
    let qzqz = qz * qz;
    let ax = a[0];
    let ay = a[1];
    let az = a[2];

    let s0 = _4qw * qyqy + _2qy * ax + _4qw * qxqx - _2qx * ay;
    let s1 = _4qx * qzqz - _2qz * ax + 4.0 * qwqw * qx - _2qw * ay - _4qx
        + _8qx * qxqx
        + _8qx * qyqy
        + _4qx * az;
    let s2 = 4.0 * qwqw * qy + _2qw * ax + _4qy * qzqz - _2qz * ay - _4qy
        + _8qy * qxqx
        + _8qy * qyqy
        + _4qy * az;
    let s3 = 4.0 * qxqx * qz - _2qx * ax + 4.0 * qyqy * qz - _2qy * ay;
    (s0, s1, s2, s3)
}

/// Gradient of the MARG objective (accel + mag).
fn madgwick_grad_marg(
    qw: f64,
    qx: f64,
    qy: f64,
    qz: f64,
    a: [f64; 3],
    m: [f64; 3],
) -> (f64, f64, f64, f64) {
    let ax = a[0];
    let ay = a[1];
    let az = a[2];
    let mx = m[0];
    let my = m[1];
    let mz = m[2];

    let _2qwmx = 2.0 * qw * mx;
    let _2qwmy = 2.0 * qw * my;
    let _2qwmz = 2.0 * qw * mz;
    let _2qxmx = 2.0 * qx * mx;
    let _2qw = 2.0 * qw;
    let _2qx = 2.0 * qx;
    let _2qy = 2.0 * qy;
    let _2qz = 2.0 * qz;
    let _2qwqy = 2.0 * qw * qy;
    let _2qyqz = 2.0 * qy * qz;
    let qwqw = qw * qw;
    let qwqx = qw * qx;
    let qwqy = qw * qy;
    let qwqz = qw * qz;
    let qxqx = qx * qx;
    let qxqy = qx * qy;
    let qxqz = qx * qz;
    let qyqy = qy * qy;
    let qyqz = qy * qz;
    let qzqz = qz * qz;

    // Earth magnetic field reference from current attitude
    let hx = mx * qwqw - _2qwmy * qz + _2qwmz * qy + mx * qxqx + _2qx * my * qy + _2qx * mz * qz
        - mx * qyqy
        - mx * qzqz;
    let hy = _2qwmx * qz + my * qwqw - _2qwmz * qx + _2qxmx * qy - my * qxqx + my * qyqy
        + _2qy * mz * qz
        - my * qzqz;
    let _2bx = (hx * hx + hy * hy).sqrt();
    let _2bz = -_2qwmx * qy + _2qwmy * qx + mz * qwqw + _2qxmx * qz - mz * qxqx + _2qy * my * qz
        - mz * qyqy
        + mz * qzqz;
    let _4bx = 2.0 * _2bx;
    let _4bz = 2.0 * _2bz;

    let s0 = -_2qy * (2.0 * qxqz - _2qwqy - ax)
        + _2qx * (2.0 * qwqx + _2qyqz - ay)
        - _2bz * qy * (_2bx * (0.5 - qyqy - qzqz) + _2bz * (qxqz - qwqy) - mx)
        + (-_2bx * qz + _2bz * qx) * (_2bx * (qxqy - qwqz) + _2bz * (qwqx + qyqz) - my)
        + _2bx * qy * (_2bx * (qwqy + qxqz) + _2bz * (0.5 - qxqx - qyqy) - mz);
    let s1 = _2qz * (2.0 * qxqz - _2qwqy - ax) + _2qw * (2.0 * qwqx + _2qyqz - ay)
        - 4.0 * qx * (1.0 - 2.0 * qxqx - 2.0 * qyqy - az)
        + _2bz * qz * (_2bx * (0.5 - qyqy - qzqz) + _2bz * (qxqz - qwqy) - mx)
        + (_2bx * qy + _2bz * qw) * (_2bx * (qxqy - qwqz) + _2bz * (qwqx + qyqz) - my)
        + (_2bx * qz - _4bz * qx) * (_2bx * (qwqy + qxqz) + _2bz * (0.5 - qxqx - qyqy) - mz);
    let s2 = -_2qw * (2.0 * qxqz - _2qwqy - ax) + _2qz * (2.0 * qwqx + _2qyqz - ay)
        - 4.0 * qy * (1.0 - 2.0 * qxqx - 2.0 * qyqy - az)
        + (-_4bx * qy - _2bz * qw) * (_2bx * (0.5 - qyqy - qzqz) + _2bz * (qxqz - qwqy) - mx)
        + (_2bx * qx + _2bz * qz) * (_2bx * (qxqy - qwqz) + _2bz * (qwqx + qyqz) - my)
        + (_2bx * qw - _4bz * qy) * (_2bx * (qwqy + qxqz) + _2bz * (0.5 - qxqx - qyqy) - mz);
    let s3 = _2qx * (2.0 * qxqz - _2qwqy - ax)
        + _2qy * (2.0 * qwqx + _2qyqz - ay)
        + (-_4bx * qz + _2bz * qx) * (_2bx * (0.5 - qyqy - qzqz) + _2bz * (qxqz - qwqy) - mx)
        + (-_2bx * qw + _2bz * qy) * (_2bx * (qxqy - qwqz) + _2bz * (qwqx + qyqz) - my)
        + _2bx * qx * (_2bx * (qwqy + qxqz) + _2bz * (0.5 - qxqx - qyqy) - mz);
    (s0, s1, s2, s3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn madgwick_static_level_stays_near_identity() {
        let mut q = Quat::IDENTITY;
        let gyro = [0.0, 0.0, 0.0];
        let accel = [0.0, 0.0, 1.0]; // +z gravity in body = level
        for _ in 0..200 {
            q = madgwick_update(q, gyro, accel, None, 0.1, 0.01).unwrap();
        }
        assert!((q.w - 1.0).abs() < 1e-3, "w={}", q.w);
        assert!(q.x.abs() < 1e-3 && q.y.abs() < 1e-3 && q.z.abs() < 1e-3);
    }

    #[test]
    fn madgwick_recovers_static_tilt() {
        // Start upright; true attitude is 30° about x. Accel shows tilted gravity.
        let angle = 30.0_f64.to_radians();
        let half = angle / 2.0;
        let q_true = Quat::new(half.cos(), half.sin(), 0.0, 0.0);
        // Gravity in Earth is +z; in body: q* ⊗ g ⊗ q
        let g_body = q_true.rotate_earth_to_body([0.0, 0.0, 1.0]).unwrap();
        let mut q = Quat::IDENTITY;
        for _ in 0..500 {
            q = madgwick_update(q, [0.0, 0.0, 0.0], g_body, None, 0.2, 0.01).unwrap();
        }
        // Compare up to sign
        let d = (q.w - q_true.w).abs()
            + (q.x - q_true.x).abs()
            + (q.y - q_true.y).abs()
            + (q.z - q_true.z).abs();
        let d_neg = (q.w + q_true.w).abs()
            + (q.x + q_true.x).abs()
            + (q.y + q_true.y).abs()
            + (q.z + q_true.z).abs();
        assert!(d.min(d_neg) < 0.05, "q={:?} true={:?}", q, q_true);
    }

    #[test]
    fn mahony_static_level_stays_near_identity() {
        let mut q = Quat::IDENTITY;
        let mut integ = MahonyState::ZERO;
        for _ in 0..200 {
            let out = mahony_update(
                q,
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                None,
                2.0,
                0.0,
                0.01,
                integ,
            )
            .unwrap();
            q = out.0;
            integ = out.1;
        }
        assert!((q.w - 1.0).abs() < 1e-3);
    }

    #[test]
    fn rejects_nonpositive_dt() {
        assert!(madgwick_update(
            Quat::IDENTITY,
            [0.0; 3],
            [0.0, 0.0, 1.0],
            None,
            0.1,
            0.0
        )
        .is_err());
    }
}
