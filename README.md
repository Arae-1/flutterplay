<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# araeplay

A desktop music player for [Navidrome](https://www.navidrome.org/). It uses Qt 6, KDE Frameworks 6, and Kirigami.
It runs on Linux and is developed for KDE Plasma.

Status: early development. The application browses a Navidrome library, plays songs, and keeps the play queue in step with the server.
The design is in [DESIGN.md](DESIGN.md). The work that is not done is in [ROADMAP.md](ROADMAP.md).

## Build requirements

- CMake 3.24 or newer, Ninja, a C++20 compiler
- Qt 6.8 or newer: Core, DBus, Gui, Network, Qml, Quick, QuickControls2, Sql, Test, Widgets, WebSockets
- KDE Frameworks 6.10 or newer: Config, CoreAddons, DNSSD, GlobalAccel, I18n, IconThemes, Notifications, StatusNotifierItem
- Extra CMake Modules, Kirigami, Kirigami Addons 1.8 or newer
- QtKeychain (Qt 6 build) 0.14 or newer
- libmpv (mpv development files)
- libsodium (development files), needed for the group module

On Fedora:

```sh
sudo dnf install cmake ninja-build gcc-c++ extra-cmake-modules \
    qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtwebsockets-devel qt6-qtsvg-devel \
    kf6-kconfig-devel kf6-kcoreaddons-devel kf6-kdnssd-devel kf6-kglobalaccel-devel kf6-ki18n-devel \
    kf6-kiconthemes-devel kf6-knotifications-devel kf6-kstatusnotifieritem-devel \
    kf6-kirigami-devel kf6-kirigami-addons-devel qtkeychain-qt6-devel \
    mpv-devel libsodium-devel
```

## Build and test

```sh
cmake -S . -B build -G Ninja
cmake --build build
ctest --test-dir build --output-on-failure
```

To build without the group module (no libsodium), add `-DARAEPLAY_BUILD_GROUP=OFF` to the first command.

Run the application from the build directory:

```sh
build/bin/araeplay
```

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
