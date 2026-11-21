// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/shim/playback.h"

#include "core/api/records.h"
#include "core/library/sortspec.h"
#include "core/queue/starttrace.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QMetaObject>
#include <QMetaProperty>
#include <QQuickItem>
#include <QQuickWindow>

namespace Araeplay::Shim
{
bool isSong(const QVariant &value)
{
    return value.canConvert<Song>();
}

QString songId(const QVariant &value)
{
    return value.canConvert<Song>() ? value.value<Song>().id : QString();
}

void songFieldsOf(const QVariant &value, QMap<QString, QVariant> &fields)
{
    if (!value.canConvert<Song>()) {
        return;
    }
    const Song song = value.value<Song>();
    // The properties of the gadget are the names of the fields that QML sees. The value of each one is read as QML reads it.
    const QMetaObject *meta = &Song::staticMetaObject;
    for (int index = meta->propertyOffset(); index < meta->propertyCount(); ++index) {
        const QMetaProperty property = meta->property(index);
        fields.insert(QString::fromLatin1(property.name()), property.readOnGadget(&song));
    }
}

void listKeysOf(const QMap<QString, QVariant> &list, QMap<QString, QVariant> &keys)
{
    // The same keys as songQueryFromList (src/core/library/libraryquery.cpp). The conversion of the sort is the one there.
    keys.insert(QStringLiteral("albumId"), list.value(QStringLiteral("albumId")).toString());
    keys.insert(QStringLiteral("artistId"), list.value(QStringLiteral("artistId")).toString());
    keys.insert(QStringLiteral("genre"), list.value(QStringLiteral("genre")).toString());
    keys.insert(QStringLiteral("playlistId"), list.value(QStringLiteral("playlistId")).toString());
    keys.insert(QStringLiteral("starredOnly"), list.value(QStringLiteral("starredOnly")).toBool());
    const QVariant sort = list.value(QStringLiteral("sort"));
    if (sort.canConvert<SortSpec>()) {
        const SortSpec spec = sort.value<SortSpec>();
        keys.insert(QStringLiteral("sortField"), spec.field);
        keys.insert(QStringLiteral("sortDescending"), spec.descending);
        keys.insert(QStringLiteral("sortIsSpec"), true);
    } else {
        keys.insert(QStringLiteral("sortField"), sort.toString());
        keys.insert(QStringLiteral("sortDescending"), false);
        keys.insert(QStringLiteral("sortIsSpec"), false);
    }
}

QString cannotPlayText(const QString &detail)
{
    return i18nc("@info", "This song cannot be played: %1", detail);
}

QString offlineSkippedText(int count)
{
    return i18ncp("@info:status", "One song that is not available offline was skipped.", "%1 songs that are not available offline were skipped.", count);
}

QString noSongCanPlayText()
{
    return i18nc("@info:status", "None of the songs in the queue is available offline.");
}

QString noSimilarSongsText()
{
    return i18nc("@info:status", "No similar songs found.");
}

QString notAvailableOfflineText()
{
    return i18nc("@info:status", "Not available in offline mode");
}

QString similarSongsFailedText(const QString &detail)
{
    return i18nc("@info:status", "Similar songs could not be loaded: %1", detail);
}

void traceBarUpdated(const QVariant &bar)
{
    if (!StartTrace::enabled() || !StartTrace::step(StartTrace::Step::BarUpdated)) {
        return;
    }
    auto *item = qobject_cast<QQuickItem *>(bar.value<QObject *>());
    if (item && item->window()) {
        // The signal can come from the render thread. The context object makes the call run in this thread.
        QObject::connect(
            item->window(),
            &QQuickWindow::frameSwapped,
            QCoreApplication::instance(),
            []() {
                StartTrace::step(StartTrace::Step::FirstFrame);
            },
            Qt::SingleShotConnection);
    }
}

void traceCoverShown()
{
    StartTrace::step(StartTrace::Step::CoverShown);
}

void quitApplication()
{
    QCoreApplication::quit();
}
} // namespace Araeplay::Shim
