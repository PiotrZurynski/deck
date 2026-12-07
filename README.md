# Deck

**Turn a phone or tablet into a control panel and a webcam for your Windows PC.**

🇵🇱 [Wersja polska](README.pl.md)

Deck is a small Windows program (`deck.exe`: a tiny window plus a tray icon, written in Rust) and a web page that you open on your phone from the home screen.
Put the phone in a holder next to your keyboard and you get media keys, volume, stats, notifications and a virtual webcam. Everything stays on your local network: no account, no cloud, no telemetry.

<p align="center">
  <img src="docs/img/en/theme-brutal.png" alt="The Deck page on a phone, Brutal theme" width="420">
  <img src="docs/img/en/theme-pastel.png" alt="The Deck page on a phone, Pastel theme" width="420">
</p>

## Contents

1. [What you get](#what-you-get)
2. [What you need](#what-you-need)
3. [Install](#install)
4. [The Deck window](#the-deck-window)
5. [Add your phone](#add-your-phone) · [iPhone / iPad](#iphone--ipad) · [Android](#android)
6. [Using Deck on the phone](#using-deck-on-the-phone)
7. [Themes](#themes)
8. [Layout and widgets](#layout-and-widgets) · [Your own GIF or image](#your-own-gif-or-image)
9. [Virtual camera](#virtual-camera)
10. [Notifications](#notifications)
11. [CPU temperature](#cpu-temperature)
12. [Language](#language) · [Settings and files](#settings-and-files)
13. [Troubleshooting](#troubleshooting)
14. [Update and uninstall](#update-and-uninstall) · [What's new](#whats-new)
15. [Security](#security) · [Build from source](#build-from-source) · [License](#license)

## What you get

- **Media keys**: previous, play/pause, next, mute.
- **Volume** of the whole system **and of single apps** (Spotify, Firefox, … configurable).
- **Now playing** with a progress bar.
- **CPU / GPU / RAM** usage and temperatures.
- **Notification tiles** for the microphone, Discord and "Claude Code finished".
- **Your phone's camera as a virtual webcam**: "Deck Virtual Camera" shows up in Discord, Teams, Zoom, OBS… (OBS is not required).
- **Eight themes** (most with a light and a dark mode, plus a brightness slider), a drag-and-drop **layout editor**, and your own **GIF or image** on the phone screen.
- **Two languages**, English and Polish.

## What you need

- A PC with **Windows 10 or 11 (64-bit)**.
- A **phone or tablet** with a modern browser: **Safari** on iPhone/iPad, **Chrome** on Android.
- The PC and the phone on the **same Wi-Fi / local network**.

## Install

1. Download **`DeckSetup.exe`** from the [latest release](https://github.com/PiotrZurynski/deck/releases/latest).
2. Run it. The installer is **not code-signed** yet, so Windows SmartScreen shows *"Windows protected your PC"*. Click **More info → Run anyway**.
   You can check the file first: compare `Get-FileHash .\DeckSetup.exe` with the SHA-256 given in the release notes.
3. Pick the language with the flags in the top-right corner, then choose the components:
   - **Virtual camera** (needs administrator rights),
   - **CPU temperature** (needs the free PawnIO driver, see [CPU temperature](#cpu-temperature)),
   - **Start with Windows**,
   - a **desktop shortcut**.
4. Finish. Windows asks **once** for administrator rights: the installer adds a firewall rule (TCP 8443, **local network only**, only for Deck) and registers the camera.
5. Deck starts and sits in the **tray** (the icons next to the clock).

Prefer to build it yourself? See [Build from source](#build-from-source).

## The Deck window

<p align="center"><img src="docs/img/en/win-camera.png" alt="The Deck window" width="640"></p>

**Left column**

| Item | What it does |
|---|---|
| **Flags** (top) | Switch the language of the window, the tray menu and the phone page. |
| **Add phone** | Opens pairing for 2 minutes and shows a QR code and a 6-digit code. |
| **Status lights** | Phone connected or not, camera on or off, whether the virtual camera is installed, how many devices are approved. |
| **Hide to tray** | Hides the window. Closing it with the X also only hides it; to really quit use the tray icon → **Quit**. |
| **Start with Windows** | Launches Deck hidden in the tray when you log in. |
| **Install virtual camera** | Shown only when the camera is not installed yet. |
| **Theme** (colored dots) | Changes the look of the window and of the phone page. See [Themes](#themes). |

**Right card, four tabs**

| Tab | What it is for |
|---|---|
| **Camera** | Preview of the phone camera and its settings. See [Virtual camera](#virtual-camera). |
| **Layout** | Arrange the blocks of the phone page, pick a ready-made GIF. See [Layout and widgets](#layout-and-widgets). |
| **Widgets** | What is inside the notification and stats blocks, your own GIF or image, **CPU temperature**. |
| **Devices** | Phones and tablets that may control this PC. **Remove** takes the access away. |

**Tray icon**: right-click for *Show window*, *Start with Windows* and *Quit*.

## Add your phone

Your phone and PC must be on the **same Wi-Fi**.

1. In the Deck window click **Add phone**. A **QR code** and a 6-digit code appear (valid for 2 minutes).
2. Scan the QR code with the **phone's camera app**. A short setup page opens in the browser.
3. **Install the certificate** (one time, steps below). Deck makes its own small local certificate authority so that the page can be served over HTTPS, which the camera needs.
4. Back in the browser the page moves on to Deck by itself. The code from the QR is entered for you.
5. On the PC a window appears: **"Is this your phone or tablet?"** Click **Yes, it's mine**. (Click **No** if you do not recognize the device; it is then blocked for 10 minutes.)
6. The Deck page opens on the phone. Add it to the home screen so it runs full-screen.

Every new device has to be approved on the PC, even one that already knew the code.

### iPhone / iPad

<p align="center">
  <img src="docs/img/en/setup-ios.png" alt="The setup page on an iPhone" width="260">
  <img src="docs/img/en/pair.png" alt="The pairing screen" width="480">
</p>

Use **Safari** (other browsers on iOS cannot install the certificate).

1. On the setup page tap **Download certificate** and allow the configuration profile.
2. Open **Settings → Profile Downloaded → Install** (enter your passcode) → **Install**.
3. Open **Settings → General → About → Certificate Trust Settings** (very bottom) and turn on full trust for **Deck**.
   This entry appears only after the profile is installed.
4. Go back to Safari. The page moves on by itself and pairs; confirm **Yes, it's mine** on the PC.

**Add Deck to the Home Screen** (after pairing):

1. In Safari tap the **Share** button (the square with an arrow).
2. Scroll down and tap **Add to Home Screen**, keep the name **Deck**, tap **Add**.
3. Open Deck from the new icon. It runs **full-screen**, without the Safari bars.
4. **Turn the phone to landscape** (switch off the orientation lock). The layout is designed for landscape. The screen stays on while Deck is open.

> **Good to know:** on iOS an app on the Home Screen keeps its own storage, separate from Safari. If the icon opens the **"Pair with the computer"** screen again,
> that is normal. On the PC click **Add phone** and enter the new 6-digit code (or scan the QR code again), then confirm **Yes** on the PC.
> You do not need to install the certificate again.

### Android

Works the same way: download the certificate, install it as a **CA certificate** (Android requires a screen lock for this), continue.
Chrome menu **⋮ → Add to Home screen** gives the full-screen app.
Verified on the Android 15 emulator, not yet on a physical phone. Details and tips are in [docs/ANDROID.md](docs/ANDROID.md).

<p align="center"><img src="docs/img/android-setup.png" alt="The setup page in Chrome on Android" width="240"></p>

### More phones, removing a phone

Repeat the steps for every phone or tablet. They are listed in the **Devices** tab; **Remove** takes access away from one of them.

## Using Deck on the phone

| Tile | What it does |
|---|---|
| **Prev / Play / Next** | Media keys for whatever is playing on the PC. |
| **Mute** | Mutes the selected volume target (see below). |
| **Volume** | **Tap** = louder. **Drag up or down** = louder or quieter in steps. |
| **Now playing** | Cover, title, artist and progress of the current song. |
| **Volume target** (orange button) | Tap to switch between **System** and your apps (Spotify, Firefox, …). The volume and mute then act on that target. |
| **Palette button** | Opens the theme picker. |
| **Grid button** | Switches to the **camera layout** (asks first, see [Virtual camera](#virtual-camera)). |
| **Microphone** | Mutes / unmutes your microphone. |
| **Discord / Claude** | Notification tiles. A badge shows that something new arrived; tap the tile to read it, then **Close** or **Clear** (removes the badge). |
| **CPU, CPU °C, GPU, GPU °C, RAM** | Live bars with the values. |

Which apps the volume button controls is set in the config (`volume_apps`, see [Settings and files](#settings-and-files)).

## Themes

Deck has **eight themes** (six of them with a light and a dark version, see [Light and dark mode](#light-and-dark-mode)). They change the colors and the character of both the phone page and the PC window.
Pick one with the **colored dots** in the Deck window (left column, *Theme*) or with the **palette button** on the phone. Both stay in sync.

<table>
<tr>
<td align="center"><img src="docs/img/en/theme-brutal.png" width="420"><br><b>Brutal</b> (default)<br><sub>Bold yellow, pink and green, thick outlines, hard shadows.</sub></td>
<td align="center"><img src="docs/img/en/theme-aptivo.png" width="420"><br><b>Aptivo</b><br><sub>Warm cream with coral and mint, softer and calmer.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/en/theme-mono.png" width="420"><br><b>Mono</b><br><sub>Black and white, like a printed page.</sub></td>
<td align="center"><img src="docs/img/en/theme-zoo.png" width="420"><br><b>Zoo</b><br><sub>Fresh greens, with little pixel-art animals riding on the stat bars.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/en/theme-pastel.png" width="420"><br><b>Pastel</b><br><sub>Soft lilac, pink and mint, rounded and light.</sub></td>
<td align="center"><img src="docs/img/en/theme-night.png" width="420"><br><b>Night</b><br><sub>Dark navy with muted buttons, easy on the eyes for evening use. Dark on the phone and in the PC window.</sub></td>
</tr>
<tr>
<td align="center"><img src="docs/img/en/theme-holiday.png" width="420"><br><b>Holiday</b><br><sub>Dark green with string lights and snow. Can also add lights and snow to your camera picture.</sub></td>
<td align="center"><img src="docs/img/en/theme-custom.png" width="420"><br><b>Custom</b><br><sub>Your own colors: the last dot (with a +).</sub></td>
</tr>
</table>

### Light and dark mode

Six themes (**Brutal, Aptivo, Mono, Zoo, Pastel, Custom**) come in a **light** and a **dark** version. Switch with the **sun** (light) and **moon** (dark) buttons next to the *Theme* label in the Deck window, or at the top of the theme picker on the phone. Your choice is remembered and shared between the phone and the PC window, and picking another theme keeps the mode. **Night** is always dark and **Holiday** stays festive, so they have no switch.

<p align="center"><img src="docs/img/en/dark-themes.png" alt="The six dark versions of the themes" width="720"></p>

For **Custom**, the dark version is calculated from your own colors (backgrounds and cards darkened, text lightened, accents softened), so you do not have to pick a second set.

### Brightness

Under the themes there is a **Brightness** slider (30 to 100%), in the Deck window and in the theme picker on the phone. It dims the whole program, the phone page and the window, for the evening or a dark room. It is saved and shared between the phone and the PC. Use it when even the dark mode is too bright.

<p align="center"><img src="docs/img/en/theme-picker.png" alt="The theme picker on the phone with the sun and moon buttons and the brightness slider" width="520"></p>

**Custom theme.** Click the last dot (with a **+**). A card with five color swatches appears: **Background, Cards, Text, Accent, Accent 2**.
Click a swatch to open the color picker. The rest of the palette (readable text colors and so on) is calculated for you.

**Holiday theme and the camera.** In the **Camera** tab a **Decorations** row appears (*None / Lights / Lights + snow*) with a choice of light effects.
The decorations are drawn onto your camera picture, so people in Discord see them too.

## Layout and widgets

### Layout

<p align="center"><img src="docs/img/en/win-layout.png" alt="The Layout tab" width="640"></p>

The **Layout** tab is a small editor of the phone page. The phone page is a grid of blocks:
**Keys, Volume, Music, Notifications, Statistics and GIF**.

- **Presets** at the top: *Default*, *GIF*, *Minimal*, *Keys only*.
- **Drag** a block to move it. Drop it on **another block** to **swap** their places (green outlines show where both will go).
- Drag the **dark corner** of a block to resize it. A block cannot be smaller than its minimum size.
- **×** hides a block. Hidden blocks appear in the **Hidden, click to add** row; click one to put it back in a free spot.
- The editor draws a phone in the proportions of **your** phone (it learns them when the phone is connected), including the safe margins of the screen.
  **Automatic screen margins** is on by default; switch it off to set the four margins by hand.

### Widgets

<p align="center"><img src="docs/img/en/win-widgets.png" alt="The Widgets tab" width="640"></p>

The **Widgets** tab decides what is shown inside the blocks.

**Notification block**: switch on or off the **Microphone**, **Discord**, **Claude** and **Messenger / Facebook** tiles (see [Notifications](#notifications)).
*Around the GIF* can place the tiles around your GIF (*L* or *Mirrored L*) instead of in a separate block.

**Stats block**: choose which of **CPU (usage), CPU (temperature), GPU (usage), GPU (temperature), RAM** are shown.
At the bottom of the tab you also find the **CPU temperature** switch-on button, see [CPU temperature](#cpu-temperature).

**GIF / image block**: see below.

### Your own GIF or image

You can put an animated GIF or a picture on the phone screen.

1. Open the **Widgets** tab → **GIF / image block** → **Choose file…**, or simply **drag a file onto the Deck window**.
   GIF, PNG, JPG and WebP files up to **12 MB** work.
2. A **GIF block** is added to the layout when there is room (if there is not, shrink or hide another block). Enlarge it in the **Layout** tab.
3. Options for the picture:
   - **Rounded card with shadow**: puts the picture on a card, like the other blocks.
   - **Remove background (GIF)**: cuts out a plain background color of a GIF. If bits of it stay, raise the **Tolerance** slider.
   - **Fitting**: **Whole** shows the whole picture, **Fill** fills the block and crops the edges.
4. **Remove image** takes it away again.

**Ready-made GIFs.** The **Layout** tab has a gallery of six small pixel-art scenes (Christmas tree, snowman, coffee, radio, ghost, bunny). Click one to use it.
The **+** tile opens the folder where you can drop **your own GIF files** to see them in the gallery too; the **×** on one of your own GIFs deletes the file after you confirm.

## Virtual camera

Use the phone's camera as a webcam on the PC. **Only video** is sent, no sound: your normal microphone keeps working as usual.

<p align="center"><img src="docs/img/discord-camera.png" alt="Deck Virtual Camera selected in Discord, showing the phone's picture" width="560"></p>

1. **Install** the virtual camera in the installer, or later with **Install virtual camera** in the Deck window (needs administrator rights once).
2. On the phone tap the **grid button** and then **Turn on**. The phone asks for permission to use its camera. **The camera never starts on its own.**
3. In Discord, Teams, Zoom, OBS … choose the camera **"Deck Virtual Camera"**.

<p align="center"><img src="docs/img/en/win-camera.png" alt="The Camera tab" width="640"></p>

The **Camera** tab shows a preview and lets you adjust the picture:

| Setting | Options |
|---|---|
| Move the frame | **Drag** the picture. **Mouse wheel** = zoom, **double-click** = center. |
| **Rotation** | 0°, 90°, 180°, 270° |
| **Zoom** | ×1.00 and up (a slider) |
| **Mirror** | flips the picture |
| **Resolution** | 540p, 720p, 1080p |
| **Frames/s** | 15, 24, 30, 60 |
| **Quality** | a slider (JPEG quality) |
| **Reset frame** | back to the default position and zoom |

If the picture disappears in Discord after you change the resolution, pick the camera again there.
Turn the camera off with the same **grid button** on the phone.

## Notifications

Deck can show a tile with a badge when something happens. It reads the **Windows notifications**, so they must be turned on in Windows
(Settings → System → Notifications). If they are off, the **Widgets** tab shows a warning with a button that opens the right Windows settings page.

| Tile | Status |
|---|---|
| **Microphone** | Works. Mutes / unmutes your microphone. |
| **Discord** | Works. For Discord turn on *Notifications* in Windows; to avoid pop-ups turn off only *Show notification banners*. |
| **Claude** | Works with Claude Code hooks, see below. |
| **Messenger / Facebook** | **Not working yet.** It is switched **off** by default. We are looking into it. |

> **Don't use Claude Code?** Turn the **Claude** tile off in the **Widgets** tab (*Notification block*). You get a cleaner screen and more room for the rest.
> The same goes for any other tile you do not need.

### Claude Code notifications (optional)

Add `Stop` and `Notification` hooks to `~/.claude/settings.json`. They POST a short message to Deck (this works from the same PC only):

```json
{
  "hooks": {
    "Stop": [
      { "hooks": [ { "type": "command",
        "command": "printf '%s' '{\"app\":\"claude\",\"msg\":\"Done\"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify" } ] }
    ],
    "Notification": [
      { "hooks": [ { "type": "command",
        "command": "printf '%s' '{\"app\":\"claude\",\"msg\":\"Needs you\"}' | curl -sk -X POST --data-binary @- https://127.0.0.1:8443/api/notify" } ] }
    ]
  }
}
```

Pass the message on stdin (`@-`): non-ASCII characters in a `curl` argument break on Windows. If you changed Deck's port, change it here too.

## CPU temperature

Reading the real temperature of the processor needs a kernel driver, so it is **off by default**; without it Deck shows "—" in the CPU °C bar.
Deck uses the signed open-source [PawnIO](https://pawnio.eu) driver.

**Switch it on in the Deck window:**

1. Open the **Widgets** tab and look at the bottom: it says **CPU temperature: not configured**.
2. If **PawnIO** is not installed yet, click **Download PawnIO** (opens pawnio.eu) and install it.
3. Click **Enable CPU temperature** and allow the one administrator prompt.

You can also tick **CPU temperature** in the installer. Deck then keeps a small helper (`deck-sensor`) in `Program Files` that reads the value as administrator, so Deck itself never needs to run elevated.

**GPU values** (usage and temperature) are read through the NVIDIA driver, so they show on NVIDIA graphics cards. On other cards the GPU bars show "—".

## Language

The flags in the top-right corner of the Deck window switch the language of the **window**, the **tray menu** and the **phone page** (the phone reloads by itself).
The installer and the phone setup page have their own flags too; the language chosen in the installer is handed over to Deck.
By default Deck follows the Windows display language.

## Settings and files

Everything Deck stores is in **`%LOCALAPPDATA%\Deck\`** (open it by pasting that into the Explorer address bar):
the configuration, the list of approved devices, the certificates, your image, your GIFs (`gifs\`) and a log (`deck.log`).
You normally never edit anything by hand. A few options live in `config.toml`; see [`config.example.toml`](config.example.toml):

| Option | Meaning |
|---|---|
| `port` | HTTPS port (default 8443). Needs a restart. If you change it, the firewall rule for 8443 does not match any more. |
| `volume_apps` | Apps the volume button can control next to *System*, e.g. `["Spotify", "Firefox"]`. |
| `allowed_ips` | Approved devices. Filled in by the **Yes, it's mine** button; remove them with **Remove** in the **Devices** tab. |

The file is reloaded when you save it.

## Troubleshooting

| Problem | What to try |
|---|---|
| **The phone cannot open the page** | Same Wi-Fi? Guest networks and "client isolation" on routers block it. Turn the VPN off on the phone. Check that Deck is running (tray icon) and that Windows Firewall has the **Deck** rule (the installer creates it). |
| **The setup page keeps waiting** | The certificate is not trusted yet. **iPhone:** profile installed *and* the switch in *Certificate Trust Settings* is on. **Android:** *Trusted credentials → User* lists Deck; use Chrome. |
| **"Pair with the computer" asks for a code** | Click **Add phone** on the PC for a fresh code (valid 2 minutes). After 5 wrong codes a device is blocked for 10 minutes. |
| **No "Is this your phone?" window on the PC** | It appears on the PC screen where Deck runs. Check that Deck is not only in the tray with a dialog hidden behind another window. |
| **The Home Screen icon asks for a code again (iPhone)** | Normal on iOS, see the tip under [iPhone / iPad](#iphone--ipad). Pair once more. |
| **The camera is not in Discord / Zoom** | Install the virtual camera (Deck window → *Install virtual camera*), restart the app that should use it, then choose **Deck Virtual Camera**. The camera shows only while the phone camera is on. |
| **Camera picture disappeared** | After changing resolution pick the camera again in Discord. |
| **CPU °C shows "—"** | See [CPU temperature](#cpu-temperature). |
| **No notification tiles** | Windows notifications must be on, see [Notifications](#notifications). Messenger / Facebook does not work yet. |
| **SmartScreen blocks the installer** | It is unsigned: **More info → Run anyway**, and compare the SHA-256 with the release page. |
| **"Server cannot run on 0.0.0.0:8443"** | Another copy of Deck or another program uses the port. Close it, or set another `port` in `config.toml`. |

Still stuck? Look at `%LOCALAPPDATA%\Deck\deck.log` and [open an issue](https://github.com/PiotrZurynski/deck/issues).
Please remove anything private from the log first.

## Update and uninstall

- **Update:** download the new `DeckSetup.exe` and run it. It finds the existing installation; pairing, certificates and settings stay.
- **Uninstall:** *Settings → Apps → Installed apps → Deck → Uninstall*. It asks whether to also delete your settings (off by default). It removes the firewall rule, the virtual camera and the helper.

## What's new

**0.1.2**
- **Light and dark mode** for Brutal, Aptivo, Mono, Zoo, Pastel and Custom: a **sun** and a **moon** button next to the theme dots in the Deck window and at the top of the theme picker on the phone (see [Light and dark mode](#light-and-dark-mode)).
- A **Brightness** slider under the themes dims the whole program (30 to 100%), on the phone and in the PC window.
- The theme picker on a phone held sideways is more compact, so everything fits on a small screen.

**0.1.1**
- New **Night** theme: dark navy with muted buttons, easy on the eyes in the evening. It works on the phone page and in the PC window (see [Themes](#themes)).
- The theme picker in the Deck window is now two rows of five dots, so all eight themes fit.

**0.1.0**
- First public release.

## Security

Deck works on your **local network only**. Pairing is closed until you click **Add phone**, and **every device has to be approved on the PC**.
The certificate authority Deck creates for HTTPS lives on your PC and its private key never leaves it; you can remove it from your phone any time.
**Do not forward the port to the Internet.** Details and how to report a vulnerability: [SECURITY.md](SECURITY.md).

## Build from source

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable, edition 2024), Visual Studio 2022 Build Tools (MSVC, "Desktop development with C++").

```powershell
cargo build --release          # deck.exe -> target\release\deck.exe
cargo test --release
```

The virtual camera DLL is built from `third_party/softcam` (MSBuild, x64 Release) and placed in `third_party/softcam/bin/softcam.dll`.
The installer is built with `powershell -ExecutionPolicy Bypass -File .\build-installer.ps1` (builds `deck.exe`, bundles `softcam.dll` and the VC++ runtime,
runs the installer tests and prints the SHA-256 of `DeckSetup.exe`). The script hides your local paths in the binaries (`--remap-path-prefix`).
Architecture notes for contributors: [docs/ARCHITECTURE.pl.md](docs/ARCHITECTURE.pl.md) (Polish). Contributions: [CONTRIBUTING.md](CONTRIBUTING.md).

You can look at the phone UI without building anything: open `src/ui.html#demo` in a browser (try `#demo-cat`, `#demo-themes`; add `&lang=pl` for Polish and `&theme=zoo` for a theme).

## License

[MIT](LICENSE). Third-party components and their licenses: [THIRD-PARTY.md](THIRD-PARTY.md).
