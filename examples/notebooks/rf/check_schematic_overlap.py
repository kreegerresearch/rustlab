#!/usr/bin/env python3
"""Fail if a hand-authored RF schematic SVG has a line through text.

Estimates each <text> glyph box from font-size and character count, then
checks axis-aligned overlap against every <line> (with a small padding).
Paths/polygons are not modelled — keep labels clear of those by eye.

Usage (from repo root):
  python3 examples/notebooks/rf/check_schematic_overlap.py
"""

from __future__ import annotations

import math
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

NS = {"svg": "http://www.w3.org/2000/svg"}
DIR = Path(__file__).resolve().parent
SVGS = [
    DIR / "l_network_series_first.svg",
    DIR / "l_network_shunt_first.svg",
    DIR / "stub_open.svg",
    DIR / "stub_short.svg",
]

# Approximate sans metrics (px): width ≈ 0.55·size·len, height ≈ size.
CHAR_W = 0.56
PAD = 2.0  # extra clearance around text


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def text_box(el: ET.Element) -> tuple[float, float, float, float, str]:
    x = float(el.attrib["x"])
    y = float(el.attrib["y"])
    size = float(el.attrib.get("font-size", "12"))
    anchor = el.attrib.get("text-anchor", "start")
    content = "".join(el.itertext()).strip()
    width = max(1.0, CHAR_W * size * len(content))
    height = size * 1.15
    if anchor == "middle":
        x0 = x - width / 2
    elif anchor == "end":
        x0 = x - width
    else:
        x0 = x
    # SVG baseline ≈ 0.8 of em from the top of the glyph box.
    y0 = y - 0.8 * size
    return (x0 - PAD, y0 - PAD, x0 + width + PAD, y0 + height + PAD, content)


def line_seg(el: ET.Element) -> tuple[float, float, float, float]:
    return (
        float(el.attrib["x1"]),
        float(el.attrib["y1"]),
        float(el.attrib["x2"]),
        float(el.attrib["y2"]),
    )


def seg_hits_box(
    x1: float, y1: float, x2: float, y2: float, box: tuple[float, float, float, float]
) -> bool:
    """True if the segment intersects the padded axis-aligned box."""
    bx0, by0, bx1, by1 = box
    # Expand the segment into a thin AABB then test; also sample the segment.
    if min(x1, x2) > bx1 or max(x1, x2) < bx0 or min(y1, y2) > by1 or max(y1, y2) < by0:
        # Still may clip a corner — sample densely.
        pass
    n = max(8, int(math.hypot(x2 - x1, y2 - y1) / 2))
    for i in range(n + 1):
        t = i / n
        x = x1 + t * (x2 - x1)
        y = y1 + t * (y2 - y1)
        if bx0 <= x <= bx1 and by0 <= y <= by1:
            return True
    return False


def check(path: Path) -> list[str]:
    tree = ET.parse(path)
    root = tree.getroot()
    texts: list[tuple[float, float, float, float, str]] = []
    lines: list[tuple[float, float, float, float]] = []
    for el in root.iter():
        tag = local(el.tag)
        if tag == "text" and "".join(el.itertext()).strip():
            texts.append(text_box(el))
        elif tag == "line":
            lines.append(line_seg(el))
    hits: list[str] = []
    for x1, y1, x2, y2 in lines:
        for x0, y0, x1b, y1b, content in texts:
            if seg_hits_box(x1, y1, x2, y2, (x0, y0, x1b, y1b)):
                hits.append(
                    f"{path.name}: line ({x1:.0f},{y1:.0f})-({x2:.0f},{y2:.0f}) "
                    f"hits text {content!r}"
                )
    return hits


def main() -> int:
    all_hits: list[str] = []
    for svg in SVGS:
        if not svg.is_file():
            print(f"missing {svg}", file=sys.stderr)
            return 2
        all_hits.extend(check(svg))
    if all_hits:
        print("schematic label/line overlaps:")
        for h in all_hits:
            print(" ", h)
        return 1
    print(f"ok: {len(SVGS)} schematics, no line/text overlaps")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
