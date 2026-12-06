//! GitHub-friendly Markdown emitter.
//!
//! Walks executed notebook blocks and produces a single `.md` document with
//! each captured plot written as an SVG file on disk and referenced inline
//! with `![plot N](relative/path.svg)`. GitHub's web UI renders the result
//! directly: prose as markdown, code as fenced blocks, plots as inline SVG.
//!
//! The emitter never touches Plotly or HTML — for the interactive form, use
//! the HTML output format instead.

use crate::execute::Rendered;
use crate::parse::CalloutKind;
use crate::render::transform_wikilinks;
use rustlab_plot::theme::ThemeColors;
use std::path::{Component, Path, PathBuf};

/// Cross-notebook link emission style for the markdown renderer.
///
/// `Standard` is the default: source `[[Foo]]` becomes `[Foo](Foo.md)` so
/// GitHub renders the link correctly (it treats `[[...]]` as literal
/// text).
///
/// `Wiki` is the Obsidian-vault variant: source wikilinks pass through
/// untouched **and** any standard `[Text](Foo.md)` link is converted to
/// `[[Foo|Text]]` so Obsidian's graph view, backlinks panel, and
/// tab-completion treat the rendered notebooks as first-class vault
/// notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStyle {
    Standard,
    Wiki,
}

/// Render executed notebook blocks into a Markdown document string.
///
/// Plot images are written to `plot_dir` as SVG files and referenced from
/// the rendered `.md` using `plot_href_prefix`, which is the relative path
/// from the markdown file's directory to the plot directory. Splitting the
/// two lets callers nest plots under a single `plots/<stem>/` umbrella
/// (or any other layout) without coupling the on-disk path to the
/// markdown reference.
///
/// The `title` argument is not emitted as a heading: Markdown documents
/// conventionally express their title as the first `#` line, which the
/// source notebook already provides. The `title` is kept in the signature
/// for API parity with the other emitters and is available for future
/// needs (e.g. writing into a frontmatter block).
///
/// When `iframe_href` is `Some`, an HTML `<iframe>` pointing at that path
/// is appended at the end of the document — used by the Obsidian-vault
/// variant so an Obsidian Reading view shows the interactive Plotly
/// version inline. GitHub strips iframes, leaving the static SVG plots.
///
/// `link_style` selects how cross-notebook links emit (see [`LinkStyle`]).
pub fn render_markdown(
    title: &str,
    blocks: &[Rendered],
    plot_dir: &Path,
    plot_href_prefix: &str,
    theme: &ThemeColors,
    iframe_href: Option<&str>,
    link_style: LinkStyle,
    emit_header: bool,
    current_rel_dir: &str,
) -> String {
    render_markdown_rebased(
        title,
        blocks,
        plot_dir,
        plot_href_prefix,
        theme,
        iframe_href,
        link_style,
        emit_header,
        current_rel_dir,
        None,
    )
}

/// Where a standard-markdown render should retarget a link that points
/// outside the notebook collection.
///
/// Source notebooks live under `examples/notebooks/`, so a link to the
/// repo's `docs/` is `../../docs/...`. The gallery copy is one directory
/// higher, and the same bytes would point at `gallery/docs/` which does
/// not exist. [`rebase_external_links`] rewrites only those outside
/// targets, relative to `output_dir`. Links inside the collection stay
/// as the author wrote them (the output tree mirrors the source tree).
pub(crate) struct LinkRebase {
    pub source_dir: PathBuf,
    pub collection_root: PathBuf,
    pub output_dir: PathBuf,
}

impl LinkRebase {
    /// `source_md` and `out_md` are the notebook file and the rendered
    /// file. `current_rel_dir` is the collection-relative directory of
    /// the source (`""` for a file at the collection root, `"ch1"` for
    /// `ch1/notes.md`). Returns `None` when the render is in place.
    pub(crate) fn from_paths(
        source_md: &Path,
        out_md: &Path,
        current_rel_dir: &str,
    ) -> Option<Self> {
        let source_dir = source_md.parent()?.to_path_buf();
        if source_dir.as_os_str().is_empty() {
            return None;
        }
        let mut collection_root = source_dir.clone();
        for seg in current_rel_dir.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." || !collection_root.pop() {
                return None;
            }
        }
        let output_dir = out_md.parent()?.to_path_buf();
        if output_dir.as_os_str().is_empty() {
            return None;
        }
        if crate::paths_equal(&source_dir, &output_dir) {
            return None;
        }
        Some(Self {
            source_dir,
            collection_root,
            output_dir,
        })
    }
}

pub(crate) fn render_markdown_rebased(
    _title: &str,
    blocks: &[Rendered],
    plot_dir: &Path,
    plot_href_prefix: &str,
    theme: &ThemeColors,
    iframe_href: Option<&str>,
    link_style: LinkStyle,
    emit_header: bool,
    current_rel_dir: &str,
    rebase: Option<&LinkRebase>,
) -> String {
    let mut body = String::new();
    let mut plot_idx = 0usize;
    // 1-based rustlab code cells only. Mermaid and widgets do not count.
    // The `<!-- rustlab:error cell=N -->` marker uses this index.
    let mut code_cell = 0usize;

    // Ensure plot directory exists.
    let _ = std::fs::create_dir_all(plot_dir);
    let href_prefix = plot_href_prefix.trim_end_matches('/').to_string();
    // Mirror HTML: track an open solution `<details>` so we emit the
    // matching `</details>` on the next exercise, a later solution, or EOF.
    let mut in_solution = false;

    if emit_header {
        body.push_str(crate::GENERATED_HEADER);
        body.push_str("\n\n");
    }

    for block in blocks {
        if matches!(block, Rendered::ExerciseStart { .. }) && in_solution {
            body.push_str("</details>\n\n");
            in_solution = false;
        }
        if matches!(block, Rendered::SolutionStart) && in_solution {
            body.push_str("</details>\n\n");
            in_solution = false;
        }

        match block {
            Rendered::Markdown(md) => {
                let md_owned;
                let md: &str = if crate::comments::mode().markdown_keep {
                    match crate::comments::mode().markdown_style {
                        crate::comments::MarkdownCommentStyle::Keep => md,
                        crate::comments::MarkdownCommentStyle::Footnotes
                        | crate::comments::MarkdownCommentStyle::Callouts => {
                            md_owned = crate::comments::rewrite_markdown_comments(md);
                            &md_owned
                        }
                    }
                } else {
                    md_owned = crate::comments::strip_source(md);
                    &md_owned
                };
                let transformed = match link_style {
                    LinkStyle::Standard => {
                        // Source `[[Foo]]` / `![[img]]` → standard markdown
                        // so the committed `.md` renders correctly on
                        // GitHub (which treats `[[…]]` as literal text).
                        // Then retarget a link whose file lives outside
                        // the notebook collection so the gallery copy,
                        // which sits one directory higher than the
                        // source, still resolves.
                        let md = transform_wikilinks(md);
                        match rebase {
                            Some(rb) => rebase_external_links(&md, rb),
                            None => md,
                        }
                    }
                    LinkStyle::Wiki => {
                        // Vault mode: leave source wikilinks alone, and
                        // additionally lift any standard `[Text](Foo.md)`
                        // link into `[[Foo|Text]]` so Obsidian's graph and
                        // backlinks panel see them.
                        rewrite_md_links_to_wikilinks(md, current_rel_dir)
                    }
                };
                body.push_str(transformed.trim_end());
                if !body.ends_with("\n\n") {
                    body.push_str("\n\n");
                }
            }
            Rendered::Code {
                source,
                text_output,
                error,
                figures,
                animations,
                hidden,
                details,
                grid_cols: _,
                source_open: _,
                widget_reads: _,
            } => {
                code_cell += 1;
                if !hidden {
                    body.push_str("```rustlab\n");
                    body.push_str(source.trim_end());
                    body.push_str("\n```\n\n");
                }

                // Collect everything the *runtime* contributed (text,
                // errors, plots, animations, plus the <details> wrapping)
                // into a single sentinel-delimited region. The pre-parse
                // strip removes this region on re-render so we don't
                // accumulate copies of the output each pass.
                let mut output_chunk = String::new();

                if let Some(heading) = details {
                    output_chunk
                        .push_str(&format!("<details>\n<summary>{}</summary>\n\n", heading));
                }

                let stripped_out = rustlab_script::eval::table::strip_table_html(text_output);
                let trimmed_out = stripped_out.trim();
                if !trimmed_out.is_empty() {
                    output_chunk.push_str("```text\n");
                    output_chunk.push_str(trimmed_out);
                    output_chunk.push_str("\n```\n\n");
                }

                if let Some(err) = error {
                    // Same GFM callout the Callout block emits. The marker
                    // sits in this output region, so `strip_render_artifacts`
                    // drops it and the authoring `.md` is not annotated.
                    output_chunk.push_str(&gfm_callout(CalloutKind::Caution, None, err));
                    output_chunk.push_str(&format!("<!-- rustlab:error cell={code_cell} -->\n\n"));
                }

                for fig in figures {
                    plot_idx += 1;
                    // Write to a stable temp name first, hash the bytes,
                    // then rename to plot-<idx>-<hash>.svg. The hash goes
                    // INTO the filename (not a `?v=` query string) so
                    // local-file renderers like Obsidian resolve the path
                    // correctly — they treat URLs literally as filesystem
                    // paths and don't strip query strings the way a
                    // browser would when fetching from HTTP. Same-content
                    // renders produce the same hash and the same filename,
                    // so the `.md` stays byte-stable for the watcher's
                    // no-op skip.
                    let tmp_file = plot_dir.join(format!("plot-{plot_idx}.svg"));
                    if let Err(e) = rustlab_plot::render_figure_state_to_file_themed(
                        fig,
                        &tmp_file.to_string_lossy(),
                        theme,
                    ) {
                        eprintln!("warning: could not render plot-{plot_idx}: {e}");
                        continue;
                    }
                    let stem = hashed_plot_stem(&format!("plot-{plot_idx}"), &tmp_file);
                    let final_file = plot_dir.join(format!("{stem}.svg"));
                    if final_file != tmp_file {
                        if let Err(e) = std::fs::rename(&tmp_file, &final_file) {
                            eprintln!(
                                "warning: could not rename plot-{plot_idx} to hashed name: {e}"
                            );
                            // Fall through with the un-hashed name so we
                            // at least produce a working URL.
                        }
                    }
                    output_chunk.push_str(&format!(
                        "![plot {plot_idx}]({prefix}/{stem}.svg)\n\n",
                        prefix = href_prefix,
                        stem = if final_file.exists() {
                            stem.clone()
                        } else {
                            format!("plot-{plot_idx}")
                        },
                    ));
                }

                // Animations.
                // .html-format animations are too bulky to commit (multi-MB
                // Plotly bundles, and GitHub strips iframes anyway) so we
                // emit a placeholder note pointing at the HTML notebook.
                // .gif-format animations are written to plot_dir as
                // sidecars and embedded inline — GitHub markdown renders
                // animated GIFs in `![..](..)` references natively.
                for anim in animations {
                    plot_idx += 1;
                    match anim.format {
                        rustlab_plot::NotebookAnimationFormat::Html => {
                            output_chunk.push_str(&format!(
                                "> ▶ **Animation: {} frames at {:.0} fps** — open the HTML version of this notebook to view.\n\n",
                                anim.frames.len(),
                                anim.fps,
                            ));
                        }
                        rustlab_plot::NotebookAnimationFormat::Gif => {
                            // Same hash-in-filename treatment as plot SVGs:
                            // Obsidian doesn't understand `?v=` query
                            // strings on local files, so the cache-bust has
                            // to live in the filename itself.
                            let tmp_gif = plot_dir.join(format!("anim-{plot_idx}.gif"));
                            if let Err(e) = rustlab_plot::write_animation_gif(
                                &tmp_gif.to_string_lossy(),
                                &anim.frames,
                                anim.fps,
                            ) {
                                eprintln!("warning: could not write anim-{plot_idx}.gif: {e}");
                                continue;
                            }
                            let stem = hashed_plot_stem(&format!("anim-{plot_idx}"), &tmp_gif);
                            let final_gif = plot_dir.join(format!("{stem}.gif"));
                            if final_gif != tmp_gif {
                                if let Err(e) = std::fs::rename(&tmp_gif, &final_gif) {
                                    eprintln!(
                                        "warning: could not rename anim-{plot_idx} to hashed name: {e}"
                                    );
                                }
                            }
                            output_chunk.push_str(&format!(
                                "![animation {plot_idx}]({prefix}/{stem}.gif)\n\n",
                                prefix = href_prefix,
                                stem = if final_gif.exists() {
                                    stem.clone()
                                } else {
                                    format!("anim-{plot_idx}")
                                },
                            ));
                        }
                    }
                }

                if details.is_some() {
                    output_chunk.push_str("</details>\n\n");
                }

                if !output_chunk.is_empty() {
                    body.push_str(crate::OUTPUT_BLOCK_START);
                    body.push('\n');
                    body.push_str(&output_chunk);
                    body.push_str(crate::OUTPUT_BLOCK_END);
                    body.push_str("\n\n");
                }
            }
            Rendered::Mermaid {
                source,
                hidden,
                details,
                caption,
            } => {
                if *hidden {
                    continue;
                }
                if let Some(heading) = details {
                    body.push_str(&format!("<details>\n<summary>{}</summary>\n\n", heading));
                }
                body.push_str("```mermaid\n");
                body.push_str(source.trim_end());
                body.push_str("\n```\n\n");
                if let Some(cap) = caption {
                    body.push_str(&format!("*{}*\n\n", cap.trim()));
                }
                if details.is_some() {
                    body.push_str("</details>\n\n");
                }
            }
            Rendered::Widget { decl, value } => {
                // Static export: a widget can't be interactive in committed
                // Markdown, so emit its label and current (default) value.
                let label = decl.label.as_deref().unwrap_or(&decl.name);
                let val = match value {
                    rustlab_script::WidgetValue::Number(n) => format!("{n}"),
                    rustlab_script::WidgetValue::Text(s) => s.clone(),
                };
                body.push_str(&format!("**{label}:** `{val}`\n\n"));
            }
            Rendered::Callout {
                kind,
                title,
                content,
            } => {
                // GitHub / Obsidian blockquote, so the committed `.md`
                // renders as a styled callout on both surfaces.
                body.push_str(&gfm_callout(*kind, title.as_deref(), content));
            }
            Rendered::ExerciseStart { number } => {
                body.push_str(&format!("**Exercise {number}.** "));
            }
            Rendered::SolutionStart => {
                body.push_str("<details>\n<summary>Solution</summary>\n\n");
                in_solution = true;
            }
        }
    }

    if in_solution {
        body.push_str("</details>\n\n");
    }

    if let Some(href) = iframe_href {
        // Wrap in sentinels so the pre-parse strip removes it on the
        // next render — otherwise an in-place watch accumulates one
        // copy of the iframe per pass.
        body.push_str(crate::OUTPUT_BLOCK_START);
        body.push('\n');
        body.push_str(&format!(
            "<iframe src=\"{href}\" width=\"100%\" height=\"600\" style=\"border: 0;\"></iframe>\n\n"
        ));
        body.push_str(crate::OUTPUT_BLOCK_END);
        body.push_str("\n\n");
    }

    collapse_blank_runs(&body)
}

/// Obsidian / GitHub callout. A blank line would end the blockquote, so
/// every continuation line is prefixed with `> `.
fn gfm_callout(kind: CalloutKind, title: Option<&str>, content: &str) -> String {
    let tag = match kind {
        CalloutKind::Note => "NOTE",
        CalloutKind::Tip => "TIP",
        CalloutKind::Important => "IMPORTANT",
        CalloutKind::Warning => "WARNING",
        CalloutKind::Caution => "CAUTION",
    };
    let mut out = String::new();
    if let Some(t) = title {
        out.push_str(&format!("> [!{tag}] {t}\n"));
    } else {
        out.push_str(&format!("> [!{tag}]\n"));
    }
    let indented = content.trim().replace('\n', "\n> ");
    out.push_str("> ");
    out.push_str(&indented);
    out.push_str("\n\n");
    out
}

/// Final-pass cleanup: collapse runs of two or more blank lines to a
/// single blank line, but only *outside* fenced code blocks
/// (` ``` `). Defensive against extra blanks leaking out of any of
/// the per-block emitters above — markdownlint's MD012 fires on
/// double-blanks and the .markdownlint-cli2.jsonc rule is suppressed
/// only to tolerate this; preventing the emission at the source is
/// strictly better than silencing the detector.
///
/// Code blocks pass through verbatim — text output captured from a
/// rustlab run may include intentional blank-line spacing that's part
/// of the program's stdout.
fn collapse_blank_runs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_fence = false;
    let mut blanks = 0usize;
    for line in s.lines() {
        let is_fence = line.trim_start().starts_with("```");
        if is_fence {
            in_fence = !in_fence;
            blanks = 0;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if in_fence {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if line.trim().is_empty() {
            blanks += 1;
            if blanks <= 1 {
                out.push('\n');
            }
            // else: skip — already have one blank, don't emit more
        } else {
            blanks = 0;
            out.push_str(line);
            out.push('\n');
        }
    }
    // Strip trailing blank lines: every per-block emitter appends "\n\n"
    // for separator-after, but at end-of-file that becomes a phantom
    // "blank line + EOF" which markdownlint MD012 counts as 2 blanks.
    // POSIX-conventional output ends with exactly one '\n'.
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Convert standard `[Text](Foo.md[#anchor])` links into Obsidian
/// `[[Foo[#anchor]|Text]]` wikilinks for vault-native rendering.
///
/// Skipped:
///   - external URLs (`http://`, `https://`, `mailto:`, etc.)
///   - image links (`![alt](src)`)
///   - links whose target does not end in `.md` (or `.md#anchor`)
///   - anchor-only links (`[Sec](#section)`)
///   - links inside inline code spans
///
/// Drops the redundant `|Text` alias when `Text` matches the target's
/// basename, so `[Foo](Foo.md)` becomes `[[Foo]]` not `[[Foo|Foo]]` —
/// the form Obsidian users author by hand.
/// Build a filename stem like `plot-1-eeca0526` whose suffix is a stable
/// hash of the file's bytes. Used to put the cache-bust *inside* the
/// filename instead of in a `?v=` query string — Obsidian and other
/// local-file renderers resolve URLs as literal filesystem paths and
/// don't strip query strings, so a hash that lives in the URL but not on
/// disk leaves them looking for a file that doesn't exist.
///
/// Different content → different hash → different filename → Obsidian
/// fetches the new file. Same content → same filename → caching works
/// and the `.md` stays byte-stable across re-renders.
///
/// On read failure, returns the un-hashed base — at worst we lose
/// cache-busting on that render; the next successful one restores it.
fn hashed_plot_stem(base: &str, path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let Ok(bytes) = std::fs::read(path) else {
        return base.to_string();
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    let digest = (h.finish() & 0xFFFF_FFFF) as u32;
    format!("{base}-{digest:08x}")
}

fn rewrite_md_links_to_wikilinks(md: &str, current_rel_dir: &str) -> String {
    let s = md.as_bytes();
    let n = s.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    let mut copied_to = 0;

    while i < n {
        let b = s[i];

        // Inline code span: copy verbatim through the matched closing run.
        if b == b'`' {
            let run_start = i;
            while i < n && s[i] == b'`' {
                i += 1;
            }
            let open_len = i - run_start;
            let mut j = i;
            let mut closed = false;
            while j < n {
                if s[j] == b'\n' {
                    break;
                }
                if s[j] == b'`' {
                    let cs = j;
                    while j < n && s[j] == b'`' {
                        j += 1;
                    }
                    if j - cs == open_len {
                        i = j;
                        closed = true;
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            if !closed {
                // Unclosed run: continue from where we paused.
                continue;
            }
            continue;
        }

        // Image-link prefix `![` — skip the leading `!` and let the
        // following `[` open a normal image-link scan that we won't
        // rewrite (only `.md`-targeted text links become wikilinks).
        if b == b'!' && i + 1 < n && s[i + 1] == b'[' {
            i += 2;
            continue;
        }

        // Candidate text-link opener: `[` not preceded by `!`.
        if b == b'[' {
            if let Some((text_start, text_end, url_start, url_end, end)) = scan_md_link(s, i) {
                let url = &md[url_start..url_end];
                if let Some((target, anchor)) = parse_relative_md_link(url) {
                    let text = &md[text_start..text_end];
                    let stem = strip_md_extension(target);
                    // Vault-relative target, not the bare basename:
                    // Obsidian resolves a bare [[dup]] shortest-path /
                    // same-folder-first, so from ch1/ a basename link to
                    // ../ch2/dup.md pointed at ch1's OWN dup — and the
                    // relative-path information was destroyed in the
                    // written file, unrecoverable by a later HTML render.
                    // The generated index (generate_obsidian_index_md)
                    // already links by vault-relative stem for exactly
                    // this reason. A path escaping the vault root falls
                    // back to the old basename form.
                    let wl_target = crate::render::normalize_rel_path(current_rel_dir, stem)
                        .unwrap_or_else(|| {
                            std::path::Path::new(stem)
                                .file_name()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| stem.to_string())
                        });
                    let wl = render_wikilink_for(&wl_target, anchor, text);
                    out.push_str(&md[copied_to..i]);
                    out.push_str(&wl);
                    i = end;
                    copied_to = end;
                    continue;
                }
            }
        }

        i += 1;
    }
    out.push_str(&md[copied_to..]);
    out
}

/// Rebase prose blocks. Code, mermaid, and widgets are copied unchanged
/// so a plot snapshot is not rebuilt.
pub(crate) fn rebase_markdown_blocks(
    blocks: &[crate::execute::Rendered],
    rb: &LinkRebase,
) -> Vec<crate::execute::Rendered> {
    blocks
        .iter()
        .map(|block| match block {
            crate::execute::Rendered::Markdown(md) => {
                crate::execute::Rendered::Markdown(rebase_external_links(md, rb))
            }
            other => other.clone(),
        })
        .collect()
}

/// Rewrite inline links that resolve to a file or directory outside the
/// notebook collection, so the href is relative to the rendered file.
///
/// Left unchanged:
/// - links inside a fenced code block, an inline code span, or an image
/// - links with a scheme, a title, or a query string
/// - targets that do not exist (a broken link stays visible)
/// - targets inside the collection (the output tree mirrors the source)
///
/// A fragment (`#anchor`) is kept. A trailing slash on the source href
/// is kept when the target is a directory.
fn rebase_external_links(md: &str, rb: &LinkRebase) -> String {
    let mut out = String::with_capacity(md.len());
    let mut fence: Option<(u8, usize)> = None;
    for line in md.split_inclusive('\n') {
        if let Some((ch, len)) = fence {
            out.push_str(line);
            if fence_closer(line, ch, len) {
                fence = None;
            }
            continue;
        }
        if let Some(open) = fence_opener(line) {
            fence = Some(open);
            out.push_str(line);
            continue;
        }
        out.push_str(&rebase_line(line, rb));
    }
    out
}

/// A CommonMark fence opener: up to three leading spaces, then three or
/// more backticks or tildes, then an optional info string.
fn fence_opener(line: &str) -> Option<(u8, usize)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }
    let ch = bytes[i];
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let start = i;
    while i < bytes.len() && bytes[i] == ch {
        i += 1;
    }
    let len = i - start;
    if len < 3 {
        return None;
    }
    let rest = line[i..].trim_end_matches(['\r', '\n']);
    if ch == b'`' && rest.contains('`') {
        return None;
    }
    Some((ch, len))
}

fn fence_closer(line: &str, ch: u8, len: usize) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != ch {
        return false;
    }
    let start = i;
    while i < bytes.len() && bytes[i] == ch {
        i += 1;
    }
    if i - start < len {
        return false;
    }
    line[i..].trim_end_matches(['\r', '\n']).trim().is_empty()
}

fn rebase_line(line: &str, rb: &LinkRebase) -> String {
    let bytes = line.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    let mut copied_to = 0;
    while i < n {
        if bytes[i] == b'`' {
            let run_start = i;
            while i < n && bytes[i] == b'`' {
                i += 1;
            }
            let open_len = i - run_start;
            let mut j = i;
            while j < n {
                if bytes[j] == b'\n' {
                    break;
                }
                if bytes[j] == b'`' {
                    let cs = j;
                    while j < n && bytes[j] == b'`' {
                        j += 1;
                    }
                    if j - cs == open_len {
                        i = j;
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            continue;
        }
        if bytes[i] == b'!' && i + 1 < n && bytes[i + 1] == b'[' {
            i += 2;
            continue;
        }
        if bytes[i] == b'[' {
            if let Some((_, _, url_start, url_end, end)) = scan_md_link(bytes, i) {
                let url = &line[url_start..url_end];
                if let Some(rewritten) = rebase_one_url(url, rb) {
                    out.push_str(&line[copied_to..url_start]);
                    out.push_str(&rewritten);
                    copied_to = url_end;
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&line[copied_to..]);
    out
}

fn rebase_one_url(url: &str, rb: &LinkRebase) -> Option<String> {
    let url = url.trim();
    if url.is_empty()
        || url.starts_with('#')
        || url.starts_with('/')
        || url.starts_with("//")
        || url.contains("://")
        || url.starts_with("mailto:")
        || url.starts_with("tel:")
        || url.starts_with("javascript:")
    {
        return None;
    }
    if url.contains(char::is_whitespace) || url.contains('?') || url.contains('<') {
        return None;
    }
    let (path, fragment) = match url.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (url, None),
    };
    if path.is_empty() {
        return None;
    }
    let raw = path.as_bytes();
    if raw.len() >= 2 && raw[1] == b':' {
        return None;
    }
    let decoded = crate::render::percent_decode(path);
    if decoded.is_empty() || decoded.starts_with('/') || decoded.contains('\\') {
        return None;
    }
    let joined = lexical_normalize(&rb.source_dir.join(&decoded));
    if !joined.exists() {
        return None;
    }
    let target = std::fs::canonicalize(&joined).unwrap_or(joined);
    let root = std::fs::canonicalize(&rb.collection_root)
        .unwrap_or_else(|_| lexical_normalize(&rb.collection_root));
    if target.starts_with(&root) {
        return None;
    }
    let from = if rb.output_dir.exists() {
        std::fs::canonicalize(&rb.output_dir).unwrap_or_else(|_| lexical_abs(&rb.output_dir))
    } else {
        lexical_abs(&rb.output_dir)
    };
    let mut href = relative_href(&from, &target)?;
    if path.ends_with('/') && !href.ends_with('/') {
        href.push('/');
    }
    if let Some(fragment) = fragment {
        href.push('#');
        href.push_str(fragment);
    }
    if href == url {
        return None;
    }
    Some(href)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn lexical_abs(path: &Path) -> PathBuf {
    if path.is_absolute() {
        lexical_normalize(path)
    } else {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        lexical_normalize(&cwd.join(path))
    }
}

fn relative_href(from_dir: &Path, target: &Path) -> Option<String> {
    let from: Vec<_> = from_dir.components().collect();
    let to: Vec<_> = target.components().collect();
    let mut i = 0;
    while i < from.len() && i < to.len() && from[i] == to[i] {
        i += 1;
    }
    let mut parts = Vec::new();
    for _ in i..from.len() {
        parts.push("..".to_string());
    }
    for c in &to[i..] {
        let s = c.as_os_str().to_str()?;
        if s.is_empty() || s == "/" {
            continue;
        }
        parts.push(s.to_string());
    }
    if parts.is_empty() {
        Some("./".to_string())
    } else {
        Some(parts.join("/"))
    }
}

/// Scan `[text](url)` starting at `bytes[start] == b'['`. Returns the
/// inner text span, the inner URL span, and the byte index just past
/// the closing `)`. Refuses links whose `text` or `url` spans contain
/// raw newlines (Markdown links are inline by spec).
fn scan_md_link(bytes: &[u8], start: usize) -> Option<(usize, usize, usize, usize, usize)> {
    let n = bytes.len();
    debug_assert!(bytes[start] == b'[');
    let text_start = start + 1;
    let mut i = text_start;
    let mut depth = 1;
    while i < n {
        match bytes[i] {
            b'\n' => return None,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b'\\' if i + 1 < n => i += 1,
            _ => {}
        }
        i += 1;
    }
    if depth != 0 {
        return None;
    }
    let text_end = i;
    if i + 1 >= n || bytes[i + 1] != b'(' {
        return None;
    }
    let url_start = i + 2;
    let mut j = url_start;
    let mut paren_depth = 1;
    while j < n {
        match bytes[j] {
            b'\n' => return None,
            b'(' => paren_depth += 1,
            b')' => {
                paren_depth -= 1;
                if paren_depth == 0 {
                    break;
                }
            }
            b'\\' if j + 1 < n => j += 1,
            _ => {}
        }
        j += 1;
    }
    if paren_depth != 0 {
        return None;
    }
    Some((text_start, text_end, url_start, j, j + 1))
}

/// Parse a markdown-link URL into `(target, anchor)` if it points at a
/// relative `.md` document. Rejects external URLs and anchor-only
/// references.
fn parse_relative_md_link(url: &str) -> Option<(&str, Option<&str>)> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('#') {
        return None;
    }
    if url.contains("://") {
        return None;
    }
    let scheme_prefixes = ["mailto:", "tel:", "javascript:"];
    if scheme_prefixes.iter().any(|p| url.starts_with(p)) {
        return None;
    }
    let (target, anchor) = match url.find('#') {
        Some(idx) => (&url[..idx], Some(&url[idx + 1..])),
        None => (url, None),
    };
    if !target.to_ascii_lowercase().ends_with(".md") {
        return None;
    }
    Some((target, anchor))
}

fn strip_md_extension(target: &str) -> &str {
    target
        .strip_suffix(".md")
        .or_else(|| target.strip_suffix(".MD"))
        .unwrap_or(target)
}

#[cfg(test)]
mod wikilink_target_tests {
    use super::*;

    #[test]
    fn nested_links_emit_vault_relative_targets() {
        // Bare-basename wikilinks made two different targets collapse into
        // one link ([[dup]] for both ch1/dup.md and ch2/dup.md), and
        // Obsidian's same-folder-first resolution pointed a ../ch2/ link
        // back at the linking note's own folder. Worse: in-place renders
        // WROTE that collapsed form into the source, destroying the
        // relative path irrecoverably.
        let out = rewrite_md_links_to_wikilinks("[two](../ch2/dup.md)", "ch1");
        assert_eq!(out, "[[ch2/dup|two]]");
        let out = rewrite_md_links_to_wikilinks("[me](dup.md)", "ch1");
        assert_eq!(out, "[[ch1/dup|me]]");
        let out = rewrite_md_links_to_wikilinks("[home](../index.md)", "ch1");
        assert_eq!(out, "[[index|home]]");
        // Flat collections keep their old shape (alias suppressed when the
        // text is what Obsidian would display anyway).
        let out = rewrite_md_links_to_wikilinks("[a](a.md)", "");
        assert_eq!(out, "[[a]]");
        let out = rewrite_md_links_to_wikilinks("[a.md § sec](a.md#sec)", "");
        assert_eq!(out, "[[a#sec|a.md § sec]]");
        // Escaping the vault root falls back to the basename form.
        let out = rewrite_md_links_to_wikilinks("[out](../outside.md)", "");
        assert_eq!(out, "[[outside|out]]");
    }
}

fn render_wikilink_for(target: &str, anchor: Option<&str>, text: &str) -> String {
    let mut body = target.to_string();
    if let Some(a) = anchor {
        body.push('#');
        body.push_str(a);
    }
    // Suppress the alias only when the display text IS what Obsidian would
    // show for the bare link. A basename display of a nested target keeps
    // its alias (`[[ch2/dup|dup]]`) so the note reads as before.
    if (anchor.is_none() && text == target)
        || (anchor.is_some() && text == format!("{} § {}", target, anchor.unwrap()))
    {
        format!("[[{body}]]")
    } else {
        format!("[[{body}|{text}]]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execute::Rendered;
    use rustlab_plot::Theme;

    fn tmp_plot_dir() -> std::path::PathBuf {
        // One directory per call: tests run in parallel, and a shared one was
        // removed under another test between its render and its hash rename.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("rustlab_md_plots_{}_{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    fn theme() -> &'static ThemeColors {
        Theme::Dark.colors()
    }

    // ── collapse_blank_runs (Bug 2 defensive cleanup) ─────────────────────

    #[test]
    fn collapse_blank_runs_preserves_in_body_blank_separators() {
        // Body separators (single blank between paragraphs) survive
        // unchanged; the trailing "\n\n" is collapsed to "\n" per the
        // EOF-trim policy tested elsewhere.
        let input = "para one\n\npara two\n";
        assert_eq!(collapse_blank_runs(input), input);
    }

    #[test]
    fn collapse_blank_runs_squashes_double_blanks() {
        let input = "para one\n\n\npara two\n";
        let expected = "para one\n\npara two\n";
        assert_eq!(collapse_blank_runs(input), expected);
    }

    #[test]
    fn collapse_blank_runs_squashes_many_blanks() {
        let input = "first\n\n\n\n\nsecond\n";
        let expected = "first\n\nsecond\n";
        assert_eq!(collapse_blank_runs(input), expected);
    }

    #[test]
    fn collapse_blank_runs_preserves_blanks_inside_fenced_code() {
        // Captured rustlab output may contain meaningful blank-line
        // spacing — must not collapse those.
        let input = "prose\n\n```text\nline one\n\n\nline two\n```\n\nmore prose\n";
        let got = collapse_blank_runs(input);
        // Triple blank between "line one" and "line two" preserved.
        assert!(got.contains("line one\n\n\nline two"), "{got:?}");
        // But blank runs outside the fence still collapsed.
        assert!(!got.contains("\n\n\n```"), "{got:?}");
    }

    #[test]
    fn collapse_blank_runs_strips_trailing_blank_lines() {
        // Per-block emitters always append "\n\n" for separator-after
        // behaviour, but at EOF that's a phantom blank line that fires
        // markdownlint MD012. File should end with a single "\n".
        assert_eq!(collapse_blank_runs("text\n\n"), "text\n");
        assert_eq!(collapse_blank_runs("text\n\n\n\n"), "text\n");
        assert_eq!(collapse_blank_runs("text\n"), "text\n");
    }

    #[test]
    fn collapse_blank_runs_handles_sentinel_neighborhood() {
        // Matches the actual emission pattern around output-region
        // sentinels — verify no double-blanks leak even when a chunk
        // already ends in \n\n and the post-sentinel "\n\n" is added.
        let input =
            "```rustlab\nx = 1\n```\n\n<!-- rustlab:output-start -->\n![p](x.svg)\n\n<!-- rustlab:output-end -->\n\nNext prose\n";
        let got = collapse_blank_runs(input);
        // No triple newlines anywhere outside fenced code.
        assert!(!got.contains("\n\n\n"), "{got:?}");
    }

    // ── render_markdown ───────────────────────────────────────────────────

    #[test]
    fn generated_banner_is_emitted() {
        let md = render_markdown(
            "Hello",
            &[],
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("Generated by rustlab-notebook"));
        // No synthetic H1 — that comes from the source notebook.
        assert!(!md.contains("# Hello\n"));
    }

    #[test]
    fn markdown_passthrough() {
        let blocks = vec![Rendered::Markdown(
            "## Section\n\nSome *prose* with `code`.".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("## Section"));
        assert!(md.contains("*prose*"));
        assert!(md.contains("`code`"));
    }

    #[test]
    fn code_block_emits_rustlab_fence() {
        let blocks = vec![Rendered::Code {
            source: "x = 42".to_string(),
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
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("```rustlab\nx = 42\n```"));
    }

    #[test]
    fn hidden_source_is_suppressed_but_output_shown() {
        let blocks = vec![Rendered::Code {
            source: "secret = 42".to_string(),
            text_output: "answer: 42".to_string(),
            error: None,
            figures: Vec::new(),
            animations: Vec::new(),
            hidden: true,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(!md.contains("secret = 42"));
        assert!(md.contains("```text\nanswer: 42\n```"));
    }

    fn code_cell(source: &str, error: Option<&str>) -> Rendered {
        Rendered::Code {
            source: source.to_string(),
            text_output: String::new(),
            error: error.map(str::to_string),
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
    fn error_is_a_caution_callout_with_cell_marker() {
        // Mermaid sits between the two code cells and must not consume a
        // code-cell index. The marker names the failing code cell (2),
        // and the message is a callout rather than a bare ```text fence.
        let blocks = vec![
            code_cell("x = 1", None),
            Rendered::Mermaid {
                source: "graph LR; A-->B".to_string(),
                hidden: false,
                details: None,
                caption: None,
            },
            code_cell("oops", Some("line 1: undefined variable 'x'\nsee the name")),
        ];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(
            md.contains("> [!CAUTION]\n> line 1: undefined variable 'x'\n> see the name"),
            "error should be a caution callout: {md}"
        );
        assert!(
            md.contains("<!-- rustlab:error cell=2 -->"),
            "1-based code-cell marker missing: {md}"
        );
        assert!(
            !md.contains("```text\nerror:"),
            "a text fence must not be the error signal: {md}"
        );
        assert!(
            !md.contains("%%"),
            "errors stay out of authoring comments: {md}"
        );
        let stripped = crate::strip_render_artifacts(&md);
        assert!(
            !stripped.contains("rustlab:error"),
            "the marker is rendered output and strips with the output region: {stripped}"
        );
        assert!(
            !stripped.contains("[!CAUTION]"),
            "the callout must not leak into the authoring source: {stripped}"
        );
        assert!(stripped.contains("```rustlab\noops\n```"), "{stripped}");
    }

    #[test]
    fn clean_markdown_has_no_error_callout() {
        let blocks = vec![code_cell("x = 1", None)];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(!md.contains("[!CAUTION]"), "{md}");
        assert!(!md.contains("rustlab:error"), "{md}");
    }

    #[test]
    fn callout_becomes_gfm_blockquote() {
        let blocks = vec![Rendered::Callout {
            kind: CalloutKind::Note,
            title: None,
            content: "Pay attention here.".to_string(),
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(
            md.contains("> [!NOTE]\n> Pay attention here."),
            "expected GFM-native callout syntax: {md}"
        );
    }

    #[test]
    fn callout_emits_inline_title_when_set() {
        let blocks = vec![Rendered::Callout {
            kind: CalloutKind::Important,
            title: Some("Heads up".to_string()),
            content: "key fact".to_string(),
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(
            md.contains("> [!IMPORTANT] Heads up\n> key fact"),
            "expected inline title in callout header: {md}"
        );
    }

    #[test]
    fn wikilinks_become_standard_md_links() {
        // Wikilinks in source render to `[text](Foo.md)` in markdown output
        // so the committed `.md` displays as ordinary links on GitHub.
        let blocks = vec![Rendered::Markdown(
            "see [[Foo]] and [[Bar|alias]]".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("[Foo](Foo.md)"), "missing wikilink: {md}");
        assert!(md.contains("[alias](Bar.md)"), "missing alias link: {md}");
        assert!(!md.contains("[[Foo]]"), "raw wikilink leaked: {md}");
    }

    #[test]
    fn embeds_become_standard_md_images() {
        let blocks = vec![Rendered::Markdown(
            "![[diagram.svg]] then ![[chart.png|chart]]".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("![](diagram.svg)"), "missing embed: {md}");
        assert!(
            md.contains("![chart](chart.png)"),
            "missing embed alt: {md}"
        );
        assert!(!md.contains("![["), "raw embed leaked: {md}");
    }

    #[test]
    fn callout_kinds_round_trip_to_gfm_tags() {
        // Each new kind emits the matching GitHub tag.
        let cases = [
            (CalloutKind::Note, "[!NOTE]"),
            (CalloutKind::Tip, "[!TIP]"),
            (CalloutKind::Important, "[!IMPORTANT]"),
            (CalloutKind::Warning, "[!WARNING]"),
            (CalloutKind::Caution, "[!CAUTION]"),
        ];
        for (kind, tag) in cases {
            let blocks = vec![Rendered::Callout {
                kind,
                title: None,
                content: "body".to_string(),
            }];
            let md = render_markdown(
                "T",
                &blocks,
                &tmp_plot_dir(),
                "img",
                theme(),
                None,
                LinkStyle::Standard,
                true,
                "",
            );
            assert!(md.contains(tag), "missing {tag} for {kind:?}: {md}");
        }
    }

    /// Count bare `<details>` / `</details>` tags the same way `check`'s
    /// W002 does (attribute-bearing tags are a different form).
    fn details_balance(s: &str) -> (usize, usize) {
        (
            s.matches("<details>").count(),
            s.matches("</details>").count(),
        )
    }

    #[test]
    fn solution_wraps_in_details() {
        let blocks = vec![
            Rendered::SolutionStart,
            Rendered::Markdown("The answer is 42.\n".into()),
        ];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("<details>"));
        assert!(md.contains("<summary>Solution</summary>"));
        let (open, close) = details_balance(&md);
        assert_eq!(
            open, close,
            "unbalanced <details> in solution markdown: {md}"
        );
        assert_eq!(open, 1, "expected exactly one solution disclosure: {md}");
        assert!(
            md.contains("</details>"),
            "solution block must emit closing </details>: {md}"
        );
    }

    /// Regression for `dev/requests/solution-directive-unclosed-details.md`:
    /// two solutions plus trailing prose must keep balanced `<details>` so
    /// GitHub does not swallow the rest of the page into the first widget.
    #[test]
    fn multiple_solutions_balance_details_including_eof() {
        let src = r#"## Exercises

<!-- exercise -->
1. **First exercise.** Compute something.

<!-- solution -->
The answer is 42.

<!-- exercise -->
2. **Second exercise.** Compute something else.

<!-- solution -->
The answer is 43.

## Connections

Trailing prose that must NOT be swallowed into a collapsed widget.
"#;
        let blocks = crate::parse::parse_notebook(src);
        let rendered = crate::execute::execute_notebook(&blocks);
        let md = render_markdown(
            "T",
            &rendered,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        let (open, close) = details_balance(&md);
        assert_eq!(
            open, close,
            "markdown solutions must balance <details>/</details>: open={open} close={close}\n{md}"
        );
        assert_eq!(open, 2, "expected one disclosure per solution: {md}");
        // Solutions auto-close at the next exercise or EOF (not at a
        // heading), so "## Connections" may sit inside the last
        // disclosure — that is the documented adoption wrinkle, not this
        // bug. The bug was missing `</details>` entirely, which made
        // GitHub swallow the rest of the page into one unclosed widget.
        assert!(
            md.contains("</details>"),
            "each solution must close its <details>: {md}"
        );
        assert!(
            md.matches("The answer is 42.").count() == 1
                && md.matches("The answer is 43.").count() == 1,
            "{md}"
        );
        // W002 on the rendered markdown must stay clean.
        let findings = crate::check::check_mismatched_details(&md);
        assert!(
            findings.is_empty(),
            "W002 fired on fixed markdown output: {findings:?}\n{md}"
        );
    }

    /// A notebook that ends on a solution (no trailing prose) still closes.
    #[test]
    fn solution_at_eof_emits_closing_details() {
        let src = "<!-- exercise -->\nQ?\n\n<!-- solution -->\nA.\n";
        let blocks = crate::parse::parse_notebook(src);
        let rendered = crate::execute::execute_notebook(&blocks);
        let md = render_markdown(
            "T",
            &rendered,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        let (open, close) = details_balance(&md);
        assert_eq!(open, close, "EOF solution left <details> open: {md}");
        assert_eq!(open, 1);
        assert!(md.trim_end().ends_with("</details>") || md.contains("</details>\n"));
    }

    #[test]
    fn plot_reference_uses_relative_path() {
        // Build a minimal FigureState with a single line series so the SVG
        // writer actually produces output.
        use rustlab_plot::{FigureState, SeriesColor};
        let mut fig = FigureState::new();
        fig.current_mut().series.push(rustlab_plot::Series {
            label: "s".to_string(),
            x_data: vec![0.0, 1.0],
            y_data: vec![0.0, 1.0],
            color: SeriesColor::Blue,
            style: rustlab_plot::LineStyle::Solid,
            kind: rustlab_plot::PlotKind::Line,
            y_err_neg: None,
            y_err_pos: None,
            markers: false,
        });
        let blocks = vec![Rendered::Code {
            source: "plot([0, 1])".to_string(),
            text_output: String::new(),
            error: None,
            figures: vec![fig],
            animations: Vec::new(),
            hidden: false,
            details: None,
            grid_cols: None,
            source_open: None,
            widget_reads: Vec::new(),
        }];
        let plot_dir = tmp_plot_dir();
        // Use a multi-segment relative href to verify the prefix is taken
        // verbatim and not derived from the plot directory's basename.
        let md = render_markdown(
            "T",
            &blocks,
            &plot_dir,
            "plots/quick_look",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        // Filename carries the cache-bust as a hex suffix (`plot-1-<hex>.svg`)
        // so Obsidian's local-file path resolution finds the actual file on
        // disk. A `?v=` query string would work in a browser but not in
        // Obsidian's literal-path renderer.
        assert!(
            md.contains("![plot 1](plots/quick_look/plot-1-"),
            "plot URL with hashed-filename cache-bust missing: {md}",
        );
        assert!(md.contains(".svg)"), "plot URL must end with .svg: {md}");
        // Find the actual hashed file on disk via the directory contents.
        let entries: Vec<_> = std::fs::read_dir(&plot_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert!(
            entries
                .iter()
                .any(|n| n.starts_with("plot-1-") && n.ends_with(".svg")),
            "hashed plot file should exist on disk; found: {entries:?}",
        );
        let _ = std::fs::remove_dir_all(&plot_dir);
    }

    #[test]
    fn obsidian_iframe_appended_when_href_set() {
        let md = render_markdown(
            "T",
            &[],
            &tmp_plot_dir(),
            "img",
            theme(),
            Some("analysis.html"),
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(
            md.contains(r#"<iframe src="analysis.html""#),
            "iframe with sibling href should be emitted; got:\n{md}"
        );
        assert!(md.contains(r#"width="100%""#));
    }

    #[test]
    fn no_iframe_when_href_none() {
        let md = render_markdown(
            "T",
            &[],
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(!md.contains("<iframe"));
    }

    #[test]
    fn mermaid_md_passthrough_fence() {
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\nA-->B".to_string(),
            hidden: false,
            details: None,
            caption: None,
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("```mermaid\nflowchart LR\nA-->B\n```"));
    }

    #[test]
    fn mermaid_md_caption_emitted_as_italic() {
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\nA-->B".to_string(),
            hidden: false,
            details: None,
            caption: Some("Signal flow".to_string()),
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains("*Signal flow*"));
    }

    #[test]
    fn mermaid_md_hidden_omits() {
        let blocks = vec![Rendered::Mermaid {
            source: "flowchart LR\nA-->B".to_string(),
            hidden: true,
            details: None,
            caption: None,
        }];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(!md.contains("```mermaid"));
    }

    // ── Wikilink emission (Obsidian mode) ──

    #[test]
    fn obsidian_emits_wikilink_for_cross_notebook_link() {
        let blocks = vec![Rendered::Markdown(
            "see [Foo](other.md) for details".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(md.contains("[[other|Foo]]"), "expected wikilink: {md}");
        assert!(!md.contains("](other.md)"), "raw md link leaked: {md}");
    }

    #[test]
    fn obsidian_anchored_link_uses_wikilink_anchor() {
        let blocks = vec![Rendered::Markdown(
            "see [Sec](other.md#section) for context".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(
            md.contains("[[other#section|Sec]]"),
            "expected anchored wikilink: {md}"
        );
    }

    #[test]
    fn obsidian_drops_alias_when_text_matches_basename() {
        // `[Foo](Foo.md)` → `[[Foo]]` (no `|Foo` alias) so the rendered
        // markdown matches the form Obsidian users author by hand.
        let blocks = vec![Rendered::Markdown("see [Foo](Foo.md) here".to_string())];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(md.contains("[[Foo]]"), "expected bare wikilink: {md}");
        assert!(!md.contains("[[Foo|Foo]]"));
    }

    #[test]
    fn obsidian_external_link_unchanged() {
        let blocks = vec![Rendered::Markdown(
            "see [GH](https://github.com) and [mail](mailto:a@b)".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(
            md.contains("[GH](https://github.com)"),
            "external URL rewritten: {md}"
        );
        assert!(md.contains("[mail](mailto:a@b)"), "mailto rewritten: {md}");
    }

    #[test]
    fn obsidian_anchor_only_link_unchanged() {
        let blocks = vec![Rendered::Markdown("jump to [Top](#top)".to_string())];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(
            md.contains("[Top](#top)"),
            "anchor-only link rewritten: {md}"
        );
    }

    #[test]
    fn obsidian_image_link_unchanged() {
        // Image links use `![alt](src)` which wikilinks should not eat.
        let blocks = vec![Rendered::Markdown(
            "![diagram](pic.svg) plus [doc](doc.md)".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(md.contains("![diagram](pic.svg)"), "image rewritten: {md}");
        assert!(md.contains("[[doc]]"), "doc not rewritten: {md}");
    }

    #[test]
    fn obsidian_inline_code_link_left_alone() {
        let blocks = vec![Rendered::Markdown(
            "see `[Foo](bar.md)` literal".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(
            md.contains("`[Foo](bar.md)`"),
            "inline code rewritten: {md}"
        );
    }

    #[test]
    fn obsidian_source_wikilinks_pass_through() {
        // Under Wiki style, source `[[Foo]]` is preserved (NOT converted
        // to `[Foo](Foo.md)` like Standard mode does).
        let blocks = vec![Rendered::Markdown(
            "see [[Foo]] and [[Bar|alias]]".to_string(),
        )];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Wiki,
            true,
            "",
        );
        assert!(md.contains("[[Foo]]"), "source wikilink lost: {md}");
        assert!(md.contains("[[Bar|alias]]"), "aliased wikilink lost: {md}");
        assert!(
            !md.contains("[Foo](Foo.md)"),
            "Standard transform applied: {md}"
        );
    }

    #[test]
    fn math_spans_pass_through_verbatim() {
        // Regression: an earlier version rewrote `\,` `\;` `\:` `\!`
        // `\|` to the double-backslash form and `^*` / `_*` to
        // `^{\ast}` / `_{\ast}` under the (wrong) belief that GitHub
        // strips backslashes inside math. github.com actually feeds
        // math spans to KaTeX verbatim, so the rewrites rendered
        // literally. Keep math byte-identical to source.
        let src = r"Inline $\mathbf{x}^*$ and $a\,b\;c\:d\!e\|f$. Display: $$\min\!\left(1,\; \frac{c}{\lVert g \rVert_2}\right)$$";
        let blocks = vec![Rendered::Markdown(src.to_string())];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(md.contains(src), "math mangled in render output:\n{md}");
        assert!(!md.contains(r"\\,"), "double-backslash leaked: {md}");
        assert!(!md.contains(r"^{\ast}"), "ast rewrite leaked: {md}");
    }

    #[test]
    fn standard_mode_keeps_md_links_as_md_links() {
        // Lock down the no-regression contract: in Standard mode,
        // `[Foo](other.md)` passes through as a plain markdown link.
        let blocks = vec![Rendered::Markdown("see [Foo](other.md) here".to_string())];
        let md = render_markdown(
            "T",
            &blocks,
            &tmp_plot_dir(),
            "img",
            theme(),
            None,
            LinkStyle::Standard,
            true,
            "",
        );
        assert!(
            md.contains("[Foo](other.md)"),
            "MD link rewritten in Standard: {md}"
        );
        assert!(
            !md.contains("[[other"),
            "wikilink leaked into Standard mode: {md}"
        );
    }
}

#[cfg(test)]
mod link_rebase_tests {
    use super::*;
    use rustlab_plot::Theme;

    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("rustlab-link-rebase-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let notebooks = root.join("examples/notebooks");
            std::fs::create_dir_all(notebooks.join("ch")).unwrap();
            std::fs::create_dir_all(root.join("docs")).unwrap();
            std::fs::create_dir_all(root.join("gallery")).unwrap();
            std::fs::write(root.join("docs/quickref.md"), "# q\n").unwrap();
            std::fs::write(root.join("docs/notebooks.md"), "# n\n").unwrap();
            std::fs::write(notebooks.join("other.md"), "# o\n").unwrap();
            Self { root }
        }

        fn rebase(&self) -> LinkRebase {
            LinkRebase {
                source_dir: self.root.join("examples/notebooks"),
                collection_root: self.root.join("examples/notebooks"),
                output_dir: self.root.join("gallery"),
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn outside_link_is_relative_to_the_output_dir() {
        let tree = Tree::new("outside");
        let src = "See [`parmap`](../../docs/quickref.md) and [sib](other.md).\n";
        let got = rebase_external_links(src, &tree.rebase());
        assert_eq!(
            got,
            "See [`parmap`](../docs/quickref.md) and [sib](other.md).\n"
        );
    }

    #[test]
    fn fragment_is_kept_and_a_missing_target_stays() {
        let tree = Tree::new("fragment");
        let src = "[t](../../docs/notebooks.md#template-interpolation)\n\
                   [gone](../examples/audio/nope.sh)\n";
        let got = rebase_external_links(src, &tree.rebase());
        assert_eq!(
            got,
            "[t](../docs/notebooks.md#template-interpolation)\n\
             [gone](../examples/audio/nope.sh)\n"
        );
    }

    #[test]
    fn directory_link_to_the_output_dir_becomes_dot() {
        let tree = Tree::new("dir");
        let src = "See [`gallery/`](../../gallery/).\n";
        let got = rebase_external_links(src, &tree.rebase());
        assert_eq!(got, "See [`gallery/`](./).\n");
    }

    #[test]
    fn fences_images_and_inline_code_are_not_rewritten() {
        let tree = Tree::new("fence");
        let src = "```\n[x](../../docs/quickref.md)\n```\n\
                   ![pic](../../docs/quickref.md)\n\
                   `[y](../../docs/quickref.md)`\n\
                   [real](../../docs/quickref.md)\n";
        let got = rebase_external_links(src, &tree.rebase());
        assert!(
            got.contains("```\n[x](../../docs/quickref.md)\n```\n"),
            "{got}"
        );
        assert!(got.contains("![pic](../../docs/quickref.md)\n"), "{got}");
        assert!(got.contains("`[y](../../docs/quickref.md)`\n"), "{got}");
        assert!(got.contains("[real](../docs/quickref.md)\n"), "{got}");
    }

    #[test]
    fn nested_source_pops_the_collection_root() {
        let tree = Tree::new("nested");
        let source = tree.root.join("examples/notebooks/ch/note.md");
        let out = tree.root.join("gallery/ch/note.md");
        let rb = LinkRebase::from_paths(&source, &out, "ch").unwrap();
        assert_eq!(
            std::fs::canonicalize(&rb.collection_root).unwrap(),
            std::fs::canonicalize(tree.root.join("examples/notebooks")).unwrap()
        );
        assert!(LinkRebase::from_paths(&source, &source, "ch").is_none());
    }

    #[test]
    fn repo_notebooks_rebase_onto_the_gallery() {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo = manifest.parent().unwrap().parent().unwrap();
        let cases = [
            (
                "examples/notebooks/parallel_montecarlo.md",
                "gallery/parallel_montecarlo.md",
                &[
                    "../docs/quickref.md",
                    "../dev/plans/closed/parmap_parreduce.md",
                    "../dev/plans/closed/parmap_nonscalar_outputs.md",
                ][..],
            ),
            (
                "examples/notebooks/widgets_demo.md",
                "gallery/widgets_demo.md",
                &["../docs/notebooks.md#template-interpolation"][..],
            ),
            (
                "examples/notebooks/README.md",
                "gallery/README.md",
                &["./", "../docs/notebooks.md"][..],
            ),
        ];
        for (src_rel, out_rel, expect) in cases {
            let src = repo.join(src_rel);
            let text = std::fs::read_to_string(&src).unwrap();
            let rb = LinkRebase::from_paths(&src, &repo.join(out_rel), "").unwrap();
            let got = rebase_external_links(&text, &rb);
            for href in expect {
                assert!(
                    got.contains(&format!("]({href})")),
                    "{src_rel} missing ]({href}) after rebase:\n{got}"
                );
            }
            assert!(
                !got.contains("../../"),
                "{src_rel} still has a source-relative ../../ link:\n{got}"
            );
        }
    }

    #[test]
    fn render_rewrites_prose_and_leaves_a_sibling_link() {
        let tree = Tree::new("render");
        let rb = tree.rebase();
        let blocks = vec![Rendered::Markdown(
            "See [q](../../docs/quickref.md) and [sib](other.md).\n".to_string(),
        )];
        let md = render_markdown_rebased(
            "T",
            &blocks,
            &tree.root.join("gallery/plots"),
            "plots",
            Theme::Dark.colors(),
            None,
            LinkStyle::Standard,
            false,
            "",
            Some(&rb),
        );
        assert!(md.contains("[q](../docs/quickref.md)"), "{md}");
        assert!(md.contains("[sib](other.md)"), "{md}");
        assert!(!md.contains("../../docs"), "{md}");
    }
}
