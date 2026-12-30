use anyhow::Result;
use clap::Args;
use rustlab_script::{lexer, parser, Evaluator};
use rustyline::completion::{Completer, FilenameCompleter, Pair};
use rustyline::highlight::Highlighter;
use rustyline::hint::HistoryHinter;
use rustyline::history::DefaultHistory;
use rustyline::history::{History, SearchDirection};
use rustyline::{error::ReadlineError, Helper, Hinter, Validator};
use rustyline::{CompletionType, Config, Context, Editor};
use std::cell::RefCell;

use crate::color;

// ─── Help text ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, serde::Serialize)]
pub struct HelpEntry {
    pub name: &'static str,
    pub brief: &'static str,
    pub detail: &'static str,
}

pub const HELP: &[HelpEntry] = &[
    // Math
    HelpEntry { name: "abs",    brief: "Absolute value / magnitude",
        detail: "abs(x)  — scalar, complex, vector, or matrix\n  Returns element-wise magnitude; complex inputs give their L2 norm per element.\n  abs([-1, 2; -3, 4])  →  [1, 2; 3, 4]" },
    HelpEntry { name: "angle",  brief: "Phase angle in radians",
        detail: "angle(x)  — scalar, complex, vector, matrix, or rank-3 tensor\n  Returns the argument of a complex number, element-wise, as a real array of the same shape." },
    HelpEntry { name: "real",   brief: "Real part",
        detail: "real(x)  — scalar, complex, vector, or matrix\n  1×1 matrix returns a scalar." },
    HelpEntry { name: "imag",   brief: "Imaginary part",
        detail: "imag(x)  — scalar, complex, vector, or matrix\n  1×1 matrix returns a scalar." },
    HelpEntry { name: "conj",   brief: "Complex conjugate",
        detail: "conj(x)  — scalar, complex, vector, or matrix\n  Negates the imaginary part. Real inputs are returned unchanged." },
    HelpEntry { name: "cos",    brief: "Cosine",        detail: "cos(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "sin",    brief: "Sine",          detail: "sin(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "acos",   brief: "Inverse cosine",  detail: "acos(x)  — element-wise arccos in radians, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "asin",   brief: "Inverse sine",    detail: "asin(x)  — element-wise arcsin in radians, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "atan",   brief: "Inverse tangent", detail: "atan(x)  — element-wise arctan in radians, accepts scalar, complex, vector, or matrix\n  For the 2-argument form use atan2(y, x)." },
    HelpEntry { name: "tanh",   brief: "Hyperbolic tangent", detail: "tanh(x)  — element-wise hyperbolic tangent, accepts scalar, complex, vector, or matrix\n  tanh(0.0)  → 0.0\n  tanh(1.0)  → ~0.762\n  tanh([-1,0,1])  → [~-0.762, 0.0, ~0.762]" },
    HelpEntry { name: "sinh",   brief: "Hyperbolic sine",     detail: "sinh(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "tan",    brief: "Tangent",         detail: "tan(x)  — element-wise tangent in radians, accepts scalar, complex, vector, or matrix\n  tan(pi/4)  → 1.0" },
    HelpEntry { name: "cot",    brief: "Cotangent",       detail: "cot(x)  — element-wise 1/tan(x), accepts scalar, complex, vector, or matrix\n  cot(0)  → Inf (MATLAB)" },
    HelpEntry { name: "sec",    brief: "Secant",          detail: "sec(x)  — element-wise 1/cos(x), accepts scalar, complex, vector, or matrix\n  sec(0)  → 1.0" },
    HelpEntry { name: "csc",    brief: "Cosecant",        detail: "csc(x)  — element-wise 1/sin(x), accepts scalar, complex, vector, or matrix\n  csc(0)  → Inf (MATLAB)" },
    HelpEntry { name: "asinh",  brief: "Inverse hyperbolic sine",    detail: "asinh(x)  — element-wise, accepts scalar, complex, vector, or matrix\n  asinh(1)  → ~0.8814" },
    HelpEntry { name: "acosh",  brief: "Inverse hyperbolic cosine",  detail: "acosh(x)  — element-wise, accepts scalar, complex, vector, or matrix\n  Real for x >= 1; below 1 the principal complex value (MATLAB):\n  acosh(2)    → ~1.317\n  acosh(0.5)  → 0 + 1.0472i" },
    HelpEntry { name: "atanh",  brief: "Inverse hyperbolic tangent", detail: "atanh(x)  — element-wise, accepts scalar, complex, vector, or matrix\n  Real for |x| <= 1 (atanh(1) = Inf); outside, the principal complex value (MATLAB):\n  atanh(0.5)  → ~0.5493\n  atanh(2)    → 0.5493 + 1.5708i" },
    HelpEntry { name: "isnan",  brief: "True where NaN",  detail: "isnan(x)  — element-wise NaN test\n  Scalar → true/false; vector or matrix → logical array of the same shape.\n  Complex: true if either part is NaN.\n  isnan([1, NaN, 3])  → logical [0 1 0]\n  v(isnan(v)) = 0;    % replace NaN samples" },
    HelpEntry { name: "isinf",  brief: "True where ±Inf", detail: "isinf(x)  — element-wise test for Inf or -Inf\n  Scalar → true/false; array → logical of the same shape.\n  Complex: true if either part is infinite.\n  isinf([1, Inf, -Inf])  → logical [0 1 1]" },
    HelpEntry { name: "isfinite", brief: "True where finite", detail: "isfinite(x)  — element-wise: not NaN and not ±Inf\n  Scalar → true/false; array → logical of the same shape.\n  Complex: true only if both parts are finite.\n  isfinite([1, NaN, Inf])  → logical [1 0 0]" },
    HelpEntry { name: "cosh",   brief: "Hyperbolic cosine",   detail: "cosh(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "floor",  brief: "Round toward −∞ (element-wise)",
        detail: "floor(x)  — largest integer ≤ x; applied to real and imaginary parts independently\n  floor(3.7)         → 3.0\n  floor(-2.3)        → -3.0\n  floor(2.9 + 1.4i)  → 2.0 + 1.0i" },
    HelpEntry { name: "ceil",   brief: "Round toward +∞ (element-wise)",
        detail: "ceil(x)  — smallest integer ≥ x; applied to real and imaginary parts independently\n  ceil(3.2)          → 4.0\n  ceil(-2.7)         → -2.0" },
    HelpEntry { name: "round",  brief: "Round to nearest integer (element-wise)",
        detail: "round(x)  — rounds half away from zero; applied to real and imaginary parts independently\n  round(2.5)         → 3.0\n  round(2.4)         → 2.0\n  round(-2.5)        → -3.0" },
    HelpEntry { name: "sign",   brief: "Sign / unit direction (element-wise)",
        detail: "sign(x)  — for real: -1, 0, or +1\n           for complex: z/|z| (unit direction), or 0 if z==0\n  sign(-5.0)         → -1.0\n  sign(0.0)          → 0.0\n  sign(3 + 4i)       → 0.6 + 0.8i" },
    HelpEntry { name: "mod",    brief: "Modulo  a − m·floor(a/m)  (element-wise)",
        detail: "mod(x, m)  — x: scalar/vector/matrix; m: real scalar\n  Always returns a result with the same sign as m (like Python %).\n  mod(7, 3)          → 1.0\n  mod(-1, 3)         → 2.0\n  mod([0:5], 3)      → [0, 1, 2, 0, 1, 2]" },
    HelpEntry { name: "sqrt",   brief: "Square root",   detail: "sqrt(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "exp",    brief: "Exponential",   detail: "exp(x)  — element-wise, accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "log",    brief: "Natural log",   detail: "log(x)  — element-wise (natural log), accepts scalar, complex, vector, or matrix" },
    HelpEntry { name: "log10",  brief: "Base-10 log",   detail: "log10(x)  — element-wise base-10 logarithm, accepts scalar, complex, vector, or matrix\n  A negative real is the principal complex value: log10(-1) = iπ/ln(10), not NaN." },
    HelpEntry { name: "log2",   brief: "Base-2 log",    detail: "log2(x)  — element-wise base-2 logarithm, accepts scalar, complex, vector, or matrix\n  A negative real is the principal complex value: log2(-1) = iπ/ln(2), not NaN." },
    // Array / stats
    HelpEntry { name: "zeros",    brief: "Zero matrix",
        detail: "zeros(n)        — n×n zero matrix\nzeros(m, n)     — m×n zero matrix\nzeros(1, n)     — 1×n row (a matrix, not a vector)\nzeros(n, 1)     — n×1 column\nzeros([m, n])   — same (accepts size() output; not rounded)\nzeros(size(A))  — zero matrix matching A's dimensions\nzeros(n, \"int32\") — n×n integer array\n\n  A size must be a finite integer below 2^64. An array past 2^48-1\n  elements, or whose stored bytes do not fit in isize, is an error.\n  ones, rand, randn, randi, and eye use the same limit." },
    HelpEntry { name: "ones",     brief: "Ones matrix",
        detail: "ones(n)        — n×n matrix of ones\nones(m, n)     — m×n matrix of ones\nones(1, n)     — 1×n row (a matrix, not a vector)\nones([m, n])   — same (accepts size() output)\nones(size(A))  — ones matrix matching A's dimensions" },
    HelpEntry { name: "linspace", brief: "Linearly spaced vector",
        detail: "linspace(start, stop, n)  — n evenly spaced real values from start to stop" },
    HelpEntry { name: "rand",  brief: "Uniform random matrix  [0, 1)",
        detail: "rand()      — one scalar in [0, 1)\nrand(n)     — n×n matrix\nrand(m, n)  — m×n matrix\nrand(1, n)  — 1×n row" },
    HelpEntry { name: "randn", brief: "Normal random matrix  (mean 0, std 1)",
        detail: "randn()     — one scalar from N(0, 1)\nrandn(n)    — n×n matrix\nrandn(m, n) — m×n matrix\nrandn(1, n) — 1×n row\n  All values are real (zero imaginary part)." },
    HelpEntry { name: "randi", brief: "Random integer matrix",
        detail: "randi(imax)         — single integer in [1, imax]\nrandi(imax, n)      — n×n integers in [1, imax]\nrandi(imax, m, n)   — m×n integers\nrandi(imax, 1, n)   — 1×n row\nrandi([lo,hi], n)   — n×n integers in [lo, hi] (inclusive)\nrandi([lo,hi], m, n) — m×n" },
    HelpEntry { name: "seed",  brief: "Seed the RNG used by rand/randn/randi/rand3/randn3/sprand",
        detail: "seed(N)  — re-seed the shared RNG with a non-negative integer for a reproducible random stream\nseed()   — re-seed from OS entropy (same as rng(\"shuffle\"))\n\n  Every process starts at seed 0 (MATLAB-like rng('default')). rng(\"default\")\n  resets to that state. Generator is ChaCha12 (StdRng), not MATLAB's MT19937\n  — reproducible in rustlab, not bit-identical to MATLAB.\n  Unseeded scripts that need fresh entropy each run should call seed() once." },
    HelpEntry { name: "min",  brief: "Minimum value (single- or multi-return)",
        detail: "min(v)              — smallest value in a vector or 1-D matrix → scalar\nmin(M)              — column mins → 1×N row matrix\nmin(a, b)           — elementwise smaller of two values (broadcast like +)\nmin(M, [], 1)       — explicit dim-1 (column-wise) min\nmin(M, [], 2)       — dim-2 (row-wise) min → N×1 column\n[m, i] = min(v)     — value + 1-based index of first occurrence\n[M, I] = min(A, [], 2) — multi-return on the axis form\n\n  Comparison key: real value for purely-real input; magnitude |z| for\n  complex input. Diverges from MATLAB on equal magnitudes (we pick the\n  first occurrence; MATLAB uses phase-angle tie-break).\n  NaN entries are skipped; all-NaN input errors. In the elementwise\n  two-argument form a NaN loses to any non-NaN partner. Multi-return is\n  not defined for the elementwise form — [m,i] = min(a,b) errors.\n\n  min([3, 1, 4])              → 1.0\n  [m, i] = min([3, 1, 4, 1])  → m = 1, i = 2\n  min(5, 3)                   → 3.0\n  min([3, 1, 4], 2)           → [2, 1, 2]\n  min([1, 5; 4, 2])           → [1, 2]\n  min([1, 5; 4, 2], [], 2)    → [1; 2]" },
    HelpEntry { name: "max",  brief: "Maximum value (single- or multi-return)",
        detail: "max(v)              — largest value in a vector or 1-D matrix → scalar\nmax(M)              — column maxes → 1×N row matrix\nmax(a, b)           — elementwise larger of two values (broadcast like +)\nmax(M, [], 1)       — explicit dim-1 (column-wise) max\nmax(M, [], 2)       — dim-2 (row-wise) max → N×1 column\n[m, i] = max(v)     — value + 1-based index of first occurrence\n[M, I] = max(A, [], 2) — multi-return on the axis form\n\n  Comparison key, NaN handling, and multi-return restrictions match `min`.\n\n  max([3, 1, 4, 1, 5, 9])     → 9\n  [m, i] = max([3, 1, 4, 5])  → m = 5, i = 4\n  max(0, -5)                  → 0.0\n  max(M1, M2)                 → elementwise (e.g. union of two 0/1 masks)\n  max([1, 5; 4, 2], [], 2)    → [5; 4]" },
    HelpEntry { name: "mean",   brief: "Mean (average) of a vector or matrix",
        detail: "mean(v)        — average of a vector or 1-D matrix → scalar\nmean(M)        — column means → 1×N row matrix\nmean(M, 1)     — explicit dim-1 (column-wise) mean\nmean(M, 2)     — dim-2 (row-wise) mean → N×1 column" },
    HelpEntry { name: "median", brief: "Median of real values",
        detail: "median(v)      — middle value of a vector or 1-D matrix → scalar\nmedian(M)      — column medians → 1×N row matrix\nmedian(M, 1)   — explicit dim-1\nmedian(M, 2)   — dim-2 → N×1 column\n\n  Odd length: middle element; even length: average of the two middle elements.\n  Ordered by the real value. A nonzero imaginary part is an error.\n  Empty input is NaN. A NaN in the data makes that reduction NaN." },
    HelpEntry { name: "std",    brief: "Standard deviation",
        detail: "std(x)            — sample stddev (divide by n−1)\nstd(x, w)         — w is 0 (n−1), 1 (divide by n), or a weight vector\nstd(x, w, dim)    — same, along dimension dim\nstd(M)            — per-column sample stddev → 1×N row\nstd(M, 0, 2)      — per-row → N×1 column\n\n  A weight vector divides by sum(w). The weighted mean is\n  sum(w .* x) / sum(w). Complex data uses |x − mean|².\n  Empty input is NaN. One finite observation is 0. std(Inf) and\n  var(Inf) are NaN. A NaN in the data, or a weight vector that sums\n  to 0, is NaN.\n  The second argument is a weight, not a dimension: std(M, 2) errors.\n\n  std([1, 2, 3, 4])  →  sqrt(5/3)\n  std([1, 2, 3], 1)  →  sqrt(2/3)" },
    HelpEntry { name: "var",    brief: "Variance",
        detail: "var(x)            — sample variance (divide by n−1)\nvar(x, w)         — w is 0 (n−1), 1 (divide by n), or a weight vector\nvar(x, w, dim)    — same, along dimension dim\n\n  var is std before the square root: same shapes, same weights,\n  same complex rule Σ|x − mean|². Empty input is NaN.\n  One finite observation is 0. var(Inf) is NaN.\n\n  var([1, 2, 3, 4])     →  5/3\n  var([1, 2, 3], 1)     →  2/3" },
    HelpEntry { name: "sum",    brief: "Sum of elements",
        detail: "sum(v)         — sum of a vector or 1-D matrix → scalar\nsum(M)         — column sums → 1×N row matrix (octave default)\nsum(M, 1)      — explicit dim-1 (column-wise)\nsum(M, 2)      — dim-2 (row-wise) → N×1 column\nsum(sum(M))    — total of all elements (matlab idiom)\n\n  Returns complex if any imaginary part is non-negligible." },
    HelpEntry { name: "cumsum", brief: "Cumulative sum",
        detail: "cumsum(v)      — running total of a vector or 1-D matrix → same shape\ncumsum(M)      — per-column running totals → same shape as M\ncumsum(M, 1)   — explicit dim-1\ncumsum(M, 2)   — dim-2 (row-wise running totals)" },
    HelpEntry { name: "cumprod", brief: "Cumulative product",
        detail: "cumprod(v)              — running product → same shape as v\ncumprod(M)              — per-column running products (default dim 1)\ncumprod(M, 2)           — along rows\ncumprod(..., \"reverse\") — accumulate from end to start (MATLAB)\n\n  Same shape / dim rules as cumsum. Complex OK; empty keeps size.\n  Identity: cumprod(x)(end) == prod(x).\n\n  cumprod([1, 2, 3, 4])              → [1, 2, 6, 24]\n  cumprod([1, 2, 3, 4], \"reverse\")  → [24, 24, 12, 4]" },
    HelpEntry { name: "npv", brief: "Net present value (Excel end-of-period)",
        detail: "npv(rate, cf)             — Σ cf(t)/(1+rate)^t with cf(1) at t=1\nnpv(rate, cf, terminal)   — also discount terminal at t=numel(cf)\nnpv(rates, cf)            — one NPV per rate (vectorized)\n\n  Excel / numpy-financial convention (NOT MATLAB pvvar, which puts\n  CashFlow(1) at t=0). Errors for rate <= -1 or empty cf.\n\n  npv(0.1, [-100, 39, 59, 55, 20])  → ≈ 35.634\n  npv(0.08, [10, 20, 30], 100)     → CF + terminal at t=3" },
    HelpEntry { name: "irr", brief: "Internal rate of return (MATLAB Finance)",
        detail: "r = irr(cf)           — primary IRR; cf(1) is at t=0\n[r, all] = irr(cf)    — also every real root with r > -1\n\n  Matches MATLAB Financial Toolbox selection: minimum strictly\n  positive rate, else maximum non-positive. Errors when cash flows\n  never change sign (MATLAB returns NaN). Complex roots omitted\n  from `all`.\n\n  irr([-100000, 10000, 20000, 30000, 40000, 50000])  → ≈ 0.1201\n  [r, all] = irr([-1000, 6000, -10900, 5800])        → r=1" },
    HelpEntry { name: "argmin", brief: "1-based position of the minimum",
        detail: "argmin(v)      — 1-based index of the min in a vector or 1-D matrix → scalar\nargmin(M)      — per-column argmin → 1×N row matrix\nargmin(M, 2)   — per-row argmin → N×1 column\n\n  Comparison key matches `min`: real value for purely-real input,\n  magnitude |z| for complex input (diverges from MATLAB on equal\n  magnitudes — first-occurrence wins). NaN entries are skipped;\n  all-NaN input errors. Always agrees with the index from\n  [m, i] = min(...)." },
    HelpEntry { name: "argmax", brief: "1-based position of the maximum",
        detail: "argmax(v)      — 1-based index of the max in a vector or 1-D matrix → scalar\nargmax(M)      — per-column argmax → 1×N row matrix\nargmax(M, 2)   — per-row argmax → N×1 column\n\n  Same comparison-key and NaN rules as `argmin`. Always agrees with\n  the index from [m, i] = max(...)." },
    HelpEntry { name: "sort",   brief: "Sort along a dimension",
        detail: "sort(A)                 — ascending (default)\nsort(A, \"ascend\")       — explicit ascending\nsort(A, \"descend\")      — descending\nsort(A, dim)             — along dimension 1 or 2\nsort(A, dim, \"descend\") — both\n[s, i] = sort(A)        — sorted values and 1-based indices\n\n  Real values sort numerically. Any nonzero imaginary part sorts\n  that slice by magnitude, then by phase. NaN is higher than +Inf,\n  so ascending leaves NaNs last and descending leaves them first.\n  Ties keep their original order. -0 and +0 compare equal, so each\n  sign stays where it was.\n  A matrix sorts each column unless dim is given. A vector is a row,\n  so the default axis is its length; sort(v, 1) leaves v in place.\n\n  sort([3,1,2])                → [1, 2, 3]\n  sort([3,1,2], \"descend\")     → [3, 2, 1]\n  sort([3, 1; 1, 2])           → each column, top to bottom" },
    HelpEntry { name: "trapz",  brief: "Trapezoidal numerical integration (vectors and matrix columns)",
        detail: "trapz(v)      — integrate with unit spacing → scalar\ntrapz(x, v)   — integrate using x as sample positions → scalar\ntrapz(M)      — integrate each column of a matrix → 1×ncols row\ntrapz(x, M)   — per-column with shared x (length(x) == rows(M))\n\n  Double integral idiom:\n    row_int = trapz(xs, F);        % integrate columns\n    total   = trapz(ys, row_int);  % then the resulting row" },
    HelpEntry { name: "hist", brief: "Histogram — plot and return bin counts",
        detail: "hist(v)        — 10 bins (default)\nhist(v, n)     — n bins\nAssigned form returns a 2×n matrix: row 1 = bin centers, row 2 = counts.\nA bare `hist(v)` line draws the chart and echoes nothing.\n\nAlias: histogram()" },
    HelpEntry { name: "len",      brief: "Length of vector/string  (alias: length)",
        detail: "len(x)  — number of elements in a vector, the largest dimension of a matrix (max(size(M))), or characters (not bytes) in a string. 0 when any dimension is 0: length(zeros(4, 0)), length({}) and length(\"\") are 0. Structs and function handles are 1" },
    HelpEntry { name: "length",   brief: "Alias for len",
        detail: "length(x)  — see len" },
    HelpEntry { name: "numel",    brief: "Total number of elements",
        detail: "numel(x)  — total elements, prod(size(x)): rows*cols for dense or sparse matrices, m*n*p for tensor3, characters in a string, elements of a cell, 1 for scalars, structs and function handles" },
    HelpEntry { name: "isempty",  brief: "True when a value has no elements",
        detail: "isempty(x)  — true when any dimension is 0 (numel(x) == 0), including \"\", '' and {}\n\nWorks on dense, sparse, logical, integer, string, cell and table values.\nScalars, structs and function handles are never empty.\n\nExample:\n  S = speye(4);\n  isempty(S(:, []))   # true: a 4x0 sparse matrix\n  isempty(S)          # false" },
    HelpEntry { name: "size",     brief: "Dimensions as a 2- or 3-element vector",
        detail: "size(x)           — [rows, cols] for matrices/vectors, [m, n, p] for tensor3\nsize(x, dim)      — one dimension; a dim past the last dimension is 1\n[r, c, ...] = size(x) — one output per dimension; the last output is the\n                    product of the remaining dims, extra outputs are 1\n\n  {} and \"\" / '' are [0, 0]. A string is a char row: size(\"hello\") is [1, 5]\n  (MATLAB's string scalar \"\" is [1 1]; rustlab has no string scalar).\n  A struct or function handle is [1, 1]. [] and 1:0 are [1, 0].\n\n  [r, c] = size(zeros3(2, 3, 4))   # r = 2, c = 12" },
    HelpEntry { name: "ind2sub",  brief: "Linear index to subscripts (column-major, 1-based)",
        detail: "[I, J] = ind2sub(sz, IND)   — subscripts of each linear index\n[I, J, K] = ind2sub(sz, IND) — rank-3 form (arrays are at most rank 3)\nind2sub(sz, IND)             — one output merges every dimension, so it is IND\n\n  sz is a size vector, as from size(A): rows first. The index is the same\n  column-major order as A(k), reshape, and find.\n  Fewer outputs than dimensions fold the trailing sizes into the last\n  subscript. Extra outputs are 1. The result has the shape of IND.\n  An index outside the array (1 through the product of sz) is an error.\n\n  [r, c] = ind2sub([3, 3], [3, 4, 5, 6])   # r=[3,1,2,3], c=[1,2,2,2]" },
    HelpEntry { name: "sub2ind",  brief: "Subscripts to a linear index (column-major, 1-based)",
        detail: "IND = sub2ind(sz, I, J)     — linear index of each subscript pair\nIND = sub2ind(sz, I, J, K)   — rank-3 form\n\n  Inverse of ind2sub when the subscript count matches the size.\n  A trailing size of 1 may be omitted. An extra subscript pads sz with 1\n  and must be 1. A one-element subscript is repeated; other subscript\n  arrays must be the same size. A subscript outside the dimension is an error.\n\n  sub2ind([3, 3], 2, 2)                # 5\n  sub2ind([3, 4], [1, 2, 3], 2)        # [4, 5, 6]" },
    HelpEntry { name: "ndims",    brief: "Number of dimensions (2 or 3)",
        detail: "ndims(x)  — returns 3 for tensor3, 2 for everything else with a size: scalars, arrays, strings, cells, structs, function handles (Octave convention)" },
    // Matrix
    HelpEntry { name: "eye",       brief: "Identity matrix",
        detail: "eye(n)  — returns an n×n identity matrix" },
    HelpEntry { name: "transpose", brief: "Non-conjugate transpose  (also: A.')",
        detail: "transpose(A)  — transposes rows and cols without conjugating\n  Equivalent to the postfix operator A.'\n\n  Warning: postfix ' CONJUGATES — reshaping complex data with\n  src(:)' silently negates every imaginary part. Use src(:).'\n  (or transpose) when the intent is pure reshaping." },
    HelpEntry { name: "diag",      brief: "Create diagonal matrix or extract diagonal",
        detail: "diag(v)  — creates an n×n diagonal matrix from vector v (row, column or scalar)\ndiag(v, k)  — v on diagonal k (k > 0 above, k < 0 below; integer)\ndiag(M)  — extracts the main diagonal of matrix M as a vector\ndiag(M, k)  — extracts diagonal k\n\n  A length-1 input is a 1×1 matrix: size(diag(5)) is [1, 1], entry 5." },
    HelpEntry { name: "trace",     brief: "Sum of the main diagonal of a square matrix",
        detail: "trace(M)  — sum of the diagonal elements\n\n  M must be square. A non-square matrix is an error.\n  trace(scalar) returns the scalar unchanged." },
    HelpEntry { name: "reshape",   brief: "Reshape a vector, matrix, or tensor3",
        detail: "reshape(A, m, n)     — returns an m×n matrix (or length-n vector when m=1 or n=1)\nreshape(A, m, n, p)  — returns an m×n×p tensor3\n  Total elements must be preserved. Walk order is column-major (Octave convention).\n  A logical A stays logical with exactly the m×n shape (reshape(m > 0, 1, 4))." },
    HelpEntry { name: "repmat",    brief: "Tile a matrix",
        detail: "repmat(A, m, n)  — tiles matrix A m times vertically, n times horizontally" },
    HelpEntry { name: "horzcat",   brief: "Horizontal concatenation  (also: [A B])",
        detail: "horzcat(A, B, ...)  — concatenates matrices side by side (same row count required)" },
    HelpEntry { name: "vertcat",   brief: "Vertical concatenation  (also: [A; B])",
        detail: "vertcat(A, B, ...)  — stacks matrices vertically (same column count required)" },
    HelpEntry { name: "cat",       brief: "Concatenate along a given dimension",
        detail: "cat(dim, A, B, ...)  — dim=1 (rows, like vertcat), dim=2 (cols, like horzcat),\n  dim=3 (pages, stacks matrices/tensor3s into a tensor3).\n  Example: cat(3, M1, M2)  → 2-page tensor3 from two equal-size matrices." },
    // Tensor3 (rank-3)
    HelpEntry { name: "zeros3",    brief: "Rank-3 zero tensor",
        detail: "zeros3(m, n, p)     — m×n×p complex zero tensor\nzeros3([m, n, p])   — same (accepts size() output)\n  Slices match MATLAB: A(:, :, k) is m×n, A(i, :, :) is 1×n×p,\n  A(:, j, :) is m×1×p (use squeeze for the dropped-singleton matrix).\n  A(:) / A(k) / A(mask) are linear, column-major; A(i, j) folds pages." },
    HelpEntry { name: "ones3",     brief: "Rank-3 ones tensor",
        detail: "ones3(m, n, p)     — m×n×p complex ones tensor\nones3([m, n, p])   — same (accepts size() output)" },
    HelpEntry { name: "rand3",     brief: "Uniform random rank-3 tensor  [0, 1)",
        detail: "rand3(m, n, p)  — m×n×p tensor of samples from U[0, 1)" },
    HelpEntry { name: "randn3",    brief: "Normal random rank-3 tensor  (mean 0, std 1)",
        detail: "randn3(m, n, p)  — m×n×p tensor of samples from N(0, 1)" },
    HelpEntry { name: "permute",   brief: "Reorder the axes of a tensor3",
        detail: "permute(A, [d1, d2, d3])  — reorders axes according to the permutation\n  permute(A, [2, 1, 3])  swaps rows and columns, leaves pages alone" },
    HelpEntry { name: "squeeze",   brief: "Drop singleton dimensions",
        detail: "squeeze(A)  — removes any dimensions of length 1 from a tensor3.\n  (m, n, 1) → matrix(m, n);  (m, 1, p) → matrix(m, p);  (1, n, p) → matrix(n, p)\n  (m, 1, 1) → vector(m);     (1, 1, 1) → scalar\n  Non-tensor3 inputs pass through unchanged.\n  squeeze(T(i, :, :)) turns the 1×n×p slice into an n×p matrix." },
    // Linear algebra
    HelpEntry { name: "dot",      brief: "Inner (dot) product of two vectors",
        detail: "dot(u, v)  — sum of element-wise products; conjugates u for complex vectors\n  Accepts dense, sparse, or mixed dense/sparse vector operands.\n  sparse·sparse uses O(nnz) merge; sparse·dense uses O(nnz) gather." },
    HelpEntry { name: "cross",    brief: "3-element cross product",
        detail: "cross(u, v)  — both vectors must have exactly 3 elements" },
    HelpEntry { name: "outer",    brief: "Outer (tensor) product of two vectors → N×M matrix",
        detail: "outer(a, b)  — result[i,j] = a[i] * b[j]\n  Accepts vectors or scalars." },
    HelpEntry { name: "kron",     brief: "Kronecker tensor product of two matrices",
        detail: "kron(A, B)  — for A (m×n) and B (p×q) returns an mp×nq matrix\n  Block (i,j) equals A[i,j]*B. Accepts matrices, vectors, or scalars.\n  A vector is a 1×n row: kron(v, c) and kron(c, v) are outer products." },
    HelpEntry { name: "norm",     brief: "2-norm of a vector or a dense matrix",
        detail: "norm(v)       — L2 norm of a vector\nnorm(v, p)    — p-norm (1, 2, Inf, or any p > 0)\nnorm(M)       — 2-norm of a dense matrix (largest singular value)\nnorm(M, 1)    — max absolute column sum\nnorm(M, 2)    — same as norm(M)\nnorm(M, Inf)  — max absolute row sum\nnorm(M, \"fro\") — Frobenius, one pass over the entries\n  The 2-norm is a capped Lanczos iteration. Ctrl+C stops it and\n  returns to the prompt. An empty matrix is 0. A NaN entry makes\n  the 2-norm NaN. An Inf entry makes it Inf, unless a NaN is also\n  present.\n  A sparse matrix is different: norm(S) and norm(S, \"fro\") are\n  Frobenius. norm(S, 2) is the spectral norm (the matrix is densified;\n  above 512 on a side it errors). Any other sparse p is an error." },
    HelpEntry { name: "cond", brief: "Matrix condition number",
        detail: "cond(A)       — 2-norm condition number σ_max/σ_min (SVD)\ncond(A, 2)    — same\ncond(A, 1)    — ‖A‖₁ ‖A⁻¹‖₁, square matrices only\ncond(A, Inf)  — ‖A‖_∞ ‖A⁻¹‖_∞, square matrices only\n  A singular or zero matrix returns Inf, not an error.\n  A rectangular matrix has a 2-norm condition number; 1 and Inf require square.\n\n  cond([1, 0; 0, 100])  →  100" },
    HelpEntry { name: "det",      brief: "Determinant of a square matrix",
        detail: "det(M)  — LU with partial pivoting. A tiny pivot is still eliminated;\n  only an exact zero pivot is left in place. Non-finite entries are an error.\n  det of a 0×0 matrix is 1." },
    HelpEntry { name: "inv",      brief: "Inverse of a square matrix",
        detail: "inv(M)  — Gauss-Jordan with partial pivoting\n  Errors when a pivot is numerically zero relative to the largest entry\n  (eps · n · scale), or when an entry is NaN or Inf.\n  A well-conditioned matrix with tiny entries, such as 1e-16*eye(n), inverts." },
    HelpEntry { name: "expm",     brief: "Matrix exponential  e^M",
        detail: "expm(M)  — scaling-and-squaring with a [6/6] Padé approximant\n  Used for time evolution: expm(-j*H*t)" },
    HelpEntry { name: "^", brief: "Matrix power (mpower) on a square matrix",
        detail: "A^k            — MATLAB mpower for square A (since 0.3.111)\nA.^k           — element-wise power (unchanged)\n2^A            — scalar^matrix via eigendecomposition\n\n  Integer k ≥ 0: exponentiation by squaring (A^0 = I).\n  Negative integer: inv(A)^|k| (errors if A is singular).\n  Non-integer k: V * diag(lambda.^k) * inv(V).\n  Non-square A with ^ is an error — use .^.\n  Scalar and vector ^ stay element-wise.\n\nExample:\n  A = [1, 2; 3, 4]; A^2    % [7, 10; 15, 22]  (= A*A)\n  A.^2                     % [1, 4; 9, 16]" },
    HelpEntry { name: "linsolve", brief: "Solve the linear system  A*x = b",
        detail: "linsolve(A, b)  — A must be square. Same solve as A \\ b.\n  A vector b is a column. A dense solution is n×1.\n  A singular A warns and returns the LU result.\n  Square sparse A uses the sparse solver (as A \\ b; also n×1).\n\nExample:\n  x = linsolve([2, 1; 1, 3], [5, 10])    % [1; 3]" },
    HelpEntry { name: "mldivide", brief: "Left division  A\\b",
        detail: "x = A \\ b\nx = mldivide(A, b)\n  A vector on the right is a column. One solution is n×1.\n  An explicit one-row matrix stays a row.\n  Square dense A: triangular solve if triangular, Cholesky if Hermitian\n  positive definite, else LU with partial pivoting, including a zero\n  pivot (Inf when the residual is nonzero, plus a singular warning).\n  Rectangular A uses column-pivoted QR. Free variables are 0.\n  That basic solution is not the minimum-norm solution.\n  A scalar A divides element-wise. A decomposition dA solves with its\n  stored factor.\n  Several columns of b are several right-hand sides.\n  Square sparse A: substitution if diagonal or triangular with a full\n  diagonal (e.g. a chol factor R), else spsolve's auto path (Cholesky;\n  Cholesky after removing pin_dirichlet rows; else LU), nested dissection or natural\n  order by predicted fill, one factorization for all columns of b.\n  The result is n×1 (1-D before 0.3.86: drop any x' used to make a\n  column). A real sparse A takes a complex b. Rectangular sparse A is\n  solved dense only up to 2000000 entries.\n\nExample:\n  x = [2, 1; 1, 3] \\ [5, 10]    % [1; 3], size [2, 1]" },
    HelpEntry { name: "mrdivide", brief: "Right division  B/A",
        detail: "X = B / A\nX = mrdivide(B, A)\n  Solves X * A = B by conjugate transposition: (A' \\ B')'.\n  Two matrices, a matrix and a row, a row and a matrix, or a scalar\n  numerator (2 / M, 2 / v) use this.\n  A scalar denominator (M / 2, v / 2) stays element-wise.\n  Two vectors with / are still an error; use ./ .\n  A .\\ B is element-wise B ./ A (same broadcasting, same kernel).\n\nExample:\n  x = [5, 10] / [2, 1; 1, 3]    % [1, 3]" },
    HelpEntry { name: "eig",      brief: "Eigenvalues / eigendecomposition (nargout-aware)",
        detail: "e = eig(A)                    — N×1 column vector of eigenvalues\n  Hermitian A: real and ascending, orthonormal V. Real A: exact conjugate pairs.\n[V, D] = eig(A)               — V eigenvector matrix (column k ↔ D(k,k))\n                                D diagonal matrix of eigenvalues (matlab default)\ne = eig(A, B)                 — generalized: A·v = λ·B·v\n[V, D] = eig(A, B)            — generalized eigenvectors and eigenvalues\n\nOutput-form flag (matlab convention) — overrides the default D shape:\n  eig(A, \"vector\")              — D as N×1 column vector\n  eig(A, \"matrix\")              — D as N×N diagonal matrix\n  [V, D] = eig(A, \"vector\")     — D vector even with two outputs\n  [V, D] = eig(A, B, \"matrix\")  — generalized form, explicit diagonal\n\n  Standard form (`dense_eig`): Hermitian → tridiagonal + implicit QL\n  (real ascending eigenvalues, orthonormal V). Real → Francis\n  double-shift QR. Complex → single-shift QR. Eigenvectors come from\n  the Schur form, not inverse iteration. Inf/NaN, and a QR iteration\n  that does not converge, are errors. The generalized form is\n  eig(inv(B)*A).\n  A defective matrix can still give nearly parallel columns of V;\n  the eigenvalues remain accurate.\n  Generalized form requires B invertible (Cholesky-route for SPD B is\n  a future optimization; QZ for non-invertible B is deferred).\n\nExample:\n  A = [3, 1; 1, 3]; B = [2, 0; 0, 1];\n  [V, D] = eig(A, B);\n  norm(A*V - B*V*D)         % ~ 1e-15" },
    HelpEntry { name: "eigs",     brief: "Sparse partial eigensolver — Lanczos / Arnoldi",
        detail: "[V, D] = eigs(A, n)\n[V, D] = eigs(A, n, which)         — \"sm\" (default) | \"lm\"\n[V, D] = eigs(A, B, n)            — generalized A x = λ B x; B SPD\n[V, D] = eigs(A, B, n, which)\n\n  A (and B) must be sparse — call sparse(A) first if dense.\n  Returns:\n    V — n_rows × n dense matrix of eigenvectors (column k ↔ D(k))\n    D — length-n vector of eigenvalues\n\nDispatch:\n  Hermitian / SPD A → hand-rolled Lanczos with full reorthogonalization.\n  General A         → hand-rolled Arnoldi with modified Gram-Schmidt.\n  Generalized form  → reduce via SparseChol(B), route through Arnoldi.\n\nDefault Krylov dimension is min(n_rows, max(6n+10, 40)). Smallest-magnitude\npairs of a real matrix use shift-and-invert. A Hermitian eigenvalue is\nstored with imaginary part exactly 0, so D(k) is a real scalar. Implicit\nrestart is deferred; if convergence stalls on a closely-spaced spectrum,\nincrease the matrix size or wait for the next phase.\n\nExample:\n  L = -1 * laplacian_2d(20, 20);   % SPD form: -∇²\n  [V, D] = eigs(L, 4, \"sm\");        % four lowest eigenmodes" },
    HelpEntry { name: "ellipke", brief: "Complete elliptic integrals K(m) and E(m)",
        detail: "K = ellipke(m)\n[K, E] = ellipke(m)\n\n  Complete elliptic integrals of the first (K) and second (E) kind,\n  computed with the arithmetic-geometric mean (AGM).\n\n  PARAMETER CONVENTION: m is the *parameter* m = k² — pass the squared\n  modulus. For modulus k use ellipke(k^2).\n\n  Domain m in [0, 1]; m = 1 returns K = Inf, E = 1. Elementwise over\n  vectors and matrices.\n\n  Example (coaxial loop mutual inductance kernel):\n    k2 = 4*R1*R2 / ((R1+R2)^2 + d^2);\n    [K, E] = ellipke(k2);" },
    HelpEntry { name: "laguerre", brief: "Associated Laguerre polynomial  L_n^α(x)",
        detail: "laguerre(n, alpha, x)  — 3-term recurrence; x may be scalar/vector/matrix\n  Used for hydrogen radial wavefunctions." },
    HelpEntry { name: "legendre", brief: "Associated Legendre polynomial  P_l^m(x)",
        detail: "legendre(l, m, x)  — Condon-Shortley convention; x may be scalar/vector/matrix\n  0 <= m <= l required. Used for spherical harmonics." },
    HelpEntry { name: "factor",   brief: "Prime factorization of a positive integer",
        detail: "factor(n)  — returns a real vector of prime factors in ascending order\n  factor(12) → [2, 2, 3]\n  factor(17) → [17]" },
    // DSP
    HelpEntry { name: "fir_lowpass",  brief: "FIR low-pass filter coefficients",
        detail: "fir_lowpass(taps, cutoff_hz, sample_rate, window)\n  window: \"hann\", \"hamming\", \"blackman\", \"rectangular\", \"kaiser\"" },
    HelpEntry { name: "fir_highpass", brief: "FIR high-pass filter coefficients",
        detail: "fir_highpass(taps, cutoff_hz, sample_rate, window)" },
    HelpEntry { name: "fir_bandpass", brief: "FIR band-pass filter coefficients",
        detail: "fir_bandpass(taps, low_hz, high_hz, sample_rate, window)" },
    HelpEntry { name: "butterworth_lowpass",  brief: "Butterworth IIR low-pass",
        detail: "b = butterworth_lowpass(order, cutoff_hz, sample_rate)\n[b, a] = butterworth_lowpass(order, cutoff_hz, sample_rate)\n  One output is the numerator, as before. Two outputs also return the\n  monic denominator. The −3 dB point is at cutoff_hz.\n  y = filter(b, a, x)    or    y = filtfilt(b, a, x)" },
    HelpEntry { name: "butterworth_highpass", brief: "Butterworth IIR high-pass",
        detail: "b = butterworth_highpass(order, cutoff_hz, sample_rate)\n[b, a] = butterworth_highpass(...)\n  Same one-output / two-output split as butterworth_lowpass." },
    HelpEntry { name: "upfirdn",  brief: "Upsample·filter·downsample via polyphase decomposition",
        detail: "upfirdn(x, h, p, q)\n  x — input signal (complex vector)\n  h — real FIR filter coefficients\n  p — upsample factor (>= 1)\n  q — downsample factor (>= 1)\n\nSplits h into p polyphase subfilters; each output sample costs ceil(len(h)/p)\nmultiply-adds instead of len(h) — optimal polyphase complexity.\n\nOutput length: floor(((len(x)-1)*p + len(h) - 1) / q) + 1\n\nExamples:\n  y = upfirdn(x, h, 4, 1)   # 4x interpolation\n  y = upfirdn(x, h, 1, 3)   # 3x decimation\n  y = upfirdn(x, h, 3, 2)   # 3/2 rate conversion" },
    HelpEntry { name: "convolve", brief: "Linear convolution of two vectors",
        detail: "convolve(x, h)  — returns x convolved with h" },
    HelpEntry { name: "xcorr", brief: "Cross-correlation, zero lag in the middle",
        detail: "r = xcorr(x)\nr = xcorr(x, y)\nr = xcorr(x, y, maxlag)\nr = xcorr(..., scale)\n[r, lags] = xcorr(...)\n\n  Positive lag m is sum_n x(n+m) conj(y(n)). lags runs from -maxlag\n  to +maxlag. With maxlag omitted, the longer input has length N and\n  the result has length 2N-1. The shorter input is treated as\n  zero-padded at the end.\n\n  scale is \"none\" (raw sums, the default), \"biased\" (divide by N),\n  \"unbiased\" (divide by N-|m|), or \"normalized\" / \"coeff\"\n  (divide by sqrt of the two zero-lag energies). A matrix with\n  several columns accepts only \"none\".\n\n  A vector stays a row. An n×1 matrix returns an (2N-1)×1 column.\n  A matrix with several columns is one signal per column; the result\n  has one column per pair, column (i-1)*n+j correlating column i\n  with column j. xcorr([]) is an empty row. A 0×N matrix returns\n  a 0×N² matrix. A maxlag whose length 2*maxlag+1 does not fit, or a\n  pair-count that does not fit, is an error (the array cap), not a panic.\n\n  xcov is the same after each signal has its mean removed." },
    HelpEntry { name: "xcov", brief: "Cross-covariance (xcorr of demeaned signals)",
        detail: "xcov(...)  — same arguments and lag axis as xcorr, after each\n  signal has its mean removed. A constant input is all zeros.\n  A maxlag that does not fit is an error, same as xcorr." },
    HelpEntry { name: "window",   brief: "Generate a window function vector",
        detail: "window(name, n)  — name: \"hann\", \"hamming\", \"blackman\", \"rectangular\", \"kaiser\"" },
    // FFT
    HelpEntry { name: "fft",      brief: "Forward DFT — output length equals input length",
        detail: "fft(v)     — complex spectrum with exactly length(v) bins\nfft(v, n)  — zero-pad or truncate v to n samples first (any positive n)\n\nPower-of-two lengths use the radix-2 fast path; other lengths use the\nBluestein (chirp-z) transform. Build the frequency axis with\nf = fftfreq(length(X), fs) — it always matches." },
    HelpEntry { name: "ifft",     brief: "Inverse DFT (any length)",
        detail: "ifft(V)     — inverse transform with 1/n scaling; any input length\nifft(V, n)  — pad or truncate to n first\n\nifft(fft(x)) reconstructs x exactly (same length)." },
    HelpEntry { name: "fftshift", brief: "Shift zero-frequency component to center",
        detail: "fftshift(V)  — rearranges FFT output so DC is at the center" },
    HelpEntry { name: "fftfreq",  brief: "FFT frequency axis",
        detail: "fftfreq(n, sample_rate)  — frequency bin values for an n-point FFT" },
    HelpEntry { name: "spectrum", brief: "DC-centered spectrum matrix ready for plotdb",
        detail: "spectrum(X, sample_rate)  — applies fftshift and pairs with Hz frequency axis\n  Returns 2×n matrix: row 1 = Hz (DC centered), row 2 = complex spectrum\n  Pass directly to plotdb()" },
    HelpEntry { name: "pwelch", brief: "Welch's power spectral density estimator",
        detail: "pwelch(x, fs)\npwelch(x, fs, window)\npwelch(x, fs, window, noverlap)\npwelch(x, fs, window, noverlap, nfft)\npwelch(x, fs, window, noverlap, nfft, sided)\n[Pxx, f] = pwelch(...)\n\n  window   — string name (\"hann\", \"hamming\", \"blackman\", \"rect\", \"kaiser\"),\n             integer length (Hamming of that length), or real coefficient vector\n  noverlap — overlap in samples (default = window length / 2)\n  nfft     — FFT size (default = window length; padded to next power of two)\n  sided    — \"onesided\", \"twosided\", or \"auto\" (default; one-sided for real, two-sided for complex)\n\nDefault settings: Hamming window of length floor(2*length(x)/9),\n50% overlap, no detrending. Auto-plots dB PSD when called bare.\n\nExample:\n  [Pxx, f] = pwelch(x, 1000);\n  pwelch(x, 1000, \"hamming\", 128, 512);" },
    HelpEntry { name: "stft", brief: "Short-Time Fourier Transform",
        detail: "stft(x, fs)\nstft(x, fs, window, noverlap, nfft, sided)\n[S, f, t] = stft(...)\n\nDefaults: Hann window of length 128, 50% overlap,\nnfft = window length (padded up to next power of two), sided = \"auto\".\n\nReturns a complex matrix S with rows indexed by frequency (low at row 1)\nand columns indexed by time frame. Bare call also auto-renders a 20*log10(|S|)\nspectrogram on the current subplot.\n\nExample:\n  [S, f, t] = stft(x, 1000);\n  stft(x, 1000, \"hamming\", 256, 1024);   % bare call -> spectrogram render" },
    HelpEntry { name: "spectrogram", brief: "Heatmap of |STFT|^2 in dB",
        detail: "spectrogram(x, fs)\nspectrogram(x, fs, window, noverlap, nfft, sided)\n\nPlot-only wrapper around stft(). Renders 20*log10(|S|) via imagesc with\nviridis colormap, an 80 dB dynamic-range floor, and physics-convention\ny-axis (frequency increases upward).\n\nNo data is returned — for the underlying matrices, use [S, f, t] = stft(...).\n\nExample:\n  spectrogram(x, 1000);\n  spectrogram(x, 1000, \"hamming\", 256, 1024);" },
    HelpEntry { name: "waterfall", brief: "Frequency waterfall (downward-scrolling spectrogram orientation)",
        detail: "waterfall(x, fs)\nwaterfall(x, fs, window, noverlap, nfft, sided)\n[W, f, t] = waterfall(...)\n\nReturns the magnitude spectrogram oriented for a downward-scrolling\ndisplay. W is a real [n_time × n_freqs] matrix in dB with row 1 = newest\nsegment and the last row = first segment. Columns are frequency bins\n(col 1 = DC). The time vector t is aligned with rows and therefore\nmonotonically decreasing (latest segment first).\n\nArgument forms mirror stft / spectrogram. The combined live two-panel\nview (line spectrum on top, downward waterfall heatmap below) is the\nstreaming form — see waterfall_stream (Phase 3).\n\nExample:\n  [W, f, t] = waterfall(x, 1000);\n  W_newest_row = W(1, :);   % current spectrum (most recent segment)" },
    HelpEntry { name: "cwt", brief: "Continuous Wavelet Transform (Morlet)",
        detail: "cwt(x, fs)\ncwt(x, fs, \"morlet\")\ncwt(x, fs, \"morlet\", n_scales)\ncwt(x, fs, \"morlet\", scales_vector)\n[W, freqs, t] = cwt(...)\n\nAnalytic Morlet wavelet (ω₀ = 6). Returns a complex matrix W with\nn_scales rows and length(x) columns; freqs = ω₀·fs/(2π·scales) per row;\nt = (0..len)/fs. Default scale grid: 64 log-spaced from 2 samples to\nlength(x)/4 (high to low frequency).\n\nBare calls auto-render the magnitude scalogram on the current subplot.\nWhen scales are log-spaced (default), the row-index axis is effectively\na logarithmic frequency axis — finer time resolution at high frequencies,\nfiner frequency resolution at low frequencies (the canonical CWT trade-off).\n\nExample:\n  [W, freqs, t] = cwt(x, 1000);\n  cwt(x, 1000, \"morlet\", 128);   % bare call -> scalogram render" },
    HelpEntry { name: "scalogram", brief: "Heatmap of |CWT| in dB",
        detail: "scalogram(x, fs)\nscalogram(x, fs, \"morlet\")\nscalogram(x, fs, \"morlet\", n_scales | scales_vector)\n\nPlot-only wrapper around cwt(). Renders 20*log10(|W|) via imagesc with\nviridis colormap, an 80 dB dynamic-range floor, and physics-convention\ny-axis (high frequencies at the top).\n\nNo data is returned — for the underlying matrices use [W, freqs, t] = cwt(...).\n\nExample:\n  scalogram(x, 1000);" },
    // Kaiser FIR
    HelpEntry { name: "fir_lowpass_kaiser",  brief: "Auto-designed Kaiser lowpass FIR",
        detail: "fir_lowpass_kaiser(cutoff_hz, trans_bw_hz, stopband_attn_db, sample_rate)\n  Beta and tap count computed automatically from attenuation and transition bandwidth." },
    HelpEntry { name: "fir_highpass_kaiser", brief: "Auto-designed Kaiser highpass FIR",
        detail: "fir_highpass_kaiser(cutoff_hz, trans_bw_hz, stopband_attn_db, sample_rate)" },
    HelpEntry { name: "fir_bandpass_kaiser", brief: "Auto-designed Kaiser bandpass FIR",
        detail: "fir_bandpass_kaiser(low_hz, high_hz, trans_bw_hz, stopband_attn_db, sample_rate)" },
    HelpEntry { name: "fir_notch", brief: "FIR notch filter (spectral inversion of bandpass)",
        detail: "fir_notch(center_hz, bandwidth_hz, sample_rate, num_taps, window)\n  Rejects a narrow band around center_hz." },
    // Fixed-point quantization
    HelpEntry { name: "qfmt", brief: "Create a Q-format spec (word bits, frac bits, rounding, overflow)",
        detail: "qfmt(word_bits, frac_bits)\nqfmt(word_bits, frac_bits, round_mode)\nqfmt(word_bits, frac_bits, round_mode, overflow_mode)\n\n  round_mode:    floor (default/hardware), ceil, zero, round, round_even\n  overflow_mode: saturate (default), wrap\n\nExample:\n  fmt = qfmt(16, 15, \"round_even\", \"saturate\")  # Q0.15, 16-bit" },
    HelpEntry { name: "quantize", brief: "Quantize a scalar / vector / matrix to a Q-format grid",
        detail: "quantize(x, fmt)\n  x   — scalar, complex, vector, or matrix\n  fmt — QFmt spec from qfmt()\n\nReal and imaginary parts are quantized independently.\nReturns same type as input — compatible with all math and plot functions.\n\nExample:\n  fmt = qfmt(16, 15)\n  xq  = quantize(x, fmt)" },
    HelpEntry { name: "qadd", brief: "Fixed-point element-wise add, quantized to fmt",
        detail: "qadd(a, b, fmt)\n  a, b — real scalars or vectors (same length)\n  fmt  — output QFmt spec\n\nComputes a+b at full precision, then quantizes to fmt.\n\nExample:\n  y = qadd(xq, offset, fmt)" },
    HelpEntry { name: "qmul", brief: "Fixed-point element-wise multiply, quantized to fmt",
        detail: "qmul(a, b, fmt)\n  a, b — real scalars or vectors (same length)\n  fmt  — output QFmt spec\n\nFull Q-product computed internally; result rounded to fmt.\n\nExample:\n  y = qmul(xq, gain, fmt)" },
    HelpEntry { name: "qconv", brief: "Fixed-point FIR convolution, output quantized to fmt",
        detail: "qconv(x, h, fmt)\n  x   — input signal (real vector)\n  h   — filter coefficients (real vector)\n  fmt — output QFmt spec\n\nAccumulates products at full precision, then quantizes each output.\nOutput length = len(x) + len(h) - 1.\n\nExample:\n  y = qconv(xq, hq, fmt)" },
    HelpEntry { name: "snr", brief: "Signal-to-noise ratio in dB between reference and quantized signal",
        detail: "snr(x_ref, x_quantized)\n  Both must be real vectors of equal length.\n  Returns 10*log10(signal_power / noise_power) in dB.\n  Returns Inf when signals are identical.\n\nExample:\n  db = snr(y_ref, y_q)\n  print(db)" },
    HelpEntry { name: "firpm",    brief: "Parks-McClellan optimal equiripple FIR filter",
        detail: "firpm(n_taps, bands, desired)\nfirpm(n_taps, bands, desired, weights)\n  bands   — normalized frequency edges [0,1], 1 = Nyquist; pairs define each band\n  desired — target amplitude at each band edge (piecewise-linear)\n  weights — optional, one value per band pair (default: all 1.0)\n  Example (lowpass): firpm(63, [0,0.2,0.3,1], [1,1,0,0])" },
    HelpEntry { name: "freqz",    brief: "Complex frequency response of a filter",
        detail: "freqz(h, n_points, sample_rate)  — 2×n matrix: row 1 = Hz, row 2 = H(f)\n  n points on [0, Nyquist): f_k = k·sample_rate/(2·n_points), k = 0..n-1.\n  Nyquist itself is not included. The grid does not depend on n being a power of two." },
    // Plotting
    // ML / activation functions
    HelpEntry { name: "softmax",   brief: "Softmax probability distribution",
        detail: "softmax(v)        — numerically-stable softmax over a vector\n  softmax(M)        — per-row softmax of a matrix (ML default, dim=2)\n  softmax(M, dim)   — per-row (2) or per-column (1) softmax\n  Subtracts the per-slice max before exp() to prevent overflow.\n  Each output slice sums to 1.0. exp is rustlab's own (within one ulp,\n  same bits on every platform).\n  softmax([1,2,3,4])         → [0.032, 0.087, 0.237, 0.644]\n  softmax([1,2; 3,4])        → 2x2 with each row summing to 1\n  softmax([1,2; 3,4], 1)     → 2x2 with each column summing to 1" },
    HelpEntry { name: "relu",      brief: "Rectified linear unit  max(0, x)",
        detail: "relu(x)  — element-wise max(0, x)\n  Accepts scalar, vector, or matrix.\n  relu([-3, 0, 2, 5])  → [0, 0, 2, 5]" },
    HelpEntry { name: "gelu",      brief: "Gaussian error linear unit",
        detail: "gelu(x)  — 0.5·x·(1 + tanh(√(2/π)·(x + 0.044715·x³)))\n  Accepts scalar, vector, or matrix.\n  Allows small negative outputs near x ≈ -0.17.\n  Derivative: gelu_grad(x)." },
    HelpEntry { name: "gelu_grad", brief: "Derivative of gelu (for backpropagation)",
        detail: "gelu_grad(x)  — d/dx gelu(x), element-wise, for the same tanh approximation:\n  u = √(2/π)·(x + 0.044715·x³)\n  0.5·(1 + tanh u) + 0.5·x·(1 − tanh² u)·√(2/π)·(1 + 3·0.044715·x²)\n  Accepts scalar, vector, or matrix.\n  gelu_grad(0)  → 0.5\n  Backprop through gelu:  dX = dY .* gelu_grad(X)" },
    HelpEntry { name: "layernorm", brief: "Layer normalisation  (x − mean) / std",
        detail: "layernorm(v)               — vector: zero mean, unit variance\nlayernorm(v, eps)          — vector with custom epsilon (default 1e-5)\nlayernorm(M)               — matrix: per-row by default (ML convention,\n                              rows = samples, cols = features)\nlayernorm(M, dim)          — dim=2 per-row (default), dim=1 per-column\nlayernorm(M, dim, eps)     — full form\n\n  Uses population variance (divides by N, not N-1).\n  1-D-shaped matrices (1×N or N×1) are treated as vectors regardless\n  of dim, matching how sum/mean handle the same shapes.\n\n  Note: layernorm's per-row default diverges from sum/mean/std (which\n  default to dim=1). The ML convention dominates here." },
    HelpEntry { name: "print", brief: "Print values to stdout",
        detail: "print(a, b, ...)  — prints space-separated values followed by newline\n  A negative zero prints as 0 (print(-0) is 0).\n  Integers print with their class and every digit (not rounded through double)." },
    HelpEntry { name: "plot",  brief: "Plot a vector in the terminal",
        detail: "plot(v)  or  plot(v, \"title\")  — opens a ratatui terminal chart; press any key to close\n  plot(v, \"title\", \"color\")  — color: r, g, b, c, m, y, k, w\n  plot(x1, y1, x2, y2, ...)  — one series per (x, y) pair\n  plot(x, y, \"r--\")  or  plot(x1, y1, \"r--\", x2, y2, \"bo\")  — line spec after a pair\n    colour letter, style (- -- : -.), marker (+ o * . x s d ^ v > < p h).\n    : and -. draw dashed. Marker alone = points; style+marker (b-o) = both.\n    A spec that is not a line spec, with more data after it, is an error.\n    A dangling x (plot(x1, y1, x2)) is an error. plot(y1, y2) is one pair.\n  plot(labels, y)  or  plot(labels, y, \"title\")  — categorical x-axis\n    labels is a string array, e.g. {\"Mon\",\"Tue\",\"Wed\"}; one label per y point.\n\nExample:\n  plot({\"Mon\",\"Tue\",\"Wed\",\"Thu\",\"Fri\"}, [12, 19, 14, 22, 18], \"Daily\")\n  plot(t, y1, \"r\", t, y2, \"b--\")" },
    HelpEntry { name: "stem",  brief: "Stem plot of a vector",
        detail: "stem(v)  or  stem(v, \"title\")  — discrete-sample stem chart" },
    HelpEntry { name: "errorbar", brief: "Line plot with vertical error bars",
        detail: "errorbar(y, e)              — y vs 0..n-1 with symmetric errors e\nerrorbar(x, y, e)           — explicit x, symmetric errors\nerrorbar(x, y, neg, pos)    — asymmetric lower/upper errors\n  Optional style/color args match plot() (\"r\", \"b--\", \"label\", name, …).\n  Whiskers use theme series colours (no hardcoded black/white).\n  Works with hold, subplot, legend, title, xlabel, ylabel.\n\nExample:\n  x = 1:5; y = [1, 2, 1.5, 3, 2.5]; e = 0.2 * ones(1, 5);\n  errorbar(x, y, e, \"r\", \"label\", \"mean±σ\");\n  title(\"Measurements\"); xlabel(\"trial\"); ylabel(\"value\");" },
    HelpEntry { name: "bar",       brief: "Bar chart in the terminal",
        detail: "bar(y)                — bars at positions 0,1,2,…\nbar(x, y)             — bars at explicit x positions\nbar(labels, y)        — categorical bars with string array labels\nbar(labels, y, title) — categorical bars with title\nbar(y, \"title\")        — with title\nbar(x, y, \"title\")     — explicit positions with title\nbar(M)                — grouped bar chart (each column = group)\nbar(x, M)             — grouped bars at explicit x positions\nbar(x, M, \"title\")    — grouped bars with title\n  Negative heights supported (bars extend below zero).\n\nExamples:\n  bar([10, 20, 30])\n  bar({'Jan','Feb','Mar'}, [10, 20, 30], 'Sales')" },
    HelpEntry { name: "scatter",   brief: "Scatter plot in the terminal",
        detail: "scatter(x, y)          — plot (x,y) points as dots\nscatter(x, y, \"title\") — with title\n  No lines drawn between points.\n  Press any key to close." },
    HelpEntry { name: "hline",     brief: "Horizontal reference line",
        detail: "hline(y)               — dashed horizontal line at y\nhline(y, \"color\")       — with color (\"r\", \"b\", \"green\", etc.)\nhline(y, \"color\", \"label\")  — with color and legend label\nhline([y1, y2, ...])   — multiple horizontal lines\n  Best used with hold(\"on\") to overlay on existing plots.\n  yline() is an alias." },
    HelpEntry { name: "loglog",    brief: "Log-log line plot (real data, logarithmic axes)",
        detail: "loglog(x, y [, opts])  — both axes use a logarithmic scale\n  x and y stay the values you passed (they are not replaced by log10).\n  Both must be strictly positive. Tick marks are decades (1, 10, 100, …).\n  xlim and ylim are in those same units (terminal, SVG, and PNG).\n  Same option syntax as plot().\n\nExample:\n  x = logspace(0, 3, 50);\n  y = x .^ 2;             % power law\n  loglog(x, y)            % straight line, slope 2" },
    HelpEntry { name: "semilogx",  brief: "Log-x, linear-y line plot",
        detail: "semilogx(x, y [, opts])  — logarithmic x-axis, linear y-axis\n  x stays the values you passed (not log10(x)). x must be strictly positive.\n  Tick marks on x are decades. xlim and ylim are in the same units\n  as the data (terminal, SVG, and PNG). Same option syntax as plot()." },
    HelpEntry { name: "semilogy",  brief: "Linear-x, log-y line plot",
        detail: "semilogy(x, y [, opts])  — linear x-axis, logarithmic y-axis\n  y stays the values you passed (not log10(y)). y must be strictly positive.\n  Tick marks on y are decades. xlim and ylim are in the same units\n  as the data (terminal, SVG, and PNG). Same option syntax as plot()." },
    HelpEntry { name: "polar",     brief: "Polar coordinate plot via Cartesian pre-transform",
        detail: "polar(theta, r [, opts])  — plot (r·cos θ, r·sin θ)\n  theta in radians, r in arbitrary units. Both real-valued.\n  Axes are labeled \"r·cos(θ)\", \"r·sin(θ)\". A future enhancement will\n  add radial gridlines via a proper polar plot kind in the renderer.\n\nExample:\n  theta = linspace(0, 2*pi, 360);\n  r = 1 + 0.3 * cos(3 * theta);   % three-petal rose\n  polar(theta, r)" },
    HelpEntry { name: "yline",     brief: "Horizontal reference line (alias for hline)",
        detail: "yline(y) / yline(y, \"color\") / yline(y, \"color\", \"label\")\n  Same as hline. Convenient when reading MATLAB-flavoured code where\n  yline is the more common spelling for a horizontal threshold line.\n\nExample:\n  yline(-3, \"r\", \"-3 dB\")" },
    HelpEntry { name: "histogram", brief: "Histogram bar chart (alias for hist)",
        detail: "histogram(v) / histogram(v, n_bins)\n  Same builtin as hist(); both names are registered.\n\n  At statement position (bare `histogram(v)` line) nothing is echoed.\n  Assign to get the bins: `h = histogram(v)` returns a 2×n matrix\n  (row 1 = bin centers, row 2 = counts).\n\nExample:\n  histogram(randn(1, 1000), 30)" },
    HelpEntry { name: "plotdb",   brief: "Terminal dB frequency response plot",
        detail: "plotdb(Hz)  or  plotdb(Hz, \"title\")\n  Hz is the 2×n matrix returned by freqz()\n  x-axis: Hz, y-axis: dB magnitude" },
    HelpEntry { name: "savefig",  brief: "Save current figure to PNG, SVG, or interactive HTML",
        detail: "savefig(\"file.svg\")    — save current figure as SVG\nsavefig(\"file.png\")    — save current figure as PNG\nsavefig(\"file.html\")   — save as interactive Plotly HTML\n\n  Extension determines format: .svg, .png, or .html\n  .html exports all subplots with interactive zoom/pan/hover (Plotly CDN)\n  Build the figure first with plot/stem/bar/scatter/plotdb/imagesc/histogram." },
    HelpEntry { name: "frame",    brief: "Snapshot current figure into the animation frame buffer",
        detail: "frame()\n  Clones the current figure into the per-thread animation buffer, then\n  clears trace data on the active figure (series, heatmap, surface,\n  contours, quivers, streamlines) so the next loop iteration starts\n  with a clean canvas. Subplot layout, axis labels, titles, limits,\n  hold state, and grid setting are preserved.\n\n  Pair with saveanim() to flush. Calling figure() also clears the\n  buffer.\n\nExample:\n  figure()\n  for k = 1:60\n    Ez = step(k); imagesc(Ez, \"viridis\")\n    title(sprintf(\"frame %d\", k))   % set AFTER imagesc\n    frame()\n  end\n  saveanim(\"wave.html\", 30)" },
    HelpEntry { name: "saveanim", brief: "Flush the animation frame buffer to a Plotly HTML or animated GIF file",
        detail: "saveanim(\"file.html\")        — Plotly HTML at default 10 fps\nsaveanim(\"file.html\", fps)   — Plotly HTML at given frame rate\nsaveanim(\"file.gif\", fps)    — animated GIF, per-frame NeuQuant palette\n\n  .html / .htm: self-contained Plotly document with play/pause + slider.\n  .gif: portable GIF that embeds in markdown / PDFs / chat.\n  Buffer is drained on success.\n  Errors on empty buffer or unsupported extension. MP4 / SVG animation\n  not supported in this release." },
    HelpEntry { name: "imagesc",  brief: "Display matrix as a colour heatmap in the terminal",
        detail: "imagesc(M)\nimagesc(M, colormap)\n  colormap: \"viridis\" (default), \"jet\", \"hot\", \"gray\"\n  Press any key to close." },
    HelpEntry { name: "heatmap",  brief: "Heatmap with categorical axis labels",
        detail: "heatmap(M)\nheatmap(M, \"title\")\nheatmap(xlabels, ylabels, M)\nheatmap(xlabels, ylabels, M, \"title\")\nheatmap(xlabels, ylabels, M, \"title\", \"colormap\")\n\n  xlabels, ylabels: string arrays such as {\"Mon\", \"Tue\", \"Wed\"}.\n  colormap: \"viridis\" (default), \"jet\", \"hot\", \"gray\".\n  Row 0 is rendered at the top (image/data orientation).\n\nExample:\n  heatmap({\"A\",\"B\",\"C\"}, {\"X\",\"Y\"}, [1,2,3;4,5,6], \"demo\");" },
    HelpEntry { name: "image",    brief: "Raw pixel display (no normalisation, values 0–255)",
        detail: "image(M)              — grayscale (values 0..255)\nimage(M, \"colormap\")  — single channel mapped through colormap\nimage(R, G, B)        — true-colour RGB (each channel 0..255, real-valued)\n\n  Values are clamped to [0, 255]; no min/max normalisation (unlike imagesc).\n  RGB form requires three real matrices of identical shape.\n  Row 0 is rendered at the top." },
    HelpEntry { name: "surf",     brief: "3D surface plot of a Z matrix",
        detail: "surf(Z)              — plot Z with x=1..cols, y=1..rows\nsurf(X, Y, Z)        — X, Y may be vectors or meshgrid matrices\nsurf(X, Y, Z, cmap)  — with colormap \"viridis\"|\"jet\"|\"hot\"|\"gray\"\n\nTerminal:  renders as a heatmap of Z.\nViewer:    interactive 3D surface — left-drag rotates (yaw and pitch,\n           through the poles), Ctrl/Cmd+left-drag rolls, scroll zooms,\n           shift+scroll scales Z, right-drag pans, double-click toggles\n           fullscreen. The panel's Home button (or the Home / R keys)\n           restores the camera. F11 toggles fullscreen for the window.\nHTML:      Plotly 3D surface (draggable in browser).\nSVG/PNG:   static isometric wireframe.\n\nExample:\n  [X, Y] = meshgrid(linspace(-3, 3, 40), linspace(-3, 3, 40));\n  Z = sin(X.^2 + Y.^2); surf(X, Y, Z);" },
    HelpEntry { name: "contour",  brief: "Line contour plot of a 2-D scalar field",
        detail: "contour(Z)\ncontour(X, Y, Z)\ncontour(X, Y, Z, nlevels)\ncontour(X, Y, Z, levels)         — explicit level vector\ncontour(X, Y, Z, [..], \"k\")     — single line colour (k/r/g/b/c/m/y/w)\ncontour(X, Y, Z, \"title\")\n\n  X, Y may be 1-D vectors or meshgrid matrices.\n  Default is 10 auto-spaced round-number levels.\n  Honours hold on so contour can overlay imagesc heatmaps and other contour layers.\n\n  Terminal: not rendered — a deferred warning prints at end of run\n            unless savefig/saveanim consumed the figure.\n  HTML:     Plotly contour trace (exact).\n  SVG/PNG:  marching-squares line segments.\n\nExample:\n  [X, Y] = meshgrid(linspace(-2, 2, 41), linspace(-2, 2, 41));\n  Z = X .^ 2 + Y .^ 2;\n  contour(X, Y, Z);  savefig(\"contour.svg\");" },
    HelpEntry { name: "contourf", brief: "Filled contour plot of a 2-D scalar field",
        detail: "contourf(Z)\ncontourf(X, Y, Z)\ncontourf(X, Y, Z, nlevels)\ncontourf(X, Y, Z, levels)         — explicit level vector\ncontourf(X, Y, Z, \"title\")\n\n  Default is 10 auto-spaced round-number levels.\n  Colormap follows the heatmap convention (currently always viridis).\n  Honours hold on for overlay with imagesc / contour.\n\n  HTML:     Plotly contour trace with coloring='fill' (exact polygon fill).\n  SVG/PNG:  per-cell discrete-band approximation (exact polygon fill is\n            HTML-only in v1).\n  Terminal: not rendered.\n\nExample:\n  contourf(X, Y, Z, 12);  savefig(\"fill.html\");" },
    HelpEntry { name: "quiver",   brief: "Arrow plot of a 2-D vector field",
        detail: "quiver(X, Y, U, V)\nquiver(X, Y, U, V, scale)         — shaft-length multiplier (default 1)\nquiver(X, Y, U, V, \"normalized\")  — unit-length arrows (direction only)\nquiver(X, Y, U, V, \"title\")\nquiver(U, V)                      — X, Y default to 1..ncols / 1..nrows\n\n  X, Y may be 1-D vectors or meshgrid matrices. U and V are matrices of\n  the same shape; NaN entries are skipped. Arrows auto-scale to the 95th\n  percentile of the field magnitudes (a typical arrow spans one cell);\n  outliers clamp to one cell, so a single singular sample cannot blank\n  the plot. The optional `scale` multiplier is applied on top.\n  \"normalized\" draws every arrow at unit length (checked before the\n  title fallback — a title literally named \"normalized\" needs title()).\n  Decimate dense grids with stride indexing, e.g. U(1:3:end, 1:3:end).\n  Honours hold on for overlay with imagesc / contour.\n\n  Terminal: not rendered — a deferred warning prints at end of run\n            unless savefig/saveanim consumed the figure.\n  HTML:     scatter lines with arrowhead polylines.\n  SVG/PNG:  plotters line + polygon arrow per grid cell.\n\nExample:\n  [X, Y] = meshgrid(linspace(-2, 2, 16), linspace(-2, 2, 16));\n  U = -Y; V = X; quiver(X, Y, U, V);  savefig(\"vortex.svg\");" },
    HelpEntry { name: "streamplot", brief: "Streamline plot of a 2-D vector field",
        detail: "streamplot(X, Y, U, V)\nstreamplot(X, Y, U, V, density)    — seeds per grid cell (default 1)\nstreamplot(X, Y, U, V, \"title\")\nstreamplot(X, Y, U, V, seeds)      — explicit Nx2 seed matrix (x, y)\n\n  Integrates streamlines by RK4 forward and backward from each seed,\n  clipping at the domain boundary and terminating on NaN or near-zero\n  field magnitude. NaN entries in U or V end the trace locally.\n  Each streamline carries a midpoint arrowhead.\n  Honours hold on for overlay with imagesc / contour.\n\n  Terminal: not rendered — a deferred warning prints at end of run\n            unless savefig/saveanim consumed the figure.\n  HTML:     scatter lines with null-separated polylines.\n  SVG/PNG:  plotters path per streamline.\n\nExample:\n  [X, Y] = meshgrid(linspace(-2, 2, 40), linspace(-2, 2, 40));\n  U = -Y; V = X; streamplot(X, Y, U, V);  savefig(\"stream.html\");" },
    // Figure controls
    HelpEntry { name: "figure",   brief: "Create/switch figures (returns numeric handle)",
        detail: "fig = figure()              — new figure, returns handle (numeric ID)\nfig = figure(\"file.html\")   — new figure in HTML output mode\nfigure(N)                   — switch to figure N (creates if needed)\n\nMultiple figures can coexist. Each figure has its own plot data,\nlabels, and output mode (TUI, HTML, or viewer).\n\nAt statement position (bare `figure()` line) nothing is echoed;\nthe handle is only returned when assigned (`fig = figure()`).\n\nExamples:\n  fig1 = figure()\n  plot(sin(linspace(0,10,100)))\n  fig2 = figure(\"temp.html\")\n  plot(cos(linspace(0,10,100)))\n  figure(fig1)  % switch back to fig1" },
    HelpEntry { name: "hold",     brief: "Keep existing series when adding new ones",
        detail: "hold(\"on\")   — subsequent plot() calls overlay on the current subplot\nhold(\"off\")  — each plot() replaces the previous series (default)\nhold(1) / hold(0) also accepted" },
    HelpEntry { name: "grid",     brief: "Show or hide grid lines",
        detail: "grid(\"on\")   — enable grid lines (default)\ngrid(\"off\")  — disable grid lines\ngrid(1) / grid(0) also accepted" },
    HelpEntry { name: "viewer",   brief: "Connect/disconnect the external rustlab-viewer GUI",
        detail: "Route plots from the REPL or a script to a separate egui window\n(zoom, pan, crosshairs, point readout) instead of the terminal.\n\nIn the viewer window, each subplot navigates on its own:\n  scroll             — zoom both axes about the pointer\n  left-drag          — pan\n  Home button / key  — reset the view: back to the script's xlim/ylim\n                       if it set any, otherwise fit the data\n  double-click       — same reset as Home (2D plots only)\n3D surf panels: left-drag rotates through the poles, Ctrl/Cmd+left-drag\nrolls, scroll zooms, shift+scroll scales Z, right-drag pans, double-click\ntoggles fullscreen, and Home (or R) restores the default camera.\nF11 toggles fullscreen. Expand (or double-click a panel title) shows one\nsubplot alone; Fill window expands one figure when several are open;\nEsc returns to the grid and restores a filled figure window.\n\nBasic workflow:\n  1. In a second terminal:   rustlab-viewer\n  2. In the REPL:            viewer on\n  3. Plot as normal:         plot(sin(linspace(0,10,200)))\n                             — the figure opens in the viewer window\n  4. To return to the TUI:   viewer off\n\nForms:\n  viewer            — print current status (terminal / viewer / which session)\n  viewer on         — connect to the default viewer\n  viewer on <name>  — connect to a named session (e.g. `viewer on work`)\n  viewer off        — disconnect; subsequent plots render in the terminal\n\nNamed sessions let multiple viewers coexist:\n  Terminal A:  rustlab-viewer --name filters\n  Terminal B:  rustlab-viewer --name analysis\n  REPL A:      viewer on filters\n  REPL B:      viewer on analysis\n\nFrom a script you can skip the explicit `viewer on` by launching with\n  rustlab run --plot viewer my_script.rlab\n  rustlab run --plot viewer --viewer-name work my_script.rlab\n\nA line, scatter, or stem with more than 8192 samples is reduced to a\nmin/max envelope (about 4096 columns) before it is sent. Peaks stay at\ntheir original x. Zooming in shows that envelope. Bar charts are sent\nwhole. Before a large plot is reduced or sent, rustlab estimates the time and\nthe extra memory and prints one stderr line when that estimate is at\nleast about 1 s, or the extra memory is at least an eighth of\navailable memory (64 MiB when available memory cannot be read). The\nline says the figures are estimates. The first guess is a few\nnanoseconds per sample or per byte. Later warnings use a running\naverage of the scan, encode, and transfer actually measured. Transfer\nis per viewer connection and includes the reply, so a remote link's\nround trip counts on the next warning. Nothing is saved to disk. With\nthe initial rates a 1e8-point line estimates about 0.4 s and stays\nquiet. A line of about 2.5e8 samples prints:\n  viewer: warning: plotting 250000000 samples will take an estimated 1.0 s and an estimated 272 KiB extra memory; reducing each line to a min/max envelope of at most 8192 samples (4096 columns, about 144 KiB sent) before sending.\n\nThe 32 MiB frame cap is a hard limit, not a warning threshold. Over it,\na bar chart, heatmap, or surface is not sent, and that figure is drawn\nin the terminal; the viewer stays connected:\n  viewer: warning: bar series of 2000000 bars is about 34.3 MiB, over the 32 MiB viewer limit — not sending; drawing this figure in the terminal. The viewer stays connected.\nA live heatmap over the limit is not sent and is not drawn in the\nterminal. Under the cap those frames stay quiet unless the time or\nmemory estimate trips. Each plot warns once. Notebook renders do not\nprint these lines.\n\nCtrl+C during a long viewer plot aborts that send. rustlab prints\n`plot aborted` and returns to the prompt. A half-written frame drops\nthe socket; the next plot reconnects (local or remote). The aborted\nsend is not used to update the time estimate. Ctrl+C at the prompt\nstill prints `(interrupted)`. Ctrl+C while a script is running and\nnot inside a plot still stops the process.\n\nIf the viewer window is closed while connected, the next plot call\ndetects the lost socket, says the connection was lost, and uses the\nterminal until the next `viewer on`.\n\nRequires the `viewer` feature (built in by `make install`). See also\nthe `rustlab-viewer` binary's `--help` for `--socket` / `--name` flags.\n\nThe viewer does not have to be on the same machine: `help remote`." },
    HelpEntry { name: "remote",   brief: "Run rustlab on another machine, plots in the local viewer",
        detail: "rustlab remote <host>   (CLI subcommand; viewer-feature builds — `make install`)\n\nThe viewer is the server, so a remote compute box needs a *remote* SSH\nforward (`ssh -R`) of the viewer socket back to this machine. `rustlab remote`\nsets that up and drops you into a remote REPL that is already connected.\n\nExample:\n  local$  rustlab-viewer &\n  local$  rustlab remote user@gpu-box\n  viewer: forwarding /tmp/rustlab-viewer-501.sock → user@gpu-box:/tmp/rustlab-fwd-48213-1f3a9c.sock\n  >> A = randn(2000, 2000);      % computed on gpu-box\n  >> plot(svd(A))                % drawn in the viewer window on your desk\n  >> exit                        % ends the session; the remote socket is removed\n\nRun a script there instead of the REPL:\n  rustlab remote user@gpu-box --command \"rustlab run /data/sim.rlab --plot viewer\"\n\nOptions:\n  --print               print the ssh command instead of running it (contacts nothing)\n  --command CMD         what to run remotely (default: rustlab repl --viewer)\n  --remote-socket PATH  socket to create on the remote (default: fresh per session)\n  --ssh-opt OPT         extra ssh option, repeatable: --ssh-opt -p --ssh-opt 2222\n  --no-check            skip the \"is a local viewer listening?\" check\n\nEach session uses a fresh socket name and removes it on exit, so a crashed\nsession never blocks the next one. Named viewer sessions (`viewer on <name>`)\nignore RUSTLAB_VIEWER_SOCK and would bypass the forward — use plain `viewer on`\n(what `rustlab repl --viewer` does) on the remote. Needs ssh access and a\nviewer-feature rustlab on both ends.\n\nGuide: docs/remote-viewer.md      Launcher: examples/plot/remote_viewer.sh" },
    HelpEntry { name: "xlabel",   brief: "Set x-axis label",
        detail: "xlabel(\"text\")  — sets the x-axis label on the current subplot" },
    HelpEntry { name: "ylabel",   brief: "Set y-axis label",
        detail: "ylabel(\"text\")  — sets the y-axis label on the current subplot" },
    HelpEntry { name: "title",    brief: "Set subplot title",
        detail: "title(\"text\")  — sets the title of the current subplot\n\n  A newline starts another line. A title wider than the panel wraps, and the\n  text stays above that panel's axes. In a subplot grid each panel keeps its\n  own axis titles." },
    HelpEntry { name: "xlim",     brief: "Set x-axis limits",
        detail: "xlim([lo, hi])  — fixes the x-axis range on the current subplot" },
    HelpEntry { name: "ylim",     brief: "Set y-axis limits",
        detail: "ylim([lo, hi])  — fixes the y-axis range on the current subplot" },
    HelpEntry { name: "axis",     brief: "Aspect lock, limits, or y-axis orientation",
        detail: "axis(\"equal\")                       — lock visual aspect to 1:1 (one data unit on x = one data unit on y)\naxis(\"auto\")                        — release the aspect lock (default)\naxis([xmin, xmax, ymin, ymax])      — set both axis limits at once\naxis(\"xy\")                          — physics y for heatmaps on this panel: row 0 at the bottom\naxis(\"ij\")                          — image-pixel y for heatmaps on this panel: row 0 at the top (default)\n\n  axis(\"equal\") is honored across all four rendering backends.\n  axis(\"xy\")/axis(\"ij\") affects imagesc/image/heatmap panels only. The\n  default is ij (matches MATLAB / Octave imagesc). Use xy for physics /\n  meshgrid / GIS notebooks where y points up.\n\n  For a process-wide y-axis default, see set_default_axis(...)." },
    HelpEntry { name: "set_default_axis", brief: "Process-wide default y-axis orientation for heatmap panels",
        detail: "set_default_axis(\"xy\")  — every panel uses physics y (row 0 at bottom)\nset_default_axis(\"ij\")  — every panel uses image y (row 0 at top, default)\n\n  Best used once in a notebook preamble — e.g. an EM / heat-transfer\n  curriculum calls set_default_axis(\"xy\") at the top of every notebook so\n  imagesc renders with y pointing up by default. Per-panel axis(\"xy\")/\n  axis(\"ij\") still overrides this for individual plots.\n\n  A user-global default can also be set in ~/.rustlabrc as\n  `[plot] default_axis = \"xy\"` (see rustlabrc). An in-script call still\n  wins for the rest of the session.\n\n  Updates the per-thread default AND retro-applies to every panel in the\n  current figure, so the call is effective from a notebook preamble\n  without first creating a new subplot." },
    HelpEntry { name: "subplot",  brief: "Switch to a subplot panel",
        detail: "subplot(rows, cols, idx)  — divides the figure into rows×cols panels\n  idx is 1-based, counts left-to-right then top-to-bottom\n  Example: subplot(2, 1, 1)  — top panel of a 2-row layout" },
    HelpEntry { name: "legend",   brief: "Label series in the current subplot",
        detail: "legend(\"s1\", \"s2\", ...)  — assigns labels to series in the order they were added\n  Labels appear in the chart legend." },
    // I/O
    HelpEntry { name: "save", brief: "Save a variable to NPY, NPZ, CSV, or TOML",
        detail: "save(\"file.npy\", x)                          — single array, NumPy format\nsave(\"file.csv\", x)                          — single array, CSV text\nsave(\"file.toml\", s)                         — struct to TOML (settings/config)\nsave(\"file.npz\", \"a\", a, \"b\", b, ...)        — multiple named arrays\n\nNPY/NPZ files are compatible with numpy.load() in Python." },
    HelpEntry { name: "load", brief: "Load variables from NPY, NPZ, CSV, or TOML",
        detail: "load(\"file.npz\")              — loads ALL variables into the workspace (bare call only)\nload(\"file.npz\", \"varname\")   — returns one named array from the archive\nload(\"file.npy\")              — returns the array as a value\nload(\"file.csv\")              — returns scalar / vector / matrix\nload(\"file.toml\")             — returns a struct from a TOML file" },
    HelpEntry { name: "whos", brief: "List workspace variables or inspect an NPZ file",
        detail: "whos                          — list all workspace variables\nwhos(\"file.npz\")              — list arrays stored in an NPZ file\n  Shows name, type (real/complex), and size for each array." },
    HelpEntry { name: "readtable", brief: "Read a CSV file with a header into a table",
        detail: "T = readtable(\"log.csv\")\nT = readtable(\"log.csv\", \"Delimiter\", \",\", \"NumHeaderLines\", 0, ...\n                \"VariableNamingRule\", \"modify\")\n\n  First non-blank line after NumHeaderLines is the header. Columns that\n  parse entirely as numbers become numeric table variables (vectors);\n  otherwise text (string arrays). Empty / NaN / NA / null cells in a\n  numeric column are NaN. Quoted fields (RFC 4180) are supported; a\n  quoted newline inside a field is not (v1).\n\n  VariableNamingRule \"modify\" (default) sanitizes headers like MATLAB's\n  matlab.lang.makeValidName and uniquifies duplicates (a, a_1, …).\n  \"preserve\" keeps header text (use T(:, \"name\") for non-identifiers).\n\n  Returns a rustlab table (class \"table\"), the MATLAB-compatible type.\n  Closest MATLAB options supported: Delimiter, NumHeaderLines,\n  VariableNamingRule. Pair with writetable for a round trip." },
    HelpEntry { name: "writetable", brief: "Write a table to a CSV file with a header",
        detail: "writetable(T, \"out.csv\")\nwritetable(T, \"out.csv\", \"Delimiter\", \"\\t\")\n\n  Writes one header row (variable names) then data rows. Text fields that\n  contain the delimiter, quotes, or newlines are RFC 4180-quoted.\n  Numeric NaN is written as an empty cell (round-trips via readtable).\n  Only tables are accepted (not structs)." },
    HelpEntry { name: "udpport", brief: "Open a UDP socket for receiving packets",
        detail: "u = udpport(port)\nu = udpport(\"LocalPort\", port, \"Timeout\", 0.5)\nu = udpport(port, \"Address\", \"0.0.0.0\")   % all interfaces (explicit)\n\n  Default bind address is 127.0.0.1. Binding all interfaces requires an\n  explicit Address of 0.0.0.0 (or ::). Timeout is seconds (default 1);\n  0 waits forever. Optional ByteOrder: \"little-endian\" (default) or\n  \"big-endian\" for binary float packets.\n\n  MATLAB-compatible subset: udpport, read, readline, configureTerminator,\n  flush, clear u (or udpclose(u)). No serialport (see serialport proposal)." },
    HelpEntry { name: "read", brief: "Receive one UDP datagram as a numeric vector",
        detail: "data = read(u)                 — whitespace-separated text doubles\ndata = read(u, \"double\")       — same\ndata = read(u, \"binary\")       — packed IEEE-754 f64 (ByteOrder)\ndata = read(u, \"string\")       — whole datagram as a string\ndata = read(u, count)          — text form, truncated to count values\n\n  One datagram per call. On timeout, returns [] (or \"\" for string).\n  Text format: UTF-8, whitespace-separated reals (a+bi accepted).\n  Binary format: contiguous f64 values; trailing partial bytes ignored.\n  Only accepts a udpport handle (file read is not implemented)." },
    HelpEntry { name: "readline", brief: "Receive one UDP datagram as a text line",
        detail: "s = readline(u)\n\n  Returns the datagram as a string, truncated at the configured\n  terminator (see configureTerminator). Timeout → \"\".\n  Only accepts a udpport handle." },
    HelpEntry { name: "configureTerminator", brief: "Set the line terminator for UDP readline",
        detail: "configureTerminator(u, \"LF\")     — newline (default)\nconfigureTerminator(u, \"CR\")\nconfigureTerminator(u, \"CR/LF\")\nconfigureTerminator(u, \";\")       — custom string\n\n  Affects readline(u) only. Only accepts a udpport handle." },
    HelpEntry { name: "flush", brief: "Drain pending UDP input datagrams",
        detail: "flush(u)\nflush(u, \"input\")    — same (MATLAB form)\nflush(u, \"output\")   — no-op for UDP\n\n  Only accepts a udpport handle." },
    HelpEntry { name: "udpclose", brief: "Close a UDP socket handle",
        detail: "udpclose(u)\n\n  Releases the socket immediately. clear u also closes when the last\n  shared handle is dropped. Optional — Drop is enough for most scripts." },
    // Language
    HelpEntry { name: "i / j", brief: "Imaginary unit constant  (0 + 1i)",
        detail: "i and j are both pre-defined constants equal to sqrt(-1)\n  Example: z = 3 + j*4   or   z = 3 + i*4\n\n  Numeric literals also take an imaginary suffix: 2j, 1.5i, 3e8j.\n  z = 1 + 2j parses directly, and printed complex values (1+2j)\n  paste back as input. The suffix binds to the literal, so it\n  still works when a variable named i or j shadows the constant." },
    HelpEntry { name: "pi",   brief: "π  (3.14159…)",  detail: "pi  — pre-defined constant" },
    HelpEntry { name: "e",    brief: "Euler's number (2.71828…)", detail: "e  — pre-defined constant" },
    HelpEntry { name: "Inf",  brief: "IEEE positive infinity",    detail: "Inf  — pre-defined constant (f64::INFINITY)\n  Useful with norm(v, Inf) for the infinity-norm." },
    HelpEntry { name: "NaN",  brief: "IEEE Not-a-Number",         detail: "NaN  — pre-defined constant (f64::NAN)\n  NaN != NaN is true (IEEE semantics)." },
    HelpEntry { name: "underscores", brief: "Underscore digit separators in numeric literals",
        detail: "Underscores can be used as digit separators for readability (like Rust, Python, C++).\n  x = 1_000_000       → 1000000\n  fs = 48_000          → 48000\n  y = 3.141_592_653    → 3.141592653\n  z = 1_234.567_89     → 1234.56789\n  w = 1_000e3          → 1000000\n  Underscores are stripped during parsing and have no effect on the value." },
    HelpEntry { name: "range", brief: "Range syntax: start:stop  or  start:step:stop",
        detail: "1:5       → [1, 2, 3, 4, 5]\n0:0.5:2   → [0, 0.5, 1.0, 1.5, 2.0]\nUse v(end) for last element." },
    HelpEntry { name: "index", brief: "1-based indexing: v(i)  or  v(1:3)",
        detail: "v(1)      — first element\nv(end)    — last element\nv(2:4)    — elements 2 through 4" },
    HelpEntry { name: "str_index", brief: "String indexing: s(i), s(1:5), s(:)",
        detail: "s = 'hello world'\ns(1)    → 'h'         single character (as string)\ns(1:5)  → 'hello'     substring via range\ns(:)    → 'hello world'  full copy\ns(end)  → 'd'         last character\n  1-based, consistent with vector indexing." },
    HelpEntry { name: "clear", brief: "Remove all variables and functions from the session",
        detail: "clear  — deletes every user-defined variable and function; built-in constants (j, pi, e) are kept\n  Works in both REPL and scripts. No parentheses needed." },
    HelpEntry { name: "clf", brief: "Clear current figure",
        detail: "clf  — reset the figure state (clear all subplot series, titles, labels)\n  Works in both REPL and scripts. No parentheses needed." },
    HelpEntry { name: "close", brief: "Dismiss figures (current, by ID, or all)",
        detail: "close            — dismiss the current figure\nclose all        — dismiss every open figure\nclose(N)         — dismiss figure with handle N (returned by `figure()`)\nclose(\"all\")     — same as `close all` (function-call form)\n\nWith the external rustlab-viewer connected, `close` also closes the\ncorresponding viewer window; `close all` clears every viewer window in\nthe session in one Reset message. The viewer connection itself stays\nopen — subsequent plots route to fresh viewer figures.\n\nClosing the active figure switches to the most-recently-used remaining\nfigure; closing the last one resets to a fresh anonymous figure routed\nto the terminal.\n\nNote: `figure_close(fig)` is a different builtin that releases an\nanimation `LiveFigure` handle (see `figure_live`). Use `close` for the\nregular figures returned by `figure()`." },
    HelpEntry { name: "compound_assign", brief: "Compound assignment operators (+=, -=, *=, /=)",
        detail: "x += expr   — equivalent to x = x + expr\nx -= expr   — equivalent to x = x - expr\nx *= expr   — equivalent to x = x * expr\nx /= expr   — equivalent to x = x / expr\n\n  s = 0\n  for i = 1:10\n    s += i\n  end" },
    // Structs
    HelpEntry { name: "struct", brief: "Create a struct from field-value pairs",
        detail: "struct(\"x\", 1, \"y\", 2)  — creates a struct with fields x=1, y=2\n  Access: s.x\n  Assign: s.z = 3  (auto-creates struct if s is undefined)" },
    HelpEntry { name: "isstruct", brief: "Test if a value is a struct",
        detail: "isstruct(x)  — returns true if x is a struct, false otherwise" },
    HelpEntry { name: "fieldnames", brief: "List field names of a struct",
        detail: "fieldnames(s)  — prints all field names of struct s" },
    HelpEntry { name: "isfield", brief: "Test if a struct has a given field",
        detail: "isfield(s, \"x\")  — returns true if struct s has field 'x'" },
    HelpEntry { name: "rmfield", brief: "Remove a field from a struct (returns new struct)",
        detail: "s2 = rmfield(s, \"x\")  — returns a copy of s with field 'x' removed" },
    HelpEntry { name: "table", brief: "Build a table from named columns",
        detail: "T = table(a, b)\n  T = table(a, b, 'VariableNames', {\"x\", \"y\"})\n\n  Columns share one row count. A bare variable names its column; an\n  expression is Var1, Var2, ... A matrix becomes one column per matrix\n  column (A1, A2, ...). A vector stays one column. A string array is one\n  text column. A scalar true/false is a one-row logical column. A longer\n  logical array stays logical: one column for a vector, or one logical\n  column per column of a wider logical matrix. A numeric 0/1 vector\n  stays numeric.\n\n  T.x reads a column. T.x = v replaces or appends one (length must match).\n  T(rows, vars) is a sub-table. T{rows, vars} returns one variable's cells.\n  T.Properties.VariableNames lists the names. height, width, size, head, tail.\n\n  File I/O: readtable / writetable (CSV with header). Not included: row names,\n  renaming through Properties, T(rows, vars) = assignment, multi-column T{...},\n  joins, sortrows, timetables, categoricals." },
    HelpEntry { name: "height", brief: "Number of rows",
        detail: "height(T)  — rows of a table. Also size(A, 1) for a matrix or vector." },
    HelpEntry { name: "width", brief: "Number of columns",
        detail: "width(T)  — variables in a table. Also size(A, 2) for a matrix.\n  A vector's size is 1×length, so width(v) is length(v)." },
    HelpEntry { name: "head", brief: "First rows of a table",
        detail: "head(T)     — first 8 rows (or the whole table if it is shorter)\n  head(T, n)  — first n rows, as a table" },
    HelpEntry { name: "tail", brief: "Last rows of a table",
        detail: "tail(T)     — last 8 rows (or the whole table if it is shorter)\n  tail(T, n)  — last n rows, as a table" },
    // Output
    HelpEntry { name: "disp", brief: "Display a value (always prints newline)",
        detail: "disp(x)  — prints x followed by a newline\n  Equivalent to print(x) but guaranteed to end with \\n.\n  disp(-0) is 0, as in MATLAB; the stored value keeps its sign.\n  Integers print with their class and every digit (not rounded\n  through double). uint64 max is 18446744073709551615  (uint64)." },
    HelpEntry { name: "input", brief: "Read one line from stdin",
        detail: "input(prompt)        — one pure expression (literals, variables, math)\n  input(prompt, \"s\")  — the line as a string; never executed\n  input()             — same, with an empty prompt\n\n  A blank line is \"\". End of stdin is a clean exit (exit 0).\n  Assignments, function definitions, and file or system calls are\n  rejected in expression mode. Untrusted text (a pipe, a file, a\n  model reply) belongs in the \"s\" form or in fgetl(stdin).\n\n  Not available in a notebook, in notebook watch, or inside parmap.\n  The line is not added to REPL history.\n\nExample:\n  name = input(\"name: \", \"s\")\n  k = input(\"k = \")     % user types  2*pi" },
    HelpEntry { name: "fgetl", brief: "Read one line from stdin, or -1 at EOF",
        detail: "line = fgetl(stdin)\n\n  Returns the line without the newline, or the scalar -1 at end of\n  stdin. The characters are never executed. fgetl(\"stdin\") is a type\n  error — pass the stdin handle. There is no fopen.\n\n  Not available in a notebook, in notebook watch, or inside parmap.\n  The line is not added to REPL history.\n\nExample:\n  line = fgetl(stdin)\n  while ischar(line)\n    disp(line)\n    line = fgetl(stdin)\n  end" },
    HelpEntry { name: "keyboard", brief: "Pause in a nested prompt on a terminal",
        detail: "keyboard\n\n  On a terminal, stops at K>> and runs what you type in the current\n  workspace. return or dbcont resumes. dbquit aborts the script\n  (rustlab run exits 1; the REPL exits 1). exit and quit at K>> stay\n  in the session — type return. A nested keyboard prompt is K2>>.\n\n  When stdin is not a terminal, keyboard, dbcont, and dbquit error\n  immediately, so a pipe cannot enter the debugger. The same error\n  is raised in a notebook and inside parmap.\n\n  Lines typed at K>> are stored in REPL history. input and fgetl\n  lines are not." },
    HelpEntry { name: "dbcont", brief: "Resume from a keyboard prompt",
        detail: "dbcont\n\n  Typed alone at K>> , resumes the paused script (same as return).\n  As a call, or when no keyboard session is active, it is an error.\n  Errors immediately when stdin is not a terminal." },
    HelpEntry { name: "dbquit", brief: "Abort a keyboard session",
        detail: "dbquit\n\n  Typed alone at K>> , ends the script. rustlab run exits 1 and\n  the REPL exits 1. Errors immediately when stdin is not a terminal." },
    HelpEntry { name: "ischar", brief: "True when the value is a string",
        detail: "ischar(x)  — true for a string, false otherwise\n  ischar(\"hi\")  → true\n  ischar(-1)    → false\n\n  fgetl returns a string for a line and the scalar -1 at end of\n  stdin, so ischar(line) is the loop test." },
    HelpEntry { name: "str2double", brief: "Parse a real number from a string",
        detail: "str2double(s)  — parse a real from string / string array\n  Leading/trailing spaces ignored. NaN / Inf / -Inf accepted.\n  Empty, invalid, embedded whitespace, or complex forms (\"1+2i\")\n  return NaN. Real-only in v1.\n  str2double(\"3.5\")       → 3.5\n  str2double(\"  -2.5e3 \") → -2500\n  str2double({\"3\",\"x\"})   → [3, NaN]" },
    HelpEntry { name: "strsplit", brief: "Split a string into a string array",
        detail: "strsplit(s)  — split on Unicode whitespace (empty pieces dropped)\nstrsplit(s, delim)  — split on delimiter string or string array\n  Consecutive delimiters keep empty fields; trailing delim → trailing \"\".\n  Multi-char delims match longest-first. Subject is a scalar string.\n  strsplit(\"  a  b  c \")          → {\"a\",\"b\",\"c\"}\n  strsplit(\"a,,b,\", \",\")          → {\"a\",\"\",\"b\",\"\"}\n  strsplit(\"a::b:c\", {\"::\",\":\"}) → {\"a\",\"b\",\"c\"}" },
    HelpEntry { name: "strtrim", brief: "Strip leading/trailing whitespace",
        detail: "strtrim(s)  — Unicode trim; element-wise on string arrays\n  strtrim(\"  hi  \")       → \"hi\"\n  strtrim({\" a \", \"b  \"}) → {\"a\",\"b\"}" },
    HelpEntry { name: "lower", brief: "Lowercase a string",
        detail: "lower(s)  — Unicode lowercase; element-wise on string arrays\n  lower(\"AbC\") → \"abc\"" },
    HelpEntry { name: "upper", brief: "Uppercase a string",
        detail: "upper(s)  — Unicode uppercase; element-wise on string arrays\n  upper(\"AbC\") → \"ABC\"" },
    HelpEntry { name: "contains", brief: "True when pattern is a substring",
        detail: "contains(s, pattern)  — substring test → bool / logical row\ncontains(s, pattern, \"IgnoreCase\", true|false)\n  Scalar or string-array subject; pattern scalar or same-length array.\n  contains(\"hello\", \"ell\") → true\n  contains(\"Hello\", \"hello\", \"IgnoreCase\", true) → true" },
    HelpEntry { name: "startsWith", brief: "True when the string starts with a prefix",
        detail: "startsWith(s, prefix)  — prefix test → bool / logical row\nstartsWith(s, prefix, \"IgnoreCase\", true|false)\n  Same shape rules as contains.\n  startsWith(\"hello\", \"he\") → true" },
    HelpEntry { name: "endsWith", brief: "True when the string ends with a suffix",
        detail: "endsWith(s, suffix)  — suffix test → bool / logical row\nendsWith(s, suffix, \"IgnoreCase\", true|false)\n  Same shape rules as contains.\n  endsWith(\"file.rlab\", \".rlab\") → true" },
    HelpEntry { name: "strfind", brief: "1-based start indices of substring matches",
        detail: "strfind(s, pattern)  — real row of every overlapping match\n  Empty pattern or no match → []. Scalar strings only in v1.\n  strfind(\"abcabc\", \"bc\") → [2, 5]\n  strfind(\"aaaa\", \"aa\")   → [1, 2, 3]" },
    HelpEntry { name: "stdin", brief: "Standard-input handle for fgetl",
        detail: "stdin\n\n  The handle fgetl reads. clear restores it. It is not a file id\n  and not a numeric constant. fgetl(stdin) reads one line." },
    HelpEntry { name: "fprintf", brief: "Formatted print (C-style)",
        detail: "fprintf(fmt, arg1, arg2, ...)\n  Specifiers: %d %i %u %o %x %X %f %e %E %g %G %c %s %%\n  Flags:      - + <space> 0 # , (comma inserts thousands separators)\n  * width and .* precision consume the next argument.\n  Precision:  %s max chars, %d min digits, %g significant digits.\n  Escapes:    \\n \\t \\r \\b \\f \\\\\n  Non-finite: Inf, -Inf, NaN.\n  Negative zero keeps its sign in %g %f %e (\"-0\", as in C and MATLAB);\n  %d %i %u print 0. Use x + 0 to clear the sign.\n  One scalar or string per specifier (no array recycling).\n  Comma flag: fprintf(\"%,d\\n\", 1234567)  →  1,234,567\n              fprintf(\"%,.2f\\n\", 1234567.89)  →  1,234,567.89\n  Example: fprintf(\"x = %.3f\\n\", 3.14159)" },
    HelpEntry { name: "sprintf", brief: "Formatted string (C-style, returns string)",
        detail: "sprintf(fmt, arg1, arg2, ...)\n  Same format specifiers, flags, and escapes as fprintf, but returns the string.\n  sprintf(\"%g\", -0) is \"-0\" (C and MATLAB); sprintf(\"%g\", -0 + 0) is \"0\".\n  s = sprintf(\"%,.2f\", 1234567.89)  →  \"1,234,567.89\"\n  s = sprintf(\"%+.2f\", 1.5)  →  \"+1.50\"" },
    HelpEntry { name: "commas", brief: "Format number with thousands separators",
        detail: "commas(x)  — format number with comma separators, returns string\n  commas(1234567)       →  \"1,234,567\"\n  commas(1234567.89)    →  \"1,234,567.89\"\n  commas(1234567.89, 2) →  \"1,234,567.89\"  (with precision)\n  commas(1234567, 0)    →  \"1,234,567\"" },
    // Formatting
    HelpEntry { name: "format", brief: "Set display format (short, long, shortE/G, hex, commas)",
        detail: "format short     — default fixed display\n  format long      — 15 digits after the decimal\n  format shortE    — scientific, 4 decimals (3.1416e+00)\n  format longE     — scientific, 15 decimals\n  format shortG    — fixed or scientific, 5 sig digits\n  format longG     — fixed or scientific, 15 sig digits\n  format scientific — rustlab alias for shortE\n  format short e / long g — spaced MATLAB forms\n  format hex       — IEEE-754 hex encoding of float bits\n  format commas    — thousands separators\n  format default   — alias for short\n  format           — reset to short (MATLAB)\n  format('shortE') — function form\n\n  Affects auto-print, disp, and print. sprintf/fprintf are unchanged.\n  The session starts in short, or in whatever [display] format is set\n  in ~/.rustlabrc / $XDG_CONFIG_HOME/rustlab/config.toml (see rustlabrc).\n  Example:\n    format shortE\n    x = pi\n    x = 3.1416e+00" },
    // Aggregates
    HelpEntry { name: "all", brief: "True if all elements are nonzero",
        detail: "all(v)  — true if every element of v is nonzero\n  Works on scalars, bools, vectors, and 1×N or N×1 matrices.\n  all(M) of a wider matrix or logical array is a 1×cols logical row\n  (one result per column)." },
    HelpEntry { name: "any", brief: "True if any element is nonzero",
        detail: "any(v)  — true if at least one element of v is nonzero\n  Works on scalars, bools, vectors, and 1×N or N×1 matrices.\n  any(M) of a wider matrix or logical array is a 1×cols logical row\n  (one result per column). any([0, 1; 0, 0]) → logical [0 1]." },
    // Matrix analysis
    HelpEntry { name: "rank", brief: "Matrix rank (SVD threshold)",
        detail: "rank(M)  — number of singular values above max(m, n) * eps * σ_max\n  Same SVD as svd() and pinv(). A nonzero finite vector or scalar has rank 1;\n  only an exact zero has rank 0. Non-finite entries are an error." },
    HelpEntry { name: "roots", brief: "Roots of a polynomial",
        detail: "roots(p)  — roots of polynomial with coefficients p (descending power)\n  roots([1, -3, 2])  →  [2, 1]  (roots of x²-3x+2)\n  roots([1, 2, 10])  →  [-1+3j, -1-3j]" },
    HelpEntry { name: "poly", brief: "Polynomial from roots or characteristic polynomial",
        detail: "p = poly(r)  — monic coefficients (highest power first) of the polynomial\n               with roots r\np = poly(A)  — characteristic polynomial det(λI − A) of square matrix A\n  Empty input returns 1. Real roots or conjugate-closed sets yield a real\n  coefficient vector. Inverse of roots (up to ordering / roundoff).\n\nExample:\n  poly([2; 1])            % [1, -3, 2]  →  (x-2)(x-1)\n  poly([1+1j; 1-1j])      % [1, -2, 2]  (real coeffs)\n  poly([1, 2; 3, 4])      % [1, -5, -2]" },
    HelpEntry { name: "polyfit", brief: "Least-squares polynomial coefficients",
        detail: "p = polyfit(x, y, n)\n[p, S] = polyfit(x, y, n)\n[p, S, mu] = polyfit(x, y, n)\n  Coefficients of a degree-n polynomial, descending powers, fit by QR\n  least squares. One output is the unscaled fit.\n  S.R is the triangular factor, S.df = length(x) - (n+1), S.normr is\n  the residual norm. mu = [mean(x), std(x)] centers x and changes p.\n  polyval(p, x, S, mu) evaluates that centered fit.\n  A matrix y is one fit per column. A rank-deficient Vandermonde warns.\n\nExample:\n  p = polyfit(0:4, 4*(0:4).^2 + 3*(0:4) + 2, 2)   % [4, 3, 2]" },
    HelpEntry { name: "polyval", brief: "Evaluate a polynomial",
        detail: "y = polyval(p, x)\ny = polyval(p, x, S, mu)\n  Horner's method. p is descending-power coefficients. The result has\n  the same shape as x. With mu, x is scaled as (x - mu(1)) / mu(2).\n  S is the struct from polyfit and is not used for the value.\n\nExample:\n  polyval([1, -3, 2], 4)     % 6\n  polyval([1, -3, 2], [1, 2])  % [0, 0]" },
    HelpEntry { name: "interp1", brief: "1-D interpolation",
        detail: "yi = interp1(x, y, xi)\nyi = interp1(x, y, xi, method)\nyi = interp1(x, y, xi, method, \"extrap\")\nyi = interp1(x, y, xi, method, fill)\n  method — \"linear\" (default), \"nearest\", \"previous\", \"next\",\n           \"spline\", \"pchip\", \"makima\"\n  x is strictly monotonic. A query outside [min(x), max(x)] is NaN\n  unless \"extrap\" extends the end interval or fill is that value.\n  Inf is outside that interval. A NaN query stays NaN (the fill does\n  not replace it).\n  nearest / previous / next clamp to the end sample when extrapolating.\n  \"nearest\" breaks a midpoint tie toward the larger x.\n  \"spline\" is the not-a-knot cubic.\n  \"pchip\" is Fritsch-Carlson. \"makima\" is modified Akima.\n  A matrix y is interpolated down each column. Complex y is split into\n  real and imaginary parts.\n\nExample:\n  interp1([0, 1, 2], [0, 1, 0], 0.5)              % 0.5\n  interp1([0, 1, 2], [0, 1, 0], 3, \"linear\", \"extrap\")  % -1\n  interp1([0, 1, 2], [0, 1, 0], -1, \"linear\", 0)  % 0" },
    // Control Systems
    HelpEntry { name: "tf", brief: "Create a transfer function",
        detail: "tf(\"s\")              — Laplace variable s\ntf(num, den)         — TF from numerator/denominator coefficient vectors (descending power)\ntf(sys)              — convert state-space (from ss(...)) to TF (SISO; Faddeev–LeVerrier)\ntf(A, B, C, D)       — convert raw matrices to TF (SISO; sugar for tf(ss(A,B,C,D)))\n\nExample:\n  s = tf(\"s\")\n  G = 10 / (s^2 + 2*s + 10)\n  G = tf([10], [1, 2, 10])      % equivalent\n  G = tf([0,1; -4,-0.5], [0;1], [1,0], 0)   % from physics-derived (A,B,C,D)" },
    HelpEntry { name: "tfdata", brief: "Extract numerator and denominator from a TF",
        detail: "[num, den] = tfdata(G)  — numerator and denominator coefficient vectors\n  Coefficients are in descending-power order (index 0 = highest power).\n\nExample:\n  G = tf([1,2], [1,3,5])\n  [n, d] = tfdata(G)   % n = [1,2], d = [1,3,5]" },
    HelpEntry { name: "pole", brief: "Poles of a transfer function",
        detail: "pole(G)  — complex vector of closed-loop poles (roots of denominator)\n\nExample:\n  G = tf([10], [1, 2, 10])\n  p = pole(G)  % ≈ [-1+3j, -1-3j]" },
    HelpEntry { name: "zero", brief: "Zeros of a transfer function",
        detail: "zero(G)  — complex vector of transmission zeros (roots of numerator)\n\nExample:\n  G = tf([1, 1], [1, 2, 10])\n  z = zero(G)  % ≈ -1" },
    HelpEntry { name: "ss", brief: "Construct or convert to state-space",
        detail: "ss(G)            — convert transfer function to observable canonical form\nss(A, B, C, D)   — build state-space directly from matrices (SISO or MIMO shapes)\n\nValidation: A is n×n; B is n×m; C is p×n; D is p×m (scalar 0 broadcast to p×m).\nAccess fields: sys.A, sys.B, sys.C, sys.D\n\nExample:\n  G   = tf([10], [1, 2, 10])\n  sys = ss(G)\n  sys = ss([0,1; -4,-0.5], [0;1], [1,0], 0)" },
    HelpEntry { name: "c2d", brief: "Continuous-to-discrete conversion",
        detail: "sysd = c2d(sys, Ts)\nsysd = c2d(sys, Ts, method)\n[Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts [, method])\n[numd, dend] = c2d(num, den, Ts [, method])\n\n  Ts     — positive sample time (seconds). Always required: tf/ss do not store Ts.\n  method — \"zoh\" (default), \"foh\", \"tustin\" [, w], \"prewarp\", w, or \"matched\" (SISO).\n  w      — optional prewarp frequency in rad/s for tustin/prewarp.\n\nZOH uses the augmented-matrix expm. FOH is the Franklin/Octave triangle hold.\nTustin is the bilinear transform (Cd/Dd also change). Matched maps poles/zeros\nwith z = exp(s·Ts), pads excess poles with z = −1, and matches DC gain.\n\nExample:\n  sys = ss(-2, 2, 1, 0)\n  sysd = c2d(sys, 0.1)\n  [Ad, Bd, Cd, Dd] = c2d(-1, 1, 1, 0, 0.05, \"tustin\")" },
    HelpEntry { name: "d2c", brief: "Discrete-to-continuous conversion",
        detail: "sysc = d2c(sys, Ts)\nsysc = d2c(sys, Ts, method)\n[A, B, C, D] = d2c(Ad, Bd, Cd, Dd, Ts [, method])\n[num, den] = d2c(numd, dend, Ts [, method])\n\n  Ts     — positive sample time (always required; tf/ss do not store Ts).\n  method — \"zoh\" (default) or \"tustin\" [, w] / \"prewarp\", w.\n\nZOH inverts via the matrix logarithm of the augmented discrete matrix and\nerrors clearly when Ad has a zero or negative-real eigenvalue (try tustin).\n\nExample:\n  [Ad, Bd, Cd, Dd] = c2d(A, B, C, D, Ts)\n  [Ar, Br, Cr, Dr] = d2c(Ad, Bd, Cd, Dd, Ts)   % round trip" },
    HelpEntry { name: "ctrb", brief: "Controllability matrix",
        detail: "ctrb(A, B)  — [B, AB, A²B, …]  (n × n·p matrix)\n\nFull column rank ↔ system is controllable.\n\nExample:\n  sys = ss(G)\n  Wc  = ctrb(sys.A, sys.B)\n  rank(Wc)   % should equal n for controllable system" },
    HelpEntry { name: "obsv", brief: "Observability matrix",
        detail: "obsv(A, C)  — [C; CA; CA²; …]  (n·q × n matrix)\n\nFull row rank ↔ system is observable.\n\nExample:\n  sys = ss(G)\n  Wo  = obsv(sys.A, sys.C)\n  rank(Wo)" },
    HelpEntry { name: "bode", brief: "Bode magnitude and phase plot",
        detail: "bode(G)         — plot magnitude (dB) and phase (deg) vs log10(ω)\nbode(G, w)      — use supplied frequency vector w (rad/s)\n[mag, ph, w] = bode(G)  — return data without plotting\n\nExample:\n  G = tf([10], [1, 2, 10])\n  bode(G)\n  [m, p, w] = bode(G)" },
    HelpEntry { name: "nyquist", brief: "Nyquist plot of L(jω) in the complex plane",
        detail: "nyquist(G)                — plot L(jω) vs L(-jω) (closed contour)\nnyquist(G, w)             — supply the frequency grid (rad/s)\nnyquist(G, \"pos-only\")    — omit the negative-frequency mirror\n[re, im, w] = nyquist(G)  — return positive-frequency locus\n\nThe -1 marker, equal aspect, and densification near s = -1 are all\nautomatic. Use it for stability margins (encirclements, sensitivity\npeak 1/|1+L|), Kalman frequency-domain inequality verification, and\nloop shaping. Accepts tf or ss inputs.\n\nExample:\n  L = tf([1], [1, 0.3, 1])\n  nyquist(L)\n  [re, im, w] = nyquist(L)" },
    HelpEntry { name: "step", brief: "Step response plot",
        detail: "step(G)              — plot unit step response\n[y, t] = step(G)     — return output and time vectors\n[y, t] = step(G, tf) — specify final time\n\nExample:\n  G = tf([10], [1, 2, 10])\n  step(G)\n  [y, t] = step(G, 5)" },
    HelpEntry { name: "margin", brief: "Gain and phase margins",
        detail: "[Gm, Pm, Wcg, Wcp] = margin(G)\n  Gm  — gain margin (linear ratio)\n  Pm  — phase margin (degrees)\n  Wcg — gain crossover frequency (rad/s)\n  Wcp — phase crossover frequency (rad/s)\n\nExample:\n  G = tf([10], [1, 2, 10])\n  [Gm, Pm, Wcg, Wcp] = margin(G)" },
    HelpEntry { name: "lqr", brief: "Continuous Linear-Quadratic Regulator design",
        detail: "[K, S, P] = lqr(A, B, Q, R)\n[K, S, P] = lqr(A, B, Q, R, N)\n[K, S, P] = lqr(sys, Q, R[, N])\n  A,B / sys — plant (matrices or ss())\n  Q   — state weight (n×n, PSD)\n  R   — input weight (m×m, positive definite)\n  N   — optional cross term (n×m)\n  K   — gain with u = -K*x\n  S   — CARE solution\n  P   — eig(A - B*K)\n\nExample:\n  [K, S, P] = lqr([0,1;0,0], [0;1], eye(2), 1)" },
    HelpEntry { name: "dlqr", brief: "Discrete Linear-Quadratic Regulator design",
        detail: "[K, S, P] = dlqr(A, B, Q, R)\n[K, S, P] = dlqr(A, B, Q, R, N)\n  A,B — discrete plant matrices\n  Q,R — state / input weights (R positive definite)\n  N   — optional cross term\n  K   — gain with u = -K*x\n  S   — DARE solution\n  P   — eig(A - B*K)\n\nExample:\n  Ts = 0.1; A = [1,Ts;0,1]; B = [0.5*Ts^2; Ts];\n  [K, S, P] = dlqr(A, B, eye(2), 1)" },
    HelpEntry { name: "lqe", brief: "Continuous linear-quadratic estimator (Kalman gain)",
        detail: "[L, P, E] = lqe(A, G, C, Q, R)\n[L, P, E] = lqe(A, G, C, Q, R, N)\n  A,G,C — plant / process-noise / output matrices\n  Q     — E[w w'] (nw×nw)\n  R     — E[v v'] (ny×ny, positive definite)\n  N     — optional E[w v'] (nw×ny)\n  L     — gain for ẋ̂ = A x̂ + L (y − C x̂)\n  P     — CARE solution (error covariance)\n  E     — eig(A − L C)\n\nDual of lqr: L = lqr(A', C', G*Q*G', R[, G*N])'.\n\nExample:\n  [L, P, E] = lqe([0,1;1,0], [1;1], [1,0], 1, 1)" },
    HelpEntry { name: "kalman", brief: "Steady-state Kalman filter design from an ss plant",
        detail: "[kest, L, P] = kalman(sys, Qn, Rn)\n[kest, L, P] = kalman(sys, Qn, Rn, Nn)\n  sys — ss(A, [B G], C, [D H]); last size(Qn,1) inputs are noise\n  Qn  — E[w w'], Rn — E[v v'], Nn — optional E[w v']\n  kest — estimator ss with inputs [u; y], outputs [ŷ; x̂]\n  L,P  — Kalman gain and steady-state error covariance\n\nContinuous-time only (ss has no Ts). Noise feedthrough H must be 0.\n\nExample:\n  sys = ss(A, [B, G], C, zeros(1, 2));\n  [kest, L, P] = kalman(sys, 1, 0.1)" },
    HelpEntry { name: "kf_predict", brief: "Linear Kalman filter predict step",
        detail: "[x, P] = kf_predict(x, P, A, Q)\n[x, P] = kf_predict(x, P, A, B, u, Q)\n  x⁻ = A x + B u\n  P⁻ = A P A' + Q\n\nExample:\n  [x, P] = kf_predict(x, P, A, Q)" },
    HelpEntry { name: "kf_update", brief: "Linear Kalman filter measurement update",
        detail: "[x, P, K] = kf_update(x, P, y, C, R)\n[x, P, K] = kf_update(x, P, y, C, R, \"joseph\")\n  K  = P C' (C P C' + R)⁻¹\n  x⁺ = x + K (y − C x)\n  P⁺ = (I − K C) P   (or Joseph form)\n\nExample:\n  [x, P, K] = kf_update(x, P, y, C, R)" },
    HelpEntry { name: "ekf_predict", brief: "Extended Kalman filter predict (function handle)",
        detail: "[x, P] = ekf_predict(x, P, f, F, Q)\n[x, P] = ekf_predict(x, P, f, F, u, Q)\n  f — @(x) or @(x,u) process model\n  F — analytic Jacobian, or [] for central differences\n  x⁻ = f(x[, u]);  P⁻ = F P F' + Q\n\nLighter than MATLAB trackingEKF objects — one step, no gating.\n\nExample:\n  [x, P] = ekf_predict(x, P, @(x) x + dt*sin(x), [], Q)" },
    HelpEntry { name: "ekf_update", brief: "Extended Kalman filter update (function handle)",
        detail: "[x, P, K] = ekf_update(x, P, y, h, H, R)\n  h — @(x) measurement model\n  H — analytic Jacobian, or [] for central differences\n\nExample:\n  [x, P, K] = ekf_update(x, P, y, @(x) x^3, [], R)" },
    HelpEntry { name: "madgwick", brief: "Madgwick AHRS / IMU orientation filter step",
        detail: "q = madgwick(q, gyro, accel, beta, dt)\nq = madgwick(q, gyro, accel, mag, beta, dt)\n  q     — [w;x;y;z] unit quaternion\n  gyro  — rad/s (3×1)\n  accel — body acceleration / gravity direction\n  mag   — optional magnetometer (MARG)\n  beta  — gradient gain (≥ 0)\n  dt    — sample period (s)\n\nDiffers from MATLAB imufilter/ahrsfilter (error-state KF with bias\nstates): this is the published Madgwick step algorithm.\n\nExample:\n  q = madgwick([1;0;0;0], gyro, accel, 0.1, 0.01)" },
    HelpEntry { name: "mahony", brief: "Mahony AHRS / IMU orientation filter step",
        detail: "q = mahony(q, gyro, accel, kp, ki, dt)\n[q, eInt] = mahony(q, gyro, accel, kp, ki, dt, eInt)\n[q, eInt] = mahony(q, gyro, accel, mag, kp, ki, dt, eInt)\n  kp, ki — proportional / integral gains\n  eInt   — carried integral feedback (3×1), default 0\n\nGyro in rad/s. See madgwick for MATLAB imufilter/ahrsfilter contrast.\n\nExample:\n  [q, eInt] = mahony(q, gyro, accel, 2, 0.01, 0.01, eInt)" },
    HelpEntry { name: "rlocus", brief: "Root locus plot",
        detail: "rlocus(G)  — plot closed-loop pole trajectories as loop gain K sweeps 0 → ∞\n\nEach coloured path shows where one pole moves as K increases.\nOpen-loop poles are the starting points (K=0).\n\nExample:\n  s = tf(\"s\")\n  G = 1 / (s * (s + 1))\n  rlocus(G)" },
    // S-parameters (RF Toolbox — Phase 1)
    HelpEntry { name: "sparameters", brief: "RF N-port S-parameter network from a Touchstone file or raw arrays",
        detail: "sparameters(\"amp.s2p\")              — read Touchstone v1.1 file (.s1p .. .s4p)\nsparameters(S, freqs)                — build from a Tensor3 + frequency vector (Z0 = 50 Ω)\nsparameters(S, freqs, Z0)            — explicit reference impedance\n\nReturns a struct with fields:\n  parameters  — Tensor3, shape [n_freqs, n_ports, n_ports]\n  frequencies — real Vector, length n_freqs (Hz, strictly increasing)\n  num_ports   — scalar\n  impedance   — scalar (reference Z0)\n\nThe parameters tensor is indexed [freq, port_i, port_j], so\nparameters(k, 1, 1) is S11 at the k-th frequency. Use s11/s12/s21/s22 or\nthe general sij(s, i, j) for convenient port-pair slicing.\n\nExample:\n  s   = sparameters(\"amp.s2p\")\n  m21 = abs(s21(s))         % linear |S21| at each frequency\n  db21 = mag2db(m21)" },
    HelpEntry { name: "nports", brief: "Port count of an S-parameter network",
        detail: "nports(s)  — return the port count (scalar integer).\n\nExample:\n  s = sparameters(\"amp.s2p\")\n  n = nports(s)             % typically 2" },
    HelpEntry { name: "freqs", brief: "Frequency vector of an S-parameter network",
        detail: "freqs(s)  — return the (real) frequency vector in Hz.\n\nExample:\n  s = sparameters(\"amp.s2p\")\n  f = freqs(s)              % Vector of length n_freqs" },
    HelpEntry { name: "sij", brief: "Generic S-parameter slice S_ij at every frequency",
        detail: "sij(s, i, j)  — complex Vector of length n_freqs containing S_{i,j}(f).\n  i, j are 1-based port indices in 1..nports(s).\n\nExample:\n  s = sparameters(\"3port.s3p\")\n  s31 = sij(s, 3, 1)        % port-3 reflection from port-1 drive" },
    HelpEntry { name: "s11", brief: "Input reflection coefficient",
        detail: "s11(s)  — sij(s, 1, 1) sugar; complex Vector. Requires nports(s) >= 1." },
    HelpEntry { name: "s12", brief: "Reverse transmission coefficient",
        detail: "s12(s)  — sij(s, 1, 2) sugar; complex Vector. Requires nports(s) >= 2." },
    HelpEntry { name: "s21", brief: "Forward transmission coefficient",
        detail: "s21(s)  — sij(s, 2, 1) sugar; complex Vector. Requires nports(s) >= 2." },
    HelpEntry { name: "s22", brief: "Output reflection coefficient",
        detail: "s22(s)  — sij(s, 2, 2) sugar; complex Vector. Requires nports(s) >= 2." },
    // S-parameters Phase 2 — conversions
    HelpEntry { name: "s2z", brief: "Convert S-parameters to Z-parameters",
        detail: "s2z(s)  — Z_k = Z0·(I + S_k)·(I − S_k)⁻¹ at each frequency. Returns a Z-tagged sparameters network with the same frequencies and reference impedance. General N-port." },
    HelpEntry { name: "z2s", brief: "Convert Z-parameters to S-parameters",
        detail: "z2s(z)  — S_k = (Z_k − Z0·I)·(Z_k + Z0·I)⁻¹. Inverse of s2z. Errors if input is not Z-typed." },
    HelpEntry { name: "s2y", brief: "Convert S-parameters to Y-parameters",
        detail: "s2y(s)  — Y_k = (1/Z0)·(I − S_k)·(I + S_k)⁻¹. General N-port. Y-tagged result." },
    HelpEntry { name: "y2s", brief: "Convert Y-parameters to S-parameters",
        detail: "y2s(y)  — S_k = (I − Z0·Y_k)·(I + Z0·Y_k)⁻¹. Inverse of s2y. Errors if input is not Y-typed." },
    HelpEntry { name: "s2t", brief: "Convert 2-port S to T (cascade) parameters",
        detail: "s2t(s)  — T_k from S_k via Pozar §4.4 (2-port only). T multiplies under cascade. Errors if not 2-port or if S21 ≈ 0 at any frequency." },
    HelpEntry { name: "t2s", brief: "Convert 2-port T to S-parameters",
        detail: "t2s(t)  — Inverse of s2t. 2-port only." },
    HelpEntry { name: "s2abcd", brief: "Convert 2-port S to ABCD (chain) parameters",
        detail: "s2abcd(s)  — voltage/current chain matrix. Useful because lumped elements have trivial ABCD:\n  series Z:  [[1, Z], [0, 1]]\n  shunt Y:   [[1, 0], [Y, 1]]\n2-port only." },
    HelpEntry { name: "abcd2s", brief: "Convert 2-port ABCD to S-parameters",
        detail: "abcd2s(a)  — Inverse of s2abcd. 2-port only." },
    HelpEntry { name: "cascade", brief: "Cascade two or more 2-port S-parameter networks",
        detail: "cascade(s1, s2, ...)  — multiply T-parameters and convert back to S. All inputs must be 2-port S-parameter networks sharing the same frequency grid and reference impedance. Variadic; at least two arguments required.\n\nExample:\n  att = sparameters(\"pad_10dB.s2p\")\n  pair = cascade(att, att)            % 20 dB total" },
    HelpEntry { name: "deembed", brief: "Remove known fixture networks on either side of a DUT",
        detail: "deembed(meas, left, right)\n  T_DUT = T_left⁻¹ · T_meas · T_right⁻¹\n  All three networks must be 2-port S-parameters on the same frequency grid and reference impedance. Returns the DUT's S-parameters.\n\nExample:\n  meas = sparameters(\"meas_with_fixtures.s2p\")\n  L    = sparameters(\"fixture_left.s2p\")\n  R    = sparameters(\"fixture_right.s2p\")\n  dut  = deembed(meas, L, R)" },
    HelpEntry { name: "newref", brief: "Renormalise an S-parameter network to a new reference impedance",
        detail: "newref(s, Z_new)  — convert S to Z (using the network's stored Z0), then back to S at Z_new. Returns a new sparameters network with the updated impedance. Scalar Z_new only in Phase 2.\n\nExample:\n  s50  = sparameters(\"amp.s2p\")    % typically 50 Ω\n  s75  = newref(s50, 75)" },
    HelpEntry { name: "parameter_type", brief: "Tag of an sparameters network (\"S\" / \"Z\" / \"Y\" / \"T\" / \"ABCD\")",
        detail: "parameter_type(s)  — return the parameter-set tag as a string. Useful when chaining conversions in user functions that need to know what they were handed." },
    // S-parameters Phase 3 — Smith chart
    HelpEntry { name: "smith", brief: "Smith chart of S-parameter reflection coefficients",
        detail: "smith(s)                          — plot S11 (and S22 if 2-port)\nsmith(s, i, j)                    — plot Sij specifically (use i = j)\nsmith(gamma)                      — plot a raw complex reflection-coefficient Vector\nsmith(gamma_scalar)               — one value, drawn as a marker\nsmith(\"file.s2p\")                 — equivalent to smith(sparameters(\"file.s2p\"))\nsmith(..., \"grid\", \"Z\")           — impedance grid (default)\nsmith(..., \"grid\", \"Y\")           — admittance grid\nsmith(..., \"grid\", \"ZY\")          — immittance overlay (both grids)\nsmith(..., \"Color\", c)             — colour of every trace of this call\nsmith(..., \"DisplayName\", name)    — legend text (alias \"label\"); empty hides\n                                     the entry. Single-trace calls only — use\n                                     smith(s, i, j) before naming a port.\n\nGamma = (z - 1)/(z + 1) for z = Z/Z0: matched load at the centre, short at\n-1, open at +1, inductive (x > 0) in the upper half, as in MATLAB smithplot.\nThe grid has the r = 0.2 0.5 1 2 5 circles and x arcs, labelled along the\nreal axis and around the rim; no Cartesian axes. The terminal draws the\ngrid without labels.\n\nOnly S-parameters (or Smm): convert Z/Y/T/ABCD with z2s etc. first.\nhold on adds traces to an existing Smith chart. Values outside the chart\n(|S21| of an amplifier) are clipped with a warning; NaN breaks the trace.\n\nExample:\n  z0 = 50; z = [50, 100, 25 + 25j];\n  smith((z - z0) ./ (z + z0), \"DisplayName\", \"load path\")" },
    HelpEntry { name: "marker", brief: "Annotate the active Smith chart with a labelled scatter point",
        detail: "marker(gamma)                      — unlabelled marker at the reflection coefficient gamma\nmarker(gamma, \"label\")             — labelled marker (the label appears in the legend)\nmarker(gamma, \"label\", \"Color\", c)\nmarker(gamma, \"Color\", c)          — MATLAB-style colour: \"r\", \"red\", \"#rrggbb\",\n                                     or [r g b] with each part in [0, 1]\n\nsmith(..., \"Color\", c) takes the same values, so a marker can match its trace.\n\nExample:\n  smith(g, \"Color\", \"c\")\n  marker(0, \"matched\")\n  marker(g(1), \"start\", \"Color\", \"c\")" },
    // S-parameters Phase 4 — network plots (mag/dB/phase/group-delay vs freq)
    HelpEntry { name: "rfplot", brief: "Magnitude / dB / phase / group-delay plots vs frequency",
        detail: "rfplot(s)                              — default 2×2 review panel for a 2-port:\n                                          |S11| dB, |S21| dB, |S12| dB, |S22| dB\n                                          on a log-x frequency axis. Falls back\n                                          to a single |S11| dB trace for n != 2.\nrfplot(s, \"db\", i, j)                  — single trace, 20·log10|Sij|\nrfplot(s, \"magnitude\", i, j)           — single trace, linear |Sij|\nrfplot(s, \"phase\", i, j)               — wrapped phase, degrees\nrfplot(s, \"unwrap\", i, j)              — unwrapped phase, degrees\nrfplot(s, \"groupdelay\", i, j)          — group delay τ_g = -dφ/dω, seconds\n\nGroup delay uses central differences on the unwrapped phase (forward/backward\nat the endpoints). The frequency axis is log-scaled via semilogx. Frequencies\nare scaled into an engineering unit (Hz / kHz / MHz / GHz / THz) chosen from\nthe data range — MATLAB rfplot engunits — and the axis title is\n\"Frequency (GHz)\" (etc.) so ticks stay plain numbers.\n\nExample:\n  s = sparameters(\"amp.s2p\")\n  rfplot(s)                            % standard 2x2 review\n  figure()\n  rfplot(s, \"groupdelay\", 2, 1)        % S21 group delay for linearity check" },
    // S-parameters Phase 5 — analysis (VSWR, return loss, stability, gain)
    HelpEntry { name: "vswr", brief: "Voltage standing-wave ratio at a port",
        detail: "vswr(s, port)  — VSWR = (1+|Sii|)/(1-|Sii|), real Vector. Diverges as |Sii|→1; we cap at 1e6 so plots stay finite for full-reflect ports." },
    HelpEntry { name: "return_loss", brief: "Return loss in dB at a port",
        detail: "return_loss(s, port)  — −20·log10|Sii|, dB. Floored at 200 dB for matched ports (|Sii|→0)." },
    HelpEntry { name: "insertion_loss", brief: "Insertion loss in dB between two ports",
        detail: "insertion_loss(s, i, j)  — −20·log10|Sij|, dB. For a forward-gain amp this is the *loss* (negative of |S21| dB); plot −insertion_loss(s, 2, 1) if you want gain." },
    HelpEntry { name: "gammain", brief: "Input reflection coefficient with a load termination",
        detail: "gammain(s, gamma_load)  — Γin = S11 + S12·S21·ΓL / (1 − S22·ΓL)\n  gamma_load: complex scalar (broadcast across freq) or complex Vector\n              of length n_freqs.\n2-port only." },
    HelpEntry { name: "gammaout", brief: "Output reflection coefficient with a source termination",
        detail: "gammaout(s, gamma_source)  — Γout = S22 + S12·S21·ΓS / (1 − S11·ΓS). 2-port only." },
    HelpEntry { name: "stabilityk", brief: "Rollett's K — stability factor",
        detail: "stabilityk(s)  — K = (1 − |S11|² − |S22|² + |Δ|²) / (2·|S12·S21|).\nUnconditionally stable iff K > 1 *and* |Δ| < 1. Use with `stabilitymu` for a single-number test. 2-port only." },
    HelpEntry { name: "stabilitymu", brief: "µ-parameters — single-number unconditional-stability test",
        detail: "[mu1, mu2] = stabilitymu(s)\n  µ1 = (1 − |S11|²) / (|S22 − Δ·conj(S11)| + |S12·S21|)\n  µ2 = (1 − |S22|²) / (|S11 − Δ·conj(S22)| + |S12·S21|)\nUnconditionally stable iff µ1 > 1 (equivalently µ2 > 1). 2-port only." },
    HelpEntry { name: "gammams", brief: "Simultaneous-conjugate-match source termination",
        detail: "gammams(s)  — Γms such that conjugately-matching source = Γms and load = gammaml(s) yields the maximum available gain. Only meaningful where the network is unconditionally stable (K > 1). 2-port only." },
    HelpEntry { name: "gammaml", brief: "Simultaneous-conjugate-match load termination",
        detail: "gammaml(s)  — companion to gammams. Together they implement the optimum termination pair for maximum gain transfer." },
    HelpEntry { name: "gainmax", brief: "Maximum available / stable gain in dB",
        detail: "gainmax(s)  — 10·log10 of:\n  MAG = |S21/S12| · (K − √(K²−1))   when K > 1  (unconditionally stable)\n  MSG = |S21/S12|                   when K ≤ 1  (potentially unstable)\nFloored at -200 dB for completely-blocked transmission. 2-port only." },
    HelpEntry { name: "stability_circles", brief: "Per-frequency input/output stability circles for Smith overlay",
        detail: "stability_circles(s, \"input\" | \"output\")  — returns a struct with fields:\n  centres     — complex Vector of circle centres, length n_freqs\n  radii       — real Vector of radii\n  frequencies — Hz, real Vector\n  domain      — \"source\" or \"load\" (which Γ plane the circle lives in)\n\nOverlay one frequency's circle on the Smith chart with\n    c = stability_circles(s, \"input\")\n    centres = c.centres; radii = c.radii\n    for k = 1:len(freqs(s))\n      smith_circle(centres(k), real(radii(k)))\n    end" },
    HelpEntry { name: "gain_circles", brief: "Per-frequency constant-gain circles in the load plane",
        detail: "gain_circles(s, gain_db)  — loci of load reflections that achieve the\nspecified operating power gain. Returns the same struct shape as\nstability_circles. Asking for a gain above MAG yields NaN radii." },
    HelpEntry { name: "smith_circle", brief: "Overlay a parametric circle on the active Smith chart",
        detail: "smith_circle(centre, radius)\nsmith_circle(centre, radius, label)\n  Draw a circle centred at the complex value `centre` with the given\n  radius, on top of the current Smith axes. Use this to render individual\n  stability or gain circles. Empty/missing label keeps the circle out of\n  the legend; radius must be finite and non-negative.\n\nOn a Smith chart only the arc inside |Gamma| = 1 is drawn, ending on the\nrim; a circle wholly outside the disk (every stability circle of an\nunconditionally stable amplifier) draws nothing." },
    // S-parameters Phase 6 — polish (interp_freq, noise params, s2td, mixed-mode, v2 tolerance)
    HelpEntry { name: "interp_freq", brief: "Linearly interpolate an S-parameters network onto a new frequency grid",
        detail: "interp_freq(s, freqs_new)  — returns an sparameters struct with the same\nreference impedance and parameter type, but with S(f) interpolated linearly\nonto the new frequency vector. `freqs_new` must be monotonically increasing\nand entirely within the source range — extrapolation is rejected (RF data is\nbandlimited and extrapolated S-parameters give worse answers than failing).\nRequired before cascading two networks measured on different VNA sweeps." },
    HelpEntry { name: "noise_freqs", brief: "Frequency vector of the noise-parameter block (Hz)",
        detail: "noise_freqs(s)  — return the noise-parameter frequency vector (typically\na subset of the S-parameter freq grid). Errors if the network has no noise\nblock; check first with has_noise(s)." },
    HelpEntry { name: "nfmin", brief: "Minimum noise figure NFmin in dB",
        detail: "nfmin(s)  — return the minimum-noise-figure vector (dB) from the Touchstone\nnoise block. 2-port only; errors if the network has no noise data." },
    HelpEntry { name: "gamma_opt", brief: "Optimum source reflection coefficient Γopt for minimum noise",
        detail: "gamma_opt(s)  — complex vector of source reflections that minimise noise\nfigure at each noise frequency. 2-port only; errors if no noise data." },
    HelpEntry { name: "rn", brief: "Normalised equivalent noise resistance Rn / Z0",
        detail: "rn(s)  — real vector of Rn/Z0 values (dimensionless) from the noise block.\nUse with NFmin and Γopt to evaluate noise figure at any source termination\nvia the standard NF(Γs) formula." },
    HelpEntry { name: "has_noise", brief: "True iff the network carries noise-parameter data",
        detail: "has_noise(s)  — returns a Bool. Guard nfmin/gamma_opt/rn calls with this\nwhen working with a heterogeneous mix of .s2p files." },
    HelpEntry { name: "s2td", brief: "Time-domain (impulse / step) response via IFFT",
        detail: "s2td(s, i, j)                     — step response of Sij; returns [t, y]\ns2td(s, i, j, \"impulse\")        — impulse response\ns2td(s, i, j, \"step\")           — explicit step response (default)\n\nThe frequency grid must be uniformly spaced — call interp_freq first if not.\nFor a band-limited spectrum starting at f0 > 0 the result is the baseband-\nequivalent response (no DC extrapolation is performed). Returns 2N real time\nsamples; time step dt = 1/(2N·df) where df is the freq grid spacing." },
    HelpEntry { name: "s2smm", brief: "Single-ended 4-port → mixed-mode (differential / common-mode)",
        detail: "s2smm(s)  — convert a single-ended 4-port S-parameters network to its\nmixed-mode representation. Port pairing convention:\n  (port 1, port 3) → differential pair 1 (port 1 +, port 3 -)\n  (port 2, port 4) → differential pair 2 (port 2 +, port 4 -)\n\nReturns a 4-port network tagged \"Smm\" with port order [d1, d2, c1, c2],\norganised as the block matrix [Sdd | Sdc; Scd | Scc]. 4-port only." },
    HelpEntry { name: "smm2s", brief: "Mixed-mode 4-port → single-ended (inverse of s2smm)",
        detail: "smm2s(smm)  — inverse of s2smm. Returns a single-ended 4-port tagged S.\nUseful when designing in the mixed-mode domain and converting back for\nsimulation against single-ended models." },
    // Control flow
    HelpEntry { name: "if", brief: "Conditional branching",
        detail: "if cond\n  body\nend\n\nif cond\n  then_body\nelseif cond2\n  body2\nelse\n  else_body\nend\n\nSingle-line form:  if cond, body; end\nCondition may be a Bool or scalar (0 = false, nonzero = true)." },
    HelpEntry { name: "for", brief: "Iterate over a range or vector",
        detail: "for i = 1:10\n  body\nend\n\nfor i = 1:step:stop\n  body\nend\n\nfor i = some_vector\n  body\nend\n\n  The loop variable stays in scope after end.\n  Use reverse step for countdown: for i = n:-1:1" },
    HelpEntry { name: "index_assign", brief: "Assign to a vector or matrix element",
        detail: "v(i) = val       — 1-based; vector auto-created and grown as needed\nM(r, c) = val   — matrix must already exist with sufficient size\n\nExample:\n  for i = 1:5\n    x(i) = i ^ 2\n  end\n  # x = [1, 4, 9, 16, 25]" },
    HelpEntry { name: "chained_index", brief: "Index a function return value inline",
        detail: "f(args)(i)  — no temporary variable needed\n\nExample:\n  v = linspace(0, 1, 10)(3)   # third element\n  loss = gd_step(w, b, x, y)(3)" },
    HelpEntry { name: "switch", brief: "Match a value against cases",
        detail: "switch expr\n  case val1\n    body1\n  case val2\n    body2\n  otherwise\n    default_body\nend\n\nExecutes the first matching case. Falls through to 'otherwise' if no case matches." },
    HelpEntry { name: "elseif", brief: "Chained conditional (used inside if)",
        detail: "if cond1\n  body1\nelseif cond2\n  body2\nelseif cond3\n  body3\nelse\n  default\nend\n\nMultiple elseif arms are allowed; first true condition wins." },
    HelpEntry { name: "error", brief: "Halt execution with an error message",
        detail: "error('msg')  — stop the script and display the message\n  error('Invalid input')  → runtime error: Invalid input" },
    HelpEntry { name: "sleep", brief: "Pause execution for a duration in seconds",
        detail: "sleep(seconds)\n  sleep(0.01)   — pause for 10 ms\n  sleep(1.5)    — pause for 1.5 seconds\n\nUseful for real-time control loops and animation pacing." },
    HelpEntry { name: "tic", brief: "Start (or restart) the wall-clock stopwatch",
        detail: "tic          — start timing (bare form; tic() also works)\n\nPair with toc to measure elapsed wall-clock time:\n  tic; heavy_computation(); t = toc;   % seconds as a scalar\n\nA later tic resets the stopwatch. The stopwatch is per thread, so a\ntic inside a parallel worker times that worker only. For per-function\ncall profiling, see profile()." },
    HelpEntry { name: "toc", brief: "Elapsed seconds since the last tic",
        detail: "toc          — elapsed wall-clock seconds since the last tic\nt = toc;     — capture without printing (suppress echo with ;)\n\ntoc does not clear the stopwatch — call it repeatedly to take\nsplit times against the same tic. Errors if tic was never called." },
    // User-defined functions
    HelpEntry { name: "function", brief: "Define a named function",
        detail: "function y = foo(x)\n  y = x * 2\nend\n\nfunction bar(a, b)\n  print(a + b)\nend\n\nSyntax:\n  function retvar = name(param1, param2, ...)\n    body\n  end\n  function name(param, ...)   % no return value\n    body\n  end\n\nuse 'return' to exit early." },
    // Filesystem / script loading
    HelpEntry { name: "run", brief: "Run a .rlab script file in the current session",
        detail: "run <file>  — execute a script file; its variables and functions merge into the current scope\n  Works in both the REPL and inside .rlab scripts (for sourcing shared functions).\n  Outside a notebook path jail, the working directory is the script's\n  folder for the duration of the call, then restored. Inside a jail,\n  run checks the path and does not change directory.\n  Example: run calculate_helpers.rlab" },
    HelpEntry { name: "ls",  brief: "List directory contents",
        detail: "ls          — list current directory\nls <path>   — list the given directory" },
    HelpEntry { name: "cd",  brief: "Change working directory",
        detail: "cd          — change to home directory\ncd <path>   — change to the given path" },
    HelpEntry { name: "pwd", brief: "Print working directory",
        detail: "pwd  — show the current working directory" },
    HelpEntry { name: "history", brief: "Show previously entered commands",
        detail: "history        — list every remembered command, oldest first\nhistory <n>    — list only the last n commands\nhistory clear  — forget the whole history\n\n  Lines are numbered 1..N over what is currently remembered. The list\n  spans earlier sessions: the REPL loads ~/.rustlab_history on start\n  and writes it back on a clean exit, keeping the most recent 1000\n  lines (override with `[repl] history_limit` in ~/.rustlabrc).\n  The file is owner-only (mode 0600). Prompts can contain secrets, so\n  `[repl] history = false` or RUSTLAB_NO_HISTORY=1 skips both the load\n  and the save; `history` then lists only this process. The environment\n  variable forces history off even when the rc key is true.\n  input and fgetl lines are not recorded. keyboard lines are.\n  After `history clear` that saved file is emptied too, on the\n  next clean exit (when history is on).\n\n  To recall a line rather than just read it, use the up/down arrows or\n  Ctrl+R (reverse search) — both draw on the same history.\n\nExample:\n  history 5      % the last five lines" },
    HelpEntry { name: "rustlabrc", brief: "User-global settings file (~/.rustlabrc or XDG)",
        detail: "Optional TOML config — not a startup script. First existing file wins:\n\n  1. $XDG_CONFIG_HOME/rustlab/config.toml   (XDG home defaults to ~/.config)\n  2. ~/.rustlabrc\n  3. built-in defaults (missing file is OK)\n\n  Do not confuse this with ~/.rustlab_history (REPL command history) or\n  the project cache at .rustlab/cache.db. The file is never executed.\n  rustlab-notebook also reads a project rustlab.toml (nearest ancestor of\n  the notebook; only [notebook] theme, theme_dir, jail_root, and\n  file_browser), which beats this file.\n\n  Precedence (high → low): CLI flags > in-script / REPL commands > rc >\n  built-in defaults. Unknown keys warn once and are ignored; invalid\n  values abort with the file path and key, except [notebook] code,\n  which warns once and falls back to open.\n\nExample ~/.rustlabrc:\n  [display]\n  format = \"commas\"          % short | long | shortE | longE | shortG | longG | hex | commas | scientific\n\n  [plot]\n  theme = \"dark\"             % mocha | macchiato | frappe | latte (dark, light)\n  default_axis = \"ij\"        % ij | xy\n\n  [notebook]\n  theme = \"dark\"             % rustlab-notebook default: a builtin or a theme file name\n  code = \"open\"              % open | collapsed (source disclosure)\n\n  [repl]\n  history_limit = 1000\n  history = true             % false skips ~/.rustlab_history\n\n  [cache]\n  enabled = false            % starting preference only; `cache enable` still opens\n\n  [viewer]\n  auto_connect = false       % REPL / rustlab run without --plot\n  name = \"work\"              % rustlab-viewer --name\n\n  Full example: docs/rustlabrc.example.toml" },
    // Math (additional)
    HelpEntry { name: "atan2", brief: "Two-argument inverse tangent  atan2(y, x)",
        detail: "atan2(y, x)  — angle in radians in the range (-π, π]\n  Element-wise; accepts scalars, vectors, or matrices.\n  atan2(1, 1)   →  π/4\n  atan2(0, -1)  →  π" },
    HelpEntry { name: "prod", brief: "Product of all elements",
        detail: "prod(v)  — product of every element in v; returns a scalar\n  prod([1, 2, 3, 4])  →  24\n  prod([1:5])         →  120" },
    HelpEntry { name: "logspace", brief: "Logarithmically spaced vector",
        detail: "logspace(a, b, n)  — n points from 10^a to 10^b (inclusive)\n  Equivalent to 10 .^ linspace(a, b, n)\n  logspace(0, 3, 4)  →  [1, 10, 100, 1000]" },
    HelpEntry { name: "meshgrid", brief: "Create 2-D coordinate matrices from two vectors",
        detail: "[X, Y] = meshgrid(x, y)\n  x — length-m vector (column values)\n  y — length-n vector (row values)\n  Returns Tuple [X, Y] where X and Y are n×m matrices.\n  X[i,j] = x[j]  (x repeats across rows)\n  Y[i,j] = y[i]  (y repeats across columns)\n\nExample:\n  [X, Y] = meshgrid(1:3, 1:2)\n  X  →  [1,2,3; 1,2,3]\n  Y  →  [1,1,1; 2,2,2]" },
    // Geometry / shape rasterization masks
    HelpEntry { name: "rect_mask", brief: "Axis-aligned rectangle mask (or area-fraction map) on a meshgrid",
        detail: "M = rect_mask(X, Y, x0, y0, w, h)\nA = rect_mask(X, Y, x0, y0, w, h, \"coverage\", K)\n  X, Y — meshgrid coordinate matrices (same shape).\n  x0, y0 — rectangle origin (lower-left corner).\n  w, h   — width and height (must be finite, non-negative).\n  Returns ny×nx matrix with 1.0 inside [x0, x0+w] × [y0, y0+h] (inclusive)\n  and 0.0 outside.\n\nCompose with element-wise math:\n  M1 .* M2     intersection\n  1 - M        complement\n  max(M1, M2)  union\n\nExample:\n  [X, Y] = meshgrid(linspace(0,1,21), linspace(0,1,21))\n  M = rect_mask(X, Y, 0.25, 0.25, 0.5, 0.5)\n\nFractional coverage:\n  A = rect_mask(..., \"coverage\", K) returns each cell\'s covered fraction in\n  [0, 1] from K×K sub-samples (K an integer 1..1024; default is binary).\n  X, Y must be a meshgrid. Each cell is centred on its node (the point the\n  binary mask tests), width = mean of the neighbouring spacings, so K = 1\n  is the binary mask exactly. Area error ≤ perimeter·h/K." },
    HelpEntry { name: "disk_mask", brief: "Closed-disk mask (or area-fraction map) on a meshgrid",
        detail: "M = disk_mask(X, Y, xc, yc, r)\nA = disk_mask(X, Y, xc, yc, r, \"coverage\", K)\n  X, Y — meshgrid coordinate matrices (same shape).\n  xc, yc — disk centre.\n  r      — radius (finite, non-negative; r=0 matches the centre cell only).\n  Returns ny×nx matrix with 1.0 where (X-xc)^2 + (Y-yc)^2 ≤ r^2 and 0.0 elsewhere.\n\nExample:\n  [X, Y] = meshgrid(linspace(-1.5,1.5,200), linspace(-1.5,1.5,200))\n  D = disk_mask(X, Y, 0, 0, 1)\n  area = sum(sum(D)) * (3/199)^2   # ≈ π\n\nFractional coverage:\n  A = disk_mask(..., \"coverage\", K) returns each cell\'s covered fraction in\n  [0, 1] from K×K sub-samples (K an integer 1..1024; default is binary).\n  X, Y must be a meshgrid. Each cell is centred on its node (the point the\n  binary mask tests), width = mean of the neighbouring spacings, so K = 1\n  is the binary mask exactly. Area error ≤ perimeter·h/K." },
    HelpEntry { name: "polygon_mask", brief: "Polygon mask (or area-fraction map) via even-odd ray casting",
        detail: "M = polygon_mask(X, Y, verts)\nA = polygon_mask(X, Y, verts, \"coverage\", K)\n  X, Y — meshgrid coordinate matrices (same shape).\n  verts — N×2 matrix; each row is [x, y]. Polygon is implicitly closed.\n  Returns ny×nx matrix with 1.0 inside the polygon and 0.0 outside.\n\nDegenerate inputs (fewer than 3 vertices, or all vertices collinear) return an\nall-zero mask. Behaviour at points exactly on a polygon edge is implementation-\ndefined.\n\nExample:\n  [X, Y] = meshgrid(linspace(0,1,50), linspace(0,1,50))\n  T = polygon_mask(X, Y, [0 0; 1 0; 0.5 1])   # right triangle\n\nFractional coverage:\n  A = polygon_mask(..., \"coverage\", K) returns each cell\'s covered fraction in\n  [0, 1] from K×K sub-samples (K an integer 1..1024; default is binary).\n  X, Y must be a meshgrid. Each cell is centred on its node (the point the\n  binary mask tests), width = mean of the neighbouring spacings, so K = 1\n  is the binary mask exactly. Area error ≤ perimeter·h/K." },
    // Vector calculus
    HelpEntry { name: "gradient", brief: "1-D or 2-D gradient",
        detail: "g = gradient(v)            — 1-D, spacing 1, same orientation as v\ng = gradient(v, h)         — uniform spacing h\ng = gradient(v, x)         — sample coordinates x (same length as v)\ng = gradient(..., \"order\", 2) — second-order endpoints (1-D)\n[Fx, Fy] = gradient(F)     — 2-D field, spacing 1\n[Fx, Fy] = gradient(F, dx, dy)\n\n1-D (vector, or a 1×N / N×1 matrix): endpoints are first-order\n(f[2]-f[1])/h by default (MATLAB); interior points are central\n(f[i+1]-f[i-1])/(2h). \"order\", 2 makes the endpoints second-order\none-sided, (-3f[1]+4f[2]-f[3])/(2h) and its mirror (nonuniform x: the\nparabola through three samples); exact for a quadratic, needs ≥ 3 samples.\nA length-1 input is 0. Nonuniform x uses the MATLAB interior weights.\nA vector does not take separate dx and dy.\n\n2-D: F is ny×nx (rows index y, columns index x). Returns [Fx, Fy].\n2nd-order central interior, 2nd-order one-sided boundaries.\nEach axis must have length ≥ 3. dx and dy must be > 0.\n\nExample:\n  g = gradient((0:4).^2)     % [1, 2, 4, 6, 7]\n  [X, Y] = meshgrid(linspace(-1,1,21), linspace(-1,1,21))\n  F = X.^2 + Y.^2\n  [Fx, Fy] = gradient(F, 0.1, 0.1)" },
    HelpEntry { name: "divergence", brief: "Divergence of a 2-D vector field  ∂Fx/∂x + ∂Fy/∂y",
        detail: "D = divergence(Fx, Fy)\nD = divergence(Fx, Fy, dx, dy)\n  Fx, Fy — ny×nx components on the same grid (same shape).\n  dx, dy — grid spacing (default 1.0).\n  Returns scalar field D, same shape as Fx.\n  Same stencils and shape requirements as gradient.\n\nExample:\n  D = divergence(Fx, Fy, 0.1, 0.1)" },
    HelpEntry { name: "curl", brief: "Scalar curl of a 2-D vector field  ∂Fy/∂x − ∂Fx/∂y",
        detail: "Cz = curl(Fx, Fy)\nCz = curl(Fx, Fy, dx, dy)\n  Returns the z-component of ∇×F (a scalar field, same shape as Fx).\n  Same stencils and shape requirements as gradient.\n\nExample:\n  Cz = curl(Fx, Fy, 0.1, 0.1)" },
    HelpEntry { name: "gradient3", brief: "Gradient of a scalar field on a uniform 3-D grid",
        detail: "[Fx, Fy, Fz] = gradient3(F)\n[Fx, Fy, Fz] = gradient3(F, dx, dy, dz)\n  F — m×n×p Tensor3 (real or complex).\n    Axis 0 = y (rows), axis 1 = x (cols), axis 2 = z (pages).\n  dx, dy, dz — grid spacing (default 1.0). All must be > 0.\n  Returns Tuple [Fx, Fy, Fz], each a Tensor3 of the same shape as F.\n  Stencils: 2nd-order central interior, 2nd-order one-sided at boundaries.\n  Each axis must have length ≥ 3.\n\nExample:\n  T = reshape(1:60, 3, 4, 5)\n  [Fx, Fy, Fz] = gradient3(T, 0.1, 0.1, 0.1)" },
    HelpEntry { name: "divergence3", brief: "3-D divergence  ∂Fx/∂x + ∂Fy/∂y + ∂Fz/∂z",
        detail: "D = divergence3(Fx, Fy, Fz)\nD = divergence3(Fx, Fy, Fz, dx, dy, dz)\n  Fx, Fy, Fz — Tensor3 components of the same shape.\n  Returns a Tensor3 scalar field, same shape as Fx.\n  Same stencils and shape requirements as gradient3." },
    HelpEntry { name: "curl3", brief: "3-D curl  ∇×F  → (Cx, Cy, Cz)",
        detail: "[Cx, Cy, Cz] = curl3(Fx, Fy, Fz)\n[Cx, Cy, Cz] = curl3(Fx, Fy, Fz, dx, dy, dz)\n  Returns Tuple [Cx, Cy, Cz] with each component a Tensor3 of the same shape as Fx.\n    Cx = ∂Fz/∂y − ∂Fy/∂z\n    Cy = ∂Fx/∂z − ∂Fz/∂x\n    Cz = ∂Fy/∂x − ∂Fx/∂y\n  Same stencils and shape requirements as gradient3." },
    // 3-D FDTD
    HelpEntry { name: "fdtd3d", brief: "Create a 3-D FDTD grid (Yee, vacuum, PEC walls)",
        detail: "sim = fdtd3d(nx, ny, nz, dx, dy, dz)\nsim = fdtd3d(nx, ny, nz, dx, dy, dz, \"courant\", s)\nsim = fdtd3d(..., \"threads\", n)\n  nx, ny, nz — cell counts, integers >= 2 (x columns, y rows, z pages)\n  dx, dy, dz — cell sizes in metres, finite and positive\n  s          — Courant number in (0, 1], default 0.99. s > 1 is an error.\n  n          — 0 (shared pool, the default) or 1 (serial). Either order\n               with \"courant\". A grid of 8192 cells or more uses the pool\n               unless n is 1, including the CPML correction. The step\n               matches one thread bit for bit.\n\n  dt = s / (c0 * sqrt(1/dx^2 + 1/dy^2 + 1/dz^2)).\n  E = H = 0, vacuum, PEC outer walls on the box [0, nx dx] x [0, ny dy] x [0, nz dz].\n  Add materials with fdtd_media and metal with fdtd_pec before the first step.\n  sim is an opaque handle: assignment shares the grid, arithmetic is an error.\n  Indices are 1-based (i, j, k) = (y row, x column, z page).\n\nExample:\n  sim = fdtd3d(40, 40, 40, 1e-3, 1e-3, 1e-3);\n  info = fdtd_info(sim)" },
    HelpEntry { name: "fdtd_info", brief: "Grid size, spacing, dt, and step count of an fdtd3d handle",
        detail: "info = fdtd_info(sim)\n  Struct with nx, ny, nz, dx, dy, dz, dt, courant, steps (completed),\n  bytes (field, probe, port V/I, material, PEC, CPML, and NTFF storage), c0,\n  cpml (1×6, [xmin xmax ymin ymax zmin zmax]; zeros when the absorber is off),\n  ntff (how many frequencies are armed; 0 when the transform is off),\n  threads (0 shared pool, or 1 serial).\n\nExample:\n  info = fdtd_info(sim);\n  tau = 20 * info.dt;" },
    HelpEntry { name: "gaussian_pulse", brief: "Gaussian pulse, optionally modulated by cos(2π f0 (t − t0))",
        detail: "y = gaussian_pulse(t, t0, tau)\ny = gaussian_pulse(t, t0, tau, f0)\n  y = exp(-((t - t0) / tau)^2) * cos(2*pi*f0*(t - t0))\n  t — real scalar, vector, or matrix (seconds); y has the same shape.\n  tau > 0, t0 and f0 finite (f0 defaults to 0, a baseband pulse).\n  Pure function; it does not touch an fdtd3d grid.\n\nExample:\n  t = linspace(0, 2e-9, 200);\n  plot(t, gaussian_pulse(t, 1e-9, 2e-10, 5e9))" },
    HelpEntry { name: "fdtd_media", brief: "Set eps_r, mu_r, and conductivity of an fdtd3d grid",
        detail: "fdtd_media(sim, eps_r)\nfdtd_media(sim, eps_r, mu_r)\nfdtd_media(sim, eps_r, mu_r, sigma)\n  Each argument is a real scalar (whole grid) or a real ny × nx × nz Tensor3\n  (one value per cell). mu_r defaults to 1, sigma (S/m) to 0.\n  eps_r, mu_r finite and > 0; sigma finite and >= 0. A complex eps_r is an\n  error: give loss as sigma = 2*pi*f*eps_r*eps0*tan_delta.\n  E edges take the arithmetic mean of eps_r and sigma over their cells,\n  H edges the mean of mu_r. A later call replaces the earlier one.\n  dt is recomputed from c0 / sqrt(min(eps_r) * min(mu_r)) and never exceeds\n  the vacuum step. Set before the first step.\n\nExample:\n  fdtd_media(sim, 4);\n  eps = ones3(ny, nx, nz);  eps(:, :, 1:5) = 4.4;\n  fdtd_media(sim, eps)" },
    HelpEntry { name: "fdtd_pec", brief: "Add PEC metal (a volume or a face) to an fdtd3d grid",
        detail: "fdtd_pec(sim, mask)\nfdtd_pec(sim, axis, index, mask2d)\n  Volume: mask is an ny × nx × nz Tensor3; every E edge of a nonzero\n    cell is held at 0.\n  Face: a sheet on node plane index of axis (\"x\": column j, \"y\": row i,\n    \"z\": page k), index 1 .. n+1 (1 and n+1 are the outer walls).\n    mask2d is one flag per node in the fdtd_slice layout (\"z\": ny × nx,\n    \"y\": nx × nz, \"x\": ny × nz) or a scalar. An edge is PEC when both of\n    its end nodes are set.\n  Calls add up. Set before the first step; PEC may not cover a source edge.\n\nExample:\n  fdtd_pec(sim, \"z\", 6, rect_mask(X, Y, x0, y0, w, h));\n  m = zeros3(ny, nx, nz);  m(10:12, 10:12, 4:6) = 1;\n  fdtd_pec(sim, m)" },
    HelpEntry { name: "fdtd_cpml", brief: "Convolutional PML absorber on the faces of an fdtd3d grid",
        detail: "fdtd_cpml(sim, n)\nfdtd_cpml(sim, n, \"sigma_factor\", 1, \"kappa_max\", 1, \"alpha_max\", 0, \"order\", 3, \"alpha_order\", 1)\nfdtd_cpml(sim, \"zmin\", 0)     % that side is a plain PEC wall\nfdtd_cpml(sim, \"zmin\", n)     % turn the face back on (value must equal n)\nfdtd_cpml(sim, 0)             % remove the absorber\n\n  n cells on every enabled face, inside the PEC outer wall.\n  Defaults: sigma_factor 1 (σ_max = (order+1)·ε0·c0/Δ), kappa_max 1,\n  alpha_max 0 S/m, order 3, alpha_order 1.\n  Face names: xmin, xmax, ymin, ymax, zmin, zmax.\n  Each axis needs n_lo + n_hi < n cells, so an interior remains.\n  Only before the first step. Does not change dt.\n  fdtd_info(sim).cpml lists the six thicknesses; .bytes includes the auxiliaries.\n  σ is not scaled by the material in the slab (v1).\n\nExample:\n  fdtd_cpml(sim, 8);\n  fdtd_cpml(sim, \"zmin\", 0);" },
    HelpEntry { name: "fdtd_source", brief: "Add a soft or hard E-field source to an fdtd3d grid",
        detail: "fdtd_source(sim, comp, i, j, k, \"soft\", \"gaussian\", t0, tau)\nfdtd_source(sim, comp, i, j, k, \"soft\", \"modulated\", t0, tau, f0)\nfdtd_source(sim, comp, i, j, k, \"soft\" | \"hard\", waveform)\n  comp — \"ex\", \"ey\", or \"ez\" (sources drive E edges).\n  i, j, k — 1-based edge index. The index along comp's own axis\n    (j for ex, i for ey, k for ez) may be a consecutive range: a stack of\n    collinear edges sharing one voltage, split evenly across them.\n  \"soft\" adds -(dt/eps0) * g / (N * delta) to the edge (current source);\n    the field keeps its history. \"hard\" sets E = -g / (N * delta), so the\n    edge reflects; a hard vector waveform releases the edge after its end.\n  waveform — real vector, sample n at step n (time n*dt). Past the end a\n    soft source adds nothing.\n  Add sources before the first step. Edges on a PEC wall or on fdtd_pec\n  metal are an error. A hard source cannot share an edge with a port.\n\nExample:\n  fdtd_source(sim, \"ez\", 21, 21, 21, \"soft\", \"gaussian\", 4*tau, tau);" },
    HelpEntry { name: "fdtd_port", brief: "One series lumped port (voltage and gap resistance) on an fdtd3d grid",
        detail: "id = fdtd_port(sim, comp, i, j, k, Z0, \"gaussian\", t0, tau)\nid = fdtd_port(sim, comp, i, j, k, Z0, \"modulated\", t0, tau, f0)\nid = fdtd_port(sim, comp, i, j, k, Z0, waveform)\n  comp — \"ex\", \"ey\", or \"ez\". Z0 — gap resistance in ohms, finite and > 0.\n  The index along comp's own axis may be a consecutive range (a stack).\n  Returns 1. A second call errors and names the deferred S21 phase.\n\n  Z0 is split across the stack and baked as extra edge conductivity\n    σ = Δ_along / ((Z0/N) · Area).\n  Each edge then subtracts (dt/ε0) · Cb · Vg / (Z0 · Area). That is a\n  series source, not the soft-source impressed field.\n  V = −Σ E·Δ is recorded after the E update. I is the Ampère loop\n  around the first edge, from H at the half-step. fdtd_s11 corrects\n  that half-step; the stored I does not.\n\n  Add the port before the first step. A PEC wall, fdtd_pec metal, or a\n  hard source on the same edge is an error.\n\nExample:\n  id = fdtd_port(sim, \"ez\", 5, 6, 3:6, 50, \"modulated\", 4*tau, tau, 2.4e9);" },
    HelpEntry { name: "fdtd_s11", brief: "S11 of the lumped port, as a 1-port sparameters network",
        detail: "s = fdtd_s11(sim)\ns = fdtd_s11(sim, \"port\", 1)\ns = fdtd_s11(sim, \"nfft\", 8 * steps)\ns = fdtd_s11(sim, \"window\", \"hann\")\ns = fdtd_s11(V, I, dt, Z0)\ns = fdtd_s11(V, I, dt, Z0, \"window\", \"hann\", \"nfft\", M)\n  Reads the one port, or the same samples. No window unless you name one.\n  \"rect\" / \"rectangular\" is that default. \"hann\" / \"hanning\" is for a\n  steady tone that fills the record. On a pulse it weights the incident\n  wave and a later reflection differently.\n  \"nfft\", M zero-pads to M (>= the record). Those bins interpolate the\n  DFT of these samples. They do not resolve tones closer than 1/(N·dt).\n  fdtd_s11(sim) errors if the last 10% of |V| or |I| is still above\n  1e-3 of the peak. A named window skips that check. \"decay\", \"pulse\"\n  forces it and \"decay\", \"off\" skips it. The V, I form does not check\n  unless you ask.\n  I was sampled dt/2 earlier than V. Its FFT is multiplied by\n  exp(+j·ω·dt/2) before\n    a = (V + Z0·I) / (2·sqrt(Z0)),  b = (V − Z0·I) / (2·sqrt(Z0)),\n    S11 = b/a.\n  A non-passive bin is returned as computed. Nothing clips |S11| to 1.\n  Returns a 1-port sparameters struct: parameters is (n_freq, 1, 1),\n  frequencies are positive Hz (DC dropped; Nyquist kept when M is even),\n  impedance is Z0. A bin with |a| below 1e-12 of the peak is NaN.\n  smith(s) and rfplot(s) take it. Port id other than 1 names S21.\n\nExample:\n  s = fdtd_s11(sim);\n  smith(s);  rfplot(s);" },
    HelpEntry { name: "fdtd_probe", brief: "Record one field component at one Yee edge every step",
        detail: "id = fdtd_probe(sim, comp, i, j, k)\n  comp — \"ex\" .. \"hz\". i, j, k are 1-based scalar indices.\n  Returns the probe's 1-based column in the record's probe matrix.\n  E probes are sampled at integer times n*dt, H probes at (n - 1/2)*dt.\n  Add probes before the first step.\n\nExample:\n  id = fdtd_probe(sim, \"ez\", 21, 27, 21);" },
    HelpEntry { name: "fdtd_run", brief: "Advance an fdtd3d grid nsteps leapfrog steps",
        detail: "out = fdtd_run(sim, nsteps)\n  Returns the fdtd_record struct plus seconds, cell_updates, cell_rate\n  (cell updates per second of this call).\n  Fields: t (1 × steps, seconds), dt, steps, probe (steps × nprobes),\n  V, I (steps × nports; nports is 0 or 1), Z0 (one resistance per port), interrupted.\n  The record covers every step since the grid was created.\n\n  Ctrl+C stops after the step in progress, prints \"interrupted\", and\n  returns the partial struct with interrupted = true. A notebook-watch\n  preemption stops the call with no result.\n\nExample:\n  out = fdtd_run(sim, 400);\n  plot(out.t * 1e9, out.probe(:, 1))" },
    HelpEntry { name: "fdtd_step", brief: "Advance an fdtd3d grid one (or n) steps",
        detail: "out = fdtd_step(sim)\nout = fdtd_step(sim, n)\n  Same kernel and return struct as fdtd_run. fdtd_step(sim, 10) followed\n  by fdtd_step(sim, 20) is bit-identical to fdtd_run(sim, 30).\n  A single step does not install the Ctrl+C handler.\n\nExample:\n  for s = 1:10\n    out = fdtd_step(sim);\n  end" },
    HelpEntry { name: "fdtd_record", brief: "Probe record of an fdtd3d grid without stepping",
        detail: "rec = fdtd_record(sim)\n  Struct: t (1 × steps), dt, steps, probe (steps × nprobes),\n  V and I (steps × nports), Z0 (one resistance per port),\n  interrupted (true when the last run was stopped by Ctrl+C).\n  With no port, V and I have 0 columns and Z0 is empty.\n\nExample:\n  rec = fdtd_record(sim);\n  size(rec.probe)" },
    HelpEntry { name: "fdtd_slice", brief: "Copy one plane of a field component out of an fdtd3d grid",
        detail: "M = fdtd_slice(sim, comp, axis, index)\n  comp — \"ex\" .. \"hz\". axis — \"x\", \"y\", or \"z\". index is 1-based.\n  \"z\", k → ny × nx (y rows, x columns)\n  \"y\", i → nx × nz (x rows, z columns)\n  \"x\", j → ny × nz (y rows, z columns)\n  Each entry is that component on its own staggered edge or face.\n\nExample:\n  imagesc(fdtd_slice(sim, \"ez\", \"z\", 21))" },
    HelpEntry { name: "fdtd_ntff", brief: "Arm the near-to-far surface on an fdtd3d grid",
        detail: "fdtd_ntff(sim, freqs)\nfdtd_ntff(sim, freqs, \"margin\", m)\n  freqs — Hz, a scalar or a vector, finite and > 0. Call before the first\n  step. m defaults to 2 and must be an integer >= 1. An empty freqs\n  disarms the transform and ignores margin.\n\n  v1 places one closed Huygens box m cells inside the CPML, on every\n  face. CPML must be on all six faces. Cells outside the box, and one\n  cell inside it, must be the same lossless medium. Every source, port,\n  and PEC edge must sit strictly inside. Each frequency needs at least\n  10 cells per background wavelength, and f must be below Nyquist.\n  A second call replaces the first. Phase 6 geometry (a ground, a\n  substrate, image theory) is not decided and is not accepted here.\n\nExample:\n  fdtd_ntff(sim, c0 / 0.030);" },
    HelpEntry { name: "fdtd_farfield", brief: "Far-field Etheta, Ephi, directivity, gain, and realized gain",
        detail: "pat = fdtd_farfield(sim, theta, phi)\npat = fdtd_farfield(sim, theta, phi, \"origin\", [x, y, z])\npat = fdtd_farfield(sim, theta, phi, \"decay\", \"pulse\"|\"off\")\n  theta and phi are radians (a scalar or a vector). The pattern is the\n  outer product: Etheta and Ephi are (nfreq, ntheta, nphi).\n  For a z-directed electric dipole Etheta is the co-polar component and\n  Ephi is the cross-polar one. The phasors are in V·s (the DFT includes\n  dt). The e^{-jkr}/r factor is omitted.\n\n  directivity = 4*pi*U / Pflux, U = (|Etheta|^2 + |Ephi|^2) / (2*eta).\n  Pflux is the time-average power through the box. gain uses the power\n  the port accepted, 1/2 Re(V conj(I)). realized_gain uses the incident\n  power 1/2 |a|^2. With no port, or when that power is not positive,\n  gain and realized gain (and their dBi) are NaN. dBi is 10*log10.\n  The default origin is the box centroid. Moving it changes phase only.\n  \"decay\", \"pulse\" (the default) errors if the last 10% of the surface\n  |E|, or of |V| or |I| when a port exists, is still above 1e-3 of the\n  peak. \"off\" skips that check. Nothing clips a bad pattern.\n\n  abs(pat.Etheta(1, :, 1)) and abs of one element both return the\n  modulus. The phasor is often near 1e-14 V·s; do not rescale it.\n  A nonfinite field, port record, or flux is an error. gain is NaN\n  with no port, or when that power is not positive.\n\nExample:\n  pat = fdtd_farfield(sim, (1:35)*pi/36, 0);" },
    // DSP (additional)
    HelpEntry { name: "filter", brief: "Direct-form IIR/FIR filter",
        detail: "y = filter(b, a, x)\n  b — numerator (real)\n  a — denominator (real). Normalised so a(1) = 1; a(1) = 0 is an error.\n  x — signal, real or complex (the parts are filtered separately)\n\n  Direct-form II transposed, causal, zero initial state. a = [1] is an FIR.\n  For zero phase use filtfilt.\n\n  y = filter([1], [1, -0.5], [1, 0, 0, 0])  →  [1, 0.5, 0.25, 0.125]" },
    HelpEntry { name: "filtfilt", brief: "Zero-phase forward-backward filter",
        detail: "filtfilt(b, a, x)\n  b — numerator coefficients (FIR: filter taps)\n  a — denominator coefficients (FIR: use [1])\n  x — real input signal vector\n\nApplies the filter forward then backward so phase distortion cancels exactly.\nEffective filter order is doubled; no startup transient.\n\nExample (FIR lowpass):\n  h = fir_lowpass(63, 2000, 44100, \"hann\")\n  y = filtfilt(h, [1], x)" },
    HelpEntry { name: "firpmq", brief: "Integer-coefficient Parks-McClellan equiripple FIR",
        detail: "firpmq(n_taps, bands, desired)\nfirpmq(n_taps, bands, desired, weights)\nfirpmq(n_taps, bands, desired, weights, bits)\nfirpmq(n_taps, bands, desired, weights, bits, n_iter)\n  bands   — normalized frequency edges [0,1], 1 = Nyquist; pairs define each band\n  desired — target amplitude at each band edge (piecewise-linear)\n  weights — per-band weights (default: all 1.0)\n  bits    — coefficient word width (default: 16)\n  n_iter  — optimization iterations (default: 8)\n\nReturns integer-valued taps. For unit-gain passband, sum(h_int) is the scale\nfactor — use freqz(h_int / sum(h_int), ...) to verify.\n\nExample (lowpass): firpmq(63, [0,0.2,0.3,1], [1,1,0,0])" },
    // Channel coding
    HelpEntry { name: "poly2trellis", brief: "Trellis struct of a convolutional code (MATLAB)",
        detail: "t = poly2trellis(K, codegen)\nt = poly2trellis(K, codegen, feedback)\n  K        — constraint length, or one per input (1×k)\n  codegen  — octal generators: a vector for one input, else k×n\n  feedback — octal feedback polynomial per input (recursive codes)\n\nFields: numInputSymbols, numOutputSymbols, numStates, nextStates,\noutputs (numStates × numInputSymbols; outputs written in octal).\nThe state is the register contents, newest bit most significant.\n\nExamples:\n  t = poly2trellis(7, [171 133])          % 64 states, rate 1/2\n  r = poly2trellis(5, [37 33], 37)        % recursive systematic\n  w = poly2trellis([5 4], [23 35 0; 0 5 13])" },
    HelpEntry { name: "istrellis", brief: "Whether a struct is a valid trellis",
        detail: "istrellis(t)\n  true when t has the poly2trellis fields with consistent sizes and\n  states and output symbols in range.\n\nExample:\n  istrellis(poly2trellis(3, [7 5]))   % true" },
    HelpEntry { name: "vitdec", brief: "Viterbi decoder for convolutional codes (MATLAB)",
        detail: "u = vitdec(code, trellis, tblen, opmode, dectype)\nu = vitdec(code, trellis, tblen, opmode, \"soft\", nsdec)\n  code    — n values per trellis step (output 1 first); row or column\n  tblen   — traceback depth in steps (5 to 7 constraint lengths is usual;\n            at least the block length gives one traceback over the block)\n  opmode  — \"trunc\" (start in state 0, end anywhere), \"term\" (start and end\n            in state 0), \"cont\" (output delayed by tblen, leading zeros)\n  dectype — \"hard\" (0/1 bits), \"soft\" (levels 0 … 2^nsdec-1, 0 = surest 0),\n            \"unquant\" (reals, +1 = bit 0, -1 = bit 1, 0 = erasure)\n\nReturns k bits per step with the orientation of code. Ties keep the\nlower-numbered predecessor state.\n\nExample:\n  t = poly2trellis(7, [171 133]);\n  u = vitdec(y, t, 35, \"term\", \"unquant\")" },
    // Linear algebra (additional)
    HelpEntry { name: "svd", brief: "Singular Value Decomposition  A = U·diag(σ)·V'",
        detail: "s = svd(A)               — singular values, length min(m, n), descending\n[U, s, V] = svd(A)       — full factors: U is m×m, V is n×n, s is the vector\n[U, s, V] = svd(A, \"econ\") — thin factors: U is m×k, V is n×k, k = min(m, n)\nsvd(A, 0)                — same as \"econ\" (\"economy\" is accepted too)\n\n  Real and complex matrices, including wide (more columns than rows),\n  rank-deficient, and 1×N. Non-finite entries are an error.\n  s is a vector, not an m×n diagonal matrix. diag(s) builds that diagonal.\n\n  Economy:  U * diag(s) * V'  ≈  A   for every shape.\n  Full, non-square:  U(:, 1:k) * diag(s) * V(:, 1:k)'  ≈  A.\n\nExamples:\n  s = svd(A)\n  rank_est = sum(s .> 1e-10)\n  [U, s, V] = svd(A, \"econ\")" },
    HelpEntry { name: "qr", brief: "Householder QR  A = Q R",
        detail: "[Q, R] = qr(A)         — unpivoted, A = Q*R\n[Q, R, p] = qr(A)       — column-pivoted. p is 1-based, A(:, p) = Q*R\n[Q, R, P] = qr(A, \"matrix\")  — P is n×n and A*P = Q*R\n[Q, R] = qr(A, 0)       — economy: Q is m×k, R is k×n, k = min(m, n)\n[Q, R, p] = qr(A, 0)    — economy and the permutation vector\nR = qr(A)               — R only. qr(A, 0) is the economy R\n  \"econ\" and \"economy\" are accepted in place of 0. \"vector\" is the\n  same permutation vector as the default third output.\n  Q has orthonormal columns (Q' * Q = I) and R's diagonal is real and\n  non-negative. One and two outputs do not pivot. A zero column of a\n  three-output factor moves to the end.\n\nExample:\n  [Q, R] = qr([1, 1; 1, 2; 1, 3], 0)" },
    HelpEntry { name: "null", brief: "Orthonormal basis for the nullspace",
        detail: "Z = null(A)\n  Columns of V from the SVD whose singular value is at or below\n  max(m, n) * eps * σ_max. Z is n×k, A*Z ≈ 0, and Z'*Z ≈ I.\n  A full-rank matrix returns n×0.\n\nExample:\n  Z = null([1, 2, 3; 2, 4, 6])    % 3×2" },
    HelpEntry { name: "orth", brief: "Orthonormal basis for the column space",
        detail: "Q = orth(A)\n  Columns of U from the SVD whose singular value is above\n  max(m, n) * eps * σ_max. Q is m×r and Q'*Q ≈ I.\n\nExample:\n  Q = orth([1, 2, 3; 2, 4, 6])    % 2×1" },
    HelpEntry { name: "pinv", brief: "Moore-Penrose pseudoinverse",
        detail: "B = pinv(A)\nB = pinv(A, tol)\n  A is m×n (a vector is treated as a column, a scalar stays a scalar).\n  B is n×m, and A*B*A ≈ A. Singular values at or below tol are zero.\n  Default tol is max(m, n) * eps * σ_max. pinv(0) is 0.\n\nExample:\n  A = [1, 2, 3; 4, 5, 6]\n  B = pinv(A)\n  norm(A * B * A - A, \"fro\")    % ~ 0" },
    HelpEntry { name: "fzero", brief: "Find a real root of f(x) = 0",
        detail: "fzero(f, x0)         — search outward from a scalar start\nfzero(f, [a, b])     — Brent on a bracket (f(a) and f(b) must differ in sign)\nfzero(f, x0, tol)    — absolute x tolerance (also stops within 2*eps*|x|)\n  f is a lambda or a function handle, f(x) → real scalar.\n  A scalar start expands the step by 1.6 (positive side first) until f\n  changes sign against f(x0). Default tol is 1e-12.\n\nExample:\n  fzero(@(x) x^2 - 2, 1)       % √2\n  fzero(@(x) cos(x), [0, 2])   % π/2" },
    HelpEntry { name: "optimset", brief: "Create or update optimization options",
        detail: "opts = optimset()\nopts = optimset('TolX', 1e-6, 'Display', 'off')\nopts = optimset(old, 'TolFun', 1e-8)\nopts = optimset(old, new)   — merge two option structs\n\nFields: TolX/StepTolerance, TolFun/FunctionTolerance,\nOptimalityTolerance, MaxIter, MaxFunEvals, Display, Jacobian,\nAlgorithm (lsq only). Used by fminsearch, lsqnonlin, lsqcurvefit." },
    HelpEntry { name: "optimget", brief: "Read one field from an optimset struct",
        detail: "v = optimget(opts, 'TolX')\nv = optimget(opts, 'TolX', default)\n\nReturns default when the field is missing or empty." },
    HelpEntry { name: "fminsearch", brief: "Derivative-free Nelder–Mead minimization",
        detail: "x = fminsearch(fun, x0)\n[x, fval, exitflag, output] = fminsearch(fun, x0, options)\n  fun — lambda or handle, fun(x) → real scalar\n  x0  — scalar or column vector of starting values\n\nDefaults (no options): TolX = TolFun = 1e-4,\nMaxIter = MaxFunEvals = 200*n.\n\nExample:\n  opts = optimset('Display', 'off');\n  fminsearch(@(x) (x-3)^2, 0, opts)" },
    HelpEntry { name: "lsqnonlin", brief: "Nonlinear least squares (TRR default, LM optional)",
        detail: "x = lsqnonlin(fun, x0)\n[x,resnorm,residual,exitflag,output,lambda,jacobian] = lsqnonlin(...)\n  fun — residual F(x); with Jacobian 'on': [F, J] = fun(x)\n  Default Algorithm: \"trust-region-reflective\" (Coleman-Li).\n  Also \"levenberg-marquardt\". Bounds: TRR reflects; LM projects.\n  Defaults: TolX/TolFun 1e-6, MaxIter 400, MaxFunEvals 100*n (TRR).\n\nExample:\n  lsqnonlin(@(p) model(p) - ydata, p0, [], [], optimset('Display','off'))" },
    HelpEntry { name: "lsqcurvefit", brief: "Fit a model curve to (xdata, ydata)",
        detail: "p = lsqcurvefit(fun, p0, xdata, ydata)\n[p,resnorm,residual,exitflag,output,lambda,jacobian] = lsqcurvefit(...)\n  fun — model(p, xdata) → vector same length as ydata\n\nSame algorithms as lsqnonlin (default trust-region-reflective).\n\nExample:\n  p = lsqcurvefit(@(p,t) p(1)*exp(-p(2)*t), [1;0.1], t, y)" },
    HelpEntry { name: "fliplr", brief: "Reverse the columns of a matrix",
        detail: "fliplr(A)\n  A vector is a row (size is [1, n]), so it is reversed.\n  An N×1 matrix has one column, so it is unchanged. A scalar is unchanged.\n\nExample:\n  fliplr([1, 2, 3])            % [3, 2, 1]\n  fliplr([1, 2, 3; 4, 5, 6])   % [3, 2, 1; 6, 5, 4]" },
    HelpEntry { name: "nextpow2", brief: "Next power of two, as an exponent",
        detail: "nextpow2(x)  — smallest integer p with 2^p >= |x|, elementwise\n  Complex input uses |z|. nextpow2(0) is 0. Inf stays Inf, NaN stays NaN.\n\nExample:\n  nextpow2(5)     % 3, because 2^3 = 8\n  nextpow2(0.1)   % -3" },
    HelpEntry { name: "diff", brief: "Difference between adjacent elements",
        detail: "diff(X)          — first difference\ndiff(X, n)       — repeat the difference n times (n = 0 returns X)\ndiff(X, n, dim)  — along dimension 1 (default) or 2\n  A vector, or a 1×N / N×1 matrix, differences along the vector and\n  keeps that orientation. A true matrix defaults to down each column.\n  The result is empty when the axis is shorter than n + 1.\n\nExample:\n  diff([1, 3, 6, 10])     % [2, 3, 4]\n  diff([1, 2; 4, 7])      % [3, 5]" },
    HelpEntry { name: "cumtrapz", brief: "Cumulative trapezoidal integral",
        detail: "cumtrapz(Y)\ncumtrapz(X, Y)\ncumtrapz(Y, dim)\ncumtrapz(X, Y, dim)\n  First sample along the integration axis is 0.\n  A scalar second argument is a dimension (1 or 2), not an x-axis.\n  A vector, or a 1×N / N×1 matrix, integrates along the vector and\n  keeps that orientation. A true matrix defaults to dimension 1\n  (down each column). dim 2 integrates along each row.\n\nExample:\n  cumtrapz([0, 1, 2, 1])          % [0, 0.5, 2, 3.5]\n  cumtrapz([0, 1, 2], [0, 1, 4])  % explicit x" },
    HelpEntry { name: "rng", brief: "Control the random number generator",
        detail: "rng(seed)            — same stream as seed(seed)\nrng(\"shuffle\")       — re-seed from OS entropy (same as seed())\nrng(\"default\")       — seed 0 (\"twister\" is the same; matches process startup)\nrng(seed, \"twister\") — only the twister generator is available\ns = rng()            — struct with Type \"twister\" and Seed\nrng(s)               — start again at that seed\n\n  Process startup / rng(\"default\") = seed 0 (MATLAB-like). Generator is\n  ChaCha12 (StdRng), not MATLAB MT19937 — Type still reports \"twister\" for\n  MATLAB-shaped structs. s does not remember how far the stream has been\n  drawn: rng(s) restarts at the seed, it does not resume mid-stream. After\n  rng(\"shuffle\"), Seed is NaN and rng(s) shuffles again.\n\nExample:\n  rng(1)\n  a = rand()\n  rng(1)\n  b = rand()     % a == b" },
    // Controls (additional)
    HelpEntry { name: "rk4", brief: "Fixed-step 4th-order Runge-Kutta ODE solver",
        detail: "rk4(f, y0, t)\n  f  — function f(t, y) → ydot (same convention as ode45); use @(t,y) ...\n  y0 — initial state (scalar or vector)\n  t  — uniformly spaced time vector\n\nReturns:\n  scalar y0 → Vector of states at each time step\n  vector y0 → nt×n matrix (time down rows, like ode45)\n\nExample:\n  f = @(t, y) -y\n  t = linspace(0, 5, 100)\n  y = rk4(f, 1.0, t)" },
    HelpEntry { name: "odeset", brief: "Options struct for ode45 / ode23",
        detail: "opts = odeset()\nopts = odeset('RelTol', 1e-6, 'AbsTol', 1e-8)\nopts = odeset('Events', @myevents)\n\nFields: RelTol, AbsTol, MaxStep, InitialStep, Refine, Events.\nEvent function: [value, isterminal, direction] = events(t, y)\n  or value = events(t, y) for all non-terminal crossings." },
    HelpEntry { name: "ode45", brief: "Adaptive Dormand–Prince 5(4) ODE solver",
        detail: "[t, y] = ode45(odefun, tspan, y0)\n[t, y, te, ye, ie] = ode45(odefun, tspan, y0, options)\n  odefun — @(t, y) ydot (column vector)\n  tspan  — [t0, tf] or output time grid\n  y0     — scalar or column initial state\n  y      — nt×n matrix (time down rows)\n\nDefaults: RelTol 1e-3, AbsTol 1e-6." },
    HelpEntry { name: "ode23", brief: "Adaptive Bogacki–Shampine 3(2) ODE solver",
        detail: "Same calling forms as ode45, with a lower-order embedded pair\n(faster, looser error control). Use ode45 when accuracy matters." },
    HelpEntry { name: "lyap", brief: "Solve the continuous Lyapunov equation  A*X + X*A' + Q = 0",
        detail: "lyap(A, Q)  — solves A*X + X*A' + Q = 0 for X\n  A — n×n real square matrix (must be stable: all eigenvalues have negative real part)\n  Q — n×n real symmetric positive semi-definite matrix\n\nUses Kronecker vectorization. Practical for n ≤ 50.\n\nExample:\n  A = [-1, 0; 0, -2]\n  Q = eye(2)\n  X = lyap(A, Q)" },
    HelpEntry { name: "gram", brief: "Controllability or observability Gramian",
        detail: "gram(A, B, \"c\")  — controllability Gramian: solve A*Wc + Wc*A' + B*B' = 0\ngram(A, C, \"o\")  — observability Gramian:  solve A'*Wo + Wo*A + C'*C = 0\n  Third argument is the string \"c\" or \"o\".\n\nEigenvalues of the Gramian indicate how controllable/observable each mode is.\nSolved via lyap().\n\nExample:\n  sys = ss(tf([1], [1, 2, 1]))\n  Wc  = gram(sys.A, sys.B, \"c\")" },
    HelpEntry { name: "care", brief: "Solve the Continuous Algebraic Riccati Equation",
        detail: "care(A, B, Q, R)  — solves A'*P + P*A - P*B*inv(R)*B'*P + Q = 0\n  A — n×n system matrix\n  B — n×m input matrix\n  Q — n×n state cost (positive semi-definite)\n  R — m×m input cost (positive definite)\n\nReturns P (the cost matrix). Optimal LQR gain: K = inv(R)*B'*P\n\nExample:\n  sys = ss(tf([1], [1, 0, 0]))\n  P = care(sys.A, sys.B, eye(2), 1)" },
    HelpEntry { name: "dare", brief: "Solve the Discrete Algebraic Riccati Equation",
        detail: "dare(A, B, Q, R)  — solves P = A'*P*A - A'*P*B*inv(R+B'*P*B)*B'*P*A + Q\n  A — n×n discrete-time system matrix\n  B — n×m input matrix\n  Q — n×n state cost (positive semi-definite)\n  R — m×m input cost (positive definite)\n\nReturns P. Optimal discrete LQR gain: K = inv(R + B'*P*B)*B'*P*A\n\nExample:\n  P = dare(Ad, Bd, eye(2), 1)" },
    HelpEntry { name: "place", brief: "Ackermann pole placement (SISO)",
        detail: "place(A, B, poles)  — state feedback gain K such that eig(A - B*K) = poles\n  A     — n×n system matrix\n  B     — n×1 input vector (SISO only)\n  poles — desired closed-loop pole locations (complex vector, length n)\n\nReturns K as a row vector. Uses Ackermann's formula.\n\nExample:\n  sys = ss(tf([1], [1, 0, 0]))\n  K   = place(sys.A, sys.B, [-1+j, -1-j])" },
    HelpEntry { name: "freqresp", brief: "Frequency response of a state-space system at given frequencies",
        detail: "freqresp(A, B, C, D, w)  — evaluate H(jω) at each frequency in w\n  A, B, C, D — state-space matrices (from ss())\n  w          — frequency vector (rad/s), e.g. logspace(-1, 2, 200)\n\nSISO: returns complex Vector (one value per frequency)\nMIMO: returns complex Matrix\n\nH(jω) = C*(jω*I - A)^-1*B + D\n\nExample:\n  sys = ss(tf([10], [1, 2, 10]))\n  w   = logspace(-1, 2, 200)\n  H   = freqresp(sys.A, sys.B, sys.C, sys.D, w)" },
    // Higher-order / meta
    HelpEntry { name: "arrayfun", brief: "Map a callable over every element of a vector",
        detail: "arrayfun(f, v)  — applies f to each element of v\n  f may be a lambda (@(x) ...), a function handle (@sin), or a user function.\n\nOutput rules:\n  All scalar outputs   → Vector\n  Equal-length vectors → Matrix (one row per input element)\n\nExample:\n  arrayfun(@(x) x^2, [1,2,3,4])  →  [1, 4, 9, 16]\n  arrayfun(@sin, linspace(0, pi, 5))" },
    HelpEntry { name: "parmap", brief: "Parallel map — applies a callable to each element across rayon worker threads",
        detail: "parmap(f, xs)  — like arrayfun, but parallel\nparmap(f, xs, \"sum\")  — the sum of the results instead (see help parsum)\n  f       — lambda (@(k) ...) or function handle (@my_trial)\n  xs      — 1-D vector or colon range\n\nOutput rules (decided from f's return; all trials must match):\n  All scalar/complex outputs       → Vector\n  All length-d Vector outputs      → (N, d) Matrix (per-call index = row)\n  All m×n Matrix outputs           → (m, n, N) Tensor3 (per-call index = page;\n                                     extract page k with result(:, :, k))\n\nFor compute-bound Monte Carlo / parameter sweeps. Uses the rayon thread pool\n(default size = nproc()); each task gets its own RNG so seed(N) + parmap is\ndeterministic across runs and the calling thread's master RNG stays untouched.\n\nPure-lambda denylist (hard-enforced):\n  The lambda body may NOT call clf, figure, plot, imagesc, quiver, fprintf,\n  savefig, saveanim, or seed/rng. Doing so produces a clear error naming\n  both parmap and the offending builtin.\n\nPath jail:\n  Each worker installs the caller's path jail and plot context for that\n  task and restores them afterwards. save, load, run, whos, sparameters,\n  cache enable, and cache add file are checked the same way inside parmap\n  as on the calling thread. With no jail (the REPL, rustlab run) those\n  paths are unchanged.\n\nError semantics: first failing trial cancels the parmap; the error message\nidentifies the trial index. Other trials may have already started.\n\nExample (Monte Carlo π — scalar output):\n  function p = pi_trial(k)\n    N = 1000000;\n    p = 4 * sum(rand(N,1).^2 + rand(N,1).^2 < 1) / N;\n  end\n  seed(42);\n  est = parmap(@pi_trial, 1:8);\n  print(mean(est))   → ~3.14159\n\nExample (per-row softmax — vector output → Matrix):\n  P = parmap(@(t) softmax(S(t, :)), 1:T);   % S is T×T → P is T×T\n\nExample (per-head attention — matrix output → Tensor3):\n  H = parmap(@(h) head_forward(X, h, Wq, Wk, Wv), 1:n_heads);\n  H1 = H(:, :, 1);   % first head's T×d_v matrix" },
    HelpEntry { name: "parsum", brief: "Parallel sum — parmap(f, xs, \"sum\") without packing the per-call results",
        detail: "parsum(f, xs)\nparmap(f, xs, \"sum\")   — same thing\n  f   — lambda or function handle\n  xs  — 1-D vector or colon range\n\nReturns the sum of f(x) over xs. Results are added while workers run, so the\nB per-call results are never packed into a B × n matrix. Every call must return\nthe same shape (scalar, complex, vector, matrix, or tensor3); the result has\nthat shape. A shape mismatch errors and names both trials. Empty xs → 0.\n\nAddition order (fixed, documented):\n  S(lo, hi) = S(lo, mid) + S(mid, hi),  mid = lo + ceil((hi - lo) / 2)\n  earlier trials on the left, one trial per leaf. 8 trials:\n  ((r1 + r2) + (r3 + r4)) + ((r5 + r6) + (r7 + r8))\nThe tree depends only on the trial count, so the result is bit-identical\nacross runs and thread counts. It can differ from sum(parmap(f, xs)) in the\nlast digits (that sum adds in another order).\n\nSeeds, the pure-lambda denylist, the path jail, and the plot context are the\nsame as parmap. If several trials fail, the earliest one's error is reported.\n\nExample:\n  parsum(@(k) k^2, 1:10)   → 385\n  g = parmap(@(b) grad(W(b, :)), 1:8, \"sum\") / 8;" },
    HelpEntry { name: "nproc", brief: "Number of logical CPUs available to the process",
        detail: "nproc()  — returns std::thread::available_parallelism()\n  This is the same number the rayon global pool (and parmap) uses.\n  On Linux respects cgroup CPU quotas; on macOS reports total cores; on\n  Windows reports active processor count.\n\nExample:\n  print(sprintf(\"running on %d threads\", nproc()))" },
    HelpEntry { name: "feval", brief: "Call a function by string name",
        detail: "feval(\"name\", arg1, arg2, ...)  — invoke any builtin or user function by name\n  Useful for dynamic/generic dispatch.\n\nExample:\n  feval(\"sin\", pi/2)   →  1.0\n  feval(\"my_fn\", x)" },
    // Profiling
    HelpEntry { name: "profile", brief: "Enable in-script call profiling",
        detail: "profile(fn1, fn2, ...)  — report only the named functions\nprofile()              — report every call\n\nNested calls (inside user functions, arrayfun callbacks) get their own rows.\nColumns: Calls, Total (inclusive ms), Self (ms excluding profiled children),\nAvg, In/Out KB, Mbit/s.\nIn/Out are stored bytes (8 per real element, 16 per complex element).\nA function row counts its arguments and its return value. [matmul] and\n(with --profile=ops) each operator row and [transpose] count the operands\nand the result the same way, so Mbit/s is that operation's throughput.\n[index] and [index-assign] time the subscript and leave In/Out at 0.\nPseudo-rows: [top-level] (time outside any call; Self sums to wall time),\n[matmul] (A * B, including A' * B), and with --profile=ops:\n[+] [.*] ... [transpose] [index] [index-assign].\nparmap:<name> rows are CPU time summed across workers (not in TOTAL).\n\nA final report is printed to stderr on script exit.\nFrom the shell: rustlab run --profile script.rlab   (or --profile=ops)" },
    HelpEntry { name: "profile_report", brief: "Print the accumulated profiling table to stderr",
        detail: "profile_report()  — prints the profiling table at this point in the script\n  and starts a fresh one. Useful for mid-script snapshots.\n  A final report is always printed automatically at script exit when profiling is active.\n  See `help profile` for the columns and the bracketed rows." },
    // Persistent function-result cache
    HelpEntry { name: "cache", brief: "Skip recomputes — persistent function-result cache that survives restarts",
        detail: "cache enable [path]               — open or create a cache store\n\
                 cache off / cache disable         — close the active store\n\
                 cache add file <path>             — source a .rlab file and register its\n                                     functions as cacheable\n\
                 cache add function name[, ...]    — register one or more already-defined\n                                     functions for caching\n\
                 cache remove function name        — drop a function from scope (keeps DB rows)\n\
                 cache status                      — print store path, scope, and counters\n\
                 cache list [limit=N]              — print stored entries with fn name + load status:\n                                       loaded             — current body matches a cached entry_id\n                                       loaded (variant)   — fn is defined but cached row is from an older body\n                                       not loaded         — function name not defined in this session\n                                       <unknown>          — pre-metadata row from an older binary\n\
                 cache clear                       — wipe every entry in the active store\n\
                 cache prune [older=DUR] [max_size=BYTES]\n                                  — drop old/oversized entries\n\
                 cache \"path\"                      — sugar for `cache enable \"path\"`\n\n\
                 Bareword paths must contain a `.` or `/` to be recognised as paths\n\
                 (so a typo like `cache list` errors loudly instead of silently opening\n\
                 a new store file called `list`). Quoted strings are always paths.\n\n\
                 With no path, `cache enable` uses .rustlab/cache.db relative to CWD.\n\
                 `[cache] enabled` / `--cache` set only the starting preference.\n\
                 An explicit `cache enable` / `cache enable \"path\"` / `cache \"path\"`\n\
                 opens the store everywhere (scripts, notebooks, piped stdin, REPL)\n\
                 and prints `cache: active (<path>)`. `cache off` / `cache disable`\n\
                 closes it even when the rc default is on. Only `--no-cache` blocks\n\
                 enable (then `cache enable` prints `cache: disabled` and creates\n\
                 no file). Precedence: --no-cache > enable/disable > --cache/rc >\n\
                 default off.\n\
                 Once a store is open, every call to an in-scope user function consults\n\
                 the cache; misses with serialisable results are stored, and matching\n\
                 future calls return the stored value without recomputing.\n\n\
                 Purity contract: cached functions may not call impure builtins (plot,\n\
                 clock, file/network I/O, TTY, widgets, rng(\"shuffle\")/seed() entropy)\n\
                 or reference unbound symbols. RNG draws (rand/randn/…) are cacheable:\n\
                 the key includes incoming RNG state; exit state is restored on a hit.\n\
                 Self-seeding bodies omit incoming state from the key. A run-time probe\n\
                 catches impure calls reached through helpers. `cache add file`\n\
                 hard-errors on free variables; impure helpers in the file are silently\n\
                 skipped (still installed, just not cache-routed).\n\n\
                 Outside a script, inspect/manage the store with:\n  \
                 rustlab cache status [--store PATH]\n  \
                 rustlab cache list [--store PATH] [--limit N]\n  \
                 rustlab cache prune [--older-than DUR] [--max-size BYTES]\n  \
                 rustlab cache clear [--store PATH]\n\n\
                 Plan: dev/plans/persistent_function_cache.md" },
    // Streaming DSP
    HelpEntry { name: "state_init", brief: "Allocate a FIR history buffer of n zeros",
        detail: "state_init(n)  — allocate FIR state for a filter with n+1 taps\n  n = length(h) - 1  where h is the coefficient vector\n\nReturns an opaque fir_state handle. Pass it to filter_stream each frame.\nTwo independent handles allow stereo (or any multi-channel) processing\nwith no shared state.\n\nExample:\n  h  = firpm(64, [0, 0.04, 0.05, 1.0], [1, 1, 0, 0])\n  st = state_init(length(h) - 1)" },
    HelpEntry { name: "filter_stream", brief: "Overlap-save FIR filtering — one frame at a time",
        detail: "filter_stream(frame, h, state)  →  [output_frame, state]\n  frame  — input samples (Vector, length N)\n  h      — FIR coefficients (Vector, length M)\n  state  — fir_state handle from state_init(length(h)-1)\n\nReturns a Tuple: output frame (length N) and the updated state handle.\nThe state is mutated in place — no heap reallocation per frame.\nOutput matches convolve(full_signal, h) to within floating-point precision.\n\nRun with external audio bridge:\n  sox -d -t raw -r 44100 -e float -b 32 -c 1 - \\\n    | rustlab run filter.rlab \\\n    | sox -t raw -r 44100 -e float -b 32 -c 1 - -d\n\nExample:\n  [out, st] = filter_stream(frame, h, st)" },
    HelpEntry { name: "pwelch_stream_init", brief: "Initialise a streaming-pwelch state",
        detail: "pwelch_stream_init(fs, window, noverlap, nfft)\npwelch_stream_init(fs, window, noverlap, nfft, ema_alpha)\n\nDefault (no ema_alpha) is a *cumulative* running average — converges\nin distribution to the batch pwelch_psd as frames accumulate. The\noptional ema_alpha ∈ (0, 1] switches to an exponential moving average\nthat tracks non-stationary signals (responsive but doesn't converge).\n\nExample:\n  st = pwelch_stream_init(48000, window(\"hann\", 256), 128, 256)\n  st = pwelch_stream_init(48000, window(\"hann\", 256), 128, 256, 0.1)  % EMA" },
    HelpEntry { name: "pwelch_stream", brief: "Streaming Welch PSD — one frame at a time",
        detail: "pwelch_stream(frame, state)  →  [Pxx, state]\n  frame — Vector of new samples\n  state — handle from pwelch_stream_init\n\nReturns the current PSD estimate (empty until the first complete\nsegment lands). State is updated in place — re-bind via destructuring.\n\nExample:\n  [Pxx, st] = pwelch_stream(frame, st);" },
    HelpEntry { name: "stft_stream_init", brief: "Initialise a streaming-STFT state",
        detail: "stft_stream_init(fs, window, noverlap, nfft)\nstft_stream_init(fs, window, noverlap, nfft, sided)\n\nDefault sided = \"onesided\" (n_eff/2 + 1 freq bins). Pass \"twosided\" to\nget every bin; \"auto\" is treated as one-sided here since streaming\nneeds a fixed row count at init time.\n\nExample:\n  st = stft_stream_init(48000, window(\"hann\", 1024), 512, 1024)" },
    HelpEntry { name: "stft_stream", brief: "Streaming STFT — emits new columns per frame",
        detail: "stft_stream(frame, state)  →  [S_cols, state]\n  frame — Vector of new samples\n  state — handle from stft_stream_init\n\nReturns a complex matrix holding any new spectrogram columns produced\nby the frame. When no segment boundary has been crossed, returns\nn_freqs × 0 so the caller can always read size(S_cols, 1) for the\nfrequency-bin count.\n\nExample:\n  [S, st] = stft_stream(frame, st);\n  if size(S, 2) > 0; plot_update_heatmap(fig, 1, abs(S)); end" },
    HelpEntry { name: "waterfall_stream_init", brief: "Initialise a streaming-waterfall state",
        detail: "waterfall_stream_init(fs, window, noverlap, nfft, time_history)\nwaterfall_stream_init(fs, window, noverlap, nfft, time_history, vmin_db, vmax_db)\nwaterfall_stream_init(fs, window, noverlap, nfft, time_history, vmin_db, vmax_db, colormap, smooth_frames, update_every)\n\n  time_history  — seconds of scroll-back history visible in the heatmap\n  vmin_db       — colour-clip floor and top-panel y-axis floor (default -100)\n  vmax_db       — colour-clip ceiling and top-panel y-axis ceiling (default 0)\n  colormap      — \"viridis\", \"jet\", \"hot\", \"gray\" (default \"viridis\")\n  smooth_frames — rolling average for the top-panel spectrum (default 1 = none)\n  update_every  — redraw every N audio frames (default 4)\n\nReturns a streaming state used by waterfall_stream. Always one-sided.\n\nExample:\n  st = waterfall_stream_init(44100, window(\"hann\", 1024), 512, 1024, 5.0)" },
    HelpEntry { name: "waterfall_stream", brief: "Streaming frequency waterfall — top spectrum + downward heatmap",
        detail: "waterfall_stream(samples, fig, state)  →  [fig, state]\n  samples — Vector of new samples (one audio_read frame)\n  fig     — 2-row live figure (figure_live(2, 1))\n  state   — handle from waterfall_stream_init\n\nCombined-call streaming waterfall: pushes samples into the state,\nthen — once update_every ticks have elapsed — refreshes panel 1\n(current spectrum line plot) and panel 2 (downward-scrolling history\nheatmap, newest row at the top) in one atomic redraw. Panel labels,\nlimits and axis units are set on the first redraw.\n\nExample:\n  sr = 44100; nfft = 1024; noverlap = 512;\n  st  = waterfall_stream_init(sr, window(\"hann\", nfft), noverlap, nfft, 5.0);\n  fig = figure_live(2, 1);\n  adc = audio_in(sr, 1024);\n  while true\n      samples = audio_read(adc);\n      [fig, st] = waterfall_stream(samples, fig, st);\n  end" },
    HelpEntry { name: "cwt_stream_init", brief: "Initialise a streaming-CWT state",
        detail: "cwt_stream_init(fs, n_samples)\ncwt_stream_init(fs, n_samples, n_scales | scales_vector)\n\nFixed-length sliding-window state. Each cwt_stream() call recomputes\nthe CWT over the latest n_samples. Default n_scales = 64 log-spaced.\nEdge effects on the rightmost columns are not trimmed.\n\nExample:\n  st = cwt_stream_init(48000, 2048)\n  st = cwt_stream_init(48000, 2048, 32)" },
    HelpEntry { name: "cwt_stream", brief: "Streaming CWT — sliding-window scalogram input",
        detail: "cwt_stream(frame, state)  →  [W, state]\n  frame — Vector of new samples\n  state — handle from cwt_stream_init\n\nPushes samples into a fixed-length ring buffer (oldest drop off the\nfront) and returns the CWT of the current window. Empty until the\nbuffer first fills.\n\nExample:\n  [W, st] = cwt_stream(frame, st);" },
    // Audio I/O
    HelpEntry { name: "audio_in", brief: "Create a stdin PCM input handle",
        detail: "audio_in(sr, n)  — metadata handle for reading audio from stdin\n  sr — sample rate in Hz (e.g. 44100.0)\n  n  — frame size in samples (e.g. 256)\n\nOpens no hardware. audio_read(adc) reads n × 4 bytes of f32-LE PCM\nfrom stdin and blocks until the full frame arrives.\n\nExample:\n  adc = audio_in(44100.0, 256)" },
    HelpEntry { name: "audio_out", brief: "Create a stdout PCM output handle",
        detail: "audio_out(sr, n)  — metadata handle for writing audio to stdout\n  sr — sample rate in Hz\n  n  — frame size in samples\n\nOpens no hardware. audio_write(dac, frame) writes n × 4 bytes of f32-LE PCM\nto stdout (real part only).\n\nExample:\n  dac = audio_out(44100.0, 256)" },
    HelpEntry { name: "audio_read", brief: "Read one frame of f32-LE PCM from stdin",
        detail: "audio_read(adc)  — blocking read of one frame from stdin\n  adc — audio_in handle\n\nBlocks until the full frame is available. Returns a real-valued Vector.\nIf stdin closes, raises a runtime error and the script exits cleanly.\n\nExample:\n  frame = audio_read(adc)" },
    HelpEntry { name: "audio_write", brief: "Write one frame of f32-LE PCM to stdout",
        detail: "audio_write(dac, frame)  — write one frame to stdout\n  dac   — audio_out handle\n  frame — Vector of samples (real part written as f32-LE)\n\nFlushes stdout after each frame so the downstream consumer receives\ndata promptly.\n\nExample:\n  audio_write(dac, out)" },
    // Live plotting
    HelpEntry { name: "figure_live", brief: "Open a persistent live terminal plot",
        detail: "figure_live(rows, cols)  — create a live figure with rows × cols panels\n  rows, cols — grid dimensions\n\nKeeps the alternate screen open across multiple draw calls.\nErrors if stdout is not a real tty.\n\nExample:\n  fig = figure_live(2, 1)" },
    HelpEntry { name: "plot_update", brief: "Update panel data (no immediate redraw)",
        detail: "plot_update(fig, panel, y)      — auto x-axis (1..N)\nplot_update(fig, panel, x, y)  — explicit x-axis\n  panel — 1-based index\n\nCall figure_draw(fig) after updating all panels for one atomic refresh.\n\nExample:\n  plot_update(fig, 1, frame)\n  plot_update(fig, 2, freqs, mag2db(X))" },
    HelpEntry { name: "plot_update_heatmap", brief: "Update heatmap data on a live panel",
        detail: "plot_update_heatmap(fig, panel, matrix)\nplot_update_heatmap(fig, panel, matrix, colormap)\nplot_update_heatmap(fig, panel, matrix, colormap, vmin, vmax)\n  panel — 1-based index\n  matrix — real-valued display matrix (rows = vertical axis, cols = horizontal)\n  colormap — default \"viridis\"\n  vmin, vmax — colour-normalisation range\n\nDrives both the ratatui live figure and the rustlab-viewer over the\nexisting PanelHeatmap wire path. Pairs with stft_stream / cwt_stream for\nrealtime spectrograms / scalograms; set axes via plot_limits.\n\nExample:\n  [S, st] = stft_stream(frame, st);\n  if size(S, 2) > 0\n    S_db = 20*log10(abs(S) + 1e-12);\n    plot_update_heatmap(fig, 1, S_db, \"viridis\", -80, 0);\n    figure_draw(fig);\n  end" },
    HelpEntry { name: "plot_labels", brief: "Set title and axis labels on a live panel",
        detail: "plot_labels(fig, panel, title, xlabel, ylabel)\n  panel — 1-based index\n\nLabels persist across redraws. Set once after figure_live().\n\nExample:\n  plot_labels(fig, 1, \"Spectrum\", \"Frequency (Hz)\", \"Magnitude (dB)\")" },
    HelpEntry { name: "plot_limits", brief: "Set fixed axis limits on a live panel",
        detail: "plot_limits(fig, panel, xlim, ylim)\n  panel — 1-based index\n  xlim, ylim — [lo, hi] vectors\n\nExample:\n  plot_limits(fig, 1, [0, 22050], [-120, 0])" },
    HelpEntry { name: "figure_draw", brief: "Redraw all panels to the terminal",
        detail: "figure_draw(fig)  — one atomic screen refresh\n\nCall after all plot_update calls to avoid partial-state flicker.\n\nExample:\n  figure_draw(fig)" },
    HelpEntry { name: "figure_close", brief: "Close live figure and restore terminal",
        detail: "figure_close(fig)  — drop live figure, restore normal terminal\n\nAlso fires automatically on script end or Ctrl-C via Drop.\n\nExample:\n  figure_close(fig)" },
    HelpEntry { name: "mag2db", brief: "Convert magnitude to dB: 20·log10(|X|)",
        detail: "mag2db(X)  — element-wise, floored at −200 dB (1e-10 floor)\n  X — scalar, complex, vector, or matrix\n\nExamples:\n  mag2db(1.0)         % 0 dB\n  mag2db(0.0)         % -200 dB\n  mag2db(fft(frame))  % spectrum in dB" },
    // Cell / string arrays
    HelpEntry { name: "iscell", brief: "True if argument is a string array",
        detail: "iscell(x) — returns true if x is a string array ({...}), false otherwise\n\nExamples:\n  iscell({'a', 'b'})  % true\n  iscell([1, 2])      % false" },
    // Sparse
    HelpEntry { name: "sparse", brief: "Build sparse matrix or convert dense→sparse",
        detail: "sparse(I, J, V, m, n)  — build m×n sparse matrix from 1-based row/col/value vectors\nsparse(A)              — convert dense matrix/vector to sparse (drops exact zeros)\n\nDuplicate (i,j) entries are summed.\n\nExamples:\n  S = sparse([1,2,3], [1,2,3], [10,20,30], 3, 3)\n  S2 = sparse(eye(3))" },
    HelpEntry { name: "sparsevec", brief: "Build sparse vector from indices and values",
        detail: "sparsevec(I, V, n)  — build sparse vector of length n\n  I — 1-based index vector\n  V — value vector (same length as I)\n  n — total length\n\nExample:\n  sv = sparsevec([1, 5, 9], [1.0, -2.0, 3.0], 10)" },
    HelpEntry { name: "speye", brief: "Sparse identity matrix",
        detail: "speye(n)  — n×n sparse identity matrix (nnz = n)\n\nExample:\n  I5 = speye(5)" },
    HelpEntry { name: "spzeros", brief: "All-zero sparse matrix",
        detail: "spzeros(m, n)  — m×n sparse matrix with no stored entries\n\nExample:\n  Z = spzeros(100, 100)" },
    HelpEntry { name: "nnz", brief: "Number of non-zero entries",
        detail: "nnz(S)  — number of stored non-zero entries\n  For dense inputs, returns numel.\n\nExample:\n  nnz(speye(5))  → 5" },
    HelpEntry { name: "issparse", brief: "Test if value is sparse",
        detail: "issparse(x)  — returns 1 if x is a sparse vector or matrix, 0 otherwise\n\nExample:\n  issparse(speye(3))  → 1\n  issparse(eye(3))    → 0" },
    HelpEntry { name: "full", brief: "Convert sparse to dense",
        detail: "full(S)  — convert sparse vector/matrix to dense\n  Dense inputs pass through unchanged.\n\nExample:\n  D = full(speye(3))  → 3×3 identity matrix" },
    HelpEntry { name: "nonzeros", brief: "Extract non-zero values from sparse",
        detail: "nonzeros(S)  — return a vector of the stored non-zero values (in storage order)\n\nExample:\n  nonzeros(speye(3))  → [1, 1, 1]" },
    HelpEntry { name: "find", brief: "Find non-zero element positions (nargout-aware)",
        detail: "find(v)            — dense vector → 1-based element indices\nfind(M)            — dense matrix → 1-based column-major linear indices\n[I, V] = find(v)   — indices + values\n[I, J] = find(M)   — row + column subscripts (column-major order)\n[I, J, V] = find(M) — adds the nonzero values\nfind(S)            — sparse vector → tuple [I, V]\nfind(S)            — sparse matrix → tuple [I, J, V]\n\nDense matrix linear indexing follows the octave/matlab convention:\nelement M(i, j) sits at linear index (j - 1) * nrows + i.\n\nExamples:\n  find([0, 5, 0, -3])      → [2, 4]\n  find([0, 2; 3, 0])       → [2, 3]\n  [I, J] = find([0, 2; 3, 0])     % I=[2,1], J=[1,2]\n  [I, J, V] = find([0, 2; 3, 0])  % adds V=[3, 2]" },
    HelpEntry { name: "spsolve", brief: "Solve sparse linear system  A*x = b",
        detail: "spsolve(A, b)\nspsolve(A, b, mode)\nspsolve(A, b, mode, ordering)\n  A        — sparse or dense square matrix\n  b        — right-hand side vector\n  mode     — \"auto\" (default), \"cholesky\", or \"lu\"\n  ordering — \"auto\" (default), \"identity\" (alias \"natural\"), \"amd\", or \"nd\"\n\nDispatch (\"auto\" is also what sparse A \\ b runs):\n  \"auto\"     — 1. Hermitian with a positive real diagonal → sparse Cholesky.\n              2. Otherwise remove the rows whose only nonzero is the\n                 diagonal (pin_dirichlet rows): x(k) = b(k) / A(k, k).\n                 If the rest is Hermitian → sparse Cholesky on it.\n              3. Otherwise, or on a non-positive pivot → sparse LU.\n  \"cholesky\" — steps 1 and 2 only; errors if A (or the rest) is not\n              Hermitian positive definite.\n  \"lu\"       — sparse LU on the whole matrix.\n\nThe result is an n×1 column, as MATLAB's \\ returns (a 1×1 system gives\na scalar). Before 0.3.86 it was a 1-D vector: drop any x' / x.' /\ntranspose(x) that turned it into a column.\n\nOrdering:\n  \"auto\"     — nested dissection or natural, whichever predicts the\n              smaller factor (Cholesky and LU; the matrix's hint is\n              not consulted).\n  \"identity\" — natural ordering. No fill on a band, heavy on 3-D grids.\n  \"amd\"      — basic minimum degree; O(n^2), slow past ~1e4 unknowns.\n  \"nd\"       — nested dissection (level-set bisection).\n\nBoth paths stay sparse end-to-end. Dense Value::Matrix input still uses\nthe legacy dense Gaussian elimination.\n\nExamples:\n  x = spsolve(speye(3), [1, 2, 3])\n  L = -1 * laplacian_2d(50, 50);\n  x = spsolve(L, ones(2500, 1));                          % auto: Cholesky\n  x = spsolve(L, ones(2500, 1), \"cholesky\");              % explicit mode, auto ordering\n  x = spsolve(L, ones(2500, 1), \"cholesky\", \"amd\");       % force AMD reordering\n\n  A = [1, 2; 2, 1];                                       % indefinite\n  x = spsolve(sparse(A), [1; 1]);                         % auto routes through LU\n  x = spsolve(sparse(A), [1; 1], \"lu\");                   % explicit\n\nWarning: when shaping a complex RHS, b = src(:)' CONJUGATES src\n(postfix ' is the conjugate transpose) — the solve succeeds and the\nanswer is quietly wrong. Use b = src(:).' instead." },
    HelpEntry { name: "chol", brief: "Cholesky factor R (MATLAB): R'*R = A, [R, p], [R, p, P]",
        detail: "R = chol(A)                 — upper factor, R' * R = A (sparse A → sparse R)\nL = chol(A, \"lower\")        — lower factor, L * L' = A, from the lower triangle\n[R, p] = chol(A)            — no error: p = 0, or the 1-based pivot that failed\n[R, p, P] = chol(S)         — sparse S: R' * R = P' * S * P (fill-reducing P)\n[R, p, q] = chol(S, \"vector\") — q is a 1×n row: R' * R = S(q, q)\n[R, p, P] = chol(S, ordering) — ordering \"auto\" | \"nd\" | \"amd\" | \"natural\"\n\n  Options combine in any order: chol(S, \"lower\", \"vector\").\n  Only the chosen triangle is read; symmetry is not checked (MATLAB).\n  Complex Hermitian positive definite A works; a diagonal entry that is\n  not real fails that pivot. chol(4) is 2.\n\n  One output errors when A is not positive definite. With p, a dense R is\n  the leading (p-1)×(p-1) factor; a sparse R is (p-1)×n and R'*R matches\n  A on the first p-1 rows and columns.\n\n  R = chol(S) and [R, p] = chol(S) keep S's own order (MATLAB), which can\n  fill in heavily on 2-D/3-D grids; ask for P to get the reordered factor.\n  R \\ b and R' \\ b are triangular solves; R' \\ b does not form R'.\n  [R, p, P] needs a sparse matrix.\n  For a pin_dirichlet operator use A \\ b or decomposition(A).\n\n  Changed in 0.3.88: sparse chol(S) used to return a factor handle for\n  solve(F, b). Replace F = chol(S); x = solve(F, b) with\n    x = S \\ b\n    dS = decomposition(S, \"chol\"); x = dS \\ b      % factor once, solve many\n    [R, p, P] = chol(S); x = P * (R \\ (R' \\ (P' * b)))\n\nExample:\n  S = -1 * laplacian_2d(30, 30); b = ones(900, 1);\n  [R, p, P] = chol(S);\n  x = P * (R \\ (R' \\ (P' * b)));   % same as S \\ b\n  [R, p] = chol(S - 10 * speye(900))    % p > 0, no error" },
    HelpEntry { name: "decomposition", brief: "Factor once, solve with dA \\ b (MATLAB decomposition)",
        detail: "dA = decomposition(A)\ndA = decomposition(A, type)\ndA = decomposition(A, \"chol\", \"lower\")\nx = dA \\ b\n  type — \"auto\" (default: what A \\ b would use), \"chol\", \"lu\", or \"qr\"\n         (\"qr\" dense only; auto for a rectangular dense A)\n\n  Factors A once; every dA \\ b reuses the factor. b may have several\n  columns; one column gives an n×1 result. A real factor takes a complex\n  b. b / dA works for a \"chol\" decomposition. solve(dA, b) = dA \\ b.\n\n  dA.Type       — \"chol\", \"lu\", \"qr\", \"triangular\", or \"diagonal\"\n  dA.MatrixSize — [m, n]\n\n  Sparse \"auto\" is sparse \\'s path, including pin_dirichlet operators\n  (Type \"chol\"). \"chol\" reads one triangle (upper by default) and errors\n  when A is not positive definite. This replaces the 0.3.87 sparse\n  chol(S) handle.\n\nExample:\n  L = -1 * laplacian_2d(100, 100);\n  dL = decomposition(L, \"chol\");\n  for k = 1:50\n    v = dL \\ randn(10000, 1);       % per-frame solve\n  end" },
    HelpEntry { name: "lu", brief: "LU factorization: sparse factor, or dense [L, U, P]",
        detail: "F = lu(A)                 — sparse A: opaque factor for solve(F, b)\nF = lu(A, ordering)       — ordering \"auto\" | \"identity\" | \"amd\" | \"nd\" (sparse only)\n[L, U] = lu(A)            — dense: L*U = A, permutation absorbed into L\n[L, U, P] = lu(A)         — dense: P*A = L*U, L unit lower, U upper\n[L, U, p] = lu(A, \"vector\") — p is a 1×n row and A(p, :) = L*U\n\n  A sparse matrix still returns a factor handle (partial pivoting,\n  threshold 0.1), including indefinite, non-Hermitian, and complex A.\n  Real-only sparse A uses the f64 path. Asking for [L, U, P] of a sparse\n  matrix is an error; use lu(full(A)).\n  A dense matrix does not return a factor handle. One output is an error\n  that points at [L, U] or [L, U, P].\n\nExample:\n  A = sparse([1+j, 2; 3, 4-j]);\n  F = lu(A);\n  x1 = solve(F, [1; j]);\n  [L, U, P] = lu([1, 2; 3, 4]);" },
    HelpEntry { name: "solve", brief: "Back-solve through an lu(S) handle or a decomposition",
        detail: "x = solve(F, b)  — apply factor F to right-hand side b\n\n  F is a sparse LU handle from lu(S), or a decomposition (then solve(F, b)\n  is F \\ b). b must match the dimension of the factored matrix. An lu\n  handle with a real factor refuses a complex b (A \\ b, spsolve, and\n  decomposition split it into two real solves instead) and returns a\n  1-D vector.\n\n  Since 0.3.88 chol(S) returns the sparse factor R, not a handle, and\n  solve(R, b) errors. Use S \\ b, decomposition(S, \"chol\"), or\n  [R, p, P] = chol(S); x = P * (R \\ (R' \\ (P' * b))).\n\nExample:\n  L = -1 * laplacian_2d(50, 50);\n  F = lu(L);\n  x = solve(F, ones(2500, 1));      % single solve\n  x2 = solve(F, randn(2500, 1));    % cheap second solve" },
    HelpEntry { name: "pcg", brief: "Preconditioned conjugate gradients (MATLAB pcg)",
        detail: "x = pcg(A, b)\nx = pcg(A, b, tol, maxit, M1, M2, x0)\n[x, flag, relres, iter, resvec] = pcg(...)\n  A      — square matrix (sparse or dense), or a handle afun(x) = A*x\n  b      — column of length n\n  tol    — relative tolerance, default 1e-6 (clamped to [eps, 1-eps])\n  maxit  — iteration limit, default min(n, 20)\n  M1, M2 — preconditioner M = M1*M2, applied as M2 \\ (M1 \\ r). Matrices\n           (triangular / diagonal ones are solved by substitution, others\n           are factored once) or handles mfun(r) = M \\ r\n  x0     — initial guess, default zeros\n  []     — any argument: take the default\n\nPreconditioned conjugate gradients for Hermitian positive definite A,\nas MATLAB's pcg. Iterative: accurate to tol, not to roundoff (A \\ b is\nthe direct solve). x is an n×1 column.\n\nflag: 0 converged, 1 maxit reached, 2 preconditioner solve not finite,\n      3 stagnated, 4 a scalar became 0/Inf or p'*A*p <= 0 (indefinite A)\nrelres = norm(b - A*x) / norm(b); iter = iteration of the returned x\n(the best iterate when flag ≠ 0); resvec = residual norms, (iter+1)×1.\n\nWith fewer than two outputs pcg prints \"pcg converged at iteration N ...\"\n(stdout) or a \"warning: pcg stopped at iteration N ...\" (stderr).\nAsking for flag prints nothing.\n\nA is not checked for symmetry. A pin_dirichlet operator is not symmetric;\nuse A \\ b for it.\n\nExamples:\n  A = -1 * laplacian_3d(30, 30, 30); b = ones(27000, 1);\n  [x, flag, relres, iter] = pcg(A, b, 1e-8, 500);\n  L = ichol(A);\n  [x, flag, relres, iter] = pcg(A, b, 1e-8, 500, L, L');   % fewer iterations\n  [x, flag] = pcg(@(v) A * v, b, 1e-8, 500, @(r) r / 6); % handles" },
    HelpEntry { name: "ichol", brief: "Incomplete Cholesky factor (MATLAB ichol)",
        detail: "L = ichol(A)\nL = ichol(A, opts)\n\nIncomplete Cholesky factor of a sparse Hermitian positive definite A:\nsparse lower L with L*L' ≈ A, for pcg(A, b, tol, maxit, L, L').\nReads only the lower triangle. A must be sparse.\n\nopts (a struct; unknown fields are an error):\n  type     — \"nofill\" (IC(0), default: pattern of tril(A)) or \"ict\"\n  droptol  — \"ict\": drop L(i,j) when |L(i,j)| < droptol*norm(A(j:end,j),1);\n             0 (default) keeps everything = the full Cholesky factor\n  michol   — \"on\": modified IC, dropped entries go to the diagonal so\n             L*L'*e = A*e (real A only). Default \"off\"\n  diagcomp — factor A + diagcomp*diag(diag(A)). Default 0\n  shape    — \"lower\" (default) or \"upper\" (R = L', R'*R ≈ A)\n\nA pivot that is not real positive is an error (\"nonpositive pivot\");\ntry diagcomp > 0 or michol = \"on\".\n\nExamples:\n  A = -1 * laplacian_2d(100, 100);\n  L = ichol(A);\n  L = ichol(A, struct(\"type\", \"ict\", \"droptol\", 1e-3));\n  L = ichol(A, struct(\"michol\", \"on\"));\n  [x, flag] = pcg(A, ones(10000, 1), 1e-8, 500, L, L');" },
    HelpEntry { name: "spdiags", brief: "Build sparse matrix from diagonals",
        detail: "spdiags(V, D, m, n)  — place diagonals into an m×n sparse matrix\n  V — vector (single diag) or matrix (one column per diag)\n  D — scalar or vector of offsets (0=main, >0 super, <0 sub)\n\nExamples:\n  S = spdiags([1,2,3], 0, 3, 3)   — diagonal\n  T = spdiags([-ones(5,1), 2*ones(5,1), -ones(5,1)], [-1,0,1], 5, 5)" },
    HelpEntry { name: "sprand", brief: "Random sparse matrix with given density",
        detail: "sprand(m, n, density)  — m×n sparse matrix with ~density*m*n non-zeros\n  Values are uniform in [0, 1). Density must be in [0, 1].\n\nExample:\n  S = sprand(100, 100, 0.05)  → ~500 non-zeros" },
    HelpEntry { name: "pin_dirichlet", brief: "Pin Dirichlet boundary values into a linear system",
        detail: "[A, b] = pin_dirichlet(A, b, mask_or_indices, values)\n[A, b] = pin_dirichlet(..., \"scale\", s)\n\n  For each pinned cell k: row k of A becomes d_k on the diagonal\n  (everything else 0) and b(k) = d_k * value, so A \\ b or\n  spsolve(A, b) reproduces the boundary potential. Columns are left in\n  place, so A is not symmetric; \\ and spsolve set the pinned unknowns\n  to b(k)/d_k exactly and solve the rest by sparse Cholesky. chol(A)\n  does not; use \\ or spsolve.\n  d_k defaults to |A(k,k)| (\"scale\", \"auto\"; else the row max, else 1),\n  so the pinned row keeps the LU pivot when the stencil is eps/h^2\n  and the pinned values stay exact at small h. \"scale\", s uses\n  d_k = s; \"scale\", 1 is the identity row of 0.3.68.\n  If you rewrite b on pinned rows after pinning (e.g. b(k) = 1 to\n  drive one conductor), pin with \"scale\", 1 or write\n  b(k) = A(k,k) * value; otherwise the pinned value is value / d_k.\n  Replaces the hand-rolled per-cell pinning loop.\n\n  mask_or_indices — a matrix/tensor mask on the grid (nonzero = pin,\n    column-major linearization matching ij2k/ijk2k and the\n    laplacian_* builders), or a vector of 1-based linear indices.\n  values — scalar (broadcast) or vector aligned with the pins.\n\n  A may be sparse (laplacian_* output; ordering hint kept, though\n  \\ and spsolve no longer read it) or\n  dense; b keeps its container and orientation. Both outputs must be\n  bound — dropping the modified b silently would be a footgun.\n\nExample (plate at 5 V on a 2-D grid):\n  A = laplacian_2d(nx, ny);  b = zeros(nx*ny, 1);\n  [A, b] = pin_dirichlet(A, b, plate_mask, 5.0);\n  V = reshape(spsolve(A, b), ny, nx);" },
    HelpEntry { name: "laplacian_2d", brief: "5-point sparse Laplacian on a 2-D grid",
        detail: "laplacian_2d(nx, ny)                  — dx = dy = 1, Dirichlet\nlaplacian_2d(nx, ny, dx, dy)          — uniform spacing\nlaplacian_2d(nx, ny [, dx, dy], bc)   — bc = \"dirichlet\"|\"neumann\"|\"periodic\"\n\n  Returns an (nx*ny) × (nx*ny) sparse matrix L approximating +∇² on a\n  uniform grid. Sign: Poisson ∇²V = -rho/eps0 solves as V = spsolve(L, -rho/eps0).\n\n  Node ordering: column-major, V(i, j) → k = (j-1)*ny + i (1-based).\n  Use ij2k(i, j, ny) / k2ij(k, ny) for index sugar.\n\n  Boundary conditions:\n    \"dirichlet\" (default) — V = 0 outside grid; standard banded stencil.\n    \"neumann\"             — zero-flux; boundary cells absorb missing\n                            coefficient into diagonal. Constants in null space.\n    \"periodic\"            — wrap. Constants in null space.\n\nExample:\n  nx = 8; ny = 6;\n  L = laplacian_2d(nx, ny);\n  rho = zeros(ny, nx);  rho(ny/2, nx/2) = 1;\n  V = spsolve(L, -rho(:));  V_grid = reshape(V, ny, nx);" },
    HelpEntry { name: "laplacian_1d", brief: "Sparse tridiagonal Laplacian on a 1-D grid",
        detail: "laplacian_1d(n)                — dx = 1, Dirichlet\nlaplacian_1d(n, dx)            — explicit spacing\nlaplacian_1d(n [, dx], bc)     — bc = \"dirichlet\"|\"neumann\"|\"periodic\"\n\n  Returns an n × n sparse matrix approximating +d²/dx². Same boundary\n  semantics as laplacian_2d.\n\nExample:\n  L = laplacian_1d(64, 0.01, \"periodic\")" },
    HelpEntry { name: "laplacian_3d", brief: "7-point sparse Laplacian on a 3-D grid",
        detail: "laplacian_3d(nx, ny, nz)                       — unit spacing, Dirichlet\nlaplacian_3d(nx, ny, nz, dx, dy, dz)           — anisotropic spacing\nlaplacian_3d(nx, ny, nz [, dx, dy, dz], bc)    — bc selector\n\n  Returns an (nx*ny*nz) × (nx*ny*nz) sparse matrix on the Tensor3\n  grid (axis 0 = y, axis 1 = x, axis 2 = z). Flat index:\n    V(i, j, kk) → k = ((kk-1)*nx + (j-1))*ny + i  (1-based)\n  Use ijk2k / k2ijk for index sugar.\n\nExample:\n  L = laplacian_3d(8, 8, 8, \"neumann\")" },
    HelpEntry { name: "laplacian_eps_2d", brief: "Variable-coefficient Laplacian ∇·(ε∇)",
        detail: "laplacian_eps_2d(eps_map)                  — unit spacing, Dirichlet\nlaplacian_eps_2d(eps_map, dx, dy)          — uniform spacing\nlaplacian_eps_2d(eps_map [, dx, dy], bc)   — bc selector\n\n  Flux-conservative discretization with harmonic-mean half-cell\n  coefficients — preserves flux continuity across material interfaces.\n  eps_map is shape (ny, nx) matching meshgrid / imagesc; real or complex.\n\n  Setting eps_map ≡ 1 reproduces laplacian_2d. For magnetostatics use\n  1./mu_map. For lossy materials, use complex eps with negative imag.\n\nExample:\n  eps = ones(ny, nx);\n  eps(:, 1:nx/2) = 4.0;       % left half is dielectric\n  L = laplacian_eps_2d(eps, dx, dy)" },
    HelpEntry { name: "laplacian_scpml_2d", brief: "2-D frequency-domain SC-PML operator (sparse, complex)",
        detail: "laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h)                  — unit spacing, Dirichlet\nlaplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h, dx, dy)          — uniform spacing\nlaplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy], bc)   — bc selector\n\n  (1/sx_e) d/dx (1/sx_h) d/dx + (1/sy_e) d/dy (1/sy_h) d/dy on the\n  laplacian_2d grid (k = (j-1)*ny + i). sx_* have nx entries, sy_* ny.\n  s_e(j) is the stretch at cell j, s_h(j) on the face between j and j+1.\n  Add (omega/c0)^2 * eps on the diagonal for TMz Helmholtz with a PML.\n\n  \"neumann\" drops the outer face (rustlab_em's fdfd_tmz_pml_2d);\n  \"dirichlet\" (default) uses the boundary cell's own s_e on the wall\n  face; \"periodic\" wraps through s_h(n). All stretches 1 gives\n  laplacian_2d. Frequency domain only; for FDTD use fdtd_cpml.\n\nExample:\n  [se, sh] = scpml_stretch(n, 16, 4*eps0*c0/h, omega);\n  L = laplacian_scpml_2d(se, sh, se, sh, h, h, \"neumann\");\n  A = L + (omega/c0)^2 * speye(n*n);\n  E = reshape(A \\ b, n, n)" },
    HelpEntry { name: "scpml_stretch", brief: "SC-PML stretch factors on cells and faces",
        detail: "[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega)\n[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega, order)\n\n  s = 1 + j*sigma/(omega*eps0) for a polynomial PML of npml cells at\n  both ends of an axis of n cells (default order 3). sigma_max at the\n  outermost cells, exactly 1 in the interior. s_h is the same profile\n  half a cell on (face between i and i+1). 1 x n rows. One output is\n  s_e. eps0 = 1/(mu0*c0^2). Requires 2*npml <= n.\n\nExample:\n  [se, sh] = scpml_stretch(80, 16, 4*eps0*c0/h, omega);\n  L = laplacian_scpml_2d(se, sh, se, sh, h, h)" },
    HelpEntry { name: "laplacian_eps_3d", brief: "Variable-coefficient Laplacian ∇·(ε∇) on a 3-D grid",
        detail: "laplacian_eps_3d(eps_map)                      — unit spacing, Dirichlet\nlaplacian_eps_3d(eps_map, dx, dy, dz)          — uniform spacing\nlaplacian_eps_3d(eps_map [, dx, dy, dz], bc)   — bc = \"dirichlet\"|\"neumann\"|\"periodic\"\n\n  7-point stencil with harmonic-mean face coefficients on all six faces.\n  eps_map is a Tensor3 of shape (ny, nx, nz) (axis 0 = y, 1 = x, 2 = z),\n  real or complex; each axis needs at least 2 nodes. Same node ordering\n  as laplacian_3d: V(i, j, kk) → k = ((kk-1)*nx + (j-1))*ny + i.\n\n  A uniform eps_map ≡ c gives c * laplacian_3d(nx, ny, nz, ...) — note\n  laplacian_3d takes (nx, ny, nz). Real eps: symmetric, negative\n  semidefinite. Carries the Identity ordering hint (not read by\n  \\ / spsolve \"auto\" since 0.3.85).\n\nExample:\n  eps = 4 * ones3(ny, nx, nz);\n  eps(:, :, 1:nz/2) = 25;     % lower half is a high-eps layer\n  L = laplacian_eps_3d(eps, dx, dy, dz, \"neumann\")" },
    HelpEntry { name: "ij2k", brief: "Column-major grid (i, j) → flat index",
        detail: "ij2k(i, j, ny)  — return 1-based flat index k = (j-1)*ny + i\n  Third argument is ny (row count), not nx. Matches reshape(V_flat, ny, nx).\n\nExample:\n  k = ij2k(3, 4, 6)  → (4-1)*6 + 3 = 21" },
    HelpEntry { name: "k2ij", brief: "Column-major flat index → grid (i, j)",
        detail: "[i, j] = k2ij(k, ny)  — inverse of ij2k. 1-based.\n  i = ((k-1) mod ny) + 1\n  j = ((k-1) div ny) + 1\n\nExample:\n  [i, j] = k2ij(21, 6)  → i = 3, j = 4" },
    HelpEntry { name: "ijk2k", brief: "Column-major-of-pages 3-D (i, j, kk) → flat index",
        detail: "ijk2k(i, j, kk, ny, nx)  — return 1-based flat index\n  k = ((kk-1)*nx + (j-1))*ny + i\n  Last two arguments are ny (rows), nx (cols) — same as Tensor3 / laplacian_3d.\n\nExample:\n  k = ijk2k(2, 3, 4, 5, 6)  → 102" },
    HelpEntry { name: "k2ijk", brief: "Column-major-of-pages 3-D flat index → (i, j, kk)",
        detail: "[i, j, kk] = k2ijk(k, ny, nx)  — inverse of ijk2k. 1-based.\n\nExample:\n  [i, j, kk] = k2ijk(102, 5, 6)  → i = 2, j = 3, kk = 4" },
    // Integer types (dev/plans/integer_types.md)
    HelpEntry { name: "int8", brief: "Cast to 8-bit signed integer",
        detail: "int8(x [, \"saturate\"|\"wrap\"])  — range −128..127\n  Reals round half away from zero; out-of-range saturates (default) or\n  wraps. int8(200) → 127; int8(2.5) → 3; int8(200, \"wrap\") → -56." },
    HelpEntry { name: "int16", brief: "Cast to 16-bit signed integer",
        detail: "int16(x [, mode])  — range −32768..32767. See int8 for cast rules." },
    HelpEntry { name: "int32", brief: "Cast to 32-bit signed integer",
        detail: "int32(x [, mode])  — range −2^31..2^31−1. See int8 for cast rules." },
    HelpEntry { name: "int64", brief: "Cast to 64-bit signed integer",
        detail: "int64(x [, mode])  — range −2^63..2^63−1. See int8 for cast rules." },
    HelpEntry { name: "uint8", brief: "Cast to 8-bit unsigned integer",
        detail: "uint8(x [, mode])  — range 0..255. Negatives saturate to 0 (default)." },
    HelpEntry { name: "uint16", brief: "Cast to 16-bit unsigned integer",
        detail: "uint16(x [, mode])  — range 0..65535. See int8 for cast rules." },
    HelpEntry { name: "uint32", brief: "Cast to 32-bit unsigned integer",
        detail: "uint32(x [, mode])  — range 0..2^32−1. See int8 for cast rules." },
    HelpEntry { name: "uint64", brief: "Cast to 64-bit unsigned integer",
        detail: "uint64(x [, mode])  — range 0..2^64−1 (full range). See int8." },
    HelpEntry { name: "class", brief: "Type/class name of a value",
        detail: "class(x)  — returns e.g. \"int32\", \"double\", \"complex\", \"string\".\n  class(int32(5)) → \"int32\"." },
    HelpEntry { name: "cast", brief: "Convert to a named class",
        detail: "cast(x, \"int32\")  — convert to any integer class or \"double\".\n  Integer targets round half away from zero and saturate." },
    HelpEntry { name: "intmax", brief: "Largest value of an integer class",
        detail: "intmax([\"int32\"])  — default int32. intmax(\"int8\") → 127 (int8)." },
    HelpEntry { name: "intmin", brief: "Smallest value of an integer class",
        detail: "intmin([\"int32\"])  — default int32. intmin(\"int8\") → -128 (int8)." },
    HelpEntry { name: "isinteger", brief: "True for an integer-class value",
        detail: "isinteger(x)  — true only for int8…uint64 values (not doubles).\n  isinteger(int8(3)) → true; isinteger(3) → false." },
    HelpEntry { name: "isa", brief: "Class or category membership test",
        detail: "isa(x, \"class\")  — categories: \"numeric\", \"integer\", \"float\";\n  otherwise an exact class-name match. isa(int32(1), \"integer\") → true." },
    HelpEntry { name: "double", brief: "Convert to double precision",
        detail: "double(x)  — integers → real; bool and logical → 0/1;\n  reals/complex unchanged. double(int16(1000)) → 1000.\n  double([true, false]) is the 1×2 real matrix [1, 0]: the shape\n  of the logical, as for double of a 1×2 double. A 1×1 logical is a\n  scalar. int + double arithmetic already yields a double. A logical\n  in arithmetic promotes the same way; next to a 1-D vector a\n  logical row is a vector. Numeric builtins (mean, std, abs, plot,\n  heatmap, …) take a logical as its 0/1 doubles." },
    HelpEntry { name: "logical", brief: "Convert to logical",
        detail: "logical(x)  — scalar bool, or a logical array.\n  Exact 0 and -0 are false. Any other real, including NaN, is true.\n  A nonzero imaginary part is an error.\n  logical(0) → false. logical([0, 2, NaN]) is a 1×3 logical.\n  true(m, n) and false(m, n) build an array when true/false are\n  not shadowed. true(n) is n×n, like zeros(n). true() is the scalar." },
    HelpEntry { name: "islogical", brief: "True for bool and logical arrays",
        detail: "islogical(x)  — true for a scalar true/false and for a\n  logical array. A numeric 0/1 array is false.\n  islogical(1 == 1) → true. islogical([1, 0]) → false.\n  class(true) is \"bool\"; class([true, false]) is \"logical\".\n  isa(x, \"logical\") is true for both." },
    HelpEntry { name: "and", brief: "Element-wise logical and",
        detail: "and(a, b)  — logical array (or a scalar bool when both\n  sides are scalar). Shapes must match, or one side may be scalar.\n  && stays the short-circuit scalar operator. There is no & token." },
    HelpEntry { name: "or", brief: "Element-wise logical or",
        detail: "or(a, b)  — logical array (or a scalar bool when both\n  sides are scalar). Shapes must match, or one side may be scalar.\n  || stays the short-circuit scalar operator. There is no | token." },
    HelpEntry { name: "xor", brief: "Element-wise logical exclusive or",
        detail: "xor(a, b)  — true where the sides differ. Same shape\n  rules as and and or. A scalar result is bool." },
    HelpEntry { name: "widget", brief: "Read an interactive notebook widget's current value",
        detail: "widget(name)  — return the current value of a notebook widget\n  Notebook-only: a ```rustlab-widget``` fence declares a control\n  (slider / number → number, option → string); widget(\"name\") reads\n  its live value. Under `notebook watch`, moving the control re-runs\n  the blocks that read it. In batch `notebook render` it returns the\n  declared default. Errors outside a notebook, or on an unknown name.\n\nExample (in a notebook):\n  ```rustlab-widget\n  name = \"cutoff\"\n  type = \"slider\"\n  min = 0.1\n  max = 10\n  default = 1\n  ```\n  fc = widget(\"cutoff\");   % current slider value" },
    // Robotics / rotations / SE(3)
    HelpEntry { name: "wrapToPi", brief: "Wrap angles (rad) to [−π, π]",
        detail: "wrapToPi(lambda)  — Mapping Toolbox. ±π keep their sign; ±2π → 0.\n  Element-wise over scalars / vectors / matrices.\n\n  wrapToPi(pi) → pi;  wrapToPi([-2*pi, pi+1]) → [0, -2.1416…]" },
    HelpEntry { name: "wrapTo2Pi", brief: "Wrap angles (rad) to [0, 2π]",
        detail: "wrapTo2Pi(lambda)  — Mapping Toolbox. 0 → 0; +2π → 2π; −2π → 0." },
    HelpEntry { name: "wrapTo180", brief: "Wrap angles (deg) to [−180, 180]",
        detail: "wrapTo180(lon)  — Mapping Toolbox. ±180 keep their sign." },
    HelpEntry { name: "wrapTo360", brief: "Wrap angles (deg) to [0, 360]",
        detail: "wrapTo360(lon)  — Mapping Toolbox. 0 → 0; +360 → 360; −360 → 0." },
    HelpEntry { name: "rotx", brief: "3×3 rotation about +x (degrees)",
        detail: "R = rotx(ang)  — Phased Array Toolbox. Premultiply: y = R*v.\n  Counter-clockwise looking along +x. Angle in degrees.\n\n  rotx(30) * [2; -2; 4]" },
    HelpEntry { name: "roty", brief: "3×3 rotation about +y (degrees)",
        detail: "R = roty(ang)  — Phased Array Toolbox. Premultiply; degrees." },
    HelpEntry { name: "rotz", brief: "3×3 rotation about +z (degrees)",
        detail: "R = rotz(ang)  — Phased Array Toolbox. Premultiply; degrees." },
    HelpEntry { name: "quaternion", brief: "Build a scalar-first quaternion [w x y z]",
        detail: "quaternion([w x y z])  or  quaternion(w, x, y, z)\n  Returns a 1×4 row. Does not normalise — use quatnormalize.\n  Representation matches MATLAB Robotics / Aerospace." },
    HelpEntry { name: "quatnormalize", brief: "Unit-normalise a quaternion",
        detail: "quatnormalize(q)  — Aerospace Toolbox. q is 1×4 [w x y z]." },
    HelpEntry { name: "quatconj", brief: "Quaternion conjugate [w −x −y −z]",
        detail: "quatconj(q)  — Aerospace Toolbox." },
    HelpEntry { name: "quatmultiply", brief: "Hamilton product q ⊗ r",
        detail: "quatmultiply(q, r)  — Aerospace Toolbox. Scalar-first [w x y z].\n  Not commutative. Example: quatmultiply([1 0 1 0], [1 0.5 0.5 0.75])" },
    HelpEntry { name: "quatrotate", brief: "Passive (frame) rotate of row vectors by q",
        detail: "n = quatrotate(q, r)  — Aerospace Toolbox.\n  q is 1×4; r is 1×3 or m×3. Passive: v' = q⁻¹⊗[0 v]⊗q\n  (= quat2rotm(q)' * v'). For active point rotation use quat2rotm(q)*v." },
    HelpEntry { name: "quat2rotm", brief: "Quaternion → 3×3 premultiply rotation matrix",
        detail: "R = quat2rotm(q)  — Robotics Toolbox. y = R*x." },
    HelpEntry { name: "rotm2quat", brief: "3×3 rotation matrix → unit quaternion",
        detail: "q = rotm2quat(R)  — Robotics Toolbox. Returns 1×4 [w x y z]." },
    HelpEntry { name: "eul2quat", brief: "Euler angles (rad) → quaternion",
        detail: "q = eul2quat(eul)            — default sequence \"ZYX\"\nq = eul2quat(eul, sequence)  — e.g. \"ZYX\", \"XYZ\", \"ZYZ\"\n  For \"ZYX\", eul = [zAngle yAngle xAngle] (intrinsic). Point is\n  rotated x then y then z. Example: eul2quat([0 pi/2 0])" },
    HelpEntry { name: "quat2eul", brief: "Quaternion → Euler angles (rad)",
        detail: "eul = quat2eul(q)  /  quat2eul(q, sequence)\n  Default \"ZYX\" → [z y x]." },
    HelpEntry { name: "eul2rotm", brief: "Euler angles (rad) → rotation matrix",
        detail: "R = eul2rotm(eul)  /  eul2rotm(eul, sequence)\n  Default \"ZYX\". Premultiply form." },
    HelpEntry { name: "rotm2eul", brief: "Rotation matrix → Euler angles (rad)",
        detail: "eul = rotm2eul(R)  /  rotm2eul(R, sequence)\n  Default \"ZYX\"." },
    HelpEntry { name: "slerp", brief: "Spherical linear interpolation of quaternions",
        detail: "q = slerp(q1, q2, T)  — T in [0, 1]; shortest arc (Robotics slerp).\n  slerp(eul2quat([pi/4 0 0]), eul2quat([-pi/4 0 0]), 0.5) → identity" },
    HelpEntry { name: "trvec2tform", brief: "Translation vector → 4×4 transform",
        detail: "T = trvec2tform([x y z])  — Robotics Toolbox." },
    HelpEntry { name: "tform2trvec", brief: "Extract translation from a 4×4 transform",
        detail: "p = tform2trvec(T)  — 1×3 row." },
    HelpEntry { name: "rotm2tform", brief: "3×3 rotation → 4×4 transform (zero translation)",
        detail: "T = rotm2tform(R)" },
    HelpEntry { name: "tform2rotm", brief: "Extract 3×3 rotation from a 4×4 transform",
        detail: "R = tform2rotm(T)" },
    HelpEntry { name: "tformmul", brief: "Compose homogeneous transforms (left-to-right)",
        detail: "T = tformmul(T1, T2, …)  — same as T1*T2*… for 4×4 SE(3)." },
    HelpEntry { name: "tforminv", brief: "SE(3) inverse [R' −R'*t; 0 0 0 1]",
        detail: "Ti = tforminv(T)  — cheaper/exact vs general inv for rigid motions." },
    HelpEntry { name: "fkine_dh", brief: "Serial FK from standard DH parameters",
        detail: "T = fkine_dh(dh, q)\n[T, Ti] = fkine_dh(dh, q)\n  dh is n×4 [a alpha d theta] (radians). q (n×1) replaces theta for\n  each revolute joint (MATLAB setFixedTransform \"dh\" convention).\n  Transform: RotZ(θ)·TransZ(d)·TransX(a)·RotX(α).\n  Ti is a 4×4×n Tensor3 of intermediate frames after each joint.\n\n  dh = [1 0 0 0; 1 0 0 0]; T = fkine_dh(dh, [pi/2; 0]);" },
    HelpEntry { name: "fkine_joints", brief: "Serial FK from joint axes + offsets",
        detail: "T = fkine_joints(axes, offsets, q)\n[T, Ti] = fkine_joints(axes, offsets, q)\n  axes / offsets are n×3. For each joint: rotate by q(i) about\n  axes(i,:), then translate by offsets(i,:) in the new frame.\n  Handy for planar biped legs without a full DH table." },
    HelpEntry { name: "numjac", brief: "Numerical Jacobian (central differences)",
        detail: "J = numjac(f, x)\nJ = numjac(f, x, step)\n  f is a lambda/handle R^n→R^m; x is n×1. Default step 1e-6\n  (scaled by 1+|x_j|). J is m×n.\n\n  numjac(@(x) [2*x(1)+3*x(2); 4*x(1)], [1; -2])" },
    HelpEntry { name: "ikine_dls", brief: "Damped least-squares inverse kinematics",
        detail: "[q, ok, iter] = ikine_dls(fk, target, q0)\nikine_dls(fk, target, q0, damping, tol, maxit, jac_step)\n  fk(q) → position (3×1), pose features (6×1), flat 4×4 (16), or a\n  4×4 matrix (auto: length-3 target → translation; length-6 →\n  [p; rotvec(R)] vs identity). Defaults: damping=0.05, tol=1e-8,\n  maxit=100, jac_step=1e-6.\n\n  fk = @(q) fkine_dh(dh, q);\n  [q, ok] = ikine_dls(fk, [1;1;0], [0.2;0.2]);" },
];

fn whos_type(v: &rustlab_script::Value) -> &'static str {
    use rustlab_script::Value;
    match v {
        Value::Scalar(_) => "scalar",
        Value::Int { class, .. } => class.name(),
        Value::IntArray { class, .. } => class.name(),
        Value::Complex(_) => "complex",
        Value::Vector(_) => "vector",
        Value::Matrix(_) => "matrix",
        Value::Tensor3(_) => "tensor3",
        Value::Bool(_) => "bool",
        Value::Logical(_) => "logical",
        Value::Str(_) => "string",
        Value::QFmt(_) => "qfmt",
        Value::Struct(_) => "struct",
        Value::Tuple(_) => "tuple",
        Value::All => "all-index",
        Value::None => "none",
        Value::TransferFn { .. } => "tf",
        Value::StateSpace { .. } => "ss",
        Value::Lambda { .. } => "lambda",
        Value::FuncHandle(_) => "function_handle",
        Value::FirState(_) => "fir_state",
        Value::DspStreamState(_) => "dsp_stream_state",
        Value::Fdtd3d(_) => "fdtd3d",
        Value::AudioIn { .. } => "audio_in",
        Value::AudioOut { .. } => "audio_out",
        Value::LiveFigure(_) => "live_figure",
        Value::SparseVector(_) => "sparse_vector",
        Value::SparseMatrix(_) => "sparse_matrix",
        Value::StringArray(_) => "string_array",
        Value::Table(_) => "table",
        Value::SparseFactor(_) => "sparse_factor",
        Value::Decomposition(_) => "decomposition",
        Value::Stdin => "stdin",
        Value::UdpPort(_) => "udpport",
    }
}

fn whos_size(v: &rustlab_script::Value) -> String {
    use rustlab_script::Value;
    match v {
        Value::Vector(v) => format!("1×{}", v.len()),
        Value::Matrix(m) => format!("{}×{}", m.nrows(), m.ncols()),
        Value::Tensor3(t) => {
            let s = t.shape();
            format!("{}×{}×{}", s[0], s[1], s[2])
        }
        Value::Str(s) => format!("1×{}", s.len()),
        Value::Struct(f) => format!("1×1 ({} fields)", f.len()),
        Value::Tuple(v) => format!("1×{}", v.len()),
        Value::StateSpace { a, .. } => format!("{}×{}", a.nrows(), a.ncols()),
        Value::SparseVector(sv) => {
            let fill = if sv.len > 0 {
                100.0 * sv.nnz() as f64 / sv.len as f64
            } else {
                0.0
            };
            format!("1×{}, nnz={}, fill={:.0}%", sv.len, sv.nnz(), fill)
        }
        Value::SparseMatrix(sm) => {
            let total = sm.rows * sm.cols;
            let fill = if total > 0 {
                100.0 * sm.nnz() as f64 / total as f64
            } else {
                0.0
            };
            format!(
                "{}×{}, nnz={}, fill={:.0}%",
                sm.rows,
                sm.cols,
                sm.nnz(),
                fill
            )
        }
        Value::StringArray(v) => format!("1×{}", v.len()),
        Value::Table(t) => format!("{}×{}", t.height(), t.width()),
        Value::IntArray { rows, cols, .. } => format!("{}×{}", rows, cols),
        Value::Logical(a) => format!("{}×{}", a.rows(), a.cols()),
        Value::All => "—".to_string(),
        _ => "1×1".to_string(),
    }
}

fn whos_preview(v: &rustlab_script::Value) -> String {
    use rustlab_script::{display_zero, Value};
    match v {
        Value::Scalar(n) => format!("{}", display_zero(*n)),
        Value::Int { data, .. } => format!("{data}"),
        Value::IntArray {
            data, rows, cols, ..
        } => {
            let preview: Vec<String> = data.iter().take(3).map(|v| v.to_string()).collect();
            let suffix = if data.len() > 3 { ", …" } else { "" };
            if *rows == 1 || *cols == 1 {
                format!("[{}{}]", preview.join(", "), suffix)
            } else {
                format!("[{}×{} {}]", rows, cols, whos_type(v))
            }
        }
        Value::Complex(c) => {
            let (re, im) = (display_zero(c.re), display_zero(c.im));
            if im >= 0.0 {
                format!("{re}+{im}j")
            } else {
                format!("{re}{im}j")
            }
        }
        Value::Bool(b) => format!("{b}"),
        Value::Logical(a) => {
            let flags = a.to_flags();
            let preview: Vec<&str> = flags
                .iter()
                .take(6)
                .map(|b| if *b { "1" } else { "0" })
                .collect();
            let suffix = if flags.len() > 6 { " …" } else { "" };
            format!(
                "{}×{} logical [{}{}]",
                a.rows(),
                a.cols(),
                preview.join(" "),
                suffix
            )
        }
        Value::Str(s) => {
            if s.len() <= 40 {
                format!("\"{s}\"")
            } else {
                format!("\"{}…\"", &s[..37])
            }
        }
        Value::Vector(v) => {
            let preview: Vec<String> = v
                .iter()
                .take(3)
                .map(|c| {
                    let (re, im) = (display_zero(c.re), display_zero(c.im));
                    if im == 0.0 {
                        format!("{re:.4}")
                    } else if im > 0.0 {
                        format!("{re:.4}+{im:.4}j")
                    } else {
                        format!("{re:.4}{im:.4}j")
                    }
                })
                .collect();
            let suffix = if v.len() > 3 { ", …" } else { "" };
            format!("[{}{}]", preview.join(", "), suffix)
        }
        Value::Matrix(m) => format!("[{}×{} matrix]", m.nrows(), m.ncols()),
        Value::Tensor3(t) => {
            let s = t.shape();
            format!("[{}×{}×{} tensor3]", s[0], s[1], s[2])
        }
        Value::Struct(f) => {
            let mut names: Vec<&str> = f.keys().map(|s| s.as_str()).collect();
            names.sort();
            let preview = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            let suffix = if names.len() > 3 { ", …" } else { "" };
            format!("{{{}{}}}", preview, suffix)
        }
        Value::QFmt(spec) => format!("{}", rustlab_script::Value::QFmt(spec.clone())),
        Value::Tuple(v) => format!("({} values)", v.len()),
        Value::All => ":".to_string(),
        Value::None => "none".to_string(),
        Value::TransferFn { num, den } => format!("{} / ({} terms)", num.len(), den.len()),
        Value::StateSpace { a, b, c, .. } => format!(
            "{}-state, {} input, {} output",
            a.nrows(),
            b.ncols(),
            c.nrows()
        ),
        Value::Lambda { params, .. } => format!("@({}) <expr>", params.join(", ")),
        Value::FuncHandle(name) => format!("@{}", name),
        Value::FirState(buf) => format!("<fir_state {}>", buf.lock().unwrap().len()),
        Value::DspStreamState(_) => "<dsp_stream_state>".to_string(),
        Value::Fdtd3d(_) => v.to_string(),
        Value::AudioIn {
            sample_rate,
            frame_size,
        } => format!("<audio_in {:.0} Hz / {}>", sample_rate, frame_size),
        Value::AudioOut {
            sample_rate,
            frame_size,
        } => format!("<audio_out {:.0} Hz / {}>", sample_rate, frame_size),
        Value::LiveFigure(fig) => {
            if fig.lock().unwrap().is_some() {
                "<live_figure>".to_string()
            } else {
                "<live_figure closed>".to_string()
            }
        }
        Value::SparseVector(sv) => format!("sparse [1×{}, nnz={}]", sv.len, sv.nnz()),
        Value::SparseMatrix(sm) => format!("sparse [{}×{}, nnz={}]", sm.rows, sm.cols, sm.nnz()),
        Value::StringArray(arr) => {
            let preview: Vec<String> = arr.iter().take(3).map(|s| format!("\"{}\"", s)).collect();
            let suffix = if arr.len() > 3 { ", …" } else { "" };
            format!("{{{}{}}}", preview.join(", "), suffix)
        }
        Value::SparseFactor(_) => format!("{}", v),
        Value::Decomposition(d) => {
            let (m, n) = d.size();
            format!("{m}×{n} {} decomposition", d.kind())
        }
        Value::Table(t) => format!("{}×{} table", t.height(), t.width()),
        Value::Stdin => "stdin".to_string(),
        Value::UdpPort(_) => v.to_string(),
    }
}

fn print_whos(ev: &rustlab_script::Evaluator) {
    let vars = ev.vars();
    let fns = ev.user_fn_names();
    if vars.is_empty() && fns.is_empty() {
        println!("  {}", color::dim("(no variables defined)"));
        return;
    }
    // Compute column widths from actual data
    let name_w = vars
        .iter()
        .map(|(n, _)| n.len())
        .chain(fns.iter().map(|n| n.len()))
        .max()
        .unwrap_or(4)
        .max(4);
    let type_w = vars
        .iter()
        .map(|(_, v)| whos_type(v).len())
        .max()
        .unwrap_or(4)
        .max(4);
    let size_w = vars
        .iter()
        .map(|(_, v)| whos_size(v).len())
        .max()
        .unwrap_or(4)
        .max(4);
    println!();
    println!(
        "  {}  {}  {}  {}",
        color::bold(&format!("{:<nw$}", "Name", nw = name_w)),
        color::bold(&format!("{:<tw$}", "Type", tw = type_w)),
        color::bold(&format!("{:<sw$}", "Size", sw = size_w)),
        color::bold("Value")
    );
    let total_w = name_w + type_w + size_w + 12; // 12 = padding between columns + "Value"
    println!("  {}", color::dim(&"─".repeat(total_w.max(50))));
    for (name, val) in &vars {
        println!(
            "  {}  {}  {}  {}",
            color::green(&format!("{:<nw$}", name, nw = name_w)),
            color::cyan(&format!("{:<tw$}", whos_type(val), tw = type_w)),
            format!("{:<sw$}", whos_size(val), sw = size_w),
            whos_preview(val),
        );
    }
    for name in &fns {
        println!(
            "  {}  {}  {}  {}",
            color::green(&format!("{:<nw$}", name, nw = name_w)),
            color::cyan(&format!("{:<tw$}", "function", tw = type_w)),
            format!("{:<sw$}", "", sw = size_w),
            color::dim("<user-defined>")
        );
    }
    println!();
}

fn cmd_pwd() {
    match std::env::current_dir() {
        Ok(p) => println!("{}", p.display()),
        Err(e) => eprintln!("pwd: {e}"),
    }
}

fn cmd_cd(path: &str) {
    let target = if path.is_empty() {
        std::env::var("HOME").unwrap_or_else(|_| ".".to_string())
    } else {
        path.to_string()
    };
    if let Err(e) = std::env::set_current_dir(&target) {
        eprintln!("cd: {target}: {e}");
    }
}

fn cmd_ls(path: &str) {
    let target = if path.is_empty() { "." } else { path };
    let dir = std::path::Path::new(target);

    let mut entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect::<Vec<_>>(),
        Err(e) => {
            eprintln!("ls: {target}: {e}");
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());

    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();

    for entry in &entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            dirs.push(format!("{name}/"));
        } else {
            files.push(name);
        }
    }

    // Print directories first, then files, in columns of 4
    let all: Vec<String> = dirs.into_iter().chain(files).collect();
    if all.is_empty() {
        return;
    }

    let col_w = all.iter().map(|s| s.len()).max().unwrap_or(0) + 2;
    let cols = (80 / col_w).max(1);

    println!();
    for (i, name) in all.iter().enumerate() {
        if i > 0 && i % cols == 0 {
            println!();
        }
        print!("  {:<width$}", name, width = col_w);
    }
    println!("\n");
}

/// What a `history` line is asking for, once its argument is parsed.
#[derive(Debug, PartialEq, Eq)]
enum HistoryArg {
    /// `history` — every remembered line.
    All,
    /// `history <n>` — only the last n lines.
    Last(usize),
    /// `history clear` — forget everything.
    Clear,
    /// Anything else; carries the offending argument for the error message.
    Bad(String),
}

fn parse_history_arg(arg: &str) -> HistoryArg {
    let arg = arg.trim();
    if arg.is_empty() {
        return HistoryArg::All;
    }
    if arg == "clear" {
        return HistoryArg::Clear;
    }
    match arg.parse::<usize>() {
        Ok(n) if n > 0 => HistoryArg::Last(n),
        _ => HistoryArg::Bad(arg.to_string()),
    }
}

/// Print the readline history oldest-first, numbered like shell `history`.
///
/// Entries loaded from `~/.rustlab_history` at startup are included, so the
/// listing spans previous sessions as well as this one. Numbering is 1-based
/// over what is *currently* remembered — the oldest lines fall off once the
/// buffer is full, so a number marks a position in the list, not a stable id.
fn cmd_history<H: History>(hist: &H, count: Option<usize>) {
    let len = hist.len();
    if len == 0 {
        println!("{}", color::dim("(no history)"));
        return;
    }
    let start = count.map_or(0, |n| len.saturating_sub(n));
    let width = len.to_string().len();

    println!();
    for idx in start..len {
        // `get` only fails on a backend error; a missing index just yields
        // None, so skipping quietly is right for both.
        if let Ok(Some(e)) = hist.get(idx, SearchDirection::Forward) {
            println!(
                "  {}  {}",
                color::dim(&format!("{:>width$}", idx + 1, width = width)),
                e.entry
            );
        }
    }
    println!();
}

/// Run a script source string through the evaluator.
///
/// Returns `true` when the script completed cleanly (including the
/// documented clean-exit signals below) and `false` when it failed to
/// tokenize/parse or died on a runtime error — so `rustlab run` can
/// surface a nonzero exit code. Errors are printed here, exactly once.
pub(crate) fn run_script_source(src: &str, ev: &mut Evaluator) -> bool {
    use rustlab_script::ScriptError;
    match lexer::tokenize(src).and_then(|t| parser::parse(t)) {
        Err(e) => {
            eprintln!("error: {e}");
            false
        }
        Ok(stmts) => {
            for stmt in &stmts {
                if let Err(e) = ev.exec_stmt(stmt) {
                    // AudioEof / Interrupted are the documented clean-exit
                    // signals: stdin closing on an audio pipeline or the
                    // user pressing Ctrl-C / 'q' under a live figure. The
                    // --profile branch of `rustlab run` already treats
                    // them as exit-0; mirror that here so a finished sox /
                    // chirp pipe doesn't surface as "error: stdin closed".
                    return match e {
                        // InputEof is the line-input twin of AudioEof: a
                        // script that reads with `input` and hits end of
                        // stdin finished cleanly (exit 0, no error line).
                        ScriptError::AudioEof
                        | ScriptError::Interrupted
                        | ScriptError::InputEof => true,
                        _ => {
                            eprintln!("error: {e}");
                            false
                        }
                    };
                }
            }
            true
        }
    }
}

/// Domain-organised grouping of `HELP` entries used by `print_help_list`,
/// `print_help_detail`, and the `rustlab docs` subcommand.
///
/// Each row is `(toolbox, subcategory, &[entry-names])`. Rows that share the
/// same `toolbox` value are displayed together under a single toolbox header,
/// with their `subcategory` value rendered as a subheader. A row with an
/// empty `subcategory` ("") prints its entries directly under the toolbox
/// header with no subheader.
///
/// Toolbox display order is the order rows first appear in this table. The
/// 14 top-level toolboxes are:
///
/// - language — scripting language, REPL, I/O primitives, filesystem
/// - math — elementary, trig, special functions, activations
/// - linalg — dense matrix construction, ops, decompositions, tensor3
/// - stats — aggregates, sort, histograms, logical reductions
/// - finance — compounding, NPV, IRR
/// - robotics — rotations, quaternions, SE(3), FK/IK
/// - sparse — sparse construction, solvers, stencils
/// - dsp — FIR/IIR design, convolution, fixed-point, streaming
/// - spectral — FFT, periodogram, STFT, CWT, streaming
/// - controls — transfer functions, state-space, design, simulation
/// - rf — S-parameters, Smith chart, stability, noise, TDR
/// - pde — vector calculus operators
/// - plot — 2D/3D plots, figure controls, animation, masks, live
/// - audio — real-time audio I/O
///
/// Every builtin in `HELP` must appear in exactly one row (enforced by the
/// `coverage_check` unit test below). Aliases (e.g. `length` ↔ `len`,
/// `histogram` ↔ `hist`) each get their own row entry.
pub struct CategoryRow {
    pub toolbox: &'static str,
    pub subcategory: &'static str,
    pub names: &'static [&'static str],
}

pub static CATEGORIES: &[CategoryRow] = &[
    // ── language ─────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "language",
        subcategory: "Constants",
        names: &["i / j", "pi", "e", "Inf", "NaN"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Variables",
        names: &["clear", "whos"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Control flow",
        names: &["if", "elseif", "switch", "for", "function", "error"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Indexing",
        names: &[
            "range",
            "index",
            "index_assign",
            "chained_index",
            "compound_assign",
            "str_index",
        ],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Output",
        names: &[
            "disp",
            "fprintf",
            "sprintf",
            "print",
            "commas",
            "format",
            "underscores",
            "input",
            "fgetl",
            "keyboard",
            "dbcont",
            "dbquit",
            "ischar",
            "stdin",
        ],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Strings",
        names: &[
            "str2double",
            "strsplit",
            "strtrim",
            "lower",
            "upper",
            "contains",
            "startsWith",
            "endsWith",
            "strfind",
        ],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Data I/O",
        names: &[
            "save",
            "load",
            "readtable",
            "writetable",
            "udpport",
            "read",
            "readline",
            "configureTerminator",
            "flush",
            "udpclose",
        ],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Timing",
        names: &["tic", "toc", "sleep"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Filesystem",
        names: &["run", "ls", "cd", "pwd"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Session",
        names: &["history", "rustlabrc"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Higher-order",
        names: &["arrayfun", "feval"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Profiling",
        names: &["profile", "profile_report"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Persistent cache",
        names: &["cache"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Parallelism",
        names: &["parmap", "parsum", "nproc"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Notebook",
        names: &["widget"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Structs",
        names: &["struct", "isstruct", "fieldnames", "isfield", "rmfield"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Tables",
        names: &["table", "height", "width", "head", "tail"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Cell arrays",
        names: &["iscell"],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Integer types",
        names: &[
            "int8",
            "int16",
            "int32",
            "int64",
            "uint8",
            "uint16",
            "uint32",
            "uint64",
            "class",
            "cast",
            "intmax",
            "intmin",
            "isinteger",
            "isa",
            "double",
        ],
    },
    CategoryRow {
        toolbox: "language",
        subcategory: "Logical",
        names: &["logical", "islogical", "and", "or", "xor"],
    },
    // ── math ─────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "math",
        subcategory: "Polynomials & interpolation",
        names: &["polyfit", "polyval", "interp1"],
    },
    CategoryRow {
        toolbox: "math",
        subcategory: "Elementary",
        names: &[
            "abs", "angle", "real", "imag", "conj", "sqrt", "exp", "log", "log10", "log2", "floor",
            "ceil", "round", "sign", "mod", "nextpow2", "isnan", "isinf", "isfinite",
        ],
    },
    CategoryRow {
        toolbox: "math",
        subcategory: "Trigonometry",
        names: &[
            "cos", "sin", "tan", "cot", "sec", "csc", "acos", "asin", "atan", "atan2", "tanh",
            "sinh", "cosh", "asinh", "acosh", "atanh",
        ],
    },
    CategoryRow {
        toolbox: "math",
        subcategory: "Special functions",
        names: &["ellipke", "laguerre", "legendre", "factor"],
    },
    CategoryRow {
        toolbox: "math",
        subcategory: "Activations",
        names: &["softmax", "relu", "gelu", "gelu_grad", "layernorm"],
    },
    // ── linalg ───────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Construction",
        names: &[
            "zeros", "ones", "eye", "linspace", "logspace", "rand", "randn", "randi", "seed",
            "rng", "meshgrid",
        ],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Inspection",
        names: &[
            "size", "ndims", "numel", "isempty", "len", "length", "ind2sub", "sub2ind",
        ],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Reshape & assembly",
        names: &[
            "transpose",
            "diag",
            "trace",
            "reshape",
            "repmat",
            "horzcat",
            "vertcat",
            "cat",
            "rank",
            "fliplr",
        ],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Vector operations",
        names: &["dot", "cross", "outer", "kron", "norm", "cond"],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Solvers",
        names: &[
            "det",
            "inv",
            "pinv",
            "expm",
            "^",
            "linsolve",
            "mldivide",
            "mrdivide",
            "roots",
            "poly",
            "fzero",
            "fminsearch",
        ],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Optimization",
        names: &["optimset", "optimget", "lsqnonlin", "lsqcurvefit"],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Decompositions",
        names: &["eig", "eigs", "svd", "qr", "null", "orth"],
    },
    CategoryRow {
        toolbox: "linalg",
        subcategory: "Tensor3 (rank-3)",
        names: &["zeros3", "ones3", "rand3", "randn3", "permute", "squeeze"],
    },
    // ── stats ────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "stats",
        subcategory: "Aggregates",
        names: &[
            "min", "max", "sum", "prod", "cumsum", "mean", "median", "std", "var", "trapz",
            "cumtrapz", "diff",
        ],
    },
    CategoryRow {
        toolbox: "stats",
        subcategory: "Ordering & search",
        names: &["argmin", "argmax", "sort"],
    },
    CategoryRow {
        toolbox: "stats",
        subcategory: "Logical reductions",
        names: &["all", "any"],
    },
    CategoryRow {
        toolbox: "stats",
        subcategory: "Histograms",
        names: &["hist", "histogram"],
    },
    // ── finance ──────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "finance",
        subcategory: "Growth and cash flow",
        names: &["cumprod", "npv", "irr"],
    },
    // ── robotics ─────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "robotics",
        subcategory: "Angle wrapping",
        names: &["wrapToPi", "wrapTo2Pi", "wrapTo180", "wrapTo360"],
    },
    CategoryRow {
        toolbox: "robotics",
        subcategory: "Rotations and quaternions",
        names: &[
            "rotx",
            "roty",
            "rotz",
            "quaternion",
            "quatnormalize",
            "quatconj",
            "quatmultiply",
            "quatrotate",
            "quat2rotm",
            "rotm2quat",
            "eul2quat",
            "quat2eul",
            "eul2rotm",
            "rotm2eul",
            "slerp",
        ],
    },
    CategoryRow {
        toolbox: "robotics",
        subcategory: "Homogeneous transforms",
        names: &[
            "trvec2tform",
            "tform2trvec",
            "rotm2tform",
            "tform2rotm",
            "tformmul",
            "tforminv",
        ],
    },
    CategoryRow {
        toolbox: "robotics",
        subcategory: "Kinematics",
        names: &["fkine_dh", "fkine_joints", "numjac", "ikine_dls"],
    },
    // ── sparse ───────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "sparse",
        subcategory: "Construction",
        names: &[
            "sparse",
            "sparsevec",
            "speye",
            "spzeros",
            "spdiags",
            "sprand",
        ],
    },
    CategoryRow {
        toolbox: "sparse",
        subcategory: "Inspection",
        names: &["full", "nnz", "issparse", "nonzeros", "find"],
    },
    CategoryRow {
        toolbox: "sparse",
        subcategory: "Solvers",
        names: &[
            "spsolve",
            "chol",
            "decomposition",
            "lu",
            "solve",
            "pcg",
            "ichol",
        ],
    },
    CategoryRow {
        toolbox: "sparse",
        subcategory: "Discrete Laplacians",
        names: &[
            "laplacian_1d",
            "laplacian_2d",
            "laplacian_3d",
            "laplacian_eps_2d",
            "laplacian_eps_3d",
            "laplacian_scpml_2d",
            "scpml_stretch",
            "pin_dirichlet",
        ],
    },
    CategoryRow {
        toolbox: "sparse",
        subcategory: "Index helpers",
        names: &["ij2k", "k2ij", "ijk2k", "k2ijk"],
    },
    // ── dsp ──────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "dsp",
        subcategory: "FIR design",
        names: &[
            "fir_lowpass",
            "fir_highpass",
            "fir_bandpass",
            "fir_notch",
            "fir_lowpass_kaiser",
            "fir_highpass_kaiser",
            "fir_bandpass_kaiser",
            "firpm",
            "firpmq",
            "window",
        ],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "Channel coding",
        names: &["poly2trellis", "istrellis", "vitdec"],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "IIR design",
        names: &["butterworth_lowpass", "butterworth_highpass"],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "Filtering",
        names: &[
            "freqz", "filter", "filtfilt", "convolve", "xcorr", "xcov", "upfirdn",
        ],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "Streaming",
        names: &["state_init", "filter_stream"],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "Fixed-point",
        names: &["qfmt", "quantize", "qadd", "qmul", "qconv", "snr"],
    },
    CategoryRow {
        toolbox: "dsp",
        subcategory: "Utility",
        names: &["mag2db"],
    },
    // ── spectral ─────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "spectral",
        subcategory: "FFT",
        names: &["fft", "ifft", "fftshift", "fftfreq", "spectrum"],
    },
    CategoryRow {
        toolbox: "spectral",
        subcategory: "Power spectral density",
        names: &["pwelch", "pwelch_stream_init", "pwelch_stream"],
    },
    CategoryRow {
        toolbox: "spectral",
        subcategory: "Short-time Fourier",
        names: &[
            "stft",
            "spectrogram",
            "waterfall",
            "stft_stream_init",
            "stft_stream",
            "waterfall_stream_init",
            "waterfall_stream",
        ],
    },
    CategoryRow {
        toolbox: "spectral",
        subcategory: "Continuous wavelet",
        names: &["cwt", "scalogram", "cwt_stream_init", "cwt_stream"],
    },
    // ── controls ─────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "controls",
        subcategory: "Models",
        names: &["tf", "tfdata", "ss", "pole", "zero", "c2d", "d2c"],
    },
    CategoryRow {
        toolbox: "controls",
        subcategory: "Analysis",
        names: &[
            "ctrb", "obsv", "bode", "nyquist", "step", "freqresp", "rlocus", "margin",
        ],
    },
    CategoryRow {
        toolbox: "controls",
        subcategory: "Design",
        names: &["lqr", "dlqr", "place", "care", "dare", "lyap", "gram"],
    },
    CategoryRow {
        toolbox: "controls",
        subcategory: "Simulation",
        names: &["rk4", "odeset", "ode45", "ode23"],
    },
    // ── estimation ───────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "estimation",
        subcategory: "Steady-state design",
        names: &["lqe", "kalman"],
    },
    CategoryRow {
        toolbox: "estimation",
        subcategory: "Kalman steps",
        names: &["kf_predict", "kf_update", "ekf_predict", "ekf_update"],
    },
    CategoryRow {
        toolbox: "estimation",
        subcategory: "AHRS / IMU",
        names: &["madgwick", "mahony"],
    },
    // ── rf ───────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "rf",
        subcategory: "Networks",
        names: &[
            "sparameters",
            "nports",
            "freqs",
            "parameter_type",
            "interp_freq",
        ],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Indexing",
        names: &["sij", "s11", "s12", "s21", "s22"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Conversions",
        names: &["s2z", "z2s", "s2y", "y2s", "s2t", "t2s", "s2abcd", "abcd2s"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Network operations",
        names: &["cascade", "deembed", "newref"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Smith chart",
        names: &["smith", "marker", "smith_circle"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Network plots",
        names: &["rfplot"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Analysis",
        names: &[
            "vswr",
            "return_loss",
            "insertion_loss",
            "gammain",
            "gammaout",
        ],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Stability & gain",
        names: &[
            "stabilityk",
            "stabilitymu",
            "gammams",
            "gammaml",
            "gainmax",
            "stability_circles",
            "gain_circles",
        ],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Noise",
        names: &["noise_freqs", "nfmin", "gamma_opt", "rn", "has_noise"],
    },
    CategoryRow {
        toolbox: "rf",
        subcategory: "Time domain & mixed-mode",
        names: &["s2td", "s2smm", "smm2s"],
    },
    // ── pde ──────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "pde",
        subcategory: "Vector calculus (2-D)",
        names: &["gradient", "divergence", "curl"],
    },
    CategoryRow {
        toolbox: "pde",
        subcategory: "Vector calculus (3-D)",
        names: &["gradient3", "divergence3", "curl3"],
    },
    CategoryRow {
        toolbox: "pde",
        subcategory: "FDTD (3-D)",
        names: &[
            "fdtd3d",
            "fdtd_info",
            "fdtd_media",
            "fdtd_pec",
            "fdtd_cpml",
            "gaussian_pulse",
            "fdtd_source",
            "fdtd_port",
            "fdtd_probe",
            "fdtd_run",
            "fdtd_step",
            "fdtd_record",
            "fdtd_s11",
            "fdtd_slice",
            "fdtd_ntff",
            "fdtd_farfield",
        ],
    },
    // ── plot ─────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "plot",
        subcategory: "Line & scatter",
        names: &[
            "plot", "stem", "errorbar", "bar", "scatter", "hline", "yline", "plotdb",
        ],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Heatmaps & images",
        names: &["heatmap", "image", "imagesc"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Surface (3-D)",
        names: &["surf"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Logarithmic & polar",
        names: &["loglog", "semilogx", "semilogy", "polar"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Contours & vector fields",
        names: &["contour", "contourf", "quiver", "streamplot"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Geometry masks",
        names: &["rect_mask", "disk_mask", "polygon_mask"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Animation",
        names: &["frame", "saveanim"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Export",
        names: &["savefig"],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Figure controls",
        names: &[
            "figure",
            "clf",
            "close",
            "hold",
            "grid",
            "axis",
            "set_default_axis",
            "xlabel",
            "ylabel",
            "title",
            "xlim",
            "ylim",
            "subplot",
            "legend",
        ],
    },
    CategoryRow {
        toolbox: "plot",
        subcategory: "Live plotting",
        names: &[
            "figure_live",
            "plot_update",
            "plot_update_heatmap",
            "plot_labels",
            "plot_limits",
            "figure_draw",
            "figure_close",
        ],
    },
    // The `rustlab-viewer` binary (separate crate) is the external interactive
    // backend. The `viewer` builtin is the in-REPL command that routes plots to
    // it. `rustlab run --plot viewer` does the same from a script. See `help
    // viewer` for the full workflow and `rustlab-viewer --help` for socket and
    // named-session flags.
    CategoryRow {
        toolbox: "plot",
        subcategory: "External viewer (rustlab-viewer)",
        names: &["viewer", "remote"],
    },
    // ── audio ────────────────────────────────────────────────────────────
    CategoryRow {
        toolbox: "audio",
        subcategory: "I/O",
        names: &["audio_in", "audio_out", "audio_read", "audio_write"],
    },
];

/// Toolbox display order. Drives the order of section headers in
/// `print_help_list` and the `rustlab docs` listing, and the order of
/// toolboxes in `print_help_detail` when the topic matches a toolbox name.
pub static TOOLBOXES: &[&str] = &[
    "language",
    "math",
    "linalg",
    "stats",
    "finance",
    "robotics",
    "sparse",
    "dsp",
    "spectral",
    "controls",
    "estimation",
    "rf",
    "pde",
    "plot",
    "audio",
];

/// Return the toolbox name that owns `entry_name`, or `"uncategorized"` if
/// the name does not appear in any `CategoryRow`. Used by `docs --json` and
/// by external tooling that wants per-entry category metadata without
/// re-implementing the CATEGORIES table.
pub fn category_of(entry_name: &str) -> &'static str {
    for row in CATEGORIES {
        if row.names.iter().any(|n| *n == entry_name) {
            return row.toolbox;
        }
    }
    "uncategorized"
}

/// Return the subcategory string for `entry_name`, or `""` if the name does
/// not appear in any `CategoryRow`.
pub fn subcategory_of(entry_name: &str) -> &'static str {
    for row in CATEGORIES {
        if row.names.iter().any(|n| *n == entry_name) {
            return row.subcategory;
        }
    }
    ""
}

pub fn print_help_list() {
    println!();
    println!(
        "  {:<26}  {}",
        color::bold("Command / Topic"),
        color::bold("Description")
    );
    println!("  {}", color::dim(&"-".repeat(60)));

    for tb in TOOLBOXES {
        let rows: Vec<&CategoryRow> = CATEGORIES.iter().filter(|r| r.toolbox == *tb).collect();
        if rows.is_empty() {
            continue;
        }
        println!("\n  {}", color::bold_yellow(tb));
        for row in rows {
            if !row.subcategory.is_empty() {
                println!("    {}", color::dim(row.subcategory));
            }
            for &n in row.names {
                if let Some(e) = HELP.iter().find(|e| e.name == n) {
                    println!("      {:<22}  {}", color::cyan(e.name), e.brief);
                }
            }
        }
    }
    println!();
    println!(
        "  Type  {}  or  {}  for details, or pass a toolbox name (e.g. {}).",
        color::bold("help <command>"),
        color::bold("? <command>"),
        color::bold("help dsp"),
    );
    println!();
}

/// Print the detail block for one builtin. If `topic` matches a toolbox name
/// (case-insensitive) instead, list all entries in that toolbox grouped by
/// subcategory. If it matches only a subcategory string, list that
/// subcategory. Returns `true` on a hit, `false` when nothing matched.
pub fn print_help_detail(topic: &str) -> bool {
    if let Some(e) = HELP.iter().find(|e| e.name == topic) {
        println!();
        println!("  {}  —  {}", color::bold_cyan(e.name), e.brief);
        let cat = category_of(e.name);
        let sub = subcategory_of(e.name);
        if cat != "uncategorized" {
            let crumb = if sub.is_empty() {
                cat.to_string()
            } else {
                format!("{} / {}", cat, sub)
            };
            println!("  {}", color::dim(&crumb));
        }
        println!();
        for line in e.detail.lines() {
            println!("  {}", line);
        }
        println!();
        return true;
    }

    // Toolbox name (case-insensitive).
    if let Some(&tb) = TOOLBOXES.iter().find(|t| t.eq_ignore_ascii_case(topic)) {
        let rows: Vec<&CategoryRow> = CATEGORIES.iter().filter(|r| r.toolbox == tb).collect();
        if !rows.is_empty() {
            println!();
            println!("  {}", color::bold_yellow(tb));
            for row in rows {
                if !row.subcategory.is_empty() {
                    println!("    {}", color::dim(row.subcategory));
                }
                for &n in row.names {
                    if let Some(e) = HELP.iter().find(|e| e.name == n) {
                        println!("      {:<22}  {}", color::cyan(e.name), e.brief);
                    }
                }
            }
            println!();
            return true;
        }
    }

    // Subcategory name (case-insensitive) — any row whose subcategory matches.
    let sub_rows: Vec<&CategoryRow> = CATEGORIES
        .iter()
        .filter(|r| !r.subcategory.is_empty() && r.subcategory.eq_ignore_ascii_case(topic))
        .collect();
    if !sub_rows.is_empty() {
        println!();
        for row in sub_rows {
            println!(
                "  {} / {}",
                color::bold_yellow(row.toolbox),
                color::dim(row.subcategory)
            );
            for &n in row.names {
                if let Some(e) = HELP.iter().find(|e| e.name == n) {
                    println!("      {:<22}  {}", color::cyan(e.name), e.brief);
                }
            }
        }
        println!();
        return true;
    }

    println!(
        "No help found for '{}'.  Type {} for a full list.",
        color::yellow(&format!("'{}'", topic)),
        color::bold("'help'")
    );
    false
}

#[cfg(test)]
mod history_arg_tests {
    use super::*;

    #[test]
    fn bare_history_lists_everything() {
        assert_eq!(parse_history_arg(""), HistoryArg::All);
        assert_eq!(parse_history_arg("   "), HistoryArg::All);
    }

    #[test]
    fn positive_count_limits_the_listing() {
        assert_eq!(parse_history_arg("5"), HistoryArg::Last(5));
        assert_eq!(parse_history_arg("  20  "), HistoryArg::Last(20));
    }

    #[test]
    fn clear_is_recognised() {
        assert_eq!(parse_history_arg("clear"), HistoryArg::Clear);
        assert_eq!(parse_history_arg(" clear "), HistoryArg::Clear);
    }

    #[test]
    fn zero_and_junk_are_rejected() {
        // Zero would print nothing at all — that's a typo, not a request.
        assert_eq!(parse_history_arg("0"), HistoryArg::Bad("0".to_string()));
        assert_eq!(parse_history_arg("-3"), HistoryArg::Bad("-3".to_string()));
        assert_eq!(parse_history_arg("2.5"), HistoryArg::Bad("2.5".to_string()));
        assert_eq!(parse_history_arg("all"), HistoryArg::Bad("all".to_string()));
    }
}

#[cfg(test)]
mod help_coverage_tests {
    use super::*;
    use rustlab_script::eval::BuiltinRegistry;
    use std::collections::HashSet;

    /// HELP topics that are not `BuiltinRegistry` entries.
    ///
    /// The first group is callables the evaluator dispatches itself, ahead
    /// of the registry. The rest are language keywords, constants, and REPL
    /// topics. A new HELP name must be a registered builtin or added here.
    const HELP_NOT_REGISTERED: &[&str] = &[
        "^",
        "Inf",
        "NaN",
        "arrayfun",
        "cache",
        "cd",
        "chained_index",
        "clf",
        "clear",
        "compound_assign",
        "e",
        "elseif",
        "feval",
        "for",
        "format",
        "function",
        "fzero",
        "fminsearch",
        "history",
        "i / j",
        "if",
        "index",
        "index_assign",
        "ls",
        "lsqcurvefit",
        "lsqnonlin",
        "ode23",
        "ode45",
        "odeset",
        "optimget",
        "optimset",
        "parmap",
        "parsum",
        "pcg",
        "pi",
        "profile",
        "profile_report",
        "pwd",
        "range",
        "remote",
        "rk4",
        "run",
        "rustlabrc",
        "stdin",
        "str_index",
        "switch",
        "underscores",
        "viewer",
        "widget",
    ];

    #[test]
    fn help_names_are_unique() {
        let mut seen = HashSet::new();
        let mut dups = Vec::new();
        for entry in HELP {
            if !seen.insert(entry.name) {
                dups.push(entry.name);
            }
        }
        assert!(dups.is_empty(), "duplicate HELP names: {dups:?}");
    }

    #[test]
    fn every_builtin_has_a_help_entry() {
        let reg = BuiltinRegistry::with_defaults();
        let help: HashSet<&str> = HELP.iter().map(|e| e.name).collect();
        let mut missing: Vec<String> = reg
            .all_names()
            .into_iter()
            .filter(|n| !help.contains(n.as_str()))
            .collect();
        missing.sort();
        assert!(
            missing.is_empty(),
            "registry names with no HELP entry: {missing:?}"
        );
    }

    #[test]
    fn callable_help_is_registered_or_allowlisted() {
        let reg = BuiltinRegistry::with_defaults();
        let allow: HashSet<&str> = HELP_NOT_REGISTERED.iter().copied().collect();
        assert_eq!(
            allow.len(),
            HELP_NOT_REGISTERED.len(),
            "HELP_NOT_REGISTERED contains duplicates"
        );

        let mut stale = Vec::new();
        let mut registered = Vec::new();
        for name in HELP_NOT_REGISTERED {
            if !HELP.iter().any(|e| e.name == *name) {
                stale.push(*name);
            }
            if reg.contains(name) {
                registered.push(*name);
            }
        }
        assert!(
            stale.is_empty(),
            "allowlist names with no HELP entry: {stale:?}"
        );
        assert!(
            registered.is_empty(),
            "allowlist names that are registered builtins (drop them from HELP_NOT_REGISTERED): {registered:?}"
        );

        let mut stray = Vec::new();
        for entry in HELP {
            if !reg.contains(entry.name) && !allow.contains(entry.name) {
                stray.push(entry.name);
            }
        }
        stray.sort();
        stray.dedup();
        assert!(
            stray.is_empty(),
            "HELP names neither registered nor on HELP_NOT_REGISTERED \
             (arrayfun, feval, fzero, parmap, profile, profile_report, rk4, widget, \
             plus language keywords): {stray:?}"
        );
    }

    /// Every entry in `HELP` must appear in exactly one `CategoryRow`. Catches
    /// drift when new builtins are added without a category, and detects
    /// accidental duplicate listings.
    #[test]
    fn every_help_entry_has_exactly_one_category() {
        let mut seen: std::collections::HashMap<&str, Vec<&str>> = Default::default();
        for row in CATEGORIES {
            for &n in row.names {
                seen.entry(n).or_default().push(row.toolbox);
            }
        }
        let mut missing: Vec<&str> = Vec::new();
        let mut duplicates: Vec<String> = Vec::new();
        for entry in HELP {
            match seen.get(entry.name) {
                None => missing.push(entry.name),
                Some(boxes) if boxes.len() > 1 => {
                    duplicates.push(format!("{} → {:?}", entry.name, boxes));
                }
                _ => {}
            }
        }
        assert!(
            missing.is_empty(),
            "help entries with no toolbox assignment: {:?}",
            missing
        );
        assert!(
            duplicates.is_empty(),
            "help entries listed in multiple toolboxes: {:?}",
            duplicates
        );
    }

    /// Every `CategoryRow.names` entry must refer to a real `HELP` entry.
    #[test]
    fn every_category_name_resolves_to_a_help_entry() {
        let known: HashSet<&str> = HELP.iter().map(|e| e.name).collect();
        let mut unknown: Vec<&str> = Vec::new();
        for row in CATEGORIES {
            for &n in row.names {
                if !known.contains(n) {
                    unknown.push(n);
                }
            }
        }
        assert!(
            unknown.is_empty(),
            "categories reference names that do not exist in HELP: {:?}",
            unknown
        );
    }

    /// Every toolbox listed in `TOOLBOXES` must own at least one row, and
    /// every row's toolbox must be in `TOOLBOXES`.
    #[test]
    fn toolboxes_and_rows_agree() {
        let row_boxes: HashSet<&str> = CATEGORIES.iter().map(|r| r.toolbox).collect();
        let listed: HashSet<&str> = TOOLBOXES.iter().copied().collect();
        let unused: Vec<&&str> = TOOLBOXES
            .iter()
            .filter(|t| !row_boxes.contains(*t))
            .collect();
        let undeclared: Vec<&&str> = row_boxes.iter().filter(|t| !listed.contains(*t)).collect();
        assert!(unused.is_empty(), "toolboxes with no rows: {:?}", unused);
        assert!(
            undeclared.is_empty(),
            "rows reference toolboxes missing from TOOLBOXES: {:?}",
            undeclared
        );
    }
}

// ─── Tab completion helper ────────────────────────────────────────────────────

#[derive(Helper, Hinter, Validator)]
struct ReplHelper {
    file_completer: FilenameCompleter,
    #[rustyline(Hinter)]
    hinter: HistoryHinter,
    /// Workspace identifiers (vars + user fns) — refreshed after each eval.
    names: Vec<String>,
}

impl ReplHelper {
    fn new() -> Self {
        Self {
            file_completer: FilenameCompleter::new(),
            hinter: HistoryHinter::new(),
            names: Vec::new(),
        }
    }

    fn sync(&mut self, ev: &Evaluator) {
        self.names = ev.vars().iter().map(|(n, _)| n.to_string()).collect();
        self.names
            .extend(ev.user_fn_names().iter().map(|n| n.to_string()));
        self.names.sort();
    }
}

impl Highlighter for ReplHelper {
    fn highlight_prompt<'b, 's: 'b, 'p: 'b>(
        &'s self,
        prompt: &'p str,
        _default: bool,
    ) -> std::borrow::Cow<'b, str> {
        if color::is_color_enabled() {
            if prompt == ">> " {
                std::borrow::Cow::Owned(color::bold_cyan(prompt))
            } else if prompt == ".. " {
                std::borrow::Cow::Owned(color::dim(prompt))
            } else {
                std::borrow::Cow::Borrowed(prompt)
            }
        } else {
            std::borrow::Cow::Borrowed(prompt)
        }
    }

    fn highlight_hint<'h>(&self, hint: &'h str) -> std::borrow::Cow<'h, str> {
        // Dim the inline history hint so it reads as a ghost suggestion.
        std::borrow::Cow::Owned(format!("\x1b[2m{hint}\x1b[0m"))
    }
}

/// Returns true when the cursor is inside an unclosed double-quoted string,
/// meaning Tab should complete a file path.
fn inside_string(s: &str) -> bool {
    s.chars().filter(|&c| c == '"').count() % 2 == 1
}

/// Builtin names drawn from the help table, for identifier completion.
fn builtin_names() -> Vec<&'static str> {
    HELP.iter().map(|e| e.name).collect()
}

impl Completer for ReplHelper {
    type Candidate = Pair;

    fn complete(
        &self,
        line: &str,
        pos: usize,
        ctx: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let s = &line[..pos];

        // ── run <path>  or  ls/cd <path> — filesystem, no quotes ─────────────
        let is_path_cmd = s.starts_with("run ") || s.starts_with("ls ") || s.starts_with("cd ");
        if is_path_cmd || inside_string(s) {
            return self.file_completer.complete(line, pos, ctx);
        }

        // ── help <topic> ──────────────────────────────────────────────────────
        let help_prefix = s.strip_prefix("help ").or_else(|| s.strip_prefix("? "));
        if let Some(rest) = help_prefix {
            let candidates = builtin_names()
                .into_iter()
                .filter(|n| n.starts_with(rest))
                .map(|n| Pair {
                    display: n.to_string(),
                    replacement: n.to_string(),
                })
                .collect();
            return Ok((pos - rest.len(), candidates));
        }

        // ── bare identifier — workspace vars/fns + builtins ───────────────────
        let word_start = s
            .rfind(|c: char| !c.is_alphanumeric() && c != '_')
            .map(|i| i + 1)
            .unwrap_or(0);
        let prefix = &s[word_start..];

        if prefix.is_empty() {
            return Ok((pos, vec![]));
        }

        let builtins = builtin_names();
        let mut candidates: Vec<Pair> = self
            .names
            .iter()
            .filter(|n| n.starts_with(prefix))
            .map(|n| Pair {
                display: n.clone(),
                replacement: n.clone(),
            })
            .collect();
        for name in builtins {
            if name.starts_with(prefix) && !self.names.iter().any(|n| n == name) {
                candidates.push(Pair {
                    display: name.to_string(),
                    replacement: name.to_string(),
                });
            }
        }
        candidates.sort_by(|a, b| a.replacement.cmp(&b.replacement));
        Ok((word_start, candidates))
    }
}

// ─── REPL ─────────────────────────────────────────────────────────────────────

#[derive(Args, Default)]
pub struct ReplArgs {
    /// Connect to a running rustlab-viewer at startup, so plots render there
    /// from the first command (same as typing `viewer on`). Falls back to the
    /// TUI with a warning if no viewer answers.
    #[arg(long)]
    pub viewer: bool,

    /// With `--viewer`, connect to a named viewer session.
    ///
    /// Note: named sessions derive their socket from the uid and name, so they
    /// ignore RUSTLAB_VIEWER_SOCK — over an SSH forward, use the plain
    /// `--viewer` form.
    #[arg(long, value_name = "NAME", requires = "viewer")]
    pub viewer_name: Option<String>,

    /// Starting preference on for the SQLite function cache (same as
    /// `[cache] enabled = true`). An explicit `cache enable` opens the
    /// store even without this flag.
    #[arg(long, conflicts_with = "no_cache")]
    pub cache: bool,

    /// Hard-deny the SQLite function cache. Blocks `cache enable`.
    #[arg(long, conflicts_with = "cache")]
    pub no_cache: bool,
}

type ReplEditor = Editor<ReplHelper, DefaultHistory>;

thread_local! {
    static REPL_EDITOR: RefCell<Option<ReplEditor>> = RefCell::new(None);
}

fn with_repl_editor<R>(f: impl FnOnce(&mut ReplEditor) -> R) -> R {
    REPL_EDITOR.with(|slot| {
        let mut guard = slot.borrow_mut();
        f(guard.as_mut().expect("REPL editor is installed"))
    })
}

/// `true` when history should be loaded and saved.
///
/// The rc key defaults to on. `RUSTLAB_NO_HISTORY` forces off when it is
/// `1`, `true`, `yes`, or `on` (any case). The environment wins, so a
/// secret-bearing shell can disable the file even if the rc key is true.
pub(crate) fn history_enabled_from(rc: Option<bool>, env: Option<&str>) -> bool {
    if env_forces_history_off(env) {
        false
    } else {
        rc.unwrap_or(true)
    }
}

fn env_forces_history_off(env: Option<&str>) -> bool {
    match env.map(str::trim) {
        Some("1") => true,
        Some(s)
            if s.eq_ignore_ascii_case("true")
                || s.eq_ignore_ascii_case("yes")
                || s.eq_ignore_ascii_case("on") =>
        {
            true
        }
        _ => false,
    }
}

/// Owner-only mode on an existing history file. A disabled history does
/// not create, rewrite, or chmod the file.
pub(crate) fn restrict_history_permissions(
    path: &std::path::Path,
    enabled: bool,
) -> std::io::Result<()> {
    if !enabled || !path.exists() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(path, perms)?;
    }
    Ok(())
}

fn install_keyboard_hooks() {
    rustlab_script::set_keyboard_line_reader(|prompt| {
        with_repl_editor(|rl| match rl.readline(prompt) {
            Ok(line) => {
                if !line.trim().is_empty() {
                    rl.add_history_entry(line.trim()).ok();
                }
                Ok(Some(line))
            }
            Err(ReadlineError::Eof) => Ok(None),
            Err(ReadlineError::Interrupted) => Ok(Some(String::new())),
            Err(e) => Err(rustlab_script::ScriptError::runtime(format!(
                "readline: {e}"
            ))),
        })
    });
    rustlab_script::set_keyboard_handler(|ev| ev.keyboard_session());
}

fn clear_keyboard_hooks() {
    rustlab_script::clear_keyboard_handler();
    rustlab_script::clear_keyboard_line_reader();
}

/// Saves history (when enabled) and drops the editor, including on early return.
struct HistoryFlush {
    path: std::path::PathBuf,
    enabled: bool,
}

impl Drop for HistoryFlush {
    fn drop(&mut self) {
        clear_keyboard_hooks();
        let Some(mut rl) = REPL_EDITOR.with(|slot| slot.borrow_mut().take()) else {
            return;
        };
        if self.enabled {
            let _ = rl.save_history(&self.path);
            let _ = restrict_history_permissions(&self.path, true);
        }
    }
}

pub fn execute(args: ReplArgs, settings: &rustlab_config::UserSettings) -> Result<()> {
    println!(
        "rustlab {} — type {} or {} for help, {} or Ctrl+D to quit",
        color::bold_green(env!("CARGO_PKG_VERSION")),
        color::bold("'help'"),
        color::bold("'?'"),
        color::bold("'exit'")
    );
    println!(
        "{}\n",
        color::dim("Tip: end a line with ; to suppress output")
    );

    let history_limit = settings.history_limit();
    let config = Config::builder()
        .completion_type(CompletionType::List)
        // rustyline defaults to 100 remembered lines, which `history` makes
        // visible — and 100 is a short memory for a session that spans days.
        // Override via `[repl] history_limit` in ~/.rustlabrc.
        .max_history_size(history_limit)?
        .build();
    let mut rl = Editor::with_config(config)?;
    rl.set_helper(Some(ReplHelper::new()));
    rustlab_script::set_host_persistent_cache_policy(super::run::persistent_cache_policy(
        args.cache,
        args.no_cache,
        settings,
    ));
    let mut ev = Evaluator::new();
    ev.color_output = color::is_color_enabled();

    connect_viewer_at_startup(&args, settings);

    let hist_path = std::env::var_os("HOME")
        .map(|h| std::path::PathBuf::from(h).join(".rustlab_history"))
        .unwrap_or_else(|| std::path::PathBuf::from(".rustlab_history"));
    let record_history = history_enabled_from(
        settings.repl.history,
        std::env::var("RUSTLAB_NO_HISTORY").ok().as_deref(),
    );
    if record_history {
        // Tighten a file left behind by an older build before reading it.
        let _ = restrict_history_permissions(&hist_path, true);
        let _ = rl.load_history(&hist_path);
    }
    REPL_EDITOR.with(|slot| *slot.borrow_mut() = Some(rl));
    install_keyboard_hooks();
    let _flush = HistoryFlush {
        path: hist_path,
        enabled: record_history,
    };

    let prompt = ">> ";
    let cont_prompt = ".. ";

    loop {
        // A plot abort stops the rest of that line. The next prompt is a
        // new command, so a leftover flag must not kill it.
        rustlab_plot::clear_plot_interrupt();
        match with_repl_editor(|rl| rl.readline(prompt)) {
            Ok(line) => {
                let trimmed = line.trim();

                if trimmed.is_empty() {
                    continue;
                }

                with_repl_editor(|rl| {
                    rl.add_history_entry(trimmed).ok();
                });

                if trimmed == "exit" || trimmed == "quit" {
                    break;
                }

                // help / ?
                if trimmed == "help" || trimmed == "?" {
                    print_help_list();
                    continue;
                }
                if let Some(topic) = trimmed
                    .strip_prefix("help ")
                    .or_else(|| trimmed.strip_prefix("? "))
                {
                    print_help_detail(topic.trim());
                    continue;
                }

                // whos
                if trimmed == "whos" {
                    print_whos(&ev);
                    continue;
                }

                // clear
                if trimmed == "clear" {
                    ev.clear_vars();
                    with_repl_editor(|rl| {
                        if let Some(h) = rl.helper_mut() {
                            h.sync(&ev);
                        }
                    });
                    continue;
                }

                // run <file>
                // Outside a path jail the evaluator moves to the script
                // directory for the call and restores the previous one.
                // Interactive cache opt-in does not apply inside the file
                // (exec_run_path clears the flag for the duration).
                if let Some(path) = trimmed.strip_prefix("run ") {
                    let path = path.trim();
                    if let Err(e) = ev.exec_run_path(path) {
                        report_repl_stop(e);
                    }
                    with_repl_editor(|rl| {
                        if let Some(h) = rl.helper_mut() {
                            h.sync(&ev);
                        }
                    });
                    continue;
                }

                // directory commands
                if trimmed == "pwd" {
                    cmd_pwd();
                    continue;
                }
                if trimmed == "cd" {
                    cmd_cd("");
                    continue;
                }
                if let Some(path) = trimmed.strip_prefix("cd ") {
                    cmd_cd(path.trim());
                    continue;
                }
                if trimmed == "ls" {
                    cmd_ls("");
                    continue;
                }
                if let Some(path) = trimmed.strip_prefix("ls ") {
                    cmd_ls(path.trim());
                    continue;
                }

                // history [n | clear]
                if trimmed == "history" || trimmed.starts_with("history ") {
                    let arg = trimmed.strip_prefix("history").unwrap_or("");
                    with_repl_editor(|rl| match parse_history_arg(arg) {
                        HistoryArg::All => cmd_history(rl.history(), None),
                        HistoryArg::Last(n) => cmd_history(rl.history(), Some(n)),
                        HistoryArg::Clear => {
                            // Clears the in-memory list; the emptied list is
                            // what gets written back to ~/.rustlab_history on
                            // exit when history is enabled.
                            if let Err(e) = rl.clear_history() {
                                eprintln!("history: clear: {e}");
                            } else {
                                println!("{}", color::dim("history cleared"));
                            }
                        }
                        HistoryArg::Bad(a) => {
                            eprintln!("history: {a}: expected a positive count or 'clear'")
                        }
                    });
                    continue;
                }

                // Top-level while / if / for / switch / function, an open
                // bracket, an unterminated string, or a trailing `...`
                // keep the prompt at `.. ` until `statement_ready`. A
                // one-line `if cond, body; end` is ready immediately.
                // Bracketed paste arrives as one readline result and is
                // judged as a whole. Ctrl-C abandons the buffer.
                let mut source = line;
                if !source.ends_with('\n') {
                    source.push('\n');
                }
                let mut abandoned = false;
                while !rustlab_script::statement_ready(&source) {
                    match with_repl_editor(|rl| rl.readline(cont_prompt)) {
                        Ok(cont) => {
                            if !cont.trim().is_empty() {
                                with_repl_editor(|rl| {
                                    rl.add_history_entry(cont.trim()).ok();
                                });
                            }
                            source.push_str(&cont);
                            source.push('\n');
                        }
                        Err(ReadlineError::Interrupted) => {
                            println!("(interrupted)");
                            abandoned = true;
                            break;
                        }
                        Err(ReadlineError::Eof) => {
                            println!("(eof)");
                            abandoned = true;
                            break;
                        }
                        Err(e) => {
                            eprintln!("readline error: {e}");
                            abandoned = true;
                            break;
                        }
                    }
                }
                if abandoned {
                    continue;
                }

                match lexer::tokenize(&source).and_then(|tokens| parser::parse(tokens)) {
                    Ok(stmts) => {
                        for stmt in &stmts {
                            if let Err(e) = ev.exec_stmt(stmt) {
                                let stop = matches!(
                                    e,
                                    rustlab_script::ScriptError::Interrupted
                                        | rustlab_script::ScriptError::Cancelled
                                );
                                report_repl_stop(e);
                                if stop {
                                    break;
                                }
                            }
                        }
                        with_repl_editor(|rl| {
                            if let Some(h) = rl.helper_mut() {
                                h.sync(&ev);
                            }
                        });
                    }
                    Err(e) => eprintln!("{} {}", color::bold_red("error:"), e),
                }
                // Interactive users get plot-skip warnings promptly, per
                // statement — but a `quiver(...); savefig(...)` line (or
                // a `run file.rlab` whose script saves its figures) stays
                // silent because savefig cleared the pending set.
                rustlab_plot::emit_pending_terminal_skips();
            }
            Err(ReadlineError::Interrupted) => {
                // Ctrl+C — clear current input, continue
                println!("(interrupted)");
            }
            Err(ReadlineError::Eof) => {
                // Ctrl+D — exit
                break;
            }
            Err(e) => {
                eprintln!("readline error: {}", e);
                break;
            }
        }
    }

    println!("{}", color::dim("bye"));
    Ok(())
}

/// `input` at EOF stays at `>> ` and prints `(eof)`. `dbquit` leaves
/// the process with status 1. Other errors are printed and the REPL stays.
fn report_repl_stop(e: rustlab_script::ScriptError) {
    match e {
        rustlab_script::ScriptError::InputEof => println!("(eof)"),
        rustlab_script::ScriptError::DbQuit => {
            eprintln!("{} keyboard: dbquit", color::bold_red("error:"));
            std::process::exit(1);
        }
        rustlab_script::ScriptError::AudioEof | rustlab_script::ScriptError::Interrupted => {}
        other => eprintln!("{} {}", color::bold_red("error:"), other),
    }
}

/// Which viewer to connect to at REPL startup, if any: `--viewer` /
/// `--viewer-name` on the command line win; otherwise `[viewer]
/// auto_connect` / `name` from ~/.rustlabrc (the rc name is ignored when
/// `RUSTLAB_VIEWER_SOCK` is set — see `run::rc_viewer_name`). `None` = stay
/// in the TUI; `Some(None)` = default session; `Some(Some(name))` = named.
fn viewer_startup_choice<'a>(
    args: &'a ReplArgs,
    settings: &'a rustlab_config::UserSettings,
) -> Option<Option<&'a str>> {
    if !(args.viewer || settings.viewer_auto_connect()) {
        return None;
    }
    Some(
        args.viewer_name
            .as_deref()
            .or(crate::commands::run::rc_viewer_name(settings)),
    )
}

/// Connect through the run command's routine so `repl --viewer`, the rc
/// key, and `run --plot viewer` connect, fall back, and report identically.
fn connect_viewer_at_startup(args: &ReplArgs, settings: &rustlab_config::UserSettings) {
    if let Some(name) = viewer_startup_choice(args, settings) {
        crate::commands::run::apply_plot_mode(crate::commands::run::PlotMode::Viewer, name);
    }
}

#[cfg(test)]
mod viewer_startup_tests {
    use super::*;

    fn rc(auto: bool, name: Option<&str>) -> rustlab_config::UserSettings {
        let mut s = rustlab_config::UserSettings::default();
        s.viewer.auto_connect = Some(auto);
        s.viewer.name = name.map(str::to_string);
        s
    }

    #[test]
    fn cli_flag_wins_over_rc_and_rc_applies_when_flag_absent() {
        // The rc-name rule reads RUSTLAB_VIEWER_SOCK; pin it unset here.
        std::env::remove_var("RUSTLAB_VIEWER_SOCK");
        let none = ReplArgs::default();
        assert_eq!(viewer_startup_choice(&none, &rc(false, None)), None);
        assert_eq!(viewer_startup_choice(&none, &rc(true, None)), Some(None));
        assert_eq!(
            viewer_startup_choice(&none, &rc(true, Some("work"))),
            Some(Some("work"))
        );
        let flag = ReplArgs {
            viewer: true,
            viewer_name: None,
            ..ReplArgs::default()
        };
        assert_eq!(viewer_startup_choice(&flag, &rc(false, None)), Some(None));
        // rc name still fills in when --viewer has no --viewer-name
        assert_eq!(
            viewer_startup_choice(&flag, &rc(false, Some("work"))),
            Some(Some("work"))
        );
        let named = ReplArgs {
            viewer: true,
            viewer_name: Some("lab".into()),
            ..ReplArgs::default()
        };
        assert_eq!(
            viewer_startup_choice(&named, &rc(true, Some("work"))),
            Some(Some("lab"))
        );
    }
}

#[cfg(test)]
mod line_io_tests {
    use super::*;
    use rustlab_script::{classify_keyboard_line, KeyboardLine};
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn keyboard_return_is_resume_and_parses_as_return() {
        assert_eq!(classify_keyboard_line("return"), KeyboardLine::Resume);
        let stmts = parser::parse(lexer::tokenize("return\n").unwrap()).unwrap();
        assert!(matches!(
            stmts[0].kind,
            rustlab_script::ast::StmtKind::Return
        ));
    }

    #[test]
    fn input_eof_is_a_clean_script_exit() {
        let _io = rustlab_script::IoGuard::queue(vec![None]);
        let mut ev = Evaluator::new();
        assert!(run_script_source("x = input(\"p\", \"s\")\n", &mut ev));
        assert!(ev.get("x").is_none());
    }

    fn mode(path: &std::path::Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn history_file_is_owner_only_when_enabled_and_untouched_when_off() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hist");
        assert!(restrict_history_permissions(&path, true).is_ok());
        assert!(!path.exists());

        std::fs::write(&path, "old\n").unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o644);
        std::fs::set_permissions(&path, perms).unwrap();
        restrict_history_permissions(&path, false).unwrap();
        assert_eq!(mode(&path), 0o644);
        let body = std::fs::read_to_string(&path).unwrap();
        assert_eq!(body, "old\n");

        restrict_history_permissions(&path, true).unwrap();
        assert_eq!(mode(&path), 0o600);

        let created = dir.path().join("new");
        {
            let mut f = std::fs::File::create(&created).unwrap();
            writeln!(f, "line").unwrap();
        }
        let mut perms = std::fs::metadata(&created).unwrap().permissions();
        perms.set_mode(0o644);
        std::fs::set_permissions(&created, perms).unwrap();
        restrict_history_permissions(&created, true).unwrap();
        assert_eq!(mode(&created), 0o600);
    }

    #[test]
    fn history_switch_lets_the_environment_force_off() {
        assert!(history_enabled_from(None, None));
        assert!(history_enabled_from(Some(true), None));
        assert!(!history_enabled_from(Some(false), None));
        assert!(!history_enabled_from(Some(true), Some("1")));
        assert!(!history_enabled_from(Some(true), Some("true")));
        assert!(!history_enabled_from(Some(true), Some("TRUE")));
        assert!(!history_enabled_from(Some(true), Some("yes")));
        assert!(!history_enabled_from(Some(true), Some("on")));
        assert!(history_enabled_from(Some(true), Some("0")));
    }
}

#[cfg(test)]
mod whos_preview_tests {
    use super::whos_preview;
    use rustlab_script::Value;

    #[test]
    fn negative_zero_previews_as_zero() {
        assert_eq!(whos_preview(&Value::Scalar(-0.0)), "0");
        let z = num_complex::Complex::new(1.0, -0.0);
        assert_eq!(whos_preview(&Value::Complex(z)), "1+0j");
        let v = ndarray::Array1::from_vec(vec![num_complex::Complex::new(-0.0, 0.0)]);
        assert_eq!(whos_preview(&Value::Vector(v.into())), "[0.0000]");
    }
}
