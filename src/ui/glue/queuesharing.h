// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/queue/queuecode.h"

#include <QHash>
#include <QList>
#include <QObject>
#include <QString>
#include <QUrl>

namespace Araeplay
{
class Playback;
class Session;

/// Sharing of the play queue as a text code (see QueueCode): the export of the queue, and the import of a code or a file.
///
/// Import: load() or loadFile() reads the code. The state is then Resolving while the object looks up the song ids on the server of
/// the session. It reads the library cache first. It asks the server (getSong) for each id that the cache does not hold, with at most
/// kMaxParallelRequests requests at the same time, and for at most kMaxLookups ids. The lookup stops after kMaxFailuresInRow answers in
/// a row that say "not found", and when the application is in offline mode. The ids that the server does not know, and the ids that
/// got no request, are counted as not available.
/// When all ids are done, the state is Ready, and apply() puts the songs in the queue. A new load(), cancel(), or reset() ends a running
/// lookup. The ids of a code are checked by QueueCode before any request, and the requests go through the API client.
///
/// In a group, apply() uses the group commands, as the other actions that change the queue do: a member in mode 2 suggests the songs, and
/// cannot replace the queue (canReplace is false).
class QueueSharing : public QObject
{
    Q_OBJECT
    Q_PROPERTY(State state READ state NOTIFY changed)
    /// The translated reason when the state is Failed.
    Q_PROPERTY(QString errorText READ errorText NOTIFY changed)
    /// The number of different ids in the code, and the number that are done.
    Q_PROPERTY(int total READ total NOTIFY changed)
    Q_PROPERTY(int resolved READ resolved NOTIFY changed)
    /// The numbers of songs (not ids) that the server has, and that it does not have.
    Q_PROPERTY(int found READ found NOTIFY changed)
    Q_PROPERTY(int missing READ missing NOTIFY changed)
    /// For example "12 songs · 0:45:10".
    Q_PROPERTY(QString summaryText READ summaryText NOTIFY changed)
    /// For example "3 songs are not available on this server." Empty when all songs are available.
    Q_PROPERTY(QString missingText READ missingText NOTIFY changed)
    /// True when the queue can be replaced: outside of a group, or when the user can control the group.
    Q_PROPERTY(bool canReplace READ canReplace NOTIFY changed)
    /// The playlist name when the loaded code is a playlist code. Empty for a queue code.
    Q_PROPERTY(QString importedName READ importedName NOTIFY changed)

public:
    enum class State {
        Idle,
        Resolving,
        Ready,
        Failed,
    };
    Q_ENUM(State)

    enum class Mode {
        Replace,
        AddNext,
        AddToEnd,
    };
    Q_ENUM(Mode)

    static constexpr int kMaxParallelRequests = 6;
    /// The most getSong requests of one import. The ids beyond this number count as not available.
    static constexpr int kMaxLookups = 500;
    /// The number of answers in a row with a server error (song not found) after which the lookup stops. The ids that are not done count as not available.
    static constexpr int kMaxFailuresInRow = 20;

    QueueSharing(Session *session, Playback *playback, QObject *parent = nullptr);
    ~QueueSharing() override;

    State state() const
    {
        return m_state;
    }
    QString errorText() const
    {
        return m_errorText;
    }
    int total() const
    {
        return int(m_ids.size());
    }
    int resolved() const
    {
        return m_resolved;
    }
    int found() const
    {
        return int(m_songs.size());
    }
    int missing() const
    {
        return int(m_entries.size()) - int(m_songs.size());
    }
    QString summaryText() const;
    QString missingText() const;
    bool canReplace() const;
    QString importedName() const
    {
        return m_importedName;
    }

    /// The song ids in order when the state is Ready. Empty otherwise.
    Q_INVOKABLE QStringList resolvedSongIds() const;

    /// The code of the queue. Return an empty text and emit failed() when the queue is empty or cannot be coded.
    Q_INVOKABLE QString queueCode();
    /// Write the code of the queue to a local file. Return false and emit failed() on failure.
    Q_INVOKABLE bool saveToFile(const QUrl &file);

    /// Read a code, and look up the songs. Return false when the code is not valid. The state is then Failed.
    Q_INVOKABLE bool load(const QString &text);
    Q_INVOKABLE bool loadFile(const QUrl &file);
    /// End a running lookup, and forget the code.
    Q_INVOKABLE void reset();

    /// Put the songs in the queue. Return the message for the user, or an empty text when another message comes (the suggestion of a
    /// member in mode 2), or when nothing was done. The state is Idle after the call.
    Q_INVOKABLE QString apply(Araeplay::QueueSharing::Mode mode);

    /// The translated text of an error of the code.
    static QString errorText(QueueCode::Error error);

Q_SIGNALS:
    void changed();
    /// An export did not work. The text is translated.
    void failed(const QString &text);

private:
    void start(const QueueCode::Decoded &decoded);
    void fail(const QString &text);
    void askServer();
    void requestNext();
    void finish();

    Session *m_session;
    Playback *m_playback;
    State m_state = State::Idle;
    QString m_errorText;
    QString m_importedName;
    /// The ids of the code in order, and the different ids in order of first use.
    QStringList m_entries;
    QStringList m_ids;
    QHash<QString, Song> m_known;
    QStringList m_pending;
    qsizetype m_nextPending = 0;
    /// The number of ids in m_pending that get a request. A stop of the lookup lowers it to m_nextPending.
    qsizetype m_lookupLimit = 0;
    int m_failuresInRow = 0;
    int m_running = 0;
    int m_resolved = 0;
    QList<Song> m_songs;
    qint64 m_durationMs = 0;
    /// A new value for each lookup. The answers of an old lookup are dropped.
    quint64 m_serial = 0;
};
} // namespace Araeplay
