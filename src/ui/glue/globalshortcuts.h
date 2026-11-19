// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QAbstractListModel>
#include <QList>
#include <QPointer>
#include <QStringList>
#include <QVariantList>
#include <QWindow>

#include <functional>
#include <memory>

class QAction;

namespace Araeplay
{
class PlaybackController;
class ShortcutRegistry;

/// The global shortcuts of the application: Play/Pause, Next Song, Previous Song, Stop, Volume Up, Volume Down,
/// Speed Up, Speed Down, Show araeplay, Show Mini Player, and Sleep Timer.
///
/// The actions have no default key. The user assigns keys in the Shortcuts settings page or in desktop settings.
/// Volume Up and Volume Down change the volume by one volume step of the controller.
/// Show araeplay shows the main window and asks for focus. It does nothing until setWindow() sets the window.
/// Show Mini Player emits miniPlayerRequested(). Sleep Timer emits sleepTimerRequested().
///
/// When the registry is not available, the object makes no registration and writes one message to the log.
class GlobalShortcuts : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(bool available READ isAvailable CONSTANT)
    Q_PROPERTY(QVariantList entries READ entries NOTIFY entriesChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        LabelRole,
        SequenceRole,
    };

    /// Construct the global shortcuts. The controller must outlive this object.
    GlobalShortcuts(std::unique_ptr<ShortcutRegistry> registry, PlaybackController *controller, QObject *parent = nullptr);
    ~GlobalShortcuts() override;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    /// Return true when the global shortcut service is available.
    bool isAvailable() const;

    /// Return all global shortcut entries with id, label, and sequence.
    QVariantList entries() const;

    /// Return the active portable key sequence for id, or an empty string.
    Q_INVOKABLE QString sequence(const QString &id) const;

    /// Set the global shortcut for id to sequence. Return true when the registry accepts the change.
    Q_INVOKABLE bool setGlobalShortcut(const QString &id, const QString &sequence);

    /// Clear all global shortcuts.
    Q_INVOKABLE void resetAll();

    /// Set the main window. The window must outlive this object, or be set to nullptr before it ends.
    void setWindow(QWindow *window);

    /// Return all actions in registration order.
    QList<QAction *> actions() const
    {
        return m_actions;
    }
    /// Return the action with the given object name, or nullptr.
    QAction *action(const QString &name) const;

Q_SIGNALS:
    void miniPlayerRequested();
    void sleepTimerRequested();
    void entriesChanged();

private:
    void addAction(const QString &name, const QString &text, std::function<void()> command);
    int indexOfAction(const QAction *action) const;

    std::unique_ptr<ShortcutRegistry> m_registry;
    PlaybackController *m_controller;
    QPointer<QWindow> m_window;
    QList<QAction *> m_actions;
    QStringList m_sequences;
};
} // namespace Araeplay
