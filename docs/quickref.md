# rustlab Quick Reference

Concise cheat sheet for the rustlab scripting language. Full signatures and examples: `docs/functions.md`.

Run a script: `rustlab run script.rlab` — Interactive REPL: `rustlab`

Look up builtins from the shell: `rustlab docs <name>` (detail), `rustlab docs dsp` (one toolbox — `language`, `math`, `linalg`, `stats`, `sparse`, `dsp`, `spectral`, `controls`, `rf`, `pde`, `plot`, `audio`), `rustlab docs --search query` (substring match), `rustlab docs --json` (array of `{name, toolbox, subcategory, brief, detail}`). `plot` and `sparse` are also builtin names, so `rustlab docs plot` shows the function and `rustlab docs Plot` lists that toolbox. There is no `Plotting` toolbox.

> **For AI agents:** This file is the canonical capability index. Check it to know what functions exist before generating code. It is kept in sync with the actual builtins; if a function is not listed here, it is not implemented. For a programmatic index, run `rustlab docs --json` and parse the result.

---

## Language

| Syntax | Description |
|---|---|
| `j`, `i` | Imaginary unit; complex literal: `z = 3.0 + j*4.0` |
| `2j`, `1.5i`, `3e8j` | Imaginary literal suffix — `z = 1 + 2j` parses directly; printed complex values round-trip as input |
| `pi`, `e` | Built-in constants |
| `Inf`, `NaN` | IEEE infinity and Not-a-Number |
| `true`, `false` | Boolean constants — usable in `if` and `while` conditions. `true(m, n)` / `false(m, n)` build a logical array when the name is not shadowed; `true(n)` is `n×n` |
| `stdin` | Handle passed to `fgetl`. `clear` restores it |
| `ans` | Last printed top-level expression. An assignment, a trailing `;`, and a print inside a function leave it unchanged. `clear` removes it |
| `v(1)`, `v(end)`, `v(2:4)`, `v(idx)`, `M(rows, cols)`, `M(end, end)` | 1-based indexing; vector `end` = last element; matrix `M(end)` is the last element and `M(end, end)` is the corner (read and write). As in MATLAB, `x(:)`, `M(rows, k)`, a slice of an `N×1` column, and `T(:, j, k)` return an `N×1` column; `M(k, :)` and a slice of a row vector return a row. `idx` / `rows` / `cols` may be a vector or a `1×n` / `n×1` matrix (`randi(3, 1, 4)`, `zeros(1, n)`); a wider matrix is an error. A 1×1 matrix is a scalar where a scalar is accepted |
| `M(k)`, `M(I)` | 1-arg matrix indexing is column-major linear: `M(k)` returns the k-th element of `M(:)`, `M([k1,k2,...])` returns a vector of picks. Use `M(i, :)` for the i-th row and `M(:, j)` for the j-th column. Round-trips with `find(M)` and with `ind2sub` / `sub2ind`. |
| `s(3)`, `s(1:5)`, `s(:)` | String indexing — 1-based; returns string |
| `v(i) = val`, `M(r,c) = val` | Indexed assignment; vectors auto-grow as needed |
| `M(i, :) = vec`, `M(:, j) = vec` | Row / column write into a Matrix (since 0.3.4). Symmetric with the matching read forms. |
| `M(rows, cols) = mat`, `M(:, :) = s` | Submatrix region write and scalar broadcast (since 0.3.4). Shape must match. |
| `v(1:2:6) = vec`, `v([1, 3, 5]) = vec` | Strided / explicit-index write into a Vector (since 0.3.4). RHS length must match the index count. |
| `f(args)(i)` | Chain call and index without a temporary variable |
| `[a; b; c]` | Column vector literal |
| `[a, b; c, d]` | Matrix literal — `,` same row, `;` new row |
| `[A, B]` / `[A; B]` | Horizontal / vertical concatenation |
| `[X, Y] = f(...)` | Destructuring assignment |
| `1:5`, `0:0.5:2`, `10:-1:1` | Range: `start:stop` or `start:step:stop` |
| `.*`, `./`, `.\`, `.^` | Element-wise multiply, divide, swapped divide (`A .\ B` is `B ./ A`), power |
| `^` | Matrix power on a square matrix (MATLAB `mpower`: `A^0 = I`, integer via squaring, negative via `inv`, non-integer / scalar^matrix via eig). Scalar and vector `^` stay element-wise. Non-square → error; use `.^` for element-wise |
| `*` | Matrix multiply |
| `\` | Left division `A\b`. A vector on the right is a column and one solution is `n×1`. A triangular square uses a triangular solve. A Hermitian positive-definite square uses Cholesky. Any other square uses LU, including a zero pivot (`Inf`). Rectangular `A` uses QR and a basic solution. A scalar left side divides element-wise. Square sparse `A` uses `spsolve` |
| `/` | Right division `B/A` (`X*A = B`), including a scalar numerator (`2/M`). A scalar denominator (`M/2`) stays element-wise. Two vectors are still an error; use `./` |
| `'` | Conjugate transpose — **conjugates complex values**. `src(:)` is already a column, so `L * src(:)` needs no transpose; use `.'` for a non-conjugating transpose |
| `.'` | Non-conjugate transpose |
| `==`, `!=`, `<`, `>`, `<=`, `>=` | Array comparison returns a logical array (not numeric 0/1). A scalar comparison stays `true`/`false`. Pairing matches `+` and `.*`: an `n×1` column with a length-`n` vector is element-wise (`v' == v` is `1×n`); other arrays repeat a length-1 dimension; two vectors must be the same length. `!=` is not-equal (`~=` is not a token). `NaN == x` is false |
| `!` | Element-wise not (MATLAB `~`). `!0` is true. `!NaN` is false. An array result is logical |
| `and(a, b)`, `or(a, b)`, `xor(a, b)` | Element-wise logical ops. Shapes match, or one side is scalar. Two scalars stay `bool`. No `&` or `\|` token |
| `&&`, `\|\|` | Short-circuit logical and / or; scalar operands (truthy = non-zero, including a 1-element logical); rhs only evaluated if lhs is not decisive. A wider array is an error — use `any` / `all` |
| `logical(x)` | Convert to logical. A scalar stays `bool`. Exact 0 is false; any other real, including `NaN`, is true. Nonzero imag is an error |
| `islogical(x)` | True for `bool` and for a logical array. False for numeric 0/1. `class` is `"bool"` or `"logical"`. `isa(x, "logical")` is true for both |
| `A(mask)`, `M(rowMask, :)` | Logical mask subscript. The mask length must match the array (or that dimension). A one-element logical, and scalar `true` / `false`, select the first element or nothing. Selects trues in column-major order. A numeric 0/1 mask of the same length still works. `L(k)` stays a 1×1 logical |
| `find(mask)` | 1-based column-major positions of true elements. `[I, J] = find(M)` on a logical matrix returns subscripts |
| Logical in builtins | Numeric builtins and plots take a logical (or bool) as 0/1 doubles: `mean(m < 0)`, `std`, `abs`, `heatmap(m < 0)`, … `reshape`, `repmat`, `fliplr`, `sort`, `diag`, `min` / `max`, `cat` of logicals stay logical. `double(L)` keeps the shape (`1×n` → `1×n` matrix). `any(M)` / `all(M)` reduce each column |
| `+=`, `-=`, `*=`, `/=` | Compound assignment: `x += 1` is equivalent to `x = x + 1` |
| `1_000_000` | Underscore digit separators in numeric literals (ignored by parser) |
| `format short` / `long` / `hex` / `commas` | Fixed, full-precision, hex bits, or thousands separators |
| `format shortE` / `longE` / `shortG` / `longG` | MATLAB scientific (E) or compact general (G); also `short e`, `long g`, … |
| `format scientific` | rustlab alias for `shortE` (`long scientific` → `longE`) |
| `format` / `format default` | Reset to short (MATLAB); `default` is an explicit alias |
| `~/.rustlabrc` | Optional user-global TOML settings (`$XDG_CONFIG_HOME/rustlab/config.toml` wins if present). Sections: `[display] format`, `[plot] theme` / `default_axis`, `[notebook] theme` (a builtin or a theme-file name) / `code`, `[repl] history_limit` / `history` (bool; `false` or `RUSTLAB_NO_HISTORY=1` skips the history file), `[viewer] auto_connect` / `name`. Not a startup script. See `docs/rustlabrc.example.toml` and `help rustlabrc`. `rustlab-notebook` also reads a project `rustlab.toml` (`[notebook] theme` / `theme_dir`, and `[site]` brand / nav / footer / stylesheets for HTML pages). |
| REPL `while` / `if` / `for` / `switch` | At `>> `, an unclosed block continues at `.. ` until `end`. `...` continues a line. Ctrl-C or Ctrl-D on a continuation abandons the buffer and stays in the REPL |
| `;` | Suppress output on a statement |
| `#` / `%` | Comment |
| `...` | Line continuation — rest of line ignored, statement continues on next line |
| `run file.rlab` | Execute a script file; merges variables and functions into current scope. With no path jail, the working directory is the script directory for that run, then restored |
| `error('msg')` | Halt execution with an error message |
| `clear` | Remove all user variables and functions; keeps built-in constants |
| `clf` | Clear current figure (reset subplots, series, labels) |
| `close` / `close all` / `close(N)` | Dismiss the current figure / all figures / a figure by handle (also closes viewer windows when connected) |
| `for i = 1:n` … `end` | For loop; also iterates over a vector |
| `while cond` … `end` | While loop; condition is Bool, Scalar (nonzero), or Complex |
| `if expr` … `elseif expr` … `else` … `end` | Conditional; `elseif` and `else` are optional; single-line: `if cond, body; end` |
| `switch expr` … `case val` … `otherwise` … `end` | Match value against cases; first match wins; `otherwise` is default |
| `function [out] = name(args)` … `end` | User-defined function (single output) |
| `function [a, b, ...] = name(args)` … `end` | Multi-output user function (matlab convention); destructure with `[p, q, ...] = name(...)`; bare `v = name(...)` picks only the first output |
| `return` | Early return from a function |
| `@(x, y) expr` | Anonymous function (lambda). Snapshots the free variables of the body at creation (by value; a referenced matrix is shared copy-on-write, not copied). `feval` of a computed name snapshots the whole workspace |
| `@name` | Function handle — the builtin or user function, never a variable of the same name. `@f` while `f` holds a lambda copies that lambda |
| `arrayfun(f, v)` | Apply callable to each element; scalar results → Vector, vector results → Matrix |
| `parmap(f, xs)` | Parallel map across the rayon thread pool. `f` is a lambda or function handle; `xs` is a 1-D iterable. Output shape follows `f`'s return: scalar → Vector, length-`d` Vector → `(N, d)` Matrix, `m×n` Matrix → `(m, n, N)` Tensor3 (use `result(:, :, k)` to extract the k-th per-call matrix). All trials must return the same shape. Per-task RNG is deterministic given `seed(N)`. The pure-lambda denylist rejects plotting, `fprintf`, `savefig` / `saveanim`, and `seed` / `rng`. `save`, `load`, `run`, `whos`, `sparameters`, and `cache enable` / `cache add file` stay callable and use the caller's path jail (and plot context) on each worker. See `dev/plans/parmap_parreduce.md` (v1) and `dev/plans/parmap_nonscalar_outputs.md` (vector/matrix outputs). |
| `parmap(f, xs, "sum")` / `parsum(f, xs)` | Parallel sum of `f(x)` over `xs` without packing the per-call results. Scalar, vector, matrix, or tensor3 results of one shape; the result has that shape. Fixed pairwise tree over trial indices (`mid = lo + ceil(n/2)`, earlier trials left), so bit-identical across runs and thread counts. Shape mismatch errors name both trials. Same seeds and denylist as `parmap` |
| `nproc()` | Number of logical CPUs (= rayon pool size = `parmap` thread count). Respects cgroup limits on Linux. |
| `feval("name", args...)` | Call function by string name |
| `profile(fn1, fn2)` | Enable call profiling for named functions; `profile()` tracks all. Rows are nested calls with inclusive and self time, plus `[top-level]`, `[matmul]` (In/Out/Mbit/s from the operands and the product), and the storage-conversion rows `[widen]` / `[promote]`; `rustlab run --profile=ops` adds operator and indexing rows (operators count operand and result bytes; index rows do not) |
| `profile_report()` | Print profiling table to stderr immediately |
| `cache enable [path]` | Persistent function-result cache (~1 ms hit path; survives `notebook render`, REPL restart, CI). `[cache] enabled` / `--cache` are only the starting preference. Explicit `cache enable` / `cache enable "p.rcache"` / `cache "p.rcache"` opens the store everywhere (scripts, notebooks, piped stdin, REPL). `cache off` / `cache disable` closes it even when rc default is on. Only `--no-cache` blocks enable (`cache: disabled`, no `.rustlab/cache.db`). RNG-using functions are cacheable (key includes incoming RNG state; exit state restored on hit; self-seeding omits incoming state; `rng("shuffle")` / impure helpers skip the store). Full grammar: `cache add file <p>`, `cache add function f1, f2`, `cache remove function f`, `cache status`, `cache list [limit=N]`, `cache clear`, `cache prune older="30d" max_size=N`. See `docs/functions.md` § "Persistent Function Cache". `cache` is a soft keyword: it starts a cache statement only when followed by a subcommand or path, so `cache = 5` and `function [y, cache] = f(x)` still work. |
| `logspace(a, b, n)` | n log-spaced points from 10^a to 10^b |
| `rk4(f, y0, t)` | Fixed-step RK4; `f(t,y)`→ydot; `nt×n` like `ode45` |
| `odeset(...)` / `ode45(odefun, tspan, y0 [, opts])` / `ode23(...)` | Adaptive RK ODE solve; `@(t,y)` RHS; `[t,y]` with `y` as `nt×n`; optional `Events` → `te, ye, ie` |
| `optimset` / `optimget` | Optimization option struct for `fminsearch` / `lsq*` |
| `fminsearch(fun, x0 [, opts])` | Nelder–Mead derivative-free minimization; multi-output `fval`, `exitflag`, `output` |
| `lsqnonlin(fun, x0 [, lb, ub [, opts]])` | Nonlinear least squares; default Algorithm `"trust-region-reflective"` (Coleman–Li), optional `"levenberg-marquardt"` |
| `lsqcurvefit(fun, x0, xdata, ydata [, lb, ub [, opts]])` | Fit `fun(p,xdata)` to `ydata` (same backends as `lsqnonlin`) |
| `lyap(A, Q)` | Solve Lyapunov equation A*X + X*A' + Q = 0 |
| `gram(A, B, "c"/"o")` | Controllability or observability Gramian |
| `care(A, B, Q, R)` | Continuous Algebraic Riccati Equation → P |
| `dare(A, B, Q, R)` | Discrete Algebraic Riccati Equation → P |
| `place(A, B, poles)` | Ackermann pole placement (SISO) → K |
| `freqresp(A, B, C, D, w)` | H(jω) from state-space at each frequency ω |
| `svd(A)` / `svd(A, "econ")` | SVD (real or complex, including wide and rank-deficient). `s = svd(A)` → singular-value vector (descending). `[U, s, V] = svd(A)` → full `U` `m×m`, `V` `n×n`. `"econ"` or `0` → thin `U` `m×k`, `V` `n×k`. `s` is a vector; `U*diag(s)*V'` reconstructs in the economy form |
| `pinv(A)` / `pinv(A, tol)` | Moore-Penrose pseudoinverse (`n×m`). Default tol `max(m,n)*eps*σmax`. `pinv(0)` is 0 |
| `fzero(f, x0)` / `fzero(f, [a,b])` | Real root. Scalar start searches outward; a bracket uses Brent. Optional `tol` |
| `{"a", "b", "c"}` | String array literal (all elements must be strings) |
| `sa(i)` | String array indexing (1-based); `end` supported |
| `s.field` | Struct field access |
| `s.field = val` | Struct field assignment (auto-creates struct) |
| `T = table(a, b)` | Named columns, one row count. A variable names its column |
| `T.x` / `T.x = v` | Read, replace, or append a column |
| `T(rows, vars)` | Sub-table. `T{rows, var}` returns one column's cells |

---

## Math (all element-wise)

| Function | Description |
|---|---|
| `exp(v)` | $e^v$ |
| `sqrt(v)` | Square root |
| `abs(v)` | Absolute value / modulus |
| `log(v)` | Natural logarithm |
| `log10(v)`, `log2(v)` | Base-10 and base-2 logarithms. A negative real is the principal complex value (`log10(-1) = iπ/ln 10`), not NaN |
| `nextpow2(x)` | Smallest integer `p` with `2^p >= |x|` (complex uses `|z|`). `nextpow2(0)` is 0 |
| `sin(v)`, `cos(v)`, `tan(v)` | Trig (radians) |
| `cot(v)`, `sec(v)`, `csc(v)` | Reciprocal trig: `1/tan`, `1/cos`, `1/sin`. A pole is `Inf` (`cot(0)`) |
| `asin(v)`, `acos(v)`, `atan(v)` | Inverse trig |
| `atan2(y, x)` | Four-quadrant arctangent |
| `tanh(v)`, `sinh(v)`, `cosh(v)` | Hyperbolic trig |
| `asinh(v)`, `acosh(v)`, `atanh(v)` | Inverse hyperbolic trig. Outside the real domain the result is the principal complex value (`acosh(0.5) = 1.0472i`, `atanh(2) = 0.5493 + 1.5708i`), not NaN |
| `isnan(v)`, `isinf(v)`, `isfinite(v)` | Element-wise NaN / ±Inf / finite tests. Scalar → `true`/`false`; array → logical of the same shape. Complex: NaN or Inf if either part is |
| `floor(v)`, `ceil(v)`, `round(v)` | Rounding (applied to real and imaginary parts independently) |
| `sign(v)` | −1/0/+1 for real; `z/\|z\|` for complex |
| `mod(v, m)` | Modulo: `v − m·floor(v/m)` (m must be a real scalar) |
| `real(v)`, `imag(v)` | Real and imaginary parts |
| `conj(v)` | Complex conjugate — negates imaginary part |
| `angle(v)` | Phase = atan2(Im, Re), element-wise |

---

## Array Construction & Inspection

| Function | Description |
|---|---|
| `linspace(a, b, n)` | n evenly-spaced points from a to b |
| `zeros(n)` / `zeros(m, n)` / `zeros([m, n])` | n×n zero matrix, or m×n. A row is `zeros(1, n)`. Accepts `size()` output. A non-integral size, or an array past `2^48−1` elements, is an error |
| `ones(n)` / `ones(m, n)` / `ones([m, n])` | Same shapes as `zeros`, filled with ones |
| `eye(n)` | n×n identity matrix |
| `rand()` / `rand(n)` / `rand(m, n)` | Scalar, n×n, or m×n uniform on [0, 1). A row is `rand(1, n)`. |
| `randn()` / `randn(n)` / `randn(m, n)` | Same shapes for N(0, 1). A row is `randn(1, n)`. |
| `randi(imax)` / `randi(imax, n)` / `randi(imax, m, n)` / `randi([lo,hi], n)` | Scalar, n×n, or m×n integers. A row is `randi(imax, 1, n)` |
| `seed(N)` / `seed()` | Pin the RNG (`seed(N)`) or re-randomize from entropy (`seed()`). Startup / `rng("default")` = seed `0` (MATLAB-like; ChaCha12, not MT19937) |
| `rng(seed)` / `rng("shuffle")` / `rng("default")` / `s = rng()` | Same generator as `seed`. `rng(s)` restarts at `Seed`; it does not resume mid-stream |
| `len(v)` / `length(v)` | Number of elements. `length(scalar)` / `length(complex)` / `length(bool)` return `1` (since 0.3.4); `length(matrix)` returns `max(size(M))`; `length(Tensor3)` returns the longest axis. An array with a zero dimension (`zeros(4, 0)`, sparse `S(:, [])`, `{}`, `""`) has length 0. A string counts characters. Use `numel` for total element count. |
| `size(v)` / `size(v, dim)` / `[r, c, ...] = size(v)` | `[rows, cols]` as a Vector. `{}` and `""` / `''` are `[0, 0]`; a string is `[1, N]` (N characters); a struct or function handle `[1, 1]`; `[]` and `1:0` `[1, 0]`. A `dim` past the last dimension is 1. Several outputs: the last is the product of the remaining dims, extra outputs are 1 |
| `numel(v)` | Total element count, `prod(size(v))` (dense, sparse, string, cell, struct, function handle) |
| `isempty(x)` | True when any dimension is 0 (`numel(x) == 0`), including `""` and `{}`; e.g. `isempty(S(:, []))` |
| `diag(v)` / `diag(v, k)` / `diag(M)` / `diag(M, k)` | Diagonal matrix from a row, column, or scalar (`diag(5)` is a 1×1 matrix); or extract diagonal `k` (`k` an integer) |
| `reshape(M, r, c)` / `reshape(M, r, c, p)` | Reshape to r×c (Matrix) or r×c×p (Tensor3); column-major walk. `reshape(x, N, 1)` is an `N×1` column; `reshape(x, 1, N)` a row |
| `[I, J] = ind2sub(sz, IND)` / `[I, J, K] = ind2sub(sz, IND)` | 1-based column-major linear index → subscripts. `sz` is a size vector (rows first), rank ≤ 3. One output merges every dimension and is `IND`. Fewer outputs fold trailing sizes into the last subscript; extra outputs are 1. The result has the shape of `IND`. An index outside `1:prod(sz)` is an error (MATLAB `ind2sub` does not range-check) |
| `sub2ind(sz, I, J)` / `sub2ind(sz, I, J, K)` | Subscripts → the same linear index. A one-element subscript is repeated; other subscript arrays must be the same size (no row×column expansion). A trailing size of 1 may be omitted. An extra subscript pads `sz` with 1 and must be 1. Out of range is an error |
| `fliplr(A)` | Reverse columns. A vector is a row, so it reverses; an N×1 matrix is unchanged |
| `repmat(M, r, c)` | Tile M r×c times |
| `transpose(M)` | Non-conjugate transpose |
| `horzcat(A, B, ...)` | Horizontal concatenation (also `[A, B]`) |
| `vertcat(A, B, ...)` | Vertical concatenation (also `[A; B]`) |
| `meshgrid(x, y)` | Returns `[X, Y]` matrices for 2D grids |
| `gradient(v)` / `gradient(v, h)` / `gradient(v, x)` / `gradient(..., "order", 2)` | 1-D gradient, same orientation as `v`. Interior central (second-order). **Default endpoints are first-order** `(f(2)-f(1))/h` (MATLAB), unlike the 2-D / 3-D stencils' second-order boundaries; `"order", 2` gives second-order one-sided endpoints (exact for a quadratic, needs ≥ 3 samples) |
| `[Fx,Fy] = gradient(F[, dx, dy])` | 2-D gradient (rows index y, cols index x); 2nd-order interior + one-sided boundary |
| `divergence(Fx, Fy[, dx, dy])` | 2-D divergence ∂Fx/∂x + ∂Fy/∂y |
| `curl(Fx, Fy[, dx, dy])` | 2-D scalar curl ∂Fy/∂x − ∂Fx/∂y (z-component of ∇×F) |

---

## Geometry / Masks

Returns a real-valued matrix the same shape as the meshgrid `X` / `Y` inputs, with `1.0` inside the shape and `0.0` outside. Compose with element-wise math: `M1 .* M2` (intersection), `1 - M` (complement), `max(M1, M2)` (union).

| Function | Description |
|---|---|
| `rect_mask(X, Y, x0, y0, w, h)` | Axis-aligned rectangle mask, inclusive on all four sides |
| `rect_mask(..., "coverage", K)` / `disk_mask(..., "coverage", K)` / `polygon_mask(..., "coverage", K)` | Area-fraction map in `[0, 1]` from K×K sub-samples per meshgrid cell (cell centred on its node; `K = 1` is the binary mask) |
| `disk_mask(X, Y, xc, yc, r)` | Closed-disk mask `(X-xc)² + (Y-yc)² ≤ r²` |
| `polygon_mask(X, Y, verts)` | Polygon mask via even-odd ray casting; `verts` is N×2 |

---

## FDTD (3-D)

Yee stepper with PEC walls; vacuum unless `fdtd_media`, `fdtd_pec`, or `fdtd_port` add materials, metal, or a lumped port. `fdtd_cpml` adds an absorber inside the walls. `fdtd_ntff` / `fdtd_farfield` are the near-to-far transform (v1: six-face CPML, homogeneous lossless exterior). Indices are 1-based `(i, j, k)` = (y row, x column, z page); components `"ex"` … `"hz"`.

| Function | Description |
|---|---|
| `fdtd3d(nx, ny, nz, dx, dy, dz [, "courant", s] [, "threads", n])` | Opaque grid handle; `dt` from the CFL limit, `s` in `(0, 1]` (default 0.99). `n` is 0 (shared pool, default) or 1 (serial). Grids of 8,192 cells or more step in parallel (fields, CPML correction, near-to-far) unless `n` is 1, bit-identical to serial |
| `fdtd_info(sim)` | Struct: sizes, spacing, `dt`, `courant`, `steps`, `bytes` (includes NTFF), `c0`, `cpml` (1×6 face thicknesses), `ntff` (armed frequency count), `threads` |
| `fdtd_media(sim, eps_r [, mu_r [, sigma]])` | Cell-centred materials: real scalars or `ny × nx × nz` Tensor3s; `sigma` in S/m; recomputes `dt` |
| `fdtd_pec(sim, mask)` / `fdtd_pec(sim, axis, index, mask2d)` | Metal: every edge of each nonzero cell, or a sheet on node plane `index` (`1 .. n+1`, `fdtd_slice` layout) |
| `fdtd_cpml(sim, n [, key, value...])` / `fdtd_cpml(sim, face, n)` | CPML absorber, `n` cells inside the PEC walls. Faces `xmin`…`zmax`; `0` turns one face off. Defaults: `sigma_factor` 1, `kappa_max` 1, `alpha_max` 0, `order` 3, `alpha_order` 1 |
| `gaussian_pulse(t, t0, tau [, f0])` | `exp(-((t-t0)/tau)^2) cos(2π f0 (t-t0))`, shape of `t` |
| `fdtd_source(sim, comp, i, j, k, "soft"\|"hard", waveform...)` | E-edge source: `"gaussian", t0, tau`, `"modulated", t0, tau, f0`, or a sampled vector; a range on the component's axis is a stack |
| `fdtd_port(sim, comp, i, j, k, Z0, waveform...)` | One series lumped port, resistance `Z0` ohms. A range on the component's axis is a stack. v1 accepts one port |
| `fdtd_s11(sim)` / `fdtd_s11(V, I, dt, Z0)` | 1-port `sparameters` S11. Half-step correction on `I`. No window unless `"window", "hann"` (steady tones). `"nfft", M` zero-pads (interpolation, not finer resolution). `fdtd_s11(sim)` refuses an undecayed pulse. DC dropped |
| `fdtd_probe(sim, comp, i, j, k)` | Record one component every step; returns the probe column |
| `fdtd_run(sim, nsteps)` / `fdtd_step(sim [, n])` | Advance; returns the record plus `seconds`, `cell_updates`, `cell_rate`. Ctrl+C returns the partial record with `interrupted = true` |
| `fdtd_record(sim)` | `t`, `dt`, `steps`, `probe` (`steps × nprobes`), `V` and `I` (`steps × nports`), `Z0`, `interrupted` |
| `fdtd_slice(sim, comp, axis, index)` | One plane: `"z"` → `ny × nx`, `"y"` → `nx × nz`, `"x"` → `ny × nz` |
| `fdtd_ntff(sim, freqs [, "margin", m])` | Arm the near-to-far box before the first step. Default margin 2. Empty `freqs` disarms. At least 10 cells per background wavelength |
| `fdtd_farfield(sim, theta, phi [, "origin", xyz] [, "decay", "pulse"\|"off"])` | `Etheta` / `Ephi` (V·s), flux directivity, port-power gain and realized gain (`NaN` with no port). Default origin is the box centroid. A pulse tail above 1e-3 is an error unless `"off"`. A nonfinite field, port record, or flux is an error either way |

---

## Tensor3 (rank-3)

A `Tensor3` is a complex `(m, n, p)` array — `m` rows, `n` columns, `p` pages. 1-based indexing on every axis. No broadcasting between Matrix and Tensor3, and no `*`/`/` between two Tensor3s — use `.*` / `./`.

| Function | Description |
|---|---|
| `zeros3(m, n, p)` / `zeros3([m,n,p])` | Rank-3 complex zero tensor; bracket form accepts `size()` output |
| `ones3(m, n, p)` | Rank-3 complex ones tensor |
| `rand3(m, n, p)` | Tensor3 of U[0, 1) samples |
| `randn3(m, n, p)` | Tensor3 of N(0, 1) samples |
| `reshape(A, m, n, p)` | Reshape Vector / Matrix / Tensor3 → Tensor3 (column-major) |
| `cat(3, A, B, ...)` | Concatenate matrices along the page axis (`cat(1,...)` rows, `cat(2,...)` cols) |
| `permute(A, [d1, d2, d3])` | Reorder axes; `[d1, d2, d3]` is a permutation of `[1, 2, 3]` |
| `squeeze(A)` | Drop singleton dims → Matrix / Vector / Scalar; non-Tensor3 inputs pass through |
| `size(A)` / `size(A, 3)` | `[m, n, p]`; `size(A, 3)` is 1 for a 2-D value |
| `ndims(A)` | `3` for Tensor3, `2` otherwise (Octave convention) |
| `A(:, :, k)` | Page slice → Matrix(m, n) (trailing singleton dropped, MATLAB) |
| `A(i, :, :)` / `A(:, j, :)` | First- / second-axis slice → `1×n×p` / `m×1×p` Tensor3 (MATLAB). `squeeze` → Matrix(n, p) / Matrix(m, p) |
| `A(i, j, :)` / `A(i, :, k)` / `A(:, j, k)` | `1×1×p` Tensor3 / `1×n` matrix / `m×1` column |
| `A(1:2, :, :)`, `A(:, :, 1:2)` | Ranges keep rank 3 when two or more axes select several elements; a one-element range matches a scalar index |
| `A(:)` / `A(k)` / `A(idx)` / `A(mask)` | Linear, column-major (`i` fastest, then `j`, then `k`). `A(:)` is a column; `A(T > 0)` (same-size 0/1 Tensor3) is a column |
| `A(i, j)` | Two subscripts fold the pages: `j` in `1:n*p` (MATLAB) |
| `A(i, :, :) = M`, `A(:, :, k) = M`, `A(i, j, :) = v`, `A(idx) = v`, `A(mask) = 0` | Assignment takes the same subscripts; `M` has the slice's shape, `v` may be a row or a column, a scalar broadcasts. No growth past the end and no two-subscript write (MATLAB has both) |
| `T > 0`, `T == U`, `!T`, `and(P, Q)` | Element-wise with a scalar or a same-size Tensor3; result is a 0/1 Tensor3 (no rank-3 logical); as an index it is a mask: `T(M)`, `T(M) = 0` |
| `abs(T)`, `sqrt(T)`, `sign(T)`, `floor(T)`, `exp(T)`, `log(T)`, `real(T)`, `conj(T)`, … | Element-wise math keeps the `(m, n, p)` shape |
| `min(T, s)`, `max(T, U)` | Two-argument element-wise min / max |
| `find(T)` / `[r, c] = find(T)` / `[r, c, v] = find(T)` | Column-major linear indices (the `T(:)` order). As in MATLAB, `c` merges the trailing dims (`(k-1)*n + j`); use `ind2sub(size(T), find(T))` for `[i, j, k]` |
| `save("T.npy", A)` / `load(...)` | NPY preserves rank-3 shape natively |
| `[Fx,Fy,Fz] = gradient3(F[, dx, dy, dz])` | 3-D gradient (axis 0 = y, axis 1 = x, axis 2 = z); same stencils as `gradient` |
| `divergence3(Fx, Fy, Fz[, dx, dy, dz])` | 3-D divergence ∂Fx/∂x + ∂Fy/∂y + ∂Fz/∂z |
| `[Cx,Cy,Cz] = curl3(Fx, Fy, Fz[, dx, dy, dz])` | 3-D curl ∇×F (returns 3 Tensor3 components) |

**Slices + write:**
```r
T = reshape(1:24, 2, 3, 4)
page = T(:, :, 2)              # Matrix(2, 3)
slab = T(2, :, :)              # Tensor3(1, 3, 4); squeeze(slab) → Matrix(3, 4)
U = zeros3(2, 2, 3)
U(:, :, 2) = [1, 2; 3, 4]      # page assignment
```

**Stack matrices into pages:**
```r
stacked = cat(3, [1,2;3,4], [5,6;7,8])    # Tensor3(2, 2, 2)
```

---

## Statistics

| Function | Description |
|---|---|
| `sum(v)` / `sum(M)` / `sum(M, dim)` | Sum elements: vector → scalar; matrix → row of column sums (default dim 1) or column of row sums (dim 2). A 1×N row with `dim = 1` (or an N×1 column with `dim = 2`) is returned unchanged; the long axis and the default still reduce to a scalar. `sum(sum(M))` is the matlab idiom for total. |
| `prod(v)` | Product of all elements |
| `cumsum(v)` / `cumsum(M)` / `cumsum(M, dim)` | Running totals; matrix → same shape, per-column by default. |
| `min(v)`, `max(v)` / `min(M)`, `max(M)` / `min(a,b)`, `max(a,b)` / `min(M, [], dim)`, `max(M, [], dim)` / `[m, i] = max(v)` | Min/max of vector or 1-D matrix → scalar; matrix → row of column mins (default dim 1); two-argument form is elementwise over scalars/vectors/matrices with `+`-style broadcast (per element, NaN loses to non-NaN). **Multi-return** `[m, i]` returns the 1-based first-occurrence index alongside the value (vector / matrix / 3-arg axis forms only — not the two-argument elementwise form). Comparison key: real value for purely-real input, magnitude `|z|` for complex (diverges from MATLAB on equal magnitudes — first-occurrence wins). NaN skipped; all-NaN input errors. |
| `argmin(v)`, `argmax(v)` / `argmin(M)`, `argmax(M)` / `argmin(M, dim)`, `argmax(M, dim)` | 1-based position of min / max; vector → scalar; matrix → row of per-column positions (default), or column of per-row with dim=2. Same comparison-key and NaN rules as `min` / `max`, so the index from `[m, i] = max(v)` always equals `argmax(v)`. (There is no `~` output placeholder — bind to a dummy variable.) |
| `mean(v)` / `mean(M)` / `mean(M, dim)` | Arithmetic mean; same axis rules as `sum`. |
| `median(v)` / `median(M)` / `median(M, dim)` | Median of real values; same axis rules. Complex input is an error. Empty is NaN. |
| `std(x)` / `std(x, w)` / `std(x, w, dim)` | Standard deviation. `w` is 0 (divide by n−1, the default), 1 (divide by n), or a weight vector (divide by the sum of the weights). Empty is NaN. One finite observation is 0. `std(Inf)` and `var(Inf)` are NaN. `std(M)` is per column; `std(M, 0, 2)` is per row. |
| `var(x)` / `var(x, w)` / `var(x, w, dim)` | Variance, `std` before the square root. Same `w` and the same shapes. |
| `prod(v)` / `prod(M)` / `prod(M, dim)` | Product; same axis rules. |
| `median(v)` | Median of real values (average of the two middle elements when the length is even). Complex input is an error. Empty is NaN |
| `std(v)` / `var(v)` | `std(v, w, dim)` and `var`. `w` is 0, 1, or a weight vector. Empty is NaN. `std(Inf)` and `var(Inf)` are NaN |
| `sort(A)` / `sort(A, dim)` / `sort(A, "descend")` / `[s, i] = sort(A)` | Sort. Real values are numeric; any nonzero imaginary part sorts by magnitude, then phase. NaNs sort above `+Inf`. Ties keep input order, and `-0` equals `+0`. A matrix sorts each column unless `dim` is given |
| `trapz(v)` / `trapz(x, v)` / `trapz(M)` / `trapz(x, M)` | Trapezoidal integration (unit or explicit spacing); matrices integrate per column → 1×n row |
| `cumtrapz(Y)` / `cumtrapz(X, Y)` / `cumtrapz(Y, dim)` | Cumulative trapezoid. First sample is 0. Vectors keep orientation; matrices default to down columns |
| `diff(X)` / `diff(X, n)` / `diff(X, n, dim)` | Adjacent difference, repeated `n` times. Vectors keep orientation; matrices default to dim 1 |
| `hist(v)` / `hist(v, n)` | Histogram; returns 2×n matrix (bin centers, counts). Alias: `histogram()` |
| `histogram(v); savefig(file)` | Save histogram to PNG or SVG |
| `all(v)` | True if all elements nonzero. Accepts a scalar, vector, 1×N row, or N×1 column. |
| `any(v)` | True if any element nonzero |

---

## Finance

| Function | Description |
|---|---|
| `cumprod(v)` / `cumprod(M, dim)` / `cumprod(..., "reverse")` | Running products; same shape/dim rules as `cumsum`; `"reverse"` from end to start. Compound growth: `rev0 * cumprod(g)`. |
| `npv(rate, cf)` / `npv(rate, cf, terminal)` | Excel end-of-period NPV (`cf(1)` at t=1); optional terminal at last period; vectorized rates. |
| `irr(cf)` / `[r, all] = irr(cf)` | Internal rate of return (`cf(1)` at t0, MATLAB selection); errors if no sign change. |

Examples: `examples/finance/*.rlab`, notebook `examples/notebooks/dcf.md`.

---

## Robotics (rotations / SE(3) / FK / IK)

Quaternions are scalar-first rows `[w x y z]` (MATLAB Robotics / Aerospace). Default Euler sequence is `"ZYX"` (radians). `rotx`/`roty`/`rotz` take **degrees**. `quatrotate` is Aerospace **passive** (frame); active point rotation uses `quat2rotm(q)*v`.

| Function | Description |
|---|---|
| `wrapToPi` / `wrapTo2Pi` / `wrapTo180` / `wrapTo360` | Angle wrapping (Mapping Toolbox endpoint rules) |
| `rotx` / `roty` / `rotz` | 3×3 elementary rotations (degrees) |
| `quaternion` / `quatnormalize` / `quatconj` / `quatmultiply` | Build / unit-normalise / conjugate / Hamilton product |
| `quatrotate(q, r)` | Passive frame rotation of row vectors |
| `quat2rotm` / `rotm2quat` | Quaternion ↔ 3×3 premultiply rotation matrix |
| `eul2quat` / `quat2eul` / `eul2rotm` / `rotm2eul` | Euler ↔ quat / rotm (default `"ZYX"`) |
| `slerp(q1, q2, t)` | Spherical linear interpolation, `t ∈ [0,1]` |
| `trvec2tform` / `tform2trvec` / `rotm2tform` / `tform2rotm` | Translation / rotation ↔ 4×4 SE(3) |
| `tformmul` / `tforminv` | Compose / invert homogeneous transforms |
| `fkine_dh(dh, q)` / `[T, Ti] = …` | Serial FK from DH table `n×4 [a α d θ]`; `Ti` is `4×4×n` |
| `fkine_joints(axes, offsets, q)` | Serial FK from joint axes + offsets |
| `numjac(f, x [, step])` | Central-difference Jacobian (`m×n`) |
| `ikine_dls(fk, target, q0, …)` | Damped least-squares IK → `[q, converged, iters]` |

Examples: `examples/robotics/*.rlab`, notebook `examples/notebooks/biped_leg_ik.md`.

---

## Linear Algebra

| Function | Description |
|---|---|
| `dot(u, v)` | Inner (dot) product |
| `cross(u, v)` | 3-element cross product |
| `outer(u, v)` | Outer product → N×M matrix |
| `kron(A, B)` | Kronecker product. A vector is a `1×n` row, so a row with a column is an outer product |
| `norm(v)`, `norm(v,p)` | Vector p-norm. Dense `norm(A)` is the 2-norm (largest singular value, same as `norm(A, 2)`), from a capped Lanczos iteration (Ctrl+C stops it). `norm(A, "fro")` is Frobenius, `norm(A, 1)` max column sum, `norm(A, Inf)` max row sum. Empty is 0. `NaN` in, `NaN` out; `Inf` in, `Inf` out unless a `NaN` is present. Sparse `norm(S)` stays Frobenius; `norm(S, 2)` is spectral | 
| `cond(A)` / `cond(A, p)` | Condition number. Default and `p=2` are `σ_max/σ_min`. `p=1` and `Inf` are `‖A‖‖A⁻¹‖` (square only). Singular → `Inf` |
| `inv(M)` | Matrix inverse |
| `det(M)` | Determinant |
| `trace(M)` | Sum of the main diagonal. The matrix must be square |
| `rank(M)` | Numerical rank: count of singular values above `max(m,n)·eps·σ_max` |
| `eig(A)` / `[V, D] = eig(A)` | Dense eigendecomposition (`dense_eig`). 1-output returns the N×1 column vector of eigenvalues; 2-output returns V (eigenvector matrix) + D (diagonal matrix of eigenvalues, matlab convention). Hermitian or real symmetric: real eigenvalues, ascending, orthonormal V. |
| `eig(A, "vector")` / `eig(A, "matrix")` | Output-form override (matlab convention): force D to a column vector or a diagonal matrix regardless of nargout. Composes with the generalized form: `eig(A, B, "vector")`. |
| `eig(A, B)` / `[V, D] = eig(A, B)` | Generalized eig: solves `A·v = λ·B·v` by reducing to standard `eig(inv(B)·A)`. Requires B invertible. |
| `expm(M)` | Matrix exponential $e^M$ (Padé approximant) |
| `linsolve(A, b)` | Square solve, same path as `A\b`. A vector is a column; a dense solution is `n×1` |
| `mldivide(A, b)` / `A\b` | Same solve as `\`. Warns when A is singular or ill-conditioned and still returns a basic solution |
| `mrdivide(B, A)` / `B/A` | Right division, `X*A = B`, via `(A' \ B')'` |
| `qr(A)` / `[Q, R] = qr(A)` / `[Q, R, p] = qr(A)` / `qr(A, 0)` | Householder QR. One or two outputs are unpivoted. Three outputs column-pivot: `p` is 1-based and `A(:, p) = Q*R`. `"matrix"` returns `P` with `A*P = Q*R`. `0` / `"econ"` is economy |
| `null(A)` | Orthonormal nullspace from the SVD (`n×k`; `n×0` when A has full rank) |
| `orth(A)` | Orthonormal column space from the SVD |
| `[L, U, P] = lu(A)` | Dense LU, `P*A = L*U`. `[L, U] = lu(A)` absorbs `P` into `L`. Sparse `lu` still returns a factor handle |
| `roots(p)` | Roots of polynomial with coefficients p |
| `poly(r)` / `poly(A)` | Monic coeffs from roots, or characteristic polynomial of square `A`; empty → `1` |
| `polyfit(x, y, n)` / `[p, S, mu] = polyfit(x, y, n)` | Degree-n least-squares polynomial, descending powers, via QR. `S` has `R`, `df`, `normr`. `mu` centers `x` and changes `p` |
| `polyval(p, x)` / `polyval(p, x, S, mu)` | Horner evaluation; result has the shape of `x`. With `mu`, `x` is centered first |
| `interp1(x, y, xi [, method [, "extrap" or fill]])` | 1-D interpolation: `linear` (default), `nearest`, `previous`, `next`, `spline` (not-a-knot), `pchip`, `makima`. NaN outside the range unless `"extrap"` or a numeric fill. A NaN query stays NaN. Inf is outside the range |

---

## Special Functions

| Function | Description |
|---|---|
| `[K, E] = ellipke(m)` | Complete elliptic integrals (AGM); parameter m = k², domain [0, 1] |
| `laguerre(n, alpha, x)` | Associated Laguerre polynomial $L_n^\alpha(x)$, element-wise |
| `legendre(l, m, x)` | Associated Legendre polynomial $P_l^m(x)$, element-wise |
| `convolve(x, h)` | Linear convolution (output length = len(x)+len(h)-1) |
| `xcorr(x)` / `xcorr(x, y [, maxlag] [, scale])` | Cross-correlation, zero lag in the middle. Length `2N−1` when `maxlag` is omitted. `scale`: `none`, `biased`, `unbiased`, `normalized`/`coeff` (a matrix with several columns accepts only `none`). `xcorr([])` is an empty row. `[r, lags]` returns the lag axis. A `maxlag` whose length does not fit is an error |
| `xcov(...)` | `xcorr` after each signal's mean is removed |
| `factor(n)` | Prime factorization |

---

## Fourier Transforms

| Function | Description |
|---|---|
| `fft(v)` / `fft(v, n)` | DFT with exactly `length(v)` bins; optional `n` zero-pads or truncates first (any positive n) |
| `ifft(V)` / `ifft(V, n)` | Inverse DFT (1/n scaling); any length |
| `fftshift(V)` | Shift zero-frequency to center |
| `fftfreq(n, sr)` | Frequency axis for n-point DFT at sample rate sr |
| `spectrum(v, sr)` | Returns 2×n matrix: row 1 = Hz (DC-centered), row 2 = complex spectrum |
| `[Pxx, f] = pwelch(x, fs)` | Welch's PSD estimator (Hamming default, 50% overlap, no detrending, auto-sided). Bare call auto-plots dB PSD |
| `[S, f, t] = stft(x, fs)` | Short-Time Fourier Transform. Hann window default length 128, 50% overlap. Rows = freq, cols = time. Bare call auto-renders spectrogram |
| `spectrogram(x, fs)` | Heatmap of `20·log10(|S|)` via `imagesc` with viridis colormap, 80 dB floor, `axis("xy")` |
| `[W, f, t] = waterfall(x, fs)` | Frequency waterfall: `[n_time × n_freqs]` dB magnitude matrix with row 1 = newest segment, col 1 = DC. `t` is monotonically decreasing |
| `[W, freqs, t] = cwt(x, fs)` | Continuous Wavelet Transform (Morlet). 64 log-spaced scales by default; `cwt(x, fs, "morlet", n_or_vector)` overrides. Bare call auto-renders scalogram |
| `scalogram(x, fs)` | Heatmap of `20·log10(|W|)` — same colormap/floor as `spectrogram`, log-frequency y-axis (rows are log-spaced scales) |
| `state = pwelch_stream_init(fs, win, noverlap, nfft [, ema_alpha])` / `[Pxx, state] = pwelch_stream(frame, state)` | Streaming Welch PSD. Cumulative average converges to batch `pwelch_psd`; `ema_alpha ∈ (0, 1]` opts into EMA |
| `state = stft_stream_init(fs, win, noverlap, nfft [, sided])` / `[S_cols, state] = stft_stream(frame, state)` | Streaming STFT. Emits 0+ new spectrogram columns per frame; `n_freqs × 0` when none |
| `state = waterfall_stream_init(fs, win, noverlap, nfft, time_history [, vmin_db, vmax_db, colormap, smooth_frames, update_every])` / `[fig, state] = waterfall_stream(samples, fig, state)` | Combined-call streaming waterfall: `figure_live(2, 1)` gets a line spectrum on top and a downward-scrolling heatmap below (newest row at top). Auto-labels panels on first redraw |
| `state = cwt_stream_init(fs, n_samples [, n_scales \| scales])` / `[W, state] = cwt_stream(frame, state)` | Sliding-window CWT — recomputes over the latest `n_samples` on each call |
| `plot_update_heatmap(fig, panel, matrix [, colormap [, vmin, vmax]])` | Live heatmap counterpart of `plot_update`. Drives ratatui + rustlab-viewer over the existing PanelHeatmap wire. Row 0 at the bottom (`imagesc` convention); waterfalls use a separate path that puts row 0 at the top |

---

## DSP — Filters

| Function | Description |
|---|---|
| `fir_lowpass(taps, cutoff_hz, sr, window)` | FIR lowpass coefficients |
| `fir_highpass(taps, cutoff_hz, sr, window)` | FIR highpass coefficients |
| `fir_bandpass(taps, low_hz, high_hz, sr, window)` | FIR bandpass coefficients |
| `butterworth_lowpass(order, cutoff_hz, sr)` | Butterworth IIR lowpass. One output is `b`; `[b, a] = ...` also returns the monic denominator. −3 dB at `cutoff_hz` |
| `butterworth_highpass(order, cutoff_hz, sr)` | Butterworth IIR highpass. Same one-output / two-output split |
| `filter(b, a, x)` | Causal direct-form filter. `a` is normalised so `a(1) = 1`. `a = [1]` is an FIR. `x` may be complex |
| `filtfilt(b, a, x)` | Zero-phase forward-backward IIR filter; use `a=[1]` for FIR |
| `fir_lowpass_kaiser(cutoff_hz, trans_bw_hz, atten_db, sr)` | Auto-designed Kaiser lowpass |
| `fir_highpass_kaiser(cutoff_hz, trans_bw_hz, atten_db, sr)` | Auto-designed Kaiser highpass |
| `fir_bandpass_kaiser(lo_hz, hi_hz, trans_bw_hz, atten_db, sr)` | Auto-designed Kaiser bandpass |
| `fir_notch(center_hz, bw_hz, sr, taps, window)` | FIR notch filter |
| `firpm(n_taps, bands, desired)` | Parks-McClellan optimal equiripple FIR |
| `firpm(n_taps, bands, desired, weights)` | Parks-McClellan with per-band weights |
| `firpmq(n_taps, bands, desired [, weights [, bits [, n_iter]]])` | Integer-coefficient Parks-McClellan (default bits=16, n_iter=8); returns integer taps. For unit-gain passband use `freqz(h / sum(h), ...)` to normalize. |
| `freqz(h, n_points, sr)` | Complex frequency response → 2×n matrix. `f_k = k·sr/(2n)` on `[0, Nyquist)`, any `n` |
| `upfirdn(x, h, p, q)` | Upsample·filter·downsample via polyphase decomposition |
| `window(name, n)` | Window vector; names: `"hann"` `"hamming"` `"blackman"` `"rectangular"` `"kaiser"` |

## DSP — Channel Coding

| Function | Description |
|---|---|
| `poly2trellis(K, codegen [, feedback])` | Trellis struct of a convolutional code (MATLAB fields; octal generators; several inputs and recursive codes) |
| `istrellis(t)` | Whether `t` is a valid trellis struct |
| `vitdec(code, trellis, tblen, opmode, dectype [, nsdec])` | Viterbi decoder. `opmode` `"trunc"` / `"term"` / `"cont"`, `dectype` `"hard"` / `"soft"` (+ `nsdec`) / `"unquant"` |

---

## Control Systems

| Function | Description |
|---|---|
| `tf("s")` / `tf(num, den)` | Create transfer function: Laplace variable, or from coefficient vectors (descending power) |
| `tf(sys)` / `tf(A, B, C, D)` | Convert state-space to transfer function (SISO; Faddeev–LeVerrier) |
| `tfdata(G)` | `[num, den] = tfdata(G)` — extract coefficient vectors from a transfer function |
| `pole(G)` | Poles of a transfer function |
| `zero(G)` | Zeros of a transfer function |
| `ss(G)` / `ss(A, B, C, D)` | Convert TF to state-space (observable canonical form), or build SS directly from matrices |
| `c2d(sys, Ts [, method])` / `c2d(A,B,C,D,Ts [, method])` / `c2d(num,den,Ts [, method])` | Continuous→discrete. Methods `"zoh"` (default), `"foh"`, `"tustin"` (+ optional prewarp rad/s), `"matched"` (SISO). `tf`/`ss` do not store `Ts`. |
| `d2c(sys, Ts [, method])` / `d2c(Ad,Bd,Cd,Dd,Ts [, method])` / `d2c(numd,dend,Ts [, method])` | Discrete→continuous. Methods `"zoh"` (default; `logm`, errors on negative-real eigs), `"tustin"`. `Ts` always required. |
| `ctrb(A, B)` | Controllability matrix |
| `obsv(A, C)` | Observability matrix |
| `bode(sys)` | Bode plot in terminal |
| `nyquist(sys)` / `nyquist(sys, w)` / `nyquist(sys, "pos-only")` / `[re, im, w] = nyquist(sys)` | Nyquist plot of L(jω) (closed contour, -1 marker, equal aspect, auto densification near -1). Accepts tf or ss. |
| `step(sys)` | Step response plot in terminal |
| `margin(sys)` | Gain and phase margins |
| `lqr(A, B, Q, R[, N])` / `lqr(sys, Q, R[, N])` | Continuous LQR: `[K,S,P]`, u = −Kx |
| `dlqr(A, B, Q, R[, N])` | Discrete LQR: `[K,S,P]`, solves DARE |
| `rlocus(sys)` | Root locus plot in terminal |

---

## Estimation

| Function | Description |
|---|---|
| `[L, P, E] = lqe(A, G, C, Q, R[, N])` | Continuous LQE (dual of `lqr` / CARE); Kalman gain `L` |
| `[kest, L, P] = kalman(sys, Qn, Rn[, Nn])` | Steady-state Kalman design from continuous `ss`; `H` must be 0 |
| `[x, P] = kf_predict(x, P, A, Q)` / `kf_predict(x, P, A, B, u, Q)` | Discrete linear Kalman predict |
| `[x, P, K] = kf_update(x, P, y, C, R[, "joseph"])` | Discrete linear Kalman update |
| `[x, P] = ekf_predict(x, P, f, F, Q)` / with `u` | EKF predict (`F = []` → numerical Jacobian) |
| `[x, P, K] = ekf_update(x, P, y, h, H, R)` | EKF update (`H = []` → numerical Jacobian) |
| `q = madgwick(q, gyro, accel[, mag], beta, dt)` | Madgwick AHRS step; gyro rad/s; `q = [w;x;y;z]` |
| `[q, eInt] = mahony(q, gyro, accel[, mag], kp, ki, dt[, eInt])` | Mahony AHRS step with optional integral error |

---

## S-Parameters (RF)

Phases 1–2: data type, Touchstone I/O, accessors, parameter-set conversions, cascade/deembed/renormalise. Smith chart, network plots, and analysis (VSWR, K, gain circles) ship in later phases.

**Construction and inspection**

| Function | Description |
|---|---|
| `sparameters("amp.s2p")` | Read a Touchstone v1.1 file (`.s1p` .. `.s4p`); returns a struct |
| `sparameters(S, freqs)` / `sparameters(S, freqs, Z0)` | Build from a Tensor3 `[n_freqs, n_ports, n_ports]` and real freq vector (Hz). Default `Z0 = 50` Ω |
| `nports(s)` | Port count (scalar) |
| `freqs(s)` | Real frequency vector (Hz) |
| `sij(s, i, j)` | Complex Vector of `S_{ij}(f)` (1-based port indices) |
| `s11(s)` / `s12(s)` / `s21(s)` / `s22(s)` | Convenience 2-port accessors |
| `parameter_type(s)` | Tag of the parameter set: `"S"` / `"Z"` / `"Y"` / `"T"` / `"ABCD"` |
| `s.parameters` / `s.frequencies` / `s.num_ports` / `s.impedance` | Direct field access via the struct |
| `save("out.s2p", s)` | Write S-parameters as Touchstone v1.1 (RI / Hz / 15 sig-figs) |

**Conversions** (preserve frequency grid and Z0; tag changes)

| Function | Direction | Ports |
|---|---|---|
| `s2z(s)` / `z2s(z)` | S ↔ Z | N |
| `s2y(s)` / `y2s(y)` | S ↔ Y | N |
| `s2t(s)` / `t2s(t)` | S ↔ T (cascade form) | 2 |
| `s2abcd(s)` / `abcd2s(a)` | S ↔ ABCD (chain form) | 2 |

**Network composition**

| Function | Description |
|---|---|
| `cascade(s1, s2, ...)` | Cascade ≥2 two-port S networks via T multiplication. Frequency grids and Z0 must match. |
| `deembed(meas, left, right)` | Recover DUT from `cascade(left, dut, right)`: `T_DUT = T_L⁻¹ · T_meas · T_R⁻¹` |
| `newref(s, Z_new)` | Renormalise to a new reference impedance (scalar Z_new) |

**Smith chart plotting** (Γ = (z − 1)/(z + 1), inductive half on top; labelled r / x grid in SVG/PNG, PDF, HTML, viewer, and animation; grid without labels in the terminal)

| Function | Description |
|---|---|
| `smith(s)` / `smith(s, i, j)` | Plot S11 and S22 (default) or a specific Sij on a Smith chart; S-parameters only; adds to the chart under `hold on` |
| `smith(gamma)` / `smith(0.5 + 0.1*j)` | Plot a raw complex reflection-coefficient Vector, or one value as a marker |
| `smith("file.s2p")` | Convenience: load Touchstone and plot |
| `smith(..., "grid", "Z" \| "Y" \| "ZY")` | Grid mode: impedance (default), admittance, or immittance overlay |
| `smith(..., "DisplayName", name)` / `"label"` | Legend text for a single-trace call (overrides default `"Γ"` / `"Sij"`); empty string hides the entry |
| `marker(gamma)` / `marker(gamma, "label")` / `marker(..., "Color", c)` | Drop a labelled scatter point on the active Smith axes; `c` is a name, letter, `#rrggbb`, or `[r g b]` in [0, 1] (same `"Color"` option on `smith`) |

**Network plots vs frequency** (log-x axis; uses semilogx internally)

| Function | Description |
|---|---|
| `rfplot(s)` | Default 2×2 review panel for a 2-port: \|S11\|, \|S21\|, \|S12\|, \|S22\| in dB; eng-unit freq axis (`Frequency (GHz)`, …) |
| `rfplot(s, "db", i, j)` | Single dB trace `20·log10|Sij|` |
| `rfplot(s, "magnitude", i, j)` | Single trace, linear `|Sij|` |
| `rfplot(s, "phase", i, j)` | Wrapped phase in degrees |
| `rfplot(s, "unwrap", i, j)` | Unwrapped phase in degrees |
| `rfplot(s, "groupdelay", i, j)` | Group delay τ_g = −dφ/dω, seconds (central difference on unwrapped phase) |

**Analysis** (per-frequency vectors; 2-port-only where noted)

| Function | Returns | Notes |
|---|---|---|
| `vswr(s, port)` | real Vector | `(1+\|Sii\|)/(1−\|Sii\|)`; cap at 1e6 |
| `return_loss(s, port)` | real Vector, dB | `−20·log10\|Sii\|`; floor at 200 dB |
| `insertion_loss(s, i, j)` | real Vector, dB | `−20·log10\|Sij\|` |
| `gammain(s, gamma_load)` | complex Vector | 2-port; load can be scalar (broadcast) or per-frequency vector |
| `gammaout(s, gamma_source)` | complex Vector | 2-port; mirror of gammain |
| `stabilityk(s)` | real Vector | 2-port; Rollett K |
| `[m1, m2] = stabilitymu(s)` | tuple of real Vectors | 2-port; single-number tests, unconditional stable iff µ1 > 1 |
| `gammams(s)` / `gammaml(s)` | complex Vectors | 2-port; simultaneous-conjugate-match terminations |
| `gainmax(s)` | real Vector, dB | 2-port; MAG when K > 1, MSG when K ≤ 1 |
| `stability_circles(s, "input"\|"output")` | tagged struct | 2-port; centres + radii vs freq, source or load plane |
| `gain_circles(s, gain_db)` | tagged struct | 2-port; loci of load Γ for a given operating-power gain |
| `smith_circle(centre, radius [, label])` | overlay | Draw one circle on the active Smith axes, clipped to \|Γ\| ≤ 1 (use to render the circles structs above) |

**Phase 6 — polish**

| Function | Returns | Notes |
|---|---|---|
| `interp_freq(s, freqs_new)` | sparameters struct | Linear interp onto a new freq grid; extrapolation rejected |
| `s2td(s, i, j)` / `s2td(s, i, j, "impulse"\|"step")` | tuple `[t, y]` | Time-domain (step default) via IFFT; uniform grid required |
| `s2smm(s)` / `smm2s(smm)` | sparameters struct, tag `"Smm"` / `"S"` | 4-port single-ended ↔ mixed-mode (d1, d2, c1, c2 order) |
| `has_noise(s)` | Bool | Network carries a Touchstone noise block |
| `noise_freqs(s)` | real Vector, Hz | Noise-block frequency grid |
| `nfmin(s)` | real Vector, dB | Minimum noise figure NFmin |
| `gamma_opt(s)` | complex Vector | Optimum source reflection |
| `rn(s)` | real Vector | Normalised noise resistance Rn/Z0 |

Touchstone v2 (`[Version] 2.0`) files parse when their layout is v1-compatible; `[Reference] <scalar>` overrides the `# R` header. Per-port `[Reference]` lists and `[Mixed-Mode-Order]` tables still rejected — use single-ended `.s4p` and call `s2smm` after loading instead.

Touchstone formats accepted: `RI` (real/imag), `MA` (mag/angle°), `DB` (dB/angle°). Frequency units: `Hz`, `kHz`, `MHz`, `GHz`. The `.sNp` extension is required so port count can be inferred.

---

## Integer Types

Tagged-width integers (`int8`…`int64`, `uint8`…`uint64`). Casts round half away
from zero and saturate by default; pass `"wrap"` for 2's-complement wraparound.

| Function | Description |
|---|---|
| `int8(x)` … `int64(x)` | Cast to a signed integer class (optional 2nd arg `"saturate"`/`"wrap"`) |
| `uint8(x)` … `uint64(x)` | Cast to an unsigned integer class (`uint64` covers the full 64-bit range) |
| `class(x)` | Type/class name, e.g. `"int32"`, `"double"` |
| `cast(x, "int32")` | Convert to a named class (any integer class or `"double"`) |
| `intmax(["int8"])` / `intmin(["int8"])` | Largest / smallest value of a class (default `int32`) |
| `isinteger(x)` | True for an integer-class value |
| `isa(x, "integer")` | Class or category test (`"numeric"`, `"integer"`, `"float"`, or a class name) |
| `double(x)` | Convert to double precision. A logical array becomes real 0/1 |
| `0xFF` `0b1010` `0o17` | Radix literals → smallest fitting unsigned class (`0xFF` → `uint8`) |

Semantics: same-class `int⊗int` stays integer (saturating/wrapping);
**different integer classes error** — cast one explicitly; **`int + double`
yields a `double`**. Integers flow through other builtins by widening to double
(`sqrt(int32(16))` → `4`).

## Fixed-Point Quantization

| Function | Description |
|---|---|
| `qfmt(word_bits, frac_bits)` | Create Q-format spec (default: floor rounding, saturate overflow) |
| `qfmt(w, f, round_mode, overflow_mode)` | Full spec; round: `"floor"` `"ceil"` `"zero"` `"round"` `"round_even"`; overflow: `"saturate"` `"wrap"` |
| `quantize(x, fmt)` | Quantize scalar/vector/matrix to Q-format grid |
| `qadd(a, b, fmt)` | Fixed-point element-wise add, result quantized to fmt |
| `qmul(a, b, fmt)` | Fixed-point element-wise multiply, result quantized to fmt |
| `qconv(x, h, fmt)` | Fixed-point FIR convolution, output quantized to fmt |
| `snr(x_ref, x_q)` | Signal-to-noise ratio in dB between reference and quantized signal |

---

## ML / Activation Functions

| Function | Description |
|---|---|
| `softmax(v)` | Softmax probability distribution on a vector (numerically stable) |
| `softmax(M)` / `softmax(M, dim)` | Per-row by default (`dim=2`, ML convention); `dim=1` for per-column. |
| `relu(v)` | Rectified linear unit: max(0, x), element-wise |
| `gelu(v)` | Gaussian error linear unit, element-wise |
| `gelu_grad(v)` | Derivative of `gelu`, element-wise (backpropagation) |
| `layernorm(v)` / `layernorm(v, eps)` | Layer normalization on a vector: (v − mean) / std |
| `layernorm(M)` / `layernorm(M, dim)` / `layernorm(M, dim, eps)` | Per-row by default (`dim=2`, ML convention); `dim=1` for per-column. |

---

## Structs

| Syntax / Function | Description |
|---|---|
| `s = struct("x", 1, "y", 2)` | Create struct from field-value pairs |
| `s.field` | Access a field |
| `s.field = val` | Set a field (auto-creates struct if s is undefined) |
| `isstruct(x)` | True if x is a struct |
| `fieldnames(s)` | Print all field names |
| `isfield(s, "name")` | True if struct has the named field |
| `rmfield(s, "name")` | Return new struct with named field removed |

---

## Tables

| Syntax / Function | Description |
|---|---|
| `T = table(a, b, ...)` | Columns share a row count. A bare variable names its column; an expression is `VarN` |
| `table(..., "VariableNames", {"x","y"})` | Rename every column. The option name is a string literal |
| `T.x` | Column as a vector, a string array, a scalar `true`/`false`, or a longer logical array |
| `T.x = v` | Replace or append one column. Length must equal `height(T)` |
| `T(rows, vars)` | Sub-table. Rows: `:`, indices, or a logical or 0/1 mask. Vars: the same, or names |
| `T{rows, var}` | Cells of exactly one variable (scalar, vector, string, or string array) |
| `T.Properties.VariableNames` | String array of column names. `Properties` is read-only |
| `height(T)` / `width(T)` | Row count / column count. Also `size(..., 1)` / `size(..., 2)` for a matrix or vector |
| `size(T)` | `[height, width]`. `ndims` is 2, `numel` is `height*width` |
| `head(T)` / `head(T, n)` / `tail(T, n)` | First or last rows (default 8), as a table |

A matrix is one numeric column per matrix column (`A` → `A1`, `A2`, …). A vector stays one column. A string array is one text column. A logical vector is one logical column; a wider logical matrix splits per column. A numeric 0/1 vector stays numeric. CSV: `readtable` / `writetable` (see Output & I/O). Not included: row names, `T(rows, vars) =`, multi-column `T{...}`, joins, `sortrows`.

---

## Sparse Vectors & Matrices

| Function | Description |
|---|---|
| `sparse(I, J, V, m, n)` | Build m×n sparse matrix from 1-based index/value vectors |
| `sparse(A)` | Convert dense matrix/vector to sparse (drops exact zeros only) |
| `sparsevec(I, V, n)` | Build sparse vector of length n from 1-based indices |
| `speye(n)` | n×n sparse identity matrix |
| `spzeros(m, n)` | m×n all-zero sparse matrix |
| `spdiags(V, D, m, n)` | Build sparse matrix from diagonals (D=0 main, >0 super, <0 sub) |
| `sprand(m, n, density)` | Random sparse matrix with ~density×m×n non-zeros, values in [0,1) |
| `spsolve(A, b [, mode] [, ordering])` | Solve A×x = b. `mode` is `"auto"` (default), `"cholesky"`, or `"lu"`. `ordering` is `"auto"` (default), `"identity"`/`"natural"`, `"amd"`, or `"nd"` (nested dissection). Auto tries Cholesky, then Cholesky after removing `pin_dirichlet` rows, then LU — the same path as sparse `A \ b`. Auto ordering (Cholesky and LU) picks nested dissection or natural by predicted fill. Returns an `n×1` column. |
| `R = chol(A)` / `chol(A, "lower")` / `[R, p] = chol(A)` / `[R, p, P] = chol(S [, "vector"] [, ordering])` | MATLAB `chol`: upper `R` with `R'*R = A` (sparse `A` → sparse `R`), or lower `L` with `L*L' = A`. Reads one triangle. `[R, p]` returns the failed pivot instead of erroring (sparse `R` is `(p−1)×n`). Sparse `[R, p, P]`: fill-reducing `P`, `R'*R = P'*S*P`; `"vector"`: `R'*R = S(q, q)` with a `1×n` row. `R \ b` is a triangular solve. Sparse `chol(S)` returned a handle before 0.3.88 |
| `dA = decomposition(A [, type] [, "lower"])` / `dA \ b` | MATLAB `decomposition`: factor once, solve many. `type` `"auto"` (default, what `\` uses), `"chol"`, `"lu"`, `"qr"` (dense). `dA.Type`, `dA.MatrixSize`. Real factor takes a complex `b`. Replaces the sparse `chol` handle |
| `lu(A [, ordering])` / `[L, U, P] = lu(A)` / `[L, U, p] = lu(A, "vector")` | Sparse `A` returns a factor handle for `solve`. Dense `A` returns `[L, U]` or `[L, U, P]`. `"vector"` makes the third output a 1×n row with `A(p, :) = L*U` |
| `pcg(A, b [, tol, maxit, M1, M2, x0])` / `[x, flag, relres, iter, resvec] = pcg(...)` | Preconditioned conjugate gradients for Hermitian positive definite `A` (matrix or handle `afun(x) = A*x`). Defaults `tol = 1e-6`, `maxit = min(n, 20)`; `[]` takes a default. `M1`, `M2` are matrices (`M = M1*M2`; triangular/diagonal ones are solved by substitution) or handles `mfun(r) = M\r`. `flag` 0 converged, 1 maxit, 2 preconditioner not finite, 3 stagnated, 4 breakdown. Returns `n×1`. Fewer than two outputs: prints the converged line (stdout) or a warning (stderr); asking for `flag` is silent |
| `ichol(A [, opts])` | Incomplete Cholesky of sparse SPD `A`: lower `L`, `L*L' ≈ A`, reads the lower triangle. `opts.type` `"nofill"` (IC(0), default) / `"ict"` with `opts.droptol`; `opts.michol` `"on"` keeps row sums; `opts.diagcomp` factors `A + α·diag(diag(A))`; `opts.shape` `"upper"` returns `R = L'`. Nonpositive pivot is an error |
| `solve(F, b)` | Back-solve `b` through a factor handle `F` from sparse `lu()` (or a `decomposition`). A sparse matrix (`chol`'s `R`) errors and names the replacements |
| `[V, D] = eigs(A, n [, which])` | Sparse partial eigensolver: n smallest (`"sm"` default) or largest (`"lm"`) eigenpairs. Hermitian → Lanczos, eigenvalues exactly real; general → Arnoldi. Smallest-magnitude of a real matrix uses shift-and-invert. |
| `[V, D] = eigs(A, B, n [, which])` | Generalized form `A x = λ B x` for B Hermitian positive-definite. |
| `laplacian_1d(n [, dx] [, bc])` | Tridiagonal sparse Laplacian; `bc` is `"dirichlet"` (default), `"neumann"`, or `"periodic"` |
| `laplacian_2d(nx, ny [, dx, dy] [, bc])` | 5-point sparse Laplacian; column-major ordering `k = (j-1)*ny + i`. `bc` selects boundary (default `"dirichlet"`) |
| `laplacian_3d(nx, ny, nz [, dx, dy, dz] [, bc])` | 7-point sparse Laplacian on a `Tensor3` grid; flat index `k = ((kk-1)*nx + (j-1))*ny + i` |
| `laplacian_eps_2d(eps_map [, dx, dy] [, bc])` | Variable-coefficient `∇·(ε∇)` with harmonic-mean half-cell coefficients; `eps_map` is `(ny, nx)` real or complex |
| `laplacian_eps_3d(eps_map [, dx, dy, dz] [, bc])` | 3-D `∇·(ε∇)`, 7-point, harmonic-mean faces; `eps_map` is a `(ny, nx, nz)` `Tensor3`, same ordering as `laplacian_3d` |
| `laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy] [, bc])` | 2-D frequency-domain SC-PML operator `(1/sx_e)∂x(1/sx_h)∂x + (1/sy_e)∂y(1/sy_h)∂y`, sparse complex, `laplacian_2d` ordering. `s_e` per cell, `s_h(j)` on the face between `j` and `j+1`. `"neumann"` is `rustlab_em`'s `fdfd_tmz_pml_2d` assembly; all stretches 1 gives `laplacian_2d` |
| `[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega [, order])` | Cell and face stretch `1 + jσ/(ωε0)` for a polynomial (default cubic) PML of `npml` cells at both ends of `n` cells |
| `[A, b] = pin_dirichlet(A, b, mask, values [, "scale", s])` | Pin Dirichlet values: pinned row k becomes `d_k` on the diagonal and `b(k) = d_k·value`; mask (column-major) or 1-based index vector. Default `d_k = \|A(k,k)\|` keeps the LU pivot (pinned values exact at small `h`); `"scale", 1` is the old identity row. A script that rewrites `b` on pinned rows after pinning needs `"scale", 1` (or `b(k) = A(k, k)·value`) |
| `ij2k(i, j, ny)` | Column-major grid → flat index (1-based); third arg is `ny`, not `nx`. For a size vector, use `sub2ind` / `ind2sub` |
| `k2ij(k, ny)` | `[i, j] = k2ij(k, ny)` — inverse of `ij2k` |
| `ijk2k(i, j, kk, ny, nx)` | 3-D version: `k = ((kk-1)*nx + (j-1))*ny + i` |
| `k2ijk(k, ny, nx)` | `[i, j, kk] = k2ijk(k, ny, nx)` — inverse of `ijk2k` |
| `full(S)` | Convert sparse to dense (identity for dense inputs) |
| `S(rows, cols)` | Sparse submatrix for every two-subscript selection except a scalar element (no densify, O(nnz)); `S(i, j)` is the element; `S(k, :)` / `S(:, k)` stay sparse (MATLAB). Use `full(...)` for a dense row/column |
| `nnz(S)` | Number of stored non-zero entries |
| `issparse(x)` | 1 if sparse, 0 otherwise |
| `nonzeros(S)` | Vector of non-zero values in storage order |
| `find(v)` / `find(M)` / `[I, V] = find(v)` / `[I, J] = find(M)` / `[I, J, V] = find(M)` / `find(S)` | Nargout-aware. Dense vector → 1-based indices; dense matrix or `Tensor3` → column-major linear indices (or `[I, J]` / `[I, J, V]` subscripts; on a `Tensor3`, `J` merges the trailing dims). Sparse: `[I, V]` (vec) or `[I, J, V]` (mat). |
| `S(i,j)` | Index read (returns 0 for absent entries) |
| `S(i,j) = val` | Index write (setting to 0 removes the entry) |
| `transpose(S)` | Non-conjugate transpose (stays sparse) |
| `S'` | Conjugate transpose (stays sparse) |

Native O(nnz) operations: `S+S`, `S-S`, `S*scalar`, `S/scalar`, `S*M` (SpMM), `S*v'` (SpMV via SpMM), `dot(sv,sv)`, `dot(sv,v)`, `transpose(S)`, `S'`.
Mixed sparse+dense pairs auto-promote to dense.

---

## Cell Arrays (String Arrays)

| Syntax / Function | Description |
|---|---|
| `{"a", "b", "c"}` | String array literal — all elements must be strings |
| `sa(i)` | 1-based indexing — returns a string |
| `sa(2:4)` | Slice indexing — returns a new string array |
| `length(sa)` / `numel(sa)` | Number of elements |
| `size(sa)` | `[1, n]` — row vector shape |
| `iscell(x)` | `true` if x is a string array, `false` otherwise |
| `bar(labels, y)` | Categorical bar chart with string array x-axis labels |

---

## Output & I/O

| Function | Description |
|---|---|
| `print(x, ...)` | Print to stdout, space-separated |
| `disp(x)` | Display a value (always appends newline) |
| `input(prompt)` / `input(prompt, "s")` | Read one line. `"s"` returns the text and does not execute it. The other form evaluates one pure expression. End of stdin exits 0. Refused in a notebook, in `notebook watch`, and inside `parmap` |
| `fgetl(stdin)` | One raw line, or the scalar `-1` at EOF. Never executed. Same notebook / `parmap` refusal as `input` |
| `ischar(x)` | True for a string. `ischar` of `fgetl`'s `-1` is false |
| `str2double(s)` | Parse real number from string / string array; invalid, empty, or complex → `NaN` (real-only v1) |
| `strsplit(s)` / `strsplit(s, delim)` | Split on whitespace or delimiter string / string array → `StringArray` |
| `strtrim(s)` | Strip leading/trailing Unicode whitespace (element-wise) |
| `lower(s)` / `upper(s)` | Case fold (element-wise) |
| `contains(s, pat)` / `startsWith` / `endsWith` | Substring / affix test → `bool` / logical; optional `"IgnoreCase", true` |
| `strfind(s, pat)` | 1-based start indices of all (overlapping) matches as a real row (`[]` if none) |
| `keyboard` | On a terminal, pause at `K>> `. `return` or `dbcont` resumes. `dbquit` aborts (exit 1). Errors when stdin is not a terminal |
| `dbcont` / `dbquit` | Resume or abort a `keyboard` session. Error outside a session, and when stdin is not a terminal |
| `fprintf(fmt, args...)` | Formatted print. Specifiers: `%d %i %u %o %x %X %f %e %E %g %G %c %s %%`. Flags: `- +` space `0 # ,` (`*` width, `.*` precision). Escapes: `\n \t \r \b \f \\`. One scalar or string per specifier. `Inf`/`-Inf`/`NaN`. |
| `sprintf(fmt, args...)` | Same as `fprintf` but returns a string instead of printing |
| `commas(x)` / `commas(x, prec)` | Format number with thousands separators; returns string |
| `save("file.npy", x)` | Save array to NumPy .npy format |
| `save("file.npz", "a", a, "b", b, ...)` | Save multiple named arrays to .npz |
| `save("file.csv", x)` | Save array to CSV (numeric only, no header) |
| `load("file.npy")` | Load .npy → value |
| `load("file.npz")` | Load all arrays from .npz into workspace |
| `load("file.npz", "name")` | Load one named array from .npz |
| `load("file.csv")` | Load CSV → scalar / vector / matrix (numeric, no header) |
| `readtable("file.csv")` | CSV with header → `table`. Options: `Delimiter`, `NumHeaderLines`, `VariableNamingRule` (`modify`/`preserve`). Missing → `NaN` |
| `writetable(T, "file.csv")` | Write table CSV with header (optional `Delimiter`) |
| `save("file.toml", s)` | Save struct to TOML |
| `load("file.toml")` | Load TOML → struct |
| `udpport(port)` | UDP receive socket; default bind `127.0.0.1` (all interfaces need explicit `Address`). Options: `Timeout`, `ByteOrder`, `LocalPort` |
| `read(u)` / `read(u, "binary"\|"string")` | One UDP datagram → vector (text floats / packed f64) or string; timeout → `[]` / `""` |
| `readline(u)` | One UDP datagram as a line (see `configureTerminator`) |
| `configureTerminator(u, "LF")` | Terminator for `readline` (`LF`/`CR`/`CR/LF`/custom) |
| `flush(u)` | Drain pending UDP input |
| `udpclose(u)` | Close socket (`clear u` also works) |
| `whos` | List workspace variables with type and size |
| `whos("file.npz")` | Inspect arrays stored in an NPZ file |
| `sleep(seconds)` | Pause execution for a non-negative duration in seconds (fractional OK) |
| `tic` | Start (or restart) the wall-clock stopwatch |
| `toc` | Elapsed seconds since the last `tic` (scalar; doesn't clear the stopwatch) |

---

## Plotting — Terminal (interactive, blocks until keypress)

| Function | Description |
|---|---|
| `plot(v)` / `plot(x, v)` | Line plot (sample-indexed or explicit x-axis) |
| `plot(x1, y1, x2, y2, ...)` | One series per pair. A line spec (`r`, `b--`, `ko`) may follow a pair. A dangling x is an error. `plot(y1, y2)` is one pair |
| `plot(v, "color", "r", "label", "name", "style", "dashed")` | Key-value options; colors: `r g b c m y k w` or full names |
| `stem(v)` / `stem(v, "title")` | Stem plot |
| `errorbar(y, e)` / `errorbar(x, y, e)` / `errorbar(x, y, neg, pos)` | Vertical error bars with caps; style/color like `plot()` |
| `bar(y)` / `bar(x, y)` / `bar(y, "title")` | Bar chart |
| `bar(labels, y)` / `bar(labels, y, "title")` | Categorical bar chart (labels is a string array) |
| `bar(M)` / `bar(x, M)` / `bar(x, M, "title")` | Grouped bar chart (each column = group) |
| `scatter(x, y)` / `scatter(x, y, "title")` | Scatter plot |
| `hline(y)` / `hline(y, color, label)` | Horizontal reference line (dashed); `yline()` alias |
| `plotdb(Hz)` / `plotdb(Hz, "title")` | dB frequency response (Hz from `freqz` or `spectrum`) |
| `imagesc(M)` / `imagesc(M, cmap)` | Matrix heatmap; colormaps: `"viridis"` `"jet"` `"hot"` `"gray"` |
| `heatmap(M)` / `heatmap(M, "title")` / `heatmap(xlabels, ylabels, M [, "title" [, cmap]])` | Heatmap with categorical axis labels; row 0 at top; xlabels/ylabels are string arrays |
| `image(M)` / `image(M, cmap)` / `image(R, G, B)` | Raw pixel display, values clamped 0..255, no normalisation; RGB form takes three real matrices |
| `surf(Z)` / `surf(X, Y, Z)` / `surf(X, Y, Z, cmap)` | 3D surface; interactive rotate/zoom in viewer (Home / `R` resets the camera), Plotly 3D in HTML |
| `contour(Z)` / `contour(X, Y, Z [, n|levels [, "color"]])` | Line contours; honours `hold on` for overlay on `imagesc`. Terminal: not rendered. |
| `contourf(Z)` / `contourf(X, Y, Z [, n|levels])` | Filled contours; HTML uses Plotly polygon fill, SVG uses per-cell band approximation |
| `quiver(X, Y, U, V [, scale | "normalized" | "title" | "c"])` / `quiver(U, V)` | 2-D vector-field arrows; 95th-percentile auto-scale with per-arrow clamp (outliers cannot blank the plot); `"normalized"` = unit-length arrows; decimate via stride indexing. NaN cells skipped. Overlays on `imagesc` / `contour` under `hold on` (heatmap shares the quiver's world axes on every backend, including HTML). Terminal: not rendered. |
| `streamplot(X, Y, U, V [, density | seeds | "title" | "c"])` | RK4 streamlines from a default 10×10 seed grid or an explicit Nx2 seeds matrix; midpoint arrowhead per line. Same overlay/backend behaviour as `quiver`. |
| `loglog(x, y [, opts])` | Log-log axes (x, y > 0). Data is not replaced by log10; ticks are decades. `xlim`/`ylim` are in those units |
| `semilogx(x, y [, opts])` | Logarithmic x, linear y (x > 0). Real data, decade ticks. `xlim`/`ylim` are in data units |
| `semilogy(x, y [, opts])` | Linear x, logarithmic y (y > 0). Real data, decade ticks. `xlim`/`ylim` are in data units |
| `polar(theta, r [, opts])` | Polar plot via Cartesian pre-transform `(r·cos θ, r·sin θ)` |

---

## Plotting — File Output (PNG, SVG, or HTML by extension)

Any interactive plot can be saved to a file by calling `savefig(path)` immediately after:

| Pattern | Description |
|---|---|
| `plot(v, "title"); savefig("file.svg")` | Line plot → file |
| `stem(v, "title"); savefig("file.svg")` | Stem plot → file |
| `bar(y, "title"); savefig("file.svg")` | Bar chart → file |
| `scatter(x, y, "title"); savefig("file.svg")` | Scatter plot → file |
| `plotdb(Hz, "title"); savefig("file.svg")` | dB response → file |
| `histogram(v); savefig("file.svg")` | Histogram → file |
| `imagesc(M); savefig("file.svg")` | Heatmap → file |
| `surf(X, Y, Z); savefig("file.html")` | 3D surface → interactive Plotly (or SVG/PNG wireframe) |
| `savefig("file.html")` | Export current figure to interactive HTML (Plotly, sibling `assets/plotly.min.js`) |

Supported extensions: `.svg`, `.png`, `.html`.

---

## Animation (multi-frame Plotly HTML)

Capture a sequence of figure snapshots inside a loop, then flush them as an HTML file with a Plotly play/pause control and per-frame slider. Plotly loads from a sibling `assets/plotly.min.js`.

| Function | Description |
|---|---|
| `frame()` | Snapshot the current figure into the animation buffer; clears trace data so the next iteration starts clean. Subplot layout, titles, axis labels, and limits survive. |
| `saveanim(path)` / `saveanim(path, fps)` | Flush the buffer to disk. Path extension picks the format: `.html` / `.htm` → self-contained Plotly animation with play/pause + slider; `.gif` → animated GIF (per-frame NeuQuant palette, GitHub-renderable). `fps` defaults to 10. Errors if the buffer is empty or the extension is unsupported. Buffer is cleared on success; calling `figure()` also clears it. |

```rustlab
figure()
[X, Y] = meshgrid(linspace(-2, 2, 40), linspace(-2, 2, 40));
for k = 1:8
  c = -1 + 2 * (k - 1) / 7;
  imagesc(exp(-((X - c).^2 + Y.^2)), "viridis");
  title(sprintf("frame %d", k))
  frame()
end
saveanim("wave.html", 30)        % interactive Plotly; drains the buffer
```

`saveanim` drains the buffer, so a second file (for example `wave.gif`) needs the loop captured again. `step` is the controls step response, not a frame source.

MP4 / animated SVG / APNG export is not supported in this release — other path extensions return a clear error.

---

## Figure Controls (apply to the next `plot`/`stem`/… call)

| Function | Description |
|---|---|
| `fig = figure()` | Create new figure, return numeric handle |
| `fig = figure("file.html")` | Create new figure in HTML output mode |
| `figure(N)` | Switch to figure N (creates if it doesn't exist) |
| `hold on` / `hold off` | Overlay series on current subplot (also `hold("on")`) |
| `grid on` / `grid off` | Show / hide grid lines (also `grid("on")`) |
| `viewer` / `viewer on` / `viewer on <name>` / `viewer off` | Bare `viewer` = status (connection state + current figure routing); `on`/`off` route plots to/from external rustlab-viewer. In the viewer window: scroll = zoom, drag = pan, per-subplot **Home** button / `Home` key / double-click on a 2D plot = reset view (script `xlim`/`ylim` if set, else fit data). 3D: left-drag orbits through the poles, Ctrl/Cmd+drag rolls, double-click toggles fullscreen. `F11` toggles fullscreen. **Expand** (or double-click a panel title) isolates one subplot; **Fill window** expands one of several figures; `Esc` restores both. The window starts near 75% of the screen, is resizable, and has a maximize button. A line longer than 8192 samples is sent as a min/max envelope (peaks kept; zoom shows that envelope). When the estimated reduction, encode, and send is about 1 s or more, or the extra memory is at least an eighth of available memory, rustlab warns once on stderr that the time and extra memory are estimates, before it starts. The estimate starts from fixed rates and then follows measured scan, encode, and transfer time. Transfer is per viewer connection, so a remote link's round trip counts on the next warning. With the initial rates a 1e8-point line estimates about 0.4 s and stays quiet; about 2.5×10^8 samples estimates 1.0 s and warns. Over the 32 MiB frame cap a bar, heatmap, or surface is not sent, and that figure is drawn in the terminal while the viewer stays connected. Notebook renders stay quiet. Ctrl+C during a long viewer plot prints `plot aborted`, drops a half-written frame, and the next plot reconnects (local or remote); that send is not used to update the time estimate. Ctrl+C outside a plot is unchanged. If the viewer process dies, rustlab says the connection was lost and stays on the terminal until `viewer on`. Requires `viewer` feature. |
| Remote viewer (viewer-feature builds; `make install`) | `rustlab remote <host>` runs rustlab on another machine with plots in your local viewer (SSH forward of the viewer socket; `RUSTLAB_VIEWER_SOCK` is the hook). See docs/remote-viewer.md |
| `title("text")` | Set subplot title |
| `xlabel("text")` | Set x-axis label |
| `ylabel("text")` | Set y-axis label |
| `xlim([lo, hi])` | Fix x-axis range |
| `ylim([lo, hi])` | Fix y-axis range |
| `axis("equal")` / `axis("auto")` / `axis([xmin, xmax, ymin, ymax])` | Lock 1:1 aspect (string) or set both limits (numeric). Required for nyquist plots and any chart where shape matters. |
| `set_default_axis("xy")` / `set_default_axis("ij")` | Process-wide default for new subplots. `"xy"` puts row 0 at the bottom; `"ij"` (the default) puts row 0 at the top |
| `subplot(rows, cols, idx)` | Switch to panel idx (1-based, left-to-right then top-to-bottom) |
| `legend("s1", "s2", ...)` | Label series in order added |

---

## Streaming DSP

| Function | Description |
|---|---|
| `state_init(n)` | Allocate overlap-save history buffer of length n (use `length(h)-1`) |
| `filter_stream(frame, h, state)` | Filter frame through FIR h; returns Tuple `[y, state]` |

## Audio I/O

Raw f32 LE stdin/stdout PCM. Use bridge programs (sox, arecord/aplay) to connect hardware.

| Function | Description |
|---|---|
| `audio_in(sr, frame)` | Create AudioIn descriptor (sample_rate, frame_size) |
| `audio_out(sr, frame)` | Create AudioOut descriptor (sample_rate, frame_size) |
| `audio_read(src)` | Read one frame from stdin; exits cleanly on EOF. Shares stdin with `input` / `fgetl` — use one reader |
| `audio_write(dst, y)` | Write one frame (real parts) to stdout; flushes after each frame |

---

## Live Plotting

Persistent terminal plots for real-time data (oscilloscopes, spectrum monitors, animations).

| Function | Description |
|---|---|
| `figure_live(rows, cols)` | Open persistent live terminal figure; errors if not a tty |
| `plot_update(fig, panel, y)` | Replace panel data (1-based); no immediate redraw |
| `plot_update(fig, panel, x, y)` | Same with explicit x-axis |
| `plot_labels(fig, panel, title, xlabel, ylabel)` | Set title and axis labels on a live panel |
| `plot_limits(fig, panel, xlim, ylim)` | Set fixed axis limits on a live panel |
| `figure_draw(fig)` | Flush all panels in one atomic refresh |
| `figure_close(fig)` | Restore terminal; also fires automatically on exit |
| `mag2db(X)` | 20·log10(|X|), floored at −200 dB; for spectrum dB display |

---

## Common Patterns

**2D grid:**
```r
x = linspace(-10.0, 10.0, N)
[X, Z] = meshgrid(x, x)
r_mat = sqrt(X .^ 2 + Z .^ 2)
```

**Build a vector in a loop:**
```r
for i = 1:n
  v(i) = some_fn(i)
end
```

**Trapezoidal integral with custom spacing:**
```r
norm = trapz(x, prob)
```

**FIR filter (windowed sinc):**
```r
h = fir_lowpass(63, 1000.0, 44100.0, "hann")
y = convolve(x, h)
```

**Auto-designed Kaiser lowpass:**
```r
h = fir_lowpass_kaiser(1000.0, 200.0, 60.0, 44100.0)
```

**Parks-McClellan equiripple lowpass:**
```r
h = firpm(63, [0, 0.2, 0.3, 1.0], [1, 1, 0, 0])
```

**Frequency response plot:**
```r
H = freqz(h, 512, 44100.0)
plotdb(H, "Lowpass response")
```

**Fixed-point quantization:**
```r
fmt = qfmt(16, 15, "round_even", "saturate")
xq  = quantize(x, fmt)
hq  = quantize(h, fmt)
yq  = qconv(xq, hq, fmt)
db  = snr(y_ref, yq)
```

**Transfer function and step response:**
```r
sys = tf([1], [1, 2, 1])
step(sys)
```

**State-space LQR design:**
```r
A = [0, 1; -1, -0.5]
B = [0; 1]
Q = eye(2)
R = [1]
K = lqr(A, B, Q, R)
```

**Multi-panel figure:**
```r
figure()
subplot(2, 1, 1)
  title("Signal")
  plot(x, "Signal")
subplot(2, 1, 2)
  title("Spectrum")
  plotdb(freqz(h, 512, sr), "Response")
```

**Save and reload workspace:**
```r
save("data.npz", "x", x, "y", y)
load("data.npz")
```

**Real-time FIR streaming (stdin → stdout):**
```r
sr    = 44100.0
FRAME = 256
h     = firpm(64, [0.0, 0.2, 0.3, 1.0], [1.0, 1.0, 0.0, 0.0])
state = state_init(length(h) - 1)
src   = audio_in(sr, FRAME)
dst   = audio_out(sr, FRAME)
while true
  frame = audio_read(src)
  [y, state] = filter_stream(frame, h, state)
  audio_write(dst, y)
end
```
Run as: `sox -d ... | rustlab run filter.rlab | sox ... -d` (see `examples/audio/`)
