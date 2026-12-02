# Contributing

Thanks for helping! Quick notes:

- **Build & test:** `cargo test --release` (see [README](README.md#build-from-source)). The installer is a separate Cargo project in `installer/`.
- **Languages:** the UI is bilingual (Polish / English). Every user-visible string needs both:
  Rust: `tr!("Polski", "English")` / `trf!("Polski {}", "English {}", x)` (`src/i18n.rs`); phone page: `T('Polski')` + an entry in the `EN` table in `src/ui.html`;
  setup page: a `data-en` attribute. Log lines (`deck.log`) are English only.
- **Privacy:** never commit anything from `%LOCALAPPDATA%\Deck` (certificates, `tokens.json`, logs) or `.env` files; check screenshots for IP addresses and names.
- **Architecture notes:** [docs/ARCHITECTURE.pl.md](docs/ARCHITECTURE.pl.md) (Polish).
- Keep changes small and focused; mention how you tested (Windows version, phone model).
