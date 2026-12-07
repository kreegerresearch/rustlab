//! Continuous extensions (dense output) for Dormand–Prince 5(4) and
//! Bogacki–Shampine 3(2).

/// Shampine's order-4 interpolant for DP5(4):
/// `y(t_n + θ h) = y_n + h Σᵢ bᵢ(θ) kᵢ`, with polynomial coefficients for
/// `θ, θ², θ³, θ⁴` on each of the 7 stages (stage 2 is identically zero).
///
/// Source: Hairer/Norsett/Wanner I §II.6 / rklib `rkdp54_dense_coefficients`.
pub fn dp54_interp(theta: f64, y: &[f64], h: f64, k: &[Vec<f64>]) -> Vec<f64> {
    debug_assert_eq!(k.len(), 7);
    let t = theta;
    let t2 = t * t;
    let t3 = t2 * t;
    let t4 = t3 * t;
    // b_i(θ) = c1·θ + c2·θ² + c3·θ³ + c4·θ⁴
    const B: [[f64; 4]; 7] = [
        [
            1.0,
            -8048581381.0 / 2820520608.0,
            8663915743.0 / 2820520608.0,
            -12715105075.0 / 11282082432.0,
        ],
        [0.0, 0.0, 0.0, 0.0],
        [
            0.0,
            131558114200.0 / 32700410799.0,
            -68118460800.0 / 10900136933.0,
            87487479700.0 / 32700410799.0,
        ],
        [
            0.0,
            -1754552775.0 / 470086768.0,
            14199869525.0 / 1410260304.0,
            -10690763975.0 / 1880347072.0,
        ],
        [
            0.0,
            127303824393.0 / 49829197408.0,
            -318862633887.0 / 49829197408.0,
            701980252875.0 / 199316789632.0,
        ],
        [
            0.0,
            -282668133.0 / 205662961.0,
            2019193451.0 / 616988883.0,
            -1453857185.0 / 822651844.0,
        ],
        [
            0.0,
            40617522.0 / 29380423.0,
            -110615467.0 / 29380423.0,
            69997945.0 / 29380423.0,
        ],
    ];
    let n = y.len();
    let mut out = y.to_vec();
    for i in 0..7 {
        let bi = B[i][0] * t + B[i][1] * t2 + B[i][2] * t3 + B[i][3] * t4;
        if bi == 0.0 {
            continue;
        }
        for j in 0..n {
            out[j] += h * bi * k[i][j];
        }
    }
    out
}

/// Cubic Hermite interpolant for Bogacki–Shampine using FSAL stages
/// `k1 = f(t_n, y_n)` and `k4 = f(t_n+h, y_{n+1})`:
/// `y(θ) = (1−θ) y_n + θ y_{n+1} + θ(θ−1) ((1−2θ)(y_{n+1}−y_n) + (θ−1) h k1 + θ h k4)`.
pub fn bs32_interp(theta: f64, y0: &[f64], y1: &[f64], h: f64, k1: &[f64], k4: &[f64]) -> Vec<f64> {
    let n = y0.len();
    let mut out = vec![0.0; n];
    for j in 0..n {
        let dy = y1[j] - y0[j];
        out[j] = (1.0 - theta) * y0[j]
            + theta * y1[j]
            + theta
                * (theta - 1.0)
                * ((1.0 - 2.0 * theta) * dy + (theta - 1.0) * h * k1[j] + theta * h * k4[j]);
    }
    out
}
