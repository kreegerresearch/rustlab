---
title: Discounted Cash Flow with cumprod, npv, and irr
order: 90
---

# Discounted Cash Flow

Compound a revenue path with `cumprod`, discount free cash flow with Excel-style
`npv` (plus a terminal value), and recover the discount rate with `irr`.

## Compounding growth

Year-0 revenue times a path of growth factors. `cumprod` builds the cumulative
scale without an explicit loop.

```rustlab
years = 1:8;
g = [1.08, 1.07, 1.06, 1.05, 1.04, 1.04, 1.03, 1.03];
rev0 = 100;
revenue = rev0 * cumprod(g);

clf
plot(years, revenue, "b-o")
title("Revenue path")
xlabel("Year")
ylabel("Revenue ($M)")
grid on
savefig("revenue.svg")
```

`cumprod(x)(end)` matches `prod(x)`:

```rustlab
scale = cumprod(g);
if abs(scale(end) - prod(g)) > 1e-14
    error("cumprod/prod identity failed");
end
disp(sprintf("final scale = %.6f", scale(end)))
```

## Free cash flow and NPV

A constant margin turns revenue into free cash flow. `npv` follows the **Excel**
convention: `cf(1)` is an end-of-period flow at t = 1. MATLAB's `pvvar` instead
puts the first entry at t = 0.

```rustlab
margin = 0.22;
fcf = margin * revenue;
WACC = 0.09;
g_term = 0.025;
terminal = fcf(end) * (1 + g_term) / (WACC - g_term);

enterprise = npv(WACC, fcf, terminal);
disp(sprintf("Enterprise value ($M) = %.3f", enterprise))

rates = 0.06:0.005:0.14;
values = npv(rates, fcf, terminal);

clf
plot(rates * 100, values, "k-")
title("Enterprise value vs WACC")
xlabel("WACC (%)")
ylabel("Enterprise value ($M)")
grid on
savefig("npv_sensitivity.svg")
```

## Internal rate of return

`irr` uses the MATLAB Financial Toolbox convention: `cf(1)` is at t = 0. Price the
project at WACC, then the IRR of (−EV, FCF + terminal) recovers that WACC.

```rustlab
flows = fcf;
flows(end) = flows(end) + terminal;
cf_irr = [-enterprise, flows];
r = irr(cf_irr);
disp(sprintf("IRR = %.4f %%", r * 100))

t = 0:(length(cf_irr) - 1);
residual = sum(cf_irr ./ (1 + r).^t);
disp(sprintf("NPV at IRR = %.3e", residual))
if abs(residual) > 1e-6
    error("NPV at IRR is not near zero");
end
if abs(r - WACC) > 1e-8
    error("IRR did not recover WACC");
end
```

Multiple sign changes: `[r, all] = irr(cf)` returns every real root with
`r > -1`; primary `r` is MATLAB's choice (minimum strictly positive rate, else
the maximum non-positive one).

## EV sensitivity heatmap

A small WACC × terminal-growth grid. `npv(rates, fcf)` is vectorized over the
discount rates; the Gordon terminal and present-value factors fill the rest
with `meshgrid` arithmetic (no nested loops).

```rustlab
rates = [0.07, 0.08, 0.09, 0.10, 0.11, 0.12];
gterms = [0.015, 0.020, 0.025, 0.030, 0.035];
[R, G] = meshgrid(rates, gterms);

pv_fcf = npv(rates, fcf);
pv_grid = repmat(pv_fcf, length(gterms), 1);
term = fcf(end) * (1 + G) ./ (R - G);
EV = pv_grid + term ./ ((1 + R) .^ length(fcf));

clf
heatmap({"7%", "8%", "9%", "10%", "11%", "12%"}, ...
        {"1.5%", "2%", "2.5%", "3%", "3.5%"}, ...
        EV, "EV ($M) vs WACC (x) and g (y)", "viridis")
savefig("ev_heatmap.svg")
```

Runnable script versions of this notebook (and amortization / CAGR companions)
live under `examples/finance/`.
