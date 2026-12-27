#!/usr/bin/env python3
"""Generate the Community Marketplace promo image (assets/promo/marketplace-demo.png)
and provide marketplace_scene_frame() for scripts/generate_promo_video.py.

Uses real pack metadata and preview-light.png images from the sibling
Fluctus-Community-Packs repository when available.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw, ImageFont

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
COMMUNITY_ROOT = ROOT.parent / "Fluctus-Community-Packs"
sys.path.insert(0, str(SCRIPT_DIR))

import generate_promo_assets as gpa  # noqa: E402

W, H = 1280, 720
OUT_PNG = ROOT / "assets/promo/marketplace-demo.png"
AURORA_SEED = (46, 169, 140)


def _clamp01(x: float) -> float:
    return max(0.0, min(1.0, x))


def _ease_out(t: float) -> float:
    t = _clamp01(t)
    return 1.0 - (1.0 - t) ** 3


def _ease_in_out(t: float) -> float:
    t = _clamp01(t)
    return 2.0 * t * t if t < 0.5 else 1.0 - ((-2.0 * t + 2.0) ** 2) / 2.0


def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def _load_marketplace_packs() -> list[dict[str, Any]]:
    fallback = [
        {
            "type": "cursor",
            "name": "Filide Cursor",
            "version": "1.0.0",
            "author": "FloranceYeh",
            "desc": "原版矢量光标，完整收录 30 个光标",
            "preview": None,
            "installed": True,
        },
        {
            "type": "cursor",
            "name": "星夜像素 · Star Byte",
            "version": "1.0.0",
            "author": "linnin233 · GPT",
            "desc": "社区像素风矢量光标包（30 个光标）",
            "preview": None,
            "installed": False,
        },
        {
            "type": "cursor",
            "name": "极光折翼 · Prism Wing",
            "version": "1.0.0",
            "author": "linnin233 · GPT",
            "desc": "折纸翼形流线矢量光标包",
            "preview": None,
            "installed": False,
        },
        {
            "type": "cursor",
            "name": "深海水母 · Jelly Drift",
            "version": "1.0.0",
            "author": "linnin233 · GPT",
            "desc": "柔和半透明水母风格光标包",
            "preview": None,
            "installed": False,
        },
        {
            "type": "motion",
            "name": "Fluctus Extra",
            "version": "1.1.0",
            "author": "Filide-Fluctus-Cursor",
            "motion_names": ["彗星拖尾", "液态拉伸", "柔光点按", "弹跳缩放", "磁吸摆动", "涟漪扩散"],
            "motion_count": 8,
            "installed": False,
        },
        {
            "type": "motion",
            "name": "Fluctus Motion",
            "version": "1.0.0",
            "author": "Filide-Fluctus-Cursor",
            "motion_names": ["锚定拖拽", "弹性弯折", "轻盈倾侧", "转向跟随", "轮廓变形", "滚轮旋转"],
            "motion_count": 16,
            "installed": True,
        },
    ]

    idx_path = COMMUNITY_ROOT / "index.json"
    if not idx_path.is_file():
        return fallback

    try:
        data = json.loads(idx_path.read_text(encoding="utf-8"))
        packs = data.get("packs", [])
    except (OSError, json.JSONDecodeError):
        return fallback

    def find_pack(slug: str) -> dict[str, Any] | None:
        for p in packs:
            if slug in p.get("directory", ""):
                return p
        return None

    def load_prev(p: dict[str, Any] | None) -> Image.Image | None:
        if not p:
            return None
        d = COMMUNITY_ROOT / p["directory"]
        prev = d / "preview-light.png"
        if prev.is_file():
            return Image.open(prev).convert("RGBA")
        return None

    items = []
    for slug, installed in [
        ("floranceyeh-filide-cursor", True),
        ("linnin233-star-byte", False),
        ("linnin233-prism-wing", False),
        ("linnin233-jelly-drift", False),
    ]:
        p = find_pack(slug)
        if p:
            items.append({
                "type": "cursor",
                "name": p["name"],
                "version": p["version"],
                "author": p.get("author", ""),
                "desc": f"{p.get('cursor_count', 30)} 个光标 · 双主题",
                "preview": load_prev(p),
                "installed": installed,
            })

    for slug, installed in [
        ("floranceyeh-fluctus-extra", False),
        ("floranceyeh-fluctus-motion", True),
    ]:
        p = find_pack(slug)
        if p:
            mnames = p.get("motion_names") or []
            items.append({
                "type": "motion",
                "name": p["name"],
                "version": p["version"],
                "author": p.get("author", ""),
                "motion_names": mnames[:6],
                "motion_count": len(mnames) or p.get("motion_count", 0),
                "installed": installed,
            })

    return items if len(items) == 6 else fallback


_CACHE: dict[str, Any] = {}


def _get_cache(pack: dict[str, Any], tokens: dict[str, gpa.Rgb]) -> dict[str, Any]:
    if "bg" not in _CACHE:
        bg = gpa.make_gradient_bg(
            W, H, (246, 250, 248), (234, 244, 241), (0.82, 0.16), (46, 169, 140), glow_alpha=0.18
        )
        if bg.size != (W, H):
            bg = bg.resize((W, H), Image.Resampling.LANCZOS)
        _CACHE["bg"] = bg.convert("RGBA")
        _CACHE["items"] = _load_marketplace_packs()
        cn = gpa.render_cursor_rgba(pack["cursors"]["light"]["normal"], tokens, size_px=48)
        cp = gpa.render_cursor_rgba(pack["cursors"]["light"]["pointer"], tokens, size_px=48)
        _CACHE["cursor_normal"] = cn.resize((48, 48), Image.Resampling.LANCZOS) if cn.size != (48, 48) else cn
        _CACHE["cursor_pointer"] = cp.resize((48, 48), Image.Resampling.LANCZOS) if cp.size != (48, 48) else cp
    return _CACHE


def _draw_rounded(draw: ImageDraw.ImageDraw, box: tuple[int, int, int, int], r: int, fill, outline=None, width: int = 1):
    draw.rounded_rectangle(box, radius=r, fill=fill, outline=outline, width=width)


def _draw_dashed_round_rect(draw: ImageDraw.ImageDraw, box: tuple[int, int, int, int], color, dash: int = 6, gap: int = 4):
    x0, y0, x1, y1 = box
    # Top & bottom
    x = x0 + 6
    while x < x1 - 6:
        draw.line([(x, y0), (min(x + dash, x1 - 6), y0)], fill=color, width=1)
        draw.line([(x, y1), (min(x + dash, x1 - 6), y1)], fill=color, width=1)
        x += dash + gap
    # Left & right
    y = y0 + 6
    while y < y1 - 6:
        draw.line([(x0, y), (x0, min(y + dash, y1 - 6))], fill=color, width=1)
        draw.line([(x1, y), (x1, min(y + dash, y1 - 6))], fill=color, width=1)
        y += dash + gap


def _draw_pack_card(
    img: Image.Image,
    draw: ImageDraw.ImageDraw,
    box: tuple[int, int, int, int],
    item: dict[str, Any],
    fonts: dict[str, Any],
    btn_state: str = "default",  # default | hover | installing | installed
    progress: float = 0.0,
) -> None:
    x0, y0, x1, y1 = box
    _draw_rounded(draw, (x0, y0 + 4, x1, y1 + 4), 16, fill=(214, 226, 222, 120))
    _draw_rounded(draw, box, 16, fill=(255, 255, 255, 248), outline=(214, 224, 220, 255), width=1)

    # Header badge & title
    is_cursor = item["type"] == "cursor"
    badge_bg = (224, 244, 238, 255) if is_cursor else (235, 232, 252, 255)
    badge_fg = (24, 128, 102) if is_cursor else (92, 68, 198)
    badge_txt = "光标包" if is_cursor else "动效包"
    bw = 54
    _draw_rounded(draw, (x0 + 16, y0 + 14, x0 + 16 + bw, y0 + 36), 11, fill=badge_bg)
    draw.text((x0 + 16 + bw // 2, y0 + 25), badge_txt, font=fonts["tiny"], fill=badge_fg, anchor="mm")

    draw.text((x0 + 16 + bw + 8, y0 + 25), item["name"], font=fonts["small_sb"], fill=(22, 32, 29), anchor="lm")
    draw.text((x1 - 16, y0 + 25), f"v{item['version']}", font=fonts["tiny"], fill=(116, 130, 126), anchor="rm")

    # Meta subtitle
    meta = f"{item['author']} · " + (item.get("desc", "") if is_cursor else f"包含动效（{item.get('motion_count', 0)}）")
    draw.text((x0 + 16, y0 + 50), meta, font=fonts["tiny"], fill=(102, 116, 112), anchor="lm")

    # Body: real preview PNG for cursor packs, dashed chip box (NO corner label) for motion packs
    bx0, by0, bx1, by1 = x0 + 16, y0 + 66, x1 - 16, y1 - 48
    if is_cursor:
        _draw_rounded(draw, (bx0, by0, bx1, by1), 10, fill=(246, 248, 247, 255), outline=(228, 235, 232, 255))
        prev = item.get("preview")
        if prev is not None:
            pw, ph = bx1 - bx0 - 8, by1 - by0 - 8
            ratio = min(pw / prev.width, ph / prev.height)
            rw, rh = max(1, int(prev.width * ratio)), max(1, int(prev.height * ratio))
            resized = prev.resize((rw, rh), Image.Resampling.LANCZOS)
            img.paste(resized, (bx0 + (bx1 - bx0 - rw) // 2, by0 + (by1 - by0 - rh) // 2), resized)
        else:
            draw.text(((bx0 + bx1) // 2, (by0 + by1) // 2), "异步加载预览图…", font=fonts["tiny"], fill=(138, 150, 146), anchor="mm")
    else:
        _draw_dashed_round_rect(draw, (bx0, by0, bx1, by1), (186, 198, 194, 255))
        cx, cy = bx0 + 10, by0 + 10
        row_h = 26
        max_x = bx1 - 10
        for mname in item.get("motion_names", []):
            tw = int(draw.textlength(mname, font=fonts["tiny"])) + 18
            if cx + tw > max_x:
                cx = bx0 + 10
                cy += row_h
            if cy + 20 > by1 - 6:
                break
            _draw_rounded(draw, (cx, cy, cx + tw, cy + 21), 10, fill=(241, 246, 244, 255), outline=(218, 228, 224, 255))
            draw.text((cx + tw // 2, cy + 10.5), mname, font=fonts["tiny"], fill=(46, 62, 58), anchor="mm")
            cx += tw + 6

    # Action button
    abx1, aby1 = x1 - 16, y1 - 12
    abx0, aby0 = abx1 - 92, aby1 - 28
    if btn_state == "installed":
        _draw_rounded(draw, (abx0, aby0, abx1, aby1), 14, fill=(230, 246, 240, 255), outline=(170, 222, 204, 255))
        draw.text(((abx0 + abx1) // 2, (aby0 + aby1) // 2), "已安装", font=fonts["tiny"], fill=(20, 122, 96), anchor="mm")
    elif btn_state == "installing":
        _draw_rounded(draw, (abx0, aby0, abx1, aby1), 14, fill=(235, 241, 239, 255), outline=(188, 210, 202, 255))
        pw = int((abx1 - abx0) * _clamp01(progress))
        if pw > 10:
            _draw_rounded(draw, (abx0, aby0, abx0 + pw, aby1), 14, fill=(46, 169, 140, 255))
        draw.text(((abx0 + abx1) // 2, (aby0 + aby1) // 2), "校验中…", font=fonts["tiny"], fill=(24, 62, 52), anchor="mm")
    else:
        fill = (38, 148, 122, 255) if btn_state == "hover" else (46, 169, 140, 255)
        _draw_rounded(draw, (abx0, aby0, abx1, aby1), 14, fill=fill)
        draw.text(((abx0 + abx1) // 2, (aby0 + aby1) // 2), "安装", font=fonts["tiny"], fill=(255, 255, 255), anchor="mm")

    # Left footer metadata
    draw.text((x0 + 16, y1 - 26), "SHA-256 校验 · 热重载", font=fonts["tiny"], fill=(138, 150, 146), anchor="lm")


def marketplace_scene_frame(
    local_t: float,
    pack: dict[str, Any],
    tokens: dict[str, gpa.Rgb],
    fonts: dict[str, Any],
    static_mode: bool = False,
) -> Image.Image:
    cache = _get_cache(pack, tokens)
    img = cache["bg"].copy().convert("RGBA")
    draw = ImageDraw.Draw(img, "RGBA")

    # Header
    draw.text((W // 2, 48), "社区市场 · 一键浏览与安装拓展包", font=fonts["h2"], fill=(18, 30, 27), anchor="mm")
    draw.text((W // 2, 82), "分页浏览 · 异步预览 · SHA-256 校验 · 一键安装与更新", font=fonts["small"], fill=(90, 108, 102), anchor="mm")

    # Main dashboard container
    wx0, wy0, wx1, wy1 = 76, 114, W - 76, H - 56
    _draw_rounded(draw, (wx0, wy0 + 8, wx1, wy1 + 8), 22, fill=(200, 216, 210, 130))
    _draw_rounded(draw, (wx0, wy0, wx1, wy1), 22, fill=(247, 250, 249, 250), outline=(210, 224, 219, 255), width=1)

    # Top toolbar: large sub_tab_bar-style segmented pills
    bar_y = wy0 + 34
    seg_x0, seg_y0, seg_x1, seg_y1 = wx0 + 24, bar_y - 20, wx0 + 420, bar_y + 20
    _draw_rounded(draw, (seg_x0, seg_y0, seg_x1, seg_y1), 20, fill=(232, 240, 237, 255))
    pills = [("全部 (10)", True), ("光标包 (8)", False), ("动效包 (2)", False)]
    seg_w = (seg_x1 - seg_x0 - 8) // len(pills)
    for idx_p, (label, active) in enumerate(pills):
        px0 = seg_x0 + 4 + idx_p * seg_w
        px1 = px0 + seg_w
        if active:
            _draw_rounded(draw, (px0, seg_y0 + 4, px1, seg_y1 - 4), 16, fill=(46, 169, 140, 255))
        draw.text(((px0 + px1) // 2, bar_y), label, font=fonts["small_sb"] if active else fonts["small"], fill=(255, 255, 255) if active else (60, 76, 72), anchor="mm")

    # Right toolbar: refresh + pagination indicator
    _draw_rounded(draw, (wx1 - 112, bar_y - 16, wx1 - 24, bar_y + 16), 16, fill=(235, 242, 239, 255), outline=(212, 224, 220, 255))
    draw.text((wx1 - 68, bar_y), "刷新列表", font=fonts["tiny"], fill=(42, 68, 60), anchor="mm")
    _draw_rounded(draw, (wx1 - 278, bar_y - 16, wx1 - 122, bar_y + 16), 16, fill=(255, 255, 255, 255), outline=(218, 228, 224, 255))
    draw.text((wx1 - 200, bar_y), "第 1 / 1 页 · 10/页", font=fonts["tiny"], fill=(82, 98, 94), anchor="mm")

    # 3 x 2 card grid
    items = cache["items"]
    cols, rows = 3, 2
    gx0, gy0 = wx0 + 24, wy0 + 60
    gap_x, gap_y = 18, 16
    cw = (wx1 - wx0 - 48 - gap_x * (cols - 1)) // cols
    ch = 208

    card_boxes = []
    for i, item in enumerate(items):
        r, c = divmod(i, cols)
        cx0 = gx0 + c * (cw + gap_x)
        cy0 = gy0 + r * (ch + gap_y)
        if not static_mode:
            enter = _ease_out((local_t - i * 0.08) / 0.45)
            cy0 += int((1.0 - enter) * 22)
        box = (cx0, cy0, cx0 + cw, cy0 + ch)
        card_boxes.append(box)

        state = "installed" if item.get("installed") else "default"
        prog = 0.0
        if not static_mode and i == 1:
            if 1.95 <= local_t < 2.25:
                state = "hover"
            elif 2.25 <= local_t < 3.45:
                state = "installing"
                prog = (local_t - 2.25) / 1.2
            elif local_t >= 3.45:
                state = "installed"
        _draw_pack_card(img, draw, box, item, fonts, btn_state=state, progress=prog)

    # Bottom caption pills
    foot_y = H - 28
    draw.text(
        (W // 2, foot_y),
        "Fluctus Community Packs · 双击或拖拽导入 · 右键筹码可删除 · 仅警告式版本提示",
        font=fonts["tiny"],
        fill=(96, 114, 108),
        anchor="mm",
    )

    # Animated cursor clicking "安装" on card 1 (Star Byte) and popping preview lightbox on card 0
    if not static_mode:
        # Target install button on card 1
        c1 = card_boxes[1]
        tx, ty = c1[2] - 62, c1[3] - 26
        # Target preview box on card 0
        c0 = card_boxes[0]
        lx, ly = (c0[0] + c0[2]) // 2, c0[1] + 106

        if local_t < 1.95:
            u = _ease_in_out((local_t - 0.5) / 1.35)
            cur_x, cur_y = _lerp(240, tx, u), _lerp(600, ty, u)
            sprite = cache["cursor_normal"] if u < 0.72 else cache["cursor_pointer"]
        elif local_t < 3.7:
            cur_x, cur_y = tx, ty
            sprite = cache["cursor_pointer"]
        else:
            u = _ease_in_out((local_t - 3.7) / 0.8)
            cur_x, cur_y = _lerp(tx, lx, u), _lerp(ty, ly, u)
            sprite = cache["cursor_pointer"]

        img.paste(sprite, (int(cur_x - 10), int(cur_y - 6)), sprite)

        # Lightbox overlay briefly showing crisp preview enlargement
        if local_t >= 4.55:
            alpha = _ease_out((local_t - 4.55) / 0.35)
            prev = items[0].get("preview")
            if prev is not None:
                dim = Image.new("RGBA", (W, H), (16, 26, 23, int(110 * alpha)))
                img = Image.alpha_composite(img, dim)
                mw, mh = 920, int(920 * prev.height / prev.width)
                mx0, my0 = (W - mw) // 2, (H - mh) // 2
                ov = Image.new("RGBA", (W, H), (0, 0, 0, 0))
                od = ImageDraw.Draw(ov, "RGBA")
                _draw_rounded(od, (mx0 - 18, my0 - 44, mx0 + mw + 18, my0 + mh + 22), 20, fill=(255, 255, 255, int(252 * alpha)), outline=(210, 224, 219, int(255 * alpha)))
                od.text((mx0, my0 - 20), "Filide Cursor · 浅色主题预览灯箱", font=fonts["small_sb"], fill=(22, 34, 30, int(255 * alpha)), anchor="lm")
                resized = prev.resize((mw, mh), Image.Resampling.LANCZOS)
                if alpha < 1.0:
                    a = resized.getchannel("A").point(lambda v: int(v * alpha))
                    resized.putalpha(a)
                ov.paste(resized, (mx0, my0), resized)
                img = Image.alpha_composite(img, ov)

    return img


def main() -> None:
    pack = gpa.load_pack()
    tokens = gpa.resolve_palette_tokens(AURORA_SEED, "light")
    fonts = {
        "h2": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 32),
        "small_sb": ImageFont.truetype(str(gpa.FONT_SEMIBOLD), 15),
        "small": ImageFont.truetype(str(gpa.FONT_REGULAR), 15),
        "tiny": ImageFont.truetype(str(gpa.FONT_REGULAR), 13),
    }
    OUT_PNG.parent.mkdir(parents=True, exist_ok=True)
    img = marketplace_scene_frame(0.0, pack, tokens, fonts, static_mode=True).convert("RGB")
    img.save(OUT_PNG, optimize=True)
    print(f"Saved {OUT_PNG} ({OUT_PNG.stat().st_size / 1024:.1f} KB)")


if __name__ == "__main__":
    main()
