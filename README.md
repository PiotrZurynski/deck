# Deck

**Turn a phone or tablet into a control panel and a webcam for your Windows PC.**

🇵🇱 [Wersja polska](README.pl.md)

Deck is a small Windows program (`deck.exe`, a tiny window + tray icon, written in Rust) plus a web page that you open on your phone from the home screen.
Put the phone in a holder next to your keyboard and get:

- **Media keys** — play/pause, next/previous, mute
- **Volume** of the whole system **and of single apps** (Spotify, Firefox, … — configurable)
- **Now playing** with a progress bar
- **CPU / GPU / RAM stats** and temperatures
- **Notification tiles** — Discord, Messenger, and "Claude Code finished" (via hooks)
- **Microphone mute** toggle
- **The phone camera as a virtual webcam** — "Deck Virtual Camera" shows up in Discord, Teams, Zoom, OBS… (no OBS required)
- Themes, a drag-and-drop layout editor on the PC, your own GIF/image on the phone screen
- **Two languages (English / Polish)** — pick with the flags in the Deck window, in the installer and on the phone setup page

Everything stays on your local network. No account, no cloud, no telemetry.

<p align="center">
  <img src="docs/img/window-en.png" alt="The Deck window on the PC" width="560"><br>
  <sub>The Deck window on the PC</sub>
</p>
<p align="center">
  <img src="docs/img/phone-en.png" alt="The phone page (landscape, two of the themes)" width="400">
  <img src="docs/img/themes-en.png" alt="The phone page (landscape, two of the themes)" width="400"><br>
  <sub>The phone page (landscape, two of the themes)</sub>
</p>

## Install (Windows 10/11)

1. Download **`DeckSetup.exe`** from the [latest release](../../releases/latest).
2. Run it. The installer is **not code-signed** yet, so SmartScreen shows *"Windows protected your PC"* → click **More info → Run anyway**.
   (Check the SHA-256 listed in the release: `Get-FileHash .\DeckSetup.exe`.)
3. Pick the components (virtual camera, CPU temperature, autostart) and finish. Deck starts and sits in the tray.
4. Allow Deck through the Windows Firewall when asked (private network only, same subnet only).

Prefer to build it yourself? See [Build from source](#build-from-source).

## Pair your phone

Your phone and PC must be on the **same Wi-Fi/LAN**.

1. In the Deck window click **Add phone**. A **QR code** and a 6-digit code appear (valid for 2 minutes).
2. Scan the QR code with the phone's camera. It opens a short setup page.
3. **Install the certificate** (one-time, see below for your system) — Deck creates its own local certificate authority so that the
   page can be served over HTTPS (needed for the camera).
4. Back in the browser the page redirects to HTTPS and asks for the code. Enter it.
5. On the PC a dialog **"Is this your phone?"** appears — click **Yes**.
6. Add the page to the home screen so it opens full-screen, in landscape.

### iPhone / iPad

1. Safari → download the profile → *Settings → Profile Downloaded → Install*.
2. *Settings → General → About → **Certificate Trust Settings*** → enable full trust for **Deck**.
   (This entry appears only after the profile is installed.)
3. Open the page again, enter the code, then **Share → Add to Home Screen**.

### Android

Works the same way: download the certificate, install it as a **CA certificate** (Android needs a screen lock set for this), then continue. Verified on the Android 15 emulator, not yet on a physical phone — details and tips in [docs/ANDROID.md](docs/ANDROID.md).

## Virtual camera

1. Install the virtual camera in the installer (or later with **Install virtual camera** in the Deck window; needs administrator rights).
2. On the phone open the layout with the camera → **Enable**. The phone asks for camera permission; the camera never starts on its own.
3. In Discord / Teams / Zoom / OBS choose the camera **"Deck Virtual Camera"**.
   A small preview is shown in the Deck window on the PC (rotation, mirror, zoom, resolution and quality are adjustable).

## CPU temperature (optional)

Reading the real CPU temperature needs a kernel driver. Deck uses the signed open-source [PawnIO](https://pawnio.eu) driver.
Install it from pawnio.eu, then click **Enable CPU temperature** in the Deck window (one UAC prompt). Without it Deck simply shows "—".

## Claude Code notifications (optional)

Add `Stop` and `Notification` hooks to `~/.claude/settings.json` that POST to Deck (works from this PC only):

```bash
printf '%s' '{"app":"claude","msg":"Done"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify
```

Pass the message on stdin (`@-`); non-ASCII characters in a curl argument break on Windows.

## Language

The 🇵🇱 / 🇬🇧 flags in the top-right corner of the Deck window switch the language of the window and of the phone page (the phone reloads by itself).
By default Deck follows the Windows display language. The installer has its own flags in the header; the language picked there is handed over to Deck.

## Configuration

User data lives in `%LOCALAPPDATA%\Deck\`. You normally never edit anything by hand — see [`config.example.toml`](config.example.toml)
for the few options (`port`, `allowed_ips`, `volume_apps`, …). The file reloads when saved.

## Security

Local network only, pairing is opt-in and every device has to be approved on the PC. **Do not forward the port to the Internet.**
Details and how to report a vulnerability: [SECURITY.md](SECURITY.md).

## Build from source

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable, edition 2024), Visual Studio 2022 Build Tools (MSVC, "Desktop development with C++").

```powershell
cargo build --release          # deck.exe -> target\release\deck.exe
cargo test --release
```

The virtual camera DLL is built from `third_party/softcam` (MSBuild, x64 Release) and placed in `third_party/softcam/bin/softcam.dll`.
The installer is built with `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1` (builds `deck.exe`, bundles `softcam.dll`
and the VC++ runtime, runs the installer tests, prints the SHA-256 of `DeckSetup.exe`).
Architecture notes for contributors: [docs/ARCHITECTURE.pl.md](docs/ARCHITECTURE.pl.md) (Polish).

You can look at the phone UI without building anything: open `src/ui.html#demo` in a browser (try `#demo-cat`, `#demo-themes`; add `&lang=pl` for Polish).

## License

[MIT](LICENSE). Third-party components and their licenses: [THIRD-PARTY.md](THIRD-PARTY.md).
