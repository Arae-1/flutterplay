// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/shortcutregistry.h"

#include <QDBusConnection>
#include <QObject>

namespace Araeplay
{
/// A ShortcutRegistry that uses KGlobalAccel (the service "org.kde.kglobalaccel" of the desktop).
///
/// The component name is the application name, and the display name in System Settings is the application display name.
/// The library saves user keys in "kglobalshortcutsrc" and restores them when actions register again.
/// The library always uses the session bus.
class KdeShortcutRegistry : public ShortcutRegistry
{
public:
    /// Construct the registry and check for the service on bus.
    explicit KdeShortcutRegistry(const QDBusConnection &bus = QDBusConnection::sessionBus());
    ~KdeShortcutRegistry() override;

    bool isAvailable() const override
    {
        return m_available;
    }
    void registerAction(QAction *action) override;
    QKeySequence shortcut(const QAction *action) const override;
    bool setShortcut(QAction *action, const QKeySequence &sequence) override;
    void setChangeCallback(ChangeCallback callback) override;

    /// Return the D-Bus service name of KGlobalAccel.
    static QString service();

private:
    bool m_available = false;
    bool m_connected = false;
    ChangeCallback m_callback;
    QObject m_context;
};
} // namespace Araeplay
