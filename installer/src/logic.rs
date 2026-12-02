//! Czysta logika instalatora (bez Windows API): ścieżki, wartości rejestru, argumenty, zabezpieczenia
//! przed usunięciem złego folderu. Wszystko tu jest pokryte testami (`cargo test` w folderze installer).
use std::path::{Component, Path, PathBuf};

pub const VERSION: &str = env!("DECK_VERSION");
pub const APP_NAME: &str = "Deck";
/// Wydawca w „Aplikacje zainstalowane” (bez nazwiska właściciela; można zmienić).
pub const PUBLISHER: &str = "Deck";
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Deck";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Ta sama nazwa wartości autostartu co w deck.exe (`status::run_value()` poza trybem testowym).
pub const RUN_VALUE: &str = "Deck";
pub const UNINSTALLER: &str = "uninstall.exe";
pub const DECK_EXE: &str = "deck.exe";
pub const LNK_NAME: &str = "Deck.lnk";
pub const PAWNIO_URL: &str = "https://pawnio.eu";

/// Domyślny folder: %LOCALAPPDATA%\Programs\Deck (bez uprawnień administratora).
pub fn default_dir(local_appdata: &Path) -> PathBuf {
    local_appdata.join("Programs").join(APP_NAME)
}

/// Folder wybrany w oknie „Zmień…”: jeśli to nie jest już folder „Deck”, dokładamy podfolder Deck
/// (żeby nigdy nie instalować wprost do np. C:\ albo Pulpitu).
pub fn normalize_pick(p: &Path) -> PathBuf {
    let last = p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    if last.as_deref() == Some("deck") { p.to_path_buf() } else { p.join(APP_NAME) }
}

/// Porównanie ścieżek Windows: bez rozróżniania wielkości liter, `/` = `\`, bez końcowego `\`.
pub fn same_path(a: &Path, b: &Path) -> bool {
    norm(a) == norm(b)
}

fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    s.trim_end_matches('\\').to_string()
}

/// Czy `p` leży w `dir` (albo jest nim).
pub fn is_under(p: &Path, dir: &Path) -> bool {
    let (p, d) = (norm(p), norm(dir));
    p == d || p.starts_with(&format!("{d}\\"))
}

/// Pełna ścieżka z literą dysku (C:\...), bez `..`, co najmniej jeden folder pod katalogiem głównym.
pub fn is_plain_abs(p: &Path) -> bool {
    let mut comps = p.components();
    let ok_prefix = matches!(comps.next(), Some(Component::Prefix(pr)) if matches!(pr.kind(), std::path::Prefix::Disk(_)));
    let ok_root = matches!(comps.next(), Some(Component::RootDir));
    let rest: Vec<_> = comps.collect();
    ok_prefix && ok_root && !rest.is_empty() && rest.iter().all(|c| matches!(c, Component::Normal(_)))
}

/// Problem z wybranym folderem (tekst do pokazania) albo None. `forbidden` = Program Files, Windows…
/// (zwykły użytkownik nie może tam pisać, a instalator działa bez uprawnień administratora).
pub fn dir_problem(dir: &Path, forbidden: &[PathBuf]) -> Option<&'static str> {
    if !is_plain_abs(dir) {
        return Some(tr!("Wybierz zwykły folder na dysku (np. C:\\…).", "Choose a regular folder on a drive (e.g. C:\\…)."));
    }
    if forbidden.iter().any(|f| is_under(dir, f)) {
        return Some(tr!("Ten folder wymaga uprawnień administratora — wybierz inny (np. domyślny).", "This folder needs administrator rights — choose another one (e.g. the default)."));
    }
    None
}

/// Polecenie autostartu: dokładnie to, co zapisuje deck.exe (przełącznik w oknie).
pub fn run_command(dir: &Path) -> String {
    format!("\"{}\" --hidden", dir.join(DECK_EXE).display())
}

/// Czy wartość autostartu wskazuje na deck.exe z tego folderu (wtedy wolno ją zmienić/usunąć).
pub fn run_value_is_ours(value: &str, dir: &Path) -> bool {
    let exe = value.trim().trim_start_matches('"');
    let exe = exe.split('"').next().unwrap_or("");
    same_path(Path::new(exe), &dir.join(DECK_EXE))
}

pub fn uninstall_string(dir: &Path) -> String {
    format!("\"{}\" --uninstall", dir.join(UNINSTALLER).display())
}

#[derive(Debug, PartialEq)]
pub enum RegVal {
    Str(String),
    Dword(u32),
}

/// Wartości klucza HKCU\...\Uninstall\Deck. `date` = RRRRMMDD.
pub fn uninstall_values(dir: &Path, size_kb: u32, date: &str) -> Vec<(&'static str, RegVal)> {
    use RegVal::*;
    vec![
        ("DisplayName", Str(APP_NAME.into())),
        ("DisplayVersion", Str(VERSION.into())),
        ("Publisher", Str(PUBLISHER.into())),
        ("DisplayIcon", Str(dir.join("deck.ico").display().to_string())),
        ("InstallLocation", Str(dir.display().to_string())),
        ("UninstallString", Str(uninstall_string(dir))),
        ("InstallDate", Str(date.into())),
        ("NoModify", Dword(1)),
        ("NoRepair", Dword(1)),
        ("EstimatedSize", Dword(size_kb)),
    ]
}

/// Kroki dla `deck.exe --install-elevated`: zapora zawsze (inaczej Windows sam zapyta i otworzy programowi wszystkie porty).
pub fn elevated_steps(vcam: bool, sensor: bool) -> String {
    let mut v = vec!["firewall"];
    if vcam {
        v.push("vcam");
    }
    if sensor {
        v.push("sensor");
    }
    v.join(",")
}

/// Bity kodu wyjścia `deck.exe --install-elevated` / `--uninstall-elevated` (jak `cpusensor::ELEV_*` w deck).
pub const ELEV_VCAM: u32 = 1;
pub const ELEV_SENSOR: u32 = 2;
pub const ELEV_FIREWALL: u32 = 4;
pub const ELEV_ARGS: u32 = 8;
pub const ELEV_FILES: u32 = 16;
pub const ELEV_NO_PAWNIO: u32 = 32;

/// Czy krok `bit` się nie udał. Kod spoza znanych bitów (np. 1 po panice albo stary deck.exe) = wszystko nieudane.
pub fn elev_failed(code: u32, bit: u32) -> bool {
    code > 63 || code & ELEV_ARGS != 0 || code & bit != 0
}

/// Data RRRRMMDD z sekund unixowych (UTC).
pub fn yyyymmdd(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    // algorytm H. Hinnanta (civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}{m:02}{d:02}")
}

// ---------- argumenty ----------

#[derive(Debug, PartialEq, Default)]
pub struct Args {
    pub uninstall: bool,
    pub dry_run: bool,
    pub dry_run_uninstall: bool,
    pub dir: Option<PathBuf>,
    pub preview: Option<u32>,
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--uninstall" => a.uninstall = true,
            "--dry-run" => a.dry_run = true,
            "--dry-run-uninstall" => a.dry_run_uninstall = true,
            "--dir" => a.dir = Some(PathBuf::from(it.next().ok_or("--dir: brak ścieżki")?)),
            "--preview-page" => a.preview = Some(it.next().and_then(|n| n.parse().ok()).ok_or("--preview-page: brak numeru")?),
            other => return Err(format!("nieznany argument: {other}")),
        }
    }
    if (a.dry_run || a.dry_run_uninstall) && a.dir.is_none() {
        return Err("--dry-run wymaga --dir <folder>".into());
    }
    Ok(a)
}

// ---------- bezpieczne usuwanie ----------

/// Czy folder programu wolno sprzątnąć: zwykła pełna ścieżka, zawiera deck.exe (sprawdza wołający),
/// nie jest żadnym folderem systemowym/profilu ani ich rodzicem.
pub fn safe_program_dir(dir: &Path, protected: &[PathBuf]) -> bool {
    is_plain_abs(dir) && dir.components().count() >= 3 && !protected.iter().any(|p| is_under(p, dir))
}

/// Folder danych do usunięcia (opcja „Usuń też ustawienia”): tylko dokładnie %LOCALAPPDATA%\Deck.
pub fn is_data_dir(dir: &Path, local_appdata: &Path) -> bool {
    same_path(dir, &local_appdata.join(APP_NAME)) && is_plain_abs(dir)
}

/// Ścieżka bezpieczna do wstawienia w polecenie cmd.exe (bez znaków, które cmd interpretuje).
pub fn cmd_safe(p: &Path) -> bool {
    let s = p.to_string_lossy();
    is_plain_abs(p) && !s.chars().any(|c| "\"%^&|<>()!\r\n".contains(c))
}

/// Polecenie (argumenty cmd.exe) usuwające uninstall.exe i PUSTY folder programu po zakończeniu instalatora:
/// co sekundę, najwyżej 30 razy. `rd` bez /s — pliki, których nie znamy, zostają (folder wtedy też).
pub fn self_delete_cmd(sys32: &Path, dir: &Path) -> Option<String> {
    if !cmd_safe(dir) || !cmd_safe(sys32) {
        return None;
    }
    let (d, ping) = (dir.display(), sys32.join("PING.EXE"));
    let ping = ping.display();
    Some(format!(
        "/d /q /s /c \"for /l %i in (1,1,30) do (\"{ping}\" -n 2 127.0.0.1 >nul & del /f /q \"{d}\\{UNINSTALLER}\" >nul 2>&1 & if not exist \"{d}\\{UNINSTALLER}\" (rd \"{d}\" >nul 2>&1 & exit))\""
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s)
    }

    #[test]
    fn paths() {
        assert_eq!(default_dir(&p(r"C:\Users\A\AppData\Local")), p(r"C:\Users\A\AppData\Local\Programs\Deck"));
        assert_eq!(normalize_pick(&p(r"D:\Apps")), p(r"D:\Apps\Deck"));
        assert_eq!(normalize_pick(&p(r"D:\Apps\deck")), p(r"D:\Apps\deck"));
        assert_eq!(normalize_pick(&p(r"D:\")), p(r"D:\Deck"));
        assert!(same_path(&p(r"C:\X\Deck\"), &p(r"c:/x/deck")));
        assert!(is_under(&p(r"C:\Program Files\Deck"), &p(r"C:\Program Files")));
        assert!(!is_under(&p(r"C:\Program Files2\Deck"), &p(r"C:\Program Files")));
        assert!(is_plain_abs(&p(r"C:\a")));
        assert!(!is_plain_abs(&p(r"C:\")));
        assert!(!is_plain_abs(&p(r"a\b")));
        assert!(!is_plain_abs(&p(r"C:\a\..\b")));
        assert!(!is_plain_abs(&p(r"\\server\share\x")));
    }

    #[test]
    fn dir_checks() {
        let forbidden = [p(r"C:\Program Files"), p(r"C:\Program Files (x86)"), p(r"C:\Windows")];
        assert_eq!(dir_problem(&p(r"C:\Users\A\AppData\Local\Programs\Deck"), &forbidden), None);
        assert!(dir_problem(&p(r"C:\Program Files\Deck"), &forbidden).is_some());
        assert!(dir_problem(&p(r"c:\windows\Deck"), &forbidden).is_some());
        assert!(dir_problem(&p(r"Deck"), &forbidden).is_some());
        assert_eq!(dir_problem(&p(r"D:\Deck"), &forbidden), None);
    }

    #[test]
    fn registry_values() {
        let d = p(r"C:\Users\A\AppData\Local\Programs\Deck");
        assert_eq!(run_command(&d), r#""C:\Users\A\AppData\Local\Programs\Deck\deck.exe" --hidden"#);
        assert!(run_value_is_ours(&run_command(&d), &d));
        assert!(run_value_is_ours(r#""c:\users\a\appdata\local\programs\deck\DECK.exe" --hidden"#, &d));
        assert!(!run_value_is_ours(r#""D:\other\deck.exe" --hidden"#, &d));
        let v = uninstall_values(&d, 9000, "20261123");
        let get = |k: &str| v.iter().find(|(n, _)| *n == k).map(|(_, v)| v);
        assert_eq!(get("DisplayName"), Some(&RegVal::Str("Deck".into())));
        assert_eq!(get("DisplayVersion"), Some(&RegVal::Str(VERSION.into())));
        assert_eq!(get("UninstallString"), Some(&RegVal::Str(format!("\"{}\\uninstall.exe\" --uninstall", d.display()))));
        assert_eq!(get("InstallLocation"), Some(&RegVal::Str(d.display().to_string())));
        assert_eq!(get("NoModify"), Some(&RegVal::Dword(1)));
        assert_eq!(get("NoRepair"), Some(&RegVal::Dword(1)));
        assert_eq!(get("EstimatedSize"), Some(&RegVal::Dword(9000)));
        assert_eq!(elevated_steps(true, false), "firewall,vcam");
        assert_eq!(elevated_steps(false, false), "firewall");
        assert_eq!(elevated_steps(true, true), "firewall,vcam,sensor");
        assert!(!elev_failed(0, ELEV_VCAM));
        assert!(elev_failed(ELEV_VCAM, ELEV_VCAM) && !elev_failed(ELEV_VCAM, ELEV_FIREWALL));
        assert!(elev_failed(ELEV_SENSOR | ELEV_NO_PAWNIO, ELEV_SENSOR));
        assert!(elev_failed(ELEV_ARGS, ELEV_FIREWALL));
        assert!(elev_failed(0xC000_0005, ELEV_FIREWALL));
        assert_eq!(yyyymmdd(0), "19700101");
        assert_eq!(yyyymmdd(1_795_392_000), "20261123");
        assert_eq!(yyyymmdd(951_782_400), "20000229");
    }

    #[test]
    fn args() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_args(&s(&[])), Ok(Args::default()));
        assert!(parse_args(&s(&["--uninstall"])).unwrap().uninstall);
        let a = parse_args(&s(&["--dry-run", "--dir", r"C:\t\Deck"])).unwrap();
        assert!(a.dry_run && a.dir == Some(p(r"C:\t\Deck")));
        assert!(parse_args(&s(&["--dry-run"])).is_err());
        assert_eq!(parse_args(&s(&["--preview-page", "3"])).unwrap().preview, Some(3));
        assert!(parse_args(&s(&["--preview-page", "x"])).is_err());
        assert!(parse_args(&s(&["--bogus"])).is_err());
    }

    #[test]
    fn safe_delete() {
        let prot = [p(r"C:\Users\A\AppData\Local"), p(r"C:\Users\A\AppData\Local\Programs"), p(r"C:\Users\A\Desktop"), p(r"C:\Program Files")];
        assert!(safe_program_dir(&p(r"C:\Users\A\AppData\Local\Programs\Deck"), &prot));
        assert!(safe_program_dir(&p(r"D:\Apps\Deck"), &prot));
        assert!(!safe_program_dir(&p(r"C:\Users\A\AppData\Local\Programs"), &prot)); // folder chroniony
        assert!(!safe_program_dir(&p(r"C:\Users"), &prot)); // rodzic chronionego
        assert!(safe_program_dir(&p(r"D:\Deck"), &prot)); // „Zmień…” na D:\ daje D:\Deck
        assert!(!safe_program_dir(&p(r"C:\"), &prot));
        assert!(!safe_program_dir(&p(r"C:\Program Files"), &prot));
        let la = p(r"C:\Users\A\AppData\Local");
        assert!(is_data_dir(&p(r"C:\Users\A\AppData\Local\Deck"), &la));
        assert!(!is_data_dir(&p(r"C:\Users\A\AppData\Local\Deck-test"), &la));
        assert!(!is_data_dir(&la, &la));
        assert!(cmd_safe(&p(r"C:\Users\A\AppData\Local\Programs\Deck")));
        assert!(!cmd_safe(&p(r"C:\A&B\Deck")));
        assert!(!cmd_safe(&p(r"C:\100%\Deck")));
        assert!(!cmd_safe(&p(r"C:\x (1)\Deck")));
        let c = self_delete_cmd(&p(r"C:\Windows\System32"), &p(r"C:\U\Deck")).unwrap();
        assert!(c.contains(r#"del /f /q "C:\U\Deck\uninstall.exe""#));
        assert!(c.contains(r#"rd "C:\U\Deck""#) && !c.contains("/s \"C:"));
        assert!(self_delete_cmd(&p(r"C:\Windows\System32"), &p(r"C:\A&B\Deck")).is_none());
    }
}
