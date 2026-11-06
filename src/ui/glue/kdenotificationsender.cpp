// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/kdenotificationsender.h"

#include <KNotification>

#include <QPixmap>

namespace Araeplay
{
namespace
{
const QString kComponentName = QStringLiteral("araeplay");
/// The name of the event in araeplay.notifyrc.
QString eventName(NotificationSender::Kind kind)
{
    using Kind = NotificationSender::Kind;
    switch (kind) {
    case Kind::Song:
        return QStringLiteral("songChanged");
    case Kind::Error:
        return QStringLiteral("error");
    case Kind::GroupMember:
        return QStringLiteral("group-member");
    case Kind::GroupSuggestion:
        return QStringLiteral("group-suggestion");
    case Kind::GroupNotice:
        return QStringLiteral("group-notice");
    case Kind::GroupError:
        return QStringLiteral("group-error");
    }
    return {};
}

bool isError(NotificationSender::Kind kind)
{
    return kind == NotificationSender::Kind::Error || kind == NotificationSender::Kind::GroupError;
}
/// The icon of a notification that has no cover.
const QString kAppIconName = QStringLiteral("multimedia-audio-player");
const QString kErrorIconName = QStringLiteral("dialog-error");
} // namespace

KdeNotificationSender::KdeNotificationSender() = default;

KdeNotificationSender::~KdeNotificationSender() = default;

void KdeNotificationSender::send(Kind kind, const QString &title, const QString &text, const QImage &cover)
{
    QPointer<KNotification> &slot = m_open[kind];
    const bool isNew = slot.isNull();
    if (isNew) {
        slot = new KNotification(eventName(kind));
        slot->setComponentName(kComponentName);
    }
    slot->setTitle(title);
    slot->setText(text);
    slot->setIconName(isError(kind) ? kErrorIconName : kAppIconName);
    slot->setPixmap(cover.isNull() ? QPixmap() : QPixmap::fromImage(cover));
    if (isNew) {
        slot->sendEvent();
    }
}
} // namespace Araeplay
