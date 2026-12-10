use crate::parse::{Block, CalloutKind, MermaidDirectives};
use crate::widget::WidgetDecl;
use rustlab_plot::{
    clear_notebook_animations, clear_notebook_figures, set_plot_context, take_notebook_animations,
    take_notebook_figures, FigureState, NotebookAnimation, PlotContext, FIGURE,
};
use rustlab_script::{Evaluator, WidgetValue};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Notebook execution denies the SQLite cache unless a host (the
/// `rustlab-notebook` binary) explicitly allowed it. An unset policy
/// is deny, so library renders and tests do not create `cache.db`.
/// Interactive REPL opt-in does not apply here.
fn apply_persistent_cache_permission(ev: &mut Evaluator) {
    use rustlab_script::PersistentCachePolicy;
    match rustlab_script::host_persistent_cache_policy() {
        PersistentCachePolicy::Allowed => {
            ev.set_persistent_cache_forced_off(false);
            ev.set_persistent_cache_permitted(true);
        }
        PersistentCachePolicy::ForcedOff => {
            ev.set_persistent_cache_forced_off(true);
        }
        PersistentCachePolicy::Denied | PersistentCachePolicy::Unset => {
            ev.set_persistent_cache_forced_off(false);
            ev.set_persistent_cache_permitted(false);
        }
    }
}

thread_local! {
    /// Jail root every notebook executed on this thread is confined to.
    /// `None` means "the notebook's own directory" (the process cwd at
    /// execute time, which the render entry points set via `CwdGuard`).
    /// Directory renders and the watch server set this to the collection
    /// root so nested notebooks can share `../data/`; `--jail-root` widens
    /// it further. Thread-local rather than process-global so parallel
    /// test renders cannot leak a root into each other.
    static JAIL_ROOT_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII guard that sets the jail root for notebooks executed on this
/// thread and restores the previous value on drop. See
/// [`JAIL_ROOT_OVERRIDE`].
pub struct JailRootGuard {
    prev: Option<PathBuf>,
}

impl JailRootGuard {
    pub fn new(root: Option<PathBuf>) -> Self {
        let prev = JAIL_ROOT_OVERRIDE.with(|j| j.replace(root));
        Self { prev }
    }
}

impl Drop for JailRootGuard {
    fn drop(&mut self) {
        JAIL_ROOT_OVERRIDE.with(|j| *j.borrow_mut() = self.prev.take());
    }
}

/// The jail root currently installed on this thread, if any.
pub fn jail_root_override() -> Option<PathBuf> {
    JAIL_ROOT_OVERRIDE.with(|j| j.borrow().clone())
}

/// Install the script-level path jail for one notebook execution: root =
/// the thread's override (collection root / `--jail-root`) or, failing
/// that, the notebook directory; relative paths resolve against the
/// notebook directory (the cwd *now*), captured once so a later cwd move
/// by another thread cannot change the verdict mid-render.
fn install_path_jail() -> rustlab_script::PathJailGuard {
    let notebook_dir = std::env::current_dir()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    let root = jail_root_override()
        .and_then(|p| p.canonicalize().ok())
        .or_else(|| notebook_dir.clone());
    rustlab_script::PathJailGuard::with_base(root, notebook_dir)
}

/// Build the widget value table for one render: every declared widget's
/// default, with live `overrides` (slider drags from the interactive server)
/// applied on top. Only declared names are kept — an override for an
/// unknown/removed widget is ignored. Shared by every execution path so
/// `widget(name)` resolves identically whether batch or live.
fn build_widget_table(
    blocks: &[Block],
    overrides: Option<&BTreeMap<String, WidgetValue>>,
) -> BTreeMap<String, WidgetValue> {
    let mut table = BTreeMap::new();
    for block in blocks {
        if let Block::Widget { decl, .. } = block {
            // An override is applied only if it coerces against the *current*
            // declaration. That filters unknown/removed widgets and, on a
            // `.md` reload that changed a widget's type or range, resets a
            // now-invalid carried-over value to the declared default
            // (locked-in carry-over rule).
            let value = overrides
                .and_then(|ov| ov.get(&decl.name))
                .and_then(|v| decl.coerce(v))
                .unwrap_or_else(|| decl.default_value());
            table.insert(decl.name.clone(), value);
        }
    }
    table
}

/// Map a `Block::Widget` to its `Rendered::Widget`, resolving the control's
/// current value from the live table (falling back to the declared default).
fn render_widget_block(decl: &WidgetDecl, table: &BTreeMap<String, WidgetValue>) -> Rendered {
    let value = table
        .get(&decl.name)
        .cloned()
        .unwrap_or_else(|| decl.default_value());
    Rendered::Widget {
        decl: decl.clone(),
        value,
    }
}

/// A rendered block ready for HTML output.
#[derive(Debug, Clone)]
pub enum Rendered {
    /// Markdown prose (raw markdown text, not yet converted to HTML).
    Markdown(String),
    /// An executed code block with its results.
    Code {
        source: String,
        text_output: String,
        error: Option<String>,
        /// One FigureState per inline plot produced by the block.
        /// Each `savefig()` call captures a snapshot; if the block ends
        /// with unsaved plot state, a final snapshot is appended.
        figures: Vec<FigureState>,
        /// One captured animation per `saveanim()` call in the block.
        /// In notebook mode `saveanim()` does not write the user's path —
        /// the renderer decides where to put the standalone HTML and how
        /// to embed it (inline div for HTML output, link for Markdown).
        animations: Vec<NotebookAnimation>,
        /// If true, source code should be hidden in rendered output.
        hidden: bool,
        /// If set, wrap output in a collapsible disclosure widget.
        details: Option<String>,
        /// If set, tile image outputs N-across.
        grid_cols: Option<usize>,
        /// Cell `<!-- code: -->` override. `None` inherits the notebook
        /// default installed for the HTML render (frontmatter, else rc,
        /// else open). LaTeX/PDF ignore this field.
        source_open: Option<bool>,
        /// Widget names this block read, in sorted order. Empty when the
        /// block called no `widget()`. The HTML renderer uses this for
        /// the "drives: Figure N" link. Mermaid reads nothing, so it has
        /// no equivalent field. Not part of the cache key — the cache
        /// still stores the value snapshot on `CacheEntry.widget_reads`.
        widget_reads: Vec<String>,
    },
    /// A Mermaid diagram block. Renderers turn `source` into SVG.
    Mermaid {
        source: String,
        hidden: bool,
        details: Option<String>,
        caption: Option<String>,
    },
    /// An interactive widget control. `value` is the current value (declared
    /// default in batch render, or the live value under the interactive
    /// server) so a full re-render emits the control at its current position.
    Widget {
        decl: crate::widget::WidgetDecl,
        value: rustlab_script::WidgetValue,
    },
    /// A callout box. `title` overrides the default kind label when set.
    Callout {
        kind: CalloutKind,
        title: Option<String>,
        content: String,
    },
    /// Start of a numbered exercise.
    ExerciseStart { number: usize },
    /// Start of a solution (collapsed by default).
    SolutionStart,
}

/// Outcome of running `execute_notebook_with_cache`. The watcher uses
/// `cached_blocks` / `total_blocks` for telemetry — prints something
/// like "3 of 5 code blocks cached" when partial-hit, or
/// "code blocks unchanged" when fully cached.
pub struct ExecutionOutcome {
    pub rendered: Vec<Rendered>,
    /// Number of executable blocks (Code + Mermaid) served from cache.
    pub cached_blocks: usize,
    /// Total executable blocks in the notebook.
    pub total_blocks: usize,
}

impl ExecutionOutcome {
    /// `true` when every executable block came from cache (no execution).
    pub fn cache_hit(&self) -> bool {
        self.total_blocks > 0 && self.cached_blocks == self.total_blocks
    }

    /// `true` when at least one block came from cache but at least one
    /// also executed fresh. Useful for the "partial hit" log line.
    pub fn cache_partial(&self) -> bool {
        self.cached_blocks > 0 && self.cached_blocks < self.total_blocks
    }
}

/// Execute a parsed notebook with an optional per-block cache.
///
/// **Without a cache** (`cache = None`): runs every block from a fresh
/// evaluator — identical to `execute_notebook`.
///
/// **With a cache**: walks the new block list in document order. For
/// each executable block (Code + Mermaid):
///
/// - If the cache holds an entry at this position whose hash matches
///   the block's source, **emit the cached output** and **restore live
///   state from the entry's snapshot** so any subsequent markdown
///   interpolation sees the right values. No re-execution.
/// - Otherwise (first divergence and everything beyond), **execute the
///   block** against the live state, capture its output and a snapshot
///   of the post-execution state, and append a new cache entry.
///
/// Markdown / Callout blocks are *always* re-interpolated against the
/// current live state — that's how prose edits show up immediately
/// while code stays cached.
///
/// What counts as "executable" for cache slot accounting: `Block::Code`
/// and `Block::Mermaid`.
pub fn execute_notebook_with_cache(
    blocks: &[Block],
    cache: Option<&mut crate::cache::NotebookCache>,
) -> ExecutionOutcome {
    // No cancel flag → `execute_core` can never return `None`.
    execute_core(blocks, cache, None, None, None)
        .expect("execute_core without a cancel flag cannot be cancelled")
}

/// Cancellable, widget-override-aware, cached execution — the path the
/// interactive server uses. Reuses `cache` (the notebook's in-memory prefix
/// cache) so a widget change re-runs only from the first block that reads
/// the changed widget (scoped re-render); returns `None` if `cancel` trips
/// mid-render (a newer save/drag preempted this one). `force_from` clamps
/// the reusable cache prefix: `Some(k)` re-executes executable block `k`
/// and everything after it even when nothing changed — the browser's
/// "run from this block" action.
pub fn execute_notebook_scoped(
    blocks: &[Block],
    cache: &mut crate::cache::NotebookCache,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    widget_overrides: Option<&BTreeMap<String, WidgetValue>>,
    force_from: Option<usize>,
) -> Option<ExecutionOutcome> {
    execute_core(
        blocks,
        Some(cache),
        Some(cancel),
        widget_overrides,
        force_from,
    )
}

/// Unified notebook execution. Walks the block list once, serving cached
/// executable blocks from `cache` (a widget-aware prefix cache) and
/// executing the divergent tail. The prefix is valid while each block's
/// source hash *and* its recorded `widget(name)` reads still match — so a
/// source edit or a widget change re-runs only from the first affected
/// block onward. With `cancel` installed, returns `None` when the flag
/// trips between or within blocks (the coordinator discards the partial
/// result). Without `cache`, every block executes; without `cancel`, it
/// never returns `None`.
fn execute_core(
    blocks: &[Block],
    mut cache: Option<&mut crate::cache::NotebookCache>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    widget_overrides: Option<&BTreeMap<String, WidgetValue>>,
    force_from: Option<usize>,
) -> Option<ExecutionOutcome> {
    use crate::cache::{hash_block_source, CacheEntry, ExecState};
    use std::sync::atomic::Ordering;

    set_plot_context(PlotContext::Notebook);

    // Jail file I/O (see `install_path_jail`). Cleared when this guard drops.
    let _jail = install_path_jail();

    // Widget value table for this render: declared defaults overlaid with
    // any live overrides. Drives both `widget(name)` resolution and the
    // cache's widget-aware validity check.
    let widgets = Arc::new(build_widget_table(blocks, widget_overrides));

    // Per-executable-block hashes for prefix-match against the cache.
    let exec_hashes: Vec<u64> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Code { source, .. } => Some(hash_block_source(source)),
            Block::Mermaid { source, .. } => Some(hash_block_source(source)),
            _ => None,
        })
        .collect();
    let total_blocks = exec_hashes.len();

    // Longest prefix still valid by source hash AND widget reads, then
    // truncate the tail so subsequent `push` calls extend cleanly.
    let valid_k = cache
        .as_ref()
        .map_or(0, |c| c.valid_prefix_widget_aware(&exec_hashes, &widgets));
    // "Run from here" clamps the prefix: block k and the tail re-execute
    // even when their hashes still match. An out-of-range k is a no-op.
    let valid_k = force_from.map_or(valid_k, |k| valid_k.min(k));
    if let Some(c) = cache.as_deref_mut() {
        c.truncate(valid_k);
    }

    // Helper: bring a (possibly restored) evaluator's out-of-band state in
    // line with *this* render — the current widget table and cancel flag.
    // Restored snapshots otherwise carry the table/flag from when they were
    // captured (a prior render), which would make the executed tail read
    // stale widgets or poll a dead cancel flag.
    let refresh = |ev: &mut Evaluator| {
        ev.set_widgets(widgets.clone());
        apply_persistent_cache_permission(ev);
        if let Some(c) = &cancel {
            ev.set_cancel(c.clone());
        }
    };

    let mut ev = Evaluator::new().with_widgets(widgets.clone());
    apply_persistent_cache_permission(&mut ev);
    if let Some(c) = &cancel {
        ev.set_cancel(c.clone());
    }
    // Always start from a clean figure. Cache hits below restore the
    // plot snapshot captured after each cached block, so a scoped
    // re-render still sees `hold` from earlier cells. A previous
    // notebook's `hold on` must not leak into this render.
    reset_figure_for_render();

    let cancelled = || cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed));

    let mut rendered: Vec<Rendered> = Vec::with_capacity(blocks.len());
    let mut exec_idx = 0usize; // counts Code+Mermaid blocks
    let mut exercise_counter = 0usize;
    let mut cached_blocks = 0usize;

    for block in blocks {
        if cancelled() {
            return None;
        }
        match block {
            Block::Markdown(text) => {
                rendered.push(Rendered::Markdown(interpolate_markdown(text, &mut ev)));
            }
            Block::Code { source, directives } => {
                if exec_idx < valid_k {
                    // Cache hit at this position. Reuse the recorded
                    // output and roll live state forward to "after this
                    // block" so subsequent markdown interpolation sees
                    // the same values it would have originally.
                    let entry = cache
                        .as_ref()
                        .expect("valid_k > 0 implies cache present")
                        .get(exec_idx)
                        .expect("valid_k bounded by cache.len()");
                    rendered.push(entry.output.clone());
                    ev = entry.snapshot.restore();
                    refresh(&mut ev);
                    cached_blocks += 1;
                } else {
                    // Cache miss. Actually run the block, recording which
                    // widgets it reads so the entry can be invalidated when
                    // those values change.
                    let _ = ev.take_widget_reads(); // clear stray reads
                    let mut output = run_code_block_capturing(&mut ev, source, directives);
                    // A block that hit the cancel flag mid-execution
                    // surfaces here — abandon the (now-partial) render.
                    if cancelled() {
                        return None;
                    }
                    let reads = ev.take_widget_reads();
                    stamp_widget_reads(&mut output, &reads);
                    rendered.push(output.clone());
                    if let Some(c) = cache.as_deref_mut() {
                        c.push(CacheEntry {
                            block_hash: exec_hashes[exec_idx],
                            output,
                            snapshot: ExecState::capture(&ev),
                            widget_reads: widget_reads_with_values(&reads, &widgets),
                        });
                    }
                }
                exec_idx += 1;
            }
            Block::Mermaid { source, directives } => {
                if exec_idx < valid_k {
                    let entry = cache
                        .as_ref()
                        .expect("valid_k > 0 implies cache present")
                        .get(exec_idx)
                        .expect("valid_k bounded by cache.len()");
                    rendered.push(entry.output.clone());
                    // Mermaid doesn't mutate evaluator/plot/RNG state,
                    // so restoring its snapshot is equivalent to leaving
                    // state alone — but we restore anyway for uniform
                    // semantics with code-block restoration.
                    ev = entry.snapshot.restore();
                    refresh(&mut ev);
                    cached_blocks += 1;
                } else {
                    let MermaidDirectives {
                        hidden,
                        details,
                        caption,
                    } = directives.clone();
                    let output = Rendered::Mermaid {
                        source: source.clone(),
                        hidden,
                        details,
                        caption,
                    };
                    rendered.push(output.clone());
                    if let Some(c) = cache.as_deref_mut() {
                        c.push(CacheEntry {
                            block_hash: exec_hashes[exec_idx],
                            output,
                            snapshot: ExecState::capture(&ev),
                            // Mermaid runs no rlab, so it reads no widgets.
                            widget_reads: BTreeMap::new(),
                        });
                    }
                }
                exec_idx += 1;
            }
            Block::Callout {
                kind,
                title,
                content,
            } => {
                rendered.push(Rendered::Callout {
                    kind: *kind,
                    title: title.clone(),
                    content: interpolate_markdown(content, &mut ev),
                });
            }
            Block::Widget { decl, .. } => {
                rendered.push(render_widget_block(decl, &widgets));
            }
            Block::ExerciseStart => {
                exercise_counter += 1;
                rendered.push(Rendered::ExerciseStart {
                    number: exercise_counter,
                });
            }
            Block::SolutionStart => {
                rendered.push(Rendered::SolutionStart);
            }
        }
    }

    Some(ExecutionOutcome {
        rendered,
        cached_blocks,
        total_blocks,
    })
}

/// Copy read names onto a code block so a later HTML render can link a
/// bar to the figures that block produced. Cache replay clones this
/// output, so the names survive a hit. Values stay on the cache entry.
fn stamp_widget_reads(output: &mut Rendered, reads: &std::collections::BTreeSet<String>) {
    if let Rendered::Code { widget_reads, .. } = output {
        *widget_reads = reads.iter().cloned().collect();
    }
}

/// Pair each read widget name with the value it resolved to this render —
/// the snapshot a cache entry compares against next time to decide whether
/// the block's widget dependencies are unchanged.
fn widget_reads_with_values(
    reads: &std::collections::BTreeSet<String>,
    table: &BTreeMap<String, WidgetValue>,
) -> BTreeMap<String, WidgetValue> {
    reads
        .iter()
        .filter_map(|name| table.get(name).map(|v| (name.clone(), v.clone())))
        .collect()
}

/// Drop figure, savefig, and animation state left by an earlier render.
fn reset_figure_for_render() {
    FIGURE.with(|f| f.borrow_mut().reset());
    clear_notebook_figures();
    clear_notebook_animations();
}

/// Prepare one code block's figure capture.
///
/// `hold off` (the default) clears the axes so this block only shows
/// what it draws. `hold on` keeps the axes so a later `plot` overlays.
/// Returns a fingerprint of the figure as the block starts.
fn begin_figure_block() -> u64 {
    let hold_active = FIGURE.with(|fig| fig.borrow().hold);
    if !hold_active {
        FIGURE.with(|fig| fig.borrow_mut().reset());
    }
    clear_notebook_figures();
    clear_notebook_animations();
    FIGURE.with(|fig| fig.borrow().content_hash())
}

/// Snapshots this block should show.
///
/// `savefig` snapshots win. Otherwise the live figure is emitted only
/// when the block changed it and it still has something to draw — a
/// compute cell under `hold on` does not repeat the previous plot.
fn end_figure_block(before: u64) -> (Vec<FigureState>, Vec<NotebookAnimation>) {
    let mut figures = take_notebook_figures();
    if figures.is_empty() {
        FIGURE.with(|fig| {
            let f = fig.borrow();
            if f.content_hash() != before && f.has_drawable_content() {
                figures.push(f.clone());
            }
        });
    }
    (figures, take_notebook_animations())
}

/// Execute one rustlab code block against an existing evaluator,
/// capturing its full output (text, error, figures, animations) as a
/// `Rendered::Code` ready to splice into a rendered document. Used by
/// both `execute_notebook_internal` (full run) and
/// `execute_notebook_with_cache` (cache miss at this block).
fn run_code_block_capturing(
    ev: &mut Evaluator,
    source: &str,
    directives: &crate::parse::CodeDirectives,
) -> Rendered {
    let before = begin_figure_block();

    rustlab_script::start_capture();
    let error = run_code_block(ev, source);
    let text_output = rustlab_script::stop_capture();

    let (figures, animations) = end_figure_block(before);

    Rendered::Code {
        source: source.to_string(),
        text_output,
        error,
        figures,
        animations,
        hidden: directives.hidden,
        details: directives.details.clone(),
        grid_cols: directives.grid_cols,
        source_open: directives.source_open,
        widget_reads: Vec::new(),
    }
}

/// Execute a parsed notebook, returning rendered blocks.
///
/// Code blocks run in sequence through a shared evaluator (variables
/// persist across blocks). After each code block, the current figure
/// is captured if it has any series data, and any text output (from
/// assignments, `disp()`, `print()`, etc.) is captured via the
/// evaluator's output buffer.
pub fn execute_notebook(blocks: &[Block]) -> Vec<Rendered> {
    execute_notebook_internal(blocks).0
}

/// Like [`execute_notebook`] but cooperatively cancellable and
/// widget-override aware, with **no** prefix cache — every block executes.
/// Returns `None` if `cancel` trips mid-render. Thin wrapper over
/// [`execute_core`]; kept for callers/tests that want a cache-free
/// cancellable run. The interactive server uses [`execute_notebook_scoped`]
/// instead so renders are scoped to changed blocks.
pub fn execute_notebook_cancellable(
    blocks: &[Block],
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    widget_overrides: Option<&BTreeMap<String, WidgetValue>>,
) -> Option<Vec<Rendered>> {
    execute_core(blocks, None, Some(cancel), widget_overrides, None).map(|o| o.rendered)
}

/// Same as `execute_notebook` but also returns the final evaluator so
/// the cache layer can capture end-state without a wasteful replay.
/// Kept private because most callers don't care about the evaluator
/// handle.
fn execute_notebook_internal(blocks: &[Block]) -> (Vec<Rendered>, Evaluator) {
    // Suppress TUI plot rendering — notebook captures FigureState directly.
    // PlotContext::Notebook is sticky: figure() calls cannot override it.
    set_plot_context(PlotContext::Notebook);

    let _jail = install_path_jail();

    let widgets = Arc::new(build_widget_table(blocks, None));
    let mut ev = Evaluator::new().with_widgets(widgets.clone());
    apply_persistent_cache_permission(&mut ev);
    // A previous notebook in this process must not leave `hold on`.
    reset_figure_for_render();
    let mut rendered = Vec::with_capacity(blocks.len());
    let mut exercise_counter = 0usize;

    for block in blocks {
        match block {
            Block::Markdown(text) => {
                let interpolated = interpolate_markdown(text, &mut ev);
                rendered.push(Rendered::Markdown(interpolated));
            }
            Block::Code { source, directives } => {
                let _ = ev.take_widget_reads();
                let mut output = run_code_block_capturing(&mut ev, source, directives);
                let reads = ev.take_widget_reads();
                stamp_widget_reads(&mut output, &reads);
                rendered.push(output);
            }
            Block::Mermaid { source, directives } => {
                let MermaidDirectives {
                    hidden,
                    details,
                    caption,
                } = directives.clone();
                rendered.push(Rendered::Mermaid {
                    source: source.clone(),
                    hidden,
                    details,
                    caption,
                });
            }
            Block::Callout {
                kind,
                title,
                content,
            } => {
                let interpolated = interpolate_markdown(content, &mut ev);
                rendered.push(Rendered::Callout {
                    kind: *kind,
                    title: title.clone(),
                    content: interpolated,
                });
            }
            Block::Widget { decl, .. } => {
                rendered.push(render_widget_block(decl, &widgets));
            }
            Block::ExerciseStart => {
                exercise_counter += 1;
                rendered.push(Rendered::ExerciseStart {
                    number: exercise_counter,
                });
            }
            Block::SolutionStart => {
                rendered.push(Rendered::SolutionStart);
            }
        }
    }

    (rendered, ev)
}

/// Run a code block through the evaluator. Returns `Some(error_message)` on failure.
fn run_code_block(ev: &mut Evaluator, source: &str) -> Option<String> {
    let tokens = match rustlab_script::lexer::tokenize(source) {
        Ok(t) => t,
        Err(e) => return Some(format!("{e}")),
    };
    let stmts = match rustlab_script::parser::parse(tokens) {
        Ok(s) => s,
        Err(e) => return Some(format!("{e}")),
    };
    for stmt in &stmts {
        if let Err(e) = ev.exec_stmt(stmt) {
            return Some(format!("{e}"));
        }
    }
    None
}

/// Interpolate `${expr}` and `${expr:format}` templates in markdown text.
///
/// - `${x}` evaluates expression `x` and inserts its Display representation
/// - `${x:%,.2f}` evaluates `x` and formats it with sprintf
/// - When `${expr}` is encountered inside an already-open `$...$` inline-math
///   span, the value is emitted plain (no extra `$`), so the surrounding
///   `$<math> ${expr}$` source becomes `$<math> <value>$`.
/// - When `${expr}$` appears in plain text (no math span open), the trailing
///   `$` is consumed and the value is wrapped: output `$<value>$`. This keeps
///   the source pattern Obsidian-compatible while producing valid math.
/// - `\${...}` produces literal `${...}` (drops the backslash, escapes interp).
/// - `\$` (any other follower) passes through verbatim and does *not* toggle
///   inline-math state — this is the standard markdown escape for currency.
/// - If the expression errors, inserts `<ERROR: message>`
fn interpolate_markdown(md: &str, ev: &mut Evaluator) -> String {
    // Fast path: no templates
    if !md.contains("${") {
        return md.to_string();
    }

    let chars: Vec<char> = md.chars().collect();
    let mut result = String::with_capacity(md.len());
    let mut i = 0;
    // Tracks open `$...$` inline-math spans so `${expr}$` can decide whether
    // to wrap (plain text) or stay bare (already inside math). Best-effort —
    // ignores `$` inside code spans, which is the rare edge case.
    let mut in_math = false;

    while i < chars.len() {
        match &chars[i..] {
            // `\${` → literal `${` (escapes interpolation). No math toggle.
            ['\\', '$', '{', ..] => {
                result.push_str("${");
                i += 3;
            }
            // `\$X` → verbatim `\$` (markdown's currency escape). No toggle.
            ['\\', '$', ..] => {
                result.push_str("\\$");
                i += 2;
            }
            // `${...}` interpolation, optionally with math-wrap shorthand.
            ['$', '{', ..] => match consume_interp(&chars, i, in_math, ev) {
                Some((text, next)) => {
                    result.push_str(&text);
                    i = next;
                }
                None => {
                    // Unmatched `}` — emit the rest verbatim and stop.
                    result.extend(&chars[i..]);
                    break;
                }
            },
            // `$$` display-math fences pass through without toggling.
            ['$', '$', ..] => {
                result.push_str("$$");
                i += 2;
            }
            // Plain `$` toggles inline-math state.
            ['$', ..] => {
                in_math = !in_math;
                result.push('$');
                i += 1;
            }
            [c, ..] => {
                result.push(*c);
                i += 1;
            }
            [] => break,
        }
    }
    result
}

/// Consume `${expr}` (and an optional math-wrap trailing `$`) starting at
/// `i`, where `chars[i..i+2] == ['$', '{']`. Returns the substituted text and
/// the index just past what was consumed, or `None` if the closing `}` is
/// missing (caller should bail out).
fn consume_interp(
    chars: &[char],
    i: usize,
    in_math: bool,
    ev: &mut Evaluator,
) -> Option<(String, usize)> {
    let inner_start = i + 2;
    let close = find_close_brace(chars, inner_start)?;
    let inner: String = chars[inner_start..close].iter().collect();
    let mut next = close + 1;

    // Math-wrap when followed by a single `$` (not `$$` or `${...}`) and we
    // aren't already inside an open math span.
    let trailing_dollar =
        chars.get(next) == Some(&'$') && !matches!(chars.get(next + 1), Some('$' | '{'));
    let math_wrap = !in_math && trailing_dollar;

    let (expr_str, fmt_spec) = split_expr_format(&inner);
    let value = eval_template_expr(ev, expr_str, fmt_spec);
    let text = if math_wrap {
        next += 1; // consume trailing `$`
        format!("${value}$")
    } else {
        value
    };
    Some((text, next))
}

/// Find the matching `}` for a `${` opener, scanning from `start`. Tracks
/// nested `{` so embedded blocks (e.g. function bodies) don't close early.
fn find_close_brace(chars: &[char], start: usize) -> Option<usize> {
    let mut depth = 1usize;
    for (offset, &c) in chars[start..].iter().enumerate() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// Split `expr:format` into expression and optional format spec.
/// A colon inside parentheses is not treated as a separator.
fn split_expr_format(s: &str) -> (&str, Option<&str>) {
    let mut depth = 0;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ':' if depth == 0 => {
                return (&s[..i], Some(&s[i + 1..]));
            }
            _ => {}
        }
    }
    (s, None)
}

/// Evaluate a template expression and format the result.
fn eval_template_expr(ev: &mut Evaluator, expr: &str, fmt: Option<&str>) -> String {
    let expr = expr.trim();
    if expr.is_empty() {
        return "<ERROR: empty expression>".to_string();
    }

    // Wrap as assignment: __nb_interp__ = (expr);
    let code = format!("__nb_interp__ = ({expr});");
    if let Some(err_msg) = run_code_block(ev, &code) {
        return format!("<ERROR: {err_msg}>");
    }

    let value = match ev.get("__nb_interp__") {
        Some(v) => v.clone(),
        None => return "<ERROR: expression produced no value>".to_string(),
    };
    ev.remove("__nb_interp__");

    match fmt {
        None => format!("{value}"),
        Some(spec) => {
            // Use sprintf via the evaluator for format specs
            let fmt_code = format!("__nb_interp__ = sprintf(\"{spec}\", __nb_fmt_val__);");
            // Temporarily insert the value
            ev.set("__nb_fmt_val__", value.clone());
            if let Some(err_msg) = run_code_block(ev, &fmt_code) {
                ev.remove("__nb_fmt_val__");
                ev.remove("__nb_interp__");
                return format!("<ERROR: format: {err_msg}>");
            }
            let result = match ev.get("__nb_interp__") {
                Some(rustlab_script::Value::Str(s)) => s.clone(),
                Some(v) => format!("{v}"),
                None => "<ERROR: format produced no value>".to_string(),
            };
            ev.remove("__nb_interp__");
            ev.remove("__nb_fmt_val__");
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustlab_script::Evaluator;

    fn make_ev(code: &str) -> Evaluator {
        let mut ev = Evaluator::new();
        if !code.is_empty() {
            let tokens = rustlab_script::lexer::tokenize(code).unwrap();
            let stmts = rustlab_script::parser::parse(tokens).unwrap();
            for stmt in &stmts {
                ev.exec_stmt(stmt).unwrap();
            }
        }
        ev
    }

    #[test]
    fn interp_basic_var() {
        let mut ev = make_ev("x = 42;");
        let result = interpolate_markdown("The answer is ${x}.", &mut ev);
        assert_eq!(result, "The answer is 42.");
    }

    #[test]
    fn interp_expression() {
        let mut ev = make_ev("");
        let result = interpolate_markdown("Sum: ${1 + 2}.", &mut ev);
        assert_eq!(result, "Sum: 3.");
    }

    #[test]
    fn interp_format_spec() {
        let mut ev = make_ev("total = 1234567.89;");
        let result = interpolate_markdown("Total: ${total:%,.2f}", &mut ev);
        assert_eq!(result, "Total: 1,234,567.89");
    }

    #[test]
    fn interp_negative_zero() {
        let mut ev = make_ev("z = -0; c = conj(1 + 0j);");
        let result = interpolate_markdown("${z} ${c} ${z:%g} ${z:%.1f}", &mut ev);
        assert_eq!(result, "0 1+0j -0 -0.0");
    }

    #[test]
    fn interp_escape() {
        let mut ev = make_ev("");
        let result = interpolate_markdown("Price: \\${100}", &mut ev);
        assert_eq!(result, "Price: ${100}");
    }

    #[test]
    fn interp_undefined_var() {
        let mut ev = make_ev("");
        let result = interpolate_markdown("Value: ${undefined_var}", &mut ev);
        assert!(result.contains("<ERROR:"));
    }

    #[test]
    fn interp_multiple() {
        let mut ev = make_ev("a = 1; b = 2;");
        let result = interpolate_markdown("${a} and ${b}", &mut ev);
        assert_eq!(result, "1 and 2");
    }

    #[test]
    fn interp_no_templates() {
        let mut ev = make_ev("");
        let input = "Just plain markdown with no templates.";
        let result = interpolate_markdown(input, &mut ev);
        assert_eq!(result, input);
    }

    #[test]
    fn interp_string_value() {
        let mut ev = make_ev("name = 'world';");
        let result = interpolate_markdown("Hello ${name}!", &mut ev);
        assert_eq!(result, "Hello world!");
    }

    #[test]
    fn interp_empty_expr() {
        let mut ev = make_ev("");
        let result = interpolate_markdown("Bad: ${}", &mut ev);
        assert!(result.contains("<ERROR:"));
    }

    #[test]
    fn interp_math_wrap_consumes_trailing_dollar() {
        let mut ev = make_ev("v = 0.839;");
        let result = interpolate_markdown("gets ${v:%.3f}$ of the mass", &mut ev);
        assert_eq!(result, "gets $0.839$ of the mass");
    }

    #[test]
    fn interp_math_wrap_skipped_for_double_dollar() {
        let mut ev = make_ev("x = 1;");
        // `${x}$$` — display-math `$$` follows; do not steal the first `$`.
        let result = interpolate_markdown("${x}$$y$$", &mut ev);
        assert_eq!(result, "1$$y$$");
    }

    #[test]
    fn interp_math_wrap_skipped_for_adjacent_interpolation() {
        let mut ev = make_ev("a = 1; b = 2;");
        // `${a}${b}$` — adjacent interpolation; only the second one math-wraps.
        let result = interpolate_markdown("${a}${b}$", &mut ev);
        assert_eq!(result, "1$2$");
    }

    #[test]
    fn interp_inside_open_math_does_not_double_wrap() {
        // `$X = ${v}$` — the value is inside an already-open math span;
        // emit bare and let the trailing `$` close the span: `$X = 0.500$`.
        let mut ev = make_ev("v = 0.5;");
        let result = interpolate_markdown("$X = ${v:%.3f}$ next", &mut ev);
        assert_eq!(result, "$X = 0.500$ next");
    }

    #[test]
    fn interp_after_closed_math_wraps() {
        // After `$X$` math closes, a later `${v}$` is in plain text and wraps.
        let mut ev = make_ev("v = 7;");
        let result = interpolate_markdown("$X$ then ${v}$ done", &mut ev);
        assert_eq!(result, "$X$ then $7$ done");
    }

    // Regression cases lifted from rustlab_llm/notebooks/. Each previously
    // produced a broken `$<value>$` or stray `$` somewhere in the output;
    // they pin the interpolator's behavior so the bugs can't quietly return.

    #[test]
    fn interp_regression_geq_value_dash() {
        // `is now $\geq ${v}$ — no more` (lesson 05). The `\geq` requires the
        // value to stay inside the math span; trailing `$` closes it.
        let mut ev = make_ev("v = 0.333;");
        let result = interpolate_markdown(r"is now $\geq ${v:%.3f}$ — no more", &mut ev);
        assert_eq!(result, r"is now $\geq 0.333$ — no more");
    }

    #[test]
    fn interp_regression_alternating_math_spans() {
        // `$H(a) = ${a}$ bits, $H(b) = ${b}$ bits` (lesson 05). Each
        // `$...${expr}$` is its own balanced math span.
        let mut ev = make_ev("a = 0.0; b = 1.0;");
        let result =
            interpolate_markdown("$H(a) = ${a:%.3f}$ bits, $H(b) = ${b:%.3f}$ bits", &mut ev);
        assert_eq!(result, "$H(a) = 0.000$ bits, $H(b) = 1.000$ bits");
    }

    #[test]
    fn interp_regression_multiple_values_one_math_span() {
        // `$3 \cdot ${a} \cdot ${b} = ${c}$` (lesson 08, post-fix). All
        // substitutions stay inside one math span — no extra `$` per value.
        let mut ev = make_ev("a = 6; b = 4; c = 72;");
        let result = interpolate_markdown(r"$3 \cdot ${a} \cdot ${b} = ${c}$", &mut ev);
        assert_eq!(result, r"$3 \cdot 6 \cdot 4 = 72$");
    }

    #[test]
    fn interp_regression_two_wraps_in_one_sentence() {
        // `gets ${a}$ ... only ${b}$ —` (lesson 02). Two independent
        // plain-text math-wraps in one sentence, both must produce `$v$`.
        let mut ev = make_ev("a = 0.839; b = 0.423;");
        let result = interpolate_markdown(
            "gets ${a:%.3f}$ of the mass; only ${b:%.3f}$ — flat",
            &mut ev,
        );
        assert_eq!(result, "gets $0.839$ of the mass; only $0.423$ — flat");
    }

    // ─── Currency / `\$` escape ─────────────────────────────────────────

    #[test]
    fn interp_escaped_dollar_passthrough() {
        // `\$5` is the markdown-standard escape for a literal `$`. It must
        // pass through verbatim so the downstream renderer (and GitHub /
        // Obsidian) see the escape and emit a literal `$`.
        let mut ev = make_ev("");
        let result = interpolate_markdown(r"costs \$5 today", &mut ev);
        assert_eq!(result, r"costs \$5 today");
    }

    #[test]
    fn interp_escaped_dollar_does_not_toggle_math() {
        // `\$5 plus ${tax}$ tip` — the `\$5` must NOT flip `in_math`,
        // otherwise the later `${tax}$` would think it's inside an open
        // math span and skip the wrap.
        let mut ev = make_ev("tax = 1;");
        let result = interpolate_markdown(r"costs \$5 plus ${tax}$ tip", &mut ev);
        assert_eq!(result, r"costs \$5 plus $1$ tip");
    }

    #[test]
    fn interp_currency_without_escape_passthrough() {
        // Bare `$5` (no escape) in plain text — the fast path returns
        // unchanged when there's no `${`. We rely on GitHub / Obsidian's
        // own currency heuristics to render it as literal.
        let mut ev = make_ev("");
        let result = interpolate_markdown("paid $5 yesterday", &mut ev);
        assert_eq!(result, "paid $5 yesterday");
    }

    #[test]
    fn interp_escaped_dollar_brace_still_escapes_interpolation() {
        // The pre-existing escape `\${...}` → literal `${...}` keeps working.
        let mut ev = make_ev("x = 99;");
        let result = interpolate_markdown(r"price tag \${100} not ${x}", &mut ev);
        assert_eq!(result, "price tag ${100} not 99");
    }

    #[test]
    fn interp_balanced_dollars_invariant() {
        // For every regression pattern, the count of `$` in the output must
        // be even — i.e. all math spans paired. This catches the whole class
        // of "stray `$`" bugs even if a new bad pattern appears.
        let mut ev = make_ev("a = 1; b = 2; c = 3; v = 0.5;");
        let inputs = [
            "gets ${v:%.3f}$ of mass",
            r"$\geq ${v:%.3f}$ — text",
            "$H(a) = ${a}$ bits, $H(b) = ${b}$ bits",
            r"$3 \cdot ${a} \cdot ${b} = ${c}$",
            "${a}, ${b}, ${c}.", // plain-text list, no `$`
            "no templates here",
            r"$X = ${v}$. Next $Y = ${b}$.",
            "${a}$ and ${b}$",
            // Currency cases — `\$` escapes for literal `$`, mixed with interp.
            r"costs \$5 plus ${a}$ tax",
            r"\$${a} bill",                   // \$ then interp at start
            r"prices range \$10–\$20 always", // pure currency, no interp
        ];
        for input in inputs {
            let out = interpolate_markdown(input, &mut ev);
            // Count only un-escaped `$` — those are math delimiters. `\$`
            // is a literal currency symbol and shouldn't affect balance.
            let dollars = count_unescaped_dollars(&out);
            assert!(
                dollars % 2 == 0,
                "unbalanced `$` in output of {input:?}: {out:?} ({dollars} dollars)"
            );
        }
    }

    fn count_unescaped_dollars(s: &str) -> usize {
        let bytes = s.as_bytes();
        let mut n = 0;
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() && bytes[i + 1] == b'$' {
                i += 2;
            } else {
                if bytes[i] == b'$' {
                    n += 1;
                }
                i += 1;
            }
        }
        n
    }

    #[test]
    fn interp_regression_value_inside_math_followed_by_period() {
        // `: $\max| ... | = ${v:%.2e}$. Next sentence.` — value lives inside
        // an open math span and the trailing `$` closes it before a period.
        let mut ev = make_ev("v = 0.01;");
        let result = interpolate_markdown(r"diff: $\max|x| = ${v:%.2e}$. Next.", &mut ev);
        assert_eq!(result, r"diff: $\max|x| = 1.00e-02$. Next.");
    }

    // ─── Notebook figure capture ──────────────────────────────────────────

    /// Run `f` with the process cwd inside a fresh temp directory, holding
    /// the render lock so no concurrent render moves cwd underneath us.
    /// The path jail installed by `execute_notebook` is the cwd at
    /// execute time, so `savefig("name.svg")` lands in the temp dir and
    /// disappears with it — no absolute `/tmp` paths (rejected by the
    /// jail) and no litter in the crate directory.
    fn in_temp_cwd<T>(f: impl FnOnce() -> T) -> T {
        let _cwd = crate::CwdGuard::new();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        f()
    }

    /// `disp` of a `uint64` must keep every digit. `f64` rounds
    /// `2^64-1` to `18446744073709552000`.
    #[test]
    fn notebook_disp_of_uint64_max_is_exact() {
        let blocks = vec![Block::Code {
            source: "disp(uint64(0xFFFFFFFFFFFFFFFF))\ndisp(int32([1, 2, 3, -4]))".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code {
                text_output, error, ..
            } => {
                assert!(error.is_none(), "{error:?}");
                assert!(
                    text_output.contains("18446744073709551615"),
                    "{text_output}"
                );
                assert!(
                    !text_output.contains("18446744073709552000"),
                    "{text_output}"
                );
                assert!(
                    text_output.contains("(int32)") && text_output.contains("  1  2  3  -4"),
                    "{text_output}"
                );
            }
            other => panic!("expected a code block, got {other:?}"),
        }
    }

    /// Multiple `savefig()` calls in a single block produce separate snapshots.
    #[test]
    fn notebook_captures_every_savefig_in_block() {
        let src = "x = 0:10; plot(x, sin(x)); savefig('figs_a.svg'); \
                   plot(x, cos(x)); savefig('figs_b.svg');"
            .to_string();
        let blocks = vec![Block::Code {
            source: src,
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = in_temp_cwd(|| execute_notebook(&blocks));
        match &rendered[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert_eq!(
                    figures.len(),
                    2,
                    "expected two snapshots, got {}",
                    figures.len()
                );
            }
            _ => panic!("expected Code block"),
        }
    }

    /// A block that plots but never calls savefig still yields exactly one
    /// figure (the final state) — the pre-fix behavior for unsaved plots.
    #[test]
    fn notebook_captures_final_figure_without_savefig() {
        let src = "x = 0:5; plot(x, x);".to_string();
        let blocks = vec![Block::Code {
            source: src,
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert_eq!(figures.len(), 1);
            }
            _ => panic!("expected Code block"),
        }
    }

    /// Notebook mode suppresses assignment echo; only `print()` and bare
    /// expressions contribute to text output.
    #[test]
    fn notebook_suppresses_assignment_echo() {
        let blocks = vec![Block::Code {
            source: "x = 42\ny = [1, 2, 3]\nprint('hello')\n".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code {
                text_output, error, ..
            } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert!(
                    !text_output.contains("x ="),
                    "assignment echo leaked: {text_output:?}"
                );
                assert!(
                    !text_output.contains("y ="),
                    "assignment echo leaked: {text_output:?}"
                );
                assert!(
                    text_output.contains("hello"),
                    "print output missing: {text_output:?}"
                );
            }
            _ => panic!("expected Code block"),
        }
    }

    /// A bare expression (no `=`) still produces visible output in notebook mode.
    #[test]
    fn notebook_shows_bare_expression_output() {
        let blocks = vec![Block::Code {
            source: "1 + 2\n".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code { text_output, .. } => {
                assert!(
                    text_output.contains('3'),
                    "bare expression not shown: {text_output:?}"
                );
            }
            _ => panic!("expected Code block"),
        }
    }

    /// A block with no plotting and no savefig produces zero figures.
    #[test]
    fn notebook_no_plot_yields_no_figures() {
        let blocks = vec![Block::Code {
            source: "x = 42;".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code { figures, .. } => assert!(figures.is_empty()),
            _ => panic!("expected Code block"),
        }
    }

    /// Regression: `figure()` with no args used to call `default_new_output()`,
    /// which returned `Terminal` and overwrote the notebook's `Html`
    /// suppression — every subsequent plot then entered the ratatui alt
    /// screen and blocked on a keypress. `PlotContext::Notebook` makes the
    /// suppression sticky so `figure()` cannot break it.
    #[test]
    fn notebook_figure_call_does_not_override_suppression() {
        let blocks = vec![Block::Code {
            source: "x = 0:10; figure(); plot(x, sin(x));".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert_eq!(figures.len(), 1);
            }
            _ => panic!("expected Code block"),
        }
        assert_eq!(
            rustlab_plot::plot_context(),
            PlotContext::Notebook,
            "PlotContext must remain Notebook after figure()"
        );
        assert!(
            matches!(
                rustlab_plot::current_figure_output(),
                rustlab_plot::FigureOutput::Html(_)
            ),
            "current figure output must be Html(_), got {:?}",
            rustlab_plot::current_figure_output()
        );
    }

    /// Regression: `imagesc()` in a notebook block must not enter the
    /// ratatui alternate screen or block on keypress. If the early-return
    /// guard in `render_heatmap_tui` regresses, this test hangs the suite.
    #[test]
    fn notebook_imagesc_does_not_block() {
        let blocks = vec![Block::Code {
            source: "A = [1 2 3; 4 5 6; 7 8 9]; imagesc(A);".to_string(),
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = execute_notebook(&blocks);
        match &rendered[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert_eq!(figures.len(), 1, "expected one heatmap snapshot");
            }
            _ => panic!("expected Code block"),
        }
    }

    /// A pre-tripped cancel flag aborts the render → `None`.
    #[test]
    fn cancellable_returns_none_when_pretripped() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let cancel = Arc::new(AtomicBool::new(true));
        let blocks = crate::parse::parse_notebook("# Title\n\n```rustlab\n1+1\n```\n");
        assert!(execute_notebook_cancellable(&blocks, cancel, None).is_none());
    }

    /// Without cancellation the cancellable path renders normally.
    #[test]
    fn cancellable_completes_when_not_cancelled() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let cancel = Arc::new(AtomicBool::new(false));
        let blocks = crate::parse::parse_notebook("# Title\n\nprose\n\n```rustlab\n2+3\n```\n");
        let rendered = execute_notebook_cancellable(&blocks, cancel, None).expect("not cancelled");
        // Markdown + code block present.
        assert!(rendered.iter().any(|r| matches!(r, Rendered::Markdown(_))));
        assert!(rendered.iter().any(|r| matches!(r, Rendered::Code { .. })));
    }

    /// A long script-level loop is interrupted when the flag flips
    /// mid-execution (proves the evaluator polls the flag, not just the
    /// per-block boundary check).
    #[test]
    fn cancellable_interrupts_long_loop_midflight() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let cancel = Arc::new(AtomicBool::new(false));
        let trip = cancel.clone();
        let h = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            trip.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        let blocks = crate::parse::parse_notebook("```rustlab\nwhile true; end;\n```\n");
        let start = std::time::Instant::now();
        let result = execute_notebook_cancellable(&blocks, cancel, None);
        h.join().unwrap();
        assert!(result.is_none(), "infinite loop should have been cancelled");
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "took too long"
        );
    }

    /// Drive the scoped (server) path with a cache and an optional
    /// force-run index.
    fn drive_scoped(
        source: &str,
        cache: &mut crate::cache::NotebookCache,
        force_from: Option<usize>,
    ) -> ExecutionOutcome {
        use std::sync::atomic::AtomicBool;
        use std::sync::Arc;
        let blocks = crate::parse::parse_notebook(source);
        let never = Arc::new(AtomicBool::new(false));
        execute_notebook_scoped(&blocks, cache, never, None, force_from).expect("not cancelled")
    }

    /// Overwrite every cached code output with a sentinel so a replayed
    /// entry is distinguishable from a re-executed one.
    fn tamper_cache(cache: &mut crate::cache::NotebookCache) {
        for entry in cache.entries.iter_mut() {
            if let Rendered::Code { text_output, .. } = &mut entry.output {
                *text_output = "SENTINEL_TAMPERED".to_string();
            }
        }
    }

    fn code_outputs(outcome: &ExecutionOutcome) -> Vec<String> {
        outcome
            .rendered
            .iter()
            .filter_map(|r| match r {
                Rendered::Code { text_output, .. } => Some(text_output.clone()),
                _ => None,
            })
            .collect()
    }

    const FORCE_SRC: &str = "```rustlab\nprint(10)\n```\n\n```rustlab\nprint(20)\n```\n";

    /// `force_from: Some(k)` re-executes block k and the tail even when
    /// nothing changed; blocks before k still replay from cache.
    #[test]
    fn force_from_reexecutes_unchanged_tail_only() {
        let mut cache = crate::cache::NotebookCache::default();
        drive_scoped(FORCE_SRC, &mut cache, None);
        tamper_cache(&mut cache);

        let outcome = drive_scoped(FORCE_SRC, &mut cache, Some(1));
        assert_eq!(outcome.cached_blocks, 1, "block 0 replays, block 1 forced");
        let outs = code_outputs(&outcome);
        assert_eq!(outs[0], "SENTINEL_TAMPERED", "block 0 must come from cache");
        assert!(
            outs[1].contains("20"),
            "block 1 must have re-executed, got {:?}",
            outs[1]
        );
    }

    /// `force_from: Some(0)` re-runs the whole notebook.
    #[test]
    fn force_from_zero_reruns_everything() {
        let mut cache = crate::cache::NotebookCache::default();
        drive_scoped(FORCE_SRC, &mut cache, None);
        tamper_cache(&mut cache);

        let outcome = drive_scoped(FORCE_SRC, &mut cache, Some(0));
        assert_eq!(outcome.cached_blocks, 0, "everything re-executes");
        assert!(
            code_outputs(&outcome)
                .iter()
                .all(|o| !o.contains("SENTINEL")),
            "no cached output may survive a force-from-0"
        );
    }

    /// An out-of-range force index clamps to the valid prefix — i.e. a
    /// full cache hit, identical to a plain re-render.
    #[test]
    fn force_from_out_of_range_is_a_noop() {
        let mut cache = crate::cache::NotebookCache::default();
        drive_scoped(FORCE_SRC, &mut cache, None);
        tamper_cache(&mut cache);

        let outcome = drive_scoped(FORCE_SRC, &mut cache, Some(99));
        assert_eq!(
            outcome.cached_blocks, 2,
            "full hit — force index past the end"
        );
        assert!(
            code_outputs(&outcome)
                .iter()
                .all(|o| o == "SENTINEL_TAMPERED"),
            "every block must replay from cache"
        );
    }

    /// The forced tail re-caches: a follow-up plain render is a full hit
    /// against the *new* entries.
    #[test]
    fn force_from_recaches_the_tail() {
        let mut cache = crate::cache::NotebookCache::default();
        drive_scoped(FORCE_SRC, &mut cache, None);
        tamper_cache(&mut cache);
        drive_scoped(FORCE_SRC, &mut cache, Some(0));

        let outcome = drive_scoped(FORCE_SRC, &mut cache, None);
        assert_eq!(outcome.cached_blocks, 2);
        assert!(
            code_outputs(&outcome)
                .iter()
                .all(|o| !o.contains("SENTINEL")),
            "forced run must have replaced the tampered entries"
        );
    }

    /// Mermaid blocks pass through to `Rendered::Mermaid` with no
    /// evaluator interaction.
    #[test]
    fn notebook_mermaid_passthrough() {
        use crate::parse::MermaidDirectives;
        let blocks = vec![Block::Mermaid {
            source: "flowchart LR\nA-->B".to_string(),
            directives: MermaidDirectives {
                hidden: false,
                details: Some("Arch".into()),
                caption: Some("Overview".into()),
            },
        }];
        let rendered = execute_notebook(&blocks);
        assert_eq!(rendered.len(), 1);
        match &rendered[0] {
            Rendered::Mermaid {
                source,
                hidden,
                details,
                caption,
            } => {
                assert_eq!(source, "flowchart LR\nA-->B");
                assert!(!hidden);
                assert_eq!(details.as_deref(), Some("Arch"));
                assert_eq!(caption.as_deref(), Some("Overview"));
            }
            _ => panic!("expected Mermaid"),
        }
    }

    /// Regression: multiple `figure()` calls in one block must not break
    /// suppression. Without explicit `savefig()` between them only the
    /// final figure is captured (existing contract), but the block must
    /// complete cleanly with no terminal leak — if suppression broke,
    /// the second `plot()` would block on a keypress.
    #[test]
    fn notebook_multiple_figures_in_block() {
        let src = "figure(); plot(1:5); savefig('multi_a.svg'); \
                   figure(); plot(1:5, (1:5).^2); savefig('multi_b.svg');"
            .to_string();
        let blocks = vec![Block::Code {
            source: src,
            directives: crate::parse::CodeDirectives::default(),
        }];
        let rendered = in_temp_cwd(|| execute_notebook(&blocks));
        match &rendered[0] {
            Rendered::Code {
                figures,
                text_output,
                error,
                ..
            } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                assert_eq!(
                    figures.len(),
                    2,
                    "expected two figure snapshots, got {}",
                    figures.len()
                );
                assert!(
                    text_output.trim().is_empty(),
                    "no terminal output should leak: {text_output:?}"
                );
            }
            _ => panic!("expected Code block"),
        }
    }

    fn code_blocks(rendered: &[Rendered]) -> Vec<&Rendered> {
        rendered
            .iter()
            .filter(|r| matches!(r, Rendered::Code { .. }))
            .collect()
    }

    fn series_len(block: &Rendered) -> usize {
        match block {
            Rendered::Code { figures, .. } => figures
                .first()
                .map(|f| f.subplots.iter().map(|s| s.series.len()).sum())
                .unwrap_or(0),
            _ => panic!("expected Code block"),
        }
    }

    /// `hold on` keeps the axes for a later plot, but a cell that does
    /// not touch the figure does not emit a copy of it.
    #[test]
    fn hold_on_compute_cell_does_not_repeat_the_plot() {
        let src = "\
```rustlab
x = 0:3
plot(x)
hold on
```

```rustlab
y = 1 + 1
print(y)
```

```rustlab
plot(x + 1)
```
";
        let rendered = execute_notebook(&crate::parse::parse_notebook(src));
        let cells = code_blocks(&rendered);
        assert_eq!(cells.len(), 3);
        match cells[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                assert_eq!(figures.len(), 1);
                assert!(figures[0].hold);
                assert_eq!(series_len(cells[0]), 1);
            }
            _ => unreachable!(),
        }
        match cells[1] {
            Rendered::Code {
                figures,
                text_output,
                error,
                ..
            } => {
                assert!(error.is_none(), "{error:?}");
                assert!(figures.is_empty(), "compute cell repeated the held plot");
                assert!(text_output.contains('2'), "{text_output:?}");
            }
            _ => unreachable!(),
        }
        match cells[2] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                assert_eq!(figures.len(), 1);
                assert_eq!(series_len(cells[2]), 2, "later plot must overlay");
            }
            _ => unreachable!(),
        }
    }

    /// `hold off` clears the axes before the next cell, so a following
    /// compute cell has nothing to emit.
    #[test]
    fn hold_off_then_compute_cell_emits_nothing() {
        let src = "\
```rustlab
x = 0:3
plot(x)
hold off
```

```rustlab
print(1)
```
";
        let rendered = execute_notebook(&crate::parse::parse_notebook(src));
        let cells = code_blocks(&rendered);
        match cells[0] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                assert_eq!(figures.len(), 1);
            }
            _ => unreachable!(),
        }
        match cells[1] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                assert!(figures.is_empty());
            }
            _ => unreachable!(),
        }
    }

    /// A title written onto a held figure is a real change and still emits.
    #[test]
    fn title_under_hold_still_emits() {
        let src = "\
```rustlab
plot(0:3)
hold on
```

```rustlab
title(\"later\")
```
";
        let rendered = execute_notebook(&crate::parse::parse_notebook(src));
        let cells = code_blocks(&rendered);
        match cells[1] {
            Rendered::Code { figures, error, .. } => {
                assert!(error.is_none(), "{error:?}");
                assert_eq!(figures.len(), 1);
                assert_eq!(figures[0].subplots[0].title, "later");
                assert_eq!(figures[0].subplots[0].series.len(), 1);
            }
            _ => unreachable!(),
        }
    }

    /// Editing the compute cell re-runs from there. The cached plot cell
    /// stays, and the edited cell still does not grow a figure.
    #[test]
    fn scoped_rerender_of_compute_cell_stays_figure_free() {
        let src = "\
```rustlab
x = 0:3
plot(x)
hold on
```

```rustlab
y = 1 + 1
print(y)
```

```rustlab
plot(x + 1)
```
";
        let mut cache = crate::cache::NotebookCache::default();
        drive_scoped(src, &mut cache, None);
        let edited = src.replace("print(y)", "print(y + 1)");
        let outcome = drive_scoped(&edited, &mut cache, None);
        assert_eq!(outcome.cached_blocks, 1, "the plot cell stays cached");
        let cells = code_blocks(&outcome.rendered);
        match cells[1] {
            Rendered::Code {
                figures,
                text_output,
                ..
            } => {
                assert!(figures.is_empty());
                assert!(text_output.contains('3'), "{text_output:?}");
            }
            _ => unreachable!(),
        }
        assert_eq!(series_len(cells[2]), 2);
    }

    /// Each notebook render starts from a reset figure. A later
    /// compute-only notebook does not inherit `hold on`.
    #[test]
    fn later_notebook_does_not_inherit_hold() {
        let plotting = crate::parse::parse_notebook("```rustlab\nplot(0:3)\nhold on\n```\n");
        let first = execute_notebook(&plotting);
        assert_eq!(series_len(&code_blocks(&first)[0]), 1);

        let quiet = crate::parse::parse_notebook("```rustlab\nprint(7)\n```\n");
        let second = execute_notebook(&quiet);
        match &code_blocks(&second)[0] {
            Rendered::Code {
                figures,
                text_output,
                error,
                ..
            } => {
                assert!(error.is_none(), "{error:?}");
                assert!(
                    figures.is_empty(),
                    "held figure leaked into the next notebook"
                );
                assert!(text_output.contains('7'), "{text_output:?}");
            }
            _ => unreachable!(),
        }
    }
}
