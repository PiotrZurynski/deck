//! Okno instalatora w stylu Decka (motyw „brutal”: żółte tło, kremowe karty z grubym obrysem i cieniem,
//! pogrubione napisy, zaokrąglone rogi DWM, kształty wygładzane przez GDI+). Wszystko rysowane ręcznie,
//! jak `src/gui.rs` i `src/gui/dialog.rs` w deck.
use crate::install::{self, Options, Progress, Shared, St};
use crate::logic::{self, VERSION};
use crate::sys;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

// ---------- paleta „brutal” (jak `palette()` w deck/src/gui.rs) ----------
const BG: u32 = 0xffd43b;
const CARD: u32 = 0xfbf7ee;
const LINE: u32 = 0x111111;
const TXT: u32 = 0x111111;
const DIM: u32 = 0x6b665b;
const ACCENT: u32 = 0xff6b9a;
const OK: u32 = 0x43d17a;
const WARN: u32 = 0xff9f43;
const BAD: u32 = 0xf2545b;
const OFF: u32 = 0xb0aa9c;
const SHADOW: f32 = 4.0;
const BW: f32 = 3.0;

// rozmiar okna w pikselach logicznych (96 dpi)
const W: f32 = 640.0;
const H: f32 = 460.0;
const TIMER_ANIM: usize = 1;
const TIMER_POLL: usize = 2;
const TIMER_ADV: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Act {
    Next,
    Back,
    Close,
    Min,
    Change,
    Tog(u8),
    Pawnio,
    Launch,
    /// Język instalatora: 0 = polski, 1 = angielski (flagi w nagłówku).
    Lang(u8),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Welcome,
    Folder,
    Parts,
    Progress,
    Done,
    UConfirm,
    UProgress,
    UDone,
}

struct Fonts {
    big: HFONT,
    title: HFONT,
    sub: HFONT,
    head: HFONT,
    lab: HFONT,
    body: HFONT,
    small: HFONT,
    btn: HFONT,
}

impl Fonts {
    fn new(s: f32) -> Fonts {
        Fonts {
            big: font(-px(56.0, s), 900),
            title: font(-px(28.0, s), 800),
            sub: font(-px(19.0, s), 700),
            head: font(-px(16.0, s), 800),
            lab: font(-px(16.0, s), 700),
            body: font(-px(15.0, s), 500),
            small: font(-px(13.0, s), 500),
            btn: font(-px(14.0, s), 700),
        }
    }
    fn free(&self) {
        for f in [self.big, self.title, self.sub, self.head, self.lab, self.body, self.small, self.btn] {
            unsafe {
                let _ = DeleteObject(f.into());
            }
        }
    }
}

struct Ui {
    hwnd: HWND,
    s: f32,
    fonts: Fonts,
    icon_small: HICON,
    icon_big: HICON,
    page: Page,
    opts: Options,
    remove_data: bool,
    upgrade: bool,
    pawnio: bool,
    dir_err: Option<&'static str>,
    hits: Vec<(RECT, Act)>,
    hover: Option<Act>,
    pressed: Option<Act>,
    knobs: HashMap<String, f32>,
    animating: bool,
    prog: Shared,
    working: bool,
    preview: bool,
    tick: u32,
}

thread_local! { static UI: RefCell<Option<Ui>> = const { RefCell::new(None) }; }

fn px(v: f32, s: f32) -> i32 {
    (v * s).round() as i32
}

fn rgb(c: u32) -> COLORREF {
    COLORREF(((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff))
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| {
        let (x, y) = (((a >> sh) & 0xff) as f32, ((b >> sh) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32) << sh
    };
    ch(16) | ch(8) | ch(0)
}

fn font(height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(height, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
    }
}

// ---------- rysowanie (współrzędne logiczne, skalowane w środku) ----------

static GDIP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn gdip_init() {
    use windows::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    unsafe {
        if GdiplusStartup(&mut token, &input, std::ptr::null_mut()).0 == 0 {
            GDIP.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

struct Pt {
    hdc: HDC,
    s: f32,
}

impl Pt {
    fn r(&self, r: (f32, f32, f32, f32)) -> RECT {
        RECT { left: px(r.0, self.s), top: px(r.1, self.s), right: px(r.2, self.s), bottom: px(r.3, self.s) }
    }

    /// Wygładzony zaokrąglony prostokąt / koło (GDI+), zapasowo zwykłe GDI.
    fn shape(&self, r: (f32, f32, f32, f32), rad: f32, fill: Option<u32>, line: Option<(u32, f32)>) {
        use windows::Win32::Graphics::GdiPlus::*;
        let s = self.s;
        let (r, rad) = ((r.0 * s, r.1 * s, r.2 * s, r.3 * s), rad * s);
        let line = line.map(|(c, w)| (c, (w * s).max(1.0)));
        unsafe {
            if GDIP.load(std::sync::atomic::Ordering::Relaxed) {
                let mut g: *mut GpGraphics = std::ptr::null_mut();
                if GdipCreateFromHDC(self.hdc, &mut g).0 == 0 && !g.is_null() {
                    let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
                    let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                    let bw = line.map(|l| l.1).unwrap_or(0.0);
                    let (x0, y0, x1, y1) = (r.0 + bw / 2.0, r.1 + bw / 2.0, r.2 - bw / 2.0, r.3 - bw / 2.0);
                    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
                    let d = ((rad - bw / 2.0).max(0.5) * 2.0).min(w).min(h);
                    let mut path: *mut GpPath = std::ptr::null_mut();
                    if GdipCreatePath(FillModeAlternate, &mut path).0 == 0 && !path.is_null() {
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
                        if let Some((c, w)) = line {
                            let mut pen: *mut GpPen = std::ptr::null_mut();
                            let _ = GdipCreatePen1(0xff00_0000 | c, w, UnitPixel, &mut pen);
                            let _ = GdipDrawPath(g, pen, path);
                            let _ = GdipDeletePen(pen);
                        }
                        let _ = GdipDeletePath(path);
                        let _ = GdipDeleteGraphics(g);
                        return;
                    }
                    let _ = GdipDeleteGraphics(g);
                }
            }
            let brush = fill.map(|c| CreateSolidBrush(rgb(c)));
            let pen = match line {
                Some((c, w)) => CreatePen(PS_SOLID, w.round() as i32, rgb(c)),
                None => CreatePen(PS_NULL, 0, rgb(0)),
            };
            let ob = SelectObject(self.hdc, brush.map(|b| b.into()).unwrap_or(GetStockObject(NULL_BRUSH)));
            let op = SelectObject(self.hdc, pen.into());
            let d = (rad * 2.0) as i32;
            let _ = RoundRect(self.hdc, r.0 as i32, r.1 as i32, r.2 as i32, r.3 as i32, d, d);
            SelectObject(self.hdc, ob);
            SelectObject(self.hdc, op);
            if let Some(b) = brush {
                let _ = DeleteObject(b.into());
            }
            let _ = DeleteObject(pen.into());
        }
    }

    fn rrect(&self, r: (f32, f32, f32, f32), rad: f32, fill: u32, line: Option<(u32, f32)>) {
        self.shape(r, rad, Some(fill), line);
    }

    fn dot(&self, cx: f32, cy: f32, r: f32, fill: u32, line: Option<(u32, f32)>) {
        self.shape((cx - r, cy - r, cx + r, cy + r), r, Some(fill), line);
    }

    /// Łamana z zaokrąglonymi końcami (ptaszek, krzyżyk, kreska).
    fn lines(&self, pts: &[(f32, f32)], color: u32, width: f32) {
        use windows::Win32::Graphics::GdiPlus::*;
        let s = self.s;
        unsafe {
            if GDIP.load(std::sync::atomic::Ordering::Relaxed) {
                let mut g: *mut GpGraphics = std::ptr::null_mut();
                if GdipCreateFromHDC(self.hdc, &mut g).0 == 0 && !g.is_null() {
                    let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
                    let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                    let mut pen: *mut GpPen = std::ptr::null_mut();
                    let _ = GdipCreatePen1(0xff00_0000 | color, width * s, UnitPixel, &mut pen);
                    let _ = GdipSetPenStartCap(pen, LineCapRound);
                    let _ = GdipSetPenEndCap(pen, LineCapRound);
                    let _ = GdipSetPenLineJoin(pen, LineJoinRound);
                    let p: Vec<PointF> = pts.iter().map(|&(x, y)| PointF { X: x * s, Y: y * s }).collect();
                    let _ = GdipDrawLines(g, pen, p.as_ptr(), p.len() as i32);
                    let _ = GdipDeletePen(pen);
                    let _ = GdipDeleteGraphics(g);
                    return;
                }
            }
            let pen = CreatePen(PS_SOLID, px(width, s), rgb(color));
            let op = SelectObject(self.hdc, pen.into());
            for (i, &(x, y)) in pts.iter().enumerate() {
                if i == 0 {
                    let _ = MoveToEx(self.hdc, px(x, s), px(y, s), None);
                } else {
                    let _ = LineTo(self.hdc, px(x, s), px(y, s));
                }
            }
            SelectObject(self.hdc, op);
            let _ = DeleteObject(pen.into());
        }
    }

    fn text(&self, f: HFONT, color: u32, s: &str, r: (f32, f32, f32, f32), flags: DRAW_TEXT_FORMAT) {
        if s.is_empty() {
            return; // DrawTextW z pustym buforem (wskaźnik „wiszący”) + DT_END_ELLIPSIS kończył się wyjątkiem
        }
        unsafe {
            let old = SelectObject(self.hdc, f.into());
            SetTextColor(self.hdc, rgb(color));
            SetBkMode(self.hdc, TRANSPARENT);
            let mut w16: Vec<u16> = s.encode_utf16().collect();
            let mut rc = self.r(r);
            let single = if flags.contains(DT_WORDBREAK) { DRAW_TEXT_FORMAT(0) } else { DT_SINGLELINE };
            DrawTextW(self.hdc, &mut w16, &mut rc, flags | DT_NOPREFIX | single);
            SelectObject(self.hdc, old);
        }
    }

    /// Wysokość zawiniętego tekstu (piksele logiczne) przy danej szerokości.
    fn text_h(&self, f: HFONT, s: &str, width: f32) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        unsafe {
            let old = SelectObject(self.hdc, f.into());
            let mut w16: Vec<u16> = s.encode_utf16().collect();
            let mut rc = RECT { left: 0, top: 0, right: px(width, self.s), bottom: 0 };
            DrawTextW(self.hdc, &mut w16, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(self.hdc, old);
            rc.bottom as f32 / self.s
        }
    }

    /// Ikona Decka jako zaokrąglony kafelek z obrysem (i cieniem), jak karty w Decku.
    fn icon(&self, ic: HICON, r: (f32, f32, f32, f32), rad: f32, shadow: bool) {
        if shadow {
            self.rrect((r.0 + SHADOW, r.1 + SHADOW, r.2 + SHADOW, r.3 + SHADOW), rad, LINE, None);
        }
        let rc = self.r(r);
        unsafe {
            let d = px(rad * 2.0, self.s);
            let rgn = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, d, d);
            SelectClipRgn(self.hdc, Some(rgn));
            let _ = DrawIconEx(self.hdc, rc.left, rc.top, ic, rc.right - rc.left, rc.bottom - rc.top, 0, None, DI_NORMAL);
            SelectClipRgn(self.hdc, None);
            let _ = DeleteObject(rgn.into());
        }
        // wygładzony obrys przykrywa „schodki” regionu
        self.shape(r, rad, None, Some((LINE, if shadow { BW } else { 2.0 })));
    }

    /// Flaga w prostokącie `r`: Polska albo Wielka Brytania (Union Jack), przycięta do zaokrąglonego prostokąta.
    fn flag(&self, r: (f32, f32, f32, f32), en: bool) {
        let rc = self.r(r);
        unsafe {
            let d = px(6.0, self.s);
            let rgn = CreateRoundRectRgn(rc.left, rc.top, rc.right + 1, rc.bottom + 1, d, d);
            SelectClipRgn(self.hdc, Some(rgn));
            let fill = |x0: i32, y0: i32, x1: i32, y1: i32, c: u32| {
                let b = CreateSolidBrush(rgb(c));
                FillRect(self.hdc, &RECT { left: x0, top: y0, right: x1, bottom: y1 }, b);
                let _ = DeleteObject(b.into());
            };
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            if !en {
                fill(rc.left, rc.top, rc.right, rc.top + h / 2, 0xffffff);
                fill(rc.left, rc.top + h / 2, rc.right, rc.bottom, 0xdc143c);
            } else {
                fill(rc.left, rc.top, rc.right, rc.bottom, 0x012169);
                let hh = r.3 - r.1;
                self.lines(&[(r.0, r.1), (r.2, r.3)], 0xffffff, hh * 0.30);
                self.lines(&[(r.0, r.3), (r.2, r.1)], 0xffffff, hh * 0.30);
                self.lines(&[(r.0, r.1), (r.2, r.3)], 0xc8102e, hh * 0.12);
                self.lines(&[(r.0, r.3), (r.2, r.1)], 0xc8102e, hh * 0.12);
                let (cx, cy) = (rc.left + w / 2, rc.top + h / 2);
                let (a, b) = ((h as f32 * 0.22) as i32, (w as f32 * 0.12) as i32);
                fill(rc.left, cy - a, rc.right, cy + a, 0xffffff);
                fill(cx - b, rc.top, cx + b, rc.bottom, 0xffffff);
                let (a, b) = ((h as f32 * 0.13) as i32, (w as f32 * 0.07) as i32);
                fill(rc.left, cy - a, rc.right, cy + a, 0xc8102e);
                fill(cx - b, rc.top, cx + b, rc.bottom, 0xc8102e);
            }
            SelectClipRgn(self.hdc, None);
            let _ = DeleteObject(rgn.into());
        }
        self.shape(r, 3.0, None, Some((LINE, 2.0)));
    }

    /// Karta z przesuniętym cieniem.
    fn card(&self, r: (f32, f32, f32, f32), rad: f32) {
        self.rrect((r.0 + SHADOW, r.1 + SHADOW, r.2 + SHADOW, r.3 + SHADOW), rad, LINE, None);
        self.rrect(r, rad, CARD, Some((LINE, BW)));
    }

    fn check(&self, cx: f32, cy: f32, r: f32) {
        self.dot(cx, cy, r, OK, Some((LINE, 2.0)));
        let k = r / 9.0;
        self.lines(&[(cx - 4.0 * k, cy + 0.2 * k), (cx - 1.2 * k, cy + 3.0 * k), (cx + 4.2 * k, cy - 3.2 * k)], LINE, 2.2 * k.max(1.0));
    }

    fn cross(&self, cx: f32, cy: f32, r: f32) {
        self.dot(cx, cy, r, BAD, Some((LINE, 2.0)));
        let k = r * 0.38;
        let w = 2.2 * (r / 9.0).max(1.0);
        self.lines(&[(cx - k, cy - k), (cx + k, cy + k)], LINE, w);
        self.lines(&[(cx - k, cy + k), (cx + k, cy - k)], LINE, w);
    }
}

impl Ui {
    fn ease(&mut self, key: &str, target: f32) -> f32 {
        let v = self.knobs.entry(key.to_string()).or_insert(target);
        let d = target - *v;
        if d.abs() > 0.004 {
            *v += d * 0.3;
            self.animating = true;
        } else {
            *v = target;
        }
        *v
    }

    fn hit(&mut self, pt: &Pt, r: (f32, f32, f32, f32), a: Act) {
        let rc = pt.r(r);
        self.hits.push((rc, a));
    }

    /// Przycisk z cieniem: pod kursorem jaśniejszy, wciśnięty „wpada” w cień (jak w Decku).
    fn button(&mut self, pt: &Pt, r: (f32, f32, f32, f32), label: &str, a: Act, primary: bool, enabled: bool) {
        let d = SHADOW / 2.0 + 1.0;
        if !enabled {
            pt.rrect(r, 12.0, mix(CARD, OFF, 0.35), Some((mix(LINE, CARD, 0.5), BW)));
            pt.text(self.fonts.btn, DIM, label, r, DT_CENTER | DT_VCENTER);
            return;
        }
        let pressed = self.pressed == Some(a) && self.hover == Some(a);
        if !pressed {
            pt.rrect((r.0 + d, r.1 + d, r.2 + d, r.3 + d), 12.0, LINE, None);
        }
        let rr = if pressed { (r.0 + d, r.1 + d, r.2 + d, r.3 + d) } else { r };
        let base = if primary { ACCENT } else { CARD };
        let fill = if self.hover == Some(a) { mix(base, 0xffffff, 0.22) } else { base };
        pt.rrect(rr, 12.0, fill, Some((LINE, BW)));
        pt.text(self.fonts.btn, TXT, label, rr, DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS);
        self.hit(pt, r, a);
    }

    /// Wiersz: etykieta, opis pod spodem, przełącznik po prawej (gałka płynnie przejeżdża). Cały wiersz klikalny.
    fn toggle(&mut self, pt: &Pt, y: f32, i: u8, label: &str, desc: &str, on: bool, enabled: bool, right_pad: f32) {
        let a = Act::Tog(i);
        let row = (40.0, y - 6.0, 600.0, y + 48.0);
        if enabled && self.hover == Some(a) {
            pt.rrect(row, 12.0, mix(CARD, LINE, 0.05), None);
        }
        pt.text(self.fonts.lab, if enabled { TXT } else { DIM }, label, (52.0, y, 530.0 - right_pad, y + 24.0), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        pt.text(self.fonts.small, DIM, desc, (52.0, y + 24.0, 530.0 - right_pad, y + 60.0), DT_LEFT | DT_WORDBREAK);
        let k = self.ease(&format!("tog{i}"), if on && enabled { 1.0 } else { 0.0 });
        let sw = (538.0, y + 8.0, 590.0, y + 32.0);
        let col = if enabled { mix(OFF, OK, k) } else { mix(OFF, CARD, 0.4) };
        pt.rrect(sw, 12.0, col, Some((LINE, 2.0)));
        let press = if self.pressed == Some(a) { 1.0 } else { 0.0 };
        pt.dot(550.0 + 28.0 * k, y + 20.0, 8.5 - press, 0xffffff, Some((LINE, 2.0)));
        if enabled {
            self.hit(pt, row, a);
        }
    }

    fn round_btn(&mut self, pt: &Pt, cx: f32, cy: f32, a: Act, close: bool) {
        let fill = if self.hover == Some(a) { mix(CARD, 0xffffff, 0.5) } else { CARD };
        pt.dot(cx, cy, 13.0, fill, Some((LINE, 2.0)));
        if close {
            pt.lines(&[(cx - 4.5, cy - 4.5), (cx + 4.5, cy + 4.5)], LINE, 2.2);
            pt.lines(&[(cx - 4.5, cy + 4.5), (cx + 4.5, cy - 4.5)], LINE, 2.2);
        } else {
            pt.lines(&[(cx - 5.0, cy), (cx + 5.0, cy)], LINE, 2.2);
        }
        self.hit(pt, (cx - 14.0, cy - 14.0, cx + 14.0, cy + 14.0), a);
    }

    fn uninstall_mode(&self) -> bool {
        matches!(self.page, Page::UConfirm | Page::UProgress | Page::UDone)
    }
}

fn paint(hdc: HDC) {
    UI.with(|u| {
        let mut g = u.borrow_mut();
        let Some(ui) = g.as_mut() else { return };
        unsafe {
            let mut rc = RECT::default();
            let _ = GetClientRect(ui.hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            let mem = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp.into());
            let bg = CreateSolidBrush(rgb(BG));
            FillRect(mem, &rc, bg);
            let _ = DeleteObject(bg.into());
            let pt = Pt { hdc: mem, s: ui.s };
            ui.hits.clear();
            ui.animating = false;
            draw(ui, &pt);
            let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
        }
    });
}

fn draw(ui: &mut Ui, pt: &Pt) {
    let f = &ui.fonts;
    let (head, small, body) = (f.head, f.small, f.body);
    // nagłówek: ikona, nazwa, przyciski okna
    pt.icon(ui.icon_small, (22.0, 15.0, 50.0, 43.0), 7.0, false);
    let name = if ui.uninstall_mode() { tr!("Odinstalowanie Decka", "Deck uninstall") } else { tr!("Instalator Decka", "Deck installer") };
    pt.text(head, TXT, name, (60.0, 12.0, 400.0, 46.0), DT_LEFT | DT_VCENTER);
    ui.round_btn(pt, 574.0, 30.0, Act::Min, false);
    ui.round_btn(pt, 606.0, 30.0, Act::Close, true);
    // wybór języka: flagi PL / GB (wybrana ma kolorową obwódkę)
    for (i, en) in [false, true].into_iter().enumerate() {
        let x = 462.0 + i as f32 * 42.0;
        let r = (x, 19.0, x + 34.0, 41.0);
        if crate::i18n::is_en() == en {
            pt.rrect((r.0 - 4.0, r.1 - 4.0, r.2 + 4.0, r.3 + 4.0), 9.0, ACCENT, Some((LINE, 2.0)));
        }
        pt.flag(r, en);
        ui.hit(pt, (r.0 - 4.0, r.1 - 4.0, r.2 + 4.0, r.3 + 4.0), Act::Lang(i as u8));
    }
    // karta na treść
    pt.card((20.0, 60.0, 620.0, 392.0), 16.0);

    match ui.page {
        Page::Welcome => page_welcome(ui, pt),
        Page::Folder => page_folder(ui, pt),
        Page::Parts => page_parts(ui, pt),
        Page::Progress | Page::UProgress => page_progress(ui, pt),
        Page::Done | Page::UDone => page_done(ui, pt),
        Page::UConfirm => page_uconfirm(ui, pt),
    }

    // stopka: kropki postępu kreatora + przyciski
    if !ui.uninstall_mode() {
        let cur = match ui.page {
            Page::Welcome => 0,
            Page::Folder => 1,
            Page::Parts => 2,
            Page::Progress => 3,
            _ => 4,
        };
        for i in 0..5 {
            let cx = 34.0 + i as f32 * 20.0;
            let k = ui.ease(&format!("dot{i}"), if i == cur { 1.0 } else { 0.0 });
            let fill = if i < cur { LINE } else { mix(CARD, ACCENT, k) };
            pt.dot(cx, 425.0, 6.0 + 1.5 * k, fill, Some((LINE, 2.0)));
        }
    }
    let _ = (small, body);
    let fin = ui.prog.lock().unwrap().finished;
    let (primary, secondary): (Option<(&str, Act, bool)>, Option<(&str, Act)>) = match ui.page {
        Page::Welcome => (Some((tr!("Dalej", "Next"), Act::Next, true)), None),
        Page::Folder => (Some((tr!("Dalej", "Next"), Act::Next, ui.dir_err.is_none())), Some((tr!("Wstecz", "Back"), Act::Back))),
        Page::Parts => (Some((if ui.upgrade { tr!("Zaktualizuj", "Update") } else { tr!("Zainstaluj", "Install") }, Act::Next, true)), Some((tr!("Wstecz", "Back"), Act::Back))),
        Page::Progress | Page::UProgress => (Some((tr!("Dalej", "Next"), Act::Next, fin)), None),
        Page::Done => {
            if ui.prog.lock().unwrap().fatal.is_some() {
                (Some((tr!("Zamknij", "Close"), Act::Close, true)), None)
            } else {
                (Some((tr!("Uruchom Deck", "Launch Deck"), Act::Launch, true)), Some((tr!("Zamknij", "Close"), Act::Close)))
            }
        }
        Page::UConfirm => (Some((tr!("Odinstaluj", "Uninstall"), Act::Next, true)), Some((tr!("Anuluj", "Cancel"), Act::Close))),
        Page::UDone => (Some((tr!("Zamknij", "Close"), Act::Close, true)), None),
    };
    let mut x = 616.0;
    if let Some((l, a, en)) = primary {
        let bw = (48.0 + l.chars().count() as f32 * 8.5).max(130.0);
        ui.button(pt, (x - bw, 403.0, x, 443.0), l, a, true, en && !ui.working);
        x -= bw + 14.0;
    }
    if let Some((l, a)) = secondary {
        let bw = (48.0 + l.chars().count() as f32 * 8.5).max(110.0);
        ui.button(pt, (x - bw, 403.0, x, 443.0), l, a, false, !ui.working);
    }
}

fn page_welcome(ui: &mut Ui, pt: &Pt) {
    let f = &ui.fonts;
    pt.text(f.big, TXT, "Deck", (46.0, 78.0, 420.0, 150.0), DT_LEFT | DT_VCENTER);
    pt.text(f.sub, TXT, tr!("Telefon jako pilot do komputera i kamera.", "Your phone as a remote control and camera for your PC."), (48.0, 148.0, 450.0, 178.0), DT_LEFT | DT_VCENTER);
    let items = [tr!("Klawisze multimedialne, głośność, aktualny utwór", "Media keys, volume, the current track"), tr!("Kamera z telefonu w Discordzie, Teams i Zoomie", "Phone camera in Discord, Teams and Zoom"), tr!("Powiadomienia i statystyki komputera", "Notifications and PC stats")];
    for (i, t) in items.iter().enumerate() {
        let y = 206.0 + i as f32 * 34.0;
        pt.dot(57.0, y + 12.0, 6.0, ACCENT, Some((LINE, 2.0)));
        pt.text(f.body, TXT, t, (74.0, y, 450.0, y + 24.0), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    }
    pt.icon(ui.icon_big, (462.0, 92.0, 582.0, 212.0), 22.0, true);
    if ui.upgrade {
        pt.rrect((48.0, 306.0, 168.0, 332.0), 13.0, ACCENT, Some((LINE, 2.0)));
        pt.text(f.btn, TXT, tr!("Aktualizacja", "Update"), (48.0, 306.0, 168.0, 332.0), DT_CENTER | DT_VCENTER);
        pt.text(f.small, TXT, tr!("Deck jest już zainstalowany — zaktualizuję go w tym samym folderze. Ustawienia i telefony zostają.", "Deck is already installed — I will update it in the same folder. Your settings and phones are kept."), (180.0, 302.0, 596.0, 340.0), DT_LEFT | DT_WORDBREAK);
    }
    pt.text(f.small, DIM, &trf!("Wersja {VERSION}", "Version {VERSION}"), (48.0, 352.0, 300.0, 376.0), DT_LEFT | DT_VCENTER);
}

fn page_folder(ui: &mut Ui, pt: &Pt) {
    let (title, body, small, btn) = (ui.fonts.title, ui.fonts.body, ui.fonts.small, ui.fonts.btn);
    pt.text(title, TXT, tr!("Gdzie zainstalować?", "Where to install?"), (48.0, 78.0, 592.0, 118.0), DT_LEFT | DT_VCENTER);
    pt.text(body, TXT, tr!("Do samego programu nie są potrzebne uprawnienia administratora — domyślny folder jest w Twoim profilu.", "The program itself needs no administrator rights — the default folder is in your user profile."), (48.0, 122.0, 592.0, 170.0), DT_LEFT | DT_WORDBREAK);
    pt.text(small, DIM, "Folder", (50.0, 182.0, 300.0, 202.0), DT_LEFT | DT_VCENTER);
    pt.rrect((48.0, 204.0, 466.0, 246.0), 12.0, 0xffffff, Some((LINE, 2.0)));
    pt.text(body, TXT, &ui.opts.dir.display().to_string(), (62.0, 204.0, 454.0, 246.0), DT_LEFT | DT_VCENTER | DT_PATH_ELLIPSIS);
    ui.button(pt, (478.0, 204.0, 588.0, 246.0), tr!("Zmień…", "Change…"), Act::Change, false, !ui.upgrade);
    if let Some(e) = ui.dir_err {
        pt.text(btn, 0xc0262d, e, (48.0, 252.0, 592.0, 276.0), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
    } else if ui.upgrade {
        pt.text(small, DIM, tr!("Aktualizacja: Deck zostaje w tym samym folderze.", "Update: Deck stays in the same folder."), (48.0, 252.0, 592.0, 276.0), DT_LEFT | DT_VCENTER);
    }
    pt.rrect((48.0, 288.0, 592.0, 348.0), 12.0, mix(BG, CARD, 0.55), Some((LINE, 2.0)));
    pt.dot(74.0, 318.0, 11.0, CARD, Some((LINE, 2.0)));
    pt.text(btn, TXT, "i", (63.0, 307.0, 85.0, 329.0), DT_CENTER | DT_VCENTER);
    pt.text(small, TXT, tr!("Ustawienia i parowania są zapisywane w %LOCALAPPDATA%\\Deck, niezależnie od folderu.", "Settings and pairings are stored in %LOCALAPPDATA%\\Deck, regardless of the folder."), (96.0, 292.0, 580.0, 344.0), DT_LEFT | DT_VCENTER | DT_WORDBREAK);
    let mb = crate::payload::size_kb(0) as f32 / 1024.0 * 2.0; // pliki + uninstall.exe (≈ ta sama wielkość)
    pt.text(small, DIM, &trf!("Potrzebne miejsce: ok. {:.0} MB", "Space needed: about {:.0} MB", mb.ceil()), (48.0, 356.0, 592.0, 378.0), DT_LEFT | DT_VCENTER);
}

fn page_parts(ui: &mut Ui, pt: &Pt) {
    let (title, small) = (ui.fonts.title, ui.fonts.small);
    pt.text(title, TXT, tr!("Co zainstalować?", "What to install?"), (48.0, 78.0, 592.0, 116.0), DT_LEFT | DT_VCENTER);
    let o = ui.opts.clone();
    ui.toggle(pt, 126.0, 0, tr!("Kamera wirtualna Deck", "Deck virtual camera"), tr!("Telefon jako kamera w Discordzie, Teams i Zoomie.", "Phone as a camera in Discord, Teams and Zoom."), o.vcam, true, 0.0);
    if ui.pawnio {
        ui.toggle(pt, 184.0, 1, tr!("Temperatura CPU", "CPU temperature"), tr!("Odczyt temperatury procesora przez sterownik PawnIO.", "Reads the CPU temperature through the PawnIO driver."), o.sensor, true, 0.0);
    } else {
        ui.toggle(pt, 184.0, 1, tr!("Temperatura CPU", "CPU temperature"), tr!("Wymaga sterownika PawnIO: zainstaluj go i wróć tutaj.", "Needs the PawnIO driver: install it and come back here."), false, false, 150.0);
        ui.button(pt, (384.0, 190.0, 522.0, 222.0), tr!("Pobierz PawnIO", "Download PawnIO"), Act::Pawnio, false, true);
    }
    ui.toggle(pt, 242.0, 2, tr!("Uruchamiaj z Windows", "Start with Windows"), tr!("Deck startuje schowany w zasobniku obok zegara.", "Deck starts hidden in the tray next to the clock."), o.autostart, true, 0.0);
    ui.toggle(pt, 300.0, 3, tr!("Skrót na pulpicie", "Desktop shortcut"), tr!("Skrót w menu Start dodam zawsze.", "A Start menu shortcut is always added."), o.desktop, true, 0.0);
    pt.text(small, DIM, tr!("Windows raz zapyta o zgodę: zapora (tylko sieć lokalna), kamera, temperatura.", "Windows will ask for permission once: firewall (local network only), camera, temperature."), (48.0, 360.0, 592.0, 382.0), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
}

fn page_progress(ui: &mut Ui, pt: &Pt) {
    let p: Progress = ui.prog.lock().unwrap().clone();
    let (title, body, small) = (ui.fonts.title, ui.fonts.body, ui.fonts.small);
    let un = ui.page == Page::UProgress;
    let t = match (p.finished, p.fatal.is_some() || p.any_fail(), un) {
        (false, _, false) => tr!("Instaluję…", "Installing…"),
        (false, _, true) => tr!("Odinstalowuję…", "Uninstalling…"),
        (true, false, false) => tr!("Zainstalowano", "Installed"),
        (true, false, true) => tr!("Odinstalowano", "Uninstalled"),
        (true, true, _) => tr!("Gotowe, z problemami", "Done, with problems"),
    };
    pt.text(title, TXT, t, (48.0, 78.0, 592.0, 116.0), DT_LEFT | DT_VCENTER);
    // pasek postępu
    let k = ui.ease("prog", p.frac());
    pt.rrect((48.0, 124.0, 592.0, 146.0), 11.0, 0xffffff, Some((LINE, 2.0)));
    if k > 0.01 {
        let x1 = 51.0 + (538.0 * k).max(16.0);
        pt.rrect((51.0, 127.0, x1, 143.0), 8.0, ACCENT, None);
    }
    let pulse = (ui.tick as f32 * 0.12).sin() * 0.5 + 0.5;
    for (i, s) in p.steps.iter().enumerate() {
        let y = 160.0 + i as f32 * 27.0;
        let (cx, cy) = (60.0, y + 13.0);
        match s.st {
            St::Ok => pt.check(cx, cy, 9.0),
            St::Fail => pt.cross(cx, cy, 9.0),
            St::Running => {
                pt.dot(cx, cy, 9.0, CARD, Some((LINE, 2.0)));
                pt.dot(cx, cy, 3.0 + 3.5 * pulse, ACCENT, None);
            }
            St::Skip => {
                pt.dot(cx, cy, 9.0, mix(CARD, OFF, 0.5), Some((mix(LINE, CARD, 0.4), 2.0)));
                pt.lines(&[(cx - 3.5, cy), (cx + 3.5, cy)], DIM, 2.0);
            }
            St::Pending => pt.dot(cx, cy, 9.0, CARD, Some((OFF, 2.0))),
        }
        let col = if s.st == St::Pending { DIM } else { TXT };
        pt.text(body, col, &s.label, (80.0, y, 360.0, y + 26.0), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
        let dcol = if s.st == St::Fail { 0xc0262d } else { DIM };
        pt.text(small, dcol, &s.detail, (362.0, y, 592.0, y + 26.0), DT_RIGHT | DT_VCENTER | DT_END_ELLIPSIS);
    }
    if p.fatal.is_some() || !p.finished {
        ui.animating = ui.animating || !p.finished;
    }
}

fn page_done(ui: &mut Ui, pt: &Pt) {
    let p: Progress = ui.prog.lock().unwrap().clone();
    let (title, body, small, btn) = (ui.fonts.title, ui.fonts.body, ui.fonts.small, ui.fonts.btn);
    let un = ui.page == Page::UDone;
    if let Some(e) = &p.fatal {
        pt.cross(78.0, 104.0, 22.0);
        pt.text(title, TXT, tr!("Nie udało się zainstalować", "Installation failed"), (114.0, 82.0, 592.0, 126.0), DT_LEFT | DT_VCENTER);
        let msg = trf!("{e}\n\nZamknij instalator i spróbuj jeszcze raz — np. po ponownym uruchomieniu komputera albo w innym folderze.", "{e}\n\nClose the installer and try again — e.g. after restarting the computer or in another folder.");
        pt.text(body, TXT, &msg, (48.0, 148.0, 592.0, 380.0), DT_LEFT | DT_WORDBREAK);
        return;
    }
    pt.check(78.0, 104.0, 22.0);
    if un {
        pt.text(title, TXT, tr!("Odinstalowano", "Uninstalled"), (114.0, 82.0, 592.0, 126.0), DT_LEFT | DT_VCENTER);
        pt.text(body, TXT, tr!("Deck został usunięty z komputera. Dzięki za wypróbowanie!", "Deck has been removed from your computer. Thanks for trying it!"), (48.0, 144.0, 592.0, 190.0), DT_LEFT | DT_WORDBREAK);
        pt.text(small, DIM, tr!("Sterownik PawnIO (jeśli był instalowany) zostaje — usuniesz go w Ustawienia → Aplikacje.", "The PawnIO driver (if it was installed) stays — remove it in Settings → Apps."), (48.0, 196.0, 592.0, 236.0), DT_LEFT | DT_WORDBREAK);
    } else {
        pt.text(title, TXT, tr!("Gotowe!", "Done!"), (114.0, 82.0, 592.0, 126.0), DT_LEFT | DT_VCENTER);
        let steps = [
            tr!("Kliknij „Uruchom Deck” — w oknie pojawi się kod QR.", "Click “Launch Deck” — a QR code will appear in the window."),
            tr!("Na telefonie zeskanuj kod QR z okna Decka aparatem.", "On your phone, scan the QR code from the Deck window with the camera."),
            tr!("Telefon i komputer muszą być w tej samej sieci Wi-Fi.", "The phone and the computer must be on the same Wi-Fi network."),
        ];
        for (i, s) in steps.iter().enumerate() {
            let y = 140.0 + i as f32 * 40.0;
            pt.dot(62.0, y + 16.0, 13.0, ACCENT, Some((LINE, 2.0)));
            pt.text(btn, TXT, &format!("{}", i + 1), (49.0, y + 3.0, 75.0, y + 29.0), DT_CENTER | DT_VCENTER);
            pt.text(body, TXT, s, (88.0, y - 2.0, 592.0, y + 36.0), DT_LEFT | DT_VCENTER | DT_WORDBREAK);
        }
    }
    if !p.notes.is_empty() {
        let y0 = if un { 246.0 } else { 268.0 };
        let notes = p.notes.join("\n");
        let y1 = (y0 + 20.0 + pt.text_h(small, &notes, 518.0)).min(382.0);
        pt.rrect((48.0, y0, 592.0, y1), 12.0, mix(CARD, WARN, 0.28), Some((LINE, 2.0)));
        pt.text(small, TXT, &notes, (62.0, y0 + 10.0, 580.0, y1 - 6.0), DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS);
    }
}

fn page_uconfirm(ui: &mut Ui, pt: &Pt) {
    let (title, body, small, btn) = (ui.fonts.title, ui.fonts.body, ui.fonts.small, ui.fonts.btn);
    pt.text(title, TXT, tr!("Odinstalować Decka?", "Uninstall Deck?"), (48.0, 78.0, 592.0, 116.0), DT_LEFT | DT_VCENTER);
    pt.text(body, TXT, tr!("Usunę program z folderu:", "I will remove the program from the folder:"), (48.0, 120.0, 592.0, 144.0), DT_LEFT | DT_VCENTER);
    pt.text(btn, TXT, &ui.opts.dir.display().to_string(), (48.0, 144.0, 592.0, 168.0), DT_LEFT | DT_VCENTER | DT_PATH_ELLIPSIS);
    pt.text(body, TXT, tr!("oraz skróty, autostart, kamerę wirtualną, czujnik temperatury i regułę zapory. Windows raz zapyta o zgodę.", "along with the shortcuts, autostart, virtual camera, temperature sensor and firewall rule. Windows will ask for permission once."), (48.0, 172.0, 592.0, 220.0), DT_LEFT | DT_WORDBREAK);
    let on = ui.remove_data;
    ui.toggle(pt, 236.0, 4, tr!("Usuń też ustawienia i sparowane telefony", "Also remove settings and paired phones"), tr!("%LOCALAPPDATA%\\Deck: certyfikat, parowania, motyw, GIF-y. Zostaw, jeśli jeszcze wrócisz do Decka.", "%LOCALAPPDATA%\\Deck: certificate, pairings, theme, GIFs. Keep them if you might come back to Deck."), on, true, 0.0);
    pt.text(small, DIM, tr!("Sterownik PawnIO (jeśli był instalowany) zostaje — usuniesz go w Ustawienia → Aplikacje.", "The PawnIO driver (if it was installed) stays — remove it in Settings → Apps."), (48.0, 330.0, 592.0, 380.0), DT_LEFT | DT_WORDBREAK);
}

// ---------- akcje ----------

fn start_work(ui: &mut Ui, uninstall: bool) {
    let hwnd = ui.hwnd.0 as isize;
    ui.working = true;
    ui.prog = Arc::new(Mutex::new(if uninstall { install::uninstall_plan() } else { install::install_plan(&ui.opts) }));
    let sh = ui.prog.clone();
    let o = ui.opts.clone();
    let rd = ui.remove_data;
    ui.page = if uninstall { Page::UProgress } else { Page::Progress };
    unsafe {
        SetTimer(Some(ui.hwnd), TIMER_ANIM, 15, None);
    }
    std::thread::spawn(move || {
        if uninstall { install::run_uninstall(o.dir, rd, sh, hwnd) } else { install::run_install(o, sh, hwnd) }
    });
}

fn act(a: Act) {
    // akcje z oknami (wybór folderu) idą po zwolnieniu RefCell
    let hwnd = UI.with(|u| u.borrow().as_ref().map(|ui| ui.hwnd));
    let Some(hwnd) = hwnd else { return };
    let (preview, working) = UI.with(|u| u.borrow().as_ref().map(|ui| (ui.preview, ui.working)).unwrap_or((false, false)));
    if working && !matches!(a, Act::Min) {
        return;
    }
    unsafe {
        match a {
            Act::Close => {
                let _ = DestroyWindow(hwnd);
                return;
            }
            Act::Min => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
                return;
            }
            Act::Lang(i) => {
                crate::i18n::choose(if i == 1 { "en" } else { "pl" });
                invalidate(hwnd);
                return;
            }
            _ if preview => return,
            Act::Change => {
                let start = UI.with(|u| u.borrow().as_ref().map(|ui| ui.opts.dir.clone())).unwrap_or_default();
                if let Some(p) = sys::pick_folder(hwnd, &start) {
                    let d = logic::normalize_pick(&p);
                    UI.with(|u| {
                        if let Some(ui) = u.borrow_mut().as_mut() {
                            ui.dir_err = logic::dir_problem(&d, &sys::forbidden_dirs());
                            ui.opts.dir = d;
                        }
                    });
                }
            }
            Act::Pawnio => sys::open_url(logic::PAWNIO_URL),
            Act::Launch => {
                let dir = UI.with(|u| u.borrow().as_ref().map(|ui| ui.opts.dir.clone())).unwrap_or_default();
                sys::launch(&dir.join(logic::DECK_EXE), "--pair");
                let _ = DestroyWindow(hwnd);
                return;
            }
            _ => UI.with(|u| {
                let mut g = u.borrow_mut();
                let Some(ui) = g.as_mut() else { return };
                match a {
                    Act::Tog(0) => ui.opts.vcam = !ui.opts.vcam,
                    Act::Tog(1) => ui.opts.sensor = ui.pawnio && !ui.opts.sensor,
                    Act::Tog(2) => ui.opts.autostart = !ui.opts.autostart,
                    Act::Tog(3) => ui.opts.desktop = !ui.opts.desktop,
                    Act::Tog(_) => ui.remove_data = !ui.remove_data,
                    Act::Back => {
                        ui.page = match ui.page {
                            Page::Parts => Page::Folder,
                            _ => Page::Welcome,
                        }
                    }
                    Act::Next => match ui.page {
                        Page::Welcome => ui.page = Page::Folder,
                        Page::Folder if ui.dir_err.is_none() => ui.page = Page::Parts,
                        Page::Parts => start_work(ui, false),
                        Page::Progress => ui.page = Page::Done,
                        Page::UConfirm => start_work(ui, true),
                        Page::UProgress => ui.page = Page::UDone,
                        _ => {}
                    },
                    _ => {}
                }
                let _ = SetTimer(Some(ui.hwnd), TIMER_ANIM, 15, None);
            }),
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn primary_act() -> Option<Act> {
    UI.with(|u| {
        let g = u.borrow();
        let ui = g.as_ref()?;
        if ui.working {
            return None;
        }
        let fin = ui.prog.lock().unwrap().finished;
        Some(match ui.page {
            Page::Done if ui.prog.lock().unwrap().fatal.is_none() => Act::Launch,
            Page::Done | Page::UDone => Act::Close,
            Page::Progress | Page::UProgress if !fin => return None,
            Page::Folder if ui.dir_err.is_some() => return None,
            _ => Act::Next,
        })
    })
}

fn hit_at(x: i32, y: i32) -> Option<Act> {
    UI.with(|u| {
        u.borrow().as_ref().and_then(|ui| ui.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|h| h.1))
    })
}

fn xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32)
}

fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                paint(hdc);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_TIMER => {
                match wp.0 {
                    TIMER_ANIM => {
                        let keep = UI.with(|u| {
                            u.borrow_mut().as_mut().map(|ui| {
                                ui.tick = ui.tick.wrapping_add(1);
                                ui.animating || ui.working
                            })
                        });
                        if keep == Some(true) {
                            invalidate(hwnd);
                        } else {
                            let _ = KillTimer(Some(hwnd), TIMER_ANIM);
                        }
                    }
                    TIMER_POLL => {
                        // PawnIO mógł zostać właśnie zainstalowany (przycisk „Pobierz PawnIO”)
                        let now = sys::pawnio_installed();
                        let changed = UI.with(|u| {
                            u.borrow_mut().as_mut().is_some_and(|ui| {
                                let c = !ui.preview && ui.page == Page::Parts && ui.pawnio != now;
                                if c {
                                    ui.pawnio = now;
                                }
                                c
                            })
                        });
                        if changed {
                            invalidate(hwnd);
                        }
                    }
                    TIMER_ADV => {
                        let _ = KillTimer(Some(hwnd), TIMER_ADV);
                        UI.with(|u| {
                            if let Some(ui) = u.borrow_mut().as_mut() {
                                ui.page = match ui.page {
                                    Page::Progress => Page::Done,
                                    Page::UProgress => Page::UDone,
                                    p => p,
                                };
                            }
                        });
                        let _ = SetTimer(Some(hwnd), TIMER_ANIM, 15, None);
                        invalidate(hwnd);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            install::WM_PROGRESS => {
                UI.with(|u| {
                    if let Some(ui) = u.borrow_mut().as_mut() {
                        let (fin, bad) = {
                            let p = ui.prog.lock().unwrap();
                            (p.finished, p.any_fail() || p.fatal.is_some())
                        };
                        if fin && ui.working {
                            ui.working = false;
                            // bez problemów: sama przechodzi dalej; z błędami zostaje lista ✓/✗
                            if !bad {
                                let _ = SetTimer(Some(hwnd), TIMER_ADV, 900, None);
                            }
                        }
                    }
                });
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy(lp);
                let h = hit_at(x, y);
                let changed = UI.with(|u| u.borrow_mut().as_mut().is_some_and(|ui| std::mem::replace(&mut ui.hover, h) != h));
                if changed {
                    invalidate(hwnd);
                }
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                UI.with(|u| {
                    if let Some(ui) = u.borrow_mut().as_mut() {
                        ui.hover = None;
                    }
                });
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(lp);
                let h = hit_at(x, y);
                UI.with(|u| {
                    if let Some(ui) = u.borrow_mut().as_mut() {
                        ui.pressed = h;
                    }
                });
                let _ = SetCapture(hwnd);
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (x, y) = xy(lp);
                let h = hit_at(x, y);
                let p = UI.with(|u| u.borrow_mut().as_mut().and_then(|ui| ui.pressed.take()));
                invalidate(hwnd);
                if h.is_some() && h == p {
                    act(h.unwrap());
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let k = wp.0 as u16;
                if k == VK_RETURN.0 {
                    if let Some(a) = primary_act() {
                        act(a);
                    }
                } else if k == VK_ESCAPE.0 {
                    act(Act::Close);
                }
                LRESULT(0)
            }
            WM_NCHITTEST => {
                // przeciąganie okna za nagłówek (poza przyciskami)
                let mut p = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                let s = UI.with(|u| u.borrow().as_ref().map(|ui| ui.s)).unwrap_or(1.0);
                if p.y < px(54.0, s) && hit_at(p.x, p.y).is_none() { LRESULT(HTCAPTION as isize) } else { LRESULT(HTCLIENT as isize) }
            }
            WM_SETCURSOR => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = ScreenToClient(hwnd, &mut p);
                if (lp.0 & 0xffff) as u32 == HTCLIENT && hit_at(p.x, p.y).is_some() {
                    let _ = SetCursor(Some(LoadCursorW(None, IDC_HAND).unwrap_or_default()));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_DPICHANGED => {
                // monitor z inną skalą: nowe czcionki/ikony i rozmiar z podpowiedzi systemu
                let dpi = ((wp.0 >> 16) & 0xffff) as f32;
                UI.with(|u| {
                    if let Some(ui) = u.borrow_mut().as_mut() {
                        ui.s = dpi / 96.0;
                        ui.fonts.free();
                        ui.fonts = Fonts::new(ui.s);
                        let (a, b) = load_icons(ui.s);
                        let _ = DestroyIcon(ui.icon_small);
                        let _ = DestroyIcon(ui.icon_big);
                        (ui.icon_small, ui.icon_big) = (a, b);
                    }
                });
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_CLOSE => {
                act(Act::Close); // w trakcie pracy ignorowane
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn load_icons(s: f32) -> (HICON, HICON) {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let load = |n: i32| {
            LoadImageW(Some(hinst), PCWSTR(1 as *const u16), IMAGE_ICON, n, n, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default()
        };
        (load(px(28.0, s)), load(px(120.0, s)))
    }
}

/// Co pokazać: kreator instalacji, odinstalowanie, albo sam podgląd strony (`--preview-page n`).
pub enum Start {
    Install,
    Uninstall(PathBuf),
    Preview(u32),
}

pub fn run(start: Start) {
    unsafe {
        gdip_init();
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let class = w!("DeckSetupWnd");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class,
            hIcon: LoadIconW(Some(hinst), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: CS_DROPSHADOW,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let uninstall = matches!(start, Start::Uninstall(_)) || matches!(start, Start::Preview(n) if (5..=7).contains(&n));
        let title_w = crate::sys::wide(if uninstall { "Deck uninstall" } else { "Deck installer" }); // tytuł w pasku zadań: neutralny, bez zależności od języka
        let title = PCWSTR(title_w.as_ptr());
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            title,
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            0,
            0,
            100,
            100,
            None,
            None,
            Some(hinst),
            None,
        ) else {
            return;
        };
        let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
        let (w, h) = (px(W, s), px(H, s));
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let _ = SetWindowPos(hwnd, None, (sw - w) / 2, (sh - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as *const _, std::mem::size_of_val(&pref) as u32);

        // stan początkowy: aktualizacja = folder i opcje poprzedniej instalacji
        let installed = sys::installed_dir();
        let upgrade = installed.is_some() && matches!(start, Start::Install);
        let la = sys::local_appdata();
        let dir = match &start {
            Start::Uninstall(d) => d.clone(),
            _ => installed.clone().unwrap_or_else(|| logic::default_dir(&la)),
        };
        let pawnio = sys::pawnio_installed();
        let desktop = if upgrade { sys::desktop_lnk().and_then(|l| sys::shortcut_target(&l)).is_some_and(|t| logic::same_path(&t, &dir.join(logic::DECK_EXE))) } else { true };
        let autostart = if upgrade { sys::autostart_is_ours(&dir) } else { true };
        let sensor = pawnio && upgrade && sys::sensor_installed();
        let opts = Options { dir: dir.clone(), vcam: true, sensor, autostart, desktop };
        let (icon_small, icon_big) = load_icons(s);
        let mut ui = Ui {
            hwnd,
            s,
            fonts: Fonts::new(s),
            icon_small,
            icon_big,
            page: Page::Welcome,
            dir_err: logic::dir_problem(&dir, &sys::forbidden_dirs()),
            opts,
            remove_data: false,
            upgrade,
            pawnio,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            knobs: HashMap::new(),
            animating: false,
            prog: Arc::new(Mutex::new(Progress::default())),
            working: false,
            preview: false,
            tick: 0,
        };
        match start {
            Start::Install => {}
            Start::Uninstall(_) => ui.page = Page::UConfirm,
            Start::Preview(n) => preview_state(&mut ui, n),
        }
        UI.with(|u| *u.borrow_mut() = Some(ui));
        SetTimer(Some(hwnd), TIMER_POLL, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Strony do podglądu (zrzuty ekranu): 0 powitanie, 1 folder, 2 składniki, 3 instalacja, 4 gotowe,
/// 5 odinstalowanie, 6 odinstalowywanie, 7 odinstalowano, 8 błąd instalacji, 9 składniki bez PawnIO, 10 powitanie (aktualizacja).
fn preview_state(ui: &mut Ui, n: u32) {
    ui.preview = true;
    let mk = |p: Progress, states: &[(St, &str)], fin: bool| {
        let mut p = p;
        for (s, (st, d)) in p.steps.iter_mut().zip(states) {
            s.st = *st;
            s.detail = d.to_string();
        }
        p.finished = fin;
        p
    };
    ui.page = match n {
        0 | 10 => Page::Welcome,
        1 => Page::Folder,
        2 | 9 => Page::Parts,
        3 => Page::Progress,
        4 | 8 => Page::Done,
        5 => Page::UConfirm,
        6 => Page::UProgress,
        _ => Page::UDone,
    };
    if n == 9 {
        ui.pawnio = false;
    }
    if n == 10 {
        ui.upgrade = true;
    }
    let plan = install::install_plan(&ui.opts);
    let prog = match n {
        3 => mk(
            plan,
            &[(St::Ok, "zamknięto (1)"), (St::Ok, ""), (St::Ok, ""), (St::Ok, "Deck startuje schowany w zasobniku"), (St::Ok, ""), (St::Running, "czekam na zgodę Windows…"), (St::Running, "czekam na zgodę Windows…"), (St::Skip, "wyłączona")],
            false,
        ),
        4 => {
            let mut p = mk(plan, &[], true);
            p.notes.push("Kamera wirtualna się nie zainstalowała. Spróbuj później przyciskiem „Zainstaluj kamerę” w oknie Decka.".into());
            p
        }
        8 => {
            let mut p = mk(plan, &[], true);
            p.fatal = Some("Nie mogę zapisać deck.exe: Odmowa dostępu. (os error 5)".into());
            p
        }
        6 => mk(install::uninstall_plan(), &[(St::Ok, "zamknięto (1)"), (St::Fail, "anulowano zgodę Windows"), (St::Ok, ""), (St::Running, "")], false),
        7 => mk(install::uninstall_plan(), &[], true),
        _ => Progress::default(),
    };
    ui.prog = Arc::new(Mutex::new(prog));
}
