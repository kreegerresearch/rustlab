# System Identification Toolbox (design)

**Status:** proposal / design only — **no implementation**. Awaiting Michael's
go before any phase starts.
**Branch for this doc:** `cursor/system-identification-plan-62c4`
**Goal of this file:** plan how rustlab replicates the **basic-level** algorithms
of MATLAB's System Identification Toolbox, building toward a **surrogate-modeling
pipeline** (excite a high-fidelity model or plant → fit a cheap linear model →
validate → hand off to control design).
**Surveyed against:** rustlab `main` at 0.3.126 (post [#215](https://github.com/kreegerresearch/rustlab/pull/215)); MathWorks System Identification docs (R2026b pages for `iddata`, `idinput`, estimation commands, `arx`, `n4sid`, `compare`, residual analysis, order selection, reduced-order / surrogate modeling). The 0.3.126 string builtins do not change the feasibility map below: `impulse`, `detrend`, and the SysID estimators are still absent.

This file does **not** authorize implementation. Explicit approval is required
before Phase 1 code lands (Workflow Rule 1).

---

## 1. Goals and non-goals

### Goals

1. **MATLAB-shaped basic SysID.** Provide the core, basic-level command surface
   users expect from MathWorks System Identification: data objects and prep,
   nonparametric estimates, parametric linear models (ARX → OE/ARMAX/BJ via PEM),
   transfer-function and low-order process fits, subspace state-space, order
   selection, and validation (`compare` / `resid` / `predict` vs `sim`).
2. **Surrogate pipeline.** Given a complicated model (an `.rlab` ODE / simulation
   function, or measured I/O from a real plant), excite it with PRBS / chirp /
   multisine (`idinput`-class signals), fit low-order models, validate on held-out
   data, and convert to `tf` / `ss` for Bode / step / LQR-style design already in
   rustlab (or in the sibling controls project).
3. **Match MATLAB behavior** for names, signatures, and numeric meaning unless a
   major measured performance cost forces a documented divergence (repo rule).
4. **Layer wisely.** Put heavy linear algebra and iterative estimators where they
   belong (core builtins or a thin Rust module); keep orchestration, plotting
   recipes, and the surrogate workflow as `.rlab` examples / a library layer.
5. **Teachable.** Every phase ships with a short `.rlab` example and a notebook
   idea that stays under the ~20 s CI notebook budget.

### Non-goals (v1 and near-term)

- Full MATLAB System Identification Toolbox parity (GUI apps, every option set,
  every MIMO corner case, every grey-box / PDE / DAE estimator).
- **Nonlinear** black-box models as a first deliverable: `nlarx`, Hammerstein–Wiener
  (`nlhw`), neural state-space — documented as **later** (see §2.8).
- MathWorks **Reduced Order Modeler** app / Simulink ROM workflows, Deep Learning
  LSTM/Neural-ODE surrogates, and Statistics Toolbox GP regressors — **out of
  scope**; pointed at only as end-goal context (§2.8).
- Bit-identical reproduction of every MATLAB floating-point path (different RNG,
  different PEM line search). Prefer matching documented examples within stated
  tolerances; escalate bit-compat only where teaching or regression requires it.
- Owning advanced **control design** that may live in `kreegerresearch/rustlab_ctrl`
  (see §3 layering). rustlab keeps identification + conversion to `tf`/`ss` and
  the analysis already on `main` (`bode`, `step`, `lqr`, …).
- New crate dependencies without Michael's approval (Rule 10). Prefer hand-rolled
  pure Rust / existing builtins.
- Editing `STATUS.md` / `AGENTS.md` from this docs PR (owned by another docs PR).

---

## 2. Toolbox coverage summary

Source: MathWorks System Identification Toolbox reference and getting-started
pages (model estimation commands, `iddata`, `idinput`, nonparametric impulse /
frequency response, polynomial / TF / process / state-space estimators, order
selection, validation, ROM overview).

### 2.1 Data objects and preprocessing

| Piece | MATLAB role (basic) |
|-------|---------------------|
| `iddata(y, u, Ts)` | Time-domain I/O container: sample time, input/output names, optional `TimeUnit`, multi-experiment; also frequency-domain forms |
| `idfrd` / frequency data | Frequency-response data object (later than time-domain `iddata` for rustlab v1) |
| `detrend` / `retrend` | Remove (or restore) constant offsets / linear trends before estimation |
| `idfilt` | Band-limit or filter I/O consistently |
| `idresamp` | Decimate / interpolate while updating `Ts` |
| `misdata` | Fill missing samples (defer) |
| `idinput` | Experiment design: `'rbs'`, `'rgs'`, `'prbs'`, `'sine'` (multisine), band and amplitude range |

### 2.2 Nonparametric estimation

| Piece | Role |
|-------|------|
| `impulseest` | High-order FIR / correlation-style impulse response → often stored as `idtf`; basis for empirical step response via `step(m)` |
| `cra` | Classical correlation analysis (time-domain impulse estimate); older alternative to `impulseest` |
| `etfe` | Empirical transfer function / periodogram |
| `spa` | Spectral analysis FRF with fixed frequency resolution |
| `spafdr` | Same idea with frequency-dependent resolution |
| Step from impulse | `step(impulseest(...))` — nonparametric step response |

### 2.3 Parametric linear models

| Piece | Structure / method |
|-------|-------------------|
| `arx` / `iv4` | \(A(q)y = B(q)u + e\); least squares / instrumental variables (linear in parameters) |
| `armax` | \(A(q)y = B(q)u + C(q)e\) |
| `oe` | \(y = B(q)/F(q)\,u + e\) (output-error) |
| `bj` | Box–Jenkins: \(y = B/F\,u + C/D\,e\) |
| `polyest` | General polynomial estimator covering the above |
| `pem` | Prediction-error method; iterative search (Gauss–Newton / Levenberg–Marquardt), focus / regularization options; also used for grey-box after structure is built |
| `tfest` | Continuous- or discrete-time transfer function (num/den orders); discrete TF closely related to OE |
| `ssest` / `n4sid` | State-space: PEM refinement (`ssest`) and subspace (`n4sid`) |
| `procest` | Low-order process models (e.g. P1D: gain + one pole + delay) |

### 2.4 Order selection

| Piece | Role |
|-------|------|
| `struc` | Grid of `[na nb nk]` candidates |
| `arxstruc` | Fit each ARX structure on estimation data; loss on validation data |
| `selstruc` | Pick by AIC / FPE / MDL / minimum loss (`'AIC'`, `'FPE'`, `'MDL'`, `0`) |

### 2.5 Validation

| Piece | Role |
|-------|------|
| `compare` | Simulate (or k-step predict) model(s) vs measured output; **NRMSE fit %** |
| `resid` | Residual whiteness (autocorrelation) and input–residual cross-correlation with confidence bounds |
| `predict` vs `sim` | k-step-ahead prediction vs noise-free simulation |
| Uncertainty | Parameter covariance / confidence on impulse/step/bode (basic coverage; full `getcov` polish later) |

### 2.6 Conversion and control hand-off

| Piece | Role |
|-------|------|
| `idtf` / `idss` / `idpoly` | Identification model objects (MATLAB). rustlab can start with tagged structs + conversion helpers |
| → `tf` / `ss` | Hand off to existing controls builtins |
| `bode` / `step` / `impulse` | Analyze identified models (rustlab already has `bode` and `step` on `tf`/`ss`; `impulse` is a gap) |
| `c2d` / `d2c` | Already on `main` for `tf`/`ss` and raw matrices |

### 2.7 Nonlinear and ROM / surrogate (pointer only)

| Piece | Treatment in this plan |
|-------|------------------------|
| `nlarx` / `idnlarx` | **Later** — nonlinear ARX with flexible regressors / output maps |
| `nlhw` / Hammerstein–Wiener | **Later** — static nonlinearities around a linear block |
| Neural state-space / grey-box nonlinear | **Out of scope** near-term |
| MATLAB Reduced Order Modeling / Surrogate (GP-NLARX examples, ROM app) | **End-goal context** — rustlab's Phase 6 surrogate pipeline is the *linear* data-driven analogue: excite → identify → validate → control. Nonlinear / ML ROMs deferred |

---

## 3. Feasibility map (vs rustlab today)

Legend: **exists** · **easy** (thin wrapper / short `.rlab` on current builtins) ·
**moderate** (new builtins or non-trivial algorithms, no new crate) ·
**infra** (new value type / substantial new solver surface / dependency decision).

| Toolbox piece | Feasibility | Notes (current rustlab) |
|---------------|-------------|-------------------------|
| `iddata` time-domain (Ts, names) | **moderate** / light **infra** | No SysID type today. Pattern: tagged `Value::Struct` with `__kind__ = "iddata"` (same idea as `sparameters`). Frequency-domain / `idfrd` later |
| `detrend` | **easy** | `mean`, `polyfit` / `polyval`, `diff` exist |
| Resample / `idresamp` | **easy**–**moderate** | `interp1` exists; decimate+`filter` anti-alias is easy; keep `Ts` metadata on `iddata` |
| `idfilt` | **easy** | `filter` / `filtfilt` / Butterworth / FIR already present |
| `idinput` RBS/RGS/PRBS/sine | **easy**–**moderate** | `rand` / `randn` / `randi` / `seed` / `rng` exist (ChaCha12 `StdRng`, default seed 0 as of 0.3.125). PRBS LFSR is hand-rollable. **Bit-identical MATLAB PRBS needs MT19937 — open, unapproved** |
| `cra` / correlation impulse | **easy** | `xcorr` / `xcov` exist |
| `impulseest` | **moderate** | High-order FIR via QR/`\` / optional ridge; regularized kernels (TC etc.) are moderate extras |
| Empirical step from impulse | **easy** once impulse FIR exists | Cumulative sum / existing `step` after conversion to `tf` |
| `etfe` / `spa` / `spafdr` | **moderate** | `fft`, `pwelch`, windows, `freqz` exist; FRF + coherence packaging is new |
| `arx` (LS) | **easy**–**moderate** | Regressor matrix + `\` / `qr` / `lsqnonlin` not required for plain ARX |
| `iv4` | **moderate** | Instrument construction + second LS |
| `oe` / `armax` / `bj` / `polyest` / `pem` | **moderate**–**infra** | `lsqnonlin` already has Levenberg–Marquardt and trust-region-reflective. Need prediction-error residuals, filters, and option surface (`Focus`, regularization). Analytical GN gradients optional (finite-diff works first) |
| `tfest` discrete | **moderate** | Align with OE + `idtf`/`tf` conversion |
| `tfest` continuous | **moderate**–**infra** | Continuous parameterization + sensitivity / IVP; `ode45`/`c2d` help but estimator is new |
| `procest` (P1D etc.) | **moderate** | Low-dimensional nonlinear LS on `lsqnonlin` |
| `n4sid` | **moderate**–**infra** | New subspace algorithm (Hankel, RQ/SVD oblique projections). Building blocks `svd`/`qr` exist |
| `ssest` | **moderate** | Often `n4sid` init + PEM refinement |
| `struc` / `arxstruc` / `selstruc` | **easy** | Loops over `arx` + AIC/FPE/BIC formulas; `parmap` can parallelize the grid |
| AIC / FPE / BIC | **easy** | Closed-form from loss + parameter count |
| `compare` (NRMSE %) | **easy**–**moderate** | Needs `sim` (or k-step) of identified model; plotting is existing `plot` |
| `resid` + confidence bounds | **moderate** | `xcorr` + statistical bounds; plot helpers |
| `predict` (k-step) vs `sim` | **moderate** | Discrete simulation/prediction for `idpoly`/`idss`; not the Kalman `kf_predict` |
| Model covariance basics | **moderate** | Hessian / LS covariance; display later |
| `idpoly`/`idtf`/`idss` → `tf`/`ss` | **easy**–**moderate** | Coefficient / matrix extraction into existing controls types |
| `bode` / `step` of identified models | **exists** after conversion | `bode`, `step` on `tf`/`ss` today |
| `impulse` (controls) | **easy** gap | Not registered today; needed for SysID demos; belongs with controls builtins |
| `c2d` / `d2c` | **exists** | On `tf`/`ss` and matrices |
| ODE plant for surrogates | **exists** | `ode45` / `ode23` / `rk4` / `odeset` |
| Notebooks / examples | **exists** | Gallery + `rustlab-notebook`; budget ~20 s |
| Function cache | **exists** | Useful for expensive `arxstruc` / PEM grids in notebooks |
| `parmap` | **exists** | Parallel order grids / Monte Carlo validation |
| `nlarx` / `nlhw` | **later** / **infra** | Needs nonlinear regressor framework; not Phase 1–5 |
| MATLAB ROM / GP surrogate tooling | **out of scope** | Pointer only |

### Layering recommendation

| Layer | Owns | Justification |
|-------|------|---------------|
| **rustlab core** (Rust builtins) | Numerically heavy or widely reused estimators: `arx` LS core, `impulseest` kernel, `n4sid` projections, PEM residual evaluation if profiling shows `.rlab` loops are too slow; `iddata` constructor / field validation if a tagged struct is not enough; `impulse` for controls parity | Matches how controls / sparse / DSP landed: algorithms in Rust, MATLAB names as builtins, tests in `rustlab-script` |
| **`.rlab` toolbox / library** | Orchestration: `struc`/`arxstruc`/`selstruc` loops, `compare`/`resid` plotting recipes, `idinput` composition, surrogate pipeline scripts under `examples/sysid/` (or similar), thin wrappers that call core estimators | Fast to iterate; teaches the workflow; avoids bloating the binary with plot-only helpers |
| **`rustlab_ctrl` (sibling)** | Control-**design** beyond what rustlab already ships (advanced synthesis, curriculum-specific controllers). Identification stays in rustlab; hand-off is `tf`/`ss` (and docs that say “design in rustlab or rustlab_ctrl”) | Keeps SysID reusable without pulling controller product decisions into every estimate |

Default bias: **implement estimators as builtins** once the algorithm is non-trivial (ARX+ is already borderline; PEM and `n4sid` are clearly core). **Keep the surrogate demo and order-selection UX in `.rlab`** until a function is reused enough to promote.

---

## 4. Proposed `.rlab` API sketches (MATLAB-aligned)

Signatures below are the v1 target. Prefer MATLAB names and argument order.
Option structs can start as name-value pairs (rustlab already uses that style
elsewhere) rather than full `arxOptions` objects.

### 4.1 Data

```
z  = iddata(y, u, Ts)                    % columns = channels; Ts in seconds
z  = iddata(y, u, Ts, "InputName", {"u1"}, "OutputName", {"y1"})
zd = detrend(z)                          % remove means (default)
zd = detrend(z, 1)                       % remove linear trend (MATLAB-style)
zf = idfilt(z, [w1 w2])                  % band-pass convenience → filter/filtfilt
zr = idresamp(z, R)                      % resample factor; updates Ts
```

Internal representation (proposed): tagged struct

```
z.__kind__ = "iddata"
z.OutputData, z.InputData, z.Ts, z.InputName, z.OutputName, z.Domain  % "Time"
```

### 4.2 Excitation

```
u = idinput(N)                           % RBS, ±1
u = idinput([N, Nu], "prbs")
u = idinput([Period, Nu, NumPeriod], "prbs", Band, Range)
u = idinput(N, "sine", Band, Range)
u = idinput(N, "rgs")
```

### 4.3 Nonparametric

```
g  = impulseest(z)                       % default order heuristic
g  = impulseest(z, N)
gi = cra(z)                              % correlation analysis
G  = etfe(z)
G  = spa(z)                              % → FRF struct or idfrd-like tagged struct
step(g)                                  % after impulse → tf/ss or dedicated path
```

### 4.4 Parametric

```
m = arx(z, [na nb nk])
m = iv4(z, [na nb nk])
m = armax(z, [na nb nc nk])
m = oe(z, [nb nf nk])
m = bj(z, [nb nc nd nf nk])
m = polyest(z, [na nb nc nd nf nk])
m = tfest(z, np)                         % continuous poles (v1 subset)
m = tfest(z, np, nz, "Ts", Ts)           % discrete
m = procest(z, "P1D")
m = n4sid(z, nx)
m = n4sid(z, nx1:nx2)                    % order range → choice heuristic
m = ssest(z, nx)
```

Model display should eventually report fit %, FPE, and polynomial / SS matrices
in a MATLAB-recognizable way. v1 may return tagged structs:

```
m.__kind__ = "idpoly" | "idtf" | "idss"
% idpoly: A,B,C,D,F, Ts, NoiseVariance, Report
```

### 4.5 Order selection

```
NN = struc(na_range, nb_range, nk_range)
V  = arxstruc(ze, zv, NN)
nn = selstruc(V, "AIC")                  % also "FPE", "MDL", 0
```

### 4.6 Validation and simulation

```
compare(zv, m)
compare(zv, m1, m2, m3)
[yhat, fit] = compare(zv, m)
resid(zv, m)
yp = predict(m, z, k)                    % k-step ahead
ys = sim(m, u)                           % noise-free simulation (iddata or matrix u)
```

### 4.7 Conversion / controls

```
G  = tf(m)                               % idpoly/idtf → tf
sys = ss(m)                              % idss / converted form
bode(G); step(G); impulse(G)             % impulse = small controls add
sysd = c2d(G, Ts); Gc = d2c(sysd, Ts)
```

---

## 5. Phased implementation plan

Do not start a phase without an explicit yes. After each phase: tests green,
docs/help/CHANGELOG/version bump per observable behavior (Rules 2–3, 12),
notebooks under budget.

**Current phase:** none (design only).

### Phase 1 — Data + ARX LS + impulseest + compare/resid

**Status:** not started

**Deliver:**

- `iddata` (time-domain SISO first; MISO if cheap), `detrend`, basic plot of `iddata`
- `arx` via least squares (QR / `\`)
- `impulseest` (FIR LS; optional simple regularization)
- `sim` for `idpoly`/FIR models (noise-free)
- `compare` with NRMSE fit %
- `resid` autocorrelation + u–e cross-correlation (confidence bounds v1 OK if approximate but documented)

**Example / notebook ideas:**

- `examples/sysid/arx_siso.rlab` — known ARX plant + noise → recover coefficients
- Notebook: “From I/O data to ARX” — detrend, `impulseest` vs `arx`, `compare` / `resid` (keep synthetic and short)

### Phase 2 — Excitation, cra/spa/etfe, IV4, order selection

**Status:** not started

**Deliver:**

- `idinput` (`rbs`, `prbs`, `rgs`, `sine` subset)
- `cra`, `etfe`, `spa` ( `spafdr` optional follow-on)
- `iv4`
- `struc` / `arxstruc` / `selstruc` (AIC/FPE/MDL); optional `parmap` over the grid

**Example / notebook ideas:**

- PRBS excitation of a second-order plant; nonparametric FRF vs parametric ARX
- Order selection walkthrough with AIC vs validation loss

### Phase 3 — PEM family: OE, ARMAX, BJ, polyest

**Status:** not started

**Deliver:**

- Prediction-error residuals for OE / ARMAX / BJ
- Iterative search via existing `lsqnonlin` (LM first; document Focus=`prediction` vs `simulation`)
- `polyest` as the general entry point
- Thin `pem` for refining an initial `idpoly`

**Example / notebook ideas:**

- Compare ARX vs OE vs ARMAX on the same data (MATLAB “comparison of methods” style)
- Residual diagnostics showing when a noise model is needed

### Phase 4 — tfest + procest + conversion polish

**Status:** not started

**Deliver:**

- Discrete `tfest` (OE route) and continuous `tfest` subset (low order)
- `procest` for `P1D` / `P2D` style structures
- Robust `tf` / `ss` conversion; `impulse` builtin if still missing
- Basic parameter variance / confidence on `compare` or impulse plots (lightweight)

**Example / notebook ideas:**

- Continuous plant identified with `tfest`, validated, `c2d` for digital control prep
- Process-model fit to a sluggish thermal / tank ODE

### Phase 5 — Subspace: n4sid + ssest

**Status:** not started

**Deliver:**

- `n4sid` (SISO → SIMO/MISO as follow-on)
- `ssest` with subspace initialization + optional PEM polish
- Order range heuristics / singular-value inspection helpers

**Example / notebook ideas:**

- State-space identification vs polynomial models on the same validation set
- Hand-off: `ss(m)` → `lqr` / `dlqr` on the identified model (in-repo controls)

### Phase 6 — Surrogate-model pipeline

**Status:** not started

**Deliver:**

- End-to-end `.rlab` (and notebook) workflow:
  1. Define high-fidelity plant as `@(t,x)` ODE or discrete simulator
  2. Design input with `idinput` (PRBS / chirp-via-sine / multisine)
  3. Simulate with `ode45` / discrete loop; package `iddata`
  4. Split estimate / validate; detrend consistently
  5. Fit low-order `arx` / `oe` / `tfest` / `n4sid`
  6. `compare` / `resid`; pick model
  7. Convert to `tf`/`ss`; Bode/step; optional LQR sketch
- Document where **nonlinear** surrogates (`nlarx`, HW) and MATLAB ROM tooling
  would plug in later — not implemented here
- Use `cache` for expensive sweeps; `parmap` for multi-amplitude experiments

**Example / notebook ideas:**

- `examples/sysid/surrogate_ode.rlab` — nonlinear ODE → linear surrogate → step compare
- Notebook: “Surrogate for control” — identify, validate, design a simple controller on the surrogate and replay on the ODE (budget-conscious: short horizons, `preset`-style knobs if needed)

---

## 6. Testing strategy

Follow Workflow Rule 2 and the repo’s Octave / example regression culture.

### 6.1 Reference and synthetic truth

| Class | Approach |
|-------|----------|
| Known discrete plants | Simulate `idpoly` / `tf` with known coefficients + known noise; estimate; assert coefficient error and fit % within tolerance |
| MATLAB-documented examples | Where MathWorks publishes numeric fits / structures (e.g. ARX demo polynomials), pin rustlab within agreed absolute/relative tol; store fixtures under `tests/` or script tests — **do not** require a MATLAB license in CI |
| Nonparametric | Impulse of a delay+gain system; `cra`/`impulseest` peak lag matches `nk` |
| FRF | ETFE/SPA magnitude near `|G(e^{jω})|` on noise-free data |
| Order selection | AIC picks the true order on long enough noise-free / low-noise data |
| Surrogate | ODE linearization at an operating point vs identified local linear model (gain/time-constant ballpark) |

### 6.2 Identity and invariance tests

- `compare` fit of the **true** model on noise-free data → ~100%
- `detrend` then estimate vs estimating on already zero-mean data
- `c2d`/`d2c` round-trip on identified continuous TF (existing controls tests patterns)
- Seeded `idinput` + plant → bit-stable estimates under `seed(N)` (ChaCha path)

### 6.3 Edge cases

- Empty / single-sample `iddata` → clear errors
- `Ts <= 0`, mismatched `y`/`u` lengths
- Non-persistent excitation → singular regressors (ARX should error or warn like MATLAB)
- Unstable estimates: simulation blow-up handled without panic
- MIMO deferred: SISO-first tests; multi-channel sizes rejected with a clear message until supported

### 6.4 Where tests live

- Unit / property: `crates/rustlab-script/src/tests.rs` or `tests/sysid_*.rs`
- Example smoke: `crates/rustlab-cli/tests/examples.rs` once `examples/sysid/` exists
- Optional Octave compare only for pieces that have clear Octave equivalents (ARX LS); not mandatory for PEM

### 6.5 Notebooks

- Default cells must finish well under **20 s** on a 4-core CI runner
- Heavy sweeps behind `preset = "quick"` / `"full"` (same pattern as FDTD notebooks)
- Prefer synthetic data over huge Monte Carlo

---

## 7. Dependencies and gaps

**Preference:** no new crates. Hand-roll with `qr`, `svd`, `\`, `lsqnonlin`, `fft`, `xcorr`, `filter`, `ode45`.

### 7.1 Flagged gaps (no new dependency required if we accept the listed approach)

| Gap | Recommendation |
|-----|----------------|
| `iddata` / `idpoly` / `idtf` / `idss` types | Tagged structs first (like `sparameters`). Promote to a dedicated `Value` variant only if Display / method dispatch becomes painful |
| `impulse` (controls) | Small builtin beside `step` — pure Rust, no crate |
| Discrete `sim` / `predict` | New eval module using existing filter / SS iteration |
| PEM gradients | Start with `lsqnonlin` finite differences; add analytic Jacobians later if slow |
| Continuous `tfest` | Use existing ODE / sensitivity patterns; keep orders low in v1 |
| `n4sid` | Hand-roll subspace (Van Overschee / Favoreel textbook algorithms) on `svd`/`qr` |
| Regularized `impulseest` kernels (TC/SS/HC) | Optional Phase 1 follow-on; plain LS FIR is enough for teaching |
| Frequency-domain `iddata` / `idfrd` | Defer until time-domain path is solid |
| Confidence bound constants | Document approximation if not matching MATLAB’s exact asymptotics |

### 7.2 Items that may need a **new dependency** or a **big infra** decision (list only — need owner approval)

| Item | Why it might need approval | Prefer instead |
|------|----------------------------|----------------|
| **MATLAB-compatible MT19937 RNG** for bit-identical `idinput` / demos | New RNG crate or substantial in-tree MT implementation; **already an open Michael decision** (ChaCha12 ships today; #209 fixed default seed 0) | Document that excitation is statistically equivalent under `seed`, not bit-identical to MATLAB |
| Dedicated nonlinear LS / GN with SysID-specific line search | Only if `lsqnonlin` proves inadequate for OE/BJ | Extend options on existing `lsqnonlin` / `optimset` |
| Polynomial stability projection / spectral factorization crate | For constrained PEM / noise models | Hand-roll reflection coefficients / simple projection; or unconstrained PEM + post-check with `roots` |
| GP / ML crates for `nlarx` surrogates | Later nonlinear ROM | Stay linear in Phase 6; point users at future work |
| External SysID libraries (any language) | Violates Rule 10 for core algorithms | Do not use |

### 7.3 Sibling project

`kreegerresearch/rustlab_ctrl` may own richer **control design** workflows. This plan
keeps **identification and model conversion** in rustlab. Open question: which
post-identification demos stay in rustlab examples vs move to rustlab_ctrl (§8).

---

## 8. Open questions for Michael

1. **Approve this plan’s scope?** Basic linear SysID + Phase 6 linear surrogate pipeline; nonlinear / MATLAB ROM deferred.
2. **Layering:** OK to put `arx` / `impulseest` / `n4sid` / PEM residuals in rustlab core builtins, with `examples/sysid/` + notebooks for orchestration?
3. **`iddata` representation:** tagged struct (sparameters-style) vs new `Value` variant in Phase 1?
4. **SISO-first:** confirm MIMO is explicitly post-v1.
5. **RNG:** is ChaCha12 + `seed` enough for `idinput`, or is MATLAB MT19937 bit-compat required before SysID examples land?
6. **`rustlab_ctrl` boundary:** should LQR-on-identified-model demos live in rustlab `examples/sysid/` or only in the sibling repo?
7. **Continuous `tfest`:** include in Phase 4, or ship discrete-only first?
8. **Naming toolbox folder:** `examples/sysid/` vs `examples/identification/` vs under `examples/controls/`?
9. **Help category:** new REPL toolbox name (e.g. `sysid`) vs fold into existing `estimation` / `controls`?
10. **Priority vs other open work** (notebook themes, serialport, parked parmap/SME PRs): when should Phase 1 start?

---

## References (MathWorks)

- Model estimation commands — transfer function, process, polynomial, state-space, nonlinear tables  
- `iddata`, preprocessing (`detrend`, `idfilt`, `idresamp`), `idinput`  
- Nonparametric: `impulseest`, `cra`, `etfe`, `spa`, `spafdr`  
- Parametric: `arx`, `iv4`, `armax`, `oe`, `bj`, `polyest`, `pem`, `tfest`, `ssest`, `n4sid`, `procest`  
- Order selection: `struc`, `arxstruc`, `selstruc` (AIC/FPE/MDL)  
- Validation: `compare`, `resid`, `predict`, `sim`  
- Reduced order / surrogate overview; nonlinear ARX / Hammerstein–Wiener (later)

Internal rustlab anchors: `docs/quickref.md` (controls, DSP, linalg, optimizers, ODE), `docs/functions.md`, `dev/plans/closed/controls.md`, `dev/plans/serialport_proposal.md` (proposal tone), RNG note in CHANGELOG 0.3.125 / PR #209.
