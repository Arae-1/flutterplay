// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/traywindow.h"

#include "flutterplay_desktop/src/global_shortcuts.cxxqt.h"
#include "flutterplay_desktop/src/tray.cxxqt.h"
#include "ui/shim/windowactions.h"

#include <QIcon>
#include <QImage>
#include <QObject>
#include <QWindow>

namespace Flutterplay::Shim
{
void bindTrayWindow(Flutterplay::Rust::TrayIcon *tray, QWindow *previous, QWindow *window)
{
    if (previous && tray) {
        QObject::disconnect(previous, &QWindow::visibilityChanged, tray, nullptr);
        QObject::disconnect(previous, &QObject::destroyed, tray, nullptr);
    }
    if (window && tray) {
        QObject::connect(window, &QWindow::visibilityChanged, tray, [tray, window]() {
            tray->onWindowVisibilityChanged(isTrayWindowShown(window));
        });
        QObject::connect(window, &QObject::destroyed, tray, [tray]() {
            tray->clearWindow();
        });
    }
}

void bindGlobalShortcutsWindow(Flutterplay::Rust::GlobalShortcuts *shortcuts, QWindow *previous, QWindow *window)
{
    if (previous && shortcuts) {
        QObject::disconnect(previous, &QObject::destroyed, shortcuts, nullptr);
    }
    if (window && shortcuts) {
        QObject::connect(window, &QObject::destroyed, shortcuts, [shortcuts]() {
            shortcuts->clearWindow();
        });
    }
}

bool isTrayWindowShown(const QWindow *window)
{
    return window && window->isVisible() && window->visibility() != QWindow::Minimized;
}

void showTrayWindow(QWindow *window)
{
    Flutterplay::showAndActivate(window);
}

void hideTrayWindow(QWindow *window)
{
    if (window) {
        window->hide();
    }
}

QByteArray trayIconArgb(const QString &name, int size)
{
    const QIcon icon = QIcon::fromTheme(name);
    if (icon.isNull() || size <= 0) {
        return {};
    }
    const QImage image = icon.pixmap(size).toImage().convertToFormat(QImage::Format_ARGB32).scaled(size, size, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
    QByteArray bytes;
    bytes.reserve(size * size * 4);
    for (int y = 0; y < size; ++y) {
        const auto *line = reinterpret_cast<const QRgb *>(image.constScanLine(y));
        for (int x = 0; x < size; ++x) {
            bytes.append(static_cast<char>(qAlpha(line[x])));
            bytes.append(static_cast<char>(qRed(line[x])));
            bytes.append(static_cast<char>(qGreen(line[x])));
            bytes.append(static_cast<char>(qBlue(line[x])));
        }
    }
    return bytes;
}
} // namespace Flutterplay::Shim
