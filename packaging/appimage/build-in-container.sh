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
ICON_FILE="$SRC/data/icons/local.arae.flutterplay.svg"

# The AppImage tools run without FUSE inside the container.
export APPIMAGE_EXTRACT_AND_RUN=1
export ARCH=x86_64
# linuxdeploy has an old copy of strip that cannot read new ELF sections.
export NO_STRIP=1
# Cargo uses only the crates that the image build fetched (CARGO_HOME). No network in this step.
export CARGO_NET_OFFLINE=true

mkdir -p /work/bin
cp /tools/*.AppImage /work/bin/
chmod +x /work/bin/*.AppImage
export PATH="/work/bin:$PATH"

# The CMake sources of Corrosion and cxx-qt-cmake come from the image build, not from the network.
cmake -S "$SRC" -B "$BUILD" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_TESTING=OFF \
    -DCMAKE_INSTALL_PREFIX=/usr \
    -DFETCHCONTENT_FULLY_DISCONNECTED=ON \
    -DFETCHCONTENT_SOURCE_DIR_CORROSION=/opt/fetchcontent/corrosion \
    -DFETCHCONTENT_SOURCE_DIR_CXXQT=/opt/fetchcontent/cxx-qt-cmake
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

# The Qt plugins that linuxdeploy does not find by itself, because the program does not link to them:
# - platformthemes: the Plasma platform theme (reads kdeglobals: colors, fonts, icon theme, file dialogs)
# - styles: the Breeze widget style
# - iconengines: the SVG icon engine (the icon themes of the system have SVG icons)
# - wayland-*: the window integration for Wayland (without it, the program cannot use the Wayland platform)
QT_PLUGINS=/usr/lib/x86_64-linux-gnu/qt6/plugins
for plugin_dir in platformthemes styles iconengines wayland-shell-integration wayland-decoration-client wayland-graphics-integration-client; do
    mkdir -p "$APPDIR/usr/plugins/$plugin_dir"
done
cp "$QT_PLUGINS/platformthemes/KDEPlasmaPlatformTheme6.so" "$APPDIR/usr/plugins/platformthemes/"
cp "$QT_PLUGINS/styles/breeze6.so" "$APPDIR/usr/plugins/styles/"
cp "$QT_PLUGINS/iconengines/libqsvgicon.so" "$APPDIR/usr/plugins/iconengines/"
cp "$QT_PLUGINS/wayland-shell-integration/libxdg-shell.so" "$APPDIR/usr/plugins/wayland-shell-integration/"
cp "$QT_PLUGINS/wayland-decoration-client/"*.so "$APPDIR/usr/plugins/wayland-decoration-client/"
cp "$QT_PLUGINS/wayland-graphics-integration-client/"*.so "$APPDIR/usr/plugins/wayland-graphics-integration-client/"

# Settings of the Qt plugin of linuxdeploy.
export QMAKE=/usr/lib/qt6/bin/qmake6
export QML_SOURCES_PATHS="$SRC/src/ui:/work/extra-qml"
export EXTRA_PLATFORM_PLUGINS="libqwayland.so;libqoffscreen.so"

linuxdeploy-x86_64.AppImage \
    --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/flutterplay" \
    --desktop-file "$APPDIR/usr/share/applications/local.arae.flutterplay.desktop" \
    --icon-file "$ICON_FILE" \
    --custom-apprun "$PACKAGING/AppRun" \
    --deploy-deps-only "$APPDIR/usr/plugins/kf6/kirigami" \
    --deploy-deps-only "$APPDIR/usr/plugins/kf6/kwindowsystem" \
    --deploy-deps-only "$APPDIR/usr/plugins/platformthemes" \
    --deploy-deps-only "$APPDIR/usr/plugins/styles" \
    --deploy-deps-only "$APPDIR/usr/plugins/wayland-graphics-integration-client" \
    --plugin qt

if command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "$APPDIR/usr/bin/flutterplay"
fi

appimagetool-x86_64.AppImage --no-appstream --runtime-file /tools/runtime-x86_64 "$APPDIR" "/out/$APPIMAGE_NAME"
