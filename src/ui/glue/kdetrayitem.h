// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/trayitem.h"

#include <QDBusConnection>
#include <QDBusServiceWatcher>

#include <KStatusNotifierItem>

namespace Araeplay
{
/// A TrayItem that is a KStatusNotifierItem (the StatusNotifierItem protocol of the desktop).
///
/// The icon has the status "Active" for the whole run of the application, so that the tray never hides it. The item turns off the
/// standard actions of the library (its own Quit and Minimize), because TrayIcon makes the menu. The item does not set a window, so
/// the library shows no window by itself and only sends the signals.
///
/// The tray is available when the bus has the service "org.kde.StatusNotifierWatcher". The item follows the service while the
/// application runs.
class KdeTrayItem : public TrayItem
{
    Q_OBJECT

public:
    /// "iconName" is the name of an icon of the icon theme. "bus" is the bus on which the item looks for the watcher service.
    /// The library always shows the icon through the session bus.
    explicit KdeTrayItem(const QString &iconName, const QDBusConnection &bus = QDBusConnection::sessionBus(), QObject *parent = nullptr);

    bool isAvailable() const override
    {
        return m_available;
    }
    void setToolTip(const QString &title, const QString &subTitle) override;
    void setContextMenu(QMenu *menu) override;

    /// The name of the service that a system tray provides.
    static QString watcherService();

private:
    void setAvailable(bool available);

    KStatusNotifierItem m_item;
    QString m_iconName;
    QDBusServiceWatcher m_watcher;
    bool m_available = false;
};
} // namespace Araeplay
