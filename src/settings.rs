//! Ustawienia użytkownika (settings.json w folderze danych): parametry kamery i to, co widać na telefonie.
//! Zmieniane w oknie Deck (zakładki Kamera / Układ / Widżety). Każda zmiana podbija licznik `subscribe()`,
//! więc serwer od razu przekazuje ją telefonowi (WebSocket kamery + strumień SSE).
use crate::status::{data_path, write_atomic};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex},
};
use tokio::sync::watch;

const FILE: &str = "settings.json";
/// Największy plik obrazu/GIF-a, jaki wczytujemy.
pub const MAX_IMAGE: u64 = 12 * 1024 * 1024;
/// Efekty lampek (klucz, nazwa w oknie); te same liczy lightAt() w ui.html.
pub const LIGHT_FX: [(&str, &str); 7] = [
    ("twinkle", "Migotanie"),
    ("breathe", "Oddech"),
    ("chase", "Po kolei"),
    ("wave", "Fala"),
    ("alternate", "Na zmianę"),
    ("rainbow", "Tęcza"),
    ("steady", "Stałe"),
];
pub const STAT_KEYS: [&str; 5] = ["cpu", "cpu_temp", "gpu", "gpu_temp", "ram"];
/// Aplikacje, których powiadomienia Windows mogą mieć własny kafelek na telefonie: (klucz, nazwa).
pub const NOTIF_APPS: [(&str, &str); 1] = [("messenger", "Messenger / Facebook")];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Cam {
    /// Obrót obrazu: 0 / 90 / 180 / 270 stopni.
    pub rotate: u16,
    /// Odbicie lustrzane obrazu wysyłanego do komputera.
    pub mirror: bool,
    /// Powiększenie 1.0 – 4.0.
    pub zoom: f32,
    /// Przesunięcie kadru jako ułamek szerokości/wysokości obrazu (+ = w prawo/w dół). Telefon przycina do dostępnego zapasu.
    pub pan_x: f32,
    pub pan_y: f32,
    /// Wysokość obrazu: 540 / 720 / 1080 (szerokość = 16:9).
    pub height: u16,
    pub fps: u8,
    /// Jakość JPEG 40–95.
    pub quality: u8,
    /// Ozdoby dorysowywane na obrazie kamery: "none", "lights" (lampki u góry), "snow" (lampki + śnieg).
    pub deco: String,
    /// Ozdoby włączone automatycznie przez motyw Święta (zdejmowane przy zmianie motywu).
    pub deco_auto: bool,
    /// Efekt lampek: twinkle (migotanie), breathe (oddech), chase (po kolei), wave (fala), alternate (na zmianę), rainbow (tęcza), steady (stałe).
    pub lights: String,
    /// Ilość śniegu na kamerze w % (100% ≈ 600 płatków).
    pub snow: u8,
}

impl Default for Cam {
    fn default() -> Self {
        Cam { rotate: 0, mirror: false, zoom: 1.0, pan_x: 0.0, pan_y: 0.0, height: 720, fps: 30, quality: 75, deco: "none".into(), deco_auto: false, lights: "twinkle".into(), snow: 30 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Widgets {
    /// Które kafelki są w bloku powiadomień.
    pub claude: bool,
    pub discord: bool,
    pub mic: bool,
    /// Powiadomienia wokół GIF-a w bloku GIF: "off" (osobny blok), "L" (kolumna z prawej + wiersz na dole), "J" (kolumna z lewej + wiersz na dole).
    pub notif_wrap: String,
    /// Dodatkowe kafelki z powiadomień Windows (klucze z NOTIF_APPS), np. "messenger".
    pub apps: Vec<String>,
    /// Widoczne kafelki statystyk (klucze z STAT_KEYS).
    pub stats: Vec<String>,
    /// "cover" (wypełnij, przytnij) albo "contain" (cały obraz).
    pub image_fit: String,
    /// Ramka (karta) wokół obrazu; bez ramki obraz leży bezpośrednio na tle (dobre dla GIF-ów z wyciętym tłem).
    pub image_frame: bool,
    /// Usuwanie jednolitego tła z GIF-a (od krawędzi obrazu).
    pub image_cut: bool,
    /// Tolerancja koloru tła przy wycinaniu, 0–100.
    pub image_tol: u8,
}

impl Default for Widgets {
    fn default() -> Self {
        Widgets {
            claude: true,
            discord: true,
            mic: true,
            notif_wrap: "off".into(),
            apps: Vec::new(),
            stats: STAT_KEYS.iter().map(|s| s.to_string()).collect(),
            image_fit: "contain".into(),
            image_frame: true,
            image_cut: false,
            image_tol: 30,
        }
    }
}

/// Motyw „Własny”: kilka kolorów wiodących, z których okno i telefon wyliczają resztę.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct CustomTheme {
    pub bg: u32,
    pub card: u32,
    pub text: u32,
    /// akcent 1: Play, kod parowania, zaznaczenia
    pub accent: u32,
    /// akcent 2: Wycisz, cel głośności
    pub accent2: u32,
}

impl Default for CustomTheme {
    fn default() -> Self {
        CustomTheme { bg: 0x2b2d42, card: 0xedf2f4, text: 0x2b2d42, accent: 0xef233c, accent2: 0xf4a261 }
    }
}

/// Siatka ekranu telefonu (układ bez kamery): GRID_C kolumn × GRID_R wierszy predefiniowanych pól.
pub const GRID_C: u8 = 6;
pub const GRID_R: u8 = 4;
/// (klucz bloku, nazwa w oknie)
pub const BLOCKS: [(&str, &str); 6] =
    [("keys", "Klawisze"), ("vol", "Głośność"), ("music", "Muzyka"), ("notif", "Powiadomienia"), ("stats", "Statystyki"), ("gif", "GIF / obraz")];

/// Blok na siatce: kolumna, wiersz, szerokość i wysokość w polach.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Block {
    pub id: String,
    pub c: u8,
    pub r: u8,
    pub w: u8,
    pub h: u8,
}

impl Block {
    pub fn new(id: &str, c: u8, r: u8, w: u8, h: u8) -> Block {
        Block { id: id.into(), c, r, w, h }
    }
    // liczone w u16: wartości z pliku/telefonu mogą być dowolne (u8 by się przepełnił)
    pub fn overlaps(&self, o: &Block) -> bool {
        let (sc, sr, sw, sh) = (self.c as u16, self.r as u16, self.w as u16, self.h as u16);
        let (oc, or, ow, oh) = (o.c as u16, o.r as u16, o.w as u16, o.h as u16);
        sc < oc + ow && oc < sc + sw && sr < or + oh && or < sr + sh
    }
    pub fn fits(&self) -> bool {
        let (mw, mh) = block_min(&self.id);
        self.w >= mw && self.h >= mh && self.c as u16 + self.w as u16 <= GRID_C as u16 && self.r as u16 + self.h as u16 <= GRID_R as u16
    }
}

/// Najmniejszy sensowny rozmiar bloku (szer., wys. w polach), żeby treść się nie rozjeżdżała.
pub fn block_min(id: &str) -> (u8, u8) {
    match id {
        "music" | "keys" => (2, 1),
        _ => (1, 1),
    }
}

/// Jasność programu w procentach (do rysowania okna; bez kopiowania całych ustawień).
pub fn brightness() -> u8 {
    SET.lock().unwrap().brightness
}

/// Najniższa jasność programu (poniżej ekran byłby nieczytelny).
pub const MIN_BRIGHTNESS: u8 = 30;

/// Gotowe układy: 0 domyślny, 1 GIF (klawisze | GIF | kolumna powiadomień, pod spodem muzyka i statystyki), 2 minimalny, 3 tylko klawisze.
pub fn preset_layout(i: usize) -> Vec<Block> {
    let b = Block::new;
    match i {
        1 => vec![b("keys", 0, 0, 2, 2), b("vol", 2, 0, 1, 2), b("gif", 3, 0, 2, 2), b("notif", 5, 0, 1, 2), b("music", 0, 2, 3, 2), b("stats", 3, 2, 3, 2)],
        2 => vec![b("keys", 0, 0, 4, 3), b("vol", 4, 0, 2, 3), b("music", 0, 3, 6, 1)],
        3 => vec![b("keys", 0, 0, 4, 4), b("vol", 4, 0, 2, 4)],
        _ => vec![b("keys", 0, 0, 2, 2), b("vol", 2, 0, 1, 2), b("notif", 3, 0, 3, 1), b("stats", 3, 1, 3, 3), b("music", 0, 2, 3, 2)],
    }
}

/// Wolne miejsce na blok (najpierw większe rozmiary), albo None.
pub fn free_spot(layout: &[Block], id: &str) -> Option<Block> {
    let (mw, mh) = block_min(id);
    for (w, h) in [(2u8, 2u8), (3, 1), (2, 1), (1, 2), (1, 1)].into_iter().filter(|(w, h)| *w >= mw && *h >= mh) {
        for r in 0..GRID_R {
            for c in 0..GRID_C {
                let nb = Block::new(id, c, r, w, h);
                if nb.fits() && !layout.iter().any(|o| o.overlaps(&nb)) {
                    return Some(nb);
                }
            }
        }
    }
    None
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub cam: Cam,
    pub widgets: Widgets,
    /// Ułożenie bloków na ekranie telefonu (bloku nie ma na liście = ukryty).
    pub layout: Vec<Block>,
    /// Wersja własnego obrazu (do omijania pamięci podręcznej); 0 = brak obrazu. Ustawiana tylko przez serwer.
    pub image_ver: u64,
    /// Skąd jest obraz: "builtin:bunny", "gifs:plik.gif" albo nazwa wybranego pliku (do podświetlenia w galerii). Ustawiana tylko przez serwer.
    pub image_name: String,
    /// Kolory motywu „Własny” (0xRRGGBB).
    pub custom: CustomTheme,
    /// Marginesy ekranu telefonu: automatycznie (bezpieczny obszar iPhone'a, np. pod notch) albo własne.
    pub margin_auto: bool,
    /// Własne marginesy w px (CSS telefonu): lewy, prawy, górny, dolny.
    pub margins: [u8; 4],
    /// Język interfejsu (okno, telefon): "pl", "en" albo "" = jak w Windows.
    pub lang: String,
    /// Jasność programu w procentach (okno i telefon; 100 = bez przyciemnienia, najniżej 30).
    pub brightness: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { cam: Cam::default(), widgets: Widgets::default(), layout: preset_layout(0), image_ver: 0, image_name: String::new(), custom: CustomTheme::default(), margin_auto: true, margins: [16, 16, 20, 20], lang: String::new(), brightness: 100 }
    }
}

impl Settings {
    /// Walidacja w pamięci (bez dostępu do dysku: wołana też przy każdym ruchu suwaka).
    fn sanitize(&mut self) {
        // układ: znane bloki, każdy raz, w granicach siatki, bez nakładania
        let mut ok: Vec<Block> = Vec::new();
        for b in std::mem::take(&mut self.layout) {
            if BLOCKS.iter().any(|(k, _)| *k == b.id) && !ok.iter().any(|o| o.id == b.id) && b.fits() && !ok.iter().any(|o| o.overlaps(&b)) {
                ok.push(b);
            }
        }
        self.layout = ok;
        self.margins = self.margins.map(|m| m.min(80));
        self.brightness = self.brightness.clamp(MIN_BRIGHTNESS, 100);
        if !["pl", "en"].contains(&self.lang.as_str()) {
            self.lang.clear();
        }
        crate::i18n::set(&self.lang);
        let c = &mut self.cam;
        if ![0, 90, 180, 270].contains(&c.rotate) {
            c.rotate = 0;
        }
        c.zoom = if c.zoom.is_finite() { c.zoom.clamp(1.0, 4.0) } else { 1.0 };
        c.pan_x = if c.pan_x.is_finite() { c.pan_x.clamp(-2.0, 2.0) } else { 0.0 };
        c.pan_y = if c.pan_y.is_finite() { c.pan_y.clamp(-2.0, 2.0) } else { 0.0 };
        if ![540, 720, 1080].contains(&c.height) {
            c.height = 720;
        }
        c.fps = c.fps.clamp(10, 60);
        c.quality = c.quality.clamp(40, 95);
        c.snow = c.snow.min(100);
        if !LIGHT_FX.iter().any(|(k, _)| *k == c.lights) {
            c.lights = "twinkle".into();
        }
        if !["lights", "snow"].contains(&c.deco.as_str()) {
            c.deco = "none".into();
        }
        let w = &mut self.widgets;
        // bez powtórzeń, w stałej kolejności (dedup() usuwał tylko sąsiednie duplikaty)
        w.stats = STAT_KEYS.iter().filter(|k| w.stats.iter().any(|s| s == *k)).map(|k| k.to_string()).collect();
        w.apps = NOTIF_APPS.iter().filter(|(k, _)| w.apps.iter().any(|a| a == k)).map(|(k, _)| k.to_string()).collect();
        if !["L", "J"].contains(&w.notif_wrap.as_str()) {
            w.notif_wrap = "off".into();
        }
        if w.image_fit != "cover" {
            w.image_fit = "contain".into();
        }
        w.image_tol = w.image_tol.min(100);
    }

    /// Maksymalne przesunięcie kadru (ułamek szer./wys.) przy danym powiększeniu i obrocie,
    /// przy założeniu kamery 16:9 (tak liczy też telefon, tylko z prawdziwymi wymiarami).
    pub fn pan_limits(&self) -> (f32, f32) {
        let side = self.cam.rotate % 180 == 90;
        let (rw, rh) = if side { (9.0f32, 16.0f32) } else { (16.0, 9.0) };
        let (w, h) = (16.0f32, 9.0f32);
        let sc = (w / rw).max(h / rh) * self.cam.zoom;
        (((rw * sc - w) / 2.0).max(0.0) / w, ((rh * sc - h) / 2.0).max(0.0) / h)
    }
}

static SET: LazyLock<Mutex<Settings>> = LazyLock::new(|| {
    let mut s: Settings =
        std::fs::read_to_string(data_path(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    s.sanitize();
    if image_path().is_none() {
        s.image_ver = 0;
    }
    Mutex::new(s)
});

static TX: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

/// Licznik zmian ustawień (do natychmiastowego powiadamiania telefonu).
pub fn subscribe() -> watch::Receiver<u64> {
    TX.subscribe()
}

fn bump() {
    TX.send_modify(|v| *v += 1);
}

pub fn get() -> Settings {
    SET.lock().unwrap().clone()
}

fn save(s: &Settings) {
    if let Ok(t) = serde_json::to_string_pretty(s) {
        let _ = write_atomic(&data_path(FILE), t.as_bytes());
    }
}

/// Zmienia ustawienia i zapisuje je na dysk.
pub fn update(f: impl FnOnce(&mut Settings)) {
    update_inner(f, true);
}

/// Zmienia ustawienia bez zapisu na dysk (np. w trakcie przeciągania suwaka); potem `flush()`.
pub fn update_live(f: impl FnOnce(&mut Settings)) {
    update_inner(f, false);
}

fn update_inner(f: impl FnOnce(&mut Settings), persist: bool) {
    let mut g = SET.lock().unwrap();
    let before = g.clone();
    let (ver, name) = (g.image_ver, g.image_name.clone());
    f(&mut g);
    g.image_ver = ver;
    g.image_name = name;
    g.sanitize();
    if *g != before {
        if persist {
            save(&g);
        }
        drop(g);
        bump();
    } else if persist {
        save(&g);
    }
}

/// Powiadom telefon i okno o zmianie poza ustawieniami (np. motyw wybrany na komputerze).
pub fn touch() {
    bump();
}

pub fn flush() {
    save(&SET.lock().unwrap());
}

// ---------- własny obraz / GIF ----------

const EXTS: [&str; 4] = ["gif", "png", "jpg", "webp"];
const CUT_FILE: &str = "custom-image-cut.gif";

fn image_file(ext: &str) -> PathBuf {
    data_path(&format!("custom-image.{ext}"))
}

/// Oryginalny obraz wybrany przez użytkownika.
pub fn image_path() -> Option<PathBuf> {
    EXTS.iter().map(|e| image_file(e)).find(|p| p.exists())
}

pub fn image_is_gif() -> bool {
    image_path().is_some_and(|p| p.extension().is_some_and(|e| e == "gif"))
}

/// Plik, który dostaje telefon: wersja z wyciętym tłem, jeśli jest włączona i gotowa.
pub fn served_image() -> Option<PathBuf> {
    let p = image_path()?;
    let cut = data_path(CUT_FILE);
    if get().widgets.image_cut && image_is_gif() && cut.exists() {
        return Some(cut);
    }
    Some(p)
}

pub fn image_mime(p: &std::path::Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()) {
        Some("gif") => "image/gif",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    }
}

fn bump_image(g: &mut Settings) {
    g.image_ver = crate::status::now_secs().max(g.image_ver + 1);
}

/// Zapisuje własny obraz/GIF (rozpoznawany po początku pliku, nie po nazwie) i włącza go na telefonie.
pub fn save_image(bytes: &[u8], name: &str) -> Result<(), &'static str> {
    if bytes.len() as u64 > MAX_IMAGE {
        return Err(tr!("Plik jest za duży (maksymalnie 12 MB).", "The file is too large (12 MB max)."));
    }
    let ext = if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpg"
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        return Err(tr!("To nie jest GIF, PNG, JPEG ani WebP.", "This is not a GIF, PNG, JPEG or WebP file."));
    };
    // nowy plik zapisany w całości, zanim znikną stare (przerwany zapis nie zostawia uciętego obrazu)
    let dst = image_file(ext);
    let tmp = data_path(&format!("custom-image.new.{ext}"));
    std::fs::write(&tmp, bytes).map_err(|_| tr!("Nie można zapisać pliku.", "Cannot save the file."))?;
    for e in EXTS {
        let _ = std::fs::remove_file(image_file(e));
    }
    let _ = std::fs::remove_file(data_path(CUT_FILE));
    if std::fs::rename(&tmp, &dst).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(tr!("Nie można zapisać pliku.", "Cannot save the file."));
    }
    {
        let mut g = SET.lock().unwrap();
        bump_image(&mut g);
        if !g.layout.iter().any(|b| b.id == "gif") {
            if let Some(b) = free_spot(&g.layout, "gif") {
                g.layout.push(b);
            }
        }
        g.image_name = name.to_string();
        save(&g);
    }
    bump();
    if ext == "gif" && get().widgets.image_cut {
        reprocess_cut();
    }
    Ok(())
}

pub fn clear_image() {
    for e in EXTS {
        let _ = std::fs::remove_file(image_file(e));
    }
    let _ = std::fs::remove_file(data_path(CUT_FILE));
    {
        let mut g = SET.lock().unwrap();
        g.image_ver = 0;
        g.image_name.clear();
        save(&g);
    }
    bump();
}

/// Przelicza GIF z wyciętym tłem (wołać w osobnym wątku: przy dużych GIF-ach trwa chwilę).
/// Wątki przeliczające tło czekają na siebie; wynik dla nieaktualnej tolerancji albo innego obrazu jest odrzucany.
pub fn reprocess_cut() {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let s = get();
    let Some(src) = image_path().filter(|_| image_is_gif()) else { return };
    if !s.widgets.image_cut {
        return;
    }
    if std::fs::metadata(&src).map_or(true, |m| m.len() > MAX_IMAGE) {
        return;
    }
    let Ok(bytes) = std::fs::read(&src) else { return };
    let tol = s.widgets.image_tol;
    let out = crate::status::catch(|| cut_gif(&bytes, tol));
    let now = get();
    if now.widgets.image_tol != tol || !now.widgets.image_cut || now.image_ver != s.image_ver {
        return; // w międzyczasie zmieniono tolerancję albo obraz: liczy już kolejny wątek
    }
    match out {
        Some(out) => {
            let _ = write_atomic(&data_path(CUT_FILE), &out);
            crate::status::say("image: GIF background removed");
        }
        None => {
            crate::status::say("image: could not process the GIF");
            return;
        }
    }
    {
        let mut g = SET.lock().unwrap();
        bump_image(&mut g);
        save(&g);
    }
    bump();
}

/// Wycina jednolite tło: kolor z rogów pierwszej klatki, zalewanie od krawędzi z tolerancją,
/// plus jedno przejście zdejmujące jasną/ciemną obwódkę. Każda klatka jest składana w pełny obraz.
fn cut_gif(src: &[u8], tol: u8) -> Option<Vec<u8>> {
    use gif::{ColorOutput, DecodeOptions, DisposalMethod, Encoder, Frame, Repeat};
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    opts.set_memory_limit(gif::MemoryLimit::Bytes(std::num::NonZeroU64::new(32 * 1024 * 1024)?));
    let mut dec = opts.read_info(src).ok()?;
    let (w, h) = (dec.width() as usize, dec.height() as usize);
    if w == 0 || h == 0 || w * h > 1024 * 1024 {
        return None;
    }
    // wszystkie klatki trzymamy w pamięci: łączny limit, potem kolejne klatki są pomijane
    const BUDGET: usize = 256 * 1024 * 1024;
    let max_frames = (BUDGET / (w * h * 4)).clamp(1, 600);
    let mut canvas = vec![0u8; w * h * 4];
    let mut frames: Vec<(Vec<u8>, u16)> = Vec::new();
    let mut pending: Option<(DisposalMethod, (usize, usize, usize, usize), Option<Vec<u8>>)> = None;
    while let Ok(Some(fr)) = dec.read_next_frame() {
        // zastosuj usunięcie poprzedniej klatki
        if let Some((disp, (l, t, fw, fh), saved)) = pending.take() {
            match disp {
                DisposalMethod::Background => {
                    for y in t..(t + fh).min(h) {
                        for x in l..(l + fw).min(w) {
                            canvas[(y * w + x) * 4..(y * w + x) * 4 + 4].fill(0);
                        }
                    }
                }
                DisposalMethod::Previous => {
                    if let Some(s) = saved {
                        canvas = s;
                    }
                }
                _ => {}
            }
        }
        let (l, t, fw, fh) = (fr.left as usize, fr.top as usize, fr.width as usize, fr.height as usize);
        let saved = (fr.dispose == DisposalMethod::Previous).then(|| canvas.clone());
        let buf = &fr.buffer;
        for y in 0..fh {
            for x in 0..fw {
                let (cx, cy) = (l + x, t + y);
                if cx >= w || cy >= h {
                    continue;
                }
                let si = (y * fw + x) * 4;
                if si + 3 < buf.len() && buf[si + 3] != 0 {
                    let di = (cy * w + cx) * 4;
                    canvas[di..di + 4].copy_from_slice(&buf[si..si + 4]);
                }
            }
        }
        frames.push((canvas.clone(), fr.delay));
        pending = Some((fr.dispose, (l, t, fw, fh), saved));
        if frames.len() >= max_frames {
            break;
        }
    }
    if frames.is_empty() {
        return None;
    }
    // kolor tła: najczęstszy z czterech rogów pierwszej klatki
    let f0 = &frames[0].0;
    let corners = [0, w - 1, (h - 1) * w, h * w - 1].map(|i| [f0[i * 4], f0[i * 4 + 1], f0[i * 4 + 2], f0[i * 4 + 3]]);
    let bg = *corners.iter().max_by_key(|c| corners.iter().filter(|d| d == c).count())?;
    let thr = (tol as f32 * 2.2).max(1.0);
    let thr2 = thr * thr;
    let dist2 = |p: &[u8]| {
        let (dr, dg, db) = (p[0] as f32 - bg[0] as f32, p[1] as f32 - bg[1] as f32, p[2] as f32 - bg[2] as f32);
        dr * dr + dg * dg + db * db
    };
    for (rgba, _) in frames.iter_mut() {
        let is_bg = |rgba: &[u8], i: usize| rgba[i * 4 + 3] == 0 || dist2(&rgba[i * 4..i * 4 + 4]) <= thr2;
        let mut seen = vec![false; w * h];
        let mut stack: Vec<usize> = Vec::new();
        for x in 0..w {
            stack.push(x);
            stack.push((h - 1) * w + x);
        }
        for y in 0..h {
            stack.push(y * w);
            stack.push(y * w + w - 1);
        }
        while let Some(i) = stack.pop() {
            if seen[i] || !is_bg(rgba, i) {
                continue;
            }
            seen[i] = true;
            let (x, y) = (i % w, i / w);
            if x > 0 { stack.push(i - 1) }
            if x + 1 < w { stack.push(i + 1) }
            if y > 0 { stack.push(i - w) }
            if y + 1 < h { stack.push(i + w) }
        }
        for (i, s) in seen.iter().enumerate() {
            if *s {
                rgba[i * 4 + 3] = 0;
            }
        }
        // obwódka: piksele przy wyciętym tle, które są jeszcze dość podobne do tła
        let fringe2 = thr2 * 2.6;
        let mut kill = Vec::new();
        for i in 0..w * h {
            if rgba[i * 4 + 3] == 0 {
                continue;
            }
            let (x, y) = (i % w, i / w);
            let near = (x > 0 && seen[i - 1]) || (x + 1 < w && seen[i + 1]) || (y > 0 && seen[i - w]) || (y + 1 < h && seen[i + w]);
            if near && dist2(&rgba[i * 4..i * 4 + 4]) <= fringe2 {
                kill.push(i);
            }
        }
        for i in kill {
            rgba[i * 4 + 3] = 0;
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = Encoder::new(&mut out, w as u16, h as u16, &[]).ok()?;
        enc.set_repeat(Repeat::Infinite).ok()?;
        for (mut rgba, delay) in frames {
            let mut f = Frame::from_rgba_speed(w as u16, h as u16, &mut rgba, 10);
            f.delay = delay;
            f.dispose = DisposalMethod::Background;
            enc.write_frame(&f).ok()?;
        }
    }
    Some(out)
}
