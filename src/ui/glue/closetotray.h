// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>

#include <functional>

class QWindow;

namespace Araeplay
{
class AppSettings;
class TrayIcon;

/// Decides what happens when the user closes the main window. This is the only place that does this.
///
/// With the option "Close to tray" on and a system tray there, a close hides the window and the application goes on. In every other
/// case the close quits the application, also when other windows (the settings window) are still open. So the object turns off
/// QGuiApplication::quitOnLastWindowClosed. The object sends quitRequested() for a close that quits. Windows other than the main window do not matter to the object.
///
/// A request to quit the application (QCoreApplication::quit(), from the tray menu, from MPRIS, or from the session) is never
/// refused: the object sees the quit event of the application and then lets every close pass.
class CloseToTray : public QObject
{
    Q_OBJECT

public:
    /// The window, the settings, and the tray must outlive the object.
    /// "needsConfirmation" tells whether a quit waits for the answer of the user. The window then stays open while the question is open.
    CloseToTray(QWindow *window, const AppSettings *settings, const TrayIcon *tray, std::function<bool()> needsConfirmation = {},
                QObject *parent = nullptr);
    ~CloseToTray() override;

Q_SIGNALS:
    /// The user closed the main window and the application does not go on in the tray. Connect this to the quit of the application.
    /// Use a queued connection, because the signal comes from inside the close event.
    void quitRequested();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    QWindow *m_window;
    const AppSettings *m_settings;
    const TrayIcon *m_tray;
    bool m_quitOnLastWindowClosed;
    std::function<bool()> m_needsConfirmation;
    bool m_quitting = false;
};
} // namespace Araeplay
