//! Zawartość okna Deck: rysowanie (GDI, w stylu motywu z telefonu) i obsługa myszy.
//! Wszystkie ustawienia są tutaj, w zakładkach (bez przeglądarki):
//! Kamera (podgląd: przeciąganie = kadr, kółko = powiększenie), Układ (edytor ekranu telefonu na siatce + galeria GIF-ów),
//! Widżety (co jest w blokach, opcje obrazu), Urządzenia.
//! Interakcja jest animowana: podświetlenie pod kursorem, wciśnięcie przycisków, przesuwające się przełączniki,
//! a w edytorze blok jedzie za kursorem i płynnie wskakuje na pole siatki.
use super::*;
use crate::settings::{self, BLOCKS, Block, GRID_C, GRID_R, NOTIF_APPS, STAT_KEYS, Settings};
use std::collections::HashMap;
use std::sync::Mutex;

fn tabs() -> [&'static str; 4] {
    [tr!("Kamera", "Camera"), tr!("Układ", "Layout"), tr!("Widżety", "Widgets"), tr!("Urządzenia", "Devices")]
}

/// Krótki komunikat na dole okna (np. "Zapisano obraz"), ustawiany też z wątków roboczych.
static NOTE: Mutex<String> = Mutex::new(String::new());

pub fn note(s: impl Into<String>) {
    *NOTE.lock().unwrap() = s.into();
}

pub fn note_get() -> String {
    NOTE.lock().unwrap().clone()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// „Dodaj telefon”: otwiera parowanie (kod QR) / „Anuluj”: zamyka
    PairOpen,
    PairClose,
    Hide,
    Install,
    Autostart,
    Tab(u8),
    Preview,
    Rot(u16),
    Mirror,
    Zoom,
    ResetView,
    Height(u16),
    Fps(u8),
    Quality,
    Preset(u8),
    Widget(u8),
    App(u8),
    Stat(u8),
    PickImage,
    ClearImage,
    ImgFrame,
    ImgCut,
    Fit(bool),
    Tol,
    DelDevice(u16),
    Builtin(u8),
    UserGif(u16),
    UserGifDel(u16),
    GalPrev,
    GalNext,
    OpenGifs,
    /// edytor układu: przesuń / zmień rozmiar / ukryj blok (indeks w settings.layout), dodaj ukryty blok (indeks w BLOCKS)
    BlockMove(u8),
    BlockSize(u8),
    BlockHide(u8),
    BlockAdd(u8),
    MarginAuto,
    Theme(u8),
    /// Suwak jasności programu (30..100%).
    Brightness,
    /// Tryb jasny (false, słońce) albo ciemny (true, księżyc) dla bieżącego motywu.
    Mode(bool),
    Wrap(u8),
    Deco(u8),
    LightFx(u8),
    OpenNotifSettings,
    Snow,
    SetupSensor,
    OpenPawnio,
    CustomColor(u8),
    /// 0 lewy, 1 prawy, 2 górny, 3 dolny
    Margin(u8),
    /// Język interfejsu: 0 = polski, 1 = angielski (flagi w nagłówku okna).
    Lang(u8),
}

struct Hit {
    r: (i32, i32, i32, i32),
    a: Act,
}

type Cell = (u8, u8, u8, u8); // c, r, w, h
/// Miniatura: szerokość, wysokość, piksele RGBA.
/// Miniatura RGBA (szer., wys., piksele); Rc, żeby rysowanie nie kopiowało pikseli przy każdej klatce.
type Thumb = std::rc::Rc<(usize, usize, Vec<u8>)>;
/// Największy bok miniatury własnego GIF-a w pamięci (kafelek ma ~46 px logicznych; zapas na wysokie DPI).
const THUMB_MAX: usize = 128;

/// Zmniejsza obraz RGBA do boku `max` (najbliższy piksel, jak rysowanie kafelka: pixel-art zostaje ostry).
fn shrink((w, h, rgba): (usize, usize, Vec<u8>), max: usize) -> (usize, usize, Vec<u8>) {
    if w <= max && h <= max {
        return (w, h, rgba);
    }
    let sc = max as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * sc) as usize).max(1), ((h as f32 * sc) as usize).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        let sy = (y * h / nh).min(h - 1);
        for x in 0..nw {
            let sx = (x * w / nw).min(w - 1);
            out[(y * nw + x) * 4..(y * nw + x) * 4 + 4].copy_from_slice(&rgba[(sy * w + sx) * 4..(sy * w + sx) * 4 + 4]);
        }
    }
    (nw, nh, out)
}
/// Ekran telefonu, zanim telefon zgłosi własny: typowy iPhone w poziomie [szer, wys, lewy, prawy, górny, dolny].
const DEFAULT_SCREEN: [f32; 6] = [844.0, 390.0, 47.0, 47.0, 0.0, 21.0];
pub const GIFS_DIR: &str = "gifs";

#[derive(Clone, Copy)]
enum Drag {
    Slider { a: Act, x0: i32, x1: i32 },
    Pan { x: i32, y: i32, p0: (f32, f32) },
    /// x, y = gdzie złapano; mx, my = gdzie jest teraz kursor
    Block { i: u8, resize: bool, x: i32, y: i32, mx: i32, my: i32, orig: Cell, cur: Cell },
}

/// Co zrobić po zwolnieniu blokady okna (okna dialogowe mają własną pętlę komunikatów).
pub enum Post {
    Nothing,
    /// otwórz (true) / zamknij (false) parowanie
    Pair(bool),
    Hide,
    Install,
    Pick,
    DelDevice(String),
    OpenGifs,
    OpenNotifSettings,
    SetupSensor,
    OpenPawnio,
    PickColor(u8),
    DelGif(std::path::PathBuf),
}

pub struct St {
    pub tab: u8,
    hits: Vec<Hit>,
    drag: Option<Drag>,
    hover: Option<Act>,
    pressed: Option<Act>,
    /// Animowane położenia bloków edytora (piksele) i wartości przełączników/zaznaczeń (0..1 albo indeks).
    anim: HashMap<String, [f32; 4]>,
    knobs: HashMap<String, f32>,
    /// Coś jeszcze się rusza: okno odświeża się co ~15 ms, aż animacje dojadą.
    pub animating: bool,
    /// Prostokąt podglądu kamery (piksele okna).
    pub pv: (i32, i32, i32, i32),
    /// Edytor układu: lewy górny róg siatki i rozmiar pola (piksele okna).
    grid: (f32, f32, f32, f32),
    pub autostart: bool,
    /// Numer ostatnio narysowanej klatki.
    pub seq: u64,
    ema_ms: f32,
    frames: u64,
    /// Miniatury: wbudowane scenki (raz) i własne GIF-y z folderu `gifs` (pamięć wg daty zmiany pliku).
    thumbs_builtin: Vec<Thumb>,
    thumbs_user: HashMap<std::path::PathBuf, (std::time::SystemTime, Option<Thumb>)>,
    user_gifs: Vec<std::path::PathBuf>,
    /// Strona galerii GIF-ów.
    gal_page: usize,
}

impl St {
    pub fn new() -> St {
        St {
            tab: 0,
            hits: Vec::new(),
            drag: None,
            hover: None,
            pressed: None,
            anim: HashMap::new(),
            knobs: HashMap::new(),
            animating: false,
            pv: (0, 0, 0, 0),
            grid: (0.0, 0.0, 1.0, 1.0),
            autostart: autostart_enabled(),
            seq: 0,
            ema_ms: 0.0,
            frames: 0,
            thumbs_builtin: crate::sprites::NAMES.iter().map(|(k, _)| std::rc::Rc::new(crate::sprites::thumb(k))).collect(),
            thumbs_user: Default::default(),
            user_gifs: Vec::new(),
            gal_page: 0,
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Act> {
        self.hits.iter().rev().find(|h| x >= h.r.0 && x < h.r.2 && y >= h.r.1 && y < h.r.3).map(|h| h.a)
    }

    pub fn over_preview(&self, x: i32, y: i32) -> bool {
        self.tab == 0 && x >= self.pv.0 && x < self.pv.2 && y >= self.pv.1 && y < self.pv.3
    }

    fn is_hover(&self, a: Act) -> bool {
        self.hover == Some(a) && self.drag.is_none()
    }

    fn is_pressed(&self, a: Act) -> bool {
        self.pressed == Some(a)
    }

    /// Płynne dojście wartości do celu (wołane przy każdym rysowaniu).
    fn ease(&mut self, key: String, target: f32) -> f32 {
        let v = self.knobs.entry(key).or_insert(target);
        let d = target - *v;
        if d.abs() > 0.004 {
            *v += d * 0.3;
            self.animating = true;
        } else {
            *v = target;
        }
        *v
    }
}

// ---------- małe kontrolki ----------

fn bw(p: &Pal, s: f32) -> i32 {
    px(p.bw, s).max(if p.bw > 0 { 1 } else { 0 })
}

/// Przycisk z cieniem; pod kursorem jaśniejszy, wciśnięty „wpada” w cień (jak na telefonie).
unsafe fn button(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, a: Act, r: (i32, i32, i32, i32), label: &str, primary: bool) {
    unsafe {
        let pressed = st.is_pressed(a);
        let (dx, dy) = if p.shadow != (0, 0) { (px(p.shadow.0 / 2 + 1, s), px(p.shadow.1 / 2 + 1, s)) } else { (0, 0) };
        if (dx, dy) != (0, 0) && !pressed {
            rrect(hdc, (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy), px(12, s), p.shadow_col, p.shadow_col, 0);
        }
        let rr = if pressed { (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy) } else { r };
        let base = if primary { p.accent } else { p.card };
        let fill = if st.is_hover(a) { mix_rgb(base, 0xffffff, 0.22) } else { base };
        rrect(hdc, rr, px(12, s), fill, p.line, bw(p, s));
        text(hdc, f.btn, if primary { p.accent_txt } else { p.txt }, label, rr, DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS);
        st.hits.push(Hit { r, a });
    }
}

/// Wiersz z etykietą i przełącznikiem po prawej (gałka płynnie przejeżdża). Cały wiersz jest klikalny.
unsafe fn toggle(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, a: Act, x: i32, y: i32, w: i32, label: &str, on: bool, enabled: bool) {
    unsafe {
        let row = (px(x, s), px(y, s), px(x + w, s), px(y + 30, s));
        if enabled && st.is_hover(a) {
            rrect(hdc, (row.0 - px(6, s), row.1, row.2 + px(4, s), row.3), px(10, s), mix_rgb(p.card, p.line, 0.06), mix_rgb(p.card, p.line, 0.06), 0);
        }
        let col = if enabled { p.txt } else { p.off };
        text(hdc, f.lab, col, label, (px(x, s), px(y, s), px(x + w - 56, s), px(y + 30, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        let k = st.ease(format!("{a:?}"), if on && enabled { 1.0 } else { 0.0 });
        let sw = (px(x + w - 48, s), px(y + 4, s), px(x + w, s), px(y + 26, s));
        rrect(hdc, sw, px(11, s), mix_rgb(p.off, p.ok, k), p.line, bw(p, s).min(px(2, s)));
        let kx = (x + w - 37) as f32 + 22.0 * k;
        let press = if st.is_pressed(a) { 1 } else { 0 };
        dot(hdc, px(kx as i32, s), px(y + 15, s), px(8 - press, s), 0xffffff, p.line, bw(p, s).min(px(2, s)));
        if enabled {
            st.hits.push(Hit { r: row, a });
        }
    }
}

/// Przełącznik segmentowy; zaznaczenie płynnie przesuwa się między segmentami.
unsafe fn seg(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, key: &str, x: i32, y: i32, w: i32, items: &[(&str, bool, Act)]) {
    unsafe {
        let outer = (px(x, s), px(y, s), px(x + w, s), px(y + 28, s));
        rrect(hdc, outer, px(10, s), p.card, p.line, bw(p, s).min(px(2, s)));
        let n = items.len() as f32;
        let sel = items.iter().position(|it| it.1).unwrap_or(0) as f32;
        let pos = st.ease(format!("seg:{key}"), sel);
        let (a, b) = (x as f32 + w as f32 * pos / n, x as f32 + w as f32 * (pos + 1.0) / n);
        rrect(hdc, (px(a as i32 + 3, s), px(y + 3, s), px(b as i32 - 3, s), px(y + 25, s)), px(8, s), p.accent, p.accent, 0);
        for (i, (label, on, act)) in items.iter().enumerate() {
            let (sa, sb) = (x + (w as f32 * i as f32 / n) as i32, x + (w as f32 * (i as f32 + 1.0) / n) as i32);
            let r = (px(sa, s), px(y, s), px(sb, s), px(y + 28, s));
            let near = (pos - i as f32).abs() < 0.5;
            let col = if near && *on { p.accent_txt } else if st.is_hover(*act) { p.accent } else { p.txt };
            text(hdc, f.btn, col, label, r, DT_CENTER | DT_VCENTER);
            st.hits.push(Hit { r, a: *act });
        }
    }
}

/// Suwak (ścieżka + gałka; gałka rośnie pod kursorem i w trakcie przeciągania).
unsafe fn slider(hdc: HDC, s: f32, p: &Pal, st: &mut St, a: Act, x: i32, y: i32, w: i32, frac: f32) {
    unsafe {
        let frac = frac.clamp(0.0, 1.0);
        let (x0, x1, cy) = (px(x + 8, s), px(x + w - 8, s), px(y + 14, s));
        rrect(hdc, (x0, cy - px(3, s), x1, cy + px(3, s)), px(3, s), p.off, p.off, 0);
        let kx = x0 + ((x1 - x0) as f32 * frac) as i32;
        rrect(hdc, (x0, cy - px(3, s), kx.max(x0 + 1), cy + px(3, s)), px(3, s), p.accent, p.accent, 0);
        let active = st.is_hover(a) || matches!(st.drag, Some(Drag::Slider { a: da, .. }) if da == a);
        let rad = st.ease(format!("{a:?}"), if active { 11.0 } else { 9.0 });
        dot(hdc, kx, cy, px(rad as i32, s), p.card, p.line, bw(p, s).min(px(2, s)).max(1));
        st.hits.push(Hit { r: (x0 - px(8, s), px(y, s), x1 + px(8, s), px(y + 28, s)), a });
    }
}

fn slider_range(a: Act) -> (f32, f32) {
    match a {
        Act::Zoom => (1.0, 4.0),
        Act::Quality => (40.0, 95.0),
        Act::Margin(_) => (0.0, 80.0),
        Act::Snow => (0.0, 100.0),
        Act::Brightness => (settings::MIN_BRIGHTNESS as f32, 100.0),
        _ => (0.0, 100.0), // Tol
    }
}

fn slider_value(st: &Settings, a: Act) -> f32 {
    match a {
        Act::Zoom => st.cam.zoom,
        Act::Quality => st.cam.quality as f32,
        Act::Margin(i) => st.margins[i as usize] as f32,
        Act::Snow => st.cam.snow as f32,
        Act::Brightness => st.brightness as f32,
        _ => st.widgets.image_tol as f32,
    }
}

fn frac_of(st: &Settings, a: Act) -> f32 {
    let (lo, hi) = slider_range(a);
    (slider_value(st, a) - lo) / (hi - lo)
}

fn set_slider(a: Act, frac: f32, live: bool) {
    let (lo, hi) = slider_range(a);
    let v = lo + (hi - lo) * frac.clamp(0.0, 1.0);
    let f = move |s: &mut Settings| match a {
        Act::Zoom => {
            s.cam.zoom = (v * 20.0).round() / 20.0;
            clamp_pan(s);
        }
        Act::Quality => s.cam.quality = ((v / 5.0).round() * 5.0) as u8,
        Act::Margin(i) => s.margins[i as usize] = v.round() as u8,
        Act::Snow => s.cam.snow = v.round() as u8,
        Act::Brightness => s.brightness = v.round() as u8,
        _ => s.widgets.image_tol = v.round() as u8,
    };
    if live { settings::update_live(f) } else { settings::update(f) }
}

fn clamp_pan(s: &mut Settings) {
    let (lx, ly) = s.pan_limits();
    s.cam.pan_x = s.cam.pan_x.clamp(-lx, lx);
    s.cam.pan_y = s.cam.pan_y.clamp(-ly, ly);
}

/// Automatyczne marginesy telefonu (jak w ui.html: boki = max(lewy, prawy, 16), góra/dół = max(górny, dolny, 20)).
fn auto_margins() -> [f32; 4] {
    let scr = ST.screen.lock().unwrap().unwrap_or(DEFAULT_SCREEN);
    let (h, v) = (scr[2].max(scr[3]).max(16.0), scr[4].max(scr[5]).max(20.0));
    [h, h, v, v]
}

fn block_short(id: &str) -> &'static str {
    match id {
        "vol" => tr!("Głośn.", "Vol."),
        "notif" => tr!("Powiad.", "Notif."),
        "stats" => tr!("Statyst.", "Stats"),
        "music" => tr!("Muzyka", "Music"),
        "gif" => "GIF",
        _ => tr!("Klawisze", "Keys"),
    }
}

fn block_label(id: &str) -> &'static str {
    BLOCKS.iter().find(|(k, _)| *k == id).map(|(_, n)| crate::i18n::name(n)).unwrap_or("?")
}

// ---------- rysowanie ----------

/// Cały widok okna. `hdc` to bufor w pamięci (bez migotania).
pub unsafe fn draw(hdc: HDC, s: f32, f: &Fonts, st: &mut St, v: &View) {
    unsafe {
        let p = palette(&v.theme);
        st.hits.clear();
        st.animating = false;
        let full = RECT { left: 0, top: 0, right: px(CW, s), bottom: px(CH, s) };
        let bg = CreateSolidBrush(rgb(p.bg));
        FillRect(hdc, &full, bg);
        let _ = DeleteObject(bg.into());
        let set = settings::get();

        // nagłówek
        let head = if is_test() { "DECK · TEST" } else { "DECK" };
        text(hdc, f.title, p.txt, head, (px(24, s), px(12, s), px(340, s), px(42, s)), DT_LEFT | DT_VCENTER);
        let addr = if v.addr.is_empty() { tr!("uruchamianie…", "starting…").to_string() } else { v.addr.clone() };
        text(hdc, f.small, p.dim, &addr, (px(24, s), px(40, s), px(340, s), px(58, s)), DT_LEFT | DT_VCENTER);

        // wybór języka: flagi PL / GB w prawym górnym rogu lewej kolumny (wybrana ma obwódkę w kolorze akcentu)
        for (i, en) in [false, true].into_iter().enumerate() {
            let a = Act::Lang(i as u8);
            let x = 262 + i as i32 * 42;
            let grow = st.ease(format!("{a:?}"), if st.is_hover(a) { 2.0 } else { 0.0 });
            let g = grow.round() as i32;
            let r = (px(x - g, s), px(14 - g, s), px(x + 34 + g, s), px(38 + g, s));
            if crate::i18n::is_en() == en {
                rrect(hdc, (r.0 - px(4, s), r.1 - px(4, s), r.2 + px(4, s), r.3 + px(4, s)), px(7, s), p.accent, p.line, px(1, s).max(1));
            }
            draw_flag(hdc, r, en);
            rframe(hdc, r, px(2, s), p.line, px(1, s).max(1));
            st.hits.push(Hit { r: (r.0 - px(4, s), r.1 - px(4, s), r.2 + px(4, s), r.3 + px(4, s)), a });
        }

        // ----- lewa kolumna: parowanie, stan, przyciski -----
        if v.pair_left > 0 {
            draw_pairing(hdc, s, &p, f, st, v);
        } else {
            draw_left(hdc, s, &p, f, st, v);
        }

        // ----- prawa karta z zakładkami -----
        draw_tabs(hdc, s, &p, f, st, v, &set);
    }
}

/// Flaga w prostokącie `r` (piksele okna): Polska (biało-czerwona) albo Wielka Brytania (Union Jack).
unsafe fn draw_flag(hdc: HDC, r: (i32, i32, i32, i32), en: bool) {
    unsafe {
        let saved = SaveDC(hdc);
        let _ = IntersectClipRect(hdc, r.0, r.1, r.2, r.3);
        let fill = |x0: i32, y0: i32, x1: i32, y1: i32, c: u32| {
            let b = CreateSolidBrush(rgb(c));
            FillRect(hdc, &RECT { left: x0, top: y0, right: x1, bottom: y1 }, b);
            let _ = DeleteObject(b.into());
        };
        let (w, h) = (r.2 - r.0, r.3 - r.1);
        if !en {
            fill(r.0, r.1, r.2, r.1 + h / 2, 0xFFFFFF);
            fill(r.0, r.1 + h / 2, r.2, r.3, 0xDC143C);
        } else {
            fill(r.0, r.1, r.2, r.3, 0x012169);
            let (x0, y0, x1, y1) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
            let hf = h as f32;
            aa_line(hdc, (x0, y0), (x1, y1), 0xFFFFFF, hf * 0.30);
            aa_line(hdc, (x0, y1), (x1, y0), 0xFFFFFF, hf * 0.30);
            aa_line(hdc, (x0, y0), (x1, y1), 0xC8102E, hf * 0.12);
            aa_line(hdc, (x0, y1), (x1, y0), 0xC8102E, hf * 0.12);
            let (cx, cy) = (r.0 + w / 2, r.1 + h / 2);
            let (a, b) = ((h as f32 * 0.22) as i32, (w as f32 * 0.12) as i32);
            fill(r.0, cy - a, r.2, cy + a, 0xFFFFFF);
            fill(cx - b, r.1, cx + b, r.3, 0xFFFFFF);
            let (a, b) = ((h as f32 * 0.13) as i32, (w as f32 * 0.07) as i32);
            fill(r.0, cy - a, r.2, cy + a, 0xC8102E);
            fill(cx - b, r.1, cx + b, r.3, 0xC8102E);
        }
        let _ = RestoreDC(hdc, saved);
    }
}

/// Parowanie otwarte: cała lewa kolumna to kod QR, kod do wpisania i krótka instrukcja (przez 2 minuty).
unsafe fn draw_pairing(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View) {
    unsafe {
        card(hdc, s, p, (20, 68, 340, CH - 46));
        text(hdc, f.small, p.dim, tr!("DODAJ TELEFON", "ADD PHONE"), (px(38, s), px(80, s), px(320, s), px(98, s)), DT_LEFT | DT_VCENTER);
        let left = format!("{}:{:02}", v.pair_left / 60, v.pair_left % 60);
        text(hdc, f.small, p.dim, &left, (px(200, s), px(80, s), px(322, s), px(98, s)), DT_RIGHT | DT_VCENTER);
        // kod QR: zawsze czarny na białym (aparat musi go odczytać w każdym motywie)
        let (qx, qy, qs) = (60, 106, 240);
        rrect(hdc, (px(qx, s), px(qy, s), px(qx + qs, s), px(qy + qs, s)), px(14, s), 0xffffff, p.line, bw(p, s).min(px(2, s)));
        draw_qr(hdc, &v.qr_url, px(qx + 12, s), px(qy + 12, s), px(qs - 24, s));
        text(hdc, f.lab, p.txt, tr!("Zeskanuj aparatem telefonu", "Scan with your phone's camera"), (px(30, s), px(354, s), px(330, s), px(376, s)), DT_CENTER | DT_VCENTER);

        let pill = (px(60, s), px(386, s), px(300, s), px(436, s));
        rrect(hdc, pill, px(14, s), p.accent, p.line, bw(p, s));
        text(hdc, f.code, p.accent_txt, &v.code, pill, DT_CENTER | DT_VCENTER);
        text(hdc, f.small, p.dim, tr!("albo wpisz ten kod na stronie Decka", "or enter this code on the Deck page"), (px(30, s), px(440, s), px(330, s), px(458, s)), DT_CENTER | DT_VCENTER);

        let steps = "1. Zeskanuj kod i otwórz link (iPhone: Safari, Android: Chrome).
2. Zainstaluj certyfikat i włącz mu zaufanie: strona pokaże jak, krok po kroku.
3. Wróć do przeglądarki i kliknij tu „Tak, to mój”.";
        text(hdc, f.small, p.txt, steps, (px(38, s), px(472, s), px(324, s), px(620, s)), DT_LEFT | DT_WORDBREAK);
        if !v.fp.is_empty() {
            let fp = trf!("Odcisk certyfikatu: {}", "Certificate fingerprint: {}", v.fp);
            text(hdc, f.small, p.dim, &fp, (px(38, s), px(626, s), px(324, s), px(644, s)), DT_LEFT | DT_VCENTER);
        }
        button(hdc, s, p, f, st, Act::PairClose, (px(36, s), px(660, s), px(324, s), px(696, s)), tr!("Anuluj", "Cancel"), false);
    }
}

/// Kod QR (qrcodegen, korekcja M) z 2-modułowym marginesem, wpisany w kwadrat `size` (piksele urządzenia).
unsafe fn draw_qr(hdc: HDC, data: &str, x: i32, y: i32, size: i32) {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(qr) = QrCode::encode_text(data, QrCodeEcc::Medium) else { return };
    let n = qr.size();
    let cell = (size / (n + 2)).max(1);
    let off = (size - cell * n) / 2;
    unsafe {
        let black = CreateSolidBrush(rgb(0x000000));
        for r in 0..n {
            for c in 0..n {
                if qr.get_module(c, r) {
                    let rc = RECT { left: x + off + c * cell, top: y + off + r * cell, right: x + off + (c + 1) * cell, bottom: y + off + (r + 1) * cell };
                    FillRect(hdc, &rc, black);
                }
            }
        }
        let _ = DeleteObject(black.into());
    }
}

/// Lewa kolumna bez parowania: przycisk „Dodaj telefon”, stan, przyciski, motyw.
unsafe fn draw_left(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View) {
    unsafe {
        card(hdc, s, p, (20, 68, 340, 170));
        text(hdc, f.small, p.dim, tr!("NOWE URZĄDZENIE", "NEW DEVICE"), (px(38, s), px(80, s), px(320, s), px(98, s)), DT_LEFT | DT_VCENTER);
        button(hdc, s, &p, f, st, Act::PairOpen, (px(36, s), px(106, s), px(324, s), px(154, s)), tr!("Dodaj telefon", "Add phone"), true);

        card(hdc, s, &p, (20, 184, 340, 292));
        let rows: [(String, u32); 4] = [
            (if v.phone { tr!("iPhone: połączony", "Phone: connected").into() } else { tr!("iPhone: brak połączenia", "Phone: not connected").into() }, if v.phone { p.ok } else { p.off }),
            (
                cam_text(v.cam).to_string(),
                match v.cam {
                    CAM_LIVE => p.ok,
                    CAM_CONNECTING => p.warn,
                    _ => p.off,
                },
            ),
            (
                if v.slow.vcam { tr!("Deck Virtual Camera: gotowa", "Deck Virtual Camera: ready").into() } else { tr!("Deck Virtual Camera: brak", "Deck Virtual Camera: not installed").into() },
                if v.slow.vcam { p.ok } else { p.warn },
            ),
            (trf!("Zatwierdzone urządzenia: {}", "Approved devices: {}", v.devices.len()), if v.devices.is_empty() { p.off } else { p.ok }),
        ];
        for (i, (label, col)) in rows.iter().enumerate() {
            let y = 196 + i as i32 * 22;
            dot(hdc, px(40, s), px(y + 11, s), px(6, s), *col, p.line, bw(&p, s).min(px(2, s)));
            text(hdc, f.lab, p.txt, label, (px(56, s), px(y, s), px(330, s), px(y + 22, s)), DT_LEFT | DT_VCENTER);
        }

        button(hdc, s, &p, f, st, Act::Hide, (px(20, s), px(306, s), px(340, s), px(342, s)), tr!("Ukryj do zasobnika", "Hide to tray"), false);
        let mut y = 356;
        if !v.slow.vcam {
            button(hdc, s, &p, f, st, Act::Install, (px(20, s), px(y, s), px(340, s), px(y + 36, s)), tr!("Zainstaluj kamerę wirtualną", "Install virtual camera"), true);
            y += 50;
        }
        card(hdc, s, &p, (20, y, 340, y + 46));
        let auto = st.autostart;
        toggle(hdc, s, &p, f, st, Act::Autostart, 36, y + 8, 288, tr!("Uruchamiaj z Windows", "Start with Windows"), auto, true);

        // motyw (ten sam na telefonie i w oknie): kółko w kolorach motywu, wybrany ma obwódkę
        let ty = y + 60;
        let (cur_base, cur_dark) = crate::status::split_theme(&v.theme);
        let custom_on = cur_base == "wlasny";
        // kółka w rzędach po 5 (8 motywów = 2 rzędy); karta rośnie w dół o dodatkowy rząd
        const PER_ROW: usize = 5;
        const ROW_H: i32 = 50;
        let rows = crate::status::THEMES.len().div_ceil(PER_ROW) as i32;
        let extra = (rows - 1) * ROW_H;
        // pod kółkami (i kolorami motywu Własny) suwak jasności programu
        let by = ty + extra + if custom_on { 144 } else { 94 };
        card(hdc, s, &p, (20, ty, 340, by + 40));
        text(hdc, f.small, p.dim, tr!("MOTYW", "THEME"), (px(38, s), px(ty + 10, s), px(320, s), px(ty + 28, s)), DT_LEFT | DT_VCENTER);
        if crate::status::has_modes(cur_base) {
            // tryb jasny / ciemny: słońce i księżyc w prawym górnym rogu karty (Night i Święta nie mają wariantów)
            for (k, dark) in [false, true].into_iter().enumerate() {
                let a = Act::Mode(dark);
                let (cx, cy) = (px(262 + k as i32 * 40, s), px(ty + 19, s));
                let on = cur_dark == dark;
                let r = px(14, s) + st.ease(format!("{a:?}"), if st.is_hover(a) { 2.0 } else { 0.0 }).round() as i32;
                let fill = if on { p.accent } else { p.card };
                let ink = if on { p.accent_txt } else { p.txt };
                dot(hdc, cx, cy, r, fill, p.line, px(2, s).max(1));
                mode_icon(hdc, cx, cy, r, dark, fill, ink);
                st.hits.push(Hit { r: (cx - px(18, s), cy - px(18, s), cx + px(18, s), cy + px(18, s)), a });
            }
        }
        for (i, t) in crate::status::THEMES.iter().enumerate() {
            let a = Act::Theme(i as u8);
            let tp = palette_raw(&crate::status::join_theme(t, cur_dark));
            let cx = 52 + (i % PER_ROW) as i32 * 64;
            let cy = ty + 58 + (i / PER_ROW) as i32 * ROW_H;
            let grow = st.ease(format!("{a:?}"), if st.is_hover(a) { 3.0 } else { 0.0 });
            let r = 15 + grow.round() as i32;
            if cur_base == *t {
                dot(hdc, px(cx, s), px(cy, s), px(r + 6, s), p.accent, p.line, px(1, s).max(1));
            }
            dot(hdc, px(cx, s), px(cy, s), px(r, s), tp.bg, tp.line, px(2, s));
            dot(hdc, px(cx, s), px(cy, s), px(r / 2, s), tp.accent, tp.line, px(1, s).max(1));
            if *t == "wlasny" {
                // „+”: własny motyw z wybranych kolorów
                text(hdc, f.btn, on_color(tp.accent), "+", (px(cx - 10, s), px(cy - 11, s), px(cx + 10, s), px(cy + 9, s)), DT_CENTER | DT_VCENTER);
            }
            st.hits.push(Hit { r: (px(cx - 24, s), px(cy - 23, s), px(cx + 24, s), px(cy + 23, s)), a });
        }
        if custom_on {
            // kolory wiodące własnego motywu: kliknięcie otwiera wybór koloru Windows
            let cs = settings::get().custom;
            let cols = [(tr!("Tło", "Background"), cs.bg), (tr!("Karty", "Cards"), cs.card), (tr!("Tekst", "Text"), cs.text), (tr!("Akcent", "Accent"), cs.accent), (tr!("Akcent 2", "Accent 2"), cs.accent2)];
            for (i, (name, c)) in cols.iter().enumerate() {
                let x = 36 + i as i32 * 60;
                let a = Act::CustomColor(i as u8);
                let rr = (px(x, s), px(ty + extra + 88, s), px(x + 48, s), px(ty + extra + 112, s));
                rrect(hdc, rr, px(8, s), *c, p.line, if st.is_hover(a) { px(3, s) } else { px(1, s).max(1) });
                text(hdc, f.small, p.dim, name, (px(x - 6, s), px(ty + extra + 114, s), px(x + 54, s), px(ty + extra + 132, s)), DT_CENTER | DT_VCENTER);
                st.hits.push(Hit { r: rr, a });
            }
        }
        let bset = settings::get();
        text(hdc, f.lab, p.txt, tr!("Jasność", "Brightness"), (px(36, s), px(by, s), px(110, s), px(by + 28, s)), DT_LEFT | DT_VCENTER);
        slider(hdc, s, &p, st, Act::Brightness, 112, by, 164, frac_of(&bset, Act::Brightness));
        text(hdc, f.lab, p.dim, &format!("{}%", bset.brightness), (px(280, s), px(by, s), px(324, s), px(by + 28, s)), DT_RIGHT | DT_VCENTER);
    }
}

/// Ikona słońca (kółko z promieniami) albo księżyca (sierp) w okrągłym przycisku; `fill` to kolor tła przycisku (sierp jest wycięty nim).
unsafe fn mode_icon(hdc: HDC, cx: i32, cy: i32, r: i32, dark: bool, fill: u32, ink: u32) {
    unsafe {
        let rf = r as f32;
        if dark {
            dot(hdc, cx, cy, (rf * 0.5).round() as i32, ink, ink, 0);
            dot(hdc, cx + (rf * 0.26).round() as i32, cy - (rf * 0.2).round() as i32, (rf * 0.42).round() as i32, fill, fill, 0);
        } else {
            dot(hdc, cx, cy, (rf * 0.3).round() as i32, ink, ink, 0);
            let (x, y) = (cx as f32, cy as f32);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (c, s) = (a.cos(), a.sin());
                aa_line(hdc, (x + c * rf * 0.5, y + s * rf * 0.5), (x + c * rf * 0.72, y + s * rf * 0.72), ink, (rf * 0.14).max(1.5));
            }
        }
    }
}

/// Prawa karta z zakładkami (i notka na dole lewej kolumny).
unsafe fn draw_tabs(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View, set: &Settings) {
    unsafe {
        let n = note_get();
        if !n.is_empty() {
            text(hdc, f.small, p.dim, &n, (px(24, s), px(CH - 34, s), px(340, s), px(CH - 14, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        }

        card(hdc, s, p, (360, 68, CW - 20, CH - 16));
        for (i, t) in tabs().iter().enumerate() {
            let x = 378 + i as i32 * 128;
            let r = (px(x, s), px(82, s), px(x + 120, s), px(114, s));
            let a = Act::Tab(i as u8);
            let on = st.tab == i as u8;
            let fill = if on { p.accent } else if st.is_hover(a) { mix_rgb(p.bg, 0xffffff, 0.35) } else { p.bg };
            let rr = if st.is_pressed(a) { (r.0 + px(1, s), r.1 + px(2, s), r.2 + px(1, s), r.3 + px(2, s)) } else { r };
            rrect(hdc, rr, px(16, s), fill, p.line, bw(&p, s).min(px(2, s)));
            text(hdc, f.btn, if on { p.accent_txt } else { p.txt }, t, rr, DT_CENTER | DT_VCENTER);
            st.hits.push(Hit { r, a });
        }
        let (x0, x1) = (378, CW - 38);
        match st.tab {
            0 => tab_camera(hdc, s, &p, f, st, v, &set, x0, x1),
            1 => tab_layout(hdc, s, &p, f, st, v, &set, x0, x1),
            2 => tab_widgets(hdc, s, &p, f, st, v, &set, x0, x1),
            _ => tab_devices(hdc, s, &p, f, st, v, x0, x1),
        }
    }
}

unsafe fn tab_camera(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View, set: &Settings, x0: i32, x1: i32) {
    unsafe {
        // podgląd 16:9 na całą szerokość karty
        let pw = x1 - x0;
        let ph = pw * 9 / 16;
        st.pv = (px(x0, s), px(126, s), px(x1, s), px(126 + ph, s));
        draw_preview(hdc, s, f, st, p, v.cam == CAM_LIVE, set, (0, 0));
        let pv = st.pv;
        st.hits.push(Hit { r: pv, a: Act::Preview });
        let ty = 126 + ph + 4;
        text(hdc, f.small, p.dim, tr!("Przeciągnij obraz, żeby przesunąć kadr  ·  kółko myszy: powiększenie  ·  dwuklik: wyśrodkuj", "Drag the image to move the frame  ·  mouse wheel: zoom  ·  double-click: center"),
            (px(x0, s), px(ty, s), px(x1, s), px(ty + 18, s)), DT_LEFT | DT_VCENTER);
        let c = &set.cam;
        let yr = [ty + 26, ty + 60, ty + 94];
        let (lx, cx, cw) = (x0, x0 + 110, 230);
        let (lx2, cx2) = (x0 + 370, x0 + 370 + 110);
        let cw2 = x1 - cx2;
        text(hdc, f.lab, p.txt, tr!("Obrót", "Rotation"), (px(lx, s), px(yr[0], s), px(cx, s), px(yr[0] + 28, s)), DT_LEFT | DT_VCENTER);
        let items: Vec<(&str, bool, Act)> =
            [("0°", 0u16), ("90°", 90), ("180°", 180), ("270°", 270)].iter().map(|(l, r)| (*l, c.rotate == *r, Act::Rot(*r))).collect();
        seg(hdc, s, p, f, st, "rot", cx, yr[0], cw, &items);
        text(hdc, f.lab, p.txt, tr!("Powiększenie", "Zoom"), (px(lx, s), px(yr[1], s), px(cx, s), px(yr[1] + 28, s)), DT_LEFT | DT_VCENTER);
        slider(hdc, s, p, st, Act::Zoom, cx, yr[1], cw - 52, frac_of(set, Act::Zoom));
        text(hdc, f.lab, p.dim, &format!("×{:.2}", c.zoom), (px(cx + cw - 52, s), px(yr[1], s), px(cx + cw, s), px(yr[1] + 28, s)), DT_RIGHT | DT_VCENTER);
        toggle(hdc, s, p, f, st, Act::Mirror, lx, yr[2], 160, tr!("Lustro", "Mirror"), c.mirror, true);
        button(hdc, s, p, f, st, Act::ResetView, (px(cx + 80, s), px(yr[2], s), px(cx + cw, s), px(yr[2] + 30, s)), tr!("Reset kadru", "Reset frame"), false);

        text(hdc, f.lab, p.txt, tr!("Rozdzielczość", "Resolution"), (px(lx2, s), px(yr[0], s), px(cx2, s), px(yr[0] + 28, s)), DT_LEFT | DT_VCENTER);
        let items: Vec<(&str, bool, Act)> =
            [("540p", 540u16), ("720p", 720), ("1080p", 1080)].iter().map(|(l, h)| (*l, c.height == *h, Act::Height(*h))).collect();
        seg(hdc, s, p, f, st, "res", cx2, yr[0], cw2, &items);
        text(hdc, f.lab, p.txt, tr!("Klatki/s", "Frames/s"), (px(lx2, s), px(yr[1], s), px(cx2, s), px(yr[1] + 28, s)), DT_LEFT | DT_VCENTER);
        let items: Vec<(&str, bool, Act)> = [("15", 15u8), ("24", 24), ("30", 30), ("60", 60)].iter().map(|(l, x)| (*l, c.fps == *x, Act::Fps(*x))).collect();
        seg(hdc, s, p, f, st, "fps", cx2, yr[1], cw2, &items);
        // ozdoby kamery tylko w motywie świątecznym
        if crate::status::split_theme(&v.theme).0 == "swieta" {
            text(hdc, f.lab, p.txt, tr!("Ozdoby", "Decorations"), (px(lx, s), px(yr[2] + 34, s), px(cx, s), px(yr[2] + 62, s)), DT_LEFT | DT_VCENTER);
            let dm = c.deco.as_str();
            let items = [(tr!("Brak", "None"), dm == "none", Act::Deco(0)), (tr!("Lampki", "Lights"), dm == "lights", Act::Deco(1)), (tr!("Lampki + śnieg", "Lights + snow"), dm == "snow", Act::Deco(2))];
            seg(hdc, s, p, f, st, "deco", cx, yr[2] + 34, x1 - cx, &items);
            text(hdc, f.lab, p.txt, tr!("Lampki", "Lights"), (px(lx, s), px(yr[2] + 68, s), px(cx, s), px(yr[2] + 96, s)), DT_LEFT | DT_VCENTER);
            let fx: Vec<(&str, bool, Act)> =
                settings::LIGHT_FX.iter().enumerate().map(|(i, (k, n))| (crate::i18n::name(n), c.lights == *k, Act::LightFx(i as u8))).collect();
            seg(hdc, s, p, f, st, "fx", cx, yr[2] + 68, x1 - cx, &fx);
            if c.deco == "snow" {
                text(hdc, f.lab, p.txt, tr!("Śnieg", "Snow"), (px(lx, s), px(yr[2] + 102, s), px(cx, s), px(yr[2] + 130, s)), DT_LEFT | DT_VCENTER);
                slider(hdc, s, p, st, Act::Snow, cx, yr[2] + 102, x1 - cx - 60, frac_of(set, Act::Snow));
                text(hdc, f.lab, p.dim, &format!("{}%", c.snow), (px(x1 - 60, s), px(yr[2] + 102, s), px(x1, s), px(yr[2] + 130, s)), DT_RIGHT | DT_VCENTER);
            }
        }
        text(hdc, f.lab, p.txt, tr!("Jakość", "Quality"), (px(lx2, s), px(yr[2], s), px(cx2, s), px(yr[2] + 28, s)), DT_LEFT | DT_VCENTER);
        slider(hdc, s, p, st, Act::Quality, cx2, yr[2], cw2 - 48, frac_of(set, Act::Quality));
        text(hdc, f.lab, p.dim, &format!("{}%", c.quality), (px(cx2 + cw2 - 48, s), px(yr[2], s), px(cx2 + cw2, s), px(yr[2] + 28, s)), DT_RIGHT | DT_VCENTER);
    }
}

/// Obrys pola, na które wskoczy przeciągany blok (zielony = wolne, czerwony = zajęte).
unsafe fn draw_ghost(hdc: HDC, s: f32, p: &Pal, f: &Fonts, set: &Settings, cell_rect: &dyn Fn(u8, u8, u8, u8) -> [f32; 4], drag: Option<(usize, bool, i32, i32, Cell)>) {
    unsafe {
        let Some((di, resize, _, _, cur)) = drag else { return };
        let ri = |b: &Block| {
            let r = cell_rect(b.c, b.r, b.w, b.h);
            (r[0] as i32, r[1] as i32, r[2] as i32, r[3] as i32)
        };
        match plan_drop(set, di, cur, resize) {
            // zielone: gdzie wyląduje przeciągany blok i (przy zamianie) gdzie przejdzie ten drugi
            Some(plan) => {
                for (k, b) in &plan {
                    let col = if *k == di { p.ok } else { mix_rgb(p.ok, p.bg, 0.35) };
                    rrect(hdc, ri(b), px(12, s), mix_rgb(p.bg, col, 0.25), col, px(3, s));
                    if *k != di {
                        text(hdc, f.small, p.ok, tr!("⇄ zamiana", "⇄ swap"), ri(b), DT_CENTER | DT_VCENTER);
                    }
                }
            }
            None => {
                let Some(a) = set.layout.get(di) else { return };
                let nb = Block::new(&a.id, cur.0, cur.1, cur.2, cur.3);
                rrect(hdc, ri(&nb), px(12, s), mix_rgb(p.bg, 0xe04848, 0.25), 0xe04848, px(3, s));
            }
        }
    }
}

/// Plan upuszczenia bloku `i` na pole `cur`: nowe położenia (przeciągany + ewentualnie zamieniony miejscami) albo None.
/// Zamiana: gdy blok nachodzi na dokładnie jeden inny, tamten przechodzi na zwolnione miejsce. Przy różnych rozmiarach
/// próbujemy dwóch wariantów: przeciągany tam, gdzie upuszczony, albo dokładnie na miejscu tamtego.
fn plan_drop(set: &Settings, i: usize, cur: Cell, resize: bool) -> Option<Vec<(usize, Block)>> {
    let a = set.layout.get(i)?;
    let na = Block::new(&a.id, cur.0, cur.1, cur.2, cur.3);
    if !na.fits() {
        return None;
    }
    let hits: Vec<usize> = set.layout.iter().enumerate().filter(|(j, o)| *j != i && o.overlaps(&na)).map(|(j, _)| j).collect();
    if hits.is_empty() {
        return Some(vec![(i, na)]);
    }
    if resize || hits.len() != 1 {
        return None;
    }
    let j = hits[0];
    let b = &set.layout[j];
    let b_to_a = Block::new(&b.id, a.c, a.r, b.w, b.h);
    for (pa, pb) in [(na.clone(), b_to_a.clone()), (Block::new(&a.id, b.c, b.r, a.w, a.h), b_to_a.clone())] {
        if !pa.fits() || !pb.fits() || pa.overlaps(&pb) {
            continue;
        }
        if set.layout.iter().enumerate().all(|(k, o)| k == i || k == j || (!o.overlaps(&pa) && !o.overlaps(&pb))) {
            return Some(vec![(i, pa), (j, pb)]);
        }
    }
    None
}

/// Edytor układu ekranu telefonu: siatka GRID_C × GRID_R, bloki do przeciągania i rozciągania.
unsafe fn tab_layout(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View, set: &Settings, x0: i32, x1: i32) {
    unsafe {
        let names = [tr!("Domyślny", "Default"), "GIF", tr!("Minimalny", "Minimal"), tr!("Tylko klawisze", "Keys only")];
        let bwid = (x1 - x0 - 3 * 8) / 4;
        for (i, nm) in names.iter().enumerate() {
            let bx = x0 + i as i32 * (bwid + 8);
            button(hdc, s, p, f, st, Act::Preset(i as u8), (px(bx, s), px(126, s), px(bx + bwid, s), px(158, s)), nm, false);
        }
        // "telefon": proporcje i marginesy (notch, pasek) takie, jakie zgłosił telefon; bez danych typowy iPhone w poziomie
        let scr = ST.screen.lock().unwrap().unwrap_or(DEFAULT_SCREEN);
        // stała maksymalna wysokość: wyższy ekran (np. tablet) rysujemy węższy i wyśrodkowany,
        // żeby nie spychał marginesów i galerii poza dół okna
        const MAX_GH: i32 = 300;
        let mut gw = x1 - x0;
        let mut gh = ((gw as f32) * scr[1] / scr[0]).round() as i32;
        if gh > MAX_GH {
            gh = MAX_GH;
            gw = ((gh as f32) * scr[0] / scr[1]).round() as i32;
        }
        let (gx0, gy0) = (x0 + (x1 - x0 - gw) / 2, 172);
        rrect(hdc, (px(gx0, s), px(gy0, s), px(gx0 + gw, s), px(gy0 + gh, s)), px(22, s), p.bg, p.line, bw(p, s));
        let k = gw as f32 * s / scr[0]; // piksele okna na piksel CSS telefonu
        // te same wzory co #app w ui.html: --ph / --pv + przesunięcie cienia z prawej i z dołu
        let [ml, mr, mt, mb] = if set.margin_auto { auto_margins() } else { set.margins.map(|m| m as f32) };
        let (shx, shy) = (p.shadow.0.max(0) as f32, p.shadow.1.max(0) as f32);
        let (fx0, fy0) = (gx0 as f32 * s, gy0 as f32 * s);
        let (ix0, iy0) = (fx0 + ml * k, fy0 + mt * k);
        let cw = (gw as f32 * s - (ml + mr + shx) * k) / GRID_C as f32;
        let ch = (gh as f32 * s - (mt + mb + shy) * k) / GRID_R as f32;
        st.grid = (ix0, iy0, cw, ch);
        let gap = 10.0 * k;
        let cell_rect = |c: u8, r: u8, w: u8, h: u8| -> [f32; 4] {
            [
                ix0 + c as f32 * cw + gap / 2.0,
                iy0 + r as f32 * ch + gap / 2.0,
                ix0 + (c + w) as f32 * cw - gap / 2.0,
                iy0 + (r + h) as f32 * ch - gap / 2.0,
            ]
        };
        let ri = |r: [f32; 4]| (r[0] as i32, r[1] as i32, r[2] as i32, r[3] as i32);
        // puste pola (predefiniowane miejsca)
        for r in 0..GRID_R {
            for c in 0..GRID_C {
                rrect(hdc, ri(cell_rect(c, r, 1, 1)), px(10, s), p.bg, mix_rgb(p.bg, p.line, 0.25), px(1, s).max(1));
            }
        }
        let drag = match st.drag {
            Some(Drag::Block { i, resize, x, y, mx, my, cur, .. }) => Some((i as usize, resize, mx - x, my - y, cur)),
            _ => None,
        };
        st.anim.retain(|k, _| set.layout.iter().any(|b| b.id == *k));
        // bloki: przeciągany rysowany na końcu (na wierzchu)
        let mut order: Vec<usize> = (0..set.layout.len()).collect();
        if let Some((di, ..)) = drag {
            order.retain(|i| *i != di);
            order.push(di);
        }
        for i in order {
            let b = &set.layout[i];
            let home = cell_rect(b.c, b.r, b.w, b.h);
            let dragging = drag.filter(|d| d.0 == i);
            if dragging.is_some() {
                draw_ghost(hdc, s, p, f, set, &cell_rect, drag);
            }
            let target = match dragging {
                Some((_, false, dx, dy, _)) => [home[0] + dx as f32, home[1] + dy as f32, home[2] + dx as f32, home[3] + dy as f32],
                Some((_, true, dx, dy, _)) => [home[0], home[1], (home[2] + dx as f32).max(home[0] + cw * 0.6), (home[3] + dy as f32).max(home[1] + ch * 0.6)],
                None => home,
            };
            // nowy blok "wyrasta" ze środka swojego miejsca
            let mid = [(home[0] + home[2]) / 2.0, (home[1] + home[3]) / 2.0];
            let cur = st.anim.entry(b.id.clone()).or_insert([mid[0], mid[1], mid[0], mid[1]]);
            let k = if dragging.is_some() { 1.0 } else { 0.28 };
            let mut moving = false;
            for j in 0..4 {
                let d = target[j] - cur[j];
                if d.abs() > 0.5 {
                    cur[j] += d * k;
                    moving = true;
                } else {
                    cur[j] = target[j];
                }
            }
            let rr = ri(*cur);
            if moving && dragging.is_none() {
                st.animating = true;
            }
            let gif = b.id == "gif";
            let hov = st.is_hover(Act::BlockMove(i as u8)) || st.is_hover(Act::BlockSize(i as u8)) || st.is_hover(Act::BlockHide(i as u8));
            // cień: większy, gdy blok jest podniesiony (przeciągany)
            let lift = if dragging.is_some() { 3 } else if hov { 1 } else { 0 };
            if p.shadow != (0, 0) || lift > 0 {
                let (dx, dy) = (px(p.shadow.0 / 2 + 1 + lift * 2, s), px(p.shadow.1 / 2 + 1 + lift * 2, s));
                rrect(hdc, (rr.0 + dx, rr.1 + dy, rr.2 + dx, rr.3 + dy), px(12, s), p.shadow_col, p.shadow_col, 0);
            }
            let base = if gif { p.accent } else { p.card };
            let fill = if hov || dragging.is_some() { mix_rgb(base, 0xffffff, 0.25) } else { base };
            rrect(hdc, rr, px(12, s), fill, p.line, bw(p, s));
            let narrow = (rr.2 - rr.0) < px(130, s);
            let wrap = gif && set.widgets.notif_wrap != "off";
            let lab = if wrap { if narrow { tr!("GIF+P.", "GIF+N.") } else { tr!("GIF + powiadomienia", "GIF + notifications") } } else if narrow { block_short(&b.id) } else { block_label(&b.id) };
            text(hdc, f.btn, if gif { p.accent_txt } else { p.txt }, lab, rr, DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS);
            if gif && set.image_ver == 0 {
                text(hdc, f.small, p.accent_txt, tr!("brak obrazu", "no image"), (rr.0, rr.1 + (rr.3 - rr.1) / 2 + px(10, s), rr.2, rr.3), DT_CENTER | DT_VCENTER);
            }
            if dragging.is_none() {
                // uchwyty: × (ukryj) tylko pod kursorem, w równej odległości od góry i od prawej; róg (rozmiar)
                let xa = Act::BlockHide(i as u8);
                if hov {
                    let (m, r) = (px(14, s), px(10, s));
                    let red = st.is_hover(xa);
                    close_btn(hdc, rr.2 - m, rr.1 + m, r, if red { 0xe04848 } else { p.bg }, p.line, if red { 0xffffff } else { p.txt }, px(1, s).max(1));
                }
                let sa = Act::BlockSize(i as u8);
                let hs = if st.is_hover(sa) { 20 } else { 15 };
                let hr = (rr.2 - px(hs + 4, s), rr.3 - px(hs + 4, s), rr.2 - px(5, s), rr.3 - px(5, s));
                rrect(hdc, hr, px(5, s), p.line, p.line, 0);
                let hb = ri(home);
                st.hits.push(Hit { r: hb, a: Act::BlockMove(i as u8) });
                st.hits.push(Hit { r: (hb.2 - px(30, s), hb.3 - px(30, s), hb.2, hb.3), a: sa });
                st.hits.push(Hit { r: (hb.2 - px(30, s), hb.1, hb.2, hb.1 + px(30, s)), a: xa });
            }
        }
        // ukryte bloki
        let cy = gy0 + gh + 12;
        let hidden: Vec<(usize, &str)> =
            BLOCKS.iter().enumerate().filter(|(_, (k, _))| !set.layout.iter().any(|b| b.id == *k)).map(|(i, (_, n))| (i, crate::i18n::name(n))).collect();
        let lead = if hidden.is_empty() { tr!("Wszystkie bloki są na ekranie.", "All blocks are on screen.") } else { tr!("Ukryte — kliknij, żeby dodać:", "Hidden — click to add:") };
        text(hdc, f.lab, p.dim, lead, (px(x0, s), px(cy, s), px(x0 + 220, s), px(cy + 30, s)), DT_LEFT | DT_VCENTER);
        let mut cx = x0 + 220;
        for (i, name) in hidden {
            let w = 30 + name.chars().count() as i32 * 8;
            button(hdc, s, p, f, st, Act::BlockAdd(i as u8), (px(cx, s), px(cy, s), px(cx + w, s), px(cy + 30, s)), &format!("+ {name}"), true);
            cx += w + 10;
        }
        let known = ST.screen.lock().unwrap().is_some();
        let info = if known { trf!("telefon: {}×{}", "phone: {}×{}", scr[0] as i32, scr[1] as i32) } else { tr!("telefon: brak danych (otwórz Deck na telefonie)", "phone: no data (open Deck on your phone)").into() };
        text(hdc, f.small, p.dim, &trf!("Przeciągnij blok, żeby go przenieść  ·  ciemny róg: rozmiar  ·  ×: ukryj  ·  {info}", "Drag a block to move it  ·  dark corner: size  ·  ×: hide  ·  {info}"),
            (px(x0, s), px(cy + 36, s), px(x1, s), px(cy + 54, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        gallery(hdc, s, p, f, st, &v.slow.gifs, x0, x1, cy + 60, set);
        // marginesy ekranu: automatycznie (pod notch) albo osobno lewy / prawy / górny / dolny, żeby dopasować do każdego telefonu
        let my = cy + 146;
        toggle(hdc, s, p, f, st, Act::MarginAuto, x0, my, 330, tr!("Automatyczne marginesy ekranu", "Automatic screen margins"), set.margin_auto, true);
        if set.margin_auto {
            text(hdc, f.small, p.dim, &trf!("teraz: lewy {} · prawy {} · górny {} · dolny {} px", "now: left {} · right {} · top {} · bottom {} px", ml as i32, mr as i32, mt as i32, mb as i32),
                (px(x0 + 350, s), px(my, s), px(x1, s), px(my + 28, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        } else {
            let names = [tr!("Lewy", "Left"), tr!("Prawy", "Right"), tr!("Górny", "Top"), tr!("Dolny", "Bottom")];
            let half = (x1 - x0 - 20) / 2;
            for i in 0..4u8 {
                let (cx, ry) = (x0 + (i as i32 % 2) * (half + 20), my + 34 + (i as i32 / 2) * 32);
                text(hdc, f.lab, p.txt, names[i as usize], (px(cx, s), px(ry, s), px(cx + 60, s), px(ry + 28, s)), DT_LEFT | DT_VCENTER);
                slider(hdc, s, p, st, Act::Margin(i), cx + 60, ry, half - 60 - 56, frac_of(set, Act::Margin(i)));
                text(hdc, f.lab, p.dim, &format!("{} px", set.margins[i as usize]), (px(cx + half - 56, s), px(ry, s), px(cx + half, s), px(ry + 28, s)), DT_RIGHT | DT_VCENTER);
            }
        }
    }
}

unsafe fn tab_widgets(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View, set: &Settings, x0: i32, x1: i32) {
    unsafe {
        let w = &set.widgets;
        let has_img = set.image_ver > 0;
        let is_gif = v.slow.is_gif;
        let (ca, cb) = (x0, x0 + 344);
        let cwid = 310;
        text(hdc, f.small, p.dim, tr!("BLOK POWIADOMIEŃ", "NOTIFICATION BLOCK"), (px(ca, s), px(128, s), px(ca + cwid, s), px(146, s)), DT_LEFT | DT_VCENTER);
        let wl: [(&str, bool); 3] = [(tr!("Mikrofon", "Microphone"), w.mic), ("Discord", w.discord), ("Claude", w.claude)];
        let mut y = 150;
        for (i, (l, on)) in wl.iter().enumerate() {
            toggle(hdc, s, p, f, st, Act::Widget(i as u8), ca, y, cwid, l, *on, true);
            y += 30;
        }
        for (i, (k, name)) in NOTIF_APPS.iter().enumerate() {
            let on = w.apps.iter().any(|a| a == k);
            toggle(hdc, s, p, f, st, Act::App(i as u8), ca, y, cwid, name, on, true);
            y += 30;
        }
        text(hdc, f.lab, p.txt, tr!("Przy GIF-ie", "Around the GIF"), (px(ca, s), px(y, s), px(ca + 100, s), px(y + 28, s)), DT_LEFT | DT_VCENTER);
        let wr = w.notif_wrap.as_str();
        let items = [(tr!("Osobno", "Separate"), wr == "off", Act::Wrap(0)), ("L", wr == "L", Act::Wrap(1)), (tr!("Odwr. L", "Mirrored L"), wr == "J", Act::Wrap(2))];
        seg(hdc, s, p, f, st, "wrap", ca + 100, y, cwid - 100, &items);
        y += 36;
        y += 4;
        if ST.toasts_off.load(Ordering::Relaxed) {
            // bez powiadomień Windows Discord/Messenger nic nie zapisują, więc Deck nie ma czego pokazać
            text(hdc, f.btn, 0xd7263d, tr!("Powiadomienia Windows są wyłączone!", "Windows notifications are turned off!"), (px(ca, s), px(y, s), px(ca + cwid, s), px(y + 20, s)), DT_LEFT | DT_VCENTER);
            button(hdc, s, p, f, st, Act::OpenNotifSettings, (px(ca, s), px(y + 24, s), px(ca + cwid, s), px(y + 54, s)), tr!("Włącz w ustawieniach Windows", "Turn on in Windows settings"), true);
            y += 62;
        }
        y += 8;
        text(hdc, f.small, p.dim, tr!("BLOK STATYSTYK", "STATS BLOCK"), (px(ca, s), px(y, s), px(ca + cwid, s), px(y + 18, s)), DT_LEFT | DT_VCENTER);
        y += 22;
        let sl = [tr!("CPU (użycie)", "CPU (usage)"), tr!("CPU (temperatura)", "CPU (temperature)"), tr!("GPU (użycie)", "GPU (usage)"), tr!("GPU (temperatura)", "GPU (temperature)"), "RAM"];
        for (i, l) in sl.iter().enumerate() {
            let on = w.stats.iter().any(|k| k == STAT_KEYS[i]);
            toggle(hdc, s, p, f, st, Act::Stat(i as u8), ca, y, cwid, l, on, true);
            y += 30;
        }
        // temperatura CPU: własny czujnik (PawnIO) zamiast LibreHardwareMonitor
        let ty = y + 28;
        if v.slow.cpu_t.is_none() {
            // czujnik nie działa: przyczyna + przycisk (bez PawnIO najpierw strona sterownika)
            let why = if !v.slow.pawnio {
                tr!("brak sterownika PawnIO", "PawnIO driver missing").to_string()
            } else {
                v.slow.sensor_err.clone().unwrap_or_else(|| tr!("nie skonfigurowana", "not configured").into())
            };
            text(hdc, f.small, p.dim, &trf!("Temperatura CPU: {why}", "CPU temperature: {why}"), (px(ca, s), px(ty, s), px(ca + cwid + 20, s), px(ty + 18, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            if v.slow.pawnio {
                button(hdc, s, p, f, st, Act::SetupSensor, (px(ca, s), px(ty + 22, s), px(ca + cwid, s), px(ty + 54, s)), tr!("Włącz temperaturę CPU", "Enable CPU temperature"), true);
            } else {
                let half = (cwid - 10) / 2;
                button(hdc, s, p, f, st, Act::OpenPawnio, (px(ca, s), px(ty + 22, s), px(ca + half, s), px(ty + 54, s)), tr!("Pobierz PawnIO", "Download PawnIO"), true);
                button(hdc, s, p, f, st, Act::SetupSensor, (px(ca + half + 10, s), px(ty + 22, s), px(ca + cwid, s), px(ty + 54, s)), tr!("Włącz temperaturę", "Enable temperature"), false);
            }
        }

        text(hdc, f.small, p.dim, tr!("BLOK GIF / OBRAZ", "GIF / IMAGE BLOCK"), (px(cb, s), px(128, s), px(x1, s), px(146, s)), DT_LEFT | DT_VCENTER);
        button(hdc, s, p, f, st, Act::PickImage, (px(cb, s), px(150, s), px(cb + 160, s), px(182, s)), tr!("Wybierz plik…", "Choose file…"), true);
        if has_img {
            button(hdc, s, p, f, st, Act::ClearImage, (px(cb + 170, s), px(150, s), px(x1, s), px(182, s)), tr!("Usuń obraz", "Remove image"), false);
        }
        let info = match &v.slow.img {
            Some((ext, kb)) => trf!("{ext}, {kb} KB  ·  plik możesz też przeciągnąć na okno", "{ext}, {kb} KB  ·  you can also drag a file onto the window"),
            None => tr!("brak obrazu  ·  plik możesz też przeciągnąć na okno", "no image  ·  you can also drag a file onto the window").into(),
        };
        text(hdc, f.small, p.dim, &info, (px(cb, s), px(190, s), px(x1, s), px(208, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        let bw2 = x1 - cb;
        toggle(hdc, s, p, f, st, Act::ImgFrame, cb, 214, bw2, tr!("Zaokrąglona karta z cieniem", "Rounded card with shadow"), w.image_frame, has_img);
        toggle(hdc, s, p, f, st, Act::ImgCut, cb, 244, bw2, tr!("Usuń tło (GIF)", "Remove background (GIF)"), w.image_cut && is_gif, is_gif);
        let mut y = 278;
        if w.image_cut && is_gif {
            text(hdc, f.lab, p.txt, tr!("Tolerancja", "Tolerance"), (px(cb, s), px(y, s), px(cb + 100, s), px(y + 28, s)), DT_LEFT | DT_VCENTER);
            slider(hdc, s, p, st, Act::Tol, cb + 100, y, bw2 - 100 - 40, frac_of(set, Act::Tol));
            text(hdc, f.lab, p.dim, &w.image_tol.to_string(), (px(x1 - 40, s), px(y, s), px(x1, s), px(y + 28, s)), DT_RIGHT | DT_VCENTER);
            y += 34;
        }
        text(hdc, f.lab, p.txt, tr!("Dopasowanie", "Fitting"), (px(cb, s), px(y, s), px(cb + 100, s), px(y + 28, s)), DT_LEFT | DT_VCENTER);
        let items = [(tr!("Cały", "Whole"), w.image_fit == "contain", Act::Fit(false)), (tr!("Wypełnij", "Fill"), w.image_fit == "cover", Act::Fit(true))];
        seg(hdc, s, p, f, st, "fit", cb + 100, y, bw2 - 100, &items);
        text(hdc, f.small, p.dim, tr!("Gotowe GIF-y są w zakładce „Układ”.", "Ready-made GIFs are in the “Layout” tab."), (px(cb, s), px(y + 40, s), px(x1, s), px(y + 58, s)), DT_LEFT | DT_VCENTER);
    }
}

unsafe fn tab_devices(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, v: &View, x0: i32, x1: i32) {
    unsafe {
        text(hdc, f.lab, p.dim, tr!("Telefony i tablety, które mogą sterować tym komputerem:", "Phones and tablets that can control this computer:"), (px(x0, s), px(126, s), px(x1, s), px(150, s)), DT_LEFT | DT_VCENTER);
        if v.devices.is_empty() {
            text(hdc, f.lab, p.txt, tr!("Brak. Otwórz adres z lewej na telefonie i wpisz kod parowania.", "None yet. Open the address on the left on your phone and enter the pairing code."), (px(x0, s), px(162, s), px(x1, s), px(190, s)), DT_LEFT | DT_VCENTER);
        }
        for (i, ip) in v.devices.iter().enumerate().take(10) {
            let y = 160 + i as i32 * 44;
            rrect(hdc, (px(x0, s), px(y, s), px(x1, s), px(y + 38, s)), px(12, s), p.bg, p.line, bw(p, s).min(px(2, s)));
            text(hdc, f.btn, p.txt, ip, (px(x0 + 14, s), px(y, s), px(x1 - 120, s), px(y + 38, s)), DT_LEFT | DT_VCENTER);
            button(hdc, s, p, f, st, Act::DelDevice(i as u16), (px(x1 - 104, s), px(y + 5, s), px(x1 - 8, s), px(y + 33, s)), tr!("Usuń", "Remove"), false);
        }
        text(hdc, f.small, p.dim, tr!("Nowe urządzenie: wpisz na nim kod — tutaj pojawi się pytanie „Czy to Twój telefon?”", "New device: enter the code on it — the question “Is this your phone?” will appear here"),
            (px(x0, s), px(CH - 56, s), px(x1, s), px(CH - 36, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }
}

/// Podgląd kamery z zaokrąglonymi rogami. Wołany też samodzielnie (odświeżanie samego podglądu, bez reszty okna).
/// `org` = lewy górny róg bufora w pikselach okna (rysowanie do osobnego bufora samego podglądu), albo (0, 0).
pub unsafe fn draw_preview(hdc: HDC, s: f32, f: &Fonts, st: &mut St, p: &Pal, live: bool, set: &Settings, org: (i32, i32)) {
    unsafe {
        let pv = (st.pv.0 - org.0, st.pv.1 - org.1, st.pv.2 - org.0, st.pv.3 - org.1);
        let rad = px(p.rad.min(18).max(10), s);
        let clip = CreateRoundRectRgn(pv.0, pv.1, pv.2 + 1, pv.3 + 1, rad * 2, rad * 2);
        SelectClipRgn(hdc, Some(clip));
        let frame = if live { crate::vcam::LAST.lock().unwrap().clone() } else { None };
        st.seq = crate::vcam::SEQ.load(Ordering::Relaxed);
        if let Some(fr) = frame {
            let t0 = std::time::Instant::now();
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: fr.w as i32,
                    biHeight: -(fr.h as i32), // ujemna wysokość = wiersze od góry
                    biPlanes: 1,
                    biBitCount: 24,
                    biCompression: 0, // BI_RGB
                    ..Default::default()
                },
                ..Default::default()
            };
            SetStretchBltMode(hdc, HALFTONE);
            let _ = SetBrushOrgEx(hdc, 0, 0, None);
            StretchDIBits(hdc, pv.0, pv.1, pv.2 - pv.0, pv.3 - pv.1, 0, 0, fr.w as i32, fr.h as i32,
                Some(fr.bgr.as_ptr() as *const _), &bi, DIB_RGB_COLORS, SRCCOPY);
            // czas rysowania (do diagnozy płynności): średnia w deck.log co ~600 klatek
            let ms = t0.elapsed().as_secs_f32() * 1000.0;
            st.ema_ms = if st.frames == 0 { ms } else { st.ema_ms * 0.95 + ms * 0.05 };
            st.frames += 1;
            if st.frames % 600 == 0 {
                crate::status::say(&format!("preview: frame draw {}x{} avg {:.1} ms", fr.w, fr.h, st.ema_ms));
            }
            if set.cam.zoom > 1.001 || set.cam.pan_x != 0.0 || set.cam.pan_y != 0.0 {
                let lab = format!("×{:.2}", set.cam.zoom);
                let r = (pv.2 - px(78, s), pv.3 - px(34, s), pv.2 - px(10, s), pv.3 - px(10, s));
                rrect(hdc, r, px(10, s), 0x111111, 0x111111, 0);
                text(hdc, f.btn, 0xffffff, &lab, r, DT_CENTER | DT_VCENTER);
            }
        } else {
            let ph = CreateSolidBrush(rgb(0x111111));
            FillRect(hdc, &RECT { left: pv.0, top: pv.1, right: pv.2, bottom: pv.3 }, ph);
            let _ = DeleteObject(ph.into());
            text(hdc, f.normal, 0xdddddd, tr!("brak obrazu — włącz kamerę na telefonie", "no image — turn on the camera on your phone"), pv, DT_CENTER | DT_VCENTER);
        }
        SelectClipRgn(hdc, None);
        let _ = DeleteObject(clip.into());
        rframe(hdc, pv, rad, p.line, px(p.bw.max(2), s));
    }
}

/// Rysuje obraz RGBA (przezroczystość nałożona na kolor `bg`) dopasowany do prostokąta, bez wygładzania (pixel-art zostaje ostry).
unsafe fn draw_rgba(hdc: HDC, dst: (i32, i32, i32, i32), w: usize, h: usize, rgba: &[u8], bg: u32) {
    unsafe {
        let mut bgra = vec![0u8; w * h * 4];
        let bgc = [(bg & 0xff) as u32, ((bg >> 8) & 0xff) as u32, ((bg >> 16) & 0xff) as u32]; // B, G, R
        for i in 0..w * h {
            let a = rgba[i * 4 + 3] as u32;
            for (k, src) in [rgba[i * 4 + 2], rgba[i * 4 + 1], rgba[i * 4]].iter().enumerate() {
                bgra[i * 4 + k] = ((*src as u32 * a + bgc[k] * (255 - a)) / 255) as u8;
            }
        }
        let (dw, dh) = (dst.2 - dst.0, dst.3 - dst.1);
        let sc = (dw as f32 / w as f32).min(dh as f32 / h as f32);
        let (tw, th) = ((w as f32 * sc) as i32, (h as f32 * sc) as i32);
        let (tx, ty) = (dst.0 + (dw - tw) / 2, dst.1 + (dh - th) / 2);
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        SetStretchBltMode(hdc, COLORONCOLOR);
        StretchDIBits(hdc, tx, ty, tw, th, 0, 0, w as i32, h as i32, Some(bgra.as_ptr() as *const _), &bi, DIB_RGB_COLORS, SRCCOPY);
    }
}

/// Galeria gotowych GIF-ów: wbudowane scenki + pliki z folderu `gifs` (w folderze danych) + kafelek otwierający ten folder.
/// Lista plików przychodzi z odświeżania co 1 s (bez czytania folderu przy każdym rysowaniu).
unsafe fn gallery(hdc: HDC, s: f32, p: &Pal, f: &Fonts, st: &mut St, gifs: &[super::UserGif], x0: i32, x1: i32, y: i32, set: &Settings) {
    unsafe {
        let (tile, gap) = (56, 10);
        let max = ((x1 - x0 + gap) / (tile + gap)) as usize;
        let user: Vec<std::path::PathBuf> = gifs.iter().map(|g| g.path.clone()).collect();
        // miniatury usuniętych plików nie zostają w pamięci
        st.thumbs_user.retain(|p, _| user.contains(p));
        st.user_gifs = user.clone();
        // kafelki: wbudowane scenki, własne GIF-y z folderu, „+” (otwórz folder); przy nadmiarze strony ‹ ›
        enum It {
            B(usize),
            U(usize),
            Add,
        }
        let items: Vec<It> = (0..crate::sprites::NAMES.len()).map(It::B).chain((0..user.len()).map(It::U)).chain([It::Add]).collect();
        let paged = items.len() > max;
        let per = if paged { max.saturating_sub(2).max(1) } else { max };
        let pages = items.len().div_ceil(per);
        st.gal_page = st.gal_page.min(pages.saturating_sub(1));
        let head = if paged {
            trf!("GOTOWE GIF-Y  ·  kliknij, żeby ustawić  ·  × usuwa własny GIF  ·  strona {}/{}", "READY-MADE GIFS  ·  click to set  ·  × removes your own GIF  ·  page {}/{}", st.gal_page + 1, pages)
        } else {
            tr!("GOTOWE GIF-Y  ·  kliknij, żeby ustawić w bloku GIF  ·  × usuwa własny GIF", "READY-MADE GIFS  ·  click to set in the GIF block  ·  × removes your own GIF").to_string()
        };
        text(hdc, f.small, p.dim, &head, (px(x0, s), px(y, s), px(x1, s), px(y + 18, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        let ty = y + 22;
        let mut x = x0;
        let put = |st: &mut St, x: i32, sel: bool, a: Act, img: Option<&Thumb>, label: &str, dim: bool| {
            let r0 = (px(x, s), px(ty, s), px(x + tile, s), px(ty + tile, s));
            // pod kursorem kafelek lekko się unosi, wciśnięty opada
            let lift = st.ease(format!("{a:?}"), if dim { 0.0 } else if st.is_pressed(a) { -2.0 } else if st.is_hover(a) { 3.0 } else { 0.0 });
            let dy = px(lift.round() as i32, s);
            let r = (r0.0, r0.1 - dy, r0.2, r0.3 - dy);
            if p.shadow != (0, 0) && !dim {
                let sh = px(2, s) + dy.max(0);
                rrect(hdc, (r.0 + sh, r.1 + sh, r.2 + sh, r.3 + sh), px(12, s), p.shadow_col, p.shadow_col, 0);
            }
            rrect(hdc, r, px(12, s), p.bg, if sel { p.accent } else if dim { p.off } else { p.line }, if sel { px(4, s) } else { bw(p, s).min(px(2, s)) });
            let inner = (r.0 + px(5, s), r.1 + px(5, s), r.2 - px(5, s), r.3 - px(5, s));
            match img {
                Some(t) => draw_rgba(hdc, inner, t.0, t.1, &t.2, p.bg),
                None => text(hdc, f.title, if dim { p.off } else { p.txt }, label, r, DT_CENTER | DT_VCENTER),
            }
            if !dim {
                st.hits.push(Hit { r: r0, a });
            }
        };
        if paged {
            put(st, x, false, Act::GalPrev, None, "‹", st.gal_page == 0);
            x += tile + gap;
        }
        let start = st.gal_page * per;
        for it in items.iter().skip(start).take(per) {
            match it {
                It::B(i) => {
                    let k = crate::sprites::NAMES[*i].0;
                    let t = st.thumbs_builtin[*i].clone();
                    put(st, x, set.image_name == format!("builtin:{k}"), Act::Builtin(*i as u8), Some(&t), "", false);
                }
                It::U(i) => {
                    let (path, mt) = (&gifs[*i].path, gifs[*i].mtime);
                    if !st.thumbs_user.get(path).is_some_and(|(m, _)| *m == mt) {
                        // plik czytany tylko raz po zmianie i tylko, gdy nie jest za duży
                        let th = if gifs[*i].len <= settings::MAX_IMAGE {
                            std::fs::read(path).ok().and_then(|b| crate::sprites::first_frame(&b)).map(|t| std::rc::Rc::new(shrink(t, THUMB_MAX)))
                        } else {
                            None
                        };
                        st.thumbs_user.insert(path.clone(), (mt, th));
                    }
                    let th = st.thumbs_user.get(path).and_then(|(_, t)| t.clone());
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let (a, del) = (Act::UserGif(*i as u16), Act::UserGifDel(*i as u16));
                    put(st, x, set.image_name == format!("gifs:{name}"), a, th.as_ref(), "GIF", false);
                    // × do usunięcia: widoczny, gdy kursor jest nad kafelkiem
                    if st.is_hover(a) || st.is_hover(del) {
                        let xr = (px(x + tile - 20, s), px(ty - 6, s), px(x + tile + 4, s), px(ty + 18, s));
                        let red = st.is_hover(del);
                        close_btn(hdc, (xr.0 + xr.2) / 2, (xr.1 + xr.3) / 2, px(10, s), if red { 0xe04848 } else { p.card }, p.line, if red { 0xffffff } else { p.txt }, px(1, s).max(1));
                        st.hits.push(Hit { r: xr, a: del });
                    }
                }
                It::Add => put(st, x, false, Act::OpenGifs, None, "+", false),
            }
            x += tile + gap;
        }
        if paged {
            let xn = x0 + (max as i32 - 1) * (tile + gap);
            put(st, xn, false, Act::GalNext, None, "›", st.gal_page + 1 >= pages);
        }
    }
}

// ---------- mysz ----------

fn apply_preset(i: u8) {
    let has_img = settings::get().image_ver > 0;
    settings::update(|s| {
        s.layout = settings::preset_layout(i as usize);
        if i == 1 {
            s.widgets.image_frame = true; // GIF w zaokrąglonej karcie z cieniem
            s.widgets.image_fit = "contain".into();
        }
    });
    if i == 1 && !has_img {
        load_builtin(crate::sprites::NAMES.iter().position(|(k, _)| *k == "bunny").unwrap_or(0)); // króliczek z galerii; można zmienić niżej
    }
}

/// Zamienia ruch myszy na przesunięcie w polach siatki.
fn cell_delta(st: &St, dx: i32, dy: i32) -> (i32, i32) {
    let (_, _, cw, ch) = st.grid;
    ((dx as f32 / cw).round() as i32, (dy as f32 / ch).round() as i32)
}

/// Ruch myszy bez wciśniętego przycisku: co jest pod kursorem (podświetlenie). true = zmiana, trzeba odświeżyć.
pub fn hover(st: &mut St, x: i32, y: i32) -> bool {
    let h = if x < 0 { None } else { st.hit(x, y) };
    let h = if matches!(h, Some(Act::Preview)) { None } else { h };
    if h != st.hover {
        st.hover = h;
        true
    } else {
        false
    }
}

/// Kursor dla miejsca w oknie: rączka nad przyciskami, strzałki przy przenoszeniu i zmianie rozmiaru.
pub fn cursor_for(st: &St, x: i32, y: i32) -> Option<PCWSTR> {
    if let Some(Drag::Block { resize, .. }) = st.drag {
        return Some(if resize { IDC_SIZENWSE } else { IDC_SIZEALL });
    }
    match st.hit(x, y)? {
        Act::Preview | Act::BlockMove(_) => Some(IDC_SIZEALL),
        Act::BlockSize(_) => Some(IDC_SIZENWSE),
        _ => Some(IDC_HAND),
    }
}

/// Wciśnięcie lewego przycisku. Zwraca akcję do wykonania po zwolnieniu blokady okna.
pub fn down(st: &mut St, x: i32, y: i32) -> Post {
    let Some(a) = st.hit(x, y) else { return Post::Nothing };
    st.pressed = Some(a);
    match a {
        Act::Hide => return Post::Hide,
        Act::PairOpen => return Post::Pair(true),
        Act::PairClose => return Post::Pair(false),
        Act::Install => return Post::Install,
        Act::Autostart => {
            st.autostart = !st.autostart;
            set_autostart(st.autostart);
        }
        Act::Tab(t) => st.tab = t,
        Act::Lang(i) => {
            let code = if i == 1 { "en" } else { "pl" };
            settings::update(|s| s.lang = code.into());
        }
        Act::Preview => {
            let c = settings::get().cam;
            st.drag = Some(Drag::Pan { x, y, p0: (c.pan_x, c.pan_y) });
        }
        Act::Zoom | Act::Quality | Act::Tol | Act::Margin(_) | Act::Snow | Act::Brightness => {
            let r = st.hits.iter().find(|h| h.a == a).map(|h| h.r).unwrap_or_default();
            let (x0, x1) = (r.0 + 8, r.2 - 8);
            st.drag = Some(Drag::Slider { a, x0, x1 });
            set_slider(a, (x - x0) as f32 / (x1 - x0).max(1) as f32, true);
        }
        Act::Rot(r) => settings::update(|s| {
            s.cam.rotate = r;
            clamp_pan(s);
        }),
        Act::Mirror => settings::update(|s| s.cam.mirror = !s.cam.mirror),
        Act::ResetView => settings::update(|s| {
            s.cam.zoom = 1.0;
            s.cam.pan_x = 0.0;
            s.cam.pan_y = 0.0;
        }),
        Act::Height(h) => {
            settings::update(|s| s.cam.height = h);
            note(tr!("Zmieniono rozdzielczość: w Discordzie wybierz kamerę jeszcze raz, jeśli obraz zniknie.", "Resolution changed: if the picture disappears, pick the camera again in Discord."));
        }
        Act::Fps(v) => settings::update(|s| s.cam.fps = v),
        Act::Preset(i) => apply_preset(i),
        Act::Widget(i) => settings::update(|s| {
            let w = &mut s.widgets;
            match i {
                0 => w.mic = !w.mic,
                1 => w.discord = !w.discord,
                _ => w.claude = !w.claude,
            }
        }),
        Act::App(i) => settings::update(|s| {
            let k = NOTIF_APPS[i as usize].0.to_string();
            if s.widgets.apps.contains(&k) {
                s.widgets.apps.retain(|x| *x != k);
            } else {
                s.widgets.apps.push(k);
            }
        }),
        Act::Stat(i) => settings::update(|s| {
            let k = STAT_KEYS[i as usize].to_string();
            let mut on: Vec<String> = s.widgets.stats.clone();
            if on.contains(&k) {
                on.retain(|x| *x != k);
            } else {
                on.push(k);
            }
            s.widgets.stats = STAT_KEYS.iter().map(|x| x.to_string()).filter(|x| on.contains(x)).collect();
        }),
        Act::PickImage => return Post::Pick,
        Act::ClearImage => {
            settings::clear_image();
            note(tr!("Usunięto obraz.", "Image removed."));
        }
        Act::ImgFrame => settings::update(|s| s.widgets.image_frame = !s.widgets.image_frame),
        Act::ImgCut => {
            if settings::image_is_gif() {
                settings::update(|s| s.widgets.image_cut = !s.widgets.image_cut);
                if settings::get().widgets.image_cut {
                    note(tr!("Wycinam tło z GIF-a…", "Removing GIF background…"));
                    std::thread::spawn(|| {
                        settings::reprocess_cut();
                        note(tr!("Tło wycięte. Jeśli zostały resztki, zwiększ tolerancję.", "Background removed. If some remains, increase the tolerance."));
                    });
                }
            }
        }
        Act::Fit(cover) => settings::update(|s| s.widgets.image_fit = if cover { "cover".into() } else { "contain".into() }),
        Act::Builtin(i) => load_builtin(i as usize),
        Act::UserGif(i) => {
            if let Some(p) = st.user_gifs.get(i as usize).cloned() {
                load_image(p);
            }
        }
        Act::OpenGifs => return Post::OpenGifs,
        Act::UserGifDel(i) => {
            if let Some(p) = st.user_gifs.get(i as usize).cloned() {
                return Post::DelGif(p);
            }
        }
        Act::GalPrev => st.gal_page = st.gal_page.saturating_sub(1),
        Act::GalNext => st.gal_page += 1,
        Act::OpenNotifSettings => return Post::OpenNotifSettings,
        Act::SetupSensor => return Post::SetupSensor,
        Act::OpenPawnio => return Post::OpenPawnio,
        Act::CustomColor(i) => return Post::PickColor(i),
        Act::DelDevice(i) => {
            if let Some(ip) = ST.devices.lock().unwrap().get(i as usize).cloned() {
                return Post::DelDevice(ip);
            }
        }
        Act::BlockMove(i) | Act::BlockSize(i) => {
            if let Some(b) = settings::get().layout.get(i as usize) {
                let cell = (b.c, b.r, b.w, b.h);
                st.drag = Some(Drag::Block { i, resize: matches!(a, Act::BlockSize(_)), x, y, mx: x, my: y, orig: cell, cur: cell });
            }
        }
        Act::BlockHide(i) => settings::update(|s| {
            if (i as usize) < s.layout.len() {
                s.layout.remove(i as usize);
            }
        }),
        Act::Theme(i) => {
            if let Some(t) = crate::status::THEMES.get(i as usize) {
                let dark = crate::status::split_theme(&ST.theme.lock().unwrap().clone()).1; // wybór motywu zachowuje tryb
                crate::set_theme(&crate::status::join_theme(t, dark));
            }
        }
        Act::Mode(dark) => {
            let cur = ST.theme.lock().unwrap().clone();
            crate::set_theme(&crate::status::join_theme(crate::status::split_theme(&cur).0, dark));
        }
        Act::Deco(i) => settings::update(|s| {
            s.cam.deco = ["none", "lights", "snow"][i as usize].into();
            s.cam.deco_auto = false; // wybór ręczny: zmiana motywu go nie ruszy
        }),
        Act::LightFx(i) => settings::update(|s| s.cam.lights = settings::LIGHT_FX[i as usize].0.into()),
        Act::Wrap(i) => {
            let mode = ["off", "L", "J"][i as usize];
            settings::update(|s| {
                s.widgets.notif_wrap = mode.into();
                if mode == "off" {
                    // z powrotem osobny blok powiadomień
                    if !s.layout.iter().any(|b| b.id == "notif") {
                        if let Some(b) = settings::free_spot(&s.layout, "notif") {
                            s.layout.push(b);
                        }
                    }
                } else {
                    // kafelki idą do bloku GIF: osobny blok niepotrzebny, a GIF musi być na ekranie
                    s.layout.retain(|b| b.id != "notif");
                    if !s.layout.iter().any(|b| b.id == "gif") {
                        if let Some(b) = settings::free_spot(&s.layout, "gif") {
                            s.layout.push(b);
                        }
                    }
                }
            });
            if mode != "off" {
                note(tr!("Powiadomienia są teraz w bloku GIF (kolumna + wiersz na dole). Powiększ blok GIF w zakładce Układ.", "Notifications are now in the GIF block (a column + a row at the bottom). Enlarge the GIF block in the Layout tab."));
            }
        }
        Act::MarginAuto => {
            // wyłączenie trybu automatycznego: start od tego, co telefon ma teraz
            let [l, r, t, b] = auto_margins();
            settings::update(|s| {
                if s.margin_auto {
                    s.margins = [l, r, t, b].map(|m| m.round().min(80.0) as u8);
                }
                s.margin_auto = !s.margin_auto;
            });
        }
        Act::BlockAdd(k) => {
            let id = BLOCKS[k as usize].0;
            let set = settings::get();
            match settings::free_spot(&set.layout, id) {
                Some(b) => settings::update(|s| s.layout.push(b)),
                None => note(tr!("Brak wolnego miejsca: zmniejsz albo ukryj inny blok.", "No free space: shrink or hide another block.")),
            }
            if id == "gif" && set.image_ver == 0 {
                note(tr!("Blok GIF: wybierz obrazek z galerii poniżej.", "GIF block: pick an image from the gallery below."));
            }
        }
    }
    Post::Nothing
}

/// Ruch myszy z wciśniętym przyciskiem. true = trzeba odświeżyć okno.
pub fn drag_move(st: &mut St, x: i32, y: i32) -> bool {
    match st.drag {
        Some(Drag::Slider { a, x0, x1 }) => {
            set_slider(a, (x - x0) as f32 / (x1 - x0).max(1) as f32, true);
            true
        }
        Some(Drag::Pan { x: sx, y: sy, p0 }) => {
            let (pw, ph) = ((st.pv.2 - st.pv.0).max(1) as f32, (st.pv.3 - st.pv.1).max(1) as f32);
            let (dx, dy) = ((x - sx) as f32 / pw, (y - sy) as f32 / ph);
            settings::update_live(|s| {
                s.cam.pan_x = p0.0 + dx;
                s.cam.pan_y = p0.1 + dy;
                clamp_pan(s);
            });
            true
        }
        Some(Drag::Block { i, resize, x: sx, y: sy, orig, .. }) => {
            let (dc, dr) = cell_delta(st, x - sx, y - sy);
            let (c, r, w, h) = (orig.0 as i32, orig.1 as i32, orig.2 as i32, orig.3 as i32);
            let (mw, mh) = settings::get().layout.get(i as usize).map(|b| settings::block_min(&b.id)).unwrap_or((1, 1));
            // clamp(min, max) panikuje, gdy min > max: górna granica nigdy nie schodzi poniżej dolnej
            let lim = |v: i32, lo: i32, hi: i32| v.clamp(lo, hi.max(lo));
            let cur = if resize {
                let w2 = lim(w + dc, mw as i32, GRID_C as i32 - c);
                let h2 = lim(h + dr, mh as i32, GRID_R as i32 - r);
                (c as u8, r as u8, w2 as u8, h2 as u8)
            } else {
                let c2 = lim(c + dc, 0, GRID_C as i32 - w);
                let r2 = lim(r + dr, 0, GRID_R as i32 - h);
                (c2 as u8, r2 as u8, w as u8, h as u8)
            };
            st.drag = Some(Drag::Block { i, resize, x: sx, y: sy, mx: x, my: y, orig, cur });
            true
        }
        None => false,
    }
}

/// Puszczenie przycisku: zapis ustawień na dysk (w trakcie przeciągania zmieniały się tylko w pamięci).
pub fn up(st: &mut St) -> bool {
    let had_press = st.pressed.take().is_some();
    let Some(d) = st.drag.take() else { return had_press };
    match d {
        Drag::Block { i, cur, orig, resize, .. } => {
            if cur != orig {
                match plan_drop(&settings::get(), i as usize, cur, resize) {
                    Some(plan) => {
                        if plan.len() > 1 {
                            note(tr!("Zamieniono bloki miejscami.", "Blocks swapped."));
                        }
                        settings::update(|s| {
                            for (k, b) in plan {
                                s.layout[k] = b;
                            }
                        });
                    }
                    None => note(tr!("Tam się nie zmieści: przy zamianie oba bloki muszą zmieścić się w swoich nowych miejscach.", "It won't fit there: when swapping, both blocks must fit in their new places.")),
                }
            }
        }
        Drag::Slider { a: Act::Tol, .. } => {
            settings::flush();
            if settings::get().widgets.image_cut {
                note(tr!("Wycinam tło z GIF-a…", "Removing GIF background…"));
                std::thread::spawn(|| {
                    settings::reprocess_cut();
                    note(tr!("Tło wycięte.", "Background removed."));
                });
            }
        }
        _ => settings::flush(),
    }
    true
}

pub fn wheel(st: &St, x: i32, y: i32, notches: f32) -> bool {
    if !st.over_preview(x, y) {
        return false;
    }
    settings::update(|s| {
        s.cam.zoom = ((s.cam.zoom + notches * 0.1) * 20.0).round() / 20.0;
        s.cam.zoom = s.cam.zoom.clamp(1.0, 4.0);
        clamp_pan(s);
    });
    true
}

pub fn dblclick(st: &St, x: i32, y: i32) -> bool {
    if !st.over_preview(x, y) {
        return false;
    }
    settings::update(|s| {
        s.cam.pan_x = 0.0;
        s.cam.pan_y = 0.0;
    });
    true
}

/// Wczytuje obraz z pliku (okno wyboru albo przeciągnięty plik) w osobnym wątku.
pub fn load_image(path: std::path::PathBuf) {
    note(tr!("Wczytuję obraz…", "Loading image…"));
    let fname = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let in_gifs = path.parent().and_then(|d| d.file_name()).is_some_and(|d| d.eq_ignore_ascii_case(GIFS_DIR));
    let name = if in_gifs { format!("gifs:{fname}") } else { fname.clone() };
    std::thread::spawn(move || {
        // rozmiar sprawdzany przed wczytaniem (nie czytamy całego wielkiego pliku do pamięci)
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > settings::MAX_IMAGE => return note(tr!("Plik jest za duży (maksymalnie 12 MB).", "The file is too large (12 MB max).")),
            Err(_) => return note(tr!("Nie można odczytać pliku.", "Cannot read the file.")),
            _ => {}
        }
        match std::fs::read(&path) {
            Ok(b) => match settings::save_image(&b, &name) {
                Ok(()) => note(trf!("Zapisano obraz: {fname}", "Image saved: {fname}")),
                Err(e) => note(e),
            },
            Err(_) => note(tr!("Nie można odczytać pliku.", "Cannot read the file.")),
        }
    });
}

/// Ustawia wbudowany GIF (zwierzak z galerii).
pub fn load_builtin(i: usize) {
    let Some((key, label)) = crate::sprites::NAMES.get(i).copied() else { return };
    let label = crate::i18n::name(label);
    std::thread::spawn(move || match crate::sprites::gif(key) {
        Some(b) => match settings::save_image(&b, &format!("builtin:{key}")) {
            Ok(()) => note(trf!("Ustawiono GIF: {label}", "GIF set: {label}")),
            Err(e) => note(e),
        },
        None => note(tr!("Nie udało się przygotować GIF-a.", "Could not prepare the GIF.")),
    });
}

/// Folder na własne GIF-y w folderze danych (tworzony przy pierwszym użyciu).
pub fn gifs_dir() -> std::path::PathBuf {
    let d = crate::status::data_path(GIFS_DIR);
    let _ = std::fs::create_dir_all(&d);
    d
}
