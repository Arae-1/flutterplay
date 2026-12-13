<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# AppImage build

This directory has a local pipeline that builds an AppImage of flutterplay in a podman container.
Nothing is published or uploaded.

## Use

```sh
packaging/appimage/build.sh
```

The result is `dist/flutterplay-<version>-<shorthash>-x86_64.AppImage`. A changed working tree adds `-dirty` to the hash.
The directory `dist/` is not in git.

Run the file:

```sh
chmod +x dist/flutterplay-*.AppImage
dist/flutterplay-*.AppImage
```

Without FUSE, run `dist/flutterplay-*.AppImage --appimage-extract-and-run`.

## Install

The install script installs the AppImage files for one user by default.
The script extracts the desktop file, the icon file, and the metainfo file from the AppImage.
The script does not rebuild the AppImage.

### Install for one user

Run the script:

```sh
packaging/appimage/install.sh
```

Run the script with an AppImage path:

```sh
packaging/appimage/install.sh /path/to/flutterplay.AppImage
```

Give `--user` to select the user mode explicitly.

The script copies the source file to the install path.
The script does not move the source file.
The script does not delete the source file.
The install paths do not depend on the source directory.

Run the script with a source directory:

```sh
packaging/appimage/install.sh --source-dir ~/Downloads
```

Use `--source-dir=<dir>` or `--source-dir <dir>`.
The script searches the top level of the directory.
The script selects the newest file with a flutterplay file name pattern.
If the directory has one AppImage file only, the script uses that file.
The script prints an error and installs nothing if the directory has unrelated AppImage files only.
The error message lists the AppImage files in the directory.

Without a file path and without `--source-dir`, the script searches directories in this order:

1. The script directory.
2. The current directory.
3. The `dist` directory in the repository.
4. The Downloads directory.

The script uses the `dist` directory only for a copy in the repository layout.
The script uses `XDG_DOWNLOAD_DIR` for the Downloads directory first.
The script uses the output of `xdg-user-dir DOWNLOAD` second.
The script uses `~/Downloads` last.
The automatic search uses flutterplay file name patterns only.
The script does not select an unrelated AppImage file in the automatic search.

### Standalone copy

Copy `install.sh` and the AppImage file to one directory.
Run the script in that directory:

```sh
./install.sh
```

The script finds the AppImage file in the script directory.
The script installs the files at the fixed paths.

The user mode uses `XDG_DATA_HOME` for data files.
The default value of `XDG_DATA_HOME` is `~/.local/share`.
The user mode uses `XDG_BIN_HOME` for the symlink.
The default value of `XDG_BIN_HOME` is `~/.local/bin`.

| File | Default path |
| --- | --- |
| Payload file | `~/.local/share/appimages/flutterplay.AppImage` |
| Desktop file | `~/.local/share/applications/local.arae.flutterplay.desktop` |
| Icon file | `~/.local/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg` |
| Metainfo file | `~/.local/share/metainfo/local.arae.flutterplay.metainfo.xml` |
| Symlink | `~/.local/bin/flutterplay` |

### Install for all users

Run the script with the `--system` option:

```sh
packaging/appimage/install.sh --system
```

The script uses `sudo` in system mode.
The script installs the payload file at `/opt/flutterplay/flutterplay.AppImage`.
The script installs the desktop file at `/usr/local/share/applications/local.arae.flutterplay.desktop`.
The script installs the icon file at `/usr/local/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg`.
The script installs the metainfo file at `/usr/local/share/metainfo/local.arae.flutterplay.metainfo.xml`.
The script installs the symlink at `/usr/local/bin/flutterplay`.

### Upgrade

Run the install script again.
The script overwrites the payload file at the stable path `flutterplay.AppImage`.
The script does not create a version file for the payload.

### Remove

Run the script with the `--uninstall` option to remove the user install:

```sh
packaging/appimage/install.sh --uninstall
```

Run the script with the `--uninstall` option and the `--system` option to remove the system install:

```sh
packaging/appimage/install.sh --uninstall --system
```

The script removes the five installed files.
The script does not remove settings files.
Settings files stay on the disk.

### FUSE

The script prints a warning if `/dev/fuse` does not exist.
Install the `fuse3` package or the `fuse` package.
Use `--appimage-extract-and-run` to run the AppImage without FUSE.

## Requirements

- podman (rootless is enough), `curl`, `sha256sum`, and `git` on the build machine
- Network access for the first run: the base image, the packages of the image, the Rust toolchain, the CMake sources, the crates, and the downloads of the tools
- About 6 GB of disk space for the image and the build

The image build needs the network. It installs the Rust toolchain, fetches the CMake sources of Corrosion and cxx-qt-cmake, and runs `cargo fetch --locked` for the crates of `rust/Cargo.lock`.
The build step itself runs with `--network none` and `CARGO_NET_OFFLINE=true`. It uses the sources of the image. The repository is mounted read-only.
When `rust/Cargo.lock` changes, the image build fetches the crates again.

## Files

- `build.sh`: host entry. It downloads the tools into `dist/appimage-tools/`, checks the SHA-256 value of each file, builds the image, and starts the build.
- `install.sh`: installs the AppImage files for one user or for all users. It finds the AppImage file from a file path, from `--source-dir`, or from the automatic search. It extracts the desktop file, the icon file, and the metainfo file from the AppImage.
- `Containerfile`: the build environment. The base is `ubuntu:26.04`, pinned by digest. It adds rustup and the Rust toolchain, the CMake sources of Corrosion and cxx-qt-cmake, and the crates of `rust/Cargo.lock`.
- `build-in-container.sh`: configure and build with CMake (Release, no tests, no network), install into an AppDir, bundle with linuxdeploy and its Qt plugin, and pack with appimagetool.
- `AppRun`: start script. It adds the AppDir to `XDG_DATA_DIRS` and selects the Plasma platform theme.

## Versions

| Part | Version |
| --- | --- |
| Base image | Ubuntu 26.04 LTS, `sha256:157dc3d6e4a3e4f2c68d12df9df9ed6e808b59af6d4c3757b432b4f519916725` |
| Qt | 6.10.2 |
| KDE Frameworks | 6.24.0 |
| glibc | 2.43 |
| linuxdeploy | 1-alpha-20251107-1 |
| linuxdeploy-plugin-qt | 1-alpha-20250213-1 (the newest release; the SHA-256 value is from our own download, the release page has no digest) |
| appimagetool | 1.9.1 |
| AppImage runtime | type2-runtime 20251108 |
| Rust toolchain | 1.100.0 (the version in `rust/rust-toolchain.toml`, passed to the image build by `build.sh`; the stable channel of 2026-11-25 has the same version) |
| rustup | 1.29.3, `sha256:b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55` (the release archive) |
| Corrosion | v0.6.1, commit `1499b14e4906a2890f5cee1547c8848db261753d` (checked in the image build) |
| cxx-qt-cmake | 0.10.0, commit `64e63f560737b3b7f85ef8267c5918e4b8176d5a` (checked in the image build) |
| SQLite | the system library `libsqlite3-dev` (the Rust desktop crate links it) |

Debian 13 was not usable: it has Kirigami Addons 1.7, the program needs 1.8 or newer. Ubuntu 26.04 has the needed versions as packages.
The SHA-256 values of the downloads are in `build.sh`.

## The glibc rule

An AppImage does not bundle glibc, `libstdc++`, or `libgcc_s` (they are on the exclude list of linuxdeploy).
The AppImage was built on glibc 2.43 and with the `libstdc++` of GCC 15 or newer.
It runs only on a system with a glibc and a `libstdc++` that are the same age or newer.
Older systems (for example Ubuntu 24.04, Debian 12, Fedora 40) can fail to start with a message about `GLIBC_2.xx` or `GLIBCXX_3.4.xx`.
The libraries for graphics and display (libGL, libEGL, libX11, libxcb, libwayland) come from the system.

## Size

The AppImage is about 148 MB. About 400 MB is used after the extraction.
Most of the size is libmpv with FFmpeg and its codec libraries, ICU, and Qt.
`libKF6BreezeIcons` has the Breeze icons inside the library (about 26 MB). It cannot be removed without a break of the link.
No icon theme directory is in the AppDir. The program uses the icon theme of the system, because the AppRun keeps the system data directories in `XDG_DATA_DIRS`.
The only icon file is `data/icons/local.arae.flutterplay.svg`, the icon of the application.

## Theme

linuxdeploy bundles only the plugins that the program links to. These Qt plugins are copied by `build-in-container.sh`:

- `platformthemes/KDEPlasmaPlatformTheme6.so` (package `plasma-integration`): reads `~/.config/kdeglobals` for the color scheme, the fonts, the icon theme, and the file dialogs
- `styles/breeze6.so` (package `kde-style-breeze`): the widget style that `org.kde.desktop` draws with
- `iconengines/libqsvgicon.so`: the SVG icons of the icon themes of the system
- `wayland-shell-integration`, `wayland-decoration-client`, `wayland-graphics-integration-client`: without them the Wayland platform cannot create a window

The AppRun sets `QT_QPA_PLATFORMTHEME=kde`, unless the user set another value. The hook of linuxdeploy sets `gtk2` on GNOME and XFCE. The AppRun replaces `gtk2`, because the AppImage does not have that theme.
Without a `kdeglobals` file, the platform theme uses the Breeze defaults.
The icon theme comes from the system through `XDG_DATA_DIRS`. The AppImage has no icon theme.

## Settings, passwords, notifications

- Settings are in the normal `~/.config` and `~/.local/share` directories. The AppImage does not change them.
- QtKeychain talks to KWallet or to the Secret Service over D-Bus. D-Bus is a system service. The AppImage needs no library for it.
- `flutterplay.notifyrc` is in `usr/share/knotifications6` of the AppDir. The AppRun puts `usr/share` of the AppDir first in `XDG_DATA_DIRS`.
- The program has no translation files.
- MPRIS: the AppImage registers `org.mpris.MediaPlayer2.flutterplay` on the session bus. When another instance of the program owns this name, for example the native build, the AppImage registers `org.mpris.MediaPlayer2.flutterplay.instance<pid>`. A check with a private session bus showed the name of the extracted AppRun.

## Not verified

- A full check on a real KDE Plasma desktop (tray icon, all pages)
- X11 (the platform plugins `offscreen` and `wayland` ran)
- Other distributions and older systems (see the glibc rule)
- KWallet, Secret Service, notifications, and global shortcuts from the AppImage
- Playback of audio
- The match of the theme with the native build: fonts, the icon theme of the system, and the file dialogs. Only the accent color and the window icon were compared on a Plasma Wayland session.
- X11 and GNOME with the Plasma platform theme
- The check of the AppStream file: appimagetool runs with `--no-appstream`
- Updates: the AppImage has no update information and no zsync file
