pub fn colorize_cursor_color(color: [u8; 3], seed: [u8; 3]) -> [u8; 3] {
    let (hue, saturation, lightness) = rgb_to_hsl(seed);
    if color == [5, 150, 105] || color == [16, 185, 129] {
        return seed;
    }
    if color == [15, 30, 50] {
        return hsl_to_rgb(hue, saturation * 0.38, 0.14);
    }
    let shade = match color {
        [52, 211, 153] => (0.20, 0.90),
        [167, 243, 208] => (0.50, 0.58),
        [209, 250, 229] => (0.60, 0.45),
        _ => return color,
    };

    hsl_to_rgb(hue, saturation * shade.1, (lightness + shade.0).min(0.97))
}

fn rgb_to_hsl([red, green, blue]: [u8; 3]) -> (f32, f32, f32) {
    let red = red as f32 / 255.0;
    let green = green as f32 / 255.0;
    let blue = blue as f32 / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let lightness = (max + min) * 0.5;

    if delta <= f32::EPSILON {
        return (0.0, 0.0, lightness);
    }

    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    let hue = if max == red {
        60.0 * ((green - blue) / delta).rem_euclid(6.0)
    } else if max == green {
        60.0 * ((blue - red) / delta + 2.0)
    } else {
        60.0 * ((red - green) / delta + 4.0)
    };
    (hue, saturation, lightness)
}

fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let hue_sector = hue / 60.0;
    let secondary = chroma * (1.0 - (hue_sector.rem_euclid(2.0) - 1.0).abs());
    let (red, green, blue) = match hue_sector as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let offset = lightness - chroma * 0.5;
    [
        ((red + offset) * 255.0).round() as u8,
        ((green + offset) * 255.0).round() as u8,
        ((blue + offset) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::colorize_cursor_color;

    #[test]
    fn seed_recolors_brand_accents_but_preserves_semantic_colors() {
        let seed = [210, 48, 112];
        assert_eq!(colorize_cursor_color([5, 150, 105], seed), seed);
        assert_ne!(colorize_cursor_color([52, 211, 153], seed), [52, 211, 153]);
        assert_ne!(colorize_cursor_color([15, 30, 50], seed), [15, 30, 50]);
        assert_eq!(colorize_cursor_color([239, 68, 68], seed), [239, 68, 68]);
        assert_eq!(
            colorize_cursor_color([255, 255, 255], seed),
            [255, 255, 255]
        );
    }
}
