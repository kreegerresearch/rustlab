---
title: Mermaid Gantt Charts
---

# Mermaid Gantt Charts

Gantt diagrams render as static SVG through the same pure-Rust Mermaid
path as flowcharts (no CDN). Long task labels wrap past ~40 characters
onto a second line (row height grows so nothing overlaps), bars use the
theme accent (readable on mocha and latte), and a normal desktop column
shows a typical chart in full. A narrow viewport scrolls a deliberately
wide chart horizontally instead of shrinking the fonts.

> [!NOTE]
> Directives such as `dateFormat`, `axisFormat`, and `excludes weekends`
> are accepted by the Mermaid grammar but are **not applied** by the
> current renderer — tick labels always use `YYYY-MM-DD`, and weekend
> exclusion is ignored. Prefer absolute dates and `after <id>` for
> dependencies.

## Project with sections, milestones, and dependencies

<!-- caption: Design → implementation → testing -->
```mermaid
gantt
    title Project Schedule
    dateFormat YYYY-MM-DD
    section Design
    Spec draft              :done,    des1, 2024-01-01, 2024-01-10
    Review with stakeholders :active, des2, after des1, 5d
    Final design approved    :milestone, m1, after des2, 0d
    section Implementation
    Core engine work         :crit,  imp1, after m1, 14d
    Very long task name that describes the entire subsystem integration :imp2, after imp1, 7d
    Short bar                :imp3, 2024-02-01, 1d
    section Testing
    Unit tests               :test1, after imp2, 5d
    Integration suite        :test2, after test1, 10d
    Ship                     :milestone, m2, after test2, 0d
```

## Compact display mode

Frontmatter `displayMode: compact` packs non-overlapping tasks onto shared
rows:

```mermaid
---
displayMode: compact
---
gantt
    title Compact sprint
    dateFormat YYYY-MM-DD
    section Sprint
    Kickoff       :a1, 2024-03-01, 2d
    Parallel A    :a2, 2024-03-03, 5d
    Parallel B    :a3, 2024-03-04, 4d
    Wrap-up       :a4, after a2, 2d
    Release       :milestone, m1, after a4, 0d
```

## Many tasks (wide chart)

Thirty-two short tasks across two sections — on a narrow viewport the
figure scrolls horizontally in HTML when the content column is narrower
than the SVG.

```mermaid
gantt
    title Wide chart with many tasks
    dateFormat YYYY-MM-DD
    section Batch A
    Task number 01 with a moderately long label :t1, 2024-01-01, 3d
    Task number 02 with a moderately long label :t2, 2024-01-02, 3d
    Task number 03 with a moderately long label :t3, 2024-01-03, 3d
    Task number 04 with a moderately long label :t4, 2024-01-04, 3d
    Task number 05 with a moderately long label :t5, 2024-01-05, 3d
    Task number 06 with a moderately long label :t6, 2024-01-06, 3d
    Task number 07 with a moderately long label :t7, 2024-01-07, 3d
    Task number 08 with a moderately long label :t8, 2024-01-08, 3d
    Task number 09 with a moderately long label :t9, 2024-01-09, 3d
    Task number 10 with a moderately long label :t10, 2024-01-10, 3d
    Task number 11 with a moderately long label :t11, 2024-01-11, 3d
    Task number 12 with a moderately long label :t12, 2024-01-12, 3d
    Task number 13 with a moderately long label :t13, 2024-01-13, 3d
    Task number 14 with a moderately long label :t14, 2024-01-14, 3d
    Task number 15 with a moderately long label :t15, 2024-01-15, 3d
    Task number 16 with a moderately long label :t16, 2024-01-16, 3d
    section Batch B
    Another detailed task item 17 :t17, 2024-02-01, 2d
    Another detailed task item 18 :t18, 2024-02-02, 2d
    Another detailed task item 19 :t19, 2024-02-03, 2d
    Another detailed task item 20 :t20, 2024-02-04, 2d
    Another detailed task item 21 :t21, 2024-02-05, 2d
    Another detailed task item 22 :t22, 2024-02-06, 2d
    Another detailed task item 23 :t23, 2024-02-07, 2d
    Another detailed task item 24 :t24, 2024-02-08, 2d
    Another detailed task item 25 :t25, 2024-02-09, 2d
    Another detailed task item 26 :t26, 2024-02-10, 2d
    Another detailed task item 27 :t27, 2024-02-11, 2d
    Another detailed task item 28 :t28, 2024-02-12, 2d
    Another detailed task item 29 :t29, 2024-02-13, 2d
    Another detailed task item 30 :t30, 2024-02-14, 2d
    Another detailed task item 31 :t31, 2024-02-15, 2d
    Another detailed task item 32 :t32, 2024-02-16, 2d
```
