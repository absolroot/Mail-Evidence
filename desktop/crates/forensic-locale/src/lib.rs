//! Each desktop tool runs in its own process. Worker errors and all windows
//! use the same display language. Only application literals go through tr.
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set_english(value: bool) {
    ENGLISH.store(value, Ordering::Relaxed);
}

pub fn tr(ko: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { ko }
}

#[macro_export]
macro_rules! ui_format {
    ($ko:literal, $en:literal $(, $($tail:tt)*)?) => {
        if $crate::english() {
            format!($en $(, $($tail)*)?)
        } else {
            format!($ko $(, $($tail)*)?)
        }
    };
}
