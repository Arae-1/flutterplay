// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QPointer>
#include <QWindow>

#include <functional>
#include <memory>

class QAction;

namespace Araeplay
{
class PlaybackController;
class ShortcutRegistry;

/// The global shortcuts of the application: Play/Pause, Next Song, Previous Song, Stop, Volume Up, Volume Down, Show araeplay, and
/// Show Mini Player, and Sleep Timer.
///
/// The actions have no default key. The user assigns the keys in the shortcut settings of the desktop, where the actions are in the
/// component of the application. Volume Up and Volume Down change the volume by one volume step of the controller. Show araeplay shows the
/// main window and asks for the focus. It does nothing until the window is set (setWindow()). Show Mini Player sends
/// miniPlayerRequested(). The owner of the mini player shows it, or hides it when it is on the screen. Sleep Timer sends sleepTimerRequested().
/// The owner of the sleep timer cancels a timer that waits, or else starts one.
///
/// When the registry is not available, the object makes no registration and writes one message to the log.
class GlobalShortcuts : public QObject
{
    Q_OBJECT

public:
    /// The controller must outlive the object.
    GlobalShortcuts(std::unique_ptr<ShortcutRegistry> registry, PlaybackController *controller, QObject *parent = nullptr);
    ~GlobalShortcuts() override;

    /// Set the main window. The window must outlive the object, or be set to nullptr before it ends.
    void setWindow(QWindow *window);

    /// The actions in the order of the list above.
    QList<QAction *> actions() const
    {
        return m_actions;
    }
    /// The action with an object name, or nullptr.
    QAction *action(const QString &name) const;

Q_SIGNALS:
    void miniPlayerRequested();
    void sleepTimerRequested();

private:
    void addAction(const QString &name, const QString &text, std::function<void()> command);

    std::unique_ptr<ShortcutRegistry> m_registry;
    PlaybackController *m_controller;
    QPointer<QWindow> m_window;
    QList<QAction *> m_actions;
};
} // namespace Araeplay
