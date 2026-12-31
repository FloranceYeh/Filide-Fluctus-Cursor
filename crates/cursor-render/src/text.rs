//! Built-in `FilideFontSC` font data and lightweight anti-aliased text rasterization
//! for dynamic attachment widgets (e.g. digital clocks, input language badges, counters).

use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use cursor_core::AttachmentTextWeight;
use tiny_skia::{Pixmap, Transform};

/// Embedded `FilideFontSC-Regular.ttf` shared with `cursor-gui` (embedded once).
pub const FILIDE_SC_REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/FilideFontSC-Regular.ttf");
/// Embedded `FilideFontSC-SemiBold.ttf` shared with `cursor-gui` (embedded once).
pub const FILIDE_SC_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/FilideFontSC-SemiBold.ttf");

static FONT_REGULAR: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
static FONT_SEMIBOLD: OnceLock<Option<FontRef<'static>>> = OnceLock::new();

fn font_for_weight(weight: AttachmentTextWeight) -> Option<&'static FontRef<'static>> {
    match weight {
        AttachmentTextWeight::Regular => FONT_REGULAR
            .get_or_init(|| FontRef::try_from_slice(FILIDE_SC_REGULAR).ok())
            .as_ref(),
        AttachmentTextWeight::SemiBold => FONT_SEMIBOLD
            .get_or_init(|| FontRef::try_from_slice(FILIDE_SC_SEMIBOLD).ok())
            .as_ref(),
    }
}

/// Draws `text` centered at `(center_x, center_y)` in local attachment coordinates,
/// mapped into `pixmap` pixel space by `xf`.
///
/// Uses `ab_glyph` for crisp coverage masks and blends directly into premultiplied RGBA.
#[allow(clippy::too_many_arguments)]
pub fn draw_centered_text(
    pixmap: &mut Pixmap,
    text: &str,
    center_x: f32,
    center_y: f32,
    font_size: f32,
    weight: AttachmentTextWeight,
    color_rgba: [u8; 4],
    xf: Transform,
    dirty_bounds: &mut Option<[f32; 4]>,
) {
    if text.is_empty() || color_rgba[3] == 0 {
        return;
    }
    let Some(font) = font_for_weight(weight) else {
        return;
    };

    // Derive effective uniform pixel scale from the attachment transform matrix.
    let scale_x = (xf.sx * xf.sx + xf.ky * xf.ky).sqrt();
    let scale_y = (xf.kx * xf.kx + xf.sy * xf.sy).sqrt();
    let effective_scale = ((scale_x + scale_y) * 0.5).max(0.05);
    let px_size = (font_size * effective_scale).clamp(4.0, 256.0);
    let scaled = font.as_scaled(PxScale::from(px_size));

    let mut total_w = 0.0_f32;
    let mut prev_id = None;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_id {
            total_w += scaled.kern(prev, gid);
        }
        total_w += scaled.h_advance(gid);
        prev_id = Some(gid);
    }
    if total_w <= 0.0 {
        return;
    }

    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let visual_mid_offset = (ascent + descent) * 0.5;

    let mut pt = tiny_skia::Point::from_xy(center_x, center_y);
    xf.map_point(&mut pt);
    let baseline_y = pt.y + visual_mid_offset;
    let mut cursor_x = pt.x - total_w * 0.5;

    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();

    let src_r = color_rgba[0] as f32 / 255.0;
    let src_g = color_rgba[1] as f32 / 255.0;
    let src_b = color_rgba[2] as f32 / 255.0;
    let src_a = color_rgba[3] as f32 / 255.0;

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    let mut prev_id = None;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_id {
            cursor_x += scaled.kern(prev, gid);
        }
        let glyph = gid.with_scale_and_position(
            PxScale::from(px_size),
            ab_glyph::point(cursor_x, baseline_y),
        );
        cursor_x += scaled.h_advance(gid);
        prev_id = Some(gid);

        let Some(outlined) = font.outline_glyph(glyph) else {
            continue;
        };
        let bounds = outlined.px_bounds();
        let ox = bounds.min.x.floor() as i32;
        let oy = bounds.min.y.floor() as i32;

        outlined.draw(|gx, gy, coverage| {
            if coverage <= 0.001 {
                return;
            }
            let px = ox + gx as i32;
            let py = oy + gy as i32;
            if px < 0 || py < 0 || px >= width || py >= height {
                return;
            }
            let alpha = (src_a * coverage).clamp(0.0, 1.0);
            if alpha <= 0.001 {
                return;
            }
            let idx = ((py * width + px) * 4) as usize;
            let inv_a = 1.0 - alpha;

            let dst_r = data[idx] as f32 / 255.0;
            let dst_g = data[idx + 1] as f32 / 255.0;
            let dst_b = data[idx + 2] as f32 / 255.0;
            let dst_a = data[idx + 3] as f32 / 255.0;

            let out_r = (src_r * alpha + dst_r * inv_a).clamp(0.0, 1.0);
            let out_g = (src_g * alpha + dst_g * inv_a).clamp(0.0, 1.0);
            let out_b = (src_b * alpha + dst_b * inv_a).clamp(0.0, 1.0);
            let out_a = (alpha + dst_a * inv_a).clamp(0.0, 1.0);

            data[idx] = (out_r * 255.0 + 0.5) as u8;
            data[idx + 1] = (out_g * 255.0 + 0.5) as u8;
            data[idx + 2] = (out_b * 255.0 + 0.5) as u8;
            data[idx + 3] = (out_a * 255.0 + 0.5) as u8;

            let fx = px as f32;
            let fy = py as f32;
            min_x = min_x.min(fx);
            min_y = min_y.min(fy);
            max_x = max_x.max(fx + 1.0);
            max_y = max_y.max(fy + 1.0);
        });
    }

    if min_x.is_finite() {
        *dirty_bounds = Some(match *dirty_bounds {
            Some([bx0, by0, bx1, by1]) => [
                bx0.min(min_x),
                by0.min(min_y),
                bx1.max(max_x),
                by1.max(max_y),
            ],
            None => [min_x, min_y, max_x, max_y],
        });
    }
}

/// Reads the current local wall-clock time without external date/time crates.
pub fn local_clock_now() -> cursor_core::LocalClockTime {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let subsec = dur.subsec_nanos() as f32 / 1_000_000_000.0;
    platform_local_time(dur.as_secs() as i64, subsec)
}

#[cfg(unix)]
fn platform_local_time(epoch_secs: i64, subsec: f32) -> cursor_core::LocalClockTime {
    #[repr(C)]
    #[derive(Default)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: isize,
        tm_zone: *const u8,
    }
    extern "C" {
        fn localtime_r(timep: *const isize, result: *mut Tm) -> *mut Tm;
    }
    let t = epoch_secs as isize;
    let mut tm = Tm::default();
    // SAFETY: `t` and `tm` are valid stack locals for `localtime_r`.
    let res = unsafe { localtime_r(&t, &mut tm) };
    if res.is_null() {
        return utc_from_epoch(epoch_secs, subsec);
    }
    cursor_core::LocalClockTime {
        year: tm.tm_year + 1900,
        month: (tm.tm_mon + 1).max(1) as u32,
        day: tm.tm_mday.max(1) as u32,
        hour: tm.tm_hour.clamp(0, 23) as u32,
        minute: tm.tm_min.clamp(0, 59) as u32,
        second: tm.tm_sec.clamp(0, 59) as u32,
        subsec,
    }
}

#[cfg(windows)]
fn platform_local_time(_epoch_secs: i64, _subsec: f32) -> cursor_core::LocalClockTime {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        w_year: u16,
        w_month: u16,
        w_day_of_week: u16,
        w_day: u16,
        w_hour: u16,
        w_minute: u16,
        w_second: u16,
        w_milliseconds: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin::default();
    // SAFETY: `st` is a valid initialized stack struct passed to `GetLocalTime`.
    unsafe { GetLocalTime(&mut st) };
    cursor_core::LocalClockTime {
        year: i32::from(st.w_year),
        month: u32::from(st.w_month),
        day: u32::from(st.w_day),
        hour: u32::from(st.w_hour),
        minute: u32::from(st.w_minute),
        second: u32::from(st.w_second),
        subsec: f32::from(st.w_milliseconds) / 1000.0,
    }
}

#[cfg(not(any(unix, windows)))]
fn platform_local_time(epoch_secs: i64, subsec: f32) -> cursor_core::LocalClockTime {
    utc_from_epoch(epoch_secs, subsec)
}

#[cfg(not(windows))]
fn utc_from_epoch(epoch_secs: i64, subsec: f32) -> cursor_core::LocalClockTime {
    let days = epoch_secs.div_euclid(86_400);
    let secs_of_day = epoch_secs.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(month <= 2)) as i32;
    cursor_core::LocalClockTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        subsec,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_digital_clock_text_with_builtin_filide_font() {
        let mut pixmap = Pixmap::new(64, 32).unwrap_or_else(|| unreachable!());
        let mut dirty = None;
        draw_centered_text(
            &mut pixmap,
            "12:34",
            32.0,
            16.0,
            12.0,
            AttachmentTextWeight::SemiBold,
            [255, 255, 255, 255],
            Transform::identity(),
            &mut dirty,
        );
        let non_zero = pixmap.pixels().iter().filter(|p| p.alpha() > 0).count();
        assert!(
            non_zero > 20,
            "expected rendered text pixels, got {non_zero}"
        );
        assert!(dirty.is_some());
    }
}
