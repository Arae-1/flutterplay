// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/playhistorylink.h"

#include "core/library/libraryservice.h"
#include "core/library/playhistorystore.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QLocale>
#include <QPointer>

namespace Araeplay::PlayHistoryLink
{
namespace
{
/// The link of one model to its session. It is a child of the model.
class Watcher : public QObject
{
    Q_OBJECT

public:
    explicit Watcher(QObject *model)
        : QObject(model)
    {
        setObjectName(QStringLiteral("playHistoryWatcher"));
    }

    void setSession(Session *session)
    {
        if (m_session) {
            disconnect(m_session, nullptr, this, nullptr);
        }
        disconnectLibrary();
        m_session = session;
        if (m_session) {
            // The history belongs to one server. A new server (a new library cache) has its own history.
            connect(m_session, &Session::libraryChanged, this, &Watcher::onSessionChanged);
            connect(m_session, &QObject::destroyed, this, &Watcher::onSessionChanged);
            connectLibrary();
        }
    }

    Session *session() const
    {
        return m_session;
    }

private Q_SLOTS:
    void onSessionChanged()
    {
        // The library service of the new server tells about its changes.
        disconnectLibrary();
        connectLibrary();
        reloadModel();
    }

    void reloadModel()
    {
        QMetaObject::invokeMethod(parent(), "reload");
    }

private:
    void connectLibrary()
    {
        if (m_session) {
            if (LibraryService *library = m_session->library()) {
                m_library = library;
                connect(library, &LibraryService::libraryChanged, this, &Watcher::reloadModel);
            }
        }
    }

    void disconnectLibrary()
    {
        if (m_library) {
            disconnect(m_library, nullptr, this, nullptr);
        }
        m_library.clear();
    }

    QPointer<Session> m_session;
    QPointer<LibraryService> m_library;
};

Watcher *watcherOf(const QAbstractListModel &model)
{
    return model.findChild<Watcher *>(QStringLiteral("playHistoryWatcher"), Qt::FindDirectChildrenOnly);
}
} // namespace

void setSession(QAbstractListModel &model, Session *session)
{
    Watcher *watcher = watcherOf(model);
    if (!watcher && session) {
        watcher = new Watcher(&model);
    }
    if (watcher) {
        watcher->setSession(session);
    }
}

Session *session(const QAbstractListModel &model)
{
    const Watcher *watcher = watcherOf(model);
    return watcher ? watcher->session() : nullptr;
}

QString databasePath(const QAbstractListModel &model)
{
    Session *current = session(model);
    LibraryService *library = current ? current->library() : nullptr;
    return library ? library->databasePath() : QString();
}

void clearPlays(QAbstractListModel &model)
{
    Session *current = session(model);
    LibraryService *library = current ? current->library() : nullptr;
    if (!library) {
        return;
    }
    library->run<bool>(
        [](LibraryStore &store) {
            return PlayHistoryStore(store).clear();
        },
        &model,
        [library](bool) {
            library->notifyChanged();
        });
}

QString dayKey(int64_t playedAtMs)
{
    return QDateTime::fromMSecsSinceEpoch(playedAtMs).date().toString(Qt::ISODate);
}

QString dayLabel(const QString &dayKey)
{
    const QDate date = QDate::fromString(dayKey, Qt::ISODate);
    const QDate today = QDate::currentDate();
    if (!date.isValid()) {
        return dayKey;
    }
    if (date == today) {
        return i18nc("@title:group day of the history", "Today");
    }
    if (date == today.addDays(-1)) {
        return i18nc("@title:group day of the history", "Yesterday");
    }
    return QLocale().toString(date, QLocale::LongFormat);
}

QVariant songVariant(const QVariantMap &fields)
{
    const auto text = [&fields](const char *name) {
        return fields.value(QLatin1String(name)).toString();
    };
    const auto number = [&fields](const char *name) {
        return fields.value(QLatin1String(name)).toLongLong();
    };
    const auto real = [&fields](const char *name) {
        return fields.value(QLatin1String(name)).toDouble();
    };
    Song song;
    song.id = text("id");
    song.title = text("title");
    song.albumId = text("albumId");
    song.albumName = text("albumName");
    song.artistId = text("artistId");
    song.artistName = text("artistName");
    song.trackNumber = int(number("trackNumber"));
    song.discNumber = int(number("discNumber"));
    song.durationMs = number("durationMs");
    song.year = int(number("year"));
    song.genre = text("genre");
    song.suffix = text("suffix");
    song.bitRate = int(number("bitRate"));
    song.size = number("size");
    song.path = text("path");
    song.coverArtId = text("coverArtId");
    song.starredAt = text("starredAt");
    song.rating = int(number("rating"));
    song.playCount = number("playCount");
    song.updatedAt = text("updatedAt");
    song.replayGainTrackGain = real("replayGainTrackGain");
    song.replayGainAlbumGain = real("replayGainAlbumGain");
    song.replayGainTrackPeak = real("replayGainTrackPeak");
    song.replayGainAlbumPeak = real("replayGainAlbumPeak");
    song.replayGainBaseGain = real("replayGainBaseGain");
    song.replayGainFallbackGain = real("replayGainFallbackGain");
    song.streamUrl = text("streamUrl");
    return QVariant::fromValue(song);
}
} // namespace Araeplay::PlayHistoryLink

#include "playhistorylink.moc"
