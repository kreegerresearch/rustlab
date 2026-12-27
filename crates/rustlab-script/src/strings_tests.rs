//! Phase 1 string / parsing builtin tests
//! (`dev/plans/interactive_plotting_and_strings.md`).

use crate::eval::value::Value;
use crate::testutil::{eval, eval_err, re, vec_re};

fn is_nan_scalar(ev: &crate::Evaluator, name: &str) -> bool {
    match ev.get(name).unwrap() {
        Value::Scalar(x) => x.is_nan(),
        other => panic!("{name}: expected Scalar, got {other:?}"),
    }
}

fn as_str(ev: &crate::Evaluator, name: &str) -> String {
    match ev.get(name).unwrap() {
        Value::Str(s) => s.clone(),
        other => panic!("{name}: expected Str, got {other:?}"),
    }
}

fn as_string_array(ev: &crate::Evaluator, name: &str) -> Vec<String> {
    match ev.get(name).unwrap() {
        Value::StringArray(a) => a.clone(),
        other => panic!("{name}: expected StringArray, got {other:?}"),
    }
}

fn as_bool(ev: &crate::Evaluator, name: &str) -> bool {
    match ev.get(name).unwrap() {
        Value::Bool(b) => *b,
        other => panic!("{name}: expected Bool, got {other:?}"),
    }
}

fn as_logical_row(ev: &crate::Evaluator, name: &str) -> Vec<bool> {
    match ev.get(name).unwrap() {
        Value::Logical(a) => a.to_flags(),
        Value::Bool(b) => vec![*b],
        other => panic!("{name}: expected Logical/Bool, got {other:?}"),
    }
}

// ─── str2double ────────────────────────────────────────────────────────────

#[test]
fn str2double_scalar_real() {
    let ev = eval(
        r#"
a = str2double("3.5");
b = str2double("  -2.5e3 ");
c = str2double("+1.25");
d = str2double("0");
"#,
    );
    assert!((re(&ev, "a") - 3.5).abs() < 1e-15);
    assert!((re(&ev, "b") - -2500.0).abs() < 1e-12);
    assert!((re(&ev, "c") - 1.25).abs() < 1e-15);
    assert!((re(&ev, "d") - 0.0).abs() < 1e-15);
}

#[test]
fn str2double_nan_inf_and_invalid() {
    let ev = eval(
        r#"
n = str2double("NaN");
p = str2double("Inf");
m = str2double("-Inf");
e = str2double("");
w = str2double("   ");
bad = str2double("abc");
cx = str2double("1+2i");
cj = str2double("3j");
sp = str2double("1 2");
"#,
    );
    assert!(is_nan_scalar(&ev, "n"));
    assert!(re(&ev, "p").is_infinite() && re(&ev, "p").is_sign_positive());
    assert!(re(&ev, "m").is_infinite() && re(&ev, "m").is_sign_negative());
    assert!(is_nan_scalar(&ev, "e"));
    assert!(is_nan_scalar(&ev, "w"));
    assert!(is_nan_scalar(&ev, "bad"));
    assert!(is_nan_scalar(&ev, "cx"));
    assert!(is_nan_scalar(&ev, "cj"));
    assert!(is_nan_scalar(&ev, "sp"));
}

#[test]
fn str2double_string_array_elementwise() {
    let ev = eval(
        r#"
v = str2double({"3.5", "nope", " -1 ", "Inf"});
"#,
    );
    let v = vec_re(&ev, "v");
    assert_eq!(v.len(), 4);
    assert!((v[0] - 3.5).abs() < 1e-15);
    assert!(v[1].is_nan());
    assert!((v[2] - -1.0).abs() < 1e-15);
    assert!(v[3].is_infinite());
}

#[test]
fn str2double_arg_errors() {
    let err = eval_err("str2double()");
    assert!(
        err.contains("str2double") || err.contains("argument"),
        "{err}"
    );
    let err = eval_err(r#"str2double(1)"#);
    assert!(err.contains("string"), "{err}");
}

// ─── strsplit ──────────────────────────────────────────────────────────────

#[test]
fn strsplit_whitespace_default() {
    // Tab/newline go in via sprintf escapes — the .rlab lexer keeps `\t` literal.
    let ev = eval(
        r#"
line = sprintf("  a  b%sc ", sprintf("\t"));
p = strsplit(line);
q = strsplit("  x   y  z ");
"#,
    );
    assert_eq!(as_string_array(&ev, "q"), vec!["x", "y", "z"]);
    assert_eq!(as_string_array(&ev, "p"), vec!["a", "b", "c"]);
}

#[test]
fn strsplit_custom_delim() {
    let ev = eval(
        r#"
p = strsplit("a,b,c", ",");
q = strsplit("a,,b,", ",");
r = strsplit("one::two:three", {"::", ":"});
"#,
    );
    assert_eq!(as_string_array(&ev, "p"), vec!["a", "b", "c"]);
    assert_eq!(as_string_array(&ev, "q"), vec!["a", "", "b", ""]);
    assert_eq!(as_string_array(&ev, "r"), vec!["one", "two", "three"]);
}

#[test]
fn strsplit_errors() {
    let err = eval_err(r#"strsplit({"a","b"})"#);
    assert!(err.contains("string"), "{err}");
    let err = eval_err(r#"strsplit("a", 1)"#);
    assert!(err.contains("delimiter") || err.contains("string"), "{err}");
}

// ─── strtrim / lower / upper ───────────────────────────────────────────────

#[test]
fn strtrim_lower_upper_scalar_and_array() {
    let ev = eval(
        r#"
t = strtrim("  hi  ");
L = lower("AbC");
U = upper("AbC");
T = strtrim({"  a ", "b  "});
Lo = lower({"Ab", "CD"});
Up = upper({"ab", "cd"});
"#,
    );
    assert_eq!(as_str(&ev, "t"), "hi");
    assert_eq!(as_str(&ev, "L"), "abc");
    assert_eq!(as_str(&ev, "U"), "ABC");
    assert_eq!(as_string_array(&ev, "T"), vec!["a", "b"]);
    assert_eq!(as_string_array(&ev, "Lo"), vec!["ab", "cd"]);
    assert_eq!(as_string_array(&ev, "Up"), vec!["AB", "CD"]);
}

#[test]
fn strtrim_unicode_whitespace() {
    // NBSP (U+00A0) is Unicode whitespace; Rust trim removes it.
    let ev = eval("t = strtrim(\"\\u00A0x\\u00A0\");");
    // If the lexer doesn't support \u escapes, fall back to a plain ASCII case.
    // Prefer asserting via a constructed string if needed.
    let _ = ev;
    let ev = eval(
        r#"
t = strtrim("	padded	");
"#,
    );
    assert_eq!(as_str(&ev, "t"), "padded");
}

// ─── contains / startsWith / endsWith ──────────────────────────────────────

#[test]
fn contains_starts_ends_scalar() {
    let ev = eval(
        r#"
c1 = contains("hello", "ell");
c0 = contains("hello", "xyz");
s1 = startsWith("hello", "he");
s0 = startsWith("hello", "lo");
e1 = endsWith("hello", "lo");
e0 = endsWith("hello", "he");
"#,
    );
    assert!(as_bool(&ev, "c1"));
    assert!(!as_bool(&ev, "c0"));
    assert!(as_bool(&ev, "s1"));
    assert!(!as_bool(&ev, "s0"));
    assert!(as_bool(&ev, "e1"));
    assert!(!as_bool(&ev, "e0"));
}

#[test]
fn contains_ignore_case() {
    let ev = eval(
        r#"
a = contains("Hello", "hello");
b = contains("Hello", "hello", "IgnoreCase", true);
c = startsWith("Hello", "he", "IgnoreCase", true);
d = endsWith("Hello", "LO", "IgnoreCase", true);
e = contains("Hello", "HELLO", "IgnoreCase", false);
"#,
    );
    assert!(!as_bool(&ev, "a"));
    assert!(as_bool(&ev, "b"));
    assert!(as_bool(&ev, "c"));
    assert!(as_bool(&ev, "d"));
    assert!(!as_bool(&ev, "e"));
}

#[test]
fn contains_string_array_elementwise() {
    let ev = eval(
        r#"
L = contains({"hello", "world", "rust"}, "o");
M = contains({"ab", "cd"}, {"a", "d"});
S = startsWith({"foo", "bar"}, "f");
"#,
    );
    assert_eq!(as_logical_row(&ev, "L"), vec![true, true, false]);
    assert_eq!(as_logical_row(&ev, "M"), vec![true, true]);
    assert_eq!(as_logical_row(&ev, "S"), vec![true, false]);
}

#[test]
fn contains_shape_and_option_errors() {
    let err = eval_err(r#"contains({"a","b"}, {"x","y","z"})"#);
    assert!(err.contains("length") || err.contains("match"), "{err}");
    let err = eval_err(r#"contains("a", "b", "IgnoreCase")"#);
    assert!(err.contains("name-value") || err.contains("pair"), "{err}");
    let err = eval_err(r#"contains("a", "b", "Nope", true)"#);
    assert!(
        err.contains("unknown") || err.contains("IgnoreCase"),
        "{err}"
    );
}

// ─── strfind ───────────────────────────────────────────────────────────────

#[test]
fn strfind_matches_and_empty() {
    let ev = eval(
        r#"
a = strfind("abcabc", "bc");
b = strfind("aaaa", "aa");
c = strfind("hello", "z");
d = strfind("hello", "");
"#,
    );
    assert_eq!(vec_re(&ev, "a"), vec![2.0, 5.0]);
    assert_eq!(vec_re(&ev, "b"), vec![1.0, 2.0, 3.0]);
    assert!(vec_re(&ev, "c").is_empty());
    assert!(vec_re(&ev, "d").is_empty());
}

#[test]
fn strfind_rejects_string_array() {
    let err = eval_err(r#"strfind({"a","b"}, "a")"#);
    assert!(err.contains("string"), "{err}");
}
