# Third-party components

Deck's own code is MIT-licensed (see [LICENSE](LICENSE)). It includes or uses the following components.

| Component | Where | License |
|---|---|---|
| [softcam](https://github.com/tshino/softcam) by tshino (modified: renamed to "Deck Virtual Camera", own CLSID and shared-memory names) | `third_party/softcam/`, shipped as `softcam.dll` | MIT — `third_party/softcam/LICENSE` |
| [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12 by namazso (`IntelMSR.bin`, `AMDFamily17.bin`) | `src/pawnio/`, embedded in `deck.exe` with `include_bytes!` | LGPL-2.1 — `src/pawnio/LICENSE-PawnIO.Modules.txt` |
| [PawnIO](https://pawnio.eu) driver | **Not included.** Installed by the user from pawnio.eu (optional, only for the CPU temperature). | see pawnio.eu |
| Microsoft Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll`) | Only inside the `DeckSetup.exe` release build, next to `softcam.dll` | Microsoft Visual Studio redistributable terms |
| Rust crates (axum, tokio, rustls, ring, rcgen, rusqlite, windows, ...) | `Cargo.toml` / `Cargo.lock` | MIT / Apache-2.0 / BSD / ISC (see each crate) |

## LGPL note (PawnIO modules)

The two PawnIO module binaries are used unmodified and are linked into `deck.exe` as data. Because the complete source of Deck
is in this repository, you can replace `src/pawnio/*.bin` with your own build of the modules and rebuild `deck.exe`
(`cargo build --release`), as the LGPL requires.
