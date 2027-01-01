//! Minimal built-in internationalization helpers for Simplified Chinese (`zh-CN`)
//! and English (`en`).

use cursor_core::Language;

/// Selects the localized string for `lang`.
#[inline]
pub(crate) const fn tr(lang: Language, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        Language::ZhCn => zh,
        Language::En => en,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_zh_and_en_and_toggles_cleanly() {
        assert_eq!(
            tr(Language::ZhCn, "主题与拓展", "Theme & Packs"),
            "主题与拓展"
        );
        assert_eq!(
            tr(Language::En, "主题与拓展", "Theme & Packs"),
            "Theme & Packs"
        );
        assert_eq!(Language::ZhCn.toggle(), Language::En);
        assert_eq!(Language::En.toggle(), Language::ZhCn);
        assert_eq!(Language::ZhCn.short_label(), "中");
        assert_eq!(Language::En.short_label(), "EN");
        assert_eq!(Language::ZhCn.code(), "zh-CN");
        assert_eq!(Language::En.code(), "en");
    }
}
