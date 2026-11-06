// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/kdeshortcutregistry.h"

#include <KGlobalAccel>

#include <QAction>
#include <QDBusConnectionInterface>
#include <QKeySequence>

namespace Araeplay
{
KdeShortcutRegistry::KdeShortcutRegistry(const QDBusConnection &bus)
{
    QDBusConnectionInterface *interface = bus.interface();
    if (!interface) {
        return;
    }
    const auto startable = interface->activatableServiceNames();
    m_available = interface->isServiceRegistered(service()) || (startable.isValid() && startable.value().contains(service()));
}

QString KdeShortcutRegistry::service()
{
    return QStringLiteral("org.kde.kglobalaccel");
}

void KdeShortcutRegistry::registerAction(QAction *action)
{
    // No default key. The saved key of the user loads by itself.
    KGlobalAccel::setGlobalShortcut(action, QKeySequence());
}
} // namespace Araeplay
