//! Build instalatora:
//! - wersja z ../Cargo.toml (głównego crate'a deck) -> zmienna DECK_VERSION,
//! - sprawdzenie, że ../target/release/deck.exe istnieje (wkompilowany przez include_bytes!),
//! - zasoby Windows (ikona z deck.ico + manifest) zapisane wprost jako plik .res, bez rc.exe
//!   (link.exe przyjmuje .res jako zwykłe wejście), więc build działa bez Windows SDK w PATH.
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = dir.parent().unwrap().to_path_buf();
    for p in ["../Cargo.toml", "../target/release/deck.exe", "../src/pawnio/LICENSE-PawnIO.Modules.txt", "deck.ico", "app.manifest", "payload"] {
        println!("cargo:rerun-if-changed={p}");
    }

    // wersja Decka (sekcja [package] głównego Cargo.toml)
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).expect("brak ../Cargo.toml");
    let mut in_pkg = false;
    let mut version = None;
    for line in toml.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_pkg = l == "[package]";
        } else if in_pkg && l.starts_with("version") {
            version = l.split('"').nth(1).map(String::from);
        }
    }
    println!("cargo:rustc-env=DECK_VERSION={}", version.expect("brak version w ../Cargo.toml"));

    let exe = root.join("target").join("release").join("deck.exe");
    assert!(exe.exists(), "brak {} — najpierw `cargo build --release` w folderze deck (albo build-installer.ps1)", exe.display());
    for f in ["softcam.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "LICENSE-softcam.txt"] {
        assert!(dir.join("payload").join(f).exists(), "brak payload\\{f} (build-installer.ps1 je kopiuje)");
    }

    let ico = std::fs::read(dir.join("deck.ico")).expect("brak deck.ico");
    let manifest = std::fs::read(dir.join("app.manifest")).expect("brak app.manifest");
    let res = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("decksetup.res");
    std::fs::write(&res, make_res(&ico, &manifest)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_MANIFEST: u16 = 24;

/// Jeden wpis pliku .res (typ i nazwa jako liczby).
fn entry(out: &mut Vec<u8>, ty: u16, id: u16, lang: u16, flags: u16, data: &[u8]) {
    let mut h = Vec::new();
    h.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    h.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    h.extend_from_slice(&[0xff, 0xff]);
    h.extend_from_slice(&ty.to_le_bytes());
    h.extend_from_slice(&[0xff, 0xff]);
    h.extend_from_slice(&id.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    h.extend_from_slice(&flags.to_le_bytes()); // MemoryFlags
    h.extend_from_slice(&lang.to_le_bytes()); // LanguageId
    h.extend_from_slice(&0u32.to_le_bytes()); // Version
    h.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(&h);
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn make_res(ico: &[u8], manifest: &[u8]) -> Vec<u8> {
    let u16at = |o: usize| u16::from_le_bytes([ico[o], ico[o + 1]]);
    let u32at = |o: usize| u32::from_le_bytes([ico[o], ico[o + 1], ico[o + 2], ico[o + 3]]);
    assert!(u16at(0) == 0 && u16at(2) == 1, "deck.ico: zły nagłówek");
    let n = u16at(4) as usize;
    let mut out = Vec::new();
    entry(&mut out, 0, 0, 0, 0, &[]); // pusty wpis na początku pliku .res
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(n as u16).to_le_bytes());
    for i in 0..n {
        let e = 6 + i * 16;
        let (size, off) = (u32at(e + 8) as usize, u32at(e + 12) as usize);
        let id = (i + 1) as u16;
        entry(&mut out, RT_ICON, id, 0x0409, 0x1010, &ico[off..off + size]);
        group.extend_from_slice(&ico[e..e + 8]); // szer., wys., kolory, zarezerw., płaszczyzny, bity
        group.extend_from_slice(&(size as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut out, RT_GROUP_ICON, 1, 0x0409, 0x1030, &group);
    entry(&mut out, RT_MANIFEST, 1, 0x0409, 0x1030, manifest);
    out
}
