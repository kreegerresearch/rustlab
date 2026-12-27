# Changelog

Notable user-facing changes to rustlab, newest first. Versions are the
workspace version in `Cargo.toml`; entries under a version may land across
several PRs while that version is current. **Breaking / behavior changes**
get their own subsection with migration guidance — downstream script owners
should re-validate against those entries when upgrading.

## 0.3.126

### Internal
- **Warning audit for release.** Cleared Cargo manifest unused-workspace
  lints (`rustlab-notebook` workspace dep; unused `description` package
  field), per-crate unused dependencies (`tower-http` in notebook;
  unused `rmp-serde` on plot's viewer feature; direct `serde` /
  `rmp-serde` on viewer that only came through `rustlab-proto`; unused
  optional `ndarray-linalg` / `linalg` feature on core), rustc test
  warnings (unused helper / non-snake_case names), and deny-level clippy
  findings (`approx_constant`, `erasing_op`, identical if-branches).
  Pre-release procedure in `AGENTS.md` now requires a Cargo manifest
  (workspace + per-crate `unused_dependencies`) / rustc / clippy warning
  audit before tagging. Style/complexity clippy warnings remain advisory
  pending a dedicated cleanup pass.

### Added
- **MATLAB-compatible string / parsing builtins (Phase 1).**
  `str2double`, `strsplit`, `strtrim`, `lower` / `upper`, `contains`,
  `startsWith` / `endsWith`, and `strfind`. Element-wise over `Str` and
  `StringArray` where MATLAB would; `"IgnoreCase"` name-value on the
  substring / affix tests. `str2double` is **real-only** in v1 —
  complex forms like `"1+2i"` return `NaN` (documented). `strfind`
  returns every overlapping 1-based start index as a real row (`[]` if
  none); string-array subjects are not supported in v1. See
  `dev/plans/interactive_plotting_and_strings.md` Phase C / Phase 1 and
  `docs/functions.md` § Language.
- **Mandelbrot explorer** (`examples/math/mandelbrot_explorer.rlab`,
  helpers in `mandelbrot_lib.rlab`): smooth escape-time colouring via
  `parmap`, zoom / pan / bounds / history, curated landmark catalog with
  viewport matching and markers, analytical cardioid / period-2 tests plus
  numerical period detection, and an `input`-driven interactive loop that
  uses the new string builtins (`strtrim` / `lower` / `startsWith` /
  `str2double` / `contains` / `strfind`). Non-interactive demo path is
  CI-safe under `--plot none`. Companion notebook:
  `examples/notebooks/mandelbrot_explorer.md`. The original
  `examples/math/mandelbrot.rlab` benchmark is unchanged.


## 0.3.125

### Added
- **RNG-aware persistent function cache.** User functions that draw from
  the RNG (`rand` / `randn` / …) are cacheable when the result is
  deterministic given the incoming generator state. The cache key mixes
  args + incoming RNG state (+ rustlab version + RNG algorithm id); the
  stored blob holds the **exit** RNG snapshot, restored on a hit so
  subsequent draws match an uncached run. Self-seeding bodies
  (`seed(N)` / `rng(N)` before any draw) omit the incoming state from
  the key but still restore the exit state. `rng("shuffle")` / `seed()`
  (entropy) and impure helpers (clock / I/O / plot / widget / TTY)
  skip the store via a run-time probe — RNG draws alone are no longer
  statically impure. Compared to MATLAB `memoize` (per-session,
  input-only keys, stale `rand` results): rustlab keys on RNG state,
  restores exit state, and persists across processes. See
  `docs/functions.md` § Persistent Function Cache / RNG-aware caching.

### Breaking / behavior changes
- **Fixed default RNG seed (MATLAB-like).** Every process (REPL,
  `rustlab run`, notebooks) now starts at seed `0`, matching MATLAB's
  `rng('default')` semantics. Previously the generator was seeded from
  OS entropy at startup, so unseeded scripts differed across runs.
  `rng("default")` resets to that same state; `rng("shuffle")` /
  `seed()` still draw from entropy.
  - *Generator:* rustlab keeps `rand::rngs::StdRng` (ChaCha12). It is
    **not** MATLAB's MT19937 — sequences are reproducible in rustlab
    but not bit-identical to MATLAB. Switching to MT19937 would need a
    new dependency and is out of scope for this change.
  - *Migration:* scripts / notebooks that relied on entropy at startup
    should call `rng("shuffle")` or `seed()` once near the top. Authors
    who already call `seed(N)` are unchanged. Unseeded notebooks that
    commit rendered SVG/MD become bit-stable across cold starts (often
    desirable).

## 0.3.124

### Added
- **Explicit `cache enable` / `cache disable` override the rc default.**
  `[cache] enabled` and `--cache` are only the starting preference.
  An explicit `cache enable` / `cache enable "path"` / `cache "path"`
  opens the SQLite store everywhere — `rustlab run` scripts, files
  run from the REPL, piped non-TTY stdin, notebooks (render/watch),
  and the interactive REPL — even when the rc key is false. Confirmation
  still prints `cache: active (<path>)`. `cache disable` is an alias of
  `cache off` and closes the store even when the rc default is on.
  Precedence: `--no-cache` → explicit enable/disable → `--cache` / rc →
  built-in default off. Only `--no-cache` blocks enable (then
  `cache enable` prints the existing `cache: disabled …` message and
  functions always run). Purity checks are unchanged.

## 0.3.123

### Added
- **MATLAB scientific / general display formats.** `format shortE` /
  `longE` / `shortG` / `longG` (case-insensitive; also spaced
  `format short e`, `format long g`, …). Per-element scientific notation
  with a signed two-digit+ exponent (`3.1416e+00`); E modes never apply a
  common matrix scale factor. G picks fixed or scientific for compactness
  (5 / 15 significant digits). rustlab alias: `format scientific` →
  `shortE`, and `format long scientific` → `longE`. Function form
  `format('shortE')` / `format("shortE")` accepted. `disp` / `print` now
  honor the active format (auto-print already did). `sprintf` /
  `fprintf` are unchanged. `[display] format` in `~/.rustlabrc` accepts
  the new names.

### Breaking / behavior changes
- **Bare `format` resets to `short`.** Previously it only printed the
  current mode (rustlab extension). It now matches MATLAB: `format` with
  no arguments restores the default short fixed display.
  - *Migration:* to inspect the mode without changing it, assign then
    read nothing — or set an explicit mode. There is no longer a
    “show only” form; confirmation lines still print `format: <name>`
    when a mode is applied (including the bare reset).

## 0.3.122

### Added
- **`readtable` / `writetable` (CSV with header).** `T = readtable("log.csv")`
  returns a rustlab `table` (MATLAB-compatible type). Options:
  `"Delimiter"`, `"NumHeaderLines"`, `"VariableNamingRule"` (`"modify"` /
  `"preserve"`). Header names are sanitized like MATLAB's
  `matlab.lang.makeValidName` under `"modify"` (default); duplicates become
  `a`, `a_1`, …. Numeric columns are vectors; text columns are string arrays;
  empty / `NaN` / `NA` / `null` cells in a numeric column are `NaN`. Quoted
  fields (RFC 4180) are supported; quoted newlines inside a field are not
  (v1). `writetable(T, "out.csv")` writes the header and rows (optional
  `"Delimiter"`). Reuses the existing table type; the older numeric-only
  `save`/`load` `.csv` path is unchanged.
- **UDP receive (`udpport` subset, `std::net` only — no new crates).**
  `u = udpport(port)` binds `127.0.0.1` by default; all interfaces require
  an explicit `"Address", "0.0.0.0"`. Also `"Timeout"`, `"ByteOrder"`,
  `"LocalPort"`. Packet APIs: `read(u)` / `read(u, "double")` (whitespace-
  separated text floats), `read(u, "binary")` (packed IEEE-754 `f64`),
  `read(u, "string")`, `readline(u)`, `configureTerminator`, `flush`,
  `udpclose` (or `clear u`). Timeout returns `[]` / `""`. Example:
  `examples/plot/udp_live_plot.rlab` (manual / live plot — not a CI
  notebook).
- **Serial port proposal (not implemented):** `dev/plans/serialport_proposal.md`
  — crate footprint, platforms, and a MATLAB `serialport`-compatible API
  sketch for Michael to decide.

## 0.3.121

### Added
- **`optimset` / `optimget`**: MATLAB-style optimization option structs (`TolX` / `StepTolerance`, `TolFun` / `FunctionTolerance`, `OptimalityTolerance`, `MaxIter`, `MaxFunEvals`, `Display`, `Jacobian`, `Algorithm`). `optimset()` with no arguments returns a template; `optimset(old, 'Name', value, …)` and `optimset(old, new)` merge options; `optimget(opts, 'Name' [, default])` reads a field.
- **`fminsearch(fun, x0 [, options])`**: Derivative-free Nelder–Mead simplex minimization. One output returns `x`; up to four outputs add `fval`, `exitflag`, and a small `output` struct (`iterations`, `funcCount`, `algorithm`, `message`). Defaults: `TolX`/`TolFun` = `1e-4`, `MaxIter`/`MaxFunEvals` = `200*n` when options are omitted.
- **`lsqnonlin` / `lsqcurvefit`**: Nonlinear least squares with MATLAB default **`Algorithm` `"trust-region-reflective"`** (Coleman–Li scaling + reflection for bounds) and selectable `"levenberg-marquardt"` (bounds via projection). Defaults: `TolX`/`TolFun`/`OptimalityTolerance` = `1e-6`, `MaxIter` = `400`, `MaxFunEvals` = `100*n` (TRR) or `200*n` (LM). Underdetermined systems (`m < n`) auto-switch to LM. Outputs through `[x, resnorm, residual, exitflag, output, lambda, jacobian]`. `Jacobian` `'on'` requests `[F, J]` from `fun`. `"interior-point"` is not implemented.
- **`odeset` / `ode45` / `ode23`**: Adaptive ODE integration (Dormand–Prince 5(4) and Bogacki–Shampine 3(2)) with MATLAB-like `odeset` fields (`RelTol`, `AbsTol`, `MaxStep`, `InitialStep`, `Refine`, `Events`). RHS is `@(t, y) ydot`. `[t, y] = ode45(…)` returns `t` as a column and `y` as `nt×n` (time down rows). Five outputs add event data `te`, `ye`, `ie` when `Events` is set.
- **Examples and notebook**: `examples/math/optim_fminsearch.rlab`, `examples/math/lsqcurvefit_servo.rlab`, `examples/controls/ode45_pendulum_event.rlab`, and teaching notebook `examples/notebooks/optim_ode.md`.

### Breaking / behavior changes
- **`rk4` matches `ode45`.** The RHS is now `f(t, y)` (was `f(x, t)`), and a multi-state result is `nt×n` with time down the rows (was `n×nt` with time across columns). A 1-state result is still a length-`nt` vector.
  - *Migration:* rewrite callbacks as `@(t, y) …` (swap argument order), and index trajectories as `Y(k, i)` / `Y(:, i)` instead of `Y(i, k)` / `Y(i, :)`.

### Known MATLAB gaps (optim / ODE)
Not implemented in 0.3.121 — callers that need them should stay on MATLAB/Octave for now:
- **`lsqnonlin` / `lsqcurvefit`:** `Algorithm` `"interior-point"` (linear/nonlinear inequality/equality constraints beyond simple bounds).
- **`fminsearch`:** `OutputFcn`, `PlotFcns`, and `optimoptions` object class (structs from `optimset` only).
- **`ode45` / `ode23` / `odeset`:** `Mass`, `Jacobian` / `JPattern` / `Vectorized`, `NonNegative`, `OutputFcn`, `OutputSel`, `Stats`, `NormControl`, `ode15s`/`ode23s`/`ode23t`/`ode23tb`/`ode113`, and dense-output handles.

## 0.3.120

### Added
- **Estimation toolbox** (`help` / `rustlab docs estimation`): state estimation and IMU orientation filters for scripts (e.g. biped IMU fusion).
- **`[L, P, E] = lqe(A, G, C, Q, R[, N])`**: continuous linear-quadratic estimator (MATLAB-compatible). Dual of `lqr` via the existing CARE solver; `L` is the Kalman gain for `ẋ̂ = A x̂ + L(y − C x̂)`.
- **`[kest, L, P] = kalman(sys, Qn, Rn[, Nn])`**: steady-state Kalman filter design from a continuous `ss` plant with noise channels in `[B G]` / `[D H]`. Continuous-time only (`ss` does not store `Ts`); noise feedthrough `H` must be zero (MATLAB continuous-time restriction). `L`/`P` match `lqe`.
- **`kf_predict` / `kf_update`**: discrete linear Kalman predict/update steps (optional Joseph form on update).
- **`ekf_predict` / `ekf_update`**: extended Kalman steps with function handles; analytic Jacobians or `[]` for central finite differences. Function-based API (not MATLAB `trackingEKF` System objects).
- **`madgwick` / `mahony`**: Madgwick (2011) and Mahony (2008) AHRS step functions; gyro in rad/s; quaternion `[w; x; y; z]`; optional magnetometer. Unlike MATLAB `imufilter` / `ahrsfilter` (error-state KFs with bias / disturbance estimation), these are the published complementary / gradient-descent updates with explicit gains.
- Examples under `examples/estimation/` and notebook `examples/notebooks/imu_tilt_estimation.md` (Madgwick / Mahony / EKF tilt comparison on synthetic IMU data).

## 0.3.119

### Added
- **Robotics toolbox (MATLAB-compatible rotations / SE(3) / FK / IK).** New builtins:
  - Angle wraps: `wrapToPi` / `wrapTo2Pi` / `wrapTo180` / `wrapTo360` (Mapping Toolbox endpoint rules).
  - Elementary rotations: `rotx` / `roty` / `rotz` (**degrees**, Phased Array Toolbox).
  - Quaternions as scalar-first `1×4` rows `[w x y z]`: `quaternion`, `quatnormalize`, `quatconj`, `quatmultiply`, `quatrotate` (Aerospace **passive** frame rotation), `quat2rotm` / `rotm2quat`, `eul2quat` / `quat2eul` / `eul2rotm` / `rotm2eul` (default sequence `"ZYX"`; angles radians), `slerp`.
  - Homogeneous transforms: `trvec2tform` / `tform2trvec`, `rotm2tform` / `tform2rotm`, `tformmul`, `tforminv`.
  - Serial FK: `fkine_dh(dh, q)` (standard DH `[a α d θ]`, `RotZ·TransZ·TransX·RotX`) and `fkine_joints(axes, offsets, q)`; optional second output is intermediate frames as a `4×4×n` Tensor3.
  - `numjac(f, x [, step])` central-difference Jacobian; `ikine_dls(fk, target, q0, …)` damped least-squares IK (`[q, converged, iters]`).
- Pure-Rust core in `rustlab-core/src/robotics.rs`; script wrappers in `rustlab-script/src/eval/robotics.rs` (`numjac` / `ikine_dls` evaluator-dispatched like `pcg`). New `robotics` help toolbox. Examples: `examples/robotics/`, notebook `examples/notebooks/biped_leg_ik.md`.


## 0.3.118

### Added
- **`cumprod(v)` / `cumprod(M, dim)` / `cumprod(..., "reverse")`**: cumulative product with the same shape and dim rules as `cumsum` (default along the first non-singleton dimension; matrices column-wise). `"reverse"` accumulates from end to start (MATLAB). Complex and empty inputs keep MATLAB size behaviour. Identity: `cumprod(x)(end) == prod(x)`.
- **`npv(rate, cf)` / `npv(rate, cf, terminal)`**: end-of-period net present value (Excel / numpy-financial convention). `cf(1)` is at t = 1: `sum(cf(t) ./ (1+rate).^t)`. Optional `terminal` is discounted at `t = numel(cf)`. A rate vector returns one NPV per rate. Errors for `rate <= -1` and empty `cf`. MATLAB has no `npv`; its t0-inclusive form is `pvvar`.
- **`irr(cf)` / `[r, all] = irr(cf)`**: internal rate of return with `cf(1)` at t0 (MATLAB Financial Toolbox). Primary return is the minimum strictly positive real root with `r > -1`, else the maximum non-positive; `[r, all]` also returns every such real root. Errors when the cash flows never change sign (MATLAB returns `NaN`).
- **Finance toolbox + examples**: `cumprod` / `npv` / `irr` are grouped under the new `finance` toolbox (`help` / `rustlab docs finance`). Worked scripts in `examples/finance/` (compound growth & CAGR, loan amortization, project NPV/IRR curve, DCF valuation, EV sensitivity heatmap) plus notebook `examples/notebooks/dcf.md`.

### Fixed
- **Combined plot LineSpecs keep line and markers.** Specs such as `"b-o"`, `"-o"`, `"r--s"`, and `"k:x"` used to drop the marker whenever a line style was also present (a series was Line XOR Scatter). They now draw both across HTML/Plotly, SVG/PNG (PDF), the terminal, and the live viewer, matching MATLAB. Marker-only (`"o"`, `"ko"`) stays points-only; line-only (`"-"`, `"r--"`) stays a plain line. Compact specs accept the full MATLAB marker alphabet; glyphs remain filled circles.

## 0.3.117

### Added
- **MATLAB-compatible `lqr` / `dlqr`.** Continuous
  `[K,S,P] = lqr(A,B,Q,R[,N])` and `lqr(sys,Q,R[,N])`, plus discrete
  `[K,S,P] = dlqr(A,B,Q,R[,N])`. Gain convention **u = −Kx**; `S` is the
  CARE/DARE solution; `P = eig(A−BK)`. Cross-term `N` uses the standard
  `Ā = A − BR⁻¹N′`, `Q̄ = Q − NR⁻¹N′` reduction. `R` must be positive
  definite (MATLAB-style error text). Continuous path: Hamiltonian
  eigendecomposition; discrete: symplectic eigendecomposition when `A` is
  invertible, value iteration otherwise (also used by `dare`). Notebook:
  `examples/notebooks/lqr.md`.

### Breaking / behavior changes
- **`lqr` argument forms expanded.** Previously only `lqr(sys, Q, R)` was
  accepted. Matrix forms and optional `N` are now valid; existing
  `lqr(sys, Q, R)` scripts are unchanged. The third output is still the
  closed-loop eigenvalues (MATLAB's `P` / older docs' `e`).

## 0.3.116

### Added
- **`c2d` / `d2c`** — MATLAB-compatible continuous ↔ discrete conversion on
  existing `tf` / `ss` objects plus the plain matrix and polynomial forms
  (`[Ad,Bd,Cd,Dd] = c2d(A,B,C,D,Ts,method)`, `[numd,dend] = c2d(num,den,Ts,method)`).
  Methods: `"zoh"` (default, augmented-matrix `expm` / `logm`), `"foh"` (`c2d`
  only), `"tustin"` with optional prewarp frequency, and `"matched"` (`c2d`
  SISO). `tf`/`ss` do not store `Ts`, so `d2c` always requires it. ZOH `d2c`
  errors clearly when the real matrix logarithm is undefined (zero or
  negative-real eigenvalues). Pure Rust (`eval/c2d.rs`). Example notebook:
  `examples/notebooks/c2d.md`.

## 0.3.115

### Breaking / behavior changes
- **Tensor3 three-subscript slices match MATLAB's trailing-singleton rule.**
  Leading / middle singletons are kept; only trailing singletons drop (while
  keeping at least two dimensions). Previously every singleton was dropped:
  - `T(i, :, :)` is now `1×n×p` (was `n×p`). Use `squeeze(T(i, :, :))` for the
    `n×p` matrix.
  - `T(:, j, :)` is now `m×1×p` (was `m×p`). Use `squeeze` for `m×p`.
  - `T(i, j, :)` is now `1×1×p` (was a length-`p` vector). Use `squeeze` for a
    length-`p` vector.
  - `T(:, :, k)` stays `m×n`; `T(i, :, k)` stays `1×n`; `T(:, j, k)` stays
    `m×1`; a single element stays a scalar.
  - *Migration:* wrap slices that previously returned a matrix/vector in
    `squeeze(...)`, or update `size` / `ndims` / assignment expectations.
    Assignment still accepts the dropped-singleton RHS (`T(i, :, :) = M` with
    an `n×p` `M`).

- **Sparse two-subscript indexing returns sparse results, as in MATLAB.**
  `S(k, :)`, `S(:, k)`, empty `S(:, [])` / `S([], k)`, and every other
  non-scalar two-subscript selection stay sparse (gathered via
  `sparse_submatrix` in O(nnz)). Only `S(i, j)` (two scalars) is a dense
  scalar. Previously a single row or column was densified.
  - *Migration:* wrap in `full(...)` where a dense row/column is required
    (e.g. before a dense-only builtin, or when assigning into a dense target
    that does not accept a sparse RHS).

### Added
- Reference tests: `crates/rustlab-script/tests/tensor3_indexing.rs`,
  extended `sparse_line_reads.rs` / `sparse_submatrix.rs` (issparse, nnz,
  empty index, `end`, logical masks).

### Performance
- Sparse `S(:, k)` / `S(k, :)` stay O(nnz) gathers (no densify). On a 4-core
  Linux VM (release `rustlab`): 41³ Laplacian (~68k×68k, ~480k nnz) ≈ 4.8 ms
  per column+row pair; `sprand(2000,2000,0.01)` ≈ 0.21 ms/pair. Previously a
  single row/column of the 41³ operator densified the whole matrix (~76 GB).

## 0.3.114

### Added
- **`errorbar(y, e)` / `errorbar(x, y, e)` / `errorbar(x, y, neg, pos)`** —
  MATLAB-compatible vertical error bars with caps. Optional style/color
  arguments match `plot()`. Series colours follow the theme cycle. HTML /
  notebook Plotly emits `error_y` (`array` / `arrayminus`); terminal and
  SVG draw whiskers + caps; the viewer wire protocol carries optional
  `y_err_neg` / `y_err_pos`. Works with `hold`, `subplot`, `legend`, and
  axis labels. Auto limits pad x by the cap half-width so end caps stay
  inside the axes (explicit `xlim`/`ylim` win). Example notebook:
  `examples/notebooks/errorbar.md`.

### Fixed
- **SVG/PNG gridlines now align with axis tick labels.** The file backend
  used to draw a fixed 5×5 evenly-spaced mesh independent of plotters'
  tick selection, so horizontal lines landed between the labelled ticks
  (e.g. ticks at 0.5 steps while gridlines sat near 1.1 / 1.7 / …).
  Gridlines reuse the same major-tick key-points as the axis labels.

## 0.3.113

### Fixed
- **Mermaid gantt charts are readable on light and dark notebook themes.** Label wrap is capped at ~42 characters with deterministic fast text metrics (gantt only, including CI hosts without Inter) so the timeline keeps a fair share of the width; long names wrap onto a second line and row height grows so labels do not collide. The gantt font is 16 px, and section / bar colours are derived from `accent_primary` instead of `border_subtle` (which made dark-on-dark bars on mocha). Gantt SVGs keep an opaque theme background so translucent section bands do not composite over white (which washed out light labels on mocha in PDF / standalone rasters), and the viewBox is padded so bars / tick labels are not clipped at the right edge. HTML `figure.mermaid` scales a typical chart to the content column on desktop and keeps intrinsic width (horizontal scroll) on narrow viewports for deliberately wide charts; PDF gantt figures use full `\linewidth` and always Latte (dark text on light). Example: `examples/notebooks/mermaid_gantt.md`. Upstream still ignores `dateFormat` / `axisFormat` / `excludes weekends` (documented).

## 0.3.112

### Added
- **`poly(r)` / `poly(A)`**: MATLAB-compatible monic polynomial coefficients (highest power first). Vector `r` → coefficients of the polynomial with those roots; square matrix `A` → characteristic polynomial `det(λI − A)` via eigenvalues. Empty input returns `1`. Real roots or conjugate-closed complex sets yield a real coefficient vector. Inverse of `roots` up to ordering / roundoff. See `dev/requests/poly-from-roots.md`.

## 0.3.111

### Breaking / behavior changes
- **`A^k` on a square matrix is MATLAB matrix power (mpower), not element-wise.**
  Previously `A^2` squared each entry independently — the same result as `A.^2`
  — which silently disagreed with MATLAB/Octave and broke Cayley–Hamilton and
  discrete-state identities. It now matches MATLAB:
  - Integer `k ≥ 0`: exponentiation by squaring (`A^0 = I`, `A^1 = A`).
  - Negative integer `k`: `inv(A)^|k|` (clear error if `A` is singular).
  - Non-integer scalar `k` and scalar^matrix (`2^A`): eigendecomposition
    `V * f(D) * inv(V)`. Defective matrices that make `V` singular error with
    a message that Schur form is not implemented yet.
  - Non-square `A` with `^` errors (use `.^`). Two non-scalar matrices with
    `^` error (use `.^`).
  - Scalar^scalar and vector^scalar / scalar^vector stay element-wise
    (unchanged). `.^` stays element-wise everywhere.
  - *Migration:* replace every intended element-wise matrix power `A^k` with
    `A.^k`. Scripts that already used `.^` or wrote `A*A` / `A*A*A` need no
    change. Grep for `\^[^=.]` next to matrix variables.

### Added
- Matrix power path in `eval/mpower.rs` (pure Rust; uses `matmul`, `inv`, and
  `dense_eig`). Regression suite: `crates/rustlab-script/tests/matrix_power.rs`.


## 0.3.109

### Fixed
- **`<!-- solution -->` markdown output now closes `<details>`.** `rustlab-notebook render -f markdown` emitted `<details><summary>Solution</summary>` for each solution and never the matching `</details>`, so GitHub swallowed the rest of the page into one unclosed disclosure (`check` W002). The markdown emitter now tracks an open solution and closes it on the next exercise, a later solution, or EOF (same rule as HTML). The parser no longer injects a synthetic `SolutionStart` "close marker" before the next exercise, which had opened an empty solution disclosure in HTML/LaTeX between exercises.

## 0.3.108

### Added
- **RF matching notebooks under `examples/notebooks/rf/`** with circuit schematics: `l_network_matching.md` and `single_stub_tuning.md` move out of the notebooks root (gallery paths become `gallery/rf/…`). Hand-written SVG schematics next to the sources (`l_network_series_first.svg`, `l_network_shunt_first.svg`, `stub_open.svg`, `stub_short.svg`) label $Z_0$, the L/C or stub elements, and $Z_L$; light-card backgrounds keep strokes readable on mocha and latte. Prose images copy into the plot dir for HTML / markdown / PDF / watch.

## 0.3.107

### Added
- **`smith(..., "DisplayName", name)`** (alias `"label"`): MATLAB-style legend text for a single-trace `smith` call. Overrides the default `"Γ"` (raw gamma) / `"Sij"` labels. An empty string hides the series from the legend. Multi-trace `smith(s)` (default S11+S22) errors — name one port with `smith(s, i, j)` first.
- **L-network impedance matching notebook** (`examples/notebooks/l_network_matching.md`): match $Z_L = 25 - j30\,\Omega$ to $Z_0 = 50\,\Omega$ at 1 GHz with both series-first and shunt-first topologies (two sign solutions each). Analytic $Q$, $x$, $b$ design equations, $L$/$C$ conversion, Smith-chart constant-$r$ / constant-$g$ paths (ZY grid, gold load marker, named arcs), and a frequency sweep of $|S_{11}|$ / return loss comparing bandwidth. Assertions pin $z_{\mathrm{in}} = 1$ and a null at $f_0$.
- **Single-stub tuning notebook** (`examples/notebooks/single_stub_tuning.md`): Pozar-style shunt open/short stub match of $Z_L = 100 + j80\,\Omega$ to $50\,\Omega$. Analytic $d/\lambda$ (both $g=1$ intersections) and $\ell/\lambda$ for open and short stubs, Smith-chart $|\Gamma|$-circle + constant-$g$ paths (ZY grid, gold load, named legend), and $|S_{11}|$ sweeps comparing the four solutions. Assertions check the match and the Pozar Ex 5.2 $d/\lambda$ anchors.

## 0.3.106

### Breaking / behavior changes
- **`rfplot` frequency axis uses engineering units** (MATLAB `rfplot` `engunits` since R2018b). The largest frequency picks Hz / kHz / MHz / GHz / THz (`< 10³ / 10⁶ / 10⁹ / 10¹²`), the plotted x data are divided by that unit, and the axis title is `Frequency (GHz)` (etc.) instead of `freq (Hz)`. SVG/PNG/PDF and the live viewer see the same scaled data. *Migration:* scripts that read back figure x-data after `rfplot` (or asserted on `"freq (Hz)"`) should expect the engineering-unit scale and the new title.
- **HTML/Plotly axes disable SI tick suffixes.** Shared `html.rs` layout now sets `exponentformat: "none"` on every 2-D x/y axis, so Plotly no longer paints `"B"` / `"G"` / etc. on large-valued ticks (the root cause of the rfplot `"B"` label). Unscaled large axes still show full numbers rather than SI letters. *Migration:* none for most scripts; visual HTML-only change.

## 0.3.105

### Fixed
- **`imagesc` + `hold on` + `quiver` (and contour / streamplot) in HTML / notebook watch.** SVG, PNG, PDF, and the live viewer already stretched the heatmap into the overlay's world coordinates so arrows lined up with the field. Plotly left bare `imagesc` on default cell indices (`0..n-1`) while the quiver lived in physical units (e.g. `meshgrid` metres), so every arrow collapsed into a corner of a large image and disappeared — the `examples/notebooks/electrostatics.md` field plot. HTML now emits brick-edge `x` / `y` on the heatmap whenever a quiver, contour, or streamplot overlay is present, matching the SVG stretch. Bare `imagesc(C)` (no overlay) is unchanged.

## 0.3.104

### Performance
- **Sparse Cholesky has a supernodal kernel.** Sparse `A \ b` and `spsolve` on Hermitian positive definite matrices (including the `pin_dirichlet` free block), `decomposition(S)` / `decomposition(S, "chol")`, and `chol(S)` in every form use a supernodal multifrontal factor (dense blocked panels on pure-Rust `matrixmultiply`, independent subtrees and large blocks on the rayon thread pool) when the factor is large: at least about 2 × 10⁶ flops and supernodes averaging 4 or more columns. Smaller factors keep the up-looking kernel. Measured on a 4-core VM (`S = -laplacian_3d(n, n, n)` or `-laplacian_2d(n, n)`, best of 3, whole `rustlab run`):
  - 41³ `S \ b`: 6.19 s → 0.58 s, peak memory 303 MB → 239 MB. 31³: 1.18 s → 0.18 s (106 → 88 MB). 21³: 0.11 s → 0.04 s.
  - 2-D 500²: 1.36 s → 0.66 s (280 → 244 MB). 1000²: 8.9 s → 3.3 s (1103 → 982 MB).
  - 41³ `decomposition(S, "chol")`: 5.7 s → 0.49 s (316 → 250 MB). `[R, p, P] = chol(S)`: 6.8 s → 0.9 s (801 → 787 MB). Natural-order `R = chol(S)` at 25³: 2.7 s → 0.5 s.
  - The stored factor is smaller (dense panels without row indices): 41³ 161 MB against 255 MB for the old CSC factor, so a reused `decomposition` holds less memory.
- Symmetric permutation of a sparse matrix (every sparse Cholesky and LU) no longer builds and sorts a triplet copy; the result is the same.
- Two paths use slightly more peak memory than before: natural-order `R = chol(S)` (25³: 586 → 600 MB) and `[R, p] = chol(S)` on a matrix that is not positive definite (31³: 102 → 112 MB; the supernodal attempt stops at the failed pivot and the up-looking kernel redoes it, at the same speed as before).

### Breaking / behavior changes
- **Last digits of large sparse SPD solves change** (`\`, `spsolve`, `decomposition`, `chol`'s `R`): the supernodal kernel sums in a different order. Relative differences against earlier versions are around 1e-13 or smaller; residuals are unchanged or smaller. The factor has the same bits for any number of threads (`RAYON_NUM_THREADS`), and the triangular solves are serial. *Migration:* compare with a tolerance, not exact equality.
- **`[R, p, P] = chol(S)` (and `"vector"`) can return a different `P`** for the automatic, `"nd"`, and `"amd"` orderings: the order is relabelled by a postorder of its elimination tree, which keeps the same fill and nonzero count but groups columns for the dense blocks. `R' * R = P' * S * P` holds as before. One- and two-output `chol(S)` and `"natural"` keep the natural order exactly. *Migration:* code that stored a `P` from an earlier version should recompute it.
- `R' * R` with a large supernodal `R` keeps more entries at roundoff level (about 1e-15) that used to cancel to exactly zero (21³: 419,137 → 822,265 stored entries), so a check such as `R' * R - P' * S * P` needs more memory and time. `R` itself has the same pattern and size. *Migration:* compare `max(abs(nonzeros(K)))` with a tolerance instead of counting entries.
- Large factors use several threads. Set `RAYON_NUM_THREADS=1` to keep a Cholesky factor on one thread; the result is the same.

## 0.3.103

### Added
- **`poly2trellis`, `istrellis`, and `vitdec`** (MATLAB's convolutional-code pair), with the decoder in compiled Rust (`rustlab_dsp::viterbi`).
  - `poly2trellis(K, codegen [, feedback])` returns MATLAB's trellis struct (`numInputSymbols`, `numOutputSymbols`, `numStates`, `nextStates`, `outputs` in octal) for one or several inputs and for recursive codes. The tables match GNU Octave's entry for entry (eight codes in `crates/rustlab-script/tests/fixtures/poly2trellis_octave.txt`).
  - `vitdec(code, trellis, tblen, opmode, dectype [, nsdec])`: `opmode` `"trunc"`, `"term"`, or `"cont"` (output delayed by `tblen` steps, leading zeros); `dectype` `"hard"` (0/1), `"soft"` with `nsdec` bits (0 = most confident 0), or `"unquant"` (+1 for a 0 bit, 0 for an erasure). Ties keep the lower-numbered predecessor state; the traceback starts at the lowest-numbered best state. Puncturing and erasure-pattern arguments are not supported (use zeros with `"unquant"`).
  - A `"term"` decode with `tblen` at least the block length gives exactly the bits of the script decoder in `comm/viterbi_fec` (soft and hard, rates 1/2 and 1/3, punctured 3/4; `crates/rustlab-script/tests/vitdec.rs`).
  - Rate 1/2, K = 7 (171, 133), release build, 4 cores, 1,000,000 bits: 0.10–0.12 s for a whole-frame traceback and 0.10–0.14 s for `tblen` 35 or 96, against 4.6–4.7 s for the script decoder (0.3.91). The decoder's own buffers are about 21 MB for a whole-frame traceback; peak RSS of the whole benchmark is 107–112 MB against 1.55 GB. `perf/vitdec_perf.sh`, `perf/bench_vitdec.rlab`.
- **`comm/viterbi_fec`** decodes with `vitdec` after the script decoder is explained, and shows the two agree bit for bit. Every table, figure, and number is unchanged (the four plot SVGs are byte-identical); the render takes 1.2 s instead of 2.7 s.

## 0.3.102

### Added
- **Site chrome for HTML notebook pages.** A plain-HTML site no longer has to rewrite each rendered page to add its own brand, nav, and footer. Applies to single-file and directory `render` (notebook pages and `index.html`) and to the `notebook watch` page; Markdown, LaTeX, PDF, and JSON ignore it.
  - `rustlab.toml` `[site]`: `brand = { label, href }`, `nav = [{ label, href }, …]` (at most 32), `footer = "text"` (`""` removes the footer), `stylesheets = [URL, …]`. The brand and nav sit at the left of the existing top bar, with the breadcrumb and Previous / Next kept beside them; at 768px and narrower the nav folds into a **Menu** disclosure (native `<details>`, no script). The brand uses the theme's `accent-primary`, the nav `accent-secondary`.
  - Plain text and URLs only: labels and the footer are escaped; an href must be `http(s)://host…`, a relative or root-relative path, `?query`, or `#fragment`. `javascript:`, `data:`, other schemes, `//host`, and URLs with whitespace, quotes, `<`, `>`, or a backslash are refused with the key (`site.nav[2].href`, exit 2) before anything is written. Relative hrefs are relative to the output root and are rebased for nested directory pages.
  - `--header-html FILE` / `--footer-html FILE` on `render` and `watch`: trusted HTML inserted right after `<body>` (in a fixed `<div class="rl-site-header">`, `--rl-site-header-h` tall, default `3rem`) and right before `</main>`. Read at startup, at most 256 KiB, inside the path jail (`--jail-root` widens it; `rustlab.toml` `[notebook] jail_root` applies the same way).
  - `--stylesheet URL` (repeatable, replaces `[site] stylesheets`): a `<link rel="stylesheet">` after the built-in `<style>`.
  - The `notebook watch` page CSP adds each absolute stylesheet's `scheme://host[:port]` to `style-src` and changes nothing else: `style-src 'self' 'unsafe-inline' https://kreegerlabs.com`. Fonts and images from that origin stay blocked in watch. See `docs/security.md` H8.
  - Notebook `<body>` remains a flex row (0.3.101); the site header is fixed full-width and the site footer fragment lives inside `<main>`, so chrome stacks above and below the notebook layout.
  - Without `[site]` or the flags, pages are byte-identical to 0.3.101.

## 0.3.101

### Added
- **`rustlab-notebook render DIR --no-toc`** drops the heading sidebar from every notebook page of a directory render. Before, `--no-toc` was refused for a directory ("--index and --no-toc apply to a single notebook, not a directory"). `--index` is still single-file only.
- **`--no-file-browser` / `--file-browser`** on `render` (directory HTML) and `watch`, and **`[notebook] file_browser = false`** in `rustlab.toml`. Off removes the collection file browser from every notebook page and from `index.html`. The command-line flag wins over `rustlab.toml`; the default is on. Both flags are HTML only (`-f latex` / `pdf` / `markdown` with either flag exits 2); on a single file they warn and do nothing.
- With `--no-toc --no-file-browser`, each page of a collection has the same body classes and margins as a single `render --no-toc` page (`<body class="no-toc">`, one centred column). The top bar and the Previous · Index · Next bar (`nav.page-nav`) stay:

  ```sh
  rustlab-notebook render course -o site --no-toc --no-file-browser
  ```
- `watch --no-file-browser` and `watch --no-toc` leave that part out of the Contents drawer (`--no-file-browser` also drops the tree from the served index). With both there is no drawer and no Contents button; prev/next stay. The drawer is unchanged when neither is set.

### Breaking / behavior changes
- **The collection `index.html` styles only its own markup.** The card rule was an unscoped `a { display: block; padding…; background…; border… }`, so any link a host page or template added to the index became a full-width card; `ul`, `li`, `h1`, and `footer` were unscoped too. The rules are now `ul.rl-index-list > li > a` (the listing `<ul>` carries `class="rl-index-list"`), `ul.rl-index-list` / `> li`, `main > h1`, and `main > footer`. The listing looks the same.
  - Bullet and numbered lists in the `index.md` body (`.intro`) now show their markers and an indent. Before, the unscoped `ul { list-style: none }` removed them.
  - Links in the `index.md` body keep the same colours; the rule that undid the card look on them is gone.
  - The index `<body>` is a normal block with `main` centred by `margin: 0 auto`, not a centred flex row, so a nav or footer a host adds beside `<main>` stacks above or below it instead of becoming a side column. The listing is in the same place.
  - *Migration:* CSS that targeted the index listing by `main ul a` or `li a` still matches. A host stylesheet that relied on the index card rule reaching its own links needs its own rule.
- **Notebook pages scope their footer rule** to `main > footer` (was `footer`), so a `<footer>` a host wraps around the page keeps its own style. The page footer looks the same.

## 0.3.100

### Breaking / behavior changes
- **Mermaid diagrams follow the notebook theme.** Before, every diagram was the renderer's light default whatever the theme: a white `#FFFFFF` background rectangle, `#F8FAFC` nodes, `#0F172A` text, so a dark page (`-t mocha`, or a dark theme file) showed a bright box. Now HTML (static and `notebook watch`) and `--format json` draw diagrams in the render theme, builtin or theme file. The background rectangle is transparent. Nodes are `bg_secondary` with a `border_subtle` outline, labels `text`, edges `text_dim`; the full table is in `docs/notebooks.md` § "Mermaid diagrams". Timeline, quadrant, and mindmap fills and chart grid lines, which the renderer hard-codes, are mapped to theme roles too. LaTeX and PDF draw diagrams in Latte, matching the printed page. Markdown output is unchanged (the fence is passed through).
  - *Migration:* rendered diagram SVGs change on every theme, including `latte`, and the `.cache/` key now includes the theme, so the first render after upgrading redraws each diagram once. A page that relied on the white box behind a diagram now shows the page colour through it.

## 0.3.99

### Breaking / behavior changes
- **Notebook links show the target notebook's title.** In `rustlab-notebook render` (HTML, LaTeX, PDF) and `watch` (directory and several files), a link to another notebook with no label of its own now reads as that notebook's title instead of its file name. `[[01-tokens-and-encoding]]` rendered as `01-tokens-and-encoding`; it now renders as `Lesson 01: Tokens & Text Encoding`. The title is the frontmatter `title:`, else the first `# ` heading; a notebook with neither keeps its file name.
  - Counts as no label: `[[slug]]`, `[[slug.md]]`, and markdown links whose text is empty or names only the target (`[slug](slug.md)`, `[slug.md](slug.md)`, `[filters](ch2/filters.md)`). `[[slug#Section]]` reads `Title § Section`.
  - Kept as written: `[[slug|label]]`, `[label](slug.md)`, and link text with markup (`` [`slug.md`](slug.md) ``).
  - Titles come only from notebooks the renderer already lists (the directory, or the files `watch` serves). No link target is read from disk. Single-file `render` / `watch`, unresolved links, Markdown output, and JSON output are unchanged.
  - Titles are escaped for HTML and LaTeX.
  - *Migration:* to keep a file name as the visible text, give it as an explicit label that differs from the file name (for example `[[01-tokens|01 tokens]]`) or format it as code.
- **Notebook titles ignore `#` lines inside code fences and a trailing `{#id}`.** A notebook whose first `# ` line was a rustlab comment inside a fenced cell (`# setup`) was titled `setup` on the index page, in the file browser, and in previous / next links; it now uses its first real H1. `# Intro {#start}` is titled `Intro`, not `Intro {#start}`.

## 0.3.98

### Added
- **`rustlab.toml` can set the notebook file-I/O jail.** `jail_root` under `[notebook]` is a directory relative to the `rustlab.toml` that sets it, so a project whose lessons share code in a sibling folder no longer needs `--jail-root .` on every call:

  ```toml
  # rustlab.toml at the repository root, next to lib/ and lessons/
  [notebook]
  jail_root = "."
  ```

  `rustlab-notebook render lessons/x.md` and `rustlab-notebook watch lessons/` can then `run "../lib/x.rlab"`. The file is found the same way as for `[notebook] theme`: the nearest `rustlab.toml` walking up from the notebook's directory, stopping at the repository root (see below) or `$HOME` (each checked, nothing above it). Order: `--jail-root` > `rustlab.toml` > the built-in default (the notebook's directory, or the rendered / watched directory). `watch` prints the jail and the file it came from.
- *Security:* the value must be relative and must resolve (symlinks followed) to an existing directory at or below the directory holding `rustlab.toml`. `..` that climbs out, an absolute path, an empty value, and a symlink whose target is outside stop the command with exit 2 and an error naming the file and `notebook.jail_root`; nothing is rendered or served. The jail must contain every input, and the files of one `watch` must agree on it. Only `--jail-root` can widen past the project directory. `~/.rustlabrc` has no jail key. The watch server's origin checks, loopback binding, and per-request jail checks are unchanged.

### Breaking / behavior changes
- **`rustlab.toml` discovery stops at the repository root.** The walk up from a notebook (for `[notebook] theme`, `theme_dir`, and `jail_root`) now stops at the first directory that has a `.git` entry, a directory or a file (so a worktree or submodule counts). That directory is still checked; nothing above it is. With no `.git` anywhere the walk is unchanged: it still stops at `$HOME` (checked) or the filesystem root. *Migration:* a repository that relied on a `rustlab.toml` above its own root (for example a shared theme in a parent folder) should copy that file, or the keys it needs, to the repository root.
- A `rustlab.toml` that already had a `[notebook] jail_root` key (an unknown key before, warned and ignored) now sets the jail, or stops the command if the value is invalid. *Migration:* remove the key, or make it a relative directory inside the project.

## 0.3.97

### Performance
- **Lower fixed cost of `softmax` and of an attention head on small arrays** (rustlab_llm perf iteration 04, request R3). Release build, `rustlab_llm/perf/bench_suite.rlab`, medians, on a 4-vCPU Intel Xeon VM at 2.4 GHz (x86-64, baseline SSE2 target), 0.3.90 → 0.3.97:

  | Key | 0.3.90 | 0.3.97 | |
  |---|---:|---:|---:|
  | `prim.softmax_129x129` | 78.2 µs | 53.1 µs | 1.47× |
  | `prim.attn_head_129x32` | 204.9 µs | 103.8 µs | 1.97× |
  | `e2e.train_step_B8` | 122.5 ms | 119.2 ms | within noise |

  Not measured on an M4; check there with `RUSTLAB=$PWD/target/release/rustlab make -C ../rustlab_llm perf-check`.
  - `softmax` runs a new kernel (`rustlab-core/src/softmax.rs`): a table-driven `exp` written so the slice loop vectorizes (SSE2 / NEON), the row maximum over 16 independent lanes, each row's sum in its old order with 8 rows interleaved, and no `exp` for a causal row's masked tail (exactly 0). A temporary argument's buffer is reused for the result.
  - `eye` and `cumsum` of real input return real storage. The causal mask `-1e9 * (1 - cumsum(eye(T), 1))` was complex-stored, so `S * scale + M` promoted `S` and ran the complex add on every head: 35 µs → 6.4 µs at 129 × 129 on the same VM. Values are unchanged (storage is not observable).

### Breaking / behavior changes
- **`softmax` values can differ in the last bit.** `exp` is now rustlab's own (`rustlab_core::softmax::exp_f64`: within one ulp of the correctly rounded value, no fused multiply-add), not the platform libm, so `softmax` gives the same bits on macOS and Linux. Against 0.3.90 on glibc, 0.05–0.1% of probabilities differ, by at most 3.7e-16 relative (measured on 129 × 129 attention scores with and without the causal mask, 400 × 300 random scores by row and by column, and a 5000-vector). The max, each sum's order, and the division are unchanged; `NaN`, `±Inf`, all `-Inf`, and subnormal results print identically. The rustlab_llm gate is unchanged (gradient check 7.93e-08, trajectory 1.42e-15). *Migration:* none, unless a test compares `softmax` output bit for bit against a stored 0.3.90 result; use a 1e-15 relative tolerance.

## 0.3.96

### Added
- **`parsum(f, xs)` and `parmap(f, xs, "sum")`**: a parallel sum of `f(x)` over `xs`. Each result is added as its workers finish, so the `B` per-call results are never packed into a `B × n` matrix and no separate `sum` pass runs on the calling thread. Every call must return the same shape (scalar, complex, vector, matrix, or tensor3), and the result has that shape; a mismatch is an error that names both trials and both shapes.
  - The addition order is a fixed binary tree over trial indices: `S(lo, hi) = S(lo, mid) + S(mid, hi)` with `mid = lo + ceil((hi - lo)/2)`, earlier trials on the left. For 8 trials: `((r1 + r2) + (r3 + r4)) + ((r5 + r6) + (r7 + r8))`. The result is bit-identical across runs, thread counts, and worker timing. It can differ from `sum(parmap(f, xs))` in the last digits, because that sum adds in another order; integer-valued results agree exactly.
  - Seeds, the pure-lambda denylist, the path jail, and the plot context match `parmap(f, xs)`, so `seed(N)` gives the same per-trial draws. An empty `xs` returns 0.
  - On rustlab_llm's 8-window gradient (`gpt_grad_flat`, 811,009 values per window; 4-core Xeon VM), `parsum` took 74.7–74.9 ms against 83.3–85.9 ms for `parmap` alone and 100.0–107.8 ms for `parmap` plus the row sum. The training step went from 117.5–119.5 ms to 98.1–99.8 ms.

### Fixed
- **`parmap` no longer changes the caller's random state when a task runs on the calling thread** (a nested `parmap`, or a script run inside a rayon pool). Each task now restores the thread's RNG and `seed(N)` master seed when it ends. Before, a later `rand` or `parmap` in the caller could continue from a task's seed. Results of a top-level `parmap` from the REPL, `rustlab run`, or a notebook are unchanged.

## 0.3.95

### Added
- **`laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy] [, bc])`**: the 2-D frequency-domain stretched-coordinate PML operator `(1/sx_e)∂x(1/sx_h)∂x + (1/sy_e)∂y(1/sy_h)∂y` as a sparse complex matrix on the `laplacian_2d` grid (`k = (j-1)*ny + i`). `s_e` is the stretch at each cell, `s_h(j)` the stretch on the face between cells `j` and `j+1`. Add `(omega/c0)^2 * epsr` on the diagonal for the TMz Helmholtz operator with a PML.
  - `"neumann"` drops the outer face, which is exactly the five-band assembly of `rustlab_em`'s `fdfd_tmz_pml_2d` (`lessons/_shared/em.rlab`); a verbatim copy of that function agrees to 1e-14 relative (Frobenius). `"dirichlet"` (default) keeps the outer face with the boundary cell's own `s_e`; `"periodic"` wraps through `s_h(n)`.
  - All stretches 1 gives `laplacian_2d` with the same `bc` (bit for bit at unit spacing). `diag(sx_e(j)·sy_e(i)) * A` is complex symmetric.
  - Pure Rust in `rustlab-dsp/src/scpml.rs`; frequency domain only (the FDTD absorber is `fdtd_cpml`). Requested by `rustlab_em` (`dev/rustlab/requests/lesson-review-findings-2026-11-19.md` item 6).
- **`[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega [, order])`**: cell and face stretch factors `1 + jσ/(ω ε0)` for a polynomial (default cubic) PML of `npml` cells at both ends of an axis, the same profile as `rustlab_em`'s `pml_sigma_profile` / `pml_sigma_profile_h` / `pml_stretching_factor`. `ε0` is the CODATA 2018 `1/(μ0 c0²)`, about 1.4e-10 relative below the `8.854187817e-12` that `em.rlab` hard-codes.
- **Example `examples/pde/scpml_point_source.rlab`**: a 2-D point source at 12 cells per wavelength with a 16-cell PML. `|E|` drops 125.7 dB across the layer, and the interior matches a 181×181 box to −107 dB (+2.7 dB with no PML).

## 0.3.94

### Added
- **Fractional-coverage masks**: `rect_mask`, `disk_mask`, and `polygon_mask` take a trailing `"coverage", K` and return an area-fraction (α) map. Each entry is the fraction of that meshgrid cell's `K×K` sub-samples inside the shape, in `[0, 1]`. This replaces the hand-written `K×K` sub-grid loop for conformal / area-weighted material maps (`eps = 1 + (eps_r − 1) * A`). It requires `X` and `Y` to be a meshgrid pair, errors otherwise, and uses real storage.
  - Each cell is centred on its node, the point the binary mask tests. Its width is the mean of the neighbouring spacings (one spacing at the ends), so on a uniform grid the cells tile exactly. Every sub-sample goes through the binary test, so `K = 1` is the binary mask bit for bit. A whole-inside cell is exactly 1 and a whole-outside cell exactly 0.
  - Area error ≤ perimeter·h/K. Measured on the unit disk at `h = 0.05`: `−1.9e-2` binary, `2.8e-4` at `K = 4`, `−3.0e-5` at `K = 16`.
  - `K` is an integer from 1 to 1024. The option name is case-insensitive.
  - 3001×3001 grid: `disk_mask` takes ~0.06 s at any `K` (it skips whole cells; the binary mask takes 0.10 s). A 64-vertex `polygon_mask` takes 0.14 s at `K = 16` (binary: 0.74 s). Rows run in parallel. The counts equal a brute-force `K×K` loop.
  - Without the option the masks are binary and unchanged. A wrong argument count now names the `"coverage", K` form.

## 0.3.93

### Added
- **Tensor3 slicing is documented with its exact shapes** (`docs/functions.md` § Indexing and assignment, `docs/quickref.md`). `T(i, :, :)` is an `n×p` matrix and `T(:, j, :)` an `m×p` matrix, so a first-axis slab needs no double loop. MATLAB returns `1×n×p` there and needs `squeeze`; `squeeze` exists and passes the matrix through, so `squeeze(T(i, :, :))` gives the same result. Other forms: `T(i, j, :)` / `T(i, :, k)` are 1-D rows, `T(:, j, k)` is an `m×1` column, and `T(:)` is a column-major column.
- **`T(i, j)` on a Tensor3** folds the pages as in MATLAB: `j` runs over `1:n*p`, and `T(:, :)` is `m×(n·p)`. It used to crash the interpreter.
- **Linear logical and list reads on a Tensor3**: `T(mask)` with a logical vector, `T([3; 4])` (a column), and `T(T > 0)` (a same-size 0/1 Tensor3; there is no rank-3 logical) select in column-major order. The mask form returns a column, as `M(M > 0)` does on a matrix. They used to be errors.
- **`T(i, j, :) = v` and `T(:, j, k) = v`** accept a row or a column of the right length.

### Breaking / behavior changes
- **`T(k) = x`, `T(idx) = v`, `T(:) = v`, and `T(mask) = x` on a Tensor3** now write those column-major elements and keep the tensor. Before, `T(5) = 9` replaced the whole tensor with the vector `[0, 0, 0, 0, 9]`, and `T(:) = v`, `T(end) = x`, and mask writes errored. *Migration:* a script that relied on the replacement should assign a new vector instead (`T = zeros(1, 5); T(5) = 9`).
- **`T(i, j) = x` on a Tensor3** is an error that asks for one or three subscripts, instead of `'T' is not a matrix`.

## 0.3.92

### Breaking / behavior changes
- **Negative zero displays as `0`**, as in MATLAB's value display. Before, `x = -0` printed `x = -0`, `disp(-0)` and `print(-0)` printed `-0`, `[-0, 1]` printed `-0.000000  1.000000`, and `conj(1 + 0j)` printed `1+-0j`. Now:
  - Auto-display, `disp`, `print`, vector / matrix / tensor3 cells, sparse entries, both parts of a complex value (`1+0j`, `0+1j`), struct fields, table cells, the REPL `whos` preview, `format long`, `format commas`, and notebook output and `${x}` interpolation print `0`.
  - The stored value keeps its sign: `1 / -0` and `x = -0; 1 / x` are still `-Inf`.
  - `format hex` still shows the stored bits (`8000000000000000`), as MATLAB's does.
  - printf-style formats are unchanged and follow C and MATLAB: `sprintf("%g", -0)` is `-0`, `%f` is `-0.000000`, `%e` is `-0.000000e+00`, `%d` / `%i` / `%u` are `0`. `${x:%g}` in a notebook is `-0`. Use `x + 0` to clear the sign.
  - Only an exact zero changes. A tiny negative such as `-1e-17` still prints `-0.000000` in a vector, as MATLAB prints `-0.0000`.
  - *Migration:* output that matched a literal `-0` or `-0.000000` from value display now reads `0` / `0.000000`. Use `sprintf` with an explicit format to keep the sign.
- **Plot tick labels that round to zero read `0.0`**, not `-0.0`. plotters places the zero tick of an axis like `-0.3 … 0.3` at about `-2.8e-17`, which printed `-0.0` on SVG, PNG, PDF, and GIF axes (line plots, and imagesc / contour axes). The terminal axis labels its midpoint `0` when it is within `1e-12` of the span (it printed `5.55e-17`), and terminal labels such as `-0.00` read `0.00`. The live viewer's colorbar end labels read `0.0` instead of `-0.0`. The SVG colorbar already did this. HTML (Plotly) ticks already read `0`.
- REPL `whos` preview of a complex vector with a negative imaginary part prints `1.0000-2.0000j` instead of `1.0000+-2.0000j`.

## 0.3.91

### Performance
- **Faster interpreted loops, measured on the Viterbi decoder.** The `viterbi` decoder in `comm/viterbi_fec` is script code, not a builtin, so its cost is the interpreter's cost per statement. Release build, 4 cores, rate 1/2 K = 7 (171, 133), Eb/N0 = 3 dB, whole-frame traceback (`perf/viterbi_perf.sh`):

  | bits | decision | 0.3.89 decode | 0.3.91 decode | peak RSS (both) |
  |---|---|---|---|---|
  | 10,000 | soft / hard | 0.073 / 0.067 s | 0.043 / 0.042 s | 24 MB |
  | 100,000 | soft / hard | 0.77 / 0.76 s | 0.45 / 0.43 s | 163 MB |
  | 1,000,000 | soft / hard | 7.56 / 7.58 s | 4.69 / 4.60 s | 1.55 GB |

  Decoded bits are identical (`crates/rustlab-script/tests/viterbi_decoder.rs` checks them against a Rust reference and against checksums recorded with 0.3.89). The `comm/viterbi_fec` render goes from 2.9 s to 2.6 s, with byte-identical output. Peak memory is the script's own 64 × L branch-metric and decision arrays and does not change.
  - A `Value` is 80 bytes instead of 272. The `StateSpace` matrices are boxed; every return, temporary, and argument copied the full size.
  - An index whose subscripts are only literals, `:`, operators, ranges, and existing variables no longer binds and removes `end` (a key allocation and two variable-table updates per index).
  - `M(i, j)` and `M(:, j)` of a real matrix read the element or column directly. A position list (`v(P)`, `pm(P0)`) is gathered in one pass. A one-column write (`D(:, t) = …`) stores each row directly instead of copying a one-element slice per row.
  - Same-shape real matrices (`a + b` with two `n×1` columns) are combined in one loop instead of one broadcast row per element.
  - A builtin call no longer scans the integer-aware and impure name lists when no argument is an integer and the call is not inside `parmap`.
- **`perf/viterbi_perf.sh`** times decodes of 1e4, 1e5, and 1e6 bits (soft and hard), reports wall time and peak RSS, and fails if a decoded checksum changes. `perf/bench_viterbi.rlab` (1e4 soft bits) joins `make perf`.

### Breaking / behavior changes
- **`end` after a nested index in the same subscript is the outer array's `end`.** `v(b(1) + end - 1)` and `v(b(1) + end) = x` used to fail with `undefined variable 'end'`, because the inner `b(1)` removed the outer binding. They now index `v` as in MATLAB. *Migration:* none; these forms were errors before.
## 0.3.90

### Added
- **`[r, c, ...] = size(x)`**: one output per dimension, as in MATLAB. With fewer outputs than dimensions the last output is the product of the remaining dimensions (`[r, c] = size(zeros3(2, 3, 4))` gives `c = 12`); extra outputs are 1. Before, any multi-output `size` call was an error.
- **`size`, `numel`, `length`, and `ndims` on strings, structs, and function handles**: a string is a char row (`size("hello")` is `[1, 5]`, `numel` 5); a struct, `@sin`, or a lambda is `1×1`. Before, these were `unsupported type` errors.

### Breaking / behavior changes
- **`size({})` is `[0, 0]`** (was `[1, 0]`), matching MATLAB. A non-empty `{...}` is still `[1, N]`. `numel`, `length`, `isempty`, and `ndims` of `{}` are unchanged (0, 0, true, 2). *Migration:* code that read `size({}, 1)` as 1 now gets 0.
- **The empty string is `0×0`**: `size("")` and `size('')` are `[0, 0]` (before, an error), `numel` and `length` 0, `isempty` true. rustlab has one string type for both quote styles and it acts as a MATLAB char row, so `""` follows MATLAB `''` (`[0 0]`), not MATLAB's string scalar `""` (`[1 1]`).
- **`length` and `numel` of a string count characters, not bytes**: `length("héllo")` is 5 (was 6), matching `s(k)` indexing, which is by character. ASCII strings are unchanged.
- **`length` of an empty table is 0**: a table with 0 rows and 2 variables had `length` 2; it is now 0, like every other empty value.
- **`size(x, dim)` past the last dimension returns 1** (`size(zeros(2, 3), 3)` is 1; `size(zeros3(2, 3, 4), 4)` is 1), matching MATLAB. Before, it was an error. A `dim` that is not a positive integer (`0`, `-1`, `1.5`) is an error; before, `1.5` was silently truncated to 1. *Migration:* none for valid code; replace a fractional `dim` with an integer.
- Not changed: `size([])` stays `[1, 0]`. `[]` is a zero-length 1-D vector, the same value as `1:0` (`[1 0]` in MATLAB), and making it a `0×0` matrix changes `for`, `sort`, `interp1`, `xcorr`, `diag`, and other builtins that take `[]`. Use `zeros(0, 0)` for a `0×0` matrix.

## 0.3.89

### Added
- **`rustlab-notebook watch` takes several files**: `rustlab-notebook watch intro.md ch2/filters.md demo.rlab` serves those files from one interactive server.
  - The files are browsed like a directory rooted at their deepest common folder. The Contents drawer shows that folder tree (folders collapsed except the one holding the open page), and `/` lists the files. Only the named files are served; an unlisted file next to them is a 404, as is any URL that names a file outside the list.
  - URLs are the path relative to the common folder: `/n/intro`, `/n/ch2/filters`, `/n/demo.rlab`. An old filename-only URL (`/n/filters`) redirects when that name is unique. A URL is looked up in the list and is never opened as a disk path.
  - Pages, prev/next, and the index keep command-line order. The browser opens the first file. A link between two listed notebooks goes to its page; a link to an unlisted file stays as written. A named `index.md` is an ordinary page.
  - Each notebook's file I/O (`load`, `save`, `savefig`, `run`, embeds) is jailed to its own folder, the same as `watch` on that file alone. The common folder is not the jail, because it can be much wider than intended (`~/a/x.md ~/b/y.md` would expose the home directory). `--jail-root DIR` widens it.
  - Live reload covers every listed file. The folder of each file is watched non-recursively; the common folder is not watched as a tree.
  - `--editable` and `--annotate` write only the listed `.md` files, with the same loopback Host and Origin checks.
- **Glob patterns in `watch` arguments**: `rustlab-notebook watch 'course/**/*.md' 'labs/*.rlab'` expands quoted patterns itself, so they work without shell globbing (and `**` works in shells that lack it). `*`, `?`, and `[...]` (`[!...]` / `[^...]`, ranges) match within one folder name; a whole `**` segment matches any number of folders.
  - Each pattern's matches are sorted by path and take the pattern's place in the argument list, so order between arguments is kept. Duplicates across patterns and literal paths are served once, at their first position.
  - A pattern collects only `.md` and `.rlab` files; other files and folders it matches are skipped (a literal non-notebook is still an error). Wildcards skip hidden names unless the pattern segment starts with `.`. A `**` walk also skips `target` and `node_modules`, and does not enter symlinked folders, so a link back up the tree cannot loop.
  - A pattern with no matches is an error that names it (exit 2). An argument that names an existing path is literal even if it contains `[` or `*`. A pattern with `--obsidian` / `--output` exits 2.
  - Shell-expanded globs arrive as literal paths and work as before. The jail is unchanged: each file's own folder.
- **`.rlab` scripts in `watch`**: a listed script is a read-only page titled with its file name, holding one code cell with the whole script, so its output and plots show and refresh on save. ▶ Run works. It has no cell editor, write-back, annotate, or git comparison; `/save` and `/annotate` refuse it.

### Breaking / behavior changes
- **`rustlab-notebook watch demo.rlab`** (one script) now runs the script as a code cell. Before, the script text was rendered as Markdown prose and never ran. *Migration:* none needed; to show a script as text, put it in a ` ```text ` fence in a `.md` notebook.
- **`watch` with several paths**: a missing path, a directory among other paths, or a file that is not `.md` / `.rlab` exits with code 2 and a message before any server starts. Several paths with `--obsidian` or `--output` also exit 2, because the re-render-on-save mode takes one directory. One path behaves as before.

## 0.3.88

### Breaking / behavior changes
- **Sparse `chol(S)` returns MATLAB's sparse factor `R` (`R' * R = S`) instead of a factor handle.** All of MATLAB's forms work: `R = chol(S)` (errors if `S` is not positive definite), `[R, p] = chol(S)` (no error; `p = 0` or the failed pivot, and `R` is the `(p−1)×n` partial factor), `[R, p, P] = chol(S)` (fill-reducing `P`, `R' * R = P' * S * P`), `[R, p, q] = chol(S, "vector")` (`R' * R = S(q, q)`, `q` a `1×n` row), `"matrix"`, and `"lower"` / `"upper"` in any order. Complex Hermitian positive definite matrices work. Only the chosen triangle is read. Dense `chol` is unchanged, except that `[R, p, P] = chol(A)` on a dense matrix now names `chol(sparse(A))` in its error.
  - *Migration — `F = chol(S); x = solve(F, b)` now errors* (`solve` gets a sparse matrix) and the message lists the replacements. Use one of:
    - `x = S \ b` — one solve.
    - `dS = decomposition(S, "chol"); x = dS \ b` — factor once, solve many; this is the old handle's behaviour and speed (41³ Poisson: factor 6.4–6.6 s vs 6.5–6.8 s, 0.06 s per solve), and a real factor now also takes a complex `b`.
    - `[R, p, P] = chol(S); x = P * (R \ (R' \ (P' * b)))` — MATLAB's idiom with the factor; about 0.32 s per solve at 41³ (`R' \ y` runs on `R` without forming the transpose), so a `decomposition` (0.05 s) is still the faster choice for repeated solves.
  - `chol(S, "nd")` (or `"amd"`, `"natural"`, `"auto"`) with one output now errors; an ordering selects `P`, so use `[R, p, P] = chol(S, "nd")`. To read a factor's size, use `nnz(R)` instead of printing the handle.
  - One- and two-output `chol(S)` factor `S` in its own order, as MATLAB does, so on a 3-D grid `R` can be several times larger than the permuted factor (25³: 9.4 M entries vs 2.0 M); ask for `P` when size matters.
  - `R` is a COO sparse matrix with complex entries, 32 bytes per entry against 16 in the internal factor (41³: 509 MB vs 255 MB). `lu(S)` handles and `solve(F, b)` with them are unchanged.
- **The product of two sparse matrices is sparse**, as in MATLAB (`S1 * S2`, `R' * R`, `P' * S * P`). It used to be dense. Values are the same; `issparse` is now true, and code that relied on a dense result should call `full(...)`.
- **Sparse `A \ b` on a diagonal or triangular matrix** (every diagonal entry stored) uses substitution, as MATLAB checks first. Results can change in the last digits against the Cholesky or LU used before. A zero on the diagonal keeps the old path.

### Added
- **`decomposition(A [, type])`** with `dA \ b` — MATLAB's factor-once object. `type` is `"auto"` (default; the factor `\` would use, including the `pin_dirichlet` reduction), `"chol"` (with `"upper"` / `"lower"`), `"lu"`, or `"qr"` (dense). `dA.Type`, `dA.MatrixSize`, `class(dA)`; `b / dA` for `"chol"`; `solve(dA, b)`. Sparse and dense matrices.

### Performance
- **Fused `A' \ b` and `A.' \ b`** for a triangular or diagonal sparse `A` with a full diagonal held in a variable (such as `chol`'s `R`): the substitution runs on `A`'s rows, conjugated for `'`, without forming `A'`, and gives the same result bit for bit. Other matrices transpose as before. At 41³, `R' \ y` 0.9 s → 0.16 s and one `P * (R \ (R' \ (P' * b)))` solve 0.92–1.09 s → 0.32 s; peak memory with `[R, p, P] = chol(S)` 1,044 MB → 801 MB.
- Sparse `A'` / `A.'` is a counting sort (31³ `chol` factor, 4.9 M entries: 1.8 s → 0.2 s). Sparse `S \ b` with `S` in the workspace no longer copies `S` first. Sparse-to-CSC conversion skips an intermediate copy and the per-column sort when rows are already sorted. `S \ b` on 3-D Poisson matrices is unchanged (41³ best of 5: 6.13 s vs 6.25 s). Measurements in `docs/sparse_solve.md` and `perf/sparse_chol_phase4.rlab`.

### MATLAB differences
- `[R, p, P] = chol(S)` uses rustlab's automatic ordering (nested dissection or natural, by predicted fill), not AMD, so `P` and `R` differ from MATLAB's; the identities hold. An ordering name as an extra argument (`"nd"`, `"amd"`, `"natural"`) is a rustlab extension.
- `decomposition` has no `CheckCondition` option, `rcond`, or `isIllConditioned`; singular and ill-conditioned dense factors warn on each solve, as `\` does.

## 0.3.87

### Added
- **`pcg`** — preconditioned conjugate gradients for Hermitian positive definite systems, MATLAB's signature and semantics: `x = pcg(A, b, tol, maxit, M1, M2, x0)` and `[x, flag, relres, iter, resvec] = pcg(...)`. Defaults `tol = 1e-6`, `maxit = min(n, 20)`, `[]` takes a default. `A` is a matrix or a handle `afun(x) = A*x`; `M1`, `M2` are matrices (`M = M1*M2`; triangular and diagonal ones are solved by substitution, others factored once) or handles `mfun(r) = M \ r`. `flag` is 0 converged, 1 `maxit`, 2 preconditioner not finite, 3 stagnated, 4 breakdown; a run that does not converge returns its best iterate. `x` is `n×1`. With fewer than two outputs `pcg` prints MATLAB's line — `pcg converged at iteration N ...` on stdout, or `warning: pcg stopped at iteration N ...` on stderr — and asking for `flag` prints nothing. Complex Hermitian `A` works. `A \ b` is unchanged and stays a direct solve.
- **`ichol`** — incomplete Cholesky of a sparse Hermitian positive definite matrix, MATLAB's options: `opts.type` `"nofill"` (IC(0), default) or `"ict"` with `opts.droptol`, `opts.michol = "on"` (row sums kept), `opts.diagcomp` (factor `A + α·diag(diag(A))`), `opts.shape = "upper"`. Returns a sparse lower `L` with `L*L' ≈ A`; reads the lower triangle; a nonpositive pivot is an error.
- 41³ 3-D Poisson (68,921 unknowns, `tol = 1e-8`, release build): sparse `A \ b` 5.4 s; `pcg` 0.11 s unpreconditioned (147 iterations), 0.16 s with `ichol` (48 iterations), 0.14 s with `michol` (39). Table in `docs/sparse_solve.md` § Iterative solves; script `perf/sparse_pcg_phase3.rlab`.

### MATLAB differences
- `ichol(A, struct("michol", "on"))` on a complex matrix is an error (the dropped entries cannot keep a complex diagonal real).
- `[x, flag] = h(A, b)` with `h = @pcg` returns one output, as for every function handle in rustlab (handles are called with one output); call `pcg` by name for several outputs.

## 0.3.86

### Breaking / behavior changes
- **Sparse `A \ b` and `spsolve` return an `n×1` column**, as MATLAB's `\` does (dense `\` already did). They returned a 1-D vector, so `A * x` failed with "cannot multiply matrix by row vector". A 1×1 system still gives a scalar; `solve(F, b)` is unchanged.
  - *Migration — what changes for a result `x`:*
    - `x'`, `x.'`, `transpose(x)` used to make a column; they now make a **row**. `A * x'` errors, and worse, **mixing with a row silently broadcasts**: `norm(x' - y)` with a column `y`, or `zeros(1, N) - x`, gives an `N×N` matrix and a wrong number instead of an error. Drop the transpose (or use `x(:)` on both sides).
    - `size(x)` is `[n, 1]` (was `[1, n]`); code reading `size(x, 2)` as the length should use `numel(x)` or `length(x)`.
    - `for v = x` now errors ("cannot iterate over a n×1 column"); loop over `x.'` or `1:numel(x)`.
    - `x(k)`, `x(:)`, `reshape(x, ny, nx)`, `length(x)`, `numel(x)`, `plot(x)`, and `A * x` work as before (`A * x` used to error). `[x; 1]` now concatenates (it used to error).
  - `rustlab_em` lesson scripts and notebooks need no change (checked: all 27 solver scripts and 18 notebooks). In this repo, `examples/pde/laplacian.rlab`, `examples/sparse/sparse_complex.rlab`, `docs/examples.md`, and the `laplacian` / `sparse_complex` notebooks were updated.
- **Auto sparse LU ordering** (`spsolve`, sparse `\` on a non-symmetric matrix, `lu(S)`) is now nested dissection or the natural order by predicted fill of the `A + A^T` pattern, the rule Cholesky got in 0.3.85, and the matrix's `ordering_hint` is no longer consulted. It replaces basic minimum degree (no hint) and the natural order (`laplacian_*`). Results change in the last digits. `rustlab_em` Lesson 10: the `fdfd_2d_tmz.rlab` solve goes from 6.9 s to 0.23 s (script 7.1 s → 0.35 s), `fdfd_pml_demo` 2.6 s → 0.27 s, `fdfd_resonator` 1.5 s → 0.77 s; results agree with 0.3.84 to 3e-14 relative (see `dev/plans/sparse_spd_solve.md`). `"amd"`, `"identity"`, and `"nd"` still force an ordering.

### Documentation
- `docs/functions.md` (`\`, `spsolve`, `chol` / `lu` / `solve`, `pin_dirichlet`, `linsolve`, `laplacian_eps_3d`), REPL help (`mldivide`, `linsolve`, `spsolve`, `chol`, `lu`, `solve`, `pin_dirichlet`, `laplacian_eps_3d`), `docs/sparse_solve.md`, and `docs/quickref.md` describe the 0.3.85–0.3.86 solver: the dispatch order, orderings, `n×1` results, complex `b` with a real `A`, and the planned MATLAB-style sparse `chol`.
- The `sparse_solve` and `sparse_scaling` notebooks were rewritten: `sparse_scaling` now measures dense, natural, minimum-degree, and automatic orderings when it renders (2-D to 200×200, 3-D to 25³) instead of quoting 0.3.x timings, and `sparse_solve` covers `\`, pinned operators, orderings, and complex right-hand sides. The `examples/sparse/sparse_solve.rlab` and notebook "indefinite" example was `-L + 0.5 I`, which is positive definite; it is now `-L − 0.5 I`.

## 0.3.85

### Added
- **Fast sparse `\` and `spsolve` on `pin_dirichlet` operators.** When a square sparse `A` is not Hermitian, the auto path now removes the rows whose only nonzero is the diagonal (what `pin_dirichlet` writes): those unknowns are `b(k) / A(k, k)`, their columns move to the right-hand side, and when the remaining block is Hermitian it is solved by sparse Cholesky. MATLAB's sparse `\` (UMFPACK) removes singletons the same way. Every path is still a direct solve. `rustlab_em` Lesson 18 `irregular_capacitor_3d.rlab`: the 41³ sphere solve goes from 27.4 s to 1.3 s and the L block from 6.4 s to 0.1 s; the four Lesson 18 scripts from ~38 s to 2.05 s (see `dev/plans/sparse_spd_solve.md`).
- **`"nd"` ordering** (nested dissection) for `spsolve`, `chol`, and `lu`.
- Sparse `A \ b` and `spsolve(A, b)` with a real `A` and a complex `b` solve the real and imaginary parts (they used to error "real factor cannot consume a complex b"). `solve(F, b)` on a handle is unchanged.

### Breaking / behavior changes
- **Auto Cholesky ordering** (sparse `\`, `spsolve`, `chol(S)`) is now nested dissection or the natural order, whichever predicts the smaller factor. It used to be the natural order for `laplacian_*` matrices and basic minimum degree otherwise. Results change in the last digits (about 1e-15 relative); a band matrix keeps the natural order. `"identity"` / `"natural"` and `"amd"` still force those orderings.
- **`pin_dirichlet` systems** solved with sparse `\` or `spsolve(A, b)` take Cholesky instead of LU, with the same last-digit changes, and the pinned values come back exactly `b(k) / A(k, k)` at any `"scale"` (an unscaled identity row next to `1/h²` stencil entries used to drift by up to ~1e-7 under LU). `spsolve(A, b, "lu")` is unchanged. `chol(A)` on such an operator is still wrong to use (it reads the upper triangle only); use `\` or `spsolve`.
- **`spsolve(A, b, "cholesky")` errors when `A` is not Hermitian** (and the singleton reduction does not leave a Hermitian block). It used to read only the upper triangle and return a wrong answer. A `pin_dirichlet` operator is accepted.

Sparse LU ordering, dense `\`, and `solve(F, b)` are unchanged.

## 0.3.84

### Changed
- **`ci` Cargo profile** (`cargo test --profile ci`): the dev profile at `opt-level = 2` with `debug = "line-tables-only"`, debug assertions, and overflow checks. The `cargo-test` workflow runs the workspace tests with it; the FDTD and array-storage tests that took over 12 minutes at `opt-level = 0` take under one. Plain `cargo test` is unchanged.
- **CI caches** use `Swatinem/rust-cache` and are saved only from `main` (`cargo-test`, `validate-notebooks`, `notebook-budget`). Pull requests restore the `main` cache and no longer save their own.
- **Notebook git-diff test fixtures** run `git` with `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_CONFIG_NOSYSTEM=1`, so a developer's global config (commit signing) no longer stalls or fails them.

No change to scripts, notebooks, or rendered output.

## 0.3.83

### Added
- **Notebook theme files.** A TOML file `NAME.toml` with `inherits` (a builtin or another theme file; default `mocha`), `[palette]`, `[colors]` (any of the 33 roles plus the watch-only `shadow`, `scrim`, `banner_bg`, `banner_text`), `[typography]` (system font stacks, size, line height, measure), `[shape]`, and `[space]`. Values follow a closed grammar (hex or palette name, font family lists ending in a generic family, lengths in `px` / `rem` / `em` / `ch` / `%`); anything else, including `url()`, `@import`, and `;}`, is an error naming the file and key. Unknown keys are errors. Inheritance cycles print the chain. Files are found in `<project>/themes/` (next to the nearest `rustlab.toml`, or its `[notebook] theme_dir`) and `$XDG_CONFIG_HOME/rustlab/themes/`; builtin names always win. See `docs/notebooks.md` § Theme files.
- **`--theme-file PATH`** on `rustlab-notebook render` and `watch`. `-t` / `--theme` also takes a theme-file name.
- **Frontmatter `theme: NAME`** picks a theme per notebook (a name, never a path), in HTML, Markdown SVG plots, JSON, and `watch`.
- **Project config `rustlab.toml`.** The nearest ancestor of the notebook (stopping at `$HOME`) is read for `[notebook] theme` and `[notebook] theme_dir`; other keys warn. Precedence: `--theme` / `--theme-file` > frontmatter > `rustlab.toml` > `~/.rustlabrc` / XDG > `mocha`.
- **`rustlab-notebook theme list | show | check`.** `check` prints the WCAG contrast table for a theme name or file and exits 1 on a failing pair or an invalid file.
- **`render --theme-contrast=warn|error`.** `warn` (default) prints each failing pair and renders; `error` exits 1 before writing. `--strict` still means cell errors only.
- **Contrast checker** `rustlab_plot::contrast`: one list of text (4.5:1) and UI (3:1) pairs for notebook HTML, `watch` chrome, and PDF, used by the builtin tests and by `theme check`.
- **Watch chrome tokens** `--rl-shadow-color`, `--rl-scrim`, `--rl-banner-bg`, `--rl-banner-text`, declared by `notebook watch` pages only. Menu, source-pane, drawer, and comment-popup shadows, the drawer scrim, and the disconnected banner read them, so a theme file reaches every colour of the watch page.

### Breaking / behavior changes
- **`[notebook] theme` in `~/.rustlabrc` accepts any theme name.** A name that is not a builtin used to abort with an invalid-value error; it is now looked up as a theme file when a render needs it, and an unknown name is reported then, naming the rc file. A name must be lowercase letters, digits, `-`, and `_` (a builtin in any case or alias is still accepted). `[plot] theme` still takes only the four builtins.
- **Legibility fixes** from a WCAG audit of the four builtins (HTML, watch chrome, and PDF; every other pair already passed):
  - the ⋯ menu button's text was 3.48:1 on Latte at `opacity: 0.72`; it is now `0.85` (4.63:1 Latte, at least 6.96:1 on the dark themes);
  - a stale cell (an edited cell waiting for its re-run) at `opacity: .65` was 4.38:1 on Frappé and 3.10:1 on Latte; it is now `0.85` (6.34:1 Frappé, 4.91:1 Latte);
  - form-field boundaries (widget number inputs, the watch compare-ref field, the inline cell editor) used the `border` role, 1.17–1.59:1 against the page, menu, or code panel; they now use `text_dim` mixed 75% into the page, at least 3.04:1 against page, menu, and code panel.
  The number-input change is one line of every rendered HTML stylesheet; regenerate committed HTML if you pin bytes. Markdown, LaTeX, PDF, and JSON output are unchanged. With no theme selected, rendered HTML is otherwise byte-identical to 0.3.82.
- **Watch page shadows and banner** are written as `color-mix(in srgb, var(--rl-shadow-color, #000000) N%, transparent)` and `var(--rl-banner-bg, #aa2233)`; they paint the same pixels as before. The comment popup rule (in every HTML page that shows comments) changes the same way.

## 0.3.82

### Performance
- **Logical arrays and elementwise `max` / `min`.** `L(:)` and linear reads of a logical array copy bytes in column-major order instead of looking up each element; a logical (or numeric) right-hand side written into a logical region (`D(t, :) = d(:)`, `L(rows, cols) = M`) is written straight into storage (`LogicalArray::column_major_bytes`, `gather_column_major`, `set_region`). Two-argument `max` / `min` of real-stored arrays is one select per element. Results are unchanged (the Viterbi notebook rendered byte-identical before the notebook edits below); one Viterbi decode of 400,000 bits went from 0.66 s to 0.31 s.
- **`comm/viterbi_fec` default render** 11.4 s → 2.7 s (release build, 4 cores; 11.6–20.4 s → 5.8 s on CI runners), peak memory 255 MB → 300 MB.

### Breaking / behavior changes
- **`comm/viterbi_fec`** decodes coded frames of 1,000 bits instead of 10,000 (many short frames side by side cost far fewer trellis steps), encodes all frames of a point in one `conv_encode` call, and stops a BER point after 40,000 bits once it has 300 errors; points below a BER of 7.5e-3 still get 400,000 bits. The hard-vs-soft section reuses the soft rate-1/2 points of the main sweep and simulates only the hard-decision curve. The random draws differ, so the figures move within their noise: Eb/N0 at 1e-4 is 3.11 / 3.26 / 3.82 / 4.46 dB for rates 1/3, 1/2, 2/3, 3/4 (was 3.04 / 3.33 / 3.91 / 4.31), coding gains 5.29 / 5.13 / 4.58 / 3.93 dB (was 5.35 / 5.06 / 4.48 / 4.08), and the soft / hard crossings are 3.26 / 5.53 dB, a 2.27 dB soft-decision gain (was 3.54 / 5.80 dB, 2.25 dB). The uncoded curve and the one-frame burst example are unchanged.

## 0.3.81

### Breaking / behavior changes
- **`length` of an empty array is 0.** `length(X)` (and its alias `len`) returned the largest dimension even when another was 0, so `length(zeros(4, 0))` was 4 and `length(S(:, []))` on a 4×5 sparse matrix was 4. MATLAB returns 0 whenever `isempty(X)`, else `max(size(X))`, and rustlab now does too, for dense, complex, logical, integer, `Tensor3`, and sparse arrays. Non-empty arrays are unchanged, and `numel`, `isempty`, and `size` already agreed with MATLAB. Migration: a script that used `length` of an `m×0` or `0×n` array as a row or column count should use `size(X, 1)` or `size(X, 2)`.

## 0.3.80

### Added
- **Notebook run-time budget.** `make notebook-budget` (`dev/notebook-budget.py`) renders every notebook in the repo (`examples/notebooks/`, `docs/` pages with rustlab cells, notebook test fixtures, `README.md`) with default settings in a release build, prints wall time and peak memory, and fails when one takes longer than 20 s (`NOTEBOOK_BUDGET=S` to change). The `notebook-budget` CI workflow runs it on every pull request and writes the table to the job summary. The target is a few seconds per notebook; 10 s is the "slow" line, and the budget is twice that so runner variance does not flake.

- **Indexed assignment into logical arrays.** `L(1, 1) = true`, `L(:, k) = expr`, `L(rows, cols) = M`, `L(idx) = v`, and `L(L) = false` keep `L` logical, as in MATLAB. A number is stored as true when nonzero; `NaN` and complex values are errors. A write past the end grows the array with `false` (a row along its columns, a column along its rows, both dimensions with two subscripts); one index past the end of a matrix that is not a vector is an error. A new variable first written with a logical value is logical (`x(3) = true`). Before, every write into a logical array was refused.

### Fixed
- **`D(:, t) = b > a` works again.** Since 0.3.67 a comparison is a logical array, and an indexed assignment into a numeric target rejected it (`right-hand side must be scalar, complex, vector, or matrix; got logical`). The Viterbi notebook had seven failing cells because of it. A logical right-hand side now stores 0/1 and the target stays double, as in MATLAB. A one-row logical is a 1-D vector there, as in arithmetic, so it fills a column or a row.
- **Empty sums are `+0`, not `-0`.** Rust's `f64` sum starts from `-0.0`, so `norm(zeros(1, 0), "fro")`, `norm(zeros(0, 3), 1)`, `norm(zeros(3, 0), Inf)`, sparse-vector norms, and sparse `norm(S)` of a matrix with no stored entries printed `-0`. Float sums in the builtins, DSP, and linear-algebra code now go through `rustlab_core::Sum0`, which starts from `+0.0` (MATLAB); any sum with a nonzero term has the same bits as before.
- **Real data stays real-stored** through `'` (conjugate transpose of complex storage whose imaginary parts are all `+0`), `convolve` of real inputs, `repmat` of a real input, multi-row matrix literals of real entries (`[1 1; 1 0]`), and two-argument `max` / `min` of real arrays. Values are unchanged; before, `C0(1, :) = sym'` promoted all of `C0` to complex storage (the conjugate flipped `+0` imaginary parts to `-0`), and every later product and comparison on it paid for complex arithmetic.

### Performance
- **Near-to-far accumulation is one pass per step for every armed frequency**, not one pass per frequency. Bit-identical (a golden-hash test pins the old accumulator); a 4-frequency `fdtd_ntff` on the patch mesh steps about 25% faster.
- **Slow notebooks** (release build, 4 cores): `patch_antenna` 47 s → about 5.5 s, `fdtd_sweep` 36 s → about 5 s, `dielectric` 2.6 s and 3.0 GB → 0.08 s and 33 MB, `comm/viterbi_fec` 64 s (once its cells ran again) → 10 s.

### Breaking / behavior changes
- **`examples/notebooks/patch_antenna.md` and `examples/pde/patch_antenna.rlab`** share one script. The default `preset = "quick"` (one substrate cell) now uses 4 mm of air beside the ground instead of 10 mm, a modulated pulse with `tau = 1/f0` instead of `1/(2 f0)`, and 4,500 lossless and 3,500 lossy steps instead of 11,000 each. The shorter pulse put 8.5% of its peak spectrum at DC, and the static field it left on the near-to-far box kept the surface tail near the 1e-3 refusal limit for thousands of steps; the longer pulse has 0.005% at DC, and the tails are 1.4e-4 (lossless) and 3.9e-4 (lossy). `"full"` is unchanged: 10 mm, `tau = 1/(2 f0)`, 16,000 and 8,000 steps. The notebook used to run the full mesh with 16,000 steps twice; it now defaults to quick and documents `"full"`. The quick dip (2.3577 GHz), |S11| (0.610 lossless, 0.336 lossy), directivity and gains (6.92 / 6.92 / 4.90 dBi, lossy G 3.79 dBi), F/B (12.9 dB), and efficiency (0.486) are unchanged; the pattern integral moves from 0.9991 to 0.9990 of the flux and the power balance from `4e-9` to `1e-4` (gate `1e-2`). The lossy far field is evaluated at broadside only (the efficiency and dBi values it reads do not depend on the angle grid), and the lossy band is taken from the lossy record's own frequency grid.
- **`fdtd_sweep`** gains `quick` / `full` presets. Quick (default): one substrate cell, 4,500 steps, widths 28:8:44 mm, 10 mm of air above and below the board and 4 mm beside the ground, the shared pool. The sweep reads only S11, and on this mesh 20 mm / 10 mm of air give the same resonances to 0.1 MHz. Full: the previous two-cell, 8,000-step, five-width sweep with the patch notebook's 20 mm / 10 mm air. Quick resonances are 2.3815 / 2.3577 / 2.3418 GHz against the TL model's 2.3733 / 2.3559 / 2.3436 GHz (+0.35%, +0.08%, −0.08%).
- **`comm/viterbi_fec`** decodes each BER point's 40 frames in one call to a new `viterbi_frames` (path metrics as a 64 × F matrix, decisions in a logical array: peak memory 930 MB → 270 MB). The single-frame `viterbi` used in the explanation is unchanged. Frame and bit counts are the same, but each parmap task now draws one point's frames, so the BER tables and the coding-gain figures move within Monte Carlo noise (coding gain at 1e-4 within 0.25 dB; soft-decision gain 2.17 → 2.25 dB). Regenerate any committed render.
- **`dielectric`** checks the `eps = 1` identity with `norm(A_eps_unit - A_lap, "fro")` on the sparse matrices instead of densifying both (10,000 × 10,000).

## 0.3.79

### Fixed
- **Smith chart grid is exact.** The constant-x arcs were a 96-point circle clipped to the disk. The x = ±0.2 arcs kept about six vertices and stopped up to 0.3 short of the rim, and every arc's clip gap was drawn in SVG/PNG/PDF as a straight stroke to the frame's lower-left corner. Each arc now runs from Γ(jx) on the unit circle to Γ = 1, sampled from Γ = (z − 1)/(z + 1); constant-r circles meet the real axis at (r − 1)/(r + 1).
- **SVG / PNG / PDF lines leaving the view.** plotters clamps an off-view or `NaN` vertex onto the plot frame. A trace that left the axes was drawn along the frame, and a `NaN` gap became a line to the corner. Lines are now broken at `NaN` and clipped to the axes, and off-view scatter points are not drawn, as in MATLAB. The terminal and the live viewer also break lines at `NaN`.
- **`smith` of Z/Y/T/ABCD data.** `smith(s2z(s))` plotted the Z values as reflection coefficients. It is now an error that names the conversion back (`smith(z2s(net))`).
- **`smith` of a single value** is drawn as a marker. A one-point line drew nothing in any backend.
- **`marker` and `smith_circle` left `hold on`.** The next `plot` was drawn on top of the Smith chart. Both now restore the caller's hold state, and `marker` updates an HTML figure or the viewer like the other plot calls.
- **Viewer: equal-aspect panels with explicit limits** were cropped top and bottom in a wide window (egui_plot shrank the y range). The limits are widened to the window's aspect instead.
- **Examples.** `examples/notebooks/fdtd_port.md` and `examples/pde/fdtd_port.rlab` plotted every FFT bin up to the grid's Nyquist frequency (about 237 GHz), where the 1 ns pulse has no energy, so the "matched pillar near the centre" chart was a tangle; they now plot DC to 1 GHz for the 25, 50, and 100 ohm pillars with their DC values (−1/3, 0, +1/3) marked. Its `rfplot` covered the same full record, so above ~10 GHz it showed a 0 dB plateau and a comb of dips that were noise; it now shows the same 1 GHz band. The amplifier examples no longer claim that `struct.field(k)` parses as a function call. `examples/notebooks/sparameters_intro.md` drew the S21 "locus" of an amplifier (|S21| ≈ 3) squashed along the bottom edge; it now plots S22 and explains why transmission terms do not belong on the chart.

### Added
- **Labelled Smith chart grid.** r values (`0.2` … `5.0`) along the real axis and x values (`+j0.2` … `-j5.0`) around the rim, in SVG/PNG, LaTeX/PDF, HTML, the viewer, and animations. Grid and label colours follow the plot theme (labels at least 4.5:1 contrast). Small subplots keep only `1.0` and `±j1.0` so labels never collide.
- **`smith` under `hold on`** adds traces to an existing Smith chart, as MATLAB `smithplot` does.
- **`marker(..., "Color", c)` and `smith(..., "Color", c)`** — MATLAB-style colour: a name or letter, `"#rrggbb"`, or an `[r g b]` triplet in [0, 1]. A bad colour or unknown option is an error. The FDTD port example colours each DC marker like its trace.
- **`smith` warns** when values fall outside the chart: `smith: warning: 6 of 6 S21 values lie outside the chart (largest |Γ| = 3.200) and are clipped`.

### Breaking / behavior changes
- **Smith charts look different.** The grid is drawn by each backend instead of as 17 dashed line series, so `smith(...)` now leaves only the data in the subplot's series (scripts that counted series or matched grid colours see 1 series per trace instead of 17 + traces). The panel has no Cartesian axes, ticks, axis titles, or rectangular grid; the legend sits beside or below the chart. The view is ±1.15 (HTML, viewer) instead of ±1.1, and the SVG backend sizes its margin in pixels for the labels. Committed Smith chart SVGs change; re-render them.
- **Smith chart text in SVG/PNG/PDF scales with the chart.** Grid labels and legend entries are about 20 px on a 900 × 500 panel (they were 11 and 14 px, about 4 and 5 pt once LaTeX set the plot at the text width; now about 7 pt). The chart is a little smaller to leave room for them.
- **`smith_circle` on a Smith chart draws only the arc inside |Γ| = 1.** A stability circle wholly outside the chart (the unconditionally stable case) now draws nothing instead of fragments in the corners of the view; check `min(abs(cs) - real(rs)) > 1` instead. Off a Smith chart the full circle is still drawn.
- **`plot` after `smith` autoscales.** The unit-disk limits and equal aspect that `smith` set are dropped when another plot replaces the chart.

## 0.3.78

### Fixed
- **`S(:, k)` and `S(k, :)` on a sparse matrix no longer densify the whole matrix.** 0.3.74 kept `S(rows, cols)` sparse, but a selection of one row or one column still built a dense copy of `S` before slicing, which asked for ~76 GB on the 41³ operator in `rustlab_em`. The line is now filled from that row's or column's stored entries (O(nnz) time, memory the size of the result). Results and shapes are unchanged: `S(:, k)` is a dense `N×1` column, `S(k, :)` a dense row, and one element a scalar.
- **Empty sparse selections are empty sparse matrices, and `numel` / `length` accept sparse values.** `S(:, [])` is an empty sparse `m×0`, `S([], :)` a `0×n`, and `S([], [])` a `0×0`, as in MATLAB. All-false logical masks behave the same way in either position. `S(k, [])` and `S([], k)` used to be dense `1×0` / `0×1`; they are now sparse of that shape. `numel` and `length` used to reject every sparse matrix and sparse vector ("unsupported type sparse"); they now return `rows·cols` and `max(rows, cols)`. A bad subscript on a sparse matrix (`S(5, 1)`, `S(0, :)`, `S(1.5, 2)`) now gives the same error text as on a dense matrix (`index 5 out of bounds (size 4)` instead of `index (5,1) out of bounds for 4×5 sparse matrix`).

### Added
- **`isempty(x)`.** True when any dimension is 0 (`numel(x) == 0`) or `x` is the empty string. Works on dense, sparse, logical, integer, string-array, and table values. `isempty(S(:, []))` is true.

### Documentation
- **`pin_dirichlet` and writing `b` afterwards.** With the default `"scale", "auto"`, a pinned row holds `d_k` on the diagonal and `b(k) = d_k · value`. A script that pins and then writes its own `b` on pinned rows (`b(k) = 1` to drive one conductor) gets a pinned value of `1 / d_k` instead; in `rustlab_em` Lesson 15 the capacitance C′ came out about 13.7× too low. Such scripts should pin with `"scale", 1` or write `b(k) = A(k, k) · value`. The default is unchanged. Noted in `docs/functions.md`, `docs/quickref.md`, `AGENTS.md`, and `help pin_dirichlet`.

## 0.3.77

### Fixed
- **`plot` over `quiver`, `contour`, `streamplot`, or `imagesc` is drawn in SVG, PNG, and PDF.** A panel holding one of those overlays took a separate render path that drew the field and never its line, stem, bar, or scatter series, so `hold on; plot(cos(t), sin(t))` over a `quiver` was missing from the saved file with no warning (`rustlab_em`'s `stokes_loop.svg` shipped without its loop). The live viewer rasterises those panels through the same path and lost the series too. Series are now drawn on top of the overlays, with a legend when one is labelled. Without a heatmap, the axes grow to include the series, as MATLAB's `hold on` does; a heatmap keeps its cell extent. HTML already drew both and is unchanged. Saved figures that combine a field with `plot` change (the line now appears).

## 0.3.76

### Added
- **`gradient(..., "order", 2)` for 1-D endpoints.** The 1-D `gradient` keeps MATLAB's first-order endpoints `(f(2) - f(1))/h` by default, while the 2-D and 3-D stencils use second-order one-sided boundaries. `"order", 2` (last, after `h` or `x`) uses second-order one-sided endpoints: `(-3f(1) + 4f(2) - f(3))/(2h)` and its mirror, or on coordinates the derivative of the parabola through the first (last) three samples. The interior is unchanged. A quadratic is exact at every sample: on `x = [0.4 0.6 0.8 1.0 1.4 2.0]`, `gradient(x.^2, x)` ends at `1.0` and `3.4`, `gradient(x.^2, x, "order", 2)` at the exact `0.8` and `4.0`. In `rustlab_em` Lesson 15 the first-order ends put the endpoint forces 13–34% off. Needs at least 3 samples. A 2-D matrix accepts `"order", 2` and rejects `"order", 1`. `docs/quickref.md` now states the default endpoint order.

## 0.3.75

### Breaking / behavior changes
- **Reads that MATLAB returns as a column are an `N×1` column.** These used to return a 1-D vector, which `size` reports as `[1, N]`:
  - `x(:)` of a vector, matrix, `Tensor3`, or logical array (column-major order, unchanged);
  - `reshape(x, N, 1)`;
  - `M(rows, k)` that selects one column and more than one row (`M(:, k)`, `D(2:end, 61)`), including a sparse `S(:, k)`, which is a dense `N×1` column;
  - a non-scalar subscript into an `N×1` column (`c(2:3)`, `c(c > 0)`), and an `N×1` subscript into a matrix;
  - `T(:, j, k)` on a `Tensor3`.

  `M(k, :)`, a subscript into a row vector (`v(2:4)`, `v(mask)`), `reshape(x, 1, N)`, and a single element are unchanged. `L * V(:)` now works, and `L * reshape(V, numel(V), 1)` no longer fails with "cannot multiply matrix by row vector". `[fliplr(D(2:end, 61)'), D(:, 1)']` is one row, as in MATLAB.

  **Migration.** The old idiom `x(:)'` (and `M(:, k)'`) was the way to get a column; it now gives a `1×N` row. Remove the `'`:
  - `A * V(:)'` and `A * V(:, k)'` are now a dimension error; write `A * V(:)` and `A * V(:, k)`. For a complex `V` the old form also conjugated the values, so results that went through it change sign in the imaginary part.
  - `b = rho(:)'` passed to `spsolve` still works (any orientation is accepted), but `b = rho(:)` is the idiom. The examples and notebooks in this repo now use it.
  - A column next to a same-length vector is still element-wise (`M(:, 1) + v` has length `N`), but a column next to a `1×N` matrix (`zeros(1, N)`, `x(:)'`) expands to `N×N`, as in MATLAB.
  - `for x = M(:, k)` is an error (as `for` over any `N×1` column already was); the message says to loop over `M(:, k).'`.
  - `arrayfun` and `parmap` accept a column input, and a column return (`r = M(:)`) is still one vector result per call, so their output shapes do not change.
  - `[a, M(:, k)]` with a row `a` is now a dimension error; use `[a, M(:, k).']` or `[a; M(:, k)]`.

## 0.3.74

### Fixed
- **Sparse submatrix indexing no longer densifies.** `S(rows, cols)` on a sparse matrix built the full dense matrix first and then indexed it; for a 41³ Laplacian (`L(fr, fr)` with about 30k free nodes) that asked for 76 GB. A selection with more than one row and more than one column is now gathered from the stored entries in O(nnz + selected entries) and returned as a **sparse** matrix, so symmetric Dirichlet elimination (`A_ff V_f = −A_fp V_p`) with Cholesky works at that size. Subscripts may be vectors, ranges, `end`, `:`, or logical masks, in any order and with repeats.

### Breaking / behavior changes
- **`S(rows, cols)` of a sparse matrix is sparse.** It was a dense matrix. Arithmetic with a dense partner still promotes to dense, and `full(...)` gives the old value. `S(i, j)` is still the element, and a single row or column (`S(k, :)`, `S(:, k)`) is still a dense vector (MATLAB returns sparse there). Migration: wrap in `full(...)` where a dense matrix is needed, for example before `imagesc` or a dense-only builtin.

## 0.3.73

### Fixed
- **`pin_dirichlet` keeps pinned values exact at small grid spacing.** A pinned row was an identity row (diagonal 1) next to stencil entries of size `ε/h²` (`1e8` at `h = 0.1 mm`). The sparse LU then pivoted on the large entries in the pinned column, and a conductor pinned at 1 V came back at `1 ± 1.2e-7` at `h = 1e-4` (`2.4e-11` at `h = 1e-2`). In `rustlab_em` Lesson 18 the energy identity `2U = Q·V0` drifted from 2e-14 to 9e-9. The pinned row is now scaled to the operator's own diagonal, and the same repro is exact at every `h` from 1 to 1e-6.

### Added
- **`pin_dirichlet(..., "scale", s)`.** `s` is `"auto"` (the default) or a positive number used as every pinned row's diagonal; `"scale", 1` gives the old identity rows.

### Breaking / behavior changes
- **`pin_dirichlet` pinned rows are `d_k·e_k`, not `e_k`.** Row `k` of the returned `A` has `d_k = |A(k, k)|` on the diagonal (if that is 0, the largest `|A(k, :)|`; if the row is empty, 1), and `b(k)` is `d_k · value`. Solutions are the same in exact arithmetic and now more accurate; only the last digits of an interior solution can move. A script that reads `A(k, k) == 1` or `b(k) == value` back from the outputs, or reuses `b` with a different operator, will see the scaled values. Migration: pass `"scale", 1` for the old rows.

## 0.3.72

### Added
- **Element-wise `Tensor3` comparisons, logic, and math.** `T > 0`, `R <= a`, `T == U`, `!T`, and `and` / `or` / `xor` work on a `Tensor3` with a scalar or a same-size `Tensor3` partner. So do `abs`, `sign`, `sqrt`, `exp`, `log`, `floor`, `ceil`, `round`, `real`, `imag`, `conj`, `angle`, `mod`, the trig and hyperbolic functions, and two-argument `min(T, s)` / `max(T, s)`. The result keeps the `(m, n, p)` shape. There is no rank-3 logical, so comparisons return 0/1 doubles (as `cat(3, L, L)` already did): mask with `.*`, or gather with `T(find(M))`. `T(M)` with a `Tensor3` mask is still an error. A matrix or vector next to a `Tensor3` is an error, as for `+`. These used to fail with `comparison requires compatible operands` or `unsupported type tensor3`.
- **`find` on a `Tensor3`.** `find(T)` returns column-major linear indices (the `T(:)` order). As in MATLAB, `[r, c] = find(T)` merges the trailing dimensions into `c` (`c = (k-1)*n + j`), and `[r, c, v] = find(T)` adds the values; for three subscripts use `[i, j, k] = ind2sub(size(T), find(T))`.

## 0.3.71

### Added
- **`tan`, `cot`, `sec`, `csc`.** Element-wise tangent and the reciprocal trig functions, complex-aware like `sin` / `cos`. A pole is infinite as in MATLAB: `cot(0)` and `csc(0)` are `Inf`. Scripts that wrote `sin(x) ./ cos(x)` can use `tan(x)`.
- **`asinh`, `acosh`, `atanh`.** Element-wise inverse hyperbolics. A real input outside the real domain gives MATLAB's principal complex value instead of `NaN`: `acosh(0.5)` is `1.0472i`, `acosh(-2)` is `1.317 + πi`, `atanh(2)` is `0.5493 + 1.5708i`, and `atanh(±1)` is `±Inf`. `acosh(x)` replaces the `log(x + sqrt(x.*x - 1))` workaround.
- **`isnan`, `isinf`, `isfinite`.** Element-wise predicates. A scalar gives `true` / `false`; a vector or matrix gives a logical array of the same shape, so `v(isnan(v)) = 0` works. A complex element is `NaN` (or infinite) when either part is, and finite only when both are. Integer values are always finite. A `Tensor3` gives a 0/1 `Tensor3`.

## 0.3.68

### Fixed
- **Linux builds no longer need fontconfig, FreeType, or libstdc++.** plotters' `ttf` text backend pulled `font-kit`, which needed `libfontconfig1-dev` at build time. Without `libfreetype-dev`, `freetype-sys` compiled its bundled FreeType as C++ and linked `-lstdc++`. With clang as `cc` (Ubuntu with GCC 13 plus a GCC 14 `libgcc`), the newest `/usr/lib/gcc/x86_64-linux-gnu/<N>/` had no `libstdc++.so`, and the release link failed with `rust-lld: error: unable to find library -lstdc++`. `rustlab-plot` now uses plotters' pure-Rust `ab_glyph` backend with Liberation Sans 2.1.5 compiled in (SIL OFL 1.1, `crates/rustlab-plot/fonts/`). Building needs only a C compiler and libc headers (`build-essential`, or `gcc glibc-devel` on Fedora) for bundled SQLite and BLAKE3. The README's claim that plotting needs no system libraries is now true, and the README lists those build packages. A new `minimal-linux-build` CI job builds in a bare `ubuntu:24.04` container without g++, pkg-config, or font headers, and fails if `font-kit`, `freetype-sys`, or `yeslogic-fontconfig-sys` re-enter the dependency graph.

### Breaking / behavior changes
- **Plot text uses one bundled font on every OS.** PNG, GIF, and viewer-raster text is drawn in Liberation Sans (Arial/Helvetica metrics) instead of the system's `sans-serif` (Helvetica on macOS, often DejaVu or Noto Sans on Linux, Arial on Windows). The font size is unchanged: the measured em is `size / 1.24`, the same as the old backend and as the SVG `font-size`. SVG files still name `font-family="sans-serif"`, so browsers and Inkscape (PDF) draw SVG text with their own font as before. Label widths now come from Liberation Sans, so the y-label gutter can move by a pixel and, rarely, an axis gets one fewer or one more tick than with your system font. On this Linux test machine (Noto Sans), 87 of the 132 example-notebook SVGs were byte-identical to 0.3.65's. Output is now the same on every machine, so committed SVG/PNG renders should be regenerated once; after that they stop drifting between macOS and Linux.

## 0.3.67

### Fixed
- **Logical arrays in builtins.** Since logical arrays arrived (0.3.56), most builtins rejected them: `mean(m < 0)` was `mean: unsupported type logical`, `reshape(m > 0, 1, 4)` was `cannot reshape logical`, and `heatmap(m < 0)` was `expected matrix, got logical(2x2)`, while `sum(m < 0)` worked. Every numeric builtin now takes a logical array or a scalar `true` / `false` as its 0/1 doubles, as MATLAB does, and returns a double. This covers the reductions (`mean`, `median`, `std`, `var`, `prod`, `cumsum`, `trapz`, `cumtrapz`, `diff`, `norm`, `nnz`, `trace`, `dot`), element-wise math (`abs`, `sqrt`, `exp`, `round`, `floor`, `ceil`, `real`, `imag`, `mod`), `kron`, `inv`, `convolve`, `sprintf("%d", true)`, and the plots (`heatmap`, `imagesc`, `plot`, `stem`, `bar`, `surf`, `contour`, …). Shape functions keep the logical class when every data input is logical: `reshape` (with exactly the requested `m×n`, so `reshape(v, 3, 1)` of a logical row is a `3×1` logical), `repmat`, `fliplr`, `squeeze`, `transpose`, `diag`, `sort`, `min` / `max` (the index output of `[m, i] = max(L)` stays numeric), and `cat` / `horzcat` / `vertcat`. A logical mixed with a double (`max(L, 0.5)`, `cat(1, L, m)`) gives a double. There is no rank-3 logical: `cat(3, L, L)` and a 3-D `reshape` give 0/1 doubles. `size`, `numel`, `length`, `ndims`, `class`, `islogical`, `isa`, `sum`, `find`, `table`, `struct`, `save`, `disp`, and `print` still see the logical itself.
- **`any` / `all` of a matrix.** A matrix with more than one row and column was an error (numeric or logical). It now reduces down each column to a `1×cols` logical row, as in MATLAB: `any([0, 1; 0, 0])` is logical `[0 1]`.

### Breaking / behavior changes
- **`double` of a logical row is a `1×n` matrix.** `double(L)` of a `1×n` logical returned a 1-D vector, while every wider logical became a matrix. It now has the logical's shape, the same as `double` of a `1×n` double: `double([1, -2, 3] > 0)` prints as `Matrix(1x3)`, and `size` is still `[1, 3]`. A `1×1` logical is still a scalar. The same `1×n` matrix is what arithmetic with a scalar or a matrix gives (`(v > 0) + 0`), so it broadcasts against a column as MATLAB does (`[1; 2; 3] + (r > 0)` is `3×3`). Next to a 1-D vector a logical row is still a vector, so `x .* (x > 0)` keeps the type of `x`, and `[mask, 1]` concatenation is unchanged. Migration: a script that relied on the vector-only rule that an `n×1` column plus a length-`n` vector is element-wise, with the vector coming from `double(mask)` or `mask + scalar`, now gets the `n×n` result; use `mask(:)` or a transpose to pick the orientation.

## 0.3.66

### Added
- **Notebook design tokens.** HTML notebook pages, the directory index, and `watch` chrome declare design tokens on `:root` after the existing 33 `--rl-*` color tokens. The new names cover the system font stacks (`--rl-font-body`, `--rl-font-heading`, `--rl-font-mono`), `--rl-font-size` (`medium`), `--rl-line-height` (`1.7`), `--rl-measure` (`960px`), radii (`3px` / `6px` / `8px`), `--rl-border-width` (`1px`), a six-step space scale (`0.5rem` through `2.5rem`), table header / stripe / rule mixes, callout and link colors, `--rl-focus-ring` (`auto`), eight plot-series colors, and one shadow. Rules that already used those literals now read the token and keep the old literal as the `var()` fallback. The painted page is unchanged. The default theme is still Mocha. Stacks are system fonts only (no font files, no `@font-face`). PDF and LaTeX stay Catppuccin Latte on white. Plotly and SVG still take colors from the palette directly; the plot tokens are declared for a later pass. The directory index keeps its `720px` column.

## 0.3.65

### Fixed
- **`notebook watch` WebGL plots.** A series longer than 10,000 points is a Plotly `scattergl` trace. On a watch page that trace showed "WebGL is not supported by your browser" even when the browser had WebGL. Static `render` HTML has no Content-Security-Policy, so the same figure worked there. The watch policy now sends `worker-src 'self' blob:` and `'unsafe-eval'` on `script-src`. regl, which `scattergl` uses, compiles its draw command with the `Function` constructor during context creation; CSP treats that as eval, Plotly catches the throw, and the overlay replaces the plot. `'unsafe-eval'` is what removes the overlay. `worker-src 'self' blob:` allows the blob workers Plotly's bundled mapbox-gl and maplibre create (`new Worker` on a `blob:` URL). Those workers are not on the `scattergl` or `surface` path. `style-src` is unchanged (`'self' 'unsafe-inline'`, no `blob:` and no unpkg): Plotly injects its rules with a `<style>` element, and a maplibre stylesheet request to unpkg stays blocked. The nonce and `'strict-dynamic'` are unchanged, so notebook prose still cannot inject a script. `'unsafe-eval'` means a script the page already allowed can turn a string into code; Plotly builds that string from its own command templates. See `docs/security.md`.

## 0.3.64

### Added
- **Patch antenna.** `examples/pde/patch_antenna.rlab` and `examples/notebooks/patch_antenna.md` put a finite ground and an edge-fed patch in air, with CPML on all six faces and the near-to-far box in the air above the board (20 mm). The lossy rerun builds a second grid; there is no reset. The script's `preset` is `"quick"` or `"full"`. `"quick"` is the default: one cell through the 1.6 mm substrate and 11 000 steps, and the script prints that the dip and the directivity are approximate. `"full"` is the 2 mm lesson mesh, two substrate cells, 16 000 steps. Any other name is an error that names both. The notebook is the full lesson and does not read `preset`. `examples/pde/fdtd_sweep.rlab` and `examples/notebooks/fdtd_sweep.md` map the resonance over five widths with `parmap`.
- **`fdtd3d(..., "threads", n)`.** `n` is `0` (the shared pool, the default) or `1` (serial). It composes with `"courant"` in either order. `fdtd_info(sim).threads` reports it. A grid of 8,192 cells or more updates the fields, the CPML correction, and the near-to-far phasors, on the pool unless `threads` is 1.

### Breaking / behavior changes
- **Large FDTD grids step in parallel.** A grid of 8,192 cells or more runs the E and H updates, the CPML correction, and the near-to-far accumulation, on the shared rayon pool. Below that the step stays on the calling thread: on 4 threads the pool is slower at 4,096 cells and tied at 8,000. The port voltage and current, the probe record, the CPML auxiliaries, and the far-field phasors match a one-thread step bit for bit. `fdtd3d(..., "threads", 1)` keeps the single-thread loop. A script that timed a large grid will see a different rate. The numbers do not change.

## 0.3.63

### Added
- **Coding guidelines.** [`docs/coding-guidelines.md`](docs/coding-guidelines.md) is a short, human-first style page for `.rlab` scripts and notebooks. Scripts lead with cutting nested loops: array operations, slices, logical masks, `find`, reductions, and `arrayfun` / `parmap`, for readability and for speed. The default is one loop or none; a nested loop that is the physics, the state, or a seeded stream stays, with a one-line reason. [`examples/language/seeded_random_loop.rlab`](examples/language/seeded_random_loop.rlab) is the seeded-stream case: four `rand()` draws per trial, in order, under `seed(322)`. There is no `break` or `continue`. `#` and `%` both start a comment; `%` is the one to prefer. Notebooks stay a light convention list (one idea per cell, `clf;` before a plot cell, `<!-- hide -->` for setup) and point at [`docs/notebooks.md`](docs/notebooks.md) and [`docs/lesson-site-pattern.md`](docs/lesson-site-pattern.md). Worked `.rlab` examples stay in [Script style for agents](docs/agent-guide.md#script-style-for-agents).

## 0.3.62

### Added
- **Seeded random loop example.** `examples/language/seeded_random_loop.rlab` keeps one loop because each trial draws four `rand()` values in order from `seed(322)`. The body is array arithmetic (Bloch components and a factored correlator table). A `rand` array sliced by component, or `parmap` (it reseeds each worker), would move the sample. The script reseeds and checks that the first four samples replay. `rustlab run examples/language/seeded_random_loop.rlab --plot none` prints the max, the min, `sqrt(2)`, and the fraction of trials above 2.

### Breaking / behavior changes
- **Comparisons use the same pairs as `+` and `.*`.** `==`, `!=`, `<`, `>`, `<=`, and `>=` used to require identical shapes and error with `comparison shape mismatch` when an `n×1` column met a length-`n` vector, or when two matrices could expand a length-1 dimension. They now follow the arithmetic rule. `v = 1:3; v' == v` is a `1×3` logical (element-wise, the same pairs as `v' .* v`), not a `3×3` outer table. `c = [1; 2; 3]; c == ones(1, 3)` is `3×3`, the same shape as `c .* ones(1, 3)`. Two vectors still have to be the same length, including a length-1 vector against a longer vector. A shape that cannot pair is still an error. A script that caught the old shape error on a pair `+` already accepted now gets a logical array instead.

## 0.3.61

`0.3.59` is the lumped port. This release is the near-to-far transform.

### Breaking / behavior changes
- **A stored complex sample keeps every nonzero imaginary part.** Reading one element (`v(i)`, `M(i, j)`, `T(i, j, k)`, a 1×1 `det`, `squeeze` of a singleton, one table cell) used to return a real scalar whenever `|Im| < 1e-12`. It now returns a real scalar only when the imaginary part is exactly zero (`+0` or `-0`). `1e-15j` stays complex, and so does `1 + 1e-18j`. `abs` of a vector used `|re|` whenever every `|Im| < 1e-10`, so `abs(1e-15j)` was `0` and `abs` of a phasor near `1e-14` kept only the real part. `abs` is now per element: `|re|` when that element's imaginary part is exactly zero, and `hypot(re, im)` otherwise. A vector passed to `sqrt`, `sin`, and the other scalar functions uses the real formula only when every imaginary part is exactly zero, matching a matrix. A script that indexed `1 + 1e-15j` and branched on `class` being `"double"` now sees `"complex"`.
- **Reductions are unchanged.** `sum`, `mean`, `prod`, `dot`, `trace`, and `det` of a matrix larger than 1×1 still drop an imaginary part of the result below `1e-12`. That part is accumulated roundoff on a value that should be real. A reduction of a single `1e-13j` is still the real scalar `0`. `to_scalar` and size arguments still treat `|Im| < 1e-10` as a real count. Printed arrays still hide `|Im| < 1e-12`; the value is complex, and `abs` and `angle` see it.
- **Hermitian `eigs` eigenvalues are exactly real.** Shift-and-invert Arnoldi used to leave an imaginary residual near `1e-18` on a real eigenvalue. The old one-element read hid that residual. The solver now stores the imaginary part as `0` when `A` is Hermitian, so `D(1)` is a real scalar. A non-Hermitian eigenvalue keeps its imaginary part, including a tiny one.

### Added
- **3-D FDTD, Phase 5 of `dev/plans/fdtd3d.md`: a near-to-far transform.** `fdtd_ntff(sim, freqs [, "margin", m])` arms one closed Huygens box before the first step. `m` defaults to 2. An empty `freqs` disarms it. `fdtd_farfield(sim, theta, phi [, "origin", xyz] [, "decay", "pulse"|"off"])` returns `Etheta` and `Ephi` in V·s (the DFT includes `dt`; `e^{-jkr}/r` is omitted), the flux directivity, and gain and realized gain from the port's accepted and incident power. With no port, or when that power is not positive, those gains are `NaN`. The default origin is the box centroid. Moving it changes phase only.
- **v1 restrictions.** CPML on all six faces. The exterior, including one cell inside the box, is one lossless medium. Every source, port edge, and PEC edge sits strictly inside. Each frequency needs at least 10 cells per background wavelength and must be below Nyquist. No `Js`/`Ms` export, no total-field/scattered-field, no second port, no S21, no frequency sweep, and no parallel stepping. Phase 6's geometry (a ground, a substrate, image theory) is not decided and is not implemented.
- **Polarization and the pattern.** A z-directed electric current radiates `Etheta`. `Ephi` is the cross-polar component, including in the xy plane. Directivity is `4π U / Pflux` with `U = (|Etheta|² + |Ephi|²) / (2 η)`. A short dipole's peak is 1.5 and `D(θ) = 1.5 sin²θ`; pointwise `D` is not 1.5 at every angle. `realized_gain = gain · (1 − |S11|²)` follows from the definitions. `realized_gain = directivity · (1 − |S11|²)` does not, once the grid has loss.
- **Decay.** The default `"decay", "pulse"` refuses the pattern when the last 10% of the surface `|E|`, or of `|V|` or `|I|` when a port exists, is still above `1e-3` of the peak. `"off"` skips that ratio. Nothing clips a bad pattern. A nonfinite field sample, surface trace, port record, surface phasor, or flux is an error in either mode; a `NaN` gain with no port is still the defined result. A uniform `eps_r = 2` at medium λ/Δ = 30 has surface tail/peak `6.6e-4` after 700 steps and `2.0e-4` after 2800, under the `1e-3` limit, so the dielectric gate uses `"decay", "pulse"`. The earlier `2.4e-3` figure does not reproduce. CPML `σ` inside the slab is still not scaled by `eps_r` (that is the Phase 3 absorber); it is not what sets this tail. Raising `alpha_max` to `0.05` drops the same tail to `4e-8` and moves the far field by less than `1e-3`.
- **`fdtd_info`.** `ntff` is the armed frequency count (0 when off). `bytes` includes the NTFF samples, phasors, and the surface-decay trace.
- **Example.** `examples/pde/fdtd_dipole.rlab` and `examples/notebooks/fdtd_dipole.md`. `abs(pat.Etheta(1, :, 1))` is the modulus in V·s; the example does not rescale it. The drive spectrum is the current-moment reference. On the 32³ grid the release example prints `|F/Fan| − 1 = 0.0040`, phase `0.0009` rad, `D(90°) = 1.5044` (1.774 dBi), `|P/Pan| − 1 = 0.0050`, and a cross-polar ratio `4.9e-6`. The 48³ half-wave wire (CPML 8, 1000 steps) prints `Zin` 55.37 − 44.61j Ω at 8.0 GHz, 66.74 − 12.20j at 8.5, 80.32 + 19.35j at 9.0, and 116.20 + 80.55j at 10.0, with directivity 2.077 to 2.261 dBi. Accepted power and the flux agree to `3e-6`. Gain equals directivity on that lossless wire; realized gain is lower by the mismatch.
- **Loss.** On a 4 mm cube of `σ = 1` S/m, `Pacc/Pflux = 1.0185`. An independent `½ Σ σ |Ê|² ΔV`, with `Ê` the same end-of-step DFT the flux uses and `σ` the cell-map edge mean (not the port resistor), matches `Pacc − Pflux` to `+2.46e-3`, `+1.44e-3`, and `+7.57e-4` at Δ = 2 mm, 1 mm, and ⅔ mm. The centred sample `(E^n+E^{n−1})/2` falls on the other side of that gap (`−1.19e-2`, `−2.14e-3`, `−8.35e-4`). Both residuals shrink as Δ shrinks.

## 0.3.59

### Breaking / behavior changes
- **`fdtd_s11` does not window a pulse by default.** This version has not shipped, so no released script depended on the earlier Hann default. A pulse record is left rectangular. `"window", "hann"` remains, and it is the right window for a steady tone that fills the record. On a pulse it weights an early incident sample and a later reflection differently, so `|S11|` can exceed 1 on a passive grid. `fdtd_s11(sim)` errors when the last 10% of `|V|` or of `|I|` is still above `1e-3` of that signal's peak. Naming a window skips the check; `"decay", "pulse"` forces it and `"decay", "off"` skips it. `fdtd_s11(V, I, dt, Z0)` does not check the tail unless `"decay", "pulse"` is passed. `"nfft", M` zero-pads to `M` (at least the record length). The extra bins interpolate the DFT of these samples. They do not resolve tones closer than `1/(N·dt)`; a longer record does.

### Added
- **3-D FDTD, Phase 4 of `dev/plans/fdtd3d.md`: one lumped port.** `fdtd_port(sim, comp, i, j, k, Z0, ...)` puts a series voltage and a gap resistance on one E edge, or on a consecutive stack along that component. `Z0` (ohms) is split across the stack and baked as extra edge conductivity `σ = Δ_along / ((Z0/N) · Area)`, on top of any material `σ`. The source subtracts `(dt/ε0) · Cb · Vg / (Z0 · Area)` from each edge. That is a series source. The impressed-field update `E −= Cb · Vg / (N · Δ)` is the existing soft source and is not what the port does. `id` is `1`. A second call errors and names the deferred S21 phase, including after the grid has already stepped. v1 does not build a full S matrix.
- **Records.** Every step stores `V = −Σ E·Δ` (after the E update, time `n·dt`) and `I`, the Ampère current around the first edge of the stack, from `H` at `(n − ½)·dt`. For `ez`, `I = (Hy − Hy_left)·dy − (Hx − Hx_below)·dx` — the segment lengths of the Yee curl. `fdtd_record` / `fdtd_run` / `fdtd_step` now fill `V` and `I` as `steps × 1` and `Z0` as that resistance. With no port the columns stay empty, as in 0.3.58.
- **`fdtd_s11`.** `fdtd_s11(sim)` or `fdtd_s11(V, I, dt, Z0)` returns a 1-port `sparameters` network (`parameters` shaped `(n_freq, 1, 1)`, positive `frequencies` in Hz, `impedance = Z0`), so `smith(s)` and `rfplot(s)` take it. The FFT of `I` is multiplied by `exp(+j ω dt / 2)` before `S11 = b/a` with `a, b = (V ± Z0 I) / (2 √Z0)`. DC is dropped. A bin whose `|a|` is below `1e-12` of the peak is `NaN`. Nothing clips `|S11|` onto the unit disk. The default window is none. `"nfft", M` zero-pads. `fdtd_s11(sim)` refuses an undecayed pulse (see the behavior change above). Example: `examples/pde/fdtd_port.rlab` and `examples/notebooks/fdtd_port.md`. The example's load is a conductive pillar built from `σ = (kp·Δz)/(R·n·Δx·n·Δy)`, one node outside the port, so `V/I` is not the port stamp rearranged. On that pillar (`Δx = 1 mm`, `Δy = 1.5 mm`, `Δz = 1 mm`, 16τ Gaussian) the release example prints `V/I` = 25.0005 Ω (+0.002%), 49.9579 Ω (−0.084%), and 99.5866 Ω (−0.413%). The 50 Ω `|S11|` reaches 0.0020 through 300 MHz, and the low-frequency sign follows `(R−Z0)/(R+Z0)`. The same load on `ex` and `ey`, a PEC short (`S11 ≈ −1`), and a non-passive synthetic `R = −10` (returned unclipped) are unit tests. The teaching patch (60×60×20, `dx = dy = 1 mm`, `dz = 0.4 mm`, 4 cells of `εr = 4.4`, 6-cell CPML, `zmin` off, edge feed on the first metal node, 16000 steps, rectangular window, 8× zero pad) has its `|S11|` minimum at 2.4395 GHz (+1.64% from 2.4 GHz, `|S11| = 0.698`). The metal is the inclusive mask, 28.00 mm against a design length of 29.42 mm; `L` and `W` were not snapped to the grid. The first 6000 samples of that record are still ringing and are non-passive; the full record is passive, and the unpadded dip sits within one native bin of the padded one. A Hann window on that same decayed record is non-passive. The recovered gap resistance and the inset-feed ring frequency remain diagnostics, not these gates.

## 0.3.58

### Breaking / behavior changes
- **A single index of a logical array stays a logical array.** `L(1)`, `L(end)`, and `L(i, j)` when both subscripts pick one cell return a 1×1 logical. `class(L(1))` is `"logical"`. In 0.3.56 and 0.3.57 that read was a scalar `bool`, so `class(L(1))` was `"bool"` and the value could not be indexed again. `islogical(L(1))` is still true. `double(L(1))` is `1` or `0`. A script that branched on `class(L(1)) == "bool"` should branch on `"logical"`.
- **Scalar `true` selects the first element. `false` selects nothing.** `v(true)` and `v(true(1, 1))` are `v(1)`. `v(false)` is an empty vector, not an error. `v(L(k))` uses the bit in that 1×1 logical: true selects `v(1)`, false selects nothing. The same rule applies to a matrix linear index (`M(true)` is the first column-major element) and to one side of a two-dimensional subscript (`M(true, :)` is the first row, `M(false, :)` is `0×n`). Assignment follows the read: `v(true) = 7` writes the first element, and `v(false) = 9` writes nothing. A logical whose length is neither 1 nor the indexed length is still an error. A same-length mask with one true still returns a length-1 vector, not a scalar.

## 0.3.57

### Added
- **`ind2sub` and `sub2ind`.** Column-major, 1-based conversion between a linear index and subscripts, the same order as `A(k)`, `reshape`, and `find`. `[I, J] = ind2sub(sz, IND)` and `IND = sub2ind(sz, I, J)`, plus the rank-3 form. One output of `ind2sub` merges every dimension, so it returns the linear index. Fewer outputs fold the trailing sizes into the last subscript; extra outputs are 1. A one-element `sub2ind` subscript is repeated. A trailing size of 1 may be omitted. An index outside the array is an error — MATLAB and Octave `ind2sub` would return a subscript past the last dimension instead. Example: `examples/linalg/ind2sub.rlab`.

## 0.3.56

### Added
- **Logical arrays.** A comparison of two arrays (`==`, `!=`, `<`, `>`, `<=`, `>=`) is a logical array, not a numeric 0/1 array. A scalar comparison stays `true` / `false`. `islogical` is true for both; `class` is `"bool"` for the scalar and `"logical"` for the array. `logical(x)` converts: exact `0` and `-0` are false, every other real (including `NaN`) is true, and a nonzero imaginary part is an error. `true(m, n)` and `false(m, n)` build an array when those names still hold the constants (`true(n)` is `n×n`, like `zeros(n)`). Element-wise `and`, `or`, and `xor` return logical. `!` is element-wise not (MATLAB `~`). `&&` and `||` stay scalar and short-circuit. A logical mask indexes with `A(mask)` and `M(rowMask, :)` when the mask length matches; `find` returns the 1-based column-major positions of the trues. `any` and `all` accept a logical vector. A logical column in a table stays logical. Printing a row shows `[1×N logical]` and `1` / `0`, not `1.000000`. Example: `examples/language/logical_arrays.rlab`.
- **Storage.** A logical element is one byte (`0` or `1`), the same width MATLAB uses. A release scan of 1,000,000 flags (about one third set), best of five: counting trues is 364 µs for bytes and 92 µs for a packed `u64` bit vector; listing the true positions is 1.10 ms and 695 µs. The packed scan is faster. Mask indexing still uses the byte form: each element is one load, and a second representation is not worth a few hundred microseconds on a million elements. The numbers are in the `LogicalArray` rustdoc.

### Breaking / behavior changes
- **Array comparisons are no longer doubles.** `class([1, 2] > 0)` is `"logical"`, and `islogical([1, 0])` is false. A script that needed the old 0/1 numbers can write `double(mask)` or `mask + 0`. `sum(mask)` still counts the trues, so `sum([1, 2, 3] == [1, 0, 3])` is still `2`. Numeric 0/1 masks still index. `!` on a numeric scalar is now a bool (`!0` is true, `!1` is false) instead of an error. `!=` is not-equal; `~=` is not a token. There is no `&` or `|` token — use `and` / `or`, or `&&` / `||` for scalars. Assigning into a logical array (`L(1) = false`) is not supported. `parmap` still packs scalar bools and numeric arrays; it does not pack a logical array returned from a worker.

## 0.3.55

### Changed
- **Failed notebook cells are easier to see.** In HTML and `notebook watch`, a code cell that errored paints its left rule in the error color (`.rl-cell-error`), keeps the red `<pre class="error">` body, and opens its source disclosure even when `<!-- code: collapsed -->`, frontmatter `code:`, or `[notebook] code` would collapse it. The top bar shows a `1 error` / `N errors` chip only when something failed; the chip links to `#rl-error-1`, and failed cells are anchored `rl-error-1`, `rl-error-2`, … in document order. Markdown writes the error as a `> [!CAUTION]` callout plus `<!-- rustlab:error cell=N -->` (`N` is the 1-based rustlab code cell) inside the output region. That marker is rendered output: it is not written into the authoring notebook, and `strip_render_artifacts` removes it. `--strict` is unchanged (exit 1 when a cell fails, and the file is still written). LaTeX and PDF still use their `rlerror` boxes.

## 0.3.54

### Added
- **Script style for agents.** [`docs/agent-guide.md`](docs/agent-guide.md) now has a short section, [Script style for agents](docs/agent-guide.md#script-style-for-agents), with six practices for writing `.rlab`: array ops and slices, `arrayfun` / `parmap` (or one vectorized call), logical and fancy indexing, reduction builtins, a loop only when the step is sequential (with a one-line comment saying why), and named intermediate arrays. Each practice has a bad snippet and a good one. `examples/language/vectorized_style.rlab` runs the good forms and checks them against a small reference, including a couple of tiny looped goldens. `rustlab run examples/language/vectorized_style.rlab --plot none` exits 0. The section is linked from `AGENTS.md` and `llms.txt`.

## 0.3.53

### Changed
- **Notebook tables have rules and zebra stripes.** PDF tables (`xltabular`) draw a 0.4 pt rule under the header and at the bottom, and a 0.2 pt hairline between body rows. Even body rows and the header are tinted from the painted text color: 6% and 11% over white paper. The rules are the same color at 30%. PDF stays Catppuccin Latte on white (`#4c4f69` over `#ffffff`), so the stripe is `#f4f4f6`, the header `#ebecef`, and the rules `#c9cad2`. A page break repeats the header and its rule; the stripe is part of each row, so the alternation continues. HTML and `notebook watch` use the same percentages via `color-mix` of `--rl-text` into `--rl-bg`, which follows the active theme. Row spacing is unchanged aside from the small gap that keeps a fill off the stroke.

## 0.3.52

### Security
- **rusqlite 0.31.0 → 0.41.1** (`libsqlite3-sys` 0.28.0 → 0.39.1). The bundled SQLite is 3.54.1, which fixes CVE-2026-11822, CVE-2026-11824, CVE-2026-119373, and the other SQLite fixes in that release.
- **zip 2.4.2 → 9.3.0** (`default-features = false`, `deflate` only). Fixes GHSA-m665-v7pm-7grj (critical) and RUSTSEC-2026-0367, RUSTSEC-2026-0368, RUSTSEC-2026-0369, and RUSTSEC-2026-0429. NPZ save still writes stored (uncompressed) entries and still reads deflate archives.
- **Semver-compatible dependency bumps** that pick up advisory fixes: tokio 1.52.3 → 1.54.1 (RUSTSEC-2026-0386, patched in ≥1.53.3; 1.54.1 also avoids the yanked 1.54.0 release covered by RUSTSEC-2026-0384), anyhow 1.0.102 → 1.0.104 (RUSTSEC-2026-0190), pulldown-cmark 0.13.3 → 0.13.6 (RUSTSEC-2026-0433 / RUSTSEC-2026-0414), rand 0.8.5 → 0.8.8 (RUSTSEC-2026-0097; the direct requirement stays 0.8), crossbeam-epoch 0.9.18 → 0.9.21 (RUSTSEC-2026-0204), event-listener 5.4.1 → 5.4.2 (RUSTSEC-2026-0221), memmap2 0.9.10 → 0.9.12 (RUSTSEC-2026-0186), webbrowser 1.2.0 → 1.2.6 (RUSTSEC-2026-0257). Also updated, with no advisory: proptest 1.11.0 → 1.12.0, thiserror 2.0.18 → 2.0.21 (1.0.69 was already current), serde 1.0.228 → 1.0.229, serde_json 1.0.149 → 1.0.154, blake3 1.8.5 → 1.8.7, clap 4.6.0 → 4.6.7, notify 8.2.0 → 8.2.1, futures-util 0.3.32 → 0.3.34, libc 0.2.183 → 0.2.191.

### Breaking / behavior changes
- **The SQLite function cache is off unless you opt in.** `cache enable` used to create `.rustlab/cache.db` (or the path you named) as soon as a script or notebook ran it. It now prints `cache: disabled (off by default; pass --cache or set [cache] enabled = true)` and does not create or open a file. The script keeps running, uncached. Turn it on with `rustlab run --cache`, `rustlab repl --cache`, `rustlab-notebook render --cache`, `rustlab-notebook watch --cache`, or `[cache] enabled = true` in `~/.rustlabrc` / `$XDG_CONFIG_HOME/rustlab/config.toml`. `--no-cache` forces it off even when that key is true. `rustlab cache` and `rustlab-notebook cache` still only open a store that already exists; they do not create one. The in-memory notebook prefix cache is unchanged.

### Changed
- **Minimum supported Rust is 1.89**, required by rusqlite 0.41. CI installs the stable toolchain before `cargo test`.
- **`plotters` is a normal dependency of `rustlab-plot`.** It had been listed after `[target.'cfg(unix)'.dependencies]`, so Windows builds did not get the SVG/PNG backends.

## 0.3.51

### Added
- **3-D FDTD, Phase 3 of `dev/plans/fdtd3d.md`: a convolutional PML.** `fdtd_cpml(sim, n)` puts an `n`-cell CPML inside the PEC walls on all six faces. Optional pairs: `sigma_factor` (default 1, so `σ_max = (order+1)·ε0·c0/Δ`), `kappa_max` (1), `alpha_max` (0 S/m), `order` (3), `alpha_order` (1). `fdtd_cpml(sim, face, 0)` turns one face off (`xmin`, `xmax`, `ymin`, `ymax`, `zmin`, `zmax`); that side is a plain PEC wall. The same call with the current thickness turns it back on. `fdtd_cpml(sim, 0)` removes the absorber. It has to run before the first step, it does not change `dt`, and `σ` is not scaled by `ε_r` in the slab. `fdtd_info(sim).cpml` is a length-6 vector of the thicknesses (zeros when the absorber is off), and `.bytes` includes the auxiliaries. Example: `examples/pde/fdtd_pml.rlab` and `examples/notebooks/fdtd_pml.md`.
- **Absorption.** On the debug reflection grid the full-window residual against a large reference is **−93.3 dB** (PEC walls on the same grid: **−18.0 dB**). On the hello geometry (40³, 8 cells, release) it is **−87.9 dB** with `alpha_max = 0` and **−92.3 dB** with `alpha_max = 0.033`. The example's late residual, after the direct pulse has passed the probe, is **−8.2 dB** (PEC), **−85.2 dB** (`alpha_max = 0`), **−93.9 dB** (`alpha_max = 0.033`). The gate is −40 dB. `alpha_max = 0` stays the default.
- **Speed.** The Yee update is the 0.3.50 kernel over the whole grid. A CPML correction runs only afterwards, and only over cells in an enabled slab (`q = −Δψ`, then the extra `c·((κ⁻¹ − 1)·du − q)`). CPML off, and `sigma_factor = 0`, never write that correction, so the fields and records stay bit-identical to 0.3.50. On this machine's 60×60×20 benchmark, best of two runs of best-of-five: CPML off is vacuum 359, PEC 299, dielectric 309, dielectric+μ 253, lossy 255 Mcell/s (vacuum is 101% of this session's 0.3.50 vacuum, 355 Mcell/s; the 85% floor was 302). CPML on (8 cells, six faces) is 139 / 124 / 123 / 108 / 115 Mcell/s. That is slower than the first 0.3.51 kernel's 169 / 161 / 163 / 142 / 149, because this mesh's z slabs cover 16 of 20 planes and the correction is a second pass over them. Auxiliaries stay full arrays (about 6.9 MB on that grid, reported by `fdtd_info.bytes`); slab-packed storage is still later. The release time gate, vacuum, CPML on six faces, 8000 steps, is **4.6 s** (a second run was 5.0 s; under 60 s; the first kernel was 4.0 s).

### Changed
- **No script-visible change without `fdtd_cpml`.** Fields, records, and `dt` match 0.3.50. `fdtd_info` gains a `cpml` field.

## 0.3.50

### Changed
- **No script-visible behaviour change.** Dead private imports, an unused test prelude, and two crate dependencies that nothing called (`anyhow` in `rustlab-script`, `serde_json` in `rustlab-plot`) are gone. `docs/functions.md` now documents the integer classes (`int8`…`uint64`, `cast`, `class`, `double`, `intmax`, `intmin`, `isinteger`, `isa`), `nproc`, `waterfall` / `waterfall_stream`, `heatmap`, and `image`, which were already registered. `docs/quickref.md` lists `set_default_axis`.

## 0.3.49

### Fixed
- **Notebook PDF text no longer collides, especially around tables.** A markdown table was a `tabularx` of width `\linewidth` starting in an indented paragraph, so the rules and the last column ran about 17pt past the right margin. Inline code was an unbreakable `\colorbox`, so a long span such as `rect_mask(X, Y, x0, y0, w, h)` painted over the next cell. A table taller than the page was one unbreakable box and the leftover rows ran through the footer. Printed output and a long source line did not wrap. Tables are now an `xltabular` (it breaks between rows and repeats the header), started with `\noindent`, and inline code wraps at punctuation instead of sitting in an unbreakable pill. `fvextra` wraps verbatim output, including a token with no spaces. HTML and `notebook watch` are unchanged.

## 0.3.48

### Added
- **3-D FDTD, Phase 2 of `dev/plans/fdtd3d.md`: materials and metal.** `fdtd_media(sim, eps_r [, mu_r [, sigma]])` sets cell-centred relative permittivity, relative permeability, and conductivity (S/m). Each is a real scalar or a real `ny × nx × nz` `Tensor3`; `mu_r` defaults to 1 and `sigma` to 0. E edges take the arithmetic mean of `eps_r` and `sigma` over the cells around them, H edges the mean of `mu_r`. A complex `eps_r` is an error that says to give loss as `sigma = 2πf·eps_r·ε0·tanδ`. `dt` is recomputed from the fastest wave, `c0 / sqrt(min(eps_r)·min(mu_r))`, and never exceeds the vacuum step, so a dielectric with `eps_r·mu_r >= 1` everywhere keeps the vacuum `dt`. `fdtd_pec(sim, mask)` makes every E edge of each nonzero cell of a `Tensor3` mask PEC; `fdtd_pec(sim, axis, index, mask2d)` makes a sheet on node plane `index` (`1 .. n+1`) of `"x"` / `"y"` / `"z"`, with the mask in the `fdtd_slice` layout or a scalar. Both must be called before the first step, PEC calls add up, and PEC may not cover a source edge (and `fdtd_source` refuses a PEC edge). `fdtd_info(sim).bytes` includes the material, coefficient, and PEC arrays. Example: `examples/pde/fdtd_cavity.rlab` and `examples/notebooks/fdtd_cavity.md`, a PEC cavity whose TM110 ring-down lands within 0.001% of the Yee dispersion prediction and halves with `eps_r = 4`.
- **Speed.** A vacuum grid (no `fdtd_media`, no `fdtd_pec`, or `fdtd_media(sim, 1)`) runs the Phase 1 kernel and gives bit-identical fields and records to 0.3.47. On the 60×60×20 benchmark (serial, kernel only, Mcell/s): vacuum 374, PEC box 305, dielectric 290, dielectric + `mu_r` 242, lossy 246.

### Breaking / behavior changes
- **`obj.name(args)` indexes a field.** When `obj` is a variable or field chain that holds a struct with a field `name`, `obj.name(args)` now indexes that field (`out.probe(:, 1)`, `s.v(end)`), with `end` bound to the field. A table indexes its column `name` (`T.a(2)`) and `T.Properties.VariableNames(1)` indexes the names. Before, every `obj.name(args)` was method sugar for `name(obj, args)`, so these were calls to a function `name`, which usually did not exist. Method sugar is unchanged when `obj` has no such field (`v.max()`, `s.twice()` for a user function), and a bare `f.load()` statement with an `.npz` path in `f` still loads every variable, as `load(f)` does. A script that relied on `s.f(x)` calling a function `f` while `s` also has a field `f` now gets the field; call `f(s, x)` instead.

## 0.3.47

### Added
- **3-D FDTD, Phase 1 of `dev/plans/fdtd3d.md`.** A native Yee stepper in `rustlab-dsp` (`src/fdtd/`), vacuum with PEC outer walls, serial. `sim = fdtd3d(nx, ny, nz, dx, dy, dz [, "courant", s])` builds an opaque `fdtd3d` handle; `dt` is the CFL limit times `s` (default 0.99), and `s > 1` is an error before any step. `fdtd_info(sim)` reports the grid, `dt`, and step count. `gaussian_pulse(t, t0, tau [, f0])` is the source waveform. `fdtd_source` adds soft (current) or hard (overwrite) sources on E edges, with `"gaussian"`, `"modulated"`, or a sampled vector, and a range on the component's own axis for a stack of edges. `fdtd_probe` records one component per step. `fdtd_run(sim, n)` / `fdtd_step(sim [, n])` advance the grid and return the record (`t`, `dt`, `steps`, `probe`, `V`, `I`, `Z0`, `interrupted`) plus `seconds`, `cell_updates`, and `cell_rate`; split runs are bit-identical to one run. `fdtd_record` and `fdtd_slice` read the record and one field plane. Ctrl+C during a run returns the partial record with `interrupted = true` and prints `interrupted`; saving a notebook in `rustlab-notebook watch` stops a run in progress (`ScriptError::Cancelled`, no result). Example: `examples/pde/fdtd_hello.rlab` and `examples/notebooks/fdtd_hello.md`.

## 0.3.46

### Added
- **`laplacian_eps_3d(eps_map [, dx, dy, dz] [, bc])`.** The 3-D mixed-dielectric Laplacian `∇·(ε∇V)`: a 7-point stencil with the same harmonic-mean face coefficients as `laplacian_eps_2d`, on all six faces. `eps_map` is a `(ny, nx, nz)` `Tensor3` (rows y, columns x, pages z), real or complex. Node ordering, spacing, the `"dirichlet"` / `"neumann"` / `"periodic"` selector, and the `Identity` ordering hint are the ones `laplacian_3d` uses, so `ijk2k`, `pin_dirichlet`, and `spsolve` work unchanged. A uniform `eps_map ≡ c` gives `c * laplacian_3d(nx, ny, nz, ...)` exactly. Each axis needs at least 2 nodes; a 2-D map is an error that points to `laplacian_eps_2d`. A two-layer capacitor between `pin_dirichlet` plates reproduces `1/C = 1/C1 + 1/C2` to rounding when the interface lies on a cell face. Building it at 100³ takes about 1.2× as long as `laplacian_3d`. Requested by `rustlab_em` (`dev/rustlab/requests/laplacian-eps-3d.md`); Phase 0 of `dev/plans/fdtd3d.md`. No FDTD code is in this version.

## 0.3.45

### Changed
- **Version only.** `rustlab --version` reports 0.3.45. Nothing else a script or a notebook can observe is different from 0.3.44: no new builtin, no parse change, no numeric change. The number marks the 3-D FDTD plan (`dev/plans/fdtd3d.md`), which is not implemented in this version. Downstream notebooks do not need a re-validation sweep for this bump.

## 0.3.44

### Fixed
- **A vector can be indexed by a row or a column.** `v(idx)` accepts a `1×n` or `n×1` matrix of positions, the same list a vector index is. The result is a vector. `zeros(1, n)` and `ones(1, n)` are matrices, so an index built that way used to work only while the target was still a matrix and then fail with `invalid index type: matrix` after a reduction such as `max` turned it into a vector. A matrix with more than one row and more than one column is still an error. `examples/notebooks/comm/viterbi_fec.md` gathers predecessor states this way.
- **A row or column is a subscript in 2-D indexing too.** `E(randi(3, 1, 4), :)` and `E(:, idx)` where `idx` is `1×n` or `n×1` select those rows or columns, on read and on assignment. A wider matrix is still an error. The result shape matches the vector-subscript form (`length` of the row list by `length` of the column list).
- **A 1×1 matrix is a scalar wherever a scalar is accepted.** `fprintf("%f\n", b*b')` of a row, and `H(t) = ones(1, 1) * 7`, work. `to_scalar` is the choke point, and index assignment coerces a 1×1 right-hand side before the scalar write. A `1×n` right-hand side into one element is still an error (MATLAB: the number of elements does not match). `size` of a 1×1 matrix stays `[1, 1]`.

### Added
- **`rustlab-notebook render --strict`.** Exit status 1 when any code cell errors. The notebook is still written and the summary still counts the errors. Off by default, so a Makefile that renders a notebook with a failing cell keeps exit status 0. Applies to a file, a directory, and `--format json`.
- **`rustlab notebook …` names the replacement.** It exits 2 and tells you to use `rustlab-notebook`. It is not an alias and it does not appear in `rustlab --help`.

## 0.3.43

### Added
- **`rustlab-notebook render` can publish one HTML notebook.** `--no-toc` omits the heading sidebar. `--index <href> [label]` adds a parent link in the top bar and the footer (the label defaults to Index). Both flags apply only to a single HTML file; a directory or any other format exits with an error and writes nothing. A `javascript:`, `data:`, `vbscript:`, or `blob:` href is rejected before a file is written. `--no-comments` is unchanged and is what hides highlights and notes on that page. HTML comments stay on by default and are read-only; `notebook watch --annotate` is still the way to edit them.

## 0.3.42

### Fixed
- **`norm` on a large dense matrix always stops, and Ctrl+C returns to the REPL.** The 2-norm is still the largest singular value (Lanczos on the smaller Gram, no singular vectors). It now caps the iteration count. The old fallback, a full Jacobi of that Gram, ran only after 64 steps missed a 1e-14 residual — which a random matrix around 512×512 does — and that Jacobi took minutes. Measured on this machine: `norm` of a random 512×512 was **256 s** in a debug build before, and **0.27 s** debug / **0.02 s** release after. Past a small side length the Ritz value is the answer instead of that Jacobi. Ctrl+C during the computation uses the same interrupt flag as a plot abort and returns to the `>> ` prompt without an `error:` line (`interrupted` on stderr). `rustlab run` exits 0.
- **`randn(1000)` was not a 17 s generator.** Release assign is **8.1 ms** before and **7.6 ms** after (a million standard normals; `rand(1000)` is about 7 ms). Debug assign is about **0.38 s**. Printing it was **22 ms** release because `Matrix` display called `nrows()`, which widens every real element into a complex copy; it now reads real storage and the same print is **9.6 ms**. The eight-row preview is unchanged.
- **`xcorr` and `xcov` no longer panic with `capacity overflow`.** A huge `maxlag` (for example `1e19`, or anything whose `2*maxlag+1` overflows or exceeds the array cap) is a normal rustlab error: `requested … array exceeds the maximum possible variable size`. The same checked-size rule covers a very wide empty matrix whose column-pair width would overflow, `filtfilt`'s reflected length, an FFT length past `2^63` (the old power-of-two loop overflowed or spun), and a CWT pad or streaming window that does not fit.

### Changed
- **A dense 2-norm that does not meet the residual test after the step cap is the Lanczos Ritz value** (and at least the largest column 2-norm). Sides up to 96 still fall back to an exact Gram Jacobi. Previously a miss on the residual test always built and diagonalized the Gram, which is what made large `norm(A)` run for minutes.

## 0.3.41

### Changed
- **`notebook watch` keeps the file tree and the section outline in one overlay drawer.** The drawer does not reserve width beside the notebook. **Contents** in the top bar opens it, and `\` toggles it (not while typing in a field or the editor). Escape, a click outside, or choosing a file or heading closes it. Clicking a folder summary still only opens or closes that folder. Folders still start closed, except the folders that contain the notebook on the page. On a wide window, headings and plots shift just clear of the open drawer so a plot title or axis label is not covered. Under 768px the open drawer covers the page and a click outside dismisses it. The comment margin, highlights, and the right-click comment menu are unchanged. Static `notebook render` HTML still uses the fixed file browser and the 220px outline.

## 0.3.40

### Breaking / behavior changes
- **Dense `norm(A)` is the 2-norm.** With no second argument it is the largest singular value, the same number as `norm(A, 2)`. `norm(A, "fro")` is the one-pass Frobenius norm, which is what an unqualified `norm(A)` used to return. A vector is unchanged. Sparse `norm(S)` stays Frobenius: the 2-norm densifies the matrix, and a grid with millions of nodes cannot be stored that way. `norm(S, 2)` is still the spectral norm under the 512 cap.
- **A non-finite matrix 2-norm follows MATLAB.** `norm(A)` and `norm(A, 2)` return `NaN` when any entry is `NaN`, and `Inf` when any entry is `Inf` and none is `NaN`. They used to error. `svd` still errors on a non-finite matrix. An empty matrix is 0.

### Changed
- **The matrix 2-norm does not compute a full SVD.** It is the square root of the largest eigenvalue of the smaller of `A'A` and `AA'`, from Lanczos on that product. Singular vectors are not built. `norm(A, "fro")`, `norm(A, 1)`, and `norm(A, Inf)` are unchanged.

## 0.3.39

### Breaking / behavior changes
- **`std(Inf)` and `var(Inf)` are NaN.** A finite scalar is still 0 (`std(7)`). A length-1 `Inf`, and the one-observation axis of a row (`std([1, Inf, 3], 0, 1)`), are NaN in that position. Previously a single `Inf` was 0.
- **`sort` treats `-0` and `+0` as equal.** A stable sort keeps input order and the sign bit, ascending and descending. Previously `-0` sorted before `+0`.
- **`xcorr([])` is an empty row.** It no longer errors. A `0×N` matrix returns a `0×N²` matrix. A second sequence that is empty against a non-empty one still errors.
- **Matrix `xcorr` accepts only scale `"none"`.** `"biased"`, `"unbiased"`, `"normalized"`, and `"coeff"` error when the input has several columns. A vector or a single column still takes every scale.

### Fixed
- **`[L, U, p] = lu(A, "vector")` is a 1×n row.** `size(p)` is `[1, n]`, matching MATLAB's `whos` line (`1×1000`). `A(p, :) = L*U` is unchanged.

## 0.3.38

### Fixed
- **A scripted `xlim` / `ylim` on a log axis is honoured in the terminal.** `semilogx` (and `semilogy` / `loglog`) already drew samples in log space and logged the limits for SVG and PNG. The terminal logged the samples and left the limits in real units, so `xlim([1, 1000])` did not frame the chart. Both backends now use `SubplotState::log_scaled_view`, which log10s the series and the limits together. Plotly still uses native log axes. Tick labels stay real decades (`10`, `100`).

### Changed
- Internal. Plotly colorscale names go through one `plotly_colorscale` helper. Quiver and streamline strokes for HTML and for SVG/PNG come from `overlay_polylines`. The 95th-percentile arrow scale, `"normalized"`, and the viewer path are unchanged. A streamline's HTML figure is one trace (path and midpoint arrow) instead of two traces with the same style.

## 0.3.37

### Changed
- Internal only. Windowed-sinc FIR builtins, SISO Bode/Nyquist frequency response, and the four `laplacian_*` constructors share helpers. `arg_usize` / `arg_f64` / `arg_str` replace the repeated unprefixed argument conversions. Array sizes stay on `count_arg` with the 0.3.35 allocation checks. Script results and error text are unchanged, including Laplacian `Identity` ordering hints.

## 0.3.36

### Fixed
- **`help plot_limits` documents the signature the builtin accepts.** The entry is `plot_limits(fig, panel, xlim, ylim)` with `[lo, hi]` vectors. A second help entry described a six-number form (`xmin, xmax, ymin, ymax`) that `plot_limits` rejects. That entry is gone. The vector form is unchanged.
- **`llms.txt` no longer hard-codes a builtin count.** The count drifted from the registry. The live index is `rustlab docs --json`.

## 0.3.35

### Breaking / behavior changes
- **An array that cannot exist is an error, not a panic or a wrapped empty buffer.** `zeros(2^32, "int8")` used to square the size and multiply with a wrapping `usize` product: debug builds panicked, and release builds allocated nothing and then panicked on print. `zeros`, `ones`, `rand`, `randn`, `randi`, `eye`, and the other constructors now refuse that request before allocating. The same check covers `diag`, `reshape`, `repmat`, `kron`, `outer`, `meshgrid`, `cat` along pages, `sprand`, `full` / sparse `to_dense`, `linspace`, `window`, `fft` / `ifft` (including the Bluestein length `next_power_of_two(2n−1)`), `upfirdn`, `convolve`, `laplacian_2d`, an NPY shape before the payload is read, matrix-product and broadcast result buffers, and a plot RGBA byte product.
- **A size must be a finite integral value strictly below `2^64`.** `zeros([Inf, 1])` used to become a `usize::MAX` dimension because the `[m, n]` form rounded and cast. It is now an error, and a non-integer size vector is not rounded. `n >= 2^64` (compared in `f64`) is rejected; `as usize` no longer saturates a too-large size to `usize::MAX`.
- The element cap is MATLAB's `2^48 − 1`. The byte length must also fit in `isize` (the product is a checked multiply, so a wrapped `usize` count is an error). The message is `<fn>: requested AxB array exceeds the maximum possible variable size`.

## 0.3.34

### Fixed
- **`interp1` treats a non-finite query as a number.** A `NaN` query stays a real `NaN` when `y` is real, including when a fill value is set (the fill does not replace a missing query). `Inf` is outside `[min(x), max(x)]`: the default is `NaN`, a numeric fifth argument fills it, and `"extrap"` extends the end interval. Previously both came back as a complex `NaN` and ignored the fill and `"extrap"`.
- **Dense `chol` rejects a diagonal that is not real.** That pivot is not positive. One output errors. `[R, p] = chol(A)` reports the 1-based pivot and returns the leading factor. Previously the real part was used, so `R' * R` did not restore `A`. A scalar is a 1×1 matrix, so `chol(4)` is `2`. It used to error.
- **`interp1(..., "linear", "extrap")` of `±Inf` stays on the line.** A zero slope keeps the endpoint. A nonzero slope is `±Inf` with that sign. The old `y0*(1-b) + y1*b` form was `0*Inf` when an endpoint was 0.

## 0.3.33

### Added
- **`xcorr` and `xcov`.** Cross-correlation with the zero lag in the middle. Positive lag `m` is `sum_n x(n+m) conj(y(n))`. `[r, lags] = xcorr(x, y, maxlag, scale)` returns lags from `-maxlag` to `+maxlag`. With `maxlag` omitted the result has length `2N−1`, `N` the longer input. `scale` is `"none"` (the default), `"biased"`, `"unbiased"`, or `"normalized"` / `"coeff"`. A vector stays a row and an n×1 matrix returns a column. A matrix with several columns correlates every column pair. `xcov` removes each signal's mean first. `convolve` is unchanged.

## 0.3.32

### Breaking / behavior changes
- **Sparse storage drops only an exact zero.** An entry whose norm is below `1e-15` used to be removed on construction, on `set`, and after arithmetic. `nnz(1e-16 * speye(n))` was 0; it is now `n`. `+0` and `-0` are still structural zeros, including when two stored entries cancel to an exact zero. NaN and Inf stay stored. The relative pivot tests in sparse `chol` and `lu` are unchanged, so `1e-14 * speye(n)` still factors and a genuinely singular matrix still fails.

## 0.3.31

### Added
- **`[p, S] = polyfit(x, y, n)` and `[p, S, mu] = polyfit(x, y, n)`.** One output is unchanged. `S.R` is the triangular factor from the fit's QR, `S.df` is `length(x) - (n + 1)`, and `S.normr` is the residual norm. `mu` is `[mean(x), std(x)]` with the sample standard deviation, and the three-output coefficients are for the centered variable. `polyval(p, x, S, mu)` evaluates that fit. A Vandermonde larger than 100,000,000 entries errors before it is allocated.
- **`interp1` methods `"pchip"` and `"makima"`.** `"pchip"` is Fritsch–Carlson. `"makima"` is modified Akima. A numeric fifth argument fills queries outside the data range. `"extrap"` is unchanged.

## 0.3.30

### Added
- **Dense `chol`.** `R = chol(A)` is the upper factor, `A = R' * R`. `chol(A, "lower")` returns `L` with `A = L * L'`. One output errors when a pivot is not positive. `[R, p] = chol(A)` does not error: `p` is `0` on success, and otherwise the 1-based index of the failing pivot. A sparse `chol` still returns a factor handle.
- **`[L, U, p] = lu(A, "vector")`.** `p` is 1-based and `A(p, :) = L * U`. `[L, U, P] = lu(A)` is still the permutation matrix. Two outputs still absorb the permutation.

### Breaking / behavior changes
- **A square Hermitian positive-definite `\` uses Cholesky, and a triangular `\` uses a triangular solve.** The value can move in the last digits versus the LU result. A Hermitian matrix that is not positive definite still uses LU. Rectangular `\` is unchanged.

## 0.3.29

### Breaking / behavior changes
- **`A \ b` reads a vector as a column.** One solution is `n×1`. `A \ v` for a length-`n` vector solves. An explicit one-row matrix still has one row and does not match a tall `A`. `b'` of a vector is already a column, so scripts that transposed keep working.
- **A singular square `\` stays on LU.** A zero pivot produces `Inf` when the residual is nonzero, and prints `warning: matrix is singular to working precision`. It no longer replaces that result with a finite QR solution. A rectangular `\` is still the basic QR solution (free variables 0), not the minimum-norm solution.
- **Square sparse `A \ b` uses `spsolve`.** It does not build a dense matrix. One column returns the same value as `spsolve`. A rectangular sparse matrix densifies only up to 2,000,000 entries; a larger one errors.
- **`linsolve` uses the same path as `\`.** A dense solution is `n×1`. A singular matrix warns and returns the LU result instead of raising an error.
- **A real `n×1` column combined with a same-length vector is element-wise.** `x .* h` has length `n`. It does not expand to an `n×n` matrix. `x * h` is still the outer product.

## 0.3.28

### Added
- **`[Q, R, p] = qr(A)`.** Three outputs column-pivot. `p` is a 1-based permutation vector and `A(:, p) = Q*R`. A zero column moves to the end. `"vector"` is the same vector. `"matrix"` returns an `n×n` permutation matrix `P` with `A*P = Q*R`. `qr(A, 0)` with three outputs is the economy factor plus `p`. One and two outputs stay the unpivoted factor from 0.3.24.

## 0.3.27

### Added
- **`A .\ B`.** Element-wise division with the arguments swapped: `A .\ B` is `B ./ A`, including the same broadcasting. A scalar `a .\ b` is `b / a`. The operator runs on the existing `./` kernel, so a real array stays real and is not copied first.

### Breaking / behavior changes
- **A scalar on the left of `/` is right division.** `2 / M` and `2 / v` solve `X * M = 2` instead of dividing element-wise. A 1×1 left side against a matrix with more than one column is a dimension error. `M / 2` and `v / 2` stay an element-wise scale. Two vectors with `/` are still an error; use `./` or `.\`.
- **`B / A` uses the conjugate transpose.** Right division is `(A' \ B')'`. `eye(2) / [1, j; 0, 1]` is `[1, -j; 0, 1]`. The 0.3.24 reduction used `.'` and put `+j` in that entry. Real matrices are unchanged.

## 0.3.26

### Breaking / behavior changes
- **A single size is a square matrix.** `zeros(n)`, `ones(n)`, `rand(n)`, `randn(n)`, and `randi(imax, n)` (also `randi([lo, hi], n)`) allocate n×n. They used to allocate a length-n vector. A row is `zeros(1, n)`, `randn(1, n)`, or `randi(imax, 1, n)`. A column is `zeros(n, 1)`. `zeros(1, n)` stays a matrix, not a vector. `rand()` and `randi(imax)` stay scalars. `eye(n)` was already n×n.
- **`randi` takes a second size.** `randi(imax, m, n)` and `randi([lo, hi], m, n)` are m×n.
- **Integer constructors follow the same shape.** `zeros(n, "int32")` and `ones(n, "int32")` are n×n. A row is `zeros(1, n, "int32")`.
- In-tree scripts, notebooks, gallery sources, and `perf/` benches that wanted a length-n sequence now pass `1` as the row count. `perf/bench_builtins.rlab` uses `randn(1, N)` with `N = 100000`, and `bench_convolve.rlab` uses `randn(1, 48000)`, so those benches do not allocate an n×n matrix.

## 0.3.25

### Breaking / behavior changes
- **`std` and `var` take a weight, then a dimension.** `std(x)` is still the sample standard deviation (divide by `n − 1`). `std(x, 1)` and `var(x, 1)` divide by `n`. A nonnegative weight vector divides by the sum of the weights. The dimension is the third argument: `std(M, 0, 2)` is the old `std(M, 2)`. `std(M, 2)` is now an error, because `2` is not a weight. Empty input is NaN (it was 0). One observation is still 0. A NaN in the data makes that reduction NaN. Complex data is still `Σ|x − mean|²` over the same divisor.
- **`median` rejects complex input.** A nonzero imaginary part is an error. `median([])` is NaN (it was an error). Real medians are unchanged, including the even-length average of the two middle values.
- **`sort` compares complex values by magnitude, then phase, and sorts a matrix along a dimension.** Real values still sort numerically. NaN is higher than `+Inf`: ascending leaves NaNs last, descending leaves them first. Ties keep their original order. `sort(M)` sorts each column; `sort(M, 2)` sorts each row; `sort(A, dim, "descend")` does both. A vector is a row, so `sort(v)` sorts along its length and `sort(v, 1)` leaves it in place. `[s, i] = sort(A)` still returns 1-based indices.
- **`diag` of one element is a 1×1 matrix.** `diag(5)` and `diag([5])` have `size` `[1, 1]` and entry 5. They used to be the scalar 5. `diag([1, 2])` is still 2×2. A 1×1 matrix still adds and multiplies with a scalar.
- **`trace` requires a square matrix.** `trace` of a rectangle is an error. It used to sum `min(rows, cols)` diagonal entries. A square trace is unchanged, and `trace` of a scalar is still that scalar.

## 0.3.24

### Added
- **`A \ b` and `mldivide(A, b)`.** Left division. A square nonsingular matrix uses LU with partial pivoting. A rectangular matrix, and a square matrix that is singular to working precision, uses column-pivoted QR least squares. A singular or ill-conditioned matrix prints a warning and still returns a basic solution (free variables are 0). A scalar left operand divides element-wise. A vector is a row, so a column right-hand side is `b'`.
- **`B / A` and `mrdivide(B, A)`** when both sides are matrices, or one side is a row. Solves `X * A = B`. A scalar on either side of `/` is unchanged (still element-wise). Two vectors with `/` are still an error; use `./`.
- **`qr`.** `[Q, R] = qr(A)` is an unpivoted Householder factorization. `qr(A, 0)` (also `"econ"` / `"economy"`) is the economy form. One output is `R`. The diagonal of `R` is real and non-negative.
- **Dense `lu`.** `[L, U, P] = lu(A)` returns `P * A = L * U`. `[L, U] = lu(A)` absorbs the permutation so `L * U = A`. A sparse `lu` is unchanged: it still returns a factor handle for `solve`. One output of a dense `lu` is an error.
- **`polyfit(x, y, n)` and `polyval(p, x)`.** `polyfit` is QR least squares on the Vandermonde matrix, coefficients in descending powers. `polyval` is Horner and keeps the shape of `x`.
- **`interp1(x, y, xi, method)`.** Methods are `linear` (the default), `nearest`, `previous`, `next`, and `spline` (not-a-knot). Outside the range the result is `NaN` unless `"extrap"` is given.
- **`null(A)` and `orth(A)`.** Orthonormal bases from the SVD, with the same cutoff as `rank` (`max(m, n) · eps · σ_max`).

## 0.3.23

### Added
- **`filter(b, a, x)`** applies a causal direct-form filter. `a` is normalised so `a(1) = 1`. `a = [1]` is an FIR. `x` may be complex. `[b, a] = butterworth_lowpass(...)` and `[b, a] = butterworth_highpass(...)` now return the monic denominator as well as the numerator; a single output is still just `b`.
- **`var`** is the sample variance, `std²`, with the same shapes and the same complex rule as `std`. There is no divide-by-n flag.
- **`cond(A)`** is the 2-norm condition number `σ_max/σ_min`. `cond(A, 1)` and `cond(A, Inf)` are `‖A‖ ‖A⁻¹‖` and require a square matrix. A singular matrix returns `Inf`.

### Fixed
- **`det` of a matrix with a tiny column.** Elimination used to skip any pivot below `1e-14`, so `det([1e-20, 1; 1e-20, 1e-20])` was `1e-40` instead of `-1e-20`. A nonzero pivot is now used. Only an exact zero is left on the diagonal.
- **`inv`, `linsolve`, and dense `spsolve` of a well-conditioned but tiny matrix.** `inv(1e-16 * eye(n))` was rejected as singular by an absolute pivot cutoff. The test is now relative to the largest entry (`eps · n · scale`). A genuinely singular matrix still errors. NaN and Inf entries error instead of producing NaN.
- **Sparse `chol` and `lu` of a small positive-definite matrix.** A pivot below `1e-12` (Cholesky) or `1e-14` (LU) was indefinite or singular even when it was the scale of the whole matrix. `chol` of `1e-14 * speye(n)` now factors. Entries below the sparse drop tolerance `1e-15` are still stored as structural zeros.
- **`rank`.** It counted `|λ(AᴴA)|` above `sqrt(eps)` times the largest, so a singular value of `1e-10` was dropped and a roundoff-negative eigenvalue could look like a small singular value. Rank now uses the same SVD as `svd` / `pinv`, with the documented cutoff `max(m, n) · eps · σ_max`. A nonzero finite vector has rank 1; only an exact zero has rank 0.
- **`freqz` frequency grid.** `n` points are `f_k = k · fs / (2n)` on `[0, Nyquist)`. Rounding `2n` up to a power of two used to stop short of Nyquist whenever `2n` was not already a power of two, and a filter longer than that FFT was sampled on the wrong grid. Power-of-two requests are unchanged.
- **`norm(S, 2)`** is the spectral norm, matching `norm(full(S), 2)`. It was the Frobenius norm. `norm(S)` and `norm(S, "fro")` stay Frobenius. Any other sparse `p` is an error instead of a silent Frobenius.
- **`log10` and `log2` of a negative real** are the principal complex value (`log10(-1) = iπ/ln 10`), the same branch `log` and `sqrt` already use. They used to return `NaN`.
- **`median` of a slice containing NaN** returns NaN. It used to panic.
- **`expm`** reports an error if the Padé denominator cannot be inverted. It used to return the identity.

### Breaking / behavior changes
- **`rank` can go up.** A singular value between about `1e-8 · σ_max` and `eps · σ_max` now counts. `rank` of a nonzero vector smaller than `1e-12` is 1. Re-check scripts that compared `rank` for exact equality on ill-conditioned or tiny data.
- **`freqz` moves** when `2 · n_points` is not a power of two, or when the filter is longer than the old padded FFT. `freqz(h, 512, sr)` and `freqz(h, 1024, sr)` are unchanged.
- **`norm(S, 2)` changes** from Frobenius to the largest singular value. `norm(S)` does not.
- **`log10(x)` and `log2(x)` for `x < 0`** are complex. Code that tested the result with `isnan` should branch on the sign first, or use `log10(abs(x))`.
- **`inv` / `linsolve` / `spsolve` / `chol` / `lu` succeed** on some matrices they used to reject, and **error** on NaN or Inf input that used to come back as NaN.
- **`[b, a] = butterworth_lowpass(...)`** (and the highpass) is new. `b = butterworth_lowpass(...)` is unchanged and is still only the numerator.

## 0.3.22

### Fixed
- **Plot titles no longer sit on axis labels.** In notebook HTML and in `notebook watch`, a subplot's x-axis title was drawn on the first row and its y-axis title on the first column, so a lower panel's "Frequency" landed on the title of the panel above and a right-hand "Magnitude (dB)" was drawn on top of the left-hand one. Each axis is now tied to its own panel. The title sits above that panel and grows upward, a newline in `title` starts a new line, and a long title wraps instead of running through the trace or the next subplot. A colour bar stays beside its own panel. On SVG, PNG, GIF, and PDF (the same drawing), a very short axis — an equal-aspect plot that is almost a line — no longer stamps every tick label on one pixel, and a title that does not fit the panel wraps onto more lines inside it. The colours are the theme's text colour on the plot background.

## 0.3.21

### Breaking / behavior changes
- **`kron` treats a vector as a row.** A vector was taken as a column, so `kron(c, v)` of a column and a row returned a stacked `9×1` column instead of the `3×3` outer product, `kron(v, w)` of two rows a column, and `kron(A, v)` a `6×2` matrix instead of `2×6`. Now a vector is `1×n`, as `size` reports it: `kron(row, column)` and `kron(column, row)` are outer products, `kron(row, row)` is a row, and a `1×1` result is a scalar. Matrix-by-matrix and column-by-column products are unchanged. Migration: a script that relied on the old column result should pass `v'` explicitly.
- **`eig` of a Hermitian or real symmetric matrix returns real eigenvalues in ascending order**, with orthonormal eigenvectors. They came in convergence order, and a complex Hermitian matrix's eigenvalues carried tiny imaginary parts (around `1e-17`). Code that indexed `eig(S)(1)` expecting a particular eigenvalue should now expect the smallest.
- **Eigenvector signs and phases may differ** from earlier versions for every `eig` call: they now come from the Schur form, have unit 2-norm, and a complex eigenvector is rotated so its largest component is real. Each column is still an eigenvector; compare `A*V - V*D`, not `V` itself. The order of general (non-Hermitian) eigenvalues and of `roots` can also change.
- **`eig` of a matrix with `Inf` or `NaN` is an error**, as is a QR iteration that does not converge. Both used to return values.

### Fixed
- **`eig` of block-diagonal and reducible matrices.** When the matrix split into independent blocks, the QR iteration kept running on the whole matrix and, after 100 iterations, accepted unconverged values: two random 3×3 blocks gave eigenvalues off by up to 77 %, with no warning. Every QR iteration now works on the active block only. The same split affected `roots`, `lqr` and `care`, which use the same solver, and could make the non-symmetric `eigs` path fail.
- **`eig` with very large or very small entries.** `eig(1e200 * [1 2; 3 4])` returned `NaN` and `eig(1e-200 * [1 2; 3 4])` was 53 % off: the 2×2 formula squared the trace. The matrix is now scaled and balanced first.
- **`eig` eigenvectors for repeated eigenvalues.** `[V, D] = eig(eye(3))` returned three identical columns, and `[2 1 1; 1 2 1; 1 1 2]` dependent ones, because each vector came from a separate inverse iteration. They now come from the Schur form (or the symmetric solver), so a diagonalisable matrix gets independent eigenvectors. Eigenvectors of close eigenvalues are also accurate again (residuals of `1e-7`–`1e-12` are now about `1e-16`).
- **Complex eigenvalues of a real matrix are exact conjugate pairs**, and real eigenvalues have real eigenvectors (they differed by about `1e-14`).
- **`lqr` and `care` with repeated stable closed-loop poles** (for example two identical decoupled subsystems) no longer fail with a singular eigenvector matrix.
- **`diag` of a column vector.** `diag([1; 2; 3])` and `diag(v')` returned the first element instead of a `3×3` diagonal matrix: an `n×1` (or `1×n`) matrix was read as a matrix to take the diagonal of. Every vector shape now builds a diagonal matrix, as in `diag(v)`.
- **`diag(5)`** returns `5` (it was an error), and `diag(5, k)` builds the `(1+|k|)`-square matrix.
- **`diag(v, 1.5)`** is an error: `k` must be an integer. It was truncated to `1`.

## 0.3.20

### Added
- **Communications notebook: Viterbi decoding of convolutional codes** (`examples/notebooks/comm/viterbi_fec.md`, the first notebook under `examples/notebooks/comm/`). It covers:
  - The constraint-length-7 (133, 171) code at rates 1/3, 1/2, and punctured 2/3 and 3/4.
  - A soft-decision Viterbi decoder written in rustlab script.
  - BPSK over AWGN: BER curves simulated with `parmap`, coding gain at 10⁻⁴ against the Shannon limit, hard vs. soft decisions, and decoder error bursts.

### Fixed
- **`true` and `false` inside user functions.** A function body (and so a `parmap` task that calls one) reported `undefined variable 'true'`. Function scopes now start with every built-in constant, the same list `clear` keeps.
- **A line spec after a single x/y pair.** `plot(x, y, "r--")`, `plot(x, y, "ko")` and the same in `semilogx`, `semilogy` and `loglog` drew a solid line in the next default color and used the spec as the title. Only a bare color letter (`"r"`) worked. The spec now sets color, style and markers as it does between several pairs. A one-word title such as `plot(y, "Gold")` is unchanged.

## 0.3.19

### Added
- **Ctrl+C aborts a long viewer plot.** During the envelope scan or the socket write, Ctrl+C prints `plot aborted` and returns to the prompt (`rustlab run` exits 0 and stops the script). The handler is installed only for that plot, and only when stdin is a terminal, then the previous Ctrl+C behavior is restored. Ctrl+C at the prompt still prints `(interrupted)`. Ctrl+C while a script is running and not inside a plot still stops the process. A half-written frame drops that socket (a short length prefix would desynchronise the viewer). The viewer process stays up. The next plot connects again, local or remote; that reconnect sends Reset, so figures already open in the viewer are cleared. A live figure reconnects without Reset. The aborted send is not blended into the time estimate. One encode, and one heatmap raster, still run to completion once started.
- **A warning before a slow or heavy viewer plot.** Before rustlab reduces or sends a plot, it estimates the wall time and the extra memory of that path. The first guess is a few nanoseconds per sample scanned, per byte encoded, and per byte written. Each real send measures those three and blends the measurement in, half and half, so the next warning uses this machine and this connection. A send under 64 KiB, and a scan under 100,000 samples, updates a fixed per-send latency and not the rate, which is how a remote viewer's round trip is counted. Scan and encode are one estimate for the process. Transfer rate and latency belong to that viewer connection (the connect ping is the first sample). Nothing is saved to disk. The arrays the script already holds are not counted again. It prints one line on stderr when the estimate is at least about 1 s, or the extra memory is at least an eighth of available memory (64 MiB when that figure cannot be read). With the initial rates a 1e8-point line estimates about 0.4 s and stays quiet. About 2.5×10^8 samples estimates 1.0 s and prints `viewer: warning: plotting 250000000 samples will take an estimated 1.0 s and an estimated 272 KiB extra memory; reducing each line to a min/max envelope of at most 8192 samples (4096 columns, about 144 KiB sent) before sending.` A 1e7-point line estimates about 40 ms and stays quiet. After a slow link is measured, a smaller plot can warn on the next send. A bar chart, heatmap, or surface under the 32 MiB frame cap stays quiet unless one of those gates trips. The cap itself is a protocol limit, not a warning threshold. Over it the line is the terminal fallback: `viewer: warning: bar series of 2000000 bars is about 34.3 MiB, over the 32 MiB viewer limit — not sending; drawing this figure in the terminal. The viewer stays connected.` A live heatmap over the cap is not sent and is not drawn in the terminal: `viewer: warning: heatmap 4096 by 2048 is about 32.0 MiB, over the 32 MiB viewer limit — not sending.` Each plot warns once (a live stream, once per thread). Notebook renders do not print these lines.

### Fixed
- **Large line plots reach the viewer.** `plot` of a long series (for example `linspace` of 1e8 points) was packed into one IPC frame. Two million samples already encode to about 36 MiB, and the viewer rejects anything over 32 MiB (`MAX_MSG_LEN`), closes the socket, and rustlab only saw a broken pipe — so it printed `connection lost` and drew the figure in the terminal. A line, scatter, or stem longer than 8192 samples is now reduced to a min/max envelope of about 4096 columns before it is sent: each column keeps the original samples at the lowest and highest y, so peaks stay at their real x. The initial view matches the full data. Zooming in shows that envelope. A payload that still does not fit (a huge bar series, heatmap, or surface) is not written; rustlab draws that figure in the terminal, and the viewer stays connected. A viewer that actually exited still prints `connection lost` and stays on the terminal until `viewer on`.

## 0.3.18

### Fixed
- **`profile()` reports throughput for matrix products.** `[matmul]` (and, with `rustlab run --profile=ops`, each operator row and `[transpose]`) left In, Out, and Mbit/s at 0: the timer was recorded but the operand and result sizes were not. Those columns now use the same stored-byte rule as a function call (8 bytes per real element, 16 per complex element), so `C = A * B` and `C = A' * B` show the multiply's throughput. `[index]` and `[index-assign]` still time the subscript only.

## 0.3.17

### Added
- **Matrix products on the Apple M4 matrix unit.** On a CPU with the Arm Scalable Matrix Extension and `f64` outer products (Apple M4), a real matrix product of about 25³ multiply-adds or more runs on the matrix unit instead of the vector units: 512 × 512 × 512 at about 390 GFLOP/s instead of 50, and the products of a small transformer layer 2–4× faster. Other CPUs, complex products and small products are unchanged. The kernel is in-tree Rust (`rustlab-core/src/matmul/sme.rs`), detected at run time; `RUSTLAB_NO_SME=1` turns it off.
- **Real numbers are stored as real numbers.** An array whose elements are all real now holds 8 bytes per element instead of 16. The script sees no difference: values, printing, `save` output, comparisons and `parmap` results are the same as with complex storage (an example-by-example comparison is part of the test suite). Operators, `*`, indexing reads and writes, `reshape`, transpose, `[…]` of one row, `sum`, `mean`, `softmax`, `outer`, the elementwise math functions (`exp`, `tanh`, `sqrt`, `gelu`, …), `zeros` / `ones` / `rand` / `randn` and `parmap` results keep real data real. Code that only handles complex arrays still works, through a complex copy. On the `rustlab_llm` GPT training step (8 windows, M4 Max) the step went from about 56 ms to about 29 ms (35,000 tok/s) together with the matrix-unit products.
- **`[widen]` and `[promote]` profile rows** count those complex copies and the real arrays converted to complex by a write, with their time and bytes.
- **`RUSTLAB_COMPLEX_STORAGE=1`** stores every array as complex, as before, for comparing results.

### Breaking / behavior changes
- **Real array ∘ real scalar, and outer products of real vectors, give real results.** `[1 Inf] * 2` is `[2 Inf]` (it was `2, Inf + NaN·i`, from `0 · Inf` in the complex product), `[1 2] / 0` has zero imaginary parts, and the imaginary part of such a product is never `-0`. This is the rule `.*` and `./` between two arrays already followed. Powers are unchanged: `[-8 8] .^ (1/3)` is still complex.
- **Real matrix products on an M4 round differently.** Each element is a fused multiply-add chain in order along the inner dimension, so results can differ from 0.3.16 in the last digits; the `rustlab_llm` training trajectory moved by 1.4e-15 relative. `RUSTLAB_NO_SME=1` gives the 0.3.16 results.
- **Profile byte columns count storage.** `In (KB)` / `Out (KB)` are 8 bytes per element of a real array and 16 per complex element, so real data shows half the bytes it did.
- **`sum` and `mean` of a vector add in a different order, and are much faster.** They add in fixed blocks of 4,096 elements, 8 complex lanes at a time, and use several cores from 131,072 elements. `sum` of 811,008 numbers takes about 0.09 ms instead of 1.7 ms. The result is the same on every run and on any number of threads. It can differ from 0.3.16 in the last digits once a vector has more than two elements, because the old order was left to right. Integer-valued sums are exact either way. Re-validate scripts that compare a floating-point `sum` or `mean` for exact equality. `sum(M)` / `sum(M, 2)` on a full matrix are unchanged.

### Fixed
- **`run` with a relative path that has a folder in it.** Since 0.3.14, `run "sub/x.rlab"`, `run "../../lib/x.rlab"` and similar paths failed with *No such file or directory*: `run` changed into the script's folder and then opened the relative path again from there. `run "../lib/x.rlab"` only worked by coincidence. The path is now resolved against the calling directory before the change, so every relative form works as it did in 0.3.13, and `load` inside the script still sees the script's own folder.

## 0.3.16

### Added
- **Word-level marks in the `notebook watch` diff.** Inside a modified paragraph, heading, list or quote, removed words are struck through on a red tint and added words sit on a green tint. Math, inline code and links change as a whole. When fewer than half the words survive, the pair is shown as removed plus added. An added paragraph reads as all new text. Changed tokens in a code cell's diff listing are underlined, with syntax colors kept.
- **Rendered / Source view.** **View → Source** (`?view=source`) shows a read-only unified diff of the notebook's `.md`: old and new line numbers, word marks inside changed lines, and hunks named after the nearest heading. Lines unique to both sides anchor the match, so a removed section reads as one block. Each hunk is in the change list and `[` / `]` step through them.
- **Theme tokens `--rl-dx-add-word` and `--rl-dx-del-word`** for the prose word tints, tested so body text stays at 4.5:1.

### Breaking / behavior changes
- **A modified paragraph with little left in common now counts as two changes** (one removed, one added) instead of one modified, so the counts in the chip and the menu can go up. A heading or paragraph rewritten with fewer than half its words kept shows the old text collapsed as removed.
- **A notebook too large for the rendered diff** (over 1500 units or 512 KiB) now opens in the Source view, where 0.3.15 showed the page unmarked with "diff was too large".

## 0.3.15

### Added
- **Compare presets in `notebook watch --git-diff`.** The `⋯` menu's **Compare** list offers **Uncommitted changes** (working copy vs `HEAD`, the default), **This branch vs main** (working copy vs the merge base, like a pull request; hidden on the default branch), **Last commit** (`HEAD~1` vs `HEAD`; disabled on a root commit) and **Other…** (any **base** and **compare** refs). Each shows its change count, from the new read-only `GET /git/changes`. The ref lists are grouped into branches, tags and recent commits with relative times.
- **Status chip and change list.** A chip under the toolbar says what is shown, for example *Showing uncommitted changes · vs last commit 5f01f1f · 4 changes*; clicking it opens the menu. The menu lists every change with its kind and place (`Frequency response ¶1`, `Code cell 2`); click one to jump there. `[` and `]` still step.
- **`git-merge-base`** joins the allowed plumbing binaries. It only receives two commit ids that `rev-parse --verify` already returned.

### Breaking / behavior changes
- **New diff URL scheme.** Pages use `?changes=uncommitted|branch|last|custom|off`, with `base` (before) and `compare` (after; absent is the working copy) for `custom`. Old links still resolve: without `changes`, `?diff=<ref>` is the before side and `?base=<ref>` the after side, and `?diff=HEAD` alone is **Uncommitted changes**. In the new scheme `base` means the before side, the opposite of the 0.3.12 `base`. Update bookmarks or scripts that build `?diff=…&base=…` links if they also add `changes`.
- **Two refs no longer swap by commit date.** `base` is always the before side and `compare` the after side, and the page shows the `compare` side's text. In 0.3.12–0.3.14 the newer commit was shown whichever field it was in.
- **The diff looks different.** Changes are a 4 px bar beside the text (green added, blue modified, red removed) with no background wash and no amber. Prose is compared per heading, paragraph, list, table or quote instead of per run of prose between code cells, so a removed section now appears, and one edit no longer marks the whole run. Removed text collapses to one line that opens on click. A changed code cell shows its source once, as the diff, with syntax colors, instead of the listing plus a second line diff. **Show diff** is now **Show changes**, and `index` is no longer a list entry (it still works typed as a ref). The `--rl-diff-*` theme variables are replaced by `--rl-dx-add-bar`, `--rl-dx-mod-bar`, `--rl-dx-del-bar`, `--rl-dx-add-line` and `--rl-dx-del-line`; a stylesheet that used the old names needs the new ones.

## 0.3.14

### Added
- **`input`, `fgetl`, `keyboard`, and `ischar`.** `input(prompt, "s")` returns one line as a string and does not execute it. `input(prompt)` evaluates one pure expression (literals, variables, arithmetic, and pure builtins). `fgetl(stdin)` returns the line, or the scalar `-1` at end of input. `ischar` distinguishes those two. `keyboard` pauses at `K>> ` on a terminal; `return` or `dbcont` resumes, and `dbquit` aborts the script (exit 1). `exit` at `K>> ` stays in the session. A nested pause prompts `K2>> `.
- **REPL continuation for `while`, `if`, `for`, and `switch`.** An unclosed block at `>> ` continues at `.. ` until `end`. Ctrl-C or Ctrl-D during the continuation abandons the buffer and stays in the REPL.
- **`ans`.** A printed top-level expression is stored in `ans`.
- **`stdin`.** The handle `fgetl` reads. `clear` restores it.
- **History can be turned off.** `~/.rustlab_history` is mode 0600. `[repl] history = false` or `RUSTLAB_NO_HISTORY=1` skips the load and the save. The environment variable forces history off when the rc key is true. `input` and `fgetl` lines are not recorded. `keyboard` lines are.
- **Echo chat example.** `examples/language/chat_loop.rlab` reads with `input(prompt, "s")` and prints the line back. An empty line or end of stdin ends it. It does not call the network.

### Breaking / behavior changes
- **A top-level expression now binds `ans`.** A script or REPL session that already used the name `ans` for its own variable will see that name overwritten by the next printed expression. An assignment, a trailing `;`, and a value printed inside a function do not write `ans`. `clear` removes it. Rename an existing `ans` if a later bare expression must not replace it.
- **`run` follows the script directory when no path jail is set.** The REPL `run` command and the `run` statement change the process directory to the script's directory for that run, then restore the previous directory. Relative `load` and `save` in the script therefore resolve next to the script, matching `rustlab run`. Inside a notebook the path jail is set, the directory is left unchanged, and the jail still rejects a path that escapes the notebook root.
- **`keyboard`, `dbcont`, and `dbquit` error when stdin is not a terminal.** A piped script cannot enter the debugger. Notebook render, `notebook watch`, and `parmap` refuse `input`, `fgetl`, and `keyboard` before any read.

## 0.3.13

### Breaking / behavior changes
- **`parmap` workers use the caller's path jail and plot context.**
  `save`, `load`, and `run` inside `parmap` are accepted or rejected the
  same way they are on the calling thread. A worker does not keep that
  jail after the task, so a later unjailed `parmap` is not stuck with a
  notebook root. Plot context (`Notebook` / `Headless` / `Terminal`) is
  installed for the task as well.
- **`whos`, `sparameters` (file form), `cache enable`, and `cache add file`
  honor the path jail.** Previously those reads and the cache store path
  skipped `check_path`, including on the calling thread. With no jail
  (REPL, `rustlab run`) the path is unchanged. Inside a notebook, a path
  outside the jail fails with `path escapes notebook directory`. The
  default `cache enable` store (`.rustlab/cache.db`) is checked too.

### Changed
- **`notebook watch` keeps Comments in the `⋯` menu.** The toolbar is
  `⋯` and **Source**. **Comments** is a labeled switch beside **Show
  diff**. It is still the `#rl-comments` checkbox, so the margin hides
  the same way, and the choice is still `sessionStorage`
  `rl-comments-visible`. Comments on does not mark the icon. A dot means
  diff is on or comments are hidden. Static HTML keeps the checkbox in
  the page header.

### Fixed
- **Notebook render rebases a link that leaves the notebook collection.** A source link such as `[parmap](../../docs/quickref.md)` from `examples/notebooks/` still points at that file, which is what `notebook check` resolves. HTML, Markdown, LaTeX, and PDF written one directory higher (the gallery) emit `../docs/quickref.md`. A link to another file in the collection stays as written, and a target that does not exist is left unchanged. Fenced code, inline code, and images are not rewritten. An in-place render and `--obsidian` keep the source links.
- **Notebook `cache status` no longer prints the machine's absolute path.** The store path is still the resolved file. Inside a notebook it is shown relative to that notebook's directory (`.rustlab/cache.db`), so a rendered page does not embed the host path. The REPL, which has no path jail, still prints the path it opened.
- **`disp`, `print`, and integer `fprintf`/`sprintf` keep every `uint64` digit.** Those calls used to widen an integer to `double` first. `f64` cannot hold `2^64-1`, so `disp(uint64(0xFFFFFFFFFFFFFFFF))` printed `18446744073709552000` and an `int32` array printed as `1.000000`. They now see the integer: `disp`/`print` use the class tag (`18446744073709551615  (uint64)`), and `%d`/`%u`/`%o`/`%x` print that value. `%f` still converts to double.
- **`rustlab-notebook check` no longer warns on a `<details>` mention or a printf `%%`.** W002 counts `<details>` / `</details>` only outside fenced blocks and backtick spans, so prose like `` native `<details>` `` is not an unclosed disclosure. The scan steps whole UTF-8 characters, so an em dash in the same file does not abort the check. W007 does not treat `%%` inside `${expr:format}` or `\${expr:format}` as a margin comment (that is sprintf's literal percent, including `${ratio:%.1f%%}`). A real unclosed tag or `%%`, including one after a template that never closes, still warns.
- **Allocating elementwise fills no longer publish an uninitialised
  buffer.** The parallel `+` / `.*` / `par_map` / reshape / `parmap` row
  pack paths still write each result once (no zero-fill pass). `set_len`
  runs only after every slot of every chunk was written. A kernel that
  stops short panics instead of exposing uninitialised memory.
- **Notebook git diff follows the files git would list.** The working
  copy is `git ls-files --cached --others --exclude-standard`, so ignored
  paths and a nested repository's files are not reported as added.
  Symlinks are not followed. Notebook paths and paths present on the
  other side are kept when the untracked cap trips, so a deletion is
  still shown. CRLF is folded to LF in-process (clean filters are still
  not run), so a line-ending-only file is not a change on every line.
  An unborn branch compares against an empty tree. A renamed notebook
  with edits is paired when the line overlap is unambiguous. The picker
  includes remote-tracking branches, and a branch name may contain `+`.
  A commit or checkout refreshes the open comparison. A missing notebook
  can still be compared by its repo-relative path.
- **A notebook that exists on only one side of a git diff is a notice,
  and the next ref is computed again.** `new file — not on <ref>` (the
  file is in the working copy, or on the shown side, and not on the
  other) and `deleted — not in the working copy` / `not on <ref>` (the
  other direction) replace painting every block green or red. The page
  chrome stays in place, including after **from** is set. A missing blob
  is not cached, and a cached blob is keyed by the repository and the
  commit, so switching **vs** / **from**, toggling **Show diff**, editing,
  or reloading does not keep the one-sided result. `?diff=` still wins
  over the tab's saved ref.

## 0.3.12

### Added
- **TOML and YAML fences are highlighted in notebooks.** A fence tagged
  `toml`, `yaml`, or `yml` is display-only (nothing in it runs) and is
  colored in HTML, `notebook watch`, LaTeX, and PDF: comments, keys,
  strings (including multiline and YAML block scalars), numbers, booleans
  and `null`, dates, TOML tables and arrays of tables, YAML anchors and
  aliases, list dashes, and `---` / `...`. Colors are the existing rustlab
  token roles, so mocha, macchiato, frappé, and latte stay readable. A
  fence with no language tag stays plain text. Other tags are unchanged.
  Markdown export still copies the fence through for the host renderer.
- **`rustlab-notebook watch --git-diff` compares a notebook with git.**
  Git is off unless that flag or `[notebook] git_diff = true` is set.
  While it is off the server does not spawn git, and **Show diff** in the
  toolbar `⋯` menu is unavailable with a short hint. Turning it on prints
  a terminal warning, and the menu notes that git reads the repository
  config: use it only on a repository you trust. Optional `--diff [ref]`
  sets the default ref (bare `--diff` is `HEAD`) and does not enable git
  by itself. **Show diff** then turns on a compact picker, and a dot on
  the icon shows that diff is on. On/off is the `?diff=` query plus
  `sessionStorage` for the tab. **vs** is a ref (`?diff=<ref>`, default
  `HEAD`) and an optional **from** side (`?base=<ref>`, default the
  working copy). Typing filters the list; Enter picks a match or a valid
  ref that is not in the list; Esc closes the list. The lists are local
  branches (current branch first, then `main`), recent tags, and recent
  commits, from read-only `GET /git/refs`. Changing a side reloads that
  page; it does not restart the server and it does not move other tabs.
  `[` and `]` jump to the previous and next change. Working copy vs a ref
  keeps the live outputs and labels them. Two refs show the newer
  commit's text and say the code was not run. The old notebook is never
  executed. Added blocks and lines are tinted green, removed ones red and
  struck through, and changed blocks amber; code lines also carry `+` or
  `-`. Dark tints are translucent. `--diff` and `--git-diff` on the
  re-render-on-save watcher are ignored.
  Git, when enabled, is plumbing only (`rev-parse`, `cat-file`, `ls-tree`,
  `for-each-ref`, `hash-object`, `ls-files`) with the diff computed in
  this process. Each invocation overrides `core.fsmonitor`,
  `core.hooksPath`, `core.pager`, `diff.external`, `protocol.allow`,
  `core.sshCommand`, and `credential.helper`, drops inherited `GIT_DIR` /
  `GIT_CONFIG_*`, and refuses a repository that fails git's ownership
  check. It does not add a `safe.directory` exception and it does not
  fetch.

## 0.3.11

Perf flywheel iteration 02 (requests from `rustlab_llm`,
`perf/iterations/02-requests.md`). Plan: `dev/plans/closed/perf_flywheel_iter02.md`.

### Breaking / behavior changes
- **`--profile=ops` no longer shows `[transpose]` rows for `A' * B`,
  `A * B'` or `A' * B'` on matrices.** The product reads the transposed
  operand directly, so no transpose is formed; the time is in `[matmul]`.
  A transpose of a vector (`v' * M`) or a standalone `A'` still has its
  row. Results are unchanged, bit for bit.
- **Array division by a real number matches scalar division.** `./` (and
  `/` by a scalar) on arrays ran complex division, `x·conj(y) / |y|²`,
  even when `y` was real: about a third of `x ./ y` results differed from
  `x / y` in the last digit, and `[1e200] ./ [1e200]` was `NaN` because
  `|y|²` overflowed. A real divisor now divides each part directly, so
  `x ./ y` equals `x / y` bit for bit, and `(a + bj) ./ y` is
  `a/y + (b/y)j`. A complex divisor is unchanged. Results that depended
  on the old last digit move by one rounding step.
- **Negating a real value keeps it real.** `-v` left `-0.0` in every
  imaginary part, so `angle(-[1, 2])` was `[-π, -π]` and the complex
  branch of `sqrt`, `log` and `.^` put the result on the wrong side of the
  cut (`sqrt(-[4, 1j])` started with `-2j`). Negation no longer makes a
  negative zero, and `angle`, `.^` and the elementwise math builtins read a
  zero imaginary part as real whatever its sign: `angle(-1)` is `π`.
- **`save` keeps small imaginary parts.** NPY wrote real `<f8` data, and
  CSV a real cell, whenever the imaginary part was below `1e-12`, dropping
  it silently. Both now write real data only when the imaginary part is
  exactly zero; real arrays still save as `<f8`. TOML has no complex
  numbers and used to drop parts below `1e-15`, or refuse larger ones. A
  complex scalar, vector, matrix or rank-3 tensor now saves as a table of
  its parts (`__complex_re`, `__complex_im`, each the same shape as the
  value) and loads back exactly. Real values are written as plain numbers,
  as before. Those two field names are reserved, like the `Tensor3` ones.

### Fixed
- **`angle` accepts matrices and rank-3 tensors.** It returned an
  "unsupported type" error for anything but a scalar or vector. It now works
  element-wise and returns a real array of the same shape.

### Performance
- **Products with a transposed matrix operand skip the transpose.**
  `X * W'` and `H' * H` hand the matrix multiply a transposed view
  (conjugating inside the product for `'` on complex data), so no copy of
  the operand is made.
- **Arrays are copy-on-write.** A vector, matrix or rank-3 tensor is shared,
  not copied, when it is assigned to another name, passed to a function or
  builtin, read from a struct field, captured by a lambda, or handed to a
  `parmap` task. The first write to one of the names copies it, so values
  behave exactly as before. Passing a 13 MB struct to a user function went
  from 0.21 ms to 2 µs; the `rustlab_llm` training step is about 45 %
  faster.
- **`reshape` and one-row `[…]` are single passes.** `reshape` of a vector
  or matrix is one tiled transpose (parallel when large), and none when the
  order does not change: a vector to a vector or to the same shape is
  shared. `[a, b, …]` with one row of scalars, vectors and 1×N matrices is
  sized once and filled in parallel; `[v]` shares `v`. Results are
  unchanged. On 811 k elements, `reshape` went from 3.7 to 0.14 ms, a
  14-piece flatten from 2.4 to 0.4 ms, and the unflatten from 4.0 to
  1.5 ms. Large transposes (`A'`) are parallel too.
- **Less interpreter work per statement.** Region writes such as
  `M(r1:r2, :) = A` copy one row segment at a time when the columns are a
  consecutive run (`prim.region_write_128x384` 0.076 → 0.009 ms). The
  variable table uses a small built-in hash in place of SipHash, and a
  reassignment, the loop variable and the `end` binding overwrite their
  entry instead of allocating a new name (`acc = acc + k` loop of 100 k
  iterations 12.7 → 7.9 ms). Element-wise math builtins (`tanh`, `exp`,
  `gelu`, `gelu_grad`, `sin`, …) run in parallel from 16,384 elements.
  Results are unchanged, bit for bit. The `rustlab_llm` forward pass went
  from 12.5 to 9.5 ms and the backward pass from 17.5 to 14.7 ms.
- **Real matrix products have less overhead around the multiply.** The
  realness check and the conversion to real values are one pass, which is
  noticeable at the 100–500 element sizes typical of scripts.

## 0.3.10

Perf flywheel iteration 01 (requests from `rustlab_llm`,
`perf/iterations/01-requests.md`). Plan: `dev/plans/closed/perf_flywheel_iter01.md`.

### Breaking / behavior changes
- **The profile report has a new `Self (ms)` column and new rows.** The table
  is now Function, Calls, Total, Self, Avg, In, Out, Mbit/s (eight columns,
  was seven), nested calls that used to be hidden now have rows, and
  `profile(f)` reports calls `f` makes to other listed names. Migration: a
  parser of the stderr table must expect the extra column after `Total`;
  `TOTAL` is now the sum of main-thread self times.
- **Real matrix products use a real multiply, so last digits can change.**
  When both operands of `A * B` (or a row vector times a matrix) have no
  imaginary parts, the product is formed from the real parts with a real
  GEMM. Sums run in a different order from the complex kernel, so results
  can differ by rounding. A real operand holding `Inf` no longer produces
  `NaN` imaginary parts (the complex kernel computed `Inf·0`), so such a
  product now stays real. Migration: none expected; a test comparing
  products bit-for-bit should compare with a tolerance.

### Added
- **The profiler sees inside user functions.** Every call is recorded where
  it happens, nested calls and `arrayfun` callbacks included, with inclusive
  (`Total`) and `Self` time. A `[top-level]` row holds time outside any
  call, so the Self column sums to wall time (`TOTAL`). `[matmul]` rows time
  matrix products. `rustlab run --profile=ops` adds one row per operator plus
  `[transpose]`, `[index]` and `[index-assign]`. Calls inside `parmap` merge
  as `parmap:<name>` rows (CPU time across workers, not in `TOTAL`).

- **`gelu_grad(x)`** — derivative of `gelu` (same tanh approximation),
  element-wise, for backpropagating through a `gelu` layer.

### Fixed
- **In-script `profile()` now prints its report when `rustlab run` ends**, as
  its help always said. Before, only an explicit `profile_report()` printed.

- **`parmap` no longer copies the caller's variables into every task.**
  Workers start from the built-in constants and the user-defined functions;
  a lambda brings its captured values, and a user function already runs in
  its own scope, so results are unchanged. One worker is built per rayon
  split and reused across its tasks, and vector results are copied into the
  output matrix in parallel. A trivial 8-task `parmap` beside a 104 MB
  variable drops from 6.0 ms to 0.13 ms. `parmap(@feval, …)` still sees the
  caller's variables, because `feval` resolves names there.
- **Real matrix multiply is ~4–6× faster.** A 512×512×512 product went from
  8.4 to 50.8 GFLOP/s; the model shapes in `rustlab_llm` from ~8.6 to
  25–33 GFLOP/s. Complex operands keep the complex kernel. Shared helper:
  `rustlab_core::matmul`.
- **Elementwise operators no longer copy their operands.** A variable used
  in `+ - .* ./ .^` (or with a scalar in `* / ^`) is read in place, a
  temporary operand is overwritten with the result, and arrays of 131,072
  elements or more are processed on all cores. On 811k-element vectors,
  `theta - 0.001 * g` went from 1.9 ms to 0.27 ms and a full AdamW update
  from 19.5 ms to 4.7 ms. Results are bit-identical, including the rule
  that real inputs give real outputs.
- **Indexing reads the variable in place.** `v(a:b)` and `M(:, a:b)` no
  longer copy the whole array before selecting, a run of consecutive
  subscripts is copied as one block (in parallel when large), and integer
  ranges such as `1:n` are filled directly. `sum(Gm(:, 1:n), 1) / 8` on an
  8 × 811k matrix went from 29 ms to 2.7 ms.
- **`sum(M, 1)`** adds whole rows (in parallel when large) instead of
  gathering each column into a new buffer; every column is still summed top
  to bottom, so results are unchanged.
- **User functions move their outputs to the caller** instead of copying them.
- **Transpose is about 2× faster and returns a row-major matrix.** `A'` and
  `A.'` on a variable no longer copy `A` first, and the result is written in
  standard row-major layout with a tiled loop (129 × 512: 53 → 26 µs).
  Before, the result kept a column-major layout, so elementwise operations on
  a transposed matrix missed the fast paths above. Values are unchanged.
- **Real scalar arithmetic is faster.** `+ - * .* / ./` on two real scalars
  skip the general operator dispatch: a 100,000-iteration `acc = acc + k`
  loop went from 16.5 ms to 13.4 ms. Results are unchanged.
- **`S.field` reads copy only the field.** Reading a field of a struct
  variable (or a chain `S.a.b`) used to copy the whole struct first. For a
  model's 13 MB parameter struct read ~30 times per forward and backward
  pass, that was a measurable share of each pass.

## 0.3.9

### Breaking / behavior changes
- **HTML output no longer loads Plotly or KaTeX from a CDN.** Notebook
  HTML (`rustlab-notebook render -f html`), `savefig("….html")`, and
  `saveanim("….html")` reference a sibling `assets/` directory written
  next to the file. A directory render writes that tree once, at the
  output root, and nested pages use `../assets/…`. `notebook watch` is
  unchanged: it still serves the same vendored bytes at `/assets/`.
  Inlining was rejected — Plotly is about 4.4 MB and KaTeX (CSS, JS,
  woff2 fonts) about 0.6 MB, so a directory of notebooks would repeat
  ~5 MB on every page. Copy the HTML and its `assets/` directory
  together; opening the HTML from `file://` needs no network. A page
  that previously depended on `cdn.plot.ly` or `cdn.jsdelivr.net` being
  reachable now depends on that sibling directory instead.
- **`README.md` is a notebook.** Directory `render`, `watch`, `check`,
  `validate`, `clean`, and `strip` include `README.md` in any ASCII case
  (`readme.md`, `Readme.md`, a nested `ch/README.md`), the same way they
  include any other `.md` file. It is listed in the index and the file
  browser and served at `/n/README` (or `/n/<folder>/README`). Inside one
  folder, a README with no frontmatter `order:` sorts ahead of its
  unordered siblings; an explicit `order:` still wins. `index.md`,
  dotfiles, and `_` partials are unchanged. Migration: a directory render
  into a folder that already has a hand-written `README.md` overwrites
  that file when the source tree contains `README.md` (`make notebooks`
  will replace the hand-written `gallery/README.md` toolbox index with
  the render of `examples/notebooks/README.md`). Rename a notes file, or
  put the landing-page prose in the source README, if that overwrite is
  not what you want. A hand-written output README is left alone when the
  source tree has no `README.md`.
- **Directory `notebook watch` identifies a notebook by its collection path.**
  `ch2/intro.md` is `/n/ch2/intro` for the page, `/raw/ch2/intro`,
  `/save/ch2/intro`, `/annotate/ch2/intro`, `/plots/ch2/intro/`, and the
  live-reload socket `/n/ch2/intro/ws`. An old `/n/<stem>` URL redirects
  only when exactly one notebook has that file name (the name as written,
  or the previous lowercased form, so `/n/my-notes` still finds a lone
  `My Notes.md`). Two files named `filters.md` no longer send
  `/n/filters` to one of them: that URL is a 404 listing both paths.
  `/n/filters-2` is not an alias. A notebook at the collection root
  still serves `/n/intro` directly, even when a nested `intro.md`
  exists. A single-file `watch` stays at `/n/<stem>`. Migration:
  replace bookmarks of `/n/<stem>` and `/n/<stem>-N` for a nested
  notebook with `/n/<folder>/<stem>`.
- **`@name` calls the function, not a variable of the same name.**
  `sin = [1, 2, 3]; h = @sin; h(0)` is the builtin `sin(0)` (0). It
  used to be looked up again as a normal call, so a vector or lambda
  stored under that name was what the handle indexed or called. A user
  function shadowed by a variable is still what the handle calls; the
  direct call `sq(1)` still sees the variable. `@f` while `f` holds a
  lambda still copies that lambda, so a later write to `f` does not
  change the handle. Migration: call the variable (`sin(i)` or `f(x)`)
  when that value is what you want. A handle is the function.
- **`fprintf` / `sprintf` honor format flags and more specifiers.**
  `+`, a leading space, `0` (zero-pad between the sign and the digits),
  and `#` are applied. `*` and `.*` consume the next argument as the
  width or precision. Precision limits `%s`, sets a minimum digit count
  for integers (`%.0d` of 0 is empty), and is significant digits for
  `%g`/`%G`. New specifiers: `%u %o %x %X %c %E %G`. New escapes:
  `\r \b \f`. Non-finite values print as `Inf`, `-Inf`, and `NaN`.
  The `,` thousands-separator flag is unchanged. A vector or matrix is
  still an error — values are not recycled across elements. `%l` / `%ld`
  stay unknown. Migration: a script that passed `+`, `0`, `#`, or a
  space flag and expected them to be ignored will now see the sign,
  padding, or alternate form. `%u` of a negative number wraps as a
  64-bit unsigned value instead of erroring as an unknown specifier.
- **A matrix single index treats `end` as the element count.** `M(end)`
  and `(M)(end)` read and write the last element in column-major order,
  including a 1×N row (`zeros(1, n)`). Two indexes still bind `end` per
  axis, so `M(end, end)` is the corner. A 1×N or N×1 matrix honors
  `dim` the way a vector does: reducing the length-1 axis returns the
  matrix unchanged (`sum(r, 1)` on a row); the default and the long
  axis still reduce to a scalar. This applies to `sum`, `mean`, `prod`,
  `median`, `std`, `cumsum`, `max`/`min` with a dimension, and
  `argmin`/`argmax`. A vector now compares elementwise with a 1×N
  matrix of the same length (`==`, `!=`, `<`, `<=`, `>`, `>=`); the
  result is a 0/1 matrix. `all`/`any` accept a 1×N or N×1 matrix.
  `for i = r` walks the elements of a 1×N matrix. An N×1 column still
  cannot be iterated, and `fft` of a 1×N matrix is unchanged.
  Migration: `r(end)` on a 1×N matrix used to mean `r(1)`. `sum(r, 1)`
  on that row used to be the scalar total; it is now the row itself.
  Use `sum(r)` or `sum(r, 2)` for the total.
- **A notebook cell emits a plot only when it changes the figure.**
  `hold on` still keeps the axes, so a later `plot` overlays. A cell
  that only computes does not repeat the held figure. `savefig`
  snapshots are unchanged. Each notebook render starts from a reset
  figure, so `hold on` does not leak into the next notebook or the
  next `notebook watch` render. Migration: a cell that relied on a
  previous cell's plot appearing again without drawing or calling
  `savefig` will no longer show that plot. Draw in the cell that
  should display it, or call `savefig`.

- **`notebook watch` will not save a newly added SVG prose image, and it writes only the notebook `.md`.**
  `POST /save`, an inline cell save, and `POST /annotate` (including
  undo) reject a body that introduces `![…](….svg)`, `![[….svg]]`, a
  reference-style image, or a raw `<img src="….svg">` that the file on
  disk does not already reference. A highlight or comment is checked
  on the document that would be written (`==![x](eval.svg)==` and a
  `%%` note that contains an image both count). Nothing is written. A
  notebook that already references that SVG can still be saved or
  annotated, and an SVG mentioned only inside a code fence or inline
  code is not a prose image. All three write paths write only that
  notebook's `.md`, and only when the resolved path (symlink followed)
  is a `.md` file inside the jail — for annotate, even when
  `--jail-root` is unset. Migration: to add an SVG diagram,
  put the `.svg` in the notebook directory and add the image line in
  the `.md` on disk. The next in-browser save that keeps that reference
  is accepted. PNG, JPEG, GIF, and WebP prose images are unchanged.

### Fixed
- **A notebook widget change no longer flashes plots on the next save.**
  The watch page used to set a flag when it sent `widget_update` and
  outline plots on whichever reload arrived next. A widget render that
  was preempted never published, so the flag stayed set and a later
  file save flashed. The page now sends a request id. The server echoes
  it only on the envelope that render publishes. The page outlines plots
  when the id matches, and drops the id when the envelope has none or a
  different one.
- **`svd` no longer panics on a wide matrix, and `pinv` is available.**
  The real SVD built `U` with one column per row, then wrote a column for
  every eigenvalue of `A'A` above `1e-12`. On a matrix with more columns
  than rows that count can exceed the row count, and the write walked
  off `U`. Complex SVD always formed the larger Gram and paired the
  doubled eigenvalues by taking every other one. Both paths now factor
  the smaller Gram (`A Aᴴ` when there are fewer rows), drop singular
  values below `max(m, n) * eps * σ_max` when building the other side,
  and fill the null space with Gram-Schmidt. `svd(A, "econ")` and
  `svd(A, 0)` return the thin factors. `s` is still a vector.
  `pinv(A)` / `pinv(A, tol)` is the Moore-Penrose inverse of those
  factors. `norm(A, 2)` uses the same singular values, including for a
  complex matrix (it used to take the real parts only).
- **`g(idx) = c` works when `g` is the matrix from `zeros(size(v))`.**
  A vector or logical index was applied only when the target was a
  vector. `size` of a vector is `[1, n]`, so `zeros(size(v))` is a
  matrix and the write failed. A single index that is `:`, a numeric
  vector, or a 0/1 mask now writes in column-major order. A scalar
  broadcasts. A vector or matrix on the right must have one value per
  selected element. A `1×N` or `N×1` matrix grows; a general matrix
  does not. `M(i) = row` is unchanged.
- **`plot(x1, y1, x2, y2)` draws both pairs.** Extra numeric arguments
  used to be ignored after a warning. Each `(x, y)` pair is a series,
  and a line spec (`r`, `b--`, `ko`) may follow a pair. `:` and `-.`
  draw dashed. `plot(y1, y2)` is still one pair. A dangling `x`, or a
  non-spec string with more data after it, is an error. The terminal,
  notebook HTML, and the viewer all read the same series list.
- **Commenting on a rendered notebook in `notebook watch` no longer reports that the file changed.**
  The page hashed the notebook after the generated header and output
  sentinels were removed, then `POST /annotate` compared that hash to
  the file on disk. A rendered `.md` (in-place markdown, or any file
  that still has `<!-- Generated by rustlab-notebook … -->`) answered
  every highlight, comment, and delete with "This notebook changed.
  Reload and try again." and wrote nothing. The page hash and the
  comment offsets are now the bytes annotate reads and writes. A
  second comment after a delete lands. Code fences are still not
  modified. The SVG-image check on that write also no longer panics
  on the em dash in the generated-header comment.
- **`rustlab-notebook strip` on a terminal says the file was not modified.**
  With neither `--in-place` nor `-o`, cleaned Markdown is written to
  stdout and the input file is left unchanged. That is the same as
  before. A terminal now prints that fact on stderr, because `clean`
  (in place, rendered artifacts only) was the command the docs called
  "strip", and a `strip` run looked like it had ignored `%%` comments.
  `strip note.md --in-place` rewrites the file. `clean` still does not
  remove comments. There is no dry-run flag.
- **Same-named notebooks in different folders stay separate in `notebook watch`.**
  The file browser lists every `intro.md`. Saving or annotating one
  does not write the other. Plot files and live reload follow the
  notebook you have open. Previously the internal id was the file
  stem (`intro`, then `intro-2`), so a short URL, a case-only
  difference (`Intro.md` / `intro.md`), and every map keyed by that
  id could address the wrong file.
- **A lambda copies only the names its body uses.** `f = @(x) x + a`
  used to clone the entire workspace into the closure. The next lambda
  then cloned that closure, so lambdas created in a loop, nested, or
  kept side by side copied a large unreferenced matrix again and again
  (eight closures beside a 128×128 matrix held 255 copies of it). The
  closure now keeps the free variables of the body, by value, at the
  moment it is created. A later write to one of those names still does
  not change the lambda. `v(end)` inside a lambda is still the last
  element at the call. `feval` of a name that is not a string literal,
  and a call through a handle whose target is `feval`, still copy the
  whole workspace, because that name is not in the syntax. A name the
  body actually mentions is still copied in full — there is no
  copy-on-write — so mentioning a large matrix still copies that
  matrix once per lambda. `@name` does not also copy a variable of
  the same name; the handle calls the function (see the breaking note
  above).
- **Two-index matrix assignment honors `end` on each axis.**
  `M(end, end) = v`, `M(end, :) = row`, and `M(:, end) = col` (and the
  same forms on a sparse matrix) used to bind `end` to 0 and reject the
  write. Reads already bound `end` per axis. A single index is unchanged:
  `M(end)` is still the last column-major element.
- **A `%%` note cannot inject TeX into a PDF, and comment writes do not follow a swapped path.**
  A note that contains `$...$` is paired, so the math is part of the
  note. With comments off (the PDF default) the note is deleted. With
  `--comments` the body is escaped text, not math. `pdflatex` is passed
  `-no-shell-escape`; that flag is not treated as enabling shell-escape.
  A `javascript:`, `data:`, `vbscript:`, or `blob:` link is plain text
  in the PDF, not an `\href`. `strip --in-place` does not follow
  symlinks. `POST /save`, cell save, and `POST /annotate` (including
  undo) write a temporary file in the canonical target's directory and
  `rename` it over that path. Annotate rejects a comment body that
  contains `\` or `$`, a notebook larger than 1 MiB, and a file that
  would have more than 400 comments.
- **An SVG prose image served by `notebook watch` cannot script the watch origin.**
  `GET /plots/…` (including `image/svg+xml`) and `GET /raw/{slug}` send
  `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`
  and `X-Content-Type-Options: nosniff`. `sandbox` does not allow
  scripts, so the response has an opaque origin. Opening the SVG URL,
  or loading it with `<object>`, `<embed>`, or `<iframe>`, cannot
  `fetch` `POST /save` as the watch page. The HTML page keeps its nonce
  policy. Vendored `/assets` get `nosniff` only. Prose SVGs are still
  drawn with `<img>`, which does not run SVG script;
  `Content-Disposition: attachment` is not set.
- **Viewer `surf` stays opaque while you rotate it.** The surface is one
  sheet. The viewer used to drop every triangle whose screen winding was
  not positive, and egui has no depth buffer, so the far side of a curve
  (and the entire sheet when looking from below, including straight up
  through the bottom pole) became a hole onto the background. Azimuth
  just moved that hole. Both sides are now rasterized into a depth
  buffer: nearer depth wins, NaN cells stay holes, and the orbit is not
  clamped short of ±90° elevation. Ctrl/Cmd+left-drag rolls about the
  view axis. SVG/PNG surfaces are still the static isometric wireframe.

### Added
- **Notebook widgets can sit beside the plot they drive.** A
  `rustlab-widget` fence immediately above a rustlab cell (blank lines
  and cell directives only) becomes that cell's control panel: one card,
  controls in a 16rem column, the plot on the right, stacked above the
  plot under 800px. A heading, paragraph, or callout between them keeps
  the full-width bar, which gains a `drives: Figure N` link to each plot
  the cell that read the widget produced. Re-run scope is unchanged.
  Batch HTML shows the same panel or bar with the controls disabled and
  the note `default values — open with notebook watch to interact`.
  Markdown, LaTeX, PDF, and JSON still show label = value. A slider may
  set `run = "release"` to send its value when the thumb is released;
  `run` on a number or option, and any unknown key, is a widget error.
  Example: `examples/notebooks/widget_panel.md`. `widgets_demo.md` stays
  bars.
- **`pinv`, `cumtrapz`, `fzero`, `fliplr`, `nextpow2`, `diff`, 1-D `gradient`, and `rng`.**
  `gradient` of a vector (or a `1×N` / `N×1` matrix) is the 1-D MATLAB
  gradient and keeps that orientation. A true matrix is still the 2-D
  `[Fx, Fy]` tuple. `rng` is the same generator as `seed`; `rng(s)`
  restarts at the seed and does not resume mid-stream. `fzero` takes a
  lambda or a function handle.
- **`table` — named columns that share a row count.**
  `T = table(a, b)` names each column from the variable (`Var1`, `Var2`,
  … for an expression). `'VariableNames', {"x","y"}` renames them; the
  option name has to be a string literal. A matrix is one numeric column
  per matrix column (`A` → `A1`, `A2` when it has more than one column).
  A rustlab vector stays one column. A string or string array is one
  text column. A scalar `true`/`false` is a one-row logical column; a
  0/1 vector stays numeric, because there is no logical array.
  `T.x` reads a column. `T.x = v` replaces or appends one, and the
  length must match the height (an empty table takes the new length).
  `T(rows, vars)` returns a sub-table. `T{rows, vars}` returns the cells
  of exactly one variable. `T.Properties.VariableNames`, `height`,
  `width`, `size`, `head`, and `tail` are the size helpers. The REPL
  prints an aligned text table. A notebook HTML page inserts a
  `<table class="rl-table">` colored with the page theme; LaTeX,
  Markdown, and JSON keep the text form.
  Not included: row names, writing `Properties`, `T(rows, vars) =`,
  a multi-column `T{...}` (that is a comma-separated list), joins,
  `sortrows`, `summary`, `addvars` / `removevars` / `renamevars`,
  nested tables, categoricals, datetimes, `readtable` / `writetable`
  / `table2array`, and `T(rows)` with one subscript (`T(rows, :)`).
- **The notebook comment column is narrower, and the reader can resize it.**
  HTML and `notebook watch` reserve 14rem (`--rl-cm-col`) beside the
  prose. A handle on the column's left edge drags the width with the
  pointer or the arrow keys, from 10rem to 40% of the viewport.
  Double-click restores 14rem. The width is kept in `localStorage`
  for that browser. Collapse leaves a strip of the numbered markers.
  Under 800px the cards are still the drawer at the bottom of the
  section, and turning Comments off still drops the column.
- **Notebook highlights and comments.** Prose `==highlight==` and
  `%%comment%%` (optional `#cN`, `re #cN`, `@name`, and a date) render
  as `<mark>` and margin notes in HTML, JSON, and `notebook watch`.
  A whole-line `%%` immediately before a fence comments on that cell.
  Marks inside code fences, inline code, and math stay literal.
  `--comments` / `--no-comments` (and `~/.rustlabrc` `[notebook] comments`)
  control display. HTML and watch default to on, with an in-page
  Comments checkbox. PDF and LaTeX default to off; `--comments` uses
  `\hl` and a margin note. `notebook check` warns W006–W012, including
  a missing `#cN` (W012). `watch --annotate` (implied by `--editable`)
  mounts `POST /annotate/{slug}`: loopback Host and Origin, the file
  jail, and `If-Match` against the page's source hash (409, no write,
  when the file changed). Design: `dev/plans/notebook_comments.md`.
  A per-comment reviewed/accepted flag is reserved and not implemented.
  Replies render inside the parent card. Comment ids stay on
  `data-cm-id` and the card tooltip, not in the header. Annotating
  stamps source offsets on parsed text, so headings and other block
  syntax match a page that is not annotating. Every comment card
  (inline, block, cell, and replies) sits in a right margin column
  aligned with its numbered marker. The column stays in a directory
  page with the file browser and the contents sidebar; the prose
  shrinks. Turning Comments off, or `--no-comments` on static HTML,
  drops the column. Under 800px the cards are a drawer at the bottom
  of the section. PDF `--comments` puts block and cell notes in
  `\marginpar` as well (a footnote inside a table). The annotate
  popover is a card (Name, comment, Cancel / Highlight only / Save
  comment). Ctrl or Cmd+Enter saves; Esc cancels. `render -f markdown
  --comments-style=footnotes` turns notes into GitHub footnotes and
  highlights into `<mark>`. `--comments-style=callouts` turns notes
  into `> [!note]` and leaves `==` (Obsidian's preview hides a raw
  `%%`; the callout style is how those notes stay visible there).
  `rustlab-notebook strip` writes the `--no-comments` markdown
  cleanup and leaves every code fence unchanged. `POST /annotate` returns the new source hash and rejects
  any write whose offsets fall inside a code fence (400, file
  unchanged). A cell comment is only a `%%` line above the fence.
  Highlight is not offered on a code cell. The page offers Undo for
  the last annotate write in this `watch` process; git history is
  the archive. Cards share one full-width column. Markers on the
  same line stack, the first of them level with the line. A note
  taller than about six lines clamps until **more**. A card pushed
  below its marker draws a connector. The source pane narrows so it
  does not cover that column. PDF `--comments` numbers each note to
  match the HTML marker, highlights with a light yellow `\hl`, indents
  replies, and keeps the note column on the page (`marginfix`, right
  margin 2.15in, note column 1.7in).
- **Viewer windows expand.** The window opens at about 75% of the
  monitor (at least 800×600 when the screen is larger, and never larger
  than the monitor), is resizable, has a minimum size, and has a
  maximize button. The plot uses the space the window gives it, including
  on a HiDPI display. `F11` toggles fullscreen. Double-click on a 3D
  surface toggles fullscreen; double-click on a 2D plot still resets
  that subplot. A figure with more than one panel has an **Expand**
  button (double-click the panel title does the same) that shows that
  subplot alone; `Esc` returns to the grid. When several figures are
  open, **Fill window** expands one of them to the viewer window and
  `Esc` restores the floating window.
- **Directory file-browser folders start collapsed.** Every folder
  disclosure is closed until you open it. The folders that contain the
  notebook on the page stay open, so the current file stays visible.
  The index has no current notebook, so every folder starts closed
  there. The root disclosure stays open. Clicking a file no longer
  reloads the page with every folder expanded; clicking a folder
  summary still opens or closes only that folder. Static HTML and
  `notebook watch` share this markup.

## 0.3.8

### Breaking / behavior changes
- **Directory `notebook watch` pages use the collection path.**
  `ch2/filters.md` is `http://127.0.0.1:<port>/n/ch2/filters` (the `.md`
  stripped). An old `/n/<stem>` URL, including a `-N` collision suffix,
  redirects to that path. Two files named `filters.md` are
  `/n/ch2/filters` and `/n/ch3/filters`. A single-file `watch` stays at
  `/n/<stem>`. Static HTML links are unchanged. WebSocket, `/raw/`, and
  `/save/` still use an internal id; the page stamps it in
  `<meta name="rl-slug">`. Migration: bookmarks of `/n/<stem>` for a
  nested notebook follow the redirect.
- **The directory file browser shows file names.** Each row is the file
  name (`filters.md`) inside its folder. The notebook title and the full
  collection-relative path are no longer stacked on the row. Listing
  rules, order, the current-page marker, and native `<details>` collapse
  are unchanged.
- **A fenced code block with no language tag renders as `text`.** It uses
  the same boxed, uncolored panel as an explicit ` ```text ` fence in
  HTML, `notebook watch`, and PDF, including the `text` label. A tag this
  renderer does not highlight (`javascript`, `sh`) is unchanged, and an
  indented code block is still not a fence.

## 0.3.7

All entries below shipped under no released version number before this
one. Note for 0.3.6 pinners: the 2026-07-11 binaries reported 0.3.6 but
already contained the `fft` change and others below; 0.3.7 is the first
version where the number and the behavior match again (see AGENTS.md
Workflow Rule 12).

### Breaking / behavior changes
- **`rustlab-notebook watch` always opens the browser** unless
  `--no-browser` is passed or `CI` is set. The old rule opened only when
  stderr was a TTY, so IDE, launcher, and piped launches never opened.
  There is no opener override; the OS default browser is used. Openers
  now cover macOS (`open`), Windows (`cmd /c start`, then PowerShell
  `Start-Process`), WSL (`wslview`, then `cmd.exe` / `explorer.exe`, then
  the Linux list), and Linux (`xdg-open`, `gio open`, `sensible-browser`,
  `x-www-browser`). Each is waited on for at most about a second, so a
  browser binary that keeps running no longer blocks the server from
  starting. Migration: scripts that run `watch` in the background and do
  not want a window pass `--no-browser`.
- **LaTeX and PDF are always Catppuccin Latte on white paper.** `-t` and
  `~/.rustlabrc` `[notebook] theme` still theme HTML and `notebook watch`.
  They no longer paint a dark PDF page. Body text is `#4c4f69`; headings
  are unnumbered and colored (H1 mauve, H2 blue, H3 teal); the title has
  no date. Source, printed output, and errors are breakable panels with
  a mauve left rule and a small `rustlab` label above the source (omitted
  when `<!-- hide -->` hides it). Callouts and exercises are cards; a
  solution is printed, not collapsed. `<!-- grid: N -->` places plots in
  a row. Mermaid figures stay with their heading. Migration: do not pass
  `-t dark` expecting a dark PDF; install a normal TeX Live (the new
  packages are `tcolorbox`, `fancyvrb`, `sectsty`, `float`, `lmodern`,
  and `xcolor`'s `table` option). Shell-escape is still not used.
- **PDF compile no longer enables TeX shell-escape.** Plot SVGs are
  converted to PDF via fixed-argv Inkscape before `pdflatex`/`tectonic`
  runs; `\includegraphics` replaces `\includesvg`/`svg.sty`. Inkscape is
  required whenever a notebook has SVG plots. Migration: install Inkscape;
  do not rely on TeX packages that need `-shell-escape`.
- **`notebook watch` checks loopback Origin and Host.** `POST /save`
  and WebSocket upgrades require an `Origin` of
  `http://127.0.0.1:<port>`, `http://localhost:<port>`, or
  `http://[::1]:<port>` (a missing `Origin` is 403). Every request
  must present a matching loopback `Host` or it is rejected. There is
  no session token. Other processes on the same machine can still
  reach the loopback port. See `docs/security.md`.
- **Notebook file I/O is jailed.** Embeds, `run` / `load` / `save` /
  `savefig` / `saveanim` / `figure("….html")` must resolve under the
  jail root or error with `path escapes notebook directory`. The root is
  the notebook's own directory for a single-file `render` / `watch`, the
  collection root for a directory (nested notebooks may read
  `../data/`), or `--jail-root <DIR>` on either command. `sub/../x` is
  fine when it stays inside; absolute paths outside the root (including
  `/tmp`) are rejected. REPL and `rustlab run` are unchanged.
- **Raw HTML in notebook prose is sanitised in HTML output.** Only
  attribute-free formatting tags (`<b>`, `<br>`, `<sub>`, `<kbd>`,
  `<details>`/`<summary>`, `<div>`, table tags, …) pass through; any tag
  with an attribute and every other tag (`<script>`, `<iframe>`,
  `<a>`, …) renders as escaped text, and HTML comments are dropped.
  One exception: an `<img>` whose only attributes are a quoted `src`
  and an optional quoted `alt` is embedded (see Fixed). Extra
  attributes, including `on*` handlers, stay escaped. `javascript:` /
  `data:` / `vbscript:` / `blob:` links are neutralised; images keep
  `data:image/*` only. Migration: write links in markdown; use
  `> [!NOTE]` callouts and the `<!-- details: -->` directive instead of
  attributed HTML. Markdown output (`-f markdown`) is unaffected.
- **Single-output `svd` returns the singular values.** `s = svd(A)`
  now binds the singular-value vector (descending) — previously it
  bound the entire `(U, σ, V)` tuple, which was unusable as a single
  value (`size(s)` errored). `[U, S, V] = svd(A)` is unchanged.
  Migration: code that relied on the tuple binding should destructure
  explicitly.
- **`fft(x)` is now length-preserving.** It returns exactly `length(x)`
  bins instead of silently zero-padding to the next power of two;
  non-power-of-two lengths use a hand-rolled Bluestein (chirp-z) transform
  over the existing radix-2 kernel, and `ifft(X)` now accepts any length
  (previously a hard error off powers of two). New optional size argument:
  `fft(x, n)` / `ifft(X, n)` zero-pad or truncate to exactly `n` first.
  Migration: the axis idiom `f = fftfreq(length(X), fs)` is now always
  correct; scripts that relied on the implicit padding must request it
  explicitly, e.g. `fft(x, 1024)`. Windowed-frame estimators (`pwelch`,
  `stft`, `spectrogram`, `waterfall`, and their streaming forms)
  intentionally keep rounding their explicit `nfft` argument up to a power
  of two, as documented.

### Added
- Notebook prose fences tagged `bash`, `python`, or `text` use the same
  panel as a rustlab cell in HTML, `notebook watch`, and PDF. `bash` and
  `python` are server-side highlighted (comments, strings, keywords,
  numbers) with the rustlab token colors and a small language label.
  `text` stays uncolored on the quieter printed-output background, which
  also covers cell stdout the markdown renderer already writes as a
  `text` fence. Other fence tags are unchanged.
- Directory `rustlab-notebook watch` and the matching static directory
  HTML show a collapsible file browser on the index and on every notebook
  page. Rows are grouped by folder and show the notebook title plus the
  collection-relative path. The in-page heading list, index breadcrumb,
  and prev/next stay. Single-file watch/render is unchanged. LaTeX and
  PDF do not get the browser. Collapse is native `<details>` (no inline
  event handlers).
- `rustlab remote <host>` (in `--features viewer` builds, which `make`
  install` produces): run rustlab on another machine with plots in the
  local `rustlab-viewer`. Checks a viewer is listening, then runs `ssh -t
  -o ExitOnForwardFailure=yes -R <remote>:<local>` with a fresh
  per-session socket name; the remote script exports `RUSTLAB_VIEWER_SOCK`
  and removes the socket when the command exits, so a stale file never
  blocks the next session and sessions never collide. No probe of the
  remote. `--print` shows the command instead of running it. `rustlab
  repl --viewer [--viewer-name NAME]` connects at startup and wins over
  `[viewer] auto_connect` / `name` in `~/.rustlabrc`; both go through one
  connect routine. The rc `[viewer] name` is ignored whenever
  `RUSTLAB_VIEWER_SOCK` is set (named sessions bypass that variable, so
  honouring it would defeat a forward); this applies to `run --plot
  viewer` too. Failed viewer connections now name the socket path they
  tried. Guide: `docs/remote-viewer.md`.
- Notebook themes: named Catppuccin builtins `mocha`, `macchiato`,
  `frappe`, `latte` via `-t` / `--theme` (aliases `dark`→mocha,
  `light`→latte) and via `~/.rustlabrc` `[notebook] theme` / `[plot]
  theme`, which accept the same names. HTML `color-scheme` follows
  background luminance so custom dark palettes work without matching the
  Mocha static; LaTeX/PDF stay Latte (see Breaking, above). Mapping
  documented in `docs/notebooks.md`.
- Notebook HTML defines `:root { --rl-*: … }` tokens from the resolved
  `ThemeColors` palette. Page CSS uses `var(--rl-…, <literal>)` so
  visuals match the pre-token colors when a variable is missing.
- Notebook `` ```rustlab `` cells are syntax-colored in HTML (including
  `notebook watch` live updates) and in LaTeX/PDF. Highlighting follows
  the rustlab lexer (`#` and `%` comments, keywords, numbers, strings,
  operators, call-like names). HTML uses the active Catppuccin theme;
  LaTeX/PDF always uses Latte (see Breaking, above).
  PDF color is `\textcolor` with escaped tokens (not `minted`). Markdown
  export still emits plain `` ```rustlab `` fences. Printed output is
  not highlighted. In HTML and `notebook watch` the source, printed
  output, and errors share one indented block with a theme-accent left
  rule. In LaTeX/PDF they are separate breakable panels; the accent
  rule is the panel's left edge and continues when a panel breaks
  across pages. In HTML and
  `notebook watch` the source alone is an open disclosure (a `rustlab`
  summary); collapsing it leaves output, errors, and plots visible.
  LaTeX/PDF always shows the source expanded. Plots and
  animations stay full width. The disclosure's initial state is open
  unless a cell `<!-- code: collapsed -->`, notebook frontmatter
  `code: collapsed`, or `~/.rustlabrc` `[notebook] code = "collapsed"`
  says otherwise (most specific wins; `<!-- code: open -->` forces
  open). `<!-- hide -->` still removes the source. An unrecognised
  value warns (`notebook check` W005, or once on stderr for the rc
  key) and falls back to the next level. `notebook watch` keeps a
  disclosure the reader has toggled; cells they have not touched pick
  up a changed directive or frontmatter on re-render. LaTeX/PDF ignore
  the setting.
- Optional user-global settings file. rustlab reads
  `$XDG_CONFIG_HOME/rustlab/config.toml` if it exists, else `~/.rustlabrc`,
  else built-in defaults. The file is declarative TOML (never executed).
  v1 keys: `[display] format`, `[plot] theme` / `default_axis`,
  `[notebook] theme` / `code`, `[repl] history_limit`, `[viewer] auto_connect` /
  `name`. Precedence: CLI flags > in-script / REPL commands > rc >
  defaults. Unknown keys warn once; invalid values abort with path + key,
  except `[notebook] code` (warns once and falls back to open).
  Example: `docs/rustlabrc.example.toml`. REPL: `help rustlabrc`.
- Security hardening for notebooks / watch / PDF / viewer (see
  `docs/security.md`): CSP on watch pages with the nonce stamped at
  render time on rustlab's own script tags (no inline event handlers
  remain in rendered pages), HTML-escaped math restore, raw-HTML
  allow-list and dangerous URL scheme stripping (index page included),
  viewer Unix socket mode `0600`, and a 32 MiB IPC frame size cap.
- `rustlab-notebook render` / `watch` gained `--jail-root <DIR>` to
  widen the notebook file-I/O jail. Inkscape conversion failures now
  report the tail of Inkscape's stderr.
- Plot color names now include `gray`/`grey` and hex `"#RRGGBB"`
  everywhere a color string is accepted (`plot(..., "color", c)`,
  `hline`/`yline`, contour/quiver/streamplot color args).
- Plot argument validation is no longer silent: an unrecognized color
  name in a dedicated color slot (`hline(y, "dashed")`,
  `plot(..., "color", "chartreuse")`) prints a one-line stderr warning
  naming the accepted colors, and `heatmap`/`imagesc`/`bar` warn once
  per call when NaN/Inf values flow into plot data (renderers already
  handled them defensively, but silently — broken figures shipped with
  no hint at render time).
- `tic` / `toc` wall-clock stopwatch (bare or with parentheses): `tic`
  starts/restarts, `toc` returns elapsed seconds without clearing so
  repeated calls take split times; `toc` before any `tic` is an error.
  Thread-local (a `tic` inside a `parmap` worker times that worker).
- `ellipke(m)` — complete elliptic integrals K(m) and E(m) via the
  arithmetic-geometric mean. Parameter convention `m = k²`; domain
  [0, 1] with the exact limits `ellipke(1) → (Inf, 1)`; elementwise
  over vectors/matrices; `[K, E] = ellipke(m)` returns both.
- `pin_dirichlet(A, b, mask_or_indices, values) → [A, b]` — enforce
  Dirichlet boundary values on a linear system: pinned rows of `A`
  become identity rows and `b` gets the pinned values, so
  `spsolve(A, b)` reproduces the boundary potential exactly. Accepts a
  grid mask (column-major, matching `ij2k`/`ijk2k` and the
  `laplacian_*` builders) or a 1-based index list; sparse or dense
  square `A` (the sparse ordering hint survives).
- `trapz(M)` / `trapz(x, M)` — trapezoidal integration now handles
  matrices per column, returning a 1×ncols row (1-D-shaped inputs keep
  returning a scalar). Double integrals are two calls:
  `trapz(ys, trapz(xs, F))`.
- `quiver(..., "normalized")` — direction-only arrow plots: every
  vector is drawn at unit length × scale.

### Changed (plotting)
- **quiver auto-scaling is outlier-robust.** The auto-scale now keys on
  the 95th percentile of the field's nonzero magnitudes (was: the single
  longest arrow) and clamps outliers to one grid cell at draw time — a
  near-singular sample (e.g. a Biot-Savart field evaluated on the wire)
  no longer shrinks every other arrow to invisibility. Uniform fields
  are unchanged. Decimate dense grids with stride indexing
  (`U(1:5:end, 1:5:end)`), documented in `docs/functions.md`.
- **"not rendered to the terminal" warnings are deferred and
  savefig-aware.** Scripted runs that render vector plots and then save
  them (`quiver(...); savefig(...)`) no longer emit stderr noise; a plot
  that never reaches a file warns once, at the end of the run (or REPL
  line), as one combined message naming the plot kinds.
- **The viewer zooms with the plain scroll wheel, and every subplot has
  a Home button.** In `rustlab-viewer`, rolling the wheel over a 2-D
  panel now zooms both axes about the pointer (it used to pan the view;
  zoom was ctrl+wheel only). Left-drag still pans. Each subplot carries
  its own **Home** button in its header — plus the `Home` key while the
  panel is hovered, and double-click — which restores the script's
  `xlim`/`ylim` when it set any and otherwise re-fits the data. 3-D
  `surf` panels get the same Home button and `Home` key as an alias for
  the existing `R` reset; their scroll zoom and shift+scroll Z-scale are
  unchanged.

### Fixed
- **Theme fonts stay readable on the surface they sit on.** Notebook
  HTML, `notebook watch` (page, sidebar, code and output panels, and
  the CodeMirror source and cell editors), and Latte-on-white PDF /
  LaTeX no longer pair a font with a background below WCAG AA 4.5:1.
  Backgrounds are unchanged. Roles that already cleared 4.5 are
  unchanged. What moved, and why:
  - Mocha and Macchiato: footer (`#585b70` → `#81859c`, `#5b6078` →
    `#898ea5`; surface2 on the page was ~2.4:1) and code comments
    (`#6c7086` → `#787c92`, `#6e738d` → `#7c8199`; overlay0 on the code
    panel was ~3.8:1).
  - Frappé: dim text (`#a5adce` → `#aab2d1`, 4.26:1 on the border),
    footer (`#626880` → `#979caf`), mauve and blue accents
    (`#ca9ee6` → `#cda4e7`, `#8caaee` → `#98b3f0`; they missed 4.5 on
    the lighter border), and comments (`#737994` → `#868ca3`). Keyword
    and function tokens stay the stock swatches — they only sit on the
    code panel, which those swatches already clear — so they no longer
    share a hex with the accents.
  - Latte, including white PDF paper: dim text (`#6c6f85` → `#56586a`),
    footer (`#9ca0b0` → `#686d82`), headings and links
    (`#8839ef` → `#7113ec`, `#1e66f5` → `#094dd3`, `#179299` → `#12747a`;
    the old link blue was ~4.3:1 on the page and ~3.2:1 on the border),
    error red (`#d20f39` → `#c60e36`; 4.46:1 on the sidebar and 4.10:1
    on the code panel), and every syntax token. Stock peach `#fe640b`
    was ~2.3:1 on the code panel and ~3.0:1 on white; it is now
    `#ad4001`. Code-panel tokens are a smaller darkening than the
    headings of the same hue, because the code panel is lighter than
    the border.
  - CodeMirror in `notebook watch` no longer uses its default dark blue
    (`#00f` / `#00c`, unreadable on a dark code panel) or yellow-gray
    brackets (`#997`, ~2.2:1 on the Latte code panel) or the yellow
    search wash (`#ffa`, which made light theme text unreadable). Those
    classes take the theme token colors; a search match is an underline
    on the code background.
  The plot viewer's egui chrome and 3D axis labels already cleared 4.5
  on their dark panels and are unchanged. Plot series colors are
  strokes, not theme fonts.
- **HTML and `notebook watch` prose figures.** Markdown images and a
  safe raw `<img src alt>` are copied into the plot directory after the
  path-jail check and referenced from that copy (`plots/<stem>/prose-N.ext`
  beside a static HTML file, `/plots/<slug>/prose-N.ext` on the watch
  server). A relative `src` used to be resolved against the page URL, so
  in watch the browser requested `/n/<slug>/dot.png` and the figure was a
  broken image. Percent-encoded names are decoded. A path outside the
  jail is a placeholder that does not repeat the outside path, and the
  file is not served. Unsafe `<img>` tags stay escaped. Watch CSP is
  unchanged (`img-src 'self' data: blob:`; script nonce and
  `'strict-dynamic'`). Remote URLs are not fetched.
- **PDF prose figures, wide tables, and in-page links.**
  Markdown images and a safe raw `<img src alt>` in prose are copied
  into the plot directory (path-jailed; png/jpg/jpeg/svg) and included
  in PDF / LaTeX, scaled to the line width. gif/webp, remote URLs, and
  missing files become a visible placeholder and a stderr warning
  instead of a broken `\includegraphics`. PDF tables use `tabularx`
  fitted to `\linewidth` so a wide grid wraps inside the margins.
  Same-page `#heading` links emit `\hyperref` only when that page has
  a matching `\hypertarget`; a fragment with no target is plain text.
  A link to another notebook's PDF still drops its fragment. Wikilink
  fragments use the same heading slug as those targets (the shared
  preprocessor, so HTML wikilink fragments change to that slug too).
- **PDF builds no longer fail on Unicode in prose.** When `pdflatex`
  rejects a character the preamble does not declare (`2ⁿ`, `Aᵀ`, `ħ`, an
  emoji), `render -f pdf` recompiles with a fallback per rejected
  character: sub/superscript and modifier letters, Greek, and common math
  and arrow symbols map to the LaTeX macro; anything else prints as
  `[U+XXXX]`. A stderr warning lists the characters and placeholders.
- **Directory-mode PDF renders continue past a failing notebook.** The
  PDF compile step used to call `exit(1)` from inside the library, so one
  bad notebook stopped the whole `render <dir> -f pdf` build with nothing
  after it produced. Each failure is now reported (with its `<stem>.log`),
  the remaining notebooks render, and the command exits 1 at the end.
- **`notebook watch` renders KaTeX math again.** The watch
  Content-Security-Policy (`script-src` nonce + `'strict-dynamic'`)
  blocks inline event handlers, so the auto-render `onload` and the
  sidebar `onclick` never ran and display math stayed as raw `\[…\]`.
  Both now run from nonce'd scripts. The invalid `connect-src` token
  `ws://[::1]:*` is gone.
- **Clicking a notebook link in `notebook watch` no longer sticks on
  "disconnected — reconnecting…".** The WebSocket client read
  `window.__RL_TOKEN` before that assignment ran, and cross-notebook
  links do not carry `?token=`, so the upgrade returned 401 and the
  retry used the same empty secret. The token is gone; loopback
  Origin and Host checks remain (see the behavior note above).
- **Zooming a viewer panel with script limits no longer snaps back.**
  The viewer re-applied a panel's `xlim`/`ylim` on every frame, so any
  zoom or pan of a panel whose script had called `plot_limits` (or
  `xlim`/`ylim`) was undone on the next repaint. Limits are now applied
  on the panel's first show, when *changed* limits arrive from the
  script, and on Home — so a live plot re-sending the same limits each
  redraw leaves the user's view alone.
- Dark-mode notebook HTML no longer leaves prose links unstyled. Body,
  callout, and exercise `<a>` tags inherit the browser default
  (`#0000EE` / visited `#551A8B`) which is invisible on Catppuccin
  Mocha (`#1e1e2e`). They now use the theme accents (`#89b4fa` /
  `#cba6f7` in dark, the Latte blues/purples in light), with
  `color-scheme` set on `<html>` so UA chrome matches the page. The
  index intro links and the `--editable` CodeMirror `.cm-link` token
  get the same treatment.
- `notebook watch` (and directory `render`) now resolve
  collection-root paths and unique basenames from nested notebooks.
  `[x](ch2/notes.md)` and `[[ch2/notes]]` written from `ch1/` used to
  stay as `.md` hrefs — the watch server has no `*.md` route, so
  clicks 404'd. Lookup is still page-relative first; `./` and `../`
  spellings do not take the fallback; two files sharing a basename
  stay unresolved rather than picking a winner. Static HTML emits the
  climbed path (`../ch2/notes.html`) for a fallback hit.
- Bare `figure()` and `histogram(v)` / `hist(v)` statements no longer
  echo their return values (a meaningless figure-handle integer above
  every plot in notebook output — churning with global figure count
  across a directory render — and a 2×n bin matrix, respectively).
  Statement-position builtin calls now carry `nargout = 0`; assigned
  forms (`h = figure()`, `b = histogram(v)`) still return their values.
  Other builtins are unaffected.
- `heatmap`, `imagesc`, `contour`/`contourf`, and `image` (grayscale /
  colormap modes) now color by **signed** value instead of magnitude.
  Previously complex-to-real collapse used |v| at ingest, so any signed
  matrix rendered wrong: `[-2, -1; 1, 3]` showed −2 at mid-scale and −1
  identical to +1, and large-magnitude negatives rendered *hot*. All
  static paths now match the live-viewer path (real part, `.re`). For
  genuinely complex inputs this means the real part is displayed —
  take `abs(Z)` explicitly to plot magnitudes. Spectrogram/scalogram dB
  displays are unchanged (magnitude there is intentional).
- Multi-panel `subplot` figures containing heatmaps (`heatmap`/`imagesc`)
  or 3-D surfaces (`surf`) now export **all** panels to SVG. Previously
  the file was finalized after the first heatmap/surface panel and every
  later panel was silently dropped (line-plot panels were unaffected;
  PNG was unaffected). Captured notebook figures had the same defect.
- `cache` is no longer a reserved word. The 0.3.6 cache statement had
  silently reserved the lowercase identifier `cache`, breaking scripts
  that use it as a variable (`cache = 5`, `function [y, cache] = f(x)`).
  It is now a soft keyword: `cache <subcommand>` / `cache "path"` /
  `cache path.rcache` still parse as cache statements, and every other
  use is an ordinary identifier. One corner changed: a bare `cache` line
  is now a variable reference (previously a parse error asking for a
  subcommand).
- `rustlab-viewer` no longer burns CPU while idle (~10% of a core on WSLg,
  where every frame goes through RDP compositing or software GL). The GUI
  previously repainted at ~60 fps around the clock to poll for socket
  messages; repaints are now event-driven — the socket listener wakes the
  GUI when a message arrives, so an idle viewer draws no frames and plots
  appear with lower latency than the old 16 ms poll.
- `T(:)` on a 3-D tensor no longer panics the interpreter — it flattens
  column-major (the `reshape`/`ijk2k` order); linear indexing `T(k)`,
  index vectors `T(I)`, and `T(end)` now work on tensors too.
- `rustlab run` exits with code 1 when the script fails to parse or
  dies on a runtime error (previously it printed the error but exited
  0, silently passing CI gates). `AudioEof`/`Interrupted` remain
  clean exits.
- `max(a, b)` / `min(a, b)` are now elementwise over any mix of scalars,
  vectors, and matrices, with the same implicit-expansion (broadcast) rules
  as `+`. Previously the two-argument form accepted only two scalars. Per
  element, a `NaN` loses to any non-`NaN` partner. `max(M1, M2)` is the
  canonical union of two 0/1 masks.
- Imaginary numeric literals: `2j`, `1.5i`, `3e8j` parse directly, so
  `z = 1 + 2j` works and printed complex values (`1+2j`) round-trip as
  input. The suffix binds to the literal, so it is immune to a variable
  named `i` or `j` shadowing the builtin constant.

### Changed
- The non-integer index error now suggests a fix: `index 2.5 is invalid
  (must be a positive integer; round a computed index explicitly with
  floor()/round(), or use integer arithmetic)`.
- `rustlab info` prints the version and pointers to `rustlab docs` /
  `rustlab docs --json` and `rustlab-notebook --help`. It no longer
  prints a short DSP feature list. `rustlab --help` stays a subcommand
  list and adds the same two pointers.

### Docs
- Agent-facing docs match the binary. `rustlab run` exits 1 on a lex,
  parse, or runtime failure, including `--profile`. `rustlab docs --json`
  records are `{name, toolbox, subcategory, brief, detail}` (349
  builtins). Toolbox names are the twelve lowercase ids (`rustlab docs
  dsp`); there is no `Plotting` toolbox. `window --plot` and `rustlab
  plot` use the plot library's terminal charts. The gallery has 40
  rendered notebooks and `examples/` has 82 scripts. `bash`, `python`,
  and `text` fences are highlighted. LaTeX and PDF stay Catppuccin Latte
  on white paper, with no `pagecolor`.
- Corrected the physical rationale for the harmonic-mean face coefficients
  in the `laplacian_eps_2d` reference (series composition of half-cell
  fluxes / O(h) accuracy, not flux-conservation).
- Added warnings near the `spsolve` and `transpose` entries: reshaping a
  complex right-hand side with postfix `'` silently conjugates it — use
  `.'` for pure reshaping.

## 0.3.6

### Breaking / behavior changes
- **Non-integer indices are now a hard error.** `v(2.5)` raises
  `index 2.5 is invalid (must be a positive integer)`; earlier versions
  silently floored fractional indices. Scripts that relied on implicit
  flooring must round explicitly — `v(floor(n/2))` — or use integer
  arithmetic, e.g. `(n + 1) / 2` for the midpoint of an odd-length `n`.
  Landed in PR #24 alongside logical-mask indexing (`v(v > 2)`) and
  element-wise comparison fixes.
