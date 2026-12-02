//! "Deck Virtual Camera": nadajnik do filtru DirectShow (softcam.dll). Biblioteka jest ładowana pełną ścieżką:
//! najpierw kopia w %ProgramFiles%\Deck (tam kopiuje i rejestruje ją `deck.exe --install-vcam`), a tylko gdy jej nie ma,
//! plik obok deck.exe. Telefon wysyła klatki JPEG przez WebSocket, tu są dekodowane i wpisywane do pamięci
//! współdzielonej, skąd czyta je filtr widoczny w Discordzie/Teams/Zoom jako kamera.
//! Rozmiar obrazu wynika z klatek z telefonu: gdy się zmieni (ustawienia), kamera jest tworzona od nowa.
use crate::status::say;
use libloading::Library;
use std::{
    ffi::c_void,
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicU64, Ordering}},
    time::{Duration, Instant},
};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::JpegDecoder;

const MAX_W: usize = 3840;
const MAX_H: usize = 2160;

struct Cam {
    _lib: Library,
    cam: *mut c_void,
    send: unsafe extern "C" fn(*mut c_void, *const c_void),
    delete: unsafe extern "C" fn(*mut c_void),
    w: usize,
    h: usize,
}
// uchwyt kamery jest używany tylko pod muteksem
unsafe impl Send for Cam {}

pub struct Frame {
    pub w: usize,
    pub h: usize,
    /// BGR, wiersze od góry, w*h*3 bajtów
    pub bgr: Vec<u8>,
}

static CAM: Mutex<Option<Cam>> = Mutex::new(None);
static FAIL: Mutex<Option<Instant>> = Mutex::new(None);
/// Dekodowanie po jednej klatce naraz (dwa połączenia nie zajmą podwójnej pamięci).
static DECODE: Mutex<()> = Mutex::new(());
/// Ostatnia klatka (do podglądu w oknie). Arc: okno rysuje bez trzymania blokady.
pub static LAST: Mutex<Option<Arc<Frame>>> = Mutex::new(None);
/// Numer ostatniej klatki: okno odświeża podgląd tylko, gdy przyszła nowa.
pub static SEQ: AtomicU64 = AtomicU64::new(0);

pub enum Push {
    Ok,
    /// Klatka nie do użycia (zły JPEG albo rozmiar).
    Bad,
    /// Nie ma kamery wirtualnej (brak softcam.dll albo zajęta przez inny program).
    NoCam,
}

/// Ścieżka softcam.dll: kopia w Program Files, a gdy jej nie ma, plik obok deck.exe.
pub fn dll_path() -> PathBuf {
    let pf = crate::status::elevated_dir().join("softcam.dll");
    if pf.exists() { pf } else { crate::status::exe_dir().join("softcam.dll") }
}

fn destroy(g: &mut Option<Cam>) {
    if let Some(c) = g.take() {
        unsafe { (c.delete)(c.cam) };
    }
}

/// Zapewnia kamerę o danym rozmiarze (tworzy ją albo odtwarza przy zmianie rozmiaru).
fn ensure(g: &mut Option<Cam>, w: usize, h: usize) -> bool {
    if g.as_ref().is_some_and(|c| c.w == w && c.h == h) {
        return true;
    }
    destroy(g);
    if FAIL.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
        return false; // nie próbuj ładować DLL przy każdej klatce
    }
    let fail = |msg: String| {
        say(&msg);
        *FAIL.lock().unwrap() = Some(Instant::now());
        false
    };
    let path = dll_path();
    unsafe {
        let lib = match crate::cpusensor::load_dll(&path) {
            Ok(l) => l,
            Err(e) => return fail(format!("vcam: cannot load {}: {e}", path.display())),
        };
        let syms = (
            lib.get::<unsafe extern "C" fn(i32, i32, f32) -> *mut c_void>(b"scCreateCamera").map(|s| *s),
            lib.get::<unsafe extern "C" fn(*mut c_void, *const c_void)>(b"scSendFrame").map(|s| *s),
            lib.get::<unsafe extern "C" fn(*mut c_void)>(b"scDeleteCamera").map(|s| *s),
        );
        let (Ok(create), Ok(send), Ok(delete)) = syms else {
            return fail("vcam: softcam.dll lacks the required functions (scCreateCamera / scSendFrame / scDeleteCamera)".into());
        };
        let cam = create(w as i32, h as i32, 0.0); // 0 = bez własnego taktowania, klatka idzie od razu
        if cam.is_null() {
            return fail("vcam: scCreateCamera returned null (the camera is held by another program, e.g. a second copy of deck.exe?)".into());
        }
        say(&format!("vcam: camera created {w}x{h} ({})", path.display()));
        *g = Some(Cam { _lib: lib, cam, send, delete, w, h });
    }
    true
}

/// Zwalnia kamerę (urządzenie zostaje w systemie, ale przestaje nadawać).
pub fn close() {
    let mut g = CAM.lock().unwrap();
    if g.is_some() {
        destroy(&mut g);
        say("vcam: camera released");
    }
    *LAST.lock().unwrap() = None;
    *SPARE.lock().unwrap() = Vec::new();
    SEQ.fetch_add(1, Ordering::Relaxed);
}

/// Bufor poprzedniej klatki do ponownego użycia (gdy okno już jej nie trzyma): bez nowego przydziału
/// kilku MB pamięci przy każdej klatce (przy 30 kl./s to setki MB/s świeżo zerowanych stron).
static SPARE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// JPEG -> BGR w buforze `out`; zbyt duży nagłówek odpada przed przydzieleniem pamięci, panika dekodera nie wychodzi poza funkcję.
fn decode(data: &[u8], mut out: Vec<u8>) -> Option<(usize, usize, Vec<u8>)> {
    crate::status::catch(move || {
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGR).set_max_width(MAX_W).set_max_height(MAX_H);
        let mut dec = JpegDecoder::new_with_options(ZCursor::new(data), opts);
        dec.decode_headers().ok()?;
        let size = dec.output_buffer_size()?;
        let info = dec.info()?;
        out.resize(size, 0); // ten sam rozmiar co poprzednio: bez przydziału i bez zerowania
        dec.decode_into(&mut out).ok()?;
        Some((info.width as usize, info.height as usize, out))
    })
}

/// Dekoduje klatkę JPEG i wysyła ją do kamery.
pub fn push_jpeg(data: &[u8]) -> Push {
    let _one = DECODE.lock().unwrap_or_else(|e| e.into_inner());
    let spare = std::mem::take(&mut *SPARE.lock().unwrap());
    let Some((w, h, px)) = decode(data, spare) else { return Push::Bad };
    if w == 0 || h == 0 || w % 4 != 0 || w > MAX_W || h > MAX_H || px.len() != w * h * 3 {
        return Push::Bad;
    }
    {
        let mut g = CAM.lock().unwrap();
        if !ensure(&mut g, w, h) {
            return Push::NoCam;
        }
        let c = g.as_ref().unwrap();
        unsafe { (c.send)(c.cam, px.as_ptr() as *const c_void) };
    }
    let old = LAST.lock().unwrap().replace(Arc::new(Frame { w, h, bgr: px }));
    SEQ.fetch_add(1, Ordering::Relaxed);
    // poprzednia klatka wraca jako bufor na następną (chyba że okno właśnie ją rysuje: wtedy zwolni ją samo)
    if let Some(f) = old.and_then(|a| Arc::try_unwrap(a).ok()) {
        *SPARE.lock().unwrap() = f.bgr;
    }
    Push::Ok
}
