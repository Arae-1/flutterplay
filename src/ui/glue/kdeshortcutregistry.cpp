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

KdeShortcutRegistry::~KdeShortcutRegistry() = default;

QString KdeShortcutRegistry::service()
{
    return QStringLiteral("org.kde.kglobalaccel");
}

void KdeShortcutRegistry::registerAction(QAction *action)
{
    // Do not set a default key so that KGlobalAccel loads the saved user key.
    KGlobalAccel::setGlobalShortcut(action, QKeySequence());
}

QKeySequence KdeShortcutRegistry::shortcut(const QAction *action) const
{
    if (!m_available || !action) {
        return {};
    }
    const QList<QKeySequence> list = KGlobalAccel::self()->shortcut(action);
    return list.isEmpty() ? QKeySequence() : list.first();
}

bool KdeShortcutRegistry::setShortcut(QAction *action, const QKeySequence &sequence)
{
    if (!m_available || !action) {
        return false;
    }
    const QList<QKeySequence> sequences = sequence.isEmpty() ? QList<QKeySequence>{} : QList<QKeySequence>{sequence};
    return KGlobalAccel::self()->setShortcut(action, sequences, KGlobalAccel::NoAutoloading);
}

void KdeShortcutRegistry::setChangeCallback(ChangeCallback callback)
{
    m_callback = std::move(callback);
    if (m_available && !m_connected) {
        m_connected = true;
        QObject::connect(KGlobalAccel::self(), &KGlobalAccel::globalShortcutChanged, &m_context, [this](QAction *action, const QKeySequence &sequence) {
            if (m_callback) {
                m_callback(action, sequence);
            }
        });
    }
}
} // namespace Araeplay
