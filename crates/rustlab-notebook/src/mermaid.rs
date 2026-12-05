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
//! wider label wrap (`GANTT_MAX_LABEL_WIDTH_CHARS`), and
//! `primary_border_color = accent_primary` so section / bar hues stay
//! visible on dark themes. Gantt SVGs keep an opaque theme-background
//! canvas (other diagrams clear it) so section-band opacities composite
//! against the page colour in PDF and standalone rasters, not against
//! white.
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
const CACHE_VERSION: &[u8] = b"rustlab-mermaid-gantt-4\0";

/// Gantt task labels wrap at this many characters. The upstream default
/// (22) forces long names onto several lines while row height stays one
/// line, so labels collide. 120 keeps a long descriptive name on one
/// line under both real fonts and the renderer's fallback metrics
/// (CI hosts without Inter were wrapping at 56). HTML scrolls
/// horizontally so a wider left gutter is fine.
const GANTT_MAX_LABEL_WIDTH_CHARS: usize = 120;

/// Gantt font size (px). Upstream `Theme::modern` uses 14; task / tick
/// fonts are 0.85× / 0.8× of that, and the chart width is `font_size × 26`.
/// 16 keeps labels readable after the SVG is scaled to the page.
const GANTT_FONT_SIZE: f32 = 16.0;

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
    let svg = if is_gantt(source) {
        raw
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

/// Theme + layout for one diagram. Gantt gets a larger font, wider label
/// wrap, and a saturated `primary_border_color` (the gantt palette / section
/// hues are derived from it — `border_subtle` is too dark on mocha).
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
    fn gantt_long_label_stays_one_line_on_mocha() {
        let dir = tmp_dir("gantt-long");
        let svg = render_to_svg_string(GANTT_LONG, &dir, mocha()).unwrap();
        let label = "Very long task name that describes the entire subsystem integration";
        // Contiguous in the SVG source: not split across <tspan> elements.
        assert!(
            svg.contains(label),
            "long label missing or split across elements"
        );
        let tspan_hits: Vec<&str> = svg
            .split("<tspan ")
            .skip(1)
            .filter(|chunk| chunk.contains("Very long") || chunk.contains("subsystem"))
            .collect();
        assert_eq!(
            tspan_hits.len(),
            1,
            "long label must be a single tspan, got {}",
            tspan_hits.len()
        );
        // Task-column labels (same x as the long name) must stay one row
        // apart. Section labels share a row with the first task at a
        // different x, so they are excluded.
        let task_ys = gantt_task_column_ys(&svg, label);
        assert!(
            task_ys.len() >= 2,
            "expected several task-column labels, got {}",
            task_ys.len()
        );
        let min_gap = task_ys
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(f64::INFINITY, f64::min);
        // Row height is ~1.5 × font_size (16) = 24; allow a little slack.
        assert!(
            min_gap >= 20.0,
            "task-column y gap {min_gap:.1} too small — labels likely overlapping"
        );
        // Task / tick fonts scale from GANTT_FONT_SIZE (0.85× / 0.8×).
        assert!(
            svg.contains("font-size=\"16\"") || svg.contains("font-size=\"16.00\""),
            "expected title/base font 16, got SVG without it"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Y coordinates of task-column labels: start-anchored `<text>` whose `x`
    /// matches the long task name's column (within 1 px).
    fn gantt_task_column_ys(svg: &str, long_label: &str) -> Vec<f64> {
        // Locate the column x from the long label, then collect every
        // start-anchored label on that column.
        let mut column_x: Option<f64> = None;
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
            if content.contains(long_label) {
                column_x = attr(tag, "x").and_then(|s| s.parse().ok());
                break;
            }
        }
        let Some(col) = column_x else {
            return Vec::new();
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
        ys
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
                svg.contains("Very long task name that describes the entire subsystem integration"),
                "{name}: long label wrapped/split"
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
