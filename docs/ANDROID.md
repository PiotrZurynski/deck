# Android

Deck itself runs on Windows. The **phone side is a web page**, so any phone with a modern browser can be the panel.
Deck was developed with an iPhone and an iPad. The Android flow below was **verified on the Android 15 emulator (Google APIs image, Chrome)**:
setup page → certificate download → installing the CA → HTTPS page → pairing dialog. It has **not** been tried on a physical Android phone yet —
if you try it, please open an issue with your phone model, Android version and browser.

<p align="center"><img src="img/android-setup.png" alt="The Deck setup page in Chrome on Android" width="260"></p>

## Steps

1. PC and phone on the same Wi-Fi. In the Deck window click **Add phone** and scan the QR code with the phone's camera (or type the address shown in the window).
2. The setup page opens over plain HTTP (it picks your language automatically and shows the Android steps). Tap **Download certificate**.
   Chrome warns **"File can't be downloaded securely"** because the page is not HTTPS yet — tap **Keep**. The file `cert.crt` lands in *Downloads*.
3. Install it as a **CA certificate**:
   *Settings → Security & privacy → More security settings → Encryption & credentials → Install a certificate → CA certificate → Install anyway* → confirm with your PIN → pick `cert.crt`.
   Menu names differ between manufacturers; the easiest way is to search Settings for **"CA certificate"**.
   **Android only allows this when a screen lock (PIN, pattern or password) is set.**
4. Go back to Chrome. The setup page notices that the certificate is trusted and moves on to the HTTPS page by itself. Enter the 6-digit code.
5. On the PC confirm **"Is this your phone?" → "Yes, it's mine"**.
6. Chrome menu **⋮ → Add to Home screen** so Deck opens full-screen. Rotate the phone to landscape (the layout is designed for landscape).

## Good to know

- **Use Chrome (or another Chromium browser).** Firefox for Android does not trust user-installed certificates by default, so the camera and the HTTPS page will not work.
- If the setup page keeps waiting: check *Encryption & credentials → Trusted credentials → User* — "Deck" should be listed there.
- Android shows a "network may be monitored" notice after installing a user CA. That is expected: it is Deck's own local CA, created on your PC, whose private key never leaves it
  (see [SECURITY.md](../SECURITY.md)). You can remove it any time in the same settings screen.
- The camera needs HTTPS and your permission each time you switch it on. The screen stays on while Deck is open (Wake Lock).
- The language of the phone page follows the language chosen in the Deck window on the PC.

## Testing with the Android emulator

You can try the phone page without a phone using Android Studio's emulator (a "Google APIs" x86_64 image with Chrome; needs Windows Hypervisor Platform / WHPX for speed).
What we learned doing exactly that:

- Use the **PC's LAN address** shown in the Deck window (for example `http://192.168.x.y:8443/`), not `10.0.2.2`: the server certificate lists the PC's LAN address, `localhost` and `127.0.0.1`
  but not `10.0.2.2`, so HTTPS to `10.0.2.2` is expected to fail on the name (we did not try it after installing the CA). The plain-HTTP setup page does open on `10.0.2.2`.
- The emulator sits behind NAT, so Deck sees it under the **PC's own address** (loopback or LAN IP). Approving it in the pairing dialog therefore approves the PC's address,
  which is fine for a test but not something to do on a real network.
- Set a screen lock first (`adb shell locksettings set-pin 1234`), otherwise the certificate cannot be installed.
- Screenshots of the PIN prompt are black (secure window); that is normal.
- The pairing step itself (code + "Yes, it's mine") was not exercised in the emulator test.
