---
title: IMU tilt estimation — Madgwick, Mahony, and EKF
order: 120
---

# IMU tilt estimation

Compare three orientation estimators on **synthetic** IMU data for a
static pitch: Madgwick’s gradient-descent AHRS, Mahony’s complementary
filter, and a two-state extended Kalman filter. Gyro is in **rad/s**;
quaternions are `[w; x; y; z]`.

> [!NOTE]
> MATLAB Sensor Fusion Toolbox `imufilter` / `ahrsfilter` are
> error-state Kalman filters with gyro-bias and disturbance states.
> rustlab’s `madgwick` / `mahony` follow the published step algorithms
> (one quaternion, explicit gains). Use `ekf_predict` / `ekf_update`
> when you want a custom process model.

```rustlab
seed(7);
th = 25 * pi / 180;          % true pitch about y
g_body = [-sin(th); 0; cos(th)];
qh = [cos(th/2); 0; sin(th/2); 0];
dt = 0.01;
N = 400;
t = (0:N-1) * dt;
```

## Madgwick and Mahony

```rustlab
q_mad = [1; 0; 0; 0];
q_mah = [1; 0; 0; 0];
eInt = [0; 0; 0];
err_mad = zeros(1, N);
err_mah = zeros(1, N);
for k = 1:N
  gyro = 0.015 * randn(3, 1);
  accel = g_body + 0.04 * randn(3, 1);
  q_mad = madgwick(q_mad, gyro, accel, 0.12, dt);
  [q_mah, eInt] = mahony(q_mah, gyro, accel, 1.5, 0.02, dt, eInt);
  err_mad(k) = min(norm(q_mad - qh), norm(q_mad + qh));
  err_mah(k) = min(norm(q_mah - qh), norm(q_mah + qh));
end
```

```rustlab
figure();
plot(t, err_mad, "b-", t, err_mah, "r-");
legend("Madgwick", "Mahony");
title("Quaternion error vs true pitch");
xlabel("time (s)");
ylabel("min ||q ± q_true||");
savefig("ahrs_err.svg");
```

Final errors (smaller is better):

```rustlab
[err_mad(end), err_mah(end)]
```

## EKF on pitch and rate

State `x = [θ; ω]`, measurement = body gravity `[−sin θ; cos θ]`.

```rustlab
f = @(x) [x(1) + dt * x(2); x(2)];
F = [1, dt; 0, 1];
h = @(x) [-sin(x(1)); cos(x(1))];
H_of = @(x) [-cos(x(1)), 0; -sin(x(1)), 0];

x = [0; 0];
P = diag([1, 1]);
Q = diag([1e-5, 1e-4]);
R = 0.03 * eye(2);
ths = zeros(1, N);
for k = 1:N
  accel = g_body([1, 3]) + 0.04 * randn(2, 1);
  [x, P] = ekf_predict(x, P, f, F, Q);
  [x, P, K] = ekf_update(x, P, accel, h, H_of(x), R);
  ths(k) = x(1);
end
```

```rustlab
figure();
plot(t, ths * 180/pi, "b-", t, th * 180/pi * ones(1, N), "k--");
legend("EKF", "true");
title("EKF pitch (deg)");
xlabel("time (s)");
ylabel("θ (deg)");
savefig("ekf_pitch.svg");
ths(end) * 180/pi
```

## Steady-state design check

`lqe` is the dual of `lqr` (same CARE). For the classic
`A=[0 1;1 0]`, `G=[1;1]`, `C=[1 0]`, `Q=R=1`, the gain is `1+√2`.

```rustlab
[L, Pcare, E] = lqe([0, 1; 1, 0], [1; 1], [1, 0], 1, 1);
[L, 1 + sqrt(2)]
```
