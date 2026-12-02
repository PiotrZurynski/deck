//! Przebieg instalacji i odinstalowania (wątek roboczy). Stan kroków jest we wspólnym `Progress`,
//! a okno dostaje WM_APP+1 po każdej zmianie.
use crate::logic::{self, *};
use crate::sys;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const WM_PROGRESS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum St {
    Pending,
    Running,
    Ok,
    Fail,
    Skip,
}

#[derive(Clone)]
pub struct Step {
    pub label: String,
    pub st: St,
    pub detail: String,
}

#[derive(Default, Clone)]
pub struct Progress {
    pub steps: Vec<Step>,
    pub finished: bool,
    /// Błąd, przez który instalacja się nie udała (np. nie da się zapisać deck.exe).
    pub fatal: Option<String>,
    /// Uwagi na stronę „Gotowe” (np. anulowana zgoda Windows).
    pub notes: Vec<String>,
}

impl Progress {
    fn new(labels: &[String]) -> Progress {
        Progress { steps: labels.iter().map(|l| Step { label: l.clone(), st: St::Pending, detail: String::new() }).collect(), ..Default::default() }
    }

    /// Postęp 0..1 (kroki zakończone + połowa trwającego).
    pub fn frac(&self) -> f32 {
        if self.finished {
            return 1.0;
        }
        let n = self.steps.len().max(1) as f32;
        let done = self.steps.iter().filter(|s| matches!(s.st, St::Ok | St::Fail | St::Skip)).count() as f32;
        let run = self.steps.iter().filter(|s| s.st == St::Running).count() as f32 * 0.5;
        (done + run) / n
    }

    pub fn any_fail(&self) -> bool {
        self.steps.iter().any(|s| s.st == St::Fail)
    }
}

pub type Shared = Arc<Mutex<Progress>>;

#[derive(Clone, Debug)]
pub struct Options {
    pub dir: PathBuf,
    pub vcam: bool,
    pub sensor: bool,
    pub autostart: bool,
    pub desktop: bool,
}

struct Ctx {
    sh: Shared,
    hwnd: isize,
}

impl Ctx {
    fn set(&self, i: usize, st: St, detail: &str) {
        if let Some(s) = self.sh.lock().unwrap().steps.get_mut(i) {
            s.st = st;
            s.detail = detail.to_string();
        }
        self.ping();
    }
    fn note(&self, n: impl Into<String>) {
        self.sh.lock().unwrap().notes.push(n.into());
    }
    fn ping(&self) {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_PROGRESS, WPARAM(0), LPARAM(0));
        }
    }
    fn finish(&self, fatal: Option<String>) {
        {
            let mut p = self.sh.lock().unwrap();
            p.fatal = fatal;
            p.finished = true;
        }
        self.ping();
    }
}

fn com_init() {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

// ---------- instalacja ----------

const I_CLOSE: usize = 0;
const I_FILES: usize = 1;
const I_LINKS: usize = 2;
const I_AUTO: usize = 3;
const I_UNINST: usize = 4;
const I_FW: usize = 5;
const I_VCAM: usize = 6;
const I_SENSOR: usize = 7;

/// Jeśli w instalatorze wybrano język, przekaż go Deckowi (tylko gdy Deck nie ma jeszcze ustawień).
fn seed_language() {
    let Some(code) = crate::i18n::chosen() else { return };
    let dir = sys::local_appdata().join(APP_NAME);
    let f = dir.join("settings.json");
    if f.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&f, format!("{{\"lang\":\"{code}\"}}"));
}

pub fn install_plan(o: &Options) -> Progress {
    Progress::new(&[
        tr!("Zamykam działający Deck", "Closing the running Deck").into(),
        tr!("Kopiuję pliki programu", "Copying program files").into(),
        if o.desktop { tr!("Skróty w menu Start i na pulpicie", "Start menu and desktop shortcuts").into() } else { tr!("Skrót w menu Start", "Start menu shortcut").into() },
        tr!("Uruchamianie z Windows", "Start with Windows").into(),
        tr!("Wpis w „Aplikacje zainstalowane”", "Entry in “Installed apps”").into(),
        tr!("Zapora Windows (tylko sieć lokalna, port 8443)", "Windows Firewall (local network only, port 8443)").into(),
        tr!("Kamera wirtualna Deck", "Deck virtual camera").into(),
        tr!("Temperatura CPU", "CPU temperature").into(),
    ])
}

pub fn run_install(o: Options, sh: Shared, hwnd: isize) {
    com_init();
    let c = Ctx { sh, hwnd };
    let dir = o.dir.clone();
    let exe = dir.join(DECK_EXE);

    c.set(I_CLOSE, St::Running, "");
    match sys::close_running(&dir) {
        0 => c.set(I_CLOSE, St::Skip, tr!("nie był uruchomiony", "was not running")),
        n => c.set(I_CLOSE, St::Ok, &trf!("zamknięto ({n})", "closed ({n})")),
    }

    c.set(I_FILES, St::Running, "");
    match sys::install_files(&dir) {
        Ok(w) if w.is_empty() => c.set(I_FILES, St::Ok, ""),
        Ok(w) => {
            c.set(I_FILES, St::Ok, &w.join("; "));
            for x in w {
                c.note(format!("{x}."));
            }
        }
        Err(e) => {
            c.set(I_FILES, St::Fail, "");
            for i in I_LINKS..=I_SENSOR {
                c.set(i, St::Skip, "");
            }
            c.finish(Some(e));
            return;
        }
    }

    seed_language();
    c.set(I_LINKS, St::Running, "");
    let icon = dir.join("deck.ico");
    let desc = tr!("Telefon jako pilot do komputera i kamera", "Your phone as a remote control and camera for your PC");
    let mut links_err = Vec::new();
    match sys::start_menu_lnk() {
        Some(l) => {
            if let Err(e) = sys::create_shortcut(&l, &exe, &dir, &icon, desc) {
                links_err.push(trf!("menu Start: {e}", "Start menu: {e}"));
            }
        }
        None => links_err.push(tr!("brak folderu menu Start", "no Start menu folder").into()),
    }
    if let Some(l) = sys::desktop_lnk() {
        if o.desktop {
            if let Err(e) = sys::create_shortcut(&l, &exe, &dir, &icon, desc) {
                links_err.push(trf!("pulpit: {e}", "desktop: {e}"));
            }
        } else {
            sys::remove_shortcut_if_ours(&l, &dir);
        }
    }
    if links_err.is_empty() { c.set(I_LINKS, St::Ok, "") } else { c.set(I_LINKS, St::Fail, &links_err.join("; ")) }

    c.set(I_AUTO, St::Running, "");
    if o.autostart {
        match sys::reg_set(RUN_KEY, &[(RUN_VALUE, RegVal::Str(run_command(&dir)))]) {
            Ok(()) => c.set(I_AUTO, St::Ok, tr!("Deck startuje schowany w zasobniku", "Deck starts hidden in the tray")),
            Err(e) => c.set(I_AUTO, St::Fail, &e),
        }
    } else {
        if sys::autostart_is_ours(&dir) {
            sys::reg_delete_value(RUN_KEY, RUN_VALUE);
        }
        c.set(I_AUTO, St::Skip, tr!("wyłączone", "off"));
    }

    c.set(I_UNINST, St::Running, "");
    let me_len = std::env::current_exe().and_then(std::fs::metadata).map(|m| m.len()).unwrap_or(0);
    let vals = uninstall_values(&dir, crate::payload::size_kb(me_len), &yyyymmdd(sys::now_secs()));
    match sys::reg_set(UNINSTALL_KEY, &vals) {
        Ok(()) => c.set(I_UNINST, St::Ok, ""),
        Err(e) => c.set(I_UNINST, St::Fail, &e),
    }

    // jedno okno UAC: zapora (zawsze) + kamera + czujnik
    let wait = tr!("czekam na zgodę Windows…", "waiting for Windows permission…");
    c.set(I_FW, St::Running, wait);
    if o.vcam {
        c.set(I_VCAM, St::Running, wait);
    } else {
        c.set(I_VCAM, St::Skip, tr!("wyłączona", "off"));
    }
    if o.sensor {
        c.set(I_SENSOR, St::Running, wait);
    } else {
        c.set(I_SENSOR, St::Skip, tr!("wyłączona", "off"));
    }
    let steps = elevated_steps(o.vcam, o.sensor);
    match sys::run_elevated(hwnd, &exe, &format!("--install-elevated {steps}")) {
        Ok(code) => {
            let res = |i: usize, bit: u32, on: bool, ok: &str| {
                if on {
                    if elev_failed(code, bit) { c.set(i, St::Fail, &trf!("błąd (kod {code})", "error (code {code})")) } else { c.set(i, St::Ok, ok) }
                }
            };
            res(I_FW, ELEV_FIREWALL, true, tr!("port 8443, tylko sieć lokalna", "port 8443, local network only"));
            res(I_VCAM, ELEV_VCAM, o.vcam, tr!("„Deck Virtual Camera”", "“Deck Virtual Camera”"));
            res(I_SENSOR, ELEV_SENSOR, o.sensor, "");
            if elev_failed(code, ELEV_FIREWALL) {
                c.note(tr!("Nie udało się dodać reguły zapory. Gdy Windows zapyta o dostęp do sieci, zezwól.", "Could not add the firewall rule. When Windows asks about network access, allow it."));
            }
            if o.vcam && elev_failed(code, ELEV_VCAM) {
                c.note(tr!("Kamera wirtualna się nie zainstalowała. Spróbuj później przyciskiem „Zainstaluj kamerę” w oknie Decka.", "The virtual camera did not install. Try again later with the “Install virtual camera” button in the Deck window."));
            }
            if o.sensor && elev_failed(code, ELEV_SENSOR) {
                c.note(if code & ELEV_NO_PAWNIO != 0 {
                    tr!("Brak sterownika PawnIO: zainstaluj go ze strony pawnio.eu, potem kliknij „Włącz temperaturę CPU” w oknie Decka.", "PawnIO driver missing: install it from pawnio.eu, then click “Enable CPU temperature” in the Deck window.")
                } else {
                    tr!("Temperatura CPU się nie włączyła. Spróbuj później przyciskiem „Włącz temperaturę CPU” w oknie Decka.", "CPU temperature did not turn on. Try again later with the “Enable CPU temperature” button in the Deck window.")
                });
            }
        }
        Err(cancelled) => {
            let why = if cancelled { tr!("anulowano zgodę Windows", "Windows permission cancelled") } else { tr!("nie udało się uruchomić", "could not start") };
            c.set(I_FW, St::Fail, why);
            if o.vcam {
                c.set(I_VCAM, St::Fail, why);
            }
            if o.sensor {
                c.set(I_SENSOR, St::Fail, why);
            }
            c.note(
                "Bez zgody Windows nie dodałem reguły zapory ani kamery/temperatury. Deck działa i tak; kamerę i temperaturę \
                 włączysz później w oknie Decka. Gdy Windows zapyta o dostęp do sieci, zezwól.",
            );
        }
    }
    c.finish(None);
}

/// Tylko część plikowa (`--dry-run --dir`): bez rejestru, skrótów i UAC.
pub fn dry_run(dir: &std::path::Path) -> Result<Vec<String>, String> {
    sys::install_files(dir)
}

// ---------- odinstalowanie ----------

const U_CLOSE: usize = 0;
const U_ELEV: usize = 1;
const U_LINKS: usize = 2;
const U_UNINST: usize = 3;
const U_FILES: usize = 4;
const U_DATA: usize = 5;

pub fn uninstall_plan() -> Progress {
    Progress::new(&[
        tr!("Zamykam Decka", "Closing Deck").into(),
        tr!("Kamera, czujnik CPU i zapora", "Camera, CPU sensor and firewall").into(),
        tr!("Skróty i autostart", "Shortcuts and autostart").into(),
        tr!("Wpis w „Aplikacje zainstalowane”", "Entry in “Installed apps”").into(),
        tr!("Pliki programu", "Program files").into(),
        tr!("Ustawienia i sparowane telefony", "Settings and paired phones").into(),
    ])
}

pub fn run_uninstall(dir: PathBuf, remove_data: bool, sh: Shared, hwnd: isize) {
    com_init();
    let c = Ctx { sh, hwnd };
    let exe = dir.join(DECK_EXE);

    c.set(U_CLOSE, St::Running, "");
    match sys::close_running(&dir) {
        0 => c.set(U_CLOSE, St::Skip, tr!("nie był uruchomiony", "was not running")),
        n => c.set(U_CLOSE, St::Ok, &trf!("zamknięto ({n})", "closed ({n})")),
    }

    c.set(U_ELEV, St::Running, tr!("czekam na zgodę Windows…", "waiting for Windows permission…"));
    if !exe.exists() {
        c.set(U_ELEV, St::Skip, tr!("brak deck.exe", "deck.exe not found"));
    } else {
        match sys::run_elevated(hwnd, &exe, "--uninstall-elevated") {
            Ok(code) if code & ELEV_FILES != 0 && code & !ELEV_FILES == 0 => {
                c.set(U_ELEV, St::Ok, tr!("część plików zniknie po restarcie", "some files will go after a restart"));
                c.note(tr!("Część plików w Program Files była w użyciu — zniknie po ponownym uruchomieniu komputera.", "Some files in Program Files were in use — they will disappear after the computer restarts."));
            }
            Ok(0) => c.set(U_ELEV, St::Ok, ""),
            Ok(code) => c.set(U_ELEV, St::Fail, &trf!("błąd (kod {code})", "error (code {code})")),
            Err(cancelled) => {
                c.set(U_ELEV, St::Fail, if cancelled { tr!("anulowano zgodę Windows", "Windows permission cancelled") } else { tr!("nie udało się uruchomić", "could not start") });
                c.note(
                    tr!("Bez zgody Windows zostały: kamera wirtualna, czujnik temperatury i reguła zapory „Deck”. Uruchom odinstalowanie jeszcze raz, żeby je usunąć.", "Without Windows permission these stay: the virtual camera, the temperature sensor and the “Deck” firewall rule. Run the uninstaller again to remove them."),
                );
            }
        }
    }

    c.set(U_LINKS, St::Running, "");
    for l in [sys::start_menu_lnk(), sys::desktop_lnk()].into_iter().flatten() {
        sys::remove_shortcut_if_ours(&l, &dir);
    }
    if sys::autostart_is_ours(&dir) {
        sys::reg_delete_value(RUN_KEY, RUN_VALUE);
    }
    c.set(U_LINKS, St::Ok, "");

    c.set(U_UNINST, St::Running, "");
    // wpis usuwamy tylko, gdy wskazuje na ten folder (inna instalacja zostaje)
    let ours = sys::reg_get_str(UNINSTALL_KEY, "InstallLocation").is_none_or(|l| same_path(std::path::Path::new(&l), &dir));
    if ours {
        sys::reg_delete_tree(UNINSTALL_KEY);
    }
    c.set(U_UNINST, St::Ok, "");

    c.set(U_FILES, St::Running, "");
    let left = remove_files(&dir);
    if left.is_empty() { c.set(U_FILES, St::Ok, "") } else { c.set(U_FILES, St::Fail, &trf!("w użyciu: {}", "in use: {}", left.join(", "))) }

    if remove_data {
        c.set(U_DATA, St::Running, "");
        let la = sys::local_appdata();
        let data = la.join(APP_NAME);
        if !is_data_dir(&data, &la) || !data.exists() {
            c.set(U_DATA, St::Skip, tr!("brak", "none"));
        } else {
            match std::fs::remove_dir_all(&data) {
                Ok(()) => c.set(U_DATA, St::Ok, ""),
                Err(e) => c.set(U_DATA, St::Fail, &e.to_string()),
            }
        }
    } else {
        c.set(U_DATA, St::Skip, tr!("zostają (%LOCALAPPDATA%\\Deck)", "kept (%LOCALAPPDATA%\\Deck)"));
    }
    c.finish(None);
}

/// Pliki programu + samousunięcie uninstall.exe i pustego folderu (gdy ten exe leży w `dir`).
/// Tylko w folderze, który przeszedł `safe_program_dir`. Zwraca pliki, których nie usunięto.
pub fn remove_files(dir: &std::path::Path) -> Vec<String> {
    if !logic::safe_program_dir(dir, &sys::protected_dirs()) {
        return vec![trf!("folder {} pominięty (zabezpieczenie)", "folder {} skipped (safety check)", dir.display())];
    }
    let left = sys::remove_program_files(dir);
    let me = std::env::current_exe().unwrap_or_default();
    if me.parent().is_some_and(|p| same_path(p, dir)) {
        if !logic::cmd_safe(dir) {
            return [left, vec![logic::UNINSTALLER.to_string()]].concat();
        }
        *SELF_DELETE.lock().unwrap() = Some(dir.to_path_buf()); // przy wyjściu z programu
    } else {
        let _ = std::fs::remove_dir(dir); // tylko pusty
    }
    left
}

static SELF_DELETE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Wołane tuż przed końcem procesu: cmd.exe usunie uninstall.exe i pusty folder, gdy ten proces się zakończy.
pub fn self_delete_on_exit() {
    if let Some(d) = SELF_DELETE.lock().unwrap().take() {
        sys::schedule_self_delete(&d);
    }
}
