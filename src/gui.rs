//! Small Win32 status window + tray icon. Runs on the main thread; the server lives on its own thread.
//! The window is custom-painted (GDI, double-buffered) and follows the UI theme chosen on the phone.
mod dialog;
mod view;

use crate::status::{CAM_CONNECTING, CAM_LIVE, ST, is_test, now_secs, run_value, window_title};
use std::{
    cell::RefCell,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::SystemTime,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForSystem,
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

const WM_TRAY: u32 = WM_APP + 1;
const TIMER_ID: usize = 1;
const TIMER_PREVIEW: usize = 2;
const MENU_SHOW: usize = 1;
const MENU_AUTOSTART: usize = 2;
const MENU_QUIT: usize = 3;
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Komunikat "TaskbarCreated" (Eksplorator wystartował od nowa: ikonę w zasobniku trzeba dodać ponownie).
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

// Logical (96 dpi) client size.
const CW: i32 = 1080;
const CH: i32 = 790;
/// CLSID filtru "Deck Virtual Camera" (musi się zgadzać z DEFINE_GUID w third_party\softcam\src\softcam\softcam.cpp).
const VCAM_CLSID_KEY: PCWSTR = w!("CLSID\\{A734735F-27AF-4A1C-BD72-9FE83BCE9846}");

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Pyta właściciela na komputerze, czy nieznane urządzenie (które wpisało poprawny kod) jest jego. true = "Tak".
pub fn ask_device(ip: &str) -> bool {
    let text = trf!(
        "Urządzenie o adresie {ip} wpisało poprawny kod parowania.\n\n\
         Tak: zapamiętam je i pozwolę mu sterować tym komputerem.\n\
         Nie: odrzucę je (na 10 minut).",
        "The device at {ip} entered the correct pairing code.\n\n\
         Yes: I will remember it and let it control this computer.\n\
         No: I will reject it (for 10 minutes)."
    );
    dialog::show(None, tr!("Czy to Twój telefon lub tablet?", "Is this your phone or tablet?"), &text, &[tr!("Nie", "No"), tr!("Tak, to mój", "Yes, it's mine")], 1, Some(0)) == Some(1)
}

/// Pytanie Tak/Nie w stylu Decka (z blokadą okna-właściciela).
pub fn confirm(owner: HWND, title: &str, text: &str, yes: &str) -> bool {
    dialog::show(Some(owner), title, text, &[tr!("Anuluj", "Cancel"), yes], 1, Some(0)) == Some(1)
}

pub fn msgbox(title: &str, text: &str) {
    let _ = dialog::show(None, title, text, &["OK"], 0, Some(0));
}

/// True if another instance already runs (it is brought to the front instead).
/// Instancja testowa (status::is_test) ma własny mutex, tytuł okna i wpis autostartu.
/// `pair` = działająca instancja dostaje polecenie „otwórz parowanie” (kod QR), jak po `--pair`.
pub fn already_running(pair: bool) -> bool {
    unsafe {
        let name = wide(crate::status::main_mutex());
        let _ = CreateMutexW(None, true, PCWSTR(name.as_ptr())); // handle intentionally kept for the process lifetime
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let title = wide(window_title());
            if let Ok(h) = FindWindowW(w!("DeckWnd"), PCWSTR(title.as_ptr())) {
                let _ = ShowWindow(h, SW_SHOW);
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
                if pair {
                    let _ = PostMessageW(Some(h), cmd_msg(), WPARAM(CMD_PAIR), LPARAM(0));
                }
            }
            return true;
        }
        false
    }
}

// ---------- polecenia z zewnątrz (instalator, druga instancja) ----------

/// Zarejestrowany komunikat "DeckCommand" wysyłany do okna klasy DeckWnd: wParam = CMD_*.
/// Używają go: `deck.exe --pair` przy działającej instancji i instalator (zamknięcie przed aktualizacją).
const CMD_PAIR: usize = 1;
const CMD_QUIT: usize = 2;
const TIMER_PAIR: usize = 3;

fn cmd_msg() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("DeckCommand")) })
}

/// Pokazuje okno i otwiera parowanie (kod QR). Serwer startuje w osobnym wątku, więc tuż po uruchomieniu
/// parowanie może jeszcze nie być gotowe: wtedy ponawia timer (co 200 ms, najwyżej ~30 s).
fn pair_now(hwnd: HWND) {
    static TRIES: AtomicU32 = AtomicU32::new(0);
    unsafe {
        if TRIES.load(Ordering::Relaxed) == 0 {
            show(hwnd);
        }
        crate::open_pairing();
        if ST.pair_until.load(Ordering::Relaxed) > 0 {
            let _ = KillTimer(Some(hwnd), TIMER_PAIR);
            TRIES.store(0, Ordering::Relaxed);
            refresh_now();
            invalidate(hwnd);
        } else if TRIES.fetch_add(1, Ordering::Relaxed) < 150 {
            SetTimer(Some(hwnd), TIMER_PAIR, 200, None);
        } else {
            let _ = KillTimer(Some(hwnd), TIMER_PAIR);
        }
    }
}

// ---------- themes (mirror the CSS themes of the phone UI) ----------

struct Pal {
    bg: u32,
    card: u32,
    line: u32,
    txt: u32,
    dim: u32,
    accent: u32,
    accent_txt: u32,
    ok: u32,
    warn: u32,
    off: u32,
    shadow: (i32, i32),
    shadow_col: u32,
    bw: i32,
    rad: i32,
}

/// Mieszanie kolorów 0xRRGGBB (t = 0 → a, t = 1 → b).
fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| {
        let (x, y) = (((a >> sh) & 0xff) as f32, ((b >> sh) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << sh
    };
    ch(16) | ch(8) | ch(0)
}

/// Czytelny kolor tekstu na danym tle (czarny albo biały).
fn on_color(c: u32) -> u32 {
    let l = 0.299 * ((c >> 16) & 0xff) as f32 + 0.587 * ((c >> 8) & 0xff) as f32 + 0.114 * (c & 0xff) as f32;
    if l > 150.0 { 0x111111 } else { 0xffffff }
}

/// RGB 0xRRGGBB -> (odcień 0..360, nasycenie 0..1, jasność 0..1).
fn to_hsl(c: u32) -> (f32, f32, f32) {
    let (r, g, b) = (((c >> 16) & 0xff) as f32 / 255.0, ((c >> 8) & 0xff) as f32 / 255.0, (c & 0xff) as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn {
        return (0.0, 0.0, l);
    }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        let v = l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        ((v * 255.0).round().clamp(0.0, 255.0)) as u32
    };
    (f(0.0) << 16) | (f(8.0) << 8) | f(4.0)
}

/// Ciemny wariant kolorów motywu „Własny” (te same reguły co `darkCustom` w ui.html):
/// tło i karty przyciemnione z zachowaniem odcienia, tekst jasny, akcenty przygaszone.
pub fn dark_custom(c: &crate::settings::CustomTheme) -> crate::settings::CustomTheme {
    let (bh, bs, bl) = to_hsl(c.bg);
    let bg_l = bl.min(0.12);
    let (ch, cs, cl) = to_hsl(c.card);
    let card_l = cl.min(0.2).max(bg_l + 0.06);
    let (th, ts, _) = to_hsl(c.text);
    let acc = |col: u32| {
        let (h, s, l) = to_hsl(col);
        from_hsl(h, s * 0.75, l.clamp(0.3, 0.5))
    };
    crate::settings::CustomTheme {
        bg: from_hsl(bh, bs.min(0.5), bg_l),
        card: from_hsl(ch, cs.min(0.4), card_l),
        text: from_hsl(th, ts.min(0.25), 0.9),
        accent: acc(c.accent),
        accent2: acc(c.accent2),
    }
}

/// Paleta okna z uwzględnieniem jasności programu (suwak pod motywami): kolory mieszane z czernią.
fn palette(theme: &str) -> Pal {
    let mut p = palette_raw(theme);
    let b = crate::settings::brightness();
    if b < 100 {
        let t = 1.0 - b as f32 / 100.0;
        let d = |c: u32| mix_rgb(c, 0x000000, t);
        p = Pal { bg: d(p.bg), card: d(p.card), line: d(p.line), txt: d(p.txt), dim: d(p.dim), accent: d(p.accent), accent_txt: d(p.accent_txt), ok: d(p.ok), warn: d(p.warn), off: d(p.off), shadow_col: d(p.shadow_col), ..p };
    }
    p
}

/// Paleta motywu bez przyciemnienia (próbki kółek w wyborze motywu pokazują prawdziwe kolory).
fn palette_raw(theme: &str) -> Pal {
    let (base, dark) = crate::status::split_theme(theme);
    if dark && crate::status::has_modes(base) {
        return palette_dark(base);
    }
    palette_light(base)
}

fn palette_dark(base: &str) -> Pal {
    match base {
        "aptivo" => Pal {
            bg: 0x231d19,
            card: 0x2f2723,
            line: 0xd9c9b4,
            txt: 0xf3e9dc,
            dim: 0xa39587,
            accent: 0xc2543e,
            accent_txt: 0xffffff,
            ok: 0x3f9a7a,
            warn: 0xc98a22,
            off: 0x4d423b,
            shadow: (0, 4),
            shadow_col: 0x0f0b09,
            bw: 2,
            rad: 22,
        },
        "mono" => Pal {
            bg: 0x0d0d0d,
            card: 0x161616,
            line: 0xf4f1ea,
            txt: 0xf4f1ea,
            dim: 0x9a968c,
            accent: 0xf4f1ea,
            accent_txt: 0x111111,
            ok: 0xf4f1ea,
            warn: 0x8a857a,
            off: 0x3a3a3a,
            shadow: (0, 0),
            shadow_col: 0x000000,
            bw: 2,
            rad: 22,
        },
        "zoo" => Pal {
            bg: 0x1d2e22,
            card: 0x2b2a22,
            line: 0xc9a27c,
            txt: 0xf1e6d0,
            dim: 0xb09a85,
            accent: 0xd27a30,
            accent_txt: 0xffffff,
            ok: 0x4f9e55,
            warn: 0xc99a35,
            off: 0x4a4538,
            shadow: (0, 5),
            shadow_col: 0x0c140e,
            bw: 3,
            rad: 24,
        },
        "pastel" => Pal {
            bg: 0x1a1b2e,
            card: 0x252740,
            line: 0x343760,
            txt: 0xe6e4f7,
            dim: 0x9a99bb,
            accent: 0xc07a92,
            accent_txt: 0xffffff,
            ok: 0x5faa98,
            warn: 0xc29270,
            off: 0x3a3d5c,
            shadow: (0, 4),
            shadow_col: 0x0c0d18,
            bw: 0,
            rad: 24,
        },
        "wlasny" => {
            let c = dark_custom(&crate::settings::get().custom);
            Pal {
                bg: c.bg,
                card: c.card,
                line: c.text,
                txt: c.text,
                dim: mix_rgb(c.text, c.card, 0.45),
                accent: c.accent,
                accent_txt: on_color(c.accent),
                ok: 0x2f9d5c,
                warn: c.accent2,
                off: mix_rgb(c.card, c.text, 0.3),
                shadow: (0, 4),
                shadow_col: 0x000000,
                bw: 2,
                rad: 18,
            }
        }
        _ => Pal {
            // brutal
            bg: 0x1f1f29,
            card: 0x2c2c38,
            line: 0xe9e4d4,
            txt: 0xf3eee0,
            dim: 0x9a96a8,
            accent: 0xc2527a,
            accent_txt: 0xffffff,
            ok: 0x2f9d5c,
            warn: 0xc9772e,
            off: 0x4a4a58,
            shadow: (4, 4),
            shadow_col: 0x000000,
            bw: 3,
            rad: 16,
        },
    }
}

fn palette_light(theme: &str) -> Pal {
    if theme == "wlasny" {
        let c = crate::settings::get().custom;
        return Pal {
            bg: c.bg,
            card: c.card,
            line: c.text,
            txt: c.text,
            dim: mix_rgb(c.text, c.card, 0.45),
            accent: c.accent,
            accent_txt: on_color(c.accent),
            ok: 0x43d17a,
            warn: c.accent2,
            off: mix_rgb(c.card, c.text, 0.3),
            shadow: (0, 4),
            shadow_col: c.text,
            bw: 2,
            rad: 18,
        };
    }
    match theme {
        "aptivo" => Pal {
            bg: 0xfdf3e3,
            card: 0xfffaf0,
            line: 0x2d2a2a,
            txt: 0x2d2a2a,
            dim: 0x7a6f66,
            accent: 0xf26b50,
            accent_txt: 0xffffff,
            ok: 0x5cc89f,
            warn: 0xf5a623,
            off: 0xc9bdb0,
            shadow: (0, 4),
            shadow_col: 0x2d2a2a,
            bw: 2,
            rad: 22,
        },
        "mono" => Pal {
            bg: 0xf4f1ea,
            card: 0xf4f1ea,
            line: 0x111111,
            txt: 0x111111,
            dim: 0x6b665b,
            accent: 0x111111,
            accent_txt: 0xffffff,
            ok: 0x111111,
            warn: 0x8a857a,
            off: 0xcfc9bb,
            shadow: (0, 0),
            shadow_col: 0x111111,
            bw: 2,
            rad: 22,
        },
        "zoo" => Pal {
            bg: 0xbfe3b4,
            card: 0xfff8e8,
            line: 0x5b3a29,
            txt: 0x3b2a20,
            dim: 0x8a6d58,
            accent: 0xf08a3c,
            accent_txt: 0xffffff,
            ok: 0x4caf50,
            warn: 0xf6c453,
            off: 0xc9b8a3,
            shadow: (0, 5),
            shadow_col: 0x5b3a29,
            bw: 3,
            rad: 24,
        },
        "swieta" => Pal {
            // święta: ciemna zieleń, czerwień i złoto
            bg: 0x1f5a3d,
            card: 0xfffaf2,
            line: 0x2b1d14,
            txt: 0x2b1d14,
            dim: 0x7a6a5a,
            accent: 0xd7263d,
            accent_txt: 0xffffff,
            ok: 0x3aa655,
            warn: 0xf2c14e,
            off: 0xc9bfae,
            shadow: (0, 4),
            shadow_col: 0x14301f,
            bw: 2,
            rad: 20,
        },
        "pastel" => Pal {
            bg: 0xeef0fa,
            card: 0xffffff,
            line: 0xe1def2,
            txt: 0x2b2a3a,
            dim: 0x8b8aa5,
            accent: 0xf4a7b9,
            accent_txt: 0x2b2a3a,
            ok: 0x9fe0cf,
            warn: 0xf9c9a0,
            off: 0xd6d4e6,
            shadow: (0, 4),
            shadow_col: 0xdcd8f0,
            bw: 0,
            rad: 24,
        },
        "night" => Pal {
            // night: ciemny granat, fioletowy akcent
            bg: 0x0b0d13,
            card: 0x161923,
            line: 0x272c3d,
            txt: 0xdfe2ee,
            dim: 0x7e849a,
            accent: 0x4a4496,
            accent_txt: 0xe6e8f5,
            ok: 0x1f7a5e,
            warn: 0x8f6528,
            off: 0x2f3447,
            shadow: (0, 4),
            shadow_col: 0x040509,
            bw: 2,
            rad: 22,
        },
        _ => Pal {
            // brutal
            bg: 0xffd43b,
            card: 0xfbf7ee,
            line: 0x111111,
            txt: 0x111111,
            dim: 0x6b665b,
            accent: 0xff6b9a,
            accent_txt: 0x111111,
            ok: 0x43d17a,
            warn: 0xff9f43,
            off: 0xb0aa9c,
            shadow: (4, 4),
            shadow_col: 0x111111,
            bw: 3,
            rad: 16,
        },
    }
}

/// 0xRRGGBB -> COLORREF (0x00BBGGRR)
fn rgb(c: u32) -> COLORREF {
    COLORREF(((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff))
}

// ---------- live state shown in the window ----------

/// Własny GIF z folderu `gifs`: ścieżka i data zmiany (miniatura liczona ponownie po zmianie pliku), rozmiar.
#[derive(PartialEq, Clone)]
pub struct UserGif {
    pub path: PathBuf,
    pub mtime: SystemTime,
    pub len: u64,
}

/// Stan, którego odczyt wymaga dysku albo rejestru: odświeżany przez timer co 1 s (`refresh`), nie przy każdym rysowaniu.
#[derive(PartialEq, Clone, Default)]
pub struct Slow {
    /// Filtr kamery wirtualnej zarejestrowany.
    pub vcam: bool,
    /// Temperatura z czujnika (świeża) i ewentualny błąd czujnika/konfiguracji.
    pub cpu_t: Option<u32>,
    pub sensor_err: Option<String>,
    pub pawnio: bool,
    /// Własny obraz: rozszerzenie (wielkimi literami) i rozmiar w KB; czy to GIF.
    pub img: Option<(String, u64)>,
    pub is_gif: bool,
    /// Pliki .gif z folderu `gifs` (posortowane).
    pub gifs: Vec<UserGif>,
}

fn read_slow() -> Slow {
    let img = crate::settings::image_path();
    let mut gifs: Vec<UserGif> = std::fs::read_dir(crate::status::data_path(view::GIFS_DIR))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("gif")))
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    Some(UserGif { path: e.path(), mtime: m.modified().unwrap_or(std::time::UNIX_EPOCH), len: m.len() })
                })
                .collect()
        })
        .unwrap_or_default();
    gifs.sort_by(|a, b| a.path.cmp(&b.path));
    Slow {
        vcam: vcam_registered(),
        cpu_t: crate::cpusensor::read_file(),
        sensor_err: crate::cpusensor::sensor_error(),
        pawnio: crate::cpusensor::pawnio_installed(),
        is_gif: img.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e == "gif")),
        img: img.map(|p| {
            let kb = std::fs::metadata(&p).map(|m| m.len() / 1024).unwrap_or(0);
            (p.extension().and_then(|e| e.to_str()).unwrap_or("").to_uppercase(), kb)
        }),
        gifs,
    }
}

#[derive(PartialEq, Clone)]
struct View {
    theme: String,
    addr: String,
    code: String,
    /// Sekundy do zamknięcia parowania (0 = zamknięte; wtedy okno pokazuje przycisk „Dodaj telefon”).
    pair_left: u64,
    /// Adres strony startowej z kodem (treść kodu QR).
    qr_url: String,
    /// Początek odcisku certyfikatu (do porównania z profilem na iPhonie).
    fp: String,
    phone: bool,
    cam: u8,
    devices: Vec<String>,
    /// Ekran telefonu (zmiana przerysowuje edytor układu).
    screen: Option<[i32; 6]>,
    toasts_off: bool,
    /// Licznik zmian ustawień (zmiany z innych wątków, np. wycięte tło, odświeżają okno).
    sv: u64,
    note: String,
    /// Kamera wirtualna, czujnik, obraz, galeria (z dysku, odświeżane co 1 s).
    slow: Slow,
}

/// Czy filtr "Deck Virtual Camera" jest zarejestrowany w systemie (regsvr32).
fn vcam_registered() -> bool {
    use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW};
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(HKEY_CLASSES_ROOT, VCAM_CLSID_KEY, None, KEY_READ, &mut k).is_ok() {
            let _ = RegCloseKey(k);
            true
        } else {
            false
        }
    }
}

/// Uruchamia deck.exe (pełna ścieżka) z uprawnieniami administratora (okno UAC) w osobnym wątku,
/// czeka na zakończenie i przekazuje kod wyjścia (None = anulowano okno UAC albo błąd uruchomienia).
fn run_elevated(hwnd: HWND, args: &str, done: impl FnOnce(Option<u32>) + Send + 'static) {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let args = if is_test() { format!("{args} --test") } else { args.to_string() };
    let owner = hwnd.0 as isize;
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
        use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let (file, params) = (wide(&exe), wide(&args));
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: HWND(owner as *mut _),
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut sei).is_err() || sei.hProcess.is_invalid() {
            done(None);
            return;
        }
        WaitForSingleObject(sei.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(sei.hProcess, &mut code);
        let _ = CloseHandle(sei.hProcess);
        done(Some(code));
    });
}

/// Rejestruje filtr kamery: `deck.exe --install-vcam` z uprawnieniami administratora kopiuje softcam.dll
/// do %ProgramFiles%\Deck i rejestruje ją stamtąd (regsvr32 z System32, pełne ścieżki).
fn install_vcam(hwnd: HWND) {
    if !crate::status::exe_dir().join("softcam.dll").exists() && !crate::status::elevated_dir().join("softcam.dll").exists() {
        msgbox("Deck", tr!("Brak pliku softcam.dll obok deck.exe.", "softcam.dll not found next to deck.exe."));
        return;
    }
    view::note(tr!("Instaluję kamerę wirtualną (zatwierdź okno Windows)…", "Installing the virtual camera (approve the Windows prompt)…"));
    run_elevated(hwnd, "--install-vcam", |code| {
        view::note(match code.map(|c| c as i32) {
            Some(crate::cpusensor::VCAM_OK) => tr!("Kamera wirtualna zainstalowana (Program Files\\Deck).", "Virtual camera installed (Program Files\\Deck).").to_string(),
            Some(crate::cpusensor::VCAM_NO_DLL) => tr!("Brak pliku softcam.dll obok deck.exe.", "softcam.dll not found next to deck.exe.").to_string(),
            Some(c) => trf!("Nie udało się zainstalować kamery (kod {c}, szczegóły: ProgramData\\Deck\\setup.log).", "Could not install the camera (code {c}, details: ProgramData\\Deck\\setup.log)."),
            None => tr!("Anulowano instalację kamery.", "Camera installation cancelled.").to_string(),
        });
    });
}

fn setup_sensor(hwnd: HWND) {
    view::note(tr!("Konfiguruję czujnik temperatury CPU (zatwierdź okno Windows)…", "Setting up the CPU temperature sensor (approve the Windows prompt)…"));
    run_elevated(hwnd, "--setup-sensor", |code| {
        view::note(match code.map(|c| c as i32) {
            Some(crate::cpusensor::SETUP_OK) => tr!("Czujnik temperatury CPU włączony.", "CPU temperature sensor enabled.").to_string(),
            Some(crate::cpusensor::SETUP_NO_PAWNIO) => tr!("Brak sterownika PawnIO: zainstaluj go, potem włącz temperaturę jeszcze raz.", "PawnIO driver missing: install it, then enable the temperature again.").to_string(),
            Some(c) => trf!("Nie udało się włączyć czujnika (kod {c}, szczegóły: ProgramData\\Deck\\setup.log).", "Could not enable the sensor (code {c}, details: ProgramData\\Deck\\setup.log)."),
            None => tr!("Anulowano konfigurację czujnika.", "Sensor setup cancelled.").to_string(),
        });
    });
}

fn cam_state() -> u8 {
    if now_secs().saturating_sub(ST.cam_at.load(Ordering::Relaxed)) > 15 { 0 } else { ST.cam.load(Ordering::Relaxed) }
}

/// Widok okna: stan z pamięci (tani) + `slow` z ostatniego odświeżenia timera.
fn view(slow: &Slow) -> View {
    let code = ST.code.lock().unwrap().clone();
    let addr = ST.addr.lock().unwrap().clone();
    let pair_left = ST.pair_until.load(Ordering::Relaxed).saturating_sub(now_secs());
    // kod QR prowadzi na stronę startową po zwykłym http:// (bez ostrzeżenia Safari), z kodem parowania
    let qr_url = if pair_left > 0 && !addr.is_empty() { format!("{}/?c={code}", addr.replacen("https://", "http://", 1)) } else { String::new() };
    View {
        theme: ST.theme.lock().unwrap().clone(),
        addr,
        code: if pair_left == 0 { String::new() } else if code.len() == 6 { format!("{} {}", &code[..3], &code[3..]) } else { code },
        pair_left,
        qr_url,
        fp: ST.cert_fp.lock().unwrap().clone(),
        phone: ST.phones.load(Ordering::Relaxed) > 0,
        cam: cam_state(),
        devices: ST.devices.lock().unwrap().clone(),
        screen: ST.screen.lock().unwrap().map(|v| v.map(|x| x as i32)),
        toasts_off: ST.toasts_off.load(Ordering::Relaxed),
        sv: *crate::settings::subscribe().borrow(),
        note: view::note_get(),
        slow: slow.clone(),
    }
}

fn cam_text(c: u8) -> &'static str {
    match c {
        CAM_LIVE => tr!("Kamera: na żywo → PC", "Camera: live → PC"),
        CAM_CONNECTING => tr!("Kamera: łączenie…", "Camera: connecting…"),
        _ => tr!("Kamera: wyłączona", "Camera: off"),
    }
}

struct Fonts {
    title: HFONT,
    small: HFONT,
    normal: HFONT,
    code: HFONT,
    btn: HFONT,
    lab: HFONT,
}

struct Ui {
    hwnd: HWND,
    icon: HICON,
    fonts: Fonts,
    scale: f32,
    last: Option<View>,
    slow: Slow,
    tip: String,
    st: view::St,
    /// Bufory rysowania (całe okno / sam podgląd kamery): trzymane między rysowaniami, zwalniane po schowaniu okna.
    buf: Option<BackBuf>,
    pbuf: Option<BackBuf>,
}

/// Bitmapa w pamięci do rysowania bez migania. Tworzona raz (i przy zmianie rozmiaru), a nie przy każdej klatce
/// animacji czy podglądu (przy 60 kl./s to było 60 nowych bitmap po kilka MB na sekundę).
struct BackBuf {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
}

impl BackBuf {
    /// DC bufora o danym rozmiarze (zgodnego z `hdc`).
    unsafe fn get(slot: &mut Option<BackBuf>, hdc: HDC, w: i32, h: i32) -> HDC {
        if let Some(b) = slot.as_ref().filter(|b| b.w == w && b.h == h) {
            return b.dc;
        }
        unsafe {
            BackBuf::free(slot);
            let dc = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(dc, bmp.into());
            *slot = Some(BackBuf { dc, bmp, old, w, h });
            dc
        }
    }

    unsafe fn free(slot: &mut Option<BackBuf>) {
        if let Some(b) = slot.take() {
            unsafe {
                SelectObject(b.dc, b.old);
                let _ = DeleteObject(b.bmp.into());
                let _ = DeleteDC(b.dc);
            }
        }
    }
}

thread_local! { static UI: RefCell<Option<Ui>> = const { RefCell::new(None) }; }

fn px(v: i32, s: f32) -> i32 {
    (v as f32 * s).round() as i32
}

// ---------- painting ----------

// Kształty rysuje GDI+ z wygładzaniem krawędzi (zwykłe GDI rysuje koła i zaokrąglenia "schodkami").
// GDI+ jest częścią Windows; gdyby się nie uruchomił, zostaje zwykłe GDI.
static GDIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn gdip_init() {
    use windows::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    unsafe {
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()).0 == 0 {
            GDIP.store(true, Ordering::Relaxed);
        }
    }
}

/// Wygładzony kształt: zaokrąglony prostokąt (x0, y0, x1, y1, promień) albo koło (gdy promień >= połowa boku).
/// Obrys leży w środku prostokąta (jak w GDI). Zwraca false, gdy GDI+ niedostępne.
unsafe fn aa_shape(hdc: HDC, r: (f32, f32, f32, f32), rad: f32, fill: Option<u32>, line: Option<(u32, f32)>) -> bool {
    use windows::Win32::Graphics::GdiPlus::*;
    if !GDIP.load(Ordering::Relaxed) {
        return false;
    }
    unsafe {
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        if GdipCreateFromHDC(hdc, &mut g).0 != 0 || g.is_null() {
            return false;
        }
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
        let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let bw = line.map(|l| l.1).unwrap_or(0.0);
        let (x0, y0, x1, y1) = (r.0 + bw / 2.0, r.1 + bw / 2.0, r.2 - bw / 2.0, r.3 - bw / 2.0);
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let d = ((rad - bw / 2.0).max(0.5) * 2.0).min(w).min(h);
        let mut path: *mut GpPath = std::ptr::null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path).0 != 0 || path.is_null() {
            let _ = GdipDeleteGraphics(g);
            return false;
        }
        let _ = GdipAddPathArc(path, x0, y0, d, d, 180.0, 90.0);
        let _ = GdipAddPathArc(path, x0 + w - d, y0, d, d, 270.0, 90.0);
        let _ = GdipAddPathArc(path, x0 + w - d, y0 + h - d, d, d, 0.0, 90.0);
        let _ = GdipAddPathArc(path, x0, y0 + h - d, d, d, 90.0, 90.0);
        let _ = GdipClosePathFigure(path);
        if let Some(c) = fill {
            let mut b: *mut GpSolidFill = std::ptr::null_mut();
            let _ = GdipCreateSolidFill(0xff00_0000 | c, &mut b);
            let _ = GdipFillPath(g, b as *mut GpBrush, path);
            let _ = GdipDeleteBrush(b as *mut GpBrush);
        }
        if let Some((c, w)) = line.filter(|l| l.1 > 0.0) {
            let mut pen: *mut GpPen = std::ptr::null_mut();
            let _ = GdipCreatePen1(0xff00_0000 | c, w, UnitPixel, &mut pen);
            let _ = GdipDrawPath(g, pen, path);
            let _ = GdipDeletePen(pen);
        }
        let _ = GdipDeletePath(path);
        let _ = GdipDeleteGraphics(g);
        true
    }
}

/// Wygładzona kreska z zaokrąglonymi końcami.
unsafe fn aa_line(hdc: HDC, a: (f32, f32), b: (f32, f32), color: u32, width: f32) {
    use windows::Win32::Graphics::GdiPlus::*;
    unsafe {
        if GDIP.load(Ordering::Relaxed) {
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            if GdipCreateFromHDC(hdc, &mut g).0 == 0 && !g.is_null() {
                let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
                let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                let mut pen: *mut GpPen = std::ptr::null_mut();
                let _ = GdipCreatePen1(0xff00_0000 | color, width, UnitPixel, &mut pen);
                let _ = GdipSetPenStartCap(pen, LineCapRound);
                let _ = GdipSetPenEndCap(pen, LineCapRound);
                let _ = GdipDrawLine(g, pen, a.0, a.1, b.0, b.1);
                let _ = GdipDeletePen(pen);
                let _ = GdipDeleteGraphics(g);
                return;
            }
        }
        let pen = CreatePen(PS_SOLID, width.round() as i32, rgb(color));
        let op = SelectObject(hdc, pen.into());
        let _ = MoveToEx(hdc, a.0 as i32, a.1 as i32, None);
        let _ = LineTo(hdc, b.0 as i32, b.1 as i32);
        SelectObject(hdc, op);
        let _ = DeleteObject(pen.into());
    }
}

/// Okrągły przycisk „×” (usuń/ukryj): kółko i dwie wygładzone kreski dokładnie na środku.
unsafe fn close_btn(hdc: HDC, cx: i32, cy: i32, r: i32, fill: u32, line: u32, cross: u32, bw: i32) {
    unsafe {
        dot(hdc, cx, cy, r, fill, line, bw);
        let k = r as f32 * 0.42;
        let (x, y) = (cx as f32, cy as f32);
        let w = (r as f32 * 0.22).max(1.5);
        aa_line(hdc, (x - k, y - k), (x + k, y + k), cross, w);
        aa_line(hdc, (x - k, y + k), (x + k, y - k), cross, w);
    }
}

/// Sam wygładzony obrys zaokrąglonego prostokąta (bez wypełnienia).
unsafe fn rframe(hdc: HDC, r: (i32, i32, i32, i32), rad: i32, line: u32, bw: i32) {
    unsafe {
        let rf = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        if !aa_shape(hdc, rf, rad as f32, None, Some((line, bw as f32))) {
            let pen = CreatePen(PS_SOLID, bw, rgb(line));
            let op = SelectObject(hdc, pen.into());
            let ob = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let _ = RoundRect(hdc, r.0, r.1, r.2, r.3, rad * 2, rad * 2);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            let _ = DeleteObject(pen.into());
        }
    }
}

unsafe fn rrect(hdc: HDC, r: (i32, i32, i32, i32), rad: i32, fill: u32, line: u32, bw: i32) {
    unsafe {
        let rf = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        if aa_shape(hdc, rf, rad as f32, Some(fill), (bw > 0).then_some((line, bw as f32))) {
            return;
        }
        let brush = CreateSolidBrush(rgb(fill));
        let pen = if bw > 0 { CreatePen(PS_SOLID, bw, rgb(line)) } else { CreatePen(PS_NULL, 0, rgb(line)) };
        let ob = SelectObject(hdc, brush.into());
        let op = SelectObject(hdc, pen.into());
        let _ = RoundRect(hdc, r.0, r.1, r.2, r.3, rad * 2, rad * 2);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }
}

unsafe fn text(hdc: HDC, font: HFONT, color: u32, s: &str, r: (i32, i32, i32, i32), flags: DRAW_TEXT_FORMAT) {
    unsafe {
        let old = SelectObject(hdc, font.into());
        SetTextColor(hdc, rgb(color));
        SetBkMode(hdc, TRANSPARENT);
        let mut w16: Vec<u16> = s.encode_utf16().collect();
        let mut rc = RECT { left: r.0, top: r.1, right: r.2, bottom: r.3 };
        // tekst z zawijaniem (DT_WORDBREAK) może mieć wiele wierszy; reszta zawsze w jednym
        let lines = if flags.contains(DT_WORDBREAK) { DRAW_TEXT_FORMAT(0) } else { DT_SINGLELINE };
        DrawTextW(hdc, &mut w16, &mut rc, flags | DT_NOPREFIX | lines);
        SelectObject(hdc, old);
    }
}

unsafe fn dot(hdc: HDC, cx: i32, cy: i32, r: i32, col: u32, line: u32, bw: i32) {
    unsafe {
        let rf = ((cx - r) as f32, (cy - r) as f32, (cx + r) as f32, (cy + r) as f32);
        if aa_shape(hdc, rf, r as f32, Some(col), (bw > 0).then_some((line, bw as f32))) {
            return;
        }
        let brush = CreateSolidBrush(rgb(col));
        let pen = if bw > 0 { CreatePen(PS_SOLID, bw, rgb(line)) } else { CreatePen(PS_NULL, 0, rgb(line)) };
        let ob = SelectObject(hdc, brush.into());
        let op = SelectObject(hdc, pen.into());
        let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }
}

/// A card: optional offset shadow, then fill + outline.
unsafe fn card(hdc: HDC, s: f32, p: &Pal, r: (i32, i32, i32, i32)) {
    unsafe {
        let rr = (px(r.0, s), px(r.1, s), px(r.2, s), px(r.3, s));
        if p.shadow != (0, 0) {
            let (dx, dy) = (px(p.shadow.0, s), px(p.shadow.1, s));
            rrect(hdc, (rr.0 + dx, rr.1 + dy, rr.2 + dx, rr.3 + dy), px(p.rad, s), p.shadow_col, p.shadow_col, 0);
        }
        rrect(hdc, rr, px(p.rad, s), p.card, p.line, px(p.bw, s).max(if p.bw > 0 { 1 } else { 0 }));
    }
}

/// Rysuje okno. Gdy do odświeżenia jest tylko podgląd kamery (nowa klatka), rysuje sam podgląd, bez reszty okna.
unsafe fn paint(hwnd: HWND, hdc: HDC, dirty: RECT) {
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        let Some(ui) = ui.as_mut() else { return };
        unsafe {
            let pv = ui.st.pv;
            let only_preview = ui.st.tab == 0
                && pv.2 > pv.0
                && dirty.left >= pv.0
                && dirty.top >= pv.1
                && dirty.right <= pv.2
                && dirty.bottom <= pv.3;
            if only_preview {
                // obraz i ramka składane w buforze i kopiowane na ekran naraz: bez migania ramki przy każdej klatce;
                // przy każdej klatce kamery tylko motyw i stan kamery (bez składania całego widoku okna)
                let theme = ST.theme.lock().unwrap().clone();
                let p = palette(&theme);
                let set = crate::settings::get();
                let (w, h) = (pv.2 - pv.0, pv.3 - pv.1);
                let mem = BackBuf::get(&mut ui.pbuf, hdc, w, h);
                let bg = CreateSolidBrush(rgb(p.card)); // rogi poza zaokrągleniem mają kolor karty pod spodem
                FillRect(mem, &RECT { left: 0, top: 0, right: w, bottom: h }, bg);
                let _ = DeleteObject(bg.into());
                view::draw_preview(mem, ui.scale, &ui.fonts, &mut ui.st, &p, cam_state() == CAM_LIVE, &set, (pv.0, pv.1));
                let _ = BitBlt(hdc, pv.0, pv.1, w, h, Some(mem), 0, 0, SRCCOPY);
                return;
            }
            let v = view(&ui.slow); // bez dysku/rejestru: wolne dane z ostatniego odświeżenia timera
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let mem = BackBuf::get(&mut ui.buf, hdc, w, h);
            view::draw(mem, ui.scale, &ui.fonts, &mut ui.st, &v);
            let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
        }
    });
}

fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32)
}

/// Okno wyboru pliku z obrazem.
unsafe fn pick_image(hwnd: HWND) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    unsafe {
        let filter: Vec<u16> = format!("{}\0*.gif;*.png;*.jpg;*.jpeg;*.webp\0\0", tr!("Obrazy (GIF, PNG, JPEG, WebP)", "Images (GIF, PNG, JPEG, WebP)")).encode_utf16().collect();
        let mut buf = vec![0u16; 1024];
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
            ..Default::default()
        };
        if !GetOpenFileNameW(&mut ofn).as_bool() {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

/// Wykonuje akcję wymagającą okna dialogowego (już bez blokady stanu okna).
unsafe fn run_post(hwnd: HWND, post: view::Post) {
    unsafe {
        match post {
            view::Post::Nothing => {}
            view::Post::Hide => {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            view::Post::Install => install_vcam(hwnd),
            view::Post::Pair(open) => {
                if open {
                    crate::open_pairing();
                } else {
                    crate::close_pairing();
                }
                refresh_now();
            }
            view::Post::OpenPawnio => {
                let u = wide(crate::cpusensor::PAWNIO_URL);
                ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(u.as_ptr()), None, None, SW_SHOWNORMAL);
                view::note(tr!("Zainstaluj PawnIO ze strony, potem kliknij „Włącz temperaturę CPU”.", "Install PawnIO from the website, then click “Enable CPU temperature”."));
            }
            view::Post::Pick => {
                if let Some(p) = pick_image(hwnd) {
                    view::load_image(p);
                }
            }
            view::Post::PickColor(i) => {
                // systemowe okno wyboru koloru dla motywu „Własny”
                use windows::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
                let cur = crate::settings::get().custom;
                let v = [cur.bg, cur.card, cur.text, cur.accent, cur.accent2][i as usize];
                let mut custom = [rgb(0xffffff); 16];
                let mut cc = CHOOSECOLORW {
                    lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
                    hwndOwner: hwnd,
                    rgbResult: rgb(v),
                    lpCustColors: custom.as_mut_ptr(),
                    Flags: CC_RGBINIT | CC_FULLOPEN,
                    ..Default::default()
                };
                if ChooseColorW(&mut cc).as_bool() {
                    let c = cc.rgbResult.0;
                    let val = ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff);
                    crate::settings::update(|s| match i {
                        0 => s.custom.bg = val,
                        1 => s.custom.card = val,
                        2 => s.custom.text = val,
                        3 => s.custom.accent = val,
                        _ => s.custom.accent2 = val,
                    });
                    let dark = crate::status::split_theme(&ST.theme.lock().unwrap().clone()).1;
                    crate::set_theme(&crate::status::join_theme("wlasny", dark));
                }
            }
            view::Post::DelGif(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if confirm(hwnd, tr!("Usunąć GIF?", "Delete GIF?"), &trf!("„{name}” zniknie z folderu gifs.\n\nJeśli jest teraz ustawiony na telefonie, zostanie tam do czasu wybrania innego.", "“{name}” will disappear from the gifs folder.\n\nIf it is currently set on the phone, it stays there until you pick another one."), tr!("Usuń", "Delete")) {
                    match std::fs::remove_file(&path) {
                        Ok(()) => view::note(trf!("Usunięto GIF: {name}", "GIF deleted: {name}")),
                        Err(_) => view::note(tr!("Nie udało się usunąć pliku.", "Could not delete the file.")),
                    }
                }
            }
            view::Post::SetupSensor => setup_sensor(hwnd), // jedno okno UAC: kopia w Program Files + zadanie Harmonogramu
            view::Post::OpenNotifSettings => {
                ShellExecuteW(Some(hwnd), w!("open"), w!("ms-settings:notifications"), None, None, SW_SHOWNORMAL);
                view::note(tr!("Włącz „Powiadomienia”. Żeby nie wyskakiwały okienka, wyłącz dla Discorda tylko „Pokazuj banery”.", "Turn on “Notifications”. To avoid pop-ups, turn off only “Show notification banners” for Discord."));
            }
            view::Post::OpenGifs => {
                let d = wide(&view::gifs_dir().display().to_string());
                ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(d.as_ptr()), None, None, SW_SHOWNORMAL);
                view::note(tr!("Wrzuć pliki .gif do tego folderu, pojawią się w galerii.", "Drop .gif files into this folder and they will show up in the gallery."));
            }
            view::Post::DelDevice(ip) => {
                if confirm(hwnd, tr!("Usunąć urządzenie?", "Remove device?"), &trf!("{ip}\n\nŻeby znów sterować komputerem, trzeba je będzie sparować od nowa.", "{ip}\n\nTo control this computer again, it will have to be paired from scratch."), tr!("Usuń", "Remove")) {
                    crate::remove_device(&ip);
                    view::note(trf!("Usunięto urządzenie {ip}.", "Device removed: {ip}."));
                }
            }
        }
        invalidate(hwnd);
    }
    refresh(); // np. usunięty GIF znika z galerii od razu
}

/// Odświeżenie co 1 s. Schowane okno (w zasobniku) nie czyta dysku ani rejestru: potrzebny jest tylko dymek ikony,
/// a dane z dysku są wczytywane od razu przy pokazaniu okna (`refresh_now`).
fn refresh() {
    let hidden = UI.with(|u| u.borrow().as_ref().map(|ui| ui.hwnd)).is_some_and(|h| unsafe { !IsWindowVisible(h).as_bool() });
    let slow = if hidden { UI.with(|u| u.borrow().as_ref().map(|ui| ui.slow.clone())).unwrap_or_default() } else { read_slow() };
    refresh_with(slow);
}

/// Odświeżenie z odczytem dysku niezależnie od widoczności (okno właśnie się pokazuje).
fn refresh_now() {
    refresh_with(read_slow());
}

fn refresh_with(slow: Slow) {
    let v = view(&slow);
    let tip = format!(
        "Deck — {} | {}",
        if v.phone { tr!("iPhone połączony", "Phone connected") } else { tr!("iPhone brak", "Phone not connected") },
        cam_text(v.cam).trim_start_matches(tr!("Kamera: ", "Camera: "))
    );
    UI.with(|u| {
        if let Some(ui) = u.borrow_mut().as_mut() {
            ui.slow = slow;
            if ui.last.as_ref() != Some(&v) {
                ui.last = Some(v);
                unsafe {
                    let _ = InvalidateRect(Some(ui.hwnd), None, false);
                }
            }
            if ui.tip != tip {
                ui.tip = tip.clone();
                let nid = tray_data(ui.hwnd, ui.icon, &tip);
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                }
            }
        }
    });
}

// ---------- tray + autostart ----------

fn tray_data(hwnd: HWND, icon: HICON, tip: &str) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: icon,
        ..Default::default()
    };
    for (i, c) in tip.encode_utf16().take(nid.szTip.len() - 1).enumerate() {
        nid.szTip[i] = c;
    }
    nid
}

/// Autostart: wartość w HKCU\Software\Microsoft\Windows\CurrentVersion\Run (API rejestru, bez reg.exe).
fn autostart_enabled() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let name = wide(run_value());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

fn set_autostart(on: bool) {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};
    let name = wide(run_value());
    unsafe {
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let flag = if is_test() && !crate::status::exe_dir().join("test.flag").exists() { " --test" } else { "" };
            let cmd = wide(&format!("\"{exe}\" --hidden{flag}"));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, PCWSTR(name.as_ptr()), REG_SZ.0, Some(cmd.as_ptr() as *const _), (cmd.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, PCWSTR(name.as_ptr()));
        }
    }
}

unsafe fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn context_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let on = autostart_enabled();
        let (t_show, t_auto, t_quit) = (wide(tr!("Pokaż okno", "Show window")), wide(tr!("Uruchamiaj z Windows", "Start with Windows")), wide(tr!("Zakończ", "Quit")));
        let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, PCWSTR(t_show.as_ptr()));
        let _ = AppendMenuW(
            menu,
            if on { MF_STRING | MF_CHECKED } else { MF_STRING },
            MENU_AUTOSTART,
            PCWSTR(t_auto.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(t_quit.as_ptr()));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd); // required so the menu closes when clicking elsewhere
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        match cmd {
            MENU_SHOW => show(hwnd),
            MENU_AUTOSTART => set_autostart(!on),
            MENU_QUIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let tc = TASKBAR_CREATED.load(Ordering::Relaxed);
        if tc != 0 && msg == tc {
            // Eksplorator uruchomiony ponownie: ikona w zasobniku zniknęła, dodaj ją jeszcze raz
            UI.with(|u| {
                if let Some(ui) = u.borrow().as_ref() {
                    let nid = tray_data(ui.hwnd, ui.icon, &ui.tip);
                    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
                }
            });
            return LRESULT(0);
        }
        if msg == cmd_msg() && msg != 0 {
            // polecenie z drugiej instancji (`--pair`) albo z instalatora (zamknięcie przed aktualizacją)
            match wp.0 {
                CMD_PAIR => pair_now(hwnd),
                CMD_QUIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            return LRESULT(0);
        }
        match msg {
            WM_TIMER => {
                if wp.0 == TIMER_PAIR {
                    pair_now(hwnd);
                } else if wp.0 == TIMER_PREVIEW {
                    // nowa klatka z telefonu -> odśwież tylko podgląd (płynnie, bez przerysowywania całego okna)
                    let seq = crate::vcam::SEQ.load(Ordering::Relaxed);
                    let pv = UI.with(|u| u.borrow().as_ref().filter(|ui| ui.st.tab == 0 && ui.st.seq != seq).map(|ui| ui.st.pv));
                    if let Some(pv) = pv {
                        if IsWindowVisible(hwnd).as_bool() && pv.2 > pv.0 {
                            let r = RECT { left: pv.0, top: pv.1, right: pv.2, bottom: pv.3 };
                            let _ = InvalidateRect(Some(hwnd), Some(&r), false);
                        }
                    }
                    // trwające animacje (przełączniki, bloki w edytorze) -> kolejna klatka
                    if UI.with(|u| u.borrow().as_ref().is_some_and(|ui| ui.st.animating)) && IsWindowVisible(hwnd).as_bool() {
                        invalidate(hwnd);
                    }
                } else {
                    refresh();
                }
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1), // we paint everything ourselves (no flicker)
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                paint(hwnd, hdc, ps.rcPaint);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lp);
                let post = UI.with(|u| u.borrow_mut().as_mut().map(|ui| view::down(&mut ui.st, x, y)));
                let _ = SetCapture(hwnd);
                invalidate(hwnd);
                if let Some(post) = post {
                    if !matches!(post, view::Post::Nothing) {
                        let _ = ReleaseCapture();
                    }
                    run_post(hwnd, post);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_xy(lp);
                // przeciąganie albo samo podświetlenie tego, co jest pod kursorem
                if UI.with(|u| u.borrow_mut().as_mut().is_some_and(|ui| view::drag_move(&mut ui.st, x, y) || view::hover(&mut ui.st, x, y))) {
                    invalidate(hwnd);
                }
                // poproś o WM_MOUSELEAVE, żeby zgasić podświetlenie po wyjściu kursora z okna
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                // utrata myszy w trakcie przeciągania (np. Alt+Tab): zakończ przeciąganie, zapisz stan
                if UI.with(|u| u.borrow_mut().as_mut().is_some_and(|ui| view::up(&mut ui.st))) {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                if UI.with(|u| u.borrow_mut().as_mut().is_some_and(|ui| view::hover(&mut ui.st, -1, -1))) {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                if UI.with(|u| u.borrow_mut().as_mut().is_some_and(|ui| view::up(&mut ui.st))) {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                let (x, y) = lparam_xy(lp);
                if UI.with(|u| u.borrow().as_ref().is_some_and(|ui| view::dblclick(&ui.st, x, y))) {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut pt);
                let notches = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
                if UI.with(|u| u.borrow().as_ref().is_some_and(|ui| view::wheel(&ui.st, pt.x, pt.y, notches))) {
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                if (lp.0 & 0xffff) as u32 == HTCLIENT {
                    if let Some(c) = UI.with(|u| u.borrow().as_ref().and_then(|ui| view::cursor_for(&ui.st, pt.x, pt.y))) {
                        let _ = SetCursor(Some(LoadCursorW(None, c).unwrap_or_default()));
                        return LRESULT(1);
                    }
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wp.0 as *mut _);
                let mut buf = vec![0u16; 1024];
                let n = DragQueryFileW(hdrop, 0, Some(&mut buf));
                DragFinish(hdrop);
                if n > 0 {
                    let path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n as usize]));
                    UI.with(|u| {
                        if let Some(ui) = u.borrow_mut().as_mut() {
                            ui.st.tab = 1;
                        }
                    });
                    view::load_image(path);
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_SHOWWINDOW => {
                // timer 15 ms (podgląd kamery, animacje) chodzi tylko przy widocznym oknie; w zasobniku program nie budzi się 67×/s
                if wp.0 != 0 {
                    SetTimer(Some(hwnd), TIMER_PREVIEW, 15, None);
                    refresh_now();
                } else {
                    let _ = KillTimer(Some(hwnd), TIMER_PREVIEW);
                    UI.with(|u| {
                        if let Some(ui) = u.try_borrow_mut().ok().as_mut().and_then(|g| g.as_mut()) {
                            BackBuf::free(&mut ui.buf); // kilka MB pamięci GDI wraca do systemu
                            BackBuf::free(&mut ui.pbuf);
                        }
                    });
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_SIZE => {
                if wp.0 as u32 == SIZE_MINIMIZED {
                    let _ = ShowWindow(hwnd, SW_HIDE); // minimize == hide to tray
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = ShowWindow(hwnd, SW_HIDE); // X also hides; quit from the tray menu
                LRESULT(0)
            }
            WM_TRAY => {
                match (lp.0 as u32) & 0xffff {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => show(hwnd),
                    WM_RBUTTONUP => context_menu(hwnd),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                UI.with(|u| {
                    if let Some(ui) = u.borrow().as_ref() {
                        let nid = tray_data(ui.hwnd, ui.icon, "");
                        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
                    }
                });
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn make_icon() -> HICON {
    unsafe {
        CreateIconFromResourceEx(include_bytes!("icon.png"), true, 0x0003_0000, 0, 0, LR_DEFAULTSIZE)
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    }
}

fn font(height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

/// `pair` = od razu otwórz parowanie i pokaż kod QR (`deck.exe --pair`, np. po instalacji).
pub fn run(hidden: bool, pair: bool) {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_SYSTEM_AWARE,
        );
        let scale = GetDpiForSystem() as f32 / 96.0;
        gdip_init();
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let icon = make_icon();
        let class = w!("DeckWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: CS_DBLCLKS,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rc = RECT { left: 0, top: 0, right: px(CW, scale), bottom: px(CH, scale) };
        let _ = AdjustWindowRect(&mut rc, style, false);
        let title = wide(window_title());
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR(title.as_ptr()),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rc.right - rc.left,
            rc.bottom - rc.top,
            None,
            None,
            Some(hinst),
            None,
        )
        .unwrap();

        let fonts = Fonts {
            title: font(-px(24, scale), 800),
            small: font(-px(12, scale), 600),
            normal: font(-px(16, scale), 500),
            code: font(-px(36, scale), 800),
            btn: font(-px(14, scale), 700),
            lab: font(-px(14, scale), 500),
        };
        UI.with(|u| {
            *u.borrow_mut() =
                Some(Ui { hwnd, icon, fonts, scale, last: None, slow: Slow::default(), tip: String::new(), st: view::St::new(), buf: None, pbuf: None })
        });
        let nid = tray_data(hwnd, icon, "Deck");
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        refresh();
        SetTimer(Some(hwnd), TIMER_ID, 1000, None);
        // TIMER_PREVIEW (15 ms) włącza WM_SHOWWINDOW, gdy okno jest widoczne
        DragAcceptFiles(hwnd, true); // przeciągnięcie obrazu/GIF-a na okno
        if !hidden {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        if pair {
            pair_now(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
