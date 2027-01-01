//! JSON-backed built-in internationalization loader for Simplified Chinese (`zh-CN`)
//! and English (`en`).
//!
//! Translation catalogs live under `assets/i18n/` and are embedded via `include_str!`
//! so switching languages works instantaneously offline with zero extra runtime crates.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

/// Stores the active UI language so shared stateless widgets can localize cleanly.
#[inline]
pub(crate) fn set_current_lang(lang: Language) {
    let code = match lang {
        Language::ZhCn => 0,
        Language::En => 1,
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

#[inline]
pub(crate) fn current_lang() -> Language {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Language::En,
        _ => Language::ZhCn,
    }
}

#[inline]
pub(crate) fn t_cur(key: &str) -> &str {
    t(current_lang(), key)
}

#[inline]
pub(crate) fn t_cur_fmt(key: &str, args: &[(&str, &str)]) -> String {
    t_fmt(current_lang(), key, args)
}

use cursor_core::Language;

const ZH_CN_JSON: &str = include_str!("../../../assets/i18n/zh-CN.json");
const EN_JSON: &str = include_str!("../../../assets/i18n/en.json");

fn catalog_zh_cn() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(ZH_CN_JSON).unwrap_or_default())
}

fn catalog_en() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(EN_JSON).unwrap_or_default())
}

/// Looks up a localized string by `key`, falling back to `zh-CN` and then `key`.
#[inline]
pub(crate) fn t(lang: Language, key: &str) -> &str {
    let primary = match lang {
        Language::ZhCn => catalog_zh_cn(),
        Language::En => catalog_en(),
    };
    if let Some(val) = primary.get(key) {
        return val.as_str();
    }
    if let Some(val) = catalog_zh_cn().get(key) {
        return val.as_str();
    }
    key
}

/// Looks up a localized string template and replaces `{name}` placeholders.
pub(crate) fn t_fmt(lang: Language, key: &str, args: &[(&str, &str)]) -> String {
    let mut out = t(lang, key).to_owned();
    for (name, value) in args {
        let token = format!("{{{name}}}");
        out = out.replace(&token, value);
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::collections::BTreeSet;

    use super::*;

    fn extract_placeholders(text: &str) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            if let Some(end) = after.find('}') {
                let name = &after[..end];
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    out.insert(name);
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
        out
    }

    #[test]
    fn catalogs_parse_and_have_identical_keys_and_placeholders() {
        let zh: BTreeMap<String, String> =
            serde_json::from_str(ZH_CN_JSON).expect("zh-CN.json must be valid JSON");
        let en: BTreeMap<String, String> =
            serde_json::from_str(EN_JSON).expect("en.json must be valid JSON");
        assert!(!zh.is_empty(), "zh-CN.json should not be empty");

        let zh_keys: BTreeSet<&String> = zh.keys().collect();
        let en_keys: BTreeSet<&String> = en.keys().collect();
        assert_eq!(zh_keys, en_keys, "zh-CN.json and en.json keys must match");

        for (key, zh_val) in &zh {
            let en_val = en.get(key).expect("matching key");
            assert_eq!(
                extract_placeholders(zh_val),
                extract_placeholders(en_val),
                "placeholder mismatch for key '{key}'"
            );
        }
    }

    #[test]
    fn lookup_and_format_fall_back_cleanly() {
        assert_eq!(t(Language::ZhCn, "appearance.theme_mode"), "主题模式");
        assert_eq!(t(Language::En, "appearance.theme_mode"), "Theme Mode");
        assert_eq!(
            t(Language::En, "missing.unknown_key"),
            "missing.unknown_key"
        );
        assert_eq!(
            t_fmt(Language::En, "hello {name}", &[("name", "Fluctus")]),
            "hello Fluctus"
        );
    }
}
