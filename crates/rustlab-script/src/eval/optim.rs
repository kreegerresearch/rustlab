//! Script builtins for MATLAB-compatible optimization:
//! `optimset` / `optimget`, `fminsearch`, `lsqnonlin`, `lsqcurvefit`.

use super::value::Value;
use super::Evaluator;
use crate::error::ScriptError;
use ndarray::Array2;
use rustlab_core::optim::{
    fminsearch as core_fminsearch, lsqnonlin as core_lsq, FminsearchOptions, LsqAlgorithm,
    LsqOptions,
};
use std::collections::HashMap;

const OPTIM_KIND: &str = "optimset";

impl Evaluator {
    pub(crate) fn eval_optim_builtin(
        &mut self,
        name: &str,
        args: Vec<Value>,
        nargout: usize,
    ) -> Result<Value, ScriptError> {
        match name {
            "optimset" => builtin_optimset(args),
            "optimget" => builtin_optimget(args),
            "fminsearch" => self.eval_fminsearch(args, nargout),
            "lsqnonlin" => self.eval_lsqnonlin(args, nargout),
            "lsqcurvefit" => self.eval_lsqcurvefit(args, nargout),
            _ => Err(ScriptError::runtime(format!(
                "internal: unknown optim builtin {name}"
            ))),
        }
    }

    fn eval_fminsearch(&mut self, args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
        if args.len() < 2 || args.len() > 3 {
            return Err(ScriptError::runtime(format!(
                "fminsearch: expected 2 or 3 arguments, got {}",
                args.len()
            )));
        }
        let fun = args[0].clone();
        let x0 = real_vec("fminsearch", &args[1])?;
        let opts = if args.len() == 3 {
            parse_fmin_opts(&args[2], x0.len())?
        } else {
            FminsearchOptions {
                max_iter: Some(200 * x0.len()),
                max_fun_evals: Some(200 * x0.len()),
                ..Default::default()
            }
        };

        let result = {
            let ev = self;
            core_fminsearch(
                |x| {
                    let y = ev
                        .call_callable(fun.clone(), vec![pack_x(x)])
                        .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?;
                    real_scalar("fminsearch", &y)
                        .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))
                },
                &x0,
                &opts,
            )
            .map_err(|e| ScriptError::runtime(e.to_string()))?
        };

        maybe_display(
            "fminsearch",
            &opts_display(&args),
            result.exitflag,
            result.message,
        );

        pack_fmin_result(result, nargout, x0.len() == 1)
    }

    fn eval_lsqnonlin(&mut self, args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
        // lsqnonlin(fun, x0)
        // lsqnonlin(fun, x0, lb, ub)
        // lsqnonlin(fun, x0, lb, ub, options)
        if !(2..=5).contains(&args.len()) {
            return Err(ScriptError::runtime(format!(
                "lsqnonlin: expected 2 to 5 arguments, got {}",
                args.len()
            )));
        }
        let fun = args[0].clone();
        let x0 = real_vec("lsqnonlin", &args[1])?;
        let (lb, ub, opt_val) = parse_bounds_opts("lsqnonlin", &args[2..], x0.len())?;
        let (lsq_opts, jac_on) = parse_lsq_opts(&opt_val, x0.len())?;

        let result = {
            let ev = self;
            core_lsq(
                |x| {
                    if jac_on {
                        let out = ev
                            .call_callable_nargout(fun.clone(), vec![pack_x(x)], 2)
                            .map_err(|e| {
                                rustlab_core::CoreError::InvalidParameter(e.to_string())
                            })?;
                        let (r, j) = unpack_resid_jac("lsqnonlin", &out, x.len())?;
                        Ok((r, Some(j)))
                    } else {
                        let out = ev
                            .call_callable(fun.clone(), vec![pack_x(x)])
                            .map_err(|e| {
                                rustlab_core::CoreError::InvalidParameter(e.to_string())
                            })?;
                        let r = real_vec("lsqnonlin residual", &out).map_err(|e| {
                            rustlab_core::CoreError::InvalidParameter(e.to_string())
                        })?;
                        Ok((r, None))
                    }
                },
                &x0,
                lb.as_deref(),
                ub.as_deref(),
                &lsq_opts,
            )
            .map_err(|e| ScriptError::runtime(e.to_string()))?
        };

        maybe_display(
            "lsqnonlin",
            &opts_display_val(&opt_val),
            result.exitflag,
            result.message,
        );
        pack_lsq_result(result, nargout, x0.len() == 1)
    }

    fn eval_lsqcurvefit(&mut self, args: Vec<Value>, nargout: usize) -> Result<Value, ScriptError> {
        // lsqcurvefit(fun, x0, xdata, ydata)
        // lsqcurvefit(fun, x0, xdata, ydata, lb, ub)
        // lsqcurvefit(fun, x0, xdata, ydata, lb, ub, options)
        if !(4..=7).contains(&args.len()) {
            return Err(ScriptError::runtime(format!(
                "lsqcurvefit: expected 4 to 7 arguments, got {}",
                args.len()
            )));
        }
        let fun = args[0].clone();
        let x0 = real_vec("lsqcurvefit", &args[1])?;
        let xdata = real_vec("lsqcurvefit xdata", &args[2])?;
        let ydata = real_vec("lsqcurvefit ydata", &args[3])?;
        if xdata.len() != ydata.len() {
            return Err(ScriptError::runtime(format!(
                "lsqcurvefit: xdata length {} must match ydata length {}",
                xdata.len(),
                ydata.len()
            )));
        }
        let (lb, ub, opt_val) = parse_bounds_opts("lsqcurvefit", &args[4..], x0.len())?;
        let (lsq_opts, jac_on) = parse_lsq_opts(&opt_val, x0.len())?;
        let xdata_v = Value::real_vector(ndarray::Array1::from_vec(xdata.clone()));

        let result = {
            let ev = self;
            core_lsq(
                |p| {
                    let model = if jac_on {
                        ev.call_callable_nargout(fun.clone(), vec![pack_x(p), xdata_v.clone()], 2)
                            .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?
                    } else {
                        ev.call_callable(fun.clone(), vec![pack_x(p), xdata_v.clone()])
                            .map_err(|e| rustlab_core::CoreError::InvalidParameter(e.to_string()))?
                    };
                    if jac_on {
                        let (fvals, j) = unpack_resid_jac("lsqcurvefit", &model, p.len())?;
                        if fvals.len() != ydata.len() {
                            return Err(rustlab_core::CoreError::InvalidParameter(format!(
                                "lsqcurvefit: model length {} must match ydata length {}",
                                fvals.len(),
                                ydata.len()
                            )));
                        }
                        let resid: Vec<f64> =
                            fvals.iter().zip(&ydata).map(|(f, y)| f - y).collect();
                        Ok((resid, Some(j)))
                    } else {
                        let fvals = real_vec("lsqcurvefit model", &model).map_err(|e| {
                            rustlab_core::CoreError::InvalidParameter(e.to_string())
                        })?;
                        if fvals.len() != ydata.len() {
                            return Err(rustlab_core::CoreError::InvalidParameter(format!(
                                "lsqcurvefit: model length {} must match ydata length {}",
                                fvals.len(),
                                ydata.len()
                            )));
                        }
                        let resid: Vec<f64> =
                            fvals.iter().zip(&ydata).map(|(f, y)| f - y).collect();
                        Ok((resid, None))
                    }
                },
                &x0,
                lb.as_deref(),
                ub.as_deref(),
                &lsq_opts,
            )
            .map_err(|e| ScriptError::runtime(e.to_string()))?
        };

        maybe_display(
            "lsqcurvefit",
            &opts_display_val(&opt_val),
            result.exitflag,
            result.message,
        );
        pack_lsq_result(result, nargout, x0.len() == 1)
    }
}

fn builtin_optimset(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.is_empty() {
        return Ok(empty_optimset());
    }
    // optimset(oldopts, newopts) or optimset(oldopts, name, value, ...)
    // or optimset(name, value, ...)
    let mut fields = HashMap::new();
    fields.insert("__kind__".into(), Value::Str(OPTIM_KIND.into()));

    let mut i = 0;
    if is_optim_struct(&args[0]) {
        if let Value::Struct(f) = &args[0] {
            for (k, v) in f {
                if k != "__kind__" {
                    fields.insert(k.clone(), v.clone());
                }
            }
        }
        i = 1;
        if args.len() == 2 && is_optim_struct(&args[1]) {
            if let Value::Struct(f) = &args[1] {
                for (k, v) in f {
                    if k != "__kind__" && !matches!(v, Value::None) && !is_empty_matrix(v) {
                        fields.insert(k.clone(), v.clone());
                    }
                }
            }
            return Ok(Value::Struct(fields));
        }
    }

    if (args.len() - i) % 2 != 0 {
        return Err(ScriptError::runtime(
            "optimset: name-value arguments must come in pairs".into(),
        ));
    }
    while i < args.len() {
        let key = args[i]
            .to_str()
            .map_err(|_| ScriptError::runtime("optimset: option name must be a string".into()))?;
        let canon = normalize_opt_key(&key);
        reject_unimplemented_optim_option(&canon)?;
        fields.insert(canon, args[i + 1].clone());
        i += 2;
    }
    Ok(Value::Struct(fields))
}

fn reject_unimplemented_optim_option(key: &str) -> Result<(), ScriptError> {
    let lower = key.to_ascii_lowercase();
    if lower == "outputfcn" || lower == "plotfcns" {
        return Err(ScriptError::runtime(format!(
            "optimset: option \"{key}\" is not implemented"
        )));
    }
    Ok(())
}

fn builtin_optimget(args: Vec<Value>) -> Result<Value, ScriptError> {
    if args.len() < 2 || args.len() > 3 {
        return Err(ScriptError::runtime(format!(
            "optimget: expected 2 or 3 arguments, got {}",
            args.len()
        )));
    }
    let key = args[1]
        .to_str()
        .map_err(|_| ScriptError::runtime("optimget: option name must be a string".into()))?;
    let key = normalize_opt_key(&key);
    let Value::Struct(fields) = &args[0] else {
        return Err(ScriptError::runtime(
            "optimget: first argument must be an options struct from optimset".into(),
        ));
    };
    if let Some(v) = fields.get(&key) {
        if !matches!(v, Value::None) && !is_empty_matrix(v) {
            return Ok(v.clone());
        }
    }
    if args.len() == 3 {
        return Ok(args[2].clone());
    }
    Ok(Value::None)
}

fn empty_optimset() -> Value {
    let mut fields = HashMap::new();
    fields.insert("__kind__".into(), Value::Str(OPTIM_KIND.into()));
    for k in [
        "TolX",
        "TolFun",
        "MaxIter",
        "MaxFunEvals",
        "Display",
        "Jacobian",
        "Algorithm",
        "FunctionTolerance",
        "StepTolerance",
        "OptimalityTolerance",
    ] {
        fields.insert(k.into(), Value::None);
    }
    Value::Struct(fields)
}

fn is_optim_struct(v: &Value) -> bool {
    match v {
        Value::Struct(f) => {
            matches!(f.get("__kind__"), Some(Value::Str(s)) if s == OPTIM_KIND)
                || f.contains_key("TolX")
                || f.contains_key("TolFun")
                || f.contains_key("MaxIter")
                || f.contains_key("Display")
                || f.contains_key("Jacobian")
        }
        _ => false,
    }
}

fn normalize_opt_key(k: &str) -> String {
    // Case-insensitive match to canonical MATLAB / optimoptions spelling.
    // StepTolerance → TolX, FunctionTolerance → TolFun (optimset legacy names).
    let lower = k.to_ascii_lowercase();
    match lower.as_str() {
        "tolx" | "steptolerance" => "TolX".into(),
        "tolfun" | "functiontolerance" => "TolFun".into(),
        "optimalitytolerance" => "OptimalityTolerance".into(),
        "maxiter" | "maxiterations" => "MaxIter".into(),
        "maxfunevals" | "maxfunctionevaluations" => "MaxFunEvals".into(),
        "display" => "Display".into(),
        "jacobian" => "Jacobian".into(),
        "algorithm" => "Algorithm".into(),
        _ => k.to_string(),
    }
}

fn parse_fmin_opts(v: &Value, n: usize) -> Result<FminsearchOptions, ScriptError> {
    let mut opts = FminsearchOptions {
        max_iter: Some(200 * n),
        max_fun_evals: Some(200 * n),
        ..Default::default()
    };
    let Some(fields) = as_struct(v) else {
        return Err(ScriptError::runtime(
            "fminsearch: options must be a struct from optimset".into(),
        ));
    };
    if let Some(t) = fields.get("TolX") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.tol_x = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
        }
    }
    if let Some(t) = fields.get("TolFun") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.tol_fun = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
        }
    }
    if let Some(t) = fields.get("MaxIter") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.max_iter = Some(t.to_usize().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    if let Some(t) = fields.get("MaxFunEvals") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.max_fun_evals = Some(t.to_usize().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    Ok(opts)
}

fn parse_lsq_opts(opt: &Option<Value>, n: usize) -> Result<(LsqOptions, bool), ScriptError> {
    // Defaults match MATLAB lsqnonlin for trust-region-reflective:
    // TolX/TolFun/OptimalityTolerance = 1e-6, MaxIter = 400, MaxFunEvals = 100*n.
    // LM uses MaxFunEvals = 200*n when that algorithm is selected and MaxFunEvals
    // was left unset.
    let mut opts = LsqOptions {
        algorithm: LsqAlgorithm::TrustRegionReflective,
        max_iter: Some(400),
        max_fun_evals: None, // filled after Algorithm is known
        ..Default::default()
    };
    let mut jac = false;
    let mut max_fun_explicit = false;
    let Some(v) = opt else {
        opts.max_fun_evals = Some(100 * n);
        return Ok((opts, false));
    };
    let Some(fields) = as_struct(v) else {
        return Err(ScriptError::runtime(
            "lsqnonlin/lsqcurvefit: options must be a struct from optimset".into(),
        ));
    };
    if let Some(t) = fields.get("TolX") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.tol_x = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
        }
    }
    if let Some(t) = fields.get("TolFun") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.tol_fun = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
            opts.tol_g = opts.tol_fun;
        }
    }
    if let Some(t) = fields.get("OptimalityTolerance") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.tol_g = t.to_scalar().map_err(|e| ScriptError::runtime(e))?;
        }
    }
    if let Some(t) = fields.get("MaxIter") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.max_iter = Some(t.to_usize().map_err(|e| ScriptError::runtime(e))?);
        }
    }
    if let Some(t) = fields.get("MaxFunEvals") {
        if !matches!(t, Value::None) && !is_empty_matrix(t) {
            opts.max_fun_evals = Some(t.to_usize().map_err(|e| ScriptError::runtime(e))?);
            max_fun_explicit = true;
        }
    }
    if let Some(t) = fields.get("Jacobian") {
        if let Ok(s) = t.to_str() {
            jac = s.eq_ignore_ascii_case("on");
        }
    }
    if let Some(t) = fields.get("Algorithm") {
        if let Ok(s) = t.to_str() {
            let s = s.to_ascii_lowercase();
            if s.is_empty() || s == "trust-region-reflective" || s == "trust-region" || s == "trr" {
                opts.algorithm = LsqAlgorithm::TrustRegionReflective;
            } else if s == "levenberg-marquardt" || s == "lm" {
                opts.algorithm = LsqAlgorithm::LevenbergMarquardt;
            } else if s == "interior-point" {
                return Err(ScriptError::runtime(
                    "lsqnonlin: Algorithm \"interior-point\" is not implemented \
                     (no linear/nonlinear constraints yet); use \
                     \"trust-region-reflective\" or \"levenberg-marquardt\""
                        .into(),
                ));
            } else {
                return Err(ScriptError::runtime(format!(
                    "lsqnonlin: unsupported Algorithm \"{s}\" \
                     (supported: \"trust-region-reflective\", \"levenberg-marquardt\")"
                )));
            }
        }
    }
    if !max_fun_explicit {
        opts.max_fun_evals = Some(match opts.algorithm {
            LsqAlgorithm::TrustRegionReflective => 100 * n,
            LsqAlgorithm::LevenbergMarquardt => 200 * n,
        });
    }
    opts.user_jacobian = jac;
    Ok((opts, jac))
}

fn parse_bounds_opts(
    who: &str,
    rest: &[Value],
    n: usize,
) -> Result<(Option<Vec<f64>>, Option<Vec<f64>>, Option<Value>), ScriptError> {
    if rest.is_empty() {
        return Ok((None, None, None));
    }
    if rest.len() == 1 {
        // Could be options alone after x0 (lsqnonlin(fun,x0,options)) —
        // MATLAB requires lb,ub before options. Treat a struct as options.
        if is_optim_struct(&rest[0]) {
            return Ok((None, None, Some(rest[0].clone())));
        }
        return Err(ScriptError::runtime(format!(
            "{who}: expected lb, ub [, options] after x0"
        )));
    }
    let lb = if is_empty_matrix(&rest[0]) {
        None
    } else {
        Some(real_vec(&format!("{who} lb"), &rest[0])?)
    };
    let ub = if is_empty_matrix(&rest[1]) {
        None
    } else {
        Some(real_vec(&format!("{who} ub"), &rest[1])?)
    };
    if let Some(ref b) = lb {
        if b.len() != n {
            return Err(ScriptError::runtime(format!(
                "{who}: lb length {} must match x0 length {n}",
                b.len()
            )));
        }
    }
    if let Some(ref b) = ub {
        if b.len() != n {
            return Err(ScriptError::runtime(format!(
                "{who}: ub length {} must match x0 length {n}",
                b.len()
            )));
        }
    }
    let opt = if rest.len() >= 3 {
        Some(rest[2].clone())
    } else {
        None
    };
    Ok((lb, ub, opt))
}

fn pack_fmin_result(
    r: rustlab_core::optim::FminsearchResult,
    nargout: usize,
    scalar_x: bool,
) -> Result<Value, ScriptError> {
    let x = if scalar_x {
        Value::Scalar(r.x[0])
    } else {
        Value::real_vector(ndarray::Array1::from_vec(r.x))
    };
    if nargout <= 1 {
        return Ok(x);
    }
    let fval = Value::Scalar(r.fval);
    if nargout == 2 {
        return Ok(Value::Tuple(vec![x, fval]));
    }
    let exitflag = Value::Scalar(r.exitflag as f64);
    if nargout == 3 {
        return Ok(Value::Tuple(vec![x, fval, exitflag]));
    }
    let mut out = HashMap::new();
    out.insert("iterations".into(), Value::Scalar(r.iterations as f64));
    out.insert("funcCount".into(), Value::Scalar(r.func_count as f64));
    out.insert(
        "algorithm".into(),
        Value::Str("Nelder-Mead simplex direct search".into()),
    );
    out.insert("message".into(), Value::Str(r.message.into()));
    Ok(Value::Tuple(vec![x, fval, exitflag, Value::Struct(out)]))
}

fn pack_lsq_result(
    r: rustlab_core::optim::LsqResult,
    nargout: usize,
    scalar_x: bool,
) -> Result<Value, ScriptError> {
    let x = if r.exitflag == -2 {
        // MATLAB returns x0 and empty residual — we already have x = x0.
        if scalar_x && r.x.len() == 1 {
            Value::Scalar(r.x[0])
        } else {
            Value::real_vector(ndarray::Array1::from_vec(r.x.clone()))
        }
    } else if scalar_x {
        Value::Scalar(r.x[0])
    } else {
        Value::real_vector(ndarray::Array1::from_vec(r.x.clone()))
    };
    if nargout <= 1 {
        return Ok(x);
    }
    let resnorm = if r.residual.is_empty() && r.exitflag == -2 {
        Value::real_vector(ndarray::Array1::from_vec(vec![]))
    } else {
        Value::Scalar(r.resnorm)
    };
    if nargout == 2 {
        return Ok(Value::Tuple(vec![x, resnorm]));
    }
    let residual = if r.residual.is_empty() {
        Value::real_vector(ndarray::Array1::from_vec(vec![]))
    } else {
        Value::real_vector(ndarray::Array1::from_vec(r.residual.clone()))
    };
    if nargout == 3 {
        return Ok(Value::Tuple(vec![x, resnorm, residual]));
    }
    let exitflag = Value::Scalar(r.exitflag as f64);
    if nargout == 4 {
        return Ok(Value::Tuple(vec![x, resnorm, residual, exitflag]));
    }
    // output struct
    let mut out = HashMap::new();
    out.insert("iterations".into(), Value::Scalar(r.iterations as f64));
    out.insert("funcCount".into(), Value::Scalar(r.func_count as f64));
    out.insert("algorithm".into(), Value::Str(r.algorithm.into()));
    out.insert("message".into(), Value::Str(r.message.into()));
    let output = Value::Struct(out);
    if nargout == 5 {
        return Ok(Value::Tuple(vec![x, resnorm, residual, exitflag, output]));
    }
    // lambda.lower / lambda.upper
    let mut lam = HashMap::new();
    lam.insert(
        "lower".into(),
        Value::real_vector(ndarray::Array1::from_vec(r.lambda_lower.clone())),
    );
    lam.insert(
        "upper".into(),
        Value::real_vector(ndarray::Array1::from_vec(r.lambda_upper.clone())),
    );
    let lambda = Value::Struct(lam);
    if nargout == 6 {
        return Ok(Value::Tuple(vec![
            x, resnorm, residual, exitflag, output, lambda,
        ]));
    }
    // jacobian: m×n matrix
    let m = r.jacobian.len();
    let n = if m == 0 { 0 } else { r.jacobian[0].len() };
    let jac = if m == 0 || n == 0 {
        Value::real_matrix(Array2::zeros((0, 0)))
    } else {
        Value::real_matrix(Array2::from_shape_fn((m, n), |(i, j)| r.jacobian[i][j]))
    };
    Ok(Value::Tuple(vec![
        x, resnorm, residual, exitflag, output, lambda, jac,
    ]))
}

fn unpack_resid_jac(
    who: &str,
    out: &Value,
    n: usize,
) -> Result<(Vec<f64>, Vec<Vec<f64>>), rustlab_core::CoreError> {
    match out {
        Value::Tuple(items) if items.len() >= 2 => {
            let r = real_vec_core(who, &items[0])?;
            let j = jac_matrix(who, &items[1], r.len(), n)?;
            Ok((r, j))
        }
        _ => Err(rustlab_core::CoreError::InvalidParameter(format!(
            "{who}: with Jacobian on, the function must return [F, J]"
        ))),
    }
}

fn jac_matrix(
    who: &str,
    v: &Value,
    m: usize,
    n: usize,
) -> Result<Vec<Vec<f64>>, rustlab_core::CoreError> {
    match v {
        Value::Matrix(mat) => {
            if mat.nrows() != m || mat.ncols() != n {
                return Err(rustlab_core::CoreError::InvalidParameter(format!(
                    "{who}: Jacobian must be {m}×{n}, got {}×{}",
                    mat.nrows(),
                    mat.ncols()
                )));
            }
            let mut j = vec![vec![0.0; n]; m];
            for i in 0..m {
                for k in 0..n {
                    let z = mat[[i, k]];
                    if z.im.abs() > 1e-12 {
                        return Err(rustlab_core::CoreError::InvalidParameter(format!(
                            "{who}: Jacobian must be real"
                        )));
                    }
                    j[i][k] = z.re;
                }
            }
            Ok(j)
        }
        _ => Err(rustlab_core::CoreError::InvalidParameter(format!(
            "{who}: Jacobian must be a matrix"
        ))),
    }
}

fn pack_x(x: &[f64]) -> Value {
    if x.len() == 1 {
        Value::Scalar(x[0])
    } else {
        // Column vector, MATLAB convention for optimizers.
        let m = Array2::from_shape_fn((x.len(), 1), |(i, _)| x[i]);
        Value::real_matrix(m)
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

fn real_scalar(who: &str, v: &Value) -> Result<f64, ScriptError> {
    match v {
        Value::Scalar(s) if s.is_finite() => Ok(*s),
        Value::Complex(c) if c.im.abs() < 1e-12 && c.re.is_finite() => Ok(c.re),
        Value::Vector(a) if a.len() == 1 && a[0].im.abs() < 1e-12 && a[0].re.is_finite() => {
            Ok(a[0].re)
        }
        Value::Matrix(m) if m.len() == 1 => {
            let z = m.iter().next().unwrap();
            if z.im.abs() < 1e-12 && z.re.is_finite() {
                Ok(z.re)
            } else {
                Err(ScriptError::runtime(format!(
                    "{who}: objective must return a finite real scalar"
                )))
            }
        }
        _ => Err(ScriptError::runtime(format!(
            "{who}: objective must return a finite real scalar"
        ))),
    }
}

fn as_struct(v: &Value) -> Option<&HashMap<String, Value>> {
    match v {
        Value::Struct(f) => Some(f),
        _ => None,
    }
}

fn is_empty_matrix(v: &Value) -> bool {
    match v {
        Value::Matrix(m) => m.len() == 0,
        Value::Vector(a) => a.len() == 0,
        Value::None => true,
        _ => false,
    }
}

fn opts_display(args: &[Value]) -> String {
    if args.len() >= 3 {
        opts_display_val(&Some(args[2].clone()))
    } else {
        "notify".into()
    }
}

fn opts_display_val(opt: &Option<Value>) -> String {
    let Some(v) = opt else {
        return "notify".into();
    };
    let Some(fields) = as_struct(v) else {
        return "notify".into();
    };
    match fields.get("Display") {
        Some(Value::Str(s)) => s.to_ascii_lowercase(),
        _ => "notify".into(),
    }
}

fn maybe_display(who: &str, display: &str, exitflag: i32, message: &str) {
    let d = display.to_ascii_lowercase();
    let show = match d.as_str() {
        "off" | "none" => false,
        "iter" | "final" => true,
        "notify" | _ => exitflag <= 0,
    };
    if show {
        eprintln!("{who}: {message} (exitflag = {exitflag})");
    }
}
