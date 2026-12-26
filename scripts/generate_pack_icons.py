"""Generate matching rounded line-art multi-size .ico icons for .ffcpack and .ffmpack."""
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


def filide_cursor_pts(cx, cy, scale, angle_deg=0.0):
    raw = [
        (-0.34, -0.45),
        (0.36, -0.02),
        (0.20, 0.41),
        (-0.34, 0.34),
    ]
    radii = [0.14, 0.16, 0.16, 0.15]
    pts = rounded_poly(raw, radii, steps=28)
    rad = math.radians(angle_deg)
    ca, sa = math.cos(rad), math.sin(rad)
    return [(cx + (x * ca - y * sa) * scale, cy + (x * sa + y * ca) * scale) for x, y in pts]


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

    # Crisp centered FIlide Cursor silhouette (matches app-icon.png)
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

    # Lead FIlide Cursor silhouette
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


def save_ico(img: Image.Image, path: Path):
    base = img.resize((256, 256), Image.Resampling.LANCZOS)
    base.save(path, format="ICO", sizes=[(s, s) for s in SIZES])
    print(f"Saved {path} ({path.stat().st_size} bytes)")


def main():
    ffc = draw_ffcpack_icon()
    ffm = draw_ffmpack_icon()

    save_ico(ffc, REPO_ASSETS / "ffcpack-file-icon.ico")
    save_ico(ffm, REPO_ASSETS / "ffmpack-file-icon.ico")

    # Save preview sheet
    sheet = Image.new("RGBA", (1120, 620), (244, 246, 245, 255))
    sd = ImageDraw.Draw(sheet)
    sd.rounded_rectangle([32, 32, 544, 460], radius=28, fill=(255, 255, 255, 255), outline=(218, 226, 222, 255), width=2)
    sheet.alpha_composite(ffc.resize((320, 320), Image.Resampling.LANCZOS), (128, 66))
    sd.rounded_rectangle([576, 32, 1088, 460], radius=28, fill=(255, 255, 255, 255), outline=(218, 226, 222, 255), width=2)
    sheet.alpha_composite(ffm.resize((320, 320), Image.Resampling.LANCZOS), (672, 66))
    sd.rounded_rectangle([32, 484, 1088, 592], radius=24, fill=(24, 32, 30, 255))
    x = 96
    for icon in (ffc, ffm):
        for s in (64, 48, 32, 24):
            sheet.alpha_composite(icon.resize((s, s), Image.Resampling.LANCZOS), (x, 538 - s // 2))
            x += s + 44
        x += 120
    preview = Path("/working_dir/c_2a7398aef04f643a/artifacts/file_generation/ttl=63d/output/pack-icons-preview.png")
    sheet.convert("RGB").save(preview, format="PNG")
    print(f"Saved preview: {preview}")


if __name__ == "__main__":
    main()
