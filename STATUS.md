# rustlab status

**As of:** 2026-12-16
**Released on `main`:** v0.3.125 (tag on merge commit `9b83cfb` of [PR #209](https://github.com/kreegerresearch/rustlab/pull/209))
**Workspace version:** 0.3.125

This is a snapshot for agents picking up the repo. Live behaviour is in
[`CHANGELOG.md`](CHANGELOG.md) and [`docs/functions.md`](docs/functions.md).
Working rules: [`AGENTS.md`](AGENTS.md) (Workflow Rules 1–12).

The older v0.3.108 draft in [PR #193](https://github.com/kreegerresearch/rustlab/pull/193)
was **closed unmerged** on 2026-12-16, superseded by [PR #210](https://github.com/kreegerresearch/rustlab/pull/210)
(which landed this file) and by later refreshes.

---

## Changelog / log

### 2026-12-16

- **v0.3.125 released.** [PR #209](https://github.com/kreegerresearch/rustlab/pull/209) squash-merged into `main` at `9b83cfb` and tagged `v0.3.125`.
  - RNG-aware persistent function cache: key includes incoming RNG state (+ version / algorithm id); exit RNG state stored and restored on hit; self-seeding omits incoming state; `rng("shuffle")` / entropy and impure helpers skip the store via a run-time probe.
  - **BREAKING:** fixed default startup seed `0` (MATLAB-like `rng('default')`); generator remains ChaCha12 `StdRng`, not MT19937.
  - CI: `cargo-test` pinned to `ubuntu-24.04` after `ubuntu-latest` (26.04) failed apt install of `chktex`/`tidy` on an incomplete mirror.
- **#193 closed unmerged**, superseded by #210.
- Open PRs are now only **#178** and **#181** (both still parked; not touched).

---

## Recent releases (last 10 tags)

One-line summaries from `CHANGELOG.md` / merge subjects:

| Tag | One-liner |
|-----|-----------|
| [v0.3.125](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.125) | RNG-aware function cache; fixed default seed 0 (**BREAKING**); `cargo-test` on ubuntu-24.04 (#209) |
| [v0.3.124](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.124) | Explicit `cache enable` / `cache disable` override rc `[cache] enabled` and `--cache`; only `--no-cache` blocks enable (#208) |
| [v0.3.123](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.123) | MATLAB `format shortE` / `longE` / `shortG` / `longG`; bare `format` resets to `short` (#207) |
| [v0.3.122](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.122) | `readtable` / `writetable`; `udpport` receive subset (`std::net` only); serialport proposal filed (#203) |
| [v0.3.121](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.121) | `optimset` / `fminsearch` / `lsqnonlin` / `lsqcurvefit`; `odeset` / `ode45` / `ode23`; `rk4` now `f(t,y)` (#205) |
| [v0.3.120](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.120) | Estimation toolbox: `lqe` / `kalman` / KF / EKF / Madgwick / Mahony (#204) |
| [v0.3.119](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.119) | Robotics toolbox: rotations, quaternions, SE(3), FK / IK (#206) |
| [v0.3.118](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.118) | Finance: `cumprod` / `npv` / `irr`; LineSpec markers kept with line styles (#202) |
| [v0.3.117](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.117) | MATLAB `lqr` / `dlqr` matrix forms (#201) |
| [v0.3.116](https://github.com/kreegerresearch/rustlab/releases/tag/v0.3.116) | `c2d` / `d2c` (#200) |

There is no `v0.3.110` tag (`v0.3.109` then `v0.3.111`).

---

## Open pull requests

Checked against GitHub on 2026-12-16. Only two drafts remain open; both are
based on older `main` and are **parked** (not touched in this refresh).

| PR | State | Notes |
|----|-------|-------|
| [#181](https://github.com/kreegerresearch/rustlab/pull/181) | draft, dirty vs `main` | parmap: keep task kernels on their thread; reuse large blocks per worker. Still titled **0.3.91** (version already taken). **Never had CI.** Needs M4 timings, rebase onto current `main`, renumber to the next free version, and a CI run. |
| [#178](https://github.com/kreegerresearch/rustlab/pull/178) | draft, dirty vs `main` | matmul: cap concurrent SME products; overflow to a bit-identical NEON kernel. Still titled **0.3.91**. Needs M4 timings, rebase onto current `main`, renumber to the next free version, and a fresh CI run. |

Closed / merged since the previous snapshot:

- [#209](https://github.com/kreegerresearch/rustlab/pull/209) — **merged** 2026-12-16 → v0.3.125.
- [#193](https://github.com/kreegerresearch/rustlab/pull/193) — **closed unmerged** 2026-12-16 (stale STATUS at v0.3.108; superseded by #210).
- [#210](https://github.com/kreegerresearch/rustlab/pull/210) — **merged** 2026-12-13 (landed the original `STATUS.md` / AGENTS current-state section).

---

## Pending decisions (Michael)

Do not start these without an explicit yes:

1. **MT19937 vs ChaCha12.** v0.3.125 keeps `StdRng` (ChaCha12). Matching MATLAB `rand` bit-for-bit needs a new RNG crate and a Workflow Rule 10 trade-off study.
2. **`serialport` crate** — proposal only: [`dev/plans/serialport_proposal.md`](dev/plans/serialport_proposal.md). No implementation.
3. **no_std control-block export** — asked as an on-hold item; **not found** in this repo (see Unverified).
4. **This snapshot / next-steps list** — review of ranking / priorities; not a commitment to ship the items below.

---

## Known issues / gaps

- **[Issue #66](https://github.com/kreegerresearch/rustlab/issues/66)** still **open**. `notebook watch` git-diff (phases A–C) shipped in 0.3.12–0.3.16. Leftover: static `render --diff`.
- **#181 / #178** need M4 measurements, a rebase onto 0.3.125+, a renumber off the taken 0.3.91 title, and CI before they can land. Linux VM numbers in those PRs did not move the `rustlab_llm` keys.
- **MATLAB leftovers** ([`dev/plans/matlab_compat_migration.md`](dev/plans/matlab_compat_migration.md), last checked in-file against 0.3.78): `freqz` Nyquist grid not shipped (closed PR #109); `[V, D] = eigs(...)` still returns `D` as a vector, not a diagonal. Other listed MATLAB gaps: `lsqnonlin` `"interior-point"`; several `ode*` options (`CHANGELOG` 0.3.121).
- **Perf leftovers:** Linux SME detection; Tensor3 real-storage kernels; AdamW / unflatten fusion (`dev/plans/perf_flywheel_iter03.md`, `dev/plans/real_storage.md`).
- **Function cache Phase 6 polish** still deferred (`#[memoize]`, `%%cache`, zstd, …) — [`dev/plans/persistent_function_cache.md`](dev/plans/persistent_function_cache.md). RNG-aware keying shipped in 0.3.125.
- **Notebook themes v2** phases 3–9 not started ([`dev/plans/notebook_themes.md`](dev/plans/notebook_themes.md)).
- **`em_requests_plan.md` is stale** (still says Item 4 / `eigs` is next). [`dev/plans/em_requests_queue.md`](dev/plans/em_requests_queue.md) (2026-04-26) already marks items 1–4 shipped; items 5–6 (real elem-ops, log/polar) later landed on `main` (real storage + `loglog` / `semilogx` / `polar`). Item 7 Yee/PML builders stay curriculum-side.
- **Approved plans with no code yet:** [`dev/plans/rlab_unit_testing.md`](dev/plans/rlab_unit_testing.md), [`dev/plans/eval_perf_value_borrow.md`](dev/plans/eval_perf_value_borrow.md). Do not start without an explicit ask.
- **#193 P0s that have shipped since v0.3.108** (do not re-open as new work): `A^k` (0.3.111), solution-details (0.3.109), `T(i,:,:)` trailing-singleton (0.3.115), sparse `S(k,:)` stays sparse (0.3.115), `poly` (0.3.112), `lqr` matrix forms (0.3.117), `c2d`/`d2c` (0.3.116), `errorbar` (0.3.114).

---

## Next steps (suggested; Michael decides)

1. Keep **#178 / #181** parked until M4 timings exist; only then rebase, renumber off 0.3.91, and run CI.
2. Do not add `serialport`, MT19937, or a no_std control-block export without a written trade-off and an explicit yes.
3. Remaining MATLAB gaps (`freqz` Nyquist, `eigs` `D` shape) or the approved-but-unstarted unit-testing plan — only with an explicit ask.
4. Do not start items from [`dev/plans/roadmap.md`](dev/plans/roadmap.md) (last refreshed 2026-09-26) without an explicit ask.

---

## Unverified

Mark these as guesses, not facts:

- **no_std control-block export:** not present under `dev/plans/` or in a repo-wide search of `.md`/`.rs`/`.toml` (the only `no_std` hit is postcard in the cache trade-off study). Could be an out-of-tree or verbal hold.
- **M4 Max numbers** for #178 / #181: the PRs say they were not measured.
- **Whether Michael still wants the old #193 P0–P3 ranking** vs this snapshot.
- **`em_requests` items 5–6 “pending commit”** in the 2026-04 queue file: the corresponding features exist on `main`; the queue file itself was not updated.
