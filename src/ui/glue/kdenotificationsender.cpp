// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/kdenotificationsender.h"

#include <KNotification>

#include <QPixmap>

namespace Araeplay
{
namespace
{
const QString kComponentName = QStringLiteral("araeplay");
const QString kSongEvent = QStringLiteral("songChanged");
const QString kErrorEvent = QStringLiteral("error");
/// The icon of a notification that has no cover.
const QString kAppIconName = QStringLiteral("multimedia-audio-player");
const QString kErrorIconName = QStringLiteral("dialog-error");
} // namespace

KdeNotificationSender::KdeNotificationSender() = default;

KdeNotificationSender::~KdeNotificationSender() = default;

void KdeNotificationSender::send(Kind kind, const QString &title, const QString &text, const QImage &cover)
{
    QPointer<KNotification> &slot = kind == Kind::Song ? m_song : m_error;
    const bool isNew = slot.isNull();
    if (isNew) {
        slot = new KNotification(kind == Kind::Song ? kSongEvent : kErrorEvent);
        slot->setComponentName(kComponentName);
    }
    slot->setTitle(title);
    slot->setText(text);
    slot->setIconName(kind == Kind::Song ? kAppIconName : kErrorIconName);
    slot->setPixmap(cover.isNull() ? QPixmap() : QPixmap::fromImage(cover));
    if (isNew) {
        slot->sendEvent();
    }
}
} // namespace Araeplay
