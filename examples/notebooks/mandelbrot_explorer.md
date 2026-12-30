---
title: Mandelbrot explorer — zoom and structure ID
order: 42
---

# Mandelbrot explorer — zoom and identify structures

This notebook is a short tour of the helpers in
[`examples/math/mandelbrot_lib.rlab`](../math/mandelbrot_lib.rlab):
smooth escape-time colouring, catalog landmarks, and analytical membership
tests. Resolutions stay small so the default render stays well under the
notebook CI budget.

For the full interactive console (zoom / pan / goto / identify loop):

```bash
rustlab run examples/math/mandelbrot_explorer.rlab
# then type: interactive
```

The older arrayfun-vs-parmap benchmark is
[`mandelbrot.md`](mandelbrot.md) /
[`examples/math/mandelbrot.rlab`](../math/mandelbrot.rlab).

## Helpers (compact)

World-coordinate axes use the documented `imagesc` + `contour` overlay
pattern. Catalog markers are white scatter points under `hold on`.

```rustlab
function row = mb_row(k, re_lo, re_hi, im_lo, im_hi, max_iter, nx, ny)
  cr = linspace(re_lo, re_hi, nx);
  ci = linspace(im_lo, im_hi, ny)(k);
  zr = zeros(1, nx); zi = zeros(1, nx);
  nu = zeros(1, nx); done = zeros(1, nx);
  for iter = 1:max_iter
    zr2 = zr .* zr; zi2 = zi .* zi; mag2 = zr2 + zi2;
    newly = and(mag2 >= 4, done < 0.5);
    if any(newly)
      raw = iter + 1 - log(0.5 .* log(mag2(newly))) ./ log(2);
      nu(newly) = min(raw, max_iter - 1e-9);
      done(newly) = 1;
    end
    zi = 2 .* zr .* zi + ci;
    zr = zr2 - zi2 + cr;
  end
  nu(done < 0.5) = max_iter;
  row = nu(:);
end

function S = mb_render(b, nx, ny, max_iter)
  S = parmap(@(k) mb_row(k, b(1), b(2), b(3), b(4), max_iter, nx, ny), 1:ny);
end

function yes = in_cardioid(re, im)
  q = (re - 0.25).^2 + im.^2;
  yes = q .* (q + (re - 0.25)) < 0.25 .* im.^2;
end

function yes = in_period2(re, im)
  yes = (re + 1).^2 + im.^2 < 0.0625;
end
```

## Full set with landmark markers

```rustlab
nx = 96; ny = 72; max_iter = 60;
b = [-2.5, 1.0, -1.2, 1.2];
S = mb_render(b, nx, ny, max_iter);

xs = linspace(b(1), b(2), nx);
ys = linspace(b(3), b(4), ny);
[X, Y] = meshgrid(xs, ys);

% Landmark centres (subset of the explorer catalog)
re_m = [-0.25, -1.0, -0.75, 0.275, -1.7687789];
im_m = [0.0, 0.0, 0.1, 0.0, 0.0];

clf; hold on;
imagesc(S, "hot");
axis("xy");
contour(X, Y, S, [max_iter + 1], "k");
plot(re_m, im_m, "wo");
xlabel("Re(c)"); ylabel("Im(c)");
title("Mandelbrot — landmarks");
hold off;
```

## Zoom: Seahorse Valley + identify

```rustlab
b2 = [-0.9, -0.6, 0.0, 0.3];
S2 = mb_render(b2, nx, ny, 120);
xs2 = linspace(b2(1), b2(2), nx);
ys2 = linspace(b2(3), b2(4), ny);
[X2, Y2] = meshgrid(xs2, ys2);

clf; hold on;
imagesc(S2, "hot");
axis("xy");
contour(X2, Y2, S2, [121], "k");
plot(-0.75, 0.1, "wo");
xlabel("Re(c)"); ylabel("Im(c)");
title("Seahorse Valley");
hold off;

c_re = (b2(1) + b2(2)) / 2;
c_im = (b2(3) + b2(4)) / 2;
fprintf("center = %.4g%+.4gj\n", c_re, c_im);
fprintf("in main cardioid? %d\n", in_cardioid(c_re, c_im));
fprintf("in period-2 bulb? %d\n", in_period2(c_re, c_im));
fprintf("interior fraction ≈ %.3f\n", sum(sum(S2 >= 120)) / numel(S2));
```

## Analytical checks

```rustlab
assert_card = in_cardioid(-0.2, 0) && !in_cardioid(-1, 0);
assert_bulb = in_period2(-1, 0) && !in_period2(0, 0);
print("cardioid/bulb checks:", assert_card && assert_bulb)
```

## See also

- [`examples/math/mandelbrot_explorer.rlab`](../math/mandelbrot_explorer.rlab) —
  demo + interactive `mandelbrot_explore()` loop (zoom, pan, goto, identify).
- [`examples/math/mandelbrot_lib.rlab`](../math/mandelbrot_lib.rlab) —
  all reusable helpers for the REPL.
- [`mandelbrot.md`](mandelbrot.md) — `arrayfun` vs `parmap` timing notebook.
