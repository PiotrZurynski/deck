//! State shared between the server (tokio threads) and the small status window (main thread),
//! plus a tiny file logger (the program has no console window), data-folder paths and test-mode detection.
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, LazyLock, Mutex,
    atomic::{AtomicU8, AtomicU64, AtomicUsize},
};
use std::time::{SystemTime, UNIX_EPOCH};

/// Camera state as reported by the phone: 0 off, 2 connecting, 3 live.
pub const CAM_OFF: u8 = 0;
pub const CAM_CONNECTING: u8 = 2;
pub const CAM_LIVE: u8 = 3;

pub struct Status {
    pub code: Mutex<String>,
    pub addr: Mutex<String>,
    pub paired: AtomicUsize,
    /// Phones connected to the live event stream.
    pub phones: Arc<AtomicUsize>,
    pub cam: AtomicU8,
    /// Unix seconds of the last camera frame (the server refreshes it with every frame).
    pub cam_at: AtomicU64,
    /// Selected UI theme (chosen on the phone; the PC window follows it).
    pub theme: Mutex<String>,
    /// Zatwierdzone urządzenia (allowed_ips z config.toml), do zakładki "Urządzenia" w oknie.
    pub devices: Mutex<Vec<String>>,
    /// Ekran telefonu zgłoszony przez stronę: [szer, wys, margines lewy, prawy, górny, dolny] w pikselach CSS.
    pub screen: Mutex<Option<[f32; 6]>>,
    /// Powiadomienia Windows wyłączone globalnie (wtedy Discord/Messenger nic nie wysyłają do bazy).
    pub toasts_off: std::sync::atomic::AtomicBool,
    /// Parowanie otwarte (przycisk „Dodaj telefon”) do tej chwili (sekundy unixowe; 0 = zamknięte).
    pub pair_until: AtomicU64,
    /// Początek odcisku SHA-256 certyfikatu (do porównania z profilem na iPhonie), np. "A7 3F 9C 12".
    pub cert_fp: Mutex<String>,
}

pub const THEMES: [&str; 8] = ["brutal", "aptivo", "mono", "zoo", "pastel", "night", "swieta", "wlasny"];

/// Motyw jest zapisany jako `id` (jasny) albo `id_dark` (ciemny wariant); ten sam napis idzie do telefonu, okna i theme.txt.
const DARK_SUFFIX: &str = "_dark";

/// Rozdziela zapis motywu na id i flagę ciemnego trybu.
pub fn split_theme(t: &str) -> (&str, bool) {
    match t.strip_suffix(DARK_SUFFIX) {
        Some(base) => (base, true),
        None => (t, false),
    }
}

/// Składa zapis motywu z id i trybu.
pub fn join_theme(base: &str, dark: bool) -> String {
    if dark { format!("{base}{DARK_SUFFIX}") } else { base.to_string() }
}

pub fn valid_theme(t: &str) -> bool {
    THEMES.contains(&split_theme(t).0)
}

/// Czy motyw ma jasny i ciemny wariant (Night jest zawsze ciemny, Święta zawsze świąteczne).
pub fn has_modes(base: &str) -> bool {
    !matches!(base, "night" | "swieta")
}

pub static ST: LazyLock<Status> = LazyLock::new(|| Status {
    code: Mutex::new(String::new()),
    addr: Mutex::new(String::new()),
    paired: AtomicUsize::new(0),
    phones: Arc::new(AtomicUsize::new(0)),
    cam: AtomicU8::new(CAM_OFF),
    cam_at: AtomicU64::new(0),
    devices: Mutex::new(Vec::new()),
    screen: Mutex::new(None),
    toasts_off: std::sync::atomic::AtomicBool::new(false),
    pair_until: AtomicU64::new(0),
    cert_fp: Mutex::new(String::new()),
    theme: Mutex::new(
        std::fs::read_to_string(data_path("theme.txt"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| valid_theme(s))
            .unwrap_or_else(|| "brutal".to_string()),
    ),
});

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------- tryb testowy i nazwy ----------

/// Folder z deck.exe.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

/// Instancja testowa: plik `test.flag` obok exe albo argument `--test`. Dostaje osobny folder danych,
/// mutex, tytuł okna, wpis autostartu i zadanie czujnika, więc może działać obok produkcji.
static TEST: LazyLock<bool> = LazyLock::new(|| exe_dir().join("test.flag").exists() || std::env::args().any(|a| a == "--test"));

pub fn is_test() -> bool {
    *TEST
}

fn named(base: &str) -> &'static str {
    Box::leak(if is_test() { format!("{base}-test") } else { base.to_string() }.into_boxed_str())
}

/// Blokada pojedynczej instancji głównego Decka (sprawdza ją też czujnik CPU).
pub fn main_mutex() -> &'static str {
    static N: LazyLock<&'static str> = LazyLock::new(|| named("Local\\DeckServerSingleton"));
    &N
}

pub fn sensor_mutex() -> &'static str {
    static N: LazyLock<&'static str> = LazyLock::new(|| named("Local\\DeckSensor"));
    &N
}

/// Zadanie Harmonogramu uruchamiające czujnik CPU.
pub fn task_name() -> &'static str {
    static N: LazyLock<&'static str> = LazyLock::new(|| named("Deck-sensor"));
    &N
}

/// Nazwa wartości autostartu w HKCU\...\Run.
pub fn run_value() -> &'static str {
    static N: LazyLock<&'static str> = LazyLock::new(|| named("Deck"));
    &N
}

pub fn window_title() -> &'static str {
    if is_test() { "Deck [TEST]" } else { "Deck" }
}

// ---------- foldery ----------

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

/// %ProgramFiles% (z systemu, nie ze zmiennej środowiskowej, którą użytkownik mógłby podmienić).
/// Pytany raz (okno sprawdza czujnik i PawnIO co sekundę, a ścieżka w trakcie działania się nie zmienia).
pub fn program_files() -> PathBuf {
    static P: LazyLock<PathBuf> = LazyLock::new(|| {
        known_folder(&windows::Win32::UI::Shell::FOLDERID_ProgramFiles).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
    });
    P.clone()
}

/// %ProgramData% (pytany raz, jak wyżej).
pub fn program_data() -> PathBuf {
    static P: LazyLock<PathBuf> = LazyLock::new(|| {
        known_folder(&windows::Win32::UI::Shell::FOLDERID_ProgramData).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
    });
    P.clone()
}

/// %SystemRoot%\System32 (do uruchamiania schtasks/regsvr32/icacls pełną ścieżką).
pub fn system32() -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n > 0 && n < buf.len() { PathBuf::from(String::from_utf16_lossy(&buf[..n])) } else { PathBuf::from(r"C:\Windows\System32") }
}

/// Folder elementów z uprawnieniami administratora: %ProgramFiles%\Deck (czujnik, softcam.dll).
pub fn elevated_dir() -> PathBuf {
    program_files().join("Deck")
}

/// Wspólny folder czujnika: %ProgramData%\Deck (zapis tylko administrator, odczyt wszyscy).
pub fn shared_dir() -> PathBuf {
    program_data().join("Deck")
}

/// Folder danych użytkownika: %LOCALAPPDATA%\Deck (instancja testowa: Deck-test).
pub fn data_dir() -> &'static Path {
    static D: LazyLock<PathBuf> = LazyLock::new(|| {
        let base = known_folder(&windows::Win32::UI::Shell::FOLDERID_LocalAppData)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .unwrap_or_else(exe_dir);
        base.join(if is_test() { "Deck-test" } else { "Deck" })
    });
    &D
}

/// Pełna ścieżka pliku runtime (config.toml, tokens.json, settings.json, deck.log, gifs…).
pub fn data_path(name: &str) -> PathBuf {
    data_dir().join(name)
}

/// Zapis "wszystko albo nic": plik tymczasowy + zamiana nazwy (przerwany zapis nie zostawia uciętego pliku).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Pliki i foldery przenoszone przy pierwszym starcie z folderu exe do folderu danych.
const MIGRATE: [&str; 13] = [
    "config.toml",
    "tokens.json",
    "cert.pem",
    "key.pem",
    "cert.names",
    "settings.json",
    "theme.txt",
    "custom-image.gif",
    "custom-image.png",
    "custom-image.jpg",
    "custom-image.webp",
    "custom-image-cut.gif",
    "gifs",
];

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else if !to.exists() {
            std::fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

/// Tworzy folder danych; jeśli jest pusty (brak config.toml), a obok exe leżą dane starej wersji,
/// KOPIUJE je raz (parowanie, certyfikat i ustawienia zostają po aktualizacji). Wołać na starcie trybu z oknem.
pub fn init_data_dir() {
    let d = data_dir();
    let _ = std::fs::create_dir_all(d);
    let old = exe_dir();
    if d.join("config.toml").exists() || !old.join("config.toml").exists() || old == d {
        return;
    }
    let mut done = Vec::new();
    for name in MIGRATE {
        let src = old.join(name);
        if !src.exists() {
            continue;
        }
        let r = if src.is_dir() { copy_dir(&src, &d.join(name)) } else { std::fs::copy(&src, d.join(name)).map(|_| ()) };
        match r {
            Ok(()) => done.push(name),
            Err(e) => say(&format!("migration: could not copy {name}: {e}")),
        }
    }
    say(&format!("migration: copied data from {} to {}: {}", old.display(), d.display(), done.join(", ")));
}

thread_local! { static CATCHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// `catch_unwind`, o którym wie hak paniki (main.rs): panika w środku (np. uszkodzony GIF/JPEG) trafia tylko
/// do deck.log, bez komunikatu i bez zamykania programu, także na wątku okna.
pub fn catch<T>(f: impl FnOnce() -> Option<T> + std::panic::UnwindSafe) -> Option<T> {
    let prev = CATCHING.with(|c| c.replace(true));
    let r = std::panic::catch_unwind(f).ok().flatten();
    CATCHING.with(|c| c.set(prev));
    r
}

/// Czy bieżący wątek jest wewnątrz `catch` (dla haka paniki).
pub fn catching() -> bool {
    CATCHING.with(|c| c.get())
}

/// Append a line to deck.log (cleared when it grows past ~512 KB).
pub fn say(msg: &str) {
    use std::io::Write;
    let path = data_path("deck.log");
    if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{}] {msg}", now_secs() % 86400);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_roundtrip() {
        assert_eq!(split_theme("brutal"), ("brutal", false));
        assert_eq!(split_theme("zoo_dark"), ("zoo", true));
        assert_eq!(join_theme("pastel", true), "pastel_dark");
        assert_eq!(join_theme("pastel", false), "pastel");
        assert!(valid_theme("night_dark") && valid_theme("wlasny") && !valid_theme("nope_dark") && !valid_theme(""));
        assert!(has_modes("brutal") && has_modes("wlasny") && !has_modes("night") && !has_modes("swieta"));
    }
}
