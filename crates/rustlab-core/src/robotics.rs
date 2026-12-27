//! Rotations, homogeneous transforms, and serial-chain kinematics.
//!
//! Conventions match MATLAB Robotics System / Navigation / Aerospace /
//! Phased Array / Mapping Toolbox names where those names exist:
//!
//! - Quaternions are scalar-first rows `[w x y z]` (unit when used as
//!   rotations). `quat2rotm` / `rotm2quat` / `eul2*` / `*2eul` follow the
//!   Robotics Toolbox **premultiply** / active point-rotation convention.
//!   `quatrotate` follows Aerospace Toolbox **passive** frame rotation
//!   `v' = q⁻¹ ⊗ [0 v] ⊗ q` (so it equals `quat2rotm(q)' * v`).
//! - Euler default sequence is `"ZYX"`: input/output rows are
//!   `[zAngle, yAngle, xAngle]` in radians (intrinsic Z-Y-X).
//! - `rotx` / `roty` / `rotz` take **degrees**.
//! - Angle wraps match Mapping Toolbox endpoint rules (`±π`/`±180` and
//!   `2π`/`360` are fixed points; see unit tests).

use crate::error::CoreError;
use std::f64::consts::PI;

/// Unit quaternion as `[w, x, y, z]`.
pub type Quat = [f64; 4];

/// 3×3 rotation matrix in row-major order (`R[row][col]`).
pub type Rotm = [[f64; 3]; 3];

/// 4×4 homogeneous transform in row-major order.
pub type Tform = [[f64; 4]; 4];

// ─── Angle wrapping (Mapping Toolbox) ───────────────────────────────────────

/// Wrap angles (degrees) to `[0, 360]`. Positive multiples of 360 → 360;
/// negative multiples of 360 → 0.
pub fn wrap_to_360(lon: f64) -> f64 {
    if !lon.is_finite() {
        return lon;
    }
    let positive = lon > 0.0;
    let mut x = lon.rem_euclid(360.0);
    if x == 0.0 && positive {
        x = 360.0;
    }
    x
}

/// Wrap angles (degrees) to `[-180, 180]`. Odd ±180 multiples keep sign.
pub fn wrap_to_180(lon: f64) -> f64 {
    if !lon.is_finite() {
        return lon;
    }
    wrap_to_360(lon + 180.0) - 180.0
}

/// Wrap angles (radians) to `[0, 2π]`. Positive multiples of `2π` → `2π`;
/// negative multiples → 0.
pub fn wrap_to_2pi(lambda: f64) -> f64 {
    if !lambda.is_finite() {
        return lambda;
    }
    let two_pi = 2.0 * PI;
    let positive = lambda > 0.0;
    let mut x = lambda.rem_euclid(two_pi);
    if x == 0.0 && positive {
        x = two_pi;
    }
    x
}

/// Wrap angles (radians) to `[-π, π]`. Odd ±π multiples keep sign.
pub fn wrap_to_pi(lambda: f64) -> f64 {
    if !lambda.is_finite() {
        return lambda;
    }
    wrap_to_2pi(lambda + PI) - PI
}

pub fn wrap_to_360_slice(xs: &mut [f64]) {
    for x in xs {
        *x = wrap_to_360(*x);
    }
}
pub fn wrap_to_180_slice(xs: &mut [f64]) {
    for x in xs {
        *x = wrap_to_180(*x);
    }
}
pub fn wrap_to_2pi_slice(xs: &mut [f64]) {
    for x in xs {
        *x = wrap_to_2pi(*x);
    }
}
pub fn wrap_to_pi_slice(xs: &mut [f64]) {
    for x in xs {
        *x = wrap_to_pi(*x);
    }
}

// ─── Elementary rotations (Phased Array Toolbox, degrees) ───────────────────

fn deg2rad(ang: f64) -> f64 {
    ang * PI / 180.0
}

/// Rotation about +x by `ang` degrees (counter-clockwise looking along +x).
pub fn rotx(ang_deg: f64) -> Rotm {
    let a = deg2rad(ang_deg);
    let (c, s) = (a.cos(), a.sin());
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

/// Rotation about +y by `ang` degrees.
pub fn roty(ang_deg: f64) -> Rotm {
    let a = deg2rad(ang_deg);
    let (c, s) = (a.cos(), a.sin());
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

/// Rotation about +z by `ang` degrees.
pub fn rotz(ang_deg: f64) -> Rotm {
    let a = deg2rad(ang_deg);
    let (c, s) = (a.cos(), a.sin());
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

// ─── Matrix helpers ─────────────────────────────────────────────────────────

pub fn rotm_mul(a: &Rotm, b: &Rotm) -> Rotm {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

pub fn rotm_transpose(r: &Rotm) -> Rotm {
    [
        [r[0][0], r[1][0], r[2][0]],
        [r[0][1], r[1][1], r[2][1]],
        [r[0][2], r[1][2], r[2][2]],
    ]
}

pub fn rotm_det(r: &Rotm) -> f64 {
    r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0])
}

pub fn rotm_mul_vec(r: &Rotm, v: [f64; 3]) -> [f64; 3] {
    [
        r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
        r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
        r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
    ]
}

pub fn eye4() -> Tform {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

pub fn tform_mul(a: &Tform, b: &Tform) -> Tform {
    let mut out = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            out[i][j] =
                a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + a[i][3] * b[3][j];
        }
    }
    out
}

/// Efficient SE(3) inverse: `[R' , -R'*t; 0 0 0 1]`.
pub fn tform_inv(t: &Tform) -> Result<Tform, CoreError> {
    let r = tform2rotm(t)?;
    let rt = rotm_transpose(&r);
    let p = tform2trvec(t)?;
    let tp = rotm_mul_vec(&rt, [-p[0], -p[1], -p[2]]);
    Ok(rotm2tform_with_tr(&rt, tp))
}

pub fn trvec2tform(tr: [f64; 3]) -> Tform {
    let mut t = eye4();
    t[0][3] = tr[0];
    t[1][3] = tr[1];
    t[2][3] = tr[2];
    t
}

pub fn tform2trvec(t: &Tform) -> Result<[f64; 3], CoreError> {
    if (t[3][0].abs() + t[3][1].abs() + t[3][2].abs() + (t[3][3] - 1.0).abs()) > 1e-9 {
        return Err(CoreError::InvalidParameter(
            "tform2trvec: expected a 4×4 homogeneous transform with bottom row [0 0 0 1]".into(),
        ));
    }
    Ok([t[0][3], t[1][3], t[2][3]])
}

pub fn rotm2tform(r: &Rotm) -> Tform {
    rotm2tform_with_tr(r, [0.0, 0.0, 0.0])
}

fn rotm2tform_with_tr(r: &Rotm, tr: [f64; 3]) -> Tform {
    [
        [r[0][0], r[0][1], r[0][2], tr[0]],
        [r[1][0], r[1][1], r[1][2], tr[1]],
        [r[2][0], r[2][1], r[2][2], tr[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

pub fn tform2rotm(t: &Tform) -> Result<Rotm, CoreError> {
    if (t[3][0].abs() + t[3][1].abs() + t[3][2].abs() + (t[3][3] - 1.0).abs()) > 1e-9 {
        return Err(CoreError::InvalidParameter(
            "tform2rotm: expected a 4×4 homogeneous transform with bottom row [0 0 0 1]".into(),
        ));
    }
    Ok([
        [t[0][0], t[0][1], t[0][2]],
        [t[1][0], t[1][1], t[1][2]],
        [t[2][0], t[2][1], t[2][2]],
    ])
}

// ─── Quaternions ────────────────────────────────────────────────────────────

pub fn quat_normalize(q: Quat) -> Result<Quat, CoreError> {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if !(n > 0.0) || !n.is_finite() {
        return Err(CoreError::InvalidParameter(
            "quatnormalize: zero-norm quaternion".into(),
        ));
    }
    Ok([q[0] / n, q[1] / n, q[2] / n, q[3] / n])
}

pub fn quat_conj(q: Quat) -> Quat {
    [q[0], -q[1], -q[2], -q[3]]
}

/// Hamilton product `q ⊗ r` (Aerospace / Robotics scalar-first).
pub fn quat_multiply(q: Quat, r: Quat) -> Quat {
    [
        r[0] * q[0] - r[1] * q[1] - r[2] * q[2] - r[3] * q[3],
        r[0] * q[1] + r[1] * q[0] - r[2] * q[3] + r[3] * q[2],
        r[0] * q[2] + r[1] * q[3] + r[2] * q[0] - r[3] * q[1],
        r[0] * q[3] - r[1] * q[2] + r[2] * q[1] + r[3] * q[0],
    ]
}

/// Passive Toolbox passive rotation of a row vector.
pub fn quat_rotate(q: Quat, v: [f64; 3]) -> Result<[f64; 3], CoreError> {
    let qn = quat_normalize(q)?;
    let r = quat2rotm(qn);
    // Passive: v' = R' v  (passive / frame)
    Ok(rotm_mul_vec(&rotm_transpose(&r), v))
}

/// Premultiply rotation matrix from a unit quaternion (Robotics Toolbox).
pub fn quat2rotm(q: Quat) -> Rotm {
    let qn = quat_normalize(q).unwrap_or(q);
    let (w, x, y, z) = (qn[0], qn[1], qn[2], qn[3]);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// Rotation matrix → unit quaternion (Shepperd; `w ≥ 0` when possible).
pub fn rotm2quat(r: &Rotm) -> Quat {
    let tr = r[0][0] + r[1][1] + r[2][2];
    let (w, x, y, z) = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        (
            0.25 * s,
            (r[2][1] - r[1][2]) / s,
            (r[0][2] - r[2][0]) / s,
            (r[1][0] - r[0][1]) / s,
        )
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        (
            (r[2][1] - r[1][2]) / s,
            0.25 * s,
            (r[0][1] + r[1][0]) / s,
            (r[0][2] + r[2][0]) / s,
        )
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        (
            (r[0][2] - r[2][0]) / s,
            (r[0][1] + r[1][0]) / s,
            0.25 * s,
            (r[1][2] + r[2][1]) / s,
        )
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        (
            (r[1][0] - r[0][1]) / s,
            (r[0][2] + r[2][0]) / s,
            (r[1][2] + r[2][1]) / s,
            0.25 * s,
        )
    };
    let q = [w, x, y, z];
    // Prefer the hemisphere with non-negative scalar part (MATLAB).
    if w < 0.0 {
        [-w, -x, -y, -z]
    } else {
        quat_normalize(q).unwrap_or(q)
    }
}

fn axis_letter(c: u8) -> Result<u8, CoreError> {
    match c {
        b'x' | b'X' => Ok(b'x'),
        b'y' | b'Y' => Ok(b'y'),
        b'z' | b'Z' => Ok(b'z'),
        _ => Err(CoreError::InvalidParameter(format!(
            "invalid Euler sequence character '{}'",
            c as char
        ))),
    }
}

fn parse_sequence(seq: &str) -> Result<[u8; 3], CoreError> {
    let b = seq.as_bytes();
    if b.len() != 3 {
        return Err(CoreError::InvalidParameter(format!(
            "Euler sequence must be 3 letters, got \"{seq}\""
        )));
    }
    Ok([axis_letter(b[0])?, axis_letter(b[1])?, axis_letter(b[2])?])
}

fn quat_from_axis_angle(axis: u8, ang: f64) -> Quat {
    let h = 0.5 * ang;
    let (c, s) = (h.cos(), h.sin());
    match axis {
        b'x' => [c, s, 0.0, 0.0],
        b'y' => [c, 0.0, s, 0.0],
        b'z' => [c, 0.0, 0.0, s],
        _ => [1.0, 0.0, 0.0, 0.0],
    }
}

/// Euler angles (radians) → quaternion. Default sequence `"ZYX"`.
///
/// For `"ZYX"`, `eul = [z, y, x]`. Intrinsic composition
/// `q = qz ⊗ qy ⊗ qx` (point rotates x then y then z).
pub fn eul2quat(eul: [f64; 3], sequence: &str) -> Result<Quat, CoreError> {
    let axes = parse_sequence(sequence)?;
    // Intrinsic: apply last axis first in the product from the right.
    let q0 = quat_from_axis_angle(axes[0], eul[0]);
    let q1 = quat_from_axis_angle(axes[1], eul[1]);
    let q2 = quat_from_axis_angle(axes[2], eul[2]);
    let q = quat_multiply(quat_multiply(q0, q1), q2);
    quat_normalize(q)
}

pub fn eul2rotm(eul: [f64; 3], sequence: &str) -> Result<Rotm, CoreError> {
    Ok(quat2rotm(eul2quat(eul, sequence)?))
}

fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    x.max(lo).min(hi)
}

/// Quaternion → Euler angles (radians). Default `"ZYX"`.
pub fn quat2eul(q: Quat, sequence: &str) -> Result<[f64; 3], CoreError> {
    rotm2eul(&quat2rotm(quat_normalize(q)?), sequence)
}

/// Rotation matrix → Euler angles (radians). Default `"ZYX"`.
pub fn rotm2eul(r: &Rotm, sequence: &str) -> Result<[f64; 3], CoreError> {
    let axes = parse_sequence(sequence)?;
    // Closed forms for the common sequences; general path via relative angles.
    match axes {
        [b'z', b'y', b'x'] => {
            // ZYX (yaw-pitch-roll): eul = [z, y, x]
            let sy = clamp(-r[2][0], -1.0, 1.0);
            let y = sy.asin();
            let cy = y.cos();
            let (z, x) = if cy.abs() > 1e-8 {
                (r[1][0].atan2(r[0][0]), r[2][1].atan2(r[2][2]))
            } else {
                // Gimbal lock: set x = 0, absorb into z.
                (r[0][1].atan2(r[1][1]), 0.0)
            };
            Ok([z, y, x])
        }
        [b'x', b'y', b'z'] => {
            let sy = clamp(r[0][2], -1.0, 1.0);
            let y = sy.asin();
            let cy = y.cos();
            let (x, z) = if cy.abs() > 1e-8 {
                ((-r[1][2]).atan2(r[2][2]), (-r[0][1]).atan2(r[0][0]))
            } else {
                (r[1][0].atan2(r[1][1]), 0.0)
            };
            Ok([x, y, z])
        }
        [b'z', b'y', b'z'] => {
            let cy = clamp(r[2][2], -1.0, 1.0);
            let y = cy.acos();
            let sy = y.sin();
            let (z1, z3) = if sy.abs() > 1e-8 {
                (r[1][2].atan2(r[0][2]), r[2][1].atan2(-r[2][0]))
            } else {
                (r[0][1].atan2(r[0][0]), 0.0)
            };
            Ok([z1, y, z3])
        }
        _ => {
            // General intrinsic sequence via successive axis extractions on a
            // working copy of R (Shoemake). Adequate for the remaining sequences.
            general_rotm2eul(r, axes)
        }
    }
}

fn general_rotm2eul(r: &Rotm, axes: [u8; 3]) -> Result<[f64; 3], CoreError> {
    // R = R_a(a0) R_b(a1) R_c(a2); extract with atan2 on matrix elements.
    let a = axes[0];
    let b = axes[1];
    let c = axes[2];
    if a != c {
        // Tait–Bryan
        let (i, j, k) = axis_ijk(a, b, c)?;
        let sy = clamp(r[i][k], -1.0, 1.0);
        let parity = axis_parity(i, j, k);
        let y = if parity { (-sy).asin() } else { sy.asin() };
        let cy = y.cos();
        let (a0, a2) = if cy.abs() > 1e-8 {
            if parity {
                ((-r[j][k]).atan2(r[k][k]), (-r[i][j]).atan2(r[i][i]))
            } else {
                (r[j][k].atan2(r[k][k]), r[i][j].atan2(r[i][i]))
            }
        } else if parity {
            (r[k][j].atan2(r[j][j]), 0.0)
        } else {
            ((-r[k][j]).atan2(r[j][j]), 0.0)
        };
        Ok([a0, y, a2])
    } else {
        // Proper Euler (repeated axis)
        let (i, j, k) = axis_ijk_proper(a, b)?;
        let cy = clamp(r[i][i], -1.0, 1.0);
        let y = cy.acos();
        let sy = y.sin();
        let (a0, a2) = if sy.abs() > 1e-8 {
            (r[j][i].atan2(r[k][i]), r[i][j].atan2(-r[i][k]))
        } else {
            (r[j][k].atan2(r[j][j]), 0.0)
        };
        Ok([a0, y, a2])
    }
}

fn axis_index(ax: u8) -> usize {
    match ax {
        b'x' => 0,
        b'y' => 1,
        b'z' => 2,
        _ => 0,
    }
}

fn axis_ijk(a: u8, b: u8, c: u8) -> Result<(usize, usize, usize), CoreError> {
    let i = axis_index(a);
    let j = axis_index(b);
    let k = axis_index(c);
    if i == j || j == k || i == k {
        return Err(CoreError::InvalidParameter(
            "Tait–Bryan sequence must use three distinct axes".into(),
        ));
    }
    Ok((i, j, k))
}

fn axis_parity(i: usize, j: usize, k: usize) -> bool {
    // Odd permutation of (0,1,2) → true.
    let p = [i, j, k];
    let mut inv = 0;
    for a in 0..3 {
        for b in (a + 1)..3 {
            if p[a] > p[b] {
                inv += 1;
            }
        }
    }
    inv % 2 == 1
}

fn axis_ijk_proper(a: u8, b: u8) -> Result<(usize, usize, usize), CoreError> {
    let i = axis_index(a);
    let j = axis_index(b);
    if i == j {
        return Err(CoreError::InvalidParameter(
            "proper Euler middle axis must differ".into(),
        ));
    }
    let k = 3 - i - j;
    Ok((i, j, k))
}

/// Spherical linear interpolation (shortest arc). `t` in `[0, 1]`.
pub fn slerp(q1: Quat, q2: Quat, t: f64) -> Result<Quat, CoreError> {
    let a = quat_normalize(q1)?;
    let mut b = quat_normalize(q2)?;
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    let dot = clamp(dot, -1.0, 1.0);
    if dot > 0.9995 {
        // Near-linear fallback.
        let out = [
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
            a[3] + t * (b[3] - a[3]),
        ];
        return quat_normalize(out);
    }
    let theta_0 = dot.acos();
    let theta = theta_0 * t;
    let s0 = (theta_0 - theta).sin() / theta_0.sin();
    let s1 = theta.sin() / theta_0.sin();
    Ok([
        s0 * a[0] + s1 * b[0],
        s0 * a[1] + s1 * b[1],
        s0 * a[2] + s1 * b[2],
        s0 * a[3] + s1 * b[3],
    ])
}

// ─── Forward kinematics ─────────────────────────────────────────────────────

/// One standard DH row: `[a, alpha, d, theta]` (radians for angles).
///
/// Homogeneous transform (Craig / MATLAB Robotics `setFixedTransform(...,"dh")`):
/// `RotZ(theta) * TransZ(d) * TransX(a) * RotX(alpha)`.
pub fn dh_transform(a: f64, alpha: f64, d: f64, theta: f64) -> Tform {
    let (ct, st) = (theta.cos(), theta.sin());
    let (ca, sa) = (alpha.cos(), alpha.sin());
    [
        [ct, -st * ca, st * sa, a * ct],
        [st, ct * ca, -ct * sa, a * st],
        [0.0, sa, ca, d],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Serial FK from an `n×4` DH table. `q[i]` replaces `theta` on revolute joint `i`.
///
/// Returns `(T_ee, intermediates)` where `intermediates[k]` is the transform
/// after joint `k` (length `n`), and `T_ee = intermediates[n-1]`.
pub fn fkine_dh(dh: &[[f64; 4]], q: &[f64]) -> Result<(Tform, Vec<Tform>), CoreError> {
    if dh.len() != q.len() {
        return Err(CoreError::DimensionMismatch {
            expected: dh.len(),
            got: q.len(),
        });
    }
    let mut t = eye4();
    let mut intermediates = Vec::with_capacity(dh.len());
    for (row, &qi) in dh.iter().zip(q.iter()) {
        let (a, alpha, d, _theta0) = (row[0], row[1], row[2], row[3]);
        // Revolute: configuration supplies theta (MATLAB ignores the table theta).
        t = tform_mul(&t, &dh_transform(a, alpha, d, qi));
        intermediates.push(t);
    }
    Ok((t, intermediates))
}

/// Axis/offset serial chain: for each joint, rotate about `axes[i]` by `q[i]`
/// (radians) then translate by `offsets[i]` in the new frame.
///
/// `axes` and `offsets` are length `n`. Axes need not be unit; they are
/// normalized. Useful for planar biped legs without a full DH table.
pub fn fkine_joints(
    axes: &[[f64; 3]],
    offsets: &[[f64; 3]],
    q: &[f64],
) -> Result<(Tform, Vec<Tform>), CoreError> {
    if axes.len() != q.len() || offsets.len() != q.len() {
        return Err(CoreError::InvalidParameter(
            "fkine_joints: axes, offsets, and q must have the same length".into(),
        ));
    }
    let mut t = eye4();
    let mut intermediates = Vec::with_capacity(q.len());
    for i in 0..q.len() {
        let ax = normalize3(axes[i])?;
        let r = axis_angle_rotm(ax, q[i]);
        let joint = rotm2tform_with_tr(&r, offsets[i]);
        t = tform_mul(&t, &joint);
        intermediates.push(t);
    }
    Ok((t, intermediates))
}

fn normalize3(v: [f64; 3]) -> Result<[f64; 3], CoreError> {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(n > 0.0) {
        return Err(CoreError::InvalidParameter(
            "fkine_joints: joint axis must be non-zero".into(),
        ));
    }
    Ok([v[0] / n, v[1] / n, v[2] / n])
}

fn axis_angle_rotm(axis: [f64; 3], ang: f64) -> Rotm {
    let (c, s) = (ang.cos(), ang.sin());
    let (x, y, z) = (axis[0], axis[1], axis[2]);
    let c1 = 1.0 - c;
    [
        [c + x * x * c1, x * y * c1 - z * s, x * z * c1 + y * s],
        [y * x * c1 + z * s, c + y * y * c1, y * z * c1 - x * s],
        [z * x * c1 - y * s, z * y * c1 + x * s, c + z * z * c1],
    ]
}

// ─── Numerical Jacobian & DLS IK ────────────────────────────────────────────

/// Central-difference Jacobian of `f: R^n → R^m`.
///
/// `J[i][j] ≈ (f_i(x+h e_j) - f_i(x-h e_j)) / (2h)`.
pub fn numjac<F>(mut f: F, x: &[f64], step: f64) -> Result<Vec<Vec<f64>>, CoreError>
where
    F: FnMut(&[f64]) -> Result<Vec<f64>, CoreError>,
{
    if x.is_empty() {
        return Err(CoreError::InvalidParameter(
            "numjac: x must be non-empty".into(),
        ));
    }
    if !(step > 0.0) || !step.is_finite() {
        return Err(CoreError::InvalidParameter(
            "numjac: step must be a positive finite scalar".into(),
        ));
    }
    let y0 = f(x)?;
    let m = y0.len();
    let n = x.len();
    let mut j = vec![vec![0.0; n]; m];
    let mut xp = x.to_vec();
    let mut xm = x.to_vec();
    for col in 0..n {
        let h = step * (1.0 + x[col].abs());
        xp[col] = x[col] + h;
        xm[col] = x[col] - h;
        let yp = f(&xp)?;
        let ym = f(&xm)?;
        if yp.len() != m || ym.len() != m {
            return Err(CoreError::InvalidParameter(
                "numjac: f must return a fixed-length vector".into(),
            ));
        }
        let den = 2.0 * h;
        for row in 0..m {
            j[row][col] = (yp[row] - ym[row]) / den;
        }
        xp[col] = x[col];
        xm[col] = x[col];
    }
    Ok(j)
}

/// Pose residual between current and desired 4×4 transforms: `[dx dy dz wx wy wz]`.
///
/// Orientation uses the rotation-vector of `R_err = R_des' * R_cur`
/// (zero when frames coincide).
pub fn pose_error(t_cur: &Tform, t_des: &Tform) -> Result<[f64; 6], CoreError> {
    let p_c = tform2trvec(t_cur)?;
    let p_d = tform2trvec(t_des)?;
    let r_c = tform2rotm(t_cur)?;
    let r_d = tform2rotm(t_des)?;
    let r_err = rotm_mul(&rotm_transpose(&r_d), &r_c);
    let w = rotm_to_rotvec(&r_err);
    Ok([
        p_c[0] - p_d[0],
        p_c[1] - p_d[1],
        p_c[2] - p_d[2],
        w[0],
        w[1],
        w[2],
    ])
}

fn rotm_to_rotvec(r: &Rotm) -> [f64; 3] {
    // vee(log(R)) via axis-angle.
    let cos_th = clamp(0.5 * (r[0][0] + r[1][1] + r[2][2] - 1.0), -1.0, 1.0);
    let th = cos_th.acos();
    if th.abs() < 1e-12 {
        return [0.0, 0.0, 0.0];
    }
    let s = 2.0 * th.sin();
    if s.abs() < 1e-12 {
        // θ ≈ π: use diagonal.
        let mut axis = [
            (r[0][0] + 1.0).max(0.0).sqrt(),
            (r[1][1] + 1.0).max(0.0).sqrt(),
            (r[2][2] + 1.0).max(0.0).sqrt(),
        ];
        if r[2][1] < 0.0 {
            axis[0] = -axis[0];
        }
        if r[0][2] < 0.0 {
            axis[1] = -axis[1];
        }
        if r[1][0] < 0.0 {
            axis[2] = -axis[2];
        }
        let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if n > 0.0 {
            return [axis[0] / n * th, axis[1] / n * th, axis[2] / n * th];
        }
        return [th, 0.0, 0.0];
    }
    [
        (r[2][1] - r[1][2]) / s * th,
        (r[0][2] - r[2][0]) / s * th,
        (r[1][0] - r[0][1]) / s * th,
    ]
}

/// Damped least-squares inverse kinematics.
///
/// `fk(q) →` either a length-3 position or a length-6 pose residual already
/// relative to the target is **not** assumed — instead `fk` returns a flat
/// vector matching `target.len()`. The step is
/// `dq = −Jᵀ (J Jᵀ + λ² I)⁻¹ e` with central-difference `J`.
pub fn ikine_dls<F>(
    mut fk: F,
    target: &[f64],
    q0: &[f64],
    damping: f64,
    tol: f64,
    max_iter: usize,
    jac_step: f64,
) -> Result<(Vec<f64>, bool, usize), CoreError>
where
    F: FnMut(&[f64]) -> Result<Vec<f64>, CoreError>,
{
    if q0.is_empty() || target.is_empty() {
        return Err(CoreError::InvalidParameter(
            "ikine_dls: q0 and target must be non-empty".into(),
        ));
    }
    if !(damping >= 0.0) || !damping.is_finite() {
        return Err(CoreError::InvalidParameter(
            "ikine_dls: damping must be a non-negative finite scalar".into(),
        ));
    }
    if !(tol > 0.0) || !tol.is_finite() {
        return Err(CoreError::InvalidParameter(
            "ikine_dls: tol must be a positive finite scalar".into(),
        ));
    }
    let mut q = q0.to_vec();
    let m = target.len();
    let n = q.len();
    let lam2 = damping * damping;
    for iter in 1..=max_iter {
        let y = fk(&q)?;
        if y.len() != m {
            return Err(CoreError::InvalidParameter(format!(
                "ikine_dls: fk returned length {}, expected {}",
                y.len(),
                m
            )));
        }
        let mut e = vec![0.0; m];
        let mut err_norm = 0.0;
        for i in 0..m {
            e[i] = y[i] - target[i];
            err_norm += e[i] * e[i];
        }
        err_norm = err_norm.sqrt();
        if err_norm < tol {
            return Ok((q, true, iter));
        }
        let j = numjac(|x| fk(x), &q, jac_step)?; // FnMut reborrow
        // Solve (J Jᵀ + λ² I) x = e, then dq = -Jᵀ x.
        let mut a = vec![vec![0.0; m]; m];
        for i in 0..m {
            for k in 0..m {
                let mut s = 0.0;
                for col in 0..n {
                    s += j[i][col] * j[k][col];
                }
                a[i][k] = s;
            }
            a[i][i] += lam2;
        }
        let x = solve_spd(&a, &e)?;
        let mut dq = vec![0.0; n];
        for col in 0..n {
            let mut s = 0.0;
            for i in 0..m {
                s += j[i][col] * x[i];
            }
            dq[col] = -s;
        }
        for i in 0..n {
            q[i] += dq[i];
        }
        if iter == max_iter {
            let yf = fk(&q)?;
            let mut en = 0.0;
            for i in 0..m {
                let d = yf[i] - target[i];
                en += d * d;
            }
            return Ok((q, en.sqrt() < tol, iter));
        }
    }
    Ok((q, false, max_iter))
}

fn solve_spd(a: &[Vec<f64>], b: &[f64]) -> Result<Vec<f64>, CoreError> {
    let n = b.len();
    let mut m = a.to_vec();
    let mut x = b.to_vec();
    // Simple Gaussian elimination with partial pivoting (m small: ≤ 6).
    for k in 0..n {
        let mut piv = k;
        for i in (k + 1)..n {
            if m[i][k].abs() > m[piv][k].abs() {
                piv = i;
            }
        }
        if m[piv][k].abs() < 1e-18 {
            return Err(CoreError::SingularMatrix);
        }
        m.swap(k, piv);
        x.swap(k, piv);
        let diag = m[k][k];
        for i in (k + 1)..n {
            let f = m[i][k] / diag;
            for j in k..n {
                m[i][j] -= f * m[k][j];
            }
            x[i] -= f * x[k];
        }
    }
    for i in (0..n).rev() {
        let mut s = x[i];
        for j in (i + 1)..n {
            s -= m[i][j] * x[j];
        }
        x[i] = s / m[i][i];
    }
    Ok(x)
}

// ─── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2;

    fn assert_close(a: f64, b: f64, tol: f64) {
        assert!(
            (a - b).abs() < tol || (a.is_nan() && b.is_nan()),
            "{a} ≉ {b} (tol {tol})"
        );
    }

    fn assert_quat_close(a: Quat, b: Quat, tol: f64) {
        // Quaternions q and −q are the same rotation.
        let d1: f64 = (0..4).map(|i| (a[i] - b[i]).abs()).sum();
        let d2: f64 = (0..4).map(|i| (a[i] + b[i]).abs()).sum();
        assert!(d1.min(d2) < 4.0 * tol, "{a:?} ≉ ±{b:?}");
    }

    #[test]
    fn wrap_to_pi_matlab_example() {
        let lambda = [-2.0 * PI, -PI - 0.1, -PI, -2.8, 3.1, PI, PI + 1.0, 2.0 * PI];
        let got: Vec<f64> = lambda.iter().map(|&x| wrap_to_pi(x)).collect();
        let exp = [
            0.0,
            3.041592653589793,
            -PI,
            -2.8,
            3.1,
            PI,
            -2.141592653589793,
            0.0,
        ];
        for (g, e) in got.iter().zip(exp.iter()) {
            assert_close(*g, *e, 1e-12);
        }
    }

    #[test]
    fn wrap_to_2pi_matlab_example() {
        let lambda = [-2.0 * PI, -PI - 0.1, -PI, -2.8, 3.1, PI, PI + 1.0, 2.0 * PI];
        let got: Vec<f64> = lambda.iter().map(|&x| wrap_to_2pi(x)).collect();
        let exp = [
            0.0,
            3.041592653589793,
            PI,
            3.483185307179586,
            3.1,
            PI,
            4.141592653589793,
            2.0 * PI,
        ];
        for (g, e) in got.iter().zip(exp.iter()) {
            assert_close(*g, *e, 1e-12);
        }
    }

    #[test]
    fn wrap_to_180_matlab_example() {
        let lon = [-400.0, -190.0, -180.0, -175.0, 175.0, 180.0, 190.0, 380.0];
        let got: Vec<f64> = lon.iter().map(|&x| wrap_to_180(x)).collect();
        let exp = [-40.0, 170.0, -180.0, -175.0, 175.0, 180.0, -170.0, 20.0];
        for (g, e) in got.iter().zip(exp.iter()) {
            assert_close(*g, *e, 1e-12);
        }
    }

    #[test]
    fn wrap_to_360_matlab_example() {
        let lon = [-720.0, -400.0, -360.0, -355.0, 350.0, 360.0, 370.0, 720.0];
        let got: Vec<f64> = lon.iter().map(|&x| wrap_to_360(x)).collect();
        let exp = [0.0, 320.0, 0.0, 5.0, 350.0, 360.0, 10.0, 360.0];
        for (g, e) in got.iter().zip(exp.iter()) {
            assert_close(*g, *e, 1e-12);
        }
    }

    #[test]
    fn rotx_30_matlab() {
        let r = rotx(30.0);
        assert_close(r[0][0], 1.0, 1e-12);
        assert_close(r[1][1], 3f64.sqrt() / 2.0, 1e-12);
        assert_close(r[1][2], -0.5, 1e-12);
        assert_close(r[2][1], 0.5, 1e-12);
        assert_close(r[2][2], 3f64.sqrt() / 2.0, 1e-12);
        let y = rotm_mul_vec(&r, [2.0, -2.0, 4.0]);
        assert_close(y[0], 2.0, 1e-12);
        assert_close(y[1], -3.7320508075688776, 1e-12);
        assert_close(y[2], 2.4641016151377544, 1e-12);
    }

    #[test]
    fn rot_identities() {
        for ang in [0.0, 15.0, 45.0, 90.0, 180.0, -30.0] {
            for r in [rotx(ang), roty(ang), rotz(ang)] {
                let rt = rotm_mul(&r, &rotm_transpose(&r));
                for i in 0..3 {
                    for j in 0..3 {
                        assert_close(rt[i][j], if i == j { 1.0 } else { 0.0 }, 1e-12);
                    }
                }
                assert_close(rotm_det(&r), 1.0, 1e-12);
            }
        }
    }

    #[test]
    fn quatmultiply_matlab_example() {
        let q = [1.0, 0.0, 1.0, 0.0];
        let r = [1.0, 0.5, 0.5, 0.75];
        let m = quat_multiply(q, r);
        assert_close(m[0], 0.5, 1e-12);
        assert_close(m[1], 1.25, 1e-12);
        assert_close(m[2], 1.5, 1e-12);
        assert_close(m[3], 0.25, 1e-12);
    }

    #[test]
    fn quatrotate_matlab_example() {
        let n = quat_rotate([1.0, 0.0, 1.0, 0.0], [1.0, 1.0, 1.0]).unwrap();
        assert_close(n[0], -1.0, 1e-12);
        assert_close(n[1], 1.0, 1e-12);
        assert_close(n[2], 1.0, 1e-12);
    }

    #[test]
    fn eul2quat_zyx_matlab() {
        let q = eul2quat([0.0, PI / 2.0, 0.0], "ZYX").unwrap();
        assert_quat_close(q, [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2, 0.0], 1e-12);
    }

    #[test]
    fn eul2rotm_zyx_matlab() {
        let r = eul2rotm([0.0, PI / 2.0, 0.0], "ZYX").unwrap();
        assert_close(r[0][0], 0.0, 1e-12);
        assert_close(r[0][2], 1.0, 1e-12);
        assert_close(r[1][1], 1.0, 1e-12);
        assert_close(r[2][0], -1.0, 1e-12);
        assert_close(r[2][2], 0.0, 1e-12);
    }

    #[test]
    fn rotm2quat_matlab() {
        let r = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        let q = rotm2quat(&r);
        assert_quat_close(q, [FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2, 0.0], 1e-12);
    }

    #[test]
    fn quat2eul_zyx_matlab() {
        let e = quat2eul([FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0, 0.0], "ZYX").unwrap();
        assert_close(e[0], 0.0, 1e-3);
        assert_close(e[1], 0.0, 1e-3);
        assert_close(e[2], PI / 2.0, 1e-3);
    }

    #[test]
    fn rotm2eul_zyx_matlab() {
        let r = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        let e = rotm2eul(&r, "ZYX").unwrap();
        assert_close(e[0], 0.0, 1e-12);
        assert_close(e[1], PI / 2.0, 1e-12);
        assert_close(e[2], 0.0, 1e-12);
    }

    #[test]
    fn quat_rotm_roundtrip() {
        let euls = [
            [0.1, -0.2, 0.3],
            [0.0, PI / 2.0, 0.0],
            [PI / 3.0, 0.0, -PI / 4.0],
        ];
        for e in euls {
            let q = eul2quat(e, "ZYX").unwrap();
            let r = quat2rotm(q);
            let q2 = rotm2quat(&r);
            assert_quat_close(q, q2, 1e-12);
            let e2 = quat2eul(q, "ZYX").unwrap();
            let r2 = eul2rotm(e2, "ZYX").unwrap();
            for i in 0..3 {
                for j in 0..3 {
                    assert_close(r[i][j], r2[i][j], 1e-10);
                }
            }
        }
    }

    #[test]
    fn slerp_midpoint_cancels_opposite_yaw() {
        let a = eul2quat([PI / 4.0, 0.0, 0.0], "ZYX").unwrap();
        let c = eul2quat([-PI / 4.0, 0.0, 0.0], "ZYX").unwrap();
        let b = slerp(a, c, 0.5).unwrap();
        let e = quat2eul(b, "ZYX").unwrap();
        assert_close(e[0], 0.0, 1e-10);
        assert_close(e[1], 0.0, 1e-10);
        assert_close(e[2], 0.0, 1e-10);
    }

    #[test]
    fn tform_roundtrip_and_inv() {
        let r = rotx(30.0);
        let t = rotm2tform_with_tr(&r, [1.0, 2.0, 3.0]);
        let r2 = tform2rotm(&t).unwrap();
        let p = tform2trvec(&t).unwrap();
        assert_close(p[0], 1.0, 1e-14);
        assert_close(p[1], 2.0, 1e-14);
        assert_close(p[2], 3.0, 1e-14);
        for i in 0..3 {
            for j in 0..3 {
                assert_close(r[i][j], r2[i][j], 1e-14);
            }
        }
        let inv = tform_inv(&t).unwrap();
        let id = tform_mul(&t, &inv);
        for i in 0..4 {
            for j in 0..4 {
                assert_close(id[i][j], if i == j { 1.0 } else { 0.0 }, 1e-12);
            }
        }
        let t2 = trvec2tform([1.0, 2.0, 3.0]);
        assert_close(tform2trvec(&t2).unwrap()[1], 2.0, 1e-14);
    }

    #[test]
    fn fkine_dh_two_link_planar() {
        // Two-link planar arm in x–y: a1=1, a2=1, all other DH zero.
        let dh = [[1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
        let (t, mid) = fkine_dh(&dh, &[0.0, 0.0]).unwrap();
        assert_eq!(mid.len(), 2);
        let p = tform2trvec(&t).unwrap();
        assert_close(p[0], 2.0, 1e-12);
        assert_close(p[1], 0.0, 1e-12);
        let (t2, _) = fkine_dh(&dh, &[PI / 2.0, 0.0]).unwrap();
        let p2 = tform2trvec(&t2).unwrap();
        assert_close(p2[0], 0.0, 1e-12);
        assert_close(p2[1], 2.0, 1e-12);
    }

    #[test]
    fn fkine_joints_matches_planar() {
        let axes = [[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]];
        let offsets = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let (t, _) = fkine_joints(&axes, &offsets, &[PI / 2.0, -PI / 2.0]).unwrap();
        let p = tform2trvec(&t).unwrap();
        assert_close(p[0], 1.0, 1e-12);
        assert_close(p[1], 1.0, 1e-12);
    }

    #[test]
    fn numjac_linear() {
        // f(x) = [2 x1 + 3 x2; 4 x1]
        let j = numjac(
            |x| Ok(vec![2.0 * x[0] + 3.0 * x[1], 4.0 * x[0]]),
            &[1.0, -2.0],
            1e-6,
        )
        .unwrap();
        assert_close(j[0][0], 2.0, 1e-8);
        assert_close(j[0][1], 3.0, 1e-8);
        assert_close(j[1][0], 4.0, 1e-8);
        assert_close(j[1][1], 0.0, 1e-8);
    }

    #[test]
    fn ikine_dls_two_link_reaches_target() {
        let dh = [[1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
        let target = [1.0, 1.0, 0.0];
        let (q, ok, iters) = ikine_dls(
            |q| {
                let (t, _) = fkine_dh(&dh, q)?;
                Ok(tform2trvec(&t)?.to_vec())
            },
            &target,
            &[0.2, 0.2],
            0.05,
            1e-8,
            80,
            1e-6,
        )
        .unwrap();
        assert!(ok, "failed to converge in {iters} iters, q={q:?}");
        let (t, _) = fkine_dh(&dh, &q).unwrap();
        let p = tform2trvec(&t).unwrap();
        assert_close(p[0], 1.0, 1e-6);
        assert_close(p[1], 1.0, 1e-6);
    }
}
