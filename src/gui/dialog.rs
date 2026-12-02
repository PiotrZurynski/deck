//! Własne okno dialogowe w stylu Decka (zamiast systemowego MessageBox): kolory aktualnego motywu,
//! karta z cieniem, wygładzone przyciski z podświetleniem, zaokrąglone rogi Windows 11, Enter / Esc,
//! przeciąganie za nagłówek. Działa na dowolnym wątku (pytanie o nowe urządzenie przychodzi z serwera).
use super::*;
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE, VK_RETURN};

struct Dlg {
    title: String,
    text: String,
    buttons: Vec<String>,
    /// Przycisk wyróżniony (akcent) i wybierany Enterem.
    primary: usize,
    /// Wynik dla Esc / zamknięcia.
    cancel: Option<usize>,
    result: Option<usize>,
    hover: Option<usize>,
    pressed: Option<usize>,
    scale: f32,
    title_f: HFONT,
    body_f: HFONT,
    btn_f: HFONT,
    btns: Vec<RECT>,
    text_h: i32,
}

const DW: i32 = 470; // szerokość (piksele logiczne)
const PAD: i32 = 28;

/// Stan okna dialogowego trzymany w GWLP_USERDATA (każde okno ma własny, więc zagnieżdżone okna na jednym wątku działają).
/// Box należy do `show`; okno dostaje tylko wskaźnik, zerowany w WM_NCDESTROY.
unsafe fn with_dlg<R>(hwnd: HWND, f: impl FnOnce(&mut Dlg) -> R) -> Option<R> {
    unsafe {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dlg;
        if p.is_null() { None } else { Some(f(&mut *p)) }
    }
}

/// Pokazuje okno i czeka na wybór. Zwraca indeks klikniętego przycisku albo `cancel` (Esc / zamknięcie).
/// `primary` = przycisk w kolorze akcentu (Enter). Przy podanym `owner` jego okno jest zablokowane na czas pytania.
pub fn show(owner: Option<HWND>, title: &str, text: &str, buttons: &[&str], primary: usize, cancel: Option<usize>) -> Option<usize> {
    unsafe {
        static REG: std::sync::Once = std::sync::Once::new();
        let hinst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        REG.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(dlg_proc),
                hInstance: hinst,
                lpszClassName: w!("DeckDlg"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                style: CS_DROPSHADOW,
                ..Default::default()
            };
            RegisterClassW(&wc);
        });
        let scale = GetDpiForSystem() as f32 / 96.0;
        let (title_f, body_f, btn_f) = (font(-px(20, scale), 800), font(-px(15, scale), 500), font(-px(14, scale), 700));

        // wysokość tekstu po zawinięciu
        let sdc = GetDC(None);
        let old = SelectObject(sdc, body_f.into());
        let mut w16: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT { left: 0, top: 0, right: px(DW - 2 * PAD, scale), bottom: 0 };
        DrawTextW(sdc, &mut w16, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(sdc, old);
        ReleaseDC(None, sdc);
        let text_h = rc.bottom - rc.top;
        let (w, h) = (px(DW, scale), px(PAD + 30 + 14, scale) + text_h + px(24 + 42 + PAD, scale));

        // na środku okna-właściciela, a bez niego na środku ekranu
        let (mut cx, mut cy) = (GetSystemMetrics(SM_CXSCREEN) / 2, GetSystemMetrics(SM_CYSCREEN) / 2);
        if let Some(o) = owner.filter(|o| IsWindowVisible(*o).as_bool()) {
            let mut r = RECT::default();
            if GetWindowRect(o, &mut r).is_ok() {
                (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
            }
        }
        let state = Box::into_raw(Box::new(Dlg {
            title: title.into(),
            text: text.into(),
            buttons: buttons.iter().map(|b| b.to_string()).collect(),
            primary,
            cancel,
            result: None,
            hover: None,
            pressed: None,
            scale,
            title_f,
            body_f,
            btn_f,
            btns: Vec::new(),
            text_h,
        }));
        let free = |state: *mut Dlg| {
            let d = Box::from_raw(state);
            for f in [d.title_f, d.body_f, d.btn_f] {
                let _ = DeleteObject(f.into());
            }
            d.result
        };
        let wt = wide(title);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("DeckDlg"),
            PCWSTR(wt.as_ptr()),
            WS_POPUP,
            cx - w / 2,
            cy - h / 2,
            w,
            h,
            owner,
            None,
            Some(hinst),
            Some(state as *const std::ffi::c_void),
        ) else {
            free(state);
            return cancel;
        };
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as *const _, std::mem::size_of_val(&pref) as u32);
        if let Some(o) = owner {
            let _ = EnableWindow(o, false);
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while IsWindow(Some(hwnd)).as_bool() {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                if r.0 == 0 {
                    PostQuitMessage(msg.wParam.0 as i32); // oddaj zamknięcie programu głównej pętli
                }
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some(o) = owner {
            let _ = EnableWindow(o, true);
            let _ = SetForegroundWindow(o);
        }
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd); // pętla przerwana przez WM_QUIT: okno jeszcze istnieje
        }
        free(state).or(cancel)
    }
}

unsafe fn paint_dlg(hwnd: HWND, hdc: HDC) {
    let _ = unsafe { with_dlg(hwnd, |d| {
        {
            let s = d.scale;
            let p = palette(&ST.theme.lock().unwrap().clone());
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            let mem = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp.into());
            let bg = CreateSolidBrush(rgb(p.card));
            FillRect(mem, &RECT { left: 0, top: 0, right: w, bottom: h }, bg);
            let _ = DeleteObject(bg.into());
            // pasek akcentu u góry + tytuł
            rrect(mem, (0, 0, w, px(6, s)), 0, p.accent, p.accent, 0);
            text(mem, d.title_f, p.txt, &d.title, (px(PAD, s), px(PAD - 4, s), w - px(PAD, s), px(PAD + 30, s)), DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            // treść (zawijana)
            let o = SelectObject(mem, d.body_f.into());
            SetTextColor(mem, rgb(p.txt));
            SetBkMode(mem, TRANSPARENT);
            let mut w16: Vec<u16> = d.text.encode_utf16().collect();
            let ty = px(PAD + 30 + 14, s);
            let mut tr = RECT { left: px(PAD, s), top: ty, right: w - px(PAD, s), bottom: ty + d.text_h };
            DrawTextW(mem, &mut w16, &mut tr, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(mem, o);
            // przyciski od prawej; główny w kolorze akcentu
            let by = h - px(PAD + 42, s);
            let mut x = w - px(PAD, s);
            d.btns = vec![RECT::default(); d.buttons.len()];
            for i in (0..d.buttons.len()).rev() {
                let bw = px((48 + d.buttons[i].chars().count() as i32 * 8).max(110), s);
                let r = (x - bw, by, x, by + px(42, s));
                d.btns[i] = RECT { left: r.0, top: r.1, right: r.2, bottom: r.3 };
                let primary = i == d.primary;
                let pressed = d.pressed == Some(i) && d.hover == Some(i);
                let (dx, dy) = if p.shadow != (0, 0) { (px(p.shadow.0 / 2 + 1, s), px(p.shadow.1 / 2 + 1, s)) } else { (0, 0) };
                if (dx, dy) != (0, 0) && !pressed {
                    rrect(mem, (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy), px(12, s), p.shadow_col, p.shadow_col, 0);
                }
                let rr = if pressed { (r.0 + dx, r.1 + dy, r.2 + dx, r.3 + dy) } else { r };
                let base = if primary { p.accent } else { p.bg };
                let fill = if d.hover == Some(i) { mix_rgb(base, 0xffffff, 0.22) } else { base };
                rrect(mem, rr, px(12, s), fill, p.line, px(p.bw, s).max(if p.bw > 0 { 1 } else { 0 }));
                text(mem, d.btn_f, if primary { p.accent_txt } else { p.txt }, &d.buttons[i], rr, DT_CENTER | DT_VCENTER);
                x -= bw + px(12, s);
            }
            // cienka ramka okna (przy jasnych motywach odcina okno od tła)
            rframe(mem, (0, 0, w, h), 0, mix_rgb(p.card, p.line, 0.35), 1);
            let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
        }
    }) };
}

fn btn_at(hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    unsafe { with_dlg(hwnd, |d| d.btns.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)).flatten() }
}

fn finish(hwnd: HWND, r: Option<usize>) {
    unsafe {
        let _ = with_dlg(hwnd, |d| d.result = r.or(d.cancel));
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let xy = || ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32);
        match msg {
            WM_NCCREATE => {
                // wskaźnik na stan z CreateWindowExW (lpParam)
                let cs = &*(lp.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); // stan zwalnia `show`
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                paint_dlg(hwnd, hdc);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy();
                let h = btn_at(hwnd, x, y);
                let changed = with_dlg(hwnd, |d| std::mem::replace(&mut d.hover, h) != h).unwrap_or(false);
                if changed {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut tme);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let _ = with_dlg(hwnd, |d| d.hover = None);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy();
                let b = btn_at(hwnd, x, y);
                let _ = with_dlg(hwnd, |d| d.pressed = b);
                let _ = SetCapture(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (x, y) = xy();
                let b = btn_at(hwnd, x, y);
                let pressed = with_dlg(hwnd, |d| d.pressed.take()).flatten();
                if b.is_some() && b == pressed {
                    finish(hwnd, b);
                } else {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let k = wp.0 as u16;
                if k == VK_RETURN.0 {
                    let p = with_dlg(hwnd, |d| d.primary);
                    finish(hwnd, p);
                } else if k == VK_ESCAPE.0 {
                    finish(hwnd, None);
                }
                LRESULT(0)
            }
            WM_NCHITTEST => {
                // przeciąganie okna za nagłówek
                let mut pt = POINT { x: (lp.0 & 0xffff) as i16 as i32, y: ((lp.0 >> 16) & 0xffff) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut pt);
                let s = with_dlg(hwnd, |d| d.scale).unwrap_or(1.0);
                if pt.y < px(PAD + 30, s) { LRESULT(HTCAPTION as isize) } else { LRESULT(HTCLIENT as isize) }
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                if btn_at(hwnd, pt.x, pt.y).is_some() {
                    let _ = SetCursor(Some(LoadCursorW(None, IDC_HAND).unwrap_or_default()));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_CLOSE => {
                finish(hwnd, None);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}
