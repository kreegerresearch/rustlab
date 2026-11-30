---
title: Single-Stub Tuning
order: 41
---

# Single-Stub Tuning

A **single-stub tuner** matches a complex load with one length of
transmission line plus one open- or short-circuited stub in parallel
(shunt). Unlike the lumped L-network, every element is distributed: the
line rotates the load along a constant-$|\Gamma|$ circle on the Smith
chart until it meets the $g=1$ circle, and the stub cancels the leftover
susceptance.

This notebook follows Pozar, *Microwave Engineering*, §5.2. We match

$$Z_L = 100 + j\,80\,\Omega \quad\text{to}\quad Z_0 = 50\,\Omega$$

with a shunt stub on a $Z_0$ line. The design is frequency-free in
electrical length ($d/\lambda$, $\ell/\lambda$); a physical realisation
picks $\lambda(f_0)$ at the design frequency. We solve both
intersections with $g=1$, both open and short stubs, draw the Smith
paths, and sweep $|S_{11}|$ to compare bandwidth.

The open- and short-stub layouts below mark the line length $d$ from the
load to the stub junction and the stub length $\ell$. Both $g=1$
solutions are listed on each figure (light card so strokes stay readable
on mocha and latte).

![Open-stub single-stub tuner with d and ell for both solutions](stub_open.svg)

![Shorted-stub single-stub tuner with d and ell for both solutions](stub_short.svg)

## Load reflection coefficient

```rustlab
clf
Z0 = 50;
ZL = 100 + j*80;
f0 = 1e9;
zL = ZL / Z0;
GammaL = (zL - 1) / (zL + 1);
mag = abs(GammaL);

fprintf("zL = %.4f + j%.4f\n", real(zL), imag(zL));
fprintf("|ΓL| = %.4f   ∠ΓL = %.2f°\n", mag, angle(GammaL)*180/pi);

if mag >= 1
  error("passive match needs |ΓL| < 1");
end
```

## Geometry on the Smith chart

Moving a distance $d$ toward the generator multiplies $\Gamma$ by a
pure phase:

$$\Gamma(d) = \Gamma_L\, e^{-j 2\beta d},
\qquad \beta = 2\pi/\lambda.$$

That is a clockwise rotation on the constant-$|\Gamma|$ circle. The
shunt stub can cancel any susceptance, so the line must only reach a
point where the **conductance** is already unity:

$$g\big(\Gamma(d)\big) = 1.$$

On the $\Gamma$-plane that condition is the vertical chord

$$\mathrm{Re}(\Gamma) = -|\Gamma_L|^2,
\qquad
\mathrm{Im}(\Gamma) = \pm\, |\Gamma_L|\sqrt{1 - |\Gamma_L|^2}.$$

(The unit-conductance circle maps to that chord under
$\Gamma = (z-1)/(z+1)$.) Two intersections → two distances $d$.

```rustlab
re_g = -mag^2;
im_g = mag * sqrt(1 - mag^2);
G_pts = [re_g + j*im_g, re_g - j*im_g];

fprintf("g=1 intersections:\n");
fprintf("  Γ = %.4f + j%.4f\n", real(G_pts(1)), imag(G_pts(1)));
fprintf("  Γ = %.4f + j%.4f\n", real(G_pts(2)), imag(G_pts(2)));
```

## Analytic $d/\lambda$

$$\frac{d}{\lambda} = \frac{1}{4\pi}\,\mathrm{wrap}\!\left(
-\angle(\Gamma_{\mathrm{target}} / \Gamma_L)\right),$$

with the wrap taken into $[0, 1/2)$ because a half-wave rotation
repeats $\Gamma$.

```rustlab
function t = wrap_half(theta)
  % Map an angle (rad) into [0, pi).
  t = mod(theta, pi);
end

d_over_lam = zeros(1, 2);
b_rem = zeros(1, 2);
for k = 1:2
  ratio = G_pts(k) / GammaL;
  theta = wrap_half(-angle(ratio) / 2);   % beta*d
  d_over_lam(k) = theta / (2*pi);
  y = (1 - G_pts(k)) / (1 + G_pts(k));
  if abs(real(y) - 1) > 1e-12
    error(sprintf("intersection %d is not on g=1", k));
  end
  b_rem(k) = imag(y);
  fprintf("sol %d: d/λ = %.4f    y = 1 + j%.4f\n", ...
          k, d_over_lam(k), b_rem(k));
end
```

## Stub length — open and short

A shunt stub of characteristic admittance $Y_0 = 1/Z_0$ presents

$$
\begin{aligned}
y_{\mathrm{open}}  &= j\tan(\beta\ell), \\
y_{\mathrm{short}} &= -j\cot(\beta\ell).
\end{aligned}
$$

To cancel the residual $j b$ at the junction we need
$y_{\mathrm{stub}} = -j b$, so

$$
\begin{aligned}
\tan(\beta\ell_{\mathrm{open}})  &= -b, \\
\cot(\beta\ell_{\mathrm{short}}) &= b.
\end{aligned}
$$

Lengths are reduced to $(0, \lambda/2)$.

```rustlab
function ell = open_stub_length(b)
  % tan(beta*l) = -b, length in wavelengths ∈ (0, 0.5].
  t = -b;
  beta_l = atan(t);
  if beta_l <= 0
    beta_l = beta_l + pi;
  end
  ell = beta_l / (2*pi);
end

function ell = short_stub_length(b)
  % -cot(beta*l) = -b  ⇒  cot(beta*l) = b  ⇒  tan(beta*l) = 1/b.
  t = 1 / b;
  beta_l = atan(t);
  if beta_l <= 0
    beta_l = beta_l + pi;
  end
  ell = beta_l / (2*pi);
end

ell_open = zeros(1, 2);
ell_short = zeros(1, 2);
for k = 1:2
  ell_open(k) = open_stub_length(b_rem(k));
  ell_short(k) = short_stub_length(b_rem(k));
  fprintf("sol %d: open ℓ/λ = %.4f    short ℓ/λ = %.4f\n", ...
          k, ell_open(k), ell_short(k));
end

% Pozar Ex 5.2 anchors (ZL = 100+j80, Z0 = 50): d/λ ≈ 0.213 and 0.370.
if abs(d_over_lam(2) - 0.2134) > 5e-3 && abs(d_over_lam(1) - 0.2134) > 5e-3
  error("d/λ solutions drifted from the Pozar Ex 5.2 anchors");
end
if abs(d_over_lam(2) - 0.3697) > 5e-3 && abs(d_over_lam(1) - 0.3697) > 5e-3
  error("d/λ solutions drifted from the Pozar Ex 5.2 anchors");
end
```

## Verify the match at $f_0$

With a TEM line of phase $\theta = 2\pi d/\lambda$ the input impedance
of the loaded section is the bilinear transform

$$z_{\mathrm{in}}^{\mathrm{line}}
  = \frac{z_L + j\tan\theta}{1 + j z_L\tan\theta}.$$

Adding the stub susceptance in parallel and demanding
$z_{\mathrm{in}} = 1$ is the check.

```rustlab
function zin = line_zin(zL, d_lam)
  theta = 2*pi*d_lam;
  t = tan(theta);
  zin = (zL + j*t) / (1 + j*zL*t);
end

function ys = stub_y(ell_lam, kind)
  beta_l = 2*pi*ell_lam;
  if kind == 1          % open
    ys = j * tan(beta_l);
  else                  % short
    ys = -j / tan(beta_l);   % -j cot = -j / tan
  end
end

for k = 1:2
  z_line = line_zin(zL, d_over_lam(k));
  y_line = 1 / z_line;
  for kind = 1:2
    if kind == 1
      ell = ell_open(k);
      name = "open";
    else
      ell = ell_short(k);
      name = "short";
    end
    yin = y_line + stub_y(ell, kind);
    zin = 1 / yin;
    fprintf("sol %d %s: zin = %.6f + j%.2e\n", k, name, real(zin), imag(zin));
    if abs(zin - 1) > 1e-10
      error(sprintf("sol %d %s stub does not match", k, name));
    end
  end
end
```

## Smith-chart path

For solution 2 (the shorter $d$, residual $b > 0$):

1. Plot $\Gamma_L$.
2. Rotate clockwise along $|\Gamma|=|\Gamma_L|$ to the $g=1$ point.
3. Move along $g=1$ (constant-conductance arc) as the stub cancels $b$,
   ending at the centre.

```rustlab
function g = z2g(z)
  g = (z - 1) ./ (z + 1);
end

function path = const_mag_path(G0, G1, n)
  % Clockwise (toward generator) arc of constant |Γ| from G0 to G1.
  a0 = angle(G0);
  a1 = angle(G1);
  % Clockwise means decreasing angle.
  if a1 > a0
    a1 = a1 - 2*pi;
  end
  ang = linspace(a0, a1, n);
  path = abs(G0) * exp(j * ang);
end

function path = const_g_path(g, b0, b1, n)
  b = linspace(b0, b1, n);
  path = z2g(1 ./ (g + j*b));
end

% Use the solution with positive residual b (short stub is inductive).
k_plot = 1;
if b_rem(1) < 0
  k_plot = 2;
end
G_junc = G_pts(k_plot);

% ZY grid: line rotation is constant-|Γ|; stub cancel rides constant g=1.
% Gold load marker stays readable on mocha/macchiato/frappe and Latte/PDF.
clf
smith(GammaL, "DisplayName", "load Z_L", "Color", "gold", "grid", "ZY")
hold on

rot = const_mag_path(GammaL, G_junc, 80);
smith(rot, "DisplayName", "line rotation (constant |Γ|)", "Color", "c")
marker(G_junc, "g=1 junction", "Color", "c")

y_j = (1 - G_junc) / (1 + G_junc);
cancel = const_g_path(1, imag(y_j), 0, 64);
smith(cancel, "DisplayName", "stub (constant g=1)", "Color", "m")
marker(0, "matched", "Color", "m")
title(sprintf("Single-stub path — d/λ = %.4f, stub cancels b = %+.3f", ...
              d_over_lam(k_plot), b_rem(k_plot)))
```

```rustlab
% Second solution on its own chart
k_plot = 3 - k_plot;
G_junc = G_pts(k_plot);

clf
smith(GammaL, "DisplayName", "load Z_L", "Color", "gold", "grid", "ZY")
hold on
rot = const_mag_path(GammaL, G_junc, 80);
smith(rot, "DisplayName", "line rotation (constant |Γ|)", "Color", "c")
marker(G_junc, "g=1 junction", "Color", "c")
y_j = (1 - G_junc) / (1 + G_junc);
cancel = const_g_path(1, imag(y_j), 0, 64);
smith(cancel, "DisplayName", "stub (constant g=1)", "Color", "m")
marker(0, "matched", "Color", "m")
title(sprintf("Single-stub path — d/λ = %.4f, stub cancels b = %+.3f", ...
              d_over_lam(k_plot), b_rem(k_plot)))
```

## Frequency sweep — open vs short, both $d$

Fix the electrical design lengths as **physical** lengths referred to
$\lambda_0 = c/f_0$ (TEM, $v_p = c$). At frequency $f$,

$$\frac{d}{\lambda(f)} = \frac{d}{\lambda_0}\cdot\frac{f}{f_0},
\qquad
\frac{\ell}{\lambda(f)} = \frac{\ell}{\lambda_0}\cdot\frac{f}{f_0}.$$

That is the usual narrowband assumption: the geometry does not change,
only the electrical length.

```rustlab
c0 = 3e8;
lam0 = c0 / f0;
d_m = d_over_lam * lam0;
ell_open_m = ell_open * lam0;
ell_short_m = ell_short * lam0;

function [S11, RL] = sweep_stub(f, ZL, Z0, d_m, ell_m, kind, c0)
  lam = c0 ./ f;
  d_lam = d_m ./ lam;
  ell_lam = ell_m ./ lam;
  theta = 2*pi*d_lam;
  t = tan(theta);
  zL = ZL / Z0;
  z_line = (zL + j*t) ./ (1 + j*zL.*t);
  y_line = 1 ./ z_line;
  beta_l = 2*pi*ell_lam;
  if kind == 1
    y_stub = j * tan(beta_l);
  else
    y_stub = -j ./ tan(beta_l);
  end
  yin = y_line + y_stub;
  zin = 1 ./ yin;
  Zin = zin * Z0;
  S11 = (Zin - Z0) ./ (Zin + Z0);
  RL = -mag2db(abs(S11));
end

f = linspace(0.5e9, 1.5e9, 301);
k0 = argmin(abs(f - f0));

S = zeros(4, len(f));
RL = zeros(4, len(f));
labels = {"d1 open", "d1 short", "d2 open", "d2 short"};
kinds = [1, 2, 1, 2];
ds = [d_m(1), d_m(1), d_m(2), d_m(2)];
ells = [ell_open_m(1), ell_short_m(1), ell_open_m(2), ell_short_m(2)];

for q = 1:4
  [Sq, RLq] = sweep_stub(f, ZL, Z0, ds(q), ells(q), kinds(q), c0);
  S(q, :) = Sq;
  RL(q, :) = RLq;
  if abs(S(q, k0)) > 1e-8
    error(sprintf("%s: |S11|(f0) = %.2e, expected a null", labels(q), abs(S(q, k0))));
  end
end

fprintf("|S11|(f0):  %s=%.2e  %s=%.2e  %s=%.2e  %s=%.2e\n", ...
        labels(1), abs(S(1, k0)), labels(2), abs(S(2, k0)), ...
        labels(3), abs(S(3, k0)), labels(4), abs(S(4, k0)));
```

```rustlab
clf
plot(f/1e9, abs(S(1,:)), f/1e9, abs(S(2,:)), ...
     f/1e9, abs(S(3,:)), f/1e9, abs(S(4,:)))
xlabel("Frequency (GHz)")
ylabel("|S11|")
title("Single-stub |S11| — two d, open and short")
legend("d1 open", "d1 short", "d2 open", "d2 short")
grid on
```

```rustlab
clf
plot(f/1e9, RL(1,:), f/1e9, RL(2,:), ...
     f/1e9, RL(3,:), f/1e9, RL(4,:))
xlabel("Frequency (GHz)")
ylabel("Return loss (dB)")
title("Single-stub return loss — two d, open and short")
legend("d1 open", "d1 short", "d2 open", "d2 short")
grid on
```

The shorter stub usually wins on bandwidth: a short length tracks
frequency more slowly, so $y_{\mathrm{stub}}(f)$ stays closer to the
cancelling value. Between the two $d$ solutions, the one whose junction
susceptance is smaller also tends to be broader — less cancellation to
do. Open stubs avoid a via at microwave frequencies; short stubs are
easier to realise in microstrip (a grounded via) and never pass through
a transmission zero of $\tan(\beta\ell)$ inside $(0,\lambda/4)$.

## Cheat sheet

| Step | Formula |
|---|---|
| Load Γ | $\Gamma_L = (z_L-1)/(z_L+1)$ |
| $g=1$ targets | $\mathrm{Re}\,\Gamma = -|\Gamma_L|^2$, $\mathrm{Im}\,\Gamma = \pm|\Gamma_L|\sqrt{1-|\Gamma_L|^2}$ |
| Distance | $d/\lambda = (-\angle(\Gamma/\Gamma_L))/(4\pi)$ reduced to $[0,1/2)$ |
| Open stub | $\tan(\beta\ell) = -b$ |
| Short stub | $\cot(\beta\ell) = b$ |
| Smith path | constant-$\lvert\Gamma\rvert$ rotation, then constant-$g$ to centre |
| Sweep | freeze $d$ and $\ell$ in metres; electrical length $\propto f$ |

Double-stub and triple-stub tuners remove the unreachable region of a
single stub (loads that would put the stub off the chart for a fixed
stub location). The lumped counterpart of this construction is the
L-network in [`l_network_matching.md`](l_network_matching.md).
