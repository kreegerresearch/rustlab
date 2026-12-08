//! UDP receive builtins (`udpport` subset), using only `std::net`.
//!
//! MATLAB-inspired API (documented subset):
//!
//! | rustlab | MATLAB |
//! |---|---|
//! | `u = udpport(port)` | `udpport("LocalPort", port)` |
//! | `u = udpport(..., "Address", addr)` | `LocalHost` |
//! | `u = udpport(..., "Timeout", sec)` | `Timeout` |
//! | `data = read(u)` / `read(u, "double")` | `read(u, …, "double")` — text packet |
//! | `data = read(u, "binary")` | packed IEEE-754 `f64` packet |
//! | `s = readline(u)` | `readline(u)` |
//! | `configureTerminator(u, "LF")` | same |
//! | `flush(u)` | `flush(u, "input")` |
//! | `clear u` (Drop) | `clear u` |
//!
//! **Bind default:** `127.0.0.1`. Binding all interfaces requires an explicit
//! `"Address", "0.0.0.0"` (or `"::"`).
//!
//! **Text packet format:** one UDP datagram, UTF-8, whitespace-separated
//! real numbers (also accepts `a+bi` complex cells). Timeout → empty vector.
//!
//! **Binary packet format:** contiguous IEEE-754 `f64` values in the
//! configured byte order (default little-endian). Trailing bytes that do
//! not fill a full `f64` are ignored. Timeout → empty vector.

use super::value::Value;
use crate::error::ScriptError;
use ndarray::Array1;
use num_complex::Complex;
use rustlab_core::C64;
use std::io::{self, ErrorKind};
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DEFAULT_TIMEOUT_SECS: f64 = 1.0;
const MAX_DATAGRAM: usize = 65535;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Little,
    Big,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Terminator {
    Lf,
    Cr,
    CrLf,
    Custom(String),
}

impl Terminator {
    fn as_str(&self) -> &str {
        match self {
            Terminator::Lf => "\n",
            Terminator::Cr => "\r",
            Terminator::CrLf => "\r\n",
            Terminator::Custom(s) => s.as_str(),
        }
    }
}

/// Interior of [`Value::UdpPort`].
#[derive(Debug)]
pub struct UdpPortState {
    socket: Option<UdpSocket>,
    timeout: Duration,
    terminator: Terminator,
    byte_order: ByteOrder,
    local_host: String,
    local_port: u16,
}

impl UdpPortState {
    fn ensure_open(&self) -> Result<&UdpSocket, ScriptError> {
        self.socket.as_ref().ok_or_else(|| {
            ScriptError::runtime("udpport: socket is closed".to_string())
        })
    }

    fn recv_datagram(&self) -> Result<Option<Vec<u8>>, ScriptError> {
        let sock = self.ensure_open()?;
        let mut buf = vec![0u8; MAX_DATAGRAM];
        match sock.recv_from(&mut buf) {
            Ok((n, _)) => {
                buf.truncate(n);
                Ok(Some(buf))
            }
            Err(e) if is_timeout(&e) => Ok(None),
            Err(e) => Err(ScriptError::runtime(format!("udpport read: {e}"))),
        }
    }
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    ) || e.raw_os_error() == Some(110) // Linux ETIMEDOUT
        || e.raw_os_error() == Some(35) // macOS EAGAIN sometimes reported oddly
}

/// Shared handle stored in [`Value::UdpPort`].
pub type UdpPortHandle = Arc<Mutex<UdpPortState>>;

fn lock(handle: &UdpPortHandle) -> Result<std::sync::MutexGuard<'_, UdpPortState>, ScriptError> {
    handle
        .lock()
        .map_err(|_| ScriptError::runtime("udpport: lock poisoned".to_string()))
}

fn parse_address(s: &str) -> Result<String, ScriptError> {
    let t = s.trim();
    if t.is_empty() {
        return Err(ScriptError::runtime(
            "udpport: Address must be a non-empty host (default 127.0.0.1; use 0.0.0.0 for all interfaces)"
                .to_string(),
        ));
    }
    Ok(t.to_string())
}

struct OpenOpts {
    port: Option<u16>,
    address: String,
    timeout: f64,
    byte_order: ByteOrder,
}

impl Default for OpenOpts {
    fn default() -> Self {
        Self {
            port: None,
            address: "127.0.0.1".to_string(),
            timeout: DEFAULT_TIMEOUT_SECS,
            byte_order: ByteOrder::Little,
        }
    }
}

fn parse_open_args(args: &[Value]) -> Result<OpenOpts, ScriptError> {
    let mut opts = OpenOpts::default();
    let mut i = 0;
    // Leading positional: udpport(port) or udpport("IPV4", ...)
    if let Some(first) = args.first() {
        if let Ok(p) = first.to_usize() {
            if p > u16::MAX as usize {
                return Err(ScriptError::runtime(format!(
                    "udpport: port {p} out of range"
                )));
            }
            opts.port = Some(p as u16);
            i = 1;
        } else if let Ok(s) = first.to_str() {
            if s.eq_ignore_ascii_case("IPV4") || s.eq_ignore_ascii_case("IPV6") {
                // Accepted for MATLAB familiarity; only IPV4 is implemented.
                if s.eq_ignore_ascii_case("IPV6") {
                    return Err(ScriptError::runtime(
                        "udpport: IPV6 is not implemented; use IPV4".to_string(),
                    ));
                }
                i = 1;
            }
        }
    }
    let rest = &args[i..];
    if rest.len() % 2 != 0 {
        return Err(ScriptError::runtime(
            "udpport: options must be name-value pairs".to_string(),
        ));
    }
    for chunk in rest.chunks(2) {
        let key = chunk[0]
            .to_str()
            .map_err(ScriptError::type_err)?
            .to_ascii_lowercase();
        match key.as_str() {
            "localport" | "port" => {
                let p = chunk[1].to_usize().map_err(ScriptError::type_err)?;
                if p > u16::MAX as usize {
                    return Err(ScriptError::runtime(format!(
                        "udpport: port {p} out of range"
                    )));
                }
                opts.port = Some(p as u16);
            }
            "address" | "localhost" => {
                let s = chunk[1].to_str().map_err(ScriptError::type_err)?;
                opts.address = parse_address(&s)?;
            }
            "timeout" => {
                let t = chunk[1].to_scalar().map_err(ScriptError::type_err)?;
                if !t.is_finite() || t < 0.0 {
                    return Err(ScriptError::runtime(
                        "udpport: Timeout must be a non-negative finite number of seconds"
                            .to_string(),
                    ));
                }
                opts.timeout = t;
            }
            "byteorder" => {
                let s = chunk[1].to_str().map_err(ScriptError::type_err)?;
                opts.byte_order = match s.to_ascii_lowercase().as_str() {
                    "little-endian" | "littleendian" | "le" => ByteOrder::Little,
                    "big-endian" | "bigendian" | "be" => ByteOrder::Big,
                    other => {
                        return Err(ScriptError::runtime(format!(
                            "udpport: ByteOrder must be \"little-endian\" or \"big-endian\", got '{other}'"
                        )));
                    }
                };
            }
            other => {
                return Err(ScriptError::runtime(format!(
                    "udpport: unknown option '{other}'"
                )));
            }
        }
    }
    if opts.port.is_none() {
        return Err(ScriptError::runtime(
            "udpport: LocalPort is required (e.g. udpport(25000) or udpport(\"LocalPort\", 25000))"
                .to_string(),
        ));
    }
    Ok(opts)
}

/// `udpport(port)` / `udpport("LocalPort", port, ...)`
pub fn builtin_udpport(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count_range(
            "udpport".to_string(),
            1,
            usize::MAX,
            0,
        ));
    }
    let opts = parse_open_args(&args)?;
    let port = opts.port.unwrap();
    let addr_str = format!("{}:{}", opts.address, port);
    let sock = UdpSocket::bind(&addr_str).map_err(|e| {
        ScriptError::runtime(format!("udpport: bind {addr_str} failed: {e}"))
    })?;
    let timeout = if opts.timeout == 0.0 {
        None
    } else {
        Some(Duration::from_secs_f64(opts.timeout))
    };
    sock.set_read_timeout(timeout)
        .map_err(|e| ScriptError::runtime(format!("udpport: set timeout: {e}")))?;
    let local = sock
        .local_addr()
        .map_err(|e| ScriptError::runtime(format!("udpport: local_addr: {e}")))?;
    let state = UdpPortState {
        socket: Some(sock),
        timeout: timeout.unwrap_or(Duration::ZERO),
        terminator: Terminator::Lf,
        byte_order: opts.byte_order,
        local_host: match local {
            SocketAddr::V4(a) => a.ip().to_string(),
            SocketAddr::V6(a) => a.ip().to_string(),
        },
        local_port: local.port(),
    };
    Ok(Value::UdpPort(Arc::new(Mutex::new(state))))
}

fn require_udp(args: &[Value], name: &str) -> Result<UdpPortHandle, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count_range(
            name.to_string(),
            1,
            usize::MAX,
            0,
        ));
    }
    match &args[0] {
        Value::UdpPort(h) => Ok(Arc::clone(h)),
        other => Err(ScriptError::type_err(format!(
            "{name}: first argument must be a udpport handle, got {}",
            other.type_name()
        ))),
    }
}

fn parse_text_packet(bytes: &[u8]) -> Result<Vec<C64>, ScriptError> {
    let s = std::str::from_utf8(bytes).map_err(|e| {
        ScriptError::runtime(format!("read: datagram is not valid UTF-8 ({e})"))
    })?;
    let mut out = Vec::new();
    for tok in s.split_whitespace() {
        out.push(parse_token(tok)?);
    }
    Ok(out)
}

fn parse_token(s: &str) -> Result<C64, ScriptError> {
    let s = s.trim();
    if !s.ends_with('i') && !s.ends_with('j') {
        let f: f64 = s.parse().map_err(|_| {
            ScriptError::runtime(format!("read: cannot parse '{s}' as a number"))
        })?;
        return Ok(Complex::new(f, 0.0));
    }
    let body = &s[..s.len() - 1];
    let bytes = body.as_bytes();
    let split = (1..bytes.len())
        .rev()
        .find(|&i| (bytes[i] == b'+' || bytes[i] == b'-') && !matches!(bytes[i - 1], b'e' | b'E'));
    if let Some(i) = split {
        let re: f64 = body[..i].parse().map_err(|_| {
            ScriptError::runtime(format!("read: invalid real part in '{s}'"))
        })?;
        let im: f64 = match &body[i..] {
            "+" => 1.0,
            "-" => -1.0,
            t => t.parse().map_err(|_| {
                ScriptError::runtime(format!("read: invalid imaginary part in '{s}'"))
            })?,
        };
        Ok(Complex::new(re, im))
    } else {
        let im: f64 = match body {
            "" | "+" => 1.0,
            "-" => -1.0,
            t => t.parse().map_err(|_| {
                ScriptError::runtime(format!("read: cannot parse imaginary in '{s}'"))
            })?,
        };
        Ok(Complex::new(0.0, im))
    }
}

fn parse_binary_packet(bytes: &[u8], order: ByteOrder) -> Vec<C64> {
    let n = bytes.len() / 8;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let chunk: [u8; 8] = bytes[i * 8..i * 8 + 8].try_into().unwrap();
        let bits = match order {
            ByteOrder::Little => u64::from_le_bytes(chunk),
            ByteOrder::Big => u64::from_be_bytes(chunk),
        };
        out.push(Complex::new(f64::from_bits(bits), 0.0));
    }
    out
}

fn empty_vector() -> Value {
    Value::Vector(Array1::zeros(0).into())
}

fn vector_from(vals: Vec<C64>) -> Value {
    Value::Vector(Array1::from_vec(vals).into())
}

/// `read(u)` / `read(u, "double"|"binary"|"string")` / `read(u, count)`
///
/// Only accepts a [`Value::UdpPort`] handle today (file `read` is not
/// implemented). Timeout returns an empty vector / empty string.
pub fn builtin_udp_read(args: Vec<Value>) -> Result<Value, ScriptError> {
    let handle = require_udp(&args, "read")?;
    if args.len() > 2 {
        return Err(ScriptError::arg_count_range(
            "read".to_string(),
            1,
            2,
            args.len(),
        ));
    }
    if args.len() == 1 {
        return read_with_mode(&handle, "double");
    }
    if let Ok(s) = args[1].to_str() {
        return read_with_mode(&handle, &s);
    }
    // MATLAB `read(u, count)` — one datagram, truncated to `count` values.
    let n = args[1].to_usize().map_err(|_| {
        ScriptError::type_err(
            "read: second argument must be a datatype string or a count".to_string(),
        )
    })?;
    let state = lock(&handle)?;
    let Some(buf) = state.recv_datagram()? else {
        return Ok(empty_vector());
    };
    let mut vals = parse_text_packet(&buf)?;
    if vals.len() > n {
        vals.truncate(n);
    }
    Ok(vector_from(vals))
}

fn read_with_mode(handle: &UdpPortHandle, mode: &str) -> Result<Value, ScriptError> {
    let state = lock(handle)?;
    let Some(buf) = state.recv_datagram()? else {
        return Ok(match mode.to_ascii_lowercase().as_str() {
            "string" => Value::Str(String::new()),
            "uint8" => empty_vector(),
            _ => empty_vector(),
        });
    };
    match mode.to_ascii_lowercase().as_str() {
        "double" | "text" => Ok(vector_from(parse_text_packet(&buf)?)),
        "binary" | "float64" => Ok(vector_from(parse_binary_packet(&buf, state.byte_order))),
        "string" => {
            let s = String::from_utf8_lossy(&buf).into_owned();
            Ok(Value::Str(s))
        }
        "uint8" => {
            let vals: Vec<C64> = buf
                .iter()
                .map(|&b| Complex::new(b as f64, 0.0))
                .collect();
            Ok(vector_from(vals))
        }
        other => Err(ScriptError::runtime(format!(
            "read: datatype must be \"double\", \"binary\", or \"string\", got '{other}'"
        ))),
    }
}

/// `readline(u)` — one datagram as text, truncated at the configured terminator.
pub fn builtin_udp_readline(args: Vec<Value>) -> Result<Value, ScriptError> {
    let handle = require_udp(&args, "readline")?;
    if args.len() != 1 {
        return Err(ScriptError::arg_count("readline".to_string(), 1, args.len()));
    }
    let state = lock(&handle)?;
    let Some(buf) = state.recv_datagram()? else {
        return Ok(Value::Str(String::new()));
    };
    let s = String::from_utf8_lossy(&buf);
    let term = state.terminator.as_str();
    let line = if term.is_empty() {
        s.into_owned()
    } else if let Some(i) = s.find(term) {
        s[..i].to_string()
    } else {
        s.trim_end_matches(['\r', '\n']).to_string()
    };
    Ok(Value::Str(line))
}

/// `configureTerminator(u, "LF"|"CR"|"CR/LF"|string)`
pub fn builtin_configure_terminator(args: Vec<Value>) -> Result<Value, ScriptError> {
    let handle = require_udp(&args, "configureTerminator")?;
    if args.len() != 2 {
        return Err(ScriptError::arg_count(
            "configureTerminator".to_string(),
            2,
            args.len(),
        ));
    }
    let spec = args[1].to_str().map_err(ScriptError::type_err)?;
    let term = match spec.as_str() {
        "LF" | "lf" | "\n" => Terminator::Lf,
        "CR" | "cr" | "\r" => Terminator::Cr,
        "CR/LF" | "CRLF" | "cr/lf" | "crlf" | "\r\n" => Terminator::CrLf,
        other => Terminator::Custom(other.to_string()),
    };
    lock(&handle)?.terminator = term;
    Ok(Value::None)
}

/// `flush(u)` — drain pending input datagrams (non-blocking sweep).
pub fn builtin_udp_flush(args: Vec<Value>) -> Result<Value, ScriptError> {
    let handle = require_udp(&args, "flush")?;
    if args.len() > 2 {
        return Err(ScriptError::arg_count_range(
            "flush".to_string(),
            1,
            2,
            args.len(),
        ));
    }
    if args.len() == 2 {
        let which = args[1].to_str().map_err(ScriptError::type_err)?;
        if !which.eq_ignore_ascii_case("input") && !which.eq_ignore_ascii_case("output") {
            return Err(ScriptError::runtime(format!(
                "flush: expected \"input\" or \"output\", got '{which}'"
            )));
        }
        // Output flush is a no-op for UDP.
        if which.eq_ignore_ascii_case("output") {
            return Ok(Value::None);
        }
    }
    let state = lock(&handle)?;
    let sock = state.ensure_open()?;
    // Temporarily non-blocking drain.
    let _ = sock.set_nonblocking(true);
    let mut buf = [0u8; MAX_DATAGRAM];
    loop {
        match sock.recv_from(&mut buf) {
            Ok(_) => continue,
            Err(e) if is_timeout(&e) || e.kind() == ErrorKind::WouldBlock => break,
            Err(e) => {
                let _ = sock.set_nonblocking(false);
                let _ = sock.set_read_timeout(if state.timeout.is_zero() {
                    None
                } else {
                    Some(state.timeout)
                });
                return Err(ScriptError::runtime(format!("flush: {e}")));
            }
        }
    }
    let _ = sock.set_nonblocking(false);
    let _ = sock.set_read_timeout(if state.timeout.is_zero() {
        None
    } else {
        Some(state.timeout)
    });
    Ok(Value::None)
}

/// Explicit close (optional; `clear u` / Drop also closes when the last
/// handle is dropped).
pub fn builtin_udpclose(args: Vec<Value>) -> Result<Value, ScriptError> {
    let handle = require_udp(&args, "udpclose")?;
    if args.len() != 1 {
        return Err(ScriptError::arg_count("udpclose".to_string(), 1, args.len()));
    }
    lock(&handle)?.socket = None;
    Ok(Value::None)
}

/// Display helper used by [`Value`]'s `Display`.
pub fn format_udp_port(state: &UdpPortState) -> String {
    if state.socket.is_some() {
        format!(
            "<udpport {}:{} timeout={:.3}s>",
            state.local_host,
            state.local_port,
            state.timeout.as_secs_f64()
        )
    } else {
        format!(
            "<udpport {}:{} closed>",
            state.local_host, state.local_port
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::UdpSocket;
    use std::thread;
    use std::time::Duration;

    fn open_receiver() -> (Value, u16) {
        let v = builtin_udpport(vec![
            Value::Scalar(0.0), // port 0 → ephemeral
            Value::Str("Timeout".into()),
            Value::Scalar(0.5),
        ])
        .unwrap();
        let port = match &v {
            Value::UdpPort(h) => h.lock().unwrap().local_port,
            _ => panic!("expected UdpPort"),
        };
        (v, port)
    }

    fn send_to(port: u16, payload: &[u8]) {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.send_to(payload, ("127.0.0.1", port)).unwrap();
        // Tiny pause so the datagram is queued before the receiver reads.
        thread::sleep(Duration::from_millis(20));
    }

    #[test]
    fn text_roundtrip_loopback() {
        let (u, port) = open_receiver();
        send_to(port, b"1.5 2.5 3.5");
        let data = builtin_udp_read(vec![u.clone()]).unwrap();
        let v = data.to_cvector().unwrap();
        assert_eq!(v.len(), 3);
        assert!((v[0].re - 1.5).abs() < 1e-12);
        assert!((v[2].re - 3.5).abs() < 1e-12);
        let _ = builtin_udpclose(vec![u]);
    }

    #[test]
    fn binary_float_roundtrip() {
        let (u, port) = open_receiver();
        let mut bytes = Vec::new();
        for x in [1.0f64, -2.5, 3.25] {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        send_to(port, &bytes);
        let data = builtin_udp_read(vec![u.clone(), Value::Str("binary".into())]).unwrap();
        let v = data.to_cvector().unwrap();
        assert_eq!(v.len(), 3);
        assert!((v[1].re + 2.5).abs() < 1e-12);
        let _ = builtin_udpclose(vec![u]);
    }

    #[test]
    fn timeout_returns_empty() {
        let (u, _port) = open_receiver();
        // Re-open with a short timeout already set; just read with nothing sent.
        let data = builtin_udp_read(vec![u.clone()]).unwrap();
        let v = data.to_cvector().unwrap();
        assert_eq!(v.len(), 0);
        let _ = builtin_udpclose(vec![u]);
    }

    #[test]
    fn default_bind_is_loopback() {
        let (u, _port) = open_receiver();
        match &u {
            Value::UdpPort(h) => {
                assert_eq!(h.lock().unwrap().local_host, "127.0.0.1");
            }
            _ => panic!("expected UdpPort"),
        }
        let _ = builtin_udpclose(vec![u]);
    }

    #[test]
    fn readline_strips_terminator() {
        let (u, port) = open_receiver();
        let _ = builtin_configure_terminator(vec![
            u.clone(),
            Value::Str("LF".into()),
        ]);
        send_to(port, b"hello\n");
        let s = builtin_udp_readline(vec![u.clone()]).unwrap();
        assert_eq!(s.to_str().unwrap(), "hello");
        let _ = builtin_udpclose(vec![u]);
    }

    #[test]
    fn all_interfaces_requires_explicit_address() {
        // Just check the option is accepted; binding 0.0.0.0:0 should work.
        let v = builtin_udpport(vec![
            Value::Scalar(0.0),
            Value::Str("Address".into()),
            Value::Str("0.0.0.0".into()),
            Value::Str("Timeout".into()),
            Value::Scalar(0.2),
        ])
        .unwrap();
        match &v {
            Value::UdpPort(h) => assert_eq!(h.lock().unwrap().local_host, "0.0.0.0"),
            _ => panic!("expected UdpPort"),
        }
        let _ = builtin_udpclose(vec![v]);
    }
}
