//! MATLAB-compatible string and parsing builtins (Phase 1).
//!
//! `str2double`, `strsplit`, `strtrim`, `lower` / `upper`, `contains`,
//! `startsWith` / `endsWith`, and `strfind`. See
//! `dev/plans/interactive_plotting_and_strings.md` Phase C / Phase 1.
//!
//! `str2double` is **real-only** in v1: complex forms like `"1+2i"` return
//! `NaN` (documented). Element-wise helpers accept `Str` and `StringArray`.

use super::value::Value;
use crate::error::ScriptError;
use ndarray::Array1;
use rustlab_core::LogicalArray;

fn check_args(name: &str, args: &[Value], expected: usize) -> Result<(), ScriptError> {
    if args.len() != expected {
        Err(ScriptError::arg_count(
            name.to_string(),
            expected,
            args.len(),
        ))
    } else {
        Ok(())
    }
}

fn check_args_range(name: &str, args: &[Value], min: usize, max: usize) -> Result<(), ScriptError> {
    if args.len() < min || args.len() > max {
        Err(ScriptError::arg_count_range(
            name.to_string(),
            min,
            max,
            args.len(),
        ))
    } else {
        Ok(())
    }
}

fn err(msg: impl Into<String>) -> ScriptError {
    ScriptError::runtime(msg.into())
}

fn type_err(msg: impl Into<String>) -> ScriptError {
    ScriptError::type_err(msg.into())
}

/// One string or a string-array of strings.
enum StrInput {
    Scalar(String),
    Array(Vec<String>),
}

impl StrInput {
    fn from_value(name: &str, v: &Value) -> Result<Self, ScriptError> {
        match v {
            Value::Str(s) => Ok(StrInput::Scalar(s.clone())),
            Value::StringArray(a) => Ok(StrInput::Array(a.clone())),
            other => Err(type_err(format!(
                "{name}: expected string or string array, got {}",
                other.type_name()
            ))),
        }
    }

    fn len(&self) -> usize {
        match self {
            StrInput::Scalar(_) => 1,
            StrInput::Array(a) => a.len(),
        }
    }

    fn get(&self, i: usize) -> &str {
        match self {
            StrInput::Scalar(s) => s.as_str(),
            StrInput::Array(a) => a[i].as_str(),
        }
    }
}

/// Pattern argument: scalar string or string array (for element-wise match).
fn pattern_strings(name: &str, v: &Value) -> Result<Vec<String>, ScriptError> {
    match v {
        Value::Str(s) => Ok(vec![s.clone()]),
        Value::StringArray(a) => Ok(a.clone()),
        other => Err(type_err(format!(
            "{name}: pattern must be a string or string array, got {}",
            other.type_name()
        ))),
    }
}

fn map_str_input(input: &StrInput, f: impl Fn(&str) -> String) -> Value {
    match input {
        StrInput::Scalar(s) => Value::Str(f(s)),
        StrInput::Array(a) => Value::StringArray(a.iter().map(|s| f(s)).collect()),
    }
}

fn logical_from_flags(flags: Vec<bool>) -> Result<Value, ScriptError> {
    if flags.len() == 1 {
        return Ok(Value::Bool(flags[0]));
    }
    LogicalArray::row(flags)
        .map(Value::Logical)
        .map_err(|e| err(e.to_string()))
}

/// Parse optional trailing `"IgnoreCase", true|false` name-value pairs.
fn parse_ignore_case(name: &str, args: &[Value], start: usize) -> Result<bool, ScriptError> {
    let rest = &args[start..];
    if rest.is_empty() {
        return Ok(false);
    }
    if rest.len() % 2 != 0 {
        return Err(err(format!("{name}: options must be name-value pairs")));
    }
    let mut ignore = false;
    let mut seen = false;
    let mut i = 0;
    while i < rest.len() {
        let key = match &rest[i] {
            Value::Str(s) => s.as_str(),
            other => {
                return Err(type_err(format!(
                    "{name}: option name must be a string, got {}",
                    other.type_name()
                )))
            }
        };
        if !key.eq_ignore_ascii_case("IgnoreCase") {
            return Err(err(format!(
                "{name}: unknown option '{key}' (supported: IgnoreCase)"
            )));
        }
        if seen {
            return Err(err(format!("{name}: IgnoreCase specified more than once")));
        }
        seen = true;
        ignore = match &rest[i + 1] {
            Value::Bool(b) => *b,
            Value::Logical(a) if a.len() == 1 => a.get(0, 0).unwrap_or(false),
            Value::Scalar(x) if *x == 0.0 || *x == 1.0 => *x != 0.0,
            other => {
                return Err(type_err(format!(
                    "{name}: IgnoreCase value must be true/false, got {}",
                    other.type_name()
                )))
            }
        };
        i += 2;
    }
    Ok(ignore)
}

// ─── str2double ────────────────────────────────────────────────────────────

/// True when `s` (already trimmed) looks like a MATLAB complex literal.
/// `NaN` / `Inf` spellings are excluded so they still parse as real.
fn looks_complex_real_only(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "nan" | "inf" | "+inf" | "-inf" | "+nan" | "-nan"
    ) {
        return false;
    }
    lower.contains('i') || lower.contains('j')
}

/// Parse one real number the way MATLAB `str2double` does for reals.
/// Invalid, empty, or complex strings → `NaN`.
pub(crate) fn parse_str2double(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return f64::NAN;
    }
    if looks_complex_real_only(t) {
        return f64::NAN;
    }
    // Reject embedded whitespace after trim of ends (MATLAB: "1 2" → NaN).
    if t.chars().any(|c| c.is_whitespace()) {
        return f64::NAN;
    }
    match t.parse::<f64>() {
        Ok(v) => v,
        Err(_) => f64::NAN,
    }
}

pub(crate) fn builtin_str2double(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("str2double", &args, 1)?;
    match StrInput::from_value("str2double", &args[0])? {
        StrInput::Scalar(s) => Ok(Value::Scalar(parse_str2double(&s))),
        StrInput::Array(a) => {
            let vals: Vec<f64> = a.iter().map(|s| parse_str2double(s)).collect();
            Ok(Value::real_vector(Array1::from_vec(vals)))
        }
    }
}

// ─── strsplit ──────────────────────────────────────────────────────────────

fn split_whitespace(s: &str) -> Vec<String> {
    s.split_whitespace().map(|p| p.to_string()).collect()
}

fn split_on_delims(s: &str, delims: &[String]) -> Vec<String> {
    if s.is_empty() {
        return vec![String::new()];
    }
    if delims.is_empty() {
        return vec![s.to_string()];
    }
    // Longest-first so multi-char delimiters win over prefixes.
    let mut ordered: Vec<&str> = delims.iter().map(|d| d.as_str()).collect();
    ordered.sort_by_key(|d| std::cmp::Reverse(d.len()));
    // Empty delimiter: treat as no-op split → whole string.
    if ordered.iter().any(|d| d.is_empty()) {
        return vec![s.to_string()];
    }

    let mut parts = Vec::new();
    let mut rest = s;
    loop {
        let mut best: Option<(usize, usize)> = None; // (byte index, delim byte len)
        for d in &ordered {
            if let Some(pos) = rest.find(d) {
                match best {
                    None => best = Some((pos, d.len())),
                    Some((bp, _)) if pos < bp => best = Some((pos, d.len())),
                    Some((bp, bl)) if pos == bp && d.len() > bl => best = Some((pos, d.len())),
                    _ => {}
                }
            }
        }
        match best {
            None => {
                parts.push(rest.to_string());
                break;
            }
            Some((pos, dlen)) => {
                parts.push(rest[..pos].to_string());
                rest = &rest[pos + dlen..];
                if rest.is_empty() {
                    // Trailing delimiter → trailing empty field (MATLAB).
                    parts.push(String::new());
                    break;
                }
            }
        }
    }
    parts
}

pub(crate) fn builtin_strsplit(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("strsplit", &args, 1, 2)?;
    let s = match &args[0] {
        Value::Str(s) => s.as_str(),
        other => {
            return Err(type_err(format!(
                "strsplit: expected a string, got {}",
                other.type_name()
            )))
        }
    };
    let parts = if args.len() == 1 {
        split_whitespace(s)
    } else {
        let delims = match &args[1] {
            Value::Str(d) => vec![d.clone()],
            Value::StringArray(a) => a.clone(),
            other => {
                return Err(type_err(format!(
                    "strsplit: delimiter must be a string or string array, got {}",
                    other.type_name()
                )))
            }
        };
        split_on_delims(s, &delims)
    };
    Ok(Value::StringArray(parts))
}

// ─── strtrim / lower / upper ───────────────────────────────────────────────

pub(crate) fn builtin_strtrim(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("strtrim", &args, 1)?;
    let input = StrInput::from_value("strtrim", &args[0])?;
    Ok(map_str_input(&input, |s| s.trim().to_string()))
}

pub(crate) fn builtin_lower(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("lower", &args, 1)?;
    let input = StrInput::from_value("lower", &args[0])?;
    Ok(map_str_input(&input, |s| s.to_lowercase()))
}

pub(crate) fn builtin_upper(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("upper", &args, 1)?;
    let input = StrInput::from_value("upper", &args[0])?;
    Ok(map_str_input(&input, |s| s.to_uppercase()))
}

// ─── contains / startsWith / endsWith ──────────────────────────────────────

#[derive(Clone, Copy)]
enum AffixKind {
    Contains,
    StartsWith,
    EndsWith,
}

fn fold_case(s: &str, ignore: bool) -> String {
    if ignore {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

fn affix_match(kind: AffixKind, subject: &str, pattern: &str, ignore: bool) -> bool {
    let s = fold_case(subject, ignore);
    let p = fold_case(pattern, ignore);
    match kind {
        AffixKind::Contains => s.contains(&p),
        AffixKind::StartsWith => s.starts_with(&p),
        AffixKind::EndsWith => s.ends_with(&p),
    }
}

fn builtin_affix(kind: AffixKind, name: &str, args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range(name, &args, 2, 4)?;
    let ignore = parse_ignore_case(name, &args, 2)?;
    let subjects = StrInput::from_value(name, &args[0])?;
    let patterns = pattern_strings(name, &args[1])?;

    let n_subj = subjects.len();
    let n_pat = patterns.len();
    if n_pat != 1 && n_pat != n_subj {
        return Err(err(format!(
            "{name}: pattern length ({n_pat}) must be 1 or match subject length ({n_subj})"
        )));
    }

    let mut flags = Vec::with_capacity(n_subj);
    for i in 0..n_subj {
        let pat = if n_pat == 1 {
            patterns[0].as_str()
        } else {
            patterns[i].as_str()
        };
        flags.push(affix_match(kind, subjects.get(i), pat, ignore));
    }
    logical_from_flags(flags)
}

pub(crate) fn builtin_contains(args: Vec<Value>) -> Result<Value, ScriptError> {
    builtin_affix(AffixKind::Contains, "contains", args)
}

pub(crate) fn builtin_starts_with(args: Vec<Value>) -> Result<Value, ScriptError> {
    builtin_affix(AffixKind::StartsWith, "startsWith", args)
}

pub(crate) fn builtin_ends_with(args: Vec<Value>) -> Result<Value, ScriptError> {
    builtin_affix(AffixKind::EndsWith, "endsWith", args)
}

// ─── strfind ───────────────────────────────────────────────────────────────

/// 1-based character start indices of every (overlapping) match.
pub(crate) fn strfind_indices(haystack: &str, needle: &str) -> Vec<f64> {
    if needle.is_empty() {
        return Vec::new();
    }
    let h: Vec<char> = haystack.chars().collect();
    let n: Vec<char> = needle.chars().collect();
    if n.len() > h.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..=(h.len() - n.len()) {
        if h[i..i + n.len()] == n[..] {
            out.push((i + 1) as f64);
        }
    }
    out
}

pub(crate) fn builtin_strfind(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("strfind", &args, 2)?;
    let s = match &args[0] {
        Value::Str(s) => s.as_str(),
        other => {
            return Err(type_err(format!(
                "strfind: expected a string, got {} (string arrays are not supported in v1)",
                other.type_name()
            )))
        }
    };
    let pat = match &args[1] {
        Value::Str(p) => p.as_str(),
        other => {
            return Err(type_err(format!(
                "strfind: pattern must be a string, got {}",
                other.type_name()
            )))
        }
    };
    let idx = strfind_indices(s, pat);
    Ok(Value::real_vector(Array1::from_vec(idx)))
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn str2double_basics() {
        assert_eq!(parse_str2double("3.5"), 3.5);
        assert_eq!(parse_str2double("  -2.5e3 "), -2500.0);
        assert!(parse_str2double("").is_nan());
        assert!(parse_str2double("  ").is_nan());
        assert!(parse_str2double("abc").is_nan());
        assert!(parse_str2double("1+2i").is_nan());
        assert!(parse_str2double("1+2j").is_nan());
        assert!(parse_str2double("3i").is_nan());
        assert!(parse_str2double("NaN").is_nan());
        assert!(
            parse_str2double("Inf").is_infinite() && parse_str2double("Inf").is_sign_positive()
        );
        assert!(
            parse_str2double("-Inf").is_infinite() && parse_str2double("-Inf").is_sign_negative()
        );
        assert!(parse_str2double("1 2").is_nan());
    }

    #[test]
    fn strfind_overlapping() {
        assert_eq!(strfind_indices("aaaa", "aa"), vec![1.0, 2.0, 3.0]);
        assert_eq!(strfind_indices("abcabc", "bc"), vec![2.0, 5.0]);
        assert!(strfind_indices("abc", "z").is_empty());
        assert!(strfind_indices("abc", "").is_empty());
    }

    #[test]
    fn strsplit_whitespace_and_delim() {
        assert_eq!(split_whitespace("  a  b\tc "), vec!["a", "b", "c"]);
        assert_eq!(
            split_on_delims("a,,b,", &[",".into()]),
            vec!["a", "", "b", ""]
        );
        assert_eq!(
            split_on_delims("a::b:c", &["::".into(), ":".into()]),
            vec!["a", "b", "c"]
        );
    }
}
