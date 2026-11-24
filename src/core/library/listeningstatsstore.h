// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/library/librarystore.h"
#include "ui/shim/liststatsdata.h"

#include <QList>
#include <QString>

namespace Araeplay
{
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

Q_DECLARE_METATYPE(Araeplay::ListeningStatsReport)
