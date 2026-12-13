# rustlab status

**As of:** 2026-12-13
**Released on `main`:** v0.3.124 (tag on merge commit `03d7d8b` of [PR #208](https://github.com/kreegerresearch/rustlab/pull/208))
**Workspace version:** 0.3.124

This is a snapshot for agents picking up the repo. Live behaviour is in
[`CHANGELOG.md`](CHANGELOG.md) and [`docs/functions.md`](docs/functions.md).
Working rules: [`AGENTS.md`](AGENTS.md) (Workflow Rules 1–12).

It supersedes the v0.3.108 draft in [PR #193](https://github.com/kreegerresearch/rustlab/pull/193)
(that PR is still open; do not close it from this work).

---

## Recent releases (last 10 tags)

One-line summaries from `CHANGELOG.md` / merge subjects:

| Tag | One-liner |
|-----|-----------|
| [v0.3.124](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.124) | Explicit `cache enable` / `cache disable` override rc `[cache] enabled` and `--cache`; only `--no-cache` blocks enable (#208) |
| [v0.3.123](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.123) | MATLAB `format shortE` / `longE` / `shortG` / `longG`; bare `format` resets to `short` (#207) |
| [v0.3.122](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.122) | `readtable` / `writetable`; `udpport` receive subset (`std::net` only); serialport proposal filed (#203) |
| [v0.3.121](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.121) | `optimset` / `fminsearch` / `lsqnonlin` / `lsqcurvefit`; `odeset` / `ode45` / `ode23`; `rk4` now `f(t,y)` (#205) |
| [v0.3.120](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.120) | Estimation toolbox: `lqe` / `kalman` / KF / EKF / Madgwick / Mahony (#204) |
| [v0.3.119](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.119) | Robotics toolbox: rotations, quaternions, SE(3), FK / IK (#206) |
| [v0.3.118](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.118) | Finance: `cumprod` / `npv` / `irr`; LineSpec markers kept with line styles (#202) |
| [v0.3.117](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.117) | MATLAB `lqr` / `dlqr` matrix forms (#201) |
| [v0.3.116](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.116) | `c2d` / `d2c` (#200) |
| [v0.3.115](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.115) | Tensor3 trailing-singleton indexing; sparse two-subscript stays sparse (#199) |

There is no `v0.3.110` tag (`v0.3.109` then `v0.3.111`).

---

## Open pull requests

Checked against GitHub on 2026-12-13. All four are drafts based on `main`.

| PR | State | Notes |
|----|-------|-------|
| [#209](https://github.com/kreegerresearch/rustlab/pull/209) | draft, **mergeable / clean**, CI green (build, test, validate, budget on `7cc9475`) | RNG-aware function cache (key includes incoming RNG state; exit state restored on hit; run-time impurity tracking) plus **fixed default startup seed 0** (BREAKING). Version **0.3.125**. Generator stays ChaCha12 `StdRng`. Awaiting Michael's merge OK. |
| [#193](https://github.com/kreegerresearch/rustlab/pull/193) | draft, mergeable / clean | Older `STATUS.md` at **v0.3.108**. Many of its P0 items have since shipped (see below). Superseded by this file. |
| [#181](https://github.com/kreegerresearch/rustlab/pull/181) | draft, **dirty** (conflicts with `main`) | parmap: keep task kernels on their thread; reuse large blocks per worker. Still titled **0.3.91**. Parked for Apple M4 timings. |
| [#178](https://github.com/kreegerresearch/rustlab/pull/178) | draft, **dirty** (conflicts with `main`) | matmul: cap concurrent SME products; overflow to a bit-identical NEON kernel. Still titled **0.3.91**. Parked for Apple M4 timings. |

#181 and #178 were **not** closed. They are still open, conflicted, and version-stale.

---

## Pending decisions (Michael)

Do not start these without an explicit yes:

1. **Merge #209** (0.3.125 RNG-aware cache + default seed 0).
2. **MT19937 vs ChaCha12.** #209 keeps `StdRng` (ChaCha12). Matching MATLAB `rand` bit-for-bit needs a new RNG crate and a Workflow Rule 10 trade-off study.
3. **`serialport` crate** — proposal only: [`dev/plans/serialport_proposal.md`](dev/plans/serialport_proposal.md). No implementation.
4. **no_std control-block export** — asked as an on-hold item; **not found** in this repo (see Unverified).
5. **This snapshot / next-steps list** — #193 asked for a review of a P0–P3 ranking; this file is the refreshed replacement, not a commitment to that ranking.

---

## Known issues / gaps

- **[Issue #66](https://github.com/kreegerresearch/rustlab/issues/66)** still **open**. `notebook watch` git-diff (phases A–C) shipped in 0.3.12–0.3.16. Leftover: static `render --diff`.
- **#181 / #178** need a rebase onto 0.3.124+ and M4 measurements before they can land. Linux VM numbers in those PRs did not move the `rustlab_llm` keys.
- **MATLAB leftovers** ([`dev/plans/matlab_compat_migration.md`](dev/plans/matlab_compat_migration.md), last checked in-file against 0.3.78): `freqz` Nyquist grid not shipped (closed PR #109); `[V, D] = eigs(...)` still returns `D` as a vector, not a diagonal. Other listed MATLAB gaps: `lsqnonlin` `"interior-point"`; several `ode*` options (`CHANGELOG` 0.3.121).
- **Perf leftovers:** Linux SME detection; Tensor3 real-storage kernels; AdamW / unflatten fusion (`dev/plans/perf_flywheel_iter03.md`, `dev/plans/real_storage.md`).
- **Function cache Phase 6 polish** still deferred (`#[memoize]`, `%%cache`, zstd, …) — [`dev/plans/persistent_function_cache.md`](dev/plans/persistent_function_cache.md). #209 is a separate RNG-keying change on top of the shipped cache.
- **Notebook themes v2** phases 3–9 not started ([`dev/plans/notebook_themes.md`](dev/plans/notebook_themes.md)).
- **`em_requests_plan.md` is stale** (still says Item 4 / `eigs` is next). [`dev/plans/em_requests_queue.md`](dev/plans/em_requests_queue.md) (2026-04-26) already marks items 1–4 shipped; items 5–6 (real elem-ops, log/polar) later landed on `main` (real storage + `loglog` / `semilogx` / `polar`). Item 7 Yee/PML builders stay curriculum-side.
- **Approved plans with no code yet:** [`dev/plans/rlab_unit_testing.md`](dev/plans/rlab_unit_testing.md), [`dev/plans/eval_perf_value_borrow.md`](dev/plans/eval_perf_value_borrow.md). Do not start without an explicit ask.
- **#193 P0s that have shipped since v0.3.108** (do not re-open as new work): `A^k` (0.3.111), solution-details (0.3.109), `T(i,:,:)` trailing-singleton (0.3.115), sparse `S(k,:)` stays sparse (0.3.115), `poly` (0.3.112), `lqr` matrix forms (0.3.117), `c2d`/`d2c` (0.3.116), `errorbar` (0.3.114).

---

## Next steps (suggested; Michael decides)

1. Review and merge or reject **#209**.
2. Keep **#178 / #181** parked until M4 timings exist; rebase only if those timings look worth it.
3. Do not add `serialport`, MT19937, or a no_std control-block export without a written trade-off and an explicit yes.
4. If continuing product work after #209: remaining MATLAB gaps (`freqz` Nyquist, `eigs` `D` shape) or the approved-but-unstarted unit-testing plan — only with an explicit ask.
5. Do not start items from [`dev/plans/roadmap.md`](dev/plans/roadmap.md) (last refreshed 2026-09-26) without an explicit ask.

---

## Unverified

Mark these as guesses, not facts:

- **no_std control-block export:** not present under `dev/plans/` or in a repo-wide search of `.md`/`.rs`/`.toml` (the only `no_std` hit is postcard in the cache trade-off study). Could be an out-of-tree or verbal hold.
- **M4 Max numbers** for #178 / #181: the PRs say they were not measured.
- **Whether Michael still wants the #193 P0–P3 ranking** vs this snapshot.
- **`em_requests` items 5–6 “pending commit”** in the 2026-04 queue file: the corresponding features exist on `main`; the queue file itself was not updated.
- **Issue count:** GitHub reported 5 `open_issues` on the repo object (includes open PRs). Independently confirmed open: #66 plus the four draft PRs above.
