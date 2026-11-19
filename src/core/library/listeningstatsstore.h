// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"
#include "core/library/librarystore.h"

#include <QList>
#include <QString>

namespace Araeplay
{
/// Summary values for a listening period.
struct ListeningSummary {
    Q_GADGET
    Q_PROPERTY(int totalPlays MEMBER totalPlays)
    Q_PROPERTY(qint64 totalDurationMs MEMBER totalDurationMs)
    Q_PROPERTY(int uniqueSongs MEMBER uniqueSongs)
    Q_PROPERTY(int uniqueAlbums MEMBER uniqueAlbums)
    Q_PROPERTY(int uniqueArtists MEMBER uniqueArtists)

public:
    int totalPlays = 0;
    qint64 totalDurationMs = 0;
    int uniqueSongs = 0;
    int uniqueAlbums = 0;
    int uniqueArtists = 0;
};

/// Play count and duration for one artist.
struct TopArtistStat {
    Q_GADGET
    Q_PROPERTY(QString artistId MEMBER artistId)
    Q_PROPERTY(QString artistName MEMBER artistName)
    Q_PROPERTY(int playCount MEMBER playCount)
    Q_PROPERTY(qint64 totalDurationMs MEMBER totalDurationMs)

public:
    QString artistId;
    QString artistName;
    int playCount = 0;
    qint64 totalDurationMs = 0;
};

/// Play count and duration for one album.
struct TopAlbumStat {
    Q_GADGET
    Q_PROPERTY(QString albumId MEMBER albumId)
    Q_PROPERTY(QString albumName MEMBER albumName)
    Q_PROPERTY(QString artistId MEMBER artistId)
    Q_PROPERTY(QString artistName MEMBER artistName)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(QString coverArtKey READ coverArtKey)
    Q_PROPERTY(int playCount MEMBER playCount)
    Q_PROPERTY(qint64 totalDurationMs MEMBER totalDurationMs)

public:
    QString albumId;
    QString albumName;
    QString artistId;
    QString artistName;
    QString coverArtId;
    int playCount = 0;
    qint64 totalDurationMs = 0;

    /// Return the cover art identifier, or the album identifier when the cover art identifier is empty.
    QString coverArtKey() const
    {
        return !coverArtId.isEmpty() ? coverArtId : albumId;
    }
};

/// Play count and song fields for one song.
struct TopSongStat {
    Q_GADGET
    Q_PROPERTY(QString songId MEMBER songId)
    Q_PROPERTY(QString title MEMBER title)
    Q_PROPERTY(QString albumId MEMBER albumId)
    Q_PROPERTY(QString albumName MEMBER albumName)
    Q_PROPERTY(QString artistId MEMBER artistId)
    Q_PROPERTY(QString artistName MEMBER artistName)
    Q_PROPERTY(QString coverArtId MEMBER coverArtId)
    Q_PROPERTY(QString coverArtKey READ coverArtKey)
    Q_PROPERTY(qint64 durationMs MEMBER durationMs)
    Q_PROPERTY(int playCount MEMBER playCount)
    Q_PROPERTY(Araeplay::Song song READ songValue CONSTANT)

public:
    QString songId;
    QString title;
    QString albumId;
    QString albumName;
    QString artistId;
    QString artistName;
    QString coverArtId;
    qint64 durationMs = 0;
    int playCount = 0;
    Song song;

    /// Return the song record for playback actions.
    Song songValue() const
    {
        return song;
    }

    /// Return the cover art key of the song.
    QString coverArtKey() const
    {
        return song.coverArtKey();
    }
};

/// Play count for one local calendar day.
struct DailyPlayCount {
    Q_GADGET
    Q_PROPERTY(QString date MEMBER date)
    Q_PROPERTY(int playCount MEMBER playCount)

public:
    QString date;
    int playCount = 0;
};

/// Complete listening statistics for a period.
struct ListeningStatsReport {
    ListeningSummary summary;
    QList<TopArtistStat> topArtists;
    QList<TopAlbumStat> topAlbums;
    QList<TopSongStat> topSongs;
    QList<DailyPlayCount> dailyPlays;
};

/// Reads listening statistics from the "play_history" table on LibraryStore.
/// Call methods on the LibraryService worker thread.
class ListeningStatsStore
{
public:
    explicit ListeningStatsStore(LibraryStore &library)
        : m_library(library)
    {
    }

    /// Return summary counts for plays with played_at >= sinceMs.
    /// A sinceMs value of 0 or less means all time.
    /// A untilMs value above 0 limits plays to played_at <= untilMs.
    ListeningSummary summary(qint64 sinceMs = 0, qint64 untilMs = 0) const;

    /// Return top artists ordered by playCount descending.
    QList<TopArtistStat> topArtists(qint64 sinceMs = 0, int limit = 10, qint64 untilMs = 0) const;

    /// Return top albums ordered by playCount descending.
    QList<TopAlbumStat> topAlbums(qint64 sinceMs = 0, int limit = 10, qint64 untilMs = 0) const;

    /// Return top songs ordered by playCount descending.
    QList<TopSongStat> topSongs(qint64 sinceMs = 0, int limit = 10, qint64 untilMs = 0) const;

    /// Return play counts grouped by local calendar day (YYYY-MM-DD) in ascending date order.
    /// When sinceMs > 0 and nowMs >= sinceMs and the span is at most 400 days, fill days with 0 plays.
    QList<DailyPlayCount> dailyPlays(qint64 sinceMs = 0, qint64 nowMs = 0) const;

    /// Return the full statistics report for the active window.
    ListeningStatsReport report(qint64 sinceMs = 0, qint64 nowMs = 0, int limit = 10) const;

private:
    LibraryStore &m_library;
};
} // namespace Araeplay

Q_DECLARE_METATYPE(Araeplay::ListeningSummary)
Q_DECLARE_METATYPE(Araeplay::TopArtistStat)
Q_DECLARE_METATYPE(Araeplay::TopAlbumStat)
Q_DECLARE_METATYPE(Araeplay::TopSongStat)
Q_DECLARE_METATYPE(Araeplay::DailyPlayCount)
Q_DECLARE_METATYPE(Araeplay::ListeningStatsReport)
