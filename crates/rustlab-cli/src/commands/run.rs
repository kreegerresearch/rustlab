use anyhow::{Context, Result};
use clap::{Args, ValueEnum};

/// Where plot commands should render when running a script non-interactively.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum PlotMode {
    /// Default. Each plot opens the TUI pager (skipped automatically when stdout is not a TTY).
    Tui,
    /// Suppress TUI rendering entirely. `savefig()` still writes files — useful for CI and batch runs.
    None,
    /// Auto-connect to rustlab-viewer before running the script (equivalent to `viewer on`).
    /// Falls back to TUI with a warning if the viewer isn't reachable.
    Viewer,
}

/// What `--profile` records.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum ProfileMode {
    /// Function calls (user functions, lambdas, builtins) plus `[matmul]`.
    Calls,
    /// Calls plus one row per operator, `[transpose]`, `[index]` and `[index-assign]`.
    Ops,
}

#[derive(Args)]
pub struct RunArgs {
    /// Path to a .rlab script file
    pub script: std::path::PathBuf,

    /// Profile all function calls and print a report to stderr on exit:
    /// calls, inclusive and self time per row, nested calls included.
    /// `--profile=ops` also records operator and indexing rows.
    /// For selective profiling, add profile(fn1, fn2) inside the script instead.
    #[arg(
        long,
        value_enum,
        value_name = "MODE",
        num_args = 0..=1,
        require_equals = true,
        default_missing_value = "calls"
    )]
    pub profile: Option<ProfileMode>,

    /// Where plot commands render: `tui` (default), `none`, or `viewer`.
    /// When omitted, `[viewer] auto_connect` in ~/.rustlabrc selects
    /// `viewer`; otherwise `tui`.
    #[arg(long, value_enum)]
    pub plot: Option<PlotMode>,

    /// When `--plot viewer`, connect to a named rustlab-viewer session.
    /// Falls back to `[viewer] name` in ~/.rustlabrc when omitted.
    #[arg(long, value_name = "NAME")]
    pub viewer_name: Option<String>,

    /// Starting preference on for the SQLite function cache (same as
    /// `[cache] enabled = true`). An explicit `cache enable` opens the
    /// store even without this flag.
    #[arg(long, conflicts_with = "no_cache")]
    pub cache: bool,

    /// Hard-deny the SQLite function cache. `cache enable` in the
    /// script then prints the disabled notice and does not touch disk.
    #[arg(long, conflicts_with = "cache")]
    pub no_cache: bool,
}

/// Resolve the host starting preference. `--no-cache` → ForcedOff;
/// `--cache` or `[cache] enabled = true` → Allowed; otherwise soft
/// Denied. An explicit `cache enable` in the script still opens a
/// store under Denied; only ForcedOff blocks it.
pub(crate) fn persistent_cache_policy(
    cache: bool,
    no_cache: bool,
    settings: &rustlab_config::UserSettings,
) -> rustlab_script::PersistentCachePolicy {
    let cli = if no_cache {
        Some(false)
    } else if cache {
        Some(true)
    } else {
        None
    };
    rustlab_script::resolve_persistent_cache_policy(cli, settings.cache_enabled())
}

pub fn execute(args: RunArgs, settings: &rustlab_config::UserSettings) -> Result<()> {
    let script = args
        .script
        .canonicalize()
        .with_context(|| format!("failed to resolve path {:?}", args.script))?;
    // Always-on banner: rustlab explicitly identifies itself as the handler
    // for .rlab files. Goes to stderr so script stdout stays clean for
    // pipelines. The user-facing `rlab` extension is rustlab's own — until
    // a native GitHub Linguist definition exists, MATLAB highlighting is
    // used as a temporary visual proxy (see .gitattributes).
    eprintln!(
        "rustlab {} — interpreting {} (.rlab)",
        env!("CARGO_PKG_VERSION"),
        script.display()
    );
    let source =
        std::fs::read_to_string(&script).with_context(|| format!("failed to read {:?}", script))?;
    if let Some(dir) = script.parent() {
        std::env::set_current_dir(dir).with_context(|| format!("failed to chdir to {:?}", dir))?;
    }

    rustlab_script::set_host_persistent_cache_policy(persistent_cache_policy(
        args.cache,
        args.no_cache,
        settings,
    ));

    let plot_mode = args.plot.unwrap_or_else(|| {
        if settings.viewer_auto_connect() {
            PlotMode::Viewer
        } else {
            PlotMode::Tui
        }
    });
    let viewer_name = args.viewer_name.as_deref().or(rc_viewer_name(settings));
    apply_plot_mode(plot_mode, viewer_name);

    // Use run_script_source to support report directives in scripts.
    // Fall back to direct run for profiling mode (no report support needed).
    if let Some(mode) = args.profile {
        let result = match rustlab_script::run_profiled_with(&source, mode == ProfileMode::Ops) {
            Ok(()) => Ok(()),
            Err(rustlab_script::ScriptError::AudioEof) => Ok(()),
            Err(rustlab_script::ScriptError::Interrupted) => Ok(()),
            Err(rustlab_script::ScriptError::InputEof) => Ok(()),
            Err(e) => Err(anyhow::anyhow!("{}", e)),
        };
        rustlab_plot::emit_pending_terminal_skips();
        result
    } else {
        let mut ev = rustlab_script::Evaluator::new();
        let ok = super::repl::run_script_source(&source, &mut ev);
        // An in-script `profile()` reports when the script ends, as its help
        // text says (the `--profile` path above does the same).
        ev.print_profile_report();
        // Scripted runs warn once, at the end, and only if no savefig /
        // saveanim consumed the figures — `quiver(...); savefig(...)`
        // scripts no longer emit stderr noise.
        rustlab_plot::emit_pending_terminal_skips();
        if !ok {
            // The error text was already printed by run_script_source;
            // exit nonzero so CI / make can gate on script failures
            // (previously this path always exited 0).
            std::process::exit(1);
        }
        Ok(())
    }
}

/// The rc `[viewer] name` fallback — unless `RUSTLAB_VIEWER_SOCK` is set.
/// Named sessions derive their socket from the uid and name and ignore that
/// variable, so honouring the rc name there would silently bypass an SSH
/// forward (`rustlab remote` sets the variable on the remote side).
pub(crate) fn rc_viewer_name(settings: &rustlab_config::UserSettings) -> Option<&str> {
    if std::env::var_os("RUSTLAB_VIEWER_SOCK").is_some() {
        return None;
    }
    settings.viewer.name.as_deref()
}

/// Route plot output for a non-interactive run — also used by the REPL's
/// `--viewer` startup flag, so the connect / fallback / message behaviour is
/// identical whether you asked for the viewer on the command line or with
/// `viewer on` once you were inside.
pub(crate) fn apply_plot_mode(mode: PlotMode, viewer_name: Option<&str>) {
    use rustlab_plot::{set_plot_context, PlotContext};
    match mode {
        PlotMode::Tui => { /* default */ }
        PlotMode::None => set_plot_context(PlotContext::Headless),
        PlotMode::Viewer => {
            #[cfg(feature = "viewer")]
            {
                let result = match viewer_name {
                    Some(name) => rustlab_plot::connect_viewer_named(name),
                    None => rustlab_plot::connect_viewer(),
                };
                match result {
                    Ok(true) => {
                        let fig_id = rustlab_plot::viewer_live::get_viewer_fig_id().unwrap_or(1);
                        rustlab_plot::set_current_figure_output(
                            rustlab_plot::FigureOutput::Viewer(fig_id),
                        );
                        match viewer_name {
                            Some(n) => eprintln!("viewer: connected to session '{}' — plots will render in rustlab-viewer", n),
                            None    => eprintln!("viewer: connected — plots will render in rustlab-viewer"),
                        }
                    }
                    Ok(false) => {
                        // See the matching arm in rustlab-script's `viewer on`
                        // handler: naming the socket is what makes a failed
                        // SSH forward diagnosable.
                        match viewer_name {
                            Some(n) => {
                                eprintln!("viewer: could not connect to session '{}' — is rustlab-viewer --name {} running?", n, n);
                                eprintln!(
                                    "  tried: {}",
                                    rustlab_plot::socket_path_for_name(n).display()
                                );
                            }
                            None => {
                                eprintln!("viewer: could not connect — is rustlab-viewer running?");
                                eprintln!(
                                    "  tried: {} (override with RUSTLAB_VIEWER_SOCK)",
                                    rustlab_plot::default_socket_path().display()
                                );
                            }
                        }
                        eprintln!("  falling back to TUI rendering");
                    }
                    Err(e) => {
                        eprintln!("viewer: connection failed — {}", e);
                        eprintln!("  falling back to TUI rendering");
                    }
                }
            }
            #[cfg(not(feature = "viewer"))]
            {
                let _ = viewer_name;
                eprintln!("viewer: not available in this build (rebuild with --features viewer)");
                eprintln!("  falling back to TUI rendering");
            }
        }
    }
}
