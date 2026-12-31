"""Generate matching rounded line-art multi-size .ico icons for .ffcpack, .ffmpack, and .ffapack."""
import json
import math
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
REPO_ASSETS = ROOT / "assets"
SIZES = [16, 24, 32, 48, 64, 128, 256]
CANVAS = 1024


def rounded_poly(points, radii, steps=24):
    out = []
    n = len(points)
    for i in range(n):
        p_prev = points[(i - 1) % n]
        p_curr = points[i]
        p_next = points[(i + 1) % n]
        r = radii[i] if isinstance(radii, (list, tuple)) else radii

        v1 = (p_prev[0] - p_curr[0], p_prev[1] - p_curr[1])
        v2 = (p_next[0] - p_curr[0], p_next[1] - p_curr[1])
        l1 = math.hypot(*v1)
        l2 = math.hypot(*v2)
        d = min(r, l1 * 0.45, l2 * 0.45)

        u1 = (v1[0] / l1, v1[1] / l1)
        u2 = (v2[0] / l2, v2[1] / l2)

        a = (p_curr[0] + u1[0] * d, p_curr[1] + u1[1] * d)
        b = (p_curr[0] + u2[0] * d, p_curr[1] + u2[1] * d)

        for s in range(steps + 1):
            t = s / steps
            mt = 1.0 - t
            x = mt * mt * a[0] + 2 * mt * t * p_curr[0] + t * t * b[0]
            y = mt * mt * a[1] + 2 * mt * t * p_curr[1] + t * t * b[1]
            out.append((x, y))
    return out


def _load_builtin_normal_cursor_pts():
    pack_path = REPO_ASSETS / "packs" / "filide-cursor.ffcpack"
    data = json.loads(pack_path.read_text(encoding="utf-8"))
    cmds = data["cursors"]["light"]["normal"]["shapes"][0]["cmds"]
    pts = []
    curr = (0.0, 0.0)
    steps = 28
    for cmd in cmds:
        op = cmd["op"]
        if op == "M":
            curr = (float(cmd["p"][0]), float(cmd["p"][1]))
            pts.append(curr)
        elif op == "L":
            nxt = (float(cmd["p"][0]), float(cmd["p"][1]))
            pts.append(nxt)
            curr = nxt
        elif op == "Q":
            c = (float(cmd["c"][0]), float(cmd["c"][1]))
            nxt = (float(cmd["p"][0]), float(cmd["p"][1]))
            for s in range(1, steps + 1):
                t = s / steps
                mt = 1.0 - t
                x = mt * mt * curr[0] + 2 * mt * t * c[0] + t * t * nxt[0]
                y = mt * mt * curr[1] + 2 * mt * t * c[1] + t * t * nxt[1]
                pts.append((x, y))
            curr = nxt
        elif op == "Z":
            break
    xs = [x for x, _ in pts]
    ys = [y for _, y in pts]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    mid_x = (min_x + max_x) * 0.5
    mid_y = (min_y + max_y) * 0.5
    norm_span = max(max_x - min_x, max_y - min_y)
    return [((x - mid_x) / norm_span, (y - mid_y) / norm_span) for x, y in pts]


_NORMAL_CURSOR_UNIT_PTS = _load_builtin_normal_cursor_pts()


def filide_cursor_pts(cx, cy, scale, angle_deg=0.0):
    s = scale * 0.84
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)
    return [
        (cx + (x * ca - y * sa) * s, cy + (x * sa + y * ca) * s)
        for x, y in _NORMAL_CURSOR_UNIT_PTS
    ]


def smooth_closed_stroke(draw: ImageDraw.ImageDraw, pts, color, width):
    """Draw a mathematically smooth closed thick stroke with zero corner notches."""
    r = width * 0.5
    n = len(pts)
    for i in range(n):
        x0, y0 = pts[i]
        x1, y1 = pts[(i + 1) % n]
        seg_len = math.hypot(x1 - x0, y1 - y0)
        steps = max(1, int(seg_len / 2.5))
        for s in range(steps):
            t = s / steps
            x = x0 + (x1 - x0) * t
            y = y0 + (y1 - y0) * t
            draw.ellipse([x - r, y - r, x + r, y + r], fill=color)


def smooth_arc(draw: ImageDraw.ImageDraw, cx, cy, radius, start_deg, end_deg, color, width):
    r = width * 0.5
    steps = max(24, int(abs(end_deg - start_deg) * 1.5))
    for i in range(steps + 1):
        a = math.radians(start_deg + (end_deg - start_deg) * (i / steps))
        x = cx + math.cos(a) * radius
        y = cy + math.sin(a) * radius
        draw.ellipse([x - r, y - r, x + r, y + r], fill=color)


def make_folder_base(back_fill, back_stroke, tab_accent, front_fill, front_stroke, shadow_col):
    img = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    # Soft ground shadow
    d.rounded_rectangle([128, 838, 896, 916], radius=39, fill=shadow_col)

    # Back folder body with rounded top-left tab
    back_pts = [
        (108, 176),
        (430, 176),
        (500, 268),
        (916, 268),
        (916, 868),
        (108, 868),
    ]
    back_radii = [68, 56, 46, 68, 84, 84]
    bpoly = rounded_poly(back_pts, back_radii, steps=24)
    d.polygon(bpoly, fill=back_fill)
    smooth_closed_stroke(d, bpoly, back_stroke, width=30)

    # Inner crisp sheet peeking neatly above the front flap
    d.rounded_rectangle([168, 298, 856, 458], radius=36, fill=tab_accent)

    # Front rounded card flap
    d.rounded_rectangle([108, 344, 916, 872], radius=88, fill=front_fill)
    d.rounded_rectangle([108, 344, 916, 872], radius=88, outline=front_stroke, width=34)

    return img


def draw_ffcpack_icon():
    img = make_folder_base(
        back_fill=(167, 243, 208, 255),     # emerald-200
        back_stroke=(15, 46, 38, 255),      # deep pine ink
        tab_accent=(236, 253, 245, 255),    # emerald-50
        front_fill=(248, 253, 250, 255),    # crisp mint-white
        front_stroke=(15, 46, 38, 255),     # deep pine ink
        shadow_col=(15, 46, 38, 28),
    )
    d = ImageDraw.Draw(img)

    # Subtle 3-dot static pack accent in upper-left
    dot_col = (5, 150, 105, 65)
    for cx, cy in [(226, 454), (274, 454), (226, 502)]:
        d.ellipse([cx - 12, cy - 12, cx + 12, cy + 12], fill=dot_col)

    # Soft emerald offset backing
    shadow_pts = filide_cursor_pts(534, 622, 345, angle_deg=-4.0)
    d.polygon(shadow_pts, fill=(110, 231, 183, 185))

    # Crisp centered Filide Cursor silhouette (matches app-icon.png)
    main_pts = filide_cursor_pts(512, 604, 345, angle_deg=-4.0)
    d.polygon(main_pts, fill=(255, 255, 255, 255))
    smooth_closed_stroke(d, main_pts, (5, 150, 105, 255), width=36)

    return img


def draw_ffmpack_icon():
    img = make_folder_base(
        back_fill=(186, 230, 253, 255),     # sky-200
        back_stroke=(12, 45, 72, 255),      # deep slate-blue ink
        tab_accent=(240, 249, 255, 255),    # sky-50
        front_fill=(248, 252, 255, 255),    # crisp sky-white
        front_stroke=(12, 45, 72, 255),     # deep slate-blue ink
        shadow_col=(12, 45, 72, 28),
    )
    d = ImageDraw.Draw(img)

    # Single smooth Fluctus wave arc with the dot centered mathematically on the curve
    arc_cx, arc_cy, arc_r = 430, 616, 192
    smooth_arc(d, arc_cx, arc_cy, arc_r, 128, 210, (14, 165, 233, 165), width=26)

    # Trailing ghost echo pointers
    ghost2 = filide_cursor_pts(414, 654, 265, angle_deg=-20.0)
    d.polygon(ghost2, fill=(186, 230, 253, 135))
    smooth_closed_stroke(d, ghost2, (14, 165, 233, 115), width=20)

    ghost1 = filide_cursor_pts(494, 624, 295, angle_deg=-10.0)
    d.polygon(ghost1, fill=(125, 211, 252, 175))
    smooth_closed_stroke(d, ghost1, (2, 132, 199, 180), width=24)

    # Lead Filide Cursor silhouette
    lead_pts = filide_cursor_pts(586, 594, 318, angle_deg=4.0)
    d.polygon(lead_pts, fill=(255, 255, 255, 255))
    smooth_closed_stroke(d, lead_pts, (2, 132, 199, 255), width=34)

    # Motion spark dot positioned mathematically on the arc curve
    dot_a = math.radians(156.0)
    dx = arc_cx + math.cos(dot_a) * arc_r
    dy = arc_cy + math.sin(dot_a) * arc_r
    dr = 24
    d.ellipse([dx - dr, dy - dr, dx + dr, dy + dr], fill=(2, 132, 199, 255))
    return img




def four_point_star(cx, cy, r_outer, r_inner):
    pts = []
    for i in range(8):
        angle = math.radians(i * 45.0 - 90.0)
        r = r_outer if i % 2 == 0 else r_inner
        pts.append((cx + math.cos(angle) * r, cy + math.sin(angle) * r))
    return pts


def draw_ffapack_icon():
    img = make_folder_base(
        back_fill=(221, 214, 254, 255),     # violet-200
        back_stroke=(46, 16, 101, 255),     # deep plum ink
        tab_accent=(245, 243, 255, 255),    # violet-50
        front_fill=(252, 250, 255, 255),    # crisp lavender-white
        front_stroke=(46, 16, 101, 255),    # deep plum ink
        shadow_col=(46, 16, 101, 28),
    )
    d = ImageDraw.Draw(img)

    # Soft violet offset backing (exact same cursor position & scale as ffcpack)
    shadow_pts = filide_cursor_pts(534, 622, 345, angle_deg=-4.0)
    d.polygon(shadow_pts, fill=(196, 181, 253, 185))

    # Crisp centered Filide Cursor silhouette (matches ffcpack)
    main_pts = filide_cursor_pts(512, 604, 345, angle_deg=-4.0)
    d.polygon(main_pts, fill=(255, 255, 255, 255))
    smooth_closed_stroke(d, main_pts, (124, 58, 237, 255), width=36)

    # Bottom-left 4-point star attachment accent
    star_pts = four_point_star(276, 704, 68, 22)
    star_shadow = [(x + 8, y + 8) for x, y in star_pts]
    d.polygon(star_shadow, fill=(196, 181, 253, 175))
    d.polygon(star_pts, fill=(255, 255, 255, 255))
    smooth_closed_stroke(d, star_pts, (124, 58, 237, 255), width=20)

    # Top-right small circle attachment accent
    ocx, ocy, orad = 746, 488, 38
    d.ellipse(
        [ocx - orad + 8, ocy - orad + 8, ocx + orad + 8, ocy + orad + 8],
        fill=(196, 181, 253, 175),
    )
    d.ellipse(
        [ocx - orad, ocy - orad, ocx + orad, ocy + orad],
        fill=(255, 255, 255, 255),
        outline=(124, 58, 237, 255),
        width=20,
    )

    return img

def save_ico(img: Image.Image, path: Path):
    base = img.resize((256, 256), Image.Resampling.LANCZOS)
    base.save(path, format="ICO", sizes=[(s, s) for s in SIZES])
    print(f"Saved {path} ({path.stat().st_size} bytes)")


def main():
    ffc = draw_ffcpack_icon()
    ffm = draw_ffmpack_icon()
    ffa = draw_ffapack_icon()

    save_ico(ffc, REPO_ASSETS / "ffcpack-file-icon.ico")
    save_ico(ffm, REPO_ASSETS / "ffmpack-file-icon.ico")
    save_ico(ffa, REPO_ASSETS / "ffapack-file-icon.ico")

    # Save preview sheet (all 3 pack icons side-by-side)
    sheet = Image.new("RGBA", (1664, 620), (244, 246, 245, 255))
    sd = ImageDraw.Draw(sheet)
    for idx, icon in enumerate((ffc, ffm, ffa)):
        left = 32 + idx * 544
        sd.rounded_rectangle([left, 32, left + 512, 460], radius=28, fill=(255, 255, 255, 255), outline=(218, 226, 222, 255), width=2)
        sheet.alpha_composite(icon.resize((320, 320), Image.Resampling.LANCZOS), (left + 96, 66))
    sd.rounded_rectangle([32, 484, 1632, 592], radius=24, fill=(24, 32, 30, 255))
    x = 96
    for icon in (ffc, ffm, ffa):
        for s in (64, 48, 32, 24):
            sheet.alpha_composite(icon.resize((s, s), Image.Resampling.LANCZOS), (x, 538 - s // 2))
            x += s + 44
        x += 120
    preview = Path("/working_dir/c_2a7398aef04f643a/artifacts/file_generation/ttl=63d/output/pack-icons-preview.png")
    sheet.convert("RGB").save(preview, format="PNG")
    print(f"Saved preview: {preview}")


if __name__ == "__main__":
    main()
