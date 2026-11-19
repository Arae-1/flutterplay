// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/lyrics/lrclibclient.h"
#include "core/lyrics/lyrics.h"
#include "core/lyrics/lyricsservice.h"

#include <QAbstractListModel>
#include <QColor>
#include <QObject>

#include <memory>

namespace Araeplay
{
class Playback;
class Session;

/// The lines of the lyrics for a list view. The roles are "text", "startMs", "cues", and "hasCues".
class LyricsModel : public QAbstractListModel
{
    Q_OBJECT

public:
    enum Role {
        TextRole = Qt::UserRole + 1,
        StartMsRole,
        CuesRole,
        HasCuesRole,
    };

    using QAbstractListModel::QAbstractListModel;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    void setLines(const QList<LyricLine> &lines);
    const QList<LyricLine> &lines() const
    {
        return m_lines;
    }

private:
    QList<LyricLine> m_lines;
};

/// The lyrics of the song that plays, for the module "Lyrics" of the side panel.
///
/// The object looks up the lyrics only while "active" is true (the module is on the screen). It looks them up when the module
/// shows and when the song changes. In a group the song is the song of the group queue (the current song of the playback controller).
/// A seek goes through the playback controller, so a group command is used in a group. It is allowed when the group lets this device
/// control the playback.
class LyricsController : public QObject
{
    Q_OBJECT
    /// The module is on the screen. Set it from the module.
    Q_PROPERTY(bool active READ isActive WRITE setActive NOTIFY activeChanged)
    /// A lookup runs.
    Q_PROPERTY(bool loading READ isLoading NOTIFY loadingChanged)
    /// The song has lyrics. They are in "lines".
    Q_PROPERTY(bool hasLyrics READ hasLyrics NOTIFY linesChanged)
    /// The lines have start times. Unsynced lines are plain text.
    Q_PROPERTY(bool synced READ isSynced NOTIFY linesChanged)
    /// True when the synced lyrics hold word cues.
    Q_PROPERTY(bool hasWordTiming READ hasWordTiming NOTIFY linesChanged)
    Q_PROPERTY(QAbstractItemModel *lines READ lines CONSTANT)
    /// The row of the line that the position of the player is in. -1 before the first line, and for unsynced lyrics.
    Q_PROPERTY(int currentIndex READ currentIndex NOTIFY currentIndexChanged)
    /// Playback position in milliseconds while the module is active and the lyrics are synced.
    Q_PROPERTY(qint64 positionMs READ positionMs NOTIFY positionMsChanged)
    /// A click on a line can seek.
    Q_PROPERTY(bool canSeek READ canSeek NOTIFY canSeekChanged)
    /// Look up lyrics on lrclib.net when the server has none. Off by default.
    Q_PROPERTY(bool lookupOnLrclib READ lookupOnLrclib WRITE setLookupOnLrclib NOTIFY lookupOnLrclibChanged)

public:
    /// The session and the playback object must outlive this object.
    LyricsController(Session *session, Playback *playback, QObject *parent = nullptr);
    /// With options for the lrclib client. This is for tests.
    LyricsController(Session *session, Playback *playback, const LrclibClient::Options &lrclibOptions, QObject *parent = nullptr);
    ~LyricsController() override;

    bool isActive() const
    {
        return m_active;
    }
    void setActive(bool active);
    bool isLoading() const
    {
        return m_loading;
    }
    bool hasLyrics() const
    {
        return !m_model.lines().isEmpty();
    }
    bool isSynced() const
    {
        return m_synced;
    }
    bool hasWordTiming() const
    {
        return m_hasWordTiming;
    }
    QAbstractItemModel *lines()
    {
        return &m_model;
    }
    int currentIndex() const
    {
        return m_currentIndex;
    }
    qint64 positionMs() const
    {
        return m_positionMs;
    }
    bool canSeek() const;
    bool lookupOnLrclib() const
    {
        return m_service.lookupOnLrclib();
    }
    void setLookupOnLrclib(bool enabled);

    /// Seek to the start of a line of synced lyrics. Nothing happens for unsynced lyrics or when the seek is not allowed.
    Q_INVOKABLE void seekToLine(int row);
    /// Return rich text HTML for one line, colouring spoken cues with activeColor and unspoken cues with inactiveColor.
    Q_INVOKABLE QString richTextForLine(int row, qint64 positionMs, const QColor &activeColor, const QColor &inactiveColor) const;

    LyricsService *service()
    {
        return &m_service;
    }

    /// The options of the lrclib client of the application: the standard address and the User-Agent "araeplay/<version>".
    static LrclibClient::Options defaultLrclibOptions();

Q_SIGNALS:
    void activeChanged();
    void loadingChanged();
    void linesChanged();
    void currentIndexChanged();
    void positionMsChanged();
    void canSeekChanged();
    void lookupOnLrclibChanged();

private:
    void refresh();
    void setLoading(bool loading);
    void applyLyrics(const std::optional<Lyrics> &lyrics);
    void updatePosition();
    void updateCurrentIndex();
    void setPositionMs(qint64 positionMs);
    void bindServer();

    Session *m_session;
    Playback *m_playback;
    std::unique_ptr<LrclibClient> m_lrclib;
    LyricsService m_service;
    LyricsModel m_model;
    bool m_active = false;
    bool m_loading = false;
    bool m_synced = false;
    bool m_hasWordTiming = false;
    int m_currentIndex = -1;
    qint64 m_positionMs = 0;
    QString m_songId; ///< The song of the lines, or of the lookup that runs. Empty when there is none.
    quint64 m_token = 0; ///< Counts the lookups. An answer of an old lookup is ignored.
};
} // namespace Araeplay
