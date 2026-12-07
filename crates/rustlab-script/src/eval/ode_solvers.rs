//! Script builtins for MATLAB-compatible ODE solvers: `odeset`, `ode45`, `ode23`.

use super::value::Value;
use super::Evaluator;
use crate::error::ScriptError;
use ndarray::{Array1, Array2};
use rustlab_core::ode::{ode23 as core_ode23, ode45 as core_ode45, EventSpec, OdeOptions};
use std::collections::HashMap;

const ODE_KIND: &str = "odeset";

impl Evaluator {
    pub(crate) fn eval_ode_builtin(
        &mut self,
        name: &str,
        args: Vec<Value>,
        nargout: usize,
    ) -> Result<Value, ScriptError> {
        match name {
            "odeset" => builtin_odeset(args),
            "ode45" => self.eval_ode(name, args, nargout, true),
            "ode23" => self.eval_ode(name, args, nargout, false),
            _ => Err(ScriptError::runtime(format!(
                "internal: unknown ode builtin {name}"
            ))),
        }
    }

    fn eval_ode(
        &mut self,
        who: &str,
        args: Vec<Value>,
        nargout: usize,
        is_ode45: bool,
    ) -> Result<Value, ScriptError> {
        // ode45(odefun, tspan, y0)
        // ode45(odefun, tspan, y0, options)
        if args.len() < 3 || args.len() > 4 {
            return Err(ScriptError::runtime(format!(
                "{who}: expected 3 or 4 arguments, got {}",
                args.len()
            )));
        }
        let fun = args[0].clone();
        let tspan = real_vec(who, &args[1])?;
        if tspan.len() < 2 {
            return Err(ScriptError::runtime(format!(
                "{who}: tspan must have at least 2 elements"
            )));
        }
        let y0 = real_vec(who, &args[2])?;
        let (opts, event_fun) = if args.len() == 4 {
            parse_ode_opts(who, &args[3], y0.len())?
        } else {
            (OdeOptions::default(), None)
        };

        let ny = y0.len();
        let result = self.run_ode(who, is_ode45, fun, &tspan, &y0, &opts, event_fun)?;
        pack_ode_result(result, nargout, ny)
    }

    fn run_ode(
        &mut self,
        who: &str,
        is_ode45: bool,
        fun: Value,
        tspan: &[f64],
        y0: &[f64],
        opts: &OdeOptions,
        event_fun: Option<Value>,
    ) -> Result<rustlab_core::ode::OdeResult, ScriptError> {
        let map_err = |e: rustlab_core::CoreError| ScriptError::runtime(e.to_string());

        // Both the RHS and the event callback need `&mut Evaluator`. The
        // core solver invokes them serially (never overlapping), so a raw
        // pointer is sound here — same pattern as other host↔solver bridges.
        let ev_ptr: *mut Evaluator = self;
        // SAFETY: `ode45`/`ode23` call `f` and `events` sequentially on one
        // thread; neither re-enters the other, so exclusive access holds.
        let mut f_cb = |t: f64, y: &[f64]| -> Result<Vec<f64>, rustlab_core::CoreError> {
            let ev = unsafe { &mut *ev_ptr };
            let y_arg = pack_state(y);
            let out = ev
                .call_callable(fun.clone(), vec![Value::Scalar(t), y_arg])
                .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?;
            real_vec_core(who, &out)
        };

        if let Some(ef) = event_fun {
            let mut ev_cb =
                |t: f64, y: &[f64]| -> Result<Vec<EventSpec>, rustlab_core::CoreError> {
                    let ev = unsafe { &mut *ev_ptr };
                    let y_arg = pack_state(y);
                    let out = ev
                        .call_callable_nargout(ef.clone(), vec![Value::Scalar(t), y_arg], 3)
                        .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?;
                    unpack_events(who, &out)
                };
            if is_ode45 {
                core_ode45(&mut f_cb, tspan, y0, opts, Some(&mut ev_cb)).map_err(map_err)
            } else {
                core_ode23(&mut f_cb, tspan, y0, opts, Some(&mut ev_cb)).map_err(map_err)
            }
        } else if is_ode45 {
            core_ode45(&mut f_cb, tspan, y0, opts, None).map_err(map_err)
        } else {
            core_ode23(&mut f_cb, tspan, y0, opts, None).map_err(map_err)
        }
    }
}

fn builtin_odeset(args: Vec<Value>) -> Result<Value, ScriptError> {
    let mut fields = HashMap::new();
    fields.insert("__kind__".into(), Value::Str(ODE_KIND.into()));
    if args.is_empty() {
        for k in [
            "RelTol",
            "AbsTol",
            "MaxStep",
            "InitialStep",
            "Refine",
            "Events",
        ] {
            fields.insert(k.into(), Value::None);
        }
        return Ok(Value::Struct(fields));
    }

    let mut i = 0;
    if is_ode_struct(&args[0]) {
        if let Value::Struct(f) = &args[0] {
            for (k, v) in f {
                if k != "__kind__" {
                    fields.insert(k.clone(), v.clone());
                }
            }
        }
        i = 1;
        if args.len() == 2 && is_ode_struct(&args[1]) {
            if let Value::Struct(f) = &args[1] {
                for (k, v) in f {
                    if k != "__kind__" && !matches!(v, Value::None) {
                        fields.insert(k.clone(), v.clone());
                    }
                }
            }
            return Ok(Value::Struct(fields));
        }
    }
    if (args.len() - i) % 2 != 0 {
        return Err(ScriptError::runtime(
            "odeset: name-value arguments must come in pairs".into(),
        ));
    }
    while i < args.len() {
        let key = args[i]
            .to_str()
            .map_err(|_| ScriptError::runtime("odeset: option name must be a string".into()))?;
        let canon = normalize_ode_key(&key);
        reject_unimplemented_ode_option(&canon)?;
        fields.insert(canon, args[i + 1].clone());
        i += 2;
    }
    Ok(Value::Struct(fields))
}

fn reject_unimplemented_ode_option(key: &str) -> Result<(), ScriptError> {
    const UNSUPPORTED: &[&str] = &[
        "Mass",
        "Jacobian",
        "JPattern",
        "Vectorized",
        "NonNegative",
        "OutputFcn",
        "OutputSel",
        "Stats",
        "NormControl",
    ];
    let lower = key.to_ascii_lowercase();
    for u in UNSUPPORTED {
        if lower == u.to_ascii_lowercase() {
            return Err(ScriptError::runtime(format!(
                "odeset: option \"{u}\" is not implemented \
                 (supported: RelTol, AbsTol, MaxStep, InitialStep, Refine, Events)"
            )));
        }
    }
    Ok(())
}

fn is_ode_struct(v: &Value) -> bool {
    match v {
        Value::Struct(f) => {
            matches!(f.get("__kind__"), Some(Value::Str(s)) if s == ODE_KIND)
                || f.contains_key("RelTol")
                || f.contains_key("AbsTol")
                || f.contains_key("Events")
                || f.contains_key("MaxStep")
        }
        _ => false,
    }
}

fn normalize_ode_key(k: &str) -> String {
    match k.to_ascii_lowercase().as_str() {
        "reltol" => "RelTol".into(),
        "abstol" => "AbsTol".into(),
        "maxstep" => "MaxStep".into(),
        "initialstep" => "InitialStep".into(),
        "refine" => "Refine".into(),
        "events" => "Events".into(),
        _ => k.to_string(),
    }
}

fn parse_ode_opts(
    who: &str,
    v: &Value,
    n: usize,
) -> Result<(OdeOptions, Option<Value>), ScriptError> {
    let Value::Struct(fields) = v else {
        return Err(ScriptError::runtime(format!(
            "{who}: options must be a struct from odeset"
        )));
    };
    let mut opts = OdeOptions::default();
    if let Some(t) = fields.get("RelTol") {
        if !matches!(t, Value::None) {
            opts.rel_tol = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
        }
    }
    if let Some(t) = fields.get("AbsTol") {
        if !matches!(t, Value::None) {
            let a = real_vec(&format!("{who} AbsTol"), t)?;
            if a.len() != 1 && a.len() != n {
                return Err(ScriptError::runtime(format!(
                    "{who}: AbsTol length must be 1 or {n}"
                )));
            }
            opts.abs_tol = a;
        }
    }
    if let Some(t) = fields.get("MaxStep") {
        if !matches!(t, Value::None) {
            opts.max_step = Some(t.to_scalar().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    if let Some(t) = fields.get("InitialStep") {
        if !matches!(t, Value::None) {
            opts.initial_step = Some(t.to_scalar().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    if let Some(t) = fields.get("Refine") {
        if !matches!(t, Value::None) {
            opts.refine = Some(t.to_usize().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    let events = match fields.get("Events") {
        Some(Value::Lambda { .. } | Value::FuncHandle(_)) => {
            Some(fields.get("Events").unwrap().clone())
        }
        Some(Value::None) | None => None,
        Some(other) => {
            return Err(ScriptError::runtime(format!(
                "{who}: Events must be a function handle or lambda, got {}",
                other.type_name()
            )))
        }
    };
    Ok((opts, events))
}

fn unpack_events(who: &str, out: &Value) -> Result<Vec<EventSpec>, rustlab_core::CoreError> {
    match out {
        Value::Tuple(items) if items.len() >= 3 => {
            let value = real_vec_core(&format!("{who} event value"), &items[0])?;
            let term = real_vec_core(&format!("{who} isterminal"), &items[1])?;
            let dir = real_vec_core(&format!("{who} direction"), &items[2])?;
            let n = value.len();
            if term.len() != n || dir.len() != n {
                return Err(rustlab_core::CoreError::InvalidParameter(format!(
                    "{who}: event value/isterminal/direction lengths must match"
                )));
            }
            Ok(value
                .into_iter()
                .zip(term)
                .zip(dir)
                .map(|((v, t), d)| EventSpec {
                    value: v,
                    isterminal: t != 0.0,
                    direction: if d > 0.0 {
                        1
                    } else if d < 0.0 {
                        -1
                    } else {
                        0
                    },
                })
                .collect())
        }
        other => {
            let value = real_vec_core(&format!("{who} event value"), other)?;
            Ok(value
                .into_iter()
                .map(|v| EventSpec {
                    value: v,
                    isterminal: false,
                    direction: 0,
                })
                .collect())
        }
    }
}

fn pack_ode_result(
    r: rustlab_core::ode::OdeResult,
    nargout: usize,
    ny: usize,
) -> Result<Value, ScriptError> {
    let nt = r.t.len();
    let t = Value::real_vector(Array1::from_vec(r.t));
    // MATLAB: y is nt × n (time down rows).
    let mut ymat = Array2::zeros((nt, ny));
    for (k, row) in r.y.iter().enumerate() {
        for j in 0..ny {
            ymat[[k, j]] = row[j];
        }
    }
    let y = Value::real_matrix(ymat);

    if nargout <= 2 {
        return Ok(Value::Tuple(vec![t, y]));
    }

    let te = Value::real_vector(Array1::from_vec(r.te));
    let ye = if r.ye.is_empty() {
        Value::real_matrix(Array2::zeros((0, ny)))
    } else {
        let m = r.ye.len();
        let mut ym = Array2::zeros((m, ny));
        for (i, row) in r.ye.iter().enumerate() {
            for j in 0..ny {
                ym[[i, j]] = row[j];
            }
        }
        Value::real_matrix(ym)
    };
    let ie = Value::real_vector(Array1::from_vec(r.ie.iter().map(|&i| i as f64).collect()));
    Ok(Value::Tuple(vec![t, y, te, ye, ie]))
}

fn pack_state(y: &[f64]) -> Value {
    if y.len() == 1 {
        Value::Scalar(y[0])
    } else {
        Value::real_matrix(Array2::from_shape_fn((y.len(), 1), |(i, _)| y[i]))
    }
}

fn real_vec(who: &str, v: &Value) -> Result<Vec<f64>, ScriptError> {
    real_vec_core(who, v).map_err(|e| ScriptError::runtime(e.to_string()))
}

fn real_vec_core(who: &str, v: &Value) -> Result<Vec<f64>, rustlab_core::CoreError> {
    match v {
        Value::Scalar(s) => {
            if !s.is_finite() {
                return Err(rustlab_core::CoreError::InvalidParameter(format!(
                    "{who}: expected finite real values"
                )));
            }
            Ok(vec![*s])
        }
        Value::Vector(a) => {
            let mut out = Vec::with_capacity(a.len());
            for z in a.iter() {
                if z.im.abs() > 1e-12 || !z.re.is_finite() {
                    return Err(rustlab_core::CoreError::InvalidParameter(format!(
                        "{who}: expected finite real values"
                    )));
                }
                out.push(z.re);
            }
            Ok(out)
        }
        Value::Matrix(m) => {
            let mut out = Vec::with_capacity(m.len());
            for z in m.iter() {
                if z.im.abs() > 1e-12 || !z.re.is_finite() {
                    return Err(rustlab_core::CoreError::InvalidParameter(format!(
                        "{who}: expected finite real values"
                    )));
                }
                out.push(z.re);
            }
            Ok(out)
        }
        other => Err(rustlab_core::CoreError::InvalidParameter(format!(
            "{who}: expected a real vector, got {}",
            other.type_name()
        ))),
    }
}
