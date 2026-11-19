// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/api/records.h"

#include <QHash>
#include <QList>
#include <QString>

#include <optional>

namespace Araeplay
{
/// The lyrics of one song.
struct Lyrics {
    enum class Source {
        Server, ///< Navidrome (getLyricsBySongId or getLyrics).
        Lrclib, ///< The service lrclib.net.
    };

    /// True when each line has a start time. The lines are sorted by start. Unsynced lines all have the start 0.
    bool synced = false;
    QList<LyricLine> lines;
    Source source = Source::Server;

    /// True when the lyrics are synced and at least one line holds word cues.
    bool hasWordTiming() const;
};

/// The index of the line that is current at a position: the last line that starts at or before the position.
/// -1 when the position is before the first line, or when there are no lines. The lines must be sorted by start.
int currentLineIndex(const QList<LyricLine> &lines, qint64 positionMs);

/// A bounded cache of lyrics by song id, in memory. A song that has no lyrics is also an entry ("none"), so the
/// application does not ask again. The least recently used entry goes out first.
class LyricsCache
{
public:
    static constexpr int kDefaultCapacity = 50;

    explicit LyricsCache(int capacity = kDefaultCapacity);

    /// True when the cache has an entry for the song. The entry is then in "lyrics": empty for "none". The entry becomes the newest.
    bool lookup(const QString &songId, std::optional<Lyrics> *lyrics);
    /// Store the lyrics of a song, or "none" with an empty value.
    void insert(const QString &songId, std::optional<Lyrics> lyrics);
    void clear();
    int size() const
    {
        return static_cast<int>(m_entries.size());
    }
    int capacity() const
    {
        return m_capacity;
    }

private:
    void touch(const QString &songId);

    int m_capacity;
    QHash<QString, std::optional<Lyrics>> m_entries;
    QList<QString> m_order; ///< From the oldest to the newest.
};
} // namespace Araeplay
