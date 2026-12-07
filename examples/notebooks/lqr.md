---
title: LQR Design — Continuous and Discrete
---

# Linear-Quadratic Regulator Design

The LQR problem picks a state-feedback gain $K$ that minimises a quadratic
cost while guaranteeing closed-loop stability for a stabilisable plant.
rustlab's `lqr` / `dlqr` match MATLAB's calling conventions:

$$
u = -Kx,\qquad
[K,S,P] = \mathrm{lqr}(A,B,Q,R[,N]),\qquad
P = \operatorname{eig}(A-BK).
$$

$S$ solves the continuous (CARE) or discrete (DARE) algebraic Riccati
equation. An optional cross term $N$ enters the cost as
$x^\top Q x + u^\top R u + 2 x^\top N u$.

## Continuous double integrator

Plant $\ddot y = u$, weights favouring position over velocity:

```rustlab
A = [0, 1; 0, 0];
B = [0; 1];
Q = diag([10, 1]);
R = 1;
[K, S, P] = lqr(A, B, Q, R);
fprintf("K = [%.4f, %.4f]\n", K(1), K(2));
fprintf("poles: %.3f%+.3fj, %.3f%+.3fj\n", ...
    real(P(1)), imag(P(1)), real(P(2)), imag(P(2)));
```

Closed-loop response from $x(0) = [1; 0]$ via RK4:

```rustlab
A_cl = A - B * K;
f = @(t, y) A_cl * y;
t = linspace(0, 6, 301);
Y = rk4(f, [1; 0], t);   # nt×2, same layout as ode45
x1 = Y(:, 1);
x2 = Y(:, 2);
u = -(K(1) * x1 + K(2) * x2);

figure()
subplot(2, 1, 1)
plot(t, x1, t, x2)
xlabel("time (s)")
ylabel("state")
title("Continuous LQR — double integrator")
legend("position", "velocity")
grid on

subplot(2, 1, 2)
plot(t, u)
xlabel("time (s)")
ylabel("control u")
title("Feedback effort u = −Kx")
grid on
savefig("lqr_continuous.svg")
```

## Cross term $N$

A nonzero $N$ tilts the trade-off between state and input. The same plant
with $N = [0.1; 0.2]$:

```rustlab
N = [0.1; 0.2];
[K_n, S_n, P_n] = lqr(A, B, Q, R, N);
fprintf("K_N = [%.4f, %.4f]\n", K_n(1), K_n(2));
```

## Discrete LQR

Exact zero-order-hold sample of the integrator at $T_s = 0.1\,\mathrm{s}$:

```rustlab
Ts = 0.1;
Ad = [1, Ts; 0, 1];
Bd = [0.5 * Ts^2; Ts];
[Kd, Sd, Pd] = dlqr(Ad, Bd, eye(2), 1);
fprintf("Kd = [%.4f, %.4f]\n", Kd(1), Kd(2));
fprintf("max |pole| = %.4f\n", max(abs(Pd)));

# Simulate 60 steps from the same initial condition
x = [1; 0];
n_steps = 60;
xd = zeros(2, n_steps + 1);
ud = zeros(1, n_steps);
xd(:, 1) = x;
for k = 1:n_steps
    ud(k) = -(Kd(1) * x(1) + Kd(2) * x(2));
    x = Ad * x + Bd * ud(k);
    xd(:, k + 1) = x;
end
td = (0:n_steps) * Ts;

figure()
subplot(2, 1, 1)
plot(td, xd(1, :), td, xd(2, :))
xlabel("time (s)")
ylabel("state")
title("Discrete LQR (Ts = 0.1 s)")
legend("position", "velocity")
grid on

subplot(2, 1, 2)
stem(td(1:n_steps), ud)
xlabel("time (s)")
ylabel("control u")
title("Sampled feedback")
grid on
savefig("lqr_discrete.svg")
```

## Identity checks

Riccati residual, symmetry, and closed-loop stability:

```rustlab
resid = A' * S + S * A - S * B * (R \ (B' * S)) + Q;
fprintf("CARE residual Frobenius norm = %.2e\n", norm(resid, "fro"));
fprintf("S symmetry residual = %.2e\n", norm(S - S', "fro"));
if !all(real(P) < 0)
    error("continuous closed-loop poles not stable")
end
if !all(abs(Pd) < 1)
    error("discrete closed-loop poles not stable")
end
```
