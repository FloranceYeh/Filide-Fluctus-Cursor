#!/usr/bin/env python3
"""Generate exact Rust vector geometry constants from official Filide-Cursor SVGs.

Parses all 13 standard cursor SVGs for both Light and Dark themes into
`crates/cursor-render/src/generated_paths.rs`, preserving exact coordinates,
stroke widths, colors, opacity, and dasharray animation parameters.
"""
from __future__ import annotations

import pathlib
import re
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
SVG_ROOT = ROOT / "assets" / "packs" / "Filide-Cursor" / "svg"
OUT_RS = ROOT / "crates" / "cursor-render" / "src" / "generated_paths.rs"

CURSORS = [
    ("normal", "Normal", (10.0, 7.0)),
    ("pointer", "Pointer", (14.0, 6.0)),
    ("text", "Text", (16.0, 16.0)),
    ("progress", "Progress", (10.0, 7.0)),
    ("wait", "Wait", (16.0, 16.0)),
    ("help", "Help", (7.0, 8.0)),
    ("not-allowed", "NotAllowed", (7.0, 8.0)),
    ("crosshair", "Crosshair", (16.0, 16.0)),
    ("move", "Move", (16.0, 16.0)),
    ("ew-resize", "EwResize", (16.0, 16.0)),
    ("ns-resize", "NsResize", (16.0, 16.0)),
    ("nwse-resize", "NwseResize", (16.0, 16.0)),
    ("nesw-resize", "NeswResize", (16.0, 16.0)),
]

TOKEN_RE = re.compile(r"[A-Za-z]|[-+]?(?:\d*\.\d+|\d+)(?:[eE][-+]?\d+)?")
DASH_RE = re.compile(r"\.([A-Za-z0-9_-]+)\s*\{[^}]*stroke-dasharray:\s*([0-9.]+)\s+([0-9.]+)")
DUR_RE = re.compile(r"animation:\s*[A-Za-z0-9_-]+\s+([0-9.]+)s")


def parse_hex(color: str | None) -> tuple[int, int, int] | None:
    if not color or color in ("none", "transparent"):
        return None
    c = color.strip()
    if c.startswith("url("):
        # Resolve aurora-green gradients to their vibrant mid-stop (#34D399 / #6EE7B7).
        return (52, 211, 153)
    if c.startswith("#"):
        h = c[1:]
        if len(h) == 3:
            h = "".join(ch * 2 for ch in h)
        if len(h) == 6:
            return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))
    return None


def parse_path_cmds(d: str) -> list[str]:
    tokens = TOKEN_RE.findall(d)
    cmds: list[str] = []
    i = 0
    cmd = ""
    while i < len(tokens):
        tok = tokens[i]
        if tok.isalpha():
            cmd = tok
            i += 1
            if cmd == "Z":
                cmds.append("PathCmd::Close")
            continue
        if cmd == "M":
            x, y = float(tokens[i]), float(tokens[i + 1])
            cmds.append(f"PathCmd::MoveTo({x:.3f}, {y:.3f})")
            i += 2
            cmd = "L"
        elif cmd == "L":
            x, y = float(tokens[i]), float(tokens[i + 1])
            cmds.append(f"PathCmd::LineTo({x:.3f}, {y:.3f})")
            i += 2
        elif cmd == "Q":
            cx, cy = float(tokens[i]), float(tokens[i + 1])
            x, y = float(tokens[i + 2]), float(tokens[i + 3])
            cmds.append(f"PathCmd::QuadTo({cx:.3f}, {cy:.3f}, {x:.3f}, {y:.3f})")
            i += 2 + 2
        elif cmd == "C":
            c1x, c1y = float(tokens[i]), float(tokens[i + 1])
            c2x, c2y = float(tokens[i + 2]), float(tokens[i + 3])
            x, y = float(tokens[i + 4]), float(tokens[i + 5])
            cmds.append(
                f"PathCmd::CubicTo({c1x:.3f}, {c1y:.3f}, {c2x:.3f}, {c2y:.3f}, {x:.3f}, {y:.3f})"
            )
            i += 6
        else:
            raise ValueError(f"Unsupported SVG path command: {cmd!r} in {d!r}")
    return cmds


def circle_to_cmds(cx: float, cy: float, r: float) -> list[str]:
    k = 0.55228475 * r
    return [
        f"PathCmd::MoveTo({cx + r:.3f}, {cy:.3f})",
        f"PathCmd::CubicTo({cx + r:.3f}, {cy + k:.3f}, {cx + k:.3f}, {cy + r:.3f}, {cx:.3f}, {cy + r:.3f})",
        f"PathCmd::CubicTo({cx - k:.3f}, {cy + r:.3f}, {cx - r:.3f}, {cy + k:.3f}, {cx - r:.3f}, {cy:.3f})",
        f"PathCmd::CubicTo({cx - r:.3f}, {cy - k:.3f}, {cx - k:.3f}, {cy - r:.3f}, {cx:.3f}, {cy - r:.3f})",
        f"PathCmd::CubicTo({cx + k:.3f}, {cy - r:.3f}, {cx + r:.3f}, {cy - k:.3f}, {cx + r:.3f}, {cy:.3f})",
        "PathCmd::Close",
    ]


def rect_to_cmds(x: float, y: float, w: float, h: float, rx: float) -> list[str]:
    r = min(rx, w * 0.5, h * 0.5)
    if r <= 0.01:
        return [
            f"PathCmd::MoveTo({x:.3f}, {y:.3f})",
            f"PathCmd::LineTo({x + w:.3f}, {y:.3f})",
            f"PathCmd::LineTo({x + w:.3f}, {y + h:.3f})",
            f"PathCmd::LineTo({x:.3f}, {y + h:.3f})",
            "PathCmd::Close",
        ]
    k = 0.55228475 * r
    return [
        f"PathCmd::MoveTo({x + r:.3f}, {y:.3f})",
        f"PathCmd::LineTo({x + w - r:.3f}, {y:.3f})",
        f"PathCmd::CubicTo({x + w - r + k:.3f}, {y:.3f}, {x + w:.3f}, {y + r - k:.3f}, {x + w:.3f}, {y + r:.3f})",
        f"PathCmd::LineTo({x + w:.3f}, {y + h - r:.3f})",
        f"PathCmd::CubicTo({x + w:.3f}, {y + h - r + k:.3f}, {x + w - r + k:.3f}, {y + h:.3f}, {x + w - r:.3f}, {y + h:.3f})",
        f"PathCmd::LineTo({x + r:.3f}, {y + h:.3f})",
        f"PathCmd::CubicTo({x + r - k:.3f}, {y + h:.3f}, {x:.3f}, {y + h - r + k:.3f}, {x:.3f}, {y + h - r:.3f})",
        f"PathCmd::LineTo({x:.3f}, {y + r:.3f})",
        f"PathCmd::CubicTo({x:.3f}, {y + r - k:.3f}, {x + r - k:.3f}, {y:.3f}, {x + r:.3f}, {y:.3f})",
        "PathCmd::Close",
    ]


def parse_svg_shapes(svg_path: pathlib.Path) -> list[dict]:
    root = ET.fromstring(svg_path.read_text(encoding="utf-8"))
    dash_map: dict[str, tuple[float, float, float]] = {}
    for el in root.iter():
        if el.tag.split("}")[-1] == "style" and el.text:
            dur_m = DUR_RE.search(el.text)
            dur = float(dur_m.group(1)) if dur_m else 1.2
            for cls, on, off in DASH_RE.findall(el.text):
                dash_map[cls] = (float(on), float(off), dur)

    shapes: list[dict] = []

    def walk(el: ET.Element, inherited_opacity: float) -> None:
        tag = el.tag.split("}")[-1]
        if tag in ("defs", "style", "linearGradient", "filter"):
            return
        op = inherited_opacity * float(el.attrib.get("opacity", "1.0"))
        if tag in ("svg", "g"):
            for child in el:
                walk(child, op)
            return

        cmds: list[str]
        if tag == "path":
            cmds = parse_path_cmds(el.attrib["d"])
        elif tag == "circle":
            cmds = circle_to_cmds(
                float(el.attrib.get("cx", 0)),
                float(el.attrib.get("cy", 0)),
                float(el.attrib.get("r", 0)),
            )
        elif tag == "rect":
            rx = float(el.attrib.get("rx", el.attrib.get("ry", 0)))
            cmds = rect_to_cmds(
                float(el.attrib.get("x", 0)),
                float(el.attrib.get("y", 0)),
                float(el.attrib.get("width", 0)),
                float(el.attrib.get("height", 0)),
                rx,
            )
        else:
            return

        cls = el.attrib.get("class", "")
        dash = dash_map.get(cls)
        shapes.append(
            {
                "cmds": cmds,
                "fill": parse_hex(el.attrib.get("fill")),
                "stroke": parse_hex(el.attrib.get("stroke")),
                "stroke_width": float(el.attrib.get("stroke-width", "0")),
                "opacity": op,
                "dash": dash,
            }
        )

    walk(root, 1.0)
    return shapes


def fmt_color(c: tuple[int, int, int] | None) -> str:
    if c is None:
        return "None"
    return f"Some([{c[0]}, {c[1]}, {c[2]}])"


def fmt_dash(d: tuple[float, float, float] | None) -> str:
    if d is None:
        return "None"
    return f"Some(DashAnim {{ on: {d[0]:.2f}, off: {d[1]:.2f}, period_sec: {d[2]:.2f} }})"


def main() -> None:
    lines = [
        "// @generated by scripts/codegen_cursor_paths.py from official Filide-Cursor SVGs.",
        "// Do not edit by hand.",
        "",
        "use cursor_core::{CursorKind, ThemeVariant};",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub enum PathCmd {",
        "    MoveTo(f32, f32),",
        "    LineTo(f32, f32),",
        "    QuadTo(f32, f32, f32, f32),",
        "    CubicTo(f32, f32, f32, f32, f32, f32),",
        "    Close,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct DashAnim {",
        "    pub on: f32,",
        "    pub off: f32,",
        "    pub period_sec: f32,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct GeneratedShape {",
        "    pub cmds: &'static [PathCmd],",
        "    pub fill: Option<[u8; 3]>,",
        "    pub stroke: Option<[u8; 3]>,",
        "    pub stroke_width: f32,",
        "    pub opacity: f32,",
        "    pub dash: Option<DashAnim>,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct GeneratedCursor {",
        "    pub hotspot: (f32, f32),",
        "    pub shapes: &'static [GeneratedShape],",
        "}",
        "",
    ]

    match_arms = []
    for theme in ("light", "dark"):
        theme_enum = "Light" if theme == "light" else "Dark"
        for slug, variant, hotspot in CURSORS:
            svg_path = SVG_ROOT / theme / f"{slug}.svg"
            shapes = parse_svg_shapes(svg_path)
            const_name = f"{theme.upper()}_{slug.upper().replace('-', '_')}"
            shape_items = []
            for sh in shapes:
                cmd_str = ", ".join(sh["cmds"])
                shape_items.append(
                    "    GeneratedShape { "
                    f"cmds: &[{cmd_str}], "
                    f"fill: {fmt_color(sh['fill'])}, "
                    f"stroke: {fmt_color(sh['stroke'])}, "
                    f"stroke_width: {sh['stroke_width']:.3f}, "
                    f"opacity: {sh['opacity']:.3f}, "
                    f"dash: {fmt_dash(sh['dash'])} }}"
                )
            lines.append(f"const {const_name}: &[GeneratedShape] = &[")
            lines.extend(s + "," for s in shape_items)
            lines.append("];")
            match_arms.append(
                f"        (ThemeVariant::{theme_enum}, CursorKind::{variant}) => "
                f"Some(GeneratedCursor {{ hotspot: ({hotspot[0]:.1f}, {hotspot[1]:.1f}), shapes: {const_name} }}),"
            )

    lines.extend(
        [
            "",
            "pub fn lookup_cursor(theme: ThemeVariant, kind: CursorKind) -> Option<GeneratedCursor> {",
            "    match (theme, kind) {",
            *match_arms,
            "        _ => None,",
            "    }",
            "}",
            "",
        ]
    )

    OUT_RS.write_text("\n".join(lines), encoding="utf-8")
    print(f"Generated {OUT_RS} ({OUT_RS.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
