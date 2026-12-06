//! `readtable` / `writetable` for CSV files with a header row.
//!
//! Returns rustlab's existing [`Table`] type (MATLAB's table). Name-value
//! options mirror a useful MATLAB subset: `Delimiter`, `NumHeaderLines`,
//! `VariableNamingRule`. Header names are sanitized like MATLAB's
//! `matlab.lang.makeValidName` when `VariableNamingRule` is `"modify"`
//! (the default). Numeric columns become `TableColumn::Number` (accessed
//! as vectors); text columns become `TableColumn::Text` (string arrays).
//! Missing / empty cells in a numeric column are `NaN`.

use super::table::{Table, TableColumn};
use super::value::Value;
use crate::error::ScriptError;
use num_complex::Complex;
use rustlab_core::C64;
use std::collections::HashSet;
use std::io::Write;

/// Options for [`read_table_csv`].
#[derive(Debug, Clone)]
pub struct ReadTableOpts {
    pub delimiter: char,
    /// Lines to skip before the header row (MATLAB `NumHeaderLines`).
    pub num_header_lines: usize,
    /// `"modify"` (default) runs makeValidName; `"preserve"` keeps headers
    /// as written (may need `T(:, "name")` for non-identifier names).
    pub naming: NamingRule,
}

impl Default for ReadTableOpts {
    fn default() -> Self {
        Self {
            delimiter: ',',
            num_header_lines: 0,
            naming: NamingRule::Modify,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamingRule {
    Modify,
    Preserve,
}

/// Parse a single CSV record (one logical row) with RFC 4180 quoting.
/// Does not span physical newlines — a quoted newline inside a field is
/// not supported in v1 (document that limit).
pub fn parse_csv_record(line: &str, delim: char) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delim {
            fields.push(cur);
            cur = String::new();
        } else {
            cur.push(c);
        }
    }
    if in_quotes {
        return Err("CSV: unterminated quoted field".to_string());
    }
    fields.push(cur);
    Ok(fields)
}

/// MATLAB-like `matlab.lang.makeValidName` (modify rule, ASCII-focused).
pub fn make_valid_name(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if c == '_' {
            out.push('_');
        } else {
            // Whitespace and punctuation → underscore (collapse runs later).
            if !out.ends_with('_') {
                out.push('_');
            }
        }
    }
    while out.starts_with('_') {
        out.remove(0);
    }
    while out.ends_with('_') {
        out.pop();
    }
    // Collapse internal `__` runs introduced by adjacent replacements.
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    if out.is_empty() {
        out.push('x');
    }
    if !out.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
        out.insert(0, 'x');
    }
    // Reserved table metadata name.
    if out == "Properties" {
        out.push('_');
    }
    out
}

/// Deduplicate names by appending `_1`, `_2`, … (1-based like MATLAB).
pub fn uniquify_names(names: Vec<String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        if seen.insert(name.clone()) {
            out.push(name);
            continue;
        }
        let mut k = 1usize;
        loop {
            let candidate = format!("{name}_{k}");
            if seen.insert(candidate.clone()) {
                out.push(candidate);
                break;
            }
            k += 1;
        }
    }
    out
}

fn is_missing(cell: &str) -> bool {
    let t = cell.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("nan")
        || t.eq_ignore_ascii_case("na")
        || t.eq_ignore_ascii_case("null")
}

/// Parse a numeric CSV cell, reusing the same complex rules as `load` CSV.
fn parse_number_cell(s: &str) -> Result<C64, String> {
    let s = s.trim();
    if is_missing(s) {
        return Ok(Complex::new(f64::NAN, 0.0));
    }
    // No imaginary suffix → plain real
    if !s.ends_with('i') && !s.ends_with('j') {
        return s
            .parse::<f64>()
            .map(|f| Complex::new(f, 0.0))
            .map_err(|_| format!("cannot parse '{s}' as a number"));
    }
    let body = &s[..s.len() - 1];
    let bytes = body.as_bytes();
    let split = (1..bytes.len())
        .rev()
        .find(|&i| (bytes[i] == b'+' || bytes[i] == b'-') && !matches!(bytes[i - 1], b'e' | b'E'));
    if let Some(i) = split {
        let re: f64 = body[..i]
            .parse()
            .map_err(|_| format!("invalid real part in '{s}'"))?;
        let im: f64 = match &body[i..] {
            "+" => 1.0,
            "-" => -1.0,
            t => t
                .parse()
                .map_err(|_| format!("invalid imaginary part in '{s}'"))?,
        };
        Ok(Complex::new(re, im))
    } else {
        let im: f64 = match body {
            "" | "+" => 1.0,
            "-" => -1.0,
            t => t
                .parse()
                .map_err(|_| format!("cannot parse imaginary '{t}' in '{s}'"))?,
        };
        Ok(Complex::new(0.0, im))
    }
}

fn column_is_numeric(cells: &[&str]) -> bool {
    cells.iter().all(|c| {
        if is_missing(c) {
            true
        } else {
            parse_number_cell(c).is_ok()
        }
    })
}

/// Read a CSV file (or in-memory text) into a [`Table`].
pub fn read_table_from_str(content: &str, opts: &ReadTableOpts) -> Result<Table, String> {
    let mut physical: Vec<&str> = content.lines().collect();
    // Drop UTF-8 BOM on the first line if present.
    if let Some(first) = physical.first_mut() {
        if let Some(rest) = first.strip_prefix('\u{feff}') {
            *first = rest;
        }
    }

    let mut rows_raw: Vec<Vec<String>> = Vec::new();
    let mut skipped = 0usize;
    for line in physical {
        if line.trim().is_empty() {
            continue; // blank lines ignored
        }
        if skipped < opts.num_header_lines {
            skipped += 1;
            continue;
        }
        rows_raw.push(parse_csv_record(line, opts.delimiter)?);
    }
    if rows_raw.is_empty() {
        return Err("readtable: file has no header row".to_string());
    }
    let header = rows_raw.remove(0);
    if header.is_empty() || (header.len() == 1 && header[0].trim().is_empty()) {
        return Err("readtable: empty header row".to_string());
    }
    let ncols = header.len();
    for (i, row) in rows_raw.iter().enumerate() {
        if row.len() != ncols {
            return Err(format!(
                "readtable: row {} has {} columns, expected {ncols}",
                i + 1,
                row.len()
            ));
        }
    }

    let names = match opts.naming {
        NamingRule::Modify => uniquify_names(header.iter().map(|h| make_valid_name(h)).collect()),
        NamingRule::Preserve => {
            // Still uniquify exact duplicates so columns stay addressable.
            uniquify_names(header)
        }
    };

    let mut columns: Vec<TableColumn> = Vec::with_capacity(ncols);
    for c in 0..ncols {
        let col_cells: Vec<&str> = rows_raw.iter().map(|r| r[c].as_str()).collect();
        if column_is_numeric(&col_cells) {
            let mut nums = Vec::with_capacity(col_cells.len());
            for cell in &col_cells {
                nums.push(parse_number_cell(cell)?);
            }
            columns.push(TableColumn::Number(nums));
        } else {
            columns.push(TableColumn::Text(
                col_cells.iter().map(|s| s.to_string()).collect(),
            ));
        }
    }
    Ok(Table { names, columns })
}

fn fmt_number_cell(c: C64) -> String {
    if c.im == 0.0 {
        if c.re.is_nan() {
            String::new() // missing → empty cell (round-trips via NaN)
        } else {
            format!("{}", c.re)
        }
    } else if c.im >= 0.0 {
        format!("{}+{}i", c.re, c.im)
    } else {
        format!("{}{}i", c.re, c.im)
    }
}

fn needs_quotes(s: &str, delim: char) -> bool {
    s.contains(delim) || s.contains('"') || s.contains('\n') || s.contains('\r')
}

fn quote_field(s: &str, delim: char) -> String {
    if needs_quotes(s, delim) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Write a table as CSV with a header row.
pub fn write_table_csv(path: &str, table: &Table, delim: char) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(file);
    for (i, name) in table.names.iter().enumerate() {
        if i > 0 {
            write!(w, "{delim}").map_err(|e| e.to_string())?;
        }
        write!(w, "{}", quote_field(name, delim)).map_err(|e| e.to_string())?;
    }
    writeln!(w).map_err(|e| e.to_string())?;
    let h = table.height();
    for r in 0..h {
        for (c, col) in table.columns.iter().enumerate() {
            if c > 0 {
                write!(w, "{delim}").map_err(|e| e.to_string())?;
            }
            let cell = match col {
                TableColumn::Number(v) => fmt_number_cell(v[r]),
                TableColumn::Text(v) => quote_field(&v[r], delim),
                TableColumn::Logical(v) => {
                    if v[r] {
                        "1".to_string()
                    } else {
                        "0".to_string()
                    }
                }
            };
            write!(w, "{cell}").map_err(|e| e.to_string())?;
        }
        writeln!(w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn parse_delimiter(s: &str) -> Result<char, ScriptError> {
    match s {
        "\\t" | "\t" | "tab" | "Tab" => Ok('\t'),
        s if s.chars().count() == 1 => Ok(s.chars().next().unwrap()),
        other => Err(ScriptError::runtime(format!(
            "readtable: Delimiter must be a single character (or \"\\t\"), got '{other}'"
        ))),
    }
}

fn parse_read_opts(args: &[Value]) -> Result<ReadTableOpts, ScriptError> {
    let mut opts = ReadTableOpts::default();
    if args.len() % 2 != 0 {
        return Err(ScriptError::runtime(
            "readtable: options must be name-value pairs".to_string(),
        ));
    }
    for chunk in args.chunks(2) {
        let key = chunk[0]
            .to_str()
            .map_err(ScriptError::type_err)?
            .to_ascii_lowercase();
        match key.as_str() {
            "delimiter" => {
                let s = chunk[1].to_str().map_err(ScriptError::type_err)?;
                opts.delimiter = parse_delimiter(&s)?;
            }
            "numheaderlines" => {
                let n = chunk[1].to_usize().map_err(ScriptError::type_err)?;
                opts.num_header_lines = n;
            }
            "variablenamingrule" => {
                let s = chunk[1].to_str().map_err(ScriptError::type_err)?;
                opts.naming = match s.to_ascii_lowercase().as_str() {
                    "modify" => NamingRule::Modify,
                    "preserve" => NamingRule::Preserve,
                    other => {
                        return Err(ScriptError::runtime(format!(
                            "readtable: VariableNamingRule must be \"modify\" or \"preserve\", got '{other}'"
                        )));
                    }
                };
            }
            other => {
                return Err(ScriptError::runtime(format!(
                    "readtable: unknown option '{other}' (supported: Delimiter, NumHeaderLines, VariableNamingRule)"
                )));
            }
        }
    }
    Ok(opts)
}

/// `readtable(filename)` / `readtable(filename, Name, Value, ...)`
pub fn builtin_readtable(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count_range(
            "readtable".to_string(),
            1,
            usize::MAX,
            0,
        ));
    }
    let path = args[0].to_str().map_err(ScriptError::type_err)?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy().into_owned();
    let opts = parse_read_opts(&args[1..])?;
    let content = std::fs::read_to_string(&path).map_err(|e| {
        ScriptError::runtime(format!("readtable: cannot read '{path}': {e}"))
    })?;
    let table = read_table_from_str(&content, &opts).map_err(ScriptError::runtime)?;
    Ok(Value::Table(table))
}

/// `writetable(T, filename)` / `writetable(T, filename, "Delimiter", d)`
pub fn builtin_writetable(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 {
        return Err(ScriptError::arg_count_range(
            "writetable".to_string(),
            2,
            usize::MAX,
            args.len(),
        ));
    }
    let table = match &args[0] {
        Value::Table(t) => t,
        other => {
            return Err(ScriptError::type_err(format!(
                "writetable: first argument must be a table, got {}",
                other.type_name()
            )));
        }
    };
    let path = args[1].to_str().map_err(ScriptError::type_err)?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy().into_owned();
    let mut delim = ',';
    let opts = &args[2..];
    if opts.len() % 2 != 0 {
        return Err(ScriptError::runtime(
            "writetable: options must be name-value pairs".to_string(),
        ));
    }
    for chunk in opts.chunks(2) {
        let key = chunk[0]
            .to_str()
            .map_err(ScriptError::type_err)?
            .to_ascii_lowercase();
        match key.as_str() {
            "delimiter" => {
                let s = chunk[1].to_str().map_err(ScriptError::type_err)?;
                delim = parse_delimiter(&s)?;
            }
            other => {
                return Err(ScriptError::runtime(format!(
                    "writetable: unknown option '{other}' (supported: Delimiter)"
                )));
            }
        }
    }
    write_table_csv(&path, table, delim).map_err(ScriptError::runtime)?;
    Ok(Value::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_with_commas_and_escaped_quotes() {
        let row = parse_csv_record(r#"1,"a,b","say ""hi""",4"#, ',').unwrap();
        assert_eq!(row, vec!["1", "a,b", "say \"hi\"", "4"]);
    }

    #[test]
    fn make_valid_name_basic() {
        assert_eq!(make_valid_name("time (s)"), "time_s");
        assert_eq!(make_valid_name("123abc"), "x123abc");
        assert_eq!(make_valid_name(""), "x");
        assert_eq!(make_valid_name("Properties"), "Properties_");
        assert_eq!(make_valid_name("x-y"), "x_y");
    }

    #[test]
    fn uniquify_duplicates() {
        let names = uniquify_names(vec!["a".into(), "a".into(), "b".into(), "a".into()]);
        assert_eq!(names, vec!["a", "a_1", "b", "a_2"]);
    }

    #[test]
    fn missing_values_become_nan() {
        let csv = "a,b\n1,\n,3\n";
        let t = read_table_from_str(csv, &ReadTableOpts::default()).unwrap();
        match &t.columns[0] {
            TableColumn::Number(v) => {
                assert_eq!(v[0].re, 1.0);
                assert!(v[1].re.is_nan());
            }
            _ => panic!("expected numeric"),
        }
        match &t.columns[1] {
            TableColumn::Number(v) => {
                assert!(v[0].re.is_nan());
                assert_eq!(v[1].re, 3.0);
            }
            _ => panic!("expected numeric"),
        }
    }

    #[test]
    fn blank_lines_skipped() {
        let csv = "x,y\n\n1,2\n\n3,4\n";
        let t = read_table_from_str(csv, &ReadTableOpts::default()).unwrap();
        assert_eq!(t.height(), 2);
        assert_eq!(t.names, vec!["x", "y"]);
    }

    #[test]
    fn invalid_headers_sanitized() {
        let csv = "1st,time (s),ok\n1,2,3\n";
        let t = read_table_from_str(csv, &ReadTableOpts::default()).unwrap();
        assert_eq!(t.names, vec!["x1st", "time_s", "ok"]);
    }

    #[test]
    fn preserve_naming_keeps_spaces() {
        let csv = "time (s),y\n1,2\n";
        let mut opts = ReadTableOpts::default();
        opts.naming = NamingRule::Preserve;
        let t = read_table_from_str(csv, &opts).unwrap();
        assert_eq!(t.names[0], "time (s)");
    }

    #[test]
    fn text_and_numeric_mixed() {
        let csv = "id,name,val\n1,alpha,1.5\n2,beta,2.5\n";
        let t = read_table_from_str(csv, &ReadTableOpts::default()).unwrap();
        assert!(matches!(t.columns[0], TableColumn::Number(_)));
        assert!(matches!(t.columns[1], TableColumn::Text(_)));
        assert!(matches!(t.columns[2], TableColumn::Number(_)));
    }

    #[test]
    fn num_header_lines_skips_preamble() {
        let csv = "# comment\nmeta\nx,y\n1,2\n";
        let mut opts = ReadTableOpts::default();
        opts.num_header_lines = 2;
        let t = read_table_from_str(csv, &opts).unwrap();
        assert_eq!(t.names, vec!["x", "y"]);
        assert_eq!(t.height(), 1);
    }

    #[test]
    fn tab_delimiter() {
        let csv = "a\tb\n1\t2\n";
        let mut opts = ReadTableOpts::default();
        opts.delimiter = '\t';
        let t = read_table_from_str(csv, &opts).unwrap();
        assert_eq!(t.names, vec!["a", "b"]);
    }

    #[test]
    fn roundtrip_writetable() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("rustlab_writetable_{}.csv", std::process::id()));
        let path_s = path.to_string_lossy().to_string();
        let csv = "a,b\n1,\"x,y\"\n2,z\n";
        let t = read_table_from_str(csv, &ReadTableOpts::default()).unwrap();
        write_table_csv(&path_s, &t, ',').unwrap();
        let back = std::fs::read_to_string(&path).unwrap();
        let t2 = read_table_from_str(&back, &ReadTableOpts::default()).unwrap();
        assert_eq!(t2.names, t.names);
        assert_eq!(t2.height(), 2);
        let _ = std::fs::remove_file(&path);
    }
}
