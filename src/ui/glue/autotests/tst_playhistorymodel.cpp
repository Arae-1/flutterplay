// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server only. No test talks to a real server.
#include "araeplay_desktop/src/play_history_model.cxxqt.h"
#include "core/library/playhistorystore.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/metaobjectdump.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <cmath>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestPlayHistoryModel : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    MemoryCredentialStore m_credentials;

    static void connectAndSync(Session &session, FakeNavidrome &server)
    {
        session.start();
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
    }

    static Song songOf(const QString &id, const QString &title = QString())
    {
        Song song;
        song.id = id;
        song.title = title.isEmpty() ? QStringLiteral("Title ") + id : title;
        song.artistId = QStringLiteral("ar-x");
        song.artistName = QStringLiteral("Artist X");
        song.albumId = QStringLiteral("al-x");
        song.albumName = QStringLiteral("Album X");
        song.durationMs = 180'000;
        return song;
    }

    /// Write plays to the history of the session and tell the models. A play is a song and the time of its start.
    void addPlays(Session &session, const QList<QPair<Song, qint64>> &plays)
    {
        bool done = false;
        session.library()->run<bool>(
            [plays](LibraryStore &store) {
                bool ok = true;
                for (const auto &play : plays) {
                    ok = PlayHistoryStore(store).add(play.first, play.second) && ok;
                }
                return ok;
            },
            this,
            [&done, library = session.library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QTRY_VERIFY(done);
    }

    static QStringList idsOf(const PlayHistoryModel &model)
    {
        QStringList ids;
        for (int row = 0; row < model.rowCount(QModelIndex()); ++row) {
            ids.append(model.item(row).value<Song>().id);
        }
        return ids;
    }

    static int roleOf(const PlayHistoryModel &model, const char *name)
    {
        return model.roleNames().key(QByteArray(name), -1);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void anEmptyHistoryIsLoadedAndEmpty()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_VERIFY(model.getLoaded());
        QCOMPARE(model.getCount(), 0);
        QVERIFY(model.getGrouped());
    }

    void thePlaysShowNewestFirstWithTheirRolesAndDays()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        const QDateTime now = QDateTime::currentDateTime();
        const qint64 today = now.toMSecsSinceEpoch();
        const qint64 yesterday = now.addDays(-1).toMSecsSinceEpoch();
        addPlays(session, {{songOf(QStringLiteral("s0-0-0")), yesterday}, {songOf(QStringLiteral("s0-0-1")), today - 1000}, {songOf(QStringLiteral("s0-0-0")), today}});

        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 3);
        // The same song twice is two rows.
        QCOMPARE(idsOf(model), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        const QModelIndex first = model.index(0);
        QCOMPARE(model.data(first, roleOf(model, "playedAt")).toLongLong(), today);
        QCOMPARE(model.data(first, roleOf(model, "dayKey")).toString(), now.date().toString(Qt::ISODate));
        QCOMPARE(model.data(model.index(2), roleOf(model, "dayKey")).toString(), now.addDays(-1).date().toString(Qt::ISODate));
        QVERIFY(model.data(first, roleOf(model, "entryId")).toLongLong() > 0);
        // The song roles are the roles of a Song.
        QCOMPARE(model.data(first, roleOf(model, "id")).toString(), QStringLiteral("s0-0-0"));
        QVERIFY(model.data(first, roleOf(model, "title")).toString().startsWith(QLatin1String("Song ")));
        QCOMPARE(model.songs().size(), 3);
        QVERIFY(!model.item(7).isValid());
    }

    void aRowShowsTheSongOfTheLibraryWhenItHasThatAndTheCopyWhenItHasNot()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        // "s0-0-0" is in the library, and the server starred it. "gone" is not in the library: the server removed it.
        addPlays(session, {{songOf(QStringLiteral("s0-0-0"), QStringLiteral("Old name")), now - 2000}, {songOf(QStringLiteral("gone"), QStringLiteral("Removed song")), now - 1000}});
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 2);
        // The newest play is first.
        QCOMPARE(model.item(0).value<Song>().title, QStringLiteral("Removed song"));
        QCOMPARE(model.item(0).value<Song>().artistName, QStringLiteral("Artist X"));
        const Song known = model.item(1).value<Song>();
        QVERIFY(known.title != QLatin1String("Old name"));
        QVERIFY(known.isStarred());
        QVERIFY(!known.path.isEmpty() || known.durationMs > 0);
    }

    void aNewPlayAndAStarChangeTheRowsWithoutResettingWhenThePlaysStay()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays(session, {{songOf(QStringLiteral("s0-0-1")), now - 5000}});
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 1);

        QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
        QSignalSpy changes(&model, &QAbstractItemModel::dataChanged);
        QSignalSpy counts(&model, &PlayHistoryModel::countChanged);
        // A star changes the data of the library, and the plays stay: no reset.
        bool done = false;
        session.library()->run<bool>(
            [](LibraryStore &store) {
                return store.setStarredAt(ItemKind::Song, QStringLiteral("s0-0-1"), QStringLiteral("2026-11-01T00:00:00Z"));
            },
            this,
            [&done, library = session.library()](bool) {
                library->notifyChanged();
                done = true;
            });
        QTRY_VERIFY(done);
        QTRY_VERIFY(model.item(0).value<Song>().isStarred());
        QCOMPARE(resets.size(), 0);
        QVERIFY(changes.size() >= 1);

        // A new play adds a row at the top and resets the model.
        addPlays(session, {{songOf(QStringLiteral("s0-0-0")), now}});
        QTRY_COMPARE(model.getCount(), 2);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0-0-0"));
        QCOMPARE(counts.size(), 1);
    }

    void theSortOrderChangesTheRowsAndTheGroups()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays(session, {{songOf(QStringLiteral("b"), QStringLiteral("Bravo")), now - 3000}, {songOf(QStringLiteral("c"), QStringLiteral("Charlie")), now - 2000}, {songOf(QStringLiteral("a"), QStringLiteral("Alpha")), now - 1000}});
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 3);
        QCOMPARE(idsOf(model), (QStringList{QStringLiteral("a"), QStringLiteral("c"), QStringLiteral("b")}));
        QVERIFY(model.getGrouped());

        QSignalSpy sorted(&model, &PlayHistoryModel::sortChanged);
        model.setSort(SortSpec{SortField::Title, false});
        model.setSort(SortSpec{SortField::Title, false});
        QCOMPARE(sorted.size(), 1);
        QVERIFY(!model.getGrouped());
        QTRY_COMPARE(idsOf(model), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        model.setSort(SortSpec{SortField::Time, false});
        QVERIFY(model.getGrouped());
        QTRY_COMPARE(idsOf(model), (QStringList{QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("a")}));
    }

    void clearRemovesAllPlays()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        addPlays(session, {{songOf(QStringLiteral("a")), 1}, {songOf(QStringLiteral("b")), 2}});
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 2);
        model.clear();
        QTRY_COMPARE(model.getCount(), 0);
        QVERIFY(model.getLoaded());
        // A new object finds nothing either.
        PlayHistoryModel again;
        again.setSession(&session);
        QTRY_VERIFY(again.getLoaded());
        QCOMPARE(again.getCount(), 0);
    }

    void theHistoryStaysInTheCacheOfTheProfile()
    {
        QTemporaryDir data;
        QTemporaryDir cache;
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        {
            Session session(data.path(), cache.path(), &m_credentials);
            connectAndSync(session, server);
            addPlays(session, {{songOf(QStringLiteral("a"), QStringLiteral("Kept")), 5}});
            PlayHistoryModel model;
            model.setSession(&session);
            QTRY_COMPARE(model.getCount(), 1);
        }
        // A new session on the same folders, and the server does not answer: the history shows from the cache.
        server.http().stop();
        Session second(data.path(), cache.path(), &m_credentials);
        second.start();
        QTRY_COMPARE_WITH_TIMEOUT(second.state(), Session::Ready, 15'000);
        PlayHistoryModel model;
        model.setSession(&second);
        QTRY_COMPARE(model.getCount(), 1);
        QCOMPARE(model.item(0).value<Song>().title, QStringLiteral("Kept"));
    }

    void anotherServerHasAnotherHistory()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        addPlays(session, {{songOf(QStringLiteral("a")), 1}});
        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 1);
        session.forgetServer();
        QTRY_COMPARE(model.getCount(), 0);
    }

    void aRowHoldsAllFieldsOfTheSongOfTheLibrary()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        Session session(m_data.path(), m_cache.path(), &m_credentials);
        connectAndSync(session, server);
        addPlays(session, {{songOf(QStringLiteral("s0-0-0")), QDateTime::currentMSecsSinceEpoch()}});
        // The song as the C++ library cache reads it.
        Song expected;
        bool done = false;
        session.library()->run<Song>(
            [](LibraryStore &store) {
                const QList<Song> songs = store.songsByIds({QStringLiteral("s0-0-0")});
                return songs.isEmpty() ? Song() : songs.first();
            },
            this,
            [&](Song song) {
                expected = song;
                done = true;
            });
        QTRY_VERIFY(done);
        QVERIFY(!expected.id.isEmpty());

        PlayHistoryModel model;
        model.setSession(&session);
        QTRY_COMPARE(model.getCount(), 1);
        const Song actual = model.item(0).value<Song>();
        const QMetaObject &type = Song::staticMetaObject;
        for (int i = 0; i < type.propertyCount(); ++i) {
            const QMetaProperty property = type.property(i);
            QVERIFY2(property.readOnGadget(&actual) == property.readOnGadget(&expected), property.name());
            // The role of a row has the value of the property.
            QCOMPARE(model.data(model.index(0), roleOf(model, property.name())), property.readOnGadget(&expected));
        }
        // The members that are no properties.
        const auto same = [](double a, double b) {
            return (std::isnan(a) && std::isnan(b)) || a == b;
        };
        QVERIFY(same(actual.replayGainTrackGain, expected.replayGainTrackGain));
        QVERIFY(same(actual.replayGainAlbumGain, expected.replayGainAlbumGain));
        QVERIFY(same(actual.replayGainTrackPeak, expected.replayGainTrackPeak));
        QVERIFY(same(actual.replayGainAlbumPeak, expected.replayGainAlbumPeak));
        QVERIFY(same(actual.replayGainBaseGain, expected.replayGainBaseGain));
        QVERIFY(same(actual.replayGainFallbackGain, expected.replayGainFallbackGain));
        // The songs of all rows are the same values.
        QCOMPARE(model.songs().size(), 1);
        QCOMPARE(model.songs().first().value<Song>().id, expected.id);
    }

    void theQmlContractStaysTheSame()
    {
        // The golden file holds what QML sees of the type: the properties, the signals, the methods, and the roles of the rows.
        QFile file(QStringLiteral(ARAEPLAY_CONTRACT_DIR "/playhistorymodel.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), qPrintable(file.fileName()));
        const QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        PlayHistoryModel model;
        QJsonObject actual = dumpContract(PlayHistoryModel::staticMetaObject);
        actual.insert(QStringLiteral("roles"), dumpRoles(model));
        if (qEnvironmentVariableIsSet("ARAEPLAY_WRITE_CONTRACT")) {
            file.close();
            QVERIFY(file.open(QIODevice::WriteOnly | QIODevice::Truncate));
            file.write(QJsonDocument(actual).toJson());
            return;
        }
        QCOMPARE(QJsonDocument(actual).toJson(), QJsonDocument(golden).toJson());
    }

    void dayLabelsAreTodayYesterdayAndTheDate()
    {
        PlayHistoryModel model;
        const QDate today = QDate::currentDate();
        QCOMPARE(model.dayLabel(today.toString(Qt::ISODate)), QStringLiteral("Today"));
        QCOMPARE(model.dayLabel(today.addDays(-1).toString(Qt::ISODate)), QStringLiteral("Yesterday"));
        const QString other = model.dayLabel(today.addDays(-40).toString(Qt::ISODate));
        QVERIFY(other != QLatin1String("Today") && other != QLatin1String("Yesterday"));
        QVERIFY(other.contains(QString::number(today.addDays(-40).year())));
        QCOMPARE(model.dayLabel(QStringLiteral("not a date")), QStringLiteral("not a date"));
    }
};

QTEST_GUILESS_MAIN(TestPlayHistoryModel)
#include "tst_playhistorymodel.moc"
