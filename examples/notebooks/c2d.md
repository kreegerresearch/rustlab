---
title: Continuous–discrete conversion with c2d
---

# Continuous–discrete conversion (`c2d`)

Convert a continuous plant $G(s)$ to discrete time with `c2d`, then compare
the continuous unit-step response to the discrete hold response for each
method. Sample time $T_s = 0.1\,\mathrm{s}$.

Plant: lightly damped second-order
$G(s) = 1 / (s^2 + 0.4\,s + 1)$ ($\zeta = 0.2$, $\omega_n = 1$).

```rustlab
Ts = 0.1;
N = 120;
td = (0:N-1) * Ts;
G = tf([1], [1, 0.4, 1]);
sys = ss(G);
[yc, tc] = step(G, 12);

# Discrete unit-step from an ss value (causal update).
function y = dstep_ss(sysd, N)
  Ad = sysd.A; Bd = sysd.B; Cd = sysd.C; Dd = sysd.D;
  n = size(Ad, 1);
  x = zeros(n, 1);
  y = zeros(1, N);
  for k = 1:N
    yk = Cd * x + Dd;
    y(k) = yk(1);
    x = Ad * x + Bd;
  end
end
```

## Zero-order hold (default)

```rustlab
sys_zoh = c2d(sys, Ts);
yz = dstep_ss(sys_zoh, N);

clf
plot(tc, yc, "b", td, yz, "r")
title("Step: continuous vs ZOH")
xlabel("Time (s)")
ylabel("y")
grid on
savefig("c2d_zoh.svg")
```

The ZOH samples track the continuous curve closely at this $T_s$.

## First-order hold and Tustin

```rustlab
sys_foh = c2d(sys, Ts, "foh");
sys_tus = c2d(sys, Ts, "tustin");
yf = dstep_ss(sys_foh, N);
yt = dstep_ss(sys_tus, N);

clf
subplot(2, 1, 1)
plot(tc, yc, "b", td, yf, "m")
title("Step: continuous vs FOH")
xlabel("Time (s)")
ylabel("y")
grid on

subplot(2, 1, 2)
plot(tc, yc, "b", td, yt, "k")
title("Step: continuous vs Tustin")
xlabel("Time (s)")
ylabel("y")
grid on
savefig("c2d_foh_tustin.svg")
```

FOH (triangle hold) and Tustin (bilinear) both stay close to the continuous
step; Tustin warps the frequency axis, so the overshoot and period differ
slightly from ZOH at this coarse $T_s$.

## Round trip

```rustlab
[Ad, Bd, Cd, Dd] = c2d(sys.A, sys.B, sys.C, sys.D, Ts);
[Ar, Br, Cr, Dr] = d2c(Ad, Bd, Cd, Dd, Ts);
eA = max(max(abs(Ar - sys.A)));
eB = max(max(abs(Br - sys.B)));
fprintf("ZOH round-trip max |ΔA|=%.2e  |ΔB|=%.2e\n", eA, eB);
if eA > 1e-8 || eB > 1e-8
  error("c2d to d2c ZOH round trip drifted");
end
```
