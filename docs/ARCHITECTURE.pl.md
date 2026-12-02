# Deck — architektura i notatki deweloperskie

Dokument dla osób pracujących nad kodem (po polsku; część komentarzy w kodzie jest po angielsku).
Dokumentacja użytkownika jest w [`README.md`](../README.md) i [`README.pl.md`](../README.pl.md). Tu jest to, co przydaje się przy pracy nad kodem.

## Co to jest

Serwer w Rust (`deck.exe`, Windows) + strona na iPhonie (aplikacja z ekranu głównego, tryb standalone, **orientacja pozioma**).
iPhone leży w holderze przy klawiaturze jako panel sterowania:
klawisze multimedialne, głośność systemu i pojedynczych aplikacji (Spotify, Firefox), aktualny utwór z paskiem postępu,
statystyki CPU/GPU/RAM + temperatury, kafelki powiadomień (Claude, Discord), wyciszanie mikrofonu,
kamera z iPhona jako **„Deck Virtual Camera"** widoczna w Discordzie/Teams/Zoom (bez OBS), z podglądem w oknie na PC. Program na PC to małe okno + ikona w zasobniku, bez konsoli.

## Układ repozytorium

| Ścieżka | Co |
|---|---|
| `src\` | `main.rs` (serwer axum, parowanie, tokeny), `gui.rs` (okno + tray, Win32), `gui/view.rs` (zawartość okna), `gui/dialog.rs` (okna dialogowe), `sys.rs` (klawisze, audio, statystyki), `status.rs` (stan współdzielony, log, **ścieżki danych, tryb testowy, nazwy mutexów/zadań**), `vcam.rs` (kamera wirtualna), `settings.rs`, `cpusensor.rs` (czujnik CPU + instalatory z uprawnieniami admina), `winnotif.rs`, `sprites.rs`, `ui.html`, `setup.html`, `icon.png`. |
| `installer\` | Osobny projekt Cargo: jednoplikowy instalator `DeckSetup.exe`. |
| `third_party\softcam\` | Fork [tshino/softcam](https://github.com/tshino/softcam) (MIT): **zmieniona nazwa na „Deck Virtual Camera", własny CLSID `{A734735F-27AF-4A1C-BD72-9FE83BCE9846}`, nazwy shared memory `DeckVirtualCamera/...`**. Licencja w `third_party\softcam\LICENSE`. |
| `tools\vcamtest\` | Nadajnik testowy kamery wirtualnej (paski + czerwony kwadrat w lewym górnym rogu). |
| `docs\` | Ta dokumentacja. |

Dane runtime (`config.toml`, `cert.pem`, `key.pem`, `tokens.json`, `deck.log` itd.) są poza repozytorium, w `%LOCALAPPDATA%\Deck\` — są w `.gitignore` i **nigdy** nie powinny trafić do gita.

## Języki (PL / EN)

- Ustawienie `settings.lang` (`"pl"`, `"en"` albo `""` = jak język interfejsu Windows). Zmiana flagą w nagłówku okna (`Act::Lang`) → `settings::update` → `sanitize()` woła `i18n::set`.
  `settings` (w tym `lang`) idą do telefonu zdarzeniem SSE `settings`; serwer dokłada `lang` = faktycznie używany język.
- **Rust**: `src/i18n.rs` — makra `tr!("po polsku", "in English")` (zwraca `&'static str`) i `trf!("… {}", "… {}", arg)` (jak `format!`), `i18n::name(pl)` tłumaczy nazwy z tabel (`LIGHT_FX`, `BLOCKS`, `sprites::NAMES`).
  Mod `i18n` musi być zadeklarowany **pierwszy** w `main.rs` (`#[macro_use]`). Menu zasobnika i dialogi budowane są przy każdym otwarciu, więc od razu reagują na zmianę języka.
  Teksty w `deck.log` są po angielsku (bez przełączania). Napisy zapisane w stałych (`const`) trzeba zamienić na funkcje (jak `view::tabs()`), bo `tr!` działa w czasie wykonania.
- **Telefon** (`ui.html`): `LANG` = `#lang=xx` w adresie (demo) → `localStorage.lang` → język przeglądarki. `T('po polsku')` tłumaczy według tabeli `EN`; statyczne napisy z HTML tłumaczy `trDom()` raz po załadowaniu.
  Gdy serwer zgłosi inny `lang` niż bieżący, strona zapisuje go i przeładowuje się (`applyCfg`).
- **Strona konfiguracji** (`setup.html`, po zwykłym HTTP): elementy mają `data-en` (angielski HTML); serwer wstawia `__LANG__` (język programu), a flagi na stronie pozwalają zmienić go lokalnie.
- **Instalator**: własny `installer/src/i18n.rs` (to samo `tr!`/`trf!`), język startowy z Windows, flagi w nagłówku okna. Wybór użytkownika trafia do `%LOCALAPPDATA%\Deck\settings.json` (`seed_language`, tylko gdy plik jeszcze nie istnieje).

## Folder danych i układ instalacji

- **Wszystkie dane runtime** są w `%LOCALAPPDATA%\Deck\` (test: `Deck-test\`): `config.toml`, `tokens.json`, `cert.pem`/`key.pem`/`cert.names`, `settings.json`, `theme.txt`, `deck.log`, `custom-image*`, `gifs\`. Jedna funkcja: `status::data_path(nazwa)`; program **nie** zmienia już katalogu roboczego.
- **Migracja** (`status::init_data_dir`, tylko tryb z oknem): gdy w folderze danych nie ma `config.toml`, a obok exe jest, pliki i `gifs\` są **kopiowane** (nie przenoszone) raz, z wpisem w logu. Parowanie, certyfikat i ustawienia zostają po aktualizacji.
- Zapisy plików są atomowe (`status::write_atomic`: `.tmp` + rename); `config.toml` nie jest zapisywany, gdy serializacja się nie uda.
- Program może leżeć w dowolnym (zapisywalnym) folderze, ale **elementy z uprawnieniami admina nigdy nie startują stamtąd**: `%ProgramFiles%\Deck\deck-sensor.exe` (test: `deck-sensor-test.exe`) i `%ProgramFiles%\Deck\softcam.dll`. Wspólne pliki czujnika: `%ProgramData%\Deck\` (właściciel Administratorzy; SYSTEM+Administratorzy pełny dostęp, Użytkownicy odczyt; `sensor.json`/`sensor-test.json`, `setup.log`).
- Zewnętrzne programy (`schtasks`, `regsvr32`, `icacls`) zawsze pełną ścieżką z System32; autostart przez API rejestru (bez `reg.exe`). Na starcie `SetDefaultDllDirectories` (System32 + folder programu; w trybach admina tylko System32); `softcam.dll`, PawnIO i `nvml.dll` ładowane pełną ścieżką / tylko z System32.
- Tryb testowy: `status::is_test()` (raz, `LazyLock`) + `main_mutex`, `sensor_mutex`, `task_name`, `run_value`, `window_title`.

## Budowanie

```powershell
cargo build --release                       # -> target\release\deck.exe
# zamknij działający deck.exe (tray -> Zakończ, albo Stop-Process -Name deck), potem uruchom:
.\target\release\deck.exe
```

- **`ui.html` jest wkompilowany w exe (`include_str!`)**. Zmiana HTML = trzeba przebudować i podmienić exe,
  samo zapisanie pliku nic nie da na działającym serwerze.
- Wersjonowanie strony: serwer liczy odcisk (FNV-1a) z HTML, podstawia go za `__VER__` i rozsyła w evencie SSE `ver`.
  Stara strona na telefonie sama się przeładowuje (nie częściej niż co 15 s). Po wdrożeniu nowego exe wystarczy otworzyć/odświeżyć apkę.
- Instancję testową (inny port, osobne dane) uruchamiasz przez `deck.exe --test` albo plik `test.flag` obok exe; może działać równolegle ze zwykłą.
- Testy: `cargo test --release` (parser toastów, siatki GIF-ów, daty certyfikatu / porównania / SHA-256). Resztę weryfikuje się uruchomieniem; UI w przeglądarce przez tryb demo (niżej).
- `Cargo.toml`: edition 2024, axum 0.8, axum-server (rustls + ring), `ring` (SHA-256 tokenów), `windows` 0.62; `[profile.release]` z `lto = "thin"`, `codegen-units = 1`, `strip = true` (pełny build ~1–2 min).

## Architektura serwera (`main.rs`)

- Dwa serwery: **HTTPS na LAN** (`bind:port`, domyślnie 0.0.0.0:8443, samopodpisany certyfikat) (jeden serwer; dawny port 8444 dla OBS/panelu już nie istnieje, wpis `viewer_port`/`panel_port` w starych configach jest ignorowany).
- Serwer chodzi na własnym runtime tokio (2 wątki), główny wątek należy do okna Win32 (`gui::run`).
- Tryby exe: (zwykły) okno + serwer; `--hidden` bez okna na starcie; `--pair` okno od razu z kodem QR (parowanie otwarte; gdy Deck już działa, druga instancja wysyła mu to polecenie); `--test` instancja testowa; `--sensor` czujnik (bez okna); `--setup-sensor` i `--install-vcam` (z UAC, kody wyjścia w `cpusensor::SETUP_*`/`VCAM_*`, okno pokazuje wynik); `--install-elevated <vcam,sensor,firewall>` i `--uninstall-elevated` (dla instalatora, maska `cpusensor::ELEV_*`); `--dialog-test`.
- Panika: na wątku okna → log + komunikat + koniec programu; na innych wątkach → log + komunikat (najwyżej raz na minutę), program działa dalej. Dekodowanie JPEG/GIF (vcam::decode, sprites::first_frame, settings::reprocess_cut) idzie przez `status::catch` — catch_unwind + flaga wątku, przy której hak paniki tylko loguje (nie zamyka programu, nie pokazuje okna).
- Middleware `guard`: (0) żądanie inne niż GET/HEAD albo WebSocket z nagłówkiem `Origin` różnym od `https://<Host>` → 403; (1) `/api/notify` tylko z loopback; (2) **nieznane IP** (spoza `allowed_ips`) widzą tylko stronę i `/api/pair` (+ `/api/me` → zawsze 401),
  reszta 404; (3) znane IP: `/`, `/api/pair`, `/cert.crt`, manifest, ikona są publiczne, reszta wymaga tokenu z ciasteczka. Nowy endpoint domyślnie jest chroniony. IP normalizowane `to_canonical()`.
  Strona `/` ma nagłówki `CSP: frame-ancestors 'none'`, `nosniff`, `Referrer-Policy: no-referrer` (celowo bez `script-src`: skrypty i style są w treści).
  Strona idzie z `Cache-Control: no-cache` + `ETag` = odcisk `UI_VER` (HTML składany raz, `UI_HTML`): telefon zawsze pyta o aktualność, a bez zmian dostaje 304 zamiast ~80 KB. Ikona: `max-age=86400`. Kompresji HTTP nie ma (wymagałaby nowej zależności).
- **Parowanie tylko po „Dodaj telefon”** (`open_pairing`/`close_pairing`, `Pairing::open_until`, `ST.pair_until`): domyślnie zamknięte (`/api/pair` → 423). Przycisk w oknie otwiera je na 2 min z nowym kodem; lewa kolumna pokazuje wtedy kod QR (`qrcodegen`, `draw_qr`), kod do wpisania, odliczanie, odcisk certyfikatu i „Anuluj”. Udane parowanie / Anuluj zamyka i zmienia kod.
- **Kod QR → strona startowa po http://** (`Sniff` → `plain_http_response`, ten sam port 8443): zwykłe HTTP dostaje `/` = `src/setup.html` (instrukcja instalacji certyfikatu, bez ostrzeżenia Safari), `/cert.crt` = sam certyfikat (jak po https), reszta → 301 na https.
  **Lekcja z testu na iPadzie i iPhonie (2026-11-23):** iOS ufa ręcznie zainstalowanemu certyfikatowi TYLKO, gdy jest certyfikatem głównym (CA) z włączonym przełącznikiem w Ogólne → Informacje → (na dole) Ustawienia zaufania certyfikatów (pozycja pojawia się dopiero po instalacji profilu z CA). Samopodpisany certyfikat serwera z profilu iOS odrzuca (`CertificateUnknown` w logu) — dawniej telefon działał tylko dzięki wyjątkowi Safari. Dlatego: `ca.pem`/`ca-key.pem`/`ca.name` (CA „Deck CA <losowy id>” — celowo bez nazwy użytkownika i komputera, bo `/cert.crt` jest dostępny po zwykłym HTTP w całej sieci lokalnej; 10 lat, pathlen 0, ograniczenia nazw do sieci lokalnych i nazw lokalnych — iOS je akceptuje), certyfikat serwera podpisany przez CA (łańcuch w cert.pem), `/cert.crt` podaje CA. Nieudane połączenia TLS trafiają do logu (`LogTls`, raz na 10 s na adres).
  Odcisk (`ST.cert_fp`, pierwsze 4 bajty SHA-256 DER) jest w oknie i na stronie — do porównania (strona po http mogłaby zostać podmieniona w obcej sieci).
- **Zatwierdzanie urządzeń** (`pair` + `confirm_device`): **każdy** poprawny kod (także ze znanego IP i z localhost) → na PC okno „Czy to Twój telefon?” (`gui::ask_device`, domyślnie „Nie”).
  „Tak” → IP do `allowed_ips` (zapis `config.toml` przez `toml::to_string_pretty`, **komentarze z pliku przepadają**) i token; „Nie” → 451, blokada IP na 10 min i nowy kod; brak odpowiedzi (90 s) → 408 i nowy kod.
  Odpowiedzi `/api/pair`: 204 ok · 403 zły kod · 423 parowanie zamknięte · 429 za dużo prób/inne pytanie otwarte/parowanie wstrzymane · 451 odrzucone · 408 nikt nie odpowiedział. Po 5 błędnych kodach z jednego IP blokada 10 min; globalnie 20 błędnych w 10 min → parowanie wstrzymane na 10 min (wpis w logu). Kod porównywany w stałym czasie i **nie trafia do deck.log** (widać go tylko w oknie).
- Ciasteczko: `deck_token` dla portu 8443, `deck_token_<port>` dla innych (żeby instancja testowa nie nadpisała parowania produkcji).
- **Tokeny** (`tokens.json`): rekordy `{hash (SHA-256), ip, created, last_seen}` — sam token nie jest zapisywany. Stary format (lista tokenów) jest przy starcie zamieniany na skróty (ip "" → przypisywane przy pierwszym użyciu). Ponowne parowanie tego samego IP zastępuje jego token; „Usuń” w zakładce Urządzenia kasuje też tokeny tego IP; token nieużywany 180 dni wygasa (`last_seen` zapisywany najwyżej raz na godzinę).
- `config.toml` przeładowuje się sam (sprawdzanie mtime co ≤1 s). Zmiana portu/bind wymaga jednak restartu.
- Certyfikat generowany z listy nazw (localhost, 127.0.0.1, IP LAN komputera, `cert_hosts`); `cert.names` = nazwy (1. wiersz) + koniec ważności w sekundach unixowych (2. wiersz; brak = stary certyfikat do 2028-11-01).
  Ważność: od wczoraj + 800 dni (iOS: ≤ 825). Odnawiany, gdy zmienią się nazwy albo zostało < 30 dni (wpis w logu). **Nowy certyfikat = trzeba go znowu zainstalować/zaufać na iPhonie** (README, krok 2).
- Kamera: licznik otwartych WebSocketów (`CAM_SOCKS`) — kamera zwalniana dopiero po zamknięciu ostatniego; dekodowanie po jednej klatce (muteks), limit nagłówka JPEG 3840×2160 przed przydziałem pamięci.
  Bufor klatki jest używany ponownie (`vcam::SPARE`: poprzednia klatka z `LAST`, jeśli okno jej akurat nie trzyma; `decode_headers` + `decode_into`), więc przy 30 kl./s nie ma nowego przydziału kilku MB na klatkę.
- `/api/notify`: treść bez `\r`/`\n`, max 200 znaków.
- `Sniff` — akceptor, który zamienia zwykłe HTTP na porcie TLS w przekierowanie 301 na https.
- Sampler (`spawn_sampler`): wątek co 2 s zbiera `Snapshot {now, stats, apps, mic}`, ale **tylko gdy jest podłączony ≥1 telefon**; wysyła przez `watch` tylko przy zmianie.
- Strumień SSE `/api/events` łączy: `snap` (snapshot, ~0,3 KB), `notify` (powiadomienia), `settings` (na starcie strumienia i po każdej zmianie) + `ver` na starcie.
  **Ustawień nie ma w `snap`** (dawniej były, +0,8 KB co 2 s i przeliczanie układu na telefonie); telefon nadal obsługuje `s.settings`, gdyby przyszły ze starego serwera.

### Endpointy (LAN, po sparowaniu)

`GET /api/me` (401 = niesparowany) · `POST /api/pair` · `POST /api/key/{playpause|next|prev|volup|voldown|mute}` ·
`POST /api/appvol/{app}/{up|down|mute}` · `POST /api/mic/toggle` · `GET|POST /api/theme` · `GET /api/cam/ws` (WebSocket z klatkami) · `GET /api/image` (własny obraz/GIF) ·
`GET /api/events` · `POST /api/notify` (**tylko loopback**, body = JSON `{"app":"claude"|"discord","msg":"...","from":"..."}` lub zwykły tekst; max 200 znaków).

## Ustawienia użytkownika (`settings.rs`, `settings.json` w folderze danych)

`Settings { cam: {rotate 0/90/180/270, mirror, zoom 1–3, height 540/720/1080, fps 10–30, quality 40–95}, widgets: {music, claude, discord, mic, stats[], image, image_fit}, image_ver }`.
Walidacja w `sanitize()` (bez dostępu do dysku; sprawdzenie, czy plik obrazu istnieje, jest tylko przy wczytaniu). Obraz/GIF max 12 MB (rozmiar sprawdzany przed odczytem); wycinanie tła: limit 256 MB na wszystkie klatki, jeden wątek naraz, wynik dla nieaktualnej tolerancji odrzucany. Zmienia je okno (`settings::update` / `update_live` w trakcie przeciągania + `flush`). Każda zmiana podbija `settings::subscribe()`: serwer od razu wysyła telefonowi `cfg:{…}` przez WebSocket kamery i event SSE `settings` (bez czekania na migawkę).
Dodatkowo: `cam.pan_x/pan_y` (przesunięcie kadru jako ułamek szer./wys., telefon przycina do zapasu; okno liczy zapas w `Settings::pan_limits` zakładając kamerę 16:9), `widgets.claude/discord/mic` i `stats` (zawartość bloków), `image_frame` (karta z cieniem wokół obrazu), `image_cut` + `image_tol` (wycinanie jednolitego tła z GIF-a: `settings::cut_gif`, zalewanie od krawędzi koloru z rogów + zdjęcie obwódki, wynik `custom-image-cut.gif`, liczone w wątku). Własny obraz/GIF: `custom-image.{gif,png,jpg,webp}` (typ rozpoznawany po nagłówku pliku), `image_ver` służy do omijania cache.
Obrót/lustro/powiększenie/przesunięcie/rozdzielczość/jakość stosuje **telefon** przy rysowaniu klatki na canvas (`streamStart` w `ui.html`), serwer tylko przyjmuje klatki.
**Układ telefonu bez kamery = siatka `GRID_C`×`GRID_R` (6×4) predefiniowanych pól**, na której leżą bloki `settings.layout: Vec<Block{id,c,r,w,h}>`
(bloki: `keys` klawisze, `vol` głośność, `music`, `notif` powiadomienia, `stats`, `gif`; bloku nie ma na liście = ukryty). Walidacja w `sanitize()` (w granicach, bez nakładania, każdy raz).
Gotowe układy: `settings::preset_layout` (0 domyślny, 1 „GIF” = szkic użytkownika: klawisze+głośność | GIF | kolumna powiadomień; pod spodem muzyka | statystyki, 2 minimalny, 3 tylko klawisze) — **te same tablice są w `ui.html` (`LAYOUTS`) dla trybu demo i startu przed pierwszą migawką; zmieniając jedne, zmień drugie.**
Telefon (`layout()` w `ui.html`) nadaje blokom `grid-area` i dobiera kształt do proporcji bloku: klawisze 2×2 / 4×1 / 1×4, powiadomienia wierszami w kolumnie (`#notif.col`) gdy blok wąski, statystyki wierszami z poziomymi paskami (`#stats.rows`) gdy blok wysoki, muzyka dwuwierszowa (`#music.narrow`).
Gdy bloku muzyki nie ma, przyciski motywu i układu przenoszą się do `#fab` w rogu. Układ z kamerą (`body.cam`) jest stały (`"ctl vol cam" / "stats stats cam" / "music music cam"`).
Edytor w oknie (zakładka **Układ**): przeciąganie bloku = przeniesienie (upuszczenie na **jeden** inny blok = **zamiana miejscami**, `view::plan_drop`: wariant „A tam, gdzie upuszczony” albo „A na miejscu B”, B zawsze na stare miejsce A; zielone obrysy pokazują oba cele), ciemny róg = rozmiar, × = ukryj, „+ …” = dodaj ukryty blok w wolne miejsce (`settings::free_spot`); niżej galeria GIF-ów.
Wgranie obrazu dokłada blok `gif`, jeśli go nie ma i jest miejsce.

**Edytor jest animowany** (`view.rs`): `St::ease()` płynnie dociąga wartości (przełączniki, zaznaczenia segmentów, gałki suwaków, kafelki galerii), bloki mają animowane położenie (`St.anim`), przeciągany blok jedzie za kursorem, a obrys celu jest zielony/czerwony.
`St.animating` = timer 15 ms przerysowuje okno. Podświetlenie pod kursorem (`hover`, `WM_MOUSELEAVE` przez `TrackMouseEvent`), wciśnięcie (`pressed`), kursory (`cursor_for`). Utrata myszy (`WM_CAPTURECHANGED`) kończy przeciąganie.
Margines siatki w edytorze uwzględnia przesunięcie cienia, więc odstępy od ramki „telefonu” są równe z każdej strony.

**Powiadomienia z innych aplikacji** (`winnotif.rs`): co 2 s czyta nowe toasty z bazy Windows `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db`
(SQLite przez `rusqlite` z `bundled`, tylko odczyt; oficjalne `UserNotificationListener` wymaga pakietu MSIX). Aplikację rozpoznaje po `NotificationHandler.PrimaryId`
(discord / messenger|facebook / whatsapp / telegram), tekst z `<text>` w XML-u (1. = nadawca, reszta = treść), wysyła na kanał `notify` jako `{"app","from","msg"}`.
Idą tylko aplikacje włączone w oknie (Discord: `widgets.discord`, reszta: `widgets.apps`, lista `NOTIF_APPS`). W bazie są tylko powiadomienia z centrum powiadomień; przy starcie stare są pomijane. Test parsera: `cargo test winnotif`.
Na telefonie: kafelki `messenger/whatsapp/telegram` (ogólne ikony czatu, nie logotypy). Wąski blok powiadomień = kolumna wierszy (mikrofon, Discord, Claude, potem czaty),
ikony skalują się do wysokości wiersza (`--ic`); przy braku miejsca znika podpis (`.slim`), potem nazwa (`.icons`).
Bloki siatki mają `min-width/min-height:0`, a kolumny statystyk `minmax(0,1fr)`, więc przy marginesach iPhone'a (notch ≈47 px) nic nie wychodzi poza ekran. Tryb demo `#…-safe` symuluje te marginesy, `#demo-cat-chat-tight-safe` to ciasny układ testowy.
**Dopasowanie zawartości** (`fit()` w `ui.html`, po rozmieszczeniu bloków): sprawdza `scrollWidth/Height > clientWidth/Height` i przechodzi przez coraz prostsze warianty:
statystyki (kolumny/wiersze × z paskami/`nobar` × `tiny`), powiadomienia (`slim` → `icons`: kafelek w kolorze aplikacji z dużą białą ikoną), muzyka (`mc1` bez okładki i EQ → `mc2` bez wykonawcy i czasu), klawisze (`nolab`), głośność (`vsmall`).
Powiadomienia z przeglądarki (messenger.com, web.whatsapp.com, web.telegram.org, discord.com w Chrome/Edge/Firefox…) są rozpoznawane **tylko po podpisie źródła** (`<text placement="attribution">`), a przeglądarka po dokładnych członach identyfikatora (`winnotif::is_browser`: Chrome, MSEdge, Firefox/FirefoxToast, Brave, Opera, Vivaldi, TheBrowserCompany.Arc). Gdy bazy brak, sprawdzanie co 30 s; po wyczyszczeniu bazy przez Windows licznik `last` się resetuje.

**Rozmiary rosną z blokiem** (`sizeStats`, `sizeIcons` w `ui.html`): zmienne CSS `--sv/--sl` (cyfry statystyk), `--kic/--kfs` (klawisze), `--vic` (głośność), `--ic` (ikony powiadomień).
Minimalny rozmiar bloku: `settings::block_min` (muzyka i klawisze 2×1), pilnowany w `fits()` i przy rozciąganiu w edytorze. Muzyka ma dwa wiersze tylko przy wysokości ≥110 px; ciasna przechodzi `mc1 → mc2 → mc3` (bez celu głośności).
**Powiadomienia wokół GIF-a** (`widgets.notif_wrap` = `off` | `L` | `J`, zakładka Widżety „Przy GIF-ie”): kafelki są przenoszone (DOM) do `#gif` → `#ncol` (kolumna: mikrofon) i `#nrow` (wiersz na dole: Claude, Discord, czaty);
`L` = kolumna z prawej, `J` = z lewej. Wybór L/J usuwa osobny blok `notif` z układu i dokłada blok GIF, jeśli go nie ma. Demo: `#demo-cat-wrapl-safe`, `#demo-cat-chat-wrapj-safe`.
**Motyw z komputera**: lewa kolumna okna („MOTYW”, kółka w kolorach motywów) → `crate::set_theme` → `ST.theme` + `theme.txt` + `settings::touch()`; event SSE `settings` niesie pole `theme`, telefon je stosuje i zapisuje w `localStorage`.

**Motyw „wlasny” (Własny, kółko „+” w oknie)**: `settings.custom` (tło, karty, tekst, akcent, akcent 2 jako 0xRRGGBB); kliknięcie próbki w karcie MOTYW → systemowe okno `ChooseColorW` → `set_theme("wlasny")`.
Okno: `palette("wlasny")` wylicza resztę (`mix_rgb`, `on_color` = czytelny tekst). Telefon: `customTheme()` w `ui.html` ustawia zmienne CSS inline na `<html>` (lista `CUSTOM_VARS`, zdejmowane przy innym motywie).
**Kamera do 60 kl./s** (`cam.fps` 10–60): telefon prosi kamerę o `frameRate: max(30, fps)` i zmienia to w locie (`applyConstraints`). Wyżej niż 1080p nie idziemy (JPEG na canvasie i Wi-Fi by nie nadążyły).
WhatsApp i Telegram usunięte (`NOTIF_APPS` = tylko Messenger); `winnotif` nadal je rozpoznaje, ale nic ich nie przepuszcza.
**Claude Code**: hooki w `~/.claude/settings.json` wysyłają na `https://127.0.0.1:8443/api/notify`, (port domyślny). Instancja testowa (8453) ich nie dostaje.

**Motyw „swieta” (Święta)**: blok `html[data-theme=swieta]` w `ui.html`, `palette("swieta")` w `gui.rs`, wpis w `status::THEMES` i `THEMES` w JS.
Na telefonie `festive()` dokłada girlandę lampek (`#garland`, SVG, migotanie CSS, nad kartami, `#app` ma +14 px u góry) i śnieg (`#snow`, pod kartami, `z-index:0`); `prefers-reduced-motion` je wyłącza.
**Ozdoby na obrazie kamery** (`cam.deco` = `none` | `lights` | `snow`, zakładka Kamera „Ozdoby”): `drawDeco()` w `ui.html` dorysowuje girlandę (łuki + migoczące żarówki z poświatą) i ewentualnie śnieg na canvasie przed kodowaniem JPEG, więc widać je w Discordzie i w podglądzie w oknie. **Tylko w motywie Święta** (telefon sprawdza `data-theme`, okno pokazuje wiersze Ozdoby/Lampki/Śnieg tylko wtedy).
Efekty lampek `cam.lights` (`settings::LIGHT_FX`: migotanie, oddech, po kolei, fala, na zmianę, tęcza, stałe) liczy `lightAt()` — wspólnie dla girlandy na ekranie (`garlandLoop`, ~30 kl./s; efekt „stałe” i `prefers-reduced-motion` rysowane raz, `#garland[data-fx]`) i lampek na kamerze. Ilość śniegu na kamerze `cam.snow` w % (100% ≈ 600 płatków).
Motyw Święta sam włącza lampki na kamerze (`cam.deco_auto`), inny motyw je zdejmuje, jeśli włączył je motyw.
**Uwaga**: `layout()` na czas przeliczania dodaje `#app.nofx` (bez `transition`), bo zdejmowanie i nakładanie klas przy każdej migawce restartowało przejścia (kafelki migały, paski stały na zerze). Demo `#…-probe` wpisuje do tytułu strony obliczone style (diagnoza przez `msedge --dump-dom`).

**Powiadomienia Windows wyłączone globalnie** (`HKCU\…\PushNotifications\ToastEnabled = 0`): wtedy żadna aplikacja nie zapisuje toastów do bazy. `winnotif` to wykrywa (`ST.toasts_off`, wpis w logu), a zakładka Widżety pokazuje ostrzeżenie z przyciskiem do `ms-settings:notifications`.

**Ekran telefonu w edytorze**: telefon wysyła `POST /api/screen` `{w,h,l,r,t,b}` (rozmiar i bezpieczne marginesy z `env(safe-area-inset-*)`, przy połączeniu i zmianie rozmiaru) → `ST.screen`.
Edytor rysuje „telefon” (maks. 300 px wysokości; wyższy ekran, np. tablet, jest węższy i wyśrodkowany, żeby nie spychał reszty zakładki poza okno) w tych proporcjach i z tymi samymi marginesami co `#app` (`--ph`, `--pv`, przesunięcie cienia). `settings.margin_auto` + `settings.margins: [lewy, prawy, górny, dolny]` (px CSS, 0–80): gdy nie automatycznie, telefon ustawia `#app` padding wprost (plus przesunięcie cienia z prawej i z dołu).
W zakładce Układ: przełącznik „Automatyczne marginesy ekranu” (pokazuje obecne wartości); po wyłączeniu cztery suwaki startują od wartości automatycznych (`view::auto_margins`). Okno ma 1080×790.

**Gotowe GIF-y** (`sprites.rs`, 6 sztuk): scenki do motywów — choinka (lampki zmieniają kolory, gwiazda migocze), bałwan (śnieg, mrugnięcie), kawa (para), radio (pulsujące głośniki, nutki), duszek (unosi się, faluje), króliczek (podskok, serduszka). Zwierzaki Zoo są tylko w `ui.html` (siatki usunięte z `sprites.rs`). Zestaw „GIF” bez obrazu wybiera króliczka.
Silnik: `Canvas::stamp` (siatka znaków + automatyczny obrys + podmiana kolorów na klatkę), `frames(name)` = lista klatek z czasami. Podgląd przy rysowaniu: `SPRITES_OUT=<katalog> cargo test sprites` zapisuje wszystkie GIF-y; test sprawdza równe wiersze siatek. Generowane z przezroczystym tłem;
plus własne pliki z folderu `gifs\` w folderze danych (kafelek „+” otwiera folder). Galeria ma strony (‹ ›, `St.gal_page`), gdy kafelków jest więcej niż miejsca; × na własnym GIF-ie (po najechaniu) usuwa plik po potwierdzeniu (`Post::DelGif`). `settings.image_name` (`builtin:kot`, `gifs:plik.gif`, nazwa pliku) podświetla wybrany kafelek.

## Instalator (`installer\`, `DeckSetup.exe`)

- Osobny projekt Cargo (własny `[workspace]`, nie zmienia buildu deck). Budowanie: `powershell -ExecutionPolicy Bypass -File build-installer.ps1` (deck release → payload → testy → `installer\target\release\DeckSetup.exe`, wypisuje rozmiar i SHA-256).
- Jeden plik: `include_bytes!` z `target\release\deck.exe`, `installer\payload\` (softcam.dll zbudowana z `third_party\softcam`, `msvcp140/vcruntime140/vcruntime140_1.dll` z `VC\Redist` Visual Studio, licencja softcam), `src\pawnio\LICENSE-PawnIO.Modules.txt`, `installer\deck.ico` (wygenerowana z `icon.png`). `build.rs` sam zapisuje plik `.res` (ikona + manifest: asInvoker, PerMonitorV2, Common Controls 6) — bez rc.exe.
- **Statyczne CRT**: `.cargo\config.toml` (`+crt-static`) → deck.exe i DeckSetup.exe nie potrzebują VC++ Redistributable. softcam.dll (C++) potrzebuje — dlatego biblioteki leżą obok niej (folder programu i `%ProgramFiles%\Deck`; `install_vcam` kopiuje je razem z DLL, `cpusensor::VCAM_DEPS`).
- Okno: własne rysowanie w stylu „brutal” (`installer\src\ui.rs`); strony: powitanie → folder (domyślnie `%LOCALAPPDATA%\Programs\Deck`) → składniki (kamera, temperatura/PawnIO, autostart, skrót na pulpicie) → instalacja (✓/✗) → gotowe („Uruchom Deck” = `deck.exe --pair`). Aktualizacja: folder z wpisu odinstalowania, opcje z obecnego stanu.
- Kroki bez admina: zamknięcie Decka z folderu docelowego (komunikat `DeckCommand` wParam 2 = zakończ, stare wersje: TerminateProcess po 5 s), pliki + `uninstall.exe` (kopia instalatora), skróty Start/pulpit (`deck.ico`), `HKCU\…\Run\Deck` = `"<dir>\deck.exe" --hidden`, `HKCU\…\Uninstall\Deck`. **Jedno okno UAC**: `deck.exe --install-elevated firewall[,vcam][,sensor]` (reguła zapory „Deck”: TCP 8443, wszystkie profile — domowe Wi-Fi bywa „publiczne” — ale tylko localsubnet i tylko ten exe).
- Odinstalowanie (`uninstall.exe --uninstall`): opcja „Usuń też ustawienia…” (domyślnie wył.), UAC → `--uninstall-elevated` (zadania czujnika, regsvr32 /u, reguła zapory, `%ProgramFiles%\Deck`, `%ProgramData%\Deck`; zablokowane pliki → po restarcie), skróty/autostart tylko jeśli wskazują na ten folder, potem znane pliki; `uninstall.exe` i **pusty** folder usuwa `cmd.exe` po zakończeniu procesu (bez `rd /s`).
- Testy bez zmian w systemie: `cargo test --release` w `installer\` (logika), `DeckSetup.exe --preview-page <0..10>` (sam podgląd strony), `--dry-run --dir <folder>` (tylko pliki), `--dry-run-uninstall --dir <folder>`.
- Niepodpisany: SmartScreen „System Windows ochronił komputer” → „Więcej informacji” → „Uruchom mimo to”; okno UAC z „Nieznany wydawca”.

## Temperatura CPU bez LibreHardwareMonitor (`cpusensor.rs`)

Prawdziwa temperatura rdzenia wymaga sterownika jądra. Używamy **PawnIO** (podpisany, open source, ten sam co w LHM/FanControl; instaluje go użytkownik ze strony https://pawnio.eu — przycisk „Pobierz PawnIO” w oknie; Deck **nie** uruchamia już winget; przyszły instalator ma go dołączać; pliki w `%ProgramFiles%\PawnIO`)
i jego modułów `src/pawnio/IntelMSR.bin` + `AMDFamily17.bin` (z `namazso/PawnIO.Modules` 0.2.12, **LGPL-2.1**, licencja obok; dołączane `include_bytes!`).
- Sterownik wpuszcza tylko administratora (`pawnio_open` → `E_ACCESSDENIED`), więc odczyt robi osobny proces **`%ProgramFiles%\Deck\deck-sensor.exe --sensor`** (kopia deck.exe, bez okna): Intel = TjMax (MSR 0x1A2) − odczyt z `IA32_PACKAGE_THERM_STATUS` (0x1B1), AMD Zen = SMN 0x59800.
  Co 2 s zapisuje `%ProgramData%\Deck\sensor.json` (`{"cpu_temp","t"}`, atomowo); kończy się, gdy główny Deck nie działa od ~6 s (mutex `status::main_mutex`). Błąd zapisuje jako `{"error"}`. Nie pisze do folderu danych użytkownika ani do deck.log.
- **`deck.exe --setup-sensor`** (z okna przez UAC, `ShellExecuteExW` + czekanie na kod wyjścia): brak PawnIO → błąd (kod 10, okno pokazuje przycisk do pawnio.eu); kopia exe do `%ProgramFiles%\Deck\deck-sensor.exe` (odmowa, gdy cel nie leży w Program Files), `%ProgramData%\Deck` z uprawnieniami (`icacls` z System32, właściciel Administratorzy), zadanie `Deck-sensor` / `Deck-sensor-test` z **definicji XML** (`schtasks /create /xml`: LogonTrigger bieżącego użytkownika, HighestAvailable, bez limitu czasu, także na baterii, IgnoreNew) wskazujące tylko na kopię w Program Files, potem start. Dziennik: `%ProgramData%\Deck\setup.log`.
- **Aktualizacja exe**: czujnik działa z kopii w Program Files, więc nie blokuje już `deck.exe`. Nowa wersja czujnika = jeszcze raz „Włącz temperaturę CPU” (zatrzymuje zadanie i podmienia kopię).
- Główny Deck przy starcie robi `schtasks /run` (pełna ścieżka, bez UAC). Sampler bierze temperaturę z `sensor.json` (świeży ≤10 s), LHM zostaje tylko jako zapas (odpowiedź max 4 MB).
- Okno: zakładka Widżety pod statystykami: przy działającym czujniku nic; inaczej przyczyna + „Włącz temperaturę CPU” (bez PawnIO także „Pobierz PawnIO”).
- **Kamera wirtualna**: „Zainstaluj kamerę wirtualną” → `deck.exe --install-vcam` (UAC) kopiuje `softcam.dll` z folderu exe do `%ProgramFiles%\Deck\` i rejestruje ją `System32\regsvr32.exe /s` stamtąd. `vcam.rs` ładuje DLL pełną ścieżką (Program Files, a gdy jej nie ma — obok exe) z `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | SYSTEM32`.

## Pozostałe moduły

- `sys.rs`: klawisze multimedialne przez `SendInput`; now-playing przez WinRT (`Media_Control`, SMTC); głośność per aplikacja i mikrofon przez WASAPI/COM
  (`each_session`, krok: 2% do 20%, potem 5%); statystyki: CPU z `GetSystemTimes`, RAM z `GlobalMemoryStatusEx`,
  GPU/temp GPU z NVML (ładowany dynamicznie przez `libloading`), temperatura CPU i zapasowo GPU z **LibreHardwareMonitor** (`http://127.0.0.1:8085/data.json`;
  gdy niedostępny: ponawianie co ~20 s, błąd logowany tylko przy zmianie przyczyny).
- `status.rs`: globalny `ST` (kod parowania, adres, liczniki urządzeń, stan kamery, motyw), `say()` = log do `deck.log` w folderze danych (kasowany po 512 KB), ścieżki (`data_path`, `program_files`, `program_data`, `system32`), `write_atomic`, tryb testowy.
  Stany kamery: 0 off, 2 łączy, 3 na żywo; serwer odświeża `cam_at` przy każdej klatce.
- `sys.rs`: menedżer SMTC trzymany w `Sampler.media` (odnawiany po ~minucie bez odczytu), `com_init` zapamiętuje tylko udane `CoInitializeEx`.
- `gui.rs` + `gui/view.rs`: okno 1080×720 (stałe `CW`/`CH`). Lewa kolumna: kod, stan, „Ukryj”, „Zainstaluj kamerę” (gdy brak), przełącznik autostartu. Prawa karta z zakładkami **Kamera** (podgląd z zaokrąglonymi rogami: przeciąganie = przesunięcie kadru, kółko = powiększenie, dwuklik = wyśrodkuj; obrót, lustro, rozdzielczość, kl./s, jakość), **Układ** (edytor siatki bloków + galeria GIF-ów), **Widżety** (co jest w bloku powiadomień i statystyk, opcje obrazu: plik / przeciągnięcie na okno, karta z cieniem, usuwanie tła, dopasowanie), **Urządzenia** (lista `allowed_ips` z „Usuń”).
  **Okna dialogowe** (`gui/dialog.rs`, `dialog::show`, `gui::confirm`, `ask_device`, `msgbox`): własne okno w kolorach motywu zamiast systemowego `MessageBox` (pasek akcentu, przyciski z podświetleniem, Enter = przycisk główny, Esc = anuluj, przeciąganie za nagłówek, zaokrąglone rogi DWM). Działa na dowolnym wątku (własna pętla komunikatów); stan każdego okna w `GWLP_USERDATA`, więc zagnieżdżone okna na jednym wątku działają. Podgląd: `deck.exe --dialog-test`.
  **Rysowanie bez dysku**: stan wymagający dysku/rejestru (`gui::Slow`: kamera zarejestrowana, czujnik, PawnIO, obraz, lista `gifs\`) odświeża timer co 1 s (`refresh` → `read_slow`); `paint` używa tylko pamięci.
  **Okno schowane (zasobnik) prawie nic nie robi**: `refresh` nie czyta wtedy dysku/rejestru (tylko dymek ikony), timer 15 ms jest włączany/wyłączany w `WM_SHOWWINDOW` (pokazanie = od razu `refresh_now`), a bufory rysowania (`BackBuf`: całe okno i sam podgląd, trzymane między klatkami) są zwalniane. `status::program_files/program_data` są pytane raz.
  Miniatury galerii to `Rc` (bez kopiowania pikseli przy każdym rysowaniu); własne GIF-y zmniejszane do `THUMB_MAX` = 128 px, miniatury usuniętych plików wypadają z pamięci. Ikona w zasobniku wraca po restarcie Eksploratora (`TaskbarCreated`).
  Kształty (karty, przyciski, kółka, przełączniki) rysuje **GDI+ z wygładzaniem** (`gui::aa_shape`, `rrect`, `dot`, `rframe`; start w `gdip_init`), tekst zwykłe GDI (ClearType); bez GDI+ zostaje zwykłe GDI.
  Kontrolki są rysowane ręcznie w `view.rs`; każdy rysunek odbudowuje listę `hits` (prostokąt → `Act`), a mysz w `gui.rs::wndproc` woła `view::down/drag_move/up/wheel/dblclick`. Akcje z oknami dialogowymi (`Post`) idą **po** zwolnieniu `RefCell` z UI (inaczej panika przy zagnieżdżonym WM_PAINT).
  Płynny podgląd: `vcam::SEQ` (numer klatki) sprawdzany co 15 ms; przy nowej klatce unieważniany jest tylko prostokąt podglądu, a `paint` rysuje wtedy sam podgląd (`view::draw_preview`). Średni czas rysowania klatki trafia do `deck.log` co ~600 klatek., tray, autostart przez `HKCU\...\Run`, pojedyncza instancja (mutex), motywy okna **lustrzane do motywów CSS** (`palette()`).
  **Instancja testowa**: `test.flag` obok exe albo `--test` (`status::is_test()`): osobny folder danych `Deck-test`, mutex, tytuł "Deck [TEST]", wpis autostartu "Deck-test", zadanie `Deck-sensor-test`.
  Okno aktualizuje się timerem; kolory zmieniają się razem z motywem wybranym na telefonie (`theme.txt`).
- Dodanie motywu = 3 miejsca: blok `html[data-theme=...]` w `ui.html`, wpis w `THEMES` w JS (`ui.html`), `THEMES` w `status.rs` + `palette()` w `gui.rs`.

## Strona na iPhonie (`ui.html`) — jeden plik, bez frameworków

- Zmienne CSS per motyw (`--bg`, `--paper`, `--line`, cienie `--sh*`, `--rad*`, ...). Motywy: `brutal` (domyślny), `aptivo`, `mono`, `zoo` (zwierzaki pixel-art), `pastel`.
  Wybór zapisuje się w `localStorage.theme` i na serwerze (`/api/theme`); po wymazaniu telefonu wraca z serwera.
- Dwa układy przez klasę na `<body>`: `plain` (domyślny, startuje zawsze bez kamery) i `cam` (siatka z kamerą po prawej).
  Układ `cam` ma mnóstwo osobnych reguł `body.cam ...` (ukryty RAM i paski, niższe klawisze) — przy zmianie siatki sprawdź oba układy.
- Siatka `#app`: kolumny/wiersze/areas w `body.plain #app` i `body.cam #app`. Obszary: `ctl` (6 klawiszy: poprz./play/dalej, wycisz + panel głośności na 2 kolumny),
  `notif` (kafelki Claude/Discord + mikrofon), `stats` (5 kafelków), `music` (okładka/tytuł/pasek/cel głośności/motyw/przełącznik układu), `cam`.
- `#app` jest `position:fixed; inset:0` (a nie `height:100%`): na iOS w trybie standalone `height:100%` kończyło się wyżej niż ekran i na dole zostawał pusty pas (**niezweryfikowane na wszystkich urządzeniach**).
  Marginesy są symetryczne (`--pv` = max z safe-area góra/dół i 20 px, `--ph` analogicznie dla boków), plus kompensacja cienia `--shx/--shy`.
  Jeśli znów "brak symetrii / puste miejsce na dole", zacznij od tego bloku.
- Gest głośności (`#vpad`): stuknięcie = głośniej, przeciąganie w górę/dół = krok co 16 px (`STEP_PX`).
- Cel głośności (`#vt`, pomarańczowy): System → aplikacje z `volume_apps`; wybór w `localStorage.target`; przycisk "wycisz" i gest działają na wybrany cel.
- Kamera: telefon `getUserMedia` → canvas → JPEG → WebSocket (patrz „Kamera wirtualna"). Kamera **nigdy nie startuje sama** (potwierdzenie w oknie), iOS wymaga zaufanego certyfikatu (inaczej `NoSecureContext`).
- Połączenie: `start()` ponawia `/api/me` co 3 s, gdy komputer niedostępny; `connect()` po zamknięciu `EventSource` sprawdza `/api/me` (401 → okno parowania, inaczej ponowienie za 3 s). `applyCfg` przelicza `layout()` tylko, gdy ustawienia się zmieniły; jedno zdarzenie `resize` (z opóźnieniem 100 ms). `cfg`, `camCfg`, `LAYOUTS`, `CHAT` są zadeklarowane na początku skryptu. Treść powiadomień zawsze jako napis i przez `esc()` (także `'`).
- Ekran nie gaśnie (Wake Lock). `user-select:none`, `touch-action:manipulation` (to panel dotykowy, nie strona).
- **Tryb demo bez serwera** (do zrzutów i sprawdzania layoutu w przeglądarce): otwórz plik/stronę z hashem
  `#demo`, `#demo-pause`, `#demo-hot`, `#demo-sleep`, `#demo-cam`, `#demo-open`, `#demo-themes`, `#demo-cat` (układ z obrazem i kolumną powiadomień; `#demo-cat-bare` bez ramki); motyw: `#theme=zoo`.
  Zrzut bez telefonu: `msedge --headless=new --window-size=896,414 --screenshot=plik.png "file:///<sciezka>/src/ui.html#demo-cat"`.
  Przydaje się do sprawdzania layoutu w oknie ~ 844×390 (iPhone poziomo). Strona zwraca `__VER__` tylko z serwera; otwierana z pliku działa w trybie demo.

## Pułapki

- Polskie znaki w `curl` na Windowsie: wiadomość do `/api/notify` podawaj przez stdin (`--data-binary @-`), inaczej 400.
- Zamknij `deck.exe` przed budowaniem nowego (plik zablokowany). Krzyżyk okna tylko chowa do zasobnika; zamyka dopiero "Zakończ".
- Powiadomienia Claude Code: hooki `Stop`/`Notification` w `~/.claude/settings.json` wołają `/api/notify`.
- Temperatura CPU działa tylko z uruchomionym LibreHardwareMonitor jako administrator (serwer web na 8085); bez niego pole pokazuje "—".

## Parowanie przez kod QR

„Dodaj telefon” → kod QR → aparat otwiera `http://<IP>:8443/?c=<kod>` w Safari → `cert.crt` (CA) → instalacja profilu → włączenie zaufania → powrót do Safari → automatyczne przejście na https i parowanie → „Tak, to mój” na PC. Sprawdzone na iPadzie i iPhonie; Android — patrz README.

## Pomysły / odłożone

Parowanie z porównaniem liczb na obu ekranach; DPAPI dla `key.pem`; wspólny sekret dla `/api/notify`; nazwy mutexów z SID + DACL; usługa Windows zamiast zadania Harmonogramu; refaktor `view.rs` (zbyt wiele argumentów → kontekst); jeden wspólny `GpGraphics`; kompresja gzip strony (nowa zależność); pamiętanie `IMMDeviceEnumerator` i nazw procesów w samplerze.
