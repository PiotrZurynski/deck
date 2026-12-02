//! Pliki wkompilowane w DeckSetup.exe. deck.exe pochodzi z ../target/release (build-installer.ps1 buduje go
//! najpierw), reszta z payload\ (softcam.dll zbudowana z third_party\softcam, biblioteki C++ z redystrybucji Visual Studio).
pub struct File {
    pub name: &'static str,
    pub data: &'static [u8],
    /// Bez tego pliku instalacja się nie udaje (reszta: zablokowany plik = zostaje poprzednia wersja).
    pub required: bool,
}

macro_rules! payload {
    ($name:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/payload/", $name))
    };
}

pub const FILES: &[File] = &[
    File { name: "deck.exe", data: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/release/deck.exe")), required: true },
    File { name: "softcam.dll", data: payload!("softcam.dll"), required: false },
    // softcam.dll (C++) potrzebuje bibliotek Visual C++ 2015–2022: kopie „app-local” obok niej
    File { name: "msvcp140.dll", data: payload!("msvcp140.dll"), required: false },
    File { name: "vcruntime140.dll", data: payload!("vcruntime140.dll"), required: false },
    File { name: "vcruntime140_1.dll", data: payload!("vcruntime140_1.dll"), required: false },
    File { name: "deck.ico", data: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/deck.ico")), required: false },
    File {
        name: "LICENSE-PawnIO.Modules.txt",
        data: include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/pawnio/LICENSE-PawnIO.Modules.txt")),
        required: false,
    },
    File { name: "LICENSE-softcam.txt", data: payload!("LICENSE-softcam.txt"), required: false },
];

/// Rozmiar instalacji w KB (pliki + uninstall.exe), do wpisu „Aplikacje”.
pub fn size_kb(self_len: u64) -> u32 {
    ((FILES.iter().map(|f| f.data.len() as u64).sum::<u64>() + self_len) / 1024) as u32
}
