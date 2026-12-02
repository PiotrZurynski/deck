//! Language support (Polish / English) for the installer. The initial language follows Windows
//! (Polish UI -> Polish, anything else -> English); the user can switch with the flags in the header.
//!   `tr!("Dalej", "Next")`  /  `trf!("Wersja {}", "Version {}", v)`

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 = not decided yet (detect from Windows), 1 = Polish, 2 = English.
static LANG: AtomicU8 = AtomicU8::new(0);
/// true once the user clicked a flag (then the choice is handed over to Deck).
static CHOSEN: AtomicU8 = AtomicU8::new(0);

fn detect() -> u8 {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    let id = unsafe { GetUserDefaultUILanguage() };
    if id & 0x3ff == 0x15 { 1 } else { 2 }
}

pub fn is_en() -> bool {
    let mut v = LANG.load(Ordering::Relaxed);
    if v == 0 {
        v = detect();
        LANG.store(v, Ordering::Relaxed);
    }
    v == 2
}

/// Called when the user picks a language with a flag.
pub fn choose(code: &str) {
    LANG.store(if code == "en" { 2 } else { 1 }, Ordering::Relaxed);
    CHOSEN.store(1, Ordering::Relaxed);
}

/// The language the user explicitly picked ("pl" / "en"), or None when the installer just followed Windows.
pub fn chosen() -> Option<&'static str> {
    (CHOSEN.load(Ordering::Relaxed) == 1).then(|| if is_en() { "en" } else { "pl" })
}

macro_rules! tr {
    ($pl:expr, $en:expr) => {
        if $crate::i18n::is_en() { $en } else { $pl }
    };
}

macro_rules! trf {
    ($pl:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $a)*) } else { format!($pl $(, $a)*) }
    };
}
