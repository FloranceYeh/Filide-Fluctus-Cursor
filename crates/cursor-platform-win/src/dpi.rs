/// Converts physical screen pixels to DPI-independent pixels (DIPs).
#[inline]
pub fn px_to_dip(px: f32, dpi: u32) -> f32 {
    if dpi == 0 {
        return px;
    }
    px * 96.0 / dpi as f32
}

/// Converts DPI-independent pixels (DIPs) to physical screen pixels.
#[inline]
pub fn dip_to_px(dip: f32, dpi: u32) -> f32 {
    if dpi == 0 {
        return dip;
    }
    dip * dpi as f32 / 96.0
}
