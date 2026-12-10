# rustlab — Agent Reference

This file is the authoritative guide for AI coding tools working on this codebase.
Read it before making any changes.

> **Using rustlab rather than modifying it?** Read [`docs/agent-guide.md`](docs/agent-guide.md)
> instead — it covers the scripting language, builtins, plotting, and notebooks from a
> user's perspective. `llms.txt` at the repo root is the machine-readable doc map.
> **Writing `.rlab` or a notebook?** Start with [`docs/coding-guidelines.md`](docs/coding-guidelines.md).
> Worked `.rlab` examples: [Script style for agents](docs/agent-guide.md#script-style-for-agents).

---

## Project Overview

**rustlab** is a Rust CLI and scripting toolkit for matrix algebra and digital signal processing (DSP).
It provides a simple scripting language (`.rlab` files), an interactive REPL, and direct CLI commands for filter design, convolution, and plotting.

Key properties:
- All numeric types are complex by default (`Complex<f64>`)
- Scripting language uses 1-based indexing, `:` range syntax, and suppression with `;`
- Terminal plotting via `ratatui` + `crossterm` (braille-pixel charts, alternate screen)
- Five-crate Cargo workspace with strict no-cycle dependency order

---

## Repository Layout

```
rustlab/
├── Cargo.toml              # workspace root — shared deps, resolver = "2"
├── AGENTS.md               # this file
├── CHANGELOG.md            # user-facing changes; breaking changes carry migration notes
├── PLAN.md                 # original architecture plan
├── README.md               # user-facing documentation
├── llms.txt                # AI reference — pointers to docs files
├── crates/
│   ├── rustlab-core/       # primitive types and traits — no DSP, no plotting
│   ├── rustlab-dsp/        # DSP algorithms — depends on core only
│   ├── rustlab-plot/       # ratatui charts + HTML export — depends on core only
│   ├── rustlab-proto/      # IPC wire protocol for rustlab↔viewer communication
│   ├── rustlab-viewer/     # standalone egui plot viewer (separate binary)
│   ├── rustlab-script/     # .rlab language interpreter — depends on core, dsp, plot
│   ├── rustlab-config/     # user-global TOML settings (~/.rustlabrc / XDG)
│   └── rustlab-cli/        # binary `rustlab` — depends on all crates
├── dev/
│   └── plans/              # multi-phase development plans (see section below)
├── perf/                   # performance benchmarks and reports
├── examples/               # 103 scripts organised by toolbox (one subdir per toolbox):
│   ├── language/           # syntax, lambdas, structs, save/load, readtable, TOML, profiling, chat_loop, vectorized_style, seeded_random_loop, logical arrays (19)
│   ├── math/               # complex basics, trig/special, random, ML activations (4)
│   ├── linalg/             # eig, matrix_ops, tensor3, rank, roots, linear_algebra, ind2sub (7)
│   ├── stats/              # stats aggregates, all/any (2)
│   ├── finance/            # compound growth/CAGR, loan amortization, NPV/IRR, DCF, sensitivity (5)
│   ├── estimation/         # LQE/kalman, KF/EKF steps, Madgwick/Mahony AHRS (4)
│   ├── robotics/           # rotations/quaternions/SE(3), 2-link FK/IK (2)
│   ├── sparse/             # sparse solve, complex sparse LU, eigs, sparse vec/mat (4)
│   ├── dsp/                # FIR/IIR, Kaiser, firpm, upfirdn, fixed-point (6)
│   ├── spectral/           # fft, pwelch, spectrogram, cwt (4)
│   ├── controls/           # transfer functions, bode, nyquist, root locus, PID, LQR (15)
│   ├── rf/                 # S-parameters, Smith chart, cascade, amplifier stability (6)
│   ├── pde/                # laplacian / BCs, electrostatics, dielectric, vector_calc, fdtd_hello, fdtd_cavity, fdtd_pml, fdtd_port, fdtd_dipole, patch_antenna, fdtd_sweep, scpml_point_source (13)
│   ├── plot/               # contour, quiver, surf, heatmap, masks, animation, udp_live_plot (9) + remote_viewer.sh launcher
│   ├── audio/              # real-time PCM: filter, spectrum monitor, platform launchers (4)
│   │   ├── filter.rlab          # FIR lowpass script used by all launchers
│   │   ├── passthrough.rlab     # minimal stdin→stdout loopback
│   │   ├── spectrum_monitor.rlab  # live two-panel terminal plot (waveform + FFT)
│   │   ├── spectrum_monitor.sh # platform-aware launcher (macOS/Linux/synthetic)
│   │   ├── macos.sh          # sox-based live audio pipeline (macOS)
│   │   ├── linux.sh          # arecord/aplay pipeline (Linux ALSA)
│   │   ├── wsl.sh            # PulseAudio / WSL2 pipeline
│   │   ├── tcp.sh            # socat/nc TCP streaming (cross-platform)
│   │   └── test_filter.sh    # CI-friendly end-to-end test (no mic/speakers)
│   └── notebooks/          # source `.md` notebooks rendered by `rustlab-notebook`
│       ├── comm/           # communications notebooks (convolutional codes + Viterbi FEC)
│       └── rf/             # RF matching notebooks (L-network, single-stub) + SVG schematics
└── docs/
    ├── agent-guide.md      # AI-agent usage guide — execution model, language rules, pitfalls, workflows; "Script style for agents" is the .rlab style section
    ├── coding-guidelines.md # human-first style for .rlab scripts and notebooks
    ├── examples.md         # annotated walkthroughs of each example script
    ├── functions.md        # full function reference with signatures and examples
    ├── rustlabrc.example.toml # annotated user-global settings template
    └── quickref.md         # concise capability index kept in sync with actual builtins
```

**Dependency order (no cycles):**
```
rustlab-core
    ↑           ↑
rustlab-dsp   rustlab-plot ←(optional viewer feature)── rustlab-proto
    ↑           ↑                                            ↑
    └─────┬─────┘                                    rustlab-viewer
    rustlab-script                                   (separate binary)
          ↑
    rustlab-config (leaf — toml + thiserror only)
          ↑
    rustlab-cli / rustlab-notebook
```

---

## Performance Analysis

### Running benchmarks

```sh
make perf
```

This builds the release binary, times every script in `perf/`, measures
binary size, and writes `perf/report.md`.

`perf/viterbi_perf.sh [binary] [max_bits]` times the notebook's script-level
Viterbi decoder (rate 1/2, K = 7, 1e4 / 1e5 / 1e6 bits, soft and hard),
reports decode time, wall time, and peak RSS, and fails if a decoded
checksum changes. Pass a build of `main` and one of the branch to compare.
`perf/vitdec_perf.sh` times the native `vitdec` on the same inputs (whole-
frame traceback and windows of 35 and 96); its whole-frame rows must give
the script decoder's checksums.

### When an AI agent sees `perf/report.md`

If `perf/report.md` exists and was generated in the current session (or the
user asks for a performance review), the agent **must**:

1. Read `perf/report.md` in full.
2. Work through every task listed in the `<!-- AI_ANALYSIS -->` block inside
   that file.
3. Append a `## AI Analysis` section directly to `perf/report.md` with
   findings and a prioritised recommendation table.
4. If any **open** optimisation (OPT-1, OPT-2, OPT-3, …) can be applied
   without breaking tests, implement it, re-run `make perf`, and update the
   report with before/after numbers.

Do not skip the analysis or produce it only as a chat response — it must be
written into the report file so it is preserved across sessions.

---

## Development Plans

Multi-phase feature plans live in `dev/plans/`.  Each plan tracks current phase
and per-item status.  Completed plans are moved to `dev/plans/closed/` so the
top-level directory only shows what is still in flight; same convention for
`dev/requests/closed/`.  **Follow this protocol at the start and end of every
session that touches a plan:**

### Reading plans at session start

1. Check `dev/plans/` for any plan whose **Status** is not `complete`.
2. Read the active plan, identify the **Current phase** and which items in it
   are `not started` vs `in progress` vs `done`.
3. If the user has not already given direction, briefly surface the active plan:
   > "The controls plan is on **Phase 1** (Language Foundations).
   >  Would you like to continue with Phase 1, or work on something else?"

### Implementing a phase

- Work through every item in the phase top-to-bottom.
- After each item, mark it `done` in the plan file.
- On completion of the full phase:
  1. Update the plan: set the phase **Status** to `complete` and advance
     **Current phase** to the next phase.
  2. Run `cargo test --workspace` and confirm it passes.
  3. Ask the user: *"Phase N is complete.  Ready to start Phase N+1
     ([short description])?"*  Do not begin the next phase without an
     explicit yes.

### Plan file conventions

Each phase block contains a `**Status:**` line.  Valid values:
- `not started` — work has not begun
- `in progress` — partially implemented
- `complete` — all items done, tests pass

Update the top-level **Current phase** line and the per-phase **Status** line
together whenever a phase finishes.

---

## Active Plans

| Plan | File | Status |
|------|------|--------|
| Living backlog / roadmap | `dev/plans/roadmap.md` | Living planning doc (organized 2026-09-24, refreshed 2026-09-26 against main). Folds in open `dev/requests/` and `dev/plans/` items; ranks pending clarifications. Not an implementation phase — do not start items from this row without an explicit ask. |
| 3-D FDTD and `laplacian_eps_3d` | `dev/plans/fdtd3d.md` | **Phase 0 shipped in 0.3.46** (`laplacian_eps_3d`: 7-point `∇·(ε∇)` on a `(ny, nx, nz)` `Tensor3`, harmonic-mean faces, `Identity` hint, real-storage path without widening, series-capacitor test exact to ~1e-14). **Phase 1 shipped in 0.3.47** (vacuum Yee in `rustlab-dsp/src/fdtd/`, serial; `fdtd3d` handle, `gaussian_pulse`, soft/hard sources, probes, `fdtd_run` / `fdtd_step` / `fdtd_record` / `fdtd_slice`; Ctrl+C returns the partial record with `interrupted = true`, notebook preemption is `ScriptError::Cancelled` via `eval/builtin_cancel.rs`; hello example `examples/pde/fdtd_hello.rlab` + `examples/notebooks/fdtd_hello.md`). **Phase 2 shipped in 0.3.48** (`fdtd_media`: real scalar or `(ny, nx, nz)` `eps_r` / `mu_r` / `sigma`, arithmetic-mean edge bake in `fdtd/media.rs`, `dt` from `c0/sqrt(min eps·min mu)` capped at vacuum; `fdtd_pec` volume and node-rule face masks; vacuum stays bit-identical to 0.3.47; PEC cavity example `examples/pde/fdtd_cavity.rlab` + `examples/notebooks/fdtd_cavity.md`, TM110 within 0.001% of the Yee dispersion and `eps_r = 4` at ratio 0.4998). **Phase 3 shipped in 0.3.51** (`fdtd_cpml`: thickness on `xmin`…`zmax`, `q = −Δψ`. The Yee curl is the Phase 2 kernel; a slab-only correction runs after each half-step. `sigma_factor = 0` and CPML off are bit-identical to Phase 1. Reflection −93.3 dB debug and −87.9/−92.3 dB on the 40³ hello grid for α = 0 / 0.033. CPML-off vacuum 359 Mcell/s, 101% of this session's 0.3.50 vacuum; CPML on is 139 Mcell/s on the 60×60×20 mesh because the z slabs cover most of it. 8000 steps with CPML on is 4.6 s). **Phase 4 shipped in 0.3.59** (items 8 and 10 met — independent pillar `V/I` within 1% on `ex`/`ey`/`ez`, matched `ez` `|S11|` ≤ 0.01 to 300 MHz, short `S11 ≈ −1`, teaching-patch `|S11|` minimum at 2.4395 GHz, +1.64% from 2.4 GHz, on 28 mm of staircased metal against design L = 29.42 mm). `fdtd_s11` defaults to no window; `"nfft"` zero-pads (interpolation); `fdtd_s11(sim)` refuses an undecayed pulse. The `V, I` form and an explicit window do not, unless `"decay", "pulse"`. Example `examples/pde/fdtd_port.rlab` + `examples/notebooks/fdtd_port.md`. **Phase 5 shipped in 0.3.61** (`fdtd_ntff` / `fdtd_farfield`, flux directivity, port-power gain and realized gain, box-centroid origin, six-face CPML, homogeneous lossless exterior; example `examples/pde/fdtd_dipole.rlab`). **Phase 6 shipped in 0.3.64** (floating finite ground + substrate in air, edge feed, 20 mm vertical air, CPML six faces, lossy rerun by rebuilding the grid, `parmap` width sweep, parallel stepping bit-identical to serial; `examples/pde/patch_antenna.rlab`, `examples/pde/fdtd_sweep.rlab`). Brief: `dev/plans/fdtd3d_phase6_impl.md`. Native 3-D Yee stepper, CPML, lumped port / S11, and a near-to-far transform so `rustlab_em` can run a microstrip patch lesson. Also the 3-D mixed-dielectric Laplacian from `rustlab_em` `dev/rustlab/requests/laplacian-eps-3d.md`. Does not implement the older sparse `yee_curl_*` / SC-PML builders. All phases complete and on `main` in 0.3.68 (re-checked 2026-11-19: `patch_antenna.rlab` quick preset dip ~2.3577 GHz, D ~6.92 dBi). |
| REPL line input (`input`, `fgetl`, `keyboard`) | `dev/plans/repl_io.md` | Shipped in 0.3.14. Michael approved every recommended answer and the Security section; callbacks stay deferred. `input(prompt, "s")` and `fgetl(stdin)` return text (`fgetl` returns `-1` at EOF). Expression `input` evaluates one pure expression. `keyboard` / `return` / `dbcont` / `dbquit` run only on a terminal. The REPL continues `while` / `if` / `for` / `switch` at `.. `. A printed top-level expression binds `ans`. Notebooks, watch, and `parmap` refuse stdin reads. History is mode 0600; `[repl] history = false` or `RUSTLAB_NO_HISTORY=1` disables it. Echo example: `examples/language/chat_loop.rlab`. |
| Notebook git diff in `watch` | `dev/plans/notebook_git_diff.md` | Phase 1 shipped (0.3.12). Git is off unless `watch --git-diff` or `[notebook] git_diff = true`; `--diff REF` only sets the default before side. The `⋯` menu's **Show changes** is disabled until then, with a hint. Enabling git prints a trust warning (git reads repo config). Plumbing only (`rev-parse`, `cat-file`, `ls-tree`, `for-each-ref`, `hash-object`, `ls-files`, `merge-base`), in-process name-status, config/env overrides, no `safe.directory` bypass, no fetch, no shell. Working copy vs a ref keeps live outputs; two refs render the `compare` side without executing it. CSP nonces unchanged. Phase 2 moved to `dev/plans/notebook_git_diff_ux.md`, whose phase A shipped in 0.3.15: `?changes=uncommitted|branch|last|custom` presets (`base` before, `compare` after; 0.3.12 `?diff=` / `?base=` links mapped by `gitdiff::resolve_compare`), per-preset counts from `GET /git/changes`, a status chip (`#rl-diff-banner`), a change list built from `main [data-rl-dx]`, gutter bars (`--rl-dx-*` tokens), per-paragraph units (`render::prose_parts`; a run whose top-level elements don't line up is marked whole), collapsed `details.rl-dx-removed`, and one listing per changed code cell (`pre.source.rl-dx-code`, which the cell editor skips). Phase B (0.3.16): word marks inside modified paragraphs / headings / lists / quotes (`worddiff.rs`; private-use markers in the merged source, rendered with the notebook link mode, then `<del>` / `<ins class="rl-w">`) and underlined changed tokens in code listings (`render::highlight_marked`). Phase C (0.3.16): `?view=source` unified `.md` diff (`srcdiff.rs`, patience anchors + Myers), also the fallback past the size cap. Static `render --diff` not started. |
| Perf flywheel iteration 03 (`rustlab_llm` requests R1–R4 + `run` path bug) | `dev/plans/perf_flywheel_iter03.md` | Phases 0–3 done in 0.3.17 on `feature/perf-flywheel-iter03`. 0: `run` resolves a relative path before changing into its folder. 1: fixed-order 16-lane `sum` / `mean` (`sum_c64`, `sum_f64` bit-equal to its real part). 2: SME `f64` GEMM (`rustlab-core/src/matmul/sme.rs`). 3: real storage, first slice of `dev/plans/real_storage.md` (`shared.rs`, `real_ops.rs`, `real_index.rs`, real producers and the hot builtins). Training step 54–56 → 29–35 ms (perf-check, M4 Max), gate PASS, trajectory 1.42e-15. Open: R4 AdamW / unflatten targets (expression fusion or slice views), tensor3 real kernels, Linux SME detection. |
| Perf flywheel iteration 02 (`rustlab_llm` requests R1–R4) | `dev/plans/closed/perf_flywheel_iter02.md` | Complete — merged in 0.3.11 (PR #79, `78b6c49`). R3 transposed matmul operands as views (`matmul_conj`); C11 copy-on-write arrays (`Shared<T>`, `eval/shared.rs`); R1 single-pass `reshape` / one-row `[…]` (`par_transpose`, `par_fill`); R2 row-segment region writes, `FxHashMap` variable table + `set_env`, parallel `par_map`; real-value fixes (`div_c64`, `neg_c64`, exact save, TOML complex tables). Training step 9,542–9,967 → 18,770–19,010 tok/s. Open: `par.grad_flat_B8` 1.7–1.8× serial (target 1.3×). R4 designed in `dev/plans/real_storage.md`; first slice is iteration 03. Self-check: `RUSTLAB=$PWD/target/release/rustlab make -C ../rustlab_llm perf-check`. |
| Perf flywheel iteration 01 (`rustlab_llm` requests R1–R4) | `dev/plans/closed/perf_flywheel_iter01.md` | Complete — merged in 0.3.10 (PR #77, `1ebb762`). R1 real dgemm matmul (`rustlab_core::matmul`), R2 call-stack profiler (inclusive + self, `[top-level]`, `[matmul]`, `--profile=ops`, `parmap:` rows), R3 `parmap` workers without the caller env, R4 `eval/elementwise.rs` borrowed/in-place operators plus borrowed indexing and transpose and `gelu_grad`. Training step 2,246 → ~8,400 tok/s. Open: `parmap` B8 at ~1.7× serial (needs C11 copy-on-write). Handoff notes: `dev/plans/closed/perf_flywheel_iter01_handoff.md`. Self-check: `RUSTLAB=$PWD/target/release/rustlab make -C ../rustlab_llm perf-check`. |
| Control Systems Toolbox | `dev/plans/closed/controls.md` | Complete — all 6 phases |
| Controls Bootcamp Functions | `dev/plans/closed/controls_bootcamp.md` | Complete — logspace, rk4, lyap, gram, care, dare, place, freqresp, svd |
| Lambda / Anonymous Functions | `dev/plans/closed/lambda.md` | Complete — both phases (lambdas, arrayfun, feval) |
| Function Call Profiling | `dev/plans/closed/profiling.md` | Complete — both phases (profile(), --profile flag) |
| Real-Time Audio Streaming | `dev/plans/closed/audio_streaming.md` | Complete — all 3 phases (while loop, FirState, audio I/O) |
| Live Plot & Spectrum Monitor | `dev/plans/closed/live_plot.md` | Complete — all 3 phases (LiveFigure, builtins, mag2db) |
| Sparse Vectors and Matrices | `dev/plans/closed/sparse.md` | Complete — all 4 phases (types, conversion, arithmetic, solver/utilities) |
| Notebook System | `dev/plans/closed/notebook_report.md` | Complete through Phase 6 (parse, execute, KaTeX, LaTeX/PDF, polish, multi-notebook) + light/dark theme support |
| Notebook Future Features | `dev/plans/notebook_future.md` | Complete — template interpolation, string arrays, categorical bar charts, categorical line plots (`plot(labels, y)`) |
| Notebook themes and website embedding | `dev/plans/notebook_themes.md` | v1 F2 + F1 + F5 complete (luminance dark/light, Catppuccin builtins, HTML `--rl-*` CSS tokens); F8's user-default half shipped via `~/.rustlabrc` `[notebook] theme` / `[plot] theme`. Revised 2026-11-13 (v2, planning only): token groups beyond colour, TOML theme files, light/dark pairs, new builtins (`clean`, `paper`, `docs`, `contrast`), runtime Plotly theming, scoped `--embed` fragment output for host sites, inherit mode, PDF print variants. Phase 1 design tokens shipped in 0.3.66: extra `:root` lines for type, space, radii, tables, callouts, and links, with values equal to the previous literals and the 33 color names unchanged. Phase 2 (theme files) shipped in 0.3.83: TOML `NAME.toml` with `inherits` / `[palette]` / `[colors]` / `[typography]` / `[shape]` / `[space]` and a closed value grammar (`rustlab-notebook/src/theme_file.rs`), precedence `--theme`/`--theme-file` > frontmatter `theme:` > `rustlab.toml` > rc > mocha (`theme_select.rs`), `rustlab-notebook theme list|show|check`, `render --theme-contrast=warn|error`, the shared WCAG checker `rustlab_plot::contrast` (builtins tested at 4.5/3.0; three legibility fixes), and watch-only chrome tokens `--rl-shadow-color` / `--rl-scrim` / `--rl-banner-bg` / `--rl-banner-text`. The default theme remains mocha. Phases 3–9 are not started. Decisions 2026-11-16: default stays `mocha`, system font stacks only, `render --embed` flag, `rl-` class prefix (migration notes in Phase 5), project config in `rustlab.toml`, Hugo/MkDocs hosts first. Mermaid diagrams follow the theme since 0.3.100 (open question 10 answered yes; PDF stays Latte). Five questions remain open (colorway, PDF rule, test tooling, iframe resize, CDN). |
| Notebook Mermaid Diagrams | `dev/plans/closed/notebook_mermaid.md` | Phase 1 complete — pure-Rust SVG via `mermaid-rs-renderer` behind the `mermaid` Cargo feature on `rustlab-notebook` (default-on for the standalone bin). The main `rustlab` CLI no longer ships a `notebook` subcommand at all, so the historical `notebook-mermaid` feature flag is gone. Inline `<svg>` in HTML, `\includesvg` figure in LaTeX/PDF, ` ```mermaid ` fence in Markdown. Hashed cache, `<!-- caption: -->`/`<!-- hide -->`/`<!-- details: -->` directives. |
| Notebook File Embeds (transclusion) | `dev/plans/closed/notebook_file_embeds.md` | Complete — Obsidian-style `![[Document]]`, `![[Document#Heading]]`, `![[Document#^block-id]]` transclusion. Pre-process pass before `parse_notebook`; embedded ` ```rustlab ` blocks share the host evaluator. Heading demotion per nesting level (cap h6), recursion cap = 4, cycle detection. Errors render as inline `[!CAUTION]` callouts. Block-id `^id` markers stripped from rendered output of every notebook. See `examples/notebooks/_setup.md` + `embeds_demo.md` and `docs/notebooks.md` § "File embeds (transclusion)". |
| Notebook Obsidian Vault Integration | `dev/plans/closed/notebook_obsidian_vault.md` | Complete — both phases shipped. Phase A: `--obsidian` (markdown format) does five vault-native rewrites: cross-notebook links → `[[wikilinks]]`, plots → `_attachments/<stem>/`, frontmatter merge (`tags:[rustlab]` / `cssclasses:[rustlab-notebook]`), trailing iframe (suppress with `--no-iframe`), auto-generated `index.md` in directory mode. CLI flags `--attachments-dir <DIR>`, `--no-iframe`. Phase B: `rustlab-notebook watch <dir>` long-running re-renderer using `notify` with debounced events (default 250 ms), embed dependency graph for precise re-renders, post-render reference-driven plot-dir sweep, failure isolation. Markdown-only currently. See `docs/notebooks.md` § "Obsidian integration" and "Live preview with `notebook watch`". |
| Notebook math passes through verbatim | `crates/rustlab-notebook/src/lib.rs` (`Format::Markdown` branch) | Complete — `--format markdown` writes math spans (`$…$`, `$$…$$`) byte-identical to the notebook source. GitHub's KaTeX path does not apply CommonMark backslash-escape or emphasis-pairing inside math spans, so the natural LaTeX (`\,`, `\;`, `\:`, `\!`, `\|`, `^*`, `_*`) reaches the renderer unmodified. Earlier alpha-synonym (`\thinspace` …) and double-backslash (`\\,` …) rewrites both rendered as literal text on github.com (see `rustlab_llm/AGENTS.md` § "Renderer regression (rustlab 0.3.1)") and have been removed; the deleted `markdown_safe.rs` is in git history if context is needed. See `docs/notebooks.md` § "Markdown (`--format markdown`)". |
| Fast sparse SPD solves | `dev/plans/sparse_spd_solve.md` | **Phase 1 shipped in 0.3.85**: sparse `\` / `spsolve` auto removes `pin_dirichlet` row singletons and Cholesky-factors the Hermitian free block (`ReducedChol`), and auto Cholesky ordering picks nested dissection or natural by fill (`SpdAutoOrdering`). Lesson 18 41³ sphere solve 27.4 s → 1.3 s, four Lesson 18 scripts ~38 s → 2.05 s (LU of 44.8 M entries → Cholesky of 4.6 M). **Phase 2 in 0.3.86**: auto LU ordering uses the same rule (ND or natural by fill, hint ignored), replacing the O(n²) basic minimum degree on FDFD; sparse `\` / `spsolve` return `n×1`. **Phase 3 in 0.3.87**: MATLAB `pcg` (`[x, flag, relres, iter, resvec]`, flags 0–4, best-iterate return, message without `flag` / silent with it, matrix or handle `A` / `M1` / `M2`; evaluator-level in `eval/iterative.rs`, core loop `sparse_solve/pcg.rs`) and `ichol` (`nofill`, `ict` + `droptol`, `michol`, `diagcomp`, `shape`; `sparse_solve/ichol.rs`); 41³ Poisson `\` 5.4 s vs `pcg` 0.11 s none / 0.16 s with `ichol`. **Phase 4 in 0.3.88**: MATLAB sparse `chol` (`R`, `[R, p]` with a `(p−1)×n` partial factor via `SparseChol::factor_flagged`, `[R, p, P]` / `"vector"` / `"lower"`, one triangle mirrored; `eval/sparse_chol.rs`) and `decomposition` (`eval/decomposition.rs`, the factor-once replacement for the old sparse `chol` handle; `solve(R, b)` errors with the replacements); sparse `\` solves diagonal / triangular matrices by substitution (in place on row-major entries), sparse × sparse is sparse. Trade-offs measured at 41³: `R` as COO `C64` is 509 MB vs 255 MB real CSC (peak 1.04 GB vs 316 MB), the `P*(R\(R'\(P'*b)))` idiom 0.32 s (fused `R' \ c`: no transpose is formed; peak 801 MB with `chol`) vs `dS \ b` 0.05 s; `S \ b` and `decomposition` match 0.3.87's speed. **Phase 5 in 0.3.104**: supernodal multifrontal Cholesky (`sparse_solve/supernodal.rs`) behind `\`, `spsolve`, `chol`, and `decomposition`; 41³ Poisson `S \ b` 6.2 s → ~0.6 s with peak RSS 303 → ~240 MB, 2-D 1000² 8.9 s → ~3.5 s; `[R, p]` failure redone by the up-looking kernel; results agree to ~1e-13 and are bit-identical across thread counts (decision 6). Measurements and trade-offs in the plan's Phase 5 section. |
| Hand-Rolled Sparse Solver | `dev/plans/closed/sparse_solve_handroll.md` | Complete — all 5 phases (CSC, sparse Cholesky for SPD, sparse LU with partial pivoting, basic AMD ordering, builtin dispatch). Full Davis-AMD with external degree deferred. |
| `rustlab_em` Feature Requests (the §2026-04 sweep) | `dev/plans/em_requests_plan.md` + `dev/plans/em_requests_queue.md` | In progress — Items 1, 2, 3 shipped (masks, sparse solve, Laplacian variants); Item 4 next (`eigs`); Items 5-7 pending. Source request: `../rustlab_em/dev/rustlab/requests/em_requests.md`. |
| Original `rustlab_em` Requests (5 originals) | `dev/plans/closed/rustlab_em_requests.md` | Complete — all five EM requests landed (vector calc, quiver/streamplot, contour, laplacian_2d, animation export). |
| `rustlab_llm` Gap Closure (v0.3) | `~/.claude/plans/lively-roaming-abelson.md` | Complete — all four open gaps shipped: short-circuit `&&`/`\|\|`, `M(I)` linear-index gather (with `M(scalar)` flip), `layernorm(M)` matrix overload, multi-output user functions `function [a, b] = name(x)`. Tour example/notebook in `examples/language_v0_3.{rlab,md}`. |
| Notebook / Plot Follow-ups (2026-05-16) | `dev/plans/notebook_followups_2026_05_16.md` | Mostly shipped — B1 (cwd guard), B2 (post-render plot sweep), B3 (write_output hash cache), P2 (`self_writes` u64 digest), L1 (`rustlab-notebook check` linter, 7 checks) all done. P1 (snapshot memory cap) and P3 (`strip_render_artifacts` single-pass) deferred until profiling justifies. Each item is self-contained — file paths, fix sketch, and tests listed in the plan doc. |
| Obsidian Plugin Phase 1 — `rustlab-notebook render --format json` | `dev/plans/notebook_obsidian_plugin.md` § Phase 1 | Shipped — JSON emitter in `rustlab-notebook/src/render_json.rs` plus `cmd_render_json` in `lib.rs`. CLI flags `--format json`, `--stdin`, `--cwd <DIR>`, `--pretty`. Schema version 1: prose blocks ship with pre-rendered HTML, code blocks with inline SVG plots + `blake3:` source hash, mermaid with inline SVG (under the `mermaid` feature), callouts with HTML, exercise/solution markers. Output goes to stdout only — JSON has no `--output` path. Lives entirely in `rustlab-notebook` per the "keep `rustlab` binary small" rule (main `rustlab` CLI does not depend on this crate). Phase-1 scope: SVG plots only; Plotly HTML and animation GIFs reserved as future `JsonPlot` formats. Phases 2–4 (the actual Obsidian TypeScript plugin) are out-of-tree, separate work. |
| Interactive `notebook watch` | `dev/plans/notebook_interactive_server.md` | **0.3.89: several files** — `watch intro.md ch2/filters.md demo.rlab` serves the named `.md` / `.rlab` files as one collection rooted at their common ancestor (`/n/ch2/filters`, `/n/demo.rlab`; command-line order; quoted globs such as `'course/**/*.md'` expanded in place; per-file jail; per-folder non-recursive watch; see `server/fileset.rs` under `rustlab-notebook`). Phases 0–4 complete (2026-05-30); **Phase 5 complete** — 5a directory mode, 5b source pane, 5c in-browser editor, 5d real render preemption (all 2026-05-30), and item 5 removal-aware reconcile diffs (2026-05-31). Bare `rustlab-notebook watch <file.md>` serves one notebook; bare `watch <dir>` serves every `.md` under it (recursive, including README.md) behind a generated index page at `/`, one URL per notebook at `/n/<slug>` (the collection-relative path with `.md` stripped; an old `/n/<stem>` redirects only when that file name is unique). A top-right toolbar toggles a slide-in **source pane** (raw `.md` from `/raw/<slug>`, split view); under `--editable` the pane is a vendored **CodeMirror 5** editor whose Save/Ctrl-S `POST`s to `/save/<slug>` (mounted only under `--editable`) → watcher → re-render. Page chrome (toolbar/pane/editor) lives outside `<main>`; the WS client's `applyFull` swaps only `<main>` so chrome + editor buffer survive re-renders (`server/page.rs::inject_chrome`). Loopback web server on `127.0.0.1:8042`, rendered HTML with embedded KaTeX/Plotly (works offline), **live-reloads on save with block-level partial diffs** (renderer wraps every block in `<section class="rl-block" id="b-<hash>">…</section>`; coordinator diffs by source-order position and sends `kind="partial"` for same-count edits, `kind="reconcile"` (keyed by content-hash id; reused blocks omit html, fresh ones carry it) for structural inserts/removes/reorders on flat notebooks — scroll-preserving via the WS client's `applyReconcile` over `:scope > section.rl-block` — and `kind="full"` only for exercise/solution-nested docs or >50%-fresh rewrites; `diff::is_flat` gates reconcile). Per-notebook WS channel at `/n/<slug>/ws`; per-notebook plot subdir at `/plots/<slug>/`; raw source at `/raw/<slug>`. State: `ServerState { notebooks: HashMap<slug, Arc<Notebook>>, order, plot_dir, editable, single }`; each `Notebook` owns its `html`/`prev_blocks`/`broadcast`. `render_for_server_cancellable` wraps execution in `lib::CwdGuard` and `set_current_dir(notebook_parent)` — same as `cmd_render`/`cmd_render_cached` — so `run`/`load` relative paths resolve against the notebook's own directory, not the server's launch cwd (`build_state` is a two-pass build: assign all slugs/titles first, then render each with its `NotebookNav`; `render_loop::schedule_render` recomputes the nav on every re-render). Directory-mode served pages thus carry the same `← Index / <title>` breadcrumb + prev/next footer as static directory renders. Partial diffs preserve scroll position. Implementation: `crates/rustlab-notebook/src/server/{mod, browser, http, assets, ws, render_loop, diff, page}.rs`. Real render preemption (#9, Phase 5d) landed: `rustlab-script` `Evaluator` gained an optional `cancel: Option<Arc<AtomicBool>>` (default None → REPL/CLI unaffected) polled in `exec_stmt` + While/For iterations → `ScriptError::Cancelled`; `execute_notebook_cancellable` + `render_for_server_cancellable` thread it; the coordinator's `schedule_render` preempts the in-flight render (per-notebook `render_gen` + `cancel` slot on `Notebook`) so a runaway `while true; end;` stops on the next save (CPU back to ~0%, not leaked). Still deferred: LRU plot table (#10 — only animations write to disk today). Removal-aware partial diffs (preserving scroll on structural edits) also Phase 5. Auto-increment port up to +10 if 8042 busy; explicit `--port` fails loud. Source `.md` never modified unless `--editable` (Phase 5c in-browser editor). CLI flags `--port`, `--no-browser`, `--editable`, `--jail-root <DIR>` (widen the notebook file-I/O jail; default = served directory). Browser auto-opens unless `--no-browser` is passed or `CI` is set — no TTY check, so IDE / launcher / piped launches open too; no opener override, the OS default browser is used (`server/browser.rs`). Openers: macOS `open`; Windows `cmd /c start` then PowerShell; WSL `wslview`→`cmd.exe`/`explorer.exe` then the Linux list (`xdg-open`→`gio open`→`sensible-browser`→`x-www-browser`). Each candidate is spawned and polled for at most ~1 s (exit 0 or still running = success, non-zero / not found = next candidate), so a browser binary that keeps running never blocks server start; if all fail, prints the URL. Render coordinator: notify watcher (dir recursive / single-file parent non-recursive), maps changed path → notebook slug, debounces 250 ms, renders via `spawn_blocking`, writes to per-notebook `RwLock<String>` + broadcasts pre-framed JSON on that notebook's channel. WS-client JS auto-injected into `<head>` reconnects with exponential backoff 500 ms → 5 s capped at 10 attempts; visible "disconnected" banner; hard-reload on reconnect-after-disconnect to recover missed state. Companion plans: `notebook_interactive_server-tradeoff.md` (axum + licensing + asset-embedding rationale; `THIRD_PARTY_NOTICES.md` at repo root); `notebook_interactive_widgets.md` (sliders/option-buttons/number-inputs, unblocked since Phase 2 — Phase 3's block IDs also give widgets a stable handle for targeted re-renders later); `notebook_cell_execution.md` (▶ Run / inline cell editing — see its own row below). |
| Interactive Notebook Widgets | `dev/plans/notebook_interactive_widgets.md` | **COMPLETE — all phases 0–4 done (2026-06-07)** on branch `feature/notebook-interactive-widgets` (only the optional Phase 5 polish backlog remains: checkbox/text/dropdown/color, URL-state permalinks, animation). Documented in `docs/notebooks.md` (§ Interactive widgets), demoed at `examples/notebooks/widgets_demo.md`, and in `rustlab docs widget` (`HELP` entry, `language / Notebook` category). **All three v1 widget types ship with scoped re-render:** `rustlab-widget` TOML fences (`slider` / `number` / `option`) parse to `parse::Block::Widget` (malformed → Caution callout) via `src/widget.rs` (`WidgetKind::{Slider,Number,Option}`); `rustlab-script` `WidgetValue::{Number,Text}` + `Evaluator::with_widgets` value table read by an intercepted `widget("name")` builtin (unknown name / no-notebook = hard error; in `IMPURE_BUILTINS`); `render.rs::render_widget_html` emits range / number / radio-group controls (static emitters show label/value; `JsonBlock::Widget` carries `widget_type`); the WS client sends 50 ms-debounced number-or-string `widget_update` frames (listens on `input`+`change`), `server/ws.rs::parse_widget_update` → `WidgetValue`, the handler validates against `Notebook.widget_decls` (refreshed each render via the `ServerRender { html, widget_decls }` return) and logs+ignores unknown-name/out-of-range/unknown-choice/wrong-type updates, stores on `Notebook.widget_values`, and pings the coordinator via `ServerState.render_tx`; `render_loop` feeds live values as overrides where `build_widget_table` re-coerces each against the current decl (`WidgetDecl::coerce`) — validation + carry-over-on-`.md`-reload (clamp if a range narrowed, reset to default if the type changed / choice vanished). **Scoped re-render (Phase 3):** the three execute entry points are unified behind `execute::execute_core`; `Evaluator` records per-block `widget()` reads (`widget_reads` + `take_widget_reads`), `cache::CacheEntry.widget_reads` stores the name→value read-set, and `NotebookCache::valid_prefix_widget_aware` breaks the cached prefix at the first block whose source hash *or* widget reads changed. The server renders via `execute_notebook_scoped` against a per-`Notebook` in-memory `render_cache`, so a drag re-runs only the first widget-reading block + downstream (earlier blocks restored from snapshots with the current widget table / cancel flag re-installed); file-save renders are now source-hash-scoped too. Tests: `rustlab-script tests/widgets.rs`, notebook `widget.rs` + `cache.rs` (`valid_prefix_widget_aware`) units, `tests/widgets.rs` (slider/number/option round trips, clamping, invalid/wrong-type fallback, scoped-rerun `cached_blocks==1` proof), `server/ws.rs` `parse_widget_update` units, `server_ws_smoke.rs` slider & option WS round-trips. Phase-0 decisions: the `widget()` value table is installed on `Evaluator` as `Option<Arc<BTreeMap<String, WidgetValue>>>` (mirrors the existing `cancel` flag — execute signature unchanged), `widget("typo")` is a hard `ScriptError`, batch `notebook render` returns declared defaults, parser is `toml 0.8`. Design + scoping doc landed on 2026-05-30. Adds `rustlab-widget` TOML-bodied fences (slider / option / number in v1) plus a `widget(name)` rlab builtin so notebook authors can embed live controls that re-trigger renders over the interactive server's WS. State is server-side, ephemeral, per-server-process (not persisted to `.md`, not per-tab). Depends on `notebook_interactive_server.md` reaching Phase 2 — the widgets plan adds a `widget_update` inbound WS message kind and a "render-with-overrides" entry point on the render loop. Lives entirely in `rustlab-notebook` per the "keep `rustlab` binary small" rule. Phase 1 ships slider only with full re-render; Phase 3 adds scoped re-render (only blocks downstream of the first `widget(name)` read). |
| Notebook git diff view rework | `dev/plans/notebook_git_diff_ux.md` | Complete: phase A in 0.3.15 (PR #88), phases B (word marks, `worddiff.rs`) and C (Rendered / Source view, `srcdiff.rs`) in 0.3.16. Decisions: branch preset includes uncommitted edits, `index` dropped, `?changes=` / `base` / `compare` URLs with old links mapped, phases A → B → C as separate PRs. Replaces phase 2 of `notebook_git_diff.md`. Compare presets (uncommitted / this branch vs main / last commit / other) instead of the `vs` / `from` fields, a status chip and change list, gutter bars instead of washes, paragraph-level units (fixes removed prose not showing), word-level marks, one listing per code cell, Rendered / Source toggle. Mockup screenshots and the `mockup.mjs` harness in `dev/plans/assets/notebook_git_diff_ux/`. |
| Notebook widget placement | `dev/plans/notebook_widget_placement.md` | **Shipped (2026-10-16).** A `rustlab-widget` fence immediately before a rustlab cell (blank lines and cell directives only) folds into that cell's `section.rl-block` as `.rl-drive`: one card, controls in a 16rem column, plot in `1fr` (`.plot-container` stays 450px), stacked at `max-width: 799px`. The panel sits in the content column, so it does not collide with the resizable comments track (14rem default, #72). Non-adjacent widgets keep the full-width bar plus `drives: Figure N` (`#plot-N` / `#anim-N`; the label is always Figure), from `Rendered::Code.widget_reads`. A widget-driven re-render flashes `rl-plot-flash` only when the envelope echoes that update's `flash` id; a preempted render publishes nothing, and a file save (no id) does not flash. Batch HTML uses the same panel or bar with controls `disabled` and the note `default values — open with notebook watch to interact`. Markdown, LaTeX, PDF, and JSON stay label = value. Slider `run = "release"` sends on `change`; unknown keys and `run` on number/option are a Caution callout (`deny_unknown_fields`). Re-run scope (`valid_prefix_widget_aware`) is unchanged. Example: `examples/notebooks/widget_panel.md`. `widgets_demo.md` stays bars. |
| Notebook Cell Execution (▶ Run + inline cell editing) | `dev/plans/notebook_cell_execution.md` | **COMPLETE — all 5 phases (2026-07-09)** on branch `feature/notebook-cell-execution`. Jupyter-style per-block execution in the interactive `watch` server, **run-from-here semantics**: `{"kind":"run_block","idx":N}` over the existing WS forces executable block N (Code+Mermaid ordinal, stamped as `data-code-idx` on code `<section>`s by `render::finalize_block` — inert in batch HTML) and everything downstream to re-execute; upstream replays from the prefix cache (`execute_core` clamps `valid_k = min(valid_prefix, force_from)` — `NotebookCache` API unchanged). ▶ Run ships in read-only mode too (never writes); `{"kind":"cell_status"}` running/done frames drive per-block spinners in every tab (done broadcast once per completed latest-gen render, incl. render-error; never on preempt). Under `--editable` on embed-free notebooks (`embed::has_markdown_embeds` gates page-level, re-checked at save), each code block gets ✎ Edit → CodeMirror cell; Shift+Enter sends `{"kind":"save_run_block",idx,source,prev_source}` — the handler CAS-checks `prev_source` against disk, splices via `parse::replace_code_block_source` (mirrors `parse_notebook` fence rules; frontmatter/prose/other fences byte-identical), **post-splice re-parse validation** rejects fence-breaking edits before writing, then forces a run. `Notebook.save_lock` (tokio Mutex) serialises cell saves with `POST /save`. Render channel carries `render_loop::RenderRequest { slug, force_from, flash }` (debounce merges: min-of-forces, force beats plain; a widget `flash` id is kept when a save lands in the same window, and a later id replaces an earlier one; watcher echo of own write is a full cache hit → `Broadcast::None`). Dirty cell editors veto their section's partial patches (`rl-cell-stale`), defer structural swaps with a banner, block reconnect-reload (`__rlCellDirty`), and are mutually exclusive with the whole-doc Edit pane. Reconcile envelopes carry `codeIdx` to re-stamp reused DOM nodes. Client UI in `server/cell.rs` (style+script injected after page chrome; `node --check`ed in tests). Known trade-offs: RNG snapshot makes unchanged-block re-runs value-identical (documented); ▶ Run shares the 250 ms debounce; force dropped on preemption (one-shot). Tests: execute force units (cache-tamper sentinel), stamping/diff units, splice property-check over `examples/notebooks`, async save-path units, `server_ws_smoke.rs` end-to-end force proof (sidecar-CSV trick) + write-through + non-editable rejection. |
| EM Lesson-Review Batch (2026-07) | `dev/plans/em_lesson_review_2026_07.md` | **COMPLETE (2026-07-10)** on `feature/em-lesson-review-batch`. Seven improvements + two interpreter bug fixes raised by the downstream EM course's curriculum review (`../rustlab_em/dev/lesson-review-findings-2026-07-09.md` §B/§C): `tic`/`toc` (bare-word via `Expr::Var` env-miss fallback), per-column `trapz(M)`/`trapz(x, M)`, `ellipke(m)` (AGM, m = k², `register_nargout`), `pin_dirichlet(A, b, mask, values) → [A, b]` (whole-row identity pinning, COO surgery, ordering hint preserved, nargout==1 errors), quiver 95th-percentile auto-scale + per-arrow clamp + `"normalized"` keyword (decimation = stride indexing, docs only), deferred savefig-aware terminal-plot warnings (`rustlab_plot::{note,clear,emit_pending}_terminal_skips`, drains in `run.rs` + REPL loop), `Tensor3(:)` flatten panic fix (end-binding + `index_1d` arms, column-major), and `rustlab run` nonzero exit on script failure (`run_script_source → bool`). Companion to the separate length-preserving-fft PR (the review's top ask). |
| Persistent Function-Result Cache | `dev/plans/persistent_function_cache.md` | Phases 0–5 shipped + Phase 6a/b/c/d shipped. Storage + WAL + multi-process, Fingerprint trait + AST hash + purity walkers (incl. transitive impurity with mutual-recursion rescan), `cache` statement parser + registry + dispatcher with real hits/misses for **both single- and multi-output** functions (`p = f(x)` and `[p, q] = f(x)` share one cache entry), CLI subcommands on both `rustlab` and `rustlab-notebook`, docs/REPL help/example notebook. The time-constraint threshold design was removed mid-Phase-3 on 2026-05-24: every in-scope call now looks up, every miss with a serialisable result writes. Phase 6 deferred (none blocking): Rust-side `#[memoize]` proc-macro, `%%cache` cell directive, zstd blob compression, per-function-within-a-file hashing, cross-process counter aggregation. |
| RF S-Parameter / Smith Chart Toolbox | `dev/plans/closed/sparameters.md` | Complete — all 6 phases shipped 2026-05-17. Touchstone v1.1 + v2-keyword-tolerant reader, optional noise-parameter block, conversions (S↔Z↔Y↔T↔ABCD, mixed-mode), cascade, deembed, newref, interp_freq, Smith chart, rfplot 2×2 review, VSWR/return loss/insertion loss, Rollett K + µ-parameters, simultaneous-conjugate-match Γms/Γml, MAG/MSG, stability and gain circles, smith_circle overlay, s2td time-domain via IFFT. 50+ builtins under one S-Parameters (RF) help category. Tests: 1185 in rustlab-script (analytic anchors include matched attenuator round-trips, isolator stability K=∞, series-resistor cascade additivity, mixed-mode mode-isolation for symmetric thru pair, simultaneous-conjugate-match defining identity Γin(Γml) = conj(Γms)). Outstanding follow-ups noted in the closed plan: Touchstone writer doesn't round-trip noise data; per-port `[Reference]` Z0 lists rejected (workaround: use single-ended export + `s2smm`); Octave-comparison harness deferred (stock Octave has no `sparameters` equivalent). |

---

## Workflow Rules

These rules apply to every task, no exceptions.

### 1. Plan first, implement second

Before writing any code for a non-trivial change, produce a written plan and present it to the user for review. The plan must cover:
- What will change and why
- Which files and crates are affected
- Any trade-offs or risks
- The test strategy for the new code

Do not begin implementation until the plan is explicitly approved.

### 2. Tests are required for new features

Every new DSP algorithm, builtin function, or scripting language feature must ship with at least one meaningful unit test. "Meaningful" means:
- It exercises a concrete, verifiable property (e.g. lowpass coefficients sum to 1, convolution with a delta is identity, `inv(A) * A ≈ I`)
- It would catch a regression if the implementation were broken
- It runs headlessly without a TTY (`cargo test --workspace`)

Add tests in the same PR/commit as the feature — never defer them. Good locations:
- `crates/rustlab-dsp/src/tests.rs` — DSP algorithms
- `crates/rustlab-script/src/tests.rs` — interpreter and builtins (use `run()` to evaluate snippets)
- `crates/rustlab-cli/tests/examples.rs` — integration / example scripts

### 3. Every new feature ships with docs and REPL help

Any commit that adds or changes a builtin function, scripting construct, or CLI feature **must** include all three of the following in the same commit — not as a follow-up:

1. **`docs/functions.md`** — add or update the function's section with its full signature, description, and at least one usage example.
2. **REPL `HelpEntry`** — add a `HelpEntry { name, brief, detail }` record in `crates/rustlab-cli/src/commands/repl.rs`.
3. **Toolbox assignment** — add the function name to exactly one `CategoryRow` in `CATEGORIES` (same file). The 15 toolboxes are `language`, `math`, `linalg`, `stats`, `finance`, `robotics`, `sparse`, `dsp`, `spectral`, `controls`, `estimation`, `rf`, `pde`, `plot`, `audio` (see `TOOLBOXES` for display order). Pick the existing subcategory that fits, or add a new `CategoryRow` with a new subcategory string. The `help_coverage_tests` unit tests fail the build if a `HELP` entry has no toolbox or appears in more than one.

A feature is not done until a user can type `help foo` in the REPL and get a useful answer. Do not treat documentation as optional cleanup.

Additionally, record the change in **`CHANGELOG.md`** (repo root) under the current version's section (the topmost `## x.y.z`, matching the workspace version — see Rule 12): new builtins/syntax under *Added*, anything that alters the behavior of existing scripts under *Breaking / behavior changes* with migration guidance. Downstream projects rely on that file to know when a re-validation sweep is needed.

### 4. Never commit or push without explicit approval

Do not run `git commit` or `git push` automatically, even when work is complete and all tests pass. Present a summary of what changed and wait for the user to explicitly say to commit and/or push.

### 5. Keep `docs/functions.md` current

`docs/functions.md` is the canonical scripting reference. It must be updated in the same commit as any change that affects it:

- **New builtin function** — add its signature, description, and example to the appropriate section.
- **New Value type** — document its fields and how to use it.
- **New language construct** — add syntax and example to the Language section.
- **New toolbox feature** (controls, DSP, etc.) — add it to the relevant toolbox section.

`llms.txt` at the repo root is the machine-readable doc map for AI agents (entry point: `docs/agent-guide.md`); it only needs updating when docs files are added, removed, or repurposed. `docs/agent-guide.md` documents user-facing behaviour (execution model, language rules, pitfalls) — update it when a change alters behaviour it describes (e.g. exit codes, plot backends, path resolution, notebook CLI flags). Do not treat docs updates as optional cleanup.

### 6. Keep `docs/quickref.md` current

`docs/quickref.md` is the concise capability index used by AI agents to discover what rustlab can do. It must stay in sync with the actual registered builtins. Update it in the same commit as any change that affects it:

- **New builtin function** — add it to the appropriate section (Math, Statistics, DSP, etc.).
- **New language construct** — add it to the Language table.
- **New category** (e.g. a new toolbox) — add a new section.
- **Removed or renamed function** — remove or rename the entry immediately; stale entries mislead other agents.

Do not list functions that are not implemented. `quickref.md` must reflect reality, not intentions.

**Periodic accuracy check:** At the start of any session that touches builtins or language features, quickly verify that `quickref.md` still matches `r.register(...)` calls in `crates/rustlab-script/src/eval/builtins.rs`. If entries are stale or missing, fix them in the same commit.

### 7. Update `AGENTS.md` after every new feature

After implementing any new feature, update `AGENTS.md` in the same commit:

- **New builtin function** — add it to the "All builtin functions" table in the Scripting Language Reference section.
- **New language construct** — add it to the Grammar or Key language behaviours table.
- **New crate or module** — add it to Repository Layout and the relevant Crate Details section.
- **New workflow rule or convention** — add it to the appropriate section (Workflow Rules, Error Handling, Design Decisions).
- **New CLI subcommand** — add it to the `rustlab-cli` Crate Details section.
- **New Common Task pattern** — add a how-to entry under Common Tasks.

`AGENTS.md` is the agent's primary orientation document. Keeping it current means the next session starts with accurate context instead of having to re-discover what changed.

### 8. Never commit secrets or sensitive information

Before staging any file, check that it does not contain:
- SSH private keys (any `-----BEGIN ... PRIVATE KEY-----` block)
- API keys, tokens, or bearer credentials
- Passwords or passphrases
- `.env` files or any file whose name matches `.env*`
- AWS/GCP/Azure credentials or config files with embedded secrets

If a file that may contain secrets is found in the working tree, warn the user immediately and do not stage or commit it under any circumstances. Use `.gitignore` to prevent accidental staging. This rule cannot be overridden by any user instruction.

### 9. Plotting changes must verify all output backends

Any change to a plot type, axis behaviour, label rendering, or
coordinate convention **must** be validated across every backend
that renders that plot type, not just the one you're working in.
A bug fix in `file.rs` (SVG) that leaves `html.rs` (Plotly),
`viewer_live.rs` (live viewer), or `ascii.rs` (terminal) in a
divergent state is a regression, not a fix.

**The backends to consider for any 2-D plot type:**

| Backend | Crate / file | Notes |
|---|---|---|
| Terminal (TUI) | `rustlab-plot::ascii` | `ratatui`. Renders to alternate screen on `Terminal` context; silently no-ops under `Notebook` / `Headless`. |
| SVG (notebook markdown, gallery) | `rustlab-plot::file` (`SVGBackend`) | Reached via `savefig("foo.svg")`, `rustlab-notebook render -f markdown`, gallery rebuilds. Shared with the LaTeX path. |
| PNG | `rustlab-plot::file` (`BitMapBackend`) | Reached via `savefig("foo.png")`. Same `render_to_backend` code as SVG, so SVG fixes usually inherit; verify per change anyway. |
| LaTeX / PDF | `rustlab-notebook::render_latex` + the SVG path | LaTeX `\includesvg`/`\includegraphics` the SVG plots, so PDF inherits SVG. PDF builds run `pdflatex`/`tectonic`; verify they still compile. |
| HTML (Plotly) | `rustlab-plot::html` | `savefig("foo.html")`, `rustlab-notebook render -f html`, the `--obsidian` iframe. Plotly's defaults frequently disagree with plotters'. |
| Live viewer | `rustlab-plot::viewer_live` + `rustlab-viewer::figure` | Wire protocol from the notebook process to the egui viewer. Texture/axis conventions are egui-specific and must be reconciled with the static-output backends. |
| Animation (GIF / HTML) | `rustlab-plot::animation` | GIF goes through `BitMapBackend` (inherits SVG). HTML animations use Plotly frames (inherits HTML). |

**What "validate" means:**

1. Add a unit test in each backend's test module that pins the
   convention (e.g. an SVG test that grep-parses cell positions, an
   HTML test that asserts the right Plotly trace attribute is
   emitted). The notebook `cross_backend` tests are a good template
   pattern.
2. Render the user-reproducer notebook through every backend the
   plot type targets and inspect the artefacts. The `rustlab-notebook
   render` driver handles HTML, LaTeX/PDF, and markdown/SVG in one
   pass; the viewer needs a separate manual smoke pass.
3. If a backend genuinely can't replicate the convention (e.g. the
   TUI has no axis labels and so can't be inconsistent about them),
   document that explicitly in the code comment.

**Why this is its own rule.** The 2026-05-16 `imagesc` bug was a SVG
fix shipped without checking HTML or the live viewer — the SVG read
right while the viewer kept rendering the original mismatch. Cross-
backend consistency for plotting is so easy to forget that it gets
its own rule.

### 10. Core functionality must be written in pure Rust

**Core** = functions, algorithms, numerics, DSP, linear algebra, anything a script-level builtin exposes as math. **Infrastructure** = graphics, plotting, terminal UI, file I/O, parsing, serialization, error formatting.

**Default rule:**

| Category | Default | Examples |
|---|---|---|
| Core (algorithms, math, DSP, numerics) | **Pure Rust, hand-rolled** | sparse solvers, FFT, filter design, Laplacian stencils, eigensolvers, special functions |
| Infrastructure | Library OK if license permits | `plotters`, `ratatui`, `ndarray`, `num-complex`, `serde`, `clap`, `toml` |

For core work, "we use a Rust crate for this" is *not* a sufficient reason on its own — even MIT-Apache pure-Rust crates count as imported algorithm code that escapes our review and our debugger. Build it ourselves unless there is a clear, written-down reason not to.

**Exception process — when a core-work library is genuinely the right call:**

If you believe a library buys enough advantage to justify pulling it in for core functionality, **do not silently add it.** Open a written trade-off study before any code lands:

```
## Trade-off study: <crate name> for <use case>

### What we'd hand-roll
- Rough LoC estimate, days of senior work, risk surface (numerical
  stability, edge cases, test burden).
- What the resulting in-tree code would look like and where it lives.

### What the crate gives us
- Specific feature(s) we need.
- Crate license, transitive dependency count, last release date, maintainer.
- Total compiled size impact (estimate via `cargo tree` and a build
  diff).
- API churn risk: how often have they bumped major versions?

### Pros of pulling it in
- Concrete time saved, concrete capability we can't reasonably build.

### Cons of pulling it in
- New dependency surface, supply-chain exposure, code we can't debug
  to the line, future migration cost.

### Recommendation
- Pull it in / hand-roll / hybrid (e.g. use crate for X, hand-roll Y).
- If recommending a pull-in, list the specific commit / version pinned.
```

File the study in `dev/plans/<topic>-tradeoff.md` and link it from the implementation PR. The user makes the call, not the agent.

**Hard limits that override even a good trade-off study:**
- No GPL / LGPL / AGPL / copyleft.
- No Fortran / C++ FFI. Pure-Rust crates only for core work.
- No "large library" — broadly, anything bringing >1 MB of compiled code or >10 transitive deps is suspect for core work and needs strong justification.
- No vendored numerical libraries that the curriculum is supposed to teach (e.g. don't import a sparse-solver crate for a curriculum that explicitly walks through how sparse solvers work).

**Why:** Core functionality is rustlab's *value proposition* — the curriculum is partly about students reading the algorithms running their physics. Vendored solvers undermine that. Infrastructure is plumbing — let mature crates handle it.

### 11. Non-trivial work ships on a feature branch via PR

`main` is a protected branch — `git push origin main` is rejected
server-side for everyone, including admins. Any new feature, new
subcommand, renderer change, or other multi-file / multi-commit work
must develop on a topic branch and land via a pull request.

**Trivial-exception list** (still OK direct to main):
- single-line typo fixes in prose,
- workspace version bumps,
- CI workflow tweaks (e.g. adding a missing apt dep, tightening path
  filters),
- `.gitignore` carve-outs.

Everything else — yes, even "just" a documentation update that
introduces a new convention — branches.

**Standard flow:**

```sh
git switch -c feature/<short-name>            # branch from main
# work, commit; reuse the usual "commit only on user approval" rule
git push -u origin feature/<short-name>
gh pr create --title "..." --body "..."       # open PR
gh pr merge --squash --delete-branch          # or merge via the web UI
```

`workflow_dispatch` runs of `validate-notebooks` from a feature branch
are encouraged before opening the PR — surface CI noise on the branch,
not on a freshly-merged main.

**Why:** the `rustlab-notebook validate` subcommand landed via 9
sequential commits directly on main in 2026-05-23, four of which had
red CI runs. A feature branch + PR would have kept main's history
clean, confined the CI noise to the branch, and given the work a
single PR-shaped review surface. Branch protection on `main` now
enforces this mechanically.

### 12. Any observable behavior change bumps the version

If a change alters what a user can observe — parse acceptance, numeric
results (even last-digit reduction-order changes), rendered plot output,
echo/printing behavior, exit codes — the workspace version must be
bumped in the same PR (or the PR must land on a version that has not
shipped in any user-visible binary yet). "Same version number" must
always imply "same observable behavior".

**Why:** the 2026-07-11 rebuild still reported 0.3.6 but had changed
parse behavior (`cache` reservation), reduction summation order, and
heatmap NaN rendering versus the June 0.3.6 build. The downstream
curriculum repo's CI drift guard (`make notebooks-check`) failed on a
clean tree, and version-pin-based workflows couldn't function
(2026-07-12 curriculum audit, issue #5).

---

## Build & Test

```sh
# Build everything
cargo build --workspace

# Run tests
cargo test --workspace

# What the cargo-test CI job runs: [profile.ci] in Cargo.toml (opt-level 2,
# debug assertions and overflow checks on); much faster for the FDTD tests
cargo test --workspace --profile ci

# Generate API docs
cargo doc --workspace --no-deps --open

# Run a script directly without installing
cargo run -p rustlab-cli --bin rustlab -- run examples/dsp/lowpass.rlab
```

### Notebook run-time budget

`make notebook-budget` (`dev/notebook-budget.py`, the `notebook-budget` CI
workflow on every PR) renders every notebook in the repo with default
settings in a release build and fails when one takes longer than 20 s
(`NOTEBOOK_BUDGET=S`). Aim for a few seconds per notebook on a 4-core
runner; 10 s is slow. A heavy setting that is worth teaching goes behind a
documented opt-in (the `preset = "quick"` / `"full"` pattern in
`patch_antenna` and `fdtd_sweep`), and the default stays fast. Do not raise
the budget to make a slow notebook pass, and do not skip cells.

### Testing dependencies

`cargo test` is the only requirement for the standard test suite. Higher-tier
checks pull in external tools — install only what you need for the targets
you run.

| Tool | Required by | macOS | Ubuntu / Debian | Notes |
|------|-------------|-------|------------------|-------|
| `rustc`, `cargo` | everything | https://rustup.rs | https://rustup.rs | mandatory |
| `octave` | `make octave-compare` | `brew install octave` | `apt-get install octave` | release-mandatory |
| `pdflatex` (TeX Live) | PDF render in `make notebooks` / `rustlab-notebook validate … -f pdf` | `brew install --cask mactex-no-gui` | `apt-get install texlive-latex-recommended texlive-fonts-recommended texlive-latex-extra texlive-pictures` | needs TS1 fonts (`cm-super`) for full Unicode coverage |
| `tectonic` | PDF render alt | `brew install tectonic` | `cargo install tectonic` | used if `pdflatex` not in PATH |
| `inkscape` | PDF render — `svg.sty` shells out to it to convert plot SVGs | `brew install inkscape` | `apt-get install inkscape` | required whenever PDF is requested |
| `markdownlint-cli2` | `make validate-notebooks` (markdown) | `npm i -g markdownlint-cli2` | `npm i -g markdownlint-cli2` | optional |
| `vnu` (W3C Nu) | `make validate-notebooks` (html, preferred) | `brew install vnu` | https://validator.github.io/validator/ | optional; alternatively set `VNU_JAR=/path/to/vnu.jar` |
| `tidy-html5` (5.x+) | `make validate-notebooks` (html, fallback) | `brew install tidy-html5` | `apt-get install tidy` | optional; macOS's `/usr/bin/tidy` is the 2006 HTML4 build and is auto-skipped |
| `chktex` | `rustlab-notebook validate` (latex) | `sudo tlmgr install chktex` (ships with MacTeX/TeX Live; **not** a brew formula) | `apt-get install chktex` | apt's chktex is standalone; macOS needs MacTeX first |
| `pdfinfo`, `pdftotext` (poppler) | `make validate-notebooks` (pdf smoke) | `brew install poppler` | `apt-get install poppler-utils` | optional |
| `qpdf` | `make validate-notebooks` (pdf structure) | `brew install qpdf` | `apt-get install qpdf` | optional |
| `verapdf` | `rustlab-notebook validate` (pdf PDF/A, only with `--pdf-a`) | https://verapdf.org/software/ | https://verapdf.org/software/ | opt-in; pipeline does not target PDF/A by default |

`rustlab-notebook validate` shells out to each linter only when it's
present and reports `SKIPPED` + an install hint for anything missing.
Pass `--require-all` to upgrade any `SKIPPED` to a hard failure — the
CI workflow at `.github/workflows/validate-notebooks.yml` uses this to
enforce a baseline toolchain.

**Quick install** for local CI parity (the three linters above:
`tidy-html5`, `chktex`, `markdownlint-cli2`):

```sh
make install-validate-deps   # detects macOS vs Linux, uses brew/tlmgr/npm or apt/npm
```

The target doesn't install the PDF render toolchain (`pdflatex` +
`inkscape`) — those are large, often already present, and skipping
PDF validation is the same option CI uses on Ubuntu runners.

### Installing the binary

`make install` works on both macOS and Linux. It installs to `~/.local/bin` by default and detects the OS to run `codesign` only on macOS:

```sh
make install                          # → ~/.local/bin/rustlab
make install INSTALL_DIR=/usr/local/bin   # override destination
# or via cargo on any platform:
cargo install --path crates/rustlab-cli   # → ~/.cargo/bin/rustlab
```

> **macOS note:** Copying a binary with `cp` invalidates its ad-hoc code signature.
> `make install` handles this automatically. If you copy the binary manually, run:
> `codesign --sign - --force <destination>/rustlab`

> **Linux note:** The build needs only a C compiler and libc headers
> (`build-essential`, or `gcc libc6-dev`) for bundled SQLite and BLAKE3.
> `rustlab-plot` uses plotters' pure-Rust `ab_glyph` text backend with the
> bundled Liberation Sans (`crates/rustlab-plot/src/font.rs`). Do not turn
> on plotters' `ttf` feature. It pulls `font-kit`, which needs
> `libfontconfig1-dev`, and without `libfreetype-dev` it compiles FreeType as
> C++ and links `-lstdc++`. That link fails under clang with
> `rust-lld: error: unable to find library -lstdc++` when the newest GCC
> directory has no `libstdc++.so`. `.github/workflows/minimal-linux-build.yml`
> builds in a bare container and rejects those crates in `cargo tree`.

### Octave numerical comparison

The repo ships a regression harness that cross-checks rustlab's math/DSP/linalg/ODE
output against GNU Octave to machine precision. Driver: `tests/octave/run_compare.sh`,
invoked via:

```sh
make octave-compare          # requires `octave` on PATH (brew install octave / apt-get install octave)
```

The target regenerates all `out*.csv` (rustlab) and `ref*.csv` (Octave) files in
`tests/octave/`, then runs both `compare.m` (19 DSP cases) and `compare_full.m`
(112+ cases covering math, stats, matrix, linalg, sparse Laplacians, sparse direct
solve, sparse eigs, geometry masks, vector calculus, real-typed elem-ops, FFT,
and a swath of edge cases — empty/single-element inputs, banker's rounding, NaN
boundaries, dynamic-range log, boundary-condition stencils, etc.). It exits
nonzero if any case exceeds its per-suite tolerance (`T_EXACT=1e-9`,
`T_FILTER=1e-6`, `T_FIRPM=1e-4`, `T_ITER=1e-4`). To add a new function, append
a `save(...)` line to `rustlab_full.rlab` and a matching `csvwrite(...)` +
`check(...)` pair to `reference_full.m` / `compare_full.m`.

**Note:** the harness uses `octave --no-gui --no-window-system` to avoid Qt
library issues on macOS Homebrew installs. If `--no-window-system` is missing,
upgrade Octave (`brew upgrade octave`).

---

## Pre-Release Procedure

Releases are cut from `main`. Every step below must pass before tagging.
Follow Workflow Rule 4: never commit, push, or tag without explicit user
approval.

### 1. Clean working tree

```sh
git status                                                # must be clean
git fetch origin && git log HEAD..origin/main --oneline   # must be empty
```

If the tree has unrelated in-progress work, pause and surface it to the user
before continuing.

### 2. Lint and format

```sh
cargo fmt --all -- --check                          # mandatory — must pass
cargo clippy --workspace --features viewer          # advisory — review output
```

`cargo fmt --check` must pass with no diff. `cargo clippy` must compile (no
hard clippy errors), but warnings are currently advisory — the workspace has
accumulated style/complexity warnings that will be addressed in a dedicated
cleanup pass. Review clippy output for anything in the `correctness` or
`suspicious` categories; those must be fixed before release even though the
overall gate is advisory. Do not silence warnings with `#[allow(...)]` just
to pass — fix the underlying issue, or add the attribute with a comment
explaining why it's the correct call (e.g. method name intentionally shadows
a std trait for API ergonomics).

Once the cleanup pass lands, tighten this step to `cargo clippy --workspace
--features viewer -- -D warnings`.

### 3. Build and test both feature configurations

```sh
cargo build --workspace                           # default features
cargo test  --workspace                           # default features
cargo build --workspace --features viewer         # with viewer
cargo test  --workspace --features viewer         # with viewer
```

All four must succeed. The viewer feature is off by default, so the no-viewer
build must stay green — if it breaks, users installing via `cargo install
--path crates/rustlab-cli` hit the failure first.

### 4. Run the performance benchmarks twice

```sh
make perf                       # first run
make perf                       # second run — rules out cold-cache noise
```

On **both** runs:

- All seven `bench_*.rlab` scripts must report `PASS`.
- All timings must be under the thresholds declared in the `AI_ANALYSIS` block
  of `perf/run_perf.sh` (`bench_builtins > 300 ms`, `bench_fft > 100 ms`, etc.).
  If a single run exceeds a threshold but the other is clean, investigate
  (thermal throttle, background load) before proceeding; do not raise the
  threshold to make a release pass.
- Numeric output must be sane: `convolve` length = `len(x)+len(h)-1`, FFT
  round-trip length matches input, scalar-loop sum Σ(1..10000) = 50005000,
  etc. A `PASS` status alone is not enough — the values must also be correct.

### 5. Run the Octave numerical comparison (mandatory)

```sh
make octave-compare             # requires `octave` on PATH
```

All cases in `compare.m` (19 DSP) and `compare_full.m` (67 math/linalg/DSP/ODE)
must pass their per-suite tolerances. Octave is a **hard requirement** for
release — if it is not installed, install it (`brew install octave` /
`apt-get install octave`) and re-run. Do not skip.

### 6. Notebook render smoke test

The notebook binary ships with every release; exercise it end-to-end so a
broken templating / KaTeX / figure-snapshot change does not slip out:

```sh
./target/release/rustlab-notebook render examples/notebooks/quick_look.md -o /tmp/nb.html
./target/release/rustlab-notebook render examples/notebooks/quick_look.md -o /tmp/nb.pdf --format pdf
./target/release/rustlab-notebook render examples/notebooks/quick_look.md -o /tmp/nb.md --format markdown
./target/release/rustlab-notebook render examples/notebooks/quick_look.md -o /tmp/nb.md --format markdown --obsidian
```

Open the artifacts and confirm code blocks, math, and plots render. The
`--obsidian` variant should additionally append an `<iframe>` to the
sibling `.html` at the bottom of the `.md`.

For an automatable version of step 6 — one that runs renders through
trusted external linters and reports a per-format PASS/FAIL — use the
`validate` subcommand:

```sh
rustlab-notebook validate examples/notebooks/                  # all 4 formats
rustlab-notebook validate examples/notebooks/ -f html,pdf      # restrict formats
rustlab-notebook validate examples/notebooks/ --require-all    # CI: missing linter → fail
rustlab-notebook validate examples/notebooks/ --report json    # machine-readable
rustlab-notebook validate examples/notebooks/ --pdf-a          # add verapdf PDF/A
rustlab-notebook validate examples/notebooks/ --keep-tmp       # inspect renders
rustlab-notebook validate examples/notebooks/ \
    --linter vnu=$HOME/jars/vnu.jar --linter chktex=/opt/bin/chktex
```

Wrapped by `make validate-notebooks` for convenience. The
implementation lives at `crates/rustlab-notebook/src/validate.rs`.
Linter selection:

| Format   | Linter (in order)                                                 |
|----------|-------------------------------------------------------------------|
| markdown | `markdownlint-cli2` → `markdownlint`                              |
| html     | `vnu` (via `$VNU_JAR` or `--linter vnu=…`) → `tidy-html5` (5.x+; macOS's 2006 HTML4 tidy is auto-skipped) |
| latex    | `chktex`                                                          |
| pdf      | `pdfinfo` + `pdftotext` (smoke) → `qpdf --check` (structure) → `verapdf` (PDF/A, opt-in via `--pdf-a`) |

Each linter shells out only when installed; otherwise the row reports
`SKIPPED` plus an install hint. Exit codes: `0` clean, `1` any FAIL,
`2` `--require-all` set and a linter is missing. This is output-side
validation; the complementary source-side linter is `rustlab-notebook
check`. For per-platform install commands for every linter (and the
PDF render toolchain — `pdflatex`, `inkscape`), see the *Testing
dependencies* table under [Build & Test](#build--test).

**Downstream projects.** Because `validate` ships in the
`rustlab-notebook` binary itself, a project that depends on rustlab
(e.g. `rustlab_em`) consumes it with no extra script vendoring:

```sh
cargo install rustlab-notebook                  # one-time per dev / CI host
rustlab-notebook validate notebooks/            # run from the downstream repo
rustlab-notebook validate notebooks/ --report json > validation.json   # CI
```

When a downstream notebook surfaces a renderer bug, file a rustlab
issue with the source `.md`, the `--report json` capture, and (for PDF
failures) the auto-preserved `<stem>.log` build log that
`compile_pdf` writes next to the output path. A character `pdflatex`
cannot set is not a bug to file: `compile_pdf` retries with a fallback
(or a `[U+XXXX]` placeholder) and warns on stderr.

**Self-test.** The linter wrappers are guarded by their own unit tests:

```sh
make validate-notebooks-self-test
# equivalent: cargo test -p rustlab-notebook --lib validate::tests
```

These exercise each wrapper against a deliberately-broken fixture
under `crates/rustlab-notebook/tests/fixtures/bad/` and assert the
wrapper reports FAIL — guarding against silent regressions where a
wrapper stops detecting real problems (wrong exit-code mapping, swapped
grep pattern, etc.).

**JSON report schema.** `--report json` emits a versioned document:

```json
{
  "schema_version": 1,
  "summary": { "pass": 33, "fail": 0, "skipped": 5 },
  "results": [
    { "fixture": "quick_look", "format": "pdf", "linter": "qpdf",
      "status": "OK", "detail": "" }
  ]
}
```

Pin against `schema_version` in downstream tooling; additive changes
keep the same version, breaking changes bump it.

**CI integration.** `.github/workflows/validate-notebooks.yml` runs
`cargo test -p rustlab-notebook --lib validate::tests` followed by
`rustlab-notebook validate examples/notebooks/ --format
html,markdown,latex --require-all` on every PR and main push that
touches the notebook crate, fixtures, or the workflow itself. PDF
validation is deliberately omitted from CI — installing pdflatex +
inkscape costs minutes per run for an artefact already exercised by
`make validate-notebooks` locally.

**Notebook source layout.** Sources live at `examples/notebooks/*.md`.
Generated files never mix with sources — `make notebooks` writes
everything into the top-level `gallery/` directory. The `.gitignore`
splits visibility:

- `gallery/<name>.md` and `gallery/plots/<name>/*.svg` are **committed**
  so GitHub displays the rendered notebooks inline. This is the primary
  entry point readers click into from the repo root README. When a
  notebook source changes, regenerate and commit the matching
  `gallery/<name>.md` plus any changed SVGs in the same commit.
  `examples/notebooks/README.md` is a notebook, so that rebuild also
  writes `gallery/README.md` from it. The copy in the tree today is
  still the hand-written toolbox index; the next `make notebooks`
  replaces it.
- `gallery/<name>.html` and `gallery/index.html` are **gitignored** —
  bulky Plotly bundles for local interactive browsing only.

See `examples/notebooks/README.md` for the directory layout and
`docs/notebooks.md` for the renderer design (incl. the
`plot_dir` / `plot_href_prefix` split shared by markdown and LaTeX).

**Notebook authoring rules for AI agents** — the canonical reference
lives in `docs/notebooks.md`. Highlights:

- **Math escaping**: `${expr}$` is math-wrap shorthand in plain text;
  bare `${expr}` inside an open `$...$` span emits the value without
  re-wrapping; `\$` is the literal-`$` escape for currency; in markdown
  tables, replace `|...|` cardinality with `\lvert ... \rvert` or the
  raw `|` will split the table cell on GitHub.
- **Callouts**: prefer GFM-native `> [!NOTE]` / `[!TIP]` /
  `[!IMPORTANT]` / `[!WARNING]` / `[!CAUTION]` blockquote syntax.
  Legacy `<!-- note -->` still parses and auto-migrates on render.
- **GFM superset**: footnotes (`[^id]`), task lists (`- [ ]` / `[x]`),
  explicit heading IDs (`{#anchor}`), and strikethrough are all on.
- **Wikilinks**: `[[Foo]]`, `[[Foo|alias]]`, `[[Foo#Section]]`,
  `![[image.png]]` parse in source; the renderer rewrites them to
  ordinary markdown links/images so the committed `book/*.md` is
  GitHub-safe and Obsidian-native.
- **Raw HTML**: HTML output keeps only attribute-free formatting tags
  (`<b>`, `<br>`, `<sub>`, `<kbd>`, `<details>`, `<summary>`, `<div>`,
  table tags, …); anything with an attribute, plus `<script>`,
  `<iframe>`, `<a>`, is shown as escaped text and HTML
  comments are dropped. Write links in markdown. A prose image
  (`![alt](file)` or `<img>` with only quoted `src` and `alt`) is copied
  into the plot directory after the path jail check and referenced from
  that copy: `plots/<stem>/prose-N.ext` in static HTML,
  `/plots/<slug>/prose-N.ext` in `notebook watch` (the page is
  `/n/<slug>`, so a bare relative `src` would 404), and
  `\includegraphics` in PDF. Any other `<img>` attribute stays escaped.
  Remote URLs are not fetched. A prose SVG is an `<img>` of the copy.
  `notebook watch` serves `/plots/` and `/raw/` with
  `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`
  and `X-Content-Type-Options: nosniff`. `--editable` refuses a save that
  adds an SVG prose image the file does not already reference, and a save
  writes only that notebook's `.md` inside the jail. Notebook file
  I/O is jailed (collection root in directory mode; `--jail-root`, or
 `rustlab.toml` `[notebook] jail_root` inside the project, to
  widen) — see `docs/security.md`.

See `dev/plans/closed/notebook_obsidian_alignment.md` for the design
rationale (which Obsidian features were adopted and which were skipped).

**PDF dependencies** (`--format pdf` only): `pdflatex` (or `tectonic`) plus
Inkscape on PATH (and graphicx / amsmath / etc. from a normal TeX Live
install). Plot SVGs are converted to PDF with a **fixed-argv** Inkscape
call before TeX runs; `pdflatex`/`tectonic` are **never** invoked with
`-shell-escape` (see `docs/security.md`). The TeX `svg` / `shell-escape`
path is gone — do not reintroduce it. Install on macOS with:

```sh
brew install --cask inkscape
# or: brew install --cask mactex-no-gui   # bundles TeX Live packages
```

If HTML renders cleanly but PDF fails, the break is usually environmental
(missing LaTeX package or Inkscape), not a code bug. Check
`/tmp/<name>.log` for the LaTeX error before touching the template.

### 7. Documentation audit

Per Workflow Rules 5, 6, and 7, every user-facing change since the previous
release must be reflected in:

- `docs/functions.md` — full function reference
- `docs/quickref.md` — must match registered builtins in
  `crates/rustlab-script/src/eval/builtins.rs`
- `AGENTS.md` — "All builtin functions" table, grammar, crate details
- `README.md` — if user-visible CLI flags, commands, or install steps changed
- REPL `help` entries — `HelpEntry` plus toolbox assignment in the
  `CATEGORIES` table of `crates/rustlab-cli/src/commands/repl.rs`

Find the previous release commit (`git log --oneline | grep -i 'bump to v' | head -1`)
and diff forward:

```sh
PREV=$(git log --oneline --grep='bump to v' | head -1 | awk '{print $1}')
git diff $PREV..HEAD -- crates/rustlab-script/src/eval/builtins.rs \
                        crates/rustlab-dsp/src \
                        crates/rustlab-script/src/eval/value.rs
```

Confirm every added builtin, DSP function, and `Value` variant has docs + REPL
help. Once `v0.1.7` is tagged, future releases can use `git diff v0.1.7..HEAD`
and tag ranges going forward.

### 8. Bump the version

The workspace uses a single version in the root `Cargo.toml`; all crates
inherit it via `version.workspace = true`, so only one file changes.

```sh
# Edit Cargo.toml → [workspace.package] → version = "0.1.X"
cargo build --workspace          # refreshes Cargo.lock with the new version
```

Stage `Cargo.toml` and `Cargo.lock` together — a lockfile mismatch will trip
CI on clones.

### 9. Commit, tag, and publish (only after user approval)

Match the existing commit-message convention in `git log`: a short imperative
summary of what is in the release, ending with `bump to v0.1.X`. Release-prep
changes (docs sync, version bump, small release-time fixes) may ride in the
same commit; unrelated feature work must not.

```sh
git add Cargo.toml Cargo.lock docs/ AGENTS.md README.md
git commit -m "<release summary>, bump to v0.1.X"
git tag -a v0.1.X -m "rustlab v0.1.X"
```

Ask the user before pushing. Then:

```sh
git push origin main
git push origin v0.1.X
```

After the tag is pushed, create a GitHub release with notes generated from
the commit range:

```sh
gh release create v0.1.X \
    --title "rustlab v0.1.X" \
    --generate-notes
```

Edit the notes if the auto-generated summary misses anything meaningful.
Attaching prebuilt binaries is optional; if attached, build them locally with
`make release` and upload with `gh release upload v0.1.X target/release/rustlab ...`.

### 10. Post-release smoke test

After the tag and GitHub release are live, install from the tag and confirm
the release binary works on a clean environment:

```sh
make install
rustlab --version                # must print the new version
rustlab run examples/dsp/lowpass.rlab   # must exit 0 with a plot
```

### Release rules (do not violate)

- **Never force push.** Not to `main`, not to a tag, not under any argument.
  If a tag was pushed incorrectly, delete the remote tag with user approval
  (`git push --delete origin v0.1.X`) and push a corrected tag — do not
  rewrite history on a shared ref.
- **Never skip hooks** (`--no-verify`) or bypass signing on a release commit.
- **Never tag a dirty tree** — every file in `git status` must be either
  committed or explicitly intended to be excluded.
- **Release-prep only in the bump commit.** Docs, version bump, and
  release-time fixes may share the commit; unrelated in-flight feature work
  must not.

---

## Crate Details

### `rustlab-core`

**Purpose:** Shared numeric types and traits. Zero internal dependencies.

**Key files:**
- `src/types.rs` — type aliases: `C64 = Complex<f64>`, `CVector = Array1<C64>`, `CMatrix = Array2<C64>`, `RVector = Array1<f64>`, `RMatrix = Array2<f64>`
- `src/logical.rs` — `LogicalArray`, a row-major grid of `0`/`1` bytes (not a bit pack). Comparisons and masks use it. `get` is one load. A release scan of 1e6 flags (about one third set), best of five: count 364 µs byte vs 92 µs packed; true-position list 1.10 ms vs 695 µs. Bytes stay, matching MATLAB's one-byte `logical`. `column_major_bytes`, `gather_column_major`, and `set_region` are the byte-copy paths behind `L(:)`, linear reads, and logical region writes (`D(t, :) = d(:)`); keep hot paths on them rather than per-element `get_column_major` / `set`.
- `src/traits/filter.rs` — `Filter` trait: `apply(&CVector)`, `frequency_response(n_points)`
- `src/traits/transform.rs` — `Transform` trait: `forward`, `inverse`
- `src/traits/decompose.rs` — `Decomposable` trait + marker traits `LuDecomposable`, `SvdDecomposable`, `CholeskyDecomposable`, `EigenDecomposable` (stubs — no implementors yet)
- `src/error.rs` — `CoreError` enum
- `src/size.rs` — `checked_elems(dims, elem_size)` rejects an array before it is allocated: the dimension product is a `u128` `checked_mul`, the count must be at most `2^48 − 1`, and the byte length must fit in `isize`. `elem_size` is the stored width (1 for a logical byte, 8 for `f64`, 16 for `C64` and for `i128` integer arrays). `F64_TWO_POW_64` is the size-argument bound used by `Value::count_from_f64` (`n >= 2^64` in `f64`, not `n > usize::MAX as f64`).
- `src/spectral_norm.rs` — matrix 2-norm as the largest singular value only. Lanczos on the smaller of `AᴴA` and `AAᴴ` (no singular vectors), at most 256 steps and a fixed entry budget. A values-only Jacobi of that Gram is the fallback only while the smaller side is at most 96; past that the Ritz value is the answer (a full Jacobi of a 512×512 Gram ran for minutes). `largest_singular_value_cancellable` polls a stop callback between steps so Ctrl+C can return [`NormCancelled`]. `norm(A)` and `norm(A, 2)` call it. Empty is 0. `NaN` and `Inf` follow MATLAB.
- `src/softmax.rs` — `exp_f64` and the softmax kernels behind `softmax`. `exp_f64`: `2^(k/128) · e^r`, a 128-entry table of `2^(j/128)` (double plus relative tail, built at compile time in double-double arithmetic by `const fn`s), degree-5 Taylor on `|r| ≤ ln2/256`, two-factor `2^k` scale so subnormal results round once; within one ulp, about 0.1% of normal results one ulp off glibc, no FMA, so the same bits on every platform. `exp_into` is the branch-free slice loop (normal-range scale from bits, exact 0 below −746, a flag sends subnormal / overflow / NaN lanes back through `exp_f64`; bit-identical to it, tested). `softmax_rows` / `softmax_cols` / `softmax_slice` work in place: max over 16 lanes with `v > m` (same value as the `f64::max` fold for softmax), each sum in the old left-to-right order with 8 rows interleaved (cols: all columns at once), divide; a row's trailing run with `x − max < −746` (causal mask) is written as 0 without an `exp`. With the same `exp` they match the scalar loop bit for bit; against the libm loop worst relative difference 4e-16. `builtin_softmax` moves a uniquely owned real buffer (a temporary argument) into the result instead of copying it. Bench: `cargo run --release -p rustlab-core --example bench_softmax`; script-level keys in `perf/small_arrays.rlab`.
- `src/matmul.rs` + `src/matmul/sme.rs` — dense products. `matmul_conj` (complex-stored operands, any strides; a real product when both are real) and `matmul_real` (real-stored operands, same kernel choice, so the same bits). On a CPU with SME and `FEAT_SME_F64F64` at a 512-bit streaming vector length (Apple M4; detected once via `sysctlbyname` and `rdsvl`), products of at least `SME_MIN_MACS` (16,384) multiply-adds run on `sme.rs`: A and B packed into 16-row / 16-column panels straight from the (complex or real) storage with raw strides, one `asm!` block from `smstart` to `smstop` with four `f64` ZA tiles per 16 × 16 block, results stored to a padded buffer, per-thread scratch buffers reused. Each element is a fused multiply-add chain in k order (tests compare against a `mul_add` reference bit for bit). `RUSTLAB_NO_SME=1` disables it; elsewhere `matrixmultiply` runs as before.
- `src/sparse_solve/` — hand-rolled sparse direct solvers (per `dev/plans/closed/sparse_solve_handroll.md`, Davis-2006). `csc.rs` defines `SparseCsc<T>` and the `SparseScalar` trait (`f64` + `Complex<f64>` impls); `ordering.rs` has `OrderingMethod` trait + `ColCountOrdering`, `IdentityOrdering`, `AmdOrdering` (basic minimum-degree; full external-degree variant is deferred); `elimination_tree.rs` builds the column elimination tree; `cholesky.rs` is the sparse Cholesky for SPD matrices (`SparseChol::factor`; two kernels behind one API, `CholKernel::{Auto, Simplicial, Supernodal}` via `factor_with` / `factor_flagged_with`: the up-looking simplicial one, and `supernodal.rs` for factors of at least 2·10⁶ flops whose supernodes average 4+ columns — relaxed supernodes, multifrontal fronts with dense blocked potrf/trsm/update on `matrixmultiply` (`SparseScalar::gemm_sub_nh`), panels in one buffer, update matrices on preallocated stacks, rayon over small subtrees and large dense blocks from 10⁹ flops, same bits for every thread count; the elimination tree is relabelled in postorder unless `OrderingMethod::postorder_allowed` is false (`IdentityOrdering`); `factor_csc()` returns a `Cow` and converts a supernodal factor on demand, dropping its exact zeros; `factor_flagged` → `PartialChol` keeps going past a failed pivot for MATLAB's sparse `[R, p] = chol`, bit-identical when nothing fails; `perm()` exposes the ordering); `lu.rs` is the Gilbert-Peierls sparse LU with partial pivoting; `singleton.rs` has `RowSingletonSplit` (rows whose only nonzero is the diagonal, the free block, the coupling block) and `ReducedChol` (Cholesky of the free block); `ordering.rs` also has `NestedDissectionOrdering` (level-set bisection on `A + Aᵀ`, leaves ≤ 64 natural) and `SpdAutoOrdering` (ND or natural by the symbolic Cholesky fill of the `A + Aᵀ` pattern, natural count capped at ND's; used for Cholesky and, since 0.3.86, LU). `SparseCsc::is_hermitian` checks the free block. `SparseMat::is_hermitian` and `SparseMat::is_spd_estimate` are pre-filter helpers used by the dispatch in `builtin_spsolve`. **End-to-end algorithm walkthrough:** `docs/sparse_solve.md` covers the dispatch chain (mode/ordering/realness resolution), the `OrderingHint` mechanism, the `SparseFactor` reuse path, and the underlying Davis algorithms with complexity and tolerance tables.
- `src/sparse_solve/ichol.rs`, `pcg.rs`, `triangular.rs` — MATLAB `ichol` (left-looking in the natural order, linked lists of each column's next row; IC(0) discards updates outside `tril(A)`, ICT drops `|L(i,j)| < droptol·‖A(j:n,j)‖₁`, `michol` adds dropped values to both diagonals, `diagcomp` scales the diagonal), `pcg` (MATLAB `pcg.m` step for step over the `PcgOperators` trait: true residual on convergence, stagnation / more-steps rules, best iterate on failure; `MatrixPcg` for a CSC `A`), and `TriangularSolve` (diagonal / lower / upper substitution; a zero diagonal gives `Inf`/`NaN`, which `pcg` reports as flag 2). `SparseScalar` gained `re`, `abs2`, `from_f64`, `is_finite`.
- `src/finance.rs` — Excel-convention `npv` / `npv_rates` (end-of-period; optional terminal at `t = n`) and MATLAB-Finance `irr` (t0 cash flow, companion-matrix roots via `dense_eig`, primary-return selection, sign-change check).
- `src/robotics.rs` — MATLAB-compatible rotations / SE(3) / serial FK / numerical Jacobian / damped least-squares IK. Quaternions are scalar-first `[w x y z]`; `quat2rotm` is Robotics premultiply / active; `quatrotate` is Aerospace passive; Euler default `"ZYX"` (radians); `rotx`/`roty`/`rotz` take degrees; Mapping Toolbox wrap endpoint rules; DH product `RotZ·TransZ·TransX·RotX`; `fkine_joints` is rotate-about-axis then translate by offset.
- `src/dense_eig/` — hand-rolled dense eigendecomposition behind `eig`, `roots`, `lqr`, `dlqr` and `care` (Golub & Van Loan ch. 7–8; Wilkinson & Reinsch). `mod.rs` dispatches on structure, scales by the largest entry, and normalises eigenvectors (unit 2-norm; complex ones rotated so the largest component is real). `hermitian.rs`: Householder tridiagonalisation, a diagonal phase that makes the tridiagonal real, implicit QL (`tql2`) — real ascending eigenvalues, orthonormal vectors. `real.rs`: `orthes` + Francis double-shift `hqr2` with back substitution — exact conjugate pairs. `complex.rs`: Householder Hessenberg + single-shift complex QR on the active block + triangular back substitution. `balance.rs`: power-of-two diagonal balancing for the two general paths. Every QR iteration deflates on the active unreduced block (block-diagonal input converges block by block) and errors instead of returning an unconverged value (symmetric QL after 30 iterations per eigenvalue; real and complex QR after 60). Tests in `tests.rs`; Octave cases in `tests/octave/` (`eig blockdiag`, `eig huge`, …).
- `src/sparse_eig/` — hand-rolled sparse eigensolvers (Saad, *Numerical Methods for Large Eigenvalue Problems*, 2011). `lanczos.rs` builds a symmetric tridiagonal `T_m` via Lanczos with full reorthogonalization for Hermitian inputs; `arnoldi.rs` builds an upper-Hessenberg `H_m` via Arnoldi for general inputs; `sym_eig.rs` extracts eigenpairs from the small dense symmetric subproblem via cyclic Jacobi rotations; `hessenberg_eig.rs` does the same for non-symmetric subproblems by calling `dense_eig::eig`. Public `eigs(A, n, which, ...)` and `eigs_gen(A, B, n, which, ...)` entry points dispatch to the appropriate path.

**Feature flags:**
- `linalg` — enables optional `ndarray-linalg` dependency for future matrix decompositions

---

### `rustlab-dsp`

**Purpose:** DSP algorithms. Depends on `rustlab-core` only.

**Key files:**
- `src/window/mod.rs` — `WindowFunction` enum: `Rectangular`, `Hann`, `Hamming`, `Blackman`, `Kaiser { beta }`. Methods: `generate(length) -> RVector`, `from_str(s, beta)`
- `src/fir/design.rs` — `FirFilter` struct + `fir_lowpass`, `fir_highpass`, `fir_bandpass` (windowed-sinc method). `FirFilter` implements `Filter`.
- `src/iir/butterworth.rs` — `IirFilter { b: Vec<f64>, a: Vec<f64> }` + `butterworth_lowpass`, `butterworth_highpass` (bilinear transform, cascade of biquad sections). `IirFilter` implements `Filter`.
- `src/convolution.rs` — `convolve(x, h)` (direct O(nm)), `overlap_add(x, h, block_size)` (FFT-based)
- `src/vector_calc.rs` — 2-D: `gradient_2d(F, dx, dy)`, `divergence_2d(Fx, Fy, dx, dy)`, `curl_2d(Fx, Fy, dx, dy)`. 3-D: `gradient_3d(F, dx, dy, dz)`, `divergence_3d(Fx, Fy, Fz, dx, dy, dz)`, `curl_3d(Fx, Fy, Fz, dx, dy, dz)`. 2nd-order central interior + 2nd-order one-sided boundaries. 2-D operates on `CMatrix` (rows index y, cols index x); 3-D on `CTensor3` (axis 0 = y, axis 1 = x, axis 2 = z). Complex inputs throughout.
- `src/rasterize.rs` — Shape rasterization masks: `rect_mask(X, Y, x0, y0, w, h)`, `disk_mask(X, Y, xc, yc, r)`, `polygon_mask(X, Y, verts)` (even-odd ray casting / PNPOLY). All take meshgrid `X` / `Y` matrices and return a `CMatrix` of `0.0` / `1.0` the same shape. Compose with element-wise math. `rect_coverage` / `disk_coverage` / `polygon_coverage(..., k)` return a real `RMatrix` area-fraction map (script: trailing `"coverage", K`, `MAX_COVERAGE_K` = 1024): K×K sub-samples per cell, cell centred on its node with width = mean neighbouring spacing (`cell_samples`, offsets `(2s+1−K)/(2K)`), each through the binary predicate, so `K = 1` is bit-identical to the binary mask. Requires a meshgrid (`meshgrid_axes`). Exact fast paths: separable counts (rect), whole-cell min/max early outs (disk), per-sub-row sorted crossings with a binary search (polygon); rows on rayon above `PAR_MIN_WORK`. Tests compare each fast path against a brute-force K×K loop bit for bit.
- `src/laplacian.rs` — Sparse Laplacian builders: `laplacian_1d(n, dx, bc)`, `laplacian_2d_bc(nx, ny, dx, dy, bc)`, `laplacian_3d(nx, ny, nz, dx, dy, dz, bc)`, `laplacian_eps_2d(eps_map, dx, dy, bc)`, `laplacian_eps_3d(eps_map, dx, dy, dz, bc)` (plus `laplacian_eps_3d_real` for a real `Array3<f64>` map, bit-identical to the complex path). The `BoundaryCondition` enum (`Dirichlet | Neumann | Periodic`) is shared across all five; the parser at the builtin layer accepts the `"dirichlet"|"neumann"|"periodic"` string form. The `eps` variants use harmonic-mean half-cell coefficients for flux conservation across material interfaces.
- `src/scpml.rs` — frequency-domain SC-PML: `laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h, dx, dy, bc)` assembles `(1/sx_e)∂x(1/sx_h)∂x + (1/sy_e)∂y(1/sy_h)∂y` on the `laplacian_2d` grid (`s_e` per cell, `s_h(j)` on the face between `j` and `j+1`; Neumann drops the outer face = `rustlab_em`'s `fdfd_tmz_pml_2d`, Dirichlet uses the boundary cell's own `s_e` on the wall face, Periodic wraps through `s_h(n)`; unit stretch = `laplacian_2d_bc`). `scpml_stretch(n, npml, sigma_max, omega, order)` returns the cell and face stretch `1 + jσ/(ω ε0)` of a polynomial profile. Not used by the FDTD code (`fdtd/cpml.rs` is the time-domain absorber).
- `src/fdtd/` — 3-D FDTD (`dev/plans/fdtd3d.md`, Phases 1–5: PEC walls, materials, PEC volumes and faces, CPML, one lumped port, near-to-far (`ntff.rs`); the E/H updates, the CPML correction, and the near-to-far phasors run on the shared rayon pool at 8,192 cells or more, bit-identical to one thread, unless `set_threads(1)`). `mod.rs`: `FdtdSim` (six flat `Vec<f64>` fields, x fastest, `idx = (k*ny + i)*nx + j`, so the inner x-loop is unit-stride), the stagger table, `cfl_dt`, `C0` / `MU0` / `EPS0`, `Component` / `Axis` / `Waveform` / `SourceKind`, `add_source` / `add_probe` (only at `steps == 0`), `slice`, and `run(nsteps, stop)` (the stop callback is polled before every step; returns `RunReport { completed, stopped }`). Step order: H update, H CPML correction (only if a face is on), H probes, E update, E CPML correction, sources and the lumped port at `steps·dt`, E probes. Tangential E on the min walls is never updated; the max-wall neighbour is read as 0. `yee.rs`: the two curl kernels. `pulse.rs`: `gaussian_pulse`. `media.rs` (Phase 2): `CellMap` (uniform or one value per cell, x-fastest), the bake to relative per-edge coefficients (`Cb = (1/eps)/(1+s)`, `Ca = (1−s)/(1+s)` only when some `sigma > 0`, `Db = 1/mu`, `s = σ dt/(2 ε0 eps)`; E edges take the **arithmetic** mean of the up-to-four cells around them, H faces the mean of two — not the harmonic mean of `laplacian_eps_*`), and the PEC edge mask (`u8` bits per cell; volume = 12 edges of each cell, face = both end nodes set, max-wall nodes count as set). PEC edges get `Ca = Cb = 0`. `set_media` / `add_pec_volume` / `add_pec_face` only at `steps == 0`; PEC may not cover a source edge. A grid with no media and no PEC bakes nothing and runs the Phase 1 vacuum rows; `yee.rs` picks per row between vacuum, `Cb` (lossless), `Ca`+`Cb` (lossy), and `Db` arms, and a coefficient of exactly 1 is the same arithmetic as vacuum. `tests.rs`: three cavity modes against the Yee dispersion relation (within 0.01 DTFT bin), CFL, bit-identical split runs, stop/partial record, energy bound, a Phase 1 golden hash (vacuum, unit media, wall PEC all match it), `1/sqrt(eps)` and `1/sqrt(eps·mu)` cavity shifts, the edge mean, lossy decay, PEC face/volume zeros, an interior PEC box at the Yee frequency. `cpml.rs` (Phase 3): `Face`, `CpmlParams`, 1-D `Profile` (`kinv`, `b`, `a`), and `Absorber` with twelve `q = −Δψ` auxiliaries. `yee.rs` is the Phase 2 curl (`update_h` / `update_e`) plus `correct_h` / `correct_e`, which apply `c·((kinv − 1)·du − q)` only inside an enabled slab. CPML off does not call the correction. `a` is the literal `0.0` when `σ = 0`, and a plain profile (`kinv = 1`, `a = 0`) returns without writing, so `sigma_factor = 0` stays bit-identical to Phase 2. Full `q` arrays when any face is on (scratch rows of length `nx` when off, not counted in `bytes`). `set_cpml` / `set_cpml_face` only at `steps == 0`; `set_media` rebakes the profiles because `dt` may have changed. `examples/bench_fdtd.rs`: Mcell/s for vacuum, PEC, dielectric, dielectric+mu, lossy, each with CPML off and on, plus a `gate` run of 8000 vacuum steps. `port.rs` (Phase 4): one series port, `J = Vg/(Z0·Area)` on every edge of the stack, gap `σ = Δ_along/((Z0/N)·Area)` added before the `Ca`/`Cb` bake, `V = −Σ E·Δ`, Ampère `I` with the curl's segment lengths (`ΔHy·dy − ΔHx·dx` for `ez`; `ex` uses `dy, dz` and `ey` uses `dx, dz`), and `s11_with` (`exp(+j ω dt/2)`, rectangular window unless Hann is asked, optional `nfft` zero-pad, pulse-tail check). A second port is refused.
- `src/viterbi.rs` — `poly2trellis` tables (state = register contents, newest bit most significant; several inputs put input 1 in the symbol's high bit and the last input's register in the state's high bits, as Octave does) and `vitdec`: scores to maximize (correlation for `unquant`, minus Hamming / level cost for `hard` / `soft`), unreachable states at `-inf`, strict `>` so ties keep the lower predecessor, decisions in a ring of `tblen + 1` rows (bit-packed when every state has two predecessors, else one byte). A window traceback stops where it meets the previous step's path (`path` ring) and reads the answer from it; the tests compare every mode, window, and decision type with a naive full traceback. The two-branch ACS loop indexes with `get_unchecked` after `Trellis::validate`.
- `src/error.rs` — `DspError` (wraps `CoreError`)

---

### `rustlab-plot`

**Purpose:** Terminal charts, HTML export, and optional viewer client. Depends on `rustlab-core` only (viewer feature adds `rustlab-proto`).

**Contour subsystem (`src/contour.rs`):** Pure-functional helpers — `marching_squares(z, x, y, level)` returns line segments per level; `auto_levels(z, n)` picks Wilkinson-style round-number values from `{1, 2, 2.5, 5} × 10^k`; `band_index(value, levels)` classifies a value into a band for `contourf`'s per-cell SVG fill. Used by `builtin_contour` / `builtin_contourf`. Storage lives in `SubplotState.contours: Vec<ContourData>` so multiple contour layers can stack on a heatmap under `hold on`.

**Vector-field overlay subsystem (`src/quiver.rs`, `src/streamline.rs`):** Pure-functional helpers for 2-D vector-field plots. `quiver.rs` provides arrow geometry (`build_arrows`, `arrow_at`, `midpoint_arrow`) with `auto_scale` keyed to the **95th percentile** of nonzero finite magnitudes (typical arrows span one nearest-neighbour cell; `build_arrows` clamps outliers to one cell × scale, so a singular sample can't blank the field); `streamline.rs` provides bilinear sampling and an RK4 forward+backward integrator with boundary clip and NaN termination. Used by `builtin_quiver` / `builtin_streamplot`. Storage lives in `SubplotState.quivers: Vec<QuiverData>` and `SubplotState.streamlines: Vec<StreamlineData>`, cleared on `hold off` but not `imagesc` / `contour`, so vector overlays stack naturally on heatmaps and contours.

**Key files:**
- `src/ascii.rs` — `plot_real`, `plot_complex`, `stem_real`, and the shared `draw_subplots(f, subplots, rows, cols)` helper used by both `render_figure_terminal` and `LiveFigure::redraw`.
- `src/contrast.rs` — WCAG 2.x pair list for a palette: `screen_checks` (HTML and watch: text 4.5:1, UI boundaries / state / focus 3:1, computed surfaces such as table head and stripe, the ⋯ button at `QUIET_BUTTON_OPACITY`, a stale cell at `STALE_CELL_OPACITY`, field borders at `FIELD_BORDER_MIX`) and `print_checks` (Latte on white paper). The builtin test and `rustlab-notebook theme check` both use it; the stylesheet reads the same constants (`theme_golden::stylesheet_paints_the_audited_values`).
- `src/theme.rs` — `ThemeColors` (33 page roles plus watch-only `shadow`, `scrim`, `banner_bg`, `banner_text`; `chrome_tokens`, `chrome_root_block`, `shadow_mix`, `field_border_css`), `ResolvedTheme`, and `intern_theme`: a theme built at run time is leaked once (equal themes dedupe) so it can be passed as `&'static ThemeColors`, and `ResolvedTheme::from_colors` returns its design tokens by pointer identity.
- `src/smith.rs` — Smith chart geometry shared by every backend: `z_to_gamma` / `gamma_to_z`, `build_grid` (frame, constant-r circles, exact constant-x arcs; the admittance grid is the impedance grid negated), `grid_labels` / `grid_labels_at` with `label_box`, `view_half_width` (pixel label margin), `circle_in_unit_disk`, and `SmithColors` (grid and label colours mixed from the theme's background and text, tested for contrast in all four themes).
- `src/file.rs` `clip_polyline` — every SVG/PNG line is broken at non-finite samples and clipped (Liang–Barsky) to the axes before it reaches plotters, which otherwise clamps off-view and `NaN` vertices onto the frame. Off-view scatter points are skipped. The terminal reuses it.
- `src/font.rs` — the plot font. plotters' `ab_glyph` backend resolves only registered families; `ensure_registered()` (called by `render_to_backend`, `render_panel_to_rgba`, `measure_px`) registers the bundled `fonts/LiberationSans-Regular.ttf` (OFL, `fonts/OFL.txt`) as `"sans-serif"`. The registered copy has `hhea` / `OS/2` ascender − descender rescaled to 1.24 × unitsPerEm so ab_glyph's em equals `size / 1.24`, the SVG `font-size` and the old `ttf` backend's em; without that, text measured ~11% wide and axes lost ticks.
- `src/live.rs` — `LiveFigure` struct implementing the `LivePlot` trait: `new(rows, cols)`, `update_panel(idx, x, y)`, `set_panel_labels(idx, title, xlabel, ylabel)`, `redraw()`. `Drop` impl restores the terminal.
- `src/figure.rs` — `FigureState`, `FIGURE` thread-local, and the multi-figure store (`FigureStore`). `figure_new()`, `figure_new_html(path)`, `figure_switch(id)` manage figure handles. Each figure tracks its own `FigureOutput` mode (Terminal, Html, or Viewer). The swap approach keeps a single active `FIGURE` workspace with inactive figures stored in a HashMap.
- `src/html.rs` — `render_figure_html(path)`: exports current FIGURE state to an HTML file that loads the vendored Plotly bundle from a sibling `assets/plotly.min.js` (written once per output directory; not a CDN, not inlined). Also provides HTML figure mode (`set_html_figure_path`, `sync_html_file`, `html_figure_active`) where `figure("file.html")` causes all subsequent plot commands to auto-update the HTML file instead of rendering to the terminal. `saveanim` HTML uses the same sibling file.
- `src/viewer_client.rs` — (feature `viewer`) thin Unix socket client for communicating with `rustlab-viewer`. Supports `connect()` (default socket) and `connect_named(name)` (named session socket).
- `src/viewer_live.rs` — (feature `viewer`) `ViewerFigure` implementing `LivePlot`, routes live plot data to the viewer over IPC. Also provides `connect_viewer()`, `connect_viewer_named(name)`, `disconnect_viewer()`, `viewer_active()`, `sync_viewer()` for routing regular (non-live) plot commands to the viewer when `viewer on` is active. Figure IDs use PID-based prefixes (`(pid << 16) | counter`) to avoid collisions when multiple rustlab processes connect to the same viewer. **Large series:** before a line, scatter, or stem is packed into `PanelUpdate`, `decimate::envelope_decimate` (`src/decimate.rs`) reduces anything longer than 8192 samples to a min/max envelope of 4096 columns (the original sample at the min and max y of each bucket, plus the run's endpoints). Peaks keep their x. Zoom in the viewer is of that envelope. Before that scan, `viewer_warn.rs` estimates wall time and peak extra memory. The priors are `SCAN_NANOS_PER_SAMPLE` 4, `ENCODE_NANOS_PER_BYTE` 2, `TRANSFER_NANOS_PER_BYTE` 1, and `RASTER_NANOS_PER_PIXEL` 12 (the raster rate is not learned). Each real send measures the envelope scan, the msgpack encode, and the socket write. `send` also includes the reply, so the transfer sample is the round trip. A half-and-half average updates a per-process scan and encode model and a per-connection transfer model (`RateModel` on `ViewerClient`; a new connection starts from the prior). Samples under `MIN_SCAN_SAMPLES` (100,000) or `MIN_RATE_BYTES` (64 KiB) update `latency_ns` only. The connect `Ping` is that first small reply, so there is no extra probe and nothing is written to disk. The next warning uses `CostRates::current`. It prints one stderr line, and the text says the figures are estimates, when the estimate is at least `VIEWER_WARN_MILLIS` (1000) or the extra memory is at least 1/8 of `MemAvailable` (`VIEWER_WARN_EXTRA_BYTES`, 64 MiB, when `/proc/meminfo` is missing). With the priors a 1e8-point line estimates 0.4 s and about 272 KiB extra (the envelope plus the message; the input arrays are already held) and stays quiet. About 2.5×10^8 samples estimates 1.0 s and warns. One 800 ms round trip makes the next 1e8-point line estimate about 1.2 s. A 1e7-point line estimates 40 ms and stays quiet. A bar, heatmap, or surface under the cap warns only when one of those gates trips; over the cap the same line says it is not sent and, for a static plot, that the figure is drawn in the terminal. The 32 MiB cap is the protocol limit, not a warning threshold. The warning is once per `sync_viewer` call. Live updates use a separate once-per-thread slot that latches only when a line is actually printed. `PlotContext::Notebook` suppresses it and does not consume the slot. The over-cap line is the terminal-fallback message, so `sync_viewer` does not print a second one. Bar charts are not enveloped. **Frame cap:** `write_msg` refuses a payload over `MAX_MSG_LEN` (32 MiB) and writes nothing. `sync_viewer` prints that size and draws the figure in the terminal without dropping the socket, then leaves the figure on the viewer. **Dead-connection recovery:** a real write/read failure (viewer closed/crashed) clears the `VIEWER_CONN`/`VIEWER_SESSION` thread-locals, resets `FigureOutput` to `Terminal`, prints `viewer: connection lost (...) — falling back to terminal rendering`, and re-renders the current figure in the TUI — subsequent plots keep using the terminal until another `viewer on`. **Abort:** `plot_abort.rs` installs a `SIGINT` handler only while a plot on this thread is in progress and stdin is a terminal (`SigintGuard` saves and restores the previous action, so a live figure's `SIG_IGN` is preserved). The handler sets an atomic. Socket writes are non-blocking, 64 KiB chunks, and `poll` waits 50 ms so Ctrl+C is noticed between chunks and while the kernel buffer is full (`std` retries `EINTR` inside `write_all`, so a signal alone does not unblock a blocking write). A half-written length-prefixed frame drops `VIEWER_CONN` only; `VIEWER_SESSION` and `FigureOutput::Viewer` stay. The next `sync_viewer` reconnects (Ping + Reset, which clears figures already on the viewer). A live figure dials again and sends `FigureOpen` for the same id, without Reset. rustlab prints `plot aborted` and returns `PlotError::Interrupted` (clean exit, no `error:` line). Aborted scans, encodes, and transfers are not recorded. Ctrl+C at the REPL prompt and during a script that is not inside a plot are unchanged. Ctrl+C on a ratatui figure (a key, because raw mode clears `ISIG`) also returns `Interrupted`; any other key still dismisses it. Local and remote are the same unix-socket write.

**Trait:** `LivePlot` (in `lib.rs`) — backend-agnostic interface for live plots. Implemented by `LiveFigure` (ratatui) and `ViewerFigure` (egui viewer). The script engine stores `Box<dyn LivePlot>` in `Value::LiveFigure`.

**Behavior:** Static plot functions enter the ratatui alternate screen, draw a braille-pixel chart, wait for a keypress, then restore the terminal. `LiveFigure` keeps the alternate screen open across multiple `redraw()` calls and only restores on `Drop`. When the `viewer` feature is enabled and `rustlab-viewer` is running, `figure_live()` automatically connects to the viewer instead of using ratatui. Neither should be called in non-TTY contexts (`render_figure_terminal` silently skips; `LiveFigure::new` returns `Err(PlotError::NotATty)`).

**Plot-output context (`PlotContext`):** Three variants — `Terminal` (default, TUI rendering), `Notebook` (silent assignments, figure snapshots for the notebook executor), and `Headless` (no TUI). Under `Headless`, `render_figure_terminal()` and `imagesc_terminal()` short-circuit, and `LiveFigure::new()` returns `PlotError::HeadlessDisabled`. The CLI `rustlab run --plot none` sets `Headless`; `rustlab run --plot viewer [--viewer-name NAME]` calls `connect_viewer()` at startup and leaves the context at `Terminal` so per-figure viewer routing takes over. The notebook/figure-snapshot and silent-assignment behaviors remain keyed on `Notebook` only — `Headless` does not inherit them.

---

### `rustlab-proto`

**Purpose:** Wire protocol for rustlab ↔ rustlab-viewer IPC. Messages are length-prefixed msgpack.

**Key types:**
- `ViewerMsg` — client→viewer messages: `FigureOpen`, `PanelUpdate`, `PanelLabels`, `PanelLimits`, `Redraw`, `Close`, `Ping`, `PanelDecor` (hide the axes and grid and draw `WireText` labels; sent only for Smith charts, after `PanelUpdate`, which resets it)
- `ViewerReply` — viewer→client replies: `Ok`, `Error`, `Pong`
- `WireSeries` — data series with `x`, `y`, `color`, `style`, `kind`, and optional `x_labels` for categorical bar charts
- `default_socket_path()` — `/tmp/rustlab-viewer-{uid}.sock` (overridden by `$RUSTLAB_VIEWER_SOCK`)
- `socket_path_for_name(name)` — `/tmp/rustlab-viewer-{uid}-{name}.sock` for named sessions

---

### `rustlab-viewer`

**Purpose:** Standalone egui plot viewer. Receives plot data from rustlab over a Unix socket and renders interactive charts with zoom, pan, crosshairs, and point readout.

**Usage:**
```
rustlab-viewer                  # default session
rustlab-viewer --name work      # named session (separate socket)
rustlab-viewer --socket PATH    # custom socket path
```

**Key files:**
- `src/main.rs` — CLI arg parsing, eframe GUI launch, `--name`/`--socket` support, startup resilience (below)
- `src/app.rs` — `ViewerApp` eframe application, drains messages from socket, renders figures in egui windows
- `src/figure.rs` — `FigureWindow` and `PanelState`, subplot grid rendering with `egui_plot`, categorical x-axis label support, per-panel header with the Home button and (when the figure has more than one panel) Expand (`home_button_id` / `expand_button_id` / `panel_plot_id` give the widgets stable Ids so headless tests can drive them). `expanded_panel` draws one subplot across the figure; `Esc` clears it. Multi-figure mode adds Fill window (`filled` pins the egui window to the screen rect).
- `src/surface.rs` + `src/surface/raster.rs` — software rasterizer for `surf`. Both sides of every finite triangle go into an RGBA image with a depth buffer (nearer depth wins). The old positive-winding cull is `Shade::CullPainter`, kept so tests can show the frames it wiped out. NaN samples are skipped. The texture handle on `PanelState` is updated in place. Roll is a view-plane rotation and does not change depth. Pitch is not clamped.
- `src/view.rs` — per-panel view state: `PanelView` (apply-limits / Home latches), `bounds_action` (when to push the script's limits), `zoom_factor_from_scroll` (wheel → zoom factor). Pure functions, unit tested
- `src/net.rs` — Unix socket listener, spawns per-connection threads, liveness check prevents clobbering an active viewer's socket
- `src/render.rs` — converts `WireSeries` to egui_plot items (Line, Points, BarChart, Stem)

**Interaction model (2-D panels):** plain scroll = zoom both axes about
the pointer (`egui_plot`'s own `allow_scroll` pan is turned *off*; the wheel
is handled in `figure.rs` via `PlotUi::zoom_bounds_around_hovered`),
left-drag = pan, and Home (the per-subplot button, the `Home` key while
hovered, or a double-click) resets the view. 3-D `surf` panels orbit on
left-drag (yaw and pitch, including through ±90°), roll on Ctrl/Cmd+left-drag,
zoom on scroll, scale Z on shift+scroll, pan on right-drag, and accept
Home as an alias for `R`. Double-click on a 3D surface toggles fullscreen
(it does not reset the camera). `F11` toggles fullscreen for the whole
viewer. The OS window opens at about 75% of the monitor
(`default_window_size`), is resizable with an explicit maximize button,
and the plot rect is `ui.available_size()` so the canvas reflows. A
multi-panel figure's Expand button (or a double-click on the panel title)
shows that subplot alone; `Esc` restores the grid. When several figures
are open they are floating egui windows; Fill window pins one to the
viewer window and `Esc` releases it. HiDPI rasters the surface at
`pixels_per_point`, with the long edge capped at 1600.

**Never re-apply `set_plot_bounds` every frame.** A panel's script limits
(`plot_limits`, `xlim`, `ylim`) go into `egui_plot`'s bounds memory only on
first show, when *changed* limits arrive over the wire
(`PanelState::set_limits` compares before re-arming the latch), and on Home
— `crate::view::bounds_action` owns that decision. The pre-0.3.7 code pushed
the bounds on every repaint, which silently undid the user's zoom one frame
later.

**Repaint model (event-driven, no polling):** the GUI never schedules
periodic repaints — an idle viewer draws zero frames (continuous repaint
burned ~10% of a core on WSLg). Each connection thread fires a `net::WakeFn`
callback after queuing a message; `main.rs` wires that callback to
`egui::Context::request_repaint()` through an `Arc<OnceLock<Context>>`
filled when the GUI comes up (the listener must start before `run_native`
so the socket binds and the duplicate-viewer check runs before a window
opens). Do not reintroduce `request_repaint_after` polling in
`ViewerApp::update`.

**Multi-instance design:**
- Multiple viewers can run simultaneously using `--name` (each gets its own socket)
- Multiple rustlab processes can connect to the same viewer — PID-based figure IDs prevent collisions
- Starting a second viewer on the same socket is blocked with a liveness ping check

**Startup resilience:**
- `env_logger` is installed at startup (default `error` level) so eframe/winit GUI
  failures print their real cause instead of being discarded; `RUST_LOG=debug` for the full trace
- If `eframe::run_native` fails within 10 s of launch, the viewer re-execs itself once
  (guarded by the `RUSTLAB_VIEWER_RETRIED` env var) — display-server startup races,
  e.g. WSLg's compositor coming up lazily on the first GUI launch after boot, resolve on retry
- A persistent failure prints troubleshooting hints (rerun, `WAYLAND_DISPLAY=` to force
  X11, missing GL/X libraries) and exits 1 instead of panicking

---

### `rustlab-script`

**Purpose:** Interpreter for `.rlab` script files and the REPL. Depends on core, dsp, and plot.

**Key files:**
- `src/lexer.rs` — hand-written lexer → `Vec<Spanned<Token>>`
- `src/highlight.rs` — span-preserving highlighter used by notebook HTML and LaTeX. Same token rules as the lexer, but keeps comments/whitespace, records byte offsets, and recovers from lex errors instead of aborting. `tokenize()` itself is not suitable for highlighting (no spans, comments dropped).
- `src/parser.rs` — recursive-descent parser → `Vec<Stmt>`
- `src/ast.rs` — `Stmt` (Assign, Expr, FunctionDef, FieldAssign, Return, Hold, Grid, Viewer, For, While, IndexAssign, ...), `Expr` (Number, Str, Var, BinOp, UnaryMinus, Call, Matrix, Range, Transpose, Field, Lambda, FuncHandle, CellArray), `BinOp`
- `src/eval/mod.rs` — `Evaluator` struct: holds `env`, `builtins`, `user_fns`, `in_function`, `profiler: profile::Profiler`; public API: `run()`, `run_script()`, `enable_profiling()`, `has_profile_data()`, `take_profile()`
- `src/eval/value.rs` — `Value` enum: `Scalar(f64)`, `Complex(C64)`, `Vector(Shared<CVector>)`, `Matrix(Shared<CMatrix>)`, `Tensor3(Shared<CTensor3>)`, `Str(String)`, `StringArray(Vec<String>)`, `Struct(HashMap<String,Value>)`, `Bool(bool)`, `Logical(LogicalArray)`, `Lambda { params, body, captured_env }`, `FuncHandle(String)`, `QFmt`, `FirState(Arc<Mutex<Vec<C64>>>)`, `AudioIn { sample_rate, frame_size }`, `AudioOut { sample_rate, frame_size }`, `LiveFigure(Arc<Mutex<Option<Box<dyn rustlab_plot::LivePlot>>>>)`, `Fdtd3d(Arc<Mutex<rustlab_dsp::fdtd::FdtdSim>>)`, `SparseFactor(SparseFactor)`, `Decomposition(Arc<Decomposition>)`, `Stdin`, `UdpPort(UdpPortHandle)` (`Arc<Mutex<UdpPortState>>` in `eval/udp.rs`), `All`, `None`. A `Value` is at most 80 bytes (`value_stays_small` test): every return, temporary, and argument moves the whole enum, so box a large payload (as `StateSpace` boxes its four matrices) instead of storing it inline.
- `src/eval/fast_hash.rs` — `FxHasher` / `FxHashMap`, a hand-rolled multiply-rotate hash (the one rustc uses) for the variable table (`Evaluator.env`) and lambda captures (`Value::Lambda.captured_env`). Names come from the script, so SipHash's flooding resistance buys nothing and it was the largest cost of a scalar loop. Rebind with `Evaluator::set_env` (overwrites the entry in place, no new `String` key), not `env.insert(name.clone(), …)`.
- `src/eval/shared.rs` — `Shared<T>`, the copy-on-write wrapper (an `Arc`) around the array in `Value::Vector` / `Matrix` / `Tensor3`, holding either complex storage or **real `f64` storage** (`Shared::from_real`, `Value::real_vector` / `real_matrix` / `real_tensor3`). Storage is never observable: `Deref` always gives the complex array, widening real storage once into a cached copy (counted as `[widen]` in `--profile`). Converted code reads `Shared::as_real` / `real_slice` first; shape queries that must not widen use `Shared::shape` / `Shared::len` / `stored_bytes` (`v.len()` derefs and widens). Cloning a `Value` shares the buffer. Writes call `Shared::make_mut` (complex; converts real storage, counted as `[promote]`) or `Shared::make_mut_real` / `get_mut_real` (stays real) once per write site and keep the `&mut` (no `DerefMut`). Build complex values with `Value::Vector(arr.into())`; take arrays out with `Shared::into_inner` (complex) or `Shared::into_real`. `RUSTLAB_COMPLEX_STORAGE=1` (or `set_real_storage` per thread in tests) makes every producer complex; `tests/storage_modes.rs` runs every example in both modes and requires byte-identical output.
- `src/eval/real_ops.rs` — binary operators on real-stored operands: array ∘ real scalar, same-shape arrays, row/column broadcasts, `*` (via `matmul_real`), comparisons. Each result is bit for bit the real part of the complex path's (tested over every operator and shape), written into an owned unique real temporary when there is one. Genuinely complex cases (`.^` with a negative base and a fractional scalar exponent) return the operands for the complex path. Also `map_with` and `transpose_f64` (32 × 32 tiles, strided side chosen like `par_transpose`). `elementwise::binop` calls it first.
- `src/eval/real_index.rs` — `Value::real_index` (reads of real-stored vectors and matrices with the complex path's positions and result shapes) and `Elems` (index vectors read as stored: run / mask / list with the complex rules). Writes into real targets are `Evaluator::try_real_index_assign` in `mod.rs`, which also accepts complex sources whose imaginary parts are all `+0.0`.
- `src/eval/builtins.rs` — `BuiltinRegistry`: `HashMap<String, BuiltinFn>` where `BuiltinFn = fn(Vec<Value>) -> Result<Value, ScriptError>`
- `src/eval/fdtd.rs` — script builtins over `rustlab_dsp::fdtd` (`Value::Fdtd3d(Arc<Mutex<FdtdSim>>)`, opaque, assignment shares the grid). Values are copied out under the lock and wrapped after it drops. `fdtd_run` / `fdtd_step` of more than one step arm `rustlab_plot::InterruptGuard`; the stop callback also reads `builtin_cancel::cancel_requested()`. `fdtd_media` / `fdtd_pec` read `Tensor3` maps (real storage without widening) into x-fastest cell vectors; a complex `eps_r` errors with the `sigma = 2πf·eps_r·ε0·tanδ` hint. `fdtd_cpml` parses a thickness plus optional `sigma_factor` / `kappa_max` / `alpha_max` / `order` / `alpha_order`, or one face name (`xmin` … `zmax`) and a thickness, and `fdtd_info` reports `cpml` as a length-6 real vector and `ntff` as the armed frequency count. `fdtd_ntff` arms the surface; `fdtd_farfield` returns `Etheta` / `Ephi` and directivity, gain, and realized gain (`NaN` without a port). `fdtd_port` adds one series lumped port (a second call names S21) and `fdtd_s11` returns a 1-port `sparameters` network (no window unless `"hann"`; `"nfft"` zero-pads; a sim call refuses an undecayed pulse, the sample form does not unless `"decay", "pulse"`); the record's `V`, `I`, and `Z0` are filled from that port.
- `src/eval/fec.rs` — `poly2trellis`, `istrellis`, `vitdec`: trellis struct ↔ `rustlab_dsp::viterbi::Trellis` (octal `outputs`), argument parsing, a real-stored row or column `code` read in place, output orientation of `code`.
- `src/eval/iterative.rs` — `pcg` and `ichol`. `pcg` is not a registry builtin (it takes handles): `call_builtin_tracked_nargout` intercepts the name, so `@pcg`, `feval`, and `[x, flag, …] = pcg(...)` all reach `Evaluator::eval_pcg`. Real inputs run as `f64`; any complex value or handle runs as `C64`. Triangular / diagonal matrix preconditioners are substituted, other matrices factored once through `sparse_auto::factor`. With `nargout < 2` it prints MATLAB's converged line (`output::script_println`) or a `warning: pcg stopped …` (stderr). `ichol` is a normal builtin returning a `SparseMat`.
- `src/eval/robotics.rs` — MATLAB-compatible rotations / SE(3) / FK / IK builtins over `rustlab_core::robotics`. Registry wrappers for wraps, `rotx`/`roty`/`rotz`, quaternions, transforms, and nargout-aware `fkine_*`. `numjac` and `ikine_dls` are evaluator-dispatched (like `pcg`) because they take lambdas / function handles; registry stubs exist so `@numjac` / help coverage stay valid.
- `src/eval/builtin_cancel.rs` — thread-local copy of `Evaluator.cancel`, installed by `call_builtin_tracked_nargout` for the duration of one builtin call, so a long builtin can notice notebook-watch preemption (`ScriptError::Cancelled`). The builtin function-pointer type is unchanged.
- `src/eval/sparse_chol.rs` — MATLAB sparse `chol` outputs: option parsing, `hermitian_from_triangle` (mirror the chosen triangle), `R = L^H` / `L` as `SparseMat`, `P` as a sparse matrix or `1×n` row.
- `src/eval/decomposition.rs` — `decomposition(A [, type])`, `Value::Decomposition(Arc<Decomposition>)`, `dA \ b` (from `linsys::mldivide`), `b / dA` for `"chol"`, `dA.Type` / `dA.MatrixSize`.
- `src/eval/line_io.rs` — `input`, `fgetl(stdin)`, `keyboard` / `dbcont` / `dbquit`, the pure-expression allowlist, and the test line queue. Notebooks and `parmap` are refused before any read. `keyboard` errors when stdin is not a terminal.
- `src/eval/elementwise.rs` — fast paths for binary operators. `Evaluator::eval_arith_binop` passes a variable that holds a Vector/Matrix as `Operand::Borrowed` (no clone) and anything else as `Operand::Owned`; two real scalars with `+ - * .* / ./` and profiling off are computed directly as `f64` (`Value::binop`'s Scalar∘Scalar arm, bit for bit — `scalar_fast_path` test); `elementwise::binop` handles array∘scalar, same-shape array∘array (`+ - .* ./ .^`) and `Matrix * Matrix`, writes into an owned temporary when there is one, and falls back to `Value::binop` for everything else. Results must stay bit-identical to `Value::binop` (the `matches_binop_bit_for_bit` / `parallel_kernels_match_binop_bit_for_bit` tests compare every operator, shape and ownership mix): the real-in → real-out imaginary zeroing is applied under exactly `binop`'s conditions, via flags gathered in the same pass. Kernels are `&dyn Fn` closures over one chunk, run by two non-generic drivers (`drive` in place, `drive_new` into a fresh buffer): the whole slice when small, rayon chunks from `PAR_MIN_LEN` (131,072) elements. The allocating driver writes each slot once and `set_len`s only after every chunk reports a full fill; a short fill panics instead of publishing uninitialised memory. `parmap`'s vector-row pack uses the same rule. Transpose counts each fully written run, and a debug bitset also rejects an index written twice. One rayon instantiation per driver, not per operator — a distinct closure handed straight to rayon costs ~10–20 KB of binary, so new parallel loops should use these drivers. Arrays not in row-major contiguous layout fall back to `Value::binop`. A product with a transposed matrix operand (`A' * B`, `A * B'`, `A' * B'`, also `.'`) never writes the transpose out: `Evaluator::eval_transposed_matmul` passes a transposed view and a conjugate flag to `rustlab_core::matmul::matmul_conj`, which reads any strides and always returns a row-major result. Also `par_block_copy` / `par_vector_copy` (indexing), `par_column_sums` (`sum(M, 1)`), `par_fill` (a new buffer filled by chunk, used by one-row `[…]` in `Value::concat_one_row`), `par_map` (scalar-function builtins via `apply_scalar_fn_promoting`; parallel from `PAR_MAP_MIN_LEN` = 16,384 elements because transcendentals cost several ns each) and `par_transpose` (32 × 32 tiles; the strided side of a tile is the one with fewer factors of two in its stride, because power-of-two strides thrash L1). `par_transpose` backs `Value::transpose_matrix` and `reshape` (`builtins::reshape_2d`: storage is row-major and `reshape` walks column-major, so it is a transpose each way, and nothing when the order is unchanged). Indexing borrows too: `Value::index_ref(&self)`, with `IndexShape` capturing the `end` sizes before the subscripts are evaluated. So does transpose (`Evaluator::eval_transpose` → `Value::transpose_ref` / `non_conj_transpose_ref`); `Value::transpose_matrix` writes the result in standard row-major layout in 32 × 32 tiles. Keep results row-major: `m.t().mapv(..)` / `m.t().to_owned()` produce column-major arrays, which `as_slice()` rejects, so every later fast path would fall back.
- `src/eval/toml_io.rs` — TOML import/export: `save_toml()`, `load_toml()`, and `Value ↔ toml::Value` converters
- `src/eval/csv_table.rs` — `readtable` / `writetable` for CSV with a header row (RFC 4180 quoting, `makeValidName`, missing → `NaN`); returns/accepts `Value::Table`
- `src/eval/udp.rs` — `udpport` subset over `std::net` only (`read` / `readline` / `configureTerminator` / `flush` / `udpclose`); default bind `127.0.0.1`
- `src/eval/profile.rs` — `Profiler` struct (opt-in, zero overhead when disabled); `print_report()` prints table to stderr
- `src/path_jail.rs` — thread-local `PathJail { root, base }` + `PathJailGuard`; `check_path` lexically normalises `..`, canonicalises the existing prefix, and requires the result under `root`. Relative paths resolve against `base` (not the live cwd). Unset outside notebooks, so REPL / `rustlab run` are no-ops. Consulted by `run`, `load`, `save`, `readtable`, `writetable`, `savefig`, `saveanim`, `figure("….html")`, `whos`, `sparameters` (a filename), `cache enable` (including the default `.rustlab/cache.db`, and only after opt-in via `--cache` / rc / typed interactive REPL enable — otherwise `cache_enable` returns before `check_path`; `--no-cache` never opens), and `cache add file`. `parmap` installs the calling thread's jail and plot context on each worker task and restores them when the task ends.
- `src/lib.rs` — public entry points: `run(source)`, `run_profiled(source)`

**Pre-populated environment constants:** `j = Complex(0,1)`, `i = Complex(0,1)`, `pi = 3.14159…`, `e = 2.71828…`, `Inf = f64::INFINITY`, `NaN = f64::NAN`, `true = Bool(true)`, `false = Bool(false)`, `stdin` (the `fgetl` handle)

**`BUILTIN_CONSTS`:** These constant names (`i`, `j`, `pi`, `e`, `Inf`, `NaN`, `true`, `false`, `stdin`) survive `clear_vars()` — they are re-inserted automatically so the REPL never loses them. `ans` is not one of them: `clear` removes it. A user-function scope is seeded from this same list, so `true` and `false` are defined inside a function and inside a `parmap` task that calls one.

**How `Call` nodes are evaluated:** At eval time, if the name exists in `env` as a `Vector`, `Matrix`, `Tuple`, `Str`, or sparse variant, it is treated as 1-based indexing. A single index binds `end` to the element count (column-major on a matrix, so `M(end)` is the last element). Two indexes bind `end` per axis, on both read and write, so `M(end, end)` is the corner. String indexing returns a string: `s(3)` → single char, `s(1:5)` → substring, `s(:)` → full copy. If the name holds a `Lambda`, it is called with its captured environment. Otherwise it is a `BuiltinRegistry` call.

**Lambda / anonymous functions:** `@(x, y) expr` creates a `Value::Lambda` whose `captured_env` is the free variables of the body (see `free_vars.rs`), snapshotted by value at creation, plus the built-in constants present in that environment. Nested lambdas add their free names, minus their parameters. `end` is not a free variable; indexing binds it at the call. A dynamic `feval` (non-literal target), including inside a nested lambda, and a handle whose target is `feval`, still clone the whole environment. Referenced arrays are shared with the workspace, not copied (copy-on-write, `eval/shared.rs`). `@name` creates a `Value::FuncHandle` that calls the builtin or user function of that name and does not consult a same-named workspace variable (`dispatch_func_handle`). If `name` holds a lambda at creation, `Expr::FuncHandle` clones that lambda instead, so `g = @f` keeps it. `arrayfun(f, v)` maps any callable over a vector, returning a `Vector` (all scalar outputs) or a `Matrix` (all vector outputs of equal length). `feval("name", args...)` calls a function by string name.

**Profiling:** `profile(fn1, fn2)` inside a script enables selective tracking of named functions. `profile()` with no args tracks all calls. `profile_report()` prints a mid-script report to stderr. `--profile` CLI flag (on `rustlab run`) tracks all calls without modifying the script; `--profile=ops` (needs the `=`) also records operator rows. `Profiler` keeps a frame stack: every profiled call (user function, named lambda, builtin, `arrayfun`, `parmap`) records inclusive time (outermost activation only, for recursion) and self time (minus profiled children). Pseudo-rows: `[top-level]` (time outside any call, so self times sum to wall time; omitted with a whitelist), `[matmul]` (always; In/Out are the stored bytes of the operands and the product, so Mbit/s is the multiply's throughput, including `A' * B`), `[widen]` / `[promote]` (real-storage conversions from `shared.rs`'s per-thread counters, read as deltas when the profiler takes stats; time in Total only, since it is inside the caller's self time), and with ops `[+]`/`[.*]`/…/`[transpose]` (same operand/result bytes) and `[index]`/`[index-assign]` (time only, In/Out stay 0) (`enter_op`/`exit_op`; the `IndexAssign` arm body lives in `exec_index_assign` so one frame covers it). `parmap` workers get `Profiler::for_worker()`; each task's rows come back in `ParmapOutput.profiles` and merge as `parmap:<name>` rows with `parallel = true`, excluded from `TOTAL`. In-script `profile()` reports at script exit (`Evaluator::print_profile_report`, called by `rustlab run`). Zero overhead when disabled.

**Adding a new builtin function:**
1. Write `fn builtin_foo(args: Vec<Value>) -> Result<Value, ScriptError>` in `src/eval/builtins.rs`
2. Add `r.register("foo", builtin_foo);` in `BuiltinRegistry::with_defaults()`
3. No parser or grammar changes required

---

### `rustlab-config`

**Purpose:** User-global settings loader. Leaf crate — `toml` + `thiserror` only.

**Key files:**
- `src/lib.rs` — `load()` / `load_from_paths()` / `parse_toml()`. Project config: `find_project_config(start, home)` walks up to the nearest `rustlab.toml`, stopping at `home` and at the first directory with a `.git` entry, directory or file (each checked, never its parents); `load_project` / `parse_project_toml` read `[notebook] theme`, `[notebook] theme_dir` (refused when it leaves the project root, symlinks included), `[notebook] jail_root` (`project_jail_dir`: relative only, an existing directory whose canonical path is at or below the canonical project root; `..` out, absolute, empty, and symlink-out values are `ConfigError::Invalid`), and `[notebook] file_browser` (bool; `false` drops the collection file browser, CLI `--file-browser` / `--no-file-browser` override it) into `ProjectConfig`; other keys are `unknown_keys`. `is_theme_name` is the shared theme-name grammar (`[a-z0-9][a-z0-9_-]*`, at most 64 bytes). First existing file wins: `$XDG_CONFIG_HOME/rustlab/config.toml`, else `~/.rustlabrc`, else built-in defaults. Unknown keys are collected (callers warn once); invalid values return `ConfigError::Invalid` with path + key, except `[notebook] code`, which warns (`LoadedConfig::warnings`) and falls back to open. v1 schema: `[display] format`, `[plot] theme` (`mocha`|`macchiato`|`frappe`|`latte`, aliases `dark`/`light`) / `default_axis`, `[notebook] theme` (a builtin, stored canonical, or any theme-file name; `notebook_theme()` returns the name, falling back to `[plot] theme`, then mocha) / `code` (`open`|`collapsed`) / `git_diff` (bool, default false; enables `watch` git comparison), `[repl] history_limit` / `history` (bool, default true; `false` skips the history file), `[viewer] auto_connect` / `name`, `[cache] enabled` (bool, default false; `true` lets `cache enable` create `.rustlab/cache.db`. CLI `--cache` / `--no-cache` on `run`, `repl`, `render`, and `watch` override it).

- `src/site.rs` — `rustlab.toml` `[site]` (`SiteConfig`: `brand`, `nav`, `footer`, `stylesheets`) and the closed URL grammar shared with the notebook crate: `check_site_href` (`http(s)://host…`, relative, root-relative, `?`, `#`; refuses other schemes, `//host`, whitespace, quotes, `<>`, backslash), `check_stylesheet_url` (same, no fragment), `stylesheet_origin` (lowercased `scheme://host[:port]` for CSP), `check_site_text` (no control or bidi characters). Errors name the key (`site.nav[2].href`).

Consumed by `rustlab-cli` (REPL / `run`) and `rustlab-notebook` (render/watch `-t` default). Process-wide plot theme / axis / number-format defaults are applied at those binary entry points — `Evaluator::new()` is not changed for library callers.

### `rustlab-cli`

**Purpose:** Binary crate. Wires clap subcommands to the other crates.

**Key files:**
- `src/main.rs` — calls `Cli::parse().execute()`
- `src/cli.rs` — `Cli` struct with `Option<Commands>` (None → REPL)
- `src/commands/repl.rs` — interactive REPL using `rustyline`; persistent `Evaluator` across inputs
- `src/commands/run.rs` — reads a file, calls `rustlab_script::run`. Supports `--profile` and `--plot {tui|none|viewer} [--viewer-name NAME]` (see `PlotContext` note under `rustlab-plot`).
- `src/commands/filter.rs` — `fir` and `iir` subcommands
- `src/commands/convolve.rs` — reads CSV signals, calls `convolve` or `overlap_add`
- `src/commands/window.rs` — generates window, prints values, optional `--plot`
- `src/commands/plot.rs` — reads CSV, dispatches to plot functions
- `src/commands/docs.rs` — `rustlab docs` subcommand. Surfaces the REPL's `HELP` array and `CATEGORIES` toolbox table (`pub` items in `commands/repl.rs`) from the shell. Forms: `docs` (list-all grouped by toolbox), `docs <name>` (detail), `docs <toolbox>` (single-toolbox list — e.g. `docs dsp`, `docs rf`), `docs <subcategory>` (cross-toolbox subcategory match), `docs --search <q>` (substring match over names+briefs), `docs --json` (machine-readable dump with `toolbox` + `subcategory` fields). Unknown topic exits non-zero with a "No help found" message. Tests in `tests/docs.rs`.

- `src/commands/remote.rs` — `rustlab remote <host>` (compiled only with `--features viewer`, which `make install` uses): checks the local viewer answers a Ping, then execs `ssh -t -o ExitOnForwardFailure=yes -R <remote>:<local> <dest> <script>` where the remote socket is a fresh `/tmp/rustlab-fwd-<pid>-<hex>.sock` per session and `<script>` exports `RUSTLAB_VIEWER_SOCK`, installs an EXIT trap that removes the socket, and runs `--command` (default `rustlab repl --viewer`). No probe of the remote; uniqueness makes stale sockets harmless. `--print` renders the argv and contacts nothing; `--remote-socket`, `--ssh-opt` (hyphenated values allowed), `--no-check`. Guide: `docs/remote-viewer.md`; tests in `tests/remote_viewer.rs` (mock viewer + relay; viewer-feature builds only), plus an opt-in real round trip — `RUSTLAB_SSH_LOOPBACK=1 cargo test -p rustlab-cli --features viewer --test remote_viewer` starts a throwaway user-level sshd on a loopback port with temp keys, runs `rustlab remote 127.0.0.1` against the mock viewer, and checks the forwarded socket is `srw-------` during the session and gone after it. REPL startup viewer routing — `--viewer` / `--viewer-name` over rc `[viewer] auto_connect` / `name` (`repl::viewer_startup_choice`) — shares `run::apply_plot_mode`; `run::rc_viewer_name` drops the rc name whenever `RUSTLAB_VIEWER_SOCK` is set, because named sessions ignore that variable and would bypass a forward.

**Default behaviour:** `rustlab` with no arguments starts the REPL. An unclosed `while`, `if`, `for`, or `switch` continues at `.. ` until `end`. Ctrl-C or Ctrl-D during that continuation abandons the buffer and stays at `>> `. Ctrl-D at `>> ` still quits. History is `~/.rustlab_history`, mode 0600. `[repl] history = false` or `RUSTLAB_NO_HISTORY=1` skips load and save (the environment variable wins). `input` and `fgetl` lines are not recorded; `keyboard` lines are. `run file.rlab` in the REPL, and the `run` statement when the path jail is unset, use the script directory as the working directory for that run and then restore the previous directory. A notebook jail does not change the directory.

### `rustlab-notebook`

**Purpose:** Library + binary crate. Renders Markdown notebooks with \`\`\`rustlab code blocks into self-contained HTML, LaTeX, or PDF.

**Key files:**
- `src/lib.rs` — public API: `cmd_render`, `cmd_render_dir` (accepts optional `index_title`), `Format`, `NotebookNav`, `generate_index_html` (accepts an `index_body_html: &str`); contains `render_output` (per-format dispatch) and `plot_layout_for` (canonical `plots/<stem>/` rule shared by markdown + LaTeX)
- `src/main.rs` — thin CLI wrapper (`rustlab-notebook render`)
- `src/parse.rs` — parse notebook markdown into `Block` enum (Markdown / Code / Mermaid / Callout / Exercise / Solution)
- `src/comments.rs` — Obsidian `==highlight==` / `%%comment%%` scanner, HTML margin notes, LaTeX `\hl` / `\marginpar`, `check` W006–W012, and the `watch --annotate` splice. The watch page hashes and locates the raw `.md` bytes (`POST /annotate` compares `If-Match` and `expect` to the file on disk, not the text left after `strip_render_artifacts`). The margin column defaults to 14rem (`--rl-cm-col`). A handle outside `<main>` drags it (10rem to 40% of the viewport, arrow keys, double-click resets, `localStorage` key `rl-cm-col-px`) or collapses it to a numbered strip; under 800px and with Comments off the column is still 0. `rustlab-notebook strip` unwraps highlights and deletes comments (stdout unless `--in-place` or `-o`; code fences unchanged; symlinks refused). `clean` removes rendered artifacts only. `CommentHeader.state` is reserved for a later reviewed/accepted flag and is always `None`. See `docs/notebooks.md` § "Highlights and comments" and `dev/plans/notebook_comments.md`.
- `src/execute.rs` — execute code blocks through `Evaluator`, produce `Rendered` blocks
- `src/render.rs` — HTML rendering with themed CSS (`:root` `--rl-*` tokens from `ThemeColors`). `` ```rustlab `` source cells are highlighted by `rustlab_script::highlight` into escaped `<span class="syn-*">` (classes styled from `ThemeColors.syn_*`). Prose fences tagged `bash`, `python`, `toml`, `yaml` (or `yml`), or `text` share that frame (`fence_hl.rs`): bash, python, toml, and yaml get the same token colors (comments, strings, keywords, numbers, and for toml/yaml also bare keys and punctuation) and `text` stays uncolored on the output background, with a small language label. TOML and YAML fences are display-only. HTML, watch, and PDF all use it. Source, printed output, and errors share `<div class="rl-cell">` (accent left rule from `ThemeColors.accent_primary`); a failed cell adds `rl-cell-error` so the rule uses `error-text`, keeps `<pre class="error">`, and is anchored `id="rl-error-N"` (failures in document order). The top bar links the first one with an `rl-errors` chip (`1 error` / `N errors`) only when the count is positive. The source alone is `<details class="rl-src">` (with `open` when the resolved initial state is open, and always when that cell errored) so it can collapse while output stays visible. Initial state: cell `<!-- code: open|collapsed -->`, else frontmatter `code:`, else `~/.rustlabrc` `[notebook] code`, else open; an error overrides a collapse. `<!-- hide -->` omits the disclosure. Plots and animations are siblings and stay full width. `notebook watch` reuses this HTML, so live updates keep the wrapper. LaTeX ignores the fold.
- `src/server/` — interactive `watch` server (axum + WS; see the Interactive `notebook watch` and Notebook Cell Execution plan rows); `server/cell.rs` holds the ▶ Run / inline-cell UI. `server/fileset.rs` resolves the positional paths into a `WatchSet` (`Single`, `Dir`, or `Files { root, files }` for `watch a.md ch2/b.md demo.rlab`): every missing path named, a directory among files refused, only `.md` / `.rlab`, duplicates (by canonical path) served once, root = deepest common ancestor. Before that, `expand_watch_args` expands quoted glob arguments with a hand-rolled matcher (no crate): an argument with `*`/`?`/`[` that is not an existing path becomes its sorted `.md`/`.rlab` file matches, in place; `**` is any number of folders; wildcards skip hidden names unless the segment starts with `.`; a `**` walk skips `target`, `node_modules`, and symlinked folders (`DirEntry::file_type`, no follow); no match is an error naming the pattern. `build_set_state` treats a file set as a directory whose listing is the named files in command-line order (identities relative to the root, drawer tree, `/` listing, no `index.md` body; a named `index.md` is a page and `LinkMode::Server` maps a link to it to `/n/index`, not `/`). `default_jail_root` keeps each file's own directory as its jail (the ancestor is only a naming root), `render_loop::watch_targets` watches each file's folder non-recursively, and the browser opens `fileset::initial_path` (the first file). A `.rlab` page (`fileset::is_script`) is built as blocks — an escaped H1 with the file name plus one code cell — never parsed as Markdown, and renders with editing, annotate, and git diff off; its URL keeps the extension (`/n/demo.rlab`, resolved in `http::resolve_watch_page`). Watch reuses the HTML highlighter; cell and source-pane editors stay plain CodeMirror. The cell editor is inserted inside `details.rl-src`, so it shares that indent. A disclosure the reader has toggled is restored by executable ordinal (`srcToggle` map of open/closed) after a live update; cells they have not touched take the new HTML's initial state. Revealing a disclosure that holds the editor refreshes CodeMirror. Opening the editor expands the disclosure.
- `src/gitdiff.rs` — `watch` git comparison, off unless `--git-diff` or `[notebook] git_diff`. `resolve_compare` maps the query (`?changes=` presets, or the 0.3.12 `?diff=` / `?base=`) to a `Compare`; `present` stamps a copy of the working-copy HTML, or rebuilds `<main>` from source when both sides are refs. Units are one per code / mermaid / widget / callout block and one per top-level markdown element of a prose run (`render::prose_parts`); an LCS over unit fingerprints pairs same-kind units as modified. Marked elements carry `rl-dx rl-dx-add|mod|del` plus `data-rl-dx` / `data-rl-where` for the client's change list. `changes_json_if` backs `GET /git/changes` (per-preset counts). Dashed plumbing binaries only (including `git-merge-base`), in-process name-status, config and env overrides, ownership check with no `safe.directory` bypass, no shell, no fetch. `GET /git/refs` lists branches, tags and commits (with dates) when git is on.
- `src/worddiff.rs` — word-level marks for the git diff: prose / code tokenizer (math, inline code, links, escapes kept whole; `"…"` strings whole in code), token LCS with kept-space joining, survival ratio (`MIN_SURVIVAL` 0.5), the merged source with private-use marker pairs, and `markers_to_html` (refuses unbalanced markers).
- `src/srcdiff.rs` — the `?view=source` unified `.md` diff: patience anchors (lines unique to both sides) plus a bounded Myers diff (`line_diff`), hunks with 3 lines of context named after the nearest heading outside fences, word marks inside paired changed lines.
- `src/theme_file.rs` — theme files: `parse_file` (closed value grammar; `[dark]`/`[print]`/`[plot]`/`[table]` refused as later phases), `resolve(name, &ThemeSearch)` (builtins, then project `themes/` or `theme_dir`, then `$XDG_CONFIG_HOME/rustlab/themes`; symlink out refused), `load_path` (`--theme-file`), `list`, `RESERVED_NAMES`, cycle errors with the chain. `LoadedTheme::contrast_failures` uses `rustlab_plot::contrast::screen_checks`.
- `src/theme_select.rs` — `select_default` (flag > `rustlab.toml` > rc > mocha), `activate` (builtins return their static so output stays byte-identical; file themes are interned; contrast warns once per theme or errors under `ContrastMode::Error`), a process-wide `ThemePolicy` installed by `main`, and `for_source`, which `render_output`, `cmd_render_json`, and the watch render call to apply frontmatter `theme:` unless a flag forced the theme. Also `cmd_theme_list` / `cmd_theme_show` / `cmd_theme_check`.
- `src/render_latex.rs` — LaTeX rendering (also used to drive PDF compilation in a tempdir). LaTeX/PDF are always Catppuccin Latte on white paper; `-t` does not theme them. Rustlab source cells use `\textcolor` + `escape_latex` inside a breakable `tcolorbox` (no `minted`, no shell-escape). Printed output and errors use `fvextra` (`breaklines`, `breakanywhere`) in their own breakable panels, with a mauve left rule and a small `rustlab` label above the source. Markdown tables are an `xltabular` (page-breaking `tabularx`) at `\linewidth`, not indented, with a header rule, hairlines between body rows, and zebra stripes blended from the painted text color. Breakable inline code keeps a cell from painting over the next one. Headings are unnumbered and colored via `sectsty`. Callouts and exercises are cards. `<!-- grid: N -->` is a row of minipages (capped at 4). Mermaid figures use `float`'s `[H]`. The panels break across pages.
- `src/render_markdown.rs` — GitHub-flavored Markdown rendering with inline SVG plots. A code-cell error is a `> [!CAUTION]` callout (`gfm_callout`, shared with authored callouts) plus `<!-- rustlab:error cell=N -->` inside the output sentinels (`N` is the 1-based rustlab code cell; mermaid does not count). Printed stdout stays a ` ```text ` fence. The marker is stripped with the output region and is not an authoring `%%` comment.
- `src/mermaid.rs` — pure-Rust SVG rendering of ` ```mermaid ` blocks via `mermaid-rs-renderer` (gated behind the default-on `mermaid` Cargo feature). Colours come from the render theme (`mermaid_theme` maps roles into the crate's `Theme`: nodes `bg_secondary` / `border_subtle`, text `text`, edges `text_dim`); gantt additionally uses `accent_primary` as the series base, a 16 px font, a ~42-character label wrap with fast text metrics (long names wrap onto a second line; row height grows so labels do not collide), and viewBox padding so bars/ticks are not clipped. `clear_canvas` makes the bare canvas `<rect>`s transparent for non-gantt diagrams; gantt keeps the opaque theme background so translucent section bands composite correctly in PDF. `fixed_palette` remaps colours the crate hard-codes (timeline / quadrant / mindmap pastels, grid lines). LaTeX passes Latte; gantt figures use full `\linewidth`. BLAKE3 cache keyed by source, mapped theme, and gantt layout knobs (plus `CACHE_VERSION`) under `plots/<notebook>/.cache/`. Wraps the upstream call in `catch_unwind` so a 0.2.x crate panic falls back to verbatim source instead of tearing down the render. Example: `examples/notebooks/mermaid_gantt.md`.
- `src/pdf_compile.rs` — engine selection (`pdflatex` → `tectonic`, never `-shell-escape`) and the fixed-argv Inkscape SVG→PDF pass that runs before TeX for both `--format pdf` and `--format latex`. Failures carry Inkscape's stderr tail. Also the Unicode safety net used by `lib::compile_pdf`: `rejected_unicode` parses `(U+XXXX)` out of the build log, `unicode_fallback` / `fallback_declarations` produce `\newunicodechar` lines (LaTeX macro or a visible `[U+XXXX]` placeholder), `insert_declarations` splices them after `\usepackage{newunicodechar}`. `compile_pdf` runs the engine; on a Unicode rejection it runs one diagnostic pass without `-halt-on-error` to collect every rejected code point, declares them all, and compiles once more (three runs at most). `compile_pdf`, `render_output`, `cmd_render` and `cmd_render_dir` return `Result<(), String>` instead of calling `process::exit` — directory renders report each failing notebook, keep going, and exit 1 at the end; the watcher's `cmd_render_cached` logs and continues.
- `src/server/auth.rs` — loopback `Host` (every request) and `Origin` (`POST /save`, `POST /annotate`, WS upgrade) checks, CSP header builder, and the per-process CSP nonce. The nonce is stamped at render time by `render::render_html_nonced` / `ws::inject_ws_client_nonced` / `page::inject_chrome_nonced` / `cell::inject_cell_client_nonced` on rustlab's own `<script>` tags only — never by post-processing served HTML. Rendered pages contain no inline `on*` handlers (the CSP has no `'unsafe-inline'` for scripts); KaTeX init and the sidebar toggle are wired from a nonced init script in `<head>`. The page policy also has `worker-src 'self' blob:` and `'unsafe-eval'` on `script-src` so vendored Plotly 2.35.0 can open a blob worker and so regl can compile a `scattergl` draw command with the `Function` constructor. `style-src` stays `'self' 'unsafe-inline'` (no `blob:`). The nonce and `'strict-dynamic'` are unchanged. See `docs/security.md`. Notebook-file responses (`GET /plots/…`, `GET /raw/{slug}`) use `USER_FILE_CSP` (`default-src 'none'; style-src 'unsafe-inline'; sandbox`) plus `X-Content-Type-Options: nosniff`. Vendored `/assets` get `nosniff` only. The page CSP is separate and does not include `sandbox`.
- `src/site.rs` — site chrome for HTML pages: `SiteChrome` (brand, nav, footer text, stylesheets, trusted `header_html` / `footer_html`), `resolve` (`[site]` then `--header-html` / `--footer-html` / `--stylesheet`; fragments read through `rustlab_script::path_jail::check_under_root`, ≤ 256 KiB), process-wide `install` / `current` with a thread-local `SiteGuard` for tests. `render_html` and `generate_index_html` read `current()`: brand + nav (plus a `<details class="rl-site-menu">` copy for ≤ 768px) at the start of `<header class="topbar">`, `<link>`s after `</style>`, the header in a fixed `.rl-site-header` (`--rl-site-header-h` is added to `--topbar-h`), the footer fragment before `</main>`. Relative URLs are rebased with `href_between` on static nested pages. The default chrome adds nothing (pages byte-identical). Watch `html_response` uses `auth::csp_header_with_styles` with `SiteChrome::style_origins()` (style-src only).
- Raw HTML in prose goes through `render::sanitize_html_fragment` (attribute-free allow-list, comments dropped, everything else escaped) and `render::sanitize_dangerous_urls`; the directory `index.md` body uses the same pipeline. A safe prose `<img src alt>` is stashed before that sanitiser, copied by `prose_media::ProseAssets` into the plot dir (same jail as PDF), and restored as an `<img>` whose `src` is the copy. SVG prose images stay `<img>` (the file is not inlined and is not an `<object>` / `<embed>` / `<iframe>`). `POST /save`, cell save, and `POST /annotate` (including undo) call `prose_media::introduces_svg_prose_image` and refuse a result that adds an SVG prose reference the on-disk file does not already have; `http::notebook_md_target` refuses a write unless the path resolves to a `.md` file inside the jail (annotate uses the notebook directory when `jail_root` is unset). Path jail: `execute::JailRootGuard` (thread-local; collection root in directory mode, `--jail-root` override) feeds `rustlab_script::PathJailGuard`, whose `base` is the notebook directory captured at execute time so relative paths never depend on a later cwd move. See `docs/security.md`.

**Theme support:** `--theme` / `-t` accepts Catppuccin builtins `mocha`, `macchiato`, `frappe`, `latte` plus aliases `dark`→mocha and `light`→latte (default mocha), or a theme-file name; `--theme-file PATH` loads a file. Precedence: flag > frontmatter `theme:` > `rustlab.toml` `[notebook] theme` > rc > mocha (see `theme_select.rs`). Palettes live in `rustlab-plot/src/theme.rs` (`Theme` / `theme_colors` / `ThemeColors`) and are shared with plots. Backgrounds stay the stock Catppuccin tokens; a font role that misses WCAG AA 4.5:1 on a surface it is actually painted on is lightness-nudged (hue kept), so two roles that share a stock swatch can diverge. HTML emits `:root { --rl-*: … }` from `ThemeColors::css_custom_properties` and prefers `var(--rl-…, <literal>)` in the stylesheet. HTML `color-scheme` follows background luminance (`ThemeColors::is_dark`), not pointer identity; LaTeX/PDF are always Latte on white paper whatever `-t` says. Without `-t` the theme comes from `~/.rustlabrc` `[notebook] theme` (then `[plot] theme`, then mocha); the rc keys accept the same names (`rustlab_config::ColorTheme`) and map through `rustlab_plot::parse_theme`, so there is one name table.

**Multi-plot blocks:** Each `savefig()` call inside a code block captures a separate `FigureState` snapshot (via `rustlab_plot::push_notebook_figure_snapshot`, hooked into `render_figure_file` when `PlotContext::Notebook` is active). If a block plots but never calls `savefig()`, a single final snapshot is taken. `Rendered::Code.figures` is a `Vec<FigureState>`.

**Math protection (`render::protect_math` / `restore_math`):** CommonMark consumes `\\` → `\`, which would destroy LaTeX row separators inside `$$...$$` (e.g. matrix `\\` row breaks would collapse). Before calling `pulldown-cmark`, both the `Markdown` and `Callout` branches stash math spans (`$$...$$` and KaTeX-strict `$...$`) under Unicode private-use placeholders, then restore the originals after `push_html`. Authors write standard LaTeX (`\\`, `\$`, `\begin{pmatrix}…\end{pmatrix}`) — no double-escaping. Code fences and inline code spans are skipped, and `\$` escapes are honored. **Currency safety (HTML output):** `restore_math` rewrites each stashed span's delimiters to `\(…\)` (inline) / `\[…\]` (display) via `to_katex_delimiters`, and the client KaTeX auto-render (`render.rs` static `onload` + `server/ws.rs` live re-render) registers **only** `\(`/`\[` — never bare `$`. The server alone decides what is math (`protect_math`'s `find_inline_close` rejects a close `$` followed by a digit, so prose like `$260 … $65` isn't a span); keeping `$` out of the client delimiters stops the browser from re-pairing those dollar signs and typesetting currency as math. Authors still write `$…$`/`$$…$$` in source. (This is HTML-output only; the `--format markdown`/GitHub path uses GitHub's own KaTeX, where `\$`-for-currency still applies.)

**Silent assignments:** Under `PlotContext::Notebook`, the `Evaluator` suppresses assignment echo (via `echo_enabled()`). Only bare expressions, `print()`, and `disp()` produce visible text output — matching Jupyter notebook conventions. REPL and `rustlab run` behaviour is unchanged.

**YAML frontmatter (`--- title: ... ---`):** Parsed by `parse::extract_frontmatter` → `Frontmatter { title, order }`. Known keys are `title` (overrides the `# H1` fallback in `extract_title`) and `order` / `weight` (signed integer; sorts entries on the directory index page, ascending, ties broken by filename). Unknown keys are ignored silently so future additions don't break existing files. Quoted values (single or double) are unwrapped.

**Directory index page (`cmd_render_dir`):** Generates `index.html` listing every rendered notebook. The walk is **recursive with the same listing rule as the watch server** (`list_md_files_recursive` + `is_listable_notebook`): nested notebooks render to mirrored output subdirectories, partials and `index.md` are never rendered as pages (`README.md`, any ASCII case, is a normal notebook), and nav/index hrefs from nested pages climb out via `href_between` (`../`-prefixed). Title precedence: `--title <STRING>` CLI flag > `index.md`'s H1/frontmatter title > parent directory name. When `index.md` is present, it is excluded from the notebook list (it IS the index) and its markdown body is rendered as plain HTML above the list — *without* executing any code fences (the index page is kept dependency-free; put executable content in regular notebooks and link to them from `index.md`). Entries are sorted by frontmatter `order` ascending; entries without `order` sort after those that have one. Ties and the unordered group use collection-relative path order, with `README.md` (any ASCII case) first among files in the same folder — the same keys as the server (`static_and_served_listings_agree` pins the parity). The watch server also serves the root `index.md` body/title on `/` (stored on `ServerState.index_body`, refreshed on save via an empty-slug `RenderRequest`).

**Cross-notebook page navigation (`NotebookNav`):** In directory-mode HTML renders, each notebook receives a `NotebookNav { index_href, index_label, prev, next, files, hide_toc }` computed from the sorted entry list. `index_label` is `None` on those pages, so the link text stays Index. `hide_toc` is false unless `--no-toc`. `files` is a `CollectionBrowser` (directory HTML and directory `watch` only): a fixed left-hand file browser grouped by real folders, each row the file name only. Folders start closed except those that contain the open notebook; the root disclosure stays open. Collapse is native `<details>` (no inline handlers). The index page gets the same browser with no current row. Single-file renders pass `files: None`. `render --index <href> [label]` on one HTML file sets `index_href` and `index_label` (the label defaults to Index). `render --no-toc` sets `hide_toc` (on a directory, on every page; `--no-file-browser` leaves `files` unset, so both together give a single `--no-toc` page's body classes and margins). `--index` is refused for a directory, and both for every format other than HTML, and a dangerous href (`javascript:`, `data:`, `vbscript:`, `blob:`) is refused before a file is written. LaTeX/PDF leave `files` unset. Static HTML keeps the in-page TOC to the right of `--fb-w` unless `hide_toc` is set. `notebook watch` puts the file tree and that TOC in one overlay drawer (Contents, or `\`) that reserves no width and closes on Esc, a click outside, or choosing a file or heading. `render::render_html` emits ONE layout for both modes: a fixed `<header class="topbar">` spanning the top, and the fixed sidebar (per-page H1/H2/H3 TOC) below it. `nav` controls only the topbar's *contents* — with `Some` it carries `← Previous`, the parent link (`index_label`, or Index) and `Next →`; with `None` (single-file `cmd_render` without `--index`) just the title. A footer bar with those same links is appended above the page footer when any of them is set. The two navs are deliberately not exclusive: the topbar moves between notebooks, the sidebar within one. The sidebar is omitted (and `<body class="no-toc">` set) when a notebook has no H1–H3, or when `hide_toc` is set. Shared `--topbar-h` keeps the sidebar offset and `main`'s top padding in sync; `[id]` carries `scroll-margin-top` so anchors clear the fixed bar. LaTeX/PDF renders ignore `NotebookNav`. The interactive `watch` server reuses the same `NotebookNav` machinery for directory mode: `server::server_nav` builds it from `ServerState.order` with **server** hrefs (`index_href = "/"`, prev/next = `/n/<slug>`, vs `cmd_render_dir`'s static `index.html` / `<stem>.html`); single-file `watch` passes `None` (or a nav with only `hide_toc` under `watch --no-toc`). `server/page.rs` adds `padding-right` to `.topbar` so the title and the `Next →` link clear the fixed source/edit toolbar (`#rl-toolbar`). The live-reload swap in `server/ws.rs` is `<main>`-scoped, so it reconciles `nav.sidebar` and `header.topbar` separately — otherwise a heading edit changes body ids while the TOC keeps pointing at the old ones.

**Heading anchors (`render::slugify_heading`):** h1–h3 without an explicit `{#anchor}` get GitHub-style slug ids (`## Section Two` → `id="section-two"`): lowercase, punctuation dropped, whitespace → `-`, unicode kept, entities decoded, math spans excluded; deduped `-1`/`-2` in document order against ALL seen ids (explicit anchors included, so a generated slug can never collide with one); a label that slugs to empty falls back to positional `heading-N`. Explicit ids always win. This is what makes `[x](other.md#section-two)` resolve without annotation. `check` shares the exact slug + dedup algorithm (`check::target_anchors`) so W003 (link target missing) / W004 (fragment matches no anchor — generated slugs count only for h1–h3, explicit ids at any level) cannot disagree with the rendered page. Wikilink fragments use the same `slugify_heading` and are not checked by `check` (transform offsets would misattribute lines). Same-page PDF links emit `\hypertarget` / `\href` when the id exists and plain text when it does not. Cross-file PDF links still drop fragments — a sibling PDF does not share this page's hypertargets.

**Cross-notebook link resolution (`render::LinkMode`):** Body links to `.md` files are rewritten in the pulldown-cmark **event stream** (`markdown_to_html_linked`, on `Event::Start(Tag::Link)`), never by string replacement on raw markdown — the parser is what guarantees code spans/fences stay byte-identical and titled + reference-style links resolve. Two modes: `Static { known, current_rel_dir }` (→ `stem.html`, path kept as written; `known` is the set of collection-root-relative sources the directory build actually emits plus `index.md` in HTML mode — a `None` set, used by single-file `cmd_render`, rewrites unconditionally INCLUDING `../sibling.md`) and `Server { slugs, current_rel_dir, index_at_root }` (→ `/n/<slug>`; keyed by collection-root-relative path, NOT stem — directory watch identities are that path with `.md` stripped, so same-stem files stay distinct; root `index.md` → `/`). Contract: only scheme-less, non-absolute destinations ending `.md` (± `#fragment`) are candidates; destinations are percent-decoded for the `known`/`slugs` lookup (`foo%20bar.md` resolves like `foo bar.md`). Lookup is page-relative first; if that misses and the dest is not `./`/`../`, a collection-root-relative key is tried (`[x](ch2/notes.md)` / `[[ch2/notes]]` from a nested page), then a unique-basename match for a bare filename (collision → leave as written). Page-relative Static hits keep the author's spelling; fallback hits emit via `href_between`. `index_at_root` is false for single-file serves (their `/` redirects back to the notebook — the mapping would loop); unresolvable candidates (partials, dangling targets, `..` escaping the root) are left **exactly as written** — visibly broken beats a manufactured 404. Obsidian emission resolves wikilink targets to VAULT-RELATIVE stems (`[[ch2/dup|…]]`) through `normalize_rel_path` with the same rel-dir strings — bare basenames pointed same-folder-first resolution at the wrong same-named note and, on in-place renders, destroyed the relative path in the user's source. The map lives in `ServerState.link_slugs` so live re-renders (`state.link_mode_for(slug)`) cannot drift from the startup render; it is built from the same rel strings the listing sort uses, so listing and links cannot disagree. The index page's own body (`read_and_render_index_md`) resolves through the same seam. LaTeX/PDF resolves through it too (`rewrite_link_dest_pdf` at the `Tag::Link` event in `markdown_to_latex`): same candidacy/known-set rules but targeting sibling `.pdf` artifacts with fragments DROPPED (a sibling PDF does not share this page's hypertargets), and `index.md` is NOT a valid PDF target (no `index.pdf` is generated — the known set only gains `index.md` in HTML mode). Markdown targets ignore `LinkMode` for in-collection links (Obsidian emission has its own wikilink path). A relative link whose target exists outside the collection is rebased onto the output file (`render_markdown::LinkRebase`): `examples/notebooks/`'s `../../docs/quickref.md` is written as `../docs/quickref.md` in `gallery/`. Missing targets, fenced code, images, in-place renders, and `--obsidian` stay as written. **Link text (0.3.99):** both modes carry `titles: LinkTitles` (`Arc<HashMap<rel .md path, title>>`, from `lib::notebook_title`: frontmatter `title:`, else first H1 outside a fence, `{#id}` dropped). `render::retitle_links` runs before the href rewrite (HTML) and before the LaTeX event loop (`"pdf"` resolver): when a link resolves to a key in that map and its text is plain text naming only the target (empty, path, file name ± `.md`, or the `name § Section` that `[[name#Section]]` expands to), the text becomes one `Text(title)` event, so each emitter escapes it. `cmd_render_dir` fills the map from `pending` (plus `index.md` in HTML mode); `build_state` fills `ServerState.link_titles` from the sources it reads at startup. Single-file renders pass an empty map; no link target is ever read to get a title.

**Accessible via:** the standalone `rustlab-notebook` binary (`rustlab-notebook render ...`, `rustlab-notebook watch ...` — one file, one directory, or several `.md` / `.rlab` files since 0.3.89 —, `rustlab-notebook theme list|show|check`, etc.). The main `rustlab` CLI deliberately does **not** ship a `notebook` subcommand — keeps the primary binary small (no clap notebook surface, no `rustlab-notebook` link dependency). `--title` is directory-mode only; passing it with a single-file input prints a warning and is ignored. `--index` is single-file HTML only; `--no-toc` is HTML only (one file or a directory). `--no-file-browser` / `--file-browser` (and `rustlab.toml` `[notebook] file_browser`) switch the collection file browser on a directory render and in `watch`; `lib::CollectionChrome { no_file_browser, no_toc }` carries both into `cmd_render_dir_with` and `ServerOpts.chrome` / `ServerState.chrome` (watch hides that part of the Contents drawer, and with both hidden installs no drawer). Prev/next always stay. Another format is an error and writes nothing.

**Renderer design pattern — split write location from reference path:**

Every emitter that writes plot files to disk (`render_markdown`, `render_latex`, and any future format) takes **two** arguments for plots, not one:

- `plot_dir: &Path` — where the SVG bytes are written
- `plot_href_prefix: &str` — what relative path is embedded in the rendered document (markdown `![alt](…)`, LaTeX `\includesvg{…}`, etc.)

These are intentionally distinct. The on-disk dir is a host-filesystem path; the href is a string the rendered document carries to its eventual reader. Conflating them (e.g. deriving the href from `plot_dir.file_name()`) hardcodes the on-disk layout into the document and prevents the caller from picking a different one.

Both renderers are then wired through `lib.rs::plot_layout_for(out_path)`, which produces the canonical pair `(out_dir/plots/<stem>/, "plots/<stem>")`. That single rule gives every format the same on-disk shape: one document file plus one subdirectory under a shared `plots/` umbrella, scaling cleanly to directory-mode renders of many notebooks.

Self-contained formats (HTML embeds plots inline; PDF compiles in a tempdir and copies only the `.pdf` out) skip the layout helper entirely — the user asked for one file, so they get one file. The tempdir for PDF is the same idea applied to *all* intermediates, not just plots: the `.tex`, the SVGs, and pdflatex's `aux/log/out` sidecars all live in the temp dir and disappear on success. On compile failure, only the build log is copied to `<pdf_path>.log` so it survives the cleanup.

When adding a new output format, follow this pattern:

- If the format is self-contained (single-file deliverable), generate intermediates in a tempdir and copy only the final artifact out.
- If the format references external plot files, take both `plot_dir` and `plot_href_prefix`, and call `plot_layout_for(out_path)` from `render_output` to get the canonical pair.

Documented for users in `docs/notebooks.md` ("Plot output layout").

---

## Scripting Language Reference

Scripts use the `.rlab` extension. Run with `rustlab run script.rlab` or enter statements interactively in the REPL. When writing a script or a notebook, follow [`docs/coding-guidelines.md`](docs/coding-guidelines.md). Worked `.rlab` examples: [Script style for agents](docs/agent-guide.md#script-style-for-agents).

### Grammar (informal)

```
program     = stmt*
stmt        = IDENT ("=" | "+=" | "-=" | "*=" | "/=") range_expr [";"] "\n"  # assignment
            | IDENT "(" arglist ")" "=" range_expr [";"] "\n"  # indexed assignment
            | IDENT "." IDENT "=" range_expr [";"] "\n"    # struct field assignment
            | range_expr [";"] "\n"                         # expression
            | "function" [IDENT "="] IDENT "(" params ")"  # function definition
                stmt* "end"
            | "return" [";"] "\n"                          # early return (inside function)
            | "if" range_expr [","|"\n"]                    # conditional
                stmt* ["elseif" range_expr stmt*]*
                ["else" stmt*] "end"
            | "for" IDENT "=" range_expr "\n"              # for loop
                stmt* "end"
            | "while" range_expr "\n"                      # while loop
                stmt* "end"
            | "switch" range_expr                         # switch/case
                ("case" range_expr stmt*)*
                ["otherwise" stmt*] "end"
            | "run" FILEPATH [";"] "\n"                    # execute .rlab script
            | "format" IDENT [";"] "\n"                    # display mode (commas, default)
            | "#" ... "\n"                                  # comment
            | "..." ... "\n"                                # line continuation

range_expr  = expr (":" expr (":" expr)?)?     # a:b or a:step:b → Vector

expr        = term (("+"|"-") term)*
term        = factor (("*"|"/"|"\\"|".*"|"./"|".\\") factor)*
factor      = postfix (("^"|".^") factor)?     # right-associative
postfix     = primary ("'" | ".'" | "." IDENT ["(" arglist ")"] | "(" arglist ")" | "{" arglist "}")*
                # ' = conjugate transpose; .' = plain transpose
                # .field = struct access; .name(args) indexes a struct field or table column `name`
                # when there is one (Expr::DotCall), else method-call sugar name(obj, args)
                # (args) after any non-Var expr = chained index: f(a)(i)
                # {rows, vars} after a table = content index: T{rows, vars}

primary     = NUMBER | STRING | IDENT
            | IDENT "(" range_arglist ")"       # call or 1-based index
            | "[" range_row (";" range_row)* "]"
            | "{" expr ("," expr)* "}"          # string array literal
            | "(" range_expr ")"
            | "-" primary
            | "@" "(" params ")" expr           # anonymous function (lambda)
            | "@" IDENT                         # function handle
```

### Key language behaviours

| Feature | Syntax | Notes |
|---|---|---|
| Imaginary unit | `j` | Predefined constant `Complex(0,1)` |
| Complex number | `1.5 + j*2.0` | Standard arithmetic |
| Compound assign | `x += 1`, `-=`, `*=`, `/=` | Desugared to `x = x op expr` in parser |
| Suppress output | `x = expr;` | Trailing `;` on any statement. Does not bind `ans` |
| `ans` | bare expression | A printed top-level expression is stored in `ans`. An assignment and a value printed inside a function leave `ans` unchanged. `clear` removes it |
| Line input | `input(prompt)`, `input(prompt, "s")`, `fgetl(stdin)` | `"s"` and `fgetl` return the line and do not execute it. Expression `input` evaluates one pure expression. `input` at EOF exits 0; `fgetl` returns `-1`. Notebooks, watch, and `parmap` refuse the read |
| `ischar` | `ischar(x)` | True for a string. The `fgetl` EOF value `-1` is false |
| `keyboard` | `keyboard` / `return` / `dbcont` / `dbquit` | Nested `K>> ` prompt on a terminal. `return` and `dbcont` resume. `dbquit` aborts (exit 1). Errors when stdin is not a terminal |
| `stdin` | `stdin` | Handle for `fgetl`. Survives `clear` |
| Range | `1:10`, `0:0.5:2`, `10:-1:1` | Creates a real `Vector` |
| 1-based index | `v(3)`, `v(2:5)`, `v(end)`, `v(idx)`, `M(rows, :)` | `end` = `len(v)` for a vector; on a matrix `M(end)` is the last element and `M(end, end)` is the corner (read and write). A subscript may be a vector or a `1×n` / `n×1` matrix. A 1×1 matrix is a scalar where a scalar is accepted. Orientation follows MATLAB (`Value::index_gives_column` in `index_ref`): `x(:)`, `M(rows, k)`, a slice of an `n×1` column, an `n×1` subscript into a matrix, and `T(:, j, k)` are `n×1` matrices; `M(k, :)` and a row vector's slice are rows. `reshape(x, n, 1)` is `n×1` |
| Linear index | `[I, J] = ind2sub(sz, k)`, `k = sub2ind(sz, I, J)` | Column-major, 1-based, same order as `M(k)`, `reshape`, and `find`. Rank at most 3. One `ind2sub` output is the linear index. An index outside the array is an error. A one-element `sub2ind` subscript is repeated |
| Indexed assign (single element) | `v(i) = val`, `M(r,c) = val` | Vectors auto-created/grown; matrices must exist |
| Region assign — matrix | `M(i, :) = vec`, `M(:, j) = vec`, `M(rows, cols) = mat`, `M(:, :) = scalar` | Row / column / submatrix / broadcast writes. Indices may be Scalar, `:`, or Vector. RHS must match the target region shape; scalar/complex RHS broadcasts. Sparse matrices: only single-element form supported. Added in 0.3.4. |
| Region assign — vector | `v(:) = vec`, `v([1,3,5]) = vec`, `v(1:2:end) = vec`, `v(idx) = scalar` | Strided / explicit-list LHS into a Vector. RHS length must match the index count; scalar/complex RHS broadcasts. Added in 0.3.4. |
| Chained index | `f(a,b)(i)` | Index return value of any call without a temp variable |
| Field index | `out.probe(:, 1)`, `s.v(end)`, `T.a(2)`, `T.Properties.VariableNames(1)` | `obj.name(args)` parses as `Expr::DotCall`. When `obj` is a variable or field chain holding a struct with field `name` (or a table with column `name` / `Properties`), it indexes that field with `end` bound to it; otherwise it calls `name(obj, args)` (method sugar). Added in 0.3.48 |
| If / elseif | `if cond ... elseif cond2 ... else ... end` | Chained conditionals; single-line: `if cond, body; end` |
| Switch / case | `switch expr case v1 ... otherwise ... end` | Match value against cases; first match wins |
| For loop | `for i = 1:n ... end` | Iterates over range or vector; loop var stays in scope |
| While loop | `while cond ... end` | Repeats body while cond is truthy; cond may be Bool, a 1-element logical, Scalar (nonzero), or Complex |
| Logical array | `[true, false]`, `v > 0`, `logical(x)`, `true(m, n)` | Array comparisons are logical, not numeric 0/1. Pairing matches `+` and `.*`: an `n×1` column with a length-`n` vector is element-wise; other arrays repeat a length-1 dimension; two vectors must match in length. A scalar comparison stays `bool`. `islogical` is true for both; `class` is `"bool"` or `"logical"`. `L(k)` and `L(i, j)` of one cell stay a 1×1 logical (`class` `"logical"`). `A(mask)` selects trues (length must match). Scalar `true` selects the first element; `false` selects nothing; a 1-element logical is that subscript (`A(mask(k))`). A shorter logical of any other length is an error. `!` is MATLAB `~`. `!=` is MATLAB `~=` (`~=` is not a token). Element-wise `&`/`|` are `and` / `or` / `xor`. `&&` / `||` stay scalar. `double(mask)` or `mask + 0` is numeric 0/1 with the mask's shape (a `1×n` logical is a `1×n` matrix; next to a 1-D vector in arithmetic it is a vector). Numeric builtins and plots take a logical or a bool as 0/1 doubles (`LOGICAL_AWARE_BUILTINS` in `eval/mod.rs` lists the ones that see the raw logical); `reshape`, `repmat`, `fliplr`, `squeeze`, `transpose`, `diag`, `sort`, `min` / `max`, `cat` / `horzcat` / `vertcat` of all-logical data return a logical (`LOGICAL_PRESERVING_BUILTINS`). `sum(mask)` counts trues. `true(n)` is `n×n` when `true` is not shadowed. `L(i, j) = v`, `L(:, k) = v`, `L(idx) = v` keep `L` logical (nonzero is true; NaN and complex are errors), grow with `false` past the end, and a new variable written with a logical value is logical |
| ~~`break` / `continue`~~ | **Not supported — by design.** | Find-first patterns: lift the exit condition into the `while` header (`while i <= N && !found`). Skip patterns: invert the `if` predicate. See `dev/requests/break-continue.md`. Do not generate `break` or `continue`. |
| Run (include) | `run file.rlab` | Execute a .rlab script; merges variables and functions into current scope. With no path jail, cwd becomes the script directory for the run and is restored afterwards |
| Line continuation | `x = a + ...` (newline) `  b` | `...` skips rest of line; statement continues on next line |
| Single-quote strings | `'hello'` | Alternative string delimiters; context-dependent (transpose after `)`, `]`, ident, number) |
| String indexing | `s(3)`, `s(1:5)`, `s(:)` | 1-based; returns string; `end` supported |
| Clear workspace | `clear` | Bare command (no parens); removes all user vars/fns, keeps built-in constants |
| Clear figure | `clf` | Bare command (no parens); resets figure state (equivalent to `figure()`) |
| Hold/Grid/Viewer | `hold on`, `grid off`, `viewer on` | Bare keyword commands; also accept function-call form `hold("on")` |
| Viewer status | `viewer` | Bare `viewer` (no arg) reports connection state + current figure routing (rustlab-viewer / HTML file / TUI) |
| Lambda | `f = @(x) x^2` | Anonymous function; snapshots the free variables of the body at creation |
| Function handle | `@sin`, `@myFn` | The builtin or user function, never a same-named variable. `@f` while `f` is a lambda copies that lambda |
| Higher-order | `arrayfun(@sin, v)` / `parmap(@sin, v)` | Maps callable over vector. `arrayfun` is sequential; `parmap` is parallel via rayon (1-D iterables, scalar outputs in v1) — see `dev/plans/parmap_parreduce.md`. |
| Dynamic call | `feval("name", args...)` | Call function by string name |
| Profile | `profile(fn1, fn2)` / `profile()` | Track named functions (or all); `profile_report()` prints mid-script |
| Concatenation | `[v1, v2]` | Vectors inside `[...]` are flattened |
| Transpose | `v'` | Conjugate transpose — conjugates complex values; use `.'` to reshape complex data |
| Element-wise | `.*` `./` `.\` `.^` | Always element-wise on vectors/matrices. `A .\ B` is `B ./ A` on the same kernel |
| Matrix power | `A^k` | MATLAB `mpower` on a square matrix (`A^0 = I`; integer via squaring; negative via `inv`; non-integer / scalar^matrix via eig). Scalar and vector `^` stay element-wise. Non-square → error; use `.^` for element-wise (since 0.3.111) |
| Left division | `A \ b` | Same precedence as `*` and `/`. A vector on the right is a column; one solution is `n×1`. An explicit one-row matrix stays a row. A triangular square uses a triangular solve. A Hermitian positive-definite square uses Cholesky. Any other square uses LU, including a zero pivot (`Inf` plus a singular warning). Rectangular `A` uses column-pivoted QR and a basic solution (free variables 0). A scalar `A` divides element-wise. Square sparse `A` uses `spsolve`. Rectangular sparse `A` densifies only up to 2,000,000 entries |
| Right division | `B / A` | `X * A = B` via `(A' \ B')'`. A scalar numerator (`2 / M`) uses this path. A scalar denominator stays element-wise. Two vectors with `/` are an error; use `./` |
| Matrix literal | `[1,2; 3,4]` | `;` separates rows |
| Sparse types | `SparseVector`, `SparseMatrix` | COO format; 0-based internal, 1-based in script; auto-promote to dense in binops with a dense operand. Sparse × sparse is sparse (`SparseMat::matmul`, Gustavson, since 0.3.88). Two-subscript indexing stays sparse via `Value::sparse_submatrix` (O(nnz), hint dropped) — including `S(k, :)`, `S(:, k)`, empty `S(:, [])`, and multi-row/column blocks — matching MATLAB; only `S(i, j)` (two scalars) is a dense scalar. Use `full(...)` for a dense row/column. Bad subscripts give the dense error text |
| Rank-3 tensor | `Value::Tensor3` — shape `(m, n, p)` | Built via `zeros3`/`ones3`/`rand3`/`randn3`/`reshape(A, m, n, p)`/`cat(3, ...)`. 1-based indexing `A(i,j,k)`. Three subscripts keep leading/middle singletons and drop only trailing ones (`Value::index_3d`, MATLAB): `A(:,:,k)` is m×n, `A(i,:,:)` is `1×n×p`, `A(:,j,:)` is `m×1×p` (`squeeze` → n×p / m×p), `A(i,j,:)` is `1×1×p`, `A(i,:,k)` a `1×n` matrix, `A(:,j,k)` an m×1 column. One subscript is linear column-major; two subscripts fold the pages (`A(i, j)`, `j` in `1:n·p`). Logical, list, and same-size 0/1 Tensor3 subscripts read and write through the `m × (n·p)` view (`Value::tensor3_folded`, `Evaluator::assign_tensor3_linear`). No growth on write, no two-subscript write. Shape table: `docs/functions.md` § Indexing and assignment. No broadcasting between Matrix and Tensor3; no `*`/`/` between two Tensor3s (use `.*`/`./`). Column-major reshape walk. Comparisons, `!`, `and`/`or`/`xor`, unary element-wise math, two-argument `min`/`max`, and `find` work through `eval/tensor3_lift.rs` (the tensor as an `m × (n·p)` matrix, column `k·n + j`); comparison results are 0/1 doubles, since there is no rank-3 logical. See `dev/plans/closed/tensor3.md` for the full design. |
| String array | `{"a", "b", "c"}` | `Value::StringArray`; all elements must be strings; 1-based indexing |
| Table | `T = table(a, b)` | Named columns, one row count. `T.var` reads or appends a column. `T(rows, vars)` is a sub-table. `T{rows, vars}` returns one variable's cells. `T.Properties.VariableNames` lists the names. A vector is one column; a matrix splits per column. A logical vector stays logical. A numeric 0/1 vector stays numeric |
| Underscore literals | `1_000_000`, `3.141_592` | Digit separators stripped at lex time; like Rust/Python/C++ |
| Imaginary literals | `2j`, `1.5i`, `3e8j` | `Token::Imaginary` at lex time → `Expr::Imag` → `Value::Complex`; binds to the literal (immune to a shadowed `i`/`j` variable); printed complex values (`1+2j`) round-trip as input |
| Negative zero | `x = -0`, `disp(-0)`, `sprintf("%g", -0)` | Stored and computed with (`1 / -0` is `-Inf`). Value display prints `0`: auto-display, `disp`, `print`, vector / matrix / tensor3 / sparse cells, both complex parts (`conj(1 + 0j)` is `1+0j`), structs, tables, `whos`, `format long` / `commas`, notebook output (`eval::value::display_zero`). `format hex` shows the bits (`8000000000000000`). printf formats stay C / MATLAB: `%g` `-0`, `%f` `-0.000000`, `%d` `0`. A tiny negative is not zero (`[-1e-17, 1]` prints `-0.000000`). Plot tick and colorbar labels that round to zero read `0` (`rustlab_plot::unsigned_zero_label`; Plotly already does). Since 0.3.92 |
| Format mode | `format short` / `long` / `shortE` / `longE` / `shortG` / `longG` / `hex` / `commas` / `scientific` | Bare `format` resets to `short` (MATLAB). Case-insensitive; spaced `short e` / `long g` / `long scientific` accepted. Affects auto-print, `disp`, and `print` (not `sprintf`). |
| User settings | `~/.rustlabrc` or `$XDG_CONFIG_HOME/rustlab/config.toml` | Optional declarative TOML (never executed). XDG wins if present. v1 keys: display.format, plot.theme / default_axis, notebook.theme / notebook.code (`open`\|`collapsed`, default open) / notebook.git_diff (bool, default false), repl.history_limit, repl.history (bool, default true; `RUSTLAB_NO_HISTORY=1` forces off), viewer.auto_connect / name, cache.enabled (bool, default false; the SQLite function cache is not created until this is true or the command passes `--cache`; `--no-cache` forces it off). Precedence: CLI > in-script/REPL > rc > defaults. Unknown keys warn; invalid values abort, except notebook.code (warns and falls back to open). See `docs/rustlabrc.example.toml`. |

### All builtin functions

| Function | Signature | Returns |
|---|---|---|
| `abs` | `abs(x)` | Magnitude (element-wise). Exact-zero imag uses `\|re\|`; any other imag, including below `1e-12`, uses `hypot` |
| `angle` | `angle(x)` | Phase in radians (element-wise) |
| `real` | `real(x)` | Real part |
| `imag` | `imag(x)` | Imaginary part |
| `cos` | `cos(x)` | Cosine (element-wise) |
| `sin` | `sin(x)` | Sine (element-wise) |
| `sqrt` | `sqrt(x)` | Square root (element-wise) |
| `exp` | `exp(x)` | e^x (element-wise) |
| `tan` / `cot` / `sec` / `csc` | `tan(x)` | Tangent and the reciprocals `1/tan`, `1/cos`, `1/sin` (element-wise). A pole is `Inf` (`cot(0)`) |
| `asinh` / `acosh` / `atanh` | `acosh(x)` | Inverse hyperbolics (element-wise). Outside the real domain (`acosh` for x < 1, `atanh` for \|x\| > 1) the principal complex value, as in MATLAB |
| `isnan` / `isinf` / `isfinite` | `isnan(x)` | Element-wise NaN / ±Inf / finite test. Scalar → bool; vector or matrix → logical of the same shape; Tensor3 → 0/1 Tensor3. Complex: either part NaN / Inf |
| `log` | `log(x)` | Natural log (element-wise) |
| `zeros` | `zeros(n)` / `zeros(m, n)` / `zeros(1, n)` | n×n zero matrix, or m×n. A row is `zeros(1, n)` and stays a matrix. `zeros(n, "int32")` is n×n |
| `ones` | `ones(n)` / `ones(m, n)` / `ones(1, n)` | Same shapes as `zeros`, filled with ones |
| `linspace` | `linspace(start, stop, n)` | Real vector of n points |
| `rand` | `rand()` / `rand(n)` / `rand(m, n)` | Uniform U[0,1) scalar, n×n, or m×n. A row is `rand(1, n)` |
| `randn` | `randn()` / `randn(n)` / `randn(m, n)` | Standard-normal N(0,1) scalar, n×n, or m×n. A row is `randn(1, n)` |
| `randi` | `randi(imax)` / `randi(imax, n)` / `randi(imax, m, n)` / `randi([lo,hi], n)` | Integer scalar, n×n, or m×n. A row is `randi(imax, 1, n)` |
| `seed` | `seed(N)` / `seed()` | Re-seed the shared RNG with a non-negative integer for reproducible `rand`/`randn`/`randi`/`rand3`/`randn3`/`sprand` sequences. `seed()` (no args) re-seeds from OS entropy. Notebook authors who commit rendered SVG/MD should call `seed(N)` near the top to keep re-renders bit-stable. |
| `rng` | `rng(seed)` / `rng("shuffle")` / `rng("default")` / `s = rng()` | Same generator as `seed`. `"default"` and `"twister"` use seed 0. `s` is a struct `{Type, Seed}`. `rng(s)` restarts at that seed; it does not resume a stream that has already been drawn. |
| `len` | `len(v)` | Number of elements; characters (not bytes) in a string |
| `length` | `length(v)` | Alias for `len`. Scalar / complex / bool return `1`; matrix returns `max(size(M))`; Tensor3 returns the longest axis. The `length(scalar)` form was added in 0.3.4 (previously errored) so generic helpers can call `length(x)` without `length([x])` boxing. Any zero dimension gives 0 (MATLAB; `length(zeros(4, 0))` and a 4×0 sparse are 0), since 0.3.81. `length({})`, `length("")`, and an empty table are 0 since 0.3.90. |
| `numel` | `numel(x)` | `prod(size(x))`: rows×cols for dense or sparse matrices, m·n·p for tensor3, characters of a string, elements of a cell, 1 for a struct or function handle |
| `isempty` | `isempty(x)` | `true` when any dimension is 0 (`numel(x) == 0`), including `""` and `{}`. `S(:, [])` / `S([], :)` are empty sparse m×0 / 0×n |
| `size` | `size(x)` / `size(x, dim)` / `[r, c, ...] = size(x)` | `[rows, cols]` or `[m, n, p]` (tensor3) as a Vector. One rule (`value_dims` in `builtins.rs`) shared with `numel` / `length` / `ndims` / `isempty`: a string (either quote) is a char row `[1, N]` (N characters), the empty string `[0, 0]` (MATLAB `''`; there is no `1×1` string scalar); `{}` is `[0, 0]`, `{…}` `[1, N]`; struct and function handle `[1, 1]`; `[]` and `1:0` `[1, 0]` (1-D vector). A `dim` past the last dimension is 1; `dim` must be a positive integer. Several outputs: last is the product of the remaining dims, extras are 1 |
| `ndims` | `ndims(x)` | 3 for tensor3, 2 for every other value with a size (Octave convention) |
| `zeros3` | `zeros3(m, n, p)` / `zeros3([m, n, p])` | Rank-3 complex zero tensor |
| `ones3` | `ones3(m, n, p)` | Rank-3 complex ones tensor |
| `rand3` | `rand3(m, n, p)` | Rank-3 tensor, U[0, 1) samples |
| `randn3` | `randn3(m, n, p)` | Rank-3 tensor, N(0, 1) samples |
| `cat` | `cat(dim, A, B, ...)` | Concatenate along dim 1 (rows) / 2 (cols) / 3 (pages → tensor3) |
| `permute` | `permute(A, [d1, d2, d3])` | Reorder tensor3 axes; `order` is a permutation of `[1, 2, 3]` |
| `squeeze` | `squeeze(A)` | Drop singleton dimensions from a tensor3 (→ Matrix / Vector / Scalar) |
| `print` | `print(x)` | Print to stdout |
| `input` | `input(prompt)` / `input(prompt, "s")` | One line from stdin. `"s"` returns text and does not execute it. The other form evaluates one pure expression. EOF is a clean exit (code 0). Refused in a notebook, in watch, and inside `parmap` |
| `fgetl` | `fgetl(stdin)` | One raw line, or scalar `-1` at EOF. Never executed. Same refusal as `input` |
| `ischar` | `ischar(x)` | True when `x` is a string |
| `logical` | `logical(x)` | Scalar `bool`, or a logical array. Exact 0 is false; any other real, including `NaN`, is true. Nonzero imag is an error |
| `islogical` | `islogical(x)` | True for a scalar bool and for a logical array. False for numeric 0/1 |
| `and` / `or` / `xor` | `and(a, b)` | Element-wise logical ops. Shapes match, or one side is scalar. Two scalars stay `bool`. `&&` / `||` stay short-circuit |
| `keyboard` | `keyboard` | Pause at `K>> ` on a terminal. `return` or `dbcont` resumes. Errors when stdin is not a terminal |
| `dbcont` | `dbcont` | Resume a `keyboard` session. Error outside a session and when stdin is not a terminal |
| `dbquit` | `dbquit` | Abort a `keyboard` session (exit 1). Same non-terminal error as `keyboard` |
| `plot` | `plot(x)` / `plot(x, y)` / `plot(x1, y1, x2, y2, ...)` | Terminal line chart. Several `(x, y)` pairs draw several series; a line spec (`r`, `b--`, `ko`) may follow a pair. `:` and `-.` draw dashed. A dangling x is an error. `plot(y1, y2)` is one pair. |
| `stem` | `stem(x)` | Terminal stem chart (blocks until keypress) |
| `errorbar` | `errorbar(y, e)` / `errorbar(x, y, e)` / `errorbar(x, y, neg, pos)` | Line + vertical error whiskers/caps; style/color like `plot()`; Plotly `error_y` in HTML |
| `window` | `window(name, n)` | Real window vector |
| `fft` | `fft(v)` / `fft(v, n)` | Complex spectrum with exactly `length(v)` (or `n`) bins — **length-preserving** (0.3.7-dev breaking change: no silent pad-to-pow2). Radix-2 for powers of two, hand-rolled Bluestein chirp-z otherwise; `n` zero-pads or truncates first (any positive integer). Axis idiom: `fftfreq(length(X), fs)`. |
| `ifft` | `ifft(V)` / `ifft(V, n)` | Inverse DFT with 1/n scaling; accepts **any** length (previously errored off powers of two). `ifft(fft(x))` is an exact-length round trip. |
| `fftshift` | `fftshift(V)` | Rotates the spectrum so DC sits at the center (negative frequencies left). |
| `fftfreq` | `fftfreq(n, sr)` | Frequency axis in Hz for an n-point DFT at sample rate `sr` (positive bins first, then negative). |
| `pwelch` | `pwelch(x, fs)` / `pwelch(x, fs, win)` / `pwelch(x, fs, win, noverlap)` / `pwelch(x, fs, win, noverlap, nfft)` / `pwelch(x, fs, win, noverlap, nfft, sided)` / `[Pxx, f] = pwelch(...)` | Welch's PSD estimator. MATLAB-compat defaults: Hamming window of length `floor(2·length(x)/9)` (8 segments at 50% overlap), `nfft = win_len` (rounded up to next power of two), no detrending, `sided = "auto"` (one-sided for real input, two-sided for complex). `win` accepts a string name, an integer length (Hamming of that length), or a real coefficient vector. Returns `[Pxx, f]` tuple; bare call auto-plots `10·log10(Pxx)` vs Hz on the current subplot. Phase 1 of `dev/plans/time_frequency.md`. |
| `stft` | `stft(x, fs)` / `stft(x, fs, win, noverlap, nfft, sided)` / `[S, f, t] = stft(...)` | Short-Time Fourier Transform. MATLAB-compat defaults: Hann window of length **128**, 50% overlap, `nfft = win_len`, `sided = "auto"`. `S` is a complex matrix with rows indexed by frequency (low at row 1) and columns indexed by time frame (early at col 1). `f` Hz, `t` seconds (segment centres). Reuses `segment_iter` from Phase 1. Bare call auto-renders the magnitude spectrogram. Phase 2 of `dev/plans/time_frequency.md`. |
| `spectrogram` | `spectrogram(x, fs)` / `spectrogram(x, fs, win, noverlap, nfft, sided)` | Plot-only wrapper around `stft`. Renders `20·log10(|S|)` via the shared `rustlab_plot::db_clip` helper (80 dB dynamic range) + `imagesc` with `viridis` colormap, `axis("xy")` (frequency increases upward), and "Time (s)" / "Frequency (Hz)" labels. No data return — for the underlying matrix use `[S, f, t] = stft(x, fs, ...)`. Phase 2 of `dev/plans/time_frequency.md`. |
| `waterfall` | `waterfall(x, fs)` / `waterfall(x, fs, win, noverlap, nfft, sided)` / `[W, f, t] = waterfall(...)` | Frequency waterfall: STFT magnitude in dB transposed and time-reversed so that **row 1 = newest segment** and column 1 = DC. `W` is a real `[n_time × n_freqs]` matrix; `t` is aligned with rows (monotonically decreasing). Argument forms mirror `stft`. The live two-panel view is `waterfall_stream`. |
| `cwt` | `cwt(x, fs)` / `cwt(x, fs, "morlet")` / `cwt(x, fs, "morlet", n_scales)` / `cwt(x, fs, "morlet", scales_vector)` / `[W, freqs, t] = cwt(...)` | Continuous Wavelet Transform with the analytic Morlet wavelet (ω₀ = 6). Frequency-domain implementation: zero-pad signal by `4·max_scale` on each side, FFT once, multiply by analytic Morlet's Gaussian transfer function per scale, IFFT, trim. Returns `W` (n_scales × len(x) complex), `freqs = ω₀·fs/(2π·scales)` per row, `t = (0..len)/fs`. Default scale grid: 64 log-spaced from 2 to `len(x)/4` samples. Phase 3 of `dev/plans/time_frequency.md`. |
| `scalogram` | `scalogram(x, fs)` / `scalogram(x, fs, "morlet", n_or_scales)` | Plot-only wrapper around `cwt`. Same `rustlab_plot::db_clip` + `imagesc` + `axis("xy")` pipeline as `spectrogram`. With default log-spaced scales the row-index y-axis is effectively logarithmic-frequency. Phase 3 of `dev/plans/time_frequency.md`. |
| `pwelch_stream_init` / `pwelch_stream` | `state = pwelch_stream_init(fs, win, noverlap, nfft [, ema_alpha])` / `[Pxx, state] = pwelch_stream(frame, state)` | Frame-by-frame Welch PSD. Cumulative running average by default (converges in distribution to batch `pwelch_psd`); pass `ema_alpha ∈ (0, 1]` to switch to an exponential moving average that tracks non-stationary signals. Returns empty during warmup. Phase 4 of `dev/plans/time_frequency.md`. |
| `stft_stream_init` / `stft_stream` | `state = stft_stream_init(fs, win, noverlap, nfft [, sided])` / `[S_cols, state] = stft_stream(frame, state)` | Frame-by-frame STFT. Returns whichever new spectrogram columns the new samples produced (`n_freqs × 0` when none). `sided` defaults to one-sided since streaming needs a fixed row count at init time. Phase 4. |
| `waterfall_stream_init` / `waterfall_stream` | `state = waterfall_stream_init(fs, win, noverlap, nfft, time_history [, vmin_db, vmax_db, colormap, smooth_frames, update_every])` / `[fig, state] = waterfall_stream(samples, fig, state)` | Combined-call streaming waterfall: pushes samples into a rolling `[n_time × n_freqs]` dB-magnitude buffer (`n_time = ceil(time_history*fs/hop)`, newest row at front), then on every `update_every`-th tick refreshes panel 1 (line spectrum, smoothed over `smooth_frames`) and panel 2 (heatmap with `HeatmapOrigin::Upper`, downward-scrolling). One-time panel labelling on first redraw; `fig` must be `figure_live(2, 1)`. Phase 3 of `dev/plans/waterfall.md`. |
| `cwt_stream_init` / `cwt_stream` | `state = cwt_stream_init(fs, n_samples [, n_scales \| scales])` / `[W, state] = cwt_stream(frame, state)` | Sliding-window streaming CWT. Each call recomputes `cwt_morlet` over the latest `n_samples` samples (older drop off the front). Edge effects on the rightmost columns are not trimmed (decision 13 in the plan). Phase 4. |
| `plot_update_heatmap` | `plot_update_heatmap(fig, panel, matrix [, colormap [, vmin, vmax]])` | Live heatmap counterpart of `plot_update`. Routes through the `LivePlot::update_panel_heatmap` trait method — ratatui paints colored cells; the viewer feature rasterizes through `rustlab_plot::render_panel_to_rgba` and sends a `PanelHeatmap` wire message (existing protocol — no proto bump). Always uses `HeatmapOrigin::Lower` (row 0 at the bottom — physics/`imagesc` convention); downward-scrolling waterfalls call into `update_panel_heatmap` directly with `HeatmapOrigin::Upper`. Pair with `plot_limits` for axis labelling. |
| `HeatmapOrigin` | `HeatmapOrigin::{Lower, Upper}` (Rust enum on `rustlab_plot::HeatmapData::origin`) | Where row 0 of a heatmap matrix lands in the rendered image. `Lower` (default — `imagesc`, `spectrogram`, `scalogram`) puts row 0 at the bottom; `Upper` (waterfall) puts row 0 at the top. Independent of `AxisYDirection`, which controls axis label orientation. Applied centrally in `render_heatmap_cells_to_rgba`. Phase 2 of `dev/plans/waterfall.md`. |
| `Value::DspStreamState` | `dsp_stream_state` (script type name) | Opaque handle wrapping a streaming-DSP state (pwelch / stft / cwt). One `Value` variant with an internal `DspStreamKind` enum dispatching per call (decision 14 in the plan). `Arc<Mutex<...>>` semantics match `FirState`: shared across destructuring re-binds. Phase 4. |
| `fir_lowpass` | `fir_lowpass(taps, cutoff_hz, sr, window)` | FIR coefficient Vector |
| `fir_highpass` | `fir_highpass(taps, cutoff_hz, sr, window)` | FIR coefficient Vector |
| `fir_bandpass` | `fir_bandpass(taps, low_hz, high_hz, sr, window)` | FIR coefficient Vector |
| `butterworth_lowpass` | `butterworth_lowpass(order, cutoff_hz, sr)` / `[b, a] = butterworth_lowpass(...)` | One output is the numerator. Two outputs also return the monic denominator. The −3 dB point is at `cutoff_hz` |
| `butterworth_highpass` | `butterworth_highpass(order, cutoff_hz, sr)` / `[b, a] = ...` | Same one-output / two-output split as the lowpass |
| `filter` | `filter(b, a, x)` | Causal direct-form II transposed filter. `a` is normalised so `a(1) = 1`. `a = [1]` is an FIR. `x` may be complex |
| `gelu_grad` | `gelu_grad(x)` | Derivative of `gelu` (tanh approximation), element-wise; for backprop through `gelu` |
| `median` | `median(v)` / `median(M)` / `median(M, dim)` | Median of real values; scalar for odd length, average of two middles for even. Complex input is an error. Empty is NaN. A NaN in the data makes that reduction NaN |
| `std` | `std(x)` / `std(x, w)` / `std(x, w, dim)` | Standard deviation. `w` is 0 (divide by n−1), 1 (divide by n), or a nonnegative weight vector (divide by the sum of the weights). Empty is NaN. One finite observation is 0. `std(Inf)` and `var(Inf)` are NaN. `std(M)` is per column; the dimension is the third argument (`std(M, 0, 2)`) |
| `var` | `var(x)` / `var(x, w)` / `var(x, w, dim)` | Variance, `std` before the square root. Same weights, shapes, and complex rule. `var(Inf)` is NaN |
| `sort` | `sort(A)` / `sort(A, dim)` / `sort(A, direction)` / `[s, i] = sort(A)` | Real values sort numerically. Any nonzero imaginary part sorts by magnitude, then phase. NaNs sort above `+Inf`. Ties keep input order, and `-0` equals `+0`. A matrix sorts each column unless `dim` is given. A vector is a row |
| `diag` | `diag(v)` / `diag(v, k)` / `diag(M)` / `diag(M, k)` | Build a diagonal matrix, or extract diagonal `k`. A length-1 input is a 1×1 matrix (`size(diag(5))` is `[1, 1]`) |
| `trace` | `trace(M)` | Sum of the main diagonal. The matrix must be square |
| `norm` | `norm(v)` / `norm(v, p)` / `norm(A)` / `norm(A, p)` | Vector p-norm (default 2). Dense `norm(A)` is the matrix 2-norm, the largest singular value (same as `norm(A, 2)`). `norm(A, "fro")` is Frobenius. `norm(A, 1)` is the max absolute column sum, `norm(A, Inf)` the max absolute row sum. Sparse `norm(S)` stays Frobenius. Empty is 0. A `NaN` entry returns `NaN`; an `Inf` entry returns `Inf` unless a `NaN` is present |
| `cond` | `cond(A)` / `cond(A, p)` | 2-norm condition number `σ_max/σ_min` by default. `p = 1` and `Inf` are `‖A‖‖A⁻¹‖` (square only). Singular returns `Inf` |
| `convolve` | `convolve(x, h)` | Convolved Vector (length = len(x)+len(h)-1) |
| `xcorr` | `xcorr(x)` / `xcorr(x, y [, maxlag] [, scale])` / `[r, lags] = xcorr(...)` | Cross-correlation, lags `-maxlag:maxlag`, zero lag in the middle. Positive lag `m` is `sum_n x(n+m) conj(y(n))`. `scale` is `none` (default), `biased`, `unbiased`, or `normalized`/`coeff`. A matrix with several columns accepts only `none`. A vector stays a row; an n×1 matrix returns a column. Several columns are one signal each, and the result has one column per pair. `xcorr([])` is an empty row |
| `xcov` | `xcov(...)` | Same arguments as `xcorr`, after each signal's mean is removed |
| `filtfilt` | `filtfilt(b, a, x)` | Zero-phase forward-backward filter; uses odd-reflection signal extension + steady-state IC (matches Octave); use `a=[1]` for FIR |
| `prod` | `prod(v)` | Product of all elements (Vector or Matrix); returns Scalar |
| `cumprod` | `cumprod(v)` / `cumprod(M [, dim] [, "reverse"])` | Running product; same shape/dim rules as `cumsum`; `"reverse"` from end to start (MATLAB) |
| `npv` | `npv(rate, cf)` / `npv(rate, cf, terminal)` | Excel end-of-period NPV (`cf(1)` at t=1); optional terminal at last period; vectorized rates. Errors for `rate <= -1` / empty `cf`. MATLAB has no `npv` (see `pvvar` for t0) |
| `irr` | `irr(cf)` / `[r, all] = irr(cf)` | Internal rate of return with `cf(1)` at t0 (MATLAB Finance selection). Errors if no sign change. `all` is every real root with `r > -1` |
| `wrapToPi` / `wrapTo2Pi` / `wrapTo180` / `wrapTo360` | `wrapToPi(lambda)` etc. | Mapping Toolbox angle wrapping (endpoint rules: ±π/±180 keep sign; +2π/+360 → upper endpoint) |
| `rotx` / `roty` / `rotz` | `rotx(ang)` | 3×3 elementary rotations; angle in **degrees** (Phased Array Toolbox) |
| `quaternion` | `quaternion([w x y z])` / `quaternion(w,x,y,z)` | Scalar-first `1×4` quaternion row (not normalised) |
| `quatnormalize` / `quatconj` / `quatmultiply` | `quatmultiply(q, r)` | Unit-normalise / conjugate / Hamilton product (Aerospace) |
| `quatrotate` | `quatrotate(q, r)` | Aerospace **passive** frame rotate of `1×3` / `m×3` rows (`= quat2rotm(q)'*v'`) |
| `quat2rotm` / `rotm2quat` | `quat2rotm(q)` | Quaternion ↔ 3×3 premultiply rotation (Robotics) |
| `eul2quat` / `quat2eul` / `eul2rotm` / `rotm2eul` | `eul2quat(eul [, seq])` | Euler ↔ quat / rotm; default sequence `"ZYX"` (radians, `[z y x]`) |
| `slerp` | `slerp(q1, q2, t)` | Spherical linear interpolation, `t ∈ [0,1]`, shortest arc |
| `trvec2tform` / `tform2trvec` / `rotm2tform` / `tform2rotm` | `trvec2tform([x y z])` | Translation / rotation ↔ 4×4 SE(3) |
| `tformmul` / `tforminv` | `tformmul(T1, T2, …)` | Compose / invert homogeneous transforms |
| `fkine_dh` | `T = fkine_dh(dh, q)` / `[T, Ti] = …` | Serial FK from DH `n×4 [a α d θ]`; `Ti` is `4×4×n` intermediates. Product `RotZ·TransZ·TransX·RotX` |
| `fkine_joints` | `fkine_joints(axes, offsets, q)` | Serial FK: rotate about `axes(i,:)` by `q(i)`, then translate by `offsets(i,:)` |
| `numjac` | `numjac(f, x [, step])` | Central-difference Jacobian of a lambda/handle; default step `1e-6·(1+\|x_j\|)`. Evaluator-dispatched |
| `ikine_dls` | `[q, ok, it] = ikine_dls(fk, target, q0, …)` | Damped least-squares IK; `fk` may return position, pose features, or 4×4. Defaults damping 0.05 / tol 1e-8 / maxit 100. Evaluator-dispatched |
| `firpmq` | `firpmq(n_taps, bands, desired [, weights [, bits [, n_iter]]])` | Integer-coefficient Parks-McClellan; defaults bits=16, n_iter=8. Returns integer-valued taps. For unit-gain passband, `sum(h_int)` equals the scale factor — use `freqz(h_int / sum(h_int), ...)` to verify. |
| `poly2trellis` | `poly2trellis(K, codegen [, feedback])` | MATLAB trellis struct (`numInputSymbols`, `numOutputSymbols`, `numStates`, `nextStates`, octal `outputs`). Octal generators, several inputs, recursive codes; tables match GNU Octave's |
| `istrellis` | `istrellis(t)` | Whether `t` is a valid trellis struct |
| `vitdec` | `vitdec(code, trellis, tblen, opmode, dectype [, nsdec])` | Viterbi decoder: `opmode` `"trunc"` / `"term"` / `"cont"`, `dectype` `"hard"` / `"soft"` + `nsdec` / `"unquant"` (+1 = bit 0). Ties keep the lower predecessor state. Whole-block traceback (`tblen` ≥ steps, `"term"`) decodes exactly as the notebook's script decoder |
| `arrayfun` | `arrayfun(f, v)` | Apply callable `f` to each element of `v`; scalar outputs → Vector, vector outputs → Matrix |
| `parmap` | `parmap(f, xs)` | Parallel map. Apply `f` (lambda or function handle) to each element of `xs` across the rayon thread pool. Output shape follows the lambda's return: scalar/complex/bool → Vector; length-`d` Vector → `(N, d)` Matrix (per-call index = row, matching `arrayfun`); `m×n` Matrix → `(m, n, N)` Tensor3 (per-call index = trailing pages axis, so `result(:, :, k)` extracts the k-th per-call matrix). All trials must return the same shape; mismatch hard-errors naming the divergent trial. Per-task RNG seeded deterministically from the calling thread's master seed — `seed(N); parmap(...)` is bit-reproducible. The pure-lambda denylist rejects plotting, `fprintf`, `savefig`/`saveanim`, and `seed`/`rng`. `save`/`load`/`run`/`whos`/`sparameters`/`cache enable`/`cache add file` stay callable and honor the caller's path jail, which each worker installs for the task (plot context too) and then restores. Errors cancel-and-propagate. See `dev/plans/parmap_parreduce.md` (v1) and `dev/plans/parmap_nonscalar_outputs.md` (vector/matrix outputs). |
| `parsum` | `parsum(f, xs)` / `parmap(f, xs, "sum")` | Parallel sum of `f(x)` over `xs`; results are added as workers finish (`parmap::sum_reduce`), never packed into a `B × n` matrix. Scalar, complex, vector, matrix, or tensor3 results of one shape; the result keeps that shape; a mismatch names both trials. Fixed pairwise tree over trial indices, `S(lo,hi) = S(lo,mid) + S(mid,hi)`, `mid = lo + ceil((hi-lo)/2)`, earlier trials left — bit-identical across runs and thread counts (may differ from `sum(parmap(...))` in the last digits). Subtrees of at most `ceil(B / (4·threads))` trials run serially on one worker; long adds run in parallel chunks (same bits). Same seeds, denylist, jail as `parmap`. |
| `nproc` | `nproc()` | Number of logical CPUs (via `std::thread::available_parallelism()`). Same number rayon's pool and `parmap` use. Respects cgroup limits on Linux; returns total cores on macOS/Windows. |
| `feval` | `feval("name", args...)` | Call function by string name |
| `profile` | `profile(fn1, ...)` / `profile()` | Enable selective (or all-function) call profiling in-script |
| `profile_report` | `profile_report()` | Print profiling table to stderr immediately |
| `logspace` | `logspace(a, b, n)` | n log-spaced points from 10^a to 10^b |
| `rk4` | `rk4(f, y0, t)` | Fixed-step RK4; `f(t,y)`→ydot (same as `ode45`); returns vector (1-state) or `nt×n` matrix |
| `odeset` | `odeset(...)` | Options for `ode45`/`ode23` (`RelTol`, `AbsTol`, `MaxStep`, `InitialStep`, `Refine`, `Events`). |
| `ode45` / `ode23` | `[t, y] = ode45(odefun, tspan, y0 [, options])` | Adaptive RK (`@(t,y)` RHS); `y` is `nt×n`; five outputs add event times `te`, states `ye`, indices `ie`. |
| `lyap` | `lyap(A, Q)` | Solve A*X + X*A' + Q = 0 (Kronecker vectorization; n≤50 practical) |
| `gram` | `gram(A, B, "c")` / `gram(A, C, "o")` | Controllability or observability Gramian via lyap |
| `lqr` | `[K,S,P] = lqr(A,B,Q,R[,N])` / `lqr(sys,Q,R[,N])` | Continuous LQR; u = −Kx; S solves CARE; P = eig(A−BK). Hamiltonian stable subspace |
| `dlqr` | `[K,S,P] = dlqr(A,B,Q,R[,N])` | Discrete LQR; S solves DARE (symplectic when A invertible, else value iteration) |
| `lqe` | `[L,P,E] = lqe(A,G,C,Q,R[,N])` | Continuous LQE (dual of `lqr`); `ẋ̂ = A x̂ + L(y − C x̂)`; reuses CARE |
| `kalman` | `[kest,L,P] = kalman(sys,Qn,Rn[,Nn])` | Steady-state Kalman design from continuous `ss` (`[B G]` / `[D H]`); continuous only; `H` must be 0 |
| `kf_predict` | `[x,P] = kf_predict(x,P,A,Q)` / `kf_predict(x,P,A,B,u,Q)` | Discrete linear Kalman predict |
| `kf_update` | `[x,P,K] = kf_update(x,P,y,C,R[,"joseph"])` | Discrete linear Kalman update |
| `ekf_predict` | `[x,P] = ekf_predict(x,P,f,F,Q)` / with `u` | EKF predict; `F = []` → numerical Jacobian |
| `ekf_update` | `[x,P,K] = ekf_update(x,P,y,h,H,R)` | EKF update; `H = []` → numerical Jacobian |
| `madgwick` | `q = madgwick(q,gyro,accel[,mag],beta,dt)` | Madgwick AHRS step; gyro rad/s; `q = [w;x;y;z]` |
| `mahony` | `[q,eInt] = mahony(q,gyro,accel[,mag],kp,ki,dt[,eInt])` | Mahony AHRS step with optional integral error |
| `care` | `care(A, B, Q, R)` | Continuous Algebraic Riccati Equation → P |
| `c2d` | `sysd = c2d(sys, Ts [, method])` / `[Ad,Bd,Cd,Dd] = c2d(A,B,C,D,Ts [, method])` / `[numd,dend] = c2d(num,den,Ts [, method])` | Continuous→discrete. Methods: `"zoh"` (default, augmented `expm`), `"foh"`, `"tustin"` (optional prewarp rad/s), `"matched"` (SISO). `tf`/`ss` do not store `Ts`. |
| `d2c` | `sysc = d2c(sys, Ts [, method])` / `[A,B,C,D] = d2c(Ad,Bd,Cd,Dd,Ts [, method])` / `[num,den] = d2c(numd,dend,Ts [, method])` | Discrete→continuous. Methods: `"zoh"` (default, matrix `logm`; errors on zero/negative-real eigenvalues), `"tustin"` (optional prewarp). `Ts` always required. |
| `dare` | `dare(A, B, Q, R)` | Discrete Algebraic Riccati Equation → P |
| `place` | `place(A, B, poles)` | Ackermann pole placement (SISO only) → gain vector K |
| `freqresp` | `freqresp(A, B, C, D, w)` | H(jω) at each ω; SISO → complex vector, MIMO → complex matrix |
| `nyquist` | `nyquist(G)` / `nyquist(G, w)` / `nyquist(G, "pos-only")` / `[re, im, w] = nyquist(G)` | Nyquist plot of L(jω) for a `tf` or `ss`. Auto frequency grid + two-pass densification near s = -1, conjugate mirror, -1 marker, equal aspect. Setting `axis_equal` on its panel is automatic — required for the unit circle around -1 to read as round across all four backends. |
| `sparameters` | `sparameters("amp.s2p")` / `sparameters(S, freqs)` / `sparameters(S, freqs, Z0)` | RF S-parameter network. Reads Touchstone v1.1 (`.s1p`..`.s4p`, formats `RI`/`MA`/`DB`, units `Hz`/`kHz`/`MHz`/`GHz`) or builds from a Tensor3 `[n_freqs, n_ports, n_ports]` + real freq vector (Hz). Returns a tagged `Value::Struct` with fields `parameters` (Tensor3), `frequencies` (Vector, Hz), `num_ports` (Scalar), `impedance` (Scalar Z0, default 50 Ω). Sentinel field `__kind__ = "sparameters"` triggers domain-specific `Display`. Phases 1–6 (2026-05-17) all shipped — full S-parameter toolbox per `dev/plans/closed/sparameters.md`. |
| `nports` | `nports(s)` | Port count of an sparameters network (scalar). |
| `freqs` | `freqs(s)` | Real frequency vector (Hz) of an sparameters network. |
| `sij` | `sij(s, i, j)` | Complex Vector of `S_{i,j}(f)` for 1-based port indices; errors if out of range. |
| `s11` / `s12` / `s21` / `s22` | `s11(s)` etc. | 2-port accessor sugar over `sij`; errors if `nports(s)` < required port count. Slices the parameter tensor regardless of `parameter_type` — Display tells the user the type. |
| `s2z` / `z2s` / `s2y` / `y2s` | `s2z(s)` / `z2s(z)` / `s2y(s)` / `y2s(y)` | S↔Z and S↔Y network-parameter conversions. General N-port. Per-frequency Gauss-Jordan inversion (`matrix_inv`, pure-Rust). Each conversion verifies the input `parameter_type` matches and re-tags the output. Z₀ stays scalar in Phase 2 (per-port deferred to Phase 6). |
| `s2t` / `t2s` / `s2abcd` / `abcd2s` | `s2t(s)` / `t2s(t)` / `s2abcd(s)` / `abcd2s(a)` | 2-port S↔T (cascade-form) and S↔ABCD (chain-form). Closed-form per Pozar §4.4 Tables 4.1–4.2. Hard error if input is not 2-port or if S21 ≈ 0 (T/ABCD undefined). T-parameters are used internally by `cascade` and `deembed`. |
| `cascade` | `cascade(s1, s2, ...)` | Variadic 2-port cascade via T-multiplication. Strict frequency-grid and Z₀ match (no auto-interpolation in Phase 2). Returns an S-tagged network. Requires `>= 2` arguments. |
| `deembed` | `deembed(meas, left, right)` | Recover DUT from `cascade(left, dut, right)` via `T_DUT = T_L⁻¹ · T_meas · T_R⁻¹`. All three must be 2-port S-parameters on the same frequency grid / Z₀. |
| `newref` | `newref(s, Z_new)` | Renormalise to a new reference impedance via the Z-domain detour. Updates `s.impedance` to `Z_new`. Scalar `Z_new` only in Phase 2. |
| `parameter_type` | `parameter_type(s)` | Returns the parameter-set tag as a string (`"S"`, `"Z"`, `"Y"`, `"T"`, `"ABCD"`). Default `"S"` when missing (handles structs built before Phase 2). |
| `save` (Touchstone) | `save("out.s2p", s)` | Phase 2 extension: dispatches on `.sNp` extension to `touchstone::write_touchstone`. Always emits RI format, Hz frequency unit, 15-sig-fig precision (lossless against f64). Input must be S-typed — convert with `z2s`/`y2s` first if needed. |
| `smith` | `smith(s)` / `smith(s, i, j)` / `smith(gamma)` / `smith(complex_scalar)` / `smith("file.s2p")` / `smith(..., "grid", "Z" \| "Y" \| "ZY")` / `smith(..., "DisplayName", name)` / `"label"` / `"Color", c` | Smith chart plotting, Γ = (z − 1)/(z + 1), inductive half on top (MATLAB `smithplot`). Sets `SubplotState.smith = Some(SmithGrid)`, equal aspect, and the ±`VIEW_HALF_WIDTH` (1.15) view; the series hold only data. `"DisplayName"` / `"label"` overrides the default `"Γ"` / `"Sij"` legend text for a single-trace call (empty string hides the entry; multi-trace `smith(s)` errors). Each backend draws the grid from `rustlab_plot::smith::build_grid` (exact constant-x arcs from Γ(jx) to 1, no NaN gaps) and the labels from `grid_labels_at_sized` (r on the real axis, ±jx on the rim, thinned below 6.5 label heights per unit; the SVG/PNG size is `svg_label_font_px(side)`, ~20 px on a 900 × 500 panel so PDF text stays ~7 pt), with theme colours from `SmithColors::for_theme` and no Cartesian axes: SVG/PNG/PDF in `file::render_smith_to_panel` (pixel margin from `view_half_width`, legend beside or below the chart), HTML as grid traces + annotations with hidden axes, viewer as unlabelled grid series + `ViewerMsg::PanelDecor`, terminal as grid datasets without labels. S-parameters (or `Smm`) only. A one-value trace is a scatter marker. Under `hold on` on an existing Smith chart it adds traces; it never changes the caller's hold. Values outside the view warn and are clipped. `SubplotState::leave_smith` (called by every non-hold plot) drops the flag, limits, and equal aspect. |
| `marker` | `marker(gamma)` / `marker(gamma, "label")` / `marker(..., "Color", c)` | Drop a labelled scatter point on the active Smith axes. Accepts a complex scalar or 1-element vector. `"Color"` (case-insensitive) takes a name, letter, `#rrggbb`, or `[r g b]` in [0, 1] (`parse_color_value`, shared with `smith(..., "Color", c)`); a bad colour or unknown option errors. An even count of arguments after gamma means they are all name-value pairs. Empty label leaves the marker out of the legend. Keeps the caller's hold state. |
| `rfplot` | `rfplot(s)` / `rfplot(s, kind, i, j)` where `kind` ∈ `"magnitude"`, `"db"`, `"phase"`, `"unwrap"`, `"groupdelay"` | RF-engineering plots of S-parameter traces vs frequency. Default form for a 2-port renders a canonical 2×2 review panel (\|S11\|, \|S21\|, \|S12\|, \|S22\| in dB; row-major top-left to bottom-right with the standard "return loss top, forward gain top-right" layout). Falls back to a single \|S11\| dB trace for non-2-port networks. All variants route through `semilogx` (log frequency). Frequencies are scaled into Hz/kHz/MHz/GHz/THz from the data range (MATLAB `rfplot` `engunits`) and the axis title is `Frequency (GHz)` (etc.) so ticks are plain numbers. Group delay τ_g = −dφ/dω uses central differences on the unwrapped phase (forward/backward at the endpoints). Phase unwrap is the standard ±2π jump rule applied to the running cumulative correction. dB values are floored at −200 dB (mag2db clamp) to keep matched ports plottable. |
| `vswr` / `return_loss` / `insertion_loss` | `vswr(s, port)` / `return_loss(s, port)` / `insertion_loss(s, i, j)` | Phase 5 port-level metrics. VSWR caps at 1e6 to avoid `∞` on full-reflect ports; return/insertion loss floor at 200 dB on matched/blocked paths. All return real `Vector` of length `n_freqs`. Math layer `eval::sparam_analysis`. |
| `gammain` / `gammaout` | `gammain(s, gamma_load)` / `gammaout(s, gamma_source)` | 2-port only. Γin = S11 + S12·S21·ΓL/(1 − S22·ΓL); Γout symmetric. Termination arg accepts a complex scalar (broadcast) or a complex `Vector` of length `n_freqs`; wrong length errors. Hard error when the denominator vanishes (load lies on the output stability boundary). |
| `stabilityk` / `stabilitymu` | `stabilityk(s)` / `[mu1, mu2] = stabilitymu(s)` | 2-port only. Rollett K and µ1/µ2 single-number stability tests. K formula `(1−\|S11\|²−\|S22\|²+\|Δ\|²)/(2·\|S12·S21\|)`. µ1 > 1 ⇔ unconditional stability (equivalent for µ2). `stabilitymu` returns a `Value::Tuple` consumed by `[a, b] = stabilitymu(s)` destructuring. |
| `gammams` / `gammaml` / `gainmax` | `gammams(s)` / `gammaml(s)` / `gainmax(s)` | 2-port only. Simultaneous-conjugate-match terminations and the resulting maximum-available-gain MAG (when K > 1) or maximum-stable-gain MSG (when K ≤ 1). Returned in dB. Quadratic-root selection in `pick_quadratic_root` picks the root with magnitude < 1 (the physically realisable termination) for `gammams`/`gammaml`. |
| `stability_circles` / `gain_circles` | `stability_circles(s, "input"\|"output")` / `gain_circles(s, gain_db)` | 2-port only. Return a tagged `Value::Struct` with `__kind__ = "stability_circles"` or `"gain_circles"`, plus fields `centres` (complex Vector), `radii` (real Vector), `frequencies` (real Vector, Hz), `domain` (`"source"` or `"load"`). For `gain_circles`, the discriminant is clamped at 0 within 1e-9 (numerical wobble at the MAG boundary collapses the circle to a point); gains genuinely beyond MAG produce NaN radii. Render via `smith_circle()` in a loop over the struct's `centres`/`radii` fields. |
| `smith_circle` | `smith_circle(centre, radius)` / `smith_circle(centre, radius, label)` | Overlay a circle as a solid line series. On a Smith chart only the arc inside the unit disk is drawn (`smith::circle_in_unit_disk`, exact rim crossings; empty when the circle misses the disk); elsewhere a 96-vertex full circle. Used to render `stability_circles` / `gain_circles` results one frequency at a time. Empty/missing label keeps the circle out of the legend; negative or non-finite radius errors. Keeps the caller's hold state. |
| `interp_freq` | `interp_freq(s, freqs_new)` | Phase 6: linear interpolation of complex S-parameter values onto a new monotonic frequency grid. Two-finger walk for O(n_old + n_new). Rejects extrapolation outside the source range (RF data is bandlimited; extrapolating gives worse answers than failing). Returns an S-tagged sparameters struct with the new freqs and the same Z0. |
| `noise_freqs` / `nfmin` / `gamma_opt` / `rn` / `has_noise` | `noise_freqs(s)` etc. | Phase 6: accessors for the optional 2-port noise-parameter block carried by many `.s2p` files (5 columns: freq, Fmin_dB, \|Γopt\|, ∠Γopt°, Rn/Z0). The Touchstone reader picks them up automatically when present and attaches them as `noise_frequencies`/`nf_min`/`gamma_opt`/`rn` fields on the sparameters struct. Accessors error with a clear message if the network has no noise block; `has_noise` returns a guard Bool. Writer doesn't round-trip noise data yet — `save(s, "x.s2p")` emits S-only files. |
| `s2td` | `s2td(s, i, j)` / `s2td(s, i, j, "impulse"\|"step")` | Phase 6: time-domain (step / impulse) response of a single Sij(f) trace via IFFT. Builds a 2N-point conjugate-symmetric spectrum from the user's one-sided data, IFFTs, takes the real part. Returns Tuple `[t, y]` of length 2N. Requires a uniformly spaced freq grid (rejects with a clear message otherwise — caller can use `interp_freq` first). No DC extrapolation: for spectra starting at f₀ > 0, the result is the baseband-equivalent (band-limited-pulse) response — standard VNA TDR behaviour. Cumsum integration for "step" mode. |
| `s2smm` / `smm2s` | `s2smm(s)` / `smm2s(smm)` | Phase 6: 4-port single-ended ↔ mixed-mode conversion via the standard Bockelman/Eisenstadt orthogonal transformation `M = (1/√2)·[[1,0,-1,0],[0,1,0,-1],[1,0,1,0],[0,1,0,1]]`. Forward: `Smm = M · Sse · Mᵀ`. Inverse: `Sse = Mᵀ · Smm · M`. Port pairing: ports (1, 3) → diff pair 1, (2, 4) → diff pair 2; result port order `[d1, d2, c1, c2]`. Tags transition `S ↔ Smm`. 4-port only. |
| Touchstone v2 tolerance | n/a (parser behaviour) | Phase 6: reader now accepts `[Version] 2.0` plus `[Number of Ports]`, `[Number of Frequencies]`, `[Number of Noise Frequencies]`, `[Two-Port Data Order]`, `[Matrix Format]`, `[Network Data]`, `[Noise Data]`, `[End]`, `[Begin/End Information]`. `[Reference] <scalar>` overrides the `# R` header default; per-port `[Reference]` lists and `[Mixed-Mode-Order]` tables still error clearly. |
| `svd` | `svd(A)` / `svd(A, "econ")` / `svd(A, 0)` | SVD of a real or complex matrix, including wide and rank-deficient shapes. `s = svd(A)` → singular-value vector (length `min(m,n)`, descending). `[U, s, V] = svd(A)` → full `U` `m×m`, `V` `n×n`, `s` still a vector. `"econ"` / `0` → thin `U` `m×k`, `V` `n×k`. Economy reconstructs as `U*diag(s)*V'`. |
| `qr` | `[Q, R] = qr(A)` / `[Q, R, p] = qr(A)` / `qr(A, 0)` | Householder QR. One or two outputs are unpivoted: full `Q` is `m×m` and `R` is `m×n`. Three outputs column-pivot; `p` is a 1-based vector and `A(:, p) = Q*R`. `"matrix"` returns `P` with `A*P = Q*R`. `0` / `"econ"` is economy (`Q` `m×k`, `R` `k×n`), including with three outputs. One output is `R`. `R`'s diagonal is real and non-negative. |
| `null` | `null(A)` | Orthonormal nullspace from the SVD. Columns of `V` with `σ ≤ max(m,n)·eps·σ_max`. `n×0` when `A` has full rank. |
| `orth` | `orth(A)` | Orthonormal column space from the same SVD cutoff. |
| `pinv` | `pinv(A)` / `pinv(A, tol)` | Moore-Penrose pseudoinverse (`n×m`). Reciprocals only for `σ > tol`. Default tol `max(m,n)*eps*σ_max`. `pinv(0)` is 0. |
| `fzero` | `fzero(f, x0)` / `fzero(f, [a, b])` / `fzero(f, x0, tol)` | Real root of a lambda or function handle. A bracket must change sign (Brent). A scalar start searches outward until `f` changes sign against `f(x0)`. |
| `optimset` / `optimget` | `optimset(...)` / `optimget(opts, name [, default])` | MATLAB-style option struct for `fminsearch` / `lsq*` (`TolX`, `TolFun`, `MaxIter`, `MaxFunEvals`, `Display`, `Jacobian`, `Algorithm`). |
| `fminsearch` | `fminsearch(fun, x0 [, options])` | Nelder–Mead derivative-free minimization; multi-output `fval`, `exitflag`, `output`. |
| `lsqnonlin` | `lsqnonlin(fun, x0 [, lb, ub [, options]])` | Nonlinear least squares; default Algorithm `"trust-region-reflective"` (Coleman–Li), optional `"levenberg-marquardt"`; outputs through `jacobian`. |
| `lsqcurvefit` | `lsqcurvefit(fun, x0, xdata, ydata [, lb, ub [, options]])` | Curve fit: minimize `fun(p,xdata) - ydata` with the same backends as `lsqnonlin`. |
| `fliplr` | `fliplr(A)` | Reverse columns. A vector is a row, so it reverses. An N×1 matrix is unchanged. |
| `nextpow2` | `nextpow2(x)` | Smallest integer `p` with `2^p >= |x|`, elementwise. Complex uses `|z|`. `0 → 0`. |
| `state_init` | `state_init(n)` | Allocate FirState history buffer of length n; returns `Value::FirState` |
| `filter_stream` | `filter_stream(frame, h, state)` | Overlap-save FIR frame filter; returns Tuple `[y, state]`; history updated in-place |
| `audio_in` | `audio_in(sr, frame_size)` | Create `Value::AudioIn` descriptor (metadata only; no I/O) |
| `audio_out` | `audio_out(sr, frame_size)` | Create `Value::AudioOut` descriptor (metadata only; no I/O) |
| `audio_read` | `audio_read(src)` | Read one frame of f32 LE samples from stdin; raises `ScriptError::AudioEof` on clean EOF |
| `audio_write` | `audio_write(dst, y)` | Write real parts of frame as f32 LE to stdout; flushes after each call |
| `figure` | `figure()` / `figure("f.html")` / `figure(N)` | Create new figure (returns numeric handle) or switch to figure N; each figure has its own state and output mode (TUI/HTML/viewer) |
| `figure_live` | `figure_live(rows, cols)` | Open persistent live terminal plot; returns `Value::LiveFigure`; errors if not a tty |
| `plot_update` | `plot_update(fig, panel, y)` / `plot_update(fig, panel, x, y)` | Replace panel data (1-based panel); no immediate redraw |
| `plot_labels` | `plot_labels(fig, panel, title, xlabel, ylabel)` | Set title and axis labels on a live panel |
| `plot_limits` | `plot_limits(fig, panel, xlim, ylim)` | Set fixed axis limits on a live panel (`[lo, hi]` vectors) |
| `axis` | `axis("equal")` / `axis("auto")` / `axis([xmin, xmax, ymin, ymax])` | Lock visual aspect to 1:1 (string form) or set both axis limits at once (numeric form). String `"equal"` is honored across all four rendering backends (SVG, Plotly HTML, ratatui, viewer) — used by `nyquist` and any plot where geometric shape matters (parametric circles, complex-plane scatters). |
| `figure_draw` | `figure_draw(fig)` | Flush all panels to terminal in one atomic refresh |
| `figure_close` | `figure_close(fig)` | Drop `LiveFigure`, restoring terminal; also fires via `Drop` on script exit |
| `mag2db` | `mag2db(X)` | 20·log10(|X|) element-wise, floored at −200 dB (1e-10 floor) |
| `sparse` | `sparse(I, J, V, m, n)` / `sparse(A)` | Build sparse matrix from COO triples (1-based), or convert dense→sparse |
| `sparsevec` | `sparsevec(I, V, n)` | Build sparse vector of length n from 1-based indices and values |
| `speye` | `speye(n)` | n×n sparse identity matrix |
| `spzeros` | `spzeros(m, n)` | m×n all-zero sparse matrix |
| `full` | `full(S)` | Convert sparse to dense; identity for dense inputs |
| `nnz` | `nnz(S)` | Number of stored non-zero entries; numel for dense |
| `table` | `table(a, b, ...)` / `table(..., "VariableNames", names)` | Table of named columns with one row count. A bare variable names its column; an expression is `VarN`. A matrix is one numeric column per matrix column. A vector stays one column. A string array is one text column. A scalar `true`/`false` is a one-row logical column |
| `height` | `height(x)` | Rows: `size(x, 1)`. A vector is `1 × length`, so `height(v)` is 1 |
| `width` | `width(x)` | Columns: `size(x, 2)`. `width(v)` of a vector is `length(v)` |
| `head` | `head(T)` / `head(T, n)` | First rows of a table (default 8), as a table |
| `tail` | `tail(T)` / `tail(T, n)` | Last rows of a table (default 8), as a table |
| `readtable` | `readtable(file)` / `readtable(file, Name, Value, …)` | CSV with header → `table`. Options: `Delimiter`, `NumHeaderLines`, `VariableNamingRule` (`modify`/`preserve`). Missing cells → `NaN`. Quoted fields supported |
| `writetable` | `writetable(T, file)` / `writetable(T, file, "Delimiter", d)` | Write table CSV with header |
| `udpport` | `udpport(port)` / `udpport(..., "Address", …)` / `"Timeout"` / `"ByteOrder"` | UDP receive socket (`std::net` only). Default bind `127.0.0.1`; all interfaces need explicit `Address` |
| `read` | `read(u)` / `read(u, "double"\|"binary"\|"string")` | One UDP datagram → vector or string; timeout → `[]` / `""`. udpport handle only |
| `readline` | `readline(u)` | One UDP datagram as a line (see `configureTerminator`) |
| `configureTerminator` | `configureTerminator(u, "LF"\|"CR"\|"CR/LF"\|s)` | Terminator for `readline` |
| `flush` | `flush(u)` / `flush(u, "input")` | Drain pending UDP input |
| `udpclose` | `udpclose(u)` | Close UDP socket (`clear u` also works) |
| `iscell` | `iscell(x)` | `true` if x is a string array, `false` otherwise |
| `issparse` | `issparse(x)` | 1 if sparse, 0 otherwise |
| `nonzeros` | `nonzeros(S)` | Vector of non-zero values in storage order |
| `find` | `find(v)` / `find(M)` / `[I, V] = find(v)` / `[I, J] = find(M)` / `[I, J, V] = find(M)` / sparse forms | Nargout-aware. Dense vector → 1-based element indices; dense matrix → column-major linear indices; `Tensor3` → column-major linear indices (`[I, J]` merges the trailing dims into `J`, MATLAB's N-D rule; `[I, J, V]` adds values). A logical array returns the 1-based column-major positions of `true`. Multi-output forms return row+col subscripts (and optionally values; a logical value row is logical). Sparse vector → `[I, V]`; sparse matrix → `[I, J, V]`. Element `M(i, j)` sits at linear index `(j - 1) * nrows + i`. |
| `ind2sub` | `[I, J] = ind2sub(sz, IND)` / `[I, J, K] = ind2sub(sz, IND)` / `ind2sub(sz, IND)` | 1-based column-major linear index to subscripts. `sz` is a size vector (rows first), rank ≤ 3. One output merges every dimension and is the linear index. Fewer outputs fold trailing sizes into the last subscript; extra outputs are 1. The result has the shape of `IND`. An index outside `1:prod(sz)` is an error |
| `sub2ind` | `sub2ind(sz, I, J)` / `sub2ind(sz, I, J, K)` | Subscripts to that linear index. A one-element subscript is repeated; other subscript arrays must be the same size. A trailing size of 1 may be omitted. An extra subscript pads `sz` with 1 and must be 1. Out of range is an error |
| `spsolve` | `spsolve(A, b [, mode] [, ordering])` | Solve A×x = b. `mode` is `"auto"` (default), `"cholesky"`, or `"lu"`. `ordering` is `"auto"` (default), `"identity"`/`"natural"`, `"amd"`, or `"nd"`. Auto (`eval/sparse_auto.rs`, shared with sparse `\`): Hermitian + real-positive diagonal → Cholesky; else, if removing the row singletons (`pin_dirichlet` rows) leaves a Hermitian block → those unknowns are `b(k)/A(k,k)` and the block goes to Cholesky (`ReducedChol`); else, or on a non-positive pivot, LU. `"cholesky"` errors on a non-Hermitian matrix (0.3.84 silently mis-solved). Auto ordering (Cholesky and LU, since 0.3.86): nested dissection or natural by predicted fill of the `A + Aᵀ` pattern (`SpdAutoOrdering`); `ordering_hint` is not consulted. Returns an `n×1` column (1×1 → scalar; 1-D before 0.3.86). Real-vs-complex auto-detection at the entries level. Dense Value::Matrix input still uses the legacy dense Gaussian elimination. |
| `pcg` | `x = pcg(A, b [, tol, maxit, M1, M2, x0])` / `[x, flag, relres, iter, resvec] = pcg(...)` | Preconditioned conjugate gradients for Hermitian positive definite `A` (matrix or handle). MATLAB defaults (`tol = 1e-6`, `maxit = min(n, 20)`, `[]` = default), flags 0 converged / 1 maxit / 2 preconditioner not finite / 3 stagnated / 4 breakdown, best iterate on failure, `n×1` `x`, `(iter+1)×1` `resvec`. `M = M1*M2` as matrices (triangular/diagonal substituted, others factored once) or handles `mfun(r) = M\r`. Fewer than two outputs: MATLAB's message (stdout when converged, stderr warning otherwise); with `flag`, silent. Evaluator-level (handles), not in the registry |
| `ichol` | `L = ichol(A [, opts])` | Incomplete Cholesky of sparse SPD `A` (lower triangle read): sparse lower `L`, `L*L' ≈ A`. `opts.type` `"nofill"` (default) / `"ict"` + `droptol`; `michol` `"on"` keeps row sums (real only); `diagcomp` shifts the diagonal; `shape` `"upper"` returns `L'`. Nonpositive pivot errors |
| `chol` | `R = chol(A)` / `[R, p] = chol(A)` / `[R, p, P] = chol(S)` / `chol(A, "lower")` / `"vector"` / `"matrix"` / ordering (3 outputs) | MATLAB `chol` (sparse since 0.3.88, `eval/sparse_chol.rs`): upper `R` with `R'*R = A` (sparse `A` → sparse `R`, natural order), or `L` with `L*L' = A` from the lower triangle. Reads one triangle, mirrored, so a symmetric permutation cannot mix triangles. One output errors if a pivot is not positive, including a diagonal that is not real. `[R, p]` does not error: `p` is 0 or the 1-based failing pivot; dense `R` is then `(p−1)×(p−1)`, sparse `R` is `(p−1)×n` (`SparseChol::factor_flagged`). Sparse `[R, p, P]`: `R'*R = P'*S*P` with `SpdAutoOrdering` (or `"nd"` / `"amd"` / `"natural"`); `"vector"`: `R'*R = S(q, q)`, `q` a `1×n` row. Dense `[R, p, P]` errors (MATLAB). Before 0.3.88 a sparse `chol` returned a handle for `solve`. |
| `decomposition` | `dA = decomposition(A [, "auto" \| "chol" \| "lu" \| "qr"] [, "upper" \| "lower"])`, `dA \ b`, `b / dA` (chol) | MATLAB `decomposition` (`eval/decomposition.rs`, `Value::Decomposition`): factor once, solve many. Sparse auto = sparse `\`'s `AutoFactor` (incl. triangular and `pin_dirichlet` reduction); sparse `"chol"` mirrors one triangle and uses `SpdAutoOrdering`; dense uses `linsys::DenseFactor` (triangular / Cholesky / LU / pivoted QR). `dA.Type` (`chol`, `lu`, `qr`, `triangular`, `diagonal`), `dA.MatrixSize`. A real factor takes a complex `b`. `solve(dA, b)` also works. |
| `lu` | `F = lu(A [, ordering])` / `[L, U, P] = lu(A)` / `[L, U, p] = lu(A, "vector")` | Sparse `A` returns an opaque LU factor handle (partial pivoting, threshold 0.1) for `solve(F, b)`. Dense `A` returns `[L, U]` (`L*U = A`, permutation absorbed) or `[L, U, P]` (`P*A = L*U`). `"vector"` returns a 1-based row `p` (`size` `[1, n]`) with `A(p, :) = L*U`. One dense output is an error. |
| `mldivide` | `A \ b` / `mldivide(A, b)` | A vector on the right is a column; one solution is `n×1`. A triangular square uses a triangular solve. A Hermitian positive-definite square uses Cholesky. Any other square uses LU, including a zero pivot (`Inf` and a singular warning). Rectangular systems use column-pivoted QR and a basic solution (free variables 0). A scalar `A` divides element-wise. Square sparse `A` uses substitution when it is diagonal or triangular with a full diagonal (0.3.88; `R \ b` for a `chol` factor; `R' \ b` / `R.' \ b` on a workspace variable are fused and never form `R'`), else `spsolve`'s auto path (Cholesky, Cholesky after removing `pin_dirichlet` row singletons, or LU), one factorization for all columns of `b`, and also returns `n×1` (0.3.86); a real `A` takes a complex `b`. `linsolve` uses this same path. |
| `mrdivide` | `B / A` / `mrdivide(B, A)` | Solves `X*A = B` via `(A' \ B')'`. A scalar numerator uses this path. A scalar denominator stays element-wise. |
| `roots` | `roots(p)` | Roots of a polynomial with descending-power coefficients `p` (companion-matrix eigendecomposition) |
| `poly` | `poly(r)` / `poly(A)` | Monic descending-power coefficients from roots `r`, or characteristic polynomial `det(λI − A)` of square `A` (via eigenvalues). Empty → `1`. Real result for real / conjugate-closed roots. Inverse of `roots` up to ordering / roundoff. |
| `polyfit` | `polyfit(x, y, n)` / `[p, S, mu] = polyfit(x, y, n)` | Degree-`n` least-squares polynomial, descending powers, via QR. One output is unscaled. `S` has `R`, `df`, `normr`. `mu = [mean(x), std(x)]` centers `x` and changes `p`. |
| `polyval` | `polyval(p, x)` / `polyval(p, x, S, mu)` | Horner evaluation. The result has the shape of `x`. With `mu`, `x` is centered first. |
| `interp1` | `interp1(x, y, xi [, method [, "extrap" or fill]])` | `linear` (default), `nearest`, `previous`, `next`, `spline` (not-a-knot), `pchip` (Fritsch–Carlson), `makima`. NaN outside the range unless `"extrap"` or a numeric fill. |
| `solve` | `x = solve(F, b)` | Back-solve `b` through a sparse `lu()` handle (or a `decomposition`). A real LU handle refuses a complex `b`. A sparse matrix (e.g. `R` from `chol`) errors with the three replacements (`S \ b`, `decomposition(S, "chol")`, `[R, p, P] = chol(S)`). |
| `eig` | `e = eig(A)` / `[V, D] = eig(A)` / `e = eig(A, B)` / `[V, D] = eig(A, B)` / `eig(A [, B], "vector"\|"matrix")` | Nargout-aware dense eigendecomposition. 1-output returns the `N×1` column vector of eigenvalues; 2-output returns `[V, D]` where `V` is the eigenvector matrix and `D` is a **diagonal matrix** of eigenvalues (matlab convention; `diag(D)` extracts the vector). The optional trailing string flag (matlab convention) overrides D's shape: `"vector"` forces an N×1 column, `"matrix"` forces an N×N diagonal — composes with both the standard and generalized forms. Two-arg form solves the generalized problem `A·v = λ·B·v` by reducing to standard `eig(inv(B)·A)`; requires B invertible. SPD-aware Cholesky reduction and QZ for non-invertible B are deferred. Algorithm: `dense_eig` — Hermitian tridiagonal + implicit QL (real ascending eigenvalues, orthonormal vectors); real Francis double-shift QR; complex single-shift QR. Eigenvectors come from the Schur form. Inf/NaN and non-convergence are errors. |
| `eigs` | `[V, D] = eigs(A, n [, which])` / `[V, D] = eigs(A, B, n [, which])` | Sparse partial eigensolver. Returns the `n` smallest (`"sm"`, default) or largest (`"lm"`) eigenpairs. Standard problem `A x = λ x` or generalized `A x = λ B x` for B SPD. Auto-routes Hermitian inputs to hand-rolled Lanczos (with full reorthogonalization), general inputs to hand-rolled Arnoldi. Smallest-magnitude pairs of a real matrix use shift-and-invert; a Hermitian eigenvalue is stored with imaginary part exactly 0. The small dense problem is cyclic Jacobi (symmetric) or `dense_eig` (general). Implicit restart is deferred. |
| `loglog` | `loglog(x, y [, opts])` | Log-log line plot. Data stays in real units; both axes are `AxisScale::Log` with decade ticks. x and y must be strictly positive. `xlim`/`ylim` are in those units on the terminal, SVG, and PNG. |
| `semilogx` | `semilogx(x, y [, opts])` | Logarithmic x, linear y. Real data, decade ticks on x. x must be strictly positive. `xlim`/`ylim` are in data units on the terminal, SVG, and PNG. |
| `semilogy` | `semilogy(x, y [, opts])` | Linear x, logarithmic y. Real data, decade ticks on y. y must be strictly positive. `xlim`/`ylim` are in data units on the terminal, SVG, and PNG. |
| `polar` | `polar(theta, r [, opts])` | Polar plot via Cartesian pre-transform `(r·cos θ, r·sin θ)`. theta in radians; both real-valued. |
| `frame` | `frame()` | Snapshot the current figure into the per-thread animation frame buffer, then strip trace data from FIGURE so the next loop iteration starts clean. Subplot layout, axis labels, titles, limits, hold, and grid setting are preserved. `figure()` / `figure(N)` clears the buffer. |
| `saveanim` | `saveanim(path)` / `saveanim(path, fps)` | Flush the animation buffer to disk. Path extension picks the format: `.html` / `.htm` → self-contained Plotly animation with play/pause + slider; `.gif` → animated GIF (per-frame NeuQuant palette). `fps` defaults to 10. Errors on empty buffer or unsupported extension. Buffer is drained on success. MP4 / SVG animation deferred. |
| `spdiags` | `spdiags(V, D, m, n)` | Build sparse matrix from diagonals; D=0 main, >0 super, <0 sub |
| `sprand` | `sprand(m, n, density)` | Random sparse matrix with ~density×m×n non-zeros, values in [0,1) |
| `laplacian_1d` | `laplacian_1d(n [, dx] [, bc])` | Sparse tridiagonal Laplacian on a 1-D grid. `bc` is `"dirichlet"` (default), `"neumann"`, or `"periodic"`. |
| `laplacian_2d` | `laplacian_2d(nx, ny [, dx, dy] [, bc])` | Sparse 5-point Laplacian. Approximates `+∇²`. Column-major ordering `V(i, j) → (j-1)*ny + i`. `bc` string selects Dirichlet (default), Neumann (zero-flux; constants in null space), or Periodic (wrap; constants in null space). |
| `laplacian_3d` | `laplacian_3d(nx, ny, nz [, dx, dy, dz] [, bc])` | Sparse 7-point Laplacian on the `Tensor3` grid (axis 0 = y, axis 1 = x, axis 2 = z). Flat index `k = ((kk-1)*nx + (j-1))*ny + i`. Same `bc` semantics. |
| `laplacian_eps_2d` | `laplacian_eps_2d(eps_map [, dx, dy] [, bc])` | Variable-coefficient `∇·(ε∇)` via flux-conservative discretization with harmonic-mean half-cell coefficients. `eps_map` is `(ny, nx)` real or complex. Setting `eps_map ≡ 1` reduces to `laplacian_2d`. For magnetostatics pass `1./mu_map`. |
| `laplacian_eps_3d` | `laplacian_eps_3d(eps_map [, dx, dy, dz] [, bc])` | 3-D form of `laplacian_eps_2d`: 7-point stencil, harmonic-mean coefficients on all six faces. `eps_map` is a `(ny, nx, nz)` `Tensor3`, real or complex; each axis ≥ 2. Ordering is `laplacian_3d`'s (`ijk2k`). Uniform `eps_map ≡ c` gives `c * laplacian_3d(nx, ny, nz, ...)`. Real-stored maps build without widening. |
| `laplacian_scpml_2d` | `laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy] [, bc])` | Sparse complex 2-D SC-PML operator `(1/sx_e)∂x(1/sx_h)∂x + (1/sy_e)∂y(1/sy_h)∂y`, `laplacian_2d` ordering. `s_e(j)` per cell, `s_h(j)` on the face between `j` and `j+1`. `"neumann"` reproduces `rustlab_em`'s `fdfd_tmz_pml_2d`; `"dirichlet"` (default) uses the boundary cell's `s_e` on the wall face; `"periodic"` wraps through `s_h(n)`. All stretches 1 = `laplacian_2d`. `diag(sx_e·sy_e)·A` is complex symmetric |
| `scpml_stretch` | `[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega [, order])` | Cell and face stretch `1 + jσ/(ωε0)` for a polynomial (default cubic) PML of `npml` cells at both ends of `n` cells; `1×n` rows; one output is `s_e` |
| `ij2k` | `ij2k(i, j, ny)` | Column-major grid → flat index. Third arg is **ny** (row count), not nx. |
| `k2ij` | `[i, j] = k2ij(k, ny)` | Inverse of `ij2k`. Third arg same caveat. |
| `ijk2k` | `ijk2k(i, j, kk, ny, nx)` | 3-D version of `ij2k`. Last two args are `ny`, `nx` (Tensor3 convention). |
| `k2ijk` | `[i, j, kk] = k2ijk(k, ny, nx)` | Inverse of `ijk2k`. |
| `sprintf` | `sprintf(fmt, args...)` | Like `fprintf` but returns the formatted string |
| `commas` | `commas(x)` / `commas(x, prec)` | Format number with thousands separators; returns Str |
| `error` | `error(msg)` | Halt script execution with a runtime error message |
| `sleep` | `sleep(seconds)` | Pause execution for a non-negative scalar duration; fractional seconds OK |
| `tic` / `toc` | `tic` / `t = toc` | Wall-clock stopwatch (bare or with parens; bare form resolves via an env-miss fallback in `Expr::Var`, so user variables shadow). `tic` restarts; `toc` returns elapsed seconds without clearing (repeatable splits); `toc` before any `tic` errors. Thread-local — a `tic` inside a `parmap` worker times that worker. Both on the cache-purity denylist. |
| `ellipke` | `K = ellipke(m)` / `[K, E] = ellipke(m)` | Complete elliptic integrals of the first/second kind via 12-iteration AGM. **Parameter convention m = k²** (pass the squared modulus). Domain [0, 1]; `m = 1` → `(Inf, 1)` exactly. Elementwise over scalar/vector/matrix; registered via `register_nargout` (single output = K). |
| `pin_dirichlet` | `[A, b] = pin_dirichlet(A, b, mask_or_indices, values [, "scale", s])` | Dirichlet enforcement: pinned row k becomes `d_k·e_k` (whole row zeroed — correct for `laplacian_eps_2d` too), `b(k) = d_k·value`. Columns stay, so the result is not symmetric; sparse `\` / `spsolve` auto (0.3.85) set pinned unknowns to `b(k)/d_k` exactly and Cholesky the symmetric rest, `chol(A)` does not. Default `d_k = \|A(k,k)\|` (else row max, else 1) so an LU (`"lu"` mode) keeps the pivot at small `h`; `"scale", s` fixes `d_k = s` (`1` = identity row). Mask (matrix/tensor, column-major `ij2k`/`ijk2k` order) or 1-based index vector; scalar or per-pin values; sparse (ordering hint preserved) or dense square A; b orientation preserved. `nargout==1` is an error (dropping the modified b is a physics footgun). A caller that rewrites `b` on pinned rows afterwards needs `"scale", 1` or `b(k) = A(k,k)·value` (Lesson 15 C′ came out ~13.7× low without it). |
| `trapz` | `trapz(v)` / `trapz(x, v)` / `trapz(M)` / `trapz(x, M)` | Trapezoidal integration; unit or explicit spacing. Matrices integrate per column → 1×ncols row (1-D-shaped inputs stay scalar, matching `sum`/`mean`); `length(x)` must equal `rows(M)`. |
| `cumtrapz` | `cumtrapz(Y)` / `cumtrapz(X, Y)` / `cumtrapz(Y, dim)` / `cumtrapz(X, Y, dim)` | Cumulative trapezoidal integral. First sample is 0. A scalar second argument is a dimension. Vectors and 1×N / N×1 keep orientation; a true matrix defaults to dim 1. |
| `diff` | `diff(X)` / `diff(X, n)` / `diff(X, n, dim)` | Adjacent difference, repeated `n` times (`n = 0` returns `X`). Vectors and 1×N / N×1 keep orientation; a true matrix defaults to dim 1. |
| `min` | `min(v)` / `min(M)` / `min(a, b)` / `min(M, [], dim)` / `[m, i] = min(...)` | Vector or 1-D matrix → scalar. Matrix → row of column mins (default dim 1). Two-argument form is elementwise over any mix of scalars/vectors/matrices with `+`-style implicit expansion (per element, NaN loses to non-NaN). 3-arg empty-placeholder form selects axis. **Multi-return** `[m, i]` available for the 1-arg vector/matrix and 3-arg axis forms; index is the 1-based first-occurrence position. Multi-return on the two-argument elementwise form errors. **Comparison key:** real value for purely-real input; magnitude `|z|` for complex input (diverges from MATLAB on equal magnitudes — rustlab uses first-occurrence, MATLAB uses phase-angle tie-break). NaN entries are skipped; all-NaN input errors. |
| `max` | `max(v)` / `max(M)` / `max(a, b)` / `max(M, [], dim)` / `[m, i] = max(...)` | Same shape and semantic rules as `min`. |
| `argmin` | `argmin(v)` / `argmin(M)` / `argmin(M, dim)` | Vector → scalar 1-based index. Matrix → row of per-column argmins (default dim 1); `dim=2` → column of per-row argmins. Comparison key and NaN/tie-break rules match `min` exactly, so `[~, i] = min(v)` and `argmin(v)` always agree. |
| `argmax` | `argmax(v)` / `argmax(M)` / `argmax(M, dim)` | Same shape and semantic rules as `argmin`. |
| `surf` | `surf(Z)` / `surf(X, Y, Z)` / `surf(X, Y, Z, cmap)` | 3D surface plot; viewer renders interactive rotate/zoom, HTML emits Plotly 3D, SVG/PNG draws a static isometric wireframe, terminal falls back to a heatmap |
| `heatmap` | `heatmap(M)` / `heatmap(M, "title")` / `heatmap(xlabels, ylabels, M [, "title" [, "colormap"]])` | Continuous-value heatmap with optional categorical axis labels. Row 0 at top. HTML emits Plotly `type:"heatmap"` with `x:`/`y:` text arrays for labels and `autorange:"reversed"` on yaxis. SVG/PNG renders cells (same path as `imagesc`) plus categorical tick formatters when both label vectors are provided. |
| `image` | `image(M)` / `image(M, "colormap")` / `image(R, G, B)` | Raw pixel display, no normalisation, values clamped to `[0, 255]`. RGB form requires three real matrices of identical shape. Stores pre-rendered RGBA on `HeatmapData` (`HeatmapKind::ImageRgba`). HTML emits Plotly `type:"image"`; SVG/PNG draws RGBA rectangles directly with no colorbar gutter. Row 0 at top. |
| `contour` | `contour(Z)` / `contour(X, Y, Z [, nlevels|levels [, "color" or "title"]])` | Line contours via marching squares. Default 10 auto-spaced round-number levels. Honours `hold on` for overlay on `imagesc`. Color spec: single-letter (k/r/g/b/c/m/y/w) or full name. Terminal: not rendered (one-time warning). HTML: Plotly contour trace. SVG/PNG: line segments. |
| `contourf` | `contourf(Z)` / `contourf(X, Y, Z [, nlevels|levels [, "title"]])` | Filled contours. Same level handling as `contour`. HTML: Plotly contour with `coloring="fill"` (exact). SVG/PNG: per-cell discrete-band approximation (exact polygon fill is HTML-only in v1). Colormap: viridis. |
| `quiver` | `quiver(X, Y, U, V [, scale or "normalized" or "title" or "color"])` / `quiver(U, V [, ...])` | Arrow plot of a 2-D vector field. Arrows auto-scale to the 95th percentile of the field magnitudes with per-arrow clamp to one cell × scale (outliers can't blank the plot); `"normalized"` stores unit vectors (direction-only view; checked before the title fallback); decimation = stride indexing, documented. NaN entries skipped. Honours `hold on` for overlay on `imagesc` / `contour`. Terminal: not rendered (deferred warning, silenced by savefig/saveanim). HTML: scatter line trace with null-separated arrows. SVG/PNG: plotters line + head polyline per cell. |
| `streamplot` | `streamplot(X, Y, U, V [, density or seeds or "title" or "color"])` | Streamlines integrated via RK4 forward+backward from a seed grid (or explicit Nx2 seeds matrix), clipped at the domain boundary. NaN in `U` / `V` terminates a trace locally. Midpoint arrowhead per streamline. Same `hold on` / backend behaviour as `quiver`. Default density ≈ one seed per grid cell. |
| `gradient` | `gradient(v)` / `gradient(v, h)` / `gradient(v, x)` / `gradient(..., "order", 2)` / `[Fx, Fy] = gradient(F)` / `gradient(F, dx, dy)` | 1-D: endpoints first-order by default (MATLAB), `"order", 2` for second-order one-sided (`gradient_1d_order` / `gradient_1d_coords_order`), interior central, same orientation as the vector (or 1×N / N×1). 2-D: rows index y, columns index x; 2nd-order central interior, 2nd-order one-sided boundaries; each axis length ≥ 3. Complex inputs supported. |
| `divergence` | `divergence(Fx, Fy)` / `divergence(Fx, Fy, dx, dy)` | 2-D divergence ∂Fx/∂x + ∂Fy/∂y; Fx and Fy must share shape. Same stencils as `gradient`. |
| `curl` | `curl(Fx, Fy)` / `curl(Fx, Fy, dx, dy)` | Z-component of ∇×F (2-D scalar curl ∂Fy/∂x − ∂Fx/∂y). Same stencils as `gradient`. |
| `gradient3` | `[Fx, Fy, Fz] = gradient3(F)` / `gradient3(F, dx, dy, dz)` | 3-D gradient on a uniform grid. F is a Tensor3; axis 0 = y, axis 1 = x, axis 2 = z. Returns three Tensor3s. Same stencils and shape requirements as `gradient`. |
| `divergence3` | `divergence3(Fx, Fy, Fz)` / `divergence3(Fx, Fy, Fz, dx, dy, dz)` | 3-D divergence ∂Fx/∂x + ∂Fy/∂y + ∂Fz/∂z; all three components must share shape. Returns a Tensor3. |
| `curl3` | `[Cx, Cy, Cz] = curl3(Fx, Fy, Fz)` / `curl3(Fx, Fy, Fz, dx, dy, dz)` | 3-D curl ∇×F. Returns three Tensor3s: Cx = ∂Fz/∂y − ∂Fy/∂z, Cy = ∂Fx/∂z − ∂Fz/∂x, Cz = ∂Fy/∂x − ∂Fx/∂y. |
| `rect_mask` | `rect_mask(X, Y, x0, y0, w, h)` / `rect_mask(..., "coverage", K)` | Axis-aligned rectangle mask on a meshgrid. Returns an ny×nx real-valued matrix with 1.0 inside `[x0, x0+w] × [y0, y0+h]` (inclusive on all four sides) and 0.0 outside. |
| `disk_mask` | `disk_mask(X, Y, xc, yc, r)` / `disk_mask(..., "coverage", K)` | Closed-disk mask. Returns an ny×nx real-valued matrix with 1.0 where `(X-xc)² + (Y-yc)² ≤ r²` and 0.0 elsewhere. |
| `polygon_mask` | `polygon_mask(X, Y, verts)` / `polygon_mask(..., "coverage", K)` | Polygon mask via even-odd ray casting. `verts` is N×2 (each row `[x, y]`); polygon is implicitly closed. Degenerate inputs (<3 vertices or all-collinear) return all-zero. |
| mask `"coverage", K` | `disk_mask(X, Y, xc, yc, r, "coverage", K)` (same for `rect_mask` / `polygon_mask`) | Area-fraction map in [0, 1]: fraction of each meshgrid cell's K×K sub-samples inside the shape. Cell centred on its node; `K = 1` is the binary mask bit for bit; integer `K` in 1..1024; area error ≤ perimeter·h/K. |
| `fdtd3d` | `sim = fdtd3d(nx, ny, nz, dx, dy, dz [, "courant", s] [, "threads", n])` | Opaque 3-D Yee grid, vacuum with PEC walls until `fdtd_media` / `fdtd_pec` / `fdtd_cpml` (`type_name` `fdtd3d`). `dt = s / (c0·sqrt(1/dx² + 1/dy² + 1/dz²))`, `s` in `(0, 1]` (default 0.99; `s > 1` errors at setup). `"threads"` is `0` (shared pool, default) or `1` (serial); the two options may be in either order. A grid of 8,192 cells or more updates E and H, the CPML correction, and the near-to-far phasors, on the pool unless `threads` is 1. The result matches one thread bit for bit, including the port record. Each n ≥ 2. Assignment shares the grid. |
| `fdtd_info` | `fdtd_info(sim)` | Struct: `nx`, `ny`, `nz`, `dx`, `dy`, `dz`, `dt`, `courant`, `steps`, `bytes` (includes CPML and NTFF storage), `c0`, `cpml` (1×6, `[xmin xmax ymin ymax zmin zmax]`), `ntff` (armed frequency count, 0 if off), `threads` (0 or 1). |
| `fdtd_media` | `fdtd_media(sim, eps_r [, mu_r [, sigma]])` | Cell-centred materials: real scalars or `ny × nx × nz` Tensor3s (`eps_r`, `mu_r` > 0; `sigma` S/m ≥ 0; complex `eps_r` errors). Arithmetic-mean edge bake; replaces an earlier call; recomputes `dt` from `c0/sqrt(min eps·min mu)`, never above vacuum. Only before the first step. |
| `fdtd_pec` | `fdtd_pec(sim, mask)` / `fdtd_pec(sim, axis, index, mask2d)` | PEC metal, cumulative. Volume: every E edge of each nonzero cell of a Tensor3 mask. Face: node plane `index` (`1 .. n+1`) of `"x"` (j) / `"y"` (i) / `"z"` (k), mask in the `fdtd_slice` layout or a scalar; an edge is PEC when both end nodes are set. Only before the first step; may not cover a source edge. |
| `fdtd_cpml` | `fdtd_cpml(sim, n [, key, value...])` / `fdtd_cpml(sim, face, n)` | CPML inside the PEC walls, thickness `n` on each enabled face. Keys: `sigma_factor` (1), `kappa_max` (1), `alpha_max` (0), `order` (3), `alpha_order` (1). Faces `xmin`, `xmax`, `ymin`, `ymax`, `zmin`, `zmax`; `0` turns that face off. `n = 0` removes it. Only before the first step. Does not change `dt`. `σ` is not scaled by `eps_r` in the slab. |
| `gaussian_pulse` | `gaussian_pulse(t, t0, tau [, f0])` | `exp(-((t-t0)/tau)²)·cos(2π f0 (t-t0))`, shape of `t` (scalar / vector / matrix). Pure. |
| `fdtd_source` | `fdtd_source(sim, comp, i, j, k, "soft"\|"hard", "gaussian", t0, tau)` / `(..., "modulated", t0, tau, f0)` / `(..., waveform)` | E-edge source (`ex`/`ey`/`ez`). Soft: `E −= (dt/ε0)·g/(N·Δ)`; hard: `E = −g/(N·Δ)`. A consecutive range on the component's own axis index is a stack of `N` edges. Vector waveforms are sampled per step; past the end soft adds 0 and hard releases. Only before the first step; PEC-wall and `fdtd_pec` edges error. A hard source cannot share an edge with a port. |
| `fdtd_port` | `id = fdtd_port(sim, comp, i, j, k, Z0, "gaussian", t0, tau)` / `(..., "modulated", t0, tau, f0)` / `(..., waveform)` | One series lumped port. `Z0` ohms is split across a consecutive stack and baked as extra edge conductivity. Each edge subtracts `(dt/ε0)·Cb·Vg/(Z0·Area)`. Returns `1`. A second call errors and names S21. Records `V = −Σ E·Δ` and the Ampère current around the first edge. Only before the first step; a PEC or hard-source edge errors. |
| `fdtd_s11` | `s = fdtd_s11(sim)` / `fdtd_s11(V, I, dt, Z0)` / options `"window"`, `"nfft"`, `"decay"`, `"port"` | 1-port `sparameters` S11. No window unless `"hann"` (steady tones). `"nfft"` zero-pads (interpolation). `fdtd_s11(sim)` refuses an undecayed pulse. FFT of `I` is multiplied by `exp(+j ω dt/2)`. DC dropped. `|S11|` is not clipped. |
| `fdtd_probe` | `id = fdtd_probe(sim, comp, i, j, k)` | Record one component every step (E at `n·dt`, H at `(n−½)·dt`). Returns the 1-based probe column. Only before the first step. |
| `fdtd_run` | `out = fdtd_run(sim, nsteps)` | Advance; returns the `fdtd_record` struct plus `seconds`, `cell_updates`, `cell_rate`. Ctrl+C: prints `interrupted`, returns the partial record with `interrupted = true`. Notebook preemption: `ScriptError::Cancelled`. |
| `fdtd_step` | `out = fdtd_step(sim [, n])` | Same kernel and struct as `fdtd_run` (default one step, no Ctrl+C guard for one step). Split runs are bit-identical to one run. |
| `fdtd_record` | `rec = fdtd_record(sim)` | `t` (1 × steps), `dt`, `steps`, `probe` (steps × nprobes), `V` / `I` (steps × nports, 0 or 1), `Z0` (one resistance per port), `interrupted`. |
| `fdtd_slice` | `M = fdtd_slice(sim, comp, axis, index)` | One plane copied out: `"z", k` → ny × nx; `"y", i` → nx × nz; `"x", j` → ny × nz. |
| `fdtd_ntff` | `fdtd_ntff(sim, freqs [, "margin", m])` | Arm the near-to-far surface before the first step. `freqs` in Hz. Default margin 2 cells inside CPML. Empty `freqs` disarms. v1: CPML on all six faces, homogeneous lossless exterior, at least 10 cells per background wavelength. |
| `fdtd_farfield` | `pat = fdtd_farfield(sim, theta, phi [, "origin", xyz] [, "decay", "pulse"\|"off"])` | `Etheta` and `Ephi` phasors (V·s), flux directivity, and port-power gain / realized gain (`NaN` with no port or non-positive power). Default origin is the box centroid. `"decay", "pulse"` refuses a surface or port tail above 1e-3 of the peak. |
| `int8` / `int16` / `int32` / `int64` | `int8(x [, "saturate"\|"wrap"])` (same for the wider signed classes) | Cast to a signed integer class. Half away from zero; out of range saturates unless `"wrap"`. |
| `uint8` / `uint16` / `uint32` / `uint64` | `uint8(x [, mode])` (same for the wider unsigned classes) | Cast to an unsigned integer class. `uint64` covers the full 64-bit range. |
| `cast` | `cast(x, "int32")` | Convert to a named integer class or `"double"`. |
| `class` | `class(x)` | Class name, for example `"int32"`, `"double"`, `"complex"`, `"string"`, `"bool"`, `"logical"`. |
| `double` | `double(x)` | Integer to real, bool or logical to 0/1 with the same shape (`1×n` logical → `1×n` matrix, `1×1` → scalar). Reals and complex values stay as they are. |
| `intmax` / `intmin` | `intmax(["int8"])` / `intmin(["int8"])` | Largest / smallest value of a class. Default class is `int32`. |
| `isinteger` | `isinteger(x)` | True only for an integer-class value, not for a double. |
| `isa` | `isa(x, "integer")` | Category (`"numeric"`, `"integer"`, `"float"`, `"logical"`) or an exact class name. `isa` of a bool or a logical array against `"logical"` is true. |

Window names: `"hann"`, `"hamming"`, `"blackman"`, `"rectangular"`, `"kaiser"`

---

## Common Tasks

### Add a new DSP algorithm

1. Implement the function in `crates/rustlab-dsp/src/` (create a new module if needed)
2. Implement the `Filter` trait if appropriate
3. Export from `crates/rustlab-dsp/src/lib.rs`
4. Add a builtin wrapper in `crates/rustlab-script/src/eval/builtins.rs` and register it in `with_defaults()`
5. Add a CLI subcommand in `crates/rustlab-cli/src/commands/` if useful from the command line

### Add a new builtin function

1. In `crates/rustlab-script/src/eval/builtins.rs`, write:
   ```rust
   fn builtin_foo(args: Vec<Value>) -> Result<Value, ScriptError> {
       check_args("foo", &args, 1)?;
       // ... extract args with .to_scalar()/.to_cvector()/.to_str()/.to_usize()
       Ok(Value::Scalar(...))
   }
   ```
2. Register: `r.register("foo", builtin_foo);` in `with_defaults()`
3. No grammar changes needed
4. Add a `HelpEntry` in `crates/rustlab-cli/src/commands/repl.rs` and add the name to the appropriate `CategoryRow` in `CATEGORIES` (pick one of the 15 toolboxes: `language`, `math`, `linalg`, `stats`, `finance`, `robotics`, `sparse`, `dsp`, `spectral`, `controls`, `estimation`, `rf`, `pde`, `plot`, `audio`) — required, not optional (see Workflow Rule 3). The `help_coverage_tests` unit tests fail if you skip this.
5. Add the function to `docs/functions.md` with its signature, description, and an example (see Workflow Rule 5)
6. Write at least one unit test in `crates/rustlab-script/src/tests.rs` (see Workflow Rule 2)

### Add a new `Value` type

1. Add variant to `Value` enum in `src/eval/value.rs`
2. Add `negate`, `binop`, `Display` match arms
3. Add `to_*` conversion method if needed
4. Update `from_matrix_rows` if the type can appear in `[...]` literals

### Add matrix decompositions (future)

1. Create `crates/rustlab-linalg/` depending on `rustlab-core` with `linalg` feature
2. Implement `Decomposable` + the appropriate marker trait on `CMatrix`
3. Enable feature in workspace: `rustlab-core = { ..., features = ["linalg"] }`

---

## Design Decisions

| Decision | Rationale |
|---|---|
| All numbers are `Complex<f64>` | Avoids type promotion complexity; real signals just have `im = 0` |
| `j` is a constant not a syntax token | Keeps the lexer simple; `j*x` works naturally through arithmetic |
| 1-based indexing | Consistent with signal processing convention |
| Trailing `;` suppresses output | Familiar to anyone who has used a scientific computing language |
| `BuiltinRegistry` is a `HashMap` | Adding a function never requires touching the parser or grammar |
| `Decomposable` stubs exist now | Ensures the trait boundary is defined before any implementors are written |
| `ratatui` for plotting | Braille-pixel rendering in the terminal; alternate screen leaves no scrollback artifacts |
| `rustyline` for REPL | Provides readline history and line editing with minimal code |
| No `todo!()` stubs in production code | All implemented paths are complete; unimplemented paths return `CoreError::NotImplemented` |

---

## Error Handling Conventions

- `rustlab-core` → `CoreError`
- `rustlab-dsp` → `DspError` (wraps `CoreError` via `#[from]`)
- `rustlab-plot` → `PlotError`
- `rustlab-script` → `ScriptError` (wraps `CoreError`, `DspError`, `PlotError` via `#[from]`)
- `rustlab-cli` → `anyhow::Error` (converts all library errors at the boundary)

Use `?` to propagate. Do not panic except in `unreachable!()` for truly impossible arms.

**Special case — `ScriptError::AudioEof`:** Raised by `audio_read` when stdin closes cleanly mid-frame (the upstream producer finished). `rustlab-cli/src/commands/run.rs` intercepts this variant and maps it to `Ok(())` (exit code 0, no error message). It is never printed to the user — it is the normal end-of-stream signal for streaming pipelines.

**Special case — `ScriptError::InputEof`:** Raised by expression or string `input` when stdin is already at end of file. `rustlab run` and the REPL's script runner map it to exit 0 with no error line. In the interactive REPL, Ctrl-D during `input` prints `(eof)` and returns to `>> `.

**Special case — `ScriptError::DbQuit`:** Raised by `dbquit` inside `keyboard`. `rustlab run` prints the error and exits 1. The REPL prints it and exits 1.

---

## How to Add Tests

Tests are **required** for every new feature (see Workflow Rules above). Run the full suite with:

```sh
cargo test --workspace
```

### DSP algorithm tests — `crates/rustlab-dsp/src/tests.rs`

Test concrete mathematical properties:

```rust
#[test]
fn lowpass_coefficients_sum_to_one() {
    // A lowpass FIR with rectangular window has DC gain = 1
    let f = fir_lowpass(31, 0.25 * 44100.0, 44100.0, WindowFunction::Rectangular).unwrap();
    let sum: f64 = f.coefficients.iter().map(|c| c.re).sum();
    assert!((sum - 1.0).abs() < 1e-6, "DC gain was {sum}");
}

#[test]
fn convolution_with_delta_is_identity() {
    let x = Array1::from_vec(vec![1.0, 2.0, 3.0]);
    let delta = Array1::from_vec(vec![1.0]);
    let y = convolve(&x, &delta);
    assert_eq!(y.len(), x.len());
    for (a, b) in x.iter().zip(y.iter()) { assert!((a - b).abs() < 1e-12); }
}
```

### Interpreter / builtin tests — `crates/rustlab-script/src/tests.rs`

Use `run()` to evaluate snippets and inspect the returned environment:

```rust
#[test]
fn inv_times_a_is_identity() {
    let src = "A = [1,2;3,4]; B = inv(A) * A";
    let mut ev = Evaluator::new();
    ev.run(src).unwrap();
    // B should be approximately the 2×2 identity
    if let Value::Matrix(m) = ev.get("B").unwrap() {
        assert!((m[[0,0]].re - 1.0).abs() < 1e-10);
        assert!((m[[0,1]].re).abs() < 1e-10);
    } else { panic!("expected Matrix"); }
}
```

### Integration tests — `crates/rustlab-cli/tests/examples.rs`

Run example scripts and assert they exit cleanly:

```rust
#[test]
fn example_lowpass_runs() {
    let status = Command::new(env!("CARGO_BIN_EXE_rustlab"))
        .args(["run", "examples/dsp/lowpass.rlab"])
        .status().unwrap();
    assert!(status.success());
}
```
