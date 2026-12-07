# Deck

**Zamień telefon albo tablet w panel sterowania i kamerę internetową dla komputera z Windows.**

🇬🇧 [English version](README.md)

Deck to mały program na Windows (`deck.exe`: małe okno i ikona w zasobniku, napisany w Rust) oraz strona, którą otwierasz na telefonie z ekranu głównego.
Połóż telefon w uchwycie przy klawiaturze ewentualnie oprzyj o kubek i masz klawisze multimedialne, głośność, statystyki, powiadomienia i wirtualną kamerkę.
Wszystko zostaje w Twojej sieci lokalnej: bez konta, bez chmury, bez telemetrii.

<p align="center">
  <img src="docs/img/pl/theme-brutal.png" alt="Strona Decka na telefonie, motyw Brutal" width="420">
  <img src="docs/img/pl/theme-pastel.png" alt="Strona Decka na telefonie, motyw Pastel" width="420">
</p>

## Spis treści

1. [Co dostajesz](#co-dostajesz)
2. [Czego potrzebujesz](#czego-potrzebujesz)
3. [Instalacja](#instalacja)
4. [Okno Decka](#okno-decka)
5. [Dodawanie telefonu](#dodawanie-telefonu) · [iPhone / iPad](#iphone--ipad) · [Android](#android)
6. [Obsługa na telefonie](#obsługa-na-telefonie)
7. [Motywy](#motywy)
8. [Układ i widżety](#układ-i-widżety) · [Własny GIF lub obraz](#własny-gif-lub-obraz)
9. [Kamera wirtualna](#kamera-wirtualna)
10. [Powiadomienia](#powiadomienia)
11. [Temperatura CPU](#temperatura-cpu)
12. [Język](#język) · [Ustawienia i pliki](#ustawienia-i-pliki)
13. [Rozwiązywanie problemów](#rozwiązywanie-problemów)
14. [Aktualizacja i odinstalowanie](#aktualizacja-i-odinstalowanie) · [Co nowego](#co-nowego)
15. [Bezpieczeństwo](#bezpieczeństwo) · [Budowanie ze źródeł](#budowanie-ze-źródeł) · [Licencja](#licencja)

## Co dostajesz

- **Klawisze multimedialne**: poprzedni, odtwarzaj/pauza, następny, wyciszenie.
- **Głośność** całego systemu **i pojedynczych aplikacji** (Spotify, Firefox, … do ustawienia).
- **Aktualny utwór** z paskiem postępu.
- **CPU / GPU / RAM**: użycie i temperatury.
- **Kafelki powiadomień**: mikrofon, Discord i „Claude Code skończył”.
- **Kamera telefonu jako wirtualna kamerka**: „Deck Virtual Camera” widać w Discordzie, Teams, Zoomie, OBS… (OBS nie jest potrzebny).
- **Osiem motywów** (większość w trybie jasnym i ciemnym, plus suwak jasności), edytor **układu** przeciągnij-i-upuść oraz własny **GIF lub obraz** na ekranie telefonu.
- **Dwa języki**, polski i angielski.

## Czego potrzebujesz

- Komputer z **Windows 10 lub 11 (64-bitowy)**.
- **Telefon lub tablet** z nowoczesną przeglądarką: **Safari** na iPhonie/iPadzie, **Chrome** na Androidzie.
- Komputer i telefon w **tej samej sieci Wi-Fi / lokalnej**.

## Instalacja

1. Pobierz **`DeckSetup.exe`** z [najnowszego wydania](https://github.com/PiotrZurynski/deck/releases/latest).
2. Uruchom go. Instalator **nie jest jeszcze podpisany cyfrowo**, więc SmartScreen pokaże *„System Windows ochronił komputer”*. Kliknij **Więcej informacji → Uruchom mimo to**.
   Plik możesz najpierw sprawdzić: porównaj `Get-FileHash .\DeckSetup.exe` z sumą SHA-256 z opisu wydania.
3. Wybierz język flagami w prawym górnym rogu, potem składniki:
   - **kamera wirtualna** (wymaga uprawnień administratora),
   - **temperatura CPU** (wymaga darmowego sterownika PawnIO, patrz [Temperatura CPU](#temperatura-cpu)),
   - **uruchamianie z Windows**,
   - **skrót na pulpicie**.
4. Zakończ. Windows zapyta **raz** o uprawnienia administratora: instalator dodaje regułę zapory (TCP 8443, **tylko sieć lokalna**, tylko dla Decka) i rejestruje kamerę.
5. Deck uruchomi się i schowa w **zasobniku** (ikony obok zegara).

Wolisz zbudować sam? Zobacz [Budowanie ze źródeł](#budowanie-ze-źródeł).

## Okno Decka

<p align="center"><img src="docs/img/pl/win-camera.png" alt="Okno Decka" width="640"></p>

**Lewa kolumna**

| Element | Co robi |
|---|---|
| **Flagi** (u góry) | Przełączają język okna, menu zasobnika i strony na telefonie. |
| **Dodaj telefon** | Otwiera parowanie na 2 minuty i pokazuje kod QR oraz 6-cyfrowy kod. |
| **Lampki stanu** | Telefon połączony lub nie, kamera włączona lub nie, czy kamera wirtualna jest zainstalowana, ile urządzeń zatwierdzono. |
| **Ukryj do zasobnika** | Chowa okno. Zamknięcie krzyżykiem też tylko chowa; żeby naprawdę wyjść, użyj ikony w zasobniku → **Zakończ**. |
| **Uruchamiaj z Windows** | Przy logowaniu Deck startuje schowany w zasobniku. |
| **Zainstaluj kamerę wirtualną** | Widoczne tylko, gdy kamera nie jest jeszcze zainstalowana. |
| **Motyw** (kolorowe kółka) | Zmienia wygląd okna i strony na telefonie. Patrz [Motywy](#motywy). |

**Prawa karta, cztery zakładki**

| Zakładka | Do czego służy |
|---|---|
| **Kamera** | Podgląd kamery telefonu i jej ustawienia. Patrz [Kamera wirtualna](#kamera-wirtualna). |
| **Układ** | Rozmieszczenie bloków na stronie telefonu, wybór gotowego GIF-a. Patrz [Układ i widżety](#układ-i-widżety). |
| **Widżety** | Co jest w blokach powiadomień i statystyk, własny GIF lub obraz, **temperatura CPU**. |
| **Urządzenia** | Telefony i tablety, które mogą sterować tym komputerem. **Usuń** odbiera dostęp. |

**Ikona w zasobniku**: kliknij prawym przyciskiem, żeby wybrać *Pokaż okno*, *Uruchamiaj z Windows* lub *Zakończ*.

## Dodawanie telefonu

Telefon i komputer muszą być w **tej samej sieci Wi-Fi**.

1. W oknie Decka kliknij **Dodaj telefon**. Pojawi się **kod QR** i 6-cyfrowy kod (ważne 2 minuty).
2. Zeskanuj kod QR **aparatem telefonu**. W przeglądarce otworzy się krótka strona konfiguracji.
3. **Zainstaluj certyfikat** (jednorazowo, kroki niżej). Deck tworzy własny, mały lokalny urząd certyfikacji, żeby strona mogła działać przez HTTPS, czego wymaga kamera.
4. Po powrocie do przeglądarki strona sama przejdzie do Decka. Kod z QR wpisuje się za Ciebie.
5. Na komputerze pojawi się okno **„Czy to Twój telefon lub tablet?”**. Kliknij **Tak, to mój**. (Kliknij **Nie**, jeśli nie rozpoznajesz urządzenia; zostanie wtedy zablokowane na 10 minut.)
6. Na telefonie otworzy się strona Decka. Dodaj ją do ekranu głównego, żeby działała na pełnym ekranie.

Każde nowe urządzenie trzeba zatwierdzić na komputerze, nawet gdy zna już kod.

<p align="center"><img src="docs/img/pl/dialog-approve.png" alt="Okno zatwierdzania urządzenia na komputerze" width="400"></p>

### iPhone / iPad

<p align="center">
  <img src="docs/img/pl/setup-ios.png" alt="Strona konfiguracji na iPhonie" width="260">
  <img src="docs/img/pl/pair.png" alt="Ekran parowania" width="480">
</p>

Używaj **Safari** (inne przeglądarki na iOS nie potrafią zainstalować certyfikatu).

1. Na stronie konfiguracji stuknij **Pobierz certyfikat** i zezwól na profil konfiguracji.
2. Otwórz **Ustawienia → Pobrano profil → Zainstaluj** (wpisz kod urządzenia) → **Zainstaluj**.
3. Otwórz **Ustawienia → Ogólne → Informacje → Ustawienia zaufania certyfikatów** (na samym dole) i włącz pełne zaufanie dla **Deck**.
   Ta pozycja pojawia się dopiero po zainstalowaniu profilu.
4. Wróć do Safari. Strona sama przejdzie dalej i sparuje się; na komputerze potwierdź **Tak, to mój**.

**Dodaj Decka do ekranu początkowego** (po sparowaniu):

1. W Safari stuknij przycisk **Udostępnij** (kwadrat ze strzałką).
2. Przewiń w dół i stuknij **Do ekranu początkowego**, zostaw nazwę **Deck**, stuknij **Dodaj**.
3. Otwórz Decka z nowej ikony. Działa na **pełnym ekranie**, bez pasków Safari.
4. **Obróć telefon do poziomu** (wyłącz blokadę orientacji). Układ jest zaprojektowany na poziom. Ekran nie gaśnie, dopóki Deck jest otwarty.

> **Warto wiedzieć:** na iOS aplikacja z ekranu początkowego ma własny magazyn danych, osobny od Safari. Jeśli ikona znowu pokaże ekran **„Sparuj z komputerem”**,
> to normalne. Na komputerze kliknij **Dodaj telefon** i wpisz nowy 6-cyfrowy kod (albo zeskanuj kod QR jeszcze raz), potem potwierdź **Tak** na komputerze.
> Certyfikatu nie musisz instalować ponownie.

### Android

Działa tak samo: pobierz certyfikat, zainstaluj go jako **certyfikat CA** (Android wymaga do tego ustawionej blokady ekranu), kontynuuj.
Menu Chrome **⋮ → Dodaj do ekranu głównego** daje aplikację na pełnym ekranie.
Sprawdzone na emulatorze Androida 15, jeszcze nie na prawdziwym telefonie. Szczegóły i wskazówki: [docs/ANDROID.md](docs/ANDROID.md) (po angielsku).

<p align="center"><img src="docs/img/android-setup.png" alt="Strona konfiguracji w Chrome na Androidzie" width="240"></p>

### Kolejne telefony, usuwanie telefonu

Powtórz kroki dla każdego telefonu lub tabletu. Widać je w zakładce **Urządzenia**; **Usuń** odbiera dostęp wybranemu urządzeniu.

## Obsługa na telefonie

| Kafelek | Co robi |
|---|---|
| **Poprz. / Play / Dalej** | Klawisze multimedialne dla tego, co gra na komputerze. |
| **Wyciszenie** | Wycisza wybrany cel głośności (patrz niżej). |
| **Głośność** | **Stuknięcie** = głośniej. **Przeciągnięcie w górę lub w dół** = głośniej lub ciszej, krokami. |
| **Aktualny utwór** | Okładka, tytuł, wykonawca i postęp utworu. |
| **Cel głośności** (pomarańczowy przycisk) | Stuknij, żeby przełączać **System** i Twoje aplikacje (Spotify, Firefox, …). Głośność i wyciszenie działają wtedy na ten cel. |
| **Przycisk palety** | Otwiera wybór motywu. |
| **Przycisk siatki** | Przełącza na **układ z kamerą** (najpierw pyta, patrz [Kamera wirtualna](#kamera-wirtualna)). |
| **Mikrofon** | Wycisza / włącza Twój mikrofon. |
| **Discord / Claude** | Kafelki powiadomień. Plakietka pokazuje, że coś przyszło; stuknij kafelek, żeby przeczytać, potem **Zamknij** lub **Wyczyść** (zdejmuje plakietkę). |
| **CPU, CPU °C, GPU, GPU °C, RAM** | Paski z wartościami na żywo. |

Którymi aplikacjami steruje przycisk głośności, ustawia się w konfiguracji (`volume_apps`, patrz [Ustawienia i pliki](#ustawienia-i-pliki)).

## Motywy

Deck ma **osiem motywów** (sześć z nich w wersji jasnej i ciemnej, patrz [Tryb jasny i ciemny](#tryb-jasny-i-ciemny)). Zmieniają kolory i charakter strony na telefonie oraz okna na komputerze.
Wybierzesz je **kolorowymi kółkami** w oknie Decka (lewa kolumna, *Motyw*) albo **przyciskiem palety** na telefonie. Oba miejsca są zsynchronizowane.

<table>
<tr>
<td align="center"><img src="docs/img/pl/theme-brutal.png" width="420"><br><b>Brutal</b> (domyślny)<br><sub>Odważny żółty, róż i zieleń, grube obwódki, twarde cienie.</sub></td>
<td align="center"><img src="docs/img/pl/theme-aptivo.png" width="420"><br><b>Aptivo</b><br><sub>Ciepły krem z koralem i miętą, spokojniejszy.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/pl/theme-mono.png" width="420"><br><b>Mono</b><br><sub>Czerń i biel, jak drukowana kartka.</sub></td>
<td align="center"><img src="docs/img/pl/theme-zoo.png" width="420"><br><b>Zoo</b><br><sub>Świeże zielenie, a po paskach statystyk jeżdżą małe zwierzaki z pikseli.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/pl/theme-pastel.png" width="420"><br><b>Pastel</b><br><sub>Delikatny liliowy, róż i mięta, zaokrąglony i lekki.</sub></td>
<td align="center"><img src="docs/img/pl/theme-night.png" width="420"><br><b>Night</b><br><sub>Ciemny granat ze stonowanymi przyciskami, nie męczy oczu wieczorem. Ciemny na telefonie i w oknie na komputerze.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/pl/theme-holiday.png" width="420"><br><b>Święta</b><br><sub>Ciemna zieleń z lampkami i śniegiem. Lampki i śnieg można dodać też do obrazu z kamery.</sub></td>
<td align="center"><img src="docs/img/pl/theme-custom.png" width="420"><br><b>Własny</b><br><sub>Twoje kolory: ostatnie kółko (z plusem).</sub></td>
</tr>
</table>

### Tryb jasny i ciemny

Sześć motywów (**Brutal, Aptivo, Mono, Zoo, Pastel i Własny**) ma wersję **jasną** i **ciemną**. Przełączasz je przyciskami **słońca** (jasny) i **księżyca** (ciemny) obok napisu *Motyw* w oknie Decka albo na górze wyboru motywu na telefonie. Wybór jest zapamiętany i wspólny dla telefonu i okna na komputerze, a zmiana motywu zachowuje tryb. **Night** jest zawsze ciemny, a **Święta** zostają świąteczne, więc nie mają przełącznika.

<p align="center"><img src="docs/img/pl/dark-themes.png" alt="Sześć ciemnych wersji motywów" width="720"></p>

W motywie **Własny** ciemną wersję Deck liczy z Twoich kolorów (tło i karty przyciemnione, tekst rozjaśniony, akcenty przygaszone), więc nie musisz wybierać drugiego zestawu.

### Jasność

Pod motywami jest suwak **Jasność** (od 30 do 100%), w oknie Decka i w wyborze motywu na telefonie. Przyciemnia cały program, stronę na telefonie i okno, na wieczór albo do ciemnego pokoju. Jest zapisywany i wspólny dla telefonu i komputera. Przyda się, gdy nawet tryb ciemny jest za jasny.

<p align="center"><img src="docs/img/pl/theme-picker.png" alt="Wybór motywu na telefonie z przyciskami słońca i księżyca oraz suwakiem jasności" width="520"></p>

**Motyw własny.** Kliknij ostatnie kółko (z **+**). Pojawi się karta z pięcioma próbkami kolorów: **Tło, Karty, Tekst, Akcent, Akcent 2**.
Kliknij próbkę, żeby otworzyć wybór koloru. Resztę palety (czytelne kolory tekstu itd.) Deck wylicza sam.

**Motyw Święta i kamera.** W zakładce **Kamera** pojawia się wiersz **Ozdoby** (*Brak / Lampki / Lampki + śnieg*) z wyborem efektów świetlnych.
Ozdoby są rysowane na obrazie z kamery, więc widać je także w Discordzie.

## Układ i widżety

### Układ

<p align="center"><img src="docs/img/pl/win-layout.png" alt="Zakładka Układ" width="640"></p>

Zakładka **Układ** to mały edytor strony telefonu. Strona jest siatką bloków:
**Klawisze, Głośność, Muzyka, Powiadomienia, Statystyki i GIF**.

- **Gotowe układy** na górze: *Domyślny*, *GIF*, *Minimalny*, *Tylko klawisze*.
- **Przeciągnij** blok, żeby go przesunąć. Upuszczenie na **inny blok** **zamienia** je miejscami (zielone obrysy pokazują, gdzie trafi każdy z nich).
- Przeciągnij **ciemny róg** bloku, żeby zmienić rozmiar. Blok nie może być mniejszy niż jego minimum.
- **×** ukrywa blok. Ukryte bloki pojawiają się w wierszu **Ukryte, kliknij, żeby dodać**; kliknij jeden, żeby wstawić go w wolne miejsce.
- Edytor rysuje telefon w proporcjach **Twojego** telefonu (poznaje je, gdy telefon jest połączony), razem z bezpiecznymi marginesami ekranu.
  **Automatyczne marginesy ekranu** są domyślnie włączone; wyłącz je, żeby ustawić cztery marginesy ręcznie.

### Widżety

<p align="center"><img src="docs/img/pl/win-widgets.png" alt="Zakładka Widżety" width="640"></p>

Zakładka **Widżety** decyduje, co jest w blokach.

**Blok powiadomień**: włączasz lub wyłączasz kafelki **Mikrofon**, **Discord**, **Claude** i **Messenger / Facebook** (patrz [Powiadomienia](#powiadomienia)).
*Przy GIF-ie* może ułożyć kafelki wokół Twojego GIF-a (*L* lub *Odwr. L*) zamiast w osobnym bloku.

**Blok statystyk**: wybierasz, które z **CPU (użycie), CPU (temperatura), GPU (użycie), GPU (temperatura), RAM** są pokazane.
Na dole zakładki jest też przycisk włączający **temperaturę CPU**, patrz [Temperatura CPU](#temperatura-cpu).

**Blok GIF / obraz**: patrz niżej.

### Własny GIF lub obraz

Na ekranie telefonu możesz umieścić animowany GIF albo obrazek.

1. Otwórz zakładkę **Widżety** → **Blok GIF / obraz** → **Wybierz plik…**, albo po prostu **przeciągnij plik na okno Decka**.
   Działają pliki GIF, PNG, JPG i WebP do **12 MB**.
2. Jeśli jest miejsce, do układu zostanie dodany **blok GIF** (jeśli nie ma, zmniejsz lub ukryj inny blok). Powiększysz go w zakładce **Układ**.
3. Opcje obrazu:
   - **Zaokrąglona karta z cieniem**: kładzie obrazek na karcie, jak pozostałe bloki.
   - **Usuń tło (GIF)**: wycina jednolite tło GIF-a. Jeśli zostają resztki, zwiększ suwak **Tolerancja**.
   - **Dopasowanie**: **Cały** pokazuje cały obrazek, **Wypełnij** wypełnia blok i przycina brzegi.
4. **Usuń obraz** zdejmuje go z powrotem.

**Gotowe GIF-y.** Zakładka **Układ** ma galerię sześciu małych scenek z pikseli (choinka, bałwan, kawa, radio, duszek, króliczek). Kliknij jedną, żeby jej użyć.
Kafelek **+** otwiera folder, do którego wrzucisz **własne pliki GIF**, żeby też były w galerii; **×** na własnym GIF-ie usuwa plik po potwierdzeniu.

## Kamera wirtualna

Użyj kamery telefonu jako kamerki w komputerze. Wysyłany jest **tylko obraz**, bez dźwięku: Twój zwykły mikrofon działa tak jak zawsze.

<p align="center"><img src="docs/img/discord-camera.png" alt="Deck Virtual Camera wybrana w Discordzie, z obrazem z telefonu" width="560"></p>

1. **Zainstaluj** kamerę wirtualną w instalatorze albo później przyciskiem **Zainstaluj kamerę wirtualną** w oknie Decka (raz wymaga uprawnień administratora).
2. Na telefonie stuknij **przycisk siatki**, potem **Włącz**. Telefon poprosi o zgodę na kamerę. **Kamera nigdy nie włącza się sama.**
3. W Discordzie, Teams, Zoomie, OBS … wybierz kamerę **„Deck Virtual Camera”**.

<p align="center"><img src="docs/img/pl/win-camera.png" alt="Zakładka Kamera" width="640"></p>

Zakładka **Kamera** pokazuje podgląd i pozwala dopasować obraz:

| Ustawienie | Opcje |
|---|---|
| Przesuwanie kadru | **Przeciągnij** obraz. **Kółko myszy** = powiększenie, **dwuklik** = wyśrodkowanie. |
| **Obrót** | 0°, 90°, 180°, 270° |
| **Powiększenie** | ×1,00 i więcej (suwak) |
| **Lustro** | odbija obraz |
| **Rozdzielczość** | 540p, 720p, 1080p |
| **Klatki/s** | 15, 24, 30, 60 |
| **Jakość** | suwak (jakość JPEG) |
| **Reset kadru** | wraca do domyślnego położenia i powiększenia |

Jeśli po zmianie rozdzielczości obraz zniknie w Discordzie, wybierz tam kamerę jeszcze raz.
Kamerę wyłączysz tym samym **przyciskiem siatki** na telefonie.

## Powiadomienia

Deck potrafi pokazać kafelek z plakietką, gdy coś się wydarzy. Czyta **powiadomienia Windows**, więc muszą być włączone w Windows
(Ustawienia → System → Powiadomienia). Gdy są wyłączone, zakładka **Widżety** pokazuje ostrzeżenie z przyciskiem otwierającym właściwą stronę ustawień Windows.

| Kafelek | Stan |
|---|---|
| **Mikrofon** | Działa. Wycisza / włącza Twój mikrofon. |
| **Discord** | Działa. Włącz w Windows *Powiadomienia* dla Discorda; żeby nie wyskakiwały okienka, wyłącz tylko *Pokazuj banery*. |
| **Claude** | Działa z hookami Claude Code, patrz niżej. |
| **Messenger / Facebook** | **Jeszcze nie działa.** Jest domyślnie **wyłączony**. Pracujemy nad tym. |

> **Nie używasz Claude Code?** Wyłącz kafelek **Claude** w zakładce **Widżety** (*Blok powiadomień*). Ekran będzie czystszy, a reszta dostanie więcej miejsca.
> To samo dotyczy każdego innego kafelka, którego nie potrzebujesz.

### Powiadomienia z Claude Code (opcjonalnie)

Dodaj hooki `Stop` i `Notification` w `~/.claude/settings.json`. Wysyłają one krótką wiadomość do Decka (działa tylko z tego samego komputera):

```json
{
  "hooks": {
    "Stop": [
      { "hooks": [ { "type": "command",
        "command": "printf '%s' '{\"app\":\"claude\",\"msg\":\"Gotowe\"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify" } ] }
    ],
    "Notification": [
      { "hooks": [ { "type": "command",
        "command": "printf '%s' '{\"app\":\"claude\",\"msg\":\"Czeka na Ciebie\"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify" } ] }
    ]
  }
}
```

Wiadomość przekazuj przez stdin (`@-`): polskie znaki w argumencie `curl` na Windowsie dają błąd. Jeśli zmieniłeś port Decka, zmień go też tutaj.

## Temperatura CPU

Odczyt prawdziwej temperatury procesora wymaga sterownika jądra, więc jest **domyślnie wyłączony**; bez niego Deck pokazuje „—” na pasku CPU °C.
Deck używa podpisanego sterownika open source [PawnIO](https://pawnio.eu).

**Włącz w oknie Decka:**

1. Otwórz zakładkę **Widżety** i spójrz na dół: widnieje tam **Temperatura CPU: nie skonfigurowana**.
2. Jeśli **PawnIO** nie jest jeszcze zainstalowany, kliknij **Pobierz PawnIO** (otworzy się pawnio.eu) i zainstaluj go.
3. Kliknij **Włącz temperaturę CPU** i zezwól na jedno okno z uprawnieniami administratora.

Możesz też zaznaczyć **temperaturę CPU** w instalatorze. Deck trzyma wtedy mały program pomocniczy (`deck-sensor`) w `Program Files`, który odczytuje wartość jako administrator, więc sam Deck nie musi działać z podwyższonymi uprawnieniami.

**Wartości GPU** (użycie i temperatura) są czytane przez sterownik NVIDIA, więc widać je na kartach graficznych NVIDIA. Na innych kartach paski GPU pokazują „—”.

## Język

Flagi w prawym górnym rogu okna Decka przełączają język **okna**, **menu zasobnika** i **strony na telefonie** (telefon przeładuje się sam).
Instalator i strona konfiguracji na telefonie mają własne flagi; język wybrany w instalatorze jest przekazywany Deckowi.
Domyślnie Deck używa języka Windows.

## Ustawienia i pliki

Wszystko, co Deck zapisuje, leży w **`%LOCALAPPDATA%\Deck\`** (wklej to w pasek adresu Eksploratora):
konfiguracja, lista zatwierdzonych urządzeń, certyfikaty, Twój obraz, Twoje GIF-y (`gifs\`) i dziennik (`deck.log`).
Zwykle niczego nie edytujesz ręcznie. Kilka opcji jest w `config.toml`; patrz [`config.example.toml`](config.example.toml):

| Opcja | Znaczenie |
|---|---|
| `port` | Port HTTPS (domyślnie 8443). Wymaga restartu. Po zmianie reguła zapory dla 8443 już nie pasuje. |
| `volume_apps` | Aplikacje, którymi przycisk głośności steruje obok *System*, np. `["Spotify", "Firefox"]`. |
| `allowed_ips` | Zatwierdzone urządzenia. Uzupełnia je przycisk **Tak, to mój**; usuniesz je przyciskiem **Usuń** w zakładce **Urządzenia**. |

Plik przeładowuje się po zapisaniu.

## Rozwiązywanie problemów

| Problem | Co spróbować |
|---|---|
| **Telefon nie otwiera strony** | Ta sama sieć Wi-Fi? Sieci gościnne i „izolacja klientów” w routerze to blokują. Wyłącz VPN na telefonie. Sprawdź, czy Deck działa (ikona w zasobniku) i czy Zapora Windows ma regułę **Deck** (tworzy ją instalator). |
| **Strona konfiguracji ciągle czeka** | Certyfikat nie jest jeszcze zaufany. **iPhone:** profil zainstalowany *i* włączony przełącznik w *Ustawieniach zaufania certyfikatów*. **Android:** *Zaufane dane logowania → Użytkownik* zawiera Decka; używaj Chrome. |
| **„Sparuj z komputerem” prosi o kod** | Kliknij **Dodaj telefon** na komputerze po świeży kod (ważny 2 minuty). Po 5 błędnych kodach urządzenie jest blokowane na 10 minut. |
| **Brak okna „Czy to Twój telefon?” na komputerze** | Pojawia się na ekranie komputera, na którym działa Deck. Sprawdź, czy okno nie schowało się za innym. |
| **Ikona na ekranie początkowym znowu prosi o kod (iPhone)** | Normalne na iOS, patrz uwaga w [iPhone / iPad](#iphone--ipad). Sparuj jeszcze raz. |
| **Kamery nie ma w Discordzie / Zoomie** | Zainstaluj kamerę wirtualną (okno Decka → *Zainstaluj kamerę wirtualną*), uruchom ponownie aplikację, która ma jej używać, i wybierz **Deck Virtual Camera**. Obraz widać tylko przy włączonej kamerze telefonu. |
| **Obraz z kamery zniknął** | Po zmianie rozdzielczości wybierz kamerę jeszcze raz w Discordzie. |
| **CPU °C pokazuje „—”** | Zobacz [Temperatura CPU](#temperatura-cpu). |
| **Brak kafelków powiadomień** | Powiadomienia Windows muszą być włączone, patrz [Powiadomienia](#powiadomienia). Messenger / Facebook jeszcze nie działa. |
| **SmartScreen blokuje instalator** | Jest niepodpisany: **Więcej informacji → Uruchom mimo to**, a sumę SHA-256 porównaj ze stroną wydania. |
| **„Serwer nie może działać na 0.0.0.0:8443”** | Inna kopia Decka lub inny program używa portu. Zamknij go albo ustaw inny `port` w `config.toml`. |

Nadal nie działa? Zajrzyj do `%LOCALAPPDATA%\Deck\deck.log` i [otwórz zgłoszenie](https://github.com/PiotrZurynski/deck/issues).
Przed wklejeniem usuń z dziennika wszystko, co prywatne.

## Aktualizacja i odinstalowanie

- **Aktualizacja:** pobierz nowy `DeckSetup.exe` i uruchom go. Znajdzie istniejącą instalację; parowanie, certyfikaty i ustawienia zostają.
- **Odinstalowanie:** *Ustawienia → Aplikacje → Zainstalowane aplikacje → Deck → Odinstaluj*. Zapyta, czy usunąć też Twoje ustawienia (domyślnie nie). Usuwa regułę zapory, kamerę wirtualną i program pomocniczy.

## Co nowego

**0.1.2**
- **Tryb jasny i ciemny** dla motywów Brutal, Aptivo, Mono, Zoo, Pastel i Własny: przyciski **słońca** i **księżyca** obok kółek motywów w oknie Decka i na górze wyboru motywu na telefonie (patrz [Tryb jasny i ciemny](#tryb-jasny-i-ciemny)).
- Suwak **Jasność** pod motywami przyciemnia cały program (od 30 do 100%), na telefonie i w oknie na komputerze.
- Wybór motywu na telefonie trzymanym poziomo jest bardziej zwarty, więc wszystko mieści się na małym ekranie.

**0.1.1**
- Nowy motyw **Night**: ciemny granat ze stonowanymi przyciskami, nie męczy oczu wieczorem. Działa na stronie na telefonie i w oknie na komputerze (patrz [Motywy](#motywy)).
- Wybór motywu w oknie Decka to teraz dwa rzędy po pięć kółek, więc mieści się wszystkich osiem motywów.

**0.1.0**
- Pierwsze publiczne wydanie.

## Bezpieczeństwo

Deck działa **tylko w sieci lokalnej**. Parowanie jest zamknięte, dopóki nie klikniesz **Dodaj telefon**, a **każde urządzenie trzeba zatwierdzić na komputerze**.
Urząd certyfikacji, który Deck tworzy dla HTTPS, leży na Twoim komputerze, a jego klucz prywatny nigdy go nie opuszcza; z telefonu możesz go usunąć w każdej chwili.
**Nie przekierowuj portu do Internetu.** Szczegóły i zgłaszanie luk: [SECURITY.md](SECURITY.md).

## Budowanie ze źródeł

Wymagania: Windows 10/11, [Rust](https://rustup.rs) (stable, edycja 2024), Visual Studio 2022 Build Tools (MSVC, „Programowanie aplikacji klasycznych w C++”).

```powershell
cargo build --release          # deck.exe -> target\release\deck.exe
cargo test --release
```

DLL kamery wirtualnej buduje się z `third_party/softcam` (MSBuild, x64 Release) i kładzie w `third_party/softcam/bin/softcam.dll`.
Instalator: `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1` (buduje `deck.exe`, dołącza `softcam.dll` i bibliotekę VC++,
uruchamia testy instalatora i wypisuje SHA-256 pliku `DeckSetup.exe`). Skrypt ukrywa ścieżki z Twojego dysku w binarkach (`--remap-path-prefix`).
Notatki o architekturze dla współtwórców: [docs/ARCHITECTURE.pl.md](docs/ARCHITECTURE.pl.md). Jak współtworzyć: [CONTRIBUTING.md](CONTRIBUTING.md).

Interfejs telefonu możesz obejrzeć bez budowania: otwórz `src/ui.html#demo` w przeglądarce (warianty: `#demo-cat`, `#demo-themes`; dodaj `&lang=en` dla angielskiego i `&theme=zoo` dla motywu).

## Licencja

[MIT](LICENSE). Składniki zewnętrzne i ich licencje: [THIRD-PARTY.md](THIRD-PARTY.md).
