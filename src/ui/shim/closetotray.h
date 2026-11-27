// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Close guard for the main window.
// This event filter delegates all close decisions to `Flutterplay::Rust::CloseToTrayGuard` (`flutterplay_desktop_logic::tray::CloseToTrayState`).

#include "rust/cxx.h"

#include <QObject>

#include <functional>

class QWindow;

namespace Flutterplay::Rust
{
class AppSettings;
class TrayIcon;
struct CloseToTrayGuard;
} // namespace Flutterplay::Rust

namespace Flutterplay::Shim
{
/// Handles close events on the main window and application quit events.
///
/// The window, settings, and tray icon must outlive this object.
class CloseToTray : public QObject
{
    Q_OBJECT

public:
    CloseToTray(QWindow *window,
                const Flutterplay::Rust::AppSettings *settings,
                const Flutterplay::Rust::TrayIcon *tray,
                std::function<bool()> needsConfirmation = {},
                QObject *parent = nullptr);
    ~CloseToTray() override;

Q_SIGNALS:
    /// Emitted when closing the main window must quit the application.
    void quitRequested();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    QWindow *m_window;
    const Flutterplay::Rust::AppSettings *m_settings;
    const Flutterplay::Rust::TrayIcon *m_tray;
    bool m_quitOnLastWindowClosed;
    std::function<bool()> m_needsConfirmation;
    ::rust::Box<Flutterplay::Rust::CloseToTrayGuard> m_guard;
};
} // namespace Flutterplay::Shim
