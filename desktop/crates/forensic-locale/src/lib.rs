//! Only application literals are localized. Evidence is never used as a translation key.
use std::collections::HashMap;
use std::sync::{
    OnceLock,
    atomic::{AtomicUsize, Ordering},
};

pub const LANGUAGES: [(&str, &str); 16] = [
    ("ko", "한국어"),
    ("en", "English"),
    ("ja", "日本語"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("pl", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh-Hans", "简体中文"),
    ("zh-Hant", "繁體中文"),
];
static LANGUAGE: AtomicUsize = AtomicUsize::new(0);
type Catalog = HashMap<&'static str, Vec<&'static str>>;

fn catalog() -> &'static Catalog {
    static MAP: OnceLock<Catalog> = OnceLock::new();
    MAP.get_or_init(|| {
        include_str!("catalog.tsv")
            .lines()
            .skip(1)
            .filter_map(|line| {
                let mut fields = line.split('\t');
                Some((fields.next()?, fields.collect()))
            })
            .collect()
    })
}
pub fn current() -> usize {
    LANGUAGE.load(Ordering::Relaxed)
}
pub fn choose(index: usize) {
    if index < LANGUAGES.len() {
        LANGUAGE.store(index, Ordering::Relaxed);
    }
}
// Legacy two-language worker messages use English as the fallback outside Korean.
pub fn english() -> bool {
    current() != 0
}
pub fn set_english(value: bool) {
    choose(usize::from(value));
}

fn lookup(key: &str, index: usize) -> Option<&'static str> {
    catalog()
        .get(key)?
        .get(index.checked_sub(2)?)
        .copied()
        .filter(|s| !s.is_empty())
}
pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    match current() {
        0 => ko,
        1 => en,
        i => lookup(en, i).unwrap_or(en),
    }
}

// Translate fixed labels outside the substituted span. Never search formatted
// output for a value: filenames and subjects can match any UI label.
pub fn localized_format(template: &'static str, rendered: String) -> String {
    let index = current();
    if index < 2 || template.contains("{{") || template.contains("}}") {
        return rendered;
    }
    let (Some(start), Some(end)) = (template.find('{'), template.rfind('}')) else {
        return lookup(template, index)
            .map(str::to_owned)
            .unwrap_or(rendered);
    };
    let (before, after) = (&template[..start], &template[end + 1..]);
    let Some(values) = rendered
        .strip_prefix(before)
        .and_then(|s| s.strip_suffix(after))
    else {
        return rendered;
    };
    let local = |s: &str| {
        if let Some(label) = lookup(s.trim(), index) {
            s.replacen(s.trim(), label, 1)
        } else {
            s.to_owned()
        }
    };
    format!("{}{}{}", local(before), values, local(after))
}

#[macro_export]
macro_rules! ui_format {
    ($ko:literal, $en:literal $(, $($tail:tt)*)?) => {
        if $crate::english() {
            $crate::localized_format($en,format!($en $(, $($tail)*)?))
        } else {
            format!($ko $(, $($tail)*)?)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_locale_keeps_evidence_and_identifiers() {
        let data = include_str!("catalog.tsv");
        let labels = data
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .skip(1)
            .collect::<Vec<_>>();
        assert_eq!(
            labels,
            LANGUAGES.iter().skip(2).map(|x| x.0).collect::<Vec<_>>()
        );
        assert_eq!(catalog().len(), data.lines().count() - 1);
        assert!(
            catalog()
                .values()
                .all(|v| v.len() == 14 && !v.iter().any(|s| s.is_empty()))
        );
        let filename = r"C:\한국어\Settings {0}–📁.eml";
        for index in 0..LANGUAGES.len() {
            choose(index);
            assert_eq!(current(), index);
            assert!(ui_format!("경로 {}", "Path {}", filename).ends_with(filename));
            assert!(!tr("설정", "Settings").is_empty());
            if index > 1 {
                assert_ne!(tr("설정", "Settings"), "Settings");
            }
        }
        choose(0);
    }
}
