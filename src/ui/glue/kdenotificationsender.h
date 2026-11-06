// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "ui/glue/notificationsender.h"

#include <QHash>
#include <QPointer>

class KNotification;

namespace Araeplay
{
/// A NotificationSender that uses KNotification.
///
/// The events "songChanged", "error", "group-member", "group-suggestion", "group-notice", and "group-error" are in the file araeplay.notifyrc, which the build installs. The file name is the name
/// of the component. The sender sets the component name itself, so that it does not depend on the name of the application.
///
/// To replace a notification, the sender keeps the last notification of each kind and sets the new texts and the new image on it.
/// The library then updates the notification that is on the screen. When the user or the timeout has closed the notification, the
/// library has deleted it, and the sender makes a new one.
class KdeNotificationSender : public NotificationSender
{
public:
    KdeNotificationSender();
    ~KdeNotificationSender() override;

    void send(Kind kind, const QString &title, const QString &text, const QImage &cover) override;

private:
    QHash<Kind, QPointer<KNotification>> m_open; ///< The last notification of each kind.
};
} // namespace Araeplay
