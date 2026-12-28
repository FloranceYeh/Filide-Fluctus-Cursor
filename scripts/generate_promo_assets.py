#!/usr/bin/env python3
"""Generate README and promotional images/GIFs directly from assets/packs/filide-cursor.ffcpack.

Uses pycairo for anti-aliased native Bezier rendering and Pillow for typography,
compositing, and optimized animated GIF encoding.

Usage:
    python3 scripts/generate_promo_assets.py
"""

from __future__ import annotations

import colorsys
import json
import math
from pathlib import Path
from typing import Any

import cairo
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
PACK_PATH = ROOT / "assets" / "packs" / "filide-cursor.ffcpack"
FONT_REGULAR = ROOT / "assets" / "fonts" / "FilideFontSC-Regular.ttf"
FONT_SEMIBOLD = ROOT / "assets" / "fonts" / "FilideFontSC-SemiBold.ttf"
OUT_DIR = ROOT / "assets" / "promo"

Rgb = tuple[int, int, int]

PROMO_SCALE = 2  # Render all promo images and GIFs at native 2x Retina resolution


def _sc(val: int | float) -> int:
    return int(round(val * PROMO_SCALE))


class _ScaledDraw:
    """Thin wrapper around ImageDraw.ImageDraw that scales geometry by PROMO_SCALE."""

    def __init__(self, img: Image.Image) -> None:
        self._d = ImageDraw.Draw(img)

    def _p(self, v):
        if isinstance(v, (int, float)):
            return v * PROMO_SCALE
        return tuple(self._p(x) for x in v)

    def text(self, xy, text, font=None, fill=None, **kw):
        return self._d.text(self._p(xy), text, font=font, fill=fill, **kw)

    def textbbox(self, xy, text, font=None, **kw):
        return self._d.textbbox(self._p(xy), text, font=font, **kw)

    def rounded_rectangle(self, xy, radius=0, fill=None, outline=None, width=1):
        return self._d.rounded_rectangle(
            self._p(xy),
            radius=radius * PROMO_SCALE,
            fill=fill,
            outline=outline,
            width=max(1, int(round(width * PROMO_SCALE))) if width else 0,
        )

    def ellipse(self, xy, fill=None, outline=None, width=1):
        return self._d.ellipse(
            self._p(xy),
            fill=fill,
            outline=outline,
            width=max(1, int(round(width * PROMO_SCALE))) if width else 0,
        )

    def line(self, xy, fill=None, width=1, **kw):
        return self._d.line(
            self._p(xy),
            fill=fill,
            width=max(1, int(round(width * PROMO_SCALE))) if width else 0,
            **kw,
        )


def _new_rgba(w: int, h: int) -> Image.Image:
    return Image.new("RGBA", (_sc(w), _sc(h)), (0, 0, 0, 0))


def load_font(path: Path, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(path), size=_sc(size))


def load_pack() -> dict[str, Any]:
    with PACK_PATH.open("r", encoding="utf-8") as f:
        return json.load(f)


def rgb_to_hsl(rgb: Rgb) -> tuple[float, float, float]:
    r, g, b = (c / 255.0 for c in rgb)
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    return h, s, l


def hsl_to_rgb(h: float, s: float, l: float) -> Rgb:
    r, g, b = colorsys.hls_to_rgb(h % 1.0, max(0.0, min(1.0, l)), max(0.0, min(1.0, s)))
    return (int(round(r * 255)), int(round(g * 255)), int(round(b * 255)))


def lerp_rgb(a: Rgb, b: Rgb, t: float) -> Rgb:
    t = max(0.0, min(1.0, t))
    return (
        int(round(a[0] + (b[0] - a[0]) * t)),
        int(round(a[1] + (b[1] - a[1]) * t)),
        int(round(a[2] + (b[2] - a[2]) * t)),
    )


def tone_from_seed(seed: Rgb, tone: int, sat_scale: float = 1.0, max_sat: float = 0.82) -> Rgb:
    """Lightweight perceptual tone sampler matching the semantic roles of .ffcpack."""
    h, s, _ = rgb_to_hsl(seed)
    t_norm = max(0.0, min(1.0, tone / 100.0))
    # Map tone curve smoothly so tone 18 is deep tinted ink and tone 93 is airy pastel.
    l = 0.04 + 0.92 * (t_norm ** 1.02)
    eff_s = min(max_sat, s * sat_scale)
    if t_norm < 0.25:
        eff_s *= 0.65
    elif t_norm > 0.82:
        eff_s *= 0.85
    return hsl_to_rgb(h, eff_s, l)


def resolve_palette_tokens(seed: Rgb, theme: str = "light") -> dict[str, Rgb]:
    """Resolves filide-cursor.ffcpack semantic tokens matching material-colors (HCT).

    Uses a unified dark -> bright tonal ladder (18 -> 40 -> 68 -> 88 -> 95) and
    tinted MD3 neutral surface (tone 98) instead of pure black or pure white.
    """
    _ = theme  # filide-cursor.ffcpack uses theme-swapped shape token refs directly
    return {
        "surface": tone_from_seed(seed, 97, sat_scale=0.18, max_sat=0.20),
        "outline": tone_from_seed(seed, 18, sat_scale=0.55, max_sat=0.45),
        "accent": tone_from_seed(seed, 40, sat_scale=0.92, max_sat=0.82),
        "accent_1": tone_from_seed(seed, 68, sat_scale=0.95, max_sat=0.86),
        "accent_2": tone_from_seed(seed, 88, sat_scale=0.82, max_sat=0.78),
        "accent_3": tone_from_seed(seed, 95, sat_scale=0.65, max_sat=0.62),
        "danger": (239, 68, 68),  # Always fixed semantic warning red
    }


def resolve_color(color_ref: Any, tokens: dict[str, Rgb]) -> Rgb | None:
    if color_ref is None:
        return None
    if isinstance(color_ref, str):
        return tokens.get(color_ref, (128, 128, 128))
    if isinstance(color_ref, list) and len(color_ref) == 3:
        return (int(color_ref[0]), int(color_ref[1]), int(color_ref[2]))
    return None


def cairo_surface_to_pil(surface: cairo.ImageSurface) -> Image.Image:
    w = surface.get_width()
    h = surface.get_height()
    buf = np.frombuffer(surface.get_data(), dtype=np.uint8).reshape((h, w, 4)).copy()
    # Cairo ARGB32 (little-endian BGRA premultiplied) -> straight RGBA
    b = buf[:, :, 0].astype(np.float32)
    g = buf[:, :, 1].astype(np.float32)
    r = buf[:, :, 2].astype(np.float32)
    a = buf[:, :, 3].astype(np.float32)
    alpha_safe = np.where(a > 0, a / 255.0, 1.0)
    r = np.clip(r / alpha_safe, 0, 255).astype(np.uint8)
    g = np.clip(g / alpha_safe, 0, 255).astype(np.uint8)
    b = np.clip(b / alpha_safe, 0, 255).astype(np.uint8)
    out = np.stack([r, g, b, buf[:, :, 3]], axis=-1)
    return Image.fromarray(out, mode="RGBA")


def trace_cmds(
    ctx: cairo.Context,
    cmds: list[dict[str, Any]],
    deform_fn=None,
) -> None:
    cur = (0.0, 0.0)
    for cmd in cmds:
        op = cmd["op"]
        if op == "M":
            x, y = cmd["p"]
            if deform_fn:
                x, y = deform_fn(x, y)
            ctx.move_to(x, y)
            cur = (x, y)
        elif op == "L":
            x, y = cmd["p"]
            if deform_fn:
                x, y = deform_fn(x, y)
            ctx.line_to(x, y)
            cur = (x, y)
        elif op == "Q":
            cx, cy = cmd["c"]
            x, y = cmd["p"]
            if deform_fn:
                cx, cy = deform_fn(cx, cy)
                x, y = deform_fn(x, y)
            # Elevate quadratic Bezier to cubic Bezier for cairo
            c1x = cur[0] + (2.0 / 3.0) * (cx - cur[0])
            c1y = cur[1] + (2.0 / 3.0) * (cy - cur[1])
            c2x = x + (2.0 / 3.0) * (cx - x)
            c2y = y + (2.0 / 3.0) * (cy - y)
            ctx.curve_to(c1x, c1y, c2x, c2y, x, y)
            cur = (x, y)
        elif op == "C":
            c1x, c1y = cmd["c1"]
            c2x, c2y = cmd["c2"]
            x, y = cmd["p"]
            if deform_fn:
                c1x, c1y = deform_fn(c1x, c1y)
                c2x, c2y = deform_fn(c2x, c2y)
                x, y = deform_fn(x, y)
            ctx.curve_to(c1x, c1y, c2x, c2y, x, y)
            cur = (x, y)
        elif op == "Z":
            ctx.close_path()


def render_cursor_rgba(
    cursor: dict[str, Any],
    tokens: dict[str, Rgb],
    size_px: int = 128,
    time_sec: float = 0.0,
    angle_deg: float = 0.0,
    scale_mul: float = 1.0,
    drag_offset: tuple[float, float] = (0.0, 0.0),
    opacity_mul: float = 1.0,
    kind: str = "",
) -> Image.Image:
    """Renders a single .ffcpack cursor with native anti-aliased Bezier curves."""
    sz = _sc(size_px)
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, sz, sz)
    ctx = cairo.Context(surf)
    ctx.set_antialias(cairo.ANTIALIAS_BEST)

    base_scale = (sz / 38.0) * scale_mul
    ctx.translate(sz * 0.5, sz * 0.5)
    ctx.rotate(math.radians(angle_deg))
    ctx.scale(base_scale, base_scale)
    ctx.translate(-16.0, -16.0)

    hx, hy = cursor.get("hotspot", [16.0, 16.0])
    dx, dy = drag_offset

    def deform(x: float, y: float) -> tuple[float, float]:
        if dx == 0.0 and dy == 0.0:
            return x, y
        dist = math.hypot(x - hx, y - hy)
        w = min(1.0, dist / 20.0) ** 1.35
        return x + dx * w, y + dy * w

    for sh in cursor.get("shapes", []):
        op_val = float(sh.get("opacity", 1.0)) * opacity_mul
        if op_val <= 0.005:
            continue
        cmds = sh.get("cmds", [])
        fill_rgb = resolve_color(sh.get("fill"), tokens)
        stroke_rgb = resolve_color(sh.get("stroke"), tokens)
        sw = float(sh.get("stroke_width", 0.0))

        ctx.new_path()
        trace_cmds(ctx, cmds, deform_fn=deform)
        if fill_rgb is not None:
            ctx.set_source_rgba(fill_rgb[0] / 255.0, fill_rgb[1] / 255.0, fill_rgb[2] / 255.0, op_val)
            if stroke_rgb is not None and sw > 0.0:
                ctx.fill_preserve()
            else:
                ctx.fill()

        if stroke_rgb is not None and sw > 0.0:
            ctx.set_source_rgba(
                stroke_rgb[0] / 255.0, stroke_rgb[1] / 255.0, stroke_rgb[2] / 255.0, op_val
            )
            ctx.set_line_width(sw)
            ctx.set_line_cap(cairo.LINE_CAP_ROUND)
            ctx.set_line_join(cairo.LINE_JOIN_ROUND)
            dash = sh.get("dash")
            if dash:
                on = float(dash["on"])
                off = float(dash["off"])
                period = max(0.1, float(dash.get("period_sec", 1.15)))
                total = on + off
                u = (time_sec / period) % 1.0
                ctx.set_dash([on, off], u * total)
            else:
                ctx.set_dash([])
            ctx.stroke()

    return cairo_surface_to_pil(surf)


# ---- PathMorph uniform arc-length resampling ----

def flatten_cmds(cmds: list[dict[str, Any]], seg_steps: int = 12) -> list[tuple[float, float]]:
    pts: list[tuple[float, float]] = []
    cur = (0.0, 0.0)
    start = (0.0, 0.0)
    for cmd in cmds:
        op = cmd["op"]
        if op == "M":
            cur = tuple(cmd["p"])
            start = cur
            pts.append(cur)
        elif op == "L":
            p = tuple(cmd["p"])
            pts.append(p)
            cur = p
        elif op == "Q":
            c = tuple(cmd["c"])
            p = tuple(cmd["p"])
            for i in range(1, seg_steps + 1):
                t = i / seg_steps
                mt = 1.0 - t
                x = mt * mt * cur[0] + 2 * mt * t * c[0] + t * t * p[0]
                y = mt * mt * cur[1] + 2 * mt * t * c[1] + t * t * p[1]
                pts.append((x, y))
            cur = p
        elif op == "C":
            c1 = tuple(cmd["c1"])
            c2 = tuple(cmd["c2"])
            p = tuple(cmd["p"])
            for i in range(1, seg_steps + 1):
                t = i / seg_steps
                mt = 1.0 - t
                x = (
                    mt**3 * cur[0]
                    + 3 * mt**2 * t * c1[0]
                    + 3 * mt * t**2 * c2[0]
                    + t**3 * p[0]
                )
                y = (
                    mt**3 * cur[1]
                    + 3 * mt**2 * t * c1[1]
                    + 3 * mt * t**2 * c2[1]
                    + t**3 * p[1]
                )
                pts.append((x, y))
            cur = p
        elif op == "Z":
            if cur != start:
                pts.append(start)
            cur = start
    return pts


def polyline_length(pts: list[tuple[float, float]]) -> float:
    return sum(math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]) for i in range(1, len(pts)))


def resample_polyline(pts: list[tuple[float, float]], n: int = 72) -> list[tuple[float, float]]:
    if len(pts) < 2:
        return [(16.0, 16.0)] * n
    dists = [0.0]
    for i in range(1, len(pts)):
        dists.append(dists[-1] + math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]))
    total = dists[-1]
    if total < 1e-6:
        return [pts[0]] * n
    out: list[tuple[float, float]] = []
    idx = 0
    for i in range(n):
        target = (i / (n - 1)) * total
        while idx < len(dists) - 2 and dists[idx + 1] < target:
            idx += 1
        d0, d1 = dists[idx], dists[idx + 1]
        u = 0.0 if d1 - d0 < 1e-6 else (target - d0) / (d1 - d0)
        x = pts[idx][0] + (pts[idx + 1][0] - pts[idx][0]) * u
        y = pts[idx][1] + (pts[idx + 1][1] - pts[idx][1]) * u
        out.append((x, y))
    return out


def align_cyclic(a: list[tuple[float, float]], b: list[tuple[float, float]]) -> list[tuple[float, float]]:
    n = len(b)
    best_shift = 0
    best_cost = float("inf")
    for shift in range(0, n, 2):
        cost = 0.0
        for i in range(0, n, 2):
            bx, by = b[(i + shift) % n]
            ax, ay = a[i]
            cost += (ax - bx) ** 2 + (ay - by) ** 2
        if cost < best_cost:
            best_cost = cost
            best_shift = shift
    return [b[(i + best_shift) % n] for i in range(n)]


def extract_primary_contour(cursor: dict[str, Any], tokens: dict[str, Rgb], n: int = 72) -> tuple[list[tuple[float, float]], Rgb, Rgb, float]:
    best_pts: list[tuple[float, float]] = []
    best_len = -1.0
    best_sh = None
    for sh in cursor.get("shapes", []):
        pts = flatten_cmds(sh.get("cmds", []))
        ln = polyline_length(pts)
        if ln > best_len and len(pts) >= 2:
            best_len = ln
            best_pts = pts
            best_sh = sh
    resampled = resample_polyline(best_pts, n)
    fill = resolve_color(best_sh.get("fill"), tokens) if best_sh else None
    stroke = resolve_color(best_sh.get("stroke"), tokens) if best_sh else None
    sw = float(best_sh.get("stroke_width", 2.0)) if best_sh else 2.0
    return resampled, fill or (255, 255, 255), stroke or (15, 30, 50), max(1.6, sw)


def render_morph_frame(
    cur_a: dict[str, Any],
    cur_b: dict[str, Any],
    tokens: dict[str, Rgb],
    t: float,
    size_px: int = 164,
) -> Image.Image:
    # Smooth springy ease
    u = max(0.0, min(1.0, t))
    if u < 0.12:
        return render_cursor_rgba(cur_a, tokens, size_px=size_px)
    if u > 0.88:
        return render_cursor_rgba(cur_b, tokens, size_px=size_px)
    m = (u - 0.12) / 0.76
    # Smoothstep
    ms = m * m * (3.0 - 2.0 * m)

    pts_a, fill_a, stroke_a, sw_a = extract_primary_contour(cur_a, tokens)
    pts_b, fill_b, stroke_b, sw_b = extract_primary_contour(cur_b, tokens)
    pts_b = align_cyclic(pts_a, pts_b)

    sz = _sc(size_px)
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, sz, sz)
    ctx = cairo.Context(surf)
    ctx.set_antialias(cairo.ANTIALIAS_BEST)
    scale = sz / 38.0
    ctx.translate(sz * 0.5, sz * 0.5)
    ctx.scale(scale, scale)
    ctx.translate(-16.0, -16.0)

    pts_m = [(pts_a[i][0] + (pts_b[i][0] - pts_a[i][0]) * ms, pts_a[i][1] + (pts_b[i][1] - pts_a[i][1]) * ms) for i in range(len(pts_a))]
    fill_m = lerp_rgb(fill_a, fill_b, ms)
    stroke_m = lerp_rgb(stroke_a, stroke_b, ms)
    sw_m = sw_a + (sw_b - sw_a) * ms

    ctx.new_path()
    ctx.move_to(pts_m[0][0], pts_m[0][1])
    for x, y in pts_m[1:]:
        ctx.line_to(x, y)
    ctx.close_path()
    ctx.set_source_rgba(fill_m[0] / 255.0, fill_m[1] / 255.0, fill_m[2] / 255.0, 0.92)
    ctx.fill_preserve()
    ctx.set_source_rgba(stroke_m[0] / 255.0, stroke_m[1] / 255.0, stroke_m[2] / 255.0, 1.0)
    ctx.set_line_width(sw_m)
    ctx.set_line_cap(cairo.LINE_CAP_ROUND)
    ctx.set_line_join(cairo.LINE_JOIN_ROUND)
    ctx.stroke()

    return cairo_surface_to_pil(surf)


# ---- Visual helpers ----

def make_gradient_bg(w: int, h: int, c_tl: Rgb, c_br: Rgb, glow_pos: tuple[float, float], glow_rgb: Rgb, glow_alpha: float = 0.28) -> Image.Image:
    w, h = _sc(w), _sc(h)
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    t = np.clip((xx / w) * 0.65 + (yy / h) * 0.35, 0.0, 1.0)
    arr = np.zeros((h, w, 3), dtype=np.float32)
    for ch in range(3):
        arr[:, :, ch] = c_tl[ch] * (1.0 - t) + c_br[ch] * t

    gx, gy = glow_pos[0] * w, glow_pos[1] * h
    dist2 = ((xx - gx) / (w * 0.42)) ** 2 + ((yy - gy) / (h * 0.60)) ** 2
    glow = np.exp(-dist2 * 1.8) * glow_alpha
    for ch in range(3):
        arr[:, :, ch] = arr[:, :, ch] * (1.0 - glow) + glow_rgb[ch] * glow

    img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), mode="RGB").convert("RGBA")
    # Subtle grid overlay
    grid = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(grid)
    for x in range(0, w, 40):
        d.line([(x, 0), (x, h)], fill=(5, 150, 105, 6), width=1)
    for y in range(0, h, 40):
        d.line([(0, y), (w, y)], fill=(5, 150, 105, 6), width=1)
    return Image.alpha_composite(img, grid)


def paste_with_shadow(base: Image.Image, sprite: Image.Image, pos: tuple[int, int], blur: int = 12, alpha: float = 0.42, offset: tuple[int, int] = (0, 8)) -> None:
    sh = Image.new("RGBA", sprite.size, (0, 0, 0, 0))
    a = sprite.split()[3].point(lambda v: int(v * alpha))
    sh.paste((0, 0, 0, 255), mask=a)
    sh = sh.filter(ImageFilter.GaussianBlur(blur * PROMO_SCALE))
    px, py = _sc(pos[0]), _sc(pos[1])
    ox, oy = _sc(offset[0]), _sc(offset[1])
    base.alpha_composite(sh, (px + ox, py + oy))
    base.alpha_composite(sprite, (px, py))


def draw_pill(draw: _ScaledDraw, x: int, y: int, text: str, font: ImageFont.FreeTypeFont, bg: tuple[int, int, int, int], fg: Rgb, border: tuple[int, int, int, int] | None = None, pad_x: int = 14, pad_y: int = 7) -> int:
    bb = draw.textbbox((0, 0), text, font=font)
    # textbbox returns physical px; convert back to logical coords for _ScaledDraw
    b0, b1, b2, b3 = (v / PROMO_SCALE for v in bb)
    tw, th = b2 - b0, b3 - b1
    pw, ph = tw + pad_x * 2, th + pad_y * 2 + 2
    draw.rounded_rectangle([x, y, x + pw, y + ph], radius=ph / 2, fill=bg, outline=border, width=1 if border else 0)
    draw.text((x + pad_x - b0, y + pad_y - b1 + 1), text, font=font, fill=fg)
    return x + pw


def generate_hero_banner(pack: dict[str, Any]) -> None:
    W, H = 1280, 540
    seed = (5, 150, 105)
    tokens_light = resolve_palette_tokens(seed, "light")
    tokens_dark = resolve_palette_tokens(seed, "dark")

    bg = make_gradient_bg(W, H, (245, 249, 247), (236, 244, 241), (0.76, 0.48), seed, 0.14)
    overlay = _new_rgba(W, H)
    draw = _ScaledDraw(overlay)

    f_badge = load_font(FONT_SEMIBOLD, 13)
    f_title = load_font(FONT_SEMIBOLD, 46)
    f_sub = load_font(FONT_REGULAR, 19)
    f_chip = load_font(FONT_SEMIBOLD, 14)
    f_small = load_font(FONT_REGULAR, 13)

    lx = 60
    draw_pill(
        draw,
        lx,
        92,
        "WINDOWS & MACOS 动态光标引擎 · v2.0.0",
        f_badge,
        bg=(224, 244, 237, 240),
        fg=(5, 120, 87),
        border=(5, 150, 105, 110),
        pad_x=14,
        pad_y=6,
    )

    draw.text((lx, 142), "Filide-Fluctus-Cursor", font=f_title, fill=(22, 34, 30))
    draw.text(
        (lx, 214),
        "为 Windows 与 macOS 光标注入丝滑物理动画",
        font=f_sub,
        fill=(62, 82, 76),
    )
    draw.text(
        (lx, 246),
        "纯 Rust 引擎 · 不开 GUI 常驻内存仅约 5 MB · 静止自动休眠",
        font=f_sub,
        fill=(5, 120, 87),
    )

    cx = lx
    cy = 318
    for label in ["丝滑 PathMorph 变形", "惯性拖拽 & 滚轮旋转", "社区市场一键安装"]:
        cx = draw_pill(
            draw,
            cx,
            cy,
            label,
            f_chip,
            bg=(255, 255, 255, 240),
            fg=(28, 44, 39),
            border=(5, 150, 105, 88),
            pad_x=15,
            pad_y=7,
        ) + 12

    cx = lx
    cy = 368
    for label in [".ffcpack 多包热切换", "应用内自动更新", "三键独立动效"]:
        cx = draw_pill(
            draw,
            cx,
            cy,
            label,
            f_chip,
            bg=(255, 255, 255, 225),
            fg=(62, 82, 76),
            border=(198, 214, 208, 220),
            pad_x=15,
            pad_y=7,
        ) + 12

    draw.text((lx, 464), "Windows & macOS 双端 · 原生红绿灯 / 托盘 · 多包叠层热切换", font=f_small, fill=(102, 122, 116))

    # Right showcase glass card (alpha-composited properly)
    card = [726, 62, 1222, 478]
    draw.rounded_rectangle(card, radius=28, fill=(255, 255, 255, 242), outline=(214, 228, 224, 255), width=1)
    draw.text((758, 86), "内置模板 · Filide Cursor (.ffcpack)", font=f_small, fill=(72, 108, 96))

    # Showcase 3x3 real vector cursors (mix of Light & Dark styling feel)
    showcase = [
        ("normal", "light", 98, 0.0, 0.0),
        ("pointer", "light", 98, 0.0, 0.0),
        ("wait", "light", 94, 0.35, 0.0),
        ("text", "dark", 90, 0.0, 0.0),
        ("progress", "light", 98, 0.7, 0.0),
        ("crosshair", "dark", 90, 0.0, 0.0),
        ("move", "light", 92, 0.0, 0.0),
        ("nwse-resize", "dark", 90, 0.0, 0.0),
        ("not-allowed", "light", 94, 0.0, 0.0),
    ]
    start_x, start_y = 762, 124
    gap_x, gap_y = 148, 110
    for idx, (kind, theme_name, sz, tsec, ang) in enumerate(showcase):
        col = idx % 3
        row = idx // 3
        tx = start_x + col * gap_x
        ty = start_y + row * gap_y
        tile_bg = (243, 248, 246, 255) if theme_name == "light" else (24, 34, 42, 245)
        tile_outline = (218, 230, 226, 255) if theme_name == "light" else (38, 52, 60, 255)
        draw.rounded_rectangle([tx, ty, tx + 130, ty + 96], radius=18, fill=tile_bg, outline=tile_outline, width=1)

    bg = Image.alpha_composite(bg, overlay)

    for idx, (kind, theme_name, sz, tsec, ang) in enumerate(showcase):
        col = idx % 3
        row = idx // 3
        tx = start_x + col * gap_x
        ty = start_y + row * gap_y
        cur = pack["cursors"][theme_name][kind]
        tok = tokens_light if theme_name == "light" else tokens_dark
        sprite = render_cursor_rgba(cur, tok, size_px=sz, time_sec=tsec, angle_deg=ang, kind=kind)
        px = tx + (130 - sz) // 2
        py = ty + (96 - sz) // 2 - 2
        paste_with_shadow(bg, sprite, (px, py), blur=6, alpha=0.22, offset=(0, 4))

    out_path = OUT_DIR / "hero-banner.png"
    bg.convert("RGB").save(out_path, optimize=True)
    print(f"wrote {out_path} ({out_path.stat().st_size} bytes)")


def generate_palette_showcase(pack: dict[str, Any]) -> None:
    W, H = 1280, 620
    bg = make_gradient_bg(W, H, (12, 18, 26), (10, 16, 22), (0.5, 0.12), (5, 150, 105), 0.18)
    draw = ImageDraw.Draw(bg)

    f_title = load_font(FONT_SEMIBOLD, 32)
    f_sub = load_font(FONT_REGULAR, 17)
    f_card = load_font(FONT_SEMIBOLD, 20)
    f_mono = load_font(FONT_SEMIBOLD, 14)
    f_small = load_font(FONT_REGULAR, 13)

    draw.text((56, 38), "material-colors 动态种子色板", font=f_title, fill=(242, 247, 250))
    draw.text(
        (56, 82),
        "同一份 .ffcpack 模板切换种子色即可实时重构浅 / 深色语义色阶，红色警示色保持不变",
        font=f_sub,
        fill=(162, 178, 192),
    )

    themes = [
        ("极光绿（默认）", "#059669", (5, 150, 105)),
        ("钴海蓝", "#2563EB", (37, 99, 235)),
        ("玫瑰粉", "#DB2777", (219, 39, 119)),
        ("琥珀橙", "#D97706", (217, 119, 6)),
    ]
    kinds = ["normal", "pointer", "progress", "wait", "not-allowed"]

    cw, ch = 568, 220
    positions = [(56, 130), (656, 130), (56, 370), (656, 370)]

    for (label, hex_code, seed), (x, y) in zip(themes, positions):
        tok_l = resolve_palette_tokens(seed, "light")
        tok_d = resolve_palette_tokens(seed, "dark")

        draw.rounded_rectangle([x, y, x + cw, y + ch], radius=22, fill=(20, 29, 40, 230), outline=(seed[0], seed[1], seed[2], 95), width=2)

        # Header
        draw.ellipse([x + 22, y + 20, x + 42, y + 40], fill=seed)
        draw.text((x + 52, y + 17), label, font=f_card, fill=(240, 246, 250))
        draw.text((x + 230, y + 21), hex_code, font=f_mono, fill=tok_d["accent"])

        # Tonal swatch strip
        swatches = [tok_l["accent"], tok_l["accent_1"], tok_l["accent_2"], tok_l["accent_3"], tok_l["outline"], tok_l["danger"]]
        sx = x + cw - 22 - len(swatches) * 26
        for i, sw in enumerate(swatches):
            draw.rounded_rectangle([sx + i * 26, y + 20, sx + i * 26 + 20, y + 40], radius=5, fill=sw)

        # Light & Dark preview strips
        lx1, ly1, lw, lh = x + 20, y + 58, 258, 128
        dx1 = lx1 + lw + 12
        draw.rounded_rectangle([lx1, ly1, lx1 + lw, ly1 + lh], radius=14, fill=(244, 248, 247))
        draw.rounded_rectangle([dx1, ly1, dx1 + lw, ly1 + lh], radius=14, fill=(17, 25, 34), outline=(255, 255, 255, 22), width=1)

        draw.text((lx1 + 12, ly1 + 8), "LIGHT", font=f_small, fill=(92, 108, 118))
        draw.text((dx1 + 12, ly1 + 8), "DARK", font=f_small, fill=(148, 166, 182))

        for i, kind in enumerate(kinds):
            sl = render_cursor_rgba(pack["cursors"]["light"][kind], tok_l, size_px=54, time_sec=0.32)
            sd = render_cursor_rgba(pack["cursors"]["dark"][kind], tok_d, size_px=54, time_sec=0.32)
            px = lx1 + 6 + i * 49
            py = ly1 + 48
            paste_with_shadow(bg, sl, (px, py), blur=4, alpha=0.18, offset=(0, 3))
            paste_with_shadow(bg, sd, (dx1 + 6 + i * 49, py), blur=4, alpha=0.30, offset=(0, 3))

        draw.text((x + 22, y + 193), "outline / accent / accent_1~3 随种子色联动 · danger 警示红固定", font=f_small, fill=(138, 156, 172))

    out_path = OUT_DIR / "palette-showcase.png"
    bg.convert("RGB").save(out_path, optimize=True)
    print(f"wrote {out_path} ({out_path.stat().st_size} bytes)")


def generate_motion_morph_gif(pack: dict[str, Any]) -> None:
    W, H = 960, 420
    seed = (5, 150, 105)
    tok = resolve_palette_tokens(seed, "dark")
    tok_l = resolve_palette_tokens(seed, "light")

    f_title = load_font(FONT_SEMIBOLD, 22)
    f_card = load_font(FONT_SEMIBOLD, 17)
    f_small = load_font(FONT_REGULAR, 13)

    base_bg = make_gradient_bg(W, H, (245, 249, 247), (238, 245, 242), (0.5, 0.5), seed, 0.04)
    d0 = _ScaledDraw(base_bg)
    d0.text((34, 24), "Filide-Fluctus-Cursor 动态演示", font=f_title, fill=(22, 34, 30))
    d0.text((640, 30), "PathMorph · 流光扫掠 · 惯性拖拽与滚轮旋转", font=f_small, fill=(5, 120, 87))

    panels = [
        (34, 74, 286, 312, "PathMorph 轮廓变形", "均匀弧长重采样平滑过渡"),
        (337, 74, 286, 312, "Wait / Progress 流光", "实时 dasharray 扫掠动画"),
        (640, 74, 286, 312, "惯性拖拽 + 滚轮旋转", "锚定热点与叠加式旋转"),
    ]
    for px, py, pw, ph, title, sub in panels:
        d0.rounded_rectangle([px, py, px + pw, py + ph], radius=22, fill=(255, 255, 255, 250), outline=(214, 228, 224, 255), width=1)
        d0.text((px + 20, py + 18), title, font=f_card, fill=(24, 36, 32))
        d0.text((px + 20, py + 44), sub, font=f_small, fill=(96, 114, 108))
        d0.rounded_rectangle([px + 18, py + 76, px + pw - 18, py + ph - 20], radius=16, fill=(242, 247, 246))

    seq = ["normal", "pointer", "text", "move", "nwse-resize", "normal"]
    n_frames = 75  # 5 transitions x 15 frames
    frames: list[Image.Image] = []

    for fi in range(n_frames):
        frame = base_bg.copy()
        d = _ScaledDraw(frame)

        # Panel 1: PathMorph
        seg_f = (fi / n_frames) * (len(seq) - 1)
        seg = min(len(seq) - 2, int(seg_f))
        local_t = seg_f - seg
        cur_a = pack["cursors"]["light"][seq[seg]]
        cur_b = pack["cursors"]["light"][seq[seg + 1]]
        morph_sprite = render_morph_frame(cur_a, cur_b, tok_l, local_t, size_px=154)
        paste_with_shadow(frame, morph_sprite, (34 + (286 - 154) // 2, 74 + 76 + (216 - 154) // 2), blur=8, alpha=0.22, offset=(0, 5))

        # Status dot text under morph
        d.text((34 + 24, 344), f"{seq[seg]}  →  {seq[seg + 1]}", font=f_small, fill=(52, 118, 96))

        # Panel 2: Wait + Progress dash sweep (exact 2 full cycles per GIF loop -> seamless)
        loop_u = fi / n_frames
        wait_period = float(pack["cursors"]["light"]["wait"]["shapes"][2]["dash"]["period_sec"])
        prog_period = float(pack["cursors"]["light"]["progress"]["shapes"][2]["dash"]["period_sec"])
        wait_sp = render_cursor_rgba(pack["cursors"]["light"]["wait"], tok_l, size_px=108, time_sec=loop_u * wait_period * 2.0, kind="wait")
        prog_sp = render_cursor_rgba(pack["cursors"]["light"]["progress"], tok_l, size_px=112, time_sec=loop_u * prog_period * 2.0, kind="progress")
        paste_with_shadow(frame, wait_sp, (337 + 26, 74 + 128), blur=6, alpha=0.18, offset=(0, 4))
        paste_with_shadow(frame, prog_sp, (337 + 146, 74 + 126), blur=6, alpha=0.18, offset=(0, 4))
        d.text((337 + 58, 344), "wait", font=f_small, fill=(84, 102, 114))
        d.text((337 + 178, 344), "progress", font=f_small, fill=(84, 102, 114))

        # Panel 3: Anchored drag + scroll spinner + click pulse
        phase = (fi / n_frames) * math.tau
        ox = math.sin(phase) * 44.0
        oy = math.sin(phase * 2.0) * 22.0
        vx = math.cos(phase) * 44.0
        vy = math.cos(phase * 2.0) * 44.0
        drag_x = -vx * 0.10
        drag_y = -vy * 0.10
        spin_env = 0.5 - 0.5 * math.cos(phase)
        spin_deg = math.sin(phase) * 30.0 * spin_env

        cx_p = 640 + 143 + ox
        cy_p = 74 + 184 + oy
        # Subtle click ripple ring twice per loop
        pulse = ((fi / n_frames) * 2.0) % 1.0
        if pulse < 0.45:
            rr = int(10 + pulse * 68)
            al = int((1.0 - pulse / 0.45) * 150)
            d.ellipse([cx_p - rr - 14, cy_p - rr - 16, cx_p + rr - 14, cy_p + rr - 16], outline=(5, 150, 105, al), width=3)

        sc_mul = 0.88 if pulse < 0.12 else 1.0
        sp_move = render_cursor_rgba(
            pack["cursors"]["light"]["normal"],
            tok_l,
            size_px=112,
            angle_deg=spin_deg,
            scale_mul=sc_mul,
            drag_offset=(drag_x, drag_y),
        )
        paste_with_shadow(frame, sp_move, (int(cx_p - 56), int(cy_p - 56)), blur=7, alpha=0.22, offset=(0, 5))
        d.text((640 + 24, 344), "锚定拖拽 · 滚轮旋转 · 点击弹跳", font=f_small, fill=(84, 102, 114))

        frames.append(frame.convert("P", palette=Image.ADAPTIVE, colors=128))

    out_path = OUT_DIR / "motion-morph-demo.gif"
    frames[0].save(
        out_path,
        save_all=True,
        append_images=frames[1:],
        duration=40,
        loop=0,
        optimize=True,
    )
    print(f"wrote {out_path} ({out_path.stat().st_size} bytes)")


def generate_seed_cycle_gif(pack: dict[str, Any]) -> None:
    W, H = 960, 320
    f_title = load_font(FONT_SEMIBOLD, 22)
    f_mono = load_font(FONT_SEMIBOLD, 17)
    f_small = load_font(FONT_REGULAR, 13)

    anchors: list[Rgb] = [
        (5, 150, 105),   # Emerald
        (37, 99, 235),   # Cobalt
        (124, 58, 237),  # Violet
        (219, 39, 119),  # Rose
        (217, 119, 6),   # Amber
    ]
    kinds = ["normal", "pointer", "progress", "wait", "not-allowed"]
    n_frames = 60
    frames: list[Image.Image] = []

    for fi in range(n_frames):
        pos = (fi / n_frames) * len(anchors)
        i0 = int(pos) % len(anchors)
        i1 = (i0 + 1) % len(anchors)
        frac = pos - int(pos)
        u = frac * frac * (3.0 - 2.0 * frac)
        seed = lerp_rgb(anchors[i0], anchors[i1], u)
        hex_str = f"#{seed[0]:02X}{seed[1]:02X}{seed[2]:02X}"

        tok_l = resolve_palette_tokens(seed, "light")
        tok_d = resolve_palette_tokens(seed, "dark")

        bg = make_gradient_bg(W, H, (245, 249, 247), (238, 245, 242), (0.5, 0.52), seed, 0.04)
        d = _ScaledDraw(bg)

        d.text((34, 24), "实时种子色切换 · .ffcpack + material-colors", font=f_title, fill=(22, 34, 30))

        # Live seed badge
        bx = 788
        d.rounded_rectangle([bx, 22, bx + 138, 54], radius=16, fill=(255, 255, 255, 240), outline=(seed[0], seed[1], seed[2], 200), width=2)
        d.ellipse([bx + 12, 30, bx + 28, 46], fill=seed)
        d.text((bx + 36, 28), hex_str, font=f_mono, fill=(24, 36, 32))

        # Light & Dark cards
        d.rounded_rectangle([34, 76, 468, 254], radius=20, fill=(255, 255, 255), outline=(214, 228, 224), width=1)
        d.rounded_rectangle([492, 76, 926, 254], radius=20, fill=(18, 26, 35), outline=(255, 255, 255, 26), width=1)
        d.text((54, 92), "浅色主题 Light", font=f_small, fill=(84, 102, 114))
        d.text((512, 92), "深色主题 Dark", font=f_small, fill=(154, 174, 190))

        loop_u = fi / n_frames
        for idx, kind in enumerate(kinds):
            if kind == "wait":
                t_sec = loop_u * float(pack["cursors"]["light"]["wait"]["shapes"][2]["dash"]["period_sec"]) * 2.0
            elif kind == "progress":
                t_sec = loop_u * float(pack["cursors"]["light"]["progress"]["shapes"][2]["dash"]["period_sec"]) * 2.0
            else:
                t_sec = 0.0
            sl = render_cursor_rgba(pack["cursors"]["light"][kind], tok_l, size_px=80, time_sec=t_sec, kind=kind)
            sd = render_cursor_rgba(pack["cursors"]["dark"][kind], tok_d, size_px=80, time_sec=t_sec, kind=kind)
            px_l = 42 + idx * 84
            px_d = 500 + idx * 84
            paste_with_shadow(bg, sl, (px_l, 134), blur=5, alpha=0.18, offset=(0, 4))
            paste_with_shadow(bg, sd, (px_d, 134), blur=5, alpha=0.30, offset=(0, 4))

        # Bottom tonal bar
        swatches = [tok_l["accent"], tok_l["accent_1"], tok_l["accent_2"], tok_l["accent_3"], tok_l["outline"], tok_l["danger"]]
        labels = ["accent", "tone 70", "tone 85", "tone 93", "outline", "danger (固定)"]
        sx = 34
        for sw, lb in zip(swatches, labels):
            d.rounded_rectangle([sx, 274, sx + 28, 294], radius=6, fill=sw)
            d.text((sx + 36, 276), lb, font=f_small, fill=(78, 96, 90))
            sx += 150

        frames.append(bg.convert("P", palette=Image.ADAPTIVE, colors=128))

    out_path = OUT_DIR / "seed-cycle-demo.gif"
    frames[0].save(
        out_path,
        save_all=True,
        append_images=frames[1:],
        duration=48,
        loop=0,
        optimize=True,
    )
    print(f"wrote {out_path} ({out_path.stat().st_size} bytes)")




def render_cursor_custom(
    cursor: dict[str, Any],
    tokens: dict[str, Rgb],
    size_px: int = 128,
    point_fn=None,
    stroke_override: Rgb | None = None,
    fill_override: Rgb | None = None,
    alpha_mul: float = 1.0,
    dash_override: list[float] | None = None,
) -> Image.Image:
    sz = _sc(size_px)
    surf = cairo.ImageSurface(cairo.FORMAT_ARGB32, sz, sz)
    ctx = cairo.Context(surf)
    ctx.set_antialias(cairo.ANTIALIAS_BEST)

    base_scale = sz / 38.0
    ctx.translate(sz * 0.5, sz * 0.5)
    ctx.scale(base_scale, base_scale)
    ctx.translate(-16.0, -16.0)

    for sh in cursor.get("shapes", []):
        op_val = float(sh.get("opacity", 1.0)) * alpha_mul
        if op_val <= 0.005:
            continue
        cmds = sh.get("cmds", [])
        fill_rgb = fill_override if fill_override is not None else resolve_color(sh.get("fill"), tokens)
        stroke_rgb = stroke_override if stroke_override is not None else resolve_color(sh.get("stroke"), tokens)
        sw = float(sh.get("stroke_width", 0.0))

        ctx.new_path()
        trace_cmds(ctx, cmds, deform_fn=point_fn)
        if fill_rgb is not None and dash_override is None:
            ctx.set_source_rgba(fill_rgb[0] / 255.0, fill_rgb[1] / 255.0, fill_rgb[2] / 255.0, op_val)
            if stroke_rgb is not None and sw > 0.0:
                ctx.fill_preserve()
            else:
                ctx.fill()

        if stroke_rgb is not None and sw > 0.0:
            ctx.set_source_rgba(
                stroke_rgb[0] / 255.0, stroke_rgb[1] / 255.0, stroke_rgb[2] / 255.0, op_val
            )
            ctx.set_line_width(sw if dash_override is None else 1.45)
            ctx.set_line_cap(cairo.LINE_CAP_ROUND)
            ctx.set_line_join(cairo.LINE_JOIN_ROUND)
            ctx.set_dash(dash_override if dash_override is not None else [])
            ctx.stroke()

    return cairo_surface_to_pil(surf)


def curve_sample(name: str, u: float) -> float:
    u = max(0.0, min(1.0, u))
    if name == "线性":
        return u
    if name == "EaseOut":
        return 1.0 - (1.0 - u) ** 3
    if name == "EaseInOut":
        return 3 * u * u - 2 * u * u * u
    if name == "清脆弹簧":
        return 1.0 - math.exp(-6.5 * u) * math.cos(8.0 * u)
    # Q 弹过冲
    return 1.0 - math.exp(-4.8 * u) * math.cos(10.5 * u)


def generate_click_demo_gif(pack: dict[str, Any]) -> None:
    W, H = 960, 440
    seed = (5, 150, 105)
    tok_l = resolve_palette_tokens(seed, "light")
    accent = (52, 211, 153)

    base_bg = make_gradient_bg(W, H, (245, 249, 247), (238, 245, 242), (0.5, 0.28), seed, 0.04)
    overlay = _new_rgba(W, H)
    d0 = _ScaledDraw(overlay)

    f_title = load_font(FONT_SEMIBOLD, 24)
    f_sub = load_font(FONT_REGULAR, 14)
    f_card = load_font(FONT_SEMIBOLD, 16)
    f_tag = load_font(FONT_SEMIBOLD, 11)
    f_small = load_font(FONT_REGULAR, 12)

    d0.text((34, 24), "左 / 中 / 右三键独立点击动效", font=f_title, fill=(22, 34, 30))
    d0.text((34, 58), "虚线为静止轮廓，实时演示按压形变与 5 种响应曲线进度", font=f_sub, fill=(92, 112, 106))

    cur = pack["cursors"]["light"]["normal"]
    hx, hy = cur.get("hotspot", [10.0, 7.0])
    cx, cy = 15.2, 15.2
    ax_len = math.hypot(cx - hx, cy - hy)
    ax, ay = (cx - hx) / ax_len, (cy - hy) / ax_len
    nx, ny = -ay, ax

    def make_press_fn(kind: str, amount: float):
        def fn(x: float, y: float) -> tuple[float, float]:
            if kind == "axial":
                rx, ry = x - hx, y - hy
                along = rx * ax + ry * ay
                across = rx * nx + ry * ny
                along2 = along * (1.0 - 0.24 * amount)
                across2 = across * (1.0 + 0.14 * amount)
                return hx + along2 * ax + across2 * nx, hy + along2 * ay + across2 * ny
            if kind == "shrink":
                sc = 1.0 - 0.24 * amount
                return cx + (x - cx) * sc, cy + (y - cy) * sc
            if kind == "squeeze":
                rx, ry = x - hx, y - hy
                along = rx * ax + ry * ay
                across = rx * nx + ry * ny
                along2 = along * (1.0 + 0.09 * amount)
                across2 = across * (1.0 - 0.28 * amount)
                return hx + along2 * ax + across2 * nx, hy + along2 * ay + across2 * ny
            # twist
            ang = math.radians(-20.0 * amount)
            ca, sa = math.cos(ang), math.sin(ang)
            sc = 1.0 - 0.10 * amount
            rx, ry = (x - hx) * sc, (y - hy) * sc
            return hx + rx * ca - ry * sa, hy + rx * sa + ry * ca
        return fn

    cards = [
        ("轴向按压", "左键默认 · 沿中轴轻压", "axial", "LEFT", "清脆弹簧"),
        ("中心收缩", "中键推荐 · 均匀向心收紧", "shrink", "MIDDLE", "EaseOut"),
        ("侧翼内收", "右键推荐 · 法向轻巧挤压", "squeeze", "RIGHT", "EaseInOut"),
        ("轻旋点按", "可选动效 · 绕热点微旋", "twist", "CUSTOM", "Q 弹过冲"),
    ]

    cw, ch = 212, 224
    gap = 15
    sx, sy = 34, 92

    for idx, (title, desc, _, badge, _) in enumerate(cards):
        x = sx + idx * (cw + gap)
        y = sy
        d0.rounded_rectangle([x, y, x + cw, y + ch], radius=18, fill=(255, 255, 255, 250), outline=(214, 228, 224, 255), width=1)
        d0.rounded_rectangle([x + 14, y + 14, x + cw - 14, y + 150], radius=14, fill=(244, 248, 247, 250))
        draw_pill(
            d0,
            x + 22,
            y + 22,
            badge,
            f_tag,
            bg=(224, 244, 237, 245),
            fg=(5, 120, 87),
            border=(5, 150, 105, 120),
            pad_x=9,
            pad_y=3,
        )
        d0.text((x + 16, y + 162), title, font=f_card, fill=(24, 36, 32))
        d0.text((x + 16, y + 188), desc, font=f_small, fill=(96, 114, 108))

    # Bottom strip: 5 live response curves
    by, bw, bh = 332, 892, 88
    d0.rounded_rectangle([34, by, 34 + bw, by + bh], radius=16, fill=(255, 255, 255, 248), outline=(214, 228, 224, 255), width=1)

    curve_names = ["线性", "EaseOut", "EaseInOut", "清脆弹簧", "Q 弹过冲"]
    plot_w, plot_h, plot_gap = 152, 42, 21
    for i, cname in enumerate(curve_names):
        px = 56 + i * (plot_w + plot_gap)
        py = by + 16
        d0.rounded_rectangle([px, py, px + plot_w, py + plot_h], radius=8, fill=(243, 248, 246, 255), outline=(218, 230, 226, 255), width=1)
        d0.line([(px + 8, py + plot_h - 10), (px + plot_w - 8, py + plot_h - 10)], fill=(198, 212, 208, 255), width=1)
        pts = []
        for st in range(36):
            u = st / 35.0
            v = curve_sample(cname, u)
            gx = px + 8 + u * (plot_w - 16)
            gy = py + plot_h - 10 - max(-0.15, min(1.20, v)) * (plot_h - 20)
            pts.append((gx, gy))
        d0.line(pts, fill=(5, 150, 105, 235), width=2)
        d0.text((px + 4, py + plot_h + 6), cname, font=f_tag, fill=(72, 92, 86))

    base_bg = Image.alpha_composite(base_bg, overlay)

    # Pre-render static dashed ghost once
    sp_size = 118
    ghost = render_cursor_custom(
        cur,
        tok_l,
        size_px=sp_size,
        stroke_override=(5, 150, 105),
        alpha_mul=0.52,
        dash_override=[2.2, 2.2],
    )

    n_frames = 56
    frames: list[Image.Image] = []
    for fi in range(n_frames):
        phase = fi / n_frames
        # Click cycle: 0..0.10 rest -> 0.10..0.42 press -> 0.42..0.58 hold -> 0.58..0.92 release -> 0.92..1.0 rest
        if phase < 0.08:
            u_curve = 0.0
            pressing = False
        elif phase < 0.44:
            u_curve = (phase - 0.08) / 0.36
            pressing = True
        elif phase < 0.58:
            u_curve = 1.0
            pressing = False
        elif phase < 0.92:
            u_curve = 1.0 - (phase - 0.58) / 0.34
            pressing = False
        else:
            u_curve = 0.0
            pressing = False

        frame = base_bg.copy()
        df = _ScaledDraw(frame)

        for idx, (_, _, kind, _, cname) in enumerate(cards):
            x = sx + idx * (cw + gap)
            y = sy
            gx = x + (cw - sp_size) // 2 + 6
            gy = y + 14 + (136 - sp_size) // 2 + 5

            amt = curve_sample(cname, u_curve)
            # Soft ripple ring on press down
            if pressing and 0.02 < u_curve < 0.85:
                rr = int(12 + u_curve * 42)
                al = int((1.0 - u_curve / 0.85) * 145)
                rcx = gx + sp_size // 2 - 12
                rcy = gy + sp_size // 2 - 16
                df.ellipse([rcx - rr, rcy - rr, rcx + rr, rcy + rr], outline=(5, 150, 105, al), width=2)

            pressed = render_cursor_custom(
                cur,
                tok_l,
                size_px=sp_size,
                point_fn=make_press_fn(kind, amt),
            )
            paste_with_shadow(frame, pressed, (gx, gy), blur=5, alpha=0.20, offset=(0, 3))
            frame.alpha_composite(ghost, (_sc(gx), _sc(gy)))

        # Live dot riding all 5 response curves
        for i, cname in enumerate(curve_names):
            px = 56 + i * (plot_w + plot_gap)
            py = by + 16
            v = curve_sample(cname, u_curve)
            dx_p = px + 8 + u_curve * (plot_w - 16)
            dy_p = py + plot_h - 10 - max(-0.15, min(1.20, v)) * (plot_h - 20)
            df.ellipse([dx_p - 4.5, dy_p - 4.5, dx_p + 4.5, dy_p + 4.5], fill=(5, 150, 105), outline=(255, 255, 255), width=1)

        frames.append(frame.convert("P", palette=Image.ADAPTIVE, colors=128))

    out_path = OUT_DIR / "click-animation-demo.gif"
    frames[0].save(
        out_path,
        save_all=True,
        append_images=frames[1:],
        duration=40,
        loop=0,
        optimize=True,
    )
    print(f"wrote {out_path} ({out_path.stat().st_size} bytes)")

def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    pack = load_pack()
    generate_hero_banner(pack)
    generate_motion_morph_gif(pack)
    generate_click_demo_gif(pack)
    generate_seed_cycle_gif(pack)
    print("ALL_PROMO_ASSETS_READY")


if __name__ == "__main__":
    main()
