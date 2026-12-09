<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay

A [Navidrome](https://www.navidrome.org/) and Subsonic-compatible music player with a Linux desktop app, an Android app, a headless server daemon, and a standalone web remote client.

> [!IMPORTANT]
> ## Disclaimer
>
> **This software is vibecoded.**
> All design ideas, product direction, and feature decisions are by the human author, and **all implementation was written by AI**.
> Expect rough edges, evolving architecture, and incomplete features—review the code and test thoroughly before relying on it.

## Components

- **Linux Desktop (`src/`, `rust/`)**: Native desktop client built with Qt 6, KDE Frameworks 6, Kirigami, a shared Rust core (`cxx-qt` / `cxx` bridges), and `libmpv` for audio playback.
- **Android App (`android/`, `rust/`)**: Native Android client built with Kotlin, Jetpack Compose, Media3/ExoPlayer, and the shared Rust core via UniFFI (`flutterplay_android`).
- **Headless Server (`rust/crates/flutterplay-server/`)**: `flutterplayd`, a standalone headless daemon with `libmpv` playback, an HTTP/WebSocket control API, and an embedded WebUI.
- **Web Remote (`remote/`)**: Standalone browser-based remote control client (`index.html`, `app.js`, `api.js`, `style.css`, `tokens.css`) served by `flutterplayd` or any static web server.

## Repository Layout

| Directory | Description |
|---|---|
| `src/` | C++ / Qt 6 / QML / Kirigami desktop application, platform integration, and tests |
| `rust/` | Rust workspace (`flutterplay_core`, `flutterplay_api`, `flutterplay_store`, `flutterplay_desktop`, `flutterplay_android`, `flutterplay-server`, etc.) |
| `android/` | Android Kotlin / Jetpack Compose app and Gradle build configuration |
| `remote/` | Standalone HTML/CSS/JS web remote client |
| `packaging/` | Packaging scripts and container definitions (e.g., `packaging/appimage/`) |
| `data/` | Desktop entry, AppStream metadata, notification config, and application icons |
| `docs/` | Architecture, design, and API documentation (including `docs/HTTP_API.md` and `docs/android/`) |
| `tools/` | Developer utilities and boundary verification scripts (e.g., `tools/mobile/check-core-boundary.sh`) |

## Quick Links

- [Building Guide](BUILDING.md) — Instructions for Linux desktop, Android, `flutterplayd`, tests, and AppImage packaging
- [Contributing](CONTRIBUTING.md) — Guidelines for reporting issues, submitting pull requests, and running checks
- [Security Policy](SECURITY.md) — How to report security vulnerabilities
- [Design Document](DESIGN.md) — Detailed product and architecture design
- [Roadmap](ROADMAP.md) — Planned work and feature status
- [HTTP & WebSocket API](docs/HTTP_API.md) — Remote control API specification

## License

`flutterplay` is licensed under the **GPL-3.0-or-later**. See [LICENSE](LICENSE) for the full text.
