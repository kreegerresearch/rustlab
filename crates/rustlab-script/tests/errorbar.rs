//! `errorbar` builtin: argument validation, figure IR, and HTML Plotly output.

use rustlab_plot::{render_figure_plotly_div, PlotKind, Theme, FIGURE};
use rustlab_script::Evaluator;

fn run(src: &str) {
    let src = format!("{src}\n");
    let tokens = rustlab_script::lexer::tokenize(&src).unwrap();
    let stmts = rustlab_script::parser::parse(tokens).unwrap();
    rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Headless);
    let mut ev = Evaluator::new();
    ev.run(&stmts)
        .unwrap_or_else(|e| panic!("run failed: {e}\nsource:\n{src}"));
}

fn run_err(src: &str) -> String {
    let src = format!("{src}\n");
    let tokens = rustlab_script::lexer::tokenize(&src).unwrap();
    let stmts = rustlab_script::parser::parse(tokens).unwrap();
    rustlab_plot::set_plot_context(rustlab_plot::PlotContext::Headless);
    let mut ev = Evaluator::new();
    match ev.run(&stmts) {
        Ok(()) => panic!("expected error for:\n{src}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn errorbar_y_e_stores_symmetric_errors_and_sample_x() {
    run("errorbar([1, 2, 3], [0.1, 0.2, 0.3]);");
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        let sp = fig.current();
        assert_eq!(sp.series.len(), 1);
        let s = &sp.series[0];
        assert_eq!(s.kind, PlotKind::ErrorBar);
        assert_eq!(s.x_data, vec![0.0, 1.0, 2.0]);
        assert_eq!(s.y_data, vec![1.0, 2.0, 3.0]);
        assert_eq!(s.y_err_neg.as_deref(), Some(&[0.1, 0.2, 0.3][..]));
        assert_eq!(s.y_err_pos.as_deref(), Some(&[0.1, 0.2, 0.3][..]));
    });
}

#[test]
fn errorbar_x_y_e_and_asymmetric_neg_pos() {
    run("errorbar([10, 20], [1, 2], [0.5, 0.5]);");
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        let s = &fig.current().series[0];
        assert_eq!(s.x_data, vec![10.0, 20.0]);
        assert_eq!(s.y_err_neg.as_deref(), Some(&[0.5, 0.5][..]));
        assert_eq!(s.y_err_pos.as_deref(), Some(&[0.5, 0.5][..]));
    });
    run("errorbar([1, 2], [3, 4], [0.1, 0.2], [0.3, 0.4]);");
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        let s = &fig.current().series[0];
        assert_eq!(s.y_err_neg.as_deref(), Some(&[0.1, 0.2][..]));
        assert_eq!(s.y_err_pos.as_deref(), Some(&[0.3, 0.4][..]));
    });
}

#[test]
fn errorbar_shape_mismatch_errors() {
    let msg = run_err("errorbar([1, 2], [0.1]);");
    assert!(
        msg.contains("must match") || msg.contains("length"),
        "{msg}"
    );
    let msg = run_err("errorbar([1, 2], [3, 4], [0.1]);");
    assert!(msg.contains("must match"), "{msg}");
    let msg = run_err("errorbar([1], [2], [0.1], [0.2, 0.3]);");
    assert!(msg.contains("must match"), "{msg}");
}

#[test]
fn errorbar_requires_data_args() {
    let msg = run_err("errorbar();");
    assert!(msg.contains("errorbar"), "{msg}");
    let msg = run_err(r#"errorbar("r");"#);
    assert!(
        msg.contains("need at least") || msg.contains("errorbar"),
        "{msg}"
    );
}

#[test]
fn errorbar_hold_subplot_legend_and_labels() {
    run(
        r#"
        figure();
        subplot(2, 1, 1);
        errorbar([1, 2, 3], [0.1, 0.1, 0.1], "label", "A");
        hold on;
        errorbar([1, 2, 3], [2, 3, 4], [0.2, 0.2, 0.2], "label", "B");
        title("Top");
        xlabel("x");
        ylabel("y");
        legend("A", "B");
        "#,
    );
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        assert_eq!(fig.subplot_rows, 2);
        assert_eq!(fig.subplot_cols, 1);
        let sp = &fig.subplots[0];
        assert_eq!(sp.series.len(), 2);
        assert_eq!(sp.title, "Top");
        assert_eq!(sp.xlabel, "x");
        assert_eq!(sp.ylabel, "y");
        assert_eq!(sp.series[0].label, "A");
        assert_eq!(sp.series[1].label, "B");
    });
}

#[test]
fn errorbar_html_carries_error_arrays() {
    run(r#"errorbar([1, 2, 3], [10, 20, 30], [1, 1, 1], [2, 2, 2], "label", "eb");"#);
    let div = FIGURE.with(|fig| {
        render_figure_plotly_div(&fig.borrow(), "eb", Theme::default().colors())
    });
    assert!(div.contains("error_y"), "missing error_y:\n{div}");
    assert!(div.contains("arrayminus"), "missing arrayminus:\n{div}");
    assert!(div.contains("[1,1,1]") || div.contains("[1, 1, 1]"), "{div}");
    assert!(div.contains("[2,2,2]") || div.contains("[2, 2, 2]"), "{div}");
    assert!(div.contains("lines+markers"), "{div}");
}

#[test]
fn errorbar_style_color_like_plot() {
    run(r#"errorbar([1, 2], [0.1, 0.1], "r");"#);
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        let s = &fig.current().series[0];
        assert_eq!(s.color, rustlab_plot::SeriesColor::Red);
        assert_eq!(s.kind, PlotKind::ErrorBar);
    });
    run(r#"errorbar([1, 2], [3, 4], [0.1, 0.1], "b--", "label", "eb");"#);
    FIGURE.with(|fig| {
        let fig = fig.borrow();
        let s = &fig.current().series[0];
        assert_eq!(s.color, rustlab_plot::SeriesColor::Blue);
        assert_eq!(s.style, rustlab_plot::LineStyle::Dashed);
        assert_eq!(s.label, "eb");
    });
}
