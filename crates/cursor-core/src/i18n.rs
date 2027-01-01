//! JSON-backed built-in internationalization loader for Simplified Chinese (`zh-CN`)
//! and English (`en`).
//!
//! Translation catalogs live under `assets/i18n/` as nested JSON objects grouped by
//! domain (`common`, `nav`, `shell`, `tray`, `cursor_state`, `errors`, etc.) and are
//! embedded via `include_str!` so switching languages works instantaneously offline
//! across every crate in the workspace with zero extra runtime crates.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use serde_json::Value;

use crate::Language;

const ZH_CN_JSON: &str = include_str!("../../../assets/i18n/zh-CN.json");
const EN_JSON: &str = include_str!("../../../assets/i18n/en.json");

static CURRENT_LANG: AtomicU8 = AtomicU8::new(0);

/// Stores the active UI language so shared stateless helpers can localize cleanly.
#[inline]
pub fn set_current_lang(lang: Language) {
    let code = match lang {
        Language::ZhCn => 0,
        Language::En => 1,
    };
    CURRENT_LANG.store(code, Ordering::Relaxed);
}

/// Returns the currently active UI language.
#[inline]
pub fn current_lang() -> Language {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Language::En,
        _ => Language::ZhCn,
    }
}

/// Looks up a localized string for the currently active UI language.
#[inline]
pub fn t_cur(key: &str) -> &str {
    t(current_lang(), key)
}

/// Looks up a localized string for the active UI language, returning `None` if absent.
#[inline]
pub fn t_cur_opt(key: &str) -> Option<&'static str> {
    let primary = match current_lang() {
        Language::ZhCn => catalog_zh_cn(),
        Language::En => catalog_en(),
    };
    primary
        .get(key)
        .or_else(|| catalog_zh_cn().get(key))
        .map(String::as_str)
}

/// Formats a localized template string for the currently active UI language.
#[inline]
pub fn t_cur_fmt(key: &str, args: &[(&str, &str)]) -> String {
    t_fmt(current_lang(), key, args)
}

fn flatten_value(prefix: &str, value: &Value, out: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_value(&next, v, out);
            }
        }
        Value::String(s) => {
            out.insert(prefix.to_owned(), s.clone());
        }
        _ => {}
    }
}

fn parse_catalog(raw: &str) -> BTreeMap<String, String> {
    let Ok(root) = serde_json::from_str::<Value>(raw) else {
        return BTreeMap::new();
    };
    let mut flat = BTreeMap::new();
    flatten_value("", &root, &mut flat);
    flat
}

fn catalog_zh_cn() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| parse_catalog(ZH_CN_JSON))
}

fn catalog_en() -> &'static BTreeMap<String, String> {
    static MAP: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| parse_catalog(EN_JSON))
}

/// Looks up a localized string by dotted `key`, falling back to `zh-CN` and then `key`.
#[inline]
pub fn t(lang: Language, key: &str) -> &str {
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
pub fn t_fmt(lang: Language, key: &str, args: &[(&str, &str)]) -> String {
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

    fn check_only_objects_or_strings(path: &str, value: &Value) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    assert!(
                        !k.contains('.'),
                        "key segment '{k}' under '{path}' should be nested instead of containing '.'"
                    );
                    let next = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    check_only_objects_or_strings(&next, v);
                }
            }
            Value::String(_) => {}
            other => panic!("unexpected JSON value type at '{path}': {other}"),
        }
    }

    #[test]
    fn catalogs_parse_and_have_identical_keys_and_placeholders() {
        let zh_root: Value =
            serde_json::from_str(ZH_CN_JSON).expect("zh-CN.json must be valid JSON");
        let en_root: Value = serde_json::from_str(EN_JSON).expect("en.json must be valid JSON");
        check_only_objects_or_strings("", &zh_root);
        check_only_objects_or_strings("", &en_root);

        let zh = parse_catalog(ZH_CN_JSON);
        let en = parse_catalog(EN_JSON);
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
