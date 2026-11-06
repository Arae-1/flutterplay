// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/shortcutregistry.h"

#include <QDBusConnection>

namespace Araeplay
{
/// A ShortcutRegistry that is KGlobalAccel (the service "org.kde.kglobalaccel" of the desktop).
///
/// The component of the shortcuts is the name of the application. Its display name in System Settings is the display name of the
/// application. The library saves the keys of the user in "kglobalshortcutsrc" and gives them back when the actions register again.
/// The library always uses the session bus.
///
/// The service is available when it has a name on the bus or the bus can start it. The object checks this when it is made.
class KdeShortcutRegistry : public ShortcutRegistry
{
public:
    /// "bus" is the bus on which the object looks for the service.
    explicit KdeShortcutRegistry(const QDBusConnection &bus = QDBusConnection::sessionBus());

    bool isAvailable() const override
    {
        return m_available;
    }
    void registerAction(QAction *action) override;

    /// The name of the service of the library.
    static QString service();

private:
    bool m_available = false;
};
} // namespace Araeplay
