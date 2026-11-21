<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Building araeplay

Build araeplay on your own machine. The program needs the same Qt minor version that you build it with.
A binary from another machine, or from another Qt version, can fail to start.
The source code contains no server address, no account, and no personal data.

## Requirements

- CMake 3.24 or newer, Ninja, and a C++20 compiler
- Qt 6.8 or newer (Core, DBus, Gui, Network, Qml, Quick, QuickControls2, Sql, Widgets, WebSockets; Test only for the tests)
- KDE Frameworks 6.10 or newer (Config, CoreAddons, DNSSD, GlobalAccel, I18n, IconThemes, Notifications, StatusNotifierItem)
- Extra CMake Modules, Kirigami, and Kirigami Addons 1.8 or newer
- QtKeychain for Qt 6, version 0.14 or newer
- mpv development files (libmpv)
- libsodium development files, version 1.0.19 or newer (required)
- SQLite development files (the Rust code links the SQLite of the system, the copy that Qt uses). Without them, give the build a directory with a `libsqlite3.so` in `-DARAEPLAY_SQLITE3_LIB_DIR=<directory>`
- The Qt SVG runtime plugin, for the icons
- Rust, installed with rustup. The file `rust/rust-toolchain.toml` pins the version, and rustup installs it. The first configure needs the network (CMake takes Corrosion and cxx-qt-cmake, and cargo takes the crates)

Install the packages with the command for your distribution.

Fedora:

```sh
sudo dnf install cmake ninja-build gcc-c++ extra-cmake-modules \
    qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtwebsockets-devel qt6-qtsvg \
    kf6-kconfig-devel kf6-kcoreaddons-devel kf6-kdnssd-devel kf6-kglobalaccel-devel \
    kf6-ki18n-devel kf6-kiconthemes-devel kf6-knotifications-devel \
    kf6-kstatusnotifieritem-devel kf6-kirigami-devel kf6-kirigami-addons-devel \
    qtkeychain-qt6-devel mpv-devel libsodium-devel sqlite-devel
```

Debian and Ubuntu (use a release that has Qt 6.8 and KDE Frameworks 6.10 or newer):

```sh
sudo apt install cmake ninja-build g++ pkgconf extra-cmake-modules \
    qt6-base-dev qt6-declarative-dev qt6-websockets-dev qt6-svg-plugins \
    libkf6config-dev libkf6coreaddons-dev libkf6dnssd-dev libkf6globalaccel-dev \
    libkf6i18n-dev libkf6iconthemes-dev libkf6notifications-dev \
    libkf6statusnotifieritem-dev libkirigami-dev kirigami-addons-dev \
    qtkeychain-qt6-dev libmpv-dev libsodium-dev libsqlite3-dev
```

Arch Linux:

```sh
sudo pacman -S --needed cmake ninja gcc pkgconf extra-cmake-modules \
    qt6-base qt6-declarative qt6-websockets qt6-svg \
    kconfig kcoreaddons kdnssd kglobalaccel ki18n kiconthemes knotifications \
    kstatusnotifieritem kirigami kirigami-addons qtkeychain-qt6 mpv libsodium sqlite
```

## Build

Run these commands in the directory that holds this file.

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
```

If CMake reports a missing package, install it and run the first command again.

To build without the tests, add `-DBUILD_TESTING=OFF` to the configure command. Then Qt Test (package `qt6-qtbase-devel` on Fedora, `qt6-base-dev` on Debian, `qt6-base` on Arch) is not needed.

Optional: run the tests. Some tests start a private session bus and need the program `dbus-daemon` (package `dbus-daemon` on Fedora and Debian, package `dbus` on Arch). These tests skip if it is missing.

```sh
ctest --test-dir build --output-on-failure
```

## Rust UI classes (developers)

The option `ARAEPLAY_UI_BACKEND` selects the classes behind the QML types. The value `cpp` is the default: the C++ classes.
The value `rust` selects the Rust classes (crate `araeplay_desktop`) for the types that have one. The other types stay C++ until their slice of the plan is done.
In `rust` mode the window cannot load until all types are ported.

Use a separate build directory for `rust` mode, so the default build stays as it is:

```sh
cmake -S . -B build-rust -G Ninja -DCMAKE_BUILD_TYPE=Debug -DARAEPLAY_UI_BACKEND=rust
cmake --build build-rust
ctest --test-dir build-rust -j3
```

Add `-DARAEPLAY_SQLITE3_LIB_DIR=<directory>` when the system has no `sqlite-devel` (see Requirements).
Use `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0` to keep the Rust target directory small.
Build only one directory at a time with Ninja on a machine with little memory, and run ctest with `-j3` while another build runs.

## Faster builds (developers)

These options are for a build with the tests (BUILD_TESTING on, the default). A build without the tests does not use them.

On automatically:

- One precompiled header for the common Qt headers. To switch it off, add `-DARAEPLAY_PRECOMPILED_HEADERS=OFF` to the configure command.
  Switch it off to check that each source file includes the headers that it needs.
- The compiler cache `ccache`, when the program is installed. CMake sets the launcher and the two ccache settings that a precompiled header needs.
  To use another launcher, add `-DCMAKE_CXX_COMPILER_LAUNCHER=<program>` to the configure command.
- The linker `mold`, or else `lld`, when the program is installed. To use another linker, add `-DCMAKE_EXE_LINKER_FLAGS=-fuse-ld=<linker>`.

To go faster, install the programs (Fedora):

```sh
sudo dnf install ccache mold
```

Run the configure command again after you install a program.
`-DCMAKE_CXX_FLAGS_DEBUG=-g1` gives smaller debug information. One test source then compiles about 12% faster, but the debugger shows no local variables.

## Run

```sh
build/bin/araeplay
```

## Install (optional)

The build creates the notification file and the desktop file. Run the install step for notifications and the desktop entry.

```sh
sudo cmake --install build
```

## AppImage (optional)

Run `packaging/appimage/build.sh` to build an AppImage in a podman container. The file is `dist/araeplay-<version>-<shorthash>-x86_64.AppImage`.
Read `packaging/appimage/README.md` for the requirements and the limits. The AppImage runs only on a system with a glibc that is as new as 2.43 or newer.
