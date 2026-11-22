// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/traywindow.h"

#include "araeplay_desktop/src/global_shortcuts.cxxqt.h"
#include "araeplay_desktop/src/tray.cxxqt.h"
#include "ui/glue/windowactions.h"

#include <QObject>
#include <QWindow>

namespace Araeplay::Shim
{
void bindTrayWindow(Araeplay::Rust::TrayIcon *tray, QWindow *previous, QWindow *window)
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

void bindGlobalShortcutsWindow(Araeplay::Rust::GlobalShortcuts *shortcuts, QWindow *previous, QWindow *window)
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
    Araeplay::showAndActivate(window);
}

void hideTrayWindow(QWindow *window)
{
    if (window) {
        window->hide();
    }
}
} // namespace Araeplay::Shim
