//! Language support (Polish / English).
//!
//! The language is a user setting (`settings.lang`: "pl", "en" or "" = follow Windows).
//! UI strings are written next to each other at the call site:
//!   `tr!("Ukryj do zasobnika", "Hide to tray")`          -> &'static str
//!   `trf!("Urządzeń: {}", "Devices: {}", n)`            -> String
//! Log lines (deck.log) are always English.

use std::sync::atomic::{AtomicU8, Ordering};

/// 0 = not decided yet (detect from Windows on first use), 1 = Polish, 2 = English.
static LANG: AtomicU8 = AtomicU8::new(0);

/// Polish UI language of Windows -> Polish, anything else -> English.
fn detect() -> u8 {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    let id = unsafe { GetUserDefaultUILanguage() };
    if id & 0x3ff == 0x15 { 1 } else { 2 }
}

/// Applies the `lang` setting ("pl", "en", anything else = automatic).
pub fn set(code: &str) {
    let v = match code {
        "pl" => 1,
        "en" => 2,
        _ => detect(),
    };
    LANG.store(v, Ordering::Relaxed);
}

pub fn is_en() -> bool {
    let mut v = LANG.load(Ordering::Relaxed);
    if v == 0 {
        v = detect();
        LANG.store(v, Ordering::Relaxed);
    }
    v == 2
}

/// Current language as the code used in settings and on the phone page.
pub fn code() -> &'static str {
    if is_en() { "en" } else { "pl" }
}

/// Polish / English text (both must be string literals or `&'static str`).
macro_rules! tr {
    ($pl:expr, $en:expr) => {
        if $crate::i18n::is_en() { $en } else { $pl }
    };
}

/// Polish / English `format!` (both format strings must be literals with the same arguments).
macro_rules! trf {
    ($pl:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $a)*) } else { format!($pl $(, $a)*) }
    };
}

/// Display name of a named thing (light effects, layout blocks, built-in GIFs). The tables in
/// `settings.rs` / `sprites.rs` hold Polish names; in English mode they are translated here.
pub fn name(pl: &'static str) -> &'static str {
    if !is_en() {
        return pl;
    }
    match pl {
        "Migotanie" => "Twinkle",
        "Oddech" => "Breathe",
        "Po kolei" => "Chase",
        "Fala" => "Wave",
        "Na zmianę" => "Alternate",
        "Tęcza" => "Rainbow",
        "Stałe" => "Steady",
        "Klawisze" => "Keys",
        "Głośność" => "Volume",
        "Muzyka" => "Music",
        "Powiadomienia" => "Notifications",
        "Statystyki" => "Statistics",
        "GIF / obraz" => "GIF / image",
        "Choinka" => "Tree",
        "Bałwan" => "Snowman",
        "Kawa" => "Coffee",
        "Radio" => "Radio",
        "Duszek" => "Ghost",
        "Króliczek" => "Bunny",
        other => other,
    }
}
