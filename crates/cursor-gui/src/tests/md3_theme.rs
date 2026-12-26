use super::Md3Tokens;
use cursor_core::ThemeVariant;

#[test]
fn selected_seed_updates_material_colors_scheme_in_light_and_dark() {
    let default_seed = [5, 150, 105];
    let selected_seed = [210, 48, 112];

    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let default = Md3Tokens::for_theme(theme, default_seed);
        let selected = Md3Tokens::for_theme(theme, selected_seed);

        assert_ne!(default.primary, selected.primary);
        assert_ne!(default.primary_container, selected.primary_container);
        assert_ne!(default.on_primary_container, selected.on_primary_container);
    }
}
