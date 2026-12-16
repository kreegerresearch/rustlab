---
title: Reproducible Random Data
order: 11
---

# Reproducible Random Data with `seed()`

Notebooks that use `rand`, `randn`, `randi`, `rand3`, `randn3`, or `sprand`
draw from a thread-local RNG. Every process starts at **seed `0`**
(MATLAB-like `rng('default')`), so unseeded notebooks are already
bit-stable across cold starts. Call `seed(N)` when you want a different
pinned stream, or `seed()` / `rng("shuffle")` when you need entropy.

> **Generator note.** rustlab uses ChaCha12 (`StdRng`), not MATLAB's
> MT19937. Sequences match across rustlab runs with the same seed, but
> they are not bit-identical to MATLAB.

## Startup default: bit-stable without `seed`

```rustlab
clf;
x = randn(1, 2000);
hist(x, 40);
title("randn(1, 2000) — startup seed 0, same every cold start")
```

A fresh process always starts at seed `0`, so this histogram matches
`seed(0); randn(1, 2000)` and does not churn committed SVG/MD on
re-render. Use `rng("shuffle")` (or `seed()`) near the top if a notebook
should differ across runs.

## With an explicit seed: a different pinned stream

```rustlab
seed(42);
x = randn(1, 2000);
hist(x, 40);
title("randn(1, 2000) — seed(42), reproducible")
```

Re-running this block produces the *same* histogram every time.
Combined with the inline-SVG markdown renderer, `git diff` after a
re-render is empty unless the data, the plot code, or the renderer
changed. `rng("default")` resets back to the startup seed-`0` stream.

## Using a seed for matrices and integers

`seed()` covers every random builtin — uniform, normal, integer,
sparse, rank-3:

```rustlab
seed(7);
M = rand(3, 4);
v = randi(100, 1, 5);
disp(M)
disp(v)
```

Both `M` and `v` come out the same on every run.

## Re-randomizing mid-notebook

Calling `seed()` with no arguments re-seeds from OS entropy — useful if
you want the second half of a notebook to be non-deterministic again
after a deterministic warm-up:

```rustlab
seed(123);
calibration = rand(1, 4);       % reproducible: same numbers every render
disp(calibration)
seed();
sample = randn(1, 4);           % freshly random — not displayed, as it would
                             % churn the committed .md on every render
```

## When to seed

Use `seed(N)` when:
- you want a stream other than the startup seed-`0` default.
- you're documenting a numerical experiment and want the example to
  reproduce exactly under that stream.
- you're writing a tutorial that references specific numbers in the
  prose ("the third sample is 1.234…") — the prose stays accurate.

Use `seed()` / `rng("shuffle")` when:
- the notebook should produce a fresh sample every cold start
  (Monte Carlo demos that must not look identical twice).

Skip both when the default seed-`0` stream is fine — unseeded
notebooks that commit rendered SVG/MD stay bit-stable across cold
starts.
