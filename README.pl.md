# Deck

**Zamień telefon albo tablet w panel sterowania i kamerę internetową dla komputera z Windows.**

🇬🇧 [English version](README.md)

Deck to mały program na Windows (`deck.exe`: małe okno + ikona w zasobniku, napisany w Rust) oraz strona, którą otwierasz na telefonie z ekranu głównego.
Połóż telefon w uchwycie przy klawiaturze i masz:

- **Klawisze multimedialne** — odtwarzaj/pauza, następny/poprzedni, wyciszenie
- **Głośność** całego systemu **i pojedynczych aplikacji** (Spotify, Firefox, … — do ustawienia)
- **Aktualny utwór** z paskiem postępu
- **Statystyki CPU / GPU / RAM** i temperatury
- **Kafelki powiadomień** — Discord, Messenger i „Claude Code skończył” (przez hooki)
- **Wyciszanie mikrofonu**
- **Kamerę telefonu jako wirtualną kamerkę** — „Deck Virtual Camera” widać w Discordzie, Teams, Zoomie, OBS… (OBS nie jest potrzebny)
- Motywy, edytor układu przeciągnij-i-upuść na komputerze, własny GIF/obraz na ekranie telefonu
- **Dwa języki (polski / angielski)** — wybór flagą w oknie Decka, w instalatorze i na stronie konfiguracji telefonu

Wszystko zostaje w Twojej sieci lokalnej. Bez konta, bez chmury, bez telemetrii.

<p align="center">
  <img src="docs/img/window-pl.png" alt="Okno Decka na komputerze" width="560"><br>
  <sub>Okno Decka na komputerze</sub>
</p>
<p align="center">
  <img src="docs/img/phone-pl.png" alt="Strona na telefonie (poziomo, dwa z motywów)" width="400">
  <img src="docs/img/themes-pl.png" alt="Strona na telefonie (poziomo, dwa z motywów)" width="400"><br>
  <sub>Strona na telefonie (poziomo, dwa z motywów)</sub>
</p>

## Instalacja (Windows 10/11)

1. Pobierz **`DeckSetup.exe`** z [najnowszego wydania](../../releases/latest).
2. Uruchom go. Instalator **nie jest jeszcze podpisany cyfrowo**, więc SmartScreen pokaże *„System Windows ochronił komputer”* → kliknij **Więcej informacji → Uruchom mimo to**.
   (Sprawdź sumę SHA-256 podaną w wydaniu: `Get-FileHash .\DeckSetup.exe`.)
3. Wybierz składniki (kamera wirtualna, temperatura CPU, autostart) i zakończ. Deck uruchomi się i schowa w zasobniku.
4. Gdy Windows zapyta o zaporę, zezwól (tylko sieć prywatna, tylko ta sama podsieć).

Wolisz zbudować sam? Zobacz [Budowanie ze źródeł](#budowanie-ze-źródeł).

## Parowanie telefonu

Telefon i komputer muszą być w **tej samej sieci Wi-Fi/LAN**.

1. W oknie Decka kliknij **Dodaj telefon**. Pojawi się **kod QR** i 6-cyfrowy kod (ważne 2 minuty).
2. Zeskanuj kod QR aparatem telefonu. Otworzy się krótka strona konfiguracji.
3. **Zainstaluj certyfikat** (jednorazowo, patrz niżej) — Deck tworzy własny lokalny urząd certyfikacji, żeby strona mogła działać przez HTTPS (potrzebne do kamery).
4. Po powrocie do przeglądarki strona przejdzie na HTTPS i poprosi o kod. Wpisz go.
5. Na komputerze pojawi się okno **„Czy to Twój telefon?”** — kliknij **Tak, to mój**.
6. Dodaj stronę do ekranu głównego, żeby otwierała się na pełnym ekranie, w poziomie.

### iPhone / iPad

1. Safari → pobierz profil → *Ustawienia → Pobrano profil → Zainstaluj*.
2. *Ustawienia → Ogólne → Informacje → **Ustawienia zaufania certyfikatów*** → włącz pełne zaufanie dla **Deck**.
   (Ta pozycja pojawia się dopiero po zainstalowaniu profilu.)
3. Otwórz stronę jeszcze raz, wpisz kod, potem **Udostępnij → Do ekranu początkowego**.

### Android

Działa tak samo: pobierz certyfikat, zainstaluj go jako **certyfikat CA** (Android wymaga do tego ustawionej blokady ekranu), potem kontynuuj. Sprawdzone na emulatorze Androida 15, jeszcze nie na prawdziwym telefonie — szczegóły i wskazówki w [docs/ANDROID.md](docs/ANDROID.md) (po angielsku).

## Kamera wirtualna

1. Zainstaluj kamerę wirtualną w instalatorze (albo później przyciskiem **Zainstaluj kamerę wirtualną** w oknie Decka; wymaga uprawnień administratora).
2. Na telefonie otwórz układ z kamerą → **Włącz**. Telefon poprosi o zgodę na kamerę; kamera nigdy nie włącza się sama.
3. W Discordzie / Teams / Zoomie / OBS wybierz kamerę **„Deck Virtual Camera”**.
   Mały podgląd widać w oknie Decka na komputerze (obrót, lustro, powiększenie, rozdzielczość i jakość można ustawić).

## Temperatura CPU (opcjonalnie)

Odczyt prawdziwej temperatury procesora wymaga sterownika jądra. Deck używa podpisanego sterownika open source [PawnIO](https://pawnio.eu).
Zainstaluj go ze strony pawnio.eu, potem kliknij **Włącz temperaturę CPU** w oknie Decka (jedno okno UAC). Bez niego Deck pokazuje „—”.

## Powiadomienia z Claude Code (opcjonalnie)

Dodaj hooki `Stop` i `Notification` w `~/.claude/settings.json`, które wysyłają POST do Decka (działa tylko z tego komputera):

```bash
printf '%s' '{"app":"claude","msg":"Gotowe"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify
```

Wiadomość przekazuj przez stdin (`@-`); polskie znaki w argumencie curl na Windowsie dają błąd.

## Język

Flagi 🇵🇱 / 🇬🇧 w prawym górnym rogu okna Decka przełączają język okna i strony na telefonie (telefon przeładuje się sam).
Domyślnie Deck używa języka Windows. Instalator ma własne flagi w nagłówku; wybrany tam język jest przekazywany Deckowi.

## Konfiguracja

Dane użytkownika są w `%LOCALAPPDATA%\Deck\`. Zwykle niczego nie edytujesz ręcznie — kilka opcji (`port`, `allowed_ips`, `volume_apps`, …)
opisuje [`config.example.toml`](config.example.toml). Plik przeładowuje się po zapisaniu.

## Bezpieczeństwo

Tylko sieć lokalna, parowanie trzeba świadomie otworzyć, a każde urządzenie musi zostać zatwierdzone na komputerze. **Nie przekierowuj portu do Internetu.**
Szczegóły i zgłaszanie luk: [SECURITY.md](SECURITY.md).

## Budowanie ze źródeł

Wymagania: Windows 10/11, [Rust](https://rustup.rs) (stable, edycja 2024), Visual Studio 2022 Build Tools (MSVC, „Programowanie aplikacji klasycznych w C++”).

```powershell
cargo build --release          # deck.exe -> target\release\deck.exe
cargo test --release
```

DLL kamery wirtualnej buduje się z `third_party/softcam` (MSBuild, x64 Release) i kładzie w `third_party/softcam/bin/softcam.dll`.
Instalator: `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1` (buduje `deck.exe`, dołącza `softcam.dll` i bibliotekę VC++,
uruchamia testy instalatora i wypisuje SHA-256 pliku `DeckSetup.exe`). Skrypt ukrywa ścieżki z Twojego dysku w binarkach (`--remap-path-prefix`).
Notatki o architekturze dla współtwórców: [docs/ARCHITECTURE.pl.md](docs/ARCHITECTURE.pl.md).

Interfejs telefonu możesz obejrzeć bez budowania: otwórz `src/ui.html#demo` w przeglądarce (warianty: `#demo-cat`, `#demo-themes`; dodaj `&lang=en` dla angielskiego).

## Licencja

[MIT](LICENSE). Składniki zewnętrzne i ich licencje: [THIRD-PARTY.md](THIRD-PARTY.md).
