//! Export the current `FIGURE` state to an HTML file using Plotly.js.
//!
//! The page references a sibling `assets/plotly.min.js` (the vendored
//! bundle, written once per output directory) so it opens from `file://`
//! with no network. The script is not inlined: the bundle is about 4.4 MB.

use std::cell::RefCell;
use std::fmt::Write as _;

use crate::error::PlotError;
use crate::figure::{AxisScale, FigureState, LineStyle, PlotKind, SeriesColor, FIGURE};
use crate::theme::ThemeColors;

thread_local! {
    /// When set, every FIGURE mutation re-writes the HTML file at this path.
    static HTML_FIGURE_PATH: RefCell<Option<String>> = RefCell::new(None);
}

/// Set the active HTML figure output path. Subsequent FIGURE mutations
/// will auto-render to this file.
pub fn set_html_figure_path(path: &str) {
    HTML_FIGURE_PATH.with(|p| *p.borrow_mut() = Some(path.to_string()));
}

/// Clear the active HTML figure path (stop auto-rendering).
pub fn clear_html_figure_path() {
    HTML_FIGURE_PATH.with(|p| *p.borrow_mut() = None);
}

/// Returns true when an HTML figure path is active.
pub fn html_figure_active() -> bool {
    HTML_FIGURE_PATH.with(|p| p.borrow().is_some())
}

/// Get the current HTML figure path, if any.
pub fn get_html_figure_path() -> Option<String> {
    HTML_FIGURE_PATH.with(|p| p.borrow().clone())
}

/// If an HTML figure path is active, re-render the current FIGURE to it.
/// No-op when no path is set — safe to call unconditionally.
pub fn sync_html_file() {
    HTML_FIGURE_PATH.with(|p| {
        let p = p.borrow();
        if let Some(path) = p.as_ref() {
            let _ = render_figure_html(path);
        }
    });
}

/// Render the current thread-local FIGURE to an HTML file with Plotly.
pub fn render_figure_html(path: &str) -> Result<(), PlotError> {
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        render_figure_state_html(&fig, path)
    })
}

/// Render a `FigureState` to an HTML file with Plotly (default dark theme).
pub fn render_figure_state_html(fig: &FigureState, path: &str) -> Result<(), PlotError> {
    render_figure_state_html_themed(fig, path, crate::theme::default_theme().colors())
}

/// Render a `FigureState` to an HTML file with Plotly using the given theme.
pub fn render_figure_state_html_themed(
    fig: &FigureState,
    path: &str,
    theme: &ThemeColors,
) -> Result<(), PlotError> {
    crate::vendor::ensure_plotly_asset(path)?;
    let div_content = render_figure_plotly_div(fig, "plot", theme);

    let mut html = String::with_capacity(4096 + div_content.len());
    html.push_str(&format!(
        r##"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<title>RustLab Plot</title>
<script src="{plotly}"></script>
<style>
  body {{ margin: 0; background: {bg}; }}
  #plot {{ width: 100vw; height: 100vh; }}
</style>
</head>
<body>
"##,
        bg = theme.bg.as_ref(),
        plotly = crate::vendor::PLOTLY_REL_SRC,
    ));
    html.push_str(&div_content);
    html.push_str(
        r##"</body>
</html>
"##,
    );

    std::fs::write(path, html).map_err(|e| PlotError::FileOutput(e.to_string()))
}

/// Paper rectangle of one subplot. `x0..x1` and `y0..y1` are fractions of
/// the plotting area (Plotly's paper coordinates, y growing upward).
struct PanelGeom {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}

/// Place panel `idx` in a `rows`×`cols` grid.
///
/// The pad on each side of a cell is the room for that panel's own axis
/// titles. A colour bar steals a strip from the right of its own cell so
/// the next column's labels are not drawn through it.
fn panel_geom(rows: usize, cols: usize, idx: usize, reserve_cbar: bool) -> PanelGeom {
    let rows = rows.max(1);
    let cols = cols.max(1);
    let row = idx / cols;
    let col = idx % cols;
    let col_w = 1.0 / cols as f64;
    let row_h = 1.0 / rows as f64;
    // Multi-column grids need a wider gutter: the right-hand panel's
    // y-axis title and tick labels sit in it. Multi-row grids need a
    // taller gutter for the upper x-axis title and the lower plot title.
    let mut x_pad = if cols > 1 { 0.06 } else { 0.04 };
    let mut y_pad = if rows > 1 { 0.065 } else { 0.04 };
    if x_pad * 2.0 + 0.12 > col_w {
        x_pad = ((col_w - 0.12) / 2.0).max(0.02);
    }
    if y_pad * 2.0 + 0.10 > row_h {
        y_pad = ((row_h - 0.10) / 2.0).max(0.02);
    }
    let x0 = col as f64 * col_w + x_pad;
    let mut x1 = (col + 1) as f64 * col_w - x_pad;
    if reserve_cbar {
        x1 -= ((x1 - x0) * 0.18).min(0.08);
    }
    let y0 = 1.0 - (row + 1) as f64 * row_h + y_pad;
    let y1 = 1.0 - row as f64 * row_h - y_pad;
    PanelGeom { x0, x1, y0, y1 }
}

/// Word-wrap `title` to the width of one column, keeping explicit newlines.
fn wrap_title_lines(title: &str, cols: usize) -> Vec<String> {
    if title.is_empty() {
        return Vec::new();
    }
    let width = (56 / cols.max(1)).max(20);
    let mut lines = Vec::new();
    for para in title.split('\n') {
        let words: Vec<&str> = para.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let mut cur = String::new();
        for w in words {
            if cur.is_empty() {
                cur = w.to_string();
            } else if cur.len() + 1 + w.len() > width {
                lines.push(std::mem::take(&mut cur));
                cur = w.to_string();
            } else {
                cur.push(' ');
                cur.push_str(w);
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

/// Plotly annotation text. Newlines and wrapped lines become `<br>` after
/// each line is escaped, so a literal `<` in the title cannot close the
/// surrounding `<script>`.
fn annotation_text(title: &str, cols: usize) -> String {
    wrap_title_lines(title, cols)
        .into_iter()
        .map(|line| escape_js(&line))
        .collect::<Vec<_>>()
        .join("<br>")
}

fn panel_has_colorbar(panel: &crate::figure::SubplotState) -> bool {
    if panel.surface.is_some() {
        return true;
    }
    if matches!(
        panel.heatmap.as_ref().map(|h| &h.kind),
        Some(crate::figure::HeatmapKind::Imagesc) | Some(crate::figure::HeatmapKind::Heatmap)
    ) {
        return true;
    }
    panel.contours.iter().any(|c| c.filled)
}

/// World-coordinate extent of the first contour / quiver / streamline
/// overlay, matching `file::render_heatmap_and_contours_to_backend`.
///
/// When `imagesc` is held under one of these overlays, Plotly must place
/// the heatmap on the same axes as the arrows/contours — otherwise the
/// heatmap keeps default cell indices (0..n−1) while the overlay lives in
/// physical units and the arrows vanish into a corner (electrostatics
/// notebook regression).
fn overlay_world_bounds(panel: &crate::figure::SubplotState) -> Option<(f64, f64, f64, f64)> {
    let finite_bounds = |xs: &[f64]| -> Option<(f64, f64)> {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &v in xs {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        if lo.is_finite() && hi.is_finite() && (hi - lo).abs() >= 1e-12 {
            Some((lo, hi))
        } else {
            None
        }
    };
    if let Some(cd) = panel.contours.first() {
        let (xmin, xmax) = finite_bounds(&cd.x)?;
        let (ymin, ymax) = finite_bounds(&cd.y)?;
        return Some((xmin, xmax, ymin, ymax));
    }
    if let Some(qd) = panel.quivers.first() {
        let (xmin, xmax) = finite_bounds(&qd.x)?;
        let (ymin, ymax) = finite_bounds(&qd.y)?;
        return Some((xmin, xmax, ymin, ymax));
    }
    if let Some(sd) = panel.streamlines.first() {
        let (xmin, xmax) = finite_bounds(&sd.x)?;
        let (ymin, ymax) = finite_bounds(&sd.y)?;
        return Some((xmin, xmax, ymin, ymax));
    }
    None
}

/// Cell-edge coordinates of length `n_cells + 1` spanning `[lo, hi]`, for
/// Plotly heatmaps in brick-edge mode (matches SVG's stretch-to-overlay).
fn overlay_edge_coords(lo: f64, hi: f64, n_cells: usize) -> Vec<f64> {
    if n_cells == 0 {
        return Vec::new();
    }
    let step = (hi - lo) / n_cells as f64;
    (0..=n_cells).map(|i| lo + i as f64 * step).collect()
}

/// Colour-bar slot for this panel, in paper coordinates, so a bar stays
/// beside its own subplot instead of spanning the whole figure.
fn colorbar_attr(g: &PanelGeom, text: &str) -> String {
    let x = (g.x1 + 0.012).min(1.02);
    let y = (g.y0 + g.y1) / 2.0;
    let len = ((g.y1 - g.y0) * 0.86).max(0.05);
    format!(
        r#", colorbar: {{ x: {x:.4}, xref: "paper", y: {y:.4}, yref: "paper", len: {len:.4}, thickness: 12, outlinewidth: 0, tickfont: {{ color: "{text}", size: 11 }} }}"#
    )
}

/// Render a `FigureState` as a Plotly `<div>` + `<script>` fragment.
/// The `div_id` is used as the element ID for `Plotly.newPlot()`.
/// This is the shared building block for both single-file HTML export
/// and multi-figure report generation.
pub fn render_figure_plotly_div(fig: &FigureState, div_id: &str, theme: &ThemeColors) -> String {
    let rows = fig.subplot_rows.max(1);
    let cols = fig.subplot_cols.max(1);
    let n_panels = rows * cols;

    let mut traces = String::new();
    let mut layout_axes = String::new();
    let mut scenes = String::new();
    let mut annotations = String::new();

    // Top-row titles are drawn upward into the top margin. Lower-row titles
    // sit in the gutter between rows (see `panel_geom`).
    let top_lines = fig
        .subplots
        .iter()
        .take(cols)
        .map(|p| wrap_title_lines(&p.title, cols).len())
        .max()
        .unwrap_or(0);
    let any_cbar = fig.subplots.iter().take(n_panels).any(panel_has_colorbar);
    let margin_t = if top_lines == 0 {
        28
    } else {
        28 + 18 * top_lines
    };
    let margin_b = 64;
    let margin_l = 78;
    let margin_r = if any_cbar { 100 } else { 36 };

    for (idx, panel) in fig.subplots.iter().enumerate().take(n_panels) {
        // Plotly subplot axis naming: xaxis, xaxis2, xaxis3, ...
        let axis_suffix = if idx == 0 {
            String::new()
        } else {
            format!("{}", idx + 1)
        };
        let xaxis_ref = format!("x{}", axis_suffix);
        let yaxis_ref = format!("y{}", axis_suffix);
        // Bind each x axis to its own y axis (and the reverse). Without
        // this, Plotly anchors every extra axis to `x`/`y`, so a lower
        // panel's x-axis title is drawn on the first row — on top of the
        // next panel's title — and a right-hand y-axis title is drawn on
        // top of the left-hand one.
        let geom = panel_geom(rows, cols, idx, panel_has_colorbar(panel));
        let x_start = geom.x0;
        let x_end = geom.x1;
        let y_start = geom.y0;
        let y_end = geom.y1;
        let cbar = colorbar_attr(&geom, theme.text.as_ref());

        // Axis layout
        let show_grid = if panel.grid { "true" } else { "false" };
        // Categorical x-axis: switch Plotly into category mode and preserve
        // the user-provided label order. Traces below emit their x values as
        // the label strings directly, so tickvals/ticktext are not needed.
        // The quoted/escaped label list is built once per panel and reused by
        // every label-matched Line/Bar series.
        let x_label_items: Option<(usize, String)> = panel
            .x_labels
            .as_ref()
            .map(|labels| (labels.len(), json_label_items(labels)));
        let xtick_extra = match &x_label_items {
            Some((_, items)) => {
                format!(r#", type: "category", categoryorder: "array", categoryarray: [{items}]"#)
            }
            None => String::new(),
        };
        // Categorical x for a series: when the panel has x_labels that match
        // the series 1:1, Plotly's category axis wants the label strings as
        // the x values.
        let series_x_json = |x_data: &[f64]| match &x_label_items {
            Some((n, items)) if *n == x_data.len() => format!("[{items}]"),
            _ => json_f64_array(x_data),
        };
        // Square aspect ratio for all heatmap kinds. The y-axis is
        // reversed (autorange: "reversed") so row 0 lands at the TOP of
        // the chart — image convention. Fixed across all three kinds
        // 2026-05-16; prior to that, `Imagesc` was the only kind
        // without the flip and its HTML output disagreed with its
        // own SVG output.
        let yaxis_extra = if let Some(hm) = &panel.heatmap {
            let anchor = if axis_suffix.is_empty() {
                "x".to_string()
            } else {
                format!("x{axis_suffix}")
            };
            // Y-axis orientation honours the per-panel
            // `y_axis_direction`. Default `Ij` reverses the axis for
            // image convention (matches SVG backend and MATLAB `imagesc`);
            // `Xy` keeps Plotly's standard ascending y-axis so the
            // physics convention shines through for users who opted in.
            let _ = hm;
            let reversed = panel.y_axis_direction == crate::figure::AxisYDirection::Ij;
            if reversed {
                format!(r#", scaleanchor: "{anchor}", autorange: "reversed""#)
            } else {
                format!(r#", scaleanchor: "{anchor}""#)
            }
        } else if panel.axis_equal && panel.surface.is_none() {
            // axis("equal") for line/scatter panels — same scaleanchor pattern
            // as heatmaps. `constrain: "domain"` keeps Plotly honouring the
            // explicit xlim/ylim instead of auto-expanding to fit overflow
            // (the Smith-chart case: stability/gain circles routinely lie
            // outside the unit disk and would otherwise squish the chart).
            let anchor = if axis_suffix.is_empty() {
                "x".to_string()
            } else {
                format!("x{axis_suffix}")
            };
            format!(r#", scaleanchor: "{anchor}", constrain: "domain""#)
        } else {
            String::new()
        };
        let has_surface = panel.surface.is_some();
        if has_surface {
            // 3D surface: position a Plotly `scene` in the subplot's domain.
            // Scenes are independent of xaxis/yaxis, so skip 2D axis layout.
            let scene_key = if axis_suffix.is_empty() {
                "scene".to_string()
            } else {
                format!("scene{}", idx + 1)
            };
            scenes.push_str(&format!(
                r#"{scene_key}: {{ domain: {{ x: [{x0:.4}, {x1:.4}], y: [{y0:.4}, {y1:.4}] }}, xaxis: {{ title: {{ text: "{xlabel}", font: {{ color: "{text}", size: 13 }} }}, color: "{text}" }}, yaxis: {{ title: {{ text: "{ylabel}", font: {{ color: "{text}", size: 13 }} }}, color: "{text}" }}, zaxis: {{ color: "{text}" }}, bgcolor: "{plot_bg}" }},
"#,
                scene_key = scene_key,
                x0 = x_start, x1 = x_end,
                y0 = y_start, y1 = y_end,
                xlabel = escape_js(&panel.xlabel),
                ylabel = escape_js(&panel.ylabel),
                text = theme.text.as_ref(),
                plot_bg = theme.plot_bg.as_ref(),
            ));
        } else if panel.smith.is_some() {
            // Smith chart: no Cartesian axes. The grid, its labels, and the
            // unit-disk framing are drawn below as traces and annotations.
            let h = crate::smith::VIEW_HALF_WIDTH;
            layout_axes.push_str(&format!(
                r#"xaxis{ax}: {{ domain: [{x0:.4}, {x1:.4}], anchor: "{y_id}", range: [{lo}, {hi}], visible: false, constrain: "domain" }},
yaxis{ax}: {{ domain: [{y0:.4}, {y1:.4}], anchor: "{x_id}", range: [{lo}, {hi}], visible: false, scaleanchor: "{x_id}", constrain: "domain" }},
"#,
                ax = axis_suffix,
                x_id = xaxis_ref,
                y_id = yaxis_ref,
                x0 = x_start, x1 = x_end,
                y0 = y_start, y1 = y_end,
                lo = -h,
                hi = h,
            ));
        } else {
            // Log-scaled axes (semilogx/semilogy/loglog): Plotly renders real
            // data on a `type: "log"` axis with decade ticks natively. An
            // explicit range must be given in log10 units for a log axis.
            let x_log = panel.x_scale == AxisScale::Log;
            let y_log = panel.y_scale == AxisScale::Log;
            let log10_lim =
                |lim: (Option<f64>, Option<f64>)| (lim.0.map(f64::log10), lim.1.map(f64::log10));
            let xtype = if x_log { r#", type: "log""# } else { "" };
            let ytype = if y_log { r#", type: "log""# } else { "" };
            // Error-bar series: fill missing auto limits from the shared
            // padded bounds so Plotly keeps end caps inside the axes
            // (matches SVG). Explicit xlim/ylim ends still win.
            let (xlim, ylim) = if crate::figure::panel_has_errorbar(panel) {
                match crate::figure::compute_axis_bounds(panel) {
                    Some((ax0, ax1, ay0, ay1)) => (
                        (
                            panel.xlim.0.or(Some(ax0)),
                            panel.xlim.1.or(Some(ax1)),
                        ),
                        (
                            panel.ylim.0.or(Some(ay0)),
                            panel.ylim.1.or(Some(ay1)),
                        ),
                    ),
                    None => (panel.xlim, panel.ylim),
                }
            } else {
                (panel.xlim, panel.ylim)
            };
            let xrange = if x_log {
                format_range(log10_lim(xlim))
            } else {
                format_range(xlim)
            };
            let yrange = if y_log {
                format_range(log10_lim(ylim))
            } else {
                format_range(ylim)
            };
            // exponentformat: "none" disables Plotly's SI tick suffixes
            // ("B" for billions, "G" for giga, …). rfplot (and any other
            // large-valued axis) then shows plain numbers; callers that want
            // an engineering unit put it in the axis title instead (MATLAB
            // rfplot engunits style: "Frequency (GHz)").
            layout_axes.push_str(&format!(
                r#"xaxis{ax}: {{ domain: [{x0:.4}, {x1:.4}], anchor: "{y_id}", automargin: true, ticklabelstandoff: 6, title: {{ text: "{xlabel}", standoff: 10, font: {{ color: "{text}", size: 13 }} }}{xrange}{xtype}, showgrid: {grid}, gridcolor: "{plot_grid}", exponentformat: "none"{xtick} }},
yaxis{ax}: {{ domain: [{y0:.4}, {y1:.4}], anchor: "{x_id}", automargin: true, ticklabelstandoff: 6, title: {{ text: "{ylabel}", standoff: 10, font: {{ color: "{text}", size: 13 }} }}{yrange}{ytype}, showgrid: {grid}, gridcolor: "{plot_grid}", exponentformat: "none"{yextra} }},
"#,
                ax = axis_suffix,
                x_id = xaxis_ref,
                y_id = yaxis_ref,
                x0 = x_start, x1 = x_end,
                y0 = y_start, y1 = y_end,
                grid = show_grid,
                plot_grid = theme.plot_grid.as_ref(),
                text = theme.text.as_ref(),
                xlabel = escape_js(&panel.xlabel),
                ylabel = escape_js(&panel.ylabel),
                xtick = xtick_extra,
                yextra = yaxis_extra,
            ));
        }

        // Title sits on the top edge of this panel and grows upward into
        // the gutter (or the top margin), so it cannot land on the axes.
        if !panel.title.is_empty() {
            annotations.push_str(&format!(
                r#"{{ text: "{title}", xref: "paper", yref: "paper", x: {cx:.4}, y: {ty:.4}, xanchor: "center", yanchor: "bottom", yshift: 6, showarrow: false, font: {{ size: 14, color: "{color}" }} }},
"#,
                title = annotation_text(&panel.title, cols),
                cx = (x_start + x_end) / 2.0,
                ty = y_end,
                color = theme.text.as_ref(),
            ));
        }

        // 3D surface trace (takes precedence over heatmap and series)
        if let Some(sf) = &panel.surface {
            let plotly_cmap = plotly_colorscale(&sf.colorscale);
            let scene_key = if axis_suffix.is_empty() {
                "scene".to_string()
            } else {
                format!("scene{}", idx + 1)
            };
            let z_rows: Vec<String> = sf.z.iter().map(|row| json_f64_array(row)).collect();
            let z_json = format!("[{}]", z_rows.join(","));
            let x_json = json_f64_array(&sf.x);
            let y_json = json_f64_array(&sf.y);
            traces.push_str(&format!(
                r#"{{ type: "surface", z: {z}, x: {x}, y: {y}, colorscale: "{cmap}", showscale: true{cbar}, scene: "{scene}" }},
"#,
                z = z_json,
                x = x_json,
                y = y_json,
                cmap = plotly_cmap,
                scene = scene_key,
            ));
            continue;
        }

        // Heatmap trace (takes precedence when present)
        if let Some(hm) = &panel.heatmap {
            match hm.kind {
                crate::figure::HeatmapKind::Imagesc => {
                    let plotly_cmap = plotly_colorscale(&hm.colorscale);
                    let z_rows: Vec<String> = hm.z.iter().map(|row| json_f64_array(row)).collect();
                    let z_json = format!("[{}]", z_rows.join(","));
                    // Fixed colour range, when set on the HeatmapData, becomes
                    // Plotly's zmin/zmax so the colour mapping matches the SVG
                    // path. Without this Plotly auto-scales per render, which
                    // gives a different colour stretch than the static backend.
                    let zrange = match (hm.value_min, hm.value_max) {
                        (Some(a), Some(b)) if a < b => format!(", zmin: {a}, zmax: {b}"),
                        _ => String::new(),
                    };
                    // Under `hold on` with quiver/contour/streamplot, stretch
                    // the imagesc into the overlay's world frame (SVG already
                    // does this). Bare imagesc keeps Plotly's default cell
                    // indices so MATLAB `imagesc(C)` axes stay unchanged.
                    let xy_fields =
                        if let Some((x_lo, x_hi, y_lo, y_hi)) = overlay_world_bounds(panel) {
                            let nrows = hm.z.len();
                            let ncols = hm.z.first().map(|r| r.len()).unwrap_or(0);
                            let x_edges = overlay_edge_coords(x_lo, x_hi, ncols);
                            let y_edges = overlay_edge_coords(y_lo, y_hi, nrows);
                            format!(
                                ", x: {x}, y: {y}",
                                x = json_f64_array(&x_edges),
                                y = json_f64_array(&y_edges),
                            )
                        } else {
                            String::new()
                        };
                    traces.push_str(&format!(
                        r#"{{ z: {z}{xy}, type: "heatmap", colorscale: "{cmap}", showscale: true{cbar}{zr}, xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                        z = z_json,
                        xy = xy_fields,
                        cmap = plotly_cmap,
                        zr = zrange,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                    ));
                }
                crate::figure::HeatmapKind::Heatmap => {
                    let plotly_cmap = plotly_colorscale(&hm.colorscale);
                    let z_rows: Vec<String> = hm.z.iter().map(|row| json_f64_array(row)).collect();
                    let z_json = format!("[{}]", z_rows.join(","));
                    let x_field = match &hm.x_labels {
                        Some(labels) => format!(", x: [{}]", json_label_items(labels)),
                        None => String::new(),
                    };
                    let y_field = match &hm.y_labels {
                        Some(labels) => format!(", y: [{}]", json_label_items(labels)),
                        None => String::new(),
                    };
                    traces.push_str(&format!(
                        r#"{{ z: {z}{xfield}{yfield}, type: "heatmap", colorscale: "{cmap}", showscale: true{cbar}, xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                        z = z_json,
                        xfield = x_field,
                        yfield = y_field,
                        cmap = plotly_cmap,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                    ));
                }
                crate::figure::HeatmapKind::ImageRgba => {
                    if let Some(rgba) = &hm.rgba {
                        let w = hm.rgba_width as usize;
                        let h = hm.rgba_height as usize;
                        let mut z_json = String::from("[");
                        for r in 0..h {
                            if r > 0 {
                                z_json.push(',');
                            }
                            z_json.push('[');
                            for c in 0..w {
                                if c > 0 {
                                    z_json.push(',');
                                }
                                let off = (r * w + c) * 4;
                                z_json.push_str(&format!(
                                    "[{},{},{},{}]",
                                    rgba[off],
                                    rgba[off + 1],
                                    rgba[off + 2],
                                    rgba[off + 3]
                                ));
                            }
                            z_json.push(']');
                        }
                        z_json.push(']');
                        traces.push_str(&format!(
                            r#"{{ z: {z}, type: "image", xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                            z = z_json,
                            xa = xaxis_ref,
                            ya = yaxis_ref,
                        ));
                    }
                }
            }
        }

        // Contour overlays (rendered above heatmap, below series).
        for cd in &panel.contours {
            let z_rows: Vec<String> = cd.z.iter().map(|row| json_f64_array(row)).collect();
            let z_json = format!("[{}]", z_rows.join(","));
            let x_json = json_f64_array(&cd.x);
            let y_json = json_f64_array(&cd.y);
            // Choose start/end/size from the levels vector. For uniform
            // levels (the common case from auto_levels) Plotly draws them
            // exactly; for non-uniform user-supplied levels Plotly will draw
            // uniformly between start and end.
            let (start, end, size) = if cd.levels.is_empty() {
                (0.0, 0.0, 1.0)
            } else if cd.levels.len() == 1 {
                (cd.levels[0], cd.levels[0], 1.0)
            } else {
                let s = cd.levels[0];
                let e = cd.levels[cd.levels.len() - 1];
                let step = (e - s) / (cd.levels.len() as f64 - 1.0);
                (s, e, step.max(f64::MIN_POSITIVE))
            };
            if cd.filled {
                let plotly_cmap = plotly_colorscale(&cd.colorscale);
                traces.push_str(&format!(
                    r#"{{ z: {z}, x: {x}, y: {y}, type: "contour", contours: {{ coloring: "fill", start: {s}, end: {e}, size: {step} }}, colorscale: "{cmap}", showscale: true{cbar}, xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                    z = z_json,
                    x = x_json,
                    y = y_json,
                    s = start,
                    e = end,
                    step = size,
                    cmap = plotly_cmap,
                    xa = xaxis_ref,
                    ya = yaxis_ref,
                ));
            } else {
                // When the user didn't pick a colour, follow the theme
                // foreground so dark-theme contours don't render as invisible
                // black-on-near-black. (`theme.text` is already a CSS hex
                // string in `ThemeColors`.)
                let line_color = match &cd.line_color {
                    Some(c) => color_to_css(c),
                    None => theme.text.as_ref().to_string(),
                };
                traces.push_str(&format!(
                    r#"{{ z: {z}, x: {x}, y: {y}, type: "contour", contours: {{ coloring: "none", showlines: true, start: {s}, end: {e}, size: {step} }}, line: {{ color: "{color}", width: 1.5 }}, showscale: false, hoverinfo: "skip", xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                    z = z_json,
                    x = x_json,
                    y = y_json,
                    s = start,
                    e = end,
                    step = size,
                    color = line_color,
                    xa = xaxis_ref,
                    ya = yaxis_ref,
                ));
            }
        }

        // Quiver overlays: emit one scatter(lines) trace per QuiverData,
        // with `null` separators between arrows so Plotly draws each as an
        // independent polyline (shaft + arrowhead).
        for qd in &panel.quivers {
            let strokes = crate::quiver::overlay_polylines(crate::quiver::Overlay::Quiver {
                u: &qd.u,
                v: &qd.v,
                x: &qd.x,
                y: &qd.y,
                scale: qd.scale,
            });
            if strokes.is_empty() {
                continue;
            }
            let color = color_to_css(qd.color.as_ref().unwrap_or(&SeriesColor::Cyan));
            let (xs, ys) = paths_to_polyline(&strokes);
            traces.push_str(&format!(
                r#"{{ x: {x}, y: {y}, type: "scatter", mode: "lines", connectgaps: false, line: {{ color: "{color}", width: 1.25 }}, showlegend: false, hoverinfo: "skip", xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                x = xs,
                y = ys,
                color = color,
                xa = xaxis_ref,
                ya = yaxis_ref,
            ));
        }

        // Streamline overlays: integrate each seed and emit one scatter(lines)
        // trace per StreamlineData with null-separated polylines.
        for sd in &panel.streamlines {
            let strokes = crate::quiver::overlay_polylines(crate::quiver::Overlay::Stream {
                u: &sd.u,
                v: &sd.v,
                x: &sd.x,
                y: &sd.y,
                density: sd.density,
                seeds: sd.seeds.as_deref(),
            });
            if strokes.is_empty() {
                continue;
            }
            let color = color_to_css(sd.color.as_ref().unwrap_or(&SeriesColor::Cyan));
            let (xs, ys) = paths_to_polyline(&strokes);
            traces.push_str(&format!(
                r#"{{ x: {x}, y: {y}, type: "scatter", mode: "lines", connectgaps: false, line: {{ color: "{color}", width: 1.25 }}, showlegend: false, hoverinfo: "skip", xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                x = xs,
                y = ys,
                color = color,
                xa = xaxis_ref,
                ya = yaxis_ref,
            ));
        }

        if let Some(grid) = panel.smith {
            let colors = crate::smith::colors_for(theme);
            let arcs = crate::smith::build_grid(grid, crate::smith::ARC_RESOLUTION);
            for family in [
                crate::smith::SmithFamily::Impedance,
                crate::smith::SmithFamily::Admittance,
                crate::smith::SmithFamily::Frame,
            ] {
                let paths: Vec<Vec<(f64, f64)>> = arcs
                    .iter()
                    .filter(|a| a.family == family)
                    .map(|a| a.points.clone())
                    .collect();
                if paths.is_empty() {
                    continue;
                }
                let (xs, ys) = paths_to_polyline(&paths);
                traces.push_str(&format!(
                    r#"{{ x: {x}, y: {y}, type: "scatter", mode: "lines", connectgaps: false, line: {{ color: "{color}", width: 1 }}, showlegend: false, hoverinfo: "skip", xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                    x = xs,
                    y = ys,
                    color = crate::smith::hex(colors.of(family)),
                    xa = xaxis_ref,
                    ya = yaxis_ref,
                ));
            }
            // Plotly sizes the figure to its container; a notebook plot is
            // 450 px tall, which sets how many labels fit.
            let px_per_unit = 450.0 * (y_end - y_start) / (2.0 * crate::smith::VIEW_HALF_WIDTH);
            for l in crate::smith::grid_labels_at(grid, px_per_unit) {
                let xanchor = match l.h {
                    crate::smith::HAnchor::Left => "left",
                    crate::smith::HAnchor::Center => "center",
                    crate::smith::HAnchor::Right => "right",
                };
                let yanchor = match l.v {
                    crate::smith::VAnchor::Top => "top",
                    crate::smith::VAnchor::Middle => "middle",
                    crate::smith::VAnchor::Bottom => "bottom",
                };
                annotations.push_str(&format!(
                    r#"{{ text: "{text}", xref: "{xa}", yref: "{ya}", x: {x}, y: {y}, xanchor: "{xanchor}", yanchor: "{yanchor}", xshift: {dx:.1}, yshift: {dy:.1}, showarrow: false, font: {{ size: {size}, color: "{color}" }} }},
"#,
                    text = escape_js(&l.text),
                    xa = xaxis_ref,
                    ya = yaxis_ref,
                    x = l.x,
                    y = l.y,
                    dx = l.dx_px,
                    dy = l.dy_px,
                    size = crate::smith::LABEL_FONT_PX,
                    color = crate::smith::hex(colors.label),
                ));
            }
        }

        // Traces for each series
        for series in &panel.series {
            let color_str = color_to_css(&series.color);
            // Use WebGL backend for large traces (>10k points)
            let scatter_type = if series.x_data.len() > 10_000 {
                "scattergl"
            } else {
                "scatter"
            };
            match series.kind {
                PlotKind::Line => {
                    let dash = match series.style {
                        LineStyle::Solid => "solid",
                        LineStyle::Dashed => "dash",
                    };
                    // Categorical line: when the subplot has x_labels that
                    // match this series 1:1, feed the labels in as x so
                    // Plotly's type="category" axis renders them correctly.
                    let x_json = series_x_json(&series.x_data);
                    let legend_attr = if series.label.is_empty() {
                        ", showlegend: false"
                    } else {
                        ""
                    };
                    // MATLAB `'-o'` / `'b-o'`: line and markers together.
                    // Size 8 reads clearly next to a stroke-2 line (Scatter tips
                    // stay at 6 — they are the only ink on that series).
                    let (mode, marker_attr) = if series.markers {
                        (
                            "lines+markers",
                            format!(r#", marker: {{ color: "{color_str}", size: 8 }}"#),
                        )
                    } else {
                        ("lines", String::new())
                    };
                    traces.push_str(&format!(
                        r#"{{ x: {x}, y: {y}, type: "{stype}", mode: "{mode}", name: "{name}", line: {{ color: "{color}", dash: "{dash}" }}{marker}, xaxis: "{xa}", yaxis: "{ya}"{legend} }},
"#,
                        stype = scatter_type,
                        mode = mode,
                        x = x_json,
                        y = json_f64_array(&series.y_data),
                        name = escape_js(&series.label),
                        color = color_str,
                        dash = dash,
                        marker = marker_attr,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                        legend = legend_attr,
                    ));
                }
                PlotKind::Scatter => {
                    let legend_attr = if series.label.is_empty() {
                        ", showlegend: false"
                    } else {
                        ""
                    };
                    traces.push_str(&format!(
                        r#"{{ x: {x}, y: {y}, type: "{stype}", mode: "markers", name: "{name}", marker: {{ color: "{color}", size: 6 }}, xaxis: "{xa}", yaxis: "{ya}"{legend} }},
"#,
                        stype = scatter_type,
                        x = json_f64_array(&series.x_data),
                        y = json_f64_array(&series.y_data),
                        name = escape_js(&series.label),
                        color = color_str,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                        legend = legend_attr,
                    ));
                }
                PlotKind::Bar => {
                    // Categorical bar: when the subplot has x_labels that
                    // match this series 1:1, feed the labels in as x so
                    // Plotly's type="category" axis renders them correctly.
                    let x_json = series_x_json(&series.x_data);
                    traces.push_str(&format!(
                        r#"{{ x: {x}, y: {y}, type: "bar", name: "{name}", marker: {{ color: "{color}" }}, xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                        x = x_json,
                        y = json_f64_array(&series.y_data),
                        name = escape_js(&series.label),
                        color = color_str,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                    ));
                }
                PlotKind::Stem => {
                    // Stems: vertical lines from y=0 to each point
                    let mut sx = String::with_capacity(series.x_data.len() * 16);
                    let mut sy = String::with_capacity(series.y_data.len() * 16);
                    for (i, (&xi, &yi)) in
                        series.x_data.iter().zip(series.y_data.iter()).enumerate()
                    {
                        if i > 0 {
                            sx.push(',');
                            sy.push(',');
                        }
                        let _ = write!(sx, "{xi},{xi},null");
                        let _ = write!(sy, "0,{yi},null");
                    }
                    // Stem lines
                    traces.push_str(&format!(
                        r#"{{ x: [{sx}], y: [{sy}], type: "{stype}", mode: "lines", name: "{name}", line: {{ color: "{color}" }}, xaxis: "{xa}", yaxis: "{ya}", showlegend: false }},
"#,
                        stype = scatter_type,
                        sx = sx,
                        sy = sy,
                        name = escape_js(&series.label),
                        color = color_str,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                    ));
                    // Marker tips
                    traces.push_str(&format!(
                        r#"{{ x: {x}, y: {y}, type: "{stype}", mode: "markers", name: "{name}", marker: {{ color: "{color}", size: 6 }}, xaxis: "{xa}", yaxis: "{ya}" }},
"#,
                        stype = scatter_type,
                        x = json_f64_array(&series.x_data),
                        y = json_f64_array(&series.y_data),
                        name = escape_js(&series.label),
                        color = color_str,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                    ));
                }
                PlotKind::ErrorBar => {
                    let legend_attr = if series.label.is_empty() {
                        ", showlegend: false"
                    } else {
                        ""
                    };
                    let dash = match series.style {
                        LineStyle::Solid => "solid",
                        LineStyle::Dashed => "dash",
                    };
                    let pos = series
                        .y_err_pos
                        .as_ref()
                        .map(|v| json_f64_array(v))
                        .unwrap_or_else(|| "[]".into());
                    let neg = series
                        .y_err_neg
                        .as_ref()
                        .map(|v| json_f64_array(v))
                        .unwrap_or_else(|| "[]".into());
                    traces.push_str(&format!(
                        r#"{{ x: {x}, y: {y}, type: "{stype}", mode: "lines+markers", name: "{name}", line: {{ color: "{color}", dash: "{dash}" }}, marker: {{ color: "{color}", size: 6 }}, error_y: {{ type: "data", symmetric: false, array: {pos}, arrayminus: {neg}, color: "{color}" }}, xaxis: "{xa}", yaxis: "{ya}"{legend} }},
"#,
                        stype = scatter_type,
                        x = json_f64_array(&series.x_data),
                        y = json_f64_array(&series.y_data),
                        name = escape_js(&series.label),
                        color = color_str,
                        dash = dash,
                        pos = pos,
                        neg = neg,
                        xa = xaxis_ref,
                        ya = yaxis_ref,
                        legend = legend_attr,
                    ));
                }
            }
        }
    }

    // JS variable names can't contain hyphens, so replace with underscores
    let js_var = div_id.replace('-', "_");

    let mut out = String::with_capacity(4096 + traces.len());
    out.push_str(&format!(
        r#"<div id="{div_id}"></div>
<script>
var data_{js_var} = ["#,
        div_id = div_id,
        js_var = js_var
    ));
    out.push_str(&traces);
    out.push_str(&format!(
        r##"];
var layout_{js_var} = {{
  paper_bgcolor: "{plot_bg}",
  plot_bgcolor: "{plot_bg}",
  font: {{ color: "{text}" }},
  "##,
        js_var = js_var,
        plot_bg = theme.plot_bg.as_ref(),
        text = theme.text.as_ref()
    ));
    out.push_str(&layout_axes);
    out.push_str(&scenes);
    out.push_str("  annotations: [");
    out.push_str(&annotations);
    out.push_str(&format!(
        r##"],
  margin: {{ t: {margin_t}, b: {margin_b}, l: {margin_l}, r: {margin_r} }},
  barmode: "group",
}};
Plotly.newPlot("{div_id}", data_{js_var}, layout_{js_var}, {{ responsive: true }});
</script>
"##,
        div_id = div_id,
        js_var = js_var
    ));

    out
}

/// Plotly colorscale name for a rustlab colormap (`viridis`, `jet`, `hot`, `gray`).
fn plotly_colorscale(name: &str) -> &'static str {
    match name {
        "jet" => "Jet",
        "hot" => "Hot",
        "gray" => "Greys",
        _ => "Viridis",
    }
}

/// Delegates to [`SeriesColor::to_rgb`] so the Plotly backend can't drift from
/// the SVG one — the two tables used to be maintained by hand, side by side.
fn color_to_css(c: &SeriesColor) -> String {
    let (r, g, b) = c.to_rgb();
    format!("rgb({},{},{})", r, g, b)
}

/// Flatten a slice of polylines into Plotly JSON arrays with `null`
/// separators between polylines.
fn paths_to_polyline(paths: &[Vec<(f64, f64)>]) -> (String, String) {
    let mut out_x = String::from("[");
    let mut out_y = String::from("[");
    let mut first = true;
    for path in paths {
        if path.is_empty() {
            continue;
        }
        if !first {
            out_x.push_str(",null");
            out_y.push_str(",null");
        }
        for (i, p) in path.iter().enumerate() {
            if i > 0 || !first {
                out_x.push(',');
                out_y.push(',');
            }
            let _ = write!(out_x, "{}", p.0);
            let _ = write!(out_y, "{}", p.1);
        }
        first = false;
    }
    out_x.push(']');
    out_y.push(']');
    (out_x, out_y)
}

fn json_f64_array(data: &[f64]) -> String {
    let mut s = String::with_capacity(data.len() * 10);
    s.push('[');
    for (i, v) in data.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        if v.is_finite() {
            let _ = write!(s, "{v}");
        } else {
            s.push_str("null");
        }
    }
    s.push(']');
    s
}

/// Comma-joined list of quoted, JS-escaped label strings: `"a","b","c"`.
fn json_label_items(labels: &[String]) -> String {
    let mut s = String::with_capacity(labels.len() * 12);
    for (i, l) in labels.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push('"');
        s.push_str(&escape_js(l));
        s.push('"');
    }
    s
}

fn escape_js(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        // Escape `<` so a literal "</script>" in a user-supplied
        // title/label/legend can't terminate the inline <script> block (which
        // would break the chart and is a stored-injection vector). `>`/`&`
        // aren't special inside a <script> JS string, so leave them alone to
        // avoid churning legitimate labels (e.g. the "|00>" ket strings).
        .replace('<', "\\u003c")
}

fn format_range(lim: (Option<f64>, Option<f64>)) -> String {
    match lim {
        // `autorange: false` together with the explicit range disables Plotly's
        // tendency to silently expand the axis to fit data — important for
        // Smith charts whose stability/gain-circle overlays reach far outside
        // the unit disk and would otherwise stretch the chart.
        (Some(lo), Some(hi)) => format!(", range: [{}, {}], autorange: false", lo, hi),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figure::{ContourData, FigureState, HeatmapData, PlotKind, Series};
    use crate::{LineStyle, SeriesColor, Theme};

    #[test]
    fn html_axes_disable_plotly_si_tick_suffixes() {
        // Large-valued axes must not render Plotly's SI suffixes ("B", "G").
        // rfplot scales frequencies into GHz (etc.) and labels the unit in the
        // title; exponentformat "none" keeps the ticks as plain numbers.
        let mut fig = FigureState::new();
        {
            let sp = fig.current_mut();
            sp.xlabel = "Frequency (GHz)".into();
            sp.ylabel = "|S21| (dB)".into();
            sp.x_scale = crate::AxisScale::Log;
            sp.series.push(Series {
                x_data: vec![1.0, 2.0, 5.0, 10.0],
                y_data: vec![-10.0, -10.0, -10.0, -10.0],
                color: SeriesColor::Cyan,
                style: LineStyle::Solid,
                label: "S21".into(),
                kind: PlotKind::Line,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            });
        }
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"exponentformat: "none""#),
            "expected exponentformat none on axes; got:\n{div}"
        );
        assert!(
            div.contains(r#"text: "Frequency (GHz)""#),
            "missing Frequency (GHz) title"
        );
    }

    #[test]
    fn imagesc_html_axis_xy_does_not_reverse_y_axis() {
        // Per-panel `axis("xy")` opts out of image convention; the
        // Plotly trace's y-axis stays in standard ascending order
        // (no `autorange: "reversed"`).
        let mut fig = FigureState::new();
        let sp = fig.current_mut();
        sp.y_axis_direction = crate::figure::AxisYDirection::Xy;
        sp.heatmap = Some(HeatmapData {
            z: vec![vec![1.0, 0.0], vec![0.0, 0.0]],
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

        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            !div.contains(r#"autorange: "reversed""#),
            "axis-xy must NOT reverse the Plotly y-axis; got:\n{div}",
        );
    }

    #[test]
    fn imagesc_html_emits_reversed_y_axis_for_image_convention() {
        // Regression for 2026-05-16: imagesc HTML output previously did
        // not reverse the y-axis. With Plotly's default heatmap
        // orientation (z[0] at the bottom), this rendered row 0 at the
        // bottom of the chart — opposite of image convention and
        // opposite of the SVG backend's render. Fix: include `Imagesc`
        // in the autorange-reversed set so row 0 appears at the top in
        // Plotly too.
        let mut fig = FigureState::new();
        fig.current_mut().heatmap = Some(HeatmapData {
            z: vec![vec![1.0, 0.0], vec![0.0, 0.0]],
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

        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());

        assert!(
            div.contains(r#"autorange: "reversed""#),
            "Imagesc must use a reversed y-axis (image convention); got:\n{div}",
        );
    }

    #[test]
    fn categorical_bar_plotly_emits_category_axis_and_label_xs() {
        // Regression: bar(labels, y) used to emit numeric x=[1,2,3,4] on a
        // default (linear) axis with tickvals/ticktext that Plotly ignored,
        // so the label strings never appeared. Now we set type:"category"
        // and feed the label strings as x values.
        let mut fig = FigureState::new();
        let labels = vec![
            "|00>".to_string(),
            "|01>".to_string(),
            "|10>".to_string(),
            "|11>".to_string(),
        ];
        let sp = fig.current_mut();
        sp.x_labels = Some(labels.clone());
        sp.series.push(Series {
            label: "bar".to_string(),
            x_data: vec![1.0, 2.0, 3.0, 4.0],
            y_data: vec![0.25, 0.12, 0.48, 0.15],
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Bar,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });

        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());

        assert!(
            div.contains(r#"type: "category""#),
            "x-axis should be category type; got:\n{}",
            div
        );
        assert!(
            div.contains(r#"categoryorder: "array""#),
            "category order should be 'array' to preserve user order"
        );
        // `>` is left un-escaped (only `<` is, to block "</script>"), so the
        // ket labels round-trip verbatim.
        assert!(
            div.contains(r#"categoryarray: ["|00>","|01>","|10>","|11>"]"#),
            "categoryarray should list labels in order; got:\n{}",
            div
        );
        // Trace x should carry the label strings, not numeric indices.
        assert!(
            div.contains(r#"x: ["|00>","|01>","|10>","|11>"]"#),
            "bar trace x should be the label strings; got:\n{}",
            div
        );
    }

    #[test]
    fn categorical_plot_plotly_emits_category_axis_and_label_xs() {
        // Regression for Phase 3 of notebook_future.md: plot(labels, y) must
        // emit a Plotly category axis and feed the label strings as the Line
        // trace's x values, the same way bar(labels, y) does.
        let mut fig = FigureState::new();
        let labels = vec![
            "Mon".to_string(),
            "Tue".to_string(),
            "Wed".to_string(),
            "Thu".to_string(),
            "Fri".to_string(),
        ];
        let sp = fig.current_mut();
        sp.x_labels = Some(labels.clone());
        sp.series.push(Series {
            label: "value".to_string(),
            x_data: vec![1.0, 2.0, 3.0, 4.0, 5.0],
            y_data: vec![12.0, 19.0, 14.0, 22.0, 18.0],
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });

        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());

        assert!(
            div.contains(r#"type: "category""#),
            "x-axis should be category type; got:\n{}",
            div
        );
        assert!(
            div.contains(r#"categoryarray: ["Mon","Tue","Wed","Thu","Fri"]"#),
            "categoryarray should list labels in order"
        );
        assert!(
            div.contains(r#"x: ["Mon","Tue","Wed","Thu","Fri"]"#),
            "line trace x should carry the label strings, not numeric indices; got:\n{}",
            div
        );
    }

    #[test]
    fn errorbar_html_pads_range_so_end_caps_fit() {
        // Auto limits for errorbar must emit an explicit Plotly range that
        // includes the horizontal cap half-width at the first and last x.
        let mut fig = FigureState::new();
        let x = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let half = crate::errorbar::cap_half_width(&x);
        {
            let sp = fig.current_mut();
            sp.series.push(Series {
                label: "eb".into(),
                x_data: x.clone(),
                y_data: vec![1.0, 2.0, 1.5, 2.5, 2.0, 2.2],
                color: SeriesColor::Blue,
                style: LineStyle::Solid,
                kind: PlotKind::ErrorBar,
                y_err_neg: Some(vec![0.2; 6]),
                y_err_pos: Some(vec![0.2; 6]),
                markers: false,
            });
        }
        let (x0, x1, _, _) =
            crate::figure::compute_axis_bounds(fig.current()).expect("bounds");
        assert!(1.0 - half >= x0 - 1e-12 && 6.0 + half <= x1 + 1e-12);
        let div = render_figure_plotly_div(&fig, "eb", Theme::default().colors());
        let needle = format!("range: [{}, {}], autorange: false", x0, x1);
        assert!(
            div.contains(&needle),
            "HTML must pin padded x range so end caps stay inside; missing `{needle}` in:\n{div}"
        );
        assert!(div.contains("error_y"), "missing error_y");

        // Explicit xlim wins — no padding beyond the user's window.
        let mut fig2 = FigureState::new();
        {
            let sp = fig2.current_mut();
            sp.xlim = (Some(1.0), Some(6.0));
            sp.series.push(Series {
                label: "eb".into(),
                x_data: x,
                y_data: vec![1.0, 2.0, 1.5, 2.5, 2.0, 2.2],
                color: SeriesColor::Blue,
                style: LineStyle::Solid,
                kind: PlotKind::ErrorBar,
                y_err_neg: Some(vec![0.2; 6]),
                y_err_pos: Some(vec![0.2; 6]),
                markers: false,
            });
        }
        let div2 = render_figure_plotly_div(&fig2, "eb", Theme::default().colors());
        assert!(
            div2.contains("range: [1, 6], autorange: false")
                || div2.contains("range: [1.0, 6.0], autorange: false"),
            "explicit xlim must win; got:\n{div2}"
        );
    }

    #[test]
    fn axis_equal_html_emits_scaleanchor() {
        // axis("equal") on a line/scatter panel must emit Plotly's
        // `scaleanchor: "x"` on the y-axis layout — same mechanism heatmaps
        // already use, just generalised to non-heatmap panels.
        let mut fig = FigureState::new();
        let sp = fig.current_mut();
        sp.axis_equal = true;
        sp.series.push(Series {
            label: "circle".to_string(),
            x_data: (0..32)
                .map(|i| (i as f64 / 32.0 * std::f64::consts::TAU).cos())
                .collect(),
            y_data: (0..32)
                .map(|i| (i as f64 / 32.0 * std::f64::consts::TAU).sin())
                .collect(),
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });

        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"scaleanchor: "x""#),
            "axis_equal panel should emit scaleanchor on y-axis; got:\n{}",
            div
        );
        // Also pin `constrain: "domain"` — without it, Plotly auto-expands
        // the explicit xlim/ylim to fit data that overflows, which squashes
        // Smith charts when stability/gain circles lie outside the unit disk.
        assert!(
            div.contains(r#"constrain: "domain""#),
            "axis_equal panel must emit constrain: domain so explicit ranges hold; got:\n{}",
            div
        );

        // Sanity: with axis_equal off, no scaleanchor on a non-heatmap panel.
        let mut fig2 = FigureState::new();
        let sp2 = fig2.current_mut();
        sp2.series.push(Series {
            label: "circle".to_string(),
            x_data: vec![0.0, 1.0],
            y_data: vec![0.0, 1.0],
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let div2 = render_figure_plotly_div(&fig2, "plot", Theme::default().colors());
        assert!(
            !div2.contains("scaleanchor"),
            "non-heatmap panel without axis_equal must not emit scaleanchor"
        );
    }

    #[test]
    fn subplot_axis_titles_anchor_to_their_own_panel() {
        // A lower panel's x-axis used to be anchored to the first y-axis, so
        // its title was drawn on the row above, through that row's title.
        let mut fig = FigureState::new();
        fig.set_subplot(2, 2, 1);
        for (idx, name) in [(1, "TL"), (2, "TR"), (3, "BL"), (4, "BR")] {
            fig.set_subplot(2, 2, idx);
            let sp = fig.current_mut();
            sp.title = format!("Title {name}");
            sp.xlabel = format!("X {name}");
            sp.ylabel = format!("Y {name}");
            sp.series.push(Series {
                label: String::new(),
                x_data: vec![0.0, 1.0],
                y_data: vec![0.0, 1.0],
                color: SeriesColor::Cyan,
                style: LineStyle::Solid,
                kind: PlotKind::Line,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            });
        }
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        for (x, y) in [("x", "y"), ("x2", "y2"), ("x3", "y3"), ("x4", "y4")] {
            assert!(
                div.contains(&format!(r#"anchor: "{y}""#)),
                "{x} must anchor to {y}"
            );
            assert!(
                div.contains(&format!(r#"anchor: "{x}""#)),
                "{y} must anchor to {x}"
            );
        }
        assert!(
            div.contains(r#"yanchor: "bottom""#),
            "panel titles must sit above the axes, growing upward"
        );
        assert!(
            div.contains("automargin: true"),
            "long tick labels must be allowed to grow the margin"
        );
    }

    #[test]
    fn multiline_title_becomes_a_break_and_keeps_theme_color() {
        let mut fig = FigureState::new();
        fig.current_mut().title = "First line of the title\nSecond line stays clear".into();
        fig.current_mut().series.push(Series {
            label: String::new(),
            x_data: vec![0.0, 1.0],
            y_data: vec![1.0, 2.0],
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let theme = Theme::default().colors();
        let div = render_figure_plotly_div(&fig, "plot", theme);
        assert!(
            div.contains("First line of the title<br>Second line stays clear"),
            "newline in a title must be a Plotly line break; got:\n{div}"
        );
        assert!(
            div.contains(&format!(r#"color: "{}""#, theme.text.as_ref())),
            "title text must use the theme foreground"
        );
    }

    #[test]
    fn line_contour_emits_plotly_contour_trace() {
        let mut fig = FigureState::new();
        let z = vec![
            vec![0.0, 0.5, 1.0],
            vec![0.5, 1.0, 1.5],
            vec![1.0, 1.5, 2.0],
        ];
        fig.current_mut().contours.push(ContourData {
            z,
            x: vec![0.0, 1.0, 2.0],
            y: vec![0.0, 1.0, 2.0],
            levels: vec![0.5, 1.0, 1.5],
            filled: false,
            line_color: Some(SeriesColor::Black),
            colorscale: "viridis".to_string(),
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"type: "contour""#),
            "expected a contour trace; got:\n{div}"
        );
        assert!(
            div.contains(r#"showlines: true"#),
            "line contour must request showlines"
        );
        assert!(
            div.contains(r#"coloring: "none""#),
            "line contour must use coloring:'none' so line.color is honoured"
        );
    }

    #[test]
    fn filled_contour_emits_fill_coloring() {
        let mut fig = FigureState::new();
        let z = vec![vec![0.0, 1.0], vec![2.0, 3.0]];
        fig.current_mut().contours.push(ContourData {
            z,
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            levels: vec![0.5, 1.5, 2.5],
            filled: true,
            line_color: None,
            colorscale: "viridis".to_string(),
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"coloring: "fill""#),
            "filled contour must set coloring:'fill'; got:\n{div}"
        );
        assert!(div.contains(r#"colorscale: "Viridis""#));
    }

    #[test]
    fn heatmap_with_contour_emits_both_traces() {
        let mut fig = FigureState::new();
        let z = vec![vec![0.0, 1.0], vec![2.0, 3.0]];
        fig.current_mut().heatmap = Some(HeatmapData {
            z: z.clone(),
            colorscale: "viridis".to_string(),
            ..Default::default()
        });
        fig.current_mut().contours.push(ContourData {
            z,
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            levels: vec![0.5, 1.5],
            filled: false,
            line_color: Some(SeriesColor::Black),
            colorscale: "viridis".to_string(),
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(div.contains(r#"type: "heatmap""#), "heatmap missing");
        assert!(div.contains(r#"type: "contour""#), "contour missing");
    }

    fn line_series(n: usize) -> Series {
        Series {
            label: "s".to_string(),
            x_data: (0..n).map(|i| i as f64).collect(),
            y_data: (0..n).map(|i| (i as f64).sin()).collect(),
            color: SeriesColor::Cyan,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        }
    }

    #[test]
    fn series_over_10k_points_uses_webgl_scattergl_trace() {
        // Traces beyond 10k points must switch to Plotly's WebGL backend
        // (type "scattergl") to stay responsive in the browser.
        let mut fig = FigureState::new();
        fig.current_mut().series.push(line_series(10_001));
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"type: "scattergl""#),
            "10_001-point series should emit a scattergl trace; got:\n{}",
            &div[..div.len().min(600)]
        );
    }

    #[test]
    fn series_at_or_below_10k_points_uses_dom_scatter_trace() {
        // At exactly the threshold (10k points) the DOM renderer is kept.
        let mut fig = FigureState::new();
        fig.current_mut().series.push(line_series(10_000));
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(div.contains(r#"type: "scatter""#), "scatter trace missing");
        assert!(
            !div.contains("scattergl"),
            "a 10_000-point series must NOT fall back to WebGL"
        );
    }

    #[test]
    fn json_f64_array_formats_values_and_maps_nonfinite_to_null() {
        assert_eq!(json_f64_array(&[]), "[]");
        assert_eq!(json_f64_array(&[1.5, 2.0, -0.25]), "[1.5,2,-0.25]");
        // NaN and infinities are not valid JSON numbers; they become null so
        // Plotly renders a gap instead of throwing a parse error.
        assert_eq!(
            json_f64_array(&[f64::NAN, 3.0, f64::INFINITY, f64::NEG_INFINITY]),
            "[null,3,null,null]"
        );
    }

    #[test]
    fn quiver_strokes_are_null_separated_shaft_then_head() {
        let strokes = crate::quiver::overlay_polylines(crate::quiver::Overlay::Quiver {
            u: &[vec![1.0]],
            v: &[vec![0.0]],
            x: &[0.0],
            y: &[0.0],
            scale: 1.0,
        });
        assert_eq!(strokes.len(), 2, "shaft then head");
        assert_eq!(strokes[0].len(), 2);
        assert_eq!(strokes[1].len(), 3);
        let (xs, ys) = paths_to_polyline(&strokes);
        assert!(xs.contains("null"), "{xs}");
        assert!(ys.contains("null"), "{ys}");
    }

    #[test]
    fn paths_to_polyline_separates_paths_with_null_and_skips_empty() {
        assert_eq!(paths_to_polyline(&[]), ("[]".to_string(), "[]".to_string()));

        let paths = vec![
            vec![], // empty: skipped, no leading null
            vec![(0.0, 0.0), (1.0, 2.0)],
            vec![], // empty in the middle: skipped
            vec![(3.0, 4.5)],
        ];
        let (xs, ys) = paths_to_polyline(&paths);
        assert_eq!(xs, "[0,1,null,3]");
        assert_eq!(ys, "[0,2,null,4.5]");
    }

    #[test]
    fn savefig_html_uses_sibling_plotly_not_a_cdn() {
        let dir = std::env::temp_dir().join(format!("rustlab-savefig-html-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("figure.html");
        let path_str = path.to_str().unwrap();
        render_figure_state_html(&FigureState::new(), path_str).unwrap();
        let html = std::fs::read_to_string(&path).unwrap();
        assert!(
            !crate::vendor::html_loads_remote_script_or_style(&html),
            "savefig HTML loaded a remote script or stylesheet:\n{html}"
        );
        assert!(html.contains("src=\"assets/plotly.min.js\""));
        let js = dir.join("assets/plotly.min.js");
        let len = std::fs::metadata(&js).unwrap().len();
        assert!(len > 1_000_000, "sibling plotly bundle too small: {len}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plot_over_quiver_keeps_both_traces() {
        // The SVG/PNG path used to drop the line; Plotly must keep emitting it.
        let mut fig = FigureState::new();
        let sp = fig.current_mut();
        sp.quivers.push(crate::figure::QuiverData {
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            u: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
            v: vec![vec![0.0, 0.0], vec![0.0, 0.0]],
            scale: 1.0,
            color: None,
            title: None,
        });
        sp.series.push(Series {
            label: String::new(),
            x_data: vec![0.25, 0.5, 0.75],
            y_data: vec![0.5, 0.75, 0.5],
            color: SeriesColor::Red,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert_eq!(div.matches(r#"type: "scatter""#).count(), 2, "{div}");
        assert!(
            div.contains("0.25,0.5,0.75"),
            "line samples missing:\n{div}"
        );
    }

    #[test]
    fn line_with_markers_emits_plotly_lines_plus_markers() {
        // MATLAB `plot(x, y, 'b-o')` must be mode "lines+markers", not "lines".
        let mut fig = FigureState::new();
        fig.current_mut().series.push(Series {
            label: String::new(),
            x_data: vec![1.0, 2.0, 3.0],
            y_data: vec![1.0, 4.0, 9.0],
            color: SeriesColor::Blue,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: true,
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        assert!(
            div.contains(r#"mode: "lines+markers""#),
            "expected lines+markers mode:\n{div}"
        );
        assert!(
            div.contains("marker:"),
            "expected marker attribute:\n{div}"
        );
        // Line-only stays "lines".
        let mut fig2 = FigureState::new();
        fig2.current_mut().series.push(Series {
            label: String::new(),
            x_data: vec![1.0, 2.0],
            y_data: vec![1.0, 2.0],
            color: SeriesColor::Red,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let div2 = render_figure_plotly_div(&fig2, "plot", Theme::default().colors());
        assert!(
            div2.contains(r#"mode: "lines""#) && !div2.contains("lines+markers"),
            "line-only must stay mode lines:\n{div2}"
        );
    }

    /// Regression: `imagesc` + `hold on` + `quiver` (the electrostatics
    /// notebook pattern). SVG already stretches the heatmap into the
    /// quiver's world coordinates; HTML used to leave `imagesc` on default
    /// cell indices (0..n-1) while the arrows lived in physical units, so
    /// every arrow collapsed into a 1×1 corner of a 100×100 image and
    /// vanished. The heatmap must carry `x`/`y` edges matching the
    /// overlay, and the quiver scatter must follow the heatmap in the
    /// Plotly data array so it paints on top.
    #[test]
    fn imagesc_with_quiver_emits_heatmap_world_xy_then_arrows() {
        let mut fig = FigureState::new();
        let sp = fig.current_mut();
        sp.heatmap = Some(HeatmapData {
            z: vec![
                vec![0.0, 1.0, 2.0],
                vec![3.0, 4.0, 5.0],
                vec![6.0, 7.0, 8.0],
            ],
            colorscale: "viridis".to_string(),
            kind: crate::figure::HeatmapKind::Imagesc,
            ..Default::default()
        });
        // Quiver sample points in [0.1, 0.9] — deliberately far from the
        // default imagesc cell indices 0..2.
        sp.quivers.push(crate::figure::QuiverData {
            x: vec![0.1, 0.5, 0.9],
            y: vec![0.1, 0.5, 0.9],
            u: vec![
                vec![1.0, 0.0, -1.0],
                vec![0.5, 0.0, -0.5],
                vec![0.0, 0.0, 0.0],
            ],
            v: vec![
                vec![0.0, 1.0, 0.0],
                vec![0.0, 0.5, 0.0],
                vec![0.0, 0.0, 0.0],
            ],
            scale: 1.0,
            color: Some(SeriesColor::Cyan),
            title: None,
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());

        let hm = div
            .find(r#"type: "heatmap""#)
            .expect("heatmap trace missing");
        let sc = div
            .find(r#"type: "scatter""#)
            .expect("quiver scatter missing");
        assert!(
            hm < sc,
            "quiver must follow heatmap in the data array so arrows paint on top:\n{div}"
        );

        // Pull the heatmap object that ends at `type: "heatmap"`.
        let hm_obj_start = div[..hm].rfind('{').expect("heatmap object");
        let hm_obj = &div[hm_obj_start..hm];
        assert!(
            hm_obj.contains("x:"),
            "imagesc under a quiver overlay must emit world-coordinate x edges:\n{hm_obj}"
        );
        assert!(
            hm_obj.contains("y:"),
            "imagesc under a quiver overlay must emit world-coordinate y edges:\n{hm_obj}"
        );

        // Edge vectors of length ncols+1 / nrows+1 spanning the quiver
        // sample extent [0.1, 0.9] (matches SVG's stretch-to-overlay).
        assert!(
            hm_obj.contains("x: [0.1,") && hm_obj.contains(",0.9]"),
            "heatmap x edges must span the quiver world x [0.1, 0.9]:\n{hm_obj}"
        );
        assert!(
            hm_obj.contains("y: [0.1,") && hm_obj.contains(",0.9]"),
            "heatmap y edges must span the quiver world y [0.1, 0.9]:\n{hm_obj}"
        );

        // Quiver stroke coordinates must stay in that same world frame
        // (a regression that re-indexed arrows onto cell indices would fail).
        let sc_obj_start = div[..sc].rfind('{').expect("scatter object");
        let sc_obj = &div[sc_obj_start..sc];
        assert!(
            sc_obj.contains("0.1") && sc_obj.contains("0.9"),
            "quiver strokes must remain in world coordinates:\n{sc_obj}"
        );
    }

    #[test]
    fn imagesc_alone_keeps_default_cell_axes() {
        // Without an overlay, imagesc must NOT invent world x/y — Plotly's
        // default cell indices match MATLAB `imagesc(C)`.
        let mut fig = FigureState::new();
        fig.current_mut().heatmap = Some(HeatmapData {
            z: vec![vec![0.0, 1.0], vec![2.0, 3.0]],
            colorscale: "viridis".to_string(),
            kind: crate::figure::HeatmapKind::Imagesc,
            ..Default::default()
        });
        let div = render_figure_plotly_div(&fig, "plot", Theme::default().colors());
        let hm = div.find(r#"type: "heatmap""#).expect("heatmap");
        let hm_obj_start = div[..hm].rfind('{').unwrap();
        let hm_obj = &div[hm_obj_start..hm];
        assert!(
            !hm_obj.contains("x:") && !hm_obj.contains("y:"),
            "bare imagesc must leave Plotly on default cell indices:\n{hm_obj}"
        );
    }
}
