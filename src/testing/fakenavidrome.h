// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "testing/mockhttpserver.h"

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QSet>

#include <optional>

namespace Flutterplay::Testing
{
/// A fake server that answers like a Navidrome server, with a generated library.
/// The answers follow the OpenSubsonic documentation and the source of Navidrome v0.64.2.
/// No real server has checked them.
///
/// Library: A artists, each with B albums, each with C songs. The ids are "ar<i>", "al<i>-<j>", "s<i>-<j>-<k>".
class FakeNavidrome : public QObject
{
    Q_OBJECT

public:
    /// With "useTls" the server speaks HTTPS with the self-signed test certificate.
    FakeNavidrome(int artists, int albumsPerArtist, int songsPerAlbum, bool useTls = false, QObject *parent = nullptr);

    bool start();
    QUrl url() const
    {
        return m_http.url();
    }

    const QString user = QStringLiteral("ann");
    const QString password = QStringLiteral("correct horse");

    // Settings that tests can change.
    bool controlEnabled = false; ///< When true, the /__control/ endpoints let an external test process read and change server state.
    QString lastScan = QStringLiteral("2026-11-01T10:20:30.123456789Z"); ///< The server writes nanoseconds. Compare it as text.
    bool nativeEnabled = true; ///< When false, the native API answers 404.
    bool nativeDropsLastSong = false; ///< The native song list has one item less than its X-Total-Count says.
    QString failingEndpoint; ///< An OpenSubsonic endpoint (for example "getAlbum") that answers with an API error.
    int maxAlbumPageSize = 500;
    /// The artists (by number) that have no image. The server then leaves out their cover art id, as Navidrome does for an artist with no image.
    QSet<int> artistsWithoutImage;
    /// The length of each song in seconds, as the library tells it. A scrobble counts when a song is longer than 30 seconds and half of it has played,
    /// so a test that scrobbles needs a short song (and a click track of the same length, `--stream-seconds`).
    int songSeconds = 200;
    bool spreadTitles = false; ///< Song titles start with letters from A to Z in blocks, so a list sorted by title has 26 sections.
    bool messyGenres = false; ///< Genre texts differ in case from the genre list, and some albums have no genre.
    int extraGenres = 0; ///< The number of genres that the genre list holds in addition to "Rock" and "Pop".
    bool emptyStarred = false; ///< The list of starred items is empty.
    bool offline = false; ///< Every OpenSubsonic call answers with the HTTP status 503, like a proxy in front of a server that is down.
    /// The control path field "unreachableMs" (no member): the server stops to listen for that many milliseconds and then listens again on the same port.
    /// A request in the time fails with "connection refused". The state of the server stays.
    bool indexBasedQueue = true; ///< The extension list has "indexBasedQueue" and the ByIndex endpoints answer.
    bool transcodeOffset = true; ///< The extension list has "transcodeOffset".
    /// The body of the "stream" endpoint. The endpoint answers with an error when it is empty. The body is a WAV file of 16 bit PCM.
    /// The argument "timeOffset" (in seconds, as the extension "transcodeOffset" says) cuts that time from the start of the audio.
    QByteArray streamData;
    /// The stream endpoint answers like a server that transcodes: the answer has no "Content-Length", it cannot seek, and the body
    /// is the bytes of "streamData" (the output of silentMp3()) without the first "timeOffset" seconds, like a transcoder with an offset.
    /// The answer always refuses a byte range (the status is 200 and "Accept-Ranges" is "none").
    bool streamUnsized = false;
    /// For an unsized stream: the rate in bytes each second. 0 sends all bytes at once.
    int streamBytesPerSecond = 0;
    /// Like Navidrome without Last.fm: getSimilarSongs2 answers with an empty list. When true, it answers with songs.
    bool similarSongsAvailable = false;
    /// The server has the extension "songLyrics". When false, getLyricsBySongId answers with the API error 70 (not found),
    /// as a server does that does not know the call, and the extension list lacks the name.
    bool songLyricsExtension = true;
    /// One word cue in a line of fake lyrics.
    struct FakeCue {
        qint64 startMs = 0;
        qint64 endMs = 0;
        QString text;
    };
    /// One cue line of fake lyrics.
    struct FakeCueLine {
        qint64 startMs = 0;
        qint64 endMs = 0;
        QList<FakeCue> cues;
    };
    /// The lyrics of a song. A song that has no entry has no lyrics.
    struct FakeLyrics {
        bool synced = false;
        qint64 offsetMs = 0; ///< The field "offset" of the structured lyrics. Left out when 0.
        QList<QPair<qint64, QString>> lines; ///< Start (ms; ignored when not synced) and text.
        QString kind{}; ///< Optional track kind (for example "main" or "translation").
        QList<FakeCueLine> cueLines{}; ///< Optional word-level lines sent as "cueLine" when "enhanced=true".
    };
    QHash<QString, FakeLyrics> lyrics; ///< By song id.
    QHash<QString, QList<FakeLyrics>> extraLyrics; ///< Additional structured lyrics sets by song id.
    int lyricsDelayMs = 0; ///< The calls getLyricsBySongId and getLyrics answer after this time.
    int extensionsDelayMs = 0; ///< The call getOpenSubsonicExtensions answers after this time.
    int latencyMs = 0; ///< Every answer comes after at least this time. It models a slow network.
    int missingSongs = 0; ///< The number of records of missing files. Only a request without "missing=false" lists them.

    /// The albums that getAlbumList2 gives for the types "recent" (last played) and "frequent" (most played), as album ids in order.
    /// Navidrome gives an empty list to a user who has played nothing, so the lists are empty at first.
    QStringList recentAlbumIds;
    QStringList frequentAlbumIds;
    /// The server has an external source for artist info (like Navidrome with Last.fm). When false, getArtistInfo2 answers an empty element.
    bool artistInfoAvailable = true;
    /// The biography that getArtistInfo2 gives, as HTML. An empty text gives a long text of the artist with a link, like the text of Last.fm.
    QString artistBiography;
    /// The similar artists of an artist by number, as artist numbers. An artist with no entry has the next two artists of the library.
    QHash<int, QList<int>> similarArtists;
    /// The calls of getSimilarSongs2 that arrived, in order. An entry is "id count". The calls of the sync-free tests only: the server records every call.
    QStringList similarSongsCalls;
    /// The calls of getArtistInfo2 that arrived, in order. An entry is "id count".
    QStringList artistInfoCalls;
    /// The calls of getAlbumList2 that arrived, in order. An entry is "type size offset". The sync adds entries too.
    QStringList albumListCalls;

    // The library as the server changes it while tests run. They are for the offline cache.
    /// The update time of a file that has no entry in "songUpdatedAt". The native API sends it. The OpenSubsonic answers have no such field.
    static constexpr const char *kDefaultUpdatedAt = "2026-10-01T08:00:00Z";
    QHash<QString, qint64> songSizes; ///< The size of a song by id. The default is 30000000.
    QHash<QString, QString> songSuffixes; ///< The suffix of a song by id. The default is "flac".
    QHash<QString, QString> songUpdatedAt; ///< The update time of the file of a song by id.
    QSet<QString> removedSongs; ///< The server has no more these songs. Albums and playlists leave them out, and "getSong" answers with the error 70.
    /// Change the number of songs of an album. A new song has the next index, and the last songs go first.
    void setAlbumSongCount(int artist, int album, int count);
    /// Delete a playlist as another client would.
    void removePlaylist(const QString &id);

    // The files that the endpoint "stream" serves. They hold the answer of a download.
    /// When true, "stream" serves the file of a song (see fileOf()) and ignores "streamData" and "streamUnsized".
    bool serveSongFiles = false;
    /// The original files by song id. A song without an entry has the file defaultSongFile().
    QHash<QString, QByteArray> songFiles;
    /// The original file of a song.
    QByteArray fileOf(const QString &id) const;
    /// The size of the file that a song has when "songFiles" has no entry. The default file is padded with zero bytes up to this size. 0 keeps the small file.
    qint64 defaultSongFileBytes = 0;
    /// The rate of the original files in bytes each second. 0 sends a file at once. It lets a test stop a transfer in the middle.
    int fileBytesPerSecond = 0;
    /// The file that a song has when "songFiles" has no entry. It is a small valid MP3 stream. The size depends on the id.
    static QByteArray defaultSongFile(const QString &id);
    /// The file that a transcode gives: the first part of the original. The part is larger for a higher bit rate.
    static QByteArray transcodeOf(const QByteArray &original, int bitRateKbps);
    /// The original file answers a request with "Range" (status 206). When false, it answers with the whole file and "Accept-Ranges: none".
    bool rangeSupported = true;
    /// A transcode answers like a file that the cache of the server serves: it has "Content-Length" and it accepts "Range".
    /// Otherwise it has no length and no ranges. With "estimateContentLength=true" it always has the exact length of the body here.
    bool transcodeSeekable = false;
    QSet<QString> errorBodySongs; ///< "stream" answers with the HTTP status 200 and an error document.
    QSet<QString> failingSongs; ///< "stream" answers with the HTTP status 500.
    /// The cover that "getCoverArt" sends for an id, as the bytes of an image file. An id that is not here gets a PNG of one pixel.
    QHash<QString, QByteArray> coverImages;
    /// The songs of an album name the cover of the album as their cover. Else each song has a cover of its own (the id starts with "mf-").
    bool songsShareAlbumCover = false;
    int failNextStreams = 0; ///< The next requests of "stream" get the status 500. The count goes down with each request.
    /// A transfer that stops early: the server sends "bytes" bytes of the answer and closes the connection. With "once" the entry
    /// goes away after the first request, so a second request gets the whole file.
    struct StreamCut {
        int bytes = 0;
        bool once = true;
    };
    QHash<QString, StreamCut> streamCuts;
    /// What a request of "stream" asked for. The log has no credentials.
    struct StreamCall {
        QString songId;
        QString format;
        int maxBitRate = 0;
        bool estimateContentLength = false;
        QString range; ///< The header "Range".
        QString ifRange; ///< The header "If-Range".
        int status = 0;
    };
    QList<StreamCall> streamCalls;

    /// The play queue that the server stores for the user. A test can set it before a client reads it.
    struct StoredPlayQueue {
        QStringList ids;
        int current = 0;
        qint64 position = 0;
        QString changed;
        QString changedBy;
    };
    StoredPlayQueue playQueue;
    int playQueueSaves = 0; ///< The number of successful save calls.

    /// A bookmark that the fake server stores for the user.
    struct StoredBookmark {
        QString songId;
        qint64 positionMs = 0;
        QString comment;
        QString username;
        QString created;
        QString changed;
    };
    QList<StoredBookmark> bookmarks;

    /// An internet radio station that the fake server stores.
    struct StoredInternetRadioStation {
        QString id;
        QString name;
        QString streamUrl;
        QString homePageUrl;
        QString coverArtId;
    };
    QList<StoredInternetRadioStation> radioStations;

    /// The calls of the endpoint "scrobble" that the server accepted, in order.
    struct ScrobbleCall {
        QString songId;
        qint64 playedAtMs = 0; ///< The argument "time". 0 when the call had none.
        bool submission = true;
    };
    QList<ScrobbleCall> scrobbles;
    /// The calls of the endpoints "star", "unstar", and "setRating" that arrived, in order, also the ones that failed.
    /// An entry is the endpoint, the id, and for "setRating" the rating, with a space between them.
    QStringList annotationCalls;
    /// The ids of the starred songs, albums, and artists. getStarred2 lists them, and the endpoints "star" and "unstar" change them.
    QSet<QString> starredIds{QStringLiteral("s0-0-0"), QStringLiteral("al0-0")};
    /// The ratings of songs by id. The endpoint "setRating" changes them. A song without an entry has no rating.
    QHash<QString, int> ratings;
    /// The number of plays of a song by id. A scrobble with "submission=true" raises it.
    QHash<QString, qint64> playCounts;

    /// A playlist that the fake server stores.
    struct StoredPlaylist {
        QString id;
        QString name;
        QString owner;
        bool isPublic = false;
        QStringList songIds;
    };
    /// Add or replace a playlist in the fake server.
    void addPlaylist(const QString &id, const QString &name, const QString &owner, bool isPublic, const QStringList &songIds);
    const QList<StoredPlaylist> &playlists() const
    {
        return m_playlists;
    }

    /// The ReplayGain values of a generated song. A song has none when its index in the album, plus 1, is a multiple of 4.
    /// Then the song has the empty object "replayGain" (OpenSubsonic: the object must be there, and a missing value is left out).
    /// The Subsonic answers hold "baseGain" and "fallbackGain" too. The native answers hold only the four values with the prefix "rg".
    struct ReplayGain {
        double trackGain;
        double albumGain;
        double trackPeak;
        double albumPeak;
    };
    static std::optional<ReplayGain> replayGainOf(int album, int song);
    static constexpr double kFallbackGain = -8.0;

    int totalAlbums() const
    {
        return m_artists * m_albumsPerArtist;
    }
    int totalSongs() const
    {
        return totalAlbums() * m_songsPerAlbum;
    }

    /// The number of requests for a path, for example "/rest/getAlbum".
    int hits(const QString &path) const
    {
        return m_hits.value(path);
    }
    void clearHits()
    {
        m_hits.clear();
    }

    MockHttpServer &http()
    {
        return m_http;
    }

private:
    /// The native API fails for an offset from here with "_sort=id".
    static constexpr int kSortedIdOffsetLimit = 99999;

    MockResponse handle(const MockRequest &request);
    MockResponse handleControl(const MockRequest &request);
    QJsonObject controlStateJson() const;
    MockResponse handleNative(const MockRequest &request);
    MockResponse handleSubsonic(const MockRequest &request);
    /// The endpoint "stream" when "serveSongFiles" is true.
    MockResponse handleSongStream(const MockRequest &request);
    int songsInAlbum(int artist, int album) const;
    QList<QString> allSongIds() const;
    QString genreOf(int album) const;
    QString songTitle(int artist, int album, int song) const;
    QJsonObject songJson(int artist, int album, int song) const;
    /// The song with an id of the form "s<artist>-<album>-<song>". An empty object for any other id.
    QJsonObject songJsonById(const QString &id) const;
    /// search3: the artists, albums, and songs whose name or title holds the query.
    MockResponse handleSearch(const QUrlQuery &parameters);
    /// The endpoints "getLyricsBySongId" and "getLyrics".
    MockResponse handleLyrics(const QString &endpoint, const QUrlQuery &parameters) const;
    MockResponse handlePlayQueue(const QString &endpoint, const QUrlQuery &parameters);
    /// The endpoints "getBookmarks", "createBookmark", and "deleteBookmark".
    MockResponse handleBookmarks(const QString &endpoint, const QUrlQuery &parameters);
    /// The endpoints "getInternetRadioStations", "createInternetRadioStation", "updateInternetRadioStation", and "deleteInternetRadioStation".
    MockResponse handleInternetRadio(const QString &endpoint, const QUrlQuery &parameters);
    /// The endpoints "scrobble", "star", "unstar", and "setRating".
    MockResponse handleAnnotation(const QString &endpoint, const QUrlQuery &parameters);
    /// True when the id belongs to a generated song, album, or artist.
    bool knows(const QString &id) const;
    /// Add the state of the user (starred, rating, plays) to the object of a song.
    QJsonObject withUserState(QJsonObject song) const;
    QJsonObject albumJson(int artist, int album) const;
    QJsonObject artistJson(int artist) const;
    QJsonObject playlistJson(const StoredPlaylist &playlist, bool withEntries) const;
    StoredPlaylist *findPlaylist(const QString &id);
    QByteArray subsonicOk(const QJsonObject &content) const;
    QByteArray subsonicFailed(int code, const QString &message) const;
    /// An error answer with the HTTP status 200: JSON when the request asks for "f=json", XML otherwise.
    MockResponse errorDocument(const MockRequest &request, int code, const QString &message) const;

    int m_artists;
    int m_albumsPerArtist;
    int m_songsPerAlbum;
    MockHttpServer m_http;
    QHash<QString, int> m_hits;
    QByteArray m_nativeToken;
    QList<StoredPlaylist> m_playlists;
    QHash<QString, int> m_albumSongCounts;
    int m_nextPlaylistId = 3;
    int m_nextRadioId = 1;
    int m_randomAlbumCalls = 0;
};
} // namespace Flutterplay::Testing
