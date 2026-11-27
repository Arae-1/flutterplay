// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_playhistorymodel.cpp to the second class of the model in Rust (crate flutterplay_desktop, module
// play_history_core). The model reads through the core (Core::play_history), and the Rust Backend connects to the fake server. The
// case names are the same as in the C++ test. Each case has its own folders. The plays and the stars are written through a second
// connection to the library file (testing.rs), and the core is asked to read the library again (Refresh). The contract case compares
// the metaobject and the roles with PlayHistoryModel.json.
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/play_history_core.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "ui/shim/sortspec.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/enums.h"

#include <KLocalizedString>

#include <QDate>
#include <QDateTime>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <cmath>
#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
using State = Backend::BackendState;

Song songOf(const QString &id, const QString &title = QString())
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

/// One play: a song and the time of its start.
struct PlaySpec {
    Song song;
    qint64 playedAtMs = 0;
};

void addPlays(const QList<PlaySpec> &plays)
{
    for (const PlaySpec &play : plays) {
        QVERIFY(history_add_play(::rust::Str(play.song.id.toStdString()),
                                 ::rust::Str(play.song.title.toStdString()),
                                 ::rust::Str(play.song.artistId.toStdString()),
                                 ::rust::Str(play.song.artistName.toStdString()),
                                 ::rust::Str(play.song.albumId.toStdString()),
                                 ::rust::Str(play.song.albumName.toStdString()),
                                 play.song.durationMs,
                                 play.playedAtMs));
    }
    QVERIFY(library_refresh());
}

QStringList idsOf(const Rust::PlayHistoryCoreModel &model)
{
    QStringList ids;
    for (int row = 0; row < model.rowCount(QModelIndex()); ++row) {
        ids.append(model.item(row).value<Song>().id);
    }
    return ids;
}

int roleOf(const Rust::PlayHistoryCoreModel &model, const char *name)
{
    return model.roleNames().key(QByteArray(name), -1);
}
} // namespace

class TestPlayHistoryModelRs : public QObject
{
    Q_OBJECT

private:
    std::unique_ptr<QTemporaryDir> m_data;
    std::unique_ptr<QTemporaryDir> m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();
    std::unique_ptr<Backend> m_session;

    /// Start the core of the test application on the folders of the case, and wait until the first sync ends.
    void connectAndSync(FakeNavidrome &server)
    {
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        m_session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        m_session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void init()
    {
        m_data = std::make_unique<QTemporaryDir>();
        m_cache = std::make_unique<QTemporaryDir>();
        m_wallet->clear();
        m_wallet->set_failure(::rust::Str(""));
        m_wallet->set_silent(false);
    }

    void cleanup()
    {
        m_session.reset();
        stop_test_app();
    }

    void anEmptyHistoryIsLoadedAndEmpty()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_VERIFY(model.getLoaded());
        QCOMPARE(model.getCount(), 0);
        QVERIFY(model.getGrouped());
    }

    void thePlaysShowNewestFirstWithTheirRolesAndDays()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        const QDateTime now = QDateTime::currentDateTime();
        const qint64 today = now.toMSecsSinceEpoch();
        const qint64 yesterday = now.addDays(-1).toMSecsSinceEpoch();
        addPlays({{songOf(QStringLiteral("s0-0-0")), yesterday}, {songOf(QStringLiteral("s0-0-1")), today - 1000}, {songOf(QStringLiteral("s0-0-0")), today}});

        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 3);
        // The same song twice is two rows.
        QCOMPARE(idsOf(model), (QStringList{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1"), QStringLiteral("s0-0-0")}));
        const QModelIndex first = model.index(0, 0, QModelIndex());
        QCOMPARE(model.data(first, roleOf(model, "playedAt")).toLongLong(), today);
        QCOMPARE(model.data(first, roleOf(model, "dayKey")).toString(), now.date().toString(Qt::ISODate));
        QCOMPARE(model.data(model.index(2, 0, QModelIndex()), roleOf(model, "dayKey")).toString(), now.addDays(-1).date().toString(Qt::ISODate));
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
        connectAndSync(server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        // "s0-0-0" is in the library, and the server starred it. "gone" is not in the library: the server removed it.
        addPlays({{songOf(QStringLiteral("s0-0-0"), QStringLiteral("Old name")), now - 2000}, {songOf(QStringLiteral("gone"), QStringLiteral("Removed song")), now - 1000}});
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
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
        connectAndSync(server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays({{songOf(QStringLiteral("s0-0-1")), now - 5000}});
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 1);

        QSignalSpy resets(&model, &QAbstractItemModel::modelReset);
        QSignalSpy changes(&model, &QAbstractItemModel::dataChanged);
        QSignalSpy counts(&model, &Rust::PlayHistoryCoreModel::countChanged);
        // A star changes the data of the library, and the plays stay: no reset. The server stars the song, and the sync reads it.
        // The refresh of addPlays runs a sync. A sync replaces the stars with the list of the server (as the C++ library does), so a star
        // that starts during that sync can be lost. The test waits until the sync ends, then stars the song with the command Star.
        QTest::qWait(3000);
        QTRY_VERIFY_WITH_TIMEOUT(!m_session->getSyncing(), 30'000);
        QVERIFY(library_star_song(::rust::Str("s0-0-1")));
        QTRY_VERIFY(model.item(0).value<Song>().isStarred());
        QCOMPARE(resets.size(), 0);
        QVERIFY(changes.size() >= 1);

        // A new play adds a row at the top and resets the model.
        addPlays({{songOf(QStringLiteral("s0-0-0")), now}});
        QTRY_COMPARE(model.getCount(), 2);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0-0-0"));
        QCOMPARE(counts.size(), 1);
    }

    void theSortOrderChangesTheRowsAndTheGroups()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        addPlays({{songOf(QStringLiteral("b"), QStringLiteral("Bravo")), now - 3000}, {songOf(QStringLiteral("c"), QStringLiteral("Charlie")), now - 2000}, {songOf(QStringLiteral("a"), QStringLiteral("Alpha")), now - 1000}});
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 3);
        QCOMPARE(idsOf(model), (QStringList{QStringLiteral("a"), QStringLiteral("c"), QStringLiteral("b")}));
        QVERIFY(model.getGrouped());

        QSignalSpy sorted(&model, &Rust::PlayHistoryCoreModel::sortChanged);
        model.setSort(SortSpec{QStringLiteral("title"), false});
        model.setSort(SortSpec{QStringLiteral("title"), false});
        QCOMPARE(sorted.size(), 1);
        QVERIFY(!model.getGrouped());
        QTRY_COMPARE(idsOf(model), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        model.setSort(SortSpec{QStringLiteral("time"), false});
        QVERIFY(model.getGrouped());
        QTRY_COMPARE(idsOf(model), (QStringList{QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("a")}));
    }

    void clearRemovesAllPlays()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        addPlays({{songOf(QStringLiteral("a")), 1}, {songOf(QStringLiteral("b")), 2}});
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 2);
        model.clear();
        QTRY_COMPARE(model.getCount(), 0);
        QVERIFY(model.getLoaded());
        // A new object finds nothing either.
        Rust::PlayHistoryCoreModel again;
        again.setSession(m_session.get());
        QTRY_VERIFY(again.getLoaded());
        QCOMPARE(again.getCount(), 0);
    }

    void theHistoryStaysInTheCacheOfTheProfile()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        addPlays({{songOf(QStringLiteral("a"), QStringLiteral("Kept")), 5}});
        {
            Rust::PlayHistoryCoreModel model;
            model.setSession(m_session.get());
            QTRY_COMPARE(model.getCount(), 1);
        }
        // A new session on the same folders, and the server does not answer: the history shows from the cache.
        server.http().stop();
        m_session.reset();
        stop_test_app();
        const std::string data = m_data->path().toStdString();
        const std::string cache = m_cache->path().toStdString();
        prepare_test_app(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        m_session = std::make_unique<Backend>();
        m_session->start();
        QTRY_COMPARE_WITH_TIMEOUT(m_session->getState(), State::Ready, 15'000);
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 1);
        QCOMPARE(model.item(0).value<Song>().title, QStringLiteral("Kept"));
    }

    void anotherServerHasAnotherHistory()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        addPlays({{songOf(QStringLiteral("a")), 1}});
        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 1);
        m_session->forgetServer();
        QTRY_COMPARE(model.getCount(), 0);
    }

    void aRowHoldsAllFieldsOfTheSongOfTheLibrary()
    {
        FakeNavidrome server(2, 2, 2);
        QVERIFY(server.start());
        connectAndSync(server);
        addPlays({{songOf(QStringLiteral("s0-0-0")), QDateTime::currentMSecsSinceEpoch()}});
        // The song as the library cache reads it.
        const Song expected = library_song(::rust::Str("s0-0-0")).value<Song>();
        QVERIFY(!expected.id.isEmpty());

        Rust::PlayHistoryCoreModel model;
        model.setSession(m_session.get());
        QTRY_COMPARE(model.getCount(), 1);
        const Song actual = model.item(0).value<Song>();
        const QMetaObject &type = Song::staticMetaObject;
        for (int i = 0; i < type.propertyCount(); ++i) {
            const QMetaProperty property = type.property(i);
            QVERIFY2(property.readOnGadget(&actual) == property.readOnGadget(&expected), property.name());
            // The role of a row has the value of the property.
            QCOMPARE(model.data(model.index(0, 0, QModelIndex()), roleOf(model, property.name())), property.readOnGadget(&expected));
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

    void dayLabelsAreTodayYesterdayAndTheDate()
    {
        Rust::PlayHistoryCoreModel model;
        const QDate today = QDate::currentDate();
        QCOMPARE(model.dayLabel(today.toString(Qt::ISODate)), QStringLiteral("Today"));
        QCOMPARE(model.dayLabel(today.addDays(-1).toString(Qt::ISODate)), QStringLiteral("Yesterday"));
        const QString other = model.dayLabel(today.addDays(-40).toString(Qt::ISODate));
        QVERIFY(other != QLatin1String("Today") && other != QLatin1String("Yesterday"));
        QVERIFY(other.contains(QString::number(today.addDays(-40).year())));
        QCOMPARE(model.dayLabel(QStringLiteral("not a date")), QStringLiteral("not a date"));
    }

    /// The Rust object has the contract of the C++ class (PlayHistoryModel.json: the properties, the methods, and the roles).
    void theContractOfPlayHistoryModelStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/PlayHistoryModel.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "PlayHistoryModel.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        Rust::PlayHistoryCoreModel model;
        QJsonObject actual = Testing::dumpContract(Rust::PlayHistoryCoreModel::staticMetaObject);
        actual.insert(QStringLiteral("roles"), Testing::dumpRoles(model));
        const QByteArray actualText = QJsonDocument(actual).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestPlayHistoryModelRs)
#include "tst_playhistorymodel.moc"
