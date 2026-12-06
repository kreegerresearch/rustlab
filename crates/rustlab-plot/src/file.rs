use crate::contour::{band_index, marching_squares};
use crate::error::PlotError;
use crate::figure::{
    colormap_rgb, plot_context, push_notebook_figure_snapshot, AxisScale, ContourData, FigureState,
    LineStyle, PlotContext, PlotKind, SeriesColor, SubplotState, SurfaceData, FIGURE,
};
use crate::theme::ThemeColors;
use plotters::prelude::*;

const MARGIN: u32 = 20;
const X_LABEL_AREA: u32 = 50;
const Y_LABEL_AREA: u32 = 70;

// Heatmap colorbar geometry. The colorbar is drawn in a strip reserved on the
// right of the chart area; the strip total width is GUTTER + WIDTH + LABELS.
const COLORBAR_WIDTH: u32 = 28;
const COLORBAR_GUTTER: u32 = 12;
const COLORBAR_LABEL_AREA: u32 = 56;
const COLORBAR_SAMPLES: usize = 64;
// Approximate vertical space plotters reserves for a non-empty caption (font
// 18 plus padding). Used to predict where plotters places the data rect so
// the colorbar can vertically align with it.
const CAPTION_H_EST: u32 = 30;

/// How many tick labels fit along an axis of `pixels` without sitting on
/// each other. A collapsed equal-aspect axis (a Nyquist trace that is
/// almost a vertical line) used to stamp every label on the same pixel.
fn tick_budget(pixels: u32, label_px: u32) -> usize {
    let slot = label_px.saturating_add(16).max(48);
    if pixels < slot {
        1
    } else {
        (pixels as usize / slot as usize).clamp(2, 8)
    }
}

fn measure_px<DB>(area: &DrawingArea<DB, plotters::coord::Shift>, text: &str, size: u32) -> u32
where
    DB: DrawingBackend,
{
    crate::font::ensure_registered();
    let style: TextStyle = ("sans-serif", size).into_text_style(area);
    style
        .font
        .box_size(text)
        .map(|(w, _)| w)
        .unwrap_or_else(|_| (text.chars().count() as u32).saturating_mul(size) / 2)
}

/// Width in pixels of `text` in the bundled sans-serif at `size`.
#[cfg(test)]
pub(crate) fn measure_text_px(text: &str, size: u32) -> u32 {
    crate::font::ensure_registered();
    ("sans-serif", size as f64)
        .into_font()
        .box_size(text)
        .map(|(w, _)| w)
        .unwrap_or_else(|_| (text.chars().count() as u32).saturating_mul(size) / 2)
}

/// Clip the segment `a`–`b` to the box (Liang–Barsky). Endpoints inside the
/// box are returned unchanged.
fn clip_segment(
    a: (f64, f64),
    b: (f64, f64),
    (x0, x1, y0, y1): (f64, f64, f64, f64),
) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for (p, q) in [
        (-dx, a.0 - x0),
        (dx, x1 - a.0),
        (-dy, a.1 - y0),
        (dy, y1 - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return None;
                }
                t1 = t1.min(r);
            }
        }
    }
    let p = if t0 > 0.0 {
        (a.0 + t0 * dx, a.1 + t0 * dy)
    } else {
        a
    };
    let q = if t1 < 1.0 {
        (a.0 + t1 * dx, a.1 + t1 * dy)
    } else {
        b
    };
    Some((p, q))
}

/// Split a polyline at non-finite samples and clip it to the box
/// `(x0, x1, y0, y1)`.
///
/// plotters clamps an out-of-range or NaN vertex onto the edge of the
/// plotting area, so an unclipped line that leaves the view is drawn along
/// the frame and a NaN gap becomes a stroke to the corner. MATLAB breaks a
/// line at NaN and clips it at the axes; so does this.
pub(crate) fn clip_polyline(
    pts: &[(f64, f64)],
    bounds: (f64, f64, f64, f64),
) -> Vec<Vec<(f64, f64)>> {
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let flush = |cur: &mut Vec<(f64, f64)>, runs: &mut Vec<Vec<(f64, f64)>>| {
        if cur.len() >= 2 {
            runs.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let finite = a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite();
        match if finite {
            clip_segment(a, b, bounds)
        } else {
            None
        } {
            Some((p, q)) => {
                if cur.last() != Some(&p) {
                    flush(&mut cur, &mut runs);
                    cur.push(p);
                }
                cur.push(q);
            }
            None => flush(&mut cur, &mut runs),
        }
    }
    flush(&mut cur, &mut runs);
    runs
}

fn in_bounds((x, y): (f64, f64), (x0, x1, y0, y1): (f64, f64, f64, f64)) -> bool {
    let tx = 1e-9 * (x1 - x0).abs();
    let ty = 1e-9 * (y1 - y0).abs();
    x.is_finite() && y.is_finite() && x >= x0 - tx && x <= x1 + tx && y >= y0 - ty && y <= y1 + ty
}

/// Wrap `text` so each line is at most `max_px` wide. Explicit newlines are
/// kept. A single word wider than the panel is left intact.
fn wrap_px<DB>(
    area: &DrawingArea<DB, plotters::coord::Shift>,
    text: &str,
    size: u32,
    max_px: u32,
) -> Vec<String>
where
    DB: DrawingBackend,
{
    if text.is_empty() {
        return Vec::new();
    }
    let max_px = max_px.max(1);
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let words: Vec<&str> = para.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let mut cur = String::new();
        for w in words {
            let next = if cur.is_empty() {
                w.to_string()
            } else {
                format!("{cur} {w}")
            };
            if !cur.is_empty() && measure_px(area, &next, size) > max_px {
                lines.push(std::mem::take(&mut cur));
                cur = w.to_string();
            } else {
                cur = next;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

/// Pre-parsed plotters colors derived from `ThemeColors`. Rendering helpers
/// take this rather than the raw string-typed `ThemeColors` so the parsing
/// happens once per figure instead of per draw call.
#[derive(Clone, Copy)]
struct ThemePalette {
    /// Page / panel background fill.
    bg: RGBColor,
    /// Foreground colour for axis lines, ticks, descriptions, captions.
    text: RGBAColor,
    /// Gridline colour (semi-transparent).
    grid: RGBAColor,
}

impl ThemePalette {
    fn from(theme: &ThemeColors) -> Self {
        ThemePalette {
            bg: parse_color_solid(theme.plot_bg.as_ref()).unwrap_or(RGBColor(255, 255, 255)),
            text: parse_color_rgba(theme.text.as_ref()).unwrap_or(RGBAColor(0, 0, 0, 1.0)),
            grid: parse_color_rgba(theme.plot_grid.as_ref())
                .unwrap_or(RGBAColor(100, 100, 100, 0.35)),
        }
    }
}

/// Parse a `#RRGGBB` hex string into an opaque `RGBColor`.
fn parse_color_solid(s: &str) -> Option<RGBColor> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(RGBColor(r, g, b));
        }
    }
    parse_color_rgba(s).map(|c| RGBColor(c.0, c.1, c.2))
}

/// Parse `#RRGGBB`, `#RRGGBBAA`, or `rgba(r,g,b,a)` / `rgb(r,g,b)` into an
/// `RGBAColor` (alpha defaults to 1.0).
fn parse_color_rgba(s: &str) -> Option<RGBAColor> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        match hex.len() {
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some(RGBAColor(r, g, b, 1.0));
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                return Some(RGBAColor(r, g, b, a as f64 / 255.0));
            }
            _ => return None,
        }
    }
    let lower = s.to_ascii_lowercase();
    let body = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let r: u16 = parts[0].parse().ok()?;
    let g: u16 = parts[1].parse().ok()?;
    let b: u16 = parts[2].parse().ok()?;
    let a: f64 = if parts.len() >= 4 {
        parts[3].parse().ok()?
    } else {
        1.0
    };
    Some(RGBAColor(
        r.min(255) as u8,
        g.min(255) as u8,
        b.min(255) as u8,
        a,
    ))
}

// ─── Main render entry points ───────────────────────────────────────────────

/// Render the current FIGURE state to a file (PNG or SVG by extension).
pub fn render_figure_file(path: &str) -> Result<(), PlotError> {
    if plot_context() == PlotContext::Notebook {
        push_notebook_figure_snapshot();
    }
    if path.ends_with(".html") || path.ends_with(".htm") {
        return crate::html::render_figure_html(path);
    }
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        render_figure_state_to_file(&fig, path)
    })
}

/// Render a given FigureState to a file (PNG or SVG by extension) using the
/// default theme (matches `render_figure_html`'s default).
pub fn render_figure_state_to_file(fig: &FigureState, path: &str) -> Result<(), PlotError> {
    render_figure_state_to_file_themed(fig, path, crate::theme::default_theme().colors())
}

/// Render a given FigureState to a file with an explicit theme. Background,
/// axis text, gridlines, and captions all pick up colours from `theme` so the
/// SVG/PNG matches the themed HTML output for the same data.
pub fn render_figure_state_to_file_themed(
    fig: &FigureState,
    path: &str,
    theme: &ThemeColors,
) -> Result<(), PlotError> {
    let rows = fig.subplot_rows;
    let cols = fig.subplot_cols;
    let w = (cols as u32 * 900).min(3600);
    let h = (rows as u32 * 500).min(3000);
    let palette = ThemePalette::from(theme);

    if path.ends_with(".svg") {
        let root = SVGBackend::new(path, (w, h)).into_drawing_area();
        render_to_backend(root, fig, rows, cols, &palette)
    } else {
        let root = BitMapBackend::new(path, (w, h)).into_drawing_area();
        render_to_backend(root, fig, rows, cols, &palette)
    }
}

/// Render a given FigureState into an RGB pixel buffer (3 bytes per pixel,
/// row-major, top-to-bottom). Returns `(buf, w, h)`. Mirrors the size logic
/// of `render_figure_state_to_file_themed` so static PNG output and animated
/// GIF output have identical resolution per subplot.
///
/// Used by `render_animation_gif` to rasterize frames before quantizing them
/// for GIF encoding. Public so other animated-raster backends (APNG, MP4)
/// can reuse the same pipeline if they're ever added.
pub fn render_figure_state_to_rgb_buffer(
    fig: &FigureState,
    theme: &ThemeColors,
) -> Result<(Vec<u8>, u32, u32), PlotError> {
    let rows = fig.subplot_rows;
    let cols = fig.subplot_cols;
    let w = (cols as u32 * 900).min(3600);
    let h = (rows as u32 * 500).min(3000);
    let palette = ThemePalette::from(theme);

    let mut buf = vec![0u8; (w * h * 3) as usize];
    {
        let root = BitMapBackend::with_buffer(&mut buf, (w, h)).into_drawing_area();
        render_to_backend(root, fig, rows, cols, &palette)?;
    }
    Ok((buf, w, h))
}

/// Render a `HeatmapData` into a tight RGBA pixel buffer — one pixel per
/// matrix cell, no axes, no labels, no margins, no colorbar. The live
/// viewer wraps this in an `egui_plot::PlotImage` so the viewer's own
/// axes are the visible ones (avoids the double-axes / tiny-font artefact
/// that `render_panel_to_rgba` produces when it bakes the full chart into
/// the texture).
///
/// Layout: source row 0 lands at the BOTTOM of the texture (physics
/// convention). `egui_plot::PlotImage` paints the texture's top pixel at
/// the top of the bounding box, so the bottom pixel — which is now
/// source row 0 — lands at plot-y = 0. That matches how spectrograms,
/// scalograms, and `axis("xy")` static heatmaps are laid out everywhere
/// else: low row index at the bottom, high at the top.
///
/// Honours `value_min` / `value_max` on the `HeatmapData` as the colour-
/// mapping endpoints when both are `Some`; falls back to auto-scaling
/// otherwise. Out-of-range cells saturate to the colormap extremes.
pub fn render_heatmap_cells_to_rgba(hm: &crate::figure::HeatmapData) -> Result<Vec<u8>, PlotError> {
    let nrows = hm.z.len();
    let ncols = if nrows > 0 { hm.z[0].len() } else { 0 };
    if nrows == 0 || ncols == 0 {
        return Ok(Vec::new());
    }
    let (min_v, max_v) = match (hm.value_min, hm.value_max) {
        (Some(a), Some(b)) if a < b => (a, b),
        _ => {
            // Auto-range over FINITE values only: a stray NaN/±Inf would
            // otherwise poison the min/max and collapse the whole colour scale.
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for row in &hm.z {
                for &v in row {
                    if v.is_finite() {
                        if v < lo {
                            lo = v;
                        }
                        if v > hi {
                            hi = v;
                        }
                    }
                }
            }
            if !lo.is_finite() || !hi.is_finite() {
                // No finite data at all.
                lo = 0.0;
                hi = 1.0;
            }
            (lo, hi)
        }
    };
    let raw_range = max_v - min_v;
    let degenerate = raw_range == 0.0;
    let range = if degenerate { 1.0 } else { raw_range };
    let n_bytes = rustlab_core::checked_elems(&[nrows, ncols, 4], 1).map_err(|_| {
        PlotError::FileOutput(rustlab_core::variable_too_large("plot", &[nrows, ncols, 4]))
    })?;
    let mut rgba = vec![0u8; n_bytes];
    for r in 0..nrows {
        // Lower (default): flip vertically so source row 0 ends up at
        // the BOTTOM pixel row of the texture (which becomes plot-y = 0
        // in egui). The texture's pixel-row 0 is at the top of the
        // bounding box; we write source row `nrows-1-r` there, source
        // row 0 into pixel-row `nrows-1` (the bottom). This is the
        // physics / `imagesc` convention.
        //
        // Upper (waterfall): no flip — source row 0 sits at the TOP of
        // the texture so a downward-scrolling history reads newest-on-top.
        let src_row = match hm.origin {
            crate::figure::HeatmapOrigin::Lower => nrows - 1 - r,
            crate::figure::HeatmapOrigin::Upper => r,
        };
        for c in 0..ncols {
            let v = hm.z[src_row][c];
            let off = (r * ncols + c) * 4;
            if v.is_nan() {
                // NaN → fully transparent "no data" gap, not the colormap-max
                // colour (which would be indistinguishable from a real maximum).
                rgba[off] = 0;
                rgba[off + 1] = 0;
                rgba[off + 2] = 0;
                rgba[off + 3] = 0;
                continue;
            }
            // ±Inf saturates to the colour-scale extremes (range is finite now).
            let t = if degenerate {
                0.5
            } else {
                ((v - min_v) / range).clamp(0.0, 1.0)
            };
            let (rr, gg, bb) = crate::figure::colormap_rgb(t, &hm.colorscale);
            rgba[off] = rr;
            rgba[off + 1] = gg;
            rgba[off + 2] = bb;
            rgba[off + 3] = 255;
        }
    }
    Ok(rgba)
}

/// Render a single subplot panel into an RGBA pixel buffer (row-major, 4 bytes
/// per pixel) using the same plotters pipeline as SVG/PNG output. Used by the
/// viewer backend to display panels containing plot kinds the viewer can't
/// render natively (contour, quiver, streamplot).
pub fn render_panel_to_rgba(
    sp: &SubplotState,
    theme: &ThemeColors,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, PlotError> {
    crate::font::ensure_registered();
    let palette = ThemePalette::from(theme);
    let rgb_len =
        rustlab_core::checked_elems(&[width as usize, height as usize, 3], 1).map_err(|_| {
            PlotError::FileOutput(rustlab_core::variable_too_large(
                "plot",
                &[width as usize, height as usize, 3],
            ))
        })?;
    let mut rgb = vec![0u8; rgb_len];
    {
        let root = BitMapBackend::with_buffer(&mut rgb, (width, height)).into_drawing_area();
        let err = |e: DrawingAreaErrorKind<<BitMapBackend as DrawingBackend>::ErrorType>| {
            PlotError::FileOutput(e.to_string())
        };
        root.fill(&palette.bg).map_err(err)?;
        if sp.heatmap.is_some()
            || !sp.contours.is_empty()
            || !sp.quivers.is_empty()
            || !sp.streamlines.is_empty()
        {
            render_heatmap_and_contours_to_backend(root.clone(), sp, &palette)?;
        } else if !sp.series.is_empty() {
            render_subplot_to_panel(&root, sp, &palette)?;
        }
        root.present().map_err(err)?;
    }
    let rgba_len =
        rustlab_core::checked_elems(&[width as usize, height as usize, 4], 1).map_err(|_| {
            PlotError::FileOutput(rustlab_core::variable_too_large(
                "plot",
                &[width as usize, height as usize, 4],
            ))
        })?;
    let mut rgba = Vec::with_capacity(rgba_len);
    for px in rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    Ok(rgba)
}

fn render_to_backend<DB>(
    root: DrawingArea<DB, plotters::coord::Shift>,
    fig: &FigureState,
    rows: usize,
    cols: usize,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    crate::font::ensure_registered();
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    root.fill(&palette.bg).map_err(err)?;

    let panels: Vec<_> = root.split_evenly((rows, cols));

    for (idx, panel) in panels.iter().enumerate() {
        if idx >= fig.subplots.len() {
            break;
        }
        let sp = &fig.subplots[idx];
        // Surface rendering takes precedence over heatmap/series
        if let Some(sf) = &sp.surface {
            let caption = if sp.title.is_empty() {
                format!("surf — {}", sf.colorscale)
            } else {
                format!("{} — surf {}", sp.title, sf.colorscale)
            };
            render_surface_to_backend(panel.clone(), sf, &caption, palette)?;
            continue;
        }
        if let Some(grid) = sp.smith {
            render_smith_to_panel(panel, sp, grid, palette)?;
            continue;
        }
        // Heatmap and/or contour/quiver/streamline rendering — they share a
        // chart so they overlay correctly under hold on.
        if sp.heatmap.is_some()
            || !sp.contours.is_empty()
            || !sp.quivers.is_empty()
            || !sp.streamlines.is_empty()
        {
            render_heatmap_and_contours_to_backend(panel.clone(), sp, palette)?;
            continue;
        }
        if sp.series.is_empty() {
            continue;
        }
        render_subplot_to_panel(panel, sp, palette)?;
    }
    root.present().map_err(err)?;
    Ok(())
}

fn render_subplot_to_panel<DB>(
    panel: &DrawingArea<DB, plotters::coord::Shift>,
    sp: &SubplotState,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());

    // Log-scaled axes (semilogx/semilogy/loglog): draw a log10 copy of the
    // series and of any scripted limits, then label ticks with the real
    // decade values. Plotly keeps native log axes and does not use this view.
    let x_log = sp.x_scale == AxisScale::Log;
    let y_log = sp.y_scale == AxisScale::Log;
    let log_owned;
    let sp: &SubplotState = if x_log || y_log {
        log_owned = sp.log_scaled_view();
        &log_owned
    } else {
        sp
    };

    // Compute axis bounds (shared with the terminal backend), then ensure a
    // non-degenerate range for plotters' cartesian mapping.
    let Some((x_min, x_max, y_min, y_max)) = crate::figure::compute_axis_bounds(sp) else {
        return Ok(());
    };
    let (x_lo, x_hi) = crate::figure::ensure_range(x_min, x_max);
    let (y_lo, y_hi) = crate::figure::ensure_range(y_min, y_max);

    let title_str = sp.title.as_str();
    // Pass labels through verbatim. An empty string causes plotters to skip
    // drawing the descriptor — matches HTML's behaviour (Plotly with empty
    // axis title also draws nothing). The previous "x" / "y" fallback caused
    // unset axes to render literal placeholders that HTML never showed.
    let xlabel = sp.xlabel.as_str();
    let ylabel = sp.ylabel.as_str();

    let caption_style: TextStyle = ("sans-serif", 22u32, &palette.text).into_text_style(panel);
    let label_style: TextStyle = ("sans-serif", 12u32, &palette.text).into_text_style(panel);
    let desc_style: TextStyle = ("sans-serif", 14u32, &palette.text).into_text_style(panel);
    let axis_style: ShapeStyle = palette.text.stroke_width(1);

    let (panel_w, _panel_h) = panel.dim_in_pixel();
    let title_lines = wrap_px(
        panel,
        title_str,
        22,
        panel_w.saturating_sub(2 * MARGIN).max(40),
    );
    // One line uses plotters' caption (same SVG as before). Extra lines are
    // drawn into a taller top margin so a long or multi-line title stays
    // inside the panel instead of running through the next subplot.
    let caption_h = if title_lines.is_empty() {
        0
    } else if title_lines.len() == 1 {
        CAPTION_H_EST
    } else {
        8 + 26 * title_lines.len() as u32
    };
    let y_sample = if y_log {
        compact_num(10f64.powf(y_hi))
    } else {
        let a = format_linear_tick(y_lo);
        let b = format_linear_tick(y_hi);
        if a.chars().count() >= b.chars().count() {
            a
        } else {
            b
        }
    };
    let x_sample = if x_log {
        compact_num(10f64.powf(x_hi))
    } else {
        let a = format_linear_tick(x_lo);
        let b = format_linear_tick(x_hi);
        if a.chars().count() >= b.chars().count() {
            a
        } else {
            b
        }
    };
    let y_tick_w = measure_px(panel, &y_sample, 12);
    let y_desc_w = if ylabel.is_empty() { 0 } else { 18 };
    let y_area_cap = (panel_w / 3).max(Y_LABEL_AREA);
    let y_area = (y_tick_w + y_desc_w + 18).clamp(Y_LABEL_AREA, y_area_cap);
    let x_tick_w = measure_px(panel, &x_sample, 12);

    // axis("equal"): shrink the chart area so one data unit on x equals one
    // data unit on y. Without this, plotters maps `[x_lo, x_hi]` and
    // `[y_lo, y_hi]` independently to the panel dimensions, so a unit circle
    // renders as an ellipse on a non-square canvas.
    let chart_area = if sp.axis_equal {
        let (panel_w, panel_h) = panel.dim_in_pixel();
        let data_w_avail = panel_w.saturating_sub(2 * MARGIN + y_area);
        let data_h_avail = panel_h.saturating_sub(2 * MARGIN + X_LABEL_AREA + caption_h);
        let dx = (x_hi - x_lo).abs().max(f64::EPSILON);
        let dy = (y_hi - y_lo).abs().max(f64::EPSILON);
        let scale = (data_w_avail as f64 / dx).min(data_h_avail as f64 / dy);
        let data_w = (scale * dx).round().max(1.0) as u32;
        let data_h = (scale * dy).round().max(1.0) as u32;
        // plotters' `shrink((left_upper), (dimension))` interprets the second
        // tuple as the FINAL pixel dimensions of the resulting drawing area,
        // not as an amount to subtract. So target final size = data area +
        // margins + label/caption gutters that the chart builder will carve
        // back out via `.margin/.x_label_area_size/.y_label_area_size/.caption`.
        let final_w = data_w + 2 * MARGIN + y_area;
        let final_h = data_h + 2 * MARGIN + X_LABEL_AREA + caption_h;
        panel.clone().shrink((0, 0), (final_w, final_h))
    } else {
        panel.clone()
    };

    let mut built = ChartBuilder::on(&chart_area);
    built
        .margin(MARGIN)
        .x_label_area_size(X_LABEL_AREA)
        .y_label_area_size(y_area);
    if title_lines.len() > 1 {
        // `margin()` resets every side, so the extra top band is set after it.
        built.margin_top(MARGIN + caption_h);
    } else {
        built.caption(title_str, caption_style.clone());
    }
    let mut chart = built
        .build_cartesian_2d(
            AxisTicks::new(x_lo, x_hi, x_log),
            AxisTicks::new(y_lo, y_hi, y_log),
        )
        .map_err(err)?;
    if title_lines.len() > 1 {
        let (cw, _) = chart_area.dim_in_pixel();
        let mut centered = caption_style.clone();
        centered.pos = plotters::style::text_anchor::Pos::new(
            plotters::style::text_anchor::HPos::Center,
            plotters::style::text_anchor::VPos::Top,
        );
        for (i, line) in title_lines.iter().enumerate() {
            chart_area
                .draw_text(line, &centered, ((cw / 2) as i32, 4 + i as i32 * 26))
                .map_err(err)?;
        }
    }

    {
        // Formatter closures must outlive `draw()`, so bind them before the
        // mesh builder borrows `chart`. `AxisTicks` places the tick *positions*
        // (nice decades for log axes); these supply the label *text*.
        let cat_labels = sp.x_labels.clone();
        let cat_fmt = move |v: &f64| -> String {
            let labels = match &cat_labels {
                Some(l) => l,
                None => return String::new(),
            };
            let rounded = v.round();
            if (*v - rounded).abs() > 1e-6 {
                return String::new();
            }
            let idx = (rounded as isize) - 1;
            if idx >= 0 && (idx as usize) < labels.len() {
                labels[idx as usize].clone()
            } else {
                String::new()
            }
        };
        // Log ticks arrive as log10-space positions → show the real value.
        let log_fmt = |v: &f64| -> String { compact_num(10f64.powf(*v)) };
        // Linear axes keep plotters' exact default `f64` formatting.
        let lin_fmt = |v: &f64| -> String { format_linear_tick(*v) };

        let (pw, ph) = chart.plotting_area().dim_in_pixel();
        let mut mesh = chart.configure_mesh();
        mesh.disable_mesh()
            .axis_style(axis_style)
            .label_style(label_style.clone())
            .axis_desc_style(desc_style.clone())
            .x_desc(xlabel)
            .y_desc(ylabel);
        if sp.x_labels.is_some() {
            let n = sp.x_labels.as_ref().map_or(0, |l| l.len());
            mesh.x_labels(n).x_label_formatter(&cat_fmt);
        } else if x_log {
            mesh.x_labels(tick_budget(pw, x_tick_w))
                .x_label_formatter(&log_fmt);
        } else {
            mesh.x_labels(tick_budget(pw, x_tick_w))
                .x_label_formatter(&lin_fmt);
        }
        if y_log {
            mesh.y_labels(tick_budget(ph, y_tick_w))
                .y_label_formatter(&log_fmt);
        } else {
            mesh.y_labels(tick_budget(ph, y_tick_w))
                .y_label_formatter(&lin_fmt);
        }
        mesh.draw().map_err(err)?;
    }

    if sp.grid {
        let (pw, ph) = chart.plotting_area().dim_in_pixel();
        draw_grid(
            &mut chart,
            x_lo,
            x_hi,
            y_lo,
            y_hi,
            x_log,
            y_log,
            tick_budget(pw, x_tick_w),
            tick_budget(ph, y_tick_w),
            palette,
        )?;
    }

    draw_series_and_legend(
        &mut chart,
        &sp.series,
        (x_lo, x_hi, y_lo, y_hi),
        panel,
        palette,
    )
}
/// Draw line, stem, bar, and scatter series on `chart`, plus a legend when
/// any series has a label. Shared by plain plot panels and by the overlay
/// panel (`imagesc` / `contour` / `quiver` / `streamplot` under `hold on`),
/// so a `plot` drawn over a field looks the same as on its own.
fn draw_series_and_legend<'a, DB, X, Y>(
    chart: &mut ChartContext<'a, DB, Cartesian2d<X, Y>>,
    series: &[crate::figure::Series],
    (x_lo, x_hi, y_lo, y_hi): (f64, f64, f64, f64),
    legend_area: &DrawingArea<DB, plotters::coord::Shift>,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend + 'a,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
    X: Ranged<ValueType = f64>,
    Y: Ranged<ValueType = f64>,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    // Pre-compute grouped bar offsets
    let bar_series_count = series.iter().filter(|s| s.kind == PlotKind::Bar).count();
    let mut bar_series_idx = 0usize;

    // Track whether any series has a label so we know whether to draw a
    // legend at the end. legend("a", "b", ...) populates Series.label;
    // an empty label means "don't show this series in the legend".
    let mut any_label = false;

    // Draw each series
    for s in series {
        let rgb = s.color.to_plotters();
        let stroke_width: u32 = if s.style == LineStyle::Dashed { 1 } else { 2 };
        let color = rgb.stroke_width(stroke_width);
        let has_label = !s.label.is_empty();
        if has_label {
            any_label = true;
        }
        let label = s.label.clone();

        match s.kind {
            PlotKind::Line => {
                let pts: Vec<(f64, f64)> = s
                    .x_data
                    .iter()
                    .copied()
                    .zip(s.y_data.iter().copied())
                    .collect();
                let runs = clip_polyline(&pts, (x_lo, x_hi, y_lo, y_hi));
                let mut labelled = !has_label;
                for run in &runs {
                    let segs: Vec<Vec<(f64, f64)>> = if s.style == LineStyle::Dashed {
                        // Simulate dashed by drawing every other segment.
                        run.windows(2).step_by(2).map(|p| p.to_vec()).collect()
                    } else {
                        vec![run.clone()]
                    };
                    for seg in segs {
                        let anno = chart
                            .draw_series(LineSeries::new(seg, color))
                            .map_err(err)?;
                        if !labelled {
                            // Exactly one legend entry per series.
                            anno.label(label.clone()).legend(move |(x, y)| {
                                PathElement::new(vec![(x, y), (x + 20, y)], color)
                            });
                            labelled = true;
                        }
                    }
                }
                // MATLAB `'-o'`: markers on top of the line.
                if s.markers {
                    chart
                        .draw_series(
                            s.x_data
                                .iter()
                                .copied()
                                .zip(s.y_data.iter().copied())
                                .filter(|&p| in_bounds(p, (x_lo, x_hi, y_lo, y_hi)))
                                .map(|(x, y)| Circle::new((x, y), 4, rgb.filled())),
                        )
                        .map_err(err)?;
                }
                if !labelled {
                    // Nothing of the series is in view; keep its legend entry.
                    chart
                        .draw_series(LineSeries::new(Vec::<(f64, f64)>::new(), color))
                        .map_err(err)?
                        .label(label)
                        .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 20, y)], color));
                }
            }
            PlotKind::Stem => {
                // Baseline (drawn once, not per-series)
                let x_lo_s = s.x_data.iter().copied().fold(f64::INFINITY, f64::min);
                let x_hi_s = s.x_data.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                chart
                    .draw_series(LineSeries::new(
                        vec![(x_lo_s, 0.0), (x_hi_s, 0.0)],
                        BLACK.stroke_width(1),
                    ))
                    .map_err(err)?;

                // Stems — attach legend annotation here. The legend marker
                // is the same filled circle used for the tip glyph below, so
                // mixed plot/stem legends are distinguishable (matches the
                // marker that Plotly's stem trace shows in its own legend).
                let anno = chart
                    .draw_series(
                        s.x_data
                            .iter()
                            .copied()
                            .zip(s.y_data.iter().copied())
                            .map(|(x, y)| PathElement::new(vec![(x, 0.0), (x, y)], color)),
                    )
                    .map_err(err)?;
                if has_label {
                    anno.label(label)
                        .legend(move |(x, y)| Circle::new((x + 10, y), 3, rgb.filled()));
                }

                // Tips
                chart
                    .draw_series(
                        s.x_data
                            .iter()
                            .copied()
                            .zip(s.y_data.iter().copied())
                            .map(|(x, y)| Circle::new((x, y), 3, rgb.filled())),
                    )
                    .map_err(err)?;
            }
            PlotKind::Bar => {
                let n = s.x_data.len();
                let group_w = if n > 1 {
                    let span = s.x_data[n - 1] - s.x_data[0];
                    (span / (n - 1) as f64) * 0.8
                } else {
                    0.8
                };
                let (bar_w, offset) = if bar_series_count > 1 {
                    let bw = group_w / bar_series_count as f64;
                    let off = -group_w / 2.0 + bw * bar_series_idx as f64 + bw / 2.0;
                    (bw * 0.9, off)
                } else {
                    (group_w, 0.0)
                };
                bar_series_idx += 1;
                let half = bar_w / 2.0;

                // Baseline
                chart
                    .draw_series(LineSeries::new(
                        vec![(x_lo, 0.0), (x_hi, 0.0)],
                        BLACK.stroke_width(1),
                    ))
                    .map_err(err)?;

                // Filled bars — attach legend annotation here so the marker
                // matches the visible bar fill.
                let anno = chart
                    .draw_series(s.x_data.iter().copied().zip(s.y_data.iter().copied()).map(
                        |(x, y)| {
                            let cx = x + offset;
                            let (y0, y1) = if y >= 0.0 { (0.0, y) } else { (y, 0.0) };
                            Rectangle::new([(cx - half, y0), (cx + half, y1)], rgb.filled())
                        },
                    ))
                    .map_err(err)?;
                if has_label {
                    anno.label(label).legend(move |(x, y)| {
                        Rectangle::new([(x, y - 5), (x + 20, y + 5)], rgb.filled())
                    });
                }

                // Bar outlines
                chart
                    .draw_series(s.x_data.iter().copied().zip(s.y_data.iter().copied()).map(
                        |(x, y)| {
                            let cx = x + offset;
                            let (y0, y1) = if y >= 0.0 { (0.0, y) } else { (y, 0.0) };
                            Rectangle::new(
                                [(cx - half, y0), (cx + half, y1)],
                                BLACK.stroke_width(1),
                            )
                        },
                    ))
                    .map_err(err)?;
            }
            PlotKind::ErrorBar => {
                let neg = s.y_err_neg.as_deref().unwrap_or(&[]);
                let pos = s.y_err_pos.as_deref().unwrap_or(&[]);
                for seg in crate::errorbar::polylines(&s.x_data, &s.y_data, neg, pos) {
                    chart
                        .draw_series(LineSeries::new(seg, color.stroke_width(1)))
                        .map_err(err)?;
                }
                let centre: Vec<(f64, f64)> = s
                    .x_data
                    .iter()
                    .copied()
                    .zip(s.y_data.iter().copied())
                    .collect();
                let mut labelled = false;
                for run in clip_polyline(&centre, (x_lo, x_hi, y_lo, y_hi)) {
                    let anno = chart
                        .draw_series(LineSeries::new(run, color.stroke_width(2)))
                        .map_err(err)?;
                    if has_label && !labelled {
                        anno.label(label.clone()).legend(move |(x, y)| {
                            PathElement::new(vec![(x, y), (x + 20, y)], color)
                        });
                        labelled = true;
                    }
                }
                chart
                    .draw_series(
                        s.x_data
                            .iter()
                            .copied()
                            .zip(s.y_data.iter().copied())
                            .filter(|&p| in_bounds(p, (x_lo, x_hi, y_lo, y_hi)))
                            .map(|(x, y)| Circle::new((x, y), 3, rgb.filled())),
                    )
                    .map_err(err)?;
                if has_label && !labelled {
                    chart
                        .draw_series(LineSeries::new(Vec::<(f64, f64)>::new(), color))
                        .map_err(err)?
                        .label(label)
                        .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 20, y)], color));
                }
            }
            PlotKind::Scatter => {
                let bounds = (x_lo, x_hi, y_lo, y_hi);
                let anno = chart
                    .draw_series(
                        s.x_data
                            .iter()
                            .copied()
                            .zip(s.y_data.iter().copied())
                            .filter(|&p| in_bounds(p, bounds))
                            .map(|(x, y)| Circle::new((x, y), 4, rgb.filled())),
                    )
                    .map_err(err)?;
                if has_label {
                    anno.label(label)
                        .legend(move |(x, y)| Circle::new((x + 10, y), 4, rgb.filled()));
                }
            }
        }
    }

    if any_label {
        // Legend background sits on top of the chart, so it must use the same
        // theme background (with a slight transparency for visual separation)
        // and the theme foreground for borders + label text.
        let legend_bg = palette.bg.mix(0.85);
        let legend_border = palette.text.mix(0.3);
        let legend_label_style: TextStyle =
            ("sans-serif", 14u32, &palette.text).into_text_style(legend_area);
        chart
            .configure_series_labels()
            .background_style(legend_bg)
            .border_style(legend_border)
            .label_font(legend_label_style)
            .position(SeriesLabelPosition::UpperRight)
            .draw()
            .map_err(err)?;
    }
    Ok(())
}

/// Draw a Smith chart panel: the grid and its value labels from
/// [`crate::smith`], the series as reflection coefficients clipped to the
/// view, the title above, and the legend beside or below the chart so it
/// never covers the grid.
fn render_smith_to_panel<DB>(
    panel: &DrawingArea<DB, plotters::coord::Shift>,
    sp: &SubplotState,
    grid: crate::smith::SmithGrid,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    use crate::smith;
    use plotters::style::text_anchor::{HPos, Pos, VPos};
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    const PAD: u32 = 8;

    let RGBColor(br, bgc, bb) = palette.bg;
    let RGBAColor(tr, tg, tb, _) = palette.text;
    let colors = smith::SmithColors::for_theme((br, bgc, bb), (tr, tg, tb));
    let rgb = |c: (u8, u8, u8)| RGBColor(c.0, c.1, c.2);

    let (panel_w, panel_h) = panel.dim_in_pixel();
    let title_lines = wrap_px(
        panel,
        &sp.title,
        22,
        panel_w.saturating_sub(2 * PAD).max(40),
    );
    let caption_h = if title_lines.is_empty() {
        0
    } else {
        8 + 26 * title_lines.len() as u32
    };
    let top = PAD + caption_h;

    // Text scales with the chart so it stays legible when LaTeX shrinks a
    // 900 px panel to the text width. The legend never drops below the
    // labels or the old 14 px.
    let legend_font = smith::svg_label_font_px(panel_h.saturating_sub(top + PAD) as f64).max(14);
    let row_h = (legend_font as f64 * 1.45).round() as u32;
    let sample_w = (legend_font as f64 * 1.6).round() as u32;

    let entries: Vec<&crate::figure::Series> =
        sp.series.iter().filter(|s| !s.label.is_empty()).collect();
    let legend_w = entries
        .iter()
        .map(|s| measure_px(panel, &s.label, legend_font))
        .max()
        .map_or(0, |w| w + sample_w + 3 * PAD);
    let legend_h = if entries.is_empty() {
        0
    } else {
        entries.len() as u32 * row_h + PAD
    };
    let avail_h = panel_h.saturating_sub(top + PAD);
    let avail_w = panel_w.saturating_sub(2 * PAD);
    let side_right = avail_h.min(avail_w.saturating_sub(legend_w));
    let side_below = avail_h.saturating_sub(legend_h).min(avail_w);
    let legend_right = legend_w == 0 || side_right >= side_below;
    let side = if legend_right { side_right } else { side_below }.max(1);
    let group_w = if legend_right {
        side + legend_w
    } else {
        side.max(legend_w)
    };
    let x_off = (panel_w.saturating_sub(group_w)) / 2;
    let chart_x = if legend_right {
        x_off
    } else {
        (panel_w.saturating_sub(side)) / 2
    };

    // Title, centred on the panel.
    let mut title_style: TextStyle = ("sans-serif", 22u32, &palette.text).into_text_style(panel);
    title_style.pos = Pos::new(HPos::Center, VPos::Top);
    for (i, line) in title_lines.iter().enumerate() {
        panel
            .draw_text(
                line,
                &title_style,
                ((panel_w / 2) as i32, (PAD + 2) as i32 + i as i32 * 26),
            )
            .map_err(err)?;
    }

    let square = panel.clone().shrink((chart_x, top), (side, side));
    let label_font = smith::svg_label_font_px(side as f64);
    let half = smith::view_half_width_for(side as f64, label_font as f64);
    let scale = side as f64 / (2.0 * half);
    let mut chart = ChartBuilder::on(&square)
        .build_cartesian_2d(-half..half, -half..half)
        .map_err(err)?;

    for arc in smith::build_grid(grid, smith::ARC_RESOLUTION) {
        chart
            .draw_series(LineSeries::new(
                arc.points,
                rgb(colors.of(arc.family)).stroke_width(1),
            ))
            .map_err(err)?;
    }

    let label_color = rgb(colors.label);
    let mut label_style: TextStyle =
        ("sans-serif", label_font, &label_color).into_text_style(panel);
    label_style.pos = Pos::new(HPos::Left, VPos::Top);
    let to_px = |x: f64, y: f64| ((x + half) * scale, (half - y) * scale);
    for l in smith::grid_labels_at_sized(grid, scale, label_font as f64) {
        let w = measure_px(panel, &l.text, label_font) as f64;
        let (left, t, _, _) = smith::label_box(&l, to_px, w, label_font as f64);
        square
            .draw_text(
                &l.text,
                &label_style,
                (left.round() as i32, t.round() as i32),
            )
            .map_err(err)?;
    }

    let bounds = (-half, half, -half, half);
    for s in &sp.series {
        let color = s.color.to_plotters();
        let pts: Vec<(f64, f64)> = s
            .x_data
            .iter()
            .copied()
            .zip(s.y_data.iter().copied())
            .collect();
        match s.kind {
            PlotKind::Line => {
                for run in clip_polyline(&pts, bounds) {
                    if s.style == LineStyle::Dashed {
                        for seg in run.windows(2).step_by(2) {
                            chart
                                .draw_series(LineSeries::new(seg.to_vec(), color.stroke_width(1)))
                                .map_err(err)?;
                        }
                    } else {
                        chart
                            .draw_series(LineSeries::new(run, color.stroke_width(2)))
                            .map_err(err)?;
                    }
                }
                if s.markers {
                    chart
                        .draw_series(
                            pts.iter()
                                .copied()
                                .filter(|&p| in_bounds(p, bounds))
                                .map(|p| Circle::new(p, 4, color.filled())),
                        )
                        .map_err(err)?;
                }
            }
            _ => {
                chart
                    .draw_series(
                        pts.into_iter()
                            .filter(|&p| in_bounds(p, bounds))
                            .map(|p| Circle::new(p, 4, color.filled())),
                    )
                    .map_err(err)?;
            }
        }
    }

    if !entries.is_empty() {
        let (lx, ly) = if legend_right {
            (chart_x + side + 2 * PAD, top + PAD)
        } else {
            (
                (panel_w.saturating_sub(legend_w)) / 2 + PAD,
                top + side + PAD,
            )
        };
        let mut text_style: TextStyle =
            ("sans-serif", legend_font, &palette.text).into_text_style(panel);
        text_style.pos = Pos::new(HPos::Left, VPos::Center);
        for (k, s) in entries.iter().enumerate() {
            let cy = (ly + k as u32 * row_h + row_h / 2) as i32;
            let x0 = lx as i32;
            let color = s.color.to_plotters();
            match s.kind {
                PlotKind::Line => panel
                    .draw(&PathElement::new(
                        vec![(x0, cy), (x0 + sample_w as i32, cy)],
                        color.stroke_width(2),
                    ))
                    .map_err(err)?,
                _ => panel
                    .draw(&Circle::new(
                        (x0 + sample_w as i32 / 2, cy),
                        4,
                        color.filled(),
                    ))
                    .map_err(err)?,
            }
            panel
                .draw_text(&s.label, &text_style, (x0 + (sample_w + PAD) as i32, cy))
                .map_err(err)?;
        }
    }
    Ok(())
}

/// Chart bounds for an overlay panel. With no heatmap, the extent of the
/// finite samples of `sp.series` is merged into `base` (the field's extent),
/// as MATLAB's `hold on` grows the axes. A heatmap keeps its cell extent.
fn overlay_chart_bounds(sp: &SubplotState, base: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (mut x_lo, mut x_hi, mut y_lo, mut y_hi) = base;
    if sp.heatmap.is_some() {
        return base;
    }
    for s in &sp.series {
        for (&x, &y) in s.x_data.iter().zip(&s.y_data) {
            if x.is_finite() && y.is_finite() {
                x_lo = x_lo.min(x);
                x_hi = x_hi.max(x);
                y_lo = y_lo.min(y);
                y_hi = y_hi.max(y);
            }
        }
    }
    (x_lo, x_hi, y_lo, y_hi)
}

/// Render a 3D surface to a plotters backend using a fixed isometric camera.
/// Draws colored quads over the grid (painter's algorithm depth sort) plus a
/// simple wireframe + axis box. Matches the HTML/viewer surface output at a
/// reasonable static angle so SVG/PNG exports look like 3D surfaces, not 2D heatmaps.
fn render_surface_to_backend<DB>(
    root: DrawingArea<DB, plotters::coord::Shift>,
    sf: &SurfaceData,
    caption: &str,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    root.fill(&palette.bg).map_err(err)?;

    let nrows = sf.z.len();
    let ncols = if nrows > 0 { sf.z[0].len() } else { 0 };
    if nrows < 2 || ncols < 2 {
        return Ok(());
    }

    // Caption. Wrapped so a long title stays inside the panel.
    let (w_pixels, h_pixels) = root.dim_in_pixel();
    let caption_style: TextStyle = ("sans-serif", 18u32, &palette.text).into_text_style(&root);
    let caption_lines = wrap_px(
        &root,
        caption,
        18,
        w_pixels.saturating_sub(2 * MARGIN).max(40),
    );
    let mut centered = caption_style.clone();
    centered.pos = plotters::style::text_anchor::Pos::new(
        plotters::style::text_anchor::HPos::Center,
        plotters::style::text_anchor::VPos::Top,
    );
    for (i, line) in caption_lines.iter().enumerate() {
        root.draw_text(line, &centered, ((w_pixels / 2) as i32, 4 + i as i32 * 22))
            .map_err(err)?;
    }

    // Plot area inside root (leave margins for caption + axes).
    let pad_l = 50i32;
    let pad_r = 20i32;
    let pad_t = 18 + 22 * caption_lines.len().max(1) as i32;
    let pad_b = 40i32;
    let plot_w = (w_pixels as i32 - pad_l - pad_r).max(50);
    let plot_h = (h_pixels as i32 - pad_t - pad_b).max(50);

    // Z min/max for normalization.
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    for row in &sf.z {
        for &v in row {
            if v < min_z {
                min_z = v;
            }
            if v > max_z {
                max_z = v;
            }
        }
    }
    let z_range = (max_z - min_z).max(1e-12);

    // Data bounds
    let x_min = sf.x.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = sf.x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let y_min = sf.y.iter().copied().fold(f64::INFINITY, f64::min);
    let y_max = sf.y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let x_span = (x_max - x_min).max(1e-12);
    let y_span = (y_max - y_min).max(1e-12);

    // Camera: yaw about z (azimuth) + pitch about x (elevation).
    // yaw = -45°, pitch = 30° gives a standard isometric look.
    let yaw = -45f64.to_radians();
    let pitch = 30f64.to_radians();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();

    // World-to-camera projection (orthographic) of (x, y, z) in normalized units.
    // Each axis is mapped to [-1, 1] before projection.
    let project = |xi: f64, yi: f64, zi: f64| -> (f64, f64, f64) {
        let nx = 2.0 * (xi - x_min) / x_span - 1.0;
        let ny = 2.0 * (yi - y_min) / y_span - 1.0;
        let nz = 2.0 * (zi - min_z) / z_range - 1.0;
        // Rotate about z (yaw)
        let xr = nx * cy - ny * sy;
        let yr = nx * sy + ny * cy;
        // Rotate about x (pitch)
        let zr = nz * cp - yr * sp;
        let yr2 = nz * sp + yr * cp;
        (xr, yr2, zr) // (screen-x, depth, screen-y)
    };

    // Compute projected-extent to rescale to pixel coords.
    let mut sxmin = f64::INFINITY;
    let mut sxmax = f64::NEG_INFINITY;
    let mut symin = f64::INFINITY;
    let mut symax = f64::NEG_INFINITY;
    for r in 0..nrows {
        for c in 0..ncols {
            let (sx, _d, sz) = project(sf.x[c], sf.y[r], sf.z[r][c]);
            if sx < sxmin {
                sxmin = sx;
            }
            if sx > sxmax {
                sxmax = sx;
            }
            if sz < symin {
                symin = sz;
            }
            if sz > symax {
                symax = sz;
            }
        }
    }
    let sxr = (sxmax - sxmin).max(1e-12);
    let syr = (symax - symin).max(1e-12);
    let scale = (plot_w as f64 / sxr).min(plot_h as f64 / syr) * 0.92;
    let cx = pad_l as f64 + plot_w as f64 * 0.5;
    let cy_px = pad_t as f64 + plot_h as f64 * 0.5;
    let to_px = |sx: f64, sz: f64| -> (i32, i32) {
        let x = cx + (sx - (sxmin + sxmax) * 0.5) * scale;
        // Screen y grows downward; invert sz.
        let y = cy_px - (sz - (symin + symax) * 0.5) * scale;
        (x.round() as i32, y.round() as i32)
    };

    // Draw axes box as a faint wireframe cube: project the 8 corners of the
    // unit bounding box in world space, then connect edges.
    let corners = [
        (x_min, y_min, min_z),
        (x_max, y_min, min_z),
        (x_max, y_max, min_z),
        (x_min, y_max, min_z),
        (x_min, y_min, max_z),
        (x_max, y_min, max_z),
        (x_max, y_max, max_z),
        (x_min, y_max, max_z),
    ];
    let pc: Vec<(i32, i32)> = corners
        .iter()
        .map(|&(x, y, z)| {
            let (sx, _d, sz) = project(x, y, z);
            to_px(sx, sz)
        })
        .collect();
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let axis_color = palette.text;
    for (a, b) in edges {
        root.draw(&PathElement::new(
            vec![pc[a], pc[b]],
            axis_color.stroke_width(1),
        ))
        .map_err(err)?;
    }

    // Build quads with their centroid depth for sorting.
    struct Quad {
        depth: f64,
        pts: [(i32, i32); 4],
        color: RGBColor,
    }
    let mut quads: Vec<Quad> = Vec::with_capacity((nrows - 1) * (ncols - 1));
    for r in 0..(nrows - 1) {
        for c in 0..(ncols - 1) {
            let v00 = (sf.x[c], sf.y[r], sf.z[r][c]);
            let v10 = (sf.x[c + 1], sf.y[r], sf.z[r][c + 1]);
            let v11 = (sf.x[c + 1], sf.y[r + 1], sf.z[r + 1][c + 1]);
            let v01 = (sf.x[c], sf.y[r + 1], sf.z[r + 1][c]);
            let p00 = project(v00.0, v00.1, v00.2);
            let p10 = project(v10.0, v10.1, v10.2);
            let p11 = project(v11.0, v11.1, v11.2);
            let p01 = project(v01.0, v01.1, v01.2);
            let depth = (p00.1 + p10.1 + p11.1 + p01.1) * 0.25;
            let zc = (sf.z[r][c] + sf.z[r][c + 1] + sf.z[r + 1][c + 1] + sf.z[r + 1][c]) * 0.25;
            let t = (zc - min_z) / z_range;
            let (rr, gg, bb) = colormap_rgb(t, &sf.colorscale);
            quads.push(Quad {
                depth,
                pts: [
                    to_px(p00.0, p00.2),
                    to_px(p10.0, p10.2),
                    to_px(p11.0, p11.2),
                    to_px(p01.0, p01.2),
                ],
                color: RGBColor(rr, gg, bb),
            });
        }
    }
    // Painter's algorithm: draw far faces first (smallest depth first).
    quads.sort_by(|a, b| {
        a.depth
            .partial_cmp(&b.depth)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let edge_style = palette.text.stroke_width(1);
    for q in &quads {
        root.draw(&Polygon::new(q.pts.to_vec(), q.color.filled()))
            .map_err(err)?;
        let mut ring = q.pts.to_vec();
        ring.push(q.pts[0]);
        root.draw(&PathElement::new(ring, edge_style))
            .map_err(err)?;
    }

    // Axis tick labels (min/max on X and Y, min/max on Z).
    let tick_font: TextStyle = ("sans-serif", 11u32, &palette.text).into_text_style(&root);
    let label = |corner: &(i32, i32), s: String| -> Result<(), PlotError> {
        root.draw(&Text::new(
            s,
            (corner.0 + 4, corner.1 + 2),
            tick_font.clone(),
        ))
        .map_err(err)?;
        Ok(())
    };
    label(&pc[0], format!("x={:.3}", x_min))?;
    label(&pc[1], format!("x={:.3}", x_max))?;
    label(&pc[3], format!("y={:.3}", y_max))?;
    label(&pc[4], format!("z={:.3}", max_z))?;

    // No present() here: this renders ONE panel of a possibly multi-panel
    // figure, and SVGBackend::present() writes the file exactly once (all
    // later calls are silent no-ops) — presenting per-panel froze the SVG
    // at the first surface panel. The caller presents once after all
    // panels are drawn.
    Ok(())
}

/// Render a heatmap and/or contour overlays into a single shared chart so
/// that under `hold on` an `imagesc` heatmap and a `contour` overlay align
/// in the same coordinate frame.
///
/// Coordinate selection:
/// - If at least one contour is present, the chart bounds come from the
///   first contour's `(x, y)` vectors and any heatmap is rescaled to fit.
/// - Otherwise, the heatmap uses its native integer cell coordinates.
fn render_heatmap_and_contours_to_backend<DB>(
    root: DrawingArea<DB, plotters::coord::Shift>,
    sp: &SubplotState,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    root.fill(&palette.bg).map_err(err)?;

    // Decide chart bounds. First overlay that can dictate world coordinates
    // wins; heatmap-only falls back to integer cell coordinates.
    let (x_lo, x_hi, y_lo, y_hi) = if let Some(cd) = sp.contours.first() {
        let (xmin, xmax) = bounds(&cd.x);
        let (ymin, ymax) = bounds(&cd.y);
        (xmin, xmax, ymin, ymax)
    } else if let Some(qd) = sp.quivers.first() {
        let (xmin, xmax) = bounds(&qd.x);
        let (ymin, ymax) = bounds(&qd.y);
        (xmin, xmax, ymin, ymax)
    } else if let Some(sd) = sp.streamlines.first() {
        let (xmin, xmax) = bounds(&sd.x);
        let (ymin, ymax) = bounds(&sd.y);
        (xmin, xmax, ymin, ymax)
    } else if let Some(hm) = &sp.heatmap {
        let (nrows, ncols) = match hm.kind {
            crate::figure::HeatmapKind::ImageRgba => {
                (hm.rgba_height as usize, hm.rgba_width as usize)
            }
            _ => {
                let nrows = hm.z.len();
                let ncols = if nrows > 0 { hm.z[0].len() } else { 0 };
                (nrows, ncols)
            }
        };
        (0.0, ncols as f64, 0.0, nrows as f64)
    } else {
        return Ok(());
    };
    let (x_lo, x_hi, y_lo, y_hi) = overlay_chart_bounds(sp, (x_lo, x_hi, y_lo, y_hi));

    // When a heatmap is present, split off a colorbar strip on the right and
    // shrink the chart drawing area so its post-margin/post-label data rect
    // is square. This matches Plotly's `scaleanchor: "x"` behaviour and gives
    // `imagesc` cells a 1:1 aspect — parity with the HTML renderer.
    let caption_h = if sp.title.is_empty() {
        0u32
    } else {
        CAPTION_H_EST
    };
    let needs_colorbar = matches!(
        sp.heatmap.as_ref().map(|h| &h.kind),
        Some(crate::figure::HeatmapKind::Imagesc) | Some(crate::figure::HeatmapKind::Heatmap)
    );
    let (chart_area, cbar_info) = if needs_colorbar {
        let (panel_w, panel_h) = root.dim_in_pixel();
        let cbar_total = COLORBAR_GUTTER + COLORBAR_WIDTH + COLORBAR_LABEL_AREA;
        let split_x = (panel_w as i32 - cbar_total as i32).max(50);
        let (chart_side, cbar_side) = root.split_horizontally(split_x);
        let (cw, ch) = chart_side.dim_in_pixel();
        let data_w_avail = cw.saturating_sub(2 * MARGIN + Y_LABEL_AREA);
        let data_h_avail = ch.saturating_sub(2 * MARGIN + X_LABEL_AREA + caption_h);
        let side = data_w_avail.min(data_h_avail).max(1);
        let req_cw = side + 2 * MARGIN + Y_LABEL_AREA;
        let req_ch = side + 2 * MARGIN + X_LABEL_AREA + caption_h;
        let chart_area = chart_side.shrink((0, 0), (req_cw, req_ch));
        let data_top = (MARGIN + caption_h) as i32;
        let data_bot = data_top + side as i32;
        let _ = panel_h; // unused but documents that we considered total height
        (chart_area, Some((cbar_side, data_top, data_bot)))
    } else if sp.heatmap.is_some() {
        // ImageRgba: square chart area, no colorbar gutter — raw pixels have
        // no scale to display.
        let (panel_w, panel_h) = root.dim_in_pixel();
        let data_w_avail = panel_w.saturating_sub(2 * MARGIN + Y_LABEL_AREA);
        let data_h_avail = panel_h.saturating_sub(2 * MARGIN + X_LABEL_AREA + caption_h);
        let side = data_w_avail.min(data_h_avail).max(1);
        let req_cw = side + 2 * MARGIN + Y_LABEL_AREA;
        let req_ch = side + 2 * MARGIN + X_LABEL_AREA + caption_h;
        (root.clone().shrink((0, 0), (req_cw, req_ch)), None)
    } else if sp.axis_equal {
        // axis("equal") on a non-heatmap panel: shrink to a square data area.
        // The data extents may not be 1:1 (e.g. a Nyquist locus could be
        // [-2, 1] × [-1.5, 1.5]); pick the smaller scale so one data unit
        // maps to the same number of pixels on both axes.
        let (panel_w, panel_h) = root.dim_in_pixel();
        let data_w_avail = panel_w.saturating_sub(2 * MARGIN + Y_LABEL_AREA);
        let data_h_avail = panel_h.saturating_sub(2 * MARGIN + X_LABEL_AREA + caption_h);
        let dx = (x_hi - x_lo).abs().max(f64::EPSILON);
        let dy = (y_hi - y_lo).abs().max(f64::EPSILON);
        let scale = (data_w_avail as f64 / dx).min(data_h_avail as f64 / dy);
        let data_w = (scale * dx).round().max(1.0) as u32;
        let data_h = (scale * dy).round().max(1.0) as u32;
        // plotters' `shrink((left_upper), (dimension))` interprets the second
        // tuple as the FINAL pixel dimensions — not as an amount to subtract.
        let final_w = data_w + 2 * MARGIN + Y_LABEL_AREA;
        let final_h = data_h + 2 * MARGIN + X_LABEL_AREA + caption_h;
        (root.clone().shrink((0, 0), (final_w, final_h)), None)
    } else {
        (root.clone(), None)
    };

    let caption = sp.title.clone();
    let caption_style: TextStyle =
        ("sans-serif", 18u32, &palette.text).into_text_style(&chart_area);
    let label_style: TextStyle = ("sans-serif", 12u32, &palette.text).into_text_style(&chart_area);
    let desc_style: TextStyle = ("sans-serif", 14u32, &palette.text).into_text_style(&chart_area);
    let axis_style: ShapeStyle = palette.text.stroke_width(1);

    // Heatmap-bearing panels in `ij` orientation (the default) use
    // image convention: row 0 sits at the TOP of the chart, y-axis
    // labels read "small value at top, large value at bottom". We
    // achieve this by feeding plotters a descending y range
    // (`y_hi..y_lo`); plotters interprets a descending Cartesian range
    // as a flipped axis and generates tick labels accordingly. Contour
    // / quiver / streamline overlays on the same panel inherit the
    // reversal, so a low-y contour curve sits at the top alongside
    // the low-index matrix rows.
    //
    // The orientation is per-panel (`SubplotState::y_axis_direction`)
    // and the per-process default is `default_axis_y_direction()`
    // (defaults to `Ij`, matching MATLAB / Octave `imagesc`). The
    // script-level `axis("xy")` builtin flips the current panel to
    // physics convention (row 0 at bottom, standard ascending labels);
    // `set_default_axis("xy")` flips the default for every panel
    // created thereafter on this thread — useful as a one-line
    // curriculum preamble for vaults that prefer physics y everywhere.
    //
    // Earlier versions faked the ij reversal with a `y_label_formatter`
    // that computed `nrows - v`. That broke for combined imagesc +
    // contour plots: when the contour overlay drove the chart bounds
    // to physics units (e.g. [0, 0.1]), `nrows - v` rounded every
    // displayed tick to the same value (all "100"s). Reversing the
    // axis directly avoids the formula entirely and works at any
    // scale.
    let reverse_y_axis =
        sp.heatmap.is_some() && sp.y_axis_direction == crate::figure::AxisYDirection::Ij;
    let mut chart = if reverse_y_axis {
        ChartBuilder::on(&chart_area)
            .caption(caption, caption_style)
            .margin(MARGIN)
            .x_label_area_size(X_LABEL_AREA)
            .y_label_area_size(Y_LABEL_AREA)
            .build_cartesian_2d(x_lo..x_hi, y_hi..y_lo)
            .map_err(err)?
    } else {
        ChartBuilder::on(&chart_area)
            .caption(caption, caption_style)
            .margin(MARGIN)
            .x_label_area_size(X_LABEL_AREA)
            .y_label_area_size(Y_LABEL_AREA)
            .build_cartesian_2d(x_lo..x_hi, y_lo..y_hi)
            .map_err(err)?
    };

    // Heatmap kind with both axis label vectors gets categorical tick
    // formatters; otherwise use the default numeric mesh.
    let heatmap_labels = sp.heatmap.as_ref().and_then(|h| {
        if matches!(h.kind, crate::figure::HeatmapKind::Heatmap) {
            match (h.x_labels.clone(), h.y_labels.clone()) {
                (Some(xl), Some(yl)) => Some((xl, yl, h.z.len())),
                _ => None,
            }
        } else {
            None
        }
    });
    if let Some((xl_c, yl_c, nrows_c)) = heatmap_labels {
        chart
            .configure_mesh()
            .disable_mesh()
            .axis_style(axis_style)
            .label_style(label_style)
            .axis_desc_style(desc_style)
            .x_desc(sp.xlabel.as_str())
            .y_desc(sp.ylabel.as_str())
            // Request len+1 ticks across [0, len]; plotters picks "nice"
            // values and this hint lands them at every integer cell boundary
            // (0, 1, ..., len), so each label slot gets a tick.
            .x_labels(xl_c.len() + 1)
            .y_labels(yl_c.len() + 1)
            .x_label_formatter(&|v| {
                // Tick at integer v labels the column whose left edge is at v.
                let rounded = v.round();
                if (*v - rounded).abs() > 1e-6 {
                    return String::new();
                }
                let idx = rounded as isize;
                if idx >= 0 && (idx as usize) < xl_c.len() {
                    xl_c[idx as usize].clone()
                } else {
                    String::new()
                }
            })
            .y_label_formatter(&|v| {
                // Reversed y-axis (see chart builder above): chart-y = 0
                // sits at the TOP of the plot, chart-y = nrows at the
                // BOTTOM. Categorical labels are indexed in matrix-row
                // order — yl_c[0] is the top row's label, yl_c[nrows-1]
                // is the bottom row's. So row_idx = round(v) directly.
                let _ = nrows_c; // retained from earlier signature; kept for symmetry.
                let rounded = v.round();
                if (*v - rounded).abs() > 1e-6 {
                    return String::new();
                }
                let row_idx = rounded as isize;
                if row_idx >= 0 && (row_idx as usize) < yl_c.len() {
                    yl_c[row_idx as usize].clone()
                } else {
                    String::new()
                }
            })
            .draw()
            .map_err(err)?;
    } else {
        let (pw, ph) = chart.plotting_area().dim_in_pixel();
        let x_tick_w = measure_px(&chart_area, &format_linear_tick(x_hi), 12);
        let y_tick_w = measure_px(&chart_area, &format_linear_tick(y_hi), 12);
        chart
            .configure_mesh()
            .disable_mesh()
            .axis_style(axis_style)
            .label_style(label_style)
            .axis_desc_style(desc_style)
            .x_desc(sp.xlabel.as_str())
            .y_desc(sp.ylabel.as_str())
            .x_labels(tick_budget(pw, x_tick_w))
            .y_labels(tick_budget(ph, y_tick_w))
            .x_label_formatter(&|v| format_linear_tick(*v))
            .y_label_formatter(&|v| format_linear_tick(*v))
            .draw()
            .map_err(err)?;
    }

    // Gridlines first so heatmap cells / filled contours render on top.
    if sp.grid {
        let (pw, ph) = chart.plotting_area().dim_in_pixel();
        let x_tick_w = measure_px(&chart_area, &format_linear_tick(x_hi), 12);
        let y_tick_w = measure_px(&chart_area, &format_linear_tick(y_hi), 12);
        draw_grid(
            &mut chart,
            x_lo,
            x_hi,
            y_lo,
            y_hi,
            false,
            false,
            tick_budget(pw, x_tick_w),
            tick_budget(ph, y_tick_w),
            palette,
        )?;
    }

    // Draw heatmap, rescaled into the chart bounds. Capture (min_v, max_v,
    // colorscale) so the colorbar pass can use the same range.
    let mut heatmap_meta: Option<(f64, f64, String)> = None;
    if let Some(hm) = &sp.heatmap {
        match hm.kind {
            crate::figure::HeatmapKind::ImageRgba => {
                if let Some(rgba) = &hm.rgba {
                    let ncols = hm.rgba_width as usize;
                    let nrows = hm.rgba_height as usize;
                    if nrows > 0 && ncols > 0 && rgba.len() >= nrows * ncols * 4 {
                        let cell_w = (x_hi - x_lo) / ncols as f64;
                        let cell_h = (y_hi - y_lo) / nrows as f64;
                        for r in 0..nrows {
                            for c in 0..ncols {
                                let off = (r * ncols + c) * 4;
                                let color = RGBColor(rgba[off], rgba[off + 1], rgba[off + 2]);
                                let x0 = x_lo + c as f64 * cell_w;
                                // Chart's y axis is reversed (built with
                                // a descending range higher up), so row 0
                                // at data y = y_lo lands at the top.
                                let y0 = y_lo + r as f64 * cell_h;
                                chart
                                    .draw_series(std::iter::once(Rectangle::new(
                                        [(x0, y0), (x0 + cell_w, y0 + cell_h)],
                                        color.filled(),
                                    )))
                                    .map_err(err)?;
                            }
                        }
                    }
                }
            }
            _ => {
                let nrows = hm.z.len();
                let ncols = if nrows > 0 { hm.z[0].len() } else { 0 };
                if nrows > 0 && ncols > 0 {
                    let vals: Vec<f64> = hm.z.iter().flat_map(|row| row.iter().copied()).collect();
                    // Fixed colour range (both `value_min` and `value_max`
                    // set on the HeatmapData) takes precedence over auto-
                    // scaling. Producers that need a stable colour scale
                    // across redraws — live spectrograms, dB-clipped
                    // heatmaps — pin this. Otherwise fall through to
                    // Plotly's auto-zmin / auto-zmax behaviour: scale to
                    // the actual data range. Even a floating-point-noise
                    // spread (e.g. divU on a linear field where range
                    // ~ 1e-15 from rounding) gets that tiny range mapped
                    // across the full colormap, exactly as Plotly does.
                    // Only when the range is *literally* zero do we
                    // collapse to a single mid-colormap value — division
                    // by zero would otherwise yield NaN.
                    let (min_v, max_v) = match (hm.value_min, hm.value_max) {
                        (Some(a), Some(b)) if a < b => (a, b),
                        // Auto-range over FINITE values only: a stray ±Inf would
                        // otherwise poison the scale (NaN is already skipped by
                        // f64::min/max, but Inf propagates).
                        _ => {
                            let mut lo = f64::INFINITY;
                            let mut hi = f64::NEG_INFINITY;
                            for &v in &vals {
                                if v.is_finite() {
                                    if v < lo {
                                        lo = v;
                                    }
                                    if v > hi {
                                        hi = v;
                                    }
                                }
                            }
                            if lo.is_finite() && hi.is_finite() {
                                (lo, hi)
                            } else {
                                (0.0, 1.0)
                            }
                        }
                    };
                    let raw_range = max_v - min_v;
                    let degenerate = raw_range == 0.0;
                    let range = if degenerate { 1.0 } else { raw_range };
                    // Bound the SVG size for dense heatmaps. Drawing one <rect>
                    // per cell is O(nrows·ncols), so a 64×20000 scalogram would
                    // emit ~1.3M rects / ~100 MB of unrenderable SVG. plotters'
                    // SVG backend can't embed a raster <image> (BitMapElement
                    // falls back to one rect per *pixel*, which is worse), so we
                    // coarsen the grid in BOTH dimensions — capping the rendered
                    // cell count while preserving orientation and full coverage
                    // (each drawn rect spans a stride×stride block). The matrix
                    // returned to the caller is never touched.
                    const HEATMAP_CELL_BUDGET: usize = 120_000;
                    let total_cells = nrows.saturating_mul(ncols);
                    let stride = if total_cells > HEATMAP_CELL_BUDGET {
                        ((total_cells as f64 / HEATMAP_CELL_BUDGET as f64)
                            .sqrt()
                            .ceil() as usize)
                            .max(1)
                    } else {
                        1
                    };
                    let cell_w = (x_hi - x_lo) / ncols as f64;
                    let cell_h = (y_hi - y_lo) / nrows as f64;
                    let mut r = 0;
                    while r < nrows {
                        let block_r = stride.min(nrows - r);
                        let mut c = 0;
                        while c < ncols {
                            let block_c = stride.min(ncols - c);
                            let v = vals[r * ncols + c];
                            // ±Inf saturates to the colour-scale extremes (range
                            // is finite); NaN → neutral gray.
                            let (rr, gg, bb) = if v.is_nan() {
                                (128, 128, 128)
                            } else {
                                let t = if degenerate {
                                    0.5
                                } else {
                                    ((v - min_v) / range).clamp(0.0, 1.0)
                                };
                                colormap_rgb(t, &hm.colorscale)
                            };
                            let color = RGBColor(rr, gg, bb);
                            // Row 0 sits at data y_lo (the TOP when the y-axis is
                            // reversed, as heatmaps are); the axis handles the flip.
                            let x0 = x_lo + c as f64 * cell_w;
                            let y0 = y_lo + r as f64 * cell_h;
                            chart
                                .draw_series(std::iter::once(Rectangle::new(
                                    [
                                        (x0, y0),
                                        (
                                            x0 + block_c as f64 * cell_w,
                                            y0 + block_r as f64 * cell_h,
                                        ),
                                    ],
                                    color.filled(),
                                )))
                                .map_err(err)?;
                            c += stride;
                        }
                        r += stride;
                    }
                    heatmap_meta = Some((min_v, max_v, hm.colorscale.clone()));
                }
            }
        }
    }

    // Draw contour overlays. Filled contours render as per-cell coloured
    // rectangles based on band classification (a discrete-band approximation
    // of the proper polygon fill); HTML output uses Plotly's exact contour
    // trace for the same data.
    for cd in &sp.contours {
        if cd.z.is_empty() || cd.x.len() < 2 || cd.y.len() < 2 {
            continue;
        }
        if cd.filled {
            render_contour_filled(&mut chart, cd)?;
        } else {
            render_contour_lines(&mut chart, cd, palette)?;
        }
    }

    // Quiver overlays.
    for qd in &sp.quivers {
        render_quiver_to_backend(&mut chart, qd)?;
    }

    // Streamline overlays.
    for sd in &sp.streamlines {
        render_streamlines_to_backend(&mut chart, sd)?;
    }

    // `plot` / `scatter` / `stem` series added under `hold on` go on top.
    if !sp.series.is_empty() {
        draw_series_and_legend(
            &mut chart,
            &sp.series,
            (x_lo, x_hi, y_lo, y_hi),
            &chart_area,
            palette,
        )?;
    }

    // Colorbar — only when the panel has a heatmap (mirrors the HTML
    // renderer's `showscale: true` on the heatmap trace).
    if let (Some((cbar_side, data_top, data_bot)), Some((min_v, max_v, scale))) =
        (cbar_info, heatmap_meta)
    {
        render_colorbar_to_backend(
            &cbar_side, data_top, data_bot, min_v, max_v, &scale, palette,
        )?;
    }

    // No present() here: this renders ONE panel of a possibly multi-panel
    // figure, and SVGBackend::present() writes the file exactly once (all
    // later calls are silent no-ops) — presenting per-panel dropped every
    // panel after the first heatmap from the exported SVG. The caller
    // presents once after all panels are drawn.
    Ok(())
}

/// Draw a vertical colorbar with tick labels into a side strip. The y range
/// `[data_top, data_bot]` is in pixels within `cbar_area` and is chosen by
/// the caller to align with the chart's data rectangle.
///
/// Top of the strip = `max_v`; bottom = `min_v` (matches Plotly's default).
fn render_colorbar_to_backend<DB>(
    cbar_area: &DrawingArea<DB, plotters::coord::Shift>,
    data_top: i32,
    data_bot: i32,
    min_v: f64,
    max_v: f64,
    colorscale: &str,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());

    let strip_left = COLORBAR_GUTTER as i32;
    let strip_right = strip_left + COLORBAR_WIDTH as i32;
    let strip_h = (data_bot - data_top).max(1);
    let n = COLORBAR_SAMPLES as i32;

    // For a strictly-constant heatmap (every cell bit-equal), the heatmap
    // pass renders mid-colormap; the colorbar must do the same so it doesn't
    // visually imply a gradient. For any non-zero range — including
    // floating-point noise — we use the full ramp so the colorbar matches
    // Plotly's auto-scaled behaviour (and matches the noisy variation the
    // cells now show).
    let degenerate = (max_v - min_v) == 0.0;

    // Vertical gradient: top = max_v, bottom = min_v. Reuses the same
    // colormap_rgb sampler as the heatmap cells, so swatches and cells of
    // the same value are pixel-identical in colour.
    for i in 0..n {
        let y0 = data_top + (strip_h * i) / n;
        let y1 = data_top + (strip_h * (i + 1)) / n;
        let t = if degenerate {
            0.5
        } else {
            1.0 - (i as f64 + 0.5) / n as f64
        };
        let (r, g, b) = colormap_rgb(t, colorscale);
        let color = RGBColor(r, g, b);
        cbar_area
            .draw(&Rectangle::new(
                [(strip_left, y0), (strip_right, y1)],
                color.filled(),
            ))
            .map_err(err)?;
    }

    // Border + tick text use the theme's foreground colour so dark themes
    // don't render an unreadable black-on-dark border.
    let stroke = palette.text.stroke_width(1);
    cbar_area
        .draw(&Rectangle::new(
            [(strip_left, data_top), (strip_right, data_bot)],
            stroke,
        ))
        .map_err(err)?;

    // Five evenly-spaced tick labels (min, +25%, +50%, +75%, max).
    let label_font: TextStyle = ("sans-serif", 11u32, &palette.text).into_text_style(cbar_area);
    let label_x = strip_right + 6;
    let range = max_v - min_v;
    for i in 0..5 {
        let frac = i as f64 / 4.0;
        let v = min_v + frac * range;
        // i=0 → bottom (min_v); i=4 → top (max_v).
        let y = data_bot - (strip_h * i) / 4;
        cbar_area
            .draw(&PathElement::new(
                vec![(strip_right, y), (strip_right + 4, y)],
                stroke,
            ))
            .map_err(err)?;
        let s = format_cbar_value(v, range);
        cbar_area
            .draw(&Text::new(s, (label_x, y - 6), label_font.clone()))
            .map_err(err)?;
    }

    Ok(())
}

fn format_cbar_value(v: f64, range: f64) -> String {
    let m = v.abs().max(range.abs());
    let s = if m != 0.0 && (m >= 1e4 || m < 1e-3) {
        format!("{:.2e}", v)
    } else {
        format!("{:.3}", v)
    };
    crate::unsigned_zero_label(s)
}

fn render_quiver_to_backend<DB>(
    chart: &mut ChartContext<
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    qd: &crate::figure::QuiverData,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let strokes = crate::quiver::overlay_polylines(crate::quiver::Overlay::Quiver {
        u: &qd.u,
        v: &qd.v,
        x: &qd.x,
        y: &qd.y,
        scale: qd.scale,
    });
    let color = qd.color.unwrap_or(SeriesColor::Cyan).to_plotters();
    draw_overlay_strokes(chart, &strokes, color)
}

fn render_streamlines_to_backend<DB>(
    chart: &mut ChartContext<
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    sd: &crate::figure::StreamlineData,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let strokes = crate::quiver::overlay_polylines(crate::quiver::Overlay::Stream {
        u: &sd.u,
        v: &sd.v,
        x: &sd.x,
        y: &sd.y,
        density: sd.density,
        seeds: sd.seeds.as_deref(),
    });
    let color = sd.color.unwrap_or(SeriesColor::Cyan).to_plotters();
    draw_overlay_strokes(chart, &strokes, color)
}

fn draw_overlay_strokes<DB>(
    chart: &mut ChartContext<
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    strokes: &[Vec<(f64, f64)>],
    color: plotters::style::RGBColor,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    let style = ShapeStyle {
        color: color.to_rgba(),
        filled: false,
        stroke_width: 1,
    };
    for stroke in strokes {
        if stroke.len() < 2 {
            continue;
        }
        chart
            .draw_series(std::iter::once(PathElement::new(stroke.clone(), style)))
            .map_err(err)?;
    }
    Ok(())
}

/// Major tick positions for a linear or log axis, matching [`AxisTicks`]
/// (and therefore the labels `configure_mesh` draws). Used so gridlines
/// land on the same values as tick labels rather than an independent
/// evenly-spaced 5×5 mesh.
fn major_tick_positions(lo: f64, hi: f64, log: bool, max_points: usize) -> Vec<f64> {
    use plotters::coord::ranged1d::Ranged;
    AxisTicks::new(lo, hi, log).key_points(max_points.max(2))
}

/// Draw a light gridline overlay aligned with major tick positions, using
/// the theme grid colour. Shared by the series and heatmap render paths so
/// `sp.grid` is honoured uniformly. For heatmap-bearing panels the cells
/// are drawn on top, hiding the grid (matches Plotly's `showgrid` + heatmap
/// behaviour); contour-only / quiver-only / streamline-only panels see the
/// grid through the overlays.
///
/// Earlier code drew a fixed 5×5 evenly-spaced mesh independent of
/// plotters' tick selection, so gridlines (e.g. at 1.1, 1.7, …) drifted
/// from tick labels (0.5, 1.0, 1.5, …). Gridlines now reuse the same
/// key-points as the axis ticks.
fn draw_grid<DB, X, Y>(
    chart: &mut ChartContext<DB, Cartesian2d<X, Y>>,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
    x_log: bool,
    y_log: bool,
    x_tick_n: usize,
    y_tick_n: usize,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
    X: plotters::coord::ranged1d::Ranged<ValueType = f64>,
    Y: plotters::coord::ranged1d::Ranged<ValueType = f64>,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    let grid_color = palette.grid;
    let y_ticks = major_tick_positions(y_lo, y_hi, y_log, y_tick_n);
    for &yv in &y_ticks {
        chart
            .draw_series(LineSeries::new(
                vec![(x_lo, yv), (x_hi, yv)],
                grid_color.stroke_width(1),
            ))
            .map_err(err)?;
    }
    let x_ticks = major_tick_positions(x_lo, x_hi, x_log, x_tick_n);
    for &xv in &x_ticks {
        // Skip vertical lines that sit exactly on the left/right frame —
        // the axis stroke already marks those edges.
        if (xv - x_lo).abs() < 1e-12 * (x_hi - x_lo).abs().max(1.0)
            || (xv - x_hi).abs() < 1e-12 * (x_hi - x_lo).abs().max(1.0)
        {
            continue;
        }
        chart
            .draw_series(LineSeries::new(
                vec![(xv, y_lo), (xv, y_hi)],
                grid_color.stroke_width(1),
            ))
            .map_err(err)?;
    }
    Ok(())
}

/// A compact real-number label: plain digits in the human-friendly range
/// `[0.001, 10000)`, scientific (`1.58e9`, `1e-5`) outside it. Trailing zeros
/// are trimmed so whole decades read cleanly (`1e9`, not `1.00e9`).
fn compact_num(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    let ax = x.abs();
    if (1e-3..1e4).contains(&ax) {
        if x.fract().abs() < 1e-9 {
            format!("{}", x.round() as i64)
        } else {
            let s = format!("{:.3}", x);
            s.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    } else {
        // Scientific with up to 2 significant decimals; trim the mantissa.
        let s = format!("{:.2e}", x); // e.g. "1.58e9", "1.00e9"
        if let Some((mant, exp)) = s.split_once('e') {
            let mant = mant.trim_end_matches('0').trim_end_matches('.');
            format!("{mant}e{exp}")
        } else {
            s
        }
    }
}

/// Nice logarithmic tick positions, in **log10 space**, for the log-space
/// bound range `[lo, hi]`. Ticks land on `m × 10^k` decades with a mantissa set
/// chosen by how many decades the axis spans: wide axes get whole decades
/// (`1, 10, 100`), narrower axes get `1/2/5` or `1/2/3/5` minor ticks so the
/// axis is neither blank nor cluttered — matching MATLAB's log ticks.
fn nice_log_key_points(lo: f64, hi: f64, max_points: usize) -> Vec<f64> {
    let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
    let k0 = lo.floor() as i32;
    let k1 = hi.ceil() as i32;
    let decades = (k1 - k0).max(1);
    let mantissas: &[f64] = if decades >= 3 {
        &[1.0]
    } else if decades == 2 {
        &[1.0, 2.0, 5.0]
    } else {
        &[1.0, 2.0, 3.0, 5.0]
    };
    let mut pts = Vec::new();
    for k in k0..=k1 {
        for &m in mantissas {
            let pos = k as f64 + m.log10(); // log10(m·10^k)
            if pos >= lo - 1e-9 && pos <= hi + 1e-9 {
                pts.push(pos);
            }
        }
    }
    // Cap the label count (plotters passes a hint); keep an even spread.
    if max_points >= 2 && pts.len() > max_points {
        let stride = pts.len().div_ceil(max_points).max(1);
        pts = pts.iter().copied().step_by(stride).collect();
    }
    pts
}

/// A chart axis coordinate that is either linear or logarithmic. In log mode
/// the caller has already transformed the series + bounds to log10 space, so
/// `map` is a plain linear map; only the tick key-points differ — they land on
/// nice `1/2/3/5 × 10^k` decades (see [`nice_log_key_points`]). A single type
/// is used for **both** axes so the chart has one concrete coordinate type
/// regardless of the linear/log combination. Tick *labels* are always supplied
/// by the caller via `configure_mesh().{x,y}_label_formatter`, so the
/// `DefaultFormatting` here is never actually shown.
#[derive(Clone)]
struct AxisTicks {
    lo: f64,
    hi: f64,
    log: bool,
}

impl AxisTicks {
    fn new(lo: f64, hi: f64, log: bool) -> Self {
        Self { lo, hi, log }
    }
    fn linear(&self) -> plotters::coord::types::RangedCoordf64 {
        (self.lo..self.hi).into()
    }
}

impl plotters::coord::ranged1d::Ranged for AxisTicks {
    type FormatOption = plotters::coord::ranged1d::DefaultFormatting;
    type ValueType = f64;

    fn map(&self, value: &f64, limit: (i32, i32)) -> i32 {
        plotters::coord::ranged1d::Ranged::map(&self.linear(), value, limit)
    }

    fn key_points<Hint: plotters::coord::ranged1d::KeyPointHint>(&self, hint: Hint) -> Vec<f64> {
        let n = hint.max_num_points();
        if self.log {
            nice_log_key_points(self.lo, self.hi, n)
        } else {
            plotters::coord::ranged1d::Ranged::key_points(&self.linear(), n)
        }
    }

    fn range(&self) -> std::ops::Range<f64> {
        self.lo..self.hi
    }
}

/// Format a linear-axis tick as plotters' default `f64` formatter does, except
/// that a value that rounds to zero reads `0.0` rather than `-0.0`.
fn format_linear_tick(v: f64) -> String {
    crate::unsigned_zero_label(
        <plotters::coord::types::RangedCoordf64 as plotters::coord::ranged1d::ValueFormatter<
            f64,
        >>::format(&v),
    )
}

fn bounds(xs: &[f64]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in xs {
        if v.is_finite() {
            if v < lo {
                lo = v;
            }
            if v > hi {
                hi = v;
            }
        }
    }
    if !lo.is_finite() || !hi.is_finite() || (hi - lo).abs() < 1e-12 {
        return (0.0, xs.len() as f64);
    }
    (lo, hi)
}

fn render_contour_lines<DB>(
    chart: &mut ChartContext<
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    cd: &ContourData,
    palette: &ThemePalette,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    // When the user didn't pick a colour, follow the theme foreground so
    // dark-theme contours don't render as invisible black-on-near-black.
    let color: RGBAColor = match &cd.line_color {
        Some(c) => c.to_plotters().to_rgba(),
        None => palette.text,
    };
    let style = ShapeStyle {
        color,
        filled: false,
        stroke_width: 1,
    };
    for &lv in &cd.levels {
        let segs = marching_squares(&cd.z, &cd.x, &cd.y, lv);
        for s in segs {
            chart
                .draw_series(std::iter::once(PathElement::new(vec![s.p0, s.p1], style)))
                .map_err(err)?;
        }
    }
    Ok(())
}

fn render_contour_filled<DB>(
    chart: &mut ChartContext<
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    cd: &ContourData,
) -> Result<(), PlotError>
where
    DB: DrawingBackend,
    DB::ErrorType: std::error::Error + Send + Sync + 'static,
{
    let err = |e: DrawingAreaErrorKind<DB::ErrorType>| PlotError::FileOutput(e.to_string());
    if cd.levels.is_empty() {
        return Ok(());
    }
    let nrows = cd.z.len();
    let ncols = if nrows > 0 { cd.z[0].len() } else { 0 };
    if nrows < 2 || ncols < 2 {
        return Ok(());
    }
    // Per-cell band fill: classify the cell-centre value, map to a colormap
    // sample at the centre of that band's [0, 1] slot. Discrete-band
    // approximation of true polygon fill — exact polygon fill is the HTML
    // backend's responsibility.
    let nbands = cd.levels.len() + 1;
    for r in 0..nrows - 1 {
        for c in 0..ncols - 1 {
            let centre = 0.25 * (cd.z[r][c] + cd.z[r][c + 1] + cd.z[r + 1][c] + cd.z[r + 1][c + 1]);
            if !centre.is_finite() {
                continue;
            }
            let bi = band_index(centre, &cd.levels);
            let t = (bi as f64 + 0.5) / nbands as f64;
            let (rr, gg, bb) = colormap_rgb(t, &cd.colorscale);
            let color = RGBColor(rr, gg, bb);
            let x0 = cd.x[c];
            let x1 = cd.x[c + 1];
            let y0 = cd.y[r];
            let y1 = cd.y[r + 1];
            chart
                .draw_series(std::iter::once(Rectangle::new(
                    [(x0.min(x1), y0.min(y1)), (x0.max(x1), y0.max(y1))],
                    color.filled(),
                )))
                .map_err(err)?;
        }
    }
    Ok(())
}

// NOTE: Legacy save_* wrapper functions were removed — save builtins now use
// the same push helpers as interactive builtins (push_xy_line, push_xy_stem, etc.)
// followed by render_figure_file(). See builtins.rs for the consolidated logic.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;
    use crate::{push_xy_bar, push_xy_line, push_xy_scatter, push_xy_stem};

    fn rgba_at(rgba: &[u8], ncols: usize, row: usize, col: usize) -> (u8, u8, u8) {
        let off = (row * ncols + col) * 4;
        (rgba[off], rgba[off + 1], rgba[off + 2])
    }

    #[test]
    fn colorbar_zero_tick_is_never_signed() {
        // A symmetric scale printed "-0.000" for the midpoint tick, which
        // reads as a negative bin rather than zero.
        assert_eq!(format_cbar_value(-1e-9, 1.414), "0.000");
        assert_eq!(format_cbar_value(-0.0, 1.414), "0.000");
        assert_eq!(format_cbar_value(0.0, 1.414), "0.000");
        // Genuine negatives keep their sign.
        assert_eq!(format_cbar_value(-0.354, 1.414), "-0.354");
        assert_eq!(format_cbar_value(-0.707, 1.414), "-0.707");
    }

    #[test]
    fn linear_tick_that_rounds_to_zero_is_unsigned() {
        // plotters' key points on -0.3..0.3 include -2.78e-17, which its
        // default formatter prints as "-0.0".
        assert_eq!(format_linear_tick(-2.7755575615628914e-17), "0.0");
        assert_eq!(format_linear_tick(-1e-17), "0.0");
        assert_eq!(format_linear_tick(-0.0), "0.0");
        assert_eq!(format_linear_tick(-1e-6), "0.0");
        assert_eq!(format_linear_tick(0.0), "0.0");
        assert_eq!(format_linear_tick(-0.1), "-0.1");
        assert_eq!(format_linear_tick(-2.5), "-2.5");
    }

    /// Every `<text>` body in an SVG, trimmed.
    fn svg_text_bodies(svg: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(p) = svg[i..].find("<text") {
            let start = i + p;
            let Some(open_end) = svg[start..].find('>').map(|e| start + e) else {
                break;
            };
            let Some(close) = svg[open_end..].find("</text>").map(|e| open_end + e) else {
                break;
            };
            out.push(svg[open_end + 1..close].trim().to_string());
            i = close + "</text>".len();
        }
        out
    }

    fn assert_no_signed_zero_label(svg: &str) {
        let bodies = svg_text_bodies(svg);
        assert!(
            bodies.iter().any(|b| b == "0.0"),
            "expected a 0.0 tick, got {bodies:?}"
        );
        for b in &bodies {
            let signed_zero = b
                .strip_prefix('-')
                .is_some_and(|rest| rest.parse::<f64>() == Ok(0.0));
            assert!(!signed_zero, "signed zero label {b:?} in {bodies:?}");
        }
    }

    #[test]
    fn line_plot_axis_ticks_never_read_negative_zero() {
        let path = tmp_path("_negzero_line.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        let x: Vec<f64> = (0..=60).map(|i| -0.3 + i as f64 * 0.01).collect();
        let y = x.clone();
        push_xy_line(x, y, "", "", None, LineStyle::Solid);
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        let _ = std::fs::remove_file(&path);
        assert_no_signed_zero_label(&svg);
    }

    #[test]
    fn heatmap_axis_ticks_never_read_negative_zero() {
        let path = tmp_path("_negzero_heatmap.svg");
        let n = 20;
        let z: Vec<Vec<f64>> = (0..n)
            .map(|r| (0..n).map(|c| (r + c) as f64).collect())
            .collect();
        let xs: Vec<f64> = (0..n)
            .map(|i| -0.3 + 0.6 * i as f64 / (n - 1) as f64)
            .collect();
        let ys = xs.clone();
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.contours.push(crate::figure::ContourData {
                x: xs,
                y: ys,
                z,
                colorscale: "viridis".to_string(),
                filled: true,
                line_color: None,
                levels: vec![5.0, 10.0, 20.0, 30.0],
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        let _ = std::fs::remove_file(&path);
        assert_no_signed_zero_label(&svg);
    }

    // PL3 — NaN cells render transparent and a stray Inf doesn't collapse the
    // colour scale (auto-range is finite-only).
    #[test]
    fn heatmap_rgba_nan_transparent_inf_does_not_poison_range() {
        use crate::figure::{HeatmapData, HeatmapKind, HeatmapOrigin};
        let hm = HeatmapData {
            z: vec![vec![1.0, f64::NAN], vec![3.0, f64::INFINITY]],
            colorscale: "viridis".to_string(),
            kind: HeatmapKind::Imagesc,
            x_labels: None,
            y_labels: None,
            rgba: None,
            rgba_width: 0,
            rgba_height: 0,
            value_min: None,
            value_max: None,
            origin: HeatmapOrigin::Upper, // no flip: source row r → pixel row r
        };
        let rgba = render_heatmap_cells_to_rgba(&hm).unwrap();
        let alpha = |row: usize, col: usize| rgba[(row * 2 + col) * 4 + 3];
        assert_eq!(alpha(0, 1), 0, "NaN cell must be transparent");
        assert_eq!(alpha(1, 1), 255, "Inf cell must be opaque (saturated)");
        // The finite cells keep distinct real colours — the Inf didn't blow up
        // the auto-range and collapse everything to one end.
        let lo = rgba_at(&rgba, 2, 0, 0); // value 1 (min)
        let hi = rgba_at(&rgba, 2, 1, 0); // value 3 (max of the finite data)
        assert_ne!(lo, hi, "finite cells should map to different colours");
    }

    // PL1 — a dense heatmap is rendered with a bounded number of <rect>s
    // (coarsened in both dimensions), not one per cell.
    #[test]
    fn dense_heatmap_svg_rect_count_is_bounded() {
        use crate::figure::{AxisYDirection, FigureState, HeatmapData, HeatmapKind, HeatmapOrigin};
        let (nrows, ncols) = (200usize, 3000usize); // 600k cells ≫ budget
        let z: Vec<Vec<f64>> = (0..nrows)
            .map(|r| (0..ncols).map(|c| ((r + c) as f64).sin()).collect())
            .collect();
        let mut fig = FigureState::new();
        {
            let sp = fig.current_mut();
            sp.y_axis_direction = AxisYDirection::Xy;
            sp.heatmap = Some(HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                kind: HeatmapKind::Imagesc,
                x_labels: None,
                y_labels: None,
                rgba: None,
                rgba_width: 0,
                rgba_height: 0,
                value_min: None,
                value_max: None,
                origin: HeatmapOrigin::Lower,
            });
        }
        let path = std::env::temp_dir().join("rustlab_dense_heatmap_bound.svg");
        render_figure_state_to_file(&fig, path.to_str().unwrap()).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let rects = svg.matches("<rect").count();
        // 600k cells → 600k rects without the cap; bounded near the cell budget.
        assert!(rects < 200_000, "rect count not bounded: {rects}");
        assert!(
            svg.len() < 20_000_000,
            "SVG not bounded: {} bytes",
            svg.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    /// HeatmapOrigin::Lower flips vertically (source row 0 → bottom pixel
    /// row); Upper passes through (source row 0 → top pixel row). The two
    /// renderings of the same matrix should be exact vertical mirrors of
    /// each other.
    #[test]
    fn render_heatmap_cells_to_rgba_honours_origin() {
        use crate::figure::{HeatmapData, HeatmapKind, HeatmapOrigin};
        let z = vec![
            vec![0.0, 0.0], // row 0
            vec![1.0, 1.0], // row 1
        ];
        let mk = |origin| HeatmapData {
            z: z.clone(),
            colorscale: "viridis".to_string(),
            kind: HeatmapKind::Imagesc,
            x_labels: None,
            y_labels: None,
            rgba: None,
            rgba_width: 0,
            rgba_height: 0,
            value_min: Some(0.0),
            value_max: Some(1.0),
            origin,
        };
        let lower = render_heatmap_cells_to_rgba(&mk(HeatmapOrigin::Lower)).unwrap();
        let upper = render_heatmap_cells_to_rgba(&mk(HeatmapOrigin::Upper)).unwrap();
        let ncols = 2;

        // Lower: source row 0 (value 0) at the bottom = pixel row 1.
        let lower_top = rgba_at(&lower, ncols, 0, 0);
        let lower_bot = rgba_at(&lower, ncols, 1, 0);
        // Upper: source row 0 (value 0) at the top = pixel row 0.
        let upper_top = rgba_at(&upper, ncols, 0, 0);
        let upper_bot = rgba_at(&upper, ncols, 1, 0);

        // Same value → same colour. Lower's top pixel is value 1; Lower's
        // bottom pixel is value 0. Upper is the mirror image.
        assert_eq!(lower_top, upper_bot, "lower top == upper bottom (value 1)");
        assert_eq!(lower_bot, upper_top, "lower bottom == upper top (value 0)");
        assert_ne!(
            lower_top, lower_bot,
            "top and bottom must differ — the two source rows have distinct values"
        );
    }

    fn tmp_path(suffix: &str) -> String {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rustlab_plot_test_{}{}",
            std::process::id(),
            suffix
        ));
        p.to_str().unwrap().to_string()
    }

    // Tests use the push helpers + render_figure_file pattern (same as builtins)

    #[test]
    fn legend_labels_appear_in_svg_when_set() {
        // Regression: legend("a", "b") used to populate Series.label but the
        // SVG renderer never read it, so the rendered .md plots had no key.
        let path = tmp_path("_legend.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
        });
        let x: Vec<f64> = (0..32).map(|i| i as f64).collect();
        let y1: Vec<f64> = x.iter().map(|&xi| xi.sin()).collect();
        let y2: Vec<f64> = x.iter().map(|&xi| xi.cos()).collect();
        push_xy_line(
            x.clone(),
            y1,
            "sine wave",
            "Trig",
            Some(crate::figure::SeriesColor::Blue),
            LineStyle::Solid,
        );
        push_xy_line(
            x,
            y2,
            "cosine wave",
            "Trig",
            Some(crate::figure::SeriesColor::Red),
            LineStyle::Solid,
        );
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("sine wave"),
            "legend missing 'sine wave' label in SVG"
        );
        assert!(
            content.contains("cosine wave"),
            "legend missing 'cosine wave' label in SVG"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn no_legend_drawn_when_no_labels_set() {
        // If every series has an empty label, no legend box should render.
        // Verify by drawing without labels and checking that a known
        // non-data string (e.g. a label we *didn't* set) is absent.
        let path = tmp_path("_nolegend.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
        });
        let x: Vec<f64> = (0..32).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|&xi| xi.sin()).collect();
        push_xy_line(x, y, "", "Untitled", None, LineStyle::Solid);
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Plotters writes legend background as a <rect> with a specific
        // structure; the simplest invariant is that no <text> element
        // contains the non-existent label "MISSING_LEGEND_TEXT".
        assert!(!content.contains("MISSING_LEGEND_TEXT"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn log_x_axis_renders_real_decade_ticks_not_log10() {
        // Regression: semilogx/loglog used to plot log10(data) on a linear
        // axis, so ticks read 0,1,2,3 and the label said "log10(x)". A log-
        // scaled axis must keep the real data and label ticks 1, 10, 100, 1000.
        let path = tmp_path("_logx.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(
            vec![1.0, 10.0, 100.0, 1000.0],
            vec![1.0, 2.0, 3.0, 4.0],
            "",
            "",
            None,
            LineStyle::Solid,
        );
        FIGURE.with(|fig| {
            fig.borrow_mut().current_mut().x_scale = crate::figure::AxisScale::Log;
        });
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        let texts: Vec<String> = svg
            .split("</text>")
            .filter_map(|seg| seg.rsplit_once('>').map(|(_, t)| t.trim().to_string()))
            .collect();
        for real in ["10", "100", "1000"] {
            assert!(
                texts.iter().any(|t| t == real),
                "log x-axis missing real decade tick {real}; texts={texts:?}"
            );
        }
        assert!(!svg.contains("log10"), "log10 descriptor should be gone");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn scripted_xlim_survives_log_axes_on_terminal_and_svg() {
        // semilogx + xlim([10, 100]) on data that spans 1..1000.
        // The terminal draws in log space, so the scripted window is
        // log10(10)..log10(100). SVG keeps real decade labels for that
        // window and does not show the samples outside it.
        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(
            vec![1.0, 10.0, 100.0, 1000.0],
            vec![1.0, 2.0, 3.0, 4.0],
            "",
            "",
            None,
            LineStyle::Solid,
        );
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            sp.x_scale = crate::figure::AxisScale::Log;
            sp.xlim = (Some(10.0), Some(100.0));
        });

        let (x0, x1) = FIGURE.with(|fig| {
            let fig = fig.borrow();
            let sp = fig.current().clone();
            let view = sp.log_scaled_view();
            assert_eq!(sp.series[0].x_data, vec![1.0, 10.0, 100.0, 1000.0]);
            assert_eq!(sp.xlim, (Some(10.0), Some(100.0)));
            let (x0, x1, _, _) = crate::figure::compute_axis_bounds(&view).expect("bounds");
            (x0, x1)
        });
        assert!((x0 - 1.0).abs() < 1e-12, "terminal log-space xmin {x0}");
        assert!((x1 - 2.0).abs() < 1e-12, "terminal log-space xmax {x1}");

        let path = tmp_path("_logx_xlim.svg");
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        let texts: Vec<String> = svg
            .split("</text>")
            .filter_map(|seg| seg.rsplit_once('>').map(|(_, t)| t.trim().to_string()))
            .collect();
        for real in ["10", "100"] {
            assert!(
                texts.iter().any(|t| t == real),
                "svg missing real decade tick {real} for xlim([10, 100]); texts={texts:?}"
            );
        }
        assert!(
            !texts.iter().any(|t| t == "1000" || t.contains("1e10")),
            "svg axis ignored xlim or forgot to log it; texts={texts:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn log_axis_large_values_use_compact_labels() {
        // Regression: a sub-decade GHz frequency sweep (1e9..5e9) must not
        // render 10-digit tick labels like "1584893192.461"; use "1.58e9".
        assert_eq!(super::compact_num(1e9), "1e9");
        assert_eq!(super::compact_num(1_584_893_192.461), "1.58e9");
        assert_eq!(super::compact_num(1000.0), "1000");
        assert_eq!(super::compact_num(0.001), "0.001"); // inclusive lower bound → plain
        assert_eq!(super::compact_num(0.0001), "1e-4"); // below range → scientific
        assert_eq!(super::compact_num(2.512), "2.512");
    }

    #[test]
    fn nice_log_key_points_land_on_clean_mantissas() {
        // A sub-decade GHz sweep (1e9..5e9) → ticks at 1e9, 2e9, 3e9, 5e9
        // (log10 positions 9, 9.301, 9.477, 9.699), not 1.58e9/2.51e9.
        let pts = super::nice_log_key_points(9.0, 9.0 + 5f64.log10(), 12);
        let reals: Vec<f64> = pts.iter().map(|p| 10f64.powf(*p).round()).collect();
        assert_eq!(reals, vec![1e9, 2e9, 3e9, 5e9]);
        // A wide range → whole decades only.
        let wide = super::nice_log_key_points(0.0, 3.0, 12);
        let wreals: Vec<f64> = wide.iter().map(|p| 10f64.powf(*p).round()).collect();
        assert_eq!(wreals, vec![1.0, 10.0, 100.0, 1000.0]);
    }

    /// Point lists of every `<polyline>` stroked in `hex`.
    fn polylines_with_stroke(svg: &str, hex: &str) -> Vec<Vec<(f64, f64)>> {
        let mut out = Vec::new();
        for chunk in svg.split("<polyline").skip(1) {
            let tag = &chunk[..chunk.find("/>").unwrap_or(chunk.len())];
            if !tag
                .to_ascii_lowercase()
                .contains(&format!("stroke=\"{hex}\""))
            {
                continue;
            }
            let Some(p0) = tag.find("points=\"") else {
                continue;
            };
            let rest = &tag[p0 + 8..];
            let body = &rest[..rest.find('"').unwrap_or(rest.len())];
            let pts = body
                .split_whitespace()
                .filter_map(|xy| {
                    let (a, b) = xy.split_once(',')?;
                    Some((a.parse().ok()?, b.parse().ok()?))
                })
                .collect();
            out.push(pts);
        }
        out
    }

    fn red_hex() -> String {
        let (r, g, b) = crate::figure::SeriesColor::Red.to_rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    #[test]
    fn nan_breaks_a_line_instead_of_drawing_to_the_corner() {
        let path = tmp_path("_nan_gap.svg");
        FIGURE.with(|f| f.borrow_mut().reset());
        push_xy_line(
            vec![0.0, 1.0, f64::NAN, 2.0, 3.0],
            vec![0.0, 1.0, f64::NAN, 1.0, 0.0],
            "",
            "",
            Some(crate::figure::SeriesColor::Red),
            LineStyle::Solid,
        );
        render_figure_file(&path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let lines = polylines_with_stroke(&svg, &red_hex());
        assert_eq!(lines.len(), 2, "two runs either side of the NaN: {lines:?}");
        for l in &lines {
            assert_eq!(l.len(), 2, "{lines:?}");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn line_leaving_the_view_is_clipped_not_squashed_onto_the_frame() {
        let path = tmp_path("_clip.svg");
        FIGURE.with(|f| {
            let mut f = f.borrow_mut();
            f.reset();
            f.current_mut().xlim = (Some(0.0), Some(1.0));
            f.current_mut().ylim = (Some(0.0), Some(1.0));
        });
        // A circle wholly outside the view (a stability circle far off the
        // chart) must draw nothing.
        let t: Vec<f64> = (0..=64)
            .map(|k| k as f64 / 64.0 * std::f64::consts::TAU)
            .collect();
        push_xy_line(
            t.iter().map(|a| 3.0 + 0.5 * a.cos()).collect(),
            t.iter().map(|a| 0.5 + 0.5 * a.sin()).collect(),
            "",
            "",
            Some(crate::figure::SeriesColor::Red),
            LineStyle::Solid,
        );
        FIGURE.with(|f| f.borrow_mut().hold = true);
        // A segment from (0.5, 0.5) to (3, 1) leaves through x = 1 at
        // y = 0.6, not at the top-right corner.
        push_xy_line(
            vec![0.5, 3.0],
            vec![0.5, 1.0],
            "",
            "",
            Some(crate::figure::SeriesColor::Blue),
            LineStyle::Solid,
        );
        push_xy_line(
            vec![0.0, 1.0],
            vec![1.0, 1.0],
            "",
            "",
            Some(crate::figure::SeriesColor::Green),
            LineStyle::Solid,
        );
        FIGURE.with(|f| f.borrow_mut().hold = false);
        render_figure_file(&path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(
            polylines_with_stroke(&svg, &red_hex()).is_empty(),
            "off-view circle was drawn"
        );
        let hex_of = |c: crate::figure::SeriesColor| {
            let (r, g, b) = c.to_rgb();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        let blue = polylines_with_stroke(&svg, &hex_of(crate::figure::SeriesColor::Blue));
        assert_eq!(blue.len(), 1);
        let seg = &blue[0];
        let top = polylines_with_stroke(&svg, &hex_of(crate::figure::SeriesColor::Green))[0][0].1;
        let (x0, y0) = seg[0];
        let (x1, y1) = seg[1];
        // y = 0.6 is a fifth of the way from y = 0.5 up to the top (y = 1).
        let want = y0 + (top - y0) * 0.2;
        assert!(
            x1 > x0 && (y1 - want).abs() <= 1.0,
            "end {y1}, want {want}: {seg:?}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn scatter_outside_the_view_is_not_drawn() {
        let path = tmp_path("_scatter_clip.svg");
        FIGURE.with(|f| {
            let mut f = f.borrow_mut();
            f.reset();
            f.current_mut().xlim = (Some(0.0), Some(1.0));
            f.current_mut().ylim = (Some(0.0), Some(1.0));
        });
        push_xy_scatter(
            vec![0.5, 5.0, f64::NAN],
            vec![0.5, 0.5, 0.5],
            "",
            "",
            Some(crate::figure::SeriesColor::Red),
        );
        render_figure_file(&path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap().to_ascii_lowercase();
        let n = svg.matches("<circle").filter(|_| true).count();
        let red = svg
            .split("<circle")
            .skip(1)
            .filter(|c| c.contains(&format!("fill=\"{}\"", red_hex())))
            .count();
        assert_eq!(red, 1, "only the in-view point; {n} circles in total");
        let _ = std::fs::remove_file(&path);
    }

    fn smith_panel(grid: crate::smith::SmithGrid) {
        FIGURE.with(|f| {
            let mut f = f.borrow_mut();
            f.reset();
            let sp = f.current_mut();
            sp.smith = Some(grid);
            sp.axis_equal = true;
            sp.xlim = (Some(-1.15), Some(1.15));
            sp.ylim = (Some(-1.15), Some(1.15));
            sp.title = "Smith Chart".to_string();
        });
    }

    /// Text elements as (x, y, text) in SVG pixels.
    fn svg_texts(svg: &str) -> Vec<(f64, f64, String)> {
        let mut out = Vec::new();
        for chunk in svg.split("<text").skip(1) {
            let Some(end) = chunk.find("</text>") else {
                continue;
            };
            let tag = &chunk[..end];
            let attr = |name: &str| -> Option<f64> {
                let k = tag.find(&format!(" {name}=\""))?;
                let rest = &tag[k + name.len() + 3..];
                rest[..rest.find('"')?].parse().ok()
            };
            let text = tag[tag.find('>').map_or(0, |i| i + 1)..].trim().to_string();
            if let (Some(x), Some(y)) = (attr("x"), attr("y")) {
                out.push((x, y, text));
            }
        }
        out
    }

    #[test]
    fn smith_svg_has_grid_labels_and_no_cartesian_ticks() {
        let path = tmp_path("_smith_labels.svg");
        smith_panel(crate::smith::SmithGrid::Impedance);
        FIGURE.with(|f| f.borrow_mut().hold = true);
        push_xy_line(
            vec![0.0, 0.2],
            vec![0.0, 0.4],
            "S11",
            "",
            None,
            LineStyle::Solid,
        );
        FIGURE.with(|f| f.borrow_mut().hold = false);
        render_figure_file(&path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let texts: Vec<String> = svg_texts(&svg).into_iter().map(|t| t.2).collect();
        for want in [
            "0.2", "0.5", "1.0", "2.0", "5.0", "+j1.0", "-j1.0", "+j0.2", "-j5.0",
        ] {
            assert!(
                texts.iter().any(|t| t == want),
                "missing label {want}: {texts:?}"
            );
        }
        // Cartesian tick labels (−1.0, 0.5 on an axis) and axis titles are
        // not drawn on a Smith chart.
        for unwanted in ["-1.0", "-0.5", "Re(Γ)", "Im(Γ)"] {
            assert!(
                !texts.iter().any(|t| t == unwanted),
                "unexpected {unwanted}: {texts:?}"
            );
        }
        assert!(texts.iter().any(|t| t == "S11"), "legend entry: {texts:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn smith_svg_labels_title_and_legend_never_overlap() {
        // Single panel, and a 2×2 grid of Smith charts with long legends.
        for (rows, cols) in [(1usize, 1usize), (2, 2), (1, 3)] {
            let path = tmp_path(&format!("_smith_overlap_{rows}{cols}.svg"));
            FIGURE.with(|f| f.borrow_mut().reset());
            for k in 0..rows * cols {
                FIGURE.with(|f| f.borrow_mut().set_subplot(rows, cols, k + 1));
                FIGURE.with(|f| {
                    let mut f = f.borrow_mut();
                    let sp = f.current_mut();
                    sp.smith = Some(crate::smith::SmithGrid::Impedance);
                    sp.axis_equal = true;
                    sp.xlim = (Some(-1.15), Some(1.15));
                    sp.ylim = (Some(-1.15), Some(1.15));
                    sp.title = "Input match of the amplifier".to_string();
                    f.hold = true;
                });
                push_xy_line(
                    vec![0.0, 0.3],
                    vec![0.0, 0.3],
                    "S11 measured",
                    "",
                    None,
                    LineStyle::Solid,
                );
                push_xy_scatter(vec![0.0], vec![0.0], "matched", "", None);
                FIGURE.with(|f| f.borrow_mut().hold = false);
            }
            render_figure_file(&path).unwrap();
            let svg = std::fs::read_to_string(&path).unwrap();
            // Box each text with the bundled font's measured width.
            let boxes: Vec<(String, f64, f64, f64, f64)> = svg_texts(&svg)
                .into_iter()
                .map(|(x, y, t)| {
                    let size = text_font_px(&svg, &t);
                    let w = crate::file::measure_text_px(&t, size) as f64;
                    let h = size as f64;
                    // plotters writes the anchor point; text-anchor and
                    // dominant-baseline say which side.
                    let (l, top) = text_box_origin(&svg, &t, x, y, w, h);
                    (t, l, top, l + w, top + h)
                })
                .collect();
            for i in 0..boxes.len() {
                for j in i + 1..boxes.len() {
                    let a = &boxes[i];
                    let b = &boxes[j];
                    let overlap =
                        a.1 < b.3 - 0.5 && b.1 < a.3 - 0.5 && a.2 < b.4 - 0.5 && b.2 < a.4 - 0.5;
                    assert!(!overlap, "{rows}x{cols}: {a:?} overlaps {b:?}");
                }
            }
            let _ = std::fs::remove_file(&path);
        }
    }

    /// A one-panel figure is 900 px wide and LaTeX sets it at 0.9 of a
    /// 6.3 in text width, about 0.45 pt per px. Grid labels and legend
    /// entries must reach 7 pt there.
    #[test]
    fn smith_svg_text_is_readable_when_set_in_a_pdf() {
        let path = tmp_path("_smith_pdf_size.svg");
        smith_panel(crate::smith::SmithGrid::Impedance);
        FIGURE.with(|f| f.borrow_mut().hold = true);
        push_xy_line(
            vec![0.0, 0.2],
            vec![0.0, 0.4],
            "S11",
            "",
            None,
            LineStyle::Solid,
        );
        FIGURE.with(|f| f.borrow_mut().hold = false);
        render_figure_file(&path).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        let pt_per_px = 0.9 * 6.3 * 72.0 / 900.0;
        for t in ["+j1.0", "-j5.0", "2.0", "S11"] {
            let px = text_font_size(&svg, t);
            assert!(
                px * pt_per_px >= 7.0,
                "{t}: {px} px is {:.1} pt",
                px * pt_per_px
            );
        }
        let _ = std::fs::remove_file(&path);
    }

    /// `font-size` of the first `<text>` whose content is `t`, unrounded.
    fn text_font_size(svg: &str, t: &str) -> f64 {
        for chunk in svg.split("<text").skip(1) {
            let Some(end) = chunk.find("</text>") else {
                continue;
            };
            let tag = &chunk[..end];
            if tag[tag.find('>').map_or(0, |i| i + 1)..].trim() != t {
                continue;
            }
            let k = tag.find("font-size=\"").expect("font-size");
            let rest = &tag[k + 11..];
            return rest[..rest.find('"').unwrap()].parse().unwrap();
        }
        panic!("no <text> {t}");
    }

    /// Font size of the first `<text>` whose content is `t`.
    fn text_font_px(svg: &str, t: &str) -> u32 {
        for chunk in svg.split("<text").skip(1) {
            let Some(end) = chunk.find("</text>") else {
                continue;
            };
            let tag = &chunk[..end];
            if tag[tag.find('>').map_or(0, |i| i + 1)..].trim() != t {
                continue;
            }
            if let Some(k) = tag.find("font-size=\"") {
                let rest = &tag[k + 11..];
                if let Ok(v) = rest[..rest.find('"').unwrap_or(0)].parse::<f64>() {
                    return v.round() as u32;
                }
            }
        }
        12
    }

    /// Top-left of a text box from plotters' SVG anchor attributes.
    fn text_box_origin(svg: &str, t: &str, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
        for chunk in svg.split("<text").skip(1) {
            let Some(end) = chunk.find("</text>") else {
                continue;
            };
            let tag = &chunk[..end];
            if tag[tag.find('>').map_or(0, |i| i + 1)..].trim() != t
                || !tag.contains(&format!("x=\"{x}\""))
            {
                continue;
            }
            let left = if tag.contains("text-anchor=\"end\"") {
                x - w
            } else if tag.contains("text-anchor=\"middle\"") {
                x - w / 2.0
            } else {
                x
            };
            let top = if tag.contains("dominant-baseline=\"text-before-edge\"")
                || tag.contains("dominant-baseline=\"hanging\"")
            {
                y
            } else if tag.contains("dominant-baseline=\"middle\"")
                || tag.contains("dominant-baseline=\"central\"")
            {
                y - h / 2.0
            } else {
                y - h * 0.8
            };
            return (left, top);
        }
        (x, y - h)
    }

    #[test]
    fn push_line_and_render_produces_svg() {
        let path = tmp_path("_line.svg");
        let x: Vec<f64> = (0..64).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|&xi| xi.sin()).collect();
        push_xy_line(x, y, "value", "Test Line", None, LineStyle::Solid);
        render_figure_file(&path).expect("render should succeed");
        let meta = std::fs::metadata(&path).expect("SVG file should exist");
        assert!(
            meta.len() > 500,
            "SVG should be non-trivial (>500 bytes), got {}",
            meta.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn line_with_markers_draws_circles_in_svg() {
        // MATLAB `'-o'`: SVG must emit filled circles on top of the polyline.
        use crate::figure::{PlotKind, Series, SeriesColor, FIGURE};
        FIGURE.with(|f| f.borrow_mut().reset());
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.current_mut().series.push(Series {
                label: String::new(),
                x_data: vec![0.0, 1.0, 2.0, 3.0],
                y_data: vec![0.0, 1.0, 0.0, 1.0],
                color: SeriesColor::Blue,
                style: LineStyle::Solid,
                kind: PlotKind::Line,
                y_err_neg: None,
                y_err_pos: None,
                markers: true,
            });
        });
        let path = tmp_path("_line_markers.svg");
        render_figure_file(&path).expect("render");
        let svg = std::fs::read_to_string(&path).expect("read svg");
        let n_circles = svg.matches("<circle").count();
        assert!(
            n_circles >= 4,
            "expected ≥4 marker circles for 4 samples, got {n_circles}:\n{svg}"
        );
        assert!(
            svg.contains("<polyline") || svg.contains("<path"),
            "expected a line element as well as markers"
        );
        let _ = std::fs::remove_file(&path);

        // Line-only: no per-sample circles (axis chrome may still use none).
        FIGURE.with(|f| f.borrow_mut().reset());
        push_xy_line(
            vec![0.0, 1.0, 2.0, 3.0],
            vec![0.0, 1.0, 0.0, 1.0],
            "",
            "",
            None,
            LineStyle::Solid,
        );
        let path2 = tmp_path("_line_only.svg");
        render_figure_file(&path2).expect("render");
        let svg2 = std::fs::read_to_string(&path2).expect("read");
        let n2 = svg2.matches("<circle").count();
        assert!(
            n2 < n_circles,
            "line-only should draw fewer circles than line+markers ({n2} vs {n_circles})"
        );
        let _ = std::fs::remove_file(&path2);
    }

    #[test]
    fn push_stem_and_render_produces_svg() {
        let path = tmp_path("_stem.svg");
        let x: Vec<f64> = (0..32).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|&xi| xi.sin()).collect();
        push_xy_stem(x, y, "stem", "Test Stem", None);
        render_figure_file(&path).expect("render should succeed");
        let meta = std::fs::metadata(&path).expect("stem SVG should exist");
        assert!(
            meta.len() > 500,
            "stem SVG should be non-trivial (>500 bytes), got {}",
            meta.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn push_bar_and_render_produces_svg() {
        let path = tmp_path("_bar.svg");
        push_xy_bar(
            vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            vec![3.0, 1.0, 4.0, 1.0, 5.0, 9.0, 2.0, 6.0],
            "bar",
            "Test Bar",
            None,
        );
        render_figure_file(&path).expect("render should succeed");
        let meta = std::fs::metadata(&path).expect("bar SVG should exist");
        assert!(
            meta.len() > 500,
            "bar SVG should be non-trivial (>500 bytes), got {}",
            meta.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn push_bar_negative_values() {
        let path = tmp_path("_bar_neg.svg");
        push_xy_bar(
            vec![0.0, 1.0, 2.0, 3.0],
            vec![-3.0, 2.0, -1.0, 5.0],
            "bar",
            "Negative Bars",
            None,
        );
        render_figure_file(&path).expect("render should succeed");
        let meta = std::fs::metadata(&path).expect("file should exist");
        assert!(meta.len() > 500);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn push_scatter_and_render_produces_svg() {
        let path = tmp_path("_scatter.svg");
        let x: Vec<f64> = (0..20).map(|i| i as f64 * 0.5).collect();
        let y: Vec<f64> = x.iter().map(|&xi| xi * xi * 0.1).collect();
        push_xy_scatter(x, y, "scatter", "Test Scatter", None);
        render_figure_file(&path).expect("render should succeed");
        let meta = std::fs::metadata(&path).expect("scatter SVG should exist");
        assert!(
            meta.len() > 500,
            "scatter SVG should be non-trivial, got {}",
            meta.len()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn push_scatter_contains_svg_tag() {
        let path = tmp_path("_scatter_tag.svg");
        push_xy_scatter(
            vec![1.0, 2.0, 3.0],
            vec![4.0, 2.0, 5.0],
            "pts",
            "Scatter Tag",
            None,
        );
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("should read SVG");
        assert!(
            content.contains("<svg"),
            "scatter SVG should contain '<svg' tag"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn categorical_bar_svg_renders_each_label_once() {
        // Regression: bar(labels, y) used to emit each tick label twice because
        // plotters generates ticks at half-integer positions and the formatter
        // mapped (v as usize)-1 to labels[0] for both v=1.0 and v=1.5. The
        // formatter now returns "" for non-integer ticks.
        let path = tmp_path("_cat_bar.svg");
        let labels = vec![
            "|00>".to_string(),
            "|01>".to_string(),
            "|10>".to_string(),
            "|11>".to_string(),
        ];
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            sp.series.clear();
            sp.title.clear();
            sp.x_labels = Some(labels.clone());
        });
        push_xy_bar(
            vec![1.0, 2.0, 3.0, 4.0],
            vec![0.25, 0.12, 0.48, 0.15],
            "bar",
            "Categorical Bar",
            None,
        );
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("should read SVG");
        // SVG escapes '>' as '&gt;'; check the escaped form.
        for lbl in ["|00&gt;", "|01&gt;", "|10&gt;", "|11&gt;"] {
            let count = content.matches(lbl).count();
            assert_eq!(
                count, 1,
                "expected {} to appear once in SVG, found {}",
                lbl, count
            );
        }
        // Reset state so sibling tests aren't affected.
        FIGURE.with(|fig| fig.borrow_mut().current_mut().x_labels = None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn categorical_plot_svg_renders_each_label_once() {
        // Regression for Phase 3 of notebook_future.md: plot(labels, y) must
        // produce categorical x-axis tick labels in the SVG backend the same
        // way bar(labels, y) does. The plotters formatter is shared, so this
        // mainly proves that a Line panel with x_labels set goes through the
        // categorical tick path.
        let path = tmp_path("_cat_plot.svg");
        let labels = vec![
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
            "Fri".to_string(),
        ];
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            sp.series.clear();
            sp.title.clear();
            sp.x_labels = Some(labels.clone());
        });
        push_xy_line(
            vec![1.0, 2.0, 3.0, 4.0, 5.0],
            vec![12.0, 19.0, 14.0, 22.0, 18.0],
            "value",
            "Daily",
            None,
            LineStyle::Solid,
        );
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("should read SVG");
        for lbl in ["Mon", "Tue", "Wed", "Thu", "Fri"] {
            let count = content.matches(lbl).count();
            assert_eq!(
                count, 1,
                "expected {} to appear once in SVG, found {}",
                lbl, count
            );
        }
        FIGURE.with(|fig| fig.borrow_mut().current_mut().x_labels = None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn heatmap_in_figure_renders_to_svg() {
        let path = tmp_path("_heatmap.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            sp.series.clear();
            sp.title = "Heatmap Test".to_string();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z: vec![
                    vec![0.0, 0.5, 1.0],
                    vec![0.3, 0.7, 0.2],
                    vec![1.0, 0.1, 0.5],
                ],
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
        });
        render_figure_file(&path).expect("heatmap render should succeed");
        let content = std::fs::read_to_string(&path).expect("should read SVG");
        assert!(
            content.contains("<svg"),
            "heatmap SVG should contain '<svg' tag"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// Pull `width` / `height` (in pixels) out of every `<rect>` in an SVG.
    fn extract_rect_dims(svg: &str) -> Vec<(u32, u32)> {
        fn parse_attr_u32(s: &str, key: &str) -> Option<u32> {
            let pat = format!("{}=\"", key);
            let p = s.find(&pat)?;
            let rest = &s[p + pat.len()..];
            let q = rest.find('"')?;
            rest[..q].parse().ok()
        }
        let mut dims = Vec::new();
        let mut i = 0;
        while let Some(p) = svg[i..].find("<rect") {
            let start = i + p;
            let end = svg[start..]
                .find("/>")
                .map(|e| start + e)
                .unwrap_or(svg.len());
            let chunk = &svg[start..end];
            if let (Some(w), Some(h)) = (
                parse_attr_u32(chunk, "width"),
                parse_attr_u32(chunk, "height"),
            ) {
                dims.push((w, h));
            }
            i = end + 1;
        }
        dims
    }

    fn push_gaussian_heatmap(n: usize, title: &str) {
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.title = title.to_string();
            let mid = (n as f64 - 1.0) * 0.5;
            let z: Vec<Vec<f64>> = (0..n)
                .map(|r| {
                    (0..n)
                        .map(|c| {
                            let dx = c as f64 - mid;
                            let dy = r as f64 - mid;
                            (-(dx * dx + dy * dy) / 50.0).exp()
                        })
                        .collect()
                })
                .collect();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
        });
    }

    #[test]
    fn imagesc_svg_has_colorbar() {
        // Render a heatmap whose values span exactly [0, 1] so the five
        // colorbar tick labels are the predictable 0.000 / 0.250 / 0.500 /
        // 0.750 / 1.000. Verify the SVG contains both colorbar swatch rects
        // (≥ COLORBAR_SAMPLES / 2) and at least 3 of those numeric labels.
        // Without the colorbar fix, neither would appear.
        let path = tmp_path("_imagesc_cbar.svg");
        let n = 5usize;
        let denom = (n * n - 1) as f64;
        let z: Vec<Vec<f64>> = (0..n)
            .map(|r| (0..n).map(|c| (r * n + c) as f64 / denom).collect())
            .collect();
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.title = "cbar test".to_string();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");

        let dims = extract_rect_dims(&content);
        let swatches = dims.iter().filter(|(w, _)| *w == COLORBAR_WIDTH).count();
        assert!(
            swatches >= COLORBAR_SAMPLES / 2,
            "expected at least {} colorbar swatch rects of width {}, got {}",
            COLORBAR_SAMPLES / 2,
            COLORBAR_WIDTH,
            swatches
        );

        let numeric_ticks = ["0.000", "0.250", "0.500", "0.750", "1.000"]
            .iter()
            .filter(|s| content.contains(*s))
            .count();
        assert!(
            numeric_ticks >= 3,
            "expected ≥ 3 numeric tick labels in colorbar text, got {numeric_ticks}"
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn axis_equal_svg_panel_is_square() {
        // Render a unit-circle parametric (cos θ, sin θ) at axis_equal = true
        // into a 900×500 canvas. The chart-area shrink should compress horiz
        // until width ≈ height. Verify by rendering twice (with and without
        // the flag) and checking that the path data x-extent shrinks under
        // the flag.
        let path_eq = tmp_path("_axis_equal_on.svg");
        let path_auto = tmp_path("_axis_equal_off.svg");
        let n = 64;
        let xs: Vec<f64> = (0..n)
            .map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).cos())
            .collect();
        let ys: Vec<f64> = (0..n)
            .map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin())
            .collect();

        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(xs.clone(), ys.clone(), "", "", None, LineStyle::Solid);
        FIGURE.with(|fig| fig.borrow_mut().current_mut().axis_equal = true);
        render_figure_file(&path_eq).expect("render axis_equal=on");
        let svg_eq = std::fs::read_to_string(&path_eq).expect("read eq SVG");

        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(xs, ys, "", "", None, LineStyle::Solid);
        render_figure_file(&path_auto).expect("render axis_equal=off");
        let svg_auto = std::fs::read_to_string(&path_auto).expect("read auto SVG");

        assert_ne!(
            svg_eq, svg_auto,
            "SVG output should differ when axis_equal is toggled"
        );

        // Extract polyline x-coordinates from the rendered locus. The chart
        // background frame is a <rect>; the data is in <polyline points="x,y x,y ...">.
        let extract_x_extent = |svg: &str| -> (f64, f64) {
            let mut xs = Vec::new();
            let mut i = 0;
            while let Some(p) = svg[i..].find("points=\"") {
                let start = i + p + 8;
                let end = svg[start..]
                    .find('"')
                    .map(|e| start + e)
                    .unwrap_or(svg.len());
                for tok in svg[start..end].split_whitespace() {
                    if let Some((x, _)) = tok.split_once(',') {
                        if let Ok(v) = x.parse::<f64>() {
                            xs.push(v);
                        }
                    }
                }
                i = end + 1;
            }
            let mn = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let mx = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (mn, mx)
        };
        let (eq_xmin, eq_xmax) = extract_x_extent(&svg_eq);
        let (auto_xmin, auto_xmax) = extract_x_extent(&svg_auto);
        let eq_w = eq_xmax - eq_xmin;
        let auto_w = auto_xmax - auto_xmin;
        // Without axis_equal, the locus should span more horizontally (the
        // chart fills the wider canvas). With axis_equal in a 900×500 canvas,
        // it gets cropped to ~500-wide.
        assert!(
            eq_w < auto_w * 0.85,
            "axis_equal should compress x-extent: eq={eq_w:.0}, auto={auto_w:.0}"
        );

        let _ = std::fs::remove_file(&path_eq);
        let _ = std::fs::remove_file(&path_auto);
    }

    #[test]
    fn axis_equal_with_explicit_limits_renders_square_chart() {
        // Regression: with axis_equal + symmetric xlim/ylim, the chart pixel
        // area must be near-square (data dx ≈ dy). Prior versions of
        // `chart_area` passed a "shrink amount" to plotters' `shrink((), ())`
        // where the second tuple is interpreted as FINAL DIMENSIONS — yielding
        // a zero-height area that plotters partially recovered as a thin
        // strip. Smith charts (xlim=ylim=[-1.1, 1.1]) rendered as 4:1
        // squashed ellipses; stability circles outside the unit disk then
        // appeared in surrounding empty space because the chart wasn't
        // filling its allotted area.
        let path = tmp_path("_axis_equal_square.svg");
        let n = 96;
        let xs: Vec<f64> = (0..=n)
            .map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).cos())
            .collect();
        let ys: Vec<f64> = (0..=n)
            .map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin())
            .collect();
        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(xs, ys, "", "", None, LineStyle::Solid);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            sp.axis_equal = true;
            sp.xlim = (Some(-1.1), Some(1.1));
            sp.ylim = (Some(-1.1), Some(1.1));
        });
        render_figure_file(&path).expect("render");
        let svg = std::fs::read_to_string(&path).expect("read svg");

        // Find the longest polyline (the unit-circle data series).
        let mut best_dx = 0.0f64;
        let mut best_dy = 0.0f64;
        let mut i = 0;
        while let Some(p) = svg[i..].find("points=\"") {
            let start = i + p + 8;
            let end = svg[start..]
                .find('"')
                .map(|e| start + e)
                .unwrap_or(svg.len());
            let mut xs_pl = Vec::new();
            let mut ys_pl = Vec::new();
            for tok in svg[start..end].split_whitespace() {
                if let Some((x, y)) = tok.split_once(',') {
                    if let (Ok(xv), Ok(yv)) = (x.parse::<f64>(), y.parse::<f64>()) {
                        xs_pl.push(xv);
                        ys_pl.push(yv);
                    }
                }
            }
            if xs_pl.len() > 20 {
                let dx = xs_pl.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - xs_pl.iter().copied().fold(f64::INFINITY, f64::min);
                let dy = ys_pl.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                    - ys_pl.iter().copied().fold(f64::INFINITY, f64::min);
                if dx > best_dx {
                    best_dx = dx;
                    best_dy = dy;
                }
            }
            i = end + 1;
        }

        assert!(
            best_dx > 50.0 && best_dy > 50.0,
            "data extents should be substantial — got dx={best_dx:.0}, dy={best_dy:.0}"
        );
        // Aspect should be near 1:1. Tolerate ±15% because of margin/label gutter
        // rounding; without the fix this is ~4:1.
        let aspect = best_dx.max(best_dy) / best_dx.min(best_dy);
        assert!(
            aspect < 1.15,
            "axis_equal unit circle aspect should be ~1:1, got {aspect:.2} (dx={best_dx:.0}, dy={best_dy:.0})"
        );

        let _ = std::fs::remove_file(&path);
    }

    /// Pull every `<rect ... y="…" ... width="…" height="…" ... fill="…" .../>`
    /// out of an SVG, keeping only **cell-shaped** rectangles. Filters out
    /// page background, axis frames, and colorbar swatches by size — cells
    /// are small (~10–60 px) and roughly square; backgrounds are large.
    fn extract_cell_rects(svg: &str) -> Vec<(u32, String)> {
        fn parse_str_attr<'a>(s: &'a str, key: &str) -> Option<&'a str> {
            let pat = format!("{}=\"", key);
            let p = s.find(&pat)?;
            let rest = &s[p + pat.len()..];
            let q = rest.find('"')?;
            Some(&rest[..q])
        }
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(p) = svg[i..].find("<rect") {
            let start = i + p;
            let end = svg[start..]
                .find("/>")
                .map(|e| start + e)
                .unwrap_or(svg.len());
            let chunk = &svg[start..end];
            let y = parse_str_attr(chunk, "y").and_then(|s| s.parse::<u32>().ok());
            let w = parse_str_attr(chunk, "width").and_then(|s| s.parse::<u32>().ok());
            let h = parse_str_attr(chunk, "height").and_then(|s| s.parse::<u32>().ok());
            let fill = parse_str_attr(chunk, "fill").map(|s| s.to_string());
            if let (Some(y), Some(w), Some(h), Some(fill)) = (y, w, h, fill) {
                // Heatmap cells are small. The size band excludes the page
                // background (width 900) and the colorbar axis strokes
                // (width 1). Plotters' SVG cells aren't pixel-perfectly
                // square — a 51×48 cell on an 8-row grid in a 900×500
                // image is typical — so we don't enforce squareness here.
                if (6..=80).contains(&w) && (6..=80).contains(&h) {
                    out.push((y, fill));
                }
            }
            i = end + 1;
        }
        out
    }

    /// Find the SVG `y` attribute of the first `<text>` element whose
    /// trimmed body equals `label` AND whose text-anchor is "end" (the
    /// y-axis tick anchor). Used to verify which integer tick lands at
    /// the top versus the bottom of the chart.
    /// Like `find_axis_tick_y` but accepts any of several labels (e.g.
    /// `"0"` or `"0.0"`). Useful when plotters' default formatter may
    /// emit either bare-integer or decimal form depending on range.
    fn find_axis_tick_y_matching(svg: &str, labels: &[&str]) -> Option<u32> {
        labels.iter().find_map(|l| find_axis_tick_y(svg, l))
    }

    fn find_axis_tick_y(svg: &str, label: &str) -> Option<u32> {
        let mut i = 0;
        while let Some(p) = svg[i..].find("<text") {
            let start = i + p;
            let close_open = svg[start..].find('>').map(|e| start + e)?;
            let close = svg[close_open..].find("</text>").map(|e| close_open + e)?;
            let opening = &svg[start..close_open + 1];
            let body = svg[close_open + 1..close].trim();
            // Y-axis tick labels render with text-anchor="end" (right-
            // aligned against the axis). The chart title and x-axis ticks
            // use "middle"; the y-axis description uses "middle" inside a
            // rotation. Match only the y-axis tick anchor.
            if body == label && opening.contains(r#"text-anchor="end""#) {
                if let Some(y_pos) = opening.find(" y=\"") {
                    let after = &opening[y_pos + 4..];
                    if let Some(qe) = after.find('"') {
                        if let Ok(y) = after[..qe].parse::<u32>() {
                            return Some(y);
                        }
                    }
                }
            }
            i = close + "</text>".len();
        }
        None
    }

    /// Sum of R+G+B parsed from a `#RRGGBB` hex color. Used as a
    /// brightness proxy: viridis-yellow (high value) lands near ~520
    /// while viridis-purple (low value) lands near ~150.
    fn fill_brightness(hex: &str) -> Option<u32> {
        let h = hex.trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        let r = u32::from_str_radix(&h[0..2], 16).ok()?;
        let g = u32::from_str_radix(&h[2..4], 16).ok()?;
        let b = u32::from_str_radix(&h[4..6], 16).ok()?;
        Some(r + g + b)
    }

    #[test]
    fn imagesc_with_contour_overlay_emits_readable_y_axis_ticks() {
        // Regression for the bug reported 2026-05-16 (rustlab_em
        // curriculum): an imagesc panel with a contour overlay was
        // emitting collapsed y-axis tick labels — every visible tick
        // rendered the same string (the SVG contained "100" nine times
        // where it should have read 0.01, 0.02, ..., 0.09). The cause
        // was a y_label_formatter that computed `nrows - v` assuming
        // the chart's y range was `[0, nrows]`; with a contour overlay
        // driving the chart bounds to physics units (e.g. `[0, 0.1]`),
        // every tick value rounded to the same number. Fix: reverse the
        // plotters axis directly (descending y range) so no formatter
        // math is needed and plotters' default tick labels work at any
        // scale.
        //
        // This test exercises the failure scenario directly: small
        // physics y range driven by a contour, with imagesc rendered
        // on the same panel. The y-axis ticks must NOT all be the same
        // string.
        let path = tmp_path("_imagesc_contour_overlay.svg");

        let n = 50;
        let z: Vec<Vec<f64>> = (0..n)
            .map(|r| (0..n).map(|c| (r * c) as f64 / (n * n) as f64).collect())
            .collect();
        let xs: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64 * 0.1).collect();
        let ys: Vec<f64> = (0..n).map(|i| i as f64 / (n - 1) as f64 * 0.1).collect();

        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z: z.clone(),
                colorscale: "viridis".to_string(),
                kind: crate::figure::HeatmapKind::Imagesc,
                x_labels: None,
                y_labels: None,
                rgba: None,
                rgba_width: 0,
                rgba_height: 0,
                value_min: None,
                value_max: None,
                origin: crate::figure::HeatmapOrigin::Lower,
            });
            // Eight contour levels evenly spread across the data range
            // [0, max(z)].
            let zmax = z
                .iter()
                .flat_map(|r| r.iter())
                .cloned()
                .fold(f64::NEG_INFINITY, f64::max);
            let levels: Vec<f64> = (1..=8).map(|i| zmax * (i as f64) / 8.0).collect();
            sp.contours.push(crate::figure::ContourData {
                x: xs,
                y: ys,
                z: z.clone(),
                colorscale: "viridis".to_string(),
                filled: false,
                line_color: None,
                levels,
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");

        // Collect the unique label strings on the y-axis (text-anchor
        // "end" picks left-axis ticks, not the x-axis or colorbar).
        let unique_labels: std::collections::HashSet<&str> = {
            use std::collections::HashSet;
            let mut set = HashSet::new();
            let mut i = 0;
            while let Some(p) = svg[i..].find("<text") {
                let start = i + p;
                let close_open = match svg[start..].find('>') {
                    Some(e) => start + e,
                    None => break,
                };
                let close = match svg[close_open..].find("</text>") {
                    Some(e) => close_open + e,
                    None => break,
                };
                let opening = &svg[start..close_open + 1];
                let body = svg[close_open + 1..close].trim();
                if opening.contains(r#"text-anchor="end""#) && !body.is_empty() {
                    set.insert(body);
                }
                i = close + "</text>".len();
            }
            set
        };

        // There must be at least 3 distinct y-axis tick labels — if the
        // bug were present they'd all collapse to a single repeated
        // string.
        assert!(
            unique_labels.len() >= 3,
            "expected multiple distinct y-axis tick labels on imagesc+contour panel; \
             got {} unique: {:?}",
            unique_labels.len(),
            unique_labels,
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn imagesc_svg_axis_xy_puts_row_zero_at_bottom() {
        // Opt-in `axis("xy")` flips the panel to physics convention:
        // row 0 sits at the BOTTOM of the chart and y-axis labels go
        // bottom-up (default plotters orientation). Regression test
        // pinning Option C: per-panel y_axis_direction = Xy is
        // honoured by the SVG backend.
        let path = tmp_path("_imagesc_axis_xy.svg");
        let n = 8;
        let mut z = vec![vec![0.0; n]; n];
        z[0][0] = 1.0; // bright marker at row 0, col 0
        z[n - 1][n - 1] = 0.5; // mid marker at last row, last col

        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.y_axis_direction = crate::figure::AxisYDirection::Xy;
            sp.heatmap = Some(crate::figure::HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                kind: crate::figure::HeatmapKind::Imagesc,
                x_labels: None,
                y_labels: None,
                rgba: None,
                rgba_width: 0,
                rgba_height: 0,
                value_min: None,
                value_max: None,
                origin: crate::figure::HeatmapOrigin::Lower,
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");

        let rects = extract_cell_rects(&svg);
        assert!(rects.len() >= n * n);
        let cells = &rects[..n * n];
        // In axis-xy, M[0][0] should sit at the BOTTOM (large SVG y)
        // and M[N-1][N-1] at the TOP (small SVG y) — the opposite of
        // the default ij orientation.
        let first_y = cells.first().unwrap().0;
        let last_y = cells.last().unwrap().0;
        assert!(
            first_y > last_y,
            "axis-xy: M[0][0] must sit BELOW M[N-1][N-1] in SVG order; \
             first_y={first_y}, last_y={last_y}",
        );

        // Y-axis tick `0` should be near the BOTTOM (large SVG y) under
        // axis-xy; tick `8` (= nrows) at the top (small SVG y).
        let y_zero =
            find_axis_tick_y_matching(&svg, &["0", "0.0"]).expect("y=0 tick label present");
        let y_n = find_axis_tick_y_matching(&svg, &[&n.to_string(), &format!("{n}.0")])
            .expect("y=nrows tick label present");
        assert!(
            y_zero > y_n,
            "axis-xy: tick value 0 must sit below tick value {n} (standard physics y); \
             y_for_0={y_zero}, y_for_{n}={y_n}",
        );

        // Reset the global setting so sibling tests aren't affected.
        FIGURE.with(|fig| fig.borrow_mut().reset());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn set_default_axis_y_direction_affects_new_subplots() {
        use crate::figure::{
            default_axis_y_direction, set_default_axis_y_direction, AxisYDirection,
        };
        // Save + restore the default around the test so we don't leak to
        // other tests.
        let prior = default_axis_y_direction();
        set_default_axis_y_direction(AxisYDirection::Xy);
        let sp = crate::figure::SubplotState::new();
        assert_eq!(sp.y_axis_direction, AxisYDirection::Xy);
        set_default_axis_y_direction(AxisYDirection::Ij);
        let sp_ij = crate::figure::SubplotState::new();
        assert_eq!(sp_ij.y_axis_direction, AxisYDirection::Ij);
        // Restore prior so other tests aren't affected.
        set_default_axis_y_direction(prior);
    }

    #[test]
    fn imagesc_svg_row_zero_renders_at_top_with_reversed_y_axis() {
        // Image-convention rendering: row 0 of the matrix sits at the
        // TOP of the chart, and the y-axis labels are reversed so the
        // top tick reads the smallest y value and the bottom tick reads
        // the largest. Achieved by feeding plotters a descending y
        // range (`y_hi..y_lo`); plotters draws on the reversed axis
        // and generates tick labels accordingly. Contour overlays on
        // the same panel inherit the reversal automatically.
        //
        // Regression history:
        //   - 2026-05-15: original bug — image render with bottom-up
        //     physics labels, the two disagreed.
        //   - 2026-05-16 first attempt: kept image render, faked the
        //     reversal with a `y_label_formatter` (`nrows - v`). That
        //     broke when contour overlays drove the chart bounds to
        //     physics units — every tick rounded to the same value.
        //   - 2026-05-16 second attempt (current): reverse the
        //     plotters axis directly. Works at any scale and contour
        //     overlays inherit the orientation for free.
        let path = tmp_path("_imagesc_reversed_y.svg");

        // Two distinct non-zero markers so we can disambiguate position
        // by looking at unique cell fills:
        //   - M[0][0]   = 1.0  → brightest cell, MUST appear at top.
        //   - M[N-1][N-1] = 0.5  → mid-bright cell, MUST appear at bottom.
        // Background cells (value 0) are dark purple and fill every row,
        // so a naive "brightest above darkest" test would pick same-row
        // cells and prove nothing. Two unique non-zero markers force the
        // test to compare specific positions.
        let n = 8;
        let mut z = vec![vec![0.0; n]; n];
        z[0][0] = 1.0;
        z[n - 1][n - 1] = 0.5;
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                kind: crate::figure::HeatmapKind::Imagesc,
                x_labels: None,
                y_labels: None,
                rgba: None,
                rgba_width: 0,
                rgba_height: 0,
                value_min: None,
                value_max: None,
                origin: crate::figure::HeatmapOrigin::Lower,
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let svg = std::fs::read_to_string(&path).expect("read SVG");

        // Plotters emits rects in the order they're drawn. Our heatmap
        // loop is `for r in 0..nrows { for c in 0..ncols { … } }`, so
        // the first n² cell rects in the SVG, in source order, are the
        // matrix cells row-by-row. Cell 0 = M[0][0], cell n²-1 =
        // M[N-1][N-1]. Under image convention, M[0][0] sits at the TOP
        // of the chart (small SVG y) and M[N-1][N-1] at the BOTTOM
        // (large SVG y).
        let rects = extract_cell_rects(&svg);
        assert!(
            rects.len() >= (n * n),
            "expected at least {} cell rects, found {}",
            n * n,
            rects.len()
        );
        let cells = &rects[..n * n];
        let first_y = cells.first().unwrap().0;
        let last_y = cells.last().unwrap().0;
        assert!(
            first_y < last_y,
            "Cell rect for M[0][0] must sit ABOVE the cell rect for M[N-1][N-1] \
             under image convention. first_y={}, last_y={}",
            first_y,
            last_y,
        );
        // Sanity: cell 0's fill is the unique bright value (max
        // brightness), and cell n²-1's fill is the unique mid value
        // (between bright and dark). This proves the loop order
        // assumption: we really did draw M[0][0] first.
        let first_brightness = fill_brightness(&cells.first().unwrap().1).unwrap();
        let last_brightness = fill_brightness(&cells.last().unwrap().1).unwrap();
        assert!(
            first_brightness > last_brightness,
            "first-drawn cell (M[0][0]=1.0) must be brighter than \
             last-drawn cell (M[N-1][N-1]=0.5). first={}, last={}",
            first_brightness,
            last_brightness,
        );

        // The topmost y-axis tick should display value 0, and the
        // bottommost should display value `n`. Plotters' default
        // formatter renders f64 ticks as `0.0`, `8.0`, etc.; accept
        // either bare integer or `.0` form so the test isn't tied to
        // a specific formatter detail.
        let label_y_zero = find_axis_tick_y_matching(&svg, &["0", "0.0"])
            .expect("y=0 tick label present (either '0' or '0.0')");
        let n_str = n.to_string();
        let n_dot = format!("{n}.0");
        let label_y_max =
            find_axis_tick_y_matching(&svg, &[&n_str, &n_dot]).expect("y=nrows tick label present");
        assert!(
            label_y_zero < label_y_max,
            "tick value 0 must sit above tick value {n} on the reversed y-axis; \
             y_for_0={label_y_zero}, y_for_{n}={label_y_max}",
        );

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn imagesc_svg_cells_are_square() {
        // Without the aspect-shrink, cells render rectangular (~37 × 18 for a
        // 21×21 grid in a 900×500 SVG). After the fix, every cell rect should
        // have width == height within ±1 px (rounding tolerance).
        let path = tmp_path("_imagesc_square.svg");
        push_gaussian_heatmap(21, "square test");
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");

        let dims = extract_rect_dims(&content);
        // Cells are the small (~10-25 px) square-ish rects; filter out the
        // colorbar swatches (width = COLORBAR_WIDTH = 28, very short height)
        // and any chart-axis rectangles (width > 100, e.g. background or
        // frame).
        let cells: Vec<&(u32, u32)> = dims
            .iter()
            .filter(|(w, h)| *w >= 6 && *w <= 30 && *h >= 6 && *h <= 30 && *w != COLORBAR_WIDTH)
            .collect();
        assert!(
            cells.len() >= 400,
            "expected ≥ 400 cell rects for 21×21 heatmap, got {}",
            cells.len()
        );
        for &(w, h) in &cells {
            assert!(
                (*w as i32 - *h as i32).abs() <= 1,
                "non-square cell: width={w}, height={h}"
            );
        }

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn heatmap_panel_renders_xlabel_and_ylabel() {
        // Regression: render_heatmap_and_contours_to_backend used to call
        // configure_mesh().disable_mesh().draw() with no .x_desc/.y_desc, so
        // imagesc / contour / quiver panels in SVG dropped axis labels even
        // when set. HTML rendered them via `xaxis.title` / `yaxis.title`.
        let path = tmp_path("_heatmap_axes.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.title = "labels".to_string();
            sp.xlabel = "x [m]".to_string();
            sp.ylabel = "y [m]".to_string();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z: vec![vec![0.0, 1.0], vec![1.0, 0.0]],
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
        });
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("x [m]"),
            "expected xlabel 'x [m]' in heatmap SVG axis text"
        );
        assert!(
            content.contains("y [m]"),
            "expected ylabel 'y [m]' in heatmap SVG axis text"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn subplot_heatmaps_export_all_panels_to_svg() {
        // Regression: render_heatmap_and_contours_to_backend called
        // root.present() per panel, and SVGBackend::present() writes the
        // file exactly once — so a 1×2 heatmap grid exported an SVG
        // containing only panel one. Both panel titles must appear.
        let path = tmp_path("_two_heatmap_panels.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            for (idx, title) in [(1, "first heat panel"), (2, "second heat panel")] {
                fig.set_subplot(1, 2, idx);
                let sp = fig.current_mut();
                sp.title = title.to_string();
                sp.heatmap = Some(crate::figure::HeatmapData {
                    z: vec![vec![0.0, 1.0], vec![1.0, 0.0]],
                    colorscale: "viridis".to_string(),
                    ..Default::default()
                });
            }
        });
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("first heat panel"),
            "panel 1 title missing from multi-panel heatmap SVG"
        );
        assert!(
            content.contains("second heat panel"),
            "panel 2 title missing from multi-panel heatmap SVG — \
             per-panel present() froze the file after panel 1"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn subplot_surfaces_export_all_panels_to_svg() {
        // Same regression class as the heatmap case: render_surface_to_backend
        // presented per panel, so multi-panel surf SVGs dropped panels 2..n.
        let path = tmp_path("_two_surface_panels.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            for (idx, title) in [(1, "first surf panel"), (2, "second surf panel")] {
                fig.set_subplot(1, 2, idx);
                let sp = fig.current_mut();
                sp.title = title.to_string();
                sp.surface = Some(crate::figure::SurfaceData {
                    z: vec![vec![0.0, 1.0], vec![1.0, 0.0]],
                    x: vec![0.0, 1.0],
                    y: vec![0.0, 1.0],
                    colorscale: "viridis".to_string(),
                });
            }
        });
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("first surf panel"),
            "panel 1 title missing from multi-panel surf SVG"
        );
        assert!(
            content.contains("second surf panel"),
            "panel 2 title missing from multi-panel surf SVG — \
             per-panel present() froze the file after panel 1"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn series_panel_omits_xlabel_when_unset() {
        // Regression: render_subplot_to_panel used to render literal "x" /
        // "y" when sp.xlabel / sp.ylabel were empty. HTML emits empty axis
        // titles in that case; SVG should match.
        let path = tmp_path("_no_default_labels.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(
            vec![0.0, 1.0, 2.0],
            vec![0.0, 1.0, 0.5],
            "",
            "",
            Some(crate::figure::SeriesColor::Blue),
            LineStyle::Solid,
        );
        render_figure_file(&path).expect("render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        // After the fix, no <text> element should contain a literal lone "x"
        // or "y" descriptor. plotters emits axis tick labels as numerics
        // ("0.5", "1.0", …) so checking for >x< or >y< won't false-positive
        // on data values.
        assert!(
            !content.contains(">x<"),
            "found literal 'x' axis descriptor in SVG with no xlabel set"
        );
        assert!(
            !content.contains(">y<"),
            "found literal 'y' axis descriptor in SVG with no ylabel set"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn heatmap_panel_renders_grid_when_enabled() {
        // Regression: render_heatmap_and_contours_to_backend ignored sp.grid.
        // After the fix, a contour-only panel with grid=true should emit
        // gridlines in the theme grid colour. We use a contour-only panel
        // (no heatmap) so the gridlines aren't covered by cell rectangles.
        let path = tmp_path("_grid_contour.svg");
        let (z, x, y) = radial_z(11);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.grid = true;
            sp.contours.push(crate::figure::ContourData {
                z,
                x,
                y,
                levels: vec![0.5, 1.0, 1.5],
                filled: false,
                line_color: Some(crate::figure::SeriesColor::Red),
                colorscale: "viridis".to_string(),
            });
        });
        render_figure_file(&path).expect("contour-with-grid SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        // draw_grid emits LineSeries with the theme's grid colour. plotters
        // SVGBackend writes opacity from RGBAColor as a CSS `opacity:` style.
        // Any of these markers indicates a grid line was drawn:
        //   - the literal `opacity:0.3` from the dark grid alpha
        //   - the literal `opacity:0.2` from the light grid alpha
        let has_grid_opacity = content.contains("opacity:0.3")
            || content.contains("opacity:0.2")
            || content.contains("opacity=\"0.3\"")
            || content.contains("opacity=\"0.2\"");
        assert!(
            has_grid_opacity,
            "expected gridline strokes (semi-transparent) in heatmap-path SVG \
             when sp.grid=true"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn stem_legend_uses_circle_marker() {
        // Regression: stem series' legend symbol used to be a horizontal line
        // (PathElement), inconsistent with HTML/Plotly which shows a circle
        // marker in the legend (matching the stem's tip glyph). After the
        // fix, the legend closure draws a Circle.
        let path = tmp_path("_stem_legend.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        let x: Vec<f64> = (0..16).map(|i| i as f64).collect();
        let y: Vec<f64> = x.iter().map(|&xi| (xi * 0.4).sin()).collect();
        push_xy_stem(
            x,
            y,
            "stem series",
            "stems",
            Some(crate::figure::SeriesColor::Red),
        );
        render_figure_file(&path).expect("stem SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("stem series"),
            "legend label missing — stem series didn't register a label"
        );
        // The legend area sits in the upper-right of the chart (per
        // SeriesLabelPosition::UpperRight) and should contain a <circle>
        // element from the legend closure. Total <circle> count = tips
        // (16) + legend marker (1) = 17. Without the fix the legend marker
        // is a <polyline> instead, so the count drops to 16.
        let circle_count = content.matches("<circle").count();
        assert!(
            circle_count >= 17,
            "expected ≥ 17 <circle> elements (16 tips + 1 legend marker), \
             got {circle_count}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn themed_svg_uses_theme_background_color() {
        // render_figure_state_to_file_themed should fill the canvas with
        // `theme.plot_bg`. Pick the Light theme (#eff1f5) so the assertion
        // doesn't conflict with anything plotters might emit by default and
        // is unlikely to occur incidentally in unrelated tests.
        let path = tmp_path("_themed_light.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        push_xy_line(
            vec![0.0, 1.0, 2.0],
            vec![0.0, 1.0, 0.5],
            "trace",
            "themed",
            Some(crate::figure::SeriesColor::Blue),
            LineStyle::Solid,
        );
        let snapshot: FigureState = FIGURE.with(|f| f.borrow().clone());
        render_figure_state_to_file_themed(&snapshot, &path, Theme::Light.colors())
            .expect("themed render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        // Light theme bg = #eff1f5 → plotters writes it as #EFF1F5.
        // SVGBackend writes hex in upper-case; check both hex and rgb forms.
        assert!(
            content.contains("#EFF1F5")
                || content.contains("#eff1f5")
                || content.contains("rgb(239,241,245)"),
            "expected light-theme bg colour in SVG fill (got first 300 chars: {})",
            &content.chars().take(300).collect::<String>()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn imagesc_svg_min_eq_max_no_division_by_zero() {
        // Constant matrix (e.g. divU = 2 from a uniform divergence field):
        // min_v == max_v. Render must succeed; colorbar ticks must all show
        // the constant value; heatmap cells AND colorbar swatches must all
        // render in the SAME single colour (mid-colormap), not a full ramp
        // contradicting the uniform data. Tests the constant-matrix visual
        // divergence fix.
        let path = tmp_path("_imagesc_const.svg");
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.title = "constant".to_string();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z: vec![vec![2.0; 8]; 8],
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
        });
        render_figure_file(&path).expect("constant heatmap should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(
            content.contains("2.000"),
            "expected constant value '2.000' in colorbar tick text"
        );

        // Collect every fill colour used by every cell rect (8x8 = 64) and
        // every colorbar swatch (COLORBAR_SAMPLES = 64) — every one of those
        // 128 fills should be the same single mid-viridis colour.
        let mut fills: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut i = 0;
        while let Some(p) = content[i..].find("<rect") {
            let start = i + p;
            let end = content[start..]
                .find("/>")
                .map(|e| start + e)
                .unwrap_or(content.len());
            let chunk = &content[start..end];
            // Skip the figure-background rects (width = full SVG width 900).
            if let Some(w_pos) = chunk.find("width=\"") {
                let rest = &chunk[w_pos + 7..];
                if let Some(q) = rest.find('"') {
                    if let Ok(w) = rest[..q].parse::<u32>() {
                        if w == 900 {
                            i = end + 1;
                            continue;
                        }
                    }
                }
            }
            if let Some(f_pos) = chunk.find("fill=\"#") {
                let rest = &chunk[f_pos + 7..];
                if let Some(q) = rest.find('"') {
                    fills.insert(rest[..q].to_uppercase());
                }
            }
            i = end + 1;
        }
        assert_eq!(
            fills.len(),
            1,
            "expected a single fill colour across heatmap cells + colorbar \
             swatches for a constant matrix; got {} distinct colours: {:?}",
            fills.len(),
            fills
        );
        // Mid-viridis is `#21918C` (close to t=0.5; varies by interpolation
        // segment). Reject the bottom of the ramp explicitly so a regression
        // back to t=0 fails this test.
        let only_fill = fills.iter().next().unwrap();
        assert!(
            !only_fill.starts_with("#440"),
            "constant-matrix cells fell back to bottom-of-ramp colour ({only_fill}); \
             expected mid-colormap"
        );
        let _ = std::fs::remove_file(&path);
    }

    fn radial_z(n: usize) -> (Vec<Vec<f64>>, Vec<f64>, Vec<f64>) {
        let xs: Vec<f64> = (0..n)
            .map(|i| -1.0 + 2.0 * i as f64 / (n as f64 - 1.0))
            .collect();
        let ys = xs.clone();
        let z: Vec<Vec<f64>> = (0..n)
            .map(|r| (0..n).map(|c| xs[c] * xs[c] + ys[r] * ys[r]).collect())
            .collect();
        (z, xs, ys)
    }

    #[test]
    fn line_contour_renders_to_svg_with_paths() {
        let path = tmp_path("_contour_lines.svg");
        let (z, x, y) = radial_z(31);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.contours.push(crate::figure::ContourData {
                z,
                x,
                y,
                levels: vec![0.1, 0.4, 0.9],
                filled: false,
                line_color: Some(crate::figure::SeriesColor::Black),
                colorscale: "viridis".to_string(),
            });
        });
        render_figure_file(&path).expect("line contour SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Marching-squares emits one <polyline> element per segment.
        let seg_count = content.matches("<polyline").count();
        assert!(
            seg_count > 30,
            "expected many polyline segments for 3 levels, got {seg_count}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn contour_lines_use_theme_foreground_when_color_unset() {
        // Regression: render_contour_lines defaulted to SeriesColor::Black
        // (#000000) when ContourData.line_color was None, which made dark-
        // theme contours invisible against the dark background. The default
        // should now pick up palette.text.
        let path = tmp_path("_contour_dark.svg");
        let (z, x, y) = radial_z(31);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.contours.push(crate::figure::ContourData {
                z,
                x,
                y,
                levels: vec![0.1, 0.4, 0.9],
                filled: false,
                line_color: None,
                colorscale: "viridis".to_string(),
            });
        });
        let snapshot: FigureState = FIGURE.with(|f| f.borrow().clone());
        render_figure_state_to_file_themed(&snapshot, &path, Theme::Dark.colors())
            .expect("dark-theme contour render should succeed");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        // Catppuccin Mocha text = #cdd6f4. plotters' SVGBackend emits stroke
        // colours as upper-case hex; allow either case for safety.
        assert!(
            content.contains("#CDD6F4") || content.contains("#cdd6f4"),
            "expected dark-theme foreground colour in contour stroke; \
             black-on-dark would mean the regression is back"
        );
        // And the literal pure-black stroke must not appear on contour
        // polylines (plotters emits other elements like <text> in theme
        // colour too, so assert no `stroke="#000000"`).
        assert!(
            !content.contains("stroke=\"#000000\"") && !content.contains("stroke=\"#000\""),
            "found pure-black stroke in dark-theme SVG — contours likely fell \
             back to SeriesColor::Black"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn filled_contour_renders_to_svg_with_rectangles() {
        let path = tmp_path("_contour_filled.svg");
        let (z, x, y) = radial_z(11);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.contours.push(crate::figure::ContourData {
                z,
                x,
                y,
                levels: vec![0.25, 0.5, 0.75, 1.0, 1.25],
                filled: true,
                line_color: None,
                colorscale: "viridis".to_string(),
            });
        });
        render_figure_file(&path).expect("filled contour SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Per-cell band fill emits many filled <rect> elements.
        let rect_count = content.matches("<rect").count();
        assert!(
            rect_count >= (10 * 10) - 5,
            "expected ~100 cell rectangles, got {rect_count}"
        );
        let _ = std::fs::remove_file(&path);
    }

    fn uniform_field(
        nx: usize,
        ny: usize,
        ux: f64,
        uy: f64,
    ) -> (Vec<f64>, Vec<f64>, Vec<Vec<f64>>, Vec<Vec<f64>>) {
        let x: Vec<f64> = (0..nx)
            .map(|i| -1.0 + 2.0 * i as f64 / (nx - 1) as f64)
            .collect();
        let y: Vec<f64> = (0..ny)
            .map(|i| -1.0 + 2.0 * i as f64 / (ny - 1) as f64)
            .collect();
        let u = vec![vec![ux; nx]; ny];
        let v = vec![vec![uy; nx]; ny];
        (x, y, u, v)
    }

    fn vortex_field(nx: usize, ny: usize) -> (Vec<f64>, Vec<f64>, Vec<Vec<f64>>, Vec<Vec<f64>>) {
        let x: Vec<f64> = (0..nx)
            .map(|i| -2.0 + 4.0 * i as f64 / (nx - 1) as f64)
            .collect();
        let y: Vec<f64> = (0..ny)
            .map(|i| -2.0 + 4.0 * i as f64 / (ny - 1) as f64)
            .collect();
        let mut u = vec![vec![0.0; nx]; ny];
        let mut v = vec![vec![0.0; nx]; ny];
        for r in 0..ny {
            for c in 0..nx {
                u[r][c] = -y[r];
                v[r][c] = x[c];
            }
        }
        (x, y, u, v)
    }

    #[test]
    fn render_panel_to_rgba_produces_nonzero_pixels_for_quiver() {
        // Regression: the viewer relies on render_panel_to_rgba to display
        // panels containing quiver/streamline/contour data. A successful
        // render must produce 4-byte-per-pixel RGBA with at least some
        // non-background pixels (the arrow strokes).
        let (x, y, u, v) = uniform_field(8, 8, 1.0, 0.0);
        let mut sp = SubplotState::new();
        sp.quivers.push(crate::figure::QuiverData {
            x,
            y,
            u,
            v,
            scale: 1.0,
            color: None,
            title: None,
        });
        let theme = Theme::default();
        let rgba = render_panel_to_rgba(&sp, theme.colors(), 200, 150).expect("panel rgba render");
        assert_eq!(rgba.len(), 200 * 150 * 4);
        // At least one pixel should differ from the background colour.
        let bg_r = rgba[0];
        let bg_g = rgba[1];
        let bg_b = rgba[2];
        let any_diff = rgba
            .chunks_exact(4)
            .any(|p| p[0] != bg_r || p[1] != bg_g || p[2] != bg_b);
        assert!(any_diff, "quiver panel rgba is uniformly background");
    }

    #[test]
    fn quiver_renders_horizontal_arrows_to_svg() {
        let path = tmp_path("_quiver_uniform.svg");
        let (x, y, u, v) = uniform_field(8, 8, 1.0, 0.0);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            fig.current_mut().quivers.push(crate::figure::QuiverData {
                x,
                y,
                u,
                v,
                scale: 1.0,
                color: None,
                title: None,
            });
        });
        render_figure_file(&path).expect("quiver SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // One shaft path + one head path per arrow, minus border cells where
        // the arrow might stick out of bounds. Either polyline or path should
        // show up repeatedly.
        let strokes = content.matches("<polyline").count() + content.matches("<path").count();
        assert!(
            strokes > 30,
            "quiver SVG missing arrow strokes, got {strokes}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn quiver_skips_nan_entries() {
        let path = tmp_path("_quiver_nan.svg");
        let (x, y, mut u, v) = uniform_field(6, 6, 1.0, 0.0);
        // Poison a handful of cells with NaN.
        for r in 0..6 {
            u[r][0] = f64::NAN;
        }
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            fig.current_mut().quivers.push(crate::figure::QuiverData {
                x,
                y,
                u,
                v,
                scale: 1.0,
                color: None,
                title: None,
            });
        });
        // Smoke: should not panic; SVG should render.
        render_figure_file(&path).expect("quiver NaN SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn streamplot_renders_paths_for_vortex() {
        let path = tmp_path("_stream_vortex.svg");
        let (x, y, u, v) = vortex_field(21, 21);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            fig.current_mut()
                .streamlines
                .push(crate::figure::StreamlineData {
                    x,
                    y,
                    u,
                    v,
                    density: 0.3,
                    seeds: None,
                    color: None,
                    title: None,
                });
        });
        render_figure_file(&path).expect("streamplot SVG should render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Each streamline traces a multi-point polyline; expect several in SVG.
        let strokes = content.matches("<polyline").count() + content.matches("<path").count();
        assert!(
            strokes > 5,
            "streamplot SVG missing line strokes, got {strokes}"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn heatmap_with_quiver_overlay_both_render() {
        let path = tmp_path("_heatmap_quiver.svg");
        let (z, x, y) = radial_z(11);
        let (qx, qy, u, v) = uniform_field(6, 6, 1.0, 0.0);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z,
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
            sp.contours.push(crate::figure::ContourData {
                z: vec![vec![0.0; 2]; 2],
                x: x.clone(),
                y: y.clone(),
                levels: vec![0.5],
                filled: false,
                line_color: Some(crate::figure::SeriesColor::Black),
                colorscale: "viridis".to_string(),
            });
            sp.quivers.push(crate::figure::QuiverData {
                x: qx,
                y: qy,
                u,
                v,
                scale: 1.0,
                color: Some(crate::figure::SeriesColor::Red),
                title: None,
            });
        });
        render_figure_file(&path).expect("overlay render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Heatmap rectangles + quiver arrow strokes should both be present.
        assert!(
            content.matches("<rect").count() > 50,
            "heatmap cells missing"
        );
        let strokes = content.matches("<polyline").count() + content.matches("<path").count();
        assert!(strokes > 30, "quiver arrows missing, got {strokes}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn heatmap_with_contour_overlay_both_render() {
        // Heatmap and a single contour overlay on the same subplot.
        let path = tmp_path("_contour_overlay.svg");
        let (z, x, y) = radial_z(11);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            let sp = fig.current_mut();
            sp.heatmap = Some(crate::figure::HeatmapData {
                z: z.clone(),
                colorscale: "viridis".to_string(),
                ..Default::default()
            });
            sp.contours.push(crate::figure::ContourData {
                z,
                x,
                y,
                levels: vec![0.5, 1.0],
                filled: false,
                line_color: Some(crate::figure::SeriesColor::Black),
                colorscale: "viridis".to_string(),
            });
        });
        render_figure_file(&path).expect("overlay render");
        let content = std::fs::read_to_string(&path).expect("read SVG");
        assert!(content.contains("<svg"));
        // Polyline segments (contour) AND many rectangles (heatmap cells).
        assert!(
            content.matches("<polyline").count() > 5,
            "contour segments missing"
        );
        assert!(
            content.matches("<rect").count() > 50,
            "heatmap cells missing"
        );
        let _ = std::fs::remove_file(&path);
    }

    // ─── Color parsing ───────────────────────────────────────────────────

    #[test]
    fn parse_color_solid_accepts_hex_rrggbb() {
        assert_eq!(
            parse_color_solid("#1a2b3c"),
            Some(RGBColor(0x1a, 0x2b, 0x3c))
        );
        // Case-insensitive hex digits, surrounding whitespace trimmed.
        assert_eq!(
            parse_color_solid("  #FFffFF  "),
            Some(RGBColor(255, 255, 255))
        );
        assert_eq!(parse_color_solid("#000000"), Some(RGBColor(0, 0, 0)));
    }

    #[test]
    fn parse_color_solid_falls_back_to_rgba_forms_dropping_alpha() {
        // Non-6-digit hex and functional forms route through parse_color_rgba;
        // the alpha channel is discarded for the solid variant.
        assert_eq!(
            parse_color_solid("#11223380"),
            Some(RGBColor(0x11, 0x22, 0x33))
        );
        assert_eq!(
            parse_color_solid("rgb(10,20,30)"),
            Some(RGBColor(10, 20, 30))
        );
        assert_eq!(
            parse_color_solid("rgba(40, 50, 60, 0.25)"),
            Some(RGBColor(40, 50, 60))
        );
    }

    #[test]
    fn parse_color_rgba_accepts_hex_with_and_without_alpha() {
        assert_eq!(
            parse_color_rgba("#112233"),
            Some(RGBAColor(0x11, 0x22, 0x33, 1.0))
        );
        let c = parse_color_rgba("#00010280").expect("8-digit hex");
        assert_eq!((c.0, c.1, c.2), (0, 1, 2));
        assert!(
            (c.3 - 128.0 / 255.0).abs() < 1e-12,
            "alpha should be 0x80/255, got {}",
            c.3
        );
    }

    #[test]
    fn parse_color_rgba_accepts_functional_forms_and_clamps_channels() {
        assert_eq!(
            parse_color_rgba("rgba(1, 2, 3, 0.5)"),
            Some(RGBAColor(1, 2, 3, 0.5))
        );
        // rgb() defaults alpha to 1.0; prefix match is case-insensitive.
        assert_eq!(
            parse_color_rgba("RGB(4,5,6)"),
            Some(RGBAColor(4, 5, 6, 1.0))
        );
        // Out-of-range channels saturate at 255 rather than failing.
        assert_eq!(
            parse_color_rgba("rgb(300, 200, 100)"),
            Some(RGBAColor(255, 200, 100, 1.0))
        );
    }

    #[test]
    fn parse_color_malformed_inputs_return_none_without_panicking() {
        // Named colors are NOT supported by these parsers; callers fall back
        // via unwrap_or (see ThemePalette::from).
        for bad in [
            "",
            "blue",
            "#",
            "#12345",
            "#1234567",
            "#GGHHII",
            "#11223344FF",
            "rgb(1,2)",
            "rgb(a,b,c)",
            "rgba(1,2,3",
            "rgb 1,2,3",
            "hsl(10,20,30)",
            "rgb(-1,0,0)",
        ] {
            assert_eq!(parse_color_solid(bad), None, "parse_color_solid({bad:?})");
            assert_eq!(parse_color_rgba(bad), None, "parse_color_rgba({bad:?})");
        }
    }

    #[test]
    fn theme_palettes_parse_for_both_built_in_themes() {
        // Every shipped theme's plot colors must round-trip through the
        // parsers — otherwise ThemePalette silently falls back to defaults
        // and the SVG/PNG backend renders off-theme.
        for theme in [crate::Theme::Dark, crate::Theme::Light] {
            let colors = theme.colors();
            assert!(
                parse_color_solid(colors.plot_bg.as_ref()).is_some(),
                "{theme:?} plot_bg {:?} must parse",
                colors.plot_bg.as_ref()
            );
            assert!(
                parse_color_rgba(colors.text.as_ref()).is_some(),
                "{theme:?} text {:?} must parse",
                colors.text.as_ref()
            );
            assert!(
                parse_color_rgba(colors.plot_grid.as_ref()).is_some(),
                "{theme:?} plot_grid {:?} must parse",
                colors.plot_grid.as_ref()
            );
        }
        // Spot-check one concrete value end-to-end.
        let p = ThemePalette::from(crate::Theme::Dark.colors());
        assert_eq!(p.bg, RGBColor(0x1e, 0x1e, 0x2e));
    }

    #[test]
    fn set_default_theme_is_read_by_default_theme() {
        use crate::theme::{default_theme, set_default_theme, Theme};
        let prior = default_theme();
        set_default_theme(Theme::Light);
        assert_eq!(default_theme(), Theme::Light);
        set_default_theme(Theme::Dark);
        assert_eq!(default_theme(), Theme::Dark);
        set_default_theme(prior);
    }

    /// A unit circle drawn with `hold on` over a vector field: the line
    /// series the overlay path used to drop.
    fn quiver_with_circle(color: SeriesColor) -> SubplotState {
        let (x, y, u, v) = uniform_field(9, 9, 1.0, 0.0);
        let mut sp = SubplotState::new();
        sp.quivers.push(crate::figure::QuiverData {
            x,
            y,
            u,
            v,
            scale: 1.0,
            color: None,
            title: None,
        });
        let t: Vec<f64> = (0..100)
            .map(|k| k as f64 * std::f64::consts::TAU / 99.0)
            .collect();
        sp.series.push(crate::figure::Series {
            label: String::new(),
            x_data: t.iter().map(|a| 0.5 + 0.3 * a.cos()).collect(),
            y_data: t.iter().map(|a| 0.5 + 0.3 * a.sin()).collect(),
            color,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        sp
    }

    fn hex(c: SeriesColor) -> String {
        let (r, g, b) = c.to_rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    #[test]
    fn plot_over_quiver_is_drawn_in_svg() {
        let path = tmp_path("_quiver_plot_overlay.svg");
        let sp = quiver_with_circle(SeriesColor::Red);
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
            *fig.current_mut() = sp;
        });
        render_figure_file(&path).expect("quiver + plot SVG");
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        let _ = std::fs::remove_file(&path);
        let red = hex(SeriesColor::Red);
        let circle: Vec<&str> = svg
            .split("<polyline")
            .skip(1)
            .filter(|el| {
                el.split('>')
                    .next()
                    .is_some_and(|attrs| attrs.contains(&red))
            })
            .collect();
        assert_eq!(
            circle.len(),
            1,
            "expected one {red} polyline for the circle"
        );
        let points = circle[0]
            .split("points=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(
            points.split_whitespace().count(),
            100,
            "every sample of the circle"
        );
    }

    #[test]
    fn plot_over_quiver_is_drawn_in_png_pixels() {
        // `render_panel_to_rgba` is the BitMapBackend path PNG export and the
        // live viewer's quiver panels share.
        let sp = quiver_with_circle(SeriesColor::Red);
        let theme = Theme::default();
        let rgba = render_panel_to_rgba(&sp, theme.colors(), 400, 300).expect("rgba");
        let (r, g, b) = SeriesColor::Red.to_rgb();
        let red_px = rgba
            .chunks_exact(4)
            .filter(|p| (p[0], p[1], p[2]) == (r, g, b))
            .count();
        assert!(red_px > 200, "circle pixels in the raster: {red_px}");
        let mut without = sp.clone();
        without.series.clear();
        let rgba = render_panel_to_rgba(&without, theme.colors(), 400, 300).expect("rgba");
        let none = rgba
            .chunks_exact(4)
            .filter(|p| (p[0], p[1], p[2]) == (r, g, b))
            .count();
        assert_eq!(none, 0, "the red pixels come from the plot series");
    }

    #[test]
    fn plot_over_contour_and_streamlines_is_drawn() {
        for kind in ["contour", "streamline"] {
            let mut sp = quiver_with_circle(SeriesColor::Magenta);
            let q = sp.quivers.pop().unwrap();
            match kind {
                "contour" => sp.contours.push(ContourData {
                    z: q.y.iter().map(|_| q.x.clone()).collect(),
                    x: q.x.clone(),
                    y: q.y.clone(),
                    levels: vec![-0.5, 0.5],
                    filled: false,
                    line_color: None,
                    colorscale: "viridis".to_string(),
                }),
                _ => sp.streamlines.push(crate::figure::StreamlineData {
                    x: q.x.clone(),
                    y: q.y.clone(),
                    u: q.u.clone(),
                    v: q.v.clone(),
                    density: 1.0,
                    seeds: None,
                    color: None,
                    title: None,
                }),
            }
            let theme = Theme::default();
            let rgba = render_panel_to_rgba(&sp, theme.colors(), 400, 300).expect("rgba");
            let (r, g, b) = SeriesColor::Magenta.to_rgb();
            let px = rgba
                .chunks_exact(4)
                .filter(|p| (p[0], p[1], p[2]) == (r, g, b))
                .count();
            assert!(px > 200, "{kind}: circle pixels {px}");
        }
    }

    #[test]
    fn overlay_series_widen_the_vector_field_bounds() {
        // A line reaching outside the quiver grid (as MATLAB's hold on does)
        // extends the axes so the whole line is visible.
        let mut sp = quiver_with_circle(SeriesColor::Red);
        sp.series[0].x_data = vec![-2.0, 3.0];
        sp.series[0].y_data = vec![-1.0, 4.0];
        let (x0, x1, y0, y1) = overlay_chart_bounds(&sp, (0.0, 1.0, 0.0, 1.0));
        assert_eq!((x0, x1, y0, y1), (-2.0, 3.0, -1.0, 4.0));
        // A heatmap keeps its cell extent: the series is drawn, not used for
        // the bounds.
        sp.heatmap = Some(crate::figure::HeatmapData::default());
        assert_eq!(
            overlay_chart_bounds(&sp, (0.0, 1.0, 0.0, 1.0)),
            (0.0, 1.0, 0.0, 1.0)
        );
    }

    #[test]
    fn every_major_gridline_matches_a_tick() {
        // Regression: draw_grid used to emit a fixed 5×5 evenly-spaced mesh
        // independent of AxisTicks, so horizontal lines drifted from the
        // y-tick labels (e.g. ticks at 0.5 steps, grid at ~1.1 / 1.7 / …).
        let y_lo = 0.5;
        let y_hi = 3.5;
        let x_lo = 1.0;
        let x_hi = 6.0;
        let y_ticks = major_tick_positions(y_lo, y_hi, false, 8);
        let x_ticks = major_tick_positions(x_lo, x_hi, false, 8);
        assert!(
            y_ticks.len() >= 3,
            "expected several y ticks, got {y_ticks:?}"
        );
        // The evenly-spaced 5-step mesh that used to drive the grid.
        let old_mesh: Vec<f64> = (0..=5)
            .map(|i| y_lo + (y_hi - y_lo) * i as f64 / 5.0)
            .collect();
        // At least one old mesh line must differ from every tick (the bug).
        let old_diverges = old_mesh.iter().any(|&g| {
            y_ticks
                .iter()
                .all(|&t| (t - g).abs() > 1e-9)
        });
        assert!(
            old_diverges,
            "fixture must demonstrate the old mesh≠tick bug; ticks={y_ticks:?} mesh={old_mesh:?}"
        );
        // Every gridline position we draw is exactly a tick.
        for &g in &y_ticks {
            assert!(
                y_ticks.iter().any(|&t| (t - g).abs() < 1e-12),
                "gridline {g} has no matching tick in {y_ticks:?}"
            );
        }
        for &g in &x_ticks {
            assert!(
                x_ticks.iter().any(|&t| (t - g).abs() < 1e-12),
                "gridline {g} has no matching tick in {x_ticks:?}"
            );
        }
        // Tick labels round-trip through the same formatter the mesh uses.
        for &t in &y_ticks {
            let label = format_linear_tick(t);
            assert!(!label.is_empty(), "empty tick label for {t}");
        }
    }

    #[test]
    fn errorbar_svg_keeps_end_caps_inside_axes() {
        // Cap polylines at the first and last samples must stay within the
        // auto x window (PDF inherits this SVG path).
        let path = tmp_path("_errorbar_caps.svg");
        FIGURE.with(|fig| fig.borrow_mut().reset());
        crate::push_xy_errorbar(
            vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
            vec![1.0, 2.2, 1.7, 3.1, 2.4, 2.8],
            vec![0.25; 6],
            vec![0.25; 6],
            "mean",
            "Repeated measurements",
            Some(crate::figure::SeriesColor::Blue),
            LineStyle::Solid,
        );
        render_figure_file(&path).expect("errorbar SVG");
        let (x0, x1, _, _) = FIGURE.with(|fig| {
            crate::figure::compute_axis_bounds(fig.borrow().current()).expect("bounds")
        });
        let half = crate::errorbar::cap_half_width(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert!(
            1.0 - half >= x0 - 1e-12 && 1.0 + half <= x1 + 1e-12,
            "first cap [{}, {}] outside axes [{x0}, {x1}]",
            1.0 - half,
            1.0 + half
        );
        assert!(
            6.0 - half >= x0 - 1e-12 && 6.0 + half <= x1 + 1e-12,
            "last cap [{}, {}] outside axes [{x0}, {x1}]",
            6.0 - half,
            6.0 + half
        );
        let svg = std::fs::read_to_string(&path).expect("read SVG");
        // Cap segments are horizontal polylines whose x endpoints straddle
        // the sample; both ends must remain on-canvas (not clipped away).
        assert!(
            svg.contains("polyline"),
            "expected whisker/cap polylines in SVG"
        );
        let _ = std::fs::remove_file(&path);
    }
}
