# rustlab status — next steps (for Michael)

**As of:** 2026-12-02 · **main:** v0.3.108 (`bf4a4c7`)  
**Open GitHub:** 1 issue ([#66](https://github.com/kreegerresearch/rustlab/issues/66)), 2 draft PRs ([#178](https://github.com/kreegerresearch/rustlab/pull/178), [#181](https://github.com/kreegerresearch/rustlab/pull/181)).  
**Recent merges:** RF matching notebooks (#192/#191), `rfplot` engunits (#190), HTML imagesc+quiver (#189), supernodal sparse Cholesky (#180), native `vitdec` (#183), notebook site chrome / themes / link titles (#185–#188).

**Draft PRs (dirty; waiting on M4 Max bench numbers):**
- [#178](https://github.com/kreegerresearch/rustlab/pull/178) — matmul SME slot cap + bit-identical NEON overflow under `parmap` (claims 0.3.91; Linux-only measured).
- [#181](https://github.com/kreegerresearch/rustlab/pull/181) — serialise large kernels inside `parmap` + worker block cache (claims 0.3.91; Linux noise-flat; isolated alloc win with `RUSTLAB_WORKER_CACHE_ZEROED=1`).

**Upstream `rustlab_em`:** no open issues. “#8–#13” are closed PRs that drove the Nov lesson-review wave; rustlab follow-ons [#152](https://github.com/kreegerresearch/rustlab/pull/152)–[#159](https://github.com/kreegerresearch/rustlab/pull/159) (+ [#160](https://github.com/kreegerresearch/rustlab/pull/160), [#175](https://github.com/kreegerresearch/rustlab/pull/175)) shipped. Nov finding #6 (SC-PML builder) landed later as [#177](https://github.com/kreegerresearch/rustlab/pull/177) (0.3.95). Remaining EM-side gaps live in deferred notes below, not open tickets.

**Logical arrays:** shipped through 0.3.56–0.3.67 (+ indexed write, builtin acceptance). Still intentional / unfinished: no `~=` / `&` / `|` tokens; no rank-3 logical (`Tensor3` compares → 0/1 doubles; `T(T>0)` still errors); `parmap` does not pack a logical array from a worker (`dev/plans/matlab_compat_migration.md`).

**Linux compatibility:** bare-container plot build (no fontconfig/libstdc++) shipped; `softmax`/`exp` bit-identical across OS. Still open: Linux aarch64 SME detection (`dev/plans/perf_flywheel_iter03.md`); M4 acceptance for drafts #178/#181.

---

## Prioritized next steps

| Pri | Item | Why | Link | Size | Decision? |
|-----|------|-----|------|------|-----------|
| **P0** | `A^k` on square matrices is element-wise, not matrix power | Silent wrong answers in controls lessons | [`dev/requests/matrix-power-vs-elementwise.md`](dev/requests/matrix-power-vs-elementwise.md) | M | Deprecate-warn one release, or flip now? |
| **P0** | `<!-- solution -->` markdown omits `</details>` | Blocks exercise/solution in markdown consumers | [`dev/requests/solution-directive-unclosed-details.md`](dev/requests/solution-directive-unclosed-details.md) | S | None — HTML closes; markdown match arm does not |
| **P1** | Close or re-bench drafts #178 / #181 | Both claim 0.3.91 and sit dirty without M4 numbers | [#178](https://github.com/kreegerresearch/rustlab/pull/178), [#181](https://github.com/kreegerresearch/rustlab/pull/181) | M | Run M4 `perf-check`; rebase or close |
| **P1** | `T(i,:,:)` shape under MATLAB rules | Today drops to `n×p` matrix; MATLAB keeps `1×n×p` until `squeeze` | [#175](https://github.com/kreegerresearch/rustlab/pull/175) | M | Keep drop-singleton (doc’d) or match MATLAB rank? |
| **P1** | Sparse single-row/col stay dense | MATLAB returns sparse; kept dense to limit breakage | [#156](https://github.com/kreegerresearch/rustlab/pull/156) | S | Flip to sparse for full parity? |
| **P1** | Logical `parmap` packing + optional `~=` / `&` / `|` | Remaining logical-array MATLAB gaps | [#137](https://github.com/kreegerresearch/rustlab/pull/137), migration plan | M | Tokens: add aliases or keep `!=`/`and`/`or`? |
| **P1** | `freqz` Nyquist grid / `eigs` `D` shape | Documented open MATLAB choices | [`dev/plans/matlab_compat_migration.md`](dev/plans/matlab_compat_migration.md) § Still open | S–M | Keep half-open grid + vector `D`, or change? |
| **P2** | Small MATLAB toolbox adds | Curriculum friction: `c2d`/`d2c`, `poly(r)`, `lqr(A,B,Q,R)`, `errorbar` | [`dev/requests/`](dev/requests/), roadmap C7/C9/C10/B2 | S–M each | Which first? |
| **P2** | Tensor3 reductions + rank-3 logical / mask index | `sum(T)`, `T(T>0)` still error after #154 | [#154](https://github.com/kreegerresearch/rustlab/pull/154) | L | Worth a rank-3 `Logical`? |
| **P2** | Static `render --diff` (issue #66 leftover) | Watch git-diff UX shipped; batch `--diff` not started | [#66](https://github.com/kreegerresearch/rustlab/issues/66), `notebook_git_diff.md` | M | Still wanted? |
| **P2** | DSP gaps vs MATLAB Signal toolbox | CIC; FDTD S21 / full S; Touchstone noise write; vitdec puncture args | roadmap C1; `fdtd3d.md`; closed `sparameters.md` | M–L | Curriculum demand? |
| **P3** | Linux SME detection; AdamW / unflatten fusion; real Tensor3 kernels | Perf flywheel leftovers | `perf_flywheel_iter03.md`, `real_storage.md` | L | After #178/#181? |
| **P3** | Design spikes | `rlab` unit-test runner; notebook themes Phases 3–9; Obsidian plugin Phases 2–4 | plans linked from `AGENTS.md` | L | Explicit go required |

Housekeeping (not scheduled): move completed `fdtd3d.md` → `dev/plans/closed/` (#152 note); refresh stale `roadmap.md` (2026-09); reconcile `em_requests_plan.md` “Item 4 next” vs queue “all shipped”.

---

## Open questions for Michael

1. **`RUSTLAB_WORKER_CACHE_ZEROED` default on?** (#181) — off today; helps cold glibc `brk` churn, costs a `memset` when the heap is warm. Default on only after M4 numbers?
2. **`T(i,:,:)` shape** — keep rustlab’s drop-to-matrix (#175), or match MATLAB’s `1×n×p`?
3. **`--format markdown` link titles** — [#185](https://github.com/kreegerresearch/rustlab/pull/185) retitles HTML/LaTeX/PDF/watch only; markdown (and JSON) left unchanged. Want the same title rewrite for markdown output?
4. **Drafts #178 / #181** — rebase onto 0.3.108 + renumber, or close until M4 benches exist?
5. **`A^k` migration** — one-release deprecation warning, or break immediately with CHANGELOG note?
6. **Sparse `S(k,:)` / `S(:,k)`** — stay dense (current), or sparse like MATLAB (#156)?
