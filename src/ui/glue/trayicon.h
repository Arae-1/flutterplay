// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/trayitem.h"

#include <QObject>
#include <QPointer>
#include <QWindow>

#include <memory>

class QAction;

namespace Araeplay
{
class PlaybackController;

/// The system tray icon of the application: its menu, its tool tip, and what a click, a middle click, and a scroll do.
///
/// Menu: Play/Pause, Next, Previous, a separator, Show or Hide (the main window), Mini player, Settings, Quit.
/// A click toggles the main window. A middle click toggles play and pause. A scroll changes the volume by one volume step of the controller.
/// The tool tip shows the title and the artist of the current song and the state of the playback. It shows only the name of the
/// application when the queue has no current song.
/// The object does not quit the application, does not open the settings, and does not show the mini player itself. It sends
/// quitRequested(), settingsRequested(), and miniPlayerRequested().
///
/// The object needs the main window for the commands that show and hide it. The window is set after the QML is loaded
/// (setWindow()). Until then, those commands do nothing.
class TrayIcon : public QObject
{
    Q_OBJECT
    /// True when a system tray is there. The pages of the settings use this to switch off the option "Close to tray".
    Q_PROPERTY(bool available READ isAvailable NOTIFY availableChanged)

public:
    /// The controller must outlive the object.
    TrayIcon(std::unique_ptr<TrayItem> item, PlaybackController *controller, QObject *parent = nullptr);
    ~TrayIcon() override;

    bool isAvailable() const
    {
        return m_item->isAvailable();
    }

    /// Set the main window. The window must outlive the object, or be set to nullptr before it ends.
    void setWindow(QWindow *window);
    QWindow *window() const
    {
        return m_window;
    }

    /// True when the main window is on the screen (shown and not minimized).
    bool isWindowShown() const;
    /// Show the main window, raise it, and ask for the focus. A minimized window comes back.
    void showWindow();
    /// Hide the window when it is shown. Else show it.
    void toggleWindow();

Q_SIGNALS:
    void availableChanged();
    void settingsRequested();
    /// The user asked for the mini player. The owner of the mini player shows it, or hides it when it is on the screen.
    void miniPlayerRequested();
    void quitRequested();

private:
    QAction *addAction(const QString &name, QObject *receiver = nullptr);
    void updateActions();
    void updateToolTip();
    void scroll(int delta);
    /// Without a tray, nobody can bring a hidden window back. So the window comes back when the tray ends.
    void handleAvailableChanged();

    std::unique_ptr<TrayItem> m_item;
    PlaybackController *m_controller;
    QPointer<QWindow> m_window;
    QAction *m_playPause = nullptr;
    QAction *m_next = nullptr;
    QAction *m_previous = nullptr;
    QAction *m_toggleWindow = nullptr;
};
} // namespace Araeplay
