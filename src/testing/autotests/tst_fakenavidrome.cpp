// SPDX-License-Identifier: GPL-3.0-or-later
// These tests check that the fake server answers like the real server that it copies.
#include "testing/subsonicauth.h"
#include "testing/fakenavidrome.h"

#include <QEventLoop>
#include <QJsonArray>
#include <QJsonDocument>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QTest>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
struct Answer {
    int status = 0;
    QNetworkReply::NetworkError error = QNetworkReply::NoError;
    QByteArray body;
    QString contentType;
    QList<QPair<QByteArray, QByteArray>> headers;

    QByteArray header(const QByteArray &name) const
    {
        for (const auto &header : headers) {
            if (header.first.toLower() == name.toLower()) {
                return header.second;
            }
        }
        return {};
    }
    QJsonObject json() const
    {
        return QJsonDocument::fromJson(body).object();
    }
    /// The content of "subsonic-response".
    QJsonObject subsonic() const
    {
        return json().value(QStringLiteral("subsonic-response")).toObject();
    }
};
} // namespace

class TestFakeNavidrome : public QObject
{
    Q_OBJECT

private:
    QNetworkAccessManager m_manager;

    Answer fetch(const QUrl &url, const QByteArray &authorization = {}, const QByteArray &postBody = {}, const QList<QPair<QByteArray, QByteArray>> &headers = {})
    {
        QNetworkRequest request(url);
        for (const auto &header : headers) {
            request.setRawHeader(header.first, header.second);
        }
        if (!authorization.isEmpty()) {
            request.setRawHeader("X-ND-Authorization", authorization);
        }
        QNetworkReply *reply = nullptr;
        if (postBody.isEmpty()) {
            reply = m_manager.get(request);
        } else {
            request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/json"));
            reply = m_manager.post(request, postBody);
        }
        QEventLoop loop;
        connect(reply, &QNetworkReply::finished, &loop, &QEventLoop::quit);
        loop.exec();
        Answer answer;
        answer.status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        answer.error = reply->error();
        answer.body = reply->readAll();
        answer.contentType = reply->header(QNetworkRequest::ContentTypeHeader).toString();
        answer.headers = reply->rawHeaderPairs();
        reply->deleteLater();
        return answer;
    }

    QUrl restUrl(const FakeNavidrome &server, const QString &endpoint, const QList<QPair<QString, QString>> &parameters = {}, bool json = true) const
    {
        const QString salt = QStringLiteral("abc123");
        QUrlQuery query;
        query.addQueryItem(QStringLiteral("u"), server.user);
        query.addQueryItem(QStringLiteral("s"), salt);
        query.addQueryItem(QStringLiteral("t"), SubsonicAuth::makeToken(server.password, salt));
        query.addQueryItem(QStringLiteral("v"), QStringLiteral("1.16.1"));
        query.addQueryItem(QStringLiteral("c"), QStringLiteral("test"));
        if (json) {
            query.addQueryItem(QStringLiteral("f"), QStringLiteral("json"));
        }
        for (const auto &parameter : parameters) {
            query.addQueryItem(parameter.first, parameter.second);
        }
        QUrl url(server.url().toString() + QStringLiteral("/rest/") + endpoint);
        url.setQuery(query);
        return url;
    }

    QByteArray login(const FakeNavidrome &server, Answer *loginAnswer = nullptr)
    {
        const QByteArray body = QJsonDocument(QJsonObject{{QStringLiteral("username"), server.user}, {QStringLiteral("password"), server.password}}).toJson(QJsonDocument::Compact);
        const Answer answer = fetch(QUrl(server.url().toString() + QStringLiteral("/auth/login")), {}, body);
        if (loginAnswer) {
            *loginAnswer = answer;
        }
        return answer.json().value(QStringLiteral("token")).toString().toUtf8();
    }

    QUrl nativeUrl(const FakeNavidrome &server, const QString &query) const
    {
        return QUrl(server.url().toString() + QStringLiteral("/api/song?") + query);
    }

private Q_SLOTS:
    void loginAnswerHasTheFieldsOfTheRealServer()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        Answer answer;
        QVERIFY(!login(server, &answer).isEmpty());
        const QJsonObject object = answer.json();
        for (const QString &key : {QStringLiteral("id"), QStringLiteral("isAdmin"), QStringLiteral("name"), QStringLiteral("subsonicSalt"), QStringLiteral("subsonicToken"), QStringLiteral("token")}) {
            QVERIFY2(object.contains(key), qPrintable(key));
        }
        QVERIFY(object.value(QStringLiteral("isAdmin")).isBool());
    }

    void everyAnswerCarriesTheTokenWithoutPrefix()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        const QByteArray token = login(server);

        const Answer native = fetch(nativeUrl(server, QStringLiteral("_start=0&_end=1")), "Bearer " + token);
        QCOMPARE(native.status, 200);
        QCOMPARE(native.header("x-nd-authorization"), token);

        const Answer rest = fetch(restUrl(server, QStringLiteral("ping")));
        QCOMPARE(rest.header("x-nd-authorization"), token);
    }

    void missingRowsAreListedOnlyWithoutTheFilter()
    {
        FakeNavidrome server(2, 2, 3);
        server.missingSongs = 5;
        QVERIFY(server.start());
        const QByteArray token = login(server);

        const Answer all = fetch(nativeUrl(server, QStringLiteral("_start=0&_end=100&_sort=id&_order=ASC")), "Bearer " + token);
        QCOMPARE(all.header("x-total-count"), QByteArray("17"));
        int missing = 0;
        const QJsonArray items = QJsonDocument::fromJson(all.body).array();
        for (const QJsonValue &item : items) {
            missing += item.toObject().value(QStringLiteral("missing")).toBool() ? 1 : 0;
        }
        QCOMPARE(missing, 5);

        const Answer filtered = fetch(nativeUrl(server, QStringLiteral("_start=0&_end=100&_sort=id&_order=ASC&missing=false")), "Bearer " + token);
        QCOMPARE(filtered.header("x-total-count"), QByteArray("12"));
        QCOMPARE(QJsonDocument::fromJson(filtered.body).array().size(), 12);
    }

    void nativeListIgnoresOrderAndUnknownSort()
    {
        FakeNavidrome server(2, 2, 3);
        QVERIFY(server.start());
        const QByteArray token = login(server);
        const QByteArray ascending = fetch(nativeUrl(server, QStringLiteral("_start=0&_end=100&_sort=id&_order=ASC")), "Bearer " + token).body;
        QCOMPARE(fetch(nativeUrl(server, QStringLiteral("_start=0&_end=100&_sort=id&_order=DESC")), "Bearer " + token).body, ascending);
        QCOMPARE(fetch(nativeUrl(server, QStringLiteral("_start=0&_end=100&_sort=nothing&_order=DESC")), "Bearer " + token).body, ascending);
    }

    void nativeOffsetOf99999WithSortByIdFails()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        const QByteArray token = login(server);
        const Answer answer = fetch(nativeUrl(server, QStringLiteral("_start=99999&_end=100999&_sort=id&_order=ASC")), "Bearer " + token);
        QCOMPARE(answer.status, 500);
        QVERIFY(answer.body.contains("ambiguous column name: id"));
    }

    void nativeSongsHaveFractionalDurationAndNoStarFields()
    {
        FakeNavidrome server(1, 1, 1);
        server.starredIds.clear(); // The server leaves out the user state that is empty.
        QVERIFY(server.start());
        const QByteArray token = login(server);
        const QJsonObject song = QJsonDocument::fromJson(fetch(nativeUrl(server, QStringLiteral("_start=0&_end=1")), "Bearer " + token).body).array().first().toObject();
        QVERIFY(song.value(QStringLiteral("duration")).toDouble() != qFloor(song.value(QStringLiteral("duration")).toDouble()));
        QVERIFY(!song.contains(QStringLiteral("starredAt")));
        QVERIFY(!song.contains(QStringLiteral("rating")));
        QVERIFY(!song.contains(QStringLiteral("playCount")));
    }

    void albumPagesAreCappedAtFiveHundred()
    {
        FakeNavidrome server(26, 20, 1);
        QVERIFY(server.start());
        const QJsonObject list = fetch(restUrl(server, QStringLiteral("getAlbumList2"), {{QStringLiteral("type"), QStringLiteral("alphabeticalByName")}, {QStringLiteral("size"), QStringLiteral("1000")}}))
                                     .subsonic()
                                     .value(QStringLiteral("albumList2"))
                                     .toObject();
        QCOMPARE(list.value(QStringLiteral("album")).toArray().size(), 500);
    }

    void searchMatchesWithoutCaseAndPages()
    {
        FakeNavidrome server(3, 2, 2);
        QVERIFY(server.start());
        const auto search = [&](const QString &query, const QList<QPair<QString, QString>> &extra = {}) {
            QList<QPair<QString, QString>> parameters{{QStringLiteral("query"), query}};
            parameters.append(extra);
            return fetch(restUrl(server, QStringLiteral("search3"), parameters)).subsonic().value(QStringLiteral("searchResult3")).toObject();
        };

        const QJsonObject artist = search(QStringLiteral("artist 0001"));
        QCOMPARE(artist.value(QStringLiteral("artist")).toArray().size(), 1);
        QVERIFY(!artist.contains(QStringLiteral("album")));
        QVERIFY(!artist.contains(QStringLiteral("song")));

        const QJsonObject song = search(QStringLiteral("SONG 0002-1"));
        QVERIFY(!song.contains(QStringLiteral("artist")));
        QCOMPARE(song.value(QStringLiteral("song")).toArray().size(), 2);

        QCOMPARE(search(QStringLiteral("nothing like this")), QJsonObject());

        // An empty query matches everything. The counts and the offsets page each kind.
        const QJsonObject all = search(QString());
        QCOMPARE(all.value(QStringLiteral("artist")).toArray().size(), 3);
        QCOMPARE(all.value(QStringLiteral("song")).toArray().size(), 12);
        const QJsonObject page = search(QString(), {{QStringLiteral("songCount"), QStringLiteral("5")}, {QStringLiteral("songOffset"), QStringLiteral("10")}, {QStringLiteral("artistCount"), QStringLiteral("1")}});
        QCOMPARE(page.value(QStringLiteral("song")).toArray().size(), 2);
        QCOMPARE(page.value(QStringLiteral("artist")).toArray().size(), 1);
    }

    void emptyListsHaveNoKeys()
    {
        FakeNavidrome server(1, 2, 1);
        server.emptyStarred = true;
        QVERIFY(server.start());
        const QJsonObject page = fetch(restUrl(server, QStringLiteral("getAlbumList2"), {{QStringLiteral("type"), QStringLiteral("alphabeticalByName")}, {QStringLiteral("size"), QStringLiteral("500")}, {QStringLiteral("offset"), QStringLiteral("2")}}))
                                     .subsonic();
        QCOMPARE(page.value(QStringLiteral("albumList2")).toObject(), QJsonObject());

        QCOMPARE(fetch(restUrl(server, QStringLiteral("getStarred2"))).subsonic().value(QStringLiteral("starred2")).toObject(), QJsonObject());
        QCOMPARE(fetch(restUrl(server, QStringLiteral("getLyricsBySongId"), {{QStringLiteral("id"), QStringLiteral("s0-0-0")}})).subsonic().value(QStringLiteral("lyricsList")).toObject(), QJsonObject());

        const QJsonObject playlist = fetch(restUrl(server, QStringLiteral("getPlaylist"), {{QStringLiteral("id"), QStringLiteral("p2")}})).subsonic().value(QStringLiteral("playlist")).toObject();
        QVERIFY(!playlist.contains(QStringLiteral("entry")));
    }

    void genresCanDifferInCaseAndBeMissing()
    {
        FakeNavidrome server(1, 4, 1);
        server.messyGenres = true;
        server.extraGenres = 300;
        QVERIFY(server.start());
        const QJsonArray albums = fetch(restUrl(server, QStringLiteral("getAlbumList2"), {{QStringLiteral("type"), QStringLiteral("alphabeticalByName")}, {QStringLiteral("size"), QStringLiteral("10")}}))
                                      .subsonic()
                                      .value(QStringLiteral("albumList2"))
                                      .toObject()
                                      .value(QStringLiteral("album"))
                                      .toArray();
        QCOMPARE(albums.size(), 4);
        QStringList genres;
        for (const QJsonValue &album : albums) {
            QVERIFY(album.toObject().contains(QStringLiteral("genre")) || album.toObject().value(QStringLiteral("id")).toString() == QStringLiteral("al0-3"));
            genres.append(album.toObject().value(QStringLiteral("genre")).toString());
        }
        QCOMPARE(genres, (QStringList{QStringLiteral("Rock"), QStringLiteral("pop"), QStringLiteral("rock"), QString()}));

        const QJsonObject lastAlbum = fetch(restUrl(server, QStringLiteral("getAlbum"), {{QStringLiteral("id"), QStringLiteral("al0-3")}})).subsonic().value(QStringLiteral("album")).toObject();
        QCOMPARE(lastAlbum.value(QStringLiteral("song")).toArray().first().toObject().value(QStringLiteral("genre")).toString(), QString());

        const QJsonArray list = fetch(restUrl(server, QStringLiteral("getGenres"))).subsonic().value(QStringLiteral("genres")).toObject().value(QStringLiteral("genre")).toArray();
        QCOMPARE(list.size(), 302);
    }

    void coverArtErrorsAreAnswersWithStatus200()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());

        const Answer json = fetch(restUrl(server, QStringLiteral("getCoverArt"), {{QStringLiteral("id"), QStringLiteral("none-1")}}));
        QCOMPARE(json.status, 200);
        QVERIFY(json.contentType.startsWith(QLatin1String("application/json")));
        QCOMPARE(json.subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("failed"));
        QCOMPARE(json.subsonic().value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);

        const Answer xml = fetch(restUrl(server, QStringLiteral("getCoverArt"), {{QStringLiteral("id"), QStringLiteral("none-1")}}, false));
        QCOMPARE(xml.status, 200);
        QVERIFY(xml.contentType.contains(QLatin1String("xml")));
        QVERIFY(xml.body.contains("status=\"failed\""));
        QVERIFY(xml.body.contains("code=\"70\""));
    }

    void metadataHasTheFieldsOfTheRealServer()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());

        const QJsonObject scan = fetch(restUrl(server, QStringLiteral("getScanStatus"))).subsonic().value(QStringLiteral("scanStatus")).toObject();
        QCOMPARE(scan.value(QStringLiteral("lastScan")).toString(), server.lastScan);
        QVERIFY(server.lastScan.contains(QLatin1Char('.')));
        QVERIFY(scan.contains(QStringLiteral("folderCount")));
        QVERIFY(scan.contains(QStringLiteral("scanType")));

        const QJsonObject artists = fetch(restUrl(server, QStringLiteral("getArtists"))).subsonic().value(QStringLiteral("artists")).toObject();
        QVERIFY(artists.contains(QStringLiteral("ignoredArticles")));
        const QJsonObject artist = artists.value(QStringLiteral("index")).toArray().first().toObject().value(QStringLiteral("artist")).toArray().first().toObject();
        for (const QString &key : {QStringLiteral("sortName"), QStringLiteral("lastModified"), QStringLiteral("artistImageUrl")}) {
            QVERIFY2(artist.contains(key), qPrintable(key));
        }

        const QJsonObject playlist = fetch(restUrl(server, QStringLiteral("getPlaylists"))).subsonic().value(QStringLiteral("playlists")).toObject().value(QStringLiteral("playlist")).toArray().first().toObject();
        for (const QString &key : {QStringLiteral("changed"), QStringLiteral("created"), QStringLiteral("coverArt")}) {
            QVERIFY2(playlist.contains(key), qPrintable(key));
        }

        const Answer extensions = fetch(restUrl(server, QStringLiteral("getOpenSubsonicExtensions")));
        QCOMPARE(extensions.subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("ok"));
        QVERIFY(!extensions.subsonic().value(QStringLiteral("openSubsonicExtensions")).toArray().isEmpty());
    }

    void playQueueRoundTrip()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());

        const auto url = [&server](const QString &endpoint, const QString &extra) {
            const QString salt = QStringLiteral("fakesalt");
            QUrl url = server.url();
            url.setPath(QStringLiteral("/rest/") + endpoint);
            url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&v=1.16.1&c=testclient&f=json%3").arg(salt, SubsonicAuth::makeToken(server.password, salt), extra));
            return url;
        };

        // An empty queue has only the user name.
        const QJsonObject empty = fetch(url(QStringLiteral("getPlayQueueByIndex"), {})).subsonic().value(QStringLiteral("playQueueByIndex")).toObject();
        QCOMPARE(empty.value(QStringLiteral("username")).toString(), QStringLiteral("ann"));
        QVERIFY(!empty.contains(QStringLiteral("entry")));

        const Answer saved = fetch(url(QStringLiteral("savePlayQueueByIndex"), QStringLiteral("&id=s0-0-2&id=s0-0-1&id=s0-0-2&currentIndex=2&position=1500")));
        QCOMPARE(saved.subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("ok"));
        QCOMPARE(server.playQueueSaves, 1);
        QCOMPARE(server.playQueue.changedBy, QStringLiteral("testclient"));

        const QJsonObject byIndex = fetch(url(QStringLiteral("getPlayQueueByIndex"), {})).subsonic().value(QStringLiteral("playQueueByIndex")).toObject();
        QCOMPARE(byIndex.value(QStringLiteral("currentIndex")).toInt(), 2);
        QCOMPARE(byIndex.value(QStringLiteral("position")).toInteger(), 1500);
        QCOMPARE(byIndex.value(QStringLiteral("entry")).toArray().size(), 3);
        QCOMPARE(byIndex.value(QStringLiteral("changedBy")).toString(), QStringLiteral("testclient"));

        // The older call finds the first entry with the id of the current song.
        const QJsonObject classic = fetch(url(QStringLiteral("getPlayQueue"), {})).subsonic().value(QStringLiteral("playQueue")).toObject();
        QCOMPARE(classic.value(QStringLiteral("current")).toString(), QStringLiteral("s0-0-2"));
    }

    void playQueueSaveByIndexChecksTheIndex()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        const QString salt = QStringLiteral("fakesalt");
        QUrl url = server.url();
        url.setPath(QStringLiteral("/rest/savePlayQueueByIndex"));
        url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&f=json&id=s0-0-0&currentIndex=5").arg(salt, SubsonicAuth::makeToken(server.password, salt)));
        QCOMPARE(fetch(url).subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("failed"));
        QCOMPARE(server.playQueueSaves, 0);
    }

    void byIndexEndpointsAreUnknownWithoutTheExtension()
    {
        FakeNavidrome server(1, 1, 1);
        server.indexBasedQueue = false;
        QVERIFY(server.start());
        const QString salt = QStringLiteral("fakesalt");
        QUrl url = server.url();
        url.setPath(QStringLiteral("/rest/getPlayQueueByIndex"));
        url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&f=json").arg(salt, SubsonicAuth::makeToken(server.password, salt)));
        QCOMPARE(fetch(url).subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("failed"));
    }

    void annotationEndpointsChangeTheStateOfTheUser()
    {
        FakeNavidrome server(2, 2, 3);
        QVERIFY(server.start());
        const QString salt = QStringLiteral("fakesalt");
        const auto call = [&](const QString &endpoint, const QString &arguments) {
            QUrl url = server.url();
            url.setPath(QStringLiteral("/rest/") + endpoint);
            url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&f=json&%3").arg(salt, SubsonicAuth::makeToken(server.password, salt), arguments));
            return fetch(url).subsonic().value(QStringLiteral("status")).toString();
        };
        QCOMPARE(call(QStringLiteral("scrobble"), QStringLiteral("id=s1-0-2&time=1234&submission=false")), QStringLiteral("ok"));
        QCOMPARE(call(QStringLiteral("scrobble"), QStringLiteral("id=s1-0-2&time=5678")), QStringLiteral("ok"));
        QCOMPARE(server.scrobbles.size(), 2);
        QVERIFY(!server.scrobbles.at(0).submission);
        QCOMPARE(server.scrobbles.at(0).playedAtMs, qint64(1234));
        QVERIFY(server.scrobbles.at(1).submission);
        // Only a submission is a play.
        QCOMPARE(server.playCounts.value(QStringLiteral("s1-0-2")), qint64(1));
        QCOMPARE(call(QStringLiteral("scrobble"), QStringLiteral("id=s9-9-9")), QStringLiteral("failed"));

        QCOMPARE(call(QStringLiteral("star"), QStringLiteral("id=s1-0-2&albumId=al1-1&artistId=ar1")), QStringLiteral("ok"));
        QVERIFY(server.starredIds.contains(QStringLiteral("s1-0-2")));
        QVERIFY(server.starredIds.contains(QStringLiteral("al1-1")));
        QVERIFY(server.starredIds.contains(QStringLiteral("ar1")));
        QCOMPARE(call(QStringLiteral("unstar"), QStringLiteral("albumId=al1-1")), QStringLiteral("ok"));
        QVERIFY(!server.starredIds.contains(QStringLiteral("al1-1")));
        QCOMPARE(call(QStringLiteral("star"), QStringLiteral("id=nothing")), QStringLiteral("failed"));

        QCOMPARE(call(QStringLiteral("setRating"), QStringLiteral("id=s1-0-2&rating=4")), QStringLiteral("ok"));
        QCOMPARE(server.ratings.value(QStringLiteral("s1-0-2")), 4);
        QCOMPARE(call(QStringLiteral("setRating"), QStringLiteral("id=s1-0-2&rating=6")), QStringLiteral("failed"));
        QCOMPARE(server.ratings.value(QStringLiteral("s1-0-2")), 4);

        // The state shows in the list of starred items and in the song.
        QUrl url = server.url();
        url.setPath(QStringLiteral("/rest/getStarred2"));
        url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&f=json").arg(salt, SubsonicAuth::makeToken(server.password, salt)));
        const QJsonObject starred = fetch(url).subsonic().value(QStringLiteral("starred2")).toObject();
        QCOMPARE(starred.value(QStringLiteral("artist")).toArray().size(), 1);
        QCOMPARE(starred.value(QStringLiteral("album")).toArray().size(), 1); // al0-0 from the start
        bool found = false;
        for (const QJsonValue &value : starred.value(QStringLiteral("song")).toArray()) {
            if (value.toObject().value(QStringLiteral("id")).toString() == QLatin1String("s1-0-2")) {
                found = true;
                QCOMPARE(value.toObject().value(QStringLiteral("userRating")).toInt(), 4);
                QCOMPARE(value.toObject().value(QStringLiteral("playCount")).toInt(), 1);
            }
        }
        QVERIFY(found);
    }

    void offlineAnswersWithServiceUnavailable()
    {
        FakeNavidrome server(1, 1, 1);
        server.offline = true;
        QVERIFY(server.start());
        const QString salt = QStringLiteral("fakesalt");
        QUrl url = server.url();
        url.setPath(QStringLiteral("/rest/ping"));
        url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&f=json").arg(salt, SubsonicAuth::makeToken(server.password, salt)));
        QCOMPARE(fetch(url).status, 503);
    }

    void streamAnswersWithTheConfiguredBody()
    {
        FakeNavidrome server(1, 1, 1);
        server.streamData = "RIFFdata";
        QVERIFY(server.start());
        const QString salt = QStringLiteral("fakesalt");
        QUrl url = server.url();
        url.setPath(QStringLiteral("/rest/stream"));
        url.setQuery(QStringLiteral("u=ann&s=%1&t=%2&id=s0-0-0&format=raw").arg(salt, SubsonicAuth::makeToken(server.password, salt)));
        const Answer answer = fetch(url);
        QCOMPARE(answer.body, QByteArray("RIFFdata"));
        QCOMPARE(answer.contentType, QStringLiteral("audio/wav"));
    }

    void songFilesAreServedWithRangesLikeTheServer()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        const QByteArray file = server.fileOf(QStringLiteral("s0-0-1"));
        const auto url = [&server, this]() {
            return restUrl(server, QStringLiteral("stream"), {{QStringLiteral("id"), QStringLiteral("s0-0-1")}, {QStringLiteral("format"), QStringLiteral("raw")}});
        };

        const Answer whole = fetch(url());
        QCOMPARE(whole.status, 200);
        QCOMPARE(whole.body, file);
        QCOMPARE(whole.header("Accept-Ranges"), QByteArray("bytes"));
        QCOMPARE(whole.header("Last-Modified"), QByteArray("Thu, 01 Oct 2026 08:00:00 GMT"));

        const Answer part = fetch(url(), {}, {}, {{"Range", "bytes=100-"}});
        QCOMPARE(part.status, 206);
        QCOMPARE(part.body, file.mid(100));
        QCOMPARE(part.header("Content-Range"), "bytes 100-" + QByteArray::number(file.size() - 1) + '/' + QByteArray::number(file.size()));

        // A date that is not the date of the file: the server sends the whole file.
        const Answer changed = fetch(url(), {}, {}, {{"Range", "bytes=100-"}, {"If-Range", "Thu, 01 Oct 2026 07:00:00 GMT"}});
        QCOMPARE(changed.status, 200);
        QCOMPARE(changed.body, file);
        const Answer same = fetch(url(), {}, {}, {{"Range", "bytes=100-"}, {"If-Range", "Thu, 01 Oct 2026 08:00:00 GMT"}});
        QCOMPARE(same.status, 206);

        QCOMPARE(fetch(url(), {}, {}, {{"Range", "bytes=999999-"}}).status, 416);
        server.rangeSupported = false;
        const Answer refused = fetch(url(), {}, {}, {{"Range", "bytes=100-"}});
        QCOMPARE(refused.status, 200);
        QCOMPARE(refused.header("Accept-Ranges"), QByteArray("none"));
        QCOMPARE(server.streamCalls.size(), 6);
        QCOMPARE(server.streamCalls.at(1).range, QStringLiteral("bytes=100-"));
    }

    void transcodeHasNoLengthUnlessTheClientAsksForTheEstimate()
    {
        FakeNavidrome server(1, 1, 2);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        const QString id = QStringLiteral("s0-0-0");
        const auto url = [&](bool estimate, int bitRate) {
            QList<QPair<QString, QString>> parameters{{QStringLiteral("id"), id}, {QStringLiteral("maxBitRate"), QString::number(bitRate)}, {QStringLiteral("format"), QStringLiteral("mp3")}};
            if (estimate) {
                parameters.append({QStringLiteral("estimateContentLength"), QStringLiteral("true")});
            }
            return restUrl(server, QStringLiteral("stream"), parameters);
        };
        const Answer plain = fetch(url(false, 320));
        QCOMPARE(plain.status, 200);
        QCOMPARE(plain.body, FakeNavidrome::transcodeOf(server.fileOf(id), 320));
        QVERIFY(plain.header("Content-Length").isEmpty());
        QCOMPARE(plain.header("Accept-Ranges"), QByteArray("none"));
        QCOMPARE(plain.contentType, QStringLiteral("audio/mpeg"));

        const Answer estimated = fetch(url(true, 64));
        QCOMPARE(estimated.header("Content-Length"), QByteArray::number(estimated.body.size()));
        QVERIFY(estimated.body.size() < plain.body.size());
        QVERIFY(server.streamCalls.last().estimateContentLength);

        server.transcodeSeekable = true;
        QCOMPARE(fetch(url(false, 64), {}, {}, {{"Range", "bytes=5-"}}).status, 206);
    }

    void streamFailuresAndCutsAreSimulated()
    {
        FakeNavidrome server(1, 1, 3);
        server.serveSongFiles = true;
        QVERIFY(server.start());
        const auto url = [&](const QString &id, bool transcode) {
            QList<QPair<QString, QString>> parameters{{QStringLiteral("id"), id}};
            parameters.append(transcode ? QPair<QString, QString>{QStringLiteral("maxBitRate"), QStringLiteral("128")} : QPair<QString, QString>{QStringLiteral("format"), QStringLiteral("raw")});
            return restUrl(server, QStringLiteral("stream"), parameters);
        };

        server.errorBodySongs.insert(QStringLiteral("s0-0-0"));
        const Answer errorBody = fetch(url(QStringLiteral("s0-0-0"), false));
        QCOMPARE(errorBody.status, 200);
        QVERIFY(errorBody.contentType.startsWith(QLatin1String("application/json")));
        QCOMPARE(errorBody.subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("failed"));

        server.failNextStreams = 1;
        QCOMPARE(fetch(url(QStringLiteral("s0-0-1"), false)).status, 500);
        QCOMPARE(fetch(url(QStringLiteral("s0-0-1"), false)).status, 200);
        server.failingSongs.insert(QStringLiteral("s0-0-1"));
        QCOMPARE(fetch(url(QStringLiteral("s0-0-1"), false)).status, 500);

        // A raw transfer that stops: the length is the one of the whole file, and the body is shorter.
        server.streamCuts.insert(QStringLiteral("s0-0-2"), {1000, true});
        const Answer cut = fetch(url(QStringLiteral("s0-0-2"), false));
        QVERIFY(cut.error != QNetworkReply::NoError);
        QVERIFY(cut.body.size() < server.fileOf(QStringLiteral("s0-0-2")).size());
        // The cut was for one request only.
        QCOMPARE(fetch(url(QStringLiteral("s0-0-2"), false)).body, server.fileOf(QStringLiteral("s0-0-2")));

        // A transcode without a length that stops has no end chunk.
        server.streamCuts.insert(QStringLiteral("s0-0-2"), {1000, false});
        QVERIFY(fetch(url(QStringLiteral("s0-0-2"), true)).error != QNetworkReply::NoError);
        QVERIFY(fetch(url(QStringLiteral("s0-0-2"), true)).error != QNetworkReply::NoError);

        // A song that the server does not have: the error document with the status 200.
        server.removedSongs.insert(QStringLiteral("s0-0-2"));
        const Answer gone = fetch(url(QStringLiteral("s0-0-2"), false));
        QCOMPARE(gone.status, 200);
        QCOMPARE(gone.subsonic().value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);
    }

    void libraryChangesOfTheServerShowInTheAnswers()
    {
        FakeNavidrome server(1, 1, 3);
        QVERIFY(server.start());
        const auto albumSongs = [&]() {
            QStringList ids;
            const QJsonArray songs = fetch(restUrl(server, QStringLiteral("getAlbum"), {{QStringLiteral("id"), QStringLiteral("al0-0")}}))
                                         .subsonic()
                                         .value(QStringLiteral("album"))
                                         .toObject()
                                         .value(QStringLiteral("song"))
                                         .toArray();
            for (const QJsonValue &song : songs) {
                ids.append(song.toObject().value(QStringLiteral("id")).toString());
            }
            return ids;
        };
        QCOMPARE(albumSongs(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-2")}));
        server.setAlbumSongCount(0, 0, 4);
        server.removedSongs.insert(QStringLiteral("s0-0-1"));
        QCOMPARE(albumSongs(), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-2"), QStringLiteral("s0-0-3")}));
        QCOMPARE(fetch(restUrl(server, QStringLiteral("getSong"), {{QStringLiteral("id"), QStringLiteral("s0-0-1")}})).subsonic().value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);
        QCOMPARE(fetch(restUrl(server, QStringLiteral("getSong"), {{QStringLiteral("id"), QStringLiteral("s0-0-3")}})).subsonic().value(QStringLiteral("status")).toString(), QStringLiteral("ok"));

        server.songSizes.insert(QStringLiteral("s0-0-0"), 1234);
        server.songSuffixes.insert(QStringLiteral("s0-0-0"), QStringLiteral("mp3"));
        const QJsonObject song = fetch(restUrl(server, QStringLiteral("getSong"), {{QStringLiteral("id"), QStringLiteral("s0-0-0")}})).subsonic().value(QStringLiteral("song")).toObject();
        QCOMPARE(song.value(QStringLiteral("size")).toInt(), 1234);
        QCOMPARE(song.value(QStringLiteral("suffix")).toString(), QStringLiteral("mp3"));

        QVERIFY(!server.playlists().isEmpty());
        server.removePlaylist(QStringLiteral("p1"));
        QCOMPARE(fetch(restUrl(server, QStringLiteral("getPlaylist"), {{QStringLiteral("id"), QStringLiteral("p1")}})).subsonic().value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);

        // After stop() the address refuses connections.
        server.http().stop();
        QVERIFY(fetch(restUrl(server, QStringLiteral("ping"))).error != QNetworkReply::NoError);
    }

    void playlistCrudOperations()
    {
        FakeNavidrome server(1, 1, 4);
        QVERIFY(server.start());
        server.addPlaylist(QStringLiteral("shared1"), QStringLiteral("Friend Mix"), QStringLiteral("bob"), true, {QStringLiteral("s0-0-2")});

        const QJsonArray initial = fetch(restUrl(server, QStringLiteral("getPlaylists")))
                                       .subsonic()
                                       .value(QStringLiteral("playlists"))
                                       .toObject()
                                       .value(QStringLiteral("playlist"))
                                       .toArray();
        QCOMPARE(initial.size(), 3);
        QCOMPARE(initial.at(2).toObject().value(QStringLiteral("owner")).toString(), QStringLiteral("bob"));

        const QJsonObject unknown = fetch(restUrl(server, QStringLiteral("getPlaylist"), {{QStringLiteral("id"), QStringLiteral("unknown")}})).subsonic();
        QCOMPARE(unknown.value(QStringLiteral("status")).toString(), QStringLiteral("failed"));
        QCOMPARE(unknown.value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);

        const QJsonObject created = fetch(restUrl(server,
                                                  QStringLiteral("createPlaylist"),
                                                  {{QStringLiteral("name"), QStringLiteral("New Mix")},
                                                   {QStringLiteral("songId"), QStringLiteral("s0-0-0")},
                                                   {QStringLiteral("songId"), QStringLiteral("s0-0-2")},
                                                   {QStringLiteral("songId"), QStringLiteral("s0-0-3")}}))
                                        .subsonic()
                                        .value(QStringLiteral("playlist"))
                                        .toObject();
        const QString newId = created.value(QStringLiteral("id")).toString();
        QVERIFY(!newId.isEmpty());
        QCOMPARE(created.value(QStringLiteral("name")).toString(), QStringLiteral("New Mix"));
        QCOMPARE(created.value(QStringLiteral("songCount")).toInt(), 3);
        QCOMPARE(created.value(QStringLiteral("entry")).toArray().size(), 3);

        const QJsonObject updated = fetch(restUrl(server,
                                                  QStringLiteral("updatePlaylist"),
                                                  {{QStringLiteral("playlistId"), newId},
                                                   {QStringLiteral("name"), QStringLiteral("Edited Mix")},
                                                   {QStringLiteral("public"), QStringLiteral("true")},
                                                   {QStringLiteral("songIndexToRemove"), QStringLiteral("0")},
                                                   {QStringLiteral("songIndexToRemove"), QStringLiteral("2")},
                                                   {QStringLiteral("songIndexToRemove"), QStringLiteral("0")},
                                                   {QStringLiteral("songIdToAdd"), QStringLiteral("s0-0-1")}}))
                                        .subsonic();
        QCOMPARE(updated.value(QStringLiteral("status")).toString(), QStringLiteral("ok"));

        const QJsonObject afterUpdate = fetch(restUrl(server, QStringLiteral("getPlaylist"), {{QStringLiteral("id"), newId}}))
                                            .subsonic()
                                            .value(QStringLiteral("playlist"))
                                            .toObject();
        QCOMPARE(afterUpdate.value(QStringLiteral("name")).toString(), QStringLiteral("Edited Mix"));
        QVERIFY(afterUpdate.value(QStringLiteral("public")).toBool());
        const QJsonArray entries = afterUpdate.value(QStringLiteral("entry")).toArray();
        QCOMPARE(entries.size(), 2);
        QCOMPARE(entries.at(0).toObject().value(QStringLiteral("id")).toString(), QStringLiteral("s0-0-2"));
        QCOMPARE(entries.at(1).toObject().value(QStringLiteral("id")).toString(), QStringLiteral("s0-0-1"));

        const QJsonObject replaced = fetch(restUrl(server,
                                                   QStringLiteral("createPlaylist"),
                                                   {{QStringLiteral("playlistId"), newId}, {QStringLiteral("songId"), QStringLiteral("s0-0-3")}}))
                                         .subsonic()
                                         .value(QStringLiteral("playlist"))
                                         .toObject();
        QCOMPARE(replaced.value(QStringLiteral("songCount")).toInt(), 1);
        QCOMPARE(replaced.value(QStringLiteral("entry")).toArray().first().toObject().value(QStringLiteral("id")).toString(), QStringLiteral("s0-0-3"));

        const QJsonObject deleted = fetch(restUrl(server, QStringLiteral("deletePlaylist"), {{QStringLiteral("id"), newId}})).subsonic();
        QCOMPARE(deleted.value(QStringLiteral("status")).toString(), QStringLiteral("ok"));
        const QJsonObject deletedAgain = fetch(restUrl(server, QStringLiteral("deletePlaylist"), {{QStringLiteral("id"), newId}})).subsonic();
        QCOMPARE(deletedAgain.value(QStringLiteral("status")).toString(), QStringLiteral("failed"));
        QCOMPARE(deletedAgain.value(QStringLiteral("error")).toObject().value(QStringLiteral("code")).toInt(), 70);
    }

    void controlEndpointsStayOffByDefaultAndWorkWhenEnabled()
    {
        FakeNavidrome server(2, 1, 3);
        QVERIFY(server.start());
        const QUrl stateUrl(server.url().toString() + QStringLiteral("/__control/state"));
        QCOMPARE(fetch(stateUrl).status, 401);
        QCOMPARE(server.hits(QStringLiteral("/__control/state")), 1);

        server.clearHits();
        server.controlEnabled = true;

        const Answer initial = fetch(stateUrl);
        QCOMPARE(initial.status, 200);
        QCOMPARE(server.hits(QStringLiteral("/__control/state")), 0);
        QCOMPARE(initial.json().value(QStringLiteral("totalSongs")).toInt(), 6);

        const QByteArray updateBody = QJsonDocument(QJsonObject{
            {QStringLiteral("offline"), true},
            {QStringLiteral("failingEndpoint"), QStringLiteral("getAlbum")},
            {QStringLiteral("nativeEnabled"), false},
        }).toJson(QJsonDocument::Compact);
        const Answer updated = fetch(stateUrl, {}, updateBody);
        QCOMPARE(updated.status, 200);
        QVERIFY(server.offline);
        QCOMPARE(server.failingEndpoint, QStringLiteral("getAlbum"));
        QVERIFY(!server.nativeEnabled);
        QCOMPARE(fetch(restUrl(server, QStringLiteral("ping"))).status, 503);

        fetch(stateUrl, {}, R"({"offline":false,"failingEndpoint":""})");
        QCOMPARE(fetch(restUrl(server, QStringLiteral("ping"))).status, 200);
        QCOMPARE(fetch(stateUrl).json().value(QStringLiteral("hits")).toObject().value(QStringLiteral("/rest/ping")).toInt(), 2);

        QCOMPARE(fetch(QUrl(server.url().toString() + QStringLiteral("/__control/clear-hits")), {}, "{}").status, 200);
        QCOMPARE(fetch(stateUrl).json().value(QStringLiteral("hits")).toObject().size(), 0);
    }
};

QTEST_MAIN(TestFakeNavidrome)
#include "tst_fakenavidrome.moc"
