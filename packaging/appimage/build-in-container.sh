#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs in the container. Builds the program, bundles it with linuxdeploy, and writes the AppImage.
# Mounts: /src (repository, read-only), /tools (linuxdeploy tools, read-only), /out (output, writable).
# Variable: APPIMAGE_NAME, the file name of the AppImage.
set -euo pipefail

: "${APPIMAGE_NAME:?APPIMAGE_NAME is not set}"
SRC=/src
BUILD=/work/build
APPDIR=/work/AppDir
PACKAGING="$SRC/packaging/appimage"

# The AppImage tools run without FUSE inside the container.
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH=x86_64
# linuxdeploy has an old copy of strip that cannot read new ELF sections.
export NO_STRIP=1

mkdir -p /work/bin
cp /tools/*.AppImage /work/bin/
chmod +x /work/bin/*.AppImage
export PATH="/work/bin:$PATH"

# libsodium 1.0.19 or newer is not in the package list of the base image.
tar -xzf /tools/libsodium-*.tar.gz -C /work
(cd /work/libsodium-* && ./configure --prefix=/usr/local --disable-static && make -j"$(nproc)" && make install)
export PKG_CONFIG_PATH=/usr/local/lib/pkgconfig

cmake -S "$SRC" -B "$BUILD" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTING=OFF \
    -DCMAKE_INSTALL_PREFIX=/usr
cmake --build "$BUILD"
DESTDIR="$APPDIR" cmake --install "$BUILD"

# The program selects the QML style org.kde.desktop at run time. The QML import scanner cannot see this import.
# A file with the import makes the scanner find the style and the modules that it needs.
mkdir -p /work/extra-qml
cat > /work/extra-qml/Style.qml <<'QML'
import QtQuick
import org.kde.desktop
Item {}
QML

# The KDE Frameworks plugins that the libraries load at run time (Kirigami platform theme, window system).
KF6_PLUGINS=/usr/lib/x86_64-linux-gnu/qt6/plugins/kf6
mkdir -p "$APPDIR/usr/plugins/kf6"
cp -r "$KF6_PLUGINS/kirigami" "$KF6_PLUGINS/kwindowsystem" "$APPDIR/usr/plugins/kf6/"

# Settings of the Qt plugin of linuxdeploy.
export QMAKE=/usr/lib/qt6/bin/qmake6
export QML_SOURCES_PATHS="$SRC/src/ui:/work/extra-qml"
export EXTRA_PLATFORM_PLUGINS="libqwayland.so;libqoffscreen.so"

linuxdeploy-x86_64.AppImage \
    --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/araeplay" \
    --desktop-file "$APPDIR/usr/share/applications/local.arae.araeplay.desktop" \
    --icon-file "$PACKAGING/multimedia-audio-player.svg" \
    --custom-apprun "$PACKAGING/AppRun" \
    --deploy-deps-only "$APPDIR/usr/plugins/kf6/kirigami" \
    --deploy-deps-only "$APPDIR/usr/plugins/kf6/kwindowsystem" \
    --plugin qt

appimagetool-x86_64.AppImage --no-appstream --runtime-file /tools/runtime-x86_64 "$APPDIR" "/out/$APPIMAGE_NAME"
