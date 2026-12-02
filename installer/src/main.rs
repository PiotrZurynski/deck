//! DeckSetup.exe — instalator Decka (jeden plik). Ten sam exe skopiowany do folderu programu jako
//! `uninstall.exe` odinstalowuje (`--uninstall`).
//!
//! Tryby ukryte (do testów, bez zmian w systemie):
//! - `--preview-page <n>` — samo okno z daną stroną (zrzuty ekranu), przyciski nic nie robią,
//! - `--dry-run --dir <folder>` — tylko kopiowanie plików do folderu (bez rejestru, skrótów, UAC),
//! - `--dry-run-uninstall --dir <folder>` — tylko usuwanie plików programu z folderu (+ samousunięcie,
//!   gdy ten exe leży w tym folderze).
#![windows_subsystem = "windows"]

#[macro_use]
mod i18n; // first: defines tr!/trf!
mod install;
mod logic;
mod payload;
mod sys;
mod ui;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // biblioteki DLL tylko z System32 (instalator bywa uruchamiany z Pobranych, gdzie mogą leżeć obce DLL-e)
    unsafe {
        use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let a = match logic::parse_args(&args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if a.dry_run {
        let dir = a.dir.unwrap();
        match install::dry_run(&dir) {
            Ok(w) => {
                println!("OK: {}", dir.display());
                for x in w {
                    println!("note: {x}");
                }
                std::process::exit(0);
            }
            Err(e) => {
                println!("ERROR: {e}");
                std::process::exit(1);
            }
        }
    }
    if a.dry_run_uninstall {
        let dir = a.dir.unwrap();
        let left = install::remove_files(&dir);
        for x in &left {
            println!("left: {x}");
        }
        install::self_delete_on_exit();
        std::process::exit(if left.is_empty() { 0 } else { 1 });
    }
    let start = if let Some(n) = a.preview {
        ui::Start::Preview(n)
    } else if a.uninstall {
        let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
        ui::Start::Uninstall(dir)
    } else {
        ui::Start::Install
    };
    ui::run(start);
    install::self_delete_on_exit();
}
