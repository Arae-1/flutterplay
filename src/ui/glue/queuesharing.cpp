// SPDX-License-Identifier: GPL-3.0-or-later
#include "ui/glue/queuesharing.h"

#include "core/api/subsonicclient.h"
#include "core/library/libraryservice.h"
#include "core/library/librarystore.h"
#include "ui/glue/playback.h"
#include "ui/glue/queueschedule.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QSet>

namespace Araeplay
{
QueueSharing::QueueSharing(Session *session, Playback *playback, QObject *parent)
    : QObject(parent)
    , m_session(session)
    , m_playback(playback)
{
    // The song ids belong to one server. A lookup for the old server must end.
    connect(session, &Session::libraryChanged, this, &QueueSharing::reset);
    connect(playback->group(), &GroupPlayback::canControlChanged, this, &QueueSharing::changed);
    connect(playback->group(), &GroupPlayback::inGroupChanged, this, &QueueSharing::changed);
}

QueueSharing::~QueueSharing() = default;

QString QueueSharing::errorText(QueueCode::Error error)
{
    switch (error) {
    case QueueCode::Error::None:
        return QString();
    case QueueCode::Error::NotACode:
        return i18nc("@info", "This is not an Araeplay queue code.");
    case QueueCode::Error::NewerVersion:
        return i18nc("@info", "This queue code is from a newer version of the application. Update the application to read it.");
    case QueueCode::Error::Damaged:
        return i18nc("@info", "This queue code is damaged. Copy it again from its source.");
    case QueueCode::Error::TooLarge:
        return i18nc("@info", "This queue code is too large.");
    case QueueCode::Error::NoSongs:
        return i18nc("@info", "This queue code contains no songs.");
    case QueueCode::Error::InvalidId:
        return i18nc("@info", "This queue code contains a song that is not valid.");
    case QueueCode::Error::Unreadable:
        return i18nc("@info", "The file cannot be read.");
    }
    return QString();
}

QString QueueSharing::summaryText() const
{
    return i18nc("@info number of songs and their total length", "%1 · %2", i18np("%1 song", "%1 songs", found()), QueueSchedule::formatLong(m_durationMs));
}

QString QueueSharing::missingText() const
{
    const int count = missing();
    return count > 0 ? i18np("%1 song is not available on this server.", "%1 songs are not available on this server.", count) : QString();
}

bool QueueSharing::canReplace() const
{
    return !m_playback->group()->inGroup() || m_playback->group()->canControl();
}

QStringList QueueSharing::resolvedSongIds() const
{
    QStringList ids;
    if (m_state != State::Ready) {
        return ids;
    }
    ids.reserve(m_songs.size());
    for (const Song &song : m_songs) {
        ids.append(song.id);
    }
    return ids;
}

QString QueueSharing::queueCode()
{
    QStringList ids;
    const QList<Song> songs = m_playback->queue()->songs();
    ids.reserve(songs.size());
    for (const Song &song : songs) {
        ids.append(song.id);
    }
    QueueCode::Error error = QueueCode::Error::None;
    const QString code = QueueCode::encode(ids, &error);
    if (code.isEmpty()) {
        Q_EMIT failed(error == QueueCode::Error::TooLarge ? i18nc("@info", "The queue has too many songs to share.") : i18nc("@info", "The queue cannot be shared."));
    }
    return code;
}

bool QueueSharing::saveToFile(const QUrl &file)
{
    const QString code = queueCode();
    if (code.isEmpty()) {
        return false;
    }
    if (!file.isLocalFile() || !QueueCode::writeFile(file.toLocalFile(), code)) {
        Q_EMIT failed(i18nc("@info", "The file cannot be written."));
        return false;
    }
    return true;
}

bool QueueSharing::load(const QString &text)
{
    const QueueCode::Decoded decoded = QueueCode::decode(text);
    if (!decoded.ok()) {
        reset();
        fail(errorText(decoded.error));
        return false;
    }
    start(decoded);
    return true;
}

bool QueueSharing::loadFile(const QUrl &file)
{
    if (!file.isLocalFile()) {
        reset();
        fail(errorText(QueueCode::Error::Unreadable));
        return false;
    }
    const QueueCode::Decoded decoded = QueueCode::decodeFile(file.toLocalFile());
    if (!decoded.ok()) {
        reset();
        fail(errorText(decoded.error));
        return false;
    }
    start(decoded);
    return true;
}

void QueueSharing::fail(const QString &text)
{
    m_state = State::Failed;
    m_errorText = text;
    Q_EMIT changed();
}

void QueueSharing::reset()
{
    ++m_serial;
    m_state = State::Idle;
    m_errorText.clear();
    m_importedName.clear();
    m_entries.clear();
    m_ids.clear();
    m_known.clear();
    m_pending.clear();
    m_nextPending = 0;
    m_lookupLimit = 0;
    m_failuresInRow = 0;
    m_running = 0;
    m_resolved = 0;
    m_songs.clear();
    m_durationMs = 0;
    Q_EMIT changed();
}

void QueueSharing::start(const QueueCode::Decoded &decoded)
{
    reset();
    m_importedName = decoded.name;
    m_entries = decoded.ids;
    QSet<QString> seen;
    for (const QString &id : m_entries) {
        if (!seen.contains(id)) {
            seen.insert(id);
            m_ids.append(id);
        }
    }
    m_state = State::Resolving;
    Q_EMIT changed();

    LibraryService *library = m_session->library();
    if (!library) {
        askServer();
        return;
    }
    const quint64 serial = m_serial;
    const QStringList ids = m_ids;
    library->run<QList<Song>>(
        [ids](LibraryStore &store) {
            return store.songsByIds(ids);
        },
        this,
        [this, serial](QList<Song> songs) {
            if (serial != m_serial) {
                return;
            }
            for (const Song &song : songs) {
                m_known.insert(song.id, song);
            }
            m_resolved = int(m_known.size());
            askServer();
        });
}

void QueueSharing::askServer()
{
    for (const QString &id : m_ids) {
        if (!m_known.contains(id)) {
            m_pending.append(id);
        }
    }
    Q_EMIT changed();
    if (m_pending.isEmpty()) {
        finish();
        return;
    }
    if (!m_session->subsonic()) {
        fail(i18nc("@info", "The songs cannot be looked up. Sign in to a server first."));
        return;
    }
    // The ids beyond the limit get no request. They count as not available, like the ids that the server does not know.
    m_lookupLimit = qMin(m_pending.size(), qsizetype(kMaxLookups));
    for (int i = 0; i < kMaxParallelRequests && m_nextPending < m_lookupLimit; ++i) {
        requestNext();
    }
}

void QueueSharing::requestNext()
{
    SubsonicClient *client = m_session->subsonic();
    if (!client || m_nextPending >= m_lookupLimit) {
        return;
    }
    const QString id = m_pending.at(m_nextPending++);
    const quint64 serial = m_serial;
    ++m_running;
    client->getSong(id, this, [this, serial, id](ApiResult<Song> result) {
        if (serial != m_serial) {
            return;
        }
        --m_running;
        if (result.ok()) {
            m_known.insert(id, result.value());
            m_failuresInRow = 0;
        } else if (result.error().kind == ApiError::Kind::Offline) {
            // The offline mode cannot answer. The ids that are not done yet count as not available.
            m_lookupLimit = m_nextPending;
        } else if (result.error().kind != ApiError::Kind::Server) {
            // The server did not answer. This says nothing about the song, so the whole lookup stops.
            ++m_serial;
            fail(i18nc("@info", "The server did not answer. Try again later."));
            return;
        }
        if (result.error().kind == ApiError::Kind::Server && ++m_failuresInRow >= kMaxFailuresInRow) {
            // The server knows none of the last ids. The rest of the code probably comes from another server.
            m_lookupLimit = m_nextPending;
        }
        ++m_resolved;
        Q_EMIT changed();
        if (m_nextPending < m_lookupLimit) {
            requestNext();
        } else if (m_running == 0) {
            finish();
        }
    });
}

void QueueSharing::finish()
{
    m_songs.clear();
    m_durationMs = 0;
    for (const QString &id : m_entries) {
        const auto it = m_known.constFind(id);
        if (it != m_known.cend()) {
            m_songs.append(it.value());
            m_durationMs += it.value().durationMs;
        }
    }
    m_state = State::Ready;
    Q_EMIT changed();
}

QString QueueSharing::apply(Mode mode)
{
    if (m_state != State::Ready || m_songs.isEmpty() || (mode == Mode::Replace && !canReplace())) {
        return QString();
    }
    const QList<Song> songs = m_songs;
    const int added = int(songs.size());
    const int notAvailable = missing();
    GroupPlayback *group = m_playback->group();
    // A member in mode 2 suggests the songs. The group then shows its own message.
    const bool suggests = group->inGroup() && group->role() == GroupPlayback::Role::Member && group->mode() != GroupMode::Equal;
    switch (mode) {
    case Mode::Replace:
        m_playback->controller()->playSongs(songs, 0);
        break;
    case Mode::AddNext:
        m_playback->enqueue(songs, true);
        break;
    case Mode::AddToEnd:
        m_playback->enqueue(songs, false);
        break;
    }
    reset();
    if (suggests) {
        return QString();
    }
    QString message = i18np("Added %1 song.", "Added %1 songs.", added);
    if (notAvailable > 0) {
        message += QLatin1Char(' ') + i18np("%1 was not available on this server.", "%1 were not available on this server.", notAvailable);
    }
    return message;
}
} // namespace Araeplay
