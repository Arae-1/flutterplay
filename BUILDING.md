<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Building flutterplay

Build `flutterplay` on your own machine. The desktop binary requires the same Qt minor version at runtime that you use at build time.

## Linux Desktop

### Requirements

- CMake 3.24 or newer, Ninja, and a C++20 compiler
- Qt 6.8.0 or newer (`Core`, `DBus`, `Gui`, `Qml`, `Quick`, `QuickControls2`, `Widgets`; `Network` and `Test` only when `BUILD_TESTING` is on)
- KDE Frameworks 6.10.0 or newer (`Config`, `CoreAddons`, `I18n`, `IconThemes`)
- Extra CMake Modules (`ECM` 6.10.0 or newer), Kirigami, and Kirigami Addons 1.8.0 or newer
- QtKeychain for Qt 6, version 0.14.0 or newer
- `libmpv` development files (`mpv` via `pkg-config`)
- `libsqlite3` development files (the Rust core links the system SQLite library; if unavailable, pass `-DFLUTTERPLAY_SQLITE3_LIB_DIR=<directory>`)
- Qt SVG runtime plugin (for application icons)
- Rust `1.100.0` via `rustup` (pinned in `rust/rust-toolchain.toml`). The first CMake configure requires network access to fetch Corrosion, `cxx-qt-cmake`, and Cargo crates.

### Install System Packages

Fedora:

```sh
sudo dnf install cmake ninja-build gcc-c++ extra-cmake-modules \
    qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtsvg \
    kf6-kconfig-devel kf6-kcoreaddons-devel \
    kf6-ki18n-devel kf6-kiconthemes-devel \
    kf6-kirigami-devel kf6-kirigami-addons-devel \
    qtkeychain-qt6-devel mpv-devel sqlite-devel
```

Debian and Ubuntu (use a release that provides Qt 6.8.0+ and KDE Frameworks 6.10.0+):

```sh
sudo apt install cmake ninja-build g++ pkgconf extra-cmake-modules \
    qt6-base-dev qt6-declarative-dev qt6-svg-plugins \
    libkf6config-dev libkf6coreaddons-dev \
    libkf6i18n-dev libkf6iconthemes-dev \
    libkirigami-dev kirigami-addons-dev \
    qtkeychain-qt6-dev libmpv-dev libsqlite3-dev
```

Arch Linux:

```sh
sudo pacman -S --needed cmake ninja gcc pkgconf extra-cmake-modules \
    qt6-base qt6-declarative qt6-svg \
    kconfig kcoreaddons ki18n kiconthemes \
    kirigami kirigami-addons qtkeychain-qt6 mpv sqlite
```

### Configure, Build, Test, and Install

Run these commands from the repository root:

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
```

Run the desktop binary:

```sh
build/bin/flutterplay
```

Run the CTest suite (some tests start a private D-Bus session and require `dbus-daemon`; they skip if `dbus-daemon` is absent):

```sh
ctest --test-dir build --output-on-failure
```

Install the binary, desktop entry, AppStream metadata, and notification files:

```sh
sudo cmake --install build
```

### Developer Build Flags and Speedups

- `-DBUILD_TESTING=OFF`: Skip building tests. This removes the requirement for Qt `Network` and Qt `Test`, and disables developer build speedups.
- `-DFLUTTERPLAY_SQLITE3_LIB_DIR=<directory>`: Point CMake to a directory containing `libsqlite3.so` when `sqlite-devel` / `libsqlite3-dev` is not installed.
- `-DFLUTTERPLAY_PRECOMPILED_HEADERS=OFF`: Disable the shared Qt precompiled header (active by default when `BUILD_TESTING=ON`) to verify that every source file includes its own headers.
- `ccache`: CMake enables `ccache` automatically when installed and `BUILD_TESTING=ON`. Override with `-DCMAKE_CXX_COMPILER_LAUNCHER=<program>`.
- `mold` / `lld`: CMake selects `mold` or `lld` automatically when installed and `BUILD_TESTING=ON`. Override with `-DCMAKE_EXE_LINKER_FLAGS=-fuse-ld=<linker>`.
- `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`: Keep the `rust/target/` directory smaller during local development.
- `-DCMAKE_CXX_FLAGS_DEBUG=-g1`: Emit smaller debug info for faster debug compiles.

---

## Android App

### Requirements

- JDK 17 or newer
- Android SDK configured with:
  - `compileSdk`: 37 (`minorApiLevel = 2`)
  - `minSdk`: 33
  - `buildToolsVersion`: `37.0.0`
  - `ndkVersion`: `30.0.16248370`
- `cargo-ndk` (`cargo install cargo-ndk`)
- Rust targets `aarch64-linux-android` and `x86_64-linux-android` (declared in `rust/rust-toolchain.toml` and installed automatically by `rustup`)

### Automatic UniFFI and NDK Build

Gradle hooks `preBuild` to `buildRust`. During any APK build, Gradle automatically runs:

1. `buildRustLibraries`: invokes `cargo ndk` for `arm64-v8a` and `x86_64` to compile `flutterplay_android` (`--release --locked`).
2. `generateUniffiBindings`: invokes `cargo run --locked -p uniffi-bindgen` to generate Kotlin bindings into `android/app/build/generated/source/uniffi/kotlin`.

### Build Debug and Release APKs

Run Gradle from the `android/` directory:

```sh
cd android
./gradlew assembleDebug
```

Build a signed release APK:

```sh
cd android
./gradlew assembleRelease
```

### Release Signing

`assembleRelease` requires signing credentials via Gradle properties (`~/.gradle/gradle.properties`) or environment variables:

- `FLUTTERPLAY_KEYSTORE`: Path to the keystore file
- `FLUTTERPLAY_KEYSTORE_PASSWORD`: Keystore password
- `FLUTTERPLAY_KEY_ALIAS`: Signing key alias
- `FLUTTERPLAY_KEY_PASSWORD`: Signing key password

### APK Output Paths

- Debug APK: `android/app/build/outputs/apk/debug/app-debug.apk`
- Release APK: `android/app/build/outputs/apk/release/app-release.apk`

---

## Headless Server (`flutterplayd`) and Web Remote (`remote/`)

### Build and Run `flutterplayd`

Build the headless server daemon from `rust/`:

```sh
cd rust
cargo build --release -p flutterplay-server
```

The binary is written to `rust/target/release/flutterplayd`.

Run `flutterplayd` (defaults to `--bind 0.0.0.0 --port 8765`):

```sh
./target/release/flutterplayd --bind 127.0.0.1 --port 8765 --token <your-token>
```

Common flags:

- `--bind <ip>`: Bind address (default: `0.0.0.0`)
- `--port <port>`: HTTP/WebSocket port (default: `8765`)
- `--token <token>`: Bearer token for API and WebSocket authentication
- `--no-auth`: Disable authentication even if a token is configured
- `--cors`: Enable CORS headers
- `--config-dir <path>`: Override config directory
- `--data-dir <path>`: Override data directory
- `--ao <driver>`: Override `mpv` audio output driver (for example, `pulse`, `alsa`, `null`)
- `--audio-device <dev>`: Override `mpv` audio device
- `-h`, `--help`: Print help information
- `-V`, `--version`: Print version information

### Connect the Web Remote (`remote/`)

`flutterplayd` embeds the static files from `remote/` at compile time and serves them directly at `http://<host>:<port>/`. Open that URL in a browser to use the web remote.

To serve `remote/` from an external static web server instead, start `flutterplayd` (or the desktop app HTTP API) with CORS enabled (`--cors`) and configure the remote client to target the API base URL. See [docs/HTTP_API.md](docs/HTTP_API.md) for the full API specification.

---

## Rust Workspace Tests and Core Boundary Check

Run the Rust workspace test suite from `rust/`:

```sh
cd rust
cargo test --workspace
```

Verify that core and mobile crates do not pull in forbidden desktop or Linux-only dependencies:

```sh
./tools/mobile/check-core-boundary.sh
```

---

## AppImage Packaging (Optional)

Build a local `x86_64` AppImage inside a Podman container from the repository root:

```sh
packaging/appimage/build.sh
```

The output file is `dist/flutterplay-<version>-<shorthash>-x86_64.AppImage`. Read [packaging/appimage/README.md](packaging/appimage/README.md) for container requirements and glibc compatibility notes.
