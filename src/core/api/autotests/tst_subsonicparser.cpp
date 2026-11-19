// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/nativeparser.h"
#include "core/api/subsonicparser.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Araeplay;

namespace
{
QJsonObject object(const char *json)
{
    return QJsonDocument::fromJson(json).object();
}

/// An object of text values. The names and the values are plain text with no non-ASCII characters.
QJsonObject jsonObject(std::initializer_list<std::pair<const char *, const char *>> fields)
{
    QJsonObject result;
    for (const auto &field : fields) {
        result.insert(QLatin1String(field.first), QLatin1String(field.second));
    }
    return result;
}

/// The answer of getArtistInfo2 with the given content.
QJsonObject withInfo(const QJsonObject &content)
{
    QJsonObject response;
    response.insert(QStringLiteral("artistInfo2"), content);
    return response;
}

QByteArray envelope(const char *inner)
{
    return QByteArray(R"({"subsonic-response":{"status":"ok","version":"1.16.1",)") + inner + "}}";
}
} // namespace

class TestSubsonicParser : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void envelopeOk()
    {
        const auto result = SubsonicParser::parseEnvelope(envelope(R"("type":"navidrome","serverVersion":"0.64.2","openSubsonic":true)"));
        QVERIFY(result.ok());
        const ServerInfo info = SubsonicParser::parseServerInfo(result.value());
        QCOMPARE(info.apiVersion, QStringLiteral("1.16.1"));
        QCOMPARE(info.serverType, QStringLiteral("navidrome"));
        QCOMPARE(info.serverVersion, QStringLiteral("0.64.2"));
        QVERIFY(info.openSubsonic);
    }

    void envelopeErrors_data()
    {
        QTest::addColumn<QByteArray>("body");
        QTest::addColumn<int>("kind");
        QTest::addColumn<int>("code");

        const auto failed = [](int code) {
            return QByteArray(R"({"subsonic-response":{"status":"failed","version":"1.16.1","error":{"code":)") + QByteArray::number(code)
                + R"(,"message":"text"}}})";
        };
        QTest::newRow("wrong credentials") << failed(40) << int(ApiError::Kind::Auth) << 40;
        QTest::newRow("token not supported") << failed(41) << int(ApiError::Kind::Auth) << 41;
        QTest::newRow("not found") << failed(70) << int(ApiError::Kind::Server) << 70;
        QTest::newRow("no json") << QByteArray("<html>") << int(ApiError::Kind::Parse) << 0;
        QTest::newRow("json array") << QByteArray("[]") << int(ApiError::Kind::Parse) << 0;
        QTest::newRow("no envelope") << QByteArray("{}") << int(ApiError::Kind::Parse) << 0;
        QTest::newRow("unknown status") << QByteArray(R"({"subsonic-response":{"status":"maybe"}})") << int(ApiError::Kind::Parse) << 0;
    }

    void envelopeErrors()
    {
        QFETCH(QByteArray, body);
        QFETCH(int, kind);
        QFETCH(int, code);
        const auto result = SubsonicParser::parseEnvelope(body);
        QVERIFY(!result.ok());
        QCOMPARE(int(result.error().kind), kind);
        QCOMPARE(result.error().code, code);
    }

    void scanStatus()
    {
        const auto result = SubsonicParser::parseScanStatus(object(R"({"scanStatus":{"scanning":true,"count":12,"lastScan":"2026-11-01T10:00:00Z"}})"));
        QVERIFY(result.ok());
        QVERIFY(result.value().scanning);
        QCOMPARE(result.value().count, 12);
        QCOMPARE(result.value().lastScan, QStringLiteral("2026-11-01T10:00:00Z"));

        const auto withoutDate = SubsonicParser::parseScanStatus(object(R"({"scanStatus":{"scanning":false,"count":0}})"));
        QVERIFY(withoutDate.ok());
        QVERIFY(withoutDate.value().lastScan.isEmpty());
    }

    void artistsAcrossIndexes()
    {
        const auto result = SubsonicParser::parseArtists(object(R"({"artists":{"ignoredArticles":"The","index":[
            {"name":"A","artist":[{"id":"ar1","name":"Aha","albumCount":2,"coverArt":"ar-ar1","starred":"2026-01-02T03:04:05Z","userRating":4}]},
            {"name":"B","artist":[{"id":"ar2","name":"Beck","albumCount":1,"sortName":"beck"}]}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);
        const Artist &first = result.value().at(0);
        QCOMPARE(first.id, QStringLiteral("ar1"));
        QCOMPARE(first.albumCount, 2);
        QCOMPARE(first.coverArtId, QStringLiteral("ar-ar1"));
        QVERIFY(first.isStarred());
        QCOMPARE(first.rating, 4);
        QVERIFY(!result.value().at(1).isStarred());
        QCOMPARE(result.value().at(1).sortName, QStringLiteral("beck"));
    }

    void emptyLibraryHasNoArrays()
    {
        QVERIFY(SubsonicParser::parseArtists(object(R"({"artists":{"index":[]}})")).value().isEmpty());
        QVERIFY(SubsonicParser::parseAlbumList(object(R"({"albumList2":{}})")).value().isEmpty());
        QVERIFY(SubsonicParser::parseGenres(object(R"({"genres":{}})")).value().isEmpty());
        QVERIFY(SubsonicParser::parsePlaylists(object(R"({"playlists":{}})")).value().isEmpty());
    }

    void emptyAnswersOfTheRealServerHaveNoListKeys()
    {
        // The server leaves out the list when it has no item.
        const auto albums = SubsonicParser::parseAlbumList(object(R"({"albumList2":{}})"));
        QVERIFY(albums.ok());
        QVERIFY(albums.value().isEmpty());

        const auto starred = SubsonicParser::parseStarred(object(R"({"starred2":{}})"));
        QVERIFY(starred.ok());
        QVERIFY(starred.value().artists.isEmpty());
        QVERIFY(starred.value().albums.isEmpty());
        QVERIFY(starred.value().songs.isEmpty());

        const auto playlist = SubsonicParser::parsePlaylistDetail(
            object(R"({"playlist":{"id":"p1","name":"Empty","owner":"ann","public":false,"songCount":0,"duration":0,"created":"2026-01-01T00:00:00Z","changed":"2026-01-01T00:00:00Z"}})"));
        QVERIFY(playlist.ok());
        QVERIFY(playlist.value().songs.isEmpty());
        QCOMPARE(playlist.value().playlist.updatedAt, QStringLiteral("2026-01-01T00:00:00Z"));

        const auto artists = SubsonicParser::parseArtists(object(R"({"artists":{"ignoredArticles":"The El La Los Las Le Les","index":[]}})"));
        QVERIFY(artists.ok());
        QVERIFY(artists.value().isEmpty());
    }

    void albumListWithFractionalDuration()
    {
        const auto albums = SubsonicParser::parseAlbumList(object(R"({"albumList2":{"album":[{"id":"al1","name":"A","duration":2512.5,"songCount":10}]}})"));
        QVERIFY(albums.ok());
        QCOMPARE(albums.value().at(0).durationMs, 2'512'500);
    }

    void missingContainerIsAParseError()
    {
        const auto result = SubsonicParser::parseAlbumList(object(R"({"other":{}})"));
        QVERIFY(!result.ok());
        QCOMPARE(int(result.error().kind), int(ApiError::Kind::Parse));
    }

    void album()
    {
        const Album album = SubsonicParser::parseAlbum(object(R"({"id":"al1","name":"Blue","artist":"Aha","artistId":"ar1","year":1999,
            "genre":"Pop","songCount":10,"duration":2400,"coverArt":"al-al1","created":"2026-01-01T00:00:00Z"})"));
        QCOMPARE(album.id, QStringLiteral("al1"));
        QCOMPARE(album.name, QStringLiteral("Blue"));
        QCOMPARE(album.artistName, QStringLiteral("Aha"));
        QCOMPARE(album.year, 1999);
        QCOMPARE(album.durationMs, 2'400'000);
        QCOMPARE(album.coverArtId, QStringLiteral("al-al1"));
        QVERIFY(!album.isStarred());
    }

    void albumNameFallsBackToTitle()
    {
        QCOMPARE(SubsonicParser::parseAlbum(object(R"({"id":"x","title":"T"})")).name, QStringLiteral("T"));
    }

    void numericIdsBecomeText()
    {
        QCOMPARE(SubsonicParser::parseAlbum(object(R"({"id":42})")).id, QStringLiteral("42"));
    }

    void song()
    {
        const Song song = SubsonicParser::parseSong(object(R"({"id":"s1","title":"One","albumId":"al1","album":"Blue","artistId":"ar1","artist":"Aha",
            "track":3,"discNumber":2,"duration":185,"year":1999,"genre":"Pop","suffix":"flac","bitRate":900,"size":123456,"path":"a/b.flac",
            "coverArt":"mf-s1","starred":"2026-02-02T00:00:00Z","userRating":5,"playCount":7,
            "replayGain":{"trackGain":-6.5,"albumGain":-7.0,"trackPeak":0.98,"baseGain":1.5,"fallbackGain":-8.1}})"));
        QCOMPARE(song.id, QStringLiteral("s1"));
        QCOMPARE(song.albumName, QStringLiteral("Blue"));
        QCOMPARE(song.trackNumber, 3);
        QCOMPARE(song.discNumber, 2);
        QCOMPARE(song.durationMs, 185'000);
        QCOMPARE(song.bitRate, 900);
        QCOMPARE(song.size, 123456);
        QVERIFY(song.isStarred());
        QCOMPARE(song.rating, 5);
        QCOMPARE(song.playCount, 7);
        QCOMPARE(song.replayGainTrackGain, -6.5);
        QCOMPARE(song.replayGainAlbumGain, -7.0);
        QCOMPARE(song.replayGainTrackPeak, 0.98);
        QVERIFY(qIsNaN(song.replayGainAlbumPeak));
        QCOMPARE(song.replayGainBaseGain, 1.5);
        QCOMPARE(song.replayGainFallbackGain, -8.1);
    }

    void songWithoutReplayGain()
    {
        const Song song = SubsonicParser::parseSong(object(R"({"id":"s1"})"));
        QVERIFY(qIsNaN(song.replayGainTrackGain));
        QVERIFY(qIsNaN(song.replayGainBaseGain));
        QVERIFY(qIsNaN(song.replayGainFallbackGain));
    }

    void albumDetailHasSongs()
    {
        const auto result = SubsonicParser::parseAlbumDetail(object(R"({"album":{"id":"al1","name":"Blue","song":[{"id":"s1","title":"One"},{"id":"s2","title":"Two"}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().album.id, QStringLiteral("al1"));
        QCOMPARE(result.value().songs.size(), 2);
        QCOMPARE(result.value().songs.at(1).title, QStringLiteral("Two"));
    }

    void genres()
    {
        const auto result = SubsonicParser::parseGenres(object(R"({"genres":{"genre":[{"value":"Pop","songCount":5,"albumCount":2}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().at(0).name, QStringLiteral("Pop"));
        QCOMPARE(result.value().at(0).songCount, 5);
        QCOMPARE(result.value().at(0).albumCount, 2);
    }

    void playlists()
    {
        const auto list = SubsonicParser::parsePlaylists(object(R"({"playlists":{"playlist":[{"id":"p1","name":"Mix","owner":"ann","public":true,"songCount":2,"duration":300,"changed":"2026-03-03T00:00:00Z"}]}})"));
        QVERIFY(list.ok());
        const Playlist &playlist = list.value().at(0);
        QCOMPARE(playlist.owner, QStringLiteral("ann"));
        QVERIFY(playlist.isPublic);
        QCOMPARE(playlist.durationMs, 300'000);

        const auto detail = SubsonicParser::parsePlaylistDetail(object(R"({"playlist":{"id":"p1","name":"Mix","entry":[{"id":"s1"},{"id":"s2"},{"id":"s1"}]}})"));
        QVERIFY(detail.ok());
        QCOMPARE(detail.value().songs.size(), 3);

        const auto created = SubsonicParser::parseCreatePlaylist(object(R"({"playlist":{"id":"p9","name":"New","entry":[{"id":"s1"}]}})"));
        QVERIFY(created.ok());
        QCOMPARE(created.value().playlist.id, QStringLiteral("p9"));
        QCOMPARE(created.value().playlist.name, QStringLiteral("New"));
        QCOMPARE(created.value().songs.size(), 1);

        const auto createdEmptyBody = SubsonicParser::parseCreatePlaylist(object(R"({})"));
        QVERIFY(createdEmptyBody.ok());
        QVERIFY(createdEmptyBody.value().playlist.id.isEmpty());
        QVERIFY(createdEmptyBody.value().songs.isEmpty());
    }

    void starred()
    {
        const auto result = SubsonicParser::parseStarred(object(R"({"starred2":{"artist":[{"id":"ar1"}],"song":[{"id":"s1"},{"id":"s2"}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().artists.size(), 1);
        QCOMPARE(result.value().albums.size(), 0);
        QCOMPARE(result.value().songs.size(), 2);
    }

    void searchResults()
    {
        const auto result = SubsonicParser::parseSearchResults(
            object(R"({"searchResult3":{"artist":[{"id":"ar1"}],"album":[{"id":"al1"},{"id":"al2"}],"song":[{"id":"s1"},{"id":"s2"},{"id":"s3"}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().artists.size(), 1);
        QCOMPARE(result.value().albums.size(), 2);
        QCOMPARE(result.value().songs.size(), 3);
    }

    void searchWithoutMatchesIsEmpty()
    {
        const auto result = SubsonicParser::parseSearchResults(object(R"({"searchResult3":{}})"));
        QVERIFY(result.ok());
        QVERIFY(result.value().artists.isEmpty());
        QVERIFY(result.value().albums.isEmpty());
        QVERIFY(result.value().songs.isEmpty());
        QVERIFY(!SubsonicParser::parseSearchResults(object(R"({})")).ok());
    }

    // The tests of the artist info build the JSON with Qt classes. The text has addresses with two slashes, and the scanner of the
    // build system for the meta objects reads two slashes in a raw string as a comment.
    void parsesArtistInfo()
    {
        const QString biography = QStringLiteral("A band &amp; more. <a href=\"https://www.last.fm/music/Band\" rel=\"nofollow\">Read more on Last.fm</a>");
        QJsonArray similar;
        similar.append(jsonObject({{"id", "ar2"}, {"name", "Two"}, {"coverArt", "ar-ar2"}}));
        similar.append(jsonObject({{"id", "-1"}, {"name", "Not in the library"}}));
        similar.append(jsonObject({{"name", "No id"}}));
        similar.append(jsonObject({{"id", "ar5"}, {"name", "Five"}}));
        QJsonObject content = jsonObject({{"musicBrainzId", "5B11F4CE-A62D-471E-81FC-A69A8278C7DA"},
                                          {"lastFmUrl", "https://www.last.fm/music/Band"},
                                          {"smallImageUrl", "https://image.example.invalid/s.jpg"}});
        content.insert(QStringLiteral("biography"), biography);
        content.insert(QStringLiteral("similarArtist"), similar);
        const auto info = SubsonicParser::parseArtistInfo(withInfo(content));
        QVERIFY(info.ok());
        QCOMPARE(info.value().biography, QStringLiteral("A band & more. Read more on Last.fm"));
        QCOMPARE(info.value().lastFmUrl, QStringLiteral("https://www.last.fm/music/Band"));
        QCOMPARE(info.value().musicBrainzId, QStringLiteral("5b11f4ce-a62d-471e-81fc-a69a8278c7da"));
        QCOMPARE(info.value().musicBrainzUrl(), QStringLiteral("https://musicbrainz.org/artist/5b11f4ce-a62d-471e-81fc-a69a8278c7da"));
        // The artist with the id "-1" and the artist with no id are left out. The rest keep their order.
        QCOMPARE(info.value().similarArtists.size(), 2);
        QCOMPARE(info.value().similarArtists.at(0).id, QStringLiteral("ar2"));
        QCOMPARE(info.value().similarArtists.at(0).coverArtId, QStringLiteral("ar-ar2"));
        QCOMPARE(info.value().similarArtists.at(1).id, QStringLiteral("ar5"));
        QVERIFY(!info.value().isEmpty());
    }

    void artistInfoLeavesOutLinksThatAreNotSafe()
    {
        const auto lastFmOf = [](const char *address) {
            return SubsonicParser::parseArtistInfo(withInfo(jsonObject({{"lastFmUrl", address}}))).value().lastFmUrl;
        };
        QVERIFY(lastFmOf("javascript:void").isEmpty());
        QVERIFY(lastFmOf("file:///etc/passwd").isEmpty());
        QVERIFY(lastFmOf("https://").isEmpty());
        QVERIFY(lastFmOf("not an address").isEmpty());
        QCOMPARE(lastFmOf("http://www.last.fm/music/X"), QStringLiteral("http://www.last.fm/music/X"));

        const auto idOf = [](const char *id) {
            return SubsonicParser::parseArtistInfo(withInfo(jsonObject({{"musicBrainzId", id}}))).value();
        };
        QVERIFY(idOf("../../etc/passwd").musicBrainzId.isEmpty());
        QVERIFY(idOf("../../etc/passwd").musicBrainzUrl().isEmpty());
        QVERIFY(idOf("5b11f4ce-a62d-471e-81fc-a69a8278c7da/extra").musicBrainzId.isEmpty());
        QVERIFY(!idOf("5b11f4ce-a62d-471e-81fc-a69a8278c7da").musicBrainzId.isEmpty());
    }

    void artistInfoOfAServerWithoutExternalSourcesIsEmpty()
    {
        const auto info = SubsonicParser::parseArtistInfo(withInfo(QJsonObject()));
        QVERIFY(info.ok());
        QVERIFY(info.value().isEmpty());
        // An answer without the element is an error.
        QVERIFY(!SubsonicParser::parseArtistInfo(QJsonObject()).ok());
    }

    void parsesSimilarAndRandomSongs()
    {
        const auto similar = SubsonicParser::parseSimilarSongs(object(R"({"similarSongs2":{"song":[{"id":"s1","userRating":4,"playCount":9}]}})"));
        QVERIFY(similar.ok());
        QCOMPARE(similar.value().size(), 1);
        QCOMPARE(similar.value().first().rating, 4);
        QCOMPARE(similar.value().first().playCount, 9);
        // Navidrome answers an empty element when it has nothing similar.
        const auto none = SubsonicParser::parseSimilarSongs(object(R"({"similarSongs2":{}})"));
        QVERIFY(none.ok());
        QVERIFY(none.value().isEmpty());
        QVERIFY(!SubsonicParser::parseSimilarSongs(object(R"({})")).ok());
        const auto random = SubsonicParser::parseRandomSongs(object(R"({"randomSongs":{"song":[{"id":"s1"},{"id":"s2"}]}})"));
        QVERIFY(random.ok());
        QCOMPARE(random.value().size(), 2);
        QVERIFY(!SubsonicParser::parseRandomSongs(object(R"({"similarSongs2":{}})")).ok());
    }

    void parsesOneSong()
    {
        const auto song = SubsonicParser::parseSongResponse(object(R"({"song":{"id":"s1","title":"T","artist":"A"}})"));
        QVERIFY(song.ok());
        QCOMPARE(song.value().id, QStringLiteral("s1"));
        QCOMPARE(song.value().title, QStringLiteral("T"));
        QCOMPARE(song.value().artistName, QStringLiteral("A"));
        QVERIFY(!SubsonicParser::parseSongResponse(object(R"({})")).ok());
    }

    void nativeSong()
    {
        const Song song = NativeParser::parseSong(object(R"({"id":"s1","title":"One","album":"Blue","albumId":"al1","artist":"Aha","artistId":"ar1",
            "trackNumber":4,"discNumber":1,"duration":185.4,"year":1999,"genre":"Pop","suffix":"mp3","bitRate":320,"size":999,"path":"p.mp3",
            "starred":true,"starredAt":"2026-04-04T00:00:00Z","rating":3,"playCount":2,"rgTrackGain":-5.5,"rgAlbumGain":null})"));
        QCOMPARE(song.albumId, QStringLiteral("al1"));
        QCOMPARE(song.trackNumber, 4);
        QCOMPARE(song.durationMs, 185'400);
        QVERIFY(song.isStarred());
        QCOMPARE(song.rating, 3);
        QCOMPARE(song.replayGainTrackGain, -5.5);
        QVERIFY(qIsNaN(song.replayGainAlbumGain));
        QVERIFY(song.coverArtId.isEmpty());
    }

    void nativeSongHasTheUpdateTimeAndTheOpenSubsonicSongHasNone()
    {
        const Song native = NativeParser::parseSong(object(R"({"id":"s1","updatedAt":"2026-05-06T07:08:09.5Z"})"));
        QCOMPARE(native.updatedAt, QStringLiteral("2026-05-06T07:08:09.5Z"));
        QVERIFY(NativeParser::parseSong(object(R"({"id":"s1"})")).updatedAt.isEmpty());
        // The field "created" of an OpenSubsonic song is not the update time of the file.
        const auto song = SubsonicParser::parseSongResponse(object(R"({"song":{"id":"s1","created":"2026-05-06T07:08:09Z"}})"));
        QVERIFY(song.ok());
        QVERIFY(song.value().updatedAt.isEmpty());
    }

    void nativeSongOfTheRealServer()
    {
        // A real record: a fractional duration, and no starredAt, rating, or playCount.
        const Song song = NativeParser::parseSong(object(R"({"id":"s1","title":"One","album":"Blue","albumId":"al1","artist":"Aha","artistId":"ar1",
            "trackNumber":4,"discNumber":1,"duration":185.43999694,"year":1999,"genre":"","suffix":"flac","bitRate":900,"size":999,"path":"p.flac",
            "missing":false})"));
        QCOMPARE(song.durationMs, 185'440);
        QVERIFY(song.genre.isEmpty());
        QVERIFY(song.starredAt.isEmpty());
        QVERIFY(!song.isStarred());
        QCOMPARE(song.rating, 0);
        QCOMPARE(song.playCount, 0);
    }

    void nativeSongWithNullFields()
    {
        const Song song = NativeParser::parseSong(object(R"({"id":"s1","genre":null,"starredAt":null,"rating":null,"playCount":null})"));
        QVERIFY(song.genre.isEmpty());
        QVERIFY(!song.isStarred());
        QCOMPARE(song.rating, 0);
        QCOMPARE(song.playCount, 0);
    }

    void nativeSongNotStarred()
    {
        QVERIFY(!NativeParser::parseSong(object(R"({"id":"s1"})")).isStarred());
    }

    void capabilitiesFromExtensions()
    {
        const auto both = SubsonicParser::parseCapabilities(
            object(R"({"openSubsonicExtensions":[{"name":"songLyrics","versions":[1,2]},{"name":"indexBasedQueue","versions":[1]},{"name":"formPost","versions":[1]}]})"));
        QVERIFY(both.ok());
        QVERIFY(both.value().indexBasedQueue);
        QVERIFY(both.value().formPost);
        QVERIFY(both.value().songLyrics);

        const auto none = SubsonicParser::parseCapabilities(object(R"({"openSubsonicExtensions":[{"name":"songLyrics","versions":[1]}]})"));
        QVERIFY(none.ok());
        QVERIFY(!none.value().indexBasedQueue);
        QVERIFY(!none.value().formPost);

        QVERIFY(!SubsonicParser::parseCapabilities(object(R"({})")).value().formPost);
        QVERIFY(!SubsonicParser::parseCapabilities(object(R"({})")).value().songLyrics);
    }

    void lyricsListWithSyncedAndUnsyncedSets()
    {
        const auto result = SubsonicParser::parseLyricsList(object(R"({"lyricsList":{"structuredLyrics":[
            {"lang":"eng","offset":-100,"synced":true,"line":[{"start":3001,"value":"B"},{"start":0,"value":"A"}]},
            {"lang":"und","synced":false,"line":[{"value":"One"},{"value":""}]}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);
        const StructuredLyrics &synced = result.value().at(0);
        QVERIFY(synced.synced);
        QCOMPARE(synced.offsetMs, -100);
        // A negative offset makes the lines appear later. The lines are sorted.
        const QList<LyricLine> expected{{100, QStringLiteral("A")}, {3'101, QStringLiteral("B")}};
        QCOMPARE(synced.lines, expected);
        const StructuredLyrics &plain = result.value().at(1);
        QVERIFY(!plain.synced);
        const QList<LyricLine> expectedPlain{{0, QStringLiteral("One")}, {0, QString()}};
        QCOMPARE(plain.lines, expectedPlain);
    }

    void lyricsListReadsKindAndHandlesNone()
    {
        const auto result = SubsonicParser::parseLyricsList(object(R"({"lyricsList":{"structuredLyrics":[
            {"kind":"translation","lang":"eng","synced":false,"line":[{"value":"X"}]},
            {"kind":"main","lang":"ko","synced":false,"line":[{"value":"Y"}]}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);
        QCOMPARE(result.value().at(0).kind, QStringLiteral("translation"));
        QCOMPARE(result.value().at(0).lines.constFirst().text, QStringLiteral("X"));
        QCOMPARE(result.value().at(1).kind, QStringLiteral("main"));
        QCOMPARE(result.value().at(1).lines.constFirst().text, QStringLiteral("Y"));

        QVERIFY(SubsonicParser::parseLyricsList(object(R"({"lyricsList":{}})")).value().isEmpty());
        QVERIFY(SubsonicParser::parseLyricsList(object(R"({})")).value().isEmpty());
    }

    void lyricsListPrefersCueLineAndAppliesOffsetAndMissingEnd()
    {
        const auto result = SubsonicParser::parseLyricsList(object(R"({"lyricsList":{"structuredLyrics":[
            {"kind":"main","lang":"eng","offset":500,"synced":true,
             "line":[{"start":1000,"value":"Ignored"}],
             "cueLine":[
                {"start":400,"end":2500,"cue":[
                    {"start":400,"value":"Hello "},
                    {"start":1200,"end":2100,"value":"world"}
                ]},
                {"start":3000,"cue":[
                    {"start":3000,"value":"Next"}
                ]}
             ]},
            {"kind":"main","lang":"eng","synced":true,
             "cueLine":[],
             "line":[{"start":1000,"value":"Fallback"}]}
        ]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);

        const StructuredLyrics &enhanced = result.value().at(0);
        QCOMPARE(enhanced.kind, QStringLiteral("main"));
        QCOMPARE(enhanced.lines.size(), 2);

        const LyricLine &first = enhanced.lines.at(0);
        // 400 - 500 clamps to 0.
        QCOMPARE(first.startMs, 0);
        QCOMPARE(first.text, QStringLiteral("Hello world"));
        QCOMPARE(first.cues.size(), 2);
        // Missing endMs of cue 0 comes from cue 1 startMs (1200 - 500 = 700).
        QCOMPARE(first.cues.at(0), (LyricCue{0, 700, QStringLiteral("Hello ")}));
        QCOMPARE(first.cues.at(1), (LyricCue{700, 1600, QStringLiteral("world")}));

        // Missing endMs of cue without line end stays 0; cue 1 of first line without explicit end uses line end (2500 - 500 = 2000).
        const LyricLine &second = enhanced.lines.at(1);
        QCOMPARE(second.startMs, 2500);
        QCOMPARE(second.text, QStringLiteral("Next"));
        QCOMPARE(second.cues, (QList<LyricCue>{{2500, 0, QStringLiteral("Next")}}));

        const StructuredLyrics &fallback = result.value().at(1);
        QCOMPARE(fallback.lines.size(), 1);
        QCOMPARE(fallback.lines.constFirst().text, QStringLiteral("Fallback"));
        QVERIFY(fallback.lines.constFirst().cues.isEmpty());
    }

    void lyricsListFillsLastCueEndFromLineEnd()
    {
        const auto result = SubsonicParser::parseLyricsList(object(R"({"lyricsList":{"structuredLyrics":[
            {"synced":true,"cueLine":[
                {"start":1000,"end":2400,"cue":[
                    {"start":1000,"value":"One "},
                    {"start":1500,"value":"two"}
                ]}
            ]}
        ]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 1);
        const QList<LyricCue> &cues = result.value().constFirst().lines.constFirst().cues;
        QCOMPARE(cues.size(), 2);
        QCOMPARE(cues.at(0), (LyricCue{1000, 1500, QStringLiteral("One ")}));
        QCOMPARE(cues.at(1), (LyricCue{1500, 2400, QStringLiteral("two")}));
    }

    void oldLyricsReply()
    {
        QCOMPARE(SubsonicParser::parseLyrics(object(R"({"lyrics":{"artist":"A","title":"T","value":"Line 1\nLine 2"}})")).value(), QStringLiteral("Line 1\nLine 2"));
        QVERIFY(SubsonicParser::parseLyrics(object(R"({"lyrics":{}})")).value().isEmpty());
    }

    void playQueueFindsTheCurrentSongById()
    {
        const auto result = SubsonicParser::parsePlayQueue(object(
            R"({"playQueue":{"current":"b","position":12345,"username":"ann","changed":"2026-11-05T01:02:03.4Z","changedBy":"other","entry":[{"id":"a","title":"A","duration":100},{"id":"b","title":"B"},{"id":"c"}]}})"));
        QVERIFY(result.ok());
        const ServerPlayQueue &queue = result.value();
        QCOMPARE(queue.songs.size(), 3);
        QCOMPARE(queue.currentIndex, 1);
        QCOMPARE(queue.positionMs, 12345);
        QCOMPARE(queue.changedBy, QStringLiteral("other"));
        QCOMPARE(queue.changed, QStringLiteral("2026-11-05T01:02:03.4Z"));
        QCOMPARE(queue.songs.first().durationMs, 100000);
    }

    void playQueueWithDuplicateSongsUsesTheFirstMatch()
    {
        const auto result = SubsonicParser::parsePlayQueue(object(R"({"playQueue":{"current":"a","entry":[{"id":"x"},{"id":"a"},{"id":"a"}]}})"));
        QCOMPARE(result.value().currentIndex, 1);
    }

    void playQueueWithUnknownCurrentSongStartsAtTheFirstSong()
    {
        const auto result = SubsonicParser::parsePlayQueue(object(R"({"playQueue":{"current":"gone","entry":[{"id":"x"},{"id":"y"}]}})"));
        QCOMPARE(result.value().currentIndex, 0);
    }

    void emptyPlayQueue()
    {
        // The server sends only the user name when it stores no queue.
        const auto classic = SubsonicParser::parsePlayQueue(object(R"({"playQueue":{"username":"ann"}})"));
        QVERIFY(classic.ok());
        QVERIFY(classic.value().songs.isEmpty());
        QCOMPARE(classic.value().currentIndex, -1);
        QCOMPARE(classic.value().positionMs, 0);
        const auto byIndex = SubsonicParser::parsePlayQueueByIndex(object(R"({"playQueueByIndex":{"username":"ann"}})"));
        QVERIFY(byIndex.ok());
        QCOMPARE(byIndex.value().currentIndex, -1);
    }

    void playQueueByIndexKeepsTheIndexOfDuplicates()
    {
        const auto result = SubsonicParser::parsePlayQueueByIndex(
            object(R"({"playQueueByIndex":{"currentIndex":2,"position":500,"changedBy":"araeplay","entry":[{"id":"a"},{"id":"b"},{"id":"a"}]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().currentIndex, 2);
        QCOMPARE(result.value().positionMs, 500);
        QCOMPARE(result.value().changedBy, QStringLiteral("araeplay"));
    }

    void playQueueByIndexOutsideTheQueueStartsAtTheFirstSong()
    {
        const auto result = SubsonicParser::parsePlayQueueByIndex(object(R"({"playQueueByIndex":{"currentIndex":9,"entry":[{"id":"a"}]}})"));
        QCOMPARE(result.value().currentIndex, 0);
    }

    void playQueueWithoutTheElementIsAParseError()
    {
        QCOMPARE(int(SubsonicParser::parsePlayQueue(object(R"({})")).error().kind), int(ApiError::Kind::Parse));
        QCOMPARE(int(SubsonicParser::parsePlayQueueByIndex(object(R"({"playQueue":{}})")).error().kind), int(ApiError::Kind::Parse));
    }

    void bookmarksParseEntryAndSongFallback()
    {
        const auto result = SubsonicParser::parseBookmarks(object(
            R"({"bookmarks":{"bookmark":[
                {"position":45000,"username":"ann","comment":"Good part","created":"2026-11-19T08:00:00Z","changed":"2026-11-19T09:00:00Z","entry":{"id":"s1","title":"One","duration":180}},
                {"position":12000,"username":"ann","song":{"id":"s2","title":"Two"}}
            ]}})"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);

        const Bookmark &first = result.value().at(0);
        QCOMPARE(first.entry.id, QStringLiteral("s1"));
        QCOMPARE(first.entry.title, QStringLiteral("One"));
        QCOMPARE(first.entry.durationMs, 180'000);
        QCOMPARE(first.positionMs, 45'000);
        QCOMPARE(first.comment, QStringLiteral("Good part"));
        QCOMPARE(first.username, QStringLiteral("ann"));
        QCOMPARE(first.createdAt, QStringLiteral("2026-11-19T08:00:00Z"));
        QCOMPARE(first.changedAt, QStringLiteral("2026-11-19T09:00:00Z"));

        const Bookmark &second = result.value().at(1);
        QCOMPARE(second.entry.id, QStringLiteral("s2"));
        QCOMPARE(second.entry.title, QStringLiteral("Two"));
        QCOMPARE(second.positionMs, 12'000);
        QVERIFY(second.comment.isEmpty());
    }

    void emptyBookmarksAndMissingElement()
    {
        const auto empty = SubsonicParser::parseBookmarks(object(R"({"bookmarks":{}})"));
        QVERIFY(empty.ok());
        QVERIFY(empty.value().isEmpty());

        const auto missing = SubsonicParser::parseBookmarks(object(R"({})"));
        QVERIFY(!missing.ok());
        QCOMPARE(int(missing.error().kind), int(ApiError::Kind::Parse));
    }

    void internetRadioStationsParseFieldsAndHomepageFallback()
    {
        const auto result = SubsonicParser::parseInternetRadioStations(object(
            "{\"internetRadioStations\":{\"internetRadioStation\":["
            "{\"id\":\"r1\",\"name\":\"Station One\",\"streamUrl\":\"https://radio.example/stream\",\"homePageUrl\":\"https://radio.example\",\"coverArt\":\"rc1\"},"
            "{\"id\":\"r2\",\"name\":\"Station Two\",\"streamUrl\":\"http://radio2.example:8000/live\",\"homepageUrl\":\"http://radio2.example\"}"
            "]}}"));
        QVERIFY(result.ok());
        QCOMPARE(result.value().size(), 2);

        const InternetRadioStation &first = result.value().at(0);
        QCOMPARE(first.id, QStringLiteral("r1"));
        QCOMPARE(first.name, QStringLiteral("Station One"));
        QCOMPARE(first.streamUrl, QStringLiteral("https://radio.example/stream"));
        QCOMPARE(first.homePageUrl, QStringLiteral("https://radio.example"));
        QCOMPARE(first.coverArtId, QStringLiteral("rc1"));

        const InternetRadioStation &second = result.value().at(1);
        QCOMPARE(second.id, QStringLiteral("r2"));
        QCOMPARE(second.name, QStringLiteral("Station Two"));
        QCOMPARE(second.streamUrl, QStringLiteral("http://radio2.example:8000/live"));
        QCOMPARE(second.homePageUrl, QStringLiteral("http://radio2.example"));
        QVERIFY(second.coverArtId.isEmpty());

        const auto empty = SubsonicParser::parseInternetRadioStations(object(R"({"internetRadioStations":{}})"));
        QVERIFY(empty.ok());
        QVERIFY(empty.value().isEmpty());

        const auto missing = SubsonicParser::parseInternetRadioStations(object(R"({})"));
        QVERIFY(!missing.ok());
        QCOMPARE(int(missing.error().kind), int(ApiError::Kind::Parse));
    }

    void radioSongFlagAndCoverArtKey()
    {
        Song librarySong;
        librarySong.id = QStringLiteral("s1");
        QVERIFY(!librarySong.isRadio());
        QCOMPARE(librarySong.coverArtKey(), QStringLiteral("s1"));

        Song radioSong;
        radioSong.id = QStringLiteral("r1");
        radioSong.streamUrl = QStringLiteral("https://radio.example/stream");
        QVERIFY(radioSong.isRadio());
        QVERIFY(radioSong.coverArtKey().isEmpty());
        radioSong.coverArtId = QStringLiteral("rc1");
        QCOMPARE(radioSong.coverArtKey(), QStringLiteral("rc1"));
    }
};

QTEST_APPLESS_MAIN(TestSubsonicParser)
#include "tst_subsonicparser.moc"
