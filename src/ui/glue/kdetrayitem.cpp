// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/kdetrayitem.h"

#include <QDBusConnectionInterface>

namespace Araeplay
{
QString KdeTrayItem::watcherService()
{
    return QStringLiteral("org.kde.StatusNotifierWatcher");
}

KdeTrayItem::KdeTrayItem(const QString &iconName, const QDBusConnection &bus, QObject *parent)
    : TrayItem(parent)
    , m_iconName(iconName)
    , m_watcher(watcherService(), bus, QDBusServiceWatcher::WatchForOwnerChange)
{
    m_item.setCategory(KStatusNotifierItem::ApplicationStatus);
    m_item.setStatus(KStatusNotifierItem::Active);
    m_item.setIconByName(iconName);
    m_item.setStandardActionsEnabled(false);

    connect(&m_item, &KStatusNotifierItem::activateRequested, this, &TrayItem::activateRequested);
    connect(&m_item, &KStatusNotifierItem::secondaryActivateRequested, this, &TrayItem::secondaryActivateRequested);
    connect(&m_item, &KStatusNotifierItem::scrollRequested, this, [this](int delta, Qt::Orientation orientation) {
        if (orientation == Qt::Vertical) {
            Q_EMIT scrollRequested(delta);
        }
    });

    connect(&m_watcher, &QDBusServiceWatcher::serviceOwnerChanged, this, [this](const QString &, const QString &, const QString &newOwner) {
        setAvailable(!newOwner.isEmpty());
    });
    if (bus.interface()) {
        m_available = bus.interface()->isServiceRegistered(watcherService());
    }
}

void KdeTrayItem::setToolTip(const QString &title, const QString &subTitle)
{
    m_item.setToolTip(m_iconName, title, subTitle);
}

void KdeTrayItem::setContextMenu(QMenu *menu)
{
    m_item.setContextMenu(menu);
}

void KdeTrayItem::setAvailable(bool available)
{
    if (available != m_available) {
        m_available = available;
        Q_EMIT availableChanged();
    }
}
} // namespace Araeplay
