//! Server-side Mermaid diagram rendering via `mermaid-rs-renderer`.
//!
//! Pure-Rust SVG rendering — no browser, no Node, no shell-out. Used by
//! both the HTML renderer (inline `<svg>`) and the LaTeX renderer
//! (`\includegraphics{...}`, after a fixed-argv Inkscape SVG→PDF pass). Output is cached by
//! source and theme hash under `<plot_dir>/.cache/<blake3-hex>.svg` so unchanged diagrams
//! aren't re-rendered.
//!
//! Colours come from the notebook theme ([`mermaid_theme`]): nodes take
//! `bg_secondary` / `border_subtle`, labels `text`, edges `text_dim`. The
//! canvas rectangle is transparent, so a diagram sits on whatever page
//! colour surrounds it. LaTeX passes Latte, since PDF always prints light.
//!
//! Gantt diagrams get extra knobs in [`render_options`]: a 16 px font,
//! a capped label wrap (`GANTT_MAX_LABEL_WIDTH_CHARS` ≈ 40–50 chars) so
//! the timeline keeps a fair share of the width, deterministic
//! `fast_text_metrics`, and `primary_border_color = accent_primary` so
//! section / bar hues stay visible on dark themes. Upstream keeps a
//! fixed row height, so [`expand_gantt_wrapped_rows`] grows vertical
//! spacing when a label wraps onto a second line. Gantt SVGs keep an
//! opaque theme-background canvas (other diagrams clear it) so
//! section-band opacities composite against the page colour in PDF and
//! standalone rasters, not against white.
//!
//! All entry points catch panics from the underlying crate and convert
//! them to `MermaidRenderError` — Mermaid blocks must never panic the
//! notebook render. Failed renders fall back to verbatim source at the
//! call site.

use std::fs;
use std::io;
use std::panic;
use std::path::{Path, PathBuf};

use mermaid_rs_renderer::{LayoutConfig, RenderOptions, Theme};
use rustlab_plot::theme::ThemeColors;

/// Part of every cache key. Bump it when the SVG post-processing or the
/// gantt layout knobs change, so an old cache entry is not reused.
const CACHE_VERSION: &[u8] = b"rustlab-mermaid-gantt-5\0";

/// Gantt task labels wrap at this many characters. The upstream default
/// (22) packs long names onto three-plus lines while row height stays
/// one line. ~40–50 caps the left gutter so the timeline keeps a
/// reasonable share of the width (wrap 120 let labels eat ~75% and
/// clipped the bars). Multi-line rows are expanded in
/// [`expand_gantt_wrapped_rows`]. Host-independent via `fast_text_metrics`.
const GANTT_MAX_LABEL_WIDTH_CHARS: usize = 42;

/// Gantt font size (px). Upstream `Theme::modern` uses 14; task / tick
/// fonts are 0.85× / 0.8× of that, and the chart width is `font_size × 26`.
/// 16 keeps labels readable after the SVG is scaled to the page.
const GANTT_FONT_SIZE: f32 = 16.0;

/// Matches `LayoutConfig::default().label_line_height` — used when
/// expanding rows for wrapped gantt labels.
const GANTT_LABEL_LINE_HEIGHT: f64 = 1.5;

#[derive(Debug)]
pub enum MermaidRenderError {
    /// The renderer returned an error or panicked.
    Render(String),
    /// I/O while reading or writing cache / output files.
    Io(io::Error),
}

impl std::fmt::Display for MermaidRenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MermaidRenderError::Render(msg) => write!(f, "render: {msg}"),
            MermaidRenderError::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl From<io::Error> for MermaidRenderError {
    fn from(e: io::Error) -> Self {
        MermaidRenderError::Io(e)
    }
}

/// Render a Mermaid diagram to SVG in `colors`. Returns the SVG file path
/// under `plot_dir`. Caches by BLAKE3 hash of the source and theme.
///
/// On success: writes `<plot_dir>/diagram-<idx>.svg` and returns its path.
/// The cached SVG lives at `<plot_dir>/.cache/<hash>.svg`.
pub fn render_to_svg_file(
    source: &str,
    plot_dir: &Path,
    diagram_idx: usize,
    colors: &ThemeColors,
) -> Result<PathBuf, MermaidRenderError> {
    let cache_path = ensure_rendered(source, plot_dir, colors)?;
    let target = plot_dir.join(format!("diagram-{diagram_idx}.svg"));
    // Always copy fresh — diagram_idx may have moved between renders even
    // if source hasn't, and copy is cheap relative to render.
    fs::copy(&cache_path, &target)?;
    Ok(target)
}

/// Render a Mermaid diagram to SVG and return the SVG content as a String.
/// Suitable for inline embedding in HTML. Caches by BLAKE3 hash of source and theme.
pub fn render_to_svg_string(
    source: &str,
    plot_dir: &Path,
    colors: &ThemeColors,
) -> Result<String, MermaidRenderError> {
    let cache_path = ensure_rendered(source, plot_dir, colors)?;
    Ok(fs::read_to_string(&cache_path)?)
}

/// Ensure the SVG for `source` exists in the cache; render if needed.
/// Returns the cache file path.
fn ensure_rendered(
    source: &str,
    plot_dir: &Path,
    colors: &ThemeColors,
) -> Result<PathBuf, MermaidRenderError> {
    let cache_dir = plot_dir.join(".cache");
    fs::create_dir_all(&cache_dir)?;

    let options = render_options(source, colors);
    let mut hasher = blake3::Hasher::new();
    hasher.update(CACHE_VERSION);
    hasher.update(source.as_bytes());
    hasher.update(b"\0");
    // Theme + the layout knobs that change gantt label wrapping / size.
    hasher.update(format!("{:?}", options.theme).as_bytes());
    hasher.update(b"\0");
    hasher.update(
        format!(
            "max_label_width_chars={};label_line_height={}",
            options.layout.max_label_width_chars, options.layout.label_line_height
        )
        .as_bytes(),
    );
    let hash = hasher.finalize().to_hex();
    let cache_path = cache_dir.join(format!("{hash}.svg"));

    if let Ok(meta) = fs::metadata(&cache_path) {
        if meta.len() > 0 {
            return Ok(cache_path);
        }
    }

    // Cache miss — render. Catch panics from the upstream crate (0.2.x).
    let raw = render_one(source, options)?;
    // Gantt section bands use translucent fills. Clearing the canvas to
    // `none` makes those bands composite over white in PDF / standalone
    // rasters, which turns light label text unreadably pale on mocha.
    // Keep the theme background for gantt; clear it for other diagrams.
    // Upstream gantt rows do not grow with wrapped labels — expand them
    // and pad the viewBox so bars / tick labels are not clipped.
    let svg = if is_gantt(source) {
        pad_gantt_viewbox(&expand_gantt_wrapped_rows(&raw))
    } else {
        clear_canvas(&raw, &colors.bg)
    };
    let svg = recolor_literals(&svg, &fixed_palette(colors));

    // Atomic write: tmp file then rename.
    let tmp_path = cache_dir.join(format!("{hash}.svg.tmp"));
    fs::write(&tmp_path, &svg)?;
    fs::rename(&tmp_path, &cache_path)?;
    Ok(cache_path)
}

/// One-shot render. `catch_unwind`-protected so a crate panic becomes
/// a clean error rather than tearing down the notebook render.
fn render_one(source: &str, options: RenderOptions) -> Result<String, MermaidRenderError> {
    let src = source.to_string();
    let result = panic::catch_unwind(panic::AssertUnwindSafe(move || {
        mermaid_rs_renderer::render_with_options(&src, options)
    }));
    match result {
        Ok(Ok(svg)) => Ok(svg),
        Ok(Err(e)) => Err(MermaidRenderError::Render(format!("{e}"))),
        Err(_) => Err(MermaidRenderError::Render("renderer panicked".to_string())),
    }
}

/// True when the fence body is a gantt diagram (optional `---` frontmatter,
/// then a `gantt` header). Used to apply gantt-only theme / layout knobs.
pub fn is_gantt(source: &str) -> bool {
    let body = strip_mermaid_frontmatter(source);
    body.lines().any(|line| {
        let t = line.trim();
        t.eq_ignore_ascii_case("gantt") || t.to_ascii_lowercase().starts_with("gantt ")
    })
}

/// Drop a leading `--- … ---` YAML frontmatter block (displayMode, etc.).
fn strip_mermaid_frontmatter(source: &str) -> &str {
    let trimmed = source.trim_start();
    if !trimmed.starts_with("---") {
        return source;
    }
    let after_open = &trimmed[3..];
    let after_open = after_open.strip_prefix('\r').unwrap_or(after_open);
    let after_open = after_open.strip_prefix('\n').unwrap_or(after_open);
    match after_open.find("\n---") {
        Some(i) => {
            let rest = &after_open[i + 4..];
            let rest = rest.strip_prefix('\r').unwrap_or(rest);
            rest.strip_prefix('\n').unwrap_or(rest)
        }
        None => source,
    }
}

/// Theme + layout for one diagram. Gantt gets a larger font, a capped
/// label wrap (~40–50 chars), fast text metrics, and a saturated
/// `primary_border_color` (the gantt palette / section hues are derived
/// from it — `border_subtle` is too dark on mocha).
pub fn render_options(source: &str, colors: &ThemeColors) -> RenderOptions {
    let gantt = is_gantt(source);
    let mut theme = mermaid_theme(colors);
    let mut layout = LayoutConfig::default();
    if gantt {
        theme.font_size = GANTT_FONT_SIZE;
        // Section / task bars: hue-shifted from this colour. Accents stay
        // readable on both light and dark page backgrounds.
        theme.primary_border_color = colors.accent_primary.to_string();
        layout.max_label_width_chars = GANTT_MAX_LABEL_WIDTH_CHARS;
        // Deterministic wrap / gutter across CI hosts: do not depend on
        // whichever system font fontdb picks for "Inter, …".
        layout.fast_text_metrics = true;
    }
    RenderOptions { theme, layout }
}

/// The renderer's colours from notebook theme roles. Fonts, sizes, and the
/// git-graph palette stay the renderer's own (gantt overrides size / the
/// border colour used as its series base in [`render_options`]).
pub fn mermaid_theme(c: &ThemeColors) -> Theme {
    let s = |v: &str| v.to_string();
    let series = [
        &c.accent_primary,
        &c.accent_secondary,
        &c.accent_tertiary,
        &c.syn_function,
        &c.syn_string,
        &c.syn_number,
        &c.syn_keyword,
        &c.error_text,
        &c.cm_note_border,
        &c.dx_add_bar,
        &c.dx_mod_bar,
        &c.syn_operator,
    ];
    Theme {
        primary_color: s(&c.bg_secondary),
        primary_text_color: s(&c.text),
        primary_border_color: s(&c.border_subtle),
        line_color: s(&c.text_dim),
        secondary_color: s(&c.inline_code_bg),
        tertiary_color: s(&c.bg),
        // `background` is also the knockout colour (state end rings, pie
        // slice gaps), so it stays the page colour; `clear_canvas` then
        // makes only the canvas rectangle transparent.
        background: s(&c.bg),
        edge_label_background: s(&c.bg),
        cluster_background: s(&c.bg),
        cluster_border: s(&c.border),
        sequence_actor_fill: s(&c.bg_secondary),
        sequence_actor_border: s(&c.border_subtle),
        sequence_actor_line: s(&c.text_dim),
        sequence_note_fill: s(&c.inline_code_bg),
        sequence_note_border: s(&c.accent_secondary),
        sequence_activation_fill: s(&c.border),
        sequence_activation_border: s(&c.border_subtle),
        text_color: s(&c.text),
        pie_colors: series.map(|v| s(v)),
        pie_title_text_color: s(&c.text),
        pie_section_text_color: s(&c.bg),
        pie_legend_text_color: s(&c.text),
        pie_stroke_color: s(&c.bg),
        pie_outer_stroke_color: s(&c.border_subtle),
        ..Theme::modern()
    }
}

/// Colours the renderer writes as literals instead of reading from
/// [`Theme`], with their theme replacements. Pale fills (timeline events,
/// quadrant backgrounds, mindmap nodes) become an accent at a fifth over
/// `bg`, so labels in `text` keep 4.5:1; light grid lines become
/// `border_subtle`, the radar axis `text_dim`, quadrant labels `text`.
/// Saturated series colours (gantt bar HSL fills from
/// [`render_options`], sankey, xychart) and white / near-black text painted
/// onto those bars are left alone.
fn fixed_palette(c: &ThemeColors) -> Vec<(&'static str, String)> {
    let tint = |accent: &str, amount: f64| {
        rustlab_plot::theme::blend_srgb(accent, &c.bg, amount)
            .map(|hex| format!("#{hex}"))
            .unwrap_or_else(|| c.bg_secondary.to_string())
    };
    vec![
        ("#ECECFF", tint(&c.accent_primary, 0.2)),
        ("#FFE6CC", tint(&c.accent_secondary, 0.2)),
        ("#D5E8D4", tint(&c.dx_add_bar, 0.2)),
        ("#F8CECC", tint(&c.error_text, 0.2)),
        ("#FFF2CC", tint(&c.syn_number, 0.2)),
        ("#E1D5E7", tint(&c.accent_tertiary, 0.2)),
        ("#f1f1ff", tint(&c.accent_primary, 0.15)),
        ("#f6f6ff", tint(&c.accent_primary, 0.1)),
        ("#fbfbff", tint(&c.accent_primary, 0.05)),
        ("#E2E8F0", c.border_subtle.to_string()),
        ("#c7c7f1", c.border_subtle.to_string()),
        ("#DEDEDE", c.border_subtle.to_string()),
        ("#333333", c.text_dim.to_string()),
        ("#131300", c.text.to_string()),
    ]
}

/// Replace each fixed literal `="#…"` attribute value in one pass, so a
/// replacement is never itself replaced.
fn recolor_literals(svg: &str, palette: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("=\"#") {
        out.push_str(&rest[..i + 2]);
        rest = &rest[i + 2..];
        let end = rest[1..].find('"').map_or(rest.len(), |e| e + 1);
        let value = &rest[..end];
        match palette.iter().find(|(lit, _)| *lit == value) {
            Some((_, new)) => out.push_str(new),
            None => out.push_str(value),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Make the renderer's canvas rectangles transparent: `<rect>` tags whose
/// only attributes are `x`, `y`, `width`, `height` and `fill = bg`. Every
/// other shape keeps `bg` (edge-label backings, knockouts).
fn clear_canvas(svg: &str, bg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find("<rect ") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..=end];
        out.push_str(&canvas_to_none(tag, bg).unwrap_or_else(|| tag.to_string()));
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn canvas_to_none(tag: &str, bg: &str) -> Option<String> {
    let body = tag.strip_prefix("<rect")?.strip_suffix("/>")?;
    let mut names = Vec::new();
    let mut fill = None;
    let mut attrs = body.trim();
    while !attrs.is_empty() {
        let eq = attrs.find("=\"")?;
        let name = attrs[..eq].trim();
        let value_end = eq + 2 + attrs[eq + 2..].find('"')?;
        if name == "fill" {
            fill = Some(&attrs[eq + 2..value_end]);
        }
        names.push(name);
        attrs = attrs[value_end + 1..].trim_start();
    }
    names.sort_unstable();
    let fill = fill?;
    let canvas = names == ["fill", "height", "width", "x", "y"] && fill.eq_ignore_ascii_case(bg);
    canvas.then(|| tag.replacen(&format!("fill=\"{fill}\""), "fill=\"none\"", 1))
}

/// Upstream gantt layout uses a fixed `row_height = font_size × 1.5` and
/// never grows it for multi-line task labels. After wrapping at
/// [`GANTT_MAX_LABEL_WIDTH_CHARS`], expand vertical spacing so wrapped
/// labels do not collide, and grow the SVG height / viewBox.
fn expand_gantt_wrapped_rows(svg: &str) -> String {
    #[derive(Clone, Debug)]
    struct TaskLabel {
        /// Row centre reconstructed from the text `y` and line count.
        center: f64,
        n_lines: usize,
        font_size: f64,
        x: f64,
    }

    let mut labels: Vec<TaskLabel> = Vec::new();
    let mut rest = svg;
    while let Some(i) = rest.find("<text ") {
        let tag_end = match rest[i..].find('>') {
            Some(e) => i + e,
            None => break,
        };
        let tag = &rest[i..=tag_end];
        let after = &rest[tag_end + 1..];
        let content_end = after.find("</text>").unwrap_or(0);
        let content = &after[..content_end];
        rest = &after[content_end..];

        if !tag.contains("text-anchor=\"start\"") {
            continue;
        }
        // In-bar labels use middle anchor; compact mode places some
        // start-anchored labels beside bars (larger x). Task-column
        // labels are the left gutter cluster collected below.
        let Some(x) = svg_attr_f64(tag, "x") else { continue };
        let Some(y_attr) = svg_attr_f64(tag, "y") else { continue };
        let font_size = svg_attr_f64(tag, "font-size").unwrap_or(GANTT_FONT_SIZE as f64);
        let n_lines = content.matches("<tspan ").count().max(1);
        let total_h = n_lines as f64 * font_size * GANTT_LABEL_LINE_HEIGHT;
        // text_block_svg: start_y = center - total_h/2 + font_size
        let center = y_attr + total_h / 2.0 - font_size;
        labels.push(TaskLabel {
            center,
            n_lines,
            font_size,
            x,
        });
    }

    if labels.is_empty() {
        return svg.to_string();
    }

    // Task column = the start-anchored x-cluster with the most labels
    // (tasks outnumber section headers). Prefer the rightmost cluster
    // when two share the same count (sections sit further left).
    let mut clusters: Vec<(i64, Vec<usize>)> = Vec::new();
    for (idx, lab) in labels.iter().enumerate() {
        let key = (lab.x * 2.0).round() as i64; // 0.5 px bins
        if let Some(c) = clusters.iter_mut().find(|(k, _)| *k == key) {
            c.1.push(idx);
        } else {
            clusters.push((key, vec![idx]));
        }
    }
    clusters.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(b.0.cmp(&a.0)));
    let task_idxs = &clusters[0].1;
    let mut task_labels: Vec<TaskLabel> = task_idxs.iter().map(|&i| labels[i].clone()).collect();
    task_labels.sort_by(|a, b| a.center.partial_cmp(&b.center).unwrap());

    if !task_labels.iter().any(|l| l.n_lines > 1) {
        return svg.to_string();
    }

    let heights: Vec<f64> = task_labels
        .iter()
        .map(|l| {
            (l.n_lines as f64 * l.font_size * GANTT_LABEL_LINE_HEIGHT)
                .max(l.font_size * 1.5) // at least one default row
        })
        .collect();

    let margin = 4.0;
    let mut new_centers = vec![task_labels[0].center];
    for i in 1..task_labels.len() {
        let natural = task_labels[i].center - task_labels[i - 1].center;
        let needed = (heights[i - 1] + heights[i]) / 2.0 + margin;
        new_centers.push(new_centers[i - 1] + natural.max(needed));
    }

    let extra = new_centers.last().copied().unwrap_or(0.0)
        - task_labels.last().map(|l| l.center).unwrap_or(0.0);
    if extra < 0.5 {
        return svg.to_string();
    }

    let old_centers: Vec<f64> = task_labels.iter().map(|l| l.center).collect();
    let map_y = |y: f64| -> f64 {
        if old_centers.is_empty() {
            return y;
        }
        if y <= old_centers[0] {
            return y + (new_centers[0] - old_centers[0]);
        }
        for i in 0..old_centers.len() - 1 {
            if y <= old_centers[i + 1] {
                let span = old_centers[i + 1] - old_centers[i];
                let t = if span.abs() < 1e-9 {
                    0.0
                } else {
                    (y - old_centers[i]) / span
                };
                return new_centers[i] + t * (new_centers[i + 1] - new_centers[i]);
            }
        }
        y + (new_centers[new_centers.len() - 1] - old_centers[old_centers.len() - 1])
    };

    remap_gantt_svg_y(svg, &map_y)
}

/// Rewrite vertical coordinates through `map_y`, growing rect heights from
/// mapped top/bottom and updating `height` / `viewBox` on the root `<svg>`.
fn remap_gantt_svg_y(svg: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let mut out = String::with_capacity(svg.len() + 64);
    let mut rest = svg;
    while let Some(rel) = rest.find('<') {
        out.push_str(&rest[..rel]);
        rest = &rest[rel..];
        let Some(end) = rest.find('>') else {
            out.push_str(rest);
            return out;
        };
        let tag = &rest[..=end];
        rest = &rest[end + 1..];

        if tag.starts_with("<svg ") || tag.starts_with("<?xml") {
            // Handled below for <svg …>; pass <?xml through.
            if tag.starts_with("<svg ") {
                out.push_str(&remap_svg_root(tag, map_y));
            } else {
                out.push_str(tag);
            }
            continue;
        }
        if tag.starts_with("<rect ") {
            out.push_str(&remap_rect_y(tag, map_y));
        } else if tag.starts_with("<line ") {
            out.push_str(&remap_line_y(tag, map_y));
        } else if tag.starts_with("<polygon ") {
            out.push_str(&remap_polygon_y(tag, map_y));
        } else if tag.starts_with("<text ") {
            out.push_str(&remap_text_y(tag, map_y));
        } else {
            out.push_str(tag);
        }
    }
    out.push_str(rest);
    out
}

fn remap_svg_root(tag: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let mut t = tag.to_string();
    if let Some(h) = svg_attr_f64(tag, "height") {
        let new_h = map_y(h).max(h);
        t = replace_attr(&t, "height", &format!("{new_h:.2}"));
    }
    if let Some(vb) = svg_attr_str(tag, "viewBox") {
        let parts: Vec<&str> = vb.split_whitespace().collect();
        if parts.len() == 4 {
            if let (Ok(w), Ok(h)) = (parts[2].parse::<f64>(), parts[3].parse::<f64>()) {
                let new_h = map_y(h).max(h);
                t = replace_attr(&t, "viewBox", &format!("0 0 {w:.2} {new_h:.2}"));
            }
        }
    }
    t
}

fn remap_rect_y(tag: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let Some(y) = svg_attr_f64(tag, "y") else {
        return tag.to_string();
    };
    let Some(h) = svg_attr_f64(tag, "height") else {
        return tag.to_string();
    };
    let new_y = map_y(y);
    let new_h = (map_y(y + h) - new_y).max(0.0);
    let mut t = replace_attr(tag, "y", &format!("{new_y:.2}"));
    t = replace_attr(&t, "height", &format!("{new_h:.2}"));
    t
}

fn remap_line_y(tag: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let mut t = tag.to_string();
    if let Some(y1) = svg_attr_f64(tag, "y1") {
        t = replace_attr(&t, "y1", &format!("{:.2}", map_y(y1)));
    }
    if let Some(y2) = svg_attr_f64(tag, "y2") {
        t = replace_attr(&t, "y2", &format!("{:.2}", map_y(y2)));
    }
    t
}

fn remap_text_y(tag: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let Some(y) = svg_attr_f64(tag, "y") else {
        return tag.to_string();
    };
    replace_attr(tag, "y", &format!("{:.2}", map_y(y)))
}

fn remap_polygon_y(tag: &str, map_y: &dyn Fn(f64) -> f64) -> String {
    let Some(points) = svg_attr_str(tag, "points") else {
        return tag.to_string();
    };
    let mut mapped = String::with_capacity(points.len() + 8);
    for (i, pair) in points.split_whitespace().enumerate() {
        if i > 0 {
            mapped.push(' ');
        }
        let mut xy = pair.split(',');
        let (Some(xs), Some(ys)) = (xy.next(), xy.next()) else {
            mapped.push_str(pair);
            continue;
        };
        if let (Ok(x), Ok(y)) = (xs.parse::<f64>(), ys.parse::<f64>()) {
            mapped.push_str(&format!("{x:.2},{:.2}", map_y(y)));
        } else {
            mapped.push_str(pair);
        }
    }
    replace_attr(tag, "points", &mapped)
}

/// Grow the SVG width / viewBox when a bar, bar label, or axis tick would
/// otherwise sit past the right edge (half a tick label past `chart_right`).
fn pad_gantt_viewbox(svg: &str) -> String {
    let (vb_w, vb_h) = match svg_viewbox_size(svg) {
        Some(v) => v,
        None => return svg.to_string(),
    };

    let mut max_x = 0.0_f64;
    // Task bars.
    let mut rest = svg;
    while let Some(i) = rest.find("<rect ") {
        let rest2 = &rest[i..];
        let Some(end) = rest2.find('>') else { break };
        let tag = &rest2[..=end];
        rest = &rest2[end + 1..];
        if !tag.contains("rx=\"3\"") {
            continue;
        }
        if let (Some(x), Some(w)) = (svg_attr_f64(tag, "x"), svg_attr_f64(tag, "width")) {
            max_x = max_x.max(x + w);
        }
    }
    // Tick / bar labels (middle-anchored text): estimate half-width from
    // character count × 0.56 × font-size (same factor as fast metrics).
    rest = svg;
    while let Some(i) = rest.find("<text ") {
        let tag_end = match rest[i..].find('>') {
            Some(e) => i + e,
            None => break,
        };
        let tag = &rest[i..=tag_end];
        let after = &rest[tag_end + 1..];
        let content_end = after.find("</text>").unwrap_or(0);
        let content = &after[..content_end];
        rest = &after[content_end..];
        if !tag.contains("text-anchor=\"middle\"") {
            continue;
        }
        let Some(x) = svg_attr_f64(tag, "x") else { continue };
        let font = svg_attr_f64(tag, "font-size").unwrap_or(12.0);
        let plain: String = content
            .split("<tspan ")
            .enumerate()
            .map(|(i, chunk)| {
                if i == 0 {
                    chunk.to_string()
                } else {
                    chunk.find('>').map(|e| &chunk[e + 1..]).unwrap_or("").to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("");
        let plain = plain.replace("</tspan>", "");
        let nchars = plain.chars().filter(|c| !c.is_whitespace() || *c == ' ').count();
        // Include spaces: count all chars except tags (already stripped).
        let nchars = plain.chars().count().max(nchars);
        let half = nchars as f64 * font * 0.56 / 2.0;
        max_x = max_x.max(x + half);
    }
    // Vertical grid lines at tick.x also mark the chart right edge.
    rest = svg;
    while let Some(i) = rest.find("<line ") {
        let rest2 = &rest[i..];
        let Some(end) = rest2.find('>') else { break };
        let tag = &rest2[..=end];
        rest = &rest2[end + 1..];
        if let (Some(x1), Some(x2)) = (svg_attr_f64(tag, "x1"), svg_attr_f64(tag, "x2")) {
            if (x1 - x2).abs() < 0.5 {
                max_x = max_x.max(x1);
            }
        }
    }

    let pad = 8.0;
    let need = max_x + pad;
    if need <= vb_w + 0.5 {
        return svg.to_string();
    }

    // Touch only the root <svg …> tag (not every rect's width).
    let Some(svg_i) = svg.find("<svg ") else {
        return svg.to_string();
    };
    let Some(rel_end) = svg[svg_i..].find('>') else {
        return svg.to_string();
    };
    let tag_end = svg_i + rel_end;
    let tag = &svg[svg_i..=tag_end];
    let mut new_tag = replace_attr(tag, "width", &format!("{need:.2}"));
    new_tag = replace_attr(&new_tag, "viewBox", &format!("0 0 {need:.2} {vb_h:.2}"));
    let mut out = String::with_capacity(svg.len() + 16);
    out.push_str(&svg[..svg_i]);
    out.push_str(&new_tag);
    out.push_str(&svg[tag_end + 1..]);
    out
}

fn svg_viewbox_size(svg: &str) -> Option<(f64, f64)> {
    let i = svg.find("viewBox=\"")?;
    let start = i + "viewBox=\"".len();
    let end = start + svg[start..].find('"')?;
    let parts: Vec<&str> = svg[start..end].split_whitespace().collect();
    if parts.len() != 4 {
        return None;
    }
    Some((parts[2].parse().ok()?, parts[3].parse().ok()?))
}

fn svg_attr_f64(tag: &str, name: &str) -> Option<f64> {
    svg_attr_str(tag, name)?.parse().ok()
}

fn svg_attr_str(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = tag.find(&key)?;
    let rest = &tag[i + key.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn replace_attr(tag: &str, name: &str, value: &str) -> String {
    let key = format!("{name}=\"");
    if let Some(i) = tag.find(&key) {
        let start = i + key.len();
        if let Some(rel) = tag[start..].find('"') {
            let end = start + rel;
            let mut out = String::with_capacity(tag.len() + value.len());
            out.push_str(&tag[..start]);
            out.push_str(value);
            out.push_str(&tag[end..]);
            return out;
        }
    }
    tag.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlab_plot::theme::Theme;

    fn tmp_dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!(
            "rustlab_mermaid_{}_{}_{}",
            std::process::id(),
            tag,
            blake3::hash(tag.as_bytes()).to_hex().as_str()
        ));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn renders_simple_flowchart() {
        let dir = tmp_dir("simple");
        let svg = render_to_svg_string("flowchart LR\n  A --> B\n", &dir, mocha()).unwrap();
        assert!(
            svg.starts_with("<?xml") || svg.starts_with("<svg"),
            "expected SVG, got {:?}",
            &svg[..svg.len().min(80)]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_hit_returns_same_content() {
        let dir = tmp_dir("hit");
        let src = "flowchart LR\n  X --> Y\n";
        let a = render_to_svg_string(src, &dir, mocha()).unwrap();
        let b = render_to_svg_string(src, &dir, mocha()).unwrap();
        assert_eq!(a, b);
        // Confirm exactly one cache entry exists for this source.
        let cache = dir.join(".cache");
        let count = fs::read_dir(&cache).unwrap().count();
        assert_eq!(count, 1, "expected exactly one cache file, got {count}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_miss_on_source_change() {
        let dir = tmp_dir("miss");
        let _ = render_to_svg_string("flowchart LR\n  A --> B\n", &dir, mocha()).unwrap();
        let _ = render_to_svg_string("flowchart LR\n  A --> C\n", &dir, mocha()).unwrap();
        let cache = dir.join(".cache");
        let count = fs::read_dir(&cache).unwrap().count();
        assert_eq!(count, 2, "expected two distinct cache files, got {count}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn renderer_error_returns_err_no_panic() {
        let dir = tmp_dir("err");
        // Empty source / unsupported diagram type. Either returns Err or
        // produces a degenerate SVG — both acceptable. The test only
        // requires no panic.
        let _ = render_to_svg_string("@@@ not a diagram @@@", &dir, mocha());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn svg_output_has_no_script_tags() {
        let dir = tmp_dir("noscript");
        let svg = render_to_svg_string("flowchart LR\n  A --> B\n", &dir, mocha()).unwrap();
        assert!(!svg.contains("<script"), "SVG must not contain <script>");
        assert!(!svg.contains("onclick="), "SVG must not contain onclick=");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_to_svg_file_writes_diagram_n() {
        let dir = tmp_dir("file");
        let path = render_to_svg_file("flowchart LR\n  A --> B\n", &dir, 3, mocha()).unwrap();
        assert_eq!(path, dir.join("diagram-3.svg"));
        assert!(path.exists());
        assert!(fs::metadata(&path).unwrap().len() > 0);
        let _ = fs::remove_dir_all(&dir);
    }

    const FLOW: &str = "flowchart LR\n  A[text] --> B[tokens] --> C[ids]\n";

    fn mocha() -> &'static ThemeColors {
        Theme::Mocha.colors()
    }

    fn latte() -> &'static ThemeColors {
        Theme::Latte.colors()
    }

    /// Every `fill="…"` / `stroke="…"` value in the SVG, lowercased.
    fn paint_values(svg: &str, attr: &str) -> Vec<String> {
        let needle = format!(" {attr}=\"");
        svg.match_indices(&needle)
            .map(|(i, _)| {
                let rest = &svg[i + needle.len()..];
                rest[..rest.find('"').unwrap()].to_ascii_lowercase()
            })
            .collect()
    }

    /// The `<rect …/>` tags of the SVG.
    fn rects(svg: &str) -> Vec<&str> {
        svg.match_indices("<rect ")
            .map(|(i, _)| {
                let rest = &svg[i..];
                &rest[..rest.find('>').unwrap() + 1]
            })
            .collect()
    }

    fn assert_themed_flowchart(svg: &str, c: &ThemeColors) {
        let lower = svg.to_ascii_lowercase();
        assert!(!lower.contains("#ffffff") || c.bg.eq_ignore_ascii_case("#ffffff"));
        for stock in ["#f8fafc", "#0f172a", "#64748b", "#94a3b8"] {
            assert!(!lower.contains(stock), "stock colour {stock} left in {svg}");
        }
        let canvas = rects(svg)[0];
        assert!(
            canvas.contains("fill=\"none\""),
            "canvas not transparent: {canvas}"
        );
        let node = rects(svg)
            .into_iter()
            .find(|r| r.contains("rx=\"3\""))
            .unwrap_or_else(|| panic!("no node rect in {svg}"));
        assert!(
            node.contains(&format!("fill=\"{}\"", c.bg_secondary)),
            "node fill is not bg_secondary {}: {node}",
            c.bg_secondary
        );
        assert!(
            node.contains(&format!("stroke=\"{}\"", c.border_subtle)),
            "node stroke is not border_subtle {}: {node}",
            c.border_subtle
        );
        let fills = paint_values(svg, "fill");
        assert!(
            fills.contains(&c.text.to_ascii_lowercase()),
            "no text-coloured label"
        );
        let strokes = paint_values(svg, "stroke");
        assert!(
            strokes.contains(&c.text_dim.to_ascii_lowercase()),
            "edges not text_dim"
        );
    }

    #[test]
    fn mocha_has_no_white_canvas_and_uses_theme_roles() {
        let dir = tmp_dir("mocha");
        let svg = render_to_svg_string(FLOW, &dir, mocha()).unwrap();
        assert_themed_flowchart(&svg, mocha());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn latte_uses_theme_roles() {
        let dir = tmp_dir("latte");
        let svg = render_to_svg_string(FLOW, &dir, latte()).unwrap();
        assert_themed_flowchart(&svg, latte());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn theme_file_colours_reach_the_diagram() {
        let dir = tmp_dir("theme-file");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("brand.toml");
        fs::write(
            &path,
            "inherits = \"mocha\"\n[colors]\nbg_secondary = \"#102030\"\nborder_subtle = \"#405060\"\ntext = \"#e0e8f0\"\ntext_dim = \"#a0b0c0\"\n",
        )
        .unwrap();
        let loaded = crate::theme_file::load_path(&path, &Default::default()).unwrap();
        let c = &loaded.theme.colors;
        assert_eq!(c.bg_secondary, "#102030");
        let svg = render_to_svg_string(FLOW, &dir, c).unwrap();
        assert_themed_flowchart(&svg, c);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_is_keyed_by_theme() {
        let dir = tmp_dir("theme-key");
        let a = render_to_svg_string(FLOW, &dir, mocha()).unwrap();
        let b = render_to_svg_string(FLOW, &dir, latte()).unwrap();
        assert_ne!(a, b, "latte reused the mocha cache entry");
        assert_eq!(fs::read_dir(dir.join(".cache")).unwrap().count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_bare_canvas_rects_turn_transparent() {
        let svg = "<svg><rect x=\"0\" y=\"0\" width=\"5\" height=\"5\" fill=\"#1e1e2e\"/>\
                   <rect x=\"1\" y=\"1\" width=\"2\" height=\"2\" rx=\"2\" ry=\"2\" fill=\"#1e1e2e\" stroke=\"none\"/>\
                   <circle r=\"2\" fill=\"#1e1e2e\"/></svg>";
        let out = clear_canvas(svg, "#1e1e2e");
        assert_eq!(
            rects(&out)[0],
            "<rect x=\"0\" y=\"0\" width=\"5\" height=\"5\" fill=\"none\"/>"
        );
        assert!(
            rects(&out)[1].contains("fill=\"#1e1e2e\""),
            "label backing changed"
        );
        assert!(
            out.contains("<circle r=\"2\" fill=\"#1e1e2e\"/>"),
            "knockout changed"
        );
    }

    const FIXED_LITERALS: [&str; 15] = [
        "#ECECFF", "#FFE6CC", "#D5E8D4", "#F8CECC", "#FFF2CC", "#E1D5E7", "#f1f1ff", "#f6f6ff",
        "#fbfbff", "#E2E8F0", "#c7c7f1", "#DEDEDE", "#333333", "#131300", "#FFFFFF",
    ];

    #[test]
    fn fixed_light_palettes_follow_every_builtin_theme() {
        let src = "timeline\n  title T\n  2024 : a\n  2025 : b\n  2026 : c\n";
        let quad = "quadrantChart\n  x-axis Low --> High\n  y-axis Low --> High\n  A: [0.3, 0.6]\n";
        for name in ["mocha", "macchiato", "frappe", "latte"] {
            let c = rustlab_plot::theme::theme_colors(name).unwrap();
            let dir = tmp_dir(&format!("fixed-{name}"));
            for diagram in [src, quad] {
                let svg = render_to_svg_string(diagram, &dir, c).unwrap();
                for lit in FIXED_LITERALS {
                    assert!(!svg.contains(&format!("=\"{lit}\"")), "{name}: {lit} left");
                }
            }
            for (_, fill) in fixed_palette(c) {
                if fill == c.border_subtle || fill == c.text_dim || fill == c.text {
                    continue;
                }
                let ratio = rustlab_plot::theme::contrast_ratio(&c.text, &fill).unwrap();
                assert!(ratio >= 4.5, "{name}: text on {fill} is {ratio:.2}:1");
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn sequence_diagram_has_no_stock_colours() {
        let dir = tmp_dir("seq");
        let src = "sequenceDiagram\n  Alice->>Bob: hi\n  Note right of Bob: hm\n";
        let svg = render_to_svg_string(src, &dir, mocha())
            .unwrap()
            .to_ascii_lowercase();
        for stock in [
            "#ffffff", "#f8fafc", "#0f172a", "#64748b", "#94a3b8", "#fff7ed", "#fdba74",
        ] {
            assert!(
                !svg.contains(stock),
                "stock colour {stock} left in sequence diagram"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    const GANTT_LONG: &str = "gantt\n\
    title Project Schedule\n\
    dateFormat YYYY-MM-DD\n\
    section Design\n\
    Spec draft           :done,    des1, 2024-01-01, 2024-01-10\n\
    Review with stakeholders :active, des2, after des1, 5d\n\
    Final design approved    :milestone, m1, after des2, 0d\n\
    section Implementation\n\
    Core engine work         :crit,  imp1, after m1, 14d\n\
    Very long task name that describes the entire subsystem integration :imp2, after imp1, 7d\n\
    Short bar              :imp3, 2024-02-01, 1d\n\
    section Testing\n\
    Unit tests             :test1, after imp2, 5d\n\
    Integration suite      :test2, after test1, 10d\n\
    Ship                   :milestone, m2, after test2, 0d\n";

    #[test]
    fn is_gantt_detects_header_and_frontmatter() {
        assert!(is_gantt("gantt\n  title T\n"));
        assert!(is_gantt("---\ndisplayMode: compact\n---\ngantt\n  title T\n"));
        assert!(!is_gantt("flowchart LR\n  A --> B\n"));
        assert!(!is_gantt("timeline\n  title T\n"));
    }

    #[test]
    fn gantt_options_widen_labels_and_use_accent() {
        let opts = render_options(GANTT_LONG, mocha());
        assert_eq!(opts.layout.max_label_width_chars, GANTT_MAX_LABEL_WIDTH_CHARS);
        assert!((opts.theme.font_size - GANTT_FONT_SIZE).abs() < f32::EPSILON);
        assert_eq!(opts.theme.primary_border_color, mocha().accent_primary);
        assert!(
            opts.layout.fast_text_metrics,
            "gantt must use fast text metrics for host-independent wrapping"
        );
        // Non-gantt keeps the flowchart defaults.
        let flow = render_options(FLOW, mocha());
        assert_eq!(flow.layout.max_label_width_chars, 22);
        assert_eq!(flow.theme.primary_border_color, mocha().border_subtle);
        assert!(!flow.layout.fast_text_metrics);
    }

    #[test]
    fn gantt_long_label_wraps_without_overlap_on_mocha() {
        let dir = tmp_dir("gantt-long");
        let svg = render_to_svg_string(GANTT_LONG, &dir, mocha()).unwrap();
        // Long name wraps onto two tspans under the ~40–50 char cap.
        let tspan_hits: Vec<&str> = svg
            .split("<tspan ")
            .skip(1)
            .filter(|chunk| chunk.contains("Very long") || chunk.contains("subsystem"))
            .collect();
        assert!(
            tspan_hits.len() >= 2 && tspan_hits.len() <= 3,
            "long label should wrap onto 2–3 tspans, got {}",
            tspan_hits.len()
        );
        assert!(
            tspan_hits.iter().any(|c| c.contains("Very long")),
            "missing first line of long label"
        );
        // The wrapped label's neighbours must leave room for both lines
        // (expand_gantt_wrapped_rows). Single-line rows stay at ~24 px.
        let (wrap_y, wrap_lines, neighbors) = gantt_wrapped_label_clearance(&svg, "Very long");
        assert!(
            wrap_lines >= 2,
            "expected wrapped label with ≥2 lines, got {wrap_lines}"
        );
        assert!(
            !neighbors.is_empty(),
            "wrapped label at y={wrap_y} has no task-column neighbours"
        );
        for (ny, gap) in &neighbors {
            assert!(
                *gap >= 36.0,
                "gap {gap:.1} between wrapped label (y={wrap_y}) and neighbour y={ny} \
                 too small — lines would overlap"
            );
        }
        assert!(
            svg.contains("font-size=\"16\"") || svg.contains("font-size=\"16.00\""),
            "expected title/base font 16, got SVG without it"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Find the wrapped task-column label containing `frag`, and return
    /// `(y, n_lines, neighbour_ys_with_gap)`.
    fn gantt_wrapped_label_clearance(
        svg: &str,
        frag: &str,
    ) -> (f64, usize, Vec<(f64, f64)>) {
        let mut column_x: Option<f64> = None;
        let mut wrap_y: Option<f64> = None;
        let mut wrap_lines = 0usize;
        let mut rest = svg;
        while let Some(i) = rest.find("<text ") {
            let tag_end = match rest[i..].find('>') {
                Some(e) => i + e,
                None => break,
            };
            let tag = &rest[i..=tag_end];
            let after = &rest[tag_end + 1..];
            let content_end = after.find("</text>").unwrap_or(0);
            let content = &after[..content_end];
            rest = &after[content_end..];
            if content.contains(frag) {
                column_x = attr(tag, "x").and_then(|s| s.parse().ok());
                wrap_y = attr(tag, "y").and_then(|s| s.parse().ok());
                wrap_lines = content.matches("<tspan ").count().max(1);
                break;
            }
        }
        let (Some(col), Some(wy)) = (column_x, wrap_y) else {
            return (0.0, 0, Vec::new());
        };
        let mut ys: Vec<f64> = Vec::new();
        let mut rest = svg;
        while let Some(i) = rest.find("<text ") {
            let tag_end = match rest[i..].find('>') {
                Some(e) => i + e,
                None => break,
            };
            let tag = &rest[i..=tag_end];
            rest = &rest[tag_end + 1..];
            if !tag.contains("text-anchor=\"start\"") {
                continue;
            }
            let Some(x) = attr(tag, "x").and_then(|s| s.parse::<f64>().ok()) else {
                continue;
            };
            if (x - col).abs() > 1.0 {
                continue;
            }
            if let Some(y) = attr(tag, "y").and_then(|s| s.parse().ok()) {
                ys.push(y);
            }
        }
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        // Immediate prev/next in the sorted task column.
        let mut neighbors = Vec::new();
        if let Some(i) = ys.iter().position(|y| (*y - wy).abs() < 0.5) {
            if i > 0 {
                neighbors.push((ys[i - 1], wy - ys[i - 1]));
            }
            if i + 1 < ys.len() {
                neighbors.push((ys[i + 1], ys[i + 1] - wy));
            }
        }
        (wy, wrap_lines, neighbors)
    }

    #[test]
    fn gantt_viewbox_contains_bars_and_ticks_with_timeline_share() {
        let dir = tmp_dir("gantt-viewbox");
        let svg = render_to_svg_string(GANTT_LONG, &dir, mocha()).unwrap();
        let (vb_w, vb_h) =
            svg_viewbox_size(&svg).expect("gantt SVG must have a viewBox");
        assert!(vb_w > 0.0 && vb_h > 0.0, "empty viewBox");

        // Every task bar (rx=3) must lie inside the viewBox.
        let mut bar_left = f64::INFINITY;
        let mut bar_right = 0.0_f64;
        let mut rest = svg.as_str();
        while let Some(i) = rest.find("<rect ") {
            let rest2 = &rest[i..];
            let Some(end) = rest2.find('>') else { break };
            let tag = &rest2[..=end];
            rest = &rest2[end + 1..];
            if !tag.contains("rx=\"3\"") {
                continue;
            }
            let x: f64 = attr(tag, "x").and_then(|s| s.parse().ok()).unwrap();
            let w: f64 = attr(tag, "width").and_then(|s| s.parse().ok()).unwrap();
            let y: f64 = attr(tag, "y").and_then(|s| s.parse().ok()).unwrap();
            let h: f64 = attr(tag, "height").and_then(|s| s.parse().ok()).unwrap();
            assert!(
                x >= -0.5 && x + w <= vb_w + 0.5,
                "bar x={x} w={w} outside viewBox width {vb_w}"
            );
            assert!(
                y >= -0.5 && y + h <= vb_h + 0.5,
                "bar y={y} h={h} outside viewBox height {vb_h}"
            );
            bar_left = bar_left.min(x);
            bar_right = bar_right.max(x + w);
        }
        assert!(bar_left.is_finite(), "expected at least one task bar");

        // Axis tick labels (middle-anchored YYYY-MM-DD) stay inside too.
        let mut tick_xs = Vec::new();
        rest = svg.as_str();
        while let Some(i) = rest.find("<text ") {
            let tag_end = match rest[i..].find('>') {
                Some(e) => i + e,
                None => break,
            };
            let tag = &rest[i..=tag_end];
            let after = &rest[tag_end + 1..];
            let content_end = after.find("</text>").unwrap_or(0);
            let content = &after[..content_end];
            rest = &after[content_end..];
            if !tag.contains("text-anchor=\"middle\"") {
                continue;
            }
            if !(content.contains("2024-") || content.contains("2025-")) {
                continue;
            }
            let x: f64 = attr(tag, "x").and_then(|s| s.parse().ok()).unwrap();
            let font: f64 = attr(tag, "font-size")
                .and_then(|s| s.parse().ok())
                .unwrap_or(12.0);
            // "2024-01-01" ≈ 10 chars.
            let half = 10.0 * font * 0.56 / 2.0;
            assert!(
                x - half >= -1.0 && x + half <= vb_w + 1.0,
                "tick at x={x} (±{half}) outside viewBox width {vb_w}"
            );
            tick_xs.push(x);
        }
        assert!(
            tick_xs.len() >= 2,
            "expected several axis ticks, got {}",
            tick_xs.len()
        );

        // Timeline (bars + ticks) must claim a fair share of the width —
        // not be squeezed into a sliver by an oversized label gutter.
        let timeline_left = bar_left.min(tick_xs.iter().copied().fold(f64::INFINITY, f64::min));
        let timeline_right = bar_right.max(tick_xs.iter().copied().fold(0.0, f64::max));
        let timeline_w = timeline_right - timeline_left;
        let share = timeline_w / vb_w;
        assert!(
            share >= 0.35,
            "timeline share {:.0}% of viewBox ({timeline_w:.0}/{vb_w:.0}) is too small — \
             label column is dominating",
            share * 100.0
        );
        // And the whole first-example chart should be desktop-column sized
        // (measure is 960px; content ≈ 880px after padding). Allow headroom
        // for tick half-widths; HTML may scale slightly via max-width:100%.
        assert!(
            vb_w <= 1100.0,
            "gantt SVG width {vb_w:.0} is too wide for a normal desktop column"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gantt_bars_use_accent_not_border_subtle_on_mocha() {
        let dir = tmp_dir("gantt-accent");
        let svg = render_to_svg_string(GANTT_LONG, &dir, mocha()).unwrap();
        // Bars are hsl(…) derived from accent_primary; border_subtle as a
        // fill would leave dark-on-dark bars on mocha.
        let lower = svg.to_ascii_lowercase();
        assert!(
            !lower.contains(&format!(
                "rx=\"3\" fill=\"{}\"",
                mocha().border_subtle.to_ascii_lowercase()
            )),
            "gantt bar filled with border_subtle"
        );
        assert!(
            lower.contains("rx=\"3\" fill=\"hsl(") || lower.contains("<polygon"),
            "expected hsl bar fills or milestone polygons"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gantt_readable_on_every_builtin_theme() {
        for name in ["mocha", "macchiato", "frappe", "latte"] {
            let c = rustlab_plot::theme::theme_colors(name).unwrap();
            let dir = tmp_dir(&format!("gantt-{name}"));
            let svg = render_to_svg_string(GANTT_LONG, &dir, c).unwrap();
            assert!(
                svg.contains("<svg"),
                "{name}: no svg"
            );
            assert!(
                svg.contains("Very long") && svg.contains("subsystem"),
                "{name}: long label missing after wrap"
            );
            // Title / labels use the theme text colour.
            assert!(
                svg.to_ascii_lowercase()
                    .contains(&format!("fill=\"{}\"", c.text.to_ascii_lowercase())),
                "{name}: theme text colour missing from labels"
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// Parse `#RRGGBB` or `hsl(h, s%, l%)` into sRGB 0..1 triples for WCAG
    /// contrast. HSL matches the CSS conversion the renderer emits.
    fn parse_svg_color(s: &str) -> Option<(f64, f64, f64)> {
        let s = s.trim();
        if s.starts_with('#') && s.len() == 7 {
            let n = u32::from_str_radix(&s[1..], 16).ok()?;
            return Some((
                ((n >> 16) & 0xff) as f64 / 255.0,
                ((n >> 8) & 0xff) as f64 / 255.0,
                (n & 0xff) as f64 / 255.0,
            ));
        }
        let lower = s.to_ascii_lowercase();
        if !lower.starts_with("hsl(") {
            return None;
        }
        let body = lower.trim_start_matches("hsl(").trim_end_matches(')');
        let parts: Vec<&str> = body.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return None;
        }
        let h: f64 = parts[0].parse().ok()?;
        let sat: f64 = parts[1].trim_end_matches('%').parse::<f64>().ok()? / 100.0;
        let lit: f64 = parts[2].trim_end_matches('%').parse::<f64>().ok()? / 100.0;
        Some(hsl_to_srgb(h, sat, lit))
    }

    fn hsl_to_srgb(h_deg: f64, s: f64, l: f64) -> (f64, f64, f64) {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let h = ((h_deg % 360.0) + 360.0) % 360.0 / 60.0;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r1, g1, b1) = match h as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        (r1 + m, g1 + m, b1 + m)
    }

    fn srgb_lin(c: f64) -> f64 {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luma(rgb: (f64, f64, f64)) -> f64 {
        0.2126 * srgb_lin(rgb.0) + 0.7152 * srgb_lin(rgb.1) + 0.0722 * srgb_lin(rgb.2)
    }

    fn contrast_rgb(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
        let (l1, l2) = (luma(a), luma(b));
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    fn over(fg: (f64, f64, f64), bg: (f64, f64, f64), a: f64) -> (f64, f64, f64) {
        (
            a * fg.0 + (1.0 - a) * bg.0,
            a * fg.1 + (1.0 - a) * bg.1,
            a * fg.2 + (1.0 - a) * bg.2,
        )
    }

    #[test]
    fn gantt_label_contrast_meets_wcag_aa_on_every_builtin_theme() {
        for name in ["mocha", "macchiato", "frappe", "latte"] {
            let c = rustlab_plot::theme::theme_colors(name).unwrap();
            let opts = render_options(GANTT_LONG, c);
            // Config-level: theme text on theme bg.
            let cfg = rustlab_plot::theme::contrast_ratio(
                opts.theme.primary_text_color.as_str(),
                opts.theme.background.as_str(),
            )
            .expect("hex colours");
            assert!(
                cfg >= 4.5,
                "{name}: primary_text on background is {cfg:.2}:1"
            );
            // Dark themes → light labels; light themes → dark labels.
            let text_l = rustlab_plot::theme::relative_luminance(c.text.as_ref()).unwrap();
            if c.is_dark() {
                assert!(text_l >= 0.5, "{name}: dark theme needs light text (L={text_l:.3})");
            } else {
                assert!(text_l < 0.5, "{name}: light theme needs dark text (L={text_l:.3})");
            }

            let dir = tmp_dir(&format!("gantt-contrast-{name}"));
            let svg = render_to_svg_string(GANTT_LONG, &dir, c).unwrap();
            // Opaque theme canvas (not cleared to none) so bands composite
            // against the page colour in PDF / standalone rasters.
            let first_rect = svg.find("<rect ").and_then(|i| {
                let rest = &svg[i..];
                rest.find('>').map(|e| &rest[..=e])
            });
            let first_rect = first_rect.expect("canvas rect");
            assert!(
                first_rect
                    .to_ascii_lowercase()
                    .contains(&format!("fill=\"{}\"", c.bg.to_ascii_lowercase())),
                "{name}: first rect should be opaque theme bg, got {first_rect}"
            );

            let page = parse_svg_color(&c.bg).expect("page bg");
            let text = parse_svg_color(&c.text).expect("text");
            assert!(
                contrast_rgb(text, page) >= 4.5,
                "{name}: text vs page {:.2}",
                contrast_rgb(text, page)
            );

            // Section bands: translucent hsl fills over the theme canvas.
            for (fill, op) in svg_band_fills(&svg) {
                let fg = parse_svg_color(&fill).unwrap_or_else(|| panic!("{name}: bad fill {fill}"));
                let composite = over(fg, page, op);
                let ratio = contrast_rgb(text, composite);
                assert!(
                    ratio >= 4.5,
                    "{name}: text on section band {fill}@{op} is {ratio:.2}:1"
                );
            }

            // Bar-internal labels (#0F172A / #FFFFFF) vs their bar fill.
            for (label_fill, bar_fill) in svg_bar_label_pairs(&svg) {
                let lf = parse_svg_color(&label_fill).expect("label");
                let bf = parse_svg_color(&bar_fill).expect("bar");
                let ratio = contrast_rgb(lf, bf);
                assert!(
                    ratio >= 4.5,
                    "{name}: bar label {label_fill} on {bar_fill} is {ratio:.2}:1"
                );
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// `(fill, opacity)` for section band rects that carry translucent fills.
    fn svg_band_fills(svg: &str) -> Vec<(String, f64)> {
        let mut out = Vec::new();
        let mut rest = svg;
        while let Some(i) = rest.find("<rect ") {
            let rest2 = &rest[i..];
            let Some(end) = rest2.find('>') else { break };
            let tag = &rest2[..=end];
            rest = &rest2[end + 1..];
            if !tag.contains("fill-opacity=") {
                continue;
            }
            // Thin accent strips (width ≈ 0.3·font) are not label backgrounds.
            if let Some(w) = attr(tag, "width") {
                if w.parse::<f64>().ok().is_some_and(|v| v < 20.0) {
                    continue;
                }
            }
            let Some(fill) = attr(tag, "fill") else { continue };
            if fill == "none" {
                continue;
            }
            let op = attr(tag, "fill-opacity")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1.0);
            out.push((fill, op));
        }
        out
    }

    fn attr(tag: &str, name: &str) -> Option<String> {
        let key = format!("{name}=\"");
        let i = tag.find(&key)?;
        let rest = &tag[i + key.len()..];
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }

    /// Pair each in-bar label fill with the nearest preceding `rx="3"` bar fill.
    fn svg_bar_label_pairs(svg: &str) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        let mut last_bar: Option<String> = None;
        // Walk tags in order.
        let mut rest = svg;
        while let Some(rel) = rest.find('<') {
            rest = &rest[rel..];
            let Some(end) = rest.find('>') else { break };
            let tag = &rest[..=end];
            rest = &rest[end + 1..];
            if tag.starts_with("<rect ") && tag.contains("rx=\"3\"") {
                if let Some(fill) = attr(tag, "fill") {
                    last_bar = Some(fill);
                }
            } else if tag.starts_with("<text ") {
                if let Some(fill) = attr(tag, "fill") {
                    let upper = fill.to_ascii_uppercase();
                    if (upper == "#0F172A" || upper == "#FFFFFF") && last_bar.is_some() {
                        pairs.push((fill, last_bar.clone().unwrap()));
                    }
                }
            }
        }
        pairs
    }
}
