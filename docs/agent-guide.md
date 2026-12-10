# rustlab — AI Agent Usage Guide

This guide teaches an AI agent (or any new power user) how to **use** rustlab effectively: run code, discover capabilities, write correct `.rlab` scripts, produce plots and files, and author notebooks. It is the recommended starting point when you are pointed at this project and asked to *do something with rustlab*.

> Working **on** the rustlab codebase itself (Rust crates, builtins, tests)? Read [`AGENTS.md`](../AGENTS.md) instead. This guide is about using the tool, not modifying it.

**Reading order for an agent:**

1. This file — execution model, semantics, pitfalls, workflows.
2. [`docs/quickref.md`](quickref.md) — the canonical capability index. If a function is not listed there, it is not implemented.
3. [`docs/functions.md`](functions.md) — full signatures and per-function examples (consult on demand).
4. [`docs/notebooks.md`](notebooks.md) — complete notebook authoring and rendering reference.
5. [`docs/coding-guidelines.md`](coding-guidelines.md) — human-first style for `.rlab` scripts and notebooks. The worked `.rlab` before-and-after examples are [Script style for agents](#script-style-for-agents) below.
6. [`docs/examples.md`](examples.md) + [`examples/`](../examples/) + [`gallery/`](../gallery/) — 88 runnable scripts and 40 rendered notebooks to copy patterns from.

---

## 1. What rustlab is

rustlab is a Rust-native toolkit for matrix algebra and digital signal processing with:

- A scripting language (`.rlab` files) — 1-based indexing, complex-by-default numerics, `:` ranges, element-wise `.`-operators.
- An interactive REPL (`rustlab` with no arguments).
- Direct CLI subcommands (`filter`, `convolve`, `window`, `plot`, `docs`, `cache`, `info`).
- A notebook renderer (`rustlab-notebook`) that executes ` ```rustlab ` fenced blocks inside Markdown and renders HTML / Markdown / LaTeX / PDF / JSON with inline plots.
- A standalone plot viewer (`rustlab-viewer`, egui-based).

Toolboxes: elementary math, linear algebra (dense + sparse), statistics, FFT/spectral analysis (Welch, STFT, CWT), FIR/IIR filter design (windowed-sinc, Kaiser, Parks-McClellan), fixed-point quantization, control systems, RF S-parameters with Smith charts, ML activations, vector calculus / PDE helpers, streaming DSP and audio I/O, terminal + file + live plotting, and animation export.

---

## 2. Executing code — the three entry points

### 2.1 Run a script

```sh
rustlab run script.rlab                # execute a .rlab file
rustlab run script.rlab --plot none    # suppress TUI plots (recommended for agents/CI)
rustlab run script.rlab --profile      # print per-function timing report (inclusive + self) to stderr
rustlab run --profile=ops script.rlab  # also time operators and indexing ([+], [.*], [index], ...)
```

Facts an agent must know (all verified against the current binary):

- **A failing script exits 1.** Lex errors, parse errors, and runtime errors halt the script and the process exits 1, with or without `--profile`. Without `--profile` the diagnostic is a stderr line `error: ...` (runtime: `error: line N: ...`). `--profile` reports the same failure through the process error and also exits 1. A successful script exits 0. Three signals are clean exits (code 0, no error line): `audio_read` hitting EOF, `input` hitting EOF, and an interrupt (Ctrl-C or `q` on a live figure). `fgetl` at EOF returns `-1` and the script keeps running. `dbquit` inside `keyboard` exits 1. A missing file exits nonzero before the script runs. Every run also prints a `rustlab … — interpreting …` banner on stderr; that banner is not a failure.
- **Plots do not block in non-TTY runs.** The interactive TUI pager is skipped automatically when stdout is not a terminal, and `--plot none` suppresses it explicitly. `savefig()` still writes files in both cases. An agent piping output can safely run scripts containing `plot(...)`.
- **Relative paths in `savefig`, `save`, and `load` resolve against the script's directory**, not the process working directory.
- A bare expression or assignment without `;` echoes its value to stdout; a trailing `;` suppresses the echo.

### 2.2 REPL

`rustlab` with no arguments starts the REPL. Inside it: `help` lists builtins by category, `help <name>` shows detail, `whos` lists variables, `run file.rlab` executes a script into the current scope, `clear` resets. An unclosed `while`, `if`, `for`, or `switch` continues at `.. ` until `end`. A printed top-level expression is also stored in `ans`. `run` with no path jail uses the script's directory as the working directory for that run and restores the previous directory afterwards.

`input(prompt, "s")` and `fgetl(stdin)` read a line as text and do not execute it. `input(prompt)` evaluates one pure expression. End of stdin on `input` is a clean exit. Notebooks, `notebook watch`, and `parmap` refuse these reads. `keyboard` pauses at `K>> ` only when stdin is a terminal.

History is `~/.rustlab_history`, mode 0600. `[repl] history = false` or `RUSTLAB_NO_HISTORY=1` skips load and save. The REPL is for humans; agents should prefer `rustlab run` on a temp file so output is reproducible.

Optional user-global defaults live in `~/.rustlabrc` or `$XDG_CONFIG_HOME/rustlab/config.toml` (TOML, not a startup script). A missing file is fine. Agents running scripts should pass `--plot none` so an rc `[viewer] auto_connect` cannot open a viewer. See [`docs/rustlabrc.example.toml`](rustlabrc.example.toml) and `help rustlabrc`.

### 2.3 Notebooks

`rustlab-notebook render note.md` executes every ` ```rustlab ` block in a Markdown file and emits HTML (default), `-f markdown` (GitHub-friendly with SVG plots), `-f latex`, `-f pdf`, or `-f json`. See §7.

---

## 3. Discovering capabilities

The authoritative, machine-readable source is the binary itself:

```sh
rustlab docs                  # all 401 builtins grouped by toolbox
rustlab docs eig              # full detail for one builtin (signature + example)
rustlab docs dsp              # one toolbox
rustlab docs --search welch   # substring match over names and briefs
rustlab docs --json           # complete JSON index — best single call for an agent
```

Toolbox names are `language`, `math`, `linalg`, `stats`, `sparse`, `dsp`, `spectral`, `controls`, `rf`, `pde`, `plot`, `audio`. There is no `Plotting` toolbox. A builtin name wins over a toolbox spelled the same way, so `rustlab docs plot` and `rustlab docs sparse` show those functions; `rustlab docs Plot` lists the plot toolbox.

`rustlab docs --json` returns an array of 401 `{name, toolbox, subcategory, brief, detail}` objects. The `detail` field contains the signature and a usage example. Parse this once and you know the entire callable surface.

`rustlab --help` lists this binary's subcommands only. Notebooks, themes, and rendering are `rustlab-notebook --help` (detail for a render is `rustlab-notebook render --help`).

In source form, [`docs/quickref.md`](quickref.md) is the canonical capability index, kept in sync with the registered builtins by project policy. **If a function is not in quickref.md, do not generate code that calls it.**

---

## 4. The language in 21 rules

These rules cover ~95% of what you need to write correct `.rlab` code. Full grammar: `docs/functions.md` § Language.

1. **Every number is complex to the script.** `j` and `i` are the imaginary unit: `z = 3.0 + j*4.0`. Element-wise ops, `*`, and the outer product on purely real inputs return exactly-real results (`[1 Inf] * 2` is `[2 Inf]`). Arrays of real numbers are stored as real numbers (8 bytes each), which is invisible to a script; `RUSTLAB_COMPLEX_STORAGE=1` stores every array as complex, for comparing results when something looks wrong. `real(v)`, `imag(v)`, `conj(v)`, `abs(v)`, `angle(v)` decompose complex values.
2. **Indexing is 1-based, with `end` for the last element:** `v(1)`, `v(end)`, `v(2:4)`, `M(i, j)`, `M(i, :)`, `M(:, j)`. Slices return new values.
3. **Single-index matrix access is column-major linear:** `M(k)` is the k-th element of `M(:)`, which is an `N×1` column (as is `reshape(x, N, 1)`, `M(rows, k)`, and a slice of a column; `M(k, :)` and a slice of a row vector stay rows), so `L * V(:)` needs no transpose; it round-trips with `find(M)`. `reshape` also walks column-major. `[I, J] = ind2sub(size(M), k)` and `k = sub2ind(size(M), I, J)` are that same index (rows first, rank at most 3). One `ind2sub` output is the linear index. An index outside the array is an error. A one-element `sub2ind` subscript is repeated; two non-scalar arrays must be the same size.
4. **Ranges:** `1:5`, `0:0.5:2`, `10:-1:1` (`start:stop` or `start:step:stop`).
5. **Literals:** `[1, 2, 3]` row, `[1; 2; 3]` column, `[a, b; c, d]` matrix. `[A, B]` / `[A; B]` concatenate. `{"a", "b"}` is a string array. `1_000_000` underscores are allowed in numbers.
6. **`*` is matrix multiply; `^` on a square matrix is matrix power (MATLAB `mpower`); `.*`, `./`, `.\`, `.^` are element-wise.** `A^2` is `A*A`, not each entry squared — use `A.^2` for that. `A .\ B` is `B ./ A`. Mixing `^` / `.^` is a common generated-code bug (fixed from the old element-wise `A^k` in 0.3.111).
7. **`'` is conjugate transpose; `.'` is plain transpose.**
8. **Statements ending in `;` are silent; without `;` they print.** Comments are `#` or `%`. `...` continues a statement onto the next line.
9. **Control flow:** `for k = 1:n ... end`, `while cond ... end`, `if / elseif / else / end`, `switch / case / otherwise / end`. **There is no `break` and no `continue`** — design the exit condition into the loop header (`while` with a flag variable if needed).
10. **Functions:** `function [a, b] = name(args) ... end` (multi-output), `return` for early exit. Callers destructure with `[p, q] = name(x)`; a bare `v = name(x)` takes the first output only.
11. **Lambdas and handles:** `f = @(x) x.^2` snapshots the free variables of the body at creation (a later write to one of those names does not change the lambda; a name the body does not mention is not copied; a referenced matrix is shared, not copied; a later write to either side copies it first). `feval` of a name that is not a string literal snapshots the whole workspace. `@sin` is the builtin or user function, never a variable of the same name; `@f` while `f` holds a lambda copies that lambda. `feval("name", args)` calls by string name; `arrayfun(f, v)` maps; `parmap(f, xs)` maps in parallel (no plotting, `savefig`, or `seed` inside; `save` / `load` / `run` still obey the caller's path jail); `parsum(f, xs)` (or `parmap(f, xs, "sum")`) sums the results in a fixed pairwise order without packing them.
12. **Multi-output builtins use the same destructuring:** `[V, D] = eig(A)`, `[m, idx] = max(v)`, `[Pxx, f] = pwelch(x, fs)`, `[I, J, V] = find(M)`. There is **no `~` placeholder** to skip an output — bind it to a dummy variable, or use a single-output alternative (`argmax(v)` instead of the index from `max`).
13. **Indexed assignment grows vectors automatically:** `v(i) = val` extends `v` as needed. Matrix region writes `M(rows, cols) = mat` require exact shape match.
14. **Structs:** `s.field = val` auto-creates the struct; `struct("x", 1, "y", 2)` constructs directly; `fieldnames`, `isfield`, `rmfield` introspect.
15. **Logical arrays:** `true` / `false` are scalar bools. An array comparison (`==`, `!=`, `<`, `>`, `<=`, `>=`) is a logical array, not numeric 0/1. `islogical` is true for both; `class` is `"bool"` or `"logical"`. `logical(x)` converts (exact 0 is false, `NaN` is true, nonzero imag errors). `true(m, n)` / `false(m, n)` build an array when the names are not shadowed. `!` is element-wise not. `and` / `or` / `xor` are element-wise. `&&` / `||` stay scalar and short-circuit. `A(mask)` indexes where the mask is true (the mask length matches, except a one-element logical: `true` selects the first element and `false` selects nothing). `L(k)` stays a 1×1 logical. `double(mask)` or `mask + 0` is the 0/1 double. `sum(mask)` counts trues. `!=` is not-equal; `~=` is not a token. There is no `&` or `|` token.
16. **Compound assignment:** `+=`, `-=`, `*=`, `/=`.
17. **Constants always in scope:** `pi`, `e`, `Inf`, `NaN`, `i`, `j`.
18. **`run file.rlab`** (bare statement, no quotes needed) executes another script and merges its variables/functions into the current scope — the script equivalent of an include.
19. **Tensor3** is the rank-3 type: build with `zeros3(m, n, p)` / `reshape(v, m, n, p)` / `cat(3, A, B)`; slice with `T(:, :, k)` (m×n), `T(i, :, :)` (`1×n×p`), or `T(:, j, :)` (`m×1×p`), matching MATLAB (trailing singletons drop; leading/middle ones stay). Use `squeeze(T(i, :, :))` for the `n×p` matrix. `T(:)`, `T(k)`, and `T(mask)` are linear, column-major. See the shape table in `docs/functions.md` § Indexing and assignment. No broadcasting between Matrix and Tensor3, and no `*` between two Tensor3s — use `.*`.
20. **Sparse matrices** come from `sparse(I, J, V, m, n)`, `speye`, `spdiags`, `laplacian_1d/2d/3d`; solve with `A \ b` (same as `spsolve(A, b)`: Cholesky when symmetric positive definite, also after removing `pin_dirichlet` rows, else LU, with an automatic fill-reducing ordering) — the result is an `n×1` column, so don't transpose it — or factor once with `dA = decomposition(A)` then `dA \ b` many times (works for `pin_dirichlet` systems too). `R = chol(A)` returns MATLAB's sparse factor (`R' * R = A`; `[R, p, P] = chol(A)` adds a fill-reducing `P`), not a handle — `solve(chol(A), b)` is an error since 0.3.88; `chol` reads only the upper triangle, so use `\` or `decomposition` for `pin_dirichlet` systems. Sparse times sparse stays sparse. Two-subscript indexing stays sparse (`S(k, :)`, `S(:, k)`, blocks) except a scalar element `S(i, j)`; use `full(...)` when a dense row/column is required. For a large SPD system where `tol`-accurate is enough, `[x, flag, relres, iter] = pcg(A, b, tol, maxit, L, L')` with `L = ichol(A)` is iterative (41³ Poisson: 0.16 s vs 5.4 s for `\`); request `flag` so it prints nothing, and check it. Mixed sparse+dense arithmetic promotes to dense.
21. **Tables** are named columns with one shared row count: `T = table(x, name)`. A bare variable names its column; `"VariableNames", {"a","b"}` renames them (the option is a string literal). A matrix splits into one numeric column per matrix column; a vector stays one column; a string array is one text column; a logical vector stays one logical column (a numeric 0/1 vector stays numeric). `T.x` reads a column, `T.x = v` replaces or appends one (the length must match), `T(rows, vars)` is a sub-table, `T{rows, var}` returns one column's cells, and `T.Properties.VariableNames` lists the names. `height`, `width`, `size`, `head`, `tail`. There is no `T(rows, vars) =`, no row names, and no joins.

A minimal end-to-end script:

```rustlab
sr = 44100.0;
t  = (0:1/sr:0.05);                       # 50 ms time axis
x  = sin(2*pi*440*t) + 0.5*sin(2*pi*1000*t);

h  = fir_lowpass_kaiser(600.0, 100.0, 60.0, sr);   # auto-designed Kaiser lowpass
y  = convolve(x, h);

H  = freqz(h, 512, sr);
plotdb(H, "Kaiser lowpass response"); savefig("response.svg")
fprintf("designed %d taps\n", length(h))
```

---

## Script style for agents

The human-facing page for this style, including a short notebook half, is [Coding guidelines](coding-guidelines.md). The six practices below are the worked `.rlab` examples.

Write the array operation. Reach for a `for` loop only when sample `k` has to read a value the previous iteration wrote, or when the step has to take the next values from a seeded stream in order. The six patterns, with the checks that keep them honest, are in [`examples/language/vectorized_style.rlab`](../examples/language/vectorized_style.rlab). The seeded-stream case is [`examples/language/seeded_random_loop.rlab`](../examples/language/seeded_random_loop.rlab).

### 1. Prefer array ops and indexing over nested `for` loops

`.*`, `./`, `.^`, `+`, `-`, and a colon slice already walk the array. A scalar broadcasts, so `2 * x` and `2 .* x` both multiply element by element.

```rustlab
# bad
n = length(x);
for k = 1:n
  y(k) = x(k)^2 + 2*x(k);
end
```

```rustlab
# good
y = x .^ 2 + 2 .* x;
block = M(2:end, 1:3);          # rows 2..end, columns 1..3
scaled = block .* [10, 100, 1000];
```

### 2. Prefer lambdas with `arrayfun` / `parmap` for per-element work

If `sin`, `exp`, and `.*` already describe the math, call them on the whole array. If the body is a scalar calculation per element, pass a lambda to `arrayfun`, or to `parmap` when the array is long enough that the workers earn their keep. A `parmap` lambda cannot plot, `fprintf`, `savefig`, or call `seed`.

```rustlab
# bad
for k = 1:length(t)
  y(k) = sin(t(k)) * exp(-t(k));
end
```

```rustlab
# good — the math is already element-wise
f = @(u) sin(u) .* exp(-u);
y = f(t);

# good — one scalar result per element
y = arrayfun(@(u) u^2 + 1/u, t);
y = parmap(@(u) u^2 + 1/u, t);
```

### 3. Prefer logical / fancy indexing over scanning

A comparison is a logical array, and that array is a subscript. `find` returns the 1-based positions when the indices themselves are what you need. `double(mask)` is the numeric 0/1 form.

```rustlab
# bad
n = 0;
for k = 1:length(v)
  if v(k) > 0
    n = n + 1;
    kept(n) = v(k);
  end
end
```

```rustlab
# good
pos = v(v > 0);
idx = find(v > 0);
picked = v(idx);
```

### 4. Prefer reduction builtins over hand-rolled accumulators

`sum`, `mean`, `cumsum`, `diff`, `min`, `max`, `all`, `any`, and `trapz` are the reduction. On a matrix, `sum(M)` is one sum per column; `sum(sum(M))` is the total.

```rustlab
# bad
s = 0;
for k = 1:length(x)
  s = s + x(k);
end
```

```rustlab
# good
s = sum(x);
m = mean(x);
c = cumsum(x);
d = diff(x);
lo = min(x);
hi = max(x);
ok = all(x > 0);
hit = any(x == 0);
area = trapz(t, x);
```

### 5. Keep a loop only when the step is inherently sequential

An animation frame that carries state, an IIR or other recursive filter, and an iterative solver each need the previous value. Leave the loop in place and say why in a one-line comment. There is no `break` and no `continue`; put a stop test in the `while` header.

```rustlab
# bad — the feedback term is gone, so this is a different filter
y = (1 - a) .* x;
```

```rustlab
# good
y(1) = x(1);
# y(k) depends on y(k-1), so this recurrence stays a loop.
for k = 2:length(x)
  y(k) = a * y(k - 1) + (1 - a) * x(k);
end
```

A seeded generator is the same kind of step. Each trial has to draw the next `rand()` values in order. One `rand(...)` array sliced by component changes that order, and `parmap` reseeds each worker, so the sample moves. Leave the loop, keep the array arithmetic inside it, and name the reason in one line. [`examples/language/seeded_random_loop.rlab`](../examples/language/seeded_random_loop.rlab) is that case.

### 6. Name intermediate arrays instead of deep nested index expressions

A subscript stacked on a subscript is hard to check, and it evaluates the slice twice. Name the slice, then the next operation.

```rustlab
# bad
s = sum(sum(A(2:end-1, 2:end-1) .* A(2:end-1, 2:end-1)));
```

```rustlab
# good
inner = A(2:end-1, 2:end-1);
sq = inner .* inner;
s = sum(sum(sq));
```

---

## 5. Pitfalls that bite generated code

Ordered roughly by how often they matter:

| Pitfall | Correct handling |
|---|---|
| A lex, parse, or runtime failure exits 1 (including `--profile`) | Read stderr for the diagnostic; without `--profile` it is a line starting with `error:` |
| No `break`/`continue` in loops | Restructure with a flag in the `while` condition or bounded `for` |
| No `~` placeholder in destructuring (`[~, i] = ...` is a lex error) | Bind unwanted outputs to a dummy variable, or use `argmin`/`argmax` |
| `*` vs `.*` on same-shaped matrices | `*` is matrix product; use `.*` for element-wise |
| `A \ b` treats a vector as a column | One solution is `n×1`. An explicit one-row matrix stays a row. A triangular square uses a triangular solve. A Hermitian positive-definite square uses Cholesky. Any other square uses LU, including a zero pivot. Rectangular `A` uses QR and a basic solution. A scalar left side divides element-wise. `/` between two matrices, and a scalar numerator (`2 / M`), is right division. A scalar denominator (`M / 2`) stays element-wise. `A .\ B` is `B ./ A` |
| `'` conjugates | On complex data use `.'` if you only want a transpose |
| `fft(v)` is length-preserving (`length(fft(v)) == length(v)`) | Build axes with `fftfreq(length(X), sr)` — always correct; use `fft(v, n)` when you want explicit zero-padding or truncation |
| `min`/`max`/`sort` on complex data compare by magnitude (real part for `sort`/`median`) | Take `abs()`/`real()` explicitly if you mean it |
| All-NaN input to `min`/`max`/`argmin`/`argmax` is an error, not NaN | Filter NaNs first |
| `length(M)` is `max(size(M))`, not the element count | Use `numel(M)` for total elements |
| `b = butterworth_lowpass(...)` is only the numerator | Use `[b, a] = butterworth_lowpass(...)` (or the highpass) and `filter(b, a, x)` or `filtfilt(b, a, x)`. A one-output call is not a usable IIR |
| `contour`, `quiver`, `streamplot` are not rendered in the terminal TUI | Always pair with `savefig("file.svg")` (or `.html`) to see them |
| `loglog`/`semilogx`/`semilogy` require strictly positive data on the log axes | Clamp or shift data first |
| `savefig`/`save`/`load` paths are script-relative | Generate output paths relative to the script, or use absolute paths. Inside a notebook every path is jailed to the notebook directory (collection root in directory mode) — an absolute path outside it fails with `path escapes notebook directory`; widen with `rustlab-notebook … --jail-root <DIR>`, or once per project with `jail_root = "."` under `[notebook]` in a `rustlab.toml` (relative, must stay inside that file's directory; the flag overrides it) |
| Figure state is global and stateful (`figure`, `subplot`, `hold on`) | Call `figure()` (or `clf`) before building a new multi-panel plot; `frame()`/`saveanim` for animations |
| `parmap` lambdas skip the denylist | No plotting, `fprintf`, `savefig` / `saveanim`, or `seed` / `rng` inside the lambda. `save`, `load`, `run`, `whos`, `sparameters`, and cache file paths still go through the caller's path jail |
| String arrays `{"a","b"}` only hold strings | There is no general cell-array type |
| `mod(v, m)` needs a real scalar `m`; `sign` of complex is `z/|z|` | Stay real where the math expects real |
| Live plotting (`figure_live`) and the TUI pager require a real TTY | In headless contexts use `savefig`/`saveanim` instead |

---

## 6. Producing output

### Plots to files

Call any plotting function, then `savefig(path)` — the extension picks the backend:

```rustlab
plot(x, y, "title");      savefig("out.svg")    # static SVG
imagesc(M, "viridis");    savefig("out.png")    # static PNG
surf(X, Y, Z);            savefig("out.html")   # interactive Plotly
```

Multi-panel: `figure(); subplot(2,1,1); plot(...); subplot(2,1,2); plotdb(...); savefig("both.svg")`. Styling: `title`, `xlabel`, `ylabel`, `xlim`, `ylim`, `legend`, `grid on`, `hold on` (overlay), `axis("equal")`.

### Animations

```rustlab
figure()
for k = 1:60
  imagesc(state_at(k), "viridis"); title(sprintf("frame %d", k))
  frame()                          # snapshot current figure
end
saveanim("wave.gif", 30)           # .gif or .html (Plotly with play/slider)
```

### Data files

`save("x.npy", x)` / `save("d.npz", "a", a, "b", b)` / `save("x.csv", x)` / `save("s.toml", st)` and the matching `load(...)`. `whos("d.npz")` inspects an archive. NPY/NPZ round-trip with NumPy, including complex and rank-3 arrays.

### Formatted text

`fprintf("fmt", args...)` / `sprintf(...)` with `%d %i %u %o %x %X %f %e %E %g %G %c %s`, flags `- +` space `0 # ,`, and `*` width / `.*` precision; `print(...)` and `disp(x)` for quick output; `commas(x)` for thousands separators. Non-finite values print as `Inf`, `-Inf`, and `NaN`. A vector is an error (no array recycling). A negative zero displays as `0` (`x = -0`, `disp`, `print`, matrices, complex parts, plot ticks) but keeps its sign in `%g` / `%f` / `%e` (`sprintf("%g", -0)` is `-0`, as in MATLAB); write `x + 0` to clear it. See [Negative zero](functions.md#negative-zero).

---

## 7. Notebooks — executable Markdown

A rustlab notebook is a plain `.md` file. Code in ` ```rustlab ` fences executes top-to-bottom with shared state; everything else is normal Markdown (KaTeX math, Mermaid diagrams, GFM callouts like `> [!NOTE]` all render).

```sh
rustlab-notebook render note.md                 # → note.html (self-contained, Plotly + KaTeX)
rustlab-notebook render note.md --no-toc --no-comments --index /notebooks/ Notebooks
rustlab-notebook render note.md -f markdown -o out.md   # GitHub-friendly .md + plots/<stem>/*.svg
rustlab-notebook render dir/                    # render every .md + index.html
rustlab-notebook render dir/ -o site/ --no-toc --no-file-browser   # one centred column, prev/next kept ([notebook] file_browser = false in rustlab.toml)
rustlab-notebook watch note.md                  # live-reload server at http://127.0.0.1:8042
rustlab-notebook watch intro.md ch2/b.md run.rlab   # several files: /n/intro, /n/ch2/b, /n/run.rlab; each jailed to its own folder
rustlab-notebook watch 'course/**/*.md' 'labs/*.rlab'   # quoted patterns: sorted .md/.rlab matches in place; no match exits 2
rustlab-notebook watch note.md --git-diff      # enable git comparison (off by default)
rustlab-notebook watch note.md --git-diff --diff main   # compare each page with main by default
rustlab-notebook check note.md                  # lint (exit 2 errors / 1 warnings / 0 clean)
rustlab-notebook clean note.md                  # strip generated header and output sentinels (in place)
rustlab-notebook strip note.md --in-place       # unwrap ==highlights== and delete %%comments%%
rustlab-notebook render note.md --theme-file course.toml --theme-contrast=error   # custom theme; exit 1 on a contrast failure
rustlab-notebook theme check course             # validate a theme file; exit 1 on a failing contrast pair
```

Themes: `-t NAME` takes a builtin (`mocha` default, `macchiato`, `frappe`, `latte`) or a theme file `NAME.toml` from `<project>/themes/` (next to `rustlab.toml`) or `~/.config/rustlab/themes/`. Precedence: `--theme` / `--theme-file` > frontmatter `theme:` (a name, never a path) > `rustlab.toml` `[notebook] theme` > `~/.rustlabrc` > `mocha`. `render --strict` is about cell errors only; contrast uses `--theme-contrast=error`. LaTeX and PDF always print Latte.

Site chrome (HTML only): `rustlab.toml` `[site]` sets `brand = { label, href }`, `nav = [{ label, href }]`, `footer = "text"` (`""` removes it), and `stylesheets = [URL]`; text is escaped and hrefs must be `http(s)`, relative, `?`, or `#` (`javascript:` is refused, exit 2). `render` / `watch` also take `--header-html FILE` and `--footer-html FILE` (trusted HTML, path-jailed) and `--stylesheet URL` (repeatable, replaces the toml list). See `docs/notebooks.md` § Site chrome.

Authoring features an agent should use (full reference: [`docs/notebooks.md`](notebooks.md)):

- **Template interpolation in prose:** `${expr}` evaluates against the notebook environment; `${expr:%.3f}` formats; `\${...}` escapes.
- **Directives** as HTML comments immediately before a fence (stackable): `<!-- hide -->` (run but hide source), `<!-- details: Title -->` (collapsible output), `<!-- grid: 2 -->` (plot grid). Also `<!-- exercise -->` / `<!-- solution -->` for teaching material.
- **TOML and YAML fences:** ` ```toml `, ` ```yaml `, and ` ```yml ` are display-only (nothing in them runs). HTML, `notebook watch`, LaTeX, and PDF highlight comments, keys, strings, numbers, booleans, dates, tables, anchors, list dashes, and block scalars with the same token colors as a rustlab cell. A fence with no language tag stays plain text. Other tags (`javascript`, `sh`) are unchanged.
- **Embeds:** `![[_setup.md]]` transcludes another file; its rustlab blocks execute in the host's evaluator (shared-variable setup across lessons). `[[Other Notebook]]` wikilinks cross-reference; directory renders get navigation automatically.
- **Interactive widgets:** a ` ```rustlab-widget ` fence with TOML body (`name`, `type = "slider"|"number"|"option"`, bounds/choices, `default`, and on a slider `run = "live"` or `"release"`) plus `val = widget("name")` in code. Fences immediately above a rustlab cell render as that cell's control panel; a heading or paragraph in between keeps a full-width bar with a `drives: Figure N` link. A widget change outlines the plots from that render only: the page sends a request id, and a file save or a preempted render does not flash. `notebook watch` is interactive. Batch HTML shows the same controls disabled at the declared default. Markdown, LaTeX, and PDF show label = value.
- **Git diff in `notebook watch`:** off unless `watch --git-diff` or `[notebook] git_diff = true`. The toolbar is `⋯` and **Source**. The `⋯` menu holds **Comments** and **Show changes**. **Show changes** is disabled until git is on. On, **Compare** offers presets with change counts: uncommitted changes (`?changes=uncommitted`, working copy vs `HEAD`), this branch vs main (`?changes=branch`, working copy vs the merge base), last commit (`?changes=last`), and other (`?changes=custom&base=<ref>&compare=<ref>`; no `compare` means the working copy). Old `?diff=<ref>` (before) / `?base=<ref>` (after) links still resolve. A status chip names what is shown. Changes are gutter bars (green added, blue modified, red removed); prose is compared per heading or paragraph; removed text collapses to one line; changed words are marked inside a modified paragraph, heading or list (whole math/code/link tokens; under half kept shows removed + added); a changed code cell shows its source once, as the diff, with changed tokens underlined. **View → Source** (`?view=source`) shows a unified `.md` diff with line numbers, word marks and hunks named by heading; a notebook too large for the rendered diff opens there. Working copy vs a ref keeps live outputs. Two refs show the `compare` side's text and do not run it. `[` / `]` step through changes, and the menu lists them. `GET /git/refs` lists branches, tags and commits; `GET /git/changes` the per-preset counts. Ignored files are not additions. CRLF-only differences are not edits. A file missing on one side is a notice. No new POST. Git is plumbing-only (now including `git-merge-base`) and refuses a repo that fails the ownership check. See `docs/notebooks.md`, `docs/security.md`, and `dev/plans/notebook_git_diff_ux.md`.
- **Frontmatter:** `title:` and `order:` control the directory index.
- **Caching for slow cells:** put `cache enable` in an early block — pure user functions get a persistent SQLite-backed result cache (`.rustlab/cache.db`) that survives re-renders. Notebooks create the file only when the host opts in (`rustlab-notebook render --cache` / `watch --cache`, or `[cache] enabled = true`). In an interactive `rustlab repl`, typing `cache enable` at the prompt is itself an opt-in (piped stdin is not). Scripts and `run file.rlab` still need `--cache` or the rc key. `--no-cache` forces it off. The default leaves notebooks/scripts uncached and does not touch `.rustlab/`. Functions that call `rand`, plotting, or I/O are excluded automatically.

Verification loop for notebook authoring: edit → `rustlab-notebook render note.md -f html` (a failed cell keeps the red error body, paints its left rule in the error color, opens its source, and adds a top-bar `1 error` / `N errors` chip that jumps to `#rl-error-1`; stderr still lists the block errors) → `rustlab-notebook check note.md`. Markdown (`-f markdown`) writes that failure as a `> [!CAUTION]` callout plus `<!-- rustlab:error cell=N -->` in the output region, not back into the authoring source.

The [`gallery/`](../gallery/) directory holds 40 rendered example notebooks (committed Markdown output, browsable on GitHub) — the best source of real authoring patterns. Their sources live in `examples/notebooks/`. `_setup.md` is a partial, not a standalone page.

---

## 8. Toolbox map — where to look for what

All function names below are in `docs/quickref.md` with one-line descriptions; full signatures in `docs/functions.md`; live detail via `rustlab docs <name>`.

| Task | Key functions | Example scripts |
|---|---|---|
| Elementary math | `exp sqrt abs log sin cos atan2 floor round mod real imag conj angle` | `examples/math/` |
| Arrays & grids | `linspace zeros ones eye rand randn seed reshape repmat meshgrid size numel ind2sub sub2ind` | `examples/language/`, `examples/linalg/ind2sub.rlab` |
| Linear algebra | `inv det rank trace eig svd expm linsolve roots dot cross kron norm` | `examples/linalg/` |
| Sparse | `sparse speye spdiags spsolve chol decomposition lu solve pcg ichol eigs laplacian_1d/2d/3d full nnz find` | `examples/sparse/`, `examples/pde/` |
| Statistics | `sum mean median std min max argmax sort cumsum trapz hist all any` | `examples/stats/` |
| FFT & spectral | `fft ifft fftshift fftfreq spectrum pwelch stft spectrogram cwt waterfall` + `*_stream` variants | `examples/spectral/` |
| FIR/IIR filters | `fir_lowpass/_highpass/_bandpass` (+`_kaiser`), `fir_notch firpm firpmq freqz filter filtfilt convolve upfirdn window` | `examples/dsp/` |
| Fixed-point | `qfmt quantize qadd qmul qconv snr` | `examples/dsp/fixed_point.rlab` |
| Control systems | `tf ss pole zero bode nyquist step margin rlocus lqr dlqr care dare place lyap gram ctrb obsv rk4 freqresp` | `examples/controls/` |
| RF / S-parameters | `sparameters sij s2z/s2y/s2t/s2abcd cascade deembed newref smith rfplot vswr stabilityk gainmax` | `examples/rf/` |
| ML activations | `softmax relu gelu layernorm` | `examples/math/` |
| Vector calculus / PDE | `gradient divergence curl` (+ `*3` 3-D forms), `rect_mask disk_mask polygon_mask ij2k k2ij` | `examples/pde/` |
| Plotting | `plot stem bar scatter imagesc heatmap surf contour contourf quiver streamplot polar loglog semilogx/y plotdb smith savefig` | `examples/plot/` |
| Live / streaming | `figure_live plot_update figure_draw state_init filter_stream audio_in/out audio_read/write` | `examples/audio/` |
| I/O | `save load whos fprintf sprintf` (NPY/NPZ/CSV/TOML/Touchstone) | `examples/language/save_load.rlab` |

---

## 9. Recommended agent workflow

When asked to produce rustlab code:

1. **Check the capability index first** (`docs/quickref.md` or `rustlab docs --json`). Never invent function names.
2. **Write the script** to a `.rlab` file, ending file outputs with `savefig`/`save` rather than interactive plots. Follow [Coding guidelines](coding-guidelines.md) and [Script style for agents](#script-style-for-agents): array ops, `arrayfun` / `parmap`, masks, reductions, a loop only when the step is sequential, and named intermediates.
3. **Run it:** `rustlab run script.rlab --plot none`, capturing stderr.
4. **A nonzero exit code means the script failed.** Without `--profile`, stderr also has a line starting with `error:`. Fix and re-run.
5. **Verify artifacts** (the SVG/CSV/NPZ files you expected) exist and are non-trivial in size.
6. For notebooks: `rustlab-notebook render note.md` then `rustlab-notebook check note.md`.
7. To mimic existing style, copy patterns from the closest script in `examples/` or notebook in `gallery/` — they are all maintained and runnable (`cargo test -p rustlab-cli` executes the example suite in CI).
