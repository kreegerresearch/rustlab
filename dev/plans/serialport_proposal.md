# Serial port proposal (not implemented)

Status: **proposal only** — no crate added, no builtins shipped.
For Michael to decide before any implementation.

## Recommendation

Use the pure-Rust crate **`serialport`** (crates.io: `serialport`, MIT/Apache-2.0)
as the I/O backend. It is the de-facto cross-platform choice for USB/UART
serial in Rust and mirrors the capability set of MATLAB's `serialport`.

## Footprint (approximate, for a future trade-off study)

| Item | Estimate |
|------|----------|
| Direct dependency | `serialport` (current line is 4.x) |
| Transitive deps | ~5–15 (platform backends: `nix` on Unix, WinAPI on Windows; no C/Fortran FFI in the common path) |
| Compiled size impact | Likely tens to low hundreds of KB of text in a release `rustlab` binary (measure with `cargo bloat` / before-after `strip`ed size if approved) |
| License | MIT OR Apache-2.0 (compatible with rustlab) |

This would need a written trade-off study under Workflow Rule 10 before landing,
because serial I/O is infrastructure-adjacent but becomes a script-visible
builtin surface.

## Platform support

| Platform | Support via `serialport` |
|----------|--------------------------|
| Linux | Yes (`/dev/ttyUSB*`, `/dev/ttyACM*`, etc.) |
| macOS | Yes (`/dev/cu.*`) |
| Windows | Yes (`COM*`) |
| Raspberry Pi (Linux ARM) | Yes — same Linux backend; typical classroom robot target |

No extra system libraries beyond what the OS already provides for TTY devices.

## MATLAB-compatible API sketch (v1 subset)

Mirror `udpport`'s style so robot scripts look familiar:

```
s = serialport("/dev/ttyUSB0", 115200)          % path + baud
s = serialport(port, baud, "Timeout", 0.1)
s = serialport(port, baud, "DataBits", 8, "Parity", "none", "StopBits", 1)

configureTerminator(s, "LF")
data = read(s, count, "uint8"|"string"|"double")
line = readline(s)
write(s, data)                                   % uint8 vector or string
flush(s) / flush(s, "input"|"output")
serialclose(s)                                   % or clear s
```

Dispatch `read` / `readline` / `flush` / `configureTerminator` on handle
type (`udpport` vs `serialport`), matching the UDP subset already shipped.

### Explicit non-goals for a first slice

- No `configureCallback` / async event loops (same as UDP v1).
- No Bluetooth SPP helpers beyond “open the OS device path”.
- No new dependencies other than `serialport` (and its transitive tree).

## Alternatives considered

| Option | Why not (for now) |
|--------|-------------------|
| Hand-roll `termios` / Win32 | Large platform matrix; reinventing what `serialport` already covers |
| `tokio-serial` | Pulls async runtime — heavier than rustlab’s sync script model |
| Shell out to `cu`/`screen` | Fragile, not script-embeddable, jail/security issues |

## Decision needed

1. Approve adding `serialport` (with a Rule-10 trade-off note), or defer.
2. If approved: ship behind the same help category as UDP (`language` / Data I/O),
   with loopback/`pty` tests where the OS allows, and no CI notebook that
   opens a real UART.
