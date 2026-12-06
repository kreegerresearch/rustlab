---
title: Optimization and ODE Solvers
---

# Optimization and ODE integration

rustlab ships MATLAB-compatible **optimization** (`optimset`, `fminsearch`,
`lsqcurvefit`) and **adaptive ODE** solvers (`odeset`, `ode45`, `ode23`).
This notebook is a short tour with plots kept to one panel each for legibility
in light and dark notebook themes.

> **Least-squares algorithms:** `lsqnonlin` and `lsqcurvefit` use
> Levenberg–Marquardt with bound projection. MATLAB's
> `Algorithm` `"trust-region-reflective"` is not implemented; that setting
> prints a warning and falls back to LM.

## Rosenbrock with `fminsearch`

Derivative-free Nelder–Mead on the classic banana function:

```rustlab
rosen = @(x) (1 - x(1))^2 + 100 * (x(2) - x(1)^2)^2;
opts = optimset('Display', 'off');
[x, fval] = fminsearch(rosen, [-1.2; 1], opts);
fprintf("x = [%.4f, %.4f],  fval = %.3e\n", x(1), x(2), fval);
```

## Servo step fit with `lsqcurvefit`

First-order step $K(1 - e^{-t/\tau})$ fit to synthetic calibration data:

```rustlab
K_true = 1.2;
tau_true = 0.35;
t = linspace(0, 2.5, 40);
y = K_true * (1 - exp(-t / tau_true));
servo = @(p, tau) p(1) * (1 - exp(-tau / p(2)));
opts = optimset('Display', 'off');
p = lsqcurvefit(servo, [0.8; 0.15], t, y, opts);
y_fit = servo(p, t);

clf
plot(t, y, 'o', t, y_fit, '-')
xlabel("time (s)")
ylabel("position (units)")
title("Servo step calibration")
legend("data", "lsqcurvefit model")
grid on
fprintf("K = %.3f (true %.3f),  tau = %.3f (true %.3f)\n", ...
    p(1), K_true, p(2), tau_true);
```

## Exponential decay with `ode45`

Scalar decay $\dot y = -y$, $y(0)=1$:

```rustlab
[t, y] = ode45(@(t, y) -y, [0, 3], 1);
y_end = y(length(t), 1);
exact = exp(-3);
fprintf("y(3) = %.5f,  exp(-3) = %.5f\n", y_end, exact);

clf
plot(t, y(:, 1), t, exp(-t), '--')
xlabel("time")
ylabel("y")
title("ode45 on dy/dt = -y")
legend("ode45", "exp(-t)")
grid on
```

## Ground impact event

Stop integration when height crosses zero (decreasing), as for foot contact:

```rustlab
g = 9.8;

function [value, isterminal, direction] = ground_hit(t, y)
  value = y(1);
  isterminal = 1;
  direction = -1;
end

ballode = @(t, y) [y(2); -g];
opts = odeset('Events', @ground_hit, 'RelTol', 1e-6);
[t, y, te] = ode45(ballode, [0, 15], [10; 0], opts);

clf
plot(t, y(:, 1))
xlabel("time (s)")
ylabel("height (m)")
title(sprintf("Ball drop — impact at t = %.4f s", te(1)))
grid on
```