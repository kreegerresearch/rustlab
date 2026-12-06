//! Wire protocol for rustlab ↔ rustlab-viewer IPC.
//!
//! Messages are length-prefixed msgpack: `[u32 BE length][msgpack bytes]`.
//! Incoming frames larger than [`MAX_MSG_LEN`] are rejected without allocating
//! the payload (OOM guard).

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;

/// Hard cap on a single framed IPC message (32 MiB). Large enough for a
/// dense heatmap RGBA panel; small enough that a malicious peer cannot
/// force a multi-GB allocation with a forged length prefix.
///
/// [`write_msg`] refuses to send a larger payload, and [`read_msg`]
/// rejects a larger declared length before allocating it. A line of
/// 1e8 `f64` pairs is about 1.7 GiB of msgpack, so the plot path reduces
/// it to a min/max envelope before it ever reaches this limit.
pub const MAX_MSG_LEN: u32 = 32 * 1024 * 1024;

// ─── Wire types ─────────────────────────────────────────────────────────────

/// Message sent from rustlab (client) to rustlab-viewer (server).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ViewerMsg {
    /// Create or resize a figure window.
    FigureOpen {
        id: u32,
        rows: u16,
        cols: u16,
        title: String,
    },
    /// Replace all series data in one panel (0-based).
    PanelUpdate {
        fig_id: u32,
        panel: u16,
        series: Vec<WireSeries>,
    },
    /// Set axis labels and title for a panel.
    PanelLabels {
        fig_id: u32,
        panel: u16,
        title: String,
        xlabel: String,
        ylabel: String,
    },
    /// Set fixed axis limits for a panel.
    PanelLimits {
        fig_id: u32,
        panel: u16,
        xlim: (Option<f64>, Option<f64>),
        ylim: (Option<f64>, Option<f64>),
    },
    /// Lock or release the visual aspect ratio (1:1 when `equal`).
    PanelAxisEqual {
        fig_id: u32,
        panel: u16,
        equal: bool,
    },
    /// Replace heatmap data in one panel (0-based).
    PanelHeatmap {
        fig_id: u32,
        panel: u16,
        heatmap: WireHeatmap,
    },
    /// Replace 3D surface data in one panel (0-based).
    PanelSurface {
        fig_id: u32,
        panel: u16,
        surface: WireSurface,
    },
    /// Request a redraw of all panels in a figure.
    Redraw { fig_id: u32 },
    /// Close a figure window.
    Close { fig_id: u32 },
    /// Close all figures (sent on new `viewer on` connection).
    Reset,
    /// Keepalive ping.
    Ping,
    /// Draw one panel (0-based) as a chart without Cartesian axes — a Smith
    /// chart: hide the axes and the rectangular grid and draw `texts`. A
    /// [`ViewerMsg::PanelUpdate`] for the panel resets this, so it is sent
    /// after the series. Older viewers do not know this message; it is only
    /// sent for Smith charts.
    PanelDecor {
        fig_id: u32,
        panel: u16,
        hide_axes: bool,
        texts: Vec<WireText>,
    },
}

/// A text label in data coordinates.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireText {
    pub x: f64,
    pub y: f64,
    /// Screen offset from `(x, y)` in points; `dy > 0` is up.
    pub dx: f32,
    pub dy: f32,
    /// Which side of the text box sits at the anchor: −1 left / bottom,
    /// 0 centre, 1 right / top.
    pub h: i8,
    pub v: i8,
    pub text: String,
    pub color: WireColor,
    pub size: f32,
}

/// Response from rustlab-viewer back to rustlab.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum ViewerReply {
    Ok,
    Error(String),
    Pong,
}

/// A single data series on the wire.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WireSeries {
    pub label: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub color: WireColor,
    pub style: WireLineStyle,
    pub kind: WirePlotKind,
    /// Categorical x-axis tick labels (e.g. for bar charts with string categories).
    #[serde(default)]
    pub x_labels: Option<Vec<String>>,
    /// Lower vertical error lengths (`y − neg`). Absent / empty = no whiskers.
    #[serde(default)]
    pub y_err_neg: Option<Vec<f64>>,
    /// Upper vertical error lengths (`y + pos`).
    #[serde(default)]
    pub y_err_pos: Option<Vec<f64>>,
    /// When `kind` is [`WirePlotKind::Line`], also draw point markers
    /// (MATLAB `'-o'`). Default false for wire compatibility with older
    /// viewers. Ignored for kinds that already draw marks.
    #[serde(default)]
    pub markers: bool,
}

/// Color on the wire.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum WireColor {
    Named(String),
    Rgb(u8, u8, u8),
}

/// Line style on the wire.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum WireLineStyle {
    Solid,
    Dashed,
}

/// Plot kind on the wire.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum WirePlotKind {
    Line,
    Stem,
    Bar,
    Scatter,
    ErrorBar,
}

/// Pre-rendered heatmap image on the wire.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WireHeatmap {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// RGBA pixel data, row-major, 4 bytes per pixel.
    pub rgba: Vec<u8>,
    /// Hint for the viewer: when true, sample with linear filtering so
    /// upscaling under zoom looks smooth (used for pre-rendered figure
    /// overlays — quiver, streamlines, contour). When false, the viewer
    /// uses nearest-neighbour filtering to preserve cell boundaries on
    /// raw data heatmaps. Defaults to false for backward compatibility.
    #[serde(default)]
    pub smooth: bool,
    /// Data-coordinate extent for the x-axis: `Some((x_lo, x_hi))`
    /// places the texture's left edge at plot-x = x_lo and its right
    /// edge at x_hi so the viewer's tick labels read in user units
    /// (e.g. seconds for a spectrogram). `None` falls back to pixel-
    /// index extents `[0, width]`.
    #[serde(default)]
    pub x_extent: Option<(f64, f64)>,
    /// Data-coordinate extent for the y-axis: same shape as `x_extent`.
    /// For a spectrogram this should be `Some((0.0, fs / 2.0))` so the
    /// viewer's y-axis ticks read in Hz.
    #[serde(default)]
    pub y_extent: Option<(f64, f64)>,
    /// Colormap value-range floor used by the sender's RGBA renderer.
    /// `Some(v)` lets the viewer draw a matching colorbar legend.
    /// `None` means the renderer auto-scaled from data; the viewer
    /// then has no canonical scale to label and skips the legend.
    #[serde(default)]
    pub value_min: Option<f64>,
    /// Colormap value-range ceiling. See `value_min`.
    #[serde(default)]
    pub value_max: Option<f64>,
    /// Colormap name (e.g. "viridis", "jet", "hot", "gray"). Empty
    /// string means "default" — the viewer falls back to viridis when
    /// it needs to render a colorbar gradient.
    #[serde(default)]
    pub colorscale: String,
}

/// Raw 3D surface grid on the wire. The viewer handles projection/shading
/// so the user can rotate, tilt, and zoom interactively.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WireSurface {
    pub nrows: u32,
    pub ncols: u32,
    /// X coordinates, length = ncols.
    pub x: Vec<f64>,
    /// Y coordinates, length = nrows.
    pub y: Vec<f64>,
    /// Row-major z values, length = nrows * ncols.
    pub z: Vec<f64>,
    /// Colorscale name: "viridis" (default), "jet", "hot", "gray".
    pub colorscale: String,
}

// ─── Framing helpers ────────────────────────────────────────────────────────

/// Encode `msg` to msgpack.
///
/// Returns [`std::io::ErrorKind::InvalidData`] when the payload is longer
/// than [`MAX_MSG_LEN`]. Nothing is written.
pub fn encoded_payload<T: Serialize>(msg: &T) -> std::io::Result<Vec<u8>> {
    let payload = rmp_serde::to_vec(msg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if payload.len() > MAX_MSG_LEN as usize {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "IPC frame length {} exceeds maximum {MAX_MSG_LEN} bytes",
                payload.len()
            ),
        ));
    }
    Ok(payload)
}

/// Write an already-encoded payload as a length-prefixed frame.
///
/// Returns [`std::io::ErrorKind::InvalidData`] and writes nothing when
/// `payload` is longer than [`MAX_MSG_LEN`]. The length prefix is a
/// `u32`, so an unchecked cast would also wrap a multi-gigabyte payload
/// and make the peer allocate the wrong buffer.
pub fn write_frame<W: Write>(w: &mut W, payload: &[u8]) -> std::io::Result<()> {
    if payload.len() > MAX_MSG_LEN as usize {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "IPC frame length {} exceeds maximum {MAX_MSG_LEN} bytes",
                payload.len()
            ),
        ));
    }
    let len = payload.len() as u32;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

/// Write a length-prefixed msgpack message.
///
/// Returns [`std::io::ErrorKind::InvalidData`] and writes nothing when the
/// encoded payload is longer than [`MAX_MSG_LEN`].
pub fn write_msg<W: Write, T: Serialize>(w: &mut W, msg: &T) -> std::io::Result<()> {
    let payload = encoded_payload(msg)?;
    write_frame(w, &payload)
}

/// Read a length-prefixed msgpack message.  Returns `None` on clean EOF.
/// Rejects frames whose declared length exceeds [`MAX_MSG_LEN`].
pub fn read_msg<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> std::io::Result<Option<T>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_be_bytes(len_buf);
    if len > MAX_MSG_LEN {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("IPC frame length {len} exceeds maximum {MAX_MSG_LEN} bytes"),
        ));
    }
    let len = len as usize;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    let msg = rmp_serde::from_slice(&buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    Ok(Some(msg))
}

// ─── Socket path ────────────────────────────────────────────────────────────

/// Default Unix socket path for the viewer.
///
/// Precedence: `$RUSTLAB_VIEWER_SOCK` > `/tmp/rustlab-viewer-{uid}.sock`
pub fn default_socket_path() -> PathBuf {
    if let Ok(p) = std::env::var("RUSTLAB_VIEWER_SOCK") {
        return PathBuf::from(p);
    }
    #[cfg(unix)]
    {
        let uid = unsafe { libc::getuid() };
        PathBuf::from(format!("/tmp/rustlab-viewer-{}.sock", uid))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from("/tmp/rustlab-viewer.sock")
    }
}

/// Socket path for a named viewer session.
///
/// Returns `/tmp/rustlab-viewer-{uid}-{name}.sock` (Unix) or
/// `/tmp/rustlab-viewer-{name}.sock` (non-Unix).
pub fn socket_path_for_name(name: &str) -> PathBuf {
    #[cfg(unix)]
    {
        let uid = unsafe { libc::getuid() };
        PathBuf::from(format!("/tmp/rustlab-viewer-{}-{}.sock", uid, name))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(format!("/tmp/rustlab-viewer-{}.sock", name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_panel_decor() {
        let text = WireText {
            x: 0.0,
            y: 1.0,
            dx: 0.0,
            dy: 4.0,
            h: 0,
            v: -1,
            text: "+j1.0".into(),
            color: WireColor::Rgb(200, 200, 200),
            size: 11.0,
        };
        let msg = ViewerMsg::PanelDecor {
            fig_id: 3,
            panel: 1,
            hide_axes: true,
            texts: vec![text.clone()],
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let decoded: Option<ViewerMsg> = read_msg(&mut std::io::Cursor::new(&buf)).unwrap();
        match decoded.expect("should decode") {
            ViewerMsg::PanelDecor {
                fig_id,
                panel,
                hide_axes,
                texts,
            } => {
                assert_eq!((fig_id, panel, hide_axes), (3, 1, true));
                assert_eq!(texts, vec![text]);
            }
            other => panic!("wrong variant {other:?}"),
        }
    }

    #[test]
    fn round_trip_viewer_msg() {
        let msg = ViewerMsg::PanelUpdate {
            fig_id: 1,
            panel: 0,
            series: vec![WireSeries {
                label: "test".into(),
                x: vec![1.0, 2.0, 3.0],
                y: vec![4.0, 5.0, 6.0],
                color: WireColor::Named("cyan".into()),
                style: WireLineStyle::Solid,
                kind: WirePlotKind::Line,
                x_labels: None,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            }],
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: Option<ViewerMsg> = read_msg(&mut cursor).unwrap();
        let decoded = decoded.expect("should decode");
        match decoded {
            ViewerMsg::PanelUpdate {
                fig_id,
                panel,
                series,
            } => {
                assert_eq!(fig_id, 1);
                assert_eq!(panel, 0);
                assert_eq!(series.len(), 1);
                assert_eq!(series[0].x, vec![1.0, 2.0, 3.0]);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_reply() {
        let msg = ViewerReply::Error("test error".into());
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: Option<ViewerReply> = read_msg(&mut cursor).unwrap();
        match decoded.unwrap() {
            ViewerReply::Error(s) => assert_eq!(s, "test error"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn eof_returns_none() {
        let buf: Vec<u8> = vec![];
        let mut cursor = std::io::Cursor::new(&buf);
        let result: Option<ViewerMsg> = read_msg(&mut cursor).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn round_trip_series_with_x_labels() {
        let msg = ViewerMsg::PanelUpdate {
            fig_id: 42,
            panel: 0,
            series: vec![WireSeries {
                label: "sales".into(),
                x: vec![0.0, 1.0, 2.0],
                y: vec![100.0, 200.0, 150.0],
                color: WireColor::Named("blue".into()),
                style: WireLineStyle::Solid,
                kind: WirePlotKind::Bar,
                x_labels: Some(vec!["Jan".into(), "Feb".into(), "Mar".into()]),
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            }],
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelUpdate { series, .. } => {
                assert_eq!(
                    series[0].x_labels,
                    Some(vec!["Jan".into(), "Feb".into(), "Mar".into()])
                );
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn x_labels_default_none_for_backwards_compat() {
        // Serialize without x_labels, verify it deserializes as None
        let msg = ViewerMsg::PanelUpdate {
            fig_id: 1,
            panel: 0,
            series: vec![WireSeries {
                label: "test".into(),
                x: vec![1.0],
                y: vec![2.0],
                color: WireColor::Named("red".into()),
                style: WireLineStyle::Solid,
                kind: WirePlotKind::Line,
                x_labels: None,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            }],
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelUpdate { series, .. } => {
                assert_eq!(series[0].x_labels, None);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn socket_path_for_name_contains_name() {
        let path = socket_path_for_name("work");
        let path_str = path.to_string_lossy();
        assert!(
            path_str.contains("work"),
            "path should contain session name: {}",
            path_str
        );
        assert!(
            path_str.ends_with(".sock"),
            "path should end with .sock: {}",
            path_str
        );
    }

    #[test]
    fn socket_path_for_name_differs_from_default() {
        let default = default_socket_path();
        let named = socket_path_for_name("test");
        assert_ne!(default, named);
    }

    #[test]
    fn different_names_get_different_paths() {
        let a = socket_path_for_name("alpha");
        let b = socket_path_for_name("beta");
        assert_ne!(a, b);
    }

    #[test]
    fn round_trip_heatmap() {
        let msg = ViewerMsg::PanelHeatmap {
            fig_id: 5,
            panel: 0,
            heatmap: WireHeatmap {
                width: 2,
                height: 2,
                rgba: vec![
                    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 128, 128, 128, 255,
                ],
                smooth: false,
                x_extent: None,
                y_extent: None,
                value_min: None,
                value_max: None,
                colorscale: String::new(),
            },
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelHeatmap {
                fig_id,
                panel,
                heatmap,
            } => {
                assert_eq!(fig_id, 5);
                assert_eq!(panel, 0);
                assert_eq!(heatmap.width, 2);
                assert_eq!(heatmap.height, 2);
                assert_eq!(heatmap.rgba.len(), 16);
                assert_eq!(heatmap.rgba[0], 255); // red channel of first pixel
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_panel_labels() {
        let msg = ViewerMsg::PanelLabels {
            fig_id: 3,
            panel: 1,
            title: "Frequency Response".into(),
            xlabel: "Hz".into(),
            ylabel: "dB".into(),
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelLabels {
                fig_id,
                panel,
                title,
                xlabel,
                ylabel,
            } => {
                assert_eq!(fig_id, 3);
                assert_eq!(panel, 1);
                assert_eq!(title, "Frequency Response");
                assert_eq!(xlabel, "Hz");
                assert_eq!(ylabel, "dB");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_panel_limits() {
        let msg = ViewerMsg::PanelLimits {
            fig_id: 2,
            panel: 0,
            xlim: (Some(0.0), Some(100.0)),
            ylim: (None, Some(50.0)),
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelLimits {
                fig_id,
                panel,
                xlim,
                ylim,
            } => {
                assert_eq!(fig_id, 2);
                assert_eq!(panel, 0);
                assert_eq!(xlim, (Some(0.0), Some(100.0)));
                assert_eq!(ylim, (None, Some(50.0)));
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_panel_axis_equal() {
        let msg = ViewerMsg::PanelAxisEqual {
            fig_id: 7,
            panel: 1,
            equal: true,
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelAxisEqual {
                fig_id,
                panel,
                equal,
            } => {
                assert_eq!(fig_id, 7);
                assert_eq!(panel, 1);
                assert!(equal);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_figure_open() {
        let msg = ViewerMsg::FigureOpen {
            id: 10,
            rows: 2,
            cols: 3,
            title: "Multi-panel".into(),
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::FigureOpen {
                id,
                rows,
                cols,
                title,
            } => {
                assert_eq!(id, 10);
                assert_eq!(rows, 2);
                assert_eq!(cols, 3);
                assert_eq!(title, "Multi-panel");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn round_trip_close_and_redraw() {
        for msg in [
            ViewerMsg::Close { fig_id: 7 },
            ViewerMsg::Redraw { fig_id: 8 },
        ] {
            let mut buf = Vec::new();
            write_msg(&mut buf, &msg).unwrap();
            let mut cursor = std::io::Cursor::new(&buf);
            let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
            match (&msg, &decoded) {
                (ViewerMsg::Close { fig_id: a }, ViewerMsg::Close { fig_id: b }) => {
                    assert_eq!(a, b)
                }
                (ViewerMsg::Redraw { fig_id: a }, ViewerMsg::Redraw { fig_id: b }) => {
                    assert_eq!(a, b)
                }
                _ => panic!("variant mismatch"),
            }
        }
    }

    #[test]
    fn round_trip_ping_pong() {
        let msg = ViewerMsg::Ping;
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        assert!(matches!(decoded, ViewerMsg::Ping));

        let reply = ViewerReply::Pong;
        buf.clear();
        write_msg(&mut buf, &reply).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerReply = read_msg(&mut cursor).unwrap().unwrap();
        assert!(matches!(decoded, ViewerReply::Pong));
    }

    #[test]
    fn round_trip_rgb_color() {
        let msg = ViewerMsg::PanelUpdate {
            fig_id: 1,
            panel: 0,
            series: vec![WireSeries {
                label: "rgb".into(),
                x: vec![0.0],
                y: vec![1.0],
                color: WireColor::Rgb(128, 64, 32),
                style: WireLineStyle::Dashed,
                kind: WirePlotKind::Scatter,
                x_labels: None,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            }],
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &msg).unwrap();
        let mut cursor = std::io::Cursor::new(&buf);
        let decoded: ViewerMsg = read_msg(&mut cursor).unwrap().unwrap();
        match decoded {
            ViewerMsg::PanelUpdate { series, .. } => {
                assert!(matches!(series[0].color, WireColor::Rgb(128, 64, 32)));
                assert!(matches!(series[0].style, WireLineStyle::Dashed));
                assert!(matches!(series[0].kind, WirePlotKind::Scatter));
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn multiple_messages_in_stream() {
        let msgs = vec![
            ViewerMsg::FigureOpen {
                id: 1,
                rows: 1,
                cols: 1,
                title: "fig".into(),
            },
            ViewerMsg::PanelLabels {
                fig_id: 1,
                panel: 0,
                title: "t".into(),
                xlabel: "x".into(),
                ylabel: "y".into(),
            },
            ViewerMsg::Redraw { fig_id: 1 },
        ];
        let mut buf = Vec::new();
        for m in &msgs {
            write_msg(&mut buf, m).unwrap();
        }
        let mut cursor = std::io::Cursor::new(&buf);
        for _ in 0..3 {
            let decoded: Option<ViewerMsg> = read_msg(&mut cursor).unwrap();
            assert!(decoded.is_some());
        }
        // Next read should be EOF
        let eof: Option<ViewerMsg> = read_msg(&mut cursor).unwrap();
        assert!(eof.is_none());
    }

    #[test]
    fn rejects_oversized_frame_without_allocating_payload() {
        // Length prefix claims MAX_MSG_LEN + 1 bytes; read_msg must error
        // before trying to allocate that buffer.
        let mut buf = Vec::new();
        let bogus = MAX_MSG_LEN.saturating_add(1).to_be_bytes();
        buf.extend_from_slice(&bogus);
        // No payload bytes follow — if we allocated and tried to read, we'd
        // get UnexpectedEof instead of InvalidData.
        let mut cursor = std::io::Cursor::new(&buf);
        let err = read_msg::<_, ViewerMsg>(&mut cursor).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("exceeds maximum"));
    }

    #[test]
    fn write_msg_rejects_oversized_plot_without_writing() {
        // Two million f64 pairs encode to ~36 MiB, just over MAX_MSG_LEN.
        // This is the failure mode of `plot` on a long line before the
        // viewer envelope reduction: the frame must not be written, or the
        // viewer closes the socket and the client only sees a broken pipe.
        let n = 2_000_000usize;
        let msg = ViewerMsg::PanelUpdate {
            fig_id: 1,
            panel: 0,
            series: vec![WireSeries {
                label: String::new(),
                x: vec![0.0; n],
                y: vec![1.0; n],
                color: WireColor::Named("blue".into()),
                style: WireLineStyle::Solid,
                kind: WirePlotKind::Line,
                x_labels: None,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            }],
        };
        let mut buf = Vec::new();
        let err = write_msg(&mut buf, &msg).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        let text = err.to_string();
        assert!(text.contains("exceeds maximum"), "unexpected error: {text}");
        assert!(
            buf.is_empty(),
            "a rejected frame must not hit the socket, wrote {} bytes",
            buf.len()
        );
        let raw_1e8 = 2 * (5 + 9 * 100_000_000usize);
        assert!(raw_1e8 > MAX_MSG_LEN as usize);
    }
}
