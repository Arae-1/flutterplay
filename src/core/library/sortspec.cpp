// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/sortspec.h"

#include <QByteArray>

#include <algorithm>

namespace Araeplay
{
QString sortText(const QString &text)
{
    // Split each letter with an accent into the letter and the accent, drop the accents, then fold the case.
    const QString decomposed = text.normalized(QString::NormalizationForm_D);
    QString plain;
    plain.reserve(decomposed.size());
    for (const QChar ch : decomposed) {
        if (ch.category() != QChar::Mark_NonSpacing) {
            plain.append(ch);
        }
    }
    return plain.toCaseFolded();
}

namespace
{
struct ContextInfo {
    SortContext context;
    const char *name;
    SortList list;
};

const ContextInfo kContexts[] = {
    {SortContext::Albums, "albums", SortList::Albums},
    {SortContext::ArtistAlbums, "artistAlbums", SortList::Albums},
    {SortContext::Artists, "artists", SortList::Artists},
    {SortContext::Songs, "songs", SortList::Songs},
    {SortContext::AlbumSongs, "albumSongs", SortList::Songs},
    {SortContext::PlaylistSongs, "playlistSongs", SortList::Songs},
    {SortContext::SearchSongs, "searchSongs", SortList::Songs},
    {SortContext::Playlists, "playlists", SortList::Playlists},
    {SortContext::History, "history", SortList::History},
};

const ContextInfo &infoOf(SortContext context)
{
    for (const ContextInfo &info : kContexts) {
        if (info.context == context) {
            return info;
        }
    }
    return kContexts[0];
}

struct ListInfo {
    SortList list;
    const char *name;
};

const ListInfo kLists[] = {
    {SortList::Albums, "albums"},
    {SortList::Artists, "artists"},
    {SortList::Songs, "songs"},
    {SortList::Playlists, "playlists"},
    {SortList::History, "history"},
};

/// The result of a comparison with the sign of the order: -1, 0, or 1.
template<typename T>
int compare(const T &a, const T &b)
{
    return a < b ? -1 : (b < a ? 1 : 0);
}

/// SQLite compares text with memcmp on the UTF-8 bytes. The same rule keeps the two orders equal.
int compareText(const QString &a, const QString &b)
{
    const int result = a.toUtf8().compare(b.toUtf8());
    return result < 0 ? -1 : (result > 0 ? 1 : 0);
}

/// A song with the keys of its text, made once for each song.
struct SongEntry {
    const Song *song;
    QString title;
    QString artist;
    QString album;
};

int compareAlbumPosition(const Song &a, const Song &b)
{
    if (int c = compareText(a.albumId, b.albumId)) {
        return c;
    }
    if (int c = compare(a.discNumber, b.discNumber)) {
        return c;
    }
    return compare(a.trackNumber, b.trackNumber);
}

/// The comparison of two songs for a field. The direction applies to the first key only. The rest is the fixed tie order.
int compareSongs(const SongEntry &a, const SongEntry &b, const SortSpec &spec)
{
    const int sign = spec.descending ? -1 : 1;
    const auto byTitleThenId = [&]() {
        if (int c = compareText(a.title, b.title)) {
            return c;
        }
        return compareText(a.song->id, b.song->id);
    };
    const QString &field = spec.field;
    if (field == SortField::Title) {
        if (int c = compareText(a.title, b.title)) {
            return sign * c;
        }
        return compareText(a.song->id, b.song->id);
    }
    if (field == SortField::Artist) {
        if (int c = compareText(a.artist, b.artist)) {
            return sign * c;
        }
        if (int c = compareText(a.album, b.album)) {
            return c;
        }
        if (int c = compareAlbumPosition(*a.song, *b.song)) {
            return c;
        }
        return byTitleThenId();
    }
    if (field == SortField::Album) {
        if (int c = compareText(a.album, b.album)) {
            return sign * c;
        }
        if (int c = compareAlbumPosition(*a.song, *b.song)) {
            return c;
        }
        return compareText(a.song->id, b.song->id);
    }
    if (field == SortField::Year) {
        // A song without a year comes last in both directions.
        if (int c = compare(a.song->year == 0, b.song->year == 0)) {
            return c;
        }
        if (int c = compare(a.song->year, b.song->year)) {
            return sign * c;
        }
        return byTitleThenId();
    }
    if (field == SortField::Duration) {
        if (int c = compare(a.song->durationMs, b.song->durationMs)) {
            return sign * c;
        }
        return byTitleThenId();
    }
    if (field == SortField::Plays) {
        if (int c = compare(a.song->playCount, b.song->playCount)) {
            return sign * c;
        }
        return byTitleThenId();
    }
    if (field == SortField::Rating) {
        if (int c = compare(a.song->rating, b.song->rating)) {
            return sign * c;
        }
        return byTitleThenId();
    }
    return 0;
}

bool isSongField(const QString &field)
{
    return field == SortField::Title || field == SortField::Artist || field == SortField::Album || field == SortField::Year || field == SortField::Duration
        || field == SortField::Plays || field == SortField::Rating;
}
} // namespace

SortList sortListOf(SortContext context)
{
    return infoOf(context).list;
}

QString sortListName(SortList list)
{
    for (const ListInfo &info : kLists) {
        if (info.list == list) {
            return QLatin1String(info.name);
        }
    }
    return {};
}

std::optional<SortList> sortListFromName(const QString &name)
{
    for (const ListInfo &info : kLists) {
        if (name == QLatin1String(info.name)) {
            return info.list;
        }
    }
    return std::nullopt;
}

QString sortContextName(SortContext context)
{
    return QLatin1String(infoOf(context).name);
}

std::optional<SortContext> sortContextFromName(const QString &name)
{
    for (const ContextInfo &info : kContexts) {
        if (name == QLatin1String(info.name)) {
            return info.context;
        }
    }
    return std::nullopt;
}

QStringList sortFields(SortContext context)
{
    namespace F = SortField;
    switch (context) {
    case SortContext::Albums:
        return {F::Name, F::Artist, F::Year, F::Added, F::Plays, F::Rating};
    case SortContext::ArtistAlbums:
        return {F::Name, F::Year, F::Added, F::Plays, F::Rating};
    case SortContext::Artists:
        return {F::Name, F::Albums, F::Plays, F::Rating};
    case SortContext::Songs:
        return {F::Title, F::Artist, F::Album, F::Year, F::Duration, F::Added, F::Plays, F::Rating};
    case SortContext::AlbumSongs:
        return {F::Order, F::Title, F::Artist, F::Duration, F::Plays, F::Rating};
    case SortContext::PlaylistSongs:
        return {F::Order, F::Title, F::Artist, F::Album, F::Year, F::Duration, F::Added, F::Plays, F::Rating};
    case SortContext::SearchSongs:
        return {F::Relevance, F::Title, F::Artist, F::Album, F::Year, F::Duration, F::Plays, F::Rating};
    case SortContext::Playlists:
        return {F::Name, F::Songs, F::Duration, F::Changed};
    case SortContext::History:
        return {F::Time, F::Title, F::Artist, F::Album, F::Year, F::Duration};
    }
    return {};
}

SortSpec defaultSort(SortContext context)
{
    namespace F = SortField;
    switch (context) {
    case SortContext::Albums:
        return {F::Name, false};
    case SortContext::ArtistAlbums:
        return {F::Year, true};
    case SortContext::Artists:
        return {F::Name, false};
    case SortContext::Songs:
        return {F::Title, false};
    case SortContext::AlbumSongs:
    case SortContext::PlaylistSongs:
        return {F::Order, false};
    case SortContext::SearchSongs:
        return {F::Relevance, false};
    case SortContext::Playlists:
        return {F::Name, false};
    case SortContext::History:
        return {F::Time, true};
    }
    return {};
}

SortSpec effectiveSort(SortContext context, const SortSpec &saved)
{
    return sortFields(context).contains(saved.field) ? saved : defaultSort(context);
}

void sortSongs(QList<Song> &songs, const SortSpec &spec)
{
    if (spec.field == SortField::Relevance) {
        if (spec.descending) {
            std::reverse(songs.begin(), songs.end());
        }
        return;
    }
    if (!isSongField(spec.field)) {
        return;
    }
    QList<SongEntry> entries;
    entries.reserve(songs.size());
    for (const Song &song : songs) {
        entries.append({&song, sortText(song.title), sortText(song.artistName), sortText(song.albumName)});
    }
    std::stable_sort(entries.begin(), entries.end(), [&spec](const SongEntry &a, const SongEntry &b) {
        return compareSongs(a, b, spec) < 0;
    });
    QList<Song> sorted;
    sorted.reserve(songs.size());
    for (const SongEntry &entry : entries) {
        sorted.append(*entry.song);
    }
    songs = std::move(sorted);
}
} // namespace Araeplay
