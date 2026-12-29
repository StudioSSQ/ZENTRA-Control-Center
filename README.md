# ZENTRA Control Center

![ZENTRA Control Center](assets/branding/banner.png)

Local desktop control center for AI providers, request routing and application integrations.

[![CI](https://github.com/StudioSSQ/ZENTRA-Control-Center/actions/workflows/ci.yml/badge.svg)](https://github.com/StudioSSQ/ZENTRA-Control-Center/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/StudioSSQ/ZENTRA-Control-Center)](https://github.com/StudioSSQ/ZENTRA-Control-Center/releases/latest)
[![License](https://img.shields.io/badge/license-Apache%202.0-blue)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-blue)

Portuguese version: [README.pt-BR.md](README.pt-BR.md)

---

## About

ZENTRA Control Center is a local desktop application to manage, diagnose and connect AI services and applications on the user's computer. It runs entirely on the computer itself (local address 127.0.0.1) and does not send usage data automatically to external servers.

This is the ZENTRA Control Center 2.1.1.0 release of the ZENTRA 2.1 generation. It was rebuilt from scratch with a React user interface and a Rust (Tauri) core, with no code dependency on the previous version (ZENTRA Manager API 1.x).

The application focuses on what it actually does: manage AI providers, request routing, integrations with connected applications and the local Core.

---

## Main features

- Local router: proxy with fallback, access token, connection test, model aliases and Windows start-up.
- AI provider management: configuration, credentials and provider chain.
- Connected applications: detection of installed applications and integration management.
- Activity and diagnostics: event tracking, port check, conflicts and Core state.
- Settings: general, appearance, data and backups, providers, connected applications, routing, diagnostics, updates and about.
- Selective backups with integrity verification and restore with a safety copy of the previous state.
- Splash screen with the ZENTRA brand.
- License: Apache License 2.0 (open source; commercial use, modification, distribution and closed derivatives are permitted, provided copyright notices, the license copy and change notices are kept).

---

## Screenshots

![Overview dark theme](assets/screenshots/01-overview-dark.png)
*Overview — dark theme*

![Overview light theme](assets/screenshots/02-overview-light.png)
*Overview — light theme*

![General settings](assets/screenshots/03-settings.png)
*General settings*

![Provider management](assets/screenshots/04-providers.png)
*Provider management*

![Diagnostics](assets/screenshots/05-diagnostics.png)
*Diagnostics*

![Data and backups](assets/screenshots/06-backups.png)
*Data and backups*

---

## System requirements

- Windows 10 or 11 (64-bit) with WebView2 Runtime.
- To build from source: Node.js and npm, Rust and Cargo, Windows build tools (MSVC Build Tools and Windows SDK).

---

## General architecture

ZENTRA Control Center is split into two layers:

- **Frontend (React + TypeScript + Vite)**: user interface, settings panels, provider management, connected applications, activity and diagnostics.
- **Core (Rust + Tauri 2)**: local router (Core), HTTP server with token authentication, proxy with fallback, provider credential management, backups and onboarding.

The application runs exclusively on localhost (127.0.0.1). Each AI request goes directly to the providers chosen by the user.

---

## Compatible applications

ZENTRA detects and integrates with chat applications installed on the user's computer. Detection reads local installation information, processes, local ports and installation registry. The use of third-party applications and providers is subject to their own terms and licenses.

---

## Documentation

The full documentation is in the [`docs/`](docs/) folder:

- [`docs/legal/TERMS.md`](docs/legal/TERMS.md) — Terms of use (Portuguese)
- [`docs/legal/TERMS.en.md`](docs/legal/TERMS.en.md) — Terms of use (English)
- [`docs/legal/PRIVACY.md`](docs/legal/PRIVACY.md) — Privacy policy
- [`docs/BACKUP_AND_RESTORE.md`](docs/BACKUP_AND_RESTORE.md) — Backups and restore
- [`docs/CLIENT_CONNECTIVITY.md`](docs/CLIENT_CONNECTIVITY.md) — Application connectivity
- [`docs/DIAGNOSTICS.md`](docs/DIAGNOSTICS.md) — Diagnostics
- [`docs/INTEGRATION_MATRIX.md`](docs/INTEGRATION_MATRIX.md) — Integration matrix
- [`docs/PROVIDER_PROTOCOLS.md`](docs/PROVIDER_PROTOCOLS.md) — Provider protocols
- [`docs/SESSION_CONTINUITY.md`](docs/SESSION_CONTINUITY.md) — Session continuity
- [`docs/SETTINGS_SPECIFICATION.md`](docs/SETTINGS_SPECIFICATION.md) — Settings specification
- [`docs/CORE_DESIGN.md`](docs/CORE_DESIGN.md) — Core design
- [`docs/UPDATE_AND_MIGRATION.md`](docs/UPDATE_AND_MIGRATION.md) — Update and migration
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Architecture
- [`docs/legal/LICENSES.md`](docs/legal/LICENSES.md) — License and third-party component licenses

---

## Download and install

ZENTRA Control Center is distributed as a portable Windows executable (`.exe`). Download `ZENTRA-Control-Center-2.1.1.0.exe` from the [latest release](https://github.com/StudioSSQ/ZENTRA-Control-Center/releases/latest), verify its SHA-256 against `SHA256SUMS.txt`, and run it. No installation is required — the application runs directly from the downloaded file.

> **Note:** The current Windows build is not digitally signed. Windows SmartScreen or Smart App Control may display a warning or block execution. Verify the SHA-256 checksum and download only from the official GitHub release.

An NSIS installer is planned for a future release.

### Build from source

Requirements: Windows 10 or 11 (64-bit) with WebView2 Runtime; Node.js and npm; Rust and Cargo; Windows build tools (MSVC Build Tools and Windows SDK).

```bash
npm install
npm run build
npm run tauri -- build
```

The production executable is written to the Tauri release folder.

---

## License

This application is available under the Apache License 2.0. See the full text in the [`LICENSE`](LICENSE) file and the copyright notice in [`NOTICE`](NOTICE).

Apache 2.0 is an open source license (OSI-approved). It permits commercial use, modification, distribution and the creation of derivative works, including closed-source derivatives, provided you keep the copyright, patent, trademark and attribution notices, include a copy of the license, and give prominent notice of changes in modified files. If a `NOTICE` file is present, its attribution notices must be included. The software is provided "as is", without warranties.

---

## Data handling

**Where data is stored.** Preferences, backups, logs and reports stay on the user's computer, in the chosen data folder (by default in the application's local data folder). The folder can be changed at any time in Settings > General.

**How credentials work.** AI provider credentials (for example API keys) are stored locally in the user's data folder. They are sent directly to the corresponding provider when the user makes a request. ZENTRA does not access these credentials for any purpose other than forwarding the request, and does not share them with third parties.

**How requests to external providers happen.** Each AI request goes directly to the provider chosen by the user. ZENTRA forwards the client's HTTP request to the destination provider and relays the response. ZENTRA does not store the conversation content.

**Which data can leave the computer.** Only the requests the user intentionally sends to the chosen AI providers. ZENTRA does not send usage data, does not perform external telemetry and does not transmit reports automatically. Diagnostic reports and backups are generated locally and leave the computer only if the user exports and sends them manually.

No security is absolute: keep the system updated and use strong passwords for external providers.

---

## Support and vulnerability reporting

- See [`CONTRIBUTING.md`](CONTRIBUTING.md) for how to contribute (issues, pull requests, tests).
- See [`SECURITY.md`](SECURITY.md) for the security policy and how to report vulnerabilities through GitHub private reports.

---

ZENTRA Control Center • 2.1.1.0 — [GitHub](https://github.com/StudioSSQ) · [YouTube](https://www.youtube.com/@DilazgamerkDEV) · [Discord](https://discord.com/invite/dE69NBZX5V)
