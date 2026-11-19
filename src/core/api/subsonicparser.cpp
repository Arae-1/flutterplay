// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/subsonicparser.h"

#include "core/api/htmltext.h"
#include "core/api/redaction.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QRegularExpression>
#include <QUrl>

#include <algorithm>

namespace Araeplay::SubsonicParser
{
namespace
{
// Error codes of the Subsonic API for a wrong user name or password.
constexpr int kErrorWrongCredentials = 40;
constexpr int kErrorTokenAuthNotSupported = 41;

// Some servers send numbers where the specification has a string. Accept both.
QString text(const QJsonObject &object, const QString &key)
{
    const QJsonValue value = object.value(key);
    if (value.isString()) {
        return value.toString();
    }
    if (value.isDouble()) {
        return QString::number(value.toInteger());
    }
    return {};
}

QString firstText(const QJsonObject &object, std::initializer_list<const char *> keys)
{
    for (const char *key : keys) {
        const QString value = text(object, QLatin1String(key));
        if (!value.isEmpty()) {
            return value;
        }
    }
    return {};
}

qint64 secondsToMs(const QJsonObject &object, const QString &key)
{
    return static_cast<qint64>(object.value(key).toDouble() * 1000.0 + 0.5);
}

ApiError parseError(const QString &detail)
{
    return ApiError{ApiError::Kind::Parse, detail, 0};
}

ApiResult<QJsonObject> requireObject(const QJsonObject &response, const QString &key)
{
    const QJsonValue value = response.value(key);
    if (!value.isObject()) {
        return parseError(QStringLiteral("The answer has no \"%1\" element.").arg(key));
    }
    return value.toObject();
}

template<typename T, typename Parser>
QList<T> parseArray(const QJsonObject &parent, const QString &key, Parser parser)
{
    QList<T> items;
    const QJsonArray array = parent.value(key).toArray();
    items.reserve(array.size());
    for (const QJsonValue &value : array) {
        if (value.isObject()) {
            items.append(parser(value.toObject()));
        }
    }
    return items;
}
} // namespace

ApiResult<QJsonObject> parseEnvelope(const QByteArray &body)
{
    QJsonParseError jsonError;
    const QJsonDocument document = QJsonDocument::fromJson(body, &jsonError);
    if (document.isNull() || !document.isObject()) {
        return parseError(QStringLiteral("The answer is not a JSON object (%1).").arg(jsonError.errorString()));
    }
    const QJsonValue root = document.object().value(QStringLiteral("subsonic-response"));
    if (!root.isObject()) {
        return parseError(QStringLiteral("The answer has no \"subsonic-response\" element."));
    }
    const QJsonObject response = root.toObject();
    const QString status = response.value(QStringLiteral("status")).toString();
    if (status == QLatin1String("ok")) {
        return response;
    }
    if (status != QLatin1String("failed")) {
        return parseError(QStringLiteral("The status of the answer is \"%1\".").arg(status));
    }
    const QJsonObject error = response.value(QStringLiteral("error")).toObject();
    const int code = error.value(QStringLiteral("code")).toInt();
    const QString message = error.value(QStringLiteral("message")).toString();
    const bool isAuthError = code == kErrorWrongCredentials || code == kErrorTokenAuthNotSupported;
    return ApiError{isAuthError ? ApiError::Kind::Auth : ApiError::Kind::Server, redactText(message), code};
}

ServerInfo parseServerInfo(const QJsonObject &response)
{
    ServerInfo info;
    info.apiVersion = response.value(QStringLiteral("version")).toString();
    info.serverType = response.value(QStringLiteral("type")).toString();
    info.serverVersion = response.value(QStringLiteral("serverVersion")).toString();
    info.openSubsonic = response.value(QStringLiteral("openSubsonic")).toBool();
    return info;
}

ApiResult<ScanStatus> parseScanStatus(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("scanStatus"));
    if (!object.ok()) {
        return object.error();
    }
    ScanStatus status;
    status.scanning = object.value().value(QStringLiteral("scanning")).toBool();
    status.count = object.value().value(QStringLiteral("count")).toInteger();
    status.lastScan = text(object.value(), QStringLiteral("lastScan"));
    return status;
}

Artist parseArtist(const QJsonObject &object)
{
    Artist artist;
    artist.id = text(object, QStringLiteral("id"));
    artist.name = text(object, QStringLiteral("name"));
    artist.sortName = text(object, QStringLiteral("sortName"));
    artist.albumCount = object.value(QStringLiteral("albumCount")).toInt();
    artist.coverArtId = text(object, QStringLiteral("coverArt"));
    artist.starredAt = text(object, QStringLiteral("starred"));
    artist.rating = object.value(QStringLiteral("userRating")).toInt();
    return artist;
}

Album parseAlbum(const QJsonObject &object)
{
    Album album;
    album.id = text(object, QStringLiteral("id"));
    album.name = firstText(object, {"name", "album", "title"});
    album.sortName = text(object, QStringLiteral("sortName"));
    album.artistId = text(object, QStringLiteral("artistId"));
    album.artistName = text(object, QStringLiteral("artist"));
    album.year = object.value(QStringLiteral("year")).toInt();
    album.genre = text(object, QStringLiteral("genre"));
    album.songCount = object.value(QStringLiteral("songCount")).toInt();
    album.durationMs = secondsToMs(object, QStringLiteral("duration"));
    album.coverArtId = text(object, QStringLiteral("coverArt"));
    album.createdAt = text(object, QStringLiteral("created"));
    album.starredAt = text(object, QStringLiteral("starred"));
    album.rating = object.value(QStringLiteral("userRating")).toInt();
    return album;
}

Song parseSong(const QJsonObject &object)
{
    Song song;
    song.id = text(object, QStringLiteral("id"));
    song.title = text(object, QStringLiteral("title"));
    song.albumId = text(object, QStringLiteral("albumId"));
    song.albumName = text(object, QStringLiteral("album"));
    song.artistId = text(object, QStringLiteral("artistId"));
    song.artistName = text(object, QStringLiteral("artist"));
    song.trackNumber = object.value(QStringLiteral("track")).toInt();
    song.discNumber = object.value(QStringLiteral("discNumber")).toInt();
    song.durationMs = secondsToMs(object, QStringLiteral("duration"));
    song.year = object.value(QStringLiteral("year")).toInt();
    song.genre = text(object, QStringLiteral("genre"));
    song.suffix = text(object, QStringLiteral("suffix"));
    song.bitRate = object.value(QStringLiteral("bitRate")).toInt();
    song.size = object.value(QStringLiteral("size")).toInteger();
    song.path = text(object, QStringLiteral("path"));
    song.coverArtId = text(object, QStringLiteral("coverArt"));
    song.starredAt = text(object, QStringLiteral("starred"));
    song.rating = object.value(QStringLiteral("userRating")).toInt();
    song.playCount = object.value(QStringLiteral("playCount")).toInteger();

    const QJsonObject gain = object.value(QStringLiteral("replayGain")).toObject();
    const auto optionalNumber = [&gain](const char *key) {
        const QJsonValue value = gain.value(QLatin1String(key));
        return value.isDouble() ? value.toDouble() : qQNaN();
    };
    song.replayGainTrackGain = optionalNumber("trackGain");
    song.replayGainAlbumGain = optionalNumber("albumGain");
    song.replayGainTrackPeak = optionalNumber("trackPeak");
    song.replayGainAlbumPeak = optionalNumber("albumPeak");
    song.replayGainBaseGain = optionalNumber("baseGain");
    song.replayGainFallbackGain = optionalNumber("fallbackGain");
    return song;
}

Playlist parsePlaylist(const QJsonObject &object)
{
    Playlist playlist;
    playlist.id = text(object, QStringLiteral("id"));
    playlist.name = text(object, QStringLiteral("name"));
    playlist.owner = text(object, QStringLiteral("owner"));
    playlist.isPublic = object.value(QStringLiteral("public")).toBool();
    playlist.songCount = object.value(QStringLiteral("songCount")).toInt();
    playlist.durationMs = secondsToMs(object, QStringLiteral("duration"));
    playlist.updatedAt = text(object, QStringLiteral("changed"));
    playlist.coverArtId = text(object, QStringLiteral("coverArt"));
    return playlist;
}

ApiResult<QList<Artist>> parseArtists(const QJsonObject &response)
{
    const auto artists = requireObject(response, QStringLiteral("artists"));
    if (!artists.ok()) {
        return artists.error();
    }
    QList<Artist> result;
    const QJsonArray indexes = artists.value().value(QStringLiteral("index")).toArray();
    for (const QJsonValue &index : indexes) {
        result.append(parseArray<Artist>(index.toObject(), QStringLiteral("artist"), parseArtist));
    }
    return result;
}

ApiResult<QList<Album>> parseAlbumList(const QJsonObject &response)
{
    const auto list = requireObject(response, QStringLiteral("albumList2"));
    if (!list.ok()) {
        return list.error();
    }
    return parseArray<Album>(list.value(), QStringLiteral("album"), parseAlbum);
}

ApiResult<AlbumDetail> parseAlbumDetail(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("album"));
    if (!object.ok()) {
        return object.error();
    }
    AlbumDetail detail;
    detail.album = parseAlbum(object.value());
    detail.songs = parseArray<Song>(object.value(), QStringLiteral("song"), parseSong);
    return detail;
}

ApiResult<QList<Genre>> parseGenres(const QJsonObject &response)
{
    const auto genres = requireObject(response, QStringLiteral("genres"));
    if (!genres.ok()) {
        return genres.error();
    }
    return parseArray<Genre>(genres.value(), QStringLiteral("genre"), [](const QJsonObject &object) {
        Genre genre;
        genre.name = text(object, QStringLiteral("value"));
        genre.songCount = object.value(QStringLiteral("songCount")).toInt();
        genre.albumCount = object.value(QStringLiteral("albumCount")).toInt();
        return genre;
    });
}

ApiResult<QList<Playlist>> parsePlaylists(const QJsonObject &response)
{
    const auto playlists = requireObject(response, QStringLiteral("playlists"));
    if (!playlists.ok()) {
        return playlists.error();
    }
    return parseArray<Playlist>(playlists.value(), QStringLiteral("playlist"), parsePlaylist);
}

ApiResult<PlaylistDetail> parsePlaylistDetail(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("playlist"));
    if (!object.ok()) {
        return object.error();
    }
    PlaylistDetail detail;
    detail.playlist = parsePlaylist(object.value());
    detail.songs = parseArray<Song>(object.value(), QStringLiteral("entry"), parseSong);
    return detail;
}

ApiResult<PlaylistDetail> parseCreatePlaylist(const QJsonObject &response)
{
    if (response.value(QStringLiteral("playlist")).isObject()) {
        return parsePlaylistDetail(response);
    }
    return PlaylistDetail{};
}

ApiResult<StarredItems> parseStarred(const QJsonObject &response)
{
    const auto starred = requireObject(response, QStringLiteral("starred2"));
    if (!starred.ok()) {
        return starred.error();
    }
    StarredItems items;
    items.artists = parseArray<Artist>(starred.value(), QStringLiteral("artist"), parseArtist);
    items.albums = parseArray<Album>(starred.value(), QStringLiteral("album"), parseAlbum);
    items.songs = parseArray<Song>(starred.value(), QStringLiteral("song"), parseSong);
    return items;
}

ApiResult<QList<Song>> parseSimilarSongs(const QJsonObject &response)
{
    const auto similar = requireObject(response, QStringLiteral("similarSongs2"));
    if (!similar.ok()) {
        return similar.error();
    }
    return parseArray<Song>(similar.value(), QStringLiteral("song"), parseSong);
}

ApiResult<ArtistInfo> parseArtistInfo(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("artistInfo2"));
    if (!object.ok()) {
        return object.error();
    }
    ArtistInfo info;
    info.biography = plainTextFromHtml(text(object.value(), QStringLiteral("biography")));

    // The server sends these two values, and the user can open them. Only an address of a web page and a real id pass.
    const QUrl lastFm(text(object.value(), QStringLiteral("lastFmUrl")).trimmed());
    if (lastFm.isValid() && !lastFm.host().isEmpty() && (lastFm.scheme() == QLatin1String("https") || lastFm.scheme() == QLatin1String("http"))) {
        info.lastFmUrl = lastFm.toString(QUrl::FullyEncoded);
    }
    static const QRegularExpression uuid(QStringLiteral("^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$"));
    const QString musicBrainzId = text(object.value(), QStringLiteral("musicBrainzId")).trimmed();
    if (uuid.match(musicBrainzId).hasMatch()) {
        info.musicBrainzId = musicBrainzId.toLower();
    }

    const QList<Artist> similar = parseArray<Artist>(object.value(), QStringLiteral("similarArtist"), parseArtist);
    for (const Artist &artist : similar) {
        if (!artist.id.isEmpty() && artist.id != QLatin1String("-1")) {
            info.similarArtists.append(artist);
        }
    }
    return info;
}

ApiResult<Song> parseSongResponse(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("song"));
    if (!object.ok()) {
        return object.error();
    }
    return parseSong(object.value());
}

ApiResult<QList<Song>> parseRandomSongs(const QJsonObject &response)
{
    const auto random = requireObject(response, QStringLiteral("randomSongs"));
    if (!random.ok()) {
        return random.error();
    }
    return parseArray<Song>(random.value(), QStringLiteral("song"), parseSong);
}

ApiResult<SearchResults> parseSearchResults(const QJsonObject &response)
{
    const auto found = requireObject(response, QStringLiteral("searchResult3"));
    if (!found.ok()) {
        return found.error();
    }
    SearchResults results;
    results.artists = parseArray<Artist>(found.value(), QStringLiteral("artist"), parseArtist);
    results.albums = parseArray<Album>(found.value(), QStringLiteral("album"), parseAlbum);
    results.songs = parseArray<Song>(found.value(), QStringLiteral("song"), parseSong);
    return results;
}

ApiResult<ServerCapabilities> parseCapabilities(const QJsonObject &response)
{
    ServerCapabilities capabilities;
    const QJsonArray extensions = response.value(QStringLiteral("openSubsonicExtensions")).toArray();
    for (const QJsonValue &value : extensions) {
        const QString name = value.toObject().value(QStringLiteral("name")).toString();
        if (name == QLatin1String("indexBasedQueue")) {
            capabilities.indexBasedQueue = true;
        } else if (name == QLatin1String("formPost")) {
            capabilities.formPost = true;
        } else if (name == QLatin1String("transcodeOffset")) {
            capabilities.transcodeOffset = true;
        } else if (name == QLatin1String("songLyrics")) {
            capabilities.songLyrics = true;
        }
    }
    return capabilities;
}

namespace
{
struct ParsedCue {
    LyricCue cue;
    bool hasEnd = false;
};

LyricLine parseCueLineObject(const QJsonObject &line, bool synced, qint64 offsetMs)
{
    QList<ParsedCue> parsedCues;
    const QJsonArray cueArray = line.value(QStringLiteral("cue")).toArray();
    parsedCues.reserve(cueArray.size());
    for (const QJsonValue &cueValue : cueArray) {
        if (!cueValue.isObject()) {
            continue;
        }
        const QJsonObject cueObject = cueValue.toObject();
        const qint64 start = synced ? std::max<qint64>(0, cueObject.value(QStringLiteral("start")).toInteger() - offsetMs) : 0;
        const bool hasEnd = synced && cueObject.contains(QStringLiteral("end")) && !cueObject.value(QStringLiteral("end")).isNull()
            && cueObject.value(QStringLiteral("end")).toInteger() > 0;
        const qint64 end = hasEnd ? std::max<qint64>(0, cueObject.value(QStringLiteral("end")).toInteger() - offsetMs) : 0;
        parsedCues.append({{start, end, cueObject.value(QStringLiteral("value")).toString()}, hasEnd});
    }
    if (synced && !parsedCues.isEmpty()) {
        std::stable_sort(parsedCues.begin(), parsedCues.end(), [](const ParsedCue &a, const ParsedCue &b) {
            return a.cue.startMs < b.cue.startMs;
        });
    }

    const bool hasLineEnd = synced && line.contains(QStringLiteral("end")) && !line.value(QStringLiteral("end")).isNull()
        && line.value(QStringLiteral("end")).toInteger() > 0;
    const qint64 lineEndMs = hasLineEnd ? std::max<qint64>(0, line.value(QStringLiteral("end")).toInteger() - offsetMs) : 0;

    QList<LyricCue> cues;
    cues.reserve(parsedCues.size());
    for (qsizetype i = 0; i < parsedCues.size(); ++i) {
        LyricCue cue = std::move(parsedCues[i].cue);
        if (synced && !parsedCues.at(i).hasEnd) {
            if (i + 1 < parsedCues.size()) {
                cue.endMs = parsedCues.at(i + 1).cue.startMs;
            } else if (hasLineEnd) {
                cue.endMs = lineEndMs;
            }
        }
        cues.append(std::move(cue));
    }

    qint64 start = 0;
    if (synced) {
        if (line.contains(QStringLiteral("start")) && !line.value(QStringLiteral("start")).isNull()) {
            start = std::max<qint64>(0, line.value(QStringLiteral("start")).toInteger() - offsetMs);
        } else if (!cues.isEmpty()) {
            start = cues.constFirst().startMs;
        }
    }

    QString lineText = line.value(QStringLiteral("value")).toString();
    if (lineText.isEmpty() && !cues.isEmpty()) {
        for (const LyricCue &cue : std::as_const(cues)) {
            lineText += cue.text;
        }
    }
    return {start, lineText, std::move(cues)};
}
} // namespace

ApiResult<QList<StructuredLyrics>> parseLyricsList(const QJsonObject &response)
{
    // A song without lyrics has an empty object, or no object at all, in some servers.
    const QJsonArray sets = response.value(QStringLiteral("lyricsList")).toObject().value(QStringLiteral("structuredLyrics")).toArray();
    QList<StructuredLyrics> result;
    for (const QJsonValue &value : sets) {
        const QJsonObject object = value.toObject();
        StructuredLyrics lyrics;
        lyrics.synced = object.value(QStringLiteral("synced")).toBool();
        lyrics.offsetMs = object.value(QStringLiteral("offset")).toInteger();
        lyrics.language = object.value(QStringLiteral("lang")).toString();
        lyrics.kind = object.value(QStringLiteral("kind")).toString();
        const QJsonArray cueLines = object.value(QStringLiteral("cueLine")).toArray();
        if (!cueLines.isEmpty()) {
            for (const QJsonValue &lineValue : cueLines) {
                lyrics.lines.append(parseCueLineObject(lineValue.toObject(), lyrics.synced, lyrics.offsetMs));
            }
        } else {
            const QJsonArray lines = object.value(QStringLiteral("line")).toArray();
            for (const QJsonValue &lineValue : lines) {
                const QJsonObject line = lineValue.toObject();
                const qint64 start = lyrics.synced ? std::max<qint64>(0, line.value(QStringLiteral("start")).toInteger() - lyrics.offsetMs) : 0;
                lyrics.lines.append({start, line.value(QStringLiteral("value")).toString()});
            }
        }
        if (lyrics.synced) {
            std::stable_sort(lyrics.lines.begin(), lyrics.lines.end(), [](const LyricLine &a, const LyricLine &b) {
                return a.startMs < b.startMs;
            });
        }
        result.append(std::move(lyrics));
    }
    return result;
}

ApiResult<QString> parseLyrics(const QJsonObject &response)
{
    return response.value(QStringLiteral("lyrics")).toObject().value(QStringLiteral("value")).toString();
}

namespace
{
/// The fields that both play queue replies share. The server leaves out the entries of an empty queue.
ServerPlayQueue parsePlayQueueObject(const QJsonObject &object)
{
    ServerPlayQueue queue;
    queue.songs = parseArray<Song>(object, QStringLiteral("entry"), parseSong);
    queue.positionMs = object.value(QStringLiteral("position")).toInteger();
    queue.changed = text(object, QStringLiteral("changed"));
    queue.changedBy = text(object, QStringLiteral("changedBy"));
    return queue;
}
} // namespace

ApiResult<ServerPlayQueue> parsePlayQueue(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("playQueue"));
    if (!object.ok()) {
        return object.error();
    }
    ServerPlayQueue queue = parsePlayQueueObject(object.value());
    const QString current = text(object.value(), QStringLiteral("current"));
    for (qsizetype i = 0; i < queue.songs.size(); ++i) {
        if (queue.songs.at(i).id == current) {
            queue.currentIndex = static_cast<int>(i);
            break;
        }
    }
    if (queue.currentIndex < 0 && !queue.songs.isEmpty()) {
        queue.currentIndex = 0;
    }
    return queue;
}

ApiResult<ServerPlayQueue> parsePlayQueueByIndex(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("playQueueByIndex"));
    if (!object.ok()) {
        return object.error();
    }
    ServerPlayQueue queue = parsePlayQueueObject(object.value());
    const int index = object.value().value(QStringLiteral("currentIndex")).toInt(-1);
    queue.currentIndex = index >= 0 && index < queue.songs.size() ? index : (queue.songs.isEmpty() ? -1 : 0);
    return queue;
}

Bookmark parseBookmark(const QJsonObject &object)
{
    Bookmark bookmark;
    const QJsonValue entryValue = object.value(QStringLiteral("entry"));
    const QJsonObject entryObject = entryValue.isObject() ? entryValue.toObject() : object.value(QStringLiteral("song")).toObject();
    bookmark.entry = parseSong(entryObject);
    bookmark.positionMs = std::max<qint64>(0, object.value(QStringLiteral("position")).toInteger());
    bookmark.comment = text(object, QStringLiteral("comment"));
    bookmark.username = text(object, QStringLiteral("username"));
    bookmark.createdAt = text(object, QStringLiteral("created"));
    bookmark.changedAt = text(object, QStringLiteral("changed"));
    return bookmark;
}

ApiResult<QList<Bookmark>> parseBookmarks(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("bookmarks"));
    if (!object.ok()) {
        return object.error();
    }
    return parseArray<Bookmark>(object.value(), QStringLiteral("bookmark"), parseBookmark);
}

InternetRadioStation parseInternetRadioStation(const QJsonObject &object)
{
    InternetRadioStation station;
    station.id = text(object, QStringLiteral("id"));
    station.name = text(object, QStringLiteral("name"));
    station.streamUrl = text(object, QStringLiteral("streamUrl"));
    station.homePageUrl = firstText(object, {"homePageUrl", "homepageUrl"});
    station.coverArtId = text(object, QStringLiteral("coverArt"));
    return station;
}

ApiResult<QList<InternetRadioStation>> parseInternetRadioStations(const QJsonObject &response)
{
    const auto object = requireObject(response, QStringLiteral("internetRadioStations"));
    if (!object.ok()) {
        return object.error();
    }
    return parseArray<InternetRadioStation>(object.value(), QStringLiteral("internetRadioStation"), parseInternetRadioStation);
}
} // namespace Araeplay::SubsonicParser
