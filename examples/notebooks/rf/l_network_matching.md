---
title: L-Network Impedance Matching
order: 40
---

# L-Network Impedance Matching

An **L-network** is the simplest lossless matching circuit: two reactive
elements arranged as an L. At one design frequency it transforms a complex
load $Z_L$ into $Z_0$ exactly. Away from that frequency the match
degrades — the same two-element topology that makes the design analytic
also sets the bandwidth.

This notebook follows Pozar, *Microwave Engineering*, §5.1. We match

$$Z_L = 25 - j\,30\,\Omega \quad\text{to}\quad Z_0 = 50\,\Omega
\quad\text{at}\quad f_0 = 1\,\text{GHz},$$

a load with $r_L = R_L/Z_0 < 1$ **and** $g_L = \mathrm{Re}(Y_L Z_0) < 1$,
so **both** L topologies have real solutions. Each topology has two
sign choices (the two intersections with the $r=1$ or $g=1$ circle).
We design all four solutions, draw their Smith-chart paths, convert
reactances to $L$/$C$, and sweep $|S_{11}|$ to compare bandwidth.

## Normalised impedance and the match condition

Working in normalised units $z = Z/Z_0$, $y = Y Z_0 = 1/z$ keeps the
Smith chart at unit radius. A perfect match is $z_{\mathrm{in}} = 1$,
or equivalently $\Gamma_{\mathrm{in}} = 0$ at the chart centre:

$$\Gamma = \frac{z - 1}{z + 1}.$$

```rustlab
clf
Z0 = 50;
ZL = 25 - j*30;
f0 = 1e9;
w0 = 2*pi*f0;

zL = ZL / Z0;
rL = real(zL);
xL = imag(zL);
yL = 1 / zL;
gL = real(yL);
bL = imag(yL);
gL_load = (zL - 1) / (zL + 1);

fprintf("zL = %.4f + j%.4f    |ΓL| = %.4f  ∠%.1f°\n", ...
        rL, xL, abs(gL_load), angle(gL_load)*180/pi);
fprintf("yL = %.4f + j%.4f    (gL = %.4f < 1 and rL = %.4f < 1)\n", ...
        gL, bL, gL, rL);

if rL >= 1 || rL <= 0
  error("series-first topology needs 0 < rL < 1");
end
if gL >= 1 || gL <= 0
  error("shunt-first topology needs 0 < gL < 1");
end
```

## Two topologies

Looking from the generator toward the load:

| Topology | Order | Circle geometry | Feasible when |
|---|---|---|---|
| **Series-first** | series $x$ next to the load, then shunt $b$ at the input | series arm rides a **constant-$r$** circle to the $g=1$ circle; shunt arm rides **constant-$g$** to the centre | $0 < r_L < 1$ |
| **Shunt-first** | shunt $b$ next to the load, then series $x$ at the input | shunt arm rides a **constant-$g$** circle to the $r=1$ circle; series arm rides **constant-$r$** to the centre | $0 < g_L < 1$ |

Physically: a series reactance cannot change the real part of $z$, and a
shunt susceptance cannot change the real part of $y$. Matching therefore
requires reaching the unit-resistance or unit-conductance circle with one
element, then cancelling the leftover imaginary part with the other.

The schematics below show one L–C solution of each topology at $f_0$
(values computed later in the notebook). Source on the left, load on the
right; the light card keeps strokes readable on both mocha and latte.

![Series-first L-network: Z0, series 8.754 nH, shunt 3.183 pF, ZL](l_network_series_first.svg)

![Shunt-first L-network: Z0, series 6.786 pF, shunt 5.817 nH, ZL](l_network_shunt_first.svg)

### Analytic design — series-first

With the series arm next to the load, $z_d = r_L + j(x_L + x)$ and the
input is the parallel combination with $j b$:

$$z_{\mathrm{in}} = \frac{1}{j b + 1/z_d} = 1.$$

Equating real and imaginary parts yields the two solutions

$$
b = \pm\sqrt{\frac{1 - r_L}{r_L}},
\qquad
x = b\, r_L - x_L.
$$

The circuit $Q$ of this topology is $Q = |b| = \sqrt{(1-r_L)/r_L}$.

### Analytic design — shunt-first

With the shunt arm next to the load, $y_p = g_L + j(b_L + b)$ and

$$z_{\mathrm{in}} = j x + 1/y_p = 1.$$

The two solutions are

$$
x = \pm\sqrt{\frac{1 - g_L}{g_L}},
\qquad
b = x\, g_L - b_L,
$$

with $Q = |x| = \sqrt{(1-g_L)/g_L}$.

```rustlab
function [x, b, Q] = series_first(rL, xL)
  Q = sqrt((1 - rL) / rL);
  b = [Q, -Q];
  x = b * rL - xL;
end

function [b, x, Q] = shunt_first(gL, bL)
  Q = sqrt((1 - gL) / gL);
  x = [Q, -Q];
  b = x * gL - bL;
end

[x_sf, b_sf, Q_sf] = series_first(rL, xL);
[b_sh, x_sh, Q_sh] = shunt_first(gL, bL);

fprintf("Series-first  Q = %.4f\n", Q_sf);
fprintf("  sol 1: x = %+.4f   b = %+.4f\n", x_sf(1), b_sf(1));
fprintf("  sol 2: x = %+.4f   b = %+.4f\n", x_sf(2), b_sf(2));
fprintf("Shunt-first   Q = %.4f\n", Q_sh);
fprintf("  sol 1: b = %+.4f   x = %+.4f\n", b_sh(1), x_sh(1));
fprintf("  sol 2: b = %+.4f   x = %+.4f\n", b_sh(2), x_sh(2));
```

## Verify $z_{\mathrm{in}} = 1$ at $f_0$

```rustlab
function zin = zin_series_first(zL, x, b)
  zin = 1 / (j*b + 1/(zL + j*x));
end

function zin = zin_shunt_first(zL, b, x)
  zin = j*x + 1 / (1/zL + j*b);
end

for k = 1:2
  z1 = zin_series_first(zL, x_sf(k), b_sf(k));
  z2 = zin_shunt_first(zL, b_sh(k), x_sh(k));
  fprintf("series-first sol %d: zin = %.6f + j%.2e\n", k, real(z1), imag(z1));
  fprintf("shunt-first  sol %d: zin = %.6f + j%.2e\n", k, real(z2), imag(z2));
  if abs(z1 - 1) > 1e-12
    error(sprintf("series-first sol %d does not match", k));
  end
  if abs(z2 - 1) > 1e-12
    error(sprintf("shunt-first sol %d does not match", k));
  end
end
```

## Reactance → $L$ and $C$ at $f_0$

Normalised $x = X/Z_0$ and $b = B Z_0$ convert to ohms and siemens as
$X = x Z_0$, $B = b/Z_0$. Sign picks the element:

| Quantity | $> 0$ | $< 0$ |
|---|---|---|
| series $X$ | $L = X/\omega$ | $C = -1/(\omega X)$ |
| shunt $B$ | $C = B/\omega$ | $L = -1/(\omega B)$ |

```rustlab
function [kind, val] = series_element(X, w)
  if X > 0
    kind = "L";
    val = X / w;
  else
    kind = "C";
    val = -1 / (w * X);
  end
end

function [kind, val] = shunt_element(B, w)
  if B > 0
    kind = "C";
    val = B / w;
  else
    kind = "L";
    val = -1 / (w * B);
  end
end

fprintf("\nComponent values at %.0f GHz (series-first):\n", f0/1e9);
for k = 1:2
  X = x_sf(k) * Z0;
  B = b_sf(k) / Z0;
  [ks, vs] = series_element(X, w0);
  [kp, vp] = shunt_element(B, w0);
  if ks == "L"
    fprintf("  sol %d: series L = %.3f nH, ", k, vs*1e9);
  else
    fprintf("  sol %d: series C = %.3f pF, ", k, vs*1e12);
  end
  if kp == "L"
    fprintf("shunt L = %.3f nH\n", vp*1e9);
  else
    fprintf("shunt C = %.3f pF\n", vp*1e12);
  end
end

fprintf("Component values at %.0f GHz (shunt-first):\n", f0/1e9);
for k = 1:2
  B = b_sh(k) / Z0;
  X = x_sh(k) * Z0;
  [kp, vp] = shunt_element(B, w0);
  [ks, vs] = series_element(X, w0);
  if kp == "L"
    fprintf("  sol %d: shunt L = %.3f nH, ", k, vp*1e9);
  else
    fprintf("  sol %d: shunt C = %.3f pF, ", k, vp*1e12);
  end
  if ks == "L"
    fprintf("series L = %.3f nH\n", vs*1e9);
  else
    fprintf("series C = %.3f pF\n", vs*1e12);
  end
end
```

## Smith-chart paths

Each solution is two arcs on the chart:

1. **Series-first.** Start at $\Gamma_L$. The series $x$ moves along the
   constant-$r_L$ circle to the intermediate point $z_d = r_L + j(x_L+x)$
   (which lies on $g=1$). The shunt $b$ then follows the $g=1$ circle
   into the centre.
2. **Shunt-first.** Start at $\Gamma_L$. The shunt $b$ moves along the
   constant-$g_L$ circle to $y_p = g_L + j(b_L+b)$ (on $r=1$). The
   series $x$ then follows $r=1$ into the centre.

```rustlab
function g = z2g(z)
  g = (z - 1) ./ (z + 1);
end

function path = const_r_path(r, x0, x1, n)
  x = linspace(x0, x1, n);
  path = z2g(r + j*x);
end

function path = const_g_path(g, b0, b1, n)
  b = linspace(b0, b1, n);
  path = z2g(1 ./ (g + j*b));
end

n_arc = 64;

% --- Series-first, solution 1 (inductive series, capacitive shunt) ---
% ZY grid: series arm is constant-r; shunt arm is constant-g (admittance).
% Gold load marker stays readable on mocha/macchiato/frappe and Latte/PDF.
clf
smith(gL_load, "DisplayName", "load Z_L", "Color", "gold", "grid", "ZY")
hold on

p1 = const_r_path(rL, xL, xL + x_sf(1), n_arc);
smith(p1, "DisplayName", "series L (constant r)", "Color", "c")
z_mid = rL + j*(xL + x_sf(1));
g_mid = 1 / z_mid;
marker(z2g(z_mid), "after series", "Color", "c")

p2 = const_g_path(real(g_mid), imag(g_mid), imag(g_mid) + b_sf(1), n_arc);
smith(p2, "DisplayName", "shunt C (constant g=1)", "Color", "m")
marker(0, "matched", "Color", "m")
title("Series-first sol 1 — constant-r then constant-g to centre")
```

```rustlab
% --- Shunt-first, solution 1 ---
% ZY grid highlights the constant-g shunt step on the admittance circles.
clf
smith(gL_load, "DisplayName", "load Z_L", "Color", "gold", "grid", "ZY")
hold on

% Sol 2: shunt L + series C (mixed L–C pair; sol 1 is two inductors).
p1 = const_g_path(gL, bL, bL + b_sh(2), n_arc);
smith(p1, "DisplayName", "shunt L (constant g)", "Color", "c")
y_mid = gL + j*(bL + b_sh(2));
marker(z2g(1/y_mid), "after shunt", "Color", "c")

p2 = const_r_path(1, imag(1/y_mid), imag(1/y_mid) + x_sh(2), n_arc);
smith(p2, "DisplayName", "series C (constant r=1)", "Color", "m")
marker(0, "matched", "Color", "m")
title("Shunt-first sol 2 — constant-g then constant-r to centre")
```

## Frequency sweep — match bandwidth

Fix the $L$/$C$ values designed at $f_0$ and recompute $z_{\mathrm{in}}(f)$
across 0.5–2 GHz. Return loss $\mathrm{RL} = -20\log_{10}|S_{11}|$ and
$|S_{11}|$ both show how narrow the two-element match is. Higher $Q$
means a sharper notch.

```rustlab
function [S11, RL] = sweep_series_first(f, ZL, Z0, x, b, w0)
  X0 = x * Z0;
  B0 = b / Z0;
  w = 2*pi*f;
  % Element laws: XL ∝ w for L, ∝ 1/w for C.
  if X0 > 0
    X = X0 * (w / w0);           % inductor
  else
    X = X0 * (w0 ./ w);          % capacitor
  end
  if B0 > 0
    B = B0 * (w / w0);           % capacitor
  else
    B = B0 * (w0 ./ w);          % inductor
  end
  Zin = 1 ./ (j*B + 1 ./ (ZL + j*X));
  S11 = (Zin - Z0) ./ (Zin + Z0);
  RL = -mag2db(abs(S11));
end

function [S11, RL] = sweep_shunt_first(f, ZL, Z0, b, x, w0)
  B0 = b / Z0;
  X0 = x * Z0;
  w = 2*pi*f;
  if B0 > 0
    B = B0 * (w / w0);
  else
    B = B0 * (w0 ./ w);
  end
  if X0 > 0
    X = X0 * (w / w0);
  else
    X = X0 * (w0 ./ w);
  end
  Zin = j*X + 1 ./ (1/ZL + j*B);
  S11 = (Zin - Z0) ./ (Zin + Z0);
  RL = -mag2db(abs(S11));
end

f = linspace(0.5e9, 2e9, 301);

[S_sf1, RL_sf1] = sweep_series_first(f, ZL, Z0, x_sf(1), b_sf(1), w0);
[S_sf2, RL_sf2] = sweep_series_first(f, ZL, Z0, x_sf(2), b_sf(2), w0);
[S_sh1, RL_sh1] = sweep_shunt_first(f, ZL, Z0, b_sh(1), x_sh(1), w0);
[S_sh2, RL_sh2] = sweep_shunt_first(f, ZL, Z0, b_sh(2), x_sh(2), w0);

% Exact null at f0
k0 = argmin(abs(f - f0));
checks = [abs(S_sf1(k0)), abs(S_sf2(k0)), abs(S_sh1(k0)), abs(S_sh2(k0))];
fprintf("|S11|(f0): series %.2e / %.2e    shunt %.2e / %.2e\n", ...
        checks(1), checks(2), checks(3), checks(4));
if max(checks) > 1e-10
  error("|S11| at f0 is not a deep null");
end
```

```rustlab
clf
plot(f/1e9, abs(S_sf1), f/1e9, abs(S_sf2), ...
     f/1e9, abs(S_sh1), f/1e9, abs(S_sh2))
xlabel("Frequency (GHz)")
ylabel("|S11|")
title("L-network |S11| — four solutions")
legend("series-first +", "series-first −", "shunt-first +", "shunt-first −")
grid on
```

```rustlab
clf
plot(f/1e9, RL_sf1, f/1e9, RL_sf2, ...
     f/1e9, RL_sh1, f/1e9, RL_sh2)
xlabel("Frequency (GHz)")
ylabel("Return loss (dB)")
title("L-network return loss — four solutions")
legend("series-first +", "series-first −", "shunt-first +", "shunt-first −")
grid on
```

The two series-first solutions share $Q = \sqrt{(1-r_L)/r_L}$ and the
two shunt-first solutions share $Q = \sqrt{(1-g_L)/g_L}$. For this
load $r_L = 0.5$ so $Q_{\mathrm{series}} = 1$, while
$g_L \approx 0.820$ so $Q_{\mathrm{shunt}} \approx 0.47$. The
lower-$Q$ (shunt-first) pair is visibly broader in the sweep — the
usual L-network trade-off: the topology that needs less reactance
transformation keeps more bandwidth.

## Cheat sheet

| Step | Formula / builtin |
|---|---|
| Normalise | $z_L = Z_L/Z_0$, $y_L = 1/z_L$ |
| Pick topology | series-first if $r_L<1$; shunt-first if $g_L<1$ |
| Series-first | $b=\pm\sqrt{(1-r_L)/r_L}$, $x = b r_L - x_L$ |
| Shunt-first | $x=\pm\sqrt{(1-g_L)/g_L}$, $b = x g_L - b_L$ |
| $L$/$C$ | $L=X/\omega$ or $C=-1/(\omega X)$; shunt dual with $B$ |
| Smith path | `smith` + `hold on` along constant-$r$ / constant-$g$ arcs |
| Bandwidth | freeze $L$/$C$, sweep $S_{11}=(Z_{\mathrm{in}}-Z_0)/(Z_{\mathrm{in}}+Z_0)$ |

A three-element network (Π or T) can match any passive $Z_L$ with a
chosen $Q$, at the cost of one more degree of freedom. Single-stub
tuning — a distributed alternative that also lands on the $g=1$ circle —
is the companion notebook [`single_stub_tuning.md`](single_stub_tuning.md).
