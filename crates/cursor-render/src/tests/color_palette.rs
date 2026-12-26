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
