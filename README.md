<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# flutterplay

A desktop music player for [Navidrome](https://www.navidrome.org/). It uses Qt 6, KDE Frameworks 6, and Kirigami.
It runs on Linux and is developed for KDE Plasma.

Status: early development. The application browses a Navidrome library, plays songs, and keeps the play queue in step with the server.
The design is in [DESIGN.md](DESIGN.md). The work that is not done is in [ROADMAP.md](ROADMAP.md).

## Build

The dependencies and the build commands are in [BUILDING.md](BUILDING.md).

## Layout

| Directory | Content |
|---|---|
| `src/core/*` | Core libraries: api, library, queue, player, offline, scrobble, lyrics |
| `src/integration` | Desktop integration: MPRIS, tray, notifications, shortcuts, credentials |
| `src/group` | Group playing |
| `src/ui` | Kirigami application |
| `data` | Desktop file and AppStream metadata |

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
