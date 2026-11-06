// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QObject>
#include <QString>

class QMenu;

namespace Araeplay
{
/// The icon in the system tray, as TrayIcon uses it. The interface hides the desktop library, so that a test can
/// use a fake item.
class TrayItem : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;
    ~TrayItem() override;

    /// True when a system tray is there to show the icon.
    virtual bool isAvailable() const = 0;
    virtual void setToolTip(const QString &title, const QString &subTitle) = 0;
    /// Set the menu of the icon. The item owns the menu.
    virtual void setContextMenu(QMenu *menu) = 0;

Q_SIGNALS:
    void availableChanged();
    /// The user clicked the icon.
    void activateRequested();
    /// The user clicked the icon with the middle button.
    void secondaryActivateRequested();
    /// The user scrolled on the icon. A positive value is up.
    void scrollRequested(int delta);
};
} // namespace Araeplay
