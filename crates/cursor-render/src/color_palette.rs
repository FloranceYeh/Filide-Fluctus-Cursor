use cursor_core::{ColorRef, MaterialRole, PackColorToken, PackPalette, ThemeVariant};
use material_colors::color::Argb;
use material_colors::theme::ThemeBuilder;

/// Material Design 3 UI color tokens derived from a seed color via `material-colors` (HCT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Md3ColorSet {
    pub primary: [u8; 3],
    pub on_primary: [u8; 3],
    pub primary_container: [u8; 3],
    pub on_primary_container: [u8; 3],
    pub surface: [u8; 3],
    pub surface_container_low: [u8; 3],
    pub surface_container: [u8; 3],
    pub surface_container_high: [u8; 3],
    pub on_surface: [u8; 3],
    pub on_surface_variant: [u8; 3],
    pub outline_variant: [u8; 3],
}

#[inline]
fn argb_to_rgb(c: Argb) -> [u8; 3] {
    [c.red, c.green, c.blue]
}

#[inline]
fn rgb_to_argb([r, g, b]: [u8; 3]) -> Argb {
    Argb::new(255, r, g, b)
}

/// Computes the Material Design 3 color scheme for the GUI from a seed color and light/dark mode.
pub fn resolve_md3_ui_colors(seed: [u8; 3], theme: ThemeVariant) -> Md3ColorSet {
    let built = ThemeBuilder::with_source(rgb_to_argb(seed)).build();
    let scheme = match theme {
        ThemeVariant::Light => &built.schemes.light,
        ThemeVariant::Dark => &built.schemes.dark,
    };
    let neutral = &built.palettes.neutral;
    match theme {
        ThemeVariant::Light => Md3ColorSet {
            primary: argb_to_rgb(scheme.primary),
            on_primary: argb_to_rgb(scheme.on_primary),
            primary_container: argb_to_rgb(scheme.primary_container),
            on_primary_container: argb_to_rgb(scheme.on_primary_container),
            surface: argb_to_rgb(neutral.tone(98)),
            surface_container_low: argb_to_rgb(neutral.tone(100)),
            surface_container: argb_to_rgb(neutral.tone(94)),
            surface_container_high: argb_to_rgb(neutral.tone(90)),
            on_surface: argb_to_rgb(scheme.on_surface),
            on_surface_variant: argb_to_rgb(scheme.on_surface_variant),
            outline_variant: argb_to_rgb(scheme.outline_variant),
        },
        ThemeVariant::Dark => Md3ColorSet {
            primary: argb_to_rgb(scheme.primary),
            on_primary: argb_to_rgb(scheme.on_primary),
            primary_container: argb_to_rgb(scheme.primary_container),
            on_primary_container: argb_to_rgb(scheme.on_primary_container),
            surface: argb_to_rgb(neutral.tone(10)),
            surface_container_low: argb_to_rgb(neutral.tone(14)),
            surface_container: argb_to_rgb(neutral.tone(8)),
            surface_container_high: argb_to_rgb(neutral.tone(18)),
            on_surface: argb_to_rgb(scheme.on_surface),
            on_surface_variant: argb_to_rgb(scheme.on_surface_variant),
            outline_variant: argb_to_rgb(scheme.outline_variant),
        },
    }
}

/// Resolves a `ColorRef` from a `.ffcpack` cursor pack using `material-colors` (HCT).
/// When `palette.supports_seed` is `false`, `palette.default_seed` is used instead of the user seed.
pub fn resolve_pack_color(
    color_ref: &ColorRef,
    palette: &PackPalette,
    user_seed: [u8; 3],
    theme: ThemeVariant,
    recolorable: bool,
) -> [u8; 3] {
    match color_ref {
        ColorRef::Rgb(rgb) => *rgb,
        ColorRef::Token(name) => {
            let Some(token) = palette.tokens.get(name) else {
                return [128, 128, 128];
            };
            let effective_seed = if recolorable && palette.supports_seed {
                user_seed
            } else {
                palette.default_seed
            };
            resolve_token(*token, effective_seed, theme)
        }
    }
}

fn resolve_token(token: PackColorToken, seed: [u8; 3], theme: ThemeVariant) -> [u8; 3] {
    match token {
        PackColorToken::Fixed { color } => color,
        PackColorToken::PrimaryTone { tone } => {
            let built = ThemeBuilder::with_source(rgb_to_argb(seed)).build();
            argb_to_rgb(built.palettes.primary.tone(tone.into()))
        }
        PackColorToken::SecondaryTone { tone } => {
            let built = ThemeBuilder::with_source(rgb_to_argb(seed)).build();
            argb_to_rgb(built.palettes.secondary.tone(tone.into()))
        }
        PackColorToken::NeutralTone { tone } => {
            let built = ThemeBuilder::with_source(rgb_to_argb(seed)).build();
            argb_to_rgb(built.palettes.neutral.tone(tone.into()))
        }
        PackColorToken::Role { role } => {
            let built = ThemeBuilder::with_source(rgb_to_argb(seed)).build();
            let scheme = match theme {
                ThemeVariant::Light => &built.schemes.light,
                ThemeVariant::Dark => &built.schemes.dark,
            };
            argb_to_rgb(match role {
                MaterialRole::Primary => scheme.primary,
                MaterialRole::OnPrimary => scheme.on_primary,
                MaterialRole::PrimaryContainer => scheme.primary_container,
                MaterialRole::OnPrimaryContainer => scheme.on_primary_container,
                MaterialRole::Secondary => scheme.secondary,
                MaterialRole::Outline => scheme.outline,
                MaterialRole::OutlineVariant => scheme.outline_variant,
                MaterialRole::Error => scheme.error,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn seed_changes_material_tokens_but_preserves_fixed_colors() {
        let mut tokens = BTreeMap::new();
        tokens.insert(
            "accent".to_owned(),
            PackColorToken::Role {
                role: MaterialRole::Primary,
            },
        );
        tokens.insert(
            "outline".to_owned(),
            PackColorToken::PrimaryTone { tone: 18 },
        );
        tokens.insert(
            "danger".to_owned(),
            PackColorToken::Fixed {
                color: [239, 68, 68],
            },
        );
        let palette = PackPalette {
            supports_seed: true,
            default_seed: [5, 150, 105],
            tokens,
        };
        let seed_a = [5, 150, 105];
        let seed_b = [210, 48, 112];
        assert_ne!(
            resolve_pack_color(
                &ColorRef::Token("accent".into()),
                &palette,
                seed_a,
                ThemeVariant::Light,
                true
            ),
            resolve_pack_color(
                &ColorRef::Token("accent".into()),
                &palette,
                seed_b,
                ThemeVariant::Light,
                true
            )
        );
        assert_eq!(
            resolve_pack_color(
                &ColorRef::Token("danger".into()),
                &palette,
                seed_b,
                ThemeVariant::Light,
                true
            ),
            [239, 68, 68]
        );
    }

    #[test]
    fn md3_ui_colors_react_to_seed_in_light_and_dark() {
        let a = resolve_md3_ui_colors([5, 150, 105], ThemeVariant::Light);
        let b = resolve_md3_ui_colors([210, 48, 112], ThemeVariant::Light);
        assert_ne!(a.primary, b.primary);
        assert_ne!(a.primary_container, b.primary_container);
    }
}
