---
title: Error bars
---

# Error bars

`errorbar` draws a centre line with vertical whiskers and caps. Forms match
MATLAB: symmetric `errorbar(x, y, e)` or asymmetric `errorbar(x, y, neg, pos)`.

```rustlab
x = 1:6;
y = [1.0, 2.2, 1.7, 3.1, 2.4, 2.8];
e = [0.25, 0.20, 0.30, 0.15, 0.22, 0.18];

errorbar(x, y, e, "b", "label", "mean ± σ");
title("Repeated measurements");
xlabel("trial");
ylabel("value");
legend("mean ± σ");
savefig("errorbar_demo.svg");
```

Asymmetric bars use separate lower and upper lengths:

```rustlab
figure();
neg = [0.1, 0.4, 0.2, 0.3, 0.15, 0.25];
pos = [0.3, 0.2, 0.5, 0.1, 0.35, 0.2];
errorbar(x, y, neg, pos, "r", "label", "asymmetric");
title("Asymmetric uncertainty");
xlabel("trial");
ylabel("value");
savefig("errorbar_asym.svg");
```
