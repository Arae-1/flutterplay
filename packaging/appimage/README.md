<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# AppImage build

This directory has a local pipeline that builds an AppImage of araeplay in a podman container.
Nothing is published or uploaded.

## Use

```sh
packaging/appimage/build.sh
```

The result is `dist/araeplay-<version>-<shorthash>-x86_64.AppImage`. A changed working tree adds `-dirty` to the hash.
The directory `dist/` is not in git.

Run the file:

```sh
chmod +x dist/araeplay-*.AppImage
dist/araeplay-*.AppImage
```

Without FUSE, run `dist/araeplay-*.AppImage --appimage-extract-and-run`.

## Requirements

- podman (rootless is enough), `curl`, `sha256sum`, and `git` on the build machine
- Network access for the first run: the base image, the packages of the image, and the downloads of the tools
- About 6 GB of disk space for the image and the build

The build step itself runs with `--network none`. The repository is mounted read-only.

## Files

- `build.sh`: host entry. It downloads the tools into `dist/appimage-tools/`, checks the SHA-256 value of each file, builds the image, and starts the build.
- `Containerfile`: the build environment. The base is `ubuntu:26.04`, pinned by digest.
- `build-in-container.sh`: configure and build with CMake (Release, no tests), install into an AppDir, bundle with linuxdeploy and its Qt plugin, and pack with appimagetool.
- `AppRun`: start script. It adds the AppDir to `XDG_DATA_DIRS`.
- `multimedia-audio-player.svg`: the icon file that the AppImage format needs.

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
| libsodium | 1.0.22, built from source (Ubuntu has 1.0.18, the program needs 1.0.19 or newer) |

Debian 13 was not usable: it has Kirigami Addons 1.7, the program needs 1.8 or newer. Ubuntu 26.04 has the needed versions as packages.
The SHA-256 values of the downloads are in `build.sh`.

## The glibc rule

An AppImage does not bundle glibc, `libstdc++`, or `libgcc_s` (they are on the exclude list of linuxdeploy).
The AppImage was built on glibc 2.43 and with the `libstdc++` of GCC 15 or newer.
It runs only on a system with a glibc and a `libstdc++` that are the same age or newer.
Older systems (for example Ubuntu 24.04, Debian 12, Fedora 40) can fail to start with a message about `GLIBC_2.xx` or `GLIBCXX_3.4.xx`.
The libraries for graphics and display (libGL, libEGL, libX11, libxcb, libwayland) come from the system.

## Size

The AppImage is about 140 MB. About 360 MB is used after the extraction.
Most of the size is libmpv with FFmpeg and its codec libraries, ICU, and Qt.
`libKF6BreezeIcons` has the Breeze icons inside the library (about 26 MB). It cannot be removed without a break of the link.
No icon theme directory is in the AppDir. The program uses the icon theme of the system, because the AppRun keeps the system data directories in `XDG_DATA_DIRS`.
The only icon file is `multimedia-audio-player.svg`, a fallback for the AppImage format.

## Settings, passwords, notifications

- Settings are in the normal `~/.config` and `~/.local/share` directories. The AppImage does not change them.
- QtKeychain talks to KWallet or to the Secret Service over D-Bus. D-Bus is a system service. The AppImage needs no library for it.
- `araeplay.notifyrc` is in `usr/share/knotifications6` of the AppDir. The AppRun puts `usr/share` of the AppDir first in `XDG_DATA_DIRS`.
- The program has no translation files.

## Not verified

- A start on a real KDE Plasma desktop (window, tray icon, Kirigami colors with the color scheme of the desktop)
- Wayland and X11 (only the platform plugin `offscreen` ran)
- Other distributions and older systems (see the glibc rule)
- KWallet, Secret Service, notifications, global shortcuts, and MPRIS from the AppImage
- Playback of audio
- The KDE platform theme: the AppImage does not bundle the plugin `plasma-integration`. The file dialogs and the style can differ from the native ones.
- The check of the AppStream file: appimagetool runs with `--no-appstream`
- Updates: the AppImage has no update information and no zsync file
