# Function Reference

Complete reference for all built-in functions and constants available in the rustlab scripting language.

---

## Constants

| Name | Value | Description |
|------|-------|-------------|
| `i`  | `0 + 1i` | Imaginary unit. Use in expressions: `z = 3 + i*4` |
| `j`  | `0 + 1i` | Alias for `i`. Both are always available: `z = 3 + j*4` |

Numeric literals also accept an imaginary suffix: `2j`, `1.5i`, and `3e8j` are imaginary constants, so `z = 1 + 2j` parses directly (and printed complex values like `1+2j` paste back as input). The suffix binds to the literal itself — it still works when a variable named `i` or `j` shadows the constant.
| `pi` | 3.14159… | π |
| `e`  | 2.71828… | Euler's number |
| `true` | `Bool(true)` | Boolean true — can be used directly in `if` / `while` conditions |
| `false` | `Bool(false)` | Boolean false — can be used directly in `if` / `while` conditions |

---

## Math

### Type-preservation note for element-wise operators

rustlab stores all vectors and matrices as `Complex<f64>`. The element-wise operators `.*`, `./`, `.\`, and `.^` between two **essentially-real** operands (every imaginary part below `f64::EPSILON ≈ 2.2e-16`) return a result whose imaginary part is exactly zero — no `real(...)` wrapper required to drop floating-point noise.

Division by a real number (`./`, `.\`, or `/` by a scalar denominator) divides each part directly, so `x ./ y` on real arrays equals scalar `x / y` bit for bit, and `(a + bj) ./ y` is `a/y + (b/y)j`. `A .\ B` is that same division with the arguments swapped (`B ./ A`). Negating a real value keeps it real, and a zero imaginary part counts as real whatever its sign, so `angle(-1)` is `π` and `sqrt(-4)` is `2j`.

```
u = [1.0, 2.0, 3.0]
v = [4.0, 5.0, 6.0]
w = u ./ v          % w has imag(w) ≡ 0 exactly
```

The guard fires only when **both** operands are essentially real. Pass a complex operand and the imag part is preserved, so phasor / lossy-material code is unaffected:

```
z = [1+j, 2+j]
w = z ./ [3, 4]     % w has nonzero imag — z's complex content is preserved
```

This applies to `.*`, `./`, and `.^` on `Vector` and `Matrix` types. Other operators (`*`, `/`, `inv`, `fft`, etc.) still produce complex outputs even on real inputs — extending the no-noise behaviour to those would require a typed-real value variant, which is tracked as a future plan.

Reading one stored sample (`v(i)`, `M(i, j)`, `T(i, j, k)`, a 1×1 `det`, `squeeze` of a singleton) returns a real scalar only when the imaginary part is exactly zero, including `-0`. Any other imaginary part is kept, however small, so `abs` and `angle` of that scalar see both components. `abs` of a vector does the same per element: `|re|` when the imaginary part is exactly zero, and `hypot(re, im)` otherwise. A vector of `1e-15j` is not real. Scalar functions on a vector (`sqrt`, `sin`, …) use the real formula only when every imaginary part is exactly zero, which is the rule a matrix already used.

`sum`, `mean`, `prod`, `dot`, `trace`, and `det` of a matrix larger than 1×1 still drop an imaginary part of the result below `1e-12`. That is accumulated roundoff on a result that is supposed to be real. A reduction whose whole value sits below `1e-12` can still lose a part. `to_scalar` and a size argument still accept `|Im| < 1e-10` as a real count.

### `abs(x)`
Absolute value or magnitude. Element-wise on all numeric types.
- Scalar: `abs(-3.0)` → `3.0`
- Complex: `abs(3 + j*4)` → `5.0` (L2 norm). A pure-imaginary `1e-15j` has magnitude `1e-15`, not `0`.
- Vector: element-wise magnitude. An element whose imaginary part is exactly zero uses `|re|`; any other element uses `hypot`. The result is a real vector.
- Matrix: element-wise `hypot`, a real matrix of the same shape.

### `angle(x)`
Phase angle in radians (`atan2(im, re)`).
- Complex: `angle(1 + j*1)` → `0.7854` (π/4)
- Vector, matrix, or rank-3 tensor: element-wise, returns a real array of the same shape

### `real(x)`
Real part of a scalar, complex number, vector, or matrix. A 1×1 matrix returns a scalar.

### `imag(x)`
Imaginary part of a scalar, complex number, vector, or matrix. A 1×1 matrix returns a scalar.

### `conj(x)`
Complex conjugate — negates the imaginary part. Accepts scalar, complex, vector, or matrix.
```
conj(3 + j*4)          # → 3 - 4i
conj([1+j, 2-j*3])     # → [1-1i, 2+3i]
conj(5.0)              # → 5.0  (real input unchanged)
```
- Element-wise for vectors and matrices.
- Real scalars and real-valued inputs are returned unchanged.

### `cos(x)`
Cosine, element-wise. Accepts scalar, complex, vector, or matrix.

### `sin(x)`
Sine, element-wise. Accepts scalar, complex, vector, or matrix.

### `acos(x)`
Inverse cosine in radians, element-wise. Accepts scalar, complex, vector, or matrix.

### `asin(x)`
Inverse sine in radians, element-wise. Accepts scalar, complex, vector, or matrix.

### `atan(x)`
Inverse tangent in radians (single-argument), element-wise. Accepts scalar, complex, vector, or matrix.
For the two-argument form see `atan2(y, x)`.

### `tan(x)`
Tangent, element-wise. Accepts scalar, complex, vector, or matrix.
```
tan(pi/4)   # → 1.0 (to rounding)
Zin = Z0 * (ZL + j*Z0*tan(b*L)) ./ (Z0 + j*ZL*tan(b*L));
```

### `cot(x)` / `sec(x)` / `csc(x)`
Cotangent `1/tan(x)`, secant `1/cos(x)`, and cosecant `1/sin(x)`, element-wise. Accepts scalar, complex, vector, or matrix. As in MATLAB, a pole is infinite: `cot(0)` and `csc(0)` are `Inf`.
```
cot(pi/4)   # → 1.0
sec(0)      # → 1.0
```

### `tanh(x)`
Hyperbolic tangent, element-wise. Accepts scalar, complex, vector, or matrix.
```
tanh(0.0)          # → 0.0
tanh(1.0)          # → ~0.762
tanh([-1, 0, 1])   # → [~-0.762, 0.0, ~0.762]
```
- Saturates toward ±1 for large |x|; used as a classic neural network activation.

### `sqrt(x)`
Square root, element-wise. Accepts scalar, complex, vector, or matrix.

### `exp(x)`
Natural exponential `eˣ`, element-wise. Accepts scalar, complex, vector, or matrix.
```
exp(j * pi)   # → -1 + 0i  (Euler's identity)
```

### `log(x)`
Natural logarithm (base e), element-wise. Accepts scalar, complex, vector, or matrix.

### `log10(x)`
Base-10 logarithm, element-wise. Accepts scalar, complex, vector, or matrix.
A negative real is the principal complex value, the same branch as `log`:
`log10(-1)` is `iπ/ln(10)`, not `NaN`.
```
log10(1000.0)   # → 3.0
log10(-1)       # → iπ/ln(10)
```
Commonly used for dB calculations:
```
db = 20.0 * log10(abs(X) + 1e-12)
```

### `log2(x)`
Base-2 logarithm, element-wise. Accepts scalar, complex, vector, or matrix.
A negative real is the principal complex value: `log2(-1)` is `iπ/ln(2)`, not `NaN`.
```
log2(8.0)    # → 3.0
log2(1024)   # → 10.0
log2(-1)     # → iπ/ln(2)
```
Useful for computing bit depths and octave-spaced frequency grids.

### `sinh(x)`
Hyperbolic sine, element-wise. Accepts scalar, complex, vector, or matrix.
```
sinh(0.0)   # → 0.0
sinh(1.0)   # → ~1.175
```

### `cosh(x)`
Hyperbolic cosine, element-wise. Accepts scalar, complex, vector, or matrix.
```
cosh(0.0)   # → 1.0
cosh(1.0)   # → ~1.543
```
Identity: `cosh(x)^2 - sinh(x)^2 = 1`.

### `asinh(x)` / `acosh(x)` / `atanh(x)`
Inverse hyperbolic sine, cosine, and tangent, element-wise. Accepts scalar, complex, vector, or matrix.
A real input outside the real domain gives the principal complex value, as in MATLAB, instead of `NaN`: `acosh` is real for `x >= 1` (`acosh(0.5)` is `1.0472i`, `acosh(-2)` is `1.317 + πi`); `atanh` is real for `|x| <= 1`, with `atanh(±1) = ±Inf` (`atanh(2)` is `0.5493 + 1.5708i`). `asinh` is real for every real input.
```
asinh(1)               # → ~0.8814
acosh(2)               # → ~1.317
Z0 = (eta0/pi) * acosh(d / (2*a));   # twin-wire line impedance
```

### `isnan(x)` / `isinf(x)` / `isfinite(x)`
Element-wise tests for `NaN`, `±Inf`, and finite values. A scalar gives `true` / `false`; a vector or matrix gives a logical array of the same shape, usable as a mask (`v(isnan(v)) = 0`). A complex element is `NaN` (or infinite) when either part is, and finite only when both parts are. Integer values are always finite. A `Tensor3` gives a 0/1 `Tensor3` (there is no rank-3 logical).
```
isnan([1, NaN, 3])          # → logical [0 1 0]
isinf([1, Inf, -Inf])       # → logical [0 1 1]
isfinite(1 + NaN*1j)        # → false
v(isnan(v)) = 0;            # replace NaN samples
```

### `floor(x)`
Largest integer ≤ x, applied to real and imaginary parts independently.
```
floor(3.7)         # → 3.0
floor(-2.3)        # → -3.0
floor(2.9 + 1.4i)  # → 2.0 + 1.0i
floor([1.1, 2.9])  # → [1.0, 2.0]
```

### `ceil(x)`
Smallest integer ≥ x, applied to real and imaginary parts independently.
```
ceil(3.2)    # → 4.0
ceil(-2.7)   # → -2.0
```

### `round(x)`
Round to nearest integer (half away from zero), applied to real and imaginary parts independently.
```
round(2.5)    # → 3.0
round(2.4)    # → 2.0
round(-2.5)   # → -3.0
```

### `sign(x)`
Sign / unit direction, element-wise.
- Real scalar: returns −1, 0, or +1.
- Complex: returns `z / |z|` (unit vector in the direction of z), or 0+0i when z is zero.
```
sign(-5.0)    # → -1.0
sign(0.0)     # → 0.0
sign(3 + 4i)  # → 0.6 + 0.8i
```

### `mod(x, m)`
Modulo: `x − m·floor(x/m)`, element-wise. The result always has the same sign as `m` (Python-style, not C-style).
- `x`: scalar, complex, vector, or matrix.
- `m`: real scalar.
```
mod(7.0, 3.0)    # → 1.0
mod(-1.0, 3.0)   # → 2.0
mod(0:5, 3.0)    # → [0, 1, 2, 0, 1, 2]
```

### `atan2(y, x)`
Four-quadrant arctangent in radians. Returns the angle of the point (x, y), correctly handling all quadrants.
```
atan2(1.0, 1.0)    # → π/4
atan2(-1.0, -1.0)  # → -3π/4
```
- Both arguments can be scalar, vector, or matrix. Broadcasting is supported (scalar × vector).
- Always returns a real value.

### `meshgrid(x, y)`
Create 2D grid matrices from two vectors. Returns a tuple `[X, Y]` where X replicates `x` as rows and Y replicates `y` as columns.
```
[X, Y] = meshgrid(1:3, 1:2)
# X = [1,2,3; 1,2,3]   (2×3)
# Y = [1,1,1; 2,2,2]   (2×3)
```
- Useful for evaluating functions over a 2D grid: `R = sqrt(X .^ 2 + Y .^ 2)`.

### `rect_mask(X, Y, x0, y0, w, h)` / `rect_mask(..., "coverage", K)`
Axis-aligned rectangle mask. Returns an `ny×nx` real-valued matrix the same shape as the meshgrid inputs, with `1.0` inside `[x0, x0+w] × [y0, y0+h]` (inclusive on all four sides) and `0.0` outside. `w` and `h` must be finite and non-negative; zero-extent rectangles match only the boundary line / point.
```
[X, Y] = meshgrid(linspace(0, 1, 21), linspace(0, 1, 21))
M = rect_mask(X, Y, 0.25, 0.25, 0.5, 0.5)
```

### `disk_mask(X, Y, xc, yc, r)` / `disk_mask(..., "coverage", K)`
Closed-disk mask. Returns an `ny×nx` real-valued matrix with `1.0` where `(X-xc)² + (Y-yc)² ≤ r²` and `0.0` elsewhere. `r` must be finite and non-negative; `r = 0` matches only the cells closest to the centre.
```
[X, Y] = meshgrid(linspace(-1.5, 1.5, 200), linspace(-1.5, 1.5, 200))
D = disk_mask(X, Y, 0, 0, 1)
# sum(sum(D)) * (3/199)^2  ≈  π
```

### `polygon_mask(X, Y, verts)` / `polygon_mask(..., "coverage", K)`
Polygon mask via even-odd ray casting (PNPOLY). `verts` is an `N×2` matrix where each row is `[x, y]`; the polygon is implicitly closed (an edge connects vertex `N-1` back to vertex `0`). Returns an `ny×nx` real-valued matrix with `1.0` inside and `0.0` outside.
```
[X, Y] = meshgrid(linspace(0, 1, 50), linspace(0, 1, 50))
T = polygon_mask(X, Y, [0,0; 1,0; 0.5,1])    # triangle
```
Degenerate inputs return an all-zero mask: fewer than 3 vertices, or all vertices collinear (zero interior area). Behaviour at points exactly on a polygon edge is implementation-defined — callers needing exact-edge semantics should perturb the polygon slightly. Compose masks with element-wise math: `.* M2` (intersection), `1 - M` (complement), `max(M1, M2)` (union), `M1 .* (1 - M2)` (set difference).

#### Fractional coverage: `"coverage", K`
All three masks accept a trailing `"coverage", K` (name case-insensitive). The result is then an area-fraction (α) map, not a 0/1 mask. Each entry is the fraction of that cell's `K×K` sub-samples inside the shape, in `[0, 1]`. Without the option the masks are binary and unchanged.
```
x = (-30:30) * 0.05;  [X, Y] = meshgrid(x, x);
A = disk_mask(X, Y, 0, 0, 1, "coverage", 8);    # α-map
eps_r = 1 + (4 - 1) * A;                         # conformal (area-weighted) permittivity
area = sum(sum(A)) * 0.05^2                      # π + 1.1e-3 (binary: π − 1.9e-2)
```
- **Cells.** `X` and `Y` must be a meshgrid pair: `X` constant down each column, `Y` constant along each row, at least two strictly increasing or decreasing nodes per axis. Coverage errors on any other `X`/`Y`. The binary form still takes arbitrary point coordinates. Cell `(i, j)` is **centred on its node** `(X(i,j), Y(i,j))`, the same point the binary mask tests. Its width along an axis is the mean of the two neighbouring spacings (one spacing at the first and last node). On a uniform grid the cells tile exactly, and the outer cells reach half a spacing past the outermost nodes. On a non-uniform grid neighbouring cells overlap or leave a gap of a quarter of the change in spacing.
- **Sub-samples.** Sub-sample `s` of `K` sits at `(2s+1−K)/(2K)` cell widths from the node along each axis. Each one goes through the binary test (`rect_mask` inclusive, `disk_mask` closed, `polygon_mask` even-odd). So `K = 1` returns the binary mask bit for bit, and an odd `K` includes the node. A cell wholly inside is exactly `1` and one wholly outside is exactly `0`. A shape symmetric about the grid centre gives an α-map with the same symmetry.
- **Accuracy.** `|sum(α)·hx·hy − area| ≤ perimeter·h/K` (one sub-row per boundary cell). The measured error is much smaller. For the unit disk centred on that grid (`h = 0.05`), the error is `−1.9e-2` at `K = 1` (binary), `2.8e-4` at `K = 4`, `1.1e-3` at `K = 8`, and `−3.0e-5` at `K = 16`. The bound is `0.31/K`.
- **K** must be an integer from 1 to 1024. `0`, a negative or fractional value, `NaN`, `Inf`, a string, or a vector is an error.
- **Cost.** The result is real-stored. On a 3001×3001 grid, `disk_mask` takes ~0.06 s at any `K`, because whole-cell tests skip the `K×K` loop away from the edge. `rect_mask` is separable. `polygon_mask` (64 vertices) takes 0.14 s at `K = 16` using scanline crossings. Rows run in parallel. The counts are exactly those of a brute-force `K×K` loop.

### `gradient(v)` / `gradient(v, h)` / `gradient(v, x)` / `gradient(..., "order", 2)` / `gradient(F)` / `gradient(F, dx, dy)`
1-D gradient of a vector (or a `1×N` / `N×1` matrix), and 2-D gradient of a matrix.

A vector keeps its orientation and is not returned as a tuple. By default (MATLAB) the endpoints use the **first-order** difference `(f[2]-f[1])/h`, while interior points use the central difference `(f[i+1]-f[i-1])/(2h)`. A length-1 input is `0`. `h` defaults to `1`. `gradient(v, x)` takes sample coordinates of the same length; the interior weights match MATLAB's nonuniform formula. A vector does not accept separate `dx` and `dy`.

`"order", 2` (last) makes the 1-D endpoints **second-order** one-sided, the boundary order of the 2-D and 3-D stencils: `(-3f[1] + 4f[2] - f[3])/(2h)` and its mirror at the end, or, with coordinates, the derivative of the parabola through the first (last) three samples. The interior is unchanged. It needs at least 3 samples. A quadratic is then exact at every sample; with first-order ends the endpoint error is `O(h)` and dominates a smooth sweep. `"order", 1` is the default. A 2-D matrix accepts `"order", 2` (its boundaries already are second-order) and rejects `"order", 1`.
```
g = gradient((0:4) .^ 2)     % [1, 2, 4, 6, 7]
g = gradient([0, 1, 4, 9], 2)
x = [0.4, 0.6, 0.8, 1.0, 1.4, 2.0];
gradient(x.^2, x)               % [1.0, 1.2, 1.6, 2.0, 2.8, 3.4]  ends first-order
gradient(x.^2, x, "order", 2)   % [0.8, 1.2, 1.6, 2.0, 2.8, 4.0]  exact
```

A true 2-D matrix (`ny×nx`, rows index `y`, columns index `x`) still returns `[Fx, Fy]`.
```
[X, Y] = meshgrid(linspace(-1, 1, 21), linspace(-1, 1, 21));
F = X .^ 2 + Y .^ 2;
[Fx, Fy] = gradient(F, 0.1, 0.1);    % Fx ≈ 2X, Fy ≈ 2Y
```
- 2-D: 2nd-order central differences in the interior; 2nd-order one-sided differences at boundaries.
- `dx`, `dy` default to 1.0 if omitted; both must be positive.
- Each 2-D axis must have length ≥ 3.
- Complex inputs are supported.

### `divergence(Fx, Fy)` / `divergence(Fx, Fy, dx, dy)`
2-D divergence `∂Fx/∂x + ∂Fy/∂y`. `Fx` and `Fy` must share shape; output has the same shape.
```
D = divergence(Fx, Fy, 0.1, 0.1);
```
- Same stencils, defaults, and shape requirements as `gradient`.

### `curl(Fx, Fy)` / `curl(Fx, Fy, dx, dy)`
Z-component of `∇×F` for a 2-D vector field: `∂Fy/∂x − ∂Fx/∂y`. Returns a scalar field with the same shape as `Fx`.
```
Cz = curl(Fx, Fy, 0.1, 0.1);
```
- Same stencils, defaults, and shape requirements as `gradient`.

### `gradient3(F)` / `gradient3(F, dx, dy, dz)`
3-D gradient of a scalar field on a uniform grid. `F` is a Tensor3 of shape `(m, n, p)`. The grid convention extends the 2-D one: axis 0 = y (rows), axis 1 = x (columns), axis 2 = z (pages), so `F(i, j, k)` ↔ `(x = (j-1)*dx, y = (i-1)*dy, z = (k-1)*dz)`.

Returns a tuple `[Fx, Fy, Fz]` of three Tensor3s with the same shape as `F`.
```
T = reshape(1:60, 3, 4, 5);
[Fx, Fy, Fz] = gradient3(T, 0.1, 0.1, 0.1);
```
- Same stencils as `gradient` (2nd-order central interior + 2nd-order one-sided boundaries).
- Each axis must have length ≥ 3.
- `dx`, `dy`, `dz` default to 1.0 if omitted; all must be positive.
- Complex inputs are supported.

### `divergence3(Fx, Fy, Fz)` / `divergence3(Fx, Fy, Fz, dx, dy, dz)`
3-D divergence `∂Fx/∂x + ∂Fy/∂y + ∂Fz/∂z`. All three components must share shape; output is a Tensor3 of the same shape.
```
D = divergence3(Fx, Fy, Fz, 0.1, 0.1, 0.1);
```
- Same stencils, defaults, and shape requirements as `gradient3`.

### `curl3(Fx, Fy, Fz)` / `curl3(Fx, Fy, Fz, dx, dy, dz)`
3-D curl `∇×F`. Returns a tuple `[Cx, Cy, Cz]` of three Tensor3s with the same shape as `Fx`:

- `Cx = ∂Fz/∂y − ∂Fy/∂z`
- `Cy = ∂Fx/∂z − ∂Fz/∂x`
- `Cz = ∂Fy/∂x − ∂Fx/∂y`

```
[Cx, Cy, Cz] = curl3(Fx, Fy, Fz, 0.1, 0.1, 0.1);
```
- Same stencils, defaults, and shape requirements as `gradient3`.

---

## FDTD (3-D)

A native time-domain Maxwell stepper on a Yee grid: PEC outer walls, cell-centred materials (`fdtd_media`), metal volumes and faces (`fdtd_pec`), a convolutional PML absorber (`fdtd_cpml`), soft and hard E sources, one lumped port (`fdtd_port`, `fdtd_s11`), point probes, and a near-to-far transform (`fdtd_ntff`, `fdtd_farfield`). A grid with no `fdtd_media`, `fdtd_pec`, `fdtd_cpml`, or `fdtd_port` call is vacuum. v1 of the transform is a closed box inside CPML on all six faces, in a homogeneous lossless exterior. A ground plane, a substrate, and image theory are Phase 6, and that geometry is not decided.

Indices are 1-based `(i, j, k)` = (y row, x column, z page), the same order as a `Tensor3`. Component names are `"ex"`, `"ey"`, `"ez"`, `"hx"`, `"hy"`, `"hz"`. The box is `[0, nx·dx] × [0, ny·dy] × [0, nz·dz]`. Node `(i, j, k)` sits at `x = (j−1)·dx`, `y = (i−1)·dy`, `z = (k−1)·dz`, and each component is offset half a cell along its staggered axes:

| Component | Position of index `(i, j, k)` |
|---|---|
| `ex` | `((j−½)·dx, (i−1)·dy, (k−1)·dz)` |
| `ey` | `((j−1)·dx, (i−½)·dy, (k−1)·dz)` |
| `ez` | `((j−1)·dx, (i−1)·dy, (k−½)·dz)` |
| `hx` | `((j−1)·dx, (i−½)·dy, (k−½)·dz)` |
| `hy` | `((j−½)·dx, (i−1)·dy, (k−½)·dz)` |
| `hz` | `((j−½)·dx, (i−½)·dy, (k−1)·dz)` |

Tangential E on the six walls is held at 0.

### `sim = fdtd3d(nx, ny, nz, dx, dy, dz)` / `fdtd3d(..., "courant", s)` / `fdtd3d(..., "threads", n)`
Create a vacuum grid with `E = H = 0`. `nx`, `ny`, `nz` are integers `>= 2`; `dx`, `dy`, `dz` are metres, finite and positive. The time step is the CFL limit times the Courant number `s`:

```
dt = s / (c0 * sqrt(1/dx^2 + 1/dy^2 + 1/dz^2))
```

`s` defaults to 0.99 and must be in `(0, 1]`; `s > 1` is an error before any step (`fdtd3d: courant must be in (0, 1], got 1.5`). `"courant"` and `"threads"` are name-value pairs and may appear in either order. `n` is `0` (the shared rayon pool, the default) or `1` (every half-step on the calling thread). A grid of 8,192 cells or more uses the pool unless `threads` is 1. The field update, the CPML correction, the port record, and the near-to-far phasors match the serial step bit for bit. `sim` is an opaque `fdtd3d` handle: assignment shares the same grid, and arithmetic, indexing, concatenation, `save`, and the function cache refuse it.
```
sim = fdtd3d(40, 40, 40, 1e-3, 1e-3, 1e-3);
sim2 = fdtd3d(60, 60, 20, 1e-3, 1e-3, 0.8e-3, "courant", 0.9, "threads", 1);
```

### `info = fdtd_info(sim)`
Struct with `nx`, `ny`, `nz`, `dx`, `dy`, `dz`, `dt`, `courant`, `steps` (completed steps), `bytes` (field, probe, port `V`/`I`, material, coefficient, PEC, CPML, and NTFF storage), `c0` (299 792 458 m/s), `cpml` (a length-6 vector `[xmin, xmax, ymin, ymax, zmin, zmax]` of face thicknesses in cells; all zeros when the absorber is off), `ntff` (how many frequencies are armed; 0 when the transform is off), and `threads` (`0` or `1`).
```
info = fdtd_info(sim);
tau = 20 * info.dt;
```

### `fdtd_media(sim, eps_r)` / `fdtd_media(sim, eps_r, mu_r)` / `fdtd_media(sim, eps_r, mu_r, sigma)`
Set the materials of every cell. Each argument is a real scalar (the whole grid) or a real `ny × nx × nz` `Tensor3` (one value per cell, the same `(i, j, k)` order as the fields). `mu_r` defaults to 1 and `sigma` to 0.

- `eps_r`: relative permittivity, finite and `> 0`. A complex `eps_r` is an error: give loss as a conductivity, `sigma = 2*pi*f*eps_r*eps0*tan_delta` at the frequency of interest.
- `mu_r`: relative permeability, finite and `> 0`.
- `sigma`: electric conductivity in S/m, finite and `>= 0`.

Cell values are averaged onto the edges: an E edge takes the arithmetic mean of `eps_r` and `sigma` over the (up to four) cells that share it, and an H edge the mean of `mu_r` over the two cells on either side. A later call replaces the earlier one. `dt` is recomputed from the fastest wave on the grid, `c0 / sqrt(min(eps_r) · min(mu_r))`, and is never longer than the vacuum step, so ordinary dielectrics (`eps_r·mu_r >= 1` everywhere) leave `dt` unchanged. If some cell has `eps_r·mu_r < 1`, `dt` shrinks: read `fdtd_info(sim).dt` after `fdtd_media` before sampling a waveform vector. Materials must be set before the first step. A grid with `eps_r = mu_r = 1`, `sigma = 0` runs the vacuum kernel and gives bit-identical results to a grid without the call.
```
fdtd_media(sim, 4);                                   # fill the box with eps_r = 4
eps = ones3(ny, nx, nz);  eps(:, :, 1:5) = 4.4;       # a 5-cell FR-4 slab
fdtd_media(sim, eps, 1, 2*pi*2.4e9*4.4*8.854e-12*0.02);
```

### `fdtd_pec(sim, mask)` / `fdtd_pec(sim, axis, index, mask2d)`
Metal. Each call adds to the metal already set; PEC edges are held at `E = 0` on every step.

- Volume: `mask` is an `ny × nx × nz` `Tensor3`. Every E edge of each nonzero cell (its 12 edges) is PEC.
- Face: a zero-thickness sheet on node plane `index` of `axis` (`"x"`: column `j`, `"y"`: row `i`, `"z"`: page `k`, the same letters as `fdtd_slice`). `index` runs from 1 to `n + 1`; plane `f` sits at `(f − 1)·d`, so 1 and `n + 1` are the outer walls (already PEC). `mask2d` is one flag per node in the `fdtd_slice` layout (`"z"`: `ny × nx`, `"y"`: `nx × nz`, `"x"`: `ny × nz`), or a scalar for the whole plane. A tangential E edge in the plane is PEC when both its end nodes are set; a node beyond the last row or column (on the max wall) counts as set.

A NaN in a mask is an error. Metal must be set before the first step, cannot cover an edge of an existing source or port, and `fdtd_source` / `fdtd_port` refuse an edge that is already PEC.
```
fdtd_pec(sim, "z", 1, 1);                             # ground plane on the bottom wall (already PEC)
fdtd_pec(sim, "z", 6, rect_mask(X, Y, x0, y0, w, h)); # a patch on top of a 5-cell substrate
m = zeros3(ny, nx, nz);  m(10:12, 10:12, 4:6) = 1;
fdtd_pec(sim, m);                                     # a solid 3 × 3 × 3 block
```

### `fdtd_cpml(sim, n)` / `fdtd_cpml(sim, n, key, value, ...)` / `fdtd_cpml(sim, face, n)`
Convolutional PML (Roden–Gedney) inside the PEC walls. `n` is the thickness in cells on every face. A later call replaces the earlier one and turns every face back on. `fdtd_cpml(sim, 0)` removes the absorber.

Optional name/value pairs, case-insensitive, each given at most once:

| Key | Default | Meaning |
|---|---|---|
| `"sigma_factor"` | 1 | Scales `σ_max = sigma_factor · (order + 1) · ε0 · c0 / Δ`. Finite and `>= 0` |
| `"kappa_max"` | 1 | `κ` at the wall. Finite and `>= 1` |
| `"alpha_max"` | 0 | CFS `α` in S/m at the inner interface. Finite and `>= 0` |
| `"order"` | 3 | Polynomial order `m` of `σ` and `κ`. Finite and `>= 0` |
| `"alpha_order"` | 1 | Polynomial order of `α`. Finite and `>= 0` |

`σ(ρ) = σ_max · ρ^m`, `κ(ρ) = 1 + (kappa_max − 1) · ρ^m`, `α(ρ) = alpha_max · (1 − ρ)^alpha_order`, with `ρ = 0` at the inner interface and `ρ = 1` at the wall. The curl uses one auxiliary per Cartesian derivative. `dt` does not change.

`fdtd_cpml(sim, face, value)` turns one face on or off. `face` is `xmin`, `xmax`, `ymin`, `ymax`, `zmin`, or `zmax`. `value` is `0` (that side is a plain PEC wall) or the current thickness (turn it back on). Call `fdtd_cpml(sim, n)` first.

| Face | Axis | Indices that sit in the slab |
|---|---|---|
| `xmin` | column `j` | `1 .. n` |
| `xmax` | column `j` | `nx−n+1 .. nx` |
| `ymin` | row `i` | `1 .. n` |
| `ymax` | row `i` | `ny−n+1 .. ny` |
| `zmin` | page `k` | `1 .. n` |
| `zmax` | page `k` | `nz−n+1 .. nz` |

Each axis needs `n_lo + n_hi < N` so an interior remains. Sources and probes inside the slab are allowed. PEC inside the slab is allowed and still wins. In v1, `σ` uses vacuum `ε0` and that axis's `Δ` and is not scaled by `ε_r` in the slab, and spacing is uniform per axis.

CPML must be set before the first step.
```
fdtd_cpml(sim, 8);
fdtd_cpml(sim, 8, "sigma_factor", 0.5, "alpha_max", 0.033);
fdtd_cpml(sim, "zmin", 0);          # bottom face stays a PEC wall
faces = fdtd_info(sim).cpml;       # [8 8 8 8 0 8]
```

### `y = gaussian_pulse(t, t0, tau)` / `gaussian_pulse(t, t0, tau, f0)`
`y = exp(-((t − t0)/tau)^2) · cos(2π f0 (t − t0))`. `t` is a real scalar, vector, or matrix in seconds and `y` has its shape. `tau > 0`; `t0` and `f0` are finite, and `f0` defaults to 0 (a baseband pulse). This is a pure function and does not touch a grid; it is the same waveform `fdtd_source` samples for `"gaussian"` and `"modulated"`.
```
t = linspace(0, 2e-9, 400);
plot(t * 1e9, gaussian_pulse(t, 1e-9, 2e-10, 5e9));
```

### `fdtd_source(sim, comp, i, j, k, kind, waveform...)`
```
fdtd_source(sim, comp, i, j, k, "soft", "gaussian", t0, tau)
fdtd_source(sim, comp, i, j, k, "soft", "modulated", t0, tau, f0)
fdtd_source(sim, comp, i, j, k, "soft" | "hard", waveform)
```
Drive one E edge (`comp` is `"ex"`, `"ey"`, or `"ez"`), or a stack of collinear edges: the index along the component's own axis (`j` for `ex`, `i` for `ey`, `k` for `ez`) may be a consecutive ascending range such as `2:5`. A stack of `N` edges shares one amplitude `g`, divided across them.

- `"soft"` is a current source added after the E update: `E −= (dt/ε0) · g / (N·Δ)` with `Δ` the cell size along the edge. The field keeps its history, so outgoing waves pass through.
- `"hard"` overwrites the edge: `E = −g / (N·Δ)`. The edge reflects; use it for a ring-down, not as an antenna feed.
- `"gaussian"` and `"modulated"` are evaluated at `t = n·dt` on step `n`, on every step.
- A real vector `waveform` gives sample `n` at step `n`. Past its end a soft source adds nothing and a hard source releases the edge.

Sources must be added before the first step. An edge on a PEC wall or on metal from `fdtd_pec` is an error (it is held at 0), and a hard source cannot share an edge with another source or with a port. In a dielectric a soft source's field scales with `1/eps_r` of its edge; the injected current is the same.
```
fdtd_source(sim, "ez", 21, 21, 21, "soft", "gaussian", 4*tau, tau);
fdtd_source(sim, "ez", 10, 10, 2:4, "hard", gaussian_pulse((1:200) * info.dt, 60*info.dt, 20*info.dt));
```

### `id = fdtd_port(sim, comp, i, j, k, Z0, waveform...)`
```
fdtd_port(sim, comp, i, j, k, Z0, "gaussian", t0, tau)
fdtd_port(sim, comp, i, j, k, Z0, "modulated", t0, tau, f0)
fdtd_port(sim, comp, i, j, k, Z0, waveform)
```
One lumped port: a series voltage `Vg` and a gap resistance `Z0` (ohms, finite and `> 0`) on an E edge, or on a stack of collinear edges. The index along the component's own axis (`j` for `ex`, `i` for `ey`, `k` for `ez`) may be a consecutive ascending range. Returns the 1-based port id, which is `1`. A second call errors and names the deferred S21 phase, including after the grid has already stepped. v1 does not build a full S matrix.

`Z0` is split equally across the `N` edges. Each edge's extra conductivity is `σ = Δ_along / (R_edge · Area)` with `R_edge = Z0 / N`, added to the material conductivity before `Ca` and `Cb` are baked. The source is not an impressed field. Each edge is updated by

```
E := E - (dt/ε0) · Cb · Vg / (Z0 · Area)
```

`Cb` is that edge's baked relative coefficient (1 in vacuum). `Vg` is `"gaussian"`, `"modulated"`, or a real vector with sample `n` at step `n` (time `n·dt`); past the end of a vector the port adds nothing. A positive `Vg` makes `V = −Σ E·Δ` positive.

Every step records, after the E update:

- `V`, the gap voltage `−Σ E·Δ` over the stack, at time `n·dt`
- `I`, the Ampère current around the first edge of the stack, from the H field at `(n − ½)·dt`. For an `ez` edge that is `(Hy − Hy_left)·dy − (Hx − Hx_below)·dx`, the segment lengths of the Yee curl. `fdtd_s11` corrects the half-step; the stored `I` does not.

The port must be added before the first step. An edge on a PEC wall, on `fdtd_pec` metal, or shared with a hard source is an error (either order). `fdtd_record`'s `V` and `I` are `steps × 1` and `Z0` is that resistance.
```
id = fdtd_port(sim, "ez", 5, 6, 3:6, 50, "modulated", 4*tau, tau, 2.4e9);
```

### `id = fdtd_probe(sim, comp, i, j, k)`
Record one component at one edge every step. Returns the probe's 1-based column in the record's `probe` matrix. E probes are sampled after the E update (time `n·dt`); H probes after the H update (time `(n − ½)·dt`). Probes must be added before the first step.
```
id = fdtd_probe(sim, "ez", 21, 27, 21);
```

### `out = fdtd_run(sim, nsteps)` / `out = fdtd_step(sim)` / `out = fdtd_step(sim, n)`
Advance the grid. `fdtd_step(sim)` is one leapfrog step; `fdtd_step(sim, n)` and `fdtd_run(sim, n)` are the same kernel, and splitting a run into several calls gives bit-identical fields and records. The return is the `fdtd_record` struct plus:

| Field | Contents |
|---|---|
| `seconds` | wall time of this call |
| `cell_updates` | `nx·ny·nz` × steps completed in this call |
| `cell_rate` | `cell_updates / seconds` |

Ctrl+C on a terminal stops a run of more than one step after the step in progress, prints `interrupted` to stderr, and returns the struct with `interrupted = true`; the record is as long as the steps that finished, so the script can plot it. Under `rustlab-notebook watch`, saving the notebook while a run is in progress stops it with no result (the render is discarded).
```
out = fdtd_run(sim, 400);
plot(out.t * 1e9, out.probe(:, 1));
```

### `rec = fdtd_record(sim)`
The record of every step since the grid was created, without stepping:

| Field | Contents |
|---|---|
| `t` | real row, length `steps`; sample `n` is `n·dt` |
| `dt` | scalar |
| `steps` | scalar |
| `probe` | real `steps × nprobes` matrix; column `id` is that probe |
| `V`, `I` | real `steps × nports` (`nports` is 0 or 1). Column 1 is the lumped port |
| `Z0` | real row, one resistance per port. Empty when the grid has no port |
| `interrupted` | `true` when the last run was stopped by Ctrl+C |

### `s = fdtd_s11(sim)` / `fdtd_s11(V, I, dt, Z0)`
One-port S11 from the port's gap voltage and Ampère current. `fdtd_s11(sim)` reads the one port on that grid (`"port", 1` is accepted and is the only id; any other id errors and names S21). `fdtd_s11(V, I, dt, Z0)` is the same calculation on samples: `V` and `I` are real vectors or `steps × 1` columns of equal length (at least 2), `dt` and `Z0` are finite and positive. A grid with no port is an error.

The default window is none (`"window", "rect"`, also `"rectangular"`). That is the pulse default: `S11 = b/a` needs the whole incident and reflected records. `"window", "hann"` (`"hanning"` too) is the Hann window, and it is the right choice for a steady tone that fills the record, where it cuts leakage into the next bin. On a pulse it weights an early incident wave and a later reflection differently, so `|S11|` can exceed 1 even when the grid is passive. Nothing in `fdtd_s11` rescales a bin onto the unit disk.

`"nfft", M` zero-pads the windowed samples to `M` (`M` an integer, at least the record length). The extra bins interpolate the DFT of these samples. Bin spacing becomes `1/(M·dt)`, but two tones closer than `1/(N·dt)` stay unresolved until the record itself is longer. A shorter `M` is an error: that would drop samples, which is not interpolation.

`fdtd_s11(sim)` is pulse extraction. It errors when the last 10% of `|V|` or of `|I|` is still above `1e-3` of that signal's peak. Run more steps; padding does not make a truncated ring decay. Naming a window turns this check off, because that is the steady-tone path. `"decay", "pulse"` forces the check and `"decay", "off"` skips it. `fdtd_s11(V, I, dt, Z0)` does not check the tail unless you pass `"decay", "pulse"`, so a synthetic tone stays usable.

`I` was sampled `dt/2` earlier than `V`. Its FFT is multiplied by `exp(+j·ω·dt/2)` first. Then

```
a   = (V + Z0·I) / (2·sqrt(Z0))
b   = (V - Z0·I) / (2·sqrt(Z0))
S11 = b ./ a
```

The return is a 1-port `sparameters` network (`__kind__ = "sparameters"`, `parameter_type = "S"`, `parameters` shaped `(n_freq, 1, 1)`, `num_ports = 1`, `impedance = Z0`). `frequencies` are in Hz, strictly increasing, and every entry is `> 0`: bin `m` is `m/(M·dt)` for `m = 1 .. floor(M/2)`, with `M` the record length or `nfft`. DC is dropped (`rfplot` uses a logarithmic frequency axis) and an even `M` keeps Nyquist. A bin whose `|a|` is below `1e-12` times the peak `|a|` (the peak includes DC) is `NaN` at that frequency. `smith(s)` and `rfplot(s)` take this value. `s.impedance` is the port `Z0`, not `V/I`.
```
s = fdtd_s11(sim);
smith(s);
rfplot(s);
sij(s, 1, 1)
s = fdtd_s11(V, I, dt, Z0, "window", "hann");
s = fdtd_s11(sim, "nfft", 8 * fdtd_info(sim).steps);
```

### `fdtd_ntff(sim, freqs)` / `fdtd_ntff(sim, freqs, "margin", m)`
Arm the near-to-far transform before the first step. `freqs` is one frequency or a vector, in Hz, finite and positive. `m` defaults to 2 and is an integer `>= 1`. An empty `freqs` disarms the transform; `margin` is then ignored. A later call replaces the earlier one.

The surface is one closed Huygens box, `m` cells inside the CPML, on all six faces. v1 refuses anything else:

- CPML must be on every face. Turning one face off is an error at the first step.
- Cells outside the box, and the one-cell layer just inside it, must equal the corner cell. That background is lossless (`sigma = 0`). A dielectric or a loss inside the box is allowed.
- Every source, every port edge, and every PEC edge must sit strictly inside the box.
- Each frequency needs at least 10 cells per background wavelength, and must be below `1/(2·dt)`.

`fdtd_info(sim).ntff` is the armed count. `bytes` grows as soon as the transform is armed. Phase 6 (a ground, a substrate, image theory) is not this function, and that geometry is not decided.
```
fdtd_ntff(sim, c0 / 0.030);
fdtd_ntff(sim, 8e9:0.5e9:10e9, "margin", 2);
```

### `pat = fdtd_farfield(sim, theta, phi)` / `fdtd_farfield(..., "origin", [x, y, z])` / `fdtd_farfield(..., "decay", "pulse"|"off")`
The far field at the angles you name. `theta` and `phi` are radians, a scalar or a vector, and the result is their outer product.

For a z-directed electric current, `Etheta` is the co-polar component and `Ephi` is the cross-polar one. In the xy plane (`theta = pi/2`) the co-polar field is `Etheta`, not `Ephi`. The phasors include `dt`, so the unit is V·s. The spherical factor `e^{-jkr}/r` is left off.

`directivity = 4π U / Pflux`, with `U = (|Etheta|² + |Ephi|²) / (2 η)` and `Pflux` the time-average power leaving the box. `gain` divides by the power the port accepted, `½ Re(V conj(I))`. `realized_gain` divides by the incident power `½ |a|²`, with the same `a` as `fdtd_s11`. With no port, or when that power is not positive, `gain`, `realized_gain`, and their dBi fields are `NaN`. dBi is `10·log10` of a positive linear value. `realized_gain = gain · (1 − |S11|²)` is an algebraic identity of those definitions. `realized_gain = directivity · (1 − |S11|²)` is not, once the grid has loss.

The default origin is the centroid of the box. An `"origin"` of three metres changes the phase and not the magnitude. `"decay", "pulse"` (the default) errors when the last 10% of the surface `|E|`, or of `|V|` or `|I|` when a port exists, is still above `1e-3` of that signal's peak. `"off"` returns the pattern anyway. Nothing is clipped. A nonfinite field sample, surface trace, port record, surface phasor, or flux is an error in either mode. `gain` and `realized_gain` stay `NaN` when there is no port or that power is not positive; that is a defined result.

`Etheta` and `Ephi` are often near `1e-14` V·s. `abs(pat.Etheta(1, :, 1))` and `abs(pat.Etheta(1, 18, 1))` both return the modulus, and `angle` returns the phase. Do not rescale the phasor. The struct fields are `freq`, `theta`, `phi`, `Etheta`, `Ephi`, `U`, `prad`, `directivity`, `directivity_dBi`, `gain`, `gain_dBi`, `realized_gain`, `realized_gain_dBi`, `paccepted`, `pincident`, `s11` (`NaN` without a port), `origin`, `box` (1-based node planes `[xlo xhi ylo yhi zlo zhi]`), `k`, `eta`, and `decay`.
```
pat = fdtd_farfield(sim, (1:35) * pi / 36, 0);
pat.directivity(1, 18, 1)
```

### `M = fdtd_slice(sim, comp, axis, index)`
Copy one plane of a component. `axis` is `"x"`, `"y"`, or `"z"` and `index` is 1-based on that axis.

| Call | Shape |
|---|---|
| `fdtd_slice(sim, comp, "z", k)` | `ny × nx` (y rows, x columns) |
| `fdtd_slice(sim, comp, "y", i)` | `nx × nz` (x rows, z columns) |
| `fdtd_slice(sim, comp, "x", j)` | `ny × nz` (y rows, z columns) |

```
imagesc(fdtd_slice(sim, "ez", "z", 21));
```

---

## Statistics

### `min(v)` / `min(M)` / `min(a, b)` / `min(M, [], dim)` / `[m, i] = min(...)`
Smallest value, with an optional second output for the 1-based index of the first occurrence.
```
min([3.0, 1.0, 4.0, 1.5])         # → 1.0
[m, i] = min([3.0, 1.0, 4.0, 1.5])    # m = 1.0, i = 2 (first occurrence)
min(5, 3)                          # → 3.0  (elementwise two-argument form)
min([3, 1, 4], 2)                  # → [2, 1, 2]  (scalar broadcasts)
min([1, 5, 3; 4, 2, 6])           # → [1, 2, 3]   (column mins, 1×N row)
[M, I] = min(A, [], 2)             # row mins; M and I are nrows×1
```
- **Elementwise two-argument form.** `min(a, b)` compares element against element over any mix of scalars, vectors, and matrices, with the same implicit-expansion (broadcast) rules as `+` — a scalar pairs with every element, and singleton dimensions expand (`min([1;2;3], [0, 5])` is 3×2). Per element, a `NaN` loses to any non-`NaN` partner (both `NaN` → `NaN`).
- **Multi-return** is valid for the 1-arg vector/matrix form and the 3-arg axis form. Calling `[m, i] = min(a, b)` on the elementwise two-argument form errors — the index has no defined meaning there.
- **Comparison key.** Purely-real input compares by real value (so `max([-3, 1, -5])` is `1`, not `-5`). If any element has a nonzero imaginary part the comparison switches to magnitude `|z|`. **This diverges from MATLAB on equal magnitudes**: rustlab returns the first occurrence, MATLAB falls back to phase angle.
- **NaN handling.** `NaN` entries are skipped during the fold (MATLAB-compatible). All-NaN input errors explicitly rather than silently returning `NaN` at index 1.
- **Tie-breaking.** First occurrence wins, both real and complex paths.

### `max(v)` / `max(M)` / `max(a, b)` / `max(M, [], dim)` / `[m, i] = max(...)`
Largest value, with an optional second output for the 1-based index of the first occurrence. Same rules as `min` (elementwise two-argument form, comparison key, NaN handling, tie-breaking, multi-return restrictions).
```
max([3.0, 1.0, 4.0, 1.5])             # → 4.0
[m, i] = max([3, 1, 4, 1, 5, 9, 2])  # m = 9, i = 6
max(0, -5)                             # → 0.0
max(M1, M2)                            # elementwise — union of two 0/1 masks
[M, I] = max([1, 5, 3; 4, 2, 6])     # M = [4, 5, 6], I = [2, 1, 2]
```

### `mean(v)`
Arithmetic mean. Returns a complex scalar for complex vectors.
```
mean([1.0, 2.0, 3.0])   # → 2.0
mean(randn(1, 1000))     # → ≈ 0.0
```

### `median(v)` / `median(M)` / `median(M, dim)`
Median of the real values. An odd length returns the middle element; an even length returns the average of the two middle elements. A matrix defaults to one median per column (`1×ncols`); `median(M, 2)` is one per row.
```
median([3.0, 1.0, 2.0])         # → 2.0
median([4.0, 1.0, 3.0, 2.0])   # → 2.5
```
- A scalar is returned unchanged.
- Genuinely complex input (any nonzero imaginary part) is an error.
- An empty input is NaN. A NaN in the data makes that reduction NaN. `Inf` sorts as a value.

### `std(x)` / `std(x, w)` / `std(x, w, dim)`
Standard deviation. `w` selects the divisor:

- `0` (the default) divides by `n − 1`. One finite observation is 0. `std(Inf)` and `var(Inf)` are NaN.
- `1` divides by `n`.
- A nonnegative weight vector divides by the sum of the weights. The weighted mean is `sum(w .* x) / sum(w)`.

```
std([1, 2, 3, 4])              # → sqrt(5/3)
std([1, 2, 3], 1)              # → sqrt(2/3)
std([1; 3; -9], [1; 1; 0.5])   # → sqrt(20.16)
```
- Empty input is NaN. A NaN in the data makes that reduction NaN. A weight vector whose sum is 0 is NaN. A single `Inf` (or a length-1 vector of `Inf`) is NaN, not 0. `std(7)` is still 0.
- Complex data uses `sqrt(Σ w |x − mean|² / Σ w)` (or `n − 1` / `n` when `w` is `0` or `1`).
- `std(M)` is the sample standard deviation of each column, a `1×ncols` row. `std(M, 0, 2)` is each row, an `nrows×1` column. The second argument is a weight, not a dimension: `std(M, 2)` is an error.
- A vector is a row. `std(v)` reduces along its length. `std(v, 0, 1)` is one result per column: 0 when that sample is finite, NaN when it is `Inf` or NaN.

### `var(x)` / `var(x, w)` / `var(x, w, dim)`
Variance, the square of `std` before the square root. Same `w`, same shapes, same complex rule, including `var(Inf)` = NaN.
```
var([1, 2, 3, 4])    # → 5/3
var([1, 2, 3], 1)    # → 2/3
```

### `sum(v)`
Sum of all elements. Accepts scalar, complex, vector, or matrix. Returns complex if any
imaginary part is non-negligible, otherwise scalar.
```
sum([1.0, 2.0, 3.0])   # → 6.0
sum(ones(1, 4) * j)     # → 0+4i
```
A 1×N row or N×1 column follows the vector rule. `sum(r)` and `sum(r, 2)` on a 1×N row are the scalar total; `sum(r, 1)` returns that row unchanged. An N×1 column is the mirror image: `sum(c, 2)` returns the column, and `sum(c)` / `sum(c, 1)` are the scalar. The same rule applies to `mean`, `prod`, `median`, `cumsum`, and to `max`/`min` when a dimension is given (`max(r, [], 1)`). `std` and `var` take the dimension as the third argument (`std(r, 0, 2)`). A default `sum`/`max` of a 1-D matrix stays a scalar. A general matrix still reduces along dim 1 by default. `sum` of a logical array counts the `true` elements as a double (`sum([1, 2, 3] == [1, 0, 3])` is `2`). A vector or a one-row / one-column logical reduces to that scalar; a true matrix reduces down each column.

### `cumsum(v)`
Cumulative sum of a vector. Returns a vector of the same length where each element is the
running total up to that index.
```
cumsum([1.0, 2.0, 3.0, 4.0])   # → [1, 3, 6, 10]
```

### `argmin(v)` / `argmin(M)` / `argmin(M, dim)`
1-based index of the minimum element. Comparison key matches `min`: real value for purely-real input, magnitude `|z|` for complex input. NaN entries are skipped; all-NaN input errors. First-occurrence tie-break.
```
argmin([3.0, 1.0, 4.0, 1.5])   # → 2
argmin([1, 5, 3; 4, 2, 6])    # → [1, 2, 1]   (per-column, 1×N row)
argmin(A, 2)                    # column index of each row's min, nrows×1
```
- For complex inputs, **diverges from MATLAB on equal magnitudes** (rustlab uses first-occurrence; MATLAB uses phase-angle tie-break).
- Always agrees with the index returned by `[m, i] = min(...)` on the same input.

### `argmax(v)` / `argmax(M)` / `argmax(M, dim)`
1-based index of the maximum element. Same rules as `argmin`.
```
argmax([3.0, 1.0, 4.0, 1.5])   # → 3
argmax([1, 5, 3; 4, 2, 6])    # → [2, 1, 2]   (per-column, 1×N row)
argmax(A, 2)                    # column index of each row's max, nrows×1
```
- Always agrees with the index returned by `[m, i] = max(...)` on the same input.

### `sort(A)` / `sort(A, dim)` / `sort(A, direction)` / `sort(A, dim, direction)`
Sort ascending (`"ascend"`, the default) or descending (`"descend"`). Real values sort numerically. If any imaginary part is nonzero, that slice sorts by magnitude and then by phase. NaN is higher than every number, including `+Inf`, so an ascending sort leaves NaNs at the end and a descending sort leaves them at the start. Ties keep their original order. `-0` and `+0` compare equal, so that order keeps each sign bit where it was.
```
sort([3.0, 1.0, 2.0])              # → [1.0, 2.0, 3.0]
sort([3, 1, 2], "descend")         # → [3, 2, 1]
[s, i] = sort([3, 1, 2])           # s = [1, 2, 3], i = [2, 3, 1]
sort([3, 1; 1, 2; 2, 0])           # each column, top to bottom
```
- A matrix sorts along dimension 1 (each column) unless `dim` is given. `sort(M, 2)` sorts each row.
- A vector is a row, so the default axis is its length. `sort(v, 1)` returns `v` unchanged and an index vector of ones.
- `[s, i] = sort(...)` also returns 1-based indices into the sorted axis. `s` and `i` have the shape of `A`.
- A scalar is unchanged, with index 1.

### `trapz(v)` / `trapz(x, v)` / `trapz(M)` / `trapz(x, M)`
Trapezoidal numerical integration. With one argument, assumes unit spacing between samples; with two, uses `x` as the sample positions.

Matrices integrate **per column** down the rows, returning a `1×ncols` row (1-D-shaped inputs behave like vectors and return a scalar, matching the `sum`/`mean` convention). For `trapz(x, M)`, `length(x)` must equal the number of rows.
```
trapz([0.0, 1.0, 2.0, 1.0, 0.0])            # → 4.0  (unit spacing)
trapz(linspace(0,1,5), [0,1,2,1,0] * 1.0)   # area under triangle

# Double integral over a grid: columns first, then the resulting row
row_int = trapz(xs, F);
total   = trapz(ys, row_int);
```
- Returns a scalar (real or complex) for vectors, a row matrix for matrices.
- Returns `0.0` for strips with fewer than 2 samples.

### `cumtrapz(Y)` / `cumtrapz(X, Y)` / `cumtrapz(Y, dim)` / `cumtrapz(X, Y, dim)`
Cumulative trapezoidal integral. The first sample along the integration axis is `0`. A scalar second argument is a dimension (`1` or `2`), not an x-axis. A vector, or a `1×N` / `N×1` matrix, integrates along the vector and keeps that orientation. A true matrix defaults to dimension 1 (down each column); dimension 2 integrates along each row.
```
cumtrapz([0, 1, 2, 1])            % [0, 0.5, 2, 3.5]
cumtrapz([0, 1, 2], [0, 1, 4])
```

### `diff(X)` / `diff(X, n)` / `diff(X, n, dim)`
Difference of adjacent elements, repeated `n` times (default `1`). `n = 0` returns `X`. A vector, or a `1×N` / `N×1` matrix, differences along the vector and keeps that orientation. A true matrix defaults to dimension 1. The result is empty along an axis shorter than `n + 1`.
```
diff([1, 3, 6, 10])     % [2, 3, 4]
diff([1, 2; 4, 7])      % [3, 5]
```

### `prod(v)`
Product of all elements. Accepts scalar, complex, vector, or matrix.
```
prod([1.0, 2.0, 3.0, 4.0])   # → 24.0
prod([2, 3, 5])               # → 30.0
```

### `all(v)`
Returns `true` if all elements are nonzero.
```
all([1, 2, 3])     # → true
all([1, 0, 3])     # → false
```
- Scalar: nonzero → true. Vector, 1×N row, or N×1 column: all elements nonzero (real or imaginary part). A logical vector uses the same shapes. A wider matrix or logical array reduces down each column to a `1×cols` logical row, as in MATLAB (`all([1, 0; 1, 2])` is `[1 0]` logical). An empty logical is `true` for `all` and `false` for `any`.

### `any(v)`
Returns `true` if any element is nonzero.
```
any([0, 0, 3])     # → true
any([0, 0, 0])     # → false
any([0, 1; 0, 0])  # → 1×2 logical [0 1]
```

---

## Finance

Compounding, discounting, and project returns. Worked scripts live under
`examples/finance/`; the notebook tour is `examples/notebooks/dcf.md`.

### `cumprod(v)` / `cumprod(M)` / `cumprod(M, dim)` / `cumprod(..., "reverse")`
Cumulative product. Same shape and dim rules as `cumsum`: a vector or 1-D matrix keeps its
orientation; a general matrix defaults to dim 1 (per column); `cumprod(M, 2)` runs along
rows. `"reverse"` (MATLAB) accumulates from `end` toward `1`; `"forward"` is the default.
Complex values multiply normally; empty arrays keep their size. Scalar / complex scalar
inputs are returned unchanged. Useful for compounding a path of growth factors
(`rev0 * cumprod(g)`).
```
cumprod([1, 2, 3, 4])              # → [1, 2, 6, 24]
cumprod([1, 2, 3; 4, 5, 6])       # → [1, 2, 3; 4, 10, 18]
cumprod([1, 2, 3, 4], "reverse")  # → [24, 24, 12, 4]
cumprod(x)(end) == prod(x)        # identity
```

### `npv(rate, cf)` / `npv(rate, cf, terminal)`
Net present value of **end-of-period** cash flows (Excel / numpy-financial convention).
`cf(1)` is discounted at t = 1:

```
npv(rate, cf) = sum(cf(t) ./ (1+rate).^t)   # t = 1..numel(cf)
```

Optional `terminal` is an extra value discounted at the last period (`t = numel(cf)`).
`rate` may be a scalar or a vector (one NPV per rate; result orientation follows `rate`).
Errors when `rate <= -1` or `cf` is empty.

> **Convention note.** MATLAB has no `npv`. Its Financial Toolbox `pvvar(CashFlow, Rate)`
> treats `CashFlow(1)` as a t = 0 cash flow (not discounted). For that t0 form use
> `sum(cf ./ (1+r).^(0:numel(cf)-1))`, or solve for the rate with `irr`.

```
npv(0.1, [-100, 39, 59, 55, 20])     # → ≈ 35.634  (Excel NPV)
npv(0.08, [10, 20, 30], 100)         # cash flows + terminal at t=3
npv([0.05, 0.10], [10, 20, 30])      # → length-2 vector
```

### `irr(cf)` / `[r, all] = irr(cf)`
Internal rate of return. `cf(1)` is the t = 0 cash flow (MATLAB Financial Toolbox
`irr`). Finds real rates `r > -1` such that

```
sum(cf(t) ./ (1+r).^t) = 0    # t = 0..numel(cf)-1
```

via the companion-matrix roots of the discount-factor polynomial. One output returns the
MATLAB primary selection: the **minimum strictly positive** rate when any exist, otherwise
the **maximum non-positive** rate. `[r, all] = irr(cf)` also returns every real root with
`r > -1` as a column. Errors when the cash flows never change sign (MATLAB returns `NaN`
instead). Complex roots are omitted from `all` (MATLAB pads `AllRates` to `n−1` rows and
keeps complex values).

```
irr([-100000, 10000, 20000, 30000, 40000, 50000])   # → ≈ 0.1201
[r, all] = irr([-1000, 6000, -10900, 5800])         # r = 1; all ≈ [-0.0488; 1; 2.0488]
```

---

## Robotics

MATLAB-compatible rotations, quaternions, SE(3) transforms, and serial-chain
kinematics. Pure-Rust core: `rustlab-core/src/robotics.rs`. Worked scripts:
`examples/robotics/`; notebook: `examples/notebooks/biped_leg_ik.md`.

**Representation.** Quaternions are scalar-first `1×4` rows `[w x y z]`
(Robotics System Toolbox / Aerospace Toolbox). Rotation matrices are `3×3`
premultiply (`y = R*x`). Homogeneous transforms are `4×4`. Default Euler
sequence is `"ZYX"`: angles are `[zAngle, yAngle, xAngle]` in **radians**
(intrinsic Z-Y-X). `rotx` / `roty` / `rotz` take **degrees** (Phased Array
Toolbox). `quatrotate` follows Aerospace **passive** frame rotation
(`v' = q⁻¹ ⊗ [0 v] ⊗ q`, equal to `quat2rotm(q)' * v'`); for active point
rotation use `quat2rotm(q)*v`.

### `wrapToPi(lambda)` / `wrapTo2Pi(lambda)` / `wrapTo180(lon)` / `wrapTo360(lon)`
Mapping Toolbox angle wrapping, element-wise. Endpoint rules: `±π` / `±180`
keep their sign; positive multiples of `2π` / `360` map to the upper endpoint;
negative multiples map to `0`.
```
wrapToPi([-2*pi, pi, 3*pi])     # → [0, pi, -pi]  (within float)
wrapTo360([-180, 0, 360])       # → [180, 0, 360]
```

### `rotx(ang)` / `roty(ang)` / `rotz(ang)`
`3×3` elementary rotations about the corresponding axis. Angle in **degrees**.
```
R = rotx(30);                   # Phased Array Toolbox example
y = R * [2; -2; 4];
```

### `quaternion([w x y z])` / `quaternion(w, x, y, z)`
Build a `1×4` quaternion row. Does not normalise — use `quatnormalize`.

### `quatnormalize(q)` / `quatconj(q)` / `quatmultiply(q, r)`
Unit-normalise, conjugate `[w −x −y −z]`, and Hamilton product (Aerospace).
```
quatmultiply([1 0 1 0], [1 0.5 0.5 0.75])   # → [0.5, 1.25, 1.5, 0.25]
```

### `quatrotate(q, r)`
Passive (frame) rotate of `1×3` or `m×3` row vectors by unit quaternion `q`.
```
quatrotate([1 0 1 0], [1 1 1])              # → [-1, 1, 1]
```

### `quat2rotm(q)` / `rotm2quat(R)`
Quaternion ↔ `3×3` premultiply rotation matrix (Robotics Toolbox).

### `eul2quat(eul [, sequence])` / `quat2eul(q [, sequence])`
### `eul2rotm(eul [, sequence])` / `rotm2eul(R [, sequence])`
Euler angles (radians) ↔ quaternion / rotation matrix. Default `sequence`
is `"ZYX"`; also `"XYZ"`, `"ZYZ"`, and other three-letter axis strings.
```
eul2quat([0, pi/2, 0])                      # → ≈ [0.7071, 0, 0.7071, 0]
```

### `slerp(q1, q2, t)`
Spherical linear interpolation on the unit sphere, `t ∈ [0, 1]`, shortest arc.

### `trvec2tform(t)` / `tform2trvec(T)` / `rotm2tform(R)` / `tform2rotm(T)`
Translation vector (`1×3` or `3×1`) and rotation matrix ↔ `4×4` SE(3).

### `tformmul(T1, T2, …)` / `tforminv(T)`
Compose homogeneous transforms left-to-right (`T1*T2*…`) and invert a rigid
motion as `[R' −R'*t; 0 0 0 1]`.

### `fkine_dh(dh, q)` / `[T, Ti] = fkine_dh(dh, q)`
Serial forward kinematics from a standard DH table. `dh` is `n×4`
`[a, alpha, d, theta]` (radians). `q` (`n×1`) replaces `theta` for each
revolute joint. Product per joint: `RotZ(θ)·TransZ(d)·TransX(a)·RotX(α)` —
MATLAB `setFixedTransform(..., "dh")`. Optional `Ti` is a `4×4×n` Tensor3 of
intermediate frames after each joint.
```
dh = [1 0 0 0; 1 0 0 0];
T = fkine_dh(dh, [pi/2; 0]);
p = tform2trvec(T);                         # → [0, 1, 0]  (approx)
```

### `fkine_joints(axes, offsets, q)` / `[T, Ti] = …`
Serial FK from an `n×3` list of joint axes and the same-shaped body offsets.
Each joint: rotate by `q(i)` about `axes(i,:)`, then translate by
`offsets(i,:)` in the new frame. Handy for planar biped legs without a full
DH table.

### `numjac(f, x [, step])`
Central-difference numerical Jacobian of a lambda / function handle
`f: R^n → R^m`. Default step `1e-6` scaled by `1+|x_j|`. Returns `m×n`.
```
J = numjac(@(x) [2*x(1)+3*x(2); 4*x(1)], [1; -2]);
```

### `ikine_dls(fk, target, q0 [, damping, tol, maxit, jac_step])`
Damped least-squares (Levenberg–Marquardt) inverse kinematics.
`fk(q)` may return a position (`3×1`), pose features (`6×1` / length-16 flat
`4×4`), or a `4×4` matrix (auto: length-3 target → translation only; length-6
→ `[p; rotvec(R)]` vs identity). Defaults: `damping=0.05`, `tol=1e-8`,
`maxit=100`, `jac_step=1e-6`. Multi-output form `[q, converged, iters]`.
```
fk = @(q) fkine_dh(dh, q);
[q, ok, it] = ikine_dls(fk, [1.2; 0.9; 0], [0.3; 0.4]);
```

---

## ML / Activation Functions

### `softmax(v)` / `softmax(M)` / `softmax(M, dim)`
Numerically-stable softmax over the real parts of the input. Each output slice sums to 1.0. Subtracts the per-slice maximum before exponentiating to prevent overflow.

**Vector form:**
```
p = softmax([1.0, 2.0, 3.0, 4.0])    # → [0.032, 0.087, 0.237, 0.644]
sum(p)                                 # → 1.0
```

**Matrix form** — softmax each row (`dim=2`, default) or each column (`dim=1`) independently. Per-row default matches the ML/transformer convention where rows are tokens and columns are categories — intentionally diverges from `sum`/`mean`/`std` which default to `dim=1`, mirroring `layernorm`.
```
P = softmax([1, 2; 3, 4])             # per-row (default), each row sums to 1
P = softmax(S, 2)                     # explicit per-row
P = softmax(S, 1)                     # per-column, each column sums to 1
```
- Replaces the manual `for t = 1:T; A(t) = softmax(S(t, :)); end` attention idiom.
- 1-D-shaped matrices (1×N or N×1) are flattened regardless of `dim`.
- Single scalar input returns `1.0`.
- `exp` is rustlab's own (table driven, within one ulp of the correctly rounded value, no fused multiply-add), so results are the same bits on every platform. Since 0.3.97 they can differ from the platform `exp` in the last bit (about 0.1% of terms against glibc); each probability stays within 1e-15 relative of the earlier result (measured worst 4e-16). The max and each sum are unchanged: same values, same summation order. `NaN` in a slice makes that slice `NaN`; `-Inf` entries get probability 0.
- Monotone: larger input values produce larger output probabilities.

### `relu(x)`
Rectified linear unit: `max(0, x)`, element-wise.
```
relu(3.5)                              # → 3.5
relu(-2.0)                             # → 0.0
relu([-3.0, -1.0, 0.0, 2.0, 5.0])     # → [0, 0, 0, 2, 5]
relu(M)                                # element-wise over a matrix
```
- Accepts scalar, vector, or matrix.
- Clamps negative values to zero; positive values pass through unchanged.

### `gelu(x)`
Gaussian error linear unit, element-wise. Uses the standard tanh approximation:
`GELU(x) = 0.5 · x · (1 + tanh(√(2/π) · (x + 0.044715 · x³)))`
```
gelu(0.0)                              # → 0.0
gelu(1.0)                              # → ~0.841
gelu([-2.0, 0.0, 2.0])                # → [~-0.045, 0.0, ~1.955]
```
- Accepts scalar, vector, or matrix.
- Allows small negative outputs near `x ≈ -0.17` — unlike ReLU.
- Approaches identity for large positive `x`; approaches zero for large negative `x`.

### `gelu_grad(x)`
Derivative of `gelu`, element-wise, for the same tanh approximation. Use it to backpropagate through a `gelu` layer.

With `u = √(2/π) · (x + 0.044715 · x³)`:
`GELU'(x) = 0.5 · (1 + tanh u) + 0.5 · x · (1 − tanh² u) · √(2/π) · (1 + 3 · 0.044715 · x²)`
```
gelu_grad(0.0)                         # → 0.5
gelu_grad([-3.0, 0.0, 3.0])            # → [~-0.012, 0.5, ~1.012]
dpre = dhid .* gelu_grad(pre);         # backprop through hid = gelu(pre)
```
- Accepts scalar, vector, or matrix.
- Matches the derivative of `gelu` to rounding, so a finite-difference check of `gelu` agrees with it.

### `layernorm(v)` / `layernorm(v, eps)` / `layernorm(M[, dim[, eps]])`
Layer normalisation: subtracts the mean and divides by the population standard deviation.
`y = (x − mean(x)) / sqrt(var(x) + eps)`
```
y = layernorm([1.0, 2.0, 3.0, 4.0, 5.0])   # zero mean, ~unit variance
layernorm(v, 1e-8)                           # custom epsilon
Y = layernorm(M)                             # per-row by default (ML convention)
Y = layernorm(M, 1)                          # per-column
Y = layernorm(M, 2, 1e-8)                    # per-row, custom eps
```
- `eps` defaults to `1e-5` and prevents division by zero for constant inputs.
- Uses **population variance** (divides by N, not N-1).
- Output has zero mean and variance ≈ 1.0 for each normalised slice.
- Matrix form normalises each row (`dim=2`, default — ML convention where rows are samples and columns are features) or each column (`dim=1`) independently.
- 1-D-shaped matrices (1×N or N×1) are treated as vectors regardless of `dim`.
- Single scalar input returns `0.0`.

> Note: `layernorm`'s per-row default deliberately diverges from `sum`/`mean`/`std` (which default to `dim=1`). The ML/transformer convention dominates here.

### `tanh(x)` (activation context)
Hyperbolic tangent used as a classic bounded activation function. See also `tanh` in the Math section.
```
tanh([-2.0, 0.0, 2.0])   # → [~-0.964, 0.0, ~0.964]
```
- Output range (−1, 1); zero-centered, unlike sigmoid.
- Used in RNNs, LSTMs, and side-by-side activation comparisons with ReLU/GELU.

---

## Array Construction

### `zeros(n)` / `zeros(m, n)` / `zeros([m, n])`
One size is an n×n matrix. Two sizes, or a 2-element vector from `size()`, are m×n. A row is `zeros(1, n)`. A column is `zeros(n, 1)`. `zeros(1, n)` is a matrix, not a vector.
```
zeros(3)         # → 3×3 matrix of zeros
zeros(1, 4)      # → 1×4 row
zeros(2, 3)      # → 2×3 matrix of zeros
zeros(size(A))   # → zero matrix matching A's dimensions
```
`zeros(n, "int32")` (and the other integer class names) is an n×n integer array. `zeros(1, n, "int32")` is a row.

A size must be a finite non-negative integer strictly below `2^64` (a size vector is not rounded). The array is refused, before any buffer is allocated, when the element count exceeds `2^48 − 1` or the stored byte length does not fit in `isize`. `ones`, `rand`, `randn`, `randi`, and `eye` use the same rule.

### `ones(n)` / `ones(m, n)` / `ones([m, n])`
Same shapes as `zeros`. One size is n×n. A row is `ones(1, n)`.
```
ones(3)          # → 3×3 matrix of ones
ones(1, 3)       # → 1×3 row
ones(2, 3)       # → 2×3 matrix of ones
ones(size(A))    # → ones matrix matching A's dimensions
```

### `linspace(start, stop, n)`
`n` evenly spaced real values from `start` to `stop` (inclusive).
```
linspace(0.0, 1.0, 5)   # → [0.0, 0.25, 0.5, 0.75, 1.0]
```

For the degenerate single-element case, rustlab follows the Octave / MATLAB convention: `linspace(a, b, 1)` returns `[b]` (the endpoint), not `[a]`. The numpy convention is the opposite — beware when porting numpy code.

For `n = 0`, returns an empty vector.

### Size of strings, cells, structs, and empty values

`size`, `numel`, `length`, `ndims`, and `isempty` share one rule for the shape of a value, so they always agree: `numel` is the product of `size`, `isempty` is `numel == 0`, `length` is 0 when empty and otherwise the largest entry of `size`, and `ndims` is the number of entries of `size`.

| Value | `size` | MATLAB |
|---|---|---|
| `{}` | `[0, 0]` | same |
| `{"a", "b"}` | `[1, 2]` | same |
| `''` and `""` | `[0, 0]` | `''` is `[0 0]`; the string scalar `""` is `[1 1]` |
| `'hello'` and `"hello"` | `[1, 5]` | `'hello'` is `[1 5]`; `"hello"` is `[1 1]` |
| `[]`, `1:0` | `[1, 0]` | `[]` is `[0 0]`; `1:0` is `[1 0]` |
| struct, `@sin`, `@(x) x` | `[1, 1]` | same |

rustlab has one string type for both quote styles, and it behaves as a MATLAB char row vector: `s(3)` is the third character and `length("abc")` is 3. So every string is `1×N` with `N` characters (not bytes: `length("héllo")` is 5), and the empty string is `0×0` like MATLAB `''`. There is no string scalar, so `size("")` is `[0, 0]`, not MATLAB's `[1 1]`. `{...}` holds strings only and is a `1×N` cell; `{}` is `0×0`.

A zero-length numeric vector is a 1-D vector, and a vector is a row, so `[]` and `1:0` are both `1×0`. Use `zeros(0, 0)` for a `0×0` matrix.

### `len(v)` / `length(v)`
Number of elements in a vector, or characters in a string. A matrix returns its largest dimension, `max(size(M))`.

An array with any dimension of 0 has length 0, as in MATLAB (`length(X)` is 0 when `isempty(X)`, else `max(size(X))`). This holds for dense, complex, logical, integer, `Tensor3`, sparse, table, string, and cell values.
```
length(zeros(3, 7))   # → 7
length(zeros(4, 0))   # → 0, not 4
S = speye(4);
length(S(:, []))      # → 0 (4×0 sparse)
length("héllo")       # → 5 (characters)
length({})            # → 0
```

A sparse matrix returns `max(rows, cols)`, like a dense one. For scalars / complex / bool / struct / function handle / `Tensor3`, `length` returns `1` / `1` / `1` / `1` / `1` / the longest axis — matching the MATLAB convention. This means generic helpers that handle "scalar OR vector" can call `length(x)` directly without boxing the input as `length([x])`. Use `numel(x)` for total element count and `size(x)` for full shape.

### `numel(x)`
Total number of elements: the product of `size(x)`. `rows × cols` for matrices (dense or sparse), `1` for scalars, structs, and function handles, the character count for a string, and the element count for a cell. An empty sparse selection such as `S(:, [])` has `numel` 0.
```
numel("hello")   # → 5
numel({})        # → 0
```

### `isempty(x)`
True when `x` has no elements: any dimension is 0 (`numel(x) == 0`). That includes the empty string (`""` or `''`) and the empty cell `{}`. Works on dense, sparse, logical, integer, string, cell, and table values. A scalar, struct, or function handle is never empty.
```
S = speye(4);
isempty(S(:, []))   # → true  (4×0 sparse)
isempty(zeros(3, 0))  # → true
isempty(S)          # → false
isempty({})         # → true
```

### `size(x)` / `size(x, dim)` / `[r, c, ...] = size(x)`
`size(x)` returns `[rows, cols]` (`[m, n, p]` for a `Tensor3`). Vectors return `[1, n]`. See the table above for strings, cells, structs, and empty values.

`size(x, dim)` returns one dimension. A `dim` past the last dimension returns 1 (`size(zeros(2, 3), 3)` is 1). `dim` must be a positive integer.

With several outputs, each output is one dimension. Fewer outputs than dimensions: the last output is the product of the remaining dimensions. More outputs: the extra ones are 1.
```
[r, c] = size(zeros(2, 3))          # r = 2, c = 3
[r, c, p] = size(zeros(2, 3))       # p = 1
[r, c] = size(zeros3(2, 3, 4))      # r = 2, c = 12
[r, c] = size("")                   # r = 0, c = 0
size({})                            # → [0, 0]
size("hello")                       # → [1, 5]
```

### `ndims(x)`
Number of dimensions: `2` for scalars, vectors, matrices, strings, cells, structs, and function handles (MATLAB: everything is at least 2-D), `3` for `Tensor3` values.

### `logspace(a, b, n)`
`n` logarithmically spaced points from `10^a` to `10^b` (inclusive).
```
logspace(0, 3, 4)   # → [1, 10, 100, 1000]
logspace(-2, 2, 5)  # → [0.01, 0.1, 1, 10, 100]
```
Useful for frequency vectors in Bode plots and log-scale analysis.

---

## Integer Types

Tagged-width integers: `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`. A cast rounds half away from zero and saturates by default. Pass `"wrap"` for two's-complement wrap. Same-class arithmetic stays in that class (and saturates). Different integer classes are an error — cast one side. An integer plus a double is a double. Other builtins widen an integer to double (`sqrt(int32(16))` is `4`).

```
int8(200)            % 127   saturates
int8(2.5)            % 3     round half away from zero
int8(200, "wrap")    % -56
uint8(-5)            % 0
class(int32(5))      % "int32"
cast(3.7, "int16")   % 4, as int16
intmax("int8")       % 127
intmin("int8")       % -128
isinteger(int8(3))   % true
isinteger(3)         % false — a double is not an integer class
isa(int32(1), "integer")  % true
double(int16(1000))  % 1000.0
```

`intmax` and `intmin` default to `int32` when called with no argument. `cast` accepts any integer class name or `"double"`. `isa` also accepts the categories `"numeric"`, `"integer"`, and `"float"`.

`0xFF`, `0b1010`, and `0o17` are unsigned integer literals in the smallest class that fits (`0xFF` is `uint8`).

`zeros(n, "int32")` and `ones(n, "int32")` build an integer array. The class name is any of the eight integer classes.

---

## Random Numbers

### `rand()` / `rand(n)` / `rand(m, n)`
Samples drawn uniformly from `[0, 1)`.
- `rand()` — single scalar.
- `rand(n)` — n×n matrix.
- `rand(m, n)` — m×n matrix. A row of n samples is `rand(1, n)`.
```
u  = rand()         # one scalar in [0, 1)
v  = rand(1, 512)   # 1×512 row
M  = rand(8)        # 8×8 matrix
```

### `randn()` / `randn(n)` / `randn(m, n)`
Samples from the standard normal distribution (μ=0, σ=1).
- `randn()` — single scalar.
- `randn(n)` — n×n matrix.
- `randn(m, n)` — m×n matrix. A row of n samples is `randn(1, n)`.
```
z     = randn()                  # one scalar from N(0, 1)
noise = randn(1, 1024) * 0.1     # 1×1024 noise row
W     = randn(64, 128)           # weight matrix for a linear layer
W     = randn(128, 64) * 0.02    # Xavier-style small-weight init
```
All values are real (zero imaginary part).

### `randi(imax)` / `randi(imax, n)` / `randi(imax, m, n)` / `randi([lo, hi], n)`
Random integers. One size is n×n. Two sizes are m×n. A row is `randi(imax, 1, n)`.
```
randi(6)            # single integer in [1, 6]  — one die roll
randi(6, 1, 100)    # 1×100 row of integers in [1, 6]
randi(6, 4)         # 4×4 matrix
randi([0, 1], 1, 8) # 8 random bits
randi([-5, 5], 1, 50)  # 50 integers in [-5, 5]
```

### `seed(N)` / `seed()`

Set the shared RNG seed for `rand`, `randn`, `randi`, `sprand`, etc.

Every process (REPL, `rustlab run`, notebooks) starts in a **fixed
default state**: seed `0`, matching MATLAB's `rng('default')` semantics.
`seed(N)` / `rng(N)` re-seeds with a deterministic 64-bit value.
`seed()` (no argument) re-randomizes from system entropy (same as
`rng("shuffle")`).

```
% startup stream == seed(0) stream — no entropy at process start
a = rand()
seed(0)
b = rand()            % a == b

seed(42)              % pin a reproducible stream
x = randn(1, 100)
seed()                % entropy reseed — non-deterministic from here
```

The seed is process-global; calling it from one script affects every subsequent random call until the next `seed()`.

**Generator note.** rustlab uses `rand::rngs::StdRng` (ChaCha12 in
rand 0.8), **not** MATLAB's MT19937. Sequences are reproducible across
rustlab runs with the same seed, but they are **not** bit-identical to
MATLAB. Bit-exact MATLAB sequences would require switching to MT19937
(a new dependency; out of scope here). `rng()` still reports
`Type = "twister"` for MATLAB-shaped struct compatibility.

### `rng(seed)` / `rng("shuffle")` / `rng("default")` / `s = rng()`

Same generator as `seed`. `rng(seed)` restarts that stream.
`rng("shuffle")` draws a new seed from the operating system (same as
`seed()`). `rng("default")` and `rng("twister")` reset to seed `0` —
the same fixed startup state. The only generator name accepted as a
second argument is `"twister"`.

`s = rng()` returns a struct with `Type = "twister"` and `Seed`. `rng(s)` starts again at that seed. It does not resume a stream that has already been drawn from: the generator has no saved position. After `rng("shuffle")`, `Seed` is `NaN`, and `rng(s)` shuffles again.
```
rng(1)
a = rand()
rng(1)
b = rand()    % a == b

rng("default")
c = rand()    % matches a fresh process's first draw
```

---

## FFT

### `fft(v)` / `fft(v, n)`
Forward DFT. **Length-preserving**: the output has exactly `length(v)` bins, so a frequency axis built from the input length is always correct. Power-of-two lengths use the Cooley-Tukey radix-2 fast path; every other length uses the Bluestein (chirp-z) transform — same O(n log n) scaling, a modest constant factor slower.

The optional second argument zero-pads or **truncates** the input to exactly `n` samples before transforming (any positive integer).

```
X = fft(x)                        # len(X) == len(x), always
f = fftfreq(length(X), fs)        # matching frequency axis
X = fft(x, 1024)                  # explicit 1024-bin transform (pad or truncate)
```

> **Changed behavior:** `fft(v)` previously zero-padded to the next power
> of two, so `length(fft(v))` could exceed `length(v)` and frequency axes
> built from `length(v)` were silently wrong. It is now length-preserving;
> request padding explicitly with `fft(v, n)`. `ifft` now accepts any
> length. See the CHANGELOG for migration notes.

### `ifft(X)` / `ifft(X, n)`
Inverse DFT with 1/n scaling. Accepts **any** input length and returns exactly that many samples; `ifft(fft(x))` is an exact-length round trip. The optional `n` pads or truncates before inverting.
```
x_rec = real(ifft(X))   # round-trip reconstruction, len(x_rec) == len(X)
```

### `fftshift(X)`
Rearranges FFT output so the DC component (bin 0) moves to the center. Negative frequencies appear on the left.
```
Xs = fftshift(X)   # [A B] → [B A]
```

### `fftfreq(n, sample_rate)`
Frequency bin values in Hz for an n-point FFT.
- Bins `0..n/2` → positive frequencies `0` to `sr/2 − sr/n`
- Bins `n/2..n` → negative frequencies `−sr/2` to `−sr/n`
```
freqs = fftfreq(256, 8000.0)   # 256-point FFT at 8 kHz
```

### `spectrum(X, sample_rate)`
The recommended way to display FFT results with a correct Hz axis.

Applies `fftshift` to the spectrum and pairs it with the DC-centered frequency axis, returning a **2×n matrix** that plugs directly into `plotdb`:
- Row 1: frequency axis in Hz (DC = 0, negative on left, positive on right)
- Row 2: complex spectrum (DC centered)

```
X = fft(x)
H = spectrum(X, sr)
plotdb(H, "Magnitude Spectrum")
savefig("spectrum.svg")
```

This is the standard workflow for viewing FFT output with a proper frequency axis. Internally it is equivalent to:
```
# What spectrum() does for you:
Xs    = fftshift(X)
freqs = fftshift(fftfreq(len(X), sr))
# (pairs them into a matrix for plotdb)
```

### `pwelch(x, fs)` — Welch's PSD estimator

Estimates the power spectral density by averaging periodograms over
overlapping windowed segments. The standard upgrade from a single
periodogram: trades frequency resolution for variance reduction so
spectral lines are easier to read above the noise floor.

```
[Pxx, f] = pwelch(x, fs)                          % defaults
[Pxx, f] = pwelch(x, fs, window)                  % named window or vector
[Pxx, f] = pwelch(x, fs, window, noverlap)
[Pxx, f] = pwelch(x, fs, window, noverlap, nfft)
[Pxx, f] = pwelch(x, fs, window, noverlap, nfft, sided)
pwelch(x, fs)                                     % auto-plots dB PSD
```

**Defaults** (match MATLAB `pwelch`):
- **Window:** Hamming of length `floor(2·length(x)/9)` (8 segments at 50% overlap).
- **`noverlap`:** half the window length.
- **`nfft`:** equal to the window length; rounded up internally to the next power of two.
- **`sided`:** `"auto"` — `"onesided"` for real input, `"twosided"` for complex.
- **No detrending.** Pass `pwelch(x - mean(x), fs)` if you want zero-mean
  segments. (scipy's `welch` defaults to detrending; we match MATLAB's
  no-detrend convention.)

The `window` argument can be:
- A **string name**: `"hann"`, `"hamming"`, `"blackman"`, `"rect"`, `"kaiser"`. Segment length comes from the default formula.
- An **integer length** `N`: Hamming window of length `N` (MATLAB convention).
- A **real coefficient vector**: used directly; its length is the segment length.

Bare calls auto-plot `10·log10(Pxx)` vs frequency (matches `bode` /
`nyquist`). To capture without plotting, use the multi-return form
and discard the plot context — the rendering is a terminal-only
no-op when running headless.

```
% Two-tone signal: pwelch will show two clean peaks
fs = 1000; n = 4096;
t = (0:(n-1)) / fs;
x = sin(2*pi*100*t) + 0.5*sin(2*pi*250*t) + 0.01*randn(1, n);
[Pxx, f] = pwelch(x, fs);
```

### `stft(x, fs)` — Short-Time Fourier Transform

Computes a per-segment FFT and stacks the spectra as columns of a
complex matrix. Pairs with `spectrogram` for time-frequency
visualisation.

```
[S, f, t] = stft(x, fs)                          % defaults
[S, f, t] = stft(x, fs, window)
[S, f, t] = stft(x, fs, window, noverlap)
[S, f, t] = stft(x, fs, window, noverlap, nfft)
[S, f, t] = stft(x, fs, window, noverlap, nfft, sided)
stft(x, fs)                                      % bare call also auto-renders
```

**Defaults** (match MATLAB `stft`):
- **Window:** Hann of length **128**.
- **`noverlap`:** half the window length.
- **`nfft`:** equal to the window length; rounded up internally to the next power of two.
- **`sided`:** `"auto"` (one-sided for real input, two-sided for complex).

`S` has rows indexed by frequency bin (low at row 1) and columns
indexed by time frame (early at col 1). `f` is in Hz; `t` is the
segment-centre time in seconds.

### `spectrogram(x, fs)` — heatmap of `20·log10(|STFT|)`

Plot-only wrapper around `stft`. Pushes a `viridis` heatmap onto the
current subplot with an 80 dB dynamic-range floor and the physics
convention y-axis (frequency increases upward).

```
spectrogram(x, fs)
spectrogram(x, fs, window, noverlap, nfft)
```

No data is returned — for the underlying matrices use
`[S, f, t] = stft(...)`. Internally calls `stft`, then the shared
`db_clip` helper (20·log10 then clip at `max − 80 dB`), then `imagesc`
with `axis("xy")`.

```
% Linear chirp from 100 Hz to 5 kHz, visualised as a diagonal ramp
fs = 10000; n = 20000;
t = (0:(n-1)) / fs;
x = sin(2*pi*(100*t + 0.5*4900*t.*t / 2));
spectrogram(x, fs);
```

### `waterfall(x, fs)` — frequency waterfall

Same arguments as `stft`. Returns the magnitude spectrogram in dB, transposed and time-reversed so row 1 is the newest segment and column 1 is DC.

```
[W, f, t] = waterfall(x, fs)
[W, f, t] = waterfall(x, fs, window, noverlap, nfft, sided)
W(1, :)    % most recent spectrum
```

`W` is real, `n_time × n_freqs`. `t` lines up with the rows and decreases (latest segment first). The live two-panel view is `waterfall_stream`, below.

### `cwt(x, fs)` — Continuous Wavelet Transform (Morlet)

Convolves the signal with scaled, shifted copies of the analytic
Morlet wavelet (ω₀ = 6) to produce a `n_scales × length(x)` complex
time-frequency matrix. Compared to the STFT, the CWT trades off time
and frequency resolution *per row*: short scales (high frequencies)
get fine time resolution at the cost of frequency resolution, and
long scales (low frequencies) get the opposite — the classic
"adaptive resolution" feature of wavelets.

```
[W, freqs, t] = cwt(x, fs)                              % 64 log-spaced scales
[W, freqs, t] = cwt(x, fs, "morlet")
[W, freqs, t] = cwt(x, fs, "morlet", n_scales)          % integer
[W, freqs, t] = cwt(x, fs, "morlet", scales_vector)     % explicit (real, > 0)
cwt(x, fs)                                              % bare -> scalogram render
```

**Defaults:**
- **Family:** Morlet only (decision 1 of `dev/plans/time_frequency.md`).
- **Scale grid:** 64 log-spaced scales from 2 samples (high freq) to
  `length(x) / 4` samples (low freq).
- **Edge effects:** the signal is zero-padded by `4·max_scale` samples
  on each side before the forward FFT to suppress circular-convolution
  wrap. Edges of the output may still show mild CWT artefacts — users
  needing a strict cone-of-influence mask can post-process.

Each scale `s` corresponds to a centre frequency `f = ω₀·fs/(2π·s)`.

### `scalogram(x, fs)` — heatmap of `20·log10(|CWT|)`

Plot-only wrapper around `cwt`. Same `imagesc` + `viridis` + 80 dB clip
+ `axis("xy")` pipeline as `spectrogram`. Because the default scales
are log-spaced, the row-index y-axis is effectively a logarithmic
frequency axis: high frequencies at the top, low at the bottom.

```
scalogram(x, fs)
scalogram(x, fs, "morlet", 128)
```

For visualising non-stationary signals with a wide frequency range,
the scalogram's adaptive resolution often reads more cleanly than a
fixed-window spectrogram. See `examples/notebooks/time_frequency.md`
for a side-by-side comparison.

### Streaming time-frequency

Frame-by-frame counterparts to `pwelch`, `stft`, `waterfall`, and `cwt`. They mirror
the `state_init` / `filter_stream` pattern: a single `state` handle
holds the ring buffer plus any running accumulator, threaded through
each call. Pair with `plot_update_heatmap` (below) and `figure_live`
to drive realtime spectrogram displays from `audio_in` or any other
frame source.

```
% pwelch — cumulative running PSD (default) or EMA via 5th arg
state = pwelch_stream_init(fs, window, noverlap, nfft)
state = pwelch_stream_init(fs, window, noverlap, nfft, ema_alpha)
[Pxx, state] = pwelch_stream(frame, state)

% stft — emits 0+ new spectrogram columns per frame
state = stft_stream_init(fs, window, noverlap, nfft [, sided])
[S_cols, state] = stft_stream(frame, state)

% cwt — sliding-window CWT over the latest n_samples
state = cwt_stream_init(fs, n_samples)
state = cwt_stream_init(fs, n_samples, n_scales | scales_vector)
[W, state] = cwt_stream(frame, state)

% waterfall — line spectrum on top, downward heatmap below
state = waterfall_stream_init(fs, window, noverlap, nfft, time_history)
state = waterfall_stream_init(fs, window, noverlap, nfft, time_history, vmin_db, vmax_db, colormap, smooth_frames, update_every)
fig = figure_live(2, 1)
[fig, state] = waterfall_stream(samples, fig, state)
```

`waterfall_stream_init` is one-sided. `time_history` is seconds of scroll-back. Defaults: `vmin_db = -100`, `vmax_db = 0`, colormap `"viridis"`, `smooth_frames = 1`, `update_every = 4`. `fig` must be `figure_live(2, 1)`. Panel 1 is the spectrum (averaged over `smooth_frames`); panel 2 is the heatmap with the newest row at the top. Labels are set on the first redraw.

**Returned `state` is the same `Arc<Mutex<...>>` handle that was passed
in** — re-binding it is script-language sugar, not a copy. State
mutates in place across calls, mirroring `filter_stream`.

**Warmup contract:** until enough samples have arrived for the first
complete segment / full sliding window, the stream functions return
empty matrices/vectors. Check `size(S_cols, 2) == 0` (stft) or
`length(Pxx) == 0` (pwelch) before consuming the output.

For the live spectrogram heatmap driver itself, see
`plot_update_heatmap` in the Live Plotting section.

---

## DSP — FIR Filters (manual tap count)

All FIR design functions return a complex coefficient vector.

### `fir_lowpass(taps, cutoff_hz, sample_rate, window)`
Windowed-sinc lowpass filter.
```
h = fir_lowpass(64, 1000.0, 44100.0, "hann")
```

### `fir_highpass(taps, cutoff_hz, sample_rate, window)`
Windowed-sinc highpass filter (spectral inversion of lowpass).
```
h = fir_highpass(64, 3000.0, 44100.0, "hamming")
```

### `fir_bandpass(taps, low_hz, high_hz, sample_rate, window)`
Windowed-sinc bandpass filter (difference of two lowpass filters).
```
h = fir_bandpass(128, 500.0, 2000.0, 44100.0, "blackman")
```

**Window names:** `"rectangular"`, `"hann"`, `"hamming"`, `"blackman"`, `"kaiser"`

Approximate stopband attenuation by window:

| Window | Stopband attenuation |
|--------|----------------------|
| Rectangular | ~21 dB |
| Hann | ~44 dB |
| Hamming | ~41 dB |
| Blackman | ~74 dB |
| Kaiser (auto β) | user-specified |

### `convolve(x, h)`
Linear convolution. Output length = `len(x) + len(h) − 1`. Real inputs give a real result, as MATLAB `conv` does.
```
y = convolve(signal, h)
```

### `xcorr(x)` / `xcorr(x, y [, maxlag] [, scale])` / `xcov(...)`
Cross-correlation, with the zero lag in the middle. `xcov` subtracts the mean of each signal and then calls the same sums, so a constant input is all zeros.

Positive lag `m` is `sum_n x(n+m) conj(y(n))`. `lags` runs from `-maxlag` to `+maxlag`. When `maxlag` is omitted, `N` is the longer length and the result has length `2N−1`. The shorter input is treated as zero-padded at the end. `[r, lags] = xcorr(...)` returns that lag axis in the same orientation as `r`. A `maxlag` whose result length `2·maxlag+1` overflows or exceeds the array cap is an error (`exceeds the maximum possible variable size`), not a panic.

`scale` is `"none"` (raw sums, the default), `"biased"` (divide by `N`), `"unbiased"` (divide by `N−|m|`; a non-positive denominator is `NaN`), or `"normalized"` / `"coeff"` (divide by `sqrt` of the two zero-lag energies, so an autocorrelation is 1 at lag 0). A matrix with several columns accepts only `"none"`; the other scales are the two-sequence forms.

A vector stays a row. An n×1 matrix returns an `(2N−1)×1` column. A matrix with several columns is one signal per column. The result has one column per pair: column `(i−1)·n+j` is the correlation of column `i` with column `j`. An empty input does not error: `xcorr([])` is an empty row, and `xcorr` of a `0×N` matrix is `0×N²`.
```
r = xcorr([1, 2, 3, 4])          # [4, 11, 20, 30, 20, 11, 4]
[r, lags] = xcorr([1, 2, 3, 4])  # lags = -3:3, zero lag at r(4)
c = xcorr([1; 2; 3; 4])          # 7×1 column
z = xcov([5, 5, 5, 5])           # zeros
```

### `upfirdn(x, h, p, q)`
Upsample by `p`, apply FIR filter `h`, then downsample by `q` — all in one pass using
a polyphase decomposition. The filter is split into `p` subfilters so each output sample
costs only `⌈len(h)/p⌉` multiply-adds instead of `len(h)`.

**Signature:** `upfirdn(x, h, p, q)`

| Argument | Type | Description |
|---|---|---|
| `x` | vector | Input signal (complex or real) |
| `h` | vector | Real FIR filter coefficients |
| `p` | scalar | Upsample factor (≥ 1) |
| `q` | scalar | Downsample factor (≥ 1) |

**Output length:** `floor(((len(x) − 1)·p + len(h) − 1) / q) + 1`

| `p` | `q` | Use case | Filter cutoff |
|-----|-----|----------|---------------|
| 1   | 1   | FIR filtering (equivalent to `convolve`) | any |
| >1  | 1   | Interpolation — increase sample rate by `p` | `sr / (2·p)` |
| 1   | >1  | Decimation — reduce sample rate by `q` | `sr / (2·q)` |
| >1  | >1  | Rational rate conversion `p/q` | `sr / (2·max(p,q))` |

**Interpolation by 4:**
```
sr = 44100.0
h  = fir_lowpass(128, sr / 8.0, sr, "hann")   # cutoff at sr/2/4
y  = upfirdn(x, h, 4, 1)
# len(y) = (len(x)-1)*4 + 128
```

**Decimation by 3:**
```
sr = 48000.0
h  = fir_lowpass(128, sr / 6.0, sr, "hann")   # cutoff at sr/2/3
y  = upfirdn(x, h, 1, 3)
# len(y) ≈ len(x) / 3
```

**Rational sample-rate conversion 3/2:**
```
sr     = 44100.0
cutoff = sr / 2.0 / 3.0                        # governed by the larger factor
h      = fir_lowpass(128, cutoff, sr, "hann")
y      = upfirdn(x, h, 3, 2)
# len(y) ≈ len(x) * 3/2
```

See `examples/dsp/upfirdn.rlab` for a runnable demonstration of all three cases.

### `window(name, n)`
Generate a standalone window function vector of length `n`.
```
w = window("hann", 64)
```

---

## DSP — Kaiser FIR (automatic tap count)

Kaiser filters automatically compute the window shape parameter β and the required tap count from the desired stopband attenuation and transition bandwidth — no manual tap count needed.

### `fir_lowpass_kaiser(cutoff_hz, trans_bw_hz, stopband_attn_db, sample_rate)`
```
h = fir_lowpass_kaiser(1000.0, 200.0, 60.0, 8000.0)
```
For 60 dB attenuation and 200 Hz transition width at 8 kHz: β ≈ 5.65, ~185 taps.

### `fir_highpass_kaiser(cutoff_hz, trans_bw_hz, stopband_attn_db, sample_rate)`
```
h = fir_highpass_kaiser(3000.0, 200.0, 60.0, 8000.0)
```

### `fir_bandpass_kaiser(low_hz, high_hz, trans_bw_hz, stopband_attn_db, sample_rate)`
```
h = fir_bandpass_kaiser(1000.0, 2500.0, 200.0, 60.0, 8000.0)
```

### `fir_notch(center_hz, bandwidth_hz, sample_rate, num_taps, window)`
Notch filter via spectral inversion of a bandpass. Rejects a narrow band around `center_hz`.
```
h = fir_notch(1000.0, 200.0, 8000.0, 65, "hann")
```

**Kaiser design guidelines:**

| Attenuation | β | Typical use |
|-------------|---|-------------|
| 40 dB | 3.40 | General audio |
| 60 dB | 5.65 | Most signal processing |
| 80 dB | 7.86 | High-fidelity |
| 100 dB | 10.06 | Demanding applications |

### `freqz(h, n_points, sample_rate)`
Complex frequency response at `n_points` frequencies on `[0, Nyquist)`:
`f_k = k · sample_rate / (2 · n_points)` for `k = 0 .. n_points-1`. Nyquist
itself is not a sample. The spacing does not change when `2 · n_points` is
not a power of two, and a filter longer than `2 · n_points` is not wrapped.
Returns a **2×n matrix**:
- Row 1: frequency axis in Hz
- Row 2: complex H(f)

```
Hz = freqz(h, 512, 44100.0)
plotdb(Hz, "Frequency Response")
savefig("response.svg")
```

---

## Fixed-Point Quantization

Fixed-point simulation for FPGA/ASIC bitwidth studies. Operations compute at full float precision internally, then quantize the output to the specified Q format — matching real hardware behaviour exactly.

### `qfmt(word_bits, frac_bits [, round_mode [, overflow_mode]])`

Creates a Q-format specification. All quantization and arithmetic functions accept a `qfmt` spec as their format argument.

| Parameter | Values | Default |
|-----------|--------|---------|
| `word_bits` | 2–32 | required |
| `frac_bits` | 0 to word_bits−1 | required |
| `round_mode` | `"floor"` `"ceil"` `"zero"` `"round"` `"round_even"` | `"floor"` |
| `overflow_mode` | `"saturate"` `"wrap"` | `"saturate"` |

`"floor"` (truncate toward −∞) is the hardware default — it is free in RTL (just drop the LSBs). `"round_even"` (convergent/banker's) minimises bias in long filter chains.

```
fmt = qfmt(16, 15)                            # Q0.15, floor, saturate
fmt = qfmt(16, 15, "round_even", "saturate")  # same with convergent rounding
fmt = qfmt(8,  7,  "floor",      "wrap")      # 8-bit, wrap on overflow
```

In the REPL, a `qfmt` value displays its full spec:
```
QFmt<16-bit Q0.15, round=round_even, overflow=saturate>
```

### `quantize(x, fmt)`

Snap every element to the nearest representable value in `fmt`. Works on scalars, complex, vectors, and matrices. Real and imaginary parts are quantized independently. Returns the same type as the input — compatible with all existing math, FFT, plot, and save functions.

```
fmt = qfmt(16, 15, "round_even", "saturate")
xq  = quantize(x, fmt)
hq  = quantize(h, fmt)
noise = x - real(xq)    # quantization noise vector
```

### `qadd(a, b, fmt)`

Element-wise add, result quantized to `fmt`. Both inputs must be real scalars or real vectors of equal length.

```
y = qadd(xq, dc_offset, fmt)
```

### `qmul(a, b, fmt)`

Element-wise multiply, result quantized to `fmt`. The full Q-product is computed internally (no intermediate truncation).

```
scaled = qmul(xq, gain, fmt)
```

### `qconv(x, h, fmt)`

Fixed-point FIR convolution. Accumulates products at full precision (equivalent to a wide hardware accumulator), then quantizes each output sample to `fmt`. Output length = `len(x) + len(h) − 1`.

```
y = qconv(xq, hq, fmt_out)
```

### `snr(x_ref, x_quantized)`

Signal-to-noise ratio in dB between a float reference and a quantized signal. Both must be real vectors of equal length.

```
SNR = 10 · log₁₀(signal_power / noise_power)
```

Returns `+Inf` when signals are identical, `-Inf` when the reference is all-zeros.

```
db = snr(y_ref, y_quantized)
```

### Bitwidth study example

```
h = firpm(63, [0.0, 0.20, 0.30, 1.0], [1.0, 1.0, 0.0, 0.0])
# Scale randn to stay inside the Q1.14 range (±2); unscaled N(0,1) saturates
# ~5 % of samples, which swamps the coefficient-quantization noise floor.
x = randn(1, 1024) * 0.3
y_ref = real(convolve(x, real(h)))

fmt_data = qfmt(16, 14, "round_even", "saturate")
xq = quantize(x, fmt_data)

fmt8  = qfmt(8,  7,  "round_even", "saturate")
fmt16 = qfmt(16, 15, "round_even", "saturate")

y8  = qconv(xq, real(quantize(h, fmt8)),  fmt_data)
y16 = qconv(xq, real(quantize(h, fmt16)), fmt_data)

print(snr(y_ref, y8))   # ~30 dB  (8-bit coeff)
print(snr(y_ref, y16))  # ~74 dB  (16-bit coeff)
```

---

## DSP — Parks-McClellan optimal FIR

`firpm` designs optimal equiripple FIR filters using the Remez exchange algorithm (). It minimises the maximum weighted error across all specified bands simultaneously, producing the minimum-ripple design for a given tap count.

### `firpm(n_taps, bands, desired)`
### `firpm(n_taps, bands, desired, weights)`

| Parameter | Type | Description |
|-----------|------|-------------|
| `n_taps` | integer | Number of filter taps (forced odd — Type I symmetric) |
| `bands` | vector | Frequency band edges, normalized to [0, 1] where 1 = Nyquist |
| `desired` | vector | Target amplitude at each band edge (piecewise-linear, same length as `bands`) |
| `weights` | vector | Optional — one weight per band pair (default: all 1.0) |

Band edges come in pairs: `[f_low1, f_high1, f_low2, f_high2, ...]`. The gaps between pairs are transition bands (don't-care regions).

**Low-pass (0 to 0.20 Nyquist pass, 0.30 Nyquist+ stop):**
```
h = firpm(63, [0.0, 0.20, 0.30, 1.0], [1.0, 1.0, 0.0, 0.0])
```

**Band-pass (pass 0.30 to 0.50 Nyquist):**
```
h = firpm(79, [0.0, 0.25, 0.30, 0.50, 0.55, 1.0],
              [0.0, 0.0,  1.0,  1.0,  0.0,  0.0])
```

**Weighted — enforce 10x tighter stopband than passband:**
```
h = firpm(51, [0.0, 0.25, 0.35, 1.0],
              [1.0, 1.0,  0.0,  0.0],
              [1.0, 10.0])
```

**Compared to Kaiser:**
- Kaiser automatically determines tap count from attenuation and transition width.
- `firpm` gives the optimal (fewest-ripple) filter for a fixed tap count, often requiring fewer taps than Kaiser for the same spec.

### `firpmq(n_taps, bands, desired [, weights [, bits [, n_iter]]])`

Integer-coefficient Parks-McClellan. Designs an optimal equiripple FIR like `firpm`, then iteratively requantizes the coefficients to `bits`-bit integers (default 16) over `n_iter` rounds (default 8).

```
h = firpmq(63, [0.0, 0.20, 0.30, 1.0], [1.0, 1.0, 0.0, 0.0])
h = firpmq(63, [0.0, 0.20, 0.30, 1.0], [1.0, 1.0, 0.0, 0.0], [1, 10], 12, 16)
```

- Returns integer taps (stored as complex with zero imaginary part).
- For unit-gain passband in frequency response, normalize: `freqz(h / sum(h), ...)`.
- Useful for FPGA/ASIC implementations where coefficients must fit in fixed-width registers.

---

## DSP — IIR Filters

### `butterworth_lowpass(order, cutoff_hz, sample_rate)`
Butterworth IIR lowpass. The −3 dB point is at `cutoff_hz`.
```
b = butterworth_lowpass(4, 1000.0, 44100.0)          # numerator only
[b, a] = butterworth_lowpass(4, 1000.0, 44100.0)     # numerator and monic denominator
y = filter(b, a, x)
```

### `butterworth_highpass(order, cutoff_hz, sample_rate)`
Butterworth IIR highpass. Same one-output / two-output split.
```
[b, a] = butterworth_highpass(4, 3000.0, 44100.0)
```

One output is still just the numerator, which is not a usable IIR by itself.
`filter` and `filtfilt` need both `b` and `a`.

---

## DSP — Channel Coding (convolutional codes)

MATLAB's `poly2trellis` / `vitdec` pair. The decoder is compiled Rust: a
rate-1/2, K = 7 code decodes 1,000,000 bits in about 0.1 s.

### `t = poly2trellis(K, codegen [, feedback])`
Trellis of a convolutional encoder, as a struct with MATLAB's fields:
`numInputSymbols` (2^k), `numOutputSymbols` (2^n), `numStates`,
`nextStates` and `outputs` (`numStates × numInputSymbols`; row = current
state, column = input symbol; `outputs` is written in octal, as in MATLAB).

- `K` — constraint length, or one per input (`1×k`).
- `codegen` — octal generators: a vector for one input, else `k×n` (row
  `i` = input `i`). The leftmost bit of each generator taps the current
  input; a generator must fit in `K(i)` bits.
- `feedback` — optional octal feedback polynomial per input (recursive,
  e.g. systematic codes): the bit shifted into the register is
  `u ⊕ parity(feedback & register)`, and the generators see it in place of `u`.

The state is the register contents with the newest bit most significant.
With several inputs, input 1 is the most significant bit of the input
symbol and the last input's register holds the high bits of the state. The
tables match GNU Octave's `poly2trellis` entry for entry.
```
t = poly2trellis(7, [171 133]);            % 64 states, rate 1/2
t.nextStates(1, :)                          % [0 32]
r = poly2trellis(5, [37 33], 37);          % recursive systematic
w = poly2trellis([5 4], [23 35 0; 0 5 13]);% rate 2/3, 128 states
```

### `istrellis(t)`
`true` when `t` is a valid trellis struct (sizes, powers of two, states
and output symbols in range).

### `vitdec(code, trellis, tblen, opmode, dectype [, nsdec])`
Viterbi decoding. `code` is a row or column vector with `n` values per
trellis step (output 1 first); the result has `k` bits per step (input 1
first), the same length in steps, and the orientation of `code`.

- `dectype`:
  - `"hard"` — `code` is 0/1 bits; Hamming distance.
  - `"soft"` — integers `0 … 2^nsdec − 1`, 0 the most confident 0 and
    `2^nsdec − 1` the most confident 1 (`nsdec` from 1 to 16 is required).
    Level `v` costs `v` against a 0 and `2^nsdec − 1 − v` against a 1.
  - `"unquant"` — real values, `+1` for a 0 bit and `−1` for a 1 bit;
    0 adds nothing (an erasure, e.g. a punctured symbol). The metric is
    the correlation `Σ c·y`, which ranks paths as Euclidean distance does.
- `tblen` — traceback depth in steps. The symbol of step `t − tblen` is
  read by tracing back from the best state after step `t`. 5 to 7
  constraint lengths is the usual choice. A `tblen` of at least the number
  of steps makes one traceback over the whole block.
- `opmode`:
  - `"trunc"` — the encoder starts in state 0; the last `tblen` steps are
    traced back from the best state.
  - `"term"` — the encoder starts and ends in state 0 (tail bits); the last
    `tblen` steps are traced back from state 0.
  - `"cont"` — continuous: the output is delayed by `tblen` steps, starting
    with `tblen·k` zeros; the last `tblen` steps are not emitted.

Ties keep the lower-numbered predecessor state, and the best state is the
lowest-numbered one with the highest metric. Decisions are kept for `tblen`
steps only (bit-packed for one-input codes). Puncturing and erasure-pattern
arguments are not supported; put 0 at punctured positions with `"unquant"`.
```
t = poly2trellis(7, [171 133]);
msg = [randi([0, 1], 1, 1000), zeros(1, 6)];       % 6 tail bits
% code = 2006 code bits from an encoder; y = 1 - 2*code + noise
u = vitdec(y, t, 35, "term", "unquant");            % 1006 bits
u = vitdec(y < 0, t, 35, "term", "hard");
q = round(3.5 * (1 - y)); q = min(max(q, 0), 7);    % 3-bit levels
u = vitdec(q, t, 35, "term", "soft", 3);
d = vitdec(y, t, 35, "cont", "unquant");            % d(36:end) = msg(1:end-35)
```
See `examples/notebooks/comm/viterbi_fec.md` for a full link.

### `filter(b, a, x)`
Causal direct-form II transposed filter. `b` and `a` are real; `a` is
normalised so `a(1) = 1` (`a(1) = 0` is an error). `x` may be complex.
`a = [1]` is an FIR. Initial state is zero. For zero phase use `filtfilt`.
```
y = filter([1], [1, -0.5], [1, 0, 0, 0])   # → [1, 0.5, 0.25, 0.125]
```

### `filtfilt(b, a, x)`
Zero-phase forward-backward IIR filter. Applies the filter defined by `b` (numerator) and `a` (denominator) coefficients forward and then backward, eliminating phase distortion.
```
# FIR zero-phase filtering (a = [1])
h = fir_lowpass(64, 1000.0, 44100.0, "hann")
y = filtfilt(h, [1], x)

# IIR zero-phase filtering (requires both b and a)
y = filtfilt(b, a, x)
```
- `b` and `a` must be non-empty real vectors.
- `x` is the input signal (real parts used).
- Use `a = [1]` for FIR filters (equivalent to zero-phase convolution).
- The output has the same length as `x` with no group delay.

---

## Linear Algebra

### `trace(M)`
Sum of the main diagonal of a square matrix `M`. A non-square matrix is an error.
```
M = [1,2;3,4]
trace(M)    # → 5.0  (1 + 4)

A = [1+j,0;0,2]
trace(A)    # → complex 3+1i
```
- Returns a scalar if the imaginary part is negligible, otherwise complex.
- `trace(scalar)` returns the scalar unchanged.

### `det(M)`
Determinant of a square matrix `M`, computed via LU decomposition with partial pivoting.
```
M = [1,2;3,4]
det(M)      # → -2.0

I = eye(3)
det(I)      # → 1.0
```
- `M` must be square; non-square input is a type error.
- `det([])` (0×0) returns `1.0` by convention.
- Returns a scalar if the imaginary part is negligible, otherwise complex.
- `det(scalar)` returns the scalar unchanged.

### `outer(a, b)`
Outer (tensor) product of two vectors, returning an N×M matrix where `result[i,j] = a[i] * b[j]`.
```
outer([1,2,3], [10,20])   # → 3×2 matrix [[10,20],[20,40],[30,60]]
```
- Both arguments are coerced to vectors (scalars and column matrices accepted).
- Supports complex values.

### `kron(A, B)`
Kronecker tensor product of two matrices. For A (m×n) and B (p×q) returns an mp×nq matrix
where block `(i,j)` equals `A[i,j] * B`.
```
kron(eye(2), [1,2;3,4])   # → block-diagonal 4×4 matrix
```
- Accepts matrix, vector, or scalar for both arguments. A vector is a 1×n row, as `size` reports it; write `v'` for a column.
- `kron(row, column)` and `kron(column, row)` are outer products (n×m). A 1×n result is a vector and a 1×1 result a scalar.
- Essential for multi-qubit state space construction.

### `expm(M)`
Matrix exponential e^M via scaling-and-squaring with a [6/6] Padé approximant (Higham 2008).
```
H = [0, -j; j, 0]        # Pauli-Y (up to factor)
expm(-j * H * pi/2)       # time-evolution operator
expm(zeros(3,3))          # → eye(3)
```
- `M` must be square.
- For diagonal or real-symmetric matrices the result is exact to double precision.
- `expm(scalar)` returns `exp(scalar)`.

### `eig(A)` / `[V, D] = eig(A)` / `eig(A, B)` / output-form flag

Dense eigendecomposition (`A` square; `B` square, same size, invertible).
Hand-rolled (`rustlab_core::dense_eig`), chosen by the structure of `A`:

- **Hermitian or real symmetric** (`A == A'` exactly): tridiagonal reduction
  and the symmetric QL iteration. Eigenvalues are real and **ascending**;
  eigenvectors are orthonormal, repeated eigenvalues included.
- **Real, not symmetric:** Hessenberg reduction and the Francis double-shift
  QR iteration. Complex eigenvalues come in exact conjugate pairs; real
  eigenvalues are exactly real and have real eigenvectors.
- **Complex, not Hermitian:** Hessenberg reduction and the complex QR
  iteration.

The general cases scale and balance `A` first, so very large or very small
entries do not overflow, and eigenvectors come from the Schur form, so a
repeated eigenvalue of a diagonalisable matrix gets independent eigenvectors.
Each eigenvector has unit 2-norm; a complex one is rotated so its largest
component is real. `A` must not contain `Inf` or `NaN`.

```
v = eig([2,1;1,2])            # N×1 column of eigenvalues, ~[3; 1]
[V, D] = eig([2,1;1,2])       # V eigenvector matrix; D diagonal matrix (matlab default)
e = eig(A, B)                 # generalized: A·v = λ·B·v
[V, D] = eig(A, B)            # generalized eigenvectors and eigenvalues
```

**Output-form flag** (matlab convention) — overrides the default D shape:

```
eig(A, "vector")              # D as N×1 column vector
eig(A, "matrix")              # D as N×N diagonal matrix
[V, D] = eig(A, "vector")     # D vector even with two outputs
[V, D] = eig(A, B, "matrix")  # generalized + explicit diagonal
```

- 1-output default is the column vector; 2-output default is the diagonal matrix.
- The flag is parsed off the tail of the argument list, so it composes with
  both the standard and generalized forms.
- Hermitian input: ascending order. Otherwise eigenvalues follow the
  diagonal of the Schur form and are not sorted; sort them if order matters.
- Defective matrices (fewer independent eigenvectors than the multiplicity,
  such as `[1 1; 0 1]`) give nearly parallel columns in `V`, as in any
  eigensolver; the eigenvalues remain accurate.
- Generalized form requires `B` invertible. SPD-aware Cholesky reduction is
  a future optimisation; QZ for non-invertible `B` is deferred.

### `eigs(A, n)` / `eigs(A, n, which)` / `eigs(A, B, n)` / `eigs(A, B, n, which)`

Sparse partial eigensolver. Returns a tuple `[V, D]` where `V` is a dense `n_rows × n` matrix of eigenvectors (column `k` is the eigenvector for `D(k)`) and `D` is a length-`n` vector of eigenvalues.

- `which` is `"sm"` (smallest magnitude, default) or `"lm"` (largest magnitude).
- `eigs(A, n[, which])` solves the standard problem `A x = λ x`.
- `eigs(A, B, n[, which])` solves the generalized problem `A x = λ B x` with `B` Hermitian positive-definite.
- `A` (and `B`) must be **sparse** — call `sparse(A)` first if you have a dense matrix. Use `eig` for dense problems.

Auto-routing:
- Hermitian / SPD `A` → hand-rolled symmetric Lanczos with full reorthogonalization. Those eigenvalues are stored with imaginary part exactly `0`, so `D(k)` is a real scalar.
- Smallest-magnitude pairs of a real matrix use shift-and-invert at `σ = 0`. On a Hermitian matrix the Arnoldi residual on the imaginary part is discarded; the stored eigenvalue is exactly real. A non-Hermitian eigenvalue keeps its imaginary part, including a tiny one.
- General `A` → hand-rolled Arnoldi.
- Generalized `eigs(A, B, n)` reduces to a standard problem via the existing `SparseChol` factor of `B` and routes through Arnoldi.

```
% Smallest 4 eigenpairs of a 100-grid Laplacian.
nx = 10; ny = 10;
L = -1 * laplacian_2d(nx, ny);
[V, D] = eigs(L, 4, "sm");

% Largest 2 eigenvalues.
[V, D] = eigs(L, 2, "lm");

% Generalized: A x = λ B x  (B SPD).
[V, D] = eigs(A, B, 6, "sm");
```

**Convergence and limits.** The default Krylov dimension is `min(n_rows, max(6n+10, 40))`. For matrices with closely-spaced eigenvalues (clusters), Lanczos may need more iterations to resolve them. **Implicit restart** is not implemented; if convergence is poor on a particular system, the next steps in `dev/plans/em_requests_queue.md` cover that enhancement.

**Hand-rolled algorithm references:**
- Symmetric Lanczos with full reorthogonalization — Saad, *Numerical Methods for Large Eigenvalue Problems*, ch. 6; Golub & Van Loan §10.1.
- Arnoldi for general matrices — Saad ch. 8; Golub & Van Loan §10.5.
- Small dense symmetric eigenproblem at the centre of Lanczos via cyclic Jacobi rotations.
- Small dense Hessenberg eigenproblem via `dense_eig` (Schur form; eigenvectors from back substitution, not inverse iteration).

### `ellipke(m)` / `[K, E] = ellipke(m)`
Complete elliptic integrals of the first kind K(m) and second kind E(m), computed with the arithmetic-geometric mean (quadratic convergence; Abramowitz & Stegun §17.6).

**Parameter convention:** the argument is the *parameter* `m = k²` — pass the squared modulus. For a modulus `k`, call `ellipke(k^2)`.

Domain `0 ≤ m ≤ 1`; `m = 1` returns `K = Inf`, `E = 1` (the exact limits). Elementwise over vectors and matrices; the single-output form returns K alone.
```
[K, E] = ellipke(0.5)       # K ≈ 1.85407, E ≈ 1.35064
K0 = ellipke(0)             # π/2 — both integrals equal π/2 at m = 0

# Coaxial-loop mutual inductance kernel:
k2 = 4*R1*R2 / ((R1 + R2)^2 + d^2);
[K, E] = ellipke(k2);
M = mu0 * sqrt(R1*R2) * ((2/sqrt(k2) - sqrt(k2))*K - 2/sqrt(k2)*E);
```

### `laguerre(n, alpha, x)`
Associated Laguerre polynomial L_n^α(x) computed via 3-term recurrence.
```
laguerre(0, 0, x)    # → 1  (for any x)
laguerre(1, 0, 0)    # → 1
laguerre(2, 1, 1.0)  # → L_2^1(1) = 0.5
```
- `n` must be a non-negative integer scalar.
- `alpha` is a real scalar (often an integer in physics, e.g. `2*l+1` for radial wavefunctions).
- `x` may be scalar, vector, or matrix (element-wise).
- For hydrogen radial wavefunctions use `laguerre(n-l-1, 2*l+1, rho)`.

### `legendre(l, m, x)`
Associated Legendre polynomial P_l^m(x), Condon-Shortley phase convention.
```
legendre(1, 0, 0.5)  # → P_1^0(0.5) = 0.5
legendre(2, 0, 0.0)  # → P_2^0(0) = -0.5
legendre(1, 1, 0.0)  # → P_1^1(0) = -1.0  (Condon-Shortley)
```
- `l`, `m` must be integer scalars with `0 <= m <= l` (use negative `m` for m < 0 via symmetry).
- `x` may be scalar, vector, or matrix (element-wise); typically `|x| <= 1` (cosine of colatitude).
- For spherical harmonics: Y_l^m(θ,φ) = N · P_l^m(cosθ) · e^{imφ}.

### `factor(n)`
Prime factorization of a positive integer `n`. Returns a real vector of prime factors
in ascending order, with repetition.
```
factor(12)    # → [2, 2, 3]
factor(17)    # → [17]
factor(1)     # → [] (empty vector)
factor(360)   # → [2, 2, 2, 3, 3, 5]
```
- `n` must be a positive integer scalar.
- `factor(0)` and `factor(-3)` produce a type error.

---

## Matrix

### `eye(n)`
Returns an n×n identity matrix.
```
eye(3)   # → 3×3 identity
```

### `reshape(A, m, n)` / `reshape(A, m, n, p)`
Reshape a vector, matrix, or rank-3 tensor using column-major order (standard for matrix languages).
```
reshape([1,2,3,4,5,6], 2, 3)   # → 2×3 matrix, columns filled first
reshape(M, 1, numel(M))         # flatten any matrix to a row vector
reshape(v, len(v), 1)           # column vector → n×1 matrix
reshape(1:24, 2, 3, 4)          # → 2×3×4 Tensor3 (column-major walk)
```
- Total elements must be preserved: `numel(A)` must equal `m * n` (or `m * n * p`).
- If `m == 1` or `n == 1` (and no `p`), returns a vector instead of a matrix.
- The 4-argument form returns a `Tensor3`. See [Rank-3 Tensors](#rank-3-tensors).
- `reshape(x, N, 1)` with `N > 1` is an `N×1` column, as in MATLAB. `reshape(x, 1, N)` is a row.

### `ind2sub(sz, IND)` / `[I, J] = ind2sub(sz, IND)` / `[I, J, K] = ind2sub(sz, IND)`

Convert 1-based column-major linear indexes to subscripts. `sz` is a size vector (the same vector `size` returns: rows, then columns, then pages). The linear index is the one `A(k)`, `reshape`, and `find` use:

```
k = (j - 1) * rows + i                  # 2-D
k = ((kk - 1) * cols + (j - 1)) * rows + i   # 3-D
```

```
[r, c] = ind2sub([3, 3], [3, 4, 5, 6])   # r = [3, 1, 2, 3], c = [1, 2, 2, 2]
[r, c] = ind2sub([3, 3], [2, 8])         # r = [2, 2], c = [1, 3]
[r, c, s] = ind2sub([2, 2, 2], 1:8)
# r = [1, 2, 1, 2, 1, 2, 1, 2]
# c = [1, 1, 2, 2, 1, 1, 2, 2]
# s = [1, 1, 1, 1, 2, 2, 2, 2]
```

- One output merges every dimension, so `ind2sub(sz, IND)` is `IND` when every index is inside the array.
- Fewer outputs than `sz` has entries fold the trailing sizes into the last subscript. `[r, c] = ind2sub([2, 2, 2], 1:8)` gives columns `[1, 1, 2, 2, 3, 3, 4, 4]` (effective size `[2, 4]`).
- More outputs than dimensions are filled with 1. `[r, c, s] = ind2sub([3, 3], [2, 8])` gives `s = [1, 1]`.
- The result has the shape of `IND`. A scalar stays a scalar. An empty array stays empty.
- rustlab arrays are at most rank 3, so `sz` has at most 3 entries and at most 3 outputs.
- An index outside `1:prod(sz)` is an error. MATLAB and Octave `ind2sub` do not range-check; they can return a subscript past the last dimension.

### `sub2ind(sz, I, J)` / `sub2ind(sz, I, J, K)`

Inverse of `ind2sub` for a matching subscript count. Each subscript is 1-based and must lie on that dimension.

```
sub2ind([3, 3], 2, 2)                 # 5
sub2ind([3, 3], [1, 2, 3, 1], [2, 2, 2, 3])   # [4, 5, 6, 7]
sub2ind([3, 4], [1, 2, 3], 2)         # [4, 5, 6]  — the scalar is repeated
sub2ind([10, 10, 10], 10, 10, 10)     # 1000
sub2ind([3, 4, 1], 2, 3)              # 8  — a trailing size of 1 may be omitted
sub2ind([10, 10], 2, 2, 1)            # 12 — an extra subscript pads sz with 1
```

- Subscript arrays must be the same size. A one-element array (or a scalar) is repeated. A row and a column are not expanded into a grid.
- A trailing size of 1 may be left off. An extra subscript is legal only when it is 1 (the size is padded with ones). Fewer subscripts do not fold a non-singleton trailing dimension — that is an error, unlike the fewer-output form of `ind2sub`.
- `[I, J] = find(M)` round-trips: `sub2ind(size(M), I, J)` is `find(M)`, and `ind2sub(size(M), find(M))` is `[I, J]`.
- A subscript of 0, a negative size, or a non-integer is an error. Empty subscript arrays return an empty array of the same shape.

### `repmat(A, m, n)`
Tile matrix `A` m times vertically and n times horizontally.
```
repmat([1,2;3,4], 2, 3)   # → 4×6 tiled matrix
repmat(eye(2), 1, 4)       # → 2×8 block-identity
```

### `transpose(A)` / `A.'`
Non-conjugate transpose — swaps rows and columns without conjugating imaginary parts.
```
transpose([1+j, 2; 3, 4-j])   # same as writing A.'
```
- Use `conj(transpose(A))` or `A'` notation for Hermitian (conjugate) transpose.
- ⚠️ **Reshaping complex data:** postfix `'` conjugates. `src(:)` is already the `N×1` column a solve or a product wants, so write `b = src(:)` with no transpose. The old idiom `b = src(:)'` silently flipped the sign of every imaginary part of a complex `src`, and since 0.3.75 it is a `1×N` row. Use `.'` (or `transpose`) when the intent is a pure reshape to a row.

### `diag(v)` / `diag(v, k)` / `diag(M)` / `diag(M, k)`
- `diag(v)` — creates an n×n diagonal matrix from vector `v`. A row, a column (`n×1`), a `1×n` matrix and a scalar all count as vectors. A length-1 input is a `1×1` matrix: `size(diag(5))` is `[1, 1]` and the entry is 5.
- `diag(v, k)` — puts `v` on diagonal `k` (above the main one for `k > 0`, below for `k < 0`) of an `(n+|k|)`-square matrix.
- `diag(M)` / `diag(M, k)` — extracts diagonal `k` of a matrix with at least two rows and two columns, as a vector (empty when `k` is outside the matrix).
- `k` must be an integer.
```
diag([1, 2, 3])         # → 3×3 diagonal matrix
diag([1; 2; 3])         # → the same 3×3 matrix
diag([1, 2], 1)         # → [0 1 0; 0 0 2; 0 0 0]
diag([1,2;3,4])         # → [1, 4]
```

### `horzcat(A, B, ...)` / `[A B]`
Concatenate matrices (or vectors) side by side. All inputs must have the same number of rows.
```
horzcat(eye(2), ones(2,3))   # → 2×5 matrix
```

### `vertcat(A, B, ...)` / `[A; B]`
Stack matrices vertically. All inputs must have the same number of columns.
```
vertcat(eye(2), zeros(3,2))  # → 5×2 matrix
```

### `rank(M)`
Numerical rank: the number of singular values strictly above
`max(m, n) · eps · σ_max` (the MATLAB / NumPy cutoff). The singular values
come from the same decomposition as `svd`.
```
rank(eye(4))              # → 4
rank([1,2;2,4])           # → 1  (linearly dependent rows)
rank([1, 0; 0, 1e-10])    # → 2
```
A nonzero finite vector or scalar has rank 1. Only an exact zero has rank 0.
Non-finite entries are an error.

### `dot(u, v)`
Inner (dot) product of two vectors. Both must have the same length. Returns a scalar (or complex).
```
dot([1, 2, 3], [4, 5, 6])   # → 32.0
```

### `cross(u, v)`
3-element cross product. Both vectors must have length 3.
```
cross([1, 0, 0], [0, 1, 0])   # → [0, 0, 1]
```

### `norm(v)` / `norm(v, p)`
Vector p-norm (default p=2). For a dense matrix, `norm(A)` and `norm(A, 2)`
are the 2-norm, the largest singular value. The iteration count is capped
(Lanczos on the smaller of `A'A` and `AA'`, no singular vectors). Ctrl+C
during that computation returns to the REPL. `norm(A, "fro")` is the Frobenius
norm, one pass over the entries. `norm(A, 1)` is the max absolute column sum,
`norm(A, Inf)` the max absolute row sum. An empty matrix is 0. A `NaN` entry
makes the 2-norm `NaN`. An `Inf` entry makes it `Inf` unless a `NaN` is also
present.
```
norm([3, 4])            # → 5.0  (L2)
norm([3, 4], 1)         # → 7.0  (L1)
norm([3, 4], Inf)       # → 4.0  (max abs)
norm([3, 0; 0, -4])     # → 4.0  (2-norm)
norm([3, 0; 0, -4], "fro")  # → 5.0
norm([1, -2; -3, 4])    # → 5.464985704219043
```
A sparse matrix keeps the one-pass default: `norm(S)` and `norm(S, "fro")`
are Frobenius. `norm(S, 2)` is spectral (the matrix is densified, and a side
longer than 512 is an error). Any other sparse `p` is an error.

### `cond(A)` / `cond(A, p)`
Condition number. The default and `p = 2` are `σ_max / σ_min`. `p = 1` and
`p = Inf` are `‖A‖ ‖A⁻¹‖` and require a square matrix. A singular or zero
matrix returns `Inf`.
```
cond([1, 0; 0, 100])   # → 100
cond([1, 2; 2, 4])     # → Inf
```

### `inv(M)`
Matrix inverse by Gauss-Jordan elimination with partial pivoting.
```
A = [1, 2; 3, 4]
B = inv(A)
A * B   # ≈ eye(2)
```
- `M` must be square. A pivot that is numerically zero relative to the
  largest entry (`eps · n · scale`) is an error, as is a NaN or Inf entry.
  A well-conditioned matrix whose entries are all tiny, such as
  `1e-16 * eye(n)`, still inverts.
- `inv(scalar)` returns `1/scalar`. `inv(0)` is an error.

### `linsolve(A, b)`
Solve the square system `A·x = b`. This is the same path as `A \ b`: a vector `b` is a column, one solution is `n×1`, and a singular `A` warns and returns the LU result. A sparse `A` takes the sparse `\` path below (also `n×1`).
```
A = [2, 1; 1, 3]
b = [5, 10]
x = linsolve(A, b)   # [1; 3]
```

### `A \ b` / `mldivide(A, b)`
Left division. A rectangular `A` uses column-pivoted QR least squares. An ill-conditioned rectangular matrix prints a warning and still returns a basic solution, with free variables set to 0. The least-squares residual is orthogonal to the columns of `A`.

A scalar `A` divides element-wise (`2 \ [2, 4]` is `[1, 2]`). A vector on the right is a column, and one solution is `n×1`. An explicit one-row matrix stays a row and does not match a tall `A`. `b'` of a vector is already a column, so that form still solves. Several columns of `b` are several right-hand sides.

A square matrix uses a triangular solve when it is triangular, Cholesky when it is Hermitian and positive definite, and LU otherwise. A zero pivot produces `Inf` when the residual is nonzero, and prints `warning: matrix is singular to working precision`. A Hermitian matrix that is not positive definite falls back to LU. A rectangular matrix uses column-pivoted QR and a basic solution (free variables are 0), which is not the minimum-norm solution. A square sparse matrix uses the sparse solver: `spsolve(A, b)` in `"auto"` mode, factored once for all columns of `b`. A sparse diagonal or triangular matrix with no zero on the diagonal is solved by substitution (since 0.3.88; this is what `R \ b` takes for a `chol` factor `R`). Otherwise it tries sparse Cholesky when `A` is Hermitian with a positive real diagonal, then Cholesky of the block left after removing the rows whose only nonzero is the diagonal (what `pin_dirichlet` writes; those unknowns are `b(k) / A(k, k)`), then sparse LU, all with a fill-reducing ordering chosen per matrix (see `spsolve`). The result is `n×1` (a 1×1 system gives a scalar), and a real `A` accepts a complex `b`. Before 0.3.86 the sparse result was a 1-D vector; drop any `x'` / `x.'` / `transpose(x)` used to make it a column. A rectangular sparse matrix is solved dense only when it has at most 2,000,000 entries; a larger one errors.
```
x = [2, 1; 1, 3] \ [5; 10]     # [1; 3]

A = -1 * laplacian_2d(50, 50);   # sparse, SPD
x = A \ ones(2500, 1);           # 2500×1, sparse Cholesky
```

### `B / A` / `mrdivide(B, A)`
Right division, the solution of `X * A = B`. It is `(A' \ B')'` (conjugate transpose). Two matrices, a matrix and a row, a row and a matrix, or a scalar numerator (`2 / M`, `2 / v`) take this path.

A scalar denominator (`M / 2`, `v / 2`) stays an element-wise scale. Two vectors with `/` are still an error; use `./`.
```
x = [5, 10] / [2, 1; 1, 3]     # [1, 3]
```

### `polyfit(x, y, n)` / `[p, S] = polyfit(x, y, n)` / `[p, S, mu] = polyfit(x, y, n)`
Least-squares coefficients of a degree-`n` polynomial, highest power first, from a QR factorization of the Vandermonde matrix. `polyval(p, x)` recovers `y` when `y` is exactly that polynomial. `x` and `y` have the same length. A matrix `y` is one fit per column, and `p` then has one row per column. A rank-deficient Vandermonde warns. A Vandermonde with more than 100,000,000 entries errors before it is allocated.

`[p, S] = polyfit(x, y, n)` returns the same `p` as one output. `S` is a struct: `S.R` is the triangular factor from that QR, `S.df` is `length(x) - (n + 1)`, and `S.normr` is the residual norm (one value per column of `y`).

`[p, S, mu] = polyfit(x, y, n)` centers and scales `x` by `mu = [mean(x), std(x)]` (`std` divides by `n - 1`) and fits that variable. Those coefficients are not the one-output coefficients. `polyval(p, x, S, mu)` undoes the scaling.
```
p = polyfit(0:4, 4*(0:4).^2 + 3*(0:4) + 2, 2)   # [4, 3, 2]
[p, S, mu] = polyfit(0:4, y, 2)
polyval(p, 0:4, S, mu)                           # y
```

### `polyval(p, x)` / `polyval(p, x, S, mu)`
Evaluate a polynomial by Horner's method. `p` is descending-power coefficients. The result has the same shape as `x`. With `mu`, `x` is scaled as `(x - mu(1)) / mu(2)` first. `S` is the struct from `polyfit` and is not used for the value.
```
polyval([1, -3, 2], 4)        # 6
polyval([1, -3, 2], [1, 2])   # [0, 0]
```

### `interp1(x, y, xi [, method [, "extrap" or fill]])`
One-dimensional interpolation. `method` is `"linear"` (the default), `"nearest"`, `"previous"`, `"next"`, `"spline"`, `"pchip"`, or `"makima"`. `x` must be strictly monotonic (a decreasing `x` is reversed internally). A query outside `[min(x), max(x)]` is `NaN` unless `"extrap"` is passed, which extends the end interval, or a number is passed, which fills that value. `Inf` is outside that interval. A `NaN` query stays `NaN` and is not replaced by the fill. `"nearest"`, `"previous"`, and `"next"` clamp to the end sample when extrapolating.

`"nearest"` breaks a midpoint tie toward the sample with the larger `x`. `"previous"` holds the left sample on `[x_i, x_{i+1})`. `"next"` holds the right sample on `(x_i, x_{i+1}]`. `"spline"` is the not-a-knot cubic: a sampled cubic is reproduced, two points are a straight line, and three points are the quadratic through them. `"pchip"` is the Fritsch–Carlson cubic Hermite interpolant. `"makima"` is modified Akima. Both pass through the nodes. Slopes are computed once per call.

A matrix `y` is interpolated down each column. Complex `y` interpolates the real and imaginary parts separately.
```
interp1([0, 1, 2], [0, 1, 0], 0.5)                    # 0.5
interp1([0, 1, 2], [0, 1, 0], 1.2, "previous")        # 1
interp1([0, 1, 2], [0, 1, 0], 3, "linear", "extrap")  # -1
interp1([0, 1, 2], [0, 1, 0], -1, "linear", 0)       # 0
```

### `roots(p)`
Roots of a polynomial with coefficient vector `p`. Coefficients are in descending order of power (highest degree first).
```
roots([1, -3, 2])     # → [2, 1]  (x² - 3x + 2 = 0)
roots([1, 0, -1])     # → [1, -1] (x² - 1 = 0)
```
- Returns a complex vector. Uses companion matrix eigendecomposition.

### `poly(r)` / `poly(A)`
Monic polynomial coefficients, highest power first (MATLAB `poly`).

- `poly(r)` — coefficients of the polynomial whose roots are the elements of vector `r` (row or column).
- `poly(A)` — coefficients of the characteristic polynomial `det(λI − A)` of square matrix `A` (via eigenvalues, then the same product recursion).
- Empty input (`[]`, `1:0`, `zeros(0,0)`, …) returns `1`.
- A non-square matrix with both dimensions greater than 1 is an error.
- Real roots, or a conjugate-closed set of complex roots, yield a real coefficient vector.

```
poly([2; 1])              # → [1, -3, 2]     (x-2)(x-1)
poly([1; 1])              # → [1, -2, 1]     (x-1)²
poly([1+1j; 1-1j])        # → [1, -2, 2]     real coeffs
poly([1, 2, 3])           # → [1, -6, 11, -6]
poly([1, 2; 3, 4])        # → [1, -5, -2]
poly([])                  # → 1
```

`roots` and `poly` are inverses up to ordering and roundoff: `roots(poly(r))` recovers `r`.

### `svd(A)` / `svd(A, "econ")` / `svd(A, 0)`
Singular value decomposition. `s = svd(A)` returns the singular values, length `min(m, n)`, descending and non-negative. `[U, s, V] = svd(A)` returns the full factors: `U` is `m×m`, `V` is `n×n`, and `s` is that same vector (not an `m×n` diagonal matrix — `diag(s)` builds the diagonal).

`svd(A, "econ")`, `svd(A, "economy")`, and `svd(A, 0)` return the thin factors `U` `m×k` and `V` `n×k` with `k = min(m, n)`.

Wide matrices (more columns than rows), rank-deficient matrices, complex matrices, and `1×N` rows are accepted. A non-finite entry is an error. The factors come from the Hermitian eigendecomposition of the smaller Gram matrix (`A Aᴴ` when `m ≤ n`, otherwise `Aᴴ A`).
```
[U, S, V] = svd(A, "econ")
Ahat = U * diag(S) * V'          % every shape
[Uf, Sf, Vf] = svd(A)            % full
% non-square full form: Uf(:, 1:k) * diag(Sf) * Vf(:, 1:k)'
```

### `qr(A)` / `[Q, R] = qr(A)` / `[Q, R, p] = qr(A)` / `qr(A, 0)`
Householder QR. `[Q, R] = qr(A)` is unpivoted: a full `Q` (`m×m`) and an `R` (`m×n`) with `A = Q R`. `Q` has orthonormal columns and the diagonal of `R` is real and non-negative. `qr(A, 0)`, `qr(A, "econ")`, and `qr(A, "economy")` return the economy factors: `Q` is `m×k` and `R` is `k×n`, with `k = min(m, n)`. One output is `R` only.

Three outputs column-pivot. `p` is a 1-based permutation vector of length `n`, and `A(:, p) = Q R`. A zero column moves to the end. `"vector"` is the same vector. `"matrix"` returns an `n×n` permutation matrix `P` with `A * P = Q R`. `qr(A, 0)` with three outputs is the economy factor and the vector `p`. `"vector"` and `"matrix"` are an error unless three outputs are requested. One and two outputs stay unpivoted.
```
[Q, R] = qr([1, 1; 1, 2; 1, 3], 0)
Q * R                              % the original matrix
[Q, R, p] = qr([1, 0, 2; 3, 0, 4; 5, 0, 6])
A(:, p)                            % Q * R
```

### `null(A)`
An orthonormal basis for the nullspace, from the SVD. Columns of `V` whose singular value is at or below `max(m, n) * eps * σ_max`. `Z` is `n×k`, `A * Z ≈ 0`, and `Z' * Z ≈ I`. A full-rank matrix returns `n×0`.
```
Z = null([1, 2, 3; 2, 4, 6])    # 3×2
```

### `orth(A)`
An orthonormal basis for the column space, from the same cutoff as `null`. `Q` is `m×r` and `Q' * Q ≈ I`.
```
Q = orth([1, 2, 3; 2, 4, 6])    # 2×1
```

### `pinv(A)` / `pinv(A, tol)`
Moore-Penrose pseudoinverse from the SVD. For an `m×n` matrix, `B` is `n×m` and `A*B*A ≈ A`. Singular values at or below `tol` are treated as zero. The default tolerance is `max(m, n) * eps * σ_max`. A scalar stays a scalar (`pinv(0)` is `0`). A vector is a column, matching the other matrix builtins.
```
A = [1, 2, 3; 4, 5, 6]
B = pinv(A)
norm(A * B * A - A, "fro")    % ~ 0
```

### `fzero(f, x0)` / `fzero(f, [a, b])` / `fzero(f, x0, tol)`
Real root of `f(x) = 0`. `f` is a lambda or a function handle and must return a finite real scalar. A two-element bracket must change sign; Brent's method runs on it. A scalar start searches outward (the step grows by `1.6`, positive side first) until `f` changes sign against `f(x0)`. `tol` is an absolute tolerance on `x` (default `1e-12`); the iteration also stops within `2*eps*|x|`.
```
fzero(@(x) x^2 - 2, 1)       % √2
fzero(@(x) cos(x), [0, 2])   % π/2
```

### `optimset()` / `optimset('Name', value, …)` / `optimset(old, …)`
Build or update an optimization options struct for `fminsearch`, `lsqnonlin`, and `lsqcurvefit`. With no arguments, returns a template whose fields are `None`. `optimset(old, 'TolX', 1e-6, …)` overwrites pairs; `optimset(old, new)` merges a second struct (non-`None` fields from `new` win). Recognized names (case-insensitive): `TolX` / `StepTolerance`, `TolFun` / `FunctionTolerance`, `OptimalityTolerance`, `MaxIter`, `MaxFunEvals`, `Display` (`'off'`, `'iter'`, `'final'`, `'notify'`), `Jacobian` (`'on'` / `'off'`), `Algorithm` (see `lsqnonlin`).
```
opts = optimset('Display', 'off', 'TolFun', 1e-8);
tol  = optimget(opts, 'TolX', 1e-4);   % default when field unset
```

### `optimget(opts, 'Name' [, default])`
Read one field from an `optimset` struct. Missing or empty fields return `default` when provided, otherwise `None`.

### `fminsearch(fun, x0 [, options])`
Derivative-free Nelder–Mead minimization of a real scalar objective. `fun` is a lambda or function handle; `x0` is a real scalar or column vector of starting values. Without `options`, defaults are `TolX` = `TolFun` = `1e-4` and `MaxIter` = `MaxFunEvals` = `200*n` with `n = numel(x0)`.

Outputs (nargout-aware): `x`; `[x, fval]`; `[x, fval, exitflag]` (`1` converged, `0` iteration/eval limit); four outputs add `output` with `iterations`, `funcCount`, `algorithm`, `message`. With `Display` `'notify'` (default when no struct is passed), a non-success message prints on stderr.

**Not implemented:** `OutputFcn`, `PlotFcns`, and MATLAB's `optimoptions` object class (use `optimset` structs).
```
opts = optimset('Display', 'off');
rosen = @(x) (1 - x(1))^2 + 100 * (x(2) - x(1)^2)^2;
[x, fval] = fminsearch(rosen, [-1.2; 1], opts);
```

### `lsqnonlin(fun, x0 [, lb, ub [, options]])`
Nonlinear least squares: minimize `‖F(x)‖²` where `fun` returns a real residual vector `F`. `x0` is a column of parameters; `lb`/`ub` are optional bound vectors (empty `[]` skips a side). Options come from `optimset`; defaults match MATLAB: `TolX` / `TolFun` / `OptimalityTolerance` = `1e-6`, `MaxIter` = `400`, `MaxFunEvals` = `100*n` (TRR) or `200*n` (LM), and `Jacobian` `'off'` (forward finite differences). With `Jacobian` `'on'`, `fun` must return `[F, J]` with `J` an `m×n` real Jacobian.

**Algorithms** (`optimset('Algorithm', …)`):
- `"trust-region-reflective"` (**default**) — Coleman–Li interior reflective Newton with true bound handling (scaling + reflection, not clamping). Requires `m ≥ n`; underdetermined problems auto-switch to LM (MATLAB behaviour).
- `"levenberg-marquardt"` — damped Gauss–Newton; `lb`/`ub` are enforced by projection after each trial step (MATLAB's LM path does not use reflection).
- `"interior-point"` — not implemented (needs linear/nonlinear constraints).

Outputs (nargout-aware, MATLAB order): `x`; `[x, resnorm]`; `[x, resnorm, residual]`; four outputs add `exitflag` (`1` first-order optimality, `2` step small, `3` residual change small, `4` search direction small, `0` budget, `-2` infeasible bounds); five add `output` (`iterations`, `funcCount`, `algorithm`, `message`); six add `lambda` with `.lower` / `.upper`; seven add the final `jacobian`.

### `lsqcurvefit(fun, x0, xdata, ydata [, lb, ub [, options]])`
Fit model `fun(p, xdata)` to data: internally minimizes `fun(p, xdata) - ydata` with the same engine and options as `lsqnonlin`. `xdata` and `ydata` are real vectors of equal length. With `Jacobian` `'on'`, `fun` returns `[fvals, J]` where `fvals` is the model evaluated at every `xdata` point and `J` is `length(xdata)×n`.
```
t = linspace(0, 2, 40);
y = 1.2 * (1 - exp(-t / 0.35));   % noise-free demo data
model = @(p, tau) p(1) * (1 - exp(-tau / p(2)));
p = lsqcurvefit(model, [0.5; 0.1], t, y, optimset('Display', 'off'));
```

### `odeset()` / `odeset('Name', value, …)` / `odeset(old, …)`
Options struct for `ode45` / `ode23`. Fields: `RelTol` (default `1e-3`), `AbsTol` (scalar or length-`n` vector, default `1e-6`), `MaxStep`, `InitialStep`, `Refine` (output density; `ode45` defaults to refine 4 when unset), and `Events` (lambda or function handle). Event functions return `[value, isterminal, direction]` vectors of equal length, or a single `value` vector (non-terminal, all directions). `value` crossing zero triggers an event; `isterminal` `1` stops integration; `direction` is `-1`, `0`, or `+1` to filter crossings.

**Not implemented** (error if set): `Mass`, `Jacobian` / `JPattern` / `Vectorized`, `NonNegative`, `OutputFcn`, `OutputSel`, `Stats`, `NormControl`. Stiff solvers (`ode15s`, …) are not shipped.

### `ode45(odefun, tspan, y0 [, options])` / `ode23(…)`
Adaptive explicit Runge–Kutta integration. `odefun` is `@(t, y)` returning the state derivative as a real vector matching `y0`. `tspan` is a vector with at least two endpoints; more than two points fixes the output times (interpolated). `y0` is a scalar or vector. Two outputs: `[t, y]` with `t` length `nt` and `y` an `nt×n` matrix (row `k` is the state at `t(k)`). Five outputs add `[t, y, te, ye, ie]` when events fire.

Defaults when `options` is omitted: `RelTol` = `1e-3`, `AbsTol` = `1e-6`. `ode45` uses Dormand–Prince 5(4); `ode23` uses Bogacki–Shampine 3(2) (coarser, faster).
```
[t, y] = ode45(@(t, y) -y, [0, 5], 1);
opts = odeset('RelTol', 1e-6, 'Events', @ground_hit);
[t, y, te, ye] = ode45(@fall, [0, 10], [10; 0], opts);
```

### `fliplr(A)`
Reverse the columns. A vector is a row (`size` is `[1, n]`), so it is reversed. An `N×1` matrix has one column and is unchanged. A scalar is unchanged.
```
fliplr([1, 2, 3])            % [3, 2, 1]
fliplr([1, 2, 3; 4, 5, 6])   % [3, 2, 1; 6, 5, 4]
```

### `nextpow2(x)`
Smallest integer `p` such that `2^p >= |x|`, elementwise. A complex value uses `|z|`. `nextpow2(0)` is `0`. `Inf` stays `Inf` and `NaN` stays `NaN`.
```
nextpow2(5)      % 3   (2^3 = 8)
nextpow2(0.1)    % -3
```

---

## Indexed Assignment

Indexed writes mirror the read forms — anywhere `M(rows, cols)` reads a region, `M(rows, cols) = ...` writes it. Indices may be scalars, `:` (all), or vector index sets (including colon ranges like `1:2:6`). A `1×n` or `n×1` matrix is that same list, including as one side of `E(rows, cols)` (`E(randi(3, 1, 4), :)`). A read of a vector, `v(idx)`, accepts it too; the result is a vector. A matrix index with more than one row and more than one column is an error. A 1×1 matrix is a scalar in `to_scalar` and in an assignment that accepts a scalar (`H(t) = ones(1, 1)`). A `1×n` matrix into one element is an error.

### Element write: `M(i, j) = scalar`
Single-element store into a Matrix (or 2-D SparseMatrix). 1-based indexing.
```
M = zeros(3, 3)
M(2, 3) = 7      % only element (2, 3) updated
```

### Linear and logical write: `M(idx) = c`
One index into a matrix selects elements in column-major order, the same order as `M(idx)` on a read. `idx` may be `:`, a numeric index vector, a logical mask, or a scalar logical. The mask is a logical array from a comparison (`M > 0`) or a numeric 0/1 array of the same length (a vector) or the same shape (a matrix). `true` writes the first element. `false` writes nothing. A one-element logical is that same subscript. A scalar or complex right-hand side is written into every selected element. A vector or matrix must have the same number of selected elements and is flattened column-major. The matrix keeps its shape. A logical right-hand side into a numeric target stores 0/1.

`zeros(size(v))` is a matrix (a row when `v` is a vector). `g(idx) = c` writes that matrix.
```
v = [1, 0, 3]
g = zeros(size(v))
g(v > 0) = 7          % [7, 0, 7]
g([1, 3]) = [9, 8]    % [9, 0, 8]
```
A `1×N` or `N×1` matrix grows when a numeric index runs past the end (a row grows along columns, a column grows along rows). A general 2-D matrix does not grow: an index past the last element is an error. A logical mask does not grow. A scalar index still uses the legacy row write `M(i) = row_vector`.

### Write into a logical array: `L(i) = v`, `L(i, j) = v`
A logical array stays logical, as in MATLAB. `L(i, j)`, `L(:, k)`, `L(rows, cols)`, `L(idx)`, `L(:)`, and a mask `L(L) = false` all work. A number is stored as `true` when it is nonzero and `false` when it is zero; `NaN` and a complex value with a nonzero imaginary part are errors. A scalar fills every selected element. Otherwise the value needs one element per target, in the region's shape, or as any vector when the region is one row or one column. A write past the end grows the array with `false`: a row grows along its columns, a column along its rows, and two subscripts grow both dimensions. One index past the last element of a matrix that is not a vector is an error (MATLAB: ambiguous dimension). A new variable first written with a logical value is logical: `x(3) = true` is `[false, false, true]`.
```
D = false(2, 3)
D(1, :) = [1, 0, 2]     % [true, false, true]
D(:, 3) = false
D(3, 1) = true          % grows to 3x3
```

### Row write: `M(i, :) = vec` (preferred) or `M(i) = vec` (legacy)
Assign a length-`ncols` Vector into row `i`. The two-argument form is symmetric with the row-read `M(i, :)`. The single-argument form is the legacy row-write that still works for back-compat.
```
A = zeros(3, 3)
A(2, :) = [10, 20, 30]   % row 2 becomes [10, 20, 30]
```

### Column write: `M(:, j) = vec`
Assign a length-`nrows` Vector into column `j`.
```
B = zeros(3, 3)
B(:, 1) = [7, 8, 9]
```

### Submatrix region write: `M(rows, cols) = matrix`
Assign a Matrix of shape `(len(rows), len(cols))` into the cross-product region.
```
C = zeros(3, 3)
C(1:2, 2:3) = [1, 2; 3, 4]
```

### Scalar broadcast: `M(rows, cols) = scalar`
A scalar (or complex) RHS broadcasts to every position in the target region. `M(:, :) = 5` fills the matrix; `M(2, :) = 0` zeroes a row.
```
D = zeros(2, 3)
D(:, :) = 5
```

### Vector strided / indexed write: `v(idx_set) = vec`
For a Vector LHS, any non-scalar index set — `:`, an explicit list, or any colon range — selects positions to write to. The RHS Vector length must match the index count. A scalar (or complex) RHS broadcasts.
```
v = zeros(1, 6)
v(1:2:6) = [10, 20, 30]    % strided positions 1, 3, 5
v([2, 4, 6]) = [-1, -2, -3] % explicit positions
v(:) = 9                    % scalar broadcast across the whole vector
```

### Auto-create and grow
Single-index assignment auto-creates a Vector or grows the existing one to fit the index (filling new positions with zero). This applies only to the scalar-index forms; region writes require the target container to already exist.
```
v(3) = 7        % creates v = [0, 0, 7]
v(6) = 99       % grows v = [0, 0, 7, 0, 0, 99]
```

### Errors
- Shape mismatch (`A(2, :) = [10, 20]` when `A` has 3 columns) hard-errors with both shapes named.
- Index out of bounds errors with the index and container size.
- Sparse matrices: only the single-element form `S(i, j) = scalar` is supported for region writes.

---

## Rank-3 Tensors

A `Tensor3` is a complex 3-dimensional array of shape `(m, n, p)` — `m` rows, `n` columns, `p` pages. Elements use 1-based indexing `A(i, j, k)`. Slices keep leading / middle singletons and drop only trailing ones, as in MATLAB: `A(:, :, k)` is an `m×n` Matrix and `A(i, :, :)` is `1×n×p` (use `squeeze` for the `n×p` matrix; see [Indexing and assignment](#indexing-and-assignment)).

**Conventions and limitations:**
- All Tensor3 storage is complex (`C64`); real values are stored with imaginary part 0.
- No broadcasting between `Matrix` and `Tensor3` — operations between them error.
- Comparisons and element-wise functions keep the shape; comparisons give 0/1 doubles (there is no rank-3 logical). See [Comparisons, logic, and element-wise math](#comparisons-logic-and-element-wise-math).
- `*` and `/` between two `Tensor3`s also error; use `.*` and `./` for element-wise.
- `reshape` walks data column-major (matches Octave), so `reshape(1:24, 2, 3, 4)` fills the first column of page 1 first.
- I/O via `save`/`load` to `.npy` preserves the rank-3 shape natively.

### `zeros3(m, n, p)` / `zeros3([m, n, p])`
Create an m×n×p tensor of complex zeros. The bracket form accepts the output of `size()`.
```
A = zeros3(2, 3, 4)
size(A)            # → [2, 3, 4]
ndims(A)           # → 3
numel(A)           # → 24
```

### `ones3(m, n, p)`
Create an m×n×p tensor of complex ones.

### `rand3(m, n, p)`
Create an m×n×p tensor with samples drawn uniformly from `[0, 1)`.

### `randn3(m, n, p)`
Create an m×n×p tensor with samples drawn from the standard normal `N(0, 1)`.

### Indexing and assignment

Three subscripts keep leading / middle singletons and drop only **trailing** singletons, matching MATLAB. `T(i, :, :)` is `1×n×p`; `squeeze(T(i, :, :))` is the `n×p` matrix.

Shapes for `T = reshape(1:24, 2, 3, 4)` (`m, n, p = 2, 3, 4`):

| Read | rustlab (= MATLAB) |
|---|---|
| `T(i, :, :)`, `T(end, :, :)`, `T(i:i, :, :)` | `1×n×p` Tensor3; `squeeze` → `n×p` |
| `T(:, j, :)` | `m×1×p` Tensor3; `squeeze` → `m×p` |
| `T(:, :, k)`, `T(:, :, end)` | `m×n` matrix (trailing singleton dropped) |
| `T(1:2, :, :)`, `T(:, :, 1:2)`, `T(:, 1:2, 2:3)` | Tensor3 of the selected sizes |
| `T(:, :, :)` | the whole Tensor3 |
| `T(:, j, k)` | `m×1` column |
| `T(i, :, k)` | `1×n` matrix |
| `T(i, j, :)` | `1×1×p` Tensor3; `squeeze` → length-`p` vector (MATLAB's `squeeze` gives `p×1`) |
| `T(i, j, k)`, `T(end, end, end)` | scalar |
| `T(:, [true, false, true], 1)`, `T(:, :, logical(v))` | a logical subscript selects on that axis, same shape rules | same |
| `T(:)` | `m·n·p × 1` column, column-major (`i` fastest, then `j`, then `k`) | same |
| `T(k)`, `T(end)`, `T(end-1)` | scalar at that column-major position | same |
| `T(3:6)`, `T([3, 4])` | 1-D row | `1×4` / `1×2` |
| `T([3; 4])` | `2×1` column | same |
| `T(mask)`, `mask` a logical vector of length `m·n·p` | row of the selected values | same |
| `T(T > 20)` (0/1 Tensor3 of the same size) | column of the selected values, column-major | column |
| `T(i, j)` | two subscripts fold the trailing dims: `j` runs over `1:n·p`, `T(i, j) = T(i, mod(j-1, n)+1, floor((j-1)/n)+1)`; `T(:, :)` is `m×(n·p)` | same |

There is no rank-3 logical: a comparison of a Tensor3 gives a 0/1 Tensor3. As an index, a same-size Tensor3 whose entries are all 0 or 1 is a mask.

```
T = reshape(1:24, 2, 3, 4)
T(1, 1, 1)            # → 1
T(2, 3, 4)            # → 24
page2 = T(:, :, 2)    # Matrix(2, 3)
row1 = T(1, :, :)     # Tensor3(1, 3, 4); squeeze(row1) → Matrix(3, 4)
col2 = T(:, 2, :)     # Tensor3(2, 1, 4); squeeze(col2) → Matrix(2, 4)
chunk = T(:, :, 1:2)  # Tensor3(2, 3, 2)
big = T(T > 20)       # Matrix(4, 1): 21, 22, 23, 24
```

Assignment takes the same subscripts. With three subscripts, the right-hand side is a scalar (broadcast), a Tensor3 of the region's size, or the region with its singletons dropped: `T(i, :, :) = M` needs an `n×p` `M` (a `1×n×p` Tensor3 also works), `T(:, j, :) = M` needs `m×p`, `T(:, :, k) = M` needs `m×n`. When only one subscript selects more than one element (`T(i, j, :)`, `T(:, j, k)`), a row or a column of that length fills it. Any other shape is an error. One subscript writes linear, column-major positions: `T(k) = x`, `T(end) = x`, `T(idx) = v`, `T(:) = v`, `T(mask) = x`, `T(T > 0) = 0`. The right-hand side is a scalar or any array with one value per position.

```
U = zeros3(2, 3, 4)
U(:, :, 2) = [1, 2, 3; 4, 5, 6]    # page write
U(2, :, :) = reshape(1:12, 3, 4)   # first-axis slab
U(1, 2, :) = [1; 2; 3; 4]          # fibre, row or column
U(1, 1, 1) = 99                    # element write
U(5) = 7                           # linear: U(1, 3, 1)
U(U > 50) = 0                      # mask
```

Differences from MATLAB:
- A write past the end is an error; MATLAB grows the array. Preallocate with `zeros3`, or build with `cat(3, ...)`.
- `T(i, j) = x` (two subscripts) is an error on a Tensor3; use three subscripts or a linear index. The two-subscript read works.
- `T(:, :, k) = []` deletion is not supported on a Tensor3.

### Arithmetic
```
E = T * 2                    # scalar broadcast
F = T + 10                   # scalar broadcast
G = T .^ 2                   # element-wise

H = ones3(size(T)) + T        # element-wise (same shape)
J = ones3(size(T)) .* T       # element-wise multiply
```
- `T1 * T2` errors — use `.*` for element-wise.
- `Matrix + Tensor3` errors — there is no broadcasting between the two ranks.

### Comparisons, logic, and element-wise math
A `Tensor3` works with the same element-wise operators and functions as a matrix, and the result keeps its `(m, n, p)` shape. The partner is a scalar or a `Tensor3` of the same size; a matrix or vector partner is an error.
```
R = sqrt(X.^2 + Y.^2 + Z.^2);   # X, Y, Z are Tensor3 grids
M = R <= a;                     # conductor mask, 0/1 Tensor3
G = (M > 0) .* (R > 0.5 * a);   # combine masks
A = abs(T); F = floor(T); E = exp(T);
C = min(T, 1); D = max(T, 0);   # two-argument min / max
k = find(R <= a);               # column-major linear indices, the T(:) order
v = T(find(M));                 # gather the masked values
```
- Comparisons (`<`, `<=`, `>`, `>=`, `==`, `!=`), `!`, and `and` / `or` / `xor` return **0/1 doubles**, not a logical: there is no rank-3 logical (the same rule as `cat(3, L, L)`). As an index, a same-size 0/1 Tensor3 is a mask: `T(M)` gathers the selected values as a column and `T(M) = 0` writes them (`T(find(M))` gives the same values as a row).
- Unary functions: `abs`, `sign`, `sqrt`, `exp`, `log`, `log10`, `log2`, `floor`, `ceil`, `round`, `real`, `imag`, `conj`, `angle`, the trig and hyperbolic functions, and `mod(T, m)`. `sqrt` and `log` of a negative entry are complex, as for a matrix.
- `min(T, s)` / `max(T, s)` / `min(T, U)` are element-wise. The reducing forms (`min(T)`, `max(T, [], dim)`) do not take a `Tensor3`.
- `find(T)` returns the column-major linear indices of the nonzero entries. As in MATLAB, `[r, c] = find(T)` gives the row and a column index that runs over the trailing dimensions merged (`c = (k-1)*n + j`), and `[r, c, v] = find(T)` adds the values. For three subscripts use `[i, j, k] = ind2sub(size(T), find(T))`.

### `permute(A, [d1, d2, d3])`
Reorder the axes of a Tensor3. `[d1, d2, d3]` must be a permutation of `[1, 2, 3]`.
```
T = reshape(1:24, 2, 3, 4)
P = permute(T, [2, 1, 3])    # swap rows ↔ cols
size(P)                       # → [3, 2, 4]
```

### `squeeze(A)`
Drop singleton dimensions from a Tensor3. The result's rank depends on how many singletons were removed:
```
squeeze(reshape(1:6, 2, 3, 1))    # → Matrix(2, 3)
squeeze(reshape(1:6, 1, 2, 3))    # → Matrix(2, 3)
squeeze(reshape(1:5, 1, 1, 5))    # → Vector(5)
squeeze(reshape([1], 1, 1, 1))    # → Scalar
```
Non-Tensor3 inputs pass through unchanged.

### `cat(3, A, B, ...)`
Concatenate matrices along the page axis to build a Tensor3 (or grow an existing one). `cat(1, ...)` and `cat(2, ...)` exist for vertical/horizontal matrix concatenation; only `dim == 3` produces a Tensor3.
```
M1 = [1, 2; 3, 4]
M2 = [5, 6; 7, 8]
stacked = cat(3, M1, M2)          # Tensor3(2, 2, 2)
stacked(:, :, 1)                   # → [1, 2; 3, 4]
stacked(:, :, 2)                   # → [5, 6; 7, 8]

# Append another page to an existing Tensor3
more = cat(3, stacked, [9, 10; 11, 12])
size(more)                          # → [2, 2, 3]
```

### `size(A)` / `size(A, dim)` / `ndims(A)` / `numel(A)`
- `size(A)` returns a 3-element vector for Tensor3, `[rows, cols]` for Matrix.
- `size(A, 3)` is valid only for Tensor3.
- `ndims(A)` returns `3` for Tensor3, `2` otherwise (Octave convention — no `ndims == 1`).
- `numel(A)` returns `m * n * p` for Tensor3.

### I/O
```
save("/tmp/T.npy", T)              # NPY preserves the rank-3 shape
T2 = load("/tmp/T.npy")
ndims(T2)                           # → 3
```

See `examples/linalg/tensor3.rlab` for a full runnable demo.

---

## Sparse Vectors & Matrices

Sparse storage keeps only non-zero entries, enabling O(nnz) operations on matrices that would be infeasible in dense form. All indices are 1-based. Sparse matrices participate transparently in arithmetic — mixed sparse+dense pairs auto-promote to dense.

The product of two sparse matrices is sparse, as in MATLAB (`S1 * S2`, `R' * R`, `P' * S * P`; since 0.3.88 — it used to be dense). It is computed row by row without a dense intermediate; entries that cancel to exactly zero are not stored. `sparse * dense` and `dense * sparse` are dense.

### Indexing a sparse matrix
`S(i, j)` with two scalars is the element (a dense scalar). Every other two-subscript selection returns a **sparse** matrix — including a single row `S(k, :)`, a single column `S(:, k)`, empty `S(:, [])`, and multi-row / multi-column blocks — gathered from the stored entries in O(nnz + selected entries) without densifying the whole operator. Subscripts may be vectors, ranges with `end`, `:`, or logical masks, in any order and with repeats, as on a dense matrix. The ordering hint of a `laplacian_*` matrix is not carried over. Use `full(S(k, :))` when a dense row is required.

Symmetric Dirichlet elimination keeps a pinned Laplacian SPD, so Cholesky applies:
```
fr = find(P(:)' == 0);  pr = find(P(:)' > 0);    # free / pinned nodes
Aff = L(fr, fr);  Afp = L(fr, pr);               # both stay sparse
Vf = spsolve(Aff, -(Afp * Vp'), "cholesky");
```

### `sparse(I, J, V, m, n)` / `sparse(A)`
Build a sparse matrix. With four or five arguments, construct an m×n matrix from 1-based row indices `I`, column indices `J`, and values `V` (COO triples). With one matrix/vector argument, convert a dense input to sparse. An entry is stored unless it is an exact zero (`+0` or `-0`); a tiny finite value stays.
```
S = sparse([1, 2, 3], [1, 2, 3], [10, 20, 30], 3, 3)   # diagonal sparse
S = sparse(A)                                            # dense → sparse
```

### `sparsevec(I, V, n)`
Build a sparse vector of length `n` from 1-based indices and corresponding values.
```
sv = sparsevec([1, 5, 10], [1.0, 2.0, 3.0], 10)
```

### `speye(n)`
n×n sparse identity matrix.
```
speye(4)    # → 4×4 sparse identity (4 stored non-zeros)
```

### `spzeros(m, n)`
m×n all-zero sparse matrix (zero stored entries).
```
Z = spzeros(1000, 1000)   # no memory for entries
```

### `spdiags(V, D, m, n)`
Build a sparse matrix from diagonal vectors. Each column of `V` is placed on diagonal `D[k]` of the result: `D=0` is the main diagonal, `D>0` is super-diagonal, `D<0` is sub-diagonal.
```
V = [1,1,1; 2,2,2; 3,3,3]
D = [-1, 0, 1]
S = spdiags(V, D, 3, 3)    # tridiagonal
```

### `sprand(m, n, density)`
Random sparse matrix with approximately `density × m × n` non-zero entries. Values are drawn from `[0, 1)`.
```
S = sprand(100, 100, 0.01)   # ~100 non-zeros in a 100×100 sparse matrix
```

### `spsolve(A, b)` / `spsolve(A, b, mode)` / `spsolve(A, b, mode, ordering)`

Solve the linear system `A·x = b` where `A` is sparse. The optional `mode` is `"auto"` (default), `"cholesky"`, or `"lu"`. The optional `ordering` is `"auto"` (default), `"identity"` (alias `"natural"`), `"amd"`, or `"nd"`. `A \ b` on a square sparse `A` runs the same `"auto"` path.

- **`"auto"`** — the same order of tries as MATLAB's sparse `\`:
  1. `A` Hermitian with a positive real diagonal → sparse Cholesky.
  2. `A` not Hermitian, but it has rows whose only nonzero is the diagonal (the rows `pin_dirichlet` writes) and the block left after removing them is Hermitian → each such unknown is `b(k) / A(k, k)`, its column moves to the right-hand side, and the remaining block is solved by sparse Cholesky. MATLAB's LU (UMFPACK) removes these singletons the same way.
  3. Otherwise, or when a Cholesky pivot is not positive → sparse LU with partial pivoting on the whole matrix.

  Every path is a direct solve and stays sparse end-to-end.
- **`"cholesky"`** — steps 1 and 2 only. Returns an error if `A` (or the block left after step 2) is not Hermitian positive definite. Before 0.3.85 this mode did not check symmetry and returned a wrong answer for a non-Hermitian `A`.
- **`"lu"`** — step 3 only.

**Ordering.** The optional fourth argument selects the fill-reducing permutation:
- **`"auto"`** (default) — nested dissection or the natural order, whichever predicts the smaller factor of the pattern of `A + A^T` (a band keeps the natural order; a 2-D or 3-D grid gets nested dissection). The same rule for Cholesky and LU, and the `laplacian_*` builders' `ordering_hint` is not consulted (MATLAB's `\` also picks its own ordering). For LU with partial pivoting the prediction is an estimate.
- **`"identity"`** (alias `"natural"`) — natural order. No fill on a band; heavy fill on 2-D and 3-D grids.
- **`"amd"`** — basic minimum degree on the symmetric pattern of `A + A^T`. Its pivot search is O(n²), so it is slow past ~10⁴ unknowns.
- **`"nd"`** — nested dissection on the pattern of `A + A^T` (level-set bisection). On the Lesson 18 41³ sphere the Cholesky factor has 4.6 M entries with `"nd"` and 20.8 M with the natural order.

**Result shape.** The solution is an `n×1` column, as MATLAB's `\` returns, whatever the shape of `b` (`spsolve` also takes a row or 1-D `b`). A 1×1 system gives a scalar. Before 0.3.86 sparse `\` and `spsolve` returned a 1-D vector; code that transposed it (`x'`, `x.'`, `transpose(x)`) to get a column now gets a row — drop the transpose. Mixing that row with a column (`norm(x' - y)`, `zeros(1, N) - x`) broadcasts to an `N×N` matrix without an error, so check for it. `size(x)` is now `[n, 1]`, and `for v = x` errors (loop over `x.'`). `x(:)`, `x(k)`, `length(x)`, and `reshape(x, ny, nx)` work either way.

Dense `Value::Matrix` input dispatches through the legacy dense-Gaussian-elimination fallback; users who want the sparse paths on a dense matrix should call `sparse(A)` first.

The sparse paths are the scaling fix for grid-style assemblies. A 100×100 Lesson-05 grid produces a $10^4 \times 10^4$ sparse matrix; the old dense fallback densified it (~800 MB) and ran Gaussian elimination at $O(N^3)$. The Cholesky and LU paths stay sparse and, with nested dissection, keep the factor near $O(N \log N)$ entries on a 2-D grid ($O(N^{1.5})$ in natural order), so they scale to grids an order of magnitude larger.

**Real-vs-complex auto-routing.** When every entry of `A` has imaginary part below $10^{-12}$, the solve uses the real-only (`f64`) factorization, which is roughly 4× faster than the complex (`Complex<f64>`) path; otherwise the complex path runs. A complex `b` with a real `A` is solved as two real solves (real and imaginary parts), since 0.3.85; it used to be an error.

⚠️ **Shaping a complex RHS:** `'` is a *conjugating* transpose. `b = src(:)'` silently conjugates a complex source — the solve succeeds and the answer is quietly wrong. `src(:)` is already a column (since 0.3.75): use `b = src(:)`.

```
x = spsolve(A, b)                       # auto-detect
x = spsolve(A, b, "cholesky")           # force SPD path
x = spsolve(A, b, "lu")                 # force sparse LU

# Canonical Poisson solve. -L is SPD, so auto picks Cholesky.
nx = 50; ny = 50;
L = laplacian_2d(nx, ny);
rhs = ones(nx*ny, 1);
v = spsolve(-L, rhs);

# Indefinite assembly. Auto routes through sparse LU.
A = [1, 2; 2, 1];                       # eigenvalues 3, -1
x = spsolve(sparse(A), [1; 1]);         # → [1/3; 1/3]  (2×1)
```

**Implementation notes.**
- Cholesky: supernodal multifrontal factor (relaxed supernodes, dense blocked panels, independent subtrees and large blocks on the thread pool; the factor has the same bits for every thread count) when the factor has at least about $2 \times 10^6$ flops and supernodes average 4 or more columns; otherwise the Davis up-looking algorithm (Davis, *Direct Methods for Sparse Linear Systems*, ch. 4). `[R, p] = chol(S)` on a matrix that is not positive definite always uses the up-looking algorithm, which continues past the failed pivot.
- LU: Davis Gilbert-Peierls algorithm with partial pivoting (ch. 6), default tolerance 0.1.
- Orderings: `NestedDissectionOrdering` is level-set bisection from a pseudo-peripheral node (George & Liu, ch. 8); `SpdAutoOrdering` compares its symbolic fill with the natural order's. `AmdOrdering` is a basic minimum-degree heuristic on the symmetric pattern of $A + A^T$; Davis-style external-degree refinement (ch. 7) is deferred.
- Row singletons: `RowSingletonSplit` / `ReducedChol` in `rustlab_core::sparse_solve::singleton`. Pinned unknowns are exactly `b(k) / A(k, k)`.

The pivot tolerance, real-vs-complex thresholds, and orderings are all sized for the curriculum's typical inputs; users who need different defaults can build the factorizations directly via `rustlab_core::sparse_solve` from Rust. For a full design walkthrough — dispatch chain, ordering hints, factor reuse, the underlying Davis algorithms — see `docs/sparse_solve.md`.

### `chol(A)`, `[R, p] = chol(A)`, `[R, p, P] = chol(A)`

Cholesky factor, MATLAB's `chol`. Sparse and dense `A` give the same factor; a sparse `A` returns a sparse factor (since 0.3.88 — it used to return a handle, see the migration note below).

| Call | Returns |
|---|---|
| `R = chol(A)` | Upper triangular `R` with `R' * R = A`. Errors when `A` is not positive definite. |
| `L = chol(A, "lower")` | Lower `L` with `L * L' = A`, from the lower triangle. `"upper"` is the default. |
| `[R, p] = chol(A)` | No error: `p = 0` on success, otherwise the 1-based pivot that was not positive. |
| `[R, p, P] = chol(S)` | Sparse `S` only. Fill-reducing permutation matrix `P` with `R' * R = P' * S * P`. |
| `[R, p, q] = chol(S, "vector")` | The permutation as a `1×n` row `q`: `R' * R = S(q, q)`. `"matrix"` is the default. |
| `[R, p, P] = chol(S, ordering)` | rustlab extension: `"auto"` (default), `"nd"`, `"amd"`, `"natural"` / `"identity"` select `P`. Only with three outputs. |

Options may come in any order (`chol(S, "lower", "vector")`). With `"lower"`, every identity uses `L * L'` and `L` is `R'`.

- **Which triangle.** `chol` reads only the upper triangle (`"lower"`: the lower one) and assumes `A` is Hermitian; symmetry is not checked, as in MATLAB. A diagonal entry that is not real fails that pivot. Complex Hermitian positive definite `A` works.
- **Failure.** With one output a pivot that is not positive is an error. `[R, p]` returns `p > 0` instead. A dense `R` is then the leading `q × q` factor (`q = p − 1`); a sparse `R` is `q × n` (`L` with `"lower"` is `n × q`), and `R' * R` agrees with `A` on the first `q` rows and columns, as MATLAB documents. With `P`, the same holds for `P' * S * P`.
- **Permutation.** One- and two-output `chol(S)` factor `S` in its own order, as MATLAB does, so a 2-D or 3-D grid can fill in heavily: the natural-order factor of a 30×30 Laplacian has 1.6× the entries of the permuted one, a 9³ Laplacian 2.1×, a 25³ one 4.7× (9.4 M against 2.0 M, 2.8 s against 0.4 s). Ask for `P` to get the fill-reducing order. The default ordering is nested dissection or the natural order, whichever predicts the smaller factor (`SpdAutoOrdering`); MATLAB uses AMD, so `P` and `R` differ from MATLAB's but satisfy the same identity.
- **Using `R`.** `R \ b` and `R' \ b` are triangular solves (sparse `\` detects triangular and diagonal matrices), so `x = P * (R \ (R' \ (P' * b)))` costs two substitutions. `R' \ b` and `R.' \ b` with `R` in the workspace never form the transpose: the solve runs on `R`'s rows (conjugated for `'`), with the same result as solving with an explicit `Rt = R'`. Sparse products stay sparse (`R' * R`, `P' * S * P`).
- **Cost.** `R` is a COO sparse matrix with complex entries, 32 bytes per entry against 16 in the internal real factor `decomposition` keeps. On a 41³ Laplacian (68,921 unknowns, 15.9 M factor entries): `[R, p, P] = chol(S)` 7.2–7.6 s and 509 MB for `R` (peak 0.8 GB, while `chol` builds `R`), the idiom 0.32 s per solve; `decomposition(S, "chol")` 5.8–6.4 s, 316 MB peak, 0.05 s per `dS \ b`. To solve more than once with the least memory, keep a `decomposition`.
- **Dense `A`.** `chol(4)` is `2`. `[R, p, P]` needs a sparse matrix (`chol(sparse(A))`). `chol` does not remove row singletons: on a `pin_dirichlet` operator use `A \ b`, `spsolve`, or `decomposition(A)`.

```
S = -1 * laplacian_2d(30, 30);           % SPD, 900 unknowns
b = ones(900, 1);
R = chol(S);                              % R' * R = S
[R, p, P] = chol(S);                      % R' * R = P' * S * P, p = 0
x = P * (R \ (R' \ (P' * b)));           % same as S \ b
[R, p, q] = chol(S, "vector");            % R' * R = S(q, q)
[R, p] = chol(S - 10 * speye(900));       % indefinite: no error, p > 0
```

**Migration from the 0.3.87 handle.** `F = chol(S); x = solve(F, b)` now passes a sparse matrix to `solve`, which errors and names these replacements:

```
x = S \ b;                                   % one solve
dS = decomposition(S, "chol"); x = dS \ b;   % factor once, solve many (the old handle)
[R, p, P] = chol(S); x = P * (R \ (R' \ (P' * b)));
```

Printing `chol(S, "nd")` to see the factor size becomes `[R, p, P] = chol(S, "nd"); nnz(R)`.

### `decomposition(A)` / `decomposition(A, type)` / `dA \ b`

MATLAB's `decomposition`: factor `A` once, then solve with `dA \ b` as many times as needed. This is the reusable factor that a sparse `chol(S)` handle used to be.

- `type` — `"auto"` (default: the factor `A \ b` would use), `"chol"`, `"lu"`, or `"qr"` (dense only; the auto choice for a rectangular dense `A`). `decomposition(A, "chol", "lower")` reads the lower triangle; `"upper"` is the default.
- `dA \ b` — `b` may have several columns. One column gives `n×1`, as `\` does. A real factor takes a complex `b` (two real solves). `b / dA` works for a `"chol"` decomposition (`A` is Hermitian).
- `dA.Type` — `"chol"`, `"lu"`, `"qr"`, `"triangular"`, or `"diagonal"`. `dA.MatrixSize` — `[m, n]`. `class(dA)` is `"decomposition"`.
- Sparse `"auto"` takes the same path as sparse `\`, including the `pin_dirichlet` reduction (`Type` is `"chol"`). Sparse `"chol"` mirrors the chosen triangle, uses the fill-reducing ordering, and errors when the matrix is not positive definite. Sparse `"lu"` is the threshold-0.1 LU with the automatic ordering.
- `solve(dA, b)` is the same as `dA \ b`.

```
L = -1 * laplacian_2d(100, 100);          % SPD
dL = decomposition(L, "chol");            % factor once
for k = 1:50
  v = dL \ randn(10000, 1);               % per-frame solve
  imagesc(reshape(v, 100, 100));
  frame
end
saveanim("sweep.html");
```

### `lu(A)` / `lu(A, ordering)`, `solve(F, b)`

`lu(A)` on a sparse matrix factors it as `P·L·U` with partial pivoting (threshold 0.1) and returns an opaque handle; `solve(F, b)` runs the cached triangular solves on a right-hand side. The optional `ordering` matches `spsolve`'s: `"auto"` (default; nested dissection or the natural order by predicted fill), `"identity"` / `"natural"`, `"amd"`, or `"nd"`. `solve(F, b)` returns a 1-D vector, and a real factor refuses a complex `b` (unlike `\` and `decomposition`). `solve` also accepts a `decomposition`. A sparse matrix as the first argument of `solve` is an error that names the `chol` migration above.

A dense matrix takes the other form. `[L, U, P] = lu(A)` returns a unit lower `L`, an upper `U`, and a permutation matrix with `P * A = L * U`. `[L, U, p] = lu(A, "vector")` returns the same factors with a 1-based permutation row (`size(p)` is `[1, n]`, matching MATLAB's `1×n` `whos` line), and `A(p, :) = L * U`. `[L, U] = lu(A)` absorbs that permutation into `L`, so `L * U = A`. One output of a dense `lu` is an error; a factor handle is only for a sparse matrix. Asking for `[L, U, P]` of a sparse matrix is an error — use `lu(full(A))`.

```
A = sparse([1+j, 2; 3, 4-j]);
F = lu(A);
x1 = solve(F, [1; j]);
x2 = solve(F, [j; 1]);
```

### `pcg(A, b)` / `pcg(A, b, tol, maxit, M1, M2, x0)` / `[x, flag, relres, iter, resvec] = pcg(...)`

Preconditioned conjugate gradients for a Hermitian positive definite `A`, MATLAB's `pcg`. An iterative solve: the answer is accurate to `tol`, not to roundoff, and `A \ b` stays the direct solve.

- `A` — a square matrix (sparse or dense) or a function handle `afun` with `afun(x) = A*x`.
- `b` — a column of length `n` (a 1-D vector is accepted; a `1×n` row is an error, as in MATLAB).
- `tol` — relative tolerance, default `1e-6`. Convergence is `norm(b - A*x) <= tol * norm(b)`, checked on the true residual. A `tol` at or below `eps` is raised to `eps`, and one at or above 1 is lowered to `1 - eps`, each with a warning.
- `maxit` — iteration limit, default `min(n, 20)`.
- `M1`, `M2` — the preconditioner `M = M1*M2`, applied as `M2 \ (M1 \ r)`. Each is a matrix or a function handle `mfun(r) = M \ r`. A triangular or diagonal matrix (such as `ichol`'s `L` and `L'`, or `spdiags(diag)`) is solved by substitution; any other matrix is factored once by the same Cholesky / LU choice as sparse `\`.
- `x0` — initial guess, default zeros.

`[]` in any position takes the default. The result `x` is an `n×1` column (real storage when every imaginary part is zero; a 1×1 system gives a scalar).

| `flag` | Meaning |
|---|---|
| 0 | Converged: `relres <= tol` |
| 1 | `maxit` iterations without converging |
| 2 | A preconditioner solve was not finite (`M` ill conditioned or singular) |
| 3 | Stagnated: two consecutive iterates were the same, or the true residual could not reach `tol` after the recursive one did |
| 4 | A scalar (`rho`, `beta`, `p'*A*p`, `alpha`) became zero, infinite, or `p'*A*p <= 0` (`A` indefinite) |

`relres` is `norm(b - A*x) / norm(b)` of the returned `x`; `iter` is the iteration that produced it; `resvec` is an `(iter+1)×1` column of residual norms with `resvec(1) = norm(b - A*x0)` (one entry shorter for flags 2 and 4). When `flag ≠ 0`, `x` is the iterate with the smallest residual seen, so `iter` can be less than the number of iterations run. A zero `b` returns `x = 0`, `flag = 0`, `relres = 0`, `iter = 0`, `resvec = 0`.

**Messages (MATLAB's rule).** With fewer than two outputs, `pcg` prints one line: `pcg converged at iteration N to a solution with relative residual R.` on stdout when it converges, or a `warning: pcg stopped at iteration N without converging to the desired tolerance T because …` on stderr when it does not. Asking for `flag` (`[x, flag] = pcg(...)`) prints nothing, so scripts and notebooks that check `flag` stay quiet.

**Real vs complex.** Real `A`, `b`, `x0`, and matrix preconditioners run in real arithmetic. A complex value, or any function handle, runs in complex arithmetic (conjugated inner products, so complex Hermitian `A` works).

**Symmetry.** `pcg` does not check that `A` is Hermitian (neither does MATLAB). A `pin_dirichlet` operator is not symmetric (pinned rows, columns left in place); `pcg` often still converges on one (31³ sphere: 114 iterations to 1e-10), but nothing guarantees it — use `A \ b`, which removes the pinned rows exactly, or solve the free block.

```
n = 41; N = n^3;
A = -1 * laplacian_3d(n, n, n);            % SPD 7-point Poisson
b = rand(N, 1);

x = pcg(A, b, 1e-8, 500);                  % prints "pcg converged at iteration 147 ..."
[x, flag, relres, iter] = pcg(A, b, 1e-8, 500);              % silent

L = ichol(A);                              % IC(0) preconditioner
[x, flag, relres, iter] = pcg(A, b, 1e-8, 500, L, L');       % 48 iterations

M = spdiags(6 * ones(N, 1), 0, N, N);      % Jacobi
[x, flag] = pcg(A, b, 1e-8, 500, M);

afun = @(v) A * v;                         % matrix-free operator
[x, flag] = pcg(afun, b, 1e-8, 500, @(r) r / 6);
```

On the 41³ Poisson grid above (68,921 unknowns, release build), sparse `A \ b` takes 5.4 s; `pcg` to `tol = 1e-8` takes 0.11 s unpreconditioned (147 iterations), 0.16 s with `ichol` (0.05 s factor + 0.11 s, 48 iterations), and 0.14 s with `ichol(A, struct("michol", "on"))` (39 iterations). See `docs/sparse_solve.md` § Iterative solves.

### `L = ichol(A)` / `L = ichol(A, opts)`

Incomplete Cholesky factorization of a sparse Hermitian positive definite `A`, MATLAB's `ichol`: a sparse lower-triangular `L` with a real positive diagonal and `L*L' ≈ A`, for use as a `pcg` preconditioner (`pcg(A, b, tol, maxit, L, L')`). Only the lower triangle of `A` is read. `A` must be sparse (a dense matrix is an error, as in MATLAB). The factorization is in the natural order of `A`.

`opts` is a struct with any of these fields (unknown fields are an error):

| Field | Values | Default | Meaning |
|---|---|---|---|
| `type` | `"nofill"`, `"ict"` | `"nofill"` | `"nofill"` is IC(0): `L` keeps the pattern of `tril(A)`, and `L*L'` equals `A` on that pattern. `"ict"` is threshold dropping |
| `droptol` | ≥ 0 | 0 | `"ict"` only: an off-diagonal `L(i,j)` is dropped when `abs(L(i,j)) < droptol * norm(A(j:end, j), 1)`. `droptol = 0` keeps everything, which is the complete Cholesky factor |
| `michol` | `"on"`, `"off"` | `"off"` | Modified incomplete Cholesky: every dropped entry is added to the diagonal so that `L*L'*e = A*e` (row sums kept). Real matrices only; a complex `A` with `michol = "on"` is an error |
| `diagcomp` | ≥ 0 | 0 | Factor `A + diagcomp * diag(diag(A))`. Use it when IC breaks down on a matrix that is not an M-matrix |
| `shape` | `"lower"`, `"upper"` | `"lower"` | `"upper"` reads the upper triangle and returns `R = L'` with `R'*R ≈ A` |

A pivot that is not real positive (an indefinite matrix, a missing diagonal, or an IC breakdown) is an error: `ichol: encountered a nonpositive pivot at column k`. Try `diagcomp > 0` or `michol = "on"`.

```
A = -1 * laplacian_2d(100, 100);
L  = ichol(A);                                              % IC(0)
L2 = ichol(A, struct("type", "ict", "droptol", 1e-3));      % more fill, fewer pcg iterations
L3 = ichol(A, struct("michol", "on"));                      % modified IC(0)
L4 = ichol(A, struct("diagcomp", 0.1));                     % shifted
R  = ichol(A, struct("shape", "upper"));                    % R = L'
[x, flag, relres, iter] = pcg(A, ones(10000, 1), 1e-8, 500, L2, L2');
```

### `laplacian_2d(nx, ny [, dx, dy] [, bc])`

Sparse 5-point Laplacian stencil on a uniform `nx × ny` grid. Returns an `(nx·ny) × (nx·ny)` sparse matrix `L` approximating $+\nabla^2$. Sign convention: Poisson $\nabla^2 V = -\rho/\varepsilon_0$ solves as `V = spsolve(L, -rho/eps0)`.

**Node ordering — column-major.** `V(i, j) → k = (j-1)*ny + i` (1-based). This matches rustlab's `reshape(V_flat, ny, nx)` and `V_grid(:)` convention so state vectors and grids round-trip without transposes. The third argument of `ij2k` / `k2ij` is `ny`, not `nx`. The same index is `sub2ind([ny, nx], i, j)`.

**Boundary conditions.** The optional trailing string argument selects:
- `"dirichlet"` (default) — homogeneous Dirichlet (`V = 0` outside the grid). Cells at the grid edge have the same diagonal (`-2/dx² - 2/dy²`) as interior cells but skip the cross-boundary off-diagonal entries. For non-zero Dirichlet values, encode them in the right-hand side.
- `"neumann"` — homogeneous Neumann (zero normal flux). Boundary cells absorb the missing direction's coefficient back into the diagonal — for a four-side Neumann grid the corner diagonal becomes `-(1/dx² + 1/dy²)`. Constants are in the null space, so the resulting linear system is singular: pin one cell (zero a row, set its diagonal to 1, and pin the corresponding RHS) before calling `spsolve`.
- `"periodic"` — wrap. Edge cells point to their wrap-around neighbours. Constants are in the null space; the same row-pinning idiom applies.

```
# Default unit spacing, Dirichlet
L = laplacian_2d(nx, ny)

# Anisotropic grid
L = laplacian_2d(nx, ny, dx, dy)

# Neumann boundaries on the same grid
L = laplacian_2d(nx, ny, dx, dy, "neumann")

# Periodic boundaries (Brillouin-zone-style wrap)
L = laplacian_2d(nx, ny, "periodic")

# Canonical Poisson solve for a point source at the grid centre
nx = 32; ny = 24;
L = laplacian_2d(nx, ny);
rho = zeros(ny, nx);
rho(ny/2, nx/2) = 1.0;
V = spsolve(L, -rho(:));
V_grid = reshape(V, ny, nx);
```

### `laplacian_1d(n [, dx] [, bc])`

Sparse tridiagonal Laplacian on a length-`n` 1-D grid. Returns an `n × n` sparse matrix approximating `+d²/dx²`. The `bc` argument is the same string-form selector as `laplacian_2d`.

```
L = laplacian_1d(100)                          # Dirichlet, dx=1
L = laplacian_1d(100, 0.01, "periodic")        # periodic with explicit spacing
```

### `laplacian_3d(nx, ny, nz [, dx, dy, dz] [, bc])`

Sparse 7-point Laplacian on an `nx × ny × nz` uniform grid. Returns an `(nx·ny·nz) × (nx·ny·nz)` sparse matrix.

**Node ordering — column-major-of-pages.** `V(i, j, kk) → k = ((kk-1)*nx + (j-1))*ny + i` (1-based). Axis 0 = y (rows), axis 1 = x (cols), axis 2 = z (pages) — the `Tensor3` convention. The `ijk2k` / `k2ijk` helpers handle the round-trip; their last two arguments are `ny` and `nx`.

```
L = laplacian_3d(8, 8, 8)                              # Dirichlet, unit spacing
L = laplacian_3d(8, 8, 8, "neumann")                   # Neumann, unit spacing
L = laplacian_3d(8, 8, 8, 0.1, 0.1, 0.05)              # anisotropic
L = laplacian_3d(8, 8, 8, 0.1, 0.1, 0.05, "periodic")  # periodic anisotropic
```

### `laplacian_eps_2d(eps_map [, dx, dy] [, bc])`

Variable-coefficient Laplacian `∇·(ε∇V)` on a 2-D uniform grid via flux-conservative discretization with harmonic-mean half-cell coefficients:

$$\varepsilon_{i,j+1/2} = \frac{2\,\varepsilon(i,j)\,\varepsilon(i,j+1)}{\varepsilon(i,j) + \varepsilon(i,j+1)}$$

The harmonic mean is the physically correct face-coefficient choice for piecewise-uniform media. Between two adjacent nodes the flux crosses the two half-cells in series, and the harmonic mean is the exact series composition of the two half-cell coefficients — when a material interface lies on a cell face, the scheme reproduces the piecewise-linear interface solution exactly. An arithmetic mean is equally flux-conservative but mis-weights the interface cell, leaving an O(h) accuracy error in quantities like capacitance and voltage division.

`eps_map` is shape `(ny, nx)` matching `meshgrid` / `imagesc`. Real or complex entries (lossy materials are common in FDFD-style problems). Setting `eps_map ≡ 1` reduces this to the constant-coefficient `laplacian_2d`. The same `bc` selector is supported.

```
# Dielectric slab in vacuum: half the grid has eps=4
eps = ones(ny, nx);
eps(:, 1:nx/2) = 4.0;
L = laplacian_eps_2d(eps, dx, dy);

# Magnetostatic 1/mu form: pass 1./mu_map
A = laplacian_eps_2d(1.0 ./ mu_map, dx, dy);

# Lossy material with imaginary eps
eps_lossy = 4.0 - 0.1 * j * ones(ny, nx);
L = laplacian_eps_2d(eps_lossy, dx, dy);
```

### `laplacian_eps_3d(eps_map [, dx, dy, dz] [, bc])`

The 3-D form of `laplacian_eps_2d`: `∇·(ε∇V)` on a uniform grid with a 7-point stencil and the same harmonic-mean face coefficients on all six faces of each cell. Returns an `(ny·nx·nz) × (ny·nx·nz)` sparse matrix.

`eps_map` is a `Tensor3` of shape `(ny, nx, nz)` — axis 0 = y (rows), axis 1 = x (cols), axis 2 = z (pages), the same layout as `zeros3` and `meshgrid`-style grids. Node ordering is the `laplacian_3d` one: `V(i, j, kk) → k = ((kk-1)*nx + (j-1))*ny + i`, so `V(:)` / `reshape(V, ny, nx, nz)` and `ijk2k` / `k2ijk` (last two arguments `ny`, `nx`) round-trip. Note that `laplacian_3d` takes its sizes as `(nx, ny, nz)`, while this builder reads them from the tensor.

Each axis needs at least 2 nodes; a 2-D map is an error that points to `laplacian_eps_2d`. Entries may be real or complex (lossy media). The `bc` selector is the same as `laplacian_3d`: `"dirichlet"` (default; ghost cell 0, so a boundary face still subtracts the cell's own ε from the diagonal), `"neumann"` (no boundary flux; constants are in the null space), `"periodic"` (wrap; constants in the null space). A uniform `eps_map ≡ c` gives exactly `c * laplacian_3d(nx, ny, nz, dx, dy, dz, bc)`. With real ε the matrix is symmetric and negative semidefinite. A face between two cells whose ε sums to zero is left out.

The result carries the `Identity` ordering hint, like the other Laplacian builders. Since 0.3.85 `\` and `spsolve` no longer read it; `"auto"` picks nested dissection or the natural order by predicted fill.

```
# Two-layer parallel-plate capacitor: plates on the bottom and top pages
ny = 4; nx = 5; nz = 13; dz = 0.25e-3;
eps = 4 * ones3(ny, nx, nz);
eps(:, :, 1:6) = 25;                         # lower dielectric
L = laplacian_eps_3d(eps, 1e-3, 2e-3, dz, "neumann");
plates = zeros3(ny, nx, nz);
plates(:, :, 1) = 1;  plates(:, :, nz) = 1;
np = ny * nx;
[A, b] = pin_dirichlet(L, zeros(ny*nx*nz, 1), plates, [ones(1, np), zeros(1, np)]);
V = reshape(spsolve(A, b), ny, nx, nz);
```

### `laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy] [, bc])`

The 2-D frequency-domain stretched-coordinate PML (SC-PML) operator

$$\frac{1}{s_x^e}\,\partial_x \frac{1}{s_x^h}\,\partial_x + \frac{1}{s_y^e}\,\partial_y \frac{1}{s_y^h}\,\partial_y$$

on the grid of `laplacian_2d`: rows index y, columns index x, node ordering `k = (j-1)*ny + i`. Returns an `(nx·ny) × (nx·ny)` sparse complex matrix. Adding `k0² ε` on the diagonal gives the TMz Helmholtz operator with a PML wherever the stretch is not 1 (Rumpf ch. 5; Taflove & Hagness ch. 7). This is the time-harmonic operator; the time-domain absorber is `fdtd_cpml`.

`sx_e` and `sx_h` have `nx` entries, `sy_e` and `sy_h` have `ny` (rows or columns, real or complex, nonzero and finite). `s_e(j)` is the stretch at cell `j`; `s_h(j)` is the stretch on the face between cells `j` and `j+1`. Row `k` has `A(k, k±ny) = 1/(sx_e(j)·sx_h(face)·dx²)`, `A(k, k±1) = 1/(sy_e(i)·sy_h(face)·dy²)`, and minus their sum on the diagonal. `scpml_stretch` builds the vectors.

The `bc` selector says what happens at the outer faces:
- `"dirichlet"` (default, like the other builders): the ghost cell is 0; the outer face stays on the diagonal with the boundary cell's own `s_e` as its stretch (as `laplacian_eps_2d` uses the cell's own ε). `sx_h(nx)` and `sy_h(ny)` are not read.
- `"neumann"`: the outer face is dropped from the off-diagonal and the diagonal (zero flux). This is exactly the assembly of `rustlab_em`'s `fdfd_tmz_pml_2d`.
- `"periodic"`: wraps; `s_h(n)` is the face between the last and first cell. Useful for a PML on one axis only.

With every stretch equal to 1 the result is `laplacian_2d(nx, ny, dx, dy, bc)` (bit for bit at unit spacing, to rounding otherwise). The matrix is not symmetric, but `diag(sx_e(j)·sy_e(i)) * A` is complex symmetric (transpose, no conjugate). Under `"neumann"` and `"periodic"` constants are in its null space. The result carries the `Identity` ordering hint like the other Laplacian builders; `\` uses LU on it.

The dedicated builder, rather than a stretch option on `laplacian_eps_2d`, is deliberate: `laplacian_eps_2d` averages one cell-centred field onto faces with a harmonic mean, while SC-PML needs separate per-axis values sampled on the cell grid and on the face grid (a cell profile averaged onto faces leaves a far larger reflection off the PML's inner edge).

```
c0 = 299792458; eps0 = 1 / (1.25663706212e-6 * c0^2);
omega = 2*pi*3e9; h = c0 / 3e9 / 12; n = 101; npml = 16;
[se, sh] = scpml_stretch(n, npml, 4*eps0*c0/h, omega);
L = laplacian_scpml_2d(se, sh, se, sh, h, h, "neumann");
A = L + (omega/c0)^2 * speye(n*n);     # add epsr(:) via spdiags for a dielectric
b = zeros(n*n, 1);  b(ij2k(51, 51, n)) = 1 / h^2;
E = reshape(A \ b, n, n);
```

See `examples/pde/scpml_point_source.rlab`: across a 16-cell layer `|E|` drops 125.7 dB, and the interior agrees with a 181×181 box to −107 dB (+2.7 dB with no PML).

### `[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega [, order])`

SC-PML stretch factors `s = 1 + jσ/(ω ε0)` for a polynomial conductivity profile of `npml` cells at both ends of an axis of `n` cells, as `1×n` rows for `laplacian_scpml_2d`. With 1-based cell `i`, `σ_e(i) = sigma_max·(max(xl, 0)^m + max(xr, 0)^m)` with `xl = (npml − i + 1)/npml` and `xr = (i − (n − npml))/npml`: the outermost cells carry `sigma_max` and the interior is exactly 1. `s_h` is the same profile half a cell further on (the face between `i` and `i+1`; `s_h(n)` is the outer wall face). `order` `m` defaults to 3. `ε0 = 1/(μ0 c0²)` (CODATA 2018, the FDTD value). One output returns `s_e`.

This is `rustlab_em`'s `pml_sigma_profile` / `pml_sigma_profile_h` / `pml_stretching_factor`; those hard-code `ε0 = 8.854187817e-12`, so the imaginary parts differ by about 1.4e-10 relative. `sigma_max ≈ 4·ε0·c0/h` with `npml` 16–20 is a good start. Errors when `2·npml > n`, `sigma_max < 0`, or `omega` / `order` is not positive.

```
[se, sh] = scpml_stretch(80, 16, 4*eps0*c0/h, omega);
```

### `pin_dirichlet(A, b, mask_or_indices, values)` / `pin_dirichlet(..., "scale", s)`
Enforce Dirichlet boundary values on a linear system: for every pinned cell `k`, row `k` of `A` is replaced with `d_k` on the diagonal and 0 elsewhere (the whole row, so it is also correct for wide-row operators like `laplacian_eps_2d`), and `b(k)` is set to `d_k · value`. `spsolve(A, b)` or `A \ b` then reproduces the boundary potential while the operator acts everywhere else.

**Solving a pinned system.** Column `k` is left in the neighbours' rows (as a MATLAB row replacement would), so the pinned `A` is not symmetric even when the operator was. Since 0.3.85, `A \ b` and `spsolve(A, b)` recognise the pinned rows, set those unknowns to `b(k) / d_k` exactly, and solve the remaining symmetric block by sparse Cholesky. On `rustlab_em` Lesson 18's 41³ sphere this is 1.3 s instead of 27 s for the LU the non-symmetric matrix used to get. `chol(A)` does not do this (it reads only the upper triangle), and `pcg(A, b)` sees a non-symmetric matrix that CG theory does not cover; use `\` or `spsolve`.

**Row scale.** By default (`"scale", "auto"`) `d_k` is the magnitude of the original diagonal `|A(k, k)|`; if that is 0, the largest `|A(k, :)|`; if the row is empty, 1. The solution is the same as with an identity row in exact arithmetic, but the pinned row stays the same size as its neighbours. With a diagonal of 1 next to stencil entries of size `ε/h²` (`1e8` at `h = 0.1 mm`), a sparse LU (`spsolve(A, b, "lu")`, or 0.3.84 and earlier) pivots on the large entries in the pinned column and the pinned values drift: a conductor at 1 V came back at `1 ± 1.2e-7` at `h = 1e-4`. With the default scale it comes back exact. The `\` / `spsolve` auto path since 0.3.85 returns pinned values exactly at any scale. `"scale", s` with a positive number uses `d_k = s` for every pinned row; `"scale", 1` is the identity row of 0.3.68 and earlier.

- `mask_or_indices` — either a mask on the grid (matrix or 3-D tensor whose element count equals the operator size; nonzero = pin; linearized column-major, matching `ij2k`/`ijk2k` and the `laplacian_*` node ordering), or a vector of 1-based linear indices.
- `values` — a scalar (broadcast to every pin) or a vector aligned with the mask's column-major nonzeros / the index list.
- `A` — sparse (the `laplacian_*` ordering hint survives) or dense; must be square.
- `b` — vector or 1×n / n×1 matrix; container and orientation are preserved.
- Both outputs must be bound: `[A, b] = pin_dirichlet(...)`. A single-output call is an error — silently dropping the modified `b` would corrupt the physics.
- Pinning twice with the default scale is safe: the second call reads the already-scaled diagonal.
- **Rewriting `b` after pinning.** With the default scale, `b(k)` on a pinned row holds `d_k · value`, not `value`. A script that pins once and then writes its own right-hand side on pinned rows (`b(k) = 1` to drive one conductor of a capacitance matrix, then `spsolve`) must either pin with `"scale", 1` or write `b(k) = d_k · value` (`d_k = A(k, k)` after the call). Otherwise the pinned potential is `value / d_k`: in `rustlab_em` Lesson 15 the capacitance C′ came out about 13.7× too low. Passing the drive values to `pin_dirichlet` itself is always correct.

```
# Parallel plates at ±5 V on an ny×nx grid:
A = laplacian_2d(nx, ny);
b = zeros(nx*ny, 1);
[A, b] = pin_dirichlet(A, b, top_plate, 5.0);
[A, b] = pin_dirichlet(A, b, bot_plate, -5.0);
V = reshape(A \ b, ny, nx);        # or spsolve(A, b)
```

### `ij2k(i, j, ny)`

Column-major grid-to-flat index conversion (1-based). Returns `(j-1)*ny + i`. The third argument is `ny` (row count), not `nx` — this matches the `laplacian_2d` ordering. For a size vector rather than separate `ny` / `nx` arguments, use `sub2ind` / `ind2sub`.

```
k = ij2k(3, 4, 6)     # → (4-1)*6 + 3 = 21
```

### `k2ij(k, ny)`

Inverse of `ij2k`. Returns a tuple `[i, j]` destructurable via `[i, j] = k2ij(k, ny)`.

```
[i, j] = k2ij(21, 6)  # → i = 3, j = 4
```

### `ijk2k(i, j, kk, ny, nx)`

3-D version of `ij2k`. Converts 1-based grid indices `(i, j, kk)` to the column-major-of-pages flat index `k = ((kk-1)*nx + (j-1))*ny + i`. The fourth and fifth arguments are `ny` (rows) and `nx` (cols) — same `Tensor3` convention used by `laplacian_3d`.

```
k = ijk2k(2, 3, 4, 5, 6)    # → ((4-1)*6 + (3-1))*5 + 2 = 102
```

### `k2ijk(k, ny, nx)`

Inverse of `ijk2k`. Returns a tuple `[i, j, kk]` destructurable via `[i, j, kk] = k2ijk(k, ny, nx)`.

```
[i, j, kk] = k2ijk(102, 5, 6)   # → i = 2, j = 3, kk = 4
```

### `full(S)`
Convert a sparse value to dense. Acts as the identity for already-dense inputs.
```
M = full(S)       # sparse → matrix
v = full(sv)      # sparse vector → vector
```

### `nnz(S)`
Number of stored non-zero entries. For dense inputs, returns `numel`.
```
nnz(speye(4))          # → 4
nnz(sparse(zeros(5)))  # → 0
```

### `issparse(x)`
Returns `1` if `x` is a sparse matrix or sparse vector, `0` otherwise.
```
issparse(speye(3))   # → 1
issparse(eye(3))     # → 0
```

### `nonzeros(S)`
Vector of stored non-zero values in storage order.
```
nonzeros(sparse([1,2], [1,2], [7.0, 9.0], 2, 2))   # → [7.0, 9.0]
```

### `find(S)`
Locate non-zero entries. For a sparse matrix, returns a tuple `[I, J, V]` of 1-based row indices, column indices, and values. For a sparse vector, returns `[I, V]`. A logical array uses the same positions: `find(M == 1)` is the 1-based column-major indices of the trues. `[I, J] = find(M)` on a logical matrix returns those subscripts; a third output is a logical row of `true`.
```
[I, J, V] = find(S)      # sparse matrix
[I, V] = find(sv)        # sparse vector
```

Native O(nnz) operations: `S+S`, `S-S`, `S*scalar`, `S/scalar`, `S*M` (SpMM), `S*v'` (SpMV via SpMM), `dot(sv, sv)`, `dot(sv, v)`, `transpose(S)`, `S'`. Indexing `S(i,j)` reads (returning 0 for absent entries) and `S(i,j) = val` writes (setting to 0 removes the entry).

---

## Plotting

All plot functions accumulate series into a shared **figure state** and render immediately. Use `figure()`, `hold()`, `subplot()` etc. to control layout before calling plot functions.

### Figure State

#### `figure()` / `figure("file.html")` / `figure(N)`
Create a new figure or switch between existing figures. Returns a numeric handle.

Multiple figures can coexist — each has its own plot data, labels, and output mode (TUI, HTML, or viewer). With no arguments, creates a new TUI figure. With an HTML path, creates a new HTML-mode figure. With a numeric argument, switches to that figure (creating it if it doesn't exist).
```
fig1 = figure()              % new figure (TUI mode), handle = 1
plot(sin(t))
fig2 = figure("temp.html")  % new figure (HTML mode), handle = 2
plot(cos(t))                 % writes to temp.html
figure(fig1)                 % switch back to fig1
hold on
plot(cos(t))                 % adds to fig1 (TUI)
figure(5)                    % create/switch to figure 5
```

#### `hold on` / `hold off`
When hold is on, new `plot()`/`stem()` calls add series to the current subplot instead of replacing them. Also accepts function-call form: `hold("on")`, `hold(1)`.
```
hold on
plot(signal1, "label", "first")
plot(signal2, "label", "second")
hold off
```

#### `grid on` / `grid off`
Show or hide grid lines on the current subplot. Also accepts function-call form: `grid("on")`, `grid(1)`. Default is on.

#### `viewer` / `viewer on` / `viewer on <name>` / `viewer off`
Connect to a running `rustlab-viewer` process. When connected, all plot commands (`plot`, `stem`, `bar`, `bode`, `surf`, etc.) render in the external egui viewer with zoom/pan/crosshairs instead of the terminal. `viewer off` disconnects and returns to terminal plotting. Bare `viewer` (no argument) reports the current connection state and where the active figure will be rendered (rustlab-viewer, HTML file, or the TUI).

Requires the `viewer` feature (included in `make install`). Start `rustlab-viewer` before typing `viewer on`.

The viewer does not have to be on the same machine. `RUSTLAB_VIEWER_SOCK` points
`rustlab` at any socket path, so an SSH remote forward lets a remote session draw
on your local desktop — `rustlab remote <host>` sets that up in one command. Note
that **named sessions ignore `RUSTLAB_VIEWER_SOCK`** (their path is derived from
the uid and name), so forwarded sessions want plain `viewer on`. See
[remote-viewer.md](remote-viewer.md).
```
viewer on          % connect to default viewer
plot(x, sin(x))   % renders in viewer window
viewer             % status: "connected, current figure → rustlab-viewer (figure id N)"
viewer off         % back to terminal
```

#### `rustlab remote <host>` — plots from a remote machine in your local viewer
CLI subcommand (viewer-feature builds, which `make install` produces). The viewer is the server, so a remote compute box needs an SSH *remote* forward (`ssh -R`) of the viewer socket back to your desk. `rustlab remote` checks a local viewer is listening, opens the ssh session with that forward and a fresh per-session socket name, and starts `rustlab repl --viewer` on the far side already connected. Exiting the REPL ends the session and removes the remote socket.

```
local$  rustlab-viewer &
local$  rustlab remote user@gpu-box
viewer: forwarding /tmp/rustlab-viewer-501.sock → user@gpu-box:/tmp/rustlab-fwd-48213-1f3a9c.sock
>> A = randn(2000, 2000);      % computed on gpu-box
>> plot(svd(A))                % drawn in the viewer window on your desk
>> exit
```

```sh
rustlab remote user@gpu-box --command "rustlab run /data/sim.rlab --plot viewer"   # a script instead of the REPL
rustlab remote user@gpu-box --print                                                # show the ssh command, run nothing
rustlab remote user@gpu-box --ssh-opt -p --ssh-opt 2222                            # extra ssh options
```

`help remote` in the REPL prints the same summary; the full guide (manual `ssh -R` recipe, `~/.ssh/config` entry, platform notes, troubleshooting) is [remote-viewer.md](remote-viewer.md), and `examples/plot/remote_viewer.sh` is a one-line launcher.

**Mouse and keyboard in the viewer window.** Each subplot is navigated independently:

| Gesture | 2-D panel | 3-D `surf` panel |
|---|---|---|
| Scroll wheel | zoom both axes about the pointer | zoom the camera |
| Shift + scroll | — | scale the Z axis (relief exaggeration) |
| Left-drag | pan | rotate (yaw / pitch), including through the poles |
| Ctrl+left-drag (Cmd on macOS) | — | roll about the view axis |
| Right-drag | — | pan |
| **Home** button (panel header) | reset the view | reset the camera |
| `Home` key (pointer over the panel) | reset the view | reset the camera |
| `R` key (pointer over the panel) | — | reset the camera |
| Double-click | reset the view | toggle fullscreen |
| `F11` | toggle fullscreen | toggle fullscreen |
| **Expand** (or double-click the panel title) | show that subplot alone when the figure has more than one panel | same |
| `Esc` | return to the subplot grid; if several figures are open, also restore a filled figure window | same |
| **Fill window** | when several figures are open, expand that figure to the viewer window (Esc restores it) | same |

"Reset the view" restores the script's `xlim`/`ylim` for that subplot when it set
any (`plot_limits`, `xlim`, `ylim`), and otherwise re-fits the panel to its data.
Those limits are applied when the panel first appears and whenever the script
sends *changed* limits — a zoom is not undone by a live plot redrawing with the
same limits.

**Long series.** A line, scatter, or stem with more than 8192 samples is reduced to a min/max envelope before it is sent: about 4096 columns, two samples each (the original points where that column is lowest and highest). Peaks stay at their real x, and the first view matches the full data's range. Zooming in shows that envelope, not the raw samples (at most 8192 points; shared endpoints are not repeated). Bar charts are sent whole.

Before that work, rustlab estimates the wall time and the extra memory of the reduction, encode, and send. The first guess is a few nanoseconds per sample or per byte. Each real send measures the scan, the encode, and the socket write (including the reply, when there is one) and blends that measurement in, half and half, so the next warning uses this machine and this connection. A send under 64 KiB, and a scan under 100,000 samples, updates a fixed per-send latency and not the rate, so a remote viewer's round trip is not mistaken for bandwidth. Scan and encode are one estimate for the process. Transfer rate and latency belong to that viewer connection. The connect ping is the first transfer sample. Nothing is saved to disk, and there is no extra startup probe. The arrays the script already holds are not counted again. The warning says the figures are estimates. It prints one line on stderr when the estimate is at least about 1 s, or the extra memory is at least an eighth of available memory (64 MiB when that figure cannot be read). With the initial rates a 1e8-point line estimates about 0.4 s and stays quiet. A line of about 2.5×10^8 samples estimates 1.0 s and prints:

```
viewer: warning: plotting 250000000 samples will take an estimated 1.0 s and an estimated 272 KiB extra memory; reducing each line to a min/max envelope of at most 8192 samples (4096 columns, about 144 KiB sent) before sending.
```

The extra memory there is the envelope plus the message, not the input arrays. A 1e7-point line estimates about 40 ms and stays quiet. After a slow link is measured, a smaller plot can warn on the next send: one 800 ms round trip makes the following 1e8-point line estimate about 1.2 s. Several lines in one plot are summed into that one line.

**Large frames.** A bar chart, heatmap, or surface is not reduced. Under the 32 MiB viewer limit those frames stay quiet unless the time or extra-memory estimate trips. The limit itself is a protocol cap, not a warning threshold. Over it, that figure is drawn in the terminal and the viewer stays connected:

```
viewer: warning: bar series of 2000000 bars is about 34.3 MiB, over the 32 MiB viewer limit — not sending; drawing this figure in the terminal. The viewer stays connected.
```

A live heatmap that does not fit is not sent and is not drawn in the terminal:

```
viewer: warning: heatmap 4096 by 2048 is about 32.0 MiB, over the 32 MiB viewer limit — not sending.
```

Each `plot` warns at most once for lines and once for a bar, heatmap, or surface. When a frame is over the limit, only the fallback line is printed, because the figure is not scanned. A live update warns once per thread, and a small first frame does not suppress a later large one. Notebook renders do not print these lines.

**Automatic fallback.** A plot that still does not fit in one 32 MiB message is not written to the socket. The warning above is the notice; if it was not printed, rustlab prints `viewer: <reason> — drawing this figure in the terminal. The viewer stays connected.` The next plot still goes to the viewer. If the viewer is closed or crashes while connected, the next plot prints `viewer: connection lost (...) — falling back to terminal rendering`, clears the viewer session, and renders in the terminal. Subsequent plots stay in the terminal until you run `viewer on` again.

**Stopping a long plot.** Ctrl+C during the envelope scan or the socket write aborts that plot. rustlab prints `plot aborted` on stderr and returns to the prompt (or, for `rustlab run`, exits 0 and does not run the rest of the script). The handler is installed only while a plot is in progress and only when stdin is a terminal, then the previous disposition is restored. Ctrl+C at the REPL prompt still prints `(interrupted)`. Ctrl+C while a script is running and not inside a plot still stops the process. A dedicated key or a yes/no prompt is not used: the warning already states the estimate, and another key would have to take the terminal away from the REPL.

Local and remote are the same unix socket. `rustlab remote` forwards it, so Ctrl+C on the remote rustlab aborts the send the same way. The viewer process stays up. A frame that already had a byte written cannot be resumed (the length prefix would no longer match), so rustlab drops that socket and the next plot connects again. That reconnect sends Ping and Reset, which clears figures already open in the viewer. A live figure reconnects with the same figure id and does not Reset, so other figures stay. If the reconnect cannot dial the viewer, that one figure is drawn in the terminal and the next plot tries again. An aborted scan, encode, or transfer is not blended into the time estimate. One msgpack encode, and one heatmap raster, run to completion once started; the flag is checked before and after. Ctrl+C on a terminal figure (the key, because raw mode does not deliver SIGINT) also prints `plot aborted` and stops the script. Any other key still dismisses the figure and the script continues.

**Named sessions** allow multiple viewers to run simultaneously, each receiving plots from different rustlab instances:
```
% Terminal 1:                    % Terminal 2:
rustlab-viewer --name filters    rustlab-viewer --name analysis

% REPL 1:                        % REPL 2:
viewer on filters                viewer on analysis
plot(h)                          plot(spectrum)
```

Multiple rustlab instances can also send plots to the same viewer — each process gets unique figure IDs so plots don't interfere.

#### `subplot(rows, cols, idx)`
Switch to subplot panel. `rows` and `cols` define the grid; `idx` is 1-based (row-major order).
```
subplot(2, 1, 1)
plot(x)
subplot(2, 1, 2)
stem(h)
```

#### `grid("on")` / `grid("off")`
Enable or disable grid lines on the current subplot.
```
grid("on")
```

#### `xlabel("text")`
Set the x-axis label on the current subplot.
```
xlabel("Time (s)")
```

#### `ylabel("text")`
Set the y-axis label on the current subplot.
```
ylabel("Amplitude")
```

#### `title("text")`
Set the title on the current subplot.
```
title("Frequency Response")
```

#### `xlim([lo, hi])`
Set x-axis bounds on the current subplot.
```
xlim([0.0, 1000.0])
```

#### `ylim([lo, hi])`
Set y-axis bounds on the current subplot.
```
ylim([-1.0, 1.0])
```

#### `legend("s1", "s2", ...)`
Retroactively set labels on series in the current subplot (in order).
```
hold("on")
plot(a)
plot(b)
legend("signal a", "signal b")
```

---

## Visualization — Interactive (terminal)

These functions open a full-screen terminal chart and wait for a keypress before returning.

### `plot(v)`
Line chart of a real or complex vector (sample index on x). For complex vectors, shows magnitude (blue) and real part (green) overlaid.
```
plot(signal, "440 Hz Sinusoid")
```

### `plot(x, v)`
Line chart with explicit x-axis vector. A line spec may follow the pair, as in the multi-pair form below: `plot(t, signal, "r--")` is a red dashed line and `plot(t, signal, "ko")` black markers.
```
t = linspace(0.0, 1.0, 1000)
plot(t, signal, "label", "sine wave")
plot(t, signal, "r--")
```

### `plot(x1, y1, x2, y2, ...)`
One line series per `(x, y)` pair. A line spec may follow a pair: a base colour (`r g b c m y k w` or the matching name), a style (`-`, `--`, `:`, `-.`), a marker (MATLAB letters `+ o * . x s d ^ v > < p h`), or a combination such as `r--`, `bo`, or `b-o`. `:` and `-.` draw dashed, because the renderers have solid and dashed only. A marker with no line style draws points only; a style with a marker (`b-o`, `r--s`) draws the line and markers together (MATLAB). Marker glyphs are filled circles on every backend.

`plot(y1, y2)` is one pair (y against y), not two y-only series. A dangling numeric argument (`plot(x1, y1, x2)`) is an error. A string that is not a line spec, with more numeric data after it, is an error. Extra arguments are not dropped.

Every series is stored on the current subplot. The terminal, SVG/PNG, the self-contained notebook HTML (vendored Plotly, no extra CDN), and the viewer all read that series list.
```
plot(t, y1, "r", t, y2, "b--")
```

### `plot(v, "color", c, "label", lbl, "style", s)`
Plot with options. Options are trailing key-value string pairs:
- `"color"` — color name: `"red"`, `"green"`, `"blue"`, `"cyan"`, `"magenta"`, `"yellow"`, `"black"`, `"white"`, or single-letter shortcuts (`"r"`, `"g"`, `"b"`, ...)
- `"label"` — legend label string
- `"style"` — `"solid"` (default) or `"dashed"`
```
plot(signal, "color", "red", "label", "filtered")
plot(t, noise, "color", "g", "style", "dashed", "label", "noise")
```

### `plot(M)` / `plot(x, M)`
Plot a matrix: one line series per column.
```
plot(M)           # sample index x, each column a series
plot(t, M)        # explicit x axis
```

### `stem(v)` / `stem(x, v)`
Stem (lollipop) chart — one vertical bar per sample. Supports the same color/label/style options as `plot()`.
```
stem(real(h), "Impulse Response")
stem(n, h, "color", "red", "label", "h[n]")
```

### `errorbar(y, e)` / `errorbar(x, y, e)` / `errorbar(x, y, neg, pos)`
Line plot with vertical error whiskers and caps (MATLAB-compatible forms).

- `errorbar(y, e)` — `y` vs sample indices `0..n-1`, symmetric errors `e`
- `errorbar(x, y, e)` — explicit `x`, symmetric errors
- `errorbar(x, y, neg, pos)` — asymmetric lower / upper lengths

Lengths of `x`, `y`, and the error vector(s) must match. Error lengths are taken in absolute value. Optional style / colour / `"label"` / title arguments follow the same rules as `plot()` (including MATLAB `LineSpec` strings such as `"r--"`). Series colours come from the theme colour cycle (or an explicit colour); whiskers use that same colour. Works with `hold`, `subplot`, `legend`, `title`, `xlabel`, and `ylabel`. Auto axis limits pad the x range by the horizontal cap half-width (and fold whisker tips into the y span before the usual margin) so end caps stay inside the axes; an explicit `xlim` / `ylim` still wins. HTML / notebook Plotly output carries `error_y` with `array` / `arrayminus`.
```
x = 1:5;
y = [1.0, 2.1, 1.8, 2.9, 2.4];
e = [0.2, 0.15, 0.25, 0.1, 0.2];
errorbar(x, y, e, "r", "label", "mean");
title("Measurements");
xlabel("trial");
ylabel("value");
```

### `plotdb(Hz [, title])`
Frequency response in dB. `Hz` is the 2×n matrix returned by `freqz()` or `spectrum()`.
- x-axis: frequency in Hz
- y-axis: 20·log₁₀|H(f)|
```
plotdb(freqz(h, 512, sr), "Lowpass Response")
plotdb(spectrum(fft(x), sr), "Signal Spectrum")
```

### `hist(v [, n_bins])`
Bar chart histogram of `v`. Default bin count is 10. Displays interactively and returns a **2×n matrix**:
- Row 1: bin centers
- Row 2: counts
```
hist(randn(1, 2000), 30)
H = hist(data, 20)   # capture bin data
```
Alias: `histogram()`

### `bar(y)` / `bar(x, y)` / `bar(y, title)` / `bar(x, y, title)`
Bar chart. Each element of `y` is rendered as a filled vertical bar. `x` specifies the bar centre positions (defaults to 0, 1, 2, …).
```
bar([3, 1, 4, 1, 5, 9, 2, 6])
bar([1,2,3], [10,20,30], "Counts")
```

#### Categorical bar charts: `bar(labels, y)` / `bar(labels, y, title)`
When the first argument is a string array, it provides categorical x-axis labels:
```
bar({"Jan", "Feb", "Mar"}, [10, 20, 30])
bar({"A", "B", "C"}, [5, 8, 3], "Results")
```

#### Grouped bar charts: `bar(M)` / `bar(x, M)` / `bar(x, M, title)`
When `y` is a matrix, each column becomes a separate bar group rendered side-by-side. This is the grouped bar chart style.
```
A = [10, 20; 15, 25; 12, 18]
bar(A)                        % 3 positions, 2 groups
bar([1, 2, 3], A, "Sales")   % explicit x positions
```
- Negative bar heights are supported (bars extend downward from zero).
- Press any key to close the terminal display.

### `hline(y)` / `hline(y, color)` / `hline(y, color, label)`
Draw a horizontal reference line at the specified y value. `yline()` is an alias. Best used with `hold("on")` to overlay on an existing plot.
```
plot(x, data)
hold on
hline(threshold, "r", "limit")     % red dashed line at y=threshold
hline([lo, hi], "g")                % two green lines
```
- Lines are rendered as dashed by default.
- Accepts a scalar (one line) or a vector (multiple lines).

### `scatter(x, y)` / `scatter(x, y, title)`
Scatter plot — renders each (x, y) pair as a dot. No lines are drawn between points.
```
scatter(x, y)
scatter(t, noise, "Noise vs Time")
```
- Press any key to close.

### `imagesc(M)` / `imagesc(M, colormap)`
Display a matrix as a false-color heatmap. Each cell is colored according to its magnitude using the specified colormap. Supported colormaps: `"viridis"` (default), `"jet"`, `"hot"`, `"gray"`. Alone, axes use cell indices (`0..ncols-1`, `0..nrows-1`), matching MATLAB `imagesc(C)`. Under `hold on` with a `quiver` / `contour` / `streamplot` overlay, every backend (SVG, PNG, PDF, HTML/Plotly, viewer) places the heatmap in that overlay's world coordinates so field arrows line up with the image — the electrostatics notebook pattern.
```
imagesc(spectrogram_matrix)
imagesc(M, "jet")
hold on; imagesc(V); quiver(X, Y, Ex, Ey);   % heatmap shares X/Y axes
```

### `heatmap(M)` / `heatmap(M, "title")` / `heatmap(xlabels, ylabels, M [, "title" [, colormap]])`

Continuous heatmap. Optional string arrays label the columns and the rows. Row 0 is at the top. The terminal colours span the data minimum and maximum.

```
heatmap(M)
heatmap(M, "Counts")
heatmap({"A","B","C"}, {"X","Y"}, [1, 2, 3; 4, 5, 6], "demo")
heatmap({"A","B","C"}, {"X","Y"}, M, "demo", "viridis")
```

Colormaps: `"viridis"` (default), `"jet"`, `"hot"`, `"gray"`.

### `image(M)` / `image(M, colormap)` / `image(R, G, B)`

Raw pixels. Values are clamped to `[0, 255]` and are not normalised (that is what `imagesc` does). Row 0 is at the top.

```
image(M)                 % grayscale
image(M, "jet")          % one channel through a colormap
image(R, G, B)           % three real matrices, same shape
```

### `surf(Z)` / `surf(X, Y, Z)` / `surf(X, Y, Z, colormap)`
Plot a Z-grid as a 3D surface. `Z` is a matrix (rows = Y samples, cols = X samples). `X` and `Y` may be 1-D vectors or 2-D `meshgrid` matrices. Optional colormap: `"viridis"` (default), `"jet"`, `"hot"`, `"gray"`.

Per-backend behaviour:

- **Terminal** — heatmap of Z (no 3D interaction in a terminal).
- **Viewer** (`viewer on`) — interactive 3D: left-drag rotates (yaw and pitch, through the poles), Ctrl/Cmd+left-drag rolls, scroll zooms, shift+scroll scales Z, right-drag pans, double-click toggles fullscreen, and the panel's **Home** button (or the `Home` / `R` keys) resets the camera. The surface is drawn from both sides with a depth buffer, so spinning it does not open holes. `F11` toggles fullscreen for the whole viewer. A multi-panel figure has **Expand** (or double-click the title) to fill the window with one subplot; `Esc` returns to the grid.
- **HTML** (`savefig("...html")`) — Plotly 3D surface (draggable in browser).
- **SVG / PNG** — static isometric wireframe.
- **Notebook** (`rustlab-notebook render`) — captured as a figure snapshot; HTML output embeds a Plotly 3D surface (rotate/zoom in browser), PDF output embeds the SVG wireframe.

```
[X, Y] = meshgrid(linspace(-3, 3, 40), linspace(-3, 3, 40));
Z = sin(X.^2 + Y.^2);
surf(X, Y, Z);            % X, Y from meshgrid
surf(X, Y, Z, "jet");     % with colormap
surf(Z);                  % x = 1..cols, y = 1..rows
```

### `contour(Z)` / `contour(X, Y, Z)` / `contour(X, Y, Z, ...)`

Line contours of a 2-D scalar field. `Z` is an `ny × nx` matrix; `X` and `Y` may be 1-D vectors of length `nx` and `ny`, or 2-D `meshgrid` matrices. The 1-arg form `contour(Z)` defaults `X = 1..ncols`, `Y = 1..nrows`.

Optional trailing arguments (any order, each at most once):

- **Scalar** — `nlevels`, the number of auto-spaced round-number contour levels (default 10).
- **Vector** — explicit list of level values (sorted internally).
- **String** — single-letter colour code (`"k"`, `"r"`, `"g"`, `"b"`, `"c"`, `"m"`, `"y"`, `"w"`) for line colour; otherwise interpreted as the subplot title.

Algorithm: marching squares (NaN cells skipped; saddle points resolved by the cell-centre value). Auto-level placement picks step size from `{1, 2, 2.5, 5} × 10^k` so labels read cleanly. Each axis must have length ≥ 2.

```
[X, Y] = meshgrid(linspace(-2, 2, 41), linspace(-2, 2, 41));
Z = X .^ 2 + Y .^ 2;
contour(X, Y, Z);                  % 10 auto levels, black lines
contour(X, Y, Z, 20, "k");         % 20 levels, explicit colour
contour(X, Y, Z, [0.5, 1, 2]);     % explicit levels
contour(X, Y, Z, "Equipotentials"); % set the subplot title
```

`hold on` lets you overlay contours on `imagesc` heatmaps and on each other:

```
hold on;
imagesc(Z);
contour(X, Y, Z, 8, "k");          % black contours over the heatmap
hold off;
```

Per-backend behaviour:

- **Terminal** — not rendered. A single combined warning prints at the end of the run (or REPL line) *unless* a `savefig`/`saveanim` consumed the figure — scripted `quiver(...); savefig(...)` runs are silent. Use `savefig("...svg")` or `savefig("...html")` to view.
- **HTML** (`savefig("...html")`) — Plotly contour trace per `ContourData`. Exact level lines.
- **SVG / PNG** — marching-squares line segments via plotters' `PathElement`.
- **Notebook** — captured as a figure snapshot; output follows the renderer's HTML / SVG path.

### `contourf(Z)` / `contourf(X, Y, Z)` / `contourf(X, Y, Z, ...)`

Filled contours of a 2-D scalar field. Same argument forms as `contour` (the colour-string slot is unused for filled contours; the colormap is `viridis` in v1).

```
contourf(X, Y, Z);
contourf(X, Y, Z, 12);             % 12 colour bands
contourf(X, Y, Z, [0, 1, 2, 4]);   % explicit bands
```

Per-backend behaviour:

- **HTML** — Plotly contour with `coloring="fill"` — exact polygon fill between adjacent levels.
- **SVG / PNG** — per-cell discrete-band approximation (each cell painted with the colour for its centre-value's band). Looks like a coarse colourmap; v1 limitation. Exact polygon fill is HTML-only.
- **Terminal** — not rendered.

### `quiver(X, Y, U, V)` / `quiver(X, Y, U, V, ...)` / `quiver(U, V)`

Arrow plot of a 2-D vector field. `U` and `V` are same-shape matrices giving the field's x- and y-components on the grid `X × Y`. `X` and `Y` may be 1-D vectors (length = `ncols`, `nrows`) or `meshgrid` matrices. `quiver(U, V)` is a shortcut that defaults `X` and `Y` to `1..ncols`, `1..nrows`.

Arrows auto-scale to the **95th percentile** of the field's nonzero magnitudes — a typical arrow spans up to one nearest-neighbour cell, and the few arrows above the reference **clamp** to one cell (direction preserved). A single near-singular sample (e.g. a field evaluated on top of its own source) therefore no longer shrinks every other arrow to invisibility. Trailing modifier arguments (in any order):

- **Scalar** — a positive multiplier applied on top of the auto-scale (the clamp scales with it).
- **`"normalized"`** — draw every arrow at unit length (× scale): a direction-only view for fields with huge dynamic range. Checked before the title fallback, so a plot literally titled "normalized" must use `title()` instead.
- **String** — a single-letter colour code (`"k"/"r"/"g"/"b"/"c"/"m"/"y"/"w"`) sets arrow colour; any other string is the subplot title.

```
quiver(X, Y, U, V);
quiver(X, Y, U, V, 0.5);            % half-length arrows
quiver(X, Y, U, V, "normalized");   % direction-only field view
quiver(X, Y, U, V, "Vortex field");
quiver(X, Y, U, V, "k");            % black arrows
quiver(U, V);                       % shortcut — indexed axes

% Dense grids: decimate with stride indexing instead of a builtin option
quiver(x(1:5:end), y(1:5:end), U(1:5:end, 1:5:end), V(1:5:end, 1:5:end));
```

Under `hold on`, quiver overlays stack on top of `imagesc` heatmaps and `contour` traces, and a `plot` / `scatter` / `stem` series is drawn on top of all of them in every backend (SVG, PNG, PDF, HTML, viewer). When the quiver's `X`/`Y` are physical coordinates, the held `imagesc` is stretched onto those axes (all backends, including Plotly HTML) so the arrows are visible — not left on cell indices. Without a heatmap, the axes grow to include the series. NaN entries in `U` or `V` skip that cell.
```
quiver(X, Y, -Y, X);
hold on;
plot(cos(t), sin(t), "r");     # a loop over the field
hold off;
savefig("stokes_loop.png");
```

Per-backend behaviour:

- **HTML** (`savefig("...html")`) — single Plotly scatter line trace with `null`-separated polylines per arrow (shaft + triangular head).
- **SVG / PNG** — plotters line + head polyline per cell.
- **Terminal** — not rendered (deferred warning at end of run, silenced by `savefig`/`saveanim`).

### `streamplot(X, Y, U, V)` / `streamplot(X, Y, U, V, ...)`

Streamlines of a 2-D vector field. Traces are integrated by RK4 forward and backward from each seed, clipping at the domain boundary and terminating on NaN samples, near-zero field magnitude, or closed-orbit return. Each streamline carries a midpoint arrowhead showing direction.

Trailing modifier arguments (in any order):

- **Scalar** — `density`, a positive knob; default `1.0` places a 10×10 seed grid (≈ 100 seeds).
- **Matrix (N×2)** — explicit `(x, y)` seed points; overrides the default grid.
- **String** — single-letter colour code as in `quiver`; any other string is the subplot title.

```
streamplot(X, Y, U, V);
streamplot(X, Y, U, V, 2.0);        % 20×20 seed grid
streamplot(X, Y, U, V, [[-1.5, 0.5]; [0.0, 1.8]; [1.5, -1.2]]);  % 3 seeds
streamplot(X, Y, U, V, "Field lines");
streamplot(X, Y, U, V, "r");        % red streamlines
```

Same `hold on` / backend behaviour as `quiver`.

### `loglog(x, y [, opts])` / `semilogx(x, y [, opts])` / `semilogy(x, y [, opts])`

Log-axis line plots. The values you pass are what get drawn. The axis scale is logarithmic (`loglog` on both axes, `semilogx` on x, `semilogy` on y), and the tick marks are decades (`1`, `10`, `100`, …), not `log10` of the data and not an axis titled `log10(x)`.

```
% Power law y = x^2 looks like a straight line of slope 2.
x = logspace(0, 3, 50);
y = x .^ 2;
loglog(x, y);

% Bode-style frequency response. The dB conversion is yours;
% semilogx only makes the frequency axis logarithmic.
f = logspace(0, 4, 200);
semilogx(f, 20 * log10(abs(H)))
```

`loglog` requires both `x` and `y` to be strictly positive. `semilogx` requires positive `x`; `semilogy` requires positive `y`. Negative or zero values produce a clear error. Option syntax matches `plot()`. `xlim` and `ylim` are in the same units as the data. The terminal, SVG, and PNG all frame that window; HTML leaves the log axis to Plotly.

### `polar(theta, r [, opts])`

Polar plot via Cartesian pre-transform: plots `(r·cos(θ), r·sin(θ))` and labels the axes accordingly. `theta` is in radians; both arguments must be real-valued.

```
% Three-petal rose curve.
theta = linspace(0, 2*pi, 360);
r = 1 + 0.3 * cos(3 * theta);
polar(theta, r);

% Antenna pattern (Hertzian dipole).
theta = linspace(-pi, pi, 360);
r = abs(sin(theta));
polar(theta, r)
```

Radial gridlines and angular tick labels are tracked as a future enhancement; the pre-transform plot still produces the correct closed shape and is sufficient for visual verification of antenna lobes, polar response curves, etc.

---

## Visualization — File Output (PNG / SVG / HTML)

File format is detected from the extension (`.svg`, `.png`, or `.html`).

### `savefig(filename)`
Save the current figure state to file. Any interactive plot (`plot`, `stem`, `bar`, `scatter`, `plotdb`, `histogram`, `imagesc`, `surf`) pushes data into the figure, then `savefig(path)` renders it.

```
plot(real(signal), "440 Hz Sinusoid")
savefig("signal.svg")

stem(real(h), "Impulse Response")
savefig("impulse.png")

plotdb(freqz(h, 512, sr), "Lowpass Response")
savefig("response.svg")

imagesc(M, "jet")
savefig("heatmap.svg")

savefig("report.html")    % interactive Plotly HTML with zoom/pan/hover
```

HTML export writes a sibling `assets/plotly.min.js` (vendored Plotly 2.35.0, about 4.4 MB, once per output directory) and references it with a relative URL. The page opens from `file://` with no network. Copy the HTML and the `assets/` directory together. The script is not inlined into the page.

### `frame()`

Snapshot the current figure into the animation frame buffer, then clear the trace data on the active figure so the next loop iteration starts with a clean canvas. Subplot layout, axis labels, titles, limits, hold state, and grid setting are preserved across the call — only `series`, `heatmap`, `surface`, `contours`, `quivers`, and `streamlines` are wiped.

```
figure()
for k = 1:60
  Ez = step(k);
  imagesc(Ez, "viridis")
  title(sprintf("t = %d", k))     % set title AFTER imagesc — imagesc clears it
  frame()
end
saveanim("wave.html", 30)
```

Calling `figure()` or `figure(N)` clears the frame buffer in addition to its existing reset behaviour, so "start a new animation" is the natural pattern.

### `saveanim(path)` / `saveanim(path, fps)`

Flush the animation frame buffer to disk. The path extension picks the output format. `fps` defaults to 10 and controls per-frame display duration.

| Extension | Output | When to use |
|---|---|---|
| `.html` / `.htm` | Plotly animation with play/pause buttons and a per-frame slider (`1000/fps` ms per frame). Plotly is a sibling `assets/plotly.min.js` (same file `savefig` HTML writes), not a CDN script. | Interactive viewing in a browser; the notebook HTML renderer embeds the animation inline and does not use this wrapper. |
| `.gif` | Animated GIF, per-frame NeuQuant palette quantization. GIF stores delays in centiseconds — fps above ~100 rounds to the same 1 cs floor. | Portable, GitHub-renders inline in Markdown, embeds in PDFs (via the LaTeX `animate` package), shareable. |

- **Path extension**: `.html`, `.htm`, or `.gif` only. Other extensions (`.svg`, `.png`, `.mp4`) return a clear error.
- **Empty buffer**: errors with `saveanim: no frames captured (call frame() at least once)`.
- **On success**: the buffer is drained, so a subsequent `frame()` loop starts clean without an explicit `figure()`.

**Memory + size budget.** `frame()` clones the full `FigureState` (every plotted vector, every heatmap matrix). For a 200×200 heatmap × 500 frames the buffer holds ~160 MB before flush. Output sizes vary by format:

| Demo | Plotly HTML | Animated GIF |
|---|---|---|
| 60 frames, 100×100 heatmap | ~13 MB | ~5 MB |
| 120 frames, 100×100 heatmap | ~26 MB | ~10 MB |

Plotly bundles are typically 2–3× larger than the equivalent GIF for heatmap-style data, but render at full resolution and have hover/zoom. GIF is fixed-resolution but trivially portable.

```
% Travelling Gaussian pulse — same loop, two output formats
[X, Y] = meshgrid(linspace(-3, 3, 100), linspace(-3, 3, 100));
figure()
for k = 1:60
  c = (k - 30) * 0.1;
  Z = exp(-((X - c).^2 + Y.^2));
  imagesc(Z, "viridis"); title(sprintf("k = %d", k))
  frame()
end
saveanim("pulse.html", 30)        % interactive Plotly
% saveanim("pulse.gif", 30)       % or portable GIF
```

## Figure & Plot Controls

These functions configure the figure that the next chart-creation call (`plot`, `stem`, `imagesc`, `contour`, `quiver`, `streamplot`, etc.) will populate. They have no effect on the math — only on the rendered output.

### `figure()`
Open a new figure. Subsequent chart calls draw into it. With `hold off` (the default), each new chart-creating call clears the current figure first.

### `clf()`
Clear the current figure's series, titles, and axes — convenient at the top of a notebook cell or example script.

### `close` / `close all` / `close(N)`
Dismiss figures.

- `close` — remove the current figure from the figure store.
- `close all` (or `close("all")`) — remove every open figure in one go.
- `close(N)` — remove the figure with handle `N` (the value `figure()` returned).

When `rustlab-viewer` is connected, `close` also closes the corresponding viewer window; `close all` clears every viewer window via a single `Reset` message and keeps the IPC connection itself open so subsequent plots route to fresh viewer figures. Closing the active figure switches focus to the most recently used remaining figure; closing the last one resets to a fresh anonymous figure on the terminal.

`close` is for the regular figures returned by `figure()`. To release an animation-style `LiveFigure` handle (see `figure_live`), use `figure_close(fig)` instead.

### `hold("on")` / `hold("off")` / `hold(1)` / `hold(0)`
Toggle whether the next chart call clears the figure first. With `hold on`, multiple `plot` / `quiver` / `contour` calls overlay on the same axes — the canonical pattern for combining heatmaps with field arrows.

```
figure(); hold on;
imagesc(V);
quiver(X, Y, Ex, Ey);
contour(X, Y, V, 8, "k");
```

### `grid("on")` / `grid("off")` / `grid(1)` / `grid(0)`
Show or hide gridlines.

### `title(s)` / `xlabel(s)` / `ylabel(s)`
Set the subplot title or axis labels. Strings only. A newline in `title` starts another line, and a title wider than its panel wraps, so the text stays above that panel's axes. In a grid, each panel keeps its own axis titles.

```
title("Frequency response")
xlabel("Frequency (Hz)")
ylabel("Magnitude (dB)")
```

### `xlim(lo, hi)` / `ylim(lo, hi)`
Set explicit axis ranges. `lo` and `hi` are real scalars.

```
xlim(0, 1000)
ylim(-60, 5)
```

### `axis("equal")` / `axis("auto")` / `axis("xy")` / `axis("ij")` / `axis([xmin, xmax, ymin, ymax])`
Control aspect ratio, y-axis orientation, or set both axis limits at once.

- `axis("equal")` — lock the visual aspect so one data unit on x equals one data unit on y. Honored across all four rendering backends (terminal, viewer, SVG, Plotly HTML). Use it for parametric plots and any chart where geometric shape matters (Nyquist plots, complex-plane scatters, unit circles).
- `axis("auto")` — release the aspect lock; the chart fills the available area independently on each axis (default).
- `axis("xy")` — physics / meshgrid y-axis on the current panel: matrix row 0 sits at the **bottom**, y-axis labels go bottom-up (0 at bottom, `nrows` at top). Opt-in for `imagesc` / `image` / `heatmap` panels.
- `axis("ij")` — image-pixel y-axis on the current panel: matrix row 0 sits at the **top**, labels reversed (0 at top, `nrows` at bottom). Default for `imagesc` / `image` / `heatmap`. Matches MATLAB/Octave `imagesc`.
- `axis([xmin, xmax, ymin, ymax])` — set both axis limits at once. Equivalent to `xlim([xmin, xmax]); ylim([ymin, ymax])`.

```
theta = linspace(0, 2*pi, 200);
plot(cos(theta), sin(theta));
axis("equal")            % a circle should look like a circle
```

```
% Heatmap of a 2-D physics field with y pointing up the page.
M = some_field();
imagesc(M, "viridis");
axis("xy")               % flip this panel: row 1 at bottom, y grows upward
```

For a process-wide default (e.g. an EM / heat-transfer notebook preamble that wants every heatmap in physics y without typing `axis("xy")` after each `imagesc`), see `set_default_axis(...)` below.

### `set_default_axis("xy" | "ij")`
Set the per-process **default** y-axis orientation for newly-created subplot panels.

- `set_default_axis("xy")` — every subplot built after this call starts in physics y (row 0 at the bottom, y grows upward).
- `set_default_axis("ij")` — restore the image-pixel default (row 0 at the top, labels reversed). Matches MATLAB/Octave `imagesc`.

Best used **once in a notebook preamble** — e.g. a curriculum that uses `imagesc` heavily on `meshgrid`-style fields drops one line at the top:

```
set_default_axis("xy");      % whole-notebook physics convention
% ... every imagesc/image/heatmap below renders with row 0 at the bottom
```

Per-panel `axis("xy")` / `axis("ij")` still overrides the default for individual plots. The call also retro-applies to every existing panel in the current figure, so a one-line preamble works even though the default canvas was already created before the call.

| Use case | Right choice |
|---|---|
| Physics / EM / heat-transfer fields where y is a real spatial coordinate | `axis("xy")` per panel, or `set_default_axis("xy")` in a preamble |
| Image pixel data (image row 0 is the top scanline) | default (`ij`) — no action needed |
| Sparse-matrix sparsity patterns (`spy(A)`-style) | default (`ij`) — row 1 at top matches `spy()` semantics |
| ML attention heatmaps (query index 0 at top) | default (`ij`) |
| Confusion matrices (true-label row 0 at top) | default (`ij`) |
| GIS / map data with latitude growing northward | `axis("xy")` |

### `legend("loc1", "loc2", ...)` / `legend("off")`
Set legend labels for the series in the current figure (in plot order). `legend("off")` hides the legend.

```
plot(t, x, "label", "input");
plot(t, y, "label", "output");
legend("input", "output")
```

### `subplot(rows, cols, idx)`
Switch the active subplot in a grid layout. `idx` is 1-based, row-major.

```
subplot(2, 1, 1); plot(t, x); title("input");
subplot(2, 1, 2); plot(t, y); title("output");
```

### `yline(y)` / `yline(y, color)` / `yline(y, color, label)`
Draw a horizontal reference line across the current axes — useful for thresholds, target values, or zero lines on bode-style plots.

```
yline(-60)                  % default colour, no label
yline(0, "k")               % black zero line
yline(-3, "r", "-3 dB")     % labelled threshold
```

## Import / Export

### `save(filename, x)`
Save a single variable to a file. Format is determined by the file extension.

| Extension | Format | Notes |
|-----------|--------|-------|
| `.npy` | NumPy binary | Arrays whose imaginary parts are all exactly zero are stored as `float64`, others as `complex128`. Compatible with `numpy.load()` in Python. |
| `.csv` | CSV text | A cell with a nonzero imaginary part (however small) is written as `a+bi`, others as plain numbers. |
| `.toml` | TOML text | Top-level value must be a struct. Nested structs, vectors, booleans, and strings are supported. A complex value (any nonzero imaginary part) is written as a table `{ __complex_re = …, __complex_im = … }` of its real and imaginary parts, each the same shape as the value, and loads back as the complex value. Real values stay plain numbers. `__complex_re`, `__complex_im`, `__tensor3_shape` and `__tensor3_data` are reserved field names. |

```
save("signal.npy", x)
save("coeffs.csv", h)
save("config.toml", cfg)
```

### `save(filename, "name1", x1, "name2", x2, ...)`
Save multiple named variables into a single `.npz` archive (a zip file containing one `.npy` entry per variable). The `.npz` extension is required.

```
save("session.npz", "signal", x, "filter", h, "freqs", f)
```

The resulting file is directly readable by `numpy.load("session.npz")` in Python.

### `load(filename)`
Load a single array from a `.npy` or `.csv` file, or a struct from a `.toml` file. Returns a scalar, vector, matrix, or struct depending on the file format and content.

```
x = load("signal.npy")
h = load("coeffs.csv")
cfg = load("config.toml")       % returns a struct
sr = cfg.audio.sample_rate       % access nested fields
```

### `load(filename, varname)`
Load one named array from a `.npz` archive.

```
x = load("session.npz", "signal")
h = load("session.npz", "filter")
```

### `whos(filename)`
List the contents of a `.npz` archive — name, type (`real` or `complex`), and size of each stored array. Returns `None`; output is printed.

```
whos("session.npz")
```

Example output:
```
  Name                 Type       Size
  ────────────────────────────────────────────
  signal               complex    1024
  filter               real       65
  freqs                real       512
```

### `readtable(filename)` / `readtable(filename, Name, Value, …)`

Read a CSV file with a header row into a **table** (rustlab's MATLAB-compatible
table type — same as `table(...)`).

| Option | Default | Notes |
|--------|---------|-------|
| `"Delimiter"` | `","` | Single character, or `"\t"` / `"tab"` |
| `"NumHeaderLines"` | `0` | Lines to skip before the header row |
| `"VariableNamingRule"` | `"modify"` | `"modify"` = `matlab.lang.makeValidName`-style sanitize + uniquify; `"preserve"` keeps header text (use `T(:, "name")` for non-identifiers) |

- Columns that parse entirely as numbers → numeric table variables (vectors via `T.col`).
- Otherwise → text (string arrays).
- Missing cells (`""`, `NaN`, `NA`, `null`) in a numeric column → `NaN`.
- Quoted fields (RFC 4180, including `""` escapes) are supported; a quoted newline inside a field is **not** (v1).
- Blank lines are skipped.
- Closest MATLAB options: `Delimiter`, `NumHeaderLines`, `VariableNamingRule`.

```
T = readtable("robot_log.csv");
t = T.time;
x = T.x;
writetable(T, "copy.csv");
```

### `writetable(T, filename)` / `writetable(T, filename, "Delimiter", d)`

Write a table to CSV with a header row. Text fields that contain the delimiter,
quotes, or newlines are quoted. Numeric `NaN` is written as an empty cell
(round-trips through `readtable`). Only `table` values are accepted.

### `udpport` / `read` / `readline` / `configureTerminator` / `flush` / `udpclose`

UDP receive using only `std::net` (no extra crates). MATLAB-inspired subset of
`udpport`.

```
u = udpport(25000)                                    % bind 127.0.0.1:25000
u = udpport("LocalPort", 25000, "Timeout", 0.1)
u = udpport(25000, "Address", "0.0.0.0")              % all interfaces (explicit)
data = read(u)                 % text: whitespace-separated doubles → vector
data = read(u, "binary")       % packed IEEE-754 f64 (ByteOrder, default LE)
s = read(u, "string")          % whole datagram as a string
line = readline(u)             % text up to terminator
configureTerminator(u, "LF")   % "LF" | "CR" | "CR/LF" | custom
flush(u)                       % drain pending input datagrams
udpclose(u)                    % or clear u
```

**Bind default:** `127.0.0.1`. Binding all interfaces requires an explicit
`"Address", "0.0.0.0"` (or `"::"`).

**Text packet:** one UDP datagram, UTF-8, whitespace-separated real numbers
(`a+bi` accepted). **Binary packet:** contiguous IEEE-754 `f64` values in the
configured byte order; trailing partial bytes ignored. **Timeout:** empty
vector `[]` (or `""` for string / readline).

`read` / `readline` / `flush` / `configureTerminator` currently accept only a
`udpport` handle (file I/O forms are not implemented). Serial ports are **not**
implemented — see `dev/plans/serialport_proposal.md`. Live-plot example:
`examples/plot/udp_live_plot.rlab` (do not run as a CI notebook).

---

## Controls Toolbox

Classical control systems — transfer functions, state-space, frequency analysis, and optimal control.

### `tf(arg)` / `tf(num, den)` / `tf(sys)` / `tf(A, B, C, D)`

Create a transfer function.

```
s = tf("s")              % Laplace variable: num=[1,0], den=[1]
G = tf([10], [1, 2, 10]) % 10 / (s² + 2s + 10)
```

Build TFs from `s` using arithmetic — the preferred idiom:

```
s   = tf("s")
G   = 10 / (s^2 + 2*s + 10)
C   = 5 * (s + 2) / s       % PI controller
T   = G * C / (1 + G * C)   % closed-loop
```

Supported arithmetic: `+`, `-`, `*`, `/`, `^` (integer exponent), and scalar operands.

**Convert from state-space (SISO).** Either pass a `sys` value built by `ss(...)` or pass the four matrices directly:

```
% From a state-space value:
sys = ss([0,1; -4,-0.5], [0;1], [1,0], 0)
G   = tf(sys)                  % G(s) = 1 / (s² + 0.5s + 4)

% Equivalent — four-matrix sugar:
G = tf([0,1; -4,-0.5], [0;1], [1,0], 0)
```

Uses the Faddeev–LeVerrier recursion to compute `det(sI − A)` and `C·adj(sI − A)·B + D·det(sI − A)` directly, in O(n⁴), without eigenvalue solves or root-finding. SISO only — `B` is n×1, `C` is 1×n, `D` is 1×1. No automatic pole-zero cancellation: redundant factors stay in both numerator and denominator (a future `minreal(G)` would handle that).

### `tfdata(G)`

Extract numerator and denominator coefficient vectors from a transfer function. Always multi-return.

```
G = tf([1, 2], [1, 3, 5])
[num, den] = tfdata(G)   % num = [1, 2], den = [1, 3, 5]
```

Coefficients are in descending-power order (index 0 = highest power), matching the convention used everywhere else.

### `pole(G)`

Roots of the denominator (open-loop poles).

```
G = tf([10], [1, 2, 10])
p = pole(G)   % ≈ [-1+3j, -1-3j]
```

### `zero(G)`

Roots of the numerator (transmission zeros).

```
G = tf([1, 1], [1, 2, 10])
z = zero(G)   % ≈ -1
```

### `ss(G)` / `ss(A, B, C, D)`

Two forms:

- `ss(G)` — convert a transfer function to state-space in observable canonical form.
- `ss(A, B, C, D)` — build a state-space directly from matrices (any input/output dimensions).

```
% TF → SS (observable canonical form):
sys = ss(G)
A = sys.A   B = sys.B   C = sys.C   D = sys.D

% Build SS from physics-derived matrices:
sys = ss([0,1; -4,-0.5], [0;1], [1,0], 0)
```

Each field is a `CMatrix`. Eigenvalues of `A` match `pole(G)` for the converted form.

**Shape rules for `ss(A, B, C, D)`:** `A` is n×n, `B` is n×m, `C` is p×n, `D` is p×m. A scalar `0` for `D` is accepted and broadcast to p×m.

### `ctrb(A, B)`

Controllability matrix `[B, AB, A²B, …]` — size n × (n·m).

Full column rank ↔ system is controllable.

```
sys = ss(G)
Wc  = ctrb(sys.A, sys.B)
rank(Wc)   % should equal n for controllable system
```

### `obsv(A, C)`

Observability matrix `[C; CA; CA²; …]` — size (n·p) × n.

Full row rank ↔ system is observable.

```
Wo = obsv(sys.A, sys.C)
rank(Wo)
```

### `bode(G)` / `bode(G, w)` / `[mag, phase, w] = bode(G)`

Bode magnitude and phase plot (log10(ω) x-axis). Always plots; returns data as a tuple.

- `mag` — magnitude in dB
- `phase` — phase in degrees (unwrapped)
- `w` — frequency vector in rad/s

```
G = tf([10], [1, 2, 10])
bode(G)                      % interactive plot
[m, p, w] = bode(G)          % capture data
[m, p, w] = bode(G, w_vec)  % user-supplied frequencies
```

### `nyquist(G)` / `nyquist(G, w)` / `nyquist(G, "pos-only")` / `[re, im, w] = nyquist(G)`

Nyquist plot of $L(j\omega)$ in the complex plane — the canonical visual for closed-loop stability analysis. `G` is a `tf` (from `tf(...)`) or a `ss` (from `ss(...)` / `ss(A, B, C, D)`). Always plots; returns data as a tuple.

The plot shows:
- The positive-frequency locus and its conjugate mirror (closed contour by default; `"pos-only"` omits the mirror).
- A scatter marker at $-1 + 0j$ — encirclements of $-1$ count to the Nyquist criterion; the closest-approach distance is the sensitivity peak $1/M_S$.
- Equal aspect ratio so a unit circle around $-1$ reads as round (Kalman frequency-domain inequality $|1 + L(j\omega)| \geq 1$).

The default frequency grid uses the same auto-range heuristic as `bode(G)` (decades around the dominant pole), then refines near $-1$ in a two-pass densification so the closest-approach reading is clean. Pass an explicit `w` to override.

Returned arrays are the **positive-frequency** branch only.

```
G = tf([1], [1, 0.3, 1])     % lightly-damped second order
nyquist(G)                    % plot
[re, im, w] = nyquist(G)      % capture positive-frequency locus

% Loop transfer for an LQR design — verify the Kalman FDI graphically:
sys = ss(tf([10], [1, 2, 10]))
L   = tf(sys.A, sys.B, K, 0)
nyquist(L)                    % locus skirts the unit circle around -1
```

### `c2d(sys, Ts)` / `c2d(A, B, C, D, Ts)` / `c2d(num, den, Ts)`

Convert a continuous-time LTI system to discrete time.

Rustlab already has `tf` / `ss` system objects, but they do **not** store a
sample time, so `Ts` is always an argument (including for `d2c`). Supported
forms:

```
sysd = c2d(sys, Ts)                         % tf or ss → same type
sysd = c2d(sys, Ts, "zoh"|"foh"|"tustin"|"matched")
sysd = c2d(sys, Ts, "tustin", w)            % prewarp at w rad/s
sysd = c2d(sys, Ts, "prewarp", w)           % same as tustin + w
[Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts)
[numd, dend] = c2d(num, den, Ts)
```

Methods:

| Method | Notes |
|---|---|
| `"zoh"` (default) | Zero-order hold via the augmented-matrix `expm` |
| `"foh"` | First-order (triangle) hold — Franklin / Octave form |
| `"tustin"` | Bilinear; optional prewarp frequency (rad/s) |
| `"matched"` | Pole-zero matching (SISO only); pads excess poles with $z=-1$ and matches DC gain (or a mid-band gain when the plant has an integrator) |

Single-output ABCD form returns an `ss` value; single-output polynomial form
returns a `tf`. `Ts` must be a positive finite scalar.

```
sys = ss(-2, 2, 1, 0);
sysd = c2d(sys, 0.1);                  % ZOH
[Ad, Bd, Cd, Dd] = c2d(-1, 1, 1, 0, 0.05, "tustin");
[numd, dend] = c2d([1], [1, 0.4, 1], 0.1, "matched");
```

### `d2c(sys, Ts)` / `d2c(Ad, Bd, Cd, Dd, Ts)` / `d2c(numd, dend, Ts)`

Convert a discrete-time LTI system to continuous time. Same calling forms as
`c2d`. Because rustlab `tf` / `ss` values do not carry `Ts`, the sample time is
**always required** (unlike MATLAB `d2c(sys)`).

Methods: `"zoh"` (default) and `"tustin"` (optional prewarp). ZOH uses the
matrix logarithm of the augmented discrete matrix; it errors clearly when that
logarithm is undefined over the reals (zero or negative-real eigenvalues of
`Ad` — try `"tustin"` or a different `Ts`).

```
[Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts);
[Ar, Br, Cr, Dr] = d2c(Ad, Bd, Cd, Dd, Ts);   % ≈ A,B,C,D
sysc = d2c(sysd, Ts, "tustin");
```

### `step(G)` / `step(G, t_end)` / `[y, t] = step(G)`

Unit step response. Always plots; returns data as a tuple.

```
G = tf([10], [1, 2, 10])
step(G)
[y, t] = step(G)       % capture
[y, t] = step(G, 5)    % specify final time (seconds)
```

Auto `t_end = 10 / min(|Re(poles)|)` capped at 100 s.

### `margin(G)` / `[Gm, Pm, Wcg, Wcp] = margin(G)`

Stability margins from the Bode plot.

- `Gm` — gain margin (linear ratio; `Inf` if no phase crossover)
- `Pm` — phase margin (degrees; `Inf` if no gain crossover)
- `Wcg` — phase crossover frequency, rad/s
- `Wcp` — gain crossover frequency, rad/s

```
G = tf([1], [1, 0.5, 1, 0])
[Gm, Pm, Wcg, Wcp] = margin(G)
fprintf("GM=%.1f dB  PM=%.1f deg\n", 20*log10(Gm), Pm)
```

### `[K, S, P] = lqr(A, B, Q, R[, N])` / `lqr(sys, Q, R[, N])`

Continuous-time Linear-Quadratic Regulator (MATLAB-compatible). Solves the CARE
and returns the optimal state-feedback gain.

- `A`, `B` — plant matrices, or `sys` from `ss()`
- `Q` — n×n state weight (Hermitian, positive semi-definite)
- `R` — m×m input weight (Hermitian, **positive definite**)
- `N` — optional n×m cross term (cost ∫(x′Qx + u′Ru + 2x′Nu) dt)
- `K` — m×n gain with **u = −Kx**
- `S` — n×n CARE solution
- `P` — closed-loop eigenvalues `eig(A − B K)`

```
A = [0, 1; 0, 0]; B = [0; 1];
[K, S, P] = lqr(A, B, eye(2), 1)
% analytic: K = [1, sqrt(3)], all Re(P) < 0

sys = ss(A, B, [1, 0], 0)
[K, S, P] = lqr(sys, eye(2), 1, [0.1; 0.2])   % with cross term N
```

Algorithm: absorb `N` into `(Ā, Q̄)`, then Hamiltonian eigendecomposition of
`H = [Ā, −B R⁻¹ B′; −Q̄, −Ā′]`; `S = V₂ V₁⁻¹` from the stable invariant
subspace. Errors match MATLAB wording when `R` is not positive definite or
sizes disagree.

### `[K, S, P] = dlqr(A, B, Q, R[, N])`

Discrete-time LQR (MATLAB-compatible). Solves the DARE; **u = −Kx**.

- Same `Q` / `R` / `N` conventions as `lqr`
- `S` — DARE solution
- `P` — closed-loop eigenvalues `eig(A − B K)` (stable when `|λ| < 1`)

```
Ts = 0.1;
A = [1, Ts; 0, 1]; B = [0.5*Ts^2; Ts];
[K, S, P] = dlqr(A, B, eye(2), 1)
```

Algorithm: absorb `N`, then symplectic eigendecomposition when `A` is
invertible; value iteration otherwise. Shared with `dare`.

### `[L, P, E] = lqe(A, G, C, Q, R[, N])`

Continuous-time linear-quadratic estimator (MATLAB-compatible). Dual of
`lqr` via the same CARE solver.

- Plant: `ẋ = A x + … + G w`, `y = C x + v`
- `Q = E[w w']` (`nw×nw`), `R = E[v v']` (`ny×ny`, positive definite)
- `N = E[w v']` optional (`nw×ny`)
- `L` — gain for `ẋ̂ = A x̂ + L (y − C x̂)`
- `P` — steady-state error covariance (CARE solution)
- `E` — `eig(A − L C)`

```
A = [0, 1; 1, 0]; G = [1; 1]; C = [1, 0];
[L, P, E] = lqe(A, G, C, 1, 1)
% analytic: L = (1+sqrt(2)) * [1; 1]
```

Equivalence: `[K, S] = lqr(A', C', G*Q*G', R[, G*N]); L = K'; P = S`.

### `[kest, L, P] = kalman(sys, Qn, Rn[, Nn])`

Steady-state Kalman filter design from a continuous `ss` plant
(MATLAB Control System Toolbox). Build `sys = ss(A, [B G], C, [D H])`
so the last `size(Qn,1)` inputs are process-noise channels.

- Returns estimator `kest` with inputs `[u; y]` and outputs `[ŷ; x̂]`
- `L`, `P` match `lqe(A, G, C, Qn, Rn[, Nn])`
- Continuous-time only (rustlab `ss` does not store `Ts`)
- Noise feedthrough `H` must be zero (MATLAB continuous-time restriction)

```
sys = ss(A, [B, G], C, zeros(1, 2));
[kest, L, P] = kalman(sys, 1, 0.1)
```

### `[x, P] = kf_predict(x, P, A, Q)` / `kf_predict(x, P, A, B, u, Q)`

Discrete-time linear Kalman **predict** step: `x⁻ = A x + B u`,
`P⁻ = A P A' + Q`.

### `[x, P, K] = kf_update(x, P, y, C, R[, "joseph"])`

Discrete-time linear Kalman **update**: `K = P C'(C P C' + R)⁻¹`,
`x⁺ = x + K(y − C x)`, `P⁺ = (I − K C) P` (or Joseph form).

```
[x, P] = kf_predict(x, P, A, Q);
[x, P, K] = kf_update(x, P, y, C, R);
```

### `[x, P] = ekf_predict(x, P, f, F, Q)` / with `u`

### `[x, P, K] = ekf_update(x, P, y, h, H, R)`

Extended Kalman filter steps. `f` / `h` are lambdas or function handles;
`F` / `H` are analytic Jacobians, or `[]` for central finite differences
(`ε = 1e-6 · max(1, |xᵢ|)`).

**Why not MATLAB `trackingEKF`?** Those System objects carry multi-object
tracking, gating, and measurement models. For biped IMU scripts a
function-based one-step API is enough and stays easy to read.

```
f = @(x) x + dt * sin(x);
[x, P] = ekf_predict(x, P, f, [], Q);          % numerical F
[x, P, K] = ekf_update(x, P, y, @(x) x^3, [], R);
```

### `q = madgwick(q, gyro, accel[, mag], beta, dt)`

### `[q, eInt] = mahony(q, gyro, accel[, mag], kp, ki, dt[, eInt])`

Madgwick (2011) and Mahony (2008) orientation filters. Gyro in **rad/s**;
`q` is `[w; x; y; z]`. Accel / mag are direction vectors (normalised
internally). Near-zero accel (or mag) skips that correction for the sample.

**Versus MATLAB `imufilter` / `ahrsfilter`:** those are tunable error-state
Kalman filters that also estimate gyro bias, linear acceleration, and
(for `ahrsfilter`) magnetic disturbance. These builtins implement the
published complementary / gradient-descent steps with explicit gains
(`beta` or `kp`/`ki`) and no bias state unless you wrap them.

```
q = madgwick([1;0;0;0], gyro, accel, 0.1, 0.01);
[q, eInt] = mahony(q, gyro, accel, 2.0, 0.01, 0.01, eInt);
```

### `rlocus(G)`

Root locus — plot closed-loop pole trajectories as loop gain K sweeps 0 → ∞.

Each coloured path shows where one open-loop pole migrates as K increases. Trajectories start at the open-loop poles (K = 0) and end at the finite zeros or at infinity (K → ∞).

```
s = tf("s")
G = 1 / (s * (s + 1))
rlocus(G)
```

The plot x-axis is the real part of the poles, y-axis is the imaginary part.

---

## S-Parameters (RF)

Read, build, and inspect RF S-parameter networks captured from VNAs as Touchstone files (`.s1p`, `.s2p`, `.s3p`, `.s4p`). Phase 1 covers the data type, file I/O, and basic accessors. Conversions, Smith-chart plotting, and analysis (VSWR, stability, gain circles) ship in later phases.

### `sparameters(filename)` / `sparameters(S, freqs)` / `sparameters(S, freqs, Z0)`

Construct an N-port S-parameter network.

```
% Read a 2-port Touchstone file written by a VNA:
s = sparameters("amp.s2p")

% Build from raw arrays — Tensor3 of shape [n_freqs, n_ports, n_ports]
% plus a real frequency vector in Hz.
S = zeros3(101, 2, 2)
f = linspace(1e9, 6e9, 101)
s = sparameters(S, f)             % default reference impedance Z0 = 50 Ω
s = sparameters(S, f, 75)         % explicit Z0 (Ω)
```

Returns a struct with these fields, indexable through normal `s.field` access:

| Field | Type | Meaning |
|---|---|---|
| `parameters` | Tensor3 | Complex S-parameters, shape `[n_freqs, n_ports, n_ports]`. `parameters(k, i, j)` is `S_{ij}` at the k-th frequency. |
| `frequencies` | real Vector | Length `n_freqs`, Hz, strictly increasing. |
| `num_ports` | Scalar | Port count. |
| `impedance` | Scalar | Reference impedance Z0 (Ω). |

Validation: the S array must be square in the port dimensions, the frequency vector must match `n_freqs` and be strictly increasing, and the reference impedance must be positive. The Touchstone v1.1 reader handles `.s1p` through `.s4p` with formats `RI` / `MA` / `DB` and frequency units Hz / kHz / MHz / GHz. The writer (via the standard `save(s, path)` interface in a later phase) emits the lossless `RI` form in Hz.

A printed sparameters value renders as a single-line summary:

```
sparameters: 2-port, 201 frequencies [1 GHz .. 6 GHz], Z0 = 50 Ω
```

### `nports(s)`

Port count of an S-parameter network.

```
s = sparameters("amp.s2p")
n = nports(s)                     % 2
```

### `freqs(s)`

The (real) frequency vector in Hz.

```
s = sparameters("amp.s2p")
f = freqs(s)
```

### `sij(s, i, j)`

Generic S-parameter slice — complex Vector of length `n_freqs` containing `S_{ij}(f)` at every frequency. Port indices are 1-based and must satisfy `1 ≤ i, j ≤ nports(s)`.

```
s   = sparameters("3port.s3p")
s31 = sij(s, 3, 1)                % port-3 reflection from port-1 drive
```

### `s11(s)` / `s12(s)` / `s21(s)` / `s22(s)`

Convenience accessors for the four 2-port S-parameter traces. Each returns a complex Vector of length `n_freqs`. `s11` works on any network with at least one port; `s12`, `s21`, `s22` require at least two.

```
s    = sparameters("amp.s2p")
db21 = mag2db(abs(s21(s)))        % insertion-loss / gain in dB vs frequency
```

### Parameter conversions

Convert between the common network-parameter representations. Each `xx2yy` builtin takes an `xx`-tagged sparameters network and returns a `yy`-tagged one with the same frequency vector and reference impedance. Calling a conversion on a wrongly-tagged input is a hard error (no silent guessing).

```
s   = sparameters("amp.s2p")      % S-tagged
z   = s2z(s)                      % Z-tagged; per-frequency Z = Z0·(I+S)(I−S)⁻¹
s2  = z2s(z)                      % round-trips back to S
y   = s2y(s)
abcd = s2abcd(s)                  % 2-port only
t   = s2t(s)                      % 2-port only (cascade-form)
```

| Function | Direction | Ports | Formula |
|---|---|---|---|
| `s2z(s)` / `z2s(z)` | S ↔ Z | N | `Z = Z0·(I+S)·(I−S)⁻¹`; `S = (Z−Z0·I)·(Z+Z0·I)⁻¹` |
| `s2y(s)` / `y2s(y)` | S ↔ Y | N | `Y = (1/Z0)·(I−S)·(I+S)⁻¹`; `S = (I−Z0·Y)·(I+Z0·Y)⁻¹` |
| `s2t(s)` / `t2s(t)` | S ↔ T | 2 | Pozar §4.4 (T multiplies under cascade) |
| `s2abcd(s)` / `abcd2s(a)` | S ↔ ABCD | 2 | Pozar Table 4.2 (voltage/current chain) |
| `parameter_type(s)` | inspection | any | Returns "S" / "Z" / "Y" / "T" / "ABCD" |

The Display label tracks the parameter type:

```
> z
sparameters: 2-port Z, 201 frequencies [10 MHz .. 6 GHz], Z0 = 50 Ω
```

The accessor names `s11`/`s12`/`s21`/`s22`/`sij` still slice the parameter tensor regardless of type — what they extract is whatever the current parameter set is (`Z11` if Z-tagged, `Y21` if Y-tagged, etc.). The Display tag tells you which.

### `cascade(s1, s2, ...)`

Cascade two or more 2-port S-parameter networks. Computed via T-parameter multiplication: convert each to T, multiply, convert back. All inputs must share the same frequency grid (strict — no auto-interpolation) and reference impedance.

```
att = sparameters("pad_10dB.s2p")
pair = cascade(att, att)              % 20 dB total insertion loss
chain = cascade(input_match, lna, output_filter)
```

### `deembed(meas, left, right)`

Remove known fixture networks on either side of a device under test. Computed via `T_DUT = T_left⁻¹ · T_meas · T_right⁻¹`. All three networks must be 2-port S-parameters on the same frequency grid and reference impedance.

```
meas = sparameters("dut_with_fixtures.s2p")
L    = sparameters("fixture_left.s2p")
R    = sparameters("fixture_right.s2p")
dut  = deembed(meas, L, R)
```

### `newref(s, Z_new)`

Renormalise an S-parameter network to a different reference impedance. The math goes through the Z-domain detour; the network's original Z0 is read from `s.impedance`. The returned network carries `Z_new` in its `impedance` field. Scalar `Z_new` only in Phase 2 — per-port renormalisation lands in Phase 6.

```
s50 = sparameters("amp.s2p")       % typically 50 Ω
s75 = newref(s50, 75)              % renormalise for a 75 Ω system
```

### Saving to Touchstone

`save(s, "out.s2p")` writes the network as Touchstone v1.1 (RI format, Hz frequency unit, 15 sig-fig precision so the round-trip is effectively lossless against f64). The path's `.sNp` extension is inspected to dispatch; the port-count digit doesn't have to match `nports(s)` literally (the writer always emits the actual port count), but the convention is to use it. The input must be S-typed — convert with `z2s`/`y2s`/etc. first if you started in another domain.

```
s   = sparameters("amp.s2p")
s75 = newref(s, 75)
save("amp_75ohm.s2p", s75)
```

### `smith(...)` and `marker(...)` — Smith chart plotting

Plot reflection coefficients on a Smith chart. A point is placed at $\Gamma = (z - 1)/(z + 1)$ for the normalised impedance $z = Z/Z_0$, the convention of MATLAB's `smithplot`: the matched load is at the centre, a short at $\Gamma = -1$ (left), an open at $\Gamma = +1$ (right), a pure reactance on the unit circle, and the inductive half ($x > 0$) on top. The grid is the unit circle, the real axis, and the constant-r circles and constant-x arcs for 0.2, 0.5, 1, 2, and 5, with the r values printed along the real axis and the x values (`+j0.5`, `-j2.0`, …) around the rim. The chart has no Cartesian axes; the view is the unit disk with room for the labels, at equal aspect.

```
s = sparameters("amp.s2p")
smith(s)                              % default: plot S11 and S22 on a Z-grid
smith(s, 2, 2)                        % a specific Sij port pair
smith(gamma_vec)                      % raw complex Vector of reflection coefficients
smith(0.5 + 0.3*j)                    % one value, drawn as a marker
smith("amp.s2p")                      % convenience: smith() + sparameters() in one call
smith(s, "grid", "Y")                 % admittance grid (constant-G circles + constant-B arcs)
smith(s, "grid", "ZY")                % immittance overlay (both Z and Y grids)
smith(gamma_vec, "Color", "m")        % trace colour (MATLAB-style; see marker)
smith(gamma_vec, "DisplayName", "series L (constant r)")
smith(gamma_vec, "label", "")         % same option; empty hides the legend entry
```

Grid modes:

| Mode | Layout |
|---|---|
| `"Z"` (default) | Impedance grid — constant-R circles + constant-X arcs |
| `"Y"` | Admittance grid: the Z grid turned through 180° ($\Gamma = (1 - y)/(1 + y)$), so a capacitive susceptance is in the lower half. Labels are the g and b values |
| `"ZY"` | Both overlaid — useful for matching-network design. Labels are the impedance values |

Rules:

- The network must hold S-parameters (or mixed-mode `Smm`). `smith(s2z(s))` is an error that names the conversion back (`z2s`, `y2s`, `t2s`, `abcd2s`).
- `smith` starts a new chart unless `hold on` is set and the subplot is already a Smith chart; then it adds its traces (MATLAB `smithplot` under `hold on`). The caller's hold state is never changed.
- `"DisplayName", name` (alias `"label"`) sets the legend text for a **single-trace** call, overriding the default `"Γ"` (raw gamma) or `"Sij"`. An empty string hides that series from the legend (same as plot). Multi-trace `smith(s)` (default S11+S22) errors — use `smith(s, i, j)` first.
- A value outside the drawn square is clipped, and `smith` prints `smith: warning: N of M S21 values lie outside the chart (largest |Γ| = …)`. A transmission term such as `S21` of an amplifier is the usual cause — plot it with `rfplot`. `NaN` values break the trace.
- A later `plot` (or any other plot without `hold on`) replaces the chart and autoscales again.

`marker(gamma, label)` drops a labelled scatter point on the active Smith axes. The label appears in the legend, which is drawn beside the chart. `"Color", c` sets its colour, MATLAB-style: a letter or name (`"r"`, `"red"`, `"gold"`), `"#rrggbb"`, or an `[r g b]` triplet in [0, 1]. The pair may follow `gamma` directly (`marker(g, "Color", [0 0.5 1])`, no label) or the label. `smith(..., "Color", c)` takes the same values and colours every trace of that call, so a marker can match its trace. Prefer a theme-readable colour such as `"gold"` for load markers on dark themes (never dark-on-dark):

```
smith(g25, "DisplayName", "load path", "Color", "c")
marker(g25(1), "25 ohm at DC", "Color", "c")
```

Chart cardinal points are good things to mark:

```
marker(0,  "matched")    % chart centre — Γ = 0, perfect match
marker(-1, "short")      % left edge of real axis
marker(1,  "open")       % right edge of real axis
z0 = 50; zl = 100;
gl = (zl - z0) / (zl + z0);          % 1/3
marker(gl * exp(-2j * pi/4), "λ/8 toward the generator")   % -j/3
marker(gl * exp(-2j * pi/2), "λ/4: z = 0.5")               % -1/3
```

Moving toward the generator along a lossless line multiplies Γ by $e^{-2j\beta\ell}$, a clockwise turn about the centre; a series inductor moves a point clockwise along its constant-r circle and a series capacitor counter-clockwise.

**Backends.** Each backend draws the grid itself from `rustlab_plot::smith`, in colours taken from the plot theme (labels at least 4.5:1 contrast on the background): SVG/PNG and LaTeX/PDF (via SVG) with the legend beside or below the chart so it never covers the grid, HTML/Plotly with hidden axes and the labels as annotations, the live `rustlab-viewer` with hidden axes and the labels drawn in the plot, and animations through those two paths. The terminal draws the grid without labels and keeps `Re(Γ)` / `Im(Γ)` axes. SVG/PNG labels and legend text scale with the chart (about 20 px on a full 900 × 500 panel, at least 11 px), so they stay about 7 pt when LaTeX sets the plot at the text width. A chart too small for every label at its size (under about 6.5 label heights per unit of Γ) keeps only `1.0` and `±j1.0` so labels cannot collide.

### `rfplot(...)` — magnitude / phase / group-delay vs frequency

Standard RF-engineering plots of S-parameter traces against frequency on a log-x axis. The default form takes a 2-port network and lays out the canonical 2×2 review panel; single-trace forms pull out one transformation of one port pair.

```
s = sparameters("amp.s2p")

% Standard 2x2 review panel: |S11| dB, |S21| dB, |S12| dB, |S22| dB
% (top-left, top-right, bottom-left, bottom-right). Log frequency axis.
rfplot(s)

% Single-trace forms — kind is one of magnitude, db, phase, unwrap, groupdelay.
rfplot(s, "db",          2, 1)      % S21 in dB
rfplot(s, "magnitude",   2, 1)      % |S21|, linear
rfplot(s, "phase",       2, 1)      % wrapped phase, degrees
rfplot(s, "unwrap",      2, 1)      % unwrapped phase, degrees
rfplot(s, "groupdelay",  2, 1)      % group delay τ_g = -dφ/dω, seconds
```

| Kind | Y-axis quantity |
|---|---|
| `"magnitude"` | `|Sij|` (linear) |
| `"db"` | `20·log10|Sij|`, floored at −200 dB |
| `"phase"` | `arg(Sij)` in degrees, wrapped to (−180, 180] |
| `"unwrap"` | Unwrapped `arg(Sij)` in degrees |
| `"groupdelay"` | `−dφ/dω` in seconds via central difference on the unwrapped phase |

Group delay uses a forward/backward difference at the endpoints and central differences in the interior. The unwrap rule is the standard ±2π jump removal applied to the running cumulative correction.

For non-2-port networks the default form falls back to a single `|S11|` dB trace; the single-trace form works for any port pair within range. The frequency axis goes through `semilogx` (logarithmic decade ticks). Frequencies are scaled into an engineering unit chosen from the data range — Hz, kHz, MHz, GHz, or THz — matching MATLAB `rfplot`'s default `engunits` mode (since R2018b): the largest frequency picks the unit via the same `< 10³ / 10⁶ / 10⁹ / 10¹²` thresholds as `getFrequencyEngUnits`, the x data are divided by that unit, and the axis title is `Frequency (GHz)` (etc.) so ticks stay plain numbers with no SI letter suffix. Each panel gets the appropriate Y-axis label (`|Sij| (dB)`, `arg(Sij) (deg)`, etc.) automatically.

### Analysis: VSWR, return loss, stability, gain

The standard RF-analysis suite. All operate on an `sparameters` network and return per-frequency vectors; the circles helpers return tagged structs consumable by `smith_circle()` for Smith-chart overlay.

**Port-level metrics**

```
s   = sparameters("amp.s2p")
v1  = vswr(s, 1)                        % real Vector: VSWR at port 1
rl1 = return_loss(s, 1)                 % real Vector: -20·log10|S11|, dB
il  = insertion_loss(s, 2, 1)           % real Vector: -20·log10|S21|, dB
```

| Function | Returns | Definition |
|---|---|---|
| `vswr(s, port)` | real Vector | `(1+|Sii|)/(1−|Sii|)`; capped at 1e6 to keep plots finite |
| `return_loss(s, port)` | real Vector, dB | `−20·log10|Sii|`; floored at 200 dB |
| `insertion_loss(s, i, j)` | real Vector, dB | `−20·log10|Sij|`; floored at 200 dB |

**Reflection with termination** (2-port only)

```
gin  = gammain(s, 0.3 + 0.4*j)          % broadcast scalar across frequencies
gout = gammaout(s, gamma_source_vec)    % per-frequency vector matching n_freqs
```

| Function | Returns | Definition |
|---|---|---|
| `gammain(s, gamma_load)` | complex Vector | `S11 + S12·S21·ΓL / (1 − S22·ΓL)` |
| `gammaout(s, gamma_source)` | complex Vector | `S22 + S12·S21·ΓS / (1 − S11·ΓS)` |

**Stability** (2-port only)

```
K   = stabilityk(s)                     % Rollett K vs frequency
[m1, m2] = stabilitymu(s)               % single-number tests
```

Unconditionally stable iff `K > 1` AND `|Δ| < 1`, or equivalently iff `µ1 > 1` (equivalently `µ2 > 1`).

| Function | Returns | Definition |
|---|---|---|
| `stabilityk(s)` | real Vector | `(1 − |S11|² − |S22|² + |Δ|²) / (2·|S12·S21|)`; `Δ = S11·S22 − S12·S21` |
| `stabilitymu(s)` | tuple `(µ1, µ2)` of real Vectors | `µ1 = (1−|S11|²)/(|S22 − Δ·conj(S11)| + |S12·S21|)`; symmetric for µ2 |

**Simultaneous conjugate match** (2-port only — useful where K > 1)

```
gms = gammams(s)                        % source termination for max gain
gml = gammaml(s)                        % matched load termination
mag = gainmax(s)                        % maximum available / stable gain, dB
```

Defining property: `Γin(s, gml) = conj(Γms)` and `Γout(s, gms) = conj(Γml)`.

| Function | Returns | Definition |
|---|---|---|
| `gammams(s)` | complex Vector | Source Γ for simultaneous conjugate match |
| `gammaml(s)` | complex Vector | Load Γ for simultaneous conjugate match |
| `gainmax(s)` | real Vector, dB | `MAG = |S21/S12|·(K − √(K²−1))` when K > 1; `MSG = |S21/S12|` otherwise |

**Stability and gain circles** (2-port only — return tagged structs for Smith overlay)

```
in_circles = stability_circles(s, "input")
out_circles = stability_circles(s, "output")
g15_circles = gain_circles(s, 15)       % loci of ΓL giving 15 dB operating gain
```

Both return a struct with these fields:

| Field | Type | Meaning |
|---|---|---|
| `centres` | complex Vector | Circle centres, length n_freqs |
| `radii` | real Vector | Circle radii |
| `frequencies` | real Vector | Hz |
| `domain` | string | `"source"` (Γs plane) or `"load"` (ΓL plane) |

Overlay the circles on a Smith chart by iterating:

```
smith(s)
cs = in_circles.centres
rs = in_circles.radii
for k = 1:len(freqs(s))
  smith_circle(cs(k), real(rs(k)))
end
```

### `smith_circle(centre, radius [, label])`

Overlay one parametric circle on the active Smith axes. `centre` is a complex scalar; `radius` is a non-negative real. The optional label appears in the legend (empty/missing label keeps it out). Use this to render stability or gain circles, or any other matching-design construct that has a circular locus in the reflection plane.

On a Smith chart only the part of the circle inside $|\Gamma| = 1$ is drawn, ending exactly on the rim: these are loci of passive terminations. A circle wholly outside the disk draws nothing — for an unconditionally stable amplifier every stability circle does, and `min(abs(cs) - real(rs)) > 1` confirms it. Off a Smith chart the whole circle is drawn.

### Phase 6 — polish

**`interp_freq(s, freqs_new)`** — linearly interpolate an S-parameter network onto a new frequency grid. Required before cascading two networks measured on different VNA sweeps, and before any builtin that needs uniform spacing (notably `s2td`). The new grid must be monotonically increasing and entirely within the source range; extrapolation is rejected because RF measurements are bandlimited and extrapolated values give worse answers than failing.

```
a = sparameters("amp.s2p")        % e.g. 1, 1.5, 2 GHz
b = sparameters("filter.s2p")     % e.g. 1, 2 GHz
b_unified = interp_freq(b, freqs(a))   % onto amp's grid
chain     = cascade(a, b_unified)
```

**Touchstone noise-parameter access** — many `.s2p` files include an optional noise block after the S-block. The reader picks it up automatically when present. Access the per-frequency noise data:

| Builtin | Returns | Meaning |
|---|---|---|
| `has_noise(s)` | Bool | True iff the network carries a noise block |
| `noise_freqs(s)` | real Vector, Hz | Noise-block frequency grid (need not match the S grid) |
| `nfmin(s)` | real Vector, dB | Minimum noise figure NFmin |
| `gamma_opt(s)` | complex Vector | Optimum source reflection for minimum noise |
| `rn(s)` | real Vector | Normalised equivalent noise resistance Rn/Z0 |

Guard noise-accessor calls with `has_noise(s)` when working with a mix of files.

**`s2td(s, i, j [, "impulse" | "step"])`** — time-domain conversion via IFFT. The frequency grid must be uniformly spaced (call `interp_freq` onto a uniform grid first if not). Default mode is `"step"` (TDR convention). Returns `[t, y]` where `t` is in seconds (length 2N) and `y` is real.

```
s = sparameters("cable.s2p")
[t, step] = s2td(s, 2, 1)              % step response of S21
[t, imp]  = s2td(s, 2, 1, "impulse")
```

The result is the **baseband-equivalent response** — no DC extrapolation is performed. For a spectrum starting at f₀ > 0 (the usual VNA case), the time-domain signal carries the band-limited-pulse oscillation that's standard for VNA-derived TDR.

**Mixed-mode 4-port conversion** — for high-speed differential designs where ports 1+3 and 2+4 form differential pairs.

```
s_se = sparameters("diffpair_4port.s4p")    % single-ended
s_mm = s2smm(s_se)                          % mixed-mode (d1, d2, c1, c2)
s_back = smm2s(s_mm)                        % round-trips to single-ended
```

| Builtin | Direction | Result tag |
|---|---|---|
| `s2smm(s)` | single-ended → mixed-mode | `"Smm"` |
| `smm2s(smm)` | mixed-mode → single-ended | `"S"` |

The mixed-mode network is organised as the block matrix `[Sdd Sdc; Scd Scc]` with ports `[d1, d2, c1, c2]`. Port pairing convention: port 1 (positive) and port 3 (negative) form differential pair 1; ports 2/4 form differential pair 2 — the universal convention every commercial mixed-mode-capable VNA uses.

**Touchstone v2 tolerance** — `.s2p` files with `[Version] 2.0` and v1-compatible layouts now parse cleanly. Recognised keyword lines (consumed and ignored unless they affect the data):

- `[Version] 2.0` — informational, accepted
- `[Number of Ports]`, `[Number of Frequencies]`, `[Number of Noise Frequencies]` — informational
- `[Two-Port Data Order]`, `[Matrix Format]` — accepted when their value matches the v1-style default
- `[Network Data]`, `[Noise Data]`, `[End]`, `[Begin Information]`, `[End Information]` — accepted
- `[Reference] <z0>` — single-scalar form overrides the `# R <z0>` header default

Still rejected (with a clear error): per-port `[Reference]` lists, `[Mixed-Mode-Order]` tables. For files that use those features, use a single-ended export from the VNA and apply `s2smm` after loading.

---

## Language

### `print(a [, b, ...])`
Print one or more values to stdout, space-separated. A negative zero prints as `0` (see [Negative zero](#negative-zero)).
```
print(x)
print("mean:", mean(v), "std:", std(v))
```

### `disp(x)`
Display a value followed by a newline. Similar to `print` but always appends a newline and takes exactly one argument. `disp(-0)` is `0`, as in MATLAB (see [Negative zero](#negative-zero)). An integer prints with its class and every digit — it is not rounded through `double` (`disp(uint64(0xFFFFFFFFFFFFFFFF))` is `18446744073709551615  (uint64)`).
```
disp("Hello, world!")
disp(A)
```

### `input(prompt)` / `input(prompt, "s")`
Read one line from standard input.

`input(prompt, "s")` returns the line as a string. The characters are never parsed or executed. A blank Enter is `""`. This is the form for untrusted text (a pipe, a file, or a model reply).

`input(prompt)` evaluates the line as one pure expression: literals, variables, arithmetic, and pure builtins such as `sin`. It rejects assignments, indexed writes, function definitions, `run` / `eval` / `source` / `feval`, file or system calls, and calls to user functions. A blank or whitespace-only line is returned as that string.

End of stdin is a clean exit (code 0, no error line), the same policy as `audio_read` hitting EOF. The prompt is printed with no extra newline. The line is not stored in REPL history.

`input` is refused in a notebook, in `notebook watch`, and inside `parmap`. It does not read the environment, and no line-input builtin prints environment variables.

```
name = input("you: ", "s")
k = input("k = ")          % the user types  2*pi
```

### `fgetl(stdin)`
Read one raw line from the `stdin` handle. The newline is stripped. The characters are never executed. At end of input the result is the scalar `-1` (not an error). `ischar(line)` is true for a line and false for that `-1`.

`fgetl("stdin")` is a type error: pass the `stdin` handle. There is no `fopen`. The line is not stored in REPL history. Notebooks, `notebook watch`, and `parmap` refuse the read.

```
line = fgetl(stdin)
while ischar(line)
  disp(line)
  line = fgetl(stdin)
end
```

`audio_read` also consumes process stdin, as binary frames. A script uses either line input or `audio_read`, not both on the same stream.

### `ischar(x)`
True when `x` is a string. False for a number, including the `-1` that `fgetl` returns at end of input. A string array is not a string.

```
ischar("hi")    % true
ischar(-1)      % false
```

### `str2double(s)`
Parse a real number from a string. Leading/trailing whitespace is ignored.
`NaN`, `Inf`, and `-Inf` (any ASCII case) parse as those values. An empty
string, an invalid token, embedded whitespace (`"1 2"`), or a **complex**
form (`"1+2i"`, `"3j"`) returns real `NaN`. v1 is real-only — complex
parse is deferred. Element-wise on a string array → real vector of the
same length.

```
str2double("3.5")           % 3.5
str2double("  -2.5e3 ")     % -2500
str2double("NaN")           % NaN
str2double("1+2i")          % NaN (real-only v1)
str2double({"3", "x"})      % [3, NaN]
```

### `strsplit(s)` / `strsplit(s, delim)`
Split a string into a string array. With one argument, splits on Unicode
whitespace and drops empty pieces. With a delimiter string (or string
array of delimiters), splits on those exact substrings; consecutive
delimiters produce empty fields; a trailing delimiter yields a trailing
empty field. Multi-character delimiters are matched longest-first.
Subject must be a scalar string in v1.

```
strsplit("  a  b  c ")          % {"a", "b", "c"}
strsplit("a,b,c", ",")          % {"a", "b", "c"}
strsplit("a,,b,", ",")          % {"a", "", "b", ""}
strsplit("a::b:c", {"::", ":"}) % {"a", "b", "c"}
```

### `strtrim(s)`
Strip leading and trailing Unicode whitespace (`str.trim()`). Element-wise
on a string array.

```
strtrim("  hi  ")           % "hi"
strtrim({" a ", "b  "})     % {"a", "b"}
```

### `lower(s)` / `upper(s)`
Unicode case fold. Element-wise on a string array.

```
lower("AbC")                % "abc"
upper({"ab", "cd"})         % {"AB", "CD"}
```

### `contains(s, pattern)` / `startsWith(s, prefix)` / `endsWith(s, suffix)`
Substring / affix tests. Scalar subject + scalar pattern → `bool`. A
string-array subject returns a logical row of the same length. The pattern
may be a scalar (broadcast) or a string array of matching length.
Optional trailing `"IgnoreCase", true|false` (default `false`).

```
contains("hello", "ell")                        % true
contains("Hello", "hello", "IgnoreCase", true)  % true
startsWith({"foo", "bar"}, "f")                 % logical [1 0]
endsWith("file.rlab", ".rlab")                  % true
```

### `strfind(s, pattern)`
1-based character start indices of **every** match of `pattern` in `s`,
including overlapping matches, as a real row vector. No match (or an empty
pattern) → `[]`. Subject and pattern must be scalar strings in v1 (a
string-array subject would need a cell-of-vectors return, deferred).

```
strfind("abcabc", "bc")     % [2, 5]
strfind("aaaa", "aa")       % [1, 2, 3]  (overlapping)
strfind("hello", "z")       % []
```

### `keyboard` / `dbcont` / `dbquit`
`keyboard` pauses on a terminal at `K>> ` and runs what you type in the current workspace. `return` or `dbcont` resumes the script. `dbquit` aborts it (`rustlab run` and the REPL both exit 1). `exit` and `quit` at `K>> ` stay in the session. A nested `keyboard` prompts `K2>> `.

When stdin is not a terminal, `keyboard`, `dbcont`, and `dbquit` error immediately (`keyboard: no interactive terminal`) and do not enter the session. The same refusal applies in a notebook, in `notebook watch`, and inside `parmap`. Lines typed at `K>> ` are stored in REPL history.

```
keyboard          % type commands, then:  return
```

### `fprintf(fmt, args...)`
Formatted print. One scalar or string per specifier — a vector or matrix is an error (values are not recycled across elements). Extra arguments are ignored. A missing argument, a trailing `%`, or an unknown specifier is an error.

Specifiers: `%d` `%i` `%u` `%o` `%x` `%X` `%f` `%e` `%E` `%g` `%G` `%c` `%s` `%%`.
Flags: `-` (left), `+` (always sign), space (sign or leading space), `0` (zero-pad between the sign and the digits; `-` wins, and a precision on an integer suppresses `0`), `#` (`%#o` leading 0, `%#x`/`%#X` `0x`/`0X` except for 0, `%#f`/`%#e`/`%#g` keep the decimal point and `%g` trailing zeros), `,` (rustlab extension: thousands separators).
`*` reads the next argument as the width; `.*` reads it as the precision. A negative width means left-justify. A negative precision means "precision omitted".
Precision: `%s` is a maximum character count, `%d`/`%u`/`%o`/`%x` is a minimum digit count (`%.0d` of 0 is empty), `%f`/`%e` is digits after the decimal, `%g` is significant digits (`0` is treated as `1`). `%g` uses fixed form when the exponent is in `[-4, precision)` and scientific form otherwise. `%e`/`%g` exponents are `e+00` style; `%E`/`%G` use `E`.
`%d` truncates a double toward zero. An integer (`int8` … `uint64`) is printed from its stored value, so a `uint64` above `2^53` keeps every digit (`%u` of `uint64(0xFFFFFFFFFFFFFFFF)` is `18446744073709551615`). `%u` of a negative value wraps as a 64-bit unsigned integer. `%f` still converts an integer to double. `%c` is a Unicode code point (`char`); a negative or invalid code point errors.
Non-finite values print as MATLAB spells them: `Inf`, `-Inf`, `NaN`. `+` and the space flag apply to `Inf`, not to `NaN`. Non-finite values are space-padded, never zero-padded.
Escapes: `\n` `\t` `\r` `\b` `\f` `\\`. An unknown `\X` is kept as a backslash plus that character.
```
fprintf("x = %f, n = %d\n", 3.14, 42)
fprintf("GM=%.1f dB  PM=%.1f deg\n", 20*log10(Gm), Pm)
fprintf("population: %,d\n", 1234567)       % → population: 1,234,567
fprintf("price: $%,.2f\n", 1234567.89)      % → price: $1,234,567.89
fprintf("%+8.2f\n", 1.5)                    % → "   +1.50"
fprintf("%g\n", 1.23456789e7)               % → 1.23457e+07
```
- Does not append a trailing newline unless `\n` is included in the format string.
- A negative zero keeps its sign in `%g`, `%f`, and `%e`, as in C and MATLAB: `fprintf("%g\n", -0)` prints `-0`. `%d`, `%i`, and `%u` print `0`. Add zero (`x + 0`) to clear the sign. See [Negative zero](#negative-zero).

### `sprintf(fmt, args...)`
Same format specifiers, flags, and escapes as `fprintf`, but returns the formatted string instead of printing it.
```
s = sprintf("%,.2f", 1234567.89)    % → "1,234,567.89"
s = sprintf("%d items", 42)         % → "42 items"
s = sprintf("%+.2f", 1.5)           % → "+1.50"
```

### `commas(x)` / `commas(x, precision)`
Format a number with thousands-separator commas. Returns a string.
```
commas(1234567)         % → "1,234,567"
commas(1234567.89)      % → "1,234,567.89"
commas(1234567.89, 2)   % → "1,234,567.89"
commas(-9876543)        % → "-9,876,543"
```
- With one argument: integers display without decimals, floats use default precision.
- With two arguments: the second specifies the number of decimal places.

### `format` command
Set the global display format mode. Affects how numeric values are
auto-printed and how `disp` / `print` render numbers. Does **not** change
`sprintf` / `fprintf`.
```
format short        % default fixed display (MATLAB short)
format long         % 15 digits after the decimal
format shortE       % scientific, 4 decimals  →  3.1416e+00
format longE        % scientific, 15 decimals →  3.141592653589793e+00
format shortG       % fixed or scientific, 5 significant digits
format longG        % fixed or scientific, 15 significant digits
format scientific   % rustlab alias for shortE
format long scientific  % rustlab alias for longE
format short e      % spaced MATLAB form (= shortE); also short g, long e, …
format commas       % thousands separators (rustlab extension)
format hex          % IEEE-754 hex bits
format default      % restore short
format              % reset to short (MATLAB)
format('shortE')    % function form
```
Example:
```
format shortE
pi                  % → 3.1416e+00
format shortG
x = [25, 56.31156, 255.52675, 9876899999]
                    % → 25  56.312  255.53  9.8769e+09
format commas
x = 1234567         % → x = 1,234,567
format              % back to short
```

Mode names are case-insensitive. In E modes each matrix/vector element is
formatted independently (no shared scale factor). The session starts in
`short`, unless `[display] format` is set in the user rc file (see
[User settings (`~/.rustlabrc`)](#user-settings-rustlabrc) below). An
in-script or REPL `format` command always wins over the rc.

### Negative zero

IEEE doubles have a `-0`. rustlab stores it and computes with it, as MATLAB does: `1 / -0` is `-Inf`, `x = -0; 1 / x` is `-Inf`, and `-0 == 0` is true.

How it prints depends on the formatter. Value display follows MATLAB's command-window display, which never shows the sign of a zero. printf-style formats follow C, as MATLAB's do.

| Output | `-0` prints as | MATLAB |
|---|---|---|
| Auto-display `x = -0`, `disp(-0)`, `print(-0)` | `0` | `x = 0`, `0` |
| Vector / matrix / tensor3 cell, sparse entry | `0.000000` | `0` |
| Complex part: `conj(1 + 0j)` (imag `-0`), `-(0 - 1j)` (real `-0`) | `1+0j`, `0+1j` | no `-0` shown |
| Struct field, table cell, REPL `whos` preview, notebook output, `${x}` interpolation | `0` | `0` |
| `format long`, `format commas` | `0.000000000000000`, `0` | `0` |
| `format shortE` / `longE` | `0.0000e+00`, `0.000000000000000e+00` | same |
| `format hex` | `8000000000000000` (the stored bits) | `8000000000000000` |
| `sprintf` / `fprintf` `%g`, `%f`, `%e`; `${x:%g}` | `-0`, `-0.000000`, `-0.000000e+00` | same (C conversion) |
| `sprintf` / `fprintf` `%d`, `%i`, `%u` | `0` | not confirmed |
| Plot tick and colorbar labels (SVG, PNG, PDF, GIF, terminal, viewer) | `0.0` / `0` | `0` |

Only an exact zero loses its sign in value display. A tiny negative number is not zero: `[-1e-17, 1]` prints `-0.000000  1.000000`, as MATLAB prints `-0.0000`.

Plot labels go further: any tick or colorbar value that rounds to zero at the label's precision reads `0`. Tick positions are computed by repeated addition, so the zero tick of a `-0.3 … 0.3` axis is about `-2.8e-17`, which used to print `-0.0`. The terminal axis labels its midpoint `0` when it is within `1e-12` of the axis span. Plotly (HTML output) already labels such ticks `0`.

To print an unsigned zero with `sprintf`, add zero first: `sprintf("%g", x + 0)`.

### User settings (`~/.rustlabrc`)
Optional **declarative TOML** file for user-global defaults. It is **not**
an executable startup script — rustlab never runs code from it.

Load order (first existing file wins):

1. `$XDG_CONFIG_HOME/rustlab/config.toml` (XDG home defaults to `~/.config`)
2. `~/.rustlabrc`
3. Built-in defaults (a missing file is not an error)

v1 is user-global only. There is no project `.rustlab/config.toml` yet.
Do not confuse this file with `~/.rustlab_history` (REPL command history)
or `.rustlab/cache.db` (per-project function cache; created only
after `[cache] enabled = true` or a `--cache` flag — see
[Persistent Function Cache](#persistent-function-cache)).

**Precedence** (high → low): explicit CLI flags → in-script / REPL
commands → user rc → built-in defaults.

Unknown keys warn once on stderr and are ignored. Invalid values abort
startup with the file path and key, except `[notebook] code`: an
unrecognised value warns once and falls back to open.

**Minimal** — a missing file is fine (built-in defaults apply). Smallest
useful `~/.rustlabrc`:

```toml
# missing file = defaults; this just sets plot / notebook theme
[plot]
theme = "dark"            # mocha | macchiato | frappe | latte (aliases: dark, light)
[notebook]
theme = "dark"
code = "open"             # open | collapsed
```

**Typical** — display format plus plot and notebook defaults:

```toml
[display]
format = "commas"         # short | long | hex | commas

[plot]
theme = "dark"            # mocha | macchiato | frappe | latte (aliases: dark, light)
default_axis = "xy"       # ij | xy   (same as set_default_axis)

[notebook]
theme = "light"           # rustlab-notebook -t default
code = "open"             # open | collapsed (source disclosure)
```

Full annotated template (every v1 key, with comments):
[`docs/rustlabrc.example.toml`](rustlabrc.example.toml).
In the REPL, `help rustlabrc` prints the same summary.

### Underscore digit separators
Underscores can be used inside numeric literals for readability. They are stripped during parsing and have no effect on the value. Works like Rust, Python, and C++14.
```
x = 1_000_000           % → 1000000
fs = 48_000              % → 48000
y = 3.141_592_653        % → 3.141592653
z = 1_234.567_89         % → 1234.56789
v = [1_000, 2_000]       % works in vectors
```

### Range operator: `start:stop` / `start:step:stop`
```
1:5          # [1, 2, 3, 4, 5]
0:0.5:2      # [0.0, 0.5, 1.0, 1.5, 2.0]
10:-1:1      # [10, 9, 8, ..., 1]
```

### Indexing (1-based): `v(i)` / `v(start:stop)`
```
v(1)       # first element
v(end)     # last element
v(2:4)     # elements 2, 3, 4
```
On a matrix, a single index is linear and column-major, and `end` is the element count (`numel`), on both read and write and on a chained index `(M)(end)`. Two indexes bind `end` per axis: `M(end, end)` is the last row and last column. `ind2sub(size(M), k)` and `sub2ind(size(M), i, j)` convert between that linear index and subscripts.

**Result orientation (MATLAB).** These reads return an `N×1` column:
- `x(:)` of any vector, matrix, `Tensor3`, or logical array (column-major order);
- a non-scalar subscript into an `N×1` column (`c(2:3)`, `c(c > 0)`), and an `N×1` subscript into a matrix;
- `M(rows, k)` that selects one column and more than one row (`D(2:end, 61)`, `M(:, k)`; a sparse `S(:, k)` is a dense column);
- `T(:, j, k)` on a `Tensor3`.

A single row `M(k, :)`, a subscript into a row vector (`v(2:4)`, `v(mask)`), and a single element are unchanged (row / scalar). So `L * V(:)` is the operator applied to the flattened field, with no transpose; the old `L * V(:)'` conjugated a complex `V`. A column paired with a same-length vector is still element-wise (`M(:, 1) + v` has length `n`). `for` does not iterate over a column; loop over `c.'`. `arrayfun` and `parmap` accept a column input and read a column return as one vector result.
```
M = [1, 2; 3, 4; 5, 6];
size(M(:, 1))       # → [3, 1]
size(M(2, :))       # → [1, 2]
size(M(:))          # → [6, 1]
u = [fliplr(D(2:end, 61)'), D(:, 1)'];   # unfold a cut into one row
```

### Indexed assignment: `v(i) = val` / `M(r,c) = val`
Assign to a specific position. Vectors are auto-created and grown as needed.
```
v(3) = 99         # create or update element 3
M(2, 1) = 0.5    # update matrix element (row 2, col 1)
M(end, end) = 9  # corner; `end` is per axis on a two-index write
M(end, :) = row  # last row
```
Inside a loop:
```
for i = 1:5
  x(i) = i ^ 2
end
# x is now [1, 4, 9, 16, 25]
```

### Chained call-and-index: `f(args)(i)`
Index the return value of a function call without a temporary variable.
```
v = linspace(0, 1, 10)(3)   # third element of the range
loss = gd_step(w, b, x, y)(3)
```

### `for` loop
Iterate over a range or vector.
```
for VAR = start:stop
  body
end

for VAR = start:step:stop
  body
end

for VAR = some_vector
  body
end
```
Example:
```
s = 0
for i = 1:10
  s = s + i
end
# s = 55

for i = 1:n
  result(i) = my_fn(data(i))
end
```
- The loop variable remains in scope after `end`.
- Use `for i = n:-1:1` to iterate in reverse.

### `while` loop
Repeat a block while a condition is truthy. The condition is re-evaluated at the top of each iteration.
```
while cond
  body
end
```
The condition can be a `Bool`, a `Scalar` (non-zero = true), or a `Complex` (non-zero real or imaginary part = true).

**Examples:**
```
# count down to zero
n = 5
while n > 0
  print(n)
  n = n - 1
end

# infinite loop (typical for streaming pipelines — exits via audio EOF)
while true
  frame = audio_read(src)
  audio_write(dst, frame)
end
```
- Use `while true` for event loops or streaming pipelines. The loop exits when `audio_read` encounters EOF, which is propagated as a clean exit (exit code 0) by `rustlab run`.
- `true` and `false` are pre-defined Boolean constants.

#### No `break` or `continue` — by design

Rustlab deliberately omits `break` and `continue`. Both keywords are rejected as unstructured control flow; the structured form is to lift the exit condition into the `while` header.

For "find the first index where some condition holds":
```
i = 2;
N = length(w);
i_cross = 0;
while i <= N && i_cross == 0
    if real(mag(i-1)) >= 0 && real(mag(i)) < 0
        i_cross = i;
    end
    i = i + 1;
end
```
This stops at the crossing (same early-exit benefit `break` would give) and keeps the exit condition in the loop header where loop invariants belong, instead of buried mid-body.

For "skip iterations matching some predicate," invert the condition:
```
for i = 1:N
    if mod(i,2) ~= 0
        do_thing(i);
    end
end
```
`continue` would save one indent level and nothing else.

See `dev/requests/break-continue.md` for the full rejection rationale.

### `if` / `elseif` / `else`
Conditional branching with optional chained conditions.
```
if cond
  body
elseif cond2
  body2
else
  default_body
end
```
Single-line form using comma as separator:
```
if x > 5, x = 99; end
if income > b2, tax = tax + (income - b2) * r3; income = b2; end
```
The condition can be a `Bool` or `Scalar` (0 = false, nonzero = true).

### `switch` / `case` / `otherwise`
Match a value against one or more cases.
```
switch quarter
    case 1
        multiplier = 4.0
    case 2
        multiplier = 2.4
    otherwise
        error('Invalid quarter')
end
```
Executes the first matching case. Falls through to `otherwise` if no case matches.

### `error(msg)`
Halt script execution with an error message.
```
error('Invalid input')
```

### `sleep(seconds)`
Pause execution for the given duration in seconds. Accepts a non-negative scalar; fractional seconds are supported. Useful for pacing real-time control loops and animations.
```
sleep(0.01)    # pause for 10 ms
sleep(1.5)     # pause for 1.5 seconds
```

### `tic` / `toc`
Wall-clock stopwatch. `tic` starts (or restarts) the timer; `toc` returns the elapsed seconds since the last `tic` as a scalar, without clearing the stopwatch — call it repeatedly for split times. `toc` before any `tic` is a runtime error. Both work bare or with parentheses.
```
tic
heavy_computation();
t = toc;                    # elapsed seconds, echo suppressed
print("elapsed: ", t)

tic; step_a(); ta = toc;    # restart per phase
tic; step_b(); tb = toc;
```
The stopwatch is per thread — a `tic` inside a parallel worker times that worker only. For per-function call statistics, see `profile()`. Both names are on the cache-purity denylist, so a cached user function that calls `tic`/`toc` is automatically excluded from result caching.

### `clear`
Remove all user-defined variables and functions from the workspace. Built-in constants (`j`, `pi`, `e`, etc.) are preserved. No parentheses needed.
```
clear
```

### `clf`
Clear the current figure — resets all subplot series, titles, and labels. No parentheses needed.
```
clf
```

Typical usage at the top of a script:
```
clear; clf;
```

### `run` (script include)
Execute another `.rlab` file, merging its variables and function definitions into the current scope. Works in both the REPL and inside scripts.
```
run helper_functions.rlab
result = my_helper(42)
```

### Line continuation: `...`
Continue a long expression on the next line.
```
y = a + b + ...
    c + d
```
Everything after `...` on the line is ignored (treated as a comment).

### Element-wise operators: `.* ./ .\ .^`
```
a .* b     # element-wise multiply
a ./ b     # element-wise divide
a .\ b     # element-wise divide with the arguments swapped (b ./ a)
a .^ 2     # element-wise square
```
`A .\ B` uses the same broadcasting and the same real-storage kernel as `B ./ A`. It does not form a reciprocal.

### Matrix power: `^`
Bare `^` on a **square matrix** is MATLAB `mpower`, not element-wise power
(since 0.3.111). Use `.^` when each entry should be raised independently.
```
A = [1, 2; 3, 4];
A^2          # A*A  →  [7, 10; 15, 22]
A.^2         # element-wise → [1, 4; 9, 16]
A^0          # identity
A^(-1)       # inv(A); errors if singular
S = [4, 0; 0, 9]; S^0.5   # via eig → [2, 0; 0, 3]
2^[0, 1; 1, 0]            # scalar^matrix via eig
```
- Integer exponents use exponentiation by squaring.
- Non-integer scalar exponents and scalar^matrix use `V * f(D) * inv(V)`.
  A defective matrix that makes `V` singular is an error (Schur form is not
  implemented yet).
- A non-square matrix with `^` is an error — use `.^`.
- Scalar^scalar and vector cases stay element-wise (unchanged).

### Left and right division: `\` and `/`
`\` and `/` share precedence with `*` and associate left to right.
```
x = A \ b      # solve A*x = b; a vector on the right is a column; x is n×1 (dense or sparse A)
X = B / A      # solve X*A = B
M / 2          # element-wise scale (scalar denominator)
2 / M          # right division: solve X*M = 2
```
A scalar numerator on the left of `/` is right division. A scalar denominator stays element-wise. Two vectors with `/` are an error; use `./`. See `mldivide` and `mrdivide` under Linear Algebra.

### Concatenation: `[a, b, c]`
```
c = [1:4, 5:8]   # [1, 2, 3, 4, 5, 6, 7, 8]
```

### Conjugate transpose: `v'`
```
col = row'
```

### Comments: `#`
```
# This is a comment
x = 1.0   # inline comment
```

### Compound assignment: `+=`, `-=`, `*=`, `/=`
Shorthand for updating a variable in place.
```
x = 10
x += 5    # x is now 15
x -= 3    # x is now 12
x *= 2    # x is now 24
x /= 4   # x is now 6
```

### Anonymous functions: `@(x) expr`
```
gain = 0.5
attenuate = @(x) x * gain
attenuate(10)    # 5
gain = 99
attenuate(10)    # still 5 — gain was copied when the lambda was created
```
The lambda stores the names its body actually mentions, and the values
those names have at the moment the lambda is created. A later
assignment to one of those names does not change the lambda. A variable
the body never mentions — including a large matrix sitting in the
workspace — is not copied into the lambda. A nested lambda
(`@(g) @(x) x + g + a`) keeps the names the inner body will need.

`v(end)` inside a lambda is the last element at the call. `end` is not
one of the stored names. `feval("sq", x)` stores `sq` when that
variable exists. `feval` of a name computed at the call
(`feval(name, x)`), and a handle whose target is `feval`, stores the
whole workspace, because that name is not written in the lambda.
A stored array is not copied: the lambda shares it with the workspace,
and a later write to either one copies it first (copy-on-write), so the
lambda keeps the value it captured.

`@sin` is the builtin `sin`, even when a variable named `sin` exists.
`sin = [1, 2, 3]; h = @sin; h(0)` is `0`, not an index into that
vector. A handle to a user function ignores a variable of the same
name too. `@f` while `f` holds a lambda copies that lambda, so later
changes to `f` do not change the handle.

`disp` of a lambda prints `@(x, y) <expr>`. Lambdas are not written
into the persistent function cache.

### Suppress output: `;`
```
h = fir_lowpass(64, 1000.0, 44100.0, "hann");   # no output printed
```

---

## Structs

Structs are key-value containers with named fields, useful for grouping related data.

### `struct("field1", val1, "field2", val2, ...)`
Create a struct from field-value pairs. Requires an even number of arguments.
```
s = struct("x", 1, "y", 2, "name", "origin")
s.x      # → 1
s.name   # → "origin"
```

### Field access and assignment: `s.field` / `s.field = val`
Access or set a field. Setting a field on an undefined variable auto-creates a struct.
```
s.z = 3           # add new field
s.x = 10          # update existing field
pt.x = 1; pt.y = 2   # auto-creates struct pt
```

### `isstruct(x)`
Returns `true` if `x` is a struct, `false` otherwise.
```
isstruct(s)     # → true
isstruct(42)    # → false
```

### `fieldnames(s)`
Prints all field names of a struct (sorted alphabetically). Returns `None`.
```
fieldnames(s)   # prints: name, x, y, z
```

### `isfield(s, "name")`
Returns `true` if the struct has the named field.
```
isfield(s, "x")     # → true
isfield(s, "w")     # → false
```

### `rmfield(s, "name")`
Returns a new struct with the named field removed. Errors if the field does not exist.
```
s2 = rmfield(s, "z")
```

---

## Logical arrays

An array comparison is a logical array. A scalar comparison stays the bool `true` or `false`. Both answer `islogical`. `class` is `"bool"` for the scalar and `"logical"` for the array. A numeric 0/1 array is not logical.

`!=` is not-equal. `~=` is not a token. `!` is element-wise not (what MATLAB writes as `~`). There is no `&` or `|` token: `and`, `or`, and `xor` are element-wise, and `&&` / `||` stay scalar and short-circuit. A 1-element logical is truthy in `if`, `while`, `&&`, and `||`. A wider logical is an error there — reduce it with `any` or `all`.

Arithmetic promotes a logical to double 0/1, and so does `double`. `double(L)` has the shape of `L`: a `1×n` logical is a `1×n` matrix, the same as `double` of a `1×n` double, and a `1×1` logical is a scalar. In arithmetic with a 1-D vector, a logical row is a vector, so `x .* (x > 0)` stays a vector when `x` is one.

Every numeric builtin takes a logical array or a bool as its 0/1 doubles, as MATLAB does: `mean(m < 0)`, `median`, `std`, `var`, `prod`, `cumsum`, `abs`, `sqrt`, `round`, `norm`, `diff`, `trapz`, `kron`, `dot`, `mod`, `mean(true)`, and the plots (`heatmap(m < 0)`, `imagesc`, `plot`, `surf`, `contour`, …) all work. The result is a double. `sum` counts trues. Shape functions keep the logical class: `reshape(L, m, n)`, `repmat`, `fliplr`, `squeeze`, `transpose`, `diag`, `sort`, `cat` / `horzcat` / `vertcat` of logicals, and `min` / `max` of logicals (with `[m, i] = max(L)`, `i` stays numeric). Mixing a logical with a double (`max(L, 0.5)`, `[L, m]`, `cat(1, L, m)`) gives a double. There is no rank-3 logical, so `cat(3, L, L)` and a 3-D `reshape` give 0/1 doubles. `any` / `all` of a matrix reduce down each column to a logical row. `true + 1` is `2`. `sum` of a logical counts the trues, so older `sum(mask)` scripts keep their number. A logical prints as `1` and `0` with a shape header (`[1×N logical]` for a row), not as `1.000000`.

Storage is one byte per element (`0` or `1`), row-major. A release scan of 1,000,000 flags (about one third set), best of five, counted trues in 364 µs on bytes and 92 µs on a packed bit vector, and listed the true positions in 1.10 ms and 695 µs. The byte form stays: each `get` is one load, and that is how MATLAB stores `logical`.

### `logical(x)`
Convert to logical. A scalar (including `bool`) stays `bool`. An array becomes a logical array of the same shape. Exact `0` and `-0` are false. Every other real, including `NaN`, is true. A nonzero imaginary part is an error.

```
logical(0)            % false
logical(-0)           % false
logical(0.5)          % true
logical(NaN)          % true
logical([0, 2, NaN])  % 1×3 logical
```

### `islogical(x)`
True for a scalar bool and for a logical array. False for a numeric 0/1 array.

```
islogical(1 == 1)         % true
islogical([1, 2] > 0)     % true
islogical([1, 0])         % false
class(true)               % "bool"
class([true, false])      % "logical"
isa([true, false], "logical")  % true
isa([true, false], "bool")     % false
```

### `true(m, n)` / `false(m, n)`
When `true` and `false` still hold the built-in constants, a call builds a logical array. `true()` is the scalar. `true(n)` is `n×n`, the same shape rule as `zeros(n)`. `true(m, n)` is `m×n`. A shadowed name is not intercepted.

```
true(2, 3)     % 2×3 logical, every element true
false(1, 4)    % 1×4 logical, every element false
```

### Comparisons
`==`, `!=`, `<`, `>`, `<=`, `>=` on two arrays (or an array and a scalar) return a logical array. Real parts are compared. `NaN == x` is false and `NaN != x` is true. A length-1 array comparison is still a logical array, not a scalar bool.

The pairs are the same ones `+` and `.*` use.

- A scalar compares with every element.
- An `n×1` column and a length-`n` vector compare element by element. The result is a `1×n` logical, the same length as `v .* v`. `v = 1:3; v' == v` is that row, not a `3×3` table.
- Two matrices repeat a dimension of length 1. `c = [1; 2; 3]; r = ones(1, 3); c == r` is `3×3`, the same shape as `c .* r`.
- Two vectors have to be the same length. A length-1 vector does not stretch across another vector. It does stretch across a matrix, as `.*` does.
- A shape that cannot pair is an error (`comparison length mismatch` for two rows, `comparison shape mismatch` otherwise).

```
[1, 2, 3] == [1, 0, 3]    % logical 1 0 1
[1, 2, 3] > 2             % logical 0 0 1
1 == 1                    % true  (bool)
v = 1:3; v' == v          % 1×3 logical, same pairs as v' .* v
c = [1; 2; 3]; c == ones(1, 3)   % 3×3 logical, same shape as c .* ones(1, 3)
```

### `and(a, b)` / `or(a, b)` / `xor(a, b)`
Element-wise logical operations. Shapes must match, or one side may be a scalar (including a scalar bool). Two scalars return `bool`. Arrays return a logical array.

```
and([true, false, true], [false, false, true])   % 0 0 1
or([true, false], false)                          % 1 0
xor([true, false, true], [true, true, false])     % 0 1 1
![true, false]                                    % 0 1
!0                                                % true
```

### Mask indexing
`A(mask)` keeps the elements where `mask` is true, in column-major order. The logical must have the same number of elements as `A`, except a one-element logical, which is a scalar subscript: `true` selects the first element and `false` selects nothing. A scalar `true` / `false` is that same subscript (`A(true)`, `A(mask(k))`). Any other short logical is an error. It is not a list of positions. Along one dimension, `M(rowMask, :)` needs a logical vector whose length is that dimension, or a one-element logical. A numeric 0/1 mask of the same length still works.

```
v = [10, 20, 30, 40]
v(v > 20)            % 30 40
v(true)              % 10, the first element
v(false)             % empty
M = [1, 2; 3, 4]
M(M > 2)             % 3 and 4, column-major
```

`find(mask)` returns those positions as 1-based indices. `[I, J] = find(M)` on a logical matrix returns row and column. A vector-like logical with two outputs is `[I, V]` and `V` is a logical row of trues.

### `any` / `all` on a logical
A logical vector, a one-row logical, or a one-column logical reduces to one bool. A wider logical matrix is an error, the same rule as a numeric matrix. `all` of an empty logical is true. `any` of an empty logical is false.

Concatenating only logicals and bools stays logical (`[true, false, true]`). Mixing in a number promotes that row to double 0/1. `L'` transposes a logical and does not conjugate. Indexing one element of a logical stays a 1×1 logical (`L(1)`, `L(end)`, `L(end, end)`). `class` is `"logical"`, not `"bool"`. `double(L(1))` is `1` or `0`.

---

## Tables

A table is a list of named columns that all have the same number of rows. Columns may differ in type: a numeric vector, a string or string array, or a logical value. `class(T)` is `"table"`.

### `table(a, b, ...)` / `table(..., "VariableNames", names)`
Build a table. A bare variable names its column. Any other expression is named `Var1`, `Var2`, … in order. `"VariableNames"` (any capitalization, and it must be a string *literal*) followed by a string or a string array replaces those names. A computed string is data, not the option.

```
x = [1; 2; 3]
name = {"a", "b", "c"}
T = table(x, name)
U = table(x, name, "VariableNames", {"level", "label"})
```

A matrix becomes one numeric column per matrix column. A multi-column matrix named `A` is `A1`, `A2`, …. A single-column matrix keeps its name. A rustlab vector (`[1, 2, 3]`, one row) is **one** column — it is not split the way a MATLAB 1×N matrix is. A string array is one text column, not one column per string.

A scalar `true` or `false` is a logical column of height 1. A logical vector is one logical column. A wider logical matrix is one logical column per matrix column. A numeric vector of zeros and ones stays numeric.

Every column must have the same length. Names must be a letter followed by letters, digits, or `_`. `Properties` is reserved. Duplicate names are an error.

`feval("table", ...)` sees values, not names, so those columns are `VarN` unless `"VariableNames"` is passed.

### `T.var` / `T.var = value`
`T.var` returns the column: a numeric vector (even when it has one row), a string array, a scalar `true` / `false` for a one-row logical column, or a logical array when the column is longer.

`T.var = value` replaces that column or appends a new one. The new column's length must equal `height(T)`. A table with no columns yet takes the new length. A multi-column matrix is an error (it is not split). A scalar is a one-row column; it is not broadcast down the table.

```
T.extra = [10; 20; 30]
T.extra          % the vector 10, 20, 30
```

### `T.Properties.VariableNames`
`T.Properties` is a struct. Its only field is `VariableNames`, a string array of the column names in order. Assigning to `T.Properties` is an error. Rename columns by passing `"VariableNames"` to `table`.

```
names = T.Properties.VariableNames
names(1)          % first column name
```

`T.Properties.VariableNames(1)` indexes the string array directly, and `T.a(2)` indexes column `a`: `obj.name(args)` indexes when `obj` is a struct or table that has `name`, and is a call `name(obj, args)` otherwise.

### `T(rows, vars)`
Two subscripts, both required. The result is a table.

- Rows: `:`, a scalar, a numeric vector, or a logical or 0/1 mask whose length is `height(T)`.
- Variables: `:`, numeric indices, a variable name, a string array of names, or a logical or 0/1 mask whose length is `width(T)`.

`end` is the height on the row side and the width on the variable side. Selecting the same variable twice is an error. An empty variable selection is an error. `T(rows)` with one subscript is an error — write `T(rows, :)`.

```
T(2, :)            % one-row table, every column
T(end, "x")        % last row, column x
T([1, 0, 1], :)    % rows where the mask is 1
```

`T(rows, vars) = ...` is not supported. Assign a whole column with `T.name = value`.

### `T{rows, vars}`
Same two subscripts, and exactly one variable. The result is the cells, not a table.

- One numeric row → scalar (or complex). Several → vector.
- One text row → string. Several → string array.
- One logical row → `true` / `false`. Several → a logical row.

```
T{2, "x"}          % the number in row 2
T{:, "name"}       % the whole text column
```

Selecting more than one variable is an error. In MATLAB that is a comma-separated list; rustlab has no place to put it. Use `T(rows, vars)` for a sub-table. `{}` on anything other than a table is an error.

### `height(x)` / `width(x)` / `size(T)`
`height` is `size(x, 1)` and `width` is `size(x, 2)`, for a table and for the same shapes `size` already accepts. A vector's size is `1 × length`, so `height(v)` is 1 and `width(v)` is `length(v)`.

`size(T)` is `[height, width]`. `size(T, 1)` and `size(T, 2)` are those two numbers. `ndims(T)` is 2. `numel(T)` is `height * width`. `length(T)` is `max(height, width)`.

### `head(T)` / `head(T, n)` / `tail(T)` / `tail(T, n)`
The first or last rows, as a table. `n` defaults to 8. `n` larger than the height returns the whole table. `n = 0` returns a table with the same names and no rows. Both functions accept only a table.

### Display
The REPL prints an aligned text table (numeric columns right-aligned). In a notebook HTML page the same value is also a `<table class="rl-table">` colored with the notebook theme (`--rl-*` tokens). No extra stylesheet and no CDN. LaTeX, Markdown, and JSON keep the text table.

### Not included
Row names. Writing `T.Properties` or renaming through assignment. `T(rows, vars) =`. A multi-column `T{rows, vars}`. Timetables. `join` / `innerjoin` / `stack` / `unstack`. `sortrows`. `summary`. `addvars` / `removevars` / `movevars` / `renamevars` / `splitvars` / `mergevars`. Nested tables. `istable` (`class(T)` is `"table"`). Categorical, datetime, units, or descriptions. `table2array`. One-subscript `T(rows)`. CSV file I/O is available: see `readtable` / `writetable` under Import / Export.

---

## Cell Arrays (String Arrays)

String arrays hold ordered collections of strings and are created with brace syntax.

### `{"a", "b", "c"}`
String array literal. All elements must be strings (single- or double-quoted). Creates a `StringArray` value.
```
labels = {"Jan", "Feb", "Mar"}
colors = {'red', 'green', 'blue'}
```

### Indexing: `sa(i)` / `sa(2:4)` / `sa(:)`
1-based indexing into string arrays. Scalar index returns a string; slice or `:` returns a new string array. `end` is supported.
```
labels = {"a", "b", "c", "d"}
labels(2)         # → "b"
labels(end)       # → "d"
labels(1:3)       # → {"a", "b", "c"}
```

### `iscell(x)`
Returns `true` if `x` is a string array, `false` otherwise.
```
labels = {"a", "b"}
iscell(labels)    # → true
iscell([1, 2])    # → false
```

### `length(sa)` / `numel(sa)` / `size(sa)`
Standard size functions work on string arrays:
- `length(sa)` — number of elements
- `numel(sa)` — same as `length`
- `size(sa)` — returns `[1, n]`

### Categorical bar charts: `bar(labels, y)` / `bar(labels, y, title)`
When the first argument to `bar` is a string array, it becomes the x-axis category labels:
```
bar({"Jan", "Feb", "Mar"}, [10, 20, 30])
bar({"A", "B", "C"}, [5, 8, 3], "Results")
```
Categorical labels appear on the x-axis in terminal, HTML (Plotly), and file (PNG/SVG) output.

---

## Higher-Order Functions

### `arrayfun(f, v)`
Apply a callable (lambda, function handle, or user function) to each element of a vector. Returns a vector if all results are scalar, or a matrix if all results are vectors of equal length.
```
arrayfun(@(x) x^2, 1:5)          # → [1, 4, 9, 16, 25]
arrayfun(@abs, [-3, 4, -5])      # → [3, 4, 5]
```

### `parmap(f, xs)`
Parallel `arrayfun`. `f` is a lambda or a function handle; `xs` is a vector or a colon range. Scalar results pack into a vector. Equal-length vector results pack into a matrix with one row per call. Equal-shape matrix results pack into a rank-3 tensor, page `k` at `result(:, :, k)`.

Workers do not inherit the caller's variables (a lambda still sees the names it captured). They do inherit the caller's path jail and plot context for the duration of the task. `save`, `load`, `run`, `whos`, `sparameters("file.s2p")`, `cache enable`, and `cache add file` succeed or fail inside `parmap` the same way they do outside it. Plotting, `fprintf`, `savefig`, `saveanim`, and `seed` / `rng` are rejected with `parmap: cannot … from a parallel lambda`.

```
seed(1);
y = parmap(@(k) k * k, 1:4)   # → [1, 4, 9, 16]
```

### `parmap(f, xs, "sum")` / `parsum(f, xs)`
The sum of `f(x)` over `xs`, computed in parallel. The two spellings do the same thing. Results are added while the workers run, so the `B` per-call results are never packed into a `B × n` matrix. Every call must return the same shape, and the result has that shape: a scalar, a complex scalar, a vector, an `m×n` matrix (an `n×1` column stays a column), or a rank-3 tensor. A bool counts as 0 or 1. A shape mismatch is an error that names both trials and both shapes (`parsum: trial 2 returned vector of length 3 but trial 1 returned vector of length 2; all trials must return the same shape`). Any other return type is an error. An empty `xs` returns `0`. Any third argument to `parmap` other than `"sum"` is an error.

The addition order is fixed: a binary tree over the trial indices, `S(lo, hi) = S(lo, mid) + S(mid, hi)` with `mid = lo + ceil((hi - lo)/2)`, earlier trials on the left, one trial per leaf. For 8 trials that is `((r1 + r2) + (r3 + r4)) + ((r5 + r6) + (r7 + r8))`; for 5 it is `((r1 + r2) + r3) + (r4 + r5)`. The tree depends only on the number of trials, so the result is bit-identical across runs, thread counts, and the order in which workers finish. Because the order differs from `sum(parmap(f, xs))`, the last digits can differ from it; integer-valued results agree exactly.

Seeds, the pure-lambda denylist, the path jail, and the plot context are the same as `parmap(f, xs)`: `seed(N); parsum(...)` draws the same per-trial numbers as `seed(N); parmap(...)`. If several trials fail, the error of the earliest is reported.

```
parsum(@(k) k^2, 1:10)                 # → 385
g = parmap(@(b) grad(W(b, :)), 1:8, "sum") / 8;   # mean gradient over a batch
```

### `nproc()`

Number of logical CPUs, the same count the rayon pool and `parmap` use. On Linux this respects a cgroup CPU quota. On macOS it is the total core count.

```
nproc()
```

### `feval("name", args...)`
Call a function by string name. Useful for dynamic dispatch.
```
feval("sin", pi/2)    # → 1.0
feval("fir_lowpass", 32, 1000.0, 44100.0, "hann")
```

### `rk4(f, y0, t)`
Fixed-step 4th-order Runge-Kutta ODE integrator. Solves `dy/dt = f(t, y)` from `t(1)` to `t(end)`.
The RHS calling convention and `nt×n` output layout match `ode45` (breaking change in 0.3.121:
previously `f(x, t)` with an `n×nt` result).

| Argument | Type | Description |
|---|---|---|
| `f` | callable | Dynamics function `f(t, y)` → ydot; accepts lambda, handle, or user function |
| `y0` | scalar or vector | Initial state |
| `t` | vector | Time points (at least 2); step size = `t(i+1) - t(i)` |

Returns a length-`nt` vector for a 1-state system, otherwise an `nt × n` matrix where each **row** is the state at the corresponding time point (same layout as `ode45`).
```
# Scalar ODE: dy/dt = -y
Y = rk4(@(t, y) -y, 1.0, linspace(0, 5, 100))

# 2D system: harmonic oscillator
f = @(t, y) [y(2); -y(1)]
Y = rk4(f, [1; 0], linspace(0, 10, 200))   % size(Y) == [200, 2]
```

---

## Profiling

### `profile(fn1, fn2, ...)`
Enable call profiling for the named functions. Call with no arguments to track all functions. Function names can be bare identifiers or strings. The report prints to stderr when the script ends; `profile_report()` prints one earlier.
```
profile(fft, convolve)    # report only fft and convolve
profile()                 # report every call
```

Every call is recorded where it happens, including calls nested inside user functions and the callbacks of `arrayfun`. Each row has:

| Column | Meaning |
|---|---|
| Calls | Number of calls |
| Total (ms) | Inclusive time: the call and everything it called. A recursive function counts its outermost call only. |
| Self (ms) | Time in the call itself, excluding the profiled calls it made |
| Avg (µs) | Total ÷ Calls |
| In / Out (KB), Mbit/s | Bytes of numeric arguments and results as stored (8 per element of a real array, 16 per complex element), and their throughput. A function row counts its arguments and its return value. `[matmul]` and, with `--profile=ops`, each operator row and `[transpose]` count the operands and the result the same way. `[index]` and `[index-assign]` time the subscript and leave In/Out at 0 |

Rows in brackets are not functions:

- `[top-level]` — time outside any profiled call (top-level statements and loops). With it, the Self column adds up to the wall time since profiling started; that sum is the `TOTAL` row.
- `[matmul]` — matrix products `A * B`, always recorded, including `A' * B` where the transpose is read in place and not written out. In/Out are the stored bytes of the two operands and of the product, so Mbit/s is the throughput of that multiply.
- `[widen]` and `[promote]` — storage conversions, always recorded when they happen. An array of real numbers is stored as real numbers; `[widen]` counts the times an operation that only handles complex arrays had to build a complex copy of one, and `[promote]` the times a write of complex values (or an operation that only writes complex arrays) converted one in place. Calls, time in the Total column (that time is already inside the caller's Self time, so Self is 0), the real bytes read (In) and the complex bytes built (Out). Results are the same either way; these rows show where time goes to conversions.
- With `rustlab run --profile=ops` only: one row per operator (`[+]`, `[-]`, `[*]`, `[.*]`, `[./]`, `[.\]`, `[^]`, comparisons, …), `[transpose]`, `[index]` (reading `v(i)`, `M(i, j)`) and `[index-assign]` (writing them). An operator row covers the operation itself, not the evaluation of its operands, and its In/Out are the stored bytes of those operands and of the result. `[index]` and `[index-assign]` leave In/Out at 0. A product with a transposed matrix operand (`A' * B`, `X * W'`) has no `[transpose]` row: the multiply reads the operand transposed in place, and the time is in `[matmul]`.

Calls made inside `parmap` appear as `parmap:<name>` rows (for example `parmap:[matmul]`). They are CPU time summed over the worker threads, so they can exceed wall time and `TOTAL` leaves them out; the `parmap` row is the call's wall time.

With a name list, only those rows are reported and there is no `[top-level]` row. Self times still exclude every call made from the function, listed or not.

### `profile_report()`
Print the profiling table to stderr now and start a fresh one. The table described under `profile` above is printed automatically at script exit, so this is for mid-script snapshots.
```
profile(fft, convolve)
# ... run workload ...
profile_report()
```

From the command line, `rustlab run --profile script.rlab` profiles everything without editing the script, and `rustlab run --profile=ops script.rlab` adds the operator and indexing rows.

---

## Controls Toolbox — Advanced

These functions complement the core control systems toolbox (tf, ss, bode, step, etc.) with advanced analysis and design tools.

### `lyap(A, Q)`
Solve the continuous Lyapunov equation `A*X + X*A' + Q = 0` for X.
```
A = [0, 1; -2, -3]
Q = eye(2)
X = lyap(A, Q)
```
- `A` and `Q` must be square matrices of the same size.
- Uses the Kronecker product / vectorization approach.

### `gram(A, B, type)`
Controllability or observability Gramian.
```
Wc = gram(A, B, "c")   # controllability Gramian
Wo = gram(A, C, "o")    # observability Gramian
```
- `type` must be `"c"` (controllability) or `"o"` (observability).
- Solves the corresponding Lyapunov equation internally.

### `care(A, B, Q, R)`
Solve the Continuous Algebraic Riccati Equation: `A'P + PA - PBR⁻¹B'P + Q = 0`.
```
P = care(A, B, Q, R)
```
- Returns the stabilizing solution P.
- Used internally by `lqr`.

### `dare(A, B, Q, R)`
Solve the Discrete Algebraic Riccati Equation: `P = A'PA - A'PB(R + B'PB)⁻¹B'PA + Q`.
```
P = dare(A, B, Q, R)
```
- Symplectic eigendecomposition when `A` is invertible; value iteration otherwise
  (shared with `dlqr`).

### `place(A, B, poles)`
Pole placement via Ackermann's formula (SISO systems only). Returns the state feedback gain vector K such that `eig(A - B*K)` matches the desired poles.
```
A = [0, 1; 0, 0]
B = [0; 1]
K = place(A, B, [-1, -2])
```
- `B` must be n×1 (single input).
- `poles` must have length n (one per state).

### `freqresp(A, B, C, D, w)`
Frequency response from state-space matrices at each frequency in `w` (rad/s). Computes `H(jω) = C(jωI − A)⁻¹B + D`.
```
w = logspace(-1, 2, 200)
H = freqresp(A, B, C, D, w)
```
- Returns a `p × length(w)` matrix of complex frequency response values (p = number of outputs).

---

## Streaming DSP

Real-time, frame-by-frame FIR filtering via stdin/stdout raw PCM. Rustlab acts as a pure stream processor — any byte source (microphone bridge, network socket, file) can feed it.

**Architecture:** `producer | rustlab run filter.rlab | consumer`

The streaming pipeline is stateless from the script's perspective: `state_init` allocates a history buffer, `filter_stream` advances it by one frame and returns the updated state, and `audio_read`/`audio_write` handle stdin/stdout I/O as raw f32 little-endian PCM.

### `state_init(n)`
Allocate a zero-filled overlap-save history buffer of length `n` (typically `length(h) - 1`).
```
h     = firpm(64, [0.0, 0.2, 0.3, 1.0], [1.0, 1.0, 0.0, 0.0])
state = state_init(length(h) - 1)
```
Returns a `FirState` handle (an `Arc<Mutex<Vec<C64>>>` internally). The same handle is returned by `filter_stream` after each frame — no heap allocation per frame.

### `filter_stream(frame, h, state)`
Filter one frame through FIR coefficients `h` using the overlap-save algorithm, using and updating the history in `state`.

| Argument | Type | Description |
|---|---|---|
| `frame` | Vector | Input frame (any length; typically the FRAME from `audio_read`) |
| `h` | Vector | FIR coefficients (M taps) |
| `state` | FirState | History buffer of length M−1 (from `state_init` or previous call) |

Returns a **Tuple** `[y, new_state]` where `y` is the filtered output frame and `new_state` is the updated `FirState` handle (same Arc pointer — no copy).

**How overlap-save works:**
1. Prepend M−1 history samples to the frame → extended buffer of length `len(x) + M - 1`
2. Direct-form convolution with `h` to produce `len(x)` output samples
3. Update history to the last M−1 samples of the input frame

Output at position `i` exactly equals `sum(h[k] * extended[i + M - 1 - k])` — identical to a full offline `convolve` on the concatenated input, frame boundaries are invisible.

```
h     = firpm(64, [0.0, 0.2, 0.3, 1.0], [1.0, 1.0, 0.0, 0.0])
state = state_init(length(h) - 1)
src   = audio_in(44100.0, 256)
dst   = audio_out(44100.0, 256)
while true
  frame = audio_read(src)
  [y, state] = filter_stream(frame, h, state)
  audio_write(dst, y)
end
```

**Correctness guarantee:** If you concatenate all input frames and run `convolve(full_input, h)`, the result matches the concatenation of all output frames to within numerical precision (tested to < 1e-9 in the test suite).

---

## Audio I/O

Raw PCM streaming over stdin / stdout. Each sample is a **32-bit IEEE 754 float, little-endian** (`f32 LE`). Audio is **mono** — use bridge programs (sox, ffmpeg, arecord/aplay) to convert from hardware to this format.

### `audio_in(sample_rate, frame_size)`
Create an `AudioIn` metadata descriptor. Does not open any file or device.

```
src = audio_in(44100.0, 256)
```

- `sample_rate` — Hz (informational; used for documentation and future extensions)
- `frame_size` — number of f32 samples per `audio_read` call

### `audio_out(sample_rate, frame_size)`
Create an `AudioOut` metadata descriptor. Does not open any file or device.

```
dst = audio_out(44100.0, 256)
```

### `audio_read(src)`
Read exactly one frame of `frame_size` f32 LE samples from stdin. Blocks until the full frame is available.

```
frame = audio_read(src)   # returns a complex Vector of length FRAME
```

- Returns a complex `Vector` (imaginary parts are 0.0).
- When stdin closes cleanly mid-frame (source finished), raises `AudioEof` which `rustlab run` maps to exit code 0, no error message. This is the normal "pipeline finished" signal.
- `audio_read` shares process stdin with `input` and `fgetl`. A script uses one of those readers, not both, on the same stream.

### `audio_write(dst, frame)`
Write one frame of complex samples to stdout as f32 LE. Flushes after every frame.

```
audio_write(dst, y)   # y is a complex Vector; real parts are written
```

- Only the real parts of `frame` are written. Imaginary parts are discarded (FIR output is always real for a real-coefficient filter and real input).
- Flushes stdout after each frame to minimize pipeline latency.

---

### Bridge programs

Rustlab has no audio hardware support by design. Use an external bridge to connect hardware:

| Platform | Capture | Playback |
|---|---|---|
| macOS | `sox -d -r 44100 -c 1 -b 32 -e float -t raw -` | `sox -r 44100 -c 1 -b 32 -e float -t raw - -d` |
| Linux | `arecord -r 44100 -c 1 -f FLOAT_LE -t raw` | `aplay -r 44100 -c 1 -f FLOAT_LE -t raw` |
| Any | `ffmpeg -f avfoundation -i :0 -f f32le -ar 44100 -ac 1 pipe:1` | `ffmpeg -f f32le -ar 44100 -ac 1 -i pipe:0 -f alsa default` |

**Full macOS pipeline:**
```sh
sox -d -r 44100 -c 1 -b 32 -e float -t raw - \
  | rustlab run filter.rlab \
  | sox -r 44100 -c 1 -b 32 -e float -t raw - -d
```

**TCP network DSP node (any platform):**
```sh
# Terminal 1: start rustlab as a server on two ports
nc -l 9999 | rustlab run filter.rlab | nc -l 9998

# Terminal 2: send audio in
cat /tmp/audio.raw | nc localhost 9999

# Terminal 3: receive filtered audio
nc localhost 9998 > /tmp/filtered.raw
```

See `examples/audio/` for ready-to-run scripts for macOS, Linux, WSL2, and TCP streaming, plus a hardware-free integration test (`test_filter.sh`).

---

## Live Plotting

`figure_live`, `plot_update`, `plot_labels`, `plot_limits`, `figure_draw`, `figure_close`, and `mag2db` provide real-time visualization that stays open across multiple draw calls — suitable for oscilloscopes, spectrum monitors, and animated simulations. When the `viewer` feature is enabled and `rustlab-viewer` is running, `figure_live()` automatically connects to the viewer for egui rendering with zoom/pan.

### `figure_live(rows, cols)`

```
fig = figure_live(rows, cols)
```

Opens the ratatui alternate screen in raw mode and initialises a `rows × cols` grid of subplot panels. Returns a `live_figure` handle. Errors with a runtime message if stdout is not a real terminal (e.g. in CI or when piped).

### `plot_update(fig, panel, y)` / `plot_update(fig, panel, x, y)`

```
plot_update(fig, panel, y)       # x-axis auto-generated (1, 2, ..., N)
plot_update(fig, panel, x, y)    # explicit x-axis
```

Replaces the data in the given 1-based panel without redrawing. Call `figure_draw` after updating all panels for a single atomic screen refresh per loop iteration — this avoids partial-state flicker.

### `plot_update_heatmap(fig, panel, matrix [, colormap [, vmin, vmax]])`

```
plot_update_heatmap(fig, panel, matrix)
plot_update_heatmap(fig, panel, matrix, colormap)
plot_update_heatmap(fig, panel, matrix, colormap, vmin, vmax)
```

The heatmap counterpart to `plot_update`. Replaces the heatmap on a 1-based live panel; rows are the vertical axis (low row at bottom under `axis("xy")`), cols are the horizontal axis. `colormap` defaults to `"viridis"`. When `vmin` and `vmax` are passed they pin the colour-normalisation range — useful for keeping a stable dB scale across frames.

Drives both the ratatui live figure and the rustlab-viewer over the existing `PanelHeatmap` wire path. Pairs naturally with `stft_stream` / `cwt_stream` for realtime spectrograms / scalograms:

```
[S, st] = stft_stream(frame, st);
if size(S, 2) > 0
    S_db = 20*log10(abs(S) + 1e-12);
    plot_update_heatmap(fig, 1, S_db, "viridis", -80, 0);
    figure_draw(fig);
end
```

Set axes via `plot_limits` separately — `plot_update_heatmap` does no auto-axis magic.

### `plot_labels(fig, panel, title, xlabel, ylabel)`

```
plot_labels(fig, panel, title, xlabel, ylabel)
```

Set the title and axis labels for a live figure panel (1-based). Labels persist across redraws — typically set once after `figure_live()`.

### `plot_limits(fig, panel, xlim, ylim)`

```
plot_limits(fig, panel, [x0, x1], [y0, y1])
```

Set fixed axis limits for a live figure panel (1-based). Pass `[lo, hi]` vectors.

### `figure_draw(fig)`

```
figure_draw(fig)
```

Flushes all panel data to the terminal in one draw call. Returns immediately (no keypress wait).

### `figure_close(fig)`

```
figure_close(fig)
```

Drops the `LiveFigure`, restoring raw mode and leaving the alternate screen. This fires automatically when the script ends or the process is interrupted (Ctrl-C) — `figure_close` is only needed when the script wants to return to the normal terminal mid-execution.

### `mag2db(X)`

```
db = mag2db(X)
```

Converts magnitude to dB: `20 · log10(|X|)`, element-wise. Applies a 1e-10 floor so silence maps to −200 dB rather than −∞.

**Example — real-time spectrum monitor:**

```r
sr       = 44100.0;
fft_size = 1024;
half     = fft_size / 2;

h   = window(fft_size, "hann");
adc = audio_in(sr, fft_size);
fig = figure_live(2, 1);

while true
    frame = audio_read(adc);
    X     = fft(frame .* h);
    freqs = fftfreq(fft_size, sr);

    plot_update(fig, 1, frame);
    plot_update(fig, 2, freqs(1:half), mag2db(X(1:half)));
    figure_draw(fig);
end
```

See `examples/audio/spectrum_monitor.rlab` for the full annotated script.

---

## Persistent Function Cache

The `cache` statement opts a session into a SQLite-backed persistent cache:
once enabled, every call to an in-scope user function consults the store,
and misses with serialisable results are saved for next time.

The store starts **off** by default. `[cache] enabled = true` and
`--cache` set only the **starting preference**. An explicit
`cache enable` (or `cache enable "path"` / `cache "path"`) opens the
store everywhere — scripts (`rustlab run`), files run from the REPL,
piped non-TTY stdin, notebooks (render/watch), and the interactive
REPL — and prints `cache: active (<path>)`. `cache disable` /
`cache off` closes it even when the rc default is on.

Precedence (high → low): `--no-cache` → explicit `cache enable` /
`cache disable` → `--cache` / rc `[cache] enabled` → built-in
default off.

Only `--no-cache` blocks enable. Then `cache enable` prints

```
cache: disabled (off by default; pass --cache or set [cache] enabled = true)
```

and the script keeps running, uncached. `cache status` then prints
`cache: off`. `rustlab cache` and `rustlab-notebook cache` only open a
file that already exists; they never create one. The in-memory notebook
prefix cache is a different mechanism and stays on.

### Why use this

The hit path returns a stored result in **roughly a millisecond
regardless of how long the original computation took** — a 30-second
FFT or eigensolve comes back instantly on the second call with the
same arguments. Results survive REPL restarts, `notebook render`,
`notebook watch` reloads, CI runs, and concurrent processes against
the same store file.

Concrete wins:

- **Notebook iteration loop.** Edit a prose paragraph, re-render —
  expensive code blocks return cached results without re-executing.
  Pairs with `notebook watch`'s in-memory prefix cache: the prefix
  cache handles "I'm still editing the same session" and the
  persistent cache handles "I closed the editor / CI cold-started".
- **Parameter sweeps that revisit inputs.** A 1000-element loop with
  200 unique arguments recomputes 200 entries the first time, then
  hits the cache on every subsequent call — independent of order.
- **CI parity with local.** Commit a populated `.rcache` next to a
  notebook so CI renders in seconds instead of minutes.
- **Shared workflows.** Two notebooks pointing at the same
  `.rustlab/cache.db` (or a named `.rcache`) share warm results
  automatically. Worth it for classroom decks and pair sessions.

When the cache is the **wrong** tool:

- **One-shot scripts.** No second call to benefit from.
- **Functions dominated by I/O.** The cache stores compute results,
  not accelerated disk reads.
- **Functions returning non-serialisable types** (lambdas, live
  figure handles, FIR stream state, sparse decomposition handles).
  The cache silently skips these — see § Purity contract.

The hit path is correctness-first: the function's identity hash
includes its algorithmic structure, so editing a function's body
correctly invalidates the cached entry (Phase 7's
rename-invariant canonical hash; cosmetic renames of parameters,
locals, return vars, or the function name itself preserve the
cache).

### Statements

| Form | Effect |
|------|--------|
| `cache enable` | Open or create the per-project store at `.rustlab/cache.db`. Overrides an rc / `--cache` starting preference of off. With `--no-cache`, print `cache: disabled` and leave the filesystem alone |
| `cache enable "path.rcache"` | Open or create a user-named store at `path.rcache`, same override rules as `cache enable` |
| `cache "path.rcache"` | Sugar for `cache enable "path.rcache"` |
| `cache off` / `cache disable` | Close the active store (DB rows preserved on disk), even when the rc default is on |
| `cache add file "helpers.rlab"` | Source a `.rlab` file and register each top-level function as cacheable |
| `cache add function expensive` | Register an already-defined function for caching |
| `cache add function f1, f2, f3` | Same, comma-separated list |
| `cache remove function expensive` | Drop a function from scope; DB rows kept (re-add restores them) |
| `cache status` | Print the active store path and per-process counters |
| `cache list [limit=N]` | Print stored entry keys + sizes + timestamps (never prints values) |
| `cache clear` | Wipe every entry in the active store |
| `cache prune` | Default age-based prune (drops entries older than 30 days) |
| `cache prune older="30d"` | Drop entries older than the given duration |
| `cache prune max_size=5000000` | Drop oldest entries until total size ≤ N bytes |
| `cache prune older="7d" max_size=1000000` | Both: age-based first, then size-based |

Duration units: `ms`, `s` (default if absent), `m`, `h`, `d`, `w`. Quote
the value (`older="30d"`) for portability across notebooks; the bareword
form (`older=30d`) also works at the script level.

Path arguments accept both quoted strings (`cache enable "my.rcache"`)
and barewords (`cache enable my.rcache`). The quoted form is the
canonical one used throughout this reference because it composes
cleanly with paths that contain spaces, dashes, or other punctuation
the lexer would otherwise split.

The sugar form `cache <path>` (without `enable`) requires the path to
contain a `.` or `/` so the parser can distinguish it from a typoed
subcommand. `cache foo.rcache` is sugar; `cache foo` errors with
`cache: unknown subcommand 'foo'` — use `cache enable "foo"` or
`cache enable foo.rcache` if you really did mean to open a store
called `foo`.

### Scope

After `cache enable`, every user-defined function is in scope by default.
`cache add function` / `cache add file` are explicit registrations;
`cache remove function` is an opt-out. Resolution order at each call:

1. No active store → bypass cache.
2. Name explicitly removed → bypass.
3. Name explicitly added (function or file) → cache.
4. Otherwise → cache (the default `all` scope).

### Purity contract

A cached function must be pure with respect to its **declared inputs
plus (when relevant) the incoming RNG state**. The walkers in
`crates/rustlab-script/src/purity.rs` plus a run-time probe enforce
this:

- **Unbound names** (no globals, no captured-from-REPL variables).
  `cache add file` hard-errors with the file:line of the offending
  reference. An inline function defined while the cache is active is
  silently dropped from cache scope (still callable; just not
  cache-routed) — `cache enable` also runs this scan over every
  pre-existing user function. `cache add function name` is the
  strictest: explicit ask → explicit error.
- **Statically impure builtins** (direct / transitive Call names):
  wall clock (`tic`, `toc`, reserved `now` / `clock`), plotting
  (`plot`, `figure`, `hold`, …), file / network I/O, TTY output
  (`disp`, `fprintf`, …), line input (`input`, `fgetl`, `keyboard`,
  …), and `widget`. **RNG draws (`rand` / `randn` / `randi` / …) are
  not on this list** — see § RNG-aware caching below. Same in-file /
  explicit / inline policy as for free vars.
- **Run-time impurity probe.** While a cacheable body runs, any
  impure builtin reached through a helper (or a bare `toc` /
  `tic` env-miss), plus `rng("shuffle")` / `seed()` entropy reseeds,
  marks the result uncacheable so it is **not stored**. RNG draws
  alone do not.

NaN arguments bypass the cache on a per-call basis (a NaN-bearing
input can't fingerprint deterministically). The call still runs; only
the cache lookup is skipped. `cache status` shows the
`uncacheable_arg_skips` counter.

### RNG-aware caching

Functions that draw from the RNG are cacheable when the result is
deterministic given the **incoming** generator state:

| Situation | Cache key | On hit |
|-----------|-----------|--------|
| Body draws from the incoming stream (`y = x + rand()`) | args + incoming RNG state (+ rustlab version + RNG algorithm id) | Restore the **exit** RNG state so later `rand` draws match an uncached run |
| Body seeds itself before any draw (`seed(99); y = rand()`) | args only (incoming state omitted) | Still restore the exit RNG state |
| Body calls `rng("shuffle")` / `seed()` (entropy) | — | Result is **not stored** |
| Body (or a helper it calls) hits clock / I/O / plot / widget / TTY | — | Result is **not stored** (run-time probe) |

Entries are invalidated when the rustlab version or the RNG algorithm
id changes (both are mixed into the key / wire schema). A stale wire
blob is treated as a miss and recomputed.

**Compared to MATLAB `memoize`.** MATLAB's `memoize` is per-session,
keys on inputs only, and will return a **stale** result for a
`rand`-using function called under two different RNG states. rustlab's
persistent cache keys on the incoming RNG state (or omits it for
self-seeding bodies), restores the exit state on a hit, refuses to
store entropy / impure helper calls, and survives process restarts.

**Static walker limitation that remains:**

- *Name-based, not resolution-based* — a user function literally
  named `tic` or `plot` is flagged regardless of whether it
  shadows a real builtin. Rename to sidestep.
- Bare `toc` / `tic` (Expr::Var env-miss) are invisible to the
  static Call-name walker; the run-time probe catches them.

### Storage and concurrency

The default `.rustlab/cache.db` is gitignored at the workspace root.
User-named `.rcache` files are the user's call — commit them to ship
a notebook with a warm cache, gitignore them for ephemeral local work.

SQLite is opened in WAL mode, so two `notebook watch` processes (or a
REPL + a render) can share the same store safely. Two simultaneous
cold misses on the same key both compute and the second writer's
INSERT is silently absorbed by `INSERT OR IGNORE` — results stay
correct, only CPU is wasted. Caveat: SQLite locking is unreliable
over NFS; pick a local path if your project is on a network mount.

### Example

```
% explicit enable opens the store (rc / --cache are only the starting preference)
cache enable                          % opens .rustlab/cache.db; prints cache: active (…)

function y = expensive(x)
  y = ifft(fft(x) .* H)               % long pipeline
end

y1 = expensive(big_signal)            % first call: computes + stores
y2 = expensive(big_signal)            % second call: hits, returns in ~1ms
```

See `examples/notebooks/persistent_cache_demo.md` for a full walkthrough
with a slow function, a status read-out, and the file-load flow.

### CLI

Outside a script, the same operations are available without an
evaluator:

```sh
rustlab cache status                   # print path, schema, counters
rustlab cache list [--limit N]         # short-hex keys + sizes
rustlab cache clear                    # wipe everything
rustlab cache prune --older-than 30d   # age-based
rustlab cache prune --max-size 5000000 # size-based
rustlab cache --store path.rcache list # against a non-default store
```

The same four subcommands are mirrored on `rustlab-notebook cache ...`.

---

## REPL Commands

These are interactive commands available in the `rustlab` REPL only (not in script files).

| Command | Description |
|---------|-------------|
| `whos` | List all variables with type, size, and value preview |
| `clear` | Remove all user-defined variables (keeps `j`, `pi`, `e`) |
| `run <file>` | Execute a `.rlab` script; its variables persist in the session. File-relative paths (`savefig`, `save`, `load`) resolve relative to the script's own directory. |
| `ls [path]` | List directory contents |
| `cd [path]` | Change working directory |
| `pwd` | Print current working directory |
| `history` | List previously entered commands, numbered and oldest first (spans earlier sessions via `~/.rustlab_history`) |
| `history <n>` | List only the last `n` commands |
| `history clear` | Forget the whole history (the saved file is emptied on the next clean exit) |
| `help` or `?` | Show help. `? <name>` for detail on a specific function |
