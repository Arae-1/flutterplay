// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Window tracking helpers for the Rust object TrayIcon (rust/crates/flutterplay-desktop/src/tray.rs).
// This shim holds no logic. The crate flutterplay_desktop compiles traywindow.cpp because it calls methods on Flutterplay::Rust::TrayIcon.

#include <QByteArray>
#include <QString>

class QWindow;

namespace Flutterplay::Rust
{
class GlobalShortcuts;
class TrayIcon;
} // namespace Flutterplay::Rust

namespace Flutterplay::Shim
{
/// Disconnect the previous window from `tray` and connect visibility and destruction signals of `window` to `tray`.
void bindTrayWindow(Flutterplay::Rust::TrayIcon *tray, QWindow *previous, QWindow *window);

/// Disconnect the previous window from `shortcuts` and connect the destruction signal of `window` to `shortcuts`.
void bindGlobalShortcutsWindow(Flutterplay::Rust::GlobalShortcuts *shortcuts, QWindow *previous, QWindow *window);

/// Return true when `window` is non-null, visible, and not minimized.
bool isTrayWindowShown(const QWindow *window);

/// Show, raise, and activate `window`.
void showTrayWindow(QWindow *window);

/// Hide `window` when `window` is non-null.
void hideTrayWindow(QWindow *window);

/// Draw the icon `name` of the icon theme at `size` by `size` pixels. Return the bytes in the order alpha, red, green, blue
/// (the pixmap format of the StatusNotifierItem specification). Return an empty array when the theme has no such icon.
QByteArray trayIconArgb(const QString &name, int size);
} // namespace Flutterplay::Shim
