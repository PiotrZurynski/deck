//! Operacje Windows: foldery znane, rejestr (HKCU), skróty, okno wyboru folderu, zamykanie działającego
//! Decka, kopiowanie plików, uruchamianie z UAC, samousunięcie po odinstalowaniu.
use crate::logic::{self, RegVal};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, Interface, PCWSTR, PWSTR, w};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wpath(p: &Path) -> Vec<u16> {
    wide(&p.display().to_string())
}

// ---------- foldery ----------

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

pub fn local_appdata() -> PathBuf {
    known_folder(&FOLDERID_LocalAppData).or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from)).unwrap_or_else(|| PathBuf::from(r"C:\"))
}

pub fn program_files() -> PathBuf {
    known_folder(&FOLDERID_ProgramFiles).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
}

pub fn system32() -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n > 0 && n < buf.len() { PathBuf::from(String::from_utf16_lossy(&buf[..n])) } else { PathBuf::from(r"C:\Windows\System32") }
}

/// Folder skrótów w menu Start (bieżący użytkownik).
pub fn start_menu_lnk() -> Option<PathBuf> {
    known_folder(&FOLDERID_Programs).map(|d| d.join(logic::LNK_NAME))
}

pub fn desktop_lnk() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop).map(|d| d.join(logic::LNK_NAME))
}

/// Foldery, do których instalator (bez uprawnień administratora) nie pisze.
pub fn forbidden_dirs() -> Vec<PathBuf> {
    [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86, &FOLDERID_Windows, &FOLDERID_ProgramData].iter().filter_map(|id| known_folder(id)).collect()
}

/// Foldery, których sprzątanie folderu programu nigdy nie może dotknąć (ani ich rodziców).
pub fn protected_dirs() -> Vec<PathBuf> {
    let ids = [
        &FOLDERID_LocalAppData,
        &FOLDERID_RoamingAppData,
        &FOLDERID_Programs,
        &FOLDERID_Profile,
        &FOLDERID_Desktop,
        &FOLDERID_Documents,
        &FOLDERID_Downloads,
        &FOLDERID_ProgramFiles,
        &FOLDERID_ProgramFilesX86,
        &FOLDERID_Windows,
        &FOLDERID_ProgramData,
        &FOLDERID_UserProgramFiles,
    ];
    ids.iter().filter_map(|id| known_folder(id)).collect()
}

pub fn pawnio_installed() -> bool {
    program_files().join("PawnIO").join("PawnIOLib.dll").exists()
}

/// Czujnik CPU był już skonfigurowany (kopia w Program Files) — przy aktualizacji trzeba go odświeżyć.
pub fn sensor_installed() -> bool {
    program_files().join("Deck").join("deck-sensor.exe").exists()
}

// ---------- rejestr (HKCU) ----------

pub fn reg_get_str(key: &str, name: &str) -> Option<String> {
    let (k, n) = (wide(key), wide(name));
    unsafe {
        let mut len = 0u32;
        if RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut len)).is_err() {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut len = (buf.len() * 2) as u32;
        if RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
            .is_err()
        {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

pub fn reg_set(key: &str, values: &[(&str, RegVal)]) -> Result<(), String> {
    let k = wide(key);
    unsafe {
        let mut h = HKEY::default();
        let e = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut h, None);
        if e.is_err() {
            return Err(trf!("rejestr: {key} ({})", "registry: {key} ({})", e.0));
        }
        let mut res = Ok(());
        for (name, v) in values {
            let n = wide(name);
            let e = match v {
                RegVal::Str(s) => {
                    let d = wide(s);
                    RegSetValueExW(h, PCWSTR(n.as_ptr()), None, REG_SZ, Some(std::slice::from_raw_parts(d.as_ptr() as *const u8, d.len() * 2)))
                }
                RegVal::Dword(x) => RegSetValueExW(h, PCWSTR(n.as_ptr()), None, REG_DWORD, Some(&x.to_le_bytes())),
            };
            if e.is_err() {
                res = Err(trf!("rejestr: {name} ({})", "registry: {name} ({})", e.0));
            }
        }
        let _ = RegCloseKey(h);
        res
    }
}

pub fn reg_delete_value(key: &str, name: &str) {
    let (k, n) = (wide(key), wide(name));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()));
    }
}

pub fn reg_delete_tree(key: &str) {
    let k = wide(key);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
    }
}

/// Folder istniejącej instalacji (z wpisu odinstalowania), jeśli nadal jest tam deck.exe.
pub fn installed_dir() -> Option<PathBuf> {
    let d = PathBuf::from(reg_get_str(logic::UNINSTALL_KEY, "InstallLocation")?);
    d.join(logic::DECK_EXE).exists().then_some(d)
}

/// Autostart Decka z tego folderu jest włączony.
pub fn autostart_is_ours(dir: &Path) -> bool {
    reg_get_str(logic::RUN_KEY, logic::RUN_VALUE).is_some_and(|v| logic::run_value_is_ours(&v, dir))
}

// ---------- skróty ----------

/// Skrót .lnk (IShellLinkW + IPersistFile). Wymaga zainicjowanego COM na wątku.
pub fn create_shortcut(lnk: &Path, target: &Path, workdir: &Path, icon: &Path, desc: &str) -> Result<(), String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let (t, wd, ic, ds) = (wpath(target), wpath(workdir), wpath(icon), wide(desc));
        link.SetPath(PCWSTR(t.as_ptr())).map_err(|e| e.message())?;
        let _ = link.SetWorkingDirectory(PCWSTR(wd.as_ptr()));
        let _ = link.SetDescription(PCWSTR(ds.as_ptr()));
        let _ = link.SetIconLocation(PCWSTR(ic.as_ptr()), 0);
        let pf: IPersistFile = link.cast().map_err(|e| e.message())?;
        let l = wpath(lnk);
        pf.Save(PCWSTR(l.as_ptr()), true).map_err(|e| e.message())
    }
}

/// Cel istniejącego skrótu (żeby usuwać tylko skróty do tej instalacji).
pub fn shortcut_target(lnk: &Path) -> Option<PathBuf> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        let l = wpath(lnk);
        pf.Load(PCWSTR(l.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
        (end > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..end])))
    }
}

/// Usuwa skrót, jeśli prowadzi do deck.exe z `dir`.
pub fn remove_shortcut_if_ours(lnk: &Path, dir: &Path) -> bool {
    if !lnk.exists() {
        return true;
    }
    if shortcut_target(lnk).is_some_and(|t| logic::same_path(&t, &dir.join(logic::DECK_EXE))) {
        return std::fs::remove_file(lnk).is_ok();
    }
    true // cudzy skrót zostaje
}

// ---------- okno wyboru folderu ----------

pub fn pick_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let opts = dlg.GetOptions().unwrap_or_default();
        let _ = dlg.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
        let _ = dlg.SetTitle(PCWSTR(wide(tr!("Wybierz folder dla Decka", "Choose a folder for Deck")).as_ptr()));
        // start w najbliższym istniejącym folderze nad obecnym wyborem
        let mut s = start.to_path_buf();
        while !s.exists() {
            if !s.pop() {
                break;
            }
        }
        let ws = wpath(&s);
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(ws.as_ptr()), None) {
            let _ = dlg.SetFolder(&item);
        }
        dlg.Show(Some(owner)).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

// ---------- działający Deck ----------

fn image_path(h: HANDLE) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).ok()? };
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])))
}

unsafe extern "system" fn enum_deck(hwnd: HWND, lp: LPARAM) -> windows::core::BOOL {
    unsafe {
        let out = &mut *(lp.0 as *mut Vec<(HWND, u32)>);
        let mut cls = [0u16; 32];
        let n = GetClassNameW(hwnd, &mut cls) as usize;
        if String::from_utf16_lossy(&cls[..n]) == "DeckWnd" {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            out.push((hwnd, pid));
        }
        windows::core::BOOL(1)
    }
}

/// Procesy deck.exe uruchomione dokładnie z `exe` (okna DeckWnd + lista procesów, np. zawieszony bez okna).
fn deck_processes(exe: &Path) -> (Vec<u32>, Vec<HWND>) {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut wins: Vec<(HWND, u32)> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_deck), LPARAM(&mut wins as *mut _ as isize));
    }
    let mut pids: Vec<u32> = wins.iter().map(|w| w.1).collect();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let end = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..end]).eq_ignore_ascii_case(logic::DECK_EXE) {
                    pids.push(e.th32ProcessID);
                }
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
    }
    pids.sort_unstable();
    pids.dedup();
    // tylko procesy z tego folderu
    let pids: Vec<u32> = pids
        .into_iter()
        .filter(|&pid| unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().is_some_and(|h| {
                let m = image_path(h).is_some_and(|p| logic::same_path(&p, exe));
                let _ = CloseHandle(h);
                m
            })
        })
        .collect();
    let hwnds = wins.into_iter().filter(|w| pids.contains(&w.1)).map(|w| w.0).collect();
    (pids, hwnds)
}

/// Zamyka Decka uruchomionego z `dir` (polecenie „DeckCommand: zakończ”, jak „Zakończ” w zasobniku; starsze wersje
/// go nie znają — po 5 s TerminateProcess), potem czeka, aż deck.exe przestanie być zablokowany. Zwraca liczbę procesów.
pub fn close_running(dir: &Path) -> usize {
    let exe = dir.join(logic::DECK_EXE);
    let (pids, hwnds) = deck_processes(&exe);
    if pids.is_empty() {
        return 0;
    }
    unsafe {
        let msg = RegisterWindowMessageW(w!("DeckCommand"));
        for h in &hwnds {
            let _ = PostMessageW(Some(*h), msg, WPARAM(2), LPARAM(0));
        }
        let handles: Vec<HANDLE> = pids.iter().filter_map(|&p| OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, p).ok()).collect();
        let deadline = Instant::now() + Duration::from_secs(5);
        for &h in &handles {
            let left = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
            if WaitForSingleObject(h, left) != WAIT_OBJECT_0 {
                let _ = TerminateProcess(h, 1);
                WaitForSingleObject(h, 3000);
            }
            let _ = CloseHandle(h);
        }
    }
    wait_unlocked(&exe, Duration::from_secs(10));
    pids.len()
}

/// Czeka, aż plik da się otworzyć do zapisu (proces się zamknął i zwolnił exe).
pub fn wait_unlocked(p: &Path, max: Duration) -> bool {
    let end = Instant::now() + max;
    loop {
        if !p.exists() || std::fs::OpenOptions::new().write(true).open(p).is_ok() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

// ---------- pliki ----------

/// Zapis "wszystko albo nic" z ponawianiem (cel może być chwilowo zablokowany).
pub fn write_retry(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut tmp = dst.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    let mut last = Ok(());
    for i in 0..20 {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(300));
        }
        last = std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, dst));
        if last.is_ok() {
            return Ok(());
        }
    }
    let _ = std::fs::remove_file(&tmp);
    last
}

/// Kopiuje pliki programu i uninstall.exe (kopia tego exe). Ok(ostrzeżenia) albo Err(błąd krytyczny).
pub fn install_files(dir: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dir).map_err(|e| trf!("Nie mogę utworzyć folderu {}: {e}", "Cannot create the folder {}: {e}", dir.display()))?;
    let mut warn = Vec::new();
    for f in crate::payload::FILES {
        if let Err(e) = write_retry(&dir.join(f.name), f.data) {
            if f.required || !dir.join(f.name).exists() {
                return Err(trf!("Nie mogę zapisać {}: {e}", "Cannot write {}: {e}", f.name));
            }
            warn.push(trf!("{} w użyciu — zostaje poprzednia wersja", "{} in use — the previous version stays", f.name));
        }
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let un = dir.join(logic::UNINSTALLER);
    if !logic::same_path(&me, &un) {
        let data = std::fs::read(&me).map_err(|e| trf!("Nie mogę odczytać instalatora: {e}", "Cannot read the installer: {e}"))?;
        write_retry(&un, &data).map_err(|e| trf!("Nie mogę zapisać {}: {e}", "Cannot write {}: {e}", logic::UNINSTALLER))?;
    }
    Ok(warn)
}

/// Usuwa znane pliki programu z `dir` (tylko te, które kładzie instalator). Zwraca nazwy, których nie udało się usunąć.
pub fn remove_program_files(dir: &Path) -> Vec<String> {
    let me = std::env::current_exe().unwrap_or_default();
    let mut names: Vec<&str> = crate::payload::FILES.iter().map(|f| f.name).collect();
    names.push(logic::UNINSTALLER);
    let mut left = Vec::new();
    for n in names {
        let p = dir.join(n);
        let _ = std::fs::remove_file(dir.join(format!("{n}.new")));
        if !p.exists() || logic::same_path(&p, &me) {
            continue; // działający uninstall.exe usuwa samousunięcie
        }
        let mut ok = false;
        for _ in 0..10 {
            if std::fs::remove_file(&p).is_ok() {
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if !ok {
            left.push(n.to_string());
        }
    }
    left
}

/// Po zakończeniu tego procesu: usuń uninstall.exe i pusty folder (cmd.exe z System32, bez okna).
pub fn schedule_self_delete(dir: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    let sys = system32();
    let Some(args) = logic::self_delete_cmd(&sys, dir) else { return false };
    std::process::Command::new(sys.join("cmd.exe")).raw_arg(args).current_dir(&sys).creation_flags(0x0800_0000).spawn().is_ok()
}

// ---------- uruchamianie ----------

/// `exe params` z uprawnieniami administratora (jedno okno UAC), czeka na koniec.
/// Ok(kod wyjścia) albo Err(true) = użytkownik anulował okno UAC, Err(false) = inny błąd.
pub fn run_elevated(owner: isize, exe: &Path, params: &str) -> Result<u32, bool> {
    unsafe {
        let (file, p) = (wpath(exe), wide(params));
        let dir = wpath(exe.parent().unwrap_or(Path::new("C:\\")));
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            hwnd: HWND(owner as *mut _),
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(p.as_ptr()),
            lpDirectory: PCWSTR(dir.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut sei) {
            return Err(e.code() == ERROR_CANCELLED.to_hresult());
        }
        if sei.hProcess.is_invalid() {
            return Err(false);
        }
        WaitForSingleObject(sei.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(sei.hProcess, &mut code);
        let _ = CloseHandle(sei.hProcess);
        Ok(code)
    }
}

/// Zwykłe uruchomienie (bez UAC), np. deck.exe --pair po instalacji.
pub fn launch(exe: &Path, args: &str) -> bool {
    let (f, a) = (wpath(exe), wide(args));
    let d = wpath(exe.parent().unwrap_or(Path::new("C:\\")));
    unsafe { ShellExecuteW(None, w!("open"), PCWSTR(f.as_ptr()), PCWSTR(a.as_ptr()), PCWSTR(d.as_ptr()), SW_SHOWNORMAL).0 as isize > 32 }
}

pub fn open_url(url: &str) {
    let u = wide(url);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(u.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
