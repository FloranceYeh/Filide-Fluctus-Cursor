#!/usr/bin/env python3
"""Regenerate assets/promo/ffcpack-import-demo.gif (updated icon + fixed spacing)
and assets/promo/ffmpack-import-demo.gif using 100% authentic vector Cairo rendering
matching rig_renderer.rs, render_morph_frame, and fluctus-motion.ffmpack keyframes."""

from __future__ import annotations

import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw, ImageFont

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
sys.path.insert(0, str(SCRIPT_DIR))

import generate_promo_assets as gpa  # noqa: E402
import generate_promo_video as gpv  # noqa: E402

W, H = gpv.W, gpv.H  # 1280x720 master, downscaled to 960x540
OUT_W, OUT_H = 960, 540
FPS = 24
DURATION = 5.4
TOTAL_FRAMES = int(round(DURATION * FPS))

OUT_FFC = ROOT / "assets" / "promo" / "ffcpack-import-demo.gif"
OUT_FFM = ROOT / "assets" / "promo" / "ffmpack-import-demo.gif"


def load_fonts() -> dict[str, Any]:
    return {
        "h2": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 32),
        "h2_sm": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 28),
        "body_sb": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 19),
        "body": ImageFont.truetype(str(gpa.FONT_REGULAR), 17),
        "small_sb": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 15),
        "small": ImageFont.truetype(str(gpa.FONT_REGULAR), 15),
        "tiny": ImageFont.truetype(str(gpa.FONT_REGULAR), 13),
    }


def load_ico_largest(path: Path) -> Image.Image:
    im = Image.open(path)
    sizes = getattr(im, "info", {}).get("sizes")
    if sizes:
        largest = max(sizes, key=lambda s: s[0] * s[1])
        im.size = largest
    return im.convert("RGBA").resize((156, 156), Image.Resampling.LANCZOS)


def eval_channel(motion: dict[str, Any], name: str, u: float, default: float) -> float:
    ch = motion.get("channels", {}).get(name)
    if not ch:
        return default
    keys = ch.get("keys", [])
    if not keys:
        return default
    u = gpv.clamp01(u)
    if u <= keys[0][0]:
        return float(keys[0][1])
    for i in range(1, len(keys)):
        t0, v0 = float(keys[i - 1][0]), float(keys[i - 1][1])
        t1, v1 = float(keys[i][0]), float(keys[i][1])
        if u <= t1:
            span = max(1e-6, t1 - t0)
            return v0 + (v1 - v0) * ((u - t0) / span)
    return float(keys[-1][1])


def make_anchored_drag_fn(cursor: dict[str, Any], lag_x: float, lag_y: float):
    """Hotspot stays pinned; tail lags quadratically behind distance from hotspot."""
    (hx, hy), _, _ = gpv.cursor_rig_basis(cursor)

    def fn(pt_x: float, pt_y: float) -> tuple[float, float]:
        dx, dy = pt_x - hx, pt_y - hy
        dist = math.hypot(dx, dy)
        w = gpv.clamp01(dist / 22.0) ** 1.65
        return pt_x + lag_x * w, pt_y + lag_y * w

    return fn


def make_rotate_hotspot_fn(cursor: dict[str, Any], angle_deg: float):
    """Exact rotation around the cursor's hotspot (wheel spinner)."""
    (hx, hy), _, _ = gpv.cursor_rig_basis(cursor)
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)

    def fn(pt_x: float, pt_y: float) -> tuple[float, float]:
        dx, dy = pt_x - hx, pt_y - hy
        return hx + dx * ca - dy * sa, hy + dx * sa + dy * ca

    return fn


def make_ffm_rig_fn(cursor: dict[str, Any], scale_along: float, scale_across: float, translate_along: float = 0.0):
    """Apply declarative `.ffmpack` channel values in the CursorRig local frame."""
    (hx, hy), _, (ax, ay) = gpv.cursor_rig_basis(cursor)
    px, py = -ay, ax

    def fn(pt_x: float, pt_y: float) -> tuple[float, float]:
        lx, ly = pt_x - hx, pt_y - hy
        along = (lx * ax + ly * ay) * scale_along + translate_along
        across = (lx * px + ly * py) * scale_across
        return hx + ax * along + px * across, hy + ay * along + py * across

    return fn


def render_motion_card_sprite(
    motion_id: str,
    p: float,
    cur_normal: dict[str, Any],
    cur_pointer: dict[str, Any],
    motion_by_id: dict[str, dict[str, Any]],
    tokens: dict[str, gpa.Rgb],
    size_px: int = 96,
) -> tuple[Image.Image, float]:
    """Render one authentic vector cursor sprite (96px Cairo supersampled) + extra x shift."""
    dx_card = 0.0
    if motion_id == "anchored-drag":
        w = math.sin(p * math.pi * 2.0)
        fn = make_anchored_drag_fn(cur_normal, -w * 5.2, 0.0)
        dx_card = w * 3.5
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "path-morph":
        # Ping-pong smoothly between normal and pointer contours
        m_u = p * 2.0 if p < 0.5 else (1.0 - p) * 2.0
        sp = gpa.render_morph_frame(cur_normal, cur_pointer, tokens, m_u, size_px=size_px)
    elif motion_id == "primary-press":
        w = math.sin(gpv.ease_in_out_cubic(p / 0.42) * math.pi) if p < 0.42 else 0.0
        fn = gpv.make_rig_point_fn(cur_normal, primary_press=w * 1.15)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "squeeze":
        w = math.sin(gpv.ease_in_out_cubic(p / 0.42) * math.pi) if p < 0.42 else 0.0
        fn = gpv.make_rig_point_fn(cur_normal, squeeze_press=w * 1.15)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "secondary-wing":
        w = math.sin(gpv.ease_in_out_cubic(p / 0.42) * math.pi) if p < 0.42 else 0.0
        fn = gpv.make_rig_point_fn(cur_normal, secondary_press=w * 1.25)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "double-tap-pulse":
        mdef = motion_by_id.get("double-tap-pulse", {})
        if p < 0.44:
            u = p / 0.44
            sa = eval_channel(mdef, "scale_along", u, 1.0)
            sc = eval_channel(mdef, "scale_across", u, 1.0)
        else:
            sa, sc = 1.0, 1.0
        fn = make_ffm_rig_fn(cur_normal, sa, sc)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "long-press-charge":
        mdef = motion_by_id.get("long-press-charge", {})
        if p < 0.24:
            u = gpv.ease_out_cubic(p / 0.24)
        elif p < 0.68:
            u = 1.0
        elif p < 0.90:
            u = 1.0 - gpv.ease_in_out_cubic((p - 0.68) / 0.22)
        else:
            u = 0.0
        sa = eval_channel(mdef, "scale_along", u, 1.0)
        sc = eval_channel(mdef, "scale_across", u, 1.0)
        ta = eval_channel(mdef, "translate_along", u, 0.0)
        fn = make_ffm_rig_fn(cur_normal, sa, sc, ta)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    elif motion_id == "scroll-spinner":
        angle = math.sin(p * math.pi * 2.0) * 32.0
        fn = make_rotate_hotspot_fn(cur_normal, angle)
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    else:  # magnify-focus: brief shake trigger -> smooth grow -> settle
        if p < 0.20:
            dx_card = math.sin(p / 0.20 * math.pi * 4.0) * 4.5
            s_fac = 1.0
        elif p < 0.44:
            s_fac = 1.0 + 0.34 * gpv.ease_out_cubic((p - 0.20) / 0.24)
        elif p < 0.68:
            s_fac = 1.34
        elif p < 0.92:
            s_fac = 1.34 - 0.34 * gpv.ease_in_out_cubic((p - 0.68) / 0.24)
        else:
            s_fac = 1.0
        fn = gpv.make_rig_point_fn(cur_normal, switch_scale_xy=(s_fac, s_fac))
        sp = gpa.render_cursor_custom(cur_normal, tokens, size_px=size_px, point_fn=fn)
    return sp, dx_card


def ffm_scene_frame(
    local: float,
    cursor_pack: dict[str, Any],
    motion_pack: dict[str, Any],
    tokens: dict[str, gpa.Rgb],
    fonts: dict[str, Any],
    ffm_icon: Image.Image,
) -> Image.Image:
    """Exact mirror of generate_promo_video.scene7_frame, for .ffmpack."""
    img = gpv.make_soft_bg(tokens, "light", (0.5, 0.35), 0.16)
    gpv.draw_header(img, tokens["accent"], "不止是光标 · 动效包", "把 .ffmpack 拖进来，一键导入热切换", fonts)

    if local < 1.85:
        u = gpv.ease_in_out_cubic(gpv.clamp01(local / 1.45))
        gpv.draw_card(img, (475, 232, 805, 558), 30, (255, 255, 255, 255), tokens["accent"] + (140,), 3)
        d = ImageDraw.Draw(img)
        gpv.draw_text_c(d, W * 0.5, 276, "拖放到这里导入", fonts["body"], (108, 126, 122, 255))
        fx = gpv.lerp(210, W * 0.5, u)
        fy = gpv.lerp(455, 412, u) - math.sin(u * math.pi) * 85
        sc = 1.0 if local < 1.45 else 1.0 + 0.14 * math.sin((local - 1.45) / 0.40 * math.pi)
        gpv.paste_sprite(img, ffm_icon, fx, fy - 10, scale_x=sc, scale_y=sc, shadow_alpha=0.22, shadow_offset=(0, 8))
        d = ImageDraw.Draw(img)
        gpv.draw_pill_c(
            d,
            fx,
            fy + 88,
            "fluctus-motion.ffmpack",
            fonts["small_sb"],
            (226, 245, 239, 255),
            tokens["accent"],
            pad_x=16,
            pad_y=5,
        )
    else:
        pop_t = gpv.clamp01((local - 1.85) / 0.95)
        gpv.draw_card(img, (118, 185, 1162, 595), 30, (255, 255, 255, 255), (218, 230, 226, 255), 2)
        d = ImageDraw.Draw(img)

        title_txt = f"内置 {motion_pack.get('name', 'Fluctus Motion')}"
        d.text((160, 216), title_txt, font=fonts["body_sb"], fill=(28, 42, 38, 255))
        title_w = d.textlength(title_txt, font=fonts["body_sb"])
        d.text(
            (160 + title_w + 18, 221),
            "7 类事件 · 13 个预设槽位（含双击 / 长按 / 寻针）",
            font=fonts["tiny"],
            fill=(116, 134, 130, 255),
        )
        gpv.draw_pill_c(d, 1040, 226, "已热切换", fonts["tiny"], tokens["accent"] + (255,), (255, 255, 255), pad_x=16, pad_y=5)
        d.line((150, 258, 1130, 258), fill=(224, 235, 232, 255), width=2)

        cur_normal = cursor_pack["cursors"]["light"]["normal"]
        cur_pointer = cursor_pack["cursors"]["light"]["pointer"]
        motion_by_id = {m["id"]: m for m in motion_pack.get("motions", [])}

        motion_items = [
            ("anchored-drag", "锚定拖拽", "move"),
            ("path-morph", "轮廓变形", "switch"),
            ("primary-press", "轴向按压", "click"),
            ("squeeze", "中心收缩", "click"),
            ("secondary-wing", "侧翼内收", "click"),
            ("double-tap-pulse", "双击轻弹", "double_click"),
            ("long-press-charge", "长按蓄力", "long_press"),
            ("scroll-spinner", "滚轮旋转", "scroll"),
            ("magnify-focus", "放大聚焦", "finder"),
        ]

        elapsed = max(0.0, local - 1.85)
        loop_p = (elapsed / 3.55) % 1.0
        for i, (mid, label, kind) in enumerate(motion_items):
            col, row = i % 3, i // 3
            cx = 160 + col * 326
            cy = 286 + row * 96
            cw, ch = 304, 78
            delay = i * 0.035
            kp = gpv.ease_spring_bouncy(gpv.clamp01((pop_t - delay) / 0.36))
            if kp <= 0.02:
                continue

            d.rounded_rectangle(
                (cx, cy, cx + cw, cy + ch),
                radius=16,
                fill=(244, 249, 247, 255),
                outline=(222, 234, 230, 255),
                width=1,
            )
            d.text((cx + 76, cy + 16), label, font=fonts["small_sb"], fill=(28, 42, 38, 255))
            d.text((cx + 76, cy + 44), kind, font=fonts["tiny"], fill=(116, 134, 130, 255))

            p_i = (loop_p + i * 0.09) % 1.0
            sp, dx_card = render_motion_card_sprite(
                mid, p_i, cur_normal, cur_pointer, motion_by_id, tokens, size_px=48
            )
            target_sz = max(4, int(round(48 * kp)))
            sp_sm = sp.resize((target_sz, target_sz), Image.Resampling.LANCZOS)
            px = int(round(cx + 38 + dx_card - target_sz * 0.5))
            py = int(round(cy + 39 - target_sz * 0.5))
            img.alpha_composite(sp_sm, (px, py))
            d = ImageDraw.Draw(img)

        gpv.draw_text_c(
            d,
            W * 0.5,
            636,
            "多包叠层热切换 · 免管理员文件关联（,2）· 独立 SlotPlayer 解耦",
            fonts["small"],
            (116, 134, 130, 255),
        )
    return img


def encode_gif(frames: list[Image.Image], out_path: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        for i, frame in enumerate(frames):
            frame.convert("RGB").save(tmp_path / f"f_{i:04d}.png")
        subprocess.run(
            [
                "ffmpeg",
                "-y",
                "-framerate",
                str(FPS),
                "-i",
                str(tmp_path / "f_%04d.png"),
                "-vf",
                f"scale={OUT_W}:{OUT_H}:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128:stats_mode=diff[p];[s1][p]paletteuse=dither=bayer:bayer_scale=3",
                "-loop",
                "0",
                str(out_path),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    print(f"WROTE {out_path} ({out_path.stat().st_size} bytes)")


def main() -> None:
    cursor_pack = gpa.load_pack()
    motion_pack = json.loads((ROOT / "assets" / "packs" / "fluctus-motion.ffmpack").read_text(encoding="utf-8"))
    tokens = gpa.resolve_palette_tokens(gpv.AURORA_SEED, "light")
    fonts = load_fonts()

    ffc_icon = load_ico_largest(ROOT / "assets" / "ffcpack-file-icon.ico")
    ffm_icon = load_ico_largest(ROOT / "assets" / "ffmpack-file-icon.ico")

    ffc_frames = []
    ffm_frames = []
    for i in range(TOTAL_FRAMES):
        local = (i / FPS) % DURATION
        ffc_frames.append(gpv.scene7_frame(34.0 + local, cursor_pack, tokens, fonts, ffc_icon))
        ffm_frames.append(ffm_scene_frame(local, cursor_pack, motion_pack, tokens, fonts, ffm_icon))

    encode_gif(ffc_frames, OUT_FFC)
    encode_gif(ffm_frames, OUT_FFM)


if __name__ == "__main__":
    main()
