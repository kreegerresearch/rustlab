# rustlab-notebook

Render Markdown notebooks with executable rustlab code blocks into HTML
reports, LaTeX documents, PDFs, or GitHub-friendly Markdown with inline
SVG plots.

## Quick Start — Obsidian users

If you want a live notebook experience inside Obsidian — author in
Editing view, switch to Reading view, see plots and text update on
save — here's the shortest path:

### Single-file layout (one `.md` per notebook, simplest)

```
rustlab-notebook watch ~/your-obsidian-vault --obsidian
```

That's it. Then in Obsidian:

1. Open `~/your-obsidian-vault` as a vault (Open another vault → Open folder as vault).
2. Open or create any `.md` with rustlab code blocks.
3. **Edit** the code or prose in Editing view (`Cmd/Ctrl-E`).
4. **View** the rendered output by switching to Reading view (`Cmd/Ctrl-E` again).

The watcher re-renders every save. Plots are written to
`_attachments/<note>/plot-1-<hash>.svg` and embedded inline; Obsidian's
Reading view shows them automatically. Code-block output is wrapped in
`<!-- rustlab:output-start --> … <!-- rustlab:output-end -->` sentinels
so the renderer can refresh it cleanly on every pass.

### Two-directory layout (pristine source + rendered vault)

```
rustlab-notebook watch ~/notebooks/src -o ~/your-obsidian-vault --obsidian
```

Edit in `~/notebooks/src` (your authoring tree, keep it in git), view
in `~/your-obsidian-vault` (the rendered tree Obsidian opens). On
startup the watcher cleans any stale rustlab artifacts out of the
source tree automatically. Useful when you want the source bytes to
stay byte-identical to what you'd commit to a repo.

### What you get out of the box

| Feature | Notes |
|---|---|
| Live re-render on save | Debounced 250 ms; tune with `--debounce-ms <MS>`. |
| Prose-only edits skip code execution | Per-block cache: prose change → zero execution, mid-notebook code edit → only that block + downstream re-execute (state restored from snapshot). In-memory, per watcher session. |
| Stop the runaway-loop family of bugs | Self-write suppression, in-place auto-cleanup of generated header/iframe, hashed plot filenames so Obsidian doesn't show stale images. |
| Add `.md` notebooks while the watcher is running | They get picked up on first save, no restart needed. |
| Strip rendered artifacts and recover the source | `rustlab-notebook clean <path>` (in place). Removes the generated header and output sentinels. It leaves `==` highlights and `%%` comments. See [`notebook clean`](#notebook-clean--strip-rendered-artifacts) below. |
| Remove highlights and comments | `rustlab-notebook strip <path> --in-place`. Without `--in-place` or `-o`, cleaned Markdown goes to stdout and the file is not modified. |
| Render to standalone HTML / PDF / LaTeX too | `rustlab-notebook render` with `-f html`/`-f pdf`/`-f latex`. |

### When to use which layout

- **Single-file in-place** when you want the simplest possible flow and
  don't care about keeping pristine source. The `.md` file in Obsidian
  is both source and rendered output.
- **Two-dir** when you want to commit the source to a repo without
  rendered output in it, or when the same source feeds multiple
  output formats. Watcher auto-strips artifacts from the source so it
  stays pristine. The trailing `<iframe>` to a sibling `.html` is
  emitted in two-dir only (suppress with `--no-iframe`).

If anything seems wrong — stale plot, weird duplication, runaway
re-rendering — try `rustlab-notebook clean <path>` on the affected
file to scrub rendered artifacts back to source, then restart the
watcher. `clean` does not remove `%%` comments. To drop those, and to
unwrap `==` highlights, run `rustlab-notebook strip <path> --in-place`.

---

## Other quick starts (non-Obsidian)

```
rustlab-notebook render analysis.md              # → analysis.html (default: mocha / dark, or [notebook] theme from ~/.rustlabrc)
rustlab-notebook render analysis.md -t light     # → latte (light alias; CLI wins over rc)
rustlab-notebook render analysis.md -t macchiato # → Catppuccin Macchiato
rustlab-notebook render analysis.md -f latex     # → analysis.tex + SVG plots
rustlab-notebook render analysis.md -f pdf       # → analysis.pdf (always light; requires pdflatex)
rustlab-notebook render analysis.md -f markdown -o rendered.md  # explicit destination
rustlab-notebook render analysis.md -f markdown --obsidian  # vault-native in-place rewrite
rustlab-notebook render analysis.md -o out.html  # explicit output path
rustlab-notebook render analysis.md --strict     # exit 1 if a code cell errors (default: exit 0)
rustlab-notebook watch notebooks/ --obsidian     # live re-render on save (Obsidian Reading view)
```

The `markdown` output format is purpose-built for committing rendered
notebooks to a repo so they display with inline plots on GitHub — each
captured figure is written as SVG to `plots/<stem>/plot-N-<hash>.svg`
and referenced inline. Add `--obsidian` to switch the emitter into
vault-native mode (see [Obsidian integration](#obsidian-integration--obsidian)
below). See
[`examples/notebooks/README.md`](../examples/notebooks/README.md) for the
source/rendered split design pattern.

**`-f markdown` requires explicit consent to overwrite the source.**
Running `render note.md -f markdown` without `-o` or `--obsidian`
would land on `note.md` itself — so the renderer refuses and prints
the three legitimate forms. Same rule as `notebook watch`: only
`--obsidian` modifies a `.md` source implicitly; everything else
needs an explicit destination.

### Obsidian integration (`--obsidian`)

`--obsidian` (with `--format markdown`) switches the markdown emitter
into vault-native mode. The output reads like a hand-authored Obsidian
vault: cross-notebook links use `[[wikilinks]]`, plots route to
`_attachments/<stem>/`, frontmatter gets the standard vault metadata
keys, and a trailing iframe to the sibling `.html` is appended for
the interactive Plotly view.

```
rustlab-notebook render notebooks/ -f html                 # → <name>.html for each
rustlab-notebook render notebooks/ -f markdown --obsidian  # → vault-native .md
```

Five things change vs. the default `--format markdown`:

1. **Cross-notebook links emit as wikilinks.**
   - `[Foo](other.md)` in source → `[[other|Foo]]` in output.
   - `[Sec](other.md#section)` → `[[other#section|Sec]]`.
   - `[Foo](Foo.md)` → `[[Foo]]` (alias dropped when text matches the
     basename).
   - External URLs (`http://`, `https://`, `mailto:`, `#anchor` only)
     are left untouched.

2. **Plots emit to an attachments folder.** Default
   `_attachments/<stem>/plot-N.svg`. The leading `_` keeps the folder
   grouped at the top of Obsidian's file pane, away from authored
   notes. Override with `--attachments-dir <DIR>`.

3. **Frontmatter is merged.** If the source has none, a minimal block
   is emitted:
   ```yaml
   ---
   tags: [rustlab]
   cssclasses: [rustlab-notebook]
   ---
   ```
   If the source already has frontmatter, the two obsidian keys are
   appended *only* when absent — existing keys (including custom
   `tags:` / `cssclasses:`) are preserved verbatim. The
   `cssclasses: [rustlab-notebook]` value is a hook for vault-side CSS
   snippets that style rustlab-rendered notes.

4. **Trailing iframe.** A single
   `<iframe src="<stem>.html" width="100%" height="600">` is appended
   so Obsidian's Reading view can show the interactive Plotly version
   inline. Suppress with `--no-iframe` if you want the wikilink and
   attachment rewrites without embedding the HTML view.

5. **Vault home page.** When rendering a directory, an `index.md` is
   written at the output root with an H1 title and a `[[wikilink]]`
   list of every notebook in `order:` sequence. If the source
   directory provides its own `index.md`, that one is rendered
   through the normal pipeline instead (frontmatter merging, embed
   expansion) — the autogenerated index never overwrites authored
   content.

GitHub strips iframes during sanitization, but it does **not** render
wikilinks — committing a `--obsidian` output to a repo will show
`[[Foo]]` as literal text on github.com. Use `--obsidian` for vaults;
omit it for committed `gallery/`-style output.

#### Flags summary

| Flag | Effect |
|---|---|
| `--obsidian` | Enable all five behaviours above. Markdown format only. |
| `--attachments-dir <DIR>` | Override the default `_attachments` location for plot SVGs. |
| `--no-iframe` | Suppress the trailing iframe. |

The standalone `rustlab-notebook` binary accepts the same arguments:

```
rustlab-notebook render notebooks/ -f markdown --obsidian
rustlab-notebook render notebooks/ -f markdown --obsidian --attachments-dir media
rustlab-notebook render notebooks/ -f markdown --obsidian --no-iframe
```

### Live preview with `notebook watch`

`rustlab-notebook watch` has two modes:

1. **Interactive server (bare-input default: one file, one directory,
   or several files).** Spins up a local web server, renders the
   notebooks to HTML pages, opens your browser, and **live-reloads on
   save** via a WebSocket push. Source `.md` is never modified.
2. **Re-render on save (with `--obsidian` or `--output`).** The
   long-running counterpart of `render`: re-renders any notebook
   whose source changes, debouncing filesystem events so a single
   editor save produces one render pass. Pair with `--obsidian` for
   the "edit in Editing view, see updates in Reading view" Obsidian
   loop.

#### Interactive server (bare input)

```
rustlab-notebook watch analysis.md                       # one notebook → opens http://127.0.0.1:8042/
rustlab-notebook watch notebooks/                        # whole directory → index page at /
rustlab-notebook watch intro.md ch2/filters.md demo.rlab # these files, browsed under their common folder
rustlab-notebook watch analysis.md --port 9000           # custom port (fails loud on collision)
rustlab-notebook watch analysis.md --no-browser          # don't auto-open the browser
rustlab-notebook watch analysis.md --editable            # edit the .md in the browser (writes back)
rustlab-notebook watch notebooks/ --jail-root ..         # widen the file-I/O jail to the parent (must contain the notebooks)
rustlab-notebook watch notebooks/ --git-diff            # enable git; Show changes starts off
rustlab-notebook watch notebooks/ --git-diff --diff   # the same, each page showing uncommitted changes
rustlab-notebook watch notebooks/ --git-diff --diff main   # each page compared with main
```

Git comparison is off unless `--git-diff` or `[notebook] git_diff = true`.
`--diff` alone does not enable it. The toolbar is `⋯` and **Source**.
Open `⋯` for **Comments** and **Show changes**. **Comments** is the same
on/off control as the header checkbox on a static HTML page: on shows
the margin, off hides it. The choice stays in `sessionStorage`
(`rl-comments-visible`) for that tab. **Show changes** is the second
switch. While git is off that switch is disabled and the menu says to
pass `--git-diff` for a repository you trust. While git is on, the menu
notes that git reads the repository config. A dot on `⋯` means a
non-default choice: changes are shown, or comments are hidden.

Under **Compare**, pick what the page is compared with. Each choice shows
its change count:

| Choice | URL | Before | After |
|---|---|---|---|
| **Uncommitted changes** (the default) | `?changes=uncommitted` | `HEAD` | your files |
| **This branch vs main** | `?changes=branch` | where this branch left `main` (the merge base) | your files |
| **Last commit** | `?changes=last` | `HEAD~1` | `HEAD` |
| **Other…** | `?changes=custom&base=<ref>&compare=<ref>` | `base` | `compare`, or your files when absent |

**This branch vs main** is like a pull request: commits that landed on
`main` after the branch left it are not shown as removals. The default
branch is `main`, else `master`, else the branch `origin/HEAD` points at.
The choice is hidden while that branch is checked out. **Last commit** is
disabled when `HEAD` has no parent. **Other…** has two fields, **base**
(before) and **compare** (after), with the words GitHub uses. Their lists
are grouped into branches, tags and recent commits with relative times,
filled by `GET /git/refs`. Typing filters the list. Arrow keys move
through the matches, Enter picks one, and Esc closes the list, then the
menu. A valid ref that matches nothing (a sha, `HEAD~3`) is still
accepted. `GET /git/changes?slug=<page>` supplies the counts. It is
read-only and runs no notebook.

A status chip under the toolbar says what is shown, for example
*Showing uncommitted changes · vs last commit 5f01f1f · 4 changes*.
Clicking it opens the menu. The menu also lists the changes on the page,
each with its kind and place (`Frequency response ¶1`, `Code cell 2`).
Click a row to jump to it, or press `[` and `]` when you are not typing.

Changing the choice reloads that page; other tabs keep their own query.
The choice is also kept in `sessionStorage` for this tab, so a notebook
opened without a query follows the last choice. `?changes=off` forces it
off. A checkout or commit in the repository refreshes the open
comparison. Line-ending-only differences are not shown as edits. Ignored
files are not listed as added. A notebook that is missing on one side is
a notice (`new file, not on <ref>`, `deleted from the working copy`, or
`not on <ref>`) rather than a bar on every block.

Links from 0.3.12 still work. Without `changes`, `?diff=<ref>` is the
before side and `?base=<ref>` the after side, so `?diff=main&base=topic`
is `?changes=custom&base=main&compare=topic`. `?diff=HEAD` alone is
**Uncommitted changes**. `?diff=off` turns the comparison off.

Changes are a 4 px bar left of the text: green added, blue modified, red
removed. Text keeps its own colors. Prose is compared one heading,
paragraph, list, table or quote at a time, so editing one sentence marks
that paragraph, not the whole run of text between two code cells. Inside
a modified paragraph, heading, list or quote the changed words are marked
the way GitHub marks a prose diff: removed words struck through on a red
tint, added words on a green tint. Math, inline code and links change as
a whole, so `$x$` → `$y$` shows two complete formulas. When fewer than
half the words survive, the old text is shown removed and the new text
added instead. An added paragraph reads as all new text. A unit whose
emphasis or structure changed, or that holds an image, footnote, comment
or highlight, keeps the bar only. A run
that contains raw HTML or footnotes, where the rendered elements do not
line up with the source, is marked as a whole. Removed text collapses to
one line, such as *Removed · “Old notes” heading and 1 paragraph*, at its
old place; click it to read it struck through. The open or closed state
survives the reload a live edit triggers. A changed code cell shows its
source once, as the diff: unchanged lines, then removed lines (`−`, red,
struck through) and added lines (`+`, green), with syntax colors kept and
the changed tokens underlined (`31` → `63`).

**View** switches between **Rendered** (the page) and **Source**
(`?view=source`): a read-only unified diff of the `.md` with old and new
line numbers, the changed words marked inside changed lines, and each
hunk named after the nearest heading above it. Lines that occur once on
each side anchor the match (as `git diff --patience` does), so a removed
section reads as one removed block. A notebook too large for the rendered
diff (over 1500 comparison units or 512 KiB) opens in the Source view.
Working copy against a ref keeps the live outputs, labelled *Output is
from your current file.* The old notebook is not executed. Two refs show
the `compare` side's text and say the code was not run. `--diff` and
`--git-diff` on the re-render-on-save watcher (`--obsidian` or `--output`)
are ignored.

Behaviour:

- **A single `.md` serves one notebook; a directory serves every
  `.md` under it** (recursive, including `README.md`) behind a
  generated index page at `/`. In a directory, each notebook lives at
  `/n/<relative-path>` with the `.md` stripped (`ch2/filters.md` →
  `/n/ch2/filters`). The same path is the notebook's identity for
  `/raw/`, `/save/`, `/annotate/`, `/plots/`, and the live-reload
  socket, so `ch1/intro.md` and `ch2/intro.md` do not share a key.
  An old `/n/<stem>` URL redirects there only when exactly one
  notebook has that file name (the name itself, or the old lowercased
  form such as `my-notes` for `My Notes.md`). Two matches return a
  404 that lists both paths. `/n/<stem>-N` is no longer an alias.
  A file at the collection root still serves `/n/<stem>` directly.
  A single file stays at `/n/<stem>`. Passing
  a directory *with* `--obsidian`/`--output` still selects the
  re-render-on-save mode instead.
- **Several files are one collection rooted at their common folder.**
  See [Watching several files](#watching-several-files).
- **Directory pages get the same navigation as `render`.** In
  directory mode each served page gets a topbar carrying
  `← Previous · Index · Next →` plus the page title, and a matching
  footer bar, wired to the adjacent notebooks (the index lives at `/`,
  siblings at `/n/<relative-path>`). The in-page TOC sidebar is present either
  way; a single-file `watch` shows the same chrome with nothing to page
  to. (See [Page navigation](#page-navigation).)
- **Relative `run`/`load` paths resolve against the notebook's own
  directory**, not wherever you launched the server — so
  `run setup.rlab` finds the sibling next to the notebook, matching
  `render`.
- **Loopback bind on `127.0.0.1:8042` by default.** If 8042 is busy
  the server tries 8043, 8044, … up to 10 attempts and logs the
  actual bound URL. An explicit `--port <N>` skips auto-increment
  and fails loud on collision.
- **Embedded KaTeX + Plotly.** The page references local `/assets/`
  paths, not jsdelivr/cdn.plot.ly. Works fully offline (e.g. tablet
  over an SSH tunnel on a plane). Batch `render -f html` copies those
  same bytes into an `assets/` directory next to the output (one shared
  copy for a directory render) and rewrites the URLs to be relative, so
  the files open from `file://` the same way.
- **Source `.md` is never modified** (unless you opt into
  `--editable`, the in-browser editor — see below). No
  `_attachments/` directory, no `<!-- Generated -->` header, no
  in-place rewrite.
- **Browser auto-opens** unless `--no-browser` is passed or `CI` is set.
  There is no TTY check, so launches from an IDE, a launcher, or a piped
  shell open the browser too, and no opener override: the OS default
  browser is used. Openers, in order: macOS `open`; Windows `cmd /c start`
  then PowerShell `Start-Process`; WSL `wslview` (Windows host browser),
  then `cmd.exe /c start` / `explorer.exe`, then the Linux list
  (`xdg-open`, `gio open`, `sensible-browser`, `x-www-browser`). Each is
  waited on for at most about a second, so a browser binary that keeps
  running never delays the server. If none works the URL is printed for a
  manual open.
- **Source pane (split view).** A "Source" button in the top-right
  toolbar slides in a pane showing the raw `.md` (served from
  `/raw/<slug>`). The toolbar and pane live outside the rendered
  `<main>`, so live re-renders update only the rendered side and
  leave the pane in place; an open read-only pane refreshes itself
  when a save lands. With `--editable` this pane becomes an
  in-browser editor (see below).
- **Ctrl-C** stops the server. Plot artefacts live in a tempdir
  that's cleaned up on exit.
- **Live reload on save** with block-level diffing. The rendered
  page includes a tiny WebSocket client that connects back to
  `/n/<path>/ws` (the same identity as the page; one channel per notebook, so a save to one
  notebook in directory mode only reloads that page). On every
  save of the watched `.md`, the server
  re-renders (debounced 250 ms) and chooses the smallest payload
  that does the job:
  - `{"kind":"partial","blocks":[{"position":N,"html":"…"}]}` —
    same block count, only some blocks' rendered HTML changed
    (typical for small prose edits or a single code-block change).
    The page swaps the specific `<section class="rl-block">`
    elements in-place, re-executes inline `<script>`s in the new
    content (re-runs Plotly), re-invokes KaTeX on the affected
    nodes, and **preserves scroll position**.
  - `{"kind":"reconcile","blocks":[{"id":"b-…","html":"…"?}]}` —
    a **structural** edit (blocks inserted, removed, or reordered)
    on a flat notebook. Each entry is keyed by its content-hash
    `id`; entries with no `html` are reused in place (the existing
    DOM node — and its live Plotly/KaTeX state — is kept and moved
    if needed), and only new/changed blocks carry `html`. Leftover
    blocks are removed. Because untouched nodes keep their DOM
    identity, **scroll position survives** inserts and removes too.
  - `{"kind":"full","html":"…"}` — a structural edit on a notebook
    that nests blocks inside exercise/solution wrappers (not safe
    to reconcile), or any edit where >50% of blocks are new. The
    page swaps the rendered `<main>` (not the whole body, so the
    toolbar / source pane survive), re-executes its inline
    `<script>`s, and re-renders KaTeX. Scroll position snaps to
    top.

  If the server stops, the page shows a red "disconnected" banner
  and retries with exponential backoff 500 ms → 5 s capped at 10
  attempts; on a successful reconnect it hard-reloads to pick up
  any state it might have missed (unless the `--editable` editor
  has unsaved changes, in which case it keeps the page and shows a
  "reload to refresh" banner).
- **Run any code block from the page (▶ Run).** Hovering a code
  block reveals a small ▶ Run button. Clicking it force-re-executes
  that block **and everything below it** ("run from here"); blocks
  above replay instantly from the render cache. The page therefore
  always shows one consistent state — there is no stale-output
  bookkeeping to reason about. While the run is in flight the block
  pulses and a `{"kind":"cell_status"}` message keeps every
  connected tab's indicator in sync; the updated outputs arrive as a
  normal partial/full push. Run never modifies the `.md`, so it is
  available in read-only mode too. Two things worth knowing:
  - Re-running an *unchanged* block reproduces its previous state
    exactly — including `rand()` draws, because the cache restores
    the RNG alongside the interpreter. If you want fresh draws,
    reseed (or edit the block, which invalidates it anyway).
  - A ▶ Run that races a file save merges into one render (the
    earlier of the two "run from" points wins); if a newer save
    preempts the run mid-execution, the run is simply dropped —
    click ▶ again.
- **Render preemption.** A save during a slow render *cancels* the
  in-flight execution and starts fresh on the new source. The
  evaluator polls a cancel flag between statements and loop
  iterations, so even a runaway code block (`while true; end;`)
  stops promptly on the next save instead of pinning a CPU core. A
  preempted render never publishes — only the latest render's output
  reaches the page. (The one exception is the **initial** render at
  startup, which has nothing to preempt: an infinite-loop notebook
  will hang startup until you fix the source — the same as
  `notebook render`.)

For implementation status, the agent-handoff section, and
forward-looking design, see
`dev/plans/notebook_interactive_server.md` and
`dev/plans/notebook_cell_execution.md`.

#### Watching several files

```
rustlab-notebook watch intro.md ch2/filters.md demo.rlab
rustlab-notebook watch intro.md ch2/filters.md --editable
rustlab-notebook watch intro.md ch2/filters.md --jail-root .   # let ch2/filters.md read ../data.csv
rustlab-notebook watch 'course/**/*.md' 'labs/*.rlab'          # quoted patterns, expanded by rustlab-notebook
```

Several paths are served by one server as a small collection:

- **Tree.** The files are browsed like a directory rooted at their
  deepest common folder (`.` above). The Contents drawer (`\`) shows
  that folder tree next to the section outline, with folders collapsed
  except the one that holds the open page. `/` lists the files.
- **Only the named files.** `ch2/secret.md` next to `ch2/filters.md`
  is not listed, has no page, and `/n/ch2/secret` and
  `/raw/ch2/secret` are 404s. A named partial (`_setup.md`) or
  `index.md` is served as an ordinary page, as with a single file.
- **URLs.** `/n/<path relative to the common folder>` with `.md`
  stripped: `/n/intro`, `/n/ch2/filters`. A script keeps its
  extension: `/n/demo.rlab`. An old filename-only URL (`/n/filters`)
  redirects when that name is unique. The URL is looked up in the list
  and never opened as a path.
- **Order.** Command-line order sets the listing, prev/next, and the
  order of files inside the tree. The browser opens the first file.
- **Links.** A link from one listed notebook to another goes to its
  page. A link to an unlisted file stays as written.
- **Jail.** Each notebook's file I/O (`load`, `save`, `savefig`,
  `run`, embeds, prose images) is limited to its own folder, the same
  as `watch` on that file alone. The common folder is not used as the
  jail because it can be far wider than intended (`~/a/x.md ~/b/y.md`
  would expose the home directory). `--jail-root DIR` widens the jail
  to `DIR` for every file.
- **Live reload** covers every listed file. Each file's folder is
  watched non-recursively; the common folder is not watched as a tree.
- **Writes.** `--editable` and `--annotate` work on every listed `.md`
  and write only that file, with the usual loopback Host and Origin
  checks.
- **`.rlab` scripts.** A script is a read-only page titled with its
  file name, holding the whole script as one code cell, so its output
  and plots show and refresh on save. ▶ Run works. A script has no cell
  editor, write-back, annotate, or git comparison; `/save` and
  `/annotate` refuse it. `watch demo.rlab` alone serves the same page.
- **Patterns.** A quoted argument with `*`, `?`, or `[...]` is expanded
  by `rustlab-notebook` itself, so it works without shell globbing and
  `**` works in any shell. `*`, `?`, and `[...]` (`[!...]` or `[^...]`
  negate, `a-z` ranges) match within one folder or file name; a whole
  `**` segment matches any number of folders, including none
  (`course/**/*.md` includes `course/intro.md`).
  - The matches are sorted by path and take the pattern's place in the
    list: `watch intro.md 'labs/*.rlab' outro.md` serves `intro.md`,
    then the labs in name order, then `outro.md`.
  - Only `.md` and `.rlab` files are collected. Other files and folders
    the pattern matches are skipped, so `'ch1/*'` is fine next to
    data files. A literal non-notebook is still an error.
  - Wildcards skip hidden names unless the pattern segment starts with
    `.` (`'.*.md'`). A `**` walk also skips `target` and `node_modules`
    and does not enter symlinked folders, so a link back up the tree
    cannot loop. A literal folder in the pattern (`.notes/*.md`) is
    used as written.
  - A pattern that matches no notebook is an error that names it
    (exit 2). An argument that names an existing path is literal even
    when it contains `[`, so `a[1].md` still works.
  - A file reached twice (two patterns, or a pattern and a literal
    path) is served once, at its first position.
  - Patterns your shell expanded arrive as plain paths and behave the
    same. Patterns do not change the jail.
- **Errors.** Every missing path is named and the command exits 2. A
  directory among other paths exits 2 (pass the directory alone, or
  list its files), as does a file that is not `.md` or `.rlab`. The
  same file named twice is served once. Several paths, or a pattern,
  with `--obsidian` or `--output` exit 2: that mode takes one directory.

#### In-browser editor (`--editable`)

```
rustlab-notebook watch analysis.md --editable
rustlab-notebook watch notebooks/  --editable     # whole directory, every page editable
```

`--editable` turns the source pane into a [CodeMirror](https://codemirror.net/5/)
editor (Markdown mode, line numbers) that **writes back to the
`.md`**. `POST /save` and the live-reload WebSocket require a loopback
`Origin` for the bound port, and every request must present a loopback
`Host` — see [`docs/security.md`](security.md). There is no session
token; other processes on the same machine can still reach the port.

- Click **Edit** to open the pane, change the source, then **Save**
  (or `Ctrl`/`Cmd`-S). The buffer is `POST`ed to `/save/<slug>`, the
  server writes the file, and the normal fs-watch → re-render → WS
  push updates the rendered side. The edit loop is exactly the same
  one your external editor would trigger — the browser just happens to
  be the editor.
- The editor buffer is never clobbered by a re-render: live updates
  swap only the rendered `<main>`, while the editor lives outside it.
- This is the **one** interactive mode that modifies your source
  (parallel to the "only `--obsidian` modifies" rule), so it is
  strictly opt-in. Without `--editable` the pane is read-only and the
  `/save/<slug>` route is not even mounted.
- CodeMirror is embedded in the binary and served from
  `/assets/codemirror/…` (works offline like KaTeX/Plotly), but only
  referenced on the page under `--editable`.

**Inline cell editing** — with `--editable`, each code block also
gets a ✎ Edit button next to its ▶ Run:

- Click **✎ Edit** (the rendered source swaps for an editor),
  change the code, then **Shift+Enter** (or ▶ Run): the block is
  **written back into the `.md` in place** — every other byte of
  the file is untouched — and executed from that block downstream,
  Jupyter-style. `Esc` cancels and restores the rendered view.
- Saves are guarded two ways: a compare-and-swap (if the block
  changed on disk since you opened the editor — another tab, your
  external editor — the save is refused with "reload the page"
  rather than overwriting), and a round-trip check (an edit that
  would restructure the notebook, e.g. a stray ``` ``` ``` line
  that closes the fence early, is rejected before it reaches disk).
- While a cell has unsaved changes, incoming live updates leave that
  block alone (other blocks keep updating; a structural change
  defers with a banner until you save or close). The whole-document
  Edit pane and inline cells are mutually exclusive — each refuses
  to open while the other has unsaved work.
- Notebooks that transclude other files via `![[embeds]]` are
  **run-only**: rendered blocks may come from other files, so
  splicing an edit back by position would be unsound. The whole-doc
  editor still works there.

#### Re-render on save (--obsidian / --output)

```
rustlab-notebook watch notebooks/ --obsidian                       # vault-friendly in-place rewrite
rustlab-notebook watch notebooks/ -o notebooks/                    # non-vault in-place (explicit consent)
rustlab-notebook watch notebooks/ -o vault/ --obsidian             # two-dir: vault-native output to a separate dir
rustlab-notebook watch notebooks/ --obsidian --debounce-ms 500     # quieter editor, slower triggers
```

**Watch never modifies your source `.md` without explicit consent.**
The bare command (no `--obsidian`, no `--output`) hits the
interactive-server path described above and never touches the file;
the re-render-on-save modes below require you to name a destination
by flag.

Two layouts work:

- **In-place (single file).** Either use `--obsidian` (the common
  case — vault-friendly rewrites) or pass `-o <same-dir>` for plain
  in-place rendering without the Obsidian-specific frontmatter and
  wikilinks. Open the same file in Obsidian's Editing view to
  author; switch to Reading view to see the rendered output inline.
  The renderer wraps its output regions in sentinel comments so the
  next pass strips them on re-parse, producing byte-identical output
  and converging in one extra render after any user save.
- **Two-dir.** Set `-o <dir>` to write outputs to a separate
  directory (typically a sibling Obsidian vault). Useful when you
  want the source tree to stay pristine, or when committing
  rendered output to a different repo.

Behaviour:

- **New files picked up live.** Adding a `.md` to the watched tree
  after startup triggers a render on first save — the watcher
  doesn't only see the files present when it started.
- **Initial pass.** Every notebook in the watched directory is
  rendered once at startup so the output directory is in sync. After
  that, only notebooks whose sources change re-render.
- **Embed dependency tracking.** When a notebook embeds
  `_setup.md` (via `![[_setup]]`), editing `_setup.md` re-renders
  every notebook that depends on it — not the whole directory.
  Dependencies are discovered as notebooks render; the first edit
  after startup may catch up on a stale graph but subsequent edits
  are precise.
- **Debounce.** Filesystem events are coalesced with a configurable
  window (default 250 ms). Tune with `--debounce-ms <MS>` if your
  editor or filesystem is slow.
- **Plot dir GC.** Each per-notebook plot subdirectory is cleared
  before re-render, so deleted code blocks don't leave orphan SVGs
  behind in `_attachments/<stem>/`.
- **Two-dir auto-clean on startup.** When `-o` points at a different
  directory than the source (the recommended Obsidian-vault layout),
  the watcher strips any rustlab-generated artifacts (headers, output
  sentinels, legacy iframes) from each source `.md` before the
  initial render. Keeps the source tree pristine even if a rendered
  copy got dropped into it. Single-dir in-place mode skips this — the
  artifacts there are load-bearing.
- **Editor tempfile skip.** Atomic-write tempfiles (`.!PID!foo.md`,
  `.foo.md.swp`, `.#foo.md`, `foo.md~`) are ignored so an editor
  save can't trip a transient render on the wrong path.
- **No-op write skip.** Renders that produce byte-identical output
  don't touch the file — keeps `git status` quiet and prevents
  self-trigger loops in the in-place layout.
- **Per-block code cache.** The watcher maintains one cache entry per
  executable block (rustlab Code + Mermaid), recording the block's
  source hash, its rendered output, and a snapshot of the evaluator /
  plot / RNG state *after* that block ran. On each new render the
  watcher hashes every executable block's source, finds the longest
  matching prefix against its cache, restores live state from the last
  surviving snapshot, emits cached outputs for the matching prefix,
  and only *executes* the divergent tail. Markdown interpolation
  walks in-order, so prose between cached blocks sees the same
  evaluator state it saw originally. Log lines indicate what happened:
  - `code blocks unchanged in <file> — reusing cached outputs` —
    prose-only edit, full cache hit, zero execution.
  - `N of M code blocks cached for <file> — executing only the
    divergent tail` — edit at block N, blocks 0..N reused, N..M
    re-executed.
  - No special line — first block changed or fresh start, full
    execution.

  Cache is per-notebook, in-memory, scoped to the watcher session.
  Restart the watcher → first render is full again.
- **Failure isolation.** Parse or execution errors render inline (per
  the standard renderer behaviour); the watcher logs to stderr and
  keeps running.

Currently `--format markdown` only. HTML and PDF watch modes are not
yet wired (they'd produce stale-iframe behaviour that the watcher
can't yet reconcile).

Stop the watcher with Ctrl-C.

### `notebook check` — lint for rustlab-shaped failures

```
rustlab-notebook check note.md           # exit 2 on errors, 1 on warnings, 0 clean
rustlab-notebook check notebooks/        # recursive over every .md
rustlab-notebook check note.md --fix     # auto-correct the safe ones (calls clean)
rustlab-notebook check note.md --strict  # warnings/info also exit 1 (CI-friendly)
```

`check` is a *targeted* linter, not a generic markdown validator —
markdown is forgiving by design and "valid" is renderer-specific.
Each rule pins one rustlab-shaped failure that has actually bitten
someone or that the renderer can't surface up-front.

| Code | Severity | What it catches | Auto-fix? |
|---|---|---|---|
| `E001` | error | Unmatched `<!-- rustlab:output-start -->` / `output-end` sentinel — pair is broken, output region either truncates or leaks. | no — needs user judgement |
| `E002` | error | ` ```rustlab ` (or any) code fence opened but never closed. | no |
| `E003` | error | `![[Embed]]` reference whose target doesn't exist on disk. | no |
| `E004` | error | Frontmatter `---` opened but never closed by a second `---` line. | no |
| `E005` | error | `![alt](plot-N-<hash>.svg)` plot URL whose file is missing on disk. Re-render. | no |
| `W001` | warning | Multiple `Generated by rustlab-notebook` headers in one file. | yes — `--fix` |
| `W002` | warning | `<details>` and `</details>` tag counts don't balance. A mention inside a fence or backticks is not a tag. | no |
| `W003` | warning | `[text](other.md)` link whose target file doesn't exist. | no |
| `W004` | warning | `[text](other.md#frag)` fragment that matches no anchor in the target — anchors are explicit `{#id}` attributes or heading slugs. | no |
| `W005` | warning | `<!-- code: … -->` or frontmatter `code:` is not `open` or `collapsed`, or a `code:` directive is not followed by a ` ```rustlab ` block. | no |

Findings are printed one per line in the form
`<path>:<line> [<code>] <severity>: <message>`, sorted by source
position. Use as a pre-commit hook by running it in a Git hook /
CI step and gating merge on exit code 0.

`--fix` calls `notebook clean` over the affected file, which
removes the auto-fixable findings. Errors that need user judgement
(unmatched sentinels, unclosed fences, missing plot files, broken
embeds) are reported after the fix attempt so they're easy to
spot. The exit code reflects the *post-fix* state.

### `notebook clean` — strip rendered artifacts

```
rustlab-notebook clean note.md           # in-place: strip generated header + output sentinels
rustlab-notebook clean notebooks/        # recursive over every .md (README.md included; hidden entries skipped)
rustlab-notebook clean note.md --check   # exit 1 if anything would change; no write
rustlab-notebook clean note.md -o out.md # write cleaned copy elsewhere; source untouched
```

`clean` reverses what the renderer adds — useful for committing pristine
source, migrating between single-dir and two-dir layouts, or recovering
a clean draft from a rendered copy. It strips:

- The `<!-- Generated by rustlab-notebook -->` header line.
- Every `<!-- rustlab:output-start --> … <!-- rustlab:output-end -->`
  region (cached code-block outputs, plot image references, the
  trailing iframe in `--obsidian` mode).
- Legacy unwrapped `<iframe>` tags matching rustlab's exact emission
  signature (loops corrupted files from pre-sentinel builds).
- Legacy bare ```` ```text ```` blocks that sit directly after a
  ```` ```rustlab ```` fence (same case, pre-sentinel output).

Hand-authored content is preserved: prose, code fences, standalone
```` ```text ```` blocks elsewhere in the document, iframes with
different attributes (e.g. embedded YouTube videos).

This is the same routine the watcher runs on startup in two-dir mode.

## Notebook Format

Notebooks are standard `.md` files. Any fenced code block tagged
`` ```rustlab `` is executed; everything else is rendered as prose.

````markdown
# My Analysis

Design a 64-tap lowpass filter with cutoff at $f_c = 3\,\text{kHz}$:

```rustlab
h = fir_lowpass(64, 3000, 16000, "hamming");
Hw = freqz(h, 512, 16000);
plot(Hw(1,:), 20*log10(abs(Hw(2,:))))
title("Magnitude Response")
xlabel("Frequency (Hz)")
ylabel("dB")
grid on
```

The passband ripple is well within spec.
````

### What gets rendered

Each code block produces up to three zones in the output:

1. **Source** — the rustlab code (syntax-highlighted in HTML and in LaTeX/PDF)
2. **Text output** — anything the code prints (`disp()`, `ans =`, etc.)
3. **Plot** — interactive Plotly chart (HTML) or static SVG (LaTeX/PDF), when this cell changed the figure

A cell shows a plot when it calls `savefig`, or when it changes the live figure and that figure still has something to draw (a series, heatmap, surface, contour, quiver, or streamline). `hold on` keeps the axes, so a later cell's `plot` overlays the earlier one. A cell that only computes under `hold on` does not repeat the previous plot. `hold off` (the default) clears the axes at the start of the next cell. Each notebook render starts from a fresh figure, so `hold on` in one notebook does not carry into the next.

In HTML (including `notebook watch`) the source, printed output, and
errors share one indented block (`.rl-cell`) with a left rule in the
theme accent color. A cell that failed uses the error color for that
rule (`.rl-cell-error`) and keeps the red `<pre class="error">` body.
The source alone is a `<details>` (`rustlab`
summary). It starts open unless a cell `<!-- code: collapsed -->`,
the notebook frontmatter `code: collapsed`, or `~/.rustlabrc`
`[notebook] code = "collapsed"` says otherwise (most specific wins;
see [Directives](#directives)). A failed cell opens anyway, so the
source that produced the error is on screen. Collapsing a cell that
did not fail leaves that summary and
the accent rule, and leaves printed output and plots visible.
When at least one code cell failed, the top bar shows a chip,
`1 error` or `N errors`, that links to the first failure
(`#rl-error-1`). Failed cells are anchored `id="rl-error-1"`,
`id="rl-error-2"`, and so on, in document order. A page with no cell
errors has no chip. Batch HTML and `notebook watch` use the same
markup; watch updates the chip when a re-render changes the top bar.
On `notebook watch`, a disclosure the reader has opened or closed
keeps that choice across live updates; a cell they have not touched
picks up a changed directive or frontmatter on the next render.
Opening the inline cell editor expands the disclosure. The editor
sits inside it, so it lines up with the source.
LaTeX/PDF always shows the source expanded and ignores `code:`.
The source, printed output, and errors are separate breakable panels
(a `tcolorbox`, not `minted`) with a mauve left rule. A small
`rustlab` label sits above the source and is omitted when
`<!-- hide -->` hides it. Printed output is `fancyvrb` so `_` and `%`
stay literal. The panels break across pages. `<!-- details: -->` is a
link-blue title on its own line between the panels. Plots and
animations stay full width, outside the panels, in every format.
`<!-- grid: N -->` lays plots out in a row of minipages (at most four
across; a short last row stays left-aligned).

Fenced blocks tagged `bash`, `python`, `toml`, `yaml`, `yml`, or
`text` (any capitalisation) get the same panel in HTML, `notebook
watch`, LaTeX, and PDF. A fence with no language tag is `text`.
`bash`, `python`, `toml`, and `yaml` (`yml` is the same highlighter)
are colored on the server with the rustlab token colors — comments,
strings, keywords, numbers, and for TOML and YAML also keys, tables,
dates, booleans, anchors, list dashes, and block scalars — and a
small language label. The colors are the existing theme roles, so
they stay readable in mocha, macchiato, frappé, and latte. `text` is
not colored and uses the quieter printed-output background, including
a `text` fence the markdown renderer writes for cell stdout. TOML and
YAML fences are display-only: they are never executed. Other fence
tags (`javascript`, `sh`) are unchanged, and an indented code block
is not a fence. There is no client-side highlighter and no CDN.

Errors are shown inline in red. Execution continues with subsequent blocks.
`--strict` still only changes the process exit code (1 when any code
cell failed); the notebook is written either way. There is no
fail-fast flag.

Markdown (`--format markdown`) writes a cell error as an Obsidian
`> [!CAUTION]` callout containing the message, plus an HTML comment
`<!-- rustlab:error cell=N -->`. `N` is the 1-based rustlab code cell
(mermaid and widgets do not count). Both sit in the output region, so
they are rendered output only: `strip_render_artifacts` removes them,
and nothing is written back into the authoring notebook as a `%%`
comment. A ` ```text ` fence is still used for printed stdout, not for
the error. LaTeX and PDF keep their `rlerror` boxes.

### Variable persistence

Variables persist across code blocks within a notebook. Define a signal
in one block, analyze it in the next:

````markdown
```rustlab
x = sin(2*pi*0.15*(0:1023)) + 0.3*randn(1, 1024);
```

```rustlab
X = fft(x);
plot(abs(X(1:512)))
title("Spectrum")
```
````

### Formulas

Standard LaTeX math syntax works in prose. Inline: `$f_c$` renders as
$f_c$. Display math uses `$$...$$`:

```markdown
$$H(z) = \sum_{k=0}^{N-1} h[k]\,z^{-k}$$
```

In HTML output, formulas are rendered client-side by KaTeX. In LaTeX/PDF
output, they pass through as native LaTeX.

Dollar amounts in prose are safe — write them normally (`$260,876 for the
year ($65,219 / quarter)`). The renderer decides what is math while parsing
your source, then emits the actual math with `\(…\)` / `\[…\]` delimiters;
the in-browser KaTeX pass only ever looks for those, so it never re-pairs
stray `$` signs in prose. No `\$` escaping is needed in HTML output.

### Tables

Markdown tables render as styled HTML tables or a LaTeX `xltabular`
(a `tabularx` that breaks between rows) fitted to `\linewidth`. A thin
rule sits under the header, a hairline separates body rows, and a rule
closes the bottom. Alternating body rows and the header pick up a tint
of the theme's text color: 6% for a stripe, 11% for the header, 30% for
the rules, each mixed into the page color (white paper in PDF, the theme
background in HTML and `notebook watch`). PDF stays Catppuccin Latte on
white paper, so those tints are blends of `#4c4f69` over white. Wrapping
`X` columns and breakable inline code keep a wide grid inside the PDF
page margins, including a table taller than one page:

```markdown
| Window      | Main Lobe Width | First Sidelobe |
|-------------|-----------------|----------------|
| Rectangular | $2/N$           | $-13$ dB       |
| Hann        | $4/N$           | $-31$ dB       |
```

### Prose figures

Images written in prose — `![caption](path.png)` or a raw
`<img src="path.png" alt="caption">` with only those two quoted
attributes — are copied into the plot directory after the notebook path
jail check (see below) and referenced from that copy:

| Output | Where the copy is referenced |
|---|---|
| static HTML | `plots/<notebook>/prose-N.ext`, next to the `.html` file |
| `notebook watch` | `/plots/<slug>/prose-N.ext` on the watch server |
| PDF / LaTeX | `\includegraphics`, scaled to the text width |

A relative path is resolved against the notebook's own directory, including
a notebook in a subdirectory of a directory-mode render or watch. The
watch page lives under `/n/`, so leaving `src="dot.png"` as written
would request `/n/dot.png` and show a broken image. Percent-encoded names
(`my%20fig.png`) are decoded before the jail check.

png, jpeg, gif, svg, and webp are copied for HTML and watch. PDF embeds
png, jpeg, and svg (svg goes through the same Inkscape pass as plot SVGs).
gif and webp, a remote `http(s)` URL, a missing file, or a path outside
the jail warn on stderr and print a “missing figure” placeholder. The
placeholder does not repeat an outside path. Remote URLs are not fetched.
In `notebook watch` the page CSP is `img-src 'self' data: blob:`, so a
remote image is blocked in the browser; a `data:image/*` URL stays inline.
Any other attribute on `<img>` (`onerror`, `width`, an unquoted `src`)
stays escaped text and is not copied.

Watch shows a prose SVG with `<img>` only. The copy under `/plots/` and
the notebook source under `/raw/` are served with
`Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox`
and `X-Content-Type-Options: nosniff`, so opening the SVG URL does not
run a script inside it on the watch origin. `--editable` and inline cell
save, and `POST /annotate` (including undo), refuse a write that adds
an SVG prose image the file does not already reference (`![…](….svg)`,
`![[….svg]]`, or `<img src="….svg">`). `==` and `%%` are not markdown, so
`==![x](eval.svg)==` and a comment that contains an image count as
prose images. A
notebook that already has that figure can still be saved or annotated,
and an SVG mentioned only in a code span is not a prose image. Put the
`.svg` next to the notebook and add the image line on disk to introduce
one. A save or annotate writes only that notebook's `.md`.

### GFM-superset features

The renderer enables the GFM features that GitHub and Obsidian both
render natively, so the same source `.md` looks the same in all three
viewing surfaces.

**Footnotes:**

```markdown
Citation needed[^smith].

[^smith]: Smith et al., 2024.
```

**Task lists:**

```markdown
- [x] Filter design
- [ ] Spectral analysis
```

**Heading anchors** — every h1–h3 automatically gets a GitHub-style slug
id from its text, so fragments written the natural way just work:

```markdown
## Section Two          → id="section-two"

[details](other.md#section-two)   ← resolves, no annotation needed
```

Slug rules match GitHub's: lowercase, punctuation dropped, spaces become
hyphens, unicode kept; repeated headings dedup `-1`, `-2`, …; inline math
is excluded from the slug (a math-only heading falls back to a positional
`heading-N` id). h4–h6 get an id only when you write `{#anchor}`.
`[[Note#Section Two]]` uses that same slug, in HTML and in PDF. In PDF a
same-page link whose fragment matches no heading on the page is printed
as plain text, so the renderer does not emit `\href` with nothing to
land on. `rustlab-notebook check` warns (`W004`) when a fragment
matches no anchor in its target.

**Explicit heading IDs** still pin a stable anchor when you want one that
survives rewording the heading — an explicit id always wins over the
generated slug:

```markdown
# Filter Analysis {#filters}

See [the filters section](#filters).
```

**Strikethrough:**

```markdown
~~deprecated text~~
```

### Wikilinks and embeds

Obsidian-style `[[Note]]` wikilinks and `![[file]]` embeds are accepted
in source notebooks and transformed to standard markdown links and
images on the way out, so the committed `book/*.md` displays correctly
on GitHub (which would otherwise render `[[Note]]` as literal text).

| Source | Becomes (markdown output) | Becomes (HTML output, `Foo.md` titled "Foo Title") |
|---|---|---|
| `[[Foo]]` | `[Foo](Foo.md)` | `<a href="Foo.html">Foo Title</a>` |
| `[[Foo\|alias]]` | `[alias](Foo.md)` | `<a href="Foo.html">alias</a>` |
| `[[Foo#Section]]` | `[Foo § Section](Foo.md#section)` | `<a href="Foo.html#section">Foo Title § Section</a>` |
| `[[Foo#Section\|alias]]` | `[alias](Foo.md#section)` | `<a href="Foo.html#section">alias</a>` |
| `![[image.png]]` | `![](image.png)` | `<img src="image.png">` |
| `![[image.png\|alt]]` | `![alt](image.png)` | `<img src="image.png" alt="alt">` |

The target gets a `.md` extension when it has none (notebook reference);
paths that already include an extension (`[[diagram.svg]]`) pass through
verbatim. Anchor slugs use lowercase + non-alphanumeric→`-`, matching
how GitHub and pulldown-cmark generate heading IDs, so
`[[Foo#My Section]]` round-trips to the `#my-section` of the heading.

Wikilink syntax inside fenced code blocks (` ``` `) and inline code
spans (`` ` ``) is preserved verbatim — only narrative prose is
transformed.

### Link text: the target notebook's title

A link to another notebook with no label of its own shows that
notebook's title. The title is the frontmatter `title:`, else the first
`# ` heading outside a code fence (a trailing `{#id}` is dropped), the
same title the index page, the file browser, and the previous / next
links use. A target with neither keeps its file name.

| Source (from `notes.md`) | Link text |
|---|---|
| `[[01-tokens]]`, `[[01-tokens.md]]` | the title of `01-tokens.md` |
| `[01-tokens](01-tokens.md)`, `[01-tokens.md](01-tokens.md)`, `[](01-tokens.md)` | the title |
| `[filters](ch2/filters.md)`, `[[ch2/filters]]` | the title of `ch2/filters.md` |
| `[[01-tokens#Setup]]` | `<title> § Setup` |
| `[[01-tokens\|Lesson 01]]`, `[Lesson 01](01-tokens.md)` | `Lesson 01` (an explicit label) |
| ``[`01-tokens.md`](01-tokens.md)``, `[*01-tokens*](01-tokens.md)` | unchanged (markup makes it a label) |

So plain text that names only the target (empty, its path, or its file
name, with or without `.md`) counts as no label; anything else is kept.
A label that happens to equal the file name is replaced, so write a
different label (or format it) to keep it.

Titles come from the notebooks the renderer already lists, never from a
file a link points at:

- `render <dir>` (HTML, LaTeX, PDF): the notebooks in the directory.
  A root `index.md` is titled by `--title`, else its own title (HTML
  only; there is no `index.pdf`).
- `watch <dir>` and `watch a.md ch2/b.md …`: the served notebooks,
  read at startup like the listing titles, so renaming a heading shows
  in other pages' links after a restart.
- `render file.md` and `watch file.md` have no collection, so links
  keep their file names (a self-link in `watch file.md` gets the title).
- A link that does not resolve (a partial, a missing or unlisted file,
  a path outside the collection) is left exactly as written.

The title is inserted as text, so it is escaped for HTML (`&`, `<`, `>`)
and LaTeX (`&`, `%`, `#`, `_`, `$`, …). Inline markdown in a heading
(`**`, `$x$`) appears literally in link text. Markdown output
(`--format markdown`, with or without `--obsidian`) and JSON output keep
the link text as written.

### File embeds (transclusion)

Beyond linking, the `![[...]]` form **transcludes** another markdown
file at the embed point. Three variants:

| Form                          | Inlines                                                                              |
|-------------------------------|--------------------------------------------------------------------------------------|
| `![[Document]]`               | The entire body of `Document.md`.                                                    |
| `![[Document#Heading]]`       | Only the section under `## Heading` (and any nested subheadings) until the next sibling. |
| `![[Document#^block-id]]`     | Only the paragraph or list item tagged `^block-id` end-of-line.                      |

Embed expansion runs as a pre-process pass before the rest of the
pipeline: the inlined source becomes part of the host notebook, so
embedded code, math, callouts, mermaid diagrams, and directives all
render normally. Embedded ` ```rustlab ` blocks **execute** in the
host's evaluator — define `Fs = 48000` in `_setup.md`, embed it from
six lessons, and every lesson reads `Fs` afterward.

#### Block IDs (`^id` markers)

To make a paragraph or list item embeddable by id, mark it at end of
line:

```markdown
The Nyquist rate is twice the highest frequency component. ^nyquist-def
```

Then any notebook can pull just that paragraph with
`![[glossary#^nyquist-def]]`. The `^nyquist-def` marker is invisible
in the rendered output of *every* notebook (including the file that
defines it) — the source stays Obsidian-portable, the rendered HTML
/ Markdown / PDF stay clean.

#### Resolution rules

1. The embed target is resolved relative to the **directory of the
   embedding notebook** first.
2. If not found, the renderer falls back to the **notebook root**
   (the directory passed to `rustlab-notebook render <dir>`).
3. Case-insensitive basename match in each directory as a final
   fallback (Obsidian compatibility on Linux file systems).
4. If still not found, an inline error callout is emitted (see below).

The `.md` extension is implied — `![[setup]]` and `![[setup.md]]`
both resolve `setup.md`. Targets with non-markdown extensions
(`![[diagram.svg]]`, `![[paper.pdf]]`) pass through unchanged so the
existing image-embed transform handles them.

#### Recursion and cycles

Embeds can nest: `A → B → C → ...`. Each level demotes the embedded
content's headings by one (an embedded `# H1` becomes `<h2>` after
one level of nesting, `<h3>` after two, etc.). Headings already at
level 6 stay at 6.

Recursion is capped at depth 4. Self-references (`A.md` embedding
`A.md`) and indirect cycles (`A → B → A`) are detected and rendered
as inline error callouts rather than aborting the render.

#### Errors

Anything that goes wrong with an embed — missing target, missing
heading, missing block id, cycle, depth limit — emits a `[!CAUTION]`
callout at the embed site so the problem is visible in the rendered
output:

```
> [!CAUTION] Embed error
> target not found: setup
```

A matching one-line warning prints to stderr so CI logs flag broken
embeds. The render continues for the rest of the notebook regardless.

#### Authoring tips

- **Put embed links on their own line** for full-document or section
  embeds — the inlined content is multi-line and won't read well
  spliced inside a sentence.
- **Block-id embeds** (`![[gloss#^def]]`) are typically a single
  paragraph and *do* read fine inline (`See ![[gloss#^def]] for
  details.`).
- **Shared setup files** are conventionally named `_setup.md` or
  prefixed with `_` so they sort to the top of file panes and are
  visually distinct from authored lessons.

See `examples/notebooks/_setup.md` and `examples/notebooks/embeds_demo.md`
for a working example: a setup file defines constants and a helper
function, and the demo lesson embeds it, then uses the variables.

## Directives

Directives are a `rustlab-notebook` feature, not standard Markdown. They
use HTML-comment syntax (`<!-- ... -->`) so the source `.md` file stays
portable — any CommonMark viewer (GitHub, VS Code preview, etc.) treats
them as invisible comments. Only `rustlab-notebook render` interprets
them as instructions.

### `<!-- hide -->`

Place `<!-- hide -->` on the line immediately before a code block to
hide the source code in the rendered output. The block is still
executed — variables, plots, and text output all appear — but the code
itself is suppressed. Useful for setup code that would distract from
the narrative.

````markdown
<!-- hide -->
```rustlab
% Load data and define constants — reader doesn't need to see this
fs = 16000;
N = 1024;
x = randn(1, N);
```

The signal has been sampled at 16 kHz. Now we compute the spectrum:

```rustlab
X = fft(x);
plot(abs(X(1:N/2)))
title("Spectrum")
```
````

In the output, only the second block's source code is shown. The plot
from the hidden block (if any) still appears. `<!-- hide -->` wins over
`<!-- code: -->`: the source disclosure is omitted entirely.

### `<!-- code: collapsed -->` / `<!-- code: open -->`

Sets the initial state of that cell's source disclosure. `collapsed`
omits the HTML `open` attribute; `open` forces it. The value is
case-insensitive. Output, errors, and plots stay visible either way.
A cell that errored opens its source disclosure even when this
directive, the frontmatter, or the rc file would collapse it.

The most specific setting wins:

1. This directive, on the line immediately before the ` ```rustlab ` fence.
2. Frontmatter `code: collapsed` or `code: open` (see [Frontmatter](#frontmatter)).
3. `~/.rustlabrc` `[notebook] code = "collapsed"` or `"open"`.
4. Built-in default: open.

````markdown
---
code: collapsed
---

# Filter Analysis

```rustlab
fs = 16000
```

<!-- code: open -->
```rustlab
h = fir_lowpass(64, 3000, fs, "hamming")
```
````

The first cell starts collapsed. The second starts open, overriding
the frontmatter. An unrecognised value (`<!-- code: folded -->`, or
frontmatter `code: maybe`) is a `notebook check` warning (`W005`) and
does not change the state — the next level (frontmatter, rc, or open)
still applies. A `<!-- code: -->` line that is not followed by a
` ```rustlab ` block warns too. LaTeX/PDF ignore the setting and always
show the source.

On `notebook watch`, the resolved state is what the page first shows.
If the reader toggles a disclosure, that choice is remembered for that
cell across live updates (keyed by the cell's position). Cells they
have not toggled follow a changed directive or frontmatter on the next
render. A structural edit that inserts or removes a cell can attach a
remembered toggle to a different cell. Opening the inline editor still
expands the disclosure.

### `<!-- details: Title -->`

Wraps a code block's output (text, errors, and plots) in a collapsible
`<details>` disclosure widget with the given summary label. The source
stays above that widget, in its own indented cell, and can still be
collapsed on its own. That sibling source disclosure uses the resolved
`code:` state. The two disclosures are siblings: the source
disclosure is not nested inside the author's. Printed
text and errors inside the disclosure use the same indent and left rule;
plots stay full width inside the disclosure. Useful for long console
output or galleries of diagnostic plots that would otherwise dominate
the page.

````markdown
<!-- details: Show sweep results -->
```rustlab
for k = 1:8
    plot(freqz(fir_lowpass(32*k, 3000, 16000, "hamming")))
end
```
````

### `<!-- grid: N -->`

Arranges the block's plots into an `N`-column CSS grid instead of the
default single-column stack. `N` must be a positive integer. Only affects
layout of the plot zone — text output is unchanged.

````markdown
<!-- grid: 3 -->
```rustlab
figure; plot(x); title("Signal")
figure; plot(abs(fft(x))); title("Spectrum")
figure; plot(angle(fft(x))); title("Phase")
```
````

### Stacking code-block directives

`<!-- hide -->`, `<!-- code: open|collapsed -->`, `<!-- details: ... -->`,
`<!-- caption: ... -->`, and `<!-- grid: N -->` can all be stacked on
consecutive lines immediately before a ```rustlab fence. Order within
the stack does not matter. Two `code:` lines on the same stack: the
recognised value closest to the fence wins.

````markdown
<!-- hide -->
<!-- grid: 2 -->
<!-- details: Gallery -->
```rustlab
figure; imagesc(A)
figure; imagesc(B)
```
````

### Mermaid diagrams: ```` ```mermaid ```` blocks

Fenced code blocks tagged `mermaid` are rendered as static SVG diagrams
in all output formats (HTML, Markdown, LaTeX, PDF). Rendering is pure
Rust via the `mermaid-rs-renderer` crate — no browser, no Node, no
internet dependency. Notebooks render offline out of the box.

````markdown
```mermaid
flowchart LR
  A[ADC samples] --> B(FIR filter)
  B --> C{Decimate?}
  C -->|yes| D[Downsample x4]
  C -->|no| E[Pass through]
  D --> F[Output buffer]
  E --> F
```
````

Stackable directives:

- `<!-- hide -->` — drop the diagram from output entirely.
- `<!-- details: Title -->` — wrap the diagram in a collapsible
  disclosure (HTML only; LaTeX gets a labelled paragraph).
- `<!-- caption: Text -->` — figure caption. In HTML appears as
  `<figcaption>`; in LaTeX as `\caption{...}` inside the float.

````markdown
<!-- caption: Filter pipeline -->
```mermaid
flowchart LR
  In --> FIR --> Out
```
````

Markdown output emits the original ` ```mermaid ` fence verbatim, so
GitHub, Obsidian, and other Mermaid-aware viewers render the diagram
client-side from the same source.

**HTML output is static SVG**, not interactive. Mermaid.js's click /
zoom / pan are not available, in exchange for offline rendering.

**Colours follow the theme.** Diagrams use the render theme (`-t`, a
theme file, frontmatter `theme:`, or the rc default), builtin or file.
The diagram has no background of its own: the canvas is transparent, so
it sits on the page colour. The roles used:

| Diagram part | Theme role |
| --- | --- |
| Node and sequence-actor fill | `bg_secondary` |
| Node and actor outline | `border_subtle` |
| Labels and titles | `text` |
| Edges, arrowheads, lifelines | `text_dim` |
| Edge-label backing, knockouts | `bg` |
| Subgraph outline, activation bar | `border` |
| Sequence note | `inline_code_bg` fill, `accent_secondary` outline |
| Pie slices | accents and syntax colours; slice labels `bg` |
| Timeline events, quadrant cells, mindmap nodes | an accent at 20% over `bg` |
| Chart grid lines | `border_subtle` |

Gantt, sankey, xychart, and C4 keep saturated series colours. For **gantt**
specifically, rustlab caps the label wrap at ~42 characters with
deterministic fast text metrics (so the left gutter does not crowd out the
timeline; long names wrap onto a second line and row height grows so
labels do not collide — including on CI hosts without Inter), bumps the
diagram font to 16 px, and derives section / bar hues from
`accent_primary` so bars stay visible on dark themes (the upstream default
base is `border_subtle`, which is too dark on mocha). Gantt SVGs keep an
opaque theme-background canvas (other Mermaid diagrams clear theirs) so
translucent section bands composite against the page colour in PDF and
standalone rasters — not against white, which made light labels unreadably
pale on mocha. The SVG viewBox is padded so bars, bar text, and the last
axis tick are not clipped. HTML wraps each diagram in `figure.mermaid`: on
a normal desktop column the SVG scales to fit so a typical chart is fully
visible; on narrow viewports the intrinsic width is kept and the figure
scrolls horizontally (for deliberately wide charts). PDF places gantt
figures at full `\linewidth`. Sankey / xychart / C4 series colours are
still the renderer's own. LaTeX and PDF always draw diagrams in Latte
(dark text on a light page), like the rest of the printed page. Markdown
output is the original fence, so the viewer (GitHub, Obsidian) picks the
colours.

**Gantt directives.** `dateFormat`, `axisFormat`, `excludes weekends`, and
similar lines are accepted by the grammar but **not applied** by
`mermaid-rs-renderer` today — tick labels are always `YYYY-MM-DD`, and
weekend exclusion is ignored. Use absolute dates and `after <id>` for
dependencies. Example notebook: `examples/notebooks/mermaid_gantt.md`.

**Caching.** Each rendered diagram is hashed (BLAKE3) over its source and
theme, and cached under `plots/<notebook>/.cache/`. Re-renders only redraw
diagrams whose source or theme has changed. Delete `.cache/` to force a
full rebuild.

**Disabling.** Build `rustlab-notebook` with `--no-default-features` to
drop the renderer (and its `resvg`/`usvg`/`fontdb` dep tree). Mermaid
blocks then emit verbatim source plus a one-time warning.

### Interactive widgets: ```` ```rustlab-widget ```` blocks

Under [`notebook watch`](#live-preview-with-notebook-watch) you can embed
live controls — a slider, a number input, or a set of option buttons —
whose values feed into code blocks. Drag the control and the notebook
re-runs the blocks that depend on it, in place. This turns a static
report into a "what does this filter look like at every cutoff?" explorer
without editing the source.

A widget is declared with a fenced block tagged `rustlab-widget` whose
body is TOML. Code reads the current value with the `widget("name")`
builtin:

````markdown
```rustlab-widget
name = "cutoff"
type = "slider"
min = 0.1
max = 10.0
step = 0.05
default = 1.0
label = "Cutoff (Hz)"
```

```rustlab
fc = widget("cutoff");
t = linspace(0, 1, 500);
plot(t, sin(2 * pi * fc * t));
```
````

That fence sits immediately above the cell, so HTML (watch and batch)
draws the slider in a panel to the left of the plot. `examples/notebooks/widget_panel.md`
is the same layout. `examples/notebooks/widgets_demo.md` keeps full-width
bars because a heading and a paragraph sit between its controls and the plot.

**Widget types (v1):**

| `type` | Required keys | Optional keys | `widget()` returns |
|---|---|---|---|
| `slider` | `name`, `min`, `max`, `default` | `step`, `label`, `run` | number |
| `number` | `name`, `default` | `min`, `max`, `step`, `label` | number |
| `option` | `name`, `choices`, `default` | `label` | string |

`run` is slider-only. Omit it, or set `run = "live"`, and the watch page
sends the value while the thumb moves (`input`, debounced). `run = "release"`
updates the readout during the drag and sends the value when the thumb is
released (`change`). `run` on a `number` or `option`, and any key the table
does not list, is a widget error (a `[!CAUTION]` callout).

An `option` widget renders as a set of radio buttons:

````markdown
```rustlab-widget
name = "window"
type = "option"
choices = ["hamming", "hann", "blackman"]
default = "hann"
label = "Window"
```
````

**How it behaves:**

- **Live re-render.** Moving a control sends its value to the watch
  server, which re-runs the affected blocks and pushes the new output to
  the page. Re-render is *scoped*: only the first block that reads the
  changed widget and everything downstream re-run — earlier blocks are
  served from cache, so large notebooks stay responsive.
- **State is server-side and ephemeral.** Values are not written back to
  the `.md` and do not survive a server restart. Reloading the source
  keeps a control's current value as long as its declaration is
  unchanged; if you change a widget's type or range (or remove it), it
  resets to the declared default.
- **Validation.** Out-of-range numbers clamp to the declared bounds and
  an `option` accepts only a declared choice; invalid updates are ignored.
- **Placement.** One or more `rustlab-widget` fences immediately before
  a rustlab cell — only blank lines and cell directives (`<!-- grid: -->`,
  `<!-- hide -->`, `<!-- details: -->`, `<!-- caption: -->`,
  `<!-- code: -->`) between them — become that cell's control panel: one
  card, controls in a 16rem column, the plot on the right. Under 800px
  the controls stack above the plot. The panel lives inside the cell's
  section, so it does not collide with the comments column. A heading,
  paragraph, list, callout, or other fence in between leaves each widget
  as a full-width bar. A bar that a later cell reads shows
  `drives: Figure N`, linking to that cell's plot (`#plot-N` or `#anim-N`;
  the label is always "Figure"). A panel does not repeat the link. A
  widget change outlines the plots that re-rendered for that change.
  The page sends a request id with the value; the server echoes it on
  that render's update. A file save does not carry the id, and a
  preempted widget render publishes nothing, so neither one flashes.
  What re-runs
  is unchanged: the first block that reads the widget, and everything
  downstream.
- **Outside the watch server** — batch `notebook render` — `widget("name")`
  returns the declared **default**, so the artifact is a snapshot at
  default values. Batch HTML uses the same panel or bar, with every
  control disabled and the note
  `default values — open with notebook watch to interact`. Markdown,
  LaTeX, PDF, and JSON still show the label and the value
  (Markdown `**Label:**` plus the value in backticks; LaTeX `\textbf{Label:}` and `\texttt{value}`), not a control.
- A malformed `rustlab-widget` block renders as a `[!CAUTION]` callout and
  is skipped; `widget("name")` for an undeclared name is a hard error in
  that code block (a renamed widget surfaces immediately rather than
  silently using a default).

Widgets are opt-in per notebook: a notebook with no `rustlab-widget`
fences renders exactly as before.

### Callouts: `> [!NOTE]` (preferred), `<!-- note -->` (legacy)

The renderer accepts the GitHub / Obsidian-native blockquote callout
syntax — both targets render it as a styled box natively, so the same
source displays correctly on GitHub, in Obsidian, and through rustlab.

```markdown
> [!NOTE]
> The `nfft` you pass to `stft` is rounded up to the next power of two.

> [!TIP] Heads up
> Optional title after the type tag.

> [!IMPORTANT]
> Critical fact the reader must not miss.

> [!WARNING]
> `freqz` returns frequencies in Hz only when `fs` is supplied.

> [!CAUTION]
> Lossy operation — verify on a copy first.
```

Recognised types (case-insensitive): `NOTE`, `TIP`, `IMPORTANT`,
`WARNING`, `CAUTION`. Aliases: `INFO` → Note, `HINT` → Tip,
`DANGER` → Caution. The Obsidian-only `+` / `-` foldable suffix
(`> [!WARNING]+`) is parsed and silently consumed — every output
format renders the static box.

The body continues for as many contiguous `>` lines as follow; a blank
line ends the callout. Markdown inside the body (links, inline math,
emphasis) is rendered normally.

**Legacy syntax (still supported).** The original HTML-comment form
keeps working for backward compatibility:

```markdown
<!-- note -->
Single-paragraph callout, ends at blank line or heading.

<!-- tip -->
Or use an explicit closing tag for multi-paragraph bodies.
<!-- /tip -->
```

When the markdown emitter (`-f markdown`) re-renders a notebook, it
emits the GFM-native syntax regardless of which form the source used,
so legacy notebooks auto-migrate on the next render.

In HTML output, each callout renders as a titled box coloured by kind.
In LaTeX/PDF output, callouts are the same kind of titled card (a
breakable box, coloured title, 4pt left border). Exercises are a card
too; the solution is printed under a Solution label rather than
collapsed, because a PDF has no disclosure.

### Exercises and solutions: `<!-- exercise -->`, `<!-- solution -->`

`<!-- exercise -->` on its own line begins a numbered exercise block.
Exercises are numbered automatically in document order (Exercise 1,
Exercise 2, ...). An optional `<!-- solution -->` tag inside an exercise
begins a collapsible "Show solution" section.

Blocks auto-close on the next `<!-- exercise -->` or at end of document,
so no explicit closing tag is required. They do **not** auto-close at the
next heading: put sections that should stay outside the last exercise
(e.g. `## Connections`) *above* the exercises block, or they are pulled
into it.

````markdown
<!-- exercise -->

Design a 32-tap Hamming-window lowpass filter with cutoff at 2 kHz.

<!-- solution -->

```rustlab
h = fir_lowpass(32, 2000, 16000, "hamming");
plot(freqz(h, 512, 16000))
```

<!-- exercise -->

Compare the main-lobe width against a rectangular window of equal length.
````

Solutions render as a collapsed `<details>` widget (HTML summary
"Show solution"; markdown summary "Solution") so readers can attempt
the exercise before revealing the answer. Markdown output emits a
matching `</details>` when the solution closes (next exercise, later
solution, or EOF), so GitHub does not swallow the rest of the page.
LaTeX/PDF print the solution under a Solution label instead of a
disclosure.

## Highlights and comments

Notebook prose can carry Obsidian highlights and comments. They live in
the `.md` file. HTML, JSON, and `notebook watch` draw them. PDF and
LaTeX leave them out unless you pass `--comments`.

```markdown
Group delay is ==constant== %%#c1: only for linear phase%%.

%%#c2 @ada 2026-10-09: why this cutoff?%%

%%#c3: comment on the next cell%%
```rustlab
x = 1
```
```

`==text==` is a highlight. `%% ... %%` is a comment. A comment on the
same line as a highlight, with one space between them, is bound to that
highlight. Two spaces leave it unbound. A comment whose first and last
lines are only `%%` is a block note. Optional header fields, before a
colon, are `#cN`, `re #cN` (a reply), `@name`, and `YYYY-MM-DD`.

A whole-line `%%` immediately before a fence, or before that fence's
`<!-- hide -->` / `code:` / `caption:` / `details:` / `grid:` lines,
comments on the cell. A blank line between the comment and the fence
unbinds it. Marks inside a code fence, inline code, or math are literal. A
backslash escapes a delimiter: `\==`.

**Code fences are never rewritten.** This holds for every fence
(` ``` ` and `~~~`, any info string, including `rustlab`, `python`,
`text`, mermaid, and widget). Render, `strip`, `--no-comments`, and
`--comments-style` leave the fence bytes alone, so `a == b`, a `%%`
in a string, and a `%%` comment line inside the cell stay in the
listing and in the program. A cell comment is only ever a `%%` line
inserted above the fence and its `<!-- hide -->` / `code:` /
`caption:` / `details:` / `grid:` lines. It is not written inside the
cell. `POST /annotate` rejects any insert, edit, or delete whose
offsets fall inside a fence or its info string (400, file unchanged).
The one exception is a cell insert, and that write names the opening
fence line and places the `%%` above the directive stack. Highlight is
not offered for a code-cell selection. A notebook with a cell comment
executes the same cell source, and produces the same output and
figures, as the same notebook without that comment.

HTML draws a highlight as `<mark>`. Every comment — inline, block,
cell, and its replies — is a card in a right margin column, never in
the paragraph. The prose keeps a numbered superscript (`[1]`) on the
highlight. A block note and a cell note get the same number in the
gutter of that paragraph or cell. The card header is the number,
`@author`, and the date. The `#cN` id is `data-cm-id` and the card's
tooltip, not printed text. Replies are indented inside the parent
card. Edit and Delete are one compact row.

When comments are shown, each section reserves a 14rem column
(`--rl-cm-col`, 224px at the default font size) beside the prose. A
handle on the column's left edge drags that width, from 10rem up to
40% of the viewport. Arrow keys move it by 16px, Home and End jump to
the ends, and a double-click restores 14rem. The width is kept in
`localStorage` for that browser (`rl-cm-col-px`). Collapse leaves a
2.5rem strip of the numbered markers (`rl-cm-collapsed`). A static directory
page with the file browser and the contents sidebar keeps that column
and shrinks the prose to make room. `notebook watch` does not reserve
those columns, so the comment margin sits beside a wider article. Cards are one full-width column. A small
script stacks them: the first card whose marker is on a line sits
level with that line, and the others on that line stack under it. A
later card starts at its own marker, or below the previous card when
that card still occupies the line. A note taller than about six lines
is clamped, with a **more** control that expands it, so one long note
does not push the rest of the column far from its markers. A card that
does sit below its marker draws a short connector in the gap and
shows its number larger. The margin grows with the lowest card, so a
note is not clipped at the end of the section. Opening the
source pane narrows that pane and shifts the page, so the pane does
not cover the comment column. Hovering or focusing either the marker
or the card emphasizes both. With scripting off, the cards stay in
that column in document order, at full height. Turning **Comments** off sets the column width to zero
and hides the cards, the markers, and the resize handle, so the prose
takes the width back. On `notebook watch` that switch is in the `⋯`
menu, next to **Show changes**, and the toolbar itself stays `⋯` and
**Source**. On a static HTML page the same checkbox stays in the page
header, where it still works with scripting off. The choice is stored
in `sessionStorage` for that tab (`rl-comments-visible`). A dot on `⋯`
appears when comments are hidden; leaving them on does not. `--no-comments`
on static HTML omits the marks, so there is no column. A viewport under 800px cannot fit
the column: the cards move to a Comments drawer at the bottom of the
section, and a dragged or collapsed width is ignored. They stay out
of the paragraph. The handle sits in the gap, so it does not cover the prose or a
widget in that column. The note colors come from
the active Catppuccin theme (`--rl-cm-mark-bg`, `--rl-cm-note-bg`,
`--rl-cm-note-border`) and stay readable on all four palettes.

`--comments` and `--comments=on` turn notes on. `--no-comments` and
`--comments=off` turn them off. Passing both is an error. HTML, watch,
markdown, and JSON default to on. PDF and LaTeX default to off: the
highlight's words stay, and the `%%` comment is dropped. `--comments`
on PDF uses `\hl` (a light yellow, `rlhl`) and a numbered
`\marginpar` for inline, block, and cell notes (a footnote inside a
table, where a margin note does not fit). The note body is escaped
text: `$` and `\` are characters, not math or commands. A `%%` note
that contains `$...$` still pairs, so with comments off (the default)
that math is deleted with the note and is not compiled. The prose gets the same
superscript number as the HTML marker, and the note starts with that
number in bold. A reply is indented under its parent. A thin rule and
`marginfix` keep stacked notes from running together. The space
between a highlight and a following `%%` is not left in front of the
sentence's punctuation. The right margin is widened to 2.15in so the
1.7in note column stays on the page.
`--no-comments` on markdown unwraps `==` and deletes `%%`, including
a reply and a cell comment, and tidies the space or blank line the
note left behind. `rustlab-notebook strip` does that same cleanup and
writes GitHub-ready Markdown. A single file with neither `-o` nor
`--in-place` is printed to stdout and left unchanged on disk (a
terminal also says so). Pass `--in-place` to rewrite the file, or
`-o <PATH>` to write a copy. A directory needs one of those two; there
is no dry-run flag. It does not rewrite a code fence, and it does not
follow a symlink: a symlinked input is refused, and a symlink inside a
directory is skipped. `README.md` is included, the same as any other
`.md` file. `clean` is a different command: it strips the
generated header and output sentinels, in place by default, and it
leaves comments in the file.

`--comments-style` is markdown-only. `keep` (the default) leaves `==`
and `%%`. `footnotes` turns each note into a GitHub footnote (`[^c1]`)
and each highlight into `<mark>`. `callouts` turns each note into an
Obsidian callout (`> [!note]`) and leaves `==`, so a vault still shows
the highlights. `--no-comments` cannot be combined with `footnotes` or
`callouts`. Default `--obsidian` still passes `%%` through. Obsidian's
own preview hides those comments; rustlab HTML, `watch`, and a PDF
rendered with `--comments` are where the notes are visible.
`--comments-style=callouts` is the option that makes the notes visible
inside Obsidian.

`~/.rustlabrc` `[notebook] comments = "on"` or `"off"` is the default
when the command does not pass a flag.

`notebook check` reports:

| Code | Meaning |
|------|---------|
| W006 | unclosed `==` |
| W007 | unclosed or stray `%%`. A printf `%%` inside `${expr:format}` or `\${expr:format}` is a percent sign, not a comment |
| W008 | a mark split by a blank line, heading, or fence |
| W009 | nested `==` or `%%` |
| W010 | duplicate `#cN` |
| W011 | `re #cN` whose id is not in the file |
| W012 | a well-formed `%%` with no `#cN` |

`--fix` does not insert ids. An unclosed `%%` is W007 only. A bare
`==` with no comment is not W012.

`notebook watch --annotate` lets you add a highlight or comment from
the page. `--editable` implies `--annotate`. The menu opens on a
highlight, a note, a code cell, or a run of plain text. Right-clicking
an existing note offers Edit comment and Delete. A plain-text selection
offers Add comment and Highlight. A code cell offers Add comment only.
The menu and the comment popover open next to the selection, clamped
to the window, above the contents sidebar and the file browser. The
popover is a small card: an optional Name field, a full-width comment
box, then Cancel, Highlight only, and Save comment. Ctrl+Enter or
Cmd+Enter saves. Esc cancels. The comment box is focused when the card
opens. The highlight stays marked while the menu is open. Edit
and Delete on a card are one row of small buttons. A selection that
crosses markdown syntax has no source span, so the menu does not
open. File offsets are stamped only while annotating, and only on text
the markdown parser already treated as text, so headings, lists,
tables, and the other block syntax match a page that is not annotating.
A `%%` before a
`bash`, `python`, `toml`, `yaml`, `yml`, or `text` fence stays a prose note. The browser sends
`POST /annotate/{slug}` with `If-Match` set to the source hash stamped
on the page. A mismatch is 409 and the file is not written. A target
inside a code fence is 400 and the file is not written. A successful
write returns the new source hash. The page stores it, and a toast
offers Undo for that one write. Undo posts `{"op":"undo"}` on the same
route and the same `If-Match` check. The server restores the bytes
from before that write. It does not accept a file body from the
browser. Annotate and undo use the same write checks as `POST /save`:
the path must resolve to a `.md` file inside the jail (the notebook's
own directory when `--jail-root` is unset; symlinks are followed), and
the document that would be written must not add an SVG prose image the
file does not already reference. The write replaces the canonical `.md`
by renaming a temporary file in that directory over it. A comment body
may not contain `\`, `$`, `%%`, `==`, or a fence line. A notebook over
1 MiB, or one that would end up with more than 400 comments, is refused.
A comment or highlight whose text is
`![x](eval.svg)`, `![[eval.svg]]`, or `<img src="eval.svg">` is refused
(400, file unchanged) when that SVG is new. The same mention inside a
code fence or inline code is not a prose image and is kept. Deleting
the only reference is allowed; undoing that delete is refused, because
undo would put the SVG back. Undo is one level, for this `watch`
process. Git history is
the durable archive: deleting a comment removes it from the file, and
the commit that added it is how you get it back later. The path
is the notebook on disk, inside the file jail. Host and Origin must be
loopback. Right-click (or the ContextMenu key, or Shift+F10) opens the
menu. Shift+right-click keeps the browser menu. A touch or pen
`pointerup` opens the comment popover. A mouse `mouseup` does not. The
name field is remembered in `sessionStorage` (`rl-comment-name`) for
that tab. Edit and Delete sit on the note card. Adding a comment while
Comments is unchecked still saves it and shows a short confirmation.
The reviewed/accepted checkbox is not implemented.

One person uses one working copy. Git push and pull share the comments.
`If-Match` notices that this copy changed under the page. It is not a
lock for two people on one server.

## Color themes

Notebook HTML, LaTeX, and PDF share one palette type (`ThemeColors` in
`rustlab-plot`). Built-in schemes are the four [Catppuccin](https://github.com/catppuccin/palette)
flavors; CLI aliases keep the old flags working:

| `-t` / `--theme` | Scheme | Mode |
| --- | --- | --- |
| `mocha` or `dark` (default) | Catppuccin Mocha | dark |
| `macchiato` | Catppuccin Macchiato | dark |
| `frappe` | Catppuccin Frappé | dark |
| `latte` or `light` | Catppuccin Latte | light |

Mode (CSS `color-scheme`) is derived from the background's sRGB relative
luminance (&lt; 0.5 → dark), not from pointer identity against the Mocha
static. LaTeX and PDF ignore the theme and are always Latte on white
paper. `-t` also takes the name of a theme file, and `--theme-file PATH`
takes one by path; see [Theme files](#theme-files) and
[Choosing a theme](#choosing-a-theme) for where the default comes from.

### Catppuccin → `ThemeColors` mapping

The same role map is used for every flavor:

| `ThemeColors` field | Catppuccin token |
| --- | --- |
| `bg`, `plot_bg` | `base` |
| `bg_secondary`, `output_bg` | `mantle` |
| `text` | `text` |
| `text_dim` | `subtext0` |
| `border`, `inline_code_bg` | `surface0` |
| `border_subtle` | `surface1` |
| `accent_primary`, `syn_keyword` | `mauve` |
| `accent_secondary`, `syn_function` | `blue` |
| `accent_tertiary` | `sapphire` |
| `code_bg` | `crust` |
| `error_text` | `red` |
| `syn_number` | `peach` |
| `syn_string` | `green` |
| `syn_comment` | `overlay0` |
| `syn_operator` | `sky` |
| `footer_text` | `surface2` |

`error_bg` and `plot_grid` are local tints (not named Catppuccin tokens).

Backgrounds stay those stock tokens. A font role whose stock swatch is
under WCAG AA (4.5:1) on a surface it is actually painted on — page,
code panel, output panel, sidebar, table head, or (for Latte) white
PDF paper — is lightness-adjusted and keeps its hue. Two roles that
share a stock token can therefore use different hexes: a heading also
sits on the sidebar and the border, while a keyword sits only on the
code panel. `notebook watch` paints CodeMirror tokens with the same
roles, so the editor does not keep the library's dark-blue or
yellow-gray defaults.

### HTML CSS custom properties

HTML (notebook pages, the directory index, and `watch` chrome) emits the
resolved palette on `:root` as `--rl-*` tokens — kebab-case of the
`ThemeColors` fields (`bg_secondary` → `--rl-bg-secondary`). Those 33
color names are unchanged. After them, the same `:root` block declares
design tokens whose values are the literals the stylesheet already
used: system font stacks (`--rl-font-body`, `--rl-font-heading`,
`--rl-font-mono`; no font files and no `@font-face`), `--rl-font-size`
(`medium`), `--rl-line-height` (`1.7` on prose), `--rl-measure`
(`960px`; the index column stays `720px`), radii, a `1px` border, a
six-step space scale, table mixes, callout and link colors,
`--rl-focus-ring` (`auto`, declared and not applied), eight plot-series
colors, and one shadow. A rule that reads a new token keeps the old
literal as the `var()` fallback, so stripping the new declarations
restores the previous stylesheet. The default theme is Mocha. Plotly /
SVG plots still take colors from `ThemeColors` directly; `--rl-plot-bg`,
`--rl-plot-grid`, and `--rl-plot-1` … `--rl-plot-8` are declared for a
later pass and do not restyle traces. PDF and LaTeX stay Latte on white.

`notebook watch` adds four tokens of its own in the toolbar stylesheet
(not in a static page's `:root`): `--rl-shadow-color` (menus, source
pane, drawer, comment popup, each at its own opacity), `--rl-scrim` (the
contents drawer backdrop, at 28%), and `--rl-banner-bg` /
`--rl-banner-text` (the "disconnected" banner). Every colour the watch
chrome paints comes from a token, so a theme file reaches all of it.

### Theme files

A theme file is TOML named `NAME.toml`. It names a parent with `inherits`
(a builtin or another theme file; default `mocha`) and overrides any of
the roles and design tokens. Everything not set comes from the parent.

```toml
# themes/course.toml
inherits = "latte"

[palette]                  # private swatches, used by name below
brand = "#5b21b6"
ink   = "#1b1b1f"

[colors]                   # roles: #RGB, #RRGGBB, or a palette name
accent_primary = "brand"
text           = "ink"
plot_grid      = "#0000002e"   # only plot_grid may carry alpha

[typography]
body    = ["Charter", "Bitstream Charter", "Georgia", "serif"]
heading = ["system-ui", "Segoe UI", "Helvetica Neue", "Arial", "sans-serif"]
mono    = ["JetBrains Mono", "ui-monospace", "monospace"]
measure = "72ch"           # content width
line_height = "1.6"
size    = "17px"           # or medium

[shape]
radius = "4px"             # also radius_sm, radius_lg, border_width

[space]
3 = "1.25rem"              # steps 1 to 6 of the spacing scale
```

- **Top-level keys:** `name` (optional; defaults to the file stem, and a
  discovered file's `name` must equal its stem), `inherits`, `[palette]`,
  `[colors]`, `[typography]`, `[shape]`, `[space]`. Anything else is an
  error naming the file and key. `[dark]`, `[print]`, `[plot]`, and
  `[table]` are later phases of the theme plan and are refused for now.
- **Roles** (`[colors]`) are the `ThemeColors` field names: `bg`,
  `bg_secondary`, `text`, `text_dim`, `border`, `border_subtle`,
  `accent_primary`, `accent_secondary`, `accent_tertiary`, `code_bg`,
  `output_bg`, `inline_code_bg`, `error_bg`, `error_text`, `plot_bg`,
  `plot_grid`, `syn_keyword`, `syn_function`, `syn_number`, `syn_string`,
  `syn_comment`, `syn_operator`, `footer_text`, `cm_mark_bg`,
  `cm_note_bg`, `cm_note_border`, `dx_add_bar`, `dx_mod_bar`,
  `dx_del_bar`, `dx_add_line`, `dx_del_line`, `dx_add_word`,
  `dx_del_word`, and the watch-only `shadow`, `scrim`, `banner_bg`,
  `banner_text`.
- **Values** follow a closed grammar (see `docs/security.md` § H7):
  colours are hex or a palette name, fonts are lists of family names that
  end in a generic family (system fonts only; no font files, `url()`, or
  `@font-face`), and lengths are a number with `px`, `rem`, `em`, `ch`,
  or `%`. Anything else is a load error.
- **Names** are lowercase letters, digits, `-`, and `_`. A file cannot use
  a builtin name (`mocha`, `macchiato`, `frappe`, `latte`, `dark`, `light`)
  or a name reserved for the next builtins (`catppuccin`, `clean`,
  `paper`, `docs`, `contrast`).
- **Inheritance** is resolved depth first; a cycle is an error that prints
  the chain (`a -> b -> a`). A palette is inherited too.
- **Mode** (`color-scheme`) follows the resolved `bg`, as for builtins.
- LaTeX and PDF still print Latte on white paper. Plots in HTML and
  Markdown use the theme's `plot_bg`, `plot_grid`, and `text`.

**Where named themes are found**, after the builtins:

1. the project's `themes/` directory, next to the nearest `rustlab.toml`
   (or the directory `[notebook] theme_dir` names, relative to
   `rustlab.toml`; refused if it leaves the project root);
2. `$XDG_CONFIG_HOME/rustlab/themes/` (default `~/.config/rustlab/themes/`).

A discovered file whose real path is outside its directory (a symlink
out) is refused.

### Choosing a theme

First match wins:

1. `--theme NAME` / `--theme-file PATH` on `render` or `watch`;
2. notebook frontmatter `theme: NAME` (a name, never a path; per notebook,
   so a directory can mix themes);
3. `rustlab.toml` `[notebook] theme`;
4. `~/.rustlabrc` or `$XDG_CONFIG_HOME/rustlab/config.toml`
   `[notebook] theme`, then `[plot] theme`;
5. `mocha`.

`rustlab.toml` is found by walking up from the notebook's directory (the
input directory for a directory render, the served path for `watch`) to
the first directory that has one. The walk stops at the first directory
with a `.git` entry (a directory, or a file as in a worktree or
submodule) and at `$HOME`: that directory is checked, nothing above it
is. With neither, it goes up to the filesystem root. A `rustlab.toml`
above the repository root is never read. It accepts only:

```toml
# rustlab.toml at the project root
[notebook]
theme = "course"          # any theme name
theme_dir = "styles/themes"   # optional; default themes/
jail_root = "."           # optional; see "Path jail" below
file_browser = false      # optional; drop the collection file browser

[site]                    # optional; HTML pages only, see "Site chrome"
brand = { label = "Kreeger Labs", href = "https://kreegerlabs.com/" }
nav = [
  { label = "Notebooks", href = "/notebooks/" },
  { label = "About", href = "/about/" },
]
footer = "© 2026 Kreeger Labs"   # "" removes the footer
stylesheets = ["https://kreegerlabs.com/css/site.css"]
```

`file_browser = false` removes the file browser from directory HTML (every
notebook page and `index.html`) and from the `notebook watch` drawer, like
`--no-file-browser`. `--file-browser` / `--no-file-browser` on the command
line override it. See [Page navigation](#page-navigation).

Other keys warn and are ignored. A name that cannot be resolved is an
error that names the file that set it. In `notebook watch` a bad
frontmatter name logs a warning and the page keeps the server's theme.

### Checking contrast

Every theme is checked against the same WCAG 2.x pair list the builtins
are tested with (`rustlab_plot::contrast`): 4.5:1 for text and 3:1 for
large text, field boundaries, state indicators, and focus rings, on every
surface the HTML page and the watch chrome paint each role on, including
computed ones (table head and stripe, a button at partial opacity).

- `render` and `watch` print one warning per failing pair and carry on.
- `render --theme-contrast=error` exits 1 before writing anything when the
  theme fails a pair. This is separate from `--strict`, which is about
  cell errors.
- `rustlab-notebook theme check NAME|FILE` prints the full table and exits
  1 on a failing pair or an invalid file.

```sh
rustlab-notebook theme list                 # builtins and discovered files
rustlab-notebook theme show course          # resolved tokens as CSS
rustlab-notebook theme check course         # validation + contrast table
rustlab-notebook theme check themes/x.toml  # a file by path
rustlab-notebook theme list --dir notes/    # start the rustlab.toml search elsewhere
```

### Site chrome

A plain-HTML site can put its own brand, nav, footer, and stylesheet on
every page without rewriting the HTML after each render. Everything below
applies to HTML: single-file and directory `render` (notebook pages and
`index.html`) and the `notebook watch` page. Markdown, LaTeX, PDF, and
JSON ignore it.

**`rustlab.toml` `[site]`** (plain text and URLs only):

| Key | Value | Effect |
| --- | --- | --- |
| `brand` | `{ label = "…", href = "…" }` | Bold link at the left of the top bar, in the theme's `accent-primary`. |
| `nav` | array of `{ label, href }`, at most 32 | Links after the brand, in `accent-secondary`. At 768px and narrower they fold into a **Menu** disclosure (native `<details>`, no script); the bar then drops Previous / Next and the page title (both stay in the page, below and above the content) and clips the breadcrumb. |
| `footer` | string | Replaces "Generated by rustlab-notebook". `footer = ""` removes the `<footer>` element. |
| `stylesheets` | array of URLs, at most 32 | `<link rel="stylesheet">` after the built-in `<style>`, so its rules win ties. |

The breadcrumb (Index / title) and Previous / Next stay in the same bar,
after a thin divider. The header fragment and the bar are fixed to the top, and the
footer text and footer fragment are inside `<main>`, so on notebook pages
(whose `<body>` is a flex row) and on the index they stack above and
below the content, never beside it. Labels and the footer are escaped and may not
contain control characters. An href is `http(s)://host…`, a relative or
root-relative path, `?query`, or `#fragment`; a stylesheet is
`http(s)://host…` or a path. `javascript:`, `data:`, other schemes,
`//host`, and URLs with whitespace, quotes, `<`, `>`, or a backslash are
refused with the key (`site.nav[2].href`) before anything is written.
Unknown keys warn.

A relative href or stylesheet (no leading `/`, `#`, or `?`) is relative
to the output root. In a directory render, a page in `ch2/` gets
`../about.html` for `about.html`. Root-relative (`/about/`) and absolute
URLs are written as given. In `notebook watch` relative URLs are left as
written.

**Command line** (`render` and `watch`, HTML only; flags override the
toml):

```sh
rustlab-notebook render notebooks/ -o site/ \
  --header-html site/header.html \
  --footer-html site/footer.html \
  --stylesheet https://kreegerlabs.com/css/site.css \
  --stylesheet /css/notebooks.css
```

- `--stylesheet URL` (repeatable) replaces `[site] stylesheets`.
- `--header-html FILE` inserts the file right after `<body>`, inside a
  `<div class="rl-site-header">` fixed at the top of the page. It is
  `--rl-site-header-h` tall (default `3rem`); set that on `:root` in your
  stylesheet to match your header. The top bar, sidebar, file browser,
  watch drawer, and content all move down by it.
- `--footer-html FILE` inserts the file right before `</main>`, after the
  footer.
- The fragments are **trusted HTML**, inserted as written, for people who
  control both the site and the build. They are read once at startup
  (at most 256 KiB) and must be inside the path jail: the input
  directory, the notebook's own directory for one file, or `--jail-root`.
  In watch the page CSP still blocks a script in them.

**Watch.** `[site]` and the three flags apply to the served page. The
page CSP gains each absolute stylesheet's origin in `style-src` and
nothing else (see `docs/security.md` H8):

```text
style-src 'self' 'unsafe-inline' https://kreegerlabs.com;
```

Fonts and images that the stylesheet loads from its origin stay blocked
in watch (`font-src 'self'`, `img-src 'self' data: blob:`). Watch does
not serve a relative stylesheet; it warns and the preview gets a 404.
Static HTML has no CSP.

Class names for custom CSS: `.rl-site-brand`, `.rl-site-nav`,
`.rl-site-menu`, `.rl-site-sep`, `.rl-site-header`, and
`body.rl-has-site-header`. These may change in the CSS scoping phase of
`dev/plans/notebook_themes.md` (Phase 5), with a migration note.

## Output Formats

### HTML (default)

HTML with Plotly and KaTeX loaded from a sibling `assets/` directory
(vendored in the binary, written once per output directory — not a CDN,
and not inlined into each page). A single notebook writes `assets/`
next to the `.html`. A directory render writes one `{out}/assets/` and
nested pages reference it with `../`. Open the HTML from that folder;
`file://` needs no network. `notebook watch` serves the same bytes at
`/assets/` instead of copying them.

The page also has:
- Catppuccin themes via `-t` / `--theme`: `mocha` (default; alias `dark`),
  `macchiato`, `frappe`, `latte` (alias `light`), or a theme file
  (`-t NAME`, `--theme-file PATH`). The default comes from frontmatter
  `theme:`, then `rustlab.toml`, then `~/.rustlabrc` `[notebook] theme`
  (or `[plot] theme`); a flag always wins (see
  [Choosing a theme](#choosing-a-theme)). The initial source-disclosure state is `[notebook] code` (`"open"` or
  `"collapsed"`, default open), overridable per notebook and per cell
  (see `<!-- code: -->` above). An invalid `code` value warns once and
  falls back to open.
- Interactive Plotly charts (zoom, pan, hover) — chart colors match the theme
- KaTeX formula rendering
- Navigation sidebar from headings (`--no-toc` omits it on a single HTML file)
- Syntax-highlighted `` ```rustlab `` cells. Colors come from the same
  lexer rules as the interpreter (`#` and `%` comments, keywords, strings,
  numbers, operators, call-like names) and follow the Catppuccin theme.
  Token text is escaped HTML (`<span class="syn-*">`); there is no
  client-side highlighter. Fences tagged `bash`, `python`, `toml`, or
  `yaml` (`yml` too) use those same token colors; a `text` fence is
  uncolored on the printed-output background. TOML and YAML fences are
  not executed. Other fence tags, inline code, and printed output are
  not highlighted.
- Responsive layout (sidebar collapses on mobile)

### Markdown (`--format markdown`)

Produces a single `.md` file plus a `plots/<name>/` directory of SVG
images. The `.md` is suitable for committing to a GitHub repo — pairs
of `notebooks/<slug>.md` (source) and `book/<slug>.md` (rendered) is
the convention shipped in our Makefile templates.

**Links that leave the notebook collection are rewritten for the output file.** A relative link whose target exists and sits outside the notebook directory — `[parmap](../../docs/quickref.md)` in `examples/notebooks/`, for example — is rewritten relative to the rendered file. The gallery copy, one level higher, becomes `../docs/quickref.md` in Markdown, HTML, LaTeX, and PDF. A link to another file in the same collection stays as written, and a target that does not exist is left unchanged so a broken link stays visible. Fenced code, inline code, and images are not rewritten. An in-place render and `--format markdown --obsidian` keep the source links.

```
rustlab-notebook render analysis.md -f markdown
# → analysis.md
# → plots/analysis/plot-1.svg, plot-2.svg, ...
```

**Rustlab fences are not recolored on the way out.** `--format markdown`
emits `` ```rustlab `` blocks. GitHub and Obsidian have no rustlab grammar,
so those fences stay plain monospace until a Linguist grammar exists.
HTML and PDF color the same cells.

**Math passes through verbatim.** GitHub's math span handling does not
apply CommonMark backslash-escape or emphasis-pairing inside `$…$` /
`$$…$$`, so the natural LaTeX in the notebook source — `\,`, `\;`,
`\:`, `\!`, `\|`, `^*`, `_*` — reaches GitHub's KaTeX exactly as
written and renders correctly. `--format markdown` emits math spans
verbatim; no rewriting on the way out. The HTML and
`--format markdown --obsidian` paths are likewise verbatim.

(Earlier rustlab releases rewrote these tokens — first to alpha
synonyms like `\thinspace`/`\thickspace`, then to the
`\,` → `\\,` "double-backslash" form — under the assumption that
GitHub stripped the backslash before KaTeX ran. That assumption was
wrong: the rewritten form rendered as a literal `\\;` on github.com.
The rewriter has been removed; if the assumption ever needs to be
revisited, do it with an actual GitHub round-trip, not a unit test.)

#### Raw HTML in prose

HTML output (files and `notebook watch`) sanitises raw HTML written in
prose. Attribute-free formatting tags pass through unchanged — `<b>`,
`<i>`, `<br>`, `<sub>`, `<sup>`, `<kbd>`, `<details>`/`<summary>`,
`<div>`, `<span>`, `<hr>`, table tags, and similar. Any tag that carries
an attribute (`<details open>`, `<span style=…>`, `<a href=…>`) and every
tag off that list (`<script>`, `<iframe>`, `<style>`, …) is
rendered as escaped text so you can see it did not apply; HTML comments
are dropped. One exception: `<img>` with only a quoted `src` and an
optional quoted `alt` is copied under the path jail and emitted as an
`<img>` pointing at that copy (see [Prose figures](#prose-figures)). Any
other attribute, including `onerror`, keeps the tag escaped. Links belong
in markdown syntax; `javascript:` / `data:` / `vbscript:` / `blob:` link
targets are neutralised, and images accept `data:image/*` inline.
Markdown output (`-f markdown`) passes raw HTML through untouched —
GitHub and Obsidian apply their own filters.

#### Path jail for notebook code

Notebook code may only read and write under its jail root: `load`,
`save`, `savefig`, `saveanim`, `run`, `figure("….html")` and
`![[embeds]]` that resolve outside it fail with
`path escapes notebook directory`. A prose image in HTML, `notebook watch`,
or a PDF render is checked against the same root; a path outside it
becomes a missing-figure placeholder and is not copied. The root is the notebook's own
directory for a single-file render, the collection root when you render
or watch a directory (so `ch2/lesson.md` may `load("../data/x.csv")`),
or whatever `--jail-root <DIR>` names (an ancestor of the notebooks — a
root that does not contain them rejects their own relative paths).
Relative paths still resolve
against the notebook's own directory; `sub/../file` is fine when it stays
inside. See `docs/security.md`.

**Setting the jail in `rustlab.toml`.** A project whose notebooks share
code in a sibling folder can set the jail once instead of passing
`--jail-root` on every call:

```toml
# rustlab.toml at the repository root, next to lib/ and lessons/
[notebook]
jail_root = "."
```

```sh
rustlab-notebook render lessons/x.md     # lessons/x.md may now `run "../lib/gpt.rlab"`
rustlab-notebook watch lessons/
```

- The file is the one the theme lookup uses: the nearest `rustlab.toml`
  walking up from the notebook's directory (the input directory for a
  directory render; each named file for `watch a.md b.md`). The walk
  stops at the repository root or `$HOME`, as described under
  [Choosing a theme](#choosing-a-theme).
- `jail_root` is relative to the directory that holds `rustlab.toml`.
  It must be an existing directory whose real path (symlinks followed) is
  that directory or below it. `..` that climbs out, an absolute path, an
  empty string, and a symlink that leads out are errors (exit 2, nothing
  rendered) that name the file and the key; there is no fallback to a
  wider or narrower jail.
- The jail must contain every notebook being rendered or watched;
  otherwise the command stops with an error.
- When `watch` is given several files whose `rustlab.toml` files set
  different jails, or where only some set one, it stops and asks for
  `--jail-root`.
- Order: `--jail-root` > `rustlab.toml` `[notebook] jail_root` > the
  built-in default (the notebook's directory, or the rendered or watched
  directory). Only `--jail-root` can reach outside the project directory.
  `~/.rustlabrc` has no jail key.
- `watch` reads `rustlab.toml` once at start. It prints the jail and the
  file it came from; restart the server after changing it.

### LaTeX (`--format latex`)

Produces a `.tex` file and a `plots/<name>/` directory of SVG images.

```
rustlab-notebook render analysis.md -f latex
# → analysis.tex
# → plots/analysis/plot-1.svg, plot-2.svg, ...
```

The `.tex` file uses `article` class with `lmodern`, `amsmath`,
`booktabs`, `graphicx`, `xcolor` (with the `table` option), `tcolorbox`,
`fancyvrb`, `fvextra`, `xltabular`, `sectsty`, `float`, and `hyperref`.
Formulas render
natively. Plot SVGs are converted to PDF by a fixed-argv Inkscape call
before the engine runs (no TeX shell-escape); the `.tex` includes them
with `\includegraphics` (no `svg` package). rustlab writes a `.pdf`
companion next to each `.svg` so the file compiles with plain `pdflatex`
or `tectonic`. Without Inkscape the `.tex` is still written and a
warning tells you which conversions were skipped. A failing conversion
reports the tail of Inkscape's stderr.

LaTeX and PDF are always Catppuccin Latte on white paper, whatever
`-t` or `~/.rustlabrc` says. `-t` themes HTML and `notebook watch`
only. There is no dark `pagecolor`. Body text is `#4c4f69`. Table rules
and zebra stripes are blends of that text color over the white paper
(30% rules, 11% header, 6% body stripes). Headings
are unnumbered: H1 `#7113ec`, H2 `#094dd3`, H3 `#12747a`. The title
block has no date. Those heading colors are Latte's mauve, blue, and
teal darkened so each clears 4.5:1 on white paper and on the Latte
surfaces HTML uses for the same roles.

Rustlab source cells are colored with `\textcolor` (`rlkw`, `rlfn`,
`rlnum`, `rlstr`, `rlcom`, `rlop`). The token hexes are a smaller
darkening of the same hues than the headings, because they sit on the
code panel (`#dce0e8`) rather than on the border. Comments are italic
typewriter. Each token is LaTeX-escaped. Source, printed output, and
errors sit in breakable `tcolorbox` panels (code background `#dce0e8`,
output `#e6e9ef` with dim text `#56586a`, errors `#fce4e4` /
`#c60e36`) with a mauve left rule. PDF does not collapse the source.
A single plot is centered; `<!-- grid: N -->` uses a row of minipages.
Mermaid figures use the `float` package's `[H]` so they stay with the
heading that introduces them. This path does not use `minted`.

### PDF (`--format pdf`)

Generates LaTeX then compiles to PDF. Requires `pdflatex` or `tectonic`
in PATH, plus `inkscape` to convert plot SVGs to PDF with a fixed argv
(**TeX shell-escape is not used** — see `docs/security.md`). The `.tex`
references plots via `\includegraphics`, not `\includesvg`.

```
rustlab-notebook render analysis.md -f pdf
# → analysis.pdf   (single file — intermediates compile in a temp dir)
```

The `.tex` source and SVG/PDF plots used during compilation live in a
temporary directory that is deleted on completion, so the only artifact
left behind is the requested `.pdf`. If the build fails, the LaTeX log
is preserved next to the requested PDF path as `<stem>.log` so the
failure is debuggable.

**Unicode in prose.** `pdflatex` only accepts the characters its
preamble declares. rustlab ships a table of common math, Greek, arrow,
sub/superscript and box-drawing characters, and when `pdflatex` still
rejects one it recompiles with a fallback for every rejected character:
superscript, subscript and modifier letters (`2ⁿ`, `Aᵀ`), the remaining
Greek letters, `ħ`, set and arrow symbols map to the matching LaTeX
macro; anything else prints as `[U+XXXX]`. A warning on stderr names the
characters and which ones got a placeholder, so you can move those into
`$…$` math or ASCII in the source. A character in prose never fails a
build.

**Directory mode.** One notebook's PDF failure no longer aborts the
build. The error and its `<stem>.log` are reported, the remaining
notebooks still render, and the command exits 1 at the end.

### JSON (`--format json`, for tooling)

Emits a single JSON document on stdout describing every block plus
pre-rendered HTML/SVG. The contract for downstream tools (the Obsidian
community plugin, web viewers, custom export pipelines) — no markdown
re-parsing or plot-rendering on the consumer side.

```
rustlab-notebook render --format json analysis.md > analysis.json
rustlab-notebook render --format json --stdin --cwd notes/ < buffer.md
```

Unlike file formats, JSON:

- writes to **stdout only** (no `--output`)
- accepts source from **stdin** via `--stdin` (essential for editor
  plugins rendering an unsaved buffer)
- takes `--cwd <DIR>` to override the directory used for relative-path
  resolution (`![[embeds]]`, frontmatter). Defaults to the input file's
  parent, or the current working directory under `--stdin`.
- `--pretty` indents for readability; default is compact for piping.

**Schema** (version 1; see `crates/rustlab-notebook/src/render_json.rs`):

```json
{
  "version": 1,
  "title": "Filter Analysis",
  "blocks": [
    { "kind": "markdown", "source": "...", "html": "<h1>...</h1>" },
    {
      "kind": "code",
      "language": "rustlab",
      "source": "x = randn(1, 500); plot(x)",
      "source_hash": "blake3:649cb9a0a241d775",
      "text_output": "",
      "error": null,
      "plots": [{"format": "svg", "data": "<svg>...</svg>"}],
      "hidden": false,
      "details": null
    },
    { "kind": "mermaid", "source": "flowchart LR\n  A --> B",
      "svg": "<svg>...</svg>", "caption": null },
    { "kind": "callout", "callout_type": "NOTE", "title": null,
      "html": "<div class=\"callout callout-note\">...</div>" },
    { "kind": "exercise_start", "number": 1 },
    { "kind": "solution_start" }
  ],
  "diagnostics": []
}
```

**Stability:** `version: 1` is the contract. New optional fields are
non-breaking; consumers must tolerate unknown keys. Breaking changes bump
the version.

**Phase-1 scope:** SVG plots only (no Plotly HTML alternates and no
animation GIFs yet — both are reserved as additional `format` values
for `JsonPlot` in a future minor revision). Mermaid SVG requires the
`mermaid` cargo feature; without it, the `svg` field is `null` and a
diagnostic is emitted.

### Plot output layout

Markdown and LaTeX share one rule: plots are written under
`<output-dir>/<umbrella>/<stem>/` and referenced from the rendered
document as `<umbrella>/<stem>/plot-N.{svg}`. The umbrella is:

- **`plots/`** — default, used by `--format markdown` and `--format latex`.
- **`_attachments/`** — used by `--format markdown --obsidian`, so the
  vault's file pane groups plots out of the way of authored notes.
  Override with `--attachments-dir <DIR>`.

A directory of rendered notebooks therefore contributes one document
file plus one subdirectory under a single umbrella, instead of N
siblings of the form `<stem>_plots/`. HTML embeds plots inline (no
on-disk dir), and PDF is self-contained for the same reason.

Internally, both renderers take two arguments to support this:

- `plot_dir: &Path` — where to write the SVGs on disk
- `plot_href_prefix: &str` — what relative path to embed in the rendered
  document (markdown `![alt](…)` and LaTeX `\includegraphics{…}`)

Splitting "where the bytes go" from "what the document references" is
what lets the on-disk layout be reorganised without touching the
emitter. New output formats that include external plot files should
follow the same shape.

## Frontmatter

Optional YAML frontmatter is parsed before rendering. Three keys are
recognised; unknown keys are ignored silently so the block is safe to
use for arbitrary metadata.

```markdown
---
title: Filter Analysis
order: 2
code: collapsed
author: Jane Doe      # ignored (unknown key)
---

# Filter Analysis
...
```

- `title:` — used as the HTML page title and as the entry label on the
  directory index page. Overrides the `# H1` fallback.
- `order:` (alias `weight:`) — signed integer that sorts entries on the
  directory index page, ascending. Ties break by filename. Entries
  without `order` sort after entries that have one.
- `code:` — `open` or `collapsed` (case-insensitive; quotes optional).
  Initial state of every rustlab source disclosure in this notebook
  that does not set `<!-- code: -->`. Overrides `~/.rustlabrc`
  `[notebook] code`. An unrecognised value warns (`W005`) and is
  ignored, so the rc value or the built-in default (open) still applies.
  LaTeX/PDF ignore it.
- Quoted values (single or double) are unwrapped.

## Project Layout

A typical analysis project:

```
my-project/
  config.toml              # parameters
  data/
    measurements.csv
  notebooks/
    overview.md            # narrative + code + plots
    filter_design.md
    validation.md
  scripts/
    preprocess.rlab           # standalone rustlab scripts
```

## Multi-Notebook Rendering

Render an entire directory of notebooks at once:

```
rustlab-notebook render notebooks/                # → *.html + index.html (mocha)
rustlab-notebook render notebooks/ -t light       # → *.html + index.html (latte)
rustlab-notebook render notebooks/ -t frappe      # → Frappé
rustlab-notebook render notebooks/ -f pdf         # → *.pdf
rustlab-notebook render notebooks/ --title "Lab"  # custom index page title
```

This produces one output file per `.md` file plus an `index.html` linking
to all notebooks (HTML format only). The walk is **recursive**, with the
same listing rule as `watch`: nested notebooks (`ch1/deep.md`) render to
mirrored output subdirectories (`ch1/deep.html`) and appear on the index.
`README.md` (any case, at any depth) is an ordinary notebook and is
rendered. `index.md` and partials (`_name.md`, or anything under a
`_dir/`) are read where needed but never rendered as pages. Each notebook
gets its own independent evaluator — variables do not leak between
notebooks.

Partials are meant to be transcluded via embeds; because they are not
rendered, a body link to `_setup.md` is left as written rather than
pointed at a page that does not exist. `check`/`validate` still lint
partials — they are real source.

### Index page

The auto-generated `index.html` can be customised three ways (first match
wins):

1. `--title <STRING>` — CLI override (directory mode only).
2. `index.md` in the directory — its H1 (or frontmatter `title:`) becomes
   the index page title, and its markdown body is rendered as an intro
   above the list of notebooks. `index.md` itself is excluded from the
   list. Code fences in `index.md` are **not executed** — keep executable
   content in regular notebooks and link to them.
3. Parent directory name — fallback when neither of the above is set.

Entries are sorted by frontmatter `order:` ascending (see Frontmatter
above), with the collection-relative path as a tiebreaker; entries
without `order:` sort after those that have one. Inside one folder, a
`README.md` (any ASCII case) with no `order:` sorts ahead of its
unordered siblings. An explicit `order:` still wins, and a README in
another folder does not jump the path order. `watch` uses the same
rule, so the served listing and the built one cannot disagree.

### Cross-notebook links

Links to other `.md` files are automatically rewritten to match how the
output is published:

```markdown
See [Filter Design](filter_design.md) for details.
```

becomes `<a href="filter_design.html">` in a static render, and
`<a href="/n/filter_design">` when served by directory `watch` — the
server routes a notebook at `/n/<relative-path>` (the `.md` stripped),
so a `.html` href would 404 there. A nested note is
`/n/ch2/notes`, not a stem slug. Fragments survive
(`filter_design.md#anchor` → `filter_design.html#anchor` /
`/n/filter_design#anchor`), titled and reference-style links resolve the
same way, and `[[wikilinks]]` go through the same resolver. A single-file
`watch` still uses `/n/<stem>`.

Lookup order, for both `render` and `watch`:

1. **Page-relative** (CommonMark) — `[x](../ch2/notes.md)` from `ch1/`
   resolves against the linking notebook's directory.
2. **Collection-root-relative** — if that misses and the dest is not
   `./` or `../`, `[x](ch2/notes.md)` and `[[ch2/notes]]` (Obsidian
   wikilinks are vault-relative) are tried from the collection root.
   Static HTML emits the climbed path (`../ch2/notes.html`), not the
   dest as written.
3. **Unique basename** — a bare `[x](notes.md)` that still misses
   matches the one notebook in the collection with that filename. Two
   files sharing the name stay unresolved rather than picking a winner.

PDF and LaTeX output resolves the same links to the sibling `.pdf`
files a directory PDF build emits (`filter_design.md` →
`\href{filter_design.pdf}`), dropping `#anchor` fragments — a sibling
PDF does not share this page's anchors. A same-page `#heading` link is
kept, and the heading emits `\hypertarget`, when that id exists on the
page; otherwise the link text is printed without `\href`.

The rewrite applies only to real links: code spans and fenced blocks are
untouched (`` `[x](a.md)` `` renders literally), as are external URLs
that happen to end in `.md`, absolute paths, and images. `index.md`
resolves to `index.html` statically and to `/` under `watch` (there is
no `index.pdf`, so PDF output leaves it as written).

In a directory render, only links to notebooks the build actually emits
are rewritten. A link to a partial (`_setup.md`), or to a target that
does not exist, is left exactly as written — a visibly broken `.md` link
is easier to notice and fix than a generated `.html` one that 404s while
looking intentional. `watch <file.md>` (single-file) has no collection
to resolve against; leftover `.md` hrefs 404 on the server — watch the
parent directory to enable cross-notebook navigation.

### Page navigation

Every notebook page carries two navigations. The top bar moves between notebooks. The sidebar moves within one.

- The **sidebar** is an in-page TOC built from the H1/H2/H3 headings, in document order. It is omitted when a notebook has no headings, and when the page is rendered with `--no-toc` (one HTML file, or every page of a directory). Either way the content column uses the full width (`body.no-toc`).
- The **topbar** is `← Previous`, the parent link, and `Next →`, alongside the current page title. A directory render labels that parent link Index and points it at `index.html`. A single HTML file has no parent link unless you pass `--index`:

  ```sh
  rustlab-notebook render amplifier_analysis.md -t dark --no-toc --no-comments \
    --index /notebooks/ Notebooks
  ```

  The first value is the href. The optional second value is the label (default Index). The same link is repeated in the footer. `--index` applies only to one HTML notebook; a directory exits with an error and writes nothing. `--no-toc` applies to one notebook or to a directory. Either flag with a format other than HTML exits with an error. A `javascript:`, `data:`, `vbscript:`, or `blob:` href is rejected the same way. `--no-comments` is the existing flag; HTML comments stay on unless you pass it. A static HTML page shows comments read-only. `notebook watch --annotate` is what can edit them.

A **Previous · parent · Next** bar is also appended at the foot of a page that has those links, which is useful after a long read.

Directory HTML (`render` of a folder) adds a third: a **file browser**
fixed on the left of the index page and of every notebook page. It groups
notebooks by their real folders, and each row shows only the file name
(`filters.md`), inside its folder. The whole browser and each folder are
`<details>` disclosures. The root disclosure starts open; closing it
shrinks the column. Every folder starts closed, except the folders that
contain the notebook on this page, so that file stays visible. The index
has no current notebook, so every folder starts closed there. Clicking a
folder summary opens or closes only that folder. The open notebook is
marked. Listing rules match the index (`README.md` included; no
`index.md`, `_` partials, or dotfiles), and the row order matches
frontmatter `order` then path, with `README.md` first among unordered
files in its folder. Single-file `render` has no file browser. LaTeX and
PDF do not.

For a site that supplies its own navigation, drop both columns:

```sh
rustlab-notebook render course/ -o site/ --no-toc --no-file-browser
```

`--no-file-browser` removes the browser from every notebook page and from
`index.html`; `rustlab.toml` `[notebook] file_browser = false` does the
same, and `--file-browser` turns it back on for one run. `--no-toc` removes
the heading sidebar from every notebook page. With both, each page has the
body classes and margins of a single `--no-toc` page: one centred column
(`<body class="no-toc">`). The top bar and the Previous · Index · Next bar
at the foot of each page stay. Both flags are HTML only.

The index page styles only its own markup: the card look is on
`ul.rl-index-list > li > a`, and the heading and footer rules are
`main > h1` and `main > footer`, so a link or list a host adds keeps its own
style. Notebook pages scope their footer the same way.

`notebook watch` uses the same tree and the same outline, but they do
not reserve a column. **Contents** (or `\`) opens one drawer that slides
over the page. Escape, a click outside the drawer, or choosing a file or
a heading closes it. A folder summary only opens or closes that folder.
On a wide window the open drawer does not cover headings or a plot's
title and axis labels: those shift clear of the panel. Under 768px the
open drawer covers the page until it is dismissed. A single-file watch
has the outline and no file tree. The comment margin is unchanged.
`?contents=open` starts the page with the drawer open. `watch
--no-file-browser` (or `[notebook] file_browser = false`) leaves the tree
out of the drawer and the index page, and `watch --no-toc` leaves the
outline out. With both there is nothing to show, so there is no Contents
button; the top bar and the Previous · Index · Next bar stay.

Single-file renders (`rustlab-notebook render file.md`) show the same
chrome, minus the file browser and, unless `--index` is set, the
cross-notebook links and the footer bar. `--no-toc` drops the heading
sidebar on that file. The page layout is otherwise identical to a
collection page.

TOC entries link headings by their anchor: the explicit `{#anchor}` when
one is written, the generated slug (`## Section Two` → `#section-two`)
otherwise — the same ids cross-notebook fragments resolve to.

## Template Interpolation

Embed computed values in markdown prose using `${expr}` syntax:

```markdown
```rustlab
n = 1024;
fs = 16000;
```

This analysis uses **${n}** samples at ${fs} Hz,
giving a duration of ${n / fs:%.3f} seconds.
```

Expressions are evaluated against the shared notebook environment, so
any variable defined in a prior code block is available.

### Syntax reference

| Pattern | Meaning |
|---|---|
| `${expr}` | Evaluate `expr`, insert value as plain text. |
| `${expr:format}` | Same, then apply `sprintf` (e.g. `%,.2f`, `%.3e`). |
| `${expr}$` | **Math-wrap shorthand** when in plain text — emits `$<value>$` so the value renders as inline math. |
| `$X = ${expr}$` | Inside an open `$...$` math span, `${expr}` is emitted bare and the trailing `$` closes the span — output: `$X = <value>$`. |
| `\${...}` | Literal `${...}` (escapes interpolation). |
| `\$` | Literal `$` for currency. Does *not* toggle the inline-math tracker, so `\$5 plus ${tax}$ tax` correctly renders the second `$...$` as math. |
| `$$display$$` | Display math passes through verbatim and does not affect the inline-math tracker. |

### Authoring guidance for math-heavy notebooks

The renderer aims to produce markdown that displays correctly on **both**
GitHub (KaTeX) and Obsidian (MathJax). A few conventions help:

- **Inside markdown tables, replace raw `|` in math with `\lvert ... \rvert`.**
  Raw `|` in a table cell — even inside `$...$` — terminates the cell on
  GitHub. `\lvert x \rvert` renders identically (proper absolute-value
  bars) and survives table parsing. Same for `\lVert x \rVert` for norms.
- **Use `\$` for currency** (`\$5`, `\$1,200`). Both GitHub and Obsidian
  honor the markdown escape; the rustlab interpolator passes it through
  without toggling math state.
- **Don't mix interpolation with currency in the same input** unless you
  use `\$` — bare `$` toggles the math tracker.
- **Display math `$$...$$` should be on its own paragraph line** so all
  three renderers (GitHub, Obsidian, KaTeX) recognise it as a block.

## String Arrays

String arrays use brace syntax and enable categorical bar chart labels:

````markdown
```rustlab
months = {"Jan", "Feb", "Mar"};
sales = [120, 95, 140];
bar(months, sales, "Monthly Sales")
```

Total sales: ${sum(sales):%,.0f} units.
````

See `docs/functions.md` → Cell Arrays for full reference.

## Persistent function cache

The `cache` statement opts a notebook into a SQLite-backed function
result cache. `[cache] enabled` / `--cache` are only the starting
preference. An explicit `cache enable` in the notebook opens
`.rustlab/cache.db` (or a named path) even when the rc default is
off. Only `--no-cache` blocks it — then `cache enable` prints
`cache: disabled` and the notebook runs uncached. `cache disable`
closes the store even when the rc default is on. Place the statement
at the top of a notebook:

````markdown
```rustlab
cache enable
```
````

After that line, every call to an in-scope user function consults the
cache. Misses with serialisable results are stored; future calls with
the same arguments return in roughly a millisecond regardless of how
long the original computation took. The cache persists across
`notebook render`, `notebook watch` restarts, REPL sessions, and CI
runs.

### Why use this

For a notebook author the win is concrete: **the second render of an
unchanged expensive cell is effectively free**. A 30-second FFT or
eigensolve returns from disk in ~1 ms on every subsequent open of the
notebook. The cache survives:

- Restarting `notebook watch` (the in-memory prefix cache evaporates;
  this one doesn't).
- Switching between `notebook render` and `notebook watch`.
- CI rebuilds, if you commit a populated `.rcache` next to the
  source.
- Multiple notebooks pointing at the same store — they share warm
  results automatically.

Common notebook patterns this accelerates:

- **The edit-prose-and-iterate loop.** Tweak a paragraph or a
  callout; only the prose pipeline runs. Expensive code blocks hit
  the cache.
- **Long parameter sweeps that revisit inputs.** Build a 1000-element
  series from 200 unique calls; the second render touches each entry
  once via the cache.
- **Classroom or pair workflows.** Commit a warm `.rcache` so the
  next person to open the notebook gets results in seconds, not
  minutes.

When the cache won't help:

- Cells whose runtime is dominated by I/O (the cache stores compute
  results, not faster disk reads).
- Functions returning live figure handles, FIR stream state, or
  lambdas — the cache silently skips these.
- A truly one-off notebook with no second render coming.

### Composes with `notebook watch`'s prefix cache

The two caches solve different problems and stack:

- The **block prefix cache** in `notebook watch` (in-memory, watcher-
  scoped) handles *"I'm still in the same editing session — keep
  blocks 0-4 cached while I'm fiddling with block 5."* It evaporates
  when the watcher restarts.
- The **persistent function cache** handles *"I closed everything
  yesterday — when I open this tomorrow / in CI / on another machine
  with the shipped `.rcache`, the expensive calls inside any
  surviving block hit instantly."* It also helps when the prefix
  cache invalidates (someone edited block 0 — every later block has
  to re-execute, but the slow function calls inside them still hit).

In short: prefix cache speeds up the same session; persistent
function cache speeds up across sessions.

### Storage

`cache enable` with no path opens `.rustlab/cache.db` relative to the
notebook's working directory (unless `--no-cache`). The workspace
`.gitignore` excludes `.rustlab/` by default. To ship a notebook with
a warm cache, use a named store and commit it explicitly:

````markdown
```rustlab
cache enable "lectures/week3.rcache"
```
````

### Purity contract

A function is cached when its body is deterministic given its
arguments (and, when it draws from the RNG, the incoming generator
state). The walkers in `crates/rustlab-script/src/purity.rs` plus a
run-time probe enforce this — file-load (`cache add file`), explicit
registration (`cache add function`), and inline definition under the
default `all` scope:

- It may not reference unbound names. `cache add file` hard-errors
  with the offending file:line. An inline `function ...` defined
  while the cache is active is silently dropped from cache scope
  (still runs; just not cache-routed). `cache add function` is the
  strictest — it hard-errors so the user knows the explicit ask
  can't be honoured.
- It may not call statically impure builtins: plotting (`plot`,
  `figure`, `hold`, …), file I/O (`load`, `save`, `audio_read` /
  `audio_write`), TTY output (`disp`, `fprintf`), wall clock
  (`tic` / `toc`), line input, or `widget`. **`rand` / `randn` /
  `randi` are cacheable** — the key includes the incoming RNG
  state and a hit restores the exit state (self-seeding bodies omit
  the incoming state from the key; `rng("shuffle")` / `seed()` skip
  the store). Impure calls reached through a helper are caught at
  run time. See `docs/functions.md` § RNG-aware caching.

NaN arguments bypass the cache on a per-call basis. The call still
runs; only the cache lookup is skipped. `cache status` lists the
counters (hits, misses, impurity / free-var / non-cacheable-arg /
stale-blob skips, plus a per-function hit/miss table).

Every process starts the RNG at seed `0` (MATLAB `rng('default')`
semantics; rustlab's generator is ChaCha12, not MT19937). Notebook
authors who commit rendered SVG/MD can still call `seed(N)` near the
top; unseeded notebooks are now bit-stable across cold starts.

### CLI

Manage the cache outside a notebook with `rustlab cache ...` (or the
mirrored `rustlab-notebook cache ...`):

```sh
rustlab cache status
rustlab cache list --limit 20
rustlab cache prune --older-than 30d --max-size 5000000
rustlab cache clear
rustlab cache --store lectures/week3.rcache status
```

### Multi-instance behaviour

SQLite is opened in WAL mode, so two `notebook watch` processes (or a
REPL + a render) can share the same store safely. Two cold misses on
the same key happen to both compute; the second writer's `INSERT` is
silently absorbed by `INSERT OR IGNORE`. Results stay correct; only
CPU is wasted in the race.

**NFS caveat:** SQLite's file-locking semantics are unreliable over
NFS. If your project lives on a network mount, pass `cache enable
"/path/on/local/fs/my.rcache"` and skip the per-project default.

For the full design rationale see
`dev/plans/persistent_function_cache.md`. For a worked example, open
`examples/notebooks/persistent_cache_demo.md`.

---

## Examples

See `examples/notebooks/` for working examples:

- **quick_look.md** — minimal one-block notebook (random signal + plot)
- **filter_analysis.md** — FIR filter design with frequency response plots
- **spectral_estimation.md** — periodogram vs. windowed PSD, tables, display math
- **template_interpolation.md** — embedding computed values with `${expr}` and format specs
- **string_arrays.md** — string arrays, categorical bar charts, `iscell()`
- **multi_notebook.md** — directory rendering and cross-notebook links
- **comm/viterbi_fec.md** — convolutional encoder and soft-decision Viterbi decoder (written in script, then the `poly2trellis` / `vitdec` builtins); BER vs. Eb/N0 for rates 1/3–3/4 over AWGN, coding gain, hard vs. soft decisions
- **persistent_cache_demo.md** — `cache enable`, hit-vs-miss timing, file load, status / clear
