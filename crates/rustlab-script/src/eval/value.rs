use super::shared::Shared;
use super::table::Table;
use crate::ast::{BinOp, Expr};
use ndarray::{Array1, Array2};
use num_complex::Complex;
use rustlab_core::sparse_solve::{SparseChol, SparseLU};
use rustlab_core::{
    CMatrix, CTensor3, CVector, IntClass, LogicalArray, OverflowMode, SparseMat, SparseVec, C64,
};
use rustlab_dsp::fixed::QFmtSpec;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Cached sparse factorization handle returned by `chol(A)` / `lu(A)` and
/// consumed by `solve(F, b)`. Wraps the underlying `SparseChol`/`SparseLU`
/// in an `Arc` so cloning the `Value` is cheap. Real (`f64`) and complex
/// (`C64`) factor variants are kept separate so the back-solve can route
/// without re-detecting realness on every solve.
#[derive(Debug, Clone)]
pub enum SparseFactor {
    CholReal(Arc<SparseChol<f64>>),
    CholComplex(Arc<SparseChol<C64>>),
    LuReal(Arc<SparseLU<f64>>),
    LuComplex(Arc<SparseLU<C64>>),
}

impl SparseFactor {
    /// "chol" or "lu", for diagnostics and the `Display` impl.
    pub fn kind(&self) -> &'static str {
        match self {
            SparseFactor::CholReal(_) | SparseFactor::CholComplex(_) => "chol",
            SparseFactor::LuReal(_) | SparseFactor::LuComplex(_) => "lu",
        }
    }

    /// "real" or "complex".
    pub fn scalar(&self) -> &'static str {
        match self {
            SparseFactor::CholReal(_) | SparseFactor::LuReal(_) => "real",
            SparseFactor::CholComplex(_) | SparseFactor::LuComplex(_) => "complex",
        }
    }

    /// Dimension `n` of the factored `n×n` matrix.
    pub fn dim(&self) -> usize {
        match self {
            SparseFactor::CholReal(c) => c.n(),
            SparseFactor::CholComplex(c) => c.n(),
            SparseFactor::LuReal(lu) => lu.l_factor().nrows(),
            SparseFactor::LuComplex(lu) => lu.l_factor().nrows(),
        }
    }

    /// nnz of the factor (sum of L and U for LU; just L for Cholesky).
    pub fn nnz(&self) -> usize {
        match self {
            SparseFactor::CholReal(c) => c.nnz(),
            SparseFactor::CholComplex(c) => c.nnz(),
            SparseFactor::LuReal(lu) => lu.nnz(),
            SparseFactor::LuComplex(lu) => lu.nnz(),
        }
    }
}

/// Numeric display format, set by the `format` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberFormat {
    /// Default: 4 decimal places for scalars, 6 for vectors/matrices.
    #[default]
    Short,
    /// Full f64 precision (15 digits after the decimal).
    Long,
    /// IEEE-754 hex encoding of the 64-bit float.
    Hex,
    /// Thousands-separator commas.
    Commas,
    /// MATLAB `shortE`: scientific with 4 digits after the decimal.
    ShortE,
    /// MATLAB `longE`: scientific with 15 digits after the decimal.
    LongE,
    /// MATLAB `shortG`: fixed or scientific, 5 significant digits.
    ShortG,
    /// MATLAB `longG`: fixed or scientific, 15 significant digits.
    LongG,
}

impl NumberFormat {
    pub fn name(&self) -> &'static str {
        match self {
            NumberFormat::Short => "short",
            NumberFormat::Long => "long",
            NumberFormat::Hex => "hex",
            NumberFormat::Commas => "commas",
            NumberFormat::ShortE => "shortE",
            NumberFormat::LongE => "longE",
            NumberFormat::ShortG => "shortG",
            NumberFormat::LongG => "longG",
        }
    }

    /// Parse a format mode name (case-insensitive). Accepts MATLAB spellings
    /// (`shortE`, `short e`, …), rustlab `scientific` (= `shortE`), and
    /// `long scientific` (= `longE`). Empty / `default` → [`Short`].
    pub fn parse(s: &str) -> Option<Self> {
        let key: String = s
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        match key.as_str() {
            "" | "short" | "default" => Some(NumberFormat::Short),
            "long" => Some(NumberFormat::Long),
            "hex" => Some(NumberFormat::Hex),
            "commas" => Some(NumberFormat::Commas),
            "shorte" | "scientific" => Some(NumberFormat::ShortE),
            "longe" | "longscientific" => Some(NumberFormat::LongE),
            "shortg" => Some(NumberFormat::ShortG),
            "longg" => Some(NumberFormat::LongG),
            _ => None,
        }
    }
}

thread_local! {
    /// Process-wide default used by [`crate::eval::Evaluator::new`].
    /// Set at binary startup from `~/.rustlabrc` `[display] format`.
    /// Tests and library callers that never set this keep `Short`.
    static DEFAULT_NUMBER_FORMAT: std::cell::Cell<NumberFormat> =
        const { std::cell::Cell::new(NumberFormat::Short) };
    /// Active evaluator format for builtins like `disp` / `print` that
    /// otherwise only see `Value` (no `Evaluator` handle).
    static ACTIVE_NUMBER_FORMAT: std::cell::Cell<NumberFormat> =
        const { std::cell::Cell::new(NumberFormat::Short) };
}

/// Overwrite the per-thread default [`NumberFormat`]. Fresh evaluators
/// created after this call start in `nf`.
pub fn set_default_number_format(nf: NumberFormat) {
    DEFAULT_NUMBER_FORMAT.with(|c| c.set(nf));
}

/// Return the current per-thread default [`NumberFormat`].
pub fn default_number_format() -> NumberFormat {
    DEFAULT_NUMBER_FORMAT.with(|c| c.get())
}

/// Install `nf` as the active display format for the duration of `f`
/// (nested calls restore the previous value).
pub(crate) fn with_active_number_format<R>(nf: NumberFormat, f: impl FnOnce() -> R) -> R {
    ACTIVE_NUMBER_FORMAT.with(|c| {
        let prev = c.replace(nf);
        let out = f();
        c.set(prev);
        out
    })
}

/// Format used by `disp` / `print` when an evaluator has installed one.
pub(crate) fn active_number_format() -> NumberFormat {
    ACTIVE_NUMBER_FORMAT.with(|c| c.get())
}

/// MATLAB-style scientific notation: `3.1416e+00` (signed, ≥2-digit exponent).
pub(crate) fn format_scientific(n: f64, decimals: usize) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n.is_sign_positive() {
            "Inf".to_string()
        } else {
            "-Inf".to_string()
        };
    }
    let n = display_zero(n);
    if n == 0.0 {
        let zeros = "0".repeat(decimals);
        return format!("0.{zeros}e+00");
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    let abs = n.abs();
    let mut exp = abs.log10().floor() as i32;
    let mut mant = abs / 10f64.powi(exp);
    // Round mantissa to `decimals` places; carry may bump 9.9999 → 10.
    let round_scale = 10f64.powi(decimals as i32);
    mant = (mant * round_scale).round() / round_scale;
    if mant >= 10.0 {
        mant /= 10.0;
        exp += 1;
    }
    let exp_s = if exp >= 0 {
        format!("e+{exp:02}")
    } else {
        format!("e-{:02}", -exp)
    };
    format!("{sign}{mant:.decimals$}{exp_s}")
}

/// MATLAB-style `%g`: fixed or scientific, `sig` significant digits.
pub(crate) fn format_general(n: f64, sig: usize) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n.is_sign_positive() {
            "Inf".to_string()
        } else {
            "-Inf".to_string()
        };
    }
    let n = display_zero(n);
    if n == 0.0 {
        return "0".to_string();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    let abs = n.abs();
    let exp0 = abs.log10().floor() as i32;
    let scale = 10f64.powi(exp0 - (sig as i32 - 1));
    let rounded = (abs / scale).round() * scale;
    if rounded == 0.0 {
        return "0".to_string();
    }
    let mut exp = rounded.log10().floor() as i32;
    // Guard log10 edge cases where round-up lands exactly on a power of ten.
    if rounded >= 10f64.powi(exp + 1) {
        exp += 1;
    }
    let use_e = exp < -4 || exp >= sig as i32;
    if use_e {
        let mut mant = rounded / 10f64.powi(exp);
        if mant >= 10.0 {
            mant /= 10.0;
            exp += 1;
        }
        let decimals = sig.saturating_sub(1);
        let mut body = format!("{mant:.decimals$}");
        trim_trailing_zeros(&mut body);
        let exp_s = if exp >= 0 {
            format!("e+{exp:02}")
        } else {
            format!("e-{:02}", -exp)
        };
        format!("{sign}{body}{exp_s}")
    } else {
        let decimals = (sig as i32 - exp - 1).max(0) as usize;
        let mut body = format!("{rounded:.decimals$}");
        trim_trailing_zeros(&mut body);
        format!("{sign}{body}")
    }
}

fn trim_trailing_zeros(body: &mut String) {
    if !body.contains('.') {
        return;
    }
    while body.ends_with('0') {
        body.pop();
    }
    if body.ends_with('.') {
        body.pop();
    }
}

/// Internal dispatch for `Value::DspStreamState`. One variant per
/// streaming builtin family. Holds the math-layer state struct
/// directly; no `Clone` required because the outer `Arc<Mutex<...>>`
/// gives the sharing semantics.
#[derive(Debug)]
pub enum DspStreamKind {
    Pwelch(rustlab_dsp::PwelchState),
    Stft(rustlab_dsp::StftState),
    Cwt(rustlab_dsp::CwtState),
    Waterfall(WaterfallStreamState),
}

/// Streaming state for the frequency waterfall, plus the per-stream
/// display config that the script-side combined-call builtin needs but
/// doesn't belong on the DSP type.
#[derive(Debug)]
pub struct WaterfallStreamState {
    pub state: rustlab_dsp::WaterfallState,
    pub vmin_db: f64,
    pub vmax_db: f64,
    pub colormap: String,
    pub update_every: usize,
    /// Number of stream calls since init. Wraps; only `% update_every`
    /// matters for redraw throttling.
    pub tick_count: usize,
    /// True once the panel labels / limits have been pushed to the live
    /// figure. Stays sticky across redraws.
    pub labels_set: bool,
}

/// The current value of a notebook widget, read by the `widget(name)`
/// builtin. Populated out-of-band by the notebook executor before each
/// render (see `dev/plans/notebook_interactive_widgets.md`). `Number`
/// backs `slider` / `number` widgets, `Text` backs `option`.
#[derive(Debug, Clone, PartialEq)]
pub enum WidgetValue {
    Number(f64),
    Text(String),
}

impl WidgetValue {
    /// The numeric payload, or `None` for a `Text` value.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            WidgetValue::Number(n) => Some(*n),
            WidgetValue::Text(_) => None,
        }
    }

    /// The string payload, or `None` for a `Number` value.
    pub fn as_text(&self) -> Option<String> {
        match self {
            WidgetValue::Text(s) => Some(s.clone()),
            WidgetValue::Number(_) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Scalar(f64),
    /// Tagged-width integer scalar. `data` is stored in `i128` (full `uint64`
    /// range) and always kept within `class`'s range; `overflow` is the policy
    /// used when a later operation would exceed that range. See the
    /// `dev/plans/integer_types.md` plan. Widens to `f64`/`C64` at the coercion
    /// chokepoints so existing builtins accept it unchanged.
    Int {
        data: i128,
        class: IntClass,
        overflow: OverflowMode,
    },
    /// Packed tagged-width integer array, row-major (`data[r*cols + c]`). A
    /// row (`rows == 1`) or column (`cols == 1`) is a vector for shape helpers.
    /// Every element is kept within `class`'s range. Widens to `CVector`/
    /// `CMatrix` at the coercion chokepoints. See `dev/plans/integer_types.md`.
    IntArray {
        data: Vec<i128>,
        rows: usize,
        cols: usize,
        class: IntClass,
        overflow: OverflowMode,
    },
    Complex(C64),
    Vector(Shared<CVector>),
    Matrix(Shared<CMatrix>),
    /// Rank-3 complex tensor, shape `(m, n, p)` — rows × cols × pages.
    /// 1-based indexing via `A(i, j, k)`; trailing singletons drop as in MATLAB
    /// (`A(:, :, k)` → Matrix, `A(i, :, :)` → `1×n×p` Tensor3).
    Tensor3(Shared<CTensor3>),
    Bool(bool),
    /// Logical array, row-major, one byte per element. A scalar logical is
    /// [`Value::Bool`]; this variant is the array (`[true, false]`,
    /// `v > 0`). See [`LogicalArray`].
    Logical(LogicalArray),
    Str(String),
    QFmt(QFmtSpec),
    /// Key-value struct: `s.x`, created with `struct("x", 1, "y", 2)` or `s.x = 1`
    Struct(HashMap<String, Value>),
    /// Multiple return values from builtins; consumed by `[a, b] = f()` assignment.
    /// Should never appear as a standalone value in the environment.
    Tuple(Vec<Value>),
    /// Sentinel for `:` used as an index ("all elements in this dimension").
    /// Only meaningful inside indexing expressions; errors elsewhere.
    All,
    None,
    /// Continuous-time transfer function G(s) = num(s) / den(s).
    /// Coefficients in descending-power order (index 0 = highest power).
    TransferFn {
        num: Vec<f64>,
        den: Vec<f64>,
    },
    /// Continuous-time state-space model: ẋ = Ax + Bu, y = Cx + Du.
    /// Boxed: four inline matrices made every `Value` 272 bytes, and each
    /// move of a value copies its full size.
    StateSpace {
        a: Box<CMatrix>,
        b: Box<CMatrix>,
        c: Box<CMatrix>,
        d: Box<CMatrix>,
    },
    /// Anonymous function: `@(params) expr`. `captured_env` is the
    /// creation-time snapshot of the body's free variables (plus the
    /// built-in constants), not the whole workspace.
    Lambda {
        params: Vec<String>,
        body: Box<Expr>,
        captured_env: super::fast_hash::FxHashMap<String, Value>,
    },
    /// Handle to a named function: `@name`. Dispatch happens at call time.
    FuncHandle(String),
    /// Opaque history buffer for stateful FIR streaming.
    /// Arc<Mutex<...>> allows cheap Clone (ref-counted) while providing
    /// &mut access inside filter_stream with no heap reallocation per frame.
    FirState(Arc<Mutex<Vec<C64>>>),
    /// Opaque state for the streaming time-frequency builtins
    /// (`pwelch_stream`, `stft_stream`, `cwt_stream`). One Value variant
    /// wraps three different state types via an internal enum; the
    /// concrete kind is dispatched inside the corresponding builtin.
    /// Sharing semantics match `FirState`: `Arc<Mutex<...>>` lets the
    /// script-level `state` handle be rebound across frames without
    /// copying the underlying ring buffer.
    DspStreamState(Arc<Mutex<DspStreamKind>>),
    /// 3-D FDTD grid (`fdtd3d`). Assignment shares the grid; the fields
    /// stay inside and are copied out by `fdtd_slice` / `fdtd_record`.
    Fdtd3d(Arc<Mutex<rustlab_dsp::fdtd::FdtdSim>>),
    /// Metadata handle for stdin audio input. Opens no file descriptors.
    AudioIn {
        sample_rate: f64,
        frame_size: usize,
    },
    /// Metadata handle for stdout audio output. Opens no file descriptors.
    AudioOut {
        sample_rate: f64,
        frame_size: usize,
    },
    /// Handle to a persistent live-updating plot (terminal or viewer).
    /// Arc<Mutex<Option<...>>> allows cheap Clone while the Option lets
    /// figure_close drop the inner backend (firing Drop → cleanup)
    /// without invalidating other clones of the Arc.
    LiveFigure(Arc<Mutex<Option<Box<dyn rustlab_plot::LivePlot>>>>),
    /// Sparse vector (COO format).
    SparseVector(SparseVec),
    /// Sparse matrix (COO format).
    SparseMatrix(SparseMat),
    /// String array: `{"a", "b", "c"}`.
    StringArray(Vec<String>),
    /// Named columns of equal height. See `eval::table`.
    Table(Table),
    /// Cached sparse factorization handle from `chol(A)` / `lu(A)`,
    /// consumed by `solve(F, b)`. Reusing a factor across many RHS is
    /// the canonical fast path for parameter sweeps and animations.
    SparseFactor(SparseFactor),
    /// MATLAB `decomposition(A)`: a matrix factored once for `dA \ b`.
    Decomposition(Arc<super::decomposition::Decomposition>),
    /// The standard-input handle. `fgetl(stdin)` reads one line.
    /// Not a file id — there is no `fopen`.
    Stdin,
    /// UDP socket handle from `udpport`. Assignment shares the socket
    /// (`Arc`); the last drop (or `udpclose`) closes it.
    UdpPort(super::udp::UdpPortHandle),
}

impl Value {
    /// A real-stored vector (complex-stored when real storage is off).
    pub fn real_vector(a: Array1<f64>) -> Value {
        Value::Vector(Shared::real_or_widened(a))
    }

    /// A real-stored matrix (complex-stored when real storage is off).
    pub fn real_matrix(a: Array2<f64>) -> Value {
        Value::Matrix(Shared::real_or_widened(a))
    }

    /// A real-stored rank-3 tensor (complex-stored when real storage is off).
    pub fn real_tensor3(a: ndarray::Array3<f64>) -> Value {
        Value::Tensor3(Shared::real_or_widened(a))
    }

    /// Build an `IntArray`, range-enforcing every element to `class` under
    /// `overflow`. A 1×1 collapses to a scalar `Int` (mirrors how a 1×1
    /// `Matrix` acts like a scalar elsewhere).
    pub fn int_array(
        data: Vec<i128>,
        rows: usize,
        cols: usize,
        class: IntClass,
        overflow: OverflowMode,
    ) -> Value {
        let data: Vec<i128> = data
            .into_iter()
            .map(|v| class.coerce(v, overflow))
            .collect();
        if rows == 1 && cols == 1 {
            return Value::Int {
                data: data[0],
                class,
                overflow,
            };
        }
        Value::IntArray {
            data,
            rows,
            cols,
            class,
            overflow,
        }
    }

    /// Widen a packed integer array to a complex matrix (imag = 0), row-major.
    pub(crate) fn int_array_to_cmatrix(data: &[i128], rows: usize, cols: usize) -> CMatrix {
        Array2::from_shape_fn((rows, cols), |(r, c)| {
            Complex::new(data[r * cols + c] as f64, 0.0)
        })
    }

    pub fn negate(self) -> Result<Value, String> {
        match self {
            Value::Scalar(n) => Ok(Value::Scalar(-n)),
            // Negation stays in-class under the value's overflow mode:
            // `-uint8(5)` saturates to 0; `-int8(-128)` saturates to 127.
            Value::Int {
                data,
                class,
                overflow,
            } => Ok(Value::Int {
                data: class.coerce(-data, overflow),
                class,
                overflow,
            }),
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                overflow,
            } => Ok(Value::int_array(
                data.into_iter()
                    .map(|v| class.coerce(-v, overflow))
                    .collect(),
                rows,
                cols,
                class,
                overflow,
            )),
            Value::Complex(c) => Ok(Value::Complex(Self::neg_c64(c))),
            Value::Vector(mut v) => {
                Shared::make_mut(&mut v).mapv_inplace(Self::neg_c64);
                Ok(Value::Vector(v))
            }
            Value::Matrix(mut m) => {
                Shared::make_mut(&mut m).mapv_inplace(Self::neg_c64);
                Ok(Value::Matrix(m))
            }
            Value::Tensor3(mut t) => {
                Shared::make_mut(&mut t).mapv_inplace(Self::neg_c64);
                Ok(Value::Tensor3(t))
            }
            Value::TransferFn { num, den } => Ok(Value::TransferFn {
                num: num.iter().map(|&x| -x).collect(),
                den,
            }),
            Value::SparseVector(sv) => {
                let entries = sv.entries.iter().map(|&(i, v)| (i, -v)).collect();
                Ok(Value::SparseVector(SparseVec {
                    len: sv.len,
                    entries,
                }))
            }
            Value::SparseMatrix(sm) => {
                let entries = sm.entries.iter().map(|&(r, c, v)| (r, c, -v)).collect();
                // Negation preserves the nonzero pattern, so the hint
                // (if any) is still meaningful on the result.
                Ok(Value::SparseMatrix(SparseMat {
                    rows: sm.rows,
                    cols: sm.cols,
                    entries,
                    ordering_hint: sm.ordering_hint,
                }))
            }
            Value::LiveFigure(_) => Err("cannot negate live_figure".to_string()),
            Value::StringArray(_) => Err("cannot negate string_array".to_string()),
            Value::SparseFactor(_) => Err("cannot negate sparse_factor".to_string()),
            Value::Decomposition(_) => Err("cannot negate decomposition".to_string()),
            other => Err(format!("cannot negate {}", other.type_name())),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Scalar(_) => "scalar",
            // The class name doubles as the `class()`/`type_name` result,
            // matching MATLAB (`class(int32(5))` → "int32").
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

    /// Extract a QFmtSpec — errors with a descriptive message if not a QFmt value.
    pub fn to_qfmt(&self) -> Result<QFmtSpec, String> {
        match self {
            Value::QFmt(spec) => Ok(spec.clone()),
            other => Err(format!(
                "expected qfmt spec (from qfmt()), got {}",
                other.type_name()
            )),
        }
    }

    /// Promote a scalar f64 to C64
    fn scalar_to_c64(n: f64) -> C64 {
        Complex::new(n, 0.0)
    }

    /// One stored sample as a script value.
    ///
    /// An imaginary part of exactly zero (`+0` or `-0`) is a real scalar.
    /// Any other imaginary part is the value's phase and is kept, including
    /// parts far below `1e-12`. `abs` and `angle` of that scalar then see
    /// both components. This is not the reduction rule: `sum`, `mean`,
    /// `prod`, `dot`, `trace`, and `det` of a matrix still drop an
    /// imaginary part below `1e-12`, because that is accumulated roundoff
    /// on an ordinary real result.
    pub(crate) fn from_c64(z: C64) -> Value {
        if z.im == 0.0 {
            Value::Scalar(z.re)
        } else {
            Value::Complex(z)
        }
    }

    /// Promote a Scalar value to Complex
    fn promote_to_complex(v: Value) -> Result<C64, String> {
        match v {
            Value::Scalar(n) => Ok(Self::scalar_to_c64(n)),
            Value::Complex(c) => Ok(c),
            other => Err(format!("cannot promote {} to complex", other.type_name())),
        }
    }

    /// Em_requests §4 Option A — real-input → real-output for element-
    /// wise ops. rustlab stores everything as `Complex<f64>`; when both
    /// operands of an elem-op are essentially real (every imag part below
    /// `f64::EPSILON`), the result's imag part is floating-point noise.
    /// Zero it so `real(...)` wrappers aren't needed downstream.
    fn vector_all_real(v: &CVector) -> bool {
        v.iter().all(|c| c.im.abs() < f64::EPSILON)
    }

    fn matrix_all_real(m: &CMatrix) -> bool {
        m.iter().all(|c| c.im.abs() < f64::EPSILON)
    }

    /// Element-wise `n×1` column with a length-`n` vector. `None` when the
    /// matrix is not that column, so the caller keeps the `n×n` broadcast.
    /// The result is a vector, the same length as `v .* v`.
    fn column_elem(
        col: &CMatrix,
        v: &CVector,
        op: BinOp,
        col_left: bool,
    ) -> Option<Result<Value, String>> {
        if col.ncols() != 1 || col.nrows() != v.len() {
            return None;
        }
        let n = v.len();
        let real = Self::matrix_all_real(col) && Self::vector_all_real(v);
        let mut data = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = if col_left {
                (col[[i, 0]], v[i])
            } else {
                (v[i], col[[i, 0]])
            };
            let z = match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::ElemMul => a * b,
                BinOp::ElemDiv => Self::div_c64(a, b),
                BinOp::ElemPow | BinOp::Pow => Self::pow_c64(a, b),
                _ => return None,
            };
            data.push(if real { C64::new(z.re, 0.0) } else { z });
        }
        let arr = Array1::from_vec(data);
        Some(Ok(if real {
            Value::real_vector(arr.mapv(|z| z.re))
        } else {
            Value::Vector(arr.into())
        }))
    }

    /// The real-output rule for array ∘ scalar: with `+ - * .* / ./` and a
    /// real scalar, real array elements give real results, so `[1 Inf] * 2`
    /// is `[2 Inf]` and not `Inf + NaN·i` from `0·Inf` in the complex
    /// product. Powers are excluded: a negative base with a non-integer
    /// exponent is genuinely complex. Same test as the array ∘ array rule.
    pub(crate) fn scalar_rule_applies(op: BinOp, scalar: C64) -> bool {
        use BinOp::*;
        matches!(op, Add | Sub | Mul | ElemMul | Div | ElemDiv) && scalar.im.abs() < f64::EPSILON
    }

    fn vector_zero_imag(mut v: CVector) -> CVector {
        for c in v.iter_mut() {
            c.im = 0.0;
        }
        v
    }

    fn matrix_zero_imag(mut m: CMatrix) -> CMatrix {
        for c in m.iter_mut() {
            c.im = 0.0;
        }
        m
    }

    /// Division with a real divisor done per component: `x / y` for real
    /// `x`, and `(a / y, b / y)` for complex `x`. `num_complex` divides as
    /// `x·conj(y) / |y|²` even when `y` is real, which rounds differently
    /// from scalar `/` and overflows once `|y|²` does (`1e200 / 1e200` was
    /// `NaN`). A complex divisor keeps that formula.
    #[inline]
    pub(crate) fn div_c64(x: C64, y: C64) -> C64 {
        if y.im == 0.0 {
            if x.im == 0.0 {
                C64::new(x.re / y.re, 0.0)
            } else {
                C64::new(x.re / y.re, x.im / y.re)
            }
        } else {
            x / y
        }
    }

    /// `-x` without leaving `-0.0` in a zero imaginary part (`0.0 - 0.0` is
    /// `+0.0`), so the negation of a real value is still real for `angle`
    /// and the branch cuts of `sqrt`, `log` and `.^`.
    #[inline]
    pub(crate) fn neg_c64(x: C64) -> C64 {
        C64::new(-x.re, 0.0 - x.im)
    }

    /// `x` with a `-0.0` imaginary part replaced by `+0.0` (`-0.0 + 0.0` is
    /// `+0.0`; every other value is unchanged). A zero imaginary part means
    /// a real value, whatever its sign, so functions that read the sign
    /// through `atan2` (`arg`, complex `ln`, `sqrt`) see it through this.
    #[inline]
    pub(crate) fn unsigned_zero_im(x: C64) -> C64 {
        C64::new(x.re, x.im + 0.0)
    }

    /// Power `base ^ exp` for two complex operands, preserving realness.
    ///
    /// When both operands are real (zero imaginary part) the result is computed
    /// with real `powi`/`powf` so it is exact and stays real: `(-3) ^ 2` is
    /// `9`, not `9.000000000000002` carrying a ~1e-15 imaginary residue. The
    /// generic `exp(exp · ln base)` form takes `ln` of the base, and for a
    /// negative base that `ln` has argument `±π`, so `exp(2 · iπ)` leaves
    /// floating-point noise in both the real and imaginary parts — which then
    /// promotes an otherwise-real matrix/vector to complex (e.g. `X.^2` after
    /// `meshgrid`). A negative base with a non-integer exponent has no real
    /// value, so it falls through to the complex branch, matching MATLAB/Octave
    /// (`(-8).^(1/3)` is complex).
    pub(crate) fn pow_c64(base: C64, exp: C64) -> C64 {
        if base.im == 0.0 && exp.im == 0.0 {
            let (b, e) = (base.re, exp.re);
            if e.fract() == 0.0 && e.abs() <= i32::MAX as f64 {
                // Integer exponent: exact, and well-defined for negative bases.
                return C64::new(b.powi(e as i32), 0.0);
            }
            if b >= 0.0 {
                // Non-integer exponent on a non-negative base stays real.
                return C64::new(b.powf(e), 0.0);
            }
            // Negative base, non-integer exponent → genuinely complex below.
        }
        let base = Self::unsigned_zero_im(base);
        let ln_base = Complex::new(base.norm().ln(), base.arg());
        (exp * ln_base).exp()
    }

    fn sparse_matrix_dense(sm: &rustlab_core::SparseMat) -> Result<Value, String> {
        sm.to_dense()
            .map(|m| Value::Matrix(m.into()))
            .map_err(|_| rustlab_core::variable_too_large("to_dense", &[sm.rows, sm.cols]))
    }

    fn sparse_vector_dense(sv: &rustlab_core::SparseVec) -> Result<Value, String> {
        sv.to_dense()
            .map(|v| Value::Vector(v.into()))
            .map_err(|_| rustlab_core::variable_too_large("to_dense", &[sv.len]))
    }

    /// Octave/matlab implicit expansion: broadcast two matrices to a common
    /// shape. Each dimension must be equal between the two, or one of them
    /// must be 1 (the singleton dimension is repeated to fill the other).
    fn broadcast_pair(a: &CMatrix, b: &CMatrix) -> Result<(CMatrix, CMatrix), String> {
        let (am, an) = (a.nrows(), a.ncols());
        let (bm, bn) = (b.nrows(), b.ncols());
        let nrows = if am == bm {
            am
        } else if am == 1 {
            bm
        } else if bm == 1 {
            am
        } else {
            return Err(format!(
                "implicit expansion: row dimensions [{}] and [{}] are incompatible (must match, or one must be 1)",
                am, bm
            ));
        };
        let ncols = if an == bn {
            an
        } else if an == 1 {
            bn
        } else if bn == 1 {
            an
        } else {
            return Err(format!(
                "implicit expansion: column dimensions [{}] and [{}] are incompatible (must match, or one must be 1)",
                an, bn
            ));
        };
        // Once per call, before either expanded buffer is allocated.
        if rustlab_core::checked_elems(&[nrows, ncols], rustlab_core::ELEM_C64).is_err() {
            return Err(rustlab_core::variable_too_large(
                "broadcast",
                &[nrows, ncols],
            ));
        }
        let a_exp = if (am, an) == (nrows, ncols) {
            a.clone()
        } else {
            Array2::from_shape_fn((nrows, ncols), |(i, j)| {
                a[[if am == 1 { 0 } else { i }, if an == 1 { 0 } else { j }]]
            })
        };
        let b_exp = if (bm, bn) == (nrows, ncols) {
            b.clone()
        } else {
            Array2::from_shape_fn((nrows, ncols), |(i, j)| {
                b[[if bm == 1 { 0 } else { i }, if bn == 1 { 0 } else { j }]]
            })
        };
        Ok((a_exp, b_exp))
    }

    /// Apply an elementwise op (Add / Sub / ElemMul / ElemDiv / ElemPow)
    /// to two matrices, with implicit expansion. Real-real inputs collapse
    /// floating-point imag noise back to zero, matching the existing
    /// matrix-matrix code path. Bare `^` is matrix power — see `mpower`.
    fn elementwise_with_broadcast(a: &CMatrix, b: &CMatrix, op: BinOp) -> Result<CMatrix, String> {
        use BinOp::*;
        let (a_exp, b_exp) = Self::broadcast_pair(a, b)?;
        let result = match op {
            Add => &a_exp + &b_exp,
            Sub => &a_exp - &b_exp,
            ElemMul => &a_exp * &b_exp,
            ElemDiv => Array2::from_shape_vec(
                a_exp.dim(),
                a_exp
                    .iter()
                    .zip(b_exp.iter())
                    .map(|(&x, &y)| Self::div_c64(x, y))
                    .collect(),
            )
            .map_err(|e| e.to_string())?,
            ElemPow => {
                let rows = a_exp.nrows();
                let cols = a_exp.ncols();
                let data: Vec<C64> = a_exp
                    .iter()
                    .zip(b_exp.iter())
                    .map(|(&x, &y)| Self::pow_c64(x, y))
                    .collect();
                Array2::from_shape_vec((rows, cols), data).map_err(|e| e.to_string())?
            }
            _ => {
                return Err(format!(
                    "elementwise_with_broadcast: op {:?} is not elementwise",
                    op
                ))
            }
        };
        if Self::matrix_all_real(a) && Self::matrix_all_real(b) {
            Ok(Self::matrix_zero_imag(result))
        } else {
            Ok(result)
        }
    }

    /// Zip two numeric values element-wise through `f`, with the same
    /// implicit-expansion rules as the elementwise arithmetic operators:
    /// scalar∘scalar → scalar, scalar∘vector → vector, vector∘vector
    /// (equal length) → vector, and any matrix operand broadcasts via
    /// `broadcast_pair` (vectors promote to 1×N rows).
    pub(crate) fn zip_broadcast(
        lhs: &Value,
        rhs: &Value,
        f: impl Fn(C64, C64) -> C64,
    ) -> Result<Value, String> {
        fn zip_mm(
            a: &CMatrix,
            b: &CMatrix,
            f: &dyn Fn(C64, C64) -> C64,
        ) -> Result<CMatrix, String> {
            let (a_exp, b_exp) = Value::broadcast_pair(a, b)?;
            let data: Vec<C64> = a_exp
                .iter()
                .zip(b_exp.iter())
                .map(|(&x, &y)| f(x, y))
                .collect();
            Array2::from_shape_vec(a_exp.dim(), data).map_err(|e| e.to_string())
        }
        match (lhs, rhs) {
            (Value::Scalar(_) | Value::Complex(_), Value::Scalar(_) | Value::Complex(_)) => {
                let c = f(
                    Self::promote_to_complex(lhs.clone())?,
                    Self::promote_to_complex(rhs.clone())?,
                );
                Ok(if c.im == 0.0 {
                    Value::Scalar(c.re)
                } else {
                    Value::Complex(c)
                })
            }
            (Value::Scalar(_) | Value::Complex(_), Value::Vector(v)) => {
                let a = Self::promote_to_complex(lhs.clone())?;
                Ok(Value::Vector(v.mapv(|x| f(a, x)).into()))
            }
            (Value::Vector(v), Value::Scalar(_) | Value::Complex(_)) => {
                let b = Self::promote_to_complex(rhs.clone())?;
                Ok(Value::Vector(v.mapv(|x| f(x, b)).into()))
            }
            (Value::Vector(a), Value::Vector(b)) => {
                if a.len() != b.len() {
                    return Err(format!(
                        "vector length mismatch: {} vs {}",
                        a.len(),
                        b.len()
                    ));
                }
                Ok(Value::Vector(
                    Array1::from_iter(a.iter().zip(b.iter()).map(|(&x, &y)| f(x, y))).into(),
                ))
            }
            (Value::Matrix(a), Value::Matrix(b)) => Ok(Value::Matrix(zip_mm(a, b, &f)?.into())),
            (Value::Matrix(m), Value::Scalar(_) | Value::Complex(_)) => {
                let b = Self::promote_to_complex(rhs.clone())?;
                Ok(Value::Matrix(m.mapv(|x| f(x, b)).into()))
            }
            (Value::Scalar(_) | Value::Complex(_), Value::Matrix(m)) => {
                let a = Self::promote_to_complex(lhs.clone())?;
                Ok(Value::Matrix(m.mapv(|x| f(a, x)).into()))
            }
            (Value::Matrix(m), Value::Vector(v)) => {
                let v_row = Self::vector_to_row_matrix(v);
                Ok(Value::Matrix(zip_mm(m, &v_row, &f)?.into()))
            }
            (Value::Vector(v), Value::Matrix(m)) => {
                let v_row = Self::vector_to_row_matrix(v);
                Ok(Value::Matrix(zip_mm(&v_row, m, &f)?.into()))
            }
            _ => Err(format!(
                "expected numeric (scalar/vector/matrix) operands, got {} and {}",
                lhs.type_name(),
                rhs.type_name()
            )),
        }
    }

    /// Promote a `Value::Vector` to a `1×N` row matrix, leaving the
    /// existing matrix layout convention (vector → row by default).
    fn vector_to_row_matrix(v: &CVector) -> CMatrix {
        let n = v.len();
        Array2::from_shape_fn((1, n), |(_, j)| v[j])
    }

    /// Conjugate transpose: `A'`
    /// A row vector (1×n) becomes a column vector stored as Matrix(n×1).
    /// A Matrix is conjugate-transposed normally.
    pub fn transpose(self) -> Result<Value, String> {
        match self {
            // Integers are real: conjugate transpose == transpose, class-preserving.
            v @ (Value::Int { .. } | Value::IntArray { .. }) => Ok(Self::transpose_int(v)),
            other => other.transpose_ref(),
        }
    }

    /// [`transpose`](Self::transpose) of a borrowed value, so `A'` on a
    /// workspace variable does not copy `A` first.
    pub fn transpose_ref(&self) -> Result<Value, String> {
        self.transpose_impl::<true>()
    }

    /// Non-conjugate transpose: `A.'`
    /// A row vector (1×n) becomes a column vector stored as Matrix(n×1), without conjugation.
    pub fn non_conj_transpose(self) -> Result<Value, String> {
        match self {
            v @ (Value::Int { .. } | Value::IntArray { .. }) => Ok(Self::transpose_int(v)),
            other => other.non_conj_transpose_ref(),
        }
    }

    /// [`non_conj_transpose`](Self::non_conj_transpose) of a borrowed value.
    pub fn non_conj_transpose_ref(&self) -> Result<Value, String> {
        self.transpose_impl::<false>()
    }

    fn transpose_impl<const CONJ: bool>(&self) -> Result<Value, String> {
        let f = |c: C64| if CONJ { c.conj() } else { c };
        // Real storage: conjugation does nothing; the result stays real.
        match self {
            Value::Vector(v) => {
                if let Some(d) = Shared::real_slice(v) {
                    return Ok(Value::real_matrix(
                        Array2::from_shape_vec((d.len(), 1), d.to_vec()).expect("n × 1"),
                    ));
                }
            }
            Value::Matrix(m) => {
                if let Some(d) = Shared::real_slice(m) {
                    let s = Shared::shape(m);
                    let out = super::real_ops::transpose_f64(d, s[0], s[1]);
                    return Ok(Value::real_matrix(
                        Array2::from_shape_vec((s[1], s[0]), out).expect("c × r"),
                    ));
                }
            }
            _ => {}
        }
        // Complex storage that holds real data (every imaginary part exactly
        // `+0.0`): the transpose of a real array is real, so `'` does not
        // flip those zeros to `-0.0`. The result is real-stored, the same
        // values as `.'`.
        if CONJ {
            let real_data = |d: &[C64]| -> Option<Vec<f64>> {
                d.iter()
                    .all(|z| z.im.to_bits() == 0)
                    .then(|| d.iter().map(|z| z.re).collect())
            };
            match self {
                Value::Vector(v) if !Shared::is_real(v) => {
                    if let Some(d) = v.as_slice().and_then(real_data) {
                        let n = d.len();
                        return Ok(Value::real_matrix(
                            Array2::from_shape_vec((n, 1), d).expect("n × 1"),
                        ));
                    }
                }
                Value::Matrix(m) if !Shared::is_real(m) => {
                    if let Some(d) = m.as_slice().and_then(real_data) {
                        let s = Shared::shape(m);
                        let out = super::real_ops::transpose_f64(&d, s[0], s[1]);
                        return Ok(Value::real_matrix(
                            Array2::from_shape_vec((s[1], s[0]), out).expect("c × r"),
                        ));
                    }
                }
                _ => {}
            }
        }
        match self {
            Value::Vector(v) => {
                // Row vector (1×n) → column vector (n×1)
                let n = v.len();
                let data: Vec<C64> = v.iter().map(|&c| f(c)).collect();
                let col = Array2::from_shape_vec((n, 1), data).map_err(|e| e.to_string())?;
                Ok(Value::Matrix(col.into()))
            }
            Value::Matrix(m) => Ok(Value::Matrix(Self::transpose_matrix::<CONJ>(m).into())),
            Value::Scalar(n) => Ok(Value::Scalar(*n)),
            v @ (Value::Int { .. } | Value::IntArray { .. }) => Ok(Self::transpose_int(v.clone())),
            Value::Logical(a) => Ok(Value::Logical(a.transpose())),
            Value::Complex(c) => Ok(Value::Complex(f(*c))),
            Value::SparseMatrix(sm) => {
                super::sparse_auto::note_sparse_transpose();
                Ok(Value::SparseMatrix(sm.transpose_map(f)))
            }
            other => Err(format!("cannot transpose {}", other.type_name())),
        }
    }

    /// The transpose of `m` (conjugated when `CONJ`), in standard row-major
    /// layout. `m.t().mapv(..)` keeps the view's column-major memory order,
    /// so the result was not a contiguous row-major slice and later
    /// elementwise fast paths skipped it; this writes row-major directly,
    /// in tiles so both the reads and the writes stay in cache
    /// (`elementwise::par_transpose`, parallel when large).
    fn transpose_matrix<const CONJ: bool>(m: &CMatrix) -> CMatrix {
        let (r, c) = m.dim();
        let Some(src) = m.as_slice() else {
            let f = |c: C64| if CONJ { c.conj() } else { c };
            return Array2::from_shape_fn((c, r), |(i, j)| f(m[[j, i]]));
        };
        let out = super::elementwise::par_transpose(src, r, c, CONJ);
        Array2::from_shape_vec((c, r), out).expect("c × r elements")
    }

    /// Convert a 1-based index to 0-based, returning an error if the index is
    /// not a finite positive integer (non-integers are rejected rather than
    /// silently truncated).
    pub(crate) fn one_based_to_zero_pub(n: f64) -> Result<usize, String> {
        Self::one_based_to_zero(n)
    }

    fn one_based_to_zero(n: f64) -> Result<usize, String> {
        if !n.is_finite() {
            return Err(format!(
                "index {} is invalid (must be a positive integer)",
                n
            ));
        }
        if n.fract() != 0.0 {
            return Err(format!(
                "index {} is invalid (must be a positive integer; round a computed index explicitly with floor()/round(), or use integer arithmetic)",
                n
            ));
        }
        let i = n as usize;
        if i < 1 {
            return Err(format!("index {} is invalid (1-based indexing)", n));
        }
        Ok(i - 1)
    }

    /// `Some((start, len))` when the 0-based positions are `start, start+1, …`.
    pub(crate) fn run_of(positions: &[usize]) -> Option<(usize, usize)> {
        let first = *positions.first()?;
        positions
            .iter()
            .enumerate()
            .all(|(k, &p)| p == first + k)
            .then_some((first, positions.len()))
    }

    /// `Some((start, len))` (0-based start) when a 1-based subscript vector
    /// is a run of consecutive positive integers, e.g. the range `a:b`.
    fn consecutive_positions(idx: &CVector) -> Option<(usize, usize)> {
        let first = idx.first()?;
        if first.im != 0.0 || first.re < 1.0 || first.re.fract() != 0.0 || !first.re.is_finite() {
            return None;
        }
        let base = first.re;
        idx.iter()
            .enumerate()
            .all(|(k, c)| c.im == 0.0 && c.re == base + k as f64)
            .then_some((base as usize - 1, idx.len()))
    }

    /// If `v` is a logical mask for a dimension of length `dim_len` — exactly
    /// `dim_len` real entries, each 0 or 1 — return the 0-based positions where
    /// it is 1. Otherwise `None` (the caller treats `v` as a list of explicit
    /// positions). This is how `v(v > 2)` / `M(M > 2)` select by predicate.
    fn as_logical_mask(v: &CVector, dim_len: usize) -> Option<Vec<usize>> {
        if v.len() != dim_len {
            return None;
        }
        if v.iter()
            .any(|c| c.im.abs() > 1e-12 || (c.re != 0.0 && c.re != 1.0))
        {
            return None;
        }
        Some(
            v.iter()
                .enumerate()
                .filter(|(_, c)| c.re == 1.0)
                .map(|(i, _)| i)
                .collect(),
        )
    }

    /// Resolve an index value to a list of 0-based indices for a dimension of `dim_len`.
    /// Public re-export for use by assignment paths in the evaluator.
    pub fn resolve_index_dim_public(idx: &Value, dim_len: usize) -> Result<Vec<usize>, String> {
        Self::resolve_index_dim(idx, dim_len)
    }

    /// Scalar `true` / `false`, or a one-element logical array.
    /// `None` for every other index.
    fn scalar_logical_bit(idx: &Value) -> Option<bool> {
        match idx {
            Value::Bool(b) => Some(*b),
            Value::Logical(a) if a.len() == 1 => {
                Some(a.as_slice().first().copied().unwrap_or(0) != 0)
            }
            _ => None,
        }
    }

    /// Positions a scalar logical subscript selects.
    /// `true` is the first element. `false` selects nothing.
    /// `true` on an empty dimension is the same error as the index `1`.
    fn scalar_logical_positions(bit: bool, dim_len: usize) -> Result<Vec<usize>, String> {
        if !bit {
            return Ok(Vec::new());
        }
        if dim_len == 0 {
            return Err("index 1 out of bounds (size 0)".to_string());
        }
        Ok(vec![0])
    }

    fn logical_row(flags: Vec<bool>) -> Result<Value, String> {
        LogicalArray::row(flags)
            .map(Value::Logical)
            .map_err(|e| e.to_string())
    }

    /// Resolve an index value to a list of 0-based indices for a dimension of `dim_len`.
    pub fn resolve_index_dim(idx: &Value, dim_len: usize) -> Result<Vec<usize>, String> {
        if let Some(bit) = Self::scalar_logical_bit(idx) {
            return Self::scalar_logical_positions(bit, dim_len);
        }
        match idx {
            Value::All => Ok((0..dim_len).collect()),
            Value::Scalar(n) => {
                let i = Self::one_based_to_zero(*n)?;
                if i >= dim_len {
                    return Err(format!("index {} out of bounds (size {})", n, dim_len));
                }
                Ok(vec![i])
            }
            Value::Int { data, .. } => {
                let i = Self::one_based_to_zero(*data as f64)?;
                if i >= dim_len {
                    return Err(format!("index {} out of bounds (size {})", data, dim_len));
                }
                Ok(vec![i])
            }
            Value::Vector(v) => {
                // Read the index as stored (a real-stored index is not
                // widened); same rules, and the same error on a bad entry.
                if let Some(e) = super::real_index::Elems::of_vector(v) {
                    return Self::positions_from_elems(e, dim_len);
                }
                // A range `a:b` inside the dimension: no per-element checks.
                // (Only `[1]` on a length-1 dimension is also a logical mask,
                // and it resolves to the same position.)
                if let Some((start, n)) = Self::consecutive_positions(v) {
                    if start + n <= dim_len {
                        return Ok((start..start + n).collect());
                    }
                }
                if let Some(positions) = Self::as_logical_mask(v, dim_len) {
                    return Ok(positions);
                }
                v.iter()
                    .map(|c| {
                        let i = Self::one_based_to_zero(c.re)?;
                        if i >= dim_len {
                            Err(format!(
                                "index {} out of bounds (size {})",
                                c.re as usize, dim_len
                            ))
                        } else {
                            Ok(i)
                        }
                    })
                    .collect()
            }
            // A 1×n or n×1 matrix is a row or column of subscripts, the
            // same list a vector is (`E(randi(3, 1, 4), :)`). A wider
            // matrix is not a subscript. 1×1 is one index.
            Value::Matrix(m) => {
                let shape = Shared::shape(m);
                if shape[0] != 1 && shape[1] != 1 {
                    return Err("invalid index type: matrix".into());
                }
                if let Some(e) = super::real_index::Elems::of_matrix(m) {
                    return Self::positions_from_elems(e, dim_len);
                }
                let flat: Vec<C64> = m.iter().copied().collect();
                let as_vec = Value::Vector(Array1::from_vec(flat).into());
                Self::resolve_index_dim(&as_vec, dim_len)
            }
            Value::Logical(a) => a.dimension_mask(dim_len).map_err(|e| e.to_string()),
            other => Err(format!("invalid index type: {}", other.type_name())),
        }
    }

    fn positions_from_elems(
        e: super::real_index::Elems<'_>,
        dim_len: usize,
    ) -> Result<Vec<usize>, String> {
        match e.positions(dim_len) {
            Some(p) => Ok(p),
            None => {
                let bad = e.list(dim_len).err().unwrap_or(f64::NAN);
                Self::one_based_to_zero(bad)?;
                Err(format!(
                    "index {} out of bounds (size {})",
                    bad as usize, dim_len
                ))
            }
        }
    }

    /// The single entry of a 1×1 matrix, read without widening real storage.
    /// `None` for every other shape.
    pub(crate) fn matrix_unit(m: &Shared<CMatrix>) -> Option<C64> {
        if Shared::shape(m) != [1, 1] {
            return None;
        }
        if let Some(d) = Shared::real_slice(m) {
            return Some(C64::new(d[0], 0.0));
        }
        Some(m[[0, 0]])
    }

    /// MATLAB treats a 1×1 matrix as a scalar. The number, or `None`.
    pub(crate) fn as_scalar_number(&self) -> Option<C64> {
        match self {
            Value::Scalar(n) => Some(C64::new(*n, 0.0)),
            Value::Complex(c) => Some(*c),
            Value::Int { data, .. } => Some(C64::new(*data as f64, 0.0)),
            Value::Matrix(m) => Self::matrix_unit(m),
            _ => None,
        }
    }

    /// A 1×1 matrix only. Used to coerce an assignment's right-hand side
    /// before the scalar/complex arms, so every write site accepts it.
    pub(crate) fn unit_matrix(&self) -> Option<C64> {
        match self {
            Value::Matrix(m) => Self::matrix_unit(m),
            _ => None,
        }
    }

    /// True when this subscript is the scalar 1, including a 1×1 matrix.
    fn subscript_is_one(v: &Value) -> bool {
        match v {
            Value::Scalar(c) => (*c as usize) == 1,
            Value::Matrix(m) => match Self::matrix_unit(m) {
                Some(z) => z.im.abs() < 1e-12 && (z.re as usize) == 1,
                None => false,
            },
            _ => false,
        }
    }

    /// 1-based indexing into a Vector, Matrix, or Tensor3.
    /// Single index: 1D selection. Two indices: 2D selection. Three indices: 3D selection.
    /// `:` (All) is supported in any dimension.
    pub fn index(self, indices: Vec<Value>) -> Result<Value, String> {
        self.index_ref(indices)
    }

    /// [`index`](Self::index) on a borrowed value: copies only the
    /// selection, so indexing a variable in place does not clone it first.
    pub fn index_ref(&self, indices: Vec<Value>) -> Result<Value, String> {
        // Integer-typed indices widen to scalar subscripts so every
        // dimension path (1-D/2-D/3-D) treats them like a plain number.
        let indices: Vec<Value> = indices
            .into_iter()
            .map(|v| match v {
                // Integer subscripts (scalar or array, incl. logical-style
                // 0/1 masks) widen to their double form.
                Value::Int { .. } | Value::IntArray { .. } => Self::widen_int(v),
                other => other,
            })
            .collect();
        if let Some(v) = self.real_element_or_column(&indices) {
            return Ok(v);
        }
        if let Value::Table(t) = self {
            return t.select(&indices);
        }
        // Indexing *into* an integer array: index the widened (double) form,
        // then re-tag the selection with the original class (values are exact).
        if let Value::IntArray {
            class, overflow, ..
        } = self
        {
            let selected = Self::widen_int(self.clone()).index(indices)?;
            return Ok(Self::retag_as_int(selected, *class, *overflow));
        }
        if Self::index_gives_column(self, &indices) {
            return self.index_ref_dispatch(indices).map(Value::into_column);
        }
        self.index_ref_dispatch(indices)
    }

    /// `M(i, j)` and `M(:, j)` of a real-stored matrix with valid in-range
    /// scalar subscripts: the same values and shapes as the general path
    /// (a scalar; an `n×1` real column when `n > 1`), without building
    /// position lists. `None` sends everything else, including every error,
    /// down that path.
    fn real_element_or_column(&self, indices: &[Value]) -> Option<Value> {
        let Value::Matrix(m) = self else {
            return None;
        };
        let d = Shared::real_slice(m)?;
        let s = Shared::shape(m);
        let (nr, nc) = (s[0], s[1]);
        let col = |x: &Value| match x {
            Value::Scalar(c) => Self::one_based_to_zero(*c).ok().filter(|&c| c < nc),
            _ => None,
        };
        match indices {
            [Value::Scalar(r), c] => {
                let r = Self::one_based_to_zero(*r).ok().filter(|&r| r < nr)?;
                Some(Value::Scalar(d[r * nc + col(c)?]))
            }
            [Value::All, c] if nr > 1 => {
                let c = col(c)?;
                let out: Vec<f64> = (0..nr).map(|r| d[r * nc + c]).collect();
                Some(Value::real_matrix(
                    Array2::from_shape_vec((nr, 1), out).ok()?,
                ))
            }
            _ => None,
        }
    }

    /// Whether MATLAB returns a column for this read: `x(:)`, a non-scalar
    /// subscript into an `n×1` column, an `n×1` subscript into a matrix,
    /// `M(rows, k)` with more than one row, and `T(:, j, k)`. The selection
    /// itself is unchanged; [`Value::into_column`] turns the 1-D result into
    /// an `n×1` matrix. A single row (`M(k, :)`) and a row vector's
    /// subscript stay a row.
    fn index_gives_column(&self, indices: &[Value]) -> bool {
        let count =
            |idx: &Value, len: usize| Self::resolve_index_dim(idx, len).ok().map(|p| p.len());
        let is_column_shape = |v: &Value| match v {
            Value::Matrix(m) => {
                let s = Shared::shape(m);
                s[1] == 1 && s[0] != 1
            }
            Value::Logical(a) => a.cols() == 1 && a.rows() != 1,
            _ => false,
        };
        match indices {
            [idx] => {
                let scalar_like = matches!(idx, Value::Scalar(_) | Value::Complex(_))
                    || Self::scalar_logical_bit(idx).is_some();
                match idx {
                    Value::All => matches!(
                        self,
                        Value::Vector(_) | Value::Matrix(_) | Value::Tensor3(_) | Value::Logical(_)
                    ),
                    _ if scalar_like => false,
                    _ if is_column_shape(self) => true,
                    _ => {
                        // A matrix (not a row) read with a column of subscripts.
                        let source_matrix = match self {
                            Value::Matrix(m) => Shared::shape(m)[0] != 1,
                            Value::Logical(a) => a.rows() != 1,
                            Value::Tensor3(_) => true,
                            _ => false,
                        };
                        // A same-shape mask on a tensor selects a column,
                        // as `M(M > 0)` does on a matrix.
                        let tensor_mask =
                            matches!((self, idx), (Value::Tensor3(_), Value::Tensor3(_)));
                        tensor_mask || source_matrix && is_column_shape(idx)
                    }
                }
            }
            [r, c] => {
                let (rows, cols) = match self {
                    Value::Matrix(m) => (Shared::shape(m)[0], Shared::shape(m)[1]),
                    Value::Logical(a) => (a.rows(), a.cols()),
                    Value::SparseMatrix(sm) => (sm.rows, sm.cols),
                    Value::Tensor3(t) => {
                        let s = Shared::shape(t);
                        (s[0], s[1] * s[2])
                    }
                    _ => return false,
                };
                count(c, cols) == Some(1) && count(r, rows).is_some_and(|n| n != 1)
            }
            [i, j, k] => match self {
                Value::Tensor3(t) => {
                    let s = Shared::shape(t);
                    count(j, s[1]) == Some(1)
                        && count(k, s[2]) == Some(1)
                        && count(i, s[0]).is_some_and(|n| n != 1)
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// A 1-D vector or a logical row as an `n×1` column. Real storage stays
    /// real. Anything else is returned unchanged.
    pub(crate) fn into_column(self) -> Value {
        match self {
            Value::Vector(v) => {
                let n = Shared::len(&v);
                match Shared::into_real(v) {
                    Ok(r) => {
                        Value::real_matrix(r.into_shape_with_order((n, 1)).expect("n elements"))
                    }
                    Err(v) => Value::Matrix(
                        Shared::into_inner(v)
                            .into_shape_with_order((n, 1))
                            .expect("n elements")
                            .into(),
                    ),
                }
            }
            Value::Logical(a) if a.rows() == 1 => Value::Logical(a.transpose()),
            other => other,
        }
    }

    /// An `n×1` column (n ≠ 1) as a 1-D vector; anything else unchanged.
    /// `arrayfun` and `parmap` read a column return (`r = M(:)`) as one
    /// vector result, the shape it had before `x(:)` became a column.
    pub(crate) fn column_into_vector(self) -> Value {
        match self {
            Value::Matrix(m) if Shared::shape(&m)[1] == 1 && Shared::shape(&m)[0] != 1 => {
                let n = Shared::shape(&m)[0];
                match Shared::into_real(m) {
                    Ok(r) => Value::real_vector(r.into_shape_with_order(n).expect("n elements")),
                    Err(m) => Value::Vector(
                        Shared::into_inner(m)
                            .into_shape_with_order(n)
                            .expect("n elements")
                            .into(),
                    ),
                }
            }
            other => other,
        }
    }

    pub(crate) fn index_ref_dispatch(&self, indices: Vec<Value>) -> Result<Value, String> {
        if let Some(v) = self.real_index(&indices) {
            return Ok(v);
        }
        match indices.len() {
            1 => self.index_1d(indices.into_iter().next().unwrap()),
            2 => {
                let mut it = indices.into_iter();
                let row_idx = it.next().unwrap();
                let col_idx = it.next().unwrap();
                self.index_2d(row_idx, col_idx)
            }
            3 => {
                let mut it = indices.into_iter();
                let i_idx = it.next().unwrap();
                let j_idx = it.next().unwrap();
                let k_idx = it.next().unwrap();
                self.index_3d(i_idx, j_idx, k_idx)
            }
            n => Err(format!("indexing requires 1, 2, or 3 arguments, got {}", n)),
        }
    }

    /// Linear index of a logical array. One element stays a 1×1 logical.
    /// A selection is a logical row, in column-major order.
    fn index_logical_1d(a: &LogicalArray, idx: Value) -> Result<Value, String> {
        // `L(true)` / `L(L(k))`: a one-element logical is a scalar subscript,
        // not a mask that has to match the length.
        if let Some(bit) = Self::scalar_logical_bit(&idx) {
            return if bit {
                if a.is_empty() {
                    Err(format!("index 1 out of bounds ({} elements)", a.len()))
                } else {
                    Self::logical_row(vec![a.get_column_major(0).unwrap_or(false)])
                }
            } else {
                Self::logical_row(Vec::new())
            };
        }
        let row = |bytes: Vec<u8>| -> Result<Value, String> {
            let n = bytes.len();
            LogicalArray::from_bytes(bytes, 1, n)
                .map(Value::Logical)
                .map_err(|e| e.to_string())
        };
        let gather = |pos: Vec<usize>| -> Result<Value, String> {
            match a.gather_column_major(&pos) {
                Some(bytes) => row(bytes),
                None => Self::logical_row(
                    pos.iter()
                        .map(|&k| a.get_column_major(k).unwrap_or(false))
                        .collect(),
                ),
            }
        };
        match idx {
            Value::All => row(a.column_major_bytes()),
            Value::Scalar(n) => {
                let k = Self::one_based_to_zero(n)?;
                match a.get_column_major(k) {
                    Some(bit) => Self::logical_row(vec![bit]),
                    None => Err(format!("index {n} out of bounds ({} elements)", a.len())),
                }
            }
            Value::Logical(mask) => gather(mask.linear_mask(a.len()).map_err(|e| e.to_string())?),
            other => {
                let pos = Self::resolve_index_dim(&other, a.len())?;
                gather(pos)
            }
        }
    }

    fn index_1d(&self, idx: Value) -> Result<Value, String> {
        // `v(true)` is `v(1)`. `v(false)` is empty. A 1×1 logical is the
        // same subscript (`v(mask(k))`). A longer logical stays a mask.
        if matches!(
            self,
            Value::Vector(_) | Value::Matrix(_) | Value::Tensor3(_)
        ) {
            if let Some(bit) = Self::scalar_logical_bit(&idx) {
                return if bit {
                    self.index_1d(Value::Scalar(1.0))
                } else {
                    Ok(Value::Vector(Array1::zeros(0).into()))
                };
            }
        }
        match self {
            Value::Vector(v) => match &idx {
                Value::All => Ok(Value::Vector(v.clone())),
                Value::Scalar(n) => {
                    let i = Self::one_based_to_zero(*n)?;
                    if i >= v.len() {
                        return Err(format!("index {} out of bounds (length {})", n, v.len()));
                    }
                    Ok(Self::from_c64(v[i]))
                }
                Value::Vector(idx_v) => {
                    // `v(a:b)`: a run of consecutive in-range positions is
                    // one block copy. (A run can only also be a logical mask
                    // when it is `[1]` on a length-1 vector; same result.)
                    if let Some((start, n)) = Self::consecutive_positions(idx_v) {
                        if start + n <= v.len() {
                            let out = super::elementwise::par_vector_copy(v, start, n)
                                .unwrap_or_else(|| {
                                    v.slice(ndarray::s![start..start + n]).to_owned()
                                });
                            return Ok(Value::Vector(out.into()));
                        }
                    }
                    // Logical-mask indexing: a same-length 0/1 vector selects
                    // the positions where it is 1 (e.g. v(v > 2)).
                    if let Some(positions) = Self::as_logical_mask(idx_v, v.len()) {
                        let data: Vec<C64> = positions.iter().map(|&i| v[i]).collect();
                        return Ok(Value::Vector(Array1::from_vec(data).into()));
                    }
                    let result: Result<Vec<_>, _> = idx_v
                        .iter()
                        .map(|c| {
                            let i = Self::one_based_to_zero(c.re)?;
                            if i >= v.len() {
                                Err(format!(
                                    "index {} out of bounds (length {})",
                                    c.re as usize,
                                    v.len()
                                ))
                            } else {
                                Ok(v[i])
                            }
                        })
                        .collect();
                    Ok(Value::Vector(Array1::from_vec(result?).into()))
                }
                Value::Logical(mask) => {
                    let pos = mask.dimension_mask(v.len()).map_err(|e| e.to_string())?;
                    let data: Vec<C64> = pos.iter().map(|&i| v[i]).collect();
                    Ok(Value::Vector(Array1::from_vec(data).into()))
                }
                // A row or column of subscripts (`zeros(1, n)`, `idx'`) is
                // the same index list as a vector. `v(idx)` already accepts
                // it when `v` is still a matrix; after a reduction such as
                // `max` the same name is a vector, and rejecting the matrix
                // there made the second use fail.
                Value::Matrix(idx_m) if idx_m.nrows() == 1 || idx_m.ncols() == 1 => {
                    let flat: Vec<C64> = idx_m.iter().copied().collect();
                    self.index_1d(Value::Vector(Array1::from_vec(flat).into()))
                }
                other => Err(format!("invalid index type: {}", other.type_name())),
            },
            Value::Matrix(m) => {
                // Single-arg matrix indexing follows matlab convention:
                // the matrix is flattened in column-major order and the
                // index/indices pick elements from that flat view.
                //   M(k)   → scalar element at 1-based linear position k
                //   M(I)   → vector of picks for each k in I (preserves I's length)
                //   M(:)   → full column-major flatten as a vector
                // Use M(i, :) for a row, M(:, j) for a column.
                let pick = |k_one_based: f64| -> Result<C64, String> {
                    let k0 = Self::one_based_to_zero(k_one_based)?;
                    let total = m.nrows() * m.ncols();
                    if k0 >= total {
                        return Err(format!(
                            "linear index {} out of bounds ({}×{} = {} elements)",
                            k_one_based as i64,
                            m.nrows(),
                            m.ncols(),
                            total
                        ));
                    }
                    // column-major: k0 = col * nrows + row
                    let col = k0 / m.nrows();
                    let row = k0 % m.nrows();
                    Ok(m[[row, col]])
                };
                match &idx {
                    Value::Scalar(k) => Ok(Self::from_c64(pick(*k)?)),
                    Value::Vector(idx_v) => {
                        // Column-major linear logical indexing: M(M > 2).
                        let total = m.nrows() * m.ncols();
                        if let Some(positions) = Self::as_logical_mask(idx_v, total) {
                            let data: Vec<C64> = positions
                                .iter()
                                .map(|&k0| m[[k0 % m.nrows(), k0 / m.nrows()]])
                                .collect();
                            return Ok(Value::Vector(Array1::from_vec(data).into()));
                        }
                        let picks: Result<Vec<C64>, _> =
                            idx_v.iter().map(|c| pick(c.re)).collect();
                        Ok(Value::Vector(Array1::from_vec(picks?).into()))
                    }
                    // Same-shape 0/1 matrix → logical mask: M(M > 2) selects the
                    // matching elements in column-major order as a vector.
                    Value::Matrix(idx_m)
                        if idx_m.dim() == m.dim()
                            && idx_m
                                .iter()
                                .all(|c| c.im.abs() <= 1e-12 && (c.re == 0.0 || c.re == 1.0)) =>
                    {
                        let mut data: Vec<C64> = Vec::new();
                        for col in 0..m.ncols() {
                            for row in 0..m.nrows() {
                                if idx_m[[row, col]].re == 1.0 {
                                    data.push(m[[row, col]]);
                                }
                            }
                        }
                        Ok(Value::Vector(Array1::from_vec(data).into()))
                    }
                    // 1-D-shaped matrix (1×N or N×1) used as an index list —
                    // treat its entries as the linear indices.
                    Value::Matrix(idx_m) if idx_m.nrows() == 1 || idx_m.ncols() == 1 => {
                        let picks: Result<Vec<C64>, _> =
                            idx_m.iter().map(|c| pick(c.re)).collect();
                        Ok(Value::Vector(Array1::from_vec(picks?).into()))
                    }
                    Value::Logical(mask) => {
                        let total = m.nrows() * m.ncols();
                        let pos = mask.linear_mask(total).map_err(|e| e.to_string())?;
                        let data: Vec<C64> = pos
                            .iter()
                            .map(|&k0| m[[k0 % m.nrows(), k0 / m.nrows()]])
                            .collect();
                        Ok(Value::Vector(Array1::from_vec(data).into()))
                    }
                    Value::All => {
                        let mut flat_data: Vec<C64> = Vec::with_capacity(m.nrows() * m.ncols());
                        for c in 0..m.ncols() {
                            for r in 0..m.nrows() {
                                flat_data.push(m[[r, c]]);
                            }
                        }
                        Ok(Value::Vector(Array1::from_vec(flat_data).into()))
                    }
                    other => Err(format!(
                        "matrix single-index with {} not supported; use M(i,j) or M(linear) or M(I) where I is a numeric vector",
                        other.type_name()
                    )),
                }
            }
            Value::Tensor3(t) => {
                // Single-arg tensor indexing mirrors the matrix convention:
                // the tensor is flattened column-major (i fastest, then j,
                // then page k — the same walk `reshape` and `ijk2k` use) and
                // the index/indices pick from that flat view.
                //   T(:)  → full column-major flatten as a vector
                //   T(k)  → scalar element at 1-based linear position k
                //   T(I)  → vector of picks for each k in I
                let (sm, sn, sp) = (t.shape()[0], t.shape()[1], t.shape()[2]);
                let total = sm * sn * sp;
                let pick = |k_one_based: f64| -> Result<C64, String> {
                    let k0 = Self::one_based_to_zero(k_one_based)?;
                    if k0 >= total {
                        return Err(format!(
                            "linear index {} out of bounds ({}×{}×{} = {} elements)",
                            k_one_based as i64, sm, sn, sp, total
                        ));
                    }
                    let i = k0 % sm;
                    let j = (k0 / sm) % sn;
                    let k = k0 / (sm * sn);
                    Ok(t[[i, j, k]])
                };
                match &idx {
                    Value::All => {
                        let mut flat: Vec<C64> = Vec::with_capacity(total);
                        for k in 0..sp {
                            for j in 0..sn {
                                for i in 0..sm {
                                    flat.push(t[[i, j, k]]);
                                }
                            }
                        }
                        Ok(Value::Vector(Array1::from_vec(flat).into()))
                    }
                    Value::Scalar(k) => Ok(Self::from_c64(pick(*k)?)),
                    Value::Vector(idx_v) => {
                        let picks: Result<Vec<C64>, _> =
                            idx_v.iter().map(|c| pick(c.re)).collect();
                        Ok(Value::Vector(Array1::from_vec(picks?).into()))
                    }
                    // A same-shape 0/1 tensor (`T(T > 0)`; there is no rank-3
                    // logical) is a mask. Any other tensor of subscripts is
                    // its column-major list.
                    Value::Tensor3(idx_t) => {
                        let is_mask = idx_t.shape() == t.shape()
                            && idx_t
                                .iter()
                                .all(|c| c.im.abs() <= 1e-12 && (c.re == 0.0 || c.re == 1.0));
                        let folded = Value::Matrix(Self::tensor3_folded(t).into());
                        if is_mask {
                            folded.index_1d(Value::Matrix(Self::tensor3_folded(idx_t).into()))
                        } else {
                            let flat: Vec<C64> =
                                Self::tensor3_folded(idx_t).t().iter().copied().collect();
                            folded.index_1d(Value::Vector(Array1::from_vec(flat).into()))
                        }
                    }
                    // Logical masks and row / column subscript lists: the
                    // matrix rules on the `m × (n·p)` view, which has the
                    // same column-major order.
                    Value::Logical(_) | Value::Matrix(_) => {
                        Value::Matrix(Self::tensor3_folded(t).into()).index_1d(idx)
                    }
                    other => Err(format!(
                        "tensor single-index with {} not supported; use T(i,j,k), T(linear), T(I), or T(:)",
                        other.type_name()
                    )),
                }
            }
            Value::SparseVector(sv) => match &idx {
                Value::Scalar(n) => {
                    let i = Self::one_based_to_zero(*n)?;
                    if i >= sv.len {
                        return Err(format!("index {} out of bounds (length {})", n, sv.len));
                    }
                    Ok(Self::from_c64(sv.get(i)))
                }
                _ => Err(format!(
                    "sparse vector indexing: unsupported index type {}",
                    idx.type_name()
                )),
            },
            Value::SparseMatrix(sm) => {
                match &idx {
                    Value::Scalar(n) => {
                        let i = Self::one_based_to_zero(*n)?;
                        if i >= sm.rows {
                            return Err(format!(
                                "row index {} out of bounds ({} rows)",
                                n, sm.rows
                            ));
                        }
                        // Return dense row vector
                        let mut row = Array1::from_elem(sm.cols, Complex::new(0.0, 0.0));
                        for &(r, c, v) in &sm.entries {
                            if r == i {
                                row[c] = v;
                            }
                        }
                        Ok(Value::Vector(row.into()))
                    }
                    _ => Err(format!(
                        "sparse matrix single-index: unsupported index type {}",
                        idx.type_name()
                    )),
                }
            }
            Value::Tuple(items) => match &idx {
                Value::Scalar(n) => {
                    let i = Self::one_based_to_zero(*n)?;
                    if i >= items.len() {
                        return Err(format!(
                            "index {} out of bounds (length {})",
                            n,
                            items.len()
                        ));
                    }
                    Ok(items[i].clone())
                }
                other => Err(format!(
                    "tuple indexing requires a scalar index, got {}",
                    other.type_name()
                )),
            },
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len();
                match &idx {
                    Value::All => Ok(Value::Str(s.clone())),
                    Value::Scalar(n) => {
                        let i = Self::one_based_to_zero(*n)?;
                        if i >= len {
                            return Err(format!(
                                "string index {} out of bounds (length {})",
                                *n as usize, len
                            ));
                        }
                        Ok(Value::Str(chars[i].to_string()))
                    }
                    Value::Vector(idx_v) => {
                        let mut result = String::with_capacity(idx_v.len());
                        for c in idx_v.iter() {
                            let i = Self::one_based_to_zero(c.re)?;
                            if i >= len {
                                return Err(format!(
                                    "string index {} out of bounds (length {})",
                                    c.re as usize, len
                                ));
                            }
                            result.push(chars[i]);
                        }
                        Ok(Value::Str(result))
                    }
                    other => Err(format!("invalid string index type: {}", other.type_name())),
                }
            }
            Value::StringArray(arr) => match &idx {
                Value::All => Ok(Value::StringArray(arr.clone())),
                Value::Scalar(n) => {
                    let i = Self::one_based_to_zero(*n)?;
                    if i >= arr.len() {
                        return Err(format!(
                            "index {} out of bounds (length {})",
                            *n as usize,
                            arr.len()
                        ));
                    }
                    Ok(Value::Str(arr[i].clone()))
                }
                Value::Vector(idx_v) => {
                    let result: Result<Vec<_>, _> = idx_v
                        .iter()
                        .map(|c| {
                            let i = Self::one_based_to_zero(c.re)?;
                            if i >= arr.len() {
                                Err(format!(
                                    "index {} out of bounds (length {})",
                                    c.re as usize,
                                    arr.len()
                                ))
                            } else {
                                Ok(arr[i].clone())
                            }
                        })
                        .collect();
                    Ok(Value::StringArray(result?))
                }
                other => Err(format!(
                    "invalid string_array index type: {}",
                    other.type_name()
                )),
            },
            Value::Logical(a) => Self::index_logical_1d(a, idx),
            other => Err(format!("cannot index into {}", other.type_name())),
        }
    }

    /// `S(rows, cols)` gathered from the stored entries, without densifying:
    /// O(nnz + selected entries). Repeated and unordered subscripts select
    /// as they do on a dense matrix. The ordering hint is dropped.
    fn sparse_submatrix(
        sm: &rustlab_core::SparseMat,
        rows: &[usize],
        cols: &[usize],
    ) -> rustlab_core::SparseMat {
        // Original index → every output position that selects it.
        let positions = |sel: &[usize], n: usize| {
            let mut map: Vec<Vec<usize>> = vec![Vec::new(); n];
            for (out, &i) in sel.iter().enumerate() {
                map[i].push(out);
            }
            map
        };
        let row_map = positions(rows, sm.rows);
        let col_map = positions(cols, sm.cols);
        let mut entries = Vec::new();
        for &(r, c, v) in &sm.entries {
            let (rs, cs) = (&row_map[r], &col_map[c]);
            if rs.is_empty() || cs.is_empty() {
                continue;
            }
            for &nr in rs {
                for &nc in cs {
                    entries.push((nr, nc, v));
                }
            }
        }
        rustlab_core::SparseMat::new(rows.len(), cols.len(), entries)
    }

    fn index_2d(&self, row_idx: Value, col_idx: Value) -> Result<Value, String> {
        if let Value::Tensor3(t) = self {
            let (m, n, p) = (t.shape()[0], t.shape()[1], t.shape()[2]);
            let rows = Self::resolve_index_dim(&row_idx, m)?;
            let cols = Self::resolve_index_dim(&col_idx, n * p)?;
            if rows.len() == 1 && cols.len() == 1 {
                let c = cols[0];
                return Ok(Self::from_c64(t[[rows[0], c % n, c / n]]));
            }
            return Value::Matrix(Self::tensor3_folded(t).into()).index_2d(row_idx, col_idx);
        }
        match self {
            Value::Matrix(m) => {
                let rows = Self::resolve_index_dim(&row_idx, m.nrows())?;
                let cols = Self::resolve_index_dim(&col_idx, m.ncols())?;

                if rows.len() == 1 && cols.len() == 1 {
                    // Single element
                    Ok(Self::from_c64(m[[rows[0], cols[0]]]))
                } else if rows.len() == 1 {
                    // Single row → Vector
                    let r = rows[0];
                    if let Some((c0, n)) = Self::run_of(&cols) {
                        return Ok(Value::Vector(
                            m.slice(ndarray::s![r, c0..c0 + n]).to_owned().into(),
                        ));
                    }
                    Ok(Value::Vector(
                        Array1::from_iter(cols.iter().map(|&c| m[[r, c]])).into(),
                    ))
                } else if cols.len() == 1 {
                    // Single column → Vector
                    let c = cols[0];
                    Ok(Value::Vector(
                        Array1::from_iter(rows.iter().map(|&r| m[[r, c]])).into(),
                    ))
                } else if let (Some((r0, nr)), Some((c0, nc))) =
                    (Self::run_of(&rows), Self::run_of(&cols))
                {
                    // Block of consecutive rows and columns (`M(:, a:b)`):
                    // copy it as a slice, row by row, instead of per element.
                    let out = super::elementwise::par_block_copy(m, (r0, nr), (c0, nc))
                        .unwrap_or_else(|| {
                            m.slice(ndarray::s![r0..r0 + nr, c0..c0 + nc]).to_owned()
                        });
                    Ok(Value::Matrix(out.into()))
                } else {
                    // Submatrix
                    let nr = rows.len();
                    let nc = cols.len();
                    let mut data: Vec<C64> = Vec::with_capacity(nr * nc);
                    for &r in &rows {
                        for &c in &cols {
                            data.push(m[[r, c]]);
                        }
                    }
                    Ok(Value::Matrix(
                        Array2::from_shape_vec((nr, nc), data)
                            .map_err(|e| e.to_string())?
                            .into(),
                    ))
                }
            }
            Value::Vector(_) => {
                // Allow v(i, 1) or v(1, j) for column/row vector indexing.
                // The singleton side may be a 1×1 matrix (`ones(1, 1)`).
                match (&row_idx, &col_idx) {
                    (_, c) if Self::subscript_is_one(c) => self.index_1d(row_idx),
                    (r, _) if Self::subscript_is_one(r) => self.index_1d(col_idx),
                    _ => Err("2D indexing on a vector requires one dimension to be 1".to_string()),
                }
            }
            Value::SparseMatrix(sm) => {
                // Same subscript resolution (and errors) as a dense matrix.
                let rows = Self::resolve_index_dim(&row_idx, sm.rows)?;
                let cols = Self::resolve_index_dim(&col_idx, sm.cols)?;
                // A single element is a scalar (MATLAB). Every other
                // selection — including a single row `S(k, :)`, a single
                // column `S(:, k)`, empty `S(:, [])`, and multi-row /
                // multi-column blocks — stays sparse, gathered from the
                // stored entries in O(nnz + selected).
                if rows.len() == 1 && cols.len() == 1 {
                    return Ok(Self::from_c64(sm.get(rows[0], cols[0])));
                }
                Ok(Value::SparseMatrix(Self::sparse_submatrix(
                    sm, &rows, &cols,
                )))
            }
            Value::Logical(a) => {
                let rows = Self::resolve_index_dim(&row_idx, a.rows())?;
                let cols = Self::resolve_index_dim(&col_idx, a.cols())?;
                if rows.len() == 1 && cols.len() == 1 {
                    return Self::logical_row(vec![a.get(rows[0], cols[0]).unwrap_or(false)]);
                }
                let mut flags = Vec::with_capacity(rows.len() * cols.len());
                for &r in &rows {
                    for &c in &cols {
                        flags.push(a.get(r, c).unwrap_or(false));
                    }
                }
                let (nr, nc) = (rows.len(), cols.len());
                // A single row or column stays a logical row, matching
                // `M(i, :)` returning a vector.
                if nr == 1 || nc == 1 {
                    return LogicalArray::row(flags)
                        .map(Value::Logical)
                        .map_err(|e| e.to_string());
                }
                LogicalArray::from_flags(flags, nr, nc)
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            other => Err(format!(
                "2D indexing requires a matrix, got {}",
                other.type_name()
            )),
        }
    }

    /// A `(m, n, p)` tensor as the `m × (n·p)` matrix with column `k·n + j`:
    /// MATLAB's view for two subscripts, and the same column-major order as
    /// `T(:)`.
    fn tensor3_folded(t: &ndarray::Array3<C64>) -> Array2<C64> {
        let (m, n, p) = (t.shape()[0], t.shape()[1], t.shape()[2]);
        Array2::from_shape_fn((m, n * p), |(i, c)| t[[i, c % n, c / n]])
    }

    /// 1-based indexing into a Tensor3: `A(i, j, k)`.
    ///
    /// Matches MATLAB: keep leading / middle singletons, drop only
    /// *trailing* singletons (while keeping at least two dimensions). So
    /// `A(i, :, :)` is `1×n×p`, `A(:, j, :)` is `m×1×p`, `A(:, :, k)` is
    /// `m×n`, `A(i, j, :)` is `1×1×p`, and `A(i, :, k)` is `1×n`. A single
    /// element is still a scalar.
    fn index_3d(&self, i_idx: Value, j_idx: Value, k_idx: Value) -> Result<Value, String> {
        let t = match self {
            Value::Tensor3(t) => t,
            other => {
                return Err(format!(
                    "3D indexing requires a tensor3, got {}",
                    other.type_name()
                ))
            }
        };
        let (m, n, p) = (t.shape()[0], t.shape()[1], t.shape()[2]);
        let is_all = |v: &Value| matches!(v, Value::All);
        let rows = Self::resolve_index_dim(&i_idx, m)?;
        let cols = Self::resolve_index_dim(&j_idx, n)?;
        let pages = Self::resolve_index_dim(&k_idx, p)?;
        let (nr, nc, np) = (rows.len(), cols.len(), pages.len());

        // Single-element extract (MATLAB returns a scalar, not 1×1×1).
        if nr == 1 && nc == 1 && np == 1 {
            return Ok(Self::from_c64(t[[rows[0], cols[0], pages[0]]]));
        }

        // All-range extract: clone the whole tensor.
        if is_all(&i_idx) && is_all(&j_idx) && is_all(&k_idx) {
            return Ok(Value::Tensor3(t.clone()));
        }

        // Gather in (r, c, k) C-order — same layout Array3 expects.
        let mut data: Vec<C64> = Vec::with_capacity(nr * nc * np);
        for &r in &rows {
            for &c in &cols {
                for &k in &pages {
                    data.push(t[[r, c, k]]);
                }
            }
        }

        // Drop trailing singletons while rank would stay ≥ 2 (MATLAB).
        let mut shape = vec![nr, nc, np];
        while shape.len() > 2 && shape.last() == Some(&1) {
            shape.pop();
        }
        match shape.as_slice() {
            [a, b, c] => Ok(Value::Tensor3(
                ndarray::Array3::from_shape_vec((*a, *b, *c), data)
                    .map_err(|e| e.to_string())?
                    .into(),
            )),
            [a, b] => Ok(Value::Matrix(
                Array2::from_shape_vec((*a, *b), data)
                    .map_err(|e| e.to_string())?
                    .into(),
            )),
            _ => unreachable!("index_3d keeps at least two dimensions"),
        }
    }

    /// Logical NOT. `!` is MATLAB's `~`.
    ///
    /// A scalar result is [`Value::Bool`]. An array result is a logical
    /// array. A value is true when it is not exact zero (both parts, for
    /// complex); `NaN` is true, so `!NaN` is false.
    /// Element-wise logical not.
    ///
    /// A scalar bool, number, or integer stays [`Value::Bool`]. An array
    /// becomes a [`Value::Logical`]. A numeric value is false only when both
    /// parts are exact `0` (`!NaN` is false, because `NaN` is truthy). A
    /// string is an error.
    ///
    /// # Examples
    ///
    /// ```
    /// use rustlab_script::Value;
    /// assert!(matches!(Value::Scalar(0.0).not().unwrap(), Value::Bool(true)));
    /// assert!(matches!(Value::Scalar(1.0).not().unwrap(), Value::Bool(false)));
    /// assert!(Value::Str("no".into()).not().is_err());
    /// ```
    pub fn not(self) -> Result<Value, String> {
        let flags_from = |re: f64, im: f64| re == 0.0 && im == 0.0;
        match self {
            Value::Bool(b) => Ok(Value::Bool(!b)),
            Value::Logical(a) => Ok(Value::Logical(a.not())),
            Value::Scalar(x) => Ok(Value::Bool(x == 0.0)),
            Value::Int { data, .. } => Ok(Value::Bool(data == 0)),
            Value::Complex(c) => Ok(Value::Bool(flags_from(c.re, c.im))),
            Value::Vector(v) => {
                let n = Shared::len(&v);
                let flags: Vec<bool> = if let Some(r) = Shared::real_slice(&v) {
                    r.iter().map(|&x| x == 0.0).collect()
                } else {
                    v.iter().map(|c| flags_from(c.re, c.im)).collect()
                };
                LogicalArray::from_flags(flags, 1, n)
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            Value::Matrix(m) => {
                let s = Shared::shape(&m);
                let flags: Vec<bool> = if let Some(r) = Shared::real_slice(&m) {
                    r.iter().map(|&x| x == 0.0).collect()
                } else {
                    m.iter().map(|c| flags_from(c.re, c.im)).collect()
                };
                LogicalArray::from_flags(flags, s[0], s[1])
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            Value::Tensor3(t) => super::tensor3_lift::lift(
                "!",
                &[Value::Tensor3(t)],
                |e| e,
                |mut a| a.pop().expect("one operand").not(),
            )
            .expect("a Tensor3 operand"),
            other => Err(format!(
                "'!' operator requires bool or a numeric array, got {}",
                other.type_name()
            )),
        }
    }

    /// Truth value for the short-circuit logical operators `&&` / `||`.
    /// Matches matlab/octave: scalars are truthy iff non-zero (complex iff
    /// either part is non-zero). A 1-element logical is that element. A
    /// wider array is an error — matlab requires explicit `any(...)` /
    /// `all(...)` to collapse it first.
    ///
    /// # Examples
    ///
    /// ```
    /// use rustlab_script::Value;
    /// assert!(Value::Scalar(2.0).is_truthy_for_logical().unwrap());
    /// assert!(!Value::Bool(false).is_truthy_for_logical().unwrap());
    /// ```
    pub fn is_truthy_for_logical(&self) -> Result<bool, String> {
        match self {
            Value::Bool(b) => Ok(*b),
            Value::Logical(a) if a.len() == 1 => {
                Ok(a.as_slice().first().copied().unwrap_or(0) != 0)
            }
            Value::Scalar(s) => Ok(*s != 0.0),
            Value::Int { data, .. } => Ok(*data != 0),
            Value::Complex(c) => Ok(c.re != 0.0 || c.im != 0.0),
            other => Err(format!(
                "&&/||: operand must be scalar (got {}); use any() or all() to reduce a matrix/vector",
                other.type_name()
            )),
        }
    }

    /// Same-class integer arithmetic. Operands fit in `u64` so `i128` has
    /// headroom for `+`/`-`; only a 64-bit-class multiply can exceed `i128`,
    /// which is caught and resolved at the class width. `/` and `^` round half
    /// away from zero; divide-by-zero saturates by sign (MATLAB convention).
    fn int_arith(
        op: BinOp,
        a: i128,
        b: i128,
        class: IntClass,
        mode: OverflowMode,
    ) -> Result<i128, String> {
        use BinOp::*;
        let checked: Option<i128> = match op {
            Add => a.checked_add(b),
            Sub => a.checked_sub(b),
            Mul | ElemMul => a.checked_mul(b),
            Div | ElemDiv => {
                if b == 0 {
                    return Ok(match a.cmp(&0) {
                        std::cmp::Ordering::Greater => class.max(),
                        std::cmp::Ordering::Less => class.min(),
                        std::cmp::Ordering::Equal => 0,
                    });
                }
                return Ok(class.from_f64((a as f64) / (b as f64), mode));
            }
            Pow | ElemPow => {
                return Ok(class.from_f64((a as f64).powf(b as f64), mode));
            }
            _ => return Err("operator not supported for integers".to_string()),
        };
        match checked {
            Some(v) => Ok(class.coerce(v, mode)),
            None => {
                // Only a 64-bit-class multiply reaches here (exceeded i128).
                match mode {
                    OverflowMode::Saturate => {
                        let positive = (a > 0) == (b > 0);
                        Ok(if positive { class.max() } else { class.min() })
                    }
                    OverflowMode::Wrap => {
                        let w = class.bits();
                        let mask = (1u128 << w) - 1;
                        let prod = (a as u128).wrapping_mul(b as u128) & mask;
                        let val = if class.is_signed() && prod >= (1u128 << (w - 1)) {
                            prod as i128 - (1i128 << w)
                        } else {
                            prod as i128
                        };
                        Ok(val)
                    }
                }
            }
        }
    }

    /// Widen an integer value to its double-backed equivalent (scalar/vector/
    /// matrix). Non-integer values pass through unchanged.
    pub(crate) fn widen_int(v: Value) -> Value {
        match v {
            Value::Int { data, .. } => Value::Scalar(data as f64),
            Value::IntArray {
                data, rows, cols, ..
            } => {
                let m = Self::int_array_to_cmatrix(&data, rows, cols);
                if rows == 1 || cols == 1 {
                    Value::Vector(m.iter().copied().collect::<CVector>().into())
                } else {
                    Value::Matrix(m.into())
                }
            }
            other => other,
        }
    }

    /// Dispatch for an op where at least one operand is an integer value.
    /// Same-class integer ⊗ integer (scalar or array, matching shape or
    /// scalar broadcast) stays integer; different classes error; anything
    /// mixed with a non-integer — and every comparison — widens to double and
    /// reruns through [`binop`] (Deviation A: `int ⊗ double → double`).
    fn int_binop(op: BinOp, lhs: Value, rhs: Value) -> Result<Value, String> {
        use BinOp::*;

        // Comparisons always go through the double path (Bool / 0-1 arrays).
        if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
            return Self::binop(op, Self::widen_int(lhs), Self::widen_int(rhs));
        }

        let both_integer = matches!(lhs, Value::Int { .. } | Value::IntArray { .. })
            && matches!(rhs, Value::Int { .. } | Value::IntArray { .. });
        if !both_integer {
            // One integer, one non-integer: widen and defer (Deviation A).
            return Self::binop(op, Self::widen_int(lhs), Self::widen_int(rhs));
        }

        // Both integers — enforce same class.
        let (ca, ma) = Self::int_meta(&lhs);
        let cb = Self::int_meta(&rhs).0;
        if ca != cb {
            return Err(format!(
                "operands have different integer classes ({} vs {}); cast one explicitly",
                ca.name(),
                cb.name()
            ));
        }

        match (lhs, rhs) {
            (Value::Int { data: a, .. }, Value::Int { data: b, .. }) => Ok(Value::Int {
                data: Self::int_arith(op, a, b, ca, ma)?,
                class: ca,
                overflow: ma,
            }),
            (
                Value::IntArray {
                    data: da,
                    rows,
                    cols,
                    ..
                },
                Value::IntArray {
                    data: db,
                    rows: rb,
                    cols: cb_,
                    ..
                },
            ) => {
                if (rows, cols) != (rb, cb_) {
                    return Err(format!(
                        "integer array shapes {}×{} and {}×{} do not match",
                        rows, cols, rb, cb_
                    ));
                }
                let data: Result<Vec<i128>, String> = da
                    .iter()
                    .zip(db.iter())
                    .map(|(&x, &y)| Self::int_arith(op, x, y, ca, ma))
                    .collect();
                Ok(Value::int_array(data?, rows, cols, ca, ma))
            }
            // Array ⊗ scalar-int broadcast — array on the left.
            (
                Value::IntArray {
                    data, rows, cols, ..
                },
                Value::Int { data: s, .. },
            ) => {
                let out: Result<Vec<i128>, String> = data
                    .iter()
                    .map(|&x| Self::int_arith(op, x, s, ca, ma))
                    .collect();
                Ok(Value::int_array(out?, rows, cols, ca, ma))
            }
            // Scalar-int ⊗ array broadcast — scalar on the left (order matters
            // for `-`, `/`, `^`).
            (
                Value::Int { data: s, .. },
                Value::IntArray {
                    data, rows, cols, ..
                },
            ) => {
                let out: Result<Vec<i128>, String> = data
                    .iter()
                    .map(|&x| Self::int_arith(op, s, x, ca, ma))
                    .collect();
                Ok(Value::int_array(out?, rows, cols, ca, ma))
            }
            _ => unreachable!("both_integer guaranteed integer operands"),
        }
    }

    /// Class-preserving transpose of an integer scalar/array (integers are
    /// real, so conjugate and plain transpose coincide).
    fn transpose_int(v: Value) -> Value {
        match v {
            Value::Int { .. } => v,
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                overflow,
            } => {
                // Release builds keep the multiply. Debug builds refuse a
                // wrapped product before that repeat expression runs.
                debug_assert_eq!(
                    rows.checked_mul(cols),
                    Some(data.len()),
                    "integer transpose size"
                );
                let mut nd = vec![0i128; rows * cols];
                for r in 0..rows {
                    for c in 0..cols {
                        nd[c * rows + r] = data[r * cols + c];
                    }
                }
                Value::int_array(nd, cols, rows, class, overflow)
            }
            _ => v,
        }
    }

    /// Re-tag a double-backed selection (from indexing a widened `IntArray`)
    /// back to an integer `class`. Selected values are exact integers, so the
    /// `as i128` conversion is lossless and `coerce` is an identity.
    fn retag_as_int(v: Value, class: IntClass, overflow: OverflowMode) -> Value {
        let tag = |x: f64| class.coerce(x as i128, overflow);
        match v {
            Value::Scalar(n) => Value::Int {
                data: tag(n),
                class,
                overflow,
            },
            Value::Complex(c) => Value::Int {
                data: tag(c.re),
                class,
                overflow,
            },
            Value::Vector(vec) => {
                let n = vec.len();
                Value::int_array(
                    vec.iter().map(|c| tag(c.re)).collect(),
                    1,
                    n,
                    class,
                    overflow,
                )
            }
            Value::Matrix(m) => {
                let (r, c) = (m.nrows(), m.ncols());
                Value::int_array(m.iter().map(|z| tag(z.re)).collect(), r, c, class, overflow)
            }
            other => other,
        }
    }

    /// `(class, overflow)` of an integer value. Panics on non-integers — only
    /// called after an integer check.
    fn int_meta(v: &Value) -> (IntClass, OverflowMode) {
        match v {
            Value::Int {
                class, overflow, ..
            }
            | Value::IntArray {
                class, overflow, ..
            } => (*class, *overflow),
            _ => unreachable!("int_meta on non-integer"),
        }
    }

    /// `logical(x)`. A scalar (including `bool`) stays [`Value::Bool`].
    /// An array becomes a [`Value::Logical`]. Exact `0` and `-0` are false;
    /// every other real, including `NaN`, is true. A nonzero imaginary part
    /// is an error.
    pub(crate) fn to_logical(&self) -> Result<Value, String> {
        fn flag(re: f64, im: f64) -> Result<bool, String> {
            if im != 0.0 {
                return Err("logical: complex values cannot be converted to logical".to_string());
            }
            Ok(re != 0.0)
        }
        match self {
            Value::Bool(b) => Ok(Value::Bool(*b)),
            Value::Logical(a) => Ok(Value::Logical(a.clone())),
            Value::Scalar(x) => Ok(Value::Bool(flag(*x, 0.0)?)),
            Value::Complex(c) => Ok(Value::Bool(flag(c.re, c.im)?)),
            Value::Int { data, .. } => Ok(Value::Bool(*data != 0)),
            Value::IntArray {
                data, rows, cols, ..
            } => {
                let flags = data.iter().map(|x| *x != 0).collect();
                LogicalArray::from_flags(flags, *rows, *cols)
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            Value::Vector(v) => {
                let n = Shared::len(v);
                let flags = if let Some(r) = Shared::real_slice(v) {
                    r.iter()
                        .map(|&x| Ok(x != 0.0))
                        .collect::<Result<Vec<_>, String>>()?
                } else {
                    v.iter()
                        .map(|c| flag(c.re, c.im))
                        .collect::<Result<Vec<_>, _>>()?
                };
                LogicalArray::from_flags(flags, 1, n)
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            Value::Matrix(m) => {
                let s = Shared::shape(m);
                let flags = if let Some(r) = Shared::real_slice(m) {
                    r.iter()
                        .map(|&x| Ok(x != 0.0))
                        .collect::<Result<Vec<_>, String>>()?
                } else if let Some(sl) = m.as_slice() {
                    sl.iter()
                        .map(|c| flag(c.re, c.im))
                        .collect::<Result<Vec<_>, _>>()?
                } else {
                    let mut flags = Vec::with_capacity(s[0] * s[1]);
                    for i in 0..s[0] {
                        for j in 0..s[1] {
                            flags.push(flag(m[[i, j]].re, m[[i, j]].im)?);
                        }
                    }
                    flags
                };
                LogicalArray::from_flags(flags, s[0], s[1])
                    .map(Value::Logical)
                    .map_err(|e| e.to_string())
            }
            other => Err(format!("logical: cannot convert {}", other.type_name())),
        }
    }

    /// `double(a)`: the logical array as `0` / `1` doubles of the same
    /// shape. A `1×1` logical becomes a scalar; every other shape, a single
    /// row included, is a real matrix of that shape.
    pub(crate) fn logical_as_double(a: &LogicalArray) -> Value {
        let data: Vec<f64> = a
            .as_slice()
            .iter()
            .map(|&b| if b != 0 { 1.0 } else { 0.0 })
            .collect();
        if a.rows() == 1 && a.cols() == 1 {
            return Value::Scalar(data.first().copied().unwrap_or(0.0));
        }
        Value::real_matrix(
            Array2::from_shape_vec((a.rows(), a.cols()), data).expect("logical shape"),
        )
    }

    /// [`Self::logical_as_double`], except a single row becomes a 1-D real
    /// vector. Arithmetic with a vector operand and `[…]` concatenation use
    /// it, so `x .* (x > 0)` stays a vector when `x` is one.
    pub(crate) fn logical_as_double_row_vector(a: &LogicalArray) -> Value {
        if a.rows() == 1 && a.cols() != 1 {
            let data: Vec<f64> = a
                .as_slice()
                .iter()
                .map(|&b| if b != 0 { 1.0 } else { 0.0 })
                .collect();
            return Value::real_vector(Array1::from_vec(data));
        }
        Self::logical_as_double(a)
    }

    /// A builtin argument: a logical array or a bool becomes its `0` / `1`
    /// doubles.
    pub(crate) fn widen_logical(v: Value) -> Value {
        match v {
            Value::Logical(a) => Self::logical_as_double(&a),
            Value::Bool(b) => Value::Scalar(if b { 1.0 } else { 0.0 }),
            other => other,
        }
    }

    /// The result of a class-preserving builtin (`reshape`, `sort`, `max`,
    /// …) called on logical data, as a logical again. Only a real result
    /// whose every element is exactly `0` or `1` converts; a scalar is a
    /// `bool`. For a multi-output call only the first output converts
    /// (`[m, i] = max(L)` keeps `i` numeric).
    pub(crate) fn relogical(v: Value) -> Value {
        fn bit(z: &C64) -> Option<bool> {
            if z.im != 0.0 {
                return None;
            }
            if z.re == 0.0 {
                Some(false)
            } else if z.re == 1.0 {
                Some(true)
            } else {
                None
            }
        }
        match v {
            Value::Scalar(x) if x == 0.0 || x == 1.0 => Value::Bool(x == 1.0),
            Value::Vector(ref x) => {
                let flags: Option<Vec<bool>> = x.iter().map(bit).collect();
                match flags.and_then(|f| LogicalArray::row(f).ok()) {
                    Some(a) => Value::Logical(a),
                    None => v,
                }
            }
            Value::Matrix(ref m) => {
                let (rows, cols) = m.dim();
                let flags: Option<Vec<bool>> = (0..rows)
                    .flat_map(|i| (0..cols).map(move |j| (i, j)))
                    .map(|(i, j)| bit(&m[[i, j]]))
                    .collect();
                match flags.and_then(|f| LogicalArray::from_flags(f, rows, cols).ok()) {
                    Some(a) => Value::Logical(a),
                    None => v,
                }
            }
            Value::Tuple(mut items) => {
                if let Some(first) = items.first_mut() {
                    let taken = std::mem::replace(first, Value::None);
                    *first = Self::relogical(taken);
                }
                Value::Tuple(items)
            }
            other => other,
        }
    }

    /// `n×1` column compared with a length-`n` vector, the pairs
    /// [`Self::column_elem`] uses for `+` and `.*`. The result is a `1×n`
    /// logical. `None` when this is not that pair, so singleton dimensions
    /// can still expand (a `3×1` matrix against a `1×3` matrix is `3×3`).
    fn compare_column_with_vector(
        op: BinOp,
        lhs: &Value,
        rhs: &Value,
    ) -> Option<Result<Value, String>> {
        let (col, vec, col_left) = match (lhs, rhs) {
            (Value::Matrix(m), Value::Vector(v)) => (m, v, true),
            (Value::Vector(v), Value::Matrix(m)) => (m, v, false),
            _ => return None,
        };
        let shape = Shared::shape(col);
        let n = Shared::len(vec);
        if shape[1] != 1 || shape[0] != n {
            return None;
        }
        let col_re: Vec<f64> = if let Some(r) = Shared::real_slice(col) {
            r[..n].to_vec()
        } else {
            (0..n).map(|i| col[[i, 0]].re).collect()
        };
        let vec_re: Vec<f64> = if let Some(r) = Shared::real_slice(vec) {
            r.to_vec()
        } else {
            vec.iter().map(|c| c.re).collect()
        };
        let flag = |a: f64, b: f64| -> bool {
            match op {
                BinOp::Eq => a == b,
                BinOp::Ne => a != b,
                BinOp::Lt => a < b,
                BinOp::Le => a <= b,
                BinOp::Gt => a > b,
                BinOp::Ge => a >= b,
                _ => unreachable!("compare_column_with_vector is only called for comparisons"),
            }
        };
        let flags: Vec<bool> = if col_left {
            col_re
                .into_iter()
                .zip(vec_re)
                .map(|(a, b)| flag(a, b))
                .collect()
        } else {
            vec_re
                .into_iter()
                .zip(col_re)
                .map(|(a, b)| flag(a, b))
                .collect()
        };
        Some(
            LogicalArray::from_flags(flags, 1, n)
                .map(Value::Logical)
                .map_err(|e| e.to_string()),
        )
    }

    /// One dimension of an implicit expansion: equal, or one side 1.
    fn cmp_broadcast_dim(a: usize, b: usize) -> Option<usize> {
        if a == b {
            Some(a)
        } else if a == 1 {
            Some(b)
        } else if b == 1 {
            Some(a)
        } else {
            None
        }
    }

    /// Relational operators. Two scalars (including `bool`) return [`Value::Bool`].
    /// An array operand returns a [`Value::Logical`]. Real parts are compared,
    /// including `NaN` (which compares false for `==` and true for `~=`).
    /// Pairing matches `+` and `.*`: an `n×1` column with a length-`n` vector
    /// is element-wise, other arrays repeat a dimension of length 1, and two
    /// vectors must be the same length.
    fn compare_numeric(op: BinOp, lhs: &Value, rhs: &Value) -> Result<Value, String> {
        if matches!(lhs, Value::Tensor3(_)) || matches!(rhs, Value::Tensor3(_)) {
            let args = [lhs.clone(), rhs.clone()];
            return super::tensor3_lift::lift(
                "comparison",
                &args,
                |e| e,
                |a| Self::compare_numeric(op, &a[0], &a[1]),
            )
            .expect("a Tensor3 operand");
        }
        enum Side {
            Scalar(f64),
            Grid {
                rows: usize,
                cols: usize,
                re: Vec<f64>,
            },
        }
        fn side(v: &Value) -> Result<Side, String> {
            match v {
                Value::Scalar(x) => Ok(Side::Scalar(*x)),
                Value::Bool(b) => Ok(Side::Scalar(if *b { 1.0 } else { 0.0 })),
                Value::Logical(a) => Ok(Side::Grid {
                    rows: a.rows(),
                    cols: a.cols(),
                    re: a
                        .as_slice()
                        .iter()
                        .map(|&b| if b != 0 { 1.0 } else { 0.0 })
                        .collect(),
                }),
                Value::Vector(v) => {
                    let n = Shared::len(v);
                    let re = if let Some(r) = Shared::real_slice(v) {
                        r.to_vec()
                    } else {
                        v.iter().map(|c| c.re).collect()
                    };
                    Ok(Side::Grid {
                        rows: 1,
                        cols: n,
                        re,
                    })
                }
                Value::Matrix(m) => {
                    let s = Shared::shape(m);
                    let re = if let Some(r) = Shared::real_slice(m) {
                        r.to_vec()
                    } else if let Some(sl) = m.as_slice() {
                        sl.iter().map(|c| c.re).collect()
                    } else {
                        let mut re = Vec::with_capacity(s[0] * s[1]);
                        for i in 0..s[0] {
                            for j in 0..s[1] {
                                re.push(m[[i, j]].re);
                            }
                        }
                        re
                    };
                    Ok(Side::Grid {
                        rows: s[0],
                        cols: s[1],
                        re,
                    })
                }
                other => Err(format!(
                    "comparison requires compatible operands, got {}",
                    other.type_name()
                )),
            }
        }
        let flag = |a: f64, b: f64| match op {
            BinOp::Eq => a == b,
            BinOp::Ne => a != b,
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            _ => unreachable!("comparison"),
        };
        let logical = |flags: Vec<bool>, rows: usize, cols: usize| {
            LogicalArray::from_flags(flags, rows, cols)
                .map(Value::Logical)
                .map_err(|e| e.to_string())
        };
        if let Some(ans) = Self::compare_column_with_vector(op, lhs, rhs) {
            return ans;
        }
        let both_vectors = matches!((lhs, rhs), (Value::Vector(_), Value::Vector(_)));
        let left = side(lhs)?;
        let right = side(rhs)?;
        match (left, right) {
            (Side::Scalar(a), Side::Scalar(b)) => Ok(Value::Bool(flag(a, b))),
            (Side::Scalar(s), Side::Grid { rows, cols, re }) => {
                logical(re.into_iter().map(|x| flag(s, x)).collect(), rows, cols)
            }
            (Side::Grid { rows, cols, re }, Side::Scalar(s)) => {
                logical(re.into_iter().map(|x| flag(x, s)).collect(), rows, cols)
            }
            (
                Side::Grid {
                    rows: r1,
                    cols: c1,
                    re: a,
                },
                Side::Grid {
                    rows: r2,
                    cols: c2,
                    re: b,
                },
            ) => {
                // Two vectors do not stretch, not even a length-1 vector.
                // `+` and `.*` report a length mismatch for the same pair.
                if both_vectors && c1 != c2 {
                    return Err(format!("comparison length mismatch: {c1} vs {c2}"));
                }
                let (Some(rows), Some(cols)) = (
                    Self::cmp_broadcast_dim(r1, r2),
                    Self::cmp_broadcast_dim(c1, c2),
                ) else {
                    if r1 == 1 && r2 == 1 {
                        return Err(format!("comparison length mismatch: {c1} vs {c2}"));
                    }
                    return Err(format!("comparison shape mismatch: {r1}x{c1} vs {r2}x{c2}"));
                };
                if (r1, c1) == (r2, c2) {
                    return logical(
                        a.into_iter().zip(b).map(|(x, y)| flag(x, y)).collect(),
                        r1,
                        c1,
                    );
                }
                if rustlab_core::checked_elems(&[rows, cols], rustlab_core::ELEM_U8).is_err() {
                    return Err(rustlab_core::variable_too_large(
                        "comparison",
                        &[rows, cols],
                    ));
                }
                let at = |re: &[f64], r: usize, c: usize, i: usize, j: usize| {
                    let ii = if r == 1 { 0 } else { i };
                    let jj = if c == 1 { 0 } else { j };
                    re[ii * c + jj]
                };
                let mut flags = Vec::with_capacity(rows * cols);
                for i in 0..rows {
                    for j in 0..cols {
                        flags.push(flag(at(&a, r1, c1, i, j), at(&b, r2, c2, i, j)));
                    }
                }
                logical(flags, rows, cols)
            }
        }
    }

    pub fn binop(op: BinOp, lhs: Value, rhs: Value) -> Result<Value, String> {
        use BinOp::*;

        // Logical operators: scalar truthiness, eager. Short-circuiting is
        // handled in the evaluator (`Expr::BinOp` arm) so that `false && rhs`
        // never evaluates rhs at all. This direct path exists for callers
        // that already have both values in hand.
        if matches!(op, And | Or) {
            let a = lhs.is_truthy_for_logical()?;
            let b = rhs.is_truthy_for_logical()?;
            return Ok(Value::Bool(match op {
                And => a && b,
                Or => a || b,
                _ => unreachable!(),
            }));
        }

        // `A .\ B` is element-wise `B ./ A`. The operands are moved, not cloned.
        if op == ElemLeftDiv {
            return Self::binop(ElemDiv, rhs, lhs);
        }

        // `b / dA` with a `decomposition`.
        if op == Div && matches!(rhs, Value::Decomposition(_)) {
            return super::linsys::mrdivide(lhs, rhs);
        }

        // `A\b`. Scalar `A` is element-wise; everything else is a linear solve.
        if op == LeftDiv {
            let lhs = Self::widen_int(lhs);
            let rhs = Self::widen_int(rhs);
            return super::linsys::mldivide(lhs, rhs);
        }

        // Integer-typed operands (dev/plans/integer_types.md). Same-class
        // int⊗int stays integer; cross-class errors; int⊗double promotes to
        // double (Deviation A). Handled before the scalar/array arms below.
        if matches!(lhs, Value::Int { .. } | Value::IntArray { .. })
            || matches!(rhs, Value::Int { .. } | Value::IntArray { .. })
        {
            return Self::int_binop(op, lhs, rhs);
        }

        // Comparisons: scalars (and `bool`) return Bool. Arrays return a
        // logical array. Strings stay a separate equality.
        if matches!(op, Eq | Ne | Lt | Le | Gt | Ge) {
            if let (Value::Str(a), Value::Str(b)) = (&lhs, &rhs) {
                return Ok(Value::Bool(match op {
                    Eq => a == b,
                    Ne => a != b,
                    _ => return Err("ordered comparison not defined for strings".to_string()),
                }));
            }
            return match Self::compare_numeric(op, &lhs, &rhs) {
                Ok(v) => Ok(v),
                Err(e) if e.starts_with("comparison requires compatible operands, got ") => {
                    Err(format!(
                        "comparison requires compatible operands, got {} and {}",
                        lhs.type_name(),
                        rhs.type_name()
                    ))
                }
                Err(e) => Err(e),
            };
        }

        // Coerce bool and logical operands to numeric 0/1 for arithmetic.
        // `true + 1` is 2. `sum` of a comparison counts trues itself.
        // A logical row next to a 1-D vector becomes a vector, so the pair
        // keeps the vector rules; otherwise it is a matrix like `double`.
        let promote = |v: Value, partner_is_vector: bool| match v {
            Value::Bool(b) => Value::Scalar(if b { 1.0 } else { 0.0 }),
            Value::Logical(a) if partner_is_vector => Self::logical_as_double_row_vector(&a),
            Value::Logical(a) => Self::logical_as_double(&a),
            other => other,
        };
        let lhs_vec = matches!(lhs, Value::Vector(_));
        let rhs_vec = matches!(rhs, Value::Vector(_));
        let lhs = promote(lhs, rhs_vec);
        let rhs = promote(rhs, lhs_vec);

        // String concatenation
        if let (Value::Str(a), Value::Str(b)) = (&lhs, &rhs) {
            if op == Add {
                return Ok(Value::Str(format!("{}{}", a, b)));
            }
        }

        match (&lhs, &rhs) {
            // ── Scalar op Scalar ──────────────────────────────────────────────
            (Value::Scalar(a), Value::Scalar(b)) => {
                let (a, b) = (*a, *b);
                // A negative base with a non-integer exponent has no real value;
                // promote to the principal complex root (matching MATLAB/Octave
                // and `.^` on vectors/matrices) rather than returning NaN.
                if matches!(op, Pow | ElemPow) && a < 0.0 && b.fract() != 0.0 {
                    return Ok(Value::Complex(Self::pow_c64(
                        C64::new(a, 0.0),
                        C64::new(b, 0.0),
                    )));
                }
                let result = match op {
                    Add => a + b,
                    Sub => a - b,
                    Mul | ElemMul => a * b,
                    Div | ElemDiv => a / b,
                    Pow | ElemPow => a.powf(b),
                    _ => unreachable!(),
                };
                Ok(Value::Scalar(result))
            }

            // ── Complex arithmetic ────────────────────────────────────────────
            (Value::Scalar(_), Value::Complex(_))
            | (Value::Complex(_), Value::Scalar(_))
            | (Value::Complex(_), Value::Complex(_)) => {
                let a = Self::promote_to_complex(lhs)?;
                let b = Self::promote_to_complex(rhs)?;
                let result = match op {
                    Add => a + b,
                    Sub => a - b,
                    Mul | ElemMul => a * b,
                    Div | ElemDiv => Self::div_c64(a, b),
                    Pow | ElemPow => Self::pow_c64(a, b),
                    _ => unreachable!(),
                };
                Ok(Value::Complex(result))
            }

            // ── Vector op Vector ──────────────────────────────────────────────
            (Value::Vector(a), Value::Vector(b)) => {
                match op {
                    // `*` between two row vectors is a dimension error (both are 1×n).
                    // Use `dot(u,v)` for dot product, or `u * v'` (v' makes a column n×1).
                    Mul => {
                        return Err(format!(
                            "cannot multiply two row vectors [1×{}] * [1×{}]\n  hint: use `u * v'` for dot product (v' is a [{}×1] column)\n  hint: use `dot(u,v)` for the dot product directly\n  hint: use `.*` for element-wise multiply",
                            a.len(), b.len(), b.len()
                        ));
                    }
                    // Element-wise ops
                    Add | Sub | ElemMul | ElemDiv | ElemPow => {
                        if a.len() != b.len() {
                            return Err(format!(
                                "vector length mismatch: {} vs {}",
                                a.len(),
                                b.len()
                            ));
                        }
                        let result: CVector = match op {
                            Add => &**a + &**b,
                            Sub => &**a - &**b,
                            ElemMul => &**a * &**b,
                            ElemDiv => Array1::from_iter(
                                a.iter().zip(b.iter()).map(|(&x, &y)| Self::div_c64(x, y)),
                            ),
                            ElemPow => Array1::from_iter(
                                a.iter().zip(b.iter()).map(|(&x, &y)| Self::pow_c64(x, y)),
                            ),
                            _ => unreachable!(),
                        };
                        // §4 Option A: real-input → real-output for elem-ops.
                        let result = if matches!(op, ElemMul | ElemDiv | ElemPow)
                            && Self::vector_all_real(a)
                            && Self::vector_all_real(b)
                        {
                            Self::vector_zero_imag(result)
                        } else {
                            result
                        };
                        Ok(Value::Vector(result.into()))
                    }
                    Div => Err(
                        "cannot divide two vectors with /; use ./ for element-wise division"
                            .to_string(),
                    ),
                    Pow => Err(
                        "cannot raise two vectors with ^; use .^ for element-wise power"
                            .to_string(),
                    ),
                    _ => unreachable!(),
                }
            }

            // ── Scalar/Complex broadcast onto Vector ──────────────────────────
            (Value::Scalar(_), Value::Vector(_)) | (Value::Complex(_), Value::Vector(_)) => {
                // `scalar / v` solves `X * v = scalar`, not an element-wise scale.
                if op == Div {
                    return super::linsys::mrdivide(lhs, rhs);
                }
                let scalar = Self::promote_to_complex(lhs)?;
                let vec = match rhs {
                    Value::Vector(v) => v,
                    _ => unreachable!(),
                };
                let result: CVector = match op {
                    Add => Array1::from_iter(vec.iter().map(|&x| scalar + x)),
                    Sub => Array1::from_iter(vec.iter().map(|&x| scalar - x)),
                    Mul | ElemMul => Array1::from_iter(vec.iter().map(|&x| scalar * x)),
                    Div | ElemDiv => Array1::from_iter(vec.iter().map(|&x| Self::div_c64(scalar, x))),
                    Pow | ElemPow => {
                        Array1::from_iter(vec.iter().map(|&x| Self::pow_c64(scalar, x)))
                    }
                    _ => unreachable!(),
                };
                let result = if Self::scalar_rule_applies(op, scalar) && Self::vector_all_real(&vec) {
                    Self::vector_zero_imag(result)
                } else {
                    result
                };
                Ok(Value::Vector(result.into()))
            }

            // ── Vector broadcast with Scalar/Complex ──────────────────────────
            (Value::Vector(_), Value::Scalar(_)) | (Value::Vector(_), Value::Complex(_)) => {
                let vec = match lhs {
                    Value::Vector(v) => v,
                    _ => unreachable!(),
                };
                let scalar = Self::promote_to_complex(rhs)?;
                let result: CVector = match op {
                    Add => Array1::from_iter(vec.iter().map(|&x| x + scalar)),
                    Sub => Array1::from_iter(vec.iter().map(|&x| x - scalar)),
                    Mul | ElemMul => Array1::from_iter(vec.iter().map(|&x| x * scalar)),
                    Div | ElemDiv => Array1::from_iter(vec.iter().map(|&x| Self::div_c64(x, scalar))),
                    Pow | ElemPow => {
                        Array1::from_iter(vec.iter().map(|&x| Self::pow_c64(x, scalar)))
                    }
                    _ => unreachable!(),
                };
                let result = if Self::scalar_rule_applies(op, scalar) && Self::vector_all_real(&vec) {
                    Self::vector_zero_imag(result)
                } else {
                    result
                };
                Ok(Value::Vector(result.into()))
            }

            // ── Matrix * Matrix (matrix multiply for `*`, element-wise for `.*`) ──
            (Value::Matrix(a), Value::Matrix(b)) => match op {
                Mul => {
                    if a.ncols() != b.nrows() {
                        return Err(format!(
                                "matrix multiply: inner dimensions must match\n  left:  [{}×{}]\n  right: [{}×{}]\n  hint:  use .* for element-wise multiply",
                                a.nrows(), a.ncols(), b.nrows(), b.ncols()
                            ));
                    }
                    let product = rustlab_core::matmul::matmul(&a.view(), &b.view()).map_err(|_| {
                        rustlab_core::variable_too_large("*", &[a.nrows(), b.ncols()])
                    })?;
                    Ok(Value::Matrix(product.into()))
                }
                Add | Sub | ElemMul | ElemDiv => {
                    Self::elementwise_with_broadcast(a, b, op).map(|m| Value::Matrix(m.into()))
                }
                Div => super::linsys::mrdivide(Value::Matrix(a.clone()), Value::Matrix(b.clone())),
                ElemPow => {
                    Self::elementwise_with_broadcast(a, b, op).map(|m| Value::Matrix(m.into()))
                }
                Pow => {
                    // MATLAB mpower: both sides must be scalars (1×1 counts),
                    // or one side is a square matrix and the other a scalar.
                    // Two non-scalar matrices are an error — use .^.
                    let (ar, ac) = (a.nrows(), a.ncols());
                    let (br, bc) = (b.nrows(), b.ncols());
                    if ar == 1 && ac == 1 && br == 1 && bc == 1 {
                        let z = Self::pow_c64(a[[0, 0]], b[[0, 0]]);
                        return Ok(Value::Matrix(Array2::from_elem((1, 1), z).into()));
                    }
                    if ar == 1 && ac == 1 {
                        let base = a[[0, 0]];
                        let m = super::mpower::scalar_matrix_power(base, &b)?;
                        return Ok(Value::Matrix(m.into()));
                    }
                    if br == 1 && bc == 1 {
                        let exp = b[[0, 0]];
                        let m = super::mpower::matrix_power(&a, exp)?;
                        return Ok(Value::Matrix(m.into()));
                    }
                    Err(
                        "matrix power ^ requires a scalar exponent (or a scalar base); use .^ for element-wise power"
                            .into(),
                    )
                }
                _ => unreachable!(),
            },

            // ── Matrix * Vector (matrix × row-vector) ─────────────────────────
            // Vector is a row (1×n). Matrix(m×k) * row(1×n) requires k==1.
            // The common case M*v where v is meant as a column: write M * v' instead.
            (Value::Matrix(m), Value::Vector(v)) => {
                match op {
                    Mul => {
                        if m.ncols() != 1 {
                            return Err(format!(
                                "cannot multiply matrix [{}×{}] by row vector [1×{}]\n  hint: transpose v with v' to make a column vector [{}×1], then use M * v'",
                                m.nrows(), m.ncols(), v.len(), v.len()
                            ));
                        }
                        // Matrix(m×1) * row(1×n) = outer product Matrix(m×n).
                        // Real inputs give a real result (no `0·Inf` NaN
                        // in the imaginary part), as for `.*`.
                        let (nrows, ncols) = (m.nrows(), v.len());
                        if rustlab_core::checked_elems(&[nrows, ncols], rustlab_core::ELEM_C64).is_err() {
                            return Err(rustlab_core::variable_too_large("*", &[nrows, ncols]));
                        }
                        let real = Self::matrix_all_real(m) && Self::vector_all_real(v);
                        let mut data: Vec<C64> = Vec::with_capacity(nrows * ncols);
                        for r in 0..nrows {
                            for c in 0..ncols {
                                let z = m[[r, 0]] * v[c];
                                data.push(if real { C64::new(z.re, 0.0) } else { z });
                            }
                        }
                        Ok(Value::Matrix(Array2::from_shape_vec((nrows, ncols), data)
                            .map_err(|e| e.to_string())?.into()))
                    }
                    Add | Sub | ElemMul | ElemDiv | ElemPow => {
                        if let Some(y) = Self::column_elem(m, v, op, true) {
                            return y;
                        }
                        // Implicit expansion: treat the row Vector as a 1×N row
                        // matrix and broadcast against the M×K matrix.
                        let v_row = Self::vector_to_row_matrix(v);
                        Self::elementwise_with_broadcast(m, &v_row, op).map(|m| Value::Matrix(m.into()))
                    }
                    Pow => Err(
                        "matrix power ^ requires a scalar exponent; use .^ for element-wise power"
                            .into(),
                    ),
                    Div => super::linsys::mrdivide(Value::Matrix(m.clone()), Value::Vector(v.clone())),
                    _ => Err(format!(
                        "operator {:?} not defined for matrix and vector; use .* ./ .^ for element-wise ops",
                        op
                    )),
                }
            }

            // ── Vector * Matrix (row-vector × matrix) ─────────────────────────
            (Value::Vector(v), Value::Matrix(m)) => {
                match op {
                    Mul => {
                        if v.len() != m.nrows() {
                            return Err(format!(
                                "vector-matrix multiply: row vector [1×{}] * matrix [{}×{}]: inner dimension mismatch\n  hint: use .* for element-wise multiply",
                                v.len(), m.nrows(), m.ncols()
                            ));
                        }
                        // Row vector (1×n) * matrix (n×k) → row vector (1×k)
                        let k = m.ncols();
                        let row = v.view().insert_axis(ndarray::Axis(0));
                        let product = rustlab_core::matmul::matmul(&row, &m.view())
                            .map_err(|_| rustlab_core::variable_too_large("*", &[1, k]))?;
                        let result: CVector = product.index_axis_move(ndarray::Axis(0), 0);
                        // Collapse 1×1 result to scalar (e.g. v * v' gives scalar)
                        if k == 1 {
                            let c = result[0];
                            Ok(Self::from_c64(c))
                        } else {
                            Ok(Value::Vector(result.into()))
                        }
                    }
                    Add | Sub | ElemMul | ElemDiv | ElemPow => {
                        if let Some(y) = Self::column_elem(m, v, op, false) {
                            return y;
                        }
                        // Implicit expansion: row Vector promoted to 1×N matrix
                        // on the lhs, then broadcast against M×K rhs.
                        let v_row = Self::vector_to_row_matrix(v);
                        Self::elementwise_with_broadcast(&v_row, m, op).map(|m| Value::Matrix(m.into()))
                    }
                    Pow => Err(
                        "matrix power ^ requires a scalar base or exponent; use .^ for element-wise power"
                            .into(),
                    ),
                    Div => super::linsys::mrdivide(Value::Vector(v.clone()), Value::Matrix(m.clone())),
                    _ => Err(format!(
                        "operator {:?} not defined for vector and matrix; use .* ./ .^ for element-wise ops",
                        op
                    )),
                }
            }

            // ── Scalar/Complex broadcast onto Matrix ──────────────────────────
            (Value::Scalar(_), Value::Matrix(_)) | (Value::Complex(_), Value::Matrix(_)) => {
                if op == Div {
                    return super::linsys::mrdivide(lhs, rhs);
                }
                let scalar = Self::promote_to_complex(lhs)?;
                let mat = match rhs {
                    Value::Matrix(m) => m,
                    _ => unreachable!(),
                };
                if op == Pow {
                    let m = super::mpower::scalar_matrix_power(scalar, &mat)?;
                    return Ok(Value::Matrix(m.into()));
                }
                let rows = mat.nrows();
                let cols = mat.ncols();
                let data: Vec<C64> = mat
                    .iter()
                    .map(|&x| match op {
                        Add => scalar + x,
                        Sub => scalar - x,
                        Mul | ElemMul => scalar * x,
                        Div | ElemDiv => Self::div_c64(scalar, x),
                        ElemPow => Self::pow_c64(scalar, x),
                        _ => unreachable!(),
                    })
                    .collect();
                let result = Array2::from_shape_vec((rows, cols), data).map_err(|e| e.to_string())?;
                let result = if Self::scalar_rule_applies(op, scalar) && Self::matrix_all_real(&mat) {
                    Self::matrix_zero_imag(result)
                } else {
                    result
                };
                Ok(Value::Matrix(result.into()))
            }

            // ── Matrix broadcast with Scalar/Complex ──────────────────────────
            (Value::Matrix(_), Value::Scalar(_)) | (Value::Matrix(_), Value::Complex(_)) => {
                let mat = match lhs {
                    Value::Matrix(m) => m,
                    _ => unreachable!(),
                };
                let scalar = Self::promote_to_complex(rhs)?;
                if op == Pow {
                    let m = super::mpower::matrix_power(&mat, scalar)?;
                    return Ok(Value::Matrix(m.into()));
                }
                let rows = mat.nrows();
                let cols = mat.ncols();
                let data: Vec<C64> = mat
                    .iter()
                    .map(|&x| match op {
                        Add => x + scalar,
                        Sub => x - scalar,
                        Mul | ElemMul => x * scalar,
                        Div | ElemDiv => Self::div_c64(x, scalar),
                        ElemPow => Self::pow_c64(x, scalar),
                        _ => unreachable!(),
                    })
                    .collect();
                let result = Array2::from_shape_vec((rows, cols), data).map_err(|e| e.to_string())?;
                let result = if Self::scalar_rule_applies(op, scalar) && Self::matrix_all_real(&mat) {
                    Self::matrix_zero_imag(result)
                } else {
                    result
                };
                Ok(Value::Matrix(result.into()))
            }

            // ── Tensor3 element-wise arithmetic ───────────────────────────────

            // Scalar/Complex broadcast with Tensor3 (either operand order).
            // Both orders share one map; non-commutative ops pick operands
            // by which side the scalar sat on.
            (Value::Scalar(_) | Value::Complex(_), Value::Tensor3(_))
            | (Value::Tensor3(_), Value::Scalar(_) | Value::Complex(_)) => {
                let scalar_on_left = !matches!(lhs, Value::Tensor3(_));
                let (scalar, t) = if scalar_on_left {
                    let t = match rhs {
                        Value::Tensor3(t) => t,
                        _ => unreachable!(),
                    };
                    (Self::promote_to_complex(lhs)?, t)
                } else {
                    let t = match lhs {
                        Value::Tensor3(t) => t,
                        _ => unreachable!(),
                    };
                    (Self::promote_to_complex(rhs)?, t)
                };
                match op {
                    Mul | ElemMul | Div | ElemDiv | Add | Sub | Pow | ElemPow => {
                        let mapped = t.mapv(|x| {
                            let (a, b) = if scalar_on_left { (scalar, x) } else { (x, scalar) };
                            match op {
                                Add => a + b,
                                Sub => a - b,
                                Mul | ElemMul => a * b,
                                Div | ElemDiv => Self::div_c64(a, b),
                                Pow | ElemPow => Self::pow_c64(a, b),
                                _ => unreachable!(),
                            }
                        });
                        Ok(Value::Tensor3(mapped.into()))
                    }
                    _ => Err(if scalar_on_left {
                        format!("operator {:?} not defined between scalar and tensor3", op)
                    } else {
                        format!("operator {:?} not defined between tensor3 and scalar", op)
                    }),
                }
            }

            // Tensor3 op Tensor3: element-wise for +, -, .*, ./, .^; error for * / ^
            (Value::Tensor3(a), Value::Tensor3(b)) => {
                if a.shape() != b.shape() {
                    return Err(format!(
                        "tensor3 shape mismatch: {:?} vs {:?}",
                        a.shape(),
                        b.shape()
                    ));
                }
                match op {
                    Add => Ok(Value::Tensor3((&**a + &**b).into())),
                    Sub => Ok(Value::Tensor3((&**a - &**b).into())),
                    ElemMul => Ok(Value::Tensor3((&**a * &**b).into())),
                    ElemDiv => Ok(Value::Tensor3(
                        ndarray::Zip::from(&**a).and(&**b).map_collect(|&x, &y| Self::div_c64(x, y)).into(),
                    )),
                    ElemPow => {
                        let data = a
                            .iter()
                            .zip(b.iter())
                            .map(|(&x, &y)| Self::pow_c64(x, y))
                            .collect::<Vec<_>>();
                        Ok(Value::Tensor3(
                            ndarray::Array3::from_shape_vec(
                                (a.shape()[0], a.shape()[1], a.shape()[2]),
                                data,
                            )
                            .map_err(|e| e.to_string())?.into(),
                        ))
                    }
                    Mul => Err(
                        "operator * not defined between two tensor3 values; use .* for element-wise (matmul on rank-3 requires a future pagemtimes)"
                            .to_string(),
                    ),
                    Div => Err(
                        "operator / not defined between two tensor3 values; use ./ for element-wise"
                            .to_string(),
                    ),
                    Pow => Err(
                        "operator ^ not defined between two tensor3 values; use .^ for element-wise"
                            .to_string(),
                    ),
                    _ => Err(format!(
                        "operator {:?} not defined between two tensor3 values",
                        op
                    )),
                }
            }

            // Matrix ± Tensor3 / Vector ± Tensor3: broadcast NOT supported — clear error
            (Value::Matrix(_), Value::Tensor3(_)) | (Value::Tensor3(_), Value::Matrix(_)) => {
                Err(format!(
                    "operator {:?} not defined between matrix and tensor3 (broadcasting is not supported; use explicit iteration or cat/repmat)",
                    op
                ))
            }
            (Value::Vector(_), Value::Tensor3(_)) | (Value::Tensor3(_), Value::Vector(_)) => {
                Err(format!(
                    "operator {:?} not defined between vector and tensor3",
                    op
                ))
            }

            // ── TransferFn arithmetic ─────────────────────────────────────────
            (Value::TransferFn { num: n1, den: d1 }, Value::TransferFn { num: n2, den: d2 }) => {
                match op {
                    Add => Ok(Value::TransferFn {
                        num: poly_add(&poly_mul(n1, d2), &poly_mul(n2, d1)),
                        den: poly_mul(d1, d2),
                    }),
                    Sub => Ok(Value::TransferFn {
                        num: poly_sub(&poly_mul(n1, d2), &poly_mul(n2, d1)),
                        den: poly_mul(d1, d2),
                    }),
                    Mul | ElemMul => Ok(Value::TransferFn {
                        num: poly_mul(n1, n2),
                        den: poly_mul(d1, d2),
                    }),
                    Div | ElemDiv => Ok(Value::TransferFn {
                        num: poly_mul(n1, d2),
                        den: poly_mul(d1, n2),
                    }),
                    _ => Err(format!(
                        "operator {:?} not defined between two tf values",
                        op
                    )),
                }
            }

            (Value::TransferFn { num, den }, Value::Scalar(s)) => {
                let s = *s;
                match op {
                    Mul | ElemMul => Ok(Value::TransferFn {
                        num: poly_scale(num, s),
                        den: den.clone(),
                    }),
                    Div | ElemDiv => Ok(Value::TransferFn {
                        num: poly_scale(num, 1.0 / s),
                        den: den.clone(),
                    }),
                    Add => Ok(Value::TransferFn {
                        num: poly_add(num, &poly_scale(den, s)),
                        den: den.clone(),
                    }),
                    Sub => Ok(Value::TransferFn {
                        num: poly_sub(num, &poly_scale(den, s)),
                        den: den.clone(),
                    }),
                    Pow | ElemPow => {
                        if s.fract() != 0.0 || s < 0.0 {
                            return Err(format!(
                                "tf ^ n requires a non-negative integer exponent, got {}",
                                s
                            ));
                        }
                        let n = s as usize;
                        if n == 0 {
                            return Ok(Value::TransferFn {
                                num: vec![1.0],
                                den: vec![1.0],
                            });
                        }
                        let mut rn = num.clone();
                        let mut rd = den.clone();
                        for _ in 1..n {
                            rn = poly_mul(&rn, num);
                            rd = poly_mul(&rd, den);
                        }
                        Ok(Value::TransferFn { num: rn, den: rd })
                    }
                    _ => Err(format!("operator {:?} not defined for tf and scalar", op)),
                }
            }

            (Value::Scalar(s), Value::TransferFn { num, den }) => {
                let s = *s;
                match op {
                    Mul | ElemMul => Ok(Value::TransferFn {
                        num: poly_scale(num, s),
                        den: den.clone(),
                    }),
                    Div | ElemDiv => Ok(Value::TransferFn {
                        // s / (num/den) = (s * den) / num
                        num: poly_scale(den, s),
                        den: num.clone(),
                    }),
                    Add => Ok(Value::TransferFn {
                        num: poly_add(&poly_scale(den, s), num),
                        den: den.clone(),
                    }),
                    Sub => Ok(Value::TransferFn {
                        num: poly_sub(&poly_scale(den, s), num),
                        den: den.clone(),
                    }),
                    _ => Err(format!("operator {:?} not defined for scalar and tf", op)),
                }
            }

            // ── Native sparse arithmetic ─────────────────────────────────────

            // SparseMatrix + SparseMatrix, SparseMatrix - SparseMatrix
            (Value::SparseMatrix(a), Value::SparseMatrix(b)) => {
                match op {
                    Add => Ok(Value::SparseMatrix(a.add(&b).map_err(|e| e)?)),
                    Sub => Ok(Value::SparseMatrix(a.sub(&b).map_err(|e| e)?)),
                    Mul => Ok(Value::SparseMatrix(a.matmul(b)?)),
                    _ => {
                        // Fall back to dense for other ops between two sparse matrices
                        Self::binop(op, Self::sparse_matrix_dense(a)?, Self::sparse_matrix_dense(b)?)
                    }
                }
            }

            // SparseMatrix * Scalar / Scalar * SparseMatrix
            (Value::SparseMatrix(sm), Value::Scalar(s)) => match op {
                Mul | ElemMul => Ok(Value::SparseMatrix(sm.scale(Complex::new(*s, 0.0)))),
                Add => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
                Sub => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
                Div | ElemDiv => Ok(Value::SparseMatrix(sm.scale(Complex::new(1.0 / s, 0.0)))),
                _ => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
            },
            (Value::Scalar(s), Value::SparseMatrix(sm)) => match op {
                Mul | ElemMul => Ok(Value::SparseMatrix(sm.scale(Complex::new(*s, 0.0)))),
                _ => Self::binop(op, lhs, Self::sparse_matrix_dense(sm)?),
            },
            (Value::SparseMatrix(sm), Value::Complex(c)) => match op {
                Mul | ElemMul => Ok(Value::SparseMatrix(sm.scale(*c))),
                Div | ElemDiv => Ok(Value::SparseMatrix(sm.scale(Complex::new(1.0, 0.0) / c))),
                _ => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
            },
            (Value::Complex(c), Value::SparseMatrix(sm)) => match op {
                Mul | ElemMul => Ok(Value::SparseMatrix(sm.scale(*c))),
                _ => Self::binop(op, lhs, Self::sparse_matrix_dense(sm)?),
            },

            // SparseMatrix * Matrix (SpMM)
            (Value::SparseMatrix(sm), Value::Matrix(ref b)) => match op {
                Mul => Ok(Value::Matrix(sm.spmm(b).map_err(|e| e)?.into())),
                _ => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
            },

            // Matrix * SparseMatrix → dense fallback
            (Value::Matrix(_), Value::SparseMatrix(sm)) => {
                Self::binop(op, lhs, Self::sparse_matrix_dense(sm)?)
            }

            // SparseVector + SparseVector, SparseVector - SparseVector
            (Value::SparseVector(a), Value::SparseVector(b)) => match op {
                Add => Ok(Value::SparseVector(a.add(&b).map_err(|e| e)?)),
                Sub => Ok(Value::SparseVector(a.sub(&b).map_err(|e| e)?)),
                _ => Self::binop(op, Self::sparse_vector_dense(a)?, Self::sparse_vector_dense(b)?),
            },

            // SparseVector * Scalar / Scalar * SparseVector
            (Value::SparseVector(sv), Value::Scalar(s)) => match op {
                Mul | ElemMul => Ok(Value::SparseVector(sv.scale(Complex::new(*s, 0.0)))),
                Div | ElemDiv => Ok(Value::SparseVector(sv.scale(Complex::new(1.0 / s, 0.0)))),
                _ => Self::binop(op, Self::sparse_vector_dense(sv)?, rhs),
            },
            (Value::Scalar(s), Value::SparseVector(sv)) => match op {
                Mul | ElemMul => Ok(Value::SparseVector(sv.scale(Complex::new(*s, 0.0)))),
                _ => Self::binop(op, lhs, Self::sparse_vector_dense(sv)?),
            },

            // Remaining sparse fallback: promote to dense
            (Value::SparseVector(sv), _) => Self::binop(op, Self::sparse_vector_dense(sv)?, rhs),
            (_, Value::SparseVector(sv)) => Self::binop(op, lhs, Self::sparse_vector_dense(sv)?),
            (Value::SparseMatrix(sm), _) => Self::binop(op, Self::sparse_matrix_dense(sm)?, rhs),
            (_, Value::SparseMatrix(sm)) => Self::binop(op, lhs, Self::sparse_matrix_dense(sm)?),

            (a, b) => Err(format!(
                "unsupported operand types for {:?}: {} and {}",
                op,
                a.type_name(),
                b.type_name()
            )),
        }
    }

    /// `[true, false]` and `[true, false; false, true]` stay logical.
    /// Anything that is not a `bool` or a logical array returns `None` so
    /// the numeric path can promote a mix (`[true, 1]`).
    fn concat_all_logical(rows: &[Vec<Value>]) -> Result<Option<Value>, String> {
        if rows
            .iter()
            .flatten()
            .any(|v| !matches!(v, Value::Bool(_) | Value::Logical(_)))
        {
            return Ok(None);
        }
        if rows.iter().all(|r| r.is_empty()) {
            return Ok(None);
        }
        let mut built: Vec<Vec<bool>> = Vec::new();
        for row in rows {
            if row.is_empty() {
                continue;
            }
            let mut height = 1usize;
            for v in row {
                if let Value::Logical(a) = v {
                    if a.rows() > 1 {
                        if height == 1 {
                            height = a.rows();
                        } else if height != a.rows() {
                            return Err(format!(
                                "matrix concat: vertical dimension mismatch ({} vs {} rows)",
                                height,
                                a.rows()
                            ));
                        }
                    }
                }
            }
            let mut actual = vec![Vec::new(); height];
            for v in row {
                match v {
                    Value::Bool(b) => {
                        for r in 0..height {
                            actual[r].push(*b);
                        }
                    }
                    Value::Logical(a) if a.rows() == height => {
                        for r in 0..height {
                            for c in 0..a.cols() {
                                actual[r].push(a.get(r, c).unwrap_or(false));
                            }
                        }
                    }
                    Value::Logical(a) if a.rows() == 1 && a.cols() == 1 => {
                        let bit = a.get(0, 0).unwrap_or(false);
                        for r in 0..height {
                            actual[r].push(bit);
                        }
                    }
                    Value::Logical(a) => {
                        return Err(format!(
                            "matrix concat: cannot mix a {}x{} logical with blocks of height {height}",
                            a.rows(),
                            a.cols()
                        ));
                    }
                    _ => unreachable!("filtered to bool and logical"),
                }
            }
            built.extend(actual);
        }
        if built.is_empty() {
            return Ok(None);
        }
        let ncols = built[0].len();
        for (i, row) in built.iter().enumerate() {
            if row.len() != ncols {
                return Err(format!(
                    "matrix concat: row {} has {} columns, expected {ncols}",
                    i + 1,
                    row.len()
                ));
            }
        }
        let nrows = built.len();
        let flags: Vec<bool> = built.into_iter().flatten().collect();
        LogicalArray::from_flags(flags, nrows, ncols)
            .map(|a| Some(Value::Logical(a)))
            .map_err(|e| e.to_string())
    }

    /// Build a Value from evaluated matrix literal rows.
    ///
    /// Each element in a row may be Scalar, Complex, Vector, or Matrix.
    /// Matrices in a row are concatenated horizontally; rows separated by `;`
    /// are concatenated vertically. Rows separated by `;`, elements by space or `,`.
    pub fn from_matrix_rows(rows: Vec<Vec<Value>>) -> Result<Value, String> {
        if rows.is_empty() {
            return Ok(Value::Vector(Array1::zeros(0).into()));
        }
        if let Some(v) = Self::concat_all_logical(&rows)? {
            return Ok(v);
        }
        // A logical mixed with numbers promotes to 0/1, matching MATLAB
        // `[true, 1]`.
        let rows: Vec<Vec<Value>> = rows
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|v| match v {
                        Value::Bool(b) => Value::Scalar(if b { 1.0 } else { 0.0 }),
                        Value::Logical(a) => Self::logical_as_double_row_vector(&a),
                        other => other,
                    })
                    .collect()
            })
            .collect();
        // Integer elements widen to double: a matrix/vector literal built from
        // integers is a double array (consistent with the widening rule; use an
        // explicit cast like `int8([...])` to build a typed integer array).
        let rows: Vec<Vec<Value>> = rows
            .into_iter()
            .map(|row| row.into_iter().map(Self::widen_int).collect())
            .collect();

        let mut nonempty = rows.iter().filter(|r| !r.is_empty());
        if let (Some(row), None) = (nonempty.next(), nonempty.next()) {
            if let Some(v) = Self::concat_one_row(row) {
                return Ok(v);
            }
        }

        let mut all_rows: Vec<Vec<C64>> = Vec::new();
        // Real scalars and real-stored blocks only: the matrix is real too.
        let all_real = rows.iter().flatten().all(|v| match v {
            Value::Scalar(_) => true,
            Value::Vector(v) => Shared::is_real(v),
            Value::Matrix(m) => Shared::is_real(m),
            _ => false,
        });

        for row in &rows {
            if row.is_empty() {
                continue;
            }

            // Determine how many actual matrix rows this "visual row" contributes.
            let mut height = 1usize;
            for val in row {
                if let Value::Matrix(m) = val {
                    if height == 1 {
                        height = m.nrows();
                    } else if height != m.nrows() {
                        return Err(format!(
                            "matrix concat: vertical dimension mismatch ({} vs {} rows)",
                            height,
                            m.nrows()
                        ));
                    }
                }
            }

            let mut actual_rows: Vec<Vec<C64>> = vec![Vec::new(); height];
            for val in row {
                match val {
                    Value::Scalar(n) => {
                        for r in 0..height {
                            actual_rows[r].push(Complex::new(*n, 0.0));
                        }
                    }
                    Value::Complex(c) => {
                        for r in 0..height {
                            actual_rows[r].push(*c);
                        }
                    }
                    Value::Vector(v) => {
                        if height != 1 {
                            return Err(format!(
                                "matrix concat: cannot mix a vector with matrix blocks of height {}",
                                height
                            ));
                        }
                        actual_rows[0].extend(v.iter().copied());
                    }
                    Value::Matrix(m) => {
                        for r in 0..height {
                            actual_rows[r].extend(m.row(r).iter().copied());
                        }
                    }
                    other => {
                        return Err(format!(
                            "matrix elements must be scalar, complex, vector, or matrix; got {}",
                            other.type_name()
                        ))
                    }
                }
            }
            all_rows.extend(actual_rows);
        }

        if all_rows.is_empty() {
            return Ok(Value::Vector(Array1::zeros(0).into()));
        }

        if all_rows.len() == 1 {
            Ok(Value::Vector(
                Array1::from_vec(all_rows.into_iter().next().unwrap()).into(),
            ))
        } else {
            let ncols = all_rows[0].len();
            for (i, row) in all_rows.iter().enumerate() {
                if row.len() != ncols {
                    return Err(format!(
                        "matrix concat: row {} has {} columns, expected {}",
                        i + 1,
                        row.len(),
                        ncols
                    ));
                }
            }
            let nrows = all_rows.len();
            if all_real {
                let flat: Vec<f64> = all_rows.into_iter().flatten().map(|z| z.re).collect();
                let mat =
                    Array2::from_shape_vec((nrows, ncols), flat).map_err(|e| e.to_string())?;
                return Ok(Value::real_matrix(mat));
            }
            let flat: Vec<C64> = all_rows.into_iter().flatten().collect();
            let mat = Array2::from_shape_vec((nrows, ncols), flat).map_err(|e| e.to_string())?;
            Ok(Value::Matrix(mat.into()))
        }
    }

    /// `[a, b, …]` with one row of scalars, vectors and 1×N matrices: the
    /// output is sized once and the pieces copied in (in parallel when
    /// long), instead of growing it piece by piece. A lone vector is
    /// shared, not copied. `None` for anything else (a taller block, a
    /// non-numeric element, a non-contiguous array), which the general
    /// path handles or reports.
    fn concat_one_row(row: &[Value]) -> Option<Value> {
        if let [Value::Vector(_)] = row {
            return Some(row[0].clone());
        }
        if let Some(v) = Self::concat_one_row_real(row) {
            return Some(v);
        }
        enum Piece<'a> {
            One(C64),
            Run(&'a [C64]),
        }
        let mut pieces = Vec::with_capacity(row.len());
        let mut starts = Vec::with_capacity(row.len());
        let mut total = 0usize;
        for val in row {
            let p = match val {
                Value::Scalar(x) => Piece::One(Complex::new(*x, 0.0)),
                Value::Complex(c) => Piece::One(*c),
                Value::Vector(v) => Piece::Run(v.as_slice()?),
                Value::Matrix(m) if m.nrows() == 1 => Piece::Run(m.as_slice()?),
                _ => return None,
            };
            starts.push(total);
            total += match p {
                Piece::One(_) => 1,
                Piece::Run(s) => s.len(),
            };
            pieces.push(p);
        }
        let out = super::elementwise::par_fill(total, &|o, dst| {
            // The piece holding output position o, then onward. Pieces
            // cover `0..total` without gaps, so this walks the chunk in
            // order. A short source leaves the chunk unfilled and the
            // driver refuses to publish it.
            let mut k = starts.partition_point(|&s| s <= o) - 1;
            let mut at = o;
            let end = o + dst.len();
            while at < end {
                let (s, next) = (starts[k], starts.get(k + 1).copied().unwrap_or(total));
                let stop = next.min(end);
                match pieces[k] {
                    Piece::One(c) => {
                        if stop > at && !dst.push(c) {
                            break;
                        }
                    }
                    Piece::Run(src) => {
                        let n = stop - at;
                        let from = at - s;
                        match src.get(from..from + n) {
                            Some(seg) if dst.extend_from_slice(seg) => {}
                            _ => break,
                        }
                    }
                }
                at = stop;
                k += 1;
            }
        });
        Some(Value::Vector(Array1::from_vec(out).into()))
    }

    /// [`concat_one_row`](Self::concat_one_row) when every piece is a real
    /// scalar or a real-stored vector / 1 × n matrix: a real vector.
    ///
    /// An empty vector or 1 × 0 matrix adds nothing whatever its storage
    /// (`[v, tail]` with `tail = []`, a complex-stored empty literal).
    fn concat_one_row_real(row: &[Value]) -> Option<Value> {
        let mut total = 0usize;
        for val in row {
            total += match val {
                Value::Scalar(_) => 1,
                Value::Vector(v) if Shared::len(v) == 0 => 0,
                Value::Matrix(m) if Shared::shape(m) == [1, 0] => 0,
                Value::Vector(v) => Shared::real_slice(v)?.len(),
                Value::Matrix(m) if Shared::shape(m)[0] == 1 => Shared::real_slice(m)?.len(),
                _ => return None,
            };
        }
        enum Piece<'a> {
            One(f64),
            Run(&'a [f64]),
        }
        let pieces: Vec<Piece> = row
            .iter()
            .filter_map(|val| match val {
                Value::Scalar(x) => Some(Piece::One(*x)),
                Value::Vector(v) if Shared::len(v) == 0 => None,
                Value::Matrix(m) if Shared::len(m) == 0 => None,
                Value::Vector(v) => Some(Piece::Run(Shared::real_slice(v).expect("checked"))),
                Value::Matrix(m) => Some(Piece::Run(Shared::real_slice(m).expect("checked"))),
                _ => unreachable!("checked above"),
            })
            .collect();
        let mut starts = Vec::with_capacity(pieces.len());
        let mut at = 0usize;
        for p in &pieces {
            starts.push(at);
            at += match p {
                Piece::One(_) => 1,
                Piece::Run(r) => r.len(),
            };
        }
        // Output positions `o..o + dst.len()`: the pieces that cover them,
        // in order, written once each into spare capacity (no zero-fill of
        // a buffer that is overwritten anyway). Returns the slots written.
        // Long outputs fill even chunks in parallel (a copy, so the split
        // never changes a value).
        let fill = |o: usize, dst: &mut [std::mem::MaybeUninit<f64>]| -> usize {
            let mut k = starts.partition_point(|&s| s <= o) - 1;
            let mut pos = o;
            let end = o + dst.len();
            let mut written = 0;
            while pos < end {
                let next = starts.get(k + 1).copied().unwrap_or(total).min(end);
                let out = &mut dst[pos - o..next - o];
                let src: &[f64] = match &pieces[k] {
                    Piece::One(x) => std::slice::from_ref(x),
                    Piece::Run(r) => &r[pos - starts[k]..next - starts[k]],
                };
                for (d, &x) in out.iter_mut().zip(src) {
                    d.write(x);
                }
                written += out.len().min(src.len());
                pos = next;
                k += 1;
            }
            written
        };
        let mut out: Vec<f64> = Vec::with_capacity(total);
        let dst = &mut out.spare_capacity_mut()[..total];
        let check =
            |n: usize, want: usize| assert_eq!(n, want, "concatenation filled {n} of {want} slots");
        if total >= super::elementwise::PAR_MIN_LEN {
            use rayon::prelude::*;
            let chunk = super::elementwise::PAR_CHUNK;
            dst.par_chunks_mut(chunk).enumerate().for_each(|(i, d)| {
                let want = d.len();
                check(fill(i * chunk, d), want);
            });
        } else if total > 0 {
            check(fill(0, dst), total);
        }
        // SAFETY: the chunks partition `0..total`, and each one asserted
        // that every slot was written (a zip of equal lengths per piece)
        // before this point. `f64` is `Copy`, so a panic drops a len-0 Vec.
        unsafe { out.set_len(total) };
        Some(Value::real_vector(Array1::from_vec(out)))
    }

    /// Convert to CVector (for passing to DSP functions).
    /// Accepts 1D vectors, scalars, and n×1 or 1×n matrices (column/row vectors).
    pub fn to_cvector(&self) -> Result<CVector, String> {
        match self {
            Value::Vector(v) => Ok((**v).clone()),
            Value::Scalar(n) => Ok(Array1::from_vec(vec![Complex::new(*n, 0.0)])),
            Value::Int { data, .. } => Ok(Array1::from_vec(vec![Complex::new(*data as f64, 0.0)])),
            Value::IntArray {
                data, rows, cols, ..
            } if *rows == 1 || *cols == 1 => Ok(Array1::from_iter(
                data.iter().map(|&v| Complex::new(v as f64, 0.0)),
            )),
            Value::Complex(c) => Ok(Array1::from_vec(vec![*c])),
            Value::Matrix(m) if m.ncols() == 1 => Ok(m.column(0).to_owned()),
            Value::Matrix(m) if m.nrows() == 1 => Ok(m.row(0).to_owned()),
            Value::SparseVector(sv) => sv
                .to_dense()
                .map_err(|_| rustlab_core::variable_too_large("to_dense", &[sv.len])),
            other => Err(format!("expected vector, got {}", other.type_name())),
        }
    }

    /// Convert to real f64.
    ///
    /// A 1×1 matrix is a scalar, the same way MATLAB's `isscalar` treats it.
    /// A wider matrix is still an error. A nonzero imaginary part is too.
    pub fn to_scalar(&self) -> Result<f64, String> {
        match self.as_scalar_number() {
            Some(c) if c.im.abs() < 1e-10 => Ok(c.re),
            Some(_) => Err(match self {
                Value::Matrix(_) => "expected scalar, got complex".into(),
                other => format!("expected scalar, got {}", other.type_name()),
            }),
            None => Err(format!("expected scalar, got {}", self.type_name())),
        }
    }

    /// A size or a count: finite, ≥ 0, integral, and strictly below `2^64`.
    ///
    /// Compare with `2^64` in `f64`. `usize::MAX as f64` is also `2^64`, so
    /// `n > usize::MAX as f64` would accept `n == 2^64`, and `as usize`
    /// would saturate to `usize::MAX`.
    pub fn count_from_f64(n: f64) -> Result<usize, String> {
        if !n.is_finite() || n < 0.0 || n.fract() != 0.0 || n >= rustlab_core::F64_TWO_POW_64 {
            return Err(format!("expected non-negative integer, got {n}"));
        }
        Ok(n as usize)
    }

    /// Convert to usize. Same rules as [`Self::count_from_f64`].
    pub fn to_usize(&self) -> Result<usize, String> {
        Self::count_from_f64(self.to_scalar()?)
    }

    /// Convert to String.
    pub fn to_str(&self) -> Result<String, String> {
        match self {
            Value::Str(s) => Ok(s.clone()),
            other => Err(format!("expected string, got {}", other.type_name())),
        }
    }

    /// Convert to Vec<String>.
    pub fn to_string_array(&self) -> Result<Vec<String>, String> {
        match self {
            Value::StringArray(v) => Ok(v.clone()),
            other => Err(format!("expected string_array, got {}", other.type_name())),
        }
    }

    /// Build a StringArray from evaluated cell elements (all must be strings).
    pub fn from_cell_elements(vals: Vec<Value>) -> Result<Value, String> {
        let mut strings = Vec::with_capacity(vals.len());
        for v in vals {
            match v {
                Value::Str(s) => strings.push(s),
                other => {
                    return Err(format!(
                        "cell array elements must be strings, got {}",
                        other.type_name()
                    ))
                }
            }
        }
        Ok(Value::StringArray(strings))
    }
}

/// One matrix entry without widening real storage. Display used to
/// call `nrows()`, which builds a complex copy of every element just
/// to print eight of them.
fn matrix_cell(m: &Shared<CMatrix>, r: usize, c: usize) -> (f64, f64) {
    if let Some(a) = Shared::as_real(m) {
        (a[[r, c]], 0.0)
    } else {
        let z = &m[[r, c]];
        (z.re, z.im)
    }
}

/// The value shown for `x`: an exact `-0.0` displays as `0`, as in MATLAB's
/// value display. Only display paths call this; the stored value keeps its
/// sign (`1 / -0` is `-Inf`), and printf-style formats print C's `-0`.
pub fn display_zero(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}

fn write_cell(f: &mut fmt::Formatter<'_>, re: f64, im: f64) -> fmt::Result {
    let (re, im) = (display_zero(re), display_zero(im));
    if im.abs() < 1e-12 {
        write!(f, "{re:.6}")
    } else if im >= 0.0 {
        write!(f, "{re:.6}+{im:.6}j")
    } else {
        write!(f, "{re:.6}{im:.6}j")
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MAX_ELEMS: usize = 8;

        match self {
            Value::Scalar(n) => write!(f, "{}", display_zero(*n)),
            // Class-annotated so an integer is distinguishable from a double
            // in REPL/`disp` output (both would otherwise print bare digits).
            Value::Int { data, class, .. } => write!(f, "{}  ({})", data, class.name()),
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                ..
            } => {
                if *rows == 1 || *cols == 1 {
                    write!(f, "[1×{}] ({})", data.len(), class.name())?;
                    for v in data.iter().take(MAX_ELEMS) {
                        write!(f, "  {}", v)?;
                    }
                    if data.len() > MAX_ELEMS {
                        write!(f, "  ... ({} total)", data.len())?;
                    }
                    Ok(())
                } else {
                    write!(f, "IntArray({}×{}) ({})", rows, cols, class.name())?;
                    for r in 0..(*rows).min(MAX_ELEMS) {
                        write!(f, "\n  [")?;
                        for c in 0..(*cols).min(MAX_ELEMS) {
                            if c > 0 {
                                write!(f, ", ")?;
                            }
                            write!(f, "{}", data[r * cols + c])?;
                        }
                        if *cols > MAX_ELEMS {
                            write!(f, ", ...")?;
                        }
                        write!(f, "]")?;
                    }
                    Ok(())
                }
            }
            Value::Complex(c) => {
                let (re, im) = (display_zero(c.re), display_zero(c.im));
                if im >= 0.0 {
                    write!(f, "{}+{}j", re, im)
                } else {
                    write!(f, "{}{}j", re, im)
                }
            }
            Value::Vector(v) => {
                let n = Shared::len(v);
                write!(f, "[1×{}]", n)?;
                if n == 0 {
                    return Ok(());
                }
                write!(f, "  ")?;
                let show = n.min(MAX_ELEMS);
                if let Some(real) = Shared::real_slice(v) {
                    for (i, &x) in real.iter().take(show).enumerate() {
                        if i > 0 {
                            write!(f, "  ")?;
                        }
                        write_cell(f, x, 0.0)?;
                    }
                } else {
                    for (i, c) in v.iter().take(show).enumerate() {
                        if i > 0 {
                            write!(f, "  ")?;
                        }
                        write_cell(f, c.re, c.im)?;
                    }
                }
                if n > MAX_ELEMS {
                    write!(f, "  ... ({} total)", n)?;
                }
                Ok(())
            }
            Value::Matrix(m) => {
                let shape = Shared::shape(m);
                let (nrows, ncols) = (shape[0], shape[1]);
                write!(f, "Matrix({}x{})", nrows, ncols)?;
                let show_rows = nrows.min(MAX_ELEMS);
                for r in 0..show_rows {
                    write!(f, "\n  [")?;
                    let show_cols = ncols.min(MAX_ELEMS);
                    for c_idx in 0..show_cols {
                        if c_idx > 0 {
                            write!(f, ", ")?;
                        }
                        let (re, im) = matrix_cell(m, r, c_idx);
                        write_cell(f, re, im)?;
                    }
                    if ncols > MAX_ELEMS {
                        write!(f, ", ...")?;
                    }
                    write!(f, "]")?;
                }
                if nrows > MAX_ELEMS {
                    write!(f, "\n  ... ({} rows total)", nrows)?;
                }
                Ok(())
            }
            Value::Tensor3(t) => {
                let (m, n, p) = (t.shape()[0], t.shape()[1], t.shape()[2]);
                write!(f, "tensor3 [{}×{}×{}]", m, n, p)?;
                if m == 0 || n == 0 || p == 0 {
                    return Ok(());
                }
                // Show up to 2 pages (first and last) with matrix-style formatting.
                let show_pages: Vec<usize> = if p <= 2 {
                    (0..p).collect()
                } else {
                    vec![0, p - 1]
                };
                for (idx, &k) in show_pages.iter().enumerate() {
                    if idx > 0 && p > 2 {
                        write!(f, "\n  ... ({} pages omitted)", p - 2)?;
                    }
                    write!(f, "\n  (:, :, {}) =", k + 1)?;
                    let show_rows = m.min(MAX_ELEMS);
                    for r in 0..show_rows {
                        write!(f, "\n    [")?;
                        let show_cols = n.min(MAX_ELEMS);
                        for c_idx in 0..show_cols {
                            if c_idx > 0 {
                                write!(f, ", ")?;
                            }
                            let c = t[[r, c_idx, k]];
                            write_cell(f, c.re, c.im)?;
                        }
                        if n > MAX_ELEMS {
                            write!(f, ", ...")?;
                        }
                        write!(f, "]")?;
                    }
                    if m > MAX_ELEMS {
                        write!(f, "\n    ... ({} rows total)", m)?;
                    }
                }
                Ok(())
            }
            Value::Logical(a) => {
                let (nrows, ncols) = (a.rows(), a.cols());
                if nrows <= 1 {
                    write!(f, "[1×{ncols} logical]")?;
                    if ncols == 0 {
                        return Ok(());
                    }
                    write!(f, "  ")?;
                    let show = ncols.min(MAX_ELEMS);
                    for c in 0..show {
                        if c > 0 {
                            write!(f, "  ")?;
                        }
                        let bit = a.get(0, c).unwrap_or(false);
                        write!(f, "{}", u8::from(bit))?;
                    }
                    if ncols > MAX_ELEMS {
                        write!(f, "  ... ({ncols} total)")?;
                    }
                    return Ok(());
                }
                write!(f, "logical({nrows}x{ncols})")?;
                let show_rows = nrows.min(MAX_ELEMS);
                for r in 0..show_rows {
                    write!(f, "\n  [")?;
                    let show_cols = ncols.min(MAX_ELEMS);
                    for c in 0..show_cols {
                        if c > 0 {
                            write!(f, ", ")?;
                        }
                        write!(f, "{}", u8::from(a.get(r, c).unwrap_or(false)))?;
                    }
                    if ncols > MAX_ELEMS {
                        write!(f, ", ...")?;
                    }
                    write!(f, "]")?;
                }
                if nrows > MAX_ELEMS {
                    write!(f, "\n  ... ({nrows} rows total)")?;
                }
                Ok(())
            }
            Value::Bool(b) => write!(f, "{}", if *b { "true" } else { "false" }),
            Value::Str(s) => write!(f, "{}", s),
            Value::QFmt(spec) => {
                let int_bits = (spec.word - 1).saturating_sub(spec.frac);
                write!(
                    f,
                    "QFmt<{}-bit Q{}.{}, round={}, overflow={}>",
                    spec.word,
                    int_bits,
                    spec.frac,
                    spec.round.as_str(),
                    spec.overflow.as_str()
                )
            }
            Value::Tuple(vals) => {
                write!(f, "(")?;
                for (i, v) in vals.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", v)?;
                }
                write!(f, ")")
            }
            Value::Struct(fields) => {
                // Tagged structs render as a domain-specific summary when their
                // __kind__ sentinel matches. Falls back to generic struct dump
                // for plain user structs.
                if let Some(Value::Str(kind)) = fields.get("__kind__") {
                    if kind == "sparameters" {
                        return format_sparameters_summary(f, fields);
                    }
                }
                write!(f, "struct {{")?;
                let mut sorted: Vec<_> = fields.iter().collect();
                sorted.sort_by_key(|(k, _)| k.as_str());
                for (i, (key, val)) in sorted.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}: {}", key, val)?;
                }
                write!(f, "}}")
            }
            Value::All => write!(f, ":"),
            Value::None => write!(f, "None"),
            Value::Lambda { params, .. } => write!(f, "@({}) <expr>", params.join(", ")),
            Value::FuncHandle(name) => write!(f, "@{}", name),
            Value::FirState(buf) => {
                let n = buf.lock().unwrap().len();
                write!(f, "<fir_state {}>", n)
            }
            Value::DspStreamState(kind) => {
                let tag = match &*kind.lock().unwrap() {
                    DspStreamKind::Pwelch(_) => "pwelch",
                    DspStreamKind::Stft(_) => "stft",
                    DspStreamKind::Cwt(_) => "cwt",
                    DspStreamKind::Waterfall(_) => "waterfall",
                };
                write!(f, "<dsp_stream_state {tag}>")
            }
            Value::Fdtd3d(sim) => match sim.lock() {
                Ok(s) => write!(
                    f,
                    "<fdtd3d {}×{}×{}, dt={:e} s, steps={}>",
                    s.nx(),
                    s.ny(),
                    s.nz(),
                    s.dt(),
                    s.steps()
                ),
                Err(_) => write!(f, "<fdtd3d (unusable)>"),
            },
            Value::AudioIn {
                sample_rate,
                frame_size,
            } => write!(f, "<audio_in {:.0} Hz / {}>", sample_rate, frame_size),
            Value::AudioOut {
                sample_rate,
                frame_size,
            } => write!(f, "<audio_out {:.0} Hz / {}>", sample_rate, frame_size),
            Value::LiveFigure(fig) => {
                if fig.lock().unwrap().is_some() {
                    write!(f, "<live_figure>")
                } else {
                    write!(f, "<live_figure closed>")
                }
            }
            Value::StateSpace { a, b, c, d } => {
                write!(
                    f,
                    "ss<{}-state, {} input, {} output>",
                    a.nrows(),
                    b.ncols(),
                    c.nrows()
                )?;
                write!(f, "\n  A: {}x{}", a.nrows(), a.ncols())?;
                write!(f, "  B: {}x{}", b.nrows(), b.ncols())?;
                write!(f, "  C: {}x{}", c.nrows(), c.ncols())?;
                write!(f, "  D: {}x{}", d.nrows(), d.ncols())
            }
            Value::SparseVector(sv) => {
                write!(f, "sparse [1×{}, nnz={}]", sv.len, sv.nnz())?;
                let show = sv.entries.len().min(MAX_ELEMS);
                for &(i, v) in sv.entries.iter().take(show) {
                    let v = C64::new(display_zero(v.re), display_zero(v.im));
                    if v.im.abs() < 1e-12 {
                        write!(f, "  ({})->{:.6}", i + 1, v.re)?;
                    } else if v.im >= 0.0 {
                        write!(f, "  ({})->{:.6}+{:.6}j", i + 1, v.re, v.im)?;
                    } else {
                        write!(f, "  ({})->{:.6}{:.6}j", i + 1, v.re, v.im)?;
                    }
                }
                if sv.entries.len() > MAX_ELEMS {
                    write!(f, "  ... ({} total)", sv.entries.len())?;
                }
                Ok(())
            }
            Value::SparseMatrix(sm) => {
                write!(f, "sparse [{}×{}, nnz={}]", sm.rows, sm.cols, sm.nnz())?;
                let show = sm.entries.len().min(MAX_ELEMS);
                for &(r, c, v) in sm.entries.iter().take(show) {
                    let v = C64::new(display_zero(v.re), display_zero(v.im));
                    if v.im.abs() < 1e-12 {
                        write!(f, "\n  ({},{})->{:.6}", r + 1, c + 1, v.re)?;
                    } else if v.im >= 0.0 {
                        write!(f, "\n  ({},{})->{:.6}+{:.6}j", r + 1, c + 1, v.re, v.im)?;
                    } else {
                        write!(f, "\n  ({},{})->{:.6}{:.6}j", r + 1, c + 1, v.re, v.im)?;
                    }
                }
                if sm.entries.len() > MAX_ELEMS {
                    write!(f, "\n  ... ({} total)", sm.entries.len())?;
                }
                Ok(())
            }
            Value::StringArray(arr) => {
                let n = arr.len();
                write!(f, "{{1×{n}}} ")?;
                let show = n.min(MAX_ELEMS);
                for (i, s) in arr.iter().take(show).enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "\"{}\"", s)?;
                }
                if n > MAX_ELEMS {
                    write!(f, ", ... ({n} total)")?;
                }
                Ok(())
            }
            Value::TransferFn { num, den } => {
                let ns = format_poly(num);
                let ds = format_poly(den);
                // Suppress denominator if it is exactly 1
                if den.len() == 1 && (den[0] - 1.0).abs() < 1e-12 {
                    write!(f, "{}", ns)
                } else if den.len() == 1 {
                    write!(f, "{} / {}", ns, ds)
                } else {
                    // Parenthesise multi-term numerator to avoid ambiguity
                    let ns_display = if ns.contains(' ') {
                        format!("({})", ns)
                    } else {
                        ns
                    };
                    write!(f, "{} / ({})", ns_display, ds)
                }
            }
            Value::SparseFactor(sf) => write!(
                f,
                "<{} factor {}×{}, {}, nnz={}>",
                sf.kind(),
                sf.dim(),
                sf.dim(),
                sf.scalar(),
                sf.nnz()
            ),
            Value::Decomposition(d) => write!(f, "{d}"),
            Value::Table(t) => write!(f, "{t}"),
            Value::Stdin => write!(f, "stdin"),
            Value::UdpPort(h) => match h.lock() {
                Ok(state) => write!(f, "{}", super::udp::format_udp_port(&state)),
                Err(_) => write!(f, "<udpport (unusable)>"),
            },
        }
    }
}

// ── Domain-specific struct summary helpers ───────────────────────────────────

/// Render a frequency in Hz with the smallest SI prefix that keeps the
/// integer part ≤ 999 (Hz, kHz, MHz, GHz, THz).
fn format_freq_hz(hz: f64) -> String {
    let abs = hz.abs();
    let (val, unit) = if abs < 1e3 {
        (hz, "Hz")
    } else if abs < 1e6 {
        (hz / 1e3, "kHz")
    } else if abs < 1e9 {
        (hz / 1e6, "MHz")
    } else if abs < 1e12 {
        (hz / 1e9, "GHz")
    } else {
        (hz / 1e12, "THz")
    };
    if val.fract().abs() < 1e-6 {
        format!("{} {}", val as i64, unit)
    } else {
        format!("{:.3} {}", val, unit)
    }
}

/// Display a tagged sparameters struct as a one-line summary.
/// Examples:
///   `sparameters: 2-port S, 6 frequencies [1 GHz .. 6 GHz], Z0 = 50 Ω`
///   `sparameters: 2-port Z, 6 frequencies [1 GHz .. 6 GHz], Z0 = 50 Ω`
fn format_sparameters_summary(
    f: &mut fmt::Formatter<'_>,
    fields: &HashMap<String, Value>,
) -> fmt::Result {
    let n_ports = match fields.get("num_ports") {
        Some(Value::Scalar(n)) => *n as usize,
        _ => 0,
    };
    let z0 = match fields.get("impedance") {
        Some(Value::Scalar(z)) => *z,
        _ => f64::NAN,
    };
    let ptype = match fields.get("parameter_type") {
        Some(Value::Str(s)) => s.as_str(),
        _ => "S",
    };
    let (n_freqs, lo_hz, hi_hz) = match fields.get("frequencies") {
        Some(Value::Vector(v)) if !v.is_empty() => (v.len(), v[0].re, v[v.len() - 1].re),
        _ => (0, 0.0, 0.0),
    };
    if n_freqs == 0 {
        return write!(
            f,
            "sparameters: {}-port {}, 0 frequencies, Z0 = {} Ω",
            n_ports, ptype, z0
        );
    }
    write!(
        f,
        "sparameters: {}-port {}, {} frequencies [{} .. {}], Z0 = {} Ω",
        n_ports,
        ptype,
        n_freqs,
        format_freq_hz(lo_hz),
        format_freq_hz(hi_hz),
        z0
    )
}

// ── Comma-formatting helpers ─────────────────────────────────────────────────

/// Insert thousands-separator commas into the integer portion of a numeric string.
/// e.g. "1234567.89" → "1,234,567.89",  "-1234" → "-1,234"
pub fn insert_commas(s: &str) -> String {
    // Split off sign
    let (sign, rest) = if s.starts_with('-') {
        ("-", &s[1..])
    } else {
        ("", s.as_ref())
    };
    // Split at decimal point (or 'e'/'E' for scientific notation)
    let (int_part, suffix) = if let Some(dot) = rest.find('.') {
        (&rest[..dot], &rest[dot..])
    } else if let Some(ep) = rest.find('e').or_else(|| rest.find('E')) {
        (&rest[..ep], &rest[ep..])
    } else {
        (rest, "")
    };
    if int_part.len() <= 3 {
        return format!("{}{}{}", sign, int_part, suffix);
    }
    let mut result = String::new();
    let digits: Vec<char> = int_part.chars().collect();
    let n = digits.len();
    for (i, ch) in digits.iter().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            result.push(',');
        }
        result.push(*ch);
    }
    format!("{}{}{}", sign, result, suffix)
}

impl Value {
    /// Deep clone for snapshot/restore use. Differs from `Clone` only for
    /// the `Arc<Mutex<…>>` variants whose interiors are mutated through
    /// `&self` (e.g. `FirState` accumulating history between blocks). A
    /// plain `Clone` of those keeps the same `Arc`, so mutating the live
    /// value also mutates the snapshot and vice versa. `deep_clone` makes
    /// the snapshot independent by cloning the inner data into a fresh
    /// `Arc<Mutex<_>>`.
    ///
    /// `LiveFigure` is left shared on purpose — it owns an external
    /// resource (terminal or window) that cannot be meaningfully
    /// duplicated. Notebooks using `live_figure()` are an explicit
    /// known limitation of the snapshot cache.
    ///
    /// Read-only `Arc` variants (`SparseFactor`'s cached factorizations)
    /// are safe to share and aren't deep-cloned — sharing is the whole
    /// point of caching the factor.
    pub fn deep_clone(&self) -> Value {
        match self {
            Value::FirState(arc) => {
                let inner = arc.lock().unwrap().clone();
                Value::FirState(Arc::new(Mutex::new(inner)))
            }
            Value::Fdtd3d(arc) => match arc.lock() {
                Ok(sim) => Value::Fdtd3d(Arc::new(Mutex::new(sim.clone()))),
                Err(_) => Value::Fdtd3d(Arc::clone(arc)),
            },
            Value::Struct(fields) => Value::Struct(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.deep_clone()))
                    .collect(),
            ),
            Value::Tuple(items) => Value::Tuple(items.iter().map(|v| v.deep_clone()).collect()),
            Value::Lambda {
                params,
                body,
                captured_env,
            } => Value::Lambda {
                params: params.clone(),
                body: body.clone(),
                captured_env: captured_env
                    .iter()
                    .map(|(k, v)| (k.clone(), v.deep_clone()))
                    .collect(),
            },
            // Everything else is either plain data (Scalar, Vector, Matrix,
            // etc.) or an Arc-shared read-only handle (SparseFactor) or an
            // external-resource handle we intentionally leave shared
            // (LiveFigure). For those, `Clone` already does the right thing.
            other => other.clone(),
        }
    }

    /// Format this value according to the active `NumberFormat`.
    pub fn format_display(&self, nf: NumberFormat) -> String {
        if nf == NumberFormat::Short {
            return format!("{}", self);
        }
        const MAX_ELEMS: usize = 8;

        // ── per-format scalar helpers ──────────────────────────────────────

        fn fmt_scalar(n: f64, nf: NumberFormat) -> String {
            match nf {
                NumberFormat::Short => format!("{}", display_zero(n)),
                NumberFormat::Long => format!("{:.15}", display_zero(n)),
                NumberFormat::Hex => format!("{:016x}", n.to_bits()),
                NumberFormat::Commas => insert_commas(&format!("{}", display_zero(n))),
                NumberFormat::ShortE => format_scientific(n, 4),
                NumberFormat::LongE => format_scientific(n, 15),
                NumberFormat::ShortG => format_general(n, 5),
                NumberFormat::LongG => format_general(n, 15),
            }
        }

        fn fmt_scalar_prec(n: f64, nf: NumberFormat) -> String {
            match nf {
                NumberFormat::Short => format!("{:.6}", display_zero(n)),
                NumberFormat::Long => format!("{:.15}", display_zero(n)),
                NumberFormat::Hex => format!("{:016x}", n.to_bits()),
                NumberFormat::Commas => insert_commas(&format!("{:.6}", display_zero(n))),
                NumberFormat::ShortE => format_scientific(n, 4),
                NumberFormat::LongE => format_scientific(n, 15),
                NumberFormat::ShortG => format_general(n, 5),
                NumberFormat::LongG => format_general(n, 15),
            }
        }

        fn fmt_complex(c: &C64, nf: NumberFormat) -> String {
            if nf == NumberFormat::Hex {
                if c.im == 0.0 {
                    return fmt_scalar(c.re, nf);
                }
                return format!("{}+{}j", fmt_scalar(c.re, nf), fmt_scalar(c.im, nf));
            }
            // E/G: format both parts (MATLAB shows Re±Imj with the mode).
            if matches!(
                nf,
                NumberFormat::ShortE
                    | NumberFormat::LongE
                    | NumberFormat::ShortG
                    | NumberFormat::LongG
            ) {
                let re = fmt_scalar(c.re, nf);
                let im_raw = fmt_scalar(c.im.abs(), nf);
                if display_zero(c.im) == 0.0 {
                    return re;
                }
                if c.im >= 0.0 {
                    return format!("{re}+{im_raw}j");
                }
                return format!("{re}-{im_raw}j");
            }
            let c = &C64::new(display_zero(c.re), display_zero(c.im));
            if c.im >= 0.0 {
                format!("{}+{}j", fmt_scalar(c.re, nf), fmt_scalar(c.im, nf))
            } else {
                format!("{}{}j", fmt_scalar(c.re, nf), fmt_scalar(c.im, nf))
            }
        }

        fn fmt_complex_prec(c: &C64, nf: NumberFormat) -> String {
            if nf == NumberFormat::Hex {
                if c.im == 0.0 {
                    return fmt_scalar(c.re, nf);
                }
                return format!("{}+{}j", fmt_scalar(c.re, nf), fmt_scalar(c.im, nf));
            }
            if matches!(
                nf,
                NumberFormat::ShortE
                    | NumberFormat::LongE
                    | NumberFormat::ShortG
                    | NumberFormat::LongG
            ) {
                return fmt_complex(c, nf);
            }
            let c = &C64::new(display_zero(c.re), display_zero(c.im));
            if c.im.abs() < 1e-12 {
                fmt_scalar_prec(c.re, nf)
            } else if c.im >= 0.0 {
                format!(
                    "{}+{}j",
                    fmt_scalar_prec(c.re, nf),
                    fmt_scalar_prec(c.im, nf)
                )
            } else {
                format!(
                    "{}{}j",
                    fmt_scalar_prec(c.re, nf),
                    fmt_scalar_prec(c.im, nf)
                )
            }
        }

        // ── dispatch on value type ─────────────────────────────────────────

        match self {
            Value::Scalar(n) => fmt_scalar(*n, nf),
            Value::Complex(c) => fmt_complex(c, nf),
            Value::Vector(v) => {
                let n = Shared::len(v);
                let mut s = format!("[1×{}]", n);
                if n == 0 {
                    return s;
                }
                s.push_str("  ");
                let show = n.min(MAX_ELEMS);
                if let Some(real) = Shared::real_slice(v) {
                    for (i, &x) in real.iter().take(show).enumerate() {
                        if i > 0 {
                            s.push_str("  ");
                        }
                        s.push_str(&fmt_complex_prec(&C64::new(x, 0.0), nf));
                    }
                } else {
                    for (i, c) in v.iter().take(show).enumerate() {
                        if i > 0 {
                            s.push_str("  ");
                        }
                        s.push_str(&fmt_complex_prec(c, nf));
                    }
                }
                if n > MAX_ELEMS {
                    s.push_str(&format!("  ... ({} total)", n));
                }
                s
            }
            Value::Matrix(m) => {
                let shape = Shared::shape(m);
                let (nrows, ncols) = (shape[0], shape[1]);
                let mut s = format!("Matrix({}x{})", nrows, ncols);
                let show_rows = nrows.min(MAX_ELEMS);
                let show_cols = ncols.min(MAX_ELEMS);
                let eg = matches!(
                    nf,
                    NumberFormat::ShortE
                        | NumberFormat::LongE
                        | NumberFormat::ShortG
                        | NumberFormat::LongG
                );
                // Pre-format cells so E/G columns can right-align like MATLAB.
                let cells: Vec<Vec<String>> = (0..show_rows)
                    .map(|r| {
                        (0..show_cols)
                            .map(|c_idx| {
                                let (re, im) = matrix_cell(m, r, c_idx);
                                fmt_complex_prec(&C64::new(re, im), nf)
                            })
                            .collect()
                    })
                    .collect();
                let widths: Vec<usize> = if eg {
                    (0..show_cols)
                        .map(|c| cells.iter().map(|row| row[c].len()).max().unwrap_or(0))
                        .collect()
                } else {
                    vec![0; show_cols]
                };
                for row in &cells {
                    s.push_str("\n  [");
                    for (c_idx, cell) in row.iter().enumerate() {
                        if c_idx > 0 {
                            s.push_str(", ");
                        }
                        if eg {
                            s.push_str(&format!("{:>width$}", cell, width = widths[c_idx]));
                        } else {
                            s.push_str(cell);
                        }
                    }
                    if ncols > MAX_ELEMS {
                        s.push_str(", ...");
                    }
                    s.push(']');
                }
                if nrows > MAX_ELEMS {
                    s.push_str(&format!("\n  ... ({} rows total)", nrows));
                }
                s
            }
            other => format!("{}", other),
        }
    }
}

// ── Polynomial helpers (used by Value::TransferFn arithmetic and Display) ────

/// Multiply two polynomials (descending-power coefficients).
pub(crate) fn poly_mul(a: &[f64], b: &[f64]) -> Vec<f64> {
    if a.is_empty() || b.is_empty() {
        return vec![0.0];
    }
    let n = a.len() + b.len() - 1;
    let mut out = vec![0.0f64; n];
    for (i, &ai) in a.iter().enumerate() {
        for (j, &bj) in b.iter().enumerate() {
            out[i + j] += ai * bj;
        }
    }
    out
}

/// Add two polynomials, aligning by degree.
pub(crate) fn poly_add(a: &[f64], b: &[f64]) -> Vec<f64> {
    let na = a.len();
    let nb = b.len();
    let n = na.max(nb);
    let mut out = vec![0.0f64; n];
    for (i, &ai) in a.iter().enumerate() {
        out[i + (n - na)] += ai;
    }
    for (i, &bi) in b.iter().enumerate() {
        out[i + (n - nb)] += bi;
    }
    out
}

/// Subtract polynomial `b` from `a`, aligning by degree.
pub(crate) fn poly_sub(a: &[f64], b: &[f64]) -> Vec<f64> {
    let neg: Vec<f64> = b.iter().map(|&x| -x).collect();
    poly_add(a, &neg)
}

/// Scale all coefficients of a polynomial by a constant.
pub(crate) fn poly_scale(a: &[f64], s: f64) -> Vec<f64> {
    a.iter().map(|&x| x * s).collect()
}

/// Format a polynomial (descending-power) as a human-readable string.
/// e.g. [1.0, 2.0, 10.0] → "s^2 + 2s + 10"
fn format_poly(coeffs: &[f64]) -> String {
    if coeffs.is_empty() {
        return "0".to_string();
    }
    let deg = coeffs.len() - 1;
    let mut out = String::new();
    let mut first = true;
    for (i, &c) in coeffs.iter().enumerate() {
        let power = deg - i;
        if c.abs() < 1e-12 {
            continue;
        }
        let neg = c < 0.0;
        let ac = c.abs();
        if first {
            if neg {
                out.push('-');
            }
            first = false;
        } else if neg {
            out.push_str(" - ");
        } else {
            out.push_str(" + ");
        }
        match power {
            0 => out.push_str(&fmt_f64(ac)),
            1 => {
                if (ac - 1.0).abs() > 1e-12 {
                    out.push_str(&fmt_f64(ac));
                }
                out.push('s');
            }
            p => {
                if (ac - 1.0).abs() > 1e-12 {
                    out.push_str(&fmt_f64(ac));
                }
                out.push_str(&format!("s^{}", p));
            }
        }
    }
    if out.is_empty() {
        "0".to_string()
    } else {
        out
    }
}

/// Format an f64 without a trailing `.0` when it is a whole number.
fn fmt_f64(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{}", n)
    }
}

#[cfg(test)]
mod int_value_tests {
    use super::*;
    use rustlab_core::{IntClass, OverflowMode};

    fn int32(v: i128) -> Value {
        Value::Int {
            data: v,
            class: IntClass::Int32,
            overflow: OverflowMode::Saturate,
        }
    }

    #[test]
    fn int_widens_at_coercion_chokepoints() {
        // to_scalar → f64
        assert_eq!(int32(5).to_scalar().unwrap(), 5.0);
        // to_usize (derives from to_scalar)
        assert_eq!(int32(7).to_usize().unwrap(), 7);
        // to_cvector → single-element complex vector, imag 0
        let v = int32(9).to_cvector().unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0], Complex::new(9.0, 0.0));
    }

    #[test]
    fn int_type_name_is_the_class() {
        assert_eq!(int32(0).type_name(), "int32");
        let u8v = Value::Int {
            data: 200,
            class: IntClass::Uint8,
            overflow: OverflowMode::Saturate,
        };
        assert_eq!(u8v.type_name(), "uint8");
    }

    #[test]
    fn int_display_carries_class() {
        assert_eq!(format!("{}", int32(5)), "5  (int32)");
    }

    /// Every return, temporary, and argument moves a whole `Value`, so its
    /// size is a per-operation cost of the interpreter. Box a large new
    /// variant's payload instead of storing it inline.
    #[test]
    fn value_stays_small() {
        assert!(
            std::mem::size_of::<Value>() <= 80,
            "Value is {} bytes",
            std::mem::size_of::<Value>()
        );
    }
}
