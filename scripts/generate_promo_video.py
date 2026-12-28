#!/usr/bin/env python3
"""Generate the polished 51.5s 1280x720@30fps promo video (v4) for
Filide-Fluctus-Cursor using 100% real repo assets and exact app math:
  - True vector/FreeType camera zoom in Scene 1 (razor-sharp at 3.95x)
  - Clean title card without circular badge under the cursor emblem
  - Exact TransitionAnimator & rig_renderer.rs vertex formulas for transitions & clicks
  - Live mini cursor application preview inside each response-curve card
  - Gently floating cursors in the HCT/MD3 theme showcase
  - Real 256x256 assets/ffcpack-file-icon.ico dragged into the import dropzone
  - Tilted-axis planetary ring orbit (true back/front z-order) in Scene 9
"""

from __future__ import annotations

import math
import re
import subprocess
import sys
import wave
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
sys.path.insert(0, str(SCRIPT_DIR))

import generate_promo_assets as gpa  # noqa: E402

W, H = 1280, 720
FPS = 30
DURATION = 63.0
TOTAL_FRAMES = int(round(DURATION * FPS))
SAMPLE_RATE = 44100

INTERMEDIATE_DIR = Path(
    "/working_dir/c_2a7398aef04f643a/artifacts/file_generation/ttl=63d/intermediate"
)
OUTPUT_DIR = Path(
    "/working_dir/c_2a7398aef04f643a/artifacts/file_generation/ttl=63d/output"
)
OUT_MP4 = OUTPUT_DIR / "Filide-Fluctus-Cursor-promo-v2.0.0.mp4"
OUT_WAV = INTERMEDIATE_DIR / "promo_v7_audio.wav"
OUT_CONTACT = INTERMEDIATE_DIR / "promo_v7_contact_sheet.png"

AURORA_SEED = (46, 169, 140)
SEED_SWATCHES = [
    ("翡翠绿", (46, 169, 140)),
    ("雾暮蓝", (45, 123, 229)),
    ("薰衣草紫", (139, 92, 246)),
    ("玫瑰粉", (224, 82, 120)),
]

ALL_30_KINDS = [
    "normal", "pointer", "text", "progress", "wait", "help", "not-allowed", "crosshair", "move", "ew-resize",
    "ns-resize", "nwse-resize", "nesw-resize", "alternate", "pen", "location", "person", "grab", "grabbing", "copy",
    "alias", "context-menu", "vertical-text", "cell", "zoom-in", "zoom-out", "col-resize", "row-resize", "all-scroll", "right-ptr",
]

SONNET_18 = [
    "Shall I compare thee to a summer’s day?",
    "Thou art more lovely and more temperate:",
    "Rough winds do shake the darling buds of May,",
    "And summer’s lease hath all too short a date:",
    "Sometime too hot the eye of heaven shines,",
    "And often is his gold complexion dimm’d;",
    "And every fair from fair sometime declines,",
    "By chance or nature’s changing course untrimm’d;",
    "But thy eternal summer shall not fade,",
    "Nor lose possession of that fair thou ow’st;",
    "Nor shall death brag thou wander’st in his shade,",
    "When in eternal lines to time thou grow’st:",
    "So long as men can breathe or eyes can see,",
    "So long lives this, and this gives life to thee.",
]


def clamp(x: float, lo: float, hi: float) -> float:
    return max(lo, min(hi, x))


def clamp01(x: float) -> float:
    return clamp(x, 0.0, 1.0)


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def ease_out_cubic(t: float) -> float:
    t = clamp01(t)
    return 1.0 - (1.0 - t) ** 3


def ease_in_out_quad(t: float) -> float:
    t = clamp01(t)
    return 2.0 * t * t if t < 0.5 else 1.0 - ((-2.0 * t + 2.0) ** 2) / 2.0


def ease_in_out_cubic(t: float) -> float:
    t = clamp01(t)
    return 4.0 * t * t * t if t < 0.5 else 1.0 - ((-2.0 * t + 2.0) ** 3) / 2.0


def ease_out_back(t: float, s: float = 1.65) -> float:
    t = clamp01(t) - 1.0
    return 1.0 + (s + 1.0) * (t**3) + s * (t**2)


def ease_spring_snappy(t: float) -> float:
    t = clamp01(t)
    if t in (0.0, 1.0):
        return t
    return 1.0 - math.exp(-9.5 * t) * math.cos(8.0 * t)


def ease_spring_bouncy(t: float) -> float:
    t = clamp01(t)
    if t in (0.0, 1.0):
        return t
    return 1.0 - math.exp(-5.4 * t) * math.cos(12.5 * t)


def load_builtin_fingerprints() -> dict[str, tuple[list[int], list[int]]]:
    txt = (ROOT / "crates/cursor-platform-win/src/cursor_mappings.rs").read_text(
        encoding="utf-8"
    )
    pattern = re.compile(
        r'label:\s*"([^"]+)".*?silhouette:\s*\[([^\]]+)\].*?luma_mask:\s*\[([^\]]+)\]',
        re.S,
    )
    out: dict[str, tuple[list[int], list[int]]] = {}
    for label, sil_s, lum_s in pattern.findall(txt):
        sil = [int(x, 16) for x in re.findall(r"0x[0-9a-fA-F]+", sil_s)]
        lum = [int(x, 16) for x in re.findall(r"0x[0-9a-fA-F]+", lum_s)]
        if len(sil) == 16 and len(lum) == 16:
            out[label] = (sil, lum)
    return out


def cursor_rig_basis(cursor: dict[str, Any]) -> tuple[tuple[float, float], tuple[float, float], tuple[float, float]]:
    """Extracts (hotspot, center, unit_axis) matching cursor-core CursorRig."""
    hx, hy = cursor.get("hotspot", [16.0, 16.0])
    c = cursor.get("center", [16.0, 16.0])
    cx, cy = float(c[0]), float(c[1])
    ax_raw = cursor.get("axis")
    if ax_raw is not None:
        ax, ay = float(ax_raw[0]), float(ax_raw[1])
    else:
        ax, ay = cx - float(hx), cy - float(hy)
    n = math.hypot(ax, ay)
    if n < 1e-4:
        ax, ay = 0.0, 1.0
    else:
        ax, ay = ax / n, ay / n
    return (float(hx), float(hy)), (cx, cy), (ax, ay)


def make_rig_point_fn(
    cursor: dict[str, Any],
    primary_press: float = 0.0,
    squeeze_press: float = 0.0,
    secondary_press: float = 0.0,
    switch_scale_xy: tuple[float, float] = (1.0, 1.0),
):
    """Exact port of `rig_renderer.rs` local-frame click & transition vertex deformation."""
    (hx, hy), (cx, cy), (ax, ay) = cursor_rig_basis(cursor)
    px, py = -ay, ax  # perp_axis

    def fn(pt_x: float, pt_y: float) -> tuple[float, float]:
        lx, ly = pt_x - hx, pt_y - hy
        along = lx * ax + ly * ay
        across = lx * px + ly * py

        # Squeeze: isotropic pinch toward hotspot
        sq = 1.0 - clamp(squeeze_press, -0.4, 1.8) * 0.16
        along *= sq
        across *= sq

        # Primary: axial squash along spine with slight perpendicular compensation
        if abs(primary_press) > 1e-4:
            pr = clamp(primary_press, -0.45, 1.8)
            along *= 1.0 - pr * 0.14
            across *= 1.0 + pr * 0.04

        # Secondary: subtle wing tuck on the positive perpendicular side
        if abs(secondary_press) > 1e-4:
            sr = clamp(secondary_press, -0.45, 1.8)
            if across > 0.0:
                across *= 1.0 - sr * 0.22
            along *= 1.0 - sr * 0.05

        ox = hx + ax * along + px * across
        oy = hy + ay * along + py * across

        # Anisotropic squash/stretch around visual center during cursor switching
        sx, sy = switch_scale_xy
        if abs(sx - 1.0) > 1e-4 or abs(sy - 1.0) > 1e-4:
            rx, ry = ox - cx, oy - cy
            a = (rx * ax + ry * ay) * sx
            b = (rx * px + ry * py) * sy
            ox = cx + ax * a + px * b
            oy = cy + ay * a + py * b
        return ox, oy

    return fn


_BG_CACHE: dict[tuple[str, tuple[int, int, int], int, int], Image.Image] = {}


def make_soft_bg(
    tokens: dict[str, gpa.Rgb],
    theme: str = "light",
    glow_pos: tuple[float, float] = (0.55, 0.35),
    glow_alpha: float = 0.16,
) -> Image.Image:
    accent = tokens["accent"]
    key = (theme, (accent[0] // 4, accent[1] // 4, accent[2] // 4), int(glow_pos[0] * 20), int(glow_pos[1] * 20))
    if key in _BG_CACHE:
        return _BG_CACHE[key].copy()

    if theme == "dark":
        c_tl, c_br = (17, 21, 23), (24, 30, 32)
        dot_color = (42, 50, 52, 255)
    else:
        c_tl, c_br = (248, 250, 249), (236, 244, 241)
        dot_color = (221, 229, 226, 255)

    yg, xg = np.mgrid[0:H, 0:W].astype(np.float32)
    nx, ny = xg / W, yg / H
    grad = np.clip(nx * 0.5 + ny * 0.6, 0.0, 1.0)
    rgb = np.zeros((H, W, 3), dtype=np.float32)
    for c in range(3):
        rgb[:, :, c] = c_tl[c] * (1.0 - grad) + c_br[c] * grad

    gx, gy = glow_pos
    dist2 = ((nx - gx) * 1.1) ** 2 + ((ny - gy) * 0.88) ** 2
    glow = np.exp(-dist2 / 0.18) * glow_alpha
    for c in range(3):
        rgb[:, :, c] = rgb[:, :, c] * (1.0 - glow) + accent[c] * glow

    img = Image.fromarray(np.clip(rgb, 0, 255).astype(np.uint8), mode="RGB").convert("RGBA")
    d = ImageDraw.Draw(img)
    for y in range(20, H, 36):
        for x in range(20, W, 36):
            d.ellipse((x - 1.2, y - 1.2, x + 1.2, y + 1.2), fill=dot_color)
    if len(_BG_CACHE) < 60:
        _BG_CACHE[key] = img.copy()
    return img


def draw_card(
    img: Image.Image,
    box: tuple[float, float, float, float],
    radius: float,
    fill: tuple[int, int, int, int],
    outline: tuple[int, int, int, int] | None = None,
    width: int = 2,
    shadow_alpha: int = 24,
) -> None:
    x0, y0, x1, y1 = box
    if shadow_alpha > 0:
        pad = 22
        sw, sh = max(1, int(x1 - x0) + pad * 2), max(1, int(y1 - y0) + pad * 2)
        sm = Image.new("RGBA", (sw, sh), (0, 0, 0, 0))
        ImageDraw.Draw(sm).rounded_rectangle(
            (pad, pad + 7, sw - pad, sh - pad + 7),
            radius=radius,
            fill=(16, 30, 26, shadow_alpha),
        )
        sm = sm.filter(ImageFilter.GaussianBlur(11))
        img.alpha_composite(sm, (int(x0) - pad, int(y0) - pad))
    ImageDraw.Draw(img).rounded_rectangle(box, radius=radius, fill=fill, outline=outline, width=width)


def draw_text_c(
    d: ImageDraw.ImageDraw,
    cx: float,
    cy: float,
    text: str,
    font: Any,
    fill: tuple[int, int, int, int],
) -> None:
    bb = d.textbbox((0, 0), text, font=font)
    d.text((cx - (bb[0] + bb[2]) * 0.5, cy - (bb[1] + bb[3]) * 0.5), text, font=font, fill=fill)


def draw_pill_c(
    d: ImageDraw.ImageDraw,
    cx: float,
    cy: float,
    text: str,
    font: Any,
    bg: tuple[int, int, int, int],
    fg: gpa.Rgb,
    outline: tuple[int, int, int, int] | None = None,
    pad_x: float = 16,
    pad_y: float = 7,
    scale: float = 1.0,
) -> None:
    bb = d.textbbox((0, 0), text, font=font)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    hw, hh = (tw * 0.5 + pad_x) * scale, (th * 0.5 + pad_y) * scale
    d.rounded_rectangle((cx - hw, cy - hh, cx + hw, cy + hh), radius=hh, fill=bg, outline=outline, width=2)
    draw_text_c(d, cx, cy, text, font, fg + (255,))


def paste_sprite(
    base: Image.Image,
    sprite: Image.Image,
    cx: float,
    cy: float,
    scale_x: float = 1.0,
    scale_y: float = 1.0,
    shadow_alpha: float = 0.24,
    shadow_offset: tuple[int, int] = (0, 6),
) -> None:
    if abs(scale_x - 1.0) > 1e-3 or abs(scale_y - 1.0) > 1e-3:
        nw = max(4, int(round(sprite.width * scale_x)))
        nh = max(4, int(round(sprite.height * scale_y)))
        sprite = sprite.resize((nw, nh), Image.Resampling.LANCZOS)
    px = int(round(cx - sprite.width * 0.5))
    py = int(round(cy - sprite.height * 0.5))
    if shadow_alpha > 0:
        a = sprite.getchannel("A")
        sh = Image.new("RGBA", sprite.size, (12, 24, 20, 0))
        sh.putalpha(a.point(lambda p: int(p * shadow_alpha)))
        sh = sh.filter(ImageFilter.GaussianBlur(6))
        base.alpha_composite(sh, (px + shadow_offset[0], py + shadow_offset[1]))
    base.alpha_composite(sprite, (px, py))


_SPRITE_CACHE: dict[tuple[str, str, int, tuple[int, int, int]], Image.Image] = {}


def cached_static_cursor(
    pack: dict[str, Any],
    tokens: dict[str, gpa.Rgb],
    kind: str,
    theme: str = "light",
    size_px: int = 112,
) -> Image.Image:
    accent = tokens["accent"]
    key = (theme, kind, size_px, accent)
    sp = _SPRITE_CACHE.get(key)
    if sp is None:
        sp = gpa.render_cursor_rgba(pack["cursors"][theme][kind], tokens, size_px=size_px, kind=kind)
        if len(_SPRITE_CACHE) < 400:
            _SPRITE_CACHE[key] = sp
    return sp


def draw_header(
    img: Image.Image,
    accent: gpa.Rgb,
    kicker: str,
    title: str,
    fonts: dict[str, Any],
    theme: str = "light",
) -> None:
    d = ImageDraw.Draw(img)
    title_col = (242, 248, 246, 255) if theme == "dark" else (24, 36, 32, 255)
    draw_text_c(d, W * 0.5, 58, kicker, fonts["small_sb"], accent + (255,))
    draw_text_c(d, W * 0.5, 108, title, fonts["h2"], title_col)


# ---- Scene 1: Jitter-Free 4x Master Sonnet Zoom + Separated Page/Cursor Animation (0.0 - 8.5s) ----

SCROLL_FLICKS: list[tuple[float, float, float]] = []
_tf = 2.0
for _i in range(8):
    _dur = 0.25 if _i < 7 else 0.30
    _gap = 0.14 if _i % 4 != 3 else 0.20
    SCROLL_FLICKS.append((_tf, _tf + _dur, 90.0))
    _tf += _dur + _gap
SCROLL_END_T = _tf

_SONNET_MASTER: Image.Image | None = None
_SONNET_MASTER_SCALE = 4


def get_sonnet_master() -> Image.Image:
    """Renders the Sonnet 18 card ONCE at 4x resolution (2640x1640) so zooming is both
    razor-sharp at 3.95x AND 100% free of FreeType integer-size rounding jitter!"""
    global _SONNET_MASTER
    if _SONNET_MASTER is not None:
        return _SONNET_MASTER
    s = _SONNET_MASTER_SCALE
    cw, ch = 660 * s, 410 * s
    card = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
    d = ImageDraw.Draw(card)
    d.rounded_rectangle(
        (0, 0, cw - 1, ch - 1), radius=24 * s,
        fill=(255, 255, 255, 255), outline=(210, 224, 220, 255), width=2 * s,
    )
    f_title = ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 19 * s)
    f_auth = ImageFont.truetype(str(gpa.FONT_REGULAR), 13 * s)
    f_poem = ImageFont.truetype(str(gpa.FONT_REGULAR), 15 * s)
    d.text((34 * s, 22 * s), "Sonnet 18", font=f_title, fill=(34, 48, 44, 255))
    d.text(((660 - 196) * s, 26 * s), "William Shakespeare", font=f_auth, fill=(132, 150, 146, 255))
    d.line((30 * s, 58 * s, (660 - 30) * s, 58 * s), fill=(226, 236, 232, 255), width=2 * s)
    for i, line in enumerate(SONNET_18):
        d.text((34 * s, (72 + i * 22.5) * s), line, font=f_poem, fill=(56, 72, 68, 255))
    _SONNET_MASTER = card
    return card


def scene1_cursor_angle(t: float) -> float:
    """Cursor wheel-spin angle only (independent from page scroll)."""
    if t < SCROLL_FLICKS[0][0]:
        return 0.0
    if t < SCROLL_END_T:
        ang = 0.0
        for s, e, dlt in SCROLL_FLICKS:
            if t >= e:
                ang += dlt
            elif t > s:
                ang += dlt * ease_out_cubic((t - s) / (e - s))
                break
        return ang
    if t < 6.45:
        u = clamp01((t - SCROLL_END_T) / (6.45 - SCROLL_END_T))
        return 720.0 * (1.0 - ease_out_back(u, 1.35))
    return 0.0


def scene1_page_scroll_norm(t: float) -> float:
    """Smooth page scroll (separated from cursor unwind spring — no page bounce!)."""
    if t < SCROLL_FLICKS[0][0]:
        return 0.0
    if t < SCROLL_END_T:
        ang = 0.0
        for s, e, dlt in SCROLL_FLICKS:
            if t >= e:
                ang += dlt
            elif t > s:
                ang += dlt * ease_out_cubic((t - s) / (e - s))
                break
        return ang / 720.0
    # Keep page calm at scrolled position while cursor unwinds and camera pulls back
    return 1.0


def scene1_zoom(t: float) -> float:
    """Smooth camera zoom pulsing in on each scroll flick, then cleanly pulling back."""
    if t < SCROLL_FLICKS[0][0]:
        return 1.0
    if t < SCROLL_END_T:
        step = 0.0
        for s, e, _ in SCROLL_FLICKS:
            if t >= e:
                step += 1.0
            elif t > s:
                step += ease_out_cubic((t - s) / (e - s))
                break
        return 1.0 + (step / len(SCROLL_FLICKS)) * 2.95
    if t < 6.45:
        u = clamp01((t - SCROLL_END_T) / (6.45 - SCROLL_END_T))
        return lerp(3.95, 1.0, ease_in_out_cubic(u))
    return 1.0


def paste_sonnet_card_zoomed(
    img: Image.Image,
    master: Image.Image,
    world_cx: float,
    world_cy: float,
    cam_x: float,
    cam_y: float,
    zoom: float,
) -> None:
    """Blits a sub-pixel smooth cropped region of the 4x master card — ZERO text jitter!"""
    s = _SONNET_MASTER_SCALE
    cw, ch = 660.0 * zoom, 410.0 * zoom
    sx = W * 0.5 + (world_cx - cam_x) * zoom
    sy = H * 0.5 + (world_cy - cam_y) * zoom
    dx0, dy0 = sx - cw * 0.5, sy - ch * 0.5
    dx1, dy1 = sx + cw * 0.5, sy + ch * 0.5

    # Intersect with screen viewport
    vx0, vy0 = max(0.0, dx0), max(0.0, dy0)
    vx1, vy1 = min(float(W), dx1), min(float(H), dy1)
    if vx1 <= vx0 + 1.0 or vy1 <= vy0 + 1.0:
        return

    # Map viewport intersection back to 4x master float coords
    mx0 = (vx0 - dx0) / zoom * s
    my0 = (vy0 - dy0) / zoom * s
    mx1 = (vx1 - dx0) / zoom * s
    my1 = (vy1 - dy0) / zoom * s
    out_w = max(1, int(round(vx1 - vx0)))
    out_h = max(1, int(round(vy1 - vy0)))
    patch = master.transform(
        (out_w, out_h),
        Image.Transform.EXTENT,
        (mx0, my0, mx1, my1),
        resample=Image.Resampling.BILINEAR,
    )
    img.alpha_composite(patch, (int(round(vx0)), int(round(vy0))))


def scene1_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    world = make_soft_bg(tokens, "light", glow_pos=(0.5, 0.45), glow_alpha=0.14)
    ang_deg = scene1_cursor_angle(t)
    scroll_y = scene1_page_scroll_norm(t) * 450.0
    zoom = scene1_zoom(t)
    master = get_sonnet_master()

    # Smooth cubic Bezier path whose arrival tangent smoothly aligns naturally at (W*0.5, 320)
    # pointing straight up-left (the cursor's upright orientation — ZERO snap correction!)
    def bez(p0, p1, p2, p3, u):
        m = 1.0 - u
        return (
            m*m*m*p0[0] + 3*m*m*u*p1[0] + 3*m*u*u*p2[0] + u*u*u*p3[0],
            m*m*m*p0[1] + 3*m*m*u*p1[1] + 3*m*u*u*p2[1] + u*u*u*p3[1],
        )

    def path_pos(u: float) -> tuple[float, float]:
        return bez((260.0, 470.0), (410.0, 120.0), (760.0, 560.0), (W * 0.5, 320.0), ease_in_out_cubic(u))

    cx_w, cy_w = W * 0.5, 320.0
    cur_ang = ang_deg
    trail: list[tuple[float, float]] = []
    if t < 2.0:
        u = clamp01(t / 1.96)
        cx_w, cy_w = path_pos(u)
        # Keep the cursor upright with a gentle, natural glide tilt that fades smoothly to 0°
        # across the whole travel (no end-of-path snap/correction!)
        px0, py0 = path_pos(max(0.0, u - 0.015))
        dx, dy = cx_w - px0, cy_w - py0
        vel_mag = math.hypot(dx, dy)
        cur_ang = clamp(dx * 1.15, -24.0, 24.0) * (1.0 - u * u) if vel_mag > 0.05 else 0.0
        for i in range(28):
            trail.append(path_pos(max(0.0, u - (28 - i) * 0.009)))

    cam_x = lerp(W * 0.5, cx_w, clamp01((zoom - 1.0) / 1.0))
    cam_y = lerp(H * 0.5, cy_w, clamp01((zoom - 1.0) / 1.0))

    # Draw stacked Sonnet 18 cards from the 4x master — razor-sharp & zero jitter!
    for rep in range(3):
        card_cy = 240 + rep * 450 - scroll_y
        paste_sonnet_card_zoomed(world, master, W * 0.5, card_cy, cam_x, cam_y, zoom)

    if len(trail) > 2:
        tr = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        td = ImageDraw.Draw(tr)
        for i in range(len(trail) - 1):
            frac = i / (len(trail) - 1)
            p0 = (W * 0.5 + (trail[i][0] - cam_x) * zoom, H * 0.5 + (trail[i][1] - cam_y) * zoom)
            p1 = (W * 0.5 + (trail[i + 1][0] - cam_x) * zoom, H * 0.5 + (trail[i + 1][1] - cam_y) * zoom)
            td.line((p0, p1), fill=tokens["accent"] + (int(140 * frac * frac),), width=max(2, int(7 * frac * zoom)))
        world.alpha_composite(tr)

    # Render cursor via pycairo at native zoomed size — razor-sharp!
    cur_screen_x = W * 0.5 + (cx_w - cam_x) * zoom
    cur_screen_y = H * 0.5 + (cy_w - cam_y) * zoom
    cur_size = max(64, int(round(118 * zoom)))
    sp = gpa.render_cursor_rgba(pack["cursors"]["light"]["normal"], tokens, size_px=cur_size, angle_deg=cur_ang, kind="normal")
    paste_sprite(world, sp, cur_screen_x, cur_screen_y, shadow_alpha=0.22, shadow_offset=(0, int(6 * min(zoom, 2.0))))

    d = ImageDraw.Draw(world)
    if 0.12 < t < 1.92:
        draw_pill_c(d, W * 0.5, 558, "轻盈倾侧 · 平滑入场", fonts["small_sb"],
                    (226, 245, 239, 255), tokens["accent"], outline=tokens["accent"] + (90,))
    elif 2.0 <= t < SCROLL_END_T:
        draw_pill_c(d, W * 0.5, 558, f"滚轮旋转 · ScrollSpinner  ({ang_deg/360.0:.1f} / 2.0 圈)", fonts["small_sb"],
                    (226, 245, 239, 255), tokens["accent"], outline=tokens["accent"] + (90,))

    # Clean Title Card (NO circle behind emblem cursor!)
    if t >= 6.35:
        u = clamp01((t - 6.35) / 0.65)
        pop = ease_spring_bouncy(u)
        blurred = world.filter(ImageFilter.GaussianBlur(10 * ease_out_cubic(u)))
        world = Image.blend(world, blurred, 0.85 * ease_out_cubic(u))
        tint = Image.new("RGBA", (W, H), (244, 248, 247, int(130 * ease_out_cubic(u))))
        world.alpha_composite(tint)

        cw, ch = 840, 340
        card_sc = 0.88 + 0.12 * pop
        tc = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
        td = ImageDraw.Draw(tc)
        td.rounded_rectangle((0, 0, cw - 1, ch - 1), radius=30,
                             fill=(255, 255, 255, 252), outline=tokens["accent"] + (100,), width=2)
        emblem = cached_static_cursor(pack, tokens, "normal", "light", 94)
        paste_sprite(tc, emblem, cw * 0.5, 92, shadow_alpha=0.16, shadow_offset=(0, 5))
        td = ImageDraw.Draw(tc)
        draw_text_c(td, cw * 0.5, 196, "Filide Fluctus Cursor", fonts["hero_sm"], (22, 34, 30, 255))
        draw_text_c(td, cw * 0.5, 246, "让 Windows 与 macOS 光标都「活」起来", fonts["body"], (98, 118, 112, 255))
        draw_pill_c(td, cw * 0.5, 294, "Windows & macOS 动态光标引擎 · v2.0.0", fonts["small_sb"],
                    (226, 245, 239, 255), tokens["accent"], pad_x=20, pad_y=6)
        paste_sprite(world, tc, W * 0.5, H * 0.5 + (1.0 - pop) * 20, scale_x=card_sc, scale_y=card_sc,
                     shadow_alpha=0.18, shadow_offset=(0, 12))
    return world


# ---- Scene 2: Exact TransitionAnimator formulas from transition.rs (8.5 - 14.0s) ----

def scene2_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    local = t - 8.5
    img = make_soft_bg(tokens, "light", (0.5, 0.25), 0.14)
    draw_header(img, tokens["accent"], "动效预览 · 光标切换", "过渡动画，随时切换", fonts)

    # Continuous chain so EVERY change is a smooth animated transition (zero hard cuts!)
    pairs = [("normal", "pointer"), ("pointer", "text"), ("text", "crosshair"), ("crosshair", "move")]
    seg = 5.5 / len(pairs)
    pidx = min(len(pairs) - 1, int(local / seg))
    u = clamp01((local - pidx * seg) / seg)
    a_id, b_id = pairs[pidx]

    cards = [
        ("轮廓变形", "PathMorph"),
        ("轴向展缩", "AxialSquash"),
        ("垂直展缩", "PerpSquash"),
        ("缩放弹跳", "ScalePop"),
    ]
    cw, ch, gap = 258, 390, 24
    sx0 = (W - (4 * cw + 3 * gap)) * 0.5
    for i, (zh, en) in enumerate(cards):
        x0 = sx0 + i * (cw + gap)
        y0 = 185
        cx, cy = x0 + cw * 0.5, y0 + 132
        draw_card(img, (x0, y0, x0 + cw, y0 + ch), 26, (255, 255, 255, 255), (218, 230, 226, 255), 2)
        d = ImageDraw.Draw(img)
        d.ellipse((cx - 72, cy - 72, cx + 72, cy + 72), fill=(242, 248, 246, 255))

        if u < 0.22:
            sp = cached_static_cursor(pack, tokens, a_id, "light", 118)
            paste_sprite(img, sp, cx, cy, shadow_alpha=0.18, shadow_offset=(0, 5))
        elif u >= 0.74:
            sp = cached_static_cursor(pack, tokens, b_id, "light", 118)
            paste_sprite(img, sp, cx, cy, shadow_alpha=0.18, shadow_offset=(0, 5))
        else:
            mt = (u - 0.22) / 0.52
            if i == 0:
                sp = gpa.render_morph_frame(pack["cursors"]["light"][a_id], pack["cursors"]["light"][b_id], tokens, ease_in_out_cubic(mt), size_px=118)
                paste_sprite(img, sp, cx, cy, shadow_alpha=0.18, shadow_offset=(0, 5))
            elif i in (1, 2):
                # Exact TransitionAnimator::eval_axis_squash (split = 0.44, rig-local axis)
                along_primary = (i == 1)
                out_sq = (0.16, 1.26) if along_primary else (1.26, 0.16)
                in_fr = (0.18, 1.22) if along_primary else (1.22, 0.18)
                split = 0.44
                if mt < split:
                    uu = mt / split
                    k = clamp(ease_out_cubic(uu), 0.0, 1.15)
                    sxy = (lerp(1.0, out_sq[0], k), lerp(1.0, out_sq[1], k))
                    alpha = clamp(1.0 + (0.35 - 1.0) * uu, 0.35, 1.0)
                    cur_d = pack["cursors"]["light"][a_id]
                else:
                    uu = (mt - split) / (1.0 - split)
                    k = clamp(ease_spring_snappy(uu), 0.0, 1.22)
                    sxy = (lerp(in_fr[0], 1.0, k), lerp(in_fr[1], 1.0, k))
                    alpha = clamp(0.35 + 0.65 * uu, 0.35, 1.0)
                    cur_d = pack["cursors"]["light"][b_id]
                sp = gpa.render_cursor_custom(cur_d, tokens, size_px=118, point_fn=make_rig_point_fn(cur_d, switch_scale_xy=sxy), alpha_mul=alpha)
                paste_sprite(img, sp, cx, cy, shadow_alpha=0.16 * alpha, shadow_offset=(0, 5))
            else:
                # Exact TransitionAnimator::eval_scale_pop (split = 0.42)
                split = 0.42
                if mt < split:
                    uu = mt / split
                    k = clamp(ease_out_cubic(uu), 0.0, 1.2)
                    sc = lerp(1.0, 0.35, k)
                    alpha = clamp(1.0 + (0.3 - 1.0) * uu, 0.25, 1.0)
                    cur_d = pack["cursors"]["light"][a_id]
                else:
                    uu = (mt - split) / (1.0 - split)
                    k = clamp(ease_spring_bouncy(uu), 0.0, 1.35)
                    sc = lerp(0.32, 1.0, k)
                    alpha = clamp(0.3 + 0.7 * uu, 0.3, 1.0)
                    cur_d = pack["cursors"]["light"][b_id]
                sp = gpa.render_cursor_custom(cur_d, tokens, size_px=118, point_fn=make_rig_point_fn(cur_d, switch_scale_xy=(sc, sc)), alpha_mul=alpha)
                paste_sprite(img, sp, cx, cy, shadow_alpha=0.16 * alpha, shadow_offset=(0, 5))

        d = ImageDraw.Draw(img)
        draw_text_c(d, cx, y0 + 266, zh, fonts["body_sb"], (26, 38, 34, 255))
        draw_text_c(d, cx, y0 + 298, en, fonts["tiny"], (120, 138, 134, 255))
        draw_pill_c(d, cx, y0 + 340, f"{a_id} → {b_id}", fonts["tiny"],
                    (226, 245, 239, 255), tokens["accent"], pad_x=14, pad_y=5)

    d = ImageDraw.Draw(img)
    draw_text_c(d, W * 0.5, 622, "支持三种中心过渡模式 · 默认 220 ms", fonts["small"], (122, 138, 134, 255))
    return img


# ---- Scene 3: Move Dynamics (14.0 - 19.5s) ----

def scene3_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    local = t - 14.0
    img = make_soft_bg(tokens, "light", (0.5, 0.3), 0.14)
    draw_header(img, tokens["accent"], "动效预览 · 移动", "移动动效，活泼灵动", fonts)

    cards = [
        ("锚定拖拽", "热点固定 · 尾部阻尼滞后"),
        ("弹性弯折", "弹性弯折 · 速度拉伸"),
        ("轻盈倾侧", "刚性轻倾 · 小幅惯性"),
        ("转向跟随", "围绕热点指向移动方向"),
    ]
    cw, ch, gap = 258, 390, 24
    sx0 = (W - (4 * cw + 3 * gap)) * 0.5
    cur_norm = pack["cursors"]["light"]["normal"]
    for i, (zh, sub) in enumerate(cards):
        x0 = sx0 + i * (cw + gap)
        y0 = 185
        cx, cy = x0 + cw * 0.5, y0 + 135
        draw_card(img, (x0, y0, x0 + cw, y0 + ch), 26, (255, 255, 255, 255), (218, 230, 226, 255), 2)
        d = ImageDraw.Draw(img)
        if i < 3:
            d.line((x0 + 44, cy, x0 + cw - 44, cy), fill=tokens["accent"] + (130,), width=3)
            ph = math.sin(local * 3.0 + i * 0.65)
            vel = math.cos(local * 3.0 + i * 0.65)
            px = cx + ph * 64
            if i == 0:
                sp = gpa.render_cursor_rgba(cur_norm, tokens, size_px=86, drag_offset=(-vel * 9.0, 0.0), kind="normal")
            elif i == 1:
                sp = gpa.render_cursor_rgba(cur_norm, tokens, size_px=86, angle_deg=vel * 16.0, scale_mul=1.0 + abs(vel) * 0.08, drag_offset=(-vel * 10.0, -abs(vel) * 3.0), kind="normal")
            else:
                sp = gpa.render_cursor_rgba(cur_norm, tokens, size_px=86, angle_deg=vel * 22.0, kind="normal")
            paste_sprite(img, sp, px, cy - 2, shadow_alpha=0.20, shadow_offset=(0, 5))
        else:
            r = 64.0
            d.ellipse((cx - r, cy - r, cx + r, cy + r), outline=tokens["accent"] + (110,), width=3)
            th = local * 2.8
            px, py = cx + math.cos(th) * r, cy + math.sin(th) * r
            ang = math.degrees(th + math.pi * 0.5) + 112.0
            sp = gpa.render_cursor_rgba(cur_norm, tokens, size_px=82, angle_deg=ang, kind="normal")
            paste_sprite(img, sp, px, py, shadow_alpha=0.20, shadow_offset=(0, 5))

        d = ImageDraw.Draw(img)
        draw_text_c(d, cx, y0 + 286, zh, fonts["body_sb"], (26, 38, 34, 255))
        draw_text_c(d, cx, y0 + 320, sub, fonts["tiny"], (116, 134, 130, 255))
    return img


# ---- Scene 4: Exact rig_renderer.rs click deformations (19.5 - 24.5s) ----

def scene4_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    local = t - 19.5
    img = make_soft_bg(tokens, "light", (0.5, 0.35), 0.14)
    draw_header(img, tokens["accent"], "动效预览 · 事件动画", "左 / 中 / 右三键，独立动效通道", fonts)

    btns = [
        ("左键 · 轴向按压", "Primary  ·  清脆弹簧", 0.30, ease_spring_snappy),
        ("中键 · 中心收缩", "Squeeze  ·  EaseOut", 1.95, ease_out_cubic),
        ("右键 · 侧翼内收", "Secondary  ·  Q 弹过冲", 3.55, ease_spring_bouncy),
    ]
    cw, ch, gap = 336, 390, 32
    sx0 = (W - (3 * cw + 2 * gap)) * 0.5
    cur_norm = pack["cursors"]["light"]["normal"]
    for i, (title, sub, trig, curve_fn) in enumerate(btns):
        x0 = sx0 + i * (cw + gap)
        y0 = 185
        cx, cy = x0 + cw * 0.5, y0 + 178
        dt = local - trig
        active = 0.0 <= dt < 0.90
        # Press down fast, release smoothly with exact curve
        if 0.0 <= dt < 0.16:
            pk = ease_out_cubic(dt / 0.16) * 1.15
        elif 0.16 <= dt < 0.78:
            pk = (1.0 - curve_fn((dt - 0.16) / 0.62)) * 1.15
        else:
            pk = 0.0

        border = tokens["accent"] + (210,) if active else (218, 230, 226, 255)
        draw_card(img, (x0, y0, x0 + cw, y0 + ch), 28, (255, 255, 255, 255), border, 3 if active else 2)
        d = ImageDraw.Draw(img)

        draw_pill_c(
            d, cx, y0 + 46, "触发按压" if active else "等待按键", fonts["tiny"],
            tokens["accent"] + (255,) if active else (238, 244, 242, 255),
            (255, 255, 255) if active else (112, 130, 126),
            pad_x=16, pad_y=5,
        )
        d.ellipse((cx - 84, cy - 84, cx + 84, cy + 84), outline=(224, 235, 232, 255), width=2)
        if 0.0 <= dt < 0.72:
            ru = dt / 0.72
            rr = 36 + ru * 72
            ov = Image.new("RGBA", (W, H), (0, 0, 0, 0))
            ImageDraw.Draw(ov).ellipse((cx - rr, cy - rr, cx + rr, cy + rr),
                                       outline=tokens["accent"] + (int(190 * (1 - ru)),), width=4)
            img.alpha_composite(ov)

        fn = make_rig_point_fn(
            cur_norm,
            primary_press=pk if i == 0 else 0.0,
            squeeze_press=pk if i == 1 else 0.0,
            secondary_press=pk if i == 2 else 0.0,
        )
        sp = gpa.render_cursor_custom(cur_norm, tokens, size_px=112, point_fn=fn)
        paste_sprite(img, sp, cx, cy, shadow_alpha=0.20, shadow_offset=(0, 6))
        d = ImageDraw.Draw(img)
        draw_text_c(d, cx, y0 + 304, title, fonts["body_sb"], (26, 38, 34, 255))
        draw_text_c(d, cx, y0 + 338, sub, fonts["tiny"], (116, 134, 130, 255))

    d = ImageDraw.Draw(img)
    draw_text_c(d, W * 0.5, 622, "左 / 中 / 右三键独立曲线与强度 · 0× ~ 2×", fonts["small"], (122, 138, 134, 255))
    return img


# ---- Scene 5: Response Curves WITH Live Mini Cursor Application Preview (24.5 - 29.0s) ----

def scene5_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    local = t - 24.5
    img = make_soft_bg(tokens, "light", (0.5, 0.35), 0.14)
    draw_header(img, tokens["accent"], "动效预览 · 响应曲线", "作用于移动、变形与点击等全部动画", fonts)

    curves = [
        ("Linear", "匀速直线", lambda u: u),
        ("EaseOutCubic", "柔和减速", ease_out_cubic),
        ("EaseInOutQuad", "两端缓动", ease_in_out_quad),
        ("SpringSnappy", "清脆弹簧", ease_spring_snappy),
        ("SpringBouncy", "Q 弹过冲", ease_spring_bouncy),
    ]
    cw, ch, gap = 216, 398, 18
    sx0 = (W - (5 * cw + 4 * gap)) * 0.5
    prog = clamp01(((local % 2.25) - 0.15) / 1.50)
    sp_mini = cached_static_cursor(pack, tokens, "normal", "light", 36)

    for i, (en, zh, fn) in enumerate(curves):
        x0 = sx0 + i * (cw + gap)
        y0 = 182
        draw_card(img, (x0, y0, x0 + cw, y0 + ch), 24, (255, 255, 255, 255), (218, 230, 226, 255), 2)
        d = ImageDraw.Draw(img)
        gx0, gy0, gx1, gy1 = x0 + 22, y0 + 38, x0 + cw - 22, y0 + 186
        d.rounded_rectangle((gx0, gy0, gx1, gy1), radius=12, fill=(242, 248, 246, 255))
        d.line((gx0 + 8, gy0 + 36, gx1 - 8, gy0 + 36), fill=(208, 222, 218, 255), width=2)
        pts_full, pts_live = [], []
        for s in range(61):
            uu = s / 60.0
            px = lerp(gx0 + 10, gx1 - 10, uu)
            py = lerp(gy1 - 14, gy0 + 36, fn(uu))
            pts_full.append((px, py))
            if uu <= prog:
                pts_live.append((px, py))
        d.line(pts_full, fill=(200, 216, 212, 255), width=2)
        if len(pts_live) > 1:
            d.line(pts_live, fill=tokens["accent"] + (255,), width=4)
        val = fn(prog)
        dot_x = lerp(gx0 + 10, gx1 - 10, prog)
        dot_y = lerp(gy1 - 14, gy0 + 36, val)
        d.ellipse((dot_x - 7, dot_y - 7, dot_x + 7, dot_y + 7), fill=tokens["accent"] + (255,), outline=(255, 255, 255, 255), width=2)

        # Live mini cursor application preview track!
        ty = y0 + 236
        tx0, tx1 = x0 + 32, x0 + cw - 32
        d.rounded_rectangle((x0 + 22, ty - 22, x0 + cw - 22, ty + 22), radius=12, fill=(244, 249, 247, 255))
        d.line((tx0, ty, tx1, ty), fill=(214, 228, 224, 255), width=3)
        mx = lerp(tx0 + 8, tx1 - 18, val)
        paste_sprite(img, sp_mini, mx, ty + 1, shadow_alpha=0.14, shadow_offset=(0, 3))

        d = ImageDraw.Draw(img)
        d.line((x0 + 24, y0 + 286, x0 + cw - 24, y0 + 286), fill=(226, 236, 232, 255), width=2)
        draw_text_c(d, x0 + cw * 0.5, y0 + 324, en, fonts["small_sb"], (28, 42, 38, 255))
        draw_text_c(d, x0 + cw * 0.5, y0 + 356, zh, fonts["tiny"], (116, 134, 130, 255))
    return img


# ---- Scene 6: Theme Color Cycle WITH Gently Floating Cursors (29.0 - 34.0s) ----

def scene6_frame(t: float, pack: dict[str, Any], fonts: dict[str, Any]) -> Image.Image:
    local = t - 29.0
    seg = 5.0 / len(SEED_SWATCHES)
    idx = min(len(SEED_SWATCHES) - 1, int(local / seg))
    nxt = (idx + 1) % len(SEED_SWATCHES)
    u = clamp01((local - idx * seg) / seg)
    blend = ease_in_out_cubic(clamp01((u - 0.62) / 0.38))
    seed = gpa.lerp_rgb(SEED_SWATCHES[idx][1], SEED_SWATCHES[nxt][1], blend)
    theme = "dark" if local >= 2.55 else "light"
    tokens = gpa.resolve_palette_tokens(seed, theme)

    img = make_soft_bg(tokens, theme, (0.5, 0.42), 0.22)
    draw_header(img, tokens["accent"], "动效预览 · 主题色", "选一个喜欢的颜色，自动配好浅色和深色", fonts, theme=theme)

    card_bg = (30, 38, 40, 255) if theme == "dark" else (255, 255, 255, 255)
    card_fg = (232, 242, 238, 255) if theme == "dark" else (40, 56, 52, 255)
    draw_card(img, (260, 185, 1020, 515), 32, card_bg, tokens["accent"] + (100,), 2, shadow_alpha=36 if theme == "dark" else 22)
    d = ImageDraw.Draw(img)
    d.text((302, 212), "深色模式 Dark" if theme == "dark" else "浅色模式 Light", font=fonts["body_sb"], fill=card_fg)
    draw_pill_c(d, 955, 224, "DARK" if theme == "dark" else "LIGHT", fonts["tiny"],
                tokens["accent"] + (45,) if theme == "dark" else (228, 244, 238, 255), tokens["accent"], pad_x=14, pad_y=4)

    for i, kind in enumerate(["normal", "pointer", "text", "progress"]):
        cx = 385 + i * 170
        bob_y = math.sin(local * 3.2 + i * 1.15) * 9.0
        tilt = math.sin(local * 2.4 + i * 0.9) * 4.0
        sp = gpa.render_cursor_rgba(pack["cursors"][theme][kind], tokens, size_px=112, time_sec=local * 1.4, angle_deg=tilt, kind=kind)
        paste_sprite(img, sp, cx, 355 + bob_y, shadow_alpha=0.20, shadow_offset=(0, int(9 - bob_y * 0.3)))

    d = ImageDraw.Draw(img)
    draw_text_c(d, W * 0.5, 474, "material-colors HCT / MD3 · 语义色令牌随种子色实时重算", fonts["tiny"], (132, 148, 144, 255))

    for i, (name, rgb) in enumerate(SEED_SWATCHES):
        sx = 415 + i * 150
        sy = 588
        active = i == idx
        rr = 26 if active else 20
        if active:
            d.ellipse((sx - rr - 6, sy - rr - 6, sx + rr + 6, sy + rr + 6), outline=rgb + (255,), width=3)
        d.ellipse((sx - rr, sy - rr, sx + rr, sy + rr), fill=rgb + (255,))
        draw_text_c(d, sx, sy + 44, name, fonts["small"], card_fg if active else (130, 146, 142, 255))
    return img


# ---- Scene 7: Real assets/ffcpack-file-icon.ico drag & 30 Cursors (34.0 - 39.5s) ----

def scene7_frame(
    t: float,
    pack: dict[str, Any],
    tokens: dict[str, gpa.Rgb],
    fonts: dict[str, Any],
    pack_icon: Image.Image,
) -> Image.Image:
    local = t - 34.0
    img = make_soft_bg(tokens, "light", (0.5, 0.35), 0.16)
    draw_header(img, tokens["accent"], "不止是动画 · 光标包", "把 .ffcpack 拖进来，一键导入热切换", fonts)

    if local < 1.85:
        u = ease_in_out_cubic(clamp01(local / 1.45))
        draw_card(img, (475, 232, 805, 558), 30, (255, 255, 255, 255), tokens["accent"] + (140,), 3)
        d = ImageDraw.Draw(img)
        draw_text_c(d, W * 0.5, 276, "拖放到这里导入", fonts["body"], (108, 126, 122, 255))
        fx = lerp(210, W * 0.5, u)
        fy = lerp(455, 412, u) - math.sin(u * math.pi) * 85
        sc = 1.0 if local < 1.45 else 1.0 + 0.14 * math.sin((local - 1.45) / 0.40 * math.pi)
        paste_sprite(img, pack_icon, fx, fy - 10, scale_x=sc, scale_y=sc, shadow_alpha=0.22, shadow_offset=(0, 8))
        d = ImageDraw.Draw(img)
        draw_pill_c(d, fx, fy + 82, "filide-cursor.ffcpack", fonts["small_sb"],
                    (226, 245, 239, 255), tokens["accent"], pad_x=16, pad_y=5)
    else:
        pop_t = clamp01((local - 1.85) / 1.15)
        draw_card(img, (118, 185, 1162, 595), 30, (255, 255, 255, 255), (218, 230, 226, 255), 2)
        d = ImageDraw.Draw(img)
        title_txt = "内置 Filide Cursor"
        d.text((160, 216), title_txt, font=fonts["body_sb"], fill=(28, 42, 38, 255))
        title_w = d.textlength(title_txt, font=fonts["body_sb"])
        d.text((160 + title_w + 18, 221), "30 / 30 光标（17 标准槽位 + 13 扩展）", font=fonts["small"], fill=(116, 134, 130, 255))
        draw_pill_c(d, 1040, 226, "已热切换", fonts["tiny"], tokens["accent"] + (255,), (255, 255, 255), pad_x=16, pad_y=5)
        d.line((150, 258, 1130, 258), fill=(224, 235, 232, 255), width=2)

        for i, k in enumerate(ALL_30_KINDS):
            col, row = i % 10, i // 10
            cx = 205 + col * 96
            cy = 324 + row * 102
            delay = i * 0.022
            kp = ease_spring_bouncy(clamp01((pop_t - delay) / 0.38))
            if kp <= 0.02:
                continue
            d.rounded_rectangle((cx - 34, cy - 34, cx + 34, cy + 34), radius=14, fill=(244, 249, 247, 255))
            sp = cached_static_cursor(pack, tokens, k, "light", 52)
            paste_sprite(img, sp, cx, cy, scale_x=kp, scale_y=kp, shadow_alpha=0.14, shadow_offset=(0, 3))
            d = ImageDraw.Draw(img)

        draw_text_c(d, W * 0.5, 636, "多包叠层热切换 · 右键删除 · 免管理员文件关联", fonts["small"], (116, 134, 130, 255))
    return img


# ---- Scene 8: 32x32 Fingerprint Mapping (39.5 - 45.0s) ----

def draw_fp_32(
    img: Image.Image,
    sil: list[int],
    lum: list[int],
    cx: float,
    cy: float,
    size: float,
    accent: gpa.Rgb,
    scan_norm: float | None,
) -> None:
    x0, y0 = cx - size * 0.5, cy - size * 0.5
    draw_card(img, (x0, y0, x0 + size, y0 + size), 24, (255, 255, 255, 255), (218, 230, 226, 255), 2)
    d = ImageDraw.Draw(img)
    pad = 20
    cell = (size - pad * 2) / 32.0
    has_luma = any(w != 0 for w in lum)
    tint_col = gpa.lerp_rgb((248, 250, 249), accent, 0.24) + (255,)
    for gy in range(32):
        for gx in range(32):
            bit = gy * 32 + gx
            wi, m = bit // 64, 1 << (bit % 64)
            if (sil[wi] & m) != 0:
                is_dark = (lum[wi] & m) != 0
                col = tint_col if (has_luma and not is_dark) else (accent + (255,))
                px, py = x0 + pad + gx * cell, y0 + pad + gy * cell
                d.rectangle((px, py, px + cell - 0.3, py + cell - 0.3), fill=col)
    if scan_norm is not None:
        sy = y0 + pad + scan_norm * (size - pad * 2)
        ov = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        od = ImageDraw.Draw(ov)
        od.rectangle((x0 + 12, max(y0 + 12, sy - 22), x0 + size - 12, sy), fill=accent + (42,))
        od.line((x0 + 12, sy, x0 + size - 12, sy), fill=accent + (240,), width=4)
        img.alpha_composite(ov)


def scene8_frame(
    t: float,
    pack: dict[str, Any],
    tokens: dict[str, gpa.Rgb],
    fonts: dict[str, Any],
    fps_map: dict[str, tuple[list[int], list[int]]],
) -> Image.Image:
    local = t - 51.0
    img = make_soft_bg(tokens, "light", (0.28, 0.48), 0.14)
    draw_header(img, tokens["accent"], "不止是动画 · 指纹映射", "映射各类应用、网页与非标准系统光标", fonts)

    samples = [
        ("win-chromium-grab", "grab"),
        ("win-chromium-copy", "copy"),
        ("win-chromium-alias", "alias"),
        ("win-chromium-zoom-out", "zoom-out"),
        ("win-chromium-zoom-in", "zoom-in"),
    ]
    seg = 5.5 / len(samples)
    idx = min(len(samples) - 1, int(local / seg))
    u = clamp01((local - idx * seg) / seg)
    label, kind = samples[idx]
    sil, lum = fps_map[label]

    draw_fp_32(img, sil, lum, 250, 385, 290, tokens["accent"], ease_in_out_cubic(u / 0.68) if u < 0.68 else None)
    d = ImageDraw.Draw(img)
    draw_text_c(d, 250, 560, "32×32 轮廓 + luma_mask · 1024 bit", fonts["tiny"], (92, 110, 106, 255))
    draw_text_c(d, 250, 586, label, fonts["tiny"], tokens["accent"] + (255,))

    d.line((410, 385, 488, 385), fill=tokens["accent"] + (180,), width=4)
    d.polygon([(498, 385), (484, 377), (484, 393)], fill=tokens["accent"] + (220,))

    pop = ease_spring_bouncy(clamp01((u - 0.18) / 0.50))
    d.ellipse((515, 295, 695, 475), fill=(255, 255, 255, 255), outline=tokens["accent"] + (110,), width=2)
    sp = cached_static_cursor(pack, tokens, kind, "light", 112)
    paste_sprite(img, sp, 605, 385, scale_x=0.65 + 0.35 * pop, scale_y=0.65 + 0.35 * pop, shadow_alpha=0.20, shadow_offset=(0, 5))
    d = ImageDraw.Draw(img)
    draw_pill_c(d, 605, 514, kind, fonts["small_sb"], (226, 245, 239, 255), tokens["accent"], pad_x=18, pad_y=6)

    feats = [
        ("17 个内置模板", "Win: Chromium / OLE 拖放扩展光标"),
        ("macOS 形状识别", "CGS Seed + 全局光标数据模板匹配"),
        ("自定义抓拍", "倒计时抓取 · 15 秒自动去重录制"),
        ("零注入隐藏", "Win: Magnification · Mac: 独立助手"),
    ]
    for i, (ft, fd) in enumerate(feats):
        y0 = 228 + i * 86
        draw_card(img, (756, y0, 1180, y0 + 70), 18, (255, 255, 255, 255), (220, 232, 228, 255), 2, shadow_alpha=14)
        dd = ImageDraw.Draw(img)
        dd.rounded_rectangle((776, y0 + 18, 782, y0 + 52), radius=3, fill=tokens["accent"] + (255,))
        dd.text((798, y0 + 14), ft, font=fonts["small_sb"], fill=(28, 42, 38, 255))
        dd.text((798, y0 + 39), fd, font=fonts["tiny"], fill=(116, 134, 130, 255))
    return img


# ---- Scene 9: Tilted-Axis Planetary Ring Orbit + Outro (45.0 - 51.5s) ----

def scene9_frame(t: float, pack: dict[str, Any], tokens: dict[str, gpa.Rgb], fonts: dict[str, Any]) -> Image.Image:
    local = t - 56.5
    img = make_soft_bg(tokens, "light", (0.5, 0.45), 0.16)

    if local < 3.4:
        draw_header(img, tokens["accent"], "它其实是一套动态光标引擎", "Windows & macOS 双端原生适配", fonts)
        hub_x, hub_y = W * 0.5, 412.0
        tilt = math.radians(-16.0)
        cos_t, sin_t = math.cos(tilt), math.sin(tilt)
        rx, ry = 395.0, 118.0

        def ring_pt(th: float) -> tuple[float, float, float]:
            ex, ey = math.cos(th) * rx, math.sin(th) * ry
            px = hub_x + ex * cos_t - ey * sin_t
            py = hub_y + ex * sin_t + ey * cos_t
            depth = math.sin(th)  # -1 = back, +1 = front
            return px, py, depth

        def draw_ring_half(is_front: bool, color: tuple[int, int, int, int], width: int):
            pts = []
            start = 0.0 if is_front else math.pi
            for s in range(61):
                th = start + (s / 60.0) * math.pi
                px, py, _ = ring_pt(th)
                pts.append((px, py))
            ImageDraw.Draw(img).line(pts, fill=color, width=width)

        # Back ring arc (behind planet)
        draw_ring_half(False, tokens["accent"] + (95,), 3)

        orbit_items = [
            ("光标包", ".ffcpack 热切换", "copy"),
            ("指纹映射", "认出非注册光标", "zoom-in"),
            ("动效系统", "移动/切换/事件/寻针", "pointer"),
            ("动效包", ".ffmpack 热切换", "grab"),
        ]
        # Second thin outer cursor ring
        outer_kinds = ["normal", "text", "ew-resize", "wait", "alias", "zoom-out"]
        items_sorted = []
        for i, (nt, nd, ok) in enumerate(orbit_items):
            th = local * 0.95 + i * (math.tau / 4.0)
            px, py, depth = ring_pt(th)
            items_sorted.append(("card", depth, px, py, nt, nd, ok))
        for i, ok in enumerate(outer_kinds):
            th = -local * 0.7 + i * (math.tau / len(outer_kinds))
            ex, ey = math.cos(th) * 475.0, math.sin(th) * 145.0
            px = hub_x + ex * cos_t - ey * sin_t
            py = hub_y + ex * sin_t + ey * cos_t
            depth = math.sin(th)
            items_sorted.append(("cursor", depth, px, py, "", "", ok))

        # Draw rear objects first
        for kind_t, depth, px, py, nt, nd, ok in sorted(items_sorted, key=lambda x: x[1]):
            if depth >= 0.0:
                continue
            sc = lerp(0.76, 1.0, (depth + 1.0))
            if kind_t == "cursor":
                sp = cached_static_cursor(pack, tokens, ok, "light", 40)
                paste_sprite(img, sp, px, py, scale_x=sc, scale_y=sc, shadow_alpha=0.10)
            else:
                bw, bh = 200 * sc, 76 * sc
                draw_card(img, (px - bw * 0.5, py - bh * 0.5, px + bw * 0.5, py + bh * 0.5),
                          18 * sc, (248, 252, 250, 240), (206, 224, 218, 255), 2, shadow_alpha=12)
                dd = ImageDraw.Draw(img)
                draw_text_c(dd, px, py - 11 * sc, nt, fonts["small_sb"], (54, 72, 68, 255))
                draw_text_c(dd, px, py + 14 * sc, nd, fonts["tiny"], (126, 144, 140, 255))

        # Central shaded planet sphere ("Fluctus 动态光标引擎")
        pop = ease_spring_bouncy(clamp01(local / 0.55))
        pr = 104 * pop
        ov = Image.new("RGBA", (int(pr * 2.4), int(pr * 2.4)), (0, 0, 0, 0))
        oc = pr * 1.2
        od = ImageDraw.Draw(ov)
        od.ellipse((oc - pr, oc - pr, oc + pr, oc + pr), fill=(224, 246, 239, 255), outline=tokens["accent"] + (155,), width=3)
        # Soft crescent highlight for planetary depth
        od.ellipse((oc - pr * 0.72, oc - pr * 0.80, oc + pr * 0.25, oc + pr * 0.18), fill=(246, 254, 251, 255))
        paste_sprite(img, ov, hub_x, hub_y, shadow_alpha=0.18, shadow_offset=(0, 8))
        d = ImageDraw.Draw(img)
        draw_text_c(d, hub_x, hub_y - 12, "Fluctus", fonts["h2"], (22, 34, 30, 255))
        draw_text_c(d, hub_x, hub_y + 22, "动态光标引擎", fonts["small"], (72, 96, 90, 255))

        # Front ring arc (in front of planet!)
        draw_ring_half(True, tokens["accent"] + (195,), 4)

        # Draw front objects in front of planet!
        for kind_t, depth, px, py, nt, nd, ok in sorted(items_sorted, key=lambda x: x[1]):
            if depth < 0.0:
                continue
            sc = lerp(1.0, 1.12, depth)
            if kind_t == "cursor":
                sp = cached_static_cursor(pack, tokens, ok, "light", 42)
                paste_sprite(img, sp, px, py, scale_x=sc, scale_y=sc, shadow_alpha=0.18)
            else:
                bw, bh = 212 * sc, 80 * sc
                draw_card(img, (px - bw * 0.5, py - bh * 0.5, px + bw * 0.5, py + bh * 0.5),
                          20 * sc, (255, 255, 255, 255), tokens["accent"] + (130,), 2, shadow_alpha=24)
                dd = ImageDraw.Draw(img)
                draw_text_c(dd, px, py - 12 * sc, nt, fonts["body_sb"], (24, 36, 32, 255))
                draw_text_c(dd, px, py + 16 * sc, nd, fonts["tiny"], (108, 126, 122, 255))
    else:
        ou = local - 3.4
        pop = ease_spring_bouncy(clamp01(ou / 0.55))
        stats = [
            ("双端原生", "Windows & macOS"),
            ("一键更新", "应用内自动替换重启"),
            ("全屏避让", "自动休眠 · 不抢画面"),
        ]
        for i, (st, sd) in enumerate(stats):
            cx = 315 + i * 325
            cy = 225
            draw_card(img, (cx - 140, cy - 58, cx + 140, cy + 58), 24,
                      (255, 255, 255, 255), (218, 230, 226, 255), 2)
            dd = ImageDraw.Draw(img)
            draw_text_c(dd, cx, cy - 14, st, fonts["h2_sm"], (24, 36, 32, 255))
            draw_text_c(dd, cx, cy + 24, sd, fonts["tiny"], (116, 134, 130, 255))

        d = ImageDraw.Draw(img)
        draw_text_c(d, W * 0.5, 388 + (1 - pop) * 18, "Filide Fluctus Cursor", fonts["hero"], (22, 34, 30, 255))
        draw_pill_c(d, W * 0.5, 464 + (1 - pop) * 18,
                    "github.com/FloranceYeh/Filide-Fluctus-Cursor",
                    fonts["small_sb"], (226, 245, 239, 255), tokens["accent"], pad_x=22, pad_y=8)

        sp_p = cached_static_cursor(pack, tokens, "pointer", "light", 78)
        sp_z = cached_static_cursor(pack, tokens, "zoom-in", "light", 76)
        paste_sprite(img, sp_p, 148, 415 + math.sin(ou * 3.8) * 10, scale_x=pop, scale_y=pop, shadow_alpha=0.18)
        paste_sprite(img, sp_z, 1132, 415 - math.sin(ou * 3.8) * 10, scale_x=pop, scale_y=pop, shadow_alpha=0.18)
    return img


# ---- Layered Stereo Audio Synthesis ----

def synthesize_audio(out_wav: Path) -> None:
    n = int(DURATION * SAMPLE_RATE)
    t = np.arange(n, dtype=np.float32) / SAMPLE_RATE
    left = np.zeros(n, dtype=np.float32)
    right = np.zeros(n, dtype=np.float32)

    def add_tone(start: float, dur: float, f0: float, f1: float | None = None,
                 amp: float = 0.12, pan: float = 0.0, decay: float = 12.0, harmonic: float = 0.25):
        i0 = int(start * SAMPLE_RATE)
        m = int(dur * SAMPLE_RATE)
        if i0 >= n or i0 < 0 or m <= 0:
            return
        i1 = min(n, i0 + m)
        lt = np.arange(i1 - i0, dtype=np.float32) / SAMPLE_RATE
        if f1 is None:
            phase = 2.0 * np.pi * f0 * lt
        else:
            freqs = np.linspace(f0, f1, i1 - i0, dtype=np.float32)
            phase = 2.0 * np.pi * np.cumsum(freqs) / SAMPLE_RATE
        env = np.minimum(1.0, lt / 0.005) * np.exp(-decay * lt)
        sig = (np.sin(phase) + harmonic * np.sin(phase * 2.0) * np.exp(-decay * 0.7 * lt)) * env * amp
        gl = math.sqrt(0.5 * (1.0 - pan))
        gr = math.sqrt(0.5 * (1.0 + pan))
        left[i0:i1] += sig * gl
        right[i0:i1] += sig * gr

    def add_tick(start: float, f: float = 1100.0, amp: float = 0.09, pan: float = 0.0):
        add_tone(start, 0.055, f, f * 1.45, amp=amp, pan=pan, decay=48.0, harmonic=0.18)

    chords = [
        [261.63, 329.63, 392.00, 493.88],
        [220.00, 261.63, 329.63, 392.00],
        [174.61, 220.00, 261.63, 329.63],
        [196.00, 246.94, 293.66, 329.63],
    ]
    bar = 4.0
    for bi in range(int(DURATION / bar) + 1):
        st = bi * bar
        for f in chords[bi % len(chords)]:
            add_tone(st, bar + 0.4, f, amp=0.022, pan=0.0, decay=0.75, harmonic=0.05)

    arp = [523.25, 659.25, 783.99, 1046.50, 783.99, 659.25, 587.33, 659.25]
    beat = 0.28
    for k in range(int(DURATION / beat)):
        st = k * beat
        if 4.0 < st < 6.3:
            continue
        add_tone(st, 0.22, arp[k % len(arp)], amp=0.036, pan=0.28 * math.sin(k * 0.8), decay=13.0, harmonic=0.20)

    add_tone(0.15, 0.48, 260.0, 520.0, amp=0.055, pan=-0.25, decay=5.2, harmonic=0.1)
    for i, (s, _, _) in enumerate(SCROLL_FLICKS):
        add_tick(s, f=420.0 + i * 68.0, amp=0.14)
    add_tone(SCROLL_END_T, 0.44, 980.0, 240.0, amp=0.09, decay=6.0, harmonic=0.12)
    for f, dly in [(523.25, 0.0), (659.25, 0.06), (783.99, 0.12), (1046.5, 0.18)]:
        add_tone(6.42 + dly, 0.9, f, amp=0.095, decay=4.5, harmonic=0.22)

    for i in range(4):
        add_tick(8.5 + i * (5.5 / 4) + 0.35, f=660.0 + i * 70.0, amp=0.085, pan=-0.2 + 0.13 * i)
    for i, off in enumerate([0.30, 1.95, 3.55]):
        add_tone(19.5 + off, 0.075, 480.0 + i * 110.0, 210.0, amp=0.14, pan=-0.2 + 0.2 * i, decay=36.0, harmonic=0.2)
    for i, f in enumerate([523.25, 587.33, 659.25, 783.99]):
        add_tone(29.0 + i * 1.25, 0.35, f, amp=0.09, decay=8.5, harmonic=0.25)
    add_tone(35.45, 0.18, 340.0, 760.0, amp=0.13, decay=15.0, harmonic=0.25)
    for i in range(8):
        add_tone(35.85 + i * 0.055, 0.22, 660.0 + i * 75.0, amp=0.055, pan=-0.35 + i * 0.1, decay=12.0, harmonic=0.2)
    for i in range(5):
        add_tick(39.5 + i * 1.1 + 0.72, f=820.0 + i * 65.0, amp=0.095, pan=0.1)
    # Marketplace scene (45.0 - 51.0s): install click, success chime, lightbox open
    add_tone(45.0 + 2.25, 0.08, 560.0, 260.0, amp=0.12, pan=0.0, decay=32.0, harmonic=0.2)
    for i, f in enumerate([523.25, 659.25, 783.99]):
        add_tone(45.0 + 3.45 + i * 0.06, 0.35, f, amp=0.075, decay=7.5, harmonic=0.18)
    add_tone(45.0 + 4.55, 0.28, 420.0, 720.0, amp=0.07, decay=9.0, harmonic=0.14)
    for i in range(4):
        add_tick(51.18 + i * 0.12, f=620.0 + i * 80.0, amp=0.08, pan=-0.2 + 0.13 * i)
    for f, dly in [(523.25, 0.0), (659.25, 0.06), (783.99, 0.12), (1046.5, 0.18), (1318.5, 0.26)]:
        add_tone(54.4 + dly, 2.2, f, amp=0.085, decay=2.2, harmonic=0.18)

    fade = np.minimum(1.0, np.minimum(t / 0.08, (DURATION - t) / 0.55))
    stereo = np.stack([left * fade, right * fade], axis=1)
    peak = float(np.max(np.abs(stereo))) + 1e-6
    if peak > 0.90:
        stereo *= 0.90 / peak
    pcm = (stereo * 32767.0).astype(np.int16)
    out_wav.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(out_wav), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(pcm.tobytes())


def render_frame(
    t: float,
    pack: dict[str, Any],
    motion_pack: dict[str, Any],
    base_tokens: dict[str, gpa.Rgb],
    fonts: dict[str, Any],
    fps_map: dict[str, tuple[list[int], list[int]]],
    pack_icon: Image.Image,
    motion_icon: Image.Image,
    ffm_scene_fn: Any,
    market_scene_fn: Any,
) -> Image.Image:
    if t < 8.5:
        return scene1_frame(t, pack, base_tokens, fonts)
    if t < 14.0:
        return scene2_frame(t, pack, base_tokens, fonts)
    if t < 19.5:
        return scene3_frame(t, pack, base_tokens, fonts)
    if t < 24.5:
        return scene4_frame(t, pack, base_tokens, fonts)
    if t < 29.0:
        return scene5_frame(t, pack, base_tokens, fonts)
    if t < 34.0:
        return scene6_frame(t, pack, fonts)
    if t < 39.5:
        return scene7_frame(t, pack, base_tokens, fonts, pack_icon)
    if t < 45.0:
        return ffm_scene_fn(t - 39.5, pack, motion_pack, base_tokens, fonts, motion_icon)
    if t < 51.0:
        return market_scene_fn(t - 45.0, pack, base_tokens, fonts)
    if t < 56.5:
        return scene8_frame(t, pack, base_tokens, fonts, fps_map)
    return scene9_frame(t, pack, base_tokens, fonts)


def main() -> None:
    INTERMEDIATE_DIR.mkdir(parents=True, exist_ok=True)
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)

    import json
    import generate_pack_import_gifs as gpi
    import generate_marketplace_promo as gmp

    pack = gpa.load_pack()
    motion_pack = json.loads((ROOT / "assets/packs/fluctus-motion.ffmpack").read_text(encoding="utf-8"))
    base_tokens = gpa.resolve_palette_tokens(AURORA_SEED, "light")
    fps_map = load_builtin_fingerprints()
    pack_icon = gpi.load_ico_largest(ROOT / "assets/ffcpack-file-icon.ico")
    motion_icon = gpi.load_ico_largest(ROOT / "assets/ffmpack-file-icon.ico")

    fonts = {
        "hero": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 60),
        "hero_sm": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 46),
        "h2": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 32),
        "h2_sm": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 28),
        "body_sb": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 19),
        "body": ImageFont.truetype(str(gpa.FONT_REGULAR), 17),
        "small_sb": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 15),
        "small": ImageFont.truetype(str(gpa.FONT_REGULAR), 15),
        "tiny": ImageFont.truetype(str(gpa.FONT_REGULAR), 13),
    }

    print(f"Synthesizing audio -> {OUT_WAV}")
    synthesize_audio(OUT_WAV)

    # Sample the exact updated moments!
    sample_times = [5.1, 7.2, 9.4, 21.6, 26.2, 32.0, 37.5, 47.8, 58.8]
    sample_set = {int(round(st * FPS)): idx for idx, st in enumerate(sample_times)}
    sheet = Image.new("RGB", (W, H), (255, 255, 255))
    tw, th = W // 3, H // 3

    cmd = [
        "ffmpeg", "-y",
        "-f", "rawvideo", "-vcodec", "rawvideo",
        "-s", f"{W}x{H}", "-pix_fmt", "rgb24", "-r", str(FPS),
        "-i", "-",
        "-i", str(OUT_WAV),
        "-c:v", "libx264", "-preset", "medium", "-crf", "20", "-pix_fmt", "yuv420p",
        "-c:a", "aac", "-b:a", "160k",
        "-shortest", "-movflags", "+faststart",
        str(OUT_MP4),
    ]
    print(f"Rendering {TOTAL_FRAMES} frames ({DURATION}s @ {FPS}fps) -> {OUT_MP4}")
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    assert proc.stdin is not None

    for fi in range(TOTAL_FRAMES):
        t = fi / FPS
        rgb = render_frame(t, pack, motion_pack, base_tokens, fonts, fps_map, pack_icon, motion_icon, gpi.ffm_scene_frame, gmp.marketplace_scene_frame).convert("RGB")
        proc.stdin.write(rgb.tobytes())
        if fi in sample_set:
            sidx = sample_set[fi]
            sheet.paste(rgb.resize((tw, th), Image.Resampling.LANCZOS), ((sidx % 3) * tw, (sidx // 3) * th))
        if fi % 200 == 0:
            print(f"  frame {fi}/{TOTAL_FRAMES} ({t:.1f}s)")

    proc.stdin.close()
    ret = proc.wait()
    if ret != 0:
        raise RuntimeError(f"ffmpeg failed with exit code {ret}")
    sheet.save(OUT_CONTACT)
    print(f"Done! {OUT_MP4} ({OUT_MP4.stat().st_size / 1024:.1f} KB)")
    print(f"Contact sheet: {OUT_CONTACT}")


if __name__ == "__main__":
    main()
