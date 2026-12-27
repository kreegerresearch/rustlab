# Interactive plotting & string builtins

Four MATLAB-compatible core features that emerged while building the
interactive Mandelbrot explorer ([PR #213](https://github.com/kreegerresearch/rustlab/pull/213)):
`imagesc(x, y, C)`, on-plot `text`, string/parsing helpers, and viewer
`ginput`.

**Current phase:** Phase 1 (string builtins) — implemented in this PR series.
**Status:** Phase 0 approved; Phase 1 done (v0.3.126). Phases 2–4 not started.
**Branch convention:** one feature branch + draft PR per phase, each based
on `main` (no stacked PRs). Version bump per observable-behavior PR
(Workflow Rule 12).

### Recorded decisions (Michael, 2026-12-27)

Approved the plan with the recommended defaults for Phase 1 / open decisions
**#5** and **#6**:

5. **String v1 bundle:** ship the **full** Phase 1 table in one PR
   (`str2double`, `strsplit`, `strtrim`, `lower`/`upper`, `contains`,
   `startsWith`/`endsWith`, `strfind`).
6. **`str2double` complex:** **real-only** in v1 — complex strings like
   `"1+2i"` / `"1+2j"` return `NaN`; documented; complex parse later if
   needed.

Decisions #1–#4 and #7–#10 (ginput / text / imagesc) remain open until
those phases start; Phase 1 alone was approved with the string-bundle
recommendation accepted.

---

## Motivation & current workarounds

The Mandelbrot explorer (`examples/math/mandelbrot_lib.rlab` on PR #213)
works today, but only by papering over four gaps:

| Gap | Mandelbrot workaround today | After the feature ships |
|-----|-----------------------------|-------------------------|
| `imagesc(x, y, C)` | `hold on; imagesc(S); contour(X, Y, S, [max+1], "k")` — an out-of-range contour forces every backend to stretch the heatmap into Re/Im world coords | `imagesc(x, y, S, "jet")` with correct axes and no fake contour |
| `text(x, y, str)` | No on-plot labels; structure markers via `plot(..., "wo")`; IDs printed with `fprintf`/`disp` | Named structures labelled on the plot itself |
| String parsing | ~~Hand-rolled digit loops; prefix compares~~ — **done in Phase 1:** explorer uses `strtrim` / `lower` / `startsWith` / `str2double` / `contains` | `strsplit` / `str2double` / `lower` for a clean command parser |
| `ginput(n)` | Text CLI: `input("mb> ", "s")` + prompted `input` for Re/Im — no click-to-zoom | Click `n` points in `rustlab-viewer`, get `[x, y]` |

EM / PDE notebooks already use the same contour-overlay pattern for
world-coordinate `imagesc` (documented in `docs/functions.md` § `imagesc`).
Shipping the four features removes that footgun for every curriculum
script that plots a physical field.

---

## Architectural findings (code-grounded)

Verified against `main` at `ea7d379` (v0.3.125) plus the Mandelbrot draft.

### 1. Heatmaps have no world axes today

- `builtin_imagesc` accepts only `imagesc(M)` / `imagesc(M, colormap)`
  (`crates/rustlab-script/src/eval/builtins.rs`).
- `HeatmapData` (`crates/rustlab-plot/src/figure.rs`) stores `z`, colormap,
  kind, categorical `x_labels`/`y_labels` (for `heatmap`), RGBA, value
  range, and `origin` — **no numeric `x`/`y` vectors**.
- Contour / quiver / streamline overlays *do* carry `x: Vec<f64>`,
  `y: Vec<f64>` (`ContourData`, `QuiverData`, `StreamlineData`).
- SVG/PNG (`file::render_heatmap_and_contours_to_backend`) and HTML
  (`html::overlay_world_bounds`) take the **first** contour → quiver →
  streamline's bounds; bare imagesc falls back to
  `[0, ncols] × [0, nrows]`.
- Viewer wire already has the hook: `WireHeatmap.x_extent` /
  `y_extent: Option<(f64, f64)>` (`crates/rustlab-proto/src/lib.rs`), but
  `viewer_live.rs` currently always sends `None` and relies on
  `PanelLimits` / pixel indices instead.

### 2. On-plot text IR is Smith-only

- `SubplotState` has titles, axis labels, series legend labels, and
  overlays — **no general `texts` vector**.
- The only data-coordinate text path is Smith charts:
  `smith::grid_labels` → SVG/PNG in `file.rs`, Plotly annotations in
  `html.rs`, and `ViewerMsg::PanelDecor { texts: Vec<WireText> }` for the
  viewer (`WireText { x, y, dx, dy, h, v, text, color, size }`).
- `PanelDecor` is reset by a subsequent `PanelUpdate` for that panel, so
  a general `text` feature must either send decor after every update or
  introduce a dedicated, durable annotation message.
- `crates/rustlab-plot/tests/label_overlap.rs` is the existing golden
  harness for label collisions — extend it for free-text annotations.

### 3. String surface is thin

Registered today: `ischar`, `sprintf`, `fprintf`, `commas`, plus
`disp`/`print`/`class`/`isa`. `Value::Str` supports 1-based char indexing
and `+` concatenation; `Value::StringArray` is the cell-of-strings form
(`{"a","b"}`).

**Missing MATLAB string toolbox (at least):** `str2double`, `strsplit`,
`strtrim`, `lower`/`upper`, `contains`, `strfind`, `startsWith` /
`endsWith`. Closest internal parsers (`apply_format`, CSV number parse)
are not exposed as builtins.

### 4. Viewer IPC is one-way request / ack today

- `ViewerMsg`: figure open/update/labels/limits/heatmap/surface/redraw/
  close/reset/ping/`PanelDecor`.
- `ViewerReply`: `Ok` | `Error(String)` | `Pong` only — **no click or
  key replies**.
- Client `ViewerClient::send` encodes, writes (non-blocking 64 KiB chunks
  with 50 ms `poll`), then **blocks on one reply**. Ctrl+C uses
  `plot_abort::SigintGuard` and can drop a half-written frame.
- H5 (`docs/security.md`): socket mode **0600**, 32 MiB frame cap, no
  truncated length prefixes; remote via SSH `-R` to
  `/tmp/rustlab-fwd-…sock`.
- `input` / `fgetl` / `keyboard` refuse notebooks and `parmap`
  (`eval/line_io.rs`); `ginput` should follow the same refusal pattern
  for Notebook / Headless / no-viewer.

**ginput implication:** need a new request (`GinputStart` / pick mode)
and a reply that can carry points (or a multi-reply stream until `n`
clicks / cancel). Today the protocol has no client←viewer push of
user events.

---

## Exact MATLAB semantics & API design

### Phase A — `imagesc(x, y, C [, colormap])`

**Signatures (proposed):**

```text
imagesc(C)
imagesc(C, colormap)
imagesc(x, y, C)
imagesc(x, y, C, colormap)
```

**Semantics (match MATLAB where practical):**

- `x` length = `ncols(C)`, `y` length = `nrows(C)` (vectors; meshgrid
  matrices accepted if they are rank-1 along the other axis, same rule
  as `contour`/`quiver`).
- Cell centres map to `(x(j), y(i))`. Axis limits are the outer **cell
  edges** (half-spacing beyond the first/last centre), matching MATLAB's
  brick layout and the existing Plotly `overlay_edge_coords` helper.
- Alone (no `x`/`y`): keep today's cell-index axes (`[0, ncols]×[0, nrows]`
  in SVG; Plotly default indices) — **bit-identical** to current output
  so spectrograms and Mandelbrot demos without world axes do not drift.
- Under `hold on`, an explicit `imagesc(x,y,C)` world extent **wins**
  over a later contour/quiver for the heatmap placement; overlays still
  draw in their own coordinates. Document the priority:
  explicit heatmap axes > first overlay > cell indices.
- Optional colormap string stays the last argument (today's 2-arg form
  unchanged).
- `axis("ij"|"xy")` continues to control row-0 placement; world `y`
  participates in the same flip as overlays do today.

**Deliberate simplicity:** no `imagesc(C, [clim])` clim vector in v1
(use existing `caxis` / value_min/max paths if already present, else
defer). No categorical `imagesc` — that is `heatmap`'s job.

### Phase B — `text(x, y, str [, Name, Value…])`

**Signatures (proposed):**

```text
text(x, y, str)
text(x, y, str, "Color", c)
text(x, y, str, "HorizontalAlignment", "left"|"center"|"right")
text(x, y, str, "VerticalAlignment", "top"|"middle"|"bottom"|"baseline")
text(x, y, str, "FontSize", pt)
text(x, y, str, "BackgroundColor", c)   % optional v1; see decisions
text(x, y, {str1, str2, ...})           % vectorised over matching x/y
```

**Semantics:**

- Data coordinates on the **current subplot** (same figure/hold model as
  `plot` / `marker`).
- Multiple calls under `hold on` accumulate; `hold off` / `clf` /
  `clear_2d_overlays` clear them with series.
- Default alignment: left + bottom (MATLAB default is left/middle — see
  open decisions).
- Color parsing reuses `parse_color_value` (already shared by `smith` /
  `marker`).
- Empty string is allowed (invisible placeholder); non-finite `x`/`y`
  skips that label with a warning (same spirit as off-view scatter).

**Out of scope for v1:** rotation, TeX/LaTeX math in labels, figure- or
normalized-pixel units, clickable text objects, `annotation` arrows.

### Phase C — String & parsing builtins

**v1 bundle (recommended — see open decisions):**

| Builtin | MATLAB-compatible behaviour |
|---------|-----------------------------|
| `str2double(s)` | Parse real; invalid / empty → `NaN`; element-wise on string arrays; complex forms like `"1+2i"` accepted if cheap (else real-only + doc) |
| `strsplit(s)` / `strsplit(s, delim)` | Default whitespace split; delim string or string array; returns `StringArray` |
| `strtrim(s)` | Strip leading/trailing whitespace (Unicode-aware via Rust `trim`) |
| `lower(s)` / `upper(s)` | Case fold; element-wise on string arrays |
| `contains(s, pattern)` / `…, "IgnoreCase", true` | Substring test → `bool` / logical array |
| `startsWith(s, prefix)` / `endsWith(s, suffix)` | Same IgnoreCase option |
| `strfind(s, pattern)` | 1-based start indices as a real row (empty → `[]`); first-only or all — match MATLAB “all” |

**Deliberate non-goals for this PR series:** `regexp`/`regexprep`,
`sprintf`-replacement `compose`, categorical, `string` constructor
distinct from `Str`, locale-specific case folding beyond Unicode simple
case.

All element-wise over `Str` and `StringArray`; scalar `Str` stays
scalar/`bool` where MATLAB would; mismatched string-array shapes error.

### Phase D — `ginput(n)`

**Signatures (proposed):**

```text
[x, y] = ginput(n)           % n ≥ 1; block until n clicks or cancel
[x, y, button] = ginput(n)   % button: 1 left, 2 middle, 3 right (MATLAB)
ginput(n)                    % same as two outputs; discard or print?
```

**Behaviour:**

- Requires an active `rustlab-viewer` connection on the current figure
  (`FigureOutput::Viewer`). Error clearly if TUI-only / Headless /
  Notebook / disconnected (mirror `input`'s refusal text).
- Script blocks in the evaluator (like `input`); no callback API.
- Cursor becomes a crosshair over the active 2-D panel; clicks map
  through the viewer's current data→pixel transform (respecting
  `xlim`/`ylim`, `axis equal`, log axes, Smith — Smith may be refused
  or mapped in Γ-space; see decisions).
- Collect until `n` points, or earlier exit on Enter / Esc / window
  close / Ctrl+C (exact mapping is an open decision).
- Return shapes: `x`, `y` as length-`k` real rows (`k ≤ n`); empty rows
  if cancelled with zero points. Three-output form adds `button` row.
- Remote viewer (`rustlab remote`): same Unix-socket protocol over SSH
  `-R`; must keep working (no localhost-only assumption beyond the
  existing socket).
- Security: new messages stay inside the 32 MiB cap and 0600 socket;
  do not weaken H5. Clicks are small replies.

**Out of scope:** TUI mouse picking, drag-rectangles, continuous
motion streaming, notebook-widget picking.

---

## Architecture & files touched

### Shared IR (`rustlab-plot`)

| Change | File(s) |
|--------|---------|
| Add optional `x: Option<Vec<f64>>`, `y: Option<Vec<f64>>` on `HeatmapData` (or always-present vectors with cell-index default) | `figure.rs`, hash helpers, animation clone |
| Add `texts: Vec<TextAnnotation>` on `SubplotState`; clear in `clear_2d_overlays` / hold-off | `figure.rs` |
| `TextAnnotation { x, y, text, color, h_align, v_align, font_size, bg }` — mirror `WireText` fields where possible | new small type in `figure.rs` or `text_annot.rs` |
| Bounds helpers: heatmap world extent participates in `overlay_world_bounds` / SVG chart bounds | `html.rs`, `file.rs` |
| Render text in SVG/PNG (plotters `draw_text`), HTML (Plotly annotations), terminal (best-effort skip or one-line warn like quiver), viewer (`PanelDecor` or new msg) | `file.rs`, `html.rs`, `ascii.rs`, `viewer_live.rs` |

### Script builtins (`rustlab-script`)

| Feature | File(s) |
|---------|---------|
| `imagesc` arg parsing + colormap | `eval/builtins.rs` (`builtin_imagesc`) |
| `text` builtin | `eval/builtins.rs` (near `marker` / `smith`) |
| String builtins | new `eval/strings.rs` (or section in `builtins.rs`); register in `with_defaults` |
| `ginput` | evaluator-dispatched like `input`/`pcg` (needs blocking + cancel); `eval/ginput.rs` + proto client helper |
| Docs / help | `docs/functions.md`, `docs/quickref.md`, `AGENTS.md`, `CHANGELOG.md`, `HelpEntry` + `CATEGORIES` in `repl.rs` |

### Viewer IPC (`rustlab-proto` + `rustlab-viewer`)

| Change | Notes |
|--------|-------|
| Populate `WireHeatmap.x_extent` / `y_extent` from heatmap world axes (and/or panel limits) | Already on the wire; viewer already prefers extents when present |
| Generalise `PanelDecor` **or** add `PanelTexts` that survives `PanelUpdate` | Smith path must stay bit-compatible |
| `ViewerMsg::GinputStart { fig_id, panel, n }` | Enter pick mode |
| `ViewerReply::GinputPoint { x, y, button }` and/or `GinputDone { points }` | Multi-ack or single final reply — prefer **one blocking send that returns when done** with a vec of points (simpler script side); optional progress not required |
| `ViewerReply::GinputCancelled` | Esc / close / Ctrl+C |
| egui: crosshair cursor, click → data coords via `egui_plot` pointer transform | `viewer/figure.rs` / `app.rs` |
| Headless mock in CLI tests | Mirror `tests/remote_viewer.rs` style |

### Dependencies

**Zero new crates.** All four features are pure Rust on existing
infrastructure (`plotters`, `egui_plot`, `serde` msgpack, std string
APIs). No Rule 10 trade-off study required unless a later phase wants
a regex crate for `regexp` (explicitly out of scope here).

---

## Phased rollout & PR order

Independent PRs, each branched from `main`. Order is lowest risk /
highest teaching value first; viewer IPC last.

| Phase | PR contents | Scope | Risk |
|-------|-------------|-------|------|
| **0** | This plan + roadmap pointer | Docs only | None |
| **1** | String builtins (`str2double`, `strsplit`, `strtrim`, `lower`/`upper`, `contains`, `startsWith`/`endsWith`, `strfind`) | `rustlab-script` + docs/help/tests | Low — pure eval, no plot IR |
| **2** | `imagesc(x, y, C [, cmap])` across SVG/PNG/PDF/HTML/viewer/TUI | `rustlab-script`, `rustlab-plot`, wire extents; version bump | Medium — cross-backend Rule 9 |
| **3** | `text(x, y, str, …)` across backends | IR + all renderers + label-overlap tests; version bump | Medium — layout / overlap |
| **4** | `ginput(n)` via viewer IPC | `rustlab-proto`, `rustlab-viewer`, `rustlab-plot` client, script builtin; version bump | Higher — protocol + UX decisions |

Phase 1 can ship while Mandelbrot still uses the contour trick.
Phase 2 unblocks simplifying Mandelbrot / EM notebooks.
Phase 3/4 complete the interactive explorer story; Mandelbrot follow-up
PR can then drop workarounds (separate, after these land).

Suggested per-PR size: Phase 1 ~small; Phase 2–3 medium; Phase 4 medium–
large but isolated behind feature detection (old viewers: clear error
“viewer too old for ginput” if reply variant missing — or document
minimum viewer version = same workspace release).

---

## TDD & verification plan

### Phase 1 — strings

- Unit tests in `crates/rustlab-script/src/tests.rs` (or `strings` module
  tests): `str2double("3.5")`, invalid → `NaN`, `str2double({…})`
  element-wise; `strsplit` whitespace and custom delim; `strtrim`;
  case fold; `contains` / `IgnoreCase`; `startsWith`/`endsWith`;
  `strfind` empty and multi-match; shape errors.
- Octave compare optional for `str2double` / `strsplit` if easy to add
  to `tests/octave/` — not blocking.
- Docs: `functions.md`, `quickref.md`, REPL help + toolbox row
  (`language` / Strings), `CHANGELOG`, `AGENTS.md` builtin table.

### Phase 2 — `imagesc(x,y,C)`

- Script tests: world limits after `imagesc(x,y,C)`; colormap still
  works; bad length errors; hold+contour still overlays.
- **Rule 9 backends:** extend SVG golden (grep axis ranges / image
  placement), HTML (Plotly `x`/`y` brick edges present), viewer mock
  (`x_extent`/`y_extent` Some), terminal smoke (no panic). PDF inherits
  SVG.
- Bit-identical: `imagesc(C)` without x/y must match pre-change SVG/HTML
  hashes for a fixture matrix (regression guard).
- Update `docs/functions.md` § `imagesc`; remove “use contour to force
  world axes” as the primary recipe (keep as historical note if useful).

### Phase 3 — `text`

- Unit: annotations stored on `SubplotState`; cleared on hold off.
- Backend: SVG contains the string near expected coordinates; HTML
  Plotly annotation; viewer receives `WireText`-shaped payload;
  terminal documents skip/warn.
- Extend `label_overlap.rs` with a crowded `text` case so labels do not
  silently cover tick labels worse than today (assert or document
  soft overlap).
- Docs + help under `plot` toolbox.

### Phase 4 — `ginput`

- Proto round-trip tests for new msg/reply variants.
- Viewer unit/headless: inject synthetic clicks → reply coords match
  known data transform.
- Script integration with mock viewer socket (pattern from
  `rustlab-cli/tests/remote_viewer.rs`): `ginput(2)` returns expected
  points; cancel → empty or partial; Ctrl+C → `Interrupted` / clean.
- Refusal tests: Notebook, Headless/`--plot none`, no viewer → error.
- Remote: document that SSH forward works; optional
  `RUSTLAB_SSH_LOOPBACK=1` smoke if cheap.
- Docs: `functions.md`, `docs/remote-viewer.md` note, security.md if
  any H5 wording needs a sentence that click replies stay small.

---

## Open decisions for Michael

Settle these before coding starts (especially before Phase 4).

1. **`ginput` early exit:** On Enter / Esc / window close with `k < n`
   points, return partial `[x,y]` of length `k`, or error, or empty?
   MATLAB returns partial. Recommendation: **partial rows, no error**
   (Esc/close with 0 → empty rows).
2. **`ginput` + Ctrl+C:** Map to `PlotError::Interrupted` / clean script
   abort (like plot send), or return partial points? Recommendation:
   **Interrupted** (consistent with abort-during-plot).
3. **`ginput` outside viewer:** Hard error only, or fall back to
   prompted `input` for x/y? Recommendation: **hard error** naming
   `viewer on` / `--plot viewer` — keeps one code path.
4. **`ginput` in notebooks / `--plot none`:** Refuse (like `input`)?
   Recommendation: **refuse**.
5. **String v1 bundle:** Ship the full table in Phase 1, or only
   `str2double`/`strsplit`/`strtrim`/`lower` first? Recommendation:
   **full table** — one PR, one version bump, Mandelbrot needs most of
   them anyway.
6. **`str2double` complex:** Accept `"1+2i"` / `"1+2j"` or real-only?
   Recommendation: **real + `NaN` on complex strings** in v1 (simple);
   document; add complex parse later if curriculum needs it.
7. **`text` option scope for v1:** Color + alignments + FontSize only,
   or also BackgroundColor / EdgeColor / Margin? Recommendation:
   **Color, HorizontalAlignment, VerticalAlignment, FontSize**; defer
   background box unless Mandelbrot labels are unreadable on heatmaps
   (then BackgroundColor only).
8. **`text` default VerticalAlignment:** MATLAB `middle` vs rustlab
   `bottom` (easier for “label above a marker” with positive `dy`)?
   Recommendation: **match MATLAB `middle`** for portability.
9. **`imagesc(x,y,C)` vs overlay priority:** Does an explicit world
   imagesc override a subsequent contour's bounds for the heatmap
   stretch? Recommendation: **yes — explicit axes win**; contour still
   draws in its coords.
10. **Smith + `ginput` / `text`:** Support, or refuse with a clear
    message? Recommendation: **`text` works in Γ-space; `ginput`
    refused on Smith panels** until someone needs it.

---

## Status checklist

- [x] Phase 0 — plan written; roadmap pointer added
- [x] Michael decisions recorded (Phase 1 / #5–#6 approved 2026-12-27; #1–#4, #7–#10 still open for later phases)
- [x] Phase 1 — string builtins (done, v0.3.126)
- [ ] Phase 2 — `imagesc(x, y, C)` (not started)
- [ ] Phase 3 — `text` (not started)
- [ ] Phase 4 — `ginput` (not started)

Phase 1 shipped with the full recommended string bundle and real-only
`str2double`. Do not begin Phases 2–4 until the remaining open decisions
for those phases are answered (or that phase alone is approved with its
recommendation accepted).
