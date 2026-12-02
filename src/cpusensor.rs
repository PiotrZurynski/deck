//! Temperatura CPU bez LibreHardwareMonitor: sterownik PawnIO (podpisany, open source; ten sam, którego używa LHM)
//! + jego moduły IntelMSR / AMDFamily17 (LGPL-2.1, dołączone w src/pawnio/).
//!
//! Sterownik wpuszcza tylko administratora, więc odczyt robi osobny proces `deck-sensor.exe --sensor`
//! (kopia deck.exe w %ProgramFiles%\Deck, żeby proces z uprawnieniami administratora nigdy nie startował
//! z folderu, do którego może pisać zwykły użytkownik), uruchamiany przez zadanie Harmonogramu
//! z najwyższymi uprawnieniami (jednorazowa zgoda UAC przy `--setup-sensor`).
//! Czujnik co 2 s zapisuje `%ProgramData%\Deck\sensor.json` (zapis: administratorzy, odczyt: wszyscy);
//! główny Deck (bez uprawnień administratora) tylko go czyta.
use crate::status::{elevated_dir, is_test, program_files, shared_dir, system32, task_name, write_atomic};
use libloading::{Library, Symbol};
use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Strona projektu PawnIO (instalator sterownika), otwierana z okna, gdy go brak.
pub const PAWNIO_URL: &str = "https://pawnio.eu";

fn pawnio_dll() -> PathBuf {
    program_files().join("PawnIO").join("PawnIOLib.dll")
}

pub fn pawnio_installed() -> bool {
    pawnio_dll().exists()
}

/// Plik z odczytem czujnika (osobny dla instancji testowej).
pub fn sensor_file() -> PathBuf {
    shared_dir().join(if is_test() { "sensor-test.json" } else { "sensor.json" })
}

/// Kopia exe, którą uruchamia zadanie Harmonogramu.
fn sensor_exe() -> PathBuf {
    elevated_dir().join(if is_test() { "deck-sensor-test.exe" } else { "deck-sensor.exe" })
}

struct Pawn {
    _lib: Library,
    h: *mut c_void,
    exec: unsafe extern "system" fn(*mut c_void, *const c_char, *const u64, usize, *mut u64, usize, *mut usize) -> i32,
}

/// Ładuje DLL pełną ścieżką; zależności tylko z jej folderu i z System32.
pub fn load_dll(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};
    unsafe { libloading::os::windows::Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).map(Library::from) }
}

impl Pawn {
    fn open(blob: &[u8]) -> Result<Pawn, String> {
        unsafe {
            let lib = load_dll(&pawnio_dll()).map_err(|e| format!("PawnIO missing: {e}"))?;
            let open: Symbol<unsafe extern "system" fn(*mut *mut c_void) -> i32> = lib.get(b"pawnio_open").map_err(|e| e.to_string())?;
            let load: Symbol<unsafe extern "system" fn(*mut c_void, *const u8, usize) -> i32> = lib.get(b"pawnio_load").map_err(|e| e.to_string())?;
            let exec: Symbol<unsafe extern "system" fn(*mut c_void, *const c_char, *const u64, usize, *mut u64, usize, *mut usize) -> i32> =
                lib.get(b"pawnio_execute").map_err(|e| e.to_string())?;
            let exec = *exec;
            let mut h = std::ptr::null_mut();
            let hr = open(&mut h);
            if hr != 0 {
                return Err(format!("pawnio_open: {hr:#x} (administrator rights needed)"));
            }
            let hr = load(h, blob.as_ptr(), blob.len());
            if hr != 0 {
                return Err(format!("pawnio_load: {hr:#x}"));
            }
            Ok(Pawn { _lib: lib, h, exec })
        }
    }

    fn call(&self, name: &CStr, arg: u64) -> Option<u64> {
        let (mut out, mut n) = (0u64, 0usize);
        let hr = unsafe { (self.exec)(self.h, name.as_ptr(), &arg, 1, &mut out, 1, &mut n) };
        (hr == 0).then_some(out)
    }
}

enum Cpu {
    /// temperatura pakietu = TjMax − odczyt z IA32_PACKAGE_THERM_STATUS
    Intel { pawn: Pawn, tjmax: u64 },
    /// Zen: rejestr SMN THM_TCON_CUR_TMP
    Amd { pawn: Pawn },
}

fn vendor() -> String {
    let r = std::arch::x86_64::__cpuid(0);
    let b: Vec<u8> = [r.ebx, r.edx, r.ecx].iter().flat_map(|v| v.to_le_bytes()).collect();
    String::from_utf8_lossy(&b).into_owned()
}

fn open_cpu() -> Result<Cpu, String> {
    let v = vendor();
    if v == "GenuineIntel" {
        let pawn = Pawn::open(include_bytes!("pawnio/IntelMSR.bin"))?;
        let tt = pawn.call(c"ioctl_read_msr", 0x1A2).ok_or("reading TjMax failed")?;
        let tj = (tt >> 16) & 0xff;
        Ok(Cpu::Intel { pawn, tjmax: if tj == 0 { 100 } else { tj } })
    } else if v == "AuthenticAMD" {
        Ok(Cpu::Amd { pawn: Pawn::open(include_bytes!("pawnio/AMDFamily17.bin"))? })
    } else {
        Err(format!("unsupported processor: {v}"))
    }
}

fn read_temp(cpu: &Cpu) -> Option<f32> {
    match cpu {
        Cpu::Intel { pawn, tjmax } => {
            let v = pawn.call(c"ioctl_read_msr", 0x1B1)?;
            if v & (1 << 31) == 0 {
                return None; // odczyt nieważny
            }
            Some((*tjmax as i64 - ((v >> 16) & 0x7f) as i64) as f32)
        }
        Cpu::Amd { pawn } => {
            let v = pawn.call(c"ioctl_read_smn", 0x0005_9800)?;
            let mut t = ((v >> 21) & 0x7ff) as f32 / 8.0;
            if v & (1 << 19) != 0 {
                t -= 49.0; // zakres przesunięty (niektóre Ryzeny)
            }
            Some(t)
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Czy główny Deck działa (jego blokada pojedynczej instancji istnieje).
fn main_alive() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name = wide(crate::status::main_mutex());
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, windows::core::PCWSTR(name.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

fn write_error(e: &str) {
    let _ = write_atomic(&sensor_file(), serde_json::json!({ "error": e, "t": crate::status::now_secs() }).to_string().as_bytes());
}

/// Tryb `--sensor`: co 2 s zapisuje temperaturę do sensor.json; kończy się, gdy główny Deck nie działa od ~6 s
/// (żeby nie blokować podmiany pliku przy aktualizacji). Nie pisze nic do folderu danych użytkownika.
pub fn sensor_main() {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    let name = wide(crate::status::sensor_mutex());
    unsafe {
        let _ = CreateMutexW(None, true, windows::core::PCWSTR(name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return; // czujnik już działa
        }
    }
    let cpu = match open_cpu() {
        Ok(c) => c,
        Err(e) => {
            write_error(&e);
            return;
        }
    };
    let mut gone = 0;
    loop {
        if let Some(t) = read_temp(&cpu) {
            let json = serde_json::json!({ "cpu_temp": t.round() as i32, "t": crate::status::now_secs() }).to_string();
            let _ = write_atomic(&sensor_file(), json.as_bytes());
        }
        gone = if main_alive() { 0 } else { gone + 1 };
        if gone > 2 {
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn read_json() -> Option<serde_json::Value> {
    let t = std::fs::read_to_string(sensor_file()).ok()?;
    serde_json::from_str(&t).ok()
}

/// Temperatura z czujnika, jeśli świeża (≤ 10 s). Wołane przez sampler głównego Decka.
pub fn read_file() -> Option<u32> {
    let v = read_json()?;
    let age = crate::status::now_secs().saturating_sub(v.get("t")?.as_u64()?);
    if age > 10 {
        return None;
    }
    v.get("cpu_temp")?.as_i64().filter(|x| (0..=125).contains(x)).map(|x| x as u32)
}

/// Błąd zgłoszony przez czujnik albo konfigurację (np. brak PawnIO), do pokazania w oknie.
pub fn sensor_error() -> Option<String> {
    read_json()?.get("error")?.as_str().map(String::from)
}

fn run(exe: &str, args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(system32().join(exe)).args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

pub fn task_exists() -> bool {
    run("schtasks.exe", &["/query", "/tn", task_name()])
}

/// Uruchamia czujnik przez zadanie Harmonogramu (bez okna UAC; zadanie ma najwyższe uprawnienia).
pub fn start_task() -> bool {
    run("schtasks.exe", &["/run", "/tn", task_name()])
}

// ---------- konfiguracja (z uprawnieniami administratora) ----------

/// Kody wyjścia `--setup-sensor` (okno pokazuje je jako komunikat).
pub const SETUP_OK: i32 = 0;
pub const SETUP_NO_PAWNIO: i32 = 10;
pub const SETUP_COPY: i32 = 11;
pub const SETUP_TASK: i32 = 12;
pub const SETUP_PATH: i32 = 13;

/// Dziennik konfiguracji w %ProgramData%\Deck (proces administratora nie pisze do folderu użytkownika).
fn setup_log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(shared_dir().join("setup.log")) {
        let _ = writeln!(f, "[{}] {msg}", crate::status::now_secs());
    }
}

fn is_reparse(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 0x400 != 0)
}

/// %ProgramData%\Deck: właściciel Administratorzy, pełny dostęp SYSTEM + Administratorzy, Użytkownicy tylko odczyt.
/// (ProgramData pozwala zwykłym użytkownikom tworzyć foldery, więc uprawnienia ustawiamy zawsze od nowa.)
pub fn prepare_shared_dir() -> bool {
    let d = shared_dir();
    if is_reparse(&d) {
        let _ = std::fs::remove_dir(&d); // dowiązanie podstawione zamiast folderu
    }
    if std::fs::create_dir_all(&d).is_err() || is_reparse(&d) {
        return false;
    }
    let ds = d.display().to_string();
    let a = run("icacls.exe", &[&ds, "/setowner", "*S-1-5-32-544", "/T", "/C", "/Q"]);
    let b = run(
        "icacls.exe",
        &[&ds, "/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/T", "/C", "/Q"],
    );
    a && b
}

/// %ProgramFiles%\Deck (dziedziczy uprawnienia Program Files: zapis tylko administrator).
pub fn prepare_elevated_dir() -> Option<PathBuf> {
    let d = elevated_dir();
    let pf = program_files();
    if !d.starts_with(&pf) || is_reparse(&d) {
        return None;
    }
    std::fs::create_dir_all(&d).ok()?;
    // po utworzeniu: prawdziwa ścieżka nadal musi leżeć w Program Files
    let (real, pf_real) = (std::fs::canonicalize(&d).ok()?, std::fs::canonicalize(&pf).ok()?);
    real.starts_with(pf_real).then_some(d)
}

/// Kopiuje plik, ponawiając przez kilka sekund (cel może być chwilowo zablokowany przez działający proces).
pub fn copy_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut last = Ok(0);
    for _ in 0..20 {
        last = std::fs::copy(src, dst);
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    last.map(|_| ())
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn task_xml(exe: &Path) -> String {
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(d), Ok(u)) if !d.is_empty() => format!("{d}\\{u}"),
        (_, Ok(u)) => u,
        _ => String::new(),
    };
    let user = xml_esc(&user);
    let args = if is_test() { "--sensor --test" } else { "--sensor" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Deck: czujnik temperatury CPU (PawnIO)</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>{args}</Arguments></Exec></Actions>
</Task>
"#,
        xml_esc(&exe.display().to_string())
    )
}

/// Tryb `--setup-sensor` (uruchamiany z okna przez UAC): kopia exe do %ProgramFiles%\Deck, folder
/// %ProgramData%\Deck z uprawnieniami, zadanie Harmonogramu wskazujące tylko na tę kopię, start.
/// PawnIO nie jest instalowany stąd (brak = błąd i przycisk w oknie do strony PawnIO). Zwraca kod wyjścia.
pub fn setup() -> i32 {
    let shared_ok = prepare_shared_dir();
    if !pawnio_installed() {
        write_error("PawnIO driver missing");
        setup_log("PawnIO missing");
        return SETUP_NO_PAWNIO;
    }
    let Some(dir) = prepare_elevated_dir() else {
        setup_log("refused: the target folder is not inside Program Files");
        return SETUP_PATH;
    };
    let dst = sensor_exe();
    if !dst.starts_with(&dir) {
        setup_log("refused: sensor path outside Program Files");
        return SETUP_PATH;
    }
    let src = std::env::current_exe().unwrap_or_default();
    if src != dst {
        // działający czujnik blokuje plik: zatrzymaj zadanie i ponawiaj kopiowanie
        run("schtasks.exe", &["/end", "/tn", task_name()]);
        if let Err(e) = copy_retry(&src, &dst) {
            setup_log(&format!("copying {} -> {}: {e}", src.display(), dst.display()));
            return SETUP_COPY;
        }
    }
    // definicja zadania w XML (UTF-16 z BOM) w katalogu tymczasowym tego procesu
    let xml = task_xml(&dst);
    let tmp = std::env::temp_dir().join(format!("deck-task-{}.xml", std::process::id()));
    let bytes: Vec<u8> = [0xFEFFu16].into_iter().chain(xml.encode_utf16()).flat_map(|c| c.to_le_bytes()).collect();
    let ok = std::fs::write(&tmp, bytes).is_ok() && run("schtasks.exe", &["/create", "/tn", task_name(), "/xml", &tmp.display().to_string(), "/f"]);
    let _ = std::fs::remove_file(&tmp);
    setup_log(&format!("task {}: {} (sensor data folder: {})", task_name(), if ok { "created" } else { "error" }, if shared_ok { "ok" } else { "permission error" }));
    if !ok {
        return SETUP_TASK;
    }
    start_task();
    SETUP_OK
}

// ---------- kamera wirtualna (z uprawnieniami administratora) ----------

pub const VCAM_OK: i32 = 0;
pub const VCAM_NO_DLL: i32 = 20;
pub const VCAM_COPY: i32 = 21;
pub const VCAM_REG: i32 = 22;

/// Biblioteki C++ (Visual C++ 2015–2022), których potrzebuje softcam.dll. Instalator kładzie je obok
/// softcam.dll (wdrożenie „app-local”), a `install_vcam` kopiuje je razem z nią do Program Files.
pub const VCAM_DEPS: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// Tryb `--install-vcam`: kopiuje softcam.dll z folderu exe do %ProgramFiles%\Deck i rejestruje ją stamtąd.
pub fn install_vcam() -> i32 {
    let src = crate::status::exe_dir().join("softcam.dll");
    let _ = prepare_shared_dir();
    let Some(dir) = prepare_elevated_dir() else {
        setup_log("camera: refused, the target folder is not inside Program Files");
        return SETUP_PATH;
    };
    // biblioteki C++ obok softcam.dll (gdy są obok exe; zablokowane przez inny program = zostaje poprzednia kopia)
    for dep in VCAM_DEPS {
        let (s, d) = (crate::status::exe_dir().join(dep), dir.join(dep));
        if s.exists() && s != d {
            if let Err(e) = copy_retry(&s, &d) {
                setup_log(&format!("camera: copying {dep}: {e}"));
            }
        }
    }
    let dst = dir.join("softcam.dll");
    if !src.exists() && !dst.exists() {
        setup_log("camera: softcam.dll not found next to deck.exe");
        return VCAM_NO_DLL;
    }
    if src.exists() && src != dst {
        if let Err(e) = copy_retry(&src, &dst) {
            // plik w użyciu (np. Discord trzyma kamerę) — zostaje poprzednia kopia, jeśli jest
            setup_log(&format!("camera: copying softcam.dll: {e}"));
            if !dst.exists() {
                return VCAM_COPY;
            }
        }
    }
    let ok = run("regsvr32.exe", &["/s", &dst.display().to_string()]);
    setup_log(&format!("camera: registration {}: {}", dst.display(), if ok { "ok" } else { "error" }));
    if ok { VCAM_OK } else { VCAM_REG }
}

// ---------- instalator: jedno okno UAC na wszystkie kroki administratora ----------

/// Bity kodu wyjścia `--install-elevated` / `--uninstall-elevated` (0 = wszystko się udało).
pub const ELEV_VCAM: i32 = 1;
pub const ELEV_SENSOR: i32 = 2;
pub const ELEV_FIREWALL: i32 = 4;
pub const ELEV_ARGS: i32 = 8;
/// Odinstalowanie: część plików w Program Files/ProgramData była zablokowana, zniknie po restarcie.
pub const ELEV_FILES: i32 = 16;
/// Bit dodawany do ELEV_SENSOR, gdy przyczyną jest brak sterownika PawnIO.
pub const ELEV_NO_PAWNIO: i32 = 32;

/// Nazwa reguły Zapory Windows (instalator ją tworzy, odinstalowanie usuwa).
pub const FIREWALL_RULE: &str = "Deck";
/// Port z domyślnego config.toml (reguła zapory obejmuje tylko ten port).
const FIREWALL_PORT: &str = "8443";

/// Kroki `--install-elevated` (lista po przecinkach: `vcam,sensor,firewall`).
#[derive(Default, Debug, PartialEq)]
pub struct ElevSteps {
    pub vcam: bool,
    pub sensor: bool,
    pub firewall: bool,
}

/// Nieznana nazwa kroku = None (instalator i deck.exe muszą się zgadzać).
pub fn parse_steps(s: &str) -> Option<ElevSteps> {
    let mut st = ElevSteps::default();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part {
            "vcam" => st.vcam = true,
            "sensor" => st.sensor = true,
            "firewall" => st.firewall = true,
            _ => return None,
        }
    }
    Some(st)
}

fn netsh(args: &[&str]) -> bool {
    let mut a = vec!["advfirewall", "firewall"];
    a.extend_from_slice(args);
    run("netsh.exe", &a)
}

/// Reguła przychodząca tylko dla deck.exe z folderu instalacji, TCP 8443, tylko podsieć lokalna, wszystkie profile sieci.
/// Także „publiczne”: domowe Wi-Fi często jest tak oznaczone i telefon by się nie połączył; w obcej sieci obcy widzą
/// najwyżej stronę startową (parowanie zamknięte bez „Dodaj telefon”, każde urządzenie zatwierdzane na komputerze).
/// Dzięki regule Windows nie pyta sam (jego okno otwiera wszystkie porty i protokoły dla programu).
fn firewall_add() -> bool {
    let exe = crate::status::exe_dir().join("deck.exe");
    let _ = netsh(&["delete", "rule", &format!("name={FIREWALL_RULE}")]); // brak reguły = błąd, bez znaczenia
    let ok = netsh(&[
        "add",
        "rule",
        &format!("name={FIREWALL_RULE}"),
        "dir=in",
        "action=allow",
        &format!("program={}", exe.display()),
        "protocol=TCP",
        &format!("localport={FIREWALL_PORT}"),
        "profile=any",
        "remoteip=localsubnet",
        "enable=yes",
    ]);
    setup_log(&format!("firewall: rule {FIREWALL_RULE} for {}: {}", exe.display(), if ok { "ok" } else { "error" }));
    ok
}

/// Tryb `--install-elevated <kroki>` (instalator, jedno okno UAC): zapora, kamera wirtualna, czujnik CPU.
/// Zwraca maskę bitów ELEV_* dla kroków, które się nie udały.
pub fn install_elevated(steps: &str) -> i32 {
    let _ = prepare_shared_dir();
    let Some(st) = parse_steps(steps) else {
        setup_log(&format!("installer: unknown steps “{steps}”"));
        return ELEV_ARGS;
    };
    let mut fail = 0;
    if st.firewall && !firewall_add() {
        fail |= ELEV_FIREWALL;
    }
    if st.vcam && install_vcam() != VCAM_OK {
        fail |= ELEV_VCAM;
    }
    if st.sensor {
        match setup() {
            SETUP_OK => {}
            SETUP_NO_PAWNIO => fail |= ELEV_SENSOR | ELEV_NO_PAWNIO,
            _ => fail |= ELEV_SENSOR,
        }
    }
    setup_log(&format!("installer: steps “{steps}”, result {fail}"));
    fail
}

/// Usuwa folder; pliki, których nie da się usunąć (np. softcam.dll trzymana przez Discorda), są oznaczane
/// do usunięcia po restarcie. Zwraca false, gdy coś zostało do restartu.
fn remove_tree_or_schedule(dir: &Path) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    const MOVEFILE_DELAY_UNTIL_REBOOT: u32 = 4;
    if !dir.exists() || is_reparse(dir) {
        return true;
    }
    for _ in 0..10 {
        if std::fs::remove_dir_all(dir).is_ok() || !dir.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    // najpierw pliki, potem (pusty po restarcie) folder
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let w = wide(&e.path().display().to_string());
            unsafe {
                MoveFileExW(w.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
            }
        }
    }
    let w = wide(&dir.display().to_string());
    unsafe {
        MoveFileExW(w.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
    }
    setup_log(&format!("uninstall: {} will disappear after a restart (files in use)", dir.display()));
    false
}

/// Tryb `--uninstall-elevated` (odinstalowanie, jedno okno UAC): zadania czujnika, rejestracja kamery,
/// reguła zapory, %ProgramFiles%\Deck i %ProgramData%\Deck. Zwraca maskę bitów ELEV_*.
pub fn uninstall_elevated() -> i32 {
    let mut fail = 0;
    for t in ["Deck-sensor", "Deck-sensor-test"] {
        run("schtasks.exe", &["/end", "/tn", t]);
        run("schtasks.exe", &["/delete", "/tn", t, "/f"]);
    }
    let dir = elevated_dir();
    let dll = dir.join("softcam.dll");
    if dll.exists() && !run("regsvr32.exe", &["/u", "/s", &dll.display().to_string()]) {
        fail |= ELEV_VCAM;
    }
    let _ = netsh(&["delete", "rule", &format!("name={FIREWALL_RULE}")]);
    setup_log(&format!("uninstall: tasks, camera ({}), firewall", if fail & ELEV_VCAM == 0 { "ok" } else { "error" }));
    // tylko dokładnie %ProgramFiles%\Deck i %ProgramData%\Deck (ścieżki z systemu, nie z argumentów)
    if dir == program_files().join("Deck") && !remove_tree_or_schedule(&dir) {
        fail |= ELEV_FILES;
    }
    let shared = shared_dir();
    if shared == crate::status::program_data().join("Deck") && !remove_tree_or_schedule(&shared) {
        fail |= ELEV_FILES;
    }
    fail
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_parse() {
        assert_eq!(parse_steps("vcam,sensor,firewall"), Some(ElevSteps { vcam: true, sensor: true, firewall: true }));
        assert_eq!(parse_steps("firewall"), Some(ElevSteps { firewall: true, ..Default::default() }));
        assert_eq!(parse_steps(" vcam , firewall "), Some(ElevSteps { vcam: true, firewall: true, ..Default::default() }));
        assert_eq!(parse_steps(""), Some(ElevSteps::default()));
        assert_eq!(parse_steps("vcam,rm -rf"), None);
    }
}
