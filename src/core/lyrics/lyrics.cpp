// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lyrics.h"

#include <algorithm>

namespace Araeplay
{
bool Lyrics::hasWordTiming() const
{
    return synced && std::any_of(lines.cbegin(), lines.cend(), [](const LyricLine &line) {
        return !line.cues.isEmpty();
    });
}

int currentLineIndex(const QList<LyricLine> &lines, qint64 positionMs)
{
    const auto after = std::upper_bound(lines.cbegin(), lines.cend(), positionMs, [](qint64 position, const LyricLine &line) {
        return position < line.startMs;
    });
    return static_cast<int>(after - lines.cbegin()) - 1;
}

LyricsCache::LyricsCache(int capacity)
    : m_capacity(std::max(1, capacity))
{
}

bool LyricsCache::lookup(const QString &songId, std::optional<Lyrics> *lyrics)
{
    const auto found = m_entries.constFind(songId);
    if (found == m_entries.cend()) {
        return false;
    }
    *lyrics = found.value();
    touch(songId);
    return true;
}

void LyricsCache::insert(const QString &songId, std::optional<Lyrics> lyrics)
{
    m_entries.insert(songId, std::move(lyrics));
    touch(songId);
    while (m_entries.size() > m_capacity) {
        m_entries.remove(m_order.takeFirst());
    }
}

void LyricsCache::clear()
{
    m_entries.clear();
    m_order.clear();
}

void LyricsCache::touch(const QString &songId)
{
    m_order.removeOne(songId);
    m_order.append(songId);
}
} // namespace Araeplay
