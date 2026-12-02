//! Windows-specific bits: media keys, now-playing (SMTC), CPU/RAM/GPU stats.
use serde::Serialize;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager as Mgr,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlayStatus,
};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eCapture, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{Interface, PWSTR};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

// ---------- media keys ----------

pub fn press(name: &str) -> bool {
    let vk = match name {
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "next" => VK_MEDIA_NEXT_TRACK,
        "prev" => VK_MEDIA_PREV_TRACK,
        "volup" => VK_VOLUME_UP,
        "voldown" => VK_VOLUME_DOWN,
        "mute" => VK_VOLUME_MUTE,
        _ => return false,
    };
    let mk = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    let inputs = [mk(KEYBD_EVENT_FLAGS(0)), mk(KEYEVENTF_KEYUP)];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 2 }
}

// ---------- now playing ----------

#[derive(Serialize, Clone, Default, PartialEq)]
pub struct Now {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Playback position (ms) at the moment of sampling, and track length (ms).
    pub pos: u64,
    pub dur: u64,
}

pub fn init_winrt() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}

/// Menedżer sesji multimediów (SMTC) trzymany przez sampler: pobierany raz, a odnawiany dopiero
/// po ok. minucie bez odczytu (np. gdy nic nie gra albo menedżer przestał działać).
#[derive(Default)]
pub struct Media {
    mgr: Option<Mgr>,
    misses: u32,
}

/// Aktualny utwór.
pub fn now_playing(media: &mut Media) -> Now {
    if media.mgr.is_none() {
        media.mgr = Mgr::RequestAsync().ok().and_then(|op| op.join().ok());
    }
    let Some(m) = media.mgr.as_ref() else { return Now::default() };
    fn inner(mgr: &Mgr) -> Option<Now> {
        let s = mgr.GetCurrentSession().ok()?;
        let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let playing = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == PlayStatus::Playing;
        // Timeline: Position is valid as of LastUpdatedTime, so advance it while playing.
        let (mut pos, mut dur) = (0u64, 0u64);
        if let Ok(tl) = s.GetTimelineProperties() {
            let ms = |t: i64| (t.max(0) / 10_000) as u64; // 100 ns ticks -> ms
            dur = tl.EndTime().map(|t| ms(t.Duration)).unwrap_or(0);
            pos = tl.Position().map(|t| ms(t.Duration)).unwrap_or(0);
            if playing {
                if let (Ok(upd), Ok(since)) =
                    (tl.LastUpdatedTime(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH))
                {
                    const UNIX_TO_FILETIME: i64 = 116_444_736_000_000_000; // 1601 -> 1970 in 100 ns
                    let now_ft = (since.as_nanos() / 100) as i64 + UNIX_TO_FILETIME;
                    pos += ms(now_ft - upd.UniversalTime);
                }
            }
            if dur > 0 {
                pos = pos.min(dur);
            }
        }
        Some(Now {
            title: p.Title().ok()?.to_string(),
            artist: p.Artist().ok()?.to_string(),
            playing,
            pos,
            dur,
        })
    }
    match inner(m) {
        Some(n) => {
            media.misses = 0;
            n
        }
        None => {
            media.misses += 1;
            if media.misses >= 30 {
                media.mgr = None;
                media.misses = 0;
            }
            Now::default()
        }
    }
}

// ---------- per-app volume (Windows Core Audio sessions) ----------

#[derive(Serialize, Clone, PartialEq)]
pub struct AppVol {
    pub name: String,
    pub vol: u32,
    pub muted: bool,
    /// Whether the app currently has an audio session (e.g. Spotify is running and has played something).
    pub active: bool,
}

thread_local! { static COM_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn com_init() {
    COM_READY.with(|c| {
        // tylko udane wywołanie (S_OK / S_FALSE) zapamiętujemy; po błędzie spróbujemy przy następnym użyciu
        if !c.get() && unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok() {
            c.set(true);
        }
    });
}

fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        let path = String::from_utf16_lossy(&buf[..n as usize]);
        std::path::Path::new(&path).file_stem()?.to_str().map(String::from)
    }
}

/// Call `f` for every audio session on the default output device.
fn each_session(mut f: impl FnMut(&str, &ISimpleAudioVolume)) -> windows::core::Result<()> {
    com_init();
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
        let list = mgr.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let ctl = list.GetSession(i)?;
            let c2: IAudioSessionControl2 = ctl.cast()?;
            let pid = c2.GetProcessId()?;
            if pid == 0 {
                continue; // system sounds
            }
            let Some(name) = process_name(pid) else { continue };
            let vol: ISimpleAudioVolume = ctl.cast()?;
            f(&name, &vol);
        }
    }
    Ok(())
}

/// Volume state of the configured target apps (always one entry per target, in the configured order;
/// several audio sessions of one app are merged).
pub fn apps(targets: &[String]) -> Vec<AppVol> {
    let mut out: Vec<AppVol> =
        targets.iter().map(|t| AppVol { name: t.clone(), vol: 0, muted: false, active: false }).collect();
    let _ = each_session(|name, v| unsafe {
        let Some(a) = out.iter_mut().find(|a| a.name.eq_ignore_ascii_case(name)) else { return };
        let vol = (v.GetMasterVolume().unwrap_or(0.0) * 100.0).round() as u32;
        let muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        if a.active {
            a.vol = a.vol.max(vol);
            a.muted &= muted;
        } else {
            a.vol = vol;
            a.muted = muted;
            a.active = true;
        }
    });
    out
}

// ---------- microphone mute (default capture device) ----------

fn with_mic<R>(f: impl FnOnce(&IAudioEndpointVolume) -> Option<R>) -> Option<R> {
    com_init();
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = en.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?;
        let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        f(&ep)
    }
}

pub fn mic_muted() -> Option<bool> {
    with_mic(|e| unsafe { e.GetMute().ok().map(|b| b.as_bool()) })
}

/// Toggle the default microphone's mute; returns the new state.
pub fn mic_toggle() -> Option<bool> {
    with_mic(|e| unsafe {
        let now = e.GetMute().ok()?.as_bool();
        e.SetMute(!now, std::ptr::null()).ok()?;
        Some(!now)
    })
}

/// action: "up" | "down" (2% steps up to 20%, 5% above) | "mute" (toggle). Returns the app's new state.
pub fn adjust_app(app: &str, action: &str) -> Option<AppVol> {
    let mut result = None;
    let _ = each_session(|name, v| unsafe {
        if !name.eq_ignore_ascii_case(app) {
            return;
        }
        // Work in whole percent: fine steps (2) up to 20%, coarser (5) above.
        let cur = (v.GetMasterVolume().unwrap_or(0.0) * 100.0).round() as i32;
        let mut muted = v.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        let mut new = cur;
        match action {
            "up" => new = (cur + if cur < 20 { 2 } else { 5 }).min(100),
            "down" => new = if cur > 20 { (cur - 5).max(20) } else { (cur - 2).max(0) },
            "mute" => muted = !muted,
            _ => return,
        }
        let _ = v.SetMasterVolume(new as f32 / 100.0, std::ptr::null());
        let _ = v.SetMute(muted, std::ptr::null());
        result = Some(AppVol { name: app.to_string(), vol: new as u32, muted, active: true });
    });
    result
}

// ---------- stats ----------

#[derive(Serialize, Clone, Default, PartialEq)]
pub struct Stats {
    pub cpu: u32,
    pub ram: u32,
    pub cpu_temp: Option<u32>,
    pub gpu: Option<u32>,
    pub gpu_temp: Option<u32>,
}

#[repr(C)]
struct NvUtil {
    gpu: u32,
    memory: u32,
}

struct Nvml {
    _lib: libloading::Library,
    dev: *mut c_void,
    util: unsafe extern "C" fn(*mut c_void, *mut NvUtil) -> i32,
    temp: unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32,
}

impl Nvml {
    fn load() -> Option<Nvml> {
        unsafe {
            // tylko z System32 (tam instaluje go sterownik) albo pełną ścieżką do starego folderu NVSMI
            use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library as WinLib};
            let nvsmi = crate::status::program_files().join(r"NVIDIA Corporation\NVSMI\nvml.dll");
            let lib: libloading::Library = WinLib::load_with_flags("nvml.dll", LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map(Into::into)
                .or_else(|_| crate::cpusensor::load_dll(&nvsmi))
                .ok()?;
            let init: libloading::Symbol<unsafe extern "C" fn() -> i32> = lib.get(b"nvmlInit_v2\0").ok()?;
            let get: libloading::Symbol<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32> =
                lib.get(b"nvmlDeviceGetHandleByIndex_v2\0").ok()?;
            let util = *lib
                .get::<unsafe extern "C" fn(*mut c_void, *mut NvUtil) -> i32>(b"nvmlDeviceGetUtilizationRates\0")
                .ok()?;
            let temp = *lib
                .get::<unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32>(b"nvmlDeviceGetTemperature\0")
                .ok()?;
            if init() != 0 {
                return None;
            }
            let mut dev = std::ptr::null_mut();
            if get(0, &mut dev) != 0 {
                return None;
            }
            Some(Nvml { _lib: lib, dev, util, temp })
        }
    }

    fn read(&self) -> (Option<u32>, Option<u32>) {
        unsafe {
            let mut u = NvUtil { gpu: 0, memory: 0 };
            let mut t = 0u32;
            let gu = ((self.util)(self.dev, &mut u) == 0).then_some(u.gpu);
            let gt = ((self.temp)(self.dev, 0, &mut t) == 0).then_some(t);
            (gu, gt)
        }
    }
}

pub struct Sampler {
    prev: Option<(u64, u64, u64)>,
    nvml: Option<Nvml>,
    lhm_skip: u32,
    /// Menedżer sesji multimediów (SMTC), żeby nie pytać o niego co 2 s.
    pub media: Media,
}

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

impl Sampler {
    pub fn new() -> Self {
        Sampler { prev: None, nvml: Nvml::load(), lhm_skip: 0, media: Media::default() }
    }

    pub fn sample(&mut self) -> Stats {
        let mut s = Stats::default();

        // CPU load from system times
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)) }.is_ok() {
            let cur = (ft(i), ft(k), ft(u));
            if let Some(p) = self.prev {
                let idle = cur.0.saturating_sub(p.0);
                let total = (cur.1.saturating_sub(p.1)) + (cur.2.saturating_sub(p.2)); // kernel includes idle
                if total > 0 {
                    s.cpu = (100 - (idle * 100 / total).min(100)) as u32;
                }
            }
            self.prev = Some(cur);
        }

        // RAM
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            s.ram = m.dwMemoryLoad;
        }

        // GPU via NVML
        if let Some(n) = &self.nvml {
            let (g, t) = n.read();
            s.gpu = g;
            s.gpu_temp = t;
        }

        // Temperatura CPU z własnego czujnika (deck.exe --sensor przez PawnIO); LibreHardwareMonitor tylko jako zapas
        if let Some(t) = crate::cpusensor::read_file() {
            s.cpu_temp = Some(t);
        } else if self.lhm_skip > 0 {
            self.lhm_skip -= 1;
        } else {
            match lhm() {
                Some((ct, gt, gl)) => {
                    s.cpu_temp = ct;
                    s.gpu_temp = s.gpu_temp.or(gt);
                    s.gpu = s.gpu.or(gl);
                }
                None => self.lhm_skip = 10, // not running: retry every ~20 s
            }
        }
        s
    }
}

/// Query LibreHardwareMonitor's remote web server (http://127.0.0.1:8085/data.json).
fn lhm() -> Option<(Option<u32>, Option<u32>, Option<u32>)> {
    match lhm_fetch() {
        Ok(r) => Some(r),
        Err(e) => {
            // Log only when the reason changes (this is retried every ~20 s while LHM is unavailable).
            static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
            let mut last = LAST.lock().unwrap();
            if *last != e {
                crate::status::say(&format!("LibreHardwareMonitor unavailable: {e}"));
                *last = e;
            }
            None
        }
    }
}

type Temps = (Option<u32>, Option<u32>, Option<u32>);
/// Największa akceptowana odpowiedź LibreHardwareMonitor.
const LHM_MAX: usize = 4 * 1024 * 1024;

fn lhm_fetch() -> Result<Temps, String> {
    let addr = "127.0.0.1:8085".parse().map_err(|e| format!("adres: {e}"))?;
    let mut c = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).map_err(|e| format!("connection: {e}"))?;
    c.set_read_timeout(Some(Duration::from_millis(1500))).map_err(|e| e.to_string())?;
    c.write_all(b"GET /data.json HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").map_err(|e| format!("write: {e}"))?;

    // The server may keep the connection open, so read exactly Content-Length bytes (not until EOF).
    let mut buf = Vec::with_capacity(128 * 1024);
    let mut chunk = [0u8; 16 * 1024];
    let (head_end, want) = loop {
        let n = c.read(&mut chunk).map_err(|e| format!("reading headers: {e}"))?;
        if n == 0 {
            return Err("connection closed before the end of the headers".into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
            let len = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .ok_or("missing Content-Length")?;
            if len > LHM_MAX {
                return Err(format!("response too large ({len} B)"));
            }
            break (p + 4, len);
        }
        if buf.len() > 64 * 1024 {
            return Err("headers too long".into());
        }
    };
    while buf.len() < head_end + want && buf.len() <= head_end + LHM_MAX {
        let n = c.read(&mut chunk).map_err(|e| format!("reading body: {e}"))?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let end = buf.len().min(head_end + want);
    let v: serde_json::Value =
        serde_json::from_slice(&buf[head_end..end]).map_err(|e| format!("JSON: {e}"))?;

    let (mut ct, mut gt, mut gl) = (None, None, None);
    walk(&v, &mut ct, &mut gt, &mut gl);
    Ok((ct, gt, gl))
}

fn num(val: &str) -> Option<u32> {
    let t: String = val.chars().take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.').collect();
    t.replace(',', ".").parse::<f32>().ok().map(|f| f.round() as u32)
}

fn walk(n: &serde_json::Value, ct: &mut Option<u32>, gt: &mut Option<u32>, gl: &mut Option<u32>) {
    let text = n.get("Text").and_then(|t| t.as_str()).unwrap_or("");
    let val = n.get("Value").and_then(|t| t.as_str()).unwrap_or("");
    if val.contains("°C") {
        match text {
            "CPU Package" | "Core (Tctl/Tdie)" | "Core Max" | "Tdie" if ct.is_none() => *ct = num(val),
            "GPU Core" if gt.is_none() => *gt = num(val),
            _ => {}
        }
    } else if val.contains('%') && text == "GPU Core" && gl.is_none() {
        *gl = num(val);
    }
    if let Some(ch) = n.get("Children").and_then(|c| c.as_array()) {
        for c in ch {
            walk(c, ct, gt, gl);
        }
    }
}
