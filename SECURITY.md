# Security

## Reporting a vulnerability

Please **do not open a public issue** for security problems. Use GitHub's private reporting:
**Security → Report a vulnerability** on this repository. Include steps to reproduce and the Deck version.

## Threat model (short)

Deck runs a small HTTPS server on your PC so that a phone on the **same local network** can control it.

- The server is meant for a trusted home/office LAN. **Do not expose port 8443 to the Internet** (no port forwarding).
- A phone must be paired: pairing is closed by default, opened with the **Add phone** button for 2 minutes, needs a one-time code,
  and **every** new device must be approved in a dialog on the PC (default answer: No). Brute-force attempts are rate-limited.
- Only IP addresses in `allowed_ips` (confirmed devices) see anything beyond the setup page. `/api/notify` accepts requests from `127.0.0.1` only.
- Tokens of paired phones are stored hashed (SHA-256) in `%LOCALAPPDATA%\Deck\tokens.json`.
- On first start Deck generates **its own local certificate authority and server certificate** (`ca-key.pem`, `key.pem`).
  These private keys never leave your PC and are never part of this repository or of the installer. If you think they leaked, delete the files
  in `%LOCALAPPDATA%\Deck\` and pair your phones again.
- Camera: the phone's camera is never switched on remotely; every start needs a confirmation on the phone.
- The optional CPU temperature sensor runs as a separate, elevated helper (installed to `%ProgramFiles%\Deck`) and only reads the CPU temperature through the PawnIO driver.

## Release binaries

`DeckSetup.exe` is currently **not code-signed**, so Windows SmartScreen will warn ("Windows protected your PC" → *More info* → *Run anyway*).
Every release lists the SHA-256 of the installer; compare it with `Get-FileHash .\DeckSetup.exe`. You can always build from source (see README).
