//! Translations for the shelf UI: 31 languages embedded in the binary.
//!
//! Every dictionary is a nested JSON object; lookups use dotted keys such as
//! `header.searchPlaceholder`. A plural group (`{ "one": …, "other": … }`)
//! picks the form for the current count.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

macro_rules! translations {
    ($($code:literal => $file:literal),+ $(,)?) => {
        pub static DICTIONARY_SOURCES: &[(&str, &str)] = &[
            $(($code, include_str!(concat!("../translations/", $file)))),+
        ];
    };
}

translations! {
    "en" => "en.json",
    "es" => "es.json",
    "fr" => "fr.json",
    "de" => "de.json",
    "it" => "it.json",
    "pt" => "pt.json",
    "ru" => "ru.json",
    "ja" => "ja.json",
    "ko" => "ko.json",
    "zh-CN" => "zh-CN.json",
    "zh-TW" => "zh-TW.json",
    "hi" => "hi.json",
    "ar" => "ar.json",
    "fa" => "fa.json",
    "bn" => "bn.json",
    "tr" => "tr.json",
    "vi" => "vi.json",
    "pl" => "pl.json",
    "nl" => "nl.json",
    "sv" => "sv.json",
    "id" => "id.json",
    "uk" => "uk.json",
    "el" => "el.json",
    "cs" => "cs.json",
    "ro" => "ro.json",
    "hu" => "hu.json",
    "da" => "da.json",
    "fi" => "fi.json",
    "th" => "th.json",
    "he" => "he.json",
    "no" => "no.json",
}

static LANGUAGES_JSON: &str = include_str!("../translations/languages.json");

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LanguageMeta {
    pub code: String,
    pub name: String,
    #[serde(rename = "nativeName")]
    pub native_name: String,
    #[serde(default)]
    pub rtl: bool,
}

fn dictionaries() -> &'static HashMap<String, Value> {
    static DICTS: OnceLock<HashMap<String, Value>> = OnceLock::new();
    DICTS.get_or_init(|| {
        let mut map = HashMap::new();
        for (code, src) in DICTIONARY_SOURCES {
            if let Ok(value) = serde_json::from_str::<Value>(src) {
                map.insert((*code).to_string(), value);
            }
        }
        map
    })
}

/// All selectable languages, including `system` first.
pub fn languages() -> &'static Vec<LanguageMeta> {
    static LANGS: OnceLock<Vec<LanguageMeta>> = OnceLock::new();
    LANGS.get_or_init(|| serde_json::from_str(LANGUAGES_JSON).unwrap_or_default())
}

/// Resolve the active language code from a setting and the OS locale.
pub fn resolve_language(setting: &str, system_locale: &str) -> String {
    if !setting.is_empty() && setting != "system" && dictionaries().contains_key(setting) {
        return setting.to_string();
    }
    let nav = system_locale.to_ascii_lowercase().replace('_', "-");
    let nav = nav.as_str();
    let prefix_map = [
        ("zh-tw", "zh-TW"),
        ("zh-hk", "zh-TW"),
        ("zh", "zh-CN"),
        ("es", "es"),
        ("fr", "fr"),
        ("de", "de"),
        ("hi", "hi"),
        ("ja", "ja"),
        ("ru", "ru"),
        ("it", "it"),
        ("pt", "pt"),
        ("ko", "ko"),
        ("ar", "ar"),
        ("fa", "fa"),
        ("bn", "bn"),
        ("tr", "tr"),
        ("vi", "vi"),
        ("pl", "pl"),
        ("nl", "nl"),
        ("sv", "sv"),
        ("id", "id"),
        ("uk", "uk"),
        ("el", "el"),
        ("cs", "cs"),
        ("ro", "ro"),
        ("hu", "hu"),
        ("da", "da"),
        ("fi", "fi"),
        ("th", "th"),
        ("he", "he"),
        ("no", "no"),
        ("nb", "no"),
        ("nn", "no"),
    ];
    for (prefix, code) in prefix_map {
        if nav.starts_with(prefix) {
            return code.to_string();
        }
    }
    "en".to_string()
}

pub fn is_rtl(lang: &str) -> bool {
    matches!(lang, "ar" | "fa" | "he")
}

/// The plural category of `count` in `lang` ("one", "few", "many", "other", …).
pub fn plural_category(lang: &str, count: i64) -> &'static str {
    let n = count.abs();
    match lang {
        "ru" | "uk" => {
            if n % 10 == 1 && n % 100 != 11 {
                "one"
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                "few"
            } else {
                "many"
            }
        }
        "pl" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                "few"
            } else {
                "many"
            }
        }
        "cs" => {
            if n == 1 {
                "one"
            } else if (2..=4).contains(&n) {
                "few"
            } else {
                "other"
            }
        }
        "ro" => {
            if n == 1 {
                "one"
            } else if n == 0 || (1..=19).contains(&(n % 100)) {
                "few"
            } else {
                "other"
            }
        }
        "ar" => {
            if n == 0 {
                "zero"
            } else if n == 1 {
                "one"
            } else if n == 2 {
                "two"
            } else if (3..=10).contains(&(n % 100)) {
                "few"
            } else if (11..=99).contains(&(n % 100)) {
                "many"
            } else {
                "other"
            }
        }
        "fr" => {
            if n == 0 || n == 1 {
                "one"
            } else {
                "other"
            }
        }
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

fn nested<'a>(dict: &'a Value, key: &str) -> Option<&'a Value> {
    let mut current = dict;
    for part in key.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn pick(value: &Value, lang: &str, count: Option<i64>) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Object(map) => {
            let other = map.get("other").and_then(|v| v.as_str())?;
            if let Some(c) = count {
                let cat = plural_category(lang, c);
                if let Some(found) = map.get(cat).and_then(|v| v.as_str()) {
                    return Some(found.to_string());
                }
            }
            Some(other.to_string())
        }
        _ => None,
    }
}

fn interpolate(template: &str, count: Option<i64>, params: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    if let Some(c) = count {
        out = out.replace("{count}", &c.to_string());
    }
    for (key, value) in params {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// Translate `key` for `lang`, falling back to English and then to the key itself.
pub fn t(lang: &str, key: &str) -> String {
    t_with(lang, key, None, &[])
}

/// Translate with `{name}` placeholders.
pub fn t_args(lang: &str, key: &str, params: &[(&str, &str)]) -> String {
    t_with(lang, key, None, params)
}

/// Translate with a plural count and `{name}` placeholders.
pub fn t_plural(lang: &str, key: &str, count: i64, params: &[(&str, &str)]) -> String {
    t_with(lang, key, Some(count), params)
}

pub fn t_with(lang: &str, key: &str, count: Option<i64>, params: &[(&str, &str)]) -> String {
    let dicts = dictionaries();
    let mut value = dicts
        .get(lang)
        .and_then(|d| nested(d, key))
        .and_then(|v| pick(v, lang, count));
    if value.is_none() {
        value = dicts
            .get("en")
            .and_then(|d| nested(d, key))
            .and_then(|v| pick(v, "en", count));
    }
    match value {
        Some(template) => interpolate(&template, count, params),
        None => key.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_all_languages() {
        assert!(dictionaries().len() >= 31);
        assert_eq!(languages().first().map(|l| l.code.as_str()), Some("system"));
    }

    #[test]
    fn translates_and_falls_back() {
        assert_eq!(t("en", "filters.all"), "All");
        assert_eq!(t("vi", "filters.all"), "Tất cả");
        assert_eq!(t("vi", "no.such.key"), "no.such.key");
        assert_eq!(
            t_args(
                "en",
                "behaviour.hoverActivationDescOff",
                &[("shortcut", "Alt+C")]
            ),
            "Hover trigger paused. Use Alt+C to open"
        );
    }

    #[test]
    fn plural_forms() {
        assert_eq!(t_plural("en", "count.files", 1, &[]), "1 file");
        assert_eq!(t_plural("en", "count.files", 5, &[]), "5 files");
        assert_eq!(t_plural("ru", "count.files", 1, &[]), "1 файл");
        assert_eq!(t_plural("ru", "count.files", 3, &[]), "3 файла");
        assert_eq!(t_plural("ru", "count.files", 5, &[]), "5 файлов");
        assert_eq!(t_plural("vi", "count.files", 3, &[]), "3 tệp");
    }

    #[test]
    fn resolves_system_locale() {
        assert_eq!(resolve_language("system", "vi-VN"), "vi");
        assert_eq!(resolve_language("system", "zh-TW"), "zh-TW");
        assert_eq!(resolve_language("system", "zh-Hans-CN"), "zh-CN");
        assert_eq!(resolve_language("system", "nb-NO"), "no");
        assert_eq!(resolve_language("system", "xx-YY"), "en");
        assert_eq!(resolve_language("de", "vi-VN"), "de");
    }
}
