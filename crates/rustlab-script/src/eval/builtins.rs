use super::shared::Shared;
use super::tensor3_lift;
use crate::error::ScriptError;
use crate::eval::value::{insert_commas, DspStreamKind, SparseFactor, Value, WaterfallStreamState};
use ndarray::{Array1, Array2, Array3};
use num_complex::Complex;
use rand::Rng;
use rand_distr::{Distribution, Normal, StandardNormal, Uniform};
use rustlab_core::softmax;
use rustlab_core::Sum0;
use rustlab_core::{CMatrix, CVector, Filter, SparseMat, SparseVec, C64};
use rustlab_core::{IntClass, OverflowMode, RoundMode};
use rustlab_dsp::convolution::convolve;
use rustlab_dsp::fixed::{qadd as fixed_qadd, qconv as fixed_qconv, qmul as fixed_qmul};
use rustlab_dsp::{
    butterworth_highpass, butterworth_lowpass, curl_2d, curl_3d, cwt_morlet, cwt_stream,
    cwt_stream_init, default_scales, default_segment_len, divergence_2d, divergence_3d, fft,
    fftfreq, fftshift, fir_bandpass, fir_bandpass_kaiser, fir_highpass, fir_highpass_kaiser,
    fir_lowpass, fir_lowpass_kaiser, fir_notch, firpm, firpmq, freqz, gradient_1d_coords_order,
    gradient_1d_order, gradient_2d, gradient_3d, ifft, pwelch_psd, pwelch_stream,
    pwelch_stream_init, quantize_scalar, snr_db, stft as stft_math, stft_stream, stft_stream_init,
    upfirdn, waterfall as waterfall_math, waterfall_current_history, waterfall_current_spectrum,
    waterfall_state_fs, waterfall_state_hop, waterfall_state_n_freqs, waterfall_state_n_time,
    waterfall_stream as waterfall_stream_dsp, waterfall_stream_init as waterfall_stream_init_dsp,
    IirFilter, QFmtSpec, Sided, WindowFunction,
};
use rustlab_plot::{
    colormap_rgb, compute_histogram, db_clip, histogram_matrix, imagesc_terminal, plot_db,
    plot_histogram, push_xy_bar, push_xy_errorbar, push_xy_line, push_xy_lines, push_xy_scatter,
    push_xy_stem, render_figure_file, render_figure_terminal, render_heatmap_tui, render_image_tui,
    surf_terminal, sync_figure_outputs, HeatmapData, HeatmapKind, LineStyle, LiveFigure, LivePlot,
    SeriesColor, FIGURE,
};
use std::collections::HashMap;
use std::io::{Read as IoRead, Write as IoWrite};
use std::sync::{Arc, Mutex};

pub type BuiltinFn = fn(Vec<Value>) -> Result<Value, ScriptError>;

/// Map a plot result into a script error. `Interrupted` stays a control
/// signal (clean exit, no `error:` line). Other plot failures stay runtime
/// errors, which is what `error: interrupted` would have hidden.
fn finish_plot(result: Result<(), rustlab_plot::PlotError>) -> Result<(), ScriptError> {
    match result {
        Ok(()) => Ok(()),
        Err(rustlab_plot::PlotError::Interrupted) => Err(ScriptError::Interrupted),
        Err(e) => Err(ScriptError::runtime(e.to_string())),
    }
}
/// Nargout-aware builtin signature. The `nargout` argument is the number of
/// outputs the call site expects: `1` for `e = eig(A)`, `2` for
/// `[V, D] = eig(A)`, etc. Most builtins ignore it; only the few that
/// overload on caller arity (`eig`, `sort`, `find`, `svd` …) need it.
pub type BuiltinFnNargout = fn(Vec<Value>, usize) -> Result<Value, ScriptError>;

#[derive(Clone, Copy)]
enum BuiltinKind {
    Stateless(BuiltinFn),
    Nargout(BuiltinFnNargout),
}

#[derive(Clone)]
pub struct BuiltinRegistry {
    map: HashMap<String, BuiltinKind>,
}

impl BuiltinRegistry {
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    pub fn with_defaults() -> Self {
        let mut r = Self::new();
        // DSP
        r.register("fir_lowpass", builtin_fir_lowpass);
        r.register("fir_highpass", builtin_fir_highpass);
        r.register("fir_bandpass", builtin_fir_bandpass);
        r.register_nargout("butterworth_lowpass", builtin_butterworth_lowpass);
        r.register_nargout("butterworth_highpass", builtin_butterworth_highpass);
        r.register("convolve", builtin_convolve);
        r.register_nargout("xcorr", super::xcorr::builtin_xcorr);
        r.register_nargout("xcov", super::xcorr::builtin_xcov);
        r.register("filtfilt", builtin_filtfilt);
        r.register("filter", builtin_filter);
        r.register("upfirdn", builtin_upfirdn);
        r.register("window", builtin_window);
        // FFT
        r.register("fft", builtin_fft);
        r.register("ifft", builtin_ifft);
        r.register("fftshift", builtin_fftshift);
        r.register("fftfreq", builtin_fftfreq);
        r.register("spectrum", builtin_spectrum);
        r.register("pwelch", builtin_pwelch);
        r.register("stft", builtin_stft);
        r.register("spectrogram", builtin_spectrogram);
        r.register("waterfall", builtin_waterfall);
        r.register("cwt", builtin_cwt);
        r.register("scalogram", builtin_scalogram);
        r.register("pwelch_stream_init", builtin_pwelch_stream_init);
        r.register("pwelch_stream", builtin_pwelch_stream);
        r.register("stft_stream_init", builtin_stft_stream_init);
        r.register("stft_stream", builtin_stft_stream);
        r.register("waterfall_stream_init", builtin_waterfall_stream_init);
        r.register("waterfall_stream", builtin_waterfall_stream);
        r.register("cwt_stream_init", builtin_cwt_stream_init);
        r.register("cwt_stream", builtin_cwt_stream);
        // Kaiser FIR
        r.register("fir_lowpass_kaiser", builtin_fir_lowpass_kaiser);
        r.register("fir_highpass_kaiser", builtin_fir_highpass_kaiser);
        r.register("fir_bandpass_kaiser", builtin_fir_bandpass_kaiser);
        r.register("fir_notch", builtin_fir_notch);
        r.register("freqz", builtin_freqz);
        // Parks-McClellan optimal FIR
        r.register("firpm", builtin_firpm);
        r.register("firpmq", builtin_firpmq);
        r.register("poly2trellis", super::fec::builtin_poly2trellis);
        r.register("istrellis", super::fec::builtin_istrellis);
        r.register("vitdec", super::fec::builtin_vitdec);
        // Fixed-point quantization
        r.register("qfmt", builtin_qfmt);
        // Integer types (dev/plans/integer_types.md)
        r.register("int8", builtin_int8);
        r.register("int16", builtin_int16);
        r.register("int32", builtin_int32);
        r.register("int64", builtin_int64);
        r.register("uint8", builtin_uint8);
        r.register("uint16", builtin_uint16);
        r.register("uint32", builtin_uint32);
        r.register("uint64", builtin_uint64);
        r.register("class", builtin_class);
        r.register("cast", builtin_cast);
        r.register("intmax", builtin_intmax);
        r.register("intmin", builtin_intmin);
        r.register("isinteger", builtin_isinteger);
        r.register("isa", builtin_isa);
        r.register("double", builtin_double);
        r.register("logical", builtin_logical);
        r.register("islogical", builtin_islogical);
        r.register("and", builtin_and);
        r.register("or", builtin_or);
        r.register("xor", builtin_xor);
        r.register("quantize", builtin_quantize);
        r.register("qadd", builtin_qadd);
        r.register("qmul", builtin_qmul);
        r.register("qconv", builtin_qconv);
        r.register("snr", builtin_snr);
        // Math
        r.register("abs", builtin_abs);
        r.register("angle", builtin_angle);
        r.register("real", builtin_real);
        r.register("imag", builtin_imag);
        r.register("conj", builtin_conj);
        r.register("cos", builtin_cos);
        r.register("sin", builtin_sin);
        r.register("acos", builtin_acos);
        r.register("asin", builtin_asin);
        r.register("atan", builtin_atan);
        r.register("tanh", builtin_tanh);
        r.register("sqrt", builtin_sqrt);
        r.register("exp", builtin_exp);
        r.register("log", builtin_log);
        r.register("log10", builtin_log10);
        r.register("log2", builtin_log2);
        r.register("atan2", builtin_atan2);
        r.register("sinh", builtin_sinh);
        r.register("cosh", builtin_cosh);
        r.register("tan", builtin_tan);
        r.register("cot", builtin_cot);
        r.register("sec", builtin_sec);
        r.register("csc", builtin_csc);
        r.register("asinh", builtin_asinh);
        r.register("acosh", builtin_acosh);
        r.register("atanh", builtin_atanh);
        r.register("isnan", builtin_isnan);
        r.register("isinf", builtin_isinf);
        r.register("isfinite", builtin_isfinite);
        r.register("floor", builtin_floor);
        r.register("ceil", builtin_ceil);
        r.register("round", builtin_round);
        r.register("sign", builtin_sign);
        r.register("mod", builtin_mod);
        r.register("meshgrid", builtin_meshgrid);
        // Vector calculus
        r.register("gradient", builtin_gradient);
        r.register("divergence", builtin_divergence);
        r.register("curl", builtin_curl);
        r.register("gradient3", builtin_gradient3);
        r.register("divergence3", builtin_divergence3);
        r.register("curl3", builtin_curl3);
        // 3-D FDTD
        r.register("fdtd3d", super::fdtd::builtin_fdtd3d);
        r.register("fdtd_info", super::fdtd::builtin_fdtd_info);
        r.register("gaussian_pulse", super::fdtd::builtin_gaussian_pulse);
        r.register("fdtd_source", super::fdtd::builtin_fdtd_source);
        r.register("fdtd_port", super::fdtd::builtin_fdtd_port);
        r.register("fdtd_s11", super::fdtd::builtin_fdtd_s11);
        r.register("fdtd_media", super::fdtd::builtin_fdtd_media);
        r.register("fdtd_pec", super::fdtd::builtin_fdtd_pec);
        r.register("fdtd_cpml", super::fdtd::builtin_fdtd_cpml);
        r.register("fdtd_probe", super::fdtd::builtin_fdtd_probe);
        r.register("fdtd_run", super::fdtd::builtin_fdtd_run);
        r.register("fdtd_step", super::fdtd::builtin_fdtd_step);
        r.register("fdtd_record", super::fdtd::builtin_fdtd_record);
        r.register("fdtd_slice", super::fdtd::builtin_fdtd_slice);
        r.register("fdtd_ntff", super::fdtd::builtin_fdtd_ntff);
        r.register("fdtd_farfield", super::fdtd::builtin_fdtd_farfield);
        // Array construction
        r.register("zeros", builtin_zeros);
        r.register("ones", builtin_ones);
        r.register("linspace", builtin_linspace);
        r.register("rand", builtin_rand);
        r.register("randn", builtin_randn);
        r.register("randi", builtin_randi);
        r.register("seed", builtin_seed);
        r.register("rng", builtin_rng);
        r.register("nproc", builtin_nproc);
        // Tensor3 (rank-3) constructors
        r.register("zeros3", builtin_zeros3);
        r.register("ones3", builtin_ones3);
        r.register("rand3", builtin_rand3);
        r.register("randn3", builtin_randn3);
        r.register_nargout("histogram", builtin_histogram);
        r.register_nargout("hist", builtin_histogram);
        r.register("mean", builtin_mean);
        r.register("median", builtin_median);
        r.register("std", builtin_std);
        r.register("var", builtin_var);
        r.register_nargout("min", builtin_min_nargout);
        r.register_nargout("max", builtin_max_nargout);
        r.register("sum", builtin_sum);
        r.register("prod", builtin_prod);
        r.register("cumsum", builtin_cumsum);
        r.register("cumprod", builtin_cumprod);
        r.register("npv", builtin_npv);
        r.register_nargout("irr", builtin_irr_nargout);
        // Robotics / rotations / SE(3) / FK / IK
        r.register("wrapToPi", super::robotics::builtin_wrap_to_pi);
        r.register("wrapTo2Pi", super::robotics::builtin_wrap_to_2pi);
        r.register("wrapTo180", super::robotics::builtin_wrap_to_180);
        r.register("wrapTo360", super::robotics::builtin_wrap_to_360);
        r.register("rotx", super::robotics::builtin_rotx);
        r.register("roty", super::robotics::builtin_roty);
        r.register("rotz", super::robotics::builtin_rotz);
        r.register("quaternion", super::robotics::builtin_quaternion);
        r.register("quatnormalize", super::robotics::builtin_quatnormalize);
        r.register("quatconj", super::robotics::builtin_quatconj);
        r.register("quatmultiply", super::robotics::builtin_quatmultiply);
        r.register("quatrotate", super::robotics::builtin_quatrotate);
        r.register("quat2rotm", super::robotics::builtin_quat2rotm);
        r.register("rotm2quat", super::robotics::builtin_rotm2quat);
        r.register("eul2quat", super::robotics::builtin_eul2quat);
        r.register("quat2eul", super::robotics::builtin_quat2eul);
        r.register("eul2rotm", super::robotics::builtin_eul2rotm);
        r.register("rotm2eul", super::robotics::builtin_rotm2eul);
        r.register("slerp", super::robotics::builtin_slerp);
        r.register("trvec2tform", super::robotics::builtin_trvec2tform);
        r.register("tform2trvec", super::robotics::builtin_tform2trvec);
        r.register("rotm2tform", super::robotics::builtin_rotm2tform);
        r.register("tform2rotm", super::robotics::builtin_tform2rotm);
        r.register("tformmul", super::robotics::builtin_tformmul);
        r.register("tforminv", super::robotics::builtin_tforminv);
        r.register_nargout("fkine_dh", super::robotics::builtin_fkine_dh);
        r.register_nargout("fkine_joints", super::robotics::builtin_fkine_joints);
        // Evaluator intercepts these (lambda args); stubs keep the names registered.
        r.register("numjac", super::robotics::builtin_numjac_unreachable);
        r.register_nargout("ikine_dls", super::robotics::builtin_ikine_dls_unreachable);
        r.register("argmin", builtin_argmin);
        r.register("argmax", builtin_argmax);
        r.register_nargout("sort", builtin_sort_nargout);
        r.register("trapz", builtin_trapz);
        r.register("cumtrapz", builtin_cumtrapz);
        r.register("diff", builtin_diff);
        r.register("fliplr", builtin_fliplr);
        r.register("nextpow2", builtin_nextpow2);
        r.register("len", builtin_len);
        r.register("length", builtin_len); // alias for len
        r.register("numel", builtin_numel);
        r.register("isempty", builtin_isempty);
        r.register_nargout("size", builtin_size);
        r.register("ndims", builtin_ndims);
        r.register("table", builtin_table);
        r.register("height", builtin_height);
        r.register("width", builtin_width);
        r.register("head", builtin_head);
        r.register("tail", builtin_tail);
        // I/O
        r.register("print", builtin_print);
        r.register("ischar", builtin_ischar);
        // String / parsing (Phase 1 — interactive_plotting_and_strings.md)
        r.register("str2double", super::strings::builtin_str2double);
        r.register("strsplit", super::strings::builtin_strsplit);
        r.register("strtrim", super::strings::builtin_strtrim);
        r.register("lower", super::strings::builtin_lower);
        r.register("upper", super::strings::builtin_upper);
        r.register("contains", super::strings::builtin_contains);
        r.register("startsWith", super::strings::builtin_starts_with);
        r.register("endsWith", super::strings::builtin_ends_with);
        r.register("strfind", super::strings::builtin_strfind);
        // The evaluator intercepts these before the stub runs. The stub
        // exists so the name is a real builtin (help, purity, feval).
        r.register("input", builtin_line_io_unreachable);
        r.register("fgetl", builtin_line_io_unreachable);
        r.register("keyboard", builtin_line_io_unreachable);
        r.register("dbcont", builtin_line_io_unreachable);
        r.register("dbquit", builtin_line_io_unreachable);
        r.register("plot", builtin_plot);
        r.register("stem", builtin_stem);
        r.register("errorbar", builtin_errorbar);
        r.register("plotdb", builtin_plotdb);
        r.register("savefig", builtin_savefig);
        r.register("frame", builtin_frame);
        r.register("saveanim", builtin_saveanim);
        // Figure state control
        r.register_nargout("figure", builtin_figure);
        r.register("hold", builtin_hold);
        r.register("grid", builtin_grid);
        r.register("axis", builtin_axis);
        r.register("set_default_axis", builtin_set_default_axis);
        r.register("xlabel", builtin_xlabel);
        r.register("ylabel", builtin_ylabel);
        r.register("title", builtin_title);
        r.register("loglog", builtin_loglog);
        r.register("semilogx", builtin_semilogx);
        r.register("semilogy", builtin_semilogy);
        r.register("polar", builtin_polar);
        r.register("xlim", builtin_xlim);
        r.register("ylim", builtin_ylim);
        r.register("subplot", builtin_subplot);
        r.register("legend", builtin_legend);
        r.register("hline", builtin_hline);
        r.register("yline", builtin_hline); // common alias
        r.register("imagesc", builtin_imagesc);
        r.register("heatmap", builtin_heatmap);
        r.register("image", builtin_image);
        r.register("surf", builtin_surf);
        r.register("contour", builtin_contour);
        r.register("contourf", builtin_contourf);
        r.register("quiver", builtin_quiver);
        r.register("streamplot", builtin_streamplot);
        // Import / export
        r.register("save", builtin_save);
        r.register("load", builtin_load);
        r.register("whos", builtin_whos_file);
        r.register("readtable", super::csv_table::builtin_readtable);
        r.register("writetable", super::csv_table::builtin_writetable);
        // UDP (std::net only; MATLAB udpport subset)
        r.register("udpport", super::udp::builtin_udpport);
        r.register("read", super::udp::builtin_udp_read);
        r.register("readline", super::udp::builtin_udp_readline);
        r.register(
            "configureTerminator",
            super::udp::builtin_configure_terminator,
        );
        r.register("flush", super::udp::builtin_udp_flush);
        r.register("udpclose", super::udp::builtin_udpclose);
        // Matrix construction
        r.register("eye", builtin_eye);
        // Matrix operations
        r.register("transpose", builtin_transpose);
        r.register("diag", builtin_diag);
        r.register("trace", builtin_trace);
        r.register("reshape", builtin_reshape);
        r.register("repmat", builtin_repmat);
        r.register("horzcat", builtin_horzcat);
        r.register("vertcat", builtin_vertcat);
        r.register("cat", builtin_cat);
        r.register("permute", builtin_permute);
        r.register("squeeze", builtin_squeeze);
        // Linear algebra
        r.register("dot", builtin_dot);
        r.register("cross", builtin_cross);
        r.register("outer", builtin_outer);
        r.register("kron", builtin_kron);
        r.register("norm", builtin_norm);
        r.register("cond", builtin_cond);
        r.register("det", builtin_det);
        r.register("inv", builtin_inv);
        r.register("expm", builtin_expm);
        r.register("linsolve", builtin_linsolve);
        r.register("mldivide", builtin_mldivide);
        r.register("mrdivide", builtin_mrdivide);
        r.register_nargout("eig", builtin_eig_nargout);
        r.register("eigs", builtin_eigs);
        // Special functions
        r.register("laguerre", builtin_laguerre);
        r.register_nargout("ellipke", builtin_ellipke_nargout);
        r.register("legendre", builtin_legendre);
        // Number theory
        r.register("factor", builtin_factor);
        // Output
        r.register("disp", builtin_disp);
        r.register("fprintf", builtin_fprintf);
        r.register("sprintf", builtin_sprintf);
        r.register("commas", builtin_commas);
        r.register("error", builtin_error);
        // Aggregates
        r.register("all", builtin_all);
        r.register("any", builtin_any);
        // Matrix analysis
        r.register("rank", builtin_rank);
        r.register("roots", builtin_roots);
        r.register("poly", builtin_poly);
        r.register_nargout("polyfit", super::linsys::builtin_polyfit);
        r.register("polyval", super::linsys::builtin_polyval);
        r.register("interp1", super::interp1::builtin_interp1);
        // Transfer function (Phase 2)
        r.register("tf", builtin_tf);
        r.register("tfdata", builtin_tfdata);
        r.register("pole", builtin_pole);
        r.register("zero", builtin_zero);
        // Continuous ↔ discrete conversion
        r.register_nargout("c2d", super::c2d::builtin_c2d);
        r.register_nargout("d2c", super::c2d::builtin_d2c);
        // State-space (Phase 3)
        r.register("ss", builtin_ss);
        r.register("ctrb", builtin_ctrb);
        r.register("obsv", builtin_obsv);
        // Frequency & time-domain analysis (Phase 4)
        r.register("bode", builtin_bode);
        r.register("nyquist", builtin_nyquist);
        r.register("step", builtin_step);
        r.register("margin", builtin_margin);
        // Optimal control (Phase 5)
        r.register_nargout("lqr", builtin_lqr);
        r.register_nargout("dlqr", builtin_dlqr);
        // State estimation (steady-state design + step filters)
        r.register_nargout("lqe", builtin_lqe);
        r.register_nargout("kalman", builtin_kalman);
        r.register("kf_predict", builtin_kf_predict_wrap);
        r.register("kf_update", builtin_kf_update_wrap);
        r.register("madgwick", super::estimation::builtin_madgwick);
        r.register_nargout("mahony", super::estimation::builtin_mahony);
        // Registered so `@ekf_*` / purity / docs see the names; dispatch is
        // intercepted on the evaluator (function handles), like `pcg`.
        r.register("ekf_predict", builtin_ekf_registry_stub);
        r.register("ekf_update", builtin_ekf_registry_stub);
        r.register("rlocus", builtin_rlocus);
        // Controls bootcamp
        r.register("logspace", builtin_logspace);
        r.register("lyap", builtin_lyap);
        r.register("gram", builtin_gram);
        r.register("care", builtin_care);
        r.register("dare", builtin_dare);
        r.register("place", builtin_place);
        r.register("freqresp", builtin_freqresp);
        r.register_nargout("svd", builtin_svd);
        r.register_nargout("qr", super::linsys::builtin_qr);
        r.register("null", super::linsys::builtin_null);
        r.register("orth", super::linsys::builtin_orth);
        r.register("pinv", builtin_pinv);
        // S-parameters (RF Toolbox — Phase 1: type + Touchstone I/O + inspection)
        r.register("sparameters", builtin_sparameters);
        r.register("nports", builtin_nports);
        r.register("freqs", builtin_freqs);
        r.register("sij", builtin_sij);
        r.register("s11", builtin_s11);
        r.register("s12", builtin_s12);
        r.register("s21", builtin_s21);
        r.register("s22", builtin_s22);
        // S-parameters Phase 2: conversions + cascade + de-embed + renormalise
        r.register("s2z", builtin_s2z);
        r.register("z2s", builtin_z2s);
        r.register("s2y", builtin_s2y);
        r.register("y2s", builtin_y2s);
        r.register("s2t", builtin_s2t);
        r.register("t2s", builtin_t2s);
        r.register("s2abcd", builtin_s2abcd);
        r.register("abcd2s", builtin_abcd2s);
        r.register("cascade", builtin_cascade);
        r.register("deembed", builtin_deembed);
        r.register("newref", builtin_newref);
        r.register("parameter_type", builtin_parameter_type);
        // S-parameters Phase 6: polish
        r.register("interp_freq", builtin_interp_freq);
        r.register("noise_freqs", builtin_noise_freqs);
        r.register("nfmin", builtin_nfmin);
        r.register("gamma_opt", builtin_gamma_opt);
        r.register("rn", builtin_rn);
        r.register("has_noise", builtin_has_noise);
        r.register("s2td", builtin_s2td);
        r.register("s2smm", builtin_s2smm);
        r.register("smm2s", builtin_smm2s);
        // S-parameters Phase 3: Smith chart plotting
        r.register("smith", builtin_smith);
        r.register("marker", builtin_marker);
        // S-parameters Phase 4: network plots (mag/dB/phase/group-delay vs freq)
        r.register("rfplot", builtin_rfplot);
        // S-parameters Phase 5: analysis (VSWR, return loss, stability, gain)
        r.register("vswr", builtin_vswr);
        r.register("return_loss", builtin_return_loss);
        r.register("insertion_loss", builtin_insertion_loss);
        r.register("gammain", builtin_gammain);
        r.register("gammaout", builtin_gammaout);
        r.register("stabilityk", builtin_stabilityk);
        r.register("stabilitymu", builtin_stabilitymu);
        r.register("gammams", builtin_gammams);
        r.register("gammaml", builtin_gammaml);
        r.register("gainmax", builtin_gainmax);
        r.register("stability_circles", builtin_stability_circles);
        r.register("gain_circles", builtin_gain_circles);
        r.register("smith_circle", builtin_smith_circle);
        // Struct construction
        r.register("struct", builtin_struct);
        // Type inspection
        r.register("isstruct", builtin_isstruct);
        r.register("fieldnames", builtin_fieldnames);
        r.register("isfield", builtin_isfield);
        r.register("rmfield", builtin_rmfield);
        // Cell / string arrays
        r.register("iscell", builtin_iscell);
        // ML / activation functions
        r.register("softmax", builtin_softmax);
        r.register("relu", builtin_relu);
        r.register("gelu", builtin_gelu);
        r.register("gelu_grad", builtin_gelu_grad);
        r.register("layernorm", builtin_layernorm);
        // New plot types
        r.register("bar", builtin_bar);
        r.register("scatter", builtin_scatter);

        // Streaming DSP
        r.register("state_init", builtin_state_init);
        r.register("filter_stream", builtin_filter_stream);

        // stdin/stdout audio I/O
        r.register("audio_in", builtin_audio_in);
        r.register("audio_out", builtin_audio_out);
        r.register("audio_read", builtin_audio_read);
        r.register("audio_write", builtin_audio_write);

        // Sparse
        r.register("sparse", builtin_sparse);
        r.register("sparsevec", builtin_sparsevec);
        r.register("speye", builtin_speye);
        r.register("spzeros", builtin_spzeros);
        r.register("nnz", builtin_nnz);
        r.register("issparse", builtin_issparse);
        r.register("full", builtin_full);
        r.register("nonzeros", builtin_nonzeros);
        r.register_nargout("find", builtin_find_nargout);
        r.register("spsolve", builtin_spsolve);
        r.register("ichol", super::iterative::builtin_ichol);
        r.register_nargout("chol", builtin_chol);
        r.register_nargout("lu", builtin_lu);
        r.register("solve", builtin_solve);
        r.register("decomposition", super::decomposition::builtin_decomposition);
        r.register("spdiags", builtin_spdiags);
        r.register("sprand", builtin_sprand);
        r.register("laplacian_2d", builtin_laplacian_2d);
        r.register_nargout("pin_dirichlet", builtin_pin_dirichlet_nargout);
        r.register("laplacian_1d", builtin_laplacian_1d);
        r.register("laplacian_3d", builtin_laplacian_3d);
        r.register("laplacian_eps_2d", builtin_laplacian_eps_2d);
        r.register("laplacian_eps_3d", builtin_laplacian_eps_3d);
        r.register("laplacian_scpml_2d", builtin_laplacian_scpml_2d);
        r.register_nargout("scpml_stretch", builtin_scpml_stretch_nargout);
        r.register("ij2k", builtin_ij2k);
        r.register("k2ij", builtin_k2ij);
        r.register("ijk2k", builtin_ijk2k);
        r.register("k2ijk", builtin_k2ijk);
        r.register_nargout("ind2sub", super::subscript::builtin_ind2sub);
        r.register("sub2ind", super::subscript::builtin_sub2ind);

        // Geometry / shape rasterization masks
        r.register("rect_mask", builtin_rect_mask);
        r.register("disk_mask", builtin_disk_mask);
        r.register("polygon_mask", builtin_polygon_mask);

        // Live plotting
        r.register("figure_live", builtin_figure_live);
        r.register("plot_update", builtin_plot_update);
        r.register("plot_update_heatmap", builtin_plot_update_heatmap);
        r.register("plot_limits", builtin_plot_limits);
        r.register("plot_labels", builtin_plot_labels);
        r.register("figure_draw", builtin_figure_draw);
        r.register("figure_close", builtin_figure_close);
        r.register("close", builtin_close);
        r.register("mag2db", builtin_mag2db);
        r.register("sleep", builtin_sleep);
        r.register("tic", builtin_tic);
        r.register("toc", builtin_toc);

        r
    }

    pub fn register(&mut self, name: impl Into<String>, f: BuiltinFn) {
        self.map.insert(name.into(), BuiltinKind::Stateless(f));
    }

    /// Register a nargout-aware builtin. The function receives the number of
    /// outputs the call site expects and may dispatch on it (matlab-style
    /// overloading on caller arity).
    pub fn register_nargout(&mut self, name: impl Into<String>, f: BuiltinFnNargout) {
        self.map.insert(name.into(), BuiltinKind::Nargout(f));
    }

    pub fn call(&self, name: &str, args: Vec<Value>) -> Result<Value, ScriptError> {
        self.call_with_nargout(name, args, 1)
    }

    /// `true` iff `name` is a registered builtin. Used by the cache
    /// purity walkers to distinguish builtin calls from references to
    /// undefined names.
    pub fn contains(&self, name: &str) -> bool {
        self.map.contains_key(name)
    }

    /// Snapshot every registered builtin name. Used by the canonical
    /// entry-id hasher so its closure can answer "is this name a
    /// builtin?" without borrowing back into the evaluator.
    pub fn all_names(&self) -> Vec<String> {
        self.map.keys().cloned().collect()
    }

    pub fn call_with_nargout(
        &self,
        name: &str,
        args: Vec<Value>,
        nargout: usize,
    ) -> Result<Value, ScriptError> {
        match self.map.get(name) {
            Some(BuiltinKind::Stateless(f)) => f(args),
            Some(BuiltinKind::Nargout(f)) => f(args, nargout),
            None => Err(ScriptError::undefined_fn(name.to_string())),
        }
    }
}

// ─── Helper macros / functions ─────────────────────────────────────────────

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

fn arg_usize(v: &Value) -> Result<usize, ScriptError> {
    v.to_usize().map_err(ScriptError::type_err)
}

fn arg_f64(v: &Value) -> Result<f64, ScriptError> {
    v.to_scalar().map_err(ScriptError::type_err)
}

fn arg_str(v: &Value) -> Result<String, ScriptError> {
    v.to_str().map_err(ScriptError::type_err)
}

fn parse_window(val: &Value) -> Result<WindowFunction, ScriptError> {
    let s = arg_str(val)?;
    WindowFunction::from_str(&s, None).map_err(ScriptError::Dsp)
}

/// Shared body of the windowed-sinc FIR builtins.
///
/// `args` is `taps, freq…, sample_rate, window`. Lowpass and highpass pass
/// one frequency; bandpass passes two. The caller checks arity first, so a
/// wrong count still comes from `check_args`.
fn fir_design(
    args: &[Value],
    design: impl FnOnce(
        usize,
        &[f64],
        f64,
        WindowFunction,
    ) -> Result<rustlab_dsp::FirFilter, rustlab_dsp::error::DspError>,
) -> Result<Value, ScriptError> {
    let taps = arg_usize(&args[0])?;
    let sr = arg_f64(&args[args.len() - 2])?;
    let win = parse_window(&args[args.len() - 1])?;
    let mut freqs = Vec::with_capacity(args.len() - 3);
    for a in &args[1..args.len() - 2] {
        freqs.push(arg_f64(a)?);
    }
    let filter = design(taps, &freqs, sr, win)?;
    Ok(cvector_to_value(filter.coefficients))
}

fn cvector_to_value(v: CVector) -> Value {
    Value::Vector(v.into())
}

// ─── DSP builtins ──────────────────────────────────────────────────────────

fn builtin_fir_lowpass(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_lowpass", &args, 4)?;
    fir_design(&args, |taps, f, sr, win| fir_lowpass(taps, f[0], sr, win))
}

fn builtin_fir_highpass(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_highpass", &args, 4)?;
    fir_design(&args, |taps, f, sr, win| fir_highpass(taps, f[0], sr, win))
}

fn builtin_fir_bandpass(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_bandpass", &args, 5)?;
    fir_design(&args, |taps, f, sr, win| {
        fir_bandpass(taps, f[0], f[1], sr, win)
    })
}

fn ba_vectors(filter: &IirFilter) -> (Value, Value) {
    let b: CVector = Array1::from_iter(filter.b.iter().map(|&x| Complex::new(x, 0.0)));
    let a: CVector = Array1::from_iter(filter.a.iter().map(|&x| Complex::new(x, 0.0)));
    (Value::Vector(b.into()), Value::Vector(a.into()))
}

fn butterworth_return(filter: IirFilter, nargout: usize) -> Value {
    let (b, a) = ba_vectors(&filter);
    if nargout >= 2 {
        Value::Tuple(vec![b, a])
    } else {
        b
    }
}

fn builtin_butterworth_lowpass(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("butterworth_lowpass", &args, 3)?;
    let order = arg_usize(&args[0])?;
    let cutoff_hz = arg_f64(&args[1])?;
    let sr = arg_f64(&args[2])?;
    let filter = butterworth_lowpass(order, cutoff_hz, sr)?;
    // One output is the numerator, as before. `[b, a] = ...` also returns
    // the monic denominator, which a single vector cannot carry.
    Ok(butterworth_return(filter, nargout))
}

fn builtin_butterworth_highpass(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("butterworth_highpass", &args, 3)?;
    let order = arg_usize(&args[0])?;
    let cutoff_hz = arg_f64(&args[1])?;
    let sr = arg_f64(&args[2])?;
    let filter = butterworth_highpass(order, cutoff_hz, sr)?;
    Ok(butterworth_return(filter, nargout))
}

/// `filter(b, a, x)` — direct-form II transposed filter, the causal
/// counterpart of `filtfilt`. `a` is normalised so `a[0] = 1` (MATLAB).
/// Coefficients must be real; `x` may be complex (the parts are filtered
/// separately). `a = [1]` is an FIR.
fn builtin_filter(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("filter", &args, 3)?;
    let b_cv = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let a_cv = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let x = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    if b_cv.is_empty() || a_cv.is_empty() {
        return Err(ScriptError::type_err(
            "filter: b and a must be non-empty".to_string(),
        ));
    }
    if b_cv.iter().chain(a_cv.iter()).any(|c| c.im.abs() > 1e-12) {
        return Err(ScriptError::type_err(
            "filter: b and a must be real".to_string(),
        ));
    }
    let a0 = a_cv[0].re;
    if a0 == 0.0 || !a0.is_finite() {
        return Err(ScriptError::type_err(
            "filter: a(1) must be a finite non-zero number".to_string(),
        ));
    }
    let b: Vec<f64> = b_cv.iter().map(|c| c.re / a0).collect();
    let a: Vec<f64> = a_cv.iter().map(|c| c.re / a0).collect();
    let y = IirFilter::new(b, a).apply(&x)?;
    Ok(Value::Vector(y.into()))
}

fn builtin_convolve(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("convolve", &args, 2)?;
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let h = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let result = convolve(&x, &h)?;
    // Real inputs give a real result (MATLAB `conv`). The imaginary parts
    // are signed zeros from `re·0` terms; the real parts are kept as is.
    let real = |v: &CVector| v.iter().all(|z| z.im == 0.0);
    if real(&x) && real(&h) {
        return Ok(Value::real_vector(result.mapv(|z| z.re)));
    }
    Ok(Value::Vector(result.into()))
}

/// filtfilt(b, a, x) — zero-phase forward-backward filter.
/// Applies filter(b,a) forward then backward so phase distortion cancels.
/// b and a are the numerator/denominator coefficients (a[0] must be 1).
fn builtin_filtfilt(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("filtfilt", &args, 3)?;
    let b_cv = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let a_cv = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let x_cv = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let b: Vec<f64> = b_cv.iter().map(|c| c.re).collect();
    let a: Vec<f64> = a_cv.iter().map(|c| c.re).collect();
    let x: Vec<f64> = x_cv.iter().map(|c| c.re).collect();
    if b.is_empty() || a.is_empty() {
        return Err(ScriptError::type_err(
            "filtfilt: b and a must be non-empty".to_string(),
        ));
    }
    let filt = IirFilter::new(b, a);
    let y = filt.filtfilt(&x)?;
    let result: CVector = Array1::from_iter(y.into_iter().map(|v| Complex::new(v, 0.0)));
    Ok(Value::Vector(result.into()))
}

fn builtin_upfirdn(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() != 4 {
        return Err(ScriptError::runtime(format!(
            "upfirdn: expected 4 arguments (x, h, p, q), got {}",
            args.len()
        )));
    }
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let h_cv = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let h: Vec<f64> = h_cv.iter().map(|c| c.re).collect();
    let p = arg_usize(&args[2])?;
    let q = arg_usize(&args[3])?;
    let result = upfirdn(&x, &h, p, q)?;
    Ok(Value::Vector(result.into()))
}

fn builtin_window(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("window", &args, 2)?;
    let win = parse_window(&args[0])?;
    let n = count_arg(&args[1])?;
    require_elems("window", &[n], rustlab_core::ELEM_C64)?;
    let w = win.generate(n);
    // Convert RVector to CVector
    let cv: CVector = Array1::from_iter(w.iter().map(|&x| Complex::new(x, 0.0)));
    Ok(Value::Vector(cv.into()))
}

// ─── Math builtins ─────────────────────────────────────────────────────────

fn builtin_abs(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("abs", &args, ScriptError::type_err, builtin_abs) {
        return r;
    }
    check_args("abs", &args, 1)?;
    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(n.abs())),
        // Class-preserving (MATLAB): abs(int8(-7)) → int8(7); abs(int8(-128))
        // saturates to 127 under the value's overflow mode.
        Value::Int {
            data,
            class,
            overflow,
        } => Ok(Value::Int {
            data: class.coerce((*data).abs(), *overflow),
            class: *class,
            overflow: *overflow,
        }),
        Value::Complex(c) => Ok(Value::Scalar(c.norm())),
        Value::Vector(v) => {
            // Per element. Exact-zero imag uses `|re|`, which equals
            // `hypot(re, ±0)`. Any other imag uses the modulus, so a part
            // of `1e-15` is kept. `is_real_vector` is only the plot threshold.
            Ok(Value::Vector(
                v.mapv(|c| {
                    let m = if c.im == 0.0 { c.re.abs() } else { c.norm() };
                    Complex::new(m, 0.0)
                })
                .into(),
            ))
        }
        Value::Matrix(m) => {
            let result = m.mapv(|c| Complex::new(c.norm(), 0.0));
            Ok(Value::Matrix(result.into()))
        }
        other => Err(ScriptError::type_err(format!(
            "abs: unsupported type {}",
            other
        ))),
    }
}

fn builtin_angle(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("angle", &args, ScriptError::type_err, builtin_angle) {
        return r;
    }
    check_args("angle", &args, 1)?;
    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(if *n >= 0.0 {
            0.0
        } else {
            std::f64::consts::PI
        })),
        Value::Int { data, .. } => Ok(Value::Scalar(if *data >= 0 {
            0.0
        } else {
            std::f64::consts::PI
        })),
        // A zero imaginary part is real whatever its sign: `angle(-1)` is π.
        Value::Complex(c) => Ok(Value::Scalar(Value::unsigned_zero_im(*c).arg())),
        Value::Vector(v) => {
            let result: CVector = Array1::from_iter(
                v.iter()
                    .map(|&c| Complex::new(Value::unsigned_zero_im(c).arg(), 0.0)),
            );
            Ok(Value::Vector(result.into()))
        }
        Value::Matrix(m) => Ok(Value::Matrix(
            m.mapv(|c| Complex::new(Value::unsigned_zero_im(c).arg(), 0.0))
                .into(),
        )),
        Value::Tensor3(t) => Ok(Value::Tensor3(
            t.mapv(|c| Complex::new(Value::unsigned_zero_im(c).arg(), 0.0))
                .into(),
        )),
        other => Err(ScriptError::type_err(format!(
            "angle: unsupported type {}",
            other
        ))),
    }
}

fn builtin_real(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("real", &args, ScriptError::type_err, builtin_real) {
        return r;
    }
    check_args("real", &args, 1)?;
    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(*n)),
        Value::Int { .. } => Ok(args[0].clone()),
        Value::Complex(c) => Ok(Value::Scalar(c.re)),
        Value::Vector(v) => {
            let result: CVector = Array1::from_iter(v.iter().map(|&c| Complex::new(c.re, 0.0)));
            Ok(Value::Vector(result.into()))
        }
        Value::Matrix(m) if m.nrows() == 1 && m.ncols() == 1 => Ok(Value::Scalar(m[[0, 0]].re)),
        Value::Matrix(m) => Ok(Value::Matrix(m.mapv(|c| Complex::new(c.re, 0.0)).into())),
        other => Err(ScriptError::type_err(format!(
            "real: unsupported type {}",
            other
        ))),
    }
}

fn builtin_imag(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("imag", &args, ScriptError::type_err, builtin_imag) {
        return r;
    }
    check_args("imag", &args, 1)?;
    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(if *n == 0.0 { 0.0 } else { 0.0 })),
        Value::Int {
            class, overflow, ..
        } => Ok(Value::Int {
            data: 0,
            class: *class,
            overflow: *overflow,
        }),
        Value::Complex(c) => Ok(Value::Scalar(c.im)),
        Value::Vector(v) => {
            let result: CVector = Array1::from_iter(v.iter().map(|&c| Complex::new(c.im, 0.0)));
            Ok(Value::Vector(result.into()))
        }
        Value::Matrix(m) if m.nrows() == 1 && m.ncols() == 1 => Ok(Value::Scalar(m[[0, 0]].im)),
        Value::Matrix(m) => Ok(Value::Matrix(m.mapv(|c| Complex::new(c.im, 0.0)).into())),
        other => Err(ScriptError::type_err(format!(
            "imag: unsupported type {}",
            other
        ))),
    }
}

fn builtin_conj(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("conj", &args, ScriptError::type_err, builtin_conj) {
        return r;
    }
    check_args("conj", &args, 1)?;
    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(*n)),
        Value::Int { .. } => Ok(args[0].clone()),
        Value::Complex(c) => Ok(Value::Complex(c.conj())),
        Value::Vector(v) => Ok(Value::Vector(v.mapv(|c| c.conj()).into())),
        Value::Matrix(m) => Ok(Value::Matrix(m.mapv(|c| c.conj()).into())),
        other => Err(ScriptError::type_err(format!(
            "conj: unsupported type {}",
            other.type_name()
        ))),
    }
}

fn apply_scalar_fn_to_value(
    name: &str,
    args: Vec<Value>,
    f: impl Fn(f64) -> f64 + Sync,
    fc: impl Fn(Complex<f64>) -> Complex<f64> + Sync,
) -> Result<Value, ScriptError> {
    // No real value needs promotion: real input → real output everywhere.
    apply_scalar_fn_promoting(name, args, f, fc, |_| false)
}

/// Like [`apply_scalar_fn_to_value`], but a real input element whose value
/// satisfies `needs_complex` is promoted to the complex branch (`fc`) so the
/// result is complex rather than `NaN`. Used by `sqrt`/`log`, whose real
/// domain excludes negatives: `sqrt(-4)` → `2i`, `log(-1)` → `iπ`, matching
/// the `.^`/`^` operators (`(-4)^0.5` → `2i`). Non-negative elements still go
/// through the real `f`, so they stay exactly real (e.g. `sqrt(9)` → `3`).
fn apply_scalar_fn_promoting(
    name: &str,
    args: Vec<Value>,
    f: impl Fn(f64) -> f64 + Sync,
    fc: impl Fn(Complex<f64>) -> Complex<f64> + Sync,
    needs_complex: impl Fn(f64) -> bool + Sync,
) -> Result<Value, ScriptError> {
    check_args(name, &args, 1)?;
    if let Some(r) = tensor3_lift::lift(name, &args, ScriptError::type_err, |a| {
        apply_scalar_fn_promoting_2d(name, a, &f, &fc, &needs_complex)
    }) {
        return r;
    }
    apply_scalar_fn_promoting_2d(name, args, f, fc, needs_complex)
}

fn apply_scalar_fn_promoting_2d(
    name: &str,
    args: Vec<Value>,
    f: impl Fn(f64) -> f64 + Sync,
    fc: impl Fn(Complex<f64>) -> Complex<f64> + Sync,
    needs_complex: impl Fn(f64) -> bool + Sync,
) -> Result<Value, ScriptError> {
    // Promote one real element via the complex branch, else stay real.
    let elem = |x: f64| {
        if needs_complex(x) {
            fc(Complex::new(x, 0.0))
        } else {
            Complex::new(f(x), 0.0)
        }
    };
    match &args[0] {
        Value::Scalar(n) => {
            if needs_complex(*n) {
                Ok(Value::Complex(fc(Complex::new(*n, 0.0))))
            } else {
                Ok(Value::Scalar(f(*n)))
            }
        }
        // Integers widen to their double value (result is double), so the
        // element-wise math surface accepts them like the coercion chokepoints.
        Value::Int { data, .. } => {
            let n = *data as f64;
            if needs_complex(n) {
                Ok(Value::Complex(fc(Complex::new(n, 0.0))))
            } else {
                Ok(Value::Scalar(f(n)))
            }
        }
        // A `-0.0` imaginary part is read as `+0.0`, so the branch cut of
        // `sqrt` / `log` puts `-4 - 0i` with `-4`.
        Value::Complex(c) => Ok(Value::Complex(fc(Value::unsigned_zero_im(*c)))),
        // Real-stored input with no element that needs the complex branch
        // maps in `f64` and stays real-stored.
        Value::Vector(v)
            if Shared::real_slice(v).is_some_and(|d| !d.iter().any(|&x| needs_complex(x))) =>
        {
            let d = Shared::real_slice(v).expect("checked");
            Ok(Value::real_vector(Array1::from(super::real_ops::map_with(
                d,
                super::elementwise::PAR_MAP_MIN_LEN,
                &f,
            ))))
        }
        Value::Matrix(m)
            if Shared::real_slice(m).is_some_and(|d| !d.iter().any(|&x| needs_complex(x))) =>
        {
            let d = Shared::real_slice(m).expect("checked");
            let s = Shared::shape(m);
            let out = super::real_ops::map_with(d, super::elementwise::PAR_MAP_MIN_LEN, &f);
            Ok(Value::real_matrix(
                Array2::from_shape_vec((s[0], s[1]), out).expect("same shape"),
            ))
        }
        // Real input avoids the complex formula. Contiguous arrays map in
        // parallel when long (`par_map`); the values are the same either way.
        Value::Vector(v) => {
            // Same rule as a matrix: the real formula only when every
            // imaginary part is exactly zero.
            let real = v.iter().all(|c| c.im == 0.0);
            let map = |c: Complex<f64>| {
                if real {
                    elem(c.re)
                } else {
                    fc(Value::unsigned_zero_im(c))
                }
            };
            Ok(Value::Vector(
                match v.as_slice() {
                    Some(s) => CVector::from(super::elementwise::par_map(s, &map)),
                    None => v.mapv(map),
                }
                .into(),
            ))
        }
        Value::Matrix(m) => {
            let real = m.iter().all(|c| c.im == 0.0);
            let map = |c: Complex<f64>| {
                if real {
                    elem(c.re)
                } else {
                    fc(Value::unsigned_zero_im(c))
                }
            };
            Ok(Value::Matrix(
                match m.as_slice() {
                    Some(s) => {
                        Array2::from_shape_vec(m.dim(), super::elementwise::par_map(s, &map))
                            .expect("same shape")
                    }
                    None => m.mapv(map),
                }
                .into(),
            ))
        }
        other => Err(ScriptError::type_err(format!(
            "{}: unsupported type {}",
            name, other
        ))),
    }
}

fn builtin_cos(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("cos", args, f64::cos, |c: Complex<f64>| c.cos())
}

fn builtin_sin(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("sin", args, f64::sin, |c: Complex<f64>| c.sin())
}

fn builtin_acos(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Real domain is [-1, 1]; |x| > 1 has no real arccosine, so promote it to
    // the principal complex value (acos(2) → 1.317i) instead of NaN.
    apply_scalar_fn_promoting(
        "acos",
        args,
        f64::acos,
        |c: Complex<f64>| c.acos(),
        |x| x.abs() > 1.0,
    )
}

fn builtin_asin(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Real domain is [-1, 1]; |x| > 1 has no real arcsine, so promote it to the
    // principal complex value (asin(2) → π/2 − 1.317i) instead of NaN.
    apply_scalar_fn_promoting(
        "asin",
        args,
        f64::asin,
        |c: Complex<f64>| c.asin(),
        |x| x.abs() > 1.0,
    )
}

fn builtin_atan(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("atan", args, f64::atan, |c: Complex<f64>| c.atan())
}

fn builtin_tanh(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("tanh", args, f64::tanh, |c: Complex<f64>| c.tanh())
}

fn builtin_sinh(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("sinh", args, f64::sinh, |c: Complex<f64>| c.sinh())
}

fn builtin_cosh(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("cosh", args, f64::cosh, |c: Complex<f64>| c.cosh())
}

fn builtin_tan(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("tan", args, f64::tan, |c: Complex<f64>| c.tan())
}

// cot / sec / csc are the reciprocals, as in MATLAB: cot(0) = Inf.
fn builtin_cot(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value(
        "cot",
        args,
        |x| 1.0 / x.tan(),
        |c: Complex<f64>| c.tan().inv(),
    )
}

fn builtin_sec(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value(
        "sec",
        args,
        |x| 1.0 / x.cos(),
        |c: Complex<f64>| c.cos().inv(),
    )
}

fn builtin_csc(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value(
        "csc",
        args,
        |x| 1.0 / x.sin(),
        |c: Complex<f64>| c.sin().inv(),
    )
}

fn builtin_asinh(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("asinh", args, f64::asinh, |c: Complex<f64>| c.asinh())
}

fn builtin_acosh(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Real domain is [1, ∞); below 1 the principal value is complex
    // (acosh(0.5) → 1.0472i, acosh(-2) → 1.317 + πi), as in MATLAB.
    apply_scalar_fn_promoting(
        "acosh",
        args,
        f64::acosh,
        |c: Complex<f64>| c.acosh(),
        |x| x < 1.0,
    )
}

fn builtin_atanh(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Real domain is [-1, 1] (±1 give ±Inf); outside it the principal value
    // is complex (atanh(2) → 0.5493 + π/2 i), as in MATLAB. On the real-axis
    // cut MATLAB and Octave put the imaginary part at +π/2 for both signs;
    // `Complex::atanh` gives −π/2 for x > 1.
    apply_scalar_fn_promoting(
        "atanh",
        args,
        f64::atanh,
        |c: Complex<f64>| {
            if c.im == 0.0 && c.re.abs() > 1.0 {
                let x = c.re;
                Complex::new(
                    0.5 * ((1.0 + x) / (x - 1.0)).abs().ln(),
                    std::f64::consts::FRAC_PI_2,
                )
            } else {
                c.atanh()
            }
        },
        |x| x.abs() > 1.0,
    )
}

fn builtin_isnan(args: Vec<Value>) -> Result<Value, ScriptError> {
    elementwise_predicate("isnan", args, |c| c.re.is_nan() || c.im.is_nan())
}

fn builtin_isinf(args: Vec<Value>) -> Result<Value, ScriptError> {
    elementwise_predicate("isinf", args, |c| c.re.is_infinite() || c.im.is_infinite())
}

fn builtin_isfinite(args: Vec<Value>) -> Result<Value, ScriptError> {
    elementwise_predicate("isfinite", args, |c| c.re.is_finite() && c.im.is_finite())
}

/// A per-element test of a numeric value. A scalar gives a `bool`; a vector
/// or matrix gives a logical array of its shape; a `Tensor3` gives 0/1
/// doubles (there is no rank-3 logical). Integers are always finite.
fn elementwise_predicate(
    name: &str,
    args: Vec<Value>,
    pred: impl Fn(Complex<f64>) -> bool,
) -> Result<Value, ScriptError> {
    check_args(name, &args, 1)?;
    let logical = |flags: Vec<bool>, rows: usize, cols: usize| {
        rustlab_core::LogicalArray::from_flags(flags, rows, cols)
            .map(Value::Logical)
            .map_err(|e| ScriptError::runtime(e.to_string()))
    };
    match &args[0] {
        Value::Scalar(x) => Ok(Value::Bool(pred(Complex::new(*x, 0.0)))),
        Value::Complex(c) => Ok(Value::Bool(pred(*c))),
        Value::Int { data, .. } => Ok(Value::Bool(pred(Complex::new(*data as f64, 0.0)))),
        Value::IntArray {
            data, rows, cols, ..
        } => {
            let flags = data
                .iter()
                .map(|&x| pred(Complex::new(x as f64, 0.0)))
                .collect();
            logical(flags, *rows, *cols)
        }
        Value::Vector(v) => {
            let flags = match Shared::real_slice(v) {
                Some(r) => r.iter().map(|&x| pred(Complex::new(x, 0.0))).collect(),
                None => v.iter().map(|&c| pred(c)).collect(),
            };
            logical(flags, 1, Shared::len(v))
        }
        Value::Matrix(m) => {
            let s = Shared::shape(m);
            let flags = match Shared::real_slice(m) {
                Some(r) => r.iter().map(|&x| pred(Complex::new(x, 0.0))).collect(),
                None => m.iter().map(|&c| pred(c)).collect(),
            };
            logical(flags, s[0], s[1])
        }
        Value::Tensor3(t) => Ok(Value::real_tensor3(
            t.mapv(|c| f64::from(u8::from(pred(c)))),
        )),
        other => Err(ScriptError::type_err(format!(
            "{name}: expected a numeric value, got {}",
            other.type_name()
        ))),
    }
}

// floor/ceil/round: apply to real and imaginary parts independently.
fn builtin_floor(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("floor", args, f64::floor, |c: Complex<f64>| {
        Complex::new(c.re.floor(), c.im.floor())
    })
}

fn builtin_ceil(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("ceil", args, f64::ceil, |c: Complex<f64>| {
        Complex::new(c.re.ceil(), c.im.ceil())
    })
}

fn builtin_round(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("round", args, f64::round, |c: Complex<f64>| {
        Complex::new(c.re.round(), c.im.round())
    })
}

// sign: real → -1/0/+1; complex → z/|z| (or 0 if z==0).
fn builtin_sign(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("sign", &args, ScriptError::type_err, builtin_sign) {
        return r;
    }
    fn sign_real(x: f64) -> f64 {
        if x == 0.0 {
            0.0
        } else {
            x.signum()
        }
    }
    fn sign_complex(c: Complex<f64>) -> Complex<f64> {
        let m = c.norm();
        if m == 0.0 {
            Complex::new(0.0, 0.0)
        } else {
            c / m
        }
    }
    apply_scalar_fn_to_value("sign", args, sign_real, sign_complex)
}

// mod(a, m): a - m*floor(a/m), element-wise on real and imaginary parts.
fn builtin_mod(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(r) = tensor3_lift::lift("mod", &args, ScriptError::type_err, builtin_mod) {
        return r;
    }
    check_args("mod", &args, 2)?;
    fn mod_f64(a: f64, m: f64) -> f64 {
        a - m * (a / m).floor()
    }
    fn mod_c64(a: Complex<f64>, m: f64) -> Complex<f64> {
        Complex::new(mod_f64(a.re, m), mod_f64(a.im, m))
    }
    let m = match &args[1] {
        Value::Scalar(n) => *n,
        Value::Complex(c) if c.im == 0.0 => c.re,
        other => {
            return Err(ScriptError::type_err(format!(
                "mod: second argument must be a real scalar, got {}",
                other.type_name()
            )))
        }
    };
    match &args[0] {
        Value::Scalar(a) => Ok(Value::Scalar(mod_f64(*a, m))),
        Value::Complex(a) => Ok(Value::Complex(mod_c64(*a, m))),
        Value::Vector(v) => Ok(Value::Vector(v.mapv(|c| mod_c64(c, m)).into())),
        Value::Matrix(mx) => Ok(Value::Matrix(mx.mapv(|c| mod_c64(c, m)).into())),
        other => Err(ScriptError::type_err(format!(
            "mod: unsupported type {}",
            other.type_name()
        ))),
    }
}

fn builtin_sqrt(args: Vec<Value>) -> Result<Value, ScriptError> {
    // A negative real has no real square root; promote it to the principal
    // complex root (sqrt(-4) → 2i) instead of NaN.
    apply_scalar_fn_promoting(
        "sqrt",
        args,
        f64::sqrt,
        |c: Complex<f64>| c.sqrt(),
        |x| x < 0.0,
    )
}

fn builtin_exp(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("exp", args, f64::exp, |c: Complex<f64>| c.exp())
}

fn builtin_log(args: Vec<Value>) -> Result<Value, ScriptError> {
    // A negative real has no real logarithm; promote it to the principal
    // complex branch (log(-1) → iπ) instead of NaN. log(0) stays real -inf.
    apply_scalar_fn_promoting("log", args, f64::ln, |c: Complex<f64>| c.ln(), |x| x < 0.0)
}

fn builtin_log10(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Same branch as `log`: a negative real is the principal complex value
    // (`log10(-1) = iπ/ln 10`), not `NaN`.
    apply_scalar_fn_promoting(
        "log10",
        args,
        f64::log10,
        |c: Complex<f64>| c.ln() / f64::ln(10.0),
        |x| x < 0.0,
    )
}

fn builtin_log2(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_promoting(
        "log2",
        args,
        f64::log2,
        |c: Complex<f64>| c.ln() / f64::ln(2.0),
        |x| x < 0.0,
    )
}

// ─── atan2(y, x) ──────────────────────────────────────────────────────────────

/// Element-wise four-quadrant arctangent: atan2(y, x) → angle in radians.
/// Both arguments may be scalar, vector, or matrix; shapes must match (or one scalar).
fn builtin_atan2(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("atan2", &args, 2)?;

    /// Extract real part of a C64, ignoring imaginary (atan2 is real-valued).
    fn re(c: C64) -> f64 {
        c.re
    }

    match (&args[0], &args[1]) {
        // scalar × scalar
        (Value::Scalar(y), Value::Scalar(x)) => Ok(Value::Scalar(y.atan2(*x))),

        // scalar × vector
        (Value::Scalar(y), Value::Vector(xv)) => {
            let v = Array1::from_iter(xv.iter().map(|&xc| Complex::new(y.atan2(re(xc)), 0.0)));
            Ok(Value::Vector(v.into()))
        }
        (Value::Vector(yv), Value::Scalar(x)) => {
            let v = Array1::from_iter(yv.iter().map(|&yc| Complex::new(re(yc).atan2(*x), 0.0)));
            Ok(Value::Vector(v.into()))
        }

        // vector × vector
        (Value::Vector(yv), Value::Vector(xv)) => {
            if yv.len() != xv.len() {
                return Err(ScriptError::type_err(format!(
                    "atan2: vector lengths must match ({} vs {})",
                    yv.len(),
                    xv.len()
                )));
            }
            let v = Array1::from_iter(
                yv.iter()
                    .zip(xv.iter())
                    .map(|(&yc, &xc)| Complex::new(re(yc).atan2(re(xc)), 0.0)),
            );
            Ok(Value::Vector(v.into()))
        }

        // scalar × matrix
        (Value::Scalar(y), Value::Matrix(xm)) => {
            let m = xm.mapv(|xc| Complex::new(y.atan2(re(xc)), 0.0));
            Ok(Value::Matrix(m.into()))
        }
        (Value::Matrix(ym), Value::Scalar(x)) => {
            let m = ym.mapv(|yc| Complex::new(re(yc).atan2(*x), 0.0));
            Ok(Value::Matrix(m.into()))
        }

        // matrix × matrix
        (Value::Matrix(ym), Value::Matrix(xm)) => {
            if ym.shape() != xm.shape() {
                return Err(ScriptError::type_err(format!(
                    "atan2: matrix shapes must match ({}×{} vs {}×{})",
                    ym.nrows(),
                    ym.ncols(),
                    xm.nrows(),
                    xm.ncols()
                )));
            }
            let m = Array2::from_shape_fn(ym.raw_dim(), |(i, j)| {
                Complex::new(re(ym[[i, j]]).atan2(re(xm[[i, j]])), 0.0)
            });
            Ok(Value::Matrix(m.into()))
        }

        (y, x) => Err(ScriptError::type_err(format!(
            "atan2: unsupported types {} and {}",
            y.type_name(),
            x.type_name()
        ))),
    }
}

// ─── meshgrid(x, y) ───────────────────────────────────────────────────────────

/// `[X, Y] = meshgrid(x, y)`
///
/// Given row vector x (length m) and row vector y (length n), return two n×m matrices:
///   X[i, j] = x[j]   (x varies along columns)
///   Y[i, j] = y[i]   (y varies along rows)
///
/// Uses 'xy' indexing: x varies along columns, y varies along rows.
fn builtin_meshgrid(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("meshgrid", &args, 2)?;

    let xv = args[0]
        .to_cvector()
        .map_err(|e| ScriptError::type_err(format!("meshgrid: x: {}", e)))?;
    let yv = args[1]
        .to_cvector()
        .map_err(|e| ScriptError::type_err(format!("meshgrid: y: {}", e)))?;

    let (m, n) = (xv.len(), yv.len()); // m cols, n rows
    require_elems("meshgrid", &[n, m], rustlab_core::ELEM_C64)?;

    let x_mat = Array2::from_shape_fn((n, m), |(_, j)| xv[j]);
    let y_mat = Array2::from_shape_fn((n, m), |(i, _)| yv[i]);

    Ok(Value::Tuple(vec![
        Value::Matrix(x_mat.into()),
        Value::Matrix(y_mat.into()),
    ]))
}

// ─── Geometry / shape rasterization masks ────────────────────────────────────

fn mask_xy<'a>(name: &str, args: &'a [Value]) -> Result<(&'a CMatrix, &'a CMatrix), ScriptError> {
    let x = match &args[0] {
        Value::Matrix(m) => m,
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: X must be a matrix, got {}",
                other.type_name()
            )));
        }
    };
    let y = match &args[1] {
        Value::Matrix(m) => m,
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: Y must be a matrix, got {}",
                other.type_name()
            )));
        }
    };
    Ok((x, y))
}

/// The optional trailing `"coverage", K` of a mask builder whose positional
/// arguments are `args[..base]`. `None` keeps the binary mask.
fn mask_coverage_opt(
    name: &str,
    args: &[Value],
    base: usize,
) -> Result<Option<usize>, ScriptError> {
    if args.len() <= base {
        check_args(name, args, base)?;
        return Ok(None);
    }
    if args.len() != base + 2 {
        return Err(ScriptError::type_err(format!(
            "{name}: expected {base} arguments, or {} with \"coverage\", K; got {}",
            base + 2,
            args.len()
        )));
    }
    match &args[base] {
        Value::Str(s) if s.eq_ignore_ascii_case("coverage") => {}
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: argument {} must be the option name \"coverage\", got {}",
                base + 1,
                match other {
                    Value::Str(s) => format!("\"{s}\""),
                    v => v.type_name().to_string(),
                }
            )))
        }
    }
    let max = rustlab_dsp::MAX_COVERAGE_K;
    let bad = |got: String| {
        ScriptError::type_err(format!(
            "{name}: \"coverage\" K must be an integer in 1..{max}, got {got}"
        ))
    };
    let k = match &args[base + 1] {
        Value::Str(s) => return Err(bad(format!("\"{s}\""))),
        v => v.to_scalar().map_err(|_| bad(v.type_name().to_string()))?,
    };
    if !(k.is_finite() && k.fract() == 0.0 && k >= 1.0 && k <= max as f64) {
        return Err(bad(format!("{k}")));
    }
    Ok(Some(k as usize))
}

/// `rect_mask(X, Y, x0, y0, w, h)` — axis-aligned rectangle mask, inclusive
/// on all four sides. Returns a real-valued matrix the same shape as X/Y
/// with `1.0` inside the rectangle and `0.0` outside. A trailing
/// `"coverage", K` returns each cell's covered fraction instead.
fn builtin_rect_mask(args: Vec<Value>) -> Result<Value, ScriptError> {
    let coverage = mask_coverage_opt("rect_mask", &args, 6)?;
    let (x, y) = mask_xy("rect_mask", &args)?;
    let x0 = args[2]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("rect_mask: x0: {e}")))?;
    let y0 = args[3]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("rect_mask: y0: {e}")))?;
    let w = args[4]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("rect_mask: w: {e}")))?;
    let h = args[5]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("rect_mask: h: {e}")))?;
    if let Some(k) = coverage {
        let m = rustlab_dsp::rect_coverage(x, y, x0, y0, w, h, k)
            .map_err(|e| ScriptError::type_err(e.to_string()))?;
        return Ok(Value::real_matrix(m));
    }
    let m = rustlab_dsp::rect_mask(x, y, x0, y0, w, h)
        .map_err(|e| ScriptError::type_err(e.to_string()))?;
    Ok(Value::Matrix(m.into()))
}

/// `disk_mask(X, Y, xc, yc, r)` — closed-disk mask. Returns a real-valued
/// matrix the same shape as X/Y with `1.0` inside the disk and `0.0` outside.
/// A trailing `"coverage", K` returns each cell's covered fraction instead.
fn builtin_disk_mask(args: Vec<Value>) -> Result<Value, ScriptError> {
    let coverage = mask_coverage_opt("disk_mask", &args, 5)?;
    let (x, y) = mask_xy("disk_mask", &args)?;
    let xc = args[2]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("disk_mask: xc: {e}")))?;
    let yc = args[3]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("disk_mask: yc: {e}")))?;
    let r = args[4]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("disk_mask: r: {e}")))?;
    if let Some(k) = coverage {
        let m = rustlab_dsp::disk_coverage(x, y, xc, yc, r, k)
            .map_err(|e| ScriptError::type_err(e.to_string()))?;
        return Ok(Value::real_matrix(m));
    }
    let m = rustlab_dsp::disk_mask(x, y, xc, yc, r)
        .map_err(|e| ScriptError::type_err(e.to_string()))?;
    Ok(Value::Matrix(m.into()))
}

/// `polygon_mask(X, Y, verts)` — polygon mask via even-odd ray casting.
/// `verts` is an N×2 matrix where each row is `[x, y]`. Returns a
/// real-valued matrix the same shape as X/Y with `1.0` inside the polygon
/// and `0.0` outside. Polygons with fewer than 3 vertices, or with all
/// vertices collinear, return an all-zero mask. A trailing `"coverage", K`
/// returns each cell's covered fraction instead.
fn builtin_polygon_mask(args: Vec<Value>) -> Result<Value, ScriptError> {
    let coverage = mask_coverage_opt("polygon_mask", &args, 3)?;
    let (x, y) = mask_xy("polygon_mask", &args)?;
    let verts = match &args[2] {
        Value::Matrix(m) => m,
        other => {
            return Err(ScriptError::type_err(format!(
                "polygon_mask: verts must be an N×2 matrix, got {}",
                other.type_name()
            )));
        }
    };
    if let Some(k) = coverage {
        let m = rustlab_dsp::polygon_coverage(x, y, verts, k)
            .map_err(|e| ScriptError::type_err(e.to_string()))?;
        return Ok(Value::real_matrix(m));
    }
    let m =
        rustlab_dsp::polygon_mask(x, y, verts).map_err(|e| ScriptError::type_err(e.to_string()))?;
    Ok(Value::Matrix(m.into()))
}

// ─── Vector calculus on uniform 2-D grids ────────────────────────────────────

fn unpack_dxdy(args: &[Value], name: &str, start: usize) -> Result<(f64, f64), ScriptError> {
    if args.len() <= start {
        return Ok((1.0, 1.0));
    }
    if args.len() == start + 2 {
        let dx = args[start]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{name}: dx: {e}")))?;
        let dy = args[start + 1]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{name}: dy: {e}")))?;
        Ok((dx, dy))
    } else {
        Err(ScriptError::type_err(format!(
            "{name}: expected dx and dy together (or neither), got {} extra args",
            args.len() - start
        )))
    }
}

/// `gradient(v)` / `gradient(v, h)` / `gradient(v, x)` on a vector or a
/// 1×N / N×1 matrix: MATLAB's 1-D gradient (first-order endpoints, central
/// interior), returned in the same orientation.
/// `[Fx, Fy] = gradient(F)` / `gradient(F, dx, dy)` on a true 2-D matrix:
/// the existing second-order field gradient.
fn builtin_gradient(mut args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("gradient", &args, 1, 5)?;
    let order = take_gradient_order(&mut args)?;
    check_args_range("gradient", &args, 1, 3)?;
    if gradient_arg_is_1d(&args[0]) {
        return builtin_gradient_1d(args, order);
    }
    if order == Some(1) {
        return Err(ScriptError::type_err(
            "gradient: 2-D boundaries are second-order only; \"order\", 1 is for a vector"
                .to_string(),
        ));
    }
    let f = to_cmatrix_arg(&args[0], "gradient", "F")?;
    let (dx, dy) = unpack_dxdy(&args, "gradient", 1)?;
    let (fx, fy) = gradient_2d(&f, dx, dy)?;
    Ok(Value::Tuple(vec![
        Value::Matrix(fx.into()),
        Value::Matrix(fy.into()),
    ]))
}

fn gradient_arg_is_1d(v: &Value) -> bool {
    match v {
        Value::Vector(_) | Value::Scalar(_) | Value::Complex(_) => true,
        Value::Matrix(m) => m.nrows() <= 1 || m.ncols() <= 1,
        _ => false,
    }
}

/// Remove a trailing `"order", k` option. `None` when it is absent.
fn take_gradient_order(args: &mut Vec<Value>) -> Result<Option<u32>, ScriptError> {
    let n = args.len();
    let at = (1..n).find(|&i| matches!(&args[i], Value::Str(_)));
    let Some(i) = at else { return Ok(None) };
    match &args[i] {
        Value::Str(k) if k == "order" && i + 2 == n => {}
        Value::Str(k) => {
            return Err(ScriptError::type_err(format!(
                "gradient: unknown option \"{k}\"; the only option is \"order\", 1 or 2, last"
            )))
        }
        _ => unreachable!(),
    }
    let k = match &args[i + 1] {
        Value::Scalar(k) if *k == 1.0 || *k == 2.0 => *k as u32,
        other => {
            return Err(ScriptError::type_err(format!(
                "gradient: \"order\" must be 1 or 2, got {other}"
            )))
        }
    };
    args.truncate(i);
    Ok(Some(k))
}

fn builtin_gradient_1d(args: Vec<Value>, order: Option<u32>) -> Result<Value, ScriptError> {
    let order = order.unwrap_or(1);
    if args.len() == 3 {
        return Err(ScriptError::type_err(
            "gradient: a vector takes gradient(v), gradient(v, h), or gradient(v, x); \
             dx and dy are for a 2-D matrix"
                .to_string(),
        ));
    }
    let samples = gradient_samples(&args[0])?;
    let g = if args.len() == 1 {
        gradient_1d_order(&samples, 1.0, order)?
    } else {
        match &args[1] {
            Value::Scalar(h) => gradient_1d_order(&samples, *h, order)?,
            Value::Complex(c) if c.im.abs() < 1e-12 => gradient_1d_order(&samples, c.re, order)?,
            Value::Vector(v) => {
                let x: Vec<f64> = v.iter().map(|c| c.re).collect();
                gradient_1d_coords_order(&samples, &x, order)?
            }
            Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
                let x: Vec<f64> = m.iter().map(|c| c.re).collect();
                gradient_1d_coords_order(&samples, &x, order)?
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "gradient: spacing must be a scalar or a coordinate vector, got {}",
                    other.type_name()
                )))
            }
        }
    };
    Ok(repack_like(&args[0], g))
}

fn gradient_samples(v: &Value) -> Result<Vec<C64>, ScriptError> {
    match v {
        Value::Vector(vec) => Ok(vec.iter().copied().collect()),
        Value::Matrix(m) => Ok(m.iter().copied().collect()),
        Value::Scalar(n) => Ok(vec![Complex::new(*n, 0.0)]),
        Value::Complex(c) => Ok(vec![*c]),
        other => Err(ScriptError::type_err(format!(
            "gradient: expected a vector or matrix, got {}",
            other.type_name()
        ))),
    }
}

/// Put a flat sample list back into the shape of `like` (vector, row, or column).
fn repack_like(like: &Value, data: Vec<C64>) -> Value {
    match like {
        // A single row, including 1×1, stays a row. A single column stays a column.
        Value::Matrix(m) if m.nrows() <= 1 => Value::Matrix(
            Array2::from_shape_vec((1, data.len()), data)
                .expect("row shape matches data")
                .into(),
        ),
        Value::Matrix(m) if m.ncols() <= 1 => Value::Matrix(
            Array2::from_shape_vec((data.len(), 1), data)
                .expect("column shape matches data")
                .into(),
        ),
        Value::Scalar(_) | Value::Complex(_) if data.len() == 1 => {
            let c = data[0];
            if c.im.abs() < 1e-12 {
                Value::Scalar(c.re)
            } else {
                Value::Complex(c)
            }
        }
        _ => Value::Vector(Array1::from_vec(data).into()),
    }
}

/// `D = divergence(Fx, Fy)` or `divergence(Fx, Fy, dx, dy)`.
fn builtin_divergence(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("divergence", &args, 2, 4)?;
    let fx = to_cmatrix_arg(&args[0], "divergence", "Fx")?;
    let fy = to_cmatrix_arg(&args[1], "divergence", "Fy")?;
    let (dx, dy) = unpack_dxdy(&args, "divergence", 2)?;
    let d = divergence_2d(&fx, &fy, dx, dy)?;
    Ok(Value::Matrix(d.into()))
}

/// `Cz = curl(Fx, Fy)` or `curl(Fx, Fy, dx, dy)` — z-component of ∇×F.
fn builtin_curl(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("curl", &args, 2, 4)?;
    let fx = to_cmatrix_arg(&args[0], "curl", "Fx")?;
    let fy = to_cmatrix_arg(&args[1], "curl", "Fy")?;
    let (dx, dy) = unpack_dxdy(&args, "curl", 2)?;
    let c = curl_2d(&fx, &fy, dx, dy)?;
    Ok(Value::Matrix(c.into()))
}

// ─── Vector calculus on uniform 3-D grids ────────────────────────────────────

fn unpack_dxdydz(args: &[Value], name: &str, start: usize) -> Result<(f64, f64, f64), ScriptError> {
    if args.len() <= start {
        return Ok((1.0, 1.0, 1.0));
    }
    if args.len() == start + 3 {
        let dx = args[start]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{name}: dx: {e}")))?;
        let dy = args[start + 1]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{name}: dy: {e}")))?;
        let dz = args[start + 2]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{name}: dz: {e}")))?;
        Ok((dx, dy, dz))
    } else {
        Err(ScriptError::type_err(format!(
            "{name}: expected dx, dy and dz together (or none), got {} extra args",
            args.len() - start
        )))
    }
}

fn to_ctensor3_arg(
    val: &Value,
    fn_name: &str,
    arg_name: &str,
) -> Result<rustlab_core::CTensor3, ScriptError> {
    match val {
        Value::Tensor3(t) => Ok((**t).clone()),
        other => Err(ScriptError::type_err(format!(
            "{}: {} must be a tensor3, got {}",
            fn_name,
            arg_name,
            other.type_name()
        ))),
    }
}

/// `[Fx, Fy, Fz] = gradient3(F)` or `gradient3(F, dx, dy, dz)`.
fn builtin_gradient3(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("gradient3", &args, 1, 4)?;
    let f = to_ctensor3_arg(&args[0], "gradient3", "F")?;
    let (dx, dy, dz) = unpack_dxdydz(&args, "gradient3", 1)?;
    let (fx, fy, fz) = gradient_3d(&f, dx, dy, dz)?;
    Ok(Value::Tuple(vec![
        Value::Tensor3(fx.into()),
        Value::Tensor3(fy.into()),
        Value::Tensor3(fz.into()),
    ]))
}

/// `D = divergence3(Fx, Fy, Fz)` or `divergence3(Fx, Fy, Fz, dx, dy, dz)`.
fn builtin_divergence3(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("divergence3", &args, 3, 6)?;
    let fx = to_ctensor3_arg(&args[0], "divergence3", "Fx")?;
    let fy = to_ctensor3_arg(&args[1], "divergence3", "Fy")?;
    let fz = to_ctensor3_arg(&args[2], "divergence3", "Fz")?;
    let (dx, dy, dz) = unpack_dxdydz(&args, "divergence3", 3)?;
    let d = divergence_3d(&fx, &fy, &fz, dx, dy, dz)?;
    Ok(Value::Tensor3(d.into()))
}

/// `[Cx, Cy, Cz] = curl3(Fx, Fy, Fz)` or `curl3(Fx, Fy, Fz, dx, dy, dz)`.
fn builtin_curl3(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("curl3", &args, 3, 6)?;
    let fx = to_ctensor3_arg(&args[0], "curl3", "Fx")?;
    let fy = to_ctensor3_arg(&args[1], "curl3", "Fy")?;
    let fz = to_ctensor3_arg(&args[2], "curl3", "Fz")?;
    let (dx, dy, dz) = unpack_dxdydz(&args, "curl3", 3)?;
    let (cx, cy, cz) = curl_3d(&fx, &fy, &fz, dx, dy, dz)?;
    Ok(Value::Tuple(vec![
        Value::Tensor3(cx.into()),
        Value::Tensor3(cy.into()),
        Value::Tensor3(cz.into()),
    ]))
}

// ─── Array construction ────────────────────────────────────────────────────

fn too_large(name: &str, dims: &[usize]) -> ScriptError {
    ScriptError::type_err(rustlab_core::variable_too_large(name, dims))
}

fn require_elems(name: &str, dims: &[usize], elem_size: usize) -> Result<usize, ScriptError> {
    rustlab_core::checked_elems(dims, elem_size).map_err(|_| too_large(name, dims))
}

fn count_arg(v: &Value) -> Result<usize, ScriptError> {
    v.to_usize().map_err(ScriptError::type_err)
}

/// One component of a size vector. No rounding: a non-integer is an error,
/// and so is a non-zero imaginary part or a value that does not fit in `u64`.
fn count_c64(z: rustlab_core::C64) -> Result<usize, ScriptError> {
    if z.im.abs() >= 1e-10 {
        return Err(ScriptError::type_err(format!(
            "expected non-negative integer, got {z}"
        )));
    }
    Value::count_from_f64(z.re).map_err(ScriptError::type_err)
}

/// Unpack size arguments for array constructors like zeros, ones, rand, randn.
/// Accepts: f(n), f(m,n), or f([m,n]) (vector from size()).
/// `None` for the first element means a single size: the caller builds n×n.
/// Two sizes, or a 2-element vector, are an m×n matrix.
fn unpack_size_args(args: &[Value], name: &str) -> Result<(Option<usize>, usize), ScriptError> {
    if args.len() == 2 {
        Ok((Some(count_arg(&args[0])?), count_arg(&args[1])?))
    } else if let Value::Vector(v) = &args[0] {
        if v.len() == 2 {
            Ok((Some(count_c64(v[0])?), count_c64(v[1])?))
        } else {
            Err(ScriptError::type_err(format!(
                "{name}: expected scalar or 2-element vector, got {}-element vector",
                v.len()
            )))
        }
    } else {
        Ok((None, count_arg(&args[0])?))
    }
}

/// Peel a trailing integer-class name (`zeros(2, 3, "int32")`) off the arg
/// list. Returns the remaining (dimension) args plus the class if present.
fn peel_int_class(args: &[Value]) -> (Vec<Value>, Option<IntClass>) {
    if let Some(Value::Str(s)) = args.last() {
        if let Some(cls) = IntClass::from_str(s) {
            return (args[..args.len() - 1].to_vec(), Some(cls));
        }
    }
    (args.to_vec(), None)
}

/// One size is n×n. An explicit second size is m×n.
fn square_if_one(m: Option<usize>, n: usize) -> (usize, usize) {
    match m {
        Some(rows) => (rows, n),
        None => (n, n),
    }
}

/// Square a single size, then refuse a product that cannot be allocated.
fn shape_2d(
    name: &str,
    m: Option<usize>,
    n: usize,
    elem: usize,
) -> Result<(usize, usize), ScriptError> {
    let (r, c) = square_if_one(m, n);
    require_elems(name, &[r, c], elem)?;
    Ok((r, c))
}

fn builtin_zeros(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (dims, cls) = peel_int_class(&args);
    check_args_range("zeros", &dims, 1, 2)?;
    let (m, n) = unpack_size_args(&dims, "zeros")?;
    let elem = if cls.is_some() {
        rustlab_core::ELEM_I128
    } else {
        rustlab_core::ELEM_F64
    };
    let (r, c) = shape_2d("zeros", m, n, elem)?;
    if let Some(cls) = cls {
        return Ok(Value::int_array(
            vec![0i128; r * c],
            r,
            c,
            cls,
            OverflowMode::Saturate,
        ));
    }
    Ok(Value::real_matrix(Array2::zeros((r, c))))
}

fn builtin_ones(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (dims, cls) = peel_int_class(&args);
    check_args_range("ones", &dims, 1, 2)?;
    let (m, n) = unpack_size_args(&dims, "ones")?;
    let elem = if cls.is_some() {
        rustlab_core::ELEM_I128
    } else {
        rustlab_core::ELEM_F64
    };
    let (r, c) = shape_2d("ones", m, n, elem)?;
    if let Some(cls) = cls {
        return Ok(Value::int_array(
            vec![1i128; r * c],
            r,
            c,
            cls,
            OverflowMode::Saturate,
        ));
    }
    Ok(Value::real_matrix(Array2::from_elem((r, c), 1.0)))
}

fn builtin_linspace(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("linspace", &args, 3)?;
    let start = arg_f64(&args[0])?;
    let stop = arg_f64(&args[1])?;
    let n = count_arg(&args[2])?;
    require_elems("linspace", &[n], rustlab_core::ELEM_C64)?;
    if n == 0 {
        return Ok(Value::Vector(Array1::zeros(0).into()));
    }
    if n == 1 {
        // Octave / MATLAB convention: linspace(a, b, 1) returns [b],
        // not [a] (numpy's choice). rustlab follows Octave for
        // ergonomic parity with curriculum scripts.
        return Ok(Value::Vector(
            Array1::from_vec(vec![Complex::new(stop, 0.0)]).into(),
        ));
    }
    let step = (stop - start) / (n - 1) as f64;
    let v: CVector = Array1::from_iter((0..n).map(|i| Complex::new(start + step * i as f64, 0.0)));
    Ok(Value::Vector(v.into()))
}

fn builtin_rand(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("rand", &args, 0, 2)?;
    let dist = Uniform::new(0.0_f64, 1.0);
    if args.is_empty() {
        // matlab: rand() returns a single scalar in [0, 1).
        return crate::eval::rng::with_rng(|rng| Ok(Value::Scalar(dist.sample(rng))));
    }
    let (m, n) = unpack_size_args(&args, "rand")?;
    let (r, c) = shape_2d("rand", m, n, rustlab_core::ELEM_F64)?;
    crate::eval::rng::with_rng(|rng| {
        let data: Vec<f64> = (0..r * c).map(|_| dist.sample(rng)).collect();
        Ok(Value::real_matrix(
            Array2::from_shape_vec((r, c), data).unwrap(),
        ))
    })
}

fn fill_standard_normal(n: usize) -> Vec<f64> {
    // One buffer, one borrow of the generator. `StandardNormal` is the
    // same Ziggurat stream `Normal::new(0, 1)` draws (that path is
    // `0 + 1 * z`), without building a distribution per call.
    let mut data = vec![0.0; n];
    crate::eval::rng::with_rng(|rng| {
        for x in &mut data {
            *x = rng.sample(StandardNormal);
        }
    });
    data
}

fn builtin_randn(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("randn", &args, 0, 2)?;
    if args.is_empty() {
        // matlab: randn() returns a single scalar from N(0, 1).
        let mut data = fill_standard_normal(1);
        return Ok(Value::Scalar(data.pop().unwrap_or(0.0)));
    }
    let (m, n) = unpack_size_args(&args, "randn")?;
    let (r, c) = shape_2d("randn", m, n, rustlab_core::ELEM_F64)?;
    let data = fill_standard_normal(r * c);
    Ok(Value::real_matrix(
        Array2::from_shape_vec((r, c), data).expect("randn shape"),
    ))
}

/// Unpack (m, n, p) from either 3 scalar args or one 3-element vector.
fn unpack_tensor3_shape(args: &[Value], name: &str) -> Result<(usize, usize, usize), ScriptError> {
    let (m, n, p) = match args.len() {
        3 => (
            count_arg(&args[0])?,
            count_arg(&args[1])?,
            count_arg(&args[2])?,
        ),
        1 => {
            if let Value::Vector(v) = &args[0] {
                if v.len() == 3 {
                    (count_c64(v[0])?, count_c64(v[1])?, count_c64(v[2])?)
                } else {
                    return Err(ScriptError::type_err(format!(
                        "{name}: expected (m, n, p) or a 3-element vector"
                    )));
                }
            } else {
                return Err(ScriptError::type_err(format!(
                    "{name}: expected (m, n, p) or a 3-element vector"
                )));
            }
        }
        n => {
            return Err(ScriptError::type_err(format!(
                "{name}: expected 1 or 3 arguments, got {n}"
            )))
        }
    };
    require_elems(name, &[m, n, p], rustlab_core::ELEM_C64)?;
    Ok((m, n, p))
}

fn builtin_zeros3(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (m, n, p) = unpack_tensor3_shape(&args, "zeros3")?;
    Ok(Value::Tensor3(Array3::<C64>::zeros((m, n, p)).into()))
}

fn builtin_ones3(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (m, n, p) = unpack_tensor3_shape(&args, "ones3")?;
    Ok(Value::Tensor3(
        Array3::<C64>::from_elem((m, n, p), Complex::new(1.0, 0.0)).into(),
    ))
}

fn builtin_rand3(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (m, n, p) = unpack_tensor3_shape(&args, "rand3")?;
    let dist = Uniform::new(0.0_f64, 1.0);
    let data: Vec<C64> = crate::eval::rng::with_rng(|rng| {
        (0..m * n * p)
            .map(|_| Complex::new(dist.sample(rng), 0.0))
            .collect()
    });
    Ok(Value::Tensor3(
        Array3::from_shape_vec((m, n, p), data).unwrap().into(),
    ))
}

fn builtin_randn3(args: Vec<Value>) -> Result<Value, ScriptError> {
    let (m, n, p) = unpack_tensor3_shape(&args, "randn3")?;
    let dist =
        Normal::new(0.0_f64, 1.0).map_err(|e| ScriptError::type_err(format!("randn3: {e}")))?;
    let data: Vec<C64> = crate::eval::rng::with_rng(|rng| {
        (0..m * n * p)
            .map(|_| Complex::new(dist.sample(rng), 0.0))
            .collect()
    });
    Ok(Value::Tensor3(
        Array3::from_shape_vec((m, n, p), data).unwrap().into(),
    ))
}

fn builtin_randi(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(
            "randi: expected randi(imax), randi(imax, n), randi(imax, m, n), randi([lo, hi], n), or randi([lo, hi], m, n)".to_string(),
        ));
    }
    // First arg: scalar imax → range [1, imax], or 2-element vector [lo, hi]
    let (lo, hi) = match &args[0] {
        Value::Vector(v) if v.len() >= 2 => (v[0].re as i64, v[1].re as i64),
        Value::Vector(v) if v.len() == 1 => (1i64, v[0].re as i64),
        _ => {
            let imax = arg_f64(&args[0])? as i64;
            (1i64, imax)
        }
    };
    if lo > hi {
        return Err(ScriptError::type_err(format!(
            "randi: lo ({lo}) must be <= hi ({hi})"
        )));
    }
    let shape = match args.len() {
        1 => None,
        2 => {
            let n = count_arg(&args[1])?;
            Some(shape_2d("randi", None, n, rustlab_core::ELEM_F64)?)
        }
        _ => {
            let rows = count_arg(&args[1])?;
            let cols = count_arg(&args[2])?;
            Some(shape_2d("randi", Some(rows), cols, rustlab_core::ELEM_F64)?)
        }
    };
    crate::eval::rng::with_rng(|rng| match shape {
        None => Ok(Value::Scalar(rng.gen_range(lo..=hi) as f64)),
        Some((rows, cols)) => {
            let data: Vec<f64> = (0..rows * cols)
                .map(|_| rng.gen_range(lo..=hi) as f64)
                .collect();
            Ok(Value::real_matrix(
                Array2::from_shape_vec((rows, cols), data).expect("randi shape"),
            ))
        }
    })
}

/// `seed(N)` — re-seed the shared RNG with a deterministic 64-bit value, so
/// every subsequent `rand` / `randn` / `randi` / `rand3` / `randn3` /
/// `sprand` call produces a reproducible sequence.
///
/// Process startup already uses seed `0` (MATLAB `rng('default')`
/// semantics). `seed()` with no arguments re-seeds from OS entropy
/// (same as `rng("shuffle")`).
fn builtin_seed(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        crate::eval::rng::seed_rng_from_entropy();
        return Ok(Value::None);
    }
    if args.len() != 1 {
        return Err(ScriptError::type_err(
            "seed: expected seed() or seed(N) where N is a non-negative integer".to_string(),
        ));
    }
    let s = arg_f64(&args[0])?;
    if !s.is_finite() || s < 0.0 || s.fract() != 0.0 {
        return Err(ScriptError::type_err(format!(
            "seed: expected a non-negative integer, got {s}"
        )));
    }
    crate::eval::rng::seed_rng(s as u64);
    Ok(Value::None)
}

/// `rng` — MATLAB-style front end for [`builtin_seed`].
///
/// `rng(seed)` and `rng("default")` (seed 0) restart the stream at that seed.
/// `rng("shuffle")` re-seeds from OS entropy. `s = rng()` returns a struct
/// with fields `Type` (`"twister"`) and `Seed`. Passing that struct back to
/// `rng(s)` restarts at `Seed`; it does not resume a half-consumed `StdRng`,
/// which has no stable serializable position. The only generator name
/// accepted is `"twister"` (or `"default"`).
fn builtin_rng(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Ok(rng_state_value());
    }
    if args.len() > 2 {
        return Err(ScriptError::type_err(
            "rng: expected rng(), rng(seed), rng(\"shuffle\"), rng(\"default\"), or rng(seed, \"twister\")"
                .to_string(),
        ));
    }
    if args.len() == 2 {
        let gen = arg_str(&args[1])?;
        if !matches!(gen.to_lowercase().as_str(), "twister" | "default") {
            return Err(ScriptError::type_err(format!(
                "rng: unsupported generator '{gen}' (only \"twister\" is available)"
            )));
        }
    }
    apply_rng_setting(&args[0])?;
    Ok(Value::None)
}

fn rng_state_value() -> Value {
    let mut map = HashMap::new();
    map.insert("Type".to_string(), Value::Str("twister".to_string()));
    let seed = match crate::eval::rng::current_master_seed() {
        Some(s) => Value::Scalar(s as f64),
        // Entropy mode has no master seed. NaN marks "not an explicit seed"
        // so rng(s) after rng("shuffle") shuffles again instead of pinning 0.
        None => Value::Scalar(f64::NAN),
    };
    map.insert("Seed".to_string(), seed);
    Value::Struct(map)
}

fn apply_rng_setting(arg: &Value) -> Result<(), ScriptError> {
    match arg {
        Value::Struct(map) => {
            let seed = map.get("Seed").ok_or_else(|| {
                ScriptError::type_err("rng: struct must have a Seed field".to_string())
            })?;
            let s = arg_f64(&seed)?;
            if s.is_nan() {
                crate::eval::rng::seed_rng_from_entropy();
                return Ok(());
            }
            apply_rng_number(s)
        }
        Value::Str(s) => match s.to_lowercase().as_str() {
            "shuffle" => {
                crate::eval::rng::seed_rng_from_entropy();
                Ok(())
            }
            "default" | "twister" => {
                crate::eval::rng::seed_rng(0);
                Ok(())
            }
            other => Err(ScriptError::type_err(format!(
                "rng: expected a seed, \"shuffle\", or \"default\", got \"{other}\""
            ))),
        },
        other => {
            let s = other
                .to_scalar()
                .map_err(|e| ScriptError::type_err(format!("rng: {e}")))?;
            apply_rng_number(s)
        }
    }
}

fn apply_rng_number(s: f64) -> Result<(), ScriptError> {
    if !s.is_finite() || s < 0.0 || s.fract() != 0.0 {
        return Err(ScriptError::type_err(format!(
            "rng: expected a non-negative integer seed, got {s}"
        )));
    }
    crate::eval::rng::seed_rng(s as u64);
    Ok(())
}

/// `nproc()` — number of logical CPUs available to the process.
///
/// Returns the value of `std::thread::available_parallelism()`, which:
///   * On Linux respects cgroup CPU quotas (Docker containers see their
///     allocated slice, not the host count).
///   * On macOS reports total CPUs including efficiency cores.
///   * On Windows reports active processor count.
///
/// This is the same number rayon's global thread pool sizes itself to,
/// so it's also the pool size `parmap` uses. Falls back to 1 if the
/// OS lookup somehow fails.
///
/// Cheap to call; doesn't spawn any threads itself.
fn builtin_nproc(args: Vec<Value>) -> Result<Value, ScriptError> {
    if !args.is_empty() {
        return Err(ScriptError::type_err(
            "nproc: takes no arguments".to_string(),
        ));
    }
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    Ok(Value::Scalar(n as f64))
}

fn builtin_histogram(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 2 {
        return Err(ScriptError::type_err(
            "histogram: expected histogram(v) or histogram(v, n_bins)".to_string(),
        ));
    }
    let data = to_real_vector(&args[0])?;
    let n_bins = if args.len() == 2 {
        arg_usize(&args[1])?
    } else {
        10
    };
    plot_histogram(&data, n_bins, "Histogram").map_err(|e| ScriptError::type_err(e.to_string()))?;
    // Statement position (nargout == 0): stay silent — echoing the 2×n
    // bin matrix into notebook/REPL output is noise. `h = histogram(v)`
    // still returns bin centers (row 1) and counts (row 2).
    if nargout == 0 {
        return Ok(Value::None);
    }
    let (centers, counts, _) = compute_histogram(&data, n_bins);
    Ok(Value::Matrix(histogram_matrix(&centers, &counts).into()))
}

/// Detect the matlab-style empty-matrix placeholder used in `min(M, [], dim)`
/// and `max(M, [], dim)` to disambiguate the axis form from the 2-scalar
/// elementwise comparison form.
fn is_empty_matrix_placeholder(v: &Value) -> bool {
    match v {
        Value::Matrix(m) => m.is_empty(),
        Value::Vector(arr) => arr.is_empty(),
        _ => false,
    }
}

/// Comparison-key rule for `max` / `min` / `argmax` / `argmin`:
/// purely-real input → compare by real value; any complex element → compare
/// by magnitude `|z|`. Diverges from MATLAB on equal magnitudes (we use
/// first-occurrence; MATLAB falls back to phase angle).
fn extremum_key(c: C64, all_real: bool) -> f64 {
    if all_real {
        c.re
    } else {
        c.norm()
    }
}

/// True when every element of a numeric value is purely real. Used to pick
/// the real-vs-magnitude comparison key across *both* operands of the
/// elementwise `max(a, b)` / `min(a, b)` form.
fn value_all_real(v: &Value) -> bool {
    match v {
        Value::Complex(c) => c.im == 0.0,
        Value::Vector(x) => x.iter().all(|c| c.im == 0.0),
        Value::Matrix(m) => m.iter().all(|c| c.im == 0.0),
        _ => true,
    }
}

/// Vector / 1-D-matrix fold for `max` / `min` returning `(value, 1-based idx)`.
/// Skips NaN keys (treated as missing, MATLAB-compatible). Returns the
/// first-occurrence on ties. Errors if every key is NaN.
fn vec_extremum_with_index(
    elems: &[C64],
    is_max: bool,
    fn_name: &str,
) -> Result<(C64, usize), ScriptError> {
    let all_real = elems.iter().all(|c| c.im == 0.0);
    let mut best: Option<(C64, f64, usize)> = None;
    for (i, &c) in elems.iter().enumerate() {
        let k = extremum_key(c, all_real);
        if k.is_nan() {
            continue;
        }
        match best {
            None => best = Some((c, k, i)),
            Some((_, bk, _)) => {
                let take = if is_max { k > bk } else { k < bk };
                if take {
                    best = Some((c, k, i));
                }
            }
        }
    }
    match best {
        Some((c, _, i)) => Ok((c, i + 1)),
        None => Err(ScriptError::runtime(format!(
            "{}: input is all NaN",
            fn_name
        ))),
    }
}

/// Per-axis fold for `max` / `min` on an M×N matrix. Returns a tuple of
/// (values, indices) with shapes:
///   dim == 1 → 1×N row of column extrema, 1×N row of row indices.
///   dim == 2 → M×1 column of row extrema, M×1 column of column indices.
fn matrix_axis_extremum_with_index(
    m: &CMatrix,
    dim: usize,
    is_max: bool,
    fn_name: &str,
) -> Result<(Value, Value), ScriptError> {
    let nrows = m.nrows();
    let ncols = m.ncols();
    let all_real = m.iter().all(|c| c.im == 0.0);
    let len = if dim == 1 { ncols } else { nrows };
    let mut best_val: Vec<Option<C64>> = vec![None; len];
    let mut best_key = vec![f64::NAN; len];
    let mut best_idx = vec![0usize; len];

    for ((i, j), &c) in m.indexed_iter() {
        let bucket = if dim == 1 { j } else { i };
        let this_idx = if dim == 1 { i } else { j };
        let k = extremum_key(c, all_real);
        if k.is_nan() {
            continue;
        }
        match best_val[bucket] {
            None => {
                best_val[bucket] = Some(c);
                best_key[bucket] = k;
                best_idx[bucket] = this_idx;
            }
            Some(_) => {
                let take = if is_max {
                    k > best_key[bucket]
                } else {
                    k < best_key[bucket]
                };
                if take {
                    best_val[bucket] = Some(c);
                    best_key[bucket] = k;
                    best_idx[bucket] = this_idx;
                }
            }
        }
    }

    if best_val.iter().any(|x| x.is_none()) {
        return Err(ScriptError::runtime(format!(
            "{}: a {} contains only NaN values",
            fn_name,
            if dim == 1 { "column" } else { "row" }
        )));
    }

    let val_data: Vec<C64> = best_val.into_iter().map(|x| x.unwrap()).collect();
    let idx_data: Vec<C64> = best_idx
        .into_iter()
        .map(|k| Complex::new((k + 1) as f64, 0.0))
        .collect();
    let (sr, sc) = if dim == 1 { (1, ncols) } else { (nrows, 1) };
    Ok((
        Value::Matrix(
            Array2::from_shape_vec((sr, sc), val_data)
                .map_err(|e| ScriptError::runtime(e.to_string()))?
                .into(),
        ),
        Value::Matrix(
            Array2::from_shape_vec((sr, sc), idx_data)
                .map_err(|e| ScriptError::runtime(e.to_string()))?
                .into(),
        ),
    ))
}

/// Reduce an `M×N` matrix's columns or rows for the value-only path
/// (`m = max(M)`, `m = min(M)`). Skips NaN entries; errors if any
/// column/row is entirely NaN.
fn matrix_axis_extremum(
    m: &CMatrix,
    dim: usize,
    is_max: bool,
    fn_name: &str,
) -> Result<Value, ScriptError> {
    let (val, _) = matrix_axis_extremum_with_index(m, dim, is_max, fn_name)?;
    Ok(val)
}

fn builtin_min_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    builtin_extremum_nargout(args, nargout, false, "min")
}

fn builtin_max_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    builtin_extremum_nargout(args, nargout, true, "max")
}

/// Shared body for `max` / `min`. `is_max == true` selects max, false → min.
///
/// Comparison key (see `extremum_key`):
///   - purely real input → real value.
///   - any complex element → magnitude `|z|` (diverges from MATLAB on equal
///     magnitudes; rustlab uses first-occurrence, MATLAB uses phase angle).
/// NaN entries are skipped during the fold (MATLAB-compatible). All-NaN
/// inputs error explicitly.
///
/// The two-argument form (`max(a, b)`) is elementwise over any mix of
/// scalars, vectors, and matrices with `+`-style implicit expansion; per
/// element, a NaN loses to any non-NaN partner.
///
/// Multi-return (`nargout >= 2`) is only valid for the single-vector / matrix
/// forms and the 3-arg axis form. The two-argument elementwise form
/// (`max(a, b)`) errors on multi-return; index has no defined meaning there.
/// Elementwise `max(a, b)` / `min(a, b)` when both operands are real-stored
/// arrays of one shape, or one is a real scalar. Same rule as the complex
/// path on real data (a NaN loses, a tie keeps `a`), without widening, and
/// the result stays real-stored. `None` sends every other case there.
fn minmax_real_stored(a: &Value, b: &Value, is_max: bool) -> Option<Value> {
    if is_max {
        minmax_real_stored_as::<true>(a, b)
    } else {
        minmax_real_stored_as::<false>(a, b)
    }
}

fn minmax_real_stored_as<const IS_MAX: bool>(a: &Value, b: &Value) -> Option<Value> {
    // A comparison with NaN is false, so a NaN `y` keeps `x`. Written as one
    // select per element so the loop vectorizes.
    let pick = |x: f64, y: f64| -> f64 {
        let take_y = x.is_nan() | if IS_MAX { y > x } else { y < x };
        if take_y {
            y
        } else {
            x
        }
    };
    let zip = |xs: &[f64], ys: &[f64]| -> Vec<f64> {
        xs.iter().zip(ys).map(|(&x, &y)| pick(x, y)).collect()
    };
    let left = |xs: &[f64], y: f64| -> Vec<f64> { xs.iter().map(|&x| pick(x, y)).collect() };
    let right = |x: f64, ys: &[f64]| -> Vec<f64> { ys.iter().map(|&y| pick(x, y)).collect() };
    let matrix = |shape: &[usize], d: Vec<f64>| -> Option<Value> {
        Some(Value::real_matrix(
            Array2::from_shape_vec((shape[0], shape[1]), d).ok()?,
        ))
    };
    match (a, b) {
        (Value::Matrix(x), Value::Matrix(y)) if Shared::shape(x) == Shared::shape(y) => matrix(
            Shared::shape(x),
            zip(Shared::real_slice(x)?, Shared::real_slice(y)?),
        ),
        (Value::Matrix(x), Value::Scalar(y)) => {
            matrix(Shared::shape(x), left(Shared::real_slice(x)?, *y))
        }
        (Value::Scalar(x), Value::Matrix(y)) => {
            matrix(Shared::shape(y), right(*x, Shared::real_slice(y)?))
        }
        (Value::Vector(x), Value::Vector(y)) if Shared::len(x) == Shared::len(y) => {
            Some(Value::real_vector(Array1::from_vec(zip(
                Shared::real_slice(x)?,
                Shared::real_slice(y)?,
            ))))
        }
        (Value::Vector(x), Value::Scalar(y)) => Some(Value::real_vector(Array1::from_vec(left(
            Shared::real_slice(x)?,
            *y,
        )))),
        (Value::Scalar(x), Value::Vector(y)) => Some(Value::real_vector(Array1::from_vec(right(
            *x,
            Shared::real_slice(y)?,
        )))),
        _ => None,
    }
}

fn builtin_extremum_nargout(
    args: Vec<Value>,
    nargout: usize,
    is_max: bool,
    fn_name: &str,
) -> Result<Value, ScriptError> {
    check_args_range(fn_name, &args, 1, 3)?;
    if args.len() == 2 {
        if let Some(r) = tensor3_lift::lift(fn_name, &args, ScriptError::type_err, |a| {
            builtin_extremum_nargout(a, nargout, is_max, fn_name)
        }) {
            return r;
        }
    }

    // 3-arg axis form: max(M, [], dim) — matlab convention.
    if args.len() == 3 {
        if !is_empty_matrix_placeholder(&args[1]) {
            return Err(ScriptError::type_err(format!(
                "{}: 3-arg form is {}(M, [], dim); 2nd argument must be the empty matrix []",
                fn_name, fn_name
            )));
        }
        let dim = args[2]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("{}: dim: {}", fn_name, e)))?
            as i64;
        if dim != 1 && dim != 2 {
            return Err(ScriptError::type_err(format!(
                "{}: dim must be 1 or 2, got {}",
                fn_name, dim
            )));
        }
        return match &args[0] {
            Value::Matrix(m) if !m.is_empty() => {
                let nrows = m.nrows();
                let ncols = m.ncols();
                // 1×N / N×1 follow the vector rule: reducing the length-1
                // axis is the identity; reducing the long axis is a scalar.
                if (nrows == 1 || ncols == 1)
                    && reduction_along_singleton(nrows, ncols, dim as usize)
                {
                    if nargout >= 2 {
                        let idx = Value::Matrix(
                            Array2::from_elem((nrows, ncols), Complex::new(1.0, 0.0)).into(),
                        );
                        Ok(Value::Tuple(vec![Value::Matrix(m.clone()), idx]))
                    } else {
                        Ok(Value::Matrix(m.clone()))
                    }
                } else if nrows == 1 || ncols == 1 {
                    let elems: Vec<C64> = m.iter().copied().collect();
                    let (val, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
                    if nargout >= 2 {
                        Ok(Value::Tuple(vec![
                            value_from_c64(val),
                            Value::Scalar(idx as f64),
                        ]))
                    } else {
                        Ok(value_from_c64(val))
                    }
                } else if nargout >= 2 {
                    let (vals, idx) =
                        matrix_axis_extremum_with_index(m, dim as usize, is_max, fn_name)?;
                    Ok(Value::Tuple(vec![vals, idx]))
                } else {
                    matrix_axis_extremum(m, dim as usize, is_max, fn_name)
                }
            }
            Value::Vector(v) if !v.is_empty() => {
                // Treat a vector as 1×N row: dim=1 reduces each column (length 1 each)
                // → identity; dim=2 reduces along the row → scalar.
                if dim == 1 {
                    if nargout >= 2 {
                        let n = v.len();
                        let ones: Vec<C64> = (0..n).map(|_| Complex::new(1.0, 0.0)).collect();
                        Ok(Value::Tuple(vec![
                            args[0].clone(),
                            Value::Vector(Array1::from_vec(ones).into()),
                        ]))
                    } else {
                        Ok(args[0].clone())
                    }
                } else {
                    let elems: Vec<C64> = v.iter().copied().collect();
                    let (val, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
                    if nargout >= 2 {
                        Ok(Value::Tuple(vec![
                            value_from_c64(val),
                            Value::Scalar(idx as f64),
                        ]))
                    } else {
                        Ok(value_from_c64(val))
                    }
                }
            }
            Value::Scalar(_) => {
                if nargout >= 2 {
                    Ok(Value::Tuple(vec![args[0].clone(), Value::Scalar(1.0)]))
                } else {
                    Ok(args[0].clone())
                }
            }
            other => Err(ScriptError::type_err(format!(
                "{}: argument must be a non-empty matrix or vector, got {}",
                fn_name,
                other.type_name()
            ))),
        };
    }

    // Two-argument elementwise form: max(a, b) / min(a, b) on any mix of
    // scalars, vectors, and matrices, with the same implicit-expansion
    // (broadcast) rules as `+`. Multi-return is undefined for elementwise
    // comparison and errors below.
    if args.len() == 2 {
        if nargout >= 2 {
            return Err(ScriptError::type_err(format!(
                "{0}: multi-return form is not defined for the elementwise two-argument form; use [m, i] = {0}(v) on a single vector",
                fn_name
            )));
        }
        if let Some(v) = minmax_real_stored(&args[0], &args[1], is_max) {
            return Ok(v);
        }
        let all_real = value_all_real(&args[0]) && value_all_real(&args[1]);
        let pick = |x: C64, y: C64| -> C64 {
            let kx = extremum_key(x, all_real);
            let ky = extremum_key(y, all_real);
            // NaN entries lose to any non-NaN partner (both NaN → NaN).
            if kx.is_nan() {
                return y;
            }
            if ky.is_nan() {
                return x;
            }
            let take_y = if is_max { ky > kx } else { ky < kx };
            if take_y {
                y
            } else {
                x
            }
        };
        return Value::zip_broadcast(&args[0], &args[1], pick)
            .map_err(|e| ScriptError::type_err(format!("{}: {}", fn_name, e)));
    }

    // Single-argument form: vector, matrix, or scalar.
    match &args[0] {
        Value::Vector(v) if !v.is_empty() => {
            let elems: Vec<C64> = v.iter().copied().collect();
            let (val, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
            if nargout >= 2 {
                Ok(Value::Tuple(vec![
                    value_from_c64(val),
                    Value::Scalar(idx as f64),
                ]))
            } else {
                Ok(value_from_c64(val))
            }
        }
        Value::Matrix(m) if !m.is_empty() => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            // 1-D-shaped matrix → flat reduction → scalar value (and scalar index).
            if nrows == 1 || ncols == 1 {
                let elems: Vec<C64> = m.iter().copied().collect();
                let (val, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
                if nargout >= 2 {
                    Ok(Value::Tuple(vec![
                        value_from_c64(val),
                        Value::Scalar(idx as f64),
                    ]))
                } else {
                    Ok(value_from_c64(val))
                }
            } else if nargout >= 2 {
                let (vals, idx) = matrix_axis_extremum_with_index(m, 1, is_max, fn_name)?;
                Ok(Value::Tuple(vec![vals, idx]))
            } else {
                matrix_axis_extremum(m, 1, is_max, fn_name)
            }
        }
        Value::Scalar(s) => {
            if nargout >= 2 {
                Ok(Value::Tuple(vec![Value::Scalar(*s), Value::Scalar(1.0)]))
            } else {
                Ok(Value::Scalar(*s))
            }
        }
        _ => Err(ScriptError::type_err(format!(
            "{}: argument must be a non-empty vector, matrix, or scalar",
            fn_name
        ))),
    }
}

/// Pack a `C64` back into a `Value` — `Scalar` if purely real, `Complex` otherwise.
fn value_from_c64(c: C64) -> Value {
    if c.im == 0.0 {
        Value::Scalar(c.re)
    } else {
        Value::Complex(c)
    }
}

/// sleep(seconds) — pause execution for the given duration
fn builtin_sleep(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("sleep", &args, 1)?;
    let secs = match &args[0] {
        Value::Scalar(s) => *s,
        _ => {
            return Err(ScriptError::type_err(
                "sleep: argument must be a scalar (seconds)".to_string(),
            ))
        }
    };
    if secs < 0.0 {
        return Err(ScriptError::type_err(
            "sleep: duration must be non-negative".to_string(),
        ));
    }
    std::thread::sleep(std::time::Duration::from_secs_f64(secs));
    Ok(Value::Scalar(0.0))
}

thread_local! {
    /// Wall-clock start set by the most recent `tic()`. A later `tic()`
    /// resets it; `toc()` reads without clearing so it can be called
    /// repeatedly against the same start. Thread-local, so a `tic` inside
    /// a parallel worker times that worker only.
    static TIC_START: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

/// tic() — start (or restart) the wall-clock stopwatch. Silent.
fn builtin_tic(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("tic", &args, 0)?;
    TIC_START.with(|t| t.set(Some(std::time::Instant::now())));
    Ok(Value::None)
}

/// toc() — elapsed seconds since the last tic(). Does not clear the
/// stopwatch; errors if tic() was never called.
fn builtin_toc(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("toc", &args, 0)?;
    match TIC_START.with(|t| t.get()) {
        Some(start) => Ok(Value::Scalar(start.elapsed().as_secs_f64())),
        None => Err(ScriptError::runtime(
            "toc: no stopwatch running — call tic() first".to_string(),
        )),
    }
}

fn builtin_error(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("error", &args, 1)?;
    let msg = match &args[0] {
        Value::Str(s) => s.clone(),
        other => format!("{}", other),
    };
    Err(ScriptError::runtime(msg))
}

/// mean(v) — average of all elements of a vector / 1-D-shaped matrix → scalar.
/// mean(M) — average along dim 1 (columns) → row matrix `1×ncols`.
/// mean(M, 1) / mean(M, 2) — explicit axis.
fn builtin_mean(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(v) = real_sum_mean(&args, true) {
        return Ok(v);
    }
    dispatch_matrix_reduction(
        "mean",
        &args,
        |elems| {
            if elems.is_empty() {
                return Err(ScriptError::type_err(
                    "mean: argument must be a non-empty vector, matrix, or scalar".to_string(),
                ));
            }
            let s = crate::eval::elementwise::sum_c64(elems);
            Ok(complex_to_value(s / elems.len() as f64))
        },
        |m, dim| {
            matrix_axis_collect_then(m, dim, |slice| {
                slice.iter().copied().sum::<C64>() / slice.len() as f64
            })
        },
    )
}

/// Median of a slice of complex values, comparing by real part.
/// A NaN real part makes the result NaN (MATLAB `'includenan'`). `Inf`
/// sorts as a value. Comparing with `partial_cmp().unwrap()` panics on NaN.
fn median_of_real_slice(vals: &[C64]) -> f64 {
    if vals.is_empty() || vals.iter().any(|c| c.re.is_nan() || c.im.is_nan()) {
        return f64::NAN;
    }
    let mut reals: Vec<f64> = vals.iter().map(|c| c.re).collect();
    reals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = reals.len();
    if n % 2 == 1 {
        reals[n / 2]
    } else {
        (reals[n / 2 - 1] + reals[n / 2]) / 2.0
    }
}

fn input_has_nonzero_imag(v: &Value) -> bool {
    match v {
        Value::Complex(c) => c.im != 0.0 && !c.im.is_nan(),
        Value::Vector(a) => a.iter().any(|z| z.im != 0.0 && !z.im.is_nan()),
        Value::Matrix(m) => m.iter().any(|z| z.im != 0.0 && !z.im.is_nan()),
        _ => false,
    }
}

fn empty_axis_nans(nrows: usize, ncols: usize, dim: usize) -> Value {
    if nrows == 0 && ncols == 0 {
        return Value::Scalar(f64::NAN);
    }
    if dim == 1 {
        if ncols == 0 {
            Value::real_matrix(Array2::zeros((1, 0)))
        } else {
            Value::real_matrix(Array2::from_elem((1, ncols), f64::NAN))
        }
    } else if nrows == 0 {
        Value::real_matrix(Array2::zeros((0, 1)))
    } else {
        Value::real_matrix(Array2::from_elem((nrows, 1), f64::NAN))
    }
}

/// median(v) — middle value of a vector / 1-D-shaped matrix → scalar.
/// median(M) — column medians → row matrix `1×ncols`.
/// median(M, 1) / median(M, 2) — explicit axis.
fn builtin_median(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("median", &args, 1, 2)?;
    if input_has_nonzero_imag(&args[0]) {
        return Err(ScriptError::type_err(
            "median: not defined for complex input".to_string(),
        ));
    }
    let dim_arg = parse_reduction_dim("median", &args)?;
    match &args[0] {
        Value::Vector(v) if v.is_empty() => return Ok(Value::Scalar(f64::NAN)),
        Value::Matrix(m) if m.nrows() == 0 || m.ncols() == 0 => {
            return Ok(empty_axis_nans(m.nrows(), m.ncols(), dim_arg.unwrap_or(1)));
        }
        _ => {}
    }
    dispatch_matrix_reduction(
        "median",
        &args,
        |elems| Ok(Value::Scalar(median_of_real_slice(elems))),
        |m, dim| {
            matrix_axis_collect_then(m, dim, |slice| {
                Complex::new(median_of_real_slice(slice), 0.0)
            })
        },
    )
}

fn builtin_std(args: Vec<Value>) -> Result<Value, ScriptError> {
    std_or_var("std", &args, false)
}

fn builtin_var(args: Vec<Value>) -> Result<Value, ScriptError> {
    std_or_var("var", &args, true)
}

/// `std` / `var`. `w` is 0 (divide by n−1), 1 (divide by n), or a weight
/// vector (divide by the sum of the weights). `dim` is the third argument.
fn std_or_var(name: &str, args: &[Value], as_var: bool) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(format!(
            "{name}: expected 1 to 3 arguments, got {}",
            args.len()
        )));
    }
    let weight = if args.len() >= 2 {
        super::order_stats::parse_weight(name, &args[1])?
    } else {
        super::order_stats::Weight::Sample
    };
    let dim_arg = if args.len() == 3 {
        Some(reduction_dim_value(name, &args[2])?)
    } else {
        None
    };
    let dev = |slice: &[C64]| -> Result<f64, ScriptError> {
        let var = super::order_stats::variance(name, slice, &weight)?;
        Ok(if as_var { var } else { var.sqrt() })
    };
    match &args[0] {
        Value::Scalar(_) | Value::Int { .. } | Value::Complex(_) => {
            let z = match &args[0] {
                Value::Complex(c) => *c,
                Value::Int { data, .. } => C64::new(*data as f64, 0.0),
                Value::Scalar(s) => C64::new(*s, 0.0),
                _ => unreachable!(),
            };
            if let super::order_stats::Weight::Vector(w) = &weight {
                if w.len() != 1 {
                    return Err(ScriptError::type_err(format!(
                        "{name}: weight vector has length {} but the axis has length 1",
                        w.len()
                    )));
                }
            }
            Ok(Value::Scalar(dev(&[z])?))
        }
        Value::Vector(v) => {
            // A vector is a row. Dim 1 is one observation per column:
            // 0 when that sample is finite, NaN when it is Inf or NaN.
            if dim_arg == Some(1) {
                let finite: Vec<bool> = if let Some(re) = Shared::real_slice(v) {
                    re.iter().map(|x| x.is_finite()).collect()
                } else {
                    v.iter()
                        .map(|z| z.re.is_finite() && z.im.is_finite())
                        .collect()
                };
                let data = one_observation_values(name, &weight, &finite, as_var)?;
                return Ok(Value::real_vector(ndarray::Array1::from_vec(data)));
            }
            if let Some(re) = Shared::real_slice(v) {
                let var = super::order_stats::variance_f64(name, re, &weight)?;
                return Ok(Value::Scalar(if as_var { var } else { var.sqrt() }));
            }
            let elems: Vec<C64> = v.iter().copied().collect();
            Ok(Value::Scalar(dev(&elems)?))
        }
        Value::Matrix(m) => {
            if let Some(re) = Shared::real_slice(m) {
                let shape = Shared::shape(m);
                matrix_std_real(name, re, shape[0], shape[1], dim_arg, &weight, as_var)
            } else {
                matrix_std(name, m, dim_arg, &weight, as_var)
            }
        }
        Value::IntArray {
            data, rows, cols, ..
        } => {
            let m = Value::int_array_to_cmatrix(data, *rows, *cols);
            matrix_std(name, &m, dim_arg, &weight, as_var)
        }
        other => Err(ScriptError::type_err(format!(
            "{name}: unsupported type {}",
            other.type_name()
        ))),
    }
}

fn reduction_dim_value(name: &str, v: &Value) -> Result<usize, ScriptError> {
    let d = v
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("{name}: dim: {e}")))? as i64;
    if d != 1 && d != 2 {
        return Err(ScriptError::type_err(format!(
            "{name}: dim must be 1 or 2, got {d}"
        )));
    }
    Ok(d as usize)
}

/// One observation along the reduced axis. A finite sample is 0. `Inf`
/// and `NaN` are NaN (`std(Inf)` / `var(Inf)`). A weight vector must have
/// length 1; a zero weight is NaN.
fn one_observation_values(
    name: &str,
    weight: &super::order_stats::Weight,
    finite: &[bool],
    as_var: bool,
) -> Result<Vec<f64>, ScriptError> {
    let zero_weight = match weight {
        super::order_stats::Weight::Vector(w) => {
            if w.len() != 1 {
                return Err(ScriptError::type_err(format!(
                    "{name}: weight vector has length {} but the axis has length 1",
                    w.len()
                )));
            }
            if w.iter().any(|wi| !wi.is_finite() || *wi < 0.0) {
                return Err(ScriptError::type_err(format!(
                    "{name}: weights must be finite and nonnegative"
                )));
            }
            w[0] == 0.0
        }
        _ => false,
    };
    Ok(finite
        .iter()
        .map(|&ok| {
            let var = if zero_weight || !ok { f64::NAN } else { 0.0 };
            if as_var {
                var
            } else {
                var.sqrt()
            }
        })
        .collect())
}

fn matrix_std_real(
    name: &str,
    re: &[f64],
    nrows: usize,
    ncols: usize,
    dim_arg: Option<usize>,
    weight: &super::order_stats::Weight,
    as_var: bool,
) -> Result<Value, ScriptError> {
    let dev = |slice: &[f64]| -> Result<f64, ScriptError> {
        let var = super::order_stats::variance_f64(name, slice, weight)?;
        Ok(if as_var { var } else { var.sqrt() })
    };
    if nrows == 0 && ncols == 0 {
        return Ok(Value::Scalar(f64::NAN));
    }
    if nrows == 1 && ncols == 1 {
        return Ok(Value::Scalar(dev(&[re[0]])?));
    }
    let one_d = nrows <= 1 || ncols <= 1;
    let dim = dim_arg.unwrap_or(if nrows == 1 && ncols != 1 { 2 } else { 1 });
    if one_d
        && !reduction_along_singleton(nrows.max(1), ncols.max(1), dim)
        && nrows > 0
        && ncols > 0
    {
        return Ok(Value::Scalar(dev(re)?));
    }
    if nrows == 0 || ncols == 0 {
        return Ok(empty_axis_nans(nrows, ncols, dim));
    }
    if reduction_along_singleton(nrows, ncols, dim) {
        let finite: Vec<bool> = if dim == 1 {
            (0..ncols).map(|j| re[j].is_finite()).collect()
        } else {
            (0..nrows).map(|i| re[i * ncols].is_finite()).collect()
        };
        let data = one_observation_values(name, weight, &finite, as_var)?;
        let shape = if dim == 1 { (1, ncols) } else { (nrows, 1) };
        return Ok(Value::real_matrix(
            Array2::from_shape_vec(shape, data).expect("std shape"),
        ));
    }
    let mut tmp = Vec::new();
    let data: Result<Vec<f64>, ScriptError> = if dim == 1 {
        tmp.resize(nrows, 0.0);
        (0..ncols)
            .map(|j| {
                for i in 0..nrows {
                    tmp[i] = re[i * ncols + j];
                }
                dev(&tmp)
            })
            .collect()
    } else {
        (0..nrows)
            .map(|i| dev(&re[i * ncols..(i + 1) * ncols]))
            .collect()
    };
    let data = data?;
    let shape = if dim == 1 { (1, ncols) } else { (nrows, 1) };
    Ok(Value::real_matrix(
        Array2::from_shape_vec(shape, data).expect("std shape"),
    ))
}

fn matrix_std(
    name: &str,
    m: &CMatrix,
    dim_arg: Option<usize>,
    weight: &super::order_stats::Weight,
    as_var: bool,
) -> Result<Value, ScriptError> {
    let (nrows, ncols) = (m.nrows(), m.ncols());
    let dev = |slice: &[C64]| -> Result<f64, ScriptError> {
        let var = super::order_stats::variance(name, slice, weight)?;
        Ok(if as_var { var } else { var.sqrt() })
    };
    if nrows == 0 && ncols == 0 {
        return Ok(Value::Scalar(f64::NAN));
    }
    if nrows == 1 && ncols == 1 {
        return Ok(Value::Scalar(dev(&[m[[0, 0]]])?));
    }
    let one_d = nrows <= 1 || ncols <= 1;
    let dim = dim_arg.unwrap_or(if nrows == 1 && ncols != 1 { 2 } else { 1 });
    // A 1×n row or n×1 column reduces to a scalar along its long axis.
    if one_d
        && !reduction_along_singleton(nrows.max(1), ncols.max(1), dim)
        && nrows > 0
        && ncols > 0
    {
        let elems: Vec<C64> = m.iter().copied().collect();
        return Ok(Value::Scalar(dev(&elems)?));
    }
    if nrows == 0 || ncols == 0 {
        return Ok(empty_axis_nans(nrows, ncols, dim));
    }
    if reduction_along_singleton(nrows, ncols, dim) {
        let finite: Vec<bool> = if dim == 1 {
            (0..ncols)
                .map(|j| {
                    let z = m[[0, j]];
                    z.re.is_finite() && z.im.is_finite()
                })
                .collect()
        } else {
            (0..nrows)
                .map(|i| {
                    let z = m[[i, 0]];
                    z.re.is_finite() && z.im.is_finite()
                })
                .collect()
        };
        let data = one_observation_values(name, weight, &finite, as_var)?;
        let shape = if dim == 1 { (1, ncols) } else { (nrows, 1) };
        return Ok(Value::real_matrix(
            Array2::from_shape_vec(shape, data).expect("std shape"),
        ));
    }
    let data: Result<Vec<f64>, ScriptError> = if dim == 1 {
        (0..ncols)
            .map(|j| {
                let col: Vec<C64> = (0..nrows).map(|i| m[[i, j]]).collect();
                dev(&col)
            })
            .collect()
    } else {
        (0..nrows)
            .map(|i| {
                let row: Vec<C64> = (0..ncols).map(|j| m[[i, j]]).collect();
                dev(&row)
            })
            .collect()
    };
    let data = data?;
    let shape = if dim == 1 { (1, ncols) } else { (nrows, 1) };
    Ok(Value::real_matrix(
        Array2::from_shape_vec(shape, data).expect("std shape"),
    ))
}

/// Parse the optional `dim` argument (1 or 2) used by matrix-axis reducers.
fn parse_reduction_dim(name: &str, args: &[Value]) -> Result<Option<usize>, ScriptError> {
    if args.len() < 2 {
        return Ok(None);
    }
    let d = args[1]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("{}: dim: {}", name, e)))? as i64;
    if d != 1 && d != 2 {
        return Err(ScriptError::type_err(format!(
            "{}: dim must be 1 or 2, got {}",
            name, d
        )));
    }
    Ok(Some(d as usize))
}

/// A reduction (`sum`, `mean`, `prod`, and the callers below) drops an
/// imaginary part below `1e-12`. That part is accumulated roundoff when
/// the mathematical result is real. A stored sample uses
/// [`Value::from_c64`], which keeps every nonzero imaginary part.
fn complex_to_value(s: C64) -> Value {
    if s.im.abs() < 1e-12 {
        Value::Scalar(s.re)
    } else {
        Value::Complex(s)
    }
}

/// For each column (`dim=1`) or row (`dim=2`) of `m`, collect that
/// dimension's elements into a `Vec<C64>`, apply `f`, and place the
/// result in the corresponding cell of a `1×ncols` (`dim=1`) or
/// `nrows×1` (`dim=2`) output matrix. Used by every matrix-axis reducer
/// (`sum`, `mean`, `prod`, `median`, `std`) so the column/row iteration
/// + output-shape construction live in exactly one place.
fn matrix_axis_collect_then(m: &CMatrix, dim: usize, f: impl Fn(&[C64]) -> C64) -> CMatrix {
    let nrows = m.nrows();
    let ncols = m.ncols();
    match dim {
        1 => {
            // One reusable buffer for the gathered column, not one per column.
            let mut col: Vec<C64> = Vec::with_capacity(nrows);
            let data: Vec<C64> = m
                .columns()
                .into_iter()
                .map(|c| {
                    col.clear();
                    col.extend(c.iter().copied());
                    f(&col)
                })
                .collect();
            Array2::from_shape_vec((1, ncols), data).expect("dim=1 shape is 1×ncols")
        }
        2 => {
            let mut buf: Vec<C64> = Vec::with_capacity(ncols);
            let data: Vec<C64> = m
                .rows()
                .into_iter()
                .map(|r| match r.as_slice() {
                    Some(sl) => f(sl),
                    None => {
                        buf.clear();
                        buf.extend(r.iter().copied());
                        f(&buf)
                    }
                })
                .collect();
            Array2::from_shape_vec((nrows, 1), data).expect("dim=2 shape is nrows×1")
        }
        _ => unreachable!("dim is always 1 or 2 by construction (parse_reduction_dim)"),
    }
}

/// True when `dim` runs along an axis of length 1, so the reduction is
/// the identity (a 1×N row with `dim = 1`, an N×1 column with `dim = 2`).
fn reduction_along_singleton(nrows: usize, ncols: usize, dim: usize) -> bool {
    (dim == 1 && nrows == 1) || (dim == 2 && ncols == 1)
}

/// Common dispatch envelope for matrix-axis reducers. Handles:
///
/// - `Value::Vector`: `dim=1` is identity (vector behaves like a 1×N row,
///   so reducing along the singleton row dim yields the same vector);
///   default and `dim=2` apply `flat_reduce` to all elements.
/// - `Value::Matrix`: empty matrix returns `Scalar(0.0)`. A 1×N or N×1
///   matrix follows the vector rule: an explicit `dim` along the length-1
///   axis returns the matrix unchanged; the default and the long axis
///   `flat_reduce`. A general `M×N` matrix dispatches to `axis_reduce`
///   along the chosen `dim` (default 1).
/// - `Value::Scalar` / `Value::Complex`: cloned through.
///
/// `flat_reduce` returns a `Value` directly because different reducers map
/// the flat-input case to different shapes (scalar for sum/mean/prod/median,
/// scalar for std, etc.). Returning `Result` lets a reducer reject empty
/// input cleanly (e.g. mean errors on empty per current behavior).
fn dispatch_matrix_reduction<FlatF, AxisF>(
    name: &str,
    args: &[Value],
    flat_reduce: FlatF,
    axis_reduce: AxisF,
) -> Result<Value, ScriptError>
where
    FlatF: Fn(&[C64]) -> Result<Value, ScriptError>,
    AxisF: Fn(&CMatrix, usize) -> CMatrix,
{
    check_args_range(name, args, 1, 2)?;
    let dim_arg = parse_reduction_dim(name, args)?;
    match &args[0] {
        Value::Vector(v) => match dim_arg {
            Some(1) => Ok(args[0].clone()),
            _ => match v.as_slice() {
                Some(elements) => flat_reduce(elements),
                None => flat_reduce(&v.iter().copied().collect::<Vec<C64>>()),
            },
        },
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            if nrows == 0 || ncols == 0 {
                return Ok(Value::Scalar(0.0));
            }
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return Ok(args[0].clone());
                }
                // A one-row or one-column matrix in standard layout is
                // already in iteration order; reduce it in place.
                return match m.as_slice() {
                    Some(elements) => flat_reduce(elements),
                    None => flat_reduce(&m.iter().copied().collect::<Vec<C64>>()),
                };
            }
            let dim = dim_arg.unwrap_or(1);
            Ok(Value::Matrix(axis_reduce(m, dim).into()))
        }
        Value::Scalar(s) => Ok(Value::Scalar(*s)),
        Value::Int { data, .. } => Ok(Value::Scalar(*data as f64)),
        // Integer arrays widen to a complex matrix and reuse the matrix path.
        Value::IntArray {
            data, rows, cols, ..
        } => {
            if *rows == 0 || *cols == 0 {
                return Ok(Value::Scalar(0.0));
            }
            let m = Value::int_array_to_cmatrix(data, *rows, *cols);
            if *rows == 1 || *cols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(*rows, *cols, d)) {
                    return Ok(args[0].clone());
                }
                let elements: Vec<C64> = m.iter().copied().collect();
                return flat_reduce(&elements);
            }
            let dim = dim_arg.unwrap_or(1);
            Ok(Value::Matrix(axis_reduce(&m, dim).into()))
        }
        Value::Complex(c) => Ok(Value::Complex(*c)),
        other => Err(ScriptError::type_err(format!(
            "{}: unsupported type {}",
            name,
            other.type_name()
        ))),
    }
}

/// sum(v) — sum of all elements of a vector / 1-D-shaped matrix → scalar.
/// sum(M) — sum along dim 1 (columns) → row matrix `1×ncols` (octave default).
/// sum(M, 1) — explicit column sums.
/// sum(M, 2) — row sums → column matrix `nrows×1`.
/// `sum` / `mean` of a real-stored vector or matrix, with the same shapes,
/// orders and bits as [`dispatch_matrix_reduction`] on the widened value;
/// `None` for anything else (including argument errors, which the general
/// path reports).
fn real_sum_mean(args: &[Value], mean: bool) -> Option<Value> {
    use super::elementwise::sum_f64;
    if args.is_empty() || args.len() > 2 {
        return None;
    }
    let dim_arg = parse_reduction_dim("sum", args).ok()?;
    let flat = |d: &[f64]| -> Option<Value> {
        if mean && d.is_empty() {
            return None;
        }
        let s = sum_f64(d);
        Some(Value::Scalar(if mean { s / d.len() as f64 } else { s }))
    };
    match &args[0] {
        Value::Vector(v) => {
            let d = Shared::real_slice(v)?;
            match dim_arg {
                Some(1) => Some(args[0].clone()),
                _ => flat(d),
            }
        }
        Value::Matrix(m) => {
            let d = Shared::real_slice(m)?;
            let s = Shared::shape(m);
            let (nr, nc) = (s[0], s[1]);
            if nr == 0 || nc == 0 {
                return Some(Value::Scalar(0.0));
            }
            if nr == 1 || nc == 1 {
                if dim_arg.is_some_and(|dd| reduction_along_singleton(nr, nc, dd)) {
                    return Some(args[0].clone());
                }
                return flat(d);
            }
            match dim_arg.unwrap_or(1) {
                1 => {
                    // Each column top to bottom from zero, read row by row;
                    // large matrices split the columns across threads, which
                    // leaves every column's order unchanged.
                    let mut acc = vec![0.0; nc];
                    let add_rows = |c0: usize, acc: &mut [f64]| {
                        let w = acc.len();
                        for row in d.chunks_exact(nc) {
                            for (a, &x) in acc.iter_mut().zip(&row[c0..c0 + w]) {
                                *a += x;
                            }
                        }
                    };
                    if d.len() >= super::elementwise::PAR_MIN_LEN {
                        use rayon::prelude::*;
                        let chunk = super::elementwise::PAR_CHUNK;
                        acc.par_chunks_mut(chunk)
                            .enumerate()
                            .for_each(|(k, a)| add_rows(k * chunk, a));
                    } else {
                        add_rows(0, &mut acc);
                    }
                    if mean {
                        for a in &mut acc {
                            *a /= nr as f64;
                        }
                    }
                    Some(Value::real_matrix(
                        Array2::from_shape_vec((1, nc), acc).ok()?,
                    ))
                }
                _ => {
                    // Each row left to right from zero.
                    let out: Vec<f64> = d
                        .chunks_exact(nc)
                        .map(|row| {
                            let s = row.iter().fold(0.0, |a, &x| a + x);
                            if mean {
                                s / nc as f64
                            } else {
                                s
                            }
                        })
                        .collect();
                    Some(Value::real_matrix(
                        Array2::from_shape_vec((nr, 1), out).ok()?,
                    ))
                }
            }
        }
        _ => None,
    }
}

fn builtin_sum(args: Vec<Value>) -> Result<Value, ScriptError> {
    if let Some(Value::Logical(a)) = args.first() {
        return sum_logical(a, args.get(1));
    }
    if let Some(v) = real_sum_mean(&args, false) {
        return Ok(v);
    }
    dispatch_matrix_reduction(
        "sum",
        &args,
        |elems| Ok(complex_to_value(crate::eval::elementwise::sum_c64(elems))),
        |m, dim| {
            if dim == 1 {
                sum_rows(m)
            } else {
                matrix_axis_collect_then(m, dim, |slice| slice.iter().copied().sum())
            }
        },
    )
}

/// `sum` of a logical array counts `true` as 1.
///
/// A vector (one row, or one column) with no dimension returns a scalar.
/// A wider matrix sums down columns into a `1×cols` row of doubles.
/// An explicit dimension along a singleton axis returns the 0/1 doubles
/// unchanged (`sum(row, 1)`).
fn sum_logical(a: &rustlab_core::LogicalArray, dim: Option<&Value>) -> Result<Value, ScriptError> {
    let along = match dim {
        None => {
            if a.rows() <= 1 || a.cols() <= 1 {
                return Ok(Value::Scalar(a.count_true() as f64));
            }
            1
        }
        Some(v) => {
            let n = v.to_scalar().map_err(ScriptError::type_err)?;
            if n != 1.0 && n != 2.0 {
                return Err(ScriptError::type_err(format!(
                    "sum: dimension must be 1 or 2, got {n}"
                )));
            }
            n as usize
        }
    };
    if along == 1 && a.rows() <= 1 {
        return Ok(Value::logical_as_double(a));
    }
    if along == 2 && a.cols() <= 1 {
        return Ok(Value::logical_as_double(a));
    }
    if along == 1 {
        let counts: Vec<f64> = a.column_counts().into_iter().map(|c| c as f64).collect();
        return Ok(Value::real_matrix(
            Array2::from_shape_vec((1, a.cols()), counts)
                .map_err(|e| ScriptError::runtime(e.to_string()))?,
        ));
    }
    let counts: Vec<f64> = a.row_counts().into_iter().map(|c| c as f64).collect();
    Ok(Value::real_matrix(
        Array2::from_shape_vec((a.rows(), 1), counts)
            .map_err(|e| ScriptError::runtime(e.to_string()))?,
    ))
}

/// `sum(M, 1)`: add whole rows into a 1×ncols accumulator. Each column is
/// summed top to bottom, the order a per-column sum uses, but the matrix is
/// read row by row (contiguous) instead of gathering strided columns.
fn sum_rows(m: &CMatrix) -> CMatrix {
    if let Some(acc) = crate::eval::elementwise::par_column_sums(m) {
        return acc.insert_axis(ndarray::Axis(0));
    }
    let mut acc = Array1::<C64>::zeros(m.ncols());
    for row in m.rows() {
        ndarray::Zip::from(&mut acc)
            .and(&row)
            .for_each(|a, &x| *a += x);
    }
    acc.insert_axis(ndarray::Axis(0))
}

/// prod(v) — product of all elements of a vector / 1-D-shaped matrix → scalar.
/// prod(M) — product along dim 1 (columns) → row matrix `1×ncols`.
/// prod(M, 1) / prod(M, 2) — explicit axis.
fn builtin_prod(args: Vec<Value>) -> Result<Value, ScriptError> {
    let one = Complex::new(1.0, 0.0);
    dispatch_matrix_reduction(
        "prod",
        &args,
        |elems| {
            if elems.is_empty() {
                return Err(ScriptError::type_err(
                    "prod: argument must be a non-empty vector, matrix, or scalar".to_string(),
                ));
            }
            Ok(complex_to_value(
                elems.iter().copied().fold(one, |acc, x| acc * x),
            ))
        },
        |m, dim| {
            matrix_axis_collect_then(m, dim, |slice| {
                slice.iter().copied().fold(one, |acc, x| acc * x)
            })
        },
    )
}

/// `cumsum` of a real-stored vector or matrix, kept real: the same adds in
/// the same order as the complex path, whose imaginary parts stay zero.
/// `None` for anything the complex path handles (complex storage, identity
/// and empty cases).
fn cumsum_real_stored(v: &Value, dim_arg: Option<usize>) -> Option<Value> {
    fn running(it: impl Iterator<Item = f64>) -> Vec<f64> {
        let mut acc = 0.0_f64;
        it.map(|x| {
            acc += x;
            acc
        })
        .collect()
    }
    match v {
        Value::Vector(a) if dim_arg != Some(1) => {
            let r = Shared::as_real(a)?;
            Some(Value::real_vector(Array1::from_vec(running(
                r.iter().copied(),
            ))))
        }
        Value::Matrix(m) => {
            let r = Shared::as_real(m)?;
            let (nrows, ncols) = r.dim();
            if nrows == 0 || ncols == 0 {
                return None;
            }
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return None;
                }
                let data = running(r.iter().copied());
                return Some(Value::real_matrix(
                    Array2::from_shape_vec((nrows, ncols), data).expect("same shape"),
                ));
            }
            let mut out = Array2::<f64>::zeros((nrows, ncols));
            match dim_arg.unwrap_or(1) {
                1 => {
                    let mut acc = vec![0.0_f64; ncols];
                    for i in 0..nrows {
                        for j in 0..ncols {
                            acc[j] += r[[i, j]];
                            out[[i, j]] = acc[j];
                        }
                    }
                }
                2 => {
                    for i in 0..nrows {
                        let mut acc = 0.0_f64;
                        for j in 0..ncols {
                            acc += r[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                _ => return None,
            }
            Some(Value::real_matrix(out))
        }
        _ => None,
    }
}

/// cumsum(v) — cumulative sum of a vector. Returns a vector of the same length.
/// cumsum(v) — running total of a vector / 1-D-shaped matrix → same-shape result.
/// cumsum(M) — running total along dim 1 (each column independently).
/// cumsum(M, 1) / cumsum(M, 2) — explicit axis.
fn builtin_cumsum(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("cumsum", &args, 1, 2)?;
    let dim_arg = parse_reduction_dim("cumsum", &args)?;
    if let Some(v) = cumsum_real_stored(&args[0], dim_arg) {
        return Ok(v);
    }
    match &args[0] {
        Value::Vector(v) => {
            // Vector behaves like a 1×N row matrix. dim=1 is a no-op (each
            // column has length 1, so cumsum is the identity).
            match dim_arg {
                Some(1) => Ok(args[0].clone()),
                _ => {
                    let mut acc = Complex::new(0.0, 0.0);
                    let result: CVector = Array1::from_iter(v.iter().map(|&x| {
                        acc += x;
                        acc
                    }));
                    Ok(Value::Vector(result.into()))
                }
            }
        }
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            if nrows == 0 || ncols == 0 {
                return Ok(Value::Matrix(m.clone()));
            }
            // 1-D-shaped matrix. An explicit dim along the length-1 axis is
            // the identity (same rule as a vector's dim=1). Otherwise
            // accumulate along the long axis and keep the input shape.
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return Ok(args[0].clone());
                }
                let mut acc = Complex::new(0.0, 0.0);
                let mut data: Vec<C64> = Vec::with_capacity(nrows * ncols);
                for &x in m.iter() {
                    acc += x;
                    data.push(acc);
                }
                return Ok(Value::Matrix(
                    Array2::from_shape_vec((nrows, ncols), data)
                        .map_err(|e| ScriptError::runtime(e.to_string()))?
                        .into(),
                ));
            }
            let dim = dim_arg.unwrap_or(1);
            let mut out = (**m).clone();
            match dim {
                1 => {
                    // Cumulative along columns (top to bottom).
                    for j in 0..ncols {
                        let mut acc = Complex::new(0.0, 0.0);
                        for i in 0..nrows {
                            acc += m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                2 => {
                    // Cumulative along rows (left to right).
                    for i in 0..nrows {
                        let mut acc = Complex::new(0.0, 0.0);
                        for j in 0..ncols {
                            acc += m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                _ => unreachable!(),
            }
            Ok(Value::Matrix(out.into()))
        }
        Value::Scalar(n) => Ok(Value::Scalar(*n)),
        Value::Complex(c) => Ok(Value::Complex(*c)),
        other => Err(ScriptError::type_err(format!(
            "cumsum: unsupported type {}",
            other.type_name()
        ))),
    }
}

/// Parse optional `dim` (1 or 2) and optional `"forward"` / `"reverse"` for
/// `cumprod`. Arguments after the array may appear in either order.
fn parse_cumprod_opts(args: &[Value]) -> Result<(Option<usize>, bool), ScriptError> {
    let mut dim_arg: Option<usize> = None;
    let mut reverse = false;
    for (i, a) in args.iter().enumerate().skip(1) {
        match a {
            Value::Str(s) => {
                let sl = s.as_str();
                if sl.eq_ignore_ascii_case("reverse") {
                    reverse = true;
                } else if sl.eq_ignore_ascii_case("forward") {
                    reverse = false;
                } else {
                    return Err(ScriptError::type_err(format!(
                        "cumprod: unknown option '{s}' (expected \"forward\" or \"reverse\")"
                    )));
                }
            }
            _ => {
                let d = a.to_scalar().map_err(|e| {
                    ScriptError::type_err(format!("cumprod: dim (arg {}): {e}", i + 1))
                })? as i64;
                if d != 1 && d != 2 {
                    return Err(ScriptError::type_err(format!(
                        "cumprod: dim must be 1 or 2, got {d}"
                    )));
                }
                if dim_arg.is_some() {
                    return Err(ScriptError::type_err(
                        "cumprod: dim specified more than once".into(),
                    ));
                }
                dim_arg = Some(d as usize);
            }
        }
    }
    Ok((dim_arg, reverse))
}

/// `cumprod` of a real-stored vector or matrix, kept real.
fn cumprod_real_stored(v: &Value, dim_arg: Option<usize>, reverse: bool) -> Option<Value> {
    fn running(it: impl Iterator<Item = f64>) -> Vec<f64> {
        let mut acc = 1.0_f64;
        it.map(|x| {
            acc *= x;
            acc
        })
        .collect()
    }
    fn running_rev(data: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; data.len()];
        let mut acc = 1.0_f64;
        for i in (0..data.len()).rev() {
            acc *= data[i];
            out[i] = acc;
        }
        out
    }
    match v {
        Value::Vector(a) if dim_arg != Some(1) => {
            let r = Shared::as_real(a)?;
            let data = if reverse {
                running_rev(r.as_slice().unwrap_or(&r.to_vec()))
            } else {
                running(r.iter().copied())
            };
            Some(Value::real_vector(Array1::from_vec(data)))
        }
        Value::Matrix(m) => {
            let r = Shared::as_real(m)?;
            let (nrows, ncols) = r.dim();
            if nrows == 0 || ncols == 0 {
                return None;
            }
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return None;
                }
                let flat: Vec<f64> = r.iter().copied().collect();
                let data = if reverse {
                    running_rev(&flat)
                } else {
                    running(flat.into_iter())
                };
                return Some(Value::real_matrix(
                    Array2::from_shape_vec((nrows, ncols), data).expect("same shape"),
                ));
            }
            let mut out = Array2::<f64>::zeros((nrows, ncols));
            match dim_arg.unwrap_or(1) {
                1 if reverse => {
                    let mut acc = vec![1.0_f64; ncols];
                    for i in (0..nrows).rev() {
                        for j in 0..ncols {
                            acc[j] *= r[[i, j]];
                            out[[i, j]] = acc[j];
                        }
                    }
                }
                1 => {
                    let mut acc = vec![1.0_f64; ncols];
                    for i in 0..nrows {
                        for j in 0..ncols {
                            acc[j] *= r[[i, j]];
                            out[[i, j]] = acc[j];
                        }
                    }
                }
                2 if reverse => {
                    for i in 0..nrows {
                        let mut acc = 1.0_f64;
                        for j in (0..ncols).rev() {
                            acc *= r[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                2 => {
                    for i in 0..nrows {
                        let mut acc = 1.0_f64;
                        for j in 0..ncols {
                            acc *= r[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                _ => return None,
            }
            Some(Value::real_matrix(out))
        }
        _ => None,
    }
}

/// cumprod(v) — running product; same shape / dim rules as `cumsum`.
/// cumprod(..., "reverse") — accumulate from end to start (MATLAB).
fn builtin_cumprod(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("cumprod", &args, 1, 3)?;
    let (dim_arg, reverse) = parse_cumprod_opts(&args)?;
    if let Some(v) = cumprod_real_stored(&args[0], dim_arg, reverse) {
        return Ok(v);
    }
    match &args[0] {
        Value::Vector(v) => match dim_arg {
            Some(1) => Ok(args[0].clone()),
            _ => {
                if reverse {
                    let mut out = (**v).clone();
                    let mut acc = Complex::new(1.0, 0.0);
                    for i in (0..out.len()).rev() {
                        acc *= v[i];
                        out[i] = acc;
                    }
                    Ok(Value::Vector(out.into()))
                } else {
                    let mut acc = Complex::new(1.0, 0.0);
                    let result: CVector = Array1::from_iter(v.iter().map(|&x| {
                        acc *= x;
                        acc
                    }));
                    Ok(Value::Vector(result.into()))
                }
            }
        },
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            if nrows == 0 || ncols == 0 {
                return Ok(Value::Matrix(m.clone()));
            }
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return Ok(args[0].clone());
                }
                let mut out = (**m).clone();
                if reverse {
                    let mut acc = Complex::new(1.0, 0.0);
                    for i in (0..nrows * ncols).rev() {
                        // row-major linear walk matches m.iter()
                        let (r, c) = (i / ncols, i % ncols);
                        acc *= m[[r, c]];
                        out[[r, c]] = acc;
                    }
                } else {
                    let mut acc = Complex::new(1.0, 0.0);
                    for i in 0..nrows {
                        for j in 0..ncols {
                            acc *= m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                return Ok(Value::Matrix(out.into()));
            }
            let dim = dim_arg.unwrap_or(1);
            let mut out = (**m).clone();
            match (dim, reverse) {
                (1, false) => {
                    for j in 0..ncols {
                        let mut acc = Complex::new(1.0, 0.0);
                        for i in 0..nrows {
                            acc *= m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                (1, true) => {
                    for j in 0..ncols {
                        let mut acc = Complex::new(1.0, 0.0);
                        for i in (0..nrows).rev() {
                            acc *= m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                (2, false) => {
                    for i in 0..nrows {
                        let mut acc = Complex::new(1.0, 0.0);
                        for j in 0..ncols {
                            acc *= m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                (2, true) => {
                    for i in 0..nrows {
                        let mut acc = Complex::new(1.0, 0.0);
                        for j in (0..ncols).rev() {
                            acc *= m[[i, j]];
                            out[[i, j]] = acc;
                        }
                    }
                }
                _ => unreachable!(),
            }
            Ok(Value::Matrix(out.into()))
        }
        Value::Scalar(n) => Ok(Value::Scalar(*n)),
        Value::Complex(c) => Ok(Value::Complex(*c)),
        other => Err(ScriptError::type_err(format!(
            "cumprod: unsupported type {}",
            other.type_name()
        ))),
    }
}

/// Flatten a row/column cash-flow argument into real f64 samples.
fn cashflow_reals(name: &str, v: &Value) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Vector(a) => {
            if let Some(r) = Shared::as_real(a) {
                return Ok(r.iter().copied().collect());
            }
            let mut out = Vec::with_capacity(a.len());
            for z in a.iter() {
                if z.im != 0.0 {
                    return Err(ScriptError::type_err(format!(
                        "{name}: cash flows must be real"
                    )));
                }
                out.push(z.re);
            }
            Ok(out)
        }
        Value::Matrix(m) => {
            let (nr, nc) = (m.nrows(), m.ncols());
            if nr != 1 && nc != 1 {
                return Err(ScriptError::type_err(format!(
                    "{name}: cash flows must be a row or column vector"
                )));
            }
            if let Some(r) = Shared::as_real(m) {
                return Ok(r.iter().copied().collect());
            }
            let mut out = Vec::with_capacity(nr * nc);
            for z in m.iter() {
                if z.im != 0.0 {
                    return Err(ScriptError::type_err(format!(
                        "{name}: cash flows must be real"
                    )));
                }
                out.push(z.re);
            }
            Ok(out)
        }
        Value::Scalar(s) => Ok(vec![*s]),
        Value::Complex(c) if c.im == 0.0 => Ok(vec![c.re]),
        other => Err(ScriptError::type_err(format!(
            "{name}: cash flows must be a real vector, got {}",
            other.type_name()
        ))),
    }
}

fn rates_reals(name: &str, v: &Value) -> Result<(Vec<f64>, bool), ScriptError> {
    // Returns (rates, is_column) for orientation of a vectorized result.
    match v {
        Value::Scalar(s) => Ok((vec![*s], false)),
        Value::Complex(c) if c.im == 0.0 => Ok((vec![c.re], false)),
        Value::Vector(a) => {
            if let Some(r) = Shared::as_real(a) {
                return Ok((r.iter().copied().collect(), false));
            }
            let mut out = Vec::with_capacity(a.len());
            for z in a.iter() {
                if z.im != 0.0 {
                    return Err(ScriptError::type_err(format!("{name}: rate must be real")));
                }
                out.push(z.re);
            }
            Ok((out, false))
        }
        Value::Matrix(m) => {
            let (nr, nc) = (m.nrows(), m.ncols());
            if nr != 1 && nc != 1 {
                return Err(ScriptError::type_err(format!(
                    "{name}: rate must be a scalar or a row/column vector"
                )));
            }
            if let Some(r) = Shared::as_real(m) {
                return Ok((r.iter().copied().collect(), nr > 1));
            }
            let mut out = Vec::with_capacity(nr * nc);
            for z in m.iter() {
                if z.im != 0.0 {
                    return Err(ScriptError::type_err(format!("{name}: rate must be real")));
                }
                out.push(z.re);
            }
            Ok((out, nr > 1))
        }
        other => Err(ScriptError::type_err(format!(
            "{name}: rate must be real, got {}",
            other.type_name()
        ))),
    }
}

/// npv(rate, cf) / npv(rate, cf, terminal) — Excel end-of-period NPV.
/// `cf(1)` is at t = 1. A rate vector returns one NPV per rate.
fn builtin_npv(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("npv", &args, 2, 3)?;
    let (rates, is_col) = rates_reals("npv", &args[0])?;
    let cf = cashflow_reals("npv", &args[1])?;
    let terminal = if args.len() == 3 {
        Some(
            args[2]
                .to_scalar()
                .map_err(|e| ScriptError::type_err(format!("npv: terminal value: {e}")))?,
        )
    } else {
        None
    };
    let vals = rustlab_core::finance::npv_rates(&rates, &cf, terminal)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    if vals.len() == 1 {
        return Ok(Value::Scalar(vals[0]));
    }
    if is_col {
        let n = vals.len();
        Ok(Value::real_matrix(
            Array2::from_shape_vec((n, 1), vals).expect("col"),
        ))
    } else {
        Ok(Value::real_vector(Array1::from_vec(vals)))
    }
}

/// irr(cf) / [r, all] = irr(cf) — MATLAB Financial Toolbox semantics (t0 at cf(1)).
fn builtin_irr_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("irr", &args, 1)?;
    let cf = cashflow_reals("irr", &args[0])?;
    let (primary, all) = rustlab_core::finance::irr(&cf).map_err(|e| {
        // Surface InvalidParameter as a type/runtime error with the message.
        ScriptError::runtime(e.to_string())
    })?;
    if nargout >= 2 {
        Ok(Value::Tuple(vec![
            Value::Scalar(primary),
            Value::real_matrix(Array2::from_shape_vec((all.len(), 1), all).expect("allrates col")),
        ]))
    } else {
        Ok(Value::Scalar(primary))
    }
}

/// argmin / argmax share their comparison-key rules with `min` / `max`:
/// purely-real input → real value; any complex element → magnitude `|z|`.
/// Diverges from MATLAB on equal magnitudes (first-occurrence vs MATLAB's
/// phase-angle tie-break). NaN entries are skipped; an all-NaN slice errors.
fn builtin_argmin(args: Vec<Value>) -> Result<Value, ScriptError> {
    builtin_argextremum(args, false, "argmin")
}

fn builtin_argmax(args: Vec<Value>) -> Result<Value, ScriptError> {
    builtin_argextremum(args, true, "argmax")
}

fn builtin_argextremum(
    args: Vec<Value>,
    is_max: bool,
    fn_name: &str,
) -> Result<Value, ScriptError> {
    check_args_range(fn_name, &args, 1, 2)?;
    let dim_arg = parse_reduction_dim(fn_name, &args)?;
    match &args[0] {
        Value::Vector(v) if !v.is_empty() => {
            // A vector behaves like a 1×N row matrix. dim=1 reduces each
            // column (length 1, so the index is always 1).
            if dim_arg == Some(1) {
                let n = v.len();
                let cdata: Vec<C64> = (0..n).map(|_| Complex::new(1.0, 0.0)).collect();
                Ok(Value::Vector(Array1::from_vec(cdata).into()))
            } else {
                let elems: Vec<C64> = v.iter().copied().collect();
                let (_, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
                Ok(Value::Scalar(idx as f64))
            }
        }
        Value::Matrix(m) if !m.is_empty() => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            if nrows == 1 || ncols == 1 {
                if dim_arg.is_some_and(|d| reduction_along_singleton(nrows, ncols, d)) {
                    return Ok(Value::Matrix(
                        Array2::from_elem((nrows, ncols), Complex::new(1.0, 0.0)).into(),
                    ));
                }
                let elems: Vec<C64> = m.iter().copied().collect();
                let (_, idx) = vec_extremum_with_index(&elems, is_max, fn_name)?;
                return Ok(Value::Scalar(idx as f64));
            }
            let dim = dim_arg.unwrap_or(1);
            let (_, idx) = matrix_axis_extremum_with_index(m, dim, is_max, fn_name)?;
            Ok(idx)
        }
        Value::Scalar(_) => Ok(Value::Scalar(1.0)),
        _ => Err(ScriptError::type_err(format!(
            "{}: argument must be a non-empty vector, scalar, or matrix",
            fn_name
        ))),
    }
}

/// sort(A) / sort(A, dim) / sort(A, dim, "descend").
/// One output is the sorted array. Two outputs are `[sorted, idx]`, with
/// `idx` the 1-based index along the sorted axis.
/// Real values sort numerically. Any nonzero imaginary part sorts that
/// slice by magnitude, then phase. NaNs are higher than every number.
/// Ties keep input order. A matrix sorts along dim 1 (each column) unless
/// a dim is given. A vector is a row, so the default axis is its length.
fn builtin_sort_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    if nargout < 2 {
        return builtin_sort(args);
    }
    let (sorted, idx) = sort_value(&args, true)?;
    Ok(Value::Tuple(vec![sorted, idx]))
}

fn builtin_sort(args: Vec<Value>) -> Result<Value, ScriptError> {
    Ok(sort_value(&args, false)?.0)
}

fn sort_value(args: &[Value], want_index: bool) -> Result<(Value, Value), ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(format!(
            "sort: expected 1 to 3 arguments, got {}",
            args.len()
        )));
    }
    let (descending, dim_arg) = parse_sort_flags(&args[1..])?;
    match &args[0] {
        Value::Scalar(_) | Value::Int { .. } | Value::Complex(_) => {
            Ok((args[0].clone(), Value::Scalar(1.0)))
        }
        Value::Vector(v) => {
            // A vector is a 1×n row. Dim 1 is one observation per column.
            if dim_arg == Some(1) {
                let ones = vec![1.0; Shared::len(v)];
                return Ok((args[0].clone(), real_index_vec(&ones)));
            }
            // Real storage stays real: do not widen just to compare.
            // One output sorts the values in place (stable). Two outputs
            // also record the source index.
            if let Some(re) = Shared::real_slice(v) {
                if !want_index {
                    return Ok((
                        Value::real_vector(ndarray::Array1::from_vec(
                            super::order_stats::sort_real_values(re, descending),
                        )),
                        Value::Scalar(0.0),
                    ));
                }
                let (sorted, src) = super::order_stats::sort_real(re, descending);
                return Ok((
                    Value::real_vector(ndarray::Array1::from_vec(sorted)),
                    index_vec(&src),
                ));
            }
            let elems: Vec<C64> = v.iter().copied().collect();
            let (sorted, src) = super::order_stats::sort_indexed(&elems, descending);
            Ok((pack_sorted_vec(&sorted), index_vec(&src)))
        }
        Value::Matrix(m) => sort_matrix(m, dim_arg, descending),
        other => Err(ScriptError::type_err(format!(
            "sort: argument must be a vector, scalar, or matrix, got {}",
            other.type_name()
        ))),
    }
}

fn parse_sort_flags(rest: &[Value]) -> Result<(bool, Option<usize>), ScriptError> {
    let dir = |v: &Value| -> Result<bool, ScriptError> {
        match v {
            Value::Str(s) if s == "ascend" => Ok(false),
            Value::Str(s) if s == "descend" => Ok(true),
            Value::Str(s) => Err(ScriptError::type_err(format!(
                "sort: direction must be \"ascend\" or \"descend\", got \"{s}\""
            ))),
            other => Err(ScriptError::type_err(format!(
                "sort: direction must be a string, got {}",
                other.type_name()
            ))),
        }
    };
    match rest {
        [] => Ok((false, None)),
        [a] => match a {
            Value::Str(_) => Ok((dir(a)?, None)),
            _ => Ok((false, Some(reduction_dim_value("sort", a)?))),
        },
        [a, b] => Ok((dir(b)?, Some(reduction_dim_value("sort", a)?))),
        _ => Err(ScriptError::type_err(
            "sort: expected at most a dimension and a direction".to_string(),
        )),
    }
}

fn sort_matrix(
    m: &CMatrix,
    dim_arg: Option<usize>,
    descending: bool,
) -> Result<(Value, Value), ScriptError> {
    let (nrows, ncols) = (m.nrows(), m.ncols());
    let dim = dim_arg.unwrap_or(if nrows == 1 && ncols != 1 { 2 } else { 1 });
    if dim != 1 && dim != 2 {
        return Err(ScriptError::type_err(format!(
            "sort: dim must be 1 or 2, got {dim}"
        )));
    }
    if dim == 1 {
        let mut data = Vec::with_capacity(nrows * ncols);
        let mut ids = Vec::with_capacity(nrows * ncols);
        // Column-major fill would be wrong: Array2::from_shape_vec is row-major.
        let mut cols_s: Vec<Vec<C64>> = Vec::with_capacity(ncols);
        let mut cols_i: Vec<Vec<f64>> = Vec::with_capacity(ncols);
        for j in 0..ncols {
            let col: Vec<C64> = (0..nrows).map(|i| m[[i, j]]).collect();
            let (sorted, src) = super::order_stats::sort_indexed(&col, descending);
            cols_i.push(src.iter().map(|k| (*k + 1) as f64).collect());
            cols_s.push(sorted);
        }
        for i in 0..nrows {
            for j in 0..ncols {
                data.push(cols_s[j][i]);
                ids.push(cols_i[j][i]);
            }
        }
        return Ok((
            pack_sorted_matrix(nrows, ncols, &data),
            Value::real_matrix(Array2::from_shape_vec((nrows, ncols), ids).unwrap()),
        ));
    }
    let mut data = Vec::with_capacity(nrows * ncols);
    let mut ids = Vec::with_capacity(nrows * ncols);
    for i in 0..nrows {
        let row: Vec<C64> = (0..ncols).map(|j| m[[i, j]]).collect();
        let (sorted, src) = super::order_stats::sort_indexed(&row, descending);
        data.extend(sorted);
        ids.extend(src.iter().map(|k| (*k + 1) as f64));
    }
    Ok((
        pack_sorted_matrix(nrows, ncols, &data),
        Value::real_matrix(Array2::from_shape_vec((nrows, ncols), ids).unwrap()),
    ))
}

fn pack_sorted_vec(sorted: &[C64]) -> Value {
    if sorted.iter().all(|z| z.im == 0.0) {
        Value::real_vector(ndarray::Array1::from_iter(sorted.iter().map(|z| z.re)))
    } else {
        Value::Vector(ndarray::Array1::from_iter(sorted.iter().copied()).into())
    }
}

fn pack_sorted_matrix(nrows: usize, ncols: usize, data: &[C64]) -> Value {
    if data.iter().all(|z| z.im == 0.0) {
        Value::real_matrix(
            Array2::from_shape_vec((nrows, ncols), data.iter().map(|z| z.re).collect()).unwrap(),
        )
    } else {
        Value::Matrix(
            Array2::from_shape_vec((nrows, ncols), data.to_vec())
                .unwrap()
                .into(),
        )
    }
}

fn index_vec(src: &[usize]) -> Value {
    Value::real_vector(ndarray::Array1::from_iter(
        src.iter().map(|k| (*k + 1) as f64),
    ))
}

fn real_index_vec(v: &[f64]) -> Value {
    Value::real_vector(ndarray::Array1::from_vec(v.to_vec()))
}

/// trapz(v) — trapezoidal integration with unit spacing.
/// trapz(x, v) — trapezoidal integration with x coordinates.
fn builtin_trapz(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("trapz", &args, 1, 2)?;

    // Optional shared sample positions (2-arg form). A 1-D-shaped matrix
    // (1×N or N×1) is accepted as the axis like a vector.
    let x_opt: Option<Vec<f64>> = if args.len() == 2 {
        Some(match &args[0] {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
                m.iter().map(|c| c.re).collect()
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "trapz: x must be a vector, got {}",
                    other.type_name()
                )))
            }
        })
    } else {
        None
    };

    // Trapezoid sum over one strip of samples against the shared axis
    // (unit spacing when no axis is given).
    let strip = |v: &[C64]| -> Result<C64, ScriptError> {
        if let Some(x) = &x_opt {
            if x.len() != v.len() {
                return Err(ScriptError::type_err(format!(
                    "trapz: x has {} samples but the data has {}",
                    x.len(),
                    v.len()
                )));
            }
        }
        if v.len() < 2 {
            return Ok(Complex::new(0.0, 0.0));
        }
        Ok((0..v.len() - 1)
            .map(|i| {
                let dx = match &x_opt {
                    Some(x) => x[i + 1] - x[i],
                    None => 1.0,
                };
                (v[i] + v[i + 1]) * 0.5 * dx
            })
            .sum())
    };

    let scalar_result = |s: C64| {
        if s.im.abs() < 1e-12 {
            Value::Scalar(s.re)
        } else {
            Value::Complex(s)
        }
    };

    let data = if args.len() == 2 { &args[1] } else { &args[0] };
    match data {
        Value::Vector(v) => {
            let samples: Vec<C64> = v.iter().copied().collect();
            Ok(scalar_result(strip(&samples)?))
        }
        // 1-D-shaped matrices integrate like vectors → scalar (matches
        // the sum/mean reduction convention).
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            let samples: Vec<C64> = m.iter().copied().collect();
            Ok(scalar_result(strip(&samples)?))
        }
        // True matrices integrate per column down the rows, returning a
        // 1×ncols row: trapz(M) / trapz(x, M) with len(x) == nrows(M).
        Value::Matrix(m) => {
            let mut out: Vec<C64> = Vec::with_capacity(m.ncols());
            for col in m.columns() {
                let samples: Vec<C64> = col.iter().copied().collect();
                out.push(strip(&samples)?);
            }
            let row = ndarray::Array2::from_shape_vec((1, out.len()), out)
                .expect("1×ncols shape is consistent by construction");
            Ok(Value::Matrix(row.into()))
        }
        other => Err(ScriptError::type_err(format!(
            "trapz: argument must be a vector or matrix, got {}",
            other.type_name()
        ))),
    }
}

/// `cumtrapz(Y)` / `cumtrapz(X, Y)` / `cumtrapz(Y, dim)` / `cumtrapz(X, Y, dim)`.
///
/// Cumulative trapezoidal integral. The first sample along the integration
/// axis is 0. A scalar second argument is a dimension, not an x-axis.
/// Vectors and 1×N / N×1 matrices integrate along the vector and keep that
/// orientation. A true matrix defaults to dimension 1 (down each column).
fn builtin_cumtrapz(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(
            "cumtrapz: expected cumtrapz(Y), cumtrapz(X, Y), cumtrapz(Y, dim), or cumtrapz(X, Y, dim)"
                .to_string(),
        ));
    }
    let (x_opt, data, dim) = parse_cumtrapz_args(args)?;
    let samples_of = |col: &[C64]| -> Result<Vec<C64>, ScriptError> {
        if let Some(x) = &x_opt {
            if x.len() != col.len() {
                return Err(ScriptError::type_err(format!(
                    "cumtrapz: x has {} samples but the data has {}",
                    x.len(),
                    col.len()
                )));
            }
        }
        Ok(cumtrapz_strip(col, x_opt.as_deref()))
    };
    match data {
        Value::Vector(v) => {
            let y = samples_of(&v.iter().copied().collect::<Vec<_>>())?;
            Ok(Value::Vector(Array1::from_vec(y).into()))
        }
        Value::Matrix(m) if m.nrows() <= 1 || m.ncols() <= 1 => {
            let flat: Vec<C64> = m.iter().copied().collect();
            let y = samples_of(&flat)?;
            Ok(repack_like(&Value::Matrix(m), y))
        }
        Value::Matrix(m) => {
            let dim = dim.unwrap_or(1);
            if dim == 1 {
                let mut cols: Vec<Vec<C64>> = Vec::with_capacity(m.ncols());
                for col in m.columns() {
                    let samples: Vec<C64> = col.iter().copied().collect();
                    cols.push(samples_of(&samples)?);
                }
                let nrows = cols.first().map(|c| c.len()).unwrap_or(0);
                let out = Array2::from_shape_fn((nrows, cols.len()), |(i, j)| cols[j][i]);
                Ok(Value::Matrix(out.into()))
            } else if dim == 2 {
                let mut rows: Vec<Vec<C64>> = Vec::with_capacity(m.nrows());
                for row in m.rows() {
                    let samples: Vec<C64> = row.iter().copied().collect();
                    rows.push(samples_of(&samples)?);
                }
                let ncols = rows.first().map(|r| r.len()).unwrap_or(0);
                let out = Array2::from_shape_fn((rows.len(), ncols), |(i, j)| rows[i][j]);
                Ok(Value::Matrix(out.into()))
            } else {
                Err(ScriptError::type_err(format!(
                    "cumtrapz: dim must be 1 or 2, got {dim}"
                )))
            }
        }
        Value::Scalar(n) => Ok(Value::Scalar(0.0 * n)),
        Value::Complex(_) => Ok(Value::Scalar(0.0)),
        other => Err(ScriptError::type_err(format!(
            "cumtrapz: argument must be a vector or matrix, got {}",
            other.type_name()
        ))),
    }
}

fn parse_cumtrapz_args(
    args: Vec<Value>,
) -> Result<(Option<Vec<f64>>, Value, Option<usize>), ScriptError> {
    match args.len() {
        1 => Ok((None, args.into_iter().next().unwrap(), None)),
        2 => {
            let mut it = args.into_iter();
            let a = it.next().unwrap();
            let b = it.next().unwrap();
            if let Some(dim) = as_dim_scalar(&b) {
                Ok((None, a, Some(dim)))
            } else {
                Ok((Some(coord_vector(&a, "cumtrapz")?), b, None))
            }
        }
        _ => {
            let mut it = args.into_iter();
            let x = it.next().unwrap();
            let y = it.next().unwrap();
            let d = it.next().unwrap();
            let dim = as_dim_scalar(&d)
                .ok_or_else(|| ScriptError::type_err("cumtrapz: dim must be 1 or 2".to_string()))?;
            Ok((Some(coord_vector(&x, "cumtrapz")?), y, Some(dim)))
        }
    }
}

fn as_dim_scalar(v: &Value) -> Option<usize> {
    let s = match v {
        Value::Scalar(n) => *n,
        Value::Complex(c) if c.im.abs() < 1e-12 => c.re,
        _ => return None,
    };
    if s == 1.0 || s == 2.0 {
        Some(s as usize)
    } else {
        None
    }
}

fn coord_vector(v: &Value, name: &str) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Vector(vec) => Ok(vec.iter().map(|c| c.re).collect()),
        Value::Matrix(m) if m.nrows() <= 1 || m.ncols() <= 1 => {
            Ok(m.iter().map(|c| c.re).collect())
        }
        other => Err(ScriptError::type_err(format!(
            "{name}: x must be a vector, got {}",
            other.type_name()
        ))),
    }
}

fn cumtrapz_strip(v: &[C64], x: Option<&[f64]>) -> Vec<C64> {
    let mut z = vec![C64::new(0.0, 0.0); v.len()];
    if v.len() < 2 {
        return z;
    }
    let mut acc = C64::new(0.0, 0.0);
    for i in 0..v.len() - 1 {
        let dx = match x {
            Some(xs) => xs[i + 1] - xs[i],
            None => 1.0,
        };
        acc += (v[i] + v[i + 1]) * 0.5 * dx;
        z[i + 1] = acc;
    }
    z
}

/// `diff(X)` / `diff(X, n)` / `diff(X, n, dim)`.
///
/// First difference, repeated `n` times (default 1). Vectors and 1×N / N×1
/// matrices difference along the vector and keep that orientation. A true
/// matrix defaults to dimension 1. The result is empty along an axis shorter
/// than `n + 1`. `n = 0` returns `X`.
fn builtin_diff(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(
            "diff: expected diff(X), diff(X, n), or diff(X, n, dim)".to_string(),
        ));
    }
    let n = if args.len() >= 2 {
        let s = arg_f64(&args[1])?;
        if !s.is_finite() || s < 0.0 || s.fract() != 0.0 {
            return Err(ScriptError::type_err(format!(
                "diff: n must be a non-negative integer, got {s}"
            )));
        }
        s as usize
    } else {
        1
    };
    let dim = if args.len() == 3 {
        as_dim_scalar(&args[2])
            .ok_or_else(|| ScriptError::type_err("diff: dim must be 1 or 2".to_string()))?
    } else {
        1
    };
    match &args[0] {
        Value::Vector(v) => {
            let y = diff_repeated(&v.iter().copied().collect::<Vec<_>>(), n);
            Ok(Value::Vector(Array1::from_vec(y).into()))
        }
        Value::Matrix(m) if m.nrows() <= 1 || m.ncols() <= 1 => {
            let flat: Vec<C64> = m.iter().copied().collect();
            let y = diff_repeated(&flat, n);
            Ok(repack_like(&args[0], y))
        }
        Value::Matrix(m) => {
            if dim == 1 {
                let mut cols = Vec::with_capacity(m.ncols());
                for col in m.columns() {
                    let samples: Vec<C64> = col.iter().copied().collect();
                    cols.push(diff_repeated(&samples, n));
                }
                let nrows = cols.first().map(|c| c.len()).unwrap_or(0);
                let out = Array2::from_shape_fn((nrows, cols.len()), |(i, j)| cols[j][i]);
                Ok(Value::Matrix(out.into()))
            } else {
                let mut rows = Vec::with_capacity(m.nrows());
                for row in m.rows() {
                    let samples: Vec<C64> = row.iter().copied().collect();
                    rows.push(diff_repeated(&samples, n));
                }
                let ncols = rows.first().map(|r| r.len()).unwrap_or(0);
                let out = Array2::from_shape_fn((rows.len(), ncols), |(i, j)| rows[i][j]);
                Ok(Value::Matrix(out.into()))
            }
        }
        Value::Scalar(_) | Value::Complex(_) => {
            if n == 0 {
                Ok(args[0].clone())
            } else {
                Ok(Value::Matrix(Array2::zeros((0, 1)).into()))
            }
        }
        other => Err(ScriptError::type_err(format!(
            "diff: argument must be a vector or matrix, got {}",
            other.type_name()
        ))),
    }
}

fn diff_repeated(v: &[C64], n: usize) -> Vec<C64> {
    let mut cur = v.to_vec();
    for _ in 0..n {
        if cur.len() < 2 {
            return Vec::new();
        }
        cur = (0..cur.len() - 1).map(|i| cur[i + 1] - cur[i]).collect();
    }
    cur
}

/// `fliplr(A)` — reverse the columns. A vector is a row (`size` is `[1, n]`),
/// so it is reversed. An N×1 matrix is unchanged. A scalar is unchanged.
fn builtin_fliplr(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fliplr", &args, 1)?;
    match &args[0] {
        Value::Vector(v) => {
            let mut data: Vec<C64> = v.iter().copied().collect();
            data.reverse();
            Ok(Value::Vector(Array1::from_vec(data).into()))
        }
        Value::Matrix(m) => {
            let (nr, nc) = (m.nrows(), m.ncols());
            let out = Array2::from_shape_fn((nr, nc), |(i, j)| m[[i, nc - 1 - j]]);
            Ok(Value::Matrix(out.into()))
        }
        Value::Scalar(_) | Value::Complex(_) => Ok(args[0].clone()),
        other => Err(ScriptError::type_err(format!(
            "fliplr: expected a vector or matrix, got {}",
            other.type_name()
        ))),
    }
}

/// `nextpow2(x)` — smallest integer `p` with `2^p >= |x|`, elementwise.
/// `nextpow2(0)` is 0. Non-finite values pass through (`Inf` → `Inf`, `NaN` → `NaN`).
fn builtin_nextpow2(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("nextpow2", &args, 1)?;
    let one = |c: C64| -> C64 {
        let p = nextpow2_scalar(c.norm());
        Complex::new(p, 0.0)
    };
    match &args[0] {
        Value::Scalar(n) => {
            let p = nextpow2_scalar(n.abs());
            if p.is_nan() {
                Ok(Value::Scalar(f64::NAN))
            } else {
                Ok(Value::Scalar(p))
            }
        }
        Value::Complex(c) => {
            let p = nextpow2_scalar(c.norm());
            Ok(Value::Scalar(p))
        }
        Value::Vector(v) => Ok(Value::Vector(
            Array1::from_iter(v.iter().copied().map(one)).into(),
        )),
        Value::Matrix(m) => Ok(Value::Matrix(
            Array2::from_shape_fn(m.dim(), |(i, j)| one(m[[i, j]])).into(),
        )),
        other => Err(ScriptError::type_err(format!(
            "nextpow2: expected a numeric array, got {}",
            other.type_name()
        ))),
    }
}

fn nextpow2_scalar(abs_x: f64) -> f64 {
    if abs_x.is_nan() {
        return f64::NAN;
    }
    if abs_x.is_infinite() {
        return f64::INFINITY;
    }
    if abs_x == 0.0 {
        return 0.0;
    }
    let mut p = abs_x.log2().ceil();
    // log2 of an exact power of two can round up by a hair. If 2^(p-1)
    // already covers |x|, that smaller exponent is the answer.
    if p.is_finite() && (p - 1.0).exp2() >= abs_x {
        p -= 1.0;
    }
    p
}

/// MATLAB `length`: 0 when any dimension is 0, else the largest dimension.
fn length_of_dims(dims: &[usize]) -> f64 {
    if dims.contains(&0) {
        0.0
    } else {
        dims.iter().copied().max().unwrap_or(0) as f64
    }
}

/// The MATLAB dimensions of `v`, shared by `size`, `numel`, `length`,
/// `ndims`, and `isempty`; `None` for values that have no size.
///
/// A string (either quote style) is a char row: `1×N` with `N` characters,
/// and the empty string is `0×0` like MATLAB `''`. A cell of strings is
/// `1×N`, and `{}` is `0×0`. A 1-D vector is a row, so a zero-length one
/// (`[]`, `1:0`) is `1×0`. Structs and function handles are `1×1`.
fn value_dims(v: &Value) -> Option<Vec<usize>> {
    let dims = match v {
        Value::Tensor3(t) => t.shape().to_vec(),
        Value::Vector(v) => vec![1, Shared::len(v)],
        Value::Matrix(m) => Shared::shape(m).to_vec(),
        Value::IntArray { rows, cols, .. } => vec![*rows, *cols],
        Value::Logical(a) => vec![a.rows(), a.cols()],
        Value::SparseVector(sv) => vec![1, sv.len],
        Value::SparseMatrix(sm) => vec![sm.rows, sm.cols],
        Value::Table(t) => vec![t.height(), t.width()],
        Value::Str(s) => match s.chars().count() {
            0 => vec![0, 0],
            n => vec![1, n],
        },
        Value::StringArray(v) if v.is_empty() => vec![0, 0],
        Value::StringArray(v) => vec![1, v.len()],
        Value::Scalar(_)
        | Value::Complex(_)
        | Value::Bool(_)
        | Value::Int { .. }
        | Value::Struct(_)
        | Value::Lambda { .. }
        | Value::FuncHandle(_) => vec![1, 1],
        _ => return None,
    };
    Some(dims)
}

fn no_size(name: &str, v: &Value) -> ScriptError {
    ScriptError::type_err(format!("{name}: unsupported type {}", v.type_name()))
}

fn builtin_len(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("len", &args, 1)?;
    if let Value::Tuple(t) = &args[0] {
        return Ok(Value::Scalar(t.len() as f64));
    }
    // Octave/matlab convention: length(M) = max(size(M)), and 0 when M
    // is empty (a 4×0 matrix has length 0, not 4).
    let dims = value_dims(&args[0]).ok_or_else(|| no_size("len", &args[0]))?;
    Ok(Value::Scalar(length_of_dims(&dims)))
}

fn builtin_numel(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("numel", &args, 1)?;
    let dims = value_dims(&args[0]).ok_or_else(|| no_size("numel", &args[0]))?;
    Ok(Value::Scalar(dims.iter().product::<usize>() as f64))
}

/// `isempty(x)`: true when any dimension of `x` is 0 (`numel(x) == 0`).
/// Values without a size (FIR state, audio handles, …) are not empty.
fn builtin_isempty(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("isempty", &args, 1)?;
    let empty = match &args[0] {
        Value::Tuple(t) => t.is_empty(),
        v => value_dims(v).is_some_and(|d| d.contains(&0)),
    };
    Ok(Value::Bool(empty))
}

/// `size(x)`, `size(x, dim)`, and `[d1, …, dk] = size(x)` (MATLAB rules:
/// a `dim` past the last dimension is 1; with fewer outputs than
/// dimensions the last output is the product of the rest, with more the
/// extra outputs are 1).
fn builtin_size(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("size", &args, 1, 2)?;
    let dims = value_dims(&args[0]).ok_or_else(|| no_size("size", &args[0]))?;
    if args.len() == 2 {
        if nargout > 1 {
            return Err(ScriptError::type_err(
                "size: size(x, dim) returns one output".to_string(),
            ));
        }
        let d = args[1].to_scalar().map_err(ScriptError::type_err)?;
        if !(d >= 1.0 && d.fract() == 0.0 && d.is_finite()) {
            return Err(ScriptError::type_err(format!(
                "size: dim must be a positive integer, got {d}"
            )));
        }
        let k = d as usize;
        return Ok(Value::Scalar(dims.get(k - 1).copied().unwrap_or(1) as f64));
    }
    if nargout > 1 {
        let outs = (0..nargout)
            .map(|k| {
                let d = if k + 1 == nargout {
                    dims.iter().skip(k).product::<usize>()
                } else {
                    dims.get(k).copied().unwrap_or(1)
                };
                Value::Scalar(d as f64)
            })
            .collect();
        return Ok(Value::Tuple(outs));
    }
    Ok(Value::Vector(
        Array1::from_iter(dims.iter().map(|&d| Complex::new(d as f64, 0.0))).into(),
    ))
}

/// ndims(A) — number of dimensions. Scalars/vectors/matrices report 2 (Octave
/// convention: even a scalar has ndims=2, conceptually 1×1). Tensor3 reports 3.
fn builtin_ndims(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ndims", &args, 1)?;
    let dims = value_dims(&args[0]).ok_or_else(|| no_size("ndims", &args[0]))?;
    Ok(Value::Scalar(dims.len() as f64))
}

fn builtin_table(mut args: Vec<Value>) -> Result<Value, ScriptError> {
    // Direct `table(a, b)` is intercepted in the evaluator so bare names
    // become column names. This path is `feval("table", ...)`: every
    // argument is already a value, so columns are named Var1, Var2, ...
    let mut override_names = None;
    let mut i = 0;
    while i < args.len() {
        let key = match &args[i] {
            Value::Str(s) if super::table::is_varnames(s) => true,
            _ => false,
        };
        if key {
            if override_names.is_some() {
                return Err(ScriptError::type_err(
                    "table: VariableNames specified more than once".to_string(),
                ));
            }
            if i + 1 >= args.len() {
                return Err(ScriptError::type_err(
                    "table: VariableNames needs a string array of names".to_string(),
                ));
            }
            let names_val = args.remove(i + 1);
            args.remove(i);
            override_names =
                Some(super::table::names_from_value(names_val).map_err(ScriptError::type_err)?);
        } else {
            i += 1;
        }
    }
    let inputs = args
        .into_iter()
        .map(|value| super::table::TableInput { name: None, value })
        .collect();
    super::table::build_table(inputs, override_names)
        .map(Value::Table)
        .map_err(ScriptError::type_err)
}

fn shape_rows_cols(v: &Value) -> Result<(usize, usize), ScriptError> {
    match v {
        Value::Table(t) => Ok((t.height(), t.width())),
        Value::Vector(vec) => Ok((1, vec.len())),
        Value::Matrix(m) => Ok((m.nrows(), m.ncols())),
        Value::Scalar(_) | Value::Complex(_) | Value::Int { .. } | Value::Bool(_) => Ok((1, 1)),
        Value::Logical(a) => Ok((a.rows(), a.cols())),
        Value::IntArray { rows, cols, .. } => Ok((*rows, *cols)),
        Value::SparseVector(sv) => Ok((1, sv.len)),
        Value::SparseMatrix(sm) => Ok((sm.rows, sm.cols)),
        Value::StringArray(items) => Ok((1, items.len())),
        other => Err(ScriptError::type_err(format!(
            "unsupported type {}",
            other.type_name()
        ))),
    }
}

fn builtin_height(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("height", &args, 1)?;
    let (rows, _) =
        shape_rows_cols(&args[0]).map_err(|e| ScriptError::type_err(format!("height: {e}")))?;
    Ok(Value::Scalar(rows as f64))
}

fn builtin_width(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("width", &args, 1)?;
    let (_, cols) =
        shape_rows_cols(&args[0]).map_err(|e| ScriptError::type_err(format!("width: {e}")))?;
    Ok(Value::Scalar(cols as f64))
}

fn table_edge(name: &str, args: Vec<Value>, from_start: bool) -> Result<Value, ScriptError> {
    check_args_range(name, &args, 1, 2)?;
    let Value::Table(t) = &args[0] else {
        return Err(ScriptError::type_err(format!(
            "{name}: expected a table, got {}",
            args[0].type_name()
        )));
    };
    let n = if args.len() == 2 {
        args[1]
            .to_usize()
            .map_err(|e| ScriptError::type_err(format!("{name}: {e}")))?
    } else {
        8
    };
    let out = if from_start { t.head(n) } else { t.tail(n) };
    Ok(Value::Table(out))
}

fn builtin_head(args: Vec<Value>) -> Result<Value, ScriptError> {
    table_edge("head", args, true)
}

fn builtin_tail(args: Vec<Value>) -> Result<Value, ScriptError> {
    table_edge("tail", args, false)
}

// ─── FFT builtins ──────────────────────────────────────────────────────────

/// Validate the optional explicit transform size shared by fft/ifft:
/// a positive integer scalar.
fn fft_size_arg(name: &str, v: &Value) -> Result<usize, ScriptError> {
    let n = v
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("{name}: n — {e}")))?;
    if n == 0 {
        return Err(ScriptError::type_err(format!(
            "{name}: n must be a positive integer"
        )));
    }
    Ok(n)
}

fn builtin_fft(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("fft", &args, 1, 2)?;
    let v = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let result = if args.len() == 2 {
        // fft(x, n): zero-pad or truncate to exactly n, then transform.
        let n = fft_size_arg("fft", &args[1])?;
        rustlab_dsp::fft_n(&v, n)
    } else {
        // fft(x): length-preserving — exactly length(x) bins.
        fft(&v)
    }
    .map_err(ScriptError::Dsp)?;
    Ok(Value::Vector(result.into()))
}

fn builtin_ifft(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("ifft", &args, 1, 2)?;
    let v = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let result = if args.len() == 2 {
        let n = fft_size_arg("ifft", &args[1])?;
        rustlab_dsp::ifft_n(&v, n)
    } else {
        ifft(&v)
    }
    .map_err(ScriptError::Dsp)?;
    Ok(Value::Vector(result.into()))
}

fn builtin_fftshift(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fftshift", &args, 1)?;
    let v = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    Ok(Value::Vector(fftshift(&v).into()))
}

fn builtin_fftfreq(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fftfreq", &args, 2)?;
    let n = arg_usize(&args[0])?;
    let sr = arg_f64(&args[1])?;
    let freqs = fftfreq(n, sr);
    let cv: CVector = Array1::from_iter(freqs.iter().map(|&f| Complex::new(f, 0.0)));
    Ok(Value::Vector(cv.into()))
}

/// Resolve the `window` argument of `pwelch` / `stft` to a real coefficient
/// vector. Accepts a string name (uses `default_len` segment length), an
/// integer scalar length (Hamming window of that length), or a precomputed
/// coefficient vector. Returns the coefficients plus the resolved segment
/// length.
fn resolve_window_arg(
    arg: &Value,
    default_len: usize,
    fn_name: &str,
) -> Result<Array1<f64>, ScriptError> {
    // String name → default segment length.
    if let Ok(name) = arg.to_str() {
        let wf = WindowFunction::from_str(&name, None).map_err(ScriptError::Dsp)?;
        return Ok(wf.generate(default_len));
    }
    // Scalar integer → Hamming window of that length.
    if let Value::Scalar(n) = arg {
        if *n > 0.0 && n.fract() == 0.0 {
            return Ok(WindowFunction::Hamming.generate(*n as usize));
        }
    }
    // Otherwise treat as coefficient vector (rejects complex coefficients).
    match arg {
        Value::Vector(v) => {
            let mut out = Array1::zeros(v.len());
            for (i, c) in v.iter().enumerate() {
                if c.im.abs() > 1e-12 {
                    return Err(ScriptError::type_err(format!(
                        "{fn_name}: window must be real-valued"
                    )));
                }
                out[i] = c.re;
            }
            Ok(out)
        }
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: window must be a string, integer length, or real vector (got {})",
            other.type_name()
        ))),
    }
}

fn parse_sided(arg: &Value, fn_name: &str) -> Result<Sided, ScriptError> {
    let s = arg
        .to_str()
        .map_err(|_| ScriptError::type_err(format!("{fn_name}: sided must be a string")))?;
    match s.to_ascii_lowercase().as_str() {
        "onesided" | "one-sided" | "one_sided" => Ok(Sided::OneSided),
        "twosided" | "two-sided" | "two_sided" => Ok(Sided::TwoSided),
        "auto" => Ok(Sided::Auto),
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: sided must be \"onesided\", \"twosided\", or \"auto\"; got \"{other}\""
        ))),
    }
}

/// `pwelch(x, fs, ...)` — Welch's power spectral density estimator.
///
/// Forms:
/// - `pwelch(x, fs)` — Hamming window of length `floor(2·length(x)/9)`,
///   50% overlap, `nfft = window length`, sided = auto.
/// - `pwelch(x, fs, window)` — `window` is a string name, an integer
///   length (Hamming of that length), or a real coefficient vector.
/// - `pwelch(x, fs, window, noverlap)`
/// - `pwelch(x, fs, window, noverlap, nfft)`
/// - `pwelch(x, fs, window, noverlap, nfft, sided)` — sided is
///   `"onesided"`, `"twosided"`, or `"auto"`.
///
/// Returns the tuple `[Pxx, f]` and always renders a dB-scale PSD plot
/// on the current subplot (matches `bode` / `nyquist` convention).
fn builtin_pwelch(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("pwelch", &args, 2, 6)?;
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let fs = arg_f64(&args[1])?;
    let default_len = default_segment_len(x.len()).max(8);

    let window = if args.len() >= 3 {
        resolve_window_arg(&args[2], default_len, "pwelch")?
    } else {
        WindowFunction::Hamming.generate(default_len)
    };
    let win_len = window.len();
    let noverlap = if args.len() >= 4 {
        arg_usize(&args[3])?
    } else {
        win_len / 2
    };
    let nfft = if args.len() >= 5 {
        arg_usize(&args[4])?
    } else {
        win_len
    };
    let sided = if args.len() >= 6 {
        parse_sided(&args[5], "pwelch")?
    } else {
        Sided::Auto
    };

    let (pxx, freqs) =
        pwelch_psd(&x, fs, &window, noverlap, nfft, sided).map_err(ScriptError::Dsp)?;

    let f_plot: Vec<f64> = freqs.iter().copied().collect();
    let pxx_db: Vec<f64> = pxx.iter().map(|&p| 10.0 * p.max(1e-300).log10()).collect();
    push_xy_line(
        f_plot,
        pxx_db,
        "pwelch",
        "Welch PSD",
        None,
        LineStyle::Solid,
    );
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        let sp = f.current_mut();
        sp.xlabel = "Frequency (Hz)".to_string();
        sp.ylabel = "PSD (dB/Hz)".to_string();
    });
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();

    let pxx_c: CVector = Array1::from_iter(pxx.iter().map(|&p| Complex::new(p, 0.0)));
    let freqs_c: CVector = Array1::from_iter(freqs.iter().map(|&v| Complex::new(v, 0.0)));
    Ok(Value::Tuple(vec![
        Value::Vector(pxx_c.into()),
        Value::Vector(freqs_c.into()),
    ]))
}

/// Resolve shared arguments for `stft` / `spectrogram`. Returns
/// `(x, fs, window, noverlap, nfft, sided)`.
fn resolve_stft_args(
    args: &[Value],
    fn_name: &str,
) -> Result<(CVector, f64, Array1<f64>, usize, usize, Sided), ScriptError> {
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let fs = arg_f64(&args[1])?;
    // Default stft segment length: 128.
    let default_len = 128usize.min(x.len().max(1));
    let window = if args.len() >= 3 {
        resolve_window_arg(&args[2], default_len, fn_name)?
    } else {
        WindowFunction::Hann.generate(default_len)
    };
    let win_len = window.len();
    let noverlap = if args.len() >= 4 {
        arg_usize(&args[3])?
    } else {
        win_len / 2
    };
    let nfft = if args.len() >= 5 {
        arg_usize(&args[4])?
    } else {
        win_len
    };
    let sided = if args.len() >= 6 {
        parse_sided(&args[5], fn_name)?
    } else {
        Sided::Auto
    };
    Ok((x, fs, window, noverlap, nfft, sided))
}

/// Push a real-valued, pre-dB-clipped matrix onto the current subplot as
/// an imagesc heatmap with explicit (vmin, vmax) limits. Also flips the
/// y-axis to physics convention and sets the labels. Used by both
/// `spectrogram` and (in Phase 3) `scalogram`.
fn push_db_heatmap(
    z: &rustlab_core::RMatrix,
    vmin: f64,
    vmax: f64,
    title: &str,
    colormap: &str,
    xlabel: &str,
    ylabel: &str,
) -> Result<(), ScriptError> {
    let (nrows, ncols) = (z.nrows(), z.ncols());
    if nrows == 0 || ncols == 0 {
        return Err(ScriptError::runtime(
            "spectrogram: empty matrix".to_string(),
        ));
    }
    // Full resolution: the SVG backend rasterizes heatmaps to a single embedded
    // PNG <image> sized to the plot area, so even a 64×20000 scalogram stays a
    // small file — no need to decimate the data here.
    let z_nested: Vec<Vec<f64>> = (0..nrows)
        .map(|r| (0..ncols).map(|c| z[(r, c)]).collect())
        .collect();
    let z_flat: Vec<f64> = z_nested.iter().flatten().copied().collect();
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            let sp = fig.current_mut();
            sp.clear_2d_overlays();
            sp.title.clear();
        }
        let sp = fig.current_mut();
        if !title.is_empty() && sp.title.is_empty() {
            sp.title = title.to_string();
        }
        sp.xlabel = xlabel.to_string();
        sp.ylabel = ylabel.to_string();
        // axis("xy"): row 0 sits at the bottom so frequency increases upward.
        sp.y_axis_direction = rustlab_plot::AxisYDirection::Xy;
        sp.heatmap = Some(HeatmapData {
            z: z_nested,
            colorscale: colormap.to_string(),
            kind: HeatmapKind::Imagesc,
            x_labels: None,
            y_labels: None,
            rgba: None,
            rgba_width: 0,
            rgba_height: 0,
            // Pin the dB-clipped colour range so the SVG / Plotly / viewer
            // backends all map magnitudes onto the same scale (the TUI
            // path below already takes vmin + range explicitly).
            value_min: Some(vmin),
            value_max: Some(vmax),
            origin: rustlab_plot::HeatmapOrigin::Lower,
        });
    });
    let range = (vmax - vmin).max(1e-12);
    finish_plot(render_heatmap_tui(
        &z_flat, nrows, ncols, vmin, range, title, colormap,
    ))?;
    sync_figure_outputs();
    Ok(())
}

/// `stft(x, fs, ...)` — Short-Time Fourier Transform.
///
/// Forms mirror `pwelch`. Returns the tuple `[S, f, t]` where `S` is a
/// complex matrix (rows = frequency bins, cols = time frames). When
/// called bare, also auto-renders the magnitude spectrogram.
///
/// Defaults: Hann window of length 128, 50% overlap,
/// `nfft = window length`, `sided = "auto"`.
fn builtin_stft(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("stft", &args, 2, 6)?;
    let (x, fs, window, noverlap, nfft, sided) = resolve_stft_args(&args, "stft")?;
    let (s, f, t) = stft_math(&x, fs, &window, noverlap, nfft, sided).map_err(ScriptError::Dsp)?;

    // Auto-render as a magnitude spectrogram on the current subplot.
    let (z_db, vmin, vmax) = db_clip(&s, 80.0);
    push_db_heatmap(
        &z_db,
        vmin,
        vmax,
        "STFT",
        "viridis",
        "Time (s)",
        "Frequency (Hz)",
    )?;

    let f_c: CVector = Array1::from_iter(f.iter().map(|&v| Complex::new(v, 0.0)));
    let t_c: CVector = Array1::from_iter(t.iter().map(|&v| Complex::new(v, 0.0)));
    Ok(Value::Tuple(vec![
        Value::Matrix(s.into()),
        Value::Vector(f_c.into()),
        Value::Vector(t_c.into()),
    ]))
}

/// `spectrogram(x, fs, ...)` — plot-only wrapper around `stft`.
///
/// Renders `20·log10(|S|)` via `imagesc` with viridis colormap, an 80 dB
/// dynamic range floor, and physics-convention y-axis (frequency
/// increases upward). No data returned; for the underlying matrices use
/// `[S, f, t] = stft(...)`.
fn builtin_spectrogram(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("spectrogram", &args, 2, 6)?;
    let (x, fs, window, noverlap, nfft, sided) = resolve_stft_args(&args, "spectrogram")?;
    let (s, _f, _t) =
        stft_math(&x, fs, &window, noverlap, nfft, sided).map_err(ScriptError::Dsp)?;
    let (z_db, vmin, vmax) = db_clip(&s, 80.0);
    push_db_heatmap(
        &z_db,
        vmin,
        vmax,
        "Spectrogram",
        "viridis",
        "Time (s)",
        "Frequency (Hz)",
    )?;
    Ok(Value::None)
}

/// `waterfall(x, fs, ...)` — frequency waterfall (downward-scrolling
/// spectrogram orientation).
///
/// Argument forms mirror `stft` / `spectrogram`. Returns the tuple
/// `[W, f, t]` where `W` is the `[n_time × n_freqs]` real magnitude
/// matrix in dB with **row 0 = newest segment**, and `t` is the
/// segment-centre time vector aligned with `W` rows (monotonically
/// decreasing). For the column-oriented spectrogram layout (rows = freq,
/// cols = time) use `[S, f, t] = stft(...)` and dB-scale yourself.
///
/// Phase 1: data-only. The live two-panel layout (line spectrum on top,
/// downward-scrolling waterfall below) lands in Phase 3 via
/// `waterfall_stream`.
fn builtin_waterfall(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("waterfall", &args, 2, 6)?;
    let (x, fs, window, noverlap, nfft, sided) = resolve_stft_args(&args, "waterfall")?;
    let (w, f, t) =
        waterfall_math(&x, fs, &window, noverlap, nfft, sided).map_err(ScriptError::Dsp)?;

    // Script values use complex matrices; lift the real dB magnitudes.
    let w_c = w.mapv(|v| Complex::new(v, 0.0));
    let f_c: CVector = Array1::from_iter(f.iter().map(|&v| Complex::new(v, 0.0)));
    let t_c: CVector = Array1::from_iter(t.iter().map(|&v| Complex::new(v, 0.0)));
    Ok(Value::Tuple(vec![
        Value::Matrix(w_c.into()),
        Value::Vector(f_c.into()),
        Value::Vector(t_c.into()),
    ]))
}

/// Resolve the optional wavelet-family and scales arguments shared by
/// `cwt` / `scalogram`. Returns `(scales, family_name)`.
fn resolve_cwt_args(
    args: &[Value],
    signal_len: usize,
    fn_name: &str,
) -> Result<Array1<f64>, ScriptError> {
    // arg[2] (optional): family name string. Phase 3 supports "morlet" only.
    if args.len() >= 3 {
        let name = arg_str(&args[2])?;
        if name.to_ascii_lowercase() != "morlet" {
            return Err(ScriptError::type_err(format!(
                "{fn_name}: only \"morlet\" is currently supported (got \"{name}\")"
            )));
        }
    }
    // arg[3] (optional): n_scales integer OR explicit scales vector.
    if args.len() >= 4 {
        if let Value::Scalar(n) = &args[3] {
            if *n > 0.0 && n.fract() == 0.0 {
                return Ok(default_scales(signal_len, *n as usize));
            }
        }
        match &args[3] {
            Value::Vector(v) => {
                let mut out = Array1::zeros(v.len());
                for (i, c) in v.iter().enumerate() {
                    if c.im.abs() > 1e-12 || !(c.re > 0.0) {
                        return Err(ScriptError::type_err(format!(
                            "{fn_name}: scales must be a real positive vector"
                        )));
                    }
                    out[i] = c.re;
                }
                Ok(out)
            }
            other => Err(ScriptError::type_err(format!(
                "{fn_name}: 4th arg must be n_scales (integer) or scales vector, got {}",
                other.type_name()
            ))),
        }
    } else {
        Ok(default_scales(signal_len, 64))
    }
}

/// `cwt(x, fs, ...)` — Continuous Wavelet Transform (Morlet).
///
/// Forms:
/// - `cwt(x, fs)` — 64 log-spaced scales, Morlet wavelet.
/// - `cwt(x, fs, "morlet")` — same as above.
/// - `cwt(x, fs, "morlet", n_scales)` — log-spaced grid with `n_scales` points.
/// - `cwt(x, fs, "morlet", scales_vector)` — explicit scales (real, positive).
///
/// Returns the tuple `[W, freqs, t]` where `W` is `n_scales × len(x)`
/// complex, `freqs` is `ω₀·fs/(2π·s)` per scale, `t = (0..len)/fs`.
/// Bare calls auto-render the magnitude scalogram on the current subplot.
fn builtin_cwt(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("cwt", &args, 2, 4)?;
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let fs = arg_f64(&args[1])?;
    let scales = resolve_cwt_args(&args, x.len(), "cwt")?;
    let (w, freqs, t) = cwt_morlet(&x, fs, &scales).map_err(ScriptError::Dsp)?;

    // Auto-render the scalogram on the current subplot.
    let (z_db, vmin, vmax) = db_clip(&w, 80.0);
    push_db_heatmap(
        &z_db,
        vmin,
        vmax,
        "CWT",
        "viridis",
        "Time (s)",
        "Frequency (Hz, log scale)",
    )?;

    let freqs_c: CVector = Array1::from_iter(freqs.iter().map(|&v| Complex::new(v, 0.0)));
    let t_c: CVector = Array1::from_iter(t.iter().map(|&v| Complex::new(v, 0.0)));
    Ok(Value::Tuple(vec![
        Value::Matrix(w.into()),
        Value::Vector(freqs_c.into()),
        Value::Vector(t_c.into()),
    ]))
}

/// `scalogram(x, fs, ...)` — plot-only wrapper around `cwt`.
///
/// Renders `20·log10(|W|)` via `imagesc` with a `viridis` colormap and
/// an 80 dB dynamic-range floor. Because the default scales are
/// log-spaced, the row-index axis is effectively a logarithmic
/// frequency axis (low frequency at top, high at bottom — `axis("xy")`
/// flips it so high frequencies sit at the top). No data is returned;
/// use `[W, freqs, t] = cwt(...)` for the underlying matrices.
fn builtin_scalogram(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("scalogram", &args, 2, 4)?;
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let fs = arg_f64(&args[1])?;
    let scales = resolve_cwt_args(&args, x.len(), "scalogram")?;
    let (w, _freqs, _t) = cwt_morlet(&x, fs, &scales).map_err(ScriptError::Dsp)?;
    let (z_db, vmin, vmax) = db_clip(&w, 80.0);
    push_db_heatmap(
        &z_db,
        vmin,
        vmax,
        "Scalogram",
        "viridis",
        "Time (s)",
        "Frequency (Hz, log scale)",
    )?;
    Ok(Value::None)
}

// ─── Streaming time-frequency builtins ────────────────────────────────────────

/// Extract the `DspStreamKind` Arc from a `Value::DspStreamState` arg,
/// returning a clean error message if the arg type is wrong.
fn expect_dsp_state(arg: &Value, fn_name: &str) -> Result<Arc<Mutex<DspStreamKind>>, ScriptError> {
    match arg {
        Value::DspStreamState(s) => Ok(Arc::clone(s)),
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: expected dsp_stream_state, got {}",
            other.type_name()
        ))),
    }
}

/// `pwelch_stream_init(fs, window, noverlap, nfft)`
/// `pwelch_stream_init(fs, window, noverlap, nfft, ema_alpha)`
fn builtin_pwelch_stream_init(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("pwelch_stream_init", &args, 4, 5)?;
    let fs = arg_f64(&args[0])?;
    let window = resolve_window_arg(&args[1], 256, "pwelch_stream_init")?;
    let noverlap = arg_usize(&args[2])?;
    let nfft = arg_usize(&args[3])?;
    let ema_alpha = if args.len() == 5 {
        Some(arg_f64(&args[4])?)
    } else {
        None
    };
    let state = pwelch_stream_init(fs, &window, noverlap, nfft, ema_alpha, Sided::Auto)
        .map_err(ScriptError::Dsp)?;
    Ok(Value::DspStreamState(Arc::new(Mutex::new(
        DspStreamKind::Pwelch(state),
    ))))
}

/// `[Pxx, state] = pwelch_stream(frame, state)`
fn builtin_pwelch_stream(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("pwelch_stream", &args, 2)?;
    let frame = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let state_arc = expect_dsp_state(&args[1], "pwelch_stream")?;
    let pxx = {
        let mut state = state_arc.lock().unwrap();
        match &mut *state {
            DspStreamKind::Pwelch(ps) => pwelch_stream(&frame, ps),
            _ => {
                return Err(ScriptError::type_err(
                    "pwelch_stream: state was not initialised via pwelch_stream_init".to_string(),
                ))
            }
        }
    };
    let pxx_c: CVector = Array1::from_iter(pxx.iter().map(|&p| Complex::new(p, 0.0)));
    Ok(Value::Tuple(vec![
        Value::Vector(pxx_c.into()),
        Value::DspStreamState(state_arc),
    ]))
}

/// `stft_stream_init(fs, window, noverlap, nfft)`
/// `stft_stream_init(fs, window, noverlap, nfft, sided)`
fn builtin_stft_stream_init(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("stft_stream_init", &args, 4, 5)?;
    let fs = arg_f64(&args[0])?;
    let window = resolve_window_arg(&args[1], 128, "stft_stream_init")?;
    let noverlap = arg_usize(&args[2])?;
    let nfft = arg_usize(&args[3])?;
    let sided = if args.len() == 5 {
        parse_sided(&args[4], "stft_stream_init")?
    } else {
        Sided::OneSided
    };
    let state = stft_stream_init(fs, &window, noverlap, nfft, sided).map_err(ScriptError::Dsp)?;
    Ok(Value::DspStreamState(Arc::new(Mutex::new(
        DspStreamKind::Stft(state),
    ))))
}

/// `[S_cols, state] = stft_stream(frame, state)`
fn builtin_stft_stream(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("stft_stream", &args, 2)?;
    let frame = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let state_arc = expect_dsp_state(&args[1], "stft_stream")?;
    let s = {
        let mut state = state_arc.lock().unwrap();
        match &mut *state {
            DspStreamKind::Stft(ss) => stft_stream(&frame, ss),
            _ => {
                return Err(ScriptError::type_err(
                    "stft_stream: state was not initialised via stft_stream_init".to_string(),
                ))
            }
        }
    };
    Ok(Value::Tuple(vec![
        Value::Matrix(s.into()),
        Value::DspStreamState(state_arc),
    ]))
}

/// `cwt_stream_init(fs, n_samples)`
/// `cwt_stream_init(fs, n_samples, n_scales | scales_vector)`
fn builtin_cwt_stream_init(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("cwt_stream_init", &args, 2, 3)?;
    let fs = arg_f64(&args[0])?;
    let n_samples = arg_usize(&args[1])?;
    let scales = if args.len() == 3 {
        // Integer -> default log-spaced grid with that many scales.
        if let Value::Scalar(n) = &args[2] {
            if *n > 0.0 && n.fract() == 0.0 {
                default_scales(n_samples, *n as usize)
            } else {
                return Err(ScriptError::type_err(
                    "cwt_stream_init: 3rd arg must be n_scales (positive integer) or scales vector"
                        .to_string(),
                ));
            }
        } else {
            // Vector form.
            match &args[2] {
                Value::Vector(v) => {
                    let mut out = Array1::zeros(v.len());
                    for (i, c) in v.iter().enumerate() {
                        if c.im.abs() > 1e-12 || !(c.re > 0.0) {
                            return Err(ScriptError::type_err(
                                "cwt_stream_init: scales must be real positive".to_string(),
                            ));
                        }
                        out[i] = c.re;
                    }
                    out
                }
                other => {
                    return Err(ScriptError::type_err(format!(
                        "cwt_stream_init: 3rd arg must be n_scales or scales vector, got {}",
                        other.type_name()
                    )))
                }
            }
        }
    } else {
        default_scales(n_samples, 64)
    };
    let state = cwt_stream_init(fs, n_samples, &scales).map_err(ScriptError::Dsp)?;
    Ok(Value::DspStreamState(Arc::new(Mutex::new(
        DspStreamKind::Cwt(state),
    ))))
}

/// `[W, state] = cwt_stream(frame, state)`
fn builtin_cwt_stream(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("cwt_stream", &args, 2)?;
    let frame = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let state_arc = expect_dsp_state(&args[1], "cwt_stream")?;
    let w = {
        let mut state = state_arc.lock().unwrap();
        match &mut *state {
            DspStreamKind::Cwt(cs) => cwt_stream(&frame, cs),
            _ => {
                return Err(ScriptError::type_err(
                    "cwt_stream: state was not initialised via cwt_stream_init".to_string(),
                ))
            }
        }
    };
    Ok(Value::Tuple(vec![
        Value::Matrix(w.into()),
        Value::DspStreamState(state_arc),
    ]))
}

/// `waterfall_stream_init(fs, window, noverlap, nfft, time_history)`
/// `waterfall_stream_init(fs, window, noverlap, nfft, time_history, vmin_db, vmax_db)`
/// `waterfall_stream_init(fs, window, noverlap, nfft, time_history, vmin_db, vmax_db,
///                        colormap, smooth_frames, update_every)`
///
/// Builds the streaming-waterfall state used by [`waterfall_stream`].
/// The display config (colour clip, colormap, top-panel smoothing, redraw
/// throttling) lives on the returned handle so the combined-call
/// `waterfall_stream` only ever sees `(samples, fig, state)`.
///
/// Defaults: `vmin_db = -100`, `vmax_db = 0`, `colormap = "viridis"`,
/// `smooth_frames = 1` (no smoothing), `update_every = 4`.
fn builtin_waterfall_stream_init(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("waterfall_stream_init", &args, 5, 10)?;
    let fs = arg_f64(&args[0])?;
    let window = resolve_window_arg(&args[1], 128, "waterfall_stream_init")?;
    let noverlap = arg_usize(&args[2])?;
    let nfft = arg_usize(&args[3])?;
    let time_history = arg_f64(&args[4])?;
    let vmin_db = if args.len() >= 6 {
        arg_f64(&args[5])?
    } else {
        -100.0
    };
    let vmax_db = if args.len() >= 7 {
        arg_f64(&args[6])?
    } else {
        0.0
    };
    let colormap = if args.len() >= 8 {
        arg_str(&args[7])?
    } else {
        "viridis".to_string()
    };
    let smooth_frames = if args.len() >= 9 {
        arg_usize(&args[8])?
    } else {
        1
    };
    let update_every = if args.len() >= 10 {
        arg_usize(&args[9])?
    } else {
        4
    };
    if update_every == 0 {
        return Err(ScriptError::type_err(
            "waterfall_stream_init: update_every must be >= 1".to_string(),
        ));
    }
    if !(vmin_db < vmax_db) {
        return Err(ScriptError::type_err(format!(
            "waterfall_stream_init: vmin_db ({vmin_db}) must be < vmax_db ({vmax_db})"
        )));
    }
    let state = waterfall_stream_init_dsp(fs, &window, noverlap, nfft, time_history, smooth_frames)
        .map_err(ScriptError::Dsp)?;
    Ok(Value::DspStreamState(Arc::new(Mutex::new(
        DspStreamKind::Waterfall(WaterfallStreamState {
            state,
            vmin_db,
            vmax_db,
            colormap,
            update_every,
            tick_count: 0,
            labels_set: false,
        }),
    ))))
}

/// `[fig, state] = waterfall_stream(samples, fig, state)`
///
/// Combined-call streaming waterfall: push `samples` into the state,
/// then — once `update_every` ticks have elapsed since the last redraw
/// — refresh the live figure's two panels (panel 1 = current spectrum
/// line plot, panel 2 = downward-scrolling history heatmap with
/// `HeatmapOrigin::Upper`) and call `figure_draw` for an atomic redraw.
///
/// One-time labelling: on the first redraw, the panels' titles, axis
/// labels, and data-coord limits are pushed so the viewer's tick labels
/// read in Hz / dB / seconds-ago.
fn builtin_waterfall_stream(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("waterfall_stream", &args, 3)?;
    let frame = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let fig_handle = match &args[1] {
        Value::LiveFigure(f) => Arc::clone(f),
        other => {
            return Err(ScriptError::type_err(format!(
                "waterfall_stream: expected live_figure as 2nd arg, got {}",
                other.type_name()
            )))
        }
    };
    let state_arc = expect_dsp_state(&args[2], "waterfall_stream")?;

    let mut state_lock = state_arc.lock().unwrap();
    let ws = match &mut *state_lock {
        DspStreamKind::Waterfall(w) => w,
        _ => {
            return Err(ScriptError::type_err(
                "waterfall_stream: state was not initialised via waterfall_stream_init".to_string(),
            ))
        }
    };

    let new_cols = waterfall_stream_dsp(&frame, &mut ws.state);
    if new_cols > 0 {
        ws.tick_count = ws.tick_count.wrapping_add(1);
        let should_redraw = !ws.labels_set || (ws.tick_count % ws.update_every == 0);
        if should_redraw {
            let fs = waterfall_state_fs(&ws.state);
            let n_freqs = waterfall_state_n_freqs(&ws.state);
            let n_time = waterfall_state_n_time(&ws.state);
            let hop = waterfall_state_hop(&ws.state);

            // Frequency axis (Hz), one bin per freq column. Shared by both panels.
            let nyquist = fs / 2.0;
            let freqs: Vec<f64> = (0..n_freqs)
                .map(|k| k as f64 * nyquist / (n_freqs - 1).max(1) as f64)
                .collect();
            // Spectrum: smoothed most-recent column. Always populated when
            // new_cols > 0 — the dB columns just pushed seeded the buffer.
            let spectrum = waterfall_current_spectrum(&ws.state)
                .expect("spectrum buffer non-empty after a new column was absorbed")
                .to_vec();
            let history = waterfall_current_history(&ws.state);
            let time_span = n_time as f64 * hop as f64 / fs;

            let mut fig_lock = fig_handle.lock().unwrap();
            let fig = fig_lock.as_mut().ok_or_else(|| {
                ScriptError::runtime("waterfall_stream: figure is closed".to_string())
            })?;
            if !ws.labels_set {
                fig.set_panel_labels(0, "Spectrum", "Frequency (Hz)", "Magnitude (dB)");
                fig.set_panel_labels(1, "Waterfall", "Frequency (Hz)", "Time (s, newest at top)");
                fig.set_panel_limits(
                    0,
                    (Some(0.0), Some(nyquist)),
                    (Some(ws.vmin_db), Some(ws.vmax_db)),
                );
                // Waterfall y-axis: seconds-ago, monotonically decreasing
                // downward. With HeatmapOrigin::Upper the texture's row 0
                // (newest) sits at the top; pin y limits so the top reads
                // 0 and the bottom reads -time_span.
                fig.set_panel_limits(1, (Some(0.0), Some(nyquist)), (Some(-time_span), Some(0.0)));
                ws.labels_set = true;
            }
            fig.update_panel(0, freqs, spectrum);
            fig.update_panel_heatmap(
                1,
                &history,
                &ws.colormap,
                Some(ws.vmin_db),
                Some(ws.vmax_db),
                rustlab_plot::HeatmapOrigin::Upper,
            );
            finish_plot(fig.redraw())?;
        }
    }
    drop(state_lock);

    Ok(Value::Tuple(vec![
        Value::LiveFigure(fig_handle),
        Value::DspStreamState(state_arc),
    ]))
}

fn builtin_spectrum(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("spectrum", &args, 2)?;
    let x = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let sr = arg_f64(&args[1])?;
    let n = x.len();
    if n == 0 {
        return Err(ScriptError::type_err(
            "spectrum: input vector is empty".to_string(),
        ));
    }
    // DC-centered spectrum via fftshift
    let xs = fftshift(&x);
    // DC-centered frequency axis: same rotation as fftshift
    let raw_freqs: Vec<f64> = fftfreq(n, sr).to_vec();
    let split = (n + 1) / 2;
    let shifted_freqs: Vec<f64> = raw_freqs[split..]
        .iter()
        .chain(raw_freqs[..split].iter())
        .copied()
        .collect();
    // Pack into 2×n matrix (row 0 = Hz axis, row 1 = complex spectrum)
    use ndarray::Array2;
    let mut m = Array2::zeros((2, n));
    for i in 0..n {
        m[(0, i)] = Complex::new(shifted_freqs[i], 0.0);
        m[(1, i)] = xs[i];
    }
    Ok(Value::Matrix(m.into()))
}

// ─── Kaiser FIR builtins ───────────────────────────────────────────────────

fn builtin_fir_lowpass_kaiser(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_lowpass_kaiser", &args, 4)?;
    let cutoff = arg_f64(&args[0])?;
    let tbw = arg_f64(&args[1])?;
    let attn = arg_f64(&args[2])?;
    let sr = arg_f64(&args[3])?;
    let filter = fir_lowpass_kaiser(cutoff, tbw, attn, sr)?;
    Ok(cvector_to_value(filter.coefficients))
}

fn builtin_fir_highpass_kaiser(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_highpass_kaiser", &args, 4)?;
    let cutoff = arg_f64(&args[0])?;
    let tbw = arg_f64(&args[1])?;
    let attn = arg_f64(&args[2])?;
    let sr = arg_f64(&args[3])?;
    let filter = fir_highpass_kaiser(cutoff, tbw, attn, sr)?;
    Ok(cvector_to_value(filter.coefficients))
}

fn builtin_fir_bandpass_kaiser(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_bandpass_kaiser", &args, 5)?;
    let low = arg_f64(&args[0])?;
    let high = arg_f64(&args[1])?;
    let tbw = arg_f64(&args[2])?;
    let attn = arg_f64(&args[3])?;
    let sr = arg_f64(&args[4])?;
    let filter = fir_bandpass_kaiser(low, high, tbw, attn, sr)?;
    Ok(cvector_to_value(filter.coefficients))
}

fn builtin_fir_notch(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fir_notch", &args, 5)?;
    let center = arg_f64(&args[0])?;
    let bw = arg_f64(&args[1])?;
    let sr = arg_f64(&args[2])?;
    let taps = arg_usize(&args[3])?;
    let win = parse_window(&args[4])?;
    let filter = fir_notch(center, bw, sr, taps, win)?;
    Ok(cvector_to_value(filter.coefficients))
}

fn builtin_freqz(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("freqz", &args, 3)?;
    let h = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let n = arg_usize(&args[1])?;
    let sr = arg_f64(&args[2])?;
    let (freqs, h_out) = freqz(&h, n, sr).map_err(ScriptError::Dsp)?;
    // Return as 2×n matrix: row 0 = freq axis (real), row 1 = complex response
    use ndarray::Array2;
    let mut mat: ndarray::Array2<rustlab_core::C64> = Array2::zeros((2, n));
    for k in 0..n {
        mat[[0, k]] = Complex::new(freqs[k], 0.0);
        mat[[1, k]] = h_out[k];
    }
    Ok(Value::Matrix(mat.into()))
}

// ─── Parks-McClellan FIR builtins ─────────────────────────────────────────

/// firpm(n_taps, bands, desired)  or  firpm(n_taps, bands, desired, weights)
///
/// bands and desired are vectors of normalized frequencies in [0,1] (1 = Nyquist).
/// weights is an optional vector with one value per band pair.
fn builtin_firpm(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 3 || args.len() > 4 {
        return Err(ScriptError::arg_count("firpm".into(), 3, args.len()));
    }
    let n_taps = arg_usize(&args[0])?;
    let bands = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let desired = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;

    let bands_f: Vec<f64> = bands.iter().map(|c| c.re).collect();
    let desired_f: Vec<f64> = desired.iter().map(|c| c.re).collect();

    let weights_f: Vec<f64> = if args.len() == 4 {
        let w = args[3].to_cvector().map_err(|e| ScriptError::type_err(e))?;
        w.iter().map(|c| c.re).collect()
    } else {
        vec![]
    };

    let filter = firpm(n_taps, &bands_f, &desired_f, &weights_f).map_err(ScriptError::Dsp)?;
    Ok(cvector_to_value(filter.coefficients))
}

/// firpmq(n_taps, bands, desired [, weights [, bits [, n_iter]]])
///
/// Design an integer-coefficient equiripple FIR filter.
/// Defaults: weights = uniform, bits = 16, n_iter = 8.
///
/// Returns integer-valued coefficients (e.g. 127.0, -512.0).
/// Divide by (2^(bits-1) - 1) to normalize to unit gain for freqz.
fn builtin_firpmq(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 3 || args.len() > 6 {
        return Err(ScriptError::runtime(
            "firpmq: expected 3–6 arguments: (n_taps, bands, desired [, weights [, bits [, n_iter]]])".into()
        ));
    }
    let n_taps = arg_usize(&args[0])?;
    let bands = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let desired = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;

    let bands_f: Vec<f64> = bands.iter().map(|c| c.re).collect();
    let desired_f: Vec<f64> = desired.iter().map(|c| c.re).collect();

    let weights_f: Vec<f64> = if args.len() >= 4 {
        let w = args[3].to_cvector().map_err(|e| ScriptError::type_err(e))?;
        w.iter().map(|c| c.re).collect()
    } else {
        vec![]
    };

    let bits = if args.len() >= 5 {
        arg_usize(&args[4])? as u32
    } else {
        16
    };

    let n_iter = if args.len() >= 6 {
        arg_usize(&args[5])?
    } else {
        8
    };

    let filter =
        firpmq(n_taps, &bands_f, &desired_f, &weights_f, bits, n_iter).map_err(ScriptError::Dsp)?;
    Ok(cvector_to_value(filter.coefficients))
}

// ─── Fixed-point quantization builtins ────────────────────────────────────

/// Parse a round-mode string, returning a ScriptError on failure.
fn parse_round_mode(s: &str) -> Result<RoundMode, ScriptError> {
    RoundMode::from_str(s).ok_or_else(|| {
        ScriptError::runtime(format!(
            "unknown rounding mode '{s}'; valid: floor, ceil, zero, round, round_even"
        ))
    })
}

/// Parse an overflow-mode string.
fn parse_overflow_mode(s: &str) -> Result<OverflowMode, ScriptError> {
    OverflowMode::from_str(s).ok_or_else(|| {
        ScriptError::runtime(format!(
            "unknown overflow mode '{s}'; valid: saturate, wrap"
        ))
    })
}

// ── Integer types (dev/plans/integer_types.md) ──────────────────────────────

/// Cast a value to an integer `class` under `mode`. Scalars/vectors/matrices
/// round half away from zero (via `IntClass::from_f64`); an existing integer
/// is re-ranged with `coerce`. Vectors/matrices produce an `IntArray`.
/// Complex values with a nonzero imaginary part are rejected.
fn cast_scalar_to_int(
    x: &Value,
    class: IntClass,
    mode: OverflowMode,
    name: &str,
) -> Result<Value, ScriptError> {
    let scalar = |data: i128| Value::Int {
        data,
        class,
        overflow: mode,
    };
    match x {
        Value::Int { data, .. } => Ok(scalar(class.coerce(*data, mode))),
        Value::Scalar(n) => Ok(scalar(class.from_f64(*n, mode))),
        Value::Bool(b) => Ok(scalar(class.coerce(*b as i128, mode))),
        Value::Complex(c) => {
            if c.im.abs() > 1e-12 {
                return Err(ScriptError::type_err(format!(
                    "{name}: cannot convert a complex value with nonzero imaginary part"
                )));
            }
            Ok(scalar(class.from_f64(c.re, mode)))
        }
        Value::Vector(v) => {
            let data: Vec<i128> = v.iter().map(|c| class.from_f64(c.re, mode)).collect();
            let n = data.len();
            Ok(Value::int_array(data, 1, n, class, mode))
        }
        Value::Matrix(m) => {
            let (rows, cols) = (m.nrows(), m.ncols());
            let data: Vec<i128> = m.iter().map(|c| class.from_f64(c.re, mode)).collect();
            Ok(Value::int_array(data, rows, cols, class, mode))
        }
        Value::IntArray {
            data, rows, cols, ..
        } => Ok(Value::int_array(
            data.iter().map(|&v| class.coerce(v, mode)).collect(),
            *rows,
            *cols,
            class,
            mode,
        )),
        other => Err(ScriptError::type_err(format!(
            "{name}: cannot convert {}",
            other.type_name()
        ))),
    }
}

/// Shared body for `int8` … `uint64`: `intN(x [, "saturate"|"wrap"])`.
fn int_cast_builtin(name: &str, class: IntClass, args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range(name, &args, 1, 2)?;
    let mode = if args.len() == 2 {
        parse_overflow_mode(&args[1].to_str().map_err(ScriptError::type_err)?)?
    } else {
        OverflowMode::Saturate
    };
    cast_scalar_to_int(&args[0], class, mode, name)
}

fn builtin_int8(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("int8", IntClass::Int8, args)
}
fn builtin_int16(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("int16", IntClass::Int16, args)
}
fn builtin_int32(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("int32", IntClass::Int32, args)
}
fn builtin_int64(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("int64", IntClass::Int64, args)
}
fn builtin_uint8(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("uint8", IntClass::Uint8, args)
}
fn builtin_uint16(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("uint16", IntClass::Uint16, args)
}
fn builtin_uint32(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("uint32", IntClass::Uint32, args)
}
fn builtin_uint64(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_cast_builtin("uint64", IntClass::Uint64, args)
}

/// `class(x)` — the type/class name (e.g. `"int32"`, `"double"`, `"complex"`).
fn builtin_class(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("class", &args, 1)?;
    Ok(Value::Str(args[0].type_name().to_string()))
}

/// `cast(x, "int32")` — convert to a named class (`int8`…`uint64` or `double`).
fn builtin_cast(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("cast", &args, 2)?;
    let target = args[1].to_str().map_err(ScriptError::type_err)?;
    if target == "double" {
        return builtin_double(vec![args[0].clone()]);
    }
    let class = IntClass::from_str(&target).ok_or_else(|| {
        ScriptError::type_err(format!(
            "cast: unknown target class \"{target}\" (int8…uint64 or double)"
        ))
    })?;
    cast_scalar_to_int(&args[0], class, OverflowMode::Saturate, "cast")
}

/// `intmax(["int32"])` / `intmin(["int32"])` — class extremes (default int32).
fn int_extreme(name: &str, args: Vec<Value>, want_max: bool) -> Result<Value, ScriptError> {
    check_args_range(name, &args, 0, 1)?;
    let class = if args.is_empty() {
        IntClass::Int32
    } else {
        let s = args[0].to_str().map_err(ScriptError::type_err)?;
        IntClass::from_str(&s).ok_or_else(|| {
            ScriptError::type_err(format!("{name}: unknown integer class \"{s}\""))
        })?
    };
    Ok(Value::Int {
        data: if want_max { class.max() } else { class.min() },
        class,
        overflow: OverflowMode::Saturate,
    })
}
fn builtin_intmax(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_extreme("intmax", args, true)
}
fn builtin_intmin(args: Vec<Value>) -> Result<Value, ScriptError> {
    int_extreme("intmin", args, false)
}

/// `logical(x)` — scalar `bool`, or a logical array. Exact 0 is false;
/// `NaN` and every other real are true. A nonzero imaginary part errors.
fn builtin_logical(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("logical", &args, 1)?;
    Value::to_logical(&args[0]).map_err(ScriptError::type_err)
}

/// `islogical(x)` — true for a scalar `bool` and for a logical array.
/// A numeric 0/1 array is not logical.
fn builtin_islogical(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("islogical", &args, 1)?;
    Ok(Value::Bool(matches!(
        args[0],
        Value::Bool(_) | Value::Logical(_)
    )))
}

fn builtin_and(args: Vec<Value>) -> Result<Value, ScriptError> {
    logical_binop("and", args)
}
fn builtin_or(args: Vec<Value>) -> Result<Value, ScriptError> {
    logical_binop("or", args)
}
fn builtin_xor(args: Vec<Value>) -> Result<Value, ScriptError> {
    logical_binop("xor", args)
}

/// Element-wise `and` / `or` / `xor`. Scalars stay `bool`. A scalar
/// broadcasts over an array. Array shapes must match.
fn logical_binop(name: &str, args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args(name, &args, 2)?;
    if let Some(r) = tensor3_lift::lift(name, &args, ScriptError::type_err, |a| {
        logical_binop(name, a)
    }) {
        return r;
    }
    let a = Value::to_logical(&args[0]).map_err(ScriptError::type_err)?;
    let b = Value::to_logical(&args[1]).map_err(ScriptError::type_err)?;
    let bit = |x: bool, y: bool| match name {
        "and" => x && y,
        "or" => x || y,
        _ => x != y,
    };
    match (a, b) {
        (Value::Bool(x), Value::Bool(y)) => Ok(Value::Bool(bit(x, y))),
        (Value::Bool(s), Value::Logical(a)) => {
            let filled = rustlab_core::LogicalArray::filled(a.rows(), a.cols(), s)
                .map_err(|e| ScriptError::runtime(e.to_string()))?;
            apply_logical(name, &filled, &a)
        }
        (Value::Logical(a), Value::Bool(s)) => {
            let filled = rustlab_core::LogicalArray::filled(a.rows(), a.cols(), s)
                .map_err(|e| ScriptError::runtime(e.to_string()))?;
            apply_logical(name, &a, &filled)
        }
        (Value::Logical(a), Value::Logical(b)) => apply_logical(name, &a, &b),
        _ => Err(ScriptError::type_err(format!(
            "{name}: expected logical or numeric operands"
        ))),
    }
}

fn apply_logical(
    name: &str,
    a: &rustlab_core::LogicalArray,
    b: &rustlab_core::LogicalArray,
) -> Result<Value, ScriptError> {
    let out = match name {
        "and" => a.and(b),
        "or" => a.or(b),
        _ => a.xor(b),
    };
    out.map(Value::Logical)
        .map_err(|e| ScriptError::type_err(e.to_string()))
}

/// `isinteger(x)` — true for an integer-class value.
fn builtin_isinteger(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("isinteger", &args, 1)?;
    Ok(Value::Bool(matches!(
        args[0],
        Value::Int { .. } | Value::IntArray { .. }
    )))
}

/// `isa(x, "class")` — class-name or category test. Categories: `numeric`,
/// `integer`, `float` (alias `double`); otherwise an exact class-name match.
fn builtin_isa(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("isa", &args, 2)?;
    let query = args[1].to_str().map_err(ScriptError::type_err)?;
    let v = &args[0];
    let is_int = matches!(v, Value::Int { .. } | Value::IntArray { .. });
    let is_float = matches!(
        v,
        Value::Scalar(_) | Value::Complex(_) | Value::Vector(_) | Value::Matrix(_)
    );
    let result = match query.as_str() {
        "numeric" => is_int || is_float,
        "integer" => is_int,
        "float" | "double" => is_float,
        "logical" => matches!(v, Value::Bool(_) | Value::Logical(_)),
        other => v.type_name() == other,
    };
    Ok(Value::Bool(result))
}

/// `double(x)` — convert to double precision. Integers → real scalar; bools →
/// 0/1; reals/complex/vectors/matrices are already double-backed (identity).
fn builtin_double(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("double", &args, 1)?;
    match &args[0] {
        Value::Int { data, .. } => Ok(Value::Scalar(*data as f64)),
        Value::Bool(b) => Ok(Value::Scalar(if *b { 1.0 } else { 0.0 })),
        Value::Logical(a) => Ok(Value::logical_as_double(a)),
        Value::IntArray {
            data, rows, cols, ..
        } => {
            let m = Value::int_array_to_cmatrix(data, *rows, *cols);
            // Collapse a row/column to a Vector (double), else a Matrix.
            if *rows == 1 || *cols == 1 {
                Ok(Value::Vector(m.iter().copied().collect::<CVector>().into()))
            } else {
                Ok(Value::Matrix(m.into()))
            }
        }
        v @ (Value::Scalar(_) | Value::Complex(_) | Value::Vector(_) | Value::Matrix(_)) => {
            Ok(v.clone())
        }
        other => Err(ScriptError::type_err(format!(
            "double: cannot convert {}",
            other.type_name()
        ))),
    }
}

/// qfmt(word_bits, frac_bits)
/// qfmt(word_bits, frac_bits, round_mode)
/// qfmt(word_bits, frac_bits, round_mode, overflow_mode)
fn builtin_qfmt(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 || args.len() > 4 {
        return Err(ScriptError::arg_count("qfmt".into(), 2, args.len()));
    }
    let word = arg_usize(&args[0])? as u8;
    let frac = arg_usize(&args[1])? as u8;
    let round = if args.len() >= 3 {
        parse_round_mode(&arg_str(&args[2])?)?
    } else {
        RoundMode::Floor
    };
    let overflow = if args.len() == 4 {
        parse_overflow_mode(&arg_str(&args[3])?)?
    } else {
        OverflowMode::Saturate
    };
    let spec = QFmtSpec::new(word, frac, round, overflow).map_err(ScriptError::Dsp)?;
    Ok(Value::QFmt(spec))
}

/// quantize(x, fmt)  — snap every element of x to the Q grid defined by fmt.
/// Works on scalars, complex, vectors, and matrices (real/imag quantized independently).
fn builtin_quantize(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("quantize", &args, 2)?;
    let spec = args[1].to_qfmt().map_err(|e| ScriptError::type_err(e))?;

    match &args[0] {
        Value::Scalar(n) => Ok(Value::Scalar(quantize_scalar(*n, &spec))),
        Value::Complex(c) => Ok(Value::Complex(Complex::new(
            quantize_scalar(c.re, &spec),
            quantize_scalar(c.im, &spec),
        ))),
        Value::Vector(v) => {
            let re: Vec<f64> = v.iter().map(|c| quantize_scalar(c.re, &spec)).collect();
            let im: Vec<f64> = v.iter().map(|c| quantize_scalar(c.im, &spec)).collect();
            Ok(Value::Vector(
                Array1::from_iter(re.iter().zip(im.iter()).map(|(&r, &i)| Complex::new(r, i)))
                    .into(),
            ))
        }
        Value::Matrix(m) => {
            let rows = m.nrows();
            let cols = m.ncols();
            let data: Vec<_> = m
                .iter()
                .map(|&c| Complex::new(quantize_scalar(c.re, &spec), quantize_scalar(c.im, &spec)))
                .collect();
            Ok(Value::Matrix(
                Array2::from_shape_vec((rows, cols), data)
                    .map_err(|e| ScriptError::runtime(e.to_string()))?
                    .into(),
            ))
        }
        other => Err(ScriptError::type_err(format!(
            "quantize: cannot quantize {}",
            other.type_name()
        ))),
    }
}

/// Extract a real f64 vector from a Value (scalar broadcast, vector, or real matrix row).
fn to_real_vec(v: &Value, name: &str) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Scalar(n) => Ok(vec![*n]),
        Value::Vector(v) => Ok(v.iter().map(|c| c.re).collect()),
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            Ok(m.iter().map(|c| c.re).collect())
        }
        other => Err(ScriptError::type_err(format!(
            "{name}: expected real scalar, vector, or 1-D matrix, got {}",
            other.type_name()
        ))),
    }
}

/// qadd(a, b, fmt)  — element-wise add then quantize to fmt.
fn builtin_qadd(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("qadd", &args, 3)?;
    let a = to_real_vec(&args[0], "qadd")?;
    let b = to_real_vec(&args[1], "qadd")?;
    let spec = args[2].to_qfmt().map_err(|e| ScriptError::type_err(e))?;
    let y = fixed_qadd(&a, &b, &spec).map_err(ScriptError::Dsp)?;
    Ok(cvector_to_value(Array1::from_iter(
        y.iter().map(|&v| Complex::new(v, 0.0)),
    )))
}

/// qmul(a, b, fmt)  — element-wise multiply then quantize to fmt.
fn builtin_qmul(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("qmul", &args, 3)?;
    let a = to_real_vec(&args[0], "qmul")?;
    let b = to_real_vec(&args[1], "qmul")?;
    let spec = args[2].to_qfmt().map_err(|e| ScriptError::type_err(e))?;
    let y = fixed_qmul(&a, &b, &spec).map_err(ScriptError::Dsp)?;
    Ok(cvector_to_value(Array1::from_iter(
        y.iter().map(|&v| Complex::new(v, 0.0)),
    )))
}

/// qconv(x, h, fmt)  — fixed-point FIR convolution, output quantized to fmt.
fn builtin_qconv(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("qconv", &args, 3)?;
    let x = to_real_vec(&args[0], "qconv")?;
    let h = to_real_vec(&args[1], "qconv")?;
    let spec = args[2].to_qfmt().map_err(|e| ScriptError::type_err(e))?;
    let y = fixed_qconv(&x, &h, &spec);
    Ok(cvector_to_value(Array1::from_iter(
        y.iter().map(|&v| Complex::new(v, 0.0)),
    )))
}

/// snr(x_ref, x_quantized)  — signal-to-noise ratio in dB.
fn builtin_snr(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("snr", &args, 2)?;
    let x_ref = to_real_vec(&args[0], "snr")?;
    let x_q = to_real_vec(&args[1], "snr")?;
    let db = snr_db(&x_ref, &x_q).map_err(ScriptError::Dsp)?;
    Ok(Value::Scalar(db))
}

// ─── I/O builtins ──────────────────────────────────────────────────────────

fn builtin_ischar(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ischar", &args, 1)?;
    Ok(Value::Bool(matches!(args[0], Value::Str(_))))
}

fn builtin_line_io_unreachable(_args: Vec<Value>) -> Result<Value, ScriptError> {
    Err(ScriptError::runtime(
        "internal dispatch missed the evaluator".to_string(),
    ))
}

fn builtin_print(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("print", &args, 0, 16)?;
    let nf = super::value::active_number_format();
    let mut out = String::new();
    for (i, v) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&v.format_display(nf));
    }
    super::output::script_println(&out);
    Ok(Value::None)
}

/// Plotting threshold: every imaginary part below `1e-10` draws as real.
/// Not a value rule. `abs` and the scalar functions use an exact-zero imag.
fn is_real_vector(v: &CVector) -> bool {
    v.iter().all(|c| c.im.abs() < 1e-10)
}

// ─── Plot options helper ────────────────────────────────────────────────────

/// Marker request on a plotting call.
///
/// The renderers draw one mark — a filled circle — so only the circle
/// spellings are accepted. Taking `"s"` or `"^"` and quietly drawing a circle
/// would be the same silent substitution this option set is trying to stop.
#[derive(Debug, Clone, Copy, PartialEq)]
enum MarkerSpec {
    /// Draw the series as point marks with no connecting line.
    Circle,
    /// Explicit opt-out — draw the line, no marks.
    None,
}

impl MarkerSpec {
    fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "o" | "." | "circle" | "point" => Some(Self::Circle),
            "none" | "" => Some(Self::None),
            _ => None,
        }
    }
    const KNOWN_NAMES: &'static str = "o/./circle/point, none";
}

struct PlotOpts {
    color: Option<SeriesColor>,
    label: Option<String>,
    style: LineStyle,
    marker: Option<MarkerSpec>,
}

impl PlotOpts {
    /// True when the caller asked for point marks instead of a line.
    fn wants_markers(&self) -> bool {
        self.marker == Some(MarkerSpec::Circle)
    }
}

impl Default for PlotOpts {
    fn default() -> Self {
        Self {
            color: None,
            label: None,
            style: LineStyle::Solid,
            marker: None,
        }
    }
}

/// One-line stderr diagnostic when non-finite values (NaN/Inf) flow into a
/// plot builtin. The renderers handle them defensively (gray cells,
/// saturated scale, skipped points) but silently — figures have shipped as
/// broken data with no hint at render time.
fn warn_non_finite_plot_data(builtin: &str, args: &[Value]) {
    let count_c = |c: &C64| !c.re.is_finite() || !c.im.is_finite();
    let mut n = 0usize;
    for a in args {
        match a {
            Value::Scalar(x) if !x.is_finite() => n += 1,
            Value::Vector(v) => n += v.iter().filter(|c| count_c(c)).count(),
            Value::Matrix(m) => n += m.iter().filter(|c| count_c(c)).count(),
            _ => {}
        }
    }
    if n > 0 {
        eprintln!("{builtin}: warning: {n} non-finite value(s) (NaN/Inf) in plot data");
    }
}

/// The option keys [`parse_plot_opts_for`] understands — kept next to the
/// parser so the "unknown option" message can't drift from it.
const KNOWN_PLOT_OPTS: &str = "color/colour, label, style, marker";

/// Parse trailing key-value string pairs from args slice.
///
/// An unrecognized key is reported and skipped, not treated as end-of-options.
/// Stopping at the first unknown key silently discarded every argument after
/// it too, so `plot(x, y, "marker", "o", "color", "red")` dropped the colour
/// as well and drew a palette hue with no warning at all.
/// Returns the options and the number of arguments consumed. The caller needs
/// the count to tell a genuine trailing title from an argument the parser gave
/// up on — inferring that from the remainder's parity is wrong, because when
/// parsing stops early the leftover is not where parity says it is.
fn parse_plot_opts_for(builtin: &str, args: &[Value]) -> (PlotOpts, usize) {
    let mut opts = PlotOpts::default();
    let mut i = 0;
    while i + 1 < args.len() {
        // A non-string key means we are no longer looking at options at all;
        // hand the rest back to the caller rather than guessing.
        let Ok(k) = args[i].to_str() else { break };
        // A non-string *value* is a typo'd option, not end-of-options: warn
        // and step over the pair so later options still apply. Breaking here
        // is what made `plot(x, y, "linewidth", 3, "color", "red")` drop the
        // colour in silence.
        let Ok(v) = args[i + 1].to_str() else {
            eprintln!(
                "{builtin}: warning: option '{k}' needs a string value — ignored. \
                 Known options: {KNOWN_PLOT_OPTS}"
            );
            i += 2;
            continue;
        };
        match k.to_lowercase().as_str() {
            "color" | "colour" => {
                opts.color = SeriesColor::parse(&v);
                if opts.color.is_none() {
                    eprintln!(
                        "{builtin}: warning: unrecognized color '{v}' — using a palette \
                         color. Known: {}",
                        SeriesColor::KNOWN_NAMES
                    );
                }
            }
            "label" => opts.label = Some(v),
            // Any value that wasn't "dashed" used to fall through to Solid, so
            // a typo'd or unsupported style silently drew the default line.
            "style" => match v.to_lowercase().as_str() {
                "dashed" => opts.style = LineStyle::Dashed,
                "solid" => opts.style = LineStyle::Solid,
                other => eprintln!(
                    "{builtin}: warning: unrecognized style '{other}' — using solid. \
                     Known: solid, dashed"
                ),
            },
            "marker" => match MarkerSpec::parse(&v) {
                Some(m) => opts.marker = Some(m),
                None => eprintln!(
                    "{builtin}: warning: unrecognized marker '{v}' — ignored. Known: {}",
                    MarkerSpec::KNOWN_NAMES
                ),
            },
            other => eprintln!(
                "{builtin}: warning: unknown option '{other}' — ignored. \
                 Known options: {KNOWN_PLOT_OPTS}"
            ),
        }
        i += 2;
    }
    (opts, i)
}

/// Parse a plotting builtin's trailing arguments: key/value option pairs
/// followed by an optional title.
///
/// One entry point for `plot`, `stem` and `scatter` so the three cannot drift
/// — they previously each had their own copy of the title rule and disagreed
/// about when a title survives.
fn parse_trailing_plot_args(builtin: &str, rem: &[Value]) -> (PlotOpts, String) {
    // MATLAB's grammar is `plot(x, y, LineSpec, Name, Value, ...)` — a bare
    // colour spec may LEAD the option pairs. Options come in pairs, so a
    // leading spec makes the remainder odd; without this the pair-parser ate
    // `("r", "label")` as one bogus option and the real label became a title.
    let leading_spec = match rem.first().map(|v| v.to_str()) {
        Some(Ok(s)) if rem.len() % 2 == 1 && SeriesColor::is_base_spec(&s) => {
            SeriesColor::parse(&s)
        }
        _ => None,
    };
    let rem = if leading_spec.is_some() {
        &rem[1..]
    } else {
        rem
    };

    let (mut opts, consumed) = parse_plot_opts_for(builtin, rem);
    if opts.color.is_none() {
        opts.color = leading_spec;
    }
    let title = match &rem[consumed..] {
        [] => String::new(),
        [one] => match one.to_str() {
            // Only the historical spellings act as a bare colour spec. Gating
            // on `is_base_spec` keeps the newly-added names from reclassifying
            // one-word titles: `plot(y, "Gold")` stays a titled chart.
            Ok(s) if SeriesColor::is_base_spec(&s) => {
                if opts.color.is_none() {
                    opts.color = SeriesColor::parse(&s);
                }
                String::new()
            }
            Ok(s) => s,
            Err(_) => {
                eprintln!("{builtin}: warning: trailing argument is not a string — ignored");
                String::new()
            }
        },
        extra => {
            eprintln!(
                "{builtin}: warning: {} trailing argument(s) ignored — expected \
                 \"key\", \"value\" pairs optionally followed by a title",
                extra.len()
            );
            String::new()
        }
    };
    (opts, title)
}

/// A compact MATLAB line spec: a base colour, a line style (`-`, `--`, `:`,
/// `-.`), a marker, or a combination such as `r--`, `ko`, or `b-o`.
/// `:` and `-.` draw dashed — the renderers only have solid and dashed.
/// Marker letters match MATLAB (`+ o * . x s d ^ v > < p h`); every backend
/// draws them as a filled circle. An extended colour name (`"Gold"`) is not
/// a line spec, so it can still be a title.
struct ParsedLineSpec {
    color: Option<SeriesColor>,
    style: Option<LineStyle>,
    marker: bool,
}

/// MATLAB LineSpec marker characters (single code point each).
fn is_line_spec_marker(s: &str) -> bool {
    matches!(
        s,
        "o" | "." | "+" | "*" | "x" | "s" | "d" | "^" | "v" | ">" | "<" | "p" | "h"
    )
}

fn parse_line_spec(s: &str) -> Option<ParsedLineSpec> {
    if SeriesColor::is_base_spec(s) {
        return Some(ParsedLineSpec {
            color: SeriesColor::parse(s),
            style: None,
            marker: false,
        });
    }
    let mut rest = s;
    let mut color = None;
    if let Some(first) = rest.chars().next() {
        let letter = first.to_ascii_lowercase().to_string();
        if matches!(
            letter.as_str(),
            "r" | "g" | "b" | "c" | "m" | "y" | "k" | "w"
        ) {
            color = SeriesColor::parse(&letter);
            rest = &rest[first.len_utf8()..];
        }
    }
    let style = if let Some(tail) = rest.strip_prefix("--") {
        rest = tail;
        Some(LineStyle::Dashed)
    } else if let Some(tail) = rest.strip_prefix("-.") {
        rest = tail;
        Some(LineStyle::Dashed)
    } else if let Some(tail) = rest.strip_prefix(':') {
        rest = tail;
        Some(LineStyle::Dashed)
    } else if let Some(tail) = rest.strip_prefix('-') {
        rest = tail;
        Some(LineStyle::Solid)
    } else {
        None
    };
    let marker = if is_line_spec_marker(rest) {
        rest = "";
        true
    } else {
        false
    };
    if !rest.is_empty() || (color.is_none() && style.is_none() && !marker) {
        return None;
    }
    Some(ParsedLineSpec {
        color,
        style,
        marker,
    })
}

fn is_plot_xy_data(v: &Value) -> bool {
    matches!(v, Value::Vector(_) | Value::Scalar(_) | Value::Complex(_))
}

fn numeric_series_len(v: &Value) -> Option<usize> {
    match v {
        Value::Vector(vec) => Some(vec.len()),
        Value::Scalar(_) | Value::Complex(_) => Some(1),
        _ => None,
    }
}

/// True when `rem` (the arguments after the pairs already parsed) still
/// contains a vector that would be another series. String option values are
/// skipped, and so is a scalar option value such as `"linewidth", 3`. A
/// vector after a non-spec string is another series, not an option value.
fn tail_hides_another_series(rem: &[Value]) -> bool {
    let mut i = 0;
    while i < rem.len() {
        if numeric_series_len(&rem[i]).is_some_and(|n| n != 1) {
            return true;
        }
        if rem[i].to_str().is_ok() && i + 1 < rem.len() {
            if numeric_series_len(&rem[i + 1]).is_some_and(|n| n != 1) {
                return true;
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    false
}

fn plot_real_samples(v: &Value) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Vector(vec) => Ok(vec.iter().map(|c| c.re).collect()),
        Value::Scalar(n) => Ok(vec![*n]),
        Value::Complex(c) => Ok(vec![c.re]),
        other => Err(ScriptError::type_err(format!(
            "plot: expected numeric data, got {}",
            other.type_name()
        ))),
    }
}

struct PlotPair {
    x: Vec<f64>,
    y: Vec<f64>,
    color: Option<SeriesColor>,
    style: Option<LineStyle>,
    marker: bool,
}

/// `plot(x1, y1, x2, y2, ...)` with an optional line spec after each pair.
///
/// Returns `Ok(None)` when the call is one series without a style or marker
/// (including `plot(y)`, `plot(y, "title")`, and `plot(y1, y2)`, which is one
/// x/y pair) so the existing path keeps its title and colour rules. A bare
/// colour such as `"r"` stays on that path. Two or more pairs are drawn here,
/// and so is a single pair whose spec names a line style or a marker
/// (`"r--"`, `"ko"`): the one-series path only knows a bare colour and used
/// anything longer as the title. A dangling numeric argument is an error —
/// it is not dropped.
fn plot_multiple_pairs(args: &[Value]) -> Result<Option<()>, ScriptError> {
    // A true 2-D matrix is the column-series form plot(M) / plot(X, M).
    if args
        .iter()
        .any(|a| matches!(a, Value::Matrix(m) if m.nrows() > 1 && m.ncols() > 1))
    {
        return Ok(None);
    }
    let mut i = 0;
    let mut pairs: Vec<PlotPair> = Vec::new();
    // A single pair whose spec names a line style or a marker (`"r--"`,
    // `"ko"`) is drawn here too: the one-series path below only knows a bare
    // colour and took anything longer for the title.
    let mut styled = false;
    while i < args.len() && is_plot_xy_data(&args[i]) {
        if i + 1 < args.len() && is_plot_xy_data(&args[i + 1]) {
            let x = plot_real_samples(&args[i])?;
            let y = plot_real_samples(&args[i + 1])?;
            if x.len() != y.len() {
                return Err(ScriptError::type_err(format!(
                    "plot: x length ({}) must match y length ({})",
                    x.len(),
                    y.len()
                )));
            }
            i += 2;
            let mut pair = PlotPair {
                x,
                y,
                color: None,
                style: None,
                marker: false,
            };
            if i < args.len() {
                if let Ok(s) = args[i].to_str() {
                    if let Some(spec) = parse_line_spec(&s) {
                        styled |= spec.style.is_some() || spec.marker;
                        pair.color = spec.color;
                        pair.style = spec.style;
                        pair.marker = spec.marker;
                        i += 1;
                    }
                }
            }
            pairs.push(pair);
        } else if pairs.is_empty() {
            // plot(y) or plot(y, "title") — one series, not a pair list.
            return Ok(None);
        } else {
            return Err(ScriptError::type_err(
                "plot: incomplete x/y pair (each series needs both x and y)".to_string(),
            ));
        }
    }
    if pairs.len() < 2 && !styled {
        // One series plus options. A numeric option value (`"linewidth", 3`)
        // is not another series. A vector after a non-spec string is: that
        // used to be dropped after a warning.
        if pairs.len() == 1 && tail_hides_another_series(&args[i..]) {
            let bad = args[i]
                .to_str()
                .unwrap_or_else(|_| args[i].type_name().to_string());
            return Err(ScriptError::type_err(format!(
                "plot: expected a line spec between x/y pairs, got '{bad}'"
            )));
        }
        return Ok(None);
    }
    let (opts, title) = parse_trailing_plot_args("plot", &args[i..]);
    // A multi-pair call must not quietly ignore a leftover that is neither
    // a key/value option nor a single title. Re-check the tail: after an
    // optional leading colour spec and key/value pairs, at most one string
    // remains.
    reject_unparsed_plot_tail(&args[i..])?;

    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            let sp = fig.current_mut();
            sp.clear_2d_overlays();
            sp.title.clear();
        }
        for pair in pairs {
            let color = pair.color.or(opts.color);
            let style = pair.style.clone().unwrap_or_else(|| opts.style.clone());
            // MATLAB LineSpec: marker alone (`ko`, `o`) → points; line style
            // alone (`r--`, `-`) → line; both (`b-o`, `r--s`) → line + marks.
            // Keyword `"marker","o"` without a LineSpec style still means
            // points-only (one-point lines would otherwise draw nothing).
            let marker_only = (pair.marker && pair.style.is_none())
                || (pair.style.is_none() && !pair.marker && opts.wants_markers());
            let line_with_markers = pair.marker && pair.style.is_some();
            let color = color.unwrap_or_else(|| fig.next_color());
            let sp = fig.current_mut();
            if !title.is_empty() && sp.title.is_empty() {
                sp.title = title.clone();
            }
            sp.series.push(rustlab_plot::Series {
                label: opts.label.clone().unwrap_or_default(),
                x_data: pair.x,
                y_data: pair.y,
                color,
                style,
                kind: if marker_only {
                    rustlab_plot::PlotKind::Scatter
                } else {
                    rustlab_plot::PlotKind::Line
                },
                y_err_neg: None,
                y_err_pos: None,
                markers: line_with_markers,
            });
        }
    });
    finish_plot(render_figure_terminal())?;
    Ok(Some(()))
}

/// Error when a multi-pair tail is not key/value options plus an optional
/// title. A single leftover string is the title. A leading base colour
/// spec (the odd-length case `parse_trailing_plot_args` already accepts)
/// is a default colour, not an error.
fn reject_unparsed_plot_tail(rem: &[Value]) -> Result<(), ScriptError> {
    let mut items = rem;
    if items.len() % 2 == 1 {
        if let Some(Ok(s)) = items.first().map(|v| v.to_str()) {
            if SeriesColor::is_base_spec(&s) {
                items = &items[1..];
            }
        }
    }
    let mut i = 0;
    while i + 1 < items.len() {
        let k = items[i].to_str().map_err(|_| {
            ScriptError::type_err(
                "plot: extra arguments after x/y pairs must be \"key\", \"value\" options or a title"
                    .to_string(),
            )
        })?;
        let known = matches!(
            k.to_lowercase().as_str(),
            "color" | "colour" | "label" | "style" | "marker"
        );
        if !known {
            return Err(ScriptError::type_err(format!(
                "plot: unexpected argument '{k}' after x/y pairs"
            )));
        }
        if items[i + 1].to_str().is_err() {
            return Err(ScriptError::type_err(format!(
                "plot: option '{k}' needs a string value"
            )));
        }
        i += 2;
    }
    if items.len() - i > 1 {
        return Err(ScriptError::type_err(format!(
            "plot: {} unexpected argument(s) after x/y pairs",
            items.len() - i
        )));
    }
    Ok(())
}

// ─── plot builtin ──────────────────────────────────────────────────────────

fn builtin_plot(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count("plot".to_string(), 1, 0));
    }
    let mut args = args;
    flatten_column_matrix_args(&mut args);

    // Categorical line plot: plot({"A","B","C"}, y[, "title"]) — string-array
    // labels on the x-axis, mirroring bar(labels, y). Substitute x = 1..=n
    // and stash the labels on the subplot so all three backends render them.
    if let Value::StringArray(labels) = &args[0] {
        if args.len() < 2 {
            return Err(ScriptError::type_err(
                "plot: string array labels require a y-data argument".to_string(),
            ));
        }
        let y_data: Vec<f64> = to_real_vector(&args[1])?.to_vec();
        if labels.len() != y_data.len() {
            return Err(ScriptError::type_err(format!(
                "plot: labels length ({}) must match y-data length ({})",
                labels.len(),
                y_data.len()
            )));
        }
        let title = if args.len() > 2 {
            args[2].to_str().unwrap_or_default()
        } else {
            String::new()
        };
        let x_data: Vec<f64> = (1..=labels.len()).map(|i| i as f64).collect();
        let labels_for_state = labels.clone();
        push_xy_line(x_data, y_data, "value", &title, None, LineStyle::Solid);
        FIGURE.with(|fig| {
            fig.borrow_mut().current_mut().x_labels = Some(labels_for_state);
        });
        finish_plot(render_figure_terminal())?;
        sync_figure_outputs();
        return Ok(Value::None);
    }

    if plot_multiple_pairs(&args)?.is_some() {
        sync_figure_outputs();
        return Ok(Value::None);
    }

    // Determine if first two args are both data (x, y) or single data + options
    let (x_opt, y_val, opts_start) = match (&args[0], args.get(1)) {
        (Value::Vector(_) | Value::Matrix(_), Some(Value::Vector(_) | Value::Matrix(_))) => {
            // plot(x, y, ...) or plot(x, M, ...)
            (Some(&args[0]), &args[1], 2)
        }
        _ => {
            // plot(v, ...) or plot(M, ...)
            (None, &args[0], 1)
        }
    };

    // Options, then an optional title. A lone trailing string that is a
    // MATLAB-style colour spec (e.g. `"r"`) sets the colour instead.
    let (opts, title) = parse_trailing_plot_args("plot", &args[opts_start..]);
    let label = opts.label.as_deref().unwrap_or("").to_string();

    match y_val {
        Value::Matrix(m) => {
            // Each column of Y is a series. X resolves per column:
            //   - no X      → 0-based row indices, shared by every column
            //   - vector X  → same x for every column (broadcast), len == rows
            //   - matrix X  → MATLAB column pairing: Y(:,k) vs X(:,k), same size
            let (nrows, ncols) = (m.nrows(), m.ncols());
            let x_cols: Option<Vec<Vec<f64>>> = match x_opt {
                None => None,
                Some(Value::Vector(xv)) => {
                    if xv.len() != nrows {
                        return Err(ScriptError::type_err(format!(
                            "plot: x length ({}) must match y rows ({})",
                            xv.len(),
                            nrows
                        )));
                    }
                    let x: Vec<f64> = xv.iter().map(|c| c.re).collect();
                    Some(vec![x; ncols])
                }
                Some(Value::Matrix(xm)) => {
                    if xm.nrows() != nrows || xm.ncols() != ncols {
                        return Err(ScriptError::type_err(format!(
                            "plot: X ({}\u{d7}{}) and Y ({}\u{d7}{}) must have the same size",
                            xm.nrows(),
                            xm.ncols(),
                            nrows,
                            ncols
                        )));
                    }
                    Some(
                        (0..ncols)
                            .map(|j| xm.column(j).iter().map(|c| c.re).collect())
                            .collect(),
                    )
                }
                Some(other) => {
                    return Err(ScriptError::type_err(format!(
                        "plot: x must be a vector or matrix, got {}",
                        other.type_name()
                    )))
                }
            };
            let columns: Vec<(Vec<f64>, Vec<f64>, String)> = (0..ncols)
                .map(|col| {
                    let x_data: Vec<f64> = match &x_cols {
                        Some(cols) => cols[col].clone(),
                        None => (0..nrows).map(|i| i as f64).collect(),
                    };
                    let y_data: Vec<f64> = m.column(col).iter().map(|c| c.re).collect();
                    // No default per-column label → no spurious legend; a
                    // legend appears only via legend(...) (MATLAB behaviour).
                    (x_data, y_data, label.clone())
                })
                .collect();
            // One push for the whole matrix: a per-column loop would clear
            // the subplot on each call and keep only the last column.
            let kind = if opts.wants_markers() {
                rustlab_plot::PlotKind::Scatter
            } else {
                rustlab_plot::PlotKind::Line
            };
            push_xy_lines(columns, &title, opts.color, opts.style.clone(), kind);
            finish_plot(render_figure_terminal())
        }
        Value::Vector(v) => {
            let x_data: Vec<f64> = match x_opt {
                Some(Value::Vector(xv)) => xv.iter().map(|c| c.re).collect(),
                // A matrix X against a vector Y has no column to pair with;
                // transpose Y to a matrix (or pass a vector X) instead of
                // having X silently dropped for row indices.
                Some(Value::Matrix(xm)) => {
                    return Err(ScriptError::type_err(format!(
                        "plot: X is a {}\u{d7}{} matrix but Y is a vector; \
                         X and Y must have the same size, or X must be a vector",
                        xm.nrows(),
                        xm.ncols()
                    )))
                }
                _ => (0..v.len()).map(|i| i as f64).collect(),
            };
            if x_data.len() != v.len() {
                return Err(ScriptError::type_err(format!(
                    "plot: x length ({}) must match y length ({})",
                    x_data.len(),
                    v.len()
                )));
            }
            if is_real_vector(v) {
                let y_data: Vec<f64> = v.iter().map(|c| c.re).collect();
                // No default label: a legend appears only when the user calls
                // legend(...) (MATLAB behaviour), not on every plain plot.
                if opts.wants_markers() {
                    // MATLAB `plot(x, y, 'o')`: marks, no connecting line. A
                    // one-point series drawn as a line renders nothing at all.
                    push_xy_scatter(x_data, y_data, label.as_str(), &title, opts.color);
                } else {
                    push_xy_line(
                        x_data,
                        y_data,
                        label.as_str(),
                        &title,
                        opts.color,
                        opts.style,
                    );
                }
                finish_plot(render_figure_terminal())
            } else {
                // Complex: push magnitude + real
                FIGURE.with(|fig| {
                    let mut fig = fig.borrow_mut();
                    if !fig.hold {
                        fig.current_mut().clear_2d_overlays();
                    }
                    let sp = fig.current_mut();
                    if !title.is_empty() && sp.title.is_empty() {
                        sp.title = title.clone();
                    }
                    let mag_color = opts.color.unwrap_or(SeriesColor::Blue);
                    sp.series.push(rustlab_plot::Series {
                        label: "magnitude".to_string(),
                        x_data: x_data.clone(),
                        y_data: v.iter().map(|c| c.norm()).collect(),
                        color: mag_color,
                        style: opts.style.clone(),
                        kind: rustlab_plot::PlotKind::Line,
                        y_err_neg: None,
                        y_err_pos: None,
                        markers: false,
                    });
                    sp.series.push(rustlab_plot::Series {
                        label: "real".to_string(),
                        x_data,
                        y_data: v.iter().map(|c| c.re).collect(),
                        color: SeriesColor::Green,
                        style: opts.style.clone(),
                        kind: rustlab_plot::PlotKind::Line,
                        y_err_neg: None,
                        y_err_pos: None,
                        markers: false,
                    });
                });
                finish_plot(render_figure_terminal())
            }
        }
        Value::Scalar(n) => {
            let x_data = vec![0.0f64];
            let y_data = vec![*n];
            if opts.wants_markers() {
                push_xy_scatter(x_data, y_data, label.as_str(), &title, opts.color);
            } else {
                push_xy_line(
                    x_data,
                    y_data,
                    label.as_str(),
                    &title,
                    opts.color,
                    opts.style,
                );
            }
            finish_plot(render_figure_terminal())
        }
        other => Err(ScriptError::type_err(format!(
            "plot: cannot plot {}",
            other
        ))),
    }?;
    sync_figure_outputs();
    Ok(Value::None)
}

fn builtin_stem(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count("stem".to_string(), 1, 0));
    }
    let mut args = args;
    flatten_column_matrix_args(&mut args);

    let (x_opt, y_val, opts_start) = match (&args[0], args.get(1)) {
        (Value::Vector(_), Some(Value::Vector(_))) => (Some(&args[0]), &args[1], 2),
        _ => (None, &args[0], 1),
    };

    // Named "stem" so its diagnostics do not point the user at plot().
    let (opts, title) = parse_trailing_plot_args("stem", &args[opts_start..]);
    let label = opts.label.as_deref().unwrap_or("").to_string(); // no default legend

    match y_val {
        Value::Vector(v) => {
            let x_data: Vec<f64> = if let Some(Value::Vector(xv)) = x_opt {
                xv.iter().map(|c| c.re).collect()
            } else {
                (0..v.len()).map(|i| i as f64).collect()
            };
            let y_data: Vec<f64> = v.iter().map(|c| c.re).collect();
            push_xy_stem(x_data, y_data, &label, &title, opts.color);
        }
        Value::Scalar(n) => {
            push_xy_stem(vec![0.0], vec![*n], &label, &title, opts.color);
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "stem: cannot plot {}",
                other
            )))
        }
    }
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

/// Real vector samples for `errorbar` arguments (row- or column-shaped).
fn errorbar_real_vec(name: &str, v: &Value) -> Result<Vec<f64>, ScriptError> {
    match v {
        Value::Vector(a) => Ok(a.iter().map(|c| c.re).collect()),
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            Ok(m.iter().map(|c| c.re).collect())
        }
        Value::Scalar(n) => Ok(vec![*n]),
        Value::Complex(z) => Ok(vec![z.re]),
        other => Err(ScriptError::type_err(format!(
            "errorbar: {name} must be a real vector, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_errorbar(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::arg_count("errorbar".to_string(), 2, 0));
    }
    let mut args = args;
    flatten_column_matrix_args(&mut args);

    // Leading numeric args are data; the rest are style / key-value / title
    // (same split as MATLAB: a trailing string is style or title, not data).
    let mut n_data = 0usize;
    while n_data < args.len() {
        match &args[n_data] {
            Value::Vector(_) | Value::Matrix(_) | Value::Scalar(_) | Value::Complex(_) => {
                n_data += 1;
            }
            _ => break,
        }
    }
    if n_data < 2 {
        return Err(ScriptError::type_err(
            "errorbar: need at least y and e (or x, y, e)".to_string(),
        ));
    }
    if n_data > 4 {
        return Err(ScriptError::type_err(
            "errorbar: too many data arguments (use errorbar(y,e), errorbar(x,y,e), or errorbar(x,y,neg,pos))"
                .to_string(),
        ));
    }

    // MATLAB LineSpec (`"r--"`, `"bo"`) may lead the trailing args — same
    // grammar as `plot(x, y, LineSpec, Name, Value, ...)`.
    let mut rem = &args[n_data..];
    let mut line_color = None;
    let mut line_style = None;
    if let Some(Ok(s)) = rem.first().map(|v| v.to_str()) {
        if let Some(spec) = parse_line_spec(&s) {
            line_color = spec.color;
            line_style = spec.style;
            rem = &rem[1..];
        }
    }
    let (mut opts, title) = parse_trailing_plot_args("errorbar", rem);
    if opts.color.is_none() {
        opts.color = line_color;
    }
    if let Some(ls) = line_style {
        // LineSpec wins over the PlotOpts default Solid when no "style" key
        // was set; named "style", value still overrides via parse_plot_opts.
        if opts.style == LineStyle::Solid {
            opts.style = ls;
        }
    }
    let label = opts.label.as_deref().unwrap_or("").to_string();
    let style = opts.style.clone();

    let (x, y, neg, pos) = match n_data {
        2 => {
            let y = errorbar_real_vec("y", &args[0])?;
            let e = errorbar_real_vec("e", &args[1])?;
            if y.len() != e.len() {
                return Err(ScriptError::type_err(format!(
                    "errorbar: y length ({}) must match e length ({})",
                    y.len(),
                    e.len()
                )));
            }
            let x: Vec<f64> = (0..y.len()).map(|i| i as f64).collect();
            let e = e.iter().map(|v| v.abs()).collect::<Vec<_>>();
            (x, y, e.clone(), e)
        }
        3 => {
            let x = errorbar_real_vec("x", &args[0])?;
            let y = errorbar_real_vec("y", &args[1])?;
            let e = errorbar_real_vec("e", &args[2])?;
            if x.len() != y.len() || y.len() != e.len() {
                return Err(ScriptError::type_err(format!(
                    "errorbar: x, y, and e lengths must match (got {}, {}, {})",
                    x.len(),
                    y.len(),
                    e.len()
                )));
            }
            let e = e.iter().map(|v| v.abs()).collect::<Vec<_>>();
            (x, y, e.clone(), e)
        }
        4 => {
            let x = errorbar_real_vec("x", &args[0])?;
            let y = errorbar_real_vec("y", &args[1])?;
            let neg = errorbar_real_vec("neg", &args[2])?;
            let pos = errorbar_real_vec("pos", &args[3])?;
            if x.len() != y.len() || y.len() != neg.len() || y.len() != pos.len() {
                return Err(ScriptError::type_err(format!(
                    "errorbar: x, y, neg, and pos lengths must match (got {}, {}, {}, {})",
                    x.len(),
                    y.len(),
                    neg.len(),
                    pos.len()
                )));
            }
            let neg = neg.iter().map(|v| v.abs()).collect();
            let pos = pos.iter().map(|v| v.abs()).collect();
            (x, y, neg, pos)
        }
        _ => unreachable!(),
    };

    if y.is_empty() {
        return Err(ScriptError::type_err("errorbar: empty data".to_string()));
    }

    push_xy_errorbar(x, y, neg, pos, &label, &title, opts.color, style);
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

fn builtin_plotdb(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("plotdb", &args, 1, 2)?;
    let title = if args.len() == 2 {
        arg_str(&args[1])?
    } else {
        "Frequency Response".to_string()
    };
    let (freqs, h) = extract_freq_response(&args[0])?;
    finish_plot(plot_db(&freqs, &h, &title))?;
    Ok(Value::None)
}

fn builtin_savefig(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("savefig", &args, 1)?;
    let path = arg_str(&args[0])?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy();
    finish_plot(render_figure_file(&path))?;
    // The figure reached a file — any pending "not rendered to the
    // terminal" note is moot.
    rustlab_plot::clear_terminal_skips();
    Ok(Value::None)
}

/// frame() — snapshot the current figure into the animation frame buffer
/// and clear trace data while preserving subplot layout, axes, titles,
/// limits, hold, and grid. Pair with saveanim() to flush.
fn builtin_frame(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("frame", &args, 0)?;
    rustlab_plot::push_frame();
    rustlab_plot::clear_figure_traces();
    Ok(Value::None)
}

/// saveanim(path) / saveanim(path, fps) — flush the animation frame buffer
/// to disk. The path extension picks the format: `.html` / `.htm` →
/// self-contained Plotly animation; `.gif` → animated GIF (per-frame
/// NeuQuant palette). Buffer is cleared on success. `fps` defaults to 10.
fn builtin_saveanim(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("saveanim", &args, 1, 2)?;
    let path = arg_str(&args[0])?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy().into_owned();
    let fps = if args.len() == 2 {
        match &args[1] {
            Value::Scalar(n) => *n,
            other => {
                return Err(ScriptError::type_err(format!(
                    "saveanim: fps must be a scalar, got {}",
                    other
                )));
            }
        }
    } else {
        10.0
    };
    let lower = path.to_lowercase();
    let format = if lower.ends_with(".html") || lower.ends_with(".htm") {
        rustlab_plot::NotebookAnimationFormat::Html
    } else if lower.ends_with(".gif") {
        rustlab_plot::NotebookAnimationFormat::Gif
    } else {
        return Err(ScriptError::runtime(
            "saveanim: supported output formats are .html / .htm (Plotly) and .gif".to_string(),
        ));
    };
    if rustlab_plot::frames_len() == 0 {
        return Err(ScriptError::runtime(
            "saveanim: no frames captured (call frame() at least once)".to_string(),
        ));
    }
    // Notebook mode: capture for the renderer instead of writing the user
    // path (which the notebook executor has CWD'd to the source dir, not
    // the gallery output dir). The renderer writes the per-format file and
    // emits the right embed for each output format.
    if rustlab_plot::plot_context() == rustlab_plot::PlotContext::Notebook {
        rustlab_plot::push_notebook_animation_snapshot(fps, format);
        return Ok(Value::None);
    }
    match format {
        rustlab_plot::NotebookAnimationFormat::Html => {
            finish_plot(rustlab_plot::render_animation_html(&path, fps))?;
        }
        rustlab_plot::NotebookAnimationFormat::Gif => {
            finish_plot(rustlab_plot::render_animation_gif(&path, fps))?;
        }
    }
    // Frames reached a file — pending terminal-skip notes (e.g. quiver
    // frames captured for this animation) are moot.
    rustlab_plot::clear_terminal_skips();
    Ok(Value::None)
}

// ─── Figure state builtins ─────────────────────────────────────────────────

/// figure()           — create a new figure, return its numeric handle.
/// figure(N)          — switch to figure N (create if it doesn't exist).
/// figure("file.html") — create a new figure in HTML output mode.
fn builtin_figure(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("figure", &args, 0, 1)?;

    let id = if args.len() == 1 {
        // Numeric arg → switch to existing figure (or create it)
        if let Value::Scalar(n) = &args[0] {
            let id = *n as u32;
            rustlab_plot::figure_switch(id).map_err(|e| match e {
                rustlab_plot::PlotError::Interrupted => ScriptError::Interrupted,
                other => ScriptError::runtime(other.to_string()),
            })?;
            id
        } else {
            // String arg → new HTML figure
            let path = arg_str(&args[0])?;
            let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
            let path = path.to_string_lossy();
            let id = rustlab_plot::figure_new_html(&path);
            eprintln!("HTML figure active: {}", path);
            id
        }
    } else {
        // No args → new TUI/viewer figure
        rustlab_plot::figure_new()
    };

    // Statement position (nargout == 0): stay silent. Echoing the handle
    // put a meaningless bare integer above every plot in notebook output,
    // and the value churns with global figure count across a directory
    // render. `h = figure()` still returns the handle.
    if nargout == 0 {
        Ok(Value::None)
    } else {
        Ok(Value::Scalar(id as f64))
    }
}

/// hold("on"|1) / hold("off"|0) — set hold on/off.
fn builtin_hold(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("hold", &args, 1)?;
    let on = match &args[0] {
        Value::Scalar(n) => *n != 0.0,
        _ => {
            let s = arg_str(&args[0])?;
            s.to_lowercase() == "on" || s == "1"
        }
    };
    FIGURE.with(|fig| fig.borrow_mut().hold = on);
    sync_figure_outputs();
    Ok(Value::None)
}

/// hline(y) / hline(y, "color") / hline(y, "color", "label")
/// Draw a horizontal reference line at y value(s).
fn builtin_hline(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(
            "hline: expected hline(y), hline(y, color), or hline(y, color, label)".to_string(),
        ));
    }
    let y_vals: Vec<f64> = match &args[0] {
        Value::Scalar(n) => vec![*n],
        Value::Vector(v) => v.iter().map(|c| c.re).collect(),
        other => {
            return Err(ScriptError::type_err(format!(
                "hline: expected scalar or vector, got {}",
                other
            )))
        }
    };
    let color = if args.len() >= 2 {
        let s = arg_str(&args[1])?;
        let c = SeriesColor::parse(&s);
        if c.is_none() {
            // This slot is always a color; a silent palette fallback hid
            // both typos ("gray" pre-support) and style-in-color-slot
            // mistakes ("dashed") — the drawn line just came out wrong.
            eprintln!(
                "hline: warning: unrecognized color '{s}' — using a palette color. \
                 Known: {}",
                SeriesColor::KNOWN_NAMES
            );
        }
        c
    } else {
        None
    };
    let label = if args.len() >= 3 {
        arg_str(&args[2])?
    } else {
        String::new()
    };
    // Use a wide x-range; the renderers clip to the subplot's xlim
    let x_span = FIGURE.with(|fig| {
        let fig = fig.borrow();
        let sp = fig.current();
        if sp.series.is_empty() {
            (-1e6_f64, 1e6_f64)
        } else {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for s in &sp.series {
                for &x in &s.x_data {
                    if x < lo {
                        lo = x;
                    }
                    if x > hi {
                        hi = x;
                    }
                }
            }
            let margin = (hi - lo).abs() * 0.1;
            (lo - margin, hi + margin)
        }
    });
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            fig.current_mut().clear_2d_overlays();
            fig.current_mut().title.clear();
        }
        for &y in &y_vals {
            let c = color.unwrap_or_else(|| fig.next_color());
            let lbl = if label.is_empty() {
                format!("y={}", y)
            } else {
                label.clone()
            };
            let sp = fig.current_mut();
            sp.series.push(rustlab_plot::Series {
                label: lbl,
                x_data: vec![x_span.0, x_span.1],
                y_data: vec![y, y],
                color: c,
                style: LineStyle::Dashed,
                kind: rustlab_plot::PlotKind::Line,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            });
        }
    });
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

/// grid("on"|1) / grid("off"|0) — enable/disable grid on current subplot.
fn builtin_grid(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("grid", &args, 1)?;
    let on = match &args[0] {
        Value::Scalar(n) => *n != 0.0,
        _ => {
            let s = arg_str(&args[0])?;
            s.to_lowercase() == "on" || s == "1"
        }
    };
    FIGURE.with(|fig| fig.borrow_mut().current_mut().grid = on);
    sync_figure_outputs();
    Ok(Value::None)
}

/// axis(...) — control current subplot's aspect ratio or limits.
///
/// Forms:
/// - `axis("equal")` — lock visual aspect to 1:1 (one data unit on x equals one
///   data unit on y). Honored across all four rendering backends.
/// - `axis("auto")`  — release the lock (default).
/// - `axis([xmin, xmax, ymin, ymax])` — set both axis limits at once.
fn builtin_axis(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("axis", &args, 1)?;
    match &args[0] {
        Value::Vector(v) => {
            if v.len() != 4 {
                return Err(ScriptError::type_err(format!(
                    "axis: numeric form expects [xmin, xmax, ymin, ymax] (4 elements), got {}",
                    v.len()
                )));
            }
            let mut nums = [0.0f64; 4];
            for (i, c) in v.iter().enumerate() {
                if c.im.abs() > 1e-12 {
                    return Err(ScriptError::type_err(
                        "axis: limit values must be real".to_string(),
                    ));
                }
                nums[i] = c.re;
            }
            let [xmin, xmax, ymin, ymax] = nums;
            if !(xmin < xmax) {
                return Err(ScriptError::runtime(format!(
                    "axis: xmin ({xmin}) must be less than xmax ({xmax})"
                )));
            }
            if !(ymin < ymax) {
                return Err(ScriptError::runtime(format!(
                    "axis: ymin ({ymin}) must be less than ymax ({ymax})"
                )));
            }
            FIGURE.with(|fig| {
                let mut f = fig.borrow_mut();
                let sp = f.current_mut();
                sp.xlim = (Some(xmin), Some(xmax));
                sp.ylim = (Some(ymin), Some(ymax));
            });
        }
        _ => {
            let s = arg_str(&args[0])?;
            match s.to_lowercase().as_str() {
                "equal" => {
                    FIGURE.with(|fig| fig.borrow_mut().current_mut().axis_equal = true);
                }
                "auto" => {
                    FIGURE.with(|fig| fig.borrow_mut().current_mut().axis_equal = false);
                }
                // Y-axis orientation for heatmap-bearing panels:
                //   "xy" — physics / meshgrid convention (row 0 at bottom).
                //   "ij" — image / matrix-pixel convention (row 0 at top).
                // Applies to the current panel only; for a process-wide
                // default see `set_default_axis("xy" | "ij")`.
                "xy" => {
                    FIGURE.with(|fig| {
                        fig.borrow_mut().current_mut().y_axis_direction =
                            rustlab_plot::AxisYDirection::Xy;
                    });
                }
                "ij" => {
                    FIGURE.with(|fig| {
                        fig.borrow_mut().current_mut().y_axis_direction =
                            rustlab_plot::AxisYDirection::Ij;
                    });
                }
                other => {
                    return Err(ScriptError::type_err(format!(
                        "axis: expected \"equal\", \"auto\", \"xy\", \"ij\", or [xmin, xmax, ymin, ymax]; got \"{other}\""
                    )));
                }
            }
        }
    }
    sync_figure_outputs();
    Ok(Value::None)
}

/// set_default_axis("xy" | "ij") — change the per-process default y-axis
/// orientation for newly-created subplot panels.
///
/// `"xy"` switches the default to physics convention: row 0 of a
/// heatmap matrix sits at the bottom of the chart and y-axis labels
/// read 0 at the bottom, `nrows` at the top. `"ij"` restores the
/// matrix-pixel default (row 0 at top, labels reversed) and matches
/// MATLAB/Octave `imagesc`.
///
/// Affects *every panel created after the call* on this thread.
/// Existing panels keep whatever orientation they were created with.
/// For one-off overrides, use `axis("xy")` / `axis("ij")` on the
/// current panel instead.
fn builtin_set_default_axis(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("set_default_axis", &args, 1)?;
    let s = arg_str(&args[0])?;
    let dir = match s.to_lowercase().as_str() {
        "xy" => rustlab_plot::AxisYDirection::Xy,
        "ij" => rustlab_plot::AxisYDirection::Ij,
        other => {
            return Err(ScriptError::type_err(format!(
                "set_default_axis: expected \"xy\" or \"ij\"; got \"{other}\""
            )));
        }
    };
    rustlab_plot::set_default_axis_y_direction(dir);
    // Also retro-apply to the panels in the current figure so a
    // preamble-style call ("set_default_axis at the top of a notebook")
    // is effective without requiring the user to call subplot() or
    // figure() first. The default-panel canvas already exists from
    // `FigureState::new()` at notebook-start time, so without this
    // update the very first imagesc would render in the previous
    // orientation regardless of the set_default_axis call.
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        for sp in &mut f.subplots {
            sp.y_axis_direction = dir;
        }
    });
    Ok(Value::None)
}

/// xlabel("text") — set x-axis label on current subplot.
fn builtin_xlabel(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("xlabel", &args, 1)?;
    let label = arg_str(&args[0])?;
    FIGURE.with(|fig| fig.borrow_mut().current_mut().xlabel = label);
    sync_figure_outputs();
    Ok(Value::None)
}

/// ylabel("text") — set y-axis label on current subplot.
fn builtin_ylabel(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ylabel", &args, 1)?;
    let label = arg_str(&args[0])?;
    FIGURE.with(|fig| fig.borrow_mut().current_mut().ylabel = label);
    sync_figure_outputs();
    Ok(Value::None)
}

// ── Log-axis and polar plots (em_requests §2.7 — pretransform shims) ──

/// Extract a vector-shaped argument. Accepts a `Vector` (borrowed) or a
/// single-row / single-column `Matrix` (flattened) — expressions like
/// `ones(1, n)` or `transpose(v)` produce 1×N / N×1 matrices that are
/// vectors for plotting purposes.
fn vector_arg<'a>(
    args: &'a [Value],
    idx: usize,
    name: &str,
    role: &str,
) -> Result<std::borrow::Cow<'a, CVector>, ScriptError> {
    match args.get(idx) {
        Some(Value::Vector(v)) => Ok(std::borrow::Cow::Borrowed(v)),
        Some(Value::Matrix(m)) if m.nrows() == 1 || m.ncols() == 1 => Ok(std::borrow::Cow::Owned(
            m.iter().copied().collect::<Vec<_>>().into(),
        )),
        Some(other) => Err(ScriptError::type_err(format!(
            "{name}: {role} must be a vector or 1\u{d7}N/N\u{d7}1 matrix, got {}",
            other.type_name()
        ))),
        None => Err(ScriptError::type_err(format!(
            "{name}: missing {role} argument"
        ))),
    }
}

fn assert_strictly_positive(name: &str, role: &str, v: &CVector) -> Result<(), ScriptError> {
    for c in v.iter() {
        if c.re <= 0.0 || !c.re.is_finite() {
            return Err(ScriptError::type_err(format!(
                "{name}: {role} must be strictly positive (got {})",
                c.re
            )));
        }
    }
    Ok(())
}

/// `loglog(x, y [, opts])` — log-log plot. The data stays in real units;
/// the axes are logarithmic. `x` and `y` must be strictly positive.
/// Flag the current subplot's axis scale(s) as logarithmic after a log plot.
/// The data stays in real units; the backends do the log positioning and
/// decade-tick labelling (MATLAB behaviour).
fn set_axis_scales(x_log: bool, y_log: bool) {
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        let sp = fig.current_mut();
        if x_log {
            sp.x_scale = rustlab_plot::AxisScale::Log;
        }
        if y_log {
            sp.y_scale = rustlab_plot::AxisScale::Log;
        }
    });
}

fn builtin_loglog(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("loglog", &args, 2, 8)?;
    let x = vector_arg(&args, 0, "loglog", "x")?;
    let y = vector_arg(&args, 1, "loglog", "y")?;
    assert_strictly_positive("loglog", "x", &x)?;
    assert_strictly_positive("loglog", "y", &y)?;
    // Plot the REAL data; the axes are log-scaled below (MATLAB behaviour:
    // decade ticks labelled with the real values, no `log10(...)` descriptor).
    let mut new_args: Vec<Value> = vec![
        Value::Vector(x.into_owned().into()),
        Value::Vector(y.into_owned().into()),
    ];
    new_args.extend(args.into_iter().skip(2));
    let r = builtin_plot(new_args)?;
    set_axis_scales(true, true);
    sync_figure_outputs();
    Ok(r)
}

/// `semilogx(x, y [, opts])` — log-x, linear-y plot.
fn builtin_semilogx(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("semilogx", &args, 2, 8)?;
    let x = vector_arg(&args, 0, "semilogx", "x")?;
    let y = vector_arg(&args, 1, "semilogx", "y")?;
    assert_strictly_positive("semilogx", "x", &x)?;
    let mut new_args: Vec<Value> = vec![
        Value::Vector(x.into_owned().into()),
        Value::Vector(y.into_owned().into()),
    ];
    new_args.extend(args.into_iter().skip(2));
    let r = builtin_plot(new_args)?;
    set_axis_scales(true, false);
    sync_figure_outputs();
    Ok(r)
}

/// `semilogy(x, y [, opts])` — linear-x, log-y plot.
fn builtin_semilogy(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("semilogy", &args, 2, 8)?;
    let x = vector_arg(&args, 0, "semilogy", "x")?;
    let y = vector_arg(&args, 1, "semilogy", "y")?;
    assert_strictly_positive("semilogy", "y", &y)?;
    let mut new_args: Vec<Value> = vec![
        Value::Vector(x.into_owned().into()),
        Value::Vector(y.into_owned().into()),
    ];
    new_args.extend(args.into_iter().skip(2));
    let r = builtin_plot(new_args)?;
    set_axis_scales(false, true);
    sync_figure_outputs();
    Ok(r)
}

/// `polar(theta, r [, opts])` — polar plot via Cartesian pre-transform:
/// plots `(r·cos(θ), r·sin(θ))` and labels the axes accordingly.
/// `theta` is in radians.
fn builtin_polar(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("polar", &args, 2, 8)?;
    let theta = vector_arg(&args, 0, "polar", "theta")?;
    let r = vector_arg(&args, 1, "polar", "r")?;
    if theta.len() != r.len() {
        return Err(ScriptError::type_err(format!(
            "polar: theta and r must be the same length (got {} vs {})",
            theta.len(),
            r.len()
        )));
    }
    let xs: CVector = theta
        .iter()
        .zip(r.iter())
        .map(|(t, ri)| {
            if t.im.abs() > 1e-12 || ri.im.abs() > 1e-12 {
                Err(ScriptError::type_err(
                    "polar: theta and r must be real-valued".into(),
                ))
            } else {
                Ok(Complex::new(ri.re * t.re.cos(), 0.0))
            }
        })
        .collect::<Result<Vec<_>, _>>()?
        .into();
    let ys: CVector = theta
        .iter()
        .zip(r.iter())
        .map(|(t, ri)| Complex::new(ri.re * t.re.sin(), 0.0))
        .collect::<Vec<_>>()
        .into();

    let mut new_args: Vec<Value> = vec![Value::Vector(xs.into()), Value::Vector(ys.into())];
    new_args.extend(args.into_iter().skip(2));
    let res = builtin_plot(new_args)?;

    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        let cur = f.current_mut();
        if cur.xlabel.is_empty() {
            cur.xlabel = "r·cos(θ)".into();
        }
        if cur.ylabel.is_empty() {
            cur.ylabel = "r·sin(θ)".into();
        }
    });
    sync_figure_outputs();
    Ok(res)
}

/// title("text") — set title on current subplot.
fn builtin_title(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("title", &args, 1)?;
    let t = arg_str(&args[0])?;
    FIGURE.with(|fig| fig.borrow_mut().current_mut().title = t);
    sync_figure_outputs();
    Ok(Value::None)
}

/// xlim([lo, hi]) — set x-axis bounds on current subplot.
fn builtin_xlim(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("xlim", &args, 1)?;
    let v = match &args[0] {
        Value::Vector(v) if v.len() >= 2 => v.clone(),
        _ => {
            return Err(ScriptError::type_err(
                "xlim: expected [lo, hi] vector".to_string(),
            ))
        }
    };
    FIGURE.with(|fig| fig.borrow_mut().current_mut().xlim = (Some(v[0].re), Some(v[1].re)));
    sync_figure_outputs();
    Ok(Value::None)
}

/// ylim([lo, hi]) — set y-axis bounds on current subplot.
fn builtin_ylim(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ylim", &args, 1)?;
    let v = match &args[0] {
        Value::Vector(v) if v.len() >= 2 => v.clone(),
        _ => {
            return Err(ScriptError::type_err(
                "ylim: expected [lo, hi] vector".to_string(),
            ))
        }
    };
    FIGURE.with(|fig| fig.borrow_mut().current_mut().ylim = (Some(v[0].re), Some(v[1].re)));
    sync_figure_outputs();
    Ok(Value::None)
}

/// subplot(rows, cols, idx) — switch to subplot panel (1-based index).
fn builtin_subplot(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("subplot", &args, 3)?;
    let rows = arg_usize(&args[0])?;
    let cols = arg_usize(&args[1])?;
    let idx = arg_usize(&args[2])?;
    FIGURE.with(|fig| fig.borrow_mut().set_subplot(rows, cols, idx));
    sync_figure_outputs();
    Ok(Value::None)
}

/// legend("s1", "s2", ...) — retroactively label series in current subplot.
fn builtin_legend(args: Vec<Value>) -> Result<Value, ScriptError> {
    // legend() — enable legend using series labels already set via plot(..., "label", "name")
    // legend("l1", "l2", ...) — override series labels in order
    if !args.is_empty() {
        let labels: Vec<String> = args
            .iter()
            .map(|a| a.to_str().unwrap_or_default())
            .collect();
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            let sp = fig.current_mut();
            for (i, label) in labels.iter().enumerate() {
                if i < sp.series.len() {
                    sp.series[i].label = label.clone();
                }
            }
        });
    }
    sync_figure_outputs();
    Ok(Value::None)
}

/// imagesc(M) / imagesc(M, colormap) — display matrix as heatmap.
fn builtin_imagesc(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("imagesc", &args, 1, 2)?;
    warn_non_finite_plot_data("imagesc", &args);
    let colormap = if args.len() == 2 {
        arg_str(&args[1])?
    } else {
        "viridis".to_string()
    };
    let matrix = match &args[0] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            // Treat as column vector matrix
            let n = v.len();
            ndarray::Array2::from_shape_fn((n, 1), |(i, _)| v[i])
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "imagesc: expected matrix, got {}",
                other
            )))
        }
    };
    finish_plot(imagesc_terminal(&matrix, "", &colormap))?;
    sync_figure_outputs();
    Ok(Value::None)
}

fn builtin_heatmap(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("heatmap", &args, 1, 5)?;
    warn_non_finite_plot_data("heatmap", &args);

    let labeled = matches!(&args[0], Value::StringArray(_));
    let (xlabels, ylabels, matrix_idx) = if labeled {
        if args.len() < 3 {
            return Err(ScriptError::type_err(
                "heatmap: labeled form requires heatmap(xlabels, ylabels, M[, title[, colormap]])"
                    .to_string(),
            ));
        }
        let xl = match &args[0] {
            Value::StringArray(v) => v.clone(),
            _ => unreachable!(),
        };
        let yl = match &args[1] {
            Value::StringArray(v) => v.clone(),
            other => {
                return Err(ScriptError::type_err(format!(
                    "heatmap: ylabels must be a string array, got {}",
                    other
                )))
            }
        };
        (Some(xl), Some(yl), 2usize)
    } else {
        if args.len() > 2 {
            return Err(ScriptError::type_err(
                "heatmap: unlabeled form is heatmap(M) or heatmap(M, title); \
                 use heatmap(xlabels, ylabels, M, ...) for categorical labels"
                    .to_string(),
            ));
        }
        (None, None, 0usize)
    };

    let matrix: CMatrix = match &args[matrix_idx] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            let n = v.len();
            Array2::from_shape_fn((n, 1), |(i, _)| v[i])
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "heatmap: expected matrix, got {}",
                other
            )))
        }
    };
    let (nrows, ncols) = (matrix.nrows(), matrix.ncols());
    if nrows == 0 || ncols == 0 {
        return Err(ScriptError::type_err(
            "heatmap: matrix must be non-empty".to_string(),
        ));
    }

    if let Some(ref xl) = xlabels {
        if xl.len() != ncols {
            return Err(ScriptError::type_err(format!(
                "heatmap: xlabels length ({}) must match column count ({})",
                xl.len(),
                ncols
            )));
        }
    }
    if let Some(ref yl) = ylabels {
        if yl.len() != nrows {
            return Err(ScriptError::type_err(format!(
                "heatmap: ylabels length ({}) must match row count ({})",
                yl.len(),
                nrows
            )));
        }
    }

    let title = if args.len() > matrix_idx + 1 {
        args[matrix_idx + 1]
            .to_str()
            .map_err(ScriptError::type_err)?
    } else {
        String::new()
    };
    let colormap = if args.len() > matrix_idx + 2 {
        args[matrix_idx + 2]
            .to_str()
            .map_err(ScriptError::type_err)?
    } else {
        "viridis".to_string()
    };

    // Convert complex -> real via `.re` (matches `plot_update_heatmap`);
    // signed values must survive into the colormap normalization.
    let vals: Vec<f64> = matrix.iter().map(|c| c.re).collect();
    let min_v = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let max_v = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let range = (max_v - min_v).max(1e-12);
    let z: Vec<Vec<f64>> = (0..nrows)
        .map(|r| (0..ncols).map(|c| vals[r * ncols + c]).collect())
        .collect();

    let title_for_state = title.clone();
    let colormap_for_state = colormap.clone();
    let xlabels_for_state = xlabels.clone();
    let ylabels_for_state = ylabels.clone();
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            let sp = fig.current_mut();
            sp.clear_2d_overlays();
            sp.title.clear();
        }
        let sp = fig.current_mut();
        if !title_for_state.is_empty() && sp.title.is_empty() {
            sp.title = title_for_state;
        }
        sp.heatmap = Some(HeatmapData {
            z,
            colorscale: colormap_for_state,
            kind: HeatmapKind::Heatmap,
            x_labels: xlabels_for_state,
            y_labels: ylabels_for_state,
            ..Default::default()
        });
    });

    finish_plot(render_heatmap_tui(
        &vals, nrows, ncols, min_v, range, &title, &colormap,
    ))?;
    sync_figure_outputs();
    Ok(Value::None)
}

fn builtin_image(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("image", &args, 1, 3)?;

    fn to_matrix(v: &Value, name: &str) -> Result<CMatrix, ScriptError> {
        match v {
            Value::Matrix(m) => Ok((**m).clone()),
            Value::Vector(vec) => {
                let n = vec.len();
                Ok(Array2::from_shape_fn((n, 1), |(i, _)| vec[i]))
            }
            other => Err(ScriptError::type_err(format!(
                "image: {} must be a matrix, got {}",
                name, other
            ))),
        }
    }

    fn check_real(name: &str, m: &CMatrix) -> Result<(), ScriptError> {
        for v in m.iter() {
            if v.im.abs() > 1e-9 {
                return Err(ScriptError::type_err(format!(
                    "image: {} channel must be a real matrix (got non-zero imag part)",
                    name
                )));
            }
        }
        Ok(())
    }

    enum Mode {
        Grayscale,
        Colormap(String),
        Rgb,
    }
    let mode = match args.len() {
        1 => Mode::Grayscale,
        2 => match &args[1] {
            Value::Str(s) => Mode::Colormap(s.clone()),
            other => {
                return Err(ScriptError::type_err(format!(
                    "image: 2nd arg must be a colormap name, got {}",
                    other
                )))
            }
        },
        3 => Mode::Rgb,
        _ => unreachable!(),
    };

    let m0 = to_matrix(&args[0], "matrix")?;
    let (nrows, ncols) = (m0.nrows(), m0.ncols());
    if nrows == 0 || ncols == 0 {
        return Err(ScriptError::type_err(
            "image: matrix must be non-empty".to_string(),
        ));
    }

    let mut rgba = Vec::with_capacity(nrows * ncols * 4);
    match &mode {
        Mode::Grayscale => {
            for r in 0..nrows {
                for c in 0..ncols {
                    let v = m0[[r, c]].re.clamp(0.0, 255.0) as u8;
                    rgba.extend_from_slice(&[v, v, v, 255]);
                }
            }
        }
        Mode::Colormap(name) => {
            for r in 0..nrows {
                for c in 0..ncols {
                    let v = m0[[r, c]].re.clamp(0.0, 255.0);
                    let t = v / 255.0;
                    let (rr, gg, bb) = colormap_rgb(t, name);
                    rgba.extend_from_slice(&[rr, gg, bb, 255]);
                }
            }
        }
        Mode::Rgb => {
            let mg = to_matrix(&args[1], "G channel")?;
            let mb = to_matrix(&args[2], "B channel")?;
            if mg.nrows() != nrows
                || mg.ncols() != ncols
                || mb.nrows() != nrows
                || mb.ncols() != ncols
            {
                return Err(ScriptError::type_err(
                    "image: R, G, B matrices must share the same shape".to_string(),
                ));
            }
            check_real("R", &m0)?;
            check_real("G", &mg)?;
            check_real("B", &mb)?;
            for r in 0..nrows {
                for c in 0..ncols {
                    let rr = m0[[r, c]].re.clamp(0.0, 255.0) as u8;
                    let gg = mg[[r, c]].re.clamp(0.0, 255.0) as u8;
                    let bb = mb[[r, c]].re.clamp(0.0, 255.0) as u8;
                    rgba.extend_from_slice(&[rr, gg, bb, 255]);
                }
            }
        }
    }

    let rgba_for_state = rgba.clone();
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            let sp = fig.current_mut();
            sp.clear_2d_overlays();
            sp.title.clear();
        }
        let sp = fig.current_mut();
        sp.heatmap = Some(HeatmapData {
            kind: HeatmapKind::ImageRgba,
            rgba: Some(rgba_for_state),
            rgba_width: ncols as u32,
            rgba_height: nrows as u32,
            ..Default::default()
        });
    });

    finish_plot(render_image_tui(&rgba, ncols, nrows, ""))?;
    sync_figure_outputs();
    Ok(Value::None)
}

// ─── Contour plots ───────────────────────────────────────────────────────────

/// Convert a Value::Matrix scalar field to `Vec<Vec<f64>>` via `.re`.
/// Signed values must survive — contour levels and fills on negative data
/// are wrong if magnitudes are taken here.
fn z_matrix_to_rows(m: &CMatrix) -> Vec<Vec<f64>> {
    let (nrows, ncols) = (m.nrows(), m.ncols());
    (0..nrows)
        .map(|r| (0..ncols).map(|c| m[[r, c]].re).collect())
        .collect()
}

/// Parse the trailing `(modifier_or_color | "title")` arguments shared by
/// `contour` and `contourf`. Returns `(levels, title, color)` where exactly
/// one of `levels` or `nlevels` may be provided. `color` is only meaningful
/// for line contours; `contourf` ignores it.
fn parse_contour_modifiers(
    name: &str,
    rest: &[Value],
) -> Result<
    (
        Option<usize>,    // explicit nlevels (scalar)
        Option<Vec<f64>>, // explicit levels (vector)
        Option<String>,   // title
        Option<rustlab_plot::SeriesColor>,
    ),
    ScriptError,
> {
    let mut nlevels = None;
    let mut levels = None;
    let mut title = None;
    let mut color = None;

    for v in rest {
        match v {
            Value::Scalar(n) => {
                if nlevels.is_some() || levels.is_some() {
                    return Err(ScriptError::type_err(format!(
                        "{name}: nlevels / levels specified more than once"
                    )));
                }
                let n_int = n.round() as i64;
                if n_int < 1 {
                    return Err(ScriptError::type_err(format!(
                        "{name}: nlevels must be >= 1, got {n}"
                    )));
                }
                nlevels = Some(n_int as usize);
            }
            Value::Vector(vec) => {
                if nlevels.is_some() || levels.is_some() {
                    return Err(ScriptError::type_err(format!(
                        "{name}: nlevels / levels specified more than once"
                    )));
                }
                let mut lv: Vec<f64> = vec.iter().map(|c| c.re).collect();
                lv.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                levels = Some(lv);
            }
            Value::Str(s) => {
                if let Some(c) = rustlab_plot::SeriesColor::parse(s) {
                    if color.is_some() {
                        return Err(ScriptError::type_err(format!(
                            "{name}: colour specified more than once"
                        )));
                    }
                    color = Some(c);
                } else {
                    if title.is_some() {
                        return Err(ScriptError::type_err(format!(
                            "{name}: title specified more than once"
                        )));
                    }
                    title = Some(s.clone());
                }
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "{name}: unexpected modifier of type {}",
                    other.type_name()
                )));
            }
        }
    }
    Ok((nlevels, levels, title, color))
}

/// Extract the `(X, Y, Z)` triple from the first 1 or 3 arguments. The
/// remaining arguments (if any) are returned as a modifier slice.
fn parse_xyz<'a>(
    name: &str,
    args: &'a [Value],
) -> Result<(Vec<f64>, Vec<f64>, CMatrix, &'a [Value]), ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::type_err(format!(
            "{name}: expected at least one argument (Z)"
        )));
    }
    // First, see whether args[0..3] is an (X, Y, Z) triple. We require
    // args[0] and args[1] to NOT be matrices that represent Z (they should
    // be vectors or meshgrid matrices) and args[2] to be a Matrix.
    if args.len() >= 3 {
        if let Value::Matrix(m) = &args[2] {
            let z = (**m).clone();
            let x = axis_from_value(&args[0], name, "X", z.ncols(), false)?;
            let y = axis_from_value(&args[1], name, "Y", z.nrows(), true)?;
            return Ok((x, y, z, &args[3..]));
        }
    }
    // Fall back to the 1-arg form: args[0] is Z, X and Y default to indices.
    match &args[0] {
        Value::Matrix(m) => {
            let z = (**m).clone();
            let (nrows, ncols) = (z.nrows(), z.ncols());
            let x: Vec<f64> = (0..ncols).map(|i| (i + 1) as f64).collect();
            let y: Vec<f64> = (0..nrows).map(|i| (i + 1) as f64).collect();
            Ok((x, y, z, &args[1..]))
        }
        other => Err(ScriptError::type_err(format!(
            "{}: expected a matrix Z, got {}",
            name,
            other.type_name()
        ))),
    }
}

fn push_contour_state(
    name: &str,
    x: Vec<f64>,
    y: Vec<f64>,
    z_rows: Vec<Vec<f64>>,
    nlevels: Option<usize>,
    levels: Option<Vec<f64>>,
    title: Option<String>,
    filled: bool,
    line_color: Option<rustlab_plot::SeriesColor>,
    colorscale: String,
) -> Result<(), ScriptError> {
    if z_rows.is_empty() || z_rows[0].is_empty() {
        return Err(ScriptError::type_err(format!("{name}: Z is empty")));
    }
    if z_rows.len() < 2 || z_rows[0].len() < 2 {
        return Err(ScriptError::type_err(format!(
            "{name}: Z must be at least 2x2"
        )));
    }
    let resolved_levels = if let Some(lv) = levels {
        if lv.is_empty() {
            return Err(ScriptError::type_err(format!(
                "{name}: explicit levels vector must be non-empty"
            )));
        }
        lv
    } else {
        let n = nlevels.unwrap_or(10);
        rustlab_plot::contour::auto_levels(&z_rows, n)
    };

    rustlab_plot::FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            // Replace mode: clear any prior contours on this subplot. Leave
            // the heatmap and series alone (same convention as imagesc).
            fig.current_mut().contours.clear();
        }
        if let Some(t) = &title {
            fig.current_mut().title = t.clone();
        }
        fig.current_mut().contours.push(rustlab_plot::ContourData {
            z: z_rows,
            x,
            y,
            levels: resolved_levels,
            filled,
            line_color,
            colorscale,
        });
    });

    if rustlab_plot::plot_context() == rustlab_plot::PlotContext::Terminal {
        rustlab_plot::note_terminal_skip("contour");
    }
    sync_figure_outputs();
    Ok(())
}

/// `contour(Z [, ...])` or `contour(X, Y, Z [, ...])` — line contour plot.
fn builtin_contour(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("contour", &args, 1, 5)?;
    let (x, y, z_mat, rest) = parse_xyz("contour", &args)?;
    let (nlevels, levels, title, color) = parse_contour_modifiers("contour", rest)?;
    let z_rows = z_matrix_to_rows(&z_mat);
    push_contour_state(
        "contour",
        x,
        y,
        z_rows,
        nlevels,
        levels,
        title,
        false,
        color,
        "viridis".to_string(),
    )?;
    Ok(Value::None)
}

/// `contourf(Z [, ...])` or `contourf(X, Y, Z [, ...])` — filled contour plot.
fn builtin_contourf(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("contourf", &args, 1, 5)?;
    let (x, y, z_mat, rest) = parse_xyz("contourf", &args)?;
    let (nlevels, levels, title, _color) = parse_contour_modifiers("contourf", rest)?;
    let z_rows = z_matrix_to_rows(&z_mat);
    // For contourf the optional string is reused as a colormap name when
    // not consumed as title or colour.
    let mut colorscale = "viridis".to_string();
    // If the user supplied a string that didn't match a colour or title,
    // parse_contour_modifiers will have classified it as a title. We accept
    // that — to override the colormap users can pass the next layer (e.g.
    // explicit imagesc styling).
    // (Discoverable pattern: contourf(X, Y, Z, 12) for 12 bands.)
    let _ = &mut colorscale;
    push_contour_state(
        "contourf", x, y, z_rows, nlevels, levels, title, true, None, colorscale,
    )?;
    Ok(Value::None)
}

// ─── Quiver and streamline plots ─────────────────────────────────────────────

/// Convert a `CMatrix` to `Vec<Vec<f64>>` by taking the real part of each
/// complex entry. Used for vector-field components where imaginary content is
/// not meaningful (same convention as `axis_from_value`).
fn vector_field_matrix_to_rows(m: &CMatrix) -> Vec<Vec<f64>> {
    let (nrows, ncols) = (m.nrows(), m.ncols());
    (0..nrows)
        .map(|r| (0..ncols).map(|c| m[[r, c]].re).collect())
        .collect()
}

/// Extract `(X, Y, U, V)` from the first 2 or 4 arguments. For the 2-arg
/// shortcut `quiver(U, V)` we synthesise X and Y from grid indices.
fn parse_xyuv<'a>(
    name: &str,
    args: &'a [Value],
) -> Result<
    (
        Vec<f64>,
        Vec<f64>,
        Vec<Vec<f64>>,
        Vec<Vec<f64>>,
        &'a [Value],
    ),
    ScriptError,
> {
    if args.len() >= 4 {
        if let (Some((nrows, ncols, u)), Some((vr, vc, v))) =
            (field_rows(&args[2]), field_rows(&args[3]))
        {
            if (nrows, ncols) != (vr, vc) {
                return Err(ScriptError::type_err(format!(
                    "{name}: U and V must have the same shape"
                )));
            }
            let x = axis_for_field(&args[0], name, "X", ncols, false)?;
            let y = axis_for_field(&args[1], name, "Y", nrows, true)?;
            return Ok((x, y, u, v, &args[4..]));
        }
    }
    if args.len() >= 2 {
        if let (Some((nrows, ncols, u)), Some((vr, vc, v))) =
            (field_rows(&args[0]), field_rows(&args[1]))
        {
            if (nrows, ncols) != (vr, vc) {
                return Err(ScriptError::type_err(format!(
                    "{name}: U and V must have the same shape"
                )));
            }
            let (x, y) = rustlab_plot::quiver::default_xy(nrows, ncols);
            return Ok((x, y, u, v, &args[2..]));
        }
    }
    Err(ScriptError::type_err(format!(
        "{name}: expected (X, Y, U, V) or (U, V) with matrix or vector arguments"
    )))
}

/// View a vector-field component as `(nrows, ncols, rows)`. A `Matrix` maps
/// directly; a `Vector` is a single-row 1×N field — row slices (`A(1,:)`)
/// and elementwise results (`cos(theta)`) come out of the evaluator as
/// vectors, so requiring `Matrix` here would reject every 1×N field.
fn field_rows(val: &Value) -> Option<(usize, usize, Vec<Vec<f64>>)> {
    match val {
        Value::Matrix(m) => Some((m.nrows(), m.ncols(), vector_field_matrix_to_rows(m))),
        Value::Vector(v) => Some((1, v.len(), vec![v.iter().map(|c| c.re).collect()])),
        _ => None,
    }
}

/// Axis values for one grid dimension of a quiver/streamplot field.
/// Delegates to [`axis_from_value`], except that when the field is a single
/// row (or column) the cross axis may also be a scalar or a constant vector:
/// MATLAB-style `quiver(x, ones(size(x)), u, v)` places one row of arrows at
/// that constant coordinate. A non-constant vector is a genuine error —
/// scattered arrow positions don't fit the grid model.
fn axis_for_field(
    val: &Value,
    name: &str,
    arg_name: &str,
    expected: usize,
    is_y: bool,
) -> Result<Vec<f64>, ScriptError> {
    if expected == 1 {
        match val {
            Value::Scalar(s) => return Ok(vec![*s]),
            Value::Vector(v) if v.len() > 1 => {
                let first = v[0];
                if v.iter().all(|c| *c == first) {
                    return Ok(vec![first.re]);
                }
                return Err(ScriptError::type_err(format!(
                    "{name}: {arg_name} must be constant for a single-row/column field \
                     (scattered arrow positions are not supported; pass matrix U/V for a grid)"
                )));
            }
            _ => {}
        }
    }
    axis_from_value(val, name, arg_name, expected, is_y)
}

/// `quiver(X, Y, U, V [, scale | "title"])` or `quiver(U, V [, ...])`.
///
/// Draws an arrow glyph at each grid point. Arrows are auto-scaled so the
/// longest one equals the nearest-neighbour cell distance; an explicit
/// `scale` multiplier is applied on top. NaN entries in `U` or `V` skip
/// that cell. Honours `hold on` to overlay on an existing `imagesc` or
/// `contour`.
fn builtin_quiver(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("quiver", &args, 2, 6)?;
    let (x, y, u, v, rest) = parse_xyuv("quiver", &args)?;
    let mut scale = 1.0f64;
    let mut title: Option<String> = None;
    let mut color: Option<rustlab_plot::SeriesColor> = None;
    let mut normalized = false;
    for arg in rest {
        match arg {
            Value::Scalar(n) => {
                if !n.is_finite() || *n <= 0.0 {
                    return Err(ScriptError::type_err(
                        "quiver: scale must be a positive finite number".into(),
                    ));
                }
                scale = *n;
            }
            // The keyword is checked before the color/title fallback, so
            // a plot literally titled "normalized" must go through
            // title() instead — accepted, documented collision policy.
            Value::Str(s) if s == "normalized" => normalized = true,
            Value::Str(s) => {
                if let Some(c) = rustlab_plot::SeriesColor::parse(s) {
                    color = Some(c);
                } else {
                    title = Some(s.clone());
                }
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "quiver: unexpected argument of type {}",
                    other.type_name()
                )));
            }
        }
    }

    // "normalized": direction-only view — every finite nonzero (u, v)
    // becomes its unit vector before storage, so all arrows draw at one
    // cell × scale. Normalizing at push time keeps QuiverData and every
    // backend/viewer round-trip unchanged.
    let (u, v) = if normalized {
        let mut un = u;
        let mut vn = v;
        for (ru, rv) in un.iter_mut().zip(vn.iter_mut()) {
            for (a, b) in ru.iter_mut().zip(rv.iter_mut()) {
                let m = (*a * *a + *b * *b).sqrt();
                if m.is_finite() && m > 0.0 {
                    *a /= m;
                    *b /= m;
                }
            }
        }
        (un, vn)
    } else {
        (u, v)
    };

    rustlab_plot::FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            fig.current_mut().quivers.clear();
        }
        if let Some(t) = &title {
            fig.current_mut().title = t.clone();
        }
        fig.current_mut().quivers.push(rustlab_plot::QuiverData {
            x,
            y,
            u,
            v,
            scale,
            color,
            title: title.clone(),
        });
    });

    if rustlab_plot::plot_context() == rustlab_plot::PlotContext::Terminal {
        rustlab_plot::note_terminal_skip("quiver");
    }
    sync_figure_outputs();
    Ok(Value::None)
}

/// `streamplot(X, Y, U, V [, density | seeds | "title"])`.
///
/// Integrates streamlines from seed points via RK4 forward and backward
/// until they leave the domain or hit a NaN / near-zero sample. When no
/// explicit `seeds` matrix is supplied, places seeds on a grid sized by
/// `density` (default 1.0 → ≈ one seed per grid cell). Honours `hold on`
/// for overlay on `imagesc` / `contour`.
fn builtin_streamplot(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("streamplot", &args, 2, 7)?;
    let (x, y, u, v, rest) = parse_xyuv("streamplot", &args)?;
    let mut density = 1.0f64;
    let mut title: Option<String> = None;
    let mut color: Option<rustlab_plot::SeriesColor> = None;
    let mut seeds: Option<Vec<(f64, f64)>> = None;
    for arg in rest {
        match arg {
            Value::Scalar(n) => {
                if !n.is_finite() || *n <= 0.0 {
                    return Err(ScriptError::type_err(
                        "streamplot: density must be a positive finite number".into(),
                    ));
                }
                density = *n;
            }
            Value::Str(s) => {
                if let Some(c) = rustlab_plot::SeriesColor::parse(s) {
                    color = Some(c);
                } else {
                    title = Some(s.clone());
                }
            }
            Value::Matrix(m) => {
                if m.ncols() != 2 {
                    return Err(ScriptError::type_err(format!(
                        "streamplot: seeds matrix must be N×2 (got {}×{})",
                        m.nrows(),
                        m.ncols()
                    )));
                }
                let pts: Vec<(f64, f64)> = (0..m.nrows())
                    .map(|i| (m[[i, 0]].re, m[[i, 1]].re))
                    .collect();
                seeds = Some(pts);
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "streamplot: unexpected argument of type {}",
                    other.type_name()
                )));
            }
        }
    }

    rustlab_plot::FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        if !fig.hold {
            fig.current_mut().streamlines.clear();
        }
        if let Some(t) = &title {
            fig.current_mut().title = t.clone();
        }
        fig.current_mut()
            .streamlines
            .push(rustlab_plot::StreamlineData {
                x,
                y,
                u,
                v,
                density,
                seeds,
                color,
                title: title.clone(),
            });
    });

    if rustlab_plot::plot_context() == rustlab_plot::PlotContext::Terminal {
        rustlab_plot::note_terminal_skip("streamplot");
    }
    sync_figure_outputs();
    Ok(Value::None)
}

/// `surf(Z)` / `surf(X, Y, Z)` / `surf(X, Y, Z, "colormap")` — 3D surface plot.
///
/// Z is an nrows×ncols matrix. X and Y may be either:
///   - 1-D vectors: length must match ncols (X) and nrows (Y), OR
///   - 2-D matrices from `meshgrid(...)`: we take row 0 for X and column 0 for Y.
///
/// Under the viewer (`viewer on` or `--plot viewer`), renders an interactive
/// 3D surface with mouse drag to rotate, scroll to zoom, right-drag to pan.
/// Under HTML output, emits a Plotly 3D surface. Terminal/SVG/PNG fall back
/// to static renders.
fn builtin_surf(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("surf", &args, 1, 4)?;

    let (x, y, z_mat, colormap) = match args.len() {
        1 => {
            let z = match &args[0] {
                Value::Matrix(m) => m.clone(),
                other => {
                    return Err(ScriptError::type_err(format!(
                        "surf: expected matrix Z, got {}",
                        other.type_name()
                    )))
                }
            };
            let (nrows, ncols) = (z.nrows(), z.ncols());
            let x: Vec<f64> = (0..ncols).map(|i| (i + 1) as f64).collect();
            let y: Vec<f64> = (0..nrows).map(|i| (i + 1) as f64).collect();
            (x, y, z, "viridis".to_string())
        }
        n @ (3 | 4) => {
            let z = match &args[2] {
                Value::Matrix(m) => m.clone(),
                other => {
                    return Err(ScriptError::type_err(format!(
                        "surf: expected matrix Z as third argument, got {}",
                        other.type_name()
                    )))
                }
            };
            let x = axis_from_value(&args[0], "surf", "X", z.ncols(), false)?;
            let y = axis_from_value(&args[1], "surf", "Y", z.nrows(), true)?;
            let cmap = if n == 4 {
                arg_str(&args[3])?
            } else {
                "viridis".to_string()
            };
            (x, y, z, cmap)
        }
        _ => {
            return Err(ScriptError::runtime(format!(
                "surf: expected 1, 3, or 4 arguments, got {}",
                args.len()
            )));
        }
    };

    let nrows = z_mat.nrows();
    let ncols = z_mat.ncols();
    if nrows == 0 || ncols == 0 {
        return Err(ScriptError::type_err("surf: Z is empty".to_string()));
    }
    // Convert Z matrix (C64) to Vec<Vec<f64>> using the real part: a surface
    // height is a signed quantity, so magnitude would mirror negative regions
    // upward (e.g. the saddle x^2 - y^2 would render as |x^2 - y^2|). This
    // matches MATLAB/Octave `surf`, which plots the real component of complex
    // data. (imagesc colours by magnitude, which is correct for a heatmap but
    // wrong for a 3-D surface.)
    let z_rows: Vec<Vec<f64>> = (0..nrows)
        .map(|r| (0..ncols).map(|c| z_mat[[r, c]].re).collect())
        .collect();

    finish_plot(surf_terminal(z_rows, x, y, "", &colormap))?;
    sync_figure_outputs();
    Ok(Value::None)
}

/// Normalize a meshgrid-style axis argument to a 1-D Vec<f64> of `expected` length.
/// Accepts a 1-D vector, or a 2-D matrix from `meshgrid(...)`:
///   - `is_y = false` (X axis): take row 0 (length = ncols).
///   - `is_y = true`  (Y axis): take column 0 (length = nrows).
fn axis_from_value(
    val: &Value,
    fn_name: &str,
    arg_name: &str,
    expected: usize,
    is_y: bool,
) -> Result<Vec<f64>, ScriptError> {
    match val {
        Value::Vector(v) => {
            if v.len() != expected {
                return Err(ScriptError::type_err(format!(
                    "{}: {} length ({}) must match Z dimension ({})",
                    fn_name,
                    arg_name,
                    v.len(),
                    expected
                )));
            }
            Ok(v.iter().map(|c| c.re).collect())
        }
        Value::Matrix(m) => {
            let axis: Vec<f64> = if is_y {
                (0..m.nrows()).map(|i| m[[i, 0]].re).collect()
            } else {
                (0..m.ncols()).map(|j| m[[0, j]].re).collect()
            };
            if axis.len() != expected {
                return Err(ScriptError::type_err(format!(
                    "{}: {} dimension ({}) must match Z ({})",
                    fn_name,
                    arg_name,
                    axis.len(),
                    expected
                )));
            }
            Ok(axis)
        }
        other => Err(ScriptError::type_err(format!(
            "{}: {} must be a vector or matrix, got {}",
            fn_name,
            arg_name,
            other.type_name()
        ))),
    }
}

/// Extract (freqs: RVector, H: CVector) from a 2×n Matrix (as returned by freqz).
fn extract_freq_response(val: &Value) -> Result<(rustlab_core::RVector, CVector), ScriptError> {
    match val {
        Value::Matrix(m) => {
            if m.nrows() < 2 {
                return Err(ScriptError::type_err(
                    "plotdb: expected a 2×n matrix from freqz".to_string(),
                ));
            }
            let freqs = ndarray::Array1::from_iter(m.row(0).iter().map(|c| c.re));
            let h = ndarray::Array1::from_iter(m.row(1).iter().copied());
            Ok((freqs, h))
        }
        other => Err(ScriptError::type_err(format!(
            "plotdb: expected matrix from freqz, got {other}"
        ))),
    }
}

/// Extract the real part of any numeric Value as an RVector.
/// Coerce a Value to CMatrix: Matrix passes through, Scalar becomes 1×1, Vector becomes n×1.
pub(super) fn to_cmatrix_arg(
    val: &Value,
    fn_name: &str,
    arg_name: &str,
) -> Result<CMatrix, ScriptError> {
    match val {
        Value::Matrix(m) => Ok((**m).clone()),
        Value::Scalar(n) => Ok(Array2::from_elem((1, 1), Complex::new(*n, 0.0))),
        Value::Int { data, .. } => Ok(Array2::from_elem((1, 1), Complex::new(*data as f64, 0.0))),
        Value::IntArray {
            data, rows, cols, ..
        } => Ok(Value::int_array_to_cmatrix(data, *rows, *cols)),
        Value::Complex(c) => Ok(Array2::from_elem((1, 1), *c)),
        Value::Vector(v) => {
            let m = Array2::from_shape_fn((v.len(), 1), |(i, _)| v[i]);
            Ok(m)
        }
        other => Err(ScriptError::type_err(format!(
            "{}: {} must be a matrix or vector, got {}",
            fn_name,
            arg_name,
            other.type_name()
        ))),
    }
}

/// Like `to_cmatrix_arg`, but a `Value::Vector` is treated as a 1×n *row* matrix
/// rather than the default n×1 column. Use for arguments that semantically want
/// a row (e.g. the C matrix in a SISO state-space).
pub(super) fn to_cmatrix_arg_row(
    val: &Value,
    fn_name: &str,
    arg_name: &str,
) -> Result<CMatrix, ScriptError> {
    if let Value::Vector(v) = val {
        return Ok(Array2::from_shape_fn((1, v.len()), |(_, j)| v[j]));
    }
    to_cmatrix_arg(val, fn_name, arg_name)
}

fn to_real_vector(val: &Value) -> Result<rustlab_core::RVector, ScriptError> {
    match val {
        Value::Vector(v) => Ok(ndarray::Array1::from_iter(v.iter().map(|c| c.re))),
        Value::Scalar(n) => Ok(ndarray::Array1::from_vec(vec![*n])),
        Value::Int { data, .. } => Ok(ndarray::Array1::from_vec(vec![*data as f64])),
        Value::IntArray {
            data, rows, cols, ..
        } if *rows == 1 || *cols == 1 => {
            Ok(ndarray::Array1::from_iter(data.iter().map(|&v| v as f64)))
        }
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            Ok(ndarray::Array1::from_iter(m.iter().map(|c| c.re)))
        }
        other => Err(ScriptError::type_err(format!(
            "cannot plot value of type {other}"
        ))),
    }
}

// Nx1 column matrices and 1xN row matrices are 1D data in user-facing
// terms — both are what `zeros(N, 1)` / `zeros(1, N)` return. Rewrite
// such args to Vector so plot/stem/bar/scatter treat them uniformly
// with explicit Vectors. Multi-row × multi-col matrices stay as
// matrices (they remain grouped series).
fn flatten_column_matrix_args(args: &mut [Value]) {
    for a in args.iter_mut() {
        if let Value::Matrix(m) = a {
            if m.ncols() == 1 || m.nrows() == 1 {
                let v: Vec<Complex<f64>> = m.iter().copied().collect();
                *a = Value::Vector(ndarray::Array1::from_vec(v).into());
            }
        }
    }
}

// ─── Save / Load / whos builtins ──────────────────────────────────────────

// ── NPY helpers ────────────────────────────────────────────────────────────

/// Flatten a Value into (data, shape) for NPY serialisation.
fn value_to_c64_array(val: &Value) -> Result<(Vec<Complex<f64>>, Vec<usize>), String> {
    match val {
        Value::Scalar(n) => Ok((vec![Complex::new(*n, 0.0)], vec![1])),
        Value::Complex(c) => Ok((vec![*c], vec![1])),
        Value::Vector(v) => Ok((v.iter().copied().collect(), vec![v.len()])),
        Value::Matrix(m) => {
            // ndarray Array2 is row-major (C order) — iter() gives row-major order
            let data: Vec<Complex<f64>> = m.iter().copied().collect();
            Ok((data, vec![m.nrows(), m.ncols()]))
        }
        Value::Tensor3(t) => {
            let s = t.shape();
            let data: Vec<Complex<f64>> = t.iter().copied().collect();
            Ok((data, vec![s[0], s[1], s[2]]))
        }
        other => Err(format!("save: cannot serialise {} to NPY", other)),
    }
}

/// Build the raw bytes of an NPY v1.0 file.
fn build_npy_bytes(data: &[Complex<f64>], shape: &[usize]) -> Vec<u8> {
    // Exact: a tolerance here silently dropped small imaginary parts.
    let real_only = data.iter().all(|c| c.im == 0.0);
    let descr = if real_only { "<f8" } else { "<c16" };

    let shape_str = match shape {
        [n] => format!("({n},)"),
        [r, c] => format!("({r}, {c})"),
        other => {
            let parts: Vec<String> = other.iter().map(|d| d.to_string()).collect();
            format!("({})", parts.join(", "))
        }
    };
    let raw = format!("{{'descr': '{descr}', 'fortran_order': False, 'shape': {shape_str}, }}");

    // Total = 10 (prefix) + header_len; must be divisible by 64.
    let needed = 10 + raw.len() + 1; // +1 for the trailing '\n'
    let padded = ((needed + 63) / 64) * 64;
    let header = format!("{}{}\n", raw, " ".repeat(padded - needed));
    let hlen = header.len() as u16;

    let mut out = Vec::with_capacity(padded + data.len() * if real_only { 8 } else { 16 });
    out.extend_from_slice(b"\x93NUMPY");
    out.push(1);
    out.push(0);
    out.extend_from_slice(&hlen.to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    if real_only {
        for c in data {
            out.extend_from_slice(&c.re.to_le_bytes());
        }
    } else {
        for c in data {
            out.extend_from_slice(&c.re.to_le_bytes());
            out.extend_from_slice(&c.im.to_le_bytes());
        }
    }
    out
}

/// NPY dtype descriptor for an integer class (`int8` → `"|i1"`, else `"<iN"`
/// / `"<uN"`). Single-byte types use `|` (byte order is moot).
fn npy_int_descr(class: IntClass) -> String {
    let width = (class.bits() / 8) as usize;
    let kind = if class.is_signed() { 'i' } else { 'u' };
    let order = if width == 1 { '|' } else { '<' };
    format!("{order}{kind}{width}")
}

/// Serialize a tagged-width integer array to NPY bytes with its native dtype
/// (little-endian, C-order). Round-trips through [`parse_npy_bytes`].
fn build_npy_int_bytes(data: &[i128], shape: &[usize], class: IntClass) -> Vec<u8> {
    let descr = npy_int_descr(class);
    let width = (class.bits() / 8) as usize;
    let shape_str = match shape {
        [n] => format!("({n},)"),
        [r, c] => format!("({r}, {c})"),
        other => {
            let parts: Vec<String> = other.iter().map(|d| d.to_string()).collect();
            format!("({})", parts.join(", "))
        }
    };
    let raw = format!("{{'descr': '{descr}', 'fortran_order': False, 'shape': {shape_str}, }}");
    let needed = 10 + raw.len() + 1;
    let padded = ((needed + 63) / 64) * 64;
    let header = format!("{}{}\n", raw, " ".repeat(padded - needed));
    let hlen = header.len() as u16;

    let mut out = Vec::with_capacity(padded + data.len() * width);
    out.extend_from_slice(b"\x93NUMPY");
    out.push(1);
    out.push(0);
    out.extend_from_slice(&hlen.to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    for &v in data {
        // Low `width` little-endian bytes of the two's-complement value.
        let le = (v as i128 as u128).to_le_bytes();
        out.extend_from_slice(&le[..width]);
    }
    out
}

/// Parse the shape tuple from an NPY header string.
fn parse_npy_shape(header: &str) -> Result<Vec<usize>, String> {
    let key = header
        .find("'shape':")
        .or_else(|| header.find("\"shape\":"))
        .ok_or_else(|| "NPY header missing 'shape' field".to_string())?;
    let after = &header[key..];
    let open = after
        .find('(')
        .ok_or_else(|| "NPY header: bad shape (no '(')".to_string())?;
    let close = after
        .find(')')
        .ok_or_else(|| "NPY header: bad shape (no ')')".to_string())?;
    let inner = after[open + 1..close].trim();
    if inner.is_empty() {
        return Ok(vec![]); // 0-d array
    }
    inner
        .split(',')
        .filter_map(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.parse::<usize>())
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("NPY shape parse error: {e}"))
}

/// Reconstruct a Value from a flat array + shape.
fn array_to_value(
    values: Vec<Complex<f64>>,
    shape: &[usize],
    fortran: bool,
) -> Result<Value, String> {
    use ndarray::ShapeBuilder;
    match shape {
        [] | [1] => {
            let c = *values.first().ok_or("NPY: empty array")?;
            Ok(Value::from_c64(c))
        }
        // 1-D layout is identical in C and Fortran order.
        [_n] => Ok(Value::Vector(Array1::from_vec(values).into())),
        [nrows, ncols] => {
            // `fortran_order: True` means the flat buffer is column-major;
            // `.f()` interprets it as such (otherwise the matrix transposes).
            let mat = if fortran {
                Array2::from_shape_vec((*nrows, *ncols).f(), values).map_err(|e| e.to_string())?
            } else {
                Array2::from_shape_vec((*nrows, *ncols), values).map_err(|e| e.to_string())?
            };
            Ok(Value::Matrix(mat.into()))
        }
        [m, n, p] => {
            let t = if fortran {
                Array3::from_shape_vec((*m, *n, *p).f(), values).map_err(|e| e.to_string())?
            } else {
                Array3::from_shape_vec((*m, *n, *p), values).map_err(|e| e.to_string())?
            };
            Ok(Value::Tensor3(t.into()))
        }
        other => Err(format!("NPY: unsupported shape rank {}", other.len())),
    }
}

/// Parse an in-memory NPY byte buffer into a Value.
/// Extract the `'descr'` dtype string (e.g. `"<i4"`, `">u8"`, `"|i1"`) from an
/// NPY header dict.
fn npy_descr(header: &str) -> Option<&str> {
    let key = header.find("'descr'")?;
    let after = &header[key + "'descr'".len()..];
    let colon = after.find(':')?;
    let rest = &after[colon + 1..];
    let start = rest.find('\'')? + 1;
    let end = rest[start..].find('\'')? + start;
    Some(&rest[start..end])
}

/// Map an integer NPY dtype string to `(class, byte_width, big_endian)`.
/// `|` order (single-byte) is treated as little-endian (byte order is moot).
fn npy_int_dtype(descr: &str) -> Option<(IntClass, usize, bool)> {
    let bytes = descr.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    let big = bytes[0] == b'>';
    let signed = match bytes[1] {
        b'i' => true,
        b'u' => false,
        _ => return None,
    };
    let width: usize = descr[2..].parse().ok()?;
    let class = match (signed, width) {
        (true, 1) => IntClass::Int8,
        (true, 2) => IntClass::Int16,
        (true, 4) => IntClass::Int32,
        (true, 8) => IntClass::Int64,
        (false, 1) => IntClass::Uint8,
        (false, 2) => IntClass::Uint16,
        (false, 4) => IntClass::Uint32,
        (false, 8) => IntClass::Uint64,
        _ => return None,
    };
    Some((class, width, big))
}

/// Read one integer element of `width` bytes (≤ 8), sign-extending if signed.
fn read_npy_int(b: &[u8], width: usize, signed: bool, big: bool) -> i128 {
    let mut u: u64 = 0;
    if big {
        for &byte in b.iter().take(width) {
            u = (u << 8) | byte as u64;
        }
    } else {
        for (k, &byte) in b.iter().take(width).enumerate() {
            u |= (byte as u64) << (8 * k);
        }
    }
    if signed {
        let bits = width * 8;
        if bits < 64 && (u >> (bits - 1)) & 1 == 1 {
            (u | (!0u64 << bits)) as i64 as i128
        } else {
            u as i64 as i128
        }
    } else {
        u as i128
    }
}

/// Build an integer `Value` (Int / IntArray) from flat row-... data + shape.
fn int_array_from_npy(
    data: Vec<i128>,
    shape: &[usize],
    class: IntClass,
    fortran: bool,
) -> Result<Value, String> {
    use ndarray::ShapeBuilder;
    let sat = OverflowMode::Saturate;
    match shape {
        [] | [1] => Ok(Value::Int {
            data: *data.first().ok_or("NPY: empty array")?,
            class,
            overflow: sat,
        }),
        [n] => Ok(Value::int_array(data, 1, *n, class, sat)),
        [nrows, ncols] => {
            let arr = if fortran {
                Array2::from_shape_vec((*nrows, *ncols).f(), data).map_err(|e| e.to_string())?
            } else {
                Array2::from_shape_vec((*nrows, *ncols), data).map_err(|e| e.to_string())?
            };
            // Re-flatten in row-major to match IntArray's storage.
            let flat: Vec<i128> = arr.iter().copied().collect();
            Ok(Value::int_array(flat, *nrows, *ncols, class, sat))
        }
        other => Err(format!(
            "NPY: integer arrays support rank ≤ 2, got rank {}",
            other.len()
        )),
    }
}

fn parse_npy_bytes(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() < 10 || &bytes[0..6] != b"\x93NUMPY" {
        return Err("not a valid NPY file".to_string());
    }
    // Header length is u16 in v1.0, u32 in v2.0+ (major version byte at [6]).
    let (hlen, hstart) = if bytes[6] >= 2 {
        if bytes.len() < 12 {
            return Err("NPY file truncated in header".to_string());
        }
        (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        )
    } else {
        (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10)
    };
    let hend = hstart + hlen;
    if bytes.len() < hend {
        return Err("NPY file truncated in header".to_string());
    }
    let header = std::str::from_utf8(&bytes[hstart..hend]).map_err(|e| e.to_string())?;
    let is_c16 = header.contains("c16");
    let is_f8 = header.contains("f8");
    // Honor the byte-order and storage-order flags rather than assuming
    // little-endian C-order (numpy emits big-endian and Fortran-order freely).
    let big_endian = header.contains(">c16") || header.contains(">f8");
    let fortran =
        header.contains("'fortran_order': True") || header.contains("'fortran_order':True");
    let shape = parse_npy_shape(header)?;
    // Refuse the shape before the payload is turned into an array. Integer
    // dtypes are stored as i128, so the in-memory width is 16 even when the
    // file element is one byte.
    let stored = if is_c16 {
        Some(rustlab_core::ELEM_C64)
    } else if is_f8 {
        Some(rustlab_core::ELEM_F64)
    } else if npy_descr(header).and_then(npy_int_dtype).is_some() {
        Some(rustlab_core::ELEM_I128)
    } else {
        None
    };
    if let Some(elem) = stored {
        rustlab_core::checked_elems(&shape, elem)
            .map_err(|_| rustlab_core::variable_too_large("load", &shape))?;
    }
    let data = &bytes[hend..];

    let rd = |b: &[u8]| -> f64 {
        let a: [u8; 8] = b.try_into().unwrap();
        if big_endian {
            f64::from_be_bytes(a)
        } else {
            f64::from_le_bytes(a)
        }
    };

    if is_c16 {
        if data.len() % 16 != 0 {
            return Err("NPY complex128: data length is not a multiple of 16".to_string());
        }
        let values: Vec<Complex<f64>> = (0..data.len() / 16)
            .map(|i| {
                Complex::new(
                    rd(&data[i * 16..i * 16 + 8]),
                    rd(&data[i * 16 + 8..i * 16 + 16]),
                )
            })
            .collect();
        array_to_value(values, &shape, fortran)
    } else if is_f8 {
        if data.len() % 8 != 0 {
            return Err("NPY float64: data length is not a multiple of 8".to_string());
        }
        let values: Vec<Complex<f64>> = (0..data.len() / 8)
            .map(|i| Complex::new(rd(&data[i * 8..i * 8 + 8]), 0.0))
            .collect();
        array_to_value(values, &shape, fortran)
    } else if let Some((class, width, big)) = npy_descr(header).and_then(npy_int_dtype) {
        // Integer dtypes (<i1..<i8, <u1..<u8, big-endian, or |-order single
        // byte) → a tagged-width IntArray. Fixes the prior gap where numpy
        // integer arrays could not be loaded at all.
        if data.len() % width != 0 {
            return Err(format!(
                "NPY {}: data length is not a multiple of {}",
                class.name(),
                width
            ));
        }
        let signed = class.is_signed();
        let values: Vec<i128> = (0..data.len() / width)
            .map(|i| read_npy_int(&data[i * width..i * width + width], width, signed, big))
            .collect();
        int_array_from_npy(values, &shape, class, fortran)
    } else {
        Err(format!(
            "unsupported NPY dtype: {}",
            header.chars().take(100).collect::<String>()
        ))
    }
}

// ── CSV helpers ────────────────────────────────────────────────────────────

fn fmt_csv_cell(c: Complex<f64>) -> String {
    if c.im == 0.0 {
        format!("{}", c.re)
    } else if c.im >= 0.0 {
        format!("{}+{}i", c.re, c.im)
    } else {
        format!("{}{}i", c.re, c.im) // im already negative
    }
}

/// Parse a single CSV cell as a real or complex number.
fn parse_csv_cell(s: &str) -> Result<Complex<f64>, String> {
    let s = s.trim();
    // No imaginary suffix → plain real
    if !s.ends_with('i') && !s.ends_with('j') {
        return s
            .parse::<f64>()
            .map(|f| Complex::new(f, 0.0))
            .map_err(|_| format!("cannot parse '{}' as a number", s));
    }
    // Strip 'i'/'j' suffix and find the split between re and im parts.
    let body = &s[..s.len() - 1];
    let bytes = body.as_bytes();
    // Scan right-to-left for the +/- that splits real from imaginary — but
    // skip a sign that is part of an exponent (`e+`/`e-`), otherwise
    // "1.5e-3+2.5e-4i" splits inside the exponent and fails to parse.
    let split = (1..bytes.len())
        .rev()
        .find(|&i| (bytes[i] == b'+' || bytes[i] == b'-') && !matches!(bytes[i - 1], b'e' | b'E'));
    if let Some(i) = split {
        let re: f64 = body[..i]
            .parse()
            .map_err(|_| format!("invalid real part in '{}'", s))?;
        let im: f64 = match &body[i..] {
            "+" => 1.0,
            "-" => -1.0,
            t => t
                .parse()
                .map_err(|_| format!("invalid imaginary part in '{}'", s))?,
        };
        Ok(Complex::new(re, im))
    } else {
        // Pure imaginary: body is e.g. "2.5" or "-2.5"
        let im: f64 = match body {
            "" | "+" => 1.0,
            "-" => -1.0,
            t => t
                .parse()
                .map_err(|_| format!("cannot parse imaginary '{}' in '{}'", t, s))?,
        };
        Ok(Complex::new(0.0, im))
    }
}

fn write_csv(path: &str, val: &Value) -> Result<(), String> {
    use std::io::Write;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(file);
    match val {
        Value::Scalar(n) => writeln!(w, "{n}").map_err(|e| e.to_string())?,
        Value::Complex(c) => writeln!(w, "{}", fmt_csv_cell(*c)).map_err(|e| e.to_string())?,
        Value::Vector(v) => {
            for c in v.iter() {
                writeln!(w, "{}", fmt_csv_cell(*c)).map_err(|e| e.to_string())?;
            }
        }
        Value::Matrix(m) => {
            for r in 0..m.nrows() {
                for ci in 0..m.ncols() {
                    if ci > 0 {
                        write!(w, ",").map_err(|e| e.to_string())?;
                    }
                    write!(w, "{}", fmt_csv_cell(m[[r, ci]])).map_err(|e| e.to_string())?;
                }
                writeln!(w).map_err(|e| e.to_string())?;
            }
        }
        // Integers serialize as plain numbers (CSV is untyped — they load back
        // as doubles).
        Value::Int { data, .. } => writeln!(w, "{data}").map_err(|e| e.to_string())?,
        Value::IntArray {
            data, rows, cols, ..
        } => {
            if *rows == 1 || *cols == 1 {
                for v in data {
                    writeln!(w, "{v}").map_err(|e| e.to_string())?;
                }
            } else {
                for r in 0..*rows {
                    for c in 0..*cols {
                        if c > 0 {
                            write!(w, ",").map_err(|e| e.to_string())?;
                        }
                        write!(w, "{}", data[r * cols + c]).map_err(|e| e.to_string())?;
                    }
                    writeln!(w).map_err(|e| e.to_string())?;
                }
            }
        }
        other => return Err(format!("save: cannot serialise {} to CSV", other)),
    }
    Ok(())
}

fn load_csv(path: &str) -> Result<Value, String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Ok(Value::Vector(Array1::zeros(0).into()));
    }
    let mut rows: Vec<Vec<Complex<f64>>> = Vec::with_capacity(lines.len());
    for line in &lines {
        let cells: Result<Vec<_>, _> = line.split(',').map(parse_csv_cell).collect();
        rows.push(cells.map_err(|e| format!("CSV parse error: {e}"))?);
    }
    let ncols = rows[0].len();
    if rows.iter().any(|r| r.len() != ncols) {
        return Err("CSV load: rows have inconsistent column counts".to_string());
    }
    match (rows.len(), ncols) {
        (1, 1) => Ok(Value::from_c64(rows[0][0])),
        (_, 1) => {
            // Column vector
            Ok(Value::Vector(
                Array1::from_vec(rows.into_iter().map(|r| r[0]).collect()).into(),
            ))
        }
        (1, _) => {
            // Row vector
            Ok(Value::Vector(
                Array1::from_vec(rows.into_iter().next().unwrap()).into(),
            ))
        }
        (nrows, ncols) => {
            let flat: Vec<Complex<f64>> = rows.into_iter().flatten().collect();
            let mat = Array2::from_shape_vec((nrows, ncols), flat).map_err(|e| e.to_string())?;
            Ok(Value::Matrix(mat.into()))
        }
    }
}

// ── Touchstone (.sNp) save helper ──────────────────────────────────────────

/// True if `path` looks like a Touchstone file extension (case-insensitive
/// `.sNp` with N a positive integer).
fn is_touchstone_extension(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let Some(dot) = lower.rfind('.') else {
        return false;
    };
    let ext = &lower[dot + 1..];
    if !ext.starts_with('s') || !ext.ends_with('p') || ext.len() < 3 {
        return false;
    }
    ext[1..ext.len() - 1].parse::<usize>().is_ok()
}

/// Save an sparameters value as Touchstone v1.1.
fn save_touchstone_value(path: &str, value: &Value) -> Result<(), String> {
    let (ptype, n_ports, params, freqs, z0) =
        unpack_sparameters_typed("save", value).map_err(|e| format!("{e}"))?;
    if ptype != "S" {
        return Err(format!(
            "save: Touchstone files only carry S-parameters (got {ptype}); convert with z2s/y2s/etc. first"
        ));
    }
    let data = super::touchstone::TouchstoneData {
        n_ports,
        frequencies: freqs.iter().map(|c| c.re).collect(),
        parameters: params.clone(),
        z0,
        // Phase 6: the writer doesn't yet round-trip noise data. Tag a
        // None here so the file emits S-parameters only; if a caller has
        // noise data, they get a clean S-only file (lossy for noise) rather
        // than a parse error.
        noise: None,
    };
    super::touchstone::write_touchstone(std::path::Path::new(path), &data)
}

// ── NPZ helpers ────────────────────────────────────────────────────────────

fn save_npz(path: &str, pairs: &[Value]) -> Result<(), String> {
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};

    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut zip = ZipWriter::new(file);

    for chunk in pairs.chunks(2) {
        let name = chunk[0].to_str().map_err(|e| format!("save NPZ: {e}"))?;
        let (data, shape) = value_to_c64_array(&chunk[1])?;
        let npy = build_npy_bytes(&data, &shape);
        // Recreate options per entry: zip 9's FileOptions is not Copy.
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file(format!("{name}.npy"), opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(&npy).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Load all variables from an NPZ file. Returns (var_name, value) pairs in zip order.
pub fn load_all_from_npz(path: &str) -> Result<Vec<(String, Value)>, String> {
    use std::io::Read;
    use zip::ZipArchive;

    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        // zip 9 returns Result<Cow<str>, ZipError> (invalid UTF-8 in the header).
        let entry_name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let var_name = entry_name
            .strip_suffix(".npy")
            .unwrap_or(&entry_name)
            .to_string();
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        result.push((var_name, parse_npy_bytes(&buf)?));
    }
    Ok(result)
}

fn load_from_npz(path: &str, name: &str) -> Result<Value, String> {
    use std::io::Read;
    use zip::ZipArchive;

    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| e.to_string())?;
    let entry_name = format!("{name}.npy");
    let mut entry = zip
        .by_name(&entry_name)
        .map_err(|_| format!("'{}' not found in {}", name, path))?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    parse_npy_bytes(&buf)
}

// ── Builtins ───────────────────────────────────────────────────────────────

fn builtin_save(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 {
        return Err(ScriptError::type_err(
            "save: usage:\n  save(\"file.npy\", x)\n  save(\"file.csv\", x)\n  save(\"file.toml\", s)\n  save(\"file.npz\", \"name1\", x1, \"name2\", x2, ...)".to_string()
        ));
    }
    let path = arg_str(&args[0])?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy().into_owned();

    if path.ends_with(".npz") {
        let pairs = &args[1..];
        if pairs.is_empty() || pairs.len() % 2 != 0 {
            return Err(ScriptError::type_err(
                "save: NPZ requires alternating name/value pairs after the filename".to_string(),
            ));
        }
        save_npz(&path, pairs).map_err(|e| ScriptError::runtime(e))?;
    } else if path.ends_with(".toml") {
        if args.len() != 2 {
            return Err(ScriptError::type_err(
                "save: TOML format takes exactly one value (struct)".to_string(),
            ));
        }
        super::toml_io::save_toml(&path, &args[1]).map_err(|e| ScriptError::runtime(e))?;
    } else if path.ends_with(".csv") {
        if args.len() != 2 {
            return Err(ScriptError::type_err(
                "save: CSV format takes exactly one value".to_string(),
            ));
        }
        write_csv(&path, &args[1]).map_err(|e| ScriptError::runtime(e))?;
    } else if is_touchstone_extension(&path) {
        if args.len() != 2 {
            return Err(ScriptError::type_err(
                "save: Touchstone .sNp format takes exactly one value (an sparameters network)"
                    .to_string(),
            ));
        }
        save_touchstone_value(&path, &args[1]).map_err(|e| ScriptError::runtime(e))?;
    } else {
        // .npy (or any other extension — default to NPY)
        if args.len() != 2 {
            return Err(ScriptError::type_err(
                "save: NPY format takes exactly one value".to_string(),
            ));
        }
        // Integers write their native dtype so they round-trip as integers.
        let bytes = match &args[1] {
            Value::Int { data, class, .. } => build_npy_int_bytes(&[*data], &[1], *class),
            Value::IntArray {
                data,
                rows,
                cols,
                class,
                ..
            } => {
                let shape = if *rows == 1 {
                    vec![*cols]
                } else if *cols == 1 {
                    vec![*rows]
                } else {
                    vec![*rows, *cols]
                };
                build_npy_int_bytes(data, &shape, *class)
            }
            other => {
                let (data, shape) =
                    value_to_c64_array(other).map_err(|e| ScriptError::runtime(e))?;
                build_npy_bytes(&data, &shape)
            }
        };
        std::fs::write(&path, bytes).map_err(|e| ScriptError::runtime(e.to_string()))?;
    }
    Ok(Value::None)
}

fn builtin_load(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("load", &args, 1, 2)?;
    let path = arg_str(&args[0])?;
    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let path = path.to_string_lossy().into_owned();

    if path.ends_with(".npz") {
        if args.len() != 2 {
            return Err(ScriptError::type_err(
                "load: to load all variables use bare load(\"file.npz\") without assignment;\n  to extract one use: x = load(\"file.npz\", \"varname\")".to_string()
            ));
        }
        let name = arg_str(&args[1])?;
        load_from_npz(&path, &name).map_err(|e| ScriptError::runtime(e))
    } else if path.ends_with(".toml") {
        super::toml_io::load_toml(&path).map_err(|e| ScriptError::runtime(e))
    } else if path.ends_with(".csv") {
        load_csv(&path).map_err(|e| ScriptError::runtime(e))
    } else {
        // .npy or any other extension
        let bytes = std::fs::read(&path).map_err(|e| ScriptError::runtime(e.to_string()))?;
        parse_npy_bytes(&bytes).map_err(|e| ScriptError::runtime(e))
    }
}

// ─── Matrix construction ───────────────────────────────────────────────────

/// eye(n) — n×n identity matrix
fn builtin_eye(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("eye", &args, 1)?;
    let n = count_arg(&args[0])?;
    require_elems("eye", &[n, n], rustlab_core::ELEM_F64)?;
    let mut m: Array2<f64> = Array2::zeros((n, n));
    for i in 0..n {
        m[[i, i]] = 1.0;
    }
    Ok(Value::real_matrix(m))
}

// ─── Matrix operations ─────────────────────────────────────────────────────

/// transpose(A) — non-conjugate transpose (function form of `.'`)
fn builtin_transpose(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("transpose", &args, 1)?;
    // For sparse matrices, use non-conjugate transpose directly
    args.into_iter()
        .next()
        .unwrap()
        .non_conj_transpose()
        .map_err(|e| ScriptError::type_err(e))
}

/// diag(v)    — create diagonal matrix from vector v
/// diag(M)    — extract main diagonal of matrix M as a vector
/// diag(M, k) — extract k-th diagonal (k>0 superdiagonal, k<0 subdiagonal)
/// A scalar result: real when the imaginary part is exactly zero.
fn exact_scalar_value(c: C64) -> Value {
    if c.im == 0.0 {
        Value::Scalar(c.re)
    } else {
        Value::Complex(c)
    }
}

fn builtin_diag(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("diag", &args, 1, 2)?;
    let k: i64 = if args.len() == 2 {
        let k = arg_f64(&args[1])?;
        if k.fract() != 0.0 || !k.is_finite() {
            return Err(ScriptError::type_err(format!(
                "diag: k must be an integer, got {k}"
            )));
        }
        k as i64
    } else {
        0
    };

    // A scalar, a row and an n×1 or 1×n matrix are all vectors: they build
    // a diagonal matrix. Only a matrix with two or more rows and columns has
    // its diagonal read out.
    let v: CVector = match &args[0] {
        Value::Vector(v) => (**v).clone(),
        Value::Scalar(_) | Value::Complex(_) | Value::Int { .. } => {
            let c = to_cmatrix_arg(&args[0], "diag", "v")?;
            Array1::from_elem(1, c[[0, 0]])
        }
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            Array1::from_iter(m.iter().copied())
        }
        Value::Matrix(m) => {
            // Extract diagonal
            let nrows = m.nrows() as i64;
            let ncols = m.ncols() as i64;
            let len = if k >= 0 {
                (ncols - k).max(0).min(nrows) as usize
            } else {
                (nrows + k).max(0).min(ncols) as usize
            };
            let diag: CVector = Array1::from_iter((0..len).map(|i| {
                let (r, c) = if k >= 0 {
                    (i, i + k as usize)
                } else {
                    (i + (-k) as usize, i)
                };
                m[[r, c]]
            }));
            return Ok(Value::Vector(diag.into()));
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "diag: expected vector or matrix, got {}",
                other.type_name()
            )))
        }
    };
    if v.len() == 1 && k == 0 {
        let z = v[0];
        return Ok(if z.im == 0.0 {
            Value::real_matrix(Array2::from_elem((1, 1), z.re))
        } else {
            Value::Matrix(Array2::from_elem((1, 1), z).into())
        });
    }
    // Create diagonal matrix
    let n = v.len();
    let size = n
        .checked_add(k.unsigned_abs() as usize)
        .ok_or_else(|| too_large("diag", &[n, k.unsigned_abs() as usize]))?;
    require_elems("diag", &[size, size], rustlab_core::ELEM_C64)?;
    let mut m: CMatrix = Array2::zeros((size, size));
    for (i, &val) in v.iter().enumerate() {
        let (r, c) = if k >= 0 {
            (i, i + k as usize)
        } else {
            (i + (-k) as usize, i)
        };
        m[[r, c]] = val;
    }
    Ok(Value::Matrix(m.into()))
}

/// trace(M) — sum of main diagonal
fn builtin_trace(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("trace", &args, 1)?;
    match &args[0] {
        Value::Matrix(m) => {
            if m.nrows() != m.ncols() {
                return Err(ScriptError::type_err(format!(
                    "trace: matrix must be square (got {}×{})",
                    m.nrows(),
                    m.ncols()
                )));
            }
            let n = m.nrows();
            let t: C64 = (0..n).map(|i| m[[i, i]]).sum();
            if t.im.abs() < 1e-12 {
                Ok(Value::Scalar(t.re))
            } else {
                Ok(Value::Complex(t))
            }
        }
        Value::Scalar(n) => Ok(Value::Scalar(*n)),
        other => Err(ScriptError::type_err(format!(
            "trace: expected matrix, got {}",
            other.type_name()
        ))),
    }
}

/// reshape(A, m, n) — reshape A (vector or matrix) into an m×n matrix (column-major order)
/// `reshape` of a logical array stays logical and takes exactly the
/// requested `m × n` shape (column-major order, as for doubles).
fn reshape_logical(
    a: &rustlab_core::LogicalArray,
    m: usize,
    n: usize,
) -> Result<Value, ScriptError> {
    require_elems("reshape", &[m, n], rustlab_core::ELEM_U8)?;
    if a.len() != m * n {
        return Err(ScriptError::type_err(format!(
            "reshape: cannot reshape {} elements into {m}×{n} (= {} elements)",
            a.len(),
            m * n
        )));
    }
    let mut flags = vec![false; m * n];
    for k in 0..a.len() {
        let bit = a.get_column_major(k).unwrap_or(false);
        let (r, c) = (k % m, k / m);
        flags[r * n + c] = bit;
    }
    rustlab_core::LogicalArray::from_flags(flags, m, n)
        .map(Value::Logical)
        .map_err(|e| ScriptError::runtime(e.to_string()))
}

fn builtin_reshape(args: Vec<Value>) -> Result<Value, ScriptError> {
    // `reshape(x, m, 1)` with m > 1 is an m×1 column, as MATLAB; the 2-D
    // walks below give a 1-D vector for any one-row or one-column shape.
    let column = args.len() == 3
        && matches!((count_arg(&args[1]), count_arg(&args[2])), (Ok(m), Ok(1)) if m != 1);
    let out = reshape_any(args)?;
    Ok(if column { out.into_column() } else { out })
}

fn reshape_any(mut args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("reshape", &args, 3, 4)?;
    let m = count_arg(&args[1])?;
    let n = count_arg(&args[2])?;
    if let Value::Logical(a) = &args[0] {
        if args.len() == 3 {
            return reshape_logical(a, m, n);
        }
        // No rank-3 logical type: a 3-D reshape gives 0/1 doubles.
        let src = std::mem::replace(&mut args[0], Value::None);
        args[0] = Value::widen_logical(src);
    }
    let p = if args.len() == 4 {
        Some(count_arg(&args[3])?)
    } else {
        None
    };
    // Checked product before any `m * n` compare. A wrapping product used to
    // compare equal to a short source and then allocate the huge shape.
    if p.is_none() {
        if let Some(v) = reshape_2d(&args[0], m, n)? {
            return Ok(v);
        }
    }
    let dims: Vec<usize> = match p {
        Some(pv) => vec![m, n, pv],
        None => vec![m, n],
    };
    let total_checked = require_elems("reshape", &dims, rustlab_core::ELEM_C64)?;
    // Flatten source in column-major order (Octave convention).
    let flat: Vec<C64> = match &args[0] {
        Value::Vector(v) => v.iter().copied().collect(),
        Value::Matrix(mat) => (0..mat.ncols())
            .flat_map(|c| (0..mat.nrows()).map(move |r| mat[[r, c]]))
            .collect(),
        Value::Tensor3(t) => {
            // Column-major walk over (rows, cols, pages): k outer, j middle, i inner.
            let (sm, sn, sp) = (t.shape()[0], t.shape()[1], t.shape()[2]);
            let mut out = Vec::with_capacity(sm * sn * sp);
            for k in 0..sp {
                for j in 0..sn {
                    for i in 0..sm {
                        out.push(t[[i, j, k]]);
                    }
                }
            }
            out
        }
        Value::Scalar(s) => vec![Complex::new(*s, 0.0)],
        Value::Complex(c) => vec![*c],
        other => {
            return Err(ScriptError::type_err(format!(
                "reshape: cannot reshape {}",
                other.type_name()
            )))
        }
    };
    let total = total_checked;
    if flat.len() != total {
        return Err(ScriptError::type_err(format!(
            "reshape: cannot reshape {} elements into {}{}{} (= {} elements)",
            flat.len(),
            m,
            p.map(|_| format!("×{n}")).unwrap_or(format!("×{n}")),
            p.map(|pv| format!("×{pv}")).unwrap_or_default(),
            total
        )));
    }
    if let Some(pv) = p {
        // Fill Tensor3 column-major: index in `flat` is (k*m*n + j*m + i).
        let mut t = Array3::<C64>::zeros((m, n, pv));
        for k in 0..pv {
            for j in 0..n {
                for i in 0..m {
                    t[[i, j, k]] = flat[k * m * n + j * m + i];
                }
            }
        }
        return Ok(Value::Tensor3(t.into()));
    }
    if m == 1 || n == 1 {
        Ok(Value::Vector(Array1::from_vec(flat).into()))
    } else {
        // Build matrix column-major: element [i*n+j] comes from flat[r + c*m] in col-major
        let mut mat: CMatrix = Array2::zeros((m, n));
        for c in 0..n {
            for r in 0..m {
                mat[[r, c]] = flat[r + c * m];
            }
        }
        Ok(Value::Matrix(mat.into()))
    }
}

/// `reshape(src, m, n)` for a vector or matrix source, or `None` for the
/// other sources. Storage is row-major and `reshape` walks column-major, so
/// a matrix's column-major order is its transpose: one tiled pass
/// (`par_transpose`) each way, and none when the order does not change (a
/// vector or a 1×N / N×1 matrix in and out, or the same shape).
/// [`reshape_2d`] for a real-stored source: the same walk, `f64` storage.
fn reshape_2d_real(src: &Value, m: usize, n: usize) -> Result<Option<Value>, ScriptError> {
    use super::real_ops::transpose_f64;
    let (data, nr, nc) = match src {
        Value::Vector(v) => match Shared::real_slice(v) {
            Some(d) => (d, d.len(), 1),
            None => return Ok(None),
        },
        Value::Matrix(a) => match Shared::real_slice(a) {
            Some(d) => (d, Shared::shape(a)[0], Shared::shape(a)[1]),
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let len = data.len();
    let prod = require_elems("reshape", &[m, n], rustlab_core::ELEM_F64)?;
    if len != prod {
        return Err(ScriptError::type_err(format!(
            "reshape: cannot reshape {len} elements into {m}×{n} (= {prod} elements)"
        )));
    }
    let in_order = nr == 1 || nc == 1;
    if m == 1 || n == 1 {
        return Ok(Some(match src {
            Value::Vector(_) => src.clone(),
            _ if in_order => Value::real_vector(Array1::from(data.to_vec())),
            _ => Value::real_vector(Array1::from(transpose_f64(data, nr, nc))),
        }));
    }
    if (m, n) == (nr, nc) {
        return Ok(Some(src.clone()));
    }
    let out = if in_order {
        transpose_f64(data, n, m)
    } else {
        transpose_f64(&transpose_f64(data, nr, nc), n, m)
    };
    Ok(Some(Value::real_matrix(
        Array2::from_shape_vec((m, n), out).expect("m × n elements"),
    )))
}

fn reshape_2d(src: &Value, m: usize, n: usize) -> Result<Option<Value>, ScriptError> {
    use super::elementwise::par_transpose;
    if let Some(v) = reshape_2d_real(src, m, n)? {
        return Ok(Some(v));
    }
    let (len, data, nr, nc) = match src {
        Value::Vector(v) => (v.len(), v.as_slice(), v.len(), 1),
        Value::Matrix(a) => (a.len(), a.as_slice(), a.nrows(), a.ncols()),
        _ => return Ok(None),
    };
    // Not row-major: the general walk handles it.
    let Some(data) = data else { return Ok(None) };
    let prod = require_elems("reshape", &[m, n], rustlab_core::ELEM_C64)?;
    if len != prod {
        return Err(ScriptError::type_err(format!(
            "reshape: cannot reshape {len} elements into {m}×{n} (= {prod} elements)"
        )));
    }
    // Source in column-major order: shared (a vector), as stored (one row
    // or column), or transposed.
    let in_order = nr == 1 || nc == 1;
    if m == 1 || n == 1 {
        return Ok(Some(match src {
            Value::Vector(_) => src.clone(),
            _ if in_order => Value::Vector(CVector::from(data.to_vec()).into()),
            _ => Value::Vector(CVector::from(par_transpose(data, nr, nc, false)).into()),
        }));
    }
    if (m, n) == (nr, nc) {
        return Ok(Some(src.clone()));
    }
    // flat[r + c·m] → out[r, c]: `flat` read as n × m, transposed.
    let out = if in_order {
        par_transpose(data, n, m, false)
    } else {
        par_transpose(&par_transpose(data, nr, nc, false), n, m, false)
    };
    Ok(Some(Value::Matrix(
        Array2::from_shape_vec((m, n), out)
            .expect("m × n elements")
            .into(),
    )))
}

/// repmat(A, m, n) — tile matrix A m times vertically, n times horizontally
fn builtin_repmat(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("repmat", &args, 3)?;
    let reps_r = count_arg(&args[1])?;
    let reps_c = count_arg(&args[2])?;
    // Tiling copies values, so a real input gives a real-stored result.
    let real_in = match &args[0] {
        Value::Matrix(m) => Shared::is_real(m),
        Value::Vector(v) => Shared::is_real(v),
        Value::Scalar(_) => true,
        _ => false,
    };
    // Normalise to a matrix block
    let block: CMatrix = match &args[0] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            let n = v.len();
            let data: Vec<C64> = v.iter().copied().collect();
            Array2::from_shape_vec((1, n), data)
                .map_err(|e| ScriptError::type_err(e.to_string()))?
        }
        Value::Scalar(s) => Array2::from_elem((1, 1), Complex::new(*s, 0.0)),
        Value::Complex(c) => Array2::from_elem((1, 1), *c),
        other => {
            return Err(ScriptError::type_err(format!(
                "repmat: cannot tile {}",
                other.type_name()
            )))
        }
    };
    let br = block.nrows();
    let bc = block.ncols();
    require_elems("repmat", &[br, reps_r, bc, reps_c], rustlab_core::ELEM_C64)?;
    let out_r = br * reps_r;
    let out_c = bc * reps_c;
    let mut out: CMatrix = Array2::zeros((out_r, out_c));
    for ri in 0..reps_r {
        for ci in 0..reps_c {
            let r0 = ri * br;
            let c0 = ci * bc;
            for r in 0..br {
                for c in 0..bc {
                    out[[r0 + r, c0 + c]] = block[[r, c]];
                }
            }
        }
    }
    if real_in {
        return Ok(Value::real_matrix(out.mapv(|z| z.re)));
    }
    Ok(Value::Matrix(out.into()))
}

/// horzcat(A, B, ...) — horizontal concatenation (same as [A B])
fn builtin_horzcat(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Ok(Value::Vector(Array1::zeros(0).into()));
    }
    Value::from_matrix_rows(vec![args]).map_err(|e| ScriptError::type_err(e))
}

/// vertcat(A, B, ...) — vertical concatenation (same as [A; B])
fn builtin_vertcat(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Ok(Value::Vector(Array1::zeros(0).into()));
    }
    Value::from_matrix_rows(args.into_iter().map(|v| vec![v]).collect())
        .map_err(|e| ScriptError::type_err(e))
}

/// cat(dim, A, B, ...) — concatenate along dimension `dim`. `dim` is 1 (rows),
/// 2 (cols), or 3 (pages). For dim=3, matrices become pages of a tensor3.
fn builtin_cat(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::type_err(
            "cat: expected cat(dim, A, B, ...), got no arguments".to_string(),
        ));
    }
    let dim = arg_usize(&args[0])?;
    let rest: Vec<Value> = args.into_iter().skip(1).collect();
    if rest.is_empty() {
        return Err(ScriptError::type_err(
            "cat: expected at least one value to concatenate after dim".to_string(),
        ));
    }
    match dim {
        1 => builtin_vertcat(rest),
        2 => builtin_horzcat(rest),
        3 => {
            // All inputs must have matching (rows, cols); stack along page axis.
            // Accept Matrix or Tensor3 inputs (with matching (rows, cols)).
            let mut m = 0usize;
            let mut n = 0usize;
            let mut total_pages = 0usize;
            for (idx, v) in rest.iter().enumerate() {
                let (vm, vn, vp) = match v {
                    Value::Matrix(mat) => (mat.nrows(), mat.ncols(), 1),
                    Value::Tensor3(t) => (t.shape()[0], t.shape()[1], t.shape()[2]),
                    Value::Vector(vec) => (1, vec.len(), 1),
                    Value::Scalar(_) | Value::Complex(_) => (1, 1, 1),
                    other => {
                        return Err(ScriptError::type_err(format!(
                            "cat(3, ...): argument {} has type {}",
                            idx + 2,
                            other.type_name()
                        )))
                    }
                };
                if idx == 0 {
                    m = vm;
                    n = vn;
                } else if vm != m || vn != n {
                    return Err(ScriptError::type_err(format!(
                        "cat(3, ...): argument {} is {}×{}, expected {}×{}",
                        idx + 2,
                        vm,
                        vn,
                        m,
                        n
                    )));
                }
                total_pages = total_pages
                    .checked_add(vp)
                    .ok_or_else(|| too_large("cat", &[m, n, total_pages.saturating_add(vp)]))?;
            }
            require_elems("cat", &[m, n, total_pages], rustlab_core::ELEM_C64)?;
            let mut out = Array3::<C64>::zeros((m, n, total_pages));
            let mut k0 = 0usize;
            for v in rest.into_iter() {
                match v {
                    Value::Matrix(mat) => {
                        for i in 0..m {
                            for j in 0..n {
                                out[[i, j, k0]] = mat[[i, j]];
                            }
                        }
                        k0 += 1;
                    }
                    Value::Tensor3(t) => {
                        let vp = t.shape()[2];
                        for k in 0..vp {
                            for i in 0..m {
                                for j in 0..n {
                                    out[[i, j, k0 + k]] = t[[i, j, k]];
                                }
                            }
                        }
                        k0 += vp;
                    }
                    Value::Vector(vec) => {
                        for j in 0..n {
                            out[[0, j, k0]] = vec[j];
                        }
                        k0 += 1;
                    }
                    Value::Scalar(s) => {
                        out[[0, 0, k0]] = Complex::new(s, 0.0);
                        k0 += 1;
                    }
                    Value::Complex(c) => {
                        out[[0, 0, k0]] = c;
                        k0 += 1;
                    }
                    _ => unreachable!(),
                }
            }
            Ok(Value::Tensor3(out.into()))
        }
        _ => Err(ScriptError::type_err(format!(
            "cat: dim must be 1, 2, or 3, got {dim}"
        ))),
    }
}

/// permute(A, order) — reorder the axes of a Tensor3. `order` is a 3-element
/// permutation of [1, 2, 3] (1-based axis labels).
fn builtin_permute(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("permute", &args, 2)?;
    let t = match &args[0] {
        Value::Tensor3(t) => t.clone(),
        other => {
            return Err(ScriptError::type_err(format!(
                "permute: expected tensor3, got {}",
                other.type_name()
            )))
        }
    };
    let order: Vec<usize> = match &args[1] {
        Value::Vector(v) if v.len() == 3 => v.iter().map(|c| c.re.round() as usize).collect(),
        other => {
            return Err(ScriptError::type_err(format!(
                "permute: order must be a 3-element vector, got {}",
                other.type_name()
            )))
        }
    };
    // Validate it's a permutation of [1, 2, 3]
    let mut sorted = order.clone();
    sorted.sort();
    if sorted != [1, 2, 3] {
        return Err(ScriptError::type_err(format!(
            "permute: order must be a permutation of [1, 2, 3], got {:?}",
            order
        )));
    }
    let s = t.shape();
    let src = [s[0], s[1], s[2]];
    let dst = [src[order[0] - 1], src[order[1] - 1], src[order[2] - 1]];
    let mut out = Array3::<C64>::zeros((dst[0], dst[1], dst[2]));
    for i in 0..src[0] {
        for j in 0..src[1] {
            for k in 0..src[2] {
                let idx_src = [i, j, k];
                let di = idx_src[order[0] - 1];
                let dj = idx_src[order[1] - 1];
                let dk = idx_src[order[2] - 1];
                out[[di, dj, dk]] = t[[i, j, k]];
            }
        }
    }
    Ok(Value::Tensor3(out.into()))
}

/// squeeze(A) — drop singleton dimensions from a Tensor3.
///  - (m, n, 1) → Matrix(m, n)
///  - (m, 1, p) → Matrix(m, p)
///  - (1, n, p) → Matrix(n, p)
///  - (m, 1, 1) → Vector(m); (1, n, 1) → Vector(n); (1, 1, p) → Vector(p)
///  - (1, 1, 1) → Scalar
/// Non-tensor3 inputs pass through unchanged.
fn builtin_squeeze(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("squeeze", &args, 1)?;
    let t = match args.into_iter().next().unwrap() {
        Value::Tensor3(t) => t,
        other => return Ok(other), // pass-through
    };
    let s = t.shape();
    let (m, n, p) = (s[0], s[1], s[2]);
    let dims = [m, n, p];
    let singletons = dims.iter().filter(|&&d| d == 1).count();

    // Collect data in (i, j, k) row-major (C-order) walk — matches ndarray's
    // default and yields the right Matrix/Vector when the singletons are removed.
    match singletons {
        0 => Ok(Value::Tensor3(t)), // nothing to squeeze
        1 => {
            // Exactly one singleton → Matrix over the two non-singleton axes.
            let (rows, cols, drop_dim) = if m == 1 {
                (n, p, 0usize)
            } else if n == 1 {
                (m, p, 1usize)
            } else {
                (m, n, 2usize)
            };
            let mut out = Array2::<C64>::zeros((rows, cols));
            for i in 0..m {
                for j in 0..n {
                    for k in 0..p {
                        let (r, c) = match drop_dim {
                            0 => (j, k),
                            1 => (i, k),
                            2 => (i, j),
                            _ => unreachable!(),
                        };
                        out[[r, c]] = t[[i, j, k]];
                    }
                }
            }
            Ok(Value::Matrix(out.into()))
        }
        2 => {
            // Two singletons → Vector along the single non-singleton axis.
            let len = if m > 1 {
                m
            } else if n > 1 {
                n
            } else {
                p
            };
            let mut out = Vec::with_capacity(len);
            for i in 0..m {
                for j in 0..n {
                    for k in 0..p {
                        out.push(t[[i, j, k]]);
                    }
                }
            }
            Ok(Value::Vector(Array1::from_vec(out).into()))
        }
        _ => {
            // All singletons: one stored sample.
            Ok(Value::from_c64(t[[0, 0, 0]]))
        }
    }
}

// ─── Linear algebra ────────────────────────────────────────────────────────

/// dot(u, v) — inner (dot) product of two vectors
fn builtin_dot(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("dot", &args, 2)?;
    // Native sparse dot products
    let result: C64 = match (&args[0], &args[1]) {
        (Value::SparseVector(a), Value::SparseVector(b)) => {
            if a.len != b.len {
                return Err(ScriptError::type_err(format!(
                    "dot: vectors must have the same length ({} vs {})",
                    a.len, b.len
                )));
            }
            a.dot(b)
        }
        (Value::SparseVector(sv), _) => {
            let dv = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
            if sv.len != dv.len() {
                return Err(ScriptError::type_err(format!(
                    "dot: vectors must have the same length ({} vs {})",
                    sv.len,
                    dv.len()
                )));
            }
            sv.dot_dense(&dv)
        }
        (_, Value::SparseVector(sv)) => {
            let dv = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
            if dv.len() != sv.len {
                return Err(ScriptError::type_err(format!(
                    "dot: vectors must have the same length ({} vs {})",
                    dv.len(),
                    sv.len
                )));
            }
            sv.dot_dense(&dv)
        }
        _ => {
            let u = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
            let v = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
            if u.len() != v.len() {
                return Err(ScriptError::type_err(format!(
                    "dot: vectors must have the same length ({} vs {})",
                    u.len(),
                    v.len()
                )));
            }
            u.iter().zip(v.iter()).map(|(&a, &b)| a * b).sum()
        }
    };
    if result.im.abs() < 1e-12 {
        Ok(Value::Scalar(result.re))
    } else {
        Ok(Value::Complex(result))
    }
}

/// cross(u, v) — 3D cross product
fn builtin_cross(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("cross", &args, 2)?;
    let u = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let v = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    if u.len() != 3 || v.len() != 3 {
        return Err(ScriptError::type_err(format!(
            "cross: both vectors must have length 3 (got {} and {})",
            u.len(),
            v.len()
        )));
    }
    let result = Array1::from_vec(vec![
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]);
    Ok(Value::Vector(result.into()))
}

/// outer(a, b) — outer product of two vectors, returning an N×M matrix.
/// outer(a, b)[i, j] = a[i] * b[j]
fn builtin_outer(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("outer", &args, 2)?;
    // Real-stored vectors (or 1-D matrices): a real product.
    fn real_1d(v: &Value) -> Option<&[f64]> {
        match v {
            Value::Vector(a) => Shared::real_slice(a),
            Value::Matrix(m) if Shared::shape(m).contains(&1) => Shared::real_slice(m),
            _ => None,
        }
    }
    if let (Some(a), Some(b)) = (real_1d(&args[0]), real_1d(&args[1])) {
        require_elems("outer", &[a.len(), b.len()], rustlab_core::ELEM_F64)?;
        let mut out = Vec::with_capacity(a.len() * b.len());
        for &x in a {
            out.extend(b.iter().map(|&y| x * y));
        }
        return Ok(Value::real_matrix(
            Array2::from_shape_vec((a.len(), b.len()), out).expect("a × b"),
        ));
    }
    let a = args[0]
        .to_cvector()
        .map_err(|e| ScriptError::type_err(format!("outer: a: {}", e)))?;
    let b = args[1]
        .to_cvector()
        .map_err(|e| ScriptError::type_err(format!("outer: b: {}", e)))?;
    // Real inputs give a real result (no `0·Inf` NaN in the imaginary
    // part), as for `.*` and `*`.
    let real = a.iter().chain(b.iter()).all(|c| c.im.abs() < f64::EPSILON);
    require_elems("outer", &[a.len(), b.len()], rustlab_core::ELEM_C64)?;
    let m = Array2::from_shape_fn((a.len(), b.len()), |(i, j)| {
        let z = a[i] * b[j];
        if real {
            C64::new(z.re, 0.0)
        } else {
            z
        }
    });
    Ok(Value::Matrix(m.into()))
}

/// kron(A, B) — Kronecker tensor product.
/// For A (m×n) and B (p×q), returns an mp×nq matrix where block (i,j) = A[i,j]*B.
fn builtin_kron(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("kron", &args, 2)?;
    // A vector is a 1×n row (as `size` reports it), a scalar 1×1.
    let a = to_cmatrix_arg_row(&args[0], "kron", "A")?;
    let b = to_cmatrix_arg_row(&args[1], "kron", "B")?;
    let (ma, na) = (a.nrows(), a.ncols());
    let (mb, nb) = (b.nrows(), b.ncols());
    require_elems("kron", &[ma, mb, na, nb], rustlab_core::ELEM_C64)?;
    let result = Array2::from_shape_fn((ma * mb, na * nb), |(r, c)| {
        a[[r / mb, c / nb]] * b[[r % mb, c % nb]]
    });
    // 1×1 is a scalar and 1×n a row vector, like every other builtin result.
    Ok(match result.dim() {
        (1, 1) => exact_scalar_value(result[[0, 0]]),
        // One row in standard layout: move the buffer, no copy.
        (1, n) => Value::Vector(result.into_shape_with_order(n).unwrap().into()),
        _ => Value::Matrix(result.into()),
    })
}

/// norm(v)    — Euclidean (L2) norm of a vector, or 2-norm of a dense matrix
/// norm(v, p) — p-norm (p=1 or p=2 supported; p="fro" for Frobenius)
/// Resolve `norm`'s second argument: a numeric p, or the strings
/// `"fro"` / `"inf"` (case-insensitive, MATLAB/Octave convention).
/// Returns `None` for `"fro"` — the caller picks its Frobenius path
/// (which for vectors is just the 2-norm).
fn norm_p_arg(v: &Value) -> Result<Option<f64>, ScriptError> {
    if let Value::Str(s) = v {
        return match s.to_ascii_lowercase().as_str() {
            "fro" => Ok(None),
            "inf" => Ok(Some(f64::INFINITY)),
            other => Err(ScriptError::type_err(format!(
                "norm: unknown norm type \"{other}\" (expected \"fro\", \"inf\", or a number)"
            ))),
        };
    }
    v.to_scalar().map(Some).map_err(ScriptError::type_err)
}

/// Largest singular value of a matrix. Real storage stays real.
/// Ctrl+C (or [`rustlab_plot::request_interrupt`]) returns [`ScriptError::Interrupted`].
fn matrix_spectral_norm(m: &Shared<CMatrix>) -> Result<f64, ScriptError> {
    let _guard = rustlab_plot::InterruptGuard::arm();
    let mut stop = || rustlab_plot::interrupt_requested();
    let got = if let Some(real) = Shared::as_real(m) {
        rustlab_core::spectral_norm::largest_singular_value_cancellable(real, &mut stop)
    } else {
        // Complex storage. Deref does not widen that case.
        rustlab_core::spectral_norm::largest_singular_value_complex_cancellable(m, &mut stop)
    };
    match got {
        Ok(v) => Ok(v),
        Err(_) => {
            eprintln!("interrupted");
            Err(ScriptError::Interrupted)
        }
    }
}

fn builtin_norm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("norm", &args, 1, 2)?;
    match &args[0] {
        Value::Vector(v) => {
            let p: f64 = if args.len() == 2 {
                norm_p_arg(&args[1])?.unwrap_or(2.0)
            } else {
                2.0
            };
            let n = if p == 1.0 {
                v.iter().map(|c| c.norm()).sum0()
            } else if p == 2.0 {
                v.iter().map(|c| c.norm_sqr()).sum0().sqrt()
            } else if p == f64::INFINITY {
                v.iter().map(|c| c.norm()).fold(0.0_f64, f64::max)
            } else {
                v.iter().map(|c| c.norm().powf(p)).sum0().powf(1.0 / p)
            };
            Ok(Value::Scalar(n))
        }
        Value::Matrix(m) => {
            // No second argument is the 2-norm (largest singular value).
            // "fro" stays the one-pass sum of squares.
            let p: f64 = match if args.len() < 2 {
                Some(2.0)
            } else {
                norm_p_arg(&args[1])?
            } {
                Some(p) => p,
                None => {
                    let n = m.iter().map(|c| c.norm_sqr()).sum0().sqrt();
                    return Ok(Value::Scalar(n));
                }
            };
            let n = if p == 1.0 {
                // Maximum absolute column sum.
                (0..m.ncols())
                    .map(|j| (0..m.nrows()).map(|i| m[[i, j]].norm()).sum0())
                    .fold(0.0_f64, f64::max)
            } else if p == f64::INFINITY {
                // Maximum absolute row sum.
                (0..m.nrows())
                    .map(|i| (0..m.ncols()).map(|j| m[[i, j]].norm()).sum0())
                    .fold(0.0_f64, f64::max)
            } else if p == 2.0 {
                // Largest singular value only. A full SVD also builds every
                // vector, which this value does not use.
                matrix_spectral_norm(m)?
            } else {
                return Err(ScriptError::type_err(format!(
                    "norm: matrix p-norm supports p = 1, 2, or Inf (got {p})"
                )));
            };
            Ok(Value::Scalar(n))
        }
        Value::Scalar(n) => Ok(Value::Scalar(n.abs())),
        Value::Complex(c) => Ok(Value::Scalar(c.norm())),
        Value::SparseVector(sv) => {
            let p: f64 = if args.len() == 2 {
                norm_p_arg(&args[1])?.unwrap_or(2.0)
            } else {
                2.0
            };
            let n = if p == 1.0 {
                sv.entries.iter().map(|(_, c)| c.norm()).sum0()
            } else if p == 2.0 {
                sv.entries.iter().map(|(_, c)| c.norm_sqr()).sum0().sqrt()
            } else if p == f64::INFINITY {
                sv.entries
                    .iter()
                    .map(|(_, c)| c.norm())
                    .fold(0.0_f64, f64::max)
            } else {
                sv.entries
                    .iter()
                    .map(|(_, c)| c.norm().powf(p))
                    .sum0()
                    .powf(1.0 / p)
            };
            Ok(Value::Scalar(n))
        }
        Value::SparseMatrix(sm) => {
            // No second argument, or `"fro"`, is the Frobenius norm.
            // A dense matrix's default is the 2-norm; a sparse default stays
            // this one-pass sum because the 2-norm densifies the pattern.
            // `norm(S, 2)` is the spectral norm, matching `norm(full(S), 2)`.
            // Any other p is an error, not a silent Frobenius.
            let requested = if args.len() == 2 {
                norm_p_arg(&args[1])?
            } else {
                None
            };
            match requested {
                None => {
                    // `fold` from +0: an empty `sum::<f64>()` is -0.
                    let n = sm
                        .entries
                        .iter()
                        .map(|(_, _, c)| c.norm_sqr())
                        .fold(0.0_f64, |acc, x| acc + x)
                        .sqrt();
                    Ok(Value::Scalar(n))
                }
                Some(p) if p == 1.0 => {
                    let mut col_sums = vec![0.0_f64; sm.cols];
                    for &(_, c, v) in &sm.entries {
                        col_sums[c] += v.norm();
                    }
                    Ok(Value::Scalar(col_sums.into_iter().fold(0.0_f64, f64::max)))
                }
                Some(p) if p == f64::INFINITY => {
                    let mut row_sums = vec![0.0_f64; sm.rows];
                    for &(r, _, v) in &sm.entries {
                        row_sums[r] += v.norm();
                    }
                    Ok(Value::Scalar(row_sums.into_iter().fold(0.0_f64, f64::max)))
                }
                Some(p) if p == 2.0 => {
                    if sm.rows > 512 || sm.cols > 512 {
                        return Err(ScriptError::type_err(format!(
                            "norm: spectral norm of a sparse matrix densifies it; \
                             {}×{} is over the 512 limit. Use norm(S) for Frobenius \
                             or norm(S, 1) / norm(S, Inf).",
                            sm.rows, sm.cols
                        )));
                    }
                    let dense = sm
                        .to_dense()
                        .map_err(|_| too_large("norm", &[sm.rows, sm.cols]))?;
                    let _guard = rustlab_plot::InterruptGuard::arm();
                    let mut stop = || rustlab_plot::interrupt_requested();
                    match rustlab_core::spectral_norm::largest_singular_value_complex_cancellable(
                        &dense, &mut stop,
                    ) {
                        Ok(v) => Ok(Value::Scalar(v)),
                        Err(_) => {
                            eprintln!("interrupted");
                            Err(ScriptError::Interrupted)
                        }
                    }
                }
                Some(p) => Err(ScriptError::type_err(format!(
                    "norm: sparse matrix p-norm supports p = 1, 2, Inf, or \"fro\" (got {p})"
                ))),
            }
        }
        other => Err(ScriptError::type_err(format!(
            "norm: unsupported type {}",
            other.type_name()
        ))),
    }
}

/// `cond(A)` / `cond(A, p)` — matrix condition number.
///
/// The default and `p = 2` are `σ_max / σ_min` from the SVD (rectangular
/// matrices included; a zero smallest singular value, or a zero matrix, is
/// `Inf`). `p = 1` and `p = Inf` are `‖A‖ ‖A⁻¹‖` and require a square
/// matrix; a singular matrix is `Inf`.
fn builtin_cond(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("cond", &args, 1, 2)?;
    let p = if args.len() == 2 {
        match norm_p_arg(&args[1])? {
            Some(p) => p,
            None => {
                return Err(ScriptError::type_err(
                    "cond: \"fro\" is not a condition number; use 1, 2, or Inf".to_string(),
                ))
            }
        }
    } else {
        2.0
    };
    let a = to_cmatrix_arg(&args[0], "cond", "A")?;
    if !matrix_entries_finite(&a) {
        return Err(ScriptError::type_err(
            "cond: matrix entries must be finite".to_string(),
        ));
    }
    let cond = if p == 2.0 {
        let (_, sigma, _) = svd_full(&a)?;
        let smax = sigma.first().copied().unwrap_or(0.0);
        let smin = sigma.last().copied().unwrap_or(0.0);
        if smax == 0.0 || smin == 0.0 {
            f64::INFINITY
        } else {
            smax / smin
        }
    } else if p == 1.0 || p.is_infinite() {
        if a.nrows() != a.ncols() {
            return Err(ScriptError::type_err(
                "cond: the 1-norm and Inf-norm condition numbers require a square matrix"
                    .to_string(),
            ));
        }
        let nrm = if p == 1.0 {
            induced_norm(&a, true)
        } else {
            induced_norm(&a, false)
        };
        if nrm == 0.0 {
            f64::INFINITY
        } else {
            match matrix_inv(&a) {
                Ok(inv) => {
                    let nrm_inv = if p == 1.0 {
                        induced_norm(&inv, true)
                    } else {
                        induced_norm(&inv, false)
                    };
                    nrm * nrm_inv
                }
                Err(_) => f64::INFINITY,
            }
        }
    } else {
        return Err(ScriptError::type_err(format!(
            "cond: p must be 1, 2, or Inf (got {p})"
        )));
    };
    Ok(Value::Scalar(cond))
}

/// Induced matrix norm: `columns` selects the 1-norm (max column sum),
/// otherwise the Inf-norm (max row sum).
fn induced_norm(m: &CMatrix, columns: bool) -> f64 {
    if columns {
        (0..m.ncols())
            .map(|j| (0..m.nrows()).map(|i| m[[i, j]].norm()).sum0())
            .fold(0.0_f64, f64::max)
    } else {
        (0..m.nrows())
            .map(|i| (0..m.ncols()).map(|j| m[[i, j]].norm()).sum0())
            .fold(0.0_f64, f64::max)
    }
}

/// A pivot is numerically zero when it is non-finite or no larger than
/// `eps · n · scale`, where `scale` is the largest entry of the original
/// matrix. An absolute cutoff of `1e-14` rejected well-conditioned matrices
/// such as `1e-16 * eye(n)`.
fn pivot_is_singular(pivot_norm: f64, scale: f64, n: usize) -> bool {
    if !pivot_norm.is_finite() || pivot_norm == 0.0 {
        return true;
    }
    let scale = scale.max(pivot_norm);
    pivot_norm <= f64::EPSILON * (n as f64).max(1.0) * scale
}

fn matrix_abs_scale(m: &CMatrix) -> f64 {
    m.iter().map(|c| c.norm()).fold(0.0_f64, f64::max)
}

fn matrix_entries_finite(m: &CMatrix) -> bool {
    m.iter().all(|c| c.re.is_finite() && c.im.is_finite())
}

/// LU decomposition with partial pivoting.
/// Returns (L*U after in-place elimination, sign of permutation).
///
/// A zero pivot is left in place (the determinant product includes it).
/// A merely tiny pivot is still used as a divisor: skipping it, which the
/// old `1e-14` cutoff did, leaves the Schur complement unapplied, so the
/// product of the diagonals is not the determinant.
fn lu_decompose(m: &CMatrix) -> (CMatrix, C64) {
    let n = m.nrows();
    let mut lu = m.to_owned();
    let mut sign = Complex::new(1.0, 0.0);
    for k in 0..n {
        // Partial pivoting
        let mut max_idx = k;
        let mut max_val = lu[[k, k]].norm();
        for i in k + 1..n {
            let v = lu[[i, k]].norm();
            if v > max_val {
                max_val = v;
                max_idx = i;
            }
        }
        if max_idx != k {
            for j in 0..n {
                let tmp = lu[[k, j]];
                lu[[k, j]] = lu[[max_idx, j]];
                lu[[max_idx, j]] = tmp;
            }
            sign = -sign;
        }
        let pivot = lu[[k, k]];
        if pivot.norm() == 0.0 || !pivot.re.is_finite() || !pivot.im.is_finite() {
            continue;
        }
        for i in k + 1..n {
            lu[[i, k]] /= pivot;
            for j in k + 1..n {
                let sub = lu[[i, k]] * lu[[k, j]];
                lu[[i, j]] -= sub;
            }
        }
    }
    (lu, sign)
}

/// det(M) — determinant of a square matrix
fn builtin_det(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("det", &args, 1)?;
    match &args[0] {
        Value::Matrix(m) => {
            let n = m.nrows();
            if n != m.ncols() {
                return Err(ScriptError::type_err(format!(
                    "det: matrix must be square (got {}×{})",
                    n,
                    m.ncols()
                )));
            }
            if n == 0 {
                return Ok(Value::Scalar(1.0));
            }
            if !matrix_entries_finite(m) {
                return Err(ScriptError::type_err(
                    "det: matrix entries must be finite".to_string(),
                ));
            }
            if n == 1 {
                return Ok(Value::from_c64(m[[0, 0]]));
            }
            let (lu, sign) = lu_decompose(m);
            let d: C64 = sign * (0..n).map(|i| lu[[i, i]]).product::<C64>();
            if d.im.abs() < 1e-12 {
                Ok(Value::Scalar(d.re))
            } else {
                Ok(Value::Complex(d))
            }
        }
        Value::Scalar(n) => {
            if !n.is_finite() {
                return Err(ScriptError::type_err(
                    "det: matrix entries must be finite".to_string(),
                ));
            }
            Ok(Value::Scalar(*n))
        }
        Value::Complex(c) => {
            if !c.re.is_finite() || !c.im.is_finite() {
                return Err(ScriptError::type_err(
                    "det: matrix entries must be finite".to_string(),
                ));
            }
            Ok(exact_scalar_value(*c))
        }
        other => Err(ScriptError::type_err(format!(
            "det: expected matrix, got {}",
            other.type_name()
        ))),
    }
}

/// inv(M) — inverse of a square matrix via Gauss-Jordan elimination
pub(super) fn matrix_inv(m: &CMatrix) -> Result<CMatrix, String> {
    let n = m.nrows();
    if n != m.ncols() {
        return Err(format!(
            "inv: matrix must be square (got {}×{})",
            n,
            m.ncols()
        ));
    }
    if !matrix_entries_finite(m) {
        return Err("inv: matrix entries must be finite".to_string());
    }
    let scale = matrix_abs_scale(m);
    // Augmented [A | I]
    let mut aug: Array2<C64> = Array2::zeros((n, 2 * n));
    for i in 0..n {
        for j in 0..n {
            aug[[i, j]] = m[[i, j]];
        }
        aug[[i, n + i]] = Complex::new(1.0, 0.0);
    }
    for k in 0..n {
        // Pivot
        let mut max_idx = k;
        let mut max_val = aug[[k, k]].norm();
        for i in k + 1..n {
            let v = aug[[i, k]].norm();
            if v > max_val {
                max_val = v;
                max_idx = i;
            }
        }
        if max_idx != k {
            for j in 0..2 * n {
                let tmp = aug[[k, j]];
                aug[[k, j]] = aug[[max_idx, j]];
                aug[[max_idx, j]] = tmp;
            }
        }
        if pivot_is_singular(aug[[k, k]].norm(), scale, n) {
            return Err("inv: matrix is singular or nearly singular".to_string());
        }
        let pivot = aug[[k, k]];
        for j in 0..2 * n {
            aug[[k, j]] /= pivot;
        }
        for i in 0..n {
            if i != k {
                let factor = aug[[i, k]];
                for j in 0..2 * n {
                    let sub = factor * aug[[k, j]];
                    aug[[i, j]] -= sub;
                }
            }
        }
    }
    let mut result: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            result[[i, j]] = aug[[i, n + j]];
        }
    }
    Ok(result)
}

fn builtin_inv(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("inv", &args, 1)?;
    match &args[0] {
        Value::Matrix(m) => {
            let result = matrix_inv(m).map_err(|e| ScriptError::type_err(e))?;
            Ok(Value::Matrix(result.into()))
        }
        Value::Scalar(n) => {
            if !n.is_finite() {
                return Err(ScriptError::type_err(
                    "inv: matrix entries must be finite".to_string(),
                ));
            }
            if *n == 0.0 {
                return Err(ScriptError::type_err(
                    "inv: singular (scalar is zero)".to_string(),
                ));
            }
            Ok(Value::Scalar(1.0 / n))
        }
        Value::Complex(c) => {
            if !c.re.is_finite() || !c.im.is_finite() {
                return Err(ScriptError::type_err(
                    "inv: matrix entries must be finite".to_string(),
                ));
            }
            if c.norm() == 0.0 {
                return Err(ScriptError::type_err(
                    "inv: singular (scalar is zero)".to_string(),
                ));
            }
            Ok(Value::Complex(Complex::new(1.0, 0.0) / c))
        }
        other => Err(ScriptError::type_err(format!(
            "inv: expected matrix, got {}",
            other.type_name()
        ))),
    }
}

/// expm(M) — matrix exponential e^M via scaling-and-squaring with a degree-6 Padé approximant.
fn builtin_expm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("expm", &args, 1)?;
    let m = match &args[0] {
        Value::Matrix(m) => m.clone(),
        Value::Scalar(n) => {
            if !n.is_finite() {
                return Err(ScriptError::type_err(
                    "expm: matrix entries must be finite".to_string(),
                ));
            }
            return Ok(Value::Scalar(n.exp()));
        }
        Value::Complex(c) => {
            if !c.re.is_finite() || !c.im.is_finite() {
                return Err(ScriptError::type_err(
                    "expm: matrix entries must be finite".to_string(),
                ));
            }
            return Ok(Value::Complex(c.exp()));
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "expm: expected matrix, got {}",
                other.type_name()
            )))
        }
    };
    let n = m.nrows();
    if n != m.ncols() {
        return Err(ScriptError::type_err(format!(
            "expm: matrix must be square (got {}×{})",
            n,
            m.ncols()
        )));
    }
    if !matrix_entries_finite(&m) {
        return Err(ScriptError::type_err(
            "expm: matrix entries must be finite".to_string(),
        ));
    }
    let result = matrix_expm(&m).map_err(ScriptError::runtime)?;
    Ok(Value::Matrix(result.into()))
}

/// Compute e^A for a square complex matrix.
/// Uses scaling-and-squaring with a [6/6] Padé approximant.
/// Coefficients: c_k = m!(2m-k)! / ((2m)! k! (m-k)!) for m=6 — exact rational values.
/// The scaling threshold keeps ‖A/2^s‖₁ ≤ 0.537, inside the range where
/// this [6/6] approximant matches the closed forms locked in by the tests
/// (a plane rotation, a Jordan block, and the Moler–Van Loan matrix).
pub(super) fn matrix_expm(a: &CMatrix) -> Result<CMatrix, String> {
    let n = a.nrows();

    // 1-norm (largest column sum of absolute values)
    let norm1: f64 = (0..n)
        .map(|j| (0..n).map(|i| a[[i, j]].norm()).sum0())
        .fold(0.0_f64, f64::max);

    // Scale so ||A/2^s||_1 <= theta_6 (Higham 2008, Table A.1)
    let theta_6: f64 = 0.537_192_035_114_815_2;
    let s = if norm1 > theta_6 {
        ((norm1 / theta_6).log2().ceil() as i32).max(0)
    } else {
        0
    };
    let a_s: CMatrix = a.mapv(|c| c / (2.0_f64).powi(s));

    // [6/6] Padé coefficients c_k = 6!(12-k)! / (12! k! (6-k)!)
    let c0: f64 = 1.0; // 1
    let c1: f64 = 0.5; // 1/2
    let c2: f64 = 5.0 / 44.0; // 5/44
    let c3: f64 = 1.0 / 66.0; // 1/66
    let c4: f64 = 1.0 / 792.0; // 1/792
    let c5: f64 = 1.0 / 15840.0; // 1/15840
    let c6: f64 = 1.0 / 665280.0; // 1/665280

    let eye: CMatrix = Array2::eye(n);
    let a2 = a_s.dot(&a_s);
    let a4 = a2.dot(&a2);
    let a6 = a4.dot(&a2);

    // V = c0*I + c2*A² + c4*A⁴ + c6*A⁶  (even)
    let v =
        eye.mapv(|x: C64| x * c0) + a2.mapv(|x| x * c2) + a4.mapv(|x| x * c4) + a6.mapv(|x| x * c6);

    // U = A·(c1*I + c3*A² + c5*A⁴)  (odd, A factored out)
    let inner = eye.mapv(|x: C64| x * c1) + a2.mapv(|x| x * c3) + a4.mapv(|x| x * c5);
    let u = a_s.dot(&inner);

    // expm_s = (V - U)⁻¹ · (U + V)
    let num: CMatrix = &u + &v;
    let den: CMatrix = &v - &u;
    let den_inv = matrix_inv(&den).map_err(|_| {
        "expm: Padé denominator is singular; the matrix exponential could not be computed"
            .to_string()
    })?;
    let mut result = den_inv.dot(&num);

    // Undo scaling by repeated squaring
    for _ in 0..s {
        result = result.dot(&result.clone());
    }
    Ok(result)
}

/// linsolve(A, b) — solve the linear system A*x = b via Gaussian elimination
fn builtin_linsolve(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("linsolve", &args, 2)?;
    let (m, n) = match &args[0] {
        Value::Matrix(a) => {
            let (r, c) = a.dim();
            (r, c)
        }
        Value::SparseMatrix(sm) => (sm.rows, sm.cols),
        other => {
            return Err(ScriptError::type_err(format!(
                "linsolve: A must be a matrix, got {}",
                other.type_name()
            )))
        }
    };
    if m != n {
        return Err(ScriptError::type_err(format!(
            "linsolve: A must be square (got {m}×{n})"
        )));
    }
    // Same factor and the same column-vector rule as `\`.
    super::linsys::mldivide(args[0].clone(), args[1].clone()).map_err(ScriptError::type_err)
}

/// Square sparse `A \ b`. One column returns the same value as `spsolve`.
/// Several columns reuse one factor. An explicit one-row matrix is not a column.
pub(crate) fn sparse_square_mldivide(
    sm: &rustlab_core::SparseMat,
    b: &Value,
) -> Result<Value, String> {
    let n = sm.rows;
    let columns = sparse_rhs_columns(n, b)?;
    if let Some(solved) = super::sparse_auto::solve_triangular_in_place(sm, &columns) {
        return Ok(pack_solved(solved));
    }
    let factor =
        super::sparse_auto::factor(sm, super::sparse_auto::Mode::Auto, OrderingChoice::Auto)
            .map_err(|e| format!("mldivide: {e}"))?;
    solve_columns(&factor, &columns).map_err(|e| format!("mldivide: {e}"))
}

/// `A' \\ b` (`conj`) or `A.' \\ b` for a square sparse `A` without forming
/// the transpose, when `A` is triangular with a full diagonal. `None` when
/// the fused path does not apply (including a `b` of the wrong height);
/// the caller then transposes and solves as usual, which reports errors.
pub(crate) fn sparse_transposed_mldivide(
    sm: &rustlab_core::SparseMat,
    b: &Value,
    conj: bool,
) -> Option<Value> {
    let columns = sparse_rhs_columns(sm.rows, b).ok()?;
    super::sparse_auto::solve_transposed_triangular_in_place(sm, &columns, conj).map(pack_solved)
}

fn pack_solved(mut solved: Vec<CVector>) -> Value {
    if solved.len() == 1 {
        return solution_column(solved.pop().unwrap());
    }
    pack_sparse_columns(&solved)
}

/// Solve every column through one factor; one column is `n×1`.
pub(crate) fn solve_columns(
    factor: &super::sparse_auto::AutoFactor,
    columns: &[CVector],
) -> Result<Value, String> {
    let mut solved = Vec::with_capacity(columns.len());
    for col in columns {
        solved.push(factor.solve(col)?);
    }
    if solved.len() == 1 {
        return Ok(solution_column(solved.pop().unwrap()));
    }
    Ok(pack_sparse_columns(&solved))
}

pub(crate) fn sparse_rhs_columns(n: usize, b: &Value) -> Result<Vec<CVector>, String> {
    let rows_err = |rows: usize| {
        format!(
            "mldivide: A is {n}×{n} but b has {rows} rows\n  hint: a vector is a column; an explicit row has one row"
        )
    };
    match b {
        Value::Matrix(m) if m.nrows() == 1 && n != 1 => Err(rows_err(1)),
        Value::Matrix(m) if m.nrows() == n => {
            Ok((0..m.ncols()).map(|j| m.column(j).to_owned()).collect())
        }
        Value::Matrix(m) => Err(rows_err(m.nrows())),
        other => {
            let v = other.to_cvector()?;
            if v.len() != n {
                Err(rows_err(v.len()))
            } else {
                Ok(vec![v])
            }
        }
    }
}

fn pack_sparse_columns(cols: &[CVector]) -> Value {
    let n = cols[0].len();
    let p = cols.len();
    let real = cols.iter().all(|c| c.iter().all(|z| z.im == 0.0));
    if real {
        Value::real_matrix(ndarray::Array2::from_shape_fn((n, p), |(i, j)| {
            cols[j][i].re
        }))
    } else {
        Value::Matrix(ndarray::Array2::from_shape_fn((n, p), |(i, j)| cols[j][i]).into())
    }
}

// ─── factor(n) ────────────────────────────────────────────────────────────────

// ─── Special functions ────────────────────────────────────────────────────────

/// laguerre(n, alpha, x) — associated Laguerre polynomial L_n^alpha(x).
/// n must be a non-negative integer scalar; alpha is a real scalar.
/// x may be a scalar, vector, or matrix (element-wise).
/// Uses the 3-term recurrence:
///   L_0 = 1,  L_1 = 1 + alpha - x
///   L_{k+1} = ((2k+1+alpha-x)*L_k - (k+alpha)*L_{k-1}) / (k+1)
/// Complete elliptic integrals K(m) and E(m) for parameter m = k²
/// (the *parameter* convention — pass k² for modulus k), computed with
/// the arithmetic-geometric mean:
///
///   a₀ = 1, b₀ = √(1−m), c₀ = √m;  aₙ₊₁ = (aₙ+bₙ)/2, bₙ₊₁ = √(aₙbₙ),
///   cₙ₊₁ = (aₙ−bₙ)/2;  K = π/(2a∞),  E = K·(1 − Σ 2ⁿ⁻¹cₙ²)
///
/// (Abramowitz & Stegun §17.6.) Quadratic convergence — 12 iterations
/// is far past double-precision saturation on [0, 1).
fn ellipke_scalar(m: f64) -> Result<(f64, f64), String> {
    if !(0.0..=1.0).contains(&m) {
        return Err(format!(
            "ellipke: parameter m must be in [0, 1], got {m} (note: m = k² — pass the squared modulus)"
        ));
    }
    if m == 1.0 {
        // b₀ = 0 stalls the AGM (K diverges); the exact limit is
        // K(1) = ∞, E(1) = 1.
        return Ok((f64::INFINITY, 1.0));
    }
    let mut a = 1.0_f64;
    let mut b = (1.0 - m).sqrt();
    let c0 = m.sqrt();
    let mut s = 0.5 * c0 * c0;
    let mut pw = 1.0_f64;
    for _ in 0..12 {
        let an = 0.5 * (a + b);
        let bn = (a * b).sqrt();
        let cn = 0.5 * (a - b);
        s += pw * cn * cn;
        pw *= 2.0;
        a = an;
        b = bn;
    }
    let k = std::f64::consts::PI / (2.0 * a);
    let e = k * (1.0 - s);
    Ok((k, e))
}

/// ellipke(m) — elementwise over scalar/vector/matrix. Single output is
/// K; `[K, E] = ellipke(m)` returns both.
fn builtin_ellipke_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args("ellipke", &args, 1)?;

    // Map the input elementwise into (K, E) pairs, preserving shape.
    let pair = |m: f64| ellipke_scalar(m).map_err(ScriptError::type_err);
    let (k_val, e_val) = match &args[0] {
        Value::Scalar(m) => {
            let (k, e) = pair(*m)?;
            (Value::Scalar(k), Value::Scalar(e))
        }
        Value::Complex(c) => {
            // Mirror the other special functions: real part only.
            let (k, e) = pair(c.re)?;
            (Value::Scalar(k), Value::Scalar(e))
        }
        Value::Vector(v) => {
            let mut ks = Vec::with_capacity(v.len());
            let mut es = Vec::with_capacity(v.len());
            for c in v.iter() {
                let (k, e) = pair(c.re)?;
                ks.push(Complex::new(k, 0.0));
                es.push(Complex::new(e, 0.0));
            }
            (
                Value::Vector(Array1::from_vec(ks).into()),
                Value::Vector(Array1::from_vec(es).into()),
            )
        }
        Value::Matrix(m) => {
            let mut ks = (**m).clone();
            let mut es = (**m).clone();
            for (kc, ec) in ks.iter_mut().zip(es.iter_mut()) {
                let (k, e) = pair(kc.re)?;
                *kc = Complex::new(k, 0.0);
                *ec = Complex::new(e, 0.0);
            }
            (Value::Matrix(ks.into()), Value::Matrix(es.into()))
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "ellipke: m must be scalar/vector/matrix, got {}",
                other.type_name()
            )))
        }
    };

    if nargout >= 2 {
        Ok(Value::Tuple(vec![k_val, e_val]))
    } else {
        Ok(k_val)
    }
}

fn builtin_laguerre(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("laguerre", &args, 3)?;
    let n = args[0].to_scalar().map_err(|_| {
        ScriptError::type_err("laguerre: n must be a non-negative integer scalar".to_string())
    })?;
    let n = n.round() as i64;
    if n < 0 {
        return Err(ScriptError::type_err(
            "laguerre: n must be non-negative".to_string(),
        ));
    }
    let alpha = args[1]
        .to_scalar()
        .map_err(|_| ScriptError::type_err("laguerre: alpha must be a real scalar".to_string()))?;

    fn laguerre_scalar(n: i64, alpha: f64, x: f64) -> f64 {
        if n == 0 {
            return 1.0;
        }
        if n == 1 {
            return 1.0 + alpha - x;
        }
        let (mut lk_1, mut lk) = (1.0_f64, 1.0 + alpha - x);
        for k in 1..n {
            let next = ((2 * k + 1) as f64 + alpha - x) * lk - (k as f64 + alpha) * lk_1;
            let next = next / (k + 1) as f64;
            lk_1 = lk;
            lk = next;
        }
        lk
    }

    match &args[2] {
        Value::Scalar(x) => Ok(Value::Scalar(laguerre_scalar(n, alpha, *x))),
        Value::Complex(c) => Ok(Value::Scalar(laguerre_scalar(n, alpha, c.re))),
        Value::Vector(v) => {
            let result: CVector = v.mapv(|c| Complex::new(laguerre_scalar(n, alpha, c.re), 0.0));
            Ok(Value::Vector(result.into()))
        }
        Value::Matrix(m) => {
            let result: CMatrix = m.mapv(|c| Complex::new(laguerre_scalar(n, alpha, c.re), 0.0));
            Ok(Value::Matrix(result.into()))
        }
        other => Err(ScriptError::type_err(format!(
            "laguerre: x must be scalar/vector/matrix, got {}",
            other.type_name()
        ))),
    }
}

/// legendre(l, m, x) — associated Legendre polynomial P_l^m(x).
/// l, m must be non-negative integer scalars with 0 <= m <= l.
/// x may be a scalar, vector, or matrix (element-wise); typically |x| <= 1.
/// Uses Condon-Shortley phase convention. Recurrence:
///   P_m^m(x) = (-1)^m (2m-1)!! (1-x²)^(m/2)
///   P_{m+1}^m(x) = x (2m+1) P_m^m(x)
///   P_l^m(x) = ((2l-1) x P_{l-1}^m - (l+m-1) P_{l-2}^m) / (l-m)
fn builtin_legendre(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("legendre", &args, 3)?;
    let l = args[0]
        .to_scalar()
        .map_err(|_| {
            ScriptError::type_err("legendre: l must be a non-negative integer scalar".to_string())
        })?
        .round() as i64;
    let m = args[1]
        .to_scalar()
        .map_err(|_| ScriptError::type_err("legendre: m must be an integer scalar".to_string()))?
        .round() as i64;
    if l < 0 || m.abs() > l {
        return Err(ScriptError::type_err(format!(
            "legendre: require 0 <= l and |m| <= l (got l={}, m={})",
            l, m
        )));
    }

    fn legendre_scalar(l: i64, m: i64, x: f64) -> f64 {
        // Handle negative m via symmetry: P_l^{-m} = (-1)^m (l-m)!/(l+m)! P_l^m
        let (l_use, m_use, negate) = if m < 0 {
            let sign = if m % 2 == 0 { 1.0_f64 } else { -1.0_f64 };
            let m_pos = m.unsigned_abs() as i64;
            // factorial ratio (l-m_pos)!/(l+m_pos)!
            let mut ratio = 1.0_f64;
            for k in (l - m_pos + 1)..=(l + m_pos) {
                ratio /= k as f64;
            }
            (l, m_pos, sign * ratio)
        } else {
            (l, m, 1.0_f64)
        };

        // Seed: P_{m_use}^{m_use}.
        // For |x| > 1 the (1 - x^2) factor is negative; use |1 - x^2| so the
        // |x|>1 branch yields the real associated-Legendre magnitude (carrying
        // the same Condon-Shortley sign as the |x|<=1 case) instead of
        // collapsing the seed — and the whole function — to 0.
        let sin_th = (1.0 - x * x).abs().sqrt();
        let mut pmm = 1.0_f64;
        // (2k-1)!! * sin^m: build iteratively
        for k in 1..=m_use {
            pmm *= -(2 * k - 1) as f64 * sin_th;
        }

        if l_use == m_use {
            return negate * pmm;
        }

        // P_{m_use+1}^{m_use}
        let mut pmm1 = x * (2 * m_use + 1) as f64 * pmm;
        if l_use == m_use + 1 {
            return negate * pmm1;
        }

        // Recurrence up to l
        let mut pll = 0.0_f64;
        for ll in (m_use + 2)..=l_use {
            pll = ((2 * ll - 1) as f64 * x * pmm1 - (ll + m_use - 1) as f64 * pmm)
                / (ll - m_use) as f64;
            pmm = pmm1;
            pmm1 = pll;
        }
        negate * pll
    }

    match &args[2] {
        Value::Scalar(x) => Ok(Value::Scalar(legendre_scalar(l, m, *x))),
        Value::Complex(c) => Ok(Value::Scalar(legendre_scalar(l, m, c.re))),
        Value::Vector(v) => {
            let result: CVector = v.mapv(|c| Complex::new(legendre_scalar(l, m, c.re), 0.0));
            Ok(Value::Vector(result.into()))
        }
        Value::Matrix(mx) => {
            let result: CMatrix = mx.mapv(|c| Complex::new(legendre_scalar(l, m, c.re), 0.0));
            Ok(Value::Matrix(result.into()))
        }
        other => Err(ScriptError::type_err(format!(
            "legendre: x must be scalar/vector/matrix, got {}",
            other.type_name()
        ))),
    }
}

/// factor(n) — prime factorization of a positive integer.
/// Returns a real Vector of prime factors in ascending order (with repetition).
/// factor(12) → [2, 2, 3],  factor(17) → [17],  factor(1) → []
fn builtin_factor(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("factor", &args, 1)?;
    let n_f = match &args[0] {
        Value::Scalar(n) => *n,
        other => {
            return Err(ScriptError::type_err(format!(
                "factor: expected a positive integer scalar, got {}",
                other.type_name()
            )))
        }
    };
    if n_f <= 0.0 || n_f.fract() != 0.0 {
        return Err(ScriptError::type_err(format!(
            "factor: argument must be a positive integer, got {}",
            n_f
        )));
    }
    let mut n = n_f as u64;
    let mut factors: Vec<C64> = Vec::new();
    let mut d = 2u64;
    while d * d <= n {
        while n % d == 0 {
            factors.push(Complex::new(d as f64, 0.0));
            n /= d;
        }
        d += 1;
    }
    if n > 1 {
        factors.push(Complex::new(n as f64, 0.0));
    }
    Ok(Value::Vector(Array1::from_vec(factors).into()))
}

// ─── eig(M) ───────────────────────────────────────────────────────────────────

// The solver itself is `rustlab_core::dense_eig` (Hermitian tridiagonal QL,
// real double-shift QR, complex single-shift QR, all with Schur-form
// eigenvectors).

/// eig(M) — eigenvalues of a square matrix.
/// Returns a complex Vector of length n.
/// Nargout-aware dispatch for `eig`:
///   nargout == 1 (default): return an `N×1` column matrix of eigenvalues.
///   nargout >= 2: return `[V, D]` — V is the `N×N` matrix of eigenvectors
///                 (one per column), D is a diagonal `N×N` matrix of
///                 eigenvalues (matlab convention; `diag(D)` extracts the
///                 vector). The eigenvalues of `D(k, k)` correspond to
///                 column `V(:, k)`.
/// Optional output-form override for the eig family. `eig(_, "vector")` /
/// `eig(_, "matrix")` (matlab convention) lets callers force D's shape
/// independent of nargout. Without a flag, D defaults to a column vector
/// in 1-output context and a diagonal matrix in 2-output context (matlab).
#[derive(Clone, Copy, PartialEq)]
enum EigDShape {
    Vector,
    Matrix,
}

/// Strip a trailing `Value::Str("vector"|"matrix")` from `args` if present.
/// Returns `(flag, args_without_flag_slice)`. Errors on any other string.
fn parse_eig_d_shape<'a>(
    name: &str,
    args: &'a [Value],
) -> Result<(Option<EigDShape>, &'a [Value]), ScriptError> {
    if let Some(Value::Str(s)) = args.last() {
        let flag = match s.as_str() {
            "vector" => EigDShape::Vector,
            "matrix" => EigDShape::Matrix,
            other => {
                return Err(ScriptError::type_err(format!(
                    "{}: output-form flag must be \"vector\" or \"matrix\", got \"{}\"",
                    name, other
                )))
            }
        };
        Ok((Some(flag), &args[..args.len() - 1]))
    } else {
        Ok((None, args))
    }
}

/// Resolve eig's input(s) to the effective standard-form matrix:
/// - `eig(A)`: returns `A` after a square-shape check.
/// - `eig(A, B)` (generalized): returns `inv(B) · A`. Eigenvalues of this
///   product are the generalized eigenvalues of `A·v = λ·B·v`, and the
///   eigenvector matrix is unchanged. Requires B square, same size as A,
///   and invertible. SPD-aware Cholesky reduction is a future optimization;
///   QZ for non-SPD non-invertible cases is deferred.
fn eig_resolve_input(name: &str, args: &[Value]) -> Result<CMatrix, ScriptError> {
    let extract = |v: &Value, label: &str| -> Result<CMatrix, ScriptError> {
        match v {
            Value::Matrix(m) => {
                if m.nrows() != m.ncols() {
                    return Err(ScriptError::type_err(format!(
                        "{}: {} must be square (got {}×{})",
                        name,
                        label,
                        m.nrows(),
                        m.ncols()
                    )));
                }
                Ok((**m).clone())
            }
            Value::Scalar(s) => Ok(Array2::from_shape_fn((1, 1), |_| Complex::new(*s, 0.0))),
            other => Err(ScriptError::type_err(format!(
                "{}: {} must be a square matrix or scalar, got {}",
                name,
                label,
                other.type_name()
            ))),
        }
    };
    let a = extract(&args[0], "A")?;
    if args.len() == 1 {
        return Ok(a);
    }
    let b = extract(&args[1], "B")?;
    if a.nrows() != b.nrows() {
        return Err(ScriptError::type_err(format!(
            "{}: A and B must have the same size (got A: {}×{}, B: {}×{})",
            name,
            a.nrows(),
            a.ncols(),
            b.nrows(),
            b.ncols()
        )));
    }
    let inv_b = matrix_inv(&b).map_err(|e| {
        ScriptError::type_err(format!(
            "{}: B is singular or ill-conditioned ({}); the generalized \
             problem A·v = λ·B·v requires an invertible B",
            name, e
        ))
    })?;
    Ok(inv_b.dot(&a))
}

/// Compute eigenvalues (always) and eigenvectors (when `want_v`) of a square
/// dense complex matrix. One place that owns the Hessenberg-reduce + shifted
/// QR + inverse-iteration pipeline used by every `eig` entry point.
/// `name` is woven into error messages for context.
fn compute_eig_dense(
    name: &str,
    m: &CMatrix,
    want_v: bool,
) -> Result<(Vec<C64>, Option<CMatrix>), ScriptError> {
    if m.nrows() == 0 {
        return Err(ScriptError::type_err(format!(
            "{}: matrix must be non-empty",
            name
        )));
    }
    rustlab_core::dense_eig::eig(m, want_v).map_err(|e| {
        ScriptError::runtime(format!(
            "{}: {}",
            name,
            e.to_string().trim_start_matches("eig: ")
        ))
    })
}

/// Wrap an eigenvalue list as `Value::Matrix`, either an `N×1` column or an
/// `N×N` diagonal matrix. The flag overrides the default shape; otherwise
/// `default_diag` (set by the caller per its nargout context) decides.
fn eigenvalues_to_value(vals: &[C64], flag: Option<EigDShape>, default_diag: bool) -> Value {
    let want_diag = match flag {
        Some(EigDShape::Matrix) => true,
        Some(EigDShape::Vector) => false,
        None => default_diag,
    };
    let n = vals.len();
    let zero = Complex::new(0.0, 0.0);
    if want_diag {
        Value::Matrix(
            Array2::from_shape_fn((n, n), |(i, j)| if i == j { vals[i] } else { zero }).into(),
        )
    } else {
        Value::Matrix(Array2::from_shape_fn((n, 1), |(i, _)| vals[i]).into())
    }
}

fn builtin_eig_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("eig", &args, 1, 3)?;
    let (flag, rest) = parse_eig_d_shape("eig", &args)?;
    if rest.is_empty() {
        return Err(ScriptError::type_err(
            "eig: missing matrix argument".to_string(),
        ));
    }
    let m = eig_resolve_input("eig", rest)?;
    let want_v = nargout >= 2;
    // Default D shape: matrix when destructured to [V, D] (matlab), vector
    // for the bare `e = eig(A)` form. The flag overrides.
    let default_diag = want_v;
    let (vals, v_opt) = compute_eig_dense("eig", &m, want_v)?;
    let d = eigenvalues_to_value(&vals, flag, default_diag);
    match v_opt {
        Some(v_mat) => Ok(Value::Tuple(vec![Value::Matrix(v_mat.into()), d])),
        None => Ok(d),
    }
}

/// `eigs(A, n)` / `eigs(A, n, which)` / `eigs(A, B, n)` / `eigs(A, B, n, which)`
///
/// Sparse partial eigensolver. Returns the `n` eigenvalues selected by
/// `which` (`"sm"` smallest-magnitude, default; `"lm"` largest-magnitude)
/// of the standard problem `A x = λ x` or, when `B` is supplied, the
/// generalized problem `A x = λ B x` (with `B` Hermitian positive
/// definite).
///
/// Returns `[V, D]` where `V` is a dense `n_rows × n` matrix of
/// eigenvectors (one column per eigenvalue) and `D` is a length-`n`
/// vector of eigenvalues — same shape convention as MATLAB / Octave's
/// `eigs` and consistent with the dense `eig`.
fn builtin_eigs(args: Vec<Value>) -> Result<Value, ScriptError> {
    use rustlab_core::sparse_eig::{eigs as core_eigs, eigs_gen as core_eigs_gen, Which};

    check_args_range("eigs", &args, 2, 4)?;

    // Decide between standard `eigs(A, n[, which])` and generalized
    // `eigs(A, B, n[, which])` based on the second argument's type.
    let (a, b_opt, n_arg_idx) = match &args[1] {
        Value::SparseMatrix(b) => (
            // generalized form: A and B both sparse
            unwrap_sparse(&args[0], "eigs", "A")?,
            Some(b),
            2,
        ),
        Value::Matrix(_) => {
            return Err(ScriptError::type_err(
                "eigs: matrix arguments must be sparse — call sparse(A) first".into(),
            ));
        }
        _ => (unwrap_sparse(&args[0], "eigs", "A")?, None, 1),
    };

    if args.len() <= n_arg_idx {
        return Err(ScriptError::type_err(
            "eigs: missing required argument `n` (number of eigenvalues)".into(),
        ));
    }
    let n = args[n_arg_idx]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("eigs: n: {e}")))?;

    let which = if args.len() > n_arg_idx + 1 {
        match &args[n_arg_idx + 1] {
            Value::Str(s) => Which::from_str(s.as_str())
                .map_err(|e| ScriptError::type_err(format!("eigs: {e}")))?,
            other => {
                return Err(ScriptError::type_err(format!(
                    "eigs: which must be a string (\"sm\"|\"lm\"), got {}",
                    other.type_name()
                )));
            }
        }
    } else {
        Which::SmallestMagnitude
    };

    let result = match b_opt {
        Some(b) => core_eigs_gen(a, b, n, which, None)
            .map_err(|e| ScriptError::type_err(format!("eigs: {e}")))?,
        None => {
            core_eigs(a, n, which, None).map_err(|e| ScriptError::type_err(format!("eigs: {e}")))?
        }
    };

    Ok(Value::Tuple(vec![
        Value::Matrix(result.vectors.into()),
        Value::Vector(result.values.into()),
    ]))
}

fn unwrap_sparse<'a>(
    value: &'a Value,
    fn_name: &str,
    arg_name: &str,
) -> Result<&'a SparseMat, ScriptError> {
    match value {
        Value::SparseMatrix(sm) => Ok(sm),
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: {arg_name} must be a sparse matrix, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_whos_file(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("whos", &args, 1)?;
    let path = arg_str(&args[0])?;

    if !path.ends_with(".npz") {
        return Err(ScriptError::type_err(
            "whos: only .npz files are supported (e.g. whos(\"data.npz\"))".to_string(),
        ));
    }

    use std::io::Read;
    use zip::ZipArchive;

    let path = crate::path_jail::check_path(&path).map_err(ScriptError::runtime)?;
    let file = std::fs::File::open(&path).map_err(|e| ScriptError::runtime(e.to_string()))?;
    let mut zip = ZipArchive::new(file).map_err(|e| ScriptError::runtime(e.to_string()))?;

    super::output::script_println(&format!("\n  {:<20} {:<10} {}", "Name", "Type", "Size"));
    super::output::script_println(&format!("  {}", "─".repeat(44)));

    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| ScriptError::runtime(e.to_string()))?;
        let raw_name = entry
            .name()
            .map_err(|e| ScriptError::runtime(e.to_string()))?
            .into_owned();
        let name = raw_name.trim_end_matches(".npy");

        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| ScriptError::runtime(e.to_string()))?;

        let info = if buf.len() >= 10 && &buf[0..6] == b"\x93NUMPY" {
            let hlen = u16::from_le_bytes([buf[8], buf[9]]) as usize;
            if buf.len() >= 10 + hlen {
                if let Ok(header) = std::str::from_utf8(&buf[10..10 + hlen]) {
                    let dtype = if header.contains("<c16") || header.contains(">c16") {
                        "complex"
                    } else {
                        "real"
                    };
                    let size = match parse_npy_shape(header) {
                        Ok(s) => s
                            .iter()
                            .map(|d| d.to_string())
                            .collect::<Vec<_>>()
                            .join("×"),
                        Err(_) => "?".to_string(),
                    };
                    (dtype.to_string(), size)
                } else {
                    ("?".to_string(), "?".to_string())
                }
            } else {
                ("?".to_string(), "?".to_string())
            }
        } else {
            ("?".to_string(), "?".to_string())
        };

        super::output::script_println(&format!("  {:<20} {:<10} {}", name, info.0, info.1));
    }
    super::output::script_println("");
    Ok(Value::None)
}

// ─── Struct construction and inspection ───────────────────────────────────────

fn builtin_struct(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() % 2 != 0 {
        return Err(ScriptError::runtime(
            "struct() requires an even number of arguments: (field, value, ...)".to_string(),
        ));
    }
    let mut fields = HashMap::new();
    let mut iter = args.into_iter();
    while let (Some(key), Some(val)) = (iter.next(), iter.next()) {
        let name = key.to_str().map_err(|e| ScriptError::runtime(e))?;
        fields.insert(name, val);
    }
    Ok(Value::Struct(fields))
}

// ─── Output builtins ──────────────────────────────────────────────────────────

fn builtin_disp(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("disp", &args, 1)?;
    // Respect the active `format` mode (MATLAB). Falls back to Short when
    // no evaluator has installed one (library callers).
    let nf = super::value::active_number_format();
    super::output::script_println(&args[0].format_display(nf));
    Ok(Value::None)
}

fn builtin_fprintf(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(
            "fprintf: expected a format string".to_string(),
        ));
    }
    let fmt = arg_str(&args[0])?;
    let output = apply_format(&fmt, &args[1..]).map_err(|e| ScriptError::runtime(e))?;
    super::output::script_print(&output);
    Ok(Value::None)
}

fn builtin_sprintf(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(
            "sprintf: expected a format string".to_string(),
        ));
    }
    let fmt = arg_str(&args[0])?;
    let output = apply_format(&fmt, &args[1..]).map_err(|e| ScriptError::runtime(e))?;
    Ok(Value::Str(output))
}

fn builtin_commas(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 2 {
        return Err(ScriptError::runtime(
            "commas: expected commas(x) or commas(x, precision)".to_string(),
        ));
    }
    let n = args[0]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("commas: {}", e)))?;
    let s = if args.len() == 2 {
        let p = args[1]
            .to_scalar()
            .map_err(|e| ScriptError::type_err(format!("commas: {}", e)))? as usize;
        insert_commas(&format!("{:.prec$}", n, prec = p))
    } else {
        // Integer if no fractional part, otherwise default float display
        if n.fract() == 0.0 && n.abs() < i64::MAX as f64 {
            insert_commas(&format!("{}", n as i64))
        } else {
            insert_commas(&format!("{}", n))
        }
    };
    Ok(Value::Str(s))
}

/// Normalise Rust's `{:e}` exponent to C-style `e+XX` / `e-XX`.
/// e.g. `1.23e4` → `1.23e+04`,  `1e-3` → `1.00e-03`
fn normalise_exp(s: &str) -> String {
    if let Some(e_pos) = s.find('e') {
        let mantissa = &s[..e_pos];
        let exp_str = &s[e_pos + 1..];
        let (sign, digits) = if exp_str.starts_with('-') {
            ("-", &exp_str[1..])
        } else if exp_str.starts_with('+') {
            ("+", &exp_str[1..])
        } else {
            ("+", exp_str)
        };
        // Ensure at least 2 exponent digits
        let exp_num: i32 = digits.parse().unwrap_or(0);
        format!("{}e{}{:02}", mantissa, sign, exp_num)
    } else {
        s.to_string()
    }
}

/// Apply a C-style format string with the given argument slice.
///
/// Specifiers: `%d` `%i` `%u` `%o` `%x` `%X` `%f` `%e` `%E` `%g` `%G` `%c` `%s` `%%`.
/// Flags: `-` `+` ` ` `0` `#` and the rustlab `,` thousands-separator extension.
/// `*` reads the width or precision from the next argument. Array arguments
/// are not recycled — one scalar or string per specifier.
pub fn apply_format(fmt: &str, args: &[Value]) -> Result<String, String> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut result = String::new();
    let mut i = 0;
    let mut arg_idx = 0;

    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            let escaped = match chars[i + 1] {
                'n' => Some('\n'),
                't' => Some('\t'),
                'r' => Some('\r'),
                'b' => Some('\u{0008}'),
                'f' => Some('\u{000c}'),
                '\\' => Some('\\'),
                _ => None,
            };
            if let Some(ch) = escaped {
                result.push(ch);
                i += 2;
                continue;
            }
            // Unknown escape: keep the backslash and let the next
            // iteration emit the following character.
            result.push(chars[i]);
            i += 1;
            continue;
        }

        if chars[i] != '%' {
            result.push(chars[i]);
            i += 1;
            continue;
        }

        i += 1;
        if i >= chars.len() {
            return Err("fprintf: trailing '%'".to_string());
        }
        if chars[i] == '%' {
            result.push('%');
            i += 1;
            continue;
        }

        let mut left = false;
        let mut plus = false;
        let mut space = false;
        let mut zero = false;
        let mut hash = false;
        let mut commas = false;
        while i < chars.len() && "-+ 0#,".contains(chars[i]) {
            match chars[i] {
                '-' => left = true,
                '+' => plus = true,
                ' ' => space = true,
                '0' => zero = true,
                '#' => hash = true,
                ',' => commas = true,
                _ => {}
            }
            i += 1;
        }
        if plus {
            space = false;
        }
        if left {
            zero = false;
        }

        let mut width: usize = 0;
        if i < chars.len() && chars[i] == '*' {
            let w = fmt_take_scalar(args, &mut arg_idx, "width")? as i64;
            if w < 0 {
                left = true;
                zero = false;
                width = w.unsigned_abs() as usize;
            } else {
                width = w as usize;
            }
            i += 1;
        } else {
            while i < chars.len() && chars[i].is_ascii_digit() {
                width = width
                    .saturating_mul(10)
                    .saturating_add((chars[i] as u8 - b'0') as usize);
                i += 1;
            }
        }

        let mut prec: usize = 6;
        let mut prec_set = false;
        if i < chars.len() && chars[i] == '.' {
            i += 1;
            prec_set = true;
            prec = 0;
            if i < chars.len() && chars[i] == '*' {
                let p = fmt_take_scalar(args, &mut arg_idx, "precision")? as i64;
                if p < 0 {
                    prec_set = false;
                    prec = 6;
                } else {
                    prec = p as usize;
                }
                i += 1;
            } else {
                while i < chars.len() && chars[i].is_ascii_digit() {
                    prec = prec
                        .saturating_mul(10)
                        .saturating_add((chars[i] as u8 - b'0') as usize);
                    i += 1;
                }
            }
        }

        if i >= chars.len() {
            return Err("fprintf: incomplete format specifier".to_string());
        }
        let spec = chars[i];
        i += 1;

        let piece = match spec {
            'd' | 'i' => {
                let wide = fmt_take_i128(args, &mut arg_idx, &format!("%{spec}"))?;
                // uint64 above i64::MAX: print every digit. A double cannot.
                if wide > i64::MAX as i128 {
                    let digits = fmt_integer_digits(wide as u64, prec_set, prec);
                    let digits = if commas {
                        insert_commas(&digits)
                    } else {
                        digits
                    };
                    result.push_str(&fmt_pad(
                        fmt_sign(false, plus, space),
                        &digits,
                        width,
                        left,
                        zero && !prec_set,
                    ));
                    continue;
                }
                let n = wide as i64;
                let digits = fmt_integer_digits(n.unsigned_abs(), prec_set, prec);
                let digits = if commas {
                    insert_commas(&digits)
                } else {
                    digits
                };
                fmt_pad(
                    fmt_sign(n < 0, plus, space),
                    &digits,
                    width,
                    left,
                    zero && !prec_set,
                )
            }
            'u' | 'o' | 'x' | 'X' => {
                let wide = fmt_take_i128(args, &mut arg_idx, &format!("%{spec}"))?;
                // Negative values wrap like `i64 as u64`. uint64 above
                // i64::MAX keeps the whole value.
                let abs = if wide < 0 {
                    wide as i64 as u64
                } else {
                    wide as u64
                };
                let digits = if spec == 'o' {
                    fmt_octal_digits(abs, prec_set, prec, hash)
                } else if spec == 'u' {
                    fmt_integer_digits(abs, prec_set, prec)
                } else {
                    let raw = if spec == 'X' {
                        format!("{abs:X}")
                    } else {
                        format!("{abs:x}")
                    };
                    if prec_set && prec == 0 && abs == 0 {
                        String::new()
                    } else if prec_set {
                        fmt_min_digits(&raw, prec)
                    } else {
                        raw
                    }
                };
                let digits = if commas && spec == 'u' {
                    insert_commas(&digits)
                } else {
                    digits
                };
                let prefix = if (spec == 'x' || spec == 'X') && hash && abs != 0 {
                    if spec == 'X' {
                        "0X"
                    } else {
                        "0x"
                    }
                } else {
                    ""
                };
                fmt_pad(prefix, &digits, width, left, zero && !prec_set)
            }
            'f' | 'e' | 'E' | 'g' | 'G' => {
                let n = fmt_take_scalar(args, &mut arg_idx, &format!("%{spec}"))?;
                if let Some(tok) = fmt_nonfinite(n, plus, space) {
                    fmt_pad("", &tok, width, left, false)
                } else {
                    let prec_use = if spec == 'g' || spec == 'G' {
                        if prec_set {
                            prec.max(1)
                        } else {
                            6
                        }
                    } else if prec_set {
                        prec
                    } else {
                        6
                    };
                    let mag = n.abs();
                    let mut body = match spec {
                        'f' => fmt_fixed(mag, prec_use, hash),
                        'e' => fmt_scientific(mag, prec_use, hash, false),
                        'E' => fmt_scientific(mag, prec_use, hash, true),
                        'g' => fmt_general(mag, prec_use, hash, false),
                        'G' => fmt_general(mag, prec_use, hash, true),
                        _ => unreachable!(),
                    };
                    if commas {
                        body = insert_commas(&body);
                    }
                    fmt_pad(
                        fmt_sign(n.is_sign_negative(), plus, space),
                        &body,
                        width,
                        left,
                        zero,
                    )
                }
            }
            'c' => {
                let n = fmt_take_scalar(args, &mut arg_idx, "%c")? as i64;
                let ch = (n >= 0)
                    .then(|| char::from_u32(n as u32))
                    .flatten()
                    .ok_or_else(|| format!("fprintf %c: invalid code point {n}"))?;
                fmt_pad("", &ch.to_string(), width, left, false)
            }
            's' => {
                let s = fmt_take_str(args, &mut arg_idx)?;
                let body = if prec_set {
                    s.chars().take(prec).collect::<String>()
                } else {
                    s
                };
                fmt_pad("", &body, width, left, false)
            }
            other => return Err(format!("fprintf: unknown specifier '%{other}'")),
        };
        result.push_str(&piece);
    }
    Ok(result)
}

/// Integer conversion for `%d` / `%u` / `%x` / `%o`.
///
/// An `Int` keeps its `i128` bits. A double still goes through `f64 as i64`
/// (saturating), which is what those specifiers did before integer types.
fn fmt_take_i128(args: &[Value], arg_idx: &mut usize, what: &str) -> Result<i128, String> {
    let arg = args.get(*arg_idx).ok_or_else(|| {
        format!(
            "fprintf: not enough arguments (need arg {} for {what})",
            *arg_idx + 1
        )
    })?;
    *arg_idx += 1;
    match arg {
        Value::Int { data, .. } => Ok(*data),
        other => {
            let n = other
                .to_scalar()
                .map_err(|e| format!("fprintf {what}: {e}"))?;
            Ok(n as i64 as i128)
        }
    }
}

fn fmt_take_scalar(args: &[Value], arg_idx: &mut usize, what: &str) -> Result<f64, String> {
    let arg = args.get(*arg_idx).ok_or_else(|| {
        format!(
            "fprintf: not enough arguments (need arg {} for {what})",
            *arg_idx + 1
        )
    })?;
    *arg_idx += 1;
    arg.to_scalar().map_err(|e| format!("fprintf {what}: {e}"))
}

fn fmt_take_str(args: &[Value], arg_idx: &mut usize) -> Result<String, String> {
    let arg = args.get(*arg_idx).ok_or_else(|| {
        format!(
            "fprintf: not enough arguments (need arg {} for '%s')",
            *arg_idx + 1
        )
    })?;
    *arg_idx += 1;
    arg.to_str().map_err(|e| format!("fprintf %s: {e}"))
}

fn fmt_pad(sign: &str, body: &str, width: usize, left: bool, zero: bool) -> String {
    let total = sign.chars().count() + body.chars().count();
    if width <= total {
        return format!("{sign}{body}");
    }
    let pad_str = if zero && !left { "0" } else { " " }.repeat(width - total);
    if left {
        format!("{sign}{body}{pad_str}")
    } else if zero {
        format!("{sign}{pad_str}{body}")
    } else {
        format!("{pad_str}{sign}{body}")
    }
}

fn fmt_sign(neg: bool, plus: bool, space: bool) -> &'static str {
    if neg {
        "-"
    } else if plus {
        "+"
    } else if space {
        " "
    } else {
        ""
    }
}

fn fmt_min_digits(digits: &str, prec: usize) -> String {
    if digits.len() >= prec {
        digits.to_string()
    } else {
        format!("{:0>width$}", digits, width = prec)
    }
}

fn fmt_integer_digits(abs: u64, prec_set: bool, prec: usize) -> String {
    if prec_set && prec == 0 && abs == 0 {
        return String::new();
    }
    let digits = abs.to_string();
    if prec_set {
        fmt_min_digits(&digits, prec)
    } else {
        digits
    }
}

fn fmt_octal_digits(abs: u64, prec_set: bool, prec: usize, hash: bool) -> String {
    let mut digits = if prec_set && prec == 0 && abs == 0 {
        String::new()
    } else {
        let raw = format!("{abs:o}");
        if prec_set {
            fmt_min_digits(&raw, prec)
        } else {
            raw
        }
    };
    if hash && (digits.is_empty() || !digits.starts_with('0')) {
        digits.insert(0, '0');
    }
    digits
}

/// Exponent in `d.ddd e±exp` once `mag` is rounded to `prec` significant digits.
fn decimal_exponent(mag: f64, prec: usize) -> i32 {
    let prec = prec.max(1);
    let s = format!("{mag:.p$e}", p = prec - 1);
    let exp_str = &s[s.rfind('e').expect("scientific format") + 1..];
    exp_str.parse().unwrap_or(0)
}

fn fmt_trim_zeros(s: &str) -> String {
    let (mant, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    };
    let mant = mant.trim_end_matches('0').trim_end_matches('.');
    format!("{mant}{exp}")
}

fn fmt_ensure_dot_before_exp(s: &mut String) {
    if s.contains('.') {
        return;
    }
    if let Some(p) = s.find(['e', 'E']) {
        s.insert(p, '.');
    } else {
        s.push('.');
    }
}

fn fmt_nonfinite(n: f64, plus: bool, space: bool) -> Option<String> {
    if n.is_nan() {
        return Some("NaN".to_string());
    }
    if n.is_infinite() {
        let mut s = String::new();
        if n.is_sign_negative() {
            s.push('-');
        } else if plus {
            s.push('+');
        } else if space {
            s.push(' ');
        }
        s.push_str("Inf");
        return Some(s);
    }
    None
}

fn fmt_fixed(mag: f64, prec: usize, hash: bool) -> String {
    let mut body = format!("{mag:.prec$}");
    if hash && !body.contains('.') {
        body.push('.');
    }
    body
}

fn fmt_scientific(mag: f64, prec: usize, hash: bool, upper: bool) -> String {
    let mut body = format!("{mag:.prec$e}");
    if hash {
        fmt_ensure_dot_before_exp(&mut body);
    }
    body = normalise_exp(&body);
    if upper {
        body = body.replace('e', "E");
    }
    body
}

/// `%g` / `%G`: `prec` is significant digits (0 is treated as 1).
pub(crate) fn fmt_general(mag: f64, prec: usize, hash: bool, upper: bool) -> String {
    let prec = prec.max(1);
    if mag == 0.0 {
        return if hash {
            if prec == 1 {
                "0.".to_string()
            } else {
                format!("0.{}", "0".repeat(prec - 1))
            }
        } else {
            "0".to_string()
        };
    }
    // Exponent of the value after rounding to `prec` significant digits.
    // `log10` sits on the wrong side of an exact power of ten (1e-4),
    // which would pick scientific form for a number `%g` prints fixed.
    let exp = decimal_exponent(mag, prec);
    if exp < -4 || exp >= prec as i32 {
        let body = fmt_scientific(mag, prec - 1, hash, upper);
        return if hash { body } else { fmt_trim_zeros(&body) };
    }
    let fprec = (prec as i32 - exp - 1).max(0) as usize;
    let body = fmt_fixed(mag, fprec, false);
    // Fixed-form rounding can spill into an extra integer digit
    // (999.6 printed with 3 significant digits). Fractions always
    // have a leading "0", which is not that spill.
    let int_digits = body.split('.').next().map(str::len).unwrap_or(0);
    if exp >= 0 && int_digits > (exp + 1) as usize {
        let body = fmt_scientific(mag, prec - 1, hash, upper);
        return if hash { body } else { fmt_trim_zeros(&body) };
    }
    if hash {
        fmt_fixed(mag, fprec, true)
    } else {
        fmt_trim_zeros(&body)
    }
}

// ─── Aggregate builtins ───────────────────────────────────────────────────────

fn builtin_all(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("all", &args, 1)?;
    all_any("all", &args[0], true)
}

fn builtin_any(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("any", &args, 1)?;
    all_any("any", &args[0], false)
}

/// `all` (`every = true`) or `any`. A scalar or a vector (a 1×N row or an
/// N×1 column included) gives one bool. A wider matrix or logical array
/// reduces down each column to a `1×cols` logical row, as in MATLAB.
fn all_any(name: &str, v: &Value, every: bool) -> Result<Value, ScriptError> {
    let fold = |mut bits: Box<dyn Iterator<Item = bool> + '_>| {
        if every {
            bits.all(|b| b)
        } else {
            bits.any(|b| b)
        }
    };
    let nz = |c: &C64| c.re != 0.0 || c.im != 0.0;
    let per_column = |rows: usize, cols: usize, bit: &dyn Fn(usize, usize) -> bool| {
        let flags: Vec<bool> = (0..cols)
            .map(|c| fold(Box::new((0..rows).map(|r| bit(r, c)))))
            .collect();
        rustlab_core::LogicalArray::row(flags)
            .map(Value::Logical)
            .map_err(|e| ScriptError::runtime(e.to_string()))
    };
    match v {
        Value::Bool(b) => Ok(Value::Bool(*b)),
        Value::Scalar(n) => Ok(Value::Bool(*n != 0.0)),
        Value::Vector(x) => Ok(Value::Bool(fold(Box::new(x.iter().map(nz))))),
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            Ok(Value::Bool(fold(Box::new(m.iter().map(nz)))))
        }
        Value::Matrix(m) => per_column(m.nrows(), m.ncols(), &|r, c| nz(&m[[r, c]])),
        Value::Logical(a) if a.rows() <= 1 || a.cols() <= 1 => Ok(Value::Bool(fold(Box::new(
            a.as_slice().iter().map(|&b| b != 0),
        )))),
        Value::Logical(a) => per_column(a.rows(), a.cols(), &|r, c| a.get(r, c).unwrap_or(false)),
        other => Err(ScriptError::type_err(format!(
            "{name}: expected a scalar, vector, matrix, or logical array, got {}",
            other.type_name()
        ))),
    }
}

// ─── rank() and roots() ───────────────────────────────────────────────────────

fn builtin_rank(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rank", &args, 1)?;
    let m = match &args[0] {
        Value::Matrix(m) => m.clone(),
        // A scalar / vector has rank 1 unless it is the zero scalar / zero
        // vector. Any nonzero finite entry counts: an absolute cutoff of
        // 1e-12 reported `rank(1e-20)` as 0.
        Value::Scalar(s) => {
            if !s.is_finite() {
                return Err(ScriptError::runtime(
                    "rank: entries must be finite".to_string(),
                ));
            }
            return Ok(Value::Scalar(if *s == 0.0 { 0.0 } else { 1.0 }));
        }
        Value::Complex(c) => {
            if !c.re.is_finite() || !c.im.is_finite() {
                return Err(ScriptError::runtime(
                    "rank: entries must be finite".to_string(),
                ));
            }
            return Ok(Value::Scalar(if c.norm() == 0.0 { 0.0 } else { 1.0 }));
        }
        Value::Vector(v) if !v.is_empty() => {
            if v.iter().any(|c| !c.re.is_finite() || !c.im.is_finite()) {
                return Err(ScriptError::runtime(
                    "rank: entries must be finite".to_string(),
                ));
            }
            let mx = v.iter().map(|c| c.norm()).fold(0.0_f64, f64::max);
            return Ok(Value::Scalar(if mx > 0.0 { 1.0 } else { 0.0 }));
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "rank: expected matrix, got {}",
                other.type_name()
            )))
        }
    };
    if m.nrows() == 0 || m.ncols() == 0 {
        return Ok(Value::Scalar(0.0));
    }

    // Singular values from the same SVD as `svd` / `pinv`. The previous
    // path took `|λ(AᴴA)|^{1/2}`, which squares the condition number and
    // turns a roundoff-negative eigenvalue into a spurious singular value,
    // and compared them with `sqrt(eps)` — about 1e8 times MATLAB's
    // tolerance — so a singular value of `1e-10` was dropped.
    let (_, sigma, _) = svd_full(&m)?;
    let max_sv = sigma.first().copied().unwrap_or(0.0);
    // MATLAB / NumPy: max(size(A)) * eps * σ_max.
    let tol = (m.nrows().max(m.ncols()) as f64) * f64::EPSILON * max_sv;
    let r = sigma.iter().filter(|&&s| s > tol).count();
    Ok(Value::Scalar(r as f64))
}

fn builtin_roots(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("roots", &args, 1)?;
    let coeffs = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;

    // Strip leading near-zero coefficients
    let first = match coeffs.iter().position(|c| c.norm() > 1e-15) {
        Some(i) => i,
        None => return Ok(Value::Vector(Array1::zeros(0).into())),
    };
    let p: Vec<C64> = coeffs.iter().skip(first).cloned().collect();

    let deg = p.len().saturating_sub(1);
    if deg == 0 {
        return Ok(Value::Vector(Array1::zeros(0).into()));
    }
    if deg == 1 {
        // a*x + b = 0  →  x = -b/a
        return Ok(Value::Vector(Array1::from_vec(vec![-p[1] / p[0]]).into()));
    }

    // Build Frobenius companion matrix (deg × deg)
    let lead = p[0];
    let mut comp: CMatrix = Array2::zeros((deg, deg));
    // First row: -p[1..] / lead
    for j in 0..deg {
        comp[[0, j]] = -p[j + 1] / lead;
    }
    // Sub-diagonal of ones
    for i in 1..deg {
        comp[[i, i - 1]] = Complex::new(1.0, 0.0);
    }

    let rs = rustlab_core::dense_eig::eigenvalues(&comp)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(Value::Vector(Array1::from_vec(rs).into()))
}

/// Monic polynomial coefficients from roots (MATLAB `poly`).
///
/// Expands ∏(λ − rⱼ) by the MATLAB recursion
/// `p(2:j+1) = p(2:j+1) − rⱼ·p(1:j)` with `p(1) = 1`. Highest power first.
/// Empty root list → coefficient `1` (the constant monic polynomial).
fn poly_coeffs_from_roots(roots: &[C64]) -> Vec<C64> {
    let n = roots.len();
    let mut p = vec![C64::new(0.0, 0.0); n + 1];
    p[0] = C64::new(1.0, 0.0);
    for (j, &zj) in roots.iter().enumerate() {
        // p(2:j+1) -= zj * p(1:j)  — walk high→low so each update uses the
        // already-written previous coefficient (MATLAB column indexing).
        for k in (0..=j).rev() {
            let pk = p[k];
            p[k + 1] -= zj * pk;
        }
    }
    p
}

/// Pack monic coefficients as a real vector when every imag part is negligible
/// (MATLAB returns real coeffs for real roots and conjugate-closed sets).
fn poly_pack_coeffs(coeffs: &[C64]) -> Value {
    if coeffs.len() == 1 {
        let z = coeffs[0];
        if z.im.abs() <= 100.0 * f64::EPSILON * (1.0 + z.re.abs()) {
            return Value::Scalar(z.re);
        }
        return Value::Complex(z);
    }
    let scale = coeffs.iter().map(|z| z.norm()).fold(1.0_f64, f64::max);
    let tol = (coeffs.len() as f64) * 100.0 * f64::EPSILON * scale;
    let real = coeffs.iter().all(|z| z.im.abs() <= tol);
    if real {
        Value::real_vector(Array1::from_iter(coeffs.iter().map(|z| z.re)))
    } else {
        Value::Vector(Array1::from_iter(coeffs.iter().copied()).into())
    }
}

fn poly_reject_nonfinite(name: &str, z: C64) -> Result<(), ScriptError> {
    if !z.re.is_finite() || !z.im.is_finite() {
        return Err(ScriptError::type_err(format!(
            "{name}: input must be finite (got Inf or NaN)"
        )));
    }
    Ok(())
}

/// `poly(r)` — monic coefficients from roots; `poly(A)` — characteristic
/// polynomial `det(λI − A)` via eigenvalues (MATLAB algorithm).
fn builtin_poly(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("poly", &args, 1)?;
    match &args[0] {
        Value::Vector(v) => {
            if v.is_empty() {
                return Ok(Value::Scalar(1.0));
            }
            let roots: Vec<C64> = v.iter().copied().collect();
            for &z in &roots {
                poly_reject_nonfinite("poly", z)?;
            }
            Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&roots)))
        }
        Value::Scalar(s) => {
            let z = C64::new(*s, 0.0);
            poly_reject_nonfinite("poly", z)?;
            Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&[z])))
        }
        Value::Complex(c) => {
            poly_reject_nonfinite("poly", *c)?;
            Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&[*c])))
        }
        Value::Int { data, .. } => {
            let z = C64::new(*data as f64, 0.0);
            Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&[z])))
        }
        Value::Matrix(m) => {
            let (rows, cols) = (m.nrows(), m.ncols());
            // Empty (0×0 / 0×n / n×0): constant monic polynomial 1.
            if rows == 0 || cols == 0 {
                return Ok(Value::Scalar(1.0));
            }
            // Row / column / 1×1: treat as a root vector (MATLAB `isvector`).
            if rows == 1 || cols == 1 {
                let roots: Vec<C64> = m.iter().copied().collect();
                for &z in &roots {
                    poly_reject_nonfinite("poly", z)?;
                }
                return Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&roots)));
            }
            if rows != cols {
                return Err(ScriptError::type_err(format!(
                    "poly: matrix must be square (got {rows}×{cols})"
                )));
            }
            for z in m.iter() {
                poly_reject_nonfinite("poly", *z)?;
            }
            // MATLAB: z = eig(A); then the same product recursion.
            let zs = rustlab_core::dense_eig::eigenvalues(m)
                .map_err(|e| ScriptError::runtime(e.to_string()))?;
            Ok(poly_pack_coeffs(&poly_coeffs_from_roots(&zs)))
        }
        other => Err(ScriptError::type_err(format!(
            "poly: expected a vector of roots or a square matrix, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_iscell(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("iscell", &args, 1)?;
    Ok(Value::Bool(matches!(args[0], Value::StringArray(_))))
}

fn builtin_isstruct(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("isstruct", &args, 1)?;
    Ok(Value::Bool(matches!(args[0], Value::Struct(_))))
}

fn builtin_fieldnames(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("fieldnames", &args, 1)?;
    match &args[0] {
        Value::Struct(fields) => {
            let mut names: Vec<_> = fields.keys().cloned().collect();
            names.sort();
            for name in &names {
                super::output::script_println(&format!("  {}", name));
            }
            Ok(Value::None)
        }
        other => Err(ScriptError::runtime(format!(
            "fieldnames() requires a struct, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_isfield(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("isfield", &args, 2)?;
    let field = args[1].to_str().map_err(|e| ScriptError::runtime(e))?;
    match &args[0] {
        Value::Struct(fields) => Ok(Value::Bool(fields.contains_key(&field))),
        other => Err(ScriptError::runtime(format!(
            "isfield() requires a struct, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_rmfield(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rmfield", &args, 2)?;
    let field = args[1].to_str().map_err(|e| ScriptError::runtime(e))?;
    match args.into_iter().next().unwrap() {
        Value::Struct(mut fields) => {
            if fields.remove(&field).is_none() {
                return Err(ScriptError::runtime(format!(
                    "struct has no field '{}'",
                    field
                )));
            }
            Ok(Value::Struct(fields))
        }
        other => Err(ScriptError::runtime(format!(
            "rmfield() requires a struct, got {}",
            other.type_name()
        ))),
    }
}

// ── Phase 2: Transfer Function builtins ──────────────────────────────────────

fn builtin_tf(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() == 1 {
        // Three 1-arg forms: tf("s"), tf(sys), tf(G) (pass-through).
        match &args[0] {
            Value::StateSpace { a, b, c, d } => return ss_to_tf(a, b, c, d),
            Value::TransferFn { .. } => return Ok(args[0].clone()),
            _ => {}
        }
        // tf("s") → Laplace variable s, representing the polynomial s/1
        let s = args[0].to_str().map_err(|e| ScriptError::runtime(e))?;
        if s != "s" {
            return Err(ScriptError::runtime(format!(
                "tf: single-argument form expects \"s\", a tf, or a state-space; got string \"{}\"",
                s
            )));
        }
        Ok(Value::TransferFn {
            num: vec![1.0, 0.0],
            den: vec![1.0],
        })
    } else if args.len() == 4 {
        // tf(A, B, C, D) — sugar for tf(ss(A, B, C, D)).
        let a = to_cmatrix_arg(&args[0], "tf", "A")?;
        let b = to_cmatrix_arg(&args[1], "tf", "B")?;
        let c = to_cmatrix_arg_row(&args[2], "tf", "C")?;
        let d = to_cmatrix_arg(&args[3], "tf", "D")?;
        let (a, b, c, d) = validate_abcd_shapes("tf", a, b, c, d)?;
        ss_to_tf(&a, &b, &c, &d)
    } else if args.len() == 2 {
        // tf(num_vec, den_vec) → explicit transfer function
        let num_cv = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
        let den_cv = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
        let num: Result<Vec<f64>, ScriptError> = num_cv
            .iter()
            .map(|c| {
                if c.im.abs() > 1e-12 {
                    Err(ScriptError::type_err(
                        "tf: numerator coefficients must be real".to_string(),
                    ))
                } else {
                    Ok(c.re)
                }
            })
            .collect();
        let den: Result<Vec<f64>, ScriptError> = den_cv
            .iter()
            .map(|c| {
                if c.im.abs() > 1e-12 {
                    Err(ScriptError::type_err(
                        "tf: denominator coefficients must be real".to_string(),
                    ))
                } else {
                    Ok(c.re)
                }
            })
            .collect();
        if den_cv.is_empty() {
            return Err(ScriptError::runtime(
                "tf: denominator must be non-empty".to_string(),
            ));
        }
        Ok(Value::TransferFn {
            num: num?,
            den: den?,
        })
    } else {
        Err(ScriptError::runtime(format!(
            "tf: expected 1, 2, or 4 arguments, got {}",
            args.len()
        )))
    }
}

/// Convert a SISO state-space (A, B, C, D) to a TransferFn via Faddeev–LeVerrier.
pub(super) fn ss_to_tf(
    a: &CMatrix,
    b: &CMatrix,
    c: &CMatrix,
    d: &CMatrix,
) -> Result<Value, ScriptError> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::runtime(format!(
            "tf: A must be square, got {}×{}",
            a.nrows(),
            a.ncols()
        )));
    }
    if b.nrows() != n || b.ncols() != 1 {
        return Err(ScriptError::runtime(format!(
            "tf: B must be {}×1 for SISO, got {}×{}",
            n,
            b.nrows(),
            b.ncols()
        )));
    }
    if c.nrows() != 1 || c.ncols() != n {
        return Err(ScriptError::runtime(format!(
            "tf: C must be 1×{} for SISO, got {}×{}",
            n,
            c.nrows(),
            c.ncols()
        )));
    }
    if d.nrows() != 1 || d.ncols() != 1 {
        return Err(ScriptError::runtime(format!(
            "tf: D must be 1×1 (scalar) for SISO, got {}×{}",
            d.nrows(),
            d.ncols()
        )));
    }

    // Unwrap complex matrices to real f64; reject non-negligible imaginary parts.
    let to_real_mat = |m: &CMatrix, name: &str| -> Result<Array2<f64>, ScriptError> {
        let mut out = Array2::<f64>::zeros(m.dim());
        for ((i, j), v) in m.indexed_iter() {
            if v.im.abs() > 1e-12 {
                return Err(ScriptError::type_err(format!(
                    "tf: {} must have real coefficients (got im={} at [{},{}])",
                    name, v.im, i, j
                )));
            }
            out[[i, j]] = v.re;
        }
        Ok(out)
    };
    let a_r = to_real_mat(a, "A")?;
    let b_r = to_real_mat(b, "B")?;
    let c_r = to_real_mat(c, "C")?;
    let d_val = {
        let v = d[[0, 0]];
        if v.im.abs() > 1e-12 {
            return Err(ScriptError::type_err(format!(
                "tf: D must be real, got im={}",
                v.im
            )));
        }
        v.re
    };
    let (num, den) = faddeev_leverrier_siso(&a_r, &b_r, &c_r, d_val);
    Ok(Value::TransferFn { num, den })
}

/// Faddeev–LeVerrier recursion for SISO G(s) = C(sI − A)⁻¹B + D.
/// Returns (num, den) with coefficients in descending-power order.
/// O(n⁴): n iterations, each doing two n×n matmuls.
fn faddeev_leverrier_siso(
    a: &Array2<f64>,
    b: &Array2<f64>,
    c: &Array2<f64>,
    d: f64,
) -> (Vec<f64>, Vec<f64>) {
    let n = a.nrows();
    if n == 0 {
        // Pure feedthrough G(s) = D / 1.
        return (vec![d], vec![1.0]);
    }

    // den[k] = coefficient of s^(n-k); den[0] = c_n = 1.
    let mut den = vec![0.0f64; n + 1];
    den[0] = 1.0;

    // num_strict[k-1] = coefficient of s^(n-k) in C·adj(sI−A)·B (length n total).
    let mut num_strict = vec![0.0f64; n];

    // M_0 = I_n.
    let mut m: Array2<f64> = Array2::eye(n);

    for k in 1..=n {
        // Numerator at step k uses M_{k-1}: C·M_{k-1}·B → 1×1.
        let cmb = c.dot(&m).dot(b);
        num_strict[k - 1] = cmb[[0, 0]];

        // c_{n-k} = -tr(A·M_{k-1}) / k.
        let am = a.dot(&m);
        let trace: f64 = am.diag().sum();
        // Use 0.0 - x rather than -x to avoid IEEE-754 negative-zero in output.
        let coeff = (0.0 - trace) / (k as f64);
        den[k] = coeff;

        // M_k = A·M_{k-1} + c_{n-k}·I.
        m = am;
        for i in 0..n {
            m[[i, i]] += coeff;
        }
    }

    // num = num_strict (degrees s^(n-1)..s^0) + d · den (degrees s^n..s^0).
    let mut num = vec![0.0f64; n + 1];
    num[0] = d * den[0];
    for i in 0..n {
        num[i + 1] = num_strict[i] + d * den[i + 1];
    }

    // Trim leading near-zeros (e.g. D=0 → drop the s^n term).
    while num.len() > 1 && num[0].abs() < 1e-15 {
        num.remove(0);
    }

    (num, den)
}

/// Convert a real polynomial coefficient slice to a complex Value::Vector for roots().
fn real_poly_to_value(coeffs: &[f64]) -> Value {
    Value::Vector(Array1::from_iter(coeffs.iter().map(|&x| Complex::new(x, 0.0))).into())
}

fn builtin_pole(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("pole", &args, 1)?;
    match &args[0] {
        Value::TransferFn { den, .. } => builtin_roots(vec![real_poly_to_value(den)]),
        other => Err(ScriptError::type_err(format!(
            "pole: expected tf, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_tfdata(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("tfdata", &args, 1)?;
    match &args[0] {
        Value::TransferFn { num, den } => {
            let num_v =
                Value::Vector(Array1::from_iter(num.iter().map(|&x| Complex::new(x, 0.0))).into());
            let den_v =
                Value::Vector(Array1::from_iter(den.iter().map(|&x| Complex::new(x, 0.0))).into());
            Ok(Value::Tuple(vec![num_v, den_v]))
        }
        other => Err(ScriptError::type_err(format!(
            "tfdata: expected tf, got {}",
            other.type_name()
        ))),
    }
}

fn builtin_zero(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("zero", &args, 1)?;
    match &args[0] {
        Value::TransferFn { num, .. } => builtin_roots(vec![real_poly_to_value(num)]),
        other => Err(ScriptError::type_err(format!(
            "zero: expected tf, got {}",
            other.type_name()
        ))),
    }
}

// ── Phase 3: State-Space builtins ─────────────────────────────────────────────

/// Convert a TransferFn to observable canonical form StateSpace.
pub(super) fn tf_to_ss(num: &[f64], den: &[f64]) -> Result<Value, String> {
    use ndarray::Array2;

    if den.is_empty() {
        return Err("ss: empty denominator".to_string());
    }
    let n = den.len() - 1;
    if n == 0 {
        return Err("ss: transfer function must have order >= 1".to_string());
    }
    let d0 = den[0];
    if d0.abs() < 1e-15 {
        return Err("ss: leading denominator coefficient is zero".to_string());
    }

    // Monic denominator: a = [1, a₁, ..., aₙ]
    let a: Vec<f64> = den.iter().map(|&x| x / d0).collect();
    let num_norm: Vec<f64> = num.iter().map(|&x| x / d0).collect();

    // Separate direct feedthrough (D) from strictly proper numerator coefficients (b)
    let (d_val, b): (f64, Vec<f64>) = if num_norm.len() == n + 1 {
        // Proper (non-strictly-proper): subtract D * monic_den
        let dv = num_norm[0];
        let bv: Vec<f64> = num_norm[1..]
            .iter()
            .zip(a[1..].iter())
            .map(|(&ni, &ai)| ni - dv * ai)
            .collect();
        (dv, bv)
    } else {
        // Strictly proper: pad numerator with leading zeros to length n
        let mut bv = vec![0.0f64; n];
        let offset = n.saturating_sub(num_norm.len());
        for (i, &x) in num_norm.iter().enumerate() {
            bv[offset + i] = x;
        }
        (0.0, bv)
    };

    // Observable canonical form:
    //   A[i,0] = -aᵢ₊₁  (first column)
    //   A[i,i+1] = 1     (super-diagonal)
    let mut a_mat: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        a_mat[[i, 0]] = Complex::new(-a[i + 1], 0.0);
    }
    for i in 0..n - 1 {
        a_mat[[i, i + 1]] = Complex::new(1.0, 0.0);
    }

    // B: n×1, numerator coefficients
    let b_mat: CMatrix = Array2::from_shape_fn((n, 1), |(i, _)| Complex::new(b[i], 0.0));

    // C: 1×n, [1, 0, 0, ...]
    let c_mat: CMatrix = Array2::from_shape_fn((1, n), |(_, j)| {
        if j == 0 {
            Complex::new(1.0, 0.0)
        } else {
            Complex::new(0.0, 0.0)
        }
    });

    // D: 1×1
    let d_mat: CMatrix = Array2::from_shape_vec((1, 1), vec![Complex::new(d_val, 0.0)])
        .map_err(|e| e.to_string())?;

    Ok(Value::StateSpace {
        a: Box::new(a_mat),
        b: Box::new(b_mat),
        c: Box::new(c_mat),
        d: Box::new(d_mat),
    })
}

fn builtin_ss(args: Vec<Value>) -> Result<Value, ScriptError> {
    match args.len() {
        1 => match &args[0] {
            Value::TransferFn { num, den } => {
                tf_to_ss(num, den).map_err(|e| ScriptError::runtime(e))
            }
            Value::StateSpace { .. } => Ok(args[0].clone()),
            other => Err(ScriptError::type_err(format!(
                "ss: expected tf or 4 matrices (A,B,C,D), got {}",
                other.type_name()
            ))),
        },
        4 => {
            let a = to_cmatrix_arg(&args[0], "ss", "A")?;
            let b = to_cmatrix_arg(&args[1], "ss", "B")?;
            let c = to_cmatrix_arg_row(&args[2], "ss", "C")?;
            let d = to_cmatrix_arg(&args[3], "ss", "D")?;
            let (a, b, c, d) = validate_abcd_shapes("ss", a, b, c, d)?;
            Ok(Value::StateSpace {
                a: Box::new(a),
                b: Box::new(b),
                c: Box::new(c),
                d: Box::new(d),
            })
        }
        n => Err(ScriptError::runtime(format!(
            "ss: expected 1 (tf) or 4 (A,B,C,D) arguments, got {}",
            n
        ))),
    }
}

/// Validate state-space shapes and broadcast a 1×1 D to p×m if needed.
/// Returns the (possibly reshaped) matrices ready to store in Value::StateSpace.
pub(super) fn validate_abcd_shapes(
    fn_name: &str,
    a: CMatrix,
    b: CMatrix,
    c: CMatrix,
    d: CMatrix,
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix), ScriptError> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::runtime(format!(
            "{}: A must be square, got {}×{}",
            fn_name,
            a.nrows(),
            a.ncols()
        )));
    }
    if b.nrows() != n {
        return Err(ScriptError::runtime(format!(
            "{}: B has {} rows but A is {}×{}",
            fn_name,
            b.nrows(),
            n,
            n
        )));
    }
    let m = b.ncols();
    if c.ncols() != n {
        return Err(ScriptError::runtime(format!(
            "{}: C has {} cols but A is {}×{}",
            fn_name,
            c.ncols(),
            n,
            n
        )));
    }
    let p = c.nrows();
    let d_final = if d.nrows() == p && d.ncols() == m {
        d
    } else if d.nrows() == 1 && d.ncols() == 1 {
        Array2::from_elem((p, m), d[[0, 0]])
    } else {
        return Err(ScriptError::runtime(format!(
            "{}: D has shape {}×{} but expected {}×{} (or 1×1 scalar)",
            fn_name,
            d.nrows(),
            d.ncols(),
            p,
            m
        )));
    };
    Ok((a, b, c, d_final))
}

fn builtin_ctrb(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ctrb", &args, 2)?;
    let a = match &args[0] {
        Value::Matrix(m) => m.clone(),
        other => {
            return Err(ScriptError::type_err(format!(
                "ctrb: A must be a matrix, got {}",
                other.type_name()
            )))
        }
    };
    let b = match &args[1] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            // Treat a vector as a column matrix
            let n = v.len();
            Array2::from_shape_fn((n, 1), |(i, _)| v[i])
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "ctrb: B must be a matrix or vector, got {}",
                other.type_name()
            )))
        }
    };
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::runtime("ctrb: A must be square".to_string()));
    }
    if b.nrows() != n {
        return Err(ScriptError::runtime(format!(
            "ctrb: B has {} rows but A is {}×{}",
            b.nrows(),
            n,
            n
        )));
    }
    let m = b.ncols();
    // Build [B, AB, A²B, ..., A^(n-1)B] — n×(n*m)
    let mut cols: Vec<CMatrix> = Vec::with_capacity(n);
    let mut ab = b.clone();
    cols.push(ab.clone());
    for _ in 1..n {
        ab = a.dot(&ab);
        cols.push(ab.clone());
    }
    // Horizontally concatenate all columns
    let total_cols = n * m;
    let mut data: Vec<C64> = Vec::with_capacity(n * total_cols);
    for r in 0..n {
        for block in &cols {
            for c in 0..m {
                data.push(block[[r, c]]);
            }
        }
    }
    let result = Array2::from_shape_vec((n, total_cols), data)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(Value::Matrix(result.into()))
}

fn builtin_obsv(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("obsv", &args, 2)?;
    let a = match &args[0] {
        Value::Matrix(m) => m.clone(),
        other => {
            return Err(ScriptError::type_err(format!(
                "obsv: A must be a matrix, got {}",
                other.type_name()
            )))
        }
    };
    let c = match &args[1] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            // Treat a vector as a row matrix
            let n = v.len();
            Array2::from_shape_fn((1, n), |(_, j)| v[j])
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "obsv: C must be a matrix or vector, got {}",
                other.type_name()
            )))
        }
    };
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::runtime("obsv: A must be square".to_string()));
    }
    if c.ncols() != n {
        return Err(ScriptError::runtime(format!(
            "obsv: C has {} columns but A is {}×{}",
            c.ncols(),
            n,
            n
        )));
    }
    let p = c.nrows();
    // Build [C; CA; CA²; ...; CA^(n-1)] — (n*p)×n
    let mut rows: Vec<CMatrix> = Vec::with_capacity(n);
    let mut ca = c.clone();
    rows.push(ca.clone());
    for _ in 1..n {
        ca = ca.dot(&a.view());
        rows.push(ca.clone());
    }
    // Vertically concatenate all rows
    let total_rows = n * p;
    let mut data: Vec<C64> = Vec::with_capacity(total_rows * n);
    for block in &rows {
        for r in 0..p {
            for c_idx in 0..n {
                data.push(block[[r, c_idx]]);
            }
        }
    }
    let result = Array2::from_shape_vec((total_rows, n), data)
        .map_err(|e| ScriptError::runtime(e.to_string()))?;
    Ok(Value::Matrix(result.into()))
}

// ── Phase 4: Frequency & Time-Domain Analysis ─────────────────────────────────

/// Evaluate a real polynomial at a complex point via Horner's method.
fn poly_eval_c(coeffs: &[f64], s: C64) -> C64 {
    let mut acc = Complex::new(0.0, 0.0);
    for &c in coeffs {
        acc = acc * s + Complex::new(c, 0.0);
    }
    acc
}

/// n log-spaced values from start to stop.
fn logspace(start: f64, stop: f64, n: usize) -> Vec<f64> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![start];
    }
    let ls = start.log10();
    let le = stop.log10();
    (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            10.0_f64.powf(ls + t * (le - ls))
        })
        .collect()
}

/// Take real part of a CMatrix.
fn to_real_mat(m: &CMatrix) -> ndarray::Array2<f64> {
    m.mapv(|c| c.re)
}

/// Single RK4 integration step for ẋ = Ax + Bu (real, SISO u scalar).
fn rk4_step(
    a: &ndarray::Array2<f64>,
    b: &ndarray::Array2<f64>,
    x: &ndarray::Array1<f64>,
    u: f64,
    h: f64,
) -> ndarray::Array1<f64> {
    let bu: ndarray::Array1<f64> = b.column(0).mapv(|bi| bi * u);
    let f = |xk: &ndarray::Array1<f64>| -> ndarray::Array1<f64> { a.dot(xk) + &bu };
    let k1 = f(x);
    let x2: ndarray::Array1<f64> = x + &k1.mapv(|v| v * (h / 2.0));
    let k2 = f(&x2);
    let x3: ndarray::Array1<f64> = x + &k2.mapv(|v| v * (h / 2.0));
    let k3 = f(&x3);
    let x4: ndarray::Array1<f64> = x + &k3.mapv(|v| v * h);
    let k4 = f(&x4);
    let dx = (k1 + k2.mapv(|v| v * 2.0) + k3.mapv(|v| v * 2.0) + k4).mapv(|v| v * (h / 6.0));
    x + &dx
}

/// Unwrap phase (degrees) across a sequence to remove ±360° jumps.
fn unwrap_phase_deg(phase: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0f64; phase.len()];
    if phase.is_empty() {
        return out;
    }
    out[0] = phase[0];
    for i in 1..phase.len() {
        let diff = phase[i] - out[i - 1];
        let adj = if diff > 180.0 {
            diff - 360.0
        } else if diff < -180.0 {
            diff + 360.0
        } else {
            diff
        };
        out[i] = out[i - 1] + adj;
    }
    out
}

/// Find the x-value where y crosses `target` (first crossing, linear interpolation).
fn find_crossing(x: &[f64], y: &[f64], target: f64) -> Option<f64> {
    for i in 0..y.len().saturating_sub(1) {
        let y0 = y[i] - target;
        let y1 = y[i + 1] - target;
        if y0 * y1 <= 0.0 && (y0 - y1).abs() > 1e-30 {
            let t = y0 / (y0 - y1);
            return Some(x[i] + t * (x[i + 1] - x[i]));
        }
    }
    None
}

/// `|den(jw)|` below this is treated as a pole on the frequency axis.
const TF_DENOM_FLOOR: f64 = 1e-300;

/// `H(jw) = num(jw) / den(jw)` at each frequency in `w` (rad/s).
fn freqresp_siso(num: &[f64], den: &[f64], w: &[f64]) -> Vec<C64> {
    w.iter()
        .map(|&wi| {
            let jw = Complex::new(0.0, wi);
            let n = poly_eval_c(num, jw);
            let d = poly_eval_c(den, jw);
            if d.norm() < TF_DENOM_FLOOR {
                Complex::new(f64::INFINITY, 0.0)
            } else {
                n / d
            }
        })
        .collect()
}

/// Evaluate Bode data (mag_dB, phase_deg unwrapped) for a TF over frequency vector w.
fn bode_compute(num: &[f64], den: &[f64], w: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let h = freqresp_siso(num, den, w);
    let mag_db: Vec<f64> = h.iter().map(|v| 20.0 * v.norm().log10()).collect();
    let phase_raw: Vec<f64> = h.iter().map(|v| v.arg().to_degrees()).collect();
    (mag_db, unwrap_phase_deg(&phase_raw))
}

/// Auto frequency range based on pole magnitudes.
fn auto_freq_range(den: &[f64]) -> Result<Vec<f64>, ScriptError> {
    let poles = builtin_roots(vec![real_poly_to_value(den)])?;
    let w_nat = match &poles {
        Value::Vector(v) if !v.is_empty() => {
            v.iter().map(|c| c.norm()).fold(0.0f64, f64::max).max(1.0)
        }
        _ => 1.0,
    };
    Ok(logspace((w_nat * 0.01).max(1e-3), w_nat * 100.0, 200))
}

fn builtin_bode(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("bode", &args, 1, 2)?;
    let (num, den) = match &args[0] {
        Value::TransferFn { num, den } => (num.clone(), den.clone()),
        other => {
            return Err(ScriptError::type_err(format!(
                "bode: expected tf, got {}",
                other.type_name()
            )))
        }
    };

    let w_vec: Vec<f64> = if args.len() == 2 {
        match &args[1] {
            Value::Vector(v) => v.iter().map(|c| c.re).collect(),
            other => {
                return Err(ScriptError::type_err(format!(
                    "bode: w must be a vector, got {}",
                    other.type_name()
                )))
            }
        }
    } else {
        auto_freq_range(&den)?
    };

    let (mag_db, phase_deg) = bode_compute(&num, &den, &w_vec);

    // Plot on log10(ω) x-axis for visual log scaling
    let log_w: Vec<f64> = w_vec.iter().map(|&w| w.log10()).collect();

    FIGURE.with(|fig| fig.borrow_mut().set_subplot(2, 1, 1));
    push_xy_line(
        log_w.clone(),
        mag_db.clone(),
        "magnitude",
        "Bode Plot",
        None,
        LineStyle::Solid,
    );
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        let sp = f.current_mut();
        sp.xlabel = "log10(ω rad/s)".to_string();
        sp.ylabel = "Magnitude (dB)".to_string();
    });

    FIGURE.with(|fig| fig.borrow_mut().set_subplot(2, 1, 2));
    push_xy_line(
        log_w,
        phase_deg.clone(),
        "phase",
        "",
        None,
        LineStyle::Solid,
    );
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        let sp = f.current_mut();
        sp.xlabel = "log10(ω rad/s)".to_string();
        sp.ylabel = "Phase (deg)".to_string();
    });

    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();

    let w_val =
        Value::Vector(Array1::from_iter(w_vec.iter().map(|&x| Complex::new(x, 0.0))).into());
    let mag_val =
        Value::Vector(Array1::from_iter(mag_db.iter().map(|&x| Complex::new(x, 0.0))).into());
    let ph_val =
        Value::Vector(Array1::from_iter(phase_deg.iter().map(|&x| Complex::new(x, 0.0))).into());
    Ok(Value::Tuple(vec![mag_val, ph_val, w_val]))
}

/// Evaluate `G(jω)` for a SISO transfer function over a frequency vector.
/// Returns parallel `(re, im)` vectors.
fn nyquist_compute(num: &[f64], den: &[f64], w: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let h = freqresp_siso(num, den, w);
    let re = h.iter().map(|c| c.re).collect();
    let im = h.iter().map(|c| c.im).collect();
    (re, im)
}

/// Two-pass densification near `s = -1` for nyquist plots. After evaluating
/// `G(jω)` on a coarse grid `w_init`, locates intervals where either endpoint
/// has `|1 + G(jω)| < threshold` and inserts `subdivide` log-spaced points
/// inside each such interval. The merged grid is sorted and de-duplicated.
fn densify_near_minus_one(num: &[f64], den: &[f64], w_init: &[f64]) -> Vec<f64> {
    const THRESHOLD: f64 = 2.0;
    const SUBDIVIDE: usize = 10;
    if w_init.len() < 2 {
        return w_init.to_vec();
    }
    let (re, im) = nyquist_compute(num, den, w_init);
    let dist: Vec<f64> = re
        .iter()
        .zip(im.iter())
        .map(|(r, i)| ((r + 1.0).powi(2) + i.powi(2)).sqrt())
        .collect();

    let mut extra: Vec<f64> = Vec::new();
    for k in 0..(w_init.len() - 1) {
        if dist[k].is_finite()
            && dist[k + 1].is_finite()
            && (dist[k] < THRESHOLD || dist[k + 1] < THRESHOLD)
        {
            let lo = w_init[k].max(1e-300);
            let hi = w_init[k + 1].max(1e-300);
            let log_lo = lo.log10();
            let log_hi = hi.log10();
            for j in 1..SUBDIVIDE {
                let t = j as f64 / SUBDIVIDE as f64;
                extra.push(10f64.powf(log_lo + t * (log_hi - log_lo)));
            }
        }
    }
    if extra.is_empty() {
        return w_init.to_vec();
    }

    let mut merged: Vec<f64> = w_init.iter().copied().chain(extra.into_iter()).collect();
    merged.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    merged.dedup_by(|a, b| (*a - *b).abs() < 1e-15 * a.abs().max(1e-12));
    merged
}

/// Drop samples where `|G(jω)|` overflows the plot range (e.g. an integrator's
/// DC singularity). Keeps `(re, im)` and `w` aligned. Threshold chosen large
/// enough to preserve resonance peaks but small enough to clip 1/s at ω → 0.
fn filter_finite_locus(re: &mut Vec<f64>, im: &mut Vec<f64>, w: &mut Vec<f64>) {
    const MAX_MAG: f64 = 1e6;
    let mut keep = Vec::with_capacity(re.len());
    for k in 0..re.len() {
        let r = re[k];
        let i = im[k];
        if r.is_finite() && i.is_finite() && (r * r + i * i).sqrt() <= MAX_MAG {
            keep.push(k);
        }
    }
    if keep.len() == re.len() {
        return;
    }
    *re = keep.iter().map(|&k| re[k]).collect();
    *im = keep.iter().map(|&k| im[k]).collect();
    *w = keep.iter().map(|&k| w[k]).collect();
}

/// `nyquist(G)` — Nyquist plot of `G(jω)`.
///
/// Forms:
/// - `nyquist(G)`                    — plot only
/// - `[re, im, w] = nyquist(G)`      — capture positive-frequency locus
/// - `[re, im, w] = nyquist(G, w)`   — user-supplied frequency grid (rad/s)
/// - `nyquist(G, "pos-only")`        — omit the negative-frequency mirror
///
/// `G` is `Value::TransferFn` (from `tf(...)`) or `Value::StateSpace` (from
/// `ss(...)` / `ss(A, B, C, D)`). State-space inputs are converted to TF and
/// evaluated via Horner — equivalent to `freqresp(A, B, C, D, w)`.
fn builtin_nyquist(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("nyquist", &args, 1, 2)?;

    // Resolve input → (num, den) polynomial coefficients.
    let (num, den) = match &args[0] {
        Value::TransferFn { num, den } => (num.clone(), den.clone()),
        Value::StateSpace { a, b, c, d } => match ss_to_tf(a, b, c, d)? {
            Value::TransferFn { num, den } => (num, den),
            _ => unreachable!(),
        },
        other => {
            return Err(ScriptError::type_err(format!(
                "nyquist: expected tf or ss, got {}",
                other.type_name()
            )))
        }
    };

    // Resolve second argument: optional w-vector OR optional "pos-only" flag.
    let mut mirror = true;
    let user_w: Option<Vec<f64>> = if args.len() == 2 {
        match &args[1] {
            Value::Vector(v) => Some(v.iter().map(|c| c.re).collect()),
            Value::Scalar(_) => {
                return Err(ScriptError::type_err(
                    "nyquist: second arg must be a frequency vector or \"pos-only\"".to_string(),
                ));
            }
            _ => {
                let s = arg_str(&args[1])?;
                if s == "pos-only" {
                    mirror = false;
                    None
                } else {
                    return Err(ScriptError::type_err(format!(
                        "nyquist: unknown option \"{s}\" (expected \"pos-only\" or a frequency vector)"
                    )));
                }
            }
        }
    } else {
        None
    };

    // Build the frequency grid.
    let w_vec: Vec<f64> = match user_w {
        Some(w) => w,
        None => {
            let coarse = auto_freq_range(&den)?;
            densify_near_minus_one(&num, &den, &coarse)
        }
    };

    // Evaluate the locus and drop overflowing samples (e.g. 1/s DC).
    let (mut re_pos, mut im_pos) = nyquist_compute(&num, &den, &w_vec);
    let mut w_pos = w_vec.clone();
    filter_finite_locus(&mut re_pos, &mut im_pos, &mut w_pos);

    if re_pos.is_empty() {
        return Err(ScriptError::runtime(
            "nyquist: locus is empty (all samples filtered as non-finite)".to_string(),
        ));
    }

    // Plot: positive-frequency line, optional conjugate mirror, -1 marker.
    push_xy_line(
        re_pos.clone(),
        im_pos.clone(),
        "L(jω), ω > 0",
        "Nyquist Plot",
        None,
        LineStyle::Solid,
    );
    if mirror {
        let im_neg: Vec<f64> = im_pos.iter().map(|y| -y).collect();
        // Re-enter through push_xy_line with hold semantics — set hold so this
        // overlays instead of replacing the positive-frequency series.
        FIGURE.with(|fig| fig.borrow_mut().hold = true);
        push_xy_line(
            re_pos.clone(),
            im_neg,
            "ω < 0 (mirror)",
            "",
            None,
            LineStyle::Dashed,
        );
    } else {
        FIGURE.with(|fig| fig.borrow_mut().hold = true);
    }
    push_xy_scatter(vec![-1.0], vec![0.0], "−1", "", None);
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        f.hold = false;
        let sp = f.current_mut();
        sp.xlabel = "Re(L)".to_string();
        sp.ylabel = "Im(L)".to_string();
        sp.axis_equal = true;
    });

    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();

    let re_val =
        Value::Vector(Array1::from_iter(re_pos.iter().map(|&x| Complex::new(x, 0.0))).into());
    let im_val =
        Value::Vector(Array1::from_iter(im_pos.iter().map(|&x| Complex::new(x, 0.0))).into());
    let w_val =
        Value::Vector(Array1::from_iter(w_pos.iter().map(|&x| Complex::new(x, 0.0))).into());
    Ok(Value::Tuple(vec![re_val, im_val, w_val]))
}

fn builtin_step(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("step", &args, 1, 2)?;
    let (num, den) = match &args[0] {
        Value::TransferFn { num, den } => (num.clone(), den.clone()),
        other => {
            return Err(ScriptError::type_err(format!(
                "step: expected tf, got {}",
                other.type_name()
            )))
        }
    };

    // Convert TF → SS
    let (a_c, b_c, c_c, d_c) = match tf_to_ss(&num, &den).map_err(|e| ScriptError::runtime(e))? {
        Value::StateSpace { a, b, c, d } => (*a, *b, *c, *d),
        _ => unreachable!(),
    };
    let a = to_real_mat(&a_c);
    let b = to_real_mat(&b_c);
    let c = to_real_mat(&c_c);
    let d = to_real_mat(&d_c);

    // Auto t_end: 10 / slowest pole decay rate, capped at 100 s
    let t_end: f64 = if args.len() == 2 {
        arg_f64(&args[1])?
    } else {
        let poles = builtin_roots(vec![real_poly_to_value(&den)])?;
        let min_decay = match &poles {
            Value::Vector(v) if !v.is_empty() => v
                .iter()
                .map(|p| p.re.abs())
                .fold(f64::INFINITY, f64::min)
                .max(1e-6),
            _ => 1.0,
        };
        (10.0 / min_decay).min(100.0)
    };

    let n_steps = 1000usize;
    let h = t_end / n_steps as f64;
    let n = a.nrows();

    let mut x: ndarray::Array1<f64> = ndarray::Array1::zeros(n);
    let mut t_out = Vec::with_capacity(n_steps + 1);
    let mut y_out = Vec::with_capacity(n_steps + 1);

    for k in 0..=n_steps {
        let y_k = c.dot(&x)[0] + d[[0, 0]]; // u = 1
        t_out.push(k as f64 * h);
        y_out.push(y_k);
        if k < n_steps {
            x = rk4_step(&a, &b, &x, 1.0, h);
        }
    }

    push_xy_line(
        t_out.clone(),
        y_out.clone(),
        "y(t)",
        "Step Response",
        None,
        LineStyle::Solid,
    );
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        let sp = f.current_mut();
        sp.xlabel = "Time (s)".to_string();
        sp.ylabel = "Amplitude".to_string();
    });
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();

    let y_val =
        Value::Vector(Array1::from_iter(y_out.iter().map(|&v| Complex::new(v, 0.0))).into());
    let t_val =
        Value::Vector(Array1::from_iter(t_out.iter().map(|&v| Complex::new(v, 0.0))).into());
    Ok(Value::Tuple(vec![y_val, t_val]))
}

// ─── LQR helpers ──────────────────────────────────────────────────────────────

/// Multiply two complex matrices: C = A * B  (naive O(n³), fine for small n)
fn mat_mul_cx(a: &CMatrix, b: &CMatrix) -> CMatrix {
    let (ra, ca) = (a.nrows(), a.ncols());
    let cb = b.ncols();
    assert_eq!(ca, b.nrows(), "mat_mul_cx: inner dimensions must match");
    let mut c: CMatrix = Array2::zeros((ra, cb));
    for i in 0..ra {
        for j in 0..cb {
            for k in 0..ca {
                c[[i, j]] += a[[i, k]] * b[[k, j]];
            }
        }
    }
    c
}

// ─── lqr / dlqr (MATLAB-compatible) ───────────────────────────────────────────

/// `[K, S, P] = lqr(A, B, Q, R[, N])` or `lqr(sys, Q, R[, N])`.
///
/// Continuous-time LQR: u = −Kx, S solves the CARE, P = eig(A − BK).
/// With cross term N the cost is ∫(x'Qx + u'Ru + 2x'Nu) dt.
fn builtin_lqr(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("lqr", &args, 3, 5)?;
    let (a, b, q, r, n) = parse_lqr_args("lqr", &args)?;
    let (k, s) = lqr_gain_and_cost(&a, &b, &q, &r, n.as_ref(), "lqr")?;
    let p = closed_loop_eigs(&a, &b, &k, "lqr")?;
    pack_lqr_outputs(k, s, p, nargout)
}

/// `[K, S, P] = dlqr(A, B, Q, R[, N])`.
///
/// Discrete-time LQR: u = −Kx, S solves the DARE, P = eig(A − BK).
fn builtin_dlqr(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("dlqr", &args, 4, 5)?;
    let a = to_cmatrix_arg(&args[0], "dlqr", "A")?;
    let b = to_cmatrix_arg(&args[1], "dlqr", "B")?;
    let q = to_cmatrix_arg(&args[2], "dlqr", "Q")?;
    let r = to_cmatrix_arg(&args[3], "dlqr", "R")?;
    let n = if args.len() == 5 {
        Some(to_cmatrix_arg(&args[4], "dlqr", "N")?)
    } else {
        None
    };
    validate_lqr_dims("dlqr", &a, &b, &q, &r, n.as_ref())?;
    require_positive_definite(&r, "dlqr")?;
    let (k, s) = dlqr_gain_and_cost(&a, &b, &q, &r, n.as_ref(), "dlqr")?;
    let p = closed_loop_eigs(&a, &b, &k, "dlqr")?;
    pack_lqr_outputs(k, s, p, nargout)
}

fn builtin_kf_predict_wrap(args: Vec<Value>) -> Result<Value, ScriptError> {
    super::estimation::builtin_kf_predict(args)
}

fn builtin_kf_update_wrap(args: Vec<Value>) -> Result<Value, ScriptError> {
    super::estimation::builtin_kf_update(args)
}

fn builtin_ekf_registry_stub(_args: Vec<Value>) -> Result<Value, ScriptError> {
    Err(ScriptError::runtime(
        "ekf_predict/ekf_update must be dispatched by the evaluator".into(),
    ))
}

/// `[L, P, E] = lqe(A, G, C, Q, R[, N])` — continuous linear-quadratic estimator.
///
/// Dual of `lqr`: process noise enters through `G` with `E[ww'] = Q`,
/// measurement noise `E[vv'] = R`, optional cross `E[wv'] = N`. Gain
/// convention `ẋ̂ = A x̂ + L (y − C x̂)`. Reuses CARE via `lqr(A', C', …)`.
fn builtin_lqe(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("lqe", &args, 5, 6)?;
    let a = to_cmatrix_arg(&args[0], "lqe", "A")?;
    let g = to_cmatrix_arg(&args[1], "lqe", "G")?;
    let c = to_cmatrix_arg_row(&args[2], "lqe", "C")?;
    let q = to_cmatrix_arg(&args[3], "lqe", "Q")?;
    let r = to_cmatrix_arg(&args[4], "lqe", "R")?;
    let n_wv = if args.len() == 6 {
        Some(to_cmatrix_arg(&args[5], "lqe", "N")?)
    } else {
        None
    };
    let (l, p, e) = lqe_gain(&a, &g, &c, &q, &r, n_wv.as_ref())?;
    if nargout <= 1 {
        Ok(Value::Matrix(l.into()))
    } else {
        Ok(Value::Tuple(vec![
            Value::Matrix(l.into()),
            Value::Matrix(p.into()),
            Value::Vector(e.into()),
        ]))
    }
}

/// `[kest, L, P] = kalman(sys, Qn, Rn[, Nn])` — continuous steady-state Kalman
/// filter design. `sys` is `ss(A, [B G], C, [D H])`; the last `size(Qn,1)`
/// inputs are process-noise channels. Returns estimator `kest` with inputs
/// `[u; y]` and outputs `[ŷ; x̂]`. Discrete-time `sys` is not supported
/// (rustlab `ss` does not store `Ts`). Direct feedthrough of noise `H` must
/// be zero in continuous time (MATLAB restriction).
fn builtin_kalman(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("kalman", &args, 3, 4)?;
    let Value::StateSpace { a, b, c, d } = &args[0] else {
        return Err(ScriptError::type_err(format!(
            "kalman: first argument must be a state-space system, got {}",
            args[0].type_name()
        )));
    };
    let qn = to_cmatrix_arg(&args[1], "kalman", "Qn")?;
    let rn = to_cmatrix_arg(&args[2], "kalman", "Rn")?;
    let nn = if args.len() == 4 {
        Some(to_cmatrix_arg(&args[3], "kalman", "Nn")?)
    } else {
        None
    };

    let a = (**a).clone();
    let b_full = (**b).clone();
    let c = (**c).clone();
    let d_full = (**d).clone();
    let n = a.nrows();
    let nw = qn.nrows();
    if qn.ncols() != nw {
        return Err(ScriptError::type_err(
            "kalman: Qn must be square (process-noise covariance)".into(),
        ));
    }
    let ny = c.nrows();
    if rn.nrows() != ny || rn.ncols() != ny {
        return Err(ScriptError::type_err(format!(
            "kalman: Rn must be {ny}×{ny} (measurement-noise covariance)"
        )));
    }
    let n_inputs = b_full.ncols();
    if n_inputs < nw {
        return Err(ScriptError::type_err(format!(
            "kalman: sys has {n_inputs} inputs but Qn implies {nw} process-noise inputs"
        )));
    }
    let nu = n_inputs - nw;
    // Split B = [Bu G], D = [Du H]
    let mut bu: CMatrix = Array2::zeros((n, nu));
    let mut g: CMatrix = Array2::zeros((n, nw));
    for i in 0..n {
        for j in 0..nu {
            bu[[i, j]] = b_full[[i, j]];
        }
        for j in 0..nw {
            g[[i, j]] = b_full[[i, nu + j]];
        }
    }
    let mut du: CMatrix = Array2::zeros((ny, nu));
    let mut h: CMatrix = Array2::zeros((ny, nw));
    for i in 0..ny {
        for j in 0..nu {
            du[[i, j]] = d_full[[i, j]];
        }
        for j in 0..nw {
            h[[i, j]] = d_full[[i, nu + j]];
        }
    }
    // Continuous-time MATLAB: H must be zero.
    for i in 0..ny {
        for j in 0..nw {
            if h[[i, j]].norm() > 1e-14 {
                return Err(ScriptError::runtime(
                    "kalman: continuous-time plants with nonzero noise feedthrough H \
                     are not supported (MATLAB requires H = 0)"
                        .into(),
                ));
            }
        }
    }
    if let Some(ref nnv) = nn {
        if nnv.nrows() != nw || nnv.ncols() != ny {
            return Err(ScriptError::type_err(format!(
                "kalman: Nn must be {nw}×{ny} (E[w v']), got {}×{}",
                nnv.nrows(),
                nnv.ncols()
            )));
        }
    }

    let (l, p, _e) = lqe_gain(&a, &g, &c, &qn, &rn, nn.as_ref())?;

    // kest: ẋ̂ = (A−LC) x̂ + [Bu−L Du, L] [u; y]
    //       [ŷ; x̂] = [C; I] x̂ + [Du, 0; 0, 0] [u; y]
    let lc = mat_mul_cx(&l, &c);
    let mut a_e = a.clone();
    for i in 0..n {
        for j in 0..n {
            a_e[[i, j]] -= lc[[i, j]];
        }
    }
    let n_in_e = nu + ny;
    let mut b_e: CMatrix = Array2::zeros((n, n_in_e));
    if nu > 0 {
        let ldu = mat_mul_cx(&l, &du);
        for i in 0..n {
            for j in 0..nu {
                b_e[[i, j]] = bu[[i, j]] - ldu[[i, j]];
            }
        }
    }
    for i in 0..n {
        for j in 0..ny {
            b_e[[i, nu + j]] = l[[i, j]];
        }
    }
    let mut c_e: CMatrix = Array2::zeros((ny + n, n));
    for i in 0..ny {
        for j in 0..n {
            c_e[[i, j]] = c[[i, j]];
        }
    }
    for i in 0..n {
        c_e[[ny + i, i]] = Complex::new(1.0, 0.0);
    }
    let mut d_e: CMatrix = Array2::zeros((ny + n, n_in_e));
    for i in 0..ny {
        for j in 0..nu {
            d_e[[i, j]] = du[[i, j]];
        }
    }
    let kest = Value::StateSpace {
        a: Box::new(a_e),
        b: Box::new(b_e),
        c: Box::new(c_e),
        d: Box::new(d_e),
    };
    if nargout <= 1 {
        Ok(kest)
    } else {
        Ok(Value::Tuple(vec![
            kest,
            Value::Matrix(l.into()),
            Value::Matrix(p.into()),
        ]))
    }
}

/// Continuous LQE via dual LQR / CARE.
fn lqe_gain(
    a: &CMatrix,
    g: &CMatrix,
    c: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    n_wv: Option<&CMatrix>,
) -> Result<(CMatrix, CMatrix, rustlab_core::CVector), ScriptError> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::type_err("lqe: A must be square".into()));
    }
    if g.nrows() != n {
        return Err(ScriptError::type_err(format!(
            "lqe: G has {} rows but A is {n}×{n}",
            g.nrows()
        )));
    }
    let nw = g.ncols();
    if c.ncols() != n {
        return Err(ScriptError::type_err(format!(
            "lqe: C has {} columns but A is {n}×{n}",
            c.ncols()
        )));
    }
    let ny = c.nrows();
    if q.nrows() != nw || q.ncols() != nw {
        return Err(ScriptError::type_err(format!(
            "lqe: Q must be {nw}×{nw} (process-noise covariance), got {}×{}",
            q.nrows(),
            q.ncols()
        )));
    }
    if r.nrows() != ny || r.ncols() != ny {
        return Err(ScriptError::type_err(format!(
            "lqe: R must be {ny}×{ny} (measurement-noise covariance), got {}×{}",
            r.nrows(),
            r.ncols()
        )));
    }
    require_positive_definite(r, "lqe")?;
    if let Some(nn) = n_wv {
        if nn.nrows() != nw || nn.ncols() != ny {
            return Err(ScriptError::type_err(format!(
                "lqe: N must be {nw}×{ny} (E[w v']), got {}×{}",
                nn.nrows(),
                nn.ncols()
            )));
        }
    }

    // Dual LQR: Qw = G Q G', N_cross = G N (n×ny), then K = lqr(A', C', Qw, R, N_cross), L = K'
    let gt: CMatrix = g.t().mapv(|z| z.conj()).to_owned();
    let gq = mat_mul_cx(g, q);
    let qw = mat_mul_cx(&gq, &gt);
    let n_cross = n_wv.map(|nn| mat_mul_cx(g, nn));
    let at: CMatrix = a.t().mapv(|z| z.conj()).to_owned();
    let ct: CMatrix = c.t().mapv(|z| z.conj()).to_owned();
    let (k, p) = lqr_gain_and_cost(&at, &ct, &qw, r, n_cross.as_ref(), "lqe")?;
    let l: CMatrix = k.t().mapv(|z| z.conj()).to_owned();
    // E = eig(A − L C)
    let e = closed_loop_eigs_observer(a, &l, c, "lqe")?;
    Ok((l, p, e))
}

fn closed_loop_eigs_observer(
    a: &CMatrix,
    l: &CMatrix,
    c: &CMatrix,
    name: &str,
) -> Result<rustlab_core::CVector, ScriptError> {
    let lc = mat_mul_cx(l, c);
    let mut a_cl = a.clone();
    for i in 0..a.nrows() {
        for j in 0..a.ncols() {
            a_cl[[i, j]] -= lc[[i, j]];
        }
    }
    let cl = rustlab_core::dense_eig::eigenvalues(&a_cl)
        .map_err(|e| ScriptError::type_err(format!("{name}: estimator eig failed: {e}")))?;
    Ok(Array1::from_vec(cl))
}

fn pack_lqr_outputs(
    k: CMatrix,
    s: CMatrix,
    p: CVector,
    nargout: usize,
) -> Result<Value, ScriptError> {
    if nargout <= 1 {
        Ok(Value::Matrix(k.into()))
    } else {
        Ok(Value::Tuple(vec![
            Value::Matrix(k.into()),
            Value::Matrix(s.into()),
            Value::Vector(p.into()),
        ]))
    }
}

/// Parse `lqr(sys,Q,R[,N])` or `lqr(A,B,Q,R[,N])`.
fn parse_lqr_args(
    name: &str,
    args: &[Value],
) -> Result<(CMatrix, CMatrix, CMatrix, CMatrix, Option<CMatrix>), ScriptError> {
    match args.len() {
        3 => {
            let (a, b) = extract_ss_ab(name, &args[0])?;
            let q = to_cmatrix_arg(&args[1], name, "Q")?;
            let r = to_cmatrix_arg(&args[2], name, "R")?;
            validate_lqr_dims(name, &a, &b, &q, &r, None)?;
            require_positive_definite(&r, name)?;
            Ok((a, b, q, r, None))
        }
        4 => {
            if matches!(args[0], Value::StateSpace { .. }) {
                let (a, b) = extract_ss_ab(name, &args[0])?;
                let q = to_cmatrix_arg(&args[1], name, "Q")?;
                let r = to_cmatrix_arg(&args[2], name, "R")?;
                let n = to_cmatrix_arg(&args[3], name, "N")?;
                validate_lqr_dims(name, &a, &b, &q, &r, Some(&n))?;
                require_positive_definite(&r, name)?;
                Ok((a, b, q, r, Some(n)))
            } else {
                let a = to_cmatrix_arg(&args[0], name, "A")?;
                let b = to_cmatrix_arg(&args[1], name, "B")?;
                let q = to_cmatrix_arg(&args[2], name, "Q")?;
                let r = to_cmatrix_arg(&args[3], name, "R")?;
                validate_lqr_dims(name, &a, &b, &q, &r, None)?;
                require_positive_definite(&r, name)?;
                Ok((a, b, q, r, None))
            }
        }
        5 => {
            let a = to_cmatrix_arg(&args[0], name, "A")?;
            let b = to_cmatrix_arg(&args[1], name, "B")?;
            let q = to_cmatrix_arg(&args[2], name, "Q")?;
            let r = to_cmatrix_arg(&args[3], name, "R")?;
            let n = to_cmatrix_arg(&args[4], name, "N")?;
            validate_lqr_dims(name, &a, &b, &q, &r, Some(&n))?;
            require_positive_definite(&r, name)?;
            Ok((a, b, q, r, Some(n)))
        }
        _ => unreachable!("check_args_range already enforced"),
    }
}

fn extract_ss_ab(name: &str, v: &Value) -> Result<(CMatrix, CMatrix), ScriptError> {
    match v {
        Value::StateSpace { a, b, .. } => Ok(((**a).clone(), (**b).clone())),
        other => Err(ScriptError::type_err(format!(
            "{name}: first argument must be a state-space system or A matrix, got {}",
            other.type_name()
        ))),
    }
}

fn validate_lqr_dims(
    name: &str,
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    n: Option<&CMatrix>,
) -> Result<(), ScriptError> {
    let nn = a.nrows();
    if a.ncols() != nn {
        return Err(ScriptError::type_err(format!(
            "{name}: The A matrix must be square."
        )));
    }
    if b.nrows() != nn {
        return Err(ScriptError::type_err(format!(
            "{name}: The number of rows of B does not equal the number of rows of A."
        )));
    }
    let m = b.ncols();
    if q.nrows() != nn || q.ncols() != nn {
        return Err(ScriptError::type_err(format!(
            "{name}: The Q matrix must be the same size as the A matrix."
        )));
    }
    if r.nrows() != m || r.ncols() != m {
        return Err(ScriptError::type_err(format!(
            "{name}: The R matrix must be square with as many columns as B."
        )));
    }
    if let Some(nmat) = n {
        if nmat.nrows() != nn || nmat.ncols() != m {
            return Err(ScriptError::type_err(format!(
                "{name}: The N matrix must have as many rows as Q and as many columns as R."
            )));
        }
    }
    Ok(())
}

/// MATLAB: "The R matrix must be positive definite."
fn require_positive_definite(r: &CMatrix, name: &str) -> Result<(), ScriptError> {
    let m = r.nrows();
    if m != r.ncols() {
        return Err(ScriptError::type_err(format!(
            "{name}: The R matrix must be positive definite."
        )));
    }
    let mut h: CMatrix = Array2::zeros((m, m));
    for i in 0..m {
        for j in 0..m {
            h[[i, j]] = (r[[i, j]] + r[[j, i]].conj()) * 0.5;
        }
    }
    let eigs = rustlab_core::dense_eig::eigenvalues(&h).map_err(|e| {
        ScriptError::type_err(format!(
            "{name}: The R matrix must be positive definite ({e})."
        ))
    })?;
    if eigs.iter().any(|e| e.re <= 1e-12) {
        return Err(ScriptError::type_err(format!(
            "{name}: The R matrix must be positive definite."
        )));
    }
    Ok(())
}

/// Absorb cross-term N via Ā = A − B R⁻¹ N', Q̄ = Q − N R⁻¹ N'.
fn absorb_cross_term(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    n: Option<&CMatrix>,
    name: &str,
) -> Result<(CMatrix, CMatrix, CMatrix), ScriptError> {
    let r_inv =
        matrix_inv(r).map_err(|e| ScriptError::type_err(format!("{name}: R is singular: {e}")))?;
    let Some(nmat) = n else {
        return Ok((a.clone(), q.clone(), r_inv));
    };
    let nt: CMatrix = nmat.t().mapv(|c| c.conj()).to_owned();
    let rinv_nt = mat_mul_cx(&r_inv, &nt);
    let a_bar = a.clone() - mat_mul_cx(b, &rinv_nt);
    let n_rinv = mat_mul_cx(nmat, &r_inv);
    let q_bar = q.clone() - mat_mul_cx(&n_rinv, &nt);
    Ok((a_bar, q_bar, r_inv))
}

fn hermitize_real(p_cx: &CMatrix) -> CMatrix {
    let n = p_cx.nrows();
    let mut p: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            let v = (p_cx[[i, j]] + p_cx[[j, i]].conj()) / 2.0;
            p[[i, j]] = Complex::new(v.re, 0.0);
        }
    }
    p
}

fn basis_to_riccati(v_mat: &CMatrix, n: usize, name: &str) -> Result<CMatrix, ScriptError> {
    let mut v1: CMatrix = Array2::zeros((n, n));
    let mut v2: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            v1[[i, j]] = v_mat[[i, j]];
            v2[[i, j]] = v_mat[[n + i, j]];
        }
    }
    let v1_inv = matrix_inv(&v1).map_err(|e| {
        ScriptError::type_err(format!("{name}: eigenvector matrix V1 is singular: {e}"))
    })?;
    Ok(hermitize_real(&mat_mul_cx(&v2, &v1_inv)))
}

fn closed_loop_eigs(
    a: &CMatrix,
    b: &CMatrix,
    k: &CMatrix,
    name: &str,
) -> Result<CVector, ScriptError> {
    let bk = mat_mul_cx(b, k);
    let mut a_cl = a.clone();
    for i in 0..a.nrows() {
        for j in 0..a.ncols() {
            a_cl[[i, j]] -= bk[[i, j]];
        }
    }
    let cl = rustlab_core::dense_eig::eigenvalues(&a_cl)
        .map_err(|e| ScriptError::type_err(format!("{name}: closed-loop eig failed: {e}")))?;
    Ok(Array1::from_vec(cl))
}

/// Continuous LQR: K = R⁻¹(B'S + N'), S solves the CARE (with optional N).
fn lqr_gain_and_cost(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    n: Option<&CMatrix>,
    name: &str,
) -> Result<(CMatrix, CMatrix), ScriptError> {
    let (a_bar, q_bar, r_inv) = absorb_cross_term(a, b, q, r, n, name)?;
    let s = solve_care_core(&a_bar, b, &q_bar, r, &r_inv, name)?;
    let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
    let mut bt_s = mat_mul_cx(&bt, &s);
    if let Some(nmat) = n {
        let nt: CMatrix = nmat.t().mapv(|c| c.conj()).to_owned();
        bt_s = bt_s + nt;
    }
    let k = mat_mul_cx(&r_inv, &bt_s);
    Ok((k, s))
}

/// Discrete LQR: K = (R + B'SB)⁻¹(B'SA + N'), S solves the DARE.
fn dlqr_gain_and_cost(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    n: Option<&CMatrix>,
    name: &str,
) -> Result<(CMatrix, CMatrix), ScriptError> {
    let (a_bar, q_bar, _r_inv) = absorb_cross_term(a, b, q, r, n, name)?;
    let s = solve_dare_core(&a_bar, b, &q_bar, r, name)?;
    let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
    let bsb = mat_mul_cx(&mat_mul_cx(&bt, &s), b);
    let mut rhs = mat_mul_cx(&mat_mul_cx(&bt, &s), a);
    if let Some(nmat) = n {
        let nt: CMatrix = nmat.t().mapv(|c| c.conj()).to_owned();
        rhs = rhs + nt;
    }
    let r_plus = r.clone() + bsb;
    let r_plus_inv = matrix_inv(&r_plus)
        .map_err(|e| ScriptError::type_err(format!("{name}: (R+B'SB) is singular: {e}")))?;
    Ok((mat_mul_cx(&r_plus_inv, &rhs), s))
}

/// Add two real polynomials: result = p1 + k * p2.
/// Both in descending-power order; p2 is right-aligned (zero-padded left) if shorter.
fn poly_add_scaled(p1: &[f64], p2: &[f64], k: f64) -> Vec<f64> {
    let n = p1.len();
    let m = p2.len();
    let mut result = p1.to_vec();
    let offset = n.saturating_sub(m);
    for (i, &c) in p2.iter().enumerate() {
        let idx = offset + i;
        if idx < n {
            result[idx] += k * c;
        }
    }
    result
}

/// Reorder `new_roots` to minimise total displacement from `prev_roots` (greedy nearest-neighbour).
/// This keeps root trajectories continuous across K steps.
fn pair_roots_by_proximity(new_roots: Vec<C64>, prev: &[C64]) -> Vec<C64> {
    let n = prev.len().min(new_roots.len());
    let mut used = vec![false; new_roots.len()];
    let mut result = new_roots.clone();
    for i in 0..n {
        let best_j = new_roots
            .iter()
            .enumerate()
            .filter(|(j, _)| !used[*j])
            .min_by(|(_, a), (_, b)| {
                let da = (*a - prev[i]).norm();
                let db = (*b - prev[i]).norm();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(j, _)| j)
            .unwrap_or(i);
        result[i] = new_roots[best_j];
        used[best_j] = true;
    }
    result
}

fn builtin_rlocus(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rlocus", &args, 1)?;
    let (num, den) = match &args[0] {
        Value::TransferFn { num, den } => (num.clone(), den.clone()),
        other => {
            return Err(ScriptError::type_err(format!(
                "rlocus: expected tf, got {}",
                other.type_name()
            )))
        }
    };

    let n_poles = den.len().saturating_sub(1);
    if n_poles == 0 {
        return Err(ScriptError::runtime(
            "rlocus: system has no poles".to_string(),
        ));
    }
    let n_zeros = num.len().saturating_sub(1);
    if n_zeros >= n_poles {
        return Err(ScriptError::runtime(format!(
            "rlocus: TF must be proper (deg(num) < deg(den)), got {n_zeros} >= {n_poles}"
        )));
    }

    // Open-loop poles (K=0): roots of den, sorted by Im for stable initial ordering
    let ol_val = builtin_roots(vec![real_poly_to_value(&den)])?;
    let mut ol_poles: Vec<C64> = match ol_val {
        Value::Vector(v) => v.to_vec(),
        _ => {
            return Err(ScriptError::runtime(
                "rlocus: failed to compute poles".to_string(),
            ))
        }
    };
    ol_poles.sort_by(|a, b| a.im.partial_cmp(&b.im).unwrap_or(std::cmp::Ordering::Equal));

    // K sweep: log-spaced from 1e-3 to 1e4, 300 points
    let k_vals = logspace(1e-3, 1e4, 300);

    // trajectories[i] = sequence of (re, im) for root i across K
    let mut trajectories: Vec<Vec<(f64, f64)>> =
        ol_poles.iter().map(|p| vec![(p.re, p.im)]).collect();
    let mut prev_roots: Vec<C64> = ol_poles.clone();

    for &k in &k_vals {
        let combined = poly_add_scaled(&den, &num, k);
        let roots_val = match builtin_roots(vec![real_poly_to_value(&combined)]) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let roots: Vec<C64> = match roots_val {
            Value::Vector(v) => v.to_vec(),
            _ => continue,
        };
        if roots.len() != n_poles {
            continue;
        }
        let paired = pair_roots_by_proximity(roots, &prev_roots);
        for (i, r) in paired.iter().enumerate() {
            trajectories[i].push((r.re, r.im));
        }
        prev_roots = paired;
    }

    // Set up figure: full reset, then hold=true so all trajectories accumulate
    FIGURE.with(|fig| {
        let mut f = fig.borrow_mut();
        f.reset();
        let sp = f.current_mut();
        sp.title = "Root Locus".to_string();
        sp.xlabel = "Real".to_string();
        sp.ylabel = "Imaginary".to_string();
        f.hold = true;
    });

    for (i, traj) in trajectories.iter().enumerate() {
        let x: Vec<f64> = traj.iter().map(|&(re, _)| re).collect();
        let y: Vec<f64> = traj.iter().map(|&(_, im)| im).collect();
        push_xy_line(
            x,
            y,
            &format!("root {}", i + 1),
            "",
            Some(SeriesColor::cycle(i)),
            LineStyle::Solid,
        );
    }

    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

fn builtin_margin(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("margin", &args, 1)?;
    let (num, den) = match &args[0] {
        Value::TransferFn { num, den } => (num.clone(), den.clone()),
        other => {
            return Err(ScriptError::type_err(format!(
                "margin: expected tf, got {}",
                other.type_name()
            )))
        }
    };

    // Dense grid for accurate crossing detection
    let poles = builtin_roots(vec![real_poly_to_value(&den)])?;
    let w_nat = match &poles {
        Value::Vector(v) if !v.is_empty() => {
            v.iter().map(|c| c.norm()).fold(0.0f64, f64::max).max(1.0)
        }
        _ => 1.0,
    };
    let w_vec = logspace((w_nat * 0.001).max(1e-4), w_nat * 1000.0, 1000);
    let (mag_db, phase_deg) = bode_compute(&num, &den, &w_vec);

    // Gain crossover: |H| = 0 dB
    let wcp = find_crossing(&w_vec, &mag_db, 0.0);

    // Phase crossover: phase = -180°
    let wcg = find_crossing(&w_vec, &phase_deg, -180.0);

    // Gain margin = 1 / |H(jWcg)|
    let gm = if let Some(wc) = wcg {
        let jw = Complex::new(0.0, wc);
        let h = poly_eval_c(&num, jw) / poly_eval_c(&den, jw);
        if h.norm() > 1e-30 {
            1.0 / h.norm()
        } else {
            f64::INFINITY
        }
    } else {
        f64::INFINITY
    };

    // Phase margin = 180° + ∠H(jWcp)
    let pm = if let Some(wc) = wcp {
        let jw = Complex::new(0.0, wc);
        let h = poly_eval_c(&num, jw) / poly_eval_c(&den, jw);
        180.0 + h.arg().to_degrees()
    } else {
        f64::INFINITY
    };

    Ok(Value::Tuple(vec![
        Value::Scalar(gm),
        Value::Scalar(pm),
        Value::Scalar(wcg.unwrap_or(f64::INFINITY)),
        Value::Scalar(wcp.unwrap_or(f64::INFINITY)),
    ]))
}

// ─── ML / activation functions ──────────────────────────────────────────────

/// Real parts of a vector or matrix as one row-major `Vec`. A real-stored
/// buffer nothing else refers to (a temporary) is moved out, not copied.
fn owned_real_parts(v: Value) -> Vec<f64> {
    fn take<D: ndarray::Dimension>(a: Shared<ndarray::Array<C64, D>>) -> Vec<f64> {
        match Shared::into_real(a) {
            Ok(r) if r.is_standard_layout() => r.into_raw_vec_and_offset().0,
            Ok(r) => r.iter().copied().collect(),
            Err(c) => c.iter().map(|z| z.re).collect(),
        }
    }
    match v {
        Value::Vector(a) => take(a),
        Value::Matrix(m) => take(m),
        _ => unreachable!("softmax checks the type first"),
    }
}

/// The complex-storage softmax kernel this module used before real storage
/// (libm `exp`); kept as the reference the `rustlab_core::softmax` kernels
/// are tested against.
#[cfg(test)]
fn softmax_slice_inplace(slice: &mut [C64]) {
    let max_re = slice.iter().map(|c| c.re).fold(f64::NEG_INFINITY, f64::max);
    let mut sum = 0.0_f64;
    for x in slice.iter_mut() {
        let e = (x.re - max_re).exp();
        *x = Complex::new(e, 0.0);
        sum += e;
    }
    for x in slice.iter_mut() {
        x.re /= sum;
    }
}

/// Numerically-stable softmax over the real parts of the input.
///
/// Forms:
/// - `softmax(v)` — vector input; returns a probability vector summing to 1.
/// - `softmax(M)` / `softmax(M, dim)` — matrix input; softmax each row
///   (`dim=2`, default) or each column (`dim=1`) independently. Per-row
///   default matches the ML/transformer convention where rows are samples
///   and columns are categories — intentionally diverges from
///   `sum`/`mean`/`std` which default to dim=1, mirroring `layernorm`.
/// - 1-D-shaped matrices (1×N or N×1) are treated as vectors regardless of
///   `dim`, matching how `sum`/`mean`/`layernorm` handle the same shapes.
fn builtin_softmax(args: Vec<Value>) -> Result<Value, ScriptError> {
    // Softmax reads only real parts and its results have zero imaginary
    // parts, so every array result is real-stored.
    check_args_range("softmax", &args, 1, 2)?;
    match &args[0] {
        Value::Scalar(_) => {
            if args.len() > 1 {
                return Err(ScriptError::type_err(
                    "softmax: scalar form takes one argument".to_string(),
                ));
            }
            Ok(Value::Scalar(1.0))
        }
        Value::Vector(v) if Shared::len(v) > 0 => {
            if args.len() > 1 {
                return Err(ScriptError::type_err(
                    "softmax: vector form takes one argument".to_string(),
                ));
            }
            let mut data = owned_real_parts(args.into_iter().next().expect("one argument"));
            softmax::softmax_slice(&mut data);
            Ok(Value::real_vector(Array1::from_vec(data)))
        }
        Value::Matrix(m) => {
            let s = Shared::shape(m);
            let (nrows, ncols) = (s[0], s[1]);
            if nrows == 0 || ncols == 0 {
                return Err(ScriptError::type_err(
                    "softmax: matrix must be non-empty".to_string(),
                ));
            }
            // 1-D-shaped matrix routes through the vector formula so
            // softmax([1;2;3]) == softmax of the same as a vector.
            if nrows == 1 || ncols == 1 {
                if args.len() > 1 {
                    return Err(ScriptError::type_err(
                        "softmax: 1-D-shaped matrix takes one argument".to_string(),
                    ));
                }
                let mut data = owned_real_parts(args.into_iter().next().expect("one argument"));
                softmax::softmax_slice(&mut data);
                return Ok(Value::real_matrix(
                    Array2::from_shape_vec((nrows, ncols), data)
                        .expect("preserves 1-D matrix shape"),
                ));
            }
            // 2-D matrix: optional dim (default 2 = per-row, ML convention).
            let dim = if args.len() == 2 {
                let d = args[1]
                    .to_scalar()
                    .map_err(|e| ScriptError::type_err(format!("softmax: dim: {}", e)))?
                    as i64;
                if d != 1 && d != 2 {
                    return Err(ScriptError::type_err(format!(
                        "softmax: dim must be 1 or 2, got {}",
                        d
                    )));
                }
                d as usize
            } else {
                2
            };
            let mut out = owned_real_parts(args.into_iter().next().expect("one argument"));
            match dim {
                2 => softmax::softmax_rows(&mut out, ncols),
                1 => softmax::softmax_cols(&mut out, ncols),
                _ => unreachable!(),
            }
            Ok(Value::real_matrix(
                Array2::from_shape_vec((nrows, ncols), out).expect("same shape"),
            ))
        }
        other => Err(ScriptError::type_err(format!(
            "softmax: argument must be a non-empty vector, matrix, or scalar (got {})",
            other.type_name()
        ))),
    }
}

/// relu(x) — rectified linear unit: max(0, x), element-wise.
fn builtin_relu(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value(
        "relu",
        args,
        |x: f64| x.max(0.0),
        |c: Complex<f64>| Complex::new(c.re.max(0.0), 0.0),
    )
}

fn gelu_scalar(x: f64) -> f64 {
    // Standard tanh approximation used by most deep-learning frameworks:
    //   GELU(x) = 0.5 * x * (1 + tanh(sqrt(2/π) * (x + 0.044715 * x³)))
    let c = (2.0_f64 / std::f64::consts::PI).sqrt();
    0.5 * x * (1.0 + (c * (x + 0.044715 * x.powi(3))).tanh())
}

/// gelu(x) — Gaussian error linear unit, element-wise.
fn builtin_gelu(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("gelu", args, gelu_scalar, |c: Complex<f64>| {
        Complex::new(gelu_scalar(c.re), 0.0)
    })
}

/// d/dx of [`gelu_scalar`], the tanh approximation:
///   u = √(2/π)·(x + 0.044715·x³),  du/dx = √(2/π)·(1 + 3·0.044715·x²)
///   GELU'(x) = 0.5·(1 + tanh u) + 0.5·x·(1 − tanh² u)·du/dx
fn gelu_grad_scalar(x: f64) -> f64 {
    // `x * (x * x)` and `t * t` are what `powi(3)` / `powi(2)` compute,
    // bit for bit, but stay inline (`powi` can lower to a library call).
    let c = (2.0_f64 / std::f64::consts::PI).sqrt();
    let x2 = x * x;
    let th = (c * (x + 0.044715 * (x * x2))).tanh();
    let du = c * (1.0 + 0.044715 * 3.0 * x2);
    0.5 * (1.0 + th) + 0.5 * x * (1.0 - th * th) * du
}

/// gelu_grad(x) — derivative of `gelu`, element-wise (backpropagation).
fn builtin_gelu_grad(args: Vec<Value>) -> Result<Value, ScriptError> {
    apply_scalar_fn_to_value("gelu_grad", args, gelu_grad_scalar, |c: Complex<f64>| {
        Complex::new(gelu_grad_scalar(c.re), 0.0)
    })
}

/// Layer-normalise a flat slice in place: `(x - mean) / sqrt(var + eps)`,
/// population variance (divide by N). Single owner of the formula, used by
/// both the vector and matrix forms of `layernorm`.
fn layernorm_slice_inplace(slice: &mut [C64], eps: f64) {
    let n = slice.len() as f64;
    let mean: C64 = slice.iter().copied().sum::<C64>() / n;
    let variance: f64 = slice.iter().map(|&x| (x - mean).norm_sqr()).sum0() / n;
    let std_dev = (variance + eps).sqrt();
    for x in slice.iter_mut() {
        *x = (*x - mean) / std_dev;
    }
}

/// Layer normalisation: `(x - mean) / sqrt(var + eps)`, population variance.
///
/// Forms:
/// - `layernorm(v)` / `layernorm(v, eps)` — vector input; normalise across
///   all elements. Unchanged from the original signature.
/// - `layernorm(M)` / `layernorm(M, dim)` / `layernorm(M, dim, eps)` —
///   matrix input; normalise each row (`dim=2`, default) or each column
///   (`dim=1`) independently. Per-row default matches the ML/transformer
///   convention where rows are samples and columns are features —
///   intentionally diverges from `sum`/`mean`/`std` which default to dim=1.
/// - 1-D-shaped matrices (1×N or N×1) are treated as vectors regardless of
///   `dim`, matching how `sum`/`mean` handle the same shapes.
fn builtin_layernorm(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("layernorm", &args, 1, 3)?;
    match &args[0] {
        Value::Scalar(_) => {
            // Single scalar: mean == s, variance == 0; layernorm collapses to 0.
            Ok(Value::Scalar(0.0))
        }
        Value::Vector(v) if !v.is_empty() => {
            if args.len() > 2 {
                return Err(ScriptError::type_err(
                    "layernorm: vector form takes at most 2 args (v[, eps])".to_string(),
                ));
            }
            let eps = if args.len() == 2 {
                args[1].to_scalar().map_err(ScriptError::type_err)?
            } else {
                1e-5
            };
            let mut data: Vec<C64> = v.iter().copied().collect();
            layernorm_slice_inplace(&mut data, eps);
            Ok(Value::Vector(Array1::from_vec(data).into()))
        }
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            if nrows == 0 || ncols == 0 {
                return Err(ScriptError::type_err(
                    "layernorm: matrix must be non-empty".to_string(),
                ));
            }
            // 1-D-shaped matrix routes through the vector formula so
            // layernorm([1;2;3]) == layernorm of the same as a vector.
            if nrows == 1 || ncols == 1 {
                if args.len() > 2 {
                    return Err(ScriptError::type_err(
                        "layernorm: 1-D-shaped matrix takes at most 2 args (M[, eps])".to_string(),
                    ));
                }
                let eps = if args.len() == 2 {
                    args[1].to_scalar().map_err(ScriptError::type_err)?
                } else {
                    1e-5
                };
                let mut data: Vec<C64> = m.iter().copied().collect();
                layernorm_slice_inplace(&mut data, eps);
                return Ok(Value::Matrix(
                    Array2::from_shape_vec((nrows, ncols), data)
                        .expect("preserves 1-D matrix shape")
                        .into(),
                ));
            }
            // 2-D matrix: optional dim (default 2 = per-row, ML convention)
            // and optional eps follow.
            let dim = if args.len() >= 2 {
                let d = args[1]
                    .to_scalar()
                    .map_err(|e| ScriptError::type_err(format!("layernorm: dim: {}", e)))?
                    as i64;
                if d != 1 && d != 2 {
                    return Err(ScriptError::type_err(format!(
                        "layernorm: dim must be 1 or 2, got {}",
                        d
                    )));
                }
                d as usize
            } else {
                2
            };
            let eps = if args.len() == 3 {
                args[2]
                    .to_scalar()
                    .map_err(|e| ScriptError::type_err(format!("layernorm: eps: {}", e)))?
            } else {
                1e-5
            };
            let mut out: CMatrix = (**m).clone();
            match dim {
                2 => {
                    for i in 0..nrows {
                        let mut row: Vec<C64> = (0..ncols).map(|j| out[[i, j]]).collect();
                        layernorm_slice_inplace(&mut row, eps);
                        for j in 0..ncols {
                            out[[i, j]] = row[j];
                        }
                    }
                }
                1 => {
                    for j in 0..ncols {
                        let mut col: Vec<C64> = (0..nrows).map(|i| out[[i, j]]).collect();
                        layernorm_slice_inplace(&mut col, eps);
                        for i in 0..nrows {
                            out[[i, j]] = col[i];
                        }
                    }
                }
                _ => unreachable!(),
            }
            Ok(Value::Matrix(out.into()))
        }
        other => Err(ScriptError::type_err(format!(
            "layernorm: argument must be a non-empty vector, matrix, or scalar (got {})",
            other.type_name()
        ))),
    }
}

// ─── bar builtin ─────────────────────────────────────────────────────────────

/// bar(y)  or  bar(x, y)  or  bar(x, y, "title")  or  bar(y, "title")
/// bar(M)  or  bar(x, M)  or  bar(x, M, "title")  — grouped bar chart (each column = group)
/// bar(labels, y)  or  bar(labels, y, "title")  — categorical bar chart with string array labels
fn builtin_bar(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 3 {
        return Err(ScriptError::type_err(
            "bar: expected bar(y), bar(x,y), bar(labels,y), bar(M), bar(x,M), or bar(...,title)"
                .to_string(),
        ));
    }
    let mut args = args;
    flatten_column_matrix_args(&mut args);
    warn_non_finite_plot_data("bar", &args);
    // Categorical bar chart: bar({"A","B","C"}, [10,20,30]) or bar(labels, y, "title")
    if let Value::StringArray(labels) = &args[0] {
        if args.len() < 2 {
            return Err(ScriptError::type_err(
                "bar: string array labels require a y-data argument".to_string(),
            ));
        }
        let y_data: Vec<f64> = to_real_vector(&args[1])?.to_vec();
        if labels.len() != y_data.len() {
            return Err(ScriptError::type_err(format!(
                "bar: labels length ({}) must match y-data length ({})",
                labels.len(),
                y_data.len()
            )));
        }
        let title = if args.len() > 2 {
            args[2].to_str().unwrap_or_default()
        } else {
            String::new()
        };
        let x_data: Vec<f64> = (1..=labels.len()).map(|i| i as f64).collect();
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            if !fig.hold {
                fig.current_mut().clear_2d_overlays();
                fig.current_mut().title.clear();
            }
            let color = fig.next_color();
            let sp = fig.current_mut();
            if !title.is_empty() && sp.title.is_empty() {
                sp.title = title;
            }
            sp.x_labels = Some(labels.clone());
            sp.series.push(rustlab_plot::Series {
                label: "bar".to_string(),
                x_data,
                y_data,
                color,
                style: LineStyle::Solid,
                kind: rustlab_plot::PlotKind::Bar,
                y_err_neg: None,
                y_err_pos: None,
                markers: false,
            });
        });
        finish_plot(render_figure_terminal())?;
        sync_figure_outputs();
        return Ok(Value::None);
    }
    // Check if the y-data argument is a matrix (grouped bar chart)
    let y_arg_idx = if args.len() >= 2 && !matches!(&args[1], Value::Str(_)) {
        1
    } else {
        0
    };
    if let Value::Matrix(m) = &args[y_arg_idx] {
        let x_data: Vec<f64> = if y_arg_idx == 1 {
            to_real_vector(&args[0])?.to_vec()
        } else {
            (0..m.nrows()).map(|i| i as f64).collect()
        };
        let title = if args.len() > y_arg_idx + 1 {
            args[y_arg_idx + 1].to_str().unwrap_or_default()
        } else {
            String::new()
        };
        // Each column is a group
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            if !fig.hold {
                fig.current_mut().clear_2d_overlays();
                fig.current_mut().title.clear();
            }
            for col in 0..m.ncols() {
                let y_data: Vec<f64> = m.column(col).iter().map(|c| c.re).collect();
                let color = fig.next_color();
                let sp = fig.current_mut();
                if !title.is_empty() && sp.title.is_empty() {
                    sp.title = title.clone();
                }
                sp.series.push(rustlab_plot::Series {
                    label: format!("group{}", col + 1),
                    x_data: x_data.clone(),
                    y_data,
                    color,
                    style: LineStyle::Solid,
                    kind: rustlab_plot::PlotKind::Bar,
                    y_err_neg: None,
                    y_err_pos: None,
                    markers: false,
                });
            }
        });
        finish_plot(render_figure_terminal())?;
        sync_figure_outputs();
        return Ok(Value::None);
    }
    let (x_data, y_data, title) = extract_xy_with_title(&args, "bar")?;
    push_xy_bar(x_data, y_data, "", &title, None); // no default legend
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

// ─── scatter builtin ──────────────────────────────────────────────────────────

/// scatter(x, y)  or  scatter(x, y, "title")
fn builtin_scatter(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 {
        return Err(ScriptError::type_err(
            "scatter: expected scatter(x, y), scatter(x, y, title), or \
             scatter(x, y, \"label\", \"...\", \"color\", \"...\")"
                .to_string(),
        ));
    }
    let mut args = args;
    flatten_column_matrix_args(&mut args);
    let xv = to_real_vector(&args[0])?;
    let yv = to_real_vector(&args[1])?;
    if xv.len() != yv.len() {
        return Err(ScriptError::type_err(format!(
            "scatter: x length ({}) must match y length ({})",
            xv.len(),
            yv.len()
        )));
    }
    // Trailing arguments follow plot()'s convention: a lone string is a title
    // (or a colour spec), anything longer is key/value options. Before this,
    // scatter took a title and nothing else, so a scatter could not be given a
    // legend entry at all — the type-name auto-label was the only thing that
    // ever put one in a legend, and dropping that left the overlay idiom
    // (labelled curve + scatter marking the operating point) as an
    // unexplained dot.
    let (opts, title) = parse_trailing_plot_args("scatter", &args[2..]);
    let label = opts.label.as_deref().unwrap_or("");
    let x_data: Vec<f64> = xv.to_vec();
    let y_data: Vec<f64> = yv.to_vec();
    push_xy_scatter(x_data, y_data, label, &title, opts.color);
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

// ─── Shared extraction helpers ─────────────────────────────────────────────

/// Extract (x_data, y_data, title) from `bar(y)`, `bar(x,y)`, `bar(y,title)`,
/// `bar(x,y,title)` style argument lists.
fn extract_xy_with_title(
    args: &[Value],
    name: &str,
) -> Result<(Vec<f64>, Vec<f64>, String), ScriptError> {
    match args {
        // bar(y)
        [y] => {
            let yv = to_real_vector(y)?;
            let x_data: Vec<f64> = (0..yv.len()).map(|i| i as f64).collect();
            Ok((x_data, yv.to_vec(), String::new()))
        }
        // bar(x, y) or bar(y, "title")
        [a, b] => {
            if let Ok(title) = b.to_str() {
                let yv = to_real_vector(a)?;
                let x_data: Vec<f64> = (0..yv.len()).map(|i| i as f64).collect();
                Ok((x_data, yv.to_vec(), title))
            } else {
                let xv = to_real_vector(a)?;
                let yv = to_real_vector(b)?;
                check_xy_lengths(name, xv.len(), yv.len())?;
                Ok((xv.to_vec(), yv.to_vec(), String::new()))
            }
        }
        // bar(x, y, "title")
        [x, y, t] => {
            let xv = to_real_vector(x)?;
            let yv = to_real_vector(y)?;
            check_xy_lengths(name, xv.len(), yv.len())?;
            let title = arg_str(&t)?;
            Ok((xv.to_vec(), yv.to_vec(), title))
        }
        _ => Err(ScriptError::type_err(format!(
            "{name}: wrong number of arguments"
        ))),
    }
}

/// Mismatched x/y used to be silently zipped to the shorter length,
/// dropping data off the end of a chart with no warning.
fn check_xy_lengths(name: &str, x_len: usize, y_len: usize) -> Result<(), ScriptError> {
    if x_len != y_len {
        return Err(ScriptError::type_err(format!(
            "{name}: x length ({x_len}) must match y length ({y_len})"
        )));
    }
    Ok(())
}

// ─── Controls Bootcamp builtins ───────────────────────────────────────────────

/// logspace(a, b, n) — n log-spaced points from 10^a to 10^b.
fn builtin_logspace(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("logspace", &args, 3)?;
    let a = args[0]
        .to_scalar()
        .map_err(|_| ScriptError::type_err("logspace: a must be a real scalar".to_string()))?;
    let b = args[1]
        .to_scalar()
        .map_err(|_| ScriptError::type_err("logspace: b must be a real scalar".to_string()))?;
    let n = match &args[2] {
        Value::Scalar(s) => (*s as usize).max(1),
        other => {
            return Err(ScriptError::type_err(format!(
                "logspace: n must be a scalar, got {}",
                other.type_name()
            )))
        }
    };
    let vals: CVector = Array1::from_iter((0..n).map(|i| {
        let t = if n == 1 {
            0.0
        } else {
            i as f64 / (n - 1) as f64
        };
        Complex::new(10.0_f64.powf(a + t * (b - a)), 0.0)
    }));
    Ok(Value::Vector(vals.into()))
}

/// lyap(A, Q) — solves A*X + X*A' + Q = 0 for X via Kronecker vectorization.
fn builtin_lyap(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("lyap", &args, 2)?;
    let a = to_cmatrix_arg(&args[0], "lyap", "A")?;
    let q = to_cmatrix_arg(&args[1], "lyap", "Q")?;
    let x = lyap_solve(&a, &q).map_err(|e| ScriptError::runtime(e))?;
    Ok(Value::Matrix(x.into()))
}

/// Internal Lyapunov solver: A*X + X*A' + Q = 0.
fn lyap_solve(a: &CMatrix, q: &CMatrix) -> Result<CMatrix, String> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err(format!("lyap: A must be square (got {}×{})", n, a.ncols()));
    }
    if q.nrows() != n || q.ncols() != n {
        return Err(format!(
            "lyap: Q must be {}×{} (got {}×{})",
            n,
            n,
            q.nrows(),
            q.ncols()
        ));
    }
    if n > 50 {
        eprintln!(
            "lyap: warning: n={} — Kronecker approach is O(n^4); consider smaller systems",
            n
        );
    }
    let n2 = n * n;
    let mut km: CMatrix = Array2::zeros((n2, n2));
    for i in 0..n {
        for j in 0..n {
            for k in 0..n {
                // AX term: K[i*n+k, j*n+k] += A[i,j]
                km[[i * n + k, j * n + k]] += a[[i, j]];
                // XA' term: K[i*n+k, i*n+j] += conj(A[k,j])
                km[[i * n + k, i * n + j]] += a[[k, j]].conj();
            }
        }
    }
    let mut q_col: CMatrix = Array2::zeros((n2, 1));
    for i in 0..n {
        for j in 0..n {
            q_col[[i * n + j, 0]] = q[[i, j]];
        }
    }
    let km_inv = matrix_inv(&km)
        .map_err(|e| format!("lyap: coefficient matrix singular ({e}); system may be unstable"))?;
    let x_col = mat_mul_cx(&km_inv, &q_col.mapv(|c| -c));
    let mut x: CMatrix = Array2::zeros((n, n));
    for i in 0..n {
        for j in 0..n {
            x[[i, j]] = x_col[[i * n + j, 0]];
        }
    }
    Ok(x)
}

/// gram(A, B, type) — controllability ("c") or observability ("o") Gramian via lyap.
/// For "c": A*W + W*A' + B*B' = 0  (B is n×m input matrix)
/// For "o": A'*W + W*A + C'*C = 0  (C is p×n output matrix)
/// If C is passed as a vector it is treated as a 1×n row (1 output).
fn builtin_gram(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gram", &args, 3)?;
    let a = to_cmatrix_arg(&args[0], "gram", "A")?;
    let kind = arg_str(&args[2])?;
    let n = a.nrows();

    let w = match kind.as_str() {
        "c" => {
            let b = to_cmatrix_arg(&args[1], "gram", "B")?;
            let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
            lyap_solve(&a, &mat_mul_cx(&b, &bt)).map_err(|e| ScriptError::runtime(e))?
        }
        "o" => {
            // C may arrive as a column vector (from script [1,0]) — transpose to row
            let c_raw = to_cmatrix_arg(&args[1], "gram", "C")?;
            let c: CMatrix = if c_raw.nrows() == n && c_raw.ncols() != n {
                // Looks like it came in as a column — treat as 1×n row
                c_raw.t().mapv(|x| x.conj()).to_owned()
            } else {
                c_raw
            };
            let at: CMatrix = a.t().mapv(|x| x.conj()).to_owned();
            let ct: CMatrix = c.t().mapv(|x| x.conj()).to_owned();
            lyap_solve(&at, &mat_mul_cx(&ct, &c)).map_err(|e| ScriptError::runtime(e))?
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "gram: type must be \"c\" or \"o\", got {:?}",
                other
            )))
        }
    };
    Ok(Value::Matrix(w.into()))
}

/// Eigenvectors (2n×n) of the `n` stable eigenvalues (`Re λ < 0`) of the
/// Hamiltonian `ham`, most negative real part first. Shared by `lqr` and
/// `care`; columns come from the dense eigendecomposition (Schur-based),
/// so repeated stable eigenvalues get independent vectors.
fn hamiltonian_stable_basis(ham: &CMatrix, n: usize, name: &str) -> Result<CMatrix, ScriptError> {
    let (vals, vecs) = rustlab_core::dense_eig::eig(ham, true).map_err(|e| {
        ScriptError::type_err(format!("{name}: Hamiltonian eigenvalues failed: {e}"))
    })?;
    let vecs = vecs.expect("eig returns vectors when asked");
    let mut stable: Vec<usize> = (0..vals.len()).filter(|&k| vals[k].re < -1e-10).collect();
    if stable.len() < n {
        return Err(ScriptError::type_err(format!(
            "{name}: found only {} stable Hamiltonian eigenvalues (need {n}); \
             system may not be stabilizable",
            stable.len()
        )));
    }
    stable.sort_by(|&a, &b| vals[a].re.total_cmp(&vals[b].re));
    let rows = ham.nrows();
    Ok(Array2::from_shape_fn((rows, n), |(i, c)| {
        vecs[[i, stable[c]]]
    }))
}

/// Symplectic eigenvectors for |λ| < 1 of the discrete Riccati matrix.
fn symplectic_stable_basis(z: &CMatrix, n: usize, name: &str) -> Result<CMatrix, ScriptError> {
    let (vals, vecs) = rustlab_core::dense_eig::eig(z, true).map_err(|e| {
        ScriptError::type_err(format!("{name}: symplectic eigenvalues failed: {e}"))
    })?;
    let vecs = vecs.expect("eig returns vectors when asked");
    let mut stable: Vec<(usize, f64)> = (0..vals.len())
        .filter(|&k| vals[k].norm() < 1.0 - 1e-10)
        .map(|k| (k, vals[k].norm()))
        .collect();
    if stable.len() < n {
        return Err(ScriptError::type_err(format!(
            "{name}: found only {} stable symplectic eigenvalues (need {n}); \
             system may not be stabilizable",
            stable.len()
        )));
    }
    // Smallest magnitude first for a deterministic column order.
    stable.sort_by(|a, b| a.1.total_cmp(&b.1));
    let rows = z.nrows();
    Ok(Array2::from_shape_fn((rows, n), |(i, c)| {
        vecs[[i, stable[c].0]]
    }))
}

/// CARE via Hamiltonian eigendecomposition (no cross term; caller absorbs N).
fn solve_care_core(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    r_inv: &CMatrix,
    name: &str,
) -> Result<CMatrix, ScriptError> {
    let n = a.nrows();
    let _ = r; // R enters through r_inv / caller validation
    let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
    let g = mat_mul_cx(&mat_mul_cx(b, r_inv), &bt);
    let two_n = 2 * n;
    let mut ham: CMatrix = Array2::zeros((two_n, two_n));
    for i in 0..n {
        for j in 0..n {
            ham[[i, j]] = a[[i, j]];
            ham[[i, n + j]] = -g[[i, j]];
            ham[[n + i, j]] = -q[[i, j]];
            ham[[n + i, n + j]] = -a[[j, i]].conj();
        }
    }
    let v_mat = hamiltonian_stable_basis(&ham, n, name)?;
    basis_to_riccati(&v_mat, n, name)
}

fn solve_care(a: &CMatrix, b: &CMatrix, q: &CMatrix, r: &CMatrix) -> Result<CMatrix, ScriptError> {
    let r_inv =
        matrix_inv(r).map_err(|e| ScriptError::type_err(format!("care: R is singular: {e}")))?;
    solve_care_core(a, b, q, r, &r_inv, "care")
}

/// DARE via symplectic eigendecomposition when A is invertible; otherwise
/// value iteration. Shared by `dlqr` and `dare`.
fn solve_dare_core(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    name: &str,
) -> Result<CMatrix, ScriptError> {
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::type_err(format!("{name}: A must be square")));
    }
    match matrix_inv(a) {
        Ok(a_inv) => {
            // Symplectic form (Laub):
            //   Z = [ A + G A^{-H} Q ,  −G A^{-H} ;
            //        −A^{-H} Q       ,   A^{-H}   ]
            // with G = B R⁻¹ B'.
            let r_inv = matrix_inv(r)
                .map_err(|e| ScriptError::type_err(format!("{name}: R is singular: {e}")))?;
            let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
            let g = mat_mul_cx(&mat_mul_cx(b, &r_inv), &bt);
            let a_inv_h: CMatrix = a_inv.t().mapv(|c| c.conj()).to_owned();
            let aih_q = mat_mul_cx(&a_inv_h, q);
            let g_aih = mat_mul_cx(&g, &a_inv_h);
            let g_aih_q = mat_mul_cx(&g, &aih_q);
            let two_n = 2 * n;
            let mut z: CMatrix = Array2::zeros((two_n, two_n));
            for i in 0..n {
                for j in 0..n {
                    z[[i, j]] = a[[i, j]] + g_aih_q[[i, j]];
                    z[[i, n + j]] = -g_aih[[i, j]];
                    z[[n + i, j]] = -aih_q[[i, j]];
                    z[[n + i, n + j]] = a_inv_h[[i, j]];
                }
            }
            let v_mat = symplectic_stable_basis(&z, n, name)?;
            basis_to_riccati(&v_mat, n, name)
        }
        Err(_) => solve_dare_value_iteration(a, b, q, r, name),
    }
}

fn solve_dare_value_iteration(
    a: &CMatrix,
    b: &CMatrix,
    q: &CMatrix,
    r: &CMatrix,
    name: &str,
) -> Result<CMatrix, ScriptError> {
    let n = a.nrows();
    let at: CMatrix = a.t().mapv(|c| c.conj()).to_owned();
    let bt: CMatrix = b.t().mapv(|c| c.conj()).to_owned();
    let mut p = q.clone();
    for _ in 0..5000 {
        let pb = mat_mul_cx(&p, b);
        let s_inv = matrix_inv(&(r.clone() + mat_mul_cx(&bt, &pb)))
            .map_err(|e| ScriptError::type_err(format!("{name}: (R+B'PB) singular: {e}")))?;
        let pa = mat_mul_cx(&p, a);
        let k = mat_mul_cx(&s_inv, &mat_mul_cx(&bt, &pa));
        let p_new = mat_mul_cx(&at, &pa) - mat_mul_cx(&mat_mul_cx(&at, &pb), &k) + q.clone();
        let diff: f64 = (0..n)
            .flat_map(|i| (0..n).map(move |j| (i, j)))
            .map(|(i, j)| (p_new[[i, j]] - p[[i, j]]).norm())
            .fold(0.0_f64, f64::max);
        p = p_new;
        if diff < 1e-12 {
            break;
        }
    }
    Ok(hermitize_real(&p))
}

/// care(A, B, Q, R) — solves A'P + PA - PBR⁻¹B'P + Q = 0 for P.
fn builtin_care(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("care", &args, 4)?;
    let a = to_cmatrix_arg(&args[0], "care", "A")?;
    let b = to_cmatrix_arg(&args[1], "care", "B")?;
    let q = to_cmatrix_arg(&args[2], "care", "Q")?;
    let r = to_cmatrix_arg(&args[3], "care", "R")?;
    Ok(Value::Matrix(solve_care(&a, &b, &q, &r)?.into()))
}

/// dare(A, B, Q, R) — solves the discrete algebraic Riccati equation for P.
fn builtin_dare(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("dare", &args, 4)?;
    let a = to_cmatrix_arg(&args[0], "dare", "A")?;
    let b = to_cmatrix_arg(&args[1], "dare", "B")?;
    let q = to_cmatrix_arg(&args[2], "dare", "Q")?;
    let r = to_cmatrix_arg(&args[3], "dare", "R")?;
    Ok(Value::Matrix(
        solve_dare_core(&a, &b, &q, &r, "dare")?.into(),
    ))
}

/// place(A, B, poles) — Ackermann's formula (SISO only).
/// Returns K (length-n vector) such that eig(A - B*K) ≈ poles.
fn builtin_place(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("place", &args, 3)?;
    let a = to_cmatrix_arg(&args[0], "place", "A")?;
    let b = to_cmatrix_arg(&args[1], "place", "B")?;
    let poles = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let n = a.nrows();
    if a.ncols() != n {
        return Err(ScriptError::type_err("place: A must be square".to_string()));
    }
    if b.ncols() != 1 {
        return Err(ScriptError::type_err(format!(
            "place: only SISO supported (B must be n×1, got n×{})",
            b.ncols()
        )));
    }
    if b.nrows() != n {
        return Err(ScriptError::type_err(format!(
            "place: B rows={} but A is {}×{}",
            b.nrows(),
            n,
            n
        )));
    }
    if poles.len() != n {
        return Err(ScriptError::type_err(format!(
            "place: {} poles but A is {}×{}",
            poles.len(),
            n,
            n
        )));
    }

    // Controllability matrix
    let mut cols: Vec<CMatrix> = vec![b.clone()];
    for _ in 1..n {
        cols.push(a.dot(cols.last().unwrap()));
    }
    let ctrb_data: Vec<C64> = (0..n)
        .flat_map(|r| cols.iter().map(move |col| col[[r, 0]]))
        .collect();
    let ctrb_inv = matrix_inv(
        &Array2::from_shape_vec((n, n), ctrb_data)
            .map_err(|e| ScriptError::runtime(e.to_string()))?,
    )
    .map_err(|e| ScriptError::type_err(format!("place: not controllable: {}", e)))?;

    // Characteristic polynomial from desired poles
    let mut poly: Vec<C64> = vec![Complex::new(1.0, 0.0)];
    for &r in poles.iter() {
        let mut new_poly = vec![Complex::new(0.0, 0.0); poly.len() + 1];
        for (k, &c) in poly.iter().enumerate() {
            new_poly[k] += c;
            new_poly[k + 1] -= r * c;
        }
        poly = new_poly;
    }

    // Evaluate p(A) via Horner
    let mut pa: CMatrix = Array2::eye(n);
    for k in 1..=n {
        pa = mat_mul_cx(&pa, &a);
        let ck = poly[k];
        for i in 0..n {
            pa[[i, i]] += ck;
        }
    }

    // K = e_n' * inv(ctrb) * p(A)
    let mut en: CMatrix = Array2::zeros((1, n));
    en[[0, n - 1]] = Complex::new(1.0, 0.0);
    let k_mat = mat_mul_cx(&mat_mul_cx(&en, &ctrb_inv), &pa);
    Ok(Value::Vector(
        Array1::from_iter((0..n).map(|j| k_mat[[0, j]])).into(),
    ))
}

/// freqresp(A, B, C, D, w) — H(jω) = C*(jω*I-A)^{-1}*B + D evaluated at each ω in w.
/// Returns complex vector (SISO) or complex matrix outputs×freqs (MIMO).
/// C may be passed as a vector (treated as a 1×n row output matrix).
fn builtin_freqresp(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("freqresp", &args, 5)?;
    let a = to_cmatrix_arg(&args[0], "freqresp", "A")?;
    let b = to_cmatrix_arg(&args[1], "freqresp", "B")?;
    let c_raw = to_cmatrix_arg(&args[2], "freqresp", "C")?;
    let n = a.nrows();
    // If C came in as a vector it becomes n×1; treat as 1×n row instead.
    let c = if c_raw.nrows() == n && c_raw.ncols() == 1 {
        c_raw.t().mapv(|x| x.conj()).to_owned()
    } else {
        c_raw
    };
    let d = to_cmatrix_arg(&args[3], "freqresp", "D")?;
    let w_val = args[4].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let np = c.nrows();
    let nw = w_val.len();
    if a.ncols() != n {
        return Err(ScriptError::type_err(
            "freqresp: A must be square".to_string(),
        ));
    }
    let eye_n: CMatrix = Array2::eye(n);
    let mut h_mat: CMatrix = Array2::zeros((np, nw));
    for (k, &w_c) in w_val.iter().enumerate() {
        let jw = Complex::new(0.0, w_c.re);
        let mut jwia: CMatrix = eye_n.mapv(|x| x * jw);
        for i in 0..n {
            for j in 0..n {
                jwia[[i, j]] -= a[[i, j]];
            }
        }
        let jwia_inv = matrix_inv(&jwia).map_err(|e| {
            ScriptError::runtime(format!("freqresp: singular at ω={:.4}: {}", w_c.re, e))
        })?;
        let cb = mat_mul_cx(&c, &mat_mul_cx(&jwia_inv, &b));
        for p in 0..np {
            h_mat[[p, k]] = cb[[p, 0]] + d[[p, 0]];
        }
    }
    if np == 1 {
        Ok(Value::Vector(h_mat.row(0).to_owned().into()))
    } else {
        Ok(Value::Matrix(h_mat.into()))
    }
}

/// svd(A) / svd(A, "econ") — singular value decomposition.
///
/// `s = svd(A)` returns the singular values (length `min(m, n)`, descending).
/// `[U, s, V] = svd(A)` returns full factors: `U` is `m×m`, `V` is `n×n`,
/// and `s` is still that vector (not an `m×n` diagonal matrix).
/// `svd(A, "econ")` or `svd(A, 0)` returns the thin factors `U` `m×k` and
/// `V` `n×k` (`k = min(m, n)`), so `U * diag(s) * V'` reconstructs `A`
/// for every shape. The full factors of a non-square matrix reconstruct
/// as `U(:, 1:k) * diag(s) * V(:, 1:k)'`.
fn builtin_svd(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 2 {
        return Err(ScriptError::type_err(
            "svd: expected svd(A) or svd(A, \"econ\")".to_string(),
        ));
    }
    let econ = if args.len() == 2 {
        svd_wants_economy(&args[1])?
    } else {
        false
    };
    let a = to_cmatrix_arg(&args[0], "svd", "A")?;
    let (mut u, sigma, mut v) = svd_full(&a)?;
    let k = sigma.len();
    if econ {
        u = take_columns(&u, k);
        v = take_columns(&v, k);
    }
    let sigma_vec =
        Value::Vector(Array1::from_iter(sigma.iter().map(|&s| Complex::new(s, 0.0))).into());
    if nargout < 2 {
        return Ok(sigma_vec);
    }
    Ok(Value::Tuple(vec![
        Value::Matrix(u.into()),
        sigma_vec,
        Value::Matrix(v.into()),
    ]))
}

/// `pinv(A)` / `pinv(A, tol)` — Moore-Penrose pseudoinverse from the SVD.
///
/// `B` is `n×m` for an `m×n` `A`, with `A*B*A ≈ A`. Singular values at or
/// below `tol` are treated as zero. The default tolerance is
/// `max(m, n) * eps * σ_max`. `pinv(0)` is 0.
fn builtin_pinv(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() || args.len() > 2 {
        return Err(ScriptError::type_err(
            "pinv: expected pinv(A) or pinv(A, tol)".to_string(),
        ));
    }
    let scalar_in = matches!(args[0], Value::Scalar(_) | Value::Complex(_));
    let a = to_cmatrix_arg(&args[0], "pinv", "A")?;
    let (m, n) = (a.nrows(), a.ncols());
    let (u, sigma, v) = svd_full(&a)?;
    let smax = sigma.first().copied().unwrap_or(0.0);
    let tol = if args.len() == 2 {
        let t = arg_f64(&args[1])?;
        if !t.is_finite() || t < 0.0 {
            return Err(ScriptError::type_err(format!(
                "pinv: tol must be a non-negative finite number, got {t}"
            )));
        }
        t
    } else {
        (m.max(n) as f64) * f64::EPSILON * smax
    };
    let mut b = Array2::<C64>::zeros((n, m));
    let k = sigma.len();
    for t in 0..k {
        if sigma[t] > tol {
            let inv_s = 1.0 / sigma[t];
            for j in 0..n {
                for i in 0..m {
                    b[[j, i]] += v[[j, t]] * inv_s * u[[i, t]].conj();
                }
            }
        }
    }
    if scalar_in {
        let z = b[[0, 0]];
        return Ok(if z.im.abs() < 1e-12 {
            Value::Scalar(z.re)
        } else {
            Value::Complex(z)
        });
    }
    Ok(Value::Matrix(b.into()))
}

fn svd_wants_economy(arg: &Value) -> Result<bool, ScriptError> {
    match arg {
        Value::Scalar(x) if *x == 0.0 => Ok(true),
        Value::Str(s) if s.eq_ignore_ascii_case("econ") || s.eq_ignore_ascii_case("economy") => {
            Ok(true)
        }
        other => Err(ScriptError::type_err(format!(
            "svd: second argument must be \"econ\" or 0, got {}",
            other.type_name()
        ))),
    }
}

fn take_columns(a: &Array2<C64>, k: usize) -> Array2<C64> {
    let k = k.min(a.ncols());
    Array2::from_shape_fn((a.nrows(), k), |(i, j)| a[[i, j]])
}

/// Full SVD: `U` is `m×m`, `sigma` has length `k = min(m, n)` (descending,
/// non-negative), `V` is `n×n`. Built from the Hermitian eigendecomposition
/// of the smaller Gram matrix (`A Aᴴ` when `m ≤ n`, else `Aᴴ A`), so a wide
/// matrix never indexes a left-singular vector past its row count.
pub(crate) fn svd_full(a: &CMatrix) -> Result<(Array2<C64>, Vec<f64>, Array2<C64>), ScriptError> {
    if a.iter().any(|c| !c.re.is_finite() || !c.im.is_finite()) {
        return Err(ScriptError::runtime(
            "svd: matrix entries must be finite".to_string(),
        ));
    }
    let (m, n) = (a.nrows(), a.ncols());
    if m == 0 || n == 0 {
        return Ok((Array2::eye(m), Vec::new(), Array2::eye(n)));
    }
    let k = m.min(n);
    // Smaller Gram. `left` means its eigenvectors are the left singular vectors.
    let (gram, left) = if m <= n {
        (gram_aah(a), true)
    } else {
        (gram_aha(a), false)
    };
    let (evals, evecs) = hermitian_eigh(&gram)?;
    let mut order: Vec<usize> = (0..evals.len()).collect();
    order.sort_by(|&p, &q| {
        evals[q]
            .partial_cmp(&evals[p])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut sigma = Vec::with_capacity(k);
    for &idx in order.iter().take(k) {
        let lam = evals[idx];
        if !lam.is_finite() {
            return Err(ScriptError::runtime(
                "svd: eigensolver produced a non-finite eigenvalue".to_string(),
            ));
        }
        sigma.push(lam.max(0.0).sqrt());
    }
    let smax = sigma.first().copied().unwrap_or(0.0);
    let tol = (m.max(n) as f64) * f64::EPSILON * smax;

    let mut u = Array2::<C64>::zeros((m, m));
    let mut v = Array2::<C64>::zeros((n, n));
    if left {
        for col in 0..k {
            let src = order[col];
            for r in 0..m {
                u[[r, col]] = evecs[[r, src]];
            }
            normalize_column(&mut u, col);
        }
        let mut v_filled = vec![false; n];
        for col in 0..k {
            if sigma[col] > tol {
                for r in 0..n {
                    let mut acc = C64::new(0.0, 0.0);
                    for i in 0..m {
                        acc += a[[i, r]].conj() * u[[i, col]];
                    }
                    v[[r, col]] = acc / sigma[col];
                }
                normalize_column(&mut v, col);
                v_filled[col] = true;
            }
        }
        complete_orthonormal(&mut v, &v_filled);
    } else {
        for col in 0..k {
            let src = order[col];
            for r in 0..n {
                v[[r, col]] = evecs[[r, src]];
            }
            normalize_column(&mut v, col);
        }
        let mut u_filled = vec![false; m];
        for col in 0..k {
            if sigma[col] > tol {
                for r in 0..m {
                    let mut acc = C64::new(0.0, 0.0);
                    for j in 0..n {
                        acc += a[[r, j]] * v[[j, col]];
                    }
                    u[[r, col]] = acc / sigma[col];
                }
                normalize_column(&mut u, col);
                u_filled[col] = true;
            }
        }
        complete_orthonormal(&mut u, &u_filled);
    }
    Ok((u, sigma, v))
}

fn gram_aah(a: &CMatrix) -> Array2<C64> {
    let (m, n) = (a.nrows(), a.ncols());
    let mut g = Array2::<C64>::zeros((m, m));
    for i in 0..m {
        for j in 0..=i {
            let mut acc = C64::new(0.0, 0.0);
            for k in 0..n {
                acc += a[[i, k]] * a[[j, k]].conj();
            }
            g[[i, j]] = acc;
            if i != j {
                g[[j, i]] = acc.conj();
            }
        }
    }
    g
}

fn gram_aha(a: &CMatrix) -> Array2<C64> {
    let (m, n) = (a.nrows(), a.ncols());
    let mut g = Array2::<C64>::zeros((n, n));
    for i in 0..n {
        for j in 0..=i {
            let mut acc = C64::new(0.0, 0.0);
            for k in 0..m {
                acc += a[[k, i]].conj() * a[[k, j]];
            }
            g[[i, j]] = acc;
            if i != j {
                g[[j, i]] = acc.conj();
            }
        }
    }
    g
}

/// Eigenpairs of a Hermitian matrix. Real input uses Jacobi directly.
/// Complex input is embedded in a real symmetric matrix of twice the
/// size; each eigenvalue is doubled there, so duplicate eigenvectors
/// (overlap above 0.5) are dropped.
fn hermitian_eigh(g: &Array2<C64>) -> Result<(Vec<f64>, Array2<C64>), ScriptError> {
    let p = g.nrows();
    let max_im = g.iter().map(|c| c.im.abs()).fold(0.0_f64, f64::max);
    let max_re = g.iter().map(|c| c.re.abs()).fold(0.0_f64, f64::max);
    if max_im <= 1e-12 * max_re.max(1.0) {
        let real = Array2::from_shape_fn((p, p), |(i, j)| g[[i, j]].re);
        let (evals, evecs) = rustlab_core::sparse_eig::sym_eig_jacobi(&real);
        let c = Array2::from_shape_fn((p, p), |(i, j)| Complex::new(evecs[[i, j]], 0.0));
        return Ok((evals, c));
    }
    let c2 = 2 * p;
    let mut emb = Array2::<f64>::zeros((c2, c2));
    for i in 0..p {
        for j in 0..p {
            let (re, im) = (g[[i, j]].re, g[[i, j]].im);
            emb[[i, j]] = re;
            emb[[i + p, j + p]] = re;
            emb[[i, j + p]] = -im;
            emb[[i + p, j]] = im;
        }
    }
    let (evals, evecs) = rustlab_core::sparse_eig::sym_eig_jacobi(&emb);
    let mut order: Vec<usize> = (0..c2).collect();
    order.sort_by(|&a, &b| {
        evals[b]
            .partial_cmp(&evals[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut chosen_evals = Vec::with_capacity(p);
    let mut chosen: Vec<Vec<C64>> = Vec::with_capacity(p);
    for ci in order {
        if chosen.len() == p {
            break;
        }
        let mut z = vec![C64::new(0.0, 0.0); p];
        let mut nrm = 0.0_f64;
        for r in 0..p {
            z[r] = Complex::new(evecs[[r, ci]], evecs[[r + p, ci]]);
            nrm += z[r].norm_sqr();
        }
        let nrm = nrm.sqrt();
        if nrm < 1e-14 {
            continue;
        }
        for z_r in &mut z {
            *z_r /= nrm;
        }
        let duplicate = chosen.iter().any(|prev| {
            let dot: C64 = prev.iter().zip(z.iter()).map(|(a, b)| a.conj() * b).sum();
            dot.norm() > 0.5
        });
        if duplicate {
            continue;
        }
        chosen_evals.push(evals[ci]);
        chosen.push(z);
    }
    if chosen.len() != p {
        return Err(ScriptError::runtime(
            "svd: Hermitian eigensolver did not produce a full basis".to_string(),
        ));
    }
    let mut out = Array2::<C64>::zeros((p, p));
    for (col, vec) in chosen.into_iter().enumerate() {
        for r in 0..p {
            out[[r, col]] = vec[r];
        }
    }
    Ok((chosen_evals, out))
}

fn normalize_column(a: &mut Array2<C64>, col: usize) {
    let nrm = (0..a.nrows()).map(|r| a[[r, col]].norm_sqr()).sum0().sqrt();
    if nrm > 0.0 {
        for r in 0..a.nrows() {
            a[[r, col]] /= nrm;
        }
    }
}

/// Fill every column that is not already an orthonormal singular vector
/// by modified Gram-Schmidt against the columns that are, trying the
/// standard basis until one survives.
fn complete_orthonormal(a: &mut Array2<C64>, filled: &[bool]) {
    let (rows, cols) = a.dim();
    let mut filled = filled.to_vec();
    if filled.len() < cols {
        filled.resize(cols, false);
    }
    for col in 0..cols {
        if filled[col] {
            continue;
        }
        for basis in 0..rows {
            let mut cand = vec![C64::new(0.0, 0.0); rows];
            cand[basis] = C64::new(1.0, 0.0);
            for c in 0..cols {
                if !filled[c] {
                    continue;
                }
                let mut dot = C64::new(0.0, 0.0);
                for r in 0..rows {
                    dot += a[[r, c]].conj() * cand[r];
                }
                for r in 0..rows {
                    cand[r] -= dot * a[[r, c]];
                }
            }
            let nrm = cand.iter().map(|z| z.norm_sqr()).sum0().sqrt();
            if nrm > 1e-10 {
                for r in 0..rows {
                    a[[r, col]] = cand[r] / nrm;
                }
                filled[col] = true;
                break;
            }
        }
    }
}

// ─── Streaming DSP ────────────────────────────────────────────────────────────

/// `state_init(n)` — allocate a FIR history buffer of n zeros.
/// n should be length(h) - 1 where h is the filter coefficient vector.
fn builtin_state_init(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("state_init", &args, 1)?;
    let n = arg_usize(&args[0])?;
    let buf = vec![C64::new(0.0, 0.0); n];
    Ok(Value::FirState(Arc::new(Mutex::new(buf))))
}

/// `filter_stream(frame, h, state)` — overlap-save FIR frame processing.
/// Returns `[output_frame, state]` (same Arc, not a copy).
///
/// Algorithm:
///   extended = [history..., frame...]   (length M-1 + N)
///   output[i] = Σ_k h[k] * extended[i + M-1 - k]   for i in 0..N
///   history  ← last M-1 samples of extended (= frame[N-M+1 .. N])
fn builtin_filter_stream(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("filter_stream", &args, 3)?;

    let frame = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let h = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let state = match &args[2] {
        Value::FirState(arc) => Arc::clone(arc),
        other => {
            return Err(ScriptError::type_err(format!(
                "filter_stream: expected fir_state for arg 3, got {}",
                other.type_name()
            )))
        }
    };

    let m = h.len(); // number of taps
    let n = frame.len(); // frame size

    if m == 0 {
        return Err(ScriptError::runtime(
            "filter_stream: h must be non-empty".to_string(),
        ));
    }
    if n == 0 {
        return Err(ScriptError::runtime(
            "filter_stream: frame must be non-empty".to_string(),
        ));
    }

    let history_len = m - 1;
    let mut history = state.lock().unwrap();

    if history.len() != history_len {
        return Err(ScriptError::runtime(format!(
            "filter_stream: state length {} does not match length(h)-1 = {} \
             (hint: use state_init(length(h)-1))",
            history.len(),
            history_len
        )));
    }

    // Build extended input: [history | frame]
    let mut extended = Vec::with_capacity(history_len + n);
    extended.extend_from_slice(&history);
    extended.extend(frame.iter().copied());

    // Compute N valid output samples via direct convolution inner product
    let mut output = Vec::with_capacity(n);
    for i in 0..n {
        let mut sum = C64::new(0.0, 0.0);
        for (k, &hk) in h.iter().enumerate() {
            sum += hk * extended[i + history_len - k];
        }
        output.push(sum);
    }

    // Update history: last M-1 samples of extended = frame[N-M+1 .. N]
    // (equivalently extended[N .. N+M-1])
    if history_len > 0 {
        history.copy_from_slice(&extended[n..n + history_len]);
    }
    drop(history); // release lock before building return value

    let out_vec: CVector = Array1::from_vec(output);
    let arc_clone = Arc::clone(&state);
    Ok(Value::Tuple(vec![
        Value::Vector(out_vec.into()),
        Value::FirState(arc_clone),
    ]))
}

// ─── stdin/stdout Audio I/O ──────────────────────────────────────────────────

/// `audio_in(sr, n)` — create an audio input metadata handle (no hardware opened).
fn builtin_audio_in(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("audio_in", &args, 2)?;
    let sample_rate = arg_f64(&args[0])?;
    let frame_size = arg_usize(&args[1])?;
    Ok(Value::AudioIn {
        sample_rate,
        frame_size,
    })
}

/// `audio_out(sr, n)` — create an audio output metadata handle (no hardware opened).
fn builtin_audio_out(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("audio_out", &args, 2)?;
    let sample_rate = arg_f64(&args[0])?;
    let frame_size = arg_usize(&args[1])?;
    Ok(Value::AudioOut {
        sample_rate,
        frame_size,
    })
}

/// `audio_read(adc)` — read one frame of f32-LE PCM from stdin.
/// Blocks until the full frame is available.
fn builtin_audio_read(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("audio_read", &args, 1)?;
    let frame_size = match &args[0] {
        Value::AudioIn { frame_size, .. } => *frame_size,
        other => {
            return Err(ScriptError::type_err(format!(
                "audio_read: expected audio_in, got {}",
                other.type_name()
            )))
        }
    };
    let mut buf = vec![0u8; frame_size * 4];
    match std::io::stdin().lock().read_exact(&mut buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
            return Err(ScriptError::AudioEof);
        }
        Err(e) => return Err(ScriptError::runtime(format!("audio_read: {e}"))),
    };
    let cvec: CVector = Array1::from_iter(buf.chunks_exact(4).map(|b| {
        let s = f32::from_le_bytes(b.try_into().unwrap());
        C64::new(s as f64, 0.0)
    }));
    Ok(Value::Vector(cvec.into()))
}

/// `audio_write(dac, frame)` — write one frame of f32-LE PCM to stdout.
/// Only the real part of each sample is written.
fn builtin_audio_write(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("audio_write", &args, 2)?;
    match &args[0] {
        Value::AudioOut { .. } => {}
        other => {
            return Err(ScriptError::type_err(format!(
                "audio_write: expected audio_out, got {}",
                other.type_name()
            )))
        }
    };
    let frame = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let mut out = std::io::stdout().lock();
    for c in frame.iter() {
        out.write_all(&(c.re as f32).to_le_bytes())
            .map_err(|e| ScriptError::runtime(format!("audio_write: {e}")))?;
    }
    out.flush()
        .map_err(|e| ScriptError::runtime(format!("audio_write flush: {e}")))?;
    Ok(Value::None)
}

// ─── Live plotting ─────────────────────────────────────────────────────────

/// `figure_live(rows, cols)` — open a persistent live terminal plot.
/// Returns a `Value::LiveFigure` handle.  Errors if stdout is not a tty.
fn builtin_figure_live(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("figure_live", &args, 2)?;
    let rows = args[0].to_usize().map_err(|e| ScriptError::runtime(e))?;
    let cols = args[1].to_usize().map_err(|e| ScriptError::runtime(e))?;

    // --plot none: refuse before either backend is consulted — the user
    // explicitly opted out of interactive plotting, regardless of whether a
    // viewer happens to be running on this host.
    if rustlab_plot::plot_context() == rustlab_plot::PlotContext::Headless {
        return Err(ScriptError::runtime(
            rustlab_plot::PlotError::HeadlessDisabled.to_string(),
        ));
    }

    // When the viewer feature is enabled, try to connect to a running
    // rustlab-viewer first.  Fall back to ratatui if the viewer is not up.
    #[cfg(feature = "viewer")]
    {
        if let Some(vf) = rustlab_plot::ViewerFigure::connect(rows, cols) {
            let boxed: Box<dyn LivePlot> = Box::new(vf);
            return Ok(Value::LiveFigure(Arc::new(Mutex::new(Some(boxed)))));
        }
    }

    let fig = LiveFigure::new(rows, cols).map_err(|e| match e {
        rustlab_plot::PlotError::Interrupted => ScriptError::Interrupted,
        other => ScriptError::runtime(other.to_string()),
    })?;
    let boxed: Box<dyn LivePlot> = Box::new(fig);
    Ok(Value::LiveFigure(Arc::new(Mutex::new(Some(boxed)))))
}

/// `plot_update(fig, panel, y)` or `plot_update(fig, panel, x, y)` —
/// replace the data in the given 1-based panel.  Does not redraw.
fn builtin_plot_update(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("plot_update", &args, 3, 4)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "plot_update: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    let panel = args[1]
        .to_usize()
        .map_err(|e| ScriptError::runtime(e))?
        .saturating_sub(1); // 1-based → 0-based
    let (x, y) = if args.len() == 4 {
        let x = args[2]
            .to_cvector()
            .map_err(|e| ScriptError::runtime(e))?
            .iter()
            .map(|c| c.re)
            .collect::<Vec<_>>();
        let y = args[3]
            .to_cvector()
            .map_err(|e| ScriptError::runtime(e))?
            .iter()
            .map(|c| c.re)
            .collect::<Vec<_>>();
        (x, y)
    } else {
        let y = args[2]
            .to_cvector()
            .map_err(|e| ScriptError::runtime(e))?
            .iter()
            .map(|c| c.re)
            .collect::<Vec<_>>();
        let x = (1..=y.len()).map(|i| i as f64).collect::<Vec<_>>();
        (x, y)
    };
    fig.lock()
        .unwrap()
        .as_mut()
        .ok_or_else(|| ScriptError::runtime("plot_update: figure is closed".to_string()))?
        .update_panel(panel, x, y);
    Ok(Value::None)
}

/// `plot_update_heatmap(fig, panel, matrix)` —
/// `plot_update_heatmap(fig, panel, matrix, colormap)` —
/// `plot_update_heatmap(fig, panel, matrix, colormap, vmin, vmax)` —
/// replace the heatmap on a 1-based live panel. Matrix rows are the
/// vertical axis (low row at the bottom under `axis("xy")`), cols are
/// the horizontal axis. Optional colormap defaults to `"viridis"`;
/// `vmin`/`vmax` pin the colour range when both are passed.
fn builtin_plot_update_heatmap(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("plot_update_heatmap", &args, 3, 6)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "plot_update_heatmap: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    let panel = args[1]
        .to_usize()
        .map_err(|e| ScriptError::runtime(e))?
        .saturating_sub(1);
    let matrix_complex = match &args[2] {
        Value::Matrix(m) => (**m).clone(),
        Value::Vector(v) => {
            let n = v.len();
            ndarray::Array2::from_shape_fn((n, 1), |(i, _)| v[i])
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "plot_update_heatmap: matrix arg must be a matrix or vector, got {}",
                other.type_name()
            )))
        }
    };
    let colormap = if args.len() >= 4 {
        arg_str(&args[3])?
    } else {
        "viridis".to_string()
    };
    let vmin = if args.len() >= 5 {
        Some(arg_f64(&args[4])?)
    } else {
        None
    };
    let vmax = if args.len() >= 6 {
        Some(arg_f64(&args[5])?)
    } else {
        None
    };
    // Convert complex -> real via `.re` (caller is expected to supply
    // a real-valued display matrix; an imaginary part is treated as
    // "user already collapsed magnitudes themselves").
    let (rows, cols) = (matrix_complex.nrows(), matrix_complex.ncols());
    let mut real = ndarray::Array2::<f64>::zeros((rows, cols));
    for r in 0..rows {
        for c in 0..cols {
            real[(r, c)] = matrix_complex[(r, c)].re;
        }
    }
    fig.lock()
        .unwrap()
        .as_mut()
        .ok_or_else(|| ScriptError::runtime("plot_update_heatmap: figure is closed".to_string()))?
        .update_panel_heatmap(
            panel,
            &real,
            &colormap,
            vmin,
            vmax,
            rustlab_plot::HeatmapOrigin::Lower,
        );
    Ok(Value::None)
}

/// `plot_limits(fig, panel, xlim, ylim)` — set fixed axis limits on a live panel.
/// Pass `[lo, hi]` vectors.  Use `[-200, 0]` for typical dB range.
fn builtin_plot_limits(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("plot_limits", &args, 4)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "plot_limits: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    let panel = args[1]
        .to_usize()
        .map_err(|e| ScriptError::runtime(e))?
        .saturating_sub(1);
    let xlim_v = args[2].to_cvector().map_err(|e| ScriptError::runtime(e))?;
    let ylim_v = args[3].to_cvector().map_err(|e| ScriptError::runtime(e))?;
    let xlim = if xlim_v.len() >= 2 {
        (Some(xlim_v[0].re), Some(xlim_v[1].re))
    } else {
        (None, None)
    };
    let ylim = if ylim_v.len() >= 2 {
        (Some(ylim_v[0].re), Some(ylim_v[1].re))
    } else {
        (None, None)
    };
    fig.lock()
        .unwrap()
        .as_mut()
        .ok_or_else(|| ScriptError::runtime("plot_limits: figure is closed".to_string()))?
        .set_panel_limits(panel, xlim, ylim);
    Ok(Value::None)
}

/// `plot_labels(fig, panel, title, xlabel, ylabel)` — set title and axis labels
/// on a live figure panel.
fn builtin_plot_labels(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("plot_labels", &args, 5)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "plot_labels: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    let panel = args[1]
        .to_usize()
        .map_err(|e| ScriptError::runtime(e))?
        .saturating_sub(1);
    let title = arg_str(&args[2])?;
    let xlabel = arg_str(&args[3])?;
    let ylabel = arg_str(&args[4])?;
    fig.lock()
        .unwrap()
        .as_mut()
        .ok_or_else(|| ScriptError::runtime("plot_labels: figure is closed".to_string()))?
        .set_panel_labels(panel, &title, &xlabel, &ylabel);
    Ok(Value::None)
}

/// `figure_draw(fig)` — flush all panel data to the terminal in one refresh.
fn builtin_figure_draw(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("figure_draw", &args, 1)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "figure_draw: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    let result = fig
        .lock()
        .unwrap()
        .as_mut()
        .ok_or_else(|| ScriptError::runtime("figure_draw: figure is closed".to_string()))?
        .redraw();
    match result {
        Ok(()) => Ok(Value::None),
        Err(rustlab_plot::PlotError::Interrupted) => Err(ScriptError::Interrupted),
        Err(e) => Err(ScriptError::runtime(e.to_string())),
    }
}

/// `figure_close(fig)` — restore the terminal and release the figure.
/// After this call the figure handle is inert; further draw/update calls error.
///
/// Note: this releases an animation-style `LiveFigure` handle. To dismiss
/// regular figures from the figure store (the kind returned by `figure()`),
/// use `close` / `close all` instead.
fn builtin_figure_close(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("figure_close", &args, 1)?;
    let Value::LiveFigure(fig) = &args[0] else {
        return Err(ScriptError::runtime(format!(
            "figure_close: expected live_figure, got {}",
            args[0].type_name()
        )));
    };
    // .take() drops the LiveFigure, firing Drop → disable_raw_mode + LeaveAlternateScreen.
    fig.lock().unwrap().take();
    Ok(Value::None)
}

/// `close` / `close()` — dismiss the current figure.
/// `close(N)` — dismiss figure with numeric handle `N`.
/// `close("all")` / `close all` — dismiss every open figure.
///
/// Removes the figure from the multi-figure store and, when the figure is
/// rendering through `rustlab-viewer`, sends the viewer a `Close` (or
/// `Reset` for `all`) so its window goes away. Closing the active figure
/// falls back to the most recently used remaining figure, or to a fresh
/// anonymous workspace when the store is empty.
fn builtin_close(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        let id = rustlab_plot::current_figure_id();
        if id != 0 {
            rustlab_plot::close_figure(id);
        }
        return Ok(Value::None);
    }
    if args.len() > 1 {
        return Err(ScriptError::type_err(format!(
            "close: expected 0 or 1 argument, got {}",
            args.len()
        )));
    }
    match &args[0] {
        Value::Str(s) => {
            if s.eq_ignore_ascii_case("all") {
                rustlab_plot::close_all_figures();
                Ok(Value::None)
            } else {
                Err(ScriptError::type_err(format!(
                    "close: unknown string argument {:?} (use \"all\" or a numeric ID)",
                    s
                )))
            }
        }
        Value::Scalar(n) => {
            if !n.is_finite() || *n <= 0.0 || n.fract() != 0.0 {
                return Err(ScriptError::type_err(format!(
                    "close: figure ID must be a positive integer, got {}",
                    n
                )));
            }
            let id = *n as u32;
            rustlab_plot::close_figure(id);
            Ok(Value::None)
        }
        Value::Complex(c) => {
            if c.im.abs() > 1e-12 {
                return Err(ScriptError::type_err(
                    "close: figure ID must be real-valued".to_string(),
                ));
            }
            let n = c.re;
            if !n.is_finite() || n <= 0.0 || n.fract() != 0.0 {
                return Err(ScriptError::type_err(format!(
                    "close: figure ID must be a positive integer, got {}",
                    n
                )));
            }
            rustlab_plot::close_figure(n as u32);
            Ok(Value::None)
        }
        other => Err(ScriptError::type_err(format!(
            "close: expected figure ID or \"all\", got {}",
            other.type_name()
        ))),
    }
}

/// `mag2db(X)` — convert magnitude to dB: 20·log10(|X|), floored at −200 dB.
/// The 1e-10 floor prevents −inf from appearing in output, mapping silence to −200 dB.
fn builtin_mag2db(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("mag2db", &args, 1)?;
    match &args[0] {
        Value::Scalar(x) => Ok(Value::Scalar(20.0 * x.abs().max(1e-10).log10())),
        Value::Complex(c) => Ok(Value::Scalar(20.0 * c.norm().max(1e-10).log10())),
        Value::Vector(v) => {
            let out: CVector = v
                .iter()
                .map(|c| Complex::new(20.0 * c.norm().max(1e-10).log10(), 0.0))
                .collect();
            Ok(Value::Vector(out.into()))
        }
        Value::Matrix(m) => {
            let out = m.mapv(|c| Complex::new(20.0 * c.norm().max(1e-10).log10(), 0.0));
            Ok(Value::Matrix(out.into()))
        }
        other => Err(ScriptError::runtime(format!(
            "mag2db: expected numeric, got {}",
            other.type_name()
        ))),
    }
}

// ─── Sparse builtins ──────────────────────────────────────────────────────────

/// `sparse(I, J, V, m, n)` — build sparse matrix from index/value vectors (1-based).
/// `sparse(A)` — convert dense matrix/vector/scalar to sparse.
fn builtin_sparse(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() == 1 {
        // Dense → sparse conversion
        return match &args[0] {
            Value::Vector(v) => Ok(Value::SparseVector(SparseVec::from_dense(v))),
            Value::Matrix(m) => Ok(Value::SparseMatrix(SparseMat::from_dense(m))),
            Value::Scalar(n) => {
                let c = Complex::new(*n, 0.0);
                let m = Array2::from_elem((1, 1), c);
                Ok(Value::SparseMatrix(SparseMat::from_dense(&m)))
            }
            Value::Complex(c) => {
                let m = Array2::from_elem((1, 1), *c);
                Ok(Value::SparseMatrix(SparseMat::from_dense(&m)))
            }
            Value::SparseVector(_) | Value::SparseMatrix(_) => Ok(args.into_iter().next().unwrap()),
            other => Err(ScriptError::type_err(format!(
                "sparse: cannot convert {} to sparse",
                other.type_name()
            ))),
        };
    }
    check_args("sparse", &args, 5)?;
    let i_vec = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let j_vec = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let v_vec = args[2].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let m = arg_usize(&args[3])?;
    let n = arg_usize(&args[4])?;
    if i_vec.len() != j_vec.len() || i_vec.len() != v_vec.len() {
        return Err(ScriptError::runtime(
            "sparse: I, J, V must have the same length".to_string(),
        ));
    }
    let mut entries = Vec::with_capacity(i_vec.len());
    for k in 0..i_vec.len() {
        let ri = i_vec[k].re as usize;
        let ci = j_vec[k].re as usize;
        if ri < 1 || ri > m {
            return Err(ScriptError::runtime(format!(
                "sparse: row index {} out of range [1, {}]",
                ri, m
            )));
        }
        if ci < 1 || ci > n {
            return Err(ScriptError::runtime(format!(
                "sparse: col index {} out of range [1, {}]",
                ci, n
            )));
        }
        entries.push((ri - 1, ci - 1, v_vec[k]));
    }
    Ok(Value::SparseMatrix(SparseMat::new(m, n, entries)))
}

/// `sparsevec(I, V, n)` — build sparse vector from index/value vectors (1-based).
fn builtin_sparsevec(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("sparsevec", &args, 3)?;
    let i_vec = args[0].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let v_vec = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let n = arg_usize(&args[2])?;
    if i_vec.len() != v_vec.len() {
        return Err(ScriptError::runtime(
            "sparsevec: I and V must have the same length".to_string(),
        ));
    }
    let mut entries = Vec::with_capacity(i_vec.len());
    for k in 0..i_vec.len() {
        let idx = i_vec[k].re as usize;
        if idx < 1 || idx > n {
            return Err(ScriptError::runtime(format!(
                "sparsevec: index {} out of range [1, {}]",
                idx, n
            )));
        }
        entries.push((idx - 1, v_vec[k]));
    }
    Ok(Value::SparseVector(SparseVec::new(n, entries)))
}

/// `speye(n)` — n×n sparse identity matrix.
///
/// Carries `OrderingHint::Identity`: a diagonal matrix has zero fill
/// under any ordering, and the canonical use case is shifting a
/// grid Laplacian (`L + α·speye(N)`) where identity ordering remains
/// optimal across the addition.
fn builtin_speye(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("speye", &args, 1)?;
    let n = arg_usize(&args[0])?;
    let entries: Vec<_> = (0..n).map(|i| (i, i, Complex::new(1.0, 0.0))).collect();
    Ok(Value::SparseMatrix(SparseMat {
        rows: n,
        cols: n,
        entries,
        ordering_hint: Some(rustlab_core::OrderingHint::Identity),
    }))
}

/// `spzeros(m, n)` — m×n all-zero sparse matrix.
///
/// Carries `OrderingHint::Identity`: a zero matrix factors trivially
/// under any ordering, and propagating Identity through arithmetic
/// (e.g. `spzeros(N, N) + L`) preserves the natural-ordering choice
/// the user asked for via the `L` operand.
fn builtin_spzeros(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("spzeros", &args, 2)?;
    let m = arg_usize(&args[0])?;
    let n = arg_usize(&args[1])?;
    Ok(Value::SparseMatrix(SparseMat {
        rows: m,
        cols: n,
        entries: Vec::new(),
        ordering_hint: Some(rustlab_core::OrderingHint::Identity),
    }))
}

/// `nnz(S)` — number of non-zero entries (for dense, returns numel).
fn builtin_nnz(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("nnz", &args, 1)?;
    let count = match &args[0] {
        Value::SparseVector(sv) => sv.nnz(),
        Value::SparseMatrix(sm) => sm.nnz(),
        Value::Vector(v) => v.len(),
        Value::Matrix(m) => m.nrows() * m.ncols(),
        Value::Scalar(_) | Value::Complex(_) => 1,
        other => {
            return Err(ScriptError::type_err(format!(
                "nnz: unsupported type {}",
                other.type_name()
            )))
        }
    };
    Ok(Value::Scalar(count as f64))
}

/// `issparse(x)` — returns 1 if x is sparse, 0 otherwise.
fn builtin_issparse(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("issparse", &args, 1)?;
    let is = matches!(&args[0], Value::SparseVector(_) | Value::SparseMatrix(_));
    Ok(Value::Scalar(if is { 1.0 } else { 0.0 }))
}

/// `full(S)` — convert sparse to dense. Dense inputs pass through.
fn builtin_full(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("full", &args, 1)?;
    match args.into_iter().next().unwrap() {
        Value::SparseVector(sv) => {
            let v = sv.to_dense().map_err(|_| too_large("full", &[sv.len]))?;
            Ok(Value::Vector(v.into()))
        }
        Value::SparseMatrix(sm) => {
            let m = sm
                .to_dense()
                .map_err(|_| too_large("full", &[sm.rows, sm.cols]))?;
            Ok(Value::Matrix(m.into()))
        }
        other => Ok(other), // identity for dense
    }
}

/// `nonzeros(S)` — return a vector of the non-zero values in storage order.
fn builtin_nonzeros(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("nonzeros", &args, 1)?;
    match &args[0] {
        Value::SparseVector(sv) => {
            let vals: Vec<C64> = sv.entries.iter().map(|&(_, v)| v).collect();
            Ok(Value::Vector(Array1::from_vec(vals).into()))
        }
        Value::SparseMatrix(sm) => {
            let vals: Vec<C64> = sm.entries.iter().map(|&(_, _, v)| v).collect();
            Ok(Value::Vector(Array1::from_vec(vals).into()))
        }
        other => Err(ScriptError::type_err(format!(
            "nonzeros: expected sparse, got {}",
            other.type_name()
        ))),
    }
}

/// `find(X)` — 1-based positions of nonzero elements.
///
/// For dense vectors, returns a vector of 1-based element indices.
/// For dense matrices, returns a vector of 1-based **column-major** linear
/// indices (octave/matlab convention): element `M(i, j)` lands at linear
/// index `(j - 1) * nrows + i`.
/// For sparse vectors, returns the tuple `[I, V]`.
/// For sparse matrices, returns the tuple `[I, J, V]`.
/// Nargout-aware dispatch for `find`:
///   nargout == 1 (default): linear (column-major) indices for dense input;
///                           `[I, V]` tuple for sparse vectors,
///                           `[I, J, V]` for sparse matrices.
///   nargout == 2 on dense matrix: `[I, J]` row+col subscripts (1-based).
///   nargout == 2 on dense vector: `[I, V]` indices + values.
///   nargout >= 3 on dense matrix: `[I, J, V]` row + col + nonzero values.
fn builtin_find_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    // Column-major over the tensor; `[r, c] = find(T)` merges the trailing
    // dimensions into `c`, and the third output is the values (MATLAB).
    if let Some(Value::Tensor3(t)) = args.first() {
        check_args("find", &args, 1)?;
        let cols = tensor3_lift::to_columns(t);
        return builtin_find_nargout(vec![cols], nargout);
    }
    if nargout < 2 {
        return builtin_find(args);
    }
    check_args("find", &args, 1)?;
    if let Value::Logical(a) = &args[0] {
        return find_logical(a, nargout);
    }
    match &args[0] {
        Value::Vector(v) => {
            let mut idx: Vec<C64> = Vec::new();
            let mut vals: Vec<C64> = Vec::new();
            for (i, &c) in v.iter().enumerate() {
                if c.re != 0.0 || c.im != 0.0 {
                    idx.push(Complex::new((i + 1) as f64, 0.0));
                    vals.push(c);
                }
            }
            Ok(Value::Tuple(vec![
                Value::Vector(Array1::from_vec(idx).into()),
                Value::Vector(Array1::from_vec(vals).into()),
            ]))
        }
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            let mut rows: Vec<C64> = Vec::new();
            let mut cols: Vec<C64> = Vec::new();
            let mut vals: Vec<C64> = Vec::new();
            for c in 0..ncols {
                for r in 0..nrows {
                    let z = m[[r, c]];
                    if z.re != 0.0 || z.im != 0.0 {
                        rows.push(Complex::new((r + 1) as f64, 0.0));
                        cols.push(Complex::new((c + 1) as f64, 0.0));
                        vals.push(z);
                    }
                }
            }
            let row_v = Value::Vector(Array1::from_vec(rows).into());
            let col_v = Value::Vector(Array1::from_vec(cols).into());
            let val_v = Value::Vector(Array1::from_vec(vals).into());
            if nargout >= 3 {
                Ok(Value::Tuple(vec![row_v, col_v, val_v]))
            } else {
                Ok(Value::Tuple(vec![row_v, col_v]))
            }
        }
        // Sparse paths: existing single-output forms already produce tuples.
        Value::SparseVector(_) | Value::SparseMatrix(_) => builtin_find(args),
        Value::Scalar(n) => {
            // Trivial 1-element case: return the same shape as the dense
            // single-output form, in tuple form.
            if *n != 0.0 {
                Ok(Value::Tuple(vec![
                    Value::Vector(Array1::from_vec(vec![Complex::new(1.0, 0.0)]).into()),
                    Value::Vector(Array1::from_vec(vec![Complex::new(*n, 0.0)]).into()),
                ]))
            } else {
                Ok(Value::Tuple(vec![
                    Value::Vector(Array1::from_vec(vec![]).into()),
                    Value::Vector(Array1::from_vec(vec![]).into()),
                ]))
            }
        }
        other => Err(ScriptError::type_err(format!(
            "find: expected vector, matrix, or sparse; got {}",
            other.type_name()
        ))),
    }
}

fn find_logical(a: &rustlab_core::LogicalArray, nargout: usize) -> Result<Value, ScriptError> {
    let reals = |xs: Vec<f64>| Value::real_vector(Array1::from_vec(xs));
    let trues = |n: usize| {
        rustlab_core::LogicalArray::row(vec![true; n])
            .map(Value::Logical)
            .map_err(|e| ScriptError::runtime(e.to_string()))
    };
    let vector_like = a.rows() <= 1 || a.cols() <= 1;
    if nargout >= 2 && (!vector_like || nargout >= 3) {
        let mut rows = Vec::new();
        let mut cols = Vec::new();
        for c in 0..a.cols() {
            for r in 0..a.rows() {
                if a.get(r, c) == Some(true) {
                    rows.push((r + 1) as f64);
                    cols.push((c + 1) as f64);
                }
            }
        }
        let n = rows.len();
        let row_v = reals(rows);
        let col_v = reals(cols);
        if nargout >= 3 {
            Ok(Value::Tuple(vec![row_v, col_v, trues(n)?]))
        } else {
            Ok(Value::Tuple(vec![row_v, col_v]))
        }
    } else {
        let pos = a.true_positions_column_major();
        let idx = reals(pos.iter().map(|k| (k + 1) as f64).collect());
        if nargout >= 2 {
            Ok(Value::Tuple(vec![idx, trues(pos.len())?]))
        } else {
            Ok(idx)
        }
    }
}

fn builtin_find(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("find", &args, 1)?;
    if let Value::Logical(a) = &args[0] {
        return find_logical(a, 1);
    }
    match &args[0] {
        Value::Vector(v) => {
            let indices: Vec<C64> = v
                .iter()
                .enumerate()
                .filter(|(_, c)| c.re != 0.0 || c.im != 0.0)
                .map(|(i, _)| Complex::new((i + 1) as f64, 0.0))
                .collect();
            Ok(Value::Vector(Array1::from_vec(indices).into()))
        }
        Value::Matrix(m) => {
            let nrows = m.nrows();
            let ncols = m.ncols();
            let mut indices: Vec<C64> = Vec::new();
            // Walk column-major so the resulting linear indices match
            // octave/matlab's `M(:)` traversal order.
            for c in 0..ncols {
                for r in 0..nrows {
                    let z = m[[r, c]];
                    if z.re != 0.0 || z.im != 0.0 {
                        let lin = c * nrows + r + 1;
                        indices.push(Complex::new(lin as f64, 0.0));
                    }
                }
            }
            Ok(Value::Vector(Array1::from_vec(indices).into()))
        }
        Value::SparseVector(sv) => {
            let indices: Vec<C64> = sv
                .entries
                .iter()
                .map(|&(i, _)| Complex::new((i + 1) as f64, 0.0))
                .collect();
            let values: Vec<C64> = sv.entries.iter().map(|&(_, v)| v).collect();
            Ok(Value::Tuple(vec![
                Value::Vector(Array1::from_vec(indices).into()),
                Value::Vector(Array1::from_vec(values).into()),
            ]))
        }
        Value::SparseMatrix(sm) => {
            let rows: Vec<C64> = sm
                .entries
                .iter()
                .map(|&(r, _, _)| Complex::new((r + 1) as f64, 0.0))
                .collect();
            let cols: Vec<C64> = sm
                .entries
                .iter()
                .map(|&(_, c, _)| Complex::new((c + 1) as f64, 0.0))
                .collect();
            let vals: Vec<C64> = sm.entries.iter().map(|&(_, _, v)| v).collect();
            Ok(Value::Tuple(vec![
                Value::Vector(Array1::from_vec(rows).into()),
                Value::Vector(Array1::from_vec(cols).into()),
                Value::Vector(Array1::from_vec(vals).into()),
            ]))
        }
        Value::Scalar(n) => {
            // Scalar: 1-element "vector"; index 1 if nonzero, empty otherwise.
            if *n != 0.0 {
                Ok(Value::Vector(
                    Array1::from_vec(vec![Complex::new(1.0, 0.0)]).into(),
                ))
            } else {
                Ok(Value::Vector(Array1::from_vec(vec![]).into()))
            }
        }
        other => Err(ScriptError::type_err(format!(
            "find: expected vector, matrix, sparse vector, or sparse matrix; got {}",
            other.type_name()
        ))),
    }
}

/// `spsolve(A, b [, mode [, ordering]])` — solve `A x = b` where `A` is
/// sparse; the result is an `n×1` column (a scalar for 1×1).
///
/// `mode` is `"auto"` (default), `"cholesky"`, or `"lu"`, dispatched by
/// `sparse_auto::factor` (shared with sparse `\`):
/// - `"auto"`: Cholesky if Hermitian with a positive diagonal; else
///   Cholesky of the block left after removing row singletons
///   (`pin_dirichlet` rows); else, or on a non-positive pivot, LU.
/// - `"cholesky"`: the first two only; errors when not Hermitian
///   positive definite.
/// - `"lu"`: sparse LU with partial pivoting.
///
/// `ordering` is `"auto"` (nested dissection or natural by predicted
/// fill), `"identity"` / `"natural"`, `"amd"`, or `"nd"`.
///
/// Dense `Value::Matrix` input is dispatched through the legacy dense
/// Gaussian-elimination path — sparse factorization is reserved for
/// sparse input. (Sparse-from-dense conversion is cheap; users who want
/// the sparse paths on a dense matrix can call `sparse(A)` first.)
fn builtin_spsolve(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("spsolve", &args, 2, 4)?;
    let mode = if args.len() >= 3 {
        match &args[2] {
            Value::Str(s) => s.as_str(),
            other => {
                return Err(ScriptError::type_err(format!(
                    "spsolve: mode must be a string (\"auto\"|\"cholesky\"|\"lu\"), got {}",
                    other.type_name()
                )));
            }
        }
    } else {
        "auto"
    };
    if !matches!(mode, "auto" | "cholesky" | "lu") {
        return Err(ScriptError::type_err(format!(
            "spsolve: unknown mode \"{mode}\"; expected \"auto\", \"cholesky\", or \"lu\""
        )));
    }
    let ordering = if args.len() == 4 {
        match &args[3] {
            Value::Str(s) => parse_ordering_arg("spsolve", s.as_str())?,
            other => {
                return Err(ScriptError::type_err(format!(
                    "spsolve: ordering must be a string (\"auto\"|\"identity\"|\"amd\"|\"nd\"), got {}",
                    other.type_name()
                )));
            }
        }
    } else {
        OrderingChoice::Auto
    };

    let b = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;

    let sparse_input: Option<&SparseMat> = match &args[0] {
        Value::SparseMatrix(sm) => Some(sm),
        Value::Matrix(_) => None,
        other => {
            return Err(ScriptError::type_err(format!(
                "spsolve: A must be a sparse or dense matrix, got {}",
                other.type_name()
            )));
        }
    };

    if let Some(sm) = sparse_input {
        if sm.rows != sm.cols {
            return Err(ScriptError::type_err(format!(
                "spsolve: A must be square (got {}×{})",
                sm.rows, sm.cols
            )));
        }
        if sm.rows != b.len() {
            return Err(ScriptError::type_err(format!(
                "spsolve: A is {}×{} but b has length {}",
                sm.rows,
                sm.cols,
                b.len()
            )));
        }

        let mode = match mode {
            "cholesky" => super::sparse_auto::Mode::Cholesky,
            "lu" => super::sparse_auto::Mode::Lu,
            _ => super::sparse_auto::Mode::Auto,
        };
        let x = super::sparse_auto::factor(sm, mode, ordering)
            .and_then(|f| f.solve(&b))
            .map_err(|e| ScriptError::type_err(format!("spsolve: {e}")))?;
        return Ok(solution_column(x));
    }

    // Dense input falls through to the legacy dense path.
    let a_dense = match &args[0] {
        Value::SparseMatrix(_) => unreachable!(),
        Value::Matrix(m) => m.clone(),
        _ => unreachable!(),
    };
    let x = dense_lu_solve(&a_dense, &b)?;
    Ok(solution_column(x))
}

/// Ordering requested by the script. `Auto` is `SpdAutoOrdering` (nested
/// dissection or natural by predicted fill) for both Cholesky and LU; the
/// matrix's `ordering_hint` is not consulted. `Identity`, `Amd`, and `Nd`
/// force that ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrderingChoice {
    Auto,
    Identity,
    Amd,
    Nd,
}

/// Parse the script-facing ordering string. Returns a clear error
/// listing the accepted values.
fn parse_ordering_arg(fn_name: &str, s: &str) -> Result<OrderingChoice, ScriptError> {
    match s {
        "auto" => Ok(OrderingChoice::Auto),
        "identity" | "natural" => Ok(OrderingChoice::Identity),
        "amd" => Ok(OrderingChoice::Amd),
        "nd" => Ok(OrderingChoice::Nd),
        other => Err(ScriptError::type_err(format!(
            "{fn_name}: unknown ordering \"{other}\"; expected \"auto\", \"identity\", \"amd\", or \"nd\""
        ))),
    }
}

/// True when every nonzero of `sm` and every entry of `b` has imaginary
/// part below `1e-12`. Used to route both spsolve and the standalone
/// `chol`/`lu` factor builders into the cheaper `f64` path.
pub(crate) fn sparse_all_real(sm: &SparseMat, b: Option<&CVector>) -> bool {
    let mat_real = sm.entries.iter().all(|(_, _, v)| v.im.abs() < 1e-12);
    let b_real = b.map_or(true, |b| b.iter().all(|c| c.im.abs() < 1e-12));
    mat_real && b_real
}

/// Build a `SparseFactor::Chol*` from a sparse matrix. Routes to the
/// `f64` path when all entries are essentially real. `Auto` picks nested
/// dissection or the natural order by predicted fill (`SpdAutoOrdering`),
/// whatever the matrix's hint; `Identity`, `Amd`, and `Nd` are explicit.
pub(crate) fn factor_sparse_cholesky(
    sm: &SparseMat,
    ordering: OrderingChoice,
) -> Result<SparseFactor, String> {
    use rustlab_core::sparse_solve::{
        AmdOrdering, IdentityOrdering, NestedDissectionOrdering, SparseChol, SparseCsc,
        SparseScalar, SparseSolveError, SpdAutoOrdering,
    };
    use std::sync::Arc;

    fn chol<T: SparseScalar>(
        csc: &SparseCsc<T>,
        ordering: OrderingChoice,
    ) -> Result<SparseChol<T>, SparseSolveError> {
        match ordering {
            OrderingChoice::Auto => SparseChol::factor(csc, &SpdAutoOrdering),
            OrderingChoice::Identity => SparseChol::factor(csc, &IdentityOrdering),
            OrderingChoice::Amd => SparseChol::factor(csc, &AmdOrdering),
            OrderingChoice::Nd => SparseChol::factor(csc, &NestedDissectionOrdering),
        }
    }

    if sparse_all_real(sm, None) {
        let csc: SparseCsc<f64> = sm.to_csc().map_err(|e: SparseSolveError| e.to_string())?;
        let f = chol(&csc, ordering).map_err(|e| e.to_string())?;
        Ok(SparseFactor::CholReal(Arc::new(f)))
    } else {
        let csc: SparseCsc<C64> = sm.to_csc().map_err(|e: SparseSolveError| e.to_string())?;
        let f = chol(&csc, ordering).map_err(|e| e.to_string())?;
        Ok(SparseFactor::CholComplex(Arc::new(f)))
    }
}

/// Build a `SparseFactor::Lu*` from a sparse matrix. Pivoting threshold
/// is the standard 0.1 (Trefethen). `Auto` is `SpdAutoOrdering` on the
/// pattern of `A + Aᵀ` (nested dissection or natural, by predicted fill),
/// whatever the matrix's hint.
pub(crate) fn factor_sparse_lu(
    sm: &SparseMat,
    ordering: OrderingChoice,
) -> Result<SparseFactor, String> {
    use rustlab_core::sparse_solve::{
        AmdOrdering, IdentityOrdering, NestedDissectionOrdering, SparseCsc, SparseLU, SparseScalar,
        SparseSolveError, SpdAutoOrdering,
    };
    use std::sync::Arc;

    fn lu<T: SparseScalar>(
        csc: &SparseCsc<T>,
        ordering: OrderingChoice,
    ) -> Result<SparseLU<T>, SparseSolveError> {
        match ordering {
            OrderingChoice::Auto => SparseLU::factor(csc, &SpdAutoOrdering, 0.1),
            OrderingChoice::Identity => SparseLU::factor(csc, &IdentityOrdering, 0.1),
            OrderingChoice::Amd => SparseLU::factor(csc, &AmdOrdering, 0.1),
            OrderingChoice::Nd => SparseLU::factor(csc, &NestedDissectionOrdering, 0.1),
        }
    }

    if sparse_all_real(sm, None) {
        let csc: SparseCsc<f64> = sm.to_csc().map_err(|e: SparseSolveError| e.to_string())?;
        let f = lu(&csc, ordering).map_err(|e| e.to_string())?;
        Ok(SparseFactor::LuReal(Arc::new(f)))
    } else {
        let csc: SparseCsc<C64> = sm.to_csc().map_err(|e: SparseSolveError| e.to_string())?;
        let f = lu(&csc, ordering).map_err(|e| e.to_string())?;
        Ok(SparseFactor::LuComplex(Arc::new(f)))
    }
}

/// Run a back-solve through a cached factor. The factor's scalar variant
/// (`real` vs `complex`) controls how `b` is consumed: real factors take
/// `b.re` and complain only when `b` has a non-trivial imaginary part.
pub(crate) fn solve_with_factor(factor: &SparseFactor, b: &CVector) -> Result<CVector, String> {
    if factor.dim() != b.len() {
        return Err(format!(
            "factor is {0}×{0} but b has length {1}",
            factor.dim(),
            b.len()
        ));
    }
    match factor {
        SparseFactor::CholReal(chol) => {
            if !b.iter().all(|c| c.im.abs() < 1e-12) {
                return Err("solve: real factor cannot consume a complex b — refactor with chol on a complex matrix or pass a real b".to_string());
            }
            let b_real: Vec<f64> = b.iter().map(|c| c.re).collect();
            let x = chol.solve(&b_real).map_err(|e| e.to_string())?;
            Ok(Array1::from_iter(
                x.into_iter().map(|v| Complex::new(v, 0.0)),
            ))
        }
        SparseFactor::CholComplex(chol) => {
            let b_vec: Vec<C64> = b.iter().copied().collect();
            let x = chol.solve(&b_vec).map_err(|e| e.to_string())?;
            Ok(Array1::from_vec(x))
        }
        SparseFactor::LuReal(lu) => {
            if !b.iter().all(|c| c.im.abs() < 1e-12) {
                return Err("solve: real factor cannot consume a complex b — refactor with lu on a complex matrix or pass a real b".to_string());
            }
            let b_real: Vec<f64> = b.iter().map(|c| c.re).collect();
            let x = lu.solve(&b_real).map_err(|e| e.to_string())?;
            Ok(Array1::from_iter(
                x.into_iter().map(|v| Complex::new(v, 0.0)),
            ))
        }
        SparseFactor::LuComplex(lu) => {
            let b_vec: Vec<C64> = b.iter().copied().collect();
            let x = lu.solve(&b_vec).map_err(|e| e.to_string())?;
            Ok(Array1::from_vec(x))
        }
    }
}

/// `chol(A, ...)`. A sparse matrix returns MATLAB's sparse factor `R`
/// (and `p`, `P`) — see `eval/sparse_chol.rs`. Anything else is a dense
/// matrix (`linsys::builtin_chol_dense`).
fn builtin_chol(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("chol", &args, 1, 4)?;
    // A scalar and a vector are matrices here, the same as `lu` and `\`.
    // `chol(4)` is the 1×1 factor.
    if matches!(args.first(), Some(Value::SparseMatrix(_))) {
        return super::sparse_chol::builtin_chol_sparse(&args, nargout);
    }
    super::linsys::builtin_chol_dense(&args, nargout)
}

fn builtin_mldivide(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("mldivide", &args, 2)?;
    super::linsys::mldivide(args[0].clone(), args[1].clone()).map_err(ScriptError::type_err)
}

fn builtin_mrdivide(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("mrdivide", &args, 2)?;
    super::linsys::mrdivide(args[0].clone(), args[1].clone()).map_err(ScriptError::type_err)
}

/// `lu(A [, ordering])` — sparse factor handle, or dense `[L,U,P] = lu(A)`.
/// A sparse matrix still returns an opaque factor for `solve(F, b)`.
/// A dense matrix returns `L` and `U` (`L*U = A`) or `[L, U, P]` with `P*A = L*U`.
fn builtin_lu(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    check_args_range("lu", &args, 1, 2)?;
    if matches!(args.first(), Some(Value::SparseMatrix(_))) {
        if nargout > 1 {
            return Err(ScriptError::type_err(
                "lu: a sparse matrix returns a factor handle. Use [L, U, P] = lu(full(A)) for the dense factors".to_string(),
            ));
        }
        return builtin_lu_sparse(args);
    }
    super::linsys::builtin_lu_dense(&args, nargout)
}

fn builtin_lu_sparse(args: Vec<Value>) -> Result<Value, ScriptError> {
    let sm = match &args[0] {
        Value::SparseMatrix(sm) => sm,
        other => {
            return Err(ScriptError::type_err(format!(
                "lu: A must be a sparse matrix, got {}",
                other.type_name()
            )))
        }
    };
    if sm.rows != sm.cols {
        return Err(ScriptError::type_err(format!(
            "lu: A must be square (got {}×{})",
            sm.rows, sm.cols
        )));
    }
    let ordering = if args.len() == 2 {
        match &args[1] {
            Value::Str(s) => parse_ordering_arg("lu", s.as_str())?,
            other => {
                return Err(ScriptError::type_err(format!(
                    "lu: ordering must be a string (\"auto\"|\"identity\"|\"amd\"|\"nd\"), got {}",
                    other.type_name()
                )))
            }
        }
    } else {
        OrderingChoice::Auto
    };
    let factor =
        factor_sparse_lu(sm, ordering).map_err(|e| ScriptError::type_err(format!("lu: {e}")))?;
    Ok(Value::SparseFactor(factor))
}

/// `solve(F, b)` — back-solve through a factor handle from `lu(S)` or a
/// `decomposition`. Factor once, solve per frame. Since 0.3.88 a sparse
/// `chol(S)` returns the factor `R` itself, so a sparse matrix here gets
/// a message naming the replacements.
fn builtin_solve(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("solve", &args, 2)?;
    let factor = match &args[0] {
        Value::SparseFactor(f) => f,
        Value::Decomposition(d) => {
            return d
                .solve(&args[1])
                .map_err(|e| ScriptError::type_err(format!("solve: {e}")));
        }
        Value::SparseMatrix(_) => {
            return Err(ScriptError::type_err(
                "solve: the first argument is a sparse matrix, not a factor handle. Since 0.3.88 \
                 chol(S) returns MATLAB's sparse factor R (R' * R = S) instead of a handle. Use one of:\n  \
                 x = S \\ b\n  \
                 dS = decomposition(S, \"chol\"); x = dS \\ b      % factor once, solve many\n  \
                 [R, p, P] = chol(S); x = P * (R \\ (R' \\ (P' * b)))"
                    .to_string(),
            ))
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "solve: first argument must be a factor handle from lu() or a decomposition, got {}",
                other.type_name()
            )))
        }
    };
    let b = args[1].to_cvector().map_err(|e| ScriptError::type_err(e))?;
    let x =
        solve_with_factor(factor, &b).map_err(|e| ScriptError::type_err(format!("solve: {e}")))?;
    Ok(spsolve_pack(x))
}

/// Dense Gaussian elimination with partial pivoting, used by `spsolve`
/// when `A` is a dense matrix.
fn dense_lu_solve(a: &CMatrix, b: &CVector) -> Result<CVector, ScriptError> {
    let n = a.nrows();
    if n != a.ncols() {
        return Err(ScriptError::type_err(format!(
            "spsolve: A must be square (got {}×{})",
            n,
            a.ncols()
        )));
    }
    if n != b.len() {
        return Err(ScriptError::type_err(format!(
            "spsolve: A is {}×{} but b has length {}",
            n,
            n,
            b.len()
        )));
    }
    if !matrix_entries_finite(a) || b.iter().any(|c| !c.re.is_finite() || !c.im.is_finite()) {
        return Err(ScriptError::type_err(
            "spsolve: A and b must be finite".to_string(),
        ));
    }
    let scale = matrix_abs_scale(a);
    let mut aug: Array2<C64> = Array2::zeros((n, n + 1));
    for i in 0..n {
        for j in 0..n {
            aug[[i, j]] = a[[i, j]];
        }
        aug[[i, n]] = b[i];
    }
    for k in 0..n {
        let mut max_idx = k;
        let mut max_val = aug[[k, k]].norm();
        for i in k + 1..n {
            let v = aug[[i, k]].norm();
            if v > max_val {
                max_val = v;
                max_idx = i;
            }
        }
        if max_idx != k {
            for j in 0..n + 1 {
                let tmp = aug[[k, j]];
                aug[[k, j]] = aug[[max_idx, j]];
                aug[[max_idx, j]] = tmp;
            }
        }
        if pivot_is_singular(aug[[k, k]].norm(), scale, n) {
            return Err(ScriptError::type_err(
                "spsolve: matrix is singular or nearly singular".to_string(),
            ));
        }
        for i in k + 1..n {
            let factor = aug[[i, k]] / aug[[k, k]];
            for j in k..n + 1 {
                let sub = factor * aug[[k, j]];
                aug[[i, j]] -= sub;
            }
        }
    }
    let mut x: CVector = Array1::zeros(n);
    for i in (0..n).rev() {
        let mut s = aug[[i, n]];
        for j in i + 1..n {
            s -= aug[[i, j]] * x[j];
        }
        x[i] = s / aug[[i, i]];
    }
    Ok(x)
}

/// Wrap an `spsolve` result vector. Length-1 returns are unboxed to
/// `Scalar` (real) or `Complex` so callers can use them in scalar
/// context — matches existing rustlab convention.
/// An `n×1` solution, as MATLAB's `\` returns (real storage when every
/// imaginary part is zero). A 1×1 system gives a scalar.
pub(crate) fn solution_column(x: CVector) -> Value {
    if x.len() == 1 {
        return spsolve_pack(x);
    }
    pack_sparse_columns(std::slice::from_ref(&x))
}

fn spsolve_pack(x: CVector) -> Value {
    if x.len() == 1 {
        let c = x[0];
        if c.im.abs() < 1e-12 {
            Value::Scalar(c.re)
        } else {
            Value::Complex(c)
        }
    } else {
        Value::Vector(x.into())
    }
}

/// `spdiags(V, D, m, n)` — place diagonals into an m×n sparse matrix.
/// V is a vector (single diagonal) or matrix (one column per diagonal).
/// D is a scalar or vector of diagonal offsets (0 = main, >0 super, <0 sub).
fn builtin_spdiags(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("spdiags", &args, 4)?;
    let m = arg_usize(&args[2])?;
    let n = arg_usize(&args[3])?;

    // Parse diagonal offsets
    let diags: Vec<i64> = match &args[1] {
        Value::Scalar(d) => vec![*d as i64],
        Value::Vector(v) => v.iter().map(|c| c.re as i64).collect(),
        other => {
            return Err(ScriptError::type_err(format!(
                "spdiags: D must be a scalar or vector, got {}",
                other.type_name()
            )))
        }
    };

    // Parse values: vector for single diagonal, matrix for multiple (one column per diag)
    let mut entries: Vec<(usize, usize, C64)> = Vec::new();
    match &args[0] {
        Value::Vector(v) => {
            if diags.len() != 1 {
                return Err(ScriptError::runtime(
                    "spdiags: when V is a vector, D must be a single diagonal offset".to_string(),
                ));
            }
            let d = diags[0];
            for (idx, &val) in v.iter().enumerate() {
                let (r, c) = if d >= 0 {
                    (idx, idx + d as usize)
                } else {
                    (idx + (-d) as usize, idx)
                };
                if r < m && c < n {
                    entries.push((r, c, val));
                }
            }
        }
        Value::Matrix(mat) => {
            if mat.ncols() != diags.len() {
                return Err(ScriptError::runtime(format!(
                    "spdiags: V has {} columns but D has {} offsets",
                    mat.ncols(),
                    diags.len()
                )));
            }
            for (col_idx, &d) in diags.iter().enumerate() {
                for row_idx in 0..mat.nrows() {
                    let val = mat[[row_idx, col_idx]];
                    let (r, c) = if d >= 0 {
                        (row_idx, row_idx + d as usize)
                    } else {
                        (row_idx + (-d) as usize, row_idx)
                    };
                    if r < m && c < n {
                        entries.push((r, c, val));
                    }
                }
            }
        }
        Value::Scalar(s) => {
            if diags.len() != 1 {
                return Err(ScriptError::runtime(
                    "spdiags: when V is a scalar, D must be a single diagonal offset".to_string(),
                ));
            }
            let d = diags[0];
            let val = Complex::new(*s, 0.0);
            let diag_len = if d >= 0 {
                (m).min(n.saturating_sub(d as usize))
            } else {
                (n).min(m.saturating_sub((-d) as usize))
            };
            for idx in 0..diag_len {
                let (r, c) = if d >= 0 {
                    (idx, idx + d as usize)
                } else {
                    (idx + (-d) as usize, idx)
                };
                entries.push((r, c, val));
            }
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "spdiags: V must be a scalar, vector, or matrix, got {}",
                other.type_name()
            )))
        }
    }

    Ok(Value::SparseMatrix(SparseMat::new(m, n, entries)))
}

// ─── Laplacian stencil builder and index sugar ──────────────────────────────
//
// Node-ordering convention: **column-major** (Octave/rustlab convention). For
// a grid `V(i, j)` with `i ∈ 1..=ny` (row) and `j ∈ 1..=nx` (col), the flat
// index is `k = (j-1)*ny + i` (1-based). This composes naturally with the
// existing `reshape(V_flat, ny, nx)` and `V_grid(:)` idioms, so users can
// write `V = spsolve(L, rhs); V_grid = reshape(V, ny, nx)` without a
// transpose. The `ij2k` / `k2ij` sugar takes `ny` (the row-count) as the
// divider — **not** `nx`.

/// `laplacian_2d(nx, ny [, dx, dy])` — sparse 5-point Laplacian stencil with
/// homogeneous-Dirichlet boundary conditions. Approximates `+∇²` so Poisson
/// `∇²V = -rho/eps0` solves as `V = spsolve(L, -rho/eps0)`.
/// Common arg-parsing helper for the laplacian_* family. Extracts an
/// optional trailing string argument as a `BoundaryCondition`, defaulting
/// to Dirichlet.
fn parse_bc_arg(
    name: &str,
    value: Option<&Value>,
) -> Result<rustlab_dsp::BoundaryCondition, ScriptError> {
    match value {
        None => Ok(rustlab_dsp::BoundaryCondition::Dirichlet),
        Some(Value::Str(s)) => rustlab_dsp::BoundaryCondition::from_str(s.as_str())
            .map_err(|e| ScriptError::type_err(format!("{name}: {e}"))),
        Some(other) => Err(ScriptError::type_err(format!(
            "{name}: bc must be a string (\"dirichlet\"|\"neumann\"|\"periodic\"), got {}",
            other.type_name()
        ))),
    }
}

const SPACING_LABELS: [&str; 3] = ["dx", "dy", "dz"];

fn spacing_scalar(name: &str, v: &Value, which: &str) -> Result<f64, ScriptError> {
    v.to_scalar()
        .map_err(|e| ScriptError::type_err(format!("{name}: {which}: {e}")))
}

/// Optional spacing and boundary condition after the fixed leading arguments.
///
/// `n_spacing` is 1, 2, or 3. An empty tail is unit spacing and Dirichlet.
/// A tail of `n_spacing` numbers is that spacing, still Dirichlet. One extra
/// argument is the bc string. For a single spacing, a lone string is the bc
/// (unit `dx`) and a lone number is `dx`.
fn parse_spacing_and_bc(
    name: &str,
    args: &[Value],
    n_fixed: usize,
    n_spacing: usize,
) -> Result<(Vec<f64>, rustlab_dsp::BoundaryCondition), ScriptError> {
    let tail = &args[n_fixed..];
    let unit = vec![1.0; n_spacing];
    let dirichlet = rustlab_dsp::BoundaryCondition::Dirichlet;
    match tail.len() {
        0 => Ok((unit, dirichlet)),
        1 if n_spacing == 1 && !matches!(&tail[0], Value::Str(_)) => {
            let dx = spacing_scalar(name, &tail[0], "dx")?;
            Ok((vec![dx], dirichlet))
        }
        1 => {
            let bc = parse_bc_arg(name, Some(&tail[0]))?;
            Ok((unit, bc))
        }
        n if n == n_spacing || n == n_spacing + 1 => {
            let mut spacing = Vec::with_capacity(n_spacing);
            for i in 0..n_spacing {
                spacing.push(spacing_scalar(name, &tail[i], SPACING_LABELS[i])?);
            }
            let bc = if n == n_spacing {
                dirichlet
            } else {
                parse_bc_arg(name, Some(&tail[n_spacing]))?
            };
            Ok((spacing, bc))
        }
        _ if name == "laplacian_3d" => Err(ScriptError::type_err(format!(
            "laplacian_3d: expected (nx, ny, nz), (nx, ny, nz, bc), \
             (nx, ny, nz, dx, dy, dz), or (nx, ny, nz, dx, dy, dz, bc); \
             got {} args",
            args.len()
        ))),
        _ if name == "laplacian_eps_3d" => Err(ScriptError::type_err(format!(
            "laplacian_eps_3d: expected (eps_map), (eps_map, bc), \
             (eps_map, dx, dy, dz), or (eps_map, dx, dy, dz, bc); got {} args",
            args.len()
        ))),
        _ => unreachable!(),
    }
}

fn laplacian_value(
    built: Result<SparseMat, rustlab_dsp::error::DspError>,
) -> Result<Value, ScriptError> {
    let l = built.map_err(|e| ScriptError::type_err(e.to_string()))?;
    Ok(Value::SparseMatrix(
        l.with_ordering_hint(rustlab_core::OrderingHint::Identity),
    ))
}

/// `laplacian_2d(nx, ny [, dx, dy] [, bc])` — sparse 5-point Laplacian on
/// a uniform grid with the requested boundary condition.
/// Resolve pin_dirichlet's third argument into 0-based linear indices.
///
/// A Matrix or Tensor3 whose element count equals the operator size is a
/// *mask* (nonzero = pin), linearized column-major — the same i-fastest
/// walk `ij2k` / `ijk2k` and the `laplacian_*` builders use, so a mask
/// built on the grid lines up with the operator rows. A Vector (or
/// single Scalar) is a list of 1-based linear indices.
fn pin_indices(arg: &Value, n: usize) -> Result<Vec<usize>, ScriptError> {
    let from_one_based = |x: f64| -> Result<usize, ScriptError> {
        if x.fract() != 0.0 || x < 1.0 {
            return Err(ScriptError::type_err(format!(
                "pin_dirichlet: index {x} is not a positive integer"
            )));
        }
        let k = (x as usize) - 1;
        if k >= n {
            return Err(ScriptError::type_err(format!(
                "pin_dirichlet: index {x} out of range (operator has {n} rows)"
            )));
        }
        Ok(k)
    };
    match arg {
        Value::Scalar(x) => Ok(vec![from_one_based(*x)?]),
        Value::Vector(v) => v.iter().map(|c| from_one_based(c.re)).collect(),
        Value::Matrix(m) if m.len() == n => {
            let mut ks = Vec::new();
            let mut k = 0usize;
            for j in 0..m.ncols() {
                for i in 0..m.nrows() {
                    if m[[i, j]].norm() != 0.0 {
                        ks.push(k);
                    }
                    k += 1;
                }
            }
            Ok(ks)
        }
        Value::Tensor3(t) if t.len() == n => {
            let (sm, sn, sp) = (t.shape()[0], t.shape()[1], t.shape()[2]);
            let mut ks = Vec::new();
            let mut k = 0usize;
            for kk in 0..sp {
                for j in 0..sn {
                    for i in 0..sm {
                        if t[[i, j, kk]].norm() != 0.0 {
                            ks.push(k);
                        }
                        k += 1;
                    }
                }
            }
            Ok(ks)
        }
        Value::Matrix(m) => Err(ScriptError::type_err(format!(
            "pin_dirichlet: mask has {} elements but the operator has {n} rows",
            m.len()
        ))),
        Value::Tensor3(t) => Err(ScriptError::type_err(format!(
            "pin_dirichlet: mask has {} elements but the operator has {n} rows",
            t.len()
        ))),
        other => Err(ScriptError::type_err(format!(
            "pin_dirichlet: expected a mask (matrix/tensor) or index vector, got {}",
            other.type_name()
        ))),
    }
}

/// [A, b] = pin_dirichlet(A, b, mask_or_indices, values [, "scale", s])
///
/// Enforce Dirichlet conditions on a linear system: for each pinned row
/// k, replace row k of `A` with `d_k` on the diagonal and 0 elsewhere, and
/// set `b(k)` to `d_k · value`, so the solve reproduces the boundary
/// potential while the operator acts everywhere else. `d_k` is `|A(k, k)|`
/// by default (`"scale", "auto"`), else `max |A(k, :)|`, else 1: a pinned
/// row of size 1 next to stencil entries of size `ε/h²` loses the LU pivot
/// in its column and the pinned values drift (1e-7 at h = 1e-4). A positive
/// number `s` uses `d_k = s` for every row; `s = 1` is the identity row. Replaces the hand-rolled "zero the stencil neighbours" loop —
/// zeroing the whole row is equivalent for stencil operators and also
/// correct for operators with wider rows (e.g. `laplacian_eps_2d`).
///
/// `values` is a scalar (same value at every pin) or a vector aligned
/// with the mask's nonzero cells / the index list. Both outputs must be
/// bound: the modified `b` is half the point.
fn builtin_pin_dirichlet_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    if args.len() != 4 && args.len() != 6 {
        return Err(ScriptError::type_err(format!(
            "pin_dirichlet: expected 4 arguments, or 6 with \"scale\", got {}",
            args.len()
        )));
    }
    // None = "auto" (per-row diagonal magnitude); Some(s) = fixed scale.
    let fixed_scale: Option<f64> = if args.len() == 6 {
        match &args[4] {
            Value::Str(k) if k == "scale" => {}
            other => {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: 5th argument must be the option name \"scale\", got {}",
                    match other {
                        Value::Str(s) => format!("\"{s}\""),
                        v => v.type_name().to_string(),
                    }
                )))
            }
        }
        match &args[5] {
            Value::Str(s) if s == "auto" => None,
            Value::Scalar(x) if x.is_finite() && *x > 0.0 => Some(*x),
            other => {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: \"scale\" must be \"auto\" or a positive finite number, got {}",
                    match other {
                        Value::Str(s) => format!("\"{s}\""),
                        Value::Scalar(x) => format!("{x}"),
                        v => v.type_name().to_string(),
                    }
                )))
            }
        }
    } else {
        None
    };
    if nargout < 2 {
        return Err(ScriptError::type_err(
            "pin_dirichlet: returns two outputs — use [A, b] = pin_dirichlet(A, b, mask, values)"
                .to_string(),
        ));
    }

    // Operator size (must be square: pinning is row = identity, which
    // only makes sense when rows and unknowns coincide).
    let n = match &args[0] {
        Value::SparseMatrix(sm) => {
            if sm.rows != sm.cols {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: A must be square, got {}×{}",
                    sm.rows, sm.cols
                )));
            }
            sm.rows
        }
        Value::Matrix(m) => {
            if m.nrows() != m.ncols() {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: A must be square, got {}×{}",
                    m.nrows(),
                    m.ncols()
                )));
            }
            m.nrows()
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "pin_dirichlet: A must be a sparse or dense matrix, got {}",
                other.type_name()
            )))
        }
    };

    let ks = pin_indices(&args[2], n)?;

    // Pin values: scalar broadcast or a vector aligned with the pins.
    let vals: Vec<C64> = match &args[3] {
        Value::Scalar(v) => vec![Complex::new(*v, 0.0); ks.len()],
        Value::Complex(c) => vec![*c; ks.len()],
        Value::Vector(v) => {
            if v.len() != ks.len() {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: {} values for {} pinned cells",
                    v.len(),
                    ks.len()
                )));
            }
            v.iter().copied().collect()
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "pin_dirichlet: values must be a scalar or vector, got {}",
                other.type_name()
            )))
        }
    };

    let pinned: std::collections::BTreeSet<usize> = ks.iter().copied().collect();

    // Row scale d_k, read from the original operator.
    let mut scale: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
    if let Some(s) = fixed_scale {
        for &k in &pinned {
            scale.insert(k, s);
        }
    } else {
        let mut diag: std::collections::BTreeMap<usize, C64> = std::collections::BTreeMap::new();
        let mut row_max: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        match &args[0] {
            Value::SparseMatrix(sm) => {
                // COO may repeat a position; repeated entries add.
                let mut cells: std::collections::BTreeMap<(usize, usize), C64> =
                    std::collections::BTreeMap::new();
                for &(r, c, v) in &sm.entries {
                    if pinned.contains(&r) {
                        *cells.entry((r, c)).or_insert(Complex::new(0.0, 0.0)) += v;
                    }
                }
                for (&(r, c), &v) in &cells {
                    if r == c {
                        diag.insert(r, v);
                    }
                    let m = row_max.entry(r).or_insert(0.0);
                    *m = m.max(v.norm());
                }
            }
            Value::Matrix(m) => {
                for &k in &pinned {
                    diag.insert(k, m[[k, k]]);
                    let mx = (0..m.ncols()).map(|j| m[[k, j]].norm()).fold(0.0, f64::max);
                    row_max.insert(k, mx);
                }
            }
            _ => unreachable!("validated above"),
        }
        for &k in &pinned {
            let d = diag.get(&k).map_or(0.0, |z| z.norm());
            let d = if d > 0.0 && d.is_finite() {
                d
            } else {
                let r = row_max.get(&k).copied().unwrap_or(0.0);
                if r > 0.0 && r.is_finite() {
                    r
                } else {
                    1.0
                }
            };
            scale.insert(k, d);
        }
    }

    // Rebuild A with the pinned rows replaced by scaled identity rows.
    let new_a = match &args[0] {
        Value::SparseMatrix(sm) => {
            let hint = sm.ordering_hint;
            let mut entries: Vec<(usize, usize, C64)> = sm
                .entries
                .iter()
                .filter(|(r, _, _)| !pinned.contains(r))
                .copied()
                .collect();
            for &k in &pinned {
                entries.push((k, k, Complex::new(scale[&k], 0.0)));
            }
            let mut rebuilt = SparseMat::new(sm.rows, sm.cols, entries);
            // Identity rows don't change the grid structure — keep the
            // builder's fill-reducing hint (SparseMat::new drops it).
            if let Some(h) = hint {
                rebuilt = rebuilt.with_ordering_hint(h);
            }
            Value::SparseMatrix(rebuilt)
        }
        Value::Matrix(m) => {
            let mut dense = (**m).clone();
            for &k in &pinned {
                for j in 0..dense.ncols() {
                    dense[[k, j]] = Complex::new(0.0, 0.0);
                }
                dense[[k, k]] = Complex::new(scale[&k], 0.0);
            }
            Value::Matrix(dense.into())
        }
        _ => unreachable!("validated above"),
    };

    // Write the pin values into b, preserving its container/orientation.
    let new_b = match &args[1] {
        Value::Vector(v) => {
            if v.len() != n {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: b has {} entries but A has {n} rows",
                    v.len()
                )));
            }
            let mut b = (**v).clone();
            for (&k, &val) in ks.iter().zip(vals.iter()) {
                b[k] = val * scale[&k];
            }
            Value::Vector(b.into())
        }
        Value::Matrix(m) if m.nrows() == 1 || m.ncols() == 1 => {
            if m.len() != n {
                return Err(ScriptError::type_err(format!(
                    "pin_dirichlet: b has {} entries but A has {n} rows",
                    m.len()
                )));
            }
            let mut b = (**m).clone();
            let row_shaped = m.nrows() == 1;
            for (&k, &val) in ks.iter().zip(vals.iter()) {
                let val = val * scale[&k];
                if row_shaped {
                    b[[0, k]] = val;
                } else {
                    b[[k, 0]] = val;
                }
            }
            Value::Matrix(b.into())
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "pin_dirichlet: b must be a vector (or 1×n / n×1 matrix), got {}",
                other.type_name()
            )))
        }
    };

    Ok(Value::Tuple(vec![new_a, new_b]))
}

fn builtin_laplacian_2d(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("laplacian_2d", &args, 2, 5)?;
    let nx = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_2d: nx: {e}")))?;
    let ny = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_2d: ny: {e}")))?;
    // 2: (nx, ny)  3: + bc  4: + dx, dy  5: + dx, dy, bc
    let (spacing, bc) = parse_spacing_and_bc("laplacian_2d", &args, 2, 2)?;
    laplacian_value(rustlab_dsp::laplacian::laplacian_2d_bc(
        nx, ny, spacing[0], spacing[1], bc,
    ))
}

/// `laplacian_1d(n [, dx] [, bc])` — sparse tridiagonal Laplacian.
fn builtin_laplacian_1d(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("laplacian_1d", &args, 1, 3)?;
    let n = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_1d: n: {e}")))?;
    let (spacing, bc) = parse_spacing_and_bc("laplacian_1d", &args, 1, 1)?;
    laplacian_value(rustlab_dsp::laplacian::laplacian_1d(n, spacing[0], bc))
}

/// `laplacian_3d(nx, ny, nz [, dx, dy, dz] [, bc])` — sparse 7-point Laplacian.
fn builtin_laplacian_3d(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("laplacian_3d", &args, 3, 7)?;
    let nx = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_3d: nx: {e}")))?;
    let ny = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_3d: ny: {e}")))?;
    let nz = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("laplacian_3d: nz: {e}")))?;
    let (spacing, bc) = parse_spacing_and_bc("laplacian_3d", &args, 3, 3)?;
    laplacian_value(rustlab_dsp::laplacian::laplacian_3d(
        nx, ny, nz, spacing[0], spacing[1], spacing[2], bc,
    ))
}

/// `laplacian_eps_2d(eps_map [, dx, dy] [, bc])` — variable-coefficient
/// Laplacian `∇·(ε∇)` on a uniform grid via flux-conservative
/// discretization with harmonic-mean half-cell coefficients.
fn builtin_laplacian_eps_2d(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("laplacian_eps_2d", &args, 1, 4)?;
    let eps_map = match &args[0] {
        Value::Matrix(m) => m,
        other => {
            return Err(ScriptError::type_err(format!(
                "laplacian_eps_2d: eps_map must be a matrix (ny x nx), got {}",
                other.type_name()
            )));
        }
    };
    let (spacing, bc) = parse_spacing_and_bc("laplacian_eps_2d", &args, 1, 2)?;
    laplacian_value(rustlab_dsp::laplacian::laplacian_eps_2d(
        eps_map, spacing[0], spacing[1], bc,
    ))
}

/// `laplacian_eps_3d(eps_map [, dx, dy, dz] [, bc])` — 3-D form of
/// `laplacian_eps_2d` on a `Tensor3` ε map (axis 0 = y, 1 = x, 2 = z).
/// A real-stored map is read as stored, not widened.
fn builtin_laplacian_eps_3d(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("laplacian_eps_3d", &args, 1, 5)?;
    let eps_map = match &args[0] {
        Value::Tensor3(t) => t,
        Value::Matrix(_) => {
            return Err(ScriptError::type_err(
                "laplacian_eps_3d: eps_map must be a 3-D tensor (ny x nx x nz), got matrix \
                 — use laplacian_eps_2d for a 2-D map"
                    .to_string(),
            ));
        }
        other => {
            return Err(ScriptError::type_err(format!(
                "laplacian_eps_3d: eps_map must be a 3-D tensor (ny x nx x nz), got {}",
                other.type_name()
            )));
        }
    };
    let (spacing, bc) = parse_spacing_and_bc("laplacian_eps_3d", &args, 1, 3)?;
    let (dx, dy, dz) = (spacing[0], spacing[1], spacing[2]);
    laplacian_value(match Shared::as_real(eps_map) {
        Some(real) => rustlab_dsp::laplacian::laplacian_eps_3d_real(real, dx, dy, dz, bc),
        None => rustlab_dsp::laplacian::laplacian_eps_3d(eps_map, dx, dy, dz, bc),
    })
}

fn stretch_vector(name: &str, label: &str, v: &Value) -> Result<Vec<C64>, ScriptError> {
    v.to_cvector()
        .map(|a| a.to_vec())
        .map_err(|e| ScriptError::type_err(format!("{name}: {label}: {e}")))
}

/// `laplacian_scpml_2d(sx_e, sx_h, sy_e, sy_h [, dx, dy] [, bc])` — the 2-D
/// stretched-coordinate PML operator
/// `(1/sx_e)∂x(1/sx_h)∂x + (1/sy_e)∂y(1/sy_h)∂y` on `laplacian_2d`'s grid.
fn builtin_laplacian_scpml_2d(args: Vec<Value>) -> Result<Value, ScriptError> {
    const NAME: &str = "laplacian_scpml_2d";
    check_args_range(NAME, &args, 4, 7)?;
    let sx_e = stretch_vector(NAME, "sx_e", &args[0])?;
    let sx_h = stretch_vector(NAME, "sx_h", &args[1])?;
    let sy_e = stretch_vector(NAME, "sy_e", &args[2])?;
    let sy_h = stretch_vector(NAME, "sy_h", &args[3])?;
    let (spacing, bc) = parse_spacing_and_bc(NAME, &args, 4, 2)?;
    laplacian_value(rustlab_dsp::laplacian_scpml_2d(
        &sx_e, &sx_h, &sy_e, &sy_h, spacing[0], spacing[1], bc,
    ))
}

/// `[s_e, s_h] = scpml_stretch(n, npml, sigma_max, omega [, order])` — cell
/// and face SC-PML stretch factors `1 + jσ/(ω ε0)` for a polynomial profile
/// (default cubic) on an axis of `n` cells. One output is `s_e`.
fn builtin_scpml_stretch_nargout(args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
    const NAME: &str = "scpml_stretch";
    check_args_range(NAME, &args, 4, 5)?;
    let count = |i: usize, label: &str| {
        args[i]
            .to_usize()
            .map_err(|e| ScriptError::type_err(format!("{NAME}: {label}: {e}")))
    };
    let real = |i: usize, label: &str| spacing_scalar(NAME, &args[i], label);
    let n = count(0, "n")?;
    let npml = count(1, "npml")?;
    let sigma_max = real(2, "sigma_max")?;
    let omega = real(3, "omega")?;
    let order = if args.len() == 5 {
        real(4, "order")?
    } else {
        3.0
    };
    let (s_e, s_h) = rustlab_dsp::scpml_stretch(n, npml, sigma_max, omega, order)
        .map_err(|e| ScriptError::type_err(e.to_string()))?;
    let row = |v: Vec<C64>| Value::Vector(Array1::from_vec(v).into());
    if nargout >= 2 {
        Ok(Value::Tuple(vec![row(s_e), row(s_h)]))
    } else {
        Ok(row(s_e))
    }
}

/// `ij2k(i, j, ny)` — convert 1-based grid indices `(i, j)` to flat
/// column-major index `k = (j-1)*ny + i`. Note: the third argument is `ny`
/// (the row count), not `nx`.
fn builtin_ij2k(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ij2k", &args, 3)?;
    let i = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ij2k: i: {e}")))?;
    let j = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ij2k: j: {e}")))?;
    let ny = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ij2k: ny: {e}")))?;
    if i < 1 || i > ny || j < 1 || ny == 0 {
        return Err(ScriptError::type_err(format!(
            "ij2k: out of range (i={i}, j={j}, ny={ny})"
        )));
    }
    let k = (j - 1) * ny + i;
    Ok(Value::Scalar(k as f64))
}

/// `ijk2k(i, j, kk, ny, nx)` — convert 1-based 3-D grid indices to flat
/// column-major-of-pages index `k = ((kk-1)*nx + (j-1))*ny + i`. The
/// fourth and fifth arguments are `ny` (rows) and `nx` (cols), in that
/// order — matching the meshgrid / Tensor3 convention.
fn builtin_ijk2k(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("ijk2k", &args, 5)?;
    let i = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ijk2k: i: {e}")))?;
    let j = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ijk2k: j: {e}")))?;
    let kk = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ijk2k: kk: {e}")))?;
    let ny = args[3]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ijk2k: ny: {e}")))?;
    let nx = args[4]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("ijk2k: nx: {e}")))?;
    if i < 1 || i > ny || j < 1 || j > nx || kk < 1 || ny == 0 || nx == 0 {
        return Err(ScriptError::type_err(format!(
            "ijk2k: out of range (i={i}, j={j}, kk={kk}, ny={ny}, nx={nx})"
        )));
    }
    let k = ((kk - 1) * nx + (j - 1)) * ny + i;
    Ok(Value::Scalar(k as f64))
}

/// `k2ijk(k, ny, nx)` — inverse of `ijk2k`. Returns a tuple `[i, j, kk]`
/// of 1-based 3-D grid indices.
fn builtin_k2ijk(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("k2ijk", &args, 3)?;
    let k = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("k2ijk: k: {e}")))?;
    let ny = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("k2ijk: ny: {e}")))?;
    let nx = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("k2ijk: nx: {e}")))?;
    if k < 1 || ny == 0 || nx == 0 {
        return Err(ScriptError::type_err(format!(
            "k2ijk: out of range (k={k}, ny={ny}, nx={nx})"
        )));
    }
    let k0 = k - 1;
    let i = (k0 % ny) + 1;
    let rest = k0 / ny;
    let j = (rest % nx) + 1;
    let kk = (rest / nx) + 1;
    Ok(Value::Tuple(vec![
        Value::Scalar(i as f64),
        Value::Scalar(j as f64),
        Value::Scalar(kk as f64),
    ]))
}

/// `k2ij(k, ny)` — inverse of `ij2k`. Returns a tuple `[i, j]` of 1-based
/// grid indices, destructurable via `[i, j] = k2ij(k, ny)`.
fn builtin_k2ij(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("k2ij", &args, 2)?;
    let k = args[0]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("k2ij: k: {e}")))?;
    let ny = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("k2ij: ny: {e}")))?;
    if k < 1 || ny == 0 {
        return Err(ScriptError::type_err(format!(
            "k2ij: out of range (k={k}, ny={ny})"
        )));
    }
    let k0 = k - 1;
    let i = (k0 % ny) + 1;
    let j = (k0 / ny) + 1;
    Ok(Value::Tuple(vec![
        Value::Scalar(i as f64),
        Value::Scalar(j as f64),
    ]))
}

/// `sprand(m, n, density)` — random sparse matrix with approximately density*m*n non-zeros.
fn builtin_sprand(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("sprand", &args, 3)?;
    let m = count_arg(&args[0])?;
    let n = count_arg(&args[1])?;
    let density = arg_f64(&args[2])?;
    if density < 0.0 || density > 1.0 {
        return Err(ScriptError::runtime(
            "sprand: density must be in [0, 1]".to_string(),
        ));
    }
    let total = require_elems("sprand", &[m, n], rustlab_core::ELEM_C64)?;
    let val_dist = Uniform::new(0.0_f64, 1.0);
    let target_nnz = (density * total as f64).round() as usize;
    let entries: Vec<(usize, usize, C64)> = crate::eval::rng::with_rng(|rng| {
        let mut entries: Vec<(usize, usize, C64)> = Vec::with_capacity(target_nnz);
        if density >= 0.5 {
            // For high density, iterate all positions and keep with probability=density
            for r in 0..m {
                for c in 0..n {
                    if rng.gen::<f64>() < density {
                        entries.push((r, c, Complex::new(val_dist.sample(rng), 0.0)));
                    }
                }
            }
        } else {
            // For low density, sample positions directly
            use std::collections::HashSet;
            let mut positions = HashSet::new();
            while positions.len() < target_nnz && positions.len() < total {
                let r = rng.gen_range(0..m);
                let c = rng.gen_range(0..n);
                if positions.insert((r, c)) {
                    entries.push((r, c, Complex::new(val_dist.sample(rng), 0.0)));
                }
            }
        }
        entries
    });

    Ok(Value::SparseMatrix(SparseMat::new(m, n, entries)))
}

// ─── S-parameters (Phases 1–2) ───────────────────────────────────────────────
//
// An N-port network is encoded as a `Value::Struct` with these fields:
//   __kind__        : "sparameters"   (tagged-struct sentinel; Phase 1)
//   parameter_type  : "S" | "Z" | "Y" | "T" | "ABCD"  (Phase 2 — default "S")
//   parameters      : Tensor3, shape [n_freqs, n_ports, n_ports]
//   frequencies     : real Vector, length n_freqs (Hz, strictly increasing)
//   num_ports       : Scalar
//   impedance       : Scalar (Phase 1/2 — Touchstone v1.1 carries one Z0)
//
// The double-underscore sentinel name mirrors the convention already used by
// toml_io's Tensor3 round-trip keys. The "sparameters" name covers all
// representations (S/Z/Y/...) — Display prefixes the appropriate label.

pub(super) const SPARAM_KIND: &str = "sparameters";

pub(super) fn build_sparameters_struct(
    parameters: Array3<C64>,
    freqs_real: Vec<f64>,
    z0: f64,
) -> Result<Value, ScriptError> {
    build_sparameters_tagged(parameters, freqs_real, z0, "S")
}

pub(super) fn build_sparameters_tagged(
    parameters: Array3<C64>,
    freqs_real: Vec<f64>,
    z0: f64,
    parameter_type: &str,
) -> Result<Value, ScriptError> {
    let (n_freqs, n_rows, n_cols) = parameters.dim();
    if n_rows != n_cols {
        return Err(ScriptError::type_err(format!(
            "sparameters: S array must be square in ports, got {}x{}",
            n_rows, n_cols
        )));
    }
    if freqs_real.len() != n_freqs {
        return Err(ScriptError::type_err(format!(
            "sparameters: frequencies length ({}) must equal n_freqs ({})",
            freqs_real.len(),
            n_freqs
        )));
    }
    for w in freqs_real.windows(2) {
        if !(w[1] > w[0]) {
            return Err(ScriptError::type_err(
                "sparameters: frequencies must be strictly increasing".to_string(),
            ));
        }
    }
    if !(z0 > 0.0) {
        return Err(ScriptError::type_err(format!(
            "sparameters: reference impedance must be positive, got {z0}"
        )));
    }
    let freqs_c: CVector = Array1::from_iter(freqs_real.iter().map(|&f| Complex::new(f, 0.0)));

    let mut fields: HashMap<String, Value> = HashMap::new();
    fields.insert("__kind__".to_string(), Value::Str(SPARAM_KIND.to_string()));
    fields.insert(
        "parameter_type".to_string(),
        Value::Str(parameter_type.to_string()),
    );
    fields.insert("parameters".to_string(), Value::Tensor3(parameters.into()));
    fields.insert("frequencies".to_string(), Value::Vector(freqs_c.into()));
    fields.insert("num_ports".to_string(), Value::Scalar(n_rows as f64));
    fields.insert("impedance".to_string(), Value::Scalar(z0));
    Ok(Value::Struct(fields))
}

/// True iff `v` is a struct carrying the sparameters sentinel.
pub fn is_sparameters(v: &Value) -> bool {
    if let Value::Struct(fields) = v {
        if let Some(Value::Str(s)) = fields.get("__kind__") {
            return s == SPARAM_KIND;
        }
    }
    false
}

fn unpack_sparameters<'a>(
    name: &str,
    v: &'a Value,
) -> Result<(usize, &'a Array3<C64>, &'a CVector, f64), ScriptError> {
    let (_t, n, p, f, z) = unpack_sparameters_typed(name, v)?;
    Ok((n, p, f, z))
}

pub(super) fn unpack_sparameters_typed<'a>(
    name: &str,
    v: &'a Value,
) -> Result<(String, usize, &'a Array3<C64>, &'a CVector, f64), ScriptError> {
    let fields = match v {
        Value::Struct(f) if is_sparameters(v) => f,
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: expected an sparameters network, got {}",
                other.type_name()
            )))
        }
    };
    let parameters = match fields.get("parameters") {
        Some(Value::Tensor3(t)) => t,
        _ => {
            return Err(ScriptError::type_err(format!(
                "{name}: sparameters struct missing tensor3 field 'parameters'"
            )))
        }
    };
    let frequencies = match fields.get("frequencies") {
        Some(Value::Vector(v)) => v,
        _ => {
            return Err(ScriptError::type_err(format!(
                "{name}: sparameters struct missing vector field 'frequencies'"
            )))
        }
    };
    let n_ports = match fields.get("num_ports") {
        Some(Value::Scalar(n)) => *n as usize,
        _ => {
            return Err(ScriptError::type_err(format!(
                "{name}: sparameters struct missing scalar field 'num_ports'"
            )))
        }
    };
    let z0 = match fields.get("impedance") {
        Some(Value::Scalar(z)) => *z,
        _ => {
            return Err(ScriptError::type_err(format!(
                "{name}: sparameters struct missing scalar field 'impedance'"
            )))
        }
    };
    // Default to "S" if the field is absent (e.g. Phase-1 structs created
    // before the parameter_type field existed, or hand-built via struct()).
    let ptype = match fields.get("parameter_type") {
        Some(Value::Str(s)) => s.clone(),
        _ => "S".to_string(),
    };
    Ok((ptype, n_ports, parameters, frequencies, z0))
}

fn builtin_sparameters(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("sparameters", &args, 1, 3)?;

    // (1) String → Touchstone file path
    if args.len() == 1 {
        if let Value::Str(path) = &args[0] {
            let path = crate::path_jail::check_path(path).map_err(ScriptError::runtime)?;
            let data =
                super::touchstone::read_touchstone(&path).map_err(|e| ScriptError::runtime(e))?;
            let mut v = build_sparameters_struct(data.parameters, data.frequencies, data.z0)?;
            // Phase 6: attach noise-parameter fields if the file carried them.
            if let Some(noise) = data.noise {
                if let Value::Struct(ref mut fields) = v {
                    let nfreqs_c: CVector =
                        Array1::from_iter(noise.frequencies.iter().map(|&f| Complex::new(f, 0.0)));
                    let nfmin_c: CVector =
                        Array1::from_iter(noise.nf_min_db.iter().map(|&v| Complex::new(v, 0.0)));
                    let gopt_c: CVector = Array1::from(noise.gamma_opt);
                    let rn_c: CVector = Array1::from_iter(
                        noise.rn_normalised.iter().map(|&v| Complex::new(v, 0.0)),
                    );
                    fields.insert(
                        "noise_frequencies".to_string(),
                        Value::Vector(nfreqs_c.into()),
                    );
                    fields.insert("nf_min".to_string(), Value::Vector(nfmin_c.into()));
                    fields.insert("gamma_opt".to_string(), Value::Vector(gopt_c.into()));
                    fields.insert("rn".to_string(), Value::Vector(rn_c.into()));
                }
            }
            return Ok(v);
        }
        return Err(ScriptError::type_err(
            "sparameters: 1-arg form expects a filename string".to_string(),
        ));
    }

    // (2) sparameters(S, freqs)
    // (3) sparameters(S, freqs, Z0)
    let parameters = match &args[0] {
        Value::Tensor3(t) => (**t).clone(),
        other => {
            return Err(ScriptError::type_err(format!(
                "sparameters: first argument must be a tensor3 of S parameters, got {}",
                other.type_name()
            )))
        }
    };
    let freqs_vec = match &args[1] {
        Value::Vector(v) => v.iter().map(|c| c.re).collect::<Vec<f64>>(),
        Value::Scalar(s) => vec![*s],
        other => {
            return Err(ScriptError::type_err(format!(
                "sparameters: second argument must be a real frequency vector, got {}",
                other.type_name()
            )))
        }
    };
    let z0 = if args.len() == 3 {
        args[2].to_scalar().map_err(|e| {
            ScriptError::type_err(format!("sparameters: bad reference impedance: {e}"))
        })?
    } else {
        50.0
    };
    build_sparameters_struct(parameters, freqs_vec, z0)
}

fn builtin_nports(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("nports", &args, 1)?;
    let (n, _, _, _) = unpack_sparameters("nports", &args[0])?;
    Ok(Value::Scalar(n as f64))
}

fn builtin_freqs(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("freqs", &args, 1)?;
    let (_, _, f, _) = unpack_sparameters("freqs", &args[0])?;
    Ok(Value::Vector(f.clone().into()))
}

fn sij_slice(parameters: &Array3<C64>, i: usize, j: usize) -> CVector {
    let n_freqs = parameters.shape()[0];
    let mut out: Vec<C64> = Vec::with_capacity(n_freqs);
    for k in 0..n_freqs {
        out.push(parameters[[k, i, j]]);
    }
    Array1::from(out)
}

fn builtin_sij(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("sij", &args, 3)?;
    let (n, parameters, _, _) = unpack_sparameters("sij", &args[0])?;
    let i_one = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("sij: bad port index i: {e}")))?;
    let j_one = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("sij: bad port index j: {e}")))?;
    if !(1..=n).contains(&i_one) || !(1..=n).contains(&j_one) {
        return Err(ScriptError::runtime(format!(
            "sij: port indices (i={i_one}, j={j_one}) out of range 1..={n}"
        )));
    }
    Ok(Value::Vector(
        sij_slice(parameters, i_one - 1, j_one - 1).into(),
    ))
}

fn sij_sugar(name: &str, args: Vec<Value>, i: usize, j: usize) -> Result<Value, ScriptError> {
    check_args(name, &args, 1)?;
    let (n, parameters, _, _) = unpack_sparameters(name, &args[0])?;
    if n < i.max(j) {
        return Err(ScriptError::runtime(format!(
            "{name}: requires at least {}-port network, got {n}-port",
            i.max(j)
        )));
    }
    Ok(Value::Vector(sij_slice(parameters, i - 1, j - 1).into()))
}

fn builtin_s11(args: Vec<Value>) -> Result<Value, ScriptError> {
    sij_sugar("s11", args, 1, 1)
}
fn builtin_s12(args: Vec<Value>) -> Result<Value, ScriptError> {
    sij_sugar("s12", args, 1, 2)
}
fn builtin_s21(args: Vec<Value>) -> Result<Value, ScriptError> {
    sij_sugar("s21", args, 2, 1)
}
fn builtin_s22(args: Vec<Value>) -> Result<Value, ScriptError> {
    sij_sugar("s22", args, 2, 2)
}

// ─── S-parameters Phase 2: conversions + cascade + deembed + newref ──────────

/// Generic conversion-builtin shell: unpack typed sparameters, run a
/// closed-form converter on the parameter Tensor3, repack with a new tag.
fn convert_builtin<F>(
    name: &str,
    new_tag: &str,
    args: Vec<Value>,
    expected_input_tag: Option<&str>,
    op: F,
) -> Result<Value, ScriptError>
where
    F: FnOnce(&Array3<C64>, f64) -> Result<Array3<C64>, String>,
{
    check_args(name, &args, 1)?;
    let (ptype, _n, params, freqs, z0) = unpack_sparameters_typed(name, &args[0])?;
    if let Some(want) = expected_input_tag {
        if ptype != want {
            return Err(ScriptError::type_err(format!(
                "{name}: expected a {want}-parameter network, got {ptype}-parameters"
            )));
        }
    }
    let new_params = op(params, z0).map_err(|e| ScriptError::runtime(format!("{name}: {e}")))?;
    let freqs_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    build_sparameters_tagged(new_params, freqs_real, z0, new_tag)
}

fn builtin_s2z(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("s2z", "Z", args, Some("S"), |p, z0| {
        super::sparam_conv::s_to_z(p, z0)
    })
}
fn builtin_z2s(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("z2s", "S", args, Some("Z"), |p, z0| {
        super::sparam_conv::z_to_s(p, z0)
    })
}
fn builtin_s2y(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("s2y", "Y", args, Some("S"), |p, z0| {
        super::sparam_conv::s_to_y(p, z0)
    })
}
fn builtin_y2s(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("y2s", "S", args, Some("Y"), |p, z0| {
        super::sparam_conv::y_to_s(p, z0)
    })
}
fn builtin_s2t(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("s2t", "T", args, Some("S"), |p, _z0| {
        super::sparam_conv::s_to_t(p)
    })
}
fn builtin_t2s(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("t2s", "S", args, Some("T"), |p, _z0| {
        super::sparam_conv::t_to_s(p)
    })
}
fn builtin_s2abcd(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("s2abcd", "ABCD", args, Some("S"), |p, z0| {
        super::sparam_conv::s_to_abcd(p, z0)
    })
}
fn builtin_abcd2s(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("abcd2s", "S", args, Some("ABCD"), |p, z0| {
        super::sparam_conv::abcd_to_s(p, z0)
    })
}

/// Single-ended 4-port → mixed-mode 4-port (Sdd / Sdc / Scd / Scc layout).
/// Tag transitions S → Smm; pairing convention is (port1, port3) = diff pair 1,
/// (port2, port4) = diff pair 2.
fn builtin_s2smm(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("s2smm", "Smm", args, Some("S"), |p, _z0| {
        super::sparam_conv::s_to_smm(p)
    })
}

/// Mixed-mode 4-port → single-ended 4-port. Tag transitions Smm → S.
fn builtin_smm2s(args: Vec<Value>) -> Result<Value, ScriptError> {
    convert_builtin("smm2s", "S", args, Some("Smm"), |p, _z0| {
        super::sparam_conv::smm_to_s(p)
    })
}

fn builtin_newref(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("newref", &args, 2)?;
    let (ptype, _n, params, freqs, z_old) = unpack_sparameters_typed("newref", &args[0])?;
    if ptype != "S" {
        return Err(ScriptError::type_err(format!(
            "newref: input must be S-parameters (got {ptype})"
        )));
    }
    let z_new = args[1]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("newref: bad new impedance: {e}")))?;
    if !(z_new > 0.0) {
        return Err(ScriptError::runtime(format!(
            "newref: new reference impedance must be positive (got {z_new})"
        )));
    }
    let new_params = super::sparam_conv::renormalise_s(params, z_old, z_new)
        .map_err(|e| ScriptError::runtime(format!("newref: {e}")))?;
    let freqs_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    // Build with the *new* Z0 in the impedance field.
    build_sparameters_tagged(new_params, freqs_real, z_new, "S")
}

fn builtin_cascade(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 {
        return Err(ScriptError::runtime(
            "cascade: requires at least two sparameters networks".to_string(),
        ));
    }
    // Validate every argument is S-typed sparameters; collect their parameter
    // arrays and freqs to verify the grid matches.
    let mut params_vec: Vec<Array3<C64>> = Vec::with_capacity(args.len());
    let mut freqs_ref: Option<CVector> = None;
    let mut z0_ref: Option<f64> = None;
    for (idx, a) in args.iter().enumerate() {
        let (ptype, _n, params, freqs, z0) =
            unpack_sparameters_typed(&format!("cascade arg {}", idx + 1), a)?;
        if ptype != "S" {
            return Err(ScriptError::type_err(format!(
                "cascade arg {}: expected S-parameters, got {ptype}",
                idx + 1
            )));
        }
        if let Some(f0) = &freqs_ref {
            if f0.len() != freqs.len() {
                return Err(ScriptError::runtime(format!(
                    "cascade arg {}: frequency vector length differs from arg 1 ({} vs {})",
                    idx + 1,
                    freqs.len(),
                    f0.len()
                )));
            }
            for (k, (a, b)) in f0.iter().zip(freqs.iter()).enumerate() {
                if (a.re - b.re).abs() > 1e-9 * a.re.abs().max(1.0) {
                    return Err(ScriptError::runtime(format!(
                        "cascade arg {}: frequency point {} differs from arg 1 ({} vs {})",
                        idx + 1,
                        k,
                        b.re,
                        a.re
                    )));
                }
            }
        } else {
            freqs_ref = Some(freqs.clone());
        }
        if let Some(z) = z0_ref {
            if (z - z0).abs() > 1e-12 {
                return Err(ScriptError::runtime(format!(
                    "cascade arg {}: reference impedance differs from arg 1 ({} vs {})",
                    idx + 1,
                    z0,
                    z
                )));
            }
        } else {
            z0_ref = Some(z0);
        }
        params_vec.push(params.clone());
    }
    let cascaded = super::sparam_conv::cascade_s_chain(&params_vec)
        .map_err(|e| ScriptError::runtime(format!("cascade: {e}")))?;
    let freqs_real: Vec<f64> = freqs_ref.unwrap().iter().map(|c| c.re).collect();
    build_sparameters_tagged(cascaded, freqs_real, z0_ref.unwrap(), "S")
}

fn builtin_deembed(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("deembed", &args, 3)?;
    let (pt_m, _, p_m, freqs, z0) = unpack_sparameters_typed("deembed meas", &args[0])?;
    let (pt_l, _, p_l, freqs_l, z0_l) = unpack_sparameters_typed("deembed left", &args[1])?;
    let (pt_r, _, p_r, freqs_r, z0_r) = unpack_sparameters_typed("deembed right", &args[2])?;
    for (label, tag) in [("meas", &pt_m), ("left", &pt_l), ("right", &pt_r)] {
        if tag.as_str() != "S" {
            return Err(ScriptError::type_err(format!(
                "deembed {label}: expected S-parameters, got {tag}"
            )));
        }
    }
    if freqs.len() != freqs_l.len() || freqs.len() != freqs_r.len() {
        return Err(ScriptError::runtime(
            "deembed: meas/left/right frequency-vector lengths must match".to_string(),
        ));
    }
    if (z0 - z0_l).abs() > 1e-12 || (z0 - z0_r).abs() > 1e-12 {
        return Err(ScriptError::runtime(
            "deembed: meas/left/right reference impedances must match".to_string(),
        ));
    }
    let dut = super::sparam_conv::deembed_s(p_m, p_l, p_r)
        .map_err(|e| ScriptError::runtime(format!("deembed: {e}")))?;
    let freqs_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    build_sparameters_tagged(dut, freqs_real, z0, "S")
}

fn builtin_parameter_type(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("parameter_type", &args, 1)?;
    let (ptype, _, _, _, _) = unpack_sparameters_typed("parameter_type", &args[0])?;
    Ok(Value::Str(ptype))
}

/// Generic accessor for an optional noise-data field on the sparameters
/// struct. Returns the bare vector if present, or a clear error if the
/// network has no noise data (i.e. the file didn't carry a noise block).
fn noise_field(name: &str, field: &str, v: &Value) -> Result<Value, ScriptError> {
    let fields = match v {
        Value::Struct(f) if is_sparameters(v) => f,
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: expected an sparameters network, got {}",
                other.type_name()
            )))
        }
    };
    match fields.get(field) {
        Some(val) => Ok(val.clone()),
        None => Err(ScriptError::runtime(format!(
            "{name}: this network has no noise-parameter data (the .s2p file did not include a noise block)"
        ))),
    }
}

fn builtin_noise_freqs(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("noise_freqs", &args, 1)?;
    noise_field("noise_freqs", "noise_frequencies", &args[0])
}

fn builtin_nfmin(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("nfmin", &args, 1)?;
    noise_field("nfmin", "nf_min", &args[0])
}

fn builtin_gamma_opt(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gamma_opt", &args, 1)?;
    noise_field("gamma_opt", "gamma_opt", &args[0])
}

fn builtin_rn(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("rn", &args, 1)?;
    noise_field("rn", "rn", &args[0])
}

fn builtin_has_noise(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("has_noise", &args, 1)?;
    let fields = match &args[0] {
        Value::Struct(f) if is_sparameters(&args[0]) => f,
        other => {
            return Err(ScriptError::type_err(format!(
                "has_noise: expected an sparameters network, got {}",
                other.type_name()
            )))
        }
    };
    Ok(Value::Bool(fields.contains_key("nf_min")))
}

/// `s2td(s, i, j)` / `s2td(s, i, j, "impulse"|"step")` — convert one Sij(f)
/// trace to a time-domain impulse or step response via IFFT. The frequency
/// grid must be uniformly spaced (interp_freq onto a uniform grid first if
/// not). For a band-limited spectrum starting at f0 > 0 the result is the
/// baseband-equivalent response (no DC extrapolation is performed).
///
/// Returns `[t, y]` where `t` is in seconds (length 2·N) and `y` is real.
fn builtin_s2td(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("s2td", &args, 3, 4)?;
    let (_, n_ports, params, freqs, _z0) = unpack_sparameters_typed("s2td", &args[0])?;
    let i_one = args[1]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("s2td: i: {e}")))?;
    let j_one = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("s2td: j: {e}")))?;
    if !(1..=n_ports).contains(&i_one) || !(1..=n_ports).contains(&j_one) {
        return Err(ScriptError::runtime(format!(
            "s2td: port indices (i={i_one}, j={j_one}) out of range 1..={n_ports}"
        )));
    }
    let mode = if args.len() == 4 {
        let s = args[3]
            .to_str()
            .map_err(|e| ScriptError::type_err(format!("s2td: mode: {e}")))?;
        match s.to_ascii_lowercase().as_str() {
            "impulse" => "impulse",
            "step" => "step",
            other => {
                return Err(ScriptError::runtime(format!(
                    "s2td: unknown mode \"{other}\" (expected \"impulse\" or \"step\")"
                )))
            }
        }
    } else {
        "step"
    };

    // Uniform-grid check.
    let f_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    let n = f_real.len();
    if n < 2 {
        return Err(ScriptError::runtime(
            "s2td: need at least 2 frequency points".to_string(),
        ));
    }
    let df = f_real[1] - f_real[0];
    for k in 1..n {
        let actual = f_real[k] - f_real[k - 1];
        if (actual - df).abs() > 1e-6 * df.abs().max(1.0) {
            return Err(ScriptError::runtime(format!(
                "s2td: frequency grid must be uniformly spaced (df = {df} at start, {actual} between samples {} and {k}); use interp_freq onto a uniform grid first",
                k - 1
            )));
        }
    }

    let sij = sij_slice(params, i_one - 1, j_one - 1);

    // Build a 2N-point conjugate-symmetric spectrum so the IFFT yields a
    // real signal. Layout (for spectrum length L):
    //   X[0]      = sij[0]   (DC bin)
    //   X[1..N]   = sij[1..N]
    //   X[N..L-N+1] = 0 + 0j (Nyquist + zero-padding for length round-up)
    //   X[L-N+1..L] = conj(sij[1..N]) reversed
    // `ifft` accepts any length these days, but we still round 2N up to
    // the next power of two: it keeps the radix-2 fast path, and the
    // zero-padding doesn't change which frequencies are represented — it
    // just gives the time signal finer time resolution. Output length
    // and dt below depend on this padded size.
    let min_len = 2 * n;
    let big_n = min_len.next_power_of_two();
    let mut spectrum = vec![Complex::new(0.0, 0.0); big_n];
    spectrum[0] = sij[0];
    for k in 1..n {
        spectrum[k] = sij[k];
        spectrum[big_n - k] = sij[k].conj();
    }
    // spectrum[N..big_n-N+1] stays 0+0j (Nyquist + zero padding).

    let spectrum_v: CVector = Array1::from(spectrum);
    let time_complex = rustlab_dsp::ifft(&spectrum_v).map_err(ScriptError::Dsp)?;

    // Real part — the imaginary part should be near zero by construction.
    let mut h_real: Vec<f64> = time_complex.iter().map(|c| c.re).collect();
    // Re-scale: ifft already divides by N (or 2N), so the values are the
    // impulse response samples directly.

    if mode == "step" {
        let mut acc = 0.0_f64;
        for x in h_real.iter_mut() {
            acc += *x;
            *x = acc;
        }
    }

    // Time vector: dt = 1 / (2N · df), total time T = 1/df.
    let dt = 1.0 / (big_n as f64 * df);
    let t: Vec<f64> = (0..big_n).map(|k| k as f64 * dt).collect();

    Ok(Value::Tuple(vec![
        real_vector_value(t),
        real_vector_value(h_real),
    ]))
}

/// `interp_freq(s, freqs_new)` — linearly interpolate an sparameters network
/// onto a new frequency grid. Required for cascading two networks measured
/// on different VNA sweeps and for unifying multiple measurements onto a
/// common grid.
fn builtin_interp_freq(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("interp_freq", &args, 2)?;
    let (ptype, _n, params, freqs, z0) = unpack_sparameters_typed("interp_freq", &args[0])?;
    if ptype != "S" {
        return Err(ScriptError::type_err(format!(
            "interp_freq: input must be S-parameters (got {ptype})"
        )));
    }
    let freqs_old: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    let freqs_new: Vec<f64> = match &args[1] {
        Value::Vector(v) => v.iter().map(|c| c.re).collect(),
        Value::Scalar(s) => vec![*s],
        other => {
            return Err(ScriptError::type_err(format!(
                "interp_freq: freqs_new must be a real vector, got {}",
                other.type_name()
            )))
        }
    };
    let new_params = super::sparam_conv::interp_freq(params, &freqs_old, &freqs_new)
        .map_err(|e| ScriptError::runtime(format!("interp_freq: {e}")))?;
    build_sparameters_tagged(new_params, freqs_new, z0, "S")
}

// ─── S-parameters Phase 3: Smith chart plotting ──────────────────────────────
//
// `smith()` marks the current subplot as a Smith chart (`SubplotState::smith`)
// and pushes the reflection coefficients as ordinary series. Each backend
// draws the grid, its value labels, and the unit-disk framing itself, from
// `rustlab_plot::smith`.

/// Mark the current subplot as a Smith chart: grid, equal aspect, the view
/// square, and default title. Cartesian axis titles are cleared — the chart
/// has no Cartesian axes.
fn finalize_smith_axes(grid: rustlab_plot::smith::SmithGrid) {
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        let sp = fig.current_mut();
        let h = rustlab_plot::smith::VIEW_HALF_WIDTH;
        sp.smith = Some(grid);
        sp.axis_equal = true;
        sp.xlim = (Some(-h), Some(h));
        sp.ylim = (Some(-h), Some(h));
        if sp.title.is_empty() {
            sp.title = "Smith Chart".to_string();
        }
        sp.xlabel.clear();
        sp.ylabel.clear();
    });
}

/// Run `f` with `hold` on, then restore the caller's hold state.
fn with_hold<T>(f: impl FnOnce() -> T) -> T {
    let saved = FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        let saved = fig.hold;
        fig.hold = true;
        saved
    });
    let out = f();
    FIGURE.with(|fig| fig.borrow_mut().hold = saved);
    out
}

/// Push one reflection-coefficient trace onto the current Smith chart. A
/// single value is a marker; a line through one point would not be drawn.
fn push_smith_trace(gamma: &CVector, label: &str, color: Option<SeriesColor>) {
    let xs: Vec<f64> = gamma.iter().map(|c| c.re).collect();
    let ys: Vec<f64> = gamma.iter().map(|c| c.im).collect();
    with_hold(|| {
        if xs.len() == 1 {
            push_xy_scatter(xs, ys, label, "", color);
        } else {
            push_xy_line(xs, ys, label, "", color, LineStyle::Solid);
        }
    });
}

/// A MATLAB-style colour value: a name or letter (`"r"`, `"red"`),
/// `"#rrggbb"`, or an `[r g b]` triplet with each part in [0, 1].
fn parse_color_value(name: &str, v: &Value) -> Result<SeriesColor, ScriptError> {
    if let Value::Str(text) = v {
        return SeriesColor::parse(text).ok_or_else(|| {
            ScriptError::runtime(format!(
                "{name}: unrecognized color '{text}' (known: {}, \"#rrggbb\", or [r g b] in [0, 1])",
                SeriesColor::KNOWN_NAMES
            ))
        });
    }
    let parts: Vec<C64> = match v {
        Value::Vector(x) => x.iter().copied().collect(),
        Value::Matrix(m) if m.len() == 3 => m.iter().copied().collect(),
        other => {
            return Err(ScriptError::type_err(format!(
                "{name}: color must be a string or an [r g b] triplet, got {}",
                other.type_name()
            )))
        }
    };
    if parts.len() != 3
        || parts
            .iter()
            .any(|c| c.im != 0.0 || !(0.0..=1.0).contains(&c.re))
    {
        return Err(ScriptError::runtime(format!(
            "{name}: an [r g b] color needs three real values in [0, 1]"
        )));
    }
    let b = |c: &C64| (c.re * 255.0).round() as u8;
    Ok(SeriesColor::Rgb(b(&parts[0]), b(&parts[1]), b(&parts[2])))
}

/// Warn when part of a trace lies outside the drawn square, where it is
/// clipped.
fn warn_smith_outside(name: &str, label: &str, gamma: &CVector) {
    let h = rustlab_plot::smith::VIEW_HALF_WIDTH;
    let finite: Vec<&C64> = gamma
        .iter()
        .filter(|c| c.re.is_finite() && c.im.is_finite())
        .collect();
    let outside = finite
        .iter()
        .filter(|c| c.re.abs() > h || c.im.abs() > h)
        .count();
    if outside > 0 {
        let max = finite.iter().map(|c| c.norm()).fold(0.0_f64, f64::max);
        eprintln!(
            "{name}: warning: {outside} of {} {label} values lie outside the chart (largest |Γ| = {max:.3}) and are clipped",
            finite.len()
        );
    }
}

/// Optional trailing name-value pairs for `smith`: `"grid"`, `"Color"`, and
/// `"DisplayName"` / `"label"` (MATLAB-style legend text for a single trace).
fn parse_smith_options(
    args: &[Value],
) -> Result<
    (
        Option<rustlab_plot::smith::SmithGrid>,
        Option<SeriesColor>,
        Option<String>,
    ),
    ScriptError,
> {
    use rustlab_plot::smith::SmithGrid;
    let mut grid = None;
    let mut color = None;
    let mut display_name = None;
    let mut i = 0;
    while i < args.len() {
        let key = args[i]
            .to_str()
            .map_err(|e| ScriptError::type_err(format!("smith: option key: {e}")))?;
        if i + 1 >= args.len() {
            return Err(ScriptError::type_err(format!(
                "smith: option '{key}' is missing its value"
            )));
        }
        match key.to_ascii_lowercase().as_str() {
            "color" | "colour" => color = Some(parse_color_value("smith", &args[i + 1])?),
            "displayname" | "display_name" | "label" => {
                let v = args[i + 1].to_str().map_err(|e| {
                    ScriptError::type_err(format!(
                        "smith: 'DisplayName' value must be a string: {e}"
                    ))
                })?;
                display_name = Some(v);
            }
            "grid" => {
                let v = args[i + 1].to_str().map_err(|e| {
                    ScriptError::type_err(format!("smith: 'grid' value must be a string: {e}"))
                })?;
                grid = Some(SmithGrid::parse(&v).ok_or_else(|| {
                    ScriptError::runtime(format!(
                        "smith: 'grid' must be one of \"Z\", \"Y\", \"ZY\" (got \"{v}\")"
                    ))
                })?);
            }
            other => {
                return Err(ScriptError::type_err(format!(
                    "smith: unknown option '{other}' (supported: \"grid\", \"Color\", \"DisplayName\")"
                )));
            }
        }
        i += 2;
    }
    Ok((grid, color, display_name))
}

/// `smith(...)` — render a Smith chart of one or more reflection-coefficient
/// traces. Calling forms:
///   smith(s)                          — plot s11 (and s22 if 2-port)
///   smith(s, i, j)                    — plot the specific port pair Sij
///   smith(gamma)                      — plot a raw complex reflection vector
///   smith(filename)                   — equivalent to smith(sparameters(filename))
///   smith(..., "grid", "Z"|"Y"|"ZY")  — grid mode (default "Z")
fn builtin_smith(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(
            "smith: requires at least one argument".to_string(),
        ));
    }

    // Split positional args from trailing name-value option pairs.
    // The form `smith(s, "grid", "Z")` and `smith(s, i, j, "grid", "Z")` are
    // both supported. Heuristic: pairs of (Str, *) at the tail are options.
    const SMITH_OPTION_KEYS: &[&str] = &[
        "grid",
        "color",
        "colour",
        "displayname",
        "display_name",
        "label",
    ];
    let mut positional_end = args.len();
    while positional_end >= 2 {
        let key_idx = positional_end - 2;
        if matches!(args[key_idx], Value::Str(_))
            && SMITH_OPTION_KEYS.iter().any(|k| {
                args[key_idx]
                    .to_str()
                    .map(|s| s.eq_ignore_ascii_case(k))
                    .unwrap_or(false)
            })
        {
            positional_end -= 2;
        } else {
            break;
        }
    }
    let positional = &args[..positional_end];
    let options = &args[positional_end..];
    let (grid_opt, color, display_name) = parse_smith_options(options)?;

    // Resolve positional args into one or more (label, gamma) traces.
    let mut traces: Vec<(String, CVector)> = match positional.len() {
        1 => match &positional[0] {
            // String → Touchstone path
            Value::Str(path) => {
                let net = builtin_sparameters(vec![Value::Str(path.clone())])?;
                smith_traces_from_network(&net, None)?
            }
            // Raw complex vector → single Γ trace
            Value::Vector(v) => vec![("Γ".to_string(), (**v).clone())],
            // Single complex scalar → 1-point trace (renders as a marker-
            // like dot; useful for matching-network endpoints).
            Value::Complex(c) => {
                vec![("Γ".to_string(), Array1::from(vec![*c]))]
            }
            Value::Scalar(s) => {
                vec![(
                    "Γ".to_string(),
                    Array1::from(vec![Complex::new(*s, 0.0)]),
                )]
            }
            // Sparameters struct → s11 (and s22 if 2-port)
            v if is_sparameters(v) => smith_traces_from_network(v, None)?,
            other => {
                return Err(ScriptError::type_err(format!(
                    "smith: unsupported single argument type '{}'",
                    other.type_name()
                )))
            }
        },
        3 => {
            // smith(s, i, j) — specific port pair
            if !is_sparameters(&positional[0]) {
                return Err(ScriptError::type_err(format!(
                    "smith: 3-arg form expects sparameters network, got {}",
                    positional[0].type_name()
                )));
            }
            let i = positional[1]
                .to_usize()
                .map_err(|e| ScriptError::type_err(format!("smith: i index: {e}")))?;
            let j = positional[2]
                .to_usize()
                .map_err(|e| ScriptError::type_err(format!("smith: j index: {e}")))?;
            smith_traces_from_network(&positional[0], Some(vec![(i, j)]))?
        }
        n => {
            return Err(ScriptError::runtime(format!(
                "smith: unsupported argument count {n} (expected 1 or 3 positional args + optional name-value pairs)"
            )))
        }
    };

    // MATLAB smithplot DisplayName: one legend string for one series. An
    // empty string hides the entry (same as plot with no label). A multi-
    // trace call (default S11+S22) must use smith(s, i, j) first.
    if let Some(name) = display_name {
        if traces.len() != 1 {
            return Err(ScriptError::runtime(
                "smith: DisplayName applies to a single trace; use smith(s, i, j) \
                 (or smith(gamma)) before naming the series"
                    .to_string(),
            ));
        }
        traces[0].0 = name;
    }

    // A new chart unless `hold on` is set and this subplot is already a
    // Smith chart, as with MATLAB's smithplot under hold on.
    let previous = FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        let keep = fig.hold && fig.current().smith.is_some();
        let sp = fig.current_mut();
        if keep {
            sp.smith
        } else {
            sp.clear_2d_overlays();
            sp.title.clear();
            None
        }
    });
    let grid_mode = grid_opt
        .or(previous)
        .unwrap_or(rustlab_plot::smith::SmithGrid::Impedance);
    for (label, gamma) in traces {
        warn_smith_outside("smith", &label, &gamma);
        push_smith_trace(&gamma, &label, color);
    }
    finalize_smith_axes(grid_mode);

    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

/// Extract (label, gamma_vector) pairs from an sparameters struct. When
/// `ports` is `None`, default to S11 (and S22 if 2-port).
fn smith_traces_from_network(
    v: &Value,
    ports: Option<Vec<(usize, usize)>>,
) -> Result<Vec<(String, CVector)>, ScriptError> {
    let (ptype, n_ports, params, _freqs, _z0) = unpack_sparameters_typed("smith", v)?;
    if ptype != "S" && ptype != "Smm" {
        return Err(ScriptError::runtime(format!(
            "smith: the network holds {ptype}-parameters, not reflection coefficients; convert it first, as in {}",
            match ptype.as_str() {
                "Z" => "smith(z2s(net))",
                "Y" => "smith(y2s(net))",
                "T" => "smith(t2s(net))",
                "ABCD" => "smith(abcd2s(net))",
                _ => "with the matching *2s function",
            }
        )));
    }
    let port_list = ports.unwrap_or_else(|| {
        let mut p = vec![(1, 1)];
        if n_ports >= 2 {
            p.push((2, 2));
        }
        p
    });
    let mut traces = Vec::with_capacity(port_list.len());
    for (i, j) in port_list {
        if !(1..=n_ports).contains(&i) || !(1..=n_ports).contains(&j) {
            return Err(ScriptError::runtime(format!(
                "smith: port indices (i={i}, j={j}) out of range 1..={n_ports}"
            )));
        }
        let label = format!("S{i}{j}");
        let vec = sij_slice(params, i - 1, j - 1);
        traces.push((label, vec));
    }
    Ok(traces)
}

// ─── S-parameters Phase 5: analysis (VSWR, return loss, stability, gain) ────

fn real_vector_value(v: Vec<f64>) -> Value {
    let cv: CVector = v
        .into_iter()
        .map(|x| Complex::new(x, 0.0))
        .collect::<Vec<_>>()
        .into();
    Value::Vector(cv.into())
}

fn complex_vector_value(v: Vec<C64>) -> Value {
    let cv: CVector = v.into();
    Value::Vector(cv.into())
}

/// Extract a port index (1-based) from `args[idx]` and return the 0-based form,
/// validated against `n_ports`.
fn port_index(
    args: &[Value],
    idx: usize,
    name: &str,
    n_ports: usize,
) -> Result<usize, ScriptError> {
    let p = args[idx]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("{name}: port index: {e}")))?;
    if !(1..=n_ports).contains(&p) {
        return Err(ScriptError::runtime(format!(
            "{name}: port {p} out of range 1..={n_ports}"
        )));
    }
    Ok(p - 1)
}

fn require_2port_analysis(name: &str, n_ports: usize) -> Result<(), ScriptError> {
    if n_ports != 2 {
        return Err(ScriptError::runtime(format!(
            "{name}: requires a 2-port network (got {n_ports}-port)"
        )));
    }
    Ok(())
}

fn builtin_vswr(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("vswr", &args, 2)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("vswr", &args[0])?;
    let port_zero = port_index(&args, 1, "vswr", n_ports)?;
    Ok(real_vector_value(super::sparam_analysis::vswr(
        params, port_zero,
    )))
}

fn builtin_return_loss(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("return_loss", &args, 2)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("return_loss", &args[0])?;
    let port_zero = port_index(&args, 1, "return_loss", n_ports)?;
    Ok(real_vector_value(super::sparam_analysis::return_loss_db(
        params, port_zero,
    )))
}

fn builtin_insertion_loss(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("insertion_loss", &args, 3)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("insertion_loss", &args[0])?;
    let i_zero = port_index(&args, 1, "insertion_loss", n_ports)?;
    let j_zero = port_index(&args, 2, "insertion_loss", n_ports)?;
    Ok(real_vector_value(
        super::sparam_analysis::insertion_loss_db(params, i_zero, j_zero),
    ))
}

/// Coerce a gamma argument to a Vec<C64>: accepts a complex scalar, a real
/// scalar, or a complex vector. The math layer handles broadcasting of
/// length-1 input.
fn coerce_gamma_arg(name: &str, v: &Value) -> Result<Vec<C64>, ScriptError> {
    match v {
        Value::Complex(c) => Ok(vec![*c]),
        Value::Scalar(s) => Ok(vec![Complex::new(*s, 0.0)]),
        Value::Vector(vec) => Ok(vec.iter().cloned().collect()),
        other => Err(ScriptError::type_err(format!(
            "{name}: gamma must be complex, scalar, or vector (got {})",
            other.type_name()
        ))),
    }
}

fn builtin_gammain(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gammain", &args, 2)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("gammain", &args[0])?;
    require_2port_analysis("gammain", n_ports)?;
    let gl = coerce_gamma_arg("gammain", &args[1])?;
    let g = super::sparam_analysis::gamma_in(params, &gl).map_err(|e| ScriptError::runtime(e))?;
    Ok(complex_vector_value(g))
}

fn builtin_gammaout(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gammaout", &args, 2)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("gammaout", &args[0])?;
    require_2port_analysis("gammaout", n_ports)?;
    let gs = coerce_gamma_arg("gammaout", &args[1])?;
    let g = super::sparam_analysis::gamma_out(params, &gs).map_err(|e| ScriptError::runtime(e))?;
    Ok(complex_vector_value(g))
}

fn builtin_stabilityk(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("stabilityk", &args, 1)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("stabilityk", &args[0])?;
    require_2port_analysis("stabilityk", n_ports)?;
    Ok(real_vector_value(super::sparam_analysis::stability_k(
        params,
    )))
}

/// `[mu1, mu2] = stabilitymu(s)` — multi-return tuple per the existing
/// destructuring-assignment convention used by `bode`, `eig`, etc.
fn builtin_stabilitymu(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("stabilitymu", &args, 1)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("stabilitymu", &args[0])?;
    require_2port_analysis("stabilitymu", n_ports)?;
    let (mu1, mu2) = super::sparam_analysis::stability_mu(params);
    Ok(Value::Tuple(vec![
        real_vector_value(mu1),
        real_vector_value(mu2),
    ]))
}

fn builtin_gammams(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gammams", &args, 1)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("gammams", &args[0])?;
    require_2port_analysis("gammams", n_ports)?;
    Ok(complex_vector_value(super::sparam_analysis::gamma_ms(
        params,
    )))
}

fn builtin_gammaml(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gammaml", &args, 1)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("gammaml", &args[0])?;
    require_2port_analysis("gammaml", n_ports)?;
    Ok(complex_vector_value(super::sparam_analysis::gamma_ml(
        params,
    )))
}

fn builtin_gainmax(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gainmax", &args, 1)?;
    let (_, n_ports, params, _, _) = unpack_sparameters_typed("gainmax", &args[0])?;
    require_2port_analysis("gainmax", n_ports)?;
    Ok(real_vector_value(super::sparam_analysis::gain_max_db(
        params,
    )))
}

/// Tag a circles result so callers know what they got and `smith_circle`
/// can render the family.
const STAB_CIRCLES_KIND: &str = "stability_circles";
const GAIN_CIRCLES_KIND: &str = "gain_circles";

fn build_circles_struct(
    kind: &str,
    domain: &str,
    centres: Vec<C64>,
    radii: Vec<f64>,
    freqs_real: Vec<f64>,
) -> Value {
    let mut fields: HashMap<String, Value> = HashMap::new();
    fields.insert("__kind__".to_string(), Value::Str(kind.to_string()));
    fields.insert("domain".to_string(), Value::Str(domain.to_string()));
    fields.insert("centres".to_string(), complex_vector_value(centres));
    let radii_c: CVector = radii
        .into_iter()
        .map(|r| Complex::new(r, 0.0))
        .collect::<Vec<_>>()
        .into();
    fields.insert("radii".to_string(), Value::Vector(radii_c.into()));
    let freqs_c: CVector = freqs_real
        .into_iter()
        .map(|f| Complex::new(f, 0.0))
        .collect::<Vec<_>>()
        .into();
    fields.insert("frequencies".to_string(), Value::Vector(freqs_c.into()));
    Value::Struct(fields)
}

fn builtin_stability_circles(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("stability_circles", &args, 2)?;
    let (_, n_ports, params, freqs, _) = unpack_sparameters_typed("stability_circles", &args[0])?;
    require_2port_analysis("stability_circles", n_ports)?;
    let kind = args[1]
        .to_str()
        .map_err(|e| ScriptError::type_err(format!("stability_circles: kind: {e}")))?;
    let (circles, domain) = match kind.to_ascii_lowercase().as_str() {
        "input" | "source" => (
            super::sparam_analysis::input_stability_circles(params),
            "source",
        ),
        "output" | "load" => (
            super::sparam_analysis::output_stability_circles(params),
            "load",
        ),
        other => {
            return Err(ScriptError::runtime(format!(
                "stability_circles: unknown type \"{other}\" (expected \"input\" or \"output\")"
            )))
        }
    };
    let freqs_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    Ok(build_circles_struct(
        STAB_CIRCLES_KIND,
        domain,
        circles.centres,
        circles.radii,
        freqs_real,
    ))
}

fn builtin_gain_circles(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args("gain_circles", &args, 2)?;
    let (_, n_ports, params, freqs, _) = unpack_sparameters_typed("gain_circles", &args[0])?;
    require_2port_analysis("gain_circles", n_ports)?;
    let gain_db = args[1]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("gain_circles: gain_db: {e}")))?;
    let circles = super::sparam_analysis::gain_circles(params, gain_db);
    let freqs_real: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    Ok(build_circles_struct(
        GAIN_CIRCLES_KIND,
        "load",
        circles.centres,
        circles.radii,
        freqs_real,
    ))
}

/// `smith_circle(centre, radius)` / `smith_circle(centre, radius, label)` —
/// overlay a single parametric circle on the active Smith axes. Useful for
/// drawing stability and gain circles individually, or for overlaying
/// `stability_circles(...)` / `gain_circles(...)` results by iterating the
/// struct's centres and radii vectors.
fn builtin_smith_circle(args: Vec<Value>) -> Result<Value, ScriptError> {
    check_args_range("smith_circle", &args, 2, 3)?;
    // First arg: centre as complex scalar or 1-element vector.
    let centre = match &args[0] {
        Value::Complex(c) => *c,
        Value::Scalar(s) => Complex::new(*s, 0.0),
        Value::Vector(v) if v.len() == 1 => v[0],
        other => {
            return Err(ScriptError::type_err(format!(
                "smith_circle: centre must be complex scalar, got {}",
                other.type_name()
            )))
        }
    };
    let radius = args[1]
        .to_scalar()
        .map_err(|e| ScriptError::type_err(format!("smith_circle: radius: {e}")))?;
    if !radius.is_finite() || radius < 0.0 {
        return Err(ScriptError::runtime(format!(
            "smith_circle: radius must be finite and non-negative, got {radius}"
        )));
    }
    let label = if args.len() == 3 {
        args[2]
            .to_str()
            .map_err(|e| ScriptError::type_err(format!("smith_circle: label: {e}")))?
    } else {
        String::new()
    };

    // On a Smith chart the circle is a locus of passive terminations, so
    // only its part inside |Γ| = 1 is drawn (exact rim crossings). Elsewhere
    // it is the full parametric circle.
    let on_smith = FIGURE.with(|fig| fig.borrow().current().smith.is_some());
    let pts: Vec<(f64, f64)> = if on_smith {
        rustlab_plot::smith::circle_in_unit_disk(
            centre.re,
            centre.im,
            radius,
            rustlab_plot::smith::ARC_RESOLUTION,
        )
    } else {
        let n = 96;
        (0..=n)
            .map(|k| {
                let t = (k as f64) / (n as f64) * std::f64::consts::TAU;
                (centre.re + radius * t.cos(), centre.im + radius * t.sin())
            })
            .collect()
    };
    let (xs, ys): (Vec<f64>, Vec<f64>) = pts.into_iter().unzip();
    with_hold(|| push_xy_line(xs, ys, &label, "", None, LineStyle::Solid));
    sync_figure_outputs();
    Ok(Value::None)
}

// ─── S-parameters Phase 4: rfplot — magnitude/phase/group-delay vs frequency ─

/// Trace transform applied to a complex `Sij(f)` vector before plotting.
#[derive(Debug, Clone, Copy)]
enum RfTransform {
    /// |Sij|, linear
    Magnitude,
    /// 20·log10(|Sij|), dB. Floored at -200 dB by `mag2db`.
    Db,
    /// arg(Sij) in degrees, wrapped to (-180, 180].
    Phase,
    /// Unwrapped arg(Sij) in degrees.
    Unwrap,
    /// Group delay -dφ/dω in seconds, via central difference on the
    /// unwrapped phase.
    GroupDelay,
}

impl RfTransform {
    fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "magnitude" | "mag" | "linear" => Some(RfTransform::Magnitude),
            "db" => Some(RfTransform::Db),
            "phase" => Some(RfTransform::Phase),
            "unwrap" => Some(RfTransform::Unwrap),
            "groupdelay" | "group_delay" | "gd" => Some(RfTransform::GroupDelay),
            _ => None,
        }
    }

    fn y_axis_label(self) -> &'static str {
        match self {
            RfTransform::Magnitude => "|Sij|",
            RfTransform::Db => "|Sij| (dB)",
            RfTransform::Phase => "arg(Sij) (deg)",
            RfTransform::Unwrap => "unwrapped arg(Sij) (deg)",
            RfTransform::GroupDelay => "group delay (s)",
        }
    }
}

/// Unwrap a phase vector (in radians) in-place via the canonical 2π-jump
/// rule: any sample whose delta from the previous sample exceeds ±π gets
/// shifted by ∓2π. Operates on the running cumulative correction so the
/// transform is monotonic.
fn unwrap_phase_rad(phi: &mut [f64]) {
    if phi.len() < 2 {
        return;
    }
    let mut correction = 0.0;
    for k in 1..phi.len() {
        let d = phi[k] + correction - phi[k - 1];
        if d > std::f64::consts::PI {
            correction -= 2.0 * std::f64::consts::PI;
        } else if d < -std::f64::consts::PI {
            correction += 2.0 * std::f64::consts::PI;
        }
        phi[k] += correction;
    }
}

/// Group delay τ_g(f) = -dφ/dω via central difference on the unwrapped
/// phase. Endpoints use forward/backward differences. `f` is in Hz; output
/// is in seconds.
fn group_delay_seconds(f: &[f64], phi_unwrapped_rad: &[f64]) -> Vec<f64> {
    let n = f.len();
    let mut out = vec![0.0_f64; n];
    if n < 2 {
        return out;
    }
    let tau = std::f64::consts::TAU;
    for k in 0..n {
        let (df, dphi) = if k == 0 {
            (f[1] - f[0], phi_unwrapped_rad[1] - phi_unwrapped_rad[0])
        } else if k == n - 1 {
            (
                f[n - 1] - f[n - 2],
                phi_unwrapped_rad[n - 1] - phi_unwrapped_rad[n - 2],
            )
        } else {
            (
                f[k + 1] - f[k - 1],
                phi_unwrapped_rad[k + 1] - phi_unwrapped_rad[k - 1],
            )
        };
        let domega = tau * df;
        out[k] = if domega.abs() > 0.0 {
            -dphi / domega
        } else {
            0.0
        };
    }
    out
}

/// Build the y-vector for one (transform, S_ij(f), f) trace.
fn transform_trace(t: RfTransform, sij: &CVector, freqs_hz: &[f64]) -> Vec<f64> {
    match t {
        RfTransform::Magnitude => sij.iter().map(|c| c.norm()).collect(),
        RfTransform::Db => sij
            .iter()
            .map(|c| {
                let m = c.norm();
                if m <= 1e-10 {
                    -200.0
                } else {
                    20.0 * m.log10()
                }
            })
            .collect(),
        RfTransform::Phase => sij.iter().map(|c| c.arg().to_degrees()).collect(),
        RfTransform::Unwrap => {
            let mut phi: Vec<f64> = sij.iter().map(|c| c.arg()).collect();
            unwrap_phase_rad(&mut phi);
            phi.into_iter().map(|p| p.to_degrees()).collect()
        }
        RfTransform::GroupDelay => {
            let mut phi: Vec<f64> = sij.iter().map(|c| c.arg()).collect();
            unwrap_phase_rad(&mut phi);
            group_delay_seconds(freqs_hz, &phi)
        }
    }
}

/// Pick an engineering frequency unit the way MATLAB's
/// `signal.internal.utilities.getFrequencyEngUnits` (and `rfplot`'s default
/// `engunits` mode since R2018b) does: thresholds at 10³ / 10⁶ / 10⁹ / 10¹²
/// against the largest frequency, returning `(scale_to_unit, unit_label)`.
///
/// Example: `max = 5e9` → `(1e-9, "GHz")` so ticks read `1 … 5` under a
/// `"Frequency (GHz)"` label instead of raw Hz with a Plotly `"B"` SI suffix.
pub(crate) fn freq_eng_units(max_hz: f64) -> (f64, &'static str) {
    let v = if max_hz.is_finite() && max_hz > 0.0 {
        max_hz
    } else {
        0.0
    };
    if v < 1e3 {
        (1.0, "Hz")
    } else if v < 1e6 {
        (1e-3, "kHz")
    } else if v < 1e9 {
        (1e-6, "MHz")
    } else if v < 1e12 {
        (1e-9, "GHz")
    } else {
        (1e-12, "THz")
    }
}

/// Push one rfplot trace into the current panel using `semilogx` so the
/// frequency axis is logarithmic — the canonical RF convention. Frequencies
/// are scaled into an engineering unit (Hz / kHz / MHz / GHz / THz) chosen
/// from the data range, matching MATLAB `rfplot` `engunits`.
fn push_rf_trace(
    freqs_hz: &[f64],
    sij: &CVector,
    transform: RfTransform,
    label: &str,
    panel_title: &str,
) -> Result<(), ScriptError> {
    let y: Vec<f64> = transform_trace(transform, sij, freqs_hz);
    let max_hz = freqs_hz
        .iter()
        .copied()
        .filter(|f| f.is_finite())
        .fold(0.0_f64, f64::max);
    let (scale, unit) = freq_eng_units(max_hz);
    let x_c: CVector = freqs_hz
        .iter()
        .map(|&f| Complex::new(f * scale, 0.0))
        .collect::<Vec<_>>()
        .into();
    let y_c: CVector = y
        .iter()
        .map(|&v| Complex::new(v, 0.0))
        .collect::<Vec<_>>()
        .into();
    // semilogx clears + plots; mark hold so additional traces in the same
    // panel stack instead of replacing.
    builtin_semilogx(vec![
        Value::Vector(x_c.into()),
        Value::Vector(y_c.into()),
        Value::Str("label".to_string()),
        Value::Str(label.to_string()),
    ])?;
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        let sp = fig.current_mut();
        if sp.title.is_empty() {
            sp.title = panel_title.to_string();
        }
        // Engineering-unit frequency axis (MATLAB rfplot engunits): data is
        // already divided by the unit so decade ticks are plain numbers.
        sp.xlabel = format!("Frequency ({unit})");
        sp.ylabel = transform.y_axis_label().to_string();
    });
    Ok(())
}

/// `rfplot(...)` — magnitude / dB / phase / unwrap / group-delay traces vs
/// frequency on a log-x axis. Calling forms:
///   rfplot(s)                          — 2x2 review panel of a 2-port: |S11| dB,
///                                         |S21| dB, |S12| dB, |S22| dB (log-x).
///                                         For non-2-port networks, falls back
///                                         to a single |S11| dB trace.
///   rfplot(s, "db", i, j)              — single trace, dB
///   rfplot(s, "magnitude", i, j)       — single trace, linear |Sij|
///   rfplot(s, "phase", i, j)           — wrapped phase (deg)
///   rfplot(s, "unwrap", i, j)          — unwrapped phase (deg)
///   rfplot(s, "groupdelay", i, j)      — group delay (s)
fn builtin_rfplot(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(
            "rfplot: requires at least one argument".to_string(),
        ));
    }
    // Default form: rfplot(s)
    if args.len() == 1 {
        let v = &args[0];
        let (_ptype, n_ports, params, freqs, _z0) = unpack_sparameters_typed("rfplot", v)?;
        let freqs_hz: Vec<f64> = freqs.iter().map(|c| c.re).collect();
        FIGURE.with(|fig| {
            let mut fig = fig.borrow_mut();
            fig.reset();
        });
        if n_ports >= 2 {
            // Standard 2x2 review layout, matching the convention every RF
            // tool uses:
            //   [ S11   S21 ]   <- input return loss | forward gain
            //   [ S12   S22 ]   <- reverse isolation | output return loss
            // Tuple is (i_port, j_port, panel_idx, title). i is the
            // *output* port, j is the *input* — so S21 = sij(s, 2, 1).
            let panels = [
                (1, 1, 1, "|S11| (dB)"),
                (2, 1, 2, "|S21| (dB)"),
                (1, 2, 3, "|S12| (dB)"),
                (2, 2, 4, "|S22| (dB)"),
            ];
            for &(i, j, panel_idx, title) in &panels {
                FIGURE.with(|fig| fig.borrow_mut().set_subplot(2, 2, panel_idx));
                let trace = sij_slice(params, i - 1, j - 1);
                push_rf_trace(
                    &freqs_hz,
                    &trace,
                    RfTransform::Db,
                    &format!("S{}{}", i, j),
                    title,
                )?;
            }
        } else {
            // N-port (or 1-port): single S11 dB trace.
            let trace = sij_slice(params, 0, 0);
            push_rf_trace(&freqs_hz, &trace, RfTransform::Db, "S11", "|S11| (dB)")?;
        }
        finish_plot(render_figure_terminal())?;
        sync_figure_outputs();
        return Ok(Value::None);
    }

    // Single-trace form: rfplot(s, kind, i, j)
    if args.len() != 4 {
        return Err(ScriptError::runtime(format!(
            "rfplot: expected 1 or 4 arguments, got {}",
            args.len()
        )));
    }
    let v = &args[0];
    let (_ptype, n_ports, params, freqs, _z0) = unpack_sparameters_typed("rfplot", v)?;
    let kind_str = args[1]
        .to_str()
        .map_err(|e| ScriptError::type_err(format!("rfplot: kind: {e}")))?;
    let transform = RfTransform::parse(&kind_str).ok_or_else(|| {
        ScriptError::runtime(format!(
            "rfplot: unknown trace kind \"{kind_str}\" (expected magnitude, db, phase, unwrap, or groupdelay)"
        ))
    })?;
    let i = args[2]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("rfplot: i index: {e}")))?;
    let j = args[3]
        .to_usize()
        .map_err(|e| ScriptError::type_err(format!("rfplot: j index: {e}")))?;
    if !(1..=n_ports).contains(&i) || !(1..=n_ports).contains(&j) {
        return Err(ScriptError::runtime(format!(
            "rfplot: port indices (i={i}, j={j}) out of range 1..={n_ports}"
        )));
    }
    let freqs_hz: Vec<f64> = freqs.iter().map(|c| c.re).collect();
    let trace = sij_slice(params, i - 1, j - 1);
    let label = format!("S{i}{j}");
    let panel_title = match transform {
        RfTransform::Magnitude => format!("|S{i}{j}|"),
        RfTransform::Db => format!("|S{i}{j}| (dB)"),
        RfTransform::Phase => format!("arg(S{i}{j}) (deg)"),
        RfTransform::Unwrap => format!("unwrapped arg(S{i}{j}) (deg)"),
        RfTransform::GroupDelay => format!("group delay S{i}{j} (s)"),
    };
    FIGURE.with(|fig| {
        let mut fig = fig.borrow_mut();
        fig.reset();
    });
    push_rf_trace(&freqs_hz, &trace, transform, &label, &panel_title)?;
    finish_plot(render_figure_terminal())?;
    sync_figure_outputs();
    Ok(Value::None)
}

/// `marker(gamma, label)` — drop a labelled scatter point on the active
/// Smith axes. Useful for matching-network design markers, intermediate
/// impedance flags, or load-pull contour vertices.
fn builtin_marker(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Err(ScriptError::runtime(
            "marker: requires a reflection coefficient".to_string(),
        ));
    }
    let gamma_c = match &args[0] {
        Value::Complex(c) => *c,
        Value::Scalar(s) => Complex::new(*s, 0.0),
        Value::Vector(v) if v.len() == 1 => v[0],
        other => {
            return Err(ScriptError::type_err(format!(
                "marker: first argument must be a complex reflection coefficient, got {}",
                other.type_name()
            )))
        }
    };
    // marker(g), marker(g, label), then MATLAB-style name-value pairs. An
    // even number of arguments after g means they are all pairs.
    let (label, opts) = if args.len() % 2 == 0 {
        let label = args[1]
            .to_str()
            .map_err(|e| ScriptError::type_err(format!("marker: label: {e}")))?;
        (label, &args[2..])
    } else {
        (String::new(), &args[1..])
    };
    let mut color = None;
    for pair in opts.chunks(2) {
        let key = pair[0]
            .to_str()
            .map_err(|e| ScriptError::type_err(format!("marker: option name: {e}")))?;
        match key.to_ascii_lowercase().as_str() {
            "color" | "colour" => color = Some(parse_color_value("marker", &pair[1])?),
            other => {
                return Err(ScriptError::runtime(format!(
                    "marker: unknown option '{other}' (supported: \"Color\")"
                )))
            }
        }
    }
    with_hold(|| push_xy_scatter(vec![gamma_c.re], vec![gamma_c.im], &label, "", color));
    sync_figure_outputs();
    Ok(Value::None)
}

#[cfg(test)]
mod real_builtin_tests {
    use super::*;

    #[test]
    fn real_softmax_matches_the_complex_kernel_within_1e_15() {
        for n in [1usize, 2, 7, 129, 1000] {
            let xs: Vec<f64> = (0..n)
                .map(|i| ((i * 37 % 101) as f64 - 50.0) * 0.37)
                .collect();
            let mut r = xs.clone();
            softmax::softmax_slice(&mut r);
            let mut c: Vec<C64> = xs.iter().map(|&x| C64::new(x, 0.0)).collect();
            softmax_slice_inplace(&mut c);
            for (a, b) in r.iter().zip(&c) {
                assert!(((a - b.re) / b.re).abs() <= 1e-15, "{a} vs {}", b.re);
                assert_eq!(b.im, 0.0);
            }
        }
    }

    #[test]
    fn arg_helpers_keep_type_err_text() {
        let samples = [
            Value::Str("nope".to_string()),
            Value::Scalar(-1.5),
            Value::Scalar(2.0),
        ];
        for v in &samples {
            let direct = v.to_usize().map_err(|e| ScriptError::type_err(e));
            let via = arg_usize(v);
            assert_eq!(fmt_err(direct), fmt_err(via));
            let direct = v.to_scalar().map_err(|e| ScriptError::type_err(e));
            let via = arg_f64(v);
            assert_eq!(fmt_err(direct), fmt_err(via));
            let direct = v.to_str().map_err(|e| ScriptError::type_err(e));
            let via = arg_str(v);
            assert_eq!(fmt_err(direct), fmt_err(via));
        }
    }

    fn fmt_err(r: Result<impl std::fmt::Debug, ScriptError>) -> String {
        match r {
            Ok(v) => format!("ok:{v:?}"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn freqresp_siso_matches_bode_and_guards_a_zero_denominator() {
        // H(s) = 1 / (s + 1). At w = 0, H = 1.
        let num = [1.0];
        let den = [1.0, 1.0];
        let w = [0.0, 1.0];
        let h = freqresp_siso(&num, &den, &w);
        assert!((h[0].re - 1.0).abs() < 1e-12);
        assert!(h[0].im.abs() < 1e-12);
        let (mag, phase) = bode_compute(&num, &den, &w);
        assert!((mag[0] - 20.0 * h[0].norm().log10()).abs() < 1e-12);
        assert!((phase[0] - h[0].arg().to_degrees()).abs() < 1e-9);
        let (re, im) = nyquist_compute(&num, &den, &w);
        assert_eq!(re[1].to_bits(), h[1].re.to_bits());
        assert_eq!(im[1].to_bits(), h[1].im.to_bits());
        // den(s) = s is zero at w = 0.
        let pole = freqresp_siso(&num, &[1.0, 0.0], &[0.0]);
        assert!(pole[0].re.is_infinite());
        assert_eq!(pole[0].im, 0.0);
    }
}
