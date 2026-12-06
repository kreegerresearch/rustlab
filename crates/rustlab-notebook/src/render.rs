use crate::execute::Rendered;
use crate::parse::CalloutKind;
use crate::widget::{WidgetDecl, WidgetKind, WidgetRun};
use crate::NotebookNav;
use pulldown_cmark::{html::push_html, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use rustlab_plot::render_animation_inline;
use rustlab_plot::render_figure_plotly_div;
use rustlab_plot::{NotebookAnimationFormat, ThemeColors};
use rustlab_script::WidgetValue;
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Process-wide `[notebook] code` from the user rc. Missing key stays open.
/// Set once at notebook-binary startup; render threads read it.
static RC_SOURCE_OPEN: AtomicBool = AtomicBool::new(true);

thread_local! {
    /// Notebook default for this render: frontmatter `code:`, else the rc
    /// value, else open. Cell `<!-- code: -->` overrides it per block.
    static NOTEBOOK_SOURCE_OPEN: Cell<bool> = const { Cell::new(true) };
    /// `true` only while `notebook watch` renders a page. Batch HTML leaves
    /// this false, so widget controls are `disabled` and carry the
    /// "open with notebook watch" note. A nonce is not a signal: tests
    /// pass one, and batch HTML does not.
    static WIDGETS_LIVE: Cell<bool> = const { Cell::new(false) };
}

/// Record `[notebook] code` from a loaded rc. `true` is open.
pub fn set_rc_source_open(open: bool) {
    RC_SOURCE_OPEN.store(open, Ordering::Relaxed);
}

/// Effective rc fold. `true` when the key is missing or the process never
/// loaded an rc (built-in default open).
pub fn rc_source_open() -> bool {
    RC_SOURCE_OPEN.load(Ordering::Relaxed)
}

fn notebook_source_open() -> bool {
    NOTEBOOK_SOURCE_OPEN.with(|c| c.get())
}

/// Restores the previous notebook-level source-disclosure default on drop.
pub struct NotebookSourceOpenGuard {
    prev: bool,
}

impl NotebookSourceOpenGuard {
    /// Install the notebook default used when a cell has no `<!-- code: -->`.
    pub fn set(open: bool) -> Self {
        let prev = NOTEBOOK_SOURCE_OPEN.with(|c| c.replace(open));
        Self { prev }
    }
}

impl Drop for NotebookSourceOpenGuard {
    fn drop(&mut self) {
        NOTEBOOK_SOURCE_OPEN.with(|c| c.set(self.prev));
    }
}

/// Restores the previous live-widget flag on drop.
pub struct WidgetsLiveGuard {
    prev: bool,
}

impl WidgetsLiveGuard {
    /// Watch-server renders call this so controls stay enabled and the
    /// batch note is omitted. Batch `notebook render` does not.
    pub fn enable() -> Self {
        let prev = WIDGETS_LIVE.with(|c| c.replace(true));
        Self { prev }
    }
}

impl Drop for WidgetsLiveGuard {
    fn drop(&mut self) {
        WIDGETS_LIVE.with(|c| c.set(self.prev));
    }
}

fn widgets_live() -> bool {
    WIDGETS_LIVE.with(|c| c.get())
}

/// Sentence under a disabled control in batch HTML.
const WIDGET_BATCH_NOTE: &str = "default values — open with notebook watch to interact";

/// Most-specific fold wins: cell directive, else frontmatter, else rc, else open.
///
/// `true` means the source disclosure starts open. Pass `None` for a level
/// that was not set. An invalid value should already have been dropped
/// (left as `None`) by the parser or rc loader.
pub fn resolve_source_open(
    cell: Option<bool>,
    frontmatter: Option<bool>,
    rc: Option<bool>,
) -> bool {
    cell.or(frontmatter).or(rc).unwrap_or(true)
}

/// Top-bar link to the first failed cell. Empty when nothing failed, so a
/// clean page has no chip. `1 error` / `N errors`. The href is always
/// `#rl-error-1`: anchors number failures in document order, not code cells.
fn error_chip_html(n: usize) -> String {
    if n == 0 {
        return String::new();
    }
    let label = if n == 1 {
        "1 error".to_string()
    } else {
        format!("{n} errors")
    };
    format!("<a class=\"rl-errors\" href=\"#rl-error-1\">{label}</a>")
}

/// How cross-notebook `.md` link destinations resolve in HTML output.
///
/// The static build and the watch server publish notebooks at different
/// addresses — `<stem>.html` siblings vs `/n/<path>` routes — so the same
/// `[next](02-filter.md)` source must emit different hrefs per mode. The
/// rewrite happens in the pulldown-cmark event stream (see
/// [`markdown_to_html_linked`]), which is what scopes it to real link
/// destinations: code spans, fenced blocks, titles, and reference-style
/// definitions are all handled by the parser, not by string matching.
///
/// Only destinations that are relative (no URL scheme, no leading `/`) and
/// end in `.md` before an optional `#fragment` are candidates. Everything
/// else — external URLs, absolute paths, images, anchors — passes through
/// untouched. Lookup is page-relative first (CommonMark). If that misses
/// and the dest is not `./`/`../`, a collection-root-relative key is
/// tried (`[x](ch2/notes.md)` / `[[ch2/notes]]` from a nested page), then
/// a unique-basename match for a bare filename (two files sharing the
/// name → leave as written). Static fallback hits emit via
/// `href_between`, not the author's spelling — otherwise a nested
/// page would 404 looking for `ch1/ch2/notes.html`. A candidate that still
/// cannot be resolved (dangling target, a `_partial.md`, a path outside
/// the collection) is left exactly as written: a visibly broken `.md`
/// link beats a manufactured `.html` one that 404s while looking
/// intentional.
#[derive(Clone, Debug)]
pub enum LinkMode {
    /// Static HTML render: `foo.md` → `foo.html`, preserving the path as
    /// the author wrote it (`../ch2/b.md` → `../ch2/b.html`).
    ///
    /// `known` is the set of collection-root-relative sources the build
    /// actually emits (listable notebooks plus `index.md`, which the
    /// directory build hoists into `index.html`). `Some` (directory
    /// renders) rewrites only members and leaves the rest as written;
    /// `None` (single-file renders) rewrites unconditionally — a lone file
    /// has no collection to check against, and the sibling may well be
    /// rendered separately. `current_rel_dir` is the linking notebook's
    /// directory relative to the collection root, used to resolve `./` and
    /// `../` against `known` — the directory walk is recursive.
    Static {
        known: Option<HashSet<String>>,
        current_rel_dir: String,
        titles: LinkTitles,
    },
    /// Watch server. Directory mode (`index_at_root`) emits
    /// `/n/<collection-relative path without .md>` (`ch2/filters.md` →
    /// `/n/ch2/filters`). Single-file serves emit `/n/<slug>`.
    ///
    /// `slugs` maps normalized collection-root-relative paths
    /// (`"ch1/notes.md"`) to notebook identities. In directory mode that
    /// identity is the same path with `.md` stripped, so `ch1/intro.md`
    /// and `ch2/intro.md` do not share a key. WebSocket, `/raw/`,
    /// `/save/`, `/annotate/`, and plot directories use that identity.
    /// `current_rel_dir` is
    /// the linking notebook's directory relative to the root (`""` at the
    /// root), used to resolve `./` and `../`. When `index_at_root` is set
    /// (directory mode), root `index.md` maps to `/` — the index page's
    /// body, not a notebook, so it has no slug. Single-file serves clear
    /// it: their `/` redirects back to the lone notebook, so the mapping
    /// would send `[home](index.md)` in a circle instead of leaving it
    /// visibly unresolved.
    Server {
        slugs: HashMap<String, String>,
        current_rel_dir: String,
        index_at_root: bool,
        titles: LinkTitles,
    },
}

/// Titles of the notebooks a [`LinkMode`] resolves, keyed by the same
/// collection-root-relative `.md` path as `known` / `slugs`. Only
/// notebooks with a real title (frontmatter `title:` or an H1) are
/// present; see [`crate::notebook_title`]. Built from the notebook list
/// the renderer already holds, never by reading a link target from disk.
pub type LinkTitles = std::sync::Arc<HashMap<String, String>>;

impl LinkMode {
    /// The mode for a standalone single-file static render.
    pub fn single_file() -> Self {
        LinkMode::Static {
            known: None,
            current_rel_dir: String::new(),
            titles: LinkTitles::default(),
        }
    }

    fn titles(&self) -> &HashMap<String, String> {
        match self {
            LinkMode::Static { titles, .. } | LinkMode::Server { titles, .. } => titles,
        }
    }
}

/// Rewrite one link destination per [`LinkMode`], or `None` to leave it
/// exactly as written.
fn rewrite_link_dest(dest: &str, mode: &LinkMode) -> Option<String> {
    rewrite_link_dest_to(dest, mode, "html", true)
}

/// PDF flavour of [`rewrite_link_dest`]: same candidacy and known-set
/// rules, but targets the sibling `.pdf` artifacts a directory PDF build
/// emits, and DROPS fragments — the generated PDFs carry no named
/// destinations for markdown anchors, so `b.pdf#setup` would dangle.
pub(crate) fn rewrite_link_dest_pdf(dest: &str, mode: &LinkMode) -> Option<String> {
    rewrite_link_dest_to(dest, mode, "pdf", false)
}

fn rewrite_link_dest_to(
    dest: &str,
    mode: &LinkMode,
    target_ext: &str,
    keep_fragment: bool,
) -> Option<String> {
    resolve_link_dest(dest, mode, target_ext, keep_fragment).map(|r| r.href)
}

/// A rewritten link: the emitted `href`, and the collection-root-relative
/// `.md` key it resolved to (`None` for a single-file render, which
/// rewrites without a collection to check against).
pub(crate) struct ResolvedLink {
    pub href: String,
    pub key: Option<String>,
}

fn resolve_link_dest(
    dest: &str,
    mode: &LinkMode,
    target_ext: &str,
    keep_fragment: bool,
) -> Option<ResolvedLink> {
    let found = |href: String, key: Option<String>| Some(ResolvedLink { href, key });
    // Scheme'd (`https:`, `mailto:`), protocol-relative (`//host/x`),
    // absolute (`/docs/x`), and pure-fragment (`#x`) destinations are not
    // notebook references.
    if dest.starts_with('/') || dest.starts_with('#') || has_url_scheme(dest) {
        return None;
    }
    let (path, fragment) = match dest.find('#') {
        Some(at) => (&dest[..at], &dest[at..]),
        None => (dest, ""),
    };
    let fragment = if keep_fragment { fragment } else { "" };
    let stem = path.strip_suffix(".md")?;
    match mode {
        LinkMode::Static {
            known,
            current_rel_dir,
            ..
        } => {
            if let Some(known) = known {
                let decoded = percent_decode(path);
                let resolved = resolve_collection_md(
                    current_rel_dir,
                    &decoded,
                    &|k| known.contains(k),
                    &|filename| {
                        unique_basename_key(known.iter().map(|s| s.as_str()), filename)
                            .map(str::to_string)
                    },
                )?;
                // Page-relative hits keep the author's spelling (`../ch2/a.md`
                // → `../ch2/a.html`). Fallback hits (collection-root path or
                // unique basename) must climb out of the page dir — emitting
                // the dest as written would 404 from a nested page.
                let page_rel = normalize_rel_path(current_rel_dir, &decoded);
                if page_rel.as_deref() == Some(resolved.as_str()) {
                    return found(format!("{stem}.{target_ext}{fragment}"), Some(resolved));
                }
                let target = swap_md_ext(&resolved, target_ext);
                return found(
                    format!(
                        "{}{fragment}",
                        crate::href_between(current_rel_dir, &target)
                    ),
                    Some(resolved),
                );
            }
            // known: None (single-file render) rewrites unconditionally —
            // including `../sibling.md`, which may well be rendered
            // separately; there is no collection to resolve against.
            //
            // Extension swap on the path AS WRITTEN — a `../ch2/` prefix
            // (or its percent-encoding) stays relative to the page.
            found(format!("{stem}.{target_ext}{fragment}"), None)
        }
        LinkMode::Server {
            slugs,
            current_rel_dir,
            index_at_root,
            ..
        } => {
            let decoded = percent_decode(path);
            let resolved = resolve_collection_md(
                current_rel_dir,
                &decoded,
                &|k| (*index_at_root && k == "index.md") || slugs.contains_key(k),
                &|filename| {
                    unique_basename_key(slugs.keys().map(|s| s.as_str()), filename)
                        .map(str::to_string)
                },
            )?;
            if *index_at_root && resolved == "index.md" && !slugs.contains_key("index.md") {
                // The index page's body, hoisted to the server root. A
                // file set that names index.md serves it as a page.
                return found(format!("/{fragment}"), Some(resolved));
            }
            if *index_at_root {
                let public = watch_public_rel(&resolved);
                return found(format!("/n/{public}{fragment}"), Some(resolved));
            }
            let slug = slugs.get(&resolved)?;
            found(format!("/n/{slug}{fragment}"), Some(resolved))
        }
    }
}

/// Collection-relative watch path for a listed notebook.
///
/// `ch2/filters.md` → `ch2/filters`. One `.md` suffix is stripped, empty
/// segments are dropped, and each remaining segment is percent-encoded.
/// Directory `watch` serves this under `/n/`. The result is derived from
/// the path the server already listed — it is not a filesystem join.
pub(crate) fn watch_public_rel(rel_md: &str) -> String {
    let bare = rel_md.strip_suffix(".md").unwrap_or(rel_md);
    encode_watch_segments(bare)
}

/// Percent-encode each `/`-separated segment of a notebook identity or
/// public path. `/` stays a separator so `/plots/ch2/intro/…` is several
/// path segments, not one `%2F`-encoded segment.
pub(crate) fn encode_watch_segments(path: &str) -> String {
    path.split('/')
        .filter(|s| !s.is_empty())
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/")
}

/// RFC 3986 unreserved bytes stay literal; everything else is `%XX`.
fn encode_path_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Swap a `.md` suffix for `ext` (`"html"` / `"pdf"`). `path` is a
/// collection-root-relative key that already ends in `.md`.
fn swap_md_ext(path: &str, ext: &str) -> String {
    match path.strip_suffix(".md") {
        Some(stem) => format!("{stem}.{ext}"),
        None => format!("{path}.{ext}"),
    }
}

/// `./foo.md` / `../ch2/foo.md` — the author opted into CommonMark
/// page-relative resolution, including the "escapes the collection"
/// failure. Those must not take the root-relative / unique-basename
/// fallbacks.
fn dest_is_dot_relative(path: &str) -> bool {
    path == "." || path == ".." || path.starts_with("./") || path.starts_with("../")
}

/// First collection-root-relative key whose basename equals `filename`.
/// `None` when zero or more than one key matches — collision stays
/// visibly unresolved rather than picking a winner.
fn unique_basename_key<'a>(keys: impl Iterator<Item = &'a str>, filename: &str) -> Option<&'a str> {
    let mut found: Option<&'a str> = None;
    for k in keys {
        let base = k.rsplit_once('/').map(|(_, n)| n).unwrap_or(k);
        if base == filename {
            if found.is_some() {
                return None;
            }
            found = Some(k);
        }
    }
    found
}

/// Resolve a decoded `.md` path against a collection.
///
/// Order: page-relative (CommonMark) → collection-root-relative → unique
/// basename for a bare filename. `./` and `../` destinations skip the
/// fallbacks. `None` when nothing matches or `../` escapes the root.
fn resolve_collection_md(
    current_rel_dir: &str,
    decoded_path: &str,
    has: &dyn Fn(&str) -> bool,
    unique_base: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    match normalize_rel_path(current_rel_dir, decoded_path) {
        Some(page_rel) if has(&page_rel) => return Some(page_rel),
        None if dest_is_dot_relative(decoded_path) => return None,
        _ => {}
    }
    if dest_is_dot_relative(decoded_path) {
        return None;
    }
    // Collection-root-relative: `[x](ch2/notes.md)` from `ch1/` and
    // `[[ch2/notes]]` (wikilinks are vault-relative) both land here.
    if !decoded_path.contains("..") && has(decoded_path) {
        return Some(decoded_path.to_string());
    }
    if !decoded_path.contains('/') {
        if let Some(key) = unique_base(decoded_path) {
            return Some(key);
        }
    }
    None
}

/// Decode `%XX` escapes so href spellings compare against the literal
/// filesystem names held in `known`/`slugs`. Invalid or truncated escapes
/// and non-UTF-8 results leave the input unchanged.
pub(crate) fn percent_decode(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Does `dest` start with a URL scheme (`scheme:` per RFC 3986) before any
/// path character?
pub(crate) fn has_url_scheme(dest: &str) -> bool {
    let mut chars = dest.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in chars {
        match c {
            ':' => return true,
            c if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') => continue,
            _ => return false,
        }
    }
    false
}

/// Join `target` onto `base_dir` and normalize `.`/`..` components, all in
/// `/`-separated collection-relative terms. `None` when `..` escapes the
/// collection root — such a link cannot be resolved against the listing.
pub(crate) fn normalize_rel_path(base_dir: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
    for comp in target.split('/') {
        match comp {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// Render executed notebook blocks into an HTML string.
///
/// HTML inline plots stay self-contained, but animated-GIF sidecars
/// require a per-notebook plot directory: `plot_dir` is where GIF files
/// are written and `plot_href_prefix` is the relative path used inside
/// `<img src=...>` (same convention as the Markdown renderer).
///
/// `nav` is `Some` when the notebook is part of a multi-notebook directory
/// render — it carries an "← Index" link for the sidebar plus prev/next
/// footer links. `None` for single-file renders.
///
/// `link` chooses how `.md` cross-notebook references resolve — static
/// `.html` siblings or server `/n/<path>` routes. See [`LinkMode`].
pub fn render_html(
    title: &str,
    blocks: &[Rendered],
    plot_dir: &Path,
    plot_href_prefix: &str,
    theme: &ThemeColors,
    nav: Option<&NotebookNav>,
    link: &LinkMode,
) -> String {
    render_html_nonced(
        title,
        blocks,
        plot_dir,
        plot_href_prefix,
        theme,
        nav,
        link,
        None,
    )
}

/// [`render_html`] with a Content-Security-Policy nonce stamped on every
/// `<script>` tag **the renderer itself emits** (head bundles, the KaTeX /
/// sidebar init script, Plotly chart fragments). The watch server passes its
/// per-process nonce so its `script-src 'nonce-…' 'strict-dynamic'` policy
/// admits exactly these scripts and nothing that arrived through author
/// content. Static renders pass `None` and emit no nonce attributes.
#[allow(clippy::too_many_arguments)]
pub fn render_html_nonced(
    title: &str,
    blocks: &[Rendered],
    plot_dir: &Path,
    plot_href_prefix: &str,
    theme: &ThemeColors,
    nav: Option<&NotebookNav>,
    link: &LinkMode,
    nonce: Option<&str>,
) -> String {
    let _ = std::fs::create_dir_all(plot_dir);
    let href_prefix = plot_href_prefix.trim_end_matches('/').to_string();
    // Prose images are copied here and referenced by `href_prefix`, which
    // is `plots/<stem>` for a static file and `/plots/<slug>` for watch.
    // The browser resolves a bare `dot.png` against the page URL (`/n/…`
    // in watch), so the author's relative path would 404.
    let mut prose_assets = crate::prose_media::ProseAssets::new(plot_dir, &href_prefix);
    let mut nav_items = String::new();
    let mut body = String::new();
    let mut heading_idx = 0;
    let mut heading_ids: HashSet<String> = HashSet::new();
    let mut plot_idx = 0;
    let mut in_solution = false;
    let mut in_exercise = false;
    // Phase 3: per-render counter so identical-source blocks at
    // different positions get unique IDs (collision → "-N" suffix).
    // See dev/plans/notebook_interactive_server.md Phase 3.
    let mut block_id_counter: HashMap<u64, usize> = HashMap::new();
    // Executable-block ordinal (Code + Mermaid, hidden included) — must
    // stay aligned with `execute_core`'s cache-slot indexing. Code
    // sections are stamped with it (`data-code-idx`) so the interactive
    // server's ▶ Run can address the block; inert in static output.
    let mut exec_idx = 0usize;
    // Failed code cells, in document order. `rl-error-1` is the first
    // failure; the top-bar chip links there when the count is positive.
    let mut cell_errors = 0usize;
    let _comment_page = crate::comments::enter_page();
    crate::comments::locate_installed(blocks);
    let mut pending_cells: Vec<crate::comments::CellNote> = Vec::new();
    let mut cell_origin = 0usize;
    // Plot ids are assigned in source order. A bar can sit before the
    // cell that emits `plot-2`, so the drives link needs the ids first.
    let figure_ids = figure_ids_by_block(blocks);

    for (bi, block) in blocks.iter().enumerate() {
        // Auto-close solution/exercise when we hit a new exercise or solution marker
        if matches!(block, Rendered::ExerciseStart { .. }) {
            if in_solution {
                body.push_str("</details>\n");
                in_solution = false;
            }
            if in_exercise {
                body.push_str("</div>\n");
                in_exercise = false;
            }
        }
        if matches!(block, Rendered::SolutionStart) && in_solution {
            body.push_str("</details>\n");
            in_solution = false;
        }

        match block {
            Rendered::Markdown(md) => {
                let mut md = md.clone();
                cell_origin = crate::comments::range_of(bi).map(|(s, _)| s).unwrap_or(0);
                crate::comments::set_origin(cell_origin);
                if crate::comments::mode().show
                    && blocks
                        .get(bi + 1)
                        .is_some_and(crate::comments::is_fence_rendered)
                {
                    let (rest, notes) = crate::comments::peel_trailing_cell_comments(&md);
                    pending_cells = notes;
                    md = rest;
                }
                if md.trim().is_empty() {
                    crate::comments::set_origin(0);
                    continue;
                }
                let mark = body.len();
                // Transform `[[wiki]]` / `![[embed]]` to standard markdown
                // (wikilinks emit `.md` targets for the link resolver)
                let md = transform_wikilinks(&md);
                // Convert markdown to HTML (math-protected shared pipeline),
                // resolving cross-notebook `.md` links per `link` mode
                let html = markdown_to_html_linked(&md, Some(link), Some(&mut prose_assets));
                let (prose, margin) = crate::comments::split_page_margin(&html);

                // Extract headings for nav and inject IDs
                let html =
                    inject_heading_ids(&prose, &mut nav_items, &mut heading_idx, &mut heading_ids);

                body.push_str("<div class=\"prose\">\n");
                body.push_str(&html);
                body.push_str("</div>\n");
                body.push_str(&margin);
                crate::comments::set_origin(0);
                finalize_block(
                    &mut body,
                    mark,
                    &mut block_id_counter,
                    &crate::comments::src_attr(bi),
                );
            }
            Rendered::Code {
                source,
                text_output,
                error,
                figures,
                animations,
                hidden,
                details,
                grid_cols,
                source_open,
                widget_reads: _,
            } => {
                let mark = body.len();
                let show_error = error.is_some();
                let error_anchor = if show_error {
                    cell_errors += 1;
                    format!(" id=\"rl-error-{cell_errors}\"")
                } else {
                    String::new()
                };
                body.push_str(&format!("<div class=\"code-block\"{error_anchor}>\n"));
                let cell_margin = take_cell_margin(&mut body, &mut pending_cells, cell_origin);
                // A failed cell's left rule is the error color. The class is
                // on every `.rl-cell` this block emits (source, and output
                // when `<!-- details: -->` splits them).
                let cell_open = if show_error {
                    "<div class=\"rl-cell rl-cell-error\">\n"
                } else {
                    "<div class=\"rl-cell\">\n"
                };

                // Source, printed text, and errors share one indent (`.rl-cell`).
                // The source alone sits in `<details class="rl-src">` so a
                // reader can collapse it; the `open` attribute follows the
                // resolved initial state. A cell that errored opens anyway,
                // so the failing source is visible without a click. Output
                // and errors stay visible.
                // Plots are emitted afterward, outside that wrapper, so they
                // stay full width. `<!-- details: -->` keeps that source
                // disclosure above the author's disclosure (not nested inside
                // it) and puts output, errors, and plots in the author's
                // disclosure; the output inside it uses the same `.rl-cell`.
                let show_source = !hidden;
                let source_html = if show_source {
                    // `open` omitted when the resolved state is collapsed.
                    // Cell directive wins; otherwise the notebook default
                    // (frontmatter, else rc, else open) installed by the caller.
                    // An error overrides every one of those and opens the source.
                    let open = show_error || source_open.unwrap_or_else(notebook_source_open);
                    let open_attr = if open { " open" } else { "" };
                    format!(
                        "<details class=\"rl-src\"{open_attr}>\n<summary class=\"rl-lang\">rustlab</summary>\n\
                         <pre class=\"source\"><code>{}</code></pre>\n</details>\n",
                        highlight_rustlab(source)
                    )
                } else {
                    String::new()
                };
                let mut text_html = html_for_text_output(text_output);
                if show_error {
                    text_html.push_str("<pre class=\"error\">");
                    text_html.push_str(&escape_html(error.as_deref().unwrap_or("")));
                    text_html.push_str("</pre>\n");
                }

                // Plots (one per savefig call, or one final snapshot).
                // Collected first so the disclosure can wrap them without
                // pulling them into `.rl-cell`.
                let mut plots_html = String::new();
                if !figures.is_empty() {
                    if let Some(n) = grid_cols {
                        plots_html.push_str(&format!(
                            "<div class=\"image-grid\" style=\"grid-template-columns:repeat({n},1fr)\">\n"
                        ));
                        for fig in figures {
                            plot_idx += 1;
                            let div_id = format!("plot-{plot_idx}");
                            plots_html.push_str(&add_nonce_to_scripts(
                                &render_figure_plotly_div(fig, &div_id, theme),
                                nonce,
                            ));
                            plots_html.push('\n');
                        }
                        plots_html.push_str("</div>\n");
                    } else {
                        for fig in figures {
                            plot_idx += 1;
                            let div_id = format!("plot-{plot_idx}");
                            let height = plot_container_height(fig.subplot_rows);
                            plots_html.push_str(&format!(
                                "<div class=\"plot-container\" style=\"height: {height}px\">\n"
                            ));
                            plots_html.push_str(&add_nonce_to_scripts(
                                &render_figure_plotly_div(fig, &div_id, theme),
                                nonce,
                            ));
                            plots_html.push_str("\n</div>\n");
                        }
                    }
                }

                // Animations (one per saveanim call).
                // .html output: inline Plotly div (play/pause + slider).
                // .gif output: sidecar GIF in plot_dir, embedded via <img>.
                for anim in animations {
                    plot_idx += 1;
                    match anim.format {
                        NotebookAnimationFormat::Html => {
                            let div_id = format!("anim-{plot_idx}");
                            plots_html.push_str("<div class=\"plot-container\">\n");
                            plots_html.push_str(&add_nonce_to_scripts(
                                &render_animation_inline(&anim.frames, &div_id, anim.fps, theme),
                                nonce,
                            ));
                            plots_html.push_str("\n</div>\n");
                        }
                        NotebookAnimationFormat::Gif => {
                            let gif_path = plot_dir.join(format!("anim-{plot_idx}.gif"));
                            if let Err(e) = rustlab_plot::write_animation_gif(
                                &gif_path.to_string_lossy(),
                                &anim.frames,
                                anim.fps,
                            ) {
                                eprintln!("warning: could not write anim-{plot_idx}.gif: {e}");
                                continue;
                            }
                            plots_html.push_str(&format!(
                                "<div class=\"plot-container\"><img src=\"{}/anim-{plot_idx}.gif\" alt=\"animation {plot_idx}\" /></div>\n",
                                href_prefix
                            ));
                        }
                    }
                }

                let panel = preceding_panel_widgets(blocks, bi);
                let shown = if panel.is_empty() {
                    plots_html
                } else {
                    render_drive_panel(blocks, &panel, &plots_html)
                };

                if let Some(title) = details {
                    // Source stays visible above the disclosure. Printed
                    // output inside the disclosure uses the same indent.
                    // Plots stay in the disclosure and outside `.rl-cell`.
                    // A control panel travels with those plots.
                    if show_source {
                        body.push_str(cell_open);
                        body.push_str(&source_html);
                        body.push_str("</div>\n");
                    }
                    body.push_str("<details class=\"code-details\">\n");
                    body.push_str(&format!("<summary>{}</summary>\n", escape_html(title)));
                    if !text_html.is_empty() {
                        body.push_str(cell_open);
                        body.push_str(&text_html);
                        body.push_str("</div>\n");
                    }
                    body.push_str(&shown);
                    body.push_str("</details>\n");
                } else {
                    if show_source || !text_html.is_empty() {
                        body.push_str(cell_open);
                        body.push_str(&source_html);
                        body.push_str(&text_html);
                        body.push_str("</div>\n");
                    }
                    body.push_str(&shown);
                }

                body.push_str("</div>\n");
                body.push_str(&cell_margin);
                let attrs = format!(
                    " data-code-idx=\"{exec_idx}\" data-src-kind=\"code\"{}",
                    crate::comments::src_attr(bi)
                );
                finalize_block(&mut body, mark, &mut block_id_counter, &attrs);
                exec_idx += 1;
            }
            Rendered::Mermaid {
                source,
                hidden,
                details,
                caption,
            } => {
                // Mermaid occupies a cache slot even when hidden — advance
                // the ordinal before the skip so code stamps stay aligned.
                exec_idx += 1;
                if *hidden {
                    if !pending_cells.is_empty() {
                        let mark = body.len();
                        let cell_margin =
                            take_cell_margin(&mut body, &mut pending_cells, cell_origin);
                        body.push_str(&cell_margin);
                        finalize_block(
                            &mut body,
                            mark,
                            &mut block_id_counter,
                            &format!(" data-src-kind=\"code\"{}", crate::comments::src_attr(bi)),
                        );
                    }
                    continue;
                }
                let mark = body.len();
                let cell_margin = take_cell_margin(&mut body, &mut pending_cells, cell_origin);
                if let Some(title) = details {
                    body.push_str("<details class=\"code-details\">\n");
                    body.push_str(&format!("<summary>{}</summary>\n", escape_html(title)));
                }
                body.push_str("<figure class=\"mermaid\">\n");
                emit_mermaid_html(&mut body, source, plot_dir, theme);
                if let Some(cap) = caption {
                    body.push_str(&format!("<figcaption>{}</figcaption>\n", escape_html(cap)));
                }
                body.push_str("</figure>\n");
                if details.is_some() {
                    body.push_str("</details>\n");
                }
                body.push_str(&cell_margin);
                finalize_block(
                    &mut body,
                    mark,
                    &mut block_id_counter,
                    &format!(" data-src-kind=\"code\"{}", crate::comments::src_attr(bi)),
                );
            }
            Rendered::Widget { decl, value } => {
                // A widget run that ends at a rustlab cell is that cell's
                // panel. Skip the section here and do not consume pending
                // cell comments — they move to the shared code section.
                if is_panel_widget(blocks, bi) {
                    continue;
                }
                let mark = body.len();
                let cell_margin = take_cell_margin(&mut body, &mut pending_cells, cell_origin);
                body.push_str(&render_widget_html(
                    decl,
                    value,
                    &crate::comments::src_attr(bi),
                ));
                body.push_str(&drives_html(&drives_links(&decl.name, blocks, &figure_ids)));
                body.push_str(&widget_batch_note("rl-widget-note"));
                body.push_str(&cell_margin);
                finalize_block(
                    &mut body,
                    mark,
                    &mut block_id_counter,
                    &format!(" data-src-kind=\"code\"{}", crate::comments::src_attr(bi)),
                );
            }
            Rendered::Callout {
                kind,
                title,
                content,
            } => {
                let mark = body.len();
                let (class, default_label) = callout_style(*kind);
                let label = title.as_deref().unwrap_or(default_label);
                body.push_str(&format!("<div class=\"callout callout-{class}\">\n"));
                body.push_str(&format!(
                    "<div class=\"callout-title\">{}</div>\n",
                    escape_html(label)
                ));
                let md = transform_wikilinks(content);
                let html = markdown_to_html_linked(&md, Some(link), Some(&mut prose_assets));
                let (prose, margin) = crate::comments::split_page_margin(&html);
                body.push_str(&prose);
                body.push_str("</div>\n");
                body.push_str(&margin);
                finalize_block(&mut body, mark, &mut block_id_counter, "");
            }
            Rendered::ExerciseStart { number } => {
                body.push_str(&format!(
                    "<div class=\"exercise\">\n<div class=\"exercise-title\">Exercise {number}</div>\n"
                ));
                in_exercise = true;
            }
            Rendered::SolutionStart => {
                body.push_str("<details class=\"solution\">\n<summary>Show solution</summary>\n");
                in_solution = true;
            }
        }
    }

    // Auto-close any open solution/exercise at end of document
    if in_solution {
        body.push_str("</details>\n");
    }
    if in_exercise {
        body.push_str("</div>\n");
    }

    // One layout for both modes. The two navs answer different questions and
    // are both always present: the topbar moves BETWEEN notebooks, the
    // sidebar moves WITHIN one. Previously they were mutually exclusive, so a
    // directory render dropped the in-page TOC entirely — the heading anchors
    // were still emitted, and the sidebar CSS still shipped, with nothing
    // linking to them. A reader should not be able to tell from the page how
    // the file was rendered.
    let site = crate::site::current();
    let site_rel_dir = match link {
        LinkMode::Static {
            current_rel_dir, ..
        } => Some(current_rel_dir.as_str()),
        LinkMode::Server { .. } => None,
    };
    let topbar_block = {
        let (prev_link, index_link, next_link) = match nav {
            Some(n) => (
                n.prev
                    .as_ref()
                    .map(|(t, href)| {
                        format!(
                            "<a class=\"prev\" href=\"{href}\">&larr; {t}</a>",
                            href = escape_html(href),
                            t = escape_html(t),
                        )
                    })
                    .unwrap_or_default(),
                n.index_href.as_ref().map(|href| {
                    format!(
                        "<a class=\"index\" href=\"{href}\">{label}</a><span class=\"sep\">/</span>",
                        href = escape_html(href),
                        label = escape_html(index_link_label(n)),
                    )
                })
                    .unwrap_or_default(),
                n.next
                    .as_ref()
                    .map(|(t, href)| {
                        format!(
                            "<a class=\"next\" href=\"{href}\">{t} &rarr;</a>",
                            href = escape_html(href),
                            t = escape_html(t),
                        )
                    })
                    .unwrap_or_default(),
            ),
            // Single-file render: same chrome, just nothing to page to.
            None => (String::new(), String::new(), String::new()),
        };
        let mut bar = format!(
            "<header class=\"topbar\">{site}{prev}<span class=\"crumb\">{index}<span class=\"current\">{title}</span>{chip}</span>{next}</header>\n",
            site = crate::site::topbar_html(&site, site_rel_dir),
            prev = prev_link,
            index = index_link,
            next = next_link,
            title = escape_html(title),
            chip = error_chip_html(cell_errors),
        );
        if let Some(on) = crate::comments::mode().toggle {
            let toggle = crate::comments::toggle_html(on);
            bar = bar.replace("</header>", &format!("{toggle}</header>"));
        }
        bar
    };

    // A notebook with no h1–h3 has nothing to put in a TOC; emitting the
    // sidebar anyway costs 220px of empty chrome. `no-toc` lets main reclaim
    // it. `--no-toc` forces the same layout when the page does have headings.
    let has_toc = !nav_items.trim().is_empty() && !nav.is_some_and(|n| n.hide_toc);
    // Directory pages carry the collection file browser beside the TOC.
    // Single-file nav (or nav with only prev/next) leaves `files` empty.
    let files_block = nav
        .and_then(|n| n.files.as_ref())
        .map(crate::file_browser::render_nav)
        .unwrap_or_default();
    let has_files = !files_block.is_empty();
    let mut file_css = if has_files {
        crate::file_browser::styles(theme)
    } else {
        String::new()
    };
    let comment_mode = crate::comments::mode();
    if comment_mode.show || comment_mode.toggle.is_some() || comment_mode.annotate {
        file_css.push_str(crate::comments::comment_css());
    }
    let mut body_classes: Vec<&str> = Vec::new();
    if !has_toc {
        body_classes.push("no-toc");
    }
    if has_files {
        body_classes.push("has-files");
    }
    body_classes.extend(crate::site::body_classes(&site));
    // The class is on the content buffer, which does not yet include the
    // stylesheet (that stylesheet also names `.rl-cm-margin`).
    if body.contains("class=\"rl-cm-margin\"") {
        body_classes.push("has-cm-margin");
    }
    let body_class = if body_classes.is_empty() {
        String::new()
    } else {
        format!(" class=\"{}\"", body_classes.join(" "))
    };
    let sidebar_block = if has_toc {
        format!(
            // No inline `onclick`: the watch server's CSP has no
            // 'unsafe-inline', so the click is wired by the nonced init
            // script in <head> (event delegation, survives re-renders).
            "<button class=\"nav-toggle\" type=\"button\" aria-label=\"Toggle navigation\">&#9776;</button>\n\
             <nav class=\"sidebar\">\n  <div class=\"nav-title\">{title}</div>\n{nav_items}</nav>\n",
            title = escape_html(title),
            nav_items = nav_items,
        )
    } else {
        String::new()
    };

    let footer_nav = nav.map(|n| build_footer_nav(n)).unwrap_or_default();

    let c = theme;
    let resolved = rustlab_plot::ResolvedTheme::from_colors(c);
    let mut page = format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<script src="/assets/plotly.min.js"{nonce_attr}></script>
<link rel="stylesheet" href="/assets/katex/katex.min.css">
<script defer src="/assets/katex/katex.min.js"{nonce_attr}></script>
<script defer src="/assets/katex/contrib/auto-render.min.js"{nonce_attr}></script>
<script{nonce_attr}>
// Page init. Lives in a real script element (not on* attributes) so it also
// runs under the watch server's CSP, which forbids inline event handlers.
// `defer` scripts finish before DOMContentLoaded, so KaTeX is loaded here.
document.addEventListener('DOMContentLoaded', () => {{
  if (window.renderMathInElement) {{
    renderMathInElement(document.body, {{
      delimiters: [
        {{left: '\\[', right: '\\]', display: true}},
        {{left: '\\(', right: '\\)', display: false}}
      ]
    }});
  }}
}});
// Sidebar toggle (narrow viewports). Delegated so it survives the live
// server swapping the button on re-render.
document.addEventListener('click', (e) => {{
  if (e.target && e.target.closest && e.target.closest('button.nav-toggle')) {{
    const nav = document.querySelector('nav.sidebar');
    if (nav) nav.classList.toggle('open');
  }}
}});
</script>
<style>
  * {{ margin: 0; padding: 0; box-sizing: border-box; }}
  html {{ color-scheme: {color_scheme}; }}
  body {{
    font-family: {font_body};
    font-size: {font_size};
    background: {bg};
    color: {text};
    display: flex;
    min-height: 100vh;
  }}
  /* Height of the fixed topbar; the sidebar and main both clear it.
     `--rl-*` tokens come from the resolved ThemeColors so chrome can
     restyle without rewriting the whole stylesheet. Rules below use
     var(--rl-…, <literal>) so missing tokens keep today's colors. */
  :root {{
    --topbar-h: 2.6rem;
{theme_vars}
    --rl-accent: {accent_primary};
  }}
  /* ── Navigation sidebar (in-page TOC) ── */
  nav.sidebar {{
    position: fixed;
    top: var(--topbar-h);
    left: var(--fb-w, 0px);
    width: 220px;
    height: calc(100vh - var(--topbar-h));
    background: {bg_secondary};
    border-right: {border_width} solid {border};
    padding: {space_4} 0;
    overflow-y: auto;
    /* Unbreakable content (a wide KaTeX formula) clips at the column edge
       rather than painting over `main` or growing a stray h-scrollbar. */
    overflow-x: hidden;
    z-index: 100;
    transition: transform 0.25s ease;
  }}
  nav.sidebar .nav-title {{
    overflow-wrap: anywhere;
    font-size: 1.1rem;
    font-weight: 700;
    color: {accent_primary};
    padding: 0 {space_3} {space_3};
    border-bottom: {border_width} solid {border};
    margin-bottom: {space_1};
  }}
  nav.sidebar a {{
    display: block;
    padding: 0.4rem {space_3};
    color: {text_dim};
    text-decoration: none;
    font-size: 0.9rem;
    transition: background 0.15s, color 0.15s;
    /* Headings can be long, and KaTeX typesets any inline math in them
       (auto-render walks the whole body, sidebar included). Text wraps;
       KaTeX output is internally nowrap, so an unbreakable formula wider
       than the column is clipped by the sidebar's overflow-x instead —
       it must never leak over the content. */
    overflow-wrap: anywhere;
  }}
  nav.sidebar .katex {{
    font-size: 0.95em;
  }}
  nav.sidebar a:hover {{
    background: {border};
    color: {text};
  }}
  nav.sidebar a.h2 {{
    padding-left: 1.8rem;
    font-size: 0.85rem;
  }}
  nav.sidebar a.h3 {{
    padding-left: 2.6rem;
    font-size: 0.8rem;
  }}
  /* ── Hamburger toggle (hidden on desktop) ── */
  .nav-toggle {{
    display: none;
    position: fixed;
    top: 0.7rem;
    left: 0.7rem;
    z-index: 200;
    background: {border};
    border: {border_width} solid {border_subtle};
    border-radius: {radius};
    color: {text};
    font-size: 1.3rem;
    width: 2.4rem;
    height: 2.4rem;
    cursor: pointer;
    line-height: 1;
  }}
  /* ── Main content ── */
  main {{
    /* Centre the 960px column in the space right of the sidebar on wide
       displays, never under it. An auto right margin does NOT do this:
       with `flex: 1` the item fills the line before `max-width` clamps
       it, and the freed space all lands on the single auto margin —
       position unchanged, prose pinned against the sidebar. (Measured:
       the auto-right-margin form left main at x=220 on a 1600px
       viewport; this puts it at 320, like the old `margin: 0 auto`.) */
    margin-left: max(220px, calc(50% - 480px));
    flex: 1;
    padding: calc(var(--topbar-h) + {space_5}) {space_6} {space_5};
    max-width: {measure};
    min-width: 0;
  }}
  /* ── Topbar (between-notebook nav) ──
     Fixed rather than sticky: it spans the full width above the sidebar, so
     it cannot participate in the body's flex row. */
  .topbar {{
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: var(--topbar-h);
    z-index: 150;
    background: {bg_secondary};
    border-bottom: {border_width} solid {border};
    padding: 0 1.2rem;
    font-size: 0.85rem;
    color: {text_dim};
    display: flex;
    align-items: center;
    gap: {space_2};
  }}
  .topbar a {{
    color: {accent_secondary};
    text-decoration: none;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }}
  .topbar a:hover {{
    text-decoration: underline;
  }}
  /* Prev/next flank the breadcrumb and yield space to it when cramped.
     The Index link must NOT shrink: `overflow: hidden` gives every topbar
     link a zero flex minimum, and on a narrow screen the crumb squeezed
     "Index" — the one link back to the collection root — to a 5px sliver. */
  .topbar a.index {{
    flex: 0 0 auto;
  }}
  .topbar a.prev, .topbar a.next {{
    flex: 0 1 auto;
    max-width: 22%;
  }}
  .topbar a.next {{
    margin-left: auto;
    text-align: right;
  }}
  .topbar .crumb {{
    display: flex;
    align-items: center;
    gap: {space_1};
    min-width: 0;
    /* Claim the leftover width. Flex items default to min-width:auto and
       refuse to shrink below their content, so without this the fixed-size
       prev/next links won and the title — the one label saying where you
       are — collapsed to nothing on a narrow screen. `.current` keeps
       min-width:0 so it ellipsises instead. */
    flex: 1 1 auto;
  }}
  .topbar .sep {{
    color: {text_dim};
  }}
  .topbar .current {{
    color: {text};
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }}
  /* Present only when at least one code cell failed. Sits beside the
     title and jumps to `#rl-error-1`. Batch HTML and watch share this
     markup; watch syncs the top bar on a chrome change. */
  .topbar a.rl-errors {{
    flex: 0 0 auto;
    margin-left: 0.35rem;
    padding: 0.05rem 0.45rem;
    border: {border_width} solid {error_text};
    border-radius: 999px;
    color: {error_text};
    background: {error_bg};
    font-size: 0.75rem;
    font-weight: 600;
    line-height: 1.4;
  }}
  .topbar a.rl-errors:hover {{
    text-decoration: underline;
  }}
  /* Anchor targets must clear the fixed topbar. Without this a link scrolls
     its target to y=0, which is behind the bar — the heading you clicked is
     the one thing you cannot see. Applies to EVERY id, not just the
     generated `heading-N` ones: explicit `{{#anchor}}` headings, footnote
     back-references and block ids are all link targets too. */
  [id] {{
    scroll-margin-top: calc(var(--topbar-h) + {space_2});
  }}
  /* No headings, no sidebar: the column centres in the full viewport.
     A collection file browser, when present, adds `--fb-w` on the left
     of the TOC (or in place of it, when there is no TOC). */
  body.no-toc main {{
    margin-left: max(0px, calc(50% - 480px));
  }}
  body.has-files main {{
    margin-left: max(calc(220px + var(--fb-w)), calc(50% - 480px));
  }}
  body.has-files.no-toc main {{
    margin-left: max(var(--fb-w), calc(50% - 480px));
  }}
  .prose {{
    line-height: {line_height};
    margin-bottom: {space_4};
  }}
  .prose h1 {{
    font-size: 1.8rem;
    color: {accent_primary};
    margin: {space_5} 0 {space_3};
    padding-bottom: 0.4rem;
    border-bottom: {border_width} solid {border};
  }}
  .prose h2 {{
    font-size: 1.4rem;
    color: {accent_secondary};
    margin: 1.8rem 0 0.8rem;
  }}
  .prose h3 {{
    font-size: 1.15rem;
    color: {accent_tertiary};
    margin: 1.4rem 0 0.6rem;
  }}
  .prose p {{
    margin-bottom: {space_3};
  }}
  /* Prose/callout/exercise links. Without this, UA-default `#0000EE` /
     visited `#551A8B` sit on the dark page background at ~2:1 contrast.
     More-specific `.topbar a` / `.page-nav a` / `nav.sidebar a` keep
     their own colors. */
  .prose a, .callout a, .exercise a {{
    color: {link};
    text-decoration: underline;
    text-underline-offset: 0.15em;
  }}
  .prose a:visited, .callout a:visited, .exercise a:visited {{
    color: {link_visited};
  }}
  .prose a:hover, .callout a:hover, .exercise a:hover {{
    color: {accent_tertiary};
  }}
  .prose code {{
    background: {inline_code_bg};
    padding: 0.15rem 0.4rem;
    border-radius: {radius_sm};
    font-size: 0.9em;
  }}
  .prose table {{
    border-collapse: collapse;
    margin: {space_3} 0;
  }}
  .prose th, .prose td {{
    border: none;
    border-bottom: {border_width} solid {table_rule};
    padding: {space_1} 0.8rem;
    text-align: left;
  }}
  .prose th {{
    background: {table_head};
    color: {accent_primary};
    font-weight: 600;
    border-bottom: {border_width} solid {table_rule};
  }}
  .prose tbody tr:nth-child(even) td {{
    background: {table_stripe};
  }}
  .prose img, .callout img {{
    max-width: 100%;
    height: auto;
  }}
  .missing-figure {{
    color: {text_dim};
    font-style: italic;
  }}
  .prose ul, .prose ol {{
    margin: {space_1} 0 {space_3} {space_4};
  }}
  .prose li {{
    margin-bottom: 0.3rem;
  }}
  .prose blockquote {{
    border-left: 3px solid {accent_primary};
    padding-left: {space_3};
    color: {text_dim};
    margin: {space_3} 0;
  }}
  .code-block {{
    margin-bottom: {space_4};
  }}
  /* Source, printed output, and errors. The accent rule marks the cell.
     Plots are siblings of this wrapper, so they stay full width. */
  .rl-cell {{
    margin: 0.2rem 0 0.35rem 0.15rem;
    padding: 0.05rem 0 0.05rem 0.85rem;
    border-left: 3px solid {accent_primary};
  }}
  /* A cell that failed. Same rule, error color, so the red pre is not
     the only signal when the page is long. */
  .rl-cell.rl-cell-error {{
    border-left-color: {error_text};
  }}
  /* Language chip shared by rustlab cells and highlighted prose fences. */
  .rl-lang {{
    font: 600 0.75rem/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif;
    color: var(--rl-text-dim);
    padding: 0.1rem 0 0.35rem;
    user-select: none;
  }}
  /* Source only. Open by default; collapsing leaves the summary, and
     the `.rl-cell` rule still marks output that follows. */
  .rl-src > summary {{
    cursor: pointer;
    list-style: none;
  }}
  .rl-src > summary::-webkit-details-marker {{ display: none; }}
  .rl-src > summary::marker {{ content: ""; }}
  .rl-src > summary::before {{
    content: "▸";
    display: inline-block;
    width: 1.1em;
    color: var(--rl-accent);
  }}
  .rl-src[open] > summary::before {{
    content: "▾";
  }}
  /* Prose fences (bash / python / toml / yaml / text). Same panel colors as a rustlab
     cell: `.source` for code, `.output` for uncolored text. The accent
     rule matches the PDF tcolorbox. */
  .rl-fence {{
    margin: 0.35rem 0 1.1rem 0.15rem;
    padding-left: 0.85rem;
    border-left: 3px solid {accent_primary};
  }}
  .rl-fence .output {{
    margin-top: 0;
  }}
  .rl-fence code {{
    background: transparent;
    padding: 0;
    border-radius: 0;
    font-size: inherit;
  }}
  .source {{
    background: {code_bg};
    border: {border_width} solid {border};
    border-radius: {radius};
    padding: {space_3};
    overflow-x: auto;
    font-family: {font_mono};
    font-size: 0.85rem;
    line-height: 1.5;
    color: {text};
  }}
  .output {{
    background: {output_bg};
    border: {border_width} solid {border};
    border-radius: {radius};
    padding: 0.8rem {space_3};
    margin-top: {space_1};
    color: {text_dim};
    font-family: {font_mono};
    font-size: 0.85rem;
    white-space: pre-wrap;
    line-height: 1.5;
  }}
  /* Table display. Header wash, zebra, and rules are a mix of the theme
     text color into the page background (11%, 6%, 30%). No extra stylesheet
     and no CDN. */
  table.rl-table {{
    border-collapse: collapse;
    margin: 0.6rem 0 0.2rem;
    background: {output_bg};
    color: {text};
    font-family: {font_mono};
    font-size: 0.85rem;
    border: {border_width} solid {table_rule};
    border-radius: {radius};
    overflow: hidden;
  }}
  table.rl-table th {{
    text-align: left;
    font-weight: 600;
    color: {accent_primary};
    background: {table_head};
    border-bottom: {border_width} solid {table_rule};
    padding: 0.4rem 0.8rem;
  }}
  table.rl-table td {{
    padding: 0.3rem 0.8rem;
    border-bottom: {border_width} solid {table_rule};
    color: {text};
  }}
  table.rl-table td.rl-num {{
    text-align: right;
    font-variant-numeric: tabular-nums;
  }}
  table.rl-table tr:last-child td {{
    border-bottom: none;
  }}
  table.rl-table tbody tr:nth-child(even) td {{
    background: {table_stripe};
  }}
  .error {{
    background: {error_bg};
    border: {border_width} solid {error_text};
    border-radius: {radius};
    padding: 0.8rem {space_3};
    margin-top: {space_1};
    color: {error_text};
    font-family: {font_mono};
    font-size: 0.85rem;
    white-space: pre-wrap;
  }}
  .plot-container {{
    background: {bg};
    border: {border_width} solid {border};
    border-radius: {radius_lg};
    margin-top: {space_1};
    height: 450px;
  }}
  .plot-container > div {{
    width: 100%;
    height: 100%;
  }}
  /* Mermaid SVGs: on a normal desktop column, scale to fit so a typical
     gantt (capped label gutter) is fully visible without scrolling. On
     narrow viewports keep the intrinsic width so a deliberately wide
     chart can scroll horizontally instead of shrinking fonts away. */
  figure.mermaid {{
    margin: {space_3} 0;
    max-width: 100%;
    overflow-x: auto;
  }}
  figure.mermaid > svg {{
    display: block;
    height: auto;
    max-width: 100%;
  }}
  main > footer {{
    color: {footer_text};
    font-size: 0.8rem;
    margin-top: 3rem;
    padding-top: {space_3};
    border-top: {border_width} solid {border};
  }}
  .page-nav {{
    display: flex;
    align-items: stretch;
    gap: {space_1};
    margin-top: {space_6};
    padding-top: 1.2rem;
    border-top: {border_width} solid {border};
  }}
  .page-nav a {{
    flex: 1 1 0;
    padding: 0.7rem {space_3};
    background: {bg_secondary};
    border: {border_width} solid {border};
    border-radius: {radius_lg};
    color: {accent_secondary};
    text-decoration: none;
    font-size: 0.9rem;
    transition: background 0.15s, border-color 0.15s;
    min-width: 0;
  }}
  .page-nav a:hover {{
    background: {border};
    border-color: {accent_secondary};
  }}
  .page-nav .label {{
    display: block;
    color: {text_dim};
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    margin-bottom: 0.2rem;
  }}
  .page-nav .title {{
    display: block;
    color: {text};
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }}
  .page-nav .prev {{ text-align: left; }}
  .page-nav .index {{ text-align: center; align-self: center; }}
  .page-nav .next {{ text-align: right; }}
  /* ── Syntax highlighting ── */
  .syn-kw  {{ color: {syn_keyword}; }}
  .syn-fn  {{ color: {syn_function}; }}
  .syn-num {{ color: {syn_number}; }}
  .syn-str {{ color: {syn_string}; }}
  .syn-com {{ color: {syn_comment}; font-style: italic; }}
  .syn-op  {{ color: {syn_operator}; }}
  /* ── Callout blocks ── */
  .callout {{
    border-left: 4px solid;
    border-radius: {radius};
    padding: {space_3} 1.2rem;
    margin: {space_3} 0;
  }}
  .callout-title {{
    font-weight: 700;
    margin-bottom: {space_1};
    font-size: 0.95rem;
  }}
  .callout-note {{
    border-color: {callout_note};
    background: {callout_bg};
  }}
  .callout-note .callout-title {{ color: {callout_note}; }}
  .callout-tip {{
    border-color: {callout_tip};
    background: {callout_bg};
  }}
  .callout-tip .callout-title {{ color: {callout_tip}; }}
  .callout-important {{
    border-color: {callout_important};
    background: {callout_bg};
  }}
  .callout-important .callout-title {{ color: {callout_important}; }}
  .callout-warning {{
    border-color: {callout_warning};
    background: {callout_bg};
  }}
  .callout-warning .callout-title {{ color: {callout_warning}; }}
  .callout-caution {{
    border-color: {callout_caution};
    background: {callout_bg};
  }}
  .callout-caution .callout-title {{ color: {callout_caution}; }}
  /* ── Interactive widgets ── */
  .rl-widget {{
    display: flex;
    align-items: center;
    gap: {space_2};
    margin: {space_2} 0;
    padding: 0.6rem 0.9rem;
    border: {border_width} solid {border};
    border-radius: {radius};
    background: {bg_secondary};
  }}
  .rl-widget-label {{
    font-weight: 600;
    font-size: 0.9rem;
    white-space: nowrap;
    color: {text};
  }}
  .rl-widget-input {{
    flex: 1;
    accent-color: {accent_primary};
  }}
  .rl-widget-value {{
    font-variant-numeric: tabular-nums;
    min-width: 4ch;
    text-align: right;
    color: {accent_primary};
  }}
  .rl-widget-options {{
    flex-wrap: wrap;
  }}
  .rl-widget-choice {{
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.9rem;
    white-space: nowrap;
  }}
  .rl-widget input[type="number"] {{
    flex: 0 0 auto;
    width: 7rem;
    padding: 0.2rem 0.4rem;
    border: {border_width} solid {field_border};
    border-radius: 4px;
    background: {bg};
    color: {text};
  }}
  .rl-widget input:disabled {{
    opacity: 0.65;
    cursor: default;
  }}
  .rl-widget-drives, .rl-widget-note, .rl-drive-note {{
    margin: 0 0 {space_2};
    padding: 0 0.9rem;
    font-size: 0.8rem;
    color: {text_dim};
  }}
  .rl-widget-drives {{
    margin-top: -0.35rem;
  }}
  .rl-widget-drives a {{
    color: {accent_primary};
  }}
  /* Control panel folded into the code section, left of the plot.
     Nested in column 1 so it does not fight the comments track. */
  .rl-drive {{
    display: grid;
    grid-template-columns: 16rem minmax(0, 1fr);
    gap: {space_2};
    margin: {space_2} 0;
    padding: {space_2};
    border: {border_width} solid {border};
    border-radius: {radius_lg};
    background: {bg_secondary};
    align-items: start;
  }}
  .rl-drive-solo {{
    grid-template-columns: minmax(0, 1fr);
  }}
  .rl-drive-controls {{
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }}
  .rl-drive .rl-widget {{
    flex-direction: column;
    align-items: stretch;
    margin: 0;
    padding: 0.15rem 0;
    border: none;
    background: transparent;
    gap: 0.35rem;
  }}
  .rl-drive .rl-widget-label {{
    white-space: normal;
  }}
  .rl-drive .rl-widget-input[type="range"] {{
    width: 100%;
  }}
  .rl-drive-plot {{
    min-width: 0;
  }}
  .rl-drive-plot .plot-container {{
    margin-top: 0;
  }}
  .rl-drive-note {{
    margin: 0.35rem 0 0;
    padding: 0;
  }}
  @keyframes rl-plot-flash {{
    0% {{ outline: 2px solid {accent_primary}; outline-offset: 2px; }}
    100% {{ outline-color: transparent; }}
  }}
  .rl-plot-flash {{
    animation: rl-plot-flash 700ms ease-out 1;
  }}
  @media (max-width: 799px) {{
    .rl-drive {{
      grid-template-columns: minmax(0, 1fr);
    }}
    /* Intrinsic gantt width + horizontal scroll on narrow viewports. */
    figure.mermaid > svg {{
      max-width: none;
    }}
  }}
  /* ── Exercise / solution blocks ── */
  .exercise {{
    border: {border_width} solid {border};
    border-radius: {radius_lg};
    padding: 1.2rem;
    margin: {space_4} 0;
    background: {bg_secondary};
  }}
  .exercise-title {{
    font-weight: 700;
    color: {accent_primary};
    margin-bottom: 0.8rem;
    font-size: 1.05rem;
  }}
  .solution {{
    margin-top: {space_3};
  }}
  .solution > summary {{
    cursor: pointer;
    color: {accent_secondary};
    font-weight: 600;
    padding: 0.3rem 0;
  }}
  /* ── Collapsible code output ── */
  .code-details > summary {{
    cursor: pointer;
    color: {accent_secondary};
    font-weight: 600;
    padding: 0.4rem 0;
  }}
  /* ── Image grid ── */
  .image-grid {{
    display: grid;
    gap: {space_1};
    margin-top: {space_1};
  }}
  /* ── Responsive: collapse sidebar on narrow screens ── */
  @media (max-width: 768px) {{
    nav.sidebar {{
      transform: translateX(-100%);
    }}
    nav.sidebar.open {{
      transform: translateX(0);
    }}
    .nav-toggle {{
      display: block;
    }}
    main {{
      margin-left: 0;
      padding: calc(var(--topbar-h) + {space_3}) {space_3} {space_5};
    }}
    /* Leave room for the hamburger, which sits over the topbar's left
       end. no-toc pages have no hamburger — don't reserve 3rem of the
       narrowest layout for a button that doesn't exist. */
    body:not(.no-toc) .topbar {{
      padding-left: 3rem;
    }}
    /* The file browser overlays on a narrow screen (`--fb-w: 0` in its
       own stylesheet) instead of reserving a second column beside the
       off-canvas TOC. */
    body.has-files main,
    body.has-files.no-toc main {{
      margin-left: 0;
      padding: calc(var(--topbar-h) + {space_3}) {space_3} {space_5};
    }}
    .topbar a.prev, .topbar a.next {{
      max-width: 28%;
    }}
  }}
{file_css}{site_css}
</style>
{site_links}</head>
<body{body_class}>
{site_header}{topbar_block}{files_block}{sidebar_block}<main>
{body}{footer_nav}{site_footer}
{site_footer_html}</main>
</body>
</html>
"##,
        title = escape_html(title),
        nonce_attr = nonce_attr(nonce),
        body_class = body_class,
        topbar_block = topbar_block,
        files_block = files_block,
        file_css = file_css,
        site_css = crate::site::css(&site, theme),
        site_links = crate::site::head_links(&site, site_rel_dir),
        site_header = crate::site::header_element(&site),
        site_footer = crate::site::footer_element(&site),
        site_footer_html = crate::site::footer_fragment(&site),
        sidebar_block = sidebar_block,
        footer_nav = footer_nav,
        body = body,
        color_scheme = c.color_scheme(),
        theme_vars = {
            let vars = resolved.css_custom_properties();
            if comment_mode.show || comment_mode.toggle.is_some() || comment_mode.annotate {
                vars
            } else {
                // A comments-off page must not mention the mark/note class
                // names. The theme tokens share those names (`--rl-cm-mark-bg`).
                vars.lines()
                    .filter(|l| !l.contains("rl-cm-"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        },
        font_body = resolved.font_body_css(),
        font_mono = resolved.font_mono_css(),
        font_size = resolved.font_size_css(),
        line_height = resolved.line_height_css(),
        measure = resolved.measure_css(),
        radius = resolved.radius_css(),
        radius_sm = resolved.radius_sm_css(),
        radius_lg = resolved.radius_lg_css(),
        border_width = resolved.border_width_css(),
        space_1 = resolved.space_css(1),
        space_2 = resolved.space_css(2),
        space_3 = resolved.space_css(3),
        space_4 = resolved.space_css(4),
        space_5 = resolved.space_css(5),
        space_6 = resolved.space_css(6),
        table_head = resolved.table_head_css(),
        table_stripe = resolved.table_stripe_css(),
        table_rule = resolved.table_rule_css(),
        callout_note = resolved.callout_note_css(),
        callout_tip = resolved.callout_tip_css(),
        callout_important = resolved.callout_important_css(),
        callout_warning = resolved.callout_warning_css(),
        callout_caution = resolved.callout_caution_css(),
        callout_bg = resolved.callout_bg_css(),
        link = resolved.link_css(),
        link_visited = resolved.link_visited_css(),
        bg = c.css_var("bg"),
        bg_secondary = c.css_var("bg-secondary"),
        text = c.css_var("text"),
        text_dim = c.css_var("text-dim"),
        field_border = c.field_border_css(),
        border = c.css_var("border"),
        border_subtle = c.css_var("border-subtle"),
        accent_primary = c.css_var("accent-primary"),
        accent_secondary = c.css_var("accent-secondary"),
        accent_tertiary = c.css_var("accent-tertiary"),
        code_bg = c.css_var("code-bg"),
        output_bg = c.css_var("output-bg"),
        inline_code_bg = c.css_var("inline-code-bg"),
        error_bg = c.css_var("error-bg"),
        error_text = c.css_var("error-text"),
        footer_text = c.css_var("footer-text"),
        syn_keyword = c.css_var("syn-keyword"),
        syn_function = c.css_var("syn-function"),
        syn_number = c.css_var("syn-number"),
        syn_string = c.css_var("syn-string"),
        syn_comment = c.css_var("syn-comment"),
        syn_operator = c.css_var("syn-operator"),
    );
    if comment_mode.toggle.is_some() {
        let script = crate::comments::toggle_script(nonce);
        if let Some(i) = page.find("<main>") {
            page.insert_str(i, &format!("{script}\n"));
        }
    }
    if comment_mode.show || comment_mode.toggle.is_some() {
        // The sizer is outside <main> and before its script, so the
        // script sees it and a live reload of <main> does not drop it.
        let sizer = crate::comments::column_sizer_html();
        let script = crate::comments::margin_script(nonce);
        if let Some(i) = page.rfind("</body>") {
            page.insert_str(i, &format!("{sizer}\n{script}"));
        }
    }
    if comment_mode.annotate {
        let chrome = format!(
            "{}{}",
            crate::comments::annotate_chrome(),
            crate::comments::annotate_script(nonce)
        );
        if let Some(i) = page.rfind("</body>") {
            page.insert_str(i, &chrome);
        }
    }
    page
}

/// Pixel height for the `.plot-container` so that stacked subplots are not
/// crushed into the default 450px slot. Single row keeps the historical
/// 450px; each extra row adds another full slot.
fn plot_container_height(rows: usize) -> usize {
    let rows = rows.max(1);
    450 + (rows - 1) * 350
}

/// CSS class suffix and default-title label for each callout kind.
pub(crate) fn callout_style(kind: CalloutKind) -> (&'static str, &'static str) {
    let class = match kind {
        CalloutKind::Note => "note",
        CalloutKind::Tip => "tip",
        CalloutKind::Important => "important",
        CalloutKind::Warning => "warning",
        CalloutKind::Caution => "caution",
    };
    (class, kind.default_label())
}

/// Pulldown-cmark feature set used by every notebook markdown parse —
/// the GFM superset that GitHub and Obsidian both render natively.
/// Format-specific renderers (e.g. LaTeX) can layer extra flags on top.
pub(crate) fn notebook_md_options() -> Options {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    opts
}

/// Parse `md` with `opts`, demoting GFM strikethrough spans delimited by a
/// *single* tilde back to literal `~` text events.
///
/// pulldown-cmark's `ENABLE_STRIKETHROUGH` accepts one-tilde runs (`~word~`)
/// as well as `~~word~~`, so prose like "swap ~this~ out" renders struck
/// through. Only double-tilde spans should be strikethrough; the parser has
/// no option for that, so the delimiter width is checked against each span's
/// source range instead.
pub(crate) fn parse_single_tilde_safe<'a>(md: &'a str, opts: Options) -> Vec<Event<'a>> {
    let bytes = md.as_bytes();
    let mut events = Vec::new();
    // Parallel to the parser's open-strikethrough nesting: `true` entries are
    // single-tilde spans being demoted to literal text.
    let mut demoted: Vec<bool> = Vec::new();
    for (event, range) in Parser::new_ext(md, opts).into_offset_iter() {
        match event {
            Event::Start(Tag::Strikethrough) => {
                // The range covers the whole span, delimiters included.
                let single = range.end > range.start + 1
                    && bytes[range.start] == b'~'
                    && bytes[range.start + 1] != b'~';
                demoted.push(single);
                if single {
                    events.push(Event::Text("~".into()));
                } else {
                    events.push(event);
                }
            }
            Event::End(TagEnd::Strikethrough) => {
                if demoted.pop().unwrap_or(false) {
                    events.push(Event::Text("~".into()));
                } else {
                    events.push(event);
                }
            }
            other => events.push(other),
        }
    }
    events
}

/// Shared markdown → HTML pipeline used for HTML prose, callouts, and the
/// JSON target's `html` fields: math spans are stashed before CommonMark can
/// eat their backslashes (see [`protect_math`]), single-tilde strikethrough
/// is demoted to literal text, and math is restored with the currency-safe
/// `\(…\)` / `\[…\]` delimiters.
pub(crate) fn markdown_to_html(md: &str) -> String {
    markdown_to_html_linked(md, None, None)
}

/// [`markdown_to_html`] with cross-notebook link resolution.
///
/// Destinations are rewritten on `Event::Start(Tag::Link)` — after the
/// parser has resolved reference-style definitions and separated titles,
/// and only for real links: text, code spans, and fenced blocks never
/// produce link events, so `` `[x](a.md)` `` stays byte-identical.
///
/// When `assets` is set, markdown images and a safe raw `<img src alt>`
/// are copied into the plot directory and the emitted `src` is that copy.
pub(crate) fn markdown_to_html_linked(
    md: &str,
    link: Option<&LinkMode>,
    mut assets: Option<&mut crate::prose_media::ProseAssets<'_>>,
) -> String {
    let prepared = crate::comments::prepare(md);
    let source = prepared.as_str(md);
    let (protected, math) = protect_math(source);
    let mut events = parse_single_tilde_safe(&protected, notebook_md_options());
    if let Some(assets) = assets.as_mut() {
        for ev in events.iter_mut() {
            if let Event::Html(s) | Event::InlineHtml(s) = ev {
                let rewritten = assets.stash_safe_imgs(s);
                *s = rewritten.into();
            }
        }
    }
    // Security: raw HTML from notebook markdown goes through the allow-list
    // sanitizer (XSS on watch); dangerous URL schemes are neutralised.
    sanitize_raw_html_events(&mut events);
    sanitize_dangerous_urls(&mut events);
    if let Some(mode) = link {
        rewrite_link_events(&mut events, mode);
    }
    let events = if let Some(assets) = assets.as_mut() {
        rewrite_prose_images(events, assets)
    } else {
        events
    };
    let events = rewrite_prose_fences(events);
    let mut html = String::new();
    push_html(&mut html, events.into_iter());
    let html = restore_math(&html, &math);
    let html = if let Some(assets) = assets.as_ref() {
        assets.restore_stashed(&html)
    } else {
        html
    };
    crate::comments::restore(&html, &prepared)
}

/// Turn markdown image events into a placed `<img>` (or a placeholder).
fn rewrite_prose_images<'b>(
    events: Vec<Event<'b>>,
    assets: &mut crate::prose_media::ProseAssets<'_>,
) -> Vec<Event<'b>> {
    let mut out = Vec::with_capacity(events.len());
    let mut iter = events.into_iter();
    while let Some(ev) = iter.next() {
        match ev {
            Event::Start(Tag::Image { dest_url, .. }) => {
                let src = dest_url.into_string();
                let mut alt = String::new();
                for inner in iter.by_ref() {
                    match inner {
                        Event::End(TagEnd::Image) => break,
                        Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                        _ => {}
                    }
                }
                out.push(Event::Html(assets.html_for(&src, &alt).into()));
            }
            other => out.push(other),
        }
    }
    out
}

/// Run every raw HTML / inline HTML event through [`sanitize_html_fragment`]
/// so `<script>`, event handlers, `<iframe>`, etc. never reach the watch
/// origin, while attribute-free formatting tags (`<b>`, `<br>`,
/// `<details>`, …) keep working. The result is emitted as `Event::Html`
/// because it is already safe markup (pushing it as `Event::Text` would
/// escape it a second time and readers would see literal `&lt;b&gt;`).
pub(crate) fn sanitize_raw_html_events(events: &mut Vec<Event<'_>>) {
    let mut out = Vec::with_capacity(events.len());
    for ev in events.drain(..) {
        match ev {
            Event::Html(s) => out.push(Event::Html(sanitize_html_fragment(&s).into())),
            Event::InlineHtml(s) => out.push(Event::InlineHtml(sanitize_html_fragment(&s).into())),
            other => out.push(other),
        }
    }
    *events = out;
}

/// Tags that may pass through raw markdown HTML **without any attributes**.
/// No attributes means no `on*` handlers, no `href`/`src`, no `style`; the
/// names exclude anything that loads or executes (`script`, `style`,
/// `iframe`, `object`, `embed`, `link`, `meta`, `base`, `form`, `img`,
/// `a`, `svg`, `math`, `template`, …). Authors write markdown for links
/// and images.
const ALLOWED_RAW_TAGS: &[&str] = &[
    "abbr",
    "b",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "small",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

/// True for `<tag>`, `</tag>`, `<tag/>` and `<tag />` where `tag` is in
/// [`ALLOWED_RAW_TAGS`] — and nothing else (no attributes at all).
fn is_allowed_raw_tag(tag: &str) -> bool {
    let inner = match tag.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
        Some(i) => i,
        None => return false,
    };
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    let inner = inner.trim_end();
    let inner = inner.strip_suffix('/').unwrap_or(inner).trim_end();
    if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    let name = inner.to_ascii_lowercase();
    ALLOWED_RAW_TAGS.contains(&name.as_str())
}

/// Sanitize one raw-HTML fragment: HTML comments are dropped, attribute-
/// free tags from [`ALLOWED_RAW_TAGS`] pass through, and every other `<`
/// (unknown tag, any tag carrying attributes, `<script>`, stray brackets)
/// is escaped along with the surrounding text.
pub(crate) fn sanitize_html_fragment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(lt) = rest.find('<') {
        out.push_str(&escape_html(&rest[..lt]));
        let tail = &rest[lt..];
        if let Some(after) = tail.strip_prefix("<!--") {
            // Comment: drop it entirely (an unterminated one swallows the
            // remainder, matching how browsers treat it).
            rest = match after.find("-->") {
                Some(end) => &after[end + 3..],
                None => "",
            };
            continue;
        }
        if let Some(gt) = tail.find('>') {
            let tag = &tail[..=gt];
            if is_allowed_raw_tag(tag) {
                out.push_str(tag);
                rest = &tail[gt + 1..];
                continue;
            }
        }
        out.push_str("&lt;");
        rest = &tail[1..];
    }
    out.push_str(&escape_html(rest));
    out
}

pub(crate) fn sanitize_dangerous_urls(events: &mut [Event<'_>]) {
    for ev in events.iter_mut() {
        match ev {
            Event::Start(Tag::Link { dest_url, .. }) if is_dangerous_url(dest_url) => {
                *dest_url = "#".into();
            }
            // Inline `data:image/*` is fine in an <img> (no script context);
            // every other dangerous scheme is dropped.
            Event::Start(Tag::Image { dest_url, .. })
                if is_dangerous_url(dest_url) && !is_data_image_url(dest_url) =>
            {
                *dest_url = "".into();
            }
            _ => {}
        }
    }
}

/// `data:image/...` — safe as an `<img src>` (browsers never execute
/// script from an image, SVG included).
pub(crate) fn is_data_image_url(url: &str) -> bool {
    scheme_normalised(url).starts_with("data:image/")
}

/// Lowercase `url` with ASCII whitespace and control characters removed,
/// which is what browsers do to a URL before reading its scheme — so
/// `java\tscript:` and `jav&#x0A;ascript:` cannot slip past a prefix test.
fn scheme_normalised(url: &str) -> String {
    url.chars()
        .filter(|c| !c.is_ascii_control() && !c.is_ascii_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Apply [`LinkMode`] resolution to every link-open event in place. Shared
/// with the index-page body renderer, which runs its own event pipeline.
pub(crate) fn rewrite_link_events(events: &mut Vec<Event<'_>>, mode: &LinkMode) {
    // Titles are matched against the destination as written, so this runs
    // before the hrefs below are rewritten.
    *events = retitle_links(std::mem::take(events), mode, "html");
    for ev in events.iter_mut() {
        if let Event::Start(Tag::Link { dest_url, .. }) = ev {
            if is_dangerous_url(dest_url) {
                *dest_url = "#".into();
                continue;
            }
            if let Some(new) = rewrite_link_dest(dest_url, mode) {
                *dest_url = new.into();
            }
        }
    }
}

/// Give an unlabelled cross-notebook link its target's title.
///
/// A link is retitled only when its destination resolves (per `mode`, to
/// the `target_ext` artifacts) to a notebook in `mode`'s title map and its
/// text is plain text that names no more than the target: empty, the
/// path or file name with or without `.md`, or the `name § Section` text
/// that `[[name#Section]]` expands to. Any other text, or text with
/// markup (code spans, emphasis), is an explicit label and is kept. The
/// title goes in as a `Text` event, so each emitter escapes it.
pub(crate) fn retitle_links<'a>(
    events: Vec<Event<'a>>,
    mode: &LinkMode,
    target_ext: &str,
) -> Vec<Event<'a>> {
    let titles = mode.titles();
    if titles.is_empty() {
        return events;
    }
    let mut out = Vec::with_capacity(events.len());
    let mut iter = events.into_iter();
    while let Some(ev) = iter.next() {
        let found = match &ev {
            Event::Start(Tag::Link { dest_url, .. }) => {
                resolve_link_dest(dest_url, mode, target_ext, true)
                    .and_then(|r| r.key)
                    .and_then(|k| titles.get(&k))
                    .map(|title| (title.clone(), dest_url.to_string()))
            }
            _ => None,
        };
        out.push(ev);
        let Some((title, dest)) = found else {
            continue;
        };
        let mut inner = Vec::new();
        let mut end = None;
        for e in iter.by_ref() {
            if matches!(e, Event::End(TagEnd::Link)) {
                end = Some(e);
                break;
            }
            inner.push(e);
        }
        let text = inner.iter().try_fold(String::new(), |mut acc, e| match e {
            Event::Text(t) => {
                acc.push_str(t);
                Some(acc)
            }
            _ => None,
        });
        match text.and_then(|t| default_link_text(&t, &dest, &title)) {
            Some(new) => out.push(Event::Text(new.into())),
            None => out.extend(inner),
        }
        out.extend(end);
    }
    out
}

/// The retitled text when `text` is one of the defaults the renderer
/// writes for an unlabelled link to `dest`, else `None`.
fn default_link_text(text: &str, dest: &str, title: &str) -> Option<String> {
    let (path, fragment) = match dest.find('#') {
        Some(at) => (&dest[..at], &dest[at + 1..]),
        None => (dest, ""),
    };
    let path = percent_decode(path);
    let stem = path.strip_suffix(".md").unwrap_or(&path);
    let base = stem.rsplit('/').next().unwrap_or(stem);
    let base_md = format!("{base}.md");
    let text = text.trim();
    if text.is_empty() || [stem, path.as_str(), base, base_md.as_str()].contains(&text) {
        return Some(title.to_string());
    }
    if !fragment.is_empty() {
        for name in [stem, base] {
            if let Some(section) = text.strip_prefix(name).and_then(|r| r.strip_prefix(" § ")) {
                return Some(format!("{title} § {section}"));
            }
        }
    }
    None
}

/// `javascript:`, `data:`, `vbscript:`, `blob:` — never emit as href (and
/// only `data:image/*` as an image src, see [`sanitize_dangerous_urls`]).
pub(crate) fn is_dangerous_url(url: &str) -> bool {
    let cleaned = scheme_normalised(url);
    let scheme: String = cleaned
        .chars()
        .take_while(|c| *c != ':' && *c != '/' && *c != '?' && *c != '#')
        .collect();
    matches!(scheme.as_str(), "javascript" | "data" | "vbscript" | "blob") && cleaned.contains(':')
}

/// Render a Mermaid block into the HTML body. Inline SVG on success;
/// verbatim source in a `<pre>` on failure or when the `mermaid` feature
/// is disabled at build time.
fn emit_mermaid_html(
    body: &mut String,
    source: &str,
    _plot_dir: &std::path::Path,
    _theme: &ThemeColors,
) {
    #[cfg(feature = "mermaid")]
    {
        match crate::mermaid::render_to_svg_string(source, _plot_dir, _theme) {
            Ok(svg) => {
                body.push_str(&strip_xml_decl(&svg));
                body.push('\n');
                return;
            }
            Err(e) => {
                eprintln!("warning: mermaid render failed, embedding source: {e}");
            }
        }
    }
    #[cfg(not(feature = "mermaid"))]
    {
        warn_mermaid_disabled_once();
    }
    body.push_str("<pre class=\"mermaid-source\"><code>");
    body.push_str(&escape_html(source));
    body.push_str("</code></pre>\n");
}

/// Strip an XML declaration `<?xml ... ?>` from the start of an SVG
/// string so it inlines cleanly inside HTML. Whitespace before the
/// declaration is preserved as-is (the renderer typically emits none).
/// Only the mermaid renderer produces that SVG.
#[cfg(feature = "mermaid")]
fn strip_xml_decl(svg: &str) -> &str {
    let trimmed = svg.trim_start();
    if let Some(rest) = trimmed.strip_prefix("<?xml") {
        if let Some(end) = rest.find("?>") {
            return rest[end + 2..].trim_start();
        }
    }
    svg
}

#[cfg(not(feature = "mermaid"))]
fn warn_mermaid_disabled_once() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        eprintln!(
            "warning: rustlab-notebook built without 'mermaid' feature. \
             Mermaid blocks rendered as verbatim source."
        );
    }
}

fn index_link_label(nav: &NotebookNav) -> &str {
    nav.index_label
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Index")
}

fn build_footer_nav(nav: &NotebookNav) -> String {
    if nav.prev.is_none() && nav.next.is_none() && nav.index_href.is_none() {
        return String::new();
    }
    let mut out = String::from("<nav class=\"page-nav\">\n");
    if let Some((title, href)) = &nav.prev {
        out.push_str(&format!(
            "  <a class=\"prev\" href=\"{href}\"><span class=\"label\">&larr; Previous</span><span class=\"title\">{title}</span></a>\n",
            href = escape_html(href),
            title = escape_html(title),
        ));
    }
    if let Some(href) = &nav.index_href {
        let label = escape_html(index_link_label(nav));
        out.push_str(&format!(
            "  <a class=\"index\" href=\"{href}\"><span class=\"title\">{label}</span></a>\n",
            href = escape_html(href),
        ));
    }
    if let Some((title, href)) = &nav.next {
        out.push_str(&format!(
            "  <a class=\"next\" href=\"{href}\"><span class=\"label\">Next &rarr;</span><span class=\"title\">{title}</span></a>\n",
            href = escape_html(href),
            title = escape_html(title),
        ));
    }
    out.push_str("</nav>\n");
    out
}

/// Scan HTML for <h1>–<h3> tags. For each heading found:
/// 1. Inject an `id` attribute so nav links can scroll to it.
/// 2. Append a nav link to `nav`.
/// Returns the modified HTML.
///
/// Generated ids are GitHub-style slugs of the heading text
/// (`## Section Two` → `id="section-two"`), deduped `-1`, `-2`, … within
/// the page — so `[details](other.md#section-two)` written the natural
/// way lands on a real anchor. `used` carries every id seen so far on the
/// page (explicit anchors included: a generated slug must never collide
/// with one). A heading whose label slugs to nothing (math-only) falls
/// back to positional `heading-N` via `idx`.
///
/// ONE pass, taking the earliest heading of any level from the cursor. The
/// old shape — a full-document pass per level — emitted every h1 to the nav
/// before any h2 and numbered `heading-N` in that grouped order, so any
/// prose block with more than one heading (the common case: contiguous
/// prose between code fences is a single block) got a sidebar whose order
/// and implied nesting contradicted the page.

/// Pick the anchor id for one heading.
///
/// An explicit id wins and is recorded in `used` (h1–h3 only — callers
/// that walk h4–h6 must not pass those through here). Otherwise the id is
/// [`slugify_heading`] of `plain`, then positional `heading-N` when that
/// slug is empty, then a `-n` suffix when the id is already taken.
pub(crate) fn assign_heading_id(
    explicit: Option<&str>,
    plain: &str,
    used: &mut HashSet<String>,
    empty_idx: &mut usize,
) -> String {
    if let Some(existing) = explicit {
        let id = existing.to_string();
        used.insert(id.clone());
        return id;
    }
    let base = slugify_heading(plain);
    let id = if base.is_empty() {
        *empty_idx += 1;
        format!("heading-{empty_idx}")
    } else {
        base
    };
    let id = if used.contains(&id) {
        let mut n = 1;
        loop {
            let cand = format!("{id}-{n}");
            if !used.contains(&cand) {
                break cand;
            }
            n += 1;
        }
    } else {
        id
    };
    used.insert(id.clone());
    id
}

/// Anchor id a LaTeX heading should emit, if any.
///
/// h1–h3 always get an id when the heading has text, code, or math (or an
/// explicit id). h4–h6 get one only when the author wrote `{#id}`, and
/// that id does not occupy the generated-slug dedup set — HTML inject only
/// walks h1–h3, and `check` treats generated h4–h6 anchors as missing.
pub(crate) fn heading_anchor(
    level: HeadingLevel,
    explicit: Option<&str>,
    plain: &str,
    saw: bool,
    used: &mut HashSet<String>,
    empty_idx: &mut usize,
) -> Option<String> {
    let tracked = matches!(
        level,
        HeadingLevel::H1 | HeadingLevel::H2 | HeadingLevel::H3
    );
    if let Some(id) = explicit {
        if tracked {
            return Some(assign_heading_id(Some(id), plain, used, empty_idx));
        }
        return Some(id.to_string());
    }
    if !tracked || !saw {
        return None;
    }
    Some(assign_heading_id(None, plain, used, empty_idx))
}

/// Record every heading anchor `md` will emit, in document order.
///
/// `used` / `empty_idx` carry dedup state across blocks so the second
/// `## Setup` on a later block is `setup-1`, matching [`inject_heading_ids`].
/// Math source is omitted from the slug (HTML strips `\(…\)` before
/// slugging). Wikilinks are expanded first so `[[#Heading]]` is a link,
/// not heading text.
pub(crate) fn collect_prose_anchors(
    md: &str,
    anchors: &mut HashSet<String>,
    used: &mut HashSet<String>,
    empty_idx: &mut usize,
) {
    let md = transform_wikilinks(md);
    let mut opts = notebook_md_options();
    opts.insert(Options::ENABLE_MATH);
    let events = parse_single_tilde_safe(&md, opts);
    let mut heading: Option<(HeadingLevel, Option<String>, String, bool)> = None;
    for event in events {
        match event {
            Event::Start(Tag::Heading { level, id, .. }) => {
                heading = Some((level, id.map(|s| s.to_string()), String::new(), false));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, explicit, plain, saw)) = heading.take() {
                    if let Some(id) =
                        heading_anchor(level, explicit.as_deref(), &plain, saw, used, empty_idx)
                    {
                        anchors.insert(id);
                    }
                }
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some((_, _, plain, saw)) = heading.as_mut() {
                    plain.push_str(&t);
                    *saw = true;
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, _, plain, saw)) = heading.as_mut() {
                    plain.push(' ');
                    *saw = true;
                }
            }
            Event::InlineMath(_) | Event::DisplayMath(_) => {
                if let Some((_, _, _, saw)) = heading.as_mut() {
                    *saw = true;
                }
            }
            _ => {}
        }
    }
}

fn inject_heading_ids(
    html: &str,
    nav: &mut String,
    idx: &mut usize,
    used: &mut HashSet<String>,
) -> String {
    const TAGS: [&str; 3] = ["h1", "h2", "h3"];
    let mut result = html.to_string();
    let mut search_from = 0;
    // Per-level next-match cache. Recomputing every level from the cursor
    // on every iteration made a level with NO remaining matches scan to
    // end-of-document once per heading — 25x slower on the common
    // all-`##` notebook. A cache entry stays valid across iterations:
    // id insertion cannot create a new `<hN` (it lands inside a tag), so
    // only positions past an edit shift (by the insertion length) and
    // only entries behind the cursor go stale.
    let mut next: [Option<(usize, usize)>; 3] = [None; 3];
    let mut dirty: [bool; 3] = [true; 3];
    loop {
        // Match `<hN>` *and* `<hN ...>`: pulldown-cmark emits an explicit
        // id for `## Title {#anchor}`, and matching only the bare tag
        // skipped those headings entirely — no TOC entry at all, which
        // hit exactly the notebooks using anchors for deep links.
        for k in 0..3 {
            if dirty[k] {
                next[k] = find_heading_open(&result[search_from..], TAGS[k])
                    .map(|(rel, len)| (search_from + rel, len));
                dirty[k] = false;
            }
        }
        let found = (0..3)
            .filter_map(|k| next[k].map(|(at, len)| (k, at, len)))
            .min_by_key(|&(_, at, _)| at);
        let Some((tag_idx, abs_open, open_len)) = found else {
            break;
        };
        let tag = TAGS[tag_idx];
        // A cache adjustment closure, applied after every cursor move:
        // shift positions past an edit by `delta`, invalidate anything
        // now behind the cursor (a malformed nested `<hN` can sit inside
        // the heading just consumed).
        let advance = |next: &mut [Option<(usize, usize)>; 3],
                       dirty: &mut [bool; 3],
                       edit_at: usize,
                       delta: isize,
                       cursor: usize| {
            for k in 0..3 {
                if let Some((at, len)) = next[k] {
                    let at = if delta != 0 && at > edit_at {
                        (at as isize + delta) as usize
                    } else {
                        at
                    };
                    if at < cursor {
                        dirty[k] = true;
                    } else {
                        next[k] = Some((at, len));
                    }
                }
            }
        };
        // The consumed level's cached match is spent either way.
        dirty[tag_idx] = true;
        let close = format!("</{tag}>");
        let content_start = abs_open + open_len;
        let Some(rel_end) = result[content_start..].find(&close) else {
            // Unterminated heading: step past it so another level can still
            // match later in the document.
            search_from = content_start;
            advance(&mut next, &mut dirty, 0, 0, search_from);
            continue;
        };
        let content = result[content_start..content_start + rel_end].to_string();
        let clean = strip_tags(&content);
        if !clean.is_empty() {
            let open_tag = result[abs_open..abs_open + open_len].to_string();
            // An explicit `{#anchor}` already produced an id, and other
            // pages may link to it — keep it and point the TOC there
            // rather than overwriting someone's stable anchor.
            let explicit = existing_id(&open_tag);
            let id = assign_heading_id(explicit.as_deref(), &clean, used, idx);
            let new_open = if explicit.is_some() {
                open_tag.clone()
            } else {
                let inner = open_tag
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_string();
                format!("<{inner} id=\"{id}\">")
            };
            let delta = new_open.len() as isize - open_len as isize;
            result.replace_range(abs_open..abs_open + open_len, &new_open);
            // `clean` came out of already-rendered HTML, so its entities
            // are encoded already — `strip_tags` only removes tag spans
            // and leaves them alone. Escaping again turned a heading's
            // `&` into `&amp;amp;`, which the sidebar displayed literally.
            nav.push_str(&format!(
                "  <a href=\"#{id}\" class=\"{tag}\">{text}</a>\n",
                id = id,
                tag = tag,
                text = clean,
            ));
            search_from = abs_open + new_open.len() + rel_end + close.len();
            advance(&mut next, &mut dirty, abs_open, delta, search_from);
        } else {
            search_from = content_start + rel_end + close.len();
            advance(&mut next, &mut dirty, 0, 0, search_from);
        }
    }
    result
}

/// Find the next `<hN>` or `<hN ...>` open tag, returning `(offset, len)`.
fn find_heading_open(hay: &str, tag: &str) -> Option<(usize, usize)> {
    let needle = format!("<{tag}");
    let mut from = 0;
    while let Some(rel) = hay[from..].find(&needle) {
        let start = from + rel;
        let after = start + needle.len();
        match hay[after..].chars().next() {
            // `<h1>` or `<h1 id=…>` — but not `<h11>` or `<hr>`.
            Some('>') => return Some((start, after - start + 1)),
            Some(c) if c.is_whitespace() => {
                // Quote-aware: a raw-HTML heading can carry `>` inside an
                // attribute value (`<h2 title="a > b">`), and cutting the
                // tag there spliced the injected id into the attribute.
                match end_of_open_tag(hay, start) {
                    Some(end) => return Some((start, end - start)),
                    // Unterminated (an unbalanced quote swallows every
                    // later `>`): skip this candidate rather than abandon
                    // the level — propagating None here silently dropped
                    // every well-formed same-level heading after it.
                    None => from = after,
                }
            }
            _ => from = after,
        }
    }
    None
}

/// Byte offset just past the `>` closing the tag that opens at `start`
/// (`s[start]` must be `<`). `>` inside quoted attribute values does not
/// terminate the tag. `None` when unterminated.
fn end_of_open_tag(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'>' => return Some(i + 1),
                _ => {}
            },
        }
    }
    None
}

/// GitHub-style slug for a heading label: what `## Section Two` should
/// use as its anchor (`section-two`) so cross-notebook fragments written
/// the way people naturally write them actually land somewhere.
///
/// The input is the TOC label — already-rendered HTML with tags stripped —
/// so entities are decoded first (`&amp;` is one character of text) and
/// restored math spans are dropped entirely (their TeX source would slug
/// into garbage, and GitHub-flavoured anchors skip code/math too).
/// Rules, matching GitHub's anchor algorithm: lowercase; letters, digits,
/// `-` and `_` kept (unicode included); whitespace becomes `-`; all other
/// punctuation dropped. May return an empty string (math-only or
/// punctuation-only headings) — callers fall back to `heading-N`.
pub(crate) fn slugify_heading(label: &str) -> String {
    // Drop math spans: `\(…\)` / `\[…\]` restored by the math pipeline.
    let mut text = String::with_capacity(label.len());
    let chars: Vec<char> = label.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && matches!(chars.get(i + 1), Some('(') | Some('[')) {
            let closer = if chars[i + 1] == '(' { ')' } else { ']' };
            i += 2;
            while i < chars.len() {
                if chars[i] == '\\' && chars.get(i + 1) == Some(&closer) {
                    i += 2;
                    break;
                }
                i += 1;
            }
        } else {
            text.push(chars[i]);
            i += 1;
        }
    }
    // Decode the entities escape_html-rendered text can carry.
    let text = text
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let mut slug = String::with_capacity(text.len());
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' {
            for lc in c.to_lowercase() {
                slug.push(lc);
            }
        } else if c.is_whitespace() {
            slug.push('-');
        }
        // Everything else (punctuation, symbols) is dropped.
    }
    slug
}

/// The value of an `id="…"` attribute already present on an open tag.
///
/// Boundary-checked: `id` must start its own attribute name. A bare
/// substring search matched `data-id="…"`, stealing an anchor nothing on
/// the page carries — the heading got no id and the TOC entry went dead.
fn existing_id(open_tag: &str) -> Option<String> {
    let bytes = open_tag.as_bytes();
    let mut from = 0;
    while let Some(rel) = open_tag[from..].find("id=\"") {
        let at = from + rel;
        if at > 0 && bytes[at - 1].is_ascii_whitespace() {
            let vstart = at + 4;
            let end = open_tag[vstart..].find('"')?;
            return Some(open_tag[vstart..vstart + end].to_string());
        }
        from = at + 4;
    }
    None
}

/// Remove HTML tag spans, leaving text and entity references intact.
///
/// Three things here are deliberately NOT treated as tags:
/// - **Restored math.** `markdown_to_html_linked` restores `\(…\)` / `\[…\]`
///   spans as plain text *after* pulldown escaping, so `$a<b$` arrives here
///   as a literal `\(a<b\)`. Treating that `<` as a tag opener swallowed to
///   the next `>` — `$a<b$ and $c>d$` spliced into `\(ad\)`, a label the
///   heading never said, with delimiters balanced so nothing looked wrong.
///   Delimited math is copied verbatim.
/// - **A `<` not followed by a tag-name character** (`$E > 0$`, `a < b`):
///   plain text in HTML's data state, kept.
/// - **Comments** are skipped to their `-->`, not to the first `>` — a
///   comment containing `>` leaked its tail into the label.
///
/// Real tag spans are skipped quote-aware, matching [`end_of_open_tag`].
fn strip_tags(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // Math span: copy verbatim through its closing delimiter.
        if chars[i] == '\\' && matches!(chars.get(i + 1), Some('(') | Some('[')) {
            let closer = if chars[i + 1] == '(' { ')' } else { ']' };
            out.push(chars[i]);
            out.push(chars[i + 1]);
            i += 2;
            while i < chars.len() {
                if chars[i] == '\\' && chars.get(i + 1) == Some(&closer) {
                    out.push('\\');
                    out.push(closer);
                    i += 2;
                    break;
                }
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        if chars[i] == '<'
            && chars
                .get(i + 1)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == '/' || *c == '!')
        {
            // Comment: skip to `-->` (or end if unterminated).
            if chars[i..].starts_with(&['<', '!', '-', '-']) {
                match (i + 4..chars.len().saturating_sub(2))
                    .find(|&j| chars[j..].starts_with(&['-', '-', '>']))
                {
                    Some(j) => i = j + 3,
                    None => break,
                }
                continue;
            }
            // Tag: skip quote-aware to its closing '>' (or end).
            let mut quote: Option<char> = None;
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                match quote {
                    Some(q) => {
                        if c == q {
                            quote = None;
                        }
                    }
                    None => match c {
                        '"' | '\'' => quote = Some(c),
                        '>' => {
                            i += 1;
                            break;
                        }
                        _ => {}
                    },
                }
                i += 1;
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

pub(crate) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Plain captured text becomes `<pre class="output">`. A table's HTML span
/// (emitted only while a notebook is executing) becomes a real `<table>`
/// when it matches the generator's tags; anything else is escaped into the
/// pre so a forged sentinel cannot inject markup.
fn html_for_text_output(text: &str) -> String {
    use rustlab_script::eval::table::{is_safe_table_html, split_table_output, OutputPiece};
    let mut html = String::new();
    for piece in split_table_output(text) {
        match piece {
            OutputPiece::Text(t) => {
                let t = t.trim();
                if t.is_empty() {
                    continue;
                }
                html.push_str("<pre class=\"output\">");
                html.push_str(&escape_html(t));
                html.push_str("</pre>\n");
            }
            OutputPiece::Table(inner) if is_safe_table_html(inner) => {
                html.push_str(inner.trim());
                html.push('\n');
            }
            OutputPiece::Table(inner) => {
                let t = inner.trim();
                if t.is_empty() {
                    continue;
                }
                html.push_str("<pre class=\"output\">");
                html.push_str(&escape_html(t));
                html.push_str("</pre>\n");
            }
        }
    }
    html
}

/// ` nonce="…"` for a `<script>` opening tag, or `""` when no CSP nonce
/// is in play (static renders). The nonce is hex (see
/// `server::auth::generate_csp_nonce`), so no attribute escaping is needed;
/// anything else is rejected rather than quoted.
pub(crate) fn nonce_attr(nonce: Option<&str>) -> String {
    match nonce {
        Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric()) => {
            format!(" nonce=\"{n}\"")
        }
        _ => String::new(),
    }
}

/// Stamp `nonce` onto every `<script …>` opening tag in a **renderer-owned**
/// HTML fragment (a Plotly chart div, an animation player). Only call this
/// on markup produced by rustlab itself — never on author content, or the
/// CSP nonce would bless whatever the author injected. Operates on `&str`
/// slices, so multi-byte text is copied verbatim.
pub(crate) fn add_nonce_to_scripts(fragment: &str, nonce: Option<&str>) -> String {
    let attr = nonce_attr(nonce);
    if attr.is_empty() {
        return fragment.to_string();
    }
    let mut out = String::with_capacity(fragment.len() + 64);
    let mut rest = fragment;
    while let Some(start) = rest.find("<script") {
        let after = &rest[start + "<script".len()..];
        // `<scripts>` or `<scriptx` is not a script tag.
        let is_tag =
            after.is_empty() || after.starts_with('>') || after.starts_with(char::is_whitespace);
        if !is_tag {
            out.push_str(&rest[..start + "<script".len()]);
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else {
            break;
        };
        let attrs = &after[..gt];
        out.push_str(&rest[..start]);
        out.push_str("<script");
        if attrs.contains("nonce=") {
            out.push_str(attrs);
        } else {
            out.push_str(&attr);
            out.push_str(attrs);
        }
        out.push('>');
        rest = &after[gt + 1..];
    }
    out.push_str(rest);
    out
}

// ── Syntax highlighting ─────────────────────────────────────────────────────

/// Top-level markdown blocks of a prose run, in source order: a kind word
/// (`heading`, `paragraph`, `list`, …) and that block's source text. The
/// parse matches the HTML path (math stashed first, same options), so
/// each entry is normally one top-level element of the rendered prose.
/// Link reference definitions produce no entry. The git diff compares
/// these instead of the whole run between two code cells.
pub(crate) fn prose_parts(md: &str) -> Vec<(&'static str, String)> {
    let (protected, math) = protect_math(md);
    let mut out = Vec::new();
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(&protected, notebook_md_options()).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    let kind = match tag {
                        Tag::Heading { .. } => "heading",
                        Tag::Paragraph => "paragraph",
                        Tag::List(_) => "list",
                        Tag::Table(_) => "table",
                        Tag::BlockQuote(_) => "quote",
                        Tag::CodeBlock(_) => "code block",
                        Tag::HtmlBlock => "html",
                        Tag::FootnoteDefinition(_) => "footnote",
                        _ => "block",
                    };
                    let mut text = protected[range].trim_end().to_string();
                    for (idx, original) in math.iter().enumerate() {
                        text = text.replace(&math_placeholder(idx), original);
                    }
                    out.push((kind, text));
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Rule if depth == 0 => {
                out.push(("rule", protected[range].trim_end().to_string()))
            }
            _ => {}
        }
    }
    out
}

/// Produce syntax-highlighted HTML for a rustlab code snippet.
///
/// Token classes come from [`rustlab_script::highlight`] (the same rules as
/// the lexer). Token text is HTML-escaped before it is wrapped, so source
/// cannot break out of a span.
pub(crate) fn highlight_rustlab(source: &str) -> String {
    spans_to_html(source, &rustlab_script::highlight::highlight(source))
}

/// One line of a diff listing: highlighted when `rustlab`, otherwise
/// escaped, with each byte range in `marks` wrapped in
/// `<{tag} class="rl-w">`. Syntax spans are split at the mark edges, so a
/// changed token keeps its color and the tags nest. `marks` must be
/// sorted, disjoint, and on char boundaries.
pub(crate) fn highlight_marked(
    source: &str,
    rustlab: bool,
    marks: &[std::ops::Range<usize>],
    tag: &str,
) -> String {
    use rustlab_script::highlight::{HlKind, HlSpan};
    let whole = || {
        vec![HlSpan {
            start: 0,
            end: source.len(),
            kind: HlKind::Text,
        }]
    };
    let spans = if rustlab {
        let s = rustlab_script::highlight::highlight(source);
        if spans_cover(source, &s) {
            s
        } else {
            whole()
        }
    } else {
        whole()
    };
    let open = format!("<{tag} class=\"rl-w\">");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(source.len() * 2);
    let mut in_mark = false;
    let mut mi = 0usize;
    for span in &spans {
        let class = match span.kind {
            HlKind::Keyword => Some("syn-kw"),
            HlKind::Function => Some("syn-fn"),
            HlKind::Number => Some("syn-num"),
            HlKind::String => Some("syn-str"),
            HlKind::Comment => Some("syn-com"),
            HlKind::Operator => Some("syn-op"),
            HlKind::Text => None,
        };
        let mut pos = span.start;
        while pos < span.end {
            while mi < marks.len() && marks[mi].end <= pos {
                mi += 1;
            }
            let (inside, next) = match marks.get(mi) {
                Some(m) if m.start <= pos => (true, m.end.min(span.end)),
                Some(m) => (false, m.start.min(span.end)),
                None => (false, span.end),
            };
            if inside != in_mark {
                out.push_str(if inside { &open } else { &close });
                in_mark = inside;
            }
            let text = escape_html(&source[pos..next]);
            match class {
                Some(c) => {
                    out.push_str("<span class=\"");
                    out.push_str(c);
                    out.push_str("\">");
                    out.push_str(&text);
                    out.push_str("</span>");
                }
                None => out.push_str(&text),
            }
            pos = next;
        }
    }
    if in_mark {
        out.push_str(&close);
    }
    out
}

/// Escape each span and wrap colored tokens in the rustlab `syn-*` classes.
/// A span list that does not cover `source` falls back to a plain escape
/// so a highlighter bug cannot drop source text.
fn spans_to_html(source: &str, spans: &[rustlab_script::highlight::HlSpan]) -> String {
    use rustlab_script::highlight::HlKind;
    if !spans_cover(source, spans) {
        return escape_html(source);
    }
    let mut out = String::with_capacity(source.len() * 2);
    for span in spans {
        let text = &source[span.start..span.end];
        let escaped = escape_html(text);
        let class = match span.kind {
            HlKind::Keyword => "syn-kw",
            HlKind::Function => "syn-fn",
            HlKind::Number => "syn-num",
            HlKind::String => "syn-str",
            HlKind::Comment => "syn-com",
            HlKind::Operator => "syn-op",
            HlKind::Text => {
                out.push_str(&escaped);
                continue;
            }
        };
        out.push_str("<span class=\"");
        out.push_str(class);
        out.push_str("\">");
        out.push_str(&escaped);
        out.push_str("</span>");
    }
    out
}

fn spans_cover(source: &str, spans: &[rustlab_script::highlight::HlSpan]) -> bool {
    let mut at = 0;
    for span in spans {
        if span.start != at || span.end < span.start || span.end > source.len() {
            return false;
        }
        at = span.end;
    }
    at == source.len()
}

/// Replace `bash` / `python` / `toml` / `yaml` / `text` fences with a
/// labeled panel. Other fences stay on pulldown's plain `<pre><code>`
/// path. The HTML is escaped span markup — no event handlers.
fn rewrite_prose_fences<'a>(events: Vec<Event<'a>>) -> Vec<Event<'a>> {
    use crate::fence_hl::ProseFence;
    let mut out = Vec::with_capacity(events.len());
    let mut iter = events.into_iter();
    while let Some(ev) = iter.next() {
        match ev {
            Event::Start(Tag::CodeBlock(kind)) => {
                if let Some(lang) = ProseFence::from_code_block(&kind) {
                    let mut source = String::new();
                    for inner in iter.by_ref() {
                        match inner {
                            Event::End(TagEnd::CodeBlock) => break,
                            Event::Text(t) => source.push_str(&t),
                            Event::SoftBreak | Event::HardBreak => source.push('\n'),
                            _ => {}
                        }
                    }
                    out.push(Event::Html(prose_fence_html(lang, &source).into()));
                } else {
                    out.push(Event::Start(Tag::CodeBlock(kind)));
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn prose_fence_html(lang: crate::fence_hl::ProseFence, source: &str) -> String {
    use crate::fence_hl::{display_body, ProseFence};
    let body = display_body(source);
    let (class, inner) = match lang {
        ProseFence::Text => ("output", escape_html(body)),
        ProseFence::Bash | ProseFence::Python | ProseFence::Toml | ProseFence::Yaml => {
            ("source", spans_to_html(body, &lang.highlight(body)))
        }
    };
    format!(
        "<div class=\"rl-fence\">\n<div class=\"rl-lang\">{}</div>\n<pre class=\"{class}\"><code>{inner}</code></pre>\n</div>\n",
        lang.label()
    )
}

/// Transform Obsidian-style wikilinks and embeds into standard markdown so
/// the committed `book/*.md` renders correctly on GitHub (where `[[...]]`
/// is literal text) and the HTML pipeline can resolve them through
/// [`rewrite_link_dest`] like ordinary `.md` references.
///
/// Mappings:
/// - `[[Foo]]`              → `[Foo](Foo.md)`
/// - `[[Foo|Bar]]`          → `[Bar](Foo.md)`
/// - `[[Foo#Section]]`      → `[Foo § Section](Foo.md#section)`
/// - `[[Foo#Section|Bar]]`  → `[Bar](Foo.md#section)`
/// - `[[#Heading]]`         → `[Heading](#heading)` (same page; the
///   fragment is [`slugify_heading`], the same slug the heading gets)
/// - `![[image.png]]`       → `![](image.png)`
/// - `![[image.png|alt]]`   → `![alt](image.png)`
///
/// The target gets a `.md` extension when it has none (i.e. ordinary
/// notebook references); embeds (`![[...]]`) keep the path as written so
/// they reference image/asset files. Skips fenced code blocks and inline
/// code spans so wiki-syntax inside ` ```mermaid ` or `` `[[Foo]]` `` is
/// preserved verbatim.
pub(crate) fn transform_wikilinks(md: &str) -> String {
    let s = md.as_bytes();
    let n = s.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    let mut copied_to = 0; // byte index of next un-flushed source char
    let mut in_fence: Option<(u8, usize)> = None; // (fence char, fence len)

    // The triggers (`[`, `!`, `\``, fence opens) are all ASCII, so a byte
    // scan never lands inside a multi-byte UTF-8 sequence. We copy spans
    // verbatim from `md` as `&str` slices to keep non-ASCII bytes intact.

    while i < n {
        // At the start of a line, update fence state. Lines inside a
        // fenced code block (and the fence delimiters themselves) pass
        // through verbatim — flush via the trailing copy at end of loop.
        if i == 0 || s[i - 1] == b'\n' {
            if let Some((fc, len)) = in_fence {
                if is_close_fence(&s[i..line_end(s, i)], fc, len) {
                    in_fence = None;
                }
            } else if let Some((_after, fc, len)) = detect_fence_open(s, i) {
                in_fence = Some((fc, len));
            }
        }
        if in_fence.is_some() {
            i += 1;
            continue;
        }

        // Inline code span: skip forward to the closing backtick (or
        // end of line). Spans pass through verbatim.
        if s[i] == b'`' {
            i += 1;
            while i < n && s[i] != b'`' && s[i] != b'\n' {
                i += 1;
            }
            if i < n && s[i] == b'`' {
                i += 1;
            }
            continue;
        }

        // Embed: `![[…]]`
        if i + 3 < n && s[i] == b'!' && s[i + 1] == b'[' && s[i + 2] == b'[' {
            if let Some(close) = find_double_close(s, i + 3) {
                out.push_str(&md[copied_to..i]);
                out.push_str(&render_embed(&md[i + 3..close]));
                i = close + 2;
                copied_to = i;
                continue;
            }
        }

        // Link: `[[…]]`
        if i + 1 < n && s[i] == b'[' && s[i + 1] == b'[' {
            if let Some(close) = find_double_close(s, i + 2) {
                out.push_str(&md[copied_to..i]);
                out.push_str(&render_wikilink(&md[i + 2..close]));
                i = close + 2;
                copied_to = i;
                continue;
            }
        }

        i += 1;
    }
    out.push_str(&md[copied_to..]);
    out
}

/// Find the byte index of the next `]]` starting at `from`, on the same
/// line as `from` (wikilinks don't span lines).
fn find_double_close(s: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i + 1 < s.len() {
        match s[i] {
            b'\n' => return None,
            b']' if s[i + 1] == b']' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

/// Render the inside of `[[...]]` as standard markdown.
fn render_wikilink(inner: &str) -> String {
    let (target, alias) = match inner.split_once('|') {
        Some((t, a)) => (t.trim(), Some(a.trim())),
        None => (inner.trim(), None),
    };
    let (path, anchor) = match target.split_once('#') {
        Some((p, a)) => (p.trim(), Some(a.trim())),
        None => (target, None),
    };
    // `[[#Heading]]` is a same-page link. An empty path must not become
    // the file `.md`.
    let dest = if path.is_empty() {
        String::new()
    } else if path_has_extension(path) {
        path.to_string()
    } else {
        format!("{path}.md")
    };
    let anchor_url = anchor
        .map(|a| format!("#{}", slugify_heading(a)))
        .unwrap_or_default();
    let text = match (alias, anchor) {
        (Some(a), _) => a.to_string(),
        (None, Some(a)) if path.is_empty() => a.to_string(),
        (None, Some(a)) => format!("{path} § {a}"),
        (None, None) => path.to_string(),
    };
    format!("[{text}]({dest}{anchor_url})")
}

/// Render the inside of `![[...]]` as a standard markdown image.
fn render_embed(inner: &str) -> String {
    let (path, alt) = match inner.split_once('|') {
        Some((p, a)) => (p.trim(), a.trim()),
        None => (inner.trim(), ""),
    };
    format!("![{alt}]({path})")
}

/// Heuristic: a path "has an extension" if its last `/`-segment contains
/// a `.`. Good enough for the embed/notebook split — `notes.md`, `img.png`
/// both true; `My Note`, `Sub/Note` both false.
fn path_has_extension(path: &str) -> bool {
    let tail = path.rsplit('/').next().unwrap_or(path);
    tail.contains('.')
}

// ── Math protection ─────────────────────────────────────────────────────────
// CommonMark consumes `\\` → `\`, which destroys LaTeX row separators inside
// `$$...$$`. We replace math spans with placeholders before parsing and
// restore them after, so KaTeX sees the original LaTeX. PUA characters survive
// pulldown-cmark and `escape_html` unchanged.

fn math_placeholder(idx: usize) -> String {
    format!("\u{E000}M{idx}\u{E001}")
}

/// Replace `$$...$$` and `$...$` math spans with opaque placeholders.
/// Returns the rewritten markdown plus the stashed originals (delimiters
/// included). Skips fenced code blocks and inline code spans, and respects
/// `\$` escapes per CommonMark.
fn protect_math(md: &str) -> (String, Vec<String>) {
    let s = md.as_bytes();
    let n = s.len();
    let mut out = String::with_capacity(n);
    let mut stash: Vec<String> = Vec::new();
    let mut i = 0;
    let mut at_line_start = true;

    while i < n {
        // Fenced code block opening at start of line (0–3 leading spaces, then ``` or ~~~).
        if at_line_start {
            if let Some((after_open, fence_char, fence_len)) = detect_fence_open(s, i) {
                // Copy through end of opening line.
                let eol = line_end(s, i);
                out.push_str(&md[i..eol]);
                i = eol;
                // Consume body until close fence (or EOF).
                while i < n {
                    let next = line_end(s, i);
                    let line = &md[i..next];
                    out.push_str(line);
                    i = next;
                    if is_close_fence(line.as_bytes(), fence_char, fence_len) {
                        break;
                    }
                }
                at_line_start = true;
                let _ = after_open; // unused; kept for symmetry/clarity
                continue;
            }
        }

        let b = s[i];

        // Inline code span: matched run of N backticks.
        if b == b'`' {
            let run_start = i;
            while i < n && s[i] == b'`' {
                i += 1;
            }
            let open_len = i - run_start;
            // Find a matching closing run of the same length.
            let mut j = i;
            let mut close: Option<(usize, usize)> = None;
            while j < n {
                if s[j] == b'`' {
                    let cs = j;
                    while j < n && s[j] == b'`' {
                        j += 1;
                    }
                    if j - cs == open_len {
                        close = Some((cs, j));
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            if let Some((_, ce)) = close {
                out.push_str(&md[run_start..ce]);
                at_line_start = ce > 0 && s[ce - 1] == b'\n';
                i = ce;
                continue;
            }
            // Unclosed run: treat as literal text.
            out.push_str(&md[run_start..i]);
            at_line_start = false;
            continue;
        }

        // CommonMark backslash escape of $ or `: copy verbatim, do not enter math.
        if b == b'\\' && i + 1 < n && (s[i + 1] == b'$' || s[i + 1] == b'`') {
            out.push('\\');
            out.push(s[i + 1] as char);
            i += 2;
            at_line_start = false;
            continue;
        }

        // Display math: $$ ... $$
        if b == b'$' && i + 1 < n && s[i + 1] == b'$' {
            if let Some(close) = find_display_close(s, i + 2) {
                let original = &md[i..close + 2];
                let idx = stash.len();
                stash.push(original.to_string());
                out.push_str(&math_placeholder(idx));
                // Track newlines consumed.
                if md[i..close + 2].contains('\n') {
                    at_line_start = s[close + 1] == b'\n';
                } else {
                    at_line_start = false;
                }
                i = close + 2;
                continue;
            }
        }

        // Inline math: $ ... $ (KaTeX-style, single line). On table rows the
        // scan stops at cell boundaries so a bare `$N` in one cell can't
        // swallow the `|` up to a math span in a later cell.
        if b == b'$' && is_inline_math_open(s, i) {
            if let Some(close) = find_inline_close(s, i + 1, line_is_table_row(s, i)) {
                let original = &md[i..close + 1];
                let idx = stash.len();
                stash.push(original.to_string());
                out.push_str(&math_placeholder(idx));
                i = close + 1;
                at_line_start = false;
                continue;
            }
        }

        // Default: copy one byte verbatim. We only branch on ASCII delimiters
        // ($, `, \), so bytes >= 0x80 are UTF-8 continuation bytes from the
        // source — they must be appended raw, not via `b as char` (which would
        // reinterpret each byte as a Latin-1 code point and mojibake any
        // non-ASCII text). Writing the raw byte preserves the source's UTF-8
        // encoding; the final buffer is valid UTF-8 because `md` is.
        unsafe {
            out.as_mut_vec().push(b);
        }
        at_line_start = b == b'\n';
        i += 1;
    }

    (out, stash)
}

/// Convert a stashed math span from its authored `$…$` / `$$…$$` form to
/// the `\(…\)` / `\[…\]` delimiters the client-side KaTeX auto-render is
/// configured to recognize. Keeping bare `$` *out* of the emitted HTML is
/// what stops prose dollar amounts (e.g. "$260 … $65") from being
/// re-parsed as inline math in the browser: the server already decides
/// what is and isn't math (see [`protect_math`]), so the client must not
/// second-guess it with a naive `$…$` scan.
///
/// `$$` is matched before `$` so display spans aren't mis-split. Anything
/// that doesn't look delimited is returned unchanged (defensive — every
/// real stash entry carries its delimiters).
fn to_katex_delimiters(original: &str) -> String {
    // HTML-escape the math body so a notebook that puts raw HTML / script
    // tags inside `$…$` cannot break out of the math span into executable
    // markup. KaTeX reads textContent (entity-decoded), so LaTeX still sees
    // the original characters.
    if original.len() >= 4 && original.starts_with("$$") && original.ends_with("$$") {
        format!("\\[{}\\]", escape_html(&original[2..original.len() - 2]))
    } else if original.len() >= 2 && original.starts_with('$') && original.ends_with('$') {
        format!("\\({}\\)", escape_html(&original[1..original.len() - 1]))
    } else {
        escape_html(original)
    }
}

/// Restore math placeholders in rendered HTML, rewriting each span's
/// delimiters to the currency-safe `\(…\)` / `\[…\]` form (see
/// [`to_katex_delimiters`]).
fn restore_math(html: &str, stash: &[String]) -> String {
    if stash.is_empty() {
        return html.to_string();
    }
    let mut out = html.to_string();
    for (idx, original) in stash.iter().enumerate() {
        out = out.replace(&math_placeholder(idx), &to_katex_delimiters(original));
    }
    out
}

/// If `i` is at the start of a fenced code block opener, return
/// `(byte_after_opener, fence_char, fence_len)`. Otherwise None.
fn detect_fence_open(s: &[u8], i: usize) -> Option<(usize, u8, usize)> {
    let n = s.len();
    let mut j = i;
    let mut spaces = 0;
    while j < n && s[j] == b' ' && spaces < 4 {
        j += 1;
        spaces += 1;
    }
    if spaces >= 4 || j >= n {
        return None;
    }
    let fc = s[j];
    if fc != b'`' && fc != b'~' {
        return None;
    }
    let start = j;
    while j < n && s[j] == fc {
        j += 1;
    }
    let len = j - start;
    if len < 3 {
        return None;
    }
    Some((j, fc, len))
}

/// True if `line` is a closing fence for an open fence of `fc`/`min_len`.
fn is_close_fence(line: &[u8], fc: u8, min_len: usize) -> bool {
    let mut i = 0;
    let mut spaces = 0;
    while i < line.len() && line[i] == b' ' && spaces < 4 {
        i += 1;
        spaces += 1;
    }
    if spaces >= 4 {
        return false;
    }
    let start = i;
    while i < line.len() && line[i] == fc {
        i += 1;
    }
    if i - start < min_len {
        return false;
    }
    while i < line.len() {
        match line[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            _ => return false,
        }
    }
    true
}

fn line_end(s: &[u8], i: usize) -> usize {
    s[i..]
        .iter()
        .position(|&c| c == b'\n')
        .map(|p| i + p + 1)
        .unwrap_or(s.len())
}

/// Find closing `$$` after `start`, honoring `\\` and `\$` escapes.
fn find_display_close(s: &[u8], start: usize) -> Option<usize> {
    let n = s.len();
    let mut j = start;
    while j + 1 < n {
        if s[j] == b'\\' {
            j += 2;
            continue;
        }
        if s[j] == b'$' && s[j + 1] == b'$' {
            return Some(j);
        }
        j += 1;
    }
    None
}

/// KaTeX-style inline math opener: `$` followed by a non-whitespace,
/// non-`$` byte. Avoids triggering on prose like "$5 and $10".
fn is_inline_math_open(s: &[u8], i: usize) -> bool {
    if i + 1 >= s.len() {
        return false;
    }
    let nx = s[i + 1];
    if nx == b'$' {
        return false;
    }
    !nx.is_ascii_whitespace()
}

/// True if the line containing byte `i` looks like a GFM table row:
/// at most 3 leading spaces followed by `|`.
fn line_is_table_row(s: &[u8], i: usize) -> bool {
    let ls = s[..i]
        .iter()
        .rposition(|&c| c == b'\n')
        .map(|p| p + 1)
        .unwrap_or(0);
    let mut j = ls;
    while j < s.len() && s[j] == b' ' && j - ls < 3 {
        j += 1;
    }
    j < s.len() && s[j] == b'|'
}

/// Find closing `$` for an inline span starting at `start`. Same line only.
/// Closing `$` must be preceded by non-whitespace and not followed by a digit
/// (KaTeX convention to avoid swallowing prices like "$5").
///
/// With `stop_at_pipe` (set on table-row lines) an unescaped `|` ends the
/// scan: a table cell's `|` boundary must never be swallowed into a math
/// span. Literal pipes inside table-cell math need `\|` or `\mid`, matching
/// GFM's own escaping rule for pipes in cells.
fn find_inline_close(s: &[u8], start: usize, stop_at_pipe: bool) -> Option<usize> {
    let n = s.len();
    let mut j = start;
    while j < n && s[j] != b'\n' {
        if s[j] == b'\\' && j + 1 < n {
            j += 2;
            continue;
        }
        if stop_at_pipe && s[j] == b'|' {
            return None;
        }
        if s[j] == b'$' {
            let prev_ok = j > start && !s[j - 1].is_ascii_whitespace();
            let next_ok = j + 1 >= n || !s[j + 1].is_ascii_digit();
            if prev_ok && next_ok {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

/// Phase 3 block-wrapping helper. Called at the end of every
/// match arm in [`render_html`] that emits a *diffable* block
/// (Markdown / Code / Mermaid / Callout — *not* the structural
/// markers ExerciseStart / SolutionStart).
///
/// Looks at the bytes pushed to `body` since `mark`, treats them
/// as the rendered chunk for one block, wraps them in
/// Render a `rustlab-widget` declaration as an interactive HTML control.
/// The page's WS client (`server/ws.rs`) delegates `input` events on
/// `.rl-widget` controls to a `{"kind":"widget_update",…}` message; the
/// server re-renders and pushes the result back. The `value`/`<output>`
/// reflect the control's current value so a full re-render is consistent.
fn render_widget_html(decl: &WidgetDecl, value: &WidgetValue, src_attr: &str) -> String {
    let name_attr = escape_html(&decl.name);
    let id = format!("rlw-{}", escape_html(&decl.name));
    let label = escape_html(decl.label.as_deref().unwrap_or(&decl.name));
    let dis = if widgets_live() { "" } else { " disabled" };
    let run_attr = if decl.run == WidgetRun::Release {
        " data-widget-run=\"release\""
    } else {
        ""
    };
    match &decl.kind {
        WidgetKind::Slider {
            min,
            max,
            step,
            default,
        } => {
            let cur = value.as_number().unwrap_or(*default);
            let step_attr = step.map(|s| format!(" step=\"{s}\"")).unwrap_or_default();
            format!(
                "<form class=\"rl-widget\" data-widget-name=\"{name_attr}\" data-widget-type=\"slider\"{run_attr}{src_attr}>\n\
                 <label class=\"rl-widget-label\" for=\"{id}\">{label}</label>\n\
                 <input class=\"rl-widget-input\" type=\"range\" id=\"{id}\" name=\"{name_attr}\" min=\"{min}\" max=\"{max}\"{step_attr} value=\"{cur}\"{dis}>\n\
                 <output class=\"rl-widget-value\" for=\"{id}\">{cur}</output>\n\
                 </form>\n"
            )
        }
        WidgetKind::Number {
            min,
            max,
            step,
            default,
        } => {
            let cur = value.as_number().unwrap_or(*default);
            let min_attr = min.map(|m| format!(" min=\"{m}\"")).unwrap_or_default();
            let max_attr = max.map(|m| format!(" max=\"{m}\"")).unwrap_or_default();
            let step_attr = step.map(|s| format!(" step=\"{s}\"")).unwrap_or_default();
            format!(
                "<form class=\"rl-widget\" data-widget-name=\"{name_attr}\" data-widget-type=\"number\"{src_attr}>\n\
                 <label class=\"rl-widget-label\" for=\"{id}\">{label}</label>\n\
                 <input class=\"rl-widget-input\" type=\"number\" id=\"{id}\" name=\"{name_attr}\"{min_attr}{max_attr}{step_attr} value=\"{cur}\"{dis}>\n\
                 </form>\n"
            )
        }
        WidgetKind::Option { choices, default } => {
            let cur = value.as_text().unwrap_or_else(|| default.clone());
            let mut radios = String::new();
            for (i, choice) in choices.iter().enumerate() {
                let choice_attr = escape_html(choice);
                let rid = format!("{id}-{i}");
                let checked = if choice == &cur { " checked" } else { "" };
                radios.push_str(&format!(
                    "<label class=\"rl-widget-choice\"><input class=\"rl-widget-input\" type=\"radio\" id=\"{rid}\" name=\"{name_attr}\" value=\"{choice_attr}\"{checked}{dis}> {choice_attr}</label>\n"
                ));
            }
            format!(
                "<form class=\"rl-widget rl-widget-options\" data-widget-name=\"{name_attr}\" data-widget-type=\"option\"{src_attr}>\n\
                 <span class=\"rl-widget-label\">{label}</span>\n\
                 {radios}</form>\n"
            )
        }
    }
}

/// Widgets immediately before this code block, when they form a panel.
fn preceding_panel_widgets(blocks: &[Rendered], code_idx: usize) -> Vec<usize> {
    let mut start = code_idx;
    while start > 0 && matches!(blocks.get(start - 1), Some(Rendered::Widget { .. })) {
        start -= 1;
    }
    if start == code_idx {
        Vec::new()
    } else {
        (start..code_idx).collect()
    }
}

/// A widget belongs to a panel when the following widgets end at a code block.
fn is_panel_widget(blocks: &[Rendered], idx: usize) -> bool {
    if !matches!(blocks.get(idx), Some(Rendered::Widget { .. })) {
        return false;
    }
    let mut i = idx;
    while matches!(blocks.get(i), Some(Rendered::Widget { .. })) {
        i += 1;
    }
    matches!(blocks.get(i), Some(Rendered::Code { .. }))
}

fn figure_ids_by_block(blocks: &[Rendered]) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new(); blocks.len()];
    let mut plot_idx = 0usize;
    for (i, block) in blocks.iter().enumerate() {
        if let Rendered::Code {
            figures,
            animations,
            ..
        } = block
        {
            for _ in figures {
                plot_idx += 1;
                out[i].push(format!("plot-{plot_idx}"));
            }
            for _ in animations {
                plot_idx += 1;
                out[i].push(format!("anim-{plot_idx}"));
            }
        }
    }
    out
}

fn drives_links(name: &str, blocks: &[Rendered], figs: &[Vec<String>]) -> Vec<(String, String)> {
    let mut links = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        if let Rendered::Code { widget_reads, .. } = block {
            if widget_reads.iter().any(|n| n == name) {
                for id in &figs[i] {
                    let n = id.rsplit('-').next().unwrap_or("");
                    links.push((format!("#{id}"), format!("Figure {n}")));
                }
            }
        }
    }
    links
}

fn drives_html(links: &[(String, String)]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let mut body = String::from("<p class=\"rl-widget-drives\">drives: ");
    for (i, (href, label)) in links.iter().enumerate() {
        if i > 0 {
            body.push_str(", ");
        }
        body.push_str(&format!(
            "<a href=\"{}\">{}</a>",
            escape_html(href),
            escape_html(label)
        ));
    }
    body.push_str("</p>\n");
    body
}

fn widget_batch_note(class: &str) -> String {
    if widgets_live() {
        String::new()
    } else {
        format!("<p class=\"{class}\">{WIDGET_BATCH_NOTE}</p>\n")
    }
}

fn render_drive_panel(blocks: &[Rendered], widgets: &[usize], plots_html: &str) -> String {
    let mut controls = String::from("<div class=\"rl-drive-controls\">\n");
    for &idx in widgets {
        if let Some(Rendered::Widget { decl, value }) = blocks.get(idx) {
            controls.push_str(&render_widget_html(
                decl,
                value,
                &crate::comments::src_attr(idx),
            ));
        }
    }
    controls.push_str(&widget_batch_note("rl-drive-note"));
    controls.push_str("</div>\n");
    if plots_html.is_empty() {
        format!("<div class=\"rl-drive rl-drive-solo\">\n{controls}</div>\n")
    } else {
        format!(
            "<div class=\"rl-drive\">\n{controls}<div class=\"rl-drive-plot\">\n{plots_html}</div>\n</div>\n"
        )
    }
}

/// `<section class="rl-block" id="b-<hash>">…</section>`, and
/// replaces the chunk in `body`. ID is the low 32 bits of the
/// chunk's `DefaultHasher` digest rendered as 8 hex chars; if
/// the same hash already appeared in this render the suffix
/// `-N` disambiguates (per locked-in #14 of the plan, position
/// is the collision tiebreaker).
///
/// `extra_attrs` is spliced verbatim into the opening tag after the id
/// (pass `""` for none; a leading space when non-empty). It is *not*
/// hashed — the id stays a pure content hash, so stamping a section
/// with e.g. `data-code-idx` never changes its identity.
///
/// Empty / whitespace-only chunks emit nothing (matches the
/// existing renderer's behaviour for skipped blocks).
/// Gutter markers go into the cell. The aside is returned so the caller
/// can place it after the cell wrapper, as a section sibling.
fn take_cell_margin(
    body: &mut String,
    pending: &mut Vec<crate::comments::CellNote>,
    origin: usize,
) -> String {
    if pending.is_empty() {
        return String::new();
    }
    let rendered = crate::comments::render_cell_notes_at(pending, origin);
    pending.clear();
    body.push_str(&rendered.markers);
    rendered.margin
}

fn finalize_block(
    body: &mut String,
    mark: usize,
    counter: &mut HashMap<u64, usize>,
    extra_attrs: &str,
) {
    if body.len() <= mark {
        return;
    }
    let chunk_len = body.len() - mark;
    if body[mark..].chars().all(char::is_whitespace) {
        body.truncate(mark);
        return;
    }

    let mut hasher = DefaultHasher::new();
    body[mark..].hash(&mut hasher);
    let raw = hasher.finish();
    let prefix = format!("{:08x}", raw as u32);
    let n = counter.entry(raw).or_insert(0);
    let id = if *n == 0 {
        format!("b-{prefix}")
    } else {
        format!("b-{prefix}-{n}", n = *n)
    };
    *n += 1;

    // Splice: insert opening section tag at `mark`, append closing
    // tag. Using `String::insert_str` here means the chunk doesn't
    // need to be cloned out and back in.
    let open = format!("<section class=\"rl-block\" id=\"{id}\"{extra_attrs}>\n");
    body.insert_str(mark, &open);
    let _ = chunk_len; // (kept for debugging — closing tag goes at end)
    body.push_str("</section>\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execute::Rendered;
    use rustlab_plot::Theme;

    fn test_theme() -> &'static ThemeColors {
        Theme::Dark.colors()
    }

    // ── escape_html ──

    #[test]
    fn escape_html_special_chars() {
        assert_eq!(
            escape_html("<b>\"a & b\"</b>"),
            "&lt;b&gt;&quot;a &amp; b&quot;&lt;/b&gt;"
        );
    }

    #[test]
    fn escape_html_passthrough() {
        assert_eq!(escape_html("hello world 123"), "hello world 123");
    }

    // ── strip_tags ──

    #[test]
    fn strip_tags_basic() {
        assert_eq!(strip_tags("<b>bold</b> text"), "bold text");
    }

    #[test]
    fn strip_tags_nested() {
        assert_eq!(strip_tags("<a href=\"#\"><em>link</em></a>"), "link");
    }

    #[test]
    fn strip_tags_no_tags() {
        assert_eq!(strip_tags("plain text"), "plain text");
    }

    // ── inject_heading_ids ──

    #[test]
    fn inject_heading_ids_h1() {
        let mut nav = String::new();
        let mut idx = 0;
        let result = inject_heading_ids(
            "<h1>Title</h1>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        // Generated ids are GitHub-style slugs of the heading text.
        assert!(result.contains("id=\"title\""));
        assert!(nav.contains("href=\"#title\""));
        assert!(nav.contains("class=\"h1\""));
        assert_eq!(idx, 0, "positional fallback untouched for sluggable labels");
    }

    #[test]
    fn inject_heading_ids_multiple_levels() {
        let mut nav = String::new();
        let mut idx = 0;
        let html = "<h1>A</h1><h2>B</h2><h3>C</h3>";
        let result = inject_heading_ids(
            html,
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(result.contains("id=\"a\""));
        assert!(result.contains("id=\"b\""));
        assert!(result.contains("id=\"c\""));
        assert!(nav.contains("class=\"h1\""));
        assert!(nav.contains("class=\"h2\""));
        assert!(nav.contains("class=\"h3\""));
    }

    #[test]
    fn slugify_heading_matches_github_rules() {
        assert_eq!(slugify_heading("Section Two"), "section-two");
        assert_eq!(slugify_heading("A.1"), "a1");
        // Entities decode first; `&` then drops as punctuation — GitHub
        // leaves the double hyphen.
        assert_eq!(
            slugify_heading("Structure &amp; Selection"),
            "structure--selection"
        );
        // Unicode letters survive, punctuation (em dash) drops.
        assert_eq!(slugify_heading("Größe — Übersicht"), "größe--übersicht");
        // Math spans are stripped from the slug source.
        assert_eq!(slugify_heading(r"Regime \(a<b\) limits"), "regime--limits");
        // Math-only label: empty → caller falls back to heading-N.
        assert_eq!(slugify_heading(r"\(E = mc^2\)"), "");
        assert_eq!(slugify_heading("under_score-kept"), "under_score-kept");
    }

    #[test]
    fn generated_slugs_dedup_and_never_collide_with_explicit_anchors() {
        let mut nav = String::new();
        let mut idx = 0;
        let mut used = std::collections::HashSet::new();
        // Explicit {#setup} first; then two plain `## Setup` headings.
        let out = inject_heading_ids(
            "<h2 id=\"setup\">Setup</h2><h2>Setup</h2><h2>Setup</h2>",
            &mut nav,
            &mut idx,
            &mut used,
        );
        assert!(out.contains("id=\"setup\""), "{out}");
        assert!(
            out.contains("id=\"setup-1\""),
            "generated must skip the explicit id: {out}"
        );
        assert!(out.contains("id=\"setup-2\""), "{out}");
        assert!(
            nav.contains("#setup\"") && nav.contains("#setup-1\"") && nav.contains("#setup-2\"")
        );
    }

    #[test]
    fn math_only_heading_falls_back_to_positional_id() {
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            r"<h2>\(E = mc^2\)</h2><h2>Real Words</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            out.contains("id=\"heading-1\""),
            "math-only fallback: {out}"
        );
        assert!(out.contains("id=\"real-words\""), "{out}");
    }

    #[test]
    fn cross_notebook_fragments_land_on_slug_anchors() {
        // The feature's point, end to end: `[x](other.md#section-two)`
        // written the natural way resolves — the target page really
        // carries id="section-two". (Replaces the design-gap pin that
        // documented the old heading-N behaviour.)
        let link_html = render_md_linked(
            "[details](02-filter.md#section-two)",
            &LinkMode::single_file(),
        );
        assert!(
            link_html.contains("href=\"02-filter.html#section-two\""),
            "{link_html}"
        );
        let target_html = render_md_linked("## Section Two", &LinkMode::single_file());
        assert!(
            target_html.contains("id=\"section-two\""),
            "fragment target missing: {target_html}"
        );
    }

    #[test]
    fn inject_heading_ids_follows_document_order() {
        // The old per-level passes emitted every h1 before any h2, so a
        // block with mixed levels got a sidebar whose order and implied
        // nesting contradicted the page (docs/notebooks.md itself nested
        // Quick Start's subsections under the wrong h2), and heading-N ids
        // were non-monotonic down the page.
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            "<h1>Title</h1><h2>Section A</h2><h3>A.1</h3><h2>Section B</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        let labels: Vec<&str> = nav
            .lines()
            .filter_map(|l| l.split('>').nth(1).and_then(|s| s.split('<').next()))
            .collect();
        assert_eq!(
            labels,
            vec!["Title", "Section A", "A.1", "Section B"],
            "nav must follow document order: {nav}"
        );
        // Ids are slugs; "A.1" drops its dot per the GitHub algorithm.
        assert!(out.contains("<h3 id=\"a1\">A.1</h3>"), "{out}");
        assert!(out.contains("<h2 id=\"section-b\">Section B</h2>"), "{out}");
        // Level ascending within one block (h2 before h1) must also hold.
        let mut nav = String::new();
        let mut idx = 0;
        inject_heading_ids(
            "<h2>Sub</h2><h1>Main</h1>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        let first = nav.lines().next().unwrap_or_default();
        assert!(
            first.contains("Sub"),
            "h2 emitted first in doc order: {nav}"
        );
    }

    #[test]
    fn unbalanced_quote_does_not_swallow_later_headings() {
        // An odd number of quotes made end_of_open_tag see every later `>`
        // as quoted; propagating that None abandoned the LEVEL, so every
        // well-formed same-level heading after the broken one silently
        // lost its id and TOC entry.
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            "<h2 x=\">A</h2><h2>B</h2><h1>C</h1>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(out.contains("<h2 id=\"b\">B</h2>"), "B lost its id: {out}");
        assert!(nav.contains(">B</a>"), "B missing from TOC: {nav}");
        assert!(nav.contains(">C</a>"), "{nav}");
    }

    #[test]
    fn heading_scan_is_linear_not_quadratic_in_headings() {
        // A level with no remaining matches used to rescan to
        // end-of-document once per heading — ~25x on all-## notebooks.
        // Time-free proxy: a large single-level document must complete
        // well under the old quadratic budget. 2000 headings; the fixed
        // scan does this in ~ms, the old one took ~700ms release /
        // multi-second debug — a generous debug-mode ceiling still
        // separates the two implementations.
        let doc: String = (0..2000)
            .map(|i| format!("<h2>Section {i}</h2><p>{}</p>", "x".repeat(400)))
            .collect();
        let mut nav = String::new();
        let mut idx = 0;
        let t = std::time::Instant::now();
        inject_heading_ids(
            &doc,
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert_eq!(nav.lines().count(), 2000);
        assert!(
            t.elapsed() < std::time::Duration::from_secs(5),
            "heading scan took {:?} — quadratic tail rescans are back",
            t.elapsed()
        );
    }

    #[test]
    fn inject_heading_ids_ignores_data_id_attributes() {
        // `existing_id` substring-matched `data-id="…"`, so the heading got
        // no injected id and the TOC linked to an anchor nothing carries.
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            "<h2 data-id=\"zzz\">Data attr</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            out.contains("id=\"data-attr\""),
            "generated id missing — data-id stole the anchor: {out}"
        );
        assert!(
            nav.contains("href=\"#data-attr\""),
            "TOC must target the injected id, not data-id: {nav}"
        );
    }

    #[test]
    fn inject_heading_ids_handles_gt_inside_quoted_attributes() {
        // The open-tag scan cut at the first `>` even inside a quoted
        // attribute value, splicing the injected id into the attribute and
        // leaking `b">` into the heading text.
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            "<h2 title=\"a > b\">Raw attr heading</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            out.contains("<h2 title=\"a > b\" id=\"raw-attr-heading\">Raw attr heading</h2>"),
            "id must be appended after the quoted attribute: {out}"
        );
        assert!(
            nav.contains(">Raw attr heading</a>"),
            "label corrupted: {nav}"
        );
    }

    #[test]
    fn strip_tags_keeps_unspaced_math_comparisons() {
        // `$a<b$` reaches strip_tags as `\(a<b\)`; `<b` looked like a tag
        // opener and the scan swallowed to the `>` in the NEXT math span,
        // splicing `\(a<b\) and \(c>d\)` into `\(ad\)` — balanced
        // delimiters, silently wrong label.
        assert_eq!(
            strip_tags(r"Bounds \(a<b\) and \(c>d\)"),
            r"Bounds \(a<b\) and \(c>d\)"
        );
        // Truncation form: no later `>` at all.
        assert_eq!(strip_tags(r"Regime \(a<b\)"), r"Regime \(a<b\)");
        // Real tags around math still strip.
        assert_eq!(strip_tags(r"<em>x</em> \(a<b\)"), r"x \(a<b\)");
    }

    #[test]
    fn strip_tags_skips_comments_to_their_real_close() {
        // The generic tag-skip stopped at the first `>`, so a comment
        // containing `>` leaked its tail into the TOC label.
        assert_eq!(strip_tags("Comment <!-- a > b --> tail"), "Comment  tail");
        // Unterminated comment: drop the rest rather than leak it.
        assert_eq!(strip_tags("x <!-- open"), "x ");
    }

    #[test]
    fn inject_heading_ids_keeps_inline_math_intact() {
        // strip_tags treated every `<` as a tag opener, so a comparison
        // inside heading math swallowed the rest of the label — leaving an
        // unmatched `\(` that KaTeX could not close — and a `>` was deleted
        // outright, making the TOC assert the opposite of the heading.
        let mut nav = String::new();
        let mut idx = 0;
        inject_heading_ids(
            "<h2>Regime \\(T < T_c\\)</h2><h2>Threshold \\(E > 0\\)</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            nav.contains("Regime \\(T < T_c\\)"),
            "math truncated: {nav}"
        );
        assert!(
            nav.contains("Threshold \\(E > 0\\)"),
            "operator lost: {nav}"
        );
    }

    #[test]
    fn inject_heading_ids_honours_explicit_anchors() {
        // `## Title {#anchor}` renders as `<h2 id="anchor">`. Matching only
        // the bare `<h2>` skipped those headings entirely — no TOC entry —
        // and overwriting the id would break cross-notebook deep links.
        let mut nav = String::new();
        let mut idx = 0;
        let out = inject_heading_ids(
            "<h2 id=\"filters\">Filter Analysis</h2>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            out.contains("id=\"filters\""),
            "explicit id was overwritten"
        );
        assert!(
            nav.contains("href=\"#filters\""),
            "anchor heading missing from TOC: {nav}"
        );
        assert!(nav.contains("Filter Analysis"));
    }

    #[test]
    fn inject_heading_ids_does_not_double_escape_entities() {
        // The heading text is a slice of already-rendered HTML, so `&` has
        // been encoded once. Escaping it again produced `&amp;amp;`, and the
        // sidebar rendered a literal "&amp;" — e.g. quantum_lab's
        // "Hyperfine Structure & Qubit Selection".
        let mut nav = String::new();
        let mut idx = 0;
        inject_heading_ids(
            "<h1>Structure &amp; Selection</h1>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(
            nav.contains("Structure &amp; Selection"),
            "nav label lost its single-escaped entity: {nav}"
        );
        assert!(
            !nav.contains("&amp;amp;"),
            "nav label was escaped twice: {nav}"
        );
    }

    #[test]
    fn inject_heading_ids_no_headings() {
        let mut nav = String::new();
        let mut idx = 0;
        let result = inject_heading_ids(
            "<p>no headings</p>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert_eq!(result, "<p>no headings</p>");
        assert!(nav.is_empty());
        assert_eq!(idx, 0);
    }

    #[test]
    fn inject_heading_ids_with_inner_tags() {
        let mut nav = String::new();
        let mut idx = 0;
        let result = inject_heading_ids(
            "<h1><em>Styled</em> Title</h1>",
            &mut nav,
            &mut idx,
            &mut std::collections::HashSet::new(),
        );
        assert!(result.contains("id=\"styled-title\""), "{result}");
        // Nav text should be stripped of tags
        assert!(nav.contains("Styled Title"));
    }

    // ── highlight_rustlab ──

    #[test]
    fn highlight_keywords() {
        let out = highlight_rustlab("if x end");
        assert!(out.contains("<span class=\"syn-kw\">if</span>"));
        assert!(out.contains("<span class=\"syn-kw\">end</span>"));
    }

    #[test]
    fn highlight_all_keywords() {
        for kw in rustlab_script::highlight::KEYWORDS {
            let out = highlight_rustlab(kw);
            assert!(out.contains("syn-kw"), "keyword {kw} not highlighted");
        }
    }

    #[test]
    fn highlight_function_call() {
        let out = highlight_rustlab("plot(x)");
        assert!(out.contains("<span class=\"syn-fn\">plot</span>"));
    }

    #[test]
    fn highlight_identifier_not_function() {
        let out = highlight_rustlab("x = 1");
        assert!(!out.contains("syn-fn"));
        assert!(!out.contains("syn-kw"));
        assert_eq!(out.contains("x"), true);
    }

    #[test]
    fn highlight_numbers() {
        let out = highlight_rustlab("42");
        assert!(out.contains("<span class=\"syn-num\">42</span>"));
    }

    #[test]
    fn highlight_float() {
        let out = highlight_rustlab("3.14");
        assert!(out.contains("<span class=\"syn-num\">3.14</span>"));
    }

    #[test]
    fn highlight_scientific_notation() {
        let out = highlight_rustlab("1.5e-3");
        assert!(out.contains("<span class=\"syn-num\">1.5e-3</span>"));
    }

    #[test]
    fn highlight_complex_literal() {
        let out = highlight_rustlab("2.5j");
        assert!(out.contains("<span class=\"syn-num\">2.5j</span>"));
    }

    #[test]
    fn highlight_leading_dot_number() {
        let out = highlight_rustlab(".5");
        assert!(out.contains("<span class=\"syn-num\">.5</span>"));
    }

    #[test]
    fn highlight_string_double() {
        let out = highlight_rustlab("\"hello\"");
        assert!(out.contains("<span class=\"syn-str\">&quot;hello&quot;</span>"));
    }

    #[test]
    fn highlight_string_single() {
        let out = highlight_rustlab("x = 'world'");
        assert!(out.contains("<span class=\"syn-str\">'world'</span>"));
    }

    #[test]
    fn highlight_comment() {
        let out = highlight_rustlab("% a comment");
        assert!(out.contains("<span class=\"syn-com\">"));
        assert!(out.contains("a comment"));
    }

    #[test]
    fn highlight_comment_stops_at_newline() {
        let out = highlight_rustlab("% comment\nx = 1");
        // The comment span should not include the next line
        assert!(out.contains("</span>\nx"));
    }

    #[test]
    fn highlight_operators() {
        let out = highlight_rustlab("x + y");
        assert!(out.contains("<span class=\"syn-op\">+</span>"));
    }

    #[test]
    fn highlight_two_char_operators() {
        for op in &[
            ".*", "./", ".^", ".'", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=",
        ] {
            let out = highlight_rustlab(op);
            // Should be a single span, not two separate ones
            assert!(
                out.contains(&format!(
                    "<span class=\"syn-op\">{}</span>",
                    op.replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;")
                )),
                "two-char op {op} not highlighted as unit"
            );
        }
    }

    #[test]
    fn highlight_transpose_not_string() {
        let out = highlight_rustlab("x'");
        // After identifier, ' is transpose — should NOT be a string
        assert!(!out.contains("syn-str"));
    }

    #[test]
    fn highlight_special_chars_escaped() {
        let out = highlight_rustlab("x < y & z");
        assert!(out.contains("&lt;"));
        assert!(out.contains("&amp;"));
    }

    #[test]
    fn highlight_hash_comment() {
        let out = highlight_rustlab("# a comment");
        assert!(out.contains("<span class=\"syn-com\"># a comment</span>"));
    }

    /// `'` after `)` or `]` is a transpose, not a string opener
    /// (`v(2:5)'`, `[1, 2, 3]'`), so the rest of the line keeps its colors.
    #[test]
    fn highlight_transpose_after_paren_and_bracket() {
        for src in ["v(2:5)'", "[1, 2, 3]'"] {
            let out = highlight_rustlab(src);
            assert!(
                out.ends_with("<span class=\"syn-op\">'</span>"),
                "{src}: {out}"
            );
            assert!(!out.contains("syn-str"), "{src}: {out}");
        }
        let out = highlight_rustlab("y = [1, 2]'; % note");
        assert!(
            out.contains("<span class=\"syn-com\">% note</span>"),
            "{out}"
        );
    }

    #[test]
    fn highlight_cache_is_not_a_keyword() {
        let out = highlight_rustlab("cache = 5");
        assert!(!out.contains("syn-kw"));
    }

    /// Source that looks like markup must stay text. The cell editor
    /// round-trips `textContent`, and the watch page assigns this HTML
    /// with `innerHTML`.
    #[test]
    fn highlight_escapes_markup_breakout() {
        let payloads = [
            "\"</span><script>alert(1)</script>\"",
            "</span><script>alert(1)</script>",
            "<img onerror=\"alert(1)\">",
        ];
        for src in payloads {
            let out = highlight_rustlab(src);
            assert!(!out.contains("</span><script>"), "raw breakout in {out}");
            assert!(!out.contains("<script>"), "raw script in {out}");
            assert!(!out.contains("<img"), "raw img in {out}");
            assert!(out.contains("&lt;"), "expected escaped lt in {out}");
        }
    }

    #[test]
    fn highlight_empty() {
        assert_eq!(highlight_rustlab(""), "");
    }

    /// The inline cell editor seeds its buffer from the rendered
    /// `<pre class="source">`'s textContent — i.e. the highlighted HTML
    /// with tags stripped and entities unescaped. That round trip must
    /// reproduce the block source byte-for-byte, or Shift+Enter would
    /// save a silently mangled block. Pin it here: strip + unescape of
    /// `highlight_rustlab(src)` == `src` for awkward inputs.
    #[test]
    fn highlight_round_trips_to_source_text() {
        // Reverse of `escape_html`: &amp; must be restored LAST, since
        // escape encodes it first.
        fn unescape(s: &str) -> String {
            s.replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&")
        }
        let cases = [
            "x = 1;",
            "for k = 1:3\n  disp(k)\nend",
            "s = \"quoted <html> & ampersand\";",
            "a = b & c; d = a < b; % comment with 'quotes'\ny = sin(x)",
            "m = [1, 2; 3, 4];\n\n% blank line above\nz = m';",
        ];
        for src in cases {
            let highlighted = highlight_rustlab(src);
            assert_eq!(
                unescape(&strip_tags(&highlighted)),
                src,
                "highlight must preserve every source character"
            );
        }
    }

    #[test]
    fn highlight_multiline() {
        let out = highlight_rustlab("for k = 1:3\n  disp(k)\nend");
        assert!(out.contains("<span class=\"syn-kw\">for</span>"));
        assert!(out.contains("<span class=\"syn-kw\">end</span>"));
        assert!(out.contains("<span class=\"syn-fn\">disp</span>"));
    }

    #[test]
    fn prose_fence_bash_and_python_use_rustlab_token_classes() {
        let bash = markdown_to_html("```bash\nif true; then echo \"hi\" 2; fi # note\n```\n");
        assert!(bash.contains("<div class=\"rl-lang\">bash</div>"), "{bash}");
        assert!(bash.contains("class=\"source\""), "{bash}");
        assert!(bash.contains("<span class=\"syn-kw\">if</span>"), "{bash}");
        assert!(bash.contains("<span class=\"syn-kw\">fi</span>"), "{bash}");
        assert!(
            bash.contains("<span class=\"syn-str\">&quot;hi&quot;</span>"),
            "{bash}"
        );
        assert!(bash.contains("<span class=\"syn-num\">2</span>"), "{bash}");
        let quoted = markdown_to_html("```bash\necho \"hi # there\" 'x'\n```\n");
        assert!(
            quoted.contains("<span class=\"syn-str\">&quot;hi # there&quot;</span>"),
            "{quoted}"
        );
        assert!(
            quoted.contains("<span class=\"syn-str\">'x'</span>"),
            "{quoted}"
        );
        assert!(
            !quoted.contains("syn-com"),
            "hash inside quotes is not a comment: {quoted}"
        );
        let py = markdown_to_html("```python\ns = \"a # b\"  # real\n```\n");
        assert!(
            py.contains("<span class=\"syn-str\">&quot;a # b&quot;</span>"),
            "{py}"
        );
        assert!(py.contains("<span class=\"syn-com\"># real</span>"), "{py}");
        assert!(
            bash.contains("<span class=\"syn-com\"># note</span>"),
            "{bash}"
        );
        assert!(!bash.contains("onclick"), "{bash}");

        let python = markdown_to_html("```python\ndef f():\n    return 1  # n\n```\n");
        assert!(
            python.contains("<div class=\"rl-lang\">python</div>"),
            "{python}"
        );
        assert!(
            python.contains("<span class=\"syn-kw\">def</span>"),
            "{python}"
        );
        assert!(
            python.contains("<span class=\"syn-kw\">return</span>"),
            "{python}"
        );
        assert!(
            python.contains("<span class=\"syn-num\">1</span>"),
            "{python}"
        );
        assert!(
            python.contains("<span class=\"syn-com\"># n</span>"),
            "{python}"
        );
    }

    #[test]
    fn prose_fence_text_is_quiet_and_uncolored() {
        // Cell stdout in markdown output is this same fence.
        let html = markdown_to_html("```text\nans = 1\ndef not_code\n```\n");
        assert!(html.contains("<div class=\"rl-lang\">text</div>"), "{html}");
        assert!(html.contains("class=\"output\""), "{html}");
        assert!(!html.contains("class=\"source\""), "{html}");
        assert!(!html.contains("syn-"), "{html}");
        assert!(html.contains("ans = 1\ndef not_code"), "{html}");
    }

    #[test]
    fn prose_fence_untagged_matches_the_text_panel() {
        let untagged = markdown_to_html("```\nans = 1\ndef not_code\n```\n");
        let text = markdown_to_html("```text\nans = 1\ndef not_code\n```\n");
        assert_eq!(untagged, text, "untagged fence should be the text panel");
        assert!(untagged.contains("<div class=\"rl-fence\">"), "{untagged}");
        assert!(
            untagged.contains("<div class=\"rl-lang\">text</div>"),
            "{untagged}"
        );
        let indented = markdown_to_html("    indented\n");
        assert!(
            !indented.contains("rl-lang"),
            "indented code is not the text panel: {indented}"
        );
    }

    #[test]
    fn prose_fence_escapes_markup_and_leaves_other_languages() {
        let html = markdown_to_html("```bash\necho <script>alert(1)</script>\n```\n");
        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(!html.contains("onerror"), "{html}");

        let other = markdown_to_html("```javascript\nconst x = 1\n```\n");
        assert!(!other.contains("rl-lang"), "{other}");
        assert!(other.contains("language-javascript"), "{other}");
    }

    #[test]
    fn prose_fence_toml_and_yaml_use_rustlab_token_classes() {
        let toml = markdown_to_html(
            "```toml\n# note\nhost = \"hi <b>\"\nport = 1\nflag = true\nstarted = 1979-05-27\n[[users]]\n```\n",
        );
        assert!(toml.contains("<div class=\"rl-lang\">toml</div>"), "{toml}");
        assert!(toml.contains("class=\"source\""), "{toml}");
        assert!(
            toml.contains("<span class=\"syn-com\"># note</span>"),
            "{toml}"
        );
        assert!(
            toml.contains("<span class=\"syn-fn\">host</span>"),
            "{toml}"
        );
        assert!(
            toml.contains("<span class=\"syn-str\">&quot;hi &lt;b&gt;&quot;</span>"),
            "{toml}"
        );
        assert!(toml.contains("<span class=\"syn-num\">1</span>"), "{toml}");
        assert!(
            toml.contains("<span class=\"syn-kw\">true</span>"),
            "{toml}"
        );
        assert!(
            toml.contains("<span class=\"syn-num\">1979-05-27</span>"),
            "{toml}"
        );
        assert!(toml.contains("<span class=\"syn-op\">[[</span>"), "{toml}");
        assert!(
            toml.contains("<span class=\"syn-kw\">users</span>"),
            "{toml}"
        );
        assert!(!toml.contains("<b>"), "{toml}");
        assert!(!toml.contains("onclick"), "{toml}");

        let yaml = markdown_to_html(
            "```yaml\n# c\nname: \"a\"\ncount: 2\nok: false\nempty: null\nref: &id 1\nalias: *id\nitems:\n  - x\ntext: |\n  hi\n---\n```\n",
        );
        assert!(yaml.contains("<div class=\"rl-lang\">yaml</div>"), "{yaml}");
        assert!(
            yaml.contains("<span class=\"syn-fn\">name</span>"),
            "{yaml}"
        );
        assert!(yaml.contains("<span class=\"syn-num\">2</span>"), "{yaml}");
        assert!(
            yaml.contains("<span class=\"syn-kw\">false</span>"),
            "{yaml}"
        );
        assert!(
            yaml.contains("<span class=\"syn-kw\">null</span>"),
            "{yaml}"
        );
        assert!(
            yaml.contains("<span class=\"syn-op\">&amp;id</span>"),
            "{yaml}"
        );
        assert!(yaml.contains("<span class=\"syn-op\">*id</span>"), "{yaml}");
        assert!(yaml.contains("<span class=\"syn-op\">-</span>"), "{yaml}");
        assert!(yaml.contains("<span class=\"syn-op\">|</span>"), "{yaml}");
        assert!(yaml.contains("<span class=\"syn-kw\">---</span>"), "{yaml}");
        assert!(!yaml.contains("<script"), "{yaml}");

        let yml = markdown_to_html("```yml\nname: \"a\"\n```\n");
        assert!(yml.contains("<div class=\"rl-lang\">yaml</div>"), "{yml}");
        assert!(yml.contains("<span class=\"syn-fn\">name</span>"), "{yml}");

        let untagged = markdown_to_html("```\nname: \"a\"\n```\n");
        assert!(
            untagged.contains("<div class=\"rl-lang\">text</div>"),
            "{untagged}"
        );
        assert!(!untagged.contains("syn-"), "{untagged}");
    }

    #[test]
    fn markup_fences_use_each_themes_token_colors() {
        let md = "```toml\n# c\nhost = \"a\"\nport = 1\nflag = true\n```\n\n```yaml\nname: \"a\"\n---\n```\n";
        let blocks = [Rendered::Markdown(md.to_string())];
        for theme in [Theme::Mocha, Theme::Macchiato, Theme::Frappe, Theme::Latte] {
            let colors = theme.colors();
            let html = render_html(
                "T",
                &blocks,
                &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
                "plots",
                colors,
                None,
                &LinkMode::single_file(),
            );
            for class in [
                "syn-com", "syn-fn", "syn-str", "syn-num", "syn-kw", "syn-op",
            ] {
                assert!(html.contains(class), "{theme:?} missing {class}");
            }
            for (role, hex) in [
                ("syn-keyword", colors.syn_keyword.as_ref()),
                ("syn-function", colors.syn_function.as_ref()),
                ("syn-string", colors.syn_string.as_ref()),
                ("syn-number", colors.syn_number.as_ref()),
                ("syn-comment", colors.syn_comment.as_ref()),
                ("syn-operator", colors.syn_operator.as_ref()),
            ] {
                assert!(
                    html.contains(&format!("--rl-{role}: {hex};")),
                    "{theme:?} missing {role} {hex}"
                );
            }
            assert!(!html.contains("cdn"), "{theme:?}");
            assert!(!html.contains("onclick"), "{theme:?}");
        }
    }

    // ── render_html (integration) ──

    #[test]
    fn static_html_copies_prose_image_beside_the_page() {
        let src_dir = tempfile::tempdir().unwrap();
        let out_dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(src_dir.path().join("dot.png"), crate::prose_media::TINY_PNG).unwrap();
        std::fs::write(outside.path().join("secret.png"), b"outside").unwrap();
        let secret = outside.path().canonicalize().unwrap().join("secret.png");
        let src = src_dir.path().join("repro.md");
        std::fs::write(
            &src,
            format!(
                "# T\n\n![Scope diagram](dot.png)\n\n<img src=\"dot.png\" alt=\"Raw scope\">\n\n<img src=\"dot.png\" onerror=\"alert(1)\">\n\n![nope]({})\n",
                secret.display()
            ),
        )
        .unwrap();
        let out = out_dir.path().join("repro.html");
        crate::cmd_render(
            src,
            Some(out.clone()),
            crate::Format::Html,
            Theme::Dark.colors(),
        )
        .unwrap();
        let html = std::fs::read_to_string(&out).unwrap();
        assert!(html.contains("src=\"plots/repro/prose-1.png\""), "{html}");
        assert!(html.contains("alt=\"Raw scope\""), "{html}");
        // The handler is escaped text, not an attribute the browser runs.
        assert!(html.contains("onerror=&quot;alert(1)&quot;"), "{html}");
        assert!(!html.contains("onerror=\""), "{html}");
        assert!(!html.contains("src=\"dot.png\""), "{html}");
        assert!(!html.contains("secret.png"), "{html}");
        assert_eq!(
            std::fs::read(out_dir.path().join("plots/repro/prose-1.png")).unwrap(),
            crate::prose_media::TINY_PNG
        );
        assert!(!out_dir.path().join("plots/repro/prose-3.png").exists());
    }

    #[test]
    fn render_html_basic_structure() {
        let blocks = vec![Rendered::Markdown("# Hello".to_string())];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("<title>Test</title>"));
        assert!(html.contains("class=\"prose\""));
        assert!(html.contains("Generated by rustlab-notebook"));
    }

    /// Markdown tables and script tables share the page stylesheet.
    /// Stripes, the header wash, and rules are mixes of the theme
    /// foreground into the page background: 6%, 11%, and 30%.
    #[test]
    fn html_tables_blend_foreground_for_light_and_dark_themes() {
        let md = "| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |";
        for theme in [Theme::Light.colors(), Theme::Dark.colors()] {
            let html = render_html(
                "T",
                &[Rendered::Markdown(md.to_string())],
                &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
                "plots",
                theme,
                None,
                &LinkMode::single_file(),
            );
            let text = theme.css_var("text");
            let bg = theme.css_var("bg");
            for (pct, role) in [(6, "stripe"), (11, "header"), (30, "rule")] {
                let mix = format!("color-mix(in srgb, {text} {pct}%, {bg})");
                assert!(
                    html.contains(&mix),
                    "{} {role} missing ({mix})",
                    if theme.is_dark() { "dark" } else { "light" }
                );
            }
        }
    }

    #[test]
    fn render_html_styles_prose_links_and_sets_color_scheme() {
        let dark = Theme::Dark.colors();
        let html = render_html(
            "T",
            &[Rendered::Markdown("[x](https://example.com)".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            dark,
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("color-scheme: dark"), "{html}");
        assert!(
            html.contains(".prose a, .callout a, .exercise a"),
            "prose link rule missing"
        );
        assert!(
            html.contains(&format!("color: {}", dark.css_var("accent-secondary"))),
            "unvisited link colour should be accent_secondary"
        );
        assert!(
            html.contains("class=\"prose\""),
            "body link must sit in .prose"
        );
        assert!(html.contains("href=\"https://example.com\""), "{html}");

        let light = Theme::Light.colors();
        let html = render_html(
            "T",
            &[Rendered::Markdown("hi".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            light,
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("color-scheme: light"), "{html}");
        assert!(html.contains(&format!("color: {}", light.css_var("accent-secondary"))));
    }

    #[test]
    fn render_html_emits_theme_css_custom_properties() {
        let mocha = Theme::Mocha.colors();
        let html = render_html(
            "T",
            &[Rendered::Markdown("hi".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            mocha,
            None,
            &LinkMode::single_file(),
        );
        for (name, value) in mocha.css_tokens() {
            assert!(
                html.contains(&format!("{name}: {value};")),
                "missing {name}: {value};"
            );
        }
        // Stylesheet prefers the token with a literal fallback (visuals
        // unchanged if :root vars are stripped).
        assert!(html.contains(&format!("background: {}", mocha.css_var("bg"))));
        assert!(html.contains(&format!("color: {}", mocha.css_var("text"))));
        assert!(html.contains(&format!("color: {}", mocha.css_var("accent-secondary"))));
        assert!(html.contains(&format!("color: {}", mocha.css_var("syn-keyword"))));

        let latte = Theme::Latte.colors();
        let html = render_html(
            "T",
            &[Rendered::Markdown("hi".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            latte,
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("--rl-bg: #eff1f5;"));
        assert!(html.contains(&format!("background: {}", latte.css_var("bg"))));
    }

    #[test]
    fn theme_link_contrast_meets_wcag_aa() {
        // Pins the original bug: UA-default `#0000EE` on Mocha `#1e1e2e`
        // is ~1.75:1. Every theme's link colors, including Latte, must
        // clear 4.5:1 on the page and on the border (page-nav hover).
        let dark = Theme::Dark.colors();
        let unvisited =
            rustlab_plot::contrast_ratio(dark.accent_secondary.as_ref(), dark.bg.as_ref())
                .unwrap_or(0.0);
        assert!(
            unvisited >= 4.5,
            "dark unvisited link contrast {unvisited:.2} < 4.5 ({} on {})",
            dark.accent_secondary.as_ref(),
            dark.bg.as_ref()
        );
        let visited = rustlab_plot::contrast_ratio(dark.accent_primary.as_ref(), dark.bg.as_ref())
            .unwrap_or(0.0);
        assert!(
            visited >= 4.5,
            "dark visited link contrast {visited:.2} < 4.5 ({} on {})",
            dark.accent_primary.as_ref(),
            dark.bg.as_ref()
        );
        let ua = rustlab_plot::contrast_ratio("#0000EE", "#1e1e2e").unwrap_or(99.0);
        assert!(
            ua < 4.5,
            "UA-default blue on Mocha should fail WCAG — if this passes, the regression test is stale"
        );
        let light = Theme::Light.colors();
        for (surface, bg) in [
            ("page", light.bg.as_ref()),
            ("border", light.border.as_ref()),
        ] {
            let v =
                rustlab_plot::contrast_ratio(light.accent_secondary.as_ref(), bg).unwrap_or(0.0);
            assert!(
                v >= 4.5,
                "latte unvisited link on {surface} contrast {v:.2} < 4.5"
            );
        }
    }

    #[test]
    fn builtin_themes_set_color_scheme_and_dark_accents_meet_wcag() {
        use rustlab_plot::{builtin_theme_names, theme_colors};
        for name in ["mocha", "macchiato", "frappe", "latte", "dark", "light"] {
            let c = theme_colors(name).expect(name);
            let html = render_html(
                "T",
                &[Rendered::Markdown("hi".to_string())],
                &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
                "plots",
                c,
                None,
                &LinkMode::single_file(),
            );
            let expected = c.color_scheme();
            assert!(
                html.contains(&format!("color-scheme: {expected}")),
                "{name}: missing color-scheme: {expected}"
            );
            if c.is_dark() {
                let u = rustlab_plot::contrast_ratio(c.accent_secondary.as_ref(), c.bg.as_ref())
                    .unwrap_or(0.0);
                let v = rustlab_plot::contrast_ratio(c.accent_primary.as_ref(), c.bg.as_ref())
                    .unwrap_or(0.0);
                assert!(u >= 4.5, "{name} accent_secondary contrast {u:.2} < 4.5");
                assert!(v >= 4.5, "{name} accent_primary contrast {v:.2} < 4.5");
            }
        }
        // Aliases resolve.
        assert!(builtin_theme_names().contains(&"dark"));
        assert!(builtin_theme_names().contains(&"mocha"));
    }

    // ── Phase 3: stable block-id wrapping ──

    #[test]
    fn render_html_wraps_blocks_in_rl_block_section() {
        let blocks = vec![
            Rendered::Markdown("hello".to_string()),
            Rendered::Markdown("world".to_string()),
        ];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // Each prose block lives inside a rl-block section.
        let opens: Vec<_> = html
            .matches("<section class=\"rl-block\" id=\"b-")
            .collect();
        assert_eq!(
            opens.len(),
            2,
            "expected 2 block wrappers, full html:\n{html}"
        );
        // The pre-existing prose div is preserved inside the section.
        assert!(html.contains("class=\"prose\""));
    }

    #[test]
    fn render_html_block_ids_suffix_on_collision() {
        let blocks = vec![
            Rendered::Markdown("dup".to_string()),
            Rendered::Markdown("dup".to_string()),
            Rendered::Markdown("unique".to_string()),
        ];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // The two `dup` blocks have identical content → identical
        // 8-char hashes → second gets the "-1" suffix.
        let suffixed = html.matches("\" id=\"b-").count();
        assert_eq!(suffixed, 3);
        assert!(
            html.matches("-1\">").count() >= 1,
            "expected a collision-suffixed id (…-1) in:\n{html}",
        );
    }

    #[test]
    fn render_html_block_ids_stable_across_renders() {
        let blocks = vec![Rendered::Markdown("stable content".to_string())];
        let h1 = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let h2 = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let id1 = h1
            .split("id=\"b-")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let id2 = h2
            .split("id=\"b-")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(id1, id2, "block id changed between identical renders");
    }

    // ── data-code-idx stamping (cell execution) ──

    fn code(source: &str) -> Rendered {
        Rendered::Code {
            source: source.to_string(),
            text_output: String::new(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }
    }

    #[test]
    fn code_sections_stamped_with_executable_ordinal() {
        let blocks = vec![
            Rendered::Markdown("prose".to_string()),
            code("a = 1"),
            Rendered::Markdown("more prose".to_string()),
            code("b = 2"),
        ];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains("data-code-idx=\"0\""),
            "first code block is idx 0"
        );
        assert!(
            html.contains("data-code-idx=\"1\""),
            "second code block is idx 1"
        );
        // Prose sections carry no ordinal.
        assert_eq!(html.matches("data-code-idx=").count(), 2);
    }

    #[test]
    fn hidden_mermaid_advances_the_ordinal() {
        // Hidden mermaid emits no section but occupies a cache slot — the
        // following code block's stamp must skip its index.
        let blocks = vec![
            code("a = 1"),
            Rendered::Mermaid {
                source: "flowchart LR\nA-->B".to_string(),
                hidden: true,
                details: None,
                caption: None,
            },
            code("b = 2"),
        ];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("data-code-idx=\"0\""));
        assert!(
            html.contains("data-code-idx=\"2\""),
            "code after hidden mermaid must be idx 2, not 1:\n{html}"
        );
        assert!(
            !html.contains("data-code-idx=\"1\""),
            "slot 1 is the hidden mermaid"
        );
    }

    #[test]
    fn visible_mermaid_section_is_not_stamped() {
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\nA-->B".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            !html.contains("data-code-idx="),
            "mermaid gets no Run affordance"
        );
    }

    #[test]
    fn stamping_does_not_change_block_ids() {
        // The ordinal attribute is spliced into the open tag only — the
        // content-hash id must be identical to what an unstamped prose
        // block with the same content would get. Compare a code block's
        // id across two renders where its *ordinal* differs (an earlier
        // code block was inserted): same content → same id.
        // Identifiers survive `highlight_rustlab` verbatim; operators and
        // numbers get wrapped in spans, so match on the bare name only.
        let plot = std::path::PathBuf::from("/tmp/rustlab_test_plots");
        let solo = render_html(
            "T",
            &[code("xyzzy = 1")],
            &plot,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let shifted = render_html(
            "T",
            &[code("unrelated = 2"), code("xyzzy = 1")],
            &plot,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let id_of = |html: &str, marker: &str| -> String {
            // Find the section whose body contains `marker`, return its id.
            html.split("<section class=\"rl-block\" id=\"")
                .skip(1)
                .find(|chunk| chunk.contains(marker))
                .and_then(|chunk| chunk.split('"').next())
                .unwrap_or_default()
                .to_string()
        };
        let a = id_of(&solo, "xyzzy");
        let b = id_of(&shifted, "xyzzy");
        assert!(!a.is_empty());
        assert_eq!(a, b, "content-hash id must not depend on the ordinal stamp");
    }

    #[test]
    fn render_html_code_block() {
        let blocks = vec![Rendered::Code {
            source: "x = 42".to_string(),
            text_output: "ans = 42".to_string(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"source\""));
        assert!(html.contains("class=\"output\""));
        assert!(html.contains("ans = 42"));
        assert!(html.contains("class=\"rl-cell\""));
    }

    /// A table's captured HTML span becomes a real themed `<table>`.
    /// A forged span is escaped into the output pre.
    #[test]
    fn render_html_inserts_a_safe_table_and_escapes_a_forged_one() {
        use rustlab_script::eval::table::{TABLE_HTML_BEGIN, TABLE_HTML_END};
        let safe_table = "<table class=\"rl-table\"><thead><tr><th>x</th></tr></thead><tbody><tr><td class=\"rl-num\">1</td></tr></tbody></table>";
        let safe = format!("  x\n  _\n\n  1\n{TABLE_HTML_BEGIN}{safe_table}{TABLE_HTML_END}");
        let blocks = vec![Rendered::Code {
            source: "T = table(x)".to_string(),
            text_output: safe,
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("table.rl-table"), "{html}");
        assert!(html.contains("var(--rl-"), "{html}");
        let table_at = html.find("<table class=\"rl-table\">").expect("table");
        let pre_at = html.find("<pre class=\"output\">").expect("pre");
        assert!(
            pre_at < table_at,
            "the text form stays in <pre>, the table follows"
        );
        assert!(html.contains("</pre>\n<table class=\"rl-table\">"));

        let forged = format!("{TABLE_HTML_BEGIN}<script>alert(1)</script>{TABLE_HTML_END}");
        let blocks = vec![Rendered::Code {
            source: "T".to_string(),
            text_output: forged,
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(!html.contains("<script>alert(1)</script>"), "{html}");
    }

    /// Source and printed output share `.rl-cell`. Plot markup stays outside
    /// that wrapper, in both Catppuccin themes. The rule color is the theme
    /// accent baked into the stylesheet (no inline style on the cell).
    #[test]
    fn render_html_indents_source_and_output_not_plots() {
        use rustlab_plot::{FigureState, LineStyle, PlotKind, Series, SeriesColor};
        let mut fig = FigureState::new();
        fig.subplots[0].series.push(Series {
            label: String::new(),
            x_data: vec![0.0, 1.0],
            y_data: vec![0.0, 1.0],
            color: SeriesColor::Blue,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let blocks = vec![Rendered::Code {
            source: "x = 1:2\nplot(x)".to_string(),
            text_output: "ans = 1  2".to_string(),
            error: Some("plot warning".to_string()),
            figures: vec![fig],
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        for (theme, accent) in [
            (Theme::Dark.colors(), "#cba6f7"),
            (Theme::Light.colors(), "#7113ec"),
        ] {
            let html = render_html(
                "Test",
                &blocks,
                &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
                "plots",
                theme,
                None,
                &LinkMode::single_file(),
            );
            assert!(html.contains(".rl-cell {"), "stylesheet missing .rl-cell");
            // The rule is token-first with the palette literal as fallback.
            let accent_var = theme.css_var("accent-primary");
            assert!(accent_var.contains(accent), "{accent_var}");
            assert!(
                html.contains(&format!("border-left: 3px solid {accent_var}")),
                "accent rule for {accent} missing"
            );
            let cell_at = html
                .find("<div class=\"rl-cell rl-cell-error\">")
                .expect("rl-cell");
            let plot_at = html
                .find("class=\"plot-container\"")
                .expect("plot-container");
            assert!(cell_at < plot_at, "plot should follow the indented cell");
            let cell = &html[cell_at..plot_at];
            assert!(cell.contains("class=\"source\""), "{cell}");
            assert!(cell.contains("class=\"output\""), "{cell}");
            assert!(cell.contains("class=\"error\""), "{cell}");
            assert!(cell.contains("ans = 1  2"), "{cell}");
            assert!(!cell.contains("<img"), "{cell}");
            assert!(
                html.contains("--rl-accent:"),
                "summary caret uses the theme accent token"
            );
        }
    }

    /// Source is an open disclosure inside `.rl-cell`. Output, errors, and
    /// plots stay outside that disclosure.
    #[test]
    fn render_html_source_is_open_details_output_is_not() {
        use rustlab_plot::{FigureState, LineStyle, PlotKind, Series, SeriesColor};
        let mut fig = FigureState::new();
        fig.subplots[0].series.push(Series {
            label: String::new(),
            x_data: vec![0.0, 1.0],
            y_data: vec![0.0, 1.0],
            color: SeriesColor::Blue,
            style: LineStyle::Solid,
            kind: PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let blocks = vec![Rendered::Code {
            source: "x = 1:2\nplot(x)".to_string(),
            text_output: "ans = 1  2".to_string(),
            error: Some("plot warning".to_string()),
            figures: vec![fig],
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let cell_at = html
            .find("<div class=\"rl-cell rl-cell-error\">")
            .expect("rl-cell");
        let plot_at = html
            .find("class=\"plot-container\"")
            .expect("plot-container");
        let cell = &html[cell_at..plot_at];
        let open_at = cell
            .find("<details class=\"rl-src\" open>")
            .expect("open source disclosure");
        let summary_at = cell
            .find("<summary class=\"rl-lang\">rustlab</summary>")
            .expect("summary");
        let close_at = cell.find("</details>").expect("details close");
        assert!(open_at < summary_at && summary_at < close_at);
        let inside = &cell[open_at..close_at];
        assert!(inside.contains("class=\"source\""), "{inside}");
        assert!(
            inside.contains("syn-"),
            "highlight spans stay inside the source disclosure: {inside}"
        );
        assert!(!inside.contains("class=\"output\""), "{inside}");
        assert!(!inside.contains("class=\"error\""), "{inside}");
        assert!(!inside.contains("plot-container"), "{inside}");
        let after = &cell[close_at..];
        assert!(after.contains("class=\"output\""), "{after}");
        assert!(after.contains("class=\"error\""), "{after}");
        assert!(after.contains("ans = 1  2"), "{after}");
        assert!(!html[plot_at..].contains("class=\"rl-src\""));
    }

    /// `<!-- details: -->` still wraps output and plots in the author's
    /// disclosure. The source disclosure sits above it and is not nested.
    #[test]
    fn render_html_details_directive_does_not_nest_source() {
        let blocks = vec![Rendered::Code {
            source: "x = 1".to_string(),
            text_output: "ans = 1".to_string(),
            error: Some("warn".to_string()),
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: Some("Show sweep".to_string()),
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let src_at = html
            .find("<details class=\"rl-src\" open>")
            .expect("source disclosure");
        let author_at = html
            .find("<details class=\"code-details\">")
            .expect("author disclosure");
        assert!(
            src_at < author_at,
            "source disclosure stays above the author's"
        );
        let author = &html[author_at..];
        let author_end = author.find("</details>").expect("author close");
        let author_body = &author[..author_end];
        assert!(author_body.contains("<summary>Show sweep</summary>"));
        assert!(author_body.contains("class=\"output\""));
        assert!(author_body.contains("ans = 1"));
        assert!(author_body.contains("class=\"error\""));
        assert!(
            author_body.contains("class=\"rl-cell rl-cell-error\""),
            "the output cell keeps the error rule inside details: {author_body}"
        );
        assert!(!author_body.contains("class=\"rl-src\""));
        assert!(!author_body.contains("class=\"source\""));
        let source_body = &html[src_at..author_at];
        let source_cell = &html[..src_at];
        assert!(
            source_cell.ends_with("<div class=\"rl-cell rl-cell-error\">\n")
                || source_cell.contains(
                    "<div class=\"rl-cell rl-cell-error\">\n<details class=\"rl-src\" open>"
                ),
            "the source cell keeps the error rule above details"
        );
        assert!(source_body.contains("class=\"source\""));
        assert!(!source_body.contains("class=\"output\""));
    }

    #[test]
    fn resolve_source_open_cell_beats_frontmatter_beats_rc_beats_default() {
        assert!(resolve_source_open(None, None, None));
        assert!(!resolve_source_open(None, None, Some(false)));
        assert!(resolve_source_open(None, Some(true), Some(false)));
        assert!(!resolve_source_open(None, Some(false), Some(true)));
        assert!(resolve_source_open(Some(true), Some(false), Some(false)));
        assert!(!resolve_source_open(Some(false), Some(true), Some(true)));
    }

    /// Notebook default collapsed (frontmatter or rc). A cell directive
    /// forces open, `hide` removes the disclosure, and `details` honors
    /// the cell's open state on the sibling source disclosure.
    #[test]
    fn render_html_code_fold_respects_cell_notebook_hide_and_details() {
        let src = "\
<!-- code: open -->
```rustlab
x = 1
```

```rustlab
y = 2
```

<!-- hide -->
<!-- code: open -->
```rustlab
z = 3
```

<!-- details: More -->
<!-- code: open -->
```rustlab
w = 4
```
";
        let blocks = crate::parse::parse_notebook(src);
        let rendered = crate::execute::execute_notebook(&blocks);
        let _guard = NotebookSourceOpenGuard::set(false);
        let html = render_html(
            "Test",
            &rendered,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let section = |idx: usize| {
            let marker = format!("data-code-idx=\"{idx}\"");
            let at = html
                .find(&marker)
                .unwrap_or_else(|| panic!("missing {marker}"));
            let start = html[..at].rfind("<section").expect("section");
            let rest = &html[start..];
            let end = rest.find("</section>").expect("section end");
            &rest[..end]
        };
        let open = section(0);
        assert!(open.contains("<details class=\"rl-src\" open>"), "{open}");
        let inherited = section(1);
        assert!(
            inherited.contains("<details class=\"rl-src\">"),
            "cell without a directive inherits collapsed: {inherited}"
        );
        assert!(
            !inherited.contains("<details class=\"rl-src\" open>"),
            "{inherited}"
        );
        assert!(inherited.contains("class=\"source\""), "{inherited}");
        let hidden = section(2);
        assert!(!hidden.contains("class=\"rl-src\""), "hide wins: {hidden}");
        assert!(!hidden.contains("class=\"source\""), "{hidden}");
        let details = section(3);
        assert!(
            details.contains("<details class=\"rl-src\" open>"),
            "{details}"
        );
        assert!(details.contains("<summary>More</summary>"), "{details}");
        let src_at = details.find("class=\"rl-src\"").unwrap();
        let author_at = details.find("class=\"code-details\"").unwrap();
        assert!(src_at < author_at, "source disclosure stays above details");
    }

    #[test]
    fn render_html_error_block() {
        let blocks = vec![Rendered::Code {
            source: "bad".to_string(),
            text_output: String::new(),
            error: Some("undefined variable".to_string()),
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"error\""));
        assert!(html.contains("undefined variable"));
        assert!(
            html.contains("<a class=\"rl-errors\" href=\"#rl-error-1\">1 error</a>"),
            "one failure is singular: {html}"
        );
        assert!(html.contains("id=\"rl-error-1\""), "{html}");
    }

    /// A failed cell keeps the red `<pre class="error">`, paints the left
    /// rule in the error color, opens its source even when the notebook
    /// fold is collapsed, and is the target of the top-bar chip. A clean
    /// cell on the same page stays collapsed and uncolored. The chip is
    /// absent when nothing failed.
    #[test]
    fn render_html_failed_cell_chrome_and_error_chip() {
        let _guard = NotebookSourceOpenGuard::set(false);
        let cell = |source: &str, error: Option<&str>, open: Option<bool>| Rendered::Code {
            source: source.to_string(),
            text_output: String::new(),
            error: error.map(str::to_string),
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: open,
            widget_reads: Vec::new(),
        };
        let blocks = vec![
            cell("y = 1", None, None),
            cell("bad", Some("undefined variable"), Some(false)),
            cell("also bad", Some("second boom"), Some(false)),
        ];
        let theme = test_theme();
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            theme,
            None,
            &LinkMode::single_file(),
        );
        let error_text = theme.css_var("error-text");
        assert!(
            html.contains(".rl-cell.rl-cell-error"),
            "failed-cell rule missing: {html}"
        );
        assert!(
            html.contains(&format!("border-left-color: {error_text}")),
            "error-colored rule missing"
        );
        let section = |idx: usize| {
            let marker = format!("data-code-idx=\"{idx}\"");
            let at = html
                .find(&marker)
                .unwrap_or_else(|| panic!("missing {marker}"));
            let start = html[..at].rfind("<section").expect("section");
            let rest = &html[start..];
            let end = rest.find("</section>").expect("section end");
            &rest[..end]
        };
        let clean = section(0);
        assert!(
            clean.contains("<details class=\"rl-src\">"),
            "clean cell stays collapsed: {clean}"
        );
        assert!(
            !clean.contains("<details class=\"rl-src\" open>"),
            "{clean}"
        );
        assert!(!clean.contains("rl-cell-error"), "{clean}");
        assert!(!clean.contains("id=\"rl-error-"), "{clean}");
        let failed = section(1);
        assert!(
            failed.contains("<div class=\"code-block\" id=\"rl-error-1\">"),
            "first failure anchor: {failed}"
        );
        assert!(
            failed.contains("class=\"rl-cell rl-cell-error\""),
            "{failed}"
        );
        assert!(
            failed.contains("<details class=\"rl-src\" open>"),
            "an error opens the source despite code: collapsed: {failed}"
        );
        assert!(failed.contains("<pre class=\"error\">"), "{failed}");
        assert!(failed.contains("undefined variable"), "{failed}");
        let failed_again = section(2);
        assert!(
            failed_again.contains("<div class=\"code-block\" id=\"rl-error-2\">"),
            "{failed_again}"
        );
        assert!(
            failed_again.contains("<details class=\"rl-src\" open>"),
            "{failed_again}"
        );
        assert!(
            html.contains("<a class=\"rl-errors\" href=\"#rl-error-1\">2 errors</a>"),
            "chip should name the count and jump to the first failure: {html}"
        );
        let header_end = html.find("</header>").expect("header");
        assert!(
            html[..header_end].contains("class=\"rl-errors\""),
            "chip belongs in the top bar"
        );

        let clean_page = render_html(
            "Test",
            &blocks[..1],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            theme,
            None,
            &LinkMode::single_file(),
        );
        assert!(
            !clean_page.contains("<a class=\"rl-errors\""),
            "no chip when nothing failed"
        );
        assert!(
            !clean_page.contains("id=\"rl-error-"),
            "no failure anchor on a clean page"
        );
        assert!(
            !clean_page.contains("<div class=\"rl-cell rl-cell-error\">"),
            "a clean cell keeps the accent rule"
        );
    }

    #[test]
    fn render_html_hidden_block() {
        let blocks = vec![Rendered::Code {
            source: "secret = 42".to_string(),
            text_output: "ans = 42".to_string(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: true,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // Source should not appear
        assert!(!html.contains("secret = 42"));
        assert!(!html.contains("class=\"source\""));
        assert!(!html.contains("class=\"rl-src\""));
        // But output should still appear
        assert!(html.contains("ans = 42"));
    }

    #[test]
    fn render_html_empty_output_not_shown() {
        let blocks = vec![Rendered::Code {
            source: "x = 1;".to_string(),
            text_output: "   \n  ".to_string(), // whitespace only
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // Source shown, but no output div
        assert!(html.contains("class=\"source\""));
        assert!(!html.contains("class=\"output\""));
    }

    #[test]
    fn render_html_katex_included() {
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("/assets/katex/katex.min.css"));
        assert!(html.contains("/assets/katex/contrib/auto-render.min.js"));
        assert!(!html.contains("cdn.jsdelivr.net"));
        assert!(!html.contains("cdn.plot.ly"));
        // Watch CSP (nonce + strict-dynamic) blocks inline event handlers,
        // so auto-render must start from a script body, not onload=.
        assert!(html.contains("DOMContentLoaded"));
        assert!(html.contains("renderMathInElement"));
        assert!(!html.contains("onload="), "inline onload is blocked by CSP");
        assert!(
            !html.contains("onclick="),
            "inline onclick is blocked by CSP"
        );
    }

    #[test]
    fn render_html_plotly_included() {
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("/assets/plotly.min.js"));
        assert!(!rustlab_plot::html_loads_remote_script_or_style(&html));
    }

    #[test]
    fn render_html_nav_toggle() {
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("nav-toggle"));
        assert!(html.contains("button.nav-toggle"));
        assert!(!html.contains("onclick="));
    }

    #[test]
    fn render_html_title_escaped() {
        let html = render_html(
            "A <script> & \"test\"",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("A &lt;script&gt; &amp; &quot;test&quot;"));
    }

    #[test]
    fn render_html_syntax_highlighting_in_code() {
        let blocks = vec![Rendered::Code {
            source: "for k = 1:10\n  plot(k)\nend".to_string(),
            text_output: String::new(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("syn-kw"));
        assert!(html.contains("syn-fn"));
        assert!(html.contains("syn-num"));
    }

    #[test]
    fn render_html_hash_comment_is_syn_com() {
        let blocks = vec![Rendered::Code {
            source: "# comment\nx = 1".to_string(),
            text_output: String::new(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains("<span class=\"syn-com\"># comment</span>"),
            "{html}"
        );
    }

    #[test]
    fn render_html_nav_from_headings() {
        let blocks = vec![Rendered::Markdown(
            "# Section One\n\n## Sub Section".to_string(),
        )];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("id=\"section-one\""));
        assert!(html.contains("id=\"sub-section\""));
        assert!(html.contains("Section One"));
        assert!(html.contains("Sub Section"));
    }

    // ── cross-notebook link resolution (LinkMode) ──
    //
    // The old `rewrite_md_links` was a raw string replace on unparsed
    // markdown: it corrupted external URLs ending in `.md`, rewrote inside
    // code spans, and missed titled and reference-style links entirely.
    // These tests pin the resolver's contract at both altitudes: the
    // destination-level rules here, the full-pipeline behaviour below.

    fn server_mode(pairs: &[(&str, &str)], current_rel_dir: &str) -> LinkMode {
        LinkMode::Server {
            slugs: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            index_at_root: true,
            titles: Default::default(),
            current_rel_dir: current_rel_dir.to_string(),
        }
    }

    #[test]
    fn link_dest_static_swaps_md_for_html() {
        let mode = LinkMode::single_file();
        assert_eq!(
            rewrite_link_dest("filter.md", &mode).as_deref(),
            Some("filter.html")
        );
        // Fragment survives verbatim.
        assert_eq!(
            rewrite_link_dest("other.md#intro", &mode).as_deref(),
            Some("other.html#intro")
        );
        // Non-.md destinations pass through untouched.
        assert_eq!(rewrite_link_dest("image.png", &mode), None);
        assert_eq!(rewrite_link_dest("#local-anchor", &mode), None);
    }

    #[test]
    fn link_dest_never_touches_external_or_absolute_urls() {
        // The old string replace corrupted every one of these to `.html`.
        for mode in [
            LinkMode::single_file(),
            server_mode(&[("doc.md", "doc")], ""),
        ] {
            for dest in [
                "https://example.com/README.md",
                "https://github.com/x/y/blob/main/doc.md",
                "http://host/doc.md#frag",
                "mailto:someone@example.md",
                "//host/proto-relative.md",
                "/docs/absolute.md",
            ] {
                assert_eq!(
                    rewrite_link_dest(dest, &mode),
                    None,
                    "{dest} must pass through unrewritten"
                );
            }
        }
    }

    #[test]
    fn link_dest_static_collection_only_rewrites_emitted_siblings() {
        // Directory renders know exactly which .html files they emit; a
        // link to anything else (partial, dangling target) is left as
        // written — visibly broken beats a manufactured 404.
        let known: HashSet<String> = [
            "01-intro.md".to_string(),
            "index.md".to_string(),
            "ch2/notes.md".to_string(),
        ]
        .into_iter()
        .collect();
        let mode = LinkMode::Static {
            known: Some(known.clone()),
            current_rel_dir: String::new(),
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("01-intro.md", &mode).as_deref(),
            Some("01-intro.html")
        );
        assert_eq!(
            rewrite_link_dest("index.md", &mode).as_deref(),
            Some("index.html")
        );
        // The walk is recursive: nested targets rewrite when emitted.
        assert_eq!(
            rewrite_link_dest("ch2/notes.md", &mode).as_deref(),
            Some("ch2/notes.html")
        );
        assert_eq!(rewrite_link_dest("_setup.md", &mode), None, "partial");
        assert_eq!(rewrite_link_dest("nope.md", &mode), None, "dangling");

        // From inside ch2/, links resolve against the known set via the
        // page's rel dir but keep the author's relative form.
        let nested = LinkMode::Static {
            known: Some(known),
            current_rel_dir: "ch2".to_string(),
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("../01-intro.md", &nested).as_deref(),
            Some("../01-intro.html")
        );
        assert_eq!(rewrite_link_dest("../gone.md", &nested), None);
    }

    #[test]
    fn link_dest_server_resolves_to_slug_routes() {
        let mode = server_mode(
            &[("01-intro.md", "01-intro"), ("02-filter.md", "02-filter")],
            "",
        );
        assert_eq!(
            rewrite_link_dest("02-filter.md", &mode).as_deref(),
            Some("/n/02-filter")
        );
        assert_eq!(
            rewrite_link_dest("./02-filter.md#setup", &mode).as_deref(),
            Some("/n/02-filter#setup")
        );
        // index.md is the index page's body, not a notebook: it has no
        // slug and must land on the server root.
        assert_eq!(rewrite_link_dest("index.md", &mode).as_deref(), Some("/"));
        // Dangling and partial targets: left exactly as written.
        assert_eq!(rewrite_link_dest("nope.md", &mode), None);
        assert_eq!(rewrite_link_dest("_setup.md", &mode), None);
    }

    #[test]
    fn link_dest_server_resolves_nested_paths_by_path_not_stem() {
        // ch1/01-intro.md and 01-intro.md share a stem but hold distinct
        // slugs; the link must resolve to the slug of the file the path
        // names. A stem-keyed map fails this test.
        let mode = server_mode(
            &[
                ("01-intro.md", "01-intro"),
                ("ch1/01-intro.md", "01-intro-2"),
                ("ch2/notes.md", "notes"),
            ],
            "ch1",
        );
        assert_eq!(
            rewrite_link_dest("01-intro.md", &mode).as_deref(),
            Some("/n/ch1/01-intro"),
            "relative to ch1/, `01-intro.md` is the ch1 file"
        );
        assert_eq!(
            rewrite_link_dest("../01-intro.md", &mode).as_deref(),
            Some("/n/01-intro")
        );
        assert_eq!(
            rewrite_link_dest("../ch2/notes.md", &mode).as_deref(),
            Some("/n/ch2/notes")
        );
        // `..` escaping the collection root cannot resolve — left alone.
        assert_eq!(rewrite_link_dest("../../outside.md", &mode), None);
    }

    #[test]
    fn link_dest_server_falls_back_to_collection_root_and_unique_basename() {
        // Nested authors (and wikilinks, which are vault-relative) write
        // `ch2/notes.md` without a `../`. Page-relative that is
        // `ch1/ch2/notes.md` — a miss. Root-relative and unique-basename
        // fallbacks are what make watch navigation work.
        let mode = server_mode(
            &[
                ("01-intro.md", "01-intro"),
                ("ch1/01-intro.md", "01-intro-2"),
                ("ch2/notes.md", "notes"),
            ],
            "ch1",
        );
        assert_eq!(
            rewrite_link_dest("ch2/notes.md", &mode).as_deref(),
            Some("/n/ch2/notes"),
            "collection-root path from a nested page"
        );
        assert_eq!(
            rewrite_link_dest("notes.md", &mode).as_deref(),
            Some("/n/ch2/notes"),
            "unique basename when the name exists once"
        );
        // Same-dir still wins over a root file of the same name.
        assert_eq!(
            rewrite_link_dest("01-intro.md", &mode).as_deref(),
            Some("/n/ch1/01-intro")
        );
        // Explicit `./` / `../` do not take the fallback.
        assert_eq!(rewrite_link_dest("./ch2/notes.md", &mode), None);
        assert_eq!(rewrite_link_dest("../../outside.md", &mode), None);
    }

    #[test]
    fn link_dest_unique_basename_refuses_collision() {
        let mode = server_mode(
            &[
                ("ch1/a.md", "a"),
                ("ch2/dup.md", "dup"),
                ("ch3/dup.md", "dup-2"),
            ],
            "ch1",
        );
        // Bare name is ambiguous — leave as written rather than pick a
        // winner. Same-dir still wins when the page actually has the file.
        assert_eq!(rewrite_link_dest("dup.md", &mode), None);
        let same_dir = server_mode(
            &[("ch1/dup.md", "dup-ch1"), ("ch2/dup.md", "dup-ch2")],
            "ch1",
        );
        assert_eq!(
            rewrite_link_dest("dup.md", &same_dir).as_deref(),
            Some("/n/ch1/dup")
        );
    }

    #[test]
    fn link_dest_static_fallback_climbs_out_of_nested_dir() {
        let known: HashSet<String> = ["01-intro.md".to_string(), "ch2/notes.md".to_string()]
            .into_iter()
            .collect();
        let nested = LinkMode::Static {
            known: Some(known),
            current_rel_dir: "ch1".to_string(),
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("ch2/notes.md", &nested).as_deref(),
            Some("../ch2/notes.html"),
            "fallback must emit href_between, not the dest as written"
        );
        assert_eq!(
            rewrite_link_dest("notes.md", &nested).as_deref(),
            Some("../ch2/notes.html")
        );
        // Page-relative form is unchanged.
        assert_eq!(
            rewrite_link_dest("../01-intro.md", &nested).as_deref(),
            Some("../01-intro.html")
        );
    }

    #[test]
    fn link_dest_single_file_rewrites_parent_relative_paths() {
        // Doc contract: known: None rewrites UNCONDITIONALLY — including
        // `../sibling.md`, which may well be rendered separately. The
        // normalize gate (correct for collections, where `..` really does
        // escape) was wrongly applied here too.
        let mode = LinkMode::single_file();
        assert_eq!(
            rewrite_link_dest("../ch1/intro.md", &mode).as_deref(),
            Some("../ch1/intro.html")
        );
        assert_eq!(
            rewrite_link_dest("../../far.md#sec", &mode).as_deref(),
            Some("../../far.html#sec")
        );
    }

    #[test]
    fn link_dest_percent_encoded_paths_resolve_against_literal_names() {
        // `foo%20bar.md` is the standard spelling for a link to
        // `foo bar.md`; the known set and slug map hold literal on-disk
        // names, so the encoded form silently dangled while the raw-space
        // form resolved. Decode for the lookup; emit the path as written.
        let known: HashSet<String> = ["foo bar.md".to_string()].into_iter().collect();
        let mode = LinkMode::Static {
            known: Some(known),
            current_rel_dir: String::new(),
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("foo%20bar.md", &mode).as_deref(),
            Some("foo%20bar.html"),
            "encoded spelling must resolve, keeping its encoding"
        );
        let mode = server_mode(&[("foo bar.md", "foo-bar")], "");
        assert_eq!(
            rewrite_link_dest("foo%20bar.md", &mode).as_deref(),
            Some("/n/foo%20bar")
        );
        // Invalid escapes pass through to the (failing) literal lookup.
        assert_eq!(rewrite_link_dest("bad%2.md", &mode), None);
    }

    #[test]
    fn link_dest_file_set_serves_a_listed_index_md_as_a_page() {
        // `watch index.md ch2/a.md` names index.md on the command line, so
        // it is a notebook at /n/index, not the listing body at `/`.
        let mode = LinkMode::Server {
            slugs: [
                ("index.md".to_string(), "index".to_string()),
                ("ch2/a.md".to_string(), "ch2/a".to_string()),
            ]
            .into_iter()
            .collect(),
            current_rel_dir: "ch2".to_string(),
            index_at_root: true,
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("../index.md#top", &mode).as_deref(),
            Some("/n/index#top")
        );
        // Directory mode never lists index.md, so it still maps to `/`.
        let dir = server_mode(&[("ch2/a.md", "ch2/a")], "ch2");
        assert_eq!(rewrite_link_dest("../index.md", &dir).as_deref(), Some("/"));
    }

    #[test]
    fn link_dest_single_file_server_leaves_index_md_alone() {
        // A single-file serve's `/` redirects back to the lone notebook —
        // mapping index.md there sent `[home](index.md)` in a circle.
        let mode = LinkMode::Server {
            slugs: [("solo.md".to_string(), "solo".to_string())]
                .into_iter()
                .collect(),
            current_rel_dir: String::new(),
            index_at_root: false,
            titles: Default::default(),
        };
        assert_eq!(
            rewrite_link_dest("index.md", &mode),
            None,
            "left as written"
        );
        // Self-link still resolves.
        assert_eq!(
            rewrite_link_dest("solo.md", &mode).as_deref(),
            Some("/n/solo")
        );
    }

    fn titles_of(pairs: &[(&str, &str)]) -> LinkTitles {
        std::sync::Arc::new(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    /// Directory-render mode over `known`, with `titles` for some of them.
    fn titled_static(known: &[&str], titles: &[(&str, &str)], rel_dir: &str) -> LinkMode {
        LinkMode::Static {
            known: Some(known.iter().map(|s| s.to_string()).collect()),
            current_rel_dir: rel_dir.to_string(),
            titles: titles_of(titles),
        }
    }

    fn link_html(src: &str, mode: &LinkMode) -> String {
        markdown_to_html_linked(&transform_wikilinks(src), Some(mode), None)
    }

    #[test]
    fn link_text_defaults_to_target_title_for_every_unlabelled_form() {
        let mode = titled_static(
            &["01-tokens.md", "ch2/filters.md"],
            &[
                ("01-tokens.md", "Lesson 01: Tokens & Encoding"),
                ("ch2/filters.md", "Filters"),
            ],
            "",
        );
        let want = "<a href=\"01-tokens.html\">Lesson 01: Tokens &amp; Encoding</a>";
        for src in [
            "[[01-tokens]]",
            "[01-tokens](01-tokens.md)",
            "[01-tokens.md](01-tokens.md)",
            "[](01-tokens.md)",
            "[[01-tokens.md]]",
        ] {
            let html = link_html(src, &mode);
            assert!(html.contains(want), "{src} → {html}");
        }
        // Nested target: the written path, the vault path, or the bare
        // file name all count as "no label".
        for src in [
            "[[ch2/filters]]",
            "[ch2/filters](ch2/filters.md)",
            "[filters](ch2/filters.md)",
        ] {
            let html = link_html(src, &mode);
            assert!(
                html.contains("<a href=\"ch2/filters.html\">Filters</a>"),
                "{src} → {html}"
            );
        }
    }

    #[test]
    fn link_text_explicit_labels_are_kept() {
        let mode = titled_static(&["01-tokens.md"], &[("01-tokens.md", "Tokens")], "");
        for (src, text) in [
            ("[[01-tokens|Lesson 01]]", ">Lesson 01</a>"),
            ("[Lesson 01](01-tokens.md)", ">Lesson 01</a>"),
            ("[[01-tokens#Setup|the setup]]", ">the setup</a>"),
            // A code span is a deliberate file-name label.
            (
                "[`01-tokens.md`](01-tokens.md)",
                "><code>01-tokens.md</code></a>",
            ),
            // Mixed markup is a label, even when it spells the file name.
            ("[*01-tokens*](01-tokens.md)", "><em>01-tokens</em></a>"),
        ] {
            let html = link_html(src, &mode);
            assert!(html.contains(text), "{src} → {html}");
            assert!(!html.contains(">Tokens<"), "{src} retitled: {html}");
        }
    }

    #[test]
    fn link_text_anchor_form_keeps_the_section() {
        let mode = titled_static(&["01-tokens.md"], &[("01-tokens.md", "Tokens")], "");
        let html = link_html("[[01-tokens#One-hot vectors]]", &mode);
        assert!(
            html.contains(
                "<a href=\"01-tokens.html#one-hot-vectors\">Tokens § One-hot vectors</a>"
            ),
            "{html}"
        );
    }

    #[test]
    fn link_text_falls_back_to_file_name_without_a_title_or_resolution() {
        // Known but untitled: the file name stays.
        let mode = titled_static(&["a.md", "b.md"], &[("b.md", "Bee")], "");
        assert!(link_html("[[a]]", &mode).contains(">a</a>"));
        // Unresolved (not in the collection): left exactly as written.
        let html = link_html("[[zzz]]", &mode);
        assert!(html.contains("<a href=\"zzz.md\">zzz</a>"), "{html}");
        // Single-file render: no collection, so no title lookup.
        let html = link_html("[[b]]", &LinkMode::single_file());
        assert!(html.contains("<a href=\"b.html\">b</a>"), "{html}");
    }

    #[test]
    fn link_text_title_is_html_escaped() {
        let mode = titled_static(
            &["x.md"],
            &[("x.md", "<script>alert(1)</script> & \"q\"")],
            "",
        );
        let html = link_html("[[x]]", &mode);
        assert!(!html.contains("<script>"), "{html}");
        assert!(
            html.contains(">&lt;script&gt;alert(1)&lt;/script&gt; &amp; \"q\"</a>"),
            "{html}"
        );
    }

    #[test]
    fn link_text_server_mode_uses_titles_and_nested_relative_paths() {
        let mode = LinkMode::Server {
            slugs: [
                ("ch1/a.md".to_string(), "ch1/a".to_string()),
                ("ch2/b.md".to_string(), "ch2/b".to_string()),
            ]
            .into_iter()
            .collect(),
            current_rel_dir: "ch1".to_string(),
            index_at_root: true,
            titles: titles_of(&[("ch2/b.md", "Bee Notebook")]),
        };
        for src in [
            "[[ch2/b]]",
            "[b](../ch2/b.md)",
            "[../ch2/b](../ch2/b.md)",
            "[[b]]",
        ] {
            let html = link_html(src, &mode);
            assert!(
                html.contains("<a href=\"/n/ch2/b\">Bee Notebook</a>"),
                "{src} → {html}"
            );
        }
        assert!(link_html("[[ch2/b|B]]", &mode).contains(">B</a>"));
    }

    /// Render one markdown block through the full HTML pipeline in `mode`.
    fn render_md_linked(src: &str, mode: &LinkMode) -> String {
        let blocks = vec![Rendered::Markdown(src.to_string())];
        render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            mode,
        )
    }

    #[test]
    fn pipeline_rewrites_titled_links() {
        // `[x](a.md "title")` never matched the old `.md)` string replace,
        // so titled cross-references shipped broken in BOTH modes.
        let html = render_md_linked(
            r#"[x](02-filter.md "Filter lesson")"#,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains(r#"href="02-filter.html" title="Filter lesson""#),
            "titled link not rewritten with title preserved: {html}"
        );
        let html = render_md_linked(
            r#"[x](02-filter.md "Filter lesson")"#,
            &server_mode(&[("02-filter.md", "02-filter")], ""),
        );
        assert!(
            html.contains(r#"href="/n/02-filter" title="Filter lesson""#),
            "titled link not resolved to slug route: {html}"
        );
    }

    #[test]
    fn pipeline_rewrites_reference_style_links() {
        // `[flt]: 02-filter.md` has no `.md)` for a string replace to see;
        // the parser resolves the reference before the Link event fires.
        let src = "See [the filter][flt] lesson.\n\n[flt]: 02-filter.md#setup\n";
        let html = render_md_linked(src, &LinkMode::single_file());
        assert!(
            html.contains(r#"href="02-filter.html#setup""#),
            "reference-style link not rewritten: {html}"
        );
        let html = render_md_linked(src, &server_mode(&[("02-filter.md", "02-filter")], ""));
        assert!(
            html.contains(r#"href="/n/02-filter#setup""#),
            "reference-style link not resolved to slug route: {html}"
        );
    }

    #[test]
    fn pipeline_leaves_code_spans_and_fences_byte_identical() {
        // The old replace ran on raw markdown BEFORE parsing, so
        // `` `[link](a.md)` `` displayed as `[link](a.html)` — a rendered
        // code example asserting a rewrite the reader never wrote.
        let src = "Inline `[link](a.md)` span.\n\n```text\nsee [x](a.md)\n```\n";
        for mode in [LinkMode::single_file(), server_mode(&[("a.md", "a")], "")] {
            let html = render_md_linked(src, &mode);
            assert!(
                html.contains("[link](a.md)"),
                "inline code span was rewritten: {html}"
            );
            assert!(
                html.contains("see [x](a.md)"),
                "fenced block was rewritten: {html}"
            );
            assert!(
                !html.contains("a.html"),
                "code content leaked a rewrite: {html}"
            );
        }
    }

    #[test]
    fn pipeline_keeps_external_md_urls_intact() {
        // Confirmed corruption before the resolver: this exact form
        // rendered as `https://example.com/README.html`.
        let html = render_md_linked(
            "[readme](https://example.com/README.md)",
            &LinkMode::single_file(),
        );
        assert!(
            html.contains(r#"href="https://example.com/README.md""#),
            "external URL was corrupted: {html}"
        );
    }

    #[test]
    fn pipeline_bare_md_angle_reference_is_literal_text() {
        // CommonMark autolinks require a scheme: `<02-filter.md>` is plain
        // text, not a link. Pinned so nobody "fixes" it with string
        // matching later.
        let html = render_md_linked("see <02-filter.md> here", &LinkMode::single_file());
        assert!(
            !html.contains("href=\"02-filter"),
            "text became a link: {html}"
        );
        assert!(
            html.contains("&lt;02-filter.md&gt;"),
            "angle reference should render as literal text: {html}"
        );
    }

    #[test]
    fn pipeline_resolves_wikilinks_through_the_same_seam() {
        // `[[02-filter#Setup|the setup]]` → transform_wikilinks emits
        // `[the setup](02-filter.md#setup)` (fragment lowercased) → the
        // resolver routes it per mode. The fragment must match the id the
        // explicit-anchor pipeline emits for `## Setup {#setup}`.
        let src = "see [[02-filter#Setup|the setup]]";
        let html = render_md_linked(src, &LinkMode::single_file());
        assert!(
            html.contains(r#"href="02-filter.html#setup""#),
            "wikilink not resolved statically: {html}"
        );
        let html = render_md_linked(src, &server_mode(&[("02-filter.md", "02-filter")], ""));
        assert!(
            html.contains(r#"href="/n/02-filter#setup""#),
            "wikilink not resolved to slug route: {html}"
        );
    }

    #[test]
    fn pipeline_nested_wikilink_uses_vault_relative_path() {
        // `[[ch2/notes]]` → `[ch2/notes](ch2/notes.md)`. From ch1/ that
        // is not page-relative; the root-relative fallback must fire or
        // watch navigation 404s.
        let html = render_md_linked(
            "see [[ch2/notes]]",
            &server_mode(&[("ch2/notes.md", "notes")], "ch1"),
        );
        assert!(
            html.contains(r#"href="/n/ch2/notes""#),
            "nested wikilink not resolved to path route: {html}"
        );
        let known: HashSet<String> = ["ch2/notes.md".to_string()].into_iter().collect();
        let html = render_md_linked(
            "see [[ch2/notes]]",
            &LinkMode::Static {
                known: Some(known),
                current_rel_dir: "ch1".to_string(),
                titles: Default::default(),
            },
        );
        assert!(
            html.contains(r#"href="../ch2/notes.html""#),
            "nested static wikilink must climb out of ch1/: {html}"
        );
    }

    #[test]
    fn pipeline_resolves_links_inside_callouts() {
        // Callout bodies run through their own markdown_to_html call
        // (the second rewrite site) — same resolution applies.
        let blocks = vec![Rendered::Callout {
            kind: CalloutKind::Note,
            title: None,
            content: "see [next](02-filter.md)".to_string(),
        }];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &server_mode(&[("02-filter.md", "02-filter")], ""),
        );
        assert!(
            html.contains(r#"href="/n/02-filter""#),
            "callout link not resolved: {html}"
        );
    }

    #[test]
    fn pipeline_explicit_anchor_target_exists_end_to_end() {
        // The served `#setup` fragment lands on a real id: this PR's
        // explicit-anchor preservation keeps `## Setup {#setup}` as
        // `id="setup"` rather than renumbering it `heading-N`.
        let html = render_md_linked("## Setup {#setup}", &LinkMode::single_file());
        assert!(
            html.contains(r#"id="setup""#),
            "explicit anchor id missing — fragment links would dangle: {html}"
        );
    }

    #[test]
    fn render_html_rewrites_md_links() {
        let blocks = vec![Rendered::Markdown(
            "See [other](other.md) for details".to_string(),
        )];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("other.html"));
        assert!(!html.contains("other.md"));
    }

    // ── protect_math / restore_math ──

    #[test]
    fn protect_math_display_preserves_double_backslash() {
        let src = r"text $$\begin{pmatrix}0 & 1 \\ 1 & 0\end{pmatrix}$$ more";
        let (rewritten, stash) = protect_math(src);
        assert_eq!(stash.len(), 1);
        assert!(stash[0].contains(r"\\"), "stashed math lost row separator");
        assert!(!rewritten.contains('$'), "delimiters should be removed");
    }

    #[test]
    fn protect_math_inline_basic() {
        let src = "the value $x = 1$ is set";
        let (rewritten, stash) = protect_math(src);
        assert_eq!(stash, vec!["$x = 1$".to_string()]);
        assert!(!rewritten.contains('$'));
    }

    #[test]
    fn protect_math_skips_whitespace_padded_dollars() {
        // KaTeX rule: opening $ followed by whitespace is not math.
        let src = "I have $ 5 dollars";
        let (_, stash) = protect_math(src);
        assert!(stash.is_empty());
    }

    #[test]
    fn protect_math_skips_prices() {
        // Closing $ followed by digit is not math.
        let src = "costs $5 and $10";
        let (_, stash) = protect_math(src);
        assert!(stash.is_empty());
    }

    #[test]
    fn protect_math_respects_escaped_dollar() {
        let src = r"price is \$5 even";
        let (rewritten, stash) = protect_math(src);
        assert!(stash.is_empty());
        assert!(rewritten.contains(r"\$5"));
    }

    #[test]
    fn protect_math_skips_inside_fenced_code() {
        let src = "```\n$$ a \\\\ b $$\n```\nafter";
        let (rewritten, stash) = protect_math(src);
        assert!(
            stash.is_empty(),
            "math inside code fence must not be stashed"
        );
        assert!(rewritten.contains("$$ a \\\\ b $$"));
    }

    #[test]
    fn protect_math_skips_inside_inline_code() {
        let src = "use `$$x$$` for display math";
        let (_, stash) = protect_math(src);
        assert!(stash.is_empty());
    }

    #[test]
    fn protect_math_multiline_display() {
        let src = "intro\n$$\nA = \\begin{pmatrix}\n1 & 2 \\\\\n3 & 4\n\\end{pmatrix}\n$$\noutro";
        let (rewritten, stash) = protect_math(src);
        assert_eq!(stash.len(), 1);
        assert!(stash[0].contains("\\\\"));
        assert!(rewritten.contains("intro\n"));
        assert!(rewritten.contains("\noutro"));
    }

    #[test]
    fn restore_math_rewrites_display_delimiters() {
        // `$$…$$` round-trips through the placeholder back to math, but with
        // the delimiters rewritten to `\[…\]` (currency-safe client form).
        // The inner content — including the `\\` row separator — is verbatim.
        let src = r"$$a \\ b$$";
        let (rewritten, stash) = protect_math(src);
        let restored = restore_math(&rewritten, &stash);
        assert_eq!(restored, r"\[a \\ b\]");
    }

    #[test]
    fn restore_math_rewrites_inline_delimiters() {
        let src = r"see $x^2$ here";
        let (rewritten, stash) = protect_math(src);
        let restored = restore_math(&rewritten, &stash);
        assert_eq!(restored, r"see \(x^2\) here");
        assert!(!restored.contains('$'), "no bare $ may survive into HTML");
    }

    /// Inline math is single-line (KaTeX, GitHub, and this scanner). A
    /// formula wrapped onto the next line is left as literal `$…$` in
    /// HTML. `examples/notebooks/eigs.md` had `$(m, n) =` / `(n_x, n_y)$`
    /// split that way. PDF's pulldown-cmark parser still keeps one
    /// newline inside `$…$`; notebooks stay on one line so HTML and
    /// GitHub match the PDF.
    #[test]
    fn inline_math_does_not_cross_a_newline() {
        let broken = "lives at $(m, n) =\n(n_x, n_y)$ — the wave";
        let (rewritten, stash) = protect_math(broken);
        assert!(
            stash.is_empty(),
            "a newline is not an inline-math span: {stash:?}"
        );
        assert!(rewritten.contains("$(m, n) ="), "{rewritten}");

        let fixed = "lives at $(m, n) = (n_x, n_y)$ — the wave";
        let (rewritten, stash) = protect_math(fixed);
        let restored = restore_math(&rewritten, &stash);
        assert_eq!(restored, r"lives at \((m, n) = (n_x, n_y)\) — the wave");
        assert!(!restored.contains('$'));
    }

    #[test]
    fn eigs_notebook_largest_mode_formula_is_one_line() {
        let src = include_str!("../../../examples/notebooks/eigs.md");
        assert!(
            src.contains("$(m, n) = (n_x, n_y)$"),
            "keep this formula on one line; inline math cannot cross a newline"
        );
        let (_, stash) = protect_math(src);
        assert!(
            stash.iter().any(|s| s == "$(m, n) = (n_x, n_y)$"),
            "formula was not recognized as math: {stash:?}"
        );
    }

    #[test]
    fn restore_math_leaves_currency_prose_untouched() {
        // protect_math doesn't treat unpaired/price `$` as math, so it never
        // reaches the stash; the prose passes through with literal `$` and no
        // `\(`/`\[` delimiters — the browser's auto-render (which only knows
        // `\(`/`\[`) will leave it alone. This is the currency-katex bug fix.
        let src = "Safe harbor target: $260,876 for the year ($65,219 / quarter).";
        let (rewritten, stash) = protect_math(src);
        assert!(stash.is_empty(), "currency must not be stashed as math");
        let restored = restore_math(&rewritten, &stash);
        assert_eq!(restored, src);
        assert!(
            !restored.contains(r"\("),
            "no inline math delimiter injected"
        );
    }

    #[test]
    fn to_katex_delimiters_handles_both_forms() {
        assert_eq!(to_katex_delimiters("$x$"), r"\(x\)");
        assert_eq!(to_katex_delimiters("$$x$$"), r"\[x\]");
        // Degenerate empty display span.
        assert_eq!(to_katex_delimiters("$$$$"), r"\[\]");
        // Not delimited → unchanged.
        assert_eq!(to_katex_delimiters("plain"), "plain");
    }

    #[test]
    fn to_katex_delimiters_escapes_html_in_math() {
        let out = to_katex_delimiters("$a<script>alert(1)</script>$");
        assert!(!out.contains("<script>"));
        assert!(out.contains("&lt;script&gt;"));
        assert!(out.starts_with(r"\(") && out.ends_with(r"\)"));
    }

    #[test]
    fn markdown_strips_raw_script_but_keeps_plain_formatting_tags() {
        let html = markdown_to_html("<script>alert(1)</script>\n\nhello <b>x</b>");
        assert!(
            !html.contains("<script>"),
            "raw script must not survive: {html}"
        );
        // The script tag is escaped exactly once — readers see `<script>` as
        // text, not `&lt;script&gt;`.
        assert!(
            html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(!html.contains("&amp;lt;"), "double-escaped: {html}");
        // Attribute-free formatting tags are allowed through.
        assert!(html.contains("hello <b>x</b>"), "{html}");
    }

    #[test]
    fn sanitize_html_fragment_allowlist() {
        // Allowed, attribute-free tags pass verbatim (case-insensitive).
        assert_eq!(
            sanitize_html_fragment("<details><summary>More</summary>hidden</details>"),
            "<details><summary>More</summary>hidden</details>"
        );
        assert_eq!(
            sanitize_html_fragment("a<br>b<BR/>c<br />d"),
            "a<br>b<BR/>c<br />d"
        );
        assert_eq!(sanitize_html_fragment("x<sub>2</sub>"), "x<sub>2</sub>");
        // Any attribute turns the tag into text.
        assert_eq!(
            sanitize_html_fragment("<b onclick=\"x()\">y</b>"),
            "&lt;b onclick=&quot;x()&quot;&gt;y</b>"
        );
        assert_eq!(
            sanitize_html_fragment("<details open>"),
            "&lt;details open&gt;"
        );
        // Tags off the list are text, even without attributes.
        assert_eq!(
            sanitize_html_fragment("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
        assert_eq!(sanitize_html_fragment("<iframe>"), "&lt;iframe&gt;");
        assert_eq!(sanitize_html_fragment("<img src=x>"), "&lt;img src=x&gt;");
        // Comments vanish; stray brackets and text are escaped.
        assert_eq!(sanitize_html_fragment("a <!-- note --> b"), "a  b");
        assert_eq!(sanitize_html_fragment("<!-- unterminated"), "");
        assert_eq!(
            sanitize_html_fragment("1 < 2 & 3 > 2"),
            "1 &lt; 2 &amp; 3 &gt; 2"
        );
    }

    #[test]
    fn markdown_drops_html_comments() {
        let html = markdown_to_html(
            "before <!-- an author note --> after\n\n<!-- block comment -->\n\ntail",
        );
        assert!(!html.contains("author note"), "{html}");
        assert!(!html.contains("block comment"), "{html}");
        assert!(html.contains("before") && html.contains("after") && html.contains("tail"));
    }

    #[test]
    fn markdown_strips_javascript_urls() {
        let html = markdown_to_html("[click](javascript:alert(1))");
        assert!(!html.to_lowercase().contains("javascript:"));
        assert!(html.contains("href=\"#\"") || html.contains("href='#'"));
    }

    #[test]
    fn markdown_keeps_data_image_src_but_not_data_links() {
        let html = markdown_to_html("![t](data:image/gif;base64,R0lGODlhAQABAAAAACw=)");
        assert!(
            html.contains("src=\"data:image/gif;base64,R0lGODlhAQABAAAAACw=\""),
            "{html}"
        );
        let html = markdown_to_html("![t](data:text/html,<script>1</script>)");
        assert!(html.contains("src=\"\""), "{html}");
        let html = markdown_to_html("[t](data:image/svg+xml,x)");
        assert!(html.contains("href=\"#\""), "{html}");
    }

    #[test]
    fn is_dangerous_url_detects_schemes() {
        assert!(is_dangerous_url("javascript:alert(1)"));
        assert!(is_dangerous_url("DATA:text/html,x"));
        assert!(is_dangerous_url("vbscript:msgbox"));
        assert!(is_dangerous_url("data:image/png;base64,x"));
        // Browsers strip tabs/newlines before parsing the scheme.
        assert!(is_dangerous_url("java\tscript:alert(1)"));
        assert!(is_dangerous_url(" java\nscript:alert(1)"));
        assert!(!is_dangerous_url("https://example.com"));
        assert!(!is_dangerous_url("/relative/path"));
        assert!(!is_dangerous_url("notes.md#javascript:x"));
    }

    #[test]
    fn add_nonce_to_scripts_stamps_renderer_fragments_and_keeps_utf8() {
        let frag = "<div id=\"p\">→ ∇·E — π</div>\n<script>Plotly.newPlot('p', []);</script>\n<script type=\"text/plain\">x</script>";
        let out = add_nonce_to_scripts(frag, Some("abc123"));
        assert!(out.contains("<script nonce=\"abc123\">Plotly"), "{out}");
        assert!(
            out.contains("<script nonce=\"abc123\" type=\"text/plain\">"),
            "{out}"
        );
        assert!(out.contains("→ ∇·E — π"), "utf-8 mangled: {out}");
        // No nonce → byte-identical.
        assert_eq!(add_nonce_to_scripts(frag, None), frag);
        // Existing nonce is left alone; look-alike tags are not touched.
        let keep = "<script nonce=\"zzz\">1</script><scripts>";
        assert_eq!(add_nonce_to_scripts(keep, Some("abc")), keep);
        // Only alphanumeric nonces are accepted.
        assert_eq!(nonce_attr(Some("a\"b")), "");
        assert_eq!(nonce_attr(Some("")), "");
    }

    #[test]
    fn render_html_uses_no_inline_event_handlers() {
        let html = render_html(
            "T",
            &[Rendered::Markdown("# H\n\nx".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            !html.contains("onload="),
            "inline onload survives CSP-incompatible: {html:.400}"
        );
        assert!(
            !html.contains("onclick="),
            "inline onclick survives: {html:.400}"
        );
        assert!(
            html.contains("DOMContentLoaded"),
            "KaTeX init script missing"
        );
        assert!(
            html.contains("button.nav-toggle"),
            "sidebar toggle wiring missing"
        );
        // Static output carries no nonce attributes.
        assert!(!html.contains("nonce="), "{html:.400}");
    }

    #[test]
    fn render_html_nonced_stamps_every_renderer_script() {
        let html = render_html_nonced(
            "T",
            &[Rendered::Markdown("# H\n\nx".to_string())],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
            Some("deadbeef"),
        );
        let tags: Vec<&str> = html
            .match_indices("<script")
            .map(|(i, _)| {
                let end = html[i..].find('>').unwrap();
                &html[i..i + end + 1]
            })
            .collect();
        assert!(tags.len() >= 4, "expected head scripts: {tags:?}");
        for t in &tags {
            assert!(
                t.contains("nonce=\"deadbeef\""),
                "unnonced renderer script: {t}"
            );
        }
    }

    #[test]
    fn render_html_preserves_matrix_row_separator() {
        let blocks = vec![Rendered::Markdown(
            r"$$\begin{pmatrix}0 & 1 \\ 1 & 0\end{pmatrix}$$".to_string(),
        )];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // The `\\` must reach the rendered HTML so KaTeX can split rows.
        assert!(
            html.contains(r"\\"),
            "matrix row separator lost; KaTeX will collapse rows"
        );
    }

    #[test]
    fn render_html_callout_preserves_math_backslashes() {
        let blocks = vec![Rendered::Callout {
            kind: CalloutKind::Note,
            title: None,
            content: r"see $$a \\ b$$".to_string(),
        }];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains(r"\\"));
    }

    #[test]
    fn protect_math_unclosed_display_left_alone() {
        let src = "open $$ but no close";
        let (rewritten, stash) = protect_math(src);
        assert!(stash.is_empty());
        assert_eq!(rewritten, src);
    }

    #[test]
    fn protect_math_aligned_environment_preserves_each_row() {
        let src = r"$$\begin{aligned} a &= 1 \\ b &= 2 \\ c &= 3 \end{aligned}$$";
        let (_, stash) = protect_math(src);
        assert_eq!(stash.len(), 1);
        assert_eq!(
            stash[0].matches(r"\\").count(),
            2,
            "expected 2 row separators in aligned environment, got {:?}",
            stash[0]
        );
    }

    #[test]
    fn protect_math_inline_smallmatrix_preserves_separator() {
        let src = r"see $\begin{smallmatrix}a \\ b\end{smallmatrix}$ inline";
        let (_, stash) = protect_math(src);
        assert_eq!(stash.len(), 1);
        assert!(
            stash[0].contains(r"\\"),
            "inline smallmatrix lost row separator: {:?}",
            stash[0]
        );
    }

    #[test]
    fn protect_math_cases_preserves_each_branch() {
        let src = r"$$f(x) = \begin{cases} 0 & x<0 \\ 1 & x \ge 0 \end{cases}$$";
        let (_, stash) = protect_math(src);
        assert_eq!(stash.len(), 1);
        assert_eq!(
            stash[0].matches(r"\\").count(),
            1,
            "cases environment lost branch separator: {:?}",
            stash[0]
        );
    }

    #[test]
    fn protect_math_empty_display_span() {
        // `$$$$` is a degenerate empty display span. Whatever protect_math
        // does with it, the round-trip must not panic and restore_math must
        // reconstruct the input verbatim.
        let src = "before $$$$ after";
        let (rewritten, stash) = protect_math(src);
        let restored = restore_math(&rewritten, &stash);
        assert_eq!(restored, r"before \[\] after");
    }

    // ── single-tilde strikethrough demotion (audit S1/S2) ──

    #[test]
    fn single_tilde_stays_literal() {
        for (src, tilde_text) in [
            ("id ~foo~ and ~bar~ keys", "id ~foo~ and ~bar~ keys"),
            ("swap ~this~ out", "swap ~this~ out"),
            ("func(~x~)", "func(~x~)"),
        ] {
            let html = markdown_to_html(src);
            assert!(
                !html.contains("<del>"),
                "struck through: {src:?} → {html:?}"
            );
            assert!(html.contains(tilde_text), "tildes lost: {src:?} → {html:?}");
        }
    }

    #[test]
    fn double_tilde_still_strikethrough() {
        let html = markdown_to_html("this is ~~struck~~ text");
        assert!(html.contains("<del>struck</del>"), "{html:?}");
    }

    #[test]
    fn double_tilde_nested_single_stays_literal() {
        let html = markdown_to_html("~~outer ~inner~ outer~~");
        assert!(html.contains("<del>outer ~inner~ outer</del>"), "{html:?}");
    }

    #[test]
    fn benign_tildes_unaffected() {
        for src in [
            "takes ~5 minutes to ~10 minutes",
            "~/dotfiles and ~/bin",
            "pH ~7",
            "20~30 range",
            "intraword a~b here",
        ] {
            let html = markdown_to_html(src);
            assert!(
                !html.contains("<del>"),
                "struck through: {src:?} → {html:?}"
            );
        }
    }

    #[test]
    fn tilde_wrapped_math_not_struck() {
        // Audit S2: the stashed math placeholder is flanking-eligible, so
        // single tildes used to pair around it.
        let html = markdown_to_html("wrap ~$x$~ here");
        assert!(!html.contains("<del>"), "{html:?}");
        assert!(html.contains(r"~\(x\)~"), "{html:?}");

        let html = markdown_to_html(r"a ~$\alpha$~ b");
        assert!(!html.contains("<del>"), "{html:?}");
        assert!(html.contains(r"~\(\alpha\)~"), "{html:?}");

        let html = markdown_to_html("cost ~$5~$10 span");
        assert!(!html.contains("<del>"), "{html:?}");
        assert!(html.contains("cost ~$5~$10 span"), "{html:?}");
    }

    // ── table cells vs inline math (audit D2) ──

    #[test]
    fn table_row_bare_price_does_not_swallow_cell_boundary() {
        let src = "| a | b |\n|---|---|\n| $5 | $x$ |";
        let html = markdown_to_html(src);
        assert!(html.contains("<td>$5</td>"), "{html:?}");
        assert!(html.contains(r"<td>\(x\)</td>"), "{html:?}");
    }

    #[test]
    fn table_row_math_then_price_still_works() {
        let src = "| a | b |\n|---|---|\n| $y=2$ | cost $9 |";
        let html = markdown_to_html(src);
        assert!(html.contains(r"<td>\(y=2\)</td>"), "{html:?}");
        assert!(html.contains("<td>cost $9</td>"), "{html:?}");
    }

    #[test]
    fn prose_math_with_pipe_still_protected() {
        // Only table rows terminate the scan at `|`; prose keeps `$P(A|B)$`.
        let (_, stash) = protect_math("prob $P(A|B)$ here");
        assert_eq!(stash, vec!["$P(A|B)$".to_string()]);
    }

    // ── Cross-notebook navigation (Option B) ──

    #[test]
    fn render_html_no_nav_for_single_file() {
        let blocks = vec![Rendered::Markdown("# Alpha\n\n## Beta\n".to_string())];
        let html = render_html(
            "Test",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        // Same chrome as a collection page — there is just nothing to page to.
        assert!(html.contains("class=\"topbar\""));
        assert!(html.contains("<nav class=\"sidebar\">"));
        assert!(html.contains("class=\"nav-title\""));
        // No cross-notebook affordances when the notebook stands alone.
        assert!(!html.contains("class=\"page-nav\""));
        assert!(!html.contains("class=\"prev\""));
        assert!(!html.contains("class=\"next\""));
        assert!(!html.contains("href=\"index.html\""));
        // A lone file is not a collection: no file browser element.
        // (The stylesheet still names `body.has-files` so a directory page
        // can opt in; the class itself must not be on this body.)
        assert!(!html.contains("<nav class=\"file-browser\""));
        assert!(!html.contains("has-files\""));
    }

    #[test]
    fn no_page_emits_the_removed_topbar_layout_class() {
        // The class is gone, but a rule keyed off it survived in
        // server/page.rs and left the source/edit toolbar sitting on top of
        // the "Next" link. Nothing may reference it again.
        let blocks = vec![Rendered::Markdown("# Alpha\n".to_string())];
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: None,
            next: None,
            files: None,
            ..Default::default()
        };
        for n in [None, Some(&nav)] {
            let html = render_html(
                "T",
                &blocks,
                &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
                "plots",
                test_theme(),
                n,
                &LinkMode::single_file(),
            );
            assert!(
                !html.contains("topbar-layout"),
                "stale layout class emitted"
            );
        }
    }

    #[test]
    fn single_file_index_label_and_hidden_toc() {
        let blocks = vec![Rendered::Markdown("# Alpha\n\n## Beta\n".to_string())];
        let nav = NotebookNav {
            index_href: Some("/notebooks/".to_string()),
            index_label: Some("Note <b>".to_string()),
            hide_toc: true,
            ..Default::default()
        };
        let html = render_html(
            "Alpha",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("<a class=\"index\" href=\"/notebooks/\">Note &lt;b&gt;</a>"));
        assert!(html.contains(
            "<a class=\"index\" href=\"/notebooks/\"><span class=\"title\">Note &lt;b&gt;</span></a>"
        ));
        assert!(!html.contains("<nav class=\"sidebar\""));
        assert!(!html.contains("<button class=\"nav-toggle\""));
        assert!(html.contains("class=\"no-toc\""));
        assert!(html.contains("id=\"alpha\""));
    }

    #[test]
    fn render_html_topbar_breadcrumb_when_nav_provided() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: None,
            next: None,
            files: None,
            ..Default::default()
        };
        let blocks = vec![Rendered::Markdown("# Filter Analysis\n".to_string())];
        let html = render_html(
            "Filter Analysis",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        // Topbar present with breadcrumb.
        assert!(html.contains("class=\"topbar\""));
        assert!(html.contains("href=\"index.html\""));
        assert!(html.contains("class=\"sep\""));
        assert!(html.contains("class=\"current\""));
        assert!(html.contains("Filter Analysis"));
        // The assertions above all held under the old mutually-exclusive
        // layout too; these are what make the test fail on a revert.
        assert!(html.contains("<nav class=\"sidebar\">"), "sidebar dropped");
        assert!(!html.contains("topbar-layout"), "stale layout class");
    }

    #[test]
    fn notebook_without_headings_gets_no_empty_sidebar() {
        // Emitting the sidebar unconditionally cost 220px of chrome holding
        // nothing but the title. `no-toc` gives that width back to content.
        let blocks = vec![Rendered::Markdown("just prose, no headings.\n".to_string())];
        let html = render_html(
            "Solo",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            !html.contains("<nav class=\"sidebar\">"),
            "empty sidebar emitted"
        );
        assert!(html.contains("<body class=\"no-toc\">"));
        // The topbar is still there — chrome stays consistent.
        assert!(html.contains("class=\"topbar\""));
    }

    #[test]
    fn layout_css_centres_and_protects_the_index_link() {
        // Structural pins for measured layout fixes (headless-Chrome
        // verified): `margin-right: auto` under `flex: 1` centres nothing —
        // the freed space lands entirely on the auto margin and the column
        // stays pinned against the sidebar; the Index link shrank to a 5px
        // sliver on narrow screens; sidebar math needs explicit clipping.
        let blocks = vec![Rendered::Markdown("# A\n".to_string())];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains("margin-left: max(220px, calc(50% - 480px))"),
            "main lost its centring rule"
        );
        assert!(
            html.contains("margin-left: max(0px, calc(50% - 480px))"),
            "no-toc main lost its centring rule"
        );
        assert!(
            !html.contains("margin-right: auto"),
            "the inert auto-margin rule is back"
        );
        assert!(
            html.contains(".topbar a.index"),
            "Index link flex guard missing"
        );
        assert!(
            html.contains("body:not(.no-toc) .topbar"),
            "no-toc pages must not reserve hamburger space"
        );
        assert!(
            html.contains("overflow-x: hidden"),
            "sidebar clipping rule missing"
        );
    }

    #[test]
    fn heading_anchors_clear_the_fixed_topbar() {
        // Without scroll-margin-top a sidebar link scrolls its heading to
        // y=0, behind the fixed topbar — the heading you clicked is the one
        // thing you cannot see.
        let blocks = vec![Rendered::Markdown("# Alpha\n".to_string())];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains("scroll-margin-top"),
            "heading anchors would land under the topbar"
        );
    }

    #[test]
    fn collection_pages_keep_the_in_page_toc() {
        // The two navs answer different questions and must coexist. A
        // directory render used to drop the sidebar entirely, so a long
        // lesson lost its table of contents — while still emitting the
        // heading anchors and shipping the sidebar CSS, both unreachable.
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: Some(("Lesson 08".to_string(), "08.html".to_string())),
            next: Some(("Lesson 10".to_string(), "10.html".to_string())),
            files: None,
            ..Default::default()
        };
        let blocks = vec![Rendered::Markdown(
            "# Alpha\n\n## Beta\n\n## Gamma\n".to_string(),
        )];
        let html = render_html(
            "Lesson 09",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        // Between-notebook nav.
        assert!(html.contains("class=\"topbar\""));
        assert!(html.contains("href=\"08.html\""), "prev link missing");
        assert!(html.contains("href=\"10.html\""), "next link missing");
        // Within-notebook nav, on the same page.
        assert!(html.contains("<nav class=\"sidebar\">"), "sidebar dropped");
        assert!(
            html.contains("href=\"#alpha\""),
            "heading anchors emitted but nothing links to them"
        );
        assert!(html.contains("id=\"alpha\""));
    }

    #[test]
    fn render_html_topbar_escapes_current_title() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: None,
            next: None,
            files: None,
            ..Default::default()
        };
        let html = render_html(
            "A <script> & \"x\"",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("A &lt;script&gt; &amp; &quot;x&quot;"));
    }

    #[test]
    fn render_html_footer_nav_middle_page() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: Some(("Intro".to_string(), "intro.html".to_string())),
            next: Some(("Analysis".to_string(), "analysis.html".to_string())),
            files: None,
            ..Default::default()
        };
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"page-nav\""));
        assert!(html.contains("class=\"prev\""));
        assert!(html.contains("href=\"intro.html\""));
        assert!(html.contains("Intro"));
        assert!(html.contains("class=\"index\""));
        assert!(html.contains("class=\"next\""));
        assert!(html.contains("href=\"analysis.html\""));
        assert!(html.contains("Analysis"));
    }

    #[test]
    fn render_html_footer_nav_first_page_no_prev() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: None,
            next: Some(("Next One".to_string(), "next.html".to_string())),
            files: None,
            ..Default::default()
        };
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"page-nav\""));
        assert!(!html.contains("class=\"prev\""));
        assert!(html.contains("class=\"next\""));
    }

    #[test]
    fn render_html_footer_nav_last_page_no_next() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: Some(("Earlier".to_string(), "earlier.html".to_string())),
            next: None,
            files: None,
            ..Default::default()
        };
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"prev\""));
        assert!(!html.contains("class=\"next\""));
    }

    #[test]
    fn render_html_footer_nav_escapes_titles() {
        let nav = NotebookNav {
            index_href: Some("index.html".to_string()),
            prev: Some(("A & <b>".to_string(), "p.html".to_string())),
            next: None,
            files: None,
            ..Default::default()
        };
        let html = render_html(
            "Test",
            &[],
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            Some(&nav),
            &LinkMode::single_file(),
        );
        assert!(html.contains("A &amp; &lt;b&gt;"));
        assert!(!html.contains("<b>"));
    }

    // ── Mermaid blocks ──

    fn mermaid_plot_dir(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "rustlab_render_html_mermaid_{}_{}",
            std::process::id(),
            tag,
        ));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn render_html_mermaid_inline_svg() {
        let dir = mermaid_plot_dir("inline");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("<figure class=\"mermaid\">"));
        assert!(html.contains("<svg"), "expected inline <svg> tag");
        assert!(!html.contains("<?xml"), "XML decl should be stripped");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn render_html_mermaid_follows_a_dark_theme() {
        let dir = mermaid_plot_dir("mocha");
        let mocha = rustlab_plot::theme::Theme::Mocha.colors();
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A[text] --> B[tokens] --> C[ids]\n".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            mocha,
            None,
            &LinkMode::single_file(),
        );
        let start = html.find("<figure class=\"mermaid\">").unwrap();
        let end = start + html[start..].find("</figure>").unwrap();
        let fig = html[start..end].to_ascii_lowercase();
        assert!(!fig.contains("#ffffff"), "white left in the mocha diagram");
        assert!(fig.contains(&format!("fill=\"{}\"", mocha.bg_secondary)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_html_mermaid_no_cdn_script() {
        // Regression: must never re-introduce a CDN dependency for Mermaid.
        let dir = mermaid_plot_dir("nocdn");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(!html.contains("cdn.jsdelivr.net/npm/mermaid"));
        assert!(!html.contains("mermaid.initialize("));
        // Gantt-friendly container: fit the column on desktop; keep
        // intrinsic width (horizontal scroll) on narrow viewports.
        assert!(html.contains("figure.mermaid"));
        assert!(html.contains("overflow-x: auto"));
        assert!(
            html.contains("figure.mermaid > svg") && html.contains("max-width: 100%"),
            "desktop mermaid SVG should scale to the content column"
        );
        assert!(
            html.contains("@media (max-width: 799px)") && html.contains("max-width: none"),
            "narrow viewports must keep intrinsic SVG width for scroll"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn render_html_mermaid_caption_emitted() {
        let dir = mermaid_plot_dir("caption");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: false,
            details: None,
            caption: Some("Signal flow".to_string()),
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("<figcaption>Signal flow</figcaption>"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn render_html_mermaid_details_wrap() {
        let dir = mermaid_plot_dir("details");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: false,
            details: Some("Architecture".to_string()),
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("<details class=\"code-details\">"));
        assert!(html.contains("<summary>Architecture</summary>"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn render_html_mermaid_hidden_omits() {
        let dir = mermaid_plot_dir("hidden");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: true,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(!html.contains("<figure class=\"mermaid\">"));
        assert!(!html.contains("<svg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "mermaid")]
    #[test]
    fn render_html_multiple_mermaid_blocks() {
        let dir = mermaid_plot_dir("multi");
        let blocks = vec![
            Rendered::Mermaid {
                source: "flowchart LR\n  A --> B\n".to_string(),
                hidden: false,
                details: None,
                caption: None,
            },
            Rendered::Mermaid {
                source: "flowchart TD\n  X --> Y\n".to_string(),
                hidden: false,
                details: None,
                caption: None,
            },
        ];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let figs = html.matches("<figure class=\"mermaid\">").count();
        assert_eq!(figs, 2, "expected two mermaid figures, got {figs}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(not(feature = "mermaid"))]
    #[test]
    fn render_html_mermaid_feature_disabled_falls_back_to_source() {
        let dir = mermaid_plot_dir("disabled");
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\n  A --> B\n".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let html = render_html(
            "T",
            &blocks,
            &dir,
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(html.contains("class=\"mermaid-source\""));
        assert!(html.contains("flowchart LR"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plot_container_height_scales_with_rows() {
        assert_eq!(plot_container_height(0), 450);
        assert_eq!(plot_container_height(1), 450);
        assert_eq!(plot_container_height(2), 800);
        assert_eq!(plot_container_height(3), 1150);
        assert_eq!(plot_container_height(4), 1500);
    }

    // ── GFM-superset markdown features (Phase B) ──
    //
    // These pin the parser flag set in `notebook_md_options()` so anyone
    // who turns one off accidentally fails the test. They exercise the
    // canonical GFM features GitHub and Obsidian both render natively.

    fn render_md(src: &str) -> String {
        let blocks = vec![Rendered::Markdown(src.to_string())];
        render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        )
    }

    #[test]
    fn render_html_footnote_reference_and_definition() {
        let html = render_md("Cite[^src].\n\n[^src]: Smith 2024.");
        assert!(
            html.contains(r##"href="#src""##) || html.contains(r##"href="#fn-src""##),
            "footnote reference link missing: {html}"
        );
        assert!(
            html.contains("Smith 2024"),
            "footnote definition body missing: {html}"
        );
    }

    #[test]
    fn render_html_task_list_unchecked() {
        let html = render_md("- [ ] todo");
        assert!(
            html.contains("type=\"checkbox\""),
            "task-list checkbox missing: {html}"
        );
        assert!(
            !html.contains("checked=\"\""),
            "unchecked box should not be checked: {html}"
        );
    }

    #[test]
    fn render_html_task_list_checked() {
        let html = render_md("- [x] done");
        assert!(
            html.contains("type=\"checkbox\""),
            "checkbox missing: {html}"
        );
        assert!(html.contains("checked"), "checked attr missing: {html}");
    }

    #[test]
    fn render_html_heading_explicit_id() {
        // `{#custom}` after a heading produces `id="custom"` rather than
        // the auto-slug. Note: `inject_heading_ids` rewrites the id, so
        // we just assert the explicit slug shows up somewhere usable.
        let html = render_md("# Filter Analysis {#filters}");
        assert!(
            html.contains("Filter Analysis"),
            "heading text missing: {html}"
        );
        assert!(
            html.contains(r#"id="filters""#),
            "explicit heading id missing: {html}"
        );
    }

    // ── Callout rendering for GFM-native kinds + custom title ──

    fn render_callout(kind: CalloutKind, title: Option<&str>, content: &str) -> String {
        let blocks = vec![Rendered::Callout {
            kind,
            title: title.map(String::from),
            content: content.to_string(),
        }];
        render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        )
    }

    #[test]
    fn render_html_callout_important_kind() {
        let html = render_callout(CalloutKind::Important, None, "key fact");
        assert!(html.contains("callout-important"));
        assert!(html.contains(">Important<"));
    }

    #[test]
    fn render_html_callout_caution_kind() {
        let html = render_callout(CalloutKind::Caution, None, "danger");
        assert!(html.contains("callout-caution"));
        assert!(html.contains(">Caution<"));
    }

    #[test]
    fn render_html_callout_custom_title_overrides_label() {
        let html = render_callout(CalloutKind::Tip, Some("Heads up"), "body");
        assert!(html.contains(">Heads up<"));
        assert!(!html.contains(">Tip<"));
    }

    // ── Wikilink / embed transform (Phase C) ──

    #[test]
    fn wikilink_simple() {
        assert_eq!(transform_wikilinks("see [[Foo]]."), "see [Foo](Foo.md).");
    }

    #[test]
    fn wikilink_with_alias() {
        assert_eq!(
            transform_wikilinks("see [[Foo|the bar]]."),
            "see [the bar](Foo.md)."
        );
    }

    #[test]
    fn wikilink_with_anchor() {
        assert_eq!(
            transform_wikilinks("see [[Foo#Section Two]]."),
            "see [Foo § Section Two](Foo.md#section-two)."
        );
    }

    #[test]
    fn wikilink_alias_and_anchor() {
        assert_eq!(
            transform_wikilinks("see [[Foo#Section|the bit]]."),
            "see [the bit](Foo.md#section)."
        );
    }

    #[test]
    fn wikilink_keeps_existing_extension() {
        // `[[diagram.svg]]` already has an extension — don't append `.md`.
        assert_eq!(
            transform_wikilinks("see [[diagram.svg]]"),
            "see [diagram.svg](diagram.svg)"
        );
    }

    #[test]
    fn embed_simple() {
        assert_eq!(transform_wikilinks("![[image.png]]"), "![](image.png)");
    }

    #[test]
    fn embed_with_alt() {
        assert_eq!(
            transform_wikilinks("![[image.png|alt text]]"),
            "![alt text](image.png)"
        );
    }

    #[test]
    fn wikilink_inside_inline_code_left_alone() {
        assert_eq!(
            transform_wikilinks("write `[[Foo]]` for a wikilink"),
            "write `[[Foo]]` for a wikilink"
        );
    }

    #[test]
    fn wikilink_inside_fenced_code_left_alone() {
        let src = "```\n[[Foo]]\n```\nThen [[Bar]].";
        let out = transform_wikilinks(src);
        assert!(out.contains("```\n[[Foo]]\n```"));
        assert!(out.contains("[Bar](Bar.md)"));
    }

    #[test]
    fn wikilink_unmatched_close_left_alone() {
        // No closing `]]` on the line — pass through unchanged.
        assert_eq!(
            transform_wikilinks("see [[Foo and stop"),
            "see [[Foo and stop"
        );
    }

    #[test]
    fn wikilink_html_pipeline_resolves_to_html() {
        // Source `[[Foo]]` round-trips through the HTML pipeline as a link
        // to `Foo.html` (the existing `rewrite_md_links` makes the swap).
        let blocks = vec![Rendered::Markdown("see [[Foo]] for details.".to_string())];
        let html = render_html(
            "T",
            &blocks,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        assert!(
            html.contains(r#"href="Foo.html""#),
            "expected .html href: {html}"
        );
        assert!(html.contains(">Foo</a>"));
    }

    #[test]
    fn wikilink_preserves_utf8_around_transform() {
        // Em-dash, super/subscript digits, and other multi-byte UTF-8 must
        // survive the byte-level scan untouched. Regression for an early
        // byte-as-char emit that produced mojibake on em-dashes.
        let src = "intro — see [[Foo]] for 10⁵ samples ≈ ε.";
        let out = transform_wikilinks(src);
        assert_eq!(out, "intro — see [Foo](Foo.md) for 10⁵ samples ≈ ε.");
    }

    #[test]
    fn wikilink_anchor_uses_heading_slug() {
        // Same slug `slugify_heading` gives the heading, including a
        // doubled dash where punctuation was dropped and a kept `_`.
        assert_eq!(
            transform_wikilinks("[[Note#Structure & Selection]]"),
            "[Note § Structure & Selection](Note.md#structure--selection)"
        );
        assert_eq!(
            transform_wikilinks("[[Note#under_score]]"),
            "[Note § under_score](Note.md#under_score)"
        );
        assert_eq!(
            transform_wikilinks("[[#A captured trace]]"),
            "[A captured trace](#a-captured-trace)"
        );
    }

    #[test]
    fn notebook_md_options_includes_gfm_superset() {
        let opts = notebook_md_options();
        assert!(opts.contains(Options::ENABLE_TABLES));
        assert!(opts.contains(Options::ENABLE_STRIKETHROUGH));
        assert!(opts.contains(Options::ENABLE_FOOTNOTES));
        assert!(opts.contains(Options::ENABLE_TASKLISTS));
        assert!(opts.contains(Options::ENABLE_HEADING_ATTRIBUTES));
    }

    /// HTML solution disclosures stay balanced and must not emit an empty
    /// `<details>` between consecutive exercises (the markdown bug's twin).
    #[test]
    fn html_solutions_balance_details_without_empty_pair() {
        let src = r#"<!-- exercise -->
Q1

<!-- solution -->
A1

<!-- exercise -->
Q2

<!-- solution -->
A2

## After
"#;
        let blocks = crate::parse::parse_notebook(src);
        let rendered = crate::execute::execute_notebook(&blocks);
        let html = render_html(
            "T",
            &rendered,
            &std::path::PathBuf::from("/tmp/rustlab_test_plots"),
            "plots",
            test_theme(),
            None,
            &LinkMode::single_file(),
        );
        let opens = html.matches("<details class=\"solution\">").count();
        let closes = html.matches("</details>").count();
        // Other disclosures (source folds) may add closes; require at least
        // as many closes as solution opens, and exactly two solution opens.
        assert_eq!(opens, 2, "expected two solution disclosures: {html}");
        assert!(
            closes >= opens,
            "HTML lost solution </details>: opens={opens} closes={closes}\n{html}"
        );
        assert!(
            !html.contains(
                "<details class=\"solution\">\n<summary>Show solution</summary>\n</details>"
            ),
            "empty solution <details> pair between exercises: {html}"
        );
        assert!(html.contains("## After") || html.contains("<h2"), "{html}");
    }
}
