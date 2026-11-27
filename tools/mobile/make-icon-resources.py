#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Make the Android icon resources from android/icon-source/flutterplay-icon.svg.

The script writes four files in android/app/src/main/res:
  drawable/ic_launcher_background.xml   the background layer (108 dp)
  drawable/ic_launcher_foreground.xml   the foreground layer, also the monochrome layer
  drawable/ic_notification.xml          the monochrome small icon of the notification (24 dp)
  mipmap-anydpi/ic_launcher.xml         the adaptive icon

The SVG has a circle with a radial gradient, a faint ellipse, and a group with two paths (the butterfly).
The circle is the 72 dp area that every launcher mask shows. The butterfly keeps its size relative to the circle.
"""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SVG = ROOT / "android/icon-source/flutterplay-icon.svg"
RES = ROOT / "android/app/src/main/res"
NS = {"s": "http://www.w3.org/2000/svg"}
SPDX = "<!-- SPDX-License-Identifier: GPL-3.0-or-later -->"
LAYER = 108.0
MASK = 72.0
NOTIFICATION = 24.0
NOTIFICATION_WIDTH = 22.0


def number(value):
    text = f"{value:.4f}".rstrip("0").rstrip(".")
    return text if text not in ("", "-0") else "0"


def plain_numbers(path):
    """Write numbers with exponents (5e-3) in plain form, because the Android path parser does not need to read them."""
    return re.sub(r"-?\d*\.?\d+[eE][-+]?\d+", lambda m: number(float(m.group())), path)


def read_svg():
    root = ET.parse(SVG).getroot()
    circle = root.find(".//s:circle", NS)
    ellipse = root.find(".//s:ellipse", NS)
    gradient = root.find(".//s:radialGradient", NS)
    stops = [s.get("stop-color") for s in gradient.findall("s:stop", NS)]
    group = [g for g in root.findall("s:g", NS) if g.get("transform")][0]
    matrix = [float(v) for v in re.findall(r"[-\d.]+", group.get("transform"))]
    paths = [plain_numbers(p.get("d")) for p in group.findall("s:path", NS)]
    return {
        "radius": float(circle.get("r")),
        "ellipse_radius": float(ellipse.get("rx")),
        "centre": float(circle.get("cx")),
        "stops": stops,
        "fill": group.get("fill"),
        "scale": matrix[0],
        "shift": (matrix[4], matrix[5]),
        "paths": paths,
    }


def argb(colour, opacity):
    return f"#{round(opacity * 255):02X}{colour.lstrip('#').upper()}"


def vector(size, body):
    return (
        f'<?xml version="1.0" encoding="utf-8"?>\n{SPDX}\n'
        f'<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        f'    xmlns:aapt="http://schemas.android.com/aapt"\n'
        f'    android:width="{number(size)}dp"\n    android:height="{number(size)}dp"\n'
        f'    android:viewportWidth="{number(size)}"\n    android:viewportHeight="{number(size)}">\n{body}</vector>\n'
    )


def circle_path(centre, radius):
    return (f"M{number(centre - radius)},{number(centre)}a{number(radius)},{number(radius)} 0 1,0 {number(2 * radius)},0"
            f"a{number(radius)},{number(radius)} 0 1,0 {number(-2 * radius)},0z")


def butterfly(svg, factor, centre, fill):
    """The group of the butterfly. `factor` is dp for each SVG unit, `centre` the dp of the SVG centre."""
    # dp = factor * (scale * x + shift) + offset, with offset = centre - factor * svg centre
    offset = centre - factor * svg["centre"]
    out = (f'    <group\n        android:scaleX="{number(factor * svg["scale"])}"\n'
           f'        android:scaleY="{number(factor * svg["scale"])}"\n'
           f'        android:translateX="{number(factor * svg["shift"][0] + offset)}"\n'
           f'        android:translateY="{number(factor * svg["shift"][1] + offset)}">\n')
    for path in svg["paths"]:
        out += f'        <path\n            android:fillColor="{fill}"\n            android:pathData="{path}" />\n'
    return out + "    </group>\n"


def main():
    svg = read_svg()
    mid = LAYER / 2
    factor = MASK / (2 * svg["radius"])
    start, end = svg["stops"]
    background = (
        f'    <path\n        android:fillColor="{end}"\n        android:pathData="M0,0h{number(LAYER)}v{number(LAYER)}h{number(-LAYER)}z" />\n'
        f'    <path android:pathData="M0,0h{number(LAYER)}v{number(LAYER)}h{number(-LAYER)}z">\n'
        f'        <aapt:attr name="android:fillColor">\n'
        f'            <gradient\n                android:type="radial"\n'
        f'                android:centerX="{number(mid)}"\n                android:centerY="{number(mid)}"\n'
        f'                android:gradientRadius="{number(factor * svg["radius"])}"\n'
        f'                android:startColor="{start}"\n                android:endColor="{end}" />\n'
        f'        </aapt:attr>\n    </path>\n'
        f'    <path\n        android:fillColor="{argb("#f9f9f9", 0.04)}"\n'
        f'        android:pathData="{circle_path(mid, factor * svg["ellipse_radius"])}" />\n'
    )
    # The notification icon: the butterfly width is NOTIFICATION_WIDTH of NOTIFICATION dp.
    # The width of the butterfly in SVG units (measured in Inkscape) is not in the file.
    butterfly_units = 338.473
    small = NOTIFICATION_WIDTH / butterfly_units
    files = {
        "drawable/ic_launcher_background.xml": vector(LAYER, background),
        "drawable/ic_launcher_foreground.xml": vector(LAYER, butterfly(svg, factor, mid, svg["fill"])),
        "drawable/ic_notification.xml": vector(NOTIFICATION, butterfly(svg, small, NOTIFICATION / 2, "#FFFFFFFF")),
        "mipmap-anydpi/ic_launcher.xml": (
            f'<?xml version="1.0" encoding="utf-8"?>\n{SPDX}\n'
            '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
            '    <background android:drawable="@drawable/ic_launcher_background" />\n'
            '    <foreground android:drawable="@drawable/ic_launcher_foreground" />\n'
            '    <monochrome android:drawable="@drawable/ic_launcher_foreground" />\n'
            '</adaptive-icon>\n'),
    }
    for name, text in files.items():
        target = RES / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
        print("wrote", target.relative_to(ROOT))


if __name__ == "__main__":
    sys.exit(main())
